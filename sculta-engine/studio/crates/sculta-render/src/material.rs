//! Material shading helpers: tangent basis, normal mapping, ORM unpacking, clearcoat, and sheen.

use std::f32::consts::PI;

use crate::brdf::{fresnel_schlick, ggx_ndf, smith_ggx_correlated};

const CLEARCOAT_F0: [f32; 3] = [0.04, 0.04, 0.04];

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(v: [f32; 3]) -> f32 {
    dot(v, v).sqrt()
}

fn normalize_or(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let len = length(v);
    if len.is_finite() && len > 1e-6 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        fallback
    }
}

fn clamp_f(x: f32, lo: f32, hi: f32) -> f32 {
    if x.is_nan() {
        lo
    } else {
        x.clamp(lo, hi)
    }
}

fn any_orthogonal_unit(n: [f32; 3]) -> [f32; 3] {
    let axis = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    normalize_or(cross(n, axis), [1.0, 0.0, 0.0])
}

/// Computes a unit tangent vector and handedness sign (`+1.0` or `-1.0`) for a triangle from its
/// vertex positions and UV coordinates via the standard `dP/dUV` solve.
///
/// Degenerate UV or spatial triangles return `([1.0, 0.0, 0.0], 1.0)` with no NaNs.
pub fn tangent_from_uv(
    p0: [f32; 3],
    p1: [f32; 3],
    p2: [f32; 3],
    uv0: [f32; 2],
    uv1: [f32; 2],
    uv2: [f32; 2],
) -> ([f32; 3], f32) {
    let e1 = sub(p1, p0);
    let e2 = sub(p2, p0);
    let du1 = uv1[0] - uv0[0];
    let dv1 = uv1[1] - uv0[1];
    let du2 = uv2[0] - uv0[0];
    let dv2 = uv2[1] - uv0[1];

    let det = du1 * dv2 - du2 * dv1;
    if !det.is_finite() || det.abs() <= 1e-12 {
        return ([1.0, 0.0, 0.0], 1.0);
    }

    let inv_det = 1.0 / det;
    let t_raw = scale(sub(scale(e1, dv2), scale(e2, dv1)), inv_det);
    let b_raw = scale(sub(scale(e2, du1), scale(e1, du2)), inv_det);

    let t_len = length(t_raw);
    if !t_len.is_finite() || t_len <= 1e-12 {
        return ([1.0, 0.0, 0.0], 1.0);
    }
    let t = [t_raw[0] / t_len, t_raw[1] / t_len, t_raw[2] / t_len];

    let n = cross(e1, e2);
    let n_len = length(n);
    let sign = if n_len.is_finite() && n_len > 1e-12 {
        let handedness = dot(cross(n, t), b_raw);
        if handedness.is_finite() && handedness < 0.0 {
            -1.0
        } else {
            1.0
        }
    } else if det < 0.0 {
        -1.0
    } else {
        1.0
    };

    (t, sign)
}

/// Perturbs a shading normal `n` using a tangent-space normal map sample `tex_rgb` in `[0, 1]`.
///
/// The returned normal is guaranteed to be finite and unit-length.
pub fn perturb_normal(
    n: [f32; 3],
    tangent: [f32; 3],
    sign: f32,
    tex_rgb: [f32; 3],
    strength: f32,
) -> [f32; 3] {
    let n_unit = normalize_or(n, [0.0, 0.0, 1.0]);

    let t_proj = sub(tangent, scale(n_unit, dot(tangent, n_unit)));
    let t_len = length(t_proj);
    let t_unit = if t_len.is_finite() && t_len > 1e-6 {
        [t_proj[0] / t_len, t_proj[1] / t_len, t_proj[2] / t_len]
    } else {
        any_orthogonal_unit(n_unit)
    };

    let handed = if sign.is_finite() && sign < 0.0 {
        -1.0
    } else {
        1.0
    };
    let b_unit = scale(cross(n_unit, t_unit), handed);

    let s = if strength.is_finite() { strength } else { 1.0 };
    let rx = if tex_rgb[0].is_finite() {
        tex_rgb[0]
    } else {
        0.5
    };
    let ry = if tex_rgb[1].is_finite() {
        tex_rgb[1]
    } else {
        0.5
    };
    let rz = if tex_rgb[2].is_finite() {
        tex_rgb[2]
    } else {
        1.0
    };

    let tn = normalize_or(
        [(rx * 2.0 - 1.0) * s, (ry * 2.0 - 1.0) * s, rz * 2.0 - 1.0],
        [0.0, 0.0, 1.0],
    );

    let world = add(
        add(scale(t_unit, tn[0]), scale(b_unit, tn[1])),
        scale(n_unit, tn[2]),
    );
    normalize_or(world, n_unit)
}

