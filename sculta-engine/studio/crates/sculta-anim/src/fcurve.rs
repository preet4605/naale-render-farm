//! Keyframe F-curves and animation clips with deterministic Bezier solving.

use std::collections::BTreeMap;

use crate::easing::Easing;

/// Number of bisection iterations used to invert Bezier x(s) = t.
const BEZIER_BISECTION_STEPS: usize = 24;

/// Interpolation mode for the segment starting at a key.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Interp {
    /// Hold the left key value until the next key.
    Constant,
    /// Linear interpolation between the two keys.
    Linear,
    /// Cubic Bezier interpolation with optional key handles.
    Bezier,
    /// Apply a named easing to the normalized segment parameter.
    Ease(Easing),
}

/// Behavior of an F-curve outside its key time range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extrapolate {
    /// Hold the value of the nearest end key.
    Constant,
    /// Extend along the boundary segment slope.
    Linear,
    /// Repeat the key range cyclically.
    Cycle,
}

/// A single keyframe.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Key {
    /// Key time.
    pub t: f32,
    /// Key value.
    pub v: f32,
    /// Interpolation mode for the segment from this key to the next.
    pub interp: Interp,
    /// Incoming Bezier handle offset relative to this key, if explicit.
    pub handle_in: Option<[f32; 2]>,
    /// Outgoing Bezier handle offset relative to this key, if explicit.
    pub handle_out: Option<[f32; 2]>,
}

impl Key {
    /// Creates a key at time `t` with value `v` and no explicit handles.
    pub fn new(t: f32, v: f32, interp: Interp) -> Key {
        Key {
            t,
            v,
            interp,
            handle_in: None,
            handle_out: None,
        }
    }
}

/// A sorted collection of keys with an extrapolation rule.
#[derive(Debug, Clone, PartialEq)]
pub struct FCurve {
    keys: Vec<Key>,
    /// Behavior outside the key time range.
    pub extrapolate: Extrapolate,
}

impl FCurve {
    /// Creates an empty F-curve with the given extrapolation rule.
    pub fn new(extrapolate: Extrapolate) -> FCurve {
        FCurve {
            keys: Vec::new(),
            extrapolate,
        }
    }

    /// Inserts a key, keeping keys sorted by time.
    ///
    /// Keys with a non-finite time are ignored. A key whose time is bitwise
    /// equal to an existing key's time replaces that key.
    pub fn insert_key(&mut self, key: Key) {
        if !key.t.is_finite() {
            return;
        }
        let pos = self
            .keys
            .partition_point(|k| k.t.total_cmp(&key.t) == std::cmp::Ordering::Less);
        if pos < self.keys.len() && self.keys[pos].t.to_bits() == key.t.to_bits() {
            self.keys[pos] = key;
        } else {
            self.keys.insert(pos, key);
        }
    }

    /// Returns the sorted keys.
    pub fn keys(&self) -> &[Key] {
        &self.keys
    }

    /// Returns the number of keys.
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// Returns `true` when the curve has no keys.
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// Returns the `(first, last)` key times, or `None` when empty.
    pub fn time_range(&self) -> Option<(f32, f32)> {
        let first = self.keys.first()?;
        let last = self.keys.last()?;
        Some((first.t, last.t))
    }

    /// Evaluates the curve at time `t`.
    ///
    /// Returns `0.0` for an empty curve; otherwise returns the single key
    /// value for one-key curves and the first key value for NaN input.
    pub fn eval(&self, t: f32) -> f32 {
        let (Some(first), Some(last)) = (self.keys.first(), self.keys.last()) else {
            return 0.0;
        };
        if t.is_nan() {
            return first.v;
        }
        if self.keys.len() == 1 {
            return first.v;
        }
        if !t.is_finite() {
            return if t < first.t { first.v } else { last.v };
        }
        if t < first.t {
            return self.extrapolate_before(t, first);
        }
        if t > last.t {
            return self.extrapolate_after(t, last);
        }
        self.eval_in_range(t)
    }

