use sculta_core::anim::{add_glb_animation, SceneAnim};
use sculta_core::Scene;
use sculta_lang::{eval_script, Dialect};

fn parse_glb(glb: &[u8]) -> (serde_json::Value, Vec<u8>) {
    assert!(glb.len() >= 20 && &glb[0..4] == b"glTF" && &glb[16..20] == b"JSON");
    let jlen = u32::from_le_bytes([glb[12], glb[13], glb[14], glb[15]]) as usize;
    let json: serde_json::Value =
        serde_json::from_slice(&glb[20..20 + jlen]).expect("valid glb json");
    let bin_off = 20 + jlen;
    let bin = if bin_off < glb.len() {
        let blen = u32::from_le_bytes([
            glb[bin_off],
            glb[bin_off + 1],
            glb[bin_off + 2],
            glb[bin_off + 3],
        ]) as usize;
        assert_eq!(&glb[bin_off + 4..bin_off + 8], b"BIN\0");
        glb[bin_off + 8..bin_off + 8 + blen].to_vec()
    } else {
        Vec::new()
    };
    (json, bin)
}

fn read_accessor_f32(json: &serde_json::Value, bin: &[u8], acc_idx: usize) -> Vec<f32> {
    let acc = &json["accessors"][acc_idx];
    let bv_idx = acc["bufferView"].as_u64().expect("accessor bufferView") as usize;
    let bv = &json["bufferViews"][bv_idx];
    let offset = bv["byteOffset"].as_u64().unwrap_or(0) as usize;
    let length = bv["byteLength"].as_u64().expect("bufferView byteLength") as usize;
    let slice = &bin[offset..offset + length];
    slice
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect()
}

#[test]
fn pos_keys_export_translation_channel_and_valid_accessors() {
    let mut s = Scene::new();
    let src = "cube = box(1,1,1)\n\
               camera(eye=(5,-5,3), target=(0,0,0))\n\
               key(node=\"cube\", t=0, pos=(0,0,0))\n\
               key(node=\"cube\", t=2, pos=(10,0,0), ease=\"quad_in_out\")\n";
    eval_script(&mut s, Dialect::Pipe, src).unwrap();
    let glb = s.export_scene_glb_bytes(true).unwrap();
    let (j, bin) = parse_glb(&glb);

    let anims = j["animations"].as_array().unwrap();
    assert_eq!(anims.len(), 1);
    assert_eq!(anims[0]["name"], "sculta");

    let nodes = j["nodes"].as_array().unwrap();
    let cube_idx = nodes
        .iter()
        .position(|n| n["name"] == "cube" && n.get("mesh").is_some())
        .unwrap();

    let channels = anims[0]["channels"].as_array().unwrap();
    let ch = channels
        .iter()
        .find(|c| {
            c["target"]["node"].as_u64() == Some(cube_idx as u64)
                && c["target"]["path"] == "translation"
        })
        .expect("translation channel on cube");

    let bvs = j["bufferViews"].as_array().unwrap();
    for acc in j["accessors"].as_array().unwrap() {
        let bv = acc["bufferView"].as_u64().unwrap() as usize;
        assert!(bv < bvs.len(), "accessor bufferView {bv} out of bounds");
    }

    let sampler_idx = ch["sampler"].as_u64().unwrap() as usize;
    let out_acc = anims[0]["samplers"][sampler_idx]["output"].as_u64().unwrap() as usize;
    let vals = read_accessor_f32(&j, &bin, out_acc);
    assert!(vals.len() >= 6);
    let last = &vals[vals.len() - 3..];
    assert!((last[0] - 10.0).abs() < 1e-4, "last={last:?}");
    assert!(last[1].abs() < 1e-4, "last={last:?}");
    assert!(last[2].abs() < 1e-4, "last={last:?}");
}

