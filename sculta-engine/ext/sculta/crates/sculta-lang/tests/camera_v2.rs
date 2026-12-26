use sculta_core::anim::AnimConstraint;
use sculta_core::Scene;
use sculta_lang::{eval_script, Dialect};

#[test]
fn key_camera_scalar_props_parse() {
    let script = r#"
        hero = box(1, 1, 1)
        camera_named(name="cam1", eye=(0, -5, 2), target=(0, 0, 1), fov=45)
        key(node="cam1", t=0, fov=35, focus_dist=4.5, fstop=2.8, roll=0)
        key(node="cam1", t=1, fov=60, focus_dist=6.0, fstop=5.6, roll=15)
    "#;
    let mut scene = Scene::new();
    let obs = eval_script(&mut scene, Dialect::Pipe, script)
        .expect("camera scalar keys should parse");
    assert!(obs.ok, "unexpected failure: {}", obs.text);

    let fov0 = scene.anim.eval_scalar("cam1", "fov", 0.0).expect("fov t=0");
    let fov1 = scene.anim.eval_scalar("cam1", "fov", 1.0).expect("fov t=1");
    assert!((fov0 - 35.0).abs() < 1e-6);
    assert!((fov1 - 60.0).abs() < 1e-6);

    let fd0 = scene
        .anim
        .eval_scalar("cam1", "focus_dist", 0.0)
        .expect("focus_dist t=0");
    assert!((fd0 - 4.5).abs() < 1e-6);

    let fs1 = scene
        .anim
        .eval_scalar("cam1", "fstop", 1.0)
        .expect("fstop t=1");
    assert!((fs1 - 5.6).abs() < 1e-6);

    let roll1 = scene
        .anim
        .eval_scalar("cam1", "roll", 1.0)
        .expect("roll t=1");
    assert!((roll1 - 15.0).abs() < 1e-6);
}

#[test]
fn constrain_track_to_bone_accepts_bone() {
    let script = r#"
        hero = box(1, 1, 2)
        bone(name="head_bone", at=(0, 0, 1.5), to=(0, 0, 2.0))
        camera_named(name="cam1", eye=(0, -5, 2), target=(0, 0, 1), fov=45)
        constrain(node="cam1", track_to="head_bone")
    "#;
    let mut scene = Scene::new();
    let obs = eval_script(&mut scene, Dialect::Pipe, script)
        .expect("track_to bone should be accepted");
    assert!(obs.ok, "unexpected failure: {}", obs.text);

    let found = scene.anim.constraints.iter().any(|c| {
        matches!(c, AnimConstraint::TrackTo { node, target } if node == "cam1" && target == "head_bone")
    });
    assert!(found, "expected TrackTo constraint targeting head_bone");
}

#[test]
fn key_fov_out_of_range_errors() {
    for bad_fov in ["0", "1", "170", "180", "-10"] {
        let script = format!(
            r#"
            camera_named(name="cam1", eye=(0, -5, 2), target=(0, 0, 1), fov=45)
            key(node="cam1", t=0, fov={bad_fov})
            "#
        );
        let mut scene = Scene::new();
        let err = eval_script(&mut scene, Dialect::Pipe, &script)
            .expect_err("out-of-range fov must fail");
        assert!(
            err.contains("fov must be finite and in (1, 170)"),
            "expected fov range error for {bad_fov}, got: {err}"
        );
    }
}
