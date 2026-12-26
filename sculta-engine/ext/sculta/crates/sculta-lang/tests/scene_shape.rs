use sculta_core::shape::{add_glb_shapes, shape_deltas, SceneShapes, ShapeKind, ShapeSpec};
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
fn box_shape_offset_and_weights_export_valid_glb_morph_targets() {
    let mut s = Scene::new();
    let src = "cube = box(1, 1, 1)\n\
               shape(part=\"cube\", name=\"lift\", kind=\"offset\", amount=1.0, vec=(0, 0, 2))\n\
               weight(part=\"cube\", shape=\"lift\", t=0, value=0)\n\
               weight(part=\"cube\", shape=\"lift\", t=1, value=1)\n\
               weight(part=\"cube\", shape=\"lift\", t=2, value=0.5)\n";
    eval_script(&mut s, Dialect::Pipe, src).unwrap();

    let glb = s.export_scene_glb_bytes(true).unwrap();
    let (j, bin) = parse_glb(&glb);

    let nodes = j["nodes"].as_array().expect("nodes array");
    let cube_idx = nodes
        .iter()
        .position(|n| n["name"] == "cube" && n.get("mesh").is_some())
        .expect("cube mesh node");
    let mesh_idx = nodes[cube_idx]["mesh"].as_u64().expect("mesh idx") as usize;
    let mesh = &j["meshes"][mesh_idx];

    let target_names = mesh["extras"]["targetNames"]
        .as_array()
        .expect("mesh.extras.targetNames");
    assert_eq!(target_names, &vec![serde_json::json!("lift")]);
    assert_eq!(mesh["weights"], serde_json::json!([0.0]));

    let prims = mesh["primitives"].as_array().expect("primitives");
    assert!(!prims.is_empty());
    for prim in prims {
        let targets = prim["targets"].as_array().expect("primitive targets");
        assert_eq!(targets.len(), 1);
        let delta_acc = targets[0]["POSITION"].as_u64().expect("target POSITION") as usize;
        let pos_acc = prim["attributes"]["POSITION"]
            .as_u64()
            .expect("base POSITION") as usize;
        assert_eq!(
            j["accessors"][delta_acc]["count"],
            j["accessors"][pos_acc]["count"]
        );
        // Z-up (0, 0, 2) -> Y-up (0, 2, 0).
        let deltas = read_accessor_f32(&j, &bin, delta_acc);
        assert!(!deltas.is_empty());
        for d in deltas.chunks_exact(3) {
            assert!((d[0] - 0.0).abs() < 1e-5);
            assert!((d[1] - 2.0).abs() < 1e-5);
            assert!((d[2] - 0.0).abs() < 1e-5);
        }
    }

    let anims = j["animations"].as_array().expect("animations");
    assert_eq!(anims.len(), 1);
    assert_eq!(anims[0]["name"].as_str(), Some("sculta"));
    let channels = anims[0]["channels"].as_array().expect("channels");
    let w_ch = channels
        .iter()
        .find(|c| {
            c["target"]["node"].as_u64() == Some(cube_idx as u64)
                && c["target"]["path"].as_str() == Some("weights")
        })
        .expect("weights channel");
    let sampler_idx = w_ch["sampler"].as_u64().unwrap() as usize;
    let sampler = &anims[0]["samplers"][sampler_idx];
    assert_eq!(sampler["interpolation"].as_str(), Some("LINEAR"));

    let in_acc = sampler["input"].as_u64().unwrap() as usize;
    let out_acc = sampler["output"].as_u64().unwrap() as usize;
    let times = read_accessor_f32(&j, &bin, in_acc);
    let weights = read_accessor_f32(&j, &bin, out_acc);
    assert_eq!(times, vec![0.0, 1.0, 2.0]);
    assert_eq!(weights.len(), times.len());
    assert_eq!(weights, vec![0.0, 1.0, 0.5]);
}

#[test]
fn shape_deltas_twist_and_taper_geometry() {
    let verts = [
        [-1.0, -1.0, 0.0],
        [1.0, -1.0, 0.0],
        [1.0, 1.0, 0.0],
        [-1.0, 1.0, 0.0],
        [-1.0, -1.0, 2.0],
        [1.0, -1.0, 2.0],
        [1.0, 1.0, 2.0],
        [-1.0, 1.0, 2.0],
    ];

    let twist_spec = ShapeSpec {
        part: "p".into(),
        name: "twist".into(),
        kind: ShapeKind::Twist,
        amount: std::f64::consts::FRAC_PI_2,
    };
    let twist_d = shape_deltas(&verts, &twist_spec);
    for d in &twist_d[0..4] {
        assert_eq!(*d, [0.0, 0.0, 0.0], "twist bottom face must be zero");
    }
    for d in &twist_d[4..8] {
        assert!(
            d[0].abs() > 1e-3 || d[1].abs() > 1e-3,
            "twist top face must be nonzero: {d:?}"
        );
    }

    let taper_spec = ShapeSpec {
        part: "p".into(),
        name: "taper".into(),
        kind: ShapeKind::Taper,
        amount: 0.5,
    };
    let taper_d = shape_deltas(&verts, &taper_spec);
    for d in &taper_d[0..4] {
        assert_eq!(*d, [0.0, 0.0, 0.0], "taper bottom face must be zero");
    }
    for (p, d) in verts[4..8].iter().zip(&taper_d[4..8]) {
        let old_r = p[0].hypot(p[1]);
        let new_r = (p[0] + f64::from(d[0])).hypot(p[1] + f64::from(d[1]));
        assert!(
            new_r < old_r - 0.1,
            "taper top face must move inward: old={old_r}, new={new_r}"
        );
    }
}

