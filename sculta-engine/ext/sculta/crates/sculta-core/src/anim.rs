//! Keyframe animation tracks, constraints, and glTF 2.0 `.glb` animation export.

use std::collections::HashMap;

use sculta_anim::constraints::{look_rotation, polyline_point};
use sculta_anim::easing::Easing;
use sculta_anim::fcurve::{Extrapolate, FCurve, Interp, Key};
pub use sculta_anim::fcurve::LoopMode;
use sculta_anim::gltf_anim::{
    build_animation_json, sample_curve_to_channel, Channel, ChannelPath, GltfInterp,
};
use serde_json::json;

use crate::instancing::{quat_to_mat3, Trs};
use crate::math::Vec3;

const VALID_EASES: &str = "linear, constant, step, quad_in, quad_out, quad_in_out, cubic_in, cubic_out, cubic_in_out, quart_in, quart_out, quart_in_out, back_out, bounce_out";

/// Scene-level keyframe animation data exported to glTF 2.0 `animations`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SceneAnim {
    /// Sampling rate in frames per second (`0.0` defaults to `24.0`).
    pub fps: f32,
    pub tracks: Vec<AnimTrack>,
    pub constraints: Vec<AnimConstraint>,
    /// Child node -> parent node hierarchy (e.g. `CarRoot -> Body -> WheelFL`).
    pub parents: HashMap<String, String>,
    pub quat_tracks: Vec<QuatAnimTrack>,
    /// Scalar tracks for animated light intensity, exposure, emissive strength.
    pub scalar_tracks: Vec<ScalarAnimTrack>,
    pub camera_shakes: Vec<CameraShakeSpec>,
    /// Layered animation clips with looping and crossfade envelopes.
    pub clips: Vec<AnimClipEntry>,
}

/// A layered animation clip with start offset, looping mode, and fade envelopes.
#[derive(Debug, Clone, PartialEq)]
pub struct AnimClipEntry {
    pub name: String,
    pub anim: SceneAnim,
    pub start: f32,
    pub duration: f32,
    pub loop_mode: LoopMode,
    pub fade_in: f32,
    pub fade_out: f32,
    pub weight: f32,
    /// Opt-in ordered, smoothstep bone-rotation override. Default/legacy
    /// clips retain their historically normalized blend behavior.
    pub rotation_overlay: bool,
}

/// A single quaternion keyframe `[x, y, z, w]`.
#[derive(Debug, Clone, PartialEq)]
pub struct QuatAnimKey {
    pub t: f32,
    pub q: [f64; 4],
    pub ease: String,
}

/// Sorted quaternion keyframes for one node.
#[derive(Debug, Clone, PartialEq)]
pub struct QuatAnimTrack {
    pub node: String,
    pub keys: Vec<QuatAnimKey>,
}

/// A single scalar keyframe.
#[derive(Debug, Clone, PartialEq)]
pub struct ScalarAnimKey {
    pub t: f32,
    pub v: f64,
}

/// Sorted scalar keyframes for one `(target, prop)` pair.
#[derive(Debug, Clone, PartialEq)]
pub struct ScalarAnimTrack {
    pub target: String,
    pub prop: String,
    pub keys: Vec<ScalarAnimKey>,
}

/// Procedural camera shake specification.
#[derive(Debug, Clone, PartialEq)]
pub struct CameraShakeSpec {
    pub camera: String,
    pub preset: String,
    pub influence: f64,
    pub speed: f64,
}

/// Animated transform property on a scene node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimProp {
    Pos,
    Rot,
    Scale,
}

/// A single keyframe in Sculta Z-up model space.
#[derive(Debug, Clone, PartialEq)]
pub struct AnimKey {
    pub t: f32,
    /// For `Rot`, Euler degrees `(rx, ry, rz)` applied as `Rz * Ry * Rx` in Sculta Z-up space.
    pub v: [f64; 3],
    pub ease: String,
}

/// Sorted keyframes for one `(node, prop)` pair.
#[derive(Debug, Clone, PartialEq)]
pub struct AnimTrack {
    pub node: String,
    pub prop: AnimProp,
    pub keys: Vec<AnimKey>,
}

/// Declarative animation constraint on a scene node.
#[derive(Debug, Clone, PartialEq)]
pub enum AnimConstraint {
    TrackTo {
        node: String,
        target: String,
    },
    FollowPath {
        node: String,
        path: Vec<[f64; 3]>,
        t0: f32,
        t1: f32,
    },
}

impl AnimConstraint {
    pub fn node(&self) -> &str {
        match self {
            AnimConstraint::TrackTo { node, .. } | AnimConstraint::FollowPath { node, .. } => node,
        }
    }
}

impl SceneAnim {
    /// Insert or replace a keyframe for `(node, prop)` at time `t`, keeping keys sorted by `t`.
    pub fn set_key(
        &mut self,
        node: impl Into<String>,
        prop: AnimProp,
        t: f32,
        v: [f64; 3],
        ease: impl Into<String>,
    ) {
        let node = node.into();
        let ease = ease.into();
        let key = AnimKey { t, v, ease };
        let track = match self
            .tracks
            .iter_mut()
            .find(|tr| tr.node == node && tr.prop == prop)
        {
            Some(tr) => tr,
            None => {
                self.tracks.push(AnimTrack {
                    node,
                    prop,
                    keys: Vec::new(),
                });
                match self.tracks.last_mut() {
                    Some(tr) => tr,
                    None => return,
                }
            }
        };
        let pos = track
            .keys
            .partition_point(|k| k.t.total_cmp(&t) == std::cmp::Ordering::Less);
        if pos < track.keys.len() && track.keys[pos].t == t {
            track.keys[pos] = key;
        } else {
            track.keys.insert(pos, key);
        }
    }

