use sculta_core::Scene;
use sculta_lang::{eval_script, Dialect};

fn glb_json(glb: &[u8]) -> serde_json::Value {
    let len = u32::from_le_bytes([glb[12], glb[13], glb[14], glb[15]]) as usize;
    serde_json::from_slice(&glb[20..20 + len]).expect("valid glb json")
}

#[test]
fn lights_camera_and_sky_export_to_gltf() {
    let mut s = Scene::new();
    let src = "p = box(1,1,1)\n\
               key = light(at=(2,-2,3), color=(1,0.9,0.8), intensity=40)\n\
               spot(name=\"rim\", at=(0,3,3), target=(0,0,0), angle=25)\n\
               sun(dir=(-1,-1,-2))\n\
               camera(eye=(5,-5,3), target=(0,0,0.5), fov=35)\n\
               sky(elevation=20, azimuth=120)\n";
    eval_script(&mut s, Dialect::Pipe, src).unwrap();
    assert_eq!(s.lighting.lights.len(), 3);
    assert_eq!(s.lighting.lights[0].name, "light1");
    assert_eq!(s.lighting.lights[1].name, "rim");
    let j = glb_json(&s.export_scene_glb_bytes(true).unwrap());
    let lights = j["extensions"]["KHR_lights_punctual"]["lights"].as_array().unwrap();
    let types: Vec<&str> = lights.iter().map(|l| l["type"].as_str().unwrap()).collect();
    assert_eq!(types, ["point", "spot", "directional"]);
    assert!(j["extensionsUsed"].as_array().unwrap().iter().any(|e| e == "KHR_lights_punctual"));
    assert!((j["cameras"][0]["perspective"]["yfov"].as_f64().unwrap() - 35f64.to_radians()).abs() < 1e-9);
    let nodes = j["nodes"].as_array().unwrap();
    let roots = j["scenes"][0]["nodes"].as_array().unwrap();
    let cam = nodes.iter().position(|n| n.get("camera").is_some()).unwrap();
    assert!(roots.iter().any(|r| r.as_u64() == Some(cam as u64)));
    // Y-up export maps (x, y, z) -> (x, z, -y).
    let t: Vec<f64> = nodes[cam]["translation"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    assert_eq!(t, [5.0, 3.0, 5.0]);
    assert!(nodes[cam]["rotation"].is_array());
    assert_eq!(j["asset"]["extras"]["sculta_sky"]["elevation_deg"].as_f64(), Some(20.0));
    assert!(nodes.iter().any(|n| n.get("mesh").is_some()), "the box mesh is still exported");
}

#[test]
fn bad_lighting_arguments_are_rejected() {
    for (src, want) in [
        ("spot(angle=120)", "angle"),
        ("light(angle=30)", "angle"),
        ("sun(dir=(0,0,0))", "dir"),
        ("light(intensity=-1)", "intensity"),
        ("camera(fov=0)", "fov"),
        ("camera(eye=(1,1,1), target=(1,1,1))", "target"),
        ("sky(turbidity=50)", "turbidity"),
        ("sun(range=5)", "range"),
        ("light(bogus=1)", "bogus"),
        ("light((1,2,3))", "light"),
    ] {
        let mut s = Scene::new();
        match eval_script(&mut s, Dialect::Pipe, src) {
            Ok(_) => panic!("expected an error for: {src}"),
            Err(e) => assert!(e.contains(want), "{src} -> {e}"),
        }
    }
}

#[test]
fn rerunning_a_named_light_replaces_it() {
    let mut s = Scene::new();
    eval_script(&mut s, Dialect::Pipe, "light(name=\"key\", intensity=10)").unwrap();
    eval_script(&mut s, Dialect::Pipe, "light(name=\"key\", intensity=30)").unwrap();
    assert_eq!(s.lighting.lights.len(), 1);
    assert_eq!(s.lighting.lights[0].intensity, 30.0);
}

#[test]
fn rollback_restores_lighting() {
    let mut s = Scene::new();
    eval_script(&mut s, Dialect::Pipe, "light(name=\"key\")\ncheckpoint(\"a\")\nsun()\ncamera(eye=(3,3,3))\nrollback(\"a\")").unwrap();
    assert_eq!(s.lighting.lights.len(), 1);
    assert_eq!(s.lighting.lights[0].name, "key");
    assert!(s.lighting.camera.is_none());
}

#[test]
fn usage_hint_lists_light_arguments() {
    let mut s = Scene::new();
    let e = match eval_script(&mut s, Dialect::Pipe, "spot(angle=200)") {
        Ok(_) => panic!("expected an error"),
        Err(e) => e,
    };
    assert!(e.contains("usage: spot("), "{e}");
}
