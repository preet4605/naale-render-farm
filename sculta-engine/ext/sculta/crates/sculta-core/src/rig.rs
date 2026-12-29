//! Skeletal rigging, automatic skin weights, FABRIK IK, and glTF 2.0 `.glb` skin export.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};

use sculta_anim::constraints::Trs as AnimTrs;
use sculta_anim::rig::{
    fabrik, fabrik_limited, mat4_inverse_affine, skin_positions, skin_positions_dqs, trs_to_mat4,
    Bone, Skeleton,
};
use sculta_anim::weights::{geodesic_voxel_weights, smooth_weights};
use serde_json::json;

pub use sculta_anim::autorig::AutoRigTemplate;
pub use sculta_anim::bvh::BvhMap;
pub use sculta_anim::rig::{JointLimit, VertexSkin};

use crate::anim::{quat_to_euler_xyz_deg, AnimProp, SceneAnim};

const MAX_BONES: usize = 1024;

/// Scene-level skeleton and skinning bindings exported to glTF 2.0 `skins`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SceneRig {
    pub bones: Vec<BoneSpec>,
    pub skins: Vec<SkinSpec>,
    pub imported_weights: HashMap<String, Vec<VertexSkin>>,
    pub imported_rest_rot: HashMap<String, [f64; 4]>,
}

/// A single bone in Sculta Z-up model space (rest world coordinates).
#[derive(Debug, Clone, PartialEq)]
pub struct BoneSpec {
    pub name: String,
    pub parent: Option<String>,
    /// Bone head position in scene units (rest world).
    pub head: [f64; 3],
    /// Optional explicit bone tail position in scene units (rest world).
    pub tail: Option<[f64; 3]>,
}

/// Skinning deformation mode for a bound part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SkinMode {
    #[default]
    Lbs,
    Dqs,
}

/// Automatic skin-weight computation method for a bound part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WeightMethod {
    #[default]
    Distance,
    Geodesic,
    Imported,
}

/// Binding of a named part to all bones of the scene rig.
#[derive(Debug, Clone, PartialEq)]
pub struct SkinSpec {
    pub part: String,
    pub skinning: SkinMode,
    pub method: WeightMethod,
    pub max_influences: usize,
    pub smooth: u32,
    pub res: u32,
    /// Optional named bone allow-list for distance weighting. Empty preserves legacy behavior.
    pub bones: Vec<String>,
}

impl SkinSpec {
    /// Construct a `SkinSpec` with default LBS distance skinning parameters.
    pub fn new(part: impl Into<String>) -> Self {
        Self {
            part: part.into(),
            skinning: SkinMode::Lbs,
            method: WeightMethod::Distance,
            max_influences: 4,
            smooth: 0,
            res: 64,
            bones: Vec::new(),
        }
    }
}

impl SceneRig {
    /// Add or replace a bone.
    ///
    /// - Name must be non-empty.
    /// - Parent (if specified) must already exist and not equal `spec.name`.
    /// - At most 128 bones are allowed.
    /// - An existing bone with the same name is replaced in place only if its parent is unchanged.
    pub fn add_bone(&mut self, spec: BoneSpec) -> Result<(), String> {
        if spec.name.trim().is_empty() {
            return Err("bone name must not be empty".into());
        }
        if let Some(ref parent) = spec.parent {
            if parent == &spec.name {
                return Err(format!("bone '{}' cannot be its own parent", spec.name));
            }
            if !self.bones.iter().any(|b| b.name == *parent) {
                return Err(format!("unknown parent bone '{parent}'"));
            }
        }
        if let Some(idx) = self.bones.iter().position(|b| b.name == spec.name) {
            if self.bones[idx].parent != spec.parent {
                return Err(format!(
                    "bone '{}' already exists with a different parent",
                    spec.name
                ));
            }
            self.bones[idx] = spec;
            return Ok(());
        }
        if self.bones.len() >= MAX_BONES {
            return Err(format!("rig exceeds maximum of {MAX_BONES} bones"));
        }
        self.bones.push(spec);
        Ok(())
    }

    /// Return the rest world tail position of bone `i` in scene units.
    ///
    /// Uses explicit `tail` if present, else the `head` of the first child bone,
    /// else `head + normalized(head - parent.head) * 0.1 * len` (or `head + (0, 0, 0.1)` for roots).
    pub fn bone_tail(&self, i: usize) -> [f64; 3] {
        let Some(bone) = self.bones.get(i) else {
            return [0.0, 0.0, 0.1];
        };
        if let Some(t) = bone.tail {
            return t;
        }
        if let Some(child) = self
            .bones
            .iter()
            .find(|b| b.parent.as_deref() == Some(bone.name.as_str()))
        {
            return child.head;
        }
        if let Some(ref parent_name) = bone.parent {
            if let Some(parent) = self.bones.iter().find(|b| b.name == *parent_name) {
                let d = [
                    bone.head[0] - parent.head[0],
                    bone.head[1] - parent.head[1],
                    bone.head[2] - parent.head[2],
                ];
                let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                if len.is_finite() && len > 1e-12 {
                    let s = 0.1; // normalized(d) * 0.1 * len == d * 0.1
                    return [
                        bone.head[0] + d[0] * s,
                        bone.head[1] + d[1] * s,
                        bone.head[2] + d[2] * s,
                    ];
                }
            }
        }
        [bone.head[0], bone.head[1], bone.head[2] + 0.1]
    }

    /// Bind a named part to the rig (deduplicated).
    pub fn add_skin(&mut self, part: impl Into<String>) {
        let part = part.into();
        if !self.skins.iter().any(|s| s.part == part) {
            self.skins.push(SkinSpec::new(part));
        }
    }

    /// Bind or replace a part's skinning specification.
    pub fn set_skin(&mut self, spec: SkinSpec) {
        if let Some(existing) = self.skins.iter_mut().find(|s| s.part == spec.part) {
            *existing = spec;
        } else {
            self.skins.push(spec);
        }
    }

    pub fn has_bone(&self, name: &str) -> bool {
        self.bones.iter().any(|b| b.name == name)
    }

    pub fn bone_index(&self, name: &str) -> Option<usize> {
        self.bones.iter().position(|b| b.name == name)
    }
}

/// Per-vertex distance weights against bone segments (head -> bone_tail), top-4, w = 1/(d+1e-4)^2 normalized.
pub(crate) fn distance_weights(
    segments: &[([f64; 3], [f64; 3])],
    positions: &[[f64; 3]],
) -> Vec<VertexSkin> {
    let mut dists: Vec<(f64, usize)> = Vec::with_capacity(segments.len());
    let mut out = Vec::with_capacity(positions.len());

    for &p in positions {
        dists.clear();
        for (b_idx, &(a, b)) in segments.iter().enumerate() {
            let d = point_to_segment_dist(p, a, b);
            dists.push((d, b_idx));
        }
        dists.sort_by(|lhs, rhs| lhs.0.total_cmp(&rhs.0).then_with(|| lhs.1.cmp(&rhs.1)));

        let take = dists.len().min(4);
        let mut pairs: [(u16, f64); 4] = [(0, 0.0); 4];
        let mut sum = 0.0_f64;
        for k in 0..take {
            let (d, b_idx) = dists[k];
            let denom = d + 1e-4;
            let w = 1.0 / (denom * denom);
            pairs[k] = (b_idx as u16, w);
            sum += w;
        }
        if sum > 0.0 && sum.is_finite() {
            for item in pairs.iter_mut().take(take) {
                item.1 /= sum;
            }
        }
        pairs[..take].sort_by(|a, b| b.1.total_cmp(&a.1));

        out.push(VertexSkin {
            joints: [pairs[0].0, pairs[1].0, pairs[2].0, pairs[3].0],
            weights: [
                pairs[0].1 as f32,
                pairs[1].1 as f32,
                pairs[2].1 as f32,
                pairs[3].1 as f32,
            ],
        });
    }

    out
}

/// Resolve named region binding to the native skeleton. Reject unsupported
/// modes instead of silently leaking weights into surrounding body regions.
pub fn scoped_skin_indices(rig: &SceneRig, spec: &SkinSpec) -> Result<Vec<usize>, String> {
    if spec.bones.is_empty() { return Ok(Vec::new()); }
    if spec.method != WeightMethod::Distance || spec.smooth != 0 {
        return Err(format!("skin '{}': scoped bones require distance method and smooth=0",spec.part));
    }
    let mut ids=Vec::with_capacity(spec.bones.len());
    for n in &spec.bones {
        let idx=rig.bone_index(n).ok_or_else(||format!("skin '{}': unknown scoped bone '{}'",spec.part,n))?;
        if ids.contains(&idx) {
            return Err(format!("skin '{}': duplicate scoped bone '{}'",spec.part,n));
        }
        ids.push(idx);
    }
    // Deterministic tie handling in original hierarchy order.
    ids.sort_unstable();
    Ok(ids)
}

fn scoped_distance_weights(segments:&[([f64;3],[f64;3])],rest:&[[f64;3]],scope:&[usize])
    -> Vec<VertexSkin> {
    if scope.is_empty() { return distance_weights(segments,rest); }
    let restricted:Vec<_>=scope.iter().map(|&i|segments[i]).collect();
    let mut weights=distance_weights(&restricted,rest);
    for v in &mut weights {
        for k in 0..4 {
            if v.weights[k]>0. { v.joints[k]=scope[v.joints[k] as usize] as u16; }
        }
    }
    weights
}

const MAX_SKIN_WEIGHT_CACHE_ENTRIES: usize = 64;

static SKIN_WEIGHT_CACHE: OnceLock<Mutex<HashMap<u64, Arc<Vec<VertexSkin>>>>> = OnceLock::new();

fn truncate_and_renormalize(weights: &mut [VertexSkin], max_influences: usize) {
    let keep = max_influences.clamp(1, 4);
    if keep >= 4 {
        return;
    }
    for vs in weights.iter_mut() {
        for k in keep..4 {
            vs.joints[k] = 0;
            vs.weights[k] = 0.0;
        }
        let sum: f32 = vs.weights[..keep].iter().sum();
        if sum > 0.0 && sum.is_finite() {
            for k in 0..keep {
                vs.weights[k] /= sum;
            }
        }
    }
}

fn skin_weight_cache_key(
    part: &str,
    rest: &[[f64; 3]],
    tris: &[[u32; 3]],
    segments: &[([f64; 3], [f64; 3])],
    spec: &SkinSpec,
    scope: &[usize],
) -> u64 {
    let mut h = DefaultHasher::new();
    part.hash(&mut h);
    rest.len().hash(&mut h);
    for p in rest {
        for c in p {
            c.to_bits().hash(&mut h);
        }
    }
    tris.len().hash(&mut h);
    for tri in tris {
        tri.hash(&mut h);
    }
    segments.len().hash(&mut h);
    for (a, b) in segments {
        for c in a {
            c.to_bits().hash(&mut h);
        }
        for c in b {
            c.to_bits().hash(&mut h);
        }
    }
    (spec.skinning as u8).hash(&mut h);
    (spec.method as u8).hash(&mut h);
    spec.max_influences.hash(&mut h);
    spec.smooth.hash(&mut h);
    spec.res.hash(&mut h);
    scope.hash(&mut h);
    h.finish()
}