    /// Insert or replace a constraint for `(node, kind)`.
    pub fn set_constraint(&mut self, c: AnimConstraint) {
        let disc = std::mem::discriminant(&c);
        if let Some(slot) = self
            .constraints
            .iter_mut()
            .find(|existing| existing.node() == c.node() && std::mem::discriminant(*existing) == disc)
        {
            *slot = c;
        } else {
            self.constraints.push(c);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.iter().all(|tr| tr.keys.is_empty())
            && self.constraints.is_empty()
            && self.quat_tracks.iter().all(|tr| tr.keys.is_empty())
            && self.scalar_tracks.iter().all(|tr| tr.keys.is_empty())
            && self.clips.is_empty()
    }

    /// Maximum keyframe time or `FollowPath::t1` across all tracks and constraints (`0.0` if empty).
    pub fn duration(&self) -> f32 {
        let mut max_t: f32 = 0.0;
        for tr in &self.tracks {
            for k in &tr.keys {
                if k.t.is_finite() && k.t > max_t {
                    max_t = k.t;
                }
            }
        }
        for tr in &self.quat_tracks {
            for k in &tr.keys {
                if k.t.is_finite() && k.t > max_t {
                    max_t = k.t;
                }
            }
        }
        for tr in &self.scalar_tracks {
            for k in &tr.keys {
                if k.t.is_finite() && k.t > max_t {
                    max_t = k.t;
                }
            }
        }
        for c in &self.constraints {
            if let AnimConstraint::FollowPath { t1, .. } = c {
                if t1.is_finite() && *t1 > max_t {
                    max_t = *t1;
                }
            }
        }
        for c in &self.clips {
            if c.rotation_overlay {
                let end = c.start + c.duration;
                if end.is_finite() && end > max_t {
                    max_t = end;
                }
            }
        }
        max_t
    }

    /// World position of `node` at time `t` in Sculta Z-up scene units.
    ///
    /// Returns the `FollowPath` point if a `FollowPath` constraint exists for `node`
    /// (path points are absolute scene positions and replace `rest`), otherwise
    /// `rest + Pos` displacement.
    pub fn world_position_at(&self, node: &str, t: f64, rest: [f64; 3]) -> [f64; 3] {
        if let Some(AnimConstraint::FollowPath { path, t0, t1, .. }) = self
            .constraints
            .iter()
            .find(|c| matches!(c, AnimConstraint::FollowPath { node: n, .. } if n == node))
        {
            let path_f32: Vec<[f32; 3]> = path
                .iter()
                .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
                .collect();
            let u = eval_follow_path_u(t, *t0, *t1);
            let pt = polyline_point(&path_f32, u);
            return [pt[0] as f64, pt[1] as f64, pt[2] as f64];
        }
        if let Some(tr) = self
            .tracks
            .iter()
            .find(|tr| tr.node == node && tr.prop == AnimProp::Pos && !tr.keys.is_empty())
        {
            let disp = sample_track_vec3(&tr.keys, t);
            return [rest[0] + disp[0], rest[1] + disp[1], rest[2] + disp[2]];
        }
        rest
    }

    /// Sample `node`'s pose at time `t` in Sculta Z-up scene units.
    ///
    /// `rest_pos_of` returns the rest position of any node (part bbox centre, instance
    /// translation, light position, or camera eye) in Sculta Z-up scene units.
    pub fn pose_at(
        &self,
        node: &str,
        t: f64,
        rest_pos_of: &dyn Fn(&str) -> Option<[f64; 3]>,
    ) -> Pose {
        let rest = rest_pos_of(node).unwrap_or([0.0, 0.0, 0.0]);
        let has_follow_path = self
            .constraints
            .iter()
            .any(|c| matches!(c, AnimConstraint::FollowPath { node: n, .. } if n == node));
        let has_pos_track = self
            .tracks
            .iter()
            .any(|tr| tr.node == node && tr.prop == AnimProp::Pos && !tr.keys.is_empty());

        let (pos, has_pos) = if has_follow_path {
            let wp = self.world_position_at(node, t, rest);
            ([wp[0] - rest[0], wp[1] - rest[1], wp[2] - rest[2]], true)
        } else if let Some(tr) = self
            .tracks
            .iter()
            .find(|tr| tr.node == node && tr.prop == AnimProp::Pos && !tr.keys.is_empty())
        {
            (sample_track_vec3(&tr.keys, t), true)
        } else {
            ([0.0, 0.0, 0.0], has_pos_track)
        };

        let (rot, has_rot) = if let Some(AnimConstraint::TrackTo { target, .. }) = self
            .constraints
            .iter()
            .find(|c| matches!(c, AnimConstraint::TrackTo { node: n, .. } if n == node))
        {
            let node_pos = [rest[0] + pos[0], rest[1] + pos[1], rest[2] + pos[2]];
            let target_rest = rest_pos_of(target).unwrap_or([0.0, 0.0, 0.0]);
            let target_pos = self.world_position_at(target, t, target_rest);
            let fwd = [
                target_pos[0] - node_pos[0],
                target_pos[1] - node_pos[1],
                target_pos[2] - node_pos[2],
            ];
            let q = crate::lighting::look_rotation(fwd, [0.0, 0.0, 1.0])
                .unwrap_or([0.0, 0.0, 0.0, 1.0]);
            (q, true)
        } else if let Some(tr) = self
            .tracks
            .iter()
            .find(|tr| tr.node == node && tr.prop == AnimProp::Rot && !tr.keys.is_empty())
        {
            let [rx, ry, rz] = sample_track_vec3(&tr.keys, t);
            let trs = Trs::from_translation_rot_deg_scale(
                Vec3::ZERO,
                Vec3::new(rx, ry, rz),
                Vec3::new(1.0, 1.0, 1.0),
            );
            (trs.rotation, true)
        } else {
            ([0.0, 0.0, 0.0, 1.0], false)
        };

        let (scale, has_scale) = if let Some(tr) = self
            .tracks
            .iter()
            .find(|tr| tr.node == node && tr.prop == AnimProp::Scale && !tr.keys.is_empty())
        {
            (sample_track_vec3(&tr.keys, t), true)
        } else {
            ([1.0, 1.0, 1.0], false)
        };

        Pose {
            pos,
            rot,
            scale,
            has_pos,
            has_rot,
            has_scale,
        }
    }

    /// Insert or replace a layered clip by `entry.name`.
    /// If `entry.duration <= 0.0` (or non-finite), it is computed from `entry.anim.duration()`.
    pub fn add_clip(&mut self, mut entry: AnimClipEntry) {
        if !entry.duration.is_finite() || entry.duration <= 0.0 {
            entry.duration = entry.anim.duration();
        }
        if let Some(slot) = self.clips.iter_mut().find(|c| c.name == entry.name) {
            *slot = entry;
        } else {
            self.clips.push(entry);
        }
    }

    /// Evaluate and blend all active clips in `self.clips` for `node` at time `t`.
    /// Returns `None` if no clip contributes to any channel of `node`.
    pub fn eval_clips_pose_at(&self, node: &str, t: f64) -> Option<Pose> {
        let mut acc = Pose {
            pos: [0.0, 0.0, 0.0],
            rot: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0, 1.0, 1.0],
            has_pos: false,
            has_rot: false,
            has_scale: false,
        };
        let mut w_pos = 0.0_f64;
        let mut w_rot = 0.0_f64;
        let mut w_scale = 0.0_f64;

        for clip in &self.clips {
            if clip.rotation_overlay { continue; }
            let local = (t as f32) - clip.start;
            if local < 0.0 {
                continue;
            }
            let mut env = if clip.fade_in > 0.0 {
                (local / clip.fade_in).clamp(0.0, 1.0)
            } else {
                1.0
            };
            if clip.loop_mode == LoopMode::Once && clip.duration > 0.0 && clip.fade_out > 0.0 {
                env *= ((clip.duration - local) / clip.fade_out).clamp(0.0, 1.0);
            }
            let w = (clip.weight * env).clamp(0.0, 1.0) as f64;
            if w <= 1e-6 {
                continue;
            }
            let wrapped =
                sculta_anim::fcurve::wrap_time(local, clip.duration, clip.loop_mode) as f64;
            let p = clip.anim.keyed_pose_at(node, wrapped);

            if p.has_pos {
                let new_w = w_pos + w;
                let alpha = w / new_w;
                acc.pos = [
                    acc.pos[0] + (p.pos[0] - acc.pos[0]) * alpha,
                    acc.pos[1] + (p.pos[1] - acc.pos[1]) * alpha,
                    acc.pos[2] + (p.pos[2] - acc.pos[2]) * alpha,
                ];
                w_pos = new_w;
                acc.has_pos = true;
            }
            if p.has_rot {
                let new_w = w_rot + w;
                let alpha = w / new_w;
                acc.rot = if w_rot == 0.0 {
                    normalize_quat_f64(p.rot)
                } else {
                    slerp_quat(acc.rot, p.rot, alpha)
                };
                w_rot = new_w;
                acc.has_rot = true;
            }
            if p.has_scale {
                let new_w = w_scale + w;
                let alpha = w / new_w;
                acc.scale = [
                    acc.scale[0] + (p.scale[0] - acc.scale[0]) * alpha,
                    acc.scale[1] + (p.scale[1] - acc.scale[1]) * alpha,
                    acc.scale[2] + (p.scale[2] - acc.scale[2]) * alpha,
                ];
                w_scale = new_w;
                acc.has_scale = true;
            }
        }

        if acc.has_pos || acc.has_rot || acc.has_scale {
            Some(acc)
        } else {
            None
        }
    }

    /// Raw keyed local pose of `node` at `t`: Pos offset, Rot (Euler XYZ deg → quat via
    /// Trs::from_translation_rot_deg_scale), Scale, and quat_tracks via eval_quat when no Rot
    /// track. IGNORES FollowPath/TrackTo constraints. Used for skeleton bones.
    pub fn keyed_pose_at(&self, node: &str, t: f64) -> Pose {
        let (pos, has_pos) = if let Some(tr) = self
            .tracks
            .iter()
            .find(|tr| tr.node == node && tr.prop == AnimProp::Pos && !tr.keys.is_empty())
        {
            (sample_track_vec3(&tr.keys, t), true)
        } else {
            ([0.0, 0.0, 0.0], false)
        };

        let (rot, has_rot) = if let Some(tr) = self
            .tracks
            .iter()
            .find(|tr| tr.node == node && tr.prop == AnimProp::Rot && !tr.keys.is_empty())
        {
            let [rx, ry, rz] = sample_track_vec3(&tr.keys, t);
            let trs = Trs::from_translation_rot_deg_scale(
                Vec3::ZERO,
                Vec3::new(rx, ry, rz),
                Vec3::new(1.0, 1.0, 1.0),
            );
            (trs.rotation, true)
        } else if let Some(q) = self.eval_quat(node, t) {
            (q, true)
        } else {
            ([0.0, 0.0, 0.0, 1.0], false)
        };

        let (scale, has_scale) = if let Some(tr) = self
            .tracks
            .iter()
            .find(|tr| tr.node == node && tr.prop == AnimProp::Scale && !tr.keys.is_empty())
        {
            (sample_track_vec3(&tr.keys, t), true)
        } else {
            ([1.0, 1.0, 1.0], false)
        };

        let mut pose = Pose {
            pos,
            rot,
            scale,
            has_pos,
            has_rot,
            has_scale,
        };
        if !self.clips.is_empty() {
            if let Some(cp) = self.eval_clips_pose_at(node, t) {
                if cp.has_pos {
                    pose.pos = cp.pos;
                    pose.has_pos = true;
                }
                if cp.has_rot {
                    pose.rot = cp.rot;
                    pose.has_rot = true;
                }
                if cp.has_scale {
                    pose.scale = cp.scale;
                    pose.has_scale = true;
                }
            }
            // Ordered absolute local rotation overrides, not additive.
            // A sparse cue affects only its named rotation channels.
            // Zero envelope leaves the keyed/legacy pose byte-for-byte alone.
            for clip in &self.clips {
                if !clip.rotation_overlay {
                    continue;
                }
                let local = t - f64::from(clip.start);
                let duration = f64::from(clip.duration);
                if !local.is_finite() || local <= 0.0 || local >= duration {
                    continue;
                }
                let smooth = |u: f64| {
                    let u = u.clamp(0.0, 1.0);
                    u * u * (3.0 - 2.0 * u)
                };
                // Parser enforces strictly positive fades and finite duration.
                let weight = f64::from(clip.weight)
                    * smooth(local / f64::from(clip.fade_in))
                    * smooth((duration - local) / f64::from(clip.fade_out));
                if !weight.is_finite() || weight <= 0.0 {
                    continue;
                }
                let p = clip.anim.keyed_pose_at(node, local);
                if p.has_rot {
                    pose.rot = if weight >= 1.0 {
                        p.rot
                    } else {
                        slerp_quat(pose.rot, p.rot, weight)
                    };
                    pose.has_rot = true;
                }
            }
        }
        pose
    }

    /// Set `child`'s parent node for hierarchical transforms.
    pub fn set_parent(&mut self, child: impl Into<String>, parent: impl Into<String>) {
        self.parents.insert(child.into(), parent.into());
    }

    /// Insert or replace a quaternion keyframe for `node` at time `t`, keeping keys
    /// sorted by `t`. The quaternion is normalised (`[0, 0, 0, 1]` if degenerate).
    pub fn set_quat_key(&mut self, node: impl Into<String>, t: f32, q: [f64; 4]) {
        self.set_quat_key_eased(node, t, q, "linear");
    }

    /// Insert or replace an eased quaternion keyframe for `node` at time `t`, keeping keys
    /// sorted by `t`. The quaternion is normalised (`[0, 0, 0, 1]` if degenerate).
    pub fn set_quat_key_eased(
        &mut self,
        node: impl Into<String>,
        t: f32,
        q: [f64; 4],
        ease: &str,
    ) {
        let node = node.into();
        let ease = if ease.is_empty() {
            "linear".to_string()
        } else {
            ease.to_string()
        };
        let key = QuatAnimKey {
            t,
            q: normalize_quat_f64(q),
            ease,
        };
        let track = match self.quat_tracks.iter_mut().find(|tr| tr.node == node) {
            Some(tr) => tr,
            None => {
                self.quat_tracks.push(QuatAnimTrack {
                    node,
                    keys: Vec::new(),
                });
                match self.quat_tracks.last_mut() {
                    Some(tr) => tr,
                    None => return,
                }
            }
        };
        let pos = track
            .keys
            .partition_point(|k| k.t.total_cmp(&t) == std::cmp::Ordering::Less);
        if pos < track.keys.len() && track.keys[pos].t == t {
            track.keys[pos] = key;
        } else {
            track.keys.insert(pos, key);
        }
    }

