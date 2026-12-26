//! Tangent-space normal map perturbation for the CPU path tracer.

#[inline]
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn normalize_or(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let len_sq = dot(v, v);
    if len_sq.is_finite() && len_sq > 1e-20 {
        let inv = len_sq.sqrt().recip();
        [v[0] * inv, v[1] * inv, v[2] * inv]
    } else {
        fallback
    }
}

/// Perturbs a shading normal `n` using a tangent-space orthonormal frame `(t, b, n)`
/// and a linear `[0, 1]` tangent-space normal map texel `rgb01` (OpenGL convention,
/// matching [`crate::material::perturb_normal`]).
///
/// The returned normal is guaranteed to be finite and unit-length.
pub fn perturb_normal_tangent_space(
    n: [f32; 3],
    t: [f32; 3],
    b: [f32; 3],
    rgb01: [f32; 3],
    scale: f32,
) -> [f32; 3] {
    let n_unit = normalize_or(n, [0.0, 0.0, 1.0]);
    let s = if scale.is_finite() { scale } else { 1.0 };

    let rx = if rgb01[0].is_finite() { rgb01[0] } else { 0.5 };
    let ry = if rgb01[1].is_finite() { rgb01[1] } else { 0.5 };
    let rz = if rgb01[2].is_finite() { rgb01[2] } else { 1.0 };

    let tn = normalize_or(
        [(rx * 2.0 - 1.0) * s, (ry * 2.0 - 1.0) * s, rz * 2.0 - 1.0],
        [0.0, 0.0, 1.0],
    );

    let world = [
        t[0] * tn[0] + b[0] * tn[1] + n_unit[0] * tn[2],
        t[1] * tn[0] + b[1] * tn[1] + n_unit[1] * tn[2],
        t[2] * tn[0] + b[2] * tn[1] + n_unit[2] * tn[2],
    ];
    normalize_or(world, n_unit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_normal_map_is_identity() {
        let n = [0.0, 0.0, 1.0];
        let t = [1.0, 0.0, 0.0];
        let b = [0.0, 1.0, 0.0];
        let out = perturb_normal_tangent_space(n, t, b, [0.5, 0.5, 1.0], 1.0);
        for c in 0..3 {
            assert!((out[c] - n[c]).abs() < 1e-5, "c={c}: out={out:?}");
        }
    }

    #[test]
    fn pt_normal_map_perturbs_shading_normal() {
        let n = [0.0, 0.0, 1.0];
        let t = [1.0, 0.0, 0.0];
        let b = [0.0, 1.0, 0.0];
        // Tilted strongly along +T
        let out = perturb_normal_tangent_space(n, t, b, [1.0, 0.5, 0.5], 1.0);
        let len = dot(out, out).sqrt();
        assert!((len - 1.0).abs() < 1e-5, "len={len}");
        assert!(out[0] > 0.5, "expected positive X tilt, got {out:?}");
        assert!(out[2] < 0.99, "expected tilt away from +Z, got {out:?}");
    }
}