#[test]
fn rot_keys_produce_unit_quaternions() {
    let mut s = Scene::new();
    let src = "cube = box(1,1,1)\n\
               anim(fps=12)\n\
               key(node=\"cube\", t=0, rot=(0,0,0))\n\
               key(node=\"cube\", t=1, rot=(45,90,180))\n";
    eval_script(&mut s, Dialect::Pipe, src).unwrap();
    let glb = s.export_scene_glb_bytes(true).unwrap();
    let (j, bin) = parse_glb(&glb);

    let anim = &j["animations"][0];
    let ch = anim["channels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["target"]["path"] == "rotation")
        .expect("rotation channel");
    let sampler_idx = ch["sampler"].as_u64().unwrap() as usize;
    let out_acc = anim["samplers"][sampler_idx]["output"].as_u64().unwrap() as usize;
    let vals = read_accessor_f32(&j, &bin, out_acc);
    assert!(!vals.is_empty() && vals.len() % 4 == 0);
    for q in vals.chunks_exact(4) {
        let norm = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        assert!((norm - 1.0).abs() < 1e-4, "non-unit quat {q:?} norm={norm}");
    }
}

#[test]
fn constrain_track_to_camera_produces_rotation_channel() {
    let mut s = Scene::new();
    let src = "cube = box(1,1,1)\n\
               camera(eye=(5,-5,3), target=(0,0,0))\n\
               key(node=\"cube\", t=0, pos=(0,0,0))\n\
               key(node=\"cube\", t=1, pos=(5,0,0))\n\
               constrain(node=\"camera\", track_to=\"cube\")\n";
    eval_script(&mut s, Dialect::Pipe, src).unwrap();
    let glb = s.export_scene_glb_bytes(true).unwrap();
    let (j, bin) = parse_glb(&glb);

    let nodes = j["nodes"].as_array().unwrap();
    let cam_idx = nodes
        .iter()
        .position(|n| n["name"] == "camera" && n.get("camera").is_some())
        .unwrap();

    let anim = &j["animations"][0];
    let ch = anim["channels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| {
            c["target"]["node"].as_u64() == Some(cam_idx as u64)
                && c["target"]["path"] == "rotation"
        })
        .expect("rotation channel on camera");
    let sampler_idx = ch["sampler"].as_u64().unwrap() as usize;
    let out_acc = anim["samplers"][sampler_idx]["output"].as_u64().unwrap() as usize;
    let vals = read_accessor_f32(&j, &bin, out_acc);
    assert!(!vals.is_empty() && vals.len() % 4 == 0);
    for q in vals.chunks_exact(4) {
        let norm = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        assert!((norm - 1.0).abs() < 1e-4, "non-unit quat {q:?}");
    }
}

#[test]
fn constrain_follow_path_last_sample_matches_final_point() {
    let mut s = Scene::new();
    let src = "cube = box(1,1,1)\n\
               constrain(node=\"cube\", follow_path=[(0,0,0), (4,0,0), (4,6,2)], t0=0, t1=2)\n";
    eval_script(&mut s, Dialect::Pipe, src).unwrap();
    let glb = s.export_scene_glb_bytes(true).unwrap();
    let (j, bin) = parse_glb(&glb);

    let anim = &j["animations"][0];
    let ch = anim["channels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["target"]["path"] == "translation")
        .expect("translation channel");
    let sampler_idx = ch["sampler"].as_u64().unwrap() as usize;
    let out_acc = anim["samplers"][sampler_idx]["output"].as_u64().unwrap() as usize;
    let vals = read_accessor_f32(&j, &bin, out_acc);
    let last = &vals[vals.len() - 3..];
    // Final point (4, 6, 2) in Z-up -> (4, 2, -6) in Y-up.
    assert!((last[0] - 4.0).abs() < 1e-4, "last={last:?}");
    assert!((last[1] - 2.0).abs() < 1e-4, "last={last:?}");
    assert!((last[2] - (-6.0)).abs() < 1e-4, "last={last:?}");
}

#[test]
fn bad_anim_statements_produce_single_line_errors() {
    let cases = [
        ("cube = box(1,1,1)\nkey(node=\"ghost\", t=0, pos=(0,0,0))", "unknown node 'ghost'"),
        ("cube = box(1,1,1)\nkey(node=\"cube\", t=0, pos=(0,0,0), ease=\"bogus\")", "unknown ease"),
        ("cube = box(1,1,1)\nkey(node=\"cube\", t=-1, pos=(0,0,0))", "t must be"),
        ("cube = box(1,1,1)\nkey(node=\"cube\", t=0)", "pos, rot, or scale"),
    ];
    for (src, want) in cases {
        let mut s = Scene::new();
        let err = eval_script(&mut s, Dialect::Pipe, src).expect_err(src);
        assert!(!err.contains('\n'), "expected single-line error for {src}: {err}");
        assert!(err.contains(want), "expected '{want}' in '{err}'");
    }
}

#[test]
fn rollback_restores_anim() {
    let mut s = Scene::new();
    let src = "cube = box(1,1,1)\n\
               anim(fps=30)\n\
               key(node=\"cube\", t=0, pos=(0,0,0))\n\
               checkpoint(\"a\")\n\
               anim(fps=60)\n\
               key(node=\"cube\", t=2, pos=(5,0,0))\n\
               rollback(\"a\")\n";
    eval_script(&mut s, Dialect::Pipe, src).unwrap();
    assert_eq!(s.anim.fps, 30.0);
    assert_eq!(s.anim.tracks.len(), 1);
    assert_eq!(s.anim.tracks[0].keys.len(), 1);
    assert_eq!(s.anim.tracks[0].keys[0].t, 0.0);
}

#[test]
fn empty_anim_is_byte_identical() {
    let mut s = Scene::new();
    eval_script(&mut s, Dialect::Pipe, "cube = box(1,1,1)").unwrap();
    let glb = s.export_scene_glb_bytes(true).unwrap();
    let out = add_glb_animation(&glb, &SceneAnim::default(), true, 1.0).unwrap();
    assert_eq!(out, glb);
}