fn compute_cached_weights(
    part: &str,
    rest: &[[f64; 3]],
    rest_f32: &[[f32; 3]],
    tris: &[[u32; 3]],
    segments: &[([f64; 3], [f64; 3])],
    n_bones: usize,
    spec: &SkinSpec,
    scope: &[usize],
) -> Result<Arc<Vec<VertexSkin>>, String> {
    let key = skin_weight_cache_key(part, rest, tris, segments, spec, scope);
    let cache = SKIN_WEIGHT_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    {
        let guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(hit) = guard.get(&key) {
            return Ok(Arc::clone(hit));
        }
    }

    let max_inf = spec.max_influences.clamp(1, 4);
    let mut w = match spec.method {
        WeightMethod::Geodesic if !tris.is_empty() => {
            let segs_f32: Vec<([f32; 3], [f32; 3])> = segments
                .iter()
                .map(|(a, b)| {
                    (
                        [a[0] as f32, a[1] as f32, a[2] as f32],
                        [b[0] as f32, b[1] as f32, b[2] as f32],
                    )
                })
                .collect();
            geodesic_voxel_weights(rest_f32, tris, &segs_f32, spec.res, 0.5, max_inf)
                .map_err(|e| format!("skin '{part}': {e}"))?
        }
        WeightMethod::Distance | WeightMethod::Geodesic => {
            let mut dw = scoped_distance_weights(segments, rest, scope);
            if max_inf < 4 {
                truncate_and_renormalize(&mut dw, max_inf);
            }
            dw
        }
        WeightMethod::Imported => unreachable!("Imported weights bypass compute_cached_weights"),
    };

    if spec.smooth > 0 && !tris.is_empty() {
        smooth_weights(&mut w, n_bones, tris, spec.smooth, 0.5, max_inf);
    }

    let arc = Arc::new(w);
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    if guard.len() > MAX_SKIN_WEIGHT_CACHE_ENTRIES {
        guard.clear();
    }
    guard.insert(key, Arc::clone(&arc));
    Ok(arc)
}

// The GLB importer currently expresses rigid joint deltas in world-aligned
// bind bases (see parse_glb_animations). For a valid rigid bind hierarchy,
// flat identity rest rotations are a coordinate-basis choice, not missing
// rotations to be applied a second time. General inverse bind matrices,
// non-rigid scales and animated non-joint ancestors need a separate design.
fn build_skeleton_and_pose(rig: &SceneRig, anim: &SceneAnim, t: f64) -> (Skeleton, Vec<AnimTrs>) {
    let bones: Vec<Bone> = rig
        .bones
        .iter()
        .map(|b| {
            let parent = b.parent.as_deref().and_then(|pname| rig.bone_index(pname));
            let local_t = if let Some(p_idx) = parent {
                let ph = rig.bones[p_idx].head;
                [b.head[0] - ph[0], b.head[1] - ph[1], b.head[2] - ph[2]]
            } else {
                b.head
            };
            Bone {
                name: b.name.clone(),
                parent,
                rest: AnimTrs {
                    t: [local_t[0] as f32, local_t[1] as f32, local_t[2] as f32],
                    r: [0.0, 0.0, 0.0, 1.0],
                    s: [1.0, 1.0, 1.0],
                },
            }
        })
        .collect();

    let mut pose_local = Vec::with_capacity(bones.len());
    for (i, b) in rig.bones.iter().enumerate() {
        let p = anim.keyed_pose_at(&b.name, t);
        let mut lt = bones[i].rest.t;
        if p.has_pos {
            lt[0] += p.pos[0] as f32;
            lt[1] += p.pos[1] as f32;
            lt[2] += p.pos[2] as f32;
        }
        let r_f64 = if p.has_rot {
            p.rot
        } else {
            [0.0, 0.0, 0.0, 1.0]
        };
        let r = [
            r_f64[0] as f32,
            r_f64[1] as f32,
            r_f64[2] as f32,
            r_f64[3] as f32,
        ];
        let s = if p.has_scale {
            [p.scale[0] as f32, p.scale[1] as f32, p.scale[2] as f32]
        } else {
            [1.0, 1.0, 1.0]
        };
        pose_local.push(AnimTrs { t: lt, r, s });
    }

    (Skeleton { bones }, pose_local)
}

fn transform_point_mat4(m: &[f32; 16], p: [f64; 3]) -> [f64; 3] {
    let hx = p[0] as f32;
    let hy = p[1] as f32;
    let hz = p[2] as f32;
    let x = m[0] * hx + m[4] * hy + m[8] * hz + m[12];
    let y = m[1] * hx + m[5] * hy + m[9] * hz + m[13];
    let z = m[2] * hx + m[6] * hy + m[10] * hz + m[14];
    [f64::from(x), f64::from(y), f64::from(z)]
}

/// Evaluate the world-space head position (Z-up scene units) of `bone` at time `t`.
/// Returns `None` if `bone` does not exist in `rig` or pose evaluation fails.
pub fn bone_world_head_at(
    rig: &SceneRig,
    anim: &SceneAnim,
    bone: &str,
    t: f64,
) -> Option<[f64; 3]> {
    let idx = rig.bone_index(bone)?;
    let (skeleton, pose_local) = build_skeleton_and_pose(rig, anim, t);
    let mats = skeleton.pose_matrices(&pose_local).ok()?;
    let m = mats.get(idx)?;
    Some(transform_point_mat4(m, rig.bones[idx].head))
}

/// Evaluate the world-space `(name, head, tail)` segment for every bone at time `t`.
pub fn bone_world_segments_at(
    rig: &SceneRig,
    anim: &SceneAnim,
    t: f64,
) -> Result<Vec<(String, [f64; 3], [f64; 3])>, String> {
    if rig.bones.is_empty() {
        return Ok(Vec::new());
    }
    let (skeleton, pose_local) = build_skeleton_and_pose(rig, anim, t);
    let mats = skeleton.pose_matrices(&pose_local)?;
    let mut out = Vec::with_capacity(rig.bones.len());
    for (idx, bone) in rig.bones.iter().enumerate() {
        let m = &mats[idx];
        let world_head = transform_point_mat4(m, bone.head);
        let world_tail = transform_point_mat4(m, rig.bone_tail(idx));
        out.push((bone.name.clone(), world_head, world_tail));
    }
    Ok(out)
}

/// Use this one computation for both deformation and portable skin export.
/// Positions and connectivity MUST belong to the unsplit native source mesh, in
/// native scene units. Computing on UV/material-split glTF vertices changes the
/// neighborhood, and computing after unit conversion changes distance epsilon.
fn effective_weights(
    rig: &SceneRig, spec: &SkinSpec, rest: &[[f64; 3]], rest_f32: &[[f32; 3]],
    tris: &[[u32; 3]],
) -> Result<Arc<Vec<VertexSkin>>, String> {
    let part = &spec.part;
    let scope = scoped_skin_indices(rig,spec)?;
    let weights = if spec.method == WeightMethod::Imported {
        let raw = rig
            .imported_weights
            .get(part.as_str())
            .ok_or_else(|| format!("skin '{part}': missing imported weights"))?;
        if raw.len() != rest.len() {
            return Err(format!(
                "skin '{part}': imported weights have {} entries but the part has {} vertices",
                raw.len(),
                rest.len()
            ));
        }
        let mut w = raw.clone();
        let max_inf = spec.max_influences.clamp(1, 4);
        if max_inf < 4 {
            truncate_and_renormalize(&mut w, max_inf);
        }
        if spec.smooth > 0 && !tris.is_empty() {
            smooth_weights(&mut w, rig.bones.len(), tris, spec.smooth, 0.5, max_inf);
        }
        Arc::new(w)
    } else {
        let segments: Vec<([f64; 3], [f64; 3])> = (0..rig.bones.len())
            .map(|i| (rig.bones[i].head, rig.bone_tail(i)))
            .collect();
        compute_cached_weights(
            part,
            rest,
            rest_f32,
            tris,
            &segments,
            rig.bones.len(),
            spec,
            &scope,
        )?
    };

    Ok(weights)
}

/// Original face triangulation, before scattering weights over exported seams.
pub fn skin_mesh_triangles(mesh: &crate::mesh::PolyMesh) -> Vec<[u32; 3]> {
    (0..mesh.faces.len()).flat_map(|f| mesh.triangulate_face(f).into_iter()
        .map(|t| [t[0] as u32, t[1] as u32, t[2] as u32])).collect()
}

/// Includes shared mesh instances, but skinning (native and portable) requires
/// identity placement at bind. A shifted/rotated instance needs rebinding.
pub(crate) fn bind_mesh<'a>(scene:&'a crate::scene::Scene, part:&str) -> Result<&'a crate::mesh::PolyMesh,String> {
    let node=scene.placed_nodes().find(|n|n.name==part).ok_or_else(||format!("skin '{part}': source mesh missing"))?;
    if !node.trs.is_identity(){return Err(format!("skin '{part}': export requires identity mesh/group transforms"));}
    Ok(node.mesh)
}
/// Resolved native rows in source-vertex order. Strictly validate raw imported
/// weights before smoothing/truncation; invalid data may not be hidden by a bake.
pub fn portable_mesh_weights(
    scene: &crate::scene::Scene, spec: &SkinSpec,
) -> Result<Arc<Vec<VertexSkin>>, String> {
    let rig = &scene.rig;
    let err = |why: &str| format!("skin '{}': {why}", spec.part);
    if spec.skinning != SkinMode::Lbs {
        return Err(err("DQS has no standard glTF linear-blend equivalent"));
    }
    if !(1..=4).contains(&spec.max_influences) || spec.smooth > 20 ||
       !(16..=256).contains(&spec.res) { return Err(err("invalid influence count, smoothing or resolution")); }
    if spec.method != WeightMethod::Imported &&
       (!scene.shapes.part_shapes(&spec.part).is_empty() || scene.vertex_cache.has_part(&spec.part)) {
        return Err(err("animated rest geometry can change procedural weights; fixed GLB skin refused"));
    }
    let mesh = bind_mesh(scene,&spec.part)?;
    let valid = |row: &VertexSkin| row.weights.iter().all(|w| w.is_finite() && *w >= 0.) &&
        (row.weights.iter().map(|&v|f64::from(v)).sum::<f64>()-1.).abs()
            <= 2e-7 * row.weights.iter().filter(|&&w|w>0.).count() as f64 &&
        row.joints.iter().zip(&row.weights).all(|(&j,&w)| w == 0. || (j as usize) < rig.bones.len()) &&
        (0..4).all(|i| row.weights[i]==0. || (0..i).all(|j|row.weights[j]==0. || row.joints[i]!=row.joints[j]));
    if spec.method == WeightMethod::Imported {
        let raw = rig.imported_weights.get(&spec.part).ok_or_else(|| err("missing source weights"))?;
        if raw.len()!=mesh.verts.len() { return Err(err("source mesh vertex count changed; rebind before export")); }
        if !raw.iter().all(valid) { return Err(err("invalid normalized source influences (including duplicate positive joints)")); }
    }
    let rest: Vec<_> = mesh.verts.iter().map(|v|v.to_array()).collect();
    let rest_f32: Vec<_> = rest.iter().map(|v|v.map(|c|c as f32)).collect();
    if rest_f32.iter().flatten().any(|c|!c.is_finite()) { return Err(err("non-finite source position")); }
    let tris = skin_mesh_triangles(mesh);
    let rows = effective_weights(rig, spec, &rest, &rest_f32, &tris)?;
    if rows.len()!=rest.len() || !rows.iter().all(valid) { return Err(err("invalid normalized resolved influences")); }
    Ok(rows)
}

/// Deform `rest` (world-space Z-up vertex positions of `part`) with skinning at time `t`.
/// Returns Ok(None) when `part` is not bound by skin() or the rig has no bones.
pub fn skin_part_positions(
    rig: &SceneRig,
    anim: &SceneAnim,
    part: &str,
    rest: &[[f64; 3]],
    tris: &[[u32; 3]],
    t: f64,
) -> Result<Option<Vec<[f64; 3]>>, String> {
    let Some(spec) = rig.skins.iter().find(|s| s.part == part) else {
        return Ok(None);
    };
    if rig.bones.is_empty() {
        return Ok(None);
    }

    let rest_f32: Vec<[f32; 3]> = rest
        .iter()
        .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
        .collect();
    let weights = effective_weights(rig, spec, rest, &rest_f32, tris)?;
    let (skeleton, pose_local) = build_skeleton_and_pose(rig, anim, t);
    let deformed = match spec.skinning {
        SkinMode::Lbs => skin_positions(&skeleton, &pose_local, &rest_f32, &weights)?,
        SkinMode::Dqs => skin_positions_dqs(&skeleton, &pose_local, &rest_f32, &weights)?,
    };
    Ok(Some(
        deformed
            .into_iter()
            .map(|p| [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])])
            .collect(),
    ))
}