/// Unpacked glTF occlusion / roughness / metallic channels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Orm {
    /// Ambient occlusion factor in `[0, 1]` (R channel).
    pub occlusion: f32,
    /// Perceptual roughness in `[0, 1]` (G channel multiplied by `base_roughness`).
    pub roughness: f32,
    /// Metalness in `[0, 1]` (B channel multiplied by `base_metallic`).
    pub metallic: f32,
}

/// Unpacks a glTF ORM texel (`R = occlusion`, `G = roughness`, `B = metallic`) and multiplies
/// roughness and metallic by their material factors.
pub fn orm_from_texel(rgb: [f32; 3], base_roughness: f32, base_metallic: f32) -> Orm {
    Orm {
        occlusion: clamp_f(rgb[0], 0.0, 1.0),
        roughness: clamp_f(rgb[1] * base_roughness, 0.0, 1.0),
        metallic: clamp_f(rgb[2] * base_metallic, 0.0, 1.0),
    }
}

/// Evaluates the scalar clearcoat GGX specular lobe (`clearcoat * F * D * V * n_dot_l`) with
/// dielectric `F0 = 0.04`.
///
/// Returns `0.0` when `clearcoat <= 0.0` or `n_dot_l <= 0.0`.
pub fn clearcoat_specular(
    n: [f32; 3],
    v: [f32; 3],
    l: [f32; 3],
    clearcoat: f32,
    clearcoat_roughness: f32,
) -> f32 {
    if !clearcoat.is_finite() || clearcoat <= 0.0 {
        return 0.0;
    }
    let cc = clearcoat.clamp(0.0, 1.0);
    let n = normalize_or(n, [0.0, 0.0, 1.0]);
    let v = normalize_or(v, [0.0, 0.0, 1.0]);
    let l = normalize_or(l, [0.0, 0.0, 1.0]);

    let n_dot_l = dot(n, l);
    if !n_dot_l.is_finite() || n_dot_l <= 0.0 {
        return 0.0;
    }
    let n_dot_v = clamp_f(dot(n, v), 0.0, 1.0);

    let h_raw = add(v, l);
    let h_len = length(h_raw);
    if !h_len.is_finite() || h_len <= 1e-6 {
        return 0.0;
    }
    let h = [h_raw[0] / h_len, h_raw[1] / h_len, h_raw[2] / h_len];
    let n_dot_h = clamp_f(dot(n, h), 0.0, 1.0);
    let v_dot_h = clamp_f(dot(v, h), 0.0, 1.0);

    let r = clamp_f(clearcoat_roughness, 0.045, 1.0);
    let alpha = r * r;
    let f = fresnel_schlick(CLEARCOAT_F0, v_dot_h)[0];
    let d = ggx_ndf(n_dot_h, alpha);
    let vis = smith_ggx_correlated(n_dot_v, n_dot_l, alpha);

    let spec = cc * f * d * vis * n_dot_l;
    if spec.is_finite() {
        spec.max(0.0)
    } else {
        0.0
    }
}

/// Evaluates base-layer energy attenuation due to clearcoat Fresnel reflection:
/// `1.0 - clearcoat * F_schlick(0.04, n_dot_v)`.
pub fn clearcoat_attenuation(n_dot_v: f32, clearcoat: f32) -> f32 {
    let cc = clamp_f(clearcoat, 0.0, 1.0);
    let f = fresnel_schlick(CLEARCOAT_F0, clamp_f(n_dot_v, 0.0, 1.0))[0];
    clamp_f(1.0 - cc * f, 0.0, 1.0)
}

