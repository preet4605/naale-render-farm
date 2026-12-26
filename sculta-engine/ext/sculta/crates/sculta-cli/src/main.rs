//! sculta: Unix-composable headless 3D modeling CLI for AI agents.

use sculta_core::lit_render::RenderEngine;
use sculta_core::render_quality::QualityTier;
use sculta_core::{LintOptions, LintProfile, MeshInvariants, Scene, Unit};
use sculta_lang::{
    eval_script_typed, spec_topic, Dialect, SPEC_COMPACT, SPEC_PIPE, SPEC_PIPE_GBNF,
};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process;

mod animation;
mod asset_kit;
mod camera;
mod bake_normal;
mod relief;
mod transfer_normals;
mod game_export;
mod sculpt;
mod roundtrip;
mod texture;

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Write one line to stdout, returning `false` cleanly when a downstream pipe (`head`, `grep -q`, etc.) closes early.
fn write_stdout_line(line: &str) -> bool {
    let mut out = io::stdout().lock();
    match writeln!(out, "{line}").and_then(|()| out.flush()) {
        Ok(()) => true,
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => false,
        Err(e) => {
            eprintln!("ERR: stdout write failed: {e}");
            process::exit(1);
        }
    }
}

const SCRIPT_OPTIONS: &str = "[--dialect|-d pipe|compact] [--unit|-u UNIT] [--strict|--no-strict] [--no-fs] [--allow-import-dir|--fs-root DIR] [--json] [--critique] [--profile general|mechanical|print] [--raw-box] [--contact-tolerance LEN] [--report-disjoint] [--scene] [--pivot origin|center|base] [--smooth DEG]";
const PREVIEW_OPTIONS: &str = "[--size PX] [--width PX] [--height PX] [--view quad|front|back|right|left|top|iso]";

fn command_usage(cmd: &str) -> Option<String> {
    let options = match cmd {
        "transfer-normals" => return Some(format!("sculta {}", transfer_normals::USAGE)),
        "bake-normal" => return Some(format!("sculta {}", bake_normal::USAGE)),
        "bake-relief" => return Some(format!("sculta {}", relief::BAKE)),
        "apply-relief" => return Some(format!("sculta {}", relief::APPLY)),
        "kit" => return Some(format!("sculta {}", asset_kit::USAGE)),
        "animation" => return Some(format!("sculta {}", animation::USAGE)),
        "sculpt" => return Some(format!("sculta {}", sculpt::USAGE)),
        "texture" => return Some(format!("sculta {}", texture::USAGE)),
        "roundtrip" => return Some(format!("sculta {}", roundtrip::USAGE)),
        "game-export" => return Some(format!("sculta {}", game_export::USAGE)),
        "asset-factory" => return Some(format!("sculta {}", game_export::factory::USAGE)),
        "eval" | "lint" => format!(
            "{SCRIPT_OPTIONS} [--out|-o FILE] [--render PNG] [--draw SVG] {PREVIEW_OPTIONS} [file|-]"
        ),
        "render" => format!(
            "{SCRIPT_OPTIONS} (--out|-o|--render) PNG [--draw SVG] [{PREVIEW_OPTIONS} | --camera FILE] [--lit] [--optics FILE.json] [--quality mobile|balanced|cinematic] [--aa 1|2|4] [--no-shadows] [--clay] [--pass beauty|clay|normals|albedo|depth|wireframe|authored-occlusion] [--transparent] [--engine raster|pt] [--samples N] [--denoise|--no-denoise] [--frames A..B] [--fps N] [--pipe] [file|-]"
        ),
        "draw" => format!(
            "{SCRIPT_OPTIONS} (--out|-o|--draw) SVG [--render PNG] {PREVIEW_OPTIONS} [file|-]"
        ),
        "inspect" => "[--unit|-u m|cm|mm|um|in|ft] [--yup|--no-yup] [--json] <file.(glb|obj|stl)>".into(),
        "hash" => "[--dialect|-d pipe|compact] [--unit|-u UNIT] [file|-]".into(),
        "diff" => "[--dialect|-d pipe|compact] [--unit|-u UNIT] [--json] <a.sculta> <b.sculta>".into(),
        "spec" => "[--dialect|-d pipe|compact] [--topic|-t TOPIC | TOPIC] [--gbnf]".into(),
        "version" => return Some("sculta version | sculta --version | sculta -V".into()),
        _ => return None,
    };
    Some(format!("sculta {cmd} {options}"))
}

fn print_help() {
    let general_gap = LintOptions::for_profile(LintProfile::General).grazing_ratio;
    let mechanical_gap = LintOptions::for_profile(LintProfile::Mechanical).grazing_ratio;
    let usage = ["eval", "lint", "render", "draw", "kit", "animation", "sculpt", "texture", "roundtrip", "game-export", "asset-factory", "transfer-normals", "bake-normal", "bake-relief", "apply-relief", "inspect", "hash", "diff", "spec", "version"]
        .iter()
        .filter_map(|cmd| command_usage(cmd))
        .collect::<Vec<_>>()
        .join("\n  ");
    write_stdout_line(&format!(
        "sculta {VERSION} — pure-Rust headless 3D polyhedral modeling engine for AI agents\n\n\
         USAGE:\n  {usage}\n  sculta help [subcommand]\n  sculta --help\n\n\
         KEY OPTIONS:\n\
           --scene               Export/render/draw ALL named parts together\n\
                                 (default without --scene exports ONLY the last-modified part)\n\
           --out, -o FILE        Write a mesh or PNG. Repeat or separate paths with commas for eval and lint.\n\
           --render PNG          Render studio preview PNG (combine with --scene for full assembly)\n\
           --view VIEW           Preview angle: quad|front|back|right|left|top|iso (default: quad)\n\
           --size PX             Preview PNG size in pixels (default: 512)\n\
           --width PX            Output width in pixels 1..=4096 (overrides --size width)\n\
           --height PX           Output height in pixels 1..=4096 (overrides --size height)\n\
           --camera FILE         Render one JSON camera frame (eye, target, up, width, height,\n\
                                 and ortho_height or fov_y_degrees)\n\
           --lit                Render with scene lights, camera and sky (PBR shading, shadows, AgX tonemap)\n\
           --aa N               Anti-aliasing samples per axis for --lit: 1, 2 or 4 (default: 2)\n\
           --optics FILE.json   Opt-in native raster optics look (editable, version 1)\n\
           --quality MODE       Explicit mobile|balanced|cinematic raster quality budget\n\
           --no-shadows         Disable sun shadows for --lit\n\
           --clay               Render with neutral clay material override\n\
           --pass PASS          Render view/AOV: beauty|clay|normals|albedo|depth|wireframe|authored-occlusion (default: beauty)\n\
           --transparent        Render with transparent background alpha\n\
           --engine raster|pt   Render engine: raster or pt (default: raster)\n\
           --samples N          Samples per pixel 1..=4096 (default: 1)\n\
           --denoise            Enable denoiser (default: --no-denoise)\n\
           --frames A..B        Render inclusive frame range A..=B at t = f / fps (requires --lit)\n\
           --fps N              Frame rate 1..=240 for --frames (default: 24, requires --lit)\n\
           --pipe               Write raw RGB24 pixels to stdout (requires --lit)\n\
           --draw SVG            Emit 3-view orthographic blueprint SVG (combine with --scene for full assembly)\n\
           --unit, -u UNIT       Model unit: m|cm|mm|um|in|ft (default: m)\n\
           --strict/--no-strict  Enforce watertight manifold geometry and reject perturbed Boolean results (default: --strict)\n\
           --critique            Run deterministic craftsmanship lint & assembly contact checks\n\
           --contact-tolerance L Absolute NEAR_GAP window in model units\n\
                                 (default: {general_gap:e} * each pair's bounding-box diagonal, {mechanical_gap:e} with --profile mechanical|print)\n\
           --report-disjoint     Also list DISJOINT pairs in the contact graph\n\
           --json                Emit machine-readable JSON observation to stdout\n\
           --pivot MODE          glTF node origin for every part: origin|center|base (default: origin)\n\
           --smooth DEG          Default auto-smooth angle for parts that never call smooth()/flat() (0 = flat)\n\
         \n\
         EXAMPLES:\n\
           sculta eval --scene --out scene.glb --render preview.png scene.sculta\n\
           sculta spec --topic deform     # also: curves, uv, remesh, scene\n\
         \n\
         EXIT CODES:\n\
           0  Success\n\
           1  Script, I/O, or export error\n\
           2  Invalid CLI usage or flag\n\
           3  Strict manifold/invariant check failed"
    ));
}

