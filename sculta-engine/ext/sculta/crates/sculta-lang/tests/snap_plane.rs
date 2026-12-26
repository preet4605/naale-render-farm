use sculta_core::Scene;
use sculta_lang::{eval_script, Dialect};

#[test]
fn plane_and_snap_seat_box_flush_on_plane() {
    let mut s = Scene::new();
    let src = "\
floor = plane(4, 4, subdiv=4)
crate = box(1, 1, 1, at=(0, 0, 5))
snap(part=\"crate\", to=\"floor\", dir=\"-z\")
qa(ground=0.0, overlaps=true)
";
    let obs = eval_script(&mut s, Dialect::Pipe, src).expect("plane + snap + qa should succeed");
    assert!(
        obs.text.contains("qa: OK"),
        "expected qa: OK in obs.text:\n{}",
        obs.text
    );

    let crate_node = s
        .placed_nodes()
        .find(|n| n.name == "crate")
        .expect("crate node should exist");
    let min_z = crate_node
        .world_mesh()
        .verts
        .iter()
        .map(|v| v.z)
        .fold(f64::INFINITY, f64::min);
    assert!(
        min_z.abs() < 1e-6,
        "expected crate min_z ≈ 0.0 after snap, got {min_z}"
    );
}
