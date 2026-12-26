use sculta_core::import::read_glb_bytes;
use sculta_core::Scene;
use sculta_lang::{eval_script, Dialect};

const PNG_1X1: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0,
    0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn glb_json(glb: &[u8]) -> serde_json::Value {
    let len = u32::from_le_bytes([glb[12], glb[13], glb[14], glb[15]]) as usize;
    serde_json::from_slice(&glb[20..20 + len]).expect("valid glb json")
}

#[test]
fn normal_and_orm_textures_export_and_round_trip() {
    let mut s = Scene::new();
    s.insert_asset("n.png", PNG_1X1.to_vec());
    s.insert_asset("o.png", PNG_1X1.to_vec());
    eval_script(
        &mut s,
        Dialect::Pipe,
        r#"p = box(10,10,10) | unwrap() | mat(name="textured", normal_tex="n.png", orm_tex="o.png", normal_scale=2)"#,
    )
    .expect("script should evaluate");
    let glb = s.export_scene_glb_bytes(true).expect("scene glb export");
    let j = glb_json(&glb);

    let mat = &j["materials"][0];
    let nt = &mat["normalTexture"];
    assert!(
        nt["index"].as_u64().is_some(),
        "missing normalTexture: {mat}"
    );
    assert!((nt["scale"].as_f64().unwrap() - 2.0).abs() < 1e-5, "{nt}");

    let mr_idx = mat["pbrMetallicRoughness"]["metallicRoughnessTexture"]["index"]
        .as_u64()
        .expect("missing metallicRoughnessTexture");
    let occ_idx = mat["occlusionTexture"]["index"]
        .as_u64()
        .expect("missing occlusionTexture");
    assert_eq!(
        mr_idx, occ_idx,
        "ORM textures must share the same glTF texture index"
    );

    assert!(!j["textures"].as_array().expect("textures").is_empty());
    assert!(!j["images"].as_array().expect("images").is_empty());

    let imported = read_glb_bytes(&glb).expect("import glb");
    let imp = imported
        .materials
        .iter()
        .find(|m| m.name == "textured")
        .expect("imported material present");
    assert!(imp.normal_tex.is_some(), "normal_tex should round-trip");
    assert!(imp.orm_tex.is_some(), "orm_tex should round-trip");
    assert!((imp.normal_scale - 2.0).abs() < 1e-4);
}

#[test]
fn texture_asset_and_scale_validation_errors_are_single_line() {
    let mut s_missing = Scene::new();
    let err = eval_script(
        &mut s_missing,
        Dialect::Pipe,
        r#"box(10,10,10) | mat(normal_tex="missing.png")"#,
    )
    .expect_err("expected missing asset error");
    assert!(err.contains("missing.png"), "{err}");
    assert_eq!(err.lines().count(), 1, "expected 1-line error: {err}");

    let mut s_bad_bytes = Scene::new();
    s_bad_bytes.insert_asset("bad.bin", b"not an image".to_vec());
    let err = eval_script(
        &mut s_bad_bytes,
        Dialect::Pipe,
        r#"box(10,10,10) | mat(orm_tex="bad.bin")"#,
    )
    .expect_err("expected invalid image error");
    assert!(err.contains("not a PNG or JPEG"), "{err}");
    assert_eq!(err.lines().count(), 1, "expected 1-line error: {err}");

    let mut s_scale = Scene::new();
    let err = eval_script(
        &mut s_scale,
        Dialect::Pipe,
        r#"box(10,10,10) | mat(normal_scale=100)"#,
    )
    .expect_err("expected normal_scale range error");
    assert!(err.contains("normal_scale"), "{err}");
    assert_eq!(err.lines().count(), 1, "expected 1-line error: {err}");
}

#[test]
fn invalid_attached_texture_is_not_masked_by_a_namesake_file() {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("sculta-texture-{}-{nonce}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("same.png");
    std::fs::write(&path, PNG_1X1).unwrap();
    let mut s = Scene::new();
    s.fs_import_root = Some(dir.clone());
    s.insert_asset("same.png", b"deliberately invalid".to_vec());
    let out = eval_script(
        &mut s,
        Dialect::Pipe,
        r#"box(1,1,1) | mat(orm_tex="same.png")"#,
    );
    std::fs::remove_file(&path).unwrap();
    std::fs::remove_dir(&dir).unwrap();
    let error = out.expect_err("attached image takes precedence over file fallback");
    assert!(
        error.contains("same.png") && error.contains("not a PNG or JPEG"),
        "{error}"
    );
    assert_eq!(error.lines().count(), 1);
}
