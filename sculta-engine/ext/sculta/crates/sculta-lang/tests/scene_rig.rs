use sculta_core::anim::AnimProp;
use sculta_core::rig::{add_glb_rig, SceneRig};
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
    let offset = bv["byteOffset"].as_u64().unwrap_or(0) as usize
        + acc["byteOffset"].as_u64().unwrap_or(0) as usize;
    let length = bv["byteLength"].as_u64().expect("bufferView byteLength") as usize;
    let slice = &bin[offset..offset + length];
    slice
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect()
}

#[test]
fn two_bone_arm_skin_exports_valid_glb_skin_and_weights() {
    let mut s = Scene::new();
    let src = "arm = cyl(0.2, 2.0, z0=0)\n\
               bone(name=\"a\", at=(0,0,0), to=(0,0,1))\n\
               bone(name=\"b\", at=(0,0,1), parent=\"a\", to=(0,0,2))\n\
               skin(part=\"arm\")\n";
    eval_script(&mut s, Dialect::Pipe, src).unwrap();
    let glb = s.export_scene_glb_bytes(true).unwrap();
    let (j, bin) = parse_glb(&glb);

    let skins = j["skins"].as_array().expect("skins array");
    assert_eq!(skins.len(), 1);
    let skin0 = &skins[0];
    let joints = skin0["joints"].as_array().expect("joints array");
    assert_eq!(joints.len(), 2);

    let ibm_idx = skin0["inverseBindMatrices"].as_u64().expect("ibm accessor") as usize;
    let ibm_acc = &j["accessors"][ibm_idx];
    assert_eq!(ibm_acc["count"].as_u64(), Some(2));
    assert_eq!(ibm_acc["type"].as_str(), Some("MAT4"));

    let nodes = j["nodes"].as_array().expect("nodes array");
    let arm_node = nodes
        .iter()
        .find(|n| n["name"] == "arm" && n.get("mesh").is_some())
        .expect("arm mesh node");
    assert_eq!(arm_node["skin"].as_u64(), Some(0));

    let mesh_idx = arm_node["mesh"].as_u64().expect("mesh idx") as usize;
    let prims = j["meshes"][mesh_idx]["primitives"]
        .as_array()
        .expect("primitives");
    assert!(!prims.is_empty());

    for prim in prims {
        let attrs = &prim["attributes"];
        let pos_idx = attrs["POSITION"].as_u64().expect("POSITION") as usize;
        let j_idx = attrs["JOINTS_0"].as_u64().expect("JOINTS_0") as usize;
        let w_idx = attrs["WEIGHTS_0"].as_u64().expect("WEIGHTS_0") as usize;

        let pos_count = j["accessors"][pos_idx]["count"].as_u64().unwrap();
        assert_eq!(j["accessors"][j_idx]["count"].as_u64(), Some(pos_count));
        assert_eq!(j["accessors"][j_idx]["componentType"].as_u64(), Some(5123));
        assert_eq!(j["accessors"][w_idx]["count"].as_u64(), Some(pos_count));
        assert_eq!(j["accessors"][w_idx]["componentType"].as_u64(), Some(5126));

        let weights = read_accessor_f32(&j, &bin, w_idx);
        assert_eq!(weights.len(), (pos_count as usize) * 4);
        for w in weights.chunks_exact(4) {
            let sum = w[0] + w[1] + w[2] + w[3];
            assert!(
                (sum - 1.0).abs() < 1e-4,
                "weight vector does not sum to 1: {w:?} (sum={sum})"
            );
        }
    }
}

#[test]
fn key_on_bone_targets_bone_node_rotation_channel() {
    let mut s = Scene::new();
    let src = "arm = cyl(0.2, 2.0, z0=0)\n\
               bone(name=\"a\", at=(0,0,0), to=(0,0,1))\n\
               bone(name=\"b\", at=(0,0,1), parent=\"a\", to=(0,0,2))\n\
               skin(part=\"arm\")\n\
               key(node=\"b\", t=1, rot=(90,0,0))\n";
    eval_script(&mut s, Dialect::Pipe, src).unwrap();
    let glb = s.export_scene_glb_bytes(true).unwrap();
    let (j, _bin) = parse_glb(&glb);

    let nodes = j["nodes"].as_array().unwrap();
    let b_idx = nodes
        .iter()
        .position(|n| n["name"] == "b")
        .expect("bone b node");

    let anims = j["animations"].as_array().expect("animations");
    assert_eq!(anims.len(), 1);
    let channels = anims[0]["channels"].as_array().unwrap();
    let has_rot = channels.iter().any(|c| {
        c["target"]["node"].as_u64() == Some(b_idx as u64)
            && c["target"]["path"].as_str() == Some("rotation")
    });
    assert!(has_rot, "expected rotation channel targeting bone b ({b_idx})");
}

#[test]
fn ik_writes_finite_rot_keys_and_unit_quaternions_in_glb() {
    let mut s = Scene::new();
    let src = "arm = cyl(0.2, 2.0, z0=0)\n\
               bone(name=\"a\", at=(0,0,0), to=(0,0,1))\n\
               bone(name=\"b\", at=(0,0,1), parent=\"a\", to=(0,0,2))\n\
               skin(part=\"arm\")\n\
               ik(chain=[\"a\",\"b\"], target=(1,0,1.5), t=1)\n";
    eval_script(&mut s, Dialect::Pipe, src).unwrap();

    for name in ["a", "b"] {
        let tr = s
            .anim
            .tracks
            .iter()
            .find(|t| t.node == name && t.prop == AnimProp::Rot)
            .unwrap_or_else(|| panic!("expected Rot track on bone '{name}'"));
        assert!(!tr.keys.is_empty());
        for k in &tr.keys {
            assert!(k.v.iter().all(|c| c.is_finite()), "non-finite rot key on '{name}': {:?}", k.v);
        }
    }

    let glb = s.export_scene_glb_bytes(true).unwrap();
    let (j, bin) = parse_glb(&glb);
    let anim = &j["animations"][0];
    let channels = anim["channels"].as_array().unwrap();
    let rot_channels: Vec<_> = channels
        .iter()
        .filter(|c| c["target"]["path"] == "rotation")
        .collect();
    assert_eq!(rot_channels.len(), 2);

    for ch in rot_channels {
        let sampler_idx = ch["sampler"].as_u64().unwrap() as usize;
        let out_acc = anim["samplers"][sampler_idx]["output"].as_u64().unwrap() as usize;
        let vals = read_accessor_f32(&j, &bin, out_acc);
        assert!(!vals.is_empty() && vals.len() % 4 == 0);
        for q in vals.chunks_exact(4) {
            assert!(q.iter().all(|c| c.is_finite()), "non-finite quat {q:?}");
            let norm = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
            assert!((norm - 1.0).abs() < 1e-4, "non-unit quat {q:?} norm={norm}");
        }
    }
}

