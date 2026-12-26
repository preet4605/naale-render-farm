//! Morph targets (shape keys), weight keyframes, and glTF 2.0 `.glb` morph export.

use sculta_anim::morph::{morph_min_max, morph_targets_json, ShapeKey};
use serde_json::json;

pub const MAX_SHAPES_PER_PART: usize = 64;
pub const MAX_WEIGHT_KEYS: usize = 4096;

/// Scene-level morph target definitions and weight keyframes exported to glTF 2.0.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SceneShapes {
    pub keys: Vec<ShapeSpec>,
    pub weights: Vec<WeightKey>,
    pub drivers: Vec<crate::pose_shape::PoseShape>,
    pub(crate) unsafe_for_driver: Vec<(String,String)>,
}

/// Morph target deformation rule in Sculta Z-up scene space.
#[derive(Debug, Clone, PartialEq)]
pub enum ShapeKind {
    Offset([f64; 3]),
    Scale([f64; 3]),
    Twist,
    Taper,
    Deltas(std::sync::Arc<Vec<[f32; 3]>>),
}

/// A named morph target attached to a scene part.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeSpec {
    pub part: String,
    pub name: String,
    pub kind: ShapeKind,
    pub amount: f64,
}

/// A scalar weight keyframe for a `(part, shape)` morph target.
#[derive(Debug, Clone, PartialEq)]
pub struct WeightKey {
    pub part: String,
    pub shape: String,
    pub t: f64,
    pub value: f64,
}

impl SceneShapes {
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// Validate and register a morph target on a part.
    pub fn add_shape(&mut self, spec: ShapeSpec) -> Result<(), String> {
        if spec.name.is_empty()
            || spec.name.len() > 32
            || !spec
                .name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err(format!(
                "shape name '{}' must be 1..=32 ASCII [A-Za-z0-9_] characters",
                spec.name
            ));
        }
        if !spec.amount.is_finite() {
            return Err("shape amount must be finite".into());
        }
        match &spec.kind {
            ShapeKind::Offset(v) | ShapeKind::Scale(v) => {
                if !v.iter().all(|c| c.is_finite()) {
                    return Err("shape vec components must be finite".into());
                }
            }
            ShapeKind::Deltas(d) => {
                if d.is_empty() || d.iter().any(|p| !p.iter().all(|c| c.is_finite())) {
                    return Err("shape deltas must be non-empty and finite".into());
                }
            }
            ShapeKind::Twist | ShapeKind::Taper => {}
        }
        if self
            .keys
            .iter()
            .any(|k| k.part == spec.part && k.name == spec.name)
        {
            return Err(format!(
                "duplicate shape '{}' on part '{}'",
                spec.name, spec.part
            ));
        }
        let count = self.keys.iter().filter(|k| k.part == spec.part).count();
        if count >= MAX_SHAPES_PER_PART {
            return Err(format!(
                "part '{}' exceeds maximum of {MAX_SHAPES_PER_PART} shapes",
                spec.part
            ));
        }
        self.keys.push(spec);
        Ok(())
    }

    /// Validate and append a weight keyframe for an existing `(part, shape)`.
    pub fn add_weight(&mut self, key: WeightKey) -> Result<(), String> {
        if self.drivers.iter().any(|d| d.part == key.part && d.shape == key.shape) {
            return Err("pose_shape: keyed shape weight and driver cannot own the same target".into());
        }
        if !self
            .keys
            .iter()
            .any(|k| k.part == key.part && k.name == key.shape)
        {
            return Err(format!(
                "unknown shape '{}' on part '{}'",
                key.shape, key.part
            ));
        }
        if !key.t.is_finite() || key.t < 0.0 {
            return Err("weight t must be finite and >= 0".into());
        }
        if !key.value.is_finite() {
            return Err("weight value must be finite".into());
        }
        if self.weights.len() >= MAX_WEIGHT_KEYS {
            return Err(format!(
                "scene exceeds maximum of {MAX_WEIGHT_KEYS} weight keys"
            ));
        }
        if let Some(last) = self
            .weights
            .iter()
            .rev()
            .find(|w| w.part == key.part && w.shape == key.shape)
        {
            if key.t < last.t {
                return Err(format!(
                    "weight keys for '{}.{}' must have non-decreasing t ({} < {})",
                    key.part, key.shape, key.t, last.t
                ));
            }
        }
        self.weights.push(key);
        Ok(())
    }

    /// Return all shapes defined on `part` in definition order.
    pub fn part_shapes(&self, part: &str) -> Vec<&ShapeSpec> {
        self.keys.iter().filter(|k| k.part == part).collect()
    }

    /// Return the value of a shape's first weight key at `t == 0.0`, or `0.0` if none.
    pub fn initial_weight_at_zero(&self, part: &str, shape: &str) -> f64 {
        self.weights
            .iter()
            .find(|w| w.part == part && w.shape == shape && w.t == 0.0)
            .map_or(0.0, |w| w.value)
    }

    /// Evaluate the linearly interpolated (and end-clamped) weight for `(part, shape)` at time `t`.
    /// Returns `0.0` when the shape has no weight keys.
    pub fn eval_weight(&self, part: &str, shape: &str, t: f64) -> f64 {
        let mut prev: Option<&WeightKey> = None;
        for w in self
            .weights
            .iter()
            .filter(|w| w.part == part && w.shape == shape)
        {
            match prev {
                None => {
                    if t <= w.t {
                        return w.value;
                    }
                    prev = Some(w);
                }
                Some(a) => {
                    if t <= w.t {
                        let dt = w.t - a.t;
                        if dt.abs() <= 1e-12 {
                            return w.value;
                        }
                        let u = (t - a.t) / dt;
                        return a.value + u * (w.value - a.value);
                    }
                    prev = Some(w);
                }
            }
        }
        prev.map_or(0.0, |last| last.value)
    }
}

