//! Validated, editable native rig/clip interchange for the production CLI.
//! In this deliberately bounded format, bind heads/tails are in metres/Z-up.
//! Source keys are flat bind-relative local quaternion deltas (xyzw), not
//! glTF absolute local transforms. Native SceneRig uses those same flat bind
//! axes. Rest-frame conversion happens *before* skinning, not on rendered pixels.
use super::{count, get_count, pos, read_flags, require, store};
use sculta_core::anim::{AnimProp, SceneAnim};
use sculta_core::instancing::mat3_to_quat;
use sculta_core::lighting::{LightKind, PostSettings, SceneCamera, SceneLight};
use sculta_core::lit_render::{render_lit_png_bytes_ctx, LitRenderContext, LitRenderOptions};
use sculta_core::math::Vec3;
use sculta_core::rig::{
    bone_world_segments_at, skin_part_positions, BoneSpec, SkinSpec, VertexSkin, WeightMethod,
};
use sculta_core::{primitives, Material, Scene, Unit};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::{fs, path::Path};

type V = [f64; 3];
type Q = [f64; 4];
const I: Q = [0.0, 0.0, 0.0, 1.0];
const MAX_DOCUMENT: usize = 2 * 1024 * 1024;
const MAX_BONES: usize = 64;
const MAX_FRAMES: u32 = 720;
const HELP: &str = "sculta animation rig";
const FORMAT: &str = "sculta-rig-retarget-v1";
const TAKE_FORMAT: &str = "sculta-rig-take-v1";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "format")]
enum Document {
    #[serde(rename = "sculta-rig-retarget-v1")]
    Retarget(Package),
    #[serde(rename = "sculta-rig-take-v1")]
    Take(Take),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    id: String,
    timing: Timing,
    source: Rig,
    target: Rig,
    semantic_map: Vec<MapEntry>,
    root_motion_scale: f64,
    base: Clip,
    layers: Vec<Layer>,
    view: View,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Take {
    id: String,
    timing: Timing,
    rig: Rig,
    roles: Vec<Role>,
    base: Clip,
    layers: Vec<Layer>,
    view: View,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Timing {
    fps: u32,
    frames: u32,
}
impl Timing {
    fn time(self, frame: u32) -> f32 {
        frame as f32 / self.fps as f32
    }
    fn validate(self) -> Result<(), String> {
        if !(1..=120).contains(&self.fps)
            || !(2..=MAX_FRAMES).contains(&self.frames)
            || self.frames > self.fps * 60
        {
            return Err("E_RIG_TIMING: require 1..=120 fps, 2..=720 frames, <=60s".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rig {
    id: String,
    joints: Vec<Joint>,
    parts: Vec<Part>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Joint {
    name: String,
    parent: Option<String>,
    head: V,
    tail: V,
    /// Rest +Y reference; projected perpendicular to the shaft (+Z).
    roll: V,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Part {
    name: String,
    rgb: [u8; 3],
    influences: u8,
    /// Disjoint body-region bindings prevent a nearby moving limb from pulling
    /// unrelated cloth/torso points into its pose.
    bind_joints: Vec<String>,
    /// Reports native position differences between base and layered. Does not
    /// force invariance or suppress movement inherited from an ancestor.
    #[serde(default)]
    lock_probe: bool,
    shape: Shape,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Shape {
    Tube { joints: Vec<String>, radius: f64 },
    Ellipsoid { center: V, radii: V },
    Box { center: V, size: V },
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct MapEntry {
    semantic: String,
    source: String,
    target: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Role {
    semantic: String,
    joint: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Clip {
    id: String,
    tracks: Vec<Track>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Track {
    joint: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rotation: Vec<RotationKey>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    translation: Vec<TranslationKey>,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RotationKey {
    frame: u32,
    xyzw: Q,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TranslationKey {
    frame: u32,
    metres: V,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Blend {
    Additive,
    Override,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Layer {
    id: String,
    /// Inclusive interval on the whole take. Clip keys are local to start.
    start: u32,
    end: u32,
    fade_in: u32,
    fade_out: u32,
    weight: f64,
    mode: Blend,
    mask: Vec<String>,
    clip: Clip,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct View {
    eye: V,
    target: V,
    fov: f64,
}
impl View {
    fn validate(self) -> Result<(), String> {
        let d = sub(self.target, self.eye);
        if !finite_vec(self.eye, 60.0)
            || !finite_vec(self.target, 30.0)
            || !(8.0..=90.0).contains(&self.fov)
            || d[0].hypot(d[1]) <= 0.02
        {
            Err(
                "E_RIG_VIEW: invalid or vertical camera; require finite coordinates and fov 8..90"
                    .into(),
            )
        } else {
            Ok(())
        }
    }
}

fn good_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.as_bytes()[0].is_ascii_alphabetic()
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}
fn finite_vec(v: V, limit: f64) -> bool {
    v.iter().all(|x| x.is_finite() && x.abs() <= limit)
}
fn add(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] + b[i])
}
fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
fn mul(a: V, k: f64) -> V {
    a.map(|v| v * k)
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn length(a: V) -> f64 {
    dot(a, a).sqrt()
}
fn unit(a: V) -> Option<V> {
    let n = length(a);
    (n.is_finite() && n > 1e-7).then(|| mul(a, 1.0 / n))
}
fn simd(v: V) -> Vec3 {
    Vec3::new(v[0], v[1], v[2])
}
fn q_dot(a: Q, b: Q) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
fn q_inv(a: Q) -> Q {
    [-a[0], -a[1], -a[2], a[3]]
}
fn canonical(a: Q) -> Q {
    let n = q_dot(a, a).sqrt();
    let sign = if a[3] < 0.0
        || (a[3] == 0.0
            && a.iter()
                .take(3)
                .find(|x| **x != 0.0)
                .is_some_and(|x| *x < 0.0))
    {
        -1.0
    } else {
        1.0
    };
    a.map(|x| if x == 0.0 { 0.0 } else { x * sign / n })
}
fn q_mul(a: Q, b: Q) -> Q {
    let av = [a[0], a[1], a[2]];
    let bv = [b[0], b[1], b[2]];
    let p = add(add(mul(av, b[3]), mul(bv, a[3])), cross(av, bv));
    [p[0], p[1], p[2], a[3] * b[3] - dot(av, bv)]
}
fn turn(q: Q, v: V) -> V {
    let a = [q[0], q[1], q[2]];
    let t = mul(cross(a, v), 2.0);
    add(v, add(mul(t, q[3]), cross(a, t)))
}
fn slerp(a: Q, mut b: Q, u: f64) -> Q {
    if u <= 0.0 {
        return a;
    }
    if u >= 1.0 {
        return b;
    }
    let mut d = q_dot(a, b);
    if d < 0.0 {
        b = b.map(|x| -x);
        d = -d;
    }
    if d > 0.9995 {
        return canonical(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * u));
    }
    let angle = d.clamp(-1.0, 1.0).acos();
    let f = ((1.0 - u) * angle).sin() / angle.sin();
    let g = (u * angle).sin() / angle.sin();
    canonical(std::array::from_fn(|i| f * a[i] + g * b[i]))
}
fn basis(j: &Joint) -> Result<Q, String> {
    let err = || {
        format!(
            "E_RIG_AXIS {}: degenerate shaft or parallel roll reference",
            j.name
        )
    };
    let z = unit(sub(j.tail, j.head)).ok_or_else(err)?;
    let ry = unit(j.roll).ok_or_else(err)?;
    let perp = cross(ry, z);
    if length(perp) < 0.05 || length(sub(j.tail, j.head)) < 0.015 {
        return Err(err());
    }
    let x = unit(perp).ok_or_else(err)?;
    let y = cross(z, x);
    Ok(mat3_to_quat(&std::array::from_fn(|i| [x[i], y[i], z[i]])))
}

struct Index<'a> {
    names: BTreeMap<&'a str, &'a Joint>,
    order: Vec<&'a Joint>,
    root: &'a str,
}
impl Rig {
    fn validate(&self) -> Result<Index<'_>, String> {
        if !good_id(&self.id)
            || !(2..=MAX_BONES).contains(&self.joints.len())
            || self.parts.is_empty()
            || self.parts.len() > 96
        {
            return Err("E_RIG_SIZE: valid ID, 2..64 joints and 1..96 skin parts required".into());
        }
        let mut names = BTreeMap::new();
        for j in &self.joints {
            if !good_id(&j.name) || names.insert(j.name.as_str(), j).is_some() {
                return Err(format!("E_RIG_JOINT: duplicate or invalid '{}'", j.name));
            }
            if !finite_vec(j.head, 20.0) || !finite_vec(j.tail, 20.0) || !finite_vec(j.roll, 5.0) {
                return Err(format!(
                    "E_RIG_AXIS {}: nonfinite or out-of-range rest coordinates",
                    j.name
                ));
            }
            basis(j)?;
        }
        let roots: Vec<_> = self.joints.iter().filter(|j| j.parent.is_none()).collect();
        if roots.len() != 1 {
            return Err("E_RIG_HIERARCHY: expected exactly one root".into());
        }
        let root = roots[0].name.as_str();
        for j in &self.joints {
            if let Some(p) = j.parent.as_deref() {
                let parent = names.get(p).ok_or_else(|| {
                    format!("E_RIG_HIERARCHY: '{}' has unknown parent '{p}'", j.name)
                })?;
                if length(sub(j.head, parent.head)) < 0.012 {
                    return Err(format!(
                        "E_RIG_HIERARCHY: coincident child and parent heads for '{}'",
                        j.name
                    ));
                }
            }
        }
        // Accept unsorted authoring data, but native BoneSpec must receive
        // parents first. Scanning author order makes equal-depth ordering stable.
        let mut seen = BTreeSet::new();
        let mut order = Vec::new();
        while seen.len() < self.joints.len() {
            let last = seen.len();
            for j in &self.joints {
                if !seen.contains(j.name.as_str())
                    && j.parent.as_deref().is_none_or(|p| seen.contains(p))
                {
                    seen.insert(j.name.as_str());
                    order.push(j);
                }
            }
            if seen.len() == last {
                return Err("E_RIG_HIERARCHY: cycle in joint parents".into());
            }
        }
        let mut parts = BTreeSet::new();
        for p in &self.parts {
            if !good_id(&p.name)
                || p.name.starts_with("stage_")
                || names.contains_key(p.name.as_str())
                || !parts.insert(p.name.as_str())
                || !(1..=4).contains(&p.influences)
            {
                return Err(format!(
                    "E_RIG_SKIN: invalid part name, collision, or influences for '{}'",
                    p.name
                ));
            }
            let mut bound = BTreeSet::new();
            if p.bind_joints.len() < usize::from(p.influences)
                || p.bind_joints.len() > 12
                || p.bind_joints
                    .iter()
                    .any(|n| !names.contains_key(n.as_str()) || !bound.insert(n.as_str()))
            {
                return Err(format!(
                    "E_RIG_SKIN {}: invalid or duplicate bound joint",
                    p.name
                ));
            }
            match &p.shape {
                Shape::Tube { joints, radius } => {
                    if !(1..=12).contains(&joints.len()) || !(0.009..=0.7).contains(radius) {
                        return Err(format!(
                            "E_RIG_SKIN {}: tube needs 1..=12 joints and 0.009..=0.7 m radius",
                            p.name
                        ));
                    }
                    let mut parent: Option<&str> = None;
                    for name in joints {
                        let j = names
                            .get(name.as_str())
                            .ok_or_else(|| format!("E_RIG_SKIN {}: no joint {name}", p.name))?;
                        if let Some(pname) = parent {
                            if j.parent.as_deref() != Some(pname) {
                                return Err(format!(
                                    "E_RIG_SKIN {}: tube follows a parent→child chain",
                                    p.name
                                ));
                            }
                        }
                        parent = Some(name);
                    }
                }
                Shape::Ellipsoid { center, radii }
                | Shape::Box {
                    center,
                    size: radii,
                } => {
                    if !finite_vec(*center, 20.0)
                        || !radii.iter().all(|r| (0.009..=4.0).contains(r))
                    {
                        return Err(format!("E_RIG_SKIN {}: invalid shape dimensions", p.name));
                    }
                }
            }
        }
        Ok(Index { names, order, root })
    }
}

impl Clip {
    fn validate(
        &self,
        rig: &Index<'_>,
        last: u32,
        gesture: bool,
    ) -> Result<BTreeSet<&str>, String> {
        if !good_id(&self.id) || self.tracks.is_empty() || self.tracks.len() > rig.names.len() {
            return Err("E_RIG_CLIP: invalid ID or track count".into());
        }
        let mut used = BTreeSet::new();
        for t in &self.tracks {
            if !rig.names.contains_key(t.joint.as_str())
                || !used.insert(t.joint.as_str())
                || (t.rotation.is_empty() && t.translation.is_empty())
            {
                return Err(format!(
                    "E_RIG_TRACK {}: unknown, duplicate or empty channel",
                    t.joint
                ));
            }
            let times_ok = |list: &[u32]| {
                list.last().is_none_or(|v| *v <= last) && list.windows(2).all(|w| w[0] < w[1])
            };
            if !times_ok(&t.rotation.iter().map(|k| k.frame).collect::<Vec<_>>())
                || !times_ok(&t.translation.iter().map(|k| k.frame).collect::<Vec<_>>())
            {
                return Err(format!(
                    "E_RIG_KEY {}: frames must be strictly increasing within clip",
                    t.joint
                ));
            }
            for k in &t.rotation {
                if !k.xyzw.iter().all(|v| v.is_finite())
                    || (q_dot(k.xyzw, k.xyzw) - 1.0).abs() > 0.002
                {
                    return Err(format!(
                        "E_RIG_QUAT {} f{}: expected nondegenerate unit xyzw",
                        t.joint, k.frame
                    ));
                }
            }
            if !t.translation.is_empty() && (gesture || t.joint != rig.root) {
                return Err(format!(
                    "E_RIG_TRANSLATION {}: only the base clip may translate its root",
                    t.joint
                ));
            }
            if t.translation.iter().any(|k| !finite_vec(k.metres, 5.0)) {
                return Err(format!(
                    "E_RIG_TRANSLATION {}: offsets must be finite within +/-5 m",
                    t.joint
                ));
            }
        }
        Ok(used)
    }
}
fn roles<'a>(list: &'a [Role], rig: &Index<'_>) -> Result<BTreeMap<&'a str, &'a str>, String> {
    let mut table = BTreeMap::new();
    let mut joints = BTreeSet::new();
    for r in list {
        if !good_id(&r.semantic)
            || !rig.names.contains_key(r.joint.as_str())
            || !joints.insert(r.joint.as_str())
            || table
                .insert(r.semantic.as_str(), r.joint.as_str())
                .is_some()
        {
            return Err(format!(
                "E_RIG_MAP: invalid or duplicate role '{}'",
                r.semantic
            ));
        }
    }
    if list.is_empty() {
        return Err("E_RIG_MAP: no named semantic roles".into());
    }
    Ok(table)
}
impl Take {
    fn validate(&self) -> Result<(), String> {
        if !good_id(&self.id) {
            return Err("E_RIG_ID: invalid take id".into());
        }
        self.timing.validate()?;
        self.view.validate()?;
        let ri = self.rig.validate()?;
        let role = roles(&self.roles, &ri)?;
        self.base.validate(&ri, self.timing.frames - 1, false)?;
        if self.layers.len() > 8 {
            return Err("E_RIG_LAYER: at most eight layers".into());
        }
        let mut layer_ids = BTreeSet::new();
        for l in &self.layers {
            if !good_id(&l.id)
                || !layer_ids.insert(&l.id)
                || l.start >= l.end
                || l.end >= self.timing.frames
                || l.fade_in.saturating_add(l.fade_out) > l.end.saturating_sub(l.start)
                || !(0.0..=1.0).contains(&l.weight)
                || l.mask.is_empty()
            {
                return Err(format!(
                    "E_RIG_LAYER {}: invalid interval, envelope, ID, mask, or weight",
                    l.id
                ));
            }
            let mut allowed = BTreeSet::new();
            for mask in &l.mask {
                let joint = role
                    .get(mask.as_str())
                    .ok_or_else(|| format!("E_RIG_MASK {}: role '{mask}' is not mapped", l.id))?;
                if !allowed.insert(*joint) {
                    return Err(format!("E_RIG_MASK {}: repeated '{mask}'", l.id));
                }
            }
            let used = l.clip.validate(&ri, l.end - l.start, true)?;
            if used != allowed {
                return Err(format!(
                    "E_RIG_MASK {}: mask must name exactly the clip's authored joints",
                    l.id
                ));
            }
        }
        Ok(())
    }
}

struct Prepared {
    input_id: String,
    source: Option<Take>,
    target: Take,
}
impl Package {
    fn prepare(&self) -> Result<Prepared, String> {
        self.timing.validate()?;
        self.view.validate()?;
        if !good_id(&self.id) {
            return Err("E_RIG_ID: invalid retarget id".into());
        }
        if !(0.2..=4.0).contains(&self.root_motion_scale) {
            return Err(
                "E_RIG_SCALE: root_motion_scale must be 0.2..=4.0; scale tracks are unsupported"
                    .into(),
            );
        }
        let si = self.source.validate()?;
        let ti = self.target.validate()?;
        let source_roles: Vec<_> = self
            .semantic_map
            .iter()
            .map(|m| Role {
                semantic: m.semantic.clone(),
                joint: m.source.clone(),
            })
            .collect();
        let target_roles: Vec<_> = self
            .semantic_map
            .iter()
            .map(|m| Role {
                semantic: m.semantic.clone(),
                joint: m.target.clone(),
            })
            .collect();
        roles(&source_roles, &si)?;
        roles(&target_roles, &ti)?;
        let by_source: BTreeMap<_, _> = self
            .semantic_map
            .iter()
            .map(|m| (m.source.as_str(), m.target.as_str()))
            .collect();
        if by_source.get(si.root).copied() != Some(ti.root) {
            return Err("E_RIG_MAP: source root must map to target root".into());
        }
        let mut axes = BTreeMap::new();
        for m in &self.semantic_map {
            let a = si.names[m.source.as_str()];
            let b = ti.names[m.target.as_str()];
            let matches_parent = match (a.parent.as_deref(), b.parent.as_deref()) {
                (None, None) => true,
                (Some(l), Some(r)) => by_source.get(l).copied() == Some(r),
                _ => false,
            };
            if !matches_parent {
                return Err(format!(
                    "E_RIG_MAP: mapped hierarchy disagrees at '{}'",
                    m.semantic
                ));
            }
            axes.insert(
                m.source.as_str(),
                canonical(q_mul(basis(b)?, q_inv(basis(a)?))),
            );
        }
        let source = Take {
            id: self.id.clone(),
            timing: self.timing,
            rig: self.source.clone(),
            roles: source_roles,
            base: self.base.clone(),
            layers: self.layers.clone(),
            view: self.view,
        };
        source.validate()?;
        let convert = |c: &Clip| -> Result<Clip, String> {
            let tracks = c
                .tracks
                .iter()
                .map(|t| {
                    let source_name = t.joint.as_str();
                    let joint = by_source
                        .get(source_name)
                        .ok_or_else(|| {
                            format!("E_RIG_MAP: animated joint '{source_name}' has no target")
                        })?
                        .to_string();
                    let change = axes[source_name];
                    let rotation = t
                        .rotation
                        .iter()
                        .map(|k| RotationKey {
                            frame: k.frame,
                            xyzw: canonical(q_mul(q_mul(change, canonical(k.xyzw)), q_inv(change))),
                        })
                        .collect();
                    let translation = t
                        .translation
                        .iter()
                        .map(|k| TranslationKey {
                            frame: k.frame,
                            metres: mul(turn(change, k.metres), self.root_motion_scale),
                        })
                        .collect();
                    Ok(Track {
                        joint,
                        rotation,
                        translation,
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(Clip {
                id: c.id.clone(),
                tracks,
            })
        };
        let layers = self
            .layers
            .iter()
            .map(|l| {
                Ok(Layer {
                    clip: convert(&l.clip)?,
                    ..l.clone()
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let target = Take {
            id: self.id.clone(),
            timing: self.timing,
            rig: self.target.clone(),
            roles: target_roles,
            base: convert(&self.base)?,
            layers,
            view: self.view,
        };
        target.validate()?;
        Ok(Prepared {
            input_id: self.id.clone(),
            source: Some(source),
            target,
        })
    }
}
impl Document {
    fn prepare(self) -> Result<Prepared, String> {
        match self {
            Self::Retarget(p) => p.prepare(),
            Self::Take(t) => {
                t.validate()?;
                Ok(Prepared {
                    input_id: t.id.clone(),
                    source: None,
                    target: t,
                })
            }
        }
    }
}

fn interpolate<K, T: Copy>(
    list: &[K],
    frame: u32,
    get_frame: impl Fn(&K) -> u32,
    get_value: impl Fn(&K) -> T,
    mix: impl Fn(T, T, f64) -> T,
) -> Option<T> {
    if list.is_empty() {
        return None;
    }
    let p = list.partition_point(|k| get_frame(k) <= frame);
    if p == 0 {
        return Some(get_value(&list[0]));
    }
    let a = &list[p - 1];
    if p == list.len() || get_frame(a) == frame {
        return Some(get_value(a));
    }
    let b = &list[p];
    Some(mix(
        get_value(a),
        get_value(b),
        f64::from(frame - get_frame(a)) / f64::from(get_frame(b) - get_frame(a)),
    ))
}
fn q_at(t: &Track, frame: u32) -> Option<Q> {
    interpolate(
        &t.rotation,
        frame,
        |k| k.frame,
        |k| canonical(k.xyzw),
        slerp,
    )
}
fn p_at(t: &Track, frame: u32) -> Option<V> {
    interpolate(
        &t.translation,
        frame,
        |k| k.frame,
        |k| k.metres,
        |a, b, u| add(a, mul(sub(b, a), u)),
    )
}
fn layer_weight(l: &Layer, frame: u32) -> f64 {
    if frame < l.start || frame > l.end {
        return 0.0;
    }
    let incoming = if l.fade_in == 0 {
        1.0
    } else {
        (f64::from(frame - l.start) / f64::from(l.fade_in)).min(1.0)
    };
    let outgoing = if l.fade_out == 0 {
        1.0
    } else {
        (f64::from(l.end - frame) / f64::from(l.fade_out)).min(1.0)
    };
    let smooth = |u: f64| u * u * (3.0 - 2.0 * u);
    l.weight * smooth(incoming) * smooth(outgoing)
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Local {
    q: Q,
    p: V,
}
fn local(t: &Take, joint: &str, frame: u32, layered: bool) -> Local {
    let base = t.base.tracks.iter().find(|tr| tr.joint == joint);
    let mut q = base.and_then(|tr| q_at(tr, frame)).unwrap_or(I);
    let p = base.and_then(|tr| p_at(tr, frame)).unwrap_or([0.0; 3]);
    if layered {
        for l in &t.layers {
            let w = layer_weight(l, frame);
            if w == 0.0 {
                continue;
            }
            // Validation has already proven that the track set equals the named mask.
            if let Some(delta) = l
                .clip
                .tracks
                .iter()
                .find(|tr| tr.joint == joint)
                .and_then(|tr| q_at(tr, frame - l.start))
            {
                q = match l.mode {
                    Blend::Additive => canonical(q_mul(q, slerp(I, delta, w))),
                    Blend::Override => slerp(q, delta, w),
                };
            }
        }
    }
    Local { q, p }
}
fn native_tracks(t: &Take, layered: bool, ri: &Index<'_>) -> SceneAnim {
    let mut a = SceneAnim {
        fps: t.timing.fps as f32,
        ..SceneAnim::default()
    };
    let rot: BTreeSet<_> = t
        .base
        .tracks
        .iter()
        .filter(|tr| !tr.rotation.is_empty())
        .map(|tr| tr.joint.as_str())
        .chain(
            t.layers
                .iter()
                .filter(|_| layered)
                .flat_map(|l| l.clip.tracks.iter().map(|tr| tr.joint.as_str())),
        )
        .collect();
    let pos = t.base.tracks.iter().any(|tr| !tr.translation.is_empty());
    for f in 0..t.timing.frames {
        let time = t.timing.time(f);
        for j in &ri.order {
            let node = j.name.as_str();
            let value = local(t, node, f, layered);
            if rot.contains(node) {
                a.set_quat_key(node, time, value.q);
            }
            if pos && node == ri.root {
                a.set_key(node, AnimProp::Pos, time, value.p, "linear");
            }
        }
    }
    a
}

fn color(mesh: &mut sculta_core::PolyMesh, name: &str, rgb: [u8; 3], metallic: f32) {
    let channels = rgb.map(|x| f32::from(x) / 255.0);
    let id = mesh.add_material(Material {
        name: name.to_owned(),
        color: [channels[0], channels[1], channels[2], 1.0],
        metallic,
        roughness: 0.52,
        ..Material::default()
    });
    for face in &mut mesh.faces {
        face.mat_id = id;
    }
}
fn weights(s: &Scene, p: &Part, mesh: &sculta_core::PolyMesh) -> Result<Vec<VertexSkin>, String> {
    let candidates = p
        .bind_joints
        .iter()
        .map(|n| {
            let i = s
                .rig
                .bone_index(n)
                .ok_or_else(|| format!("E_RIG_SKIN {}: unknown native joint {n}", p.name))?;
            Ok((i, s.rig.bones[i].head, s.rig.bone_tail(i)))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let mut distances = Vec::with_capacity(candidates.len());
    let mut bound = Vec::with_capacity(mesh.verts.len());
    for v in &mesh.verts {
        let v = [v.x, v.y, v.z];
        distances.clear();
        for &(i, head, tail) in &candidates {
            let shaft = sub(tail, head);
            let u = (dot(sub(v, head), shaft) / dot(shaft, shaft)).clamp(0.0, 1.0);
            let radius = length(sub(v, add(head, mul(shaft, u))));
            distances.push((radius, i));
        }
        distances.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let mut joint = [0u16; 4];
        let mut weight = [0.0_f32; 4];
        for (slot, (d, i)) in distances.iter().take(usize::from(p.influences)).enumerate() {
            joint[slot] = *i as u16;
            weight[slot] = (1.0 / (*d + 0.001).powi(2)) as f32;
        }
        let total: f32 = weight.iter().sum();
        bound.push(VertexSkin {
            joints: joint,
            weights: weight.map(|w| w / total),
        });
    }
    Ok(bound)
}
fn build(t: &Take, layered: bool) -> Result<Scene, String> {
    let ri = t.rig.validate()?;
    let mut s = Scene::new();
    s.strict_manifold = true;
    s.allow_fs_import = false;
    for j in &ri.order {
        s.rig.add_bone(BoneSpec {
            name: j.name.clone(),
            parent: j.parent.clone(),
            head: j.head,
            tail: Some(j.tail),
        })?;
    }
    for (i, p) in t.rig.parts.iter().enumerate() {
        let op = i as u32 + 1;
        let mut mesh = match &p.shape {
            Shape::Tube { joints, radius } => {
                let chain: Vec<_> = joints.iter().map(|j| ri.names[j.as_str()]).collect();
                let mut points: Vec<V> = chain.iter().map(|j| j.head).collect();
                let tail = chain
                    .last()
                    .ok_or_else(|| "E_RIG_SKIN: empty tube chain".to_string())?
                    .tail;
                points.push(tail);
                let mut samples = Vec::with_capacity(points.len() * 4);
                for w in points.windows(2) {
                    for k in 0..4 {
                        samples.push(simd(add(w[0], mul(sub(w[1], w[0]), f64::from(k) / 4.0))));
                    }
                }
                samples.push(simd(tail));
                primitives::make_tube(&samples, *radius, 12, false, op)
                    .map_err(|e| format!("E_RIG_SKIN {}: {e}", p.name))?
            }
            Shape::Ellipsoid { center, radii } => {
                let mut mesh = primitives::make_sphere(1.0, 16, 10, op);
                mesh.scale(simd(*radii));
                mesh.translate(simd(*center));
                mesh
            }
            Shape::Box { center, size } => {
                let mut mesh = primitives::make_box(size[0], size[1], size[2], op);
                mesh.translate(simd(*center));
                mesh
            }
        };
        color(&mut mesh, &p.name, p.rgb, 0.12);
        let binding = weights(&s, p, &mesh)?;
        s.set_part(&p.name, mesh)
            .map_err(|e| format!("E_RIG_REST {}: {e}", p.name))?;
        s.rig.imported_weights.insert(p.name.clone(), binding);
        s.rig.set_skin(SkinSpec {
            method: WeightMethod::Imported,
            max_influences: usize::from(p.influences),
            ..SkinSpec::new(&p.name)
        });
    }
    let mut floor = primitives::make_box(16.0, 16.0, 0.1, 1);
    floor.translate(Vec3::new(0.0, 0.0, -0.05));
    color(&mut floor, "graphite_floor", [74, 90, 99], 0.0);
    s.set_part("stage_floor", floor)
        .map_err(|e| e.to_string())?;
    s.lighting.camera = Some(SceneCamera {
        eye: simd(t.view.eye),
        target: simd(t.view.target),
        fov_deg: t.view.fov,
        aspect: None,
        near: 0.035,
        far: Some(110.0),
    });
    s.lighting.lights = vec![
        SceneLight {
            name: "warm_studio_key".into(),
            kind: LightKind::Sun,
            at: Vec3::ZERO,
            dir: Vec3::new(0.52, 0.74, -1.0),
            color: [1.0, 0.88, 0.76],
            intensity: 2.4,
            range: None,
        },
        SceneLight {
            name: "blue_rim".into(),
            kind: LightKind::Sun,
            at: Vec3::ZERO,
            dir: Vec3::new(-0.66, -0.48, -0.60),
            color: [0.66, 0.81, 1.0],
            intensity: 1.7,
            range: None,
        },
    ];
    s.lighting.post = Some(PostSettings {
        vignette: 0.08,
        ..PostSettings::default()
    });
    s.anim = native_tracks(t, layered, &ri);
    Ok(s)
}
fn vertices(s: &Scene, name: &str, time: f64, strict: bool) -> Result<Vec<V>, String> {
    let m = s.get_part(name).map_err(|e| e.to_string())?;
    let rest: Vec<V> = m.verts.iter().map(|v| [v.x, v.y, v.z]).collect();
    let mut tris = Vec::new();
    for i in 0..m.faces.len() {
        tris.extend(
            m.triangulate_face(i)
                .into_iter()
                .map(|face| face.map(|v| v as u32)),
        );
    }
    let posed = skin_part_positions(&s.rig, &s.anim, name, &rest, &tris, time)?
        .ok_or_else(|| format!("E_RIG_NATIVE: '{name}' did not bind to a native skin"))?;
    if posed.iter().any(|v| v.iter().any(|x| !x.is_finite())) {
        return Err(format!("E_RIG_NATIVE: nonfinite posed geometry '{name}'"));
    }
    if strict {
        let mut posed_mesh = (**m).clone();
        posed_mesh.clear_surfaces();
        for (a, b) in posed_mesh.verts.iter_mut().zip(&posed) {
            *a = simd(*b);
        }
        let mut check = Scene::new();
        check.strict_manifold = true;
        check
            .set_part(name, posed_mesh)
            .map_err(|e| format!("E_RIG_POSED {name} t={time}: {e}"))?;
    }
    Ok(posed)
}
fn max_delta(a: &[V], b: &[V]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(x, y)| length(sub(*x, *y)))
        .fold(0.0, f64::max)
}
fn proof(t: &Take, s: &Scene, f: u32, base: Option<&Scene>, strict: bool) -> Result<Value, String> {
    let time = f64::from(t.timing.time(f));
    let joints=bone_world_segments_at(&s.rig,&s.anim,time)?.into_iter().map(|(name,head,tail)|{
        let q=s.anim.keyed_pose_at(&name,time);
        json!({"joint":name,"head_m":head,"tail_m":tail,"local_rotation_xyzw":q.rot,"local_translation_m":q.pos})
    }).collect::<Vec<_>>();
    let mut parts = Vec::new();
    for p in &t.rig.parts {
        let v = vertices(s, &p.name, time, strict)?;
        let mesh = s.get_part(&p.name).map_err(|e| e.to_string())?;
        let rest: Vec<_> = mesh.verts.iter().map(|v| [v.x, v.y, v.z]).collect();
        let (delta, changed, locked) = if let Some(b) = base {
            let before = vertices(b, &p.name, time, false)?;
            let changed = v.iter().zip(&before).filter(|(a, b)| a != b).count();
            (
                Some(max_delta(&v, &before)),
                Some(changed),
                p.lock_probe.then_some(changed == 0),
            )
        } else {
            (None, None, None)
        };
        parts.push(
            json!({"part":p.name,"vertices":v.len(),"max_deformation_m":max_delta(&v,&rest),
            "max_layer_delta_m":delta,"changed_layer_vertices":changed,
            "lock_probe":p.lock_probe,"layer_vertices_equal":locked}),
        );
    }
    Ok(
        json!({"frame":f,"seconds":time,"actor":t.rig.id,"joints":joints,"native_skin_parts":parts,
        "strict_geometry":strict}),
    )
}

fn parse(bytes: &[u8]) -> Result<Prepared, String> {
    if bytes.len() > MAX_DOCUMENT {
        return Err("E_RIG_FILE: package exceeds 2 MiB".into());
    }
    let doc: Document = serde_json::from_slice(bytes).map_err(|e| format!("E_RIG_JSON: {e}"))?;
    doc.prepare()
}
fn load(path: &str) -> Result<Prepared, String> {
    let bytes = store::get_file(Path::new(path), MAX_DOCUMENT)?
        .ok_or_else(|| format!("E_RIG_FILE: not found {path}"))?;
    parse(&bytes)
}
fn take<'a>(p: &'a Prepared, kind: &str) -> Result<(&'a Take, bool), String> {
    match kind {
        "source" => Ok((
            p.source.as_ref().ok_or_else(|| {
                "E_RIG_TAKE: an exported target take does not embed a source".to_string()
            })?,
            true,
        )),
        "base" => Ok((&p.target, false)),
        "layered" => Ok((&p.target, true)),
        _ => Err("E_RIG_TAKE: expected source, base, or layered".into()),
    }
}
/// A prepared take for composition into another native metre/Z-up Scene.
/// Stamping samples deformed geometry; it does not merge live skins or copy cameras.
pub(super) struct StageRig {
    actor: String,
    kind: String,
    timing: Timing,
    native: Scene,
    bind_root: V,
    part_names: Vec<String>,
}
/// Validate an embedded interchange or target-take object without any file lookup.
pub(super) fn prepare_for_stage(bytes: &[u8], take_name: &str) -> Result<StageRig, String> {
    let p = parse(bytes)?;
    let (asset, layered) = take(&p, take_name)?;
    let native = build(asset, layered)?;
    let bind_root = native
        .rig
        .bones
        .first()
        .ok_or_else(|| "E_RIG_STAGE: no native root".to_string())?
        .head;
    Ok(StageRig {
        actor: asset.rig.id.clone(),
        kind: take_name.to_owned(),
        timing: asset.timing,
        native,
        bind_root,
        part_names: asset.rig.parts.iter().map(|p| p.name.clone()).collect(),
    })
}
impl StageRig {
    pub(super) fn fps(&self) -> u32 {
        self.timing.fps
    }
    pub(super) fn frame_count(&self) -> u32 {
        self.timing.frames
    }
    pub(super) fn bind_root_m(&self) -> V {
        self.bind_root
    }

    /// 'anchor' is where the unanimated bind root would sit in the host. The
    /// actual root's sampled motion is kept and rotates along with its limbs.
    pub(super) fn place_sample(
        &self,
        host: &mut Scene,
        frame: u32,
        prefix: &str,
        bind_anchor_z_up_m: V,
        yaw_deg: f64,
    ) -> Result<Value, String> {
        if host.unit != Unit::Meter || !host.strict_manifold {
            return Err("E_RIG_STAGE: use a strict native metre/Z-up host Scene".into());
        }
        if frame >= self.frame_count()
            || !good_id(prefix)
            || prefix.len() > 32
            || !finite_vec(bind_anchor_z_up_m, 50.0)
            || !(-360.0..=360.0).contains(&yaw_deg)
        {
            return Err(
                "E_RIG_STAGE: invalid sample frame, namespace, metre anchor, or yaw".into(),
            );
        }
        let ns = |name: &str| format!("{prefix}__{name}");
        let taken: BTreeSet<_> = self
            .part_names
            .iter()
            .map(|n| ns(n))
            .chain(self.native.rig.bones.iter().map(|b| ns(&b.name)))
            .collect();
        let clashes = |name: &str| taken.contains(name);
        if host.placed_nodes().any(|n| clashes(n.name))
            || host.rig.bones.iter().any(|b| clashes(&b.name))
            || host.rig.skins.iter().any(|p| clashes(&p.part))
            || host.anim.tracks.iter().any(|tr| clashes(&tr.node))
            || host.anim.quat_tracks.iter().any(|tr| clashes(&tr.node))
            || host.anim.constraints.iter().any(|c| clashes(c.node()))
            || host.anim.parents.keys().any(|a| clashes(a))
            || host.anim.clips.iter().any(|clip| {
                clip.anim.tracks.iter().any(|tr| clashes(&tr.node))
                    || clip.anim.quat_tracks.iter().any(|tr| clashes(&tr.node))
            })
            || host.vertex_cache.tracks.keys().any(|s| clashes(s))
            || host.shapes.keys.iter().any(|s| clashes(&s.part))
            || host.lighting.lights.iter().any(|l| clashes(&l.name))
            || host.lighting.cameras.iter().any(|l| clashes(&l.name))
        {
            return Err(format!(
                "E_RIG_STAGE_COLLISION: native names for '{prefix}' already occupied"
            ));
        }
        let (sin, cos) = yaw_deg.to_radians().sin_cos();
        let at = |v: V| {
            let [x, y, z] = sub(v, self.bind_root_m());
            add(
                bind_anchor_z_up_m,
                [x * cos - y * sin, x * sin + y * cos, z],
            )
        };
        let seconds = f64::from(self.timing.time(frame));
        let installed = self
            .part_names
            .iter()
            .map(|name| {
                let points = vertices(&self.native, name, seconds, false)?;
                let mesh = self.native.get_part(name).map_err(|e| e.to_string())?;
                let mut sample = (**mesh).clone();
                sample.clear_surfaces();
                for (v, p) in sample.verts.iter_mut().zip(points) {
                    *v = simd(at(p));
                }
                Ok((ns(name), sample))
            })
            .collect::<Result<Vec<_>, String>>()?;
        let joints = bone_world_segments_at(&self.native.rig, &self.native.anim, seconds)?
            .into_iter()
            .map(
                |(name, head, tail)| json!({"joint":ns(&name),"head_m":at(head),"tail_m":at(tail)}),
            )
            .collect::<Vec<_>>();
        let names = installed.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>();
        host.with_transaction(|s| -> Result<(), String> {
            for (name, mesh) in installed {
                s.set_part(&name, mesh)
                    .map_err(|e| format!("E_RIG_STAGE_MESH {name}: {e}"))?;
            }
            Ok(())
        })?;
        Ok(
            json!({"mode":"native_skinned_sample_no_live_merge","namespace":prefix,
            "rig":self.actor,"take":self.kind,"frame":frame,"fps":self.fps(),"seconds":seconds,
            "bind_root_m":self.bind_root_m(),"bind_anchor_z_up_m":bind_anchor_z_up_m,"yaw_deg":yaw_deg,
            "parts":names,"joints":joints,"strict_geometry":true}),
        )
    }
}

fn native_render(
    p: &Prepared,
    out: &Path,
    width: u32,
    height: u32,
    frames: &[u32],
) -> Result<Value, String> {
    let mut panes = Vec::new();
    let base = build(&p.target, false)?;
    if let Some(src) = &p.source {
        panes.push(("source", src, build(src, true)?));
    }
    panes.push(("base", &p.target, base.clone()));
    panes.push(("layered", &p.target, build(&p.target, true)?));
    fs::create_dir(out).map_err(|e| {
        format!(
            "E_RIG_OUTPUT {}: expected a fresh directory: {e}",
            out.display()
        )
    })?;
    let mut records = Vec::new();
    let mut ctx = LitRenderContext::default();
    let opts = LitRenderOptions {
        samples: 1,
        denoise: false,
        ..LitRenderOptions::default()
    };
    for &frame in frames {
        for (name, t, s) in &panes {
            let mut row = proof(t, s, frame, (*name == "layered").then_some(&base), true)?;
            let time = f64::from(t.timing.time(frame));
            let bytes = render_lit_png_bytes_ctx(
                &mut ctx,
                s,
                width as usize,
                height as usize,
                1,
                true,
                time,
                opts,
            )
            .map_err(|e| format!("E_RIG_RENDER {name} f{frame}: {e}"))?;
            let file = format!("{name}-{frame:04}.png");
            store::publish(&out.join(&file), &bytes, false)?;
            row["take"] = json!(name);
            row["file"] = json!(file);
            row["png_bytes"] = json!(bytes.len());
            row["cache_checksum"] = json!(store::checksum(&bytes));
            records.push(row);
        }
    }
    let reimport = store::json_bytes(&Document::Take(p.target.clone()))?;
    store::publish(&out.join("target-editable.rig.json"), &reimport, false)?;
    let value = json!({"format":"sculta-rig-preview-v1","input_id":p.input_id,"width":width,"height":height,
        "fps":p.target.timing.fps,"skin":"native_scene_rig_scoped_weights_lbs","target_editable":"target-editable.rig.json",
        "records":records,"review":"unreviewed"});
    store::publish(
        &out.join("rig-preview.json"),
        &store::json_bytes(&value)?,
        false,
    )?;
    Ok(value)
}

pub fn run(args: &[String]) -> Result<Value, String> {
    let cmd = args.first().map(String::as_str).unwrap_or("schema");
    match cmd {
        "help" | "--help" | "schema" if args.len() <= 1 => Ok(json!({
            "formats":[FORMAT,TAKE_FORMAT],
            "operators":[format!("{HELP} inspect PACKAGE.json"),format!("{HELP} retarget PACKAGE.json --out TAKE.json"),
                format!("{HELP} sample PACKAGE.json --frame N [--take source|base|layered]"),
                format!("{HELP} render PACKAGE.json --out FRESH_DIR [--width W --height H --frames 0,12,24,36,48|all]")],
            "scope":"Z-up metres, strict native LBS skin with part-scoped weights on typed solids, flat bind-relative quaternion rotations and base root displacement, semantic rest-basis retarget, ordered masked gestures.",
            "limitations":"Not arbitrary GLB/BVH ingest, IK or mocap solving, weighted user mesh import, time warping, scale/shear keys, lip sync, or art approval.",
            "example":"examples/animation-production/rigs/calibration-actors.rig.json"
        })),
        "inspect" | "retarget" | "sample" | "render" => {
            let p = load(pos(args, 1, "rig package JSON")?)?;
            match cmd {
                "inspect" if args.len() == 2 => {
                    let native = build(&p.target, true)?;
                    if let Some(s) = &p.source {
                        build(s, true)?;
                    }
                    Ok(
                        json!({"id":p.input_id,"fps":p.target.timing.fps,"frames":p.target.timing.frames,
                        "source":p.source.as_ref().map(|s|json!({"rig":s.rig.id,"joints":s.rig.joints.len(),"skin_parts":s.rig.parts.len()})),
                        "target":{"rig":p.target.rig.id,"joints":native.rig.bones.len(),"skin_parts":native.rig.skins.len()},
                        "roles":p.target.roles,"layers":p.target.layers.iter().map(|l|json!({"id":l.id,"mask":l.mask,"start":l.start,"end":l.end,"mode":l.mode})).collect::<Vec<_>>(),
                        "status":"validated_native_bind_draft"}),
                    )
                }
                "retarget" => {
                    let flags = read_flags(&args[2..], &["--out"])?;
                    let out = require(&flags, "--out")?;
                    if p.source.is_none() {
                        return Err("E_RIG_TAKE: retarget needs an interchange package with source and target".into());
                    }
                    build(&p.target, true)?;
                    let bytes = store::json_bytes(&Document::Take(p.target))?;
                    let new = store::publish(Path::new(out), &bytes, true)?;
                    Ok(
                        json!({"id":p.input_id,"output":out,"format":TAKE_FORMAT,"new_file":new,"review":"unreviewed"}),
                    )
                }
                "sample" => {
                    let flags = read_flags(&args[2..], &["--frame", "--take"])?;
                    let f = count(require(&flags, "--frame")?, "frame")?;
                    let name = flags.get("--take").copied().unwrap_or("layered");
                    let (t, mix) = take(&p, name)?;
                    if f >= t.timing.frames {
                        return Err(format!("E_RIG_FRAME: {f} is outside the take"));
                    }
                    let native = build(t, mix)?;
                    let base = (name == "layered").then(|| build(t, false)).transpose()?;
                    let mut row = proof(t, &native, f, base.as_ref(), true)?;
                    row["take"] = json!(name);
                    Ok(row)
                }
                "render" => {
                    let flags =
                        read_flags(&args[2..], &["--out", "--width", "--height", "--frames"])?;
                    let out = Path::new(require(&flags, "--out")?);
                    let (w, h) = (
                        get_count(&flags, "--width", 640)?,
                        get_count(&flags, "--height", 480)?,
                    );
                    if !(96..=1024).contains(&w) || !(96..=1024).contains(&h) {
                        return Err("E_RIG_RENDER: 96..=1024 width and height".into());
                    }
                    let end = p.target.timing.frames - 1;
                    let frames = match flags.get("--frames").copied() {
                        Some("all") => (0..=end).collect(),
                        Some(raw) => raw
                            .split(',')
                            .map(|f| count(f, "render frame"))
                            .collect::<Result<Vec<_>, _>>()?,
                        None => BTreeSet::from([0, end / 4, end / 2, 3 * end / 4, end])
                            .into_iter()
                            .collect(),
                    };
                    let panes = if p.source.is_some() { 3 } else { 2 };
                    if frames.is_empty()
                        || frames.len() > 120
                        || frames.iter().any(|f| *f > end)
                        || frames.windows(2).any(|f| f[0] >= f[1])
                        || u64::from(w) * u64::from(h) * frames.len() as u64 * panes > 128_000_000
                    {
                        return Err("E_RIG_FRAME: choose 1..=120 strictly increasing in-range frames and <=128M total rendered pixels".into());
                    }
                    native_render(&p, out, w, h, &frames)
                }
                _ => Err(format!("E_USAGE: see {HELP} schema")),
            }
        }
        _ => Err(format!("E_USAGE: see {HELP} schema")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Package {
        let doc: Document = serde_json::from_str(include_str!(
            "../../../../examples/animation-production/rigs/calibration-actors.rig.json"
        ))
        .expect("checked fixture JSON");
        match doc {
            Document::Retarget(p) => p,
            Document::Take(_) => panic!("expected original source/target package"),
        }
    }
    fn failure(p: &Package, code: &str) {
        let error = p.prepare().err().expect("malformed rig rejected");
        assert!(error.starts_with(code), "{error}");
    }

    #[test]
    fn validates_reordered_joints_without_relaxing_native_hierarchy() {
        let mut p = fixture();
        p.target.joints.reverse();
        let result = p.prepare().expect("topological import");
        let native = build(&result.target, true).expect("valid strict native binding");
        assert_eq!(native.rig.bones[0].name, "anchor");
        for (idx, b) in native.rig.bones.iter().enumerate().skip(1) {
            let parent = native
                .rig
                .bone_index(b.parent.as_deref().expect("parented"))
                .expect("native joint");
            assert!(parent < idx);
        }
        let mut bad = fixture();
        bad.source.joints[1].parent = Some("crown".into());
        failure(&bad, "E_RIG_HIERARCHY");
        let mut flat = fixture();
        flat.target.joints[3].tail = flat.target.joints[3].head;
        failure(&flat, "E_RIG_AXIS");
    }

    #[test]
    fn refuses_ambiguous_maps_scale_tracks_and_malformed_quaternions() {
        let mut p = fixture();
        p.semantic_map[3].semantic = p.semantic_map[4].semantic.clone();
        failure(&p, "E_RIG_MAP");
        let mut p = fixture();
        p.target.joints[3].parent = Some("anchor".into());
        failure(&p, "E_RIG_MAP");
        let mut p = fixture();
        p.root_motion_scale = -1.0;
        failure(&p, "E_RIG_SCALE");
        let mut p = fixture();
        p.base.tracks[0].rotation[0].xyzw = [0.0; 4];
        failure(&p, "E_RIG_QUAT");
        let mut doc = serde_json::to_value(Document::Retarget(fixture())).expect("fixture object");
        doc["source"]["joints"][0]["scale"] = json!([1.0, 2.0, 1.0]);
        assert!(serde_json::from_value::<Document>(doc).is_err());
    }

    #[test]
    fn refuses_missing_duplicate_or_unreachable_part_binding_names() {
        let mut p = fixture();
        p.target.parts[0].bind_joints.clear();
        failure(&p, "E_RIG_SKIN");
        let mut p = fixture();
        p.source.parts[0].bind_joints[1] = p.source.parts[0].bind_joints[0].clone();
        failure(&p, "E_RIG_SKIN");
        let mut p = fixture();
        p.target.parts[0].bind_joints[2] = "no_such_joint".into();
        failure(&p, "E_RIG_SKIN");
    }

    #[test]
    fn retarget_conjugates_distinct_bind_axes_and_preserves_target_bone_length() {
        let p = fixture();
        let b = p.prepare().expect("retarget");
        let source = b.source.as_ref().expect("source retained");
        let source_joint = &p.source.joints[3];
        let target_joint = &p.target.joints[3];
        let a = local(source, &source_joint.name, 22, true).q;
        let d = local(&b.target, &target_joint.name, 22, true).q;
        assert!(
            q_dot(a, d).abs() < 0.999,
            "adding the same quat blindly is not retargeting"
        );
        let unbind = |r: Q, j: &Joint| {
            let b = basis(j).expect("joint rest basis");
            canonical(q_mul(q_mul(q_inv(b), r), b))
        };
        assert!(q_dot(unbind(a, source_joint), unbind(d, target_joint)).abs() > 1.0 - 1e-10);
        let target_len = length(sub(target_joint.tail, target_joint.head));
        assert!((target_len - length(sub(source_joint.tail, source_joint.head))).abs() > 0.02);
        let native = build(&b.target, true).expect("target scene");
        let f = |frame| {
            bone_world_segments_at(
                &native.rig,
                &native.anim,
                f64::from(b.target.timing.time(frame)),
            )
            .expect("native joint transforms")
        };
        for frame in [0, 12, 22, 35, 48] {
            let (_, head, tail) = f(frame)
                .into_iter()
                .find(|x| x.0 == target_joint.name)
                .expect("target joint");
            assert!((length(sub(tail, head)) - target_len).abs() < 1e-5);
        }
        let source_p = local(source, "pelvis", 48, false).p;
        assert_eq!(
            local(&b.target, "anchor", 48, false).p,
            mul(source_p, p.root_motion_scale)
        );
    }

    #[test]
    fn layer_preserves_untouched_local_channels_and_checks_its_named_mask() {
        let result = fixture().prepare().expect("retarget");
        let t = &result.target;
        let mut affected = 0;
        for f in 0..t.timing.frames {
            for j in &t.rig.joints {
                let plain = local(t, &j.name, f, false);
                let composed = local(t, &j.name, f, true);
                assert_eq!(plain.p, composed.p);
                if f <= 6 || f >= 41 || !["wing", "elink", "glove"].contains(&j.name.as_str()) {
                    assert_eq!(plain, composed, "locked {} f{f}", j.name);
                } else if plain != composed {
                    affected += 1;
                }
            }
        }
        assert!(affected > 45);
        let mut outside = fixture();
        outside.layers[0].mask.push("near_foot".into());
        failure(&outside, "E_RIG_MASK");
    }

    #[test]
    fn native_skin_changes_the_waving_sleeve_without_moving_locked_boot_vertices() {
        let p = fixture().prepare().expect("retarget");
        let b = build(&p.target, false).expect("base strict");
        let l = build(&p.target, true).expect("layered strict");
        let t = f64::from(p.target.timing.time(22));
        let pb = vertices(&b, "cuff_flex_a", t, true).expect("native base sleeve");
        let pl = vertices(&l, "cuff_flex_a", t, true).expect("native waving sleeve");
        assert!(max_delta(&pb, &pl) > 0.32);
        assert!(l.rig.imported_weights["cuff_flex_a"]
            .iter()
            .any(|w| w.weights[1] > 0.20));
        for name in [
            "boot_lock_a",
            "boot_lock_b",
            "sole_lock_a",
            "sole_lock_b",
            "ceramic_torso",
            "cuff_flex_b",
        ] {
            assert_eq!(
                vertices(&b, name, t, true).expect("base locked mesh"),
                vertices(&l, name, t, true).expect("layered locked mesh")
            );
        }
    }

    #[test]
    fn retargeted_editable_take_reimports_losslessly_and_keeps_gesture_layers() {
        let p = fixture().prepare().expect("retarget");
        let bytes = store::json_bytes(&Document::Take(p.target.clone())).expect("editable JSON");
        let recovered = serde_json::from_slice::<Document>(&bytes)
            .expect("typed take")
            .prepare()
            .expect("native reimport");
        assert!(recovered.source.is_none());
        assert_eq!(p.target, recovered.target);
        assert_eq!(
            p.target.layers[0].mask,
            ["gesture_shoulder", "gesture_elbow", "gesture_hand"]
        );
        assert_eq!(
            bytes,
            store::json_bytes(&Document::Take(recovered.target)).expect("stable format")
        );
    }

    #[test]
    fn embedded_stage_sample_preserves_native_deformation_and_host_camera() {
        let bytes = include_bytes!(
            "../../../../examples/animation-production/rigs/calibration-actors.rig.json"
        );
        let a = prepare_for_stage(bytes, "layered").expect("inline authored take");
        assert_eq!((a.fps(), a.frame_count()), (24, 49));
        let mut host = Scene::new();
        host.strict_manifold = true;
        host.add_box("set_platform", 4.0, 4.0, 0.1, Vec3::new(0.0, 0.0, -0.05))
            .expect("host floor");
        host.lighting.camera = Some(SceneCamera {
            eye: Vec3::new(2.0, -5.0, 1.9),
            target: Vec3::new(0.4, 0.0, 1.0),
            fov_deg: 30.0,
            aspect: None,
            near: 0.05,
            far: Some(25.0),
        });
        let camera = host.lighting.clone();
        let old_rig = host.rig.clone();
        let anchor = [0.8, 0.2, 1.025];
        let b = a
            .place_sample(&mut host, 22, "fixture_actor", anchor, 90.0)
            .expect("strict actor composition");
        assert_eq!(b["parts"].as_array().expect("placed mesh names").len(), 21);
        assert_eq!(host.part_names().len(), 22);
        assert_eq!(host.lighting, camera);
        assert_eq!(host.rig, old_rig);
        assert!(host.get_part("stage_floor").is_err());
        let native = vertices(
            &a.native,
            "cuff_flex_a",
            f64::from(a.timing.time(22)),
            false,
        )
        .expect("native sleeve");
        let from = sub(native[8], a.bind_root_m());
        let expected = add(anchor, [-from[1], from[0], from[2]]);
        let placed = host
            .get_part("fixture_actor__cuff_flex_a")
            .expect("placed sleeve")
            .verts[8];
        assert!(length(sub(expected, [placed.x, placed.y, placed.z])) < 1e-9);
        let joints = b["joints"].as_array().expect("native joint witnesses");
        let root: V = serde_json::from_value(joints[0]["head_m"].clone()).expect("placed root");
        assert!((root[0] - 0.8).abs() < 1e-8);
        assert!(
            root[1] < 0.2,
            "authored negative-X root displacement was rotated, not discarded"
        );
    }

    #[test]
    fn stage_binding_rejects_collisions_and_rolls_back_failed_strict_insert() {
        let bytes = include_bytes!(
            "../../../../examples/animation-production/rigs/calibration-actors.rig.json"
        );
        let a = prepare_for_stage(bytes, "base").expect("inline authored take");
        let mut host = Scene::new();
        host.strict_manifold = true;
        host.add_box("kid__illum_right", 0.2, 0.2, 0.2, Vec3::ZERO)
            .expect("existing late name");
        let old = host.part_names();
        let rev = host.revision();
        let err = a
            .place_sample(&mut host, 1, "kid", a.bind_root_m(), 0.0)
            .expect_err("no duplicate actor part");
        assert!(err.starts_with("E_RIG_STAGE_COLLISION"));
        assert_eq!(host.part_names(), old);
        assert_eq!(host.revision(), rev);
        host.max_faces_per_part = 150;
        let err = a
            .place_sample(&mut host, 1, "different", a.bind_root_m(), 0.0)
            .expect_err("host face budget");
        assert!(err.starts_with("E_RIG_STAGE_MESH"), "{err}");
        assert_eq!(host.part_names(), old);
        assert_eq!(host.revision(), rev);
    }

    #[test]
    fn native_renderer_observes_the_masked_deformation() {
        let p = fixture().prepare().expect("retarget");
        let base = build(&p.target, false).expect("base");
        let layer = build(&p.target, true).expect("layered");
        let mut ctx = LitRenderContext::default();
        let time = f64::from(p.target.timing.time(22));
        let opts = LitRenderOptions {
            samples: 1,
            denoise: false,
            ..LitRenderOptions::default()
        };
        let a = render_lit_png_bytes_ctx(&mut ctx, &base, 144, 160, 1, true, time, opts)
            .expect("native base");
        let b = render_lit_png_bytes_ctx(&mut ctx, &layer, 144, 160, 1, true, time, opts)
            .expect("native layered");
        assert!(a.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(b.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert_ne!(
            a, b,
            "the stage should render actual animated skinned geometry"
        );
    }
}