#[test]
fn bad_rig_statements_produce_single_line_errors() {
    let cases = [
        (
            "arm = cyl(0.2, 2.0, z0=0)\nskin(part=\"arm\")",
            "skin(): define bones first",
        ),
        (
            "bone(name=\"b\", at=(0,0,1), parent=\"ghost\")",
            "unknown parent bone 'ghost'",
        ),
        (
            "arm = cyl(0.2, 2.0, z0=0)\nbone(name=\"arm\", at=(0,0,0))",
            "bone 'arm' collides with an existing node name",
        ),
    ];
    for (src, want) in cases {
        let mut s = Scene::new();
        let err = eval_script(&mut s, Dialect::Pipe, src).expect_err(src);
        assert!(!err.contains('\n'), "expected single-line error for {src}: {err}");
        assert!(err.contains(want), "expected '{want}' in '{err}'");
    }
}

#[test]
fn rollback_restores_rig() {
    let mut s = Scene::new();
    let src = "arm = cyl(0.2, 2.0, z0=0)\n\
               bone(name=\"a\", at=(0,0,0), to=(0,0,1))\n\
               checkpoint(\"r0\")\n\
               bone(name=\"b\", at=(0,0,1), parent=\"a\", to=(0,0,2))\n\
               skin(part=\"arm\")\n\
               rollback(\"r0\")\n";
    eval_script(&mut s, Dialect::Pipe, src).unwrap();
    assert_eq!(s.rig.bones.len(), 1);
    assert_eq!(s.rig.bones[0].name, "a");
    assert!(s.rig.skins.is_empty());
}

#[test]
fn empty_rig_export_is_byte_identical() {
    let mut s = Scene::new();
    eval_script(&mut s, Dialect::Pipe, "cube = box(1,1,1)").unwrap();
    let glb = s.export_scene_glb_bytes(true).unwrap();
    let out = add_glb_rig(&glb, &SceneRig::default(), true, 1.0).unwrap();
    assert_eq!(out, glb);
}

#[test]
fn skinned_arm_follows_bone_rotation() {
    let mut s = Scene::new();
    let src = "arm = cyl(0.2, 2.0, z0=0)\n\
               bone(name=\"a\", at=(0,0,0), to=(0,0,1))\n\
               bone(name=\"b\", at=(0,0,1), parent=\"a\", to=(0,0,2))\n\
               skin(part=\"arm\")\n\
               key(node=\"b\", t=0, rot=(0,0,0))\n\
               key(node=\"b\", t=1, rot=(90,0,0))\n";
    eval_script(&mut s, Dialect::Pipe, src).unwrap();

    let arm_node = s
        .placed_nodes()
        .find(|n| n.name == "arm")
        .expect("arm node");
    let rest: Vec<[f64; 3]> = arm_node.mesh.verts.iter().map(|v| [v.x, v.y, v.z]).collect();

    let at_0 = sculta_core::rig::skin_part_positions(&s.rig, &s.anim, "arm", &rest, &[], 0.0)
        .unwrap()
        .expect("skinned arm at t=0");
    assert_eq!(at_0.len(), rest.len());
    for (r, p) in rest.iter().zip(at_0.iter()) {
        for k in 0..3 {
            assert!(
                (r[k] - p[k]).abs() < 1e-5,
                "t=0 vertex mismatch: rest={r:?}, got={p:?}"
            );
        }
    }

    let at_1 = sculta_core::rig::skin_part_positions(&s.rig, &s.anim, "arm", &rest, &[], 1.0)
        .unwrap()
        .expect("skinned arm at t=1");
    let (top_idx, _) = rest
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a[2].total_cmp(&b[2]))
        .expect("top vertex");
    let top_p = at_1[top_idx];
    assert!(
        top_p[1].abs() > 0.6 && top_p[2] < 1.5,
        "expected top cap to bend at t=1, got {top_p:?} (rest {:?})",
        rest[top_idx]
    );

    for (r, p) in rest.iter().zip(at_1.iter()) {
        if r[2] < 0.3 {
            let dx = p[0] - r[0];
            let dy = p[1] - r[1];
            let dz = p[2] - r[2];
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            assert!(
                dist < 0.15,
                "base vertex z={} moved too far: dist={dist}",
                r[2]
            );
        }
    }

    assert_eq!(
        sculta_core::rig::skin_part_positions(&s.rig, &s.anim, "nope", &rest, &[], 1.0).unwrap(),
        None
    );
}

fn rotate_vec_by_quat(q: [f64; 4], v: [f64; 3]) -> [f64; 3] {
    let [qx, qy, qz, qw] = q;
    let tx = 2.0 * (qy * v[2] - qz * v[1]);
    let ty = 2.0 * (qz * v[0] - qx * v[2]);
    let tz = 2.0 * (qx * v[1] - qy * v[0]);
    [
        v[0] + qw * tx + (qy * tz - qz * ty),
        v[1] + qw * ty + (qz * tx - qx * tz),
        v[2] + qw * tz + (qx * ty - qy * tx),
    ]
}

#[test]
fn ik_pole_controls_knee_direction() {
    let knee_y_for_pole = |pole_y: f64| -> f64 {
        let mut s = Scene::new();
        let src = format!(
            "bone(name=\"thigh\", at=(0,0,1), to=(0,0,0.5))\n\
             bone(name=\"shin\", at=(0,0,0.5), parent=\"thigh\", to=(0,0,0))\n\
             ik(chain=[\"thigh\",\"shin\"], target=(0,0,0.3), t=0, pole=(0,{pole_y},0.5))\n"
        );
        eval_script(&mut s, Dialect::Pipe, &src).unwrap();
        let rot = s.anim.keyed_pose_at("thigh", 0.0).rot;
        let d = rotate_vec_by_quat(rot, [0.0, 0.0, -0.5]);
        d[1]
    };

    let y_pos = knee_y_for_pole(1.0);
    let y_neg = knee_y_for_pole(-1.0);
    assert!(y_pos > 0.05, "expected knee y > 0.05 for +y pole, got {y_pos}");
    assert!(y_neg < -0.05, "expected knee y < -0.05 for -y pole, got {y_neg}");
}