fn to_gltf_pos_f64(v: [f64; 3], yup: bool, mpu: f64) -> [f64; 3] {
    let x = v[0] * mpu;
    let y = v[1] * mpu;
    let z = v[2] * mpu;
    if yup {
        [x, z, -y]
    } else {
        [x, y, z]
    }
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dist3(a: [f64; 3], b: [f64; 3]) -> f64 {
    let d = sub3(a, b);
    dot3(d, d).sqrt()
}

fn normalize3(v: [f64; 3]) -> Option<[f64; 3]> {
    let len = dot3(v, v).sqrt();
    if !len.is_finite() || len <= 1e-12 {
        return None;
    }
    Some([v[0] / len, v[1] / len, v[2] / len])
}

fn point_to_segment_dist(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let ab = sub3(b, a);
    let ap = sub3(p, a);
    let len_sq = dot3(ab, ab);
    let t = if len_sq <= 1e-24 {
        0.0
    } else {
        (dot3(ap, ab) / len_sq).clamp(0.0, 1.0)
    };
    let closest = [a[0] + t * ab[0], a[1] + t * ab[1], a[2] + t * ab[2]];
    dist3(p, closest)
}

fn shortest_arc_quat(from: [f64; 3], to: [f64; 3]) -> [f64; 4] {
    let (Some(a), Some(b)) = (normalize3(from), normalize3(to)) else {
        return [0.0, 0.0, 0.0, 1.0];
    };
    let d = dot3(a, b).clamp(-1.0, 1.0);
    if d > 1.0 - 1e-12 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    if d < -1.0 + 1e-12 {
        let fallback = if a[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let axis = normalize3(cross3(a, fallback)).unwrap_or([0.0, 0.0, 1.0]);
        return [axis[0], axis[1], axis[2], 0.0];
    }
    let c = cross3(a, b);
    let w = 1.0 + d;
    let len = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2] + w * w).sqrt();
    if !len.is_finite() || len <= 1e-12 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    [c[0] / len, c[1] / len, c[2] / len, w / len]
}