    /// Evaluate `node`'s quaternion track at time `t` using shortest-arc slerp with
    /// the segment start key's easing curve.
    /// Holds the first/last key outside the keyed range.
    pub fn eval_quat(&self, node: &str, t: f64) -> Option<[f64; 4]> {
        let track = self
            .quat_tracks
            .iter()
            .find(|tr| tr.node == node && !tr.keys.is_empty())?;
        let first = track.keys.first()?;
        let last = track.keys.last()?;
        if t <= first.t as f64 {
            return Some(first.q);
        }
        if t >= last.t as f64 {
            return Some(last.q);
        }
        let pos = track
            .keys
            .partition_point(|k| (k.t as f64) <= t);
        if pos == 0 || pos >= track.keys.len() {
            return Some(if pos == 0 { first.q } else { last.q });
        }
        let k0 = &track.keys[pos - 1];
        let k1 = &track.keys[pos];
        let span = (k1.t as f64) - (k0.t as f64);
        let u = if span > 0.0 {
            ((t - (k0.t as f64)) / span).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let eased = match k0.ease.as_str() {
            "constant" | "step" => 0.0,
            name => Easing::from_name(name)
                .unwrap_or(Easing::Linear)
                .apply(u as f32) as f64,
        };
        Some(slerp_quat(k0.q, k1.q, eased))
    }

    /// Insert or replace a scalar keyframe for `(target, prop)` at time `t`,
    /// keeping keys sorted by `t`.
    pub fn set_scalar_key(
        &mut self,
        target: impl Into<String>,
        prop: impl Into<String>,
        t: f32,
        v: f64,
    ) {
        let target = target.into();
        let prop = prop.into();
        let key = ScalarAnimKey { t, v };
        let track = match self
            .scalar_tracks
            .iter_mut()
            .find(|tr| tr.target == target && tr.prop == prop)
        {
            Some(tr) => tr,
            None => {
                self.scalar_tracks.push(ScalarAnimTrack {
                    target,
                    prop,
                    keys: Vec::new(),
                });
                match self.scalar_tracks.last_mut() {
                    Some(tr) => tr,
                    None => return,
                }
            }
        };
        let pos = track
            .keys
            .partition_point(|k| k.t.total_cmp(&t) == std::cmp::Ordering::Less);
        if pos < track.keys.len() && track.keys[pos].t == t {
            track.keys[pos] = key;
        } else {
            track.keys.insert(pos, key);
        }
    }

    /// Evaluate a scalar track at time `t` with linear interpolation.
    /// Holds the first/last key outside the keyed range.
    pub fn eval_scalar(&self, target: &str, prop: &str, t: f64) -> Option<f64> {
        let track = self
            .scalar_tracks
            .iter()
            .find(|tr| tr.target == target && tr.prop == prop && !tr.keys.is_empty())?;
        let first = track.keys.first()?;
        let last = track.keys.last()?;
        if t <= first.t as f64 {
            return Some(first.v);
        }
        if t >= last.t as f64 {
            return Some(last.v);
        }
        let pos = track
            .keys
            .partition_point(|k| (k.t as f64) <= t);
        if pos == 0 || pos >= track.keys.len() {
            return Some(if pos == 0 { first.v } else { last.v });
        }
        let k0 = &track.keys[pos - 1];
        let k1 = &track.keys[pos];
        let span = (k1.t as f64) - (k0.t as f64);
        if span <= 0.0 {
            return Some(k1.v);
        }
        let u = ((t - (k0.t as f64)) / span).clamp(0.0, 1.0);
        Some(k0.v + (k1.v - k0.v) * u)
    }

    /// Import animation data from a JSON description.
    ///
    /// Supported keys: `"fps"`, `"parents"` (`{child: parent}`), `"tracks"`
    /// (`[{node, prop: "pos"|"rot"|"scale", keys: [[t,x,y,z],...]}]`),
    /// `"quat_tracks"` (`[{node, keys: [[t,x,y,z,w,ease?],...]}]`) and
    /// `"scalar_tracks"` (`[{target, prop, keys: [[t,val],...]}]`).
    /// Returns the total number of keyframes imported.
    pub fn import_json(&mut self, json_str: &str) -> Result<usize, String> {
        let root: serde_json::Value = serde_json::from_str(json_str)
            .map_err(|e| format!("invalid animation JSON: {e}"))?;
        let obj = root
            .as_object()
            .ok_or_else(|| "animation JSON root must be an object".to_string())?;
        let mut count = 0usize;

        if let Some(v) = obj.get("fps") {
            let fps = v
                .as_f64()
                .filter(|f| f.is_finite())
                .ok_or_else(|| "'fps' must be a finite number".to_string())?;
            self.fps = fps as f32;
        }

        if let Some(v) = obj.get("parents") {
            let map = v
                .as_object()
                .ok_or_else(|| "'parents' must be an object".to_string())?;
            for (child, parent) in map {
                let parent = parent
                    .as_str()
                    .ok_or_else(|| format!("parent for '{child}' must be a string"))?;
                self.set_parent(child.clone(), parent.to_string());
            }
        }

        if let Some(v) = obj.get("tracks") {
            let arr = v
                .as_array()
                .ok_or_else(|| "'tracks' must be an array".to_string())?;
            for (i, item) in arr.iter().enumerate() {
                let o = item
                    .as_object()
                    .ok_or_else(|| format!("tracks[{i}] must be an object"))?;
                let node = o
                    .get("node")
                    .and_then(|x| x.as_str())
                    .ok_or_else(|| format!("tracks[{i}].node must be a string"))?;
                let prop_str = o
                    .get("prop")
                    .and_then(|x| x.as_str())
                    .ok_or_else(|| format!("tracks[{i}].prop must be a string"))?;
                let prop_lower = prop_str.to_ascii_lowercase();
                let prop = match prop_lower.as_str() {
                    "pos" => AnimProp::Pos,
                    "rot" => AnimProp::Rot,
                    "scale" => AnimProp::Scale,
                    _ => {
                        return Err(format!(
                            "tracks[{i}].prop '{prop_str}' must be one of pos, rot, scale"
                        ));
                    }
                };
                let keys = o
                    .get("keys")
                    .and_then(|x| x.as_array())
                    .ok_or_else(|| format!("tracks[{i}].keys must be an array"))?;
                for (j, key) in keys.iter().enumerate() {
                    let (t, vec3) = parse_json_vec3_key(key)
                        .map_err(|e| format!("tracks[{i}].keys[{j}]: {e}"))?;
                    self.set_key(node, prop, t, vec3, "linear");
                    count += 1;
                }
            }
        }

        if let Some(v) = obj.get("quat_tracks") {
            let arr = v
                .as_array()
                .ok_or_else(|| "'quat_tracks' must be an array".to_string())?;
            for (i, item) in arr.iter().enumerate() {
                let o = item
                    .as_object()
                    .ok_or_else(|| format!("quat_tracks[{i}] must be an object"))?;
                let node = o
                    .get("node")
                    .and_then(|x| x.as_str())
                    .ok_or_else(|| format!("quat_tracks[{i}].node must be a string"))?;
                let keys = o
                    .get("keys")
                    .and_then(|x| x.as_array())
                    .ok_or_else(|| format!("quat_tracks[{i}].keys must be an array"))?;
                for (j, key) in keys.iter().enumerate() {
                    let (t, q, ease) = parse_json_quat_key(key)
                        .map_err(|e| format!("quat_tracks[{i}].keys[{j}]: {e}"))?;
                    self.set_quat_key_eased(node, t, q, &ease);
                    count += 1;
                }
            }
        }

        if let Some(v) = obj.get("scalar_tracks") {
            let arr = v
                .as_array()
                .ok_or_else(|| "'scalar_tracks' must be an array".to_string())?;
            for (i, item) in arr.iter().enumerate() {
                let o = item
                    .as_object()
                    .ok_or_else(|| format!("scalar_tracks[{i}] must be an object"))?;
                let target = o
                    .get("target")
                    .and_then(|x| x.as_str())
                    .ok_or_else(|| format!("scalar_tracks[{i}].target must be a string"))?;
                let prop = o
                    .get("prop")
                    .and_then(|x| x.as_str())
                    .ok_or_else(|| format!("scalar_tracks[{i}].prop must be a string"))?;
                let keys = o
                    .get("keys")
                    .and_then(|x| x.as_array())
                    .ok_or_else(|| format!("scalar_tracks[{i}].keys must be an array"))?;
                for (j, key) in keys.iter().enumerate() {
                    let (t, val) = parse_json_scalar_key(key)
                        .map_err(|e| format!("scalar_tracks[{i}].keys[{j}]: {e}"))?;
                    self.set_scalar_key(target, prop, t, val);
                    count += 1;
                }
            }
        }

        Ok(count)
    }
}

fn normalize_quat_f64(q: [f64; 4]) -> [f64; 4] {
    let len_sq = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3];
    if !len_sq.is_finite() || len_sq <= 1e-24 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let inv = 1.0 / len_sq.sqrt();
    [q[0] * inv, q[1] * inv, q[2] * inv, q[3] * inv]
}

pub(crate) fn slerp_quat(a: [f64; 4], b: [f64; 4], u: f64) -> [f64; 4] {
    let a = normalize_quat_f64(a);
    let mut b = normalize_quat_f64(b);
    let mut dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    if dot < 0.0 {
        b = [-b[0], -b[1], -b[2], -b[3]];
        dot = -dot;
    }
    dot = dot.clamp(-1.0, 1.0);
    if dot > 0.9995 {
        return normalize_quat_f64([
            a[0] + (b[0] - a[0]) * u,
            a[1] + (b[1] - a[1]) * u,
            a[2] + (b[2] - a[2]) * u,
            a[3] + (b[3] - a[3]) * u,
        ]);
    }
    let theta_0 = dot.acos();
    let sin_0 = theta_0.sin();
    let theta = theta_0 * u;
    let s0 = (theta_0 - theta).sin() / sin_0;
    let s1 = theta.sin() / sin_0;
    normalize_quat_f64([
        a[0] * s0 + b[0] * s1,
        a[1] * s0 + b[1] * s1,
        a[2] * s0 + b[2] * s1,
        a[3] * s0 + b[3] * s1,
    ])
}

