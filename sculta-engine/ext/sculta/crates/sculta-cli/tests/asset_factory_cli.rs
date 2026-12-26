//! Public native command contract. The independently authored process-kill
//! harness exercises real fault, mesh bytes, restart and external runtime data
//! in addition to these fast non-rendering integration checks.
#![cfg(all(target_os = "linux", target_env = "gnu"))]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static SERIAL: AtomicUsize = AtomicUsize::new(0);

struct Sandbox(PathBuf);
impl Sandbox {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "sculta-asset-factory-cli-{}-{}",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).expect("fresh CLI sandbox");
        Self(path)
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sculta"))
        .arg("asset-factory")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("launch shipped CLI binary")
}

fn success(out: Output) -> Value {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("machine-readable factory results")
}

#[test]
fn public_entrypoint_initializes_and_blocks_unapproved_export() {
    let tmp = Sandbox::new();
    let d = &tmp.0;
    success(run(d, &["init", "job", "fault"]));
    let inspect = success(run(d, &["inspect", "job"]));
    assert_eq!(
        inspect["queue"],
        serde_json::json!(["corner-wall", "floor-tile", "curved-stair"])
    );
    assert_eq!(
        inspect["assets"]["curved-stair"]["recipe"]["settings"]["rises_m"][3],
        0.24
    );
    assert_eq!(
        inspect["assets"]["curved-stair"]["recipe"]["settings"]["rises_m"][4],
        0.06
    );
    assert_eq!(inspect["assets"]["corner-wall"]["status"], "pending");
    let old_state = std::fs::read(d.join("job/state.json")).unwrap();
    assert!(!run(d, &["export", "job", "kit"]).status.success());
    assert!(!run(d, &["init", "job", "demo"]).status.success());
    assert!(!d.join("kit").exists());
    assert_eq!(std::fs::read(d.join("job/state.json")).unwrap(), old_state);
}

#[test]
fn rejects_bad_profile_and_missing_or_unsealed_job() {
    let tmp = Sandbox::new();
    let d = &tmp.0;
    assert!(!run(d, &["init", "lie", "not-a-fixture"]).status.success());
    assert!(!d.join("lie").exists());
    assert!(!run(d, &["resume", "missing"]).status.success());
    std::fs::create_dir(d.join("unsealed")).unwrap();
    assert!(!run(d, &["inspect", "unsealed"]).status.success());
    assert!(!run(d, &["export", "unsealed", "kit"]).status.success());
    assert!(!d.join("kit").exists());
}