fn quat_mul_f64(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

fn quat_conj_f64(q: [f64; 4]) -> [f64; 4] {
    [-q[0], -q[1], -q[2], q[3]]
}

fn perp_component(v: [f64; 3], unit_axis: [f64; 3]) -> [f64; 3] {
    let along = dot3(v, unit_axis);
    [
        v[0] - along * unit_axis[0],
        v[1] - along * unit_axis[1],
        v[2] - along * unit_axis[2],
    ]
}

/// Solve FABRIK IK for a parent->child bone chain and write `Rot` keyframes at time `t`.
///
/// Returns `Ok(reached)` where `reached` indicates whether the end effector reached within tolerance.
/// An unreachable target still writes the stretched solution.
pub fn solve_ik_to_anim(
    rig: &SceneRig,
    anim: &mut SceneAnim,
    chain: &[String],
    target: [f64; 3],
    pole: Option<[f64; 3]>,
    t: f32,
    ease: &str,
) -> Result<bool, String> {
    solve_ik_impl(rig, anim, chain, target, pole, None, t, ease)
}

/// Solve constrained FABRIK IK with per-joint angular limits and write `Rot` keyframes at time `t`.
///
/// Delegates to [`solve_ik_to_anim`] when `limits` is empty or all `JointLimit::None`.
pub fn solve_ik_limited_to_anim(
    rig: &SceneRig,
    anim: &mut SceneAnim,
    chain: &[String],
    target: [f64; 3],
    pole: Option<[f64; 3]>,
    limits: &[JointLimit],
    t: f32,
    ease: &str,
) -> Result<bool, String> {
    if limits.is_empty() || limits.iter().all(|l| matches!(l, JointLimit::None)) {
        return solve_ik_to_anim(rig, anim, chain, target, pole, t, ease);
    }
    solve_ik_impl(rig, anim, chain, target, pole, Some(limits), t, ease)
}

#[allow(clippy::too_many_arguments)]
fn solve_ik_impl(
    rig: &SceneRig,
    anim: &mut SceneAnim,
    chain: &[String],
    target: [f64; 3],
    pole: Option<[f64; 3]>,
    limits: Option<&[JointLimit]>,
    t: f32,
    ease: &str,
) -> Result<bool, String> {
    if chain.len() < 2 {
        return Err("ik chain requires at least 2 bones".into());
    }
    let mut bone_indices = Vec::with_capacity(chain.len());
    for (k, name) in chain.iter().enumerate() {
        let Some(idx) = rig.bone_index(name) else {
            return Err(format!("unknown bone '{name}' in ik chain"));
        };
        if k > 0 {
            let expected_parent = chain[k - 1].as_str();
            if rig.bones[idx].parent.as_deref() != Some(expected_parent) {
                return Err(format!(
                    "ik chain bone '{name}' must have parent '{expected_parent}'"
                ));
            }
        }
        bone_indices.push(idx);
    }

    let m = bone_indices.len();
    let mut rest_pts: Vec<[f64; 3]> = Vec::with_capacity(m + 1);
    for &idx in &bone_indices {
        rest_pts.push(rig.bones[idx].head);
    }
    let last_idx = bone_indices[m - 1];
    rest_pts.push(rig.bone_tail(last_idx));

    let mut total_len = 0.0_f64;
    for i in 0..m {
        total_len += dist3(rest_pts[i], rest_pts[i + 1]);
    }
    let tol = if total_len > 1e-9 {
        (1e-3 * total_len) as f32
    } else {
        1e-4
    };

    let mut solved_f32: Vec<[f32; 3]> = rest_pts
        .iter()
        .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
        .collect();
    if let Some(pole_pt) = pole {
        if m >= 2 && total_len > 1e-9 {
            let root = rest_pts[0];
            let chord = sub3(target, root);
            let chord_len = dot3(chord, chord).sqrt();
            if chord_len >= 1e-9 {
                let axis = [chord[0] / chord_len, chord[1] / chord_len, chord[2] / chord_len];
                let proj_pole = perp_component(sub3(pole_pt, root), axis);
                let proj_pole_len = dot3(proj_pole, proj_pole).sqrt();
                if proj_pole_len > 1e-9 {
                    let u_pole = [
                        proj_pole[0] / proj_pole_len,
                        proj_pole[1] / proj_pole_len,
                        proj_pole[2] / proj_pole_len,
                    ];
                    let nudge = (1e-3 * total_len) as f32;
                    for k in 1..m {
                        let pk = perp_component(sub3(rest_pts[k], root), axis);
                        if dot3(pk, pk).sqrt() < 1e-4 * total_len {
                            solved_f32[k][0] += (u_pole[0] as f32) * nudge;
                            solved_f32[k][1] += (u_pole[1] as f32) * nudge;
                            solved_f32[k][2] += (u_pole[2] as f32) * nudge;
                        }
                    }
                }
            }
        }
    }
    let target_f32 = [target[0] as f32, target[1] as f32, target[2] as f32];
    let reached = match limits {
        Some(lim) => {
            let rest_dirs: Vec<[f32; 3]> = (0..m)
                .map(|i| {
                    let d = sub3(rest_pts[i + 1], rest_pts[i]);
                    [d[0] as f32, d[1] as f32, d[2] as f32]
                })
                .collect();
            fabrik_limited(&mut solved_f32, &rest_dirs, lim, target_f32, 1e-4, 32)
        }
        None => fabrik(&mut solved_f32, target_f32, tol, 32),
    };

    let mut solved_pts: Vec<[f64; 3]> = solved_f32
        .iter()
        .map(|p| [p[0] as f64, p[1] as f64, p[2] as f64])
        .collect();

    if let Some(pole_pt) = pole {
        if m >= 2 {
            let root = solved_pts[0];
            let end = solved_pts[m];
            let chord = sub3(end, root);
            let chord_len = dot3(chord, chord).sqrt();
            if chord_len >= 1e-9 {
                let axis = [chord[0] / chord_len, chord[1] / chord_len, chord[2] / chord_len];
                let proj_pole = perp_component(sub3(pole_pt, root), axis);
                let proj_pole_len = dot3(proj_pole, proj_pole).sqrt();
                if proj_pole_len > 1e-9 {
                    let u_pole = [
                        proj_pole[0] / proj_pole_len,
                        proj_pole[1] / proj_pole_len,
                        proj_pole[2] / proj_pole_len,
                    ];
                    for k in 1..m {
                        let v = sub3(solved_pts[k], root);
                        let proj_k = perp_component(v, axis);
                        let proj_k_len = dot3(proj_k, proj_k).sqrt();
                        if proj_k_len > 1e-9 {
                            let u_k = [
                                proj_k[0] / proj_k_len,
                                proj_k[1] / proj_k_len,
                                proj_k[2] / proj_k_len,
                            ];
                            let cos_a = dot3(u_k, u_pole).clamp(-1.0, 1.0);
                            let sin_a = dot3(axis, cross3(u_k, u_pole));
                            let ax_cross_v = cross3(axis, v);
                            let v_along = dot3(v, axis);
                            let v_rot = [
                                v[0] * cos_a
                                    + ax_cross_v[0] * sin_a
                                    + axis[0] * v_along * (1.0 - cos_a),
                                v[1] * cos_a
                                    + ax_cross_v[1] * sin_a
                                    + axis[1] * v_along * (1.0 - cos_a),
                                v[2] * cos_a
                                    + ax_cross_v[2] * sin_a
                                    + axis[2] * v_along * (1.0 - cos_a),
                            ];
                            solved_pts[k] = [
                                root[0] + v_rot[0],
                                root[1] + v_rot[1],
                                root[2] + v_rot[2],
                            ];
                        }
                    }
                }
            }
        }
    }

    bake_ik_rotations(anim, chain, &rest_pts, &solved_pts, t, ease);
    Ok(reached)
}

fn bake_ik_rotations(
    anim: &mut SceneAnim,
    chain: &[String],
    rest_pts: &[[f64; 3]],
    solved_pts: &[[f64; 3]],
    t: f32,
    ease: &str,
) {
    let mut prev_world_rot = [0.0_f64, 0.0, 0.0, 1.0];
    for i in 0..chain.len() {
        let rest_dir = sub3(rest_pts[i + 1], rest_pts[i]);
        let solved_dir = sub3(solved_pts[i + 1], solved_pts[i]);
        let r_i = shortest_arc_quat(rest_dir, solved_dir);
        let local_i = quat_mul_f64(quat_conj_f64(prev_world_rot), r_i);
        let euler_deg = quat_to_euler_xyz_deg(local_i);
        anim.set_key(&chain[i], AnimProp::Rot, t, euler_deg, ease);
        prev_world_rot = r_i;
    }
}

/// Pin an IK chain's end effector to `pin_pos` across `[t_start, t_end]` with smoothstep blend frames.
///
/// Returns the number of keyframes written.
#[allow(clippy::too_many_arguments)]
pub fn apply_foot_lock(
    rig: &SceneRig,
    anim: &mut SceneAnim,
    chain: &[String],
    t_start: f32,
    t_end: f32,
    pin_pos: [f64; 3],
    blend_frames: u32,
    pole: Option<[f64; 3]>,
    limits: &[JointLimit],
) -> Result<usize, String> {
    if chain.len() < 2 {
        return Err("foot lock chain requires at least 2 bones".into());
    }
    if !t_start.is_finite() || !t_end.is_finite() || t_end < t_start {
        return Err("foot lock requires finite t_start <= t_end".into());
    }
    if !pin_pos[0].is_finite() || !pin_pos[1].is_finite() || !pin_pos[2].is_finite() {
        return Err("foot lock pin_pos must be finite".into());
    }
    let mut tip_idx = 0_usize;
    for name in chain {
        let Some(idx) = rig.bone_index(name) else {
            return Err(format!("unknown bone '{name}' in foot lock chain"));
        };
        tip_idx = idx;
    }

    let fps = if anim.fps.is_finite() && anim.fps > 0.0 {
        anim.fps
    } else {
        24.0
    };
    let f_start = (t_start * fps).round() as i64;
    let f_end = (t_end * fps).round() as i64;
    let pad = blend_frames as i64;
    let first_f = (f_start - pad).max(0);
    let last_f = f_end + pad;
    if last_f >= first_f && (last_f - first_f + 1) > 10_000 {
        return Err(format!(
            "foot lock frame range ({}) exceeds maximum of 10000 frames",
            last_f - first_f + 1
        ));
    }

    let mut written = 0_usize;
    for f in first_f..=last_f {
        let w = if f >= f_start && f <= f_end {
            1.0
        } else if f < f_start {
            if pad > 0 {
                let u = ((f - (f_start - pad)) as f64 / pad as f64).clamp(0.0, 1.0);
                u * u * (3.0 - 2.0 * u)
            } else {
                0.0
            }
        } else if pad > 0 {
            let u = ((f - f_end) as f64 / pad as f64).clamp(0.0, 1.0);
            1.0 - u * u * (3.0 - 2.0 * u)
        } else {
            0.0
        };
        if w <= 0.0 {
            continue;
        }
        let t = f as f32 / fps;
        let segs = bone_world_segments_at(rig, anim, t as f64)?;
        let cur_tip = segs[tip_idx].2;
        let goal = [
            cur_tip[0] + (pin_pos[0] - cur_tip[0]) * w,
            cur_tip[1] + (pin_pos[1] - cur_tip[1]) * w,
            cur_tip[2] + (pin_pos[2] - cur_tip[2]) * w,
        ];
        solve_ik_limited_to_anim(rig, anim, chain, goal, pole, limits, t, "linear")?;
        written += 1;
    }

    Ok(written)
}

/// Bake a two-link world-space contact pin from the *authored posed animation*,
/// not the bind pose. The optional third (foot/hand) bone must have its head
/// at the second bone's tail. Its world orientation is held at the first
/// contact frame, so the contact can keep both an ankle and a shoe direction.
/// This is an opt-in integer-frame bake, not a physics/skin collision solver.
/// Source rotation curves on the affected bones become quaternion samples
/// over the whole clip; other tracks are preserved. No partial mutation on error.
#[allow(clippy::too_many_arguments)]
pub fn apply_pose_contact_lock(
    rig: &SceneRig,
    anim: &mut SceneAnim,
    chain: &[String],
    t_start: f32,
    t_end: f32,
    pin: [f64; 3],
    blend_frames: u32,
    pole: [f64; 3],
) -> Result<usize, String> {
    apply_pose_contact_impl(rig,anim,chain,t_start,t_end,pin,blend_frames,pole,None,None)
}

/// One authored swing between exact integer native frames. Hold the previous
/// position until lift, move along an eased trajectory with a bounded vertical
/// arc, and hold the new position and orientation from land onward. Pitch is
/// a local terminal X-axis swing rotation in degrees, zero at both endpoints.
#[derive(Clone, Debug, PartialEq)]
pub struct LimbStep {
    pub lift: u32,
    pub land: u32,
    pub point: [f64; 3],
    pub rotation: [f64; 4],
    pub clearance: f64,
    pub pitch_deg: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LimbSteps {
    pub initial_rotation: [f64; 4],
    pub steps: Vec<LimbStep>,
}

fn valid_unit_quat(q:[f64;4])->bool {
    q.iter().all(|x| x.is_finite()) && (q.iter().map(|x|x*x).sum::<f64>()-1.).abs()<1e-6
}

/// Evaluate a continuous native target (world point and world orientation) at
/// a requested native frame. Each step has zero endpoint velocity for
/// translation and pitch. During stance the exact previous endpoint is held.
pub fn sample_limb_steps(initial:[f64;3],path:&LimbSteps,frame:u32)
    -> ([f64;3],[f64;4]) {
    let mut point=initial;
    let mut rotation=path.initial_rotation;
    for step in &path.steps {
        if frame <= step.lift {
            return (point,rotation);
        }
        if frame < step.land {
            let u = f64::from(frame-step.lift)/f64::from(step.land-step.lift);
            let w=u*u*(3.-2.*u);
            let arc=16.*u*u*(1.-u)*(1.-u);
            let mut p=std::array::from_fn(|i| point[i]+(step.point[i]-point[i])*w);
            p[2]+=step.clearance*arc;
            let q=crate::anim::slerp_quat(rotation,step.rotation,w);
            let angle=(step.pitch_deg*arc).to_radians()*0.5;
            return (p,quat_mul_f64(q,[angle.sin(),0.,0.,angle.cos()]));
        }
        point=step.point;
        rotation=step.rotation;
    }
    (point,rotation)
}

/// Native world-space step track. Authors the wrist/ankle path of the two
/// solved links and the third terminal orientation while preserving the
/// authored moving root, other limbs, pose and camera. This is an editable
/// frame bake, not automatic gait planning, collision detection or balance.
/// Re-bake from the untouched source if path or performance changes.
#[allow(clippy::too_many_arguments)]
pub fn apply_pose_limb_steps(
    rig:&SceneRig,anim:&mut SceneAnim,chain:&[String],t_start:f32,t_end:f32,
    initial:[f64;3],blend_frames:u32,pole:[f64;3],path:&LimbSteps,
) -> Result<usize,String> {
    let err=|s:&str|format!("world steps: {s}");
    let fps=if anim.fps==0. {24.} else {anim.fps};
    if chain.len()!=3 {return Err(err("require two links and a terminal bone"));}
    if !fps.is_finite() || !(1. ..=120.).contains(&fps)
        || !t_start.is_finite() || !t_end.is_finite() || t_start<0. || t_end<t_start
        || f64::from(t_end)*f64::from(fps)>=10_000.
        || !initial.iter().all(|v|v.is_finite())
        || !valid_unit_quat(path.initial_rotation)
    {return Err(err("invalid finite frame window, initial point or orientation"));}
    let (a,b)=(t_start*fps,t_end*fps);
    if (a-a.round()).abs()>1e-3 || (b-b.round()).abs()>1e-3 {
        return Err(err("window endpoints must align to native frames"));
    }
    let (first,last)=(a.round() as u32,b.round() as u32);
    if path.steps.is_empty() || path.steps.len()>256 {
        return Err(err("require 1..=256 steps"));
    }
    let mut prev=first;
    for step in &path.steps {
        if step.lift<prev || step.land<=step.lift || step.land-step.lift<2 || step.land>last
            || !step.point.iter().all(|v|v.is_finite())
            || !valid_unit_quat(step.rotation) || !step.clearance.is_finite()
            || step.clearance<0. || !step.pitch_deg.is_finite() || step.pitch_deg.abs()>60.
        {
            return Err(err("invalid/overlapping step, outside window, clearance or pitch"));
        }
        prev=step.land;
    }
    apply_pose_contact_impl(rig,anim,chain,t_start,t_end,initial,blend_frames,pole,Some(path),None)
}

/// Contact follows a rigid editable prop's *rendered* rest-space point and
/// orientation at every native exposure. This is an authoring bake, not
/// physics: re-bake from source after prop or ancestor edits.
#[allow(clippy::too_many_arguments)]
pub fn apply_prop_contact(
    scene:&mut crate::scene::Scene,chain:&[String],t_start:f32,t_end:f32,
    prop:&str,anchor:[f64;3],relative_rot:[f64;4],blend_frames:u32,pole:[f64;3]
)->Result<usize,String>{
    let invalid=|m:&str|format!("world_prop: {m}");
    let fps=if scene.anim.fps==0. {24.} else {scene.anim.fps};
    if chain.len()!=3 || !valid_unit_quat(relative_rot)
        || !fps.is_finite() || !(1. ..=120.).contains(&fps)
        || !t_start.is_finite() || !t_end.is_finite() || t_start<0. || t_end<t_start
        || !anchor.iter().all(|v|v.is_finite()) || blend_frames<2
        || (t_start*fps-(t_start*fps).round()).abs()>1e-3
        || (t_end*fps-(t_end*fps).round()).abs()>1e-3
    {return Err(invalid("require three bones, finite frame-aligned contact window and at least two blend frames"));}
    let end=(scene.anim.duration().max(t_end)*fps).ceil() as f64+f64::from(blend_frames);
    if !end.is_finite() || end>=10_000. {return Err(invalid("bake exceeds 10000 frames"));}
    let mesh=scene.get_part(prop).map_err(|_|invalid("unknown named prop mesh"))?;
    if mesh.verts.is_empty() || mesh.faces.is_empty() || scene.rig.bone_index(prop).is_some()
        || scene.rig.skins.iter().any(|skin|skin.part==prop)
        || !scene.shapes.part_shapes(prop).is_empty() || scene.vertex_cache.has_part(prop)
        || crate::botanical_wind::attached(mesh).is_some()
        || scene.anim.parents.contains_key(prop) || !scene.anim.clips.is_empty()
        || scene.anim.constraints.iter().any(|c|c.node()==prop)
        || scene.anim.tracks.iter().any(|tr|tr.node==prop && tr.prop==AnimProp::Scale
            && tr.keys.iter().any(|k|k.v.iter().any(|v|!v.is_finite() || (*v-1.).abs()>1e-8)))
    {return Err(invalid("prop must be an unparented, rigid, unscaled directly keyed named mesh"));}
    let mut targets=Vec::with_capacity(end as usize+1);
    for f in 0..=end as usize {
        let t=f64::from(f as f32/fps);
        let (point,q)=crate::anim::sample_rigid_prop_anchor(scene,prop,anchor,t)?;
        let q=quat_mul_f64(q,relative_rot);
        if !point.iter().all(|v|v.is_finite()) || !valid_unit_quat(q) {return Err(invalid("nonfinite prop pose"));}
        targets.push((point,q));
    }
    apply_pose_contact_impl(&scene.rig,&mut scene.anim,chain,t_start,t_end,anchor,blend_frames,pole,None,Some(&targets))
}

#[allow(clippy::too_many_arguments)]
fn apply_pose_contact_impl(
    rig: &SceneRig,
    anim: &mut SceneAnim,
    chain: &[String],
    t_start: f32,
    t_end: f32,
    pin: [f64; 3],
    blend_frames: u32,
    pole: [f64; 3],
    steps:Option<&LimbSteps>,
    track:Option<&[([f64;3],[f64;4])]>,
) -> Result<usize, String> {
    let err = |s: &str| format!("pose contact: {s}");
    if !(2..=3).contains(&chain.len()) {
        return Err(err("require two links, optionally followed by a terminal orientation bone"));
    }
    if !t_start.is_finite() || !t_end.is_finite() || t_start < 0. || t_end < t_start
        || !pin.iter().chain(pole.iter()).all(|v| v.is_finite())
    {
        return Err(err("invalid finite time, pin or pole"));
    }
    if !anim.clips.is_empty() || !rig.imported_rest_rot.is_empty() {
        return Err(err("layered clips and imported non-flat rest axes require an explicit flattened native take"));
    }
    let ids: Vec<usize> = chain.iter().map(|n| rig.bone_index(n)
        .ok_or_else(|| err("unknown chain bone"))).collect::<Result<_,_>>()?;
    for pair in ids.windows(2) {
        let parent = &rig.bones[pair[0]];
        let child = &rig.bones[pair[1]];
        if child.parent.as_deref() != Some(parent.name.as_str())
            || dist3(rig.bone_tail(pair[0]), child.head) > 1e-6
        {
            return Err(err("chain must have consecutive coincident parent-tail and child-head"));
        }
    }

    let mut ancestors = ids.clone();
    let mut parent = rig.bones[ids[0]].parent.as_deref();
    while let Some(n) = parent {
        let idx = rig.bone_index(n).ok_or_else(|| err("missing ancestor"))?;
        if ancestors.contains(&idx) { return Err(err("cyclic hierarchy")); }
        ancestors.push(idx);
        parent = rig.bones[idx].parent.as_deref();
    }
    if anim.tracks.iter().any(|tr| {
        ancestors.iter().any(|&i| rig.bones[i].name == tr.node)
        && tr.prop == AnimProp::Scale
        && tr.keys.iter().any(|k| k.v.iter().any(|v| !v.is_finite() || (*v-1.).abs()>1e-8))
    }) {
        return Err(err("animated scale on contact hierarchy is not supported"));
    }
    if anim.tracks.iter().any(|tr| {
        chain[1..].contains(&tr.node)
        && tr.prop == AnimProp::Pos
        && tr.keys.iter().any(|k| k.v.iter().any(|v| !v.is_finite() || v.abs()>1e-8))
    }) {
        return Err(err("animated translation on downstream links is not supported"));
    }
    let fps = if anim.fps == 0. { 24. } else { anim.fps };
    if !fps.is_finite() || !(1. ..=120.).contains(&fps) {
        return Err(err("fps must be in 1..=120"));
    }
    // Before casting, guard the frame bound against integer overflow.
    let end_time = f64::from(anim.duration().max(t_end));
    let last_f = (end_time * f64::from(fps)).ceil() + f64::from(blend_frames);
    if !last_f.is_finite() || last_f >= 10_000. {
        return Err(err("bake exceeds 10000 frames"));
    }
    let first = (t_start * fps).round() as usize;
    let last = (t_end * fps).round() as usize;
    let pad = blend_frames as usize;
    let frame_end = ((anim.duration() * fps).ceil() as usize).max(last + pad);
    let smooth = |u: f64| u*u*(3.-2.*u);
    let blend = |f: usize| {
        if f >= first && f <= last { 1. }
        else if pad == 0 { 0. }
        else {
            let gap = if f < first {first-f} else {f-last};
            smooth((1.-gap as f64/pad as f64).clamp(0.,1.))
        }
    };
    let source = anim.clone();
    let identity = [0.,0.,0.,1.];
    let world_quats = |sample:&SceneAnim,t: f64| -> Result<Vec<[f64;4]>,String> {
        let mut out: Vec<[f64;4]> = Vec::with_capacity(rig.bones.len());
        for b in &rig.bones {
            let q = sample.keyed_pose_at(&b.name,t).rot;
            if q.iter().any(|v| !v.is_finite()) {
                return Err(err("invalid authored quaternion"));
            }
            let pq = b.parent.as_deref().and_then(|name| rig.bone_index(name))
                .map(|i| out.get(i).copied().ok_or_else(|| err("rig parents must precede children")))
                .transpose()?.unwrap_or(identity);
            out.push(quat_mul_f64(pq,q));
        }
        Ok(out)
    };
    let anchor = world_quats(&source,(first as f32/fps) as f64)?;
    let mut draft = source.clone();
    draft.tracks.retain(|tr| !(chain.contains(&tr.node) && tr.prop==AnimProp::Rot));
    draft.quat_tracks.retain(|tr| !chain.contains(&tr.node));
    let mut goals = Vec::new();
    for f in 0..=frame_end {
        let t = f as f32 / fps;
        let tf = f64::from(t);
        let w = blend(f);
        if w == 0. {
            // Preserve exact authored pose at every native frame outside the blend.
            for name in chain {
                draft.set_quat_key(name, t, source.keyed_pose_at(name,tf).rot);
            }
            continue;
        }
        let seg = bone_world_segments_at(rig,&source,tf)?;
        let q = world_quats(&source,tf)?;
        let (a,b,c)=(seg[ids[0]].1,seg[ids[1]].1,seg[ids[1]].2);
        let (l1,l2)=(dist3(a,b),dist3(b,c));
        let sum = l1+l2;
        if !sum.is_finite() || l1 < 1e-7 || l2 < 1e-7 {
            return Err(err("degenerate link"));
        }
        let (target,orientation)=if let Some(targets)=track {
            let (p,q)=targets.get(f).copied().ok_or_else(||err("missing prop sample"))?;
            (p,Some(q))
        } else if let Some(path)=steps {
            let (p,q)=sample_limb_steps(pin,path,f as u32);
            (p,Some(q))
        } else {(pin,None)};
        let goal = std::array::from_fn(|i| c[i]+(target[i]-c[i])*w);
        let chord = sub3(goal,a);
        let d = dot3(chord,chord).sqrt();
        let tol = (sum*1e-5).max(1e-8);
        if !d.is_finite() || d <= tol || d > sum+tol || d < (l1-l2).abs()-tol {
            return Err(format!("pose contact: unreachable target at frame {f}"));
        }
        let axis = normalize3(chord).ok_or_else(||err("ambiguous target direction"))?;
        let preferred = normalize3(perp_component(sub3(pole,a),axis))
            .ok_or_else(|| err("pole collinear with contact direction"))?;
        // Reorient the current knee plane smoothly during the ease zone.
        // If the authored links were straight, the authored pole is the only
        // well-defined bending direction.
        let bend = if let Some(current)=normalize3(perp_component(sub3(b,a),axis)) {
            let angle = dot3(axis,cross3(current,preferred)).atan2(dot3(current,preferred))*w;
            let cross = cross3(axis,current);
            std::array::from_fn(|i| current[i]*angle.cos()+cross[i]*angle.sin())
        } else { preferred };
        let along = (l1*l1-l2*l2+d*d)/(2.*d);
        let height = (l1*l1-along*along).max(0.).sqrt();
        let knee = std::array::from_fn(|i| a[i]+axis[i]*along+bend[i]*height);
        let upper = quat_mul_f64(shortest_arc_quat(sub3(b,a),sub3(knee,a)),q[ids[0]]);
        let lower = quat_mul_f64(shortest_arc_quat(sub3(c,b),sub3(goal,knee)),q[ids[1]]);
        let parent_q = rig.bones[ids[0]].parent.as_deref()
            .and_then(|n| rig.bone_index(n)).map(|i| q[i]).unwrap_or(identity);
        draft.set_quat_key(&chain[0],t,quat_mul_f64(quat_conj_f64(parent_q),upper));
        draft.set_quat_key(&chain[1],t,quat_mul_f64(quat_conj_f64(upper),lower));
        let mut verify_orientation=None;
        if ids.len()==3 {
            let terminal = crate::anim::slerp_quat(q[ids[2]],orientation.unwrap_or(anchor[ids[2]]),w);
            draft.set_quat_key(&chain[2],t,quat_mul_f64(quat_conj_f64(lower),terminal));
            if steps.is_some() || track.is_some() {verify_orientation=Some(terminal);}
        }
        goals.push((f,t,goal,sum,verify_orientation));
    }
    // Verify the actual posed native hierarchy, not only the analytical solve.
    for &(f,t,goal,sum,terminal) in &goals {
        let seg = bone_world_segments_at(rig,&draft,f64::from(t))?;
        if dist3(seg[ids[1]].2,goal)>1e-4*sum.max(1.) {
            return Err(format!("pose contact: native pose verification failed at frame {f}"));
        }
        if let Some(expected)=terminal {
            let actual=world_quats(&draft,f64::from(t))?[ids[2]];
            let d=(0..4).map(|i|actual[i]*expected[i]).sum::<f64>().abs();
            if !d.is_finite() || (1.-d).abs()>1e-5 {
                return Err(format!("world steps: terminal orientation verification failed at frame {f}"));
            }
        }
    }
    *anim=draft;
    Ok(goals.len())
}

pub(crate) fn read_position_accessor(
    root: &serde_json::Value,
    bin: &[u8],
    acc_idx: usize,
) -> Result<Vec<[f64; 3]>, String> {
    let acc = root
        .get("accessors")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.get(acc_idx))
        .ok_or_else(|| format!("missing POSITION accessor {acc_idx}"))?;
    let count = acc
        .get("count")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| format!("POSITION accessor {acc_idx} missing count"))?
        as usize;
    let bv_idx = acc
        .get("bufferView")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| format!("POSITION accessor {acc_idx} missing bufferView"))?
        as usize;
    let acc_off = acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let bv = root
        .get("bufferViews")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.get(bv_idx))
        .ok_or_else(|| format!("missing bufferView {bv_idx} for POSITION accessor"))?;
    let bv_off = bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let stride = bv.get("byteStride").and_then(|v| v.as_u64()).unwrap_or(12) as usize;
    if stride < 12 {
        return Err(format!("invalid POSITION byteStride {stride}"));
    }
    let base = bv_off
        .checked_add(acc_off)
        .ok_or_else(|| "POSITION byte offset overflow".to_string())?;
    let mut positions = Vec::with_capacity(count);
    for i in 0..count {
        let off = base
            .checked_add(i * stride)
            .ok_or_else(|| "POSITION vertex offset overflow".to_string())?;
        let end = off
            .checked_add(12)
            .ok_or_else(|| "POSITION vertex end overflow".to_string())?;
        if end > bin.len() {
            return Err("POSITION accessor exceeds BIN buffer length".into());
        }
        let x = f32::from_le_bytes([bin[off], bin[off + 1], bin[off + 2], bin[off + 3]]) as f64;
        let y = f32::from_le_bytes([bin[off + 4], bin[off + 5], bin[off + 6], bin[off + 7]]) as f64;
        let z =
            f32::from_le_bytes([bin[off + 8], bin[off + 9], bin[off + 10], bin[off + 11]]) as f64;
        positions.push([x, y, z]);
    }
    Ok(positions)
}

