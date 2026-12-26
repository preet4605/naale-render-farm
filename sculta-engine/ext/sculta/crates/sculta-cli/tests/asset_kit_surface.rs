//! Ensure the optional authored recipe reaches the native GLB output as real texture bindings.

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct Scratch(PathBuf);

impl Scratch {
    fn make() -> Self {
        let nonce = COUNTER.fetch_add(1, Ordering::Relaxed);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("sculta-kit-surface-{}-{now}-{nonce}", std::process::id()));
        fs::create_dir(&path).expect("unique scratch");
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(args: &[&Path]) {
    let output = Command::new(env!("CARGO_BIN_EXE_sculta"))
        .arg("kit")
        .args(args)
        .output()
        .expect("run native kit entry");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
}

#[test]
fn masonry_maps_reach_actual_bound_wall_trim_and_route_primitives() {
    let scratch = Scratch::make();
    let output = scratch.0.join("finished");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/asset-kit/plaza-masonry.json");
    run(&[Path::new("build"), &source, &output]);
    run(&[Path::new("verify"), &output]);

    let raw = fs::read(output.join("scene.glb")).unwrap();
    assert_eq!(&raw[0..4], b"glTF");
    let json_size = u32::from_le_bytes(raw[12..16].try_into().unwrap()) as usize;
    let root: Value = serde_json::from_slice(&raw[20..20 + json_size]).unwrap();
    let images = root["images"].as_array().unwrap();
    assert_eq!(images.len(), 6);
    assert!(images.iter().all(|v| v["mimeType"] == "image/png" && v["bufferView"].is_u64()));
    let texture_source = |slot: &Value| {
        let texture = &root["textures"][slot["index"].as_u64().unwrap() as usize];
        texture["source"].as_u64().unwrap() as usize
    };
    for (part, prefix) in [("gate_wall", "asset_kit_ashlar_"), ("arch_reveal", "asset_kit_dressed_"), ("approach", "asset_kit_dressed_")] {
        let n = root["nodes"].as_array().unwrap().iter().find(|n| n["name"] == part).unwrap();
        let mesh = &root["meshes"][n["mesh"].as_u64().unwrap() as usize];
        for prim in mesh["primitives"].as_array().unwrap() {
            assert!(prim["attributes"]["TEXCOORD_0"].is_u64());
            let mat = &root["materials"][prim["material"].as_u64().unwrap() as usize];
            let pbr = &mat["pbrMetallicRoughness"];
            let slots = [
                (&pbr["baseColorTexture"], "base.png"),
                (&mat["normalTexture"], "normal.png"),
                (&pbr["metallicRoughnessTexture"], "orm.png"),
            ];
            for (slot, suffix) in slots {
                let source = texture_source(slot);
                assert_eq!(images[source]["name"], format!("{prefix}{suffix}"));
            }
            assert_eq!(texture_source(&mat["occlusionTexture"]), texture_source(&pbr["metallicRoughnessTexture"]));
        }
    }
}
