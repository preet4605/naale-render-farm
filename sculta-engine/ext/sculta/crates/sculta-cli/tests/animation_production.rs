//! Native CLI integration, without rendering the entire feature in `cargo test`.
use serde_json::{json, Value};
use std::{
    env, fs,
    io::ErrorKind,
    path::PathBuf,
    process::{self, Command, Output},
    sync::atomic::{AtomicU32, Ordering},
};

const FPS: usize = 24;
const FRAMES: usize = 516;
const RATE: usize = 48_000;
const SAMPLES_PER_FRAME: usize = RATE / FPS;
const RELEASE: usize = 250;
const DELAY: usize = 8;
const REJOIN: usize = 287;

struct Run(PathBuf);
impl Run {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let root = env::temp_dir();
        loop {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = root.join(format!("sculta-production-test-{}-{n}", process::id()));
            match fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("create {}: {e}", dir.display()),
            }
        }
    }
    fn call(&self, prefix: &[&str], args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sculta"))
            .current_dir(&self.0)
            .args(prefix)
            .args(args)
            .output()
            .expect("start native sculta")
    }
    fn json(&self, prefix: &[&str], args: &[&str]) -> Value {
        let out = self.call(prefix, args);
        assert!(
            out.status.success(),
            "{prefix:?} {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).expect("native CLI JSON")
    }
    fn prod(&self, args: &[&str]) -> Value {
        self.json(&["animation", "production"], args)
    }
    fn reject(&self, args: &[&str], reason: &str) {
        let out = self.call(&["animation", "production"], args);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success() && err.contains(reason),
            "{args:?}: {:?} {err}",
            out.status
        );
    }
    fn read(&self, path: &str) -> Vec<u8> {
        fs::read(self.0.join(path)).unwrap_or_else(|e| panic!("read {path}: {e}"))
    }
    fn value(&self, path: &str) -> Value {
        serde_json::from_slice(&self.read(path)).expect("JSON artifact")
    }
    fn write(&self, path: &str, bytes: &[u8]) {
        fs::write(self.0.join(path), bytes).unwrap_or_else(|e| panic!("write {path}: {e}"));
    }
    fn write_json(&self, path: &str, value: &Value) {
        self.write(path, &serde_json::to_vec(value).expect("fixture JSON"));
    }
    fn absent(&self, path: &str) {
        assert!(!self.0.join(path).exists(), "unexpected output: {path}");
    }
    fn init(&self) {
        assert_eq!(
            self.prod(&[
                "init",
                "--author",
                "native regression",
                "--out",
                "base.json"
            ])["revision"],
            1
        );
    }
    fn retake(&self) -> Value {
        self.prod(&[
            "retake",
            "base.json",
            "--expect",
            "1",
            "--delay-release",
            "8",
            "--out",
            "draft.json",
        ])
    }
    fn scene(&self, take: &str, n: usize) -> (String, Value) {
        let src = format!("{take}-{n}.sculta");
        let mut v = self.prod(&["scene", take, "--frame", &n.to_string(), "--out", &src]);
        assert_eq!(v["status"], "native_frame_sample");
        assert_eq!(v["frame"]["frame"], n);
        (src, v["frame"].take())
    }
    fn parts(&self, src: &str) -> Value {
        let mut v = self.json(&["eval"], &["--no-fs", "--strict", "--json", src]);
        assert_eq!(v["ok"], true);
        v["parts"].take()
    }
}
impl Drop for Run {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn u(v: &Value) -> usize {
    usize::try_from(v.as_u64().expect("integer report field")).expect("within usize")
}
fn f(v: &Value) -> f64 {
    v.as_f64()
        .unwrap_or_else(|| panic!("expected a numerical report field: {v}"))
}

#[test]
fn production_retake_changes_only_release_and_revision_and_accepts_the_editor_request() {
    let r = Run::new();
    r.init();
    let original = r.read("base.json");
    let p = r.value("base.json");
    assert_eq!((u(&p["fps"]), u(&p["frame_count"])), (FPS, FRAMES));
    assert_eq!(p["release_frame"], RELEASE);
    let inspected = r.prod(&["inspect", "base.json"]);
    assert_eq!(inspected["project"], p);
    let cameras = inspected["world_camera_report"]
        .as_array()
        .expect("shot report");
    assert_eq!(cameras.len(), 3);
    for (i, (name, family, start, end)) in [
        ("approach", "follow", 0, 144),
        ("handoff", "dolly", 144, 336),
        ("departure", "crane", 336, 516),
    ]
    .into_iter()
    .enumerate()
    {
        let shot = &p["shots"][i];
        assert_eq!(shot["id"], name);
        assert_eq!((u(&shot["start"]), u(&shot["end"])), (start, end));
        let camera = &cameras[i];
        assert_eq!(camera["family"], family);
        assert_eq!(camera["start_view"]["eye"], shot["path"]["eye"]);
        assert_eq!(camera["end_view"]["eye"], shot["path"]["end_eye"]);
        assert!(
            f(&camera["world_path_m"]) > 0.12,
            "real camera move required: {name}"
        );
    }
    let retake = r.retake();
    assert_eq!(retake["status"], "retake_draft_not_approved");
    let mut expected = p;
    expected["revision"] = json!(2);
    expected["release_frame"] = json!(RELEASE + DELAY);
    assert_eq!(r.value("draft.json"), expected);
    assert_eq!(r.read("base.json"), original);
    let compare = r.prod(&["compare", "base.json", "draft.json", "--delay-release", "8"]);
    assert_eq!(compare, retake["retake"]);
    assert_eq!(compare["pinned_cuts"], json!([144, 336]));
    assert_eq!(compare["release_frames"], json!([RELEASE, RELEASE + DELAY]));
    assert_eq!(compare["linked_foley_frames"], compare["release_frames"]);
    assert_eq!(compare["edit_window_half_open"], json!([RELEASE, REJOIN]));
    assert_eq!(
        compare["unchanged_pose_frames"],
        FRAMES - (REJOIN - RELEASE)
    );
    assert!(u(&compare["affected_pose_frames"]) >= DELAY);

    // Exercise the same request shape exported by the studio's offline editor.
    // Production schema is available without a finalized (516-frame) media packet.
    let request = r.prod(&["schema"])["retake_request"].clone();
    assert_eq!(
        request,
        json!({"scope":"handoff.release","expected_revision":1,"delay_frames":DELAY})
    );
    r.write_json("editor-request.json", &request);
    let applied = r.prod(&[
        "apply",
        "base.json",
        "editor-request.json",
        "--out",
        "from-editor.json",
    ]);
    assert_eq!(applied["status"], "retake_draft_not_approved");
    assert_eq!(r.read("from-editor.json"), r.read("draft.json"));
}

#[test]
fn stale_invalid_and_out_of_scope_drafts_cannot_publish() {
    let r = Run::new();
    r.init();
    r.retake();
    let bytes = r.read("draft.json");
    let apply = [
        "apply",
        "draft.json",
        "request.json",
        "--out",
        "refused.json",
    ];
    r.write_json(
        "request.json",
        &json!({"scope":"handoff.release","expected_revision":1,"delay_frames":8}),
    );
    r.reject(&apply, "E_STALE_REVISION");
    r.write_json(
        "request.json",
        &json!({"scope":"camera.fov","expected_revision":2,"delay_frames":1}),
    );
    r.reject(&apply, "E_SCOPE_LOCK");
    r.write(
        "request.json",
        br#"{"scope":"handoff.release","expected_revision":2,"delay_frames":1,"delay_frames":2}"#,
    );
    r.reject(&apply, "E_REQUEST_JSON");
    r.reject(
        &[
            "retake",
            "base.json",
            "--expect",
            "1",
            "--delay-release",
            "12",
            "--out",
            "refused.json",
        ],
        "E_RETAKE_WINDOW",
    );
    r.absent("refused.json");
    r.reject(
        &[
            "retake",
            "base.json",
            "--expect",
            "1",
            "--delay-release",
            "11",
            "--out",
            "draft.json",
        ],
        "E_OUTPUT_EXISTS",
    );
    assert_eq!(r.read("draft.json"), bytes);
    let compare = [
        "compare",
        "base.json",
        "tampered.json",
        "--delay-release",
        "8",
    ];
    for (path, replacement) in [
        ("/shots/1/path/fov", json!(46.)),
        ("/lighting/ambient", json!(0.79)),
        ("/dialogue/1/at", json!(348)),
    ] {
        let mut v = r.value("draft.json");
        *v.pointer_mut(path).expect("closed project fields") = replacement;
        r.write_json("tampered.json", &v);
        assert_eq!(
            r.prod(&["inspect", "tampered.json"])["status"],
            "valid_not_approved"
        );
        r.reject(&compare, "E_SCOPE_LOCK");
    }
}

fn vector(v: &Value) -> [f64; 3] {
    std::array::from_fn(|i| f(&v[i]))
}
fn diff(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| a[i] * b[i]).sum()
}
fn unit(v: [f64; 3]) -> [f64; 3] {
    v.map(|x| x / dot(v, v).sqrt())
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| a[(i + 1) % 3] * b[(i + 2) % 3] - a[(i + 2) % 3] * b[(i + 1) % 3])
}
fn in_shot(frame: &Value, point: &Value) -> bool {
    let camera = &frame["camera_world_y_up"];
    let eye = vector(&camera["eye"]);
    let forward = unit(diff(vector(&camera["target"]), eye));
    let right = unit(cross(forward, [0., 1., 0.]));
    let up = cross(right, forward);
    let pos = diff(vector(point), eye);
    let h = dot(pos, forward) * (f(&camera["fov"]).to_radians() / 2.).tan();
    h > 0. && dot(pos, up).abs() < h && dot(pos, right).abs() < h * (16. / 9.)
}