#[test]
fn bone_pose_ignores_part_constraints() {
    let mut s = Scene::new();
    let src = "arm = box(1,1,1)\nbone(name=\"arm\", at=(0,0,0), to=(0,0,1))";
    let err = eval_script(&mut s, Dialect::Pipe, src).expect_err("expected collision error");
    assert!(err.contains("collides"), "expected 'collides' in '{err}'");
}

#[test]
fn dqs_preserves_volume_at_twisted_joint() {
    let run = |mode: &str| -> (f64, f64) {
        let mut s = Scene::new();
        let src = format!(
            "arm = cyl(0.2, 2.0, segs=16, z0=0) | subsurf(1)\n\
             bone(name=\"a\", at=(0,0,0), to=(0,0,1))\n\
             bone(name=\"b\", at=(0,0,1), parent=\"a\", to=(0,0,2))\n\
             skin(part=\"arm\", skinning=\"{mode}\")\n\
             key(node=\"b\", t=0, rot=(0,0,0))\n\
             key(node=\"b\", t=1, rot=(0,0,90))\n"
        );
        eval_script(&mut s, Dialect::Pipe, &src).unwrap();
        let arm_node = s
            .placed_nodes()
            .find(|n| n.name == "arm")
            .expect("arm node");
        let rest: Vec<[f64; 3]> = arm_node.mesh.verts.iter().map(|v| [v.x, v.y, v.z]).collect();
        let mut tris: Vec<[u32; 3]> = Vec::new();
        for fi in 0..arm_node.mesh.faces.len() {
            for tri in arm_node.mesh.triangulate_face(fi) {
                tris.push([tri[0] as u32, tri[1] as u32, tri[2] as u32]);
            }
        }
        let deformed =
            sculta_core::rig::skin_part_positions(&s.rig, &s.anim, "arm", &rest, &tris, 1.0)
                .unwrap()
                .expect("skinned arm at t=1");
        let mut sum_rest = 0.0;
        let mut sum_def = 0.0;
        let mut count = 0usize;
        for (r, p) in rest.iter().zip(deformed.iter()) {
            if r[2] > 0.9 && r[2] < 1.1 {
                sum_rest += (r[0] * r[0] + r[1] * r[1]).sqrt();
                sum_def += (p[0] * p[0] + p[1] * p[1]).sqrt();
                count += 1;
            }
        }
        assert!(count > 0, "expected vertices with 0.9 < z < 1.1");
        (sum_rest / count as f64, sum_def / count as f64)
    };

    let (rest_r, lbs_r) = run("lbs");
    let (_, dqs_r) = run("dqs");
    assert!(
        dqs_r > lbs_r,
        "expected DQS radius ({dqs_r}) > LBS radius ({lbs_r})"
    );
    assert!(
        dqs_r > 0.9 * rest_r,
        "expected DQS radius ({dqs_r}) > 0.9 * rest radius ({rest_r})"
    );
}

#[test]
fn geodesic_skin_runs_and_deforms() {
    let mut s = Scene::new();
    let src = "arm = cyl(0.2, 2.0, segs=16, z0=0) | subsurf(1)\n\
               bone(name=\"a\", at=(0,0,0), to=(0,0,1))\n\
               bone(name=\"b\", at=(0,0,1), parent=\"a\", to=(0,0,2))\n\
               skin(part=\"arm\", method=\"geodesic\", smooth=2, res=32)\n\
               key(node=\"b\", t=0, rot=(0,0,0))\n\
               key(node=\"b\", t=1, rot=(75,0,0))\n";
    eval_script(&mut s, Dialect::Pipe, src).unwrap();

    let arm_node = s
        .placed_nodes()
        .find(|n| n.name == "arm")
        .expect("arm node");
    let rest: Vec<[f64; 3]> = arm_node.mesh.verts.iter().map(|v| [v.x, v.y, v.z]).collect();
    let mut tris: Vec<[u32; 3]> = Vec::new();
    for fi in 0..arm_node.mesh.faces.len() {
        for tri in arm_node.mesh.triangulate_face(fi) {
            tris.push([tri[0] as u32, tri[1] as u32, tri[2] as u32]);
        }
    }
    let at_1 =
        sculta_core::rig::skin_part_positions(&s.rig, &s.anim, "arm", &rest, &tris, 1.0)
            .unwrap()
            .expect("geodesic skinned arm at t=1");
    for p in &at_1 {
        assert!(
            p[0].is_finite() && p[1].is_finite() && p[2].is_finite(),
            "non-finite output vertex: {p:?}"
        );
    }
    let (top_idx, _) = rest
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a[2].total_cmp(&b[2]))
        .expect("top vertex");
    let r = rest[top_idx];
    let p = at_1[top_idx];
    let dist = ((p[0] - r[0]).powi(2) + (p[1] - r[1]).powi(2) + (p[2] - r[2]).powi(2)).sqrt();
    assert!(
        dist > 0.5,
        "expected tip vertex to move > 0.5, moved {dist} (rest={r:?}, deformed={p:?})"
    );
}

#[test]
fn skin_rejects_bad_kwargs() {
    let cases = [
        ("skin(part=\"arm\", skinning=\"foo\")", "skinning"),
        ("skin(part=\"arm\", method=\"bar\")", "method"),
        ("skin(part=\"arm\", max_influences=5)", "max_influences"),
        ("skin(part=\"arm\", res=8)", "res"),
    ];
    for (skin_call, want) in cases {
        let mut s = Scene::new();
        let src = format!(
            "arm = cyl(0.2, 2.0, z0=0)\n\
             bone(name=\"a\", at=(0,0,0), to=(0,0,1))\n\
             {skin_call}\n"
        );
        let err = eval_script(&mut s, Dialect::Pipe, &src).expect_err(skin_call);
        assert!(
            !err.contains('\n'),
            "expected single-line error for {skin_call}: {err}"
        );
        assert!(err.contains(want), "expected '{want}' in '{err}'");
    }
}