// A following flag cannot be an option value. Leave negative numbers and "-" alone.
fn option_value(args: &[String], i: usize) -> Option<&str> {
    let value = args.get(i + 1)?;
    if value.starts_with("--") || matches!(value.as_bytes(), [b'-', c] if c.is_ascii_alphabetic()) {
        return None;
    }
    Some(value)
}

fn set_input_file(input: &mut Option<String>, arg: &str) {
    if input.is_some() {
        eprintln!("ERR: unexpected extra input file '{arg}' (only one script file is accepted)");
        process::exit(2);
    }
    *input = Some(arg.to_string());
}

fn is_help(arg: &str) -> bool {
    matches!(arg, "--help" | "-h")
}

fn unknown_command(cmd: &str) -> ! {
    if cmd == "docs" {
        eprintln!("ERR: unknown subcommand 'docs'. Run `sculta spec` for the language reference or `sculta --help` for usage.");
    } else {
        eprintln!("ERR: unknown subcommand '{cmd}'. Run `sculta --help`.");
    }
    process::exit(2);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        print_help();
        return;
    };
    if is_help(cmd)
        || (cmd == "help" && args.get(1).is_none_or(|arg| is_help(arg) || arg == "help"))
    {
        print_help();
        return;
    }
    let help_flag = args[1..].iter().take_while(|arg| arg.as_str() != "--").any(|arg| is_help(arg));
    if cmd == "help" || (!matches!(cmd, "--version" | "-V") && help_flag) {
        let topic = if cmd == "help" { &args[1] } else { cmd };
        let usage = command_usage(topic).unwrap_or_else(|| unknown_command(topic));
        write_stdout_line(&format!("USAGE:\n  {usage}\n\n  -h, --help  Print this help"));
        return;
    }

    match cmd {
        "transfer-normals" => {
            match transfer_normals::run(&args[1..]) {
                Ok(value) => { write_stdout_line(&value.to_string()); }
                Err(error) => { eprintln!("ERR: {error}"); process::exit(1); }
            }
            return;
        }
        "bake-relief" | "apply-relief" => {
            match relief::run(cmd == "bake-relief",&args[1..]) {
                Ok(value) => { write_stdout_line(&value.to_string()); },
                Err(error)=>{eprintln!("ERR: {error}");process::exit(1);}
            }
            return;
        }
        "bake-normal" => {
            match bake_normal::run(&args[1..]) {
                Ok(value) => { write_stdout_line(&value.to_string()); }
                Err(error) => { eprintln!("ERR: {error}"); process::exit(1); }
            }
            return;
        }
        "asset-factory" => {
            match game_export::factory::run(&args[1..]) {
                Ok(value) => { write_stdout_line(&value.to_string()); }
                Err(error) => { eprintln!("ERR: {error}"); process::exit(1); }
            }
            return;
        }
        "game-export" => {
            match game_export::run(&args[1..]) {
                Ok(value) => { write_stdout_line(&value.to_string()); }
                Err(error) => { eprintln!("ERR: {error}"); process::exit(1); }
            }
            return;
        }
        "roundtrip" => {
            match roundtrip::run(&args[1..]) {
                Ok(value) => { write_stdout_line(&value.to_string()); }
                Err(error) => { eprintln!("ERR: {error}"); process::exit(1); }
            }
            return;
        }
        "texture" => {
            match texture::run(&args[1..]) {
                Ok(value) => { write_stdout_line(&value.to_string()); }
                Err(error) => { eprintln!("ERR: {error}"); process::exit(1); }
            }
            return;
        }
        "sculpt" => {
            match sculpt::run(&args[1..]) {
                Ok(value) => { write_stdout_line(&value.to_string()); }
                Err(error) => { eprintln!("ERR: {error}"); process::exit(1); }
            }
            return;
        }
        "animation" => {
            match animation::run(&args[1..]) {
                Ok(value) => { write_stdout_line(&value.to_string()); }
                Err(error) => { eprintln!("ERR: {error}"); process::exit(1); }
            }
            return;
        }
        "kit" => {
            match asset_kit::run(&args[1..]) {
                Ok(value) => { write_stdout_line(&value.to_string()); }
                Err(error) => { eprintln!("ERR: {error}"); process::exit(1); }
            }
            return;
        }
        "version" | "--version" | "-V" => {
            write_stdout_line(&format!("sculta {VERSION}"));
            return;
        }
        "spec" => {
            let mut dialect = Dialect::Pipe;
            let mut gbnf = false;
            let mut topic: Option<String> = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--dialect" | "-d" => {
                        if option_value(&args, i).is_none() {
                            eprintln!("ERR: --dialect requires value (pipe|compact)");
                            process::exit(2);
                        }
                        dialect = Dialect::parse_name(&args[i + 1]).unwrap_or_else(|e| {
                            eprintln!("ERR: {e}");
                            process::exit(2);
                        });
                        i += 2;
                    }
                    "--topic" | "-t" => {
                        if option_value(&args, i).is_none() {
                            eprintln!("ERR: --topic requires value (deform|curves|uv|remesh|scene)");
                            process::exit(2);
                        }
                        topic = Some(args[i + 1].clone());
                        i += 2;
                    }
                    "--gbnf" => {
                        gbnf = true;
                        i += 1;
                    }
                    arg if arg.starts_with('-') => {
                        eprintln!("ERR: unknown flag '{arg}' for `sculta spec`. Run `sculta --help`.");
                        process::exit(2);
                    }
                    arg if topic.is_none() => {
                        topic = Some(arg.to_string());
                        i += 1;
                    }
                    arg => {
                        eprintln!("ERR: unexpected argument '{arg}' for `sculta spec`. Run `sculta --help`.");
                        process::exit(2);
                    }
                }
            }
            if let Some(t) = topic {
                match spec_topic(&t) {
                    Ok(s) => {
                        write_stdout_line(s);
                    }
                    Err(e) => {
                        eprintln!("ERR: {e}");
                        process::exit(2);
                    }
                }
            } else if gbnf {
                write_stdout_line(SPEC_PIPE_GBNF);
            } else {
                write_stdout_line(match dialect {
                    Dialect::Pipe => SPEC_PIPE,
                    Dialect::Compact => SPEC_COMPACT,
                });
            }
            return;
        }
        "inspect" => {
            let mut unit = Unit::default();
            let mut as_json = false;
            let mut yup: Option<bool> = None;
            let mut mesh_file: Option<String> = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--unit" | "-u" => {
                        if option_value(&args, i).is_none() {
                            eprintln!("ERR: --unit requires value (m|cm|mm|um|in|ft)");
                            process::exit(2);
                        }
                        unit = Unit::parse(&args[i + 1]).unwrap_or_else(|e| {
                            eprintln!("ERR: {e}");
                            process::exit(2);
                        });
                        i += 2;
                    }
                    "--json" => {
                        as_json = true;
                        i += 1;
                    }
                    "--yup" => {
                        yup = Some(true);
                        i += 1;
                    }
                    "--no-yup" => {
                        yup = Some(false);
                        i += 1;
                    }
                    arg if arg.starts_with('-') => {
                        eprintln!("ERR: unknown flag '{arg}' for `sculta inspect`. Run `sculta --help`.");
                        process::exit(2);
                    }
                    arg if mesh_file.is_none() => {
                        mesh_file = Some(arg.to_string());
                        i += 1;
                    }
                    arg => {
                        eprintln!("ERR: unexpected extra argument '{arg}' for `sculta inspect`");
                        process::exit(2);
                    }
                }
            }
            let Some(path_str) = mesh_file else {
                eprintln!("ERR: `sculta inspect` requires a mesh file (.glb, .obj, or .stl)");
                process::exit(2);
            };
            let path = PathBuf::from(&path_str);
            let t0 = std::time::Instant::now();
            let mut scene = Scene::new();
            scene.unit = unit;
            // A GLB with several nodes is welded node by node, as `eval --scene` wrote it, so two
            // parts that touch do not share a vertex and each node is checked on its own.
            let is_glb = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("glb"));
            let loaded = match is_glb.then(|| scene.load_glb_parts(&path_str, yup)) {
                Some(Ok(parts)) => {
                    let mut parts = parts.into_iter();
                    let (name, mut mesh) = parts.next().expect("successful GLB import has a mesh");
                    let mut invs = Vec::new();
                    if !parts.as_slice().is_empty() {
                        invs.push((name, MeshInvariants::compute(&mesh)));
                        for (name, part) in parts {
                            invs.push((name, MeshInvariants::compute(&part)));
                            mesh.append_mesh(&part);
                        }
                    }
                    Ok((mesh, invs))
                }
                // Helper-only GLBs have no visual nodes. Keep the original mesh import for them.
                _ => scene.load_asset_mesh_with_opts(&path_str, yup).map(|mesh| (mesh, Vec::new())),
            };
            match loaded {
                Ok((mesh, part_invs)) => {
                    let inv = MeshInvariants::compute(&mesh);
                    let feats = sculta_core::features::extract_features(&mesh);
                    let ms = t0.elapsed().as_secs_f64() * 1000.0;
                    let name = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("mesh");
                    // One line per node; the tags line is left out, it only repeats `imported`.
                    let part_lines: String = part_invs
                        .iter()
                        .filter_map(|(n, i)| Some(format!("\n  {}", i.summary_line(n).lines().next()?)))
                        .collect();
                    let summary = if is_glb {
                        std::fs::read(&path_str)
                            .ok()
                            .and_then(|bytes| sculta_core::import::summarize_glb(&bytes).ok())
                    } else {
                        None
                    };
                    let mut text = format!(
                        "OK [{ms:.2}ms]\n{}{part_lines}\n{}",
                        inv.summary_line(name),
                        feats.summary(name, unit)
                    );
                    if let Some(s) = summary {
                        if s.lights + s.cameras + s.animations + s.skins + s.morph_targets > 0
                            || s.has_sky
                        {
                            let sky = if s.has_sky { "yes" } else { "no" };
                            text.push_str(&format!(
                                "\nscene: {} nodes, {} lights, {} cameras, sky {sky}, {} animations, {} skins, {} morph targets",
                                s.nodes, s.lights, s.cameras, s.animations, s.skins, s.morph_targets
                            ));
                        }
                    }
                    if as_json {
                        let mut report = serde_json::json!({
                            "ok": true,
                            "elapsed_ms": ms,
                            "part": name,
                            "unit": unit.symbol(),
                            "invariants": inv,
                            "features": feats,
                            "text": text,
                        });
                        if !part_invs.is_empty() {
                            report["parts"] = part_invs
                                .iter()
                                .map(|(n, i)| serde_json::json!({ "name": n, "invariants": i }))
                                .collect();
                        }
                        if let Some(s) = summary {
                            if let Ok(val) = serde_json::to_value(s) {
                                report["summary"] = val;
                            }
                        }
                        write_stdout_line(&report.to_string());
                    } else {
                        write_stdout_line(&text);
                    }
                }
                Err(e) => {
                    if as_json {
                        write_stdout_line(&serde_json::json!({ "ok": false, "error": e }).to_string());
                    } else {
                        eprintln!("ERR: {e}");
                    }
                    process::exit(1);
                }
            }
            return;
        }
        "hash" => {
            let mut dialect = Dialect::Pipe;
            let mut unit: Option<Unit> = None;
            let mut in_file: Option<String> = None;
            let mut options_ended = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--" if !options_ended => {
                        options_ended = true;
                        i += 1;
                    }
                    arg if options_ended => {
                        set_input_file(&mut in_file, arg);
                        i += 1;
                    }
                    "--dialect" | "-d" => {
                        dialect = parse_dialect_arg(&args, i);
                        i += 2;
                    }
                    "--unit" | "-u" => {
                        unit = Some(parse_unit_arg(&args, i));
                        i += 2;
                    }
                    arg if arg.starts_with('-') && arg != "-" => {
                        eprintln!("ERR: unknown flag '{arg}' for `sculta hash`. Run `sculta --help`.");
                        process::exit(2);
                    }
                    arg => {
                        set_input_file(&mut in_file, arg);
                        i += 1;
                    }
                }
            }
            let scene = eval_to_scene(in_file.as_deref(), dialect, unit).unwrap_or_else(|e| {
                eprintln!("ERR: {e}");
                process::exit(1);
            });
            let bytes = scene.export_scene_glb_bytes(true).unwrap_or_else(|e| {
                eprintln!("ERR: {e}");
                process::exit(1);
            });
            write_stdout_line(&format!("fnv1a64:{:016x}", fnv1a64(&bytes)));
            return;
        }
        "diff" => {
            let mut dialect = Dialect::Pipe;
            let mut unit: Option<Unit> = None;
            let mut as_json = false;
            let mut file_a: Option<String> = None;
            let mut file_b: Option<String> = None;
            let mut options_ended = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--" if !options_ended => {
                        options_ended = true;
                        i += 1;
                    }
                    arg if !options_ended && (arg == "--dialect" || arg == "-d") => {
                        dialect = parse_dialect_arg(&args, i);
                        i += 2;
                    }
                    arg if !options_ended && (arg == "--unit" || arg == "-u") => {
                        unit = Some(parse_unit_arg(&args, i));
                        i += 2;
                    }
                    "--json" if !options_ended => {
                        as_json = true;
                        i += 1;
                    }
                    arg if !options_ended && arg.starts_with('-') => {
                        eprintln!("ERR: unknown flag '{arg}' for `sculta diff`. Run `sculta --help`.");
                        process::exit(2);
                    }
                    arg => {
                        if file_a.is_none() {
                            file_a = Some(arg.to_string());
                        } else if file_b.is_none() {
                            file_b = Some(arg.to_string());
                        } else {
                            eprintln!("ERR: unexpected extra argument '{arg}' for `sculta diff`");
                            process::exit(2);
                        }
                        i += 1;
                    }
                }
            }
            let (Some(path_a), Some(path_b)) = (file_a, file_b) else {
                eprintln!("ERR: `sculta diff` requires two script files (<a.sculta> <b.sculta>)");
                process::exit(2);
            };
            let fail_diff = |e: String| -> ! {
                let single_line = e.replace(['\r', '\n'], " ");
                eprintln!("ERR: {single_line}");
                process::exit(2);
            };
            let scene_a =
                eval_to_scene(Some(&path_a), dialect, unit).unwrap_or_else(|e| fail_diff(e));
            let scene_b =
                eval_to_scene(Some(&path_b), dialect, unit).unwrap_or_else(|e| fail_diff(e));
            let obs_a = scene_a.observe(0.0, None);
            let obs_b = scene_b.observe(0.0, Some(&obs_a.parts));
            let diff_lines: Vec<&str> = if obs_b.diff.is_empty() {
                Vec::new()
            } else {
                obs_b.diff.lines().collect()
            };
            if as_json {
                write_stdout_line(&serde_json::json!({ "ok": true, "diff": diff_lines }).to_string());
            } else if diff_lines.is_empty() {
                write_stdout_line("no differences");
            } else {
                for line in diff_lines {
                    write_stdout_line(line);
                }
            }
            return;
        }
        "eval" | "lint" | "render" | "draw" => {}
        other => unknown_command(other),
    }

    let is_lint_cmd = args[0] == "lint";
    let is_render_cmd = args[0] == "render";
    let is_draw_cmd = args[0] == "draw";
    let mut dialect = Dialect::Pipe;
    let mut unit: Option<Unit> = None;
    let mut export_settings = sculta_core::ExportSettings::default();
    let mut strict = true;
    let mut allow_fs_import = true;
    let mut fs_import_root: Option<PathBuf> = None;
    let mut critique = is_lint_cmd;
    let mut lint_profile = LintProfile::General;
    let mut include_raw_box = false;
    let mut contact_tolerance: Option<f64> = None;
    let mut report_disjoint = false;
    let mut as_json = false;
    let mut export_scene = false;
    let mut out_paths: Vec<PathBuf> = Vec::new();
    let mut render_path: Option<PathBuf> = None;
    let mut draw_path: Option<PathBuf> = None;
    let mut render_size: usize = 512;
    let mut render_width: Option<usize> = None;
    let mut render_height: Option<usize> = None;
    let mut render_view: String = "quad".into();
    let mut camera_path = None;
    let mut lit_render = false;
    let mut optics_path: Option<String> = None;
    let mut quality: Option<QualityTier> = None;
    let mut lit_aa: u32 = 2;
    let mut lit_shadows = true;
    let mut clay = false;
    let mut render_pass = sculta_core::lit_render::RenderView::Beauty;
    let mut transparent = false;
    let mut engine = RenderEngine::Raster;
    let mut samples: u32 = 1;
    let mut denoise = false;
    let mut frames: Option<(u64, u64)> = None;
    let mut fps: u32 = 24;
    let mut fps_set = false;
    let mut pipe_render = false;
    let mut preset_option = false;
    let mut in_file: Option<String> = None;
    let mut options_ended = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--" if !options_ended => {
                options_ended = true;
                i += 1;
            }
            arg if options_ended => {
                set_input_file(&mut in_file, arg);
                i += 1;
            }
            "--dialect" | "-d" => {
                if option_value(&args, i).is_none() {
                    eprintln!("ERR: --dialect requires value (pipe|compact)");
                    process::exit(2);
                }
                dialect = Dialect::parse_name(&args[i + 1]).unwrap_or_else(|e| {
                    eprintln!("ERR: {e}");
                    process::exit(2);
                });
                i += 2;
            }
            "--unit" | "-u" => {
                if option_value(&args, i).is_none() {
                    eprintln!("ERR: --unit requires value (m|cm|mm|um|in|ft)");
                    process::exit(2);
                }
                unit = Some(Unit::parse(&args[i + 1]).unwrap_or_else(|e| {
                    eprintln!("ERR: {e}");
                    process::exit(2);
                }));
                i += 2;
            }
            "--out" | "-o" => {
                if option_value(&args, i).is_none() {
                    eprintln!("ERR: --out requires path");
                    process::exit(2);
                }
                if is_render_cmd {
                    render_path = Some(PathBuf::from(&args[i + 1]));
                } else if is_draw_cmd {
                    draw_path = Some(PathBuf::from(&args[i + 1]));
                } else {
                    for part in args[i + 1].split(',') {
                        let p = part.trim();
                        if p.is_empty() {
                            eprintln!("ERR: --out list contains an empty path ('{}')", args[i + 1]);
                            process::exit(2);
                        }
                        out_paths.push(PathBuf::from(p));
                    }
                }
                i += 2;
            }
            "--render" => {
                if option_value(&args, i).is_none() {
                    eprintln!("ERR: --render requires PNG path");
                    process::exit(2);
                }
                render_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--draw" => {
                if option_value(&args, i).is_none() {
                    eprintln!("ERR: --draw requires SVG path");
                    process::exit(2);
                }
                draw_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--camera" if is_render_cmd => {
                camera_path = Some(PathBuf::from(option_value(&args, i).unwrap_or_else(|| {
                    eprintln!("ERR: --camera requires a JSON file");
                    process::exit(2)
                })));
                i += 2;
            }
            "--lit" if is_render_cmd => {
                lit_render = true;
                i += 1;
            }
            "--optics" if is_render_cmd => {
                let Some(p)=option_value(&args,i) else {eprintln!("ERR: --optics needs a JSON path");process::exit(2);};
                if optics_path.replace(p.to_string()).is_some() {eprintln!("ERR: duplicate --optics");process::exit(2);}
                i+=2;
            }
            "--quality" if is_render_cmd => {
                let Some(v)=option_value(&args,i) else {eprintln!("ERR: --quality requires mobile|balanced|cinematic");process::exit(2);};
                if quality.is_some() {eprintln!("ERR: duplicate --quality");process::exit(2);}
                quality=Some(QualityTier::parse(v).unwrap_or_else(|e|{eprintln!("ERR: {e}");process::exit(2)}));
                i+=2;
            }
            "--aa" if is_render_cmd => {
                if option_value(&args, i).is_none() {
                    eprintln!("ERR: --aa requires value (1|2|4)");
                    process::exit(2);
                }
                lit_aa = args[i + 1]
                    .parse::<u32>()
                    .ok()
                    .filter(|&n| matches!(n, 1 | 2 | 4))
                    .unwrap_or_else(|| {
                        eprintln!("ERR: invalid --aa '{}': expected 1, 2, or 4", args[i + 1]);
                        process::exit(2);
                    });
                i += 2;
            }
            "--no-shadows" if is_render_cmd => {
                lit_shadows = false;
                i += 1;
            }
            "--clay" if is_render_cmd => {
                clay = true;
                i += 1;
            }
            "--pass" if is_render_cmd => {
                let Some(val) = option_value(&args, i) else {
                    eprintln!("ERR: --pass expects beauty|clay|normals|albedo|depth|wireframe|authored-occlusion");
                    process::exit(2);
                };
                render_pass = match val.to_ascii_lowercase().as_str() {
                    "beauty" | "lit" => sculta_core::lit_render::RenderView::Beauty,
                    "clay" => sculta_core::lit_render::RenderView::Clay,
                    "normals" => sculta_core::lit_render::RenderView::Normals,
                    "authored-occlusion" => sculta_core::lit_render::RenderView::AuthoredOcclusion,
                    "albedo" => sculta_core::lit_render::RenderView::Albedo,
                    "depth" => sculta_core::lit_render::RenderView::Depth,
                    "wireframe" => sculta_core::lit_render::RenderView::Wireframe,
                    _ => {
                        eprintln!("ERR: --pass expects beauty|clay|normals|albedo|depth|wireframe|authored-occlusion");
                        process::exit(2);
                    }
                };
                i += 2;
            }
            "--transparent" if is_render_cmd => {
                transparent = true;
                i += 1;
            }
            "--engine" if is_render_cmd => {
                let Some(val) = option_value(&args, i) else {
                    eprintln!("ERR: --engine expects raster or pt");
                    process::exit(2);
                };
                engine = parse_engine(val).unwrap_or_else(|e| {
                    eprintln!("ERR: {e}");
                    process::exit(2);
                });
                i += 2;
            }
            "--samples" if is_render_cmd => {
                let Some(val) = option_value(&args, i) else {
                    eprintln!("ERR: --samples expects an integer 1..=4096");
                    process::exit(2);
                };
                samples = parse_samples(val).unwrap_or_else(|e| {
                    eprintln!("ERR: {e}");
                    process::exit(2);
                });
                i += 2;
            }
            "--denoise" if is_render_cmd => {
                denoise = true;
                i += 1;
            }
            "--no-denoise" if is_render_cmd => {
                denoise = false;
                i += 1;
            }
            "--frames" if is_render_cmd => {
                let Some(val) = option_value(&args, i) else {
                    eprintln!("ERR: --frames expects A..B with 0<=A<=B and at most 10000 frames");
                    process::exit(2);
                };
                frames = Some(parse_frame_range(val));
                i += 2;
            }
            "--fps" if is_render_cmd => {
                let Some(val) = option_value(&args, i) else {
                    eprintln!("ERR: --fps expects an integer 1..240");
                    process::exit(2);
                };
                fps = val
                    .parse::<u32>()
                    .ok()
                    .filter(|&n| (1..=240).contains(&n))
                    .unwrap_or_else(|| {
                        eprintln!("ERR: --fps expects an integer 1..240");
                        process::exit(2);
                    });
                fps_set = true;
                i += 2;
            }
            "--pipe" if is_render_cmd => {
                pipe_render = true;
                i += 1;
            }
            "--size" => {
                preset_option = true;
                if option_value(&args, i).is_none() {
                    eprintln!("ERR: --size requires pixel integer");
                    process::exit(2);
                }
                render_size = args[i + 1].parse::<u32>().unwrap_or_else(|_| {
                    eprintln!("ERR: invalid --size '{}': expected positive integer up to 4294967295", args[i + 1]);
                    process::exit(2);
                }) as usize;
                if render_size == 0 {
                    eprintln!("ERR: invalid --size '0': expected positive integer");
                    process::exit(2);
                }
                i += 2;
            }
            "--width" => {
                preset_option = true;
                let Some(val) = option_value(&args, i) else {
                    eprintln!("ERR: --width requires pixel integer 1..=4096");
                    process::exit(2);
                };
                render_width = Some(parse_dimension("--width", val).unwrap_or_else(|e| {
                    eprintln!("ERR: {e}");
                    process::exit(2);
                }));
                i += 2;
            }
            "--height" => {
                preset_option = true;
                let Some(val) = option_value(&args, i) else {
                    eprintln!("ERR: --height requires pixel integer 1..=4096");
                    process::exit(2);
                };
                render_height = Some(parse_dimension("--height", val).unwrap_or_else(|e| {
                    eprintln!("ERR: {e}");
                    process::exit(2);
                }));
                i += 2;
            }
            "--view" => {
                preset_option = true;
                if option_value(&args, i).is_none() {
                    eprintln!("ERR: --view requires value (quad|front|back|right|left|top|iso)");
                    process::exit(2);
                }
                render_view = args[i + 1].clone();
                i += 2;
            }
            "--strict" => {
                strict = true;
                i += 1;
            }
            "--no-strict" => {
                strict = false;
                i += 1;
            }
            "--no-fs" => {
                allow_fs_import = false;
                i += 1;
            }
            "--allow-import-dir" | "--fs-root" => {
                if option_value(&args, i).is_none() {
                    eprintln!("ERR: {} requires a directory path", args[i]);
                    process::exit(2);
                }
                fs_import_root = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--critique" => {
                critique = true;
                i += 1;
            }
            "--profile" => {
                if option_value(&args, i).is_none() {
                    eprintln!("ERR: --profile requires value (general|mechanical|print)");
                    process::exit(2);
                }
                lint_profile = LintProfile::parse(&args[i + 1]).unwrap_or_else(|e| {
                    eprintln!("ERR: {e}");
                    process::exit(2);
                });
                critique = true;
                i += 2;
            }
            "--raw-box" => {
                include_raw_box = true;
                i += 1;
            }
            "--contact-tolerance" => {
                if option_value(&args, i).is_none() {
                    eprintln!("ERR: --contact-tolerance requires a length in model units");
                    process::exit(2);
                }
                match args[i + 1].parse::<f64>() {
                    Ok(t) if t.is_finite() && t > 0.0 => contact_tolerance = Some(t),
                    _ => {
                        eprintln!(
                            "ERR: --contact-tolerance must be a positive finite length (got '{}')",
                            args[i + 1]
                        );
                        process::exit(2);
                    }
                }
                i += 2;
            }
            "--report-disjoint" => {
                report_disjoint = true;
                i += 1;
            }
            "--json" => {
                as_json = true;
                i += 1;
            }
            "--scene" => {
                export_scene = true;
                i += 1;
            }
            "--pivot" => {
                if option_value(&args, i).is_none() {
                    eprintln!("ERR: --pivot requires value (origin|center|base)");
                    process::exit(2);
                }
                export_settings.pivot = sculta_core::Pivot::parse(&args[i + 1]).unwrap_or_else(|e| {
                    eprintln!("ERR: {e}");
                    process::exit(2);
                });
                i += 2;
            }
            "--smooth" => {
                let deg = args.get(i + 1).and_then(|v| v.parse::<f64>().ok()).filter(|d| d.is_finite() && *d >= 0.0);
                let Some(deg) = deg else {
                    eprintln!("ERR: --smooth requires an angle in degrees (e.g. 35; 0 = flat)");
                    process::exit(2);
                };
                export_settings.smooth_deg = Some(deg.min(180.0));
                i += 2;
            }
            arg if arg.starts_with('-') && arg != "-" => {
                eprintln!("ERR: unknown flag '{arg}'. Run `sculta --help`.");
                process::exit(2);
            }
            arg => {
                set_input_file(&mut in_file, arg);
                i += 1;
            }
        }
    }

    let requested_w = render_width.unwrap_or(render_size);
    let requested_h = render_height.unwrap_or(render_size);
    let quality_plan=quality.map(|tier|{
        if !lit_render || !export_scene || engine!=RenderEngine::Raster || camera_path.is_some()
           || clay || render_pass!=sculta_core::lit_render::RenderView::Beauty {
            eprintln!("ERR: --quality requires render --lit --scene with raster beauty");
            process::exit(2);
        }
        let count=frames.map_or(1,|(a,b)|b.saturating_sub(a).saturating_add(1));
        tier.plan(requested_w,requested_h,lit_aa,count).unwrap_or_else(|e|{
            eprintln!("ERR: {e}");process::exit(2)
        })
    });
    let (out_w,out_h)=quality_plan.map_or((requested_w,requested_h),|p|(p.width,p.height));
    if let Some(p)=quality_plan {lit_aa=p.aa;}
    let mut optics=optics_path.as_deref().map(|p| {
        if !lit_render {eprintln!("ERR: --optics requires --lit");process::exit(2);}
        let result=(||->Result<_,String>{
            let mut data=Vec::new();
            let meta=std::fs::metadata(p).map_err(|e|format!("open optics sidecar: {e}"))?;
            if !meta.is_file() || meta.len()>sculta_core::cinematic_optics::CinematicOptics::MAX_JSON_BYTES as u64 {
                return Err("E_OPTICS_SIZE: expected a regular JSON file no larger than 64 KiB".into());
            }
            let input=std::fs::File::open(p).map_err(|e|format!("open optics sidecar: {e}"))?;
            input.take((sculta_core::cinematic_optics::CinematicOptics::MAX_JSON_BYTES + 1) as u64)
                .read_to_end(&mut data).map_err(|e|format!("read optics sidecar: {e}"))?;
            sculta_core::cinematic_optics::CinematicOptics::from_json(&data)
        })();result.unwrap_or_else(|e|{eprintln!("ERR: {e}");process::exit(2)})
    });
    if quality_plan.is_some() && optics.is_none(){
        optics=Some(sculta_core::cinematic_optics::CinematicOptics::from_json(br#"{"version":1}"#).expect("literal valid optics schema"));
    }
    let quality_effects=if let (Some(p),Some(look))=(quality_plan,optics.as_mut()){
        look.apply_quality_tier(p)
    }else{serde_json::Value::Null};
    let has_png_output = render_path.is_some()
        || out_paths
            .iter()
            .any(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")));
    if out_w != out_h && !lit_render && camera_path.is_none() && has_png_output {
        eprintln!("ERR: --width/--height non-square output requires --lit (or render --lit)");
        process::exit(2);
    }

    if (frames.is_some() || fps_set || pipe_render) && !lit_render {
        eprintln!("ERR: --frames/--fps/--pipe require --lit");
        process::exit(2);
    }
    if fps_set && frames.is_none() {
        eprintln!("ERR: --fps requires --frames");
        process::exit(2);
    }
    if is_render_cmd && render_path.is_none() && !pipe_render {
        eprintln!("ERR: `sculta render` requires `--out preview.png`");
        process::exit(2);
    }
    if preset_option && camera_path.is_some() {
        eprintln!("ERR: --camera supplies both view and image dimensions");
        process::exit(2)
    }
    if pipe_render && camera_path.is_some() {
        eprintln!("ERR: --pipe cannot be combined with --camera");
        process::exit(2);
    }
    if lit_render && camera_path.is_some() {
        eprintln!("ERR: --lit cannot be combined with --camera");
        process::exit(2);
    }
    if is_draw_cmd && draw_path.is_none() {
        eprintln!("ERR: `sculta draw` requires `--out blueprint.svg`");
        process::exit(2);
    }
    if let Some(ref png) = render_path {
        require_extension(if is_render_cmd { "--out" } else { "--render" }, png, "png");
    }
    if let Some(ref svg) = draw_path {
        require_extension(if is_draw_cmd { "--out" } else { "--draw" }, svg, "svg");
    }

    let fail_io = |msg: String| -> ! {
        if as_json && !pipe_render {
            write_stdout_line(&serde_json::json!({ "ok": false, "error": msg }).to_string());
        } else {
            eprintln!("ERR: {msg}");
        }
        process::exit(1);
    };

    let src = read_script_source(in_file.as_deref()).unwrap_or_else(|e| fail_io(e));

    let mut scene = Scene::new();
    scene.strict_manifold = strict;
    if let Some(p)=quality_plan {
        scene.max_faces_per_part=scene.max_faces_per_part.min(p.tier.limits().part_faces);
        use sculta_core::env::botanical::Lod;
        scene.env.botanical_default_lod=Some(match p.tier{
            QualityTier::Mobile=>Lod::Mobile,QualityTier::Balanced=>Lod::Balanced,QualityTier::Cinematic=>Lod::Cinematic,
        });
    }
    scene.allow_fs_import = allow_fs_import;
    scene.fs_import_root = fs_import_root;
    // Script statements `pivot(...)` / `smooth(...)` override these command-line defaults.
    scene.export_settings = export_settings;
    if let Some(u) = unit {
        scene.unit = u;
    }

    match eval_script_typed(&mut scene, dialect, &src) {
        Ok(mut obs) => {
            if !scene.shapes.drivers.is_empty() {
                if let Err(message)=sculta_core::pose_shape::validate(&scene) { fail_io(message); }
                let has_png = render_path.is_some() || out_paths.iter().any(|p|p.extension().is_some_and(|e|e.eq_ignore_ascii_case("png")));
                let has_glb = out_paths.iter().any(|p|p.extension().is_some_and(|e|e.eq_ignore_ascii_case("glb")));
                if has_png && (!lit_render || !export_scene || camera_path.is_some()) {
                    fail_io("pose_shape: a posed preview requires --scene --lit with the native scene camera".into());
                }
                if has_glb {fail_io("pose_shape: standard GLB cannot encode a live pose-space driver; keep the native source".into());}
                if draw_path.is_some() || out_paths.iter().any(|p|!p.extension().is_some_and(|e|e.eq_ignore_ascii_case("png"))) {
                    fail_io("pose_shape: use the native lit render or the editable scene; static mesh/drawing output does not carry the live correction".into());
                }
            }
            if let Some(p)=quality_plan {
                let c=p.tier.inspect(&scene).unwrap_or_else(|e|fail_io(e));
                let l=p.tier.limits();
                eprintln!("SCULTA_QUALITY {}",serde_json::json!({
                    "tier":p.tier.name(),"requested":[requested_w,requested_h],
                    "width":p.width,"height":p.height,"aa":p.aa,"subsamples":p.subsamples,
                    "placed_nodes":c.nodes,"unique_mesh_allocations":c.unique_prototypes,
                    "unique_triangles_upper_bound":c.unique_triangles,"expanded_triangles_upper_bound":c.triangles,
                    "expanded_vertices":c.vertices,"material_slots":c.material_slots,"authored_lights":c.lights,
                    "encoded_texture_bytes":c.encoded_texture_bytes,"decoded_texture_slot_bytes":c.decoded_slot_bytes,
                    "limits":{"pixels":l.pixels,"triangles":l.triangles,"texture_slot_bytes":l.texture_bytes,
                    "texture_edge":l.texture_edge,"nodes":l.nodes,"lights":l.lights,"frames":l.frames},
                    "botanical_plants":scene.env.botanical_plants.iter().map(|(name,p)|serde_json::json!({
                        "name":name,"species":p.species,"lod":p.lod,"stem_paths":p.stems,
                        "blades":p.blades,"source_triangles":p.triangles,
                        "max_socket_error_m":p.max_socket_error_m
                    })).collect::<Vec<_>>(),
                    "effects":quality_effects
                }));
            }
            let total_objs = scene.part_names().len() + scene.total_instance_count();
            let wrote_any = !out_paths.is_empty() || render_path.is_some() || draw_path.is_some();
            if !export_scene && wrote_any && total_objs > 1 {
                let last = scene.last_part_name().unwrap_or("last");
                let note = format!(
                    "scene has {total_objs} objects, but exported/rendered only the last part ('{last}') because --scene was not set. Pass --scene to export/render all {total_objs} objects together."
                );
                eprintln!("NOTE: {note}");
                // A caller that reads only the JSON on stdout must see it too.
                if as_json && !pipe_render {
                    obs.warnings.push(note);
                }
            }
            if export_scene && wrote_any {
                let helpers = scene.consumed_helper_names();
                if !helpers.is_empty() {
                    eprintln!(
                        "NOTE: --scene includes {} consumed helper part(s) [{}]; prefix helpers with '_' or call del() to omit them from multi-part exports.",
                        helpers.len(),
                        helpers.join(", ")
                    );
                }
            }
            let fail_output = |msg: String| -> ! {
                if as_json && !pipe_render {
                    write_stdout_line(&serde_json::json!({ "ok": false, "error": msg }).to_string());
                } else {
                    eprintln!("ERR: {msg}");
                }
                process::exit(1);
            };
            // Reject an unsupported later format before replacing any earlier output.
            if out_paths.len() > 1 {
                for out in &out_paths {
                    if out.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) {
                        continue; // CLI previews use the renderer, even for single parts.
                    }
                    if let Err(err) = sculta_core::export::validate_export_path(out, export_scene) {
                        fail_output(format!("{}: {err}", out.display()));
                    }
                }
            }
            if clay && render_pass == sculta_core::lit_render::RenderView::Beauty {
                render_pass = sculta_core::lit_render::RenderView::Clay;
            }
            if is_render_cmd && (frames.is_some() || pipe_render) {
                let opts = LitRenderOpts {
                    width: out_w,
                    height: out_h,
                    aa: lit_aa,
                    shadows: lit_shadows,
                    optics: optics.clone(),
                    clay,
                    transparent,
                    view: render_pass,
                    engine,
                    samples,
                    denoise,
                    frames,
                    fps,
                    pipe: pipe_render,
                };
                if let Err(e) = render_lit_frames(&scene, render_path.as_deref(), opts) {
                    fail_output(e);
                }
            } else {
                for out in out_paths.iter().chain(render_path.iter()) {
                    if out.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) {
                        let res = if let Some(ref path) = camera_path {
                            camera::render(&scene, export_scene, path, out)
                        } else if lit_render {
                            let mut ctx=sculta_core::lit_render::LitRenderContext::default();
                            ctx.optics=optics.clone();
                            sculta_core::lit_render::render_lit_png_bytes_ctx(
                                &mut ctx,&scene,
                                out_w,
                                out_h,
                                lit_aa,
                                lit_shadows,
                                0.0,
                                sculta_core::lit_render::LitRenderOptions {
                                    engine,
                                    samples,
                                    denoise,
                                    clay_override: clay,
                                    film_transparent: transparent,
                                    view: render_pass,
                                },
                            )
                            .map_err(sculta_core::SceneError::OpFailed)
                            .and_then(|bytes| {
                                std::fs::write(out, bytes).map_err(|e| {
                                    sculta_core::SceneError::OpFailed(format!(
                                        "write {}: {e}",
                                        out.display()
                                    ))
                                })
                            })
                        } else if out_w != out_h {
                            Err(sculta_core::SceneError::OpFailed(
                                "--width/--height non-square output requires --lit (or render --lit)".into(),
                            ))
                        } else if export_scene {
                            scene.render_preview_scene_view(out, out_w, &render_view)
                        } else {
                            scene.render_preview_view(out, None, out_w, &render_view)
                        };
                        if let Err(e) = res {
                            fail_output(format!("render failed: {e}"));
                        }
                    } else if export_scene {
                        if let Err(e) = scene.export_scene_path(out) {
                            fail_output(format!("scene export failed: {e}"));
                        }
                    } else if let Err(e) = scene.export(out, None) {
                        fail_output(format!("export failed: {e}"));
                    }
                }
            }
            if let Some(ref svg) = draw_path {
                let res = if export_scene {
                    scene.export_blueprint_svg_scene(svg)
                } else {
                    scene.export_blueprint_svg(svg, None)
                };
                if let Err(e) = res {
                    fail_output(format!("draw failed: {e}"));
                }
            }
            let lint_report = if critique {
                let mut opts = LintOptions::for_profile(lint_profile);
                opts.include_raw_box = include_raw_box;
                opts.contact_tolerance = contact_tolerance;
                opts.report_disjoint = report_disjoint;
                Some(scene.lint(opts))
            } else {
                None
            };
            if pipe_render {
                // --pipe reserves stdout exclusively for raw RGB24 pixels.
            } else if is_lint_cmd {
                let rep = lint_report.expect("is_lint_cmd forces critique = true");
                if as_json {
                    let mut value = serde_json::to_value(&rep).expect("LintReport serialization is infallible");
                    if let Some(obj) = value.as_object_mut() {
                        obj.insert("warnings".into(), serde_json::json!(obs.warnings));
                        obj.insert("boolean_approximate".into(), serde_json::json!(obs.boolean_approximate));
                    }
                    write_stdout_line(&value.to_string());
                } else {
                    write_stdout_line(&rep.full_text());
                    for warning in &obs.warnings {
                        eprintln!("WARN: {warning}");
                    }
                }
            } else if as_json {
                if let Some(rep) = lint_report {
                    let mut val = serde_json::to_value(&obs)
                        .expect("Observation serialization is infallible");
                    if let Some(obj) = val.as_object_mut() {
                        obj.insert(
                            "lint".into(),
                            serde_json::to_value(&rep)
                                .expect("LintReport serialization is infallible"),
                        );
                    }
                    write_stdout_line(&val.to_string());
                } else {
                    write_stdout_line(
                        &serde_json::to_string(&obs)
                            .expect("Observation serialization is infallible"),
                    );
                }
            } else if write_stdout_line(&obs.text) {
                if let Some(rep) = lint_report {
                    if let Some(crit) = rep.critique_text() {
                        write_stdout_line(&crit);
                    }
                }
            }
            if strict && !obs.ok {
                process::exit(3);
            }
        }
        Err(e) => {
            let msg = e.to_string();
            if as_json && !pipe_render {
                write_stdout_line(&serde_json::json!({ "ok": false, "error": msg }).to_string());
            } else {
                eprintln!("ERR: {msg}");
            }
            if strict && e.is_invariant_violation() {
                process::exit(3);
            }
            process::exit(1);
        }
    }
}