    /// Evaluates a time already known to lie within `[first.t, last.t]`.
    fn eval_in_range(&self, t: f32) -> f32 {
        let (Some(first), Some(last)) = (self.keys.first(), self.keys.last()) else {
            return 0.0;
        };
        if t <= first.t {
            return first.v;
        }
        if t >= last.t {
            return last.v;
        }
        let idx = self.keys.partition_point(|k| k.t <= t);
        let max_idx = self.keys.len().saturating_sub(2);
        let i = idx.saturating_sub(1).min(max_idx);
        let left = &self.keys[i];
        let right = &self.keys[i + 1];
        let dt = right.t - left.t;
        let u = if dt > 0.0 { (t - left.t) / dt } else { 0.0 };
        match left.interp {
            Interp::Constant => left.v,
            Interp::Linear => lerp(left.v, right.v, u),
            Interp::Ease(easing) => lerp(left.v, right.v, easing.apply(u)),
            Interp::Bezier => bezier_eval(left, right, t),
        }
    }

    /// Evaluates times before the first key under the curve's extrapolation.
    fn extrapolate_before(&self, t: f32, first: &Key) -> f32 {
        match self.extrapolate {
            Extrapolate::Constant => first.v,
            Extrapolate::Linear => {
                let Some(second) = self.keys.get(1) else {
                    return first.v;
                };
                let slope = boundary_slope(first, second, false);
                first.v + slope * (t - first.t)
            }
            Extrapolate::Cycle => self.eval_cycled(t),
        }
    }

    /// Evaluates times after the last key under the curve's extrapolation.
    fn extrapolate_after(&self, t: f32, last: &Key) -> f32 {
        match self.extrapolate {
            Extrapolate::Constant => last.v,
            Extrapolate::Linear => {
                let len = self.keys.len();
                if len < 2 {
                    return last.v;
                }
                let left = &self.keys[len - 2];
                let slope = boundary_slope(left, last, true);
                last.v + slope * (t - last.t)
            }
            Extrapolate::Cycle => self.eval_cycled(t),
        }
    }

    /// Cycles `t` into the key range and evaluates there.
    fn eval_cycled(&self, t: f32) -> f32 {
        let (Some(first), Some(last)) = (self.keys.first(), self.keys.last()) else {
            return 0.0;
        };
        let span = last.t - first.t;
        if !span.is_finite() || span <= 0.0 {
            return first.v;
        }
        let mapped = first.t + (t - first.t).rem_euclid(span);
        self.eval_in_range(mapped)
    }
}

