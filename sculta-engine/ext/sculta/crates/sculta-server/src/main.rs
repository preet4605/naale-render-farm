//! sculta-server: Zero-dependency multi-threaded headless HTTP/1.1 3D microservice.
//!
//! Designed as a lightweight (~1.3 MB, <5 MB scratch container) drop-in runtime service
//! replacing heavy headless cloud Blender workers for procedural 3D synthesis and runtime
//! asset processing (import .glb/.obj/.stl -> decimate/transform/boolean -> export).
//!
//! Endpoints:
//!   GET  /health                              -> {"status":"ok","version":"...","workers":N}
//!   GET  /spec[?dialect=compact|gbnf=1|topic=] -> Sculta-Pipe/DSL spec, topic spec, or GBNF grammar
//!   POST /v1/eval                             -> Evaluate Sculta-Pipe with optional base64 `assets` and `unit` (default m)
//!   POST /v1/process                          -> Direct asset processor (import -> scale/center_z0/decimate -> export; optional `unit`)
//!   POST /v1/session/render/reference         -> Current session rendered with `sculta render --lit` defaults

use sculta_core::{MeshInvariants, Scene};
use sculta_lang::{eval_script, spec_topic, Dialect, SPEC_COMPACT, SPEC_PIPE, SPEC_PIPE_GBNF};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const MAX_BODY_BYTES: usize = 16 * 1024 * 1024; // 16 MB request cap
const MAX_HEADER_LINE_BYTES: usize = 16 * 1024; // 16 KB per HTTP request/header line
const REQUEST_READ_DEADLINE: Duration = Duration::from_secs(15);

// Keep this opt-in preset in step with the CLI's "render --lit" defaults. Use
// the scene camera (including cuts) or native auto-framing, not a viewport camera.
const CLI_LIT_REFERENCE_REQUEST: &[u8] = br#"{
    "format":"png", "width":512, "height":512, "aa":2,
    "engine":"raster", "view":"beauty", "samples":1, "denoise":false,
    "shadows":true, "transparent":false, "clay":false, "t":0, "camera":null
}"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReadLineError {
    TooLong,
    InvalidUtf8,
    TimedOut,
    Io,
}

impl ReadLineError {
    fn as_str(self) -> &'static str {
        match self {
            Self::TooLong => "header line exceeds limit",
            Self::InvalidUtf8 => "invalid utf-8 in header",
            Self::TimedOut => "request read timeout",
            Self::Io => "read error",
        }
    }
}

fn read_line_limited<R: BufRead>(reader: &mut R, buf: &mut String, max_bytes: usize) -> Result<usize, ReadLineError> {
    buf.clear();
    let mut raw: Vec<u8> = Vec::new();
    loop {
        let avail = match reader.fill_buf() {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e)
                if e.kind() == std::io::ErrorKind::TimedOut
                    || e.kind() == std::io::ErrorKind::WouldBlock =>
            {
                return Err(ReadLineError::TimedOut);
            }
            Err(_) => return Err(ReadLineError::Io),
        };
        if avail.is_empty() {
            break;
        }
        let nl_pos = avail.iter().position(|&b| b == b'\n');
        let take = nl_pos.map_or(avail.len(), |p| p + 1);
        if raw.len() + take > max_bytes {
            return Err(ReadLineError::TooLong);
        }
        raw.extend_from_slice(&avail[..take]);
        reader.consume(take);
        if nl_pos.is_some() {
            break;
        }
    }
    let total = raw.len();
    let s = String::from_utf8(raw).map_err(|_| ReadLineError::InvalidUtf8)?;
    *buf = s;
    Ok(total)
}

fn parse_worker_count(raw: Option<&str>, default_workers: usize) -> usize {
    raw.and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(default_workers)
        .clamp(1, 64)
}

struct Config {
    bind: String,
    workers: usize,
    session: bool,
    allow_fs_import: bool,
    fs_root: Option<PathBuf>,
}

fn parse_args() -> Config {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let env_bind = std::env::var("SCULTA_BIND").ok();
    let mut bind_explicit = env_bind.is_some();
    let mut bind = env_bind.unwrap_or_else(|| "127.0.0.1:8080".into());
    let default_workers = thread::available_parallelism()
        .map(|n| n.get().clamp(1, 8))
        .unwrap_or(4);
    let env_workers = std::env::var("SCULTA_WORKERS").ok();
    let mut workers = parse_worker_count(env_workers.as_deref(), default_workers);
    let mut session = false;
    let mut allow_fs_import = false;
    let mut fs_root: Option<PathBuf> = None;
    let mut allow_nonlocal = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--bind" | "-b" if i + 1 < args.len() => {
                bind = args[i + 1].clone();
                bind_explicit = true;
                i += 2;
            }
            "--workers" | "-w" if i + 1 < args.len() => {
                workers = args[i + 1].parse().unwrap_or(default_workers).clamp(1, 64);
                i += 2;
            }
            "--session" => {
                session = true;
                i += 1;
            }
            "--allow-fs-import" => {
                allow_fs_import = true;
                i += 1;
            }
            "--fs-root" if i + 1 < args.len() => {
                fs_root = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--allow-nonlocal" => {
                allow_nonlocal = true;
                i += 1;
            }
            "-h" | "--help" => {
                println!(
                    "sculta-server {VERSION} — headless pure-Rust 3D HTTP microservice\n\
                     USAGE: sculta-server [--bind 127.0.0.1:8080] [--workers 4] [--session] [--allow-fs-import] [--fs-root DIR] [--allow-nonlocal]\n\
                     ENDPOINTS:\n\
                       GET  /health\n\
                       GET  /spec[?dialect=compact|gbnf=1|topic=deform|curves|uv|remesh|scene]\n\
                       POST /v1/eval\n\
                       POST /v1/process\n\
                       POST /v1/session/eval | /v1/session/render | /v1/session/render/reference | /v1/session/tweak | GET /v1/session/inspect | POST /v1/session/reset"
                );
                std::process::exit(0);
            }
            _ => i += 1,
        }
    }
    if session && !bind_explicit {
        bind = "127.0.0.1:9876".into();
    }
    if session && !allow_nonlocal {
        let is_local = bind.starts_with("127.0.0.1:")
            || bind.starts_with("[::1]:")
            || bind.starts_with("localhost:");
        if !is_local {
            eprintln!(
                "ERR: refusing to bind session mode to non-local address '{bind}'; pass --allow-nonlocal to override"
            );
            std::process::exit(2);
        }
    }
    Config { bind, workers, session, allow_fs_import, fs_root }
}

/// Minimal pure-Rust RFC 4648 base64 decoder (zero external crates).
fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for b in input.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' {
            break;
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return Err(format!("invalid base64 byte 0x{b:02x}")),
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

struct HttpResponse {
    status: u16,
    reason: &'static str,
    content_type: &'static str,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl HttpResponse {
    fn json(status: u16, reason: &'static str, val: Value) -> Self {
        Self {
            status,
            reason,
            content_type: "application/json; charset=utf-8",
            headers: Vec::new(),
            body: val.to_string().into_bytes(),
        }
    }

    fn text(status: u16, reason: &'static str, body: String) -> Self {
        Self {
            status,
            reason,
            content_type: "text/plain; charset=utf-8",
            headers: Vec::new(),
            body: body.into_bytes(),
        }
    }

    fn write_to(&self, stream: &mut TcpStream) {
        let mut head = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n",
            self.status,
            self.reason,
            self.content_type,
            self.body.len()
        );
        for (k, v) in &self.headers {
            head.push_str(&format!("{k}: {v}\r\n"));
        }
        head.push_str("\r\n");
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(&self.body);
        let _ = stream.flush();
    }
}