/// Evaluates the Charlie microfacet sheen BRDF with Neubelt visibility, multiplied by `n_dot_l`.
///
/// Sheen roughness is clamped to `[0.07, 1.0]`. Returns `[0.0, 0.0, 0.0]` if `sheen_color` is
/// all zero or `n_dot_l <= 0.0`.
pub fn sheen_charlie(
    n: [f32; 3],
    v: [f32; 3],
    l: [f32; 3],
    sheen_color: [f32; 3],
    sheen_roughness: f32,
) -> [f32; 3] {
    let sc = [
        clamp_f(sheen_color[0], 0.0, f32::MAX),
        clamp_f(sheen_color[1], 0.0, f32::MAX),
        clamp_f(sheen_color[2], 0.0, f32::MAX),
    ];
    if sc[0] <= 0.0 && sc[1] <= 0.0 && sc[2] <= 0.0 {
        return [0.0, 0.0, 0.0];
    }

    let n = normalize_or(n, [0.0, 0.0, 1.0]);
    let v = normalize_or(v, [0.0, 0.0, 1.0]);
    let l = normalize_or(l, [0.0, 0.0, 1.0]);

    let n_dot_l = dot(n, l);
    if !n_dot_l.is_finite() || n_dot_l <= 0.0 {
        return [0.0, 0.0, 0.0];
    }
    let n_dot_v = clamp_f(dot(n, v), 0.0, 1.0);

    let h_raw = add(v, l);
    let h_len = length(h_raw);
    if !h_len.is_finite() || h_len <= 1e-6 {
        return [0.0, 0.0, 0.0];
    }
    let h = [h_raw[0] / h_len, h_raw[1] / h_len, h_raw[2] / h_len];
    let n_dot_h = clamp_f(dot(n, h), 0.0, 1.0);

    let r = clamp_f(sheen_roughness, 0.07, 1.0);
    let alpha = r * r;
    let inv_alpha = 1.0 / alpha;
    let sin2h = (1.0 - n_dot_h * n_dot_h).max(0.0);
    let d = (2.0 + inv_alpha) * sin2h.powf(inv_alpha * 0.5) / (2.0 * PI);

    let vis_denom = (4.0 * (n_dot_l + n_dot_v - n_dot_l * n_dot_v)).max(1e-6);
    let vis = 1.0 / vis_denom;

    let factor = d * vis * n_dot_l;
    if !factor.is_finite() {
        return [0.0, 0.0, 0.0];
    }
    [sc[0] * factor, sc[1] * factor, sc[2] * factor]
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use super::{
        clearcoat_attenuation, clearcoat_specular, dot, length, orm_from_texel, perturb_normal,
        sheen_charlie, tangent_from_uv, Orm,
    };

    fn lcg_next(state: &mut u64) -> f32 {
        *state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let bits = (*state >> 40) as u32;
        bits as f32 / (1u32 << 24) as f32
    }

    #[test]
    fn flat_normal_map_is_identity() {
        let n = [0.0, 0.6, 0.8];
        let t = [1.0, 0.0, 0.0];
        let out = perturb_normal(n, t, 1.0, [0.5, 0.5, 1.0], 1.0);
        for i in 0..3 {
            assert!(
                (out[i] - n[i]).abs() < 1e-5,
                "component {i}: got {}, expected {}",
                out[i],
                n[i]
            );
        }
    }

    #[test]
    fn tilted_normal_map_tilts_toward_tangent() {
        let n = [0.0, 0.0, 1.0];
        let t = [1.0, 0.0, 0.0];
        let out = perturb_normal(n, t, 1.0, [0.85, 0.5, 0.85], 1.0);
        assert!(dot(out, t) > 0.3, "expected tilt toward tangent: {out:?}");
        assert!(out[1].abs() < 1e-5, "expected zero bitangent tilt: {out:?}");
        assert!((length(out) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn perturb_is_unit_for_random_inputs() {
        let mut seed = 0x5EED_CAFE_1234_5678_u64;
        for _ in 0..200 {
            let n = [
                lcg_next(&mut seed) * 2.0 - 1.0,
                lcg_next(&mut seed) * 2.0 - 1.0,
                lcg_next(&mut seed) * 2.0 - 1.0,
            ];
            let t = [
                lcg_next(&mut seed) * 2.0 - 1.0,
                lcg_next(&mut seed) * 2.0 - 1.0,
                lcg_next(&mut seed) * 2.0 - 1.0,
            ];
            let sign = if lcg_next(&mut seed) < 0.5 { -1.0 } else { 1.0 };
            let rgb = [
                lcg_next(&mut seed),
                lcg_next(&mut seed),
                lcg_next(&mut seed),
            ];
            let strength = lcg_next(&mut seed) * 3.0;
            let out = perturb_normal(n, t, sign, rgb, strength);
            for c in out {
                assert!(c.is_finite(), "non-finite perturbed normal: {out:?}");
            }
            let len = length(out);
            assert!((len - 1.0).abs() < 1e-4, "non-unit normal len={len}: {out:?}");
        }
    }

    #[test]
    fn tangent_axis_aligned_quad() {
        let (t, sign) = tangent_from_uv(
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0],
            [1.0, 0.0],
            [0.0, 1.0],
        );
        assert!((t[0] - 1.0).abs() < 1e-5);
        assert!(t[1].abs() < 1e-5);
        assert!(t[2].abs() < 1e-5);
        assert!((sign - 1.0).abs() < 1e-5);
    }

    #[test]
    fn degenerate_uv_no_nan() {
        let (t, sign) = tangent_from_uv(
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.5, 0.5],
            [0.5, 0.5],
            [0.5, 0.5],
        );
        assert_eq!(t, [1.0, 0.0, 0.0]);
        assert_eq!(sign, 1.0);
        for c in t {
            assert!(c.is_finite());
        }
        assert!(sign.is_finite());
    }

    #[test]
    fn orm_channels_unpack() {
        let orm = orm_from_texel([0.8, 0.5, 0.6], 0.5, 0.5);
        assert_eq!(
            orm,
            Orm {
                occlusion: 0.8,
                roughness: 0.25,
                metallic: 0.3,
            }
        );
    }

    #[test]
    fn clearcoat_zero_is_zero() {
        let n = [0.0, 0.0, 1.0];
        let v = [0.0, 0.0, 1.0];
        let l = [0.0, 0.0, 1.0];
        assert_eq!(clearcoat_specular(n, v, l, 0.0, 0.1), 0.0);
        assert_eq!(clearcoat_specular(n, v, l, -0.5, 0.1), 0.0);
        assert_eq!(clearcoat_specular(n, v, [0.0, 0.0, -1.0], 1.0, 0.1), 0.0);
        assert!((clearcoat_attenuation(1.0, 0.0) - 1.0).abs() < 1e-6);
        assert!((clearcoat_attenuation(1.0, 1.0) - 0.96).abs() < 1e-5);
    }

    #[test]
    fn clearcoat_peaks_near_reflection() {
        let n = [0.0, 0.0, 1.0];
        let theta_v = 0.5_f32;
        let v = [theta_v.sin(), 0.0, theta_v.cos()];
        let l_refl = [-theta_v.sin(), 0.0, theta_v.cos()];
        let peak = clearcoat_specular(n, v, l_refl, 1.0, 0.15);
        assert!(peak > 0.0);

        for i in 0..16 {
            let angle = -1.3 + (i as f32 / 15.0) * 2.6;
            let l = [angle.sin(), 0.0, angle.cos()];
            let val = clearcoat_specular(n, v, l, 1.0, 0.15);
            assert!(
                val <= peak + 1e-4,
                "angle={angle}: val={val} exceeded reflection peak={peak}"
            );
        }
    }

    #[test]
    fn sheen_zero_when_black() {
        let n = [0.0, 0.0, 1.0];
        let v = [0.5, 0.0, 0.866_025_4];
        let l = [-0.5, 0.0, 0.866_025_4];
        assert_eq!(sheen_charlie(n, v, l, [0.0, 0.0, 0.0], 0.5), [0.0, 0.0, 0.0]);
    }

    #[test]
    fn sheen_finite_everywhere() {
        let n = [0.0, 0.0, 1.0];
        let sheen_color = [0.9, 0.4, 0.2];
        for r_i in 0..=4 {
            let rough = r_i as f32 * 0.25;
            for iv in 0..=8 {
                let tv = (iv as f32 / 8.0) * (PI * 0.5);
                let v = [tv.sin(), 0.0, tv.cos()];
                for il in 0..=8 {
                    let tl = (il as f32 / 8.0) * PI;
                    let l = [tl.sin(), 0.0, tl.cos()];
                    let out = sheen_charlie(n, v, l, sheen_color, rough);
                    for c in out {
                        assert!(
                            c.is_finite() && c >= 0.0,
                            "invalid sheen at rough={rough}, tv={tv}, tl={tl}: {out:?}"
                        );
                    }
                }
            }
        }
    }
}
