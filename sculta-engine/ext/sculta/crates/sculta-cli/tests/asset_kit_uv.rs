//! Neutral kit UV and material wiring, not a silhouette, relighting or texture-quality test.

use sculta_core::Scene;
use sculta_lang::{eval_script_typed, Dialect};
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const RECIPE: &str = r#"{
  "schema_version": 1,
  "crest_shift": 0.0,
  "gate": {
    "wall_width": 4.8,
    "wall_height": 3.65,
    "depth": 0.8,
    "opening_width": 2.4,
    "spring": 1.95,
    "rise": 1.2,
    "trim_width": 0.18,
    "segments": 20
  }
}"#;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock after epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "sculta-kit-uv-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir(&path).expect("create test-owned scratch directory");
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn assert_surface(part: &str, name: &str, metal: f64, rough: f64) {
    let (expected_name, expected_metal, expected_rough) = match part {
        "gate_wall" | "crest_inlay" => ("stone", 0.0, 0.84),
        "crest" => ("cast_bronze", 0.76, 0.38),
        _ => return,
    };
    assert_eq!(name, expected_name, "{part}: wrong bound material");
    assert!((metal - expected_metal).abs() < 1e-5, "{part}: metallic={metal}");
    assert!((rough - expected_rough).abs() < 1e-5, "{part}: roughness={rough}");
}

fn index(value: &Value) -> usize {
    usize::try_from(value.as_u64().expect("nonnegative GLB integer"))
        .expect("GLB integer fits usize")
}

fn offset(value: &Value, field: &str) -> usize {
    value.get(field).map_or(0, index)
}

fn word(buf: &[u8], at: usize) -> [u8; 4] {
    buf[at..at + 4].try_into().expect("four-byte GLB field")
}

fn glb_chunks(glb: &[u8]) -> (Value, &[u8]) {
    assert_eq!(&glb[0..4], b"glTF");
    assert_eq!(u32::from_le_bytes(word(glb, 4)), 2);
    assert_eq!(u32::from_le_bytes(word(glb, 8)) as usize, glb.len());
    let json_end = 20 + u32::from_le_bytes(word(glb, 12)) as usize;
    assert_eq!(&glb[16..20], b"JSON");
    let json = serde_json::from_slice(&glb[20..json_end]).expect("read GLB JSON");
    let bin_end = json_end + 8 + u32::from_le_bytes(word(glb, json_end)) as usize;
    assert_eq!(&glb[json_end + 4..json_end + 8], b"BIN\0");
    (json, &glb[json_end + 8..bin_end])
}