#[test]
fn shape_and_weight_error_cases_are_single_line_and_roll_back() {
    let mut base = Scene::new();
    eval_script(
        &mut base,
        Dialect::Pipe,
        "cube = box(1, 1, 1)\n\
         shape(part=\"cube\", name=\"s0\", kind=\"offset\", vec=(1, 0, 0))\n\
         weight(part=\"cube\", shape=\"s0\", t=1, value=0.5)\n",
    )
    .unwrap();
    let expected_shapes = base.shapes.clone();

    let mut too_many_shapes = String::from("cube = box(1, 1, 1)\n");
    for i in 0..=sculta_core::shape::MAX_SHAPES_PER_PART {
        too_many_shapes.push_str(&format!(
            "shape(part=\"cube\", name=\"k{i}\", kind=\"offset\", vec=(1, 0, 0))\n"
        ));
    }

    let cases = [
        (
            "shape(part=\"ghost\", name=\"s1\", kind=\"twist\")",
            "unknown part 'ghost'",
        ),
        (
            "shape(part=\"cube\", name=\"s0\", kind=\"twist\")",
            "duplicate shape 's0'",
        ),
        (
            "shape(part=\"cube\", name=\"tw\", kind=\"twist\", vec=(1, 0, 0))",
            "vec is not allowed for kind 'twist'",
        ),
        (
            "weight(part=\"cube\", shape=\"s0\", t=0.5, value=1.0)",
            "non-decreasing t",
        ),
    ];

    for (stmt, want) in cases {
        let mut s = base.clone();
        let err = eval_script(&mut s, Dialect::Pipe, stmt).expect_err(stmt);
        assert!(
            !err.contains('\n'),
            "expected single-line error for {stmt}: {err}"
        );
        assert!(err.contains(want), "expected '{want}' in '{err}'");
        assert_eq!(s.shapes, expected_shapes, "scene must roll back on error");
    }

    // Exceeding MAX_SHAPES_PER_PART on a fresh scene fails with single-line error and rolls back.
    let mut s9 = Scene::new();
    let err9 = eval_script(&mut s9, Dialect::Pipe, &too_many_shapes).expect_err("too many shapes");
    assert!(!err9.contains('\n'), "expected single-line error: {err9}");
    assert!(
        err9.contains(&format!(
            "exceeds maximum of {} shapes",
            sculta_core::shape::MAX_SHAPES_PER_PART
        )),
        "unexpected error: {err9}"
    );
    assert!(s9.shapes.is_empty());
    assert!(s9.part_names().is_empty());
}

#[test]
fn no_shapes_export_is_byte_identical() {
    let mut s1 = Scene::new();
    eval_script(&mut s1, Dialect::Pipe, "cube = box(1, 1, 1)").unwrap();
    let glb1 = s1.export_scene_glb_bytes(true).unwrap();

    let mut s2 = Scene::new();
    eval_script(&mut s2, Dialect::Pipe, "cube = box(1, 1, 1)").unwrap();
    let glb2 = s2.export_scene_glb_bytes(true).unwrap();
    assert_eq!(glb1, glb2);

    let pass = add_glb_shapes(&glb1, &SceneShapes::default(), true, 1.0).unwrap();
    assert_eq!(pass, glb1);
}

#[test]
fn two_identical_skinned_boxes_export_as_two_distinct_meshes() {
    let mut s = Scene::new();
    let src = "a = box(1, 1, 1)\n\
               b = box(1, 1, 1) | move(3, 0, 0)\n\
               bone(name=\"root\", at=(0, 0, 0), to=(0, 0, 1))\n\
               skin(part=\"a\")\n\
               skin(part=\"b\")\n";
    eval_script(&mut s, Dialect::Pipe, src).unwrap();

    let glb = s.export_scene_glb_bytes(true).unwrap();
    let (j, _bin) = parse_glb(&glb);

    let nodes = j["nodes"].as_array().expect("nodes");
    let a_node = nodes
        .iter()
        .find(|n| n["name"] == "a" && n.get("mesh").is_some())
        .expect("node a");
    let b_node = nodes
        .iter()
        .find(|n| n["name"] == "b" && n.get("mesh").is_some())
        .expect("node b");
    let mesh_a = a_node["mesh"].as_u64().expect("mesh a");
    let mesh_b = b_node["mesh"].as_u64().expect("mesh b");
    assert_ne!(
        mesh_a, mesh_b,
        "two identical skinned boxes must export as two distinct glTF meshes"
    );
}

#[test]
fn shape_weights_and_transform_keys_merge_into_single_sculta_animation() {
    let mut s = Scene::new();
    let src = "cube = box(1, 1, 1)\n\
               shape(part=\"cube\", name=\"lift\", kind=\"offset\", vec=(0, 0, 1))\n\
               weight(part=\"cube\", shape=\"lift\", t=0, value=0)\n\
               weight(part=\"cube\", shape=\"lift\", t=1, value=1)\n\
               key(node=\"cube\", t=0, pos=(0, 0, 0))\n\
               key(node=\"cube\", t=1, pos=(2, 0, 0))\n";
    eval_script(&mut s, Dialect::Pipe, src).unwrap();

    let glb = s.export_scene_glb_bytes(true).unwrap();
    let (j, _bin) = parse_glb(&glb);

    let anims = j["animations"].as_array().expect("animations");
    assert_eq!(anims.len(), 1, "weights and transform keys share one 'sculta' animation");
    assert_eq!(anims[0]["name"].as_str(), Some("sculta"));
    let channels = anims[0]["channels"].as_array().expect("channels");
    assert!(channels.iter().any(|c| c["target"]["path"] == "weights"));
    assert!(channels.iter().any(|c| c["target"]["path"] == "translation"));
}
