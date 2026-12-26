use sculta_core::Scene;
use sculta_lang::{eval_script, Dialect};

fn strict_scene() -> Scene {
    let mut s = Scene::new();
    s.strict_manifold = true;
    s
}

#[test]
fn terrain_strict_mode_watertight_and_deterministic_glb() {
    let src = "terrain(name=\"hill\", w=16, h=16, cell=1, height=4, seed=3)\n";

    let mut s1 = strict_scene();
    let obs1 = eval_script(&mut s1, Dialect::Pipe, src).expect("terrain should evaluate in strict mode");
    assert!(obs1.ok, "observation should be ok: {}", obs1.text);
    assert!(
        obs1.text.contains("WT=ok"),
        "expected WT=ok in observation text: {}",
        obs1.text
    );
    let hill_inv = obs1.parts.get("hill").expect("hill part in observation");
    let z_extent = hill_inv.bbox_max[2] - hill_inv.bbox_min[2];
    assert!(z_extent > 0.0, "expected bbox z extent > 0, got {z_extent}");
    assert!(s1.env.terrains.contains_key("hill"));

    let glb1 = s1.export_scene_glb_bytes(true).expect("glb export 1");

    let mut s2 = strict_scene();
    eval_script(&mut s2, Dialect::Pipe, src).expect("second eval should succeed");
    let glb2 = s2.export_scene_glb_bytes(true).expect("glb export 2");
    assert_eq!(glb1, glb2, "identical terrain scripts must produce identical GLB bytes");
}

#[test]
fn terrain_erosion_changes_geometry() {
    let mut s0 = strict_scene();
    eval_script(
        &mut s0,
        Dialect::Pipe,
        "terrain(name=\"hill\", w=16, h=16, cell=1, height=6, scale=0.12, seed=5, erode=0)\n",
    )
    .expect("erode=0 should succeed");
    let glb0 = s0.export_scene_glb_bytes(true).expect("glb 0");

    let mut s1 = strict_scene();
    eval_script(
        &mut s1,
        Dialect::Pipe,
        "terrain(name=\"hill\", w=16, h=16, cell=1, height=6, scale=0.12, seed=5, erode=500)\n",
    )
    .expect("erode=500 should succeed");
    let glb1 = s1.export_scene_glb_bytes(true).expect("glb 1");

    assert_ne!(glb0, glb1, "eroded terrain must differ from uneroded terrain");
}

#[test]
fn scatter_places_instances_on_terrain_and_respects_slope_filter() {
    let mut s = strict_scene();
    let src = "terrain(name=\"hill\", w=24, h=24, cell=1, height=6, scale=0.1, seed=7, base=1)\n\
               tree = box(0.4, 0.4, 1.2)\n\
               scatter(on=\"hill\", part=\"tree\", count=20, min_dist=2, seed=2, group=\"forest\")\n";
    let obs = eval_script(&mut s, Dialect::Pipe, src).expect("scatter should succeed");

    let hill_inv = obs.parts.get("hill").cloned().expect("hill part");
    let spec = s.env.terrains.get("hill").expect("hill spec");
    let max_xy = (spec.w - 1) as f64 * spec.cell;
    let base_z = hill_inv.bbox_min[2];

    let scattered: Vec<_> = s
        .placed_nodes()
        .filter(|n| n.name.starts_with("tree_"))
        .collect();
    assert!(
        (1..=20).contains(&scattered.len()),
        "expected 1..=20 scattered instances, got {}",
        scattered.len()
    );
    for node in &scattered {
        let [x, y, z] = node.trs.translation;
        assert!(
            (spec.origin[0] - 1e-4..=spec.origin[0] + max_xy + 1e-4).contains(&x),
            "instance {} x={x} out of bounds",
            node.name
        );
        assert!(
            (spec.origin[1] - 1e-4..=spec.origin[1] + max_xy + 1e-4).contains(&y),
            "instance {} y={y} out of bounds",
            node.name
        );
        assert!(
            z > base_z,
            "instance {} z={z} should be above terrain base {base_z}",
            node.name
        );
        assert_eq!(node.group, Some("forest"));
    }

    // Strict slope filter on rough terrain: either fewer instances or exact single-line error.
    let mut s_rough = strict_scene();
    let rough_src = "terrain(name=\"crag\", w=24, h=24, cell=1, height=18, scale=0.2, seed=9)\n\
                     tree = box(0.4, 0.4, 1.2)\n\
                     scatter(on=\"crag\", part=\"tree\", count=20, min_dist=2, seed=2, max_slope=0.1)\n";
    match eval_script(&mut s_rough, Dialect::Pipe, rough_src) {
        Ok(_) => {
            let n_rough = s_rough
                .placed_nodes()
                .filter(|n| n.name.starts_with("tree_"))
                .count();
            assert!(
                n_rough < scattered.len(),
                "expected fewer instances with max_slope=0.1 ({n_rough} vs {})",
                scattered.len()
            );
        }
        Err(err) => {
            assert!(!err.contains('\n'), "expected single-line error: {err}");
            assert!(
                err.contains("scatter(): no points fit the slope/height limits"),
                "unexpected error: {err}"
            );
        }
    }
}

#[test]
fn env_validation_errors_are_single_line() {
    let cases = [
        (
            "tree = box(1,1,1)\nscatter(on=\"missing\", part=\"tree\", count=5)",
            "unknown terrain 'missing'",
        ),
        ("terrain(name=\"bad\", w=1, h=8)", "w must be an integer in 2..=256"),
        ("terrain(name=\"bad\", w=1000, h=8)", "w must be an integer in 2..=256"),
        (
            "terrain(name=\"hill\", w=8, h=8)\ntree = box(1,1,1)\nscatter(on=\"hill\", part=\"tree\", count=0)",
            "count must be an integer in 1..=2000",
        ),
    ];
    for (src, want) in cases {
        let mut s = strict_scene();
        let err = eval_script(&mut s, Dialect::Pipe, src).expect_err(src);
        assert!(!err.contains('\n'), "expected single-line error for {src}: {err}");
        assert!(err.contains(want), "expected '{want}' in '{err}'");
    }
}

#[test]
fn rollback_restores_env() {
    let mut s = strict_scene();
    let src = "box_a = box(1,1,1)\n\
               checkpoint(\"before\")\n\
               terrain(name=\"hill\", w=8, h=8, cell=1, height=4, seed=1)\n\
               rollback(\"before\")\n";
    eval_script(&mut s, Dialect::Pipe, src).expect("rollback script should succeed");
    assert!(
        !s.env.terrains.contains_key("hill"),
        "terrain spec should be removed after rollback"
    );
    assert!(s.get_part("hill").is_err(), "hill part should be removed after rollback");
}