#[test]
fn skin_rejects_transformed_part() {
    let mut s = Scene::new();
    let src = "_r = box(1, 1, 1)\n\
               inst(_r, at=[(2, 0, 0)], name=\"rock\")\n\
               bone(name=\"b\", at=(0,0,0), to=(0,0,1))\n\
               skin(part=\"rock\")\n";
    let err = eval_script(&mut s, Dialect::Pipe, src).expect_err("transformed part should be rejected");
    assert!(
        err.contains("node transform"),
        "expected 'node transform' in '{err}'"
    );
}

#[test]
fn gltf_rig_roundtrip() {
    let mut s = Scene::new();
    let src = "arm = cyl(0.25, 2.0, segs=16, z0=0) | subsurf(2)\n\
               bone(name=\"a\", at=(0,0,0), to=(0,0,1))\n\
               bone(name=\"b\", at=(0,0,1), parent=\"a\", to=(0,0,2))\n\
               skin(part=\"arm\")\n";
    eval_script(&mut s, Dialect::Pipe, src).unwrap();
    let bytes = s.export_scene_glb_bytes(true).unwrap();

    // (a) read_glb_rigged
    let (parts, skin) = sculta_core::import::read_glb_rigged(&bytes, None).unwrap();
    assert_eq!(skin.bones.len(), 2);
    let idx_a = skin.bones.iter().position(|b| b.name == "a").expect("bone a");
    let idx_b = skin.bones.iter().position(|b| b.name == "b").expect("bone b");
    assert_eq!(skin.bones[idx_b].parent, Some(idx_a));
    for (got, want) in [
        (skin.bones[idx_a].head, [0.0, 0.0, 0.0]),
        (skin.bones[idx_b].head, [0.0, 0.0, 1.0]),
    ] {
        for k in 0..3 {
            assert!(
                (got[k] - want[k]).abs() < 1e-4,
                "bone head mismatch: got={got:?}, want={want:?}"
            );
        }
    }
    let arm_part = parts.iter().find(|(n, _, _)| n == "arm").expect("arm part");
    let (_, arm_weights) = skin
        .part_weights
        .iter()
        .find(|(n, _)| n == "arm")
        .expect("arm part_weights");
    assert_eq!(arm_weights.len(), arm_part.2.verts.len());
    for (_, w) in arm_weights {
        let sum: f32 = w.iter().sum();
        assert!(
            (sum - 1.0).abs() < 1e-4,
            "weight sum {sum} not ~1.0: {w:?}"
        );
    }

    // (b) load_scene(rig=true) + key() + skin_part_positions()
    let tmp_path = std::env::temp_dir().join(format!(
        "sculta_gltf_rig_roundtrip_{}.glb",
        std::process::id()
    ));
    std::fs::write(&tmp_path, &bytes).unwrap();
    let mut s2 = Scene::new();
    s2.allow_fs_import = true;
    let path_str = tmp_path.to_string_lossy().replace('\\', "/");
    let script = format!(
        "load_scene(path=\"{path_str}\", rig=true)\n\
         key(node=\"b\", t=1, rot=(75,0,0))\n"
    );
    let eval_res = eval_script(&mut s2, Dialect::Pipe, &script);
    let _ = std::fs::remove_file(&tmp_path);
    eval_res.unwrap();

    let arm_node = s2
        .placed_nodes()
        .find(|n| n.name == "arm")
        .expect("imported arm node");
    let rest: Vec<[f64; 3]> = arm_node.mesh.verts.iter().map(|v| [v.x, v.y, v.z]).collect();
    let deformed =
        sculta_core::rig::skin_part_positions(&s2.rig, &s2.anim, "arm", &rest, &[], 1.0)
            .unwrap()
            .expect("deformed arm at t=1");
    let (max_i, _) = rest
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a[2].total_cmp(&b[2]))
        .unwrap();
    let (min_i, _) = rest
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a[2].total_cmp(&b[2]))
        .unwrap();
    let dist = |a: [f64; 3], b: [f64; 3]| -> f64 {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    };
    let max_move = dist(rest[max_i], deformed[max_i]);
    let min_move = dist(rest[min_i], deformed[min_i]);
    assert!(max_move > 0.5, "expected max-z vertex to move > 0.5, moved {max_move}");
    assert!(min_move < 1e-3, "expected min-z vertex to move < 1e-3, moved {min_move}");
}