fn assert_glb_uvs_and_materials(glb: &[u8]) -> (BTreeSet<String>, usize) {
    let (json, bin) = glb_chunks(glb);
    let mut names = BTreeSet::new();
    let mut total_uvs = 0;
    for node in json["nodes"].as_array().expect("GLB nodes") {
        let Some(mesh_id) = node.get("mesh") else { continue };
        let name = node["name"].as_str().expect("named kit GLB node");
        assert!(names.insert(name.to_owned()), "duplicate GLB node {name}");
        let primitives = json["meshes"][index(mesh_id)]["primitives"]
            .as_array()
            .expect("GLB mesh primitives");
        assert!(!primitives.is_empty(), "{name}: no GLB primitives");
        for (i, primitive) in primitives.iter().enumerate() {
            let attributes = &primitive["attributes"];
            let uv_id = attributes.get("TEXCOORD_0").unwrap_or_else(|| {
                panic!("{name}[{i}]: missing GLB TEXCOORD_0");
            });
            let uv = &json["accessors"][index(uv_id)];
            let position = &json["accessors"][index(&attributes["POSITION"])];
            let count = index(&uv["count"]);
            assert!(count > 0, "{name}[{i}]: no GLB UV values");
            assert_eq!(uv["count"], position["count"], "{name}[{i}]: UV count");
            assert_eq!(uv["type"], "VEC2");
            // The native kit exporter currently emits FLOAT UVs. Read the GLB bytes
            // directly: the native importer replaces non-finite coordinates with zero.
            assert_eq!(uv["componentType"], 5126);
            let view = &json["bufferViews"][index(&uv["bufferView"])];
            assert_eq!(view["buffer"], 0);
            let start = offset(view, "byteOffset");
            let bytes = &bin[start..start + index(&view["byteLength"])];
            let stride = view.get("byteStride").map_or(8, index);
            assert!(stride >= 8, "{name}[{i}]: undersized GLB UV stride");
            let start = offset(uv, "byteOffset");
            let read_uv = |v| {
                let at = start + v * stride;
                [at, at + 4].map(|component| f32::from_le_bytes(word(bytes, component)))
            };
            let first = read_uv(0);
            let mut varied = false;
            for v in 0..count {
                let pair = read_uv(v);
                assert!(
                    pair.iter().all(|c| c.is_finite()),
                    "{name}[{i}]: non-finite GLB UV at vertex {v}"
                );
                varied |= pair != first;
            }
            assert!(varied, "{name}[{i}]: constant GLB UVs");
            total_uvs += count;

            let mat = &json["materials"][index(&primitive["material"])];
            let pbr = &mat["pbrMetallicRoughness"];
            assert_surface(
                name,
                mat["name"].as_str().expect("bound GLB material name"),
                pbr["metallicFactor"].as_f64().expect("GLB metallic factor"),
                pbr["roughnessFactor"].as_f64().expect("GLB roughness factor"),
            );
        }
    }
    (names, total_uvs)
}

#[test]
fn neutral_kit_preserves_uv0_and_stone_bronze_wiring() {
    let scratch = Scratch::new();
    let recipe = scratch.0.join("recipe.json");
    let built = scratch.0.join("built");
    fs::write(&recipe, RECIPE).expect("write neutral test recipe");
    let build = Command::new(env!("CARGO_BIN_EXE_sculta"))
        .args(["kit", "build"])
        .arg(&recipe)
        .arg(&built)
        .output()
        .expect("run sculta kit build");
    assert!(
        build.status.success(),
        "kit build failed: {}\n{}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );

    let source = fs::read_to_string(built.join("scene.sculta")).expect("read built kit source");
    let mut scene = Scene::new();
    scene.strict_manifold = true;
    scene.allow_fs_import = false;
    let result = eval_script_typed(&mut scene, Dialect::Pipe, &source).expect("evaluate kit source");
    assert!(result.ok, "{}", result.text);
    let render_parts: BTreeSet<_> = scene.part_names().into_iter().collect();
    for required in ["gate_wall", "crest", "crest_inlay"] {
        assert!(render_parts.contains(required), "missing render part {required}");
    }
    let mut render_corners = 0;
    for name in &render_parts {
        let mesh = scene.get_part(name).expect("kit render mesh");
        assert!(!mesh.faces.is_empty(), "{name}: no render faces");
        for (i, face) in mesh.faces.iter().enumerate() {
            assert_eq!(face.uvs.len(), face.verts.len(), "{name}[{i}]: missing render UVs");
            assert!(
                face.uvs.iter().flatten().all(|c| c.is_finite()),
                "{name}[{i}]: non-finite render UV"
            );
            render_corners += face.uvs.len();
            let mat = mesh.materials.get(usize::from(face.mat_id)).expect("bound render material");
            assert_surface(name, &mat.name, f64::from(mat.metallic), f64::from(mat.roughness));
        }
    }

    let glb = fs::read(built.join("scene.glb")).expect("read exported kit GLB");
    let (export_parts, glb_uvs) = assert_glb_uvs_and_materials(&glb);
    assert_eq!(render_parts, export_parts, "different render and GLB parts");
    eprintln!(
        "{} kit parts: {render_corners} finite render UV corners, {glb_uvs} finite GLB UV pairs",
        render_parts.len()
    );
}