/// Evaluates a cubic Bezier segment at absolute time `t`.
fn bezier_eval(left: &Key, right: &Key, t: f32) -> f32 {
    let dt = right.t - left.t;
    if !dt.is_finite() || dt <= 0.0 {
        return left.v;
    }
    let out_handle = left.handle_out.unwrap_or([dt / 3.0, 0.0]);
    let in_handle = right.handle_in.unwrap_or([-dt / 3.0, 0.0]);
    let raw_ox = if out_handle[0].is_nan() {
        0.0
    } else {
        out_handle[0]
    };
    let raw_ix = if in_handle[0].is_nan() {
        0.0
    } else {
        in_handle[0]
    };
    let ox = raw_ox.clamp(0.0, dt);
    let ix = raw_ix.clamp(-dt, 0.0);
    let oy = if out_handle[1].is_finite() {
        out_handle[1]
    } else {
        0.0
    };
    let iy = if in_handle[1].is_finite() {
        in_handle[1]
    } else {
        0.0
    };
    let dv = right.v - left.v;
    let target = t - left.t;
    let x1 = ox;
    let x2 = dt + ix;
    let y1 = oy;
    let y2 = dv + iy;
    let mut lo = 0.0_f32;
    let mut hi = 1.0_f32;
    for _ in 0..BEZIER_BISECTION_STEPS {
        let mid = (lo + hi) * 0.5;
        let x_mid = bezier_axis(mid, x1, x2, dt);
        if x_mid == target {
            return left.v + bezier_axis(mid, y1, y2, dv);
        }
        if x_mid < target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let s = (lo + hi) * 0.5;
    left.v + bezier_axis(s, y1, y2, dv)
}

/// Evaluates one Bezier axis with `p0 = 0` at parameter `s`.
fn bezier_axis(s: f32, p1: f32, p2: f32, p3: f32) -> f32 {
    let inv = 1.0 - s;
    let inv2 = inv * inv;
    let s2 = s * s;
    3.0 * inv2 * s * p1 + 3.0 * inv * s2 * p2 + s2 * s * p3
}

/// Linear interpolation between `a` and `b` at parameter `u`.
fn lerp(a: f32, b: f32, u: f32) -> f32 {
    a + (b - a) * u
}

/// Slope used for linear extrapolation at one end of the cell.
fn boundary_slope(left: &Key, right: &Key, is_after: bool) -> f32 {
    let dt = right.t - left.t;
    if !dt.is_finite() || dt <= 0.0 {
        return 0.0;
    }
    let chord = (right.v - left.v) / dt;
    match left.interp {
        Interp::Constant => 0.0,
        Interp::Linear | Interp::Ease(_) => chord,
        Interp::Bezier => {
            let handle = if is_after {
                right.handle_in
            } else {
                left.handle_out
            };
            match handle {
                Some(h) => {
                    let hx = if is_after {
                        h[0].clamp(-dt, 0.0)
                    } else {
                        h[0].clamp(0.0, dt)
                    };
                    if hx != 0.0 && hx.is_finite() && h[1].is_finite() {
                        h[1] / hx
                    } else {
                        chord
                    }
                }
                None => chord,
            }
        }
    }
}

/// A frame-rate-tagged collection of named F-curve tracks.
#[derive(Debug, Clone, PartialEq)]
pub struct AnimClip {
    /// Frames per second used to convert frame indices to times.
    pub fps: f32,
    tracks: BTreeMap<String, FCurve>,
}

impl AnimClip {
    /// Creates an empty clip at the given frame rate.
    pub fn new(fps: f32) -> AnimClip {
        AnimClip {
            fps,
            tracks: BTreeMap::new(),
        }
    }

    /// Inserts or replaces a track under `path`.
    pub fn set_track(&mut self, path: impl Into<String>, curve: FCurve) {
        self.tracks.insert(path.into(), curve);
    }

    /// Returns the track stored under `path`, if any.
    pub fn track(&self, path: &str) -> Option<&FCurve> {
        self.tracks.get(path)
    }

    /// Evaluates every track at time `t`, keyed by track path in sorted order.
    pub fn eval_all(&self, t: f32) -> BTreeMap<String, f32> {
        let mut out = BTreeMap::new();
        for (path, curve) in &self.tracks {
            out.insert(path.clone(), curve.eval(t));
        }
        out
    }

    /// Converts a frame index to seconds; non-positive fps yields `0.0`.
    pub fn frame_to_time(&self, frame: i32) -> f32 {
        if self.fps.is_nan() || self.fps <= 0.0 {
            0.0
        } else {
            frame as f32 / self.fps
        }
    }

    /// Returns the maximum last-key time across all tracks, or `0.0` if empty.
    pub fn duration(&self) -> f32 {
        let mut max: Option<f32> = None;
        for curve in self.tracks.values() {
            if let Some((_, end)) = curve.time_range() {
                max = Some(match max {
                    Some(current) if current >= end => current,
                    _ => end,
                });
            }
        }
        max.unwrap_or(0.0)
    }
}

/// Looping behavior used to wrap local clip time into `[0, duration]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopMode {
    /// Clamp time at the end of the clip.
    Once,
    /// Wrap time back to `0.0` after reaching `duration`.
    Loop,
    /// Bounce forward and backward between `0.0` and `duration`.
    PingPong,
}

/// Maps `local_t` into `[0, duration]` according to `mode`.
pub fn wrap_time(local_t: f32, duration: f32, mode: LoopMode) -> f32 {
    if !duration.is_finite() || duration <= 0.0 {
        return 0.0;
    }
    if !local_t.is_finite() || local_t <= 0.0 {
        return 0.0;
    }
    match mode {
        LoopMode::Once => local_t.min(duration),
        LoopMode::Loop => {
            let r = local_t % duration;
            if r == 0.0 && local_t > 0.0 {
                0.0
            } else {
                r
            }
        }
        LoopMode::PingPong => {
            let cycle = 2.0 * duration;
            let r = local_t % cycle;
            if r <= duration {
                r
            } else {
                cycle - r
            }
        }
    }
}