/// Append skeleton bone nodes, a glTF 2.0 skin, and per-vertex `JOINTS_0`/`WEIGHTS_0` attributes
/// for all skinned parts to an exported scene `.glb`.
///
/// Returns the input unchanged (byte-identical) when `rig.bones.is_empty()`.
/// Public flat-rig exporter. Imported skin weights require source mesh
/// provenance; the Scene exporter supplies this via the internal entrypoint.
pub fn add_glb_rig(glb: &[u8], rig: &SceneRig, yup: bool, mpu: f64) -> Result<Vec<u8>, String> {
    add_glb_rig_with_scene(glb,rig,yup,mpu,None)
}

/// Quantization exactly matches the POSITION component of the native GLB
/// primitive packer's weld key, after unit/axis conversion and f32 packing.
fn imported_export_key(p:[f64;3],mpu:f64)->[i64;3] {
    let quant=1e6/mpu.clamp(1e-12,1.);
    p.map(|v|((v as f32 as f64)*quant).round() as i64)
}

/// The renderer/GLB can represent one four-influence LBS row per vertex.
/// Compare effective influences (ignore zero-weight slots, repeated joints,
/// and order) rather than requiring meaningless raw array identity.
pub(crate) fn same_skin_influences(a:&VertexSkin,b:&VertexSkin)->bool {
    a.joints.iter().chain(b.joints.iter()).all(|&j|{
        let weight=|v:&VertexSkin|v.joints.iter().zip(v.weights.iter())
            .filter(|(i,_)|**i==j).map(|(_,w)|*w).sum::<f32>();
        (weight(a)-weight(b)).abs()<=1e-6
    })
}

fn source_export_weights(
    scene:&crate::scene::Scene,spec:&SkinSpec,yup:bool,mpu:f64
)->Result<HashMap<[i64;3],VertexSkin>,String> {
    let err=|m:&str|format!("skin '{}': export: {m}",spec.part);
    if !mpu.is_finite() || mpu<=0. {return Err(err("invalid scale"));}
    let mesh=bind_mesh(scene,&spec.part)?;
    let rows=portable_mesh_weights(scene,spec)?;
    let mut map=HashMap::<[i64;3],VertexSkin>::with_capacity(rows.len());
    for (p,mut row) in mesh.verts.iter().zip(rows.iter().copied()) {
        // Canonical zero-slot indices avoid invalid out-of-range JOINTS_0
        // values on runtimes which validate all slots, even zero contributions.
        for i in 0..4 { if row.weights[i]==0. {row.joints[i]=0;} }
        let p=to_gltf_pos_f64(p.to_array(),yup,mpu);
        if p.iter().any(|v|!(*v as f32).is_finite()) {return Err(err("invalid source position"));}
        let key=imported_export_key(p,mpu);
        if let Some(old)=map.get(&key) {
            if !same_skin_influences(old,&row) {
                return Err(err("different influences would merge in the GLB vertex weld; split/rebind mesh"));
            }
        } else {map.insert(key,row);}
    }
    Ok(map)
}