#[test]
fn native_camera_cuts_keep_the_pose_and_the_supporting_sole_does_not_slide() {
    let r = Run::new();
    r.init();
    for (cut, before, after) in [(144, "approach", "handoff"), (336, "handoff", "departure")] {
        let (_, a) = r.scene("base.json", cut - 1);
        let (_, b) = r.scene("base.json", cut);
        assert_eq!(a["shot"], before);
        assert_eq!(b["shot"], after);
        assert_ne!(
            a["native_camera_z_up"]["eye"],
            b["native_camera_z_up"]["eye"]
        );
        for field in [
            "key_owner",
            "key_bow_world_m",
            "donor_grip_world_m",
            "receiver_grip_world_m",
            "courier_head_world_m",
            "courier_pelvis_world_m",
            "courier_ankles_world_m",
            "courier_foot_heading",
            "planted",
        ] {
            assert_eq!(a[field], b[field], "pose jump at f{cut}: {field}");
        }
        for frame in [&a, &b] {
            let [x, y, z] = vector(&frame["camera_world_y_up"]["eye"]);
            let actual = vector(&frame["native_camera_z_up"]["eye"]);
            assert!(actual
                .into_iter()
                .zip([x, -z, y])
                .all(|(a, b)| (a - b).abs() < 2e-5));
            assert!(
                in_shot(frame, &frame["courier_head_world_m"]),
                "courier lost at cut {cut}"
            );
            assert!(
                in_shot(frame, &frame["key_bow_world_m"]),
                "key lost at cut {cut}"
            );
        }
    }
    let (start, hold) = r.scene("base.json", 12);
    let (mid, swing) = r.scene("base.json", 19);
    let (_, land) = r.scene("base.json", 26);
    assert_eq!(hold["planted"], json!([true, true]));
    assert_eq!(swing["planted"], json!([false, true]));
    assert_eq!(land["touchdown"], json!([true, false]));
    assert_eq!(
        hold["courier_ankles_world_m"][1],
        swing["courier_ankles_world_m"][1]
    );
    let lift = f(&swing["courier_ankles_world_m"][0][1]) - f(&hold["courier_ankles_world_m"][0][1]);
    assert!(lift > 0.09);
    let a = r.parts(&start);
    let b = r.parts(&mid);
    let sole_l = "receiver_l_foot_boot_sole";
    let sole_r = "receiver_r_foot_boot_sole";
    for name in [
        "room_terrazzo",
        "key_open_bow",
        "donor_eye_0",
        "donor_eye_1",
        "receiver_eye_0",
        "receiver_eye_1",
        sole_l,
        sole_r,
    ] {
        assert_eq!(
            a[name]["watertight"], true,
            "missing/invalid native solid {name}"
        );
    }
    assert_eq!(a[sole_r]["bbox_min"], b[sole_r]["bbox_min"]);
    assert_eq!(a[sole_r]["bbox_max"], b[sole_r]["bbox_max"]);
    let z = |parts: &Value, part| f(&parts[part]["bbox_min"][2]);
    assert!(
        (z(&b, sole_l) - z(&a, sole_l) - lift).abs() < 2e-4,
        "renderable sole ignored airborne ankle"
    );
    assert!((z(&a, sole_r) - f(&a["room_terrazzo"]["bbox_max"][2])).abs() < 0.002);
    r.reject(
        &[
            "scene",
            "base.json",
            "--frame",
            "516",
            "--out",
            "invalid.sculta",
        ],
        "E_FRAME",
    );
    r.absent("invalid.sculta");
}

