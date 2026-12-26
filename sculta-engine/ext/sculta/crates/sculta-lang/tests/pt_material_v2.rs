use sculta_core::Scene;
use sculta_lang::{eval_script, Dialect};

#[test]
fn mat_new_kwargs_parse() {
    let mut s = Scene::new();
    eval_script(
        &mut s,
        Dialect::Pipe,
        r#"p = box(10,10,10) | mat(name="pt", sss=0.5, translucency=0.3, anisotropy=0.4, absorption=(0.2,0.1,0.0))"#,
    )
    .expect("script should evaluate");
    let m = &s.get_part("p").expect("part p").materials[0];
    assert!((m.sss - 0.5).abs() < 1e-5, "sss = {}", m.sss);
    assert!((m.translucency - 0.3).abs() < 1e-5, "translucency = {}", m.translucency);
    assert!((m.anisotropy - 0.4).abs() < 1e-5, "anisotropy = {}", m.anisotropy);
    assert!((m.absorption[0] - 0.2).abs() < 1e-5, "absorption[0] = {}", m.absorption[0]);
    assert!((m.absorption[1] - 0.1).abs() < 1e-5, "absorption[1] = {}", m.absorption[1]);
    assert!(m.absorption[2].abs() < 1e-5, "absorption[2] = {}", m.absorption[2]);

    let mut s2 = Scene::new();
    eval_script(
        &mut s2,
        Dialect::Pipe,
        r#"q = box(10,10,10) | mat(name="pt", anisotropy=2)"#,
    )
    .expect("anisotropy=2 should clamp");
    let m2 = &s2.get_part("q").expect("part q").materials[0];
    assert!((m2.anisotropy - 1.0).abs() < 1e-5, "anisotropy = {}", m2.anisotropy);

    let mut s3 = Scene::new();
    let err = eval_script(
        &mut s3,
        Dialect::Pipe,
        r#"r = box(10,10,10) | mat(name="pt", absorption=(-1,0,0))"#,
    )
    .expect_err("negative absorption must error");
    assert!(err.contains("absorption"), "unexpected error: {err}");
}