fn parse_dialect_arg(args: &[String], i: usize) -> Dialect {
    if option_value(args, i).is_none() {
        eprintln!("ERR: --dialect requires value (pipe|compact)");
        process::exit(2);
    }
    Dialect::parse_name(&args[i + 1]).unwrap_or_else(|e| {
        eprintln!("ERR: {e}");
        process::exit(2);
    })
}

fn parse_unit_arg(args: &[String], i: usize) -> Unit {
    if option_value(args, i).is_none() {
        eprintln!("ERR: --unit requires value (m|cm|mm|um|in|ft)");
        process::exit(2);
    }
    Unit::parse(&args[i + 1]).unwrap_or_else(|e| {
        eprintln!("ERR: {e}");
        process::exit(2);
    })
}

fn read_script_source(in_file: Option<&str>) -> Result<String, String> {
    match in_file {
        None | Some("-") => {
            let mut buf = String::new();
            io::stdin()
                .read_to_string(&mut buf)
                .map_err(|e| format!("stdin read failed: {e}"))?;
            Ok(buf)
        }
        Some(path) => {
            std::fs::read_to_string(path).map_err(|e| format!("cannot read '{path}': {e}"))
        }
    }
}

fn eval_to_scene(
    in_file: Option<&str>,
    dialect: Dialect,
    unit: Option<Unit>,
) -> Result<Scene, String> {
    let src = read_script_source(in_file)?;
    let mut scene = Scene::new();
    if let Some(u) = unit {
        scene.unit = u;
    }
    eval_script_typed(&mut scene, dialect, &src).map_err(|e| e.to_string())?;
    Ok(scene)
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn parse_frame_range(s: &str) -> (u64, u64) {
    if let Some((a_str, b_str)) = s.split_once("..") {
        if let (Ok(a), Ok(b)) = (a_str.parse::<u64>(), b_str.parse::<u64>()) {
            if a <= b && b - a < 10_000 {
                return (a, b);
            }
        }
    }
    eprintln!("ERR: --frames expects A..B with 0<=A<=B and at most 10000 frames");
    process::exit(2);
}

fn numbered_frame_path(base: &Path, f: u64) -> Result<PathBuf, String> {
    let stem = base
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| format!("invalid output filename '{}'", base.display()))?;
    let ext = base.extension().and_then(|s| s.to_str()).unwrap_or("png");
    let name = format!("{stem}_{f:04}.{ext}");
    Ok(match base.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(name),
        _ => PathBuf::from(name),
    })
}