fn content_type_for(fmt: &str) -> &'static str {
    match fmt {
        "glb" => "model/gltf-binary",
        "obj" => "text/plain; charset=utf-8",
        "stl" => "model/stl",
        "3mf" => "model/3mf",
        "step" | "stp" => "application/step",
        "png" => "image/png",
        "jpeg" | "jpg" => "image/jpeg",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

fn handle_eval(body: &[u8]) -> HttpResponse {
    let t0 = Instant::now();
    let req: Value = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(e) => return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": format!("invalid JSON: {e}") })),
    };
    let Some(code) = req.get("code").and_then(|v| v.as_str()) else {
        return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": "missing 'code' string" }));
    };
    let strict = req.get("strict").and_then(|v| v.as_bool()).unwrap_or(true);
    let dialect_s = req.get("dialect").and_then(|v| v.as_str()).unwrap_or("pipe");
    let dialect = match Dialect::parse_name(dialect_s) {
        Ok(d) => d,
        Err(e) => return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": e })),
    };
    let format = req
        .get("format")
        .and_then(|v| v.as_str())
        .unwrap_or("json")
        .trim_start_matches('.')
        .to_lowercase();
    let size = req.get("size").and_then(|v| v.as_u64()).unwrap_or(512) as usize;
    let part = req.get("part").and_then(|v| v.as_str());

    let mut scene = Scene::new();
    scene.strict_manifold = strict;
    if let Some(u) = req.get("unit").and_then(|v| v.as_str()) {
        match sculta_core::Unit::parse(u) {
            Ok(unit) => scene.unit = unit,
            Err(e) => return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": e })),
        }
    }
    scene.allow_fs_import = false; // Zero host filesystem access in multi-tenant server!
    scene.max_statements = 1_024;

    // Attach any uploaded in-memory base64 assets (for `load("item.glb")` inside scripts)
    if let Some(assets) = req.get("assets").and_then(|v| v.as_object()) {
        for (k, v) in assets {
            if let Some(b64) = v.as_str() {
                match base64_decode(b64) {
                    Ok(bytes) => scene.insert_asset(k.clone(), bytes),
                    Err(e) => {
                        return HttpResponse::json(
                            400,
                            "Bad Request",
                            json!({ "ok": false, "error": format!("asset '{k}' base64 decode: {e}") }),
                        )
                    }
                }
            }
        }
    }

    let obs = match eval_script(&mut scene, dialect, code) {
        Ok(o) => o,
        Err(e) => return HttpResponse::json(422, "Unprocessable Entity", json!({ "ok": false, "error": e })),
    };
    let ms = t0.elapsed().as_secs_f64() * 1000.0;

    if format == "text" {
        let mut resp = HttpResponse::text(200, "OK", obs.text);
        resp.headers.push(("X-Sculta-Exec-Ms".into(), format!("{ms:.2}")));
        return resp;
    }
    if format == "json" {
        let mut resp = HttpResponse::json(
            200,
            "OK",
            json!({
                "ok": obs.ok,
                "boolean_approximate": obs.boolean_approximate,
                "elapsed_ms": (ms * 100.0).round() / 100.0,
                "text": obs.text,
                "parts": obs.parts,
                "diff": obs.diff,
                "warnings": obs.warnings,
            }),
        );
        resp.headers.push(("X-Sculta-Exec-Ms".into(), format!("{ms:.2}")));
        return resp;
    }

    if obs.boolean_approximate {
        return HttpResponse::json(
            422,
            "Unprocessable Entity",
            json!({
                "ok": false,
                "error": "SCULTA_BOOLEAN_APPROXIMATE: request format=json to review the shifted Boolean before exporting",
                "warnings": obs.warnings,
            }),
        );
    }
    let mesh = match scene.merged_mesh(part) {
        Ok(m) => m,
        Err(e) => return HttpResponse::json(422, "Unprocessable Entity", json!({ "ok": false, "error": e.to_string() })),
    };
    let inv = MeshInvariants::compute(&mesh);
    let out_bytes = match format.as_str() {
        "png" => sculta_core::render::render_quad_png_bytes(&mesh, size),
        "svg" => sculta_core::render::render_blueprint_svg_string_with_unit(&mesh, part.unwrap_or("SCULTA PART"), scene.unit)
            .map(|s| s.into_bytes()),
        other => scene.export_mesh_bytes(&mesh, other),
    };
    match out_bytes {
        Ok(bytes) => HttpResponse {
            status: 200,
            reason: "OK",
            content_type: content_type_for(&format),
            headers: vec![
                ("X-Sculta-Exec-Ms".into(), format!("{:.2}", t0.elapsed().as_secs_f64() * 1000.0)),
                ("X-Sculta-Watertight".into(), inv.watertight.to_string()),
                ("X-Sculta-NonManifold".into(), inv.non_manifold_edges.to_string()),
                ("X-Sculta-Verts".into(), inv.verts.to_string()),
                ("X-Sculta-Faces".into(), inv.faces.to_string()),
            ],
            body: bytes,
        },
        Err(e) => HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": e })),
    }
}

fn handle_process(body: &[u8]) -> HttpResponse {
    let t0 = Instant::now();
    let req: Value = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(e) => return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": format!("invalid JSON: {e}") })),
    };
    let Some(b64) = req.get("asset_base64").and_then(|v| v.as_str()) else {
        return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": "missing 'asset_base64'" }));
    };
    let in_fmt = req.get("input_format").and_then(|v| v.as_str()).unwrap_or("glb");
    let out_fmt = req
        .get("output_format")
        .and_then(|v| v.as_str())
        .unwrap_or("glb")
        .trim_start_matches('.')
        .to_lowercase();
    let size = req.get("size").and_then(|v| v.as_u64()).unwrap_or(512) as usize;

    let raw = match base64_decode(b64) {
        Ok(b) => b,
        Err(e) => return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": e })),
    };
    let yup = req.get("yup").and_then(|v| v.as_bool());
    let mut mesh = match sculta_core::import::import_mesh_bytes_with_opts(&raw, in_fmt, yup) {
        Ok(m) => m,
        Err(e) => return HttpResponse::json(422, "Unprocessable Entity", json!({ "ok": false, "error": e })),
    };
    let out_unit = match req.get("unit").and_then(|v| v.as_str()) {
        Some(u) => match sculta_core::Unit::parse(u) {
            Ok(unit) => unit,
            Err(e) => return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": e })),
        },
        None => sculta_core::Unit::default(),
    };
    // glTF positions are always metres (and `.glb` export scales back to metres), so
    // convert them to the requested unit like `load()` does. `.obj`/`.stl` carry no
    // unit and are read as model units, matching their export.
    let k = out_unit.meters_per_unit();
    if in_fmt.trim_start_matches('.').eq_ignore_ascii_case("glb") && k != 1.0 {
        mesh.scale(sculta_core::math::Vec3::new(1.0 / k, 1.0 / k, 1.0 / k));
    }

    if let Some(scale_val) = req.get("scale") {
        let scale_vec = if let Some(s) = scale_val.as_f64() {
            Some((s, s, s))
        } else if let Some(arr) = scale_val.as_array().filter(|a| a.len() == 3) {
            match (arr[0].as_f64(), arr[1].as_f64(), arr[2].as_f64()) {
                (Some(sx), Some(sy), Some(sz)) => Some((sx, sy, sz)),
                _ => None,
            }
        } else {
            None
        };
        let Some((sx, sy, sz)) = scale_vec else {
            return HttpResponse::json(
                400,
                "Bad Request",
                json!({ "ok": false, "error": "'scale' must be a non-zero number or 3-element array [sx, sy, sz]" }),
            );
        };
        if !sx.is_finite() || !sy.is_finite() || !sz.is_finite() || sx.abs() <= 1e-9 || sy.abs() <= 1e-9 || sz.abs() <= 1e-9 {
            return HttpResponse::json(
                400,
                "Bad Request",
                json!({ "ok": false, "error": "'scale' values must be finite and non-zero" }),
            );
        }
        mesh.scale(sculta_core::math::Vec3::new(sx, sy, sz));
    }
    if req.get("center_z0").and_then(|v| v.as_bool()).unwrap_or(false) {
        let bb = mesh.aabb();
        let c = bb.center();
        mesh.translate(sculta_core::math::Vec3::new(-c.x, -c.y, -bb.min.z));
    }
    let decimate_ratio = req.get("decimate").and_then(|v| v.as_f64());
    let target_faces = req.get("target_faces").and_then(|v| v.as_u64()).map(|n| n as usize);
    if decimate_ratio.is_some() || target_faces.is_some() {
        let ratio = decimate_ratio.unwrap_or(1.0);
        mesh = match sculta_core::ops::decimate_mesh(&mesh, ratio, target_faces, 1) {
            Ok(m) => m,
            Err(e) => return HttpResponse::json(422, "Unprocessable Entity", json!({ "ok": false, "error": e })),
        };
    }

    let inv = MeshInvariants::compute(&mesh);
    let out_bytes = match out_fmt.as_str() {
        "png" => sculta_core::render::render_quad_png_bytes(&mesh, size),
        "svg" => sculta_core::render::render_blueprint_svg_string_with_unit(&mesh, "PROCESSED ITEM", out_unit)
            .map(|s| s.into_bytes()),
        other => sculta_core::export::export_mesh_bytes_with_unit(&mesh, other, out_unit),
    };
    match out_bytes {
        Ok(bytes) => HttpResponse {
            status: 200,
            reason: "OK",
            content_type: content_type_for(&out_fmt),
            headers: vec![
                ("X-Sculta-Exec-Ms".into(), format!("{:.2}", t0.elapsed().as_secs_f64() * 1000.0)),
                ("X-Sculta-Watertight".into(), inv.watertight.to_string()),
                ("X-Sculta-NonManifold".into(), inv.non_manifold_edges.to_string()),
                ("X-Sculta-Verts".into(), inv.verts.to_string()),
                ("X-Sculta-Faces".into(), inv.faces.to_string()),
            ],
            body: bytes,
        },
        Err(e) => HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": e })),
    }
}