#[test]
fn gltf_rig_child_before_parent_joint_order() {
    let mut s = Scene::new();
    let src = "arm = cyl(0.25, 2.0, segs=16, z0=0) | subsurf(2)\n\
               bone(name=\"a\", at=(0,0,0), to=(0,0,1))\n\
               bone(name=\"b\", at=(0,0,1), parent=\"a\", to=(0,0,2))\n\
               skin(part=\"arm\")\n";
    eval_script(&mut s, Dialect::Pipe, src).unwrap();
    let bytes = s.export_scene_glb_bytes(true).unwrap();

    // Parse GLB header & chunks, then reorder skins[0].joints to [child, parent]
    // and swap JOINTS_0 indices 0 <-> 1 (and inverseBindMatrices 0 <-> 1).
    let json_len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    assert_eq!(&bytes[16..20], b"JSON");
    let json_end = 20 + json_len;
    let mut gltf: serde_json::Value = serde_json::from_slice(&bytes[20..json_end]).unwrap();
    let bin_len = u32::from_le_bytes(bytes[json_end..json_end + 4].try_into().unwrap()) as usize;
    assert_eq!(&bytes[json_end + 4..json_end + 8], b"BIN\0");
    let mut bin = bytes[json_end + 8..json_end + 8 + bin_len].to_vec();

    let nodes = gltf["nodes"].as_array().unwrap();
    let joints = gltf["skins"][0]["joints"].as_array().unwrap();
    assert_eq!(joints.len(), 2);
    let j0 = joints[0].as_u64().unwrap() as usize;
    let j1 = joints[1].as_u64().unwrap() as usize;
    if nodes[j0]["name"].as_str() == Some("a") {
        let j_arr = gltf["skins"][0]["joints"].as_array_mut().unwrap();
        j_arr.swap(0, 1);

        // Swap JOINTS_0 indices 0 <-> 1 in BIN chunk
        let acc_idx = gltf["meshes"][0]["primitives"][0]["attributes"]["JOINTS_0"]
            .as_u64()
            .unwrap() as usize;
        let acc = &gltf["accessors"][acc_idx];
        let count = acc["count"].as_u64().unwrap() as usize;
        let comp_type = acc["componentType"].as_u64().unwrap();
        let bv_idx = acc["bufferView"].as_u64().unwrap() as usize;
        let bv = &gltf["bufferViews"][bv_idx];
        let base_off = bv["byteOffset"].as_u64().unwrap_or(0) as usize
            + acc["byteOffset"].as_u64().unwrap_or(0) as usize;
        let stride = bv["byteStride"].as_u64().map(|v| v as usize);
        match comp_type {
            5123 => {
                let step = stride.unwrap_or(8);
                for v in 0..count {
                    for k in 0..4 {
                        let off = base_off + v * step + k * 2;
                        let val = u16::from_le_bytes([bin[off], bin[off + 1]]);
                        let swapped = match val {
                            0 => 1,
                            1 => 0,
                            other => other,
                        };
                        bin[off..off + 2].copy_from_slice(&swapped.to_le_bytes());
                    }
                }
            }
            5121 => {
                let step = stride.unwrap_or(4);
                for v in 0..count {
                    for k in 0..4 {
                        let off = base_off + v * step + k;
                        bin[off] = match bin[off] {
                            0 => 1,
                            1 => 0,
                            other => other,
                        };
                    }
                }
            }
            other => panic!("unexpected JOINTS_0 componentType {other}"),
        }

        if let Some(ibm_idx) = gltf["skins"][0]["inverseBindMatrices"].as_u64() {
            let acc = &gltf["accessors"][ibm_idx as usize];
            let bv = &gltf["bufferViews"][acc["bufferView"].as_u64().unwrap() as usize];
            let off = bv["byteOffset"].as_u64().unwrap_or(0) as usize
                + acc["byteOffset"].as_u64().unwrap_or(0) as usize;
            let (first, second) = bin[off..off + 128].split_at_mut(64);
            first.swap_with_slice(second);
        }
    } else {
        assert_eq!(nodes[j1]["name"].as_str(), Some("a"));
    }

    let mut json_bytes = serde_json::to_vec(&gltf).unwrap();
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut patched = Vec::with_capacity(total_len);
    patched.extend_from_slice(b"glTF");
    patched.extend_from_slice(&2u32.to_le_bytes());
    patched.extend_from_slice(&(total_len as u32).to_le_bytes());
    patched.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    patched.extend_from_slice(b"JSON");
    patched.extend_from_slice(&json_bytes);
    patched.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    patched.extend_from_slice(b"BIN\0");
    patched.extend_from_slice(&bin);

    let tmp_path = std::env::temp_dir().join(format!(
        "sculta_gltf_rig_child_first_{}.glb",
        std::process::id()
    ));
    std::fs::write(&tmp_path, &patched).unwrap();
    let mut s2 = Scene::new();
    s2.allow_fs_import = true;
    let path_str = tmp_path.to_string_lossy().replace('\\', "/");
    let script = format!(
        "load_scene(path=\"{path_str}\", rig=true)\n\
         key(node=\"a\", t=1, rot=(75,0,0))\n"
    );
    let eval_res = eval_script(&mut s2, Dialect::Pipe, &script);
    let _ = std::fs::remove_file(&tmp_path);
    eval_res.unwrap();

    let arm_node = s2
        .placed_nodes()
        .find(|n| n.name == "arm")
        .expect("imported arm node");
    let rest: Vec<[f64; 3]> = arm_node.mesh.verts.iter().map(|v| [v.x, v.y, v.z]).collect();
    let deformed =
        sculta_core::rig::skin_part_positions(&s2.rig, &s2.anim, "arm", &rest, &[], 1.0)
            .unwrap()
            .expect("deformed arm at t=1");
    let (max_i, _) = rest
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a[2].total_cmp(&b[2]))
        .unwrap();
    let (min_i, _) = rest
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| a[2].total_cmp(&b[2]))
        .unwrap();
    let dist = |a: [f64; 3], b: [f64; 3]| -> f64 {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    };
    let max_move = dist(rest[max_i], deformed[max_i]);
    let min_move = dist(rest[min_i], deformed[min_i]);
    assert!(max_move > 0.5, "expected max-z vertex to move > 0.5, moved {max_move}");
    assert!(min_move < 0.1, "expected min-z vertex to move < 0.1, moved {min_move}");
}