/// Guard against relative pivots/group transforms changing the baked mesh
/// coordinate space. Support identity-only node ancestry; other frames need
/// real inverse-bind/mesh-space compensation, not guessed weights.
fn imported_export_identity_path(root:&serde_json::Value,node:usize)->bool {
    let Some(nodes)=root["nodes"].as_array() else{return false;};
    let eq=|v:&serde_json::Value,want:&[f64]|{
        v.as_array().is_some_and(|a|a.len()==want.len() &&
            a.iter().zip(want).all(|(x,y)|x.as_f64()==Some(*y)))
    };
    let mut cur=node;
    for _ in 0..=nodes.len() {
        let Some(n)=nodes.get(cur) else{return false;};
        for (field,want) in [("translation",&[0.,0.,0.][..]),("rotation",&[0.,0.,0.,1.][..]),("scale",&[1.,1.,1.][..])] {
            if let Some(v)=n.get(field) { if !eq(v,want) {return false;} }
        }
        if let Some(m)=n.get("matrix") {
            if !eq(m,&[1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.]) {return false;}
        }
        let mut parents=nodes.iter().enumerate().filter(|(_,p)|p.get("children").and_then(|c|c.as_array())
            .is_some_and(|c|c.iter().any(|i|i.as_u64()==Some(cur as u64))));
        match parents.next() {
            None=>return true,
            Some((p,_))=>{if parents.next().is_some(){return false;}cur=p;}
        }
    }
    false
}

/// Sculta may apply an authored mesh/ancestor pose *after* LBS, while glTF
/// skinning takes joint world transforms only. Refuse a false portable result.
fn skin_has_post_transform(scene:&crate::scene::Scene,root:&serde_json::Value,node:usize,part:&str)->bool {
    use std::collections::HashSet;
    let mut names=HashSet::<String>::new();
    names.insert(part.to_owned());
    if let Some(nodes)=root["nodes"].as_array() {
        let mut i=node;
        for _ in 0..nodes.len() {
            let Some(parent)=nodes.iter().position(|n|n["children"].as_array().is_some_and(|c|c.iter().any(|j|j.as_u64()==Some(i as u64)))) else{break;};
            if let Some(v)=nodes[parent]["name"].as_str(){names.insert(v.to_owned());} i=parent;
        }
    }
    fn clips(a:&SceneAnim,inherited:&HashSet<String>)->bool{
        let mut affected=inherited.clone();
        let mut todo:Vec<String>=affected.iter().cloned().collect();
        while let Some(n)=todo.pop() {
            if let Some(p)=a.parents.get(&n) { if affected.insert(p.clone()){todo.push(p.clone());} }
        }
        a.tracks.iter().any(|t|affected.contains(&t.node)) ||
        a.quat_tracks.iter().any(|t|affected.contains(&t.node)) ||
        a.constraints.iter().any(|c|affected.contains(c.node())) ||
        a.clips.iter().any(|c|clips(&c.anim,&affected))
    }
    clips(&scene.anim,&names)
}

pub(crate) fn add_glb_rig_with_scene(
    glb:&[u8],rig:&SceneRig,yup:bool,mpu:f64,scene:Option<&crate::scene::Scene>
)->Result<Vec<u8>,String>{

    if rig.bones.is_empty() {
        return Ok(glb.to_vec());
    }

    crate::export_opts::patch_glb_json_and_bin(glb, |root, bin| {
        if !root["nodes"].is_array() {
            root["nodes"] = json!([]);
        }
        if !root["bufferViews"].is_array() {
            root["bufferViews"] = json!([]);
        }
        if !root["accessors"].is_array() {
            root["accessors"] = json!([]);
        }
        if !root["skins"].is_array() {
            root["skins"] = json!([]);
        }
        if !root["scenes"].is_array()
            || root["scenes"]
                .as_array()
                .is_none_or(|arr| arr.is_empty())
        {
            root["scenes"] = json!([{ "nodes": [] }]);
        }

        let n_bones = rig.bones.len();
        let node_base = root["nodes"].as_array().map_or(0, Vec::len);

        let heads_gltf: Vec<[f64; 3]> = rig
            .bones
            .iter()
            .map(|b| to_gltf_pos_f64(b.head, yup, mpu))
            .collect();

        let mut parent_indices: Vec<Option<usize>> = Vec::with_capacity(n_bones);
        let mut children_nodes: Vec<Vec<usize>> = vec![Vec::new(); n_bones];
        let mut root_bone_nodes: Vec<usize> = Vec::new();

        for (i, bone) in rig.bones.iter().enumerate() {
            match bone.parent {
                Some(ref pname) => {
                    let Some(p_idx) = rig.bone_index(pname) else {
                        return Err(format!("unknown parent bone '{pname}'"));
                    };
                    parent_indices.push(Some(p_idx));
                    children_nodes[p_idx].push(node_base + i);
                }
                None => {
                    parent_indices.push(None);
                    root_bone_nodes.push(node_base + i);
                }
            }
        }

        // A standard glTF skin requires one reachable common root. A first-root
        // guess silently leaves other root trees outside the declared skeleton.
        if root_bone_nodes.len()!=1 { return Err("portable skin requires one connected skeleton root".into()); }
        let mut names=std::collections::HashSet::new();
        for (i,bone) in rig.bones.iter().enumerate() {
            if bone.name.is_empty() || !names.insert(bone.name.as_str()) ||
                bone.head.iter().chain(rig.bone_tail(i).iter()).any(|v|!v.is_finite()) {
                return Err("invalid or duplicate joint in portable skeleton".into());
            }
            let mut j=Some(i);
            for _ in 0..=n_bones {
                match j { Some(k)=>j=parent_indices[k], None=>break }
            }
            if j.is_some(){return Err("cyclic hierarchy in portable skeleton".into());}
        }
        // (a) Append one glTF node per bone.
        let mut bone_nodes_json = Vec::with_capacity(n_bones);
        for (i, bone) in rig.bones.iter().enumerate() {
            let local_t = match parent_indices[i] {
                Some(p) => sub3(heads_gltf[i], heads_gltf[p]),
                None => heads_gltf[i],
            };
            let mut obj = serde_json::Map::new();
            obj.insert("name".into(), json!(bone.name));
            obj.insert("translation".into(), json!(local_t));
            if !children_nodes[i].is_empty() {
                obj.insert("children".into(), json!(children_nodes[i]));
            }
            bone_nodes_json.push(serde_json::Value::Object(obj));
        }

        if let Some(nodes) = root["nodes"].as_array_mut() {
            nodes.extend(bone_nodes_json);
        }
        if let Some(scene0) = root["scenes"].as_array_mut().and_then(|s| s.get_mut(0)) {
            if !scene0["nodes"].is_array() {
                scene0["nodes"] = json!([]);
            }
            if let Some(snodes) = scene0["nodes"].as_array_mut() {
                for &rn in &root_bone_nodes {
                    snodes.push(json!(rn));
                }
            }
        }

        // (b) Build inverseBindMatrices accessor and skin object.
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let ibm_offset = bin.len();
        for &h in &heads_gltf {
            let trs = AnimTrs {
                t: [h[0] as f32, h[1] as f32, h[2] as f32],
                ..AnimTrs::identity()
            };
            let ibm = mat4_inverse_affine(&trs_to_mat4(&trs));
            for f in ibm {
                bin.extend_from_slice(&f.to_le_bytes());
            }
        }
        let ibm_len = bin.len() - ibm_offset;

        let ibm_bv_idx = root["bufferViews"].as_array().map_or(0, Vec::len);
        if let Some(bvs) = root["bufferViews"].as_array_mut() {
            bvs.push(json!({
                "buffer": 0,
                "byteOffset": ibm_offset,
                "byteLength": ibm_len,
            }));
        }

        let ibm_acc_idx = root["accessors"].as_array().map_or(0, Vec::len);
        if let Some(accs) = root["accessors"].as_array_mut() {
            accs.push(json!({
                "bufferView": ibm_bv_idx,
                "componentType": 5126,
                "count": n_bones,
                "type": "MAT4",
            }));
        }

        let joints: Vec<usize> = (0..n_bones).map(|i| node_base + i).collect();
        let skeleton_root = root_bone_nodes.first().copied().unwrap_or(node_base);
        let skin_idx = root["skins"].as_array().map_or(0, Vec::len);
        if let Some(skins) = root["skins"].as_array_mut() {
            skins.push(json!({
                "name": "sculta_rig",
                "joints": joints,
                "skeleton": skeleton_root,
                "inverseBindMatrices": ibm_acc_idx,
            }));
        }

        // (c) Bind each skinned part and append JOINTS_0 / WEIGHTS_0 to its mesh primitives.
        if !mpu.is_finite() || mpu<=0. { return Err("rig export requires a finite positive unit scale".into()); }
        let model_segments: Vec<_>=(0..n_bones).map(|i|(rig.bones[i].head,rig.bone_tail(i))).collect();
        for skin_spec in &rig.skins {
            let part_node_idx = root["nodes"]
                .as_array()
                .and_then(|nodes| {
                    nodes.iter().position(|n| {
                        n.get("name").and_then(|v| v.as_str()) == Some(skin_spec.part.as_str())
                            && n.get("mesh").is_some()
                    })
                })
                .ok_or_else(|| {
                    format!("skin target '{}' not found in exported scene", skin_spec.part)
                })?;

            let mesh_idx = root["nodes"][part_node_idx]["mesh"]
                .as_u64()
                .ok_or_else(|| {
                    format!("skin target '{}' has invalid mesh index", skin_spec.part)
                })? as usize;

            // Many scene nodes may reference the same mesh; JOINTS/WEIGHTS are
            // mesh attributes, not node attributes. Isolate only this node's
            // mesh metadata (not its geometry/texture buffers) before binding.
            let shared=root["nodes"].as_array().is_some_and(|nodes|nodes.iter().enumerate()
                .any(|(i,n)|i!=part_node_idx && n["mesh"].as_u64()==Some(mesh_idx as u64)));
            let mesh_idx=if shared {
                let original=root["meshes"].get(mesh_idx).cloned().ok_or("missing shared skin mesh")?;
                let meshes=root["meshes"].as_array_mut().ok_or("invalid shared skin mesh table")?;
                let dst=meshes.len();meshes.push(original);
                root["nodes"][part_node_idx]["mesh"]=json!(dst);dst
            }else{mesh_idx};

            if let Some(node_obj) = root["nodes"]
                .as_array_mut()
                .and_then(|arr| arr.get_mut(part_node_idx))
                .and_then(|v| v.as_object_mut())
            {
                node_obj.insert("skin".into(), json!(skin_idx));
            }

            if skin_spec.skinning != SkinMode::Lbs {
                return Err(format!("skin '{}': DQS has no standard glTF linear-blend equivalent",skin_spec.part));
            }
            if !imported_export_identity_path(root,part_node_idx) {
                return Err(format!("skin '{}': export requires identity mesh/group transforms",skin_spec.part));
            }
            let resolved=if let Some(scene)=scene {
                if skin_has_post_transform(scene,root,part_node_idx,&skin_spec.part) {
                    return Err(format!("skin '{}': authored post-skin mesh/ancestor transform cannot be represented by portable joint weights",skin_spec.part));
                }
                Some(source_export_weights(scene,skin_spec,yup,mpu)?)
            } else if skin_spec.method==WeightMethod::Distance && skin_spec.smooth==0 {
                // Flat API can recover original model units for unsmoothed distance.
                // Anything needing source topology must fail closed.
                None
            } else { return Err(format!("skin '{}': binding needs source mesh provenance",skin_spec.part)); };
            let num_prims = root["meshes"]
                .as_array()
                .and_then(|m| m.get(mesh_idx))
                .and_then(|m| m.get("primitives"))
                .and_then(|p| p.as_array())
                .map_or(0, Vec::len);

            for prim_idx in 0..num_prims {
                let pos_acc_idx = root["meshes"][mesh_idx]["primitives"][prim_idx]["attributes"]
                    ["POSITION"]
                    .as_u64()
                    .ok_or_else(|| {
                        format!(
                            "skin target '{}' primitive {prim_idx} missing POSITION attribute",
                            skin_spec.part
                        )
                    })? as usize;

                let positions = read_position_accessor(root, bin, pos_acc_idx)?;
                let vert_count = positions.len();
                let scope = scoped_skin_indices(rig,skin_spec)?;
                let skins = if let Some(map)=&resolved {
                    positions.iter().map(|&p|map.get(&imported_export_key(p,mpu)).copied()
                        .ok_or_else(||format!("skin '{}': packed vertex has no source influence",skin_spec.part)))
                        .collect::<Result<Vec<_>,_>>()?
                }else{
                    let model:Vec<_>=positions.iter().map(|p|if yup {[p[0]/mpu,-p[2]/mpu,p[1]/mpu]}
                        else {p.map(|x|x/mpu)}).collect();
                    let mut rows=scoped_distance_weights(&model_segments,&model,&scope);
                    truncate_and_renormalize(&mut rows,skin_spec.max_influences);
                    rows
                };

                let mut joints_bytes = Vec::with_capacity(vert_count * 8);
                let mut weights_bytes = Vec::with_capacity(vert_count * 16);
                for vs in &skins {
                    for k in 0..4 {
                        joints_bytes.extend_from_slice(&vs.joints[k].to_le_bytes());
                        weights_bytes.extend_from_slice(&vs.weights[k].to_le_bytes());
                    }
                }

                while bin.len() % 4 != 0 {
                    bin.push(0);
                }
                let j_offset = bin.len();
                bin.extend_from_slice(&joints_bytes);
                let j_len = joints_bytes.len();

                let j_bv_idx = root["bufferViews"].as_array().map_or(0, Vec::len);
                if let Some(bvs) = root["bufferViews"].as_array_mut() {
                    bvs.push(json!({
                        "buffer": 0,
                        "byteOffset": j_offset,
                        "byteLength": j_len,
                        "target": 34962,
                    }));
                }
                let j_acc_idx = root["accessors"].as_array().map_or(0, Vec::len);
                if let Some(accs) = root["accessors"].as_array_mut() {
                    accs.push(json!({
                        "bufferView": j_bv_idx,
                        "componentType": 5123,
                        "count": vert_count,
                        "type": "VEC4",
                    }));
                }

                while bin.len() % 4 != 0 {
                    bin.push(0);
                }
                let w_offset = bin.len();
                bin.extend_from_slice(&weights_bytes);
                let w_len = weights_bytes.len();

                let w_bv_idx = root["bufferViews"].as_array().map_or(0, Vec::len);
                if let Some(bvs) = root["bufferViews"].as_array_mut() {
                    bvs.push(json!({
                        "buffer": 0,
                        "byteOffset": w_offset,
                        "byteLength": w_len,
                        "target": 34962,
                    }));
                }
                let w_acc_idx = root["accessors"].as_array().map_or(0, Vec::len);
                if let Some(accs) = root["accessors"].as_array_mut() {
                    accs.push(json!({
                        "bufferView": w_bv_idx,
                        "componentType": 5126,
                        "count": vert_count,
                        "type": "VEC4",
                    }));
                }

                if let Some(attrs) = root["meshes"][mesh_idx]["primitives"][prim_idx]
                    .get_mut("attributes")
                    .and_then(|v| v.as_object_mut())
                {
                    attrs.insert("JOINTS_0".into(), json!(j_acc_idx));
                    attrs.insert("WEIGHTS_0".into(), json!(w_acc_idx));
                }
            }
        }

        Ok(())
    })
}