fn parse_dimension(flag: &str, val: &str) -> Result<usize, String> {
    val.parse::<usize>()
        .ok()
        .filter(|&n| (1..=4096).contains(&n))
        .ok_or_else(|| format!("invalid {flag} '{val}': expected integer 1..=4096"))
}

fn parse_engine(val: &str) -> Result<RenderEngine, String> {
    match val {
        "raster" => Ok(RenderEngine::Raster),
        "pt" => Ok(RenderEngine::PathTrace),
        _ => Err("--engine expects raster or pt".into()),
    }
}

fn parse_samples(val: &str) -> Result<u32, String> {
    val.parse::<u32>()
        .ok()
        .filter(|&n| (1..=4096).contains(&n))
        .ok_or_else(|| format!("--samples expects an integer 1..=4096 (got '{val}')"))
}

#[cfg(test)]
fn write_png_as_rgb24(
    out: &mut impl Write,
    png_bytes: &[u8],
    width: usize,
    height: usize,
) -> Result<(), String> {
    let max_pixels = (width as u64).saturating_mul(height as u64);
    let rgba = sculta_tex::png::decode_png(png_bytes, max_pixels)
        .map_err(|e| format!("png decode failed: {e:?}"))?;
    if rgba.width as usize != width || rgba.height as usize != height {
        return Err(format!(
            "png dimension mismatch: expected {}x{}, got {}x{}",
            width, height, rgba.width, rgba.height
        ));
    }
    let mut rgb = Vec::with_capacity((rgba.width as usize) * (rgba.height as usize) * 3);
    for px in rgba.data.chunks_exact(4) {
        rgb.extend_from_slice(&px[..3]);
    }
    match out.write_all(&rgb) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        Err(e) => Err(format!("stdout write failed: {e}")),
    }
}

