//! `sdf(...)` and `skin_mesh(...)` in Sculta-Pipe.

use sculta_core::{MeshInvariants, Observation, Scene};
use sculta_lang::{eval_script, Dialect};

fn eval_strict(script: &str) -> (Scene, Observation) {
    let mut s = Scene::new();
    s.strict_manifold = true;
    let obs = eval_script(&mut s, Dialect::Pipe, script)
        .unwrap_or_else(|e| panic!("script failed:\n{script}\nerr: {e}"));
    assert!(obs.ok, "expected ok observation, got: {}", obs.text);
    (s, obs)
}

fn eval_err(script: &str) -> String {
    let mut s = Scene::new();
    eval_script(&mut s, Dialect::Pipe, script).expect_err("invalid sdf/skin_mesh arguments")
}

#[test]
fn sdf_smooth_union_and_sub_is_manifold() {
    let (s, obs) = eval_strict(
        r#"shape = sdf(tree=("sub", ("smooth_union", ("sphere", (0, 0, 0), 0.45), ("box", (0.25, 0, 0), (0.3, 0.3, 0.3)), 0.12), ("capsule", (0, -0.6, 0), (0, 0.6, 0), 0.16)), voxel=0.08, min=(-1, -1, -1), max=(1, 1, 1))"#,
    );
    assert!(
        obs.warnings.is_empty(),
        "unexpected warnings: {:?}",
        obs.warnings
    );
    let m = s.get_part("shape").expect("shape part");
    assert!(!m.verts.is_empty() && !m.faces.is_empty(), "non-empty mesh");
    let inv = MeshInvariants::compute(m);
    assert!(
        inv.watertight && inv.non_manifold_edges == 0 && inv.boundary_edges == 0,
        "expected closed manifold mesh: {inv:?}"
    );
}

#[test]
fn sdf_bounds_and_modifiers() {
    let (s, _) = eval_strict(
        r#"shape = sdf(tree=("noise", ("shell", ("twist", ("mirror_x", ("union", ("round_box", (0.35, 0, 0), (0.2, 0.2, 0.3), 0.05), ("ellipsoid", (0.25, 0, 0.2), (0.18, 0.15, 0.22)))), 0.5), 0.06), 0.02, 2.0, 7), voxel=0.09, bounds=((-1, -1, -1), (1, 1, 1)), at=(0, 0, 1))"#,
    );
    let m = s.get_part("shape").expect("shape part");
    assert!(!m.verts.is_empty() && !m.faces.is_empty(), "non-empty mesh");
    let bb = m.aabb();
    assert!(
        bb.min.z > 0.2 && bb.max.z < 2.1,
        "expected shifted z bounds after at=(0,0,1), got {:?}",
        bb
    );
}

#[test]
fn sdf_rejects_bad_tag_and_args() {
    let e = eval_err("x = sdf()");
    assert!(e.contains("tree"), "{e}");

    let e = eval_err(r#"x = sdf(tree=("bogus", (0, 0, 0), 1))"#);
    assert!(e.contains("unknown sdf node tag"), "{e}");

    let e = eval_err(r#"x = sdf(tree=("sphere", (0, 0, 0)))"#);
    assert!(e.contains("tuple length 3"), "{e}");

    let e = eval_err(
        r#"x = sdf(tree=("sphere", (0, 0, 0), 0.4), bounds=((-1,-1,-1),(1,1,1)), min=(-1,-1,-1))"#,
    );
    assert!(e.contains("bounds="), "{e}");
}

#[test]
fn skin_mesh_branching_and_mirror() {
    let (s, obs) = eval_strict(
        r#"body = skin_mesh(nodes=[(0, 0, 0, 0.18), ((0, 0, 0.4), 0.16), (0.35, 0, 0.3, 0.10)], edges=[(0, 1), (1, 2)], voxel=0.07, smooth=0.08, mirror_x=true)"#,
    );
    assert!(
        obs.warnings.is_empty(),
        "unexpected warnings: {:?}",
        obs.warnings
    );
    let m = s.get_part("body").expect("body part");
    assert!(!m.verts.is_empty() && !m.faces.is_empty(), "non-empty mesh");
    let inv = MeshInvariants::compute(m);
    assert!(
        inv.watertight && inv.non_manifold_edges == 0 && inv.boundary_edges == 0,
        "expected closed manifold mesh: {inv:?}"
    );
}

#[test]
fn skin_mesh_rejects_invalid_args() {
    let e = eval_err("body = skin_mesh()");
    assert!(e.contains("nodes"), "{e}");

    let e = eval_err("body = skin_mesh(nodes=[])");
    assert!(e.contains("1..=") || e.contains("empty"), "{e}");

    let e = eval_err("body = skin_mesh(nodes=[(0, 0, 0, 0.2)], edges=[(0, 0)])");
    assert!(
        e.contains("self") || e.contains("edge") || e.contains("loop"),
        "{e}"
    );
}