/// Automatically generate a template rig for a placed part and bind skinning weights.
pub fn autorig_part(
    scene: &mut crate::scene::Scene,
    part: &str,
    template: AutoRigTemplate,
    skinning: SkinMode,
    method: WeightMethod,
    smooth: u32,
    res: u32,
) -> Result<usize, String> {
    let Some(node) = scene.placed_nodes().find(|n| n.name == part) else {
        return Err(format!("unknown part '{part}'"));
    };
    if !node.trs.is_identity() {
        return Err(format!(
            "cannot skin '{part}': it has a node transform (move/rotate the mesh geometry before skin(), or skin the untransformed part)"
        ));
    }
    let mesh = node.world_mesh();
    let verts: Vec<[f64; 3]> = mesh.verts.iter().map(|v| [v.x, v.y, v.z]).collect();
    let mut tris: Vec<[u32; 3]> = Vec::new();
    for face in &mesh.faces {
        if face.verts.len() >= 3 {
            let v0 = face.verts[0] as u32;
            for w in face.verts[1..].windows(2) {
                tris.push([v0, w[0] as u32, w[1] as u32]);
            }
        }
    }
    let bones = sculta_anim::autorig::autorig_mesh(&verts, &tris, template)?;
    let prev_rig = scene.rig.clone();
    for bone in &bones {
        if let Err(e) = scene.rig.add_bone(BoneSpec {
            name: bone.name.clone(),
            parent: bone.parent.clone(),
            head: bone.head,
            tail: bone.tail,
        }) {
            scene.rig = prev_rig;
            return Err(e);
        }
    }
    scene.rig.set_skin(SkinSpec {
        part: part.to_string(),
        skinning,
        method,
        max_influences: 4,
        smooth,
        res,
        bones: Vec::new(),
    });
    Ok(bones.len())
}

