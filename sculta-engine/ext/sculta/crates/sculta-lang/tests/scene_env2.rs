use sculta_core::Scene;
use sculta_lang::{eval_script, Dialect};

fn strict_scene() -> Scene {
    let mut s = Scene::new();
    s.strict_manifold = true;
    s
}

fn parse_glb_json(glb: &[u8]) -> serde_json::Value {
    assert!(glb.len() >= 20 && &glb[0..4] == b"glTF" && &glb[16..20] == b"JSON");
    let jlen = u32::from_le_bytes([glb[12], glb[13], glb[14], glb[15]]) as usize;
    serde_json::from_slice(&glb[20..20 + jlen]).expect("valid glb json")
}

#[test]
fn building_creates_five_parts_in_strict_mode_and_skips_door_when_false() {
    let mut s = strict_scene();
    let src = "building(name=\"b1\", width=10, depth=10, floors=3, floor_height=3, cols=4, door=true, seed=1)\n";
    let obs = eval_script(&mut s, Dialect::Pipe, src).expect("building should evaluate in strict mode");
    assert!(obs.ok, "observation should be ok: {}", obs.text);

    for suffix in ["wall", "floor", "roof", "window", "door"] {
        let name = format!("b1_{suffix}");
        assert!(obs.parts.contains_key(&name), "missing part {name}");
    }
    let roof = obs.parts.get("b1_roof").expect("b1_roof");
    let expected_top = 3.0 * 3.0 + 0.3;
    assert!(
        (roof.bbox_max[2] - expected_top).abs() <= 0.05,
        "expected roof bbox_max[2] ~ {expected_top}, got {}",
        roof.bbox_max[2]
    );

    let mut s_nodoor = strict_scene();
    let src_nodoor = "building(name=\"b1\", width=10, depth=10, floors=3, floor_height=3, cols=4, door=false, seed=1)\n";
    let obs_nodoor = eval_script(&mut s_nodoor, Dialect::Pipe, src_nodoor).expect("building door=false");
    assert!(obs_nodoor.ok, "observation should be ok: {}", obs_nodoor.text);
    assert!(!obs_nodoor.parts.contains_key("b1_door"), "b1_door must not be created when door=false");
    assert!(obs_nodoor.parts.contains_key("b1_wall"));
}

#[test]
fn city_2x2_creates_parts_and_deterministic_glb() {
    let src = "city(name=\"c\", blocks_x=2, blocks_y=2, street=12, seed=1)\n";

    let mut s1 = strict_scene();
    let obs1 = eval_script(&mut s1, Dialect::Pipe, src).expect("city 2x2 should succeed");
    assert!(obs1.ok, "city observation should be ok: {}", obs1.text);
    assert!(
        obs1.parts.len() >= 16,
        "expected >= 16 parts for 2x2 city, got {}",
        obs1.parts.len()
    );
    let glb1 = s1.export_scene_glb_bytes(true).expect("city glb 1");

    let mut s2 = strict_scene();
    eval_script(&mut s2, Dialect::Pipe, src).expect("city 2x2 second eval");
    let glb2 = s2.export_scene_glb_bytes(true).expect("city glb 2");
    assert_eq!(glb1, glb2, "identical city scripts must produce identical GLB bytes");
}

#[test]
fn water_creates_transmissive_material_with_ior_133() {
    let mut s = strict_scene();
    let src = "water(name=\"lake\", level=2.5, size=50, at=(10, -5), opacity=0.8, roughness=0.05)\n";
    let obs = eval_script(&mut s, Dialect::Pipe, src).expect("water should succeed");
    assert!(obs.ok, "water observation should be ok: {}", obs.text);

    let mesh = s.get_part("lake").expect("lake part");
    assert!(!mesh.materials.is_empty(), "water should have material");
    assert!(mesh.materials[0].transmission > 0.5, "expected transmission > 0.5");

    let glb = s.export_scene_glb_bytes(true).expect("water glb");
    let json = parse_glb_json(&glb);
    let mats = json["materials"].as_array().expect("materials array");
    let water_mat = mats
        .iter()
        .find(|m| m["name"] == "water")
        .expect("water material in GLB");
    let trans = water_mat["extensions"]["KHR_materials_transmission"]["transmissionFactor"]
        .as_f64()
        .expect("KHR_materials_transmission");
    assert!(trans > 0.5, "expected transmissionFactor > 0.5, got {trans}");
    let ior = water_mat["extensions"]["KHR_materials_ior"]["ior"]
        .as_f64()
        .expect("KHR_materials_ior");
    assert!((ior - 1.33).abs() < 1e-4, "expected ior 1.33, got {ior}");
}

#[test]
fn fog_glb_export_and_clear() {
    let mut s = strict_scene();
    let src = "b = box(1, 1, 1)\nfog(density=0.05, height_falloff=0.2, color=(0.7, 0.8, 0.9), start=2)\n";
    eval_script(&mut s, Dialect::Pipe, src).expect("fog eval");
    assert!(s.env.fog.is_some());

    let glb = s.export_scene_glb_bytes(true).expect("glb with fog");
    let json = parse_glb_json(&glb);
    let fog_json = &json["asset"]["extras"]["sculta_fog"];
    assert!(fog_json.is_object(), "expected asset.extras.sculta_fog in GLB");
    let d = fog_json["density"].as_f64().expect("fog density");
    assert!((d - 0.05).abs() < 1e-6, "expected density 0.05, got {d}");
    assert!((fog_json["start"].as_f64().unwrap() - 2.0).abs() < 1e-6);

    eval_script(&mut s, Dialect::Pipe, "fog(density=0)\n").expect("clear fog");
    assert!(s.env.fog.is_none(), "fog(density=0) should clear fog");

    let glb_cleared = s.export_scene_glb_bytes(true).expect("glb without fog");
    let json_cleared = parse_glb_json(&glb_cleared);
    assert!(
        json_cleared["asset"]["extras"]["sculta_fog"].is_null(),
        "sculta_fog should not be present when fog is None"
    );
}

#[test]
fn rollback_restores_fog() {
    let mut s = strict_scene();
    let src = "b = box(1, 1, 1)\n\
               checkpoint(\"before\")\n\
               fog(density=0.05)\n\
               rollback(\"before\")\n";
    eval_script(&mut s, Dialect::Pipe, src).expect("rollback should succeed");
    assert!(s.env.fog.is_none(), "fog should be None after rollback");
}

#[test]
fn env2_validation_errors_are_single_line() {
    let cases = [
        ("building(floors=0)", "floors must be an integer in 1..=60"),
        ("city(blocks_x=100)", "blocks_x must be an integer in 1..=8"),
        ("water(size=0)", "size must be in 1..=100000"),
        ("fog(density=-1)", "density must be in 0..=10"),
    ];
    for (src, want) in cases {
        let mut s = strict_scene();
        let err = eval_script(&mut s, Dialect::Pipe, src).expect_err(src);
        assert!(!err.contains('\n'), "expected single-line error for {src}: {err}");
        assert!(err.contains(want), "expected '{want}' in '{err}'");
    }
}