/// Deterministically compute per-vertex position deltas in Sculta Z-up scene space.
pub fn shape_deltas(vertices: &[[f64; 3]], spec: &ShapeSpec) -> Vec<[f32; 3]> {
    if vertices.is_empty() {
        return Vec::new();
    }

    if let ShapeKind::Deltas(d) = &spec.kind {
        let a = spec.amount as f32;
        return (0..vertices.len())
            .map(|i| {
                if i < d.len() {
                    [d[i][0] * a, d[i][1] * a, d[i][2] * a]
                } else {
                    [0.0, 0.0, 0.0]
                }
            })
            .collect();
    }

    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut any = false;
    for p in vertices {
        if p[0].is_finite() && p[1].is_finite() && p[2].is_finite() {
            for k in 0..3 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
            any = true;
        }
    }
    if !any {
        return vec![[0.0, 0.0, 0.0]; vertices.len()];
    }

    let c = [
        0.5 * (min[0] + max[0]),
        0.5 * (min[1] + max[1]),
        0.5 * (min[2] + max[2]),
    ];
    let h = max[2] - min[2];

    let mut out = Vec::with_capacity(vertices.len());
    for p in vertices {
        let d = match &spec.kind {
            ShapeKind::Offset(v) => [
                (spec.amount * v[0]) as f32,
                (spec.amount * v[1]) as f32,
                (spec.amount * v[2]) as f32,
            ],
            ShapeKind::Scale(s) => [
                ((p[0] - c[0]) * (s[0] - 1.0) * spec.amount) as f32,
                ((p[1] - c[1]) * (s[1] - 1.0) * spec.amount) as f32,
                ((p[2] - c[2]) * (s[2] - 1.0) * spec.amount) as f32,
            ],
            ShapeKind::Twist => {
                if !h.is_finite() || h <= 1e-12 {
                    [0.0, 0.0, 0.0]
                } else {
                    let u = (p[2] - min[2]) / h;
                    let angle = spec.amount * u;
                    let (sin_a, cos_a) = angle.sin_cos();
                    let dx = p[0] - c[0];
                    let dy = p[1] - c[1];
                    let rx = c[0] + dx * cos_a - dy * sin_a;
                    let ry = c[1] + dx * sin_a + dy * cos_a;
                    [(rx - p[0]) as f32, (ry - p[1]) as f32, 0.0]
                }
            }
            ShapeKind::Taper => {
                if !h.is_finite() || h <= 1e-12 {
                    [0.0, 0.0, 0.0]
                } else {
                    let u = (p[2] - min[2]) / h;
                    let factor = 1.0 - spec.amount * u;
                    let sx = c[0] + (p[0] - c[0]) * factor;
                    let sy = c[1] + (p[1] - c[1]) * factor;
                    [(sx - p[0]) as f32, (sy - p[1]) as f32, 0.0]
                }
            }
            ShapeKind::Deltas(_) => unreachable!(),
        };
        out.push(d);
    }
    out
}