/// Parse BVH motion-capture text and import bone rotation/position keyframes into `scene.anim`.
pub fn import_bvh_mocap(
    scene: &mut crate::scene::Scene,
    bvh_text: &str,
    map: BvhMap,
    yup: bool,
    scale: Option<f64>,
) -> Result<usize, String> {
    if let Some(s) = scale {
        if !s.is_finite() || s <= 0.0 {
            return Err(format!("mocap scale must be finite and > 0 (got {s})"));
        }
    }
    let clip = sculta_anim::bvh::parse_bvh(bvh_text, map, yup, 1.0)?;
    let final_scale = match scale {
        Some(s) => s,
        None => {
            let pelvis_z = scene
                .rig
                .bones
                .iter()
                .find(|b| b.name == "pelvis")
                .or_else(|| scene.rig.bones.first())
                .map(|b| b.head[2])
                .unwrap_or(0.0);
            if pelvis_z > 1e-4 && clip.src_hip_height > 1e-4 {
                (pelvis_z / clip.src_hip_height).clamp(0.001, 100.0)
            } else {
                1.0
            }
        }
    };
    let filter_by_rig = !scene.rig.bones.is_empty();
    for track in &clip.tracks {
        if filter_by_rig && !scene.rig.has_bone(&track.bone) {
            continue;
        }
        for (t, q) in track.times.iter().zip(&track.rotations) {
            scene.anim.set_quat_key(&track.bone, *t, *q);
        }
        if !track.positions.is_empty() {
            for (t, p) in track.times.iter().zip(&track.positions) {
                scene.anim.set_key(
                    &track.bone,
                    AnimProp::Pos,
                    *t,
                    [
                        p[0] * final_scale,
                        p[1] * final_scale,
                        p[2] * final_scale,
                    ],
                    "linear",
                );
            }
        }
    }
    Ok(clip.frames)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_bone_validates_parent_duplicates_and_limit() {
        let mut rig = SceneRig::default();
        assert!(rig
            .add_bone(BoneSpec {
                name: "".into(),
                parent: None,
                head: [0.0, 0.0, 0.0],
                tail: None,
            })
            .is_err());
        assert!(rig
            .add_bone(BoneSpec {
                name: "child".into(),
                parent: Some("missing".into()),
                head: [0.0, 0.0, 1.0],
                tail: None,
            })
            .is_err());

        rig.add_bone(BoneSpec {
            name: "root".into(),
            parent: None,
            head: [0.0, 0.0, 0.0],
            tail: None,
        })
        .unwrap();
        rig.add_bone(BoneSpec {
            name: "child".into(),
            parent: Some("root".into()),
            head: [0.0, 0.0, 1.0],
            tail: None,
        })
        .unwrap();

        // Replacing same name with same parent succeeds and keeps order.
        rig.add_bone(BoneSpec {
            name: "child".into(),
            parent: Some("root".into()),
            head: [0.0, 0.0, 2.0],
            tail: Some([0.0, 0.0, 3.0]),
        })
        .unwrap();
        assert_eq!(rig.bones.len(), 2);
        assert_eq!(rig.bones[1].head, [0.0, 0.0, 2.0]);

        // Replacing same name with different parent fails.
        assert!(rig
            .add_bone(BoneSpec {
                name: "child".into(),
                parent: None,
                head: [0.0, 0.0, 2.0],
                tail: None,
            })
            .is_err());

        // Bone tail inference.
        assert_eq!(rig.bone_tail(0), [0.0, 0.0, 2.0]);
        assert_eq!(rig.bone_tail(1), [0.0, 0.0, 3.0]);
    }

    #[test]
    fn add_skin_deduplicates() {
        let mut rig = SceneRig::default();
        rig.add_skin("body");
        rig.add_skin("body");
        assert_eq!(rig.skins.len(), 1);
    }

    #[test]
    fn bone_world_head_at_follows_rot_key() {
        let mut rig = SceneRig::default();
        rig.add_bone(BoneSpec {
            name: "root".into(),
            parent: None,
            head: [0.0, 0.0, 0.0],
            tail: None,
        })
        .unwrap();
        rig.add_bone(BoneSpec {
            name: "tip".into(),
            parent: Some("root".into()),
            head: [0.0, 0.0, 2.0],
            tail: Some([0.0, 0.0, 3.0]),
        })
        .unwrap();
        let mut anim = SceneAnim::default();
        anim.set_key("root", crate::anim::AnimProp::Rot, 0.0, [0.0, 0.0, 0.0], "linear");
        anim.set_key("root", crate::anim::AnimProp::Rot, 1.0, [0.0, 90.0, 0.0], "linear");
        let p0 = bone_world_head_at(&rig, &anim, "tip", 0.0).expect("p0");
        assert!((p0[0] - 0.0).abs() < 1e-4 && (p0[1] - 0.0).abs() < 1e-4 && (p0[2] - 2.0).abs() < 1e-4);
        let p1 = bone_world_head_at(&rig, &anim, "tip", 1.0).expect("p1");
        assert!((p1[0] - 2.0).abs() < 1e-4 && (p1[1] - 0.0).abs() < 1e-4 && (p1[2] - 0.0).abs() < 1e-4);
        assert!(bone_world_head_at(&rig, &anim, "missing", 0.0).is_none());
    }

    #[test]
    fn bone_world_segments_returns_all_bones_in_rest_and_posed() {
        let empty = bone_world_segments_at(&SceneRig::default(), &SceneAnim::default(), 0.0)
            .expect("empty");
        assert!(empty.is_empty());

        let mut rig = SceneRig::default();
        rig.add_bone(BoneSpec {
            name: "root".into(),
            parent: None,
            head: [0.0, 0.0, 0.0],
            tail: None,
        })
        .unwrap();
        rig.add_bone(BoneSpec {
            name: "tip".into(),
            parent: Some("root".into()),
            head: [0.0, 0.0, 2.0],
            tail: Some([0.0, 0.0, 3.0]),
        })
        .unwrap();

        let mut anim = SceneAnim::default();
        let rest = bone_world_segments_at(&rig, &anim, 0.0).expect("rest");
        assert_eq!(rest.len(), 2);
        assert_eq!(rest[0].0, "root");
        assert!(dist3(rest[0].1, [0.0, 0.0, 0.0]) < 1e-4);
        assert!(dist3(rest[0].2, [0.0, 0.0, 2.0]) < 1e-4);
        assert_eq!(rest[1].0, "tip");
        assert!(dist3(rest[1].1, [0.0, 0.0, 2.0]) < 1e-4);
        assert!(dist3(rest[1].2, [0.0, 0.0, 3.0]) < 1e-4);

        anim.set_key("root", AnimProp::Rot, 0.0, [0.0, 0.0, 0.0], "linear");
        anim.set_key("root", AnimProp::Rot, 1.0, [0.0, 90.0, 0.0], "linear");
        let posed = bone_world_segments_at(&rig, &anim, 1.0).expect("posed");
        assert_eq!(posed.len(), 2);
        assert!(dist3(posed[0].1, [0.0, 0.0, 0.0]) < 1e-4);
        assert!(dist3(posed[0].2, [2.0, 0.0, 0.0]) < 1e-4);
        assert!(dist3(posed[1].1, [2.0, 0.0, 0.0]) < 1e-4);
        assert!(dist3(posed[1].2, [3.0, 0.0, 0.0]) < 1e-4);
    }

    #[test]
    fn solve_ik_limited_respects_cone_limit() {
        let mut rig = SceneRig::default();
        rig.add_bone(BoneSpec {
            name: "upper".into(),
            parent: None,
            head: [0.0, 0.0, 0.0],
            tail: None,
        })
        .unwrap();
        rig.add_bone(BoneSpec {
            name: "lower".into(),
            parent: Some("upper".into()),
            head: [0.0, 0.0, 1.0],
            tail: Some([0.0, 0.0, 2.0]),
        })
        .unwrap();

        let chain = vec!["upper".to_string(), "lower".to_string()];
        let max_rad = 30.0_f32.to_radians();
        let limits = [JointLimit::Cone { max_rad }, JointLimit::Cone { max_rad }];
        let mut anim = SceneAnim::default();

        let reached = solve_ik_limited_to_anim(
            &rig,
            &mut anim,
            &chain,
            [2.0, 0.0, 0.0],
            None,
            &limits,
            0.0,
            "linear",
        )
        .expect("solve");
        assert!(!reached);

        let segs = bone_world_segments_at(&rig, &anim, 0.0).expect("segs");
        let dir0 = normalize3(sub3(segs[0].2, segs[0].1)).expect("dir0");
        assert!(
            dot3(dir0, [0.0, 0.0, 1.0]) >= (max_rad as f64).cos() - 1e-3,
            "upper bone exceeded 30 deg cone limit: dot={}",
            dot3(dir0, [0.0, 0.0, 1.0])
        );
        assert!(segs[1].2[0] > 0.5);
    }

    #[test]
    fn bone_scope_prevents_unrelated_influence_and_invalidates_cached_weights() {
        let mut rig=SceneRig::default();
        for (name,x) in [("near",0.),("intended",0.5)] {
            rig.add_bone(BoneSpec{name:name.into(),parent:None,head:[x,0.,0.],tail:Some([x,0.,1.])}).unwrap();
        }
        let rest=[[0.,0.,0.5],[0.,0.,0.7]];
        let mut anim=SceneAnim::default();
        anim.set_key("near",AnimProp::Pos,1.,[2.,0.,0.],"linear");
        let mut spec=SkinSpec::new("mesh");
        spec.max_influences=1;
        rig.set_skin(spec.clone());
        let unscoped=skin_part_positions(&rig,&anim,"mesh",&rest,&[],1.).unwrap().unwrap();
        assert!((unscoped[0][0]-2.).abs()<1e-5);
        spec.bones=vec!["intended".into()];
        rig.set_skin(spec.clone());
        let scoped=skin_part_positions(&rig,&anim,"mesh",&rest,&[],1.).unwrap().unwrap();
        assert!(dist3(scoped[0],rest[0])<1e-5,"unrelated bone leaked through");
        spec.bones=vec!["near".into()];
        rig.set_skin(spec);
        let rebound=skin_part_positions(&rig,&anim,"mesh",&rest,&[],1.).unwrap().unwrap();
        assert_eq!(unscoped,rebound,"scope change did not invalidate the weight cache");
    }

    fn contact_fixture() -> (SceneRig, SceneAnim, Vec<String>) {
        let mut rig=SceneRig::default();
        for (name,parent,head,tail) in [
            ("hips",None,[0.,0.,1.],[0.,0.,1.2]),
            ("thigh",Some("hips"),[0.,0.,0.95],[0.,0.,0.5]),
            ("shin",Some("thigh"),[0.,0.,0.5],[0.,0.,0.]),
            ("foot",Some("shin"),[0.,0.,0.],[0.,-0.15,0.]),
            ("head",Some("hips"),[0.,0.,1.3],[0.,0.,1.5]),
        ] {
            rig.add_bone(BoneSpec{name:name.into(),parent:parent.map(str::to_string),
                head, tail:Some(tail)}).unwrap();
        }
        let mut anim=SceneAnim::default();
        anim.fps=24.;
        for (t,x,yaw) in [(0.,-0.18,-11.),(0.5,0.,0.),(1.,0.24,18.)] {
            anim.set_key("hips",AnimProp::Pos,t,[x,0.,-0.06],"cubic_in_out");
            anim.set_key("hips",AnimProp::Rot,t,[0.,0.,yaw],"cubic_in_out");
            anim.set_key("thigh",AnimProp::Rot,t,[-6.+yaw*0.6,0.,4.],"linear");
            anim.set_key("shin",AnimProp::Rot,t,[16.,0.,0.],"linear");
            anim.set_key("head",AnimProp::Rot,t,[0.,0.,yaw*0.4],"cubic_in_out");
        }
        (rig,anim,vec!["thigh".into(),"shin".into(),"foot".into()])
    }

    #[test]
    fn world_steps_exact_stance_and_swing_envelope() {
        let q=[0.,0.,0.,1.];
        let initial=[0.,0.,0.1];
        let path=LimbSteps{initial_rotation:q,steps:vec![
            LimbStep{lift:6,land:18,point:[0.,-0.4,0.1],rotation:q,clearance:0.12,pitch_deg:12.},
            LimbStep{lift:24,land:36,point:[0.,-0.8,0.1],rotation:q,clearance:0.08,pitch_deg:-8.},
        ]};
        for f in [0,6] { assert_eq!(sample_limb_steps(initial,&path,f),(initial,q)); }
        for f in [18,24] { assert_eq!(sample_limb_steps(initial,&path,f),([0.,-0.4,0.1],q)); }
        for f in [36,48] { assert_eq!(sample_limb_steps(initial,&path,f),([0.,-0.8,0.1],q)); }
        let (p,rot)=sample_limb_steps(initial,&path,12);
        assert!(dist3(p,[0.,-0.2,0.22])<1e-9);
        assert!((rot[0]-6_f64.to_radians().sin()).abs()<1e-10);
        let (rig,base,chain)=contact_fixture();
        let mut a=base.clone();
        assert!(apply_pose_limb_steps(&rig,&mut a,&chain,0.,0.5,[0.,0.,0.12],0,[0.,-1.,0.5],&path).is_err());
        assert_eq!(a,base);
        let mut valid=LimbSteps{initial_rotation:q,steps:vec![LimbStep{
            lift:5,land:15,point:[0.,-0.15,0.14],rotation:q,clearance:0.08,pitch_deg:9.}]};
        apply_pose_limb_steps(&rig,&mut a,&chain,0.,1.,[0.,0.,0.12],0,[0.,-1.,0.5],&valid).unwrap();
        for f in 0..=24 {
            let (expected,_)=sample_limb_steps([0.,0.,0.12],&valid,f);
            let actual=bone_world_head_at(&rig,&a,"foot",(f as f32/24.) as f64).unwrap();
            assert!(dist3(actual,expected)<1e-4);
        }
        // Invalid overlapping and unreachable samples cannot mutate existing tracks.
        valid.steps.push(LimbStep{lift:14,land:20,point:[0.,0.,0.1],rotation:q,clearance:0.,pitch_deg:0.});
        let prior=a.clone();
        assert!(apply_pose_limb_steps(&rig,&mut a,&chain,0.,1.,[0.,0.,0.12],0,[0.,-1.,0.5],&valid).is_err());
        assert_eq!(a,prior);
        valid.steps.pop();
        valid.steps[0].point=[0.,-10.,0.1];
        assert!(apply_pose_limb_steps(&rig,&mut a,&chain,0.,1.,[0.,0.,0.12],0,[0.,-1.,0.5],&valid).is_err());
        assert_eq!(a,prior);
    }

    #[test]
    fn pose_contact_lock_holds_animated_parent_preserves_orientation_and_outside_frames() {
        let (rig,base,chain)=contact_fixture();
        let mut revised=base.clone();
        let pin=[0.,-0.04,0.12];
        let pole=[0.,-1.,0.5];
        let start=8./24.;
        let end=16./24.;
        let count=apply_pose_contact_lock(&rig,&mut revised,&chain,start,end,pin,3,pole)
            .expect("pose contact");
        assert_eq!(count,13);
        let anchor=bone_world_segments_at(&rig,&base,start as f64).unwrap();
        let toe=sub3(anchor[3].2,anchor[3].1);
        let mut legacy=base.clone();
        apply_foot_lock(&rig,&mut legacy,&chain[..2],start,end,pin,3,Some(pole),&[]).unwrap();
        let mut old_max:f64=0.;
        let mut legacy_max:f64=0.;
        for f in 0..=24 {
            let t=f as f32/24.;
            let old=bone_world_segments_at(&rig,&base,t as f64).unwrap();
            let new=bone_world_segments_at(&rig,&revised,t as f64).unwrap();
            let control=bone_world_segments_at(&rig,&legacy,t as f64).unwrap();
            assert_eq!(old[0],new[0],"pelvis was edited");
            assert_eq!(old[4],new[4],"head was edited");
            assert!((dist3(new[1].1,new[2].1)-0.45).abs()<1e-5);
            assert!((dist3(new[2].1,new[2].2)-0.5).abs()<1e-5);
            if (8..=16).contains(&f) {
                old_max=old_max.max(dist3(old[2].2,pin));
                legacy_max=legacy_max.max(dist3(control[2].2,pin));
                assert!(dist3(new[2].2,pin)<1e-4,"pin drift frame {f}");
                assert!(dist3(new[3].1,pin)<1e-4,"ankle drift frame {f}");
                assert!(dist3(sub3(new[3].2,new[3].1),toe)<1e-4,"toe drift frame {f}");
            } else if f<=5 || f>=19 {
                for i in [1,2,3] {
                    assert!(dist3(old[i].1,new[i].1)<1e-5);
                    assert!(dist3(old[i].2,new[i].2)<1e-5);
                }
            }
        }
        assert!(old_max>0.12 && legacy_max>0.03,"negative controls {old_max} {legacy_max}");
    }

    #[test]
    fn pose_contact_rejects_unreachable_scale_invalid_chain_without_mutation() {
        let (rig,base,chain)=contact_fixture();
        let mut a=base.clone();
        assert!(apply_pose_contact_lock(&rig,&mut a,&chain,0.,1.,[10.,0.,0.],2,[0.,-1.,0.]).unwrap_err().contains("unreachable"));
        assert_eq!(a,base);
        assert!(apply_pose_contact_lock(&rig,&mut a,&chain[1..],1.,0.,[0.;3],2,[0.,-1.,0.]).is_err());
        assert_eq!(a,base);
        a.set_key("hips",AnimProp::Scale,0.,[1.0,1.1,1.0],"linear");
        let scaled=a.clone();
        assert!(apply_pose_contact_lock(&rig,&mut a,&chain,0.,1.,[0.,0.,0.1],2,[0.,-1.,0.]).unwrap_err().contains("scale"));
        assert_eq!(a,scaled);
    }

    #[test]
    fn apply_foot_lock_pins_tip_in_range() {
        let mut rig = SceneRig::default();
        rig.add_bone(BoneSpec {
            name: "upper".into(),
            parent: None,
            head: [0.0, 0.0, 0.0],
            tail: None,
        })
        .unwrap();
        rig.add_bone(BoneSpec {
            name: "lower".into(),
            parent: Some("upper".into()),
            head: [0.0, 0.0, 1.0],
            tail: Some([0.0, 0.0, 2.0]),
        })
        .unwrap();

        let mut anim = SceneAnim::default();
        anim.fps = 24.0;
        anim.set_key("upper", AnimProp::Rot, 0.0, [0.0, -20.0, 0.0], "linear");
        anim.set_key("upper", AnimProp::Rot, 1.0, [0.0, 20.0, 0.0], "linear");

        let chain = vec!["upper".to_string(), "lower".to_string()];
        let pin_pos = [0.3, 0.0, 1.8];
        let written =
            apply_foot_lock(&rig, &mut anim, &chain, 0.25, 0.5, pin_pos, 2, None, &[])
                .expect("foot lock");
        assert_eq!(written, 9);

        for f in 6..=12 {
            let t = f as f32 / 24.0;
            let segs = bone_world_segments_at(&rig, &anim, t as f64).expect("segs");
            assert!(
                dist3(segs[1].2, pin_pos) < 1e-2,
                "frame {f} tip {:?} drifted from pin {:?}",
                segs[1].2,
                pin_pos
            );
        }
    }
}
