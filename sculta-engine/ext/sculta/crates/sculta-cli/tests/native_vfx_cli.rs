//! Public binary acceptance for authored VFX; art/occlusion acceptance uses separate output QA.
use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
};

static COUNT: AtomicU64 = AtomicU64::new(0);
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "sculta-native-vfx-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).expect("new test directory");
        Self(p)
    }
    fn put(&self, file: &str, value: &Value) {
        fs::write(
            self.0.join(file),
            serde_json::to_vec_pretty(value).expect("typed fixture"),
        )
        .expect("fixture write");
    }
    fn bytes(&self, file: &str) -> Vec<u8> {
        fs::read(self.0.join(file)).expect("CLI output bytes")
    }
    fn read(&self, file: &str) -> Value {
        serde_json::from_slice(&self.bytes(file)).expect("CLI JSON file")
    }
    fn invoke(&self, ops: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sculta"))
            .current_dir(&self.0)
            .args(["animation", "vfx"])
            .args(ops)
            .output()
            .expect("run native CLI")
    }
    fn good(&self, ops: &[&str]) -> Value {
        let out = self.invoke(ops);
        assert!(
            out.status.success(),
            "{ops:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).expect("CLI stdout JSON")
    }
    fn bad(&self, ops: &[&str], should_not_create: &str) -> String {
        let res = self.invoke(ops);
        assert!(!res.status.success(), "expected rejection {ops:?}");
        assert!(
            !self.0.join(should_not_create).exists(),
            "rejected action had an output"
        );
        String::from_utf8(res.stderr).expect("UTF-8 error")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn stage() -> Value {
    json!({
      "schema":1,"revision":1,"title":"Quiet kinetic exhibit","frame_count":28,
      "view":{"eye":[0,2.1,5],"target":[0,0.82,0],"fov":41},
      "sun":{"direction":[0.38,0.81,0.48],"rgb":[236,241,249],"intensity":2.5},
      "design":{"parts":[
        {"id":"base","primitive":"block","at":[0,0.12,0],"size":[3,0.22,2.5],"yaw_deg":0,"surface":{"rgb":[44,49,57],"roughness":0.65,"metallic":0.0}},
        {"id":"courier","primitive":"ellipsoid","at":[-0.75,1.14,0],"size":[0.28,0.28,0.28],"yaw_deg":0,"surface":{"rgb":[219,152,81],"roughness":0.45,"metallic":0.22}},
        {"id":"tab","parent":"courier","primitive":"block","at":[0.2,0,0],"size":[0.12,0.12,0.1],"yaw_deg":0,"surface":{"rgb":[210,178,120],"roughness":0.55,"metallic":0.0}}
      ]},
      "motion":[{"part":"courier","interpolation":"linear","keys":[{"frame":0,"offset":[0,0,0],"yaw_deg":0},{"frame":14,"offset":[1.4,0,0],"yaw_deg":90}]}],
      "visual_fx":[
        {"id":"ribbon","start":2,"end":24,"anchor":{"kind":"part","id":"courier","offset":[0,0.1,0]},"seed":6,"intensity":1.8,"style":{"color":[0.2,0.62,1.0],"scale":1.0},
         "effect":{"kind":"trail","history_frames":6,"step_frames":1,"radius_m":0.043}},
        {"id":"mark","start":8,"end":15,"anchor":{"kind":"world","at":[0.45,1.05,0.6]},"seed":27,"intensity":2.6,"style":{"color":[1.,0.3,0.15],"scale":1.0},
         "effect":{"kind":"impact","normal":[0,0,1],"radius_m":0.38,"rays":12}}
      ]
    })
}

// The Stage contract round-trips quantities as typed f64. JSON 0 and 0.0
// are equivalent authored measurements, not unauthorized geometry revisions.
fn same_quantities(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x == y || x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(l, r)| same_quantities(l, r))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(k, v)| y.get(k).is_some_and(|w| same_quantities(v, w)))
        }
        _ => a == b,
    }
}

