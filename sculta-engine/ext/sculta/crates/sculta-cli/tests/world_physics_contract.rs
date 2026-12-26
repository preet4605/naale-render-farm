#![cfg(feature = "world-physics")]
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};
static NONCE: AtomicUsize = AtomicUsize::new(0);
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "sculta-physics-it-{}-{}",
            std::process::id(),
            NONCE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).expect("new isolated physics test directory");
        Self(p)
    }
    fn n(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn invoke(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sculta"))
        .args(["animation", "physics"])
        .args(args)
        .output()
        .expect("execute public native physics")
}
fn ok(args: &[&str]) -> Value {
    let a = invoke(args);
    assert!(
        a.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&a.stderr)
    );
    serde_json::from_slice(&a.stdout).expect("native CLI yields JSON")
}
fn no(args: &[&str], err: &str) {
    let a = invoke(args);
    assert!(
        !a.status.success()
            && format!(
                "{}{}",
                String::from_utf8_lossy(&a.stderr),
                String::from_utf8_lossy(&a.stdout)
            )
            .contains(err),
        "{args:?}: wrong error result"
    );
}
fn parsed(n: &str) -> Value {
    serde_json::from_slice(&fs::read(n).expect("published file")).expect("valid authored file")
}
fn make(t: &Temp, id: &str) -> (String, String) {
    let p = t.n(&format!("{id}.json"));
    let b = t.n(&format!("{id}.bake.json"));
    ok(&["example", id, "--out", &p]);
    ok(&["solve", &p, "--out", &b]);
    ok(&["verify", &p, &b]);
    (p, b)
}
fn value(b: &str, tick: usize, id: &str, key: &str, axis: usize) -> f64 {
    let j = parsed(b);
    j["frames"][tick]["bodies"]
        .as_array()
        .expect("native state records")
        .iter()
        .find(|x| x["id"] == id)
        .expect("requested body")[key][axis]
        .as_f64()
        .expect("finite state")
}

#[test]
fn retention_and_cache_rejection_are_causal() {
    let t = Temp::new();
    let (p, b) = make(&t, "quiet-release");
    let (_, control) = make(&t, "quiet-retained");
    let ret = t.n("late.json");
    let none = t.n("never.png");
    let rerun = t.n("exact.bake.json");
    ok(&["solve", &p, "--out", &rerun]);
    assert_eq!(
        fs::read(&b).expect("base"),
        fs::read(&rerun).expect("same fresh process")
    );
    assert!(value(&control, 720, "terracotta", "position_m", 1) > 1.23);
    assert!(value(&b, 720, "terracotta", "position_m", 1) < 0.46);
    assert!(
        (value(&control, 720, "jade", "position_m", 1) - value(&b, 720, "jade", "position_m", 1))
            .abs()
            < 0.001
    );
    ok(&[
        "retime-removal",
        &p,
        "--expect",
        "0",
        "--action",
        "leaf-release",
        "--tick",
        "330",
        "--out",
        &ret,
    ]);
    no(
        &["render", &ret, &b, "--tick", "400", "--out", &none],
        "E_PHYSICS_STALE",
    );
    assert!(!Path::new(&none).exists());
    let j = parsed(&b);
    assert!(j["frames"][240]["bodies"]
        .as_array()
        .expect("bodies")
        .iter()
        .any(|x| x["id"] == "release-shelf" && x["enabled"] == true));
    assert!(j["frames"][241]["bodies"]
        .as_array()
        .expect("bodies")
        .iter()
        .any(|x| x["id"] == "release-shelf" && x["enabled"] == false));
}
#[test]
fn finite_force_distinguishes_load_from_kinematic_intent() {
    let t = Temp::new();
    let (_, u) = make(&t, "drive-free");
    let (_, d) = make(&t, "drive-blocked");
    let (_, k) = make(&t, "kinematic-blocked");
    let iu = parsed(&u);
    let id = parsed(&d);
    assert_eq!(
        iu["physics_input"]["actions"],
        id["physics_input"]["actions"]
    );
    assert!(
        value(&u, 350, "sender", "position_m", 0) - value(&d, 350, "sender", "position_m", 0)
            > 0.65
    );
    assert!((value(&k, 350, "sender", "position_m", 0) - 0.45).abs() < 0.001);
    assert!(id["frames"]
        .as_array()
        .expect("frames")
        .iter()
        .any(|r| r["contacts"]
            .as_array()
            .expect("contacts")
            .iter()
            .any(|c| c["body_a"] == "receiver"
                && c["body_b"] == "stop"
                && c["impulse_ns"].as_f64().unwrap_or(0.) > 0.)));
}
#[test]
fn mass_friction_and_compound_opening_controls() {
    let t = Temp::new();
    let (_, l) = make(&t, "mass-light");
    let (_, h) = make(&t, "mass-heavy");
    assert!((value(&l, 120, "measure", "velocity_mps", 0) - 1.2).abs() < 0.015);
    assert!((value(&h, 120, "measure", "velocity_mps", 0) - 0.6).abs() < 0.015);
    let (_, l) = make(&t, "friction-low");
    let (_, h) = make(&t, "friction-high");
    assert!(
        value(&l, 360, "measure", "position_m", 0) - value(&h, 360, "measure", "position_m", 0)
            > 0.52
    );
    let (_, u) = make(&t, "gap-open");
    let (_, v) = make(&t, "gap-blocked");
    assert!(value(&u, 360, "measure", "position_m", 1) < 0.16);
    assert!(value(&v, 360, "measure", "position_m", 1) > 0.80);
}
#[test]
fn camera_and_vfx_are_downstream_and_witness_tampering_fails() {
    let t = Temp::new();
    let (p, b) = make(&t, "quiet-release");
    let mut source = parsed(&p);
    source["look"]["fx"] = false.into();
    source["look"]["fov_deg"] = 37.into();
    let revised = t.n("render-only.json");
    fs::write(
        &revised,
        serde_json::to_vec(&source).expect("valid look edit"),
    )
    .expect("look copy");
    ok(&["verify", &revised, &b]);
    let mut witness = parsed(&b);
    witness["frames"][10]["bodies"][1]["position_m"][1] = 0.25.into();
    let hostile = t.n("changed-state.json");
    fs::write(
        &hostile,
        serde_json::to_vec(&witness).expect("bounded sample mutation"),
    )
    .expect("test record");
    no(&["verify", &p, &hostile], "E_PHYSICS_UNCERTIFIED");
    let a = t.n("frame-a.png");
    let c = t.n("frame-c.png");
    let options = ["--width", "320", "--height", "220", "--effects", "off"];
    for image in [&a, &c] {
        let mut v = vec!["render", &p, &b, "--tick", "400", "--out", image];
        v.extend(options);
        ok(&v);
    }
    assert_eq!(fs::read(a).expect("PNG"), fs::read(c).expect("rerender"));
}
