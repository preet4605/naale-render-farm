//! Acceptance-level proof using the installed native binary rather than calling the baker.
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
};

const NATIVE: [&str; 5] = [
    "mesh.json",
    "base-srgb.png",
    "normal-linear.png",
    "orm-linear.png",
    "surface.glb",
];
static SEQ: AtomicU64 = AtomicU64::new(0);

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "sculta-agent-texture-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).expect("fresh test folder");
        Self(p)
    }
    fn write(&self, name: &str, v: &Value) {
        fs::write(self.0.join(name), serde_json::to_vec(v).expect("json")).expect("write fixture")
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn execute(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sculta"))
        .arg("texture")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("sculta executable")
}
fn yes(dir: &Path, args: &[&str]) -> Value {
    let o = execute(dir, args);
    assert!(
        o.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    serde_json::from_slice(&o.stdout).expect("structured native output")
}
fn no(dir: &Path, args: &[&str], reason: &str) {
    let o = execute(dir, args);
    assert!(!o.status.success(), "{args:?} unexpectedly passed");
    assert!(
        String::from_utf8_lossy(&o.stderr).contains(reason),
        "{args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
}

#[test]
fn cloth_cli_owns_exactly_one_local_retake_and_replays_undo() {
    let t = Temp::new();
    let p = &t.0;
    yes(p, &["example", "cloth", "recipe.json"]);
    let a = yes(p, &["build", "recipe.json", "a"]);
    assert_eq!(a["revision"], 0);
    t.write(
        "intent.json",
        &json!({"schema":1,"expected_revision":0,
        "edit":{"kind":"set_warp_float","layer_id":"repair-r3","pattern":"split_three_two_three"}}),
    );
    let plan = yes(p, &["plan-retake", "a", "intent.json", "plan.json"]);
    assert_eq!(plan["expected_checkpoint"], a["checkpoint"]);
    let mut tampered = plan;
    tampered["declared_support"]["x_min_mm"] = json!(20.0);
    t.write("tampered.json", &tampered);
    no(
        p,
        &["revise", "a", "tampered.json", "bad"],
        "declared support",
    );
    assert!(!p.join("bad").exists());
    no(p, &["revise", "a", "plan.json", "a/forbidden"], "inside");
    let b = yes(p, &["revise", "a", "plan.json", "b"]);
    assert_eq!(b["revision"], 1);
    assert_eq!(b["report"]["decoded_diff"]["protected_changed"], 0);
    assert_eq!(b["report"]["decoded_diff"]["per_map_changed_texels"][0], 0);
    for chart in 0..2 {
        assert!(
            b["report"]["decoded_diff"]["changed_left_right"][chart]
                .as_u64()
                .expect("count")
                > 0
        );
    }
    let read = |leaf: &str, f: &str| fs::read(p.join(leaf).join(f)).expect("sealed artifact");
    assert_eq!(read("a", NATIVE[0]), read("b", NATIVE[0]));
    assert_eq!(read("a", NATIVE[1]), read("b", NATIVE[1]));
    assert_ne!(read("a", NATIVE[2]), read("b", NATIVE[2]));
    assert_ne!(read("a", NATIVE[3]), read("b", NATIVE[3]));
    assert!(
        b["report"]["decoded_diff"]["per_map_changed_rgba_channels"][2][1]
            .as_u64()
            .expect("roughness count")
            > 0
    );
    assert_eq!(
        b["report"]["decoded_diff"]["per_map_changed_rgba_channels"][2][0],
        0
    );
    assert_ne!(read("a", NATIVE[4]), read("b", NATIVE[4]));
    no(
        p,
        &["revise", "b", "plan.json", "stale"],
        "stale checkpoint",
    );
    no(
        p,
        &[
            "undo",
            "b",
            a["checkpoint"].as_str().expect("checkpoint"),
            "old-undo",
        ],
        "exact current",
    );
    yes(
        p,
        &[
            "undo",
            "b",
            b["checkpoint"].as_str().expect("checkpoint"),
            "undo",
        ],
    );
    for f in NATIVE {
        assert!(read("a", f) == read("undo", f), "{f} not exact after undo");
    }
    yes(p, &["verify", "b"]);
    yes(p, &["verify", "undo"]);
}

#[test]
fn glaze_cli_uses_same_workflow_but_can_change_local_pigment() {
    let t = Temp::new();
    let p = &t.0;
    yes(p, &["example", "ink", "spec.json"]);
    yes(p, &["build", "spec.json", "a"]);
    t.write(
        "intent.json",
        &json!({"schema":1,"expected_revision":0,
        "edit":{"kind":"set_ink_deposit_width","layer_id":"rim-stamp","width_mm":3.8}}),
    );
    yes(p, &["plan-retake", "a", "intent.json", "plan.json"]);
    let b = yes(p, &["revise", "a", "plan.json", "b"]);
    assert!(
        b["report"]["decoded_diff"]["per_map_changed_texels"][0]
            .as_u64()
            .expect("color")
            > 0
    );
    assert_eq!(b["report"]["decoded_diff"]["protected_changed"], 0);
    yes(p, &["verify", "b"]);
    let q = yes(
        p,
        &[
            "render",
            "b",
            "macro",
            "raster",
            "authored-ao",
            "ao.png",
            "64",
        ],
    );
    assert_eq!(q["size"], json!([64, 64]));
    assert!(fs::read(p.join("ao.png"))
        .expect("png")
        .starts_with(b"\x89PNG\r\n\x1a\n"));
    no(
        p,
        &[
            "render",
            "b",
            "macro",
            "raster",
            "authored-ao",
            "ao.png",
            "64",
        ],
        "without replacing",
    );
}

#[test]
fn clean_unsealed_and_unknown_recipe_inputs_fail_closed() {
    let t = Temp::new();
    let p = &t.0;
    fs::create_dir(p.join("empty")).expect("mkdir");
    no(p, &["inspect", "empty"], "unsealed");
    yes(p, &["example", "ink", "spec.json"]);
    let content = fs::read(p.join("spec.json")).expect("read");
    let mut dirty: Value = serde_json::from_slice(&content).expect("json");
    dirty["surface"]["layers"][0]["unknown_preset"] = json!("silently ignore me");
    t.write("unknown.json", &dirty);
    no(p, &["build", "unknown.json", "bad"], "unknown field");
    assert!(!p.join("bad").exists());
    no(p, &["example", "noSuchFamily", "none.json"], "family");
}