fn parse_json_vec3_key(key: &serde_json::Value) -> Result<(f32, [f64; 3]), String> {
    let arr = key
        .as_array()
        .ok_or_else(|| "key must be an array [t, x, y, z]".to_string())?;
    if arr.len() != 4 {
        return Err(format!(
            "expected 4 numbers [t, x, y, z], got {}",
            arr.len()
        ));
    }
    let t = arr[0]
        .as_f64()
        .filter(|v| v.is_finite())
        .ok_or_else(|| "time must be a finite number".to_string())? as f32;
    let mut v = [0.0; 3];
    for (i, slot) in v.iter_mut().enumerate() {
        *slot = arr[i + 1]
            .as_f64()
            .filter(|x| x.is_finite())
            .ok_or_else(|| format!("component {i} must be a finite number"))?;
    }
    Ok((t, v))
}

fn parse_json_quat_key(key: &serde_json::Value) -> Result<(f32, [f64; 4], String), String> {
    let arr = key
        .as_array()
        .ok_or_else(|| "key must be an array [t, x, y, z, w, ease?]".to_string())?;
    if arr.len() != 5 && arr.len() != 6 {
        return Err(format!(
            "expected 5 or 6 elements [t, x, y, z, w, ease?], got {}",
            arr.len()
        ));
    }
    let t = arr[0]
        .as_f64()
        .filter(|v| v.is_finite())
        .ok_or_else(|| "time must be a finite number".to_string())? as f32;
    let mut q = [0.0; 4];
    for (i, slot) in q.iter_mut().enumerate() {
        *slot = arr[i + 1]
            .as_f64()
            .filter(|x| x.is_finite())
            .ok_or_else(|| format!("component {i} must be a finite number"))?;
    }
    let ease = match arr.get(5).and_then(|v| v.as_str()) {
        Some(s) if !s.is_empty() => s.to_string(),
        _ => "linear".to_string(),
    };
    Ok((t, q, ease))
}

fn parse_json_scalar_key(key: &serde_json::Value) -> Result<(f32, f64), String> {
    let arr = key
        .as_array()
        .ok_or_else(|| "key must be an array [t, value]".to_string())?;
    if arr.len() != 2 {
        return Err(format!("expected 2 numbers [t, value], got {}", arr.len()));
    }
    let t = arr[0]
        .as_f64()
        .filter(|v| v.is_finite())
        .ok_or_else(|| "time must be a finite number".to_string())? as f32;
    let v = arr[1]
        .as_f64()
        .filter(|x| x.is_finite())
        .ok_or_else(|| "value must be a finite number".to_string())?;
    Ok((t, v))
}

/// Evaluated transform pose of a node at a time `t` in Sculta Z-up scene space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    /// Displacement added to the node's rest position.
    pub pos: [f64; 3],
    /// Unit quaternion `[x, y, z, w]`, identity `[0, 0, 0, 1]` if no `Rot` track or `TrackTo`.
    pub rot: [f64; 4],
    /// Scale `[sx, sy, sz]`, `[1.0, 1.0, 1.0]` if none.
    pub scale: [f64; 3],
    pub has_pos: bool,
    pub has_rot: bool,
    pub has_scale: bool,
}

/// Validate an easing name accepted by `key(..., ease=...)`.
pub fn validate_ease(name: &str) -> Result<(), String> {
    if matches!(name, "linear" | "constant" | "step") || Easing::from_name(name).is_some() {
        Ok(())
    } else {
        Err(format!("unknown ease '{name}'; valid: {VALID_EASES}"))
    }
}

fn ease_to_interp(name: &str) -> Result<Interp, String> {
    match name {
        "linear" => Ok(Interp::Linear),
        "constant" | "step" => Ok(Interp::Constant),
        other => match Easing::from_name(other) {
            Some(e) => Ok(Interp::Ease(e)),
            None => Err(format!("unknown ease '{other}'; valid: {VALID_EASES}")),
        },
    }
}

fn find_node_index(nodes: &[serde_json::Value], name: &str) -> Result<usize, String> {
    let named = |n: &serde_json::Value| n.get("name").and_then(|v| v.as_str()) == Some(name);
    nodes
        .iter()
        .position(|n| {
            named(n)
                && (n.get("mesh").is_some()
                    || n.get("camera").is_some()
                    || n.get("extensions").is_some())
        })
        .or_else(|| nodes.iter().position(named))
        .ok_or_else(|| format!("animation target '{name}' not found in exported scene"))
}

fn static_node_translation(nodes: &[serde_json::Value], idx: usize) -> [f32; 3] {
    let Some(arr) = nodes
        .get(idx)
        .and_then(|n| n.get("translation"))
        .and_then(|v| v.as_array())
    else {
        return [0.0, 0.0, 0.0];
    };
    if arr.len() < 3 {
        return [0.0, 0.0, 0.0];
    }
    [
        arr[0].as_f64().unwrap_or(0.0) as f32,
        arr[1].as_f64().unwrap_or(0.0) as f32,
        arr[2].as_f64().unwrap_or(0.0) as f32,
    ]
}

fn to_gltf_pos(v: [f64; 3], yup: bool, mpu: f64) -> [f32; 3] {
    let x = v[0] * mpu;
    let y = v[1] * mpu;
    let z = v[2] * mpu;
    if yup {
        [x as f32, z as f32, (-y) as f32]
    } else {
        [x as f32, y as f32, z as f32]
    }
}

fn to_gltf_scale(v: [f64; 3], yup: bool) -> [f32; 3] {
    if yup {
        [v[0] as f32, v[2] as f32, v[1] as f32]
    } else {
        [v[0] as f32, v[1] as f32, v[2] as f32]
    }
}

fn sample_times(fps: f32, duration: f32) -> Vec<f32> {
    let end = if duration.is_finite() && duration > 0.0 {
        duration
    } else {
        0.0
    };
    let steps = ((end as f64) * (fps as f64)).ceil().clamp(1.0, 100_000.0) as usize;
    let sample_count = steps + 1;
    let mut times = Vec::with_capacity(sample_count);
    for i in 0..sample_count {
        let t = if sample_count > 1 && i == sample_count - 1 {
            end
        } else {
            (i as f32 / fps).min(end)
        };
        if times.last().is_some_and(|&prev| t <= prev) {
            continue;
        }
        times.push(t);
    }
    times
}

fn normalize_quat(q: [f64; 4]) -> [f32; 4] {
    let len_sq = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3];
    if !len_sq.is_finite() || len_sq <= 1e-24 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let inv = 1.0 / len_sq.sqrt();
    [
        (q[0] * inv) as f32,
        (q[1] * inv) as f32,
        (q[2] * inv) as f32,
        (q[3] * inv) as f32,
    ]
}

/// Convert a unit quaternion `[x, y, z, w]` in Sculta Z-up space to Euler XYZ degrees
/// `[rx, ry, rz]` matching `Rz * Ry * Rx` (`Vec3::euler_xyz_deg_matrix` / `Trs::from_translation_rot_deg_scale`).
pub fn quat_to_euler_xyz_deg(q: [f64; 4]) -> [f64; 3] {
    let len_sq = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3];
    let qn = if !len_sq.is_finite() || len_sq <= 1e-24 {
        [0.0, 0.0, 0.0, 1.0]
    } else {
        let inv = 1.0 / len_sq.sqrt();
        [q[0] * inv, q[1] * inv, q[2] * inv, q[3] * inv]
    };
    let r = quat_to_mat3(qn);
    let sy = (-r[2][0]).clamp(-1.0, 1.0);
    let ry = sy.asin();
    let cy = ry.cos();
    let (rx, rz) = if cy.abs() > 1e-6 {
        (r[2][1].atan2(r[2][2]), r[1][0].atan2(r[0][0]))
    } else {
        ((-r[1][2]).atan2(r[1][1]), 0.0)
    };
    [rx.to_degrees(), ry.to_degrees(), rz.to_degrees()]
}

fn align_hemisphere(mut q: [f32; 4], prev: Option<[f32; 4]>) -> [f32; 4] {
    if let Some(p) = prev {
        let dot = q[0] * p[0] + q[1] * p[1] + q[2] * p[2] + q[3] * p[3];
        if dot < 0.0 {
            q = [-q[0], -q[1], -q[2], -q[3]];
        }
    }
    q
}

fn eval_follow_path_u(t: f64, t0: f32, t1: f32) -> f32 {
    let span = (t1 as f64) - (t0 as f64);
    if span.is_finite() && span > 0.0 {
        ((t - (t0 as f64)) / span).clamp(0.0, 1.0) as f32
    } else if t >= (t1 as f64) {
        1.0
    } else {
        0.0
    }
}

fn eval_vec3_curves(curves: &[FCurve; 3], t: f32) -> [f64; 3] {
    [
        curves[0].eval(t) as f64,
        curves[1].eval(t) as f64,
        curves[2].eval(t) as f64,
    ]
}

fn build_vec3_curves_with(
    keys: &[AnimKey],
    map: impl Fn([f64; 3]) -> [f32; 3],
    mut resolve_ease: impl FnMut(&str) -> Result<Interp, String>,
) -> Result<[FCurve; 3], String> {
    let mut c0 = FCurve::new(Extrapolate::Constant);
    let mut c1 = FCurve::new(Extrapolate::Constant);
    let mut c2 = FCurve::new(Extrapolate::Constant);
    for k in keys {
        let interp = resolve_ease(&k.ease)?;
        let v = map(k.v);
        c0.insert_key(Key::new(k.t, v[0], interp));
        c1.insert_key(Key::new(k.t, v[1], interp));
        c2.insert_key(Key::new(k.t, v[2], interp));
    }
    Ok([c0, c1, c2])
}

fn build_vec3_curves(
    keys: &[AnimKey],
    map: impl Fn([f64; 3]) -> [f32; 3],
) -> Result<[FCurve; 3], String> {
    build_vec3_curves_with(keys, map, ease_to_interp)
}

