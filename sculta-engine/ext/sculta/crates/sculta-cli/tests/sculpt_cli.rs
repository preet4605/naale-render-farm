use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

struct Run(PathBuf);
impl Run {
    fn new() -> Self {
        let d = std::env::temp_dir().join(format!(
            "sculta-sculpt-tests-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        fs::create_dir(&d).expect("create fresh test directory");
        Self(d)
    }
    fn input(&self, name: &str, value: &Value) {
        fs::write(self.0.join(name), serde_json::to_vec(value).unwrap()).expect("test input");
    }
    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sculta"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .expect("run native sculta")
    }
    fn ok(&self, args: &[&str]) -> Value {
        let o = self.run(args);
        assert!(
            o.status.success(),
            "{args:?} failed: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        serde_json::from_slice(&o.stdout).expect("native CLI JSON")
    }
    fn reject(&self, args: &[&str], reason: &str, not_created: Option<&str>) {
        let o = self.run(args);
        assert!(!o.status.success(), "{args:?} unexpectedly accepted");
        assert!(
            String::from_utf8_lossy(&o.stderr).contains(reason),
            "{args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        if let Some(name) = not_created {
            assert!(!self.0.join(name).exists(), "rejection produced {name}");
        }
    }
    fn bytes(&self, name: &str) -> Vec<u8> {
        fs::read(self.0.join(name)).expect("native result file")
    }
}
impl Drop for Run {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn fixture_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sculpt/foliate.json")
}

fn retake(rev: u64, depth: f64) -> Value {
    json!({"schema":1,"expected_revision":rev,"part":"vane","feature":"crease","depth_mm":depth})
}

fn build(t: &Run) -> Value {
    t.ok(&[
        "sculpt",
        "build",
        fixture_path().to_str().unwrap(),
        "original",
    ])
}

#[test]
fn lifecycle_scoped_edit_undo_and_glb() {
    let t = Run::new();
    let a = build(&t);
    assert_eq!(a["revision"], 0);
    assert!(t.bytes("original/sculpt.glb").starts_with(b"glTF"));
    assert_eq!(t.ok(&["sculpt", "verify", "original"])["ok"], true);
    let before = t.ok(&["sculpt", "section", "original", "vane", "crease"]);
    assert!((before["maximum_inward_mm"].as_f64().unwrap() - 0.8).abs() < 1e-8);
    assert!(before["full_weight_samples"].as_u64().unwrap() >= 3);
    t.input("retake.json", &retake(0, 1.8));
    t.ok(&[
        "sculpt",
        "plan-retake",
        "original",
        "retake.json",
        "bound.json",
    ]);
    let b = t.ok(&["sculpt", "revise", "original", "bound.json", "edited"]);
    assert_eq!(b["revision"], 1);
    assert_eq!(b["change"]["location_proof"]["outside_geometry_changes"], 0);
    let diff = t.ok(&["sculpt", "compare", "original", "edited", "vane", "crease"]);
    assert!(diff["protected_vertices_bit_exact"].as_u64().unwrap() > 400);
    assert!(diff["changed_vertices"].as_u64().unwrap() > 20);
    assert!(diff["native_triangles_all_indices_exact"].as_u64().unwrap() > 500);
    let s = t.ok(&["sculpt", "section", "edited", "vane", "crease"]);
    assert!((s["maximum_inward_mm"].as_f64().unwrap() - 1.8).abs() < 1e-8);
    assert_eq!(t.ok(&["sculpt", "verify", "edited"])["ok"], true);
    let glb = t.ok(&["sculpt", "export", "edited", "sealed.glb"]);
    assert!(glb["bytes"].as_u64().unwrap() > 1000);
    assert_eq!(t.bytes("edited/sculpt.glb"), t.bytes("sealed.glb"));
    t.ok(&["sculpt", "undo", "edited", "restored"]);
    assert_eq!(t.bytes("original/mesh.json"), t.bytes("restored/mesh.json"));
    assert_eq!(
        t.bytes("original/sculpt.glb"),
        t.bytes("restored/sculpt.glb")
    );
    assert_eq!(t.ok(&["sculpt", "verify", "restored"])["ok"], true);
    assert_eq!(
        t.ok(&["sculpt", "inspect", "original"])["cameras"],
        t.ok(&["sculpt", "inspect", "edited"])["cameras"]
    );
    assert_ne!(t.bytes("original/sculpt.glb"), t.bytes("edited/sculpt.glb"));
}

#[test]
fn invalid_scope_stale_revision_forged_schema_and_tamper_are_rejected() {
    let t = Run::new();
    build(&t);
    let old = t.bytes("original/mesh.json");
    t.input("stale.json", &retake(10, 1.8));
    t.reject(
        &["sculpt", "plan-retake", "original", "stale.json", "stale"],
        "stale retake",
        Some("stale"),
    );
    t.input("deep.json", &retake(0, 200.));
    t.reject(
        &["sculpt", "plan-retake", "original", "deep.json", "deep"],
        "depth",
        Some("deep"),
    );
    let mut x = retake(0, 1.8);
    x["extra_part"] = json!("cannot touch");
    t.input("unknown.json", &x);
    t.reject(
        &[
            "sculpt",
            "plan-retake",
            "original",
            "unknown.json",
            "unexpected",
        ],
        "unknown field",
        Some("unexpected"),
    );
    let mut x = retake(0, 1.8);
    x["feature"] = json!("undesignated");
    t.input("feature.json", &x);
    t.reject(
        &[
            "sculpt",
            "plan-retake",
            "original",
            "feature.json",
            "outside",
        ],
        "unrecognized feature",
        Some("outside"),
    );
    t.input("empty_edit.json", &retake(0, 0.8));
    t.reject(
        &[
            "sculpt",
            "plan-retake",
            "original",
            "empty_edit.json",
            "empty",
        ],
        "no change",
        Some("empty"),
    );
    t.input("retake.json", &retake(0, 1.8));
    t.reject(
        &["sculpt", "revise", "original", "retake.json", "unbound"],
        "expected_checkpoint",
        Some("unbound"),
    );
    t.ok(&[
        "sculpt",
        "plan-retake",
        "original",
        "retake.json",
        "bound.json",
    ]);
    let mut sibling = serde_json::from_slice::<Value>(&fs::read(fixture_path()).unwrap()).unwrap();
    sibling["label"] = json!("A separate sibling checkpoint at the same revision");
    t.input("sibling.json", &sibling);
    t.ok(&["sculpt", "build", "sibling.json", "sibling"]);
    t.reject(
        &["sculpt", "revise", "sibling", "bound.json", "cross-branch"],
        "different checkpoint",
        Some("cross-branch"),
    );
    t.reject(
        &["sculpt", "revise", "original", "bound.json", "original"],
        "source checkpoint",
        None,
    );
    assert_eq!(old, t.bytes("original/mesh.json"));
    let mut rest = old;
    rest[1] = b' ';
    fs::write(t.0.join("original/mesh.json"), rest).unwrap();
    t.reject(&["sculpt", "verify", "original"], "checksum mismatch", None);
}

#[test]
fn roundtrip_has_eight_native_views_and_a_real_hole() {
    let t = Run::new();
    build(&t);
    let scan = t.ok(&["sculpt", "inspect", "original"]);
    let ring = scan["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["geometry"]["part"] == "hanger")
        .unwrap();
    assert_eq!(ring["geometry"]["euler"], 0);
    let open = t.ok(&[
        "sculpt", "pick", "original", "0", "78", "55", "0", "-1", "0",
    ]);
    assert!(
        open["hit"].is_null() || open["hit"]["distance_mm"].as_f64().unwrap() > 22.,
        "ring centre obstructed"
    );
    let hit = t.ok(&[
        "sculpt", "pick", "original", "7", "78", "55", "0", "-1", "0",
    ]);
    assert_eq!(hit["hit"]["part"], "hanger");
    assert!(hit["hit"]["distance_mm"].as_f64().unwrap() < 22.);
    let t128 = t.ok(&["sculpt", "render", "original", "clay", "128", "clay"]);
    let cameras = t128["cameras"].as_array().unwrap();
    assert_eq!(cameras.len(), 8);
    for view in cameras {
        let name = format!("clay/{}.png", view["id"].as_str().unwrap());
        let data = t.bytes(&name);
        assert!(data.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert_eq!(u32::from_be_bytes(data[16..20].try_into().unwrap()), 128);
    }
}

#[test]
fn incomplete_package_cannot_be_released() {
    let t = Run::new();
    build(&t);
    fs::remove_file(t.0.join("original/checkpoint.json")).unwrap();
    t.reject(
        &["sculpt", "verify", "original"],
        "unsealed sculpt package",
        None,
    );
}

#[test]
fn every_output_rejects_paths_inside_the_same_source_checkpoint() {
    let t = Run::new();
    build(&t);
    t.input("retake.json", &retake(0, 1.8));
    t.ok(&[
        "sculpt",
        "plan-retake",
        "original",
        "retake.json",
        "bound.json",
    ]);
    for args in [
        vec![
            "sculpt",
            "plan-retake",
            "original",
            "retake.json",
            "original/nested",
        ],
        vec![
            "sculpt",
            "revise",
            "original",
            "bound.json",
            "original/nested",
        ],
        vec!["sculpt", "undo", "original", "original/nested"],
        vec!["sculpt", "export", "original", "original/extra.glb"],
        vec!["sculpt", "render", "original", "original/nested", "128"],
    ] {
        t.reject(&args, "path inside it", None);
    }
    assert_eq!(fs::read_dir(t.0.join("original")).unwrap().count(), 5);
    assert_eq!(t.ok(&["sculpt", "verify", "original"])["ok"], true);
}
#[test]
fn distant_precision_collapse_cannot_commit_a_misleading_glb() {
    let t = Run::new();
    let shim = |x: f64| {
        json!({"schema":1,"label":"Thin round precision witness","parts":[{
            "id":"shim","shape":{"kind":"loft","u":[0,1,0],"v":[0,0,1],"segments":20,"sections":[
                {"center_mm":[x,0,0],"radii_mm":[10,10]},
                {"center_mm":[x+0.001,0,0],"radii_mm":[10,10]}
            ]}
        }]})
    };
    t.input("near.json", &shim(0.0));
    let native = t.ok(&["sculpt", "build", "near.json", "near"]);
    assert_eq!(native["triangle_count"], 76);
    assert_eq!(t.ok(&["sculpt", "verify", "near"])["ok"], true);
    t.input("distant.json", &shim(90_000.0));
    let out = t.run(&["sculpt", "build", "distant.json", "must-not-exist"]);
    assert!(
        !out.status.success(),
        "high-offset GLB silently lost its thin faces"
    );
    let err = String::from_utf8_lossy(&out.stderr).to_lowercase();
    assert!(
        err.contains("precision") || err.contains("quantiz"),
        "{err}"
    );
    assert!(!t.0.join("must-not-exist").exists());
}
