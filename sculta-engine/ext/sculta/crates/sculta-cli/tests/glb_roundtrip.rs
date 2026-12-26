//! Native entry-point tests. The fixture and exported GLB oracle do not use sculta-core.
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const SOURCE: &str = "independently-authored.glb";
const INDEX_OFFSET: usize = 4;
const UV_OFFSET: usize = 32;
const POSITION_OFFSET: usize = 80;
const NORMAL_OFFSET: usize = 144;
const POSITIONS: [[f32; 3]; 4] = [
    [-0.5, -0.375, 0.0],
    [0.5, -0.375, 0.0],
    [0.5, 0.375, 0.0],
    [-0.5, 0.375, 0.0],
];
const NORMALS: [[f32; 3]; 4] = [[0.0, 0.0, 1.0]; 4];
const UVS: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];

fn fixture() -> (Value, Vec<u8>) {
    // Valid but deliberately not export-canonical: physical order differs from
    // bufferView order, with unused prefix and inter-view padding.
    let mut bin = vec![0; 208];
    for (i, index) in [0_u16, 1, 2, 0, 2, 3].iter().enumerate() {
        let p = INDEX_OFFSET + i * 2;
        bin[p..p + 2].copy_from_slice(&index.to_le_bytes());
    }
    for (start, floats) in [
        (POSITION_OFFSET, POSITIONS.as_flattened()),
        (NORMAL_OFFSET, NORMALS.as_flattened()),
        (UV_OFFSET, UVS.as_flattened()),
    ] {
        for (i, v) in floats.iter().enumerate() {
            let p = start + i * 4;
            bin[p..p + 4].copy_from_slice(&v.to_le_bytes());
        }
    }
    let root = json!({
        "asset":{"version":"2.0","generator":"Independent round-trip CLI fixture"},
        "scene":0,"scenes":[{"nodes":[0,1]}],
        "nodes":[{"name":"Target panel","mesh":0,"translation":[-2.0,0.5,1.0]},
                 {"name":"Control twin","mesh":0,"translation":[3.0,0.0,-1.0]}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2},
                                   "indices":3,"material":0,"mode":4}]}],
        "materials":[{"name":"Shared finish","doubleSided":true,"pbrMetallicRoughness":{
             "baseColorFactor":[0.8,0.7,0.4,0.86],"metallicFactor":0.18,"roughnessFactor":0.38}}],
        "buffers":[{"byteLength":bin.len()}],
        "bufferViews":[
            {"buffer":0,"byteOffset":POSITION_OFFSET,"byteLength":48,"target":34962},
            {"buffer":0,"byteOffset":NORMAL_OFFSET,"byteLength":48,"target":34962},
            {"buffer":0,"byteOffset":UV_OFFSET,"byteLength":32,"target":34962},
            {"buffer":0,"byteOffset":INDEX_OFFSET,"byteLength":12,"target":34963}],
        "accessors":[{"bufferView":0,"componentType":5126,"count":4,"type":"VEC3",
                      "min":[-0.5,-0.375,0.0],"max":[0.5,0.375,0.0]},
                     {"bufferView":1,"componentType":5126,"count":4,"type":"VEC3"},
                     {"bufferView":2,"componentType":5126,"count":4,"type":"VEC2"},
                     {"bufferView":3,"componentType":5123,"count":6,"type":"SCALAR"}]
    });
    (root, bin)
}

fn glb(root: &Value, bin: &[u8]) -> Vec<u8> {
    fn chunk_size(n: usize) -> [u8; 4] {
        u32::try_from(n).expect("test GLB bounded").to_le_bytes()
    }
    let mut json = serde_json::to_vec(root).expect("fixture JSON");
    json.resize((json.len() + 3) & !3, b' ');
    let bin_size = (bin.len() + 3) & !3;
    let size = 12 + 8 + json.len() + 8 + bin_size;
    let mut packed = b"glTF\x02\x00\x00\x00".to_vec();
    packed.extend(chunk_size(size));
    packed.extend(chunk_size(json.len()));
    packed.extend(b"JSON");
    packed.extend(json);
    packed.extend(chunk_size(bin_size));
    packed.extend(b"BIN\0");
    packed.extend(bin);
    packed.resize(size, 0);
    packed
}

struct Run(PathBuf);

