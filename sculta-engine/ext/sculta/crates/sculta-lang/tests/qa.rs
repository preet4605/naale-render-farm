use sculta_core::Scene;
use sculta_lang::{eval_script, Dialect};

#[test]
fn qa_directive_reports_ok_and_json() {
    let mut s = Scene::new();
    let src = "\
base = box(1, 1, 1, z0=0)
qa()
qa(part=\"base\", ground=0.0, overlaps=false, json=true)
";
    let obs = eval_script(&mut s, Dialect::Pipe, src).expect("qa() should succeed");
    assert!(obs.ok, "observation should be ok: {}", obs.text);
    assert!(
        obs.text.contains("qa: OK"),
        "expected summary note in obs.text:\n{}",
        obs.text
    );
    assert!(
        obs.text.contains("\"ok\": true"),
        "expected ok: true in obs.text:\n{}",
        obs.text
    );
    assert!(
        obs.text.contains("\"base\""),
        "expected part base in obs.text:\n{}",
        obs.text
    );
}

#[test]
fn qa_directive_detects_overlap_and_floating() {
    let mut s = Scene::new();
    let src = "\
a = box(1, 1, 1, at=(0, 0, 0), z0=0)
b = box(1, 1, 1, at=(0.5, 0, 0), z0=0.2)
qa(ground=0.0, overlaps=true)
";
    let obs = eval_script(&mut s, Dialect::Pipe, src).expect("qa() should run without error");
    assert!(
        obs.text.contains("overlap(a, b)") || obs.text.contains("overlap(b, a)"),
        "expected overlap in obs.text:\n{}",
        obs.text
    );
    assert!(
        obs.text.contains("floating"),
        "expected floating in obs.text:\n{}",
        obs.text
    );
}