fn sample_track_vec3(keys: &[AnimKey], t: f64) -> [f64; 3] {
    let curves = build_vec3_curves_with(
        keys,
        |v| [v[0] as f32, v[1] as f32, v[2] as f32],
        |ease| Ok(ease_to_interp(ease).unwrap_or(Interp::Linear)),
    )
    .unwrap_or_else(|_| {
        [
            FCurve::new(Extrapolate::Constant),
            FCurve::new(Extrapolate::Constant),
            FCurve::new(Extrapolate::Constant),
        ]
    });
    eval_vec3_curves(&curves, t as f32)
}

fn has_direct_exportable_data(anim: &SceneAnim) -> bool {
    anim.tracks.iter().any(|tr| !tr.keys.is_empty())
        || !anim.constraints.is_empty()
        || anim.quat_tracks.iter().any(|qt| !qt.keys.is_empty())
}

fn emit_anim_channels(
    anim: &SceneAnim,
    anim_name: &str,
    nodes_snapshot: &[serde_json::Value],
    root: &mut serde_json::Value,
    bin: &mut Vec<u8>,
    yup: bool,
    meters_per_unit: f64,
) -> Result<Option<serde_json::Value>, String> {
    let fps = if anim.fps > 0.0 && anim.fps.is_finite() {
        anim.fps
    } else {
        24.0
    };
    let duration = anim.duration();
    let times = sample_times(fps, duration);
    let up = if yup {
        [0.0_f32, 1.0, 0.0]
    } else {
        [0.0_f32, 0.0, 1.0]
    };

    // Collect all target node names in deterministic order.
    let mut node_names: Vec<String> = Vec::new();
    let mut push_name = |name: &str| {
        if !node_names.iter().any(|n| n == name) {
            node_names.push(name.to_string());
        }
    };
    for tr in &anim.tracks {
        if !tr.keys.is_empty() {
            push_name(&tr.node);
        }
    }
    for qt in &anim.quat_tracks {
        if !qt.keys.is_empty() {
            push_name(&qt.node);
        }
    }
    for c in &anim.constraints {
        push_name(c.node());
    }

    if node_names.is_empty() {
        return Ok(None);
    }

    // Resolve node indices (and verify TrackTo targets exist).
    let mut node_indices: HashMap<String, usize> = HashMap::new();
    for name in &node_names {
        let idx = find_node_index(nodes_snapshot, name)?;
        node_indices.insert(name.clone(), idx);
    }
    for c in &anim.constraints {
        if let AnimConstraint::TrackTo { target, .. } = c {
            if !node_indices.contains_key(target) {
                let idx = find_node_index(nodes_snapshot, target)?;
                node_indices.insert(target.clone(), idx);
            }
        }
    }

    // Pass 1: translation channels (FollowPath overrides Pos keys) so TrackTo can read them.
    let mut sampled_translations: HashMap<String, Vec<[f32; 3]>> = HashMap::new();
    let mut translation_channels: HashMap<String, Channel> = HashMap::new();

    for name in &node_names {
        let Some(&node_idx) = node_indices.get(name) else {
            continue;
        };
        if let Some(AnimConstraint::FollowPath { path, t0, t1, .. }) = anim
            .constraints
            .iter()
            .find(|c| matches!(c, AnimConstraint::FollowPath { node, .. } if node == name))
        {
            let gltf_path: Vec<[f32; 3]> = path
                .iter()
                .map(|&p| to_gltf_pos(p, yup, meters_per_unit))
                .collect();
            let mut values = Vec::with_capacity(times.len() * 3);
            let mut per_frame = Vec::with_capacity(times.len());
            for &t in &times {
                let u = eval_follow_path_u(t as f64, *t0, *t1);
                let pt = polyline_point(&gltf_path, u);
                per_frame.push(pt);
                values.extend_from_slice(&pt);
            }
            sampled_translations.insert(name.clone(), per_frame);
            translation_channels.insert(
                name.clone(),
                Channel {
                    node: node_idx,
                    path: ChannelPath::Translation,
                    times: times.clone(),
                    values,
                    interp: GltfInterp::Linear,
                },
            );
        } else if let Some(tr) = anim
            .tracks
            .iter()
            .find(|tr| tr.node == *name && tr.prop == AnimProp::Pos && !tr.keys.is_empty())
        {
            let rest = static_node_translation(nodes_snapshot, node_idx);
            let curves = build_vec3_curves(&tr.keys, |v| {
                let d = to_gltf_pos(v, yup, meters_per_unit);
                [rest[0] + d[0], rest[1] + d[1], rest[2] + d[2]]
            })?;
            let ch = sample_curve_to_channel(
                node_idx,
                ChannelPath::Translation,
                &[&curves[0], &curves[1], &curves[2]],
                fps,
                0.0,
                duration,
            );
            let per_frame: Vec<[f32; 3]> = ch
                .values
                .chunks_exact(3)
                .map(|c| [c[0], c[1], c[2]])
                .collect();
            sampled_translations.insert(name.clone(), per_frame);
            translation_channels.insert(name.clone(), ch);
        }
    }

    // Pass 2: assemble all channels in deterministic per-node order (translation, rotation, scale).
    let mut channels: Vec<Channel> = Vec::new();
    for name in &node_names {
        let Some(&node_idx) = node_indices.get(name) else {
            continue;
        };
        if let Some(ch) = translation_channels.remove(name) {
            channels.push(ch);
        }

        // Rotation: TrackTo overrides Rot keys; Rot keys override quat_tracks.
        if let Some(AnimConstraint::TrackTo { target, .. }) = anim
            .constraints
            .iter()
            .find(|c| matches!(c, AnimConstraint::TrackTo { node, .. } if node == name))
        {
            let Some(&target_idx) = node_indices.get(target) else {
                return Err(format!(
                    "animation target '{target}' not found in exported scene"
                ));
            };
            let static_pos = static_node_translation(nodes_snapshot, node_idx);
            let static_tgt = static_node_translation(nodes_snapshot, target_idx);
            let pos_samples = sampled_translations.get(name);
            let tgt_samples = sampled_translations.get(target);
            let mut values = Vec::with_capacity(times.len() * 4);
            let mut prev: Option<[f32; 4]> = None;
            for i in 0..times.len() {
                let pos = pos_samples
                    .and_then(|v| v.get(i).copied())
                    .unwrap_or(static_pos);
                let tgt = tgt_samples
                    .and_then(|v| v.get(i).copied())
                    .unwrap_or(static_tgt);
                let fwd = [tgt[0] - pos[0], tgt[1] - pos[1], tgt[2] - pos[2]];
                let q = align_hemisphere(look_rotation(fwd, up), prev);
                prev = Some(q);
                values.extend_from_slice(&q);
            }
            channels.push(Channel {
                node: node_idx,
                path: ChannelPath::Rotation,
                times: times.clone(),
                values,
                interp: GltfInterp::Linear,
            });
        } else if let Some(tr) = anim
            .tracks
            .iter()
            .find(|tr| tr.node == *name && tr.prop == AnimProp::Rot && !tr.keys.is_empty())
        {
            let curves =
                build_vec3_curves(&tr.keys, |v| [v[0] as f32, v[1] as f32, v[2] as f32])?;
            let mut values = Vec::with_capacity(times.len() * 4);
            let mut prev: Option<[f32; 4]> = None;
            for &t in &times {
                let [rx, ry, rz] = eval_vec3_curves(&curves, t);
                let trs = Trs::from_translation_rot_deg_scale(
                    Vec3::ZERO,
                    Vec3::new(rx, ry, rz),
                    Vec3::new(1.0, 1.0, 1.0),
                );
                let q_raw = trs.to_gltf_space(yup, 1.0).rotation;
                let q = align_hemisphere(normalize_quat(q_raw), prev);
                prev = Some(q);
                values.extend_from_slice(&q);
            }
            channels.push(Channel {
                node: node_idx,
                path: ChannelPath::Rotation,
                times: times.clone(),
                values,
                interp: GltfInterp::Linear,
            });
        } else if anim
            .quat_tracks
            .iter()
            .any(|qt| qt.node == *name && !qt.keys.is_empty())
        {
            let mut values = Vec::with_capacity(times.len() * 4);
            let mut prev: Option<[f32; 4]> = None;
            for &t in &times {
                let q_raw = anim
                    .eval_quat(name, t as f64)
                    .unwrap_or([0.0, 0.0, 0.0, 1.0]);
                let trs = Trs {
                    translation: [0.0, 0.0, 0.0],
                    rotation: normalize_quat_f64(q_raw),
                    scale: [1.0, 1.0, 1.0],
                };
                let q_gltf = trs.to_gltf_space(yup, 1.0).rotation;
                let q = align_hemisphere(normalize_quat(q_gltf), prev);
                prev = Some(q);
                values.extend_from_slice(&q);
            }
            channels.push(Channel {
                node: node_idx,
                path: ChannelPath::Rotation,
                times: times.clone(),
                values,
                interp: GltfInterp::Linear,
            });
        }

        // Scale channel.
        if let Some(tr) = anim
            .tracks
            .iter()
            .find(|tr| tr.node == *name && tr.prop == AnimProp::Scale && !tr.keys.is_empty())
        {
            let curves = build_vec3_curves(&tr.keys, |v| to_gltf_scale(v, yup))?;
            let ch = sample_curve_to_channel(
                node_idx,
                ChannelPath::Scale,
                &[&curves[0], &curves[1], &curves[2]],
                fps,
                0.0,
                duration,
            );
            channels.push(ch);
        }
    }

    if channels.is_empty() {
        return Ok(None);
    }

    // Align BIN buffer to 4 bytes before appending animation data.
    while bin.len() % 4 != 0 {
        bin.push(0);
    }

    if !root["bufferViews"].is_array() {
        root["bufferViews"] = json!([]);
    }
    if !root["accessors"].is_array() {
        root["accessors"] = json!([]);
    }

    let accessor_base = root["accessors"].as_array().map_or(0, Vec::len);
    let (anim_json_str, anim_bytes) = build_animation_json(anim_name, &channels, accessor_base);
    let anim_value: serde_json::Value =
        serde_json::from_str(&anim_json_str).map_err(|e| format!("glTF animation JSON: {e}"))?;

    let mut cursor = bin.len();
    bin.extend_from_slice(&anim_bytes);

    let mut new_bvs = Vec::with_capacity(channels.len() * 2);
    let mut new_accs = Vec::with_capacity(channels.len() * 2);
    let bv_base = root["bufferViews"].as_array().map_or(0, Vec::len);

    for ch in &channels {
        let count = ch.times.len();
        let times_bytes = count * 4;
        let bv_times = bv_base + new_bvs.len();
        new_bvs.push(json!({
            "buffer": 0,
            "byteOffset": cursor,
            "byteLength": times_bytes,
        }));
        cursor += times_bytes;

        let (min_t, max_t) = scalar_min_max(&ch.times);
        new_accs.push(json!({
            "bufferView": bv_times,
            "componentType": 5126,
            "count": count,
            "type": "SCALAR",
            "min": [min_t],
            "max": [max_t],
        }));

        let (comps, acc_type) = match ch.path {
            ChannelPath::Rotation => (4usize, "VEC4"),
            _ => (3usize, "VEC3"),
        };
        let vals_bytes = ch.values.len() * 4;
        let bv_vals = bv_base + new_bvs.len();
        new_bvs.push(json!({
            "buffer": 0,
            "byteOffset": cursor,
            "byteLength": vals_bytes,
        }));
        cursor += vals_bytes;

        let (min_v, max_v) = vec_min_max(&ch.values, comps);
        new_accs.push(json!({
            "bufferView": bv_vals,
            "componentType": 5126,
            "count": count,
            "type": acc_type,
            "min": min_v,
            "max": max_v,
        }));
    }

    if let Some(bvs) = root["bufferViews"].as_array_mut() {
        bvs.extend(new_bvs);
    }
    if let Some(accs) = root["accessors"].as_array_mut() {
        accs.extend(new_accs);
    }

    Ok(Some(anim_value))
}

