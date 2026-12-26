//! Exercise recoverable on-disk states through fresh `sculta kit build` processes.
//! The interruption is simulated deterministically with one local writer.

use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{self, Command, Output};

const ARTIFACTS: [&str; 6] = [
    "checkpoint.json",
    "collision.json",
    "manifest.json",
    "recipe.json",
    "scene.glb",
    "scene.sculta",
];

type Snapshot = BTreeMap<String, Vec<u8>>;

struct TestRoot(PathBuf);

impl TestRoot {
    fn new() -> Self {
        // The publisher requires a real path, including the test's temp parent.
        let parent = fs::canonicalize(std::env::temp_dir()).expect("resolve temp directory");
        for index in 0..128 {
            let dir = parent.join(format!("sculta-kit-recovery-{}-{index}", process::id()));
            match fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create {}: {error}", dir.display()),
            }
        }
        panic!("could not allocate an unused kit recovery test directory");
    }
}

impl Drop for TestRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn shipped_recipe() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/asset-kit/plaza.json")
}

fn run_build(recipe: &Path, dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sculta"))
        .args(["kit", "build"])
        .arg(recipe)
        .arg(dir)
        .output()
        .expect("launch sculta kit build")
}

fn build_ok(recipe: &Path, dir: &Path, status: &str) -> Value {
    let output = run_build(recipe, dir);
    assert!(
        output.status.success(),
        "sculta kit build {}: {}",
        dir.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    let reply: Value = serde_json::from_slice(&output.stdout).expect("parse CLI result");
    assert_eq!(reply["ok"].as_bool(), Some(true));
    assert_eq!(reply["status"].as_str(), Some(status));
    reply
}

fn seed_from(clean: &Path, destination: &Path, names: &[&str]) {
    fs::create_dir(destination).expect("create independent output directory");
    for name in names {
        fs::copy(clean.join(name), destination.join(name))
            .unwrap_or_else(|error| panic!("seed artifact {name}: {error}"));
    }
}

fn snapshot(dir: &Path) -> Snapshot {
    fs::read_dir(dir)
        .unwrap_or_else(|error| panic!("list {}: {error}", dir.display()))
        .map(|entry| {
            let entry = entry.expect("read artifact directory entry");
            assert!(
                entry.file_type().expect("inspect artifact type").is_file(),
                "expected regular file: {}",
                entry.path().display()
            );
            let name = entry.file_name().into_string().expect("UTF-8 artifact name");
            let path = entry.path();
            let bytes = fs::read(&path)
                .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
            (name, bytes)
        })
        .collect()
}

fn assert_contents(dir: &Path, expected: &Snapshot) {
    let actual = snapshot(dir);
    assert_eq!(
        actual.keys().collect::<Vec<_>>(),
        expected.keys().collect::<Vec<_>>(),
        "artifact names in {}",
        dir.display()
    );
    for (name, bytes) in expected {
        assert_eq!(
            actual[name].len(),
            bytes.len(),
            "different length for {}",
            dir.join(name).display()
        );
        assert!(
            actual[name] == *bytes,
            "different bytes for {}",
            dir.join(name).display()
        );
    }
}

fn tamper(dir: &Path, name: &str) {
    let path = dir.join(name);
    let mut bytes = fs::read(&path).expect("read artifact to tamper");
    // Preserve length to require an actual byte comparison.
    *bytes.first_mut().expect("nonempty artifact") ^= 1;
    fs::write(path, bytes).expect("write tampered artifact");
}

fn assert_refused_without_changes(recipe: &Path, dir: &Path, inconsistent: &str) {
    let before = snapshot(dir);
    let output = run_build(recipe, dir);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success()
            && stderr.contains("does not match requested bytes")
            && stderr.contains(inconsistent),
        "expected a refusal for {inconsistent} in {}, got {}: {stderr}",
        dir.display(),
        output.status
    );
    assert_contents(dir, &before);
}

#[test]
fn interrupted_kit_resumes_to_a_byte_identical_commit() {
    let root = TestRoot::new();
    let recipe = shipped_recipe();
    let clean = root.0.join("clean");
    let published = build_ok(&recipe, &clean, "published");
    let kit_id = published["kit_id"].as_str().expect("published kit id");
    let expected = snapshot(&clean);
    assert_eq!(
        expected.keys().map(String::as_str).collect::<Vec<_>>(),
        ARTIFACTS
    );

    // Model the cut after the first two artifacts were promoted, before the
    // checkpoint and other outputs were published.
    let incomplete = root.0.join("incomplete");
    let staged = ["recipe.json", "scene.sculta"];
    seed_from(&clean, &incomplete, &staged);
    assert_eq!(
        snapshot(&incomplete)
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        staged
    );

    let resumed = build_ok(&recipe, &incomplete, "resumed");
    assert_eq!(resumed["kit_id"].as_str(), Some(kit_id));
    assert_contents(&incomplete, &expected);

    let repeated = build_ok(&recipe, &incomplete, "unchanged");
    assert_eq!(repeated["kit_id"].as_str(), Some(kit_id));
    assert_contents(&incomplete, &expected);
}

#[test]
fn build_refuses_conflicting_committed_and_partial_kits() {
    let root = TestRoot::new();
    let recipe = shipped_recipe();
    let clean = root.0.join("clean");
    build_ok(&recipe, &clean, "published");

    let committed = root.0.join("tampered-committed");
    seed_from(&clean, &committed, &ARTIFACTS);
    tamper(&committed, "scene.glb");
    assert_refused_without_changes(&recipe, &committed, "scene.glb");

    let partial = root.0.join("conflicting-partial");
    seed_from(&clean, &partial, &["recipe.json", "manifest.json"]);
    // The conflict comes after several missing files in publication order.
    // A build that skips preflight could wrongly fill them before refusing.
    tamper(&partial, "manifest.json");
    assert_refused_without_changes(&recipe, &partial, "manifest.json");
}
