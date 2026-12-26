//! Agent-facing CLI boundaries, including existing byte-for-byte no-op and animated optical phase.
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Dir(PathBuf);
impl Dir {
    fn new() -> Self {
        let d = std::env::temp_dir().join(format!(
            "sculta-cinematic-cli-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&d).unwrap();
        Self(d)
    }
    fn file(&self, n: &str, s: &str) -> PathBuf {
        let p = self.0.join(n);
        std::fs::write(&p, s).unwrap();
        p
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn ex() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../examples/cinematic-optics")
}
fn run(scene: &Path, look: Option<&Path>, extra: &[&str]) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_sculta"));
    c.args([
        "render",
        "--scene",
        "--no-strict",
        "--lit",
        "--pipe",
        "--aa",
        "1",
        "--size",
        "48",
    ]);
    c.args(extra);
    if let Some(p) = look {
        c.arg("--optics").arg(p);
    }
    c.arg(scene).output().unwrap()
}
fn ok(o: Output) -> Vec<u8> {
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    o.stdout
}
#[test]
fn empty_profile_is_legacy_exact_even_on_a_frame_range() {
    let d = Dir::new();
    let look = d.file("empty.json", r#"{"version":1}"#);
    let scene = ex().join("scenes/rimform.sculta");
    let args = &["--frames", "0..1", "--fps", "24"];
    let legacy = ok(run(&scene, None, args));
    assert_eq!(legacy.len(), 48 * 48 * 3 * 2);
    assert_eq!(legacy, ok(run(&scene, Some(&look), args)));
}
#[test]
fn refuses_unknown_targets_modes_and_sampling_budget_without_emitting_a_frame() {
    let dir = Dir::new();
    let scene = ex().join("scenes/rimform.sculta");
    for (data, args, marker) in [
        (
            r#"{"version":1,"rim":{"material":"nowhere","strength":1,"power":4,"color":[1,1,1]}}"#,
            vec![],
            "E_OPTICS_SELECTOR",
        ),
        (
            r#"{"version":1,"sun":{"samples":8,"radius_deg":4}}"#,
            vec!["--no-shadows"],
            "E_OPTICS_MODE",
        ),
        (
            r#"{"version":1,"emissive_bloom":{"threshold":0,"strength":1}}"#,
            vec!["--transparent"],
            "E_OPTICS_MODE",
        ),
        (r#"{"version":1}"#, vec!["--engine", "pt"], "E_OPTICS_MODE"),
        (
            r#"{"version":1,"fog":{"min":[0,0,0],"max":[3,3,3],"density":0.2,"albedo":[1,1,1],"g":0.1,"steps":128}}"#,
            vec!["--size", "2048"],
            "E_OPTICS_CAPACITY",
        ),
        (
            r#"{"version":1,"extra_unrecognised":true}"#,
            vec![],
            "E_OPTICS_JSON",
        ),
    ] {
        let look = dir.file("bad.json", data);
        let o = run(&scene, Some(&look), &args);
        assert!(!o.status.success());
        assert!(o.stdout.is_empty());
        assert!(
            String::from_utf8_lossy(&o.stderr).contains(marker),
            "{}",
            String::from_utf8_lossy(&o.stderr)
        );
    }
}
#[test]
fn water_wave_is_animated_by_time_not_reseeded_by_frame_order() {
    let dir = Dir::new();
    let scene = ex().join("scenes/pool.sculta");
    let data = std::fs::read_to_string(ex().join("optics/caustics.json")).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&data).unwrap();
    v["water"]["phase_speed"] = 6.0.into();
    let path = dir.file("caustic_move.json", &v.to_string());
    let n = 48 * 48 * 3;
    let a = ok(run(
        &scene,
        Some(&path),
        &["--frames", "0..1", "--fps", "12"],
    ));
    let b = ok(run(
        &scene,
        Some(&path),
        &["--frames", "1..1", "--fps", "12"],
    ));
    assert_eq!(a.len(), n * 2);
    assert_eq!(b.as_slice(), &a[n..]);
    assert_ne!(&a[..n], &a[n..]);
}
