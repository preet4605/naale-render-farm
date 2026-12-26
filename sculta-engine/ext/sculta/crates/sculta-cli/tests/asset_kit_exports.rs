//! Exercise the published files from the CLI, without using Sculta's importer,
//! profile generator, or mesh metadata as a geometry oracle.

use serde_json::Value;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::process::{self, Command};
use std::sync::atomic::{AtomicUsize, Ordering};

const RECIPE: &str = r#"{
  "schema_version": 1,
  "crest_shift": 0,
  "gate": {
    "wall_width": 4.8, "wall_height": 3.65, "depth": 0.8, "opening_width": 2.4,
    "spring": 1.95, "rise": 1.2, "trim_width": 0.18, "segments": 20
  }
}"#;
const EPSILON: f64 = 1.0e-5;
type Point = [f64; 3];
type Triangle = [Point; 3];

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        for _ in 0..128 {
            let seq = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("sculta-kit-exports-{}-{seq}", process::id()));
            match fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(err) if err.kind() == ErrorKind::AlreadyExists => continue,
                Err(err) => panic!("create test directory {}: {err}", dir.display()),
            }
        }
        panic!("unable to allocate an unused kit export test directory");
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn int(value: &Value) -> usize {
    usize::try_from(value.as_u64().expect("nonnegative integer")).expect("index fits usize")
}

fn num(value: &Value) -> f64 {
    value.as_f64().expect("number")
}

fn array(value: &Value) -> &[Value] {
    value.as_array().expect("JSON array")
}

fn word(bytes: &[u8], offset: usize) -> usize {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().expect("four bytes")) as usize
}

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= EPSILON,
        "expected {expected}, got {actual}"
    );
}

/// Small reader for the fixture's flat, indexed, embedded GLB; fail rather than
/// silently ignore unsupported node transforms or accessor forms.
struct Glb<'a> {
    root: Value,
    bin: &'a [u8],
}

impl<'a> Glb<'a> {
    fn parse(bytes: &'a [u8]) -> Self {
        assert!(bytes.len() >= 28, "truncated GLB");
        assert_eq!(&bytes[..4], b"glTF");
        assert_eq!(word(bytes, 4), 2);
        assert_eq!(word(bytes, 8), bytes.len());
        assert_eq!(&bytes[16..20], b"JSON");
        let json_end = 20 + word(bytes, 12);
        let root: Value = serde_json::from_slice(&bytes[20..json_end]).expect("GLB JSON");
        let bin_start = json_end + 8;
        assert_eq!(&bytes[json_end + 4..bin_start], b"BIN\0");
        let bin_len = word(bytes, json_end);
        assert_eq!(bin_start + bin_len, bytes.len());
        assert_eq!(array(&root["buffers"]).len(), 1);
        assert!(root["buffers"][0].get("uri").is_none(), "embedded buffer");
        let data_len = int(&root["buffers"][0]["byteLength"]);
        assert!(data_len <= bin_len && bin_len - data_len <= 3, "BIN length");
        Self {
            root,
            bin: &bytes[bin_start..bin_start + data_len],
        }
    }

    fn node(&self, name: &str) -> &Value {
        let scene = &self.root["scenes"][int(&self.root["scene"])];
        let mut found = array(&scene["nodes"])
            .iter()
            .map(|index| &self.root["nodes"][int(index)])
            .filter(|node| node["name"].as_str() == Some(name));
        let node = found
            .next()
            .unwrap_or_else(|| panic!("no active root node named {name}"));
        assert!(found.next().is_none(), "duplicate GLB part name {name}");
        node
    }

    fn primitives(&self, node: &Value) -> &[Value] {
        let result = array(&self.root["meshes"][int(&node["mesh"])]["primitives"]);
        assert!(!result.is_empty(), "named node has no mesh primitives");
        result
    }

    fn check_material(&self, node: &Value, name: &str, metallic: f64, roughness: f64) {
        for primitive in self.primitives(node) {
            let material = &self.root["materials"][int(&primitive["material"])];
            assert_eq!(material["name"], name, "wrong material on {}", node["name"]);
            let pbr = &material["pbrMetallicRoughness"];
            close(num(&pbr["metallicFactor"]), metallic);
            close(num(&pbr["roughnessFactor"]), roughness);
        }
    }