/// Evaluates clips `a` and `b` at `t_a` and `t_b` and linearly blends shared tracks by `alpha`.
///
/// Tracks present in only one clip are passed through unmodified.
pub fn blend_clips(
    a: &AnimClip,
    b: &AnimClip,
    t_a: f32,
    t_b: f32,
    alpha: f32,
) -> BTreeMap<String, f32> {
    let w = if alpha.is_finite() {
        alpha.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut out = BTreeMap::new();
    for (path, curve_a) in &a.tracks {
        let va = curve_a.eval(t_a);
        if let Some(curve_b) = b.tracks.get(path) {
            let vb = curve_b.eval(t_b);
            out.insert(path.clone(), va * (1.0 - w) + vb * w);
        } else {
            out.insert(path.clone(), va);
        }
    }
    for (path, curve_b) in &b.tracks {
        if !out.contains_key(path) {
            out.insert(path.clone(), curve_b.eval(t_b));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{blend_clips, wrap_time, AnimClip, Extrapolate, FCurve, Interp, Key, LoopMode};
    use crate::easing::Easing;

    #[test]
    fn linear_midpoint() {
        let mut curve = FCurve::new(Extrapolate::Constant);
        curve.insert_key(Key::new(0.0, 0.0, Interp::Linear));
        curve.insert_key(Key::new(2.0, 10.0, Interp::Linear));
        assert!((curve.eval(1.0) - 5.0).abs() < 1e-6);
    }

    #[test]
    fn constant_step() {
        let mut curve = FCurve::new(Extrapolate::Constant);
        curve.insert_key(Key::new(0.0, 1.0, Interp::Constant));
        curve.insert_key(Key::new(1.0, 5.0, Interp::Constant));
        curve.insert_key(Key::new(2.0, 9.0, Interp::Linear));
        assert_eq!(curve.eval(0.5), 1.0);
        assert_eq!(curve.eval(1.0), 5.0);
        assert_eq!(curve.eval(1.5), 5.0);
        assert_eq!(curve.eval(2.0), 9.0);
    }

    #[test]
    fn ease_quad_in() {
        let mut curve = FCurve::new(Extrapolate::Constant);
        curve.insert_key(Key::new(0.0, 0.0, Interp::Ease(Easing::QuadIn)));
        curve.insert_key(Key::new(2.0, 10.0, Interp::Linear));
        assert!((curve.eval(1.0) - 2.5).abs() < 1e-6);
    }

    #[test]
    fn default_bezier_passes_through_keys() {
        let mut curve = FCurve::new(Extrapolate::Constant);
        curve.insert_key(Key::new(0.0, 0.0, Interp::Bezier));
        curve.insert_key(Key::new(2.0, 10.0, Interp::Bezier));
        assert_eq!(curve.eval(0.0), 0.0);
        assert_eq!(curve.eval(2.0), 10.0);
        for step in 0..=200 {
            let t = step as f32 * 0.01;
            let value = curve.eval(t);
            assert!(
                (0.0..=10.0).contains(&value),
                "bezier overshoot at {}: {}",
                t,
                value
            );
        }
    }

    #[test]
    fn explicit_bezier_hits_hand_computed_point() {
        let mut curve = FCurve::new(Extrapolate::Constant);
        let mut left = Key::new(0.0, 0.0, Interp::Bezier);
        left.handle_out = Some([0.4, 0.2]);
        let mut right = Key::new(1.0, 1.0, Interp::Bezier);
        right.handle_in = Some([-0.2, -0.1]);
        curve.insert_key(left);
        curve.insert_key(right);
        // At s = 0.5: x = 0.575, y = 0.5375.
        let value = curve.eval(0.575);
        assert!((value - 0.5375).abs() < 1e-4, "value was {}", value);
    }

    #[test]
    fn bezier_linear_extrapolation_uses_handles() {
        let mut curve = FCurve::new(Extrapolate::Linear);
        let mut left = Key::new(0.0, 0.0, Interp::Bezier);
        left.handle_out = Some([0.4, 0.2]);
        let mut right = Key::new(1.0, 1.0, Interp::Bezier);
        right.handle_in = Some([-0.2, -0.1]);
        curve.insert_key(left);
        curve.insert_key(right);
        assert!((curve.eval(-1.0) - (-0.5)).abs() < 1e-5);
        assert!((curve.eval(2.0) - 1.5).abs() < 1e-5);
    }

    #[test]
    fn extrapolation_modes() {
        let mut constant = FCurve::new(Extrapolate::Constant);
        let mut linear = FCurve::new(Extrapolate::Linear);
        let mut cycle = FCurve::new(Extrapolate::Cycle);
        for curve in [&mut constant, &mut linear, &mut cycle] {
            curve.insert_key(Key::new(0.0, 0.0, Interp::Linear));
            curve.insert_key(Key::new(2.0, 4.0, Interp::Linear));
        }
        assert_eq!(constant.eval(-1.0), 0.0);
        assert_eq!(constant.eval(2.5), 4.0);
        assert!((linear.eval(-1.0) - (-2.0)).abs() < 1e-6);
        assert!((linear.eval(3.0) - 6.0).abs() < 1e-6);
        assert!((cycle.eval(2.5) - cycle.eval(0.5)).abs() < 1e-6);
        assert!((cycle.eval(-0.5) - cycle.eval(1.5)).abs() < 1e-6);
    }

    #[test]
    fn unsorted_insertion_and_replacement() {
        let mut curve = FCurve::new(Extrapolate::Constant);
        curve.insert_key(Key::new(2.0, 20.0, Interp::Linear));
        curve.insert_key(Key::new(0.0, 0.0, Interp::Linear));
        curve.insert_key(Key::new(1.0, 5.0, Interp::Linear));
        let times: Vec<f32> = curve.keys().iter().map(|k| k.t).collect();
        assert_eq!(times, vec![0.0, 1.0, 2.0]);
        assert_eq!(curve.len(), 3);
        assert!(!curve.is_empty());
        curve.insert_key(Key::new(1.0, 99.0, Interp::Constant));
        assert_eq!(curve.len(), 3);
        assert_eq!(curve.keys()[1].v, 99.0);
        assert_eq!(curve.time_range(), Some((0.0, 2.0)));
        curve.insert_key(Key::new(f32::NAN, 1.0, Interp::Linear));
        curve.insert_key(Key::new(f32::INFINITY, 1.0, Interp::Linear));
        assert_eq!(curve.len(), 3);
    }

    #[test]
    fn empty_and_single_key() {
        let curve = FCurve::new(Extrapolate::Linear);
        assert_eq!(curve.eval(1.0), 0.0);
        assert_eq!(curve.time_range(), None);
        assert!(curve.is_empty());
        let mut single = FCurve::new(Extrapolate::Cycle);
        single.insert_key(Key::new(1.0, 7.0, Interp::Linear));
        assert_eq!(single.eval(-5.0), 7.0);
        assert_eq!(single.eval(10.0), 7.0);
        assert_eq!(single.eval(f32::NAN), 7.0);
    }

    #[test]
    fn nan_input_does_not_panic() {
        let mut curve = FCurve::new(Extrapolate::Linear);
        curve.insert_key(Key::new(0.0, 3.0, Interp::Linear));
        curve.insert_key(Key::new(1.0, 5.0, Interp::Linear));
        assert_eq!(curve.eval(f32::NAN), 3.0);
        assert_eq!(curve.eval(f32::INFINITY), 5.0);
        assert_eq!(curve.eval(f32::NEG_INFINITY), 3.0);
    }

    #[test]
    fn anim_clip_eval_all_and_timing() {
        let mut clip = AnimClip::new(24.0);
        let mut z = FCurve::new(Extrapolate::Constant);
        z.insert_key(Key::new(0.0, 1.0, Interp::Linear));
        z.insert_key(Key::new(2.0, 3.0, Interp::Linear));
        let mut x = FCurve::new(Extrapolate::Constant);
        x.insert_key(Key::new(0.0, 4.0, Interp::Linear));
        clip.set_track("cube.location.z", z);
        clip.set_track("cube.location.x", x);
        assert!(clip.track("cube.location.z").is_some());
        assert!(clip.track("missing").is_none());
        let values = clip.eval_all(1.0);
        let mut expected = BTreeMap::new();
        expected.insert("cube.location.x".to_string(), 4.0);
        expected.insert("cube.location.z".to_string(), 2.0);
        assert_eq!(values, expected);
        let order: Vec<&String> = values.keys().collect();
        assert_eq!(order[0], "cube.location.x");
        assert_eq!(order[1], "cube.location.z");
        assert_eq!(clip.frame_to_time(48), 2.0);
        assert_eq!(clip.frame_to_time(0), 0.0);
        assert_eq!(clip.duration(), 2.0);
        let bad = AnimClip::new(0.0);
        assert_eq!(bad.frame_to_time(12), 0.0);
        assert_eq!(bad.duration(), 0.0);
    }

    #[test]
    fn bezier_default_handles_midpoint() {
        let mut curve = FCurve::new(Extrapolate::Constant);
        curve.insert_key(Key::new(0.0, 0.0, Interp::Bezier));
        curve.insert_key(Key::new(1.0, 1.0, Interp::Bezier));
        assert!((curve.eval(0.5) - 0.5).abs() < 1e-6);
        assert!(curve.eval(0.25) < 0.25);
        assert!(curve.eval(0.75) > 0.75);
    }

    #[test]
    fn linear_extrapolation_uses_clamped_handle() {
        let mut curve = FCurve::new(Extrapolate::Linear);
        let mut left = Key::new(0.0, 0.0, Interp::Bezier);
        left.handle_out = Some([5.0, 1.0]);
        let mut right = Key::new(1.0, 1.0, Interp::Bezier);
        right.handle_in = Some([-5.0, -1.0]);
        curve.insert_key(left);
        curve.insert_key(right);
        assert!((curve.eval(2.0) - 2.0).abs() < 1e-5);
    }

    #[test]
    fn wrap_time_once_loop_pingpong() {
        assert_eq!(wrap_time(2.5, 2.0, LoopMode::Once), 2.0);
        assert_eq!(wrap_time(-1.0, 2.0, LoopMode::Once), 0.0);
        assert!((wrap_time(2.5, 2.0, LoopMode::Loop) - 0.5).abs() < 1e-6);
        assert_eq!(wrap_time(4.0, 2.0, LoopMode::Loop), 0.0);
        assert!((wrap_time(2.5, 2.0, LoopMode::PingPong) - 1.5).abs() < 1e-6);
        assert!((wrap_time(4.5, 2.0, LoopMode::PingPong) - 0.5).abs() < 1e-6);
        assert_eq!(wrap_time(1.0, 0.0, LoopMode::Loop), 0.0);
        assert_eq!(wrap_time(f32::NAN, 2.0, LoopMode::PingPong), 0.0);
    }

    #[test]
    fn blend_clips_interpolates_shared_tracks() {
        let mut a = AnimClip::new(24.0);
        let mut shared_a = FCurve::new(Extrapolate::Constant);
        shared_a.insert_key(Key::new(0.0, 0.0, Interp::Linear));
        shared_a.insert_key(Key::new(1.0, 10.0, Interp::Linear));
        let mut only_a = FCurve::new(Extrapolate::Constant);
        only_a.insert_key(Key::new(0.0, 3.0, Interp::Linear));
        a.set_track("shared", shared_a);
        a.set_track("only_a", only_a);

        let mut b = AnimClip::new(24.0);
        let mut shared_b = FCurve::new(Extrapolate::Constant);
        shared_b.insert_key(Key::new(0.0, 20.0, Interp::Linear));
        shared_b.insert_key(Key::new(1.0, 30.0, Interp::Linear));
        let mut only_b = FCurve::new(Extrapolate::Constant);
        only_b.insert_key(Key::new(0.0, 7.0, Interp::Linear));
        b.set_track("shared", shared_b);
        b.set_track("only_b", only_b);

        let blended = blend_clips(&a, &b, 0.5, 0.5, 0.25);
        assert!((blended["shared"] - 10.0).abs() < 1e-6);
        assert_eq!(blended["only_a"], 3.0);
        assert_eq!(blended["only_b"], 7.0);
    }
}