struct SessionState {
    scene: Mutex<Scene>,
    render_ctx: Mutex<sculta_core::lit_render::LitRenderContext>,
    allow_fs_import: bool,
    fs_root: Option<PathBuf>,
}

impl SessionState {
    fn new(allow_fs_import: bool, fs_root: Option<PathBuf>) -> Self {
        let mut scene = Scene::new();
        scene.allow_fs_import = allow_fs_import;
        scene.fs_import_root = fs_root.clone();
        scene.max_statements = 16_384;
        Self {
            scene: Mutex::new(scene),
            render_ctx: Mutex::new(sculta_core::lit_render::LitRenderContext::default()),
            allow_fs_import,
            fs_root,
        }
    }

    fn configure(&self, scene: &mut Scene) {
        scene.allow_fs_import = self.allow_fs_import;
        scene.fs_import_root = self.fs_root.clone();
        scene.max_statements = 16_384;
    }

    fn fresh_scene(&self) -> Scene {
        let mut scene = Scene::new();
        self.configure(&mut scene);
        scene
    }

    fn lock(&self) -> Result<MutexGuard<'_, Scene>, HttpResponse> {
        self.scene.lock().map_err(|_| {
            HttpResponse::json(
                500,
                "Internal Server Error",
                json!({ "ok": false, "error": "session scene lock poisoned" }),
            )
        })
    }

    fn lock_render_ctx(
        &self,
    ) -> Result<MutexGuard<'_, sculta_core::lit_render::LitRenderContext>, HttpResponse> {
        self.render_ctx.lock().map_err(|_| {
            HttpResponse::json(
                500,
                "Internal Server Error",
                json!({ "ok": false, "error": "session render_ctx lock poisoned" }),
            )
        })
    }
}

fn session_disabled() -> HttpResponse {
    HttpResponse::json(
        404,
        "Not Found",
        json!({ "ok": false, "error": "session mode not enabled; start sculta-server --session" }),
    )
}

fn handle_session_eval(body: &[u8], session: Option<&SessionState>) -> HttpResponse {
    let Some(state) = session else {
        return session_disabled();
    };
    let t0 = Instant::now();
    let req: Value = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(e) => {
            return HttpResponse::json(
                400,
                "Bad Request",
                json!({ "ok": false, "error": format!("invalid JSON: {e}") }),
            )
        }
    };
    let Some(code) = req.get("code").and_then(|v| v.as_str()) else {
        return HttpResponse::json(
            400,
            "Bad Request",
            json!({ "ok": false, "error": "missing 'code' string" }),
        );
    };
    let strict = req.get("strict").and_then(|v| v.as_bool()).unwrap_or(true);
    let dialect_s = req.get("dialect").and_then(|v| v.as_str()).unwrap_or("pipe");
    let dialect = match Dialect::parse_name(dialect_s) {
        Ok(d) => d,
        Err(e) => return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": e })),
    };
    let mut scene = match state.lock() {
        Ok(g) => g,
        Err(resp) => return resp,
    };
    scene.strict_manifold = strict;
    let obs = match eval_script(&mut scene, dialect, code) {
        Ok(o) => o,
        Err(e) => {
            return HttpResponse::json(
                422,
                "Unprocessable Entity",
                json!({ "ok": false, "error": e }),
            )
        }
    };
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    let mut resp = HttpResponse::json(
        200,
        "OK",
        json!({
            "ok": obs.ok,
            "elapsed_ms": (ms * 100.0).round() / 100.0,
            "text": obs.text,
            "parts": obs.parts,
            "diff": obs.diff,
            "warnings": obs.warnings,
        }),
    );
    resp.headers.push(("X-Sculta-Exec-Ms".into(), format!("{ms:.2}")));
    resp
}

fn parse_vec3_field(obj: &serde_json::Map<String, Value>, key: &str, required: bool) -> Result<Option<[f64; 3]>, String> {
    let Some(val) = obj.get(key) else {
        return if required {
            Err(format!("camera.{key} is required"))
        } else {
            Ok(None)
        };
    };
    let arr = val
        .as_array()
        .ok_or_else(|| format!("camera.{key} must be a 3-element array"))?;
    if arr.len() != 3 {
        return Err(format!("camera.{key} must have exactly 3 elements"));
    }
    let mut out = [0.0f64; 3];
    for (i, elem) in arr.iter().enumerate() {
        let f = elem
            .as_f64()
            .ok_or_else(|| format!("camera.{key}[{i}] must be a number"))?;
        if !f.is_finite() {
            return Err(format!("camera.{key}[{i}] must be finite"));
        }
        out[i] = f;
    }
    Ok(Some(out))
}

struct CameraOverride {
    eye: [f64; 3],
    target: [f64; 3],
    fov_deg: f64,
}

fn parse_camera_override(req: &Value) -> Result<Option<CameraOverride>, String> {
    let Some(cam_val) = req.get("camera") else {
        return Ok(None);
    };
    if cam_val.is_null() {
        return Ok(None);
    }
    let obj = cam_val
        .as_object()
        .ok_or_else(|| "camera must be an object".to_string())?;
    let eye = parse_vec3_field(obj, "eye", true)?.unwrap();
    let target = parse_vec3_field(obj, "target", true)?.unwrap();
    // Validate optional up vector if provided (SceneCamera uses world Z-up).
    let _up = parse_vec3_field(obj, "up", false)?;
    let fov_deg = match obj.get("fov") {
        None => 45.0,
        Some(v) => {
            let f = v
                .as_f64()
                .ok_or_else(|| "camera.fov must be a number".to_string())?;
            if !f.is_finite() || !(5.0..=160.0).contains(&f) {
                return Err("camera.fov must be finite and in 5.0..=160.0".to_string());
            }
            f
        }
    };
    Ok(Some(CameraOverride { eye, target, fov_deg }))
}