impl Run {
    fn new() -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let time = SystemTime::now().duration_since(UNIX_EPOCH).expect("clock");
        let dir = std::env::temp_dir().join(format!(
            "sculta-roundtrip-cli-{}-{}-{id}",
            std::process::id(),
            time.as_nanos()
        ));
        fs::create_dir(&dir).expect("exclusive CLI scratch directory");
        Self(dir)
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sculta"))
            .current_dir(&self.0)
            .arg("roundtrip")
            .args(args)
            .output()
            .expect("run native sculta")
    }

    fn ok(&self, args: &[&str]) -> Value {
        let o = self.run(args);
        assert!(
            o.status.success(),
            "roundtrip {args:?} failed: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        serde_json::from_slice(&o.stdout).expect("native CLI JSON receipt")
    }

    fn reject(&self, args: &[&str], absent: Option<&str>) -> String {
        let o = self.run(args);
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(
            !o.status.success(),
            "roundtrip {args:?} passed unexpectedly"
        );
        assert!(
            !err.trim().is_empty(),
            "roundtrip {args:?} has no diagnosis"
        );
        assert!(!err.contains("panicked at"), "roundtrip {args:?}: {err}");
        if let Some(name) = absent {
            assert!(
                fs::symlink_metadata(self.0.join(name)).is_err(),
                "rejected roundtrip {args:?} left output {name}"
            );
        }
        err.into_owned()
    }

    fn bytes(&self, name: &str) -> Vec<u8> {
        fs::read(self.0.join(name)).unwrap_or_else(|e| panic!("reading {name}: {e}"))
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        fs::write(self.0.join(name), bytes).expect("write CLI test input");
    }

    fn input(&self, name: &str, value: &Value) {
        self.write(name, &serde_json::to_vec(value).expect("serialize intent"));
    }

    fn snapshot(&self, folder: &str) -> Vec<(PathBuf, Vec<u8>)> {
        fn gather(dir: &Path, base: &Path, items: &mut Vec<(PathBuf, Vec<u8>)>) {
            for ent in fs::read_dir(dir).expect("project directory exists") {
                let ent = ent.expect("project entry");
                let ty = ent.file_type().expect("project entry type");
                let path = ent.path();
                if ty.is_dir() {
                    gather(&path, base, items);
                } else {
                    assert!(ty.is_file(), "unexpected project entry {path:?}");
                    items.push((
                        path.strip_prefix(base).expect("project-owned path").into(),
                        fs::read(path).expect("read project file"),
                    ));
                }
            }
        }
        let base = self.0.join(folder);
        let mut items = Vec::new();
        gather(&base, &base, &mut items);
        items.sort_by(|a, b| a.0.cmp(&b.0));
        items
    }

    fn detached(&self, source: &str, dst: &str) -> Vec<u8> {
        let (root, bin) = fixture();
        let raw = glb(&root, &bin);
        self.write(source, &raw);
        self.ok(&["import", source, dst]);
        fs::remove_file(self.0.join(source)).expect("delete owned source fixture");
        assert!(!self.0.join(source).exists());
        raw
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn uint(v: &Value) -> usize {
    v.as_u64()
        .and_then(|x| usize::try_from(x).ok())
        .unwrap_or_else(|| panic!("expected unsigned GLB integer, got {v}"))
}

fn le_u32(b: &[u8]) -> u32 {
    u32::from_le_bytes(b[..4].try_into().expect("four bytes"))
}

fn offset(v: &Value) -> usize {
    v.get("byteOffset").map_or(0, uint)
}

struct Asset<'a> {
    root: Value,
    bin: &'a [u8],
}

#[derive(Debug, PartialEq, Eq)]
struct Surface {
    xyz: Vec<[u32; 3]>,
    normals: Vec<[u32; 3]>,
    uv: Vec<[u32; 2]>,
    indices: Vec<u32>,
}

impl<'a> Asset<'a> {
    fn parse(raw: &'a [u8]) -> Self {
        assert_eq!(&raw[..4], b"glTF");
        assert_eq!(le_u32(&raw[4..]), 2);
        assert_eq!(le_u32(&raw[8..]) as usize, raw.len());
        assert_eq!(&raw[16..20], b"JSON");
        let p = 20 + le_u32(&raw[12..]) as usize;
        assert_eq!(&raw[p + 4..p + 8], b"BIN\0");
        assert_eq!(p + 8 + le_u32(&raw[p..]) as usize, raw.len());
        Self {
            root: serde_json::from_slice(&raw[20..p]).expect("exported glTF JSON"),
            bin: &raw[p + 8..],
        }
    }

    fn view(&self, accessor: &Value) -> &Value {
        &self.root["bufferViews"][uint(&accessor["bufferView"])]
    }

    fn read<T>(&self, acc: &Value, item_size: usize, decode: impl Fn(&[u8]) -> T) -> Vec<T> {
        let view = self.view(acc);
        let start = offset(view) + offset(acc);
        let stride = view.get("byteStride").map_or(item_size, uint);
        assert!(stride >= item_size);
        (0..uint(&acc["count"]))
            .map(|i| {
                let s = start + i * stride;
                assert!(s + item_size <= offset(view) + uint(&view["byteLength"]));
                decode(&self.bin[s..s + item_size])
            })
            .collect()
    }

    fn floats<const N: usize>(&self, accessor: &Value) -> Vec<[u32; N]> {
        let acc = &self.root["accessors"][uint(accessor)];
        assert_eq!(acc["componentType"], 5126);
        assert_eq!(acc["type"], format!("VEC{N}"));
        self.read(acc, N * 4, |v| std::array::from_fn(|i| le_u32(&v[i * 4..])))
    }

    fn indices(&self, accessor: &Value) -> Vec<u32> {
        let acc = &self.root["accessors"][uint(accessor)];
        assert_eq!(acc["type"], "SCALAR");
        match uint(&acc["componentType"]) {
            5121 => self.read(acc, 1, |v| u32::from(v[0])),
            5123 => self.read(acc, 2, |v| u32::from(u16::from_le_bytes([v[0], v[1]]))),
            5125 => self.read(acc, 4, le_u32),
            other => panic!("unexpected index component type {other}"),
        }
    }

    fn mesh(&self, node: usize) -> &Value {
        &self.root["meshes"][uint(&self.root["nodes"][node]["mesh"])]
    }

    fn primitive(&self, node: usize, i: usize) -> &Value {
        &self.mesh(node)["primitives"][i]
    }

    fn surface(&self, node: usize, i: usize) -> Surface {
        let p = self.primitive(node, i);
        Surface {
            xyz: self.floats(&p["attributes"]["POSITION"]),
            normals: self.floats(&p["attributes"]["NORMAL"]),
            uv: self.floats(&p["attributes"]["TEXCOORD_0"]),
            indices: self.indices(&p["indices"]),
        }
    }
}

fn panel_intent(rev: u64) -> Value {
    json!({"schema":1,"expected_revision":rev,"edit":{"kind":"recess_panel","node":0,
           "primitive":0,"triangles":[0,1],"inset_ratio":0.27,"depth_m":0.02}})
}

fn apply_panel(t: &Run) -> Value {
    t.input("panel.json", &panel_intent(0));
    t.ok(&["plan", "native", "panel.json", "panel.plan.json"]);
    t.ok(&["apply", "native", "panel.plan.json", "geometry"])
}

fn checkpoint(state: &Value) -> &str {
    state["checkpoint"].as_str().expect("checkpoint ID receipt")
}

#[test]
fn source_detached_clean_process_export_rebuilds_external_layout() {
    let t = Run::new();
    let original = t.detached(SOURCE, "native");
    let native = t.snapshot("native");
    for expected in [
        "graph.json",
        "arena.bin",
        "project.json",
        "history.bin",
        "receipt.json",
        "checkpoint.json",
    ] {
        assert!(
            native.iter().any(|(name, _)| name == Path::new(expected)),
            "missing {expected}"
        );
    }
    for (name, bytes) in &native {
        assert!(
            name.extension().is_none_or(|x| x != "glb"),
            "archived GLB: {name:?}"
        );
        assert!(
            !bytes.starts_with(b"glTF") && !bytes.windows(original.len()).any(|v| v == original),
            "stored original GLB in {name:?}"
        );
    }
    let state = t.ok(&["inspect", "native"]);
    assert_eq!(state["revision"], 0);
    assert!(!checkpoint(&state).is_empty());
    t.ok(&["verify", "native"]);
    t.ok(&["export", "native", "rebuilt.glb"]);
    t.ok(&["export", "native", "rebuilt-again.glb"]);
    let output = t.bytes("rebuilt.glb");
    assert_eq!(output, t.bytes("rebuilt-again.glb"));
    assert_ne!(output, original);
    let a = Asset::parse(&original);
    let b = Asset::parse(&output);
    let position_view_offset = |glb: &Asset| {
        let pos = &glb.primitive(0, 0)["attributes"]["POSITION"];
        offset(glb.view(&glb.root["accessors"][uint(pos)]))
    };
    assert_eq!(position_view_offset(&a), POSITION_OFFSET);
    assert_ne!(position_view_offset(&a), position_view_offset(&b));
    assert_eq!(a.root["nodes"], b.root["nodes"]);
    assert_eq!(a.root["materials"], b.root["materials"]);
    assert_eq!(a.surface(0, 0), b.surface(0, 0));
    assert_eq!(a.surface(1, 0), b.surface(1, 0));
    assert_eq!(native, t.snapshot("native"));
}

#[test]
fn independent_geometry_and_material_proof_with_two_exact_undos() {
    let t = Run::new();
    t.detached(SOURCE, "native");
    let base = t.ok(&["inspect", "native"]);
    t.ok(&["export", "native", "a.glb"]);
    let b = apply_panel(&t);
    assert_eq!(b["revision"], 1);
    assert_ne!(checkpoint(&base), checkpoint(&b));
    let cap = uint(&b["receipt"]["write_set"]["mutation"]["cap_primitive"]);
    assert!(cap > 0, "the local operation must create a distinct cap");
    t.ok(&["verify", "geometry"]);
    t.ok(&["export", "geometry", "b.glb"]);

    t.input("tint.json", &json!({"schema":1,"expected_revision":1,"edit":{
        "kind":"tint_primitive","node":0,"primitive":cap,"linear_rgb":[0.3,0.5,0.65],"roughness":0.67}}));
    t.ok(&["plan", "geometry", "tint.json", "tint.plan.json"]);
    let c = t.ok(&["apply", "geometry", "tint.plan.json", "tinted"]);
    assert_eq!(c["revision"], 2);
    assert_ne!(checkpoint(&b), checkpoint(&c));
    t.ok(&["verify", "tinted"]);
    t.ok(&["export", "tinted", "c.glb"]);

    let (bytes_a, bytes_b, bytes_c) = (t.bytes("a.glb"), t.bytes("b.glb"), t.bytes("c.glb"));
    let (a, b_glb, c_glb) = (
        Asset::parse(&bytes_a),
        Asset::parse(&bytes_b),
        Asset::parse(&bytes_c),
    );
    assert_eq!(a.root["nodes"][0]["mesh"], a.root["nodes"][1]["mesh"]);
    assert_ne!(
        b_glb.root["nodes"][0]["mesh"],
        b_glb.root["nodes"][1]["mesh"]
    );
    assert_ne!(
        c_glb.root["nodes"][0]["mesh"],
        c_glb.root["nodes"][1]["mesh"]
    );
    for edition in [&b_glb, &c_glb] {
        assert_eq!(a.root["nodes"][1], edition.root["nodes"][1]);
        assert_eq!(
            a.root["nodes"][0]["translation"],
            edition.root["nodes"][0]["translation"]
        );
        assert_eq!(a.primitive(1, 0), edition.primitive(1, 0));
        assert_eq!(a.surface(1, 0), edition.surface(1, 0));
    }
    let original_panel = a.surface(0, 0);
    let shell = b_glb.surface(0, 0);
    let recessed = b_glb.surface(0, cap);
    assert_eq!(
        shell.indices.len(),
        24,
        "four walls with two triangles each"
    );
    for index in 0..POSITIONS.len() {
        assert_eq!(shell.xyz[index], original_panel.xyz[index]);
        assert_eq!(shell.normals[index], original_panel.normals[index]);
        assert_eq!(shell.uv[index], original_panel.uv[index]);
        // A wall can use fresh vertices for its hard normal; it must nevertheless
        // meet every original boundary position with the original texture coordinate.
        assert!(
            shell.indices.iter().any(|&i| {
                let i = i as usize;
                shell.xyz[i] == original_panel.xyz[index] && shell.uv[i] == original_panel.uv[index]
            }),
            "lost original boundary position/UV {index}"
        );
    }
    assert_eq!(recessed.indices.len(), 6);
    for &index in &recessed.indices {
        let i = index as usize;
        let [x, y, z] = recessed.xyz[i].map(f32::from_bits);
        let [u, v] = recessed.uv[i].map(f32::from_bits);
        assert!(
            (z + 0.02).abs() < 1e-6,
            "cap vertex {i} must sit 20 mm below original plane: {z}"
        );
        assert!(
            x.abs() < 0.5 && y.abs() < 0.375,
            "cap must be inset into boundary"
        );
        assert!((u - (x + 0.5)).abs() < 1e-6 && (v - (y + 0.375) / 0.75).abs() < 1e-6);
        assert_eq!(recessed.normals[i].map(f32::from_bits), [0.0, 0.0, 1.0]);
    }
    let mut cap_area = 0.0;
    for tri in recessed.indices.chunks_exact(3) {
        let [[ax, ay, _], [bx, by, _], [cx, cy, _]] =
            std::array::from_fn(|i| recessed.xyz[tri[i] as usize].map(f32::from_bits));
        let twice_area = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
        assert!(
            twice_area > 0.0,
            "cap winding must match the original panel"
        );
        cap_area += twice_area * 0.5;
    }
    assert!((cap_area - 0.75 * 0.73_f32.powi(2)).abs() < 1e-6);

    assert_eq!(shell, c_glb.surface(0, 0));
    assert_eq!(recessed, c_glb.surface(0, cap));
    assert_eq!(b_glb.primitive(0, 0), c_glb.primitive(0, 0));
    let old_slot = uint(&b_glb.primitive(0, cap)["material"]);
    let new_slot = uint(&c_glb.primitive(0, cap)["material"]);
    assert_eq!(old_slot, uint(&a.primitive(1, 0)["material"]));
    assert_ne!(old_slot, new_slot);
    assert_eq!(a.root["materials"], b_glb.root["materials"]);
    assert_eq!(
        c_glb.root["materials"].as_array().expect("materials").len(),
        2
    );
    assert_eq!(
        a.root["materials"][old_slot],
        c_glb.root["materials"][old_slot]
    );
    let mut intended = a.root["materials"][old_slot].clone();
    intended["pbrMetallicRoughness"]["baseColorFactor"] = json!([0.3, 0.5, 0.65, 0.86]);
    intended["pbrMetallicRoughness"]["roughnessFactor"] = json!(0.67);
    assert_eq!(c_glb.root["materials"][new_slot], intended);

    t.ok(&["import", "c.glb", "reopened"]);
    fs::remove_file(t.0.join("c.glb")).expect("remove second source GLB too");
    t.ok(&["verify", "reopened"]);
    t.ok(&["export", "reopened", "reopened.glb"]);
    let reexport = t.bytes("reopened.glb");
    let reopened = Asset::parse(&reexport);
    assert_eq!(reopened.surface(0, cap), c_glb.surface(0, cap));
    assert_eq!(reopened.surface(1, 0), c_glb.surface(1, 0));
    assert_eq!(reopened.root["materials"], c_glb.root["materials"]);
    assert_eq!(reexport, bytes_c);

    t.reject(
        &["undo", "tinted", checkpoint(&b), "wrong-head"],
        Some("wrong-head"),
    );
    let u1 = t.ok(&["undo", "tinted", checkpoint(&c), "undo-tint"]);
    assert_eq!(u1["revision"], 3);
    assert_ne!(checkpoint(&u1), checkpoint(&b));
    t.ok(&["verify", "undo-tint"]);
    t.ok(&["export", "undo-tint", "undo-tint.glb"]);
    assert_eq!(t.bytes("undo-tint.glb"), bytes_b);
    let u2 = t.ok(&["undo", "undo-tint", checkpoint(&u1), "undo-panel"]);
    assert_eq!(u2["revision"], 4);
    assert_ne!(checkpoint(&u2), checkpoint(&base));
    t.ok(&["verify", "undo-panel"]);
    t.ok(&["export", "undo-panel", "undo-panel.glb"]);
    assert_eq!(t.bytes("undo-panel.glb"), bytes_a);
    for file in ["graph.json", "arena.bin", "history.bin"] {
        assert_eq!(
            t.bytes(&format!("undo-tint/{file}")),
            t.bytes(&format!("geometry/{file}"))
        );
        assert_eq!(
            t.bytes(&format!("undo-panel/{file}")),
            t.bytes(&format!("native/{file}"))
        );
    }
}

#[test]
fn stale_or_foreign_plans_and_occupied_output_paths_fail_without_mutation() {
    let t = Run::new();
    t.detached(SOURCE, "native");
    let unmodified = t.snapshot("native");
    apply_panel(&t);
    t.reject(
        &["apply", "geometry", "panel.plan.json", "stale"],
        Some("stale"),
    );
    t.reject(
        &["plan", "geometry", "panel.json", "stale-plan.json"],
        Some("stale-plan.json"),
    );
    let (mut root, bytes) = fixture();
    root["nodes"][1]["translation"][0] = json!(4.0);
    t.write("foreign.glb", &glb(&root, &bytes));
    t.ok(&["import", "foreign.glb", "foreign"]);
    t.reject(&["import", "foreign.glb", "native"], None);
    t.reject(
        &["apply", "foreign", "panel.plan.json", "cross-project"],
        Some("cross-project"),
    );
    t.reject(&["apply", "native", "panel.plan.json", "native"], None);
    t.reject(&["apply", "native", "panel.plan.json", "native/."], None);
    t.reject(&["plan", "native", "panel.json", "panel.plan.json"], None);
    t.reject(
        &["plan", "native", "panel.json", "native/inner.plan.json"],
        Some("native/inner.plan.json"),
    );
    let mut forged: Value =
        serde_json::from_slice(&t.bytes("panel.plan.json")).expect("bound plan");
    forged["edit"]["depth_m"] = json!(0.03);
    t.input("forged.plan.json", &forged);
    t.reject(
        &["apply", "native", "forged.plan.json", "forged"],
        Some("forged"),
    );
    let edited = t.ok(&["inspect", "geometry"]);
    let foreign = t.ok(&["inspect", "foreign"]);
    assert_ne!(checkpoint(&edited), checkpoint(&foreign));
    t.reject(
        &["undo", "geometry", checkpoint(&foreign), "foreign-undo"],
        Some("foreign-undo"),
    );
    let mut bad_scope = panel_intent(0);
    bad_scope["edit"]["triangles"] = json!([0, 0]);
    t.input("bad-scope.json", &bad_scope);
    t.reject(
        &["plan", "native", "bad-scope.json", "bad.plan.json"],
        Some("bad.plan.json"),
    );

    t.write("occupied.glb", b"sentinel");
    t.reject(&["export", "native", "occupied.glb"], None);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("occupied.glb", t.0.join("alias.glb"))
            .expect("create local output alias");
        t.reject(&["export", "native", "alias.glb"], None);
    }
    assert_eq!(t.bytes("occupied.glb"), b"sentinel");
    assert_eq!(unmodified, t.snapshot("native"));
}