fn de(s: &Scratch, doc: &str, frame: &str, out: &str) -> Value {
    s.good(&[
        "render", doc, "--frame", frame, "--width", "128", "--height", "80", "--out", out,
    ])
}

#[test]
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn native_seek_matches_full_ordered_typed_primitive_buffer_and_pixels() {
    let s = Scratch::new();
    s.put("stage.json", &stage());
    let b = s.good(&[
        "sample",
        "stage.json",
        "--frame",
        "12",
        "--out-primitives",
        "late.vfxbin",
    ]);
    let a = s.good(&[
        "sample",
        "stage.json",
        "--frame",
        "3",
        "--out-primitives",
        "early.vfxbin",
    ]);
    let c = s.good(&[
        "sample",
        "stage.json",
        "--frame",
        "12",
        "--out-primitives",
        "again.vfxbin",
    ]);
    assert_eq!(s.bytes("late.vfxbin"), s.bytes("again.vfxbin"));
    assert_ne!(s.bytes("early.vfxbin"), s.bytes("late.vfxbin"));
    assert!(s.bytes("late.vfxbin").starts_with(b"VFX1"));
    assert_eq!(b["visual_fx"], c["visual_fx"]);
    assert_ne!(a["geometry_dsl_key"], b["geometry_dsl_key"]);
    let o = b["layout"]["authored_objects"]
        .as_array()
        .expect("pose list");
    let tab = o
        .iter()
        .find(|v| v["id"] == "tab")
        .expect("real moved child");
    let pos = tab["position_world_y_up"]
        .as_array()
        .expect("child position");
    assert!(pos[2].as_f64().expect("bound child") < -0.1);
    let pic = de(&s, "stage.json", "12", "single.png");
    assert_eq!(pic["visual_fx"], b["visual_fx"]);
    let run = s.good(&[
        "sequence",
        "stage.json",
        "--start",
        "10",
        "--end",
        "13",
        "--width",
        "128",
        "--height",
        "80",
        "--out",
        "ordered",
    ]);
    assert_eq!(run["rendered"], 3);
    assert_eq!(run["seal"]["audio_generated"], false);
    assert!(!s.0.join("ordered/audio.wav").exists());
    assert!(!s.0.join("ordered/cues.json").exists());
    assert_eq!(s.bytes("single.png"), s.bytes("ordered/frames/f00012.png"));
    let again = s.good(&[
        "sequence",
        "stage.json",
        "--start",
        "10",
        "--end",
        "13",
        "--width",
        "128",
        "--height",
        "80",
        "--out",
        "ordered",
    ]);
    assert_eq!(again["resumed"], 3);
    assert_eq!(again["rendered"], 0);
}

#[test]
fn local_look_retake_keeps_source_and_protected_frames_while_changing_native_pixels() {
    let s = Scratch::new();
    s.put("a.json", &stage());
    s.put("look.json",&json!({"expected_revision":1,"cue":"mark","style":{"color":[0.1,0.7,1.0],"scale":1.15},"seed":9,"intensity":3.2}));
    let sealed = s.bytes("a.json");
    let r = s.good(&["retake", "a.json", "look.json", "--out", "b.json"]);
    assert_eq!(
        r["affected_frame_scope"],
        json!({"start":8,"end_exclusive":15})
    );
    assert_eq!(s.bytes("a.json"), sealed);
    let new = s.read("b.json");
    assert!(same_quantities(
        &new["visual_fx"][0],
        &stage()["visual_fx"][0]
    ));
    assert!(same_quantities(&new["design"], &stage()["design"]));
    assert!(same_quantities(&new["motion"], &stage()["motion"]));
    for (f, protected) in [("7", true), ("12", false), ("15", true)] {
        let a = de(&s, "a.json", f, &format!("a-{f}.png"));
        let b = de(&s, "b.json", f, &format!("b-{f}.png"));
        assert_eq!(a["geometry_dsl_key"], b["geometry_dsl_key"]);
        assert_eq!(a["native_camera"], b["native_camera"]);
        assert_eq!(
            s.bytes(&format!("a-{f}.png")) == s.bytes(&format!("b-{f}.png")),
            protected
        );
    }
    assert!(s
        .bad(
            &["retake", "b.json", "look.json", "--out", "stale.json"],
            "stale.json"
        )
        .contains("E_VFX_STALE"));
    s.put(
        "breakout.json",
        &json!({"expected_revision":1,"cue":"mark","seed":9,"geometry":[0,0,0]}),
    );
    s.bad(
        &["retake", "a.json", "breakout.json", "--out", "escape.json"],
        "escape.json",
    );
}