fn handle_session_render(body: &[u8], session: Option<&SessionState>) -> HttpResponse {
    let Some(state) = session else {
        return session_disabled();
    };
    let t0 = Instant::now();
    let req: Value = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(e) => {
            return HttpResponse::json(
                400,
                "Bad Request",
                json!({ "ok": false, "error": format!("invalid JSON: {e}") }),
            )
        }
    };
    let camera_override = match parse_camera_override(&req) {
        Ok(c) => c,
        Err(e) => {
            return HttpResponse::json(
                400,
                "Bad Request",
                json!({ "ok": false, "error": e }),
            )
        }
    };
    let size_fallback = req.get("size").and_then(|v| v.as_u64());
    let width = req
        .get("width")
        .and_then(|v| v.as_u64())
        .or(size_fallback)
        .unwrap_or(512) as usize;
    let height = req
        .get("height")
        .and_then(|v| v.as_u64())
        .or(size_fallback)
        .unwrap_or(512) as usize;
    let aa = req.get("aa").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
    let shadows = req.get("shadows").and_then(|v| v.as_bool()).unwrap_or(true);
    let t = req.get("t").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let clay_override = req.get("clay").and_then(|v| v.as_bool()).unwrap_or(false);
    let view = match req.get("view") {
        None | Some(Value::Null) => {
            if clay_override {
                sculta_core::lit_render::RenderView::Clay
            } else {
                sculta_core::lit_render::RenderView::Beauty
            }
        }
        Some(v) => {
            let Some(s) = v.as_str() else {
                return HttpResponse::json(
                    400,
                    "Bad Request",
                    json!({ "ok": false, "error": "'view' must be a string" }),
                );
            };
            match s.to_ascii_lowercase().as_str() {
                "beauty" | "lit" => sculta_core::lit_render::RenderView::Beauty,
                "clay" => sculta_core::lit_render::RenderView::Clay,
                "normals" => sculta_core::lit_render::RenderView::Normals,
                "albedo" => sculta_core::lit_render::RenderView::Albedo,
                "depth" => sculta_core::lit_render::RenderView::Depth,
                "wireframe" => sculta_core::lit_render::RenderView::Wireframe,
                other => {
                    return HttpResponse::json(
                        400,
                        "Bad Request",
                        json!({
                            "ok": false,
                            "error": format!(
                                "invalid view '{other}': expected beauty, clay, normals, albedo, depth, or wireframe"
                            ),
                        }),
                    )
                }
            }
        }
    };
    let (use_jpeg, content_type) = match req.get("format") {
        None | Some(Value::Null) => (false, "image/png"),
        Some(v) => {
            let Some(s) = v.as_str() else {
                return HttpResponse::json(
                    400,
                    "Bad Request",
                    json!({ "ok": false, "error": "'format' must be a string" }),
                );
            };
            match s.to_ascii_lowercase().as_str() {
                "png" => (false, "image/png"),
                "jpeg" | "jpg" => (true, "image/jpeg"),
                other => {
                    return HttpResponse::json(
                        400,
                        "Bad Request",
                        json!({
                            "ok": false,
                            "error": format!("invalid format '{other}': expected png or jpeg"),
                        }),
                    )
                }
            }
        }
    };
    let quality: u8 = match req.get("quality") {
        None | Some(Value::Null) => 82,
        Some(v) => {
            let Some(q) = v.as_u64() else {
                return HttpResponse::json(
                    400,
                    "Bad Request",
                    json!({ "ok": false, "error": "'quality' must be an integer in 1..=100" }),
                );
            };
            q.clamp(1, 100) as u8
        }
    };
    let film_transparent = req
        .get("transparent")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let engine = match req.get("engine").and_then(|v| v.as_str()).unwrap_or("raster") {
        "raster" => sculta_core::lit_render::RenderEngine::Raster,
        "pt" => sculta_core::lit_render::RenderEngine::PathTrace,
        other => {
            return HttpResponse::json(
                400,
                "Bad Request",
                json!({
                    "ok": false,
                    "error": format!("invalid engine '{other}': expected raster or pt"),
                }),
            )
        }
    };
    let samples = req
        .get("samples")
        .and_then(|v| v.as_u64())
        .map_or(32, |v| v.clamp(1, 4096) as u32);
    let denoise = req.get("denoise").and_then(|v| v.as_bool()).unwrap_or(true);
    // Always acquire locks in consistent order: scene -> render_ctx.
    let mut scene = match state.lock() {
        Ok(g) => g,
        Err(resp) => return resp,
    };
    let mut render_ctx = match state.lock_render_ctx() {
        Ok(g) => g,
        Err(resp) => return resp,
    };
    let saved_cam_cuts = camera_override.as_ref().map(|cam| {
        let prev_cam = scene.lighting.camera.clone();
        let prev_cuts = scene.lighting.camera_cuts.clone();
        let near = prev_cam.as_ref().map_or(0.05, |c| c.near);
        let far = prev_cam.as_ref().and_then(|c| c.far);
        scene.lighting.camera_cuts.clear();
        scene.lighting.camera = Some(sculta_core::lighting::SceneCamera {
            eye: sculta_core::math::Vec3::new(cam.eye[0], cam.eye[1], cam.eye[2]),
            target: sculta_core::math::Vec3::new(cam.target[0], cam.target[1], cam.target[2]),
            fov_deg: cam.fov_deg,
            aspect: None,
            near,
            far,
        });
        (prev_cam, prev_cuts)
    });
    let extra = sculta_core::lit_render::LitRenderOptions {
        engine,
        samples,
        denoise,
        clay_override: clay_override || view == sculta_core::lit_render::RenderView::Clay,
        film_transparent,
        view,
    };
    let render_res = if use_jpeg {
        sculta_core::lit_render::render_lit_jpeg_bytes_ctx(
            &mut render_ctx,
            &scene,
            width,
            height,
            aa,
            shadows,
            t,
            extra,
            quality,
        )
    } else {
        sculta_core::lit_render::render_lit_png_bytes_ctx(
            &mut render_ctx,
            &scene,
            width,
            height,
            aa,
            shadows,
            t,
            extra,
        )
    };
    if let Some((prev_cam, prev_cuts)) = saved_cam_cuts {
        scene.lighting.camera = prev_cam;
        scene.lighting.camera_cuts = prev_cuts;
    }
    drop(render_ctx);
    drop(scene);
    match render_res {
        Ok(bytes) => {
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            HttpResponse {
                status: 200,
                reason: "OK",
                content_type,
                headers: vec![("X-Sculta-Exec-Ms".into(), format!("{ms:.2}"))],
                body: bytes,
            }
        }
        Err(e) => HttpResponse::json(
            422,
            "Unprocessable Entity",
            json!({ "ok": false, "error": e }),
        ),
    }
}

fn parse_opt_finite_f64(
    obj: &serde_json::Map<String, Value>,
    key: &str,
) -> Result<Option<f64>, String> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            let f = v
                .as_f64()
                .ok_or_else(|| format!("'{key}' must be a number"))?;
            if !f.is_finite() {
                return Err(format!("'{key}' must be finite"));
            }
            Ok(Some(f))
        }
    }
}

fn parse_opt_rgb_f64(
    obj: &serde_json::Map<String, Value>,
    key: &str,
    clamp_01: bool,
) -> Result<Option<[f64; 3]>, String> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            let arr = v
                .as_array()
                .ok_or_else(|| format!("'{key}' must be a 3-element array"))?;
            if arr.len() != 3 {
                return Err(format!("'{key}' must have exactly 3 elements"));
            }
            let mut out = [0.0f64; 3];
            for (i, elem) in arr.iter().enumerate() {
                let f = elem
                    .as_f64()
                    .ok_or_else(|| format!("'{key}[{i}]' must be a number"))?;
                if !f.is_finite() {
                    return Err(format!("'{key}[{i}]' must be finite"));
                }
                if clamp_01 && !(0.0..=1.0).contains(&f) {
                    return Err(format!("'{key}[{i}]' must be in 0.0..=1.0"));
                }
                out[i] = f;
            }
            Ok(Some(out))
        }
    }
}