fn pcm(wav: &[u8], channels: usize) -> &[u8] {
    let word = |i: usize| usize::from(u16::from_le_bytes([wav[i], wav[i + 1]]));
    let long = |i: usize| u32::from_le_bytes([wav[i], wav[i + 1], wav[i + 2], wav[i + 3]]) as usize;
    assert_eq!(&wav[..4], b"RIFF");
    assert_eq!(long(4) + 8, wav.len());
    assert_eq!(&wav[8..16], b"WAVEfmt ");
    assert_eq!((long(16), word(20), word(22)), (16, 1, channels));
    assert_eq!(
        (long(24), long(28), word(32), word(34)),
        (RATE, RATE * channels * 2, channels * 2, 16)
    );
    assert_eq!(&wav[36..40], b"data");
    assert_eq!(long(40), wav.len() - 44);
    &wav[44..]
}
fn cue<'a>(sheet: &'a Value, id: &str) -> &'a Value {
    sheet["cues"]
        .as_array()
        .expect("cue sheet")
        .iter()
        .find(|c| c["id"] == id)
        .unwrap_or_else(|| panic!("missing cue {id}"))
}
fn window(c: &Value) -> (usize, usize) {
    (u(&c["onset_sample"]), u(&c["end_sample_exclusive"]))
}
fn sample(pcm: &[u8], index: usize) -> i32 {
    let i = index * 2;
    i32::from(i16::from_le_bytes([pcm[i], pcm[i + 1]]))
}