    fn records(&self, accessor: &Value, width: usize) -> impl Iterator<Item = &'a [u8]> {
        assert!(accessor.get("sparse").is_none(), "no sparse kit accessors");
        let view = &self.root["bufferViews"][int(&accessor["bufferView"])];
        assert_eq!(view["buffer"], 0);
        let offset = view.get("byteOffset").map_or(0, int);
        let data: &'a [u8] = &self.bin[offset..offset + int(&view["byteLength"])];
        let stride = view.get("byteStride").map_or(width, int);
        assert!(stride >= width, "GLB accessor stride");
        let start = accessor.get("byteOffset").map_or(0, int);
        (0..int(&accessor["count"])).map(move |index| {
            let at = start + index * stride;
            &data[at..at + width]
        })
    }

    fn triangles(&self, node: &Value) -> Vec<Triangle> {
        for field in ["matrix", "rotation", "scale", "extensions"] {
            assert!(node.get(field).is_none(), "unexpected kit node {field}");
        }
        let translation = node
            .get("translation")
            .map_or([0.0; 3], |v| [num(&v[0]), num(&v[1]), num(&v[2])]);
        let mut triangles = Vec::new();
        for primitive in self.primitives(node) {
            assert_eq!(primitive.get("mode").map_or(4, int), 4, "triangles");
            let positions = &self.root["accessors"][int(&primitive["attributes"]["POSITION"])];
            assert_eq!(positions["type"], "VEC3");
            assert_eq!(positions["componentType"], 5126, "float positions");
            let vertices: Vec<Point> = self
                .records(positions, 12)
                .map(|bytes| {
                    [0, 1, 2].map(|axis| {
                        let start = 4 * axis;
                        let v = f32::from_le_bytes(bytes[start..start + 4].try_into().expect("f32"));
                        assert!(v.is_finite(), "nonfinite GLB position");
                        f64::from(v) + translation[axis]
                    })
                })
                .collect();

            let indices = &self.root["accessors"][int(&primitive["indices"])];
            assert_eq!(indices["type"], "SCALAR");
            let width = match int(&indices["componentType"]) {
                5121 => 1,
                5123 => 2,
                5125 => 4,
                other => panic!("invalid glTF index component type {other}"),
            };
            let indices: Vec<_> = self
                .records(indices, width)
                .map(|bytes| {
                    let mut word = [0; 4];
                    word[..width].copy_from_slice(bytes);
                    u32::from_le_bytes(word) as usize
                })
                .collect();
            assert!(
                !indices.is_empty() && indices.len() % 3 == 0,
                "triangle indices"
            );
            triangles.extend(
                indices
                    .chunks_exact(3)
                    .map(|f| [vertices[f[0]], vertices[f[1]], vertices[f[2]]]),
            );
        }
        triangles
    }
}

fn bounds(triangles: &[Triangle]) -> (Point, Point) {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for p in triangles.iter().flatten() {
        for axis in 0..3 {
            min[axis] = min[axis].min(p[axis]);
            max[axis] = max[axis].max(p[axis]);
        }
    }
    (min, max)
}

// Intersect the front-to-back depth line at (x, y) against exported triangles.
// Projecting along glTF Z reduces this to barycentric coordinates in XY.
// Coplanar/parallel faces do not cross the line; the probes avoid wall edges.
fn depth_hits(triangles: &[Triangle], x: f64, y: f64) -> Vec<f64> {
    let cross = |u: [f64; 2], v: [f64; 2]| u[0] * v[1] - u[1] * v[0];
    let mut hits = Vec::new();
    for &[a, b, c] in triangles {
        let ab = [b[0] - a[0], b[1] - a[1]];
        let ac = [c[0] - a[0], c[1] - a[1]];
        let ap = [x - a[0], y - a[1]];
        let det = cross(ab, ac);
        if det.abs() < 1.0e-10 {
            continue;
        }
        let u = cross(ap, ac) / det;
        let v = cross(ab, ap) / det;
        if u >= -1.0e-9 && v >= -1.0e-9 && u + v <= 1.0 + 1.0e-9 {
            hits.push(a[2] + u * (b[2] - a[2]) + v * (c[2] - a[2]));
        }
    }
    hits.sort_by(f64::total_cmp);
    hits.dedup_by(|a, b| (*a - *b).abs() <= EPSILON);
    hits
}