fn parse_opt_rgba_f32(
    obj: &serde_json::Map<String, Value>,
    key: &str,
) -> Result<Option<[f32; 4]>, String> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => {
            let arr = v
                .as_array()
                .ok_or_else(|| format!("'{key}' must be a 3- or 4-element array"))?;
            if arr.len() != 3 && arr.len() != 4 {
                return Err(format!("'{key}' must have 3 or 4 elements"));
            }
            let mut out = [0.0f32, 0.0, 0.0, 1.0];
            for (i, elem) in arr.iter().enumerate() {
                let f = elem
                    .as_f64()
                    .ok_or_else(|| format!("'{key}[{i}]' must be a number"))?;
                if !f.is_finite() {
                    return Err(format!("'{key}[{i}]' must be finite"));
                }
                out[i] = f as f32;
            }
            Ok(Some(out))
        }
    }
}

fn handle_session_tweak(body: &[u8], session: Option<&SessionState>) -> HttpResponse {
    let Some(state) = session else {
        return session_disabled();
    };
    let req: Value = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(e) => {
            return HttpResponse::json(
                400,
                "Bad Request",
                json!({ "ok": false, "error": format!("invalid JSON: {e}") }),
            )
        }
    };
    let Some(obj) = req.as_object() else {
        return HttpResponse::json(
            400,
            "Bad Request",
            json!({ "ok": false, "error": "request body must be a JSON object" }),
        );
    };

    let mut scene = match state.lock() {
        Ok(g) => g,
        Err(resp) => return resp,
    };
    let mut updated = 0usize;

    // 1. Material tweak
    if let Some(part_val) = obj.get("part") {
        let Some(part) = part_val.as_str() else {
            return HttpResponse::json(
                400,
                "Bad Request",
                json!({ "ok": false, "error": "'part' must be a string" }),
            );
        };
        let mat_name = match obj.get("mat") {
            None | Some(Value::Null) => None,
            Some(v) => match v.as_str() {
                Some(s) => Some(s),
                None => {
                    return HttpResponse::json(
                        400,
                        "Bad Request",
                        json!({ "ok": false, "error": "'mat' must be a string" }),
                    )
                }
            },
        };
        let color = match parse_opt_rgba_f32(obj, "color") {
            Ok(c) => c,
            Err(e) => return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": e })),
        };
        let metallic = match parse_opt_finite_f64(obj, "metallic") {
            Ok(v) => v.map(|f| f as f32),
            Err(e) => return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": e })),
        };
        let roughness = match parse_opt_finite_f64(obj, "roughness") {
            Ok(v) => v.map(|f| f as f32),
            Err(e) => return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": e })),
        };
        let emissive = match parse_opt_rgb_f64(obj, "emissive", false) {
            Ok(v) => v.map(|c| [c[0] as f32, c[1] as f32, c[2] as f32]),
            Err(e) => return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": e })),
        };
        let emissive_strength = match parse_opt_finite_f64(obj, "emissive_strength") {
            Ok(v) => v.map(|f| f as f32),
            Err(e) => return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": e })),
        };
        let transmission = match parse_opt_finite_f64(obj, "transmission") {
            Ok(v) => v.map(|f| f as f32),
            Err(e) => return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": e })),
        };
        match scene.tweak_part_material(
            part,
            mat_name,
            color,
            metallic,
            roughness,
            emissive,
            emissive_strength,
            transmission,
        ) {
            Ok(true) => updated += 1,
            Ok(false) => {
                return HttpResponse::json(
                    400,
                    "Bad Request",
                    json!({ "ok": false, "error": format!("no matching material on part '{part}'") }),
                )
            }
            Err(e) => {
                return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": e }))
            }
        }
    }

    // 2. Light tweak
    if let Some(light_val) = obj.get("light") {
        let Some(light_name) = light_val.as_str() else {
            return HttpResponse::json(
                400,
                "Bad Request",
                json!({ "ok": false, "error": "'light' must be a string" }),
            );
        };
        let intensity = match parse_opt_finite_f64(obj, "intensity") {
            Ok(v) => v,
            Err(e) => return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": e })),
        };
        if let Some(i) = intensity {
            if i < 0.0 {
                return HttpResponse::json(
                    400,
                    "Bad Request",
                    json!({ "ok": false, "error": "'intensity' must be >= 0" }),
                );
            }
        }
        // If "part" was also present, "color" already targeted material color; otherwise apply to light.
        let light_color = if obj.contains_key("part") {
            None
        } else {
            match parse_opt_rgb_f64(obj, "color", true) {
                Ok(c) => c,
                Err(e) => {
                    return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": e }))
                }
            }
        };
        let Some(light) = scene.lighting.lights.iter_mut().find(|l| l.name == light_name) else {
            return HttpResponse::json(
                400,
                "Bad Request",
                json!({ "ok": false, "error": format!("unknown light '{light_name}'") }),
            );
        };
        if let Some(i) = intensity {
            light.intensity = i;
        }
        if let Some(c) = light_color {
            light.color = c;
        }
        updated += 1;
    }

    // 3. Fog tweak
    let fog_density = match parse_opt_finite_f64(obj, "fog_density") {
        Ok(v) => v,
        Err(e) => return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": e })),
    };
    let fog_color = match parse_opt_rgb_f64(obj, "fog_color", true) {
        Ok(c) => c,
        Err(e) => return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": e })),
    };
    if let Some(density) = fog_density {
        if density < 0.0 {
            return HttpResponse::json(
                400,
                "Bad Request",
                json!({ "ok": false, "error": "'fog_density' must be >= 0" }),
            );
        }
        if density == 0.0 {
            scene.env.fog = None;
        } else if let Some(ref mut fog) = scene.env.fog {
            fog.density = density;
            if let Some(c) = fog_color {
                fog.color = c;
            }
        } else {
            scene.env.fog = Some(sculta_core::env::FogSpec {
                density,
                height_falloff: 0.0,
                color: fog_color.unwrap_or([0.7, 0.75, 0.85]),
                start: 0.0,
            });
        }
        updated += 1;
    } else if let Some(c) = fog_color {
        if let Some(ref mut fog) = scene.env.fog {
            fog.color = c;
            updated += 1;
        }
    }

    HttpResponse::json(200, "OK", json!({ "ok": true, "updated": updated }))
}

