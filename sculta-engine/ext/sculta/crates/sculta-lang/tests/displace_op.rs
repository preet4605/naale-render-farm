use sculta_core::{MeshInvariants, Scene};
use sculta_lang::{eval_script, Dialect};

#[test]
fn displace_z_only_modifies_z_deterministically_and_preserves_manifoldness() {
    let base_src = "slab = box(4, 4, 0.2) | subdiv(2)";
    let mut base_scene = Scene::new();
    eval_script(&mut base_scene, Dialect::Pipe, base_src).expect("base eval");
    let base = base_scene.get_part("slab").expect("slab part");

    let disp_src =
        "slab = box(4, 4, 0.2) | subdiv(2) | displace(scale=2.0, strength=0.4, octaves=4, seed=7, z_only=true)";
    let mut s1 = Scene::new();
    eval_script(&mut s1, Dialect::Pipe, disp_src).expect("displace eval 1");
    let m1 = s1.get_part("slab").expect("slab part 1");

    let mut s2 = Scene::new();
    eval_script(&mut s2, Dialect::Pipe, disp_src).expect("displace eval 2");
    let m2 = s2.get_part("slab").expect("slab part 2");

    // Deterministic output
    assert_eq!(m1.verts, m2.verts, "displace must be deterministic");
    assert_eq!(m1.faces.len(), base.faces.len(), "face count must be preserved");
    assert_eq!(m1.verts.len(), base.verts.len(), "vertex count must be preserved");

    // z_only leaves X and Y untouched and modifies Z on at least some vertices
    let mut z_changed = false;
    for (v_base, v_disp) in base.verts.iter().zip(m1.verts.iter()) {
        assert!((v_disp.x - v_base.x).abs() < 1e-12, "x must be unchanged for z_only=true");
        assert!((v_disp.y - v_base.y).abs() < 1e-12, "y must be unchanged for z_only=true");
        if (v_disp.z - v_base.z).abs() > 1e-6 {
            z_changed = true;
        }
    }
    assert!(z_changed, "expected vertex Z coordinates to be modified");

    let inv = MeshInvariants::compute(m1);
    assert!(inv.watertight, "displaced mesh must remain watertight/manifold");
    assert_eq!(inv.boundary_edges, 0, "displaced mesh must have no boundary edges");
}

#[test]
fn displace_zero_strength_is_exact_noop() {
    let base_src = "slab = box(4, 4, 0.2) | subdiv(2)";
    let mut base_scene = Scene::new();
    eval_script(&mut base_scene, Dialect::Pipe, base_src).expect("base eval");
    let base = base_scene.get_part("slab").expect("slab part");

    let noop_src =
        "slab = box(4, 4, 0.2) | subdiv(2) | displace(scale=2.0, strength=0.0, octaves=4, seed=7, z_only=false)";
    let mut noop_scene = Scene::new();
    eval_script(&mut noop_scene, Dialect::Pipe, noop_src).expect("noop eval");
    let noop = noop_scene.get_part("slab").expect("slab part noop");

    assert_eq!(noop.verts, base.verts, "strength=0.0 must be an exact vertex no-op");
    assert_eq!(noop.faces.len(), base.faces.len(), "face count must be unchanged");
}
