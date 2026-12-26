use sculta_core::import::read_glb_bytes;
use sculta_core::Scene;
use sculta_lang::{eval_script, Dialect};

fn glb_json(glb: &[u8]) -> serde_json::Value {
    let len = u32::from_le_bytes([glb[12], glb[13], glb[14], glb[15]]) as usize;
    serde_json::from_slice(&glb[20..20 + len]).expect("valid glb json")
}

fn eval_scene_glb(src: &str) -> (Scene, serde_json::Value, Vec<u8>) {
    let mut s = Scene::new();
    eval_script(&mut s, Dialect::Pipe, src).expect("script should evaluate");
    let glb = s.export_scene_glb_bytes(true).expect("scene glb export");
    let json = glb_json(&glb);
    (s, json, glb)
}

#[test]
fn clearcoat_exports_khr_extension_and_extensions_used() {
    let (_, j, _) = eval_scene_glb(
        r#"box(10,10,10) | mat(name="paint", color=(0.667, 0.133, 0.133), clearcoat=1, clearcoat_roughness=0.1)"#,
    );
    let mat = &j["materials"][0];
    let cc = &mat["extensions"]["KHR_materials_clearcoat"];
    assert!((cc["clearcoatFactor"].as_f64().unwrap() - 1.0).abs() < 1e-5, "{cc}");
    assert!(
        (cc["clearcoatRoughnessFactor"].as_f64().unwrap() - 0.1).abs() < 1e-5,
        "{cc}"
    );
    assert!(
        j["extensionsUsed"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e == "KHR_materials_clearcoat"),
        "{}",
        j["extensionsUsed"]
    );
}

#[test]
fn sheen_exports_khr_extension_and_extensions_used() {
    let (_, j, _) = eval_scene_glb(
        r#"box(10,10,10) | mat(name="velvet", sheen=(1,1,1), sheen_roughness=0.3)"#,
    );
    let mat = &j["materials"][0];
    let sheen = &mat["extensions"]["KHR_materials_sheen"];
    let sc = sheen["sheenColorFactor"].as_array().unwrap();
    for c in sc {
        assert!((c.as_f64().unwrap() - 1.0).abs() < 1e-5, "{sheen}");
    }
    assert!(
        (sheen["sheenRoughnessFactor"].as_f64().unwrap() - 0.3).abs() < 1e-5,
        "{sheen}"
    );
    assert!(
        j["extensionsUsed"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e == "KHR_materials_sheen"),
        "{}",
        j["extensionsUsed"]
    );
}

#[test]
fn alpha_cutoff_sets_mask_and_blend_wins_over_mask() {
    let (_, j_mask, _) = eval_scene_glb(
        r#"box(10,10,10) | mat(name="leaf", alpha_cutoff=0.4)"#,
    );
    let m_mask = &j_mask["materials"][0];
    assert_eq!(m_mask["alphaMode"].as_str(), Some("MASK"));
    assert!((m_mask["alphaCutoff"].as_f64().unwrap() - 0.4).abs() < 1e-5);

    let (_, j_blend, _) = eval_scene_glb(
        r#"box(10,10,10) | mat(name="glass", alpha=0.5, alpha_cutoff=0.4)"#,
    );
    let m_blend = &j_blend["materials"][0];
    assert_eq!(m_blend["alphaMode"].as_str(), Some("BLEND"));
    assert!(m_blend.get("alphaCutoff").is_none(), "{m_blend}");
}

#[test]
fn out_of_range_material_v2_params_return_single_line_errors() {
    for (src, want) in [
        (r#"box(10,10,10) | mat(name="bad", clearcoat=2)"#, "clearcoat"),
        (r#"box(10,10,10) | mat(name="bad", alpha_cutoff=-1)"#, "alpha_cutoff"),
        (
            r#"box(10,10,10) | mat(name="bad", clearcoat_roughness=-0.1)"#,
            "clearcoat_roughness",
        ),
        (
            r#"box(10,10,10) | mat(name="bad", sheen_roughness=1.5)"#,
            "sheen_roughness",
        ),
    ] {
        let mut s = Scene::new();
        let err = eval_script(&mut s, Dialect::Pipe, src).expect_err("expected validation error");
        assert!(err.contains(want), "{src} -> {err}");
        assert_eq!(err.lines().count(), 1, "expected 1-line error: {err}");
    }
}

#[test]
fn material_v2_round_trips_through_glb_import() {
    let (s, _, scene_glb) = eval_scene_glb(
        r#"p = box(10,10,10) | mat(name="car_velvet", color=(0.667, 0.133, 0.133), clearcoat=0.85, clearcoat_roughness=0.25, sheen=(0.8, 0.4, 0.2), sheen_roughness=0.35, alpha_cutoff=0.4)"#,
    );
    let orig = &s.get_part("p").unwrap().materials[0];
    let imported = read_glb_bytes(&scene_glb).expect("import glb");
    let imp = imported
        .materials
        .iter()
        .find(|m| m.name == "car_velvet")
        .expect("imported material present");
    assert!((imp.clearcoat - orig.clearcoat).abs() < 1e-4);
    assert!((imp.clearcoat_roughness - orig.clearcoat_roughness).abs() < 1e-4);
    for i in 0..3 {
        assert!(
            (imp.sheen_color[i] - orig.sheen_color[i]).abs() < 1e-4,
            "sheen_color[{i}]: got {} vs {}",
            imp.sheen_color[i],
            orig.sheen_color[i]
        );
    }
    assert!((imp.sheen_roughness - orig.sheen_roughness).abs() < 1e-4);
    assert!(
        (imp.alpha_cutoff.expect("alpha_cutoff Some") - orig.alpha_cutoff.unwrap()).abs() < 1e-4
    );
}