/// Append glTF 2.0 animations to an exported scene `.glb`:
/// the base tracks/constraints/quat_tracks as `"sculta"`, plus each named `AnimClipEntry`
/// in `anim.clips` as its own animation entry.
/// Returns the input unchanged (byte-identical) when there is nothing exportable.
pub fn add_glb_animation(
    glb: &[u8],
    anim: &SceneAnim,
    yup: bool,
    meters_per_unit: f64,
) -> Result<Vec<u8>, String> {
    if anim.clips.iter().any(|c| c.rotation_overlay) {
        return Err("GLB export cannot preserve composed rotation_overlay timing; retain editable native scene/clip or explicitly bake a flat take first".into());
    }
    if anim.is_empty()
        || (!has_direct_exportable_data(anim)
            && !anim.clips.iter().any(|c| has_direct_exportable_data(&c.anim)))
    {
        return Ok(glb.to_vec());
    }

    crate::export_opts::patch_glb_json_and_bin(glb, |root, bin| {
        let nodes_snapshot: Vec<serde_json::Value> = root
            .get("nodes")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        let mut animations_out: Vec<serde_json::Value> = Vec::new();
        if let Some(base_anim) =
            emit_anim_channels(anim, "sculta", &nodes_snapshot, root, bin, yup, meters_per_unit)?
        {
            animations_out.push(base_anim);
        }
        for clip in &anim.clips {
            if let Some(clip_anim) = emit_anim_channels(
                &clip.anim,
                &clip.name,
                &nodes_snapshot,
                root,
                bin,
                yup,
                meters_per_unit,
            )? {
                animations_out.push(clip_anim);
            }
        }

        if animations_out.is_empty() {
            return Ok(());
        }

        if !root["animations"].is_array() {
            root["animations"] = json!([]);
        }

        if let Some(anims) = root["animations"].as_array_mut() {
            for anim_value in animations_out {
                let anim_name = anim_value
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("sculta");
                if let Some(existing) = anims
                    .iter_mut()
                    .find(|a| a.get("name").and_then(|v| v.as_str()) == Some(anim_name))
                    .and_then(|v| v.as_object_mut())
                {
                    let sampler_base = existing
                        .get("samplers")
                        .and_then(|v| v.as_array())
                        .map_or(0, Vec::len);
                    if let Some(new_samplers) =
                        anim_value.get("samplers").and_then(|v| v.as_array())
                    {
                        let dst = existing
                            .entry("samplers")
                            .or_insert_with(|| json!([]));
                        if let Some(arr) = dst.as_array_mut() {
                            arr.extend(new_samplers.iter().cloned());
                        }
                    }
                    if let Some(new_channels) =
                        anim_value.get("channels").and_then(|v| v.as_array())
                    {
                        let dst = existing
                            .entry("channels")
                            .or_insert_with(|| json!([]));
                        if let Some(arr) = dst.as_array_mut() {
                            for ch in new_channels {
                                let mut ch_cloned = ch.clone();
                                if let Some(s_idx) =
                                    ch_cloned.get("sampler").and_then(|v| v.as_u64())
                                {
                                    ch_cloned["sampler"] = json!(s_idx as usize + sampler_base);
                                }
                                arr.push(ch_cloned);
                            }
                        }
                    }
                } else {
                    anims.push(anim_value);
                }
            }
        }

        Ok(())
    })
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

fn vec_min_max(xs: &[f32], comps: usize) -> (Vec<f32>, Vec<f32>) {
    if xs.len() < comps || comps == 0 {
        return (vec![0.0; comps], vec![0.0; comps]);
    }
    let mut lo = xs[..comps].to_vec();
    let mut hi = xs[..comps].to_vec();
    for chunk in xs.chunks_exact(comps).skip(1) {
        for i in 0..comps {
            if chunk[i] < lo[i] {
                lo[i] = chunk[i];
            }
            if chunk[i] > hi[i] {
                hi[i] = chunk[i];
            }
        }
    }
    (lo, hi)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_key_sorts_and_replaces_same_t() {
        let mut anim = SceneAnim::default();
        assert!(anim.is_empty());
        assert_eq!(anim.duration(), 0.0);

        anim.set_key("cube", AnimProp::Pos, 2.0, [2.0, 0.0, 0.0], "linear");
        anim.set_key("cube", AnimProp::Pos, 0.0, [0.0, 0.0, 0.0], "linear");
        anim.set_key("cube", AnimProp::Pos, 1.0, [1.0, 0.0, 0.0], "quad_in");
        anim.set_key("cube", AnimProp::Pos, 1.0, [5.0, 0.0, 0.0], "cubic_out");

        assert!(!anim.is_empty());
        assert_eq!(anim.duration(), 2.0);
        assert_eq!(anim.tracks.len(), 1);
        let keys = &anim.tracks[0].keys;
        assert_eq!(keys.len(), 3);
        assert_eq!(keys.iter().map(|k| k.t).collect::<Vec<_>>(), vec![0.0, 1.0, 2.0]);
        assert_eq!(keys[1].v, [5.0, 0.0, 0.0]);
        assert_eq!(keys[1].ease, "cubic_out");
    }

    #[test]
    fn validate_ease_accepts_known_and_rejects_unknown() {
        for ok in [
            "linear",
            "constant",
            "step",
            "quad_in",
            "quad_out",
            "quad_in_out",
            "cubic_in",
            "cubic_out",
            "cubic_in_out",
            "quart_in",
            "quart_out",
            "quart_in_out",
            "back_out",
            "bounce_out",
        ] {
            assert!(validate_ease(ok).is_ok(), "expected '{ok}' to be valid");
        }
        let err = validate_ease("elastic").unwrap_err();
        assert!(!err.contains('\n'), "error must be single-line: {err}");
        assert!(err.contains("quad_in_out") && err.contains("constant"), "{err}");
    }

    #[test]
    fn quat_to_euler_xyz_deg_round_trips_rotation_matrix() {
        let cases = [
            [0.0, 0.0, 0.0],
            [30.0, 45.0, 60.0],
            [-120.0, 20.0, 135.0],
            [25.0, 90.0, 40.0],
            [-15.0, -90.0, 75.0],
        ];
        for [rx, ry, rz] in cases {
            let trs = Trs::from_translation_rot_deg_scale(
                Vec3::ZERO,
                Vec3::new(rx, ry, rz),
                Vec3::new(1.0, 1.0, 1.0),
            );
            let [ex, ey, ez] = quat_to_euler_xyz_deg(trs.rotation);
            let m0 = Vec3::euler_xyz_deg_matrix(rx, ry, rz);
            let m1 = Vec3::euler_xyz_deg_matrix(ex, ey, ez);
            for r in 0..3 {
                for c in 0..3 {
                    assert!(
                        (m0[r][c] - m1[r][c]).abs() < 1e-6,
                        "mismatch for ({rx},{ry},{rz}) -> ({ex},{ey},{ez}): m0={m0:?} m1={m1:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn anim_pose_sampling_and_constraints() {
        let mut anim = SceneAnim::default();
        let no_rest = |_: &str| None;

        // No tracks => identity pose with has_* false.
        let empty = anim.pose_at("cube", 0.5, &no_rest);
        assert_eq!(empty.pos, [0.0, 0.0, 0.0]);
        assert_eq!(empty.rot, [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(empty.scale, [1.0, 1.0, 1.0]);
        assert!(!empty.has_pos);
        assert!(!empty.has_rot);
        assert!(!empty.has_scale);

        // Linear midpoint, Constant before first key, Constant after last key.
        anim.set_key("cube", AnimProp::Pos, 1.0, [2.0, 4.0, 6.0], "linear");
        anim.set_key("cube", AnimProp::Pos, 3.0, [6.0, 8.0, 10.0], "linear");

        let before = anim.pose_at("cube", 0.0, &no_rest);
        assert!(before.has_pos);
        assert_eq!(before.pos, [2.0, 4.0, 6.0]);

        let mid = anim.pose_at("cube", 2.0, &no_rest);
        assert!(mid.has_pos);
        assert_eq!(mid.pos, [4.0, 6.0, 8.0]);

        let after = anim.pose_at("cube", 5.0, &no_rest);
        assert!(after.has_pos);
        assert_eq!(after.pos, [6.0, 8.0, 10.0]);

        // TrackTo: -Z axis points at target within 1e-9.
        anim.set_constraint(AnimConstraint::TrackTo {
            node: "camera".to_string(),
            target: "cube".to_string(),
        });
        let rest_of = |name: &str| match name {
            "camera" => Some([0.0, -10.0, 2.0]),
            "cube" => Some([1.0, 2.0, 3.0]),
            _ => None,
        };
        let cam_pose = anim.pose_at("camera", 2.0, &rest_of);
        assert!(cam_pose.has_rot);
        let r = quat_to_mat3(cam_pose.rot);
        let minus_z = [-r[0][2], -r[1][2], -r[2][2]];
        let expected_target: [f64; 3] = [1.0 + 4.0, 2.0 + 6.0, 3.0 + 8.0];
        let cam_pos: [f64; 3] = [0.0, -10.0, 2.0];
        let dx = expected_target[0] - cam_pos[0];
        let dy = expected_target[1] - cam_pos[1];
        let dz = expected_target[2] - cam_pos[2];
        let len = (dx * dx + dy * dy + dz * dz).sqrt();
        let expected_fwd = [dx / len, dy / len, dz / len];
        for i in 0..3 {
            assert!(
                (minus_z[i] - expected_fwd[i]).abs() < 1e-9,
                "axis {i}: got {}, expected {}",
                minus_z[i],
                expected_fwd[i]
            );
        }
    }

    #[test]
    fn scene_anim_import_json_loads_pos_quat_scalar_and_parents() {
        let json = r#"{
            "fps": 30,
            "parents": { "WheelFL": "Body", "Body": "CarRoot" },
            "tracks": [
                { "node": "drone", "prop": "pos", "keys": [[0, 0, 0, 0], [1, 2, 0, 0]] },
                { "node": "drone", "prop": "rot", "keys": [[0, 0, 0, 90]] }
            ],
            "quat_tracks": [
                { "node": "drone", "keys": [[0, 0, 0, 0, 1], [2, 0, 0, 0.7071067811865476, 0.7071067811865476]] }
            ],
            "scalar_tracks": [
                { "target": "HeadL", "prop": "intensity", "keys": [[0, 1], [2, 5]] }
            ]
        }"#;
        let mut anim = SceneAnim::default();
        let count = anim.import_json(json).expect("import");
        assert_eq!(count, 7);
        assert_eq!(anim.fps, 30.0);
        assert_eq!(anim.parents.get("WheelFL").map(String::as_str), Some("Body"));
        assert_eq!(anim.parents.get("Body").map(String::as_str), Some("CarRoot"));
        assert_eq!(anim.tracks.len(), 2);
        assert_eq!(anim.quat_tracks.len(), 1);
        assert_eq!(anim.scalar_tracks.len(), 1);

        let rest = |_: &str| Some([0.0, 0.0, 0.0]);
        let mid = anim.pose_at("drone", 0.5, &rest);
        assert!((mid.pos[0] - 1.0).abs() < 1e-5, "pos {:?}", mid.pos);

        // Identity -> 90 deg about +Z at u = 0.5 => 45 deg about +Z.
        let q = anim.eval_quat("drone", 1.0).expect("quat at t=1");
        let expected_s = (45.0_f64.to_radians() / 2.0).sin();
        let expected_w = (45.0_f64.to_radians() / 2.0).cos();
        assert!((q[2] - expected_s).abs() < 1e-6, "q={q:?}");
        assert!((q[3] - expected_w).abs() < 1e-6, "q={q:?}");
        // Constant extrapolation before/after keyed range.
        assert_eq!(anim.eval_quat("drone", -1.0), Some([0.0, 0.0, 0.0, 1.0]));
        let q_end = anim.eval_quat("drone", 5.0).expect("quat at end");
        assert!((q_end[2] - 0.7071067811865476).abs() < 1e-9);
        assert!((q_end[3] - 0.7071067811865476).abs() < 1e-9);

        // Shortest-arc slerp: key with negated quaternion takes the short path.
        let mut short = SceneAnim::default();
        short.set_quat_key("n", 0.0, [0.0, 0.0, 0.0, 1.0]);
        short.set_quat_key("n", 2.0, [0.0, 0.0, -0.7071067811865476, -0.7071067811865476]);
        let qm = short.eval_quat("n", 1.0).expect("short quat");
        assert!((qm[2] - expected_s).abs() < 1e-6, "shortest arc q={qm:?}");
        assert!((qm[3] - expected_w).abs() < 1e-6, "shortest arc q={qm:?}");

        assert_eq!(anim.eval_scalar("HeadL", "intensity", -1.0), Some(1.0));
        assert_eq!(anim.eval_scalar("HeadL", "intensity", 1.0), Some(3.0));
        assert_eq!(anim.eval_scalar("HeadL", "intensity", 3.0), Some(5.0));
        assert_eq!(anim.eval_scalar("HeadL", "other", 1.0), None);

        assert!(anim.import_json("not json").is_err());
        assert!(anim.import_json(r#"{"tracks":[{"node":"a","prop":"pos","keys":[[0,1]]}]}"#).is_err());
    }

    #[test]
    fn quat_track_eased_in_scene_anim() {
        let mut linear = SceneAnim::default();
        let mut eased = SceneAnim::default();
        let q0 = [0.0, 0.0, 0.0, 1.0];
        let q1 = [0.0, 0.0, std::f64::consts::FRAC_1_SQRT_2, std::f64::consts::FRAC_1_SQRT_2];

        linear.set_quat_key_eased("bone", 0.0, q0, "linear");
        linear.set_quat_key_eased("bone", 1.0, q1, "linear");

        eased.set_quat_key_eased("bone", 0.0, q0, "cubic_in");
        eased.set_quat_key_eased("bone", 1.0, q1, "linear");

        let ql = linear.eval_quat("bone", 0.5).expect("linear quat");
        let qe = eased.eval_quat("bone", 0.5).expect("eased quat");
        assert!((ql[2] - qe[2]).abs() > 1e-3, "expected cubic_in != linear: {ql:?} vs {qe:?}");
        // cubic_in(0.5) = 0.125 < 0.5, so rotation angle is smaller.
        assert!(qe[2] < ql[2], "expected cubic_in slower at midpoint: {qe:?} vs {ql:?}");
    }

    #[test]
    fn clip_loop_and_pingpong() {
        let mut clip_anim = SceneAnim::default();
        clip_anim.set_key("box", AnimProp::Pos, 0.0, [0.0, 0.0, 0.0], "linear");
        clip_anim.set_key("box", AnimProp::Pos, 1.0, [10.0, 0.0, 0.0], "linear");

        let mut looping = SceneAnim::default();
        looping.add_clip(AnimClipEntry {
            name: "walk".to_string(),
            anim: clip_anim.clone(),
            start: 0.0,
            duration: 1.0,
            loop_mode: LoopMode::Loop,
            fade_in: 0.0,
            fade_out: 0.0,
            weight: 1.0,
            rotation_overlay: false,
        });
        assert!(!looping.is_empty());
        let p_loop = looping.eval_clips_pose_at("box", 1.5).expect("loop pose");
        assert!((p_loop.pos[0] - 5.0).abs() < 1e-5, "loop pos={:?}", p_loop.pos);
        let p_loop_late = looping.eval_clips_pose_at("box", 1.25).expect("loop pose 1.25");
        assert!((p_loop_late.pos[0] - 2.5).abs() < 1e-5, "loop pos 1.25={:?}", p_loop_late.pos);

        let mut pingpong = SceneAnim::default();
        pingpong.add_clip(AnimClipEntry {
            name: "bounce".to_string(),
            anim: clip_anim,
            start: 0.0,
            duration: 1.0,
            loop_mode: LoopMode::PingPong,
            fade_in: 0.0,
            fade_out: 0.0,
            weight: 1.0,
            rotation_overlay: false,
        });
        let p_pp = pingpong.eval_clips_pose_at("box", 1.25).expect("pingpong pose");
        // wrap_time(1.25, 1.0, PingPong) = 0.75 => x = 7.5 (reversing from 10 back to 0).
        assert!((p_pp.pos[0] - 7.5).abs() < 1e-5, "pingpong pos={:?}", p_pp.pos);
    }

    #[test]
    fn rotation_overlay_uses_base_and_its_actual_weight() {
        fn q(deg:f64)->[f64;4] {let a=deg.to_radians()/2.;[0.,0.,a.sin(),a.cos()]}
        let mut base=SceneAnim::default();
        base.set_quat_key("arm",0.,q(20.));
        base.set_key("arm",AnimProp::Pos,0.,[2.,3.,4.],"linear");
        base.set_quat_key("other",0.,q(-10.));
        let mut clip=SceneAnim::default();
        // Opposite quaternion sign proves shortest arc.
        clip.set_quat_key("arm",0.,q(100.).map(|x|-x));
        clip.set_quat_key("arm",2.,q(100.));
        let entry=AnimClipEntry {
            name:"cue".into(),anim:clip,start:1.,duration:2.,
            loop_mode:LoopMode::Once,fade_in:1.,fade_out:1.,
            weight:0.5,rotation_overlay:true,
        };
        let mut scene=base.clone();
        scene.add_clip(entry.clone());
        assert_eq!(scene.duration(),3.);
        for t in [0.,1.,3.,4.] {
            assert_eq!(scene.keyed_pose_at("arm",t),base.keyed_pose_at("arm",t));
        }
        assert!(scene.eval_clips_pose_at("arm",1.5).is_none());
        for (t,expected) in [(1.5,40.),(2.,60.),(2.5,40.)] {
            let p=scene.keyed_pose_at("arm",t);
            assert_eq!(p.pos,[2.,3.,4.]);
            assert!((p.rot[2].abs()-q(expected)[2].abs()).abs()<1e-9);
            assert_eq!(scene.keyed_pose_at("other",t),base.keyed_pose_at("other",t));
        }
        let mut zero=base.clone();
        zero.add_clip(AnimClipEntry{weight:0.,..entry.clone()});
        assert_eq!(zero.keyed_pose_at("arm",2.),base.keyed_pose_at("arm",2.));
        let mut legacy=base.clone();
        legacy.add_clip(AnimClipEntry{rotation_overlay:false,..entry});
        assert!((legacy.keyed_pose_at("arm",1.5).rot[2].abs()-q(100.)[2].abs()).abs()<1e-9);
    }

    #[test]
    fn clip_crossfade_blends_poses() {
        let mut a = SceneAnim::default();
        a.set_key("hero", AnimProp::Pos, 0.0, [0.0, 0.0, 0.0], "linear");
        a.set_key("hero", AnimProp::Pos, 2.0, [0.0, 0.0, 0.0], "linear");

        let mut b = SceneAnim::default();
        b.set_key("hero", AnimProp::Pos, 0.0, [10.0, 0.0, 0.0], "linear");
        b.set_key("hero", AnimProp::Pos, 2.0, [10.0, 0.0, 0.0], "linear");

        let mut scene = SceneAnim::default();
        scene.add_clip(AnimClipEntry {
            name: "a".to_string(),
            anim: a,
            start: 0.0,
            duration: 2.0,
            loop_mode: LoopMode::Once,
            fade_in: 0.0,
            fade_out: 1.0,
            weight: 1.0,
            rotation_overlay: false,
        });
        scene.add_clip(AnimClipEntry {
            name: "b".to_string(),
            anim: b,
            start: 1.0,
            duration: 2.0,
            loop_mode: LoopMode::Once,
            fade_in: 1.0,
            fade_out: 0.0,
            weight: 1.0,
            rotation_overlay: false,
        });

        let mid = scene.eval_clips_pose_at("hero", 1.5).expect("crossfade midpoint");
        assert!((mid.pos[0] - 5.0).abs() < 1e-5, "expected midpoint x=5.0, got {:?}", mid.pos);
        let via_keyed = scene.keyed_pose_at("hero", 1.5);
        assert!((via_keyed.pos[0] - 5.0).abs() < 1e-5, "keyed_pose_at={:?}", via_keyed.pos);
    }

    #[test]
    fn glb_export_includes_quat_tracks() {
        let mesh = crate::primitives::make_box(1.0, 1.0, 1.0, 1);
        let opts = crate::export_opts::GlbOptions::new(true, crate::Unit::Meter);
        let glb = crate::export_opts::write_glb_bytes_opts_named(&mesh, &opts, "box")
            .expect("write glb");

        let mut anim = SceneAnim::default();
        anim.set_quat_key_eased("box", 0.0, [0.0, 0.0, 0.0, 1.0], "cubic_in");
        anim.set_quat_key_eased(
            "box",
            1.0,
            [
                0.0,
                0.0,
                std::f64::consts::FRAC_1_SQRT_2,
                std::f64::consts::FRAC_1_SQRT_2,
            ],
            "linear",
        );

        let out = add_glb_animation(&glb, &anim, true, 1.0).expect("add quat animation");
        let json_len = u32::from_le_bytes([out[12], out[13], out[14], out[15]]) as usize;
        let root: serde_json::Value =
            serde_json::from_slice(&out[20..20 + json_len]).expect("parse glb json");
        let bin_hdr = 20 + json_len;
        let bin_len = u32::from_le_bytes([
            out[bin_hdr],
            out[bin_hdr + 1],
            out[bin_hdr + 2],
            out[bin_hdr + 3],
        ]) as usize;
        let bin = &out[bin_hdr + 8..bin_hdr + 8 + bin_len];

        let box_idx = root["nodes"]
            .as_array()
            .expect("nodes array")
            .iter()
            .position(|n| n.get("name").and_then(|v| v.as_str()) == Some("box"))
            .expect("box node index");

        let anim0 = &root["animations"][0];
        assert_eq!(anim0["name"], "sculta");
        let ch = anim0["channels"]
            .as_array()
            .expect("channels array")
            .iter()
            .find(|c| {
                c["target"]["node"].as_u64() == Some(box_idx as u64)
                    && c["target"]["path"].as_str() == Some("rotation")
            })
            .expect("rotation channel targeting box");

        let sampler_idx = ch["sampler"].as_u64().expect("sampler index") as usize;
        let out_acc_idx = anim0["samplers"][sampler_idx]["output"]
            .as_u64()
            .expect("output accessor index") as usize;
        let acc = &root["accessors"][out_acc_idx];
        assert_eq!(acc["type"], "VEC4");
        let bv_idx = acc["bufferView"].as_u64().expect("bufferView index") as usize;
        let bv = &root["bufferViews"][bv_idx];
        let offset = bv["byteOffset"].as_u64().expect("byteOffset") as usize;
        let length = bv["byteLength"].as_u64().expect("byteLength") as usize;
        let floats: Vec<f32> = bin[offset..offset + length]
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        let has_non_identity = floats
            .chunks_exact(4)
            .any(|q| (q[0].abs() > 1e-3 || q[1].abs() > 1e-3 || q[2].abs() > 1e-3) && (q[3].abs() - 1.0).abs() > 1e-3);
        assert!(has_non_identity, "expected non-identity rotation quaternions, got {floats:?}");
    }

    #[test]
    fn glb_export_includes_named_clips() {
        let mesh = crate::primitives::make_box(1.0, 1.0, 1.0, 1);
        let opts = crate::export_opts::GlbOptions::new(true, crate::Unit::Meter);
        let glb = crate::export_opts::write_glb_bytes_opts_named(&mesh, &opts, "box")
            .expect("write glb");

        let mut idle = SceneAnim::default();
        idle.set_key("box", AnimProp::Pos, 0.0, [0.0, 0.0, 0.0], "linear");
        idle.set_key("box", AnimProp::Pos, 1.0, [0.0, 0.0, 0.2], "linear");

        let mut walk = SceneAnim::default();
        walk.set_key("box", AnimProp::Pos, 0.0, [0.0, 0.0, 0.0], "linear");
        walk.set_key("box", AnimProp::Pos, 1.0, [2.0, 0.0, 0.0], "linear");

        let mut anim = SceneAnim::default();
        anim.add_clip(AnimClipEntry {
            name: "idle".to_string(),
            anim: idle,
            start: 0.0,
            duration: 1.0,
            loop_mode: LoopMode::Loop,
            fade_in: 0.0,
            fade_out: 0.0,
            weight: 1.0,
            rotation_overlay: false,
        });
        anim.add_clip(AnimClipEntry {
            name: "walk".to_string(),
            anim: walk,
            start: 0.0,
            duration: 1.0,
            loop_mode: LoopMode::Loop,
            fade_in: 0.0,
            fade_out: 0.0,
            weight: 1.0,
            rotation_overlay: false,
        });

        let out = add_glb_animation(&glb, &anim, true, 1.0).expect("add named clips");
        let json_len = u32::from_le_bytes([out[12], out[13], out[14], out[15]]) as usize;
        let root: serde_json::Value =
            serde_json::from_slice(&out[20..20 + json_len]).expect("parse glb json");
        let anims = root["animations"].as_array().expect("animations array");

        for expected in ["idle", "walk"] {
            let entry = anims
                .iter()
                .find(|a| a.get("name").and_then(|v| v.as_str()) == Some(expected))
                .unwrap_or_else(|| panic!("missing animation clip '{expected}'"));
            let channels = entry["channels"].as_array().expect("clip channels");
            let samplers = entry["samplers"].as_array().expect("clip samplers");
            assert!(!channels.is_empty(), "clip '{expected}' has no channels");
            assert!(!samplers.is_empty(), "clip '{expected}' has no samplers");
            for ch in channels {
                let s_idx = ch["sampler"].as_u64().expect("sampler index") as usize;
                assert!(s_idx < samplers.len(), "clip '{expected}' sampler index out of bounds");
            }
        }
    }
}

pub(crate) fn mat3_mul_vec3(m: [[f64; 3]; 3], v: Vec3) -> Vec3 {
    Vec3::new(
        m[0][0] * v.x + m[0][1] * v.y + m[0][2] * v.z,
        m[1][0] * v.x + m[1][1] * v.y + m[1][2] * v.z,
        m[2][0] * v.x + m[2][1] * v.y + m[2][2] * v.z,
    )
}

pub(crate) fn apply_pose_to_point(
    p: Vec3,
    pose: &Pose,
    rot_mat: Option<[[f64; 3]; 3]>,
    pivot: Option<Vec3>,
) -> Vec3 {
    let p_rel = match pivot {
        Some(c) => Vec3::new(p.x - c.x, p.y - c.y, p.z - c.z),
        None => p,
    };
    let sp = if pose.has_scale {
        Vec3::new(
            p_rel.x * pose.scale[0],
            p_rel.y * pose.scale[1],
            p_rel.z * pose.scale[2],
        )
    } else {
        p_rel
    };
    let rp = if let Some(r) = rot_mat {
        mat3_mul_vec3(r, sp)
    } else {
        sp
    };
    let shifted = match pivot {
        Some(c) => Vec3::new(rp.x + c.x, rp.y + c.y, rp.z + c.z),
        None => rp,
    };
    if pose.has_pos {
        Vec3::new(
            shifted.x + pose.pos[0],
            shifted.y + pose.pos[1],
            shifted.z + pose.pos[2],
        )
    } else {
        shifted
    }
}

pub(crate) fn eval_node_pose(
    scene: &crate::scene::Scene,
    name: &str,
    t: f64,
    rest_pos_of: &dyn Fn(&str) -> Option<[f64; 3]>,
) -> Option<(Pose, Option<[[f64; 3]; 3]>)> {
    let mut pose = scene.anim.pose_at(name, t, rest_pos_of);
    if let Some(q) = scene.anim.eval_quat(name, t) {
        pose.rot = q;
        pose.has_rot = true;
    }
    if pose.has_pos || pose.has_rot || pose.has_scale {
        let rot_mat = pose.has_rot.then(|| quat_to_mat3(pose.rot));
        Some((pose, rot_mat))
    } else {
        None
    }
}

/// Sample the same direct rigid part transform used to render actual vertices.
pub fn sample_rigid_prop_anchor(scene:&crate::scene::Scene,name:&str,anchor:[f64;3],t:f64)
    ->Result<([f64;3],[f64;4]),String>{
    let mesh=scene.get_part(name).map_err(|e|e.to_string())?;
    let pivot=mesh.pivot.filter(|pv|!matches!(pv,crate::mesh::Pivot::Origin)).map(|pv|pv.resolve(mesh));
    // Direct keys need no rest lookup (constraints are rejected by caller).
    let rest=|_:&str|None;
    let point=Vec3::new(anchor[0],anchor[1],anchor[2]);
    if let Some((pose,mat))=eval_node_pose(scene,name,t,&rest) {
        Ok((apply_pose_to_point(point,&pose,mat,pivot).to_array(),pose.rot))
    }else{Ok((anchor,[0.,0.,0.,1.]))}
}