#[test]
fn autorig_humanoid_creates_rig_and_skins() {
    let mut s = Scene::new();
    let src = "\
_torso = cyl(0.22, 0.7, segs=12, z0=0.8)
_head = sphere(0.14, segs=12) | move(0, 0, 1.65)
_leg_l = cyl(0.08, 0.8, segs=8, z0=0.0) | move(0.12, 0, 0)
_leg_r = cyl(0.08, 0.8, segs=8, z0=0.0) | move(-0.12, 0, 0)
_arm_l = box(0.45, 0.1, 0.1, at=(0.45, 0, 1.35))
_arm_r = box(0.45, 0.1, 0.1, at=(-0.45, 0, 1.35))
hero = _torso | add(_head) | add(_leg_l) | add(_leg_r) | add(_arm_l) | add(_arm_r)
autorig(part=\"hero\", template=\"humanoid\", method=\"distance\", smooth=0, res=32)
";
    eval_script(&mut s, Dialect::Pipe, src).expect("autorig should succeed");
    assert!(
        s.rig.bones.len() >= 17,
        "expected >= 17 humanoid bones, got {}",
        s.rig.bones.len()
    );
    assert!(
        s.rig.skins.iter().any(|sk| sk.part == "hero"),
        "expected hero skin binding"
    );

    let hero_node = s
        .placed_nodes()
        .find(|n| n.name == "hero")
        .expect("hero node");
    let rest: Vec<[f64; 3]> = hero_node.mesh.verts.iter().map(|v| [v.x, v.y, v.z]).collect();
    let mut tris: Vec<[u32; 3]> = Vec::new();
    for fi in 0..hero_node.mesh.faces.len() {
        for tri in hero_node.mesh.triangulate_face(fi) {
            tris.push([tri[0] as u32, tri[1] as u32, tri[2] as u32]);
        }
    }
    let posed = sculta_core::rig::skin_part_positions(&s.rig, &s.anim, "hero", &rest, &tris, 0.0)
        .expect("skin_part_positions should not error")
        .expect("hero should be skinned");
    assert_eq!(posed.len(), rest.len());
}

#[test]
fn gltf_rig_with_anim_clip_populates_tracks() {
    let mut bin = Vec::new();
    // 0: POSITION (3 verts)
    let pos_off = bin.len();
    for p in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 2.0, 0.0]] {
        for c in p {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let pos_len = bin.len() - pos_off;

    // 1: JOINTS_0 (3 x [u8; 4]) - all bound to joint 1 (arm)
    let j_off = bin.len();
    for _ in 0..3 {
        bin.extend_from_slice(&[1u8, 0, 0, 0]);
    }
    let j_len = bin.len() - j_off;

    // 2: WEIGHTS_0 (3 x [f32; 4])
    let w_off = bin.len();
    for _ in 0..3 {
        for w in [1.0f32, 0.0, 0.0, 0.0] {
            bin.extend_from_slice(&w.to_le_bytes());
        }
    }
    let w_len = bin.len() - w_off;

    // 3: rotation times [0.0, 1.0]
    let rt_off = bin.len();
    for t in [0.0f32, 1.0] {
        bin.extend_from_slice(&t.to_le_bytes());
    }
    let rt_len = bin.len() - rt_off;

    // 4: rotation values (identity -> 90 deg around X)
    let rv_off = bin.len();
    let s45 = std::f32::consts::FRAC_1_SQRT_2;
    for q in [[0.0f32, 0.0, 0.0, 1.0], [s45, 0.0, 0.0, s45]] {
        for c in q {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let rv_len = bin.len() - rv_off;
    while bin.len() % 4 != 0 {
        bin.push(0);
    }

    let json = format!(
        r#"{{
            "asset": {{"version": "2.0"}},
            "scene": 0,
            "scenes": [{{"nodes": [0, 1]}}],
            "nodes": [
                {{"name": "mesh_node", "mesh": 0, "skin": 0}},
                {{"name": "root", "children": [2]}},
                {{"name": "arm", "translation": [0.0, 1.0, 0.0]}}
            ],
            "meshes": [{{
                "name": "body",
                "primitives": [{{"attributes": {{"POSITION": 0, "JOINTS_0": 1, "WEIGHTS_0": 2}}}}]
            }}],
            "skins": [{{"joints": [1, 2]}}],
            "animations": [{{
                "name": "Wave",
                "samplers": [
                    {{"input": 3, "output": 4, "interpolation": "LINEAR"}}
                ],
                "channels": [
                    {{"sampler": 0, "target": {{"node": 2, "path": "rotation"}}}}
                ]
            }}],
            "buffers": [{{"byteLength": {}}}],
            "bufferViews": [
                {{"buffer": 0, "byteOffset": {pos_off}, "byteLength": {pos_len}}},
                {{"buffer": 0, "byteOffset": {j_off}, "byteLength": {j_len}}},
                {{"buffer": 0, "byteOffset": {w_off}, "byteLength": {w_len}}},
                {{"buffer": 0, "byteOffset": {rt_off}, "byteLength": {rt_len}}},
                {{"buffer": 0, "byteOffset": {rv_off}, "byteLength": {rv_len}}}
            ],
            "accessors": [
                {{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"}},
                {{"bufferView": 1, "componentType": 5121, "count": 3, "type": "VEC4"}},
                {{"bufferView": 2, "componentType": 5126, "count": 3, "type": "VEC4"}},
                {{"bufferView": 3, "componentType": 5126, "count": 2, "type": "SCALAR"}},
                {{"bufferView": 4, "componentType": 5126, "count": 2, "type": "VEC4"}}
            ]
        }}"#,
        bin.len()
    );
    let mut json_bytes = json.into_bytes();
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }
    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());
    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"JSON");
    glb.extend_from_slice(&json_bytes);
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"BIN\0");
    glb.extend_from_slice(&bin);

    let mut s = Scene::new();
    s.insert_asset("wave_rig.glb", glb);
    eval_script(
        &mut s,
        Dialect::Pipe,
        "load_scene(path=\"wave_rig.glb\", yup=true, rig=true, anim=\"Wave\")\n",
    )
    .expect("load_scene with rig=true and anim=\"Wave\" should succeed");
    assert!(
        !s.anim.quat_tracks.is_empty(),
        "expected quat_tracks to be populated from Wave clip"
    );

    let body_node = s
        .placed_nodes()
        .find(|n| n.name == "mesh_node")
        .expect("mesh_node");
    let rest: Vec<[f64; 3]> = body_node.mesh.verts.iter().map(|v| [v.x, v.y, v.z]).collect();
    let deformed = sculta_core::rig::skin_part_positions(&s.rig, &s.anim, "mesh_node", &rest, &[], 0.5)
        .expect("skin_part_positions should not error")
        .expect("mesh_node should be skinned");
    let max_disp = rest
        .iter()
        .zip(deformed.iter())
        .map(|(a, b)| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt())
        .fold(0.0_f64, f64::max);
    assert!(
        max_disp > 0.1,
        "expected bone rotation at t=0.5 to deform body, max_disp={max_disp}"
    );
}

