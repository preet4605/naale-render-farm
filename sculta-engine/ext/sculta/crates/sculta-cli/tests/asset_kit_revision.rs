//! Black-box contract test for revising the shipped plaza kit through the native CLI.

use serde_json::{json, Value};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{self, Command, Output};

const MODIFIED: [&str; 5] = ["arch_reveal", "crest", "gate_wall", "jamb_left", "jamb_right"];
const PROTECTED: [(&str, &[&str]); 4] = [
    ("plaza_floor", &["plaza_floor"]),
    ("approach", &["approach"]),
    ("neighbor_left", &["neighbor_left", "neighbor_cap_left"]),
    ("neighbor_right", &["neighbor_right", "neighbor_cap_right"]),
];

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        // The publisher rejects symlink ancestors, including a symlinked TMPDIR.
        let parent = fs::canonicalize(std::env::temp_dir()).expect("resolve temporary directory");
        for index in 0..128 {
            let path = parent.join(format!("sculta-kit-revision-{}-{index}", process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create {}: {error}", path.display()),
            }
        }
        panic!("could not allocate an unused revision test directory");
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn kit(action: &str, paths: &[&Path]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sculta"))
        .args(["kit", action])
        .args(paths)
        .output()
        .unwrap_or_else(|error| panic!("launch sculta kit {action}: {error}"))
}

fn kit_ok(action: &str, paths: &[&Path]) -> Value {
    let output = kit(action, paths);
    assert!(
        output.status.success(),
        "kit {action} {paths:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result: Value = serde_json::from_slice(&output.stdout).expect("CLI result JSON");
    assert_eq!(result["ok"], true);
    result
}

fn artifact(dir: &Path, name: &str) -> Value {
    let path = dir.join(name);
    let bytes = fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    serde_json::from_slice(&bytes).unwrap_or_else(|error| panic!("parse {}: {error}", path.display()))
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap_or_else(|| panic!("expected number, got {value}"))
}

fn near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-8, "expected {expected}, got {actual}");
}

fn source_line<'a>(program: &'a str, part: &str) -> &'a str {
    let mut lines = program.split_inclusive('\n').filter(|line| {
        line.split_once(" = ").is_some_and(|(name, _)| name == part)
    });
    let source = lines.next().unwrap_or_else(|| panic!("missing source for {part}"));
    assert!(lines.next().is_none(), "duplicate source for {part}");
    source
}

fn assert_collision_witness(dir: &Path, opening_width: f64) {
    let witness = artifact(dir, "collision.json");
    assert_eq!(witness["units"], "m");
    assert_eq!(witness["check_kind"], "analytic");
    assert_eq!(witness["gameplay_validated"].as_bool(), Some(false));
    assert_eq!(witness["collider"]["part"], "gate_wall");

    let profile = witness["opening_profile_xz_m"].as_array().expect("opening profile");
    let half_opening = opening_width / 2.0;
    near(number(&profile.first().expect("left edge")[0]), -half_opening);
    near(number(&profile.last().expect("right edge")[0]), half_opening);

    let radius = number(&witness["capsule"]["radius_m"]);
    near(radius, 0.30);
    near(number(&witness["capsule"]["total_height_m"]), 1.80);
    let slab = &witness["collider"]["y_range_m"];
    let clear = &witness["checks"]["center_route"];
    let blocked = &witness["checks"]["blocked_route"];
    assert_eq!(clear["outcome"], "clear");
    assert_eq!(blocked["outcome"], "blocked");
    near(number(&clear["start_foot_xyz_m"][0]), 0.0);
    near(number(&clear["minimum_side_clearance_m"]), half_opening - radius);
    assert!(number(&clear["minimum_envelope_head_clearance_m"]) > 0.0);

    for route in [clear, blocked] {
        let from = &route["start_foot_xyz_m"];
        let to = &route["end_foot_xyz_m"];
        near(number(&from[0]), number(&to[0]));
        near(number(&from[2]), 0.0);
        near(number(&to[2]), 0.0);
        assert!(number(&from[1]) < number(&slab[0]) - radius);
        assert!(number(&to[1]) > number(&slab[1]) + radius);
    }
    let offset = number(&blocked["start_foot_xyz_m"][0]);
    assert!(offset > -half_opening && offset - radius < -half_opening);
    let hit = &blocked["overlap_point_xyz_m"];
    let hit_x = number(&hit[0]);
    assert!(hit_x > -2.4 && hit_x < -half_opening, "hit outside solid left jamb");
    assert!((hit_x - offset).abs() < radius, "hit outside capsule");
    near(number(&hit[1]), 0.0);
    near(number(&hit[2]), radius);
}

