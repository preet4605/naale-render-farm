//! `metaball(points=[(x,y,z,r),...], voxel=, smooth=)` in Sculta-Pipe.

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
    eval_script(&mut s, Dialect::Pipe, script).expect_err("invalid metaball arguments")
}

#[test]
fn metaball_single_sphere_is_manifold() {
    let (s, obs) = eval_strict("blob = metaball(points=[(0,0,0,0.5)], voxel=0.08, smooth=0.1)");
    assert!(
        obs.warnings.is_empty(),
        "unexpected warnings: {:?}",
        obs.warnings
    );
    let m = s.get_part("blob").expect("blob part");
    assert!(!m.verts.is_empty() && !m.faces.is_empty(), "non-empty mesh");
    let inv = MeshInvariants::compute(m);
    assert!(
        inv.watertight && inv.non_manifold_edges == 0 && inv.boundary_edges == 0,
        "expected closed manifold mesh: {inv:?}"
    );
}

#[test]
fn metaball_blended_with_aliases_and_at() {
    let (s, _) = eval_strict(
        "blob = metaball(balls=[(-0.3,0,0,0.4), (0.3,0,0,0.4)], res=0.08, smooth=0.2, at=(0,0,1))",
    );
    let m = s.get_part("blob").expect("blob part");
    assert!(!m.verts.is_empty() && !m.faces.is_empty());
    let bb = m.aabb();
    assert!(
        (0.5..=0.7).contains(&bb.min.z),
        "expected z-min near 0.5..=0.7 after at=(0,0,1), got {:?}",
        bb
    );
}

#[test]
fn metaball_rejects_invalid_args() {
    let e = eval_err("blob = metaball()");
    assert!(e.contains("points"), "{e}");

    let e = eval_err("blob = metaball(points=[])");
    assert!(e.contains("1..="), "{e}");

    let e = eval_err("blob = metaball(points=[(0,0,0)])");
    assert!(e.contains("4-tuples"), "{e}");

    let e = eval_err("blob = metaball(points=[(0,0,0,-1)])");
    assert!(e.contains("radius") || e.contains("> 0"), "{e}");

    let e = eval_err("blob = metaball(points=[(0,0,0,0.5)], voxel=0)");
    assert!(e.contains("voxel"), "{e}");
}