struct LitRenderOpts {
    optics: Option<sculta_core::cinematic_optics::CinematicOptics>,
    width: usize,
    height: usize,
    aa: u32,
    shadows: bool,
    clay: bool,
    transparent: bool,
    view: sculta_core::lit_render::RenderView,
    engine: RenderEngine,
    samples: u32,
    denoise: bool,
    frames: Option<(u64, u64)>,
    fps: u32,
    pipe: bool,
}

fn render_lit_frames(
    scene: &Scene,
    render_path: Option<&Path>,
    opts: LitRenderOpts,
) -> Result<(), String> {
    let extra = sculta_core::lit_render::LitRenderOptions {
        engine: opts.engine,
        samples: opts.samples,
        denoise: opts.denoise,
        clay_override: opts.clay,
        film_transparent: opts.transparent,
        view: opts.view,
    };
    let mut ctx = sculta_core::lit_render::LitRenderContext::default();
    ctx.optics=opts.optics;
    if opts.pipe {
        let mut stdout = io::stdout().lock();
        if let Some((a, b)) = opts.frames {
            for f in a..=b {
                let t = (f as f64) / f64::from(opts.fps);
                let rgb = sculta_core::lit_render::render_lit_rgb24_ctx(
                    &mut ctx, scene, opts.width, opts.height, opts.aa, opts.shadows, t, extra,
                )
                .map_err(|e| format!("render failed at frame {f}: {e}"))?;
                match stdout.write_all(&rgb) {
                    Ok(()) => {}
                    Err(e) if e.kind() == io::ErrorKind::BrokenPipe => {}
                    Err(e) => return Err(format!("render failed at frame {f}: stdout write failed: {e}")),
                }
            }
        } else {
            let rgb = sculta_core::lit_render::render_lit_rgb24_ctx(
                &mut ctx, scene, opts.width, opts.height, opts.aa, opts.shadows, 0.0, extra,
            )
            .map_err(|e| format!("render failed: {e}"))?;
            match stdout.write_all(&rgb) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::BrokenPipe => {}
                Err(e) => return Err(format!("render failed: stdout write failed: {e}")),
            }
        }
        if let Err(e) = stdout.flush() {
            if e.kind() != io::ErrorKind::BrokenPipe {
                return Err(format!("stdout flush failed: {e}"));
            }
        }
        return Ok(());
    }

    if let (Some((a, b)), Some(base_path)) = (opts.frames, render_path) {
        for f in a..=b {
            let t = (f as f64) / f64::from(opts.fps);
            let png = sculta_core::lit_render::render_lit_png_bytes_ctx(
                &mut ctx, scene, opts.width, opts.height, opts.aa, opts.shadows, t, extra,
            )
            .map_err(|e| format!("render failed at frame {f}: {e}"))?;
            let frame_path = numbered_frame_path(base_path, f)
                .map_err(|e| format!("render failed at frame {f}: {e}"))?;
            std::fs::write(&frame_path, png).map_err(|e| {
                format!(
                    "render failed at frame {f}: write {}: {e}",
                    frame_path.display()
                )
            })?;
        }
    }
    Ok(())
}