#[test]
fn mocap_bvh_populates_rig_tracks() {
    let bvh = "\
HIERARCHY
ROOT mixamorig:Hips
{
    OFFSET 0.0 100.0 0.0
    CHANNELS 6 Xposition Yposition Zposition Zrotation Xrotation Yrotation
    JOINT mixamorig:Spine
    {
        OFFSET 0.0 15.0 0.0
        CHANNELS 3 Zrotation Xrotation Yrotation
        End Site
        {
            OFFSET 0.0 15.0 0.0
        }
    }
}
MOTION
Frames: 2
Frame Time: 0.0333333
0.0 100.0 0.0 0.0 0.0 0.0 0.0 0.0 0.0
1.0 100.0 0.0 0.0 10.0 0.0 0.0 20.0 0.0
";
    let mut s = Scene::new();
    s.allow_fs_import = false;
    s.insert_asset("walk.bvh", bvh.as_bytes().to_vec());
    let src = "\
body = box(0.6, 0.3, 1.8, z0=0)
autorig(part=\"body\", template=\"humanoid\")
mocap(path=\"walk.bvh\", map=\"mixamo\")
";
    let obs = eval_script(&mut s, Dialect::Pipe, src).expect("autorig + mocap should succeed");
    assert!(obs.ok, "observation should be ok: {}", obs.text);
    assert!(
        !s.anim.quat_tracks.is_empty(),
        "expected scene.anim.quat_tracks to be populated by mocap()"
    );
    assert!(
        s.anim.quat_tracks.iter().any(|tr| tr.node == "pelvis" && tr.keys.len() == 2),
        "expected pelvis quat track with 2 keys, got: {:?}",
        s.anim.quat_tracks
    );
}

// R7B candidate: independent GLB fixture, authored nonidentity rigid rest axes,
// exact artist weights intentionally disagree with distance-generated weights.
fn imported_rotated_fixture() -> Scene {
    let mut s=Scene::new();
    s.insert_asset("rotated.glb",include_bytes!("../../../../../examples/imported-rig-weights/rotated-rigid-rig.glb").to_vec());
    eval_script(&mut s,Dialect::Pipe,r#"load_scene(path="rotated.glb",yup=true,rig=true,anim="RotatedReach")"#).unwrap();
    s
}

fn assert_rotated_weighted_path(s:&Scene) {
    let expected:serde_json::Value=serde_json::from_str(include_str!("../../../../../examples/imported-rig-weights/rotated-expected.json")).unwrap();
    let rows=expected.as_array().unwrap();
    let mesh=s.get_part("coat").unwrap();
    let rest:Vec<_>=mesh.verts.iter().map(|p|p.to_array()).collect();
    assert_eq!(rest.len(),8);
    let vec3=|v:&serde_json::Value|-> [f64;3] {std::array::from_fn(|i|v[i].as_f64().unwrap())};
    let dist=|a:[f64;3],b:[f64;3]|(0..3).map(|i|(a[i]-b[i]).powi(2)).sum::<f64>().sqrt();
    let mapping:Vec<_>=rest.iter().map(|p|{
        rows.iter().find(|r|dist(*p,vec3(&r["rest"]))<1e-6).expect("source rest point preserved")
    }).collect();
    let ws=&s.rig.imported_weights["coat"];
    assert_eq!(ws.len(),rest.len());
    let root=s.rig.bone_index("root").unwrap();
    let shoulder=s.rig.bone_index("shoulder").unwrap();
    for (v,row) in ws.iter().zip(&mapping) {
        for (k,j) in [root,shoulder].into_iter().enumerate() {
            let got:f32=v.joints.iter().zip(v.weights.iter()).filter(|(i,_)|**i as usize==j).map(|(_,w)|*w).sum();
            let want=row["weights"][k].as_f64().unwrap();
            assert!((f64::from(got)-want).abs()<1e-6,"artist weight changed");
        }
    }
    let mut max_error=0f64;
    for f in 0..=48 {
        let t=f64::from(f as f32/24.);
        let posed=sculta_core::rig::skin_part_positions(&s.rig,&s.anim,"coat",&rest,&[],t).unwrap().unwrap();
        for (p,reference) in posed.iter().zip(&mapping) {
            max_error=max_error.max(dist(*p,vec3(&reference["frames"][f])));
        }
    }
    println!("rotated rigid bind: 49 native frames, 392 vertex samples, max analytic error {max_error:.9}m");
    assert!(max_error<2e-5,"bind-relative deformation mismatch");
}

#[test]
fn imported_artist_weights_survive_rotated_rigid_glb_roundtrip() {
    let src=imported_rotated_fixture();
    assert!(src.rig.imported_rest_rot.values().any(|q|q[3].abs()<0.999));
    assert_rotated_weighted_path(&src);
    let bytes=src.export_scene_glb_bytes(true).unwrap();
    let mut dst=Scene::new();
    dst.insert_asset("roundtrip.glb",bytes);
    eval_script(&mut dst,Dialect::Pipe,r#"load_scene(path="roundtrip.glb",yup=true,rig=true,anim="sculta")"#).unwrap();
    assert_rotated_weighted_path(&dst);
}

#[test]
fn imported_weight_export_rejects_ambiguous_and_invalid_rows() {
    let mut s=imported_rotated_fixture();
    let old=s.rig.imported_weights["coat"].clone();
    // A changed count cannot be paired to source vertex identities.
    s.rig.imported_weights.get_mut("coat").unwrap().pop();
    assert!(s.export_scene_glb_bytes(true).unwrap_err().to_string().contains("vertex count changed"));
    s.rig.imported_weights.insert("coat".into(),old.clone());
    s.rig.imported_weights.get_mut("coat").unwrap()[0].weights[0]=f32::NAN;
    assert!(s.export_scene_glb_bytes(true).unwrap_err().to_string().contains("invalid normalized"));
    s.rig.imported_weights.insert("coat".into(),old.clone());
    s.rig.imported_weights.get_mut("coat").unwrap()[0].joints[0]=65535;
    assert!(s.export_scene_glb_bytes(true).unwrap_err().to_string().contains("invalid normalized"));
    s.rig.imported_weights.insert("coat".into(),old);
    s.rig.skins[0].smooth=1;
    assert!(s.export_scene_glb_bytes(true).is_ok());
    s.rig.skins[0].smooth=0;
    s.rig.skins[0].skinning=sculta_core::rig::SkinMode::Dqs;
    assert!(s.export_scene_glb_bytes(true).unwrap_err().to_string().contains("DQS"));
}

#[test]
fn imported_weight_export_rejects_nonidentity_pivot() {
    let mut s=imported_rotated_fixture();
    eval_script(&mut s,Dialect::Pipe,r#"pivot("center")"#).unwrap();
    assert!(s.export_scene_glb_bytes(true).unwrap_err().to_string().contains("identity mesh/group"));
}

#[test]
fn imported_weight_conflict_on_weld_is_not_silent() {
    let mut s=Scene::new();
    s.insert_asset("conflict.glb",include_bytes!("../../../../../examples/imported-rig-weights/conflicting-weld.glb").to_vec());
    let err=eval_script(&mut s,Dialect::Pipe,r#"load_scene(path="conflict.glb",yup=true,rig=true)"#).unwrap_err();
    assert!(err.contains("conflicting influences"),"{err}");
    assert!(s.rig.bones.is_empty(),"failed import must not leave partial skeleton");
}

#[test]
fn imported_textured_full_body_native_roundtrip_every_exposure() {
    // Exact accepted R6 native walking GLB rebased by the independent fixture script.
    let mut a=Scene::new();
    a.insert_asset("walk-rotated.glb",include_bytes!("../../../../../examples/imported-rig-weights/walk-rotated-r6.glb").to_vec());
    eval_script(&mut a,Dialect::Pipe,r#"load_scene(path="walk-rotated.glb",yup=true,rig=true,anim="sculta")"#).unwrap();
    let candidate=a.export_scene_glb_bytes(true).unwrap();
    let mut b=Scene::new();
    b.insert_asset("walk-roundtrip.glb",candidate);
    eval_script(&mut b,Dialect::Pipe,r#"load_scene(path="walk-roundtrip.glb",yup=true,rig=true,anim="sculta")"#).unwrap();
    assert_eq!(a.rig.skins.len(),22);
    assert_eq!(a.rig.skins.len(),b.rig.skins.len());
    let poskey=|v:[f64;3]|v.map(|p|(p*1e5).round() as i64);
    let distance=|p:[f64;3],q:[f64;3]|(0..3).map(|i|(p[i]-q[i]).powi(2)).sum::<f64>().sqrt();
    let mut samples=0usize;let mut max_error=0f64;let mut max_motion=0f64;
    for skin in &a.rig.skins {
        let n=&skin.part;
        let ra:Vec<_>=a.get_part(n).unwrap().verts.iter().map(|p|p.to_array()).collect();
        let rb:Vec<_>=b.get_part(n).unwrap().verts.iter().map(|p|p.to_array()).collect();
        assert_eq!(ra.len(),rb.len(),"{n}");
        let by_key:std::collections::HashMap<_,_>=rb.iter().enumerate().map(|(i,p)|(poskey(*p),i)).collect();
        assert_eq!(by_key.len(),rb.len(),"{n}: ambiguous vertex");
        let order:Vec<usize>=ra.iter().map(|p|*by_key.get(&poskey(*p)).expect("physical vertex preserved")).collect();
        let wa=&a.rig.imported_weights[n];let wb=&b.rig.imported_weights[n];
        let named=|s:&Scene,v:&sculta_core::rig::VertexSkin|{
            let mut out=std::collections::BTreeMap::new();
            for (&j,&w) in v.joints.iter().zip(v.weights.iter()) {
                if w>0. { *out.entry(s.rig.bones[j as usize].name.clone()).or_insert(0f32)+=w;}
            }
            out
        };
        for (i,&j) in order.iter().enumerate() {
            let aa=named(&a,&wa[i]);let bb=named(&b,&wb[j]);
            assert_eq!(aa.keys().collect::<Vec<_>>(),bb.keys().collect::<Vec<_>>(),"{n} artist joint assignment");
            for (k,w) in aa {assert!((w-bb[&k]).abs()<1e-5,"{n} artist weight");}
        }
        let initial=sculta_core::rig::skin_part_positions(&a.rig,&a.anim,n,&ra,&[],0.).unwrap().unwrap();
        for f in 0..=60 {
            let t=f64::from(f as f32/24.);
            let aa=sculta_core::rig::skin_part_positions(&a.rig,&a.anim,n,&ra,&[],t).unwrap().unwrap();
            let bb=sculta_core::rig::skin_part_positions(&b.rig,&b.anim,n,&rb,&[],t).unwrap().unwrap();
            for (i,&j) in order.iter().enumerate() {
                max_error=max_error.max(distance(aa[i],bb[j]));
                max_motion=max_motion.max(distance(aa[i],initial[i]));
                samples+=1;
            }
        }
    }
    println!("full-body native LBS 61 frames {samples} vertex-time samples, max reimport error {max_error:.9}m, max motion {max_motion:.6}m");
    assert!(samples>500_000 && max_error<2e-4 && max_motion>0.5);
}

#[test]
fn imported_artist_rig_can_edit_head_without_reweighting_body() {
    let mut a=Scene::new();
    a.insert_asset("walk-rotated.glb",include_bytes!("../../../../../examples/imported-rig-weights/walk-rotated-r6.glb").to_vec());
    eval_script(&mut a,Dialect::Pipe,r#"load_scene(path="walk-rotated.glb",yup=true,rig=true,anim="sculta")"#).unwrap();
    let mut edited=a.clone();
    eval_script(&mut edited,Dialect::Pipe,r#"
key(node="head",t=0,rot=(0,0,0),ease="linear")
key(node="head",t=1.25,rot=(0,0,25),ease="linear")
key(node="head",t=2.5,rot=(0,0,0),ease="linear")
"#).unwrap();
    assert_eq!(a.rig.imported_weights,edited.rig.imported_weights);
    let mut reread=Scene::new();
    reread.insert_asset("edited.glb",edited.export_scene_glb_bytes(true).unwrap());
    eval_script(&mut reread,Dialect::Pipe,r#"load_scene(path="edited.glb",yup=true,rig=true,anim="sculta")"#).unwrap();
    let mut head_motion=false;
    for skin in &a.rig.skins {
        let n=&skin.part;
        let ra:Vec<_>=a.get_part(n).unwrap().verts.iter().map(|p|p.to_array()).collect();
        let rb:Vec<_>=reread.get_part(n).unwrap().verts.iter().map(|p|p.to_array()).collect();
        let k=|p:[f64;3]|p.map(|v|(v*1e5).round() as i64);
        let by_key:std::collections::HashMap<_,_>=rb.iter().enumerate().map(|(i,p)|(k(*p),i)).collect();
        let old=sculta_core::rig::skin_part_positions(&a.rig,&a.anim,n,&ra,&[],1.25).unwrap().unwrap();
        let now=sculta_core::rig::skin_part_positions(&edited.rig,&edited.anim,n,&ra,&[],1.25).unwrap().unwrap();
        let again=sculta_core::rig::skin_part_positions(&reread.rig,&reread.anim,n,&rb,&[],1.25).unwrap().unwrap();
        let dist=|p:[f64;3],q:[f64;3]|(0..3).map(|i|(p[i]-q[i]).powi(2)).sum::<f64>().sqrt();
        for (i,p) in ra.iter().enumerate() {
            assert!(dist(now[i],again[by_key[&k(*p)]])<2e-4,"edited GLB roundtrip, {n}");
            if n=="helmet" || n=="visor_face" {
                head_motion|=dist(old[i],now[i])>0.01;
            }else{
                assert_eq!(old[i],now[i],"unrelated body part changed {n}");
            }
        }
    }
    assert!(head_motion,"authored head turn must physically move head geometry");
}
