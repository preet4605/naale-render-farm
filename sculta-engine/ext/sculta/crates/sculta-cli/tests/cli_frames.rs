use std::path::PathBuf;
use std::process::{Command, Output};

fn sculta(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sculta"))
        .args(args)
        .output()
        .expect("run sculta")
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sculta-cli-frames-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

const ANIM_SCRIPT: &str = "\
cube = box(1,1,1)
sun(dir=(0,0,-1))
camera(eye=(5,-5,3), target=(0,0,0))
key(node=\"cube\", t=0, pos=(0,0,0))
key(node=\"cube\", t=1, pos=(1,0,0))
";

#[test]
fn frames_writes_numbered_pngs_and_animates() {
    let dir = temp_dir("frames");
    let script = dir.join("anim.sculta");
    std::fs::write(&script, ANIM_SCRIPT).expect("write script");

    let out_pattern = dir.join("f.png");
    let out = sculta(&[
        "render",
        "--lit",
        "--size",
        "32",
        "--frames",
        "0..2",
        "--out",
        out_pattern.to_str().expect("utf8 path"),
        script.to_str().expect("utf8 path"),
    ]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    assert!(!out_pattern.exists(), "base f.png should not be created");
    let f0 = std::fs::read(dir.join("f_0000.png")).expect("read f_0000.png");
    let f1 = std::fs::read(dir.join("f_0001.png")).expect("read f_0001.png");
    let f2 = std::fs::read(dir.join("f_0002.png")).expect("read f_0002.png");
    assert!(!f0.is_empty());
    assert!(!f1.is_empty());
    assert_ne!(f0, f2, "frame 0 and frame 2 should differ as cube moves");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pipe_frames_writes_raw_rgb24_to_stdout() {
    let dir = temp_dir("pipe");
    let script = dir.join("anim.sculta");
    std::fs::write(&script, ANIM_SCRIPT).expect("write script");

    let out = sculta(&[
        "render",
        "--lit",
        "--pipe",
        "--frames",
        "0..1",
        "--size",
        "16",
        script.to_str().expect("utf8 path"),
    ]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.stdout.len(), 2 * 16 * 16 * 3);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pipe_without_lit_exits_2() {
    let dir = temp_dir("pipe-nolit");
    let script = dir.join("anim.sculta");
    std::fs::write(&script, ANIM_SCRIPT).expect("write script");

    let out = sculta(&["render", "--pipe", script.to_str().expect("utf8 path")]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("ERR: --frames/--fps/--pipe require --lit"),
        "unexpected stderr: {stderr}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn reversed_frame_range_exits_2() {
    let dir = temp_dir("bad-range");
    let script = dir.join("anim.sculta");
    std::fs::write(&script, ANIM_SCRIPT).expect("write script");
    let out_pattern = dir.join("f.png");

    let out = sculta(&[
        "render",
        "--lit",
        "--frames",
        "3..1",
        "--out",
        out_pattern.to_str().expect("utf8 path"),
        script.to_str().expect("utf8 path"),
    ]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("ERR: --frames expects A..B with 0<=A<=B and at most 10000 frames"),
        "unexpected stderr: {stderr}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn default_lit_render_without_frames_still_works() {
    let dir = temp_dir("default-lit");
    let script = dir.join("anim.sculta");
    std::fs::write(&script, ANIM_SCRIPT).expect("write script");
    let out_png = dir.join("x.png");

    let out = sculta(&[
        "render",
        "--lit",
        "--size",
        "16",
        "--out",
        out_png.to_str().expect("utf8 path"),
        script.to_str().expect("utf8 path"),
    ]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let bytes = std::fs::read(&out_png).expect("read x.png");
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

    let _ = std::fs::remove_dir_all(&dir);
}
