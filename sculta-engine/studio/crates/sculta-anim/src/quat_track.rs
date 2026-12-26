//! Quaternion slerp keyframe tracks (`[x, y, z, w]`).

use crate::easing::Easing;

/// A single quaternion keyframe at time `t`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QuatKey {
    /// Keyframe time.
    pub t: f64,
    /// Unit quaternion `[x, y, z, w]`.
    pub q: [f64; 4],
    /// Outgoing easing curve applied to the interpolation parameter toward the next key.
    pub ease: Easing,
}

/// Sorted quaternion keyframe track evaluated with shortest-arc slerp.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct QuatTrack {
    /// Keyframes sorted by ascending `t`.
    pub keys: Vec<QuatKey>,
}

impl QuatTrack {
    /// Inserts a normalized quaternion key at `t`, replacing any existing key at the exact `t`.
    pub fn insert(&mut self, t: f64, q: [f64; 4]) {
        self.insert_eased(t, q, Easing::Linear);
    }

    /// Inserts a normalized quaternion key with easing `ease` at `t`, replacing any existing key at the exact `t`.
    pub fn insert_eased(&mut self, t: f64, q: [f64; 4], ease: Easing) {
        if !t.is_finite() {
            return;
        }
        let norm_q = quat_normalize(q);
        match self.keys.binary_search_by(|k| k.t.total_cmp(&t)) {
            Ok(idx) => {
                self.keys[idx].q = norm_q;
                self.keys[idx].ease = ease;
            }
            Err(idx) => self.keys.insert(idx, QuatKey { t, q: norm_q, ease }),
        }
    }

    /// Evaluates the track at `t` using shortest-arc slerp, clamping outside the keyframe range.
    pub fn eval(&self, t: f64) -> [f64; 4] {
        if self.keys.is_empty() {
            return [0.0, 0.0, 0.0, 1.0];
        }
        if !t.is_finite() || t <= self.keys[0].t {
            return self.keys[0].q;
        }
        let last = self.keys.len() - 1;
        if t >= self.keys[last].t {
            return self.keys[last].q;
        }

        let hi = self.keys.partition_point(|k| k.t <= t);
        let lo = hi - 1;
        let a = &self.keys[lo];
        let b = &self.keys[hi];
        let span = b.t - a.t;
        let raw_alpha = if span <= 0.0 {
            0.0
        } else {
            ((t - a.t) / span).clamp(0.0, 1.0)
        };
        let alpha = a.ease.apply(raw_alpha as f32) as f64;
        quat_slerp(a.q, b.q, alpha)
    }
}

/// Normalizes an `xyzw` quaternion, falling back to identity for zero or non-finite inputs.
pub fn quat_normalize(q: [f64; 4]) -> [f64; 4] {
    if !q.iter().all(|v| v.is_finite()) {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let len_sq = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3];
    if len_sq <= 1e-24 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let inv = 1.0 / len_sq.sqrt();
    [q[0] * inv, q[1] * inv, q[2] * inv, q[3] * inv]
}

/// Multiplies two `xyzw` quaternions (`a * b`).
pub fn quat_mul(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    let (ax, ay, az, aw) = (a[0], a[1], a[2], a[3]);
    let (bx, by, bz, bw) = (b[0], b[1], b[2], b[3]);
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

/// Converts XYZ Euler angles in degrees to a unit quaternion matching `Rz * Ry * Rx`.
pub fn euler_xyz_deg_to_quat(deg: [f64; 3]) -> [f64; 4] {
    let hx = deg[0].to_radians() * 0.5;
    let hy = deg[1].to_radians() * 0.5;
    let hz = deg[2].to_radians() * 0.5;
    let rx = [hx.sin(), 0.0, 0.0, hx.cos()];
    let ry = [0.0, hy.sin(), 0.0, hy.cos()];
    let rz = [0.0, 0.0, hz.sin(), hz.cos()];
    quat_normalize(quat_mul(rz, quat_mul(ry, rx)))
}

fn quat_slerp(a: [f64; 4], b: [f64; 4], t: f64) -> [f64; 4] {
    let a = quat_normalize(a);
    let mut b = quat_normalize(b);
    let t = t.clamp(0.0, 1.0);
    let mut dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    if dot < 0.0 {
        b = [-b[0], -b[1], -b[2], -b[3]];
        dot = -dot;
    }
    let dot = dot.min(1.0);
    if dot > 0.9995 {
        return quat_normalize([
            a[0] + t * (b[0] - a[0]),
            a[1] + t * (b[1] - a[1]),
            a[2] + t * (b[2] - a[2]),
            a[3] + t * (b[3] - a[3]),
        ]);
    }
    let theta = dot.acos();
    let sin_theta = theta.sin();
    let w0 = ((1.0 - t) * theta).sin() / sin_theta;
    let w1 = (t * theta).sin() / sin_theta;
    quat_normalize([
        w0 * a[0] + w1 * b[0],
        w0 * a[1] + w1 * b[1],
        w0 * a[2] + w1 * b[2],
        w0 * a[3] + w1 * b[3],
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_1_SQRT_2;

    #[test]
    fn quat_track_slerp_midpoint_and_antipodal_shortest_arc() {
        let mut track = QuatTrack::default();
        let q0 = [0.0, 0.0, 0.0, 1.0];
        // 90 deg around Z, negated (antipodal representation of the same rotation).
        let q1_neg = [0.0, 0.0, -FRAC_1_SQRT_2, -FRAC_1_SQRT_2];
        track.insert(0.0, q0);
        track.insert(2.0, q1_neg);

        let mid = track.eval(1.0);
        let expected = euler_xyz_deg_to_quat([0.0, 0.0, 45.0]);
        // Must take shortest arc (positive dot with expected, ~45 deg, not 135 deg).
        let dot = mid[0] * expected[0]
            + mid[1] * expected[1]
            + mid[2] * expected[2]
            + mid[3] * expected[3];
        assert!((dot - 1.0).abs() < 1e-12, "dot was {dot}");
    }

    #[test]
    fn euler_to_quat_90_deg_z() {
        let q = euler_xyz_deg_to_quat([0.0, 0.0, 90.0]);
        assert!(q[0].abs() < 1e-12);
        assert!(q[1].abs() < 1e-12);
        assert!((q[2] - FRAC_1_SQRT_2).abs() < 1e-12);
        assert!((q[3] - FRAC_1_SQRT_2).abs() < 1e-12);
    }

    #[test]
    fn quat_track_eased_slerp_differs_from_linear() {
        let q0 = [0.0, 0.0, 0.0, 1.0];
        let q1 = euler_xyz_deg_to_quat([0.0, 0.0, 90.0]);

        let mut linear = QuatTrack::default();
        linear.insert(0.0, q0);
        linear.insert(1.0, q1);

        let mut eased = QuatTrack::default();
        eased.insert_eased(0.0, q0, Easing::CubicIn);
        eased.insert(1.0, q1);

        let q_lin = linear.eval(0.5);
        let q_ease = eased.eval(0.5);
        let expected = euler_xyz_deg_to_quat([0.0, 0.0, 90.0 * 0.125]);

        assert!(
            q_ease[3] > q_lin[3] + 0.05,
            "expected CubicIn midpoint w ({}) noticeably closer to 1.0 than linear ({})",
            q_ease[3],
            q_lin[3]
        );
        let dot = q_ease[0] * expected[0]
            + q_ease[1] * expected[1]
            + q_ease[2] * expected[2]
            + q_ease[3] * expected[3];
        assert!((dot - 1.0).abs() < 1e-6, "dot with expected was {dot}");
    }
}
