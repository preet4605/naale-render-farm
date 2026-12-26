//! Customer-facing animation CLI contracts. Render only two tiny frames, not two full takes.
use serde_json::{json, Value};
use std::{
    env, fs,
    io::ErrorKind,
    path::PathBuf,
    process::{self, Command, Output},
    sync::atomic::{AtomicU64, Ordering},
};

struct Run(PathBuf);
impl Run {
    fn new() -> Self {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        let root = env::temp_dir();
        loop {
            let n = SERIAL.fetch_add(1, Ordering::Relaxed);
            let path = root.join(format!("sculta-animation-test-{}-{n}", process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("create test directory {}: {e}", path.display()),
            }
        }
    }
    fn cli(&self, subcommand: &str, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sculta"))
            .current_dir(&self.0)
            .arg(subcommand)
            .args(args)
            .output()
            .expect("start built sculta binary")
    }
    fn json(&self, cmd: &str, args: &[&str]) -> Value {
        let out = self.cli(cmd, args);
        assert!(
            out.status.success(),
            "{cmd} {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).expect("native JSON stdout")
    }
    fn anim(&self, args: &[&str]) -> Value {
        self.json("animation", args)
    }
    fn reject(&self, args: &[&str], reason: &str) {
        let out = self.cli("animation", args);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success() && err.contains(reason),
            "{args:?}: {:?} {err}",
            out.status
        );
    }
    fn read(&self, name: &str) -> Vec<u8> {
        fs::read(self.0.join(name)).expect("read test artifact")
    }
    fn write(&self, name: &str, bytes: &[u8]) {
        fs::write(self.0.join(name), bytes).expect("write test artifact");
    }
    fn init(&self) -> Value {
        self.anim(&["init", "--builder", "A06", "--out", "base.json"])
    }
    fn retake(&self) -> Value {
        self.anim(&retake("1", "8", "draft.json"))
    }
}
impl Drop for Run {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn retake<'a>(rev: &'a str, delay: &'a str, out: &'a str) -> [&'a str; 8] {
    [
        "retake",
        "base.json",
        "--expect",
        rev,
        "--delay-release",
        delay,
        "--out",
        out,
    ]
}
fn render(through: &str) -> [&str; 12] {
    [
        "render",
        "base.json",
        "--out",
        "media",
        "--width",
        "96",
        "--height",
        "64",
        "--jobs",
        "1",
        "--through",
        through,
    ]
}
const COMPARE: [&str; 5] = ["compare", "base.json", "draft.json", "--delay-release", "8"];

#[test]
fn editable_eight_frame_retake_preserves_the_ending_and_feet() {
    let r = Run::new();
    assert_eq!(r.init()["revision"], 1);
    let original = r.read("base.json");
    let base: Value = serde_json::from_slice(&original).expect("base JSON on disk");
    let inspected = r.anim(&["inspect", "base.json"]);
    assert_eq!(inspected["project"], base);
    let edit = r.retake();
    assert_eq!(edit["approved_state_changed"], false);
    assert_eq!(edit["parent_revision"], 1);
    let mut expected = base.clone();
    expected["revision"] = json!(2);
    expected["beats"]["release"] = json!(114);
    let release_cue = expected["audio"]
        .as_array()
        .expect("cues")
        .iter()
        .position(|cue| cue["id"] == "release")
        .expect("release cue");
    expected["audio"][release_cue]["frame"] = json!(114);
    let draft: Value = serde_json::from_slice(&r.read("draft.json")).expect("draft JSON on disk");
    assert_eq!(
        draft, expected,
        "actual source delta must not include any other edits"
    );
    assert_eq!(r.read("base.json"), original);
    let report = r.anim(&COMPARE);
    assert_eq!(report["independent_playback_required"], true);
    assert_eq!(report["diff"], edit["field_changes"]);
    let diff = report["diff"].as_array().expect("leaf diff");
    assert_eq!(diff.len(), 3);
    for (path, before, after) in [
        ("/revision".into(), 1, 2),
        ("/beats/release".into(), 106, 114),
        (format!("/audio/{release_cue}/frame"), 106, 114),
    ] {
        assert!(
            diff.contains(&json!({"path":path,"before":before,"after":after})),
            "{diff:?}"
        );
    }
    // Sample halfway through the same moving recovery. Only the absolute frame and its
    // authored camera may differ: the retake adds a hold, not faster hand/key motion.
    let pose = |take: &str, frame: &str, out: &str| {
        let mut report = r.anim(&["scene", take, "--frame", frame, "--out", out]);
        let mut native = report["frame"].take();
        let fields = native.as_object_mut().expect("native scene proof");
        assert!(fields.remove("frame").is_some() && fields.remove("camera").is_some());
        native
    };
    assert_eq!(
        pose("base.json", "119", "a.sculta"),
        pose("draft.json", "127", "b.sculta")
    );
    let motion = &report["motion"];
    assert_eq!(motion["ending_interval"], json!([156, 192]));
    assert_eq!(motion["locked_pose_samples"], 155); // 0..106 and 143..192
    assert!(
        motion["changed_pose_samples"]
            .as_u64()
            .expect("changed poses")
            >= 8
    );
    for (take, shared) in [("base", 31), ("draft", 39)] {
        assert_eq!(motion[take]["feet_stationary"], true);
        assert_eq!(motion[take]["shared_grip_frames"], shared);
        assert!(
            motion[take]["held_contact_p95_m"]
                .as_f64()
                .expect("measured grip distance")
                <= 0.01
        );
    }
}

#[test]
fn stale_impossible_and_guarded_output_requests_leave_the_source_intact() {
    let r = Run::new();
    r.init();
    let original = r.read("base.json");
    let limit = r.anim(&retake("1", "11", "last-fitting.json"));
    assert_eq!(limit["take"]["revision"], 2); // release 117 + 26 moving frames = rejoin 143.
    for (rev, delay, err) in [
        ("2", "8", "E_STALE_REVISION"),
        ("1", "12", "E_RETAKE_WINDOW"), // release is before rejoin, but recovery no longer fits.
        ("1", "37", "E_RETAKE_WINDOW"),
        ("1", "38", "E_RETAKE_WINDOW"),
    ] {
        r.reject(&retake(rev, delay, "failed.json"), err);
        assert!(!r.0.join("failed.json").exists());
    }
    r.retake();
    let draft = r.read("draft.json");
    let mut stale = retake("1", "8", "failed.json");
    stale[1] = "draft.json"; // Concurrent client's base revision is older than the latest draft.
    r.reject(&stale, "E_STALE_REVISION");
    assert!(!r.0.join("failed.json").exists());
    assert_eq!(r.read("draft.json"), draft);
    r.reject(&retake("1", "8", "base.json"), "E_OUTPUT_EXISTS");
    r.write("occupied.json", b"existing take\n");
    r.reject(&retake("1", "8", "occupied.json"), "E_OUTPUT_EXISTS");
    assert_eq!(r.read("occupied.json"), b"existing take\n");
    assert_eq!(r.read("base.json"), original);
}

#[test]
fn locked_camera_and_unknown_or_duplicate_inputs_are_not_silently_accepted() {
    let r = Run::new();
    r.init();
    r.retake();
    let mut drift: Value = serde_json::from_slice(&r.read("draft.json")).expect("draft");
    drift["shots"][1]["fov"] = json!(51.0); // Valid camera, unauthorized retake change.
    r.write(
        "draft.json",
        &serde_json::to_vec(&drift).expect("write camera variant"),
    );
    r.anim(&["inspect", "draft.json"]);
    r.reject(&COMPARE, "E_SCOPE_LOCK /shots/1/fov");
    let raw = String::from_utf8(r.read("base.json")).expect("JSON text");
    for (extra, msg) in [
        (r#""ignored":1,"#, "unknown field"),
        (r#""schema":1,"#, "duplicate field"),
    ] {
        // Construct duplicate keys in raw text. Round-tripping via Value would erase them.
        r.write(
            "bad.json",
            raw.replacen('{', &format!("{{{extra}"), 1).as_bytes(),
        );
        r.reject(&["inspect", "bad.json"], msg);
    }
    for key in ["--unknown", "--delay-release"] {
        let mut args = retake("1", "8", "failed.json").to_vec();
        args.extend([key, "999"]);
        r.reject(
            &args,
            if key == "--unknown" {
                "unrecognized flag"
            } else {
                "repeated flag"
            },
        );
    }
    assert!(!r.0.join("failed.json").exists());
}

#[test]
fn emitted_scene_is_renderable_and_partial_resume_rejects_an_altered_png() {
    let r = Run::new();
    r.init();
    let sample = r.anim(&[
        "scene",
        "base.json",
        "--frame",
        "0",
        "--out",
        "frame.sculta",
    ]);
    assert_eq!(sample["frame"]["frame"], 0);
    assert_eq!(sample["frame"]["shot"], "wide_offer");
    assert_eq!(sample["frame"]["phase"], "donor");
    let native = r.json(
        "render",
        &[
            "--no-fs",
            "--strict",
            "--scene",
            "--json",
            "--lit",
            "--aa",
            "1",
            "--width",
            "96",
            "--height",
            "64",
            "--out",
            "standalone.png",
            "frame.sculta",
        ],
    );
    assert_eq!(native["ok"], true);
    let p = r.anim(&render("0"));
    assert_eq!(p["status"], "partial_not_approved");
    assert_eq!(
        (p["verified_frames"].as_u64(), p["reused"].as_u64()),
        (Some(1), Some(0))
    );
    assert_eq!(p["audio_finalized"], false);
    assert!(!r.0.join("media/frames/f00001.png").exists());
    let frame = "media/frames/f00000.png";
    let before = r.read(frame);
    let decode = |png: &[u8]| sculta_tex::png::decode_png(png, 96 * 64).expect("decode native PNG");
    let mut pixels = decode(&before);
    assert_eq!((pixels.width, pixels.height), (96, 64));
    assert!(
        pixels
            .data
            .chunks_exact(4)
            .any(|px| px[..3] != pixels.data[..3]),
        "blank native frame"
    );
    assert_eq!(
        pixels,
        decode(&r.read("standalone.png")),
        "saved source must independently reproduce sequence pixels"
    );
    let resume = r.anim(&render("1"));
    assert_eq!(
        (
            resume["verified_frames"].as_u64(),
            resume["reused"].as_u64()
        ),
        (Some(2), Some(1))
    );
    assert_eq!(r.read(frame), before);
    assert_eq!(decode(&r.read("media/frames/f00001.png")).width, 96);
    assert!(!r.0.join("media/render.json").exists() && !r.0.join("media/audio.wav").exists());
    pixels.data[0] ^= 0xff; // Still a fully decodable PNG of the expected dimensions.
    let changed =
        sculta_tex::png_encode::encode_png_rgba8(96, 64, &pixels.data).expect("encode changed PNG");
    r.write(frame, &changed);
    r.reject(&render("2"), "E_CACHE_CHANGED frame 0");
    assert_eq!(
        r.read(frame),
        changed,
        "refuse, do not overwrite the changed artifact"
    );
    assert!(!r.0.join("media/frames/f00002.png").exists());
}

#[test]
fn resume_rejects_cross_take_frame_pairs_and_changed_native_camera_metadata() {
    let r = Run::new();
    r.init();
    r.retake();
    let take_a = render("0");
    let mut take_b = render("0");
    take_b[1] = "draft.json";
    take_b[3] = "draft-media";
    r.anim(&take_a);
    r.anim(&take_b);
    let image_a = "media/frames/f00000.png";
    let meta_a = "media/frames/f00000.json";
    let image_b = "draft-media/frames/f00000.png";
    let meta_b = "draft-media/frames/f00000.json";
    let pic = r.read(image_a);
    let record = r.read(meta_a);
    // Frame 0 is intentionally identical, so a pixel-only cache check cannot distinguish these takes.
    assert_eq!(pic, r.read(image_b));
    r.write(image_b, &pic);
    r.write(meta_b, &record);
    let b = r.cli("animation", &take_b);
    assert_eq!(r.read(meta_b), record, "leave the copied pair untouched");
    assert_eq!(r.read(image_b), pic);

    // Exercise the second refusal even if the first erroneously accepts the copied pair.
    let mut forged: Value = serde_json::from_slice(&record).expect("frame metadata");
    let before = forged["camera"]["eye"][0]
        .as_f64()
        .expect("evaluated camera eye");
    forged["camera"]["eye"][0] = json!(before + 0.125);
    let altered = serde_json::to_vec_pretty(&forged).expect("camera record");
    r.write(meta_a, &altered);
    let a = r.cli("animation", &take_a);
    assert_eq!(r.read(meta_a), altered, "do not replace disputed evidence");
    assert_eq!(r.read(image_a), pic);
    let rejected = |reply: &Output| {
        !reply.status.success()
            && String::from_utf8_lossy(&reply.stderr).contains("E_CACHE_CHANGED frame 0")
    };
    assert!(
        rejected(&b) && rejected(&a),
        "copied pair: {} / {}; changed camera: {} / {}",
        b.status,
        String::from_utf8_lossy(&b.stderr),
        a.status,
        String::from_utf8_lossy(&a.stderr)
    );
}
