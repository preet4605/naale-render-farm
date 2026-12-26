//! Integration tests for `hair_cards(...)`, `scatter_strands(...)`,
//! `include "file.sculta"`, and `mat_def("name", ...)`.

use sculta_core::{MeshInvariants, Scene};
use sculta_lang::{eval_script, Dialect};

#[test]
fn hair_cards_from_curves_and_scalp() {
    let mut s = Scene::new();
    let script = r#"
c = [[(0, 0, 0), (0, 0.05, 0.15), (0, 0.12, 0.30)]]
cards = hair_cards(curves=c, width=0.04, tip_scale=0.2, segments=4)
head = sphere(r=0.3, segs=12, rings=8)
strands = scatter_strands(scalp=head, count=6, points=5, length=0.2, seed=7)
scalp_cards = hair_cards(scalp=head, count=6, points=5, length=0.2, seed=7)
from_strands = hair_cards(curves=strands, width=0.02, segments=4)
"#;
    let _obs = eval_script(&mut s, Dialect::Pipe, script)
        .unwrap_or_else(|e| panic!("script failed:\n{script}\nerr: {e}"));

    for name in ["cards", "scalp_cards", "from_strands"] {
        let m = s.get_part(name).unwrap_or_else(|e| panic!("missing part {name}: {e}"));
        assert!(!m.verts.is_empty() && !m.faces.is_empty(), "{name} should be non-empty");
        let inv = MeshInvariants::compute(m);
        assert!(
            inv.non_manifold_edges == 0 && inv.consistent_winding,
            "{name} should be manifold with consistent winding: {inv:?}"
        );
        assert!(
            m.faces.iter().all(|f| f.uvs.len() == 4),
            "{name} should have 4 UVs per face"
        );
    }
    assert_eq!(s.get_part("cards").unwrap().faces.len(), 4);
}

#[test]
fn include_expands_file_and_respects_allow_fs() {
    let dir = std::env::temp_dir().join(format!(
        "sculta_lang_include_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    let lib_path = dir.join("lib.sculta");
    std::fs::write(&lib_path, "h = 0.5\nbase = box(1, 1, h)\n").expect("write lib.sculta");

    let script = "include \"lib.sculta\"\ncap = box(0.5, 0.5, h, at=(0, 0, h))\n";

    let mut s_ok = Scene::new();
    s_ok.allow_fs_import = true;
    s_ok.fs_import_root = Some(dir.clone());
    let obs = eval_script(&mut s_ok, Dialect::Pipe, script)
        .unwrap_or_else(|e| panic!("include script failed: {e}"));
    assert!(obs.ok, "expected ok observation, got: {}", obs.text);
    assert!(s_ok.get_part("base").is_ok(), "included part 'base' missing");
    assert!(s_ok.get_part("cap").is_ok(), "part 'cap' missing");

    let mut s_denied = Scene::new();
    s_denied.allow_fs_import = false;
    s_denied.fs_import_root = Some(dir.clone());
    let err = eval_script(&mut s_denied, Dialect::Pipe, script)
        .expect_err("expected include to fail when allow_fs_import=false");
    assert!(
        err.to_lowercase().contains("disabled"),
        "expected error mentioning 'disabled', got: {err}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn mat_def_preset_and_override_no_warning() {
    let mut s = Scene::new();
    let script = r#"
mat_def("gold", color=(1, 0.84, 0), metallic=1, roughness=0.2)
a = box(1, 1, 1) | mat("gold")
b = box(1, 1, 1, at=(2, 0, 0)) | mat("gold", roughness=0.5)
"#;
    let obs = eval_script(&mut s, Dialect::Pipe, script)
        .unwrap_or_else(|e| panic!("mat_def script failed: {e}"));
    assert!(obs.ok, "expected ok observation, got: {}", obs.text);
    assert!(
        obs.warnings.is_empty(),
        "expected no warnings when using mat_def preset, got: {:?}",
        obs.warnings
    );

    let ma = s.get_part("a").expect("part a");
    let mat_a = ma.materials.first().expect("material on part a");
    assert_eq!(mat_a.name, "gold");
    assert!((mat_a.metallic - 1.0).abs() < 1e-6);
    assert!((mat_a.roughness - 0.2).abs() < 1e-6);

    let mb = s.get_part("b").expect("part b");
    let mat_b = mb.materials.first().expect("material on part b");
    assert_eq!(mat_b.name, "gold");
    assert!((mat_b.metallic - 1.0).abs() < 1e-6);
    assert!((mat_b.roughness - 0.5).abs() < 1e-6);
}