fn gltf_pos_to_scene(p: [f64; 3], yup: bool, inv_mpu: f64) -> [f64; 3] {
    if yup {
        [p[0] * inv_mpu, -p[2] * inv_mpu, p[1] * inv_mpu]
    } else {
        [p[0] * inv_mpu, p[1] * inv_mpu, p[2] * inv_mpu]
    }
}

fn scene_delta_to_gltf(d: [f32; 3], yup: bool, mpu: f64) -> [f32; 3] {
    let x = f64::from(d[0]) * mpu;
    let y = f64::from(d[1]) * mpu;
    let z = f64::from(d[2]) * mpu;
    if yup {
        [x as f32, z as f32, (-y) as f32]
    } else {
        [x as f32, y as f32, z as f32]
    }
}

fn scalar_min_max(xs: &[f32]) -> (f32, f32) {
    let Some(&first) = xs.first() else {
        return (0.0, 0.0);
    };
    let mut lo = first;
    let mut hi = first;
    for &x in &xs[1..] {
        if x < lo {
            lo = x;
        }
        if x > hi {
            hi = x;
        }
    }
    (lo, hi)
}

/// Append glTF 2.0 morph targets (`targets`, `weights`, `extras.targetNames`) and `weights`
/// animation channels to an exported scene `.glb`.
///
/// Returns the input unchanged (byte-identical) when `shapes.keys.is_empty()`.
pub fn add_glb_shapes(
    glb: &[u8],
    shapes: &SceneShapes,
    yup: bool,
    mpu: f64,
) -> Result<Vec<u8>, String> {
    if !shapes.drivers.is_empty() {
        return Err("pose_shape: standard GLB does not encode a live pose driver; keep native scene for animated delivery".into());
    }
    if shapes.keys.is_empty() {
        return Ok(glb.to_vec());
    }

    let inv_mpu = if mpu.abs() > 1e-18 { 1.0 / mpu } else { 1.0 };

    // Collect distinct part names with shapes in deterministic first-seen order.
    let mut part_names: Vec<&str> = Vec::new();
    for spec in &shapes.keys {
        if !part_names.contains(&spec.part.as_str()) {
            part_names.push(spec.part.as_str());
        }
    }

    crate::export_opts::patch_glb_json_and_bin(glb, |root, bin| {
        if !root["bufferViews"].is_array() {
            root["bufferViews"] = json!([]);
        }
        if !root["accessors"].is_array() {
            root["accessors"] = json!([]);
        }

        for part_name in &part_names {
            let part_specs = shapes.part_shapes(part_name);
            if part_specs.is_empty() {
                continue;
            }

            let part_node_idx = root["nodes"]
                .as_array()
                .and_then(|nodes| {
                    nodes.iter().position(|n| {
                        n.get("name").and_then(|v| v.as_str()) == Some(*part_name)
                            && n.get("mesh").is_some()
                    })
                })
                .ok_or_else(|| {
                    format!("shape target '{part_name}' not found in exported scene")
                })?;

            let mesh_idx = root["nodes"][part_node_idx]["mesh"]
                .as_u64()
                .ok_or_else(|| {
                    format!("shape target '{part_name}' has invalid mesh index")
                })? as usize;

            let num_prims = root["meshes"]
                .as_array()
                .and_then(|m| m.get(mesh_idx))
                .and_then(|m| m.get("primitives"))
                .and_then(|p| p.as_array())
                .map_or(0, Vec::len);

            // Read all primitive POSITION vertices together so bounding-box center & height
            // reflect the whole part even when split across multiple materials.
            let mut all_verts_scene: Vec<[f64; 3]> = Vec::new();
            let mut prim_ranges: Vec<(usize, usize)> = Vec::with_capacity(num_prims);
            for prim_idx in 0..num_prims {
                let pos_acc_idx = root["meshes"][mesh_idx]["primitives"][prim_idx]["attributes"]
                    ["POSITION"]
                    .as_u64()
                    .ok_or_else(|| {
                        format!(
                            "shape target '{part_name}' primitive {prim_idx} missing POSITION attribute"
                        )
                    })? as usize;
                let positions = crate::rig::read_position_accessor(root, bin, pos_acc_idx)?;
                let start = all_verts_scene.len();
                for p in positions {
                    all_verts_scene.push(gltf_pos_to_scene(p, yup, inv_mpu));
                }
                prim_ranges.push((start, all_verts_scene.len() - start));
            }

            // Compute glTF-space deltas for each shape key across all vertices of the part.
            let mut all_deltas_gltf: Vec<Vec<[f32; 3]>> = Vec::with_capacity(part_specs.len());
            for spec in &part_specs {
                let deltas_scene = shape_deltas(&all_verts_scene, spec);
                let deltas_gltf: Vec<[f32; 3]> = deltas_scene
                    .into_iter()
                    .map(|d| scene_delta_to_gltf(d, yup, mpu))
                    .collect();
                all_deltas_gltf.push(deltas_gltf);
            }

            // Write morph target accessors & set `targets` on each primitive.
            for (prim_idx, &(start, len)) in prim_ranges.iter().enumerate() {
                let prim_keys: Vec<ShapeKey> = part_specs
                    .iter()
                    .enumerate()
                    .map(|(si, spec)| ShapeKey {
                        name: spec.name.clone(),
                        deltas: all_deltas_gltf[si][start..start + len].to_vec(),
                    })
                    .collect();
                let bounds = morph_min_max(&prim_keys);

                while bin.len() % 4 != 0 {
                    bin.push(0);
                }
                let first_acc = root["accessors"].as_array().map_or(0, Vec::len);
                let (targets_str, delta_bytes) = morph_targets_json(&prim_keys, first_acc);
                let targets_val: serde_json::Value = serde_json::from_str(&targets_str)
                    .map_err(|e| format!("glTF morph targets JSON: {e}"))?;

                let mut cursor = bin.len();
                bin.extend_from_slice(&delta_bytes);

                for (si, key) in prim_keys.iter().enumerate() {
                    let byte_len = key.deltas.len() * 12;
                    let bv_idx = root["bufferViews"].as_array().map_or(0, Vec::len);
                    if let Some(bvs) = root["bufferViews"].as_array_mut() {
                        bvs.push(json!({
                            "buffer": 0,
                            "byteOffset": cursor,
                            "byteLength": byte_len,
                            "target": 34962,
                        }));
                    }
                    cursor += byte_len;

                    let (lo, hi) = bounds[si];
                    if let Some(accs) = root["accessors"].as_array_mut() {
                        accs.push(json!({
                            "bufferView": bv_idx,
                            "componentType": 5126,
                            "count": key.deltas.len(),
                            "type": "VEC3",
                            "min": [lo[0], lo[1], lo[2]],
                            "max": [hi[0], hi[1], hi[2]],
                        }));
                    }
                }

                if let Some(prim_obj) = root["meshes"][mesh_idx]["primitives"]
                    .as_array_mut()
                    .and_then(|arr| arr.get_mut(prim_idx))
                    .and_then(|v| v.as_object_mut())
                {
                    prim_obj.insert("targets".into(), targets_val);
                }
            }

            // Set mesh `weights` and `extras.targetNames`.
            let target_names: Vec<&str> = part_specs.iter().map(|s| s.name.as_str()).collect();
            let init_weights: Vec<f64> = part_specs
                .iter()
                .map(|s| shapes.initial_weight_at_zero(part_name, &s.name))
                .collect();
            if let Some(mesh_obj) = root["meshes"]
                .as_array_mut()
                .and_then(|arr| arr.get_mut(mesh_idx))
                .and_then(|v| v.as_object_mut())
            {
                mesh_obj.insert("weights".into(), json!(init_weights));
                let extras = mesh_obj
                    .entry("extras")
                    .or_insert_with(|| json!({}));
                if let Some(extras_obj) = extras.as_object_mut() {
                    extras_obj.insert("targetNames".into(), json!(target_names));
                } else {
                    *extras = json!({ "targetNames": target_names });
                }
            }

            // If this part has any weight keys, append a `weights` animation channel.
            let mut times: Vec<f64> = shapes
                .weights
                .iter()
                .filter(|w| w.part == *part_name)
                .map(|w| w.t)
                .collect();
            if !times.is_empty() {
                times.sort_by(f64::total_cmp);
                times.dedup_by(|a, b| (*a - *b).abs() <= 1e-12);

                let times_f32: Vec<f32> = times.iter().map(|&t| t as f32).collect();
                let mut out_vals: Vec<f32> = Vec::with_capacity(times.len() * part_specs.len());
                for &t in &times {
                    for spec in &part_specs {
                        out_vals.push(shapes.eval_weight(part_name, &spec.name, t) as f32);
                    }
                }

                while bin.len() % 4 != 0 {
                    bin.push(0);
                }
                let in_offset = bin.len();
                for &tf in &times_f32 {
                    bin.extend_from_slice(&tf.to_le_bytes());
                }
                let in_len = times_f32.len() * 4;
                let in_bv_idx = root["bufferViews"].as_array().map_or(0, Vec::len);
                if let Some(bvs) = root["bufferViews"].as_array_mut() {
                    bvs.push(json!({
                        "buffer": 0,
                        "byteOffset": in_offset,
                        "byteLength": in_len,
                    }));
                }
                let (min_t, max_t) = scalar_min_max(&times_f32);
                let in_acc_idx = root["accessors"].as_array().map_or(0, Vec::len);
                if let Some(accs) = root["accessors"].as_array_mut() {
                    accs.push(json!({
                        "bufferView": in_bv_idx,
                        "componentType": 5126,
                        "count": times_f32.len(),
                        "type": "SCALAR",
                        "min": [min_t],
                        "max": [max_t],
                    }));
                }

                let out_offset = bin.len();
                for &wf in &out_vals {
                    bin.extend_from_slice(&wf.to_le_bytes());
                }
                let out_len = out_vals.len() * 4;
                let out_bv_idx = root["bufferViews"].as_array().map_or(0, Vec::len);
                if let Some(bvs) = root["bufferViews"].as_array_mut() {
                    bvs.push(json!({
                        "buffer": 0,
                        "byteOffset": out_offset,
                        "byteLength": out_len,
                    }));
                }
                let (min_w, max_w) = scalar_min_max(&out_vals);
                let out_acc_idx = root["accessors"].as_array().map_or(0, Vec::len);
                if let Some(accs) = root["accessors"].as_array_mut() {
                    accs.push(json!({
                        "bufferView": out_bv_idx,
                        "componentType": 5126,
                        "count": out_vals.len(),
                        "type": "SCALAR",
                        "min": [min_w],
                        "max": [max_w],
                    }));
                }

                if !root["animations"].is_array() {
                    root["animations"] = json!([]);
                }
                let anim_idx = root["animations"]
                    .as_array()
                    .and_then(|anims| {
                        anims
                            .iter()
                            .position(|a| a.get("name").and_then(|v| v.as_str()) == Some("sculta"))
                    });
                let anim_idx = match anim_idx {
                    Some(i) => i,
                    None => {
                        let idx = root["animations"].as_array().map_or(0, Vec::len);
                        if let Some(anims) = root["animations"].as_array_mut() {
                            anims.push(json!({
                                "name": "sculta",
                                "channels": [],
                                "samplers": [],
                            }));
                        }
                        idx
                    }
                };

                if let Some(anim_obj) = root["animations"]
                    .as_array_mut()
                    .and_then(|arr| arr.get_mut(anim_idx))
                    .and_then(|v| v.as_object_mut())
                {
                    let samplers = anim_obj
                        .entry("samplers")
                        .or_insert_with(|| json!([]));
                    let sampler_idx = samplers.as_array().map_or(0, Vec::len);
                    if let Some(s_arr) = samplers.as_array_mut() {
                        s_arr.push(json!({
                            "input": in_acc_idx,
                            "interpolation": "LINEAR",
                            "output": out_acc_idx,
                        }));
                    }
                    let channels = anim_obj
                        .entry("channels")
                        .or_insert_with(|| json!([]));
                    if let Some(c_arr) = channels.as_array_mut() {
                        c_arr.push(json!({
                            "sampler": sampler_idx,
                            "target": {
                                "node": part_node_idx,
                                "path": "weights",
                            },
                        }));
                    }
                }
            }
        }

        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_validation_enforces_name_uniqueness_and_limit() {
        let mut s = SceneShapes::default();
        assert!(s
            .add_shape(ShapeSpec {
                part: "box".into(),
                name: "".into(),
                kind: ShapeKind::Twist,
                amount: 1.0,
            })
            .is_err());
        assert!(s
            .add_shape(ShapeSpec {
                part: "box".into(),
                name: "bad-name".into(),
                kind: ShapeKind::Twist,
                amount: 1.0,
            })
            .is_err());
        assert!(s
            .add_shape(ShapeSpec {
                part: "box".into(),
                name: "a".repeat(33),
                kind: ShapeKind::Twist,
                amount: 1.0,
            })
            .is_err());

        for i in 0..MAX_SHAPES_PER_PART {
            s.add_shape(ShapeSpec {
                part: "box".into(),
                name: format!("k{i}"),
                kind: ShapeKind::Offset([1.0, 0.0, 0.0]),
                amount: 1.0,
            })
            .unwrap();
        }
        assert!(s
            .add_shape(ShapeSpec {
                part: "box".into(),
                name: "k0".into(),
                kind: ShapeKind::Twist,
                amount: 1.0,
            })
            .is_err());
        assert!(s
            .add_shape(ShapeSpec {
                part: "box".into(),
                name: "k_extra".into(),
                kind: ShapeKind::Twist,
                amount: 1.0,
            })
            .is_err());
    }

    #[test]
    fn weight_validation_and_linear_interpolation() {
        let mut s = SceneShapes::default();
        s.add_shape(ShapeSpec {
            part: "box".into(),
            name: "s1".into(),
            kind: ShapeKind::Offset([1.0, 0.0, 0.0]),
            amount: 1.0,
        })
        .unwrap();

        assert_eq!(s.eval_weight("box", "s1", 0.5), 0.0);

        s.add_weight(WeightKey {
            part: "box".into(),
            shape: "s1".into(),
            t: 1.0,
            value: 0.2,
        })
        .unwrap();
        s.add_weight(WeightKey {
            part: "box".into(),
            shape: "s1".into(),
            t: 3.0,
            value: 1.0,
        })
        .unwrap();

        assert!(s
            .add_weight(WeightKey {
                part: "box".into(),
                shape: "s1".into(),
                t: 2.0,
                value: 0.5,
            })
            .is_err());

        assert!((s.eval_weight("box", "s1", 0.0) - 0.2).abs() < 1e-9);
        assert!((s.eval_weight("box", "s1", 2.0) - 0.6).abs() < 1e-9);
        assert!((s.eval_weight("box", "s1", 5.0) - 1.0).abs() < 1e-9);
        assert_eq!(s.initial_weight_at_zero("box", "s1"), 0.0);
    }

    #[test]
    fn shape_deltas_twist_and_taper_behave_deterministically() {
        let verts = [
            [-1.0, -1.0, 0.0],
            [1.0, -1.0, 0.0],
            [1.0, 1.0, 0.0],
            [-1.0, 1.0, 0.0],
            [-1.0, -1.0, 2.0],
            [1.0, -1.0, 2.0],
            [1.0, 1.0, 2.0],
            [-1.0, 1.0, 2.0],
        ];
        let twist = ShapeSpec {
            part: "b".into(),
            name: "tw".into(),
            kind: ShapeKind::Twist,
            amount: std::f64::consts::FRAC_PI_2,
        };
        let d_tw = shape_deltas(&verts, &twist);
        assert_eq!(d_tw, shape_deltas(&verts, &twist));
        for d in &d_tw[0..4] {
            assert_eq!(*d, [0.0, 0.0, 0.0]);
        }
        for d in &d_tw[4..8] {
            assert!(d[0].abs() > 0.1 || d[1].abs() > 0.1);
            assert_eq!(d[2], 0.0);
        }

        let taper = ShapeSpec {
            part: "b".into(),
            name: "tp".into(),
            kind: ShapeKind::Taper,
            amount: 0.5,
        };
        let d_tp = shape_deltas(&verts, &taper);
        for d in &d_tp[0..4] {
            assert_eq!(*d, [0.0, 0.0, 0.0]);
        }
        for (p, d) in verts[4..8].iter().zip(&d_tp[4..8]) {
            let new_r = (p[0] + f64::from(d[0])).hypot(p[1] + f64::from(d[1]));
            let old_r = p[0].hypot(p[1]);
            assert!(new_r < old_r, "taper top face must move inward");
        }
    }
}
