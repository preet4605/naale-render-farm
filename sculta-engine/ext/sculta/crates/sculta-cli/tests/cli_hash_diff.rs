use std::path::PathBuf;
use std::process::{Command, Output};

fn sculta(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sculta"))
        .args(args)
        .output()
        .expect("run sculta")
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sculta-cli-hash-diff-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn is_valid_fnv1a64_line(line: &str) -> bool {
    let Some(hex) = line.strip_prefix("fnv1a64:") else {
        return false;
    };
    hex.len() == 16 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[test]
fn hash_is_deterministic_and_differs_for_distinct_scripts() {
    let dir = temp_dir("hash");
    let a = dir.join("a.sculta");
    let b = dir.join("b.sculta");
    std::fs::write(&a, "a = box(1, 1, 1)\n").unwrap();
    std::fs::write(&b, "a = box(2, 1, 1)\n").unwrap();

    let out1 = sculta(&["hash", a.to_str().unwrap()]);
    assert!(out1.status.success(), "{}", String::from_utf8_lossy(&out1.stderr));
    let h1 = String::from_utf8_lossy(&out1.stdout).trim().to_string();
    assert!(is_valid_fnv1a64_line(&h1), "unexpected hash: {h1}");

    let out2 = sculta(&["hash", a.to_str().unwrap()]);
    assert!(out2.status.success());
    let h2 = String::from_utf8_lossy(&out2.stdout).trim().to_string();
    assert_eq!(h1, h2);

    let out3 = sculta(&["hash", b.to_str().unwrap()]);
    assert!(out3.status.success());
    let h3 = String::from_utf8_lossy(&out3.stdout).trim().to_string();
    assert!(is_valid_fnv1a64_line(&h3), "unexpected hash: {h3}");
    assert_ne!(h1, h3);

    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn diff_reports_added_identical_and_missing_files() {
    let dir = temp_dir("diff");
    let a = dir.join("a.sculta");
    let b = dir.join("b.sculta");
    let missing = dir.join("does_not_exist.sculta");
    std::fs::write(&a, "a = box(1,1,1)\n").unwrap();
    std::fs::write(&b, "a = box(1,1,1)\nb = box(2,2,2)\n").unwrap();

    let diff_add = sculta(&["diff", a.to_str().unwrap(), b.to_str().unwrap()]);
    assert_eq!(diff_add.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&diff_add.stdout);
    assert!(
        stdout.lines().any(|l| l.starts_with("+b")),
        "expected line starting with +b, got: {stdout}"
    );

    let diff_same = sculta(&["diff", a.to_str().unwrap(), a.to_str().unwrap()]);
    assert_eq!(diff_same.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&diff_same.stdout).trim(), "no differences");

    let diff_json = sculta(&["diff", "--json", a.to_str().unwrap(), b.to_str().unwrap()]);
    assert_eq!(diff_json.status.code(), Some(0));
    let parsed: serde_json::Value = serde_json::from_slice(&diff_json.stdout).unwrap();
    assert_eq!(parsed["ok"], true);
    assert!(parsed["diff"].as_array().is_some_and(|arr| !arr.is_empty()));

    let diff_missing = sculta(&["diff", a.to_str().unwrap(), missing.to_str().unwrap()]);
    assert_eq!(diff_missing.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&diff_missing.stderr);
    assert!(stderr.starts_with("ERR:"), "unexpected stderr: {stderr}");

    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn inspect_reports_glb_summary_for_lights_and_camera() {
    let dir = temp_dir("inspect");
    let script = dir.join("lit.sculta");
    let glb = dir.join("lit.glb");
    std::fs::write(
        &script,
        "a = box(1,1,1)\nsun(dir=(0,0,-1))\ncamera(eye=(5,5,5), target=(0,0,0))\n",
    )
    .unwrap();

    let export = sculta(&[
        "eval",
        "--scene",
        "-o",
        glb.to_str().unwrap(),
        script.to_str().unwrap(),
    ]);
    assert!(export.status.success(), "{}", String::from_utf8_lossy(&export.stderr));

    let inspect_json = sculta(&["inspect", "--json", glb.to_str().unwrap()]);
    assert!(inspect_json.status.success(), "{}", String::from_utf8_lossy(&inspect_json.stderr));
    let report: serde_json::Value = serde_json::from_slice(&inspect_json.stdout).unwrap();
    assert_eq!(report["summary"]["lights"], 1, "{report}");
    assert_eq!(report["summary"]["cameras"], 1, "{report}");

    let inspect_text = sculta(&["inspect", glb.to_str().unwrap()]);
    assert!(inspect_text.status.success());
    let text = String::from_utf8_lossy(&inspect_text.stdout);
    assert!(text.contains("scene:") && text.contains("1 lights") && text.contains("1 cameras"), "{text}");

    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn help_and_unknown_flags_for_hash_and_diff() {
    for (cmd, expected) in [("hash", "[file|-]"), ("diff", "<a.sculta> <b.sculta>")] {
        let help = sculta(&[cmd, "--help"]);
        assert_eq!(help.status.code(), Some(0));
        let stdout = String::from_utf8_lossy(&help.stdout);
        assert!(stdout.contains(&format!("sculta {cmd} ")) && stdout.contains(expected), "{stdout}");

        let bad = sculta(&[cmd, "--bogus-flag"]);
        assert_eq!(bad.status.code(), Some(2));
        let stderr = String::from_utf8_lossy(&bad.stderr);
        assert!(stderr.starts_with("ERR: unknown flag"), "{stderr}");
    }
}