/// Exit with a usage error unless `path` ends in `.{ext}` (any case): the render path always
/// gets PNG bytes and the draw path always gets SVG, whatever the file is called.
fn require_extension(flag: &str, path: &Path, ext: &str) {
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)) {
        eprintln!("ERR: {flag} expects a .{ext} path (got '{}')", path.display());
        process::exit(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_width_height_and_cinema_flags() {
        assert_eq!(parse_dimension("--width", "320"), Ok(320));
        assert_eq!(parse_dimension("--height", "180"), Ok(180));
        assert_eq!(parse_dimension("--width", "1"), Ok(1));
        assert_eq!(parse_dimension("--height", "4096"), Ok(4096));
        assert!(parse_dimension("--width", "0").is_err());
        assert!(parse_dimension("--height", "4097").is_err());
        assert!(parse_dimension("--width", "abc").is_err());

        assert_eq!(parse_engine("raster"), Ok(RenderEngine::Raster));
        assert_eq!(parse_engine("pt"), Ok(RenderEngine::PathTrace));
        assert!(parse_engine("cycles").is_err());

        assert_eq!(parse_samples("1"), Ok(1));
        assert_eq!(parse_samples("4096"), Ok(4096));
        assert!(parse_samples("0").is_err());
        assert!(parse_samples("4097").is_err());
    }

    #[test]
    fn write_png_as_rgb24_handles_non_square_4x2() {
        let mut rgba = Vec::with_capacity(4 * 2 * 4);
        for i in 0u8..8 {
            rgba.extend_from_slice(&[i * 10, i * 20, i * 30, 255]);
        }
        let png = sculta_tex::png_encode::encode_png_rgba8(4, 2, &rgba).expect("encode 4x2 png");
        let mut rgb_out = Vec::new();
        write_png_as_rgb24(&mut rgb_out, &png, 4, 2).expect("write 4x2 rgb24");
        assert_eq!(rgb_out.len(), 4 * 2 * 3);
        for i in 0usize..8 {
            assert_eq!(
                &rgb_out[i * 3..i * 3 + 3],
                &[(i as u8) * 10, (i as u8) * 20, (i as u8) * 30]
            );
        }

        let mut bad_out = Vec::new();
        let err = write_png_as_rgb24(&mut bad_out, &png, 2, 4).unwrap_err();
        assert!(err.contains("dimension mismatch"), "{err}");
    }
}