#[test]
fn kit_glb_exports_named_materials_and_actual_gate_clearance_in_metres() {
    let temp = TestDir::new();
    let recipe = temp.0.join("baseline.json");
    let output = temp.0.join("export");
    fs::write(&recipe, RECIPE).expect("write baseline recipe");
    let result = Command::new(env!("CARGO_BIN_EXE_sculta"))
        .args(["kit", "build"])
        .arg(&recipe)
        .arg(&output)
        .output()
        .expect("run sculta kit build");
    assert!(
        result.status.success(),
        "kit build failed: {}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );

    let bytes = fs::read(output.join("scene.glb")).expect("read exported GLB");
    let glb = Glb::parse(&bytes);
    assert_eq!(glb.root["asset"]["version"], "2.0");
    assert_eq!(glb.root["asset"]["extras"]["sculta_unit"], "m");
    assert_eq!(glb.root["asset"]["extras"]["sculta_yup"], true);

    let gate = glb.node("gate_wall");
    let crest = glb.node("crest");
    let neighbor = glb.node("neighbor_left");
    glb.check_material(gate, "stone", 0.0, 0.84);
    glb.check_material(crest, "cast_bronze", 0.76, 0.38);
    glb.check_material(neighbor, "stone", 0.0, 0.84);

    let wall = glb.triangles(gate);
    let (min, max) = bounds(&wall);
    for (actual, expected) in min
        .into_iter()
        .chain(max)
        .zip([-2.4, 0.0, -0.4, 2.4, 3.65, 0.4])
    {
        close(actual, expected);
    }
    // The crest projects in front (+Z in this GLB) with a 5 mm embed, so
    // both a flipped basis and the earlier detached crest fail this check.
    let (crest_min, crest_max) = bounds(&glb.triangles(crest));
    assert!(crest_min[1] > 3.15 && crest_max[2] > max[2] + 0.1, "{crest_min:?} {crest_max:?}");
    close(crest_min[2], max[2] - 0.005);
    let (_, neighbor_max) = bounds(&glb.triangles(neighbor));
    assert!(
        neighbor_max[0] < -2.4 && neighbor_max[2] < 0.0,
        "{neighbor_max:?}"
    );

    let collider: Value = serde_json::from_slice(
        &fs::read(output.join("collision.json")).expect("read analytic collider"),
    )
    .expect("valid collision JSON");
    assert_eq!(collider["units"], "m");
    assert_eq!(collider["collider"]["part"], "gate_wall");
    assert_eq!(collider["check_kind"], "analytic");
    assert_eq!(collider["gameplay_validated"], false);
    assert_eq!(collider["checks"]["center_route"]["outcome"], "clear");
    assert_eq!(collider["checks"]["blocked_route"]["outcome"], "blocked");

    // Tie sidecar scale and an off-center shoulder to the rendered wall.
    // The shoulder probes also distinguish the arch from a rectangular void.
    let native_range = &collider["collider"]["y_range_m"];
    close(-num(&native_range[1]), min[2]);
    close(-num(&native_range[0]), max[2]);
    let opening = array(&collider["opening_profile_xz_m"]);
    assert_eq!(opening.len(), 21);
    let (shoulder_x, shoulder_y) = (num(&opening[5][0]), num(&opening[5][1]));
    close(shoulder_x, -0.6 * 2.0_f64.sqrt());
    close(shoulder_y, 1.95 + 0.6 * 2.0_f64.sqrt());

    for (x, y, label) in [
        (0.0, 2.90, "center opening"),
        (-1.14, 1.1, "inside left jamb"),
        (shoulder_x, shoulder_y - 0.025, "below arch shoulder"),
    ] {
        let hits = depth_hits(&wall, x, y);
        assert!(hits.is_empty(), "{label} obstructed by gate_wall: {hits:?}");
    }
    for (x, y, label) in [
        (0.0, 3.40, "above crown"),
        (-1.27, 1.1, "outside left jamb"),
        (shoulder_x, shoulder_y + 0.025, "above arch shoulder"),
    ] {
        let hits = depth_hits(&wall, x, y);
        assert_eq!(
            hits.len(),
            2,
            "{label} must cross both stone faces: {hits:?}"
        );
        close(hits[0], -0.4);
        close(hits[1], 0.4);
    }
}