#[test]
fn malformed_scope_fails_before_writing_fresh_output() {
    let s = Scratch::new();
    let mut broken = stage();
    broken["visual_fx"][0]["anchor"]["id"] = json!("absent");
    s.put("unknown.json", &broken);
    s.bad(
        &[
            "sequence",
            "unknown.json",
            "--start",
            "0",
            "--end",
            "3",
            "--out",
            "unknown",
        ],
        "unknown",
    );
    broken = stage();
    broken["visual_fx"][1]["end"] = json!(8);
    s.put("time.json", &broken);
    s.bad(
        &["render", "time.json", "--frame", "8", "--out", "time.png"],
        "time.png",
    );
    broken = stage();
    broken["motion"][0]["keys"][1]["offset"] = json!([0, -1.5, 0]);
    s.put("floor.json", &broken);
    assert!(s
        .bad(
            &["render", "floor.json", "--frame", "0", "--out", "floor.png"],
            "floor.png"
        )
        .contains("E_VFX_MOVED_GEOMETRY"));
}

#[test]
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn rejected_late_projected_budget_never_publishes_a_partial_directory() {
    let s = Scratch::new();
    let mut d = stage();
    d["view"] = json!({"eye":[0,1.35,4.1],"target":[0,1.35,0],"fov":34});
    d["visual_fx"] = json!([{
       "id":"oversize_view","start":2,"end":7,"anchor":{"kind":"world","at":[0,1.35,3.99]},
       "seed":2371,"intensity":1.9,"style":{"color":[1,0.26,0.04],"scale":1},
       "effect":{"kind":"particles","count":64,"emit_frames":1,"life_frames":5,
                 "radius_m":0.26,"speed_m_s":0.02,"spread_m":0,"gravity_m_s2":0,"space":"world"}
    }]);
    s.put("too-close.json", &d);
    assert!(s
        .bad(
            &[
                "sequence",
                "too-close.json",
                "--start",
                "0",
                "--end",
                "3",
                "--width",
                "960",
                "--height",
                "960",
                "--out",
                "absent"
            ],
            "absent"
        )
        .contains("E_VFX_RASTER_BUDGET"));
    assert_eq!(fs::read_dir(&s.0).expect("scratch entries").count(), 1);
    fs::create_dir(s.0.join("existing")).expect("arbitrary target");
    fs::write(s.0.join("existing/sentinel"), b"keep private contents").expect("sentinel");
    let blocker = s.invoke(&[
        "sequence",
        "too-close.json",
        "--start",
        "0",
        "--end",
        "3",
        "--width",
        "960",
        "--height",
        "960",
        "--out",
        "existing",
    ]);
    assert!(!blocker.status.success());
    assert!(String::from_utf8_lossy(&blocker.stderr).contains("E_VFX_SEQUENCE_EXISTS"));
    assert_eq!(s.bytes("existing/sentinel"), b"keep private contents");
    assert_eq!(
        fs::read_dir(s.0.join("existing"))
            .expect("unmodified contents")
            .count(),
        1
    );
}
