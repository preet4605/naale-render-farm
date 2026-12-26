use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let tail = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("sculta-game-export-{}-{tail}", std::process::id()));
        std::fs::create_dir(&path).expect("make isolated test workspace");
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn cli(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sculta"))
        .current_dir(dir)
        .arg("game-export")
        .args(args)
        .output()
        .expect("run product CLI")
}

fn pass(out: Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("CLI JSON receipt")
}

fn glb(path: &Path) -> (Value, Vec<u8>) {
    let bytes = std::fs::read(path).expect("read real GLB");
    assert_eq!(&bytes[..4], b"glTF");
    let n = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let header = serde_json::from_slice(&bytes[20..20 + n]).expect("valid GLB JSON");
    (header, bytes[28 + n..].to_vec())
}

fn copy_accessor(doc: &Value, bin: &[u8], i: &Value) -> Vec<u8> {
    let a = &doc["accessors"][i.as_u64().unwrap() as usize];
    let b = &doc["bufferViews"][a["bufferView"].as_u64().unwrap() as usize];
    let s = b["byteOffset"].as_u64().unwrap_or(0) as usize;
    let n = b["byteLength"].as_u64().unwrap() as usize;
    bin[s..s + n].to_vec()
}

#[test]
fn real_cli_exports_geometry_lods_bake_collision_and_exact_rebuild() {
    let tmp = Scratch::new();
    let d = &tmp.0;
    let src = pass(cli(d, &["example", "author.json"]));
    assert_eq!(src["profile"], "charted_stone_arch");
    let build = pass(cli(d, &["build", "author.json", "result"]));
    assert_eq!(build["high_triangles"], 159_936);
    assert_eq!(build["runtime_triangles"], json!([3264, 816, 204]));
    assert_eq!(build["collider_count"], 11);
    assert!(build["normal_stats"]
        .as_array()
        .unwrap()
        .iter()
        .all(|v| v["non_flat_texels"].as_u64().unwrap() > 10_000));
    let result = d.join("result");
    let (near, near_bin) = glb(&result.join("lod0.glb"));
    let (flat, flat_bin) = glb(&result.join("flat-lod0.glb"));
    assert_eq!(near["nodes"].as_array().unwrap().len(), 17);
    assert_eq!(near["images"].as_array().unwrap().len(), 1);
    for (a, b) in near["materials"]
        .as_array()
        .unwrap()
        .iter()
        .zip(flat["materials"].as_array().unwrap())
    {
        assert_eq!(a["pbrMetallicRoughness"], b["pbrMetallicRoughness"]);
        assert!(a["normalTexture"].is_object());
        assert!(b["normalTexture"].is_null());
    }
    for (mesh_a, mesh_b) in near["meshes"]
        .as_array()
        .unwrap()
        .iter()
        .zip(flat["meshes"].as_array().unwrap())
    {
        let a = &mesh_a["primitives"][0];
        let b = &mesh_b["primitives"][0];
        for key in ["POSITION", "NORMAL", "TANGENT", "TEXCOORD_0"] {
            assert_eq!(
                copy_accessor(&near, &near_bin, &a["attributes"][key]),
                copy_accessor(&flat, &flat_bin, &b["attributes"][key]),
                "{key} differs in flat control"
            );
        }
        assert_eq!(
            copy_accessor(&near, &near_bin, &a["indices"]),
            copy_accessor(&flat, &flat_bin, &b["indices"])
        );
    }
    let inspect = pass(cli(d, &["inspect", "result"]));
    assert_eq!(inspect["exact_rebuild"], false);
    assert_eq!(inspect["manifest"]["units"], "m");
    let check = pass(cli(d, &["verify", "result"]));
    assert_eq!(check["exact_rebuild"], true);
    assert_eq!(check["checkpoint"], inspect["checkpoint"]);
    let before = std::fs::read(result.join("checkpoint.json")).unwrap();
    let occupied = cli(d, &["build", "author.json", "result"]);
    assert!(!occupied.status.success());
    let nested = cli(d, &["build", "result/recipe.json", "result/not-an-output"]);
    assert!(!nested.status.success());
    assert!(!result.join("not-an-output").exists());
    assert_eq!(
        std::fs::read(result.join("checkpoint.json")).unwrap(),
        before
    );
    let mut damaged = std::fs::read(result.join("lod2.glb")).unwrap();
    damaged[0] = 0;
    std::fs::write(result.join("lod2.glb"), damaged).unwrap();
    let refused = cli(d, &["inspect", "result"]);
    assert!(
        !refused.status.success() && String::from_utf8_lossy(&refused.stderr).contains("checksum")
    );
}

#[test]
fn unsupported_or_unsealed_inputs_refuse_to_publish() {
    let tmp = Scratch::new();
    let d = &tmp.0;
    pass(cli(d, &["example", "author.json"]));
    let mut spec: Value =
        serde_json::from_slice(&std::fs::read(d.join("author.json")).unwrap()).unwrap();
    spec["profile"] = json!("arbitrary_mesh");
    std::fs::write(d.join("bad.json"), serde_json::to_vec(&spec).unwrap()).unwrap();
    let failed = cli(d, &["build", "bad.json", "result"]);
    assert!(!failed.status.success());
    assert!(!d.join("result").exists());
    std::fs::create_dir(d.join("unsealed")).unwrap();
    assert!(!cli(d, &["verify", "unsealed"]).status.success());
    assert!(!cli(d, &["example", "author.json"]).status.success());
}
