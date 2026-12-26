use sculta_core::Scene;
use sculta_lang::{eval_script, Dialect};

#[test]
fn shrinkwrap_projects_plane_onto_box() {
    let src = r#"
        target = box(2, 2, 1)
        sheet = plane(1.5, 1.5, subdiv=4) | move(0, 0, 2.0) | shrinkwrap(target=target)
    "#;
    let mut scene = Scene::new();
    eval_script(&mut scene, Dialect::Pipe, src).expect("shrinkwrap eval");
    let sheet = scene.get_part("sheet").expect("sheet part");
    assert!(!sheet.verts.is_empty(), "sheet must have vertices");
    let aabb = sheet.aabb();
    assert!(
        aabb.max.z < 1.0,
        "expected plane at z=2.0 to project down onto box top (z=0.5), got max.z={}",
        aabb.max.z
    );
    assert!(
        (aabb.max.z - 0.5).abs() < 1e-4,
        "expected projected top near z=0.5, got {}",
        aabb.max.z
    );
}

#[test]
fn bridge_explicit_loops_and_rejects_mismatch() {
    let ok_src = r#"
        b = box(1, 1, 1) | bridge(loop_a=[0, 1, 2, 3], loop_b=[4, 5, 6, 7])
    "#;
    let mut ok_scene = Scene::new();
    eval_script(&mut ok_scene, Dialect::Pipe, ok_src).expect("bridge eval");
    let bridged = ok_scene.get_part("b").expect("bridged part");
    assert_eq!(
        bridged.faces.len(),
        10,
        "bridging 2 4-vert loops on a 6-face box should add 4 faces"
    );

    let err_src = r#"
        b = box(1, 1, 1) | bridge(loop_a=[0, 1, 2], loop_b=[4, 5, 6, 7])
    "#;
    let mut err_scene = Scene::new();
    let err = eval_script(&mut err_scene, Dialect::Pipe, err_src).unwrap_err();
    assert!(
        err.contains("mismatch") || err.contains("length"),
        "expected loop length mismatch error, got: {err}"
    );
}

#[test]
fn lattice_2x2x2_shifts_mesh() {
    let base_src = "b = box(1, 1, 1)";
    let mut base_scene = Scene::new();
    eval_script(&mut base_scene, Dialect::Pipe, base_src).expect("base eval");
    let base = base_scene.get_part("b").expect("base box");

    let shift_src = r#"
        b = box(1, 1, 1) | lattice(
            dims=[2, 2, 2],
            displacements=[
                (1.0, 0.0, 0.0), (1.0, 0.0, 0.0),
                (1.0, 0.0, 0.0), (1.0, 0.0, 0.0),
                (1.0, 0.0, 0.0), (1.0, 0.0, 0.0),
                (1.0, 0.0, 0.0), (1.0, 0.0, 0.0),
            ]
        )
    "#;
    let mut shifted_scene = Scene::new();
    eval_script(&mut shifted_scene, Dialect::Pipe, shift_src).expect("lattice eval");
    let shifted = shifted_scene.get_part("b").expect("shifted box");

    assert_eq!(shifted.verts.len(), base.verts.len());
    for (v0, v1) in base.verts.iter().zip(shifted.verts.iter()) {
        assert!(
            (v1.x - (v0.x + 1.0)).abs() < 1e-6,
            "expected x shift +1.0: {} -> {}",
            v0.x,
            v1.x
        );
        assert!((v1.y - v0.y).abs() < 1e-6, "y should be unchanged");
        assert!((v1.z - v0.z).abs() < 1e-6, "z should be unchanged");
    }
}

#[test]
fn uv_project_box_and_cylindrical_populate_uvs() {
    let box_src = r#"b = box(1, 1, 1) | uv_project(mode="box", scale=2.0)"#;
    let mut box_scene = Scene::new();
    eval_script(&mut box_scene, Dialect::Pipe, box_src).expect("uv_project box eval");
    let b = box_scene.get_part("b").expect("box part");
    assert!(!b.faces.is_empty());
    for f in &b.faces {
        assert_eq!(f.uvs.len(), f.verts.len(), "box projection must populate all face UVs");
    }

    let cyl_src = r#"c = uv_project(cyl(0.5, 2.0, 16), mode="cylindrical", axis="z")"#;
    let mut cyl_scene = Scene::new();
    eval_script(&mut cyl_scene, Dialect::Pipe, cyl_src).expect("uv_project cylindrical eval");
    let c = cyl_scene.get_part("c").expect("cyl part");
    assert!(!c.faces.is_empty());
    for f in &c.faces {
        assert_eq!(
            f.uvs.len(),
            f.verts.len(),
            "cylindrical projection must populate all face UVs"
        );
    }
}

#[test]
fn bake_ao_curvature_and_edge_wear_write_colors() {
    let src = r#"
        ao = box(1, 1, 1) | bake_ao(samples=8, max_dist=1.0)
        curv = box(1, 1, 1) | bake_curvature()
        wear = box(1, 1, 1) | edge_wear(gain=2.0, bias=0.0, samples=8)
    "#;
    let mut scene = Scene::new();
    eval_script(&mut scene, Dialect::Pipe, src).expect("bake ops eval");

    for name in ["ao", "curv", "wear"] {
        let m = scene.get_part(name).unwrap_or_else(|e| panic!("missing part {name}: {e}"));
        assert!(!m.faces.is_empty(), "{name} must have faces");
        for f in &m.faces {
            assert_eq!(
                f.colors.len(),
                f.verts.len(),
                "{name} must populate per-corner vertex colors"
            );
        }
    }
}