fn handle_session_inspect(session: Option<&SessionState>) -> HttpResponse {
    let Some(state) = session else {
        return session_disabled();
    };
    let scene = match state.lock() {
        Ok(g) => g,
        Err(resp) => return resp,
    };
    let parts = scene.part_names();
    let camera = scene.lighting.camera.as_ref().map(|c| {
        json!({
            "eye": [c.eye.x, c.eye.y, c.eye.z],
            "target": [c.target.x, c.target.y, c.target.z],
            "fov": c.fov_deg,
        })
    });
    let anim_duration = {
        let mut max_t: f32 = 0.0;
        for tr in &scene.anim.tracks {
            for k in &tr.keys {
                if k.t.is_finite() && k.t > max_t {
                    max_t = k.t;
                }
            }
        }
        for tr in &scene.anim.quat_tracks {
            for k in &tr.keys {
                if k.t.is_finite() && k.t > max_t {
                    max_t = k.t;
                }
            }
        }
        for tr in &scene.anim.scalar_tracks {
            for k in &tr.keys {
                if k.t.is_finite() && k.t > max_t {
                    max_t = k.t;
                }
            }
        }
        max_t
    };
    let mut part_details = Vec::with_capacity(parts.len());
    let mut all_watertight = true;
    let mut total_verts = 0usize;
    let mut total_faces = 0usize;
    for name in &parts {
        if let Ok(mesh) = scene.get_part(name) {
            let inv = MeshInvariants::compute(mesh);
            all_watertight &= inv.watertight;
            total_verts += inv.verts;
            total_faces += inv.faces;
            let materials: Vec<Value> = mesh
                .materials
                .iter()
                .map(|m| {
                    json!({
                        "name": m.name,
                        "color": m.color,
                        "metallic": m.metallic,
                        "roughness": m.roughness,
                    })
                })
                .collect();
            part_details.push(json!({
                "name": name,
                "verts": inv.verts,
                "faces": inv.faces,
                "bbox": {
                    "min": inv.bbox_min,
                    "max": inv.bbox_max,
                },
                "watertight": inv.watertight,
                "non_manifold_edges": inv.non_manifold_edges,
                "materials": materials,
            }));
        }
    }
    let lights: Vec<Value> = scene
        .lighting
        .lights
        .iter()
        .map(|l| {
            json!({
                "name": l.name,
                "intensity": l.intensity,
                "color": l.color,
            })
        })
        .collect();
    let fog = scene.env.fog.as_ref().map(|f| {
        json!({
            "density": f.density,
            "color": f.color,
        })
    });
    HttpResponse::json(
        200,
        "OK",
        json!({
            "ok": true,
            "part_count": parts.len(),
            "parts": parts,
            "light_count": scene.lighting.lights.len(),
            "lights": lights,
            "fog": fog,
            "has_camera": scene.lighting.camera.is_some(),
            "camera": camera,
            "anim_fps": scene.anim.fps,
            "anim_duration": anim_duration,
            "part_details": part_details,
            "qa": {
                "all_watertight": all_watertight,
                "total_verts": total_verts,
                "total_faces": total_faces,
            },
        }),
    )
}

fn handle_session_reset(session: Option<&SessionState>) -> HttpResponse {
    let Some(state) = session else {
        return session_disabled();
    };
    let mut scene = match state.lock() {
        Ok(g) => g,
        Err(resp) => return resp,
    };
    *scene = state.fresh_scene();
    HttpResponse::json(200, "OK", json!({ "ok": true }))
}

fn send_read_line_error(err: ReadLineError, is_header: bool, stream: &mut TcpStream) {
    match err {
        ReadLineError::TimedOut => {
            HttpResponse::json(408, "Request Timeout", json!({ "error": err.as_str() })).write_to(stream);
        }
        ReadLineError::TooLong if is_header => {
            HttpResponse::json(431, "Request Header Fields Too Large", json!({ "error": err.as_str() }))
                .write_to(stream);
        }
        _ => {
            HttpResponse::json(400, "Bad Request", json!({ "error": err.as_str() })).write_to(stream);
        }
    }
}

fn apply_remaining_deadline(reader: &mut BufReader<TcpStream>, deadline: Instant) -> bool {
    match deadline.checked_duration_since(Instant::now()) {
        Some(rem) if !rem.is_zero() => {
            let _ = reader.get_ref().set_read_timeout(Some(rem));
            true
        }
        _ => false,
    }
}

fn handle_connection(mut stream: TcpStream, workers: usize, session: Option<Arc<SessionState>>) {
    let deadline = Instant::now() + REQUEST_READ_DEADLINE;
    let _ = stream.set_read_timeout(Some(REQUEST_READ_DEADLINE));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));

    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });

    let mut req_line = String::new();
    match read_line_limited(&mut reader, &mut req_line, MAX_HEADER_LINE_BYTES) {
        Ok(0) => return,
        Ok(_) => {}
        Err(err) => {
            send_read_line_error(err, false, &mut stream);
            return;
        }
    }
    let parts: Vec<&str> = req_line.split_whitespace().collect();
    if parts.len() < 2 {
        HttpResponse::json(400, "Bad Request", json!({ "error": "malformed HTTP request" })).write_to(&mut stream);
        return;
    }
    let method = parts[0];
    let target = parts[1];
    let path = target.split('?').next().unwrap_or(target);

    let mut headers: HashMap<String, String> = HashMap::new();
    let mut header_lines = 0usize;
    loop {
        if !apply_remaining_deadline(&mut reader, deadline) {
            send_read_line_error(ReadLineError::TimedOut, true, &mut stream);
            return;
        }
        let mut line = String::new();
        match read_line_limited(&mut reader, &mut line, MAX_HEADER_LINE_BYTES) {
            Ok(0) => break,
            Ok(_) => {}
            Err(err) => {
                send_read_line_error(err, true, &mut stream);
                return;
            }
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        header_lines += 1;
        if header_lines > 128 {
            HttpResponse::json(431, "Request Header Fields Too Large", json!({ "error": "too many headers" })).write_to(&mut stream);
            return;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
        if headers.len() > 64 {
            HttpResponse::json(431, "Request Header Fields Too Large", json!({ "error": "too many headers" })).write_to(&mut stream);
            return;
        }
    }

    if headers
        .get("transfer-encoding")
        .is_some_and(|te| te.to_ascii_lowercase().contains("chunked"))
    {
        HttpResponse::json(501, "Not Implemented", json!({ "error": "chunked transfer-encoding not supported; send Content-Length" })).write_to(&mut stream);
        return;
    }

    let content_len: usize = match headers.get("content-length") {
        None => 0,
        Some(raw) => match raw.parse::<usize>() {
            Ok(n) => n,
            Err(_) => {
                HttpResponse::json(400, "Bad Request", json!({ "error": "invalid Content-Length header" }))
                    .write_to(&mut stream);
                return;
            }
        },
    };
    if content_len > MAX_BODY_BYTES {
        HttpResponse::json(413, "Payload Too Large", json!({ "error": format!("payload exceeds {MAX_BODY_BYTES} bytes") })).write_to(&mut stream);
        return;
    }
    if content_len > 0
        && headers
            .get("expect")
            .is_some_and(|e| e.eq_ignore_ascii_case("100-continue"))
        && (stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").is_err() || stream.flush().is_err())
    {
        return;
    }
    let mut body = vec![0u8; content_len];
    if content_len > 0 {
        let mut read_total = 0usize;
        while read_total < content_len {
            if !apply_remaining_deadline(&mut reader, deadline) {
                HttpResponse::json(408, "Request Timeout", json!({ "error": "request body read timeout" }))
                    .write_to(&mut stream);
                return;
            }
            match reader.read(&mut body[read_total..]) {
                Ok(0) => {
                    HttpResponse::json(400, "Bad Request", json!({ "error": "incomplete request body" }))
                        .write_to(&mut stream);
                    return;
                }
                Ok(n) => read_total += n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e)
                    if e.kind() == std::io::ErrorKind::TimedOut
                        || e.kind() == std::io::ErrorKind::WouldBlock =>
                {
                    HttpResponse::json(408, "Request Timeout", json!({ "error": "request body read timeout" }))
                        .write_to(&mut stream);
                    return;
                }
                Err(_) => {
                    HttpResponse::json(400, "Bad Request", json!({ "error": "incomplete request body" }))
                        .write_to(&mut stream);
                    return;
                }
            }
        }
    }

    let resp = catch_unwind(AssertUnwindSafe(|| match (method, path) {
        ("GET", "/") | ("GET", "/viewport") => HttpResponse {
            status: 200,
            reason: "OK",
            content_type: "text/html; charset=utf-8",
            headers: vec![],
            body: include_str!("viewport.html").as_bytes().to_vec(),
        },
        ("GET", "/health") => HttpResponse::json(200, "OK", json!({
            "status": "ok",
            "version": VERSION,
            "workers": workers,
            "session": session.is_some(),
        })),
        ("GET", "/spec") => {
            let query = target.split_once('?').map(|(_, q)| q).unwrap_or("");
            let topic_val = query.split('&').find_map(|kv| kv.strip_prefix("topic="));
            if let Some(topic) = topic_val.filter(|s| !s.is_empty()) {
                match spec_topic(topic) {
                    Ok(s) => HttpResponse::text(200, "OK", s.to_string()),
                    Err(e) => HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": e })),
                }
            } else if query.split('&').any(|kv| kv == "gbnf=1") {
                HttpResponse::text(200, "OK", SPEC_PIPE_GBNF.to_string())
            } else if query.split('&').any(|kv| kv == "dialect=compact") {
                HttpResponse::text(200, "OK", SPEC_COMPACT.to_string())
            } else {
                HttpResponse::text(200, "OK", SPEC_PIPE.to_string())
            }
        }
        ("POST", "/v1/eval") => handle_eval(&body),
        ("POST", "/v1/process") => handle_process(&body),
        ("POST", "/v1/session/eval") => handle_session_eval(&body, session.as_deref()),
        ("POST", "/v1/session/render") => handle_session_render(&body, session.as_deref()),
        ("POST", "/v1/session/render/reference") => {
            handle_session_render(CLI_LIT_REFERENCE_REQUEST, session.as_deref())
        }
        ("POST", "/v1/session/tweak") => handle_session_tweak(&body, session.as_deref()),
        ("GET", "/v1/session/inspect") => handle_session_inspect(session.as_deref()),
        ("POST", "/v1/session/reset") => handle_session_reset(session.as_deref()),
        _ => HttpResponse::json(
            404,
            "Not Found",
            json!({
                "ok": false,
                "error": format!("unknown route {method} {target}; valid endpoints: GET /, GET /viewport, GET /health, GET /spec, POST /v1/eval, POST /v1/process, POST /v1/session/eval, POST /v1/session/render, POST /v1/session/render/reference, POST /v1/session/tweak, GET /v1/session/inspect, POST /v1/session/reset")
            }),
        ),
    }))
    .unwrap_or_else(|payload| {
        let msg = payload
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| payload.downcast_ref::<String>().map(|s| s.as_str()))
            .unwrap_or("unknown panic");
        eprintln!("ERR: worker panic recovered on {method} {path}: {msg}");
        HttpResponse::json(500, "Internal Server Error", json!({ "ok": false, "error": "internal worker panic recovered" }))
    });

    resp.write_to(&mut stream);
}