#[test]
fn native_pcm_locks_unrelated_foley_and_aligns_actual_voice_with_visemes() {
    let r = Run::new();
    r.init();
    r.retake();
    let mut mute = r.value("base.json");
    mute["dialogue"] = json!([]);
    r.write_json("no-voice.json", &mute);
    for (project, dir) in [
        ("base.json", "a"),
        ("draft.json", "b"),
        ("no-voice.json", "m"),
    ] {
        let result = r.prod(&["audio", project, "--out", dir]);
        assert_eq!(result["status"], "mixed_not_auditioned");
        assert_eq!(result["cues"], r.value(&format!("{dir}/cues.json")));
    }
    let (a, b, m) = (
        r.read("a/audio.wav"),
        r.read("b/audio.wav"),
        r.read("m/audio.wav"),
    );
    let (a, b, m) = (pcm(&a, 2), pcm(&b, 2), pcm(&m, 2));
    let (x, y) = (r.value("a/cues.json"), r.value("b/cues.json"));
    assert_eq!(a.len(), FRAMES * SAMPLES_PER_FRAME * 4);
    assert_eq!(u(&x["sample_frames"]), FRAMES * SAMPLES_PER_FRAME);
    let peak = a
        .chunks_exact(2)
        .map(|s| i32::from(i16::from_le_bytes([s[0], s[1]])).unsigned_abs())
        .max()
        .expect("PCM data");
    assert!(peak > 8_000 && peak < 31_000);
    assert_eq!(x["peak_abs_pcm16"], peak);
    assert_eq!(x["clipped_samples"], 0);
    let (start, stop) = (RELEASE * SAMPLES_PER_FRAME, REJOIN * SAMPLES_PER_FRAME);
    assert!(a[..start * 4] == b[..start * 4], "pre-release PCM drift");
    assert!(a[stop * 4..] == b[stop * 4..], "post-rejoin PCM drift");
    assert!(
        a[start * 4..stop * 4] != b[start * 4..stop * 4],
        "no changed release PCM"
    );
    assert_eq!(window(cue(&x, "release")).0, start);
    assert_eq!(
        window(cue(&y, "release")).0 - start,
        DELAY * SAMPLES_PER_FRAME
    );
    assert_eq!(cue(&x, "contact")["frame"], 219);
    assert_eq!(window(cue(&x, "footfall_00026")).0, 26 * SAMPLES_PER_FRAME);
    for c in x["cues"].as_array().expect("cues") {
        let (s, e) = window(c);
        assert_eq!(s, u(&c["frame"]) * SAMPLES_PER_FRAME);
        assert!(s < e && e <= FRAMES * SAMPLES_PER_FRAME);
        if c["id"] != "release" {
            assert_eq!(c, cue(&y, c["id"].as_str().expect("cue id")));
        }
    }
    let clips: [(&str, &[u8]); 2] = [
        (
            "kept_it",
            include_bytes!("../../../examples/animation-production/voices/kept_it.wav"),
        ),
        (
            "lock_up",
            include_bytes!("../../../examples/animation-production/voices/lock_up.wav"),
        ),
    ];
    let first = window(cue(&x, clips[0].0));
    let last = window(cue(&x, clips[1].0));
    for (lo, hi) in [(0, first.0), (first.1, last.0), (last.1, a.len() / 4)] {
        assert!(
            a[lo * 4..hi * 4] == m[lo * 4..hi * 4],
            "dialogue spilled into other audio"
        );
    }
    for (id, wav) in clips {
        let (s, e) = window(cue(&x, id));
        let source = pcm(wav, 1);
        assert_eq!((e - s) * 2, source.len());
        // Subtract the same project without dialogue. Its actual speech signal should
        // track the embedded utterance samples, not just add general energy near a cue.
        let (mut cross, mut xx, mut yy) = (0_f64, 0_f64, 0_f64);
        for i in s..e {
            let voice = f64::from(sample(a, 2 * i) - sample(m, 2 * i));
            let known = f64::from(sample(source, i - s));
            cross += voice * known;
            xx += voice * voice;
            yy += known * known;
        }
        assert!(
            xx > 1e9 && cross / (xx * yy).sqrt() > 0.99,
            "voice/PCM sync: {id}"
        );
    }

    for (id, mouth, other, frame, phone, closed) in [
        (
            "kept_it",
            "donor_viseme",
            "receiver_viseme",
            181,
            "ay",
            false,
        ),
        ("kept_it", "donor_viseme", "receiver_viseme", 190, "p", true),
        (
            "lock_up",
            "receiver_viseme",
            "donor_viseme",
            355,
            "ae",
            false,
        ),
    ] {
        let center = frame * SAMPLES_PER_FRAME + SAMPLES_PER_FRAME / 2;
        let align = cue(&x, id)["phonemes"]
            .as_array()
            .expect("segment clock")
            .iter()
            .find(|v| u(&v["start_sample"]) <= center && center < u(&v["end_sample_exclusive"]))
            .expect("phoneme at frame center");
        assert_eq!(align["phoneme"], phone);
        let (source, scene) = r.scene("base.json", frame);
        assert_eq!(scene[mouth]["phoneme"], align["phoneme"]);
        assert_eq!(scene[other]["phoneme"], "pau");
        let jaw = f(&scene[mouth]["jaw"]);
        assert!(
            if closed { jaw == 0. } else { jaw > 0.1 },
            "jaw at {phone}: {jaw}"
        );
        let parts = r.parts(&source);
        let inner = if mouth == "donor_viseme" {
            "donor_mouth_inner"
        } else {
            "receiver_mouth_inner"
        };
        if closed {
            assert!(
                parts.get(inner).is_none(),
                "sealed lips still expose the mouth cavity"
            );
        } else {
            assert_eq!(
                parts[inner]["watertight"], true,
                "spoken phoneme opens no native cavity"
            );
        }
    }
}