#[test]
fn published_plaza_revision_preserves_authored_and_protected_parts() {
    let fixture_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/asset-kit");
    let temp = TestDir::new();
    let before = temp.0.join("before");
    let after = temp.0.join("after");
    let built = kit_ok("build", &[&fixture_dir.join("plaza.json"), &before]);
    let revised = kit_ok("revise", &[&before, &fixture_dir.join("plaza-revised.json"), &after]);
    for (dir, published) in [(&before, &built), (&after, &revised)] {
        assert_eq!(published["status"], "published");
        let verified = kit_ok("verify", &[dir]);
        assert_eq!(verified["status"], "verified");
        assert_eq!(verified["kit_id"], published["kit_id"]);
        assert_eq!(verified["revision"], published["revision"]);
    }

    let compared = kit_ok("compare", &[&before, &after]);
    assert_eq!(compared["status"], "verified_revision");
    let revision = &compared["revision"];
    assert_eq!(*revision, revised["revision"]);
    assert_eq!(revision["previous_kit_id"], built["kit_id"]);
    assert_ne!(built["kit_id"], revised["kit_id"]);
    assert_eq!(revision["protected_parts_unchanged"], json!(PROTECTED.map(|(part, _)| part)));
    assert_eq!(revision["modified_parts"], json!(MODIFIED));

    let first_recipe = artifact(&before, "recipe.json");
    let revised_recipe = artifact(&after, "recipe.json");
    let before_width = number(&first_recipe["gate"]["opening_width"]);
    let after_width = number(&revised_recipe["gate"]["opening_width"]);
    near(before_width, 2.4);
    near(after_width, 2.88);
    near(after_width / before_width, 1.20);
    near(number(&revision["opening_width_before_m"]), before_width);
    near(number(&revision["opening_width_after_m"]), after_width);
    near(number(&first_recipe["crest_shift"]), 0.0);
    let mut allowed_recipe = first_recipe.clone();
    allowed_recipe["gate"]["opening_width"] = json!(2.88);
    allowed_recipe["crest_shift"] = json!(0.14);
    assert_eq!(revised_recipe, allowed_recipe);

    let first_manifest = artifact(&before, "manifest.json");
    let revised_manifest = artifact(&after, "manifest.json");
    assert_eq!(revised_manifest["predecessor_recipe"], first_recipe);
    let crest = &first_manifest["attachment"];
    let moved_crest = &revised_manifest["attachment"];
    let before_position = &crest["position_m"];
    let after_position = &moved_crest["position_m"];
    assert_eq!(crest["socket"], "gate.arch.crown");
    assert!(crest["local_design"].is_object());
    assert_eq!(revision["crest_local_design_preserved"], true);
    assert_eq!(revision["crest_position_before_m"], *before_position);
    assert_eq!(revision["crest_position_after_m"], *after_position);
    near(number(&before_position[0]), 0.0);
    near(number(&after_position[0]), 0.14);
    let mut allowed_attachment = crest.clone();
    allowed_attachment["position_m"] = after_position.clone();
    assert_eq!(moved_crest, &allowed_attachment);

    let digests = |manifest: &Value| manifest["part_source_digests_fnv1a64"].clone();
    let before_digests = digests(&first_manifest);
    let after_digests = digests(&revised_manifest);
    let first = before_digests.as_object().expect("before part digests");
    let second = after_digests.as_object().expect("after part digests");
    assert!(first.keys().eq(second.keys()), "revision changed the set of parts");
    let changed: Vec<&str> = first
        .iter()
        .filter_map(|(part, digest)| (second.get(part) != Some(digest)).then_some(part.as_str()))
        .collect();
    assert_eq!(changed, MODIFIED);
    let before_src = fs::read_to_string(before.join("scene.sculta")).expect("original scene source");
    let after_src = fs::read_to_string(after.join("scene.sculta")).expect("revised scene source");
    for (part, source_labels) in PROTECTED {
        let digest = before_digests[part].as_str().expect("protected part digest");
        assert_eq!(after_digests[part], digest, "changed digest for {part}");
        for label in source_labels {
            assert_eq!(
                source_line(&before_src, label).as_bytes(),
                source_line(&after_src, label).as_bytes(),
                "changed source for {label}"
            );
        }
    }
    assert_collision_witness(&before, before_width);
    assert_collision_witness(&after, after_width);

    let mut unsupported = revised_recipe;
    unsupported["gate"]["depth"] = json!(0.9);
    let unsupported_recipe = temp.0.join("unsupported.json");
    fs::write(
        &unsupported_recipe,
        serde_json::to_vec(&unsupported).expect("encode unsupported revision"),
    )
    .expect("write unsupported revision");
    let rejected = temp.0.join("rejected");
    let refusal = kit("revise", &[&before, &unsupported_recipe, &rejected]);
    assert_eq!(refusal.status.code(), Some(1));
    let error = String::from_utf8_lossy(&refusal.stderr);
    assert!(error.contains("revise supports only gate.opening_width and crest_shift"), "{error}");
    assert!(!rejected.exists(), "an unsupported revision must not publish files");
}