fn send_503(mut s: TcpStream, reason: &'static str) {
    let _ = s.set_write_timeout(Some(Duration::from_millis(250)));
    let mut resp = HttpResponse::json(503, "Service Unavailable", json!({ "ok": false, "error": reason }));
    resp.headers.push(("Retry-After".to_string(), "1".to_string()));
    resp.write_to(&mut s);
}

fn main() {
    let cfg = parse_args();
    let listener = TcpListener::bind(&cfg.bind).unwrap_or_else(|e| {
        eprintln!("ERR: failed to bind {}: {e}", cfg.bind);
        std::process::exit(1);
    });
    let session = if cfg.session {
        Some(Arc::new(SessionState::new(cfg.allow_fs_import, cfg.fs_root.clone())))
    } else {
        None
    };
    eprintln!(
        "sculta-server {VERSION} listening on http://{} (workers={}, session={})",
        cfg.bind,
        cfg.workers,
        session.is_some()
    );

    // Bounded worker pool using standard library channels (zero external crates)
    let (tx, rx) = mpsc::sync_channel::<TcpStream>(cfg.workers * 8);
    let rx = Arc::new(Mutex::new(rx));
    let n_workers = cfg.workers;
    for _ in 0..n_workers {
        let r = Arc::clone(&rx);
        let session = session.clone();
        thread::spawn(move || loop {
            let conn = {
                let guard = match r.lock() {
                    Ok(g) => g,
                    Err(_) => break,
                };
                match guard.recv() {
                    Ok(s) => s,
                    Err(_) => break,
                }
            };
            let session = session.clone();
            let _ = catch_unwind(AssertUnwindSafe(|| handle_connection(conn, n_workers, session)));
        });
    }
    // Drop main's copy of rx so Disconnected fires if all workers ever exit.
    drop(rx);

    for incoming in listener.incoming() {
        match incoming {
            Ok(stream) => match tx.try_send(stream) {
                Ok(()) => {}
                Err(mpsc::TrySendError::Full(s)) => send_503(s, "worker queue saturated"),
                Err(mpsc::TrySendError::Disconnected(s)) => send_503(s, "worker pool unavailable"),
            },
            Err(e) => {
                eprintln!("WARN: accept failed: {e}");
                thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issue_490_http_reports_perturbed_boolean() {
        let code = "p=box(2,2,2)|add(box(1,1,1)|rot(0,0,0.0000001),at=(1.499999,1,1.5))";
        for (strict, format, expected) in [
            (true, "json", 422),
            (true, "stl", 422),
            (false, "json", 200),
            (false, "stl", 422),
            (false, "glb", 422),
        ] {
            let request = json!({"code":code, "strict":strict, "format":format});
            let response = handle_eval(request.to_string().as_bytes());
            assert_eq!(response.status, expected);
            let payload: Value = serde_json::from_slice(&response.body).expect("JSON");
            assert!(payload.to_string().contains("SCULTA_BOOLEAN_APPROXIMATE"), "{payload}");
            if expected == 200 {
                assert_eq!(payload["boolean_approximate"], true);
            } else {
                assert_eq!(payload["ok"], false);
            }
        }
        let exact = json!({"code":"p=box(2,2,2)|add(box(2,2,2),at=(1,0,0))","strict":true,"format":"json"});
        let payload: Value = serde_json::from_slice(&handle_eval(exact.to_string().as_bytes()).body).expect("JSON");
        assert_eq!(payload["boolean_approximate"], json!(false));
    }

    use std::io::Cursor;

    #[test]
    fn read_line_limited_handles_multibyte_utf8_across_buffer_chunks() {
        // Split a 3-byte UTF-8 char ('€' = E2 82 AC) across 2-byte BufReader chunks.
        let payload = "X-Test: €uro\r\n".as_bytes();
        let mut reader = BufReader::with_capacity(2, Cursor::new(payload));
        let mut line = String::new();
        let n = read_line_limited(&mut reader, &mut line, 1024).expect("must decode split UTF-8");
        assert_eq!(n, payload.len());
        assert_eq!(line, "X-Test: €uro\r\n");
    }

    #[test]
    fn read_line_limited_distinguishes_too_long_and_invalid_utf8() {
        let mut line = String::new();
        let mut r1 = BufReader::new(Cursor::new(b"abcdef\n"));
        assert_eq!(read_line_limited(&mut r1, &mut line, 4), Err(ReadLineError::TooLong));

        let mut r2 = BufReader::new(Cursor::new(b"\xff\xfe\n"));
        assert_eq!(read_line_limited(&mut r2, &mut line, 32), Err(ReadLineError::InvalidUtf8));
    }

    #[test]
    fn parse_worker_count_clamps_zero_and_huge_values() {
        assert_eq!(parse_worker_count(Some("0"), 4), 1);
        assert_eq!(parse_worker_count(Some("999999"), 4), 64);
        assert_eq!(parse_worker_count(Some("abc"), 4), 4);
        assert_eq!(parse_worker_count(None, 4), 4);
        assert_eq!(parse_worker_count(Some("8"), 4), 8);
    }

    fn base64_encode(bytes: &[u8]) -> String {
        const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in bytes.chunks(3) {
            let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | (u32::from(b) << (16 - 8 * i)));
            for i in 0..4 {
                if i <= chunk.len() {
                    out.push(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize] as char);
                } else {
                    out.push('=');
                }
            }
        }
        out
    }

    #[test]
    fn process_converts_glb_metres_to_the_requested_unit() {
        use sculta_core::export::export_mesh_bytes;
        use sculta_core::math::Vec3;
        use sculta_core::primitives::make_box;

        let process = |in_fmt: &str, asset: &[u8], out_fmt: &str, unit: &str| {
            let body = json!({
                "asset_base64": base64_encode(asset),
                "input_format": in_fmt,
                "output_format": out_fmt,
                "unit": unit,
            });
            let resp = handle_process(body.to_string().as_bytes());
            assert_eq!(resp.status, 200, "{in_fmt}->{out_fmt} unit={unit}");
            sculta_core::import::import_mesh_bytes(&resp.body, out_fmt).unwrap().aabb().size()
        };
        let close = |a: Vec3, b: Vec3| (a - b).len() < 1e-6 * b.len();

        // A GLB is in metres on both ends, so GLB -> GLB keeps its size for every unit.
        let glb = export_mesh_bytes(&make_box(0.1, 0.2, 0.3, 1), "glb").unwrap();
        let metres = sculta_core::import::read_glb_bytes(&glb).unwrap().aabb().size();
        for unit in ["m", "cm", "mm", "in"] {
            let size = process("glb", &glb, "glb", unit);
            assert!(close(size, metres), "unit={unit}: {size:?} != {metres:?}");
        }
        // Unit-less STL output carries the model in the requested unit.
        assert!(close(process("glb", &glb, "stl", "mm"), metres * 1000.0));
        // Unit-less STL input is already in model units and is left alone.
        let stl = export_mesh_bytes(&make_box(10.0, 20.0, 30.0, 1), "stl").unwrap();
        let size = process("stl", &stl, "stl", "mm");
        assert!(close(size, Vec3::new(10.0, 20.0, 30.0)), "{size:?}");
    }

    #[test]
    fn handle_connection_supports_expect_100_continue_and_rejects_bad_content_length() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let srv = thread::spawn(move || {
            for _ in 0..2 {
                let (stream, _) = listener.accept().unwrap();
                handle_connection(stream, 2, None);
            }
        });

        // 1. Expect: 100-continue POST /v1/eval
        let mut c1 = TcpStream::connect(addr).unwrap();
        c1.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let body = r#"{"code":"p = box(1,1,1)"}"#;
        write!(
            c1,
            "POST /v1/eval HTTP/1.1\r\nHost: localhost\r\nExpect: 100-continue\r\nContent-Length: {}\r\n\r\n",
            body.len()
        )
        .unwrap();
        let mut interim = [0u8; 25];
        c1.read_exact(&mut interim).unwrap();
        assert_eq!(&interim, b"HTTP/1.1 100 Continue\r\n\r\n");
        c1.write_all(body.as_bytes()).unwrap();
        let mut resp1 = String::new();
        c1.read_to_string(&mut resp1).unwrap();
        assert!(resp1.starts_with("HTTP/1.1 200 OK\r\n"), "got: {resp1}");

        // 2. Malformed Content-Length -> 400 Bad Request
        let mut c2 = TcpStream::connect(addr).unwrap();
        c2.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        c2.write_all(b"POST /v1/eval HTTP/1.1\r\nHost: localhost\r\nContent-Length: nope\r\n\r\n")
            .unwrap();
        let mut resp2 = String::new();
        c2.read_to_string(&mut resp2).unwrap();
        assert!(resp2.starts_with("HTTP/1.1 400 Bad Request\r\n"), "got: {resp2}");

        srv.join().unwrap();
    }

    #[test]
    fn session_eval_persists_parts_across_calls_and_resets() {
        let state = SessionState::new(false, None);
        let eval = |code: &str| {
            let body = json!({ "code": code, "dialect": "pipe", "strict": true }).to_string();
            handle_session_eval(body.as_bytes(), Some(&state))
        };

        let r1 = eval("p = box(2, 2, 2)");
        assert_eq!(r1.status, 200, "{}", String::from_utf8_lossy(&r1.body));
        let r2 = eval("s = sphere(1)");
        assert_eq!(r2.status, 200, "{}", String::from_utf8_lossy(&r2.body));

        let inspect = handle_session_inspect(Some(&state));
        assert_eq!(inspect.status, 200);
        let payload: Value = serde_json::from_slice(&inspect.body).expect("JSON");
        assert_eq!(payload["part_count"], 2, "{payload}");
        assert_eq!(payload["parts"], json!(["p", "s"]), "{payload}");

        let render = handle_session_render(
            json!({ "width": 64, "height": 64, "aa": 1, "shadows": false }).to_string().as_bytes(),
            Some(&state),
        );
        assert_eq!(render.status, 200, "{}", String::from_utf8_lossy(&render.body));
        assert!(render.body.starts_with(b"\x89PNG"), "render did not return PNG magic");

        let reset = handle_session_reset(Some(&state));
        assert_eq!(reset.status, 200);
        let inspect_after = handle_session_inspect(Some(&state));
        assert_eq!(inspect_after.status, 200);
        let payload_after: Value = serde_json::from_slice(&inspect_after.body).expect("JSON");
        assert_eq!(payload_after["part_count"], 0, "{payload_after}");
    }

    #[test]
    fn cli_reference_route_matches_native_lit_png_with_scripted_cut() {
        use sculta_core::lit_render::{
            render_lit_png_bytes_with_opts, LitRenderOptions, RenderEngine, RenderView,
        };

        let state = Arc::new(SessionState::new(false, None));
        let request = json!({
            "code": "p = box(1.6, 0.7, 1.25)\n\
                     camera(eye=(3,4,0.9), target=(0,0,0), fov=70)\n\
                     camera_named(\"detail\", eye=(3,-2,2.5), target=(0,0,0), fov=35)\n\
                     cut(0, \"detail\")"
        });
        let eval = handle_session_eval(request.to_string().as_bytes(), Some(&state));
        assert_eq!(eval.status, 200, "{}", String::from_utf8_lossy(&eval.body));

        let expected = {
            let scene = state.lock().unwrap_or_else(|_| panic!("session lock poisoned"));
            assert_eq!(
                scene.lighting.active_camera_at(0.0).map(|camera| camera.name.as_str()),
                Some("detail")
            );
            render_lit_png_bytes_with_opts(
                &scene,
                512,
                512,
                2,
                true,
                0.0,
                LitRenderOptions {
                    engine: RenderEngine::Raster,
                    samples: 1,
                    denoise: false,
                    clay_override: false,
                    film_transparent: false,
                    view: RenderView::Beauty,
                },
            )
            .expect("native lit PNG")
        };

        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback listener");
        let addr = listener.local_addr().expect("bound address");
        let worker = thread::spawn(move || {
            let (stream, _) = listener.accept().expect("HTTP connection");
            handle_connection(stream, 1, Some(state));
        });
        let mut client = TcpStream::connect(addr).expect("connect to reference route");
        client.set_read_timeout(Some(Duration::from_secs(10))).expect("set HTTP timeout");
        client
            .write_all(b"POST /v1/session/render/reference HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\n\r\n")
            .expect("write request");
        let mut response = Vec::new();
        client.read_to_end(&mut response).expect("read reference PNG");
        worker.join().expect("HTTP worker");
        let header_end = response.windows(4).position(|bytes| bytes == b"\r\n\r\n").expect("HTTP headers");
        let headers = std::str::from_utf8(&response[..header_end]).expect("HTTP header text");
        assert!(headers.starts_with("HTTP/1.1 200 OK\r\n"), "{headers}");
        assert!(headers.contains("\r\nContent-Type: image/png\r\n"), "{headers}");
        assert!(
            response[header_end + 4..] == expected,
            "reference pixels and PNG encoding must match the native lit render"
        );
    }

    #[test]
    fn viewport_html_includes_required_endpoints() {
        let html = include_str!("viewport.html");
        assert!(!html.is_empty(), "viewport.html must not be empty");
        assert!(html.contains("/v1/session/render"));
        assert!(html.contains("/v1/session/render/reference"));
        assert!(html.contains("/v1/session/inspect"));
        assert!(html.contains("/v1/session/eval"));
        assert!(html.contains("/v1/session/tweak"));
        assert!(html.contains("jpeg"));
    }
}
