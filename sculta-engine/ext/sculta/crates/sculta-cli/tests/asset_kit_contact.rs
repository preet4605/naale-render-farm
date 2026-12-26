//! The published plaza scene must seat its masonry and crest in both revisions.

use serde_json::Value;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{self, Command};

const EPS_M: f64 = 1e-6;

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        // The kit publisher rejects symlink ancestors, including a symlinked TMPDIR.
        let parent = fs::canonicalize(std::env::temp_dir()).expect("resolve temporary directory");
        for index in 0..128 {
            let path = parent.join(format!("sculta-kit-contact-{}-{index}", process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create {}: {error}", path.display()),
            }
        }
        panic!("could not allocate an unused contact test directory");
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sculta(args: &[&str], paths: &[&Path]) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_sculta"))
        .args(args)
        .args(paths)
        .output()
        .expect("launch native sculta");
    assert!(
        output.status.success(),
        "sculta {args:?} {paths:?} failed ({}):\n{}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr),
        String::from_utf8_lossy(&output.stdout),
    );
    let json: Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("sculta {args:?} {paths:?}: invalid JSON: {error}"));
    assert_eq!(json["ok"], true, "sculta {args:?} {paths:?}: {json}");
    json
}

fn number(value: &Value, label: &str) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("expected numeric {label}, got {value}"))
}

fn bound(part: &Value, key: &str, axis: usize) -> f64 {
    number(&part[key][axis], key)
}

fn meet(report: &Value, a: &str, b: &str, revision: &str) {
    let pair = report["lint"]["contacts"]
        .as_array()
        .expect("native contact graph")
        .iter()
        .find(|pair| (pair["a"] == a && pair["b"] == b) || (pair["a"] == b && pair["b"] == a))
        .unwrap_or_else(|| panic!("{revision}: missing contact edge {a} <-> {b}"));
    let distance = number(&pair["min_distance"], "contact distance");
    // Flush joins and intentional shallow embeds both count; gaps do not.
    assert!(
        matches!(pair["kind"].as_str(), Some("FlushContact" | "Intersecting"))
            && (0.0..=EPS_M).contains(&distance),
        "{revision}: expected {a} and {b} to meet, got {pair}"
    );
}

fn near(actual: f64, expected: f64, label: &str, revision: &str) {
    assert!(
        (actual - expected).abs() <= EPS_M,
        "{revision}: {label}: expected {expected} m, got {actual} m"
    );
}

fn assert_contacts(dir: &Path, revision: &str) {
    let report = sculta(
        &["eval", "--strict", "--no-fs", "--scene", "--critique", "--report-disjoint", "--json"],
        &[&dir.join("scene.sculta")],
    );
    let parts = &report["parts"];
    let floor = &parts["plaza_floor"];
    let walk = &parts["approach"];

    for part in ["gate_wall", "neighbor_left", "neighbor_right", "jamb_left", "jamb_right"] {
        meet(&report, part, "plaza_floor", revision);
        near(bound(&parts[part], "bbox_min", 2), 0.0, part, revision);
    }
    near(bound(floor, "bbox_max", 2), 0.0, "plaza top", revision);
    near(bound(walk, "bbox_max", 2), 0.0, "approach top", revision);
    meet(&report, "approach", "plaza_floor", revision);

    // The flush insert fills the slot instead of covering a duplicate floor.
    // Both solids fit inside the rectangular floor envelope, whose volume they fill.
    let envelope: f64 = (0..3)
        .map(|axis| {
            let min = bound(floor, "bbox_min", axis);
            let max = bound(floor, "bbox_max", axis);
            assert!(
                bound(walk, "bbox_min", axis) >= min - EPS_M
                    && bound(walk, "bbox_max", axis) <= max + EPS_M,
                "{revision}: approach lies outside the plaza envelope on axis {axis}"
            );
            max - min
        })
        .product();
    let combined = number(&floor["volume"], "plaza volume")
        + number(&walk["volume"], "approach volume");
    assert!(
        (combined - envelope).abs() <= envelope * 1e-7,
        "{revision}: flush insert and plaza volumes total {combined} m³, envelope is {envelope} m³"
    );

    meet(&report, "crest", "gate_wall", revision);
    let embed = bound(&parts["crest"], "bbox_max", 1) - bound(&parts["gate_wall"], "bbox_min", 1);
    near(embed, 0.005, "crest rear embed", revision);
}

#[test]
fn published_plaza_keeps_ground_and_crest_contact_after_revision() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/asset-kit");
    let temp = TestDir::new();
    let initial = temp.0.join("initial");
    let revised = temp.0.join("revised");

    sculta(&["kit", "build"], &[&fixtures.join("plaza.json"), &initial]);
    assert_contacts(&initial, "initial");
    sculta(
        &["kit", "revise"],
        &[&initial, &fixtures.join("plaza-revised.json"), &revised],
    );
    assert_contacts(&revised, "revised");
}