fn partial(through: &str) -> [&str; 12] {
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

#[test]
fn tiny_native_render_resumes_but_refuses_a_replaced_png() {
    let r = Run::new();
    r.init();
    let zero = r.prod(&partial("0"));
    assert_eq!(zero["status"], "partial_not_approved");
    assert_eq!(
        (
            u(&zero["rendered"]),
            u(&zero["resumed"]),
            u(&zero["verified_frames"])
        ),
        (1, 0, 1)
    );
    let frame = "media/frames/f00000.png";
    let art = r.read(frame);
    let one = r.prod(&partial("1"));
    assert_eq!(
        (
            u(&one["rendered"]),
            u(&one["resumed"]),
            u(&one["verified_frames"])
        ),
        (1, 1, 2)
    );
    assert_eq!(one["borrowed_exact_frames"], 0);
    assert_eq!(r.read(frame), art);
    r.absent("media/render.json");
    r.absent("media/audio.wav");
    let mut pic = sculta_tex::png::decode_png(&art, 96 * 64).expect("decode native output");
    assert_eq!((pic.width, pic.height), (96, 64));
    assert!(
        pic.data.chunks_exact(4).any(|p| p[..3] != pic.data[..3]),
        "flat native output"
    );
    pic.data[0] ^= 0x7f;
    let other =
        sculta_tex::png_encode::encode_png_rgba8(96, 64, &pic.data).expect("valid modified PNG");
    r.write(frame, &other);
    r.reject(&partial("2"), "E_CACHE_CHANGED frame 0");
    assert_eq!(r.read(frame), other);
    r.absent("media/frames/f00002.png");
}