#[test]
fn invalid_geometry_or_unsupported_dependencies_never_create_project() {
    let t = Run::new();
    let (root, bin) = fixture();
    let mut short = glb(&root, &bin);
    short.pop();
    t.write("truncated.glb", &short);
    t.reject(&["import", "truncated.glb", "truncated"], Some("truncated"));
    let mut unsupported = root.clone();
    unsupported["extensionsUsed"] = json!(["EXT_roundtrip_test_unknown"]);
    unsupported["extensionsRequired"] = unsupported["extensionsUsed"].clone();
    unsupported["extensions"] = json!({"EXT_roundtrip_test_unknown":{}});
    t.write("required.glb", &glb(&unsupported, &bin));
    let err = t.reject(&["import", "required.glb", "required"], Some("required"));
    assert!(err.contains("EXT_roundtrip_test_unknown"), "{err}");
    let mut external = root.clone();
    external["images"] = json!([{"uri":"outside.png"}]);
    external["textures"] = json!([{"source":0}]);
    external["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"] = json!({"index":0});
    t.write("externally-textured.glb", &glb(&external, &bin));
    let err = t.reject(
        &["import", "externally-textured.glb", "externally-textured"],
        Some("externally-textured"),
    );
    assert!(err.contains("/images/0/uri"), "{err}");
    let mut overrun = root.clone();
    overrun["accessors"][0]["count"] = json!(5000);
    t.write("overrun.glb", &glb(&overrun, &bin));
    t.reject(&["import", "overrun.glb", "overrun"], Some("overrun"));
    let mut index_past_end = bin.clone();
    index_past_end[INDEX_OFFSET..INDEX_OFFSET + 2].copy_from_slice(&4_u16.to_le_bytes());
    t.write("bad-index.glb", &glb(&root, &index_past_end));
    t.reject(&["import", "bad-index.glb", "bad-index"], Some("bad-index"));
    let mut nonfinite = bin;
    nonfinite[POSITION_OFFSET..POSITION_OFFSET + 4].copy_from_slice(&f32::NAN.to_le_bytes());
    t.write("nonfinite.glb", &glb(&root, &nonfinite));
    t.reject(&["import", "nonfinite.glb", "nonfinite"], Some("nonfinite"));
}

#[test]
fn unsealed_store_mutation_blocks_verify_and_export() {
    let t = Run::new();
    t.detached(SOURCE, "native");
    let mut arena = t.bytes("native/arena.bin");
    arena[0] ^= 1;
    t.write("native/arena.bin", &arena);
    t.reject(&["verify", "native"], None);
    t.reject(&["export", "native", "tampered.glb"], Some("tampered.glb"));
}
