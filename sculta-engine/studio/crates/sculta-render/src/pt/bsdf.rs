//! Importance-sampled BSDFs and low-discrepancy RNG (Step 106).

use std::f32::consts::PI;

// ============================================================================
// 1. Deterministic fast RNG (PCG32) + R2 Low-Discrepancy Sequence
// ============================================================================

/// Deterministic PCG32 pseudo-random number generator.
#[derive(Debug, Clone, Copy)]
pub struct Rng {
    state: u64,
    qmc_on: bool,
    qmc_index: u32,
    qmc_seed: u32,
    qmc_pair: u32,
}

impl Rng {
    const MULT: u64 = 6364136223846793005;
    const INC: u64 = 1442695040888963407;

    /// Seeds the PCG32 generator deterministically from pixel, sample, and frame indices.
    pub fn seed(pixel_idx: u32, sample_idx: u32, frame_seed: u32) -> Self {
        let mut s = ((pixel_idx as u64) << 32) | (sample_idx as u64);
        s ^= (frame_seed as u64).wrapping_mul(0x9E3779B97F4A7C15);
        // SplitMix64 avalanche to decorrelate adjacent seeds
        s = s.wrapping_add(0x9E3779B97F4A7C15);
        s = (s ^ (s >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        s = (s ^ (s >> 27)).wrapping_mul(0x94D049BB133111EB);
        s ^= s >> 31;

        let mut rng = Self {
            state: s.wrapping_add(Self::INC),
            qmc_on: false,
            qmc_index: 0,
            qmc_seed: 0,
            qmc_pair: 0,
        };
        let _ = rng.next_u32();
        rng
    }

    /// Seeds the generator with Owen-scrambled Sobol 2D QMC mode enabled.
    pub fn seed_qmc(pixel_idx: u32, sample_idx: u32, frame_seed: u32) -> Self {
        let mut rng = Self::seed(pixel_idx, sample_idx, frame_seed);
        rng.qmc_on = true;
        rng.qmc_index = sample_idx;
        rng.qmc_seed = crate::pt::qmc::hash_u32(pixel_idx.wrapping_mul(0x9E3779B1) ^ frame_seed);
        rng.qmc_pair = 0;
        rng
    }

    /// Returns the next uniformly distributed `u32`.
    pub fn next_u32(&mut self) -> u32 {
        let old = self.state;
        self.state = old.wrapping_mul(Self::MULT).wrapping_add(Self::INC);
        let xorshifted = (((old >> 18) ^ old) >> 27) as u32;
        let rot = (old >> 59) as u32;
        xorshifted.rotate_right(rot)
    }

    /// Returns a uniform `f32` in `[0.0, 1.0)`.
    pub fn next_f32(&mut self) -> f32 {
        ((self.next_u32() >> 8) as f32) * (1.0 / 16_777_216.0)
    }

    /// Returns a 2D uniform sample in `[0.0, 1.0)^2`.
    pub fn next_2d(&mut self) -> [f32; 2] {
        if self.qmc_on && self.qmc_pair < 8 {
            let pair = self.qmc_pair;
            self.qmc_pair += 1;
            let s = crate::pt::qmc::hash_u32(
                self.qmc_seed.wrapping_add(pair.wrapping_mul(0x9E3779B9)),
            );
            crate::pt::qmc::sobol_owen_2d(self.qmc_index, s)
        } else {
            [self.next_f32(), self.next_f32()]
        }
    }
}

/// Martin Roberts' R2 plastic-constant 2D low-discrepancy sequence with Cranley-Patterson shift.
pub fn r2_sequence(index: u32, shift: [f32; 2]) -> [f32; 2] {
    // Plastic constant phi_2 = 1.32471795724474602596...
    // alpha_1 = 1 / phi_2, alpha_2 = 1 / phi_2^2
    const ALPHA1: f64 = 0.75487766624669276005;
    const ALPHA2: f64 = 0.56984029099805326591;

    let idx = index as f64;
    let s0 = if shift[0].is_finite() { shift[0] as f64 } else { 0.0 };
    let s1 = if shift[1].is_finite() { shift[1] as f64 } else { 0.0 };

    let x = (0.5 + idx * ALPHA1 + s0).rem_euclid(1.0) as f32;
    let y = (0.5 + idx * ALPHA2 + s1).rem_euclid(1.0) as f32;

    [
        if x >= 1.0 { 0.0 } else { x },
        if y >= 1.0 { 0.0 } else { y },
    ]
}

// ============================================================================
// 2. Orthonormal Basis (Duff et al. 2017)
// ============================================================================

/// Right-handed orthonormal basis constructed around surface normal `n`.
#[derive(Debug, Clone, Copy)]
pub struct Onb {
    pub t: [f32; 3],
    pub b: [f32; 3],
    pub n: [f32; 3],
}

impl Onb {
    /// Constructs a branchless orthonormal basis from normal `n` (Duff et al. 2017).
    pub fn from_normal(n: [f32; 3]) -> Self {
        let n = normalize(n);
        let sign = 1.0_f32.copysign(n[2]);
        let a = -1.0 / (sign + n[2]);
        let b_xy = n[0] * n[1] * a;
        let t = [1.0 + sign * n[0] * n[0] * a, sign * b_xy, -sign * n[0]];
        let b = [b_xy, sign + n[1] * n[1] * a, -n[1]];
        Self { t, b, n }
    }

    /// Transforms a vector from local tangent space (`n = +Z`) to world space.
    pub fn to_world(&self, v: [f32; 3]) -> [f32; 3] {
        [
            self.t[0] * v[0] + self.b[0] * v[1] + self.n[0] * v[2],
            self.t[1] * v[0] + self.b[1] * v[1] + self.n[1] * v[2],
            self.t[2] * v[0] + self.b[2] * v[1] + self.n[2] * v[2],
        ]
    }

    /// Transforms a vector from world space to local tangent space (`n = +Z`).
    pub fn to_local(&self, v: [f32; 3]) -> [f32; 3] {
        [dot(v, self.t), dot(v, self.b), dot(v, self.n)]
    }
}

// ============================================================================
// 3. Material & BSDF Types
// ============================================================================

/// Path-tracer PBR material parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PtMat {
    pub base_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    pub clearcoat: f32,
    pub clearcoat_roughness: f32,
    pub transmission: f32,
    pub ior: f32,
    pub translucency: f32,
    pub sss_weight: f32,
    pub sss_color: [f32; 3],
    pub sheen: f32,
    pub sheen_roughness: f32,
    pub anisotropy: f32,
    pub absorption: [f32; 3],
}

impl Default for PtMat {
    fn default() -> Self {
        Self {
            base_color: [0.5; 3],
            metallic: 0.0,
            roughness: 0.5,
            emissive: [0.0; 3],
            clearcoat: 0.0,
            clearcoat_roughness: 0.0,
            transmission: 0.0,
            ior: 1.5,
            translucency: 0.0,
            sss_weight: 0.0,
            sss_color: [1.0, 0.38, 0.22],
            sheen: 0.0,
            sheen_roughness: 0.5,
            anisotropy: 0.0,
            absorption: [0.0; 3],
        }
    }
}

/// Result of importance-sampling a BSDF.
#[derive(Debug, Clone, Copy)]
pub struct BsdfSample {
    pub wi: [f32; 3],
    pub f: [f32; 3],
    pub pdf: f32,
    pub is_delta: bool,
}

// ============================================================================
// 4. Math & Microfacet Helpers
// ============================================================================

#[inline]
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
fn scale(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

#[inline]
fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

#[inline]
fn clamp01(x: f32) -> f32 {
    if x.is_nan() {
        0.0
    } else {
        x.clamp(0.0, 1.0)
    }
}

#[inline]
fn clamp_color(c: [f32; 3]) -> [f32; 3] {
    [clamp01(c[0]), clamp01(c[1]), clamp01(c[2])]
}

#[inline]
fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len2 = dot(v, v);
    if len2.is_finite() && len2 > 1e-20 {
        let inv = len2.sqrt().recip();
        [v[0] * inv, v[1] * inv, v[2] * inv]
    } else {
        [0.0, 0.0, 1.0]
    }
}

#[inline]
fn luminance(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

#[inline]
fn f0_from_ior(ior: f32) -> f32 {
    let safe_ior = if ior.is_finite() && ior > 1.0 { ior } else { 1.5 };
    let r = (1.0 - safe_ior) / (1.0 + safe_ior);
    r * r
}

#[inline]
fn fresnel_schlick_scalar(f0: f32, cos_theta: f32) -> f32 {
    let m = (1.0 - clamp01(cos_theta)).powi(5);
    f0 + (1.0 - f0) * m
}

#[inline]
fn fresnel_schlick3(f0: [f32; 3], cos_theta: f32) -> [f32; 3] {
    let m = (1.0 - clamp01(cos_theta)).powi(5);
    [
        f0[0] + (1.0 - f0[0]) * m,
        f0[1] + (1.0 - f0[1]) * m,
        f0[2] + (1.0 - f0[2]) * m,
    ]
}

#[inline]
fn ggx_d(n_dot_h: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let d = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    let denom = PI * d * d;
    if denom > 1e-20 { a2 / denom } else { 0.0 }
}

#[inline]
fn ggx_lambda(cos_theta: f32, alpha: f32) -> f32 {
    let c = cos_theta.abs().max(1e-5);
    let a2 = alpha * alpha;
    0.5 * ((a2 + (1.0 - a2) * c * c).sqrt() / c - 1.0)
}

#[inline]
fn ggx_g1(cos_theta: f32, alpha: f32) -> f32 {
    1.0 / (1.0 + ggx_lambda(cos_theta, alpha))
}

#[inline]
fn ggx_g2(n_dot_wo: f32, n_dot_wi: f32, alpha: f32) -> f32 {
    1.0 / (1.0 + ggx_lambda(n_dot_wo, alpha) + ggx_lambda(n_dot_wi, alpha))
}

/// Heitz 2018 exact GGX VNDF sampling in local space (`n = +Z`, `wo_local[2] > 0`).
fn sample_ggx_vndf(wo_local: [f32; 3], alpha: f32, u: [f32; 2]) -> [f32; 3] {
    let vh = normalize([alpha * wo_local[0], alpha * wo_local[1], wo_local[2]]);
    let lensq = vh[0] * vh[0] + vh[1] * vh[1];
    let t1 = if lensq > 1e-12 {
        let inv = lensq.sqrt().recip();
        [-vh[1] * inv, vh[0] * inv, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let t2 = cross(vh, t1);

    let r = clamp01(u[0]).sqrt();
    let phi = 2.0 * PI * clamp01(u[1]);
    let t_1 = r * phi.cos();
    let mut t_2 = r * phi.sin();
    let s = 0.5 * (1.0 + vh[2]);
    t_2 = (1.0 - s) * (1.0 - t_1 * t_1).max(0.0).sqrt() + s * t_2;

    let nz = (1.0 - t_1 * t_1 - t_2 * t_2).max(0.0).sqrt();
    let nh = add(scale(t1, t_1), add(scale(t2, t_2), scale(vh, nz)));

    normalize([alpha * nh[0], alpha * nh[1], nh[2].max(0.0)])
}

#[inline]
fn aniso_alphas(alpha: f32, anisotropy: f32) -> (f32, f32) {
    let a = anisotropy.clamp(-0.99, 0.99);
    let aspect = (1.0 - 0.9 * a.abs()).max(1e-4).sqrt();
    if a >= 0.0 {
        ((alpha / aspect).max(1e-4), (alpha * aspect).max(1e-4))
    } else {
        ((alpha * aspect).max(1e-4), (alpha / aspect).max(1e-4))
    }
}

#[inline]
fn ggx_d_aniso(h_local: [f32; 3], ax: f32, ay: f32) -> f32 {
    let hx = h_local[0] / ax;
    let hy = h_local[1] / ay;
    let hz = h_local[2];
    let d = hx * hx + hy * hy + hz * hz;
    let denom = PI * ax * ay * d * d;
    if denom > 1e-20 { 1.0 / denom } else { 0.0 }
}

#[inline]
fn ggx_lambda_aniso(v_local: [f32; 3], ax: f32, ay: f32) -> f32 {
    let vz = v_local[2].abs().max(1e-5);
    let tx = v_local[0] * ax;
    let ty = v_local[1] * ay;
    0.5 * ((1.0 + (tx * tx + ty * ty) / (vz * vz)).sqrt() - 1.0)
}

#[inline]
fn ggx_g1_aniso(v_local: [f32; 3], ax: f32, ay: f32) -> f32 {
    1.0 / (1.0 + ggx_lambda_aniso(v_local, ax, ay))
}

#[inline]
fn ggx_g2_aniso(wo_local: [f32; 3], wi_local: [f32; 3], ax: f32, ay: f32) -> f32 {
    1.0 / (1.0 + ggx_lambda_aniso(wo_local, ax, ay) + ggx_lambda_aniso(wi_local, ax, ay))
}

/// Heitz 2018 anisotropic GGX VNDF sampling in local space (`n = +Z`, `wo_local[2] > 0`).
fn sample_ggx_vndf_aniso(wo_local: [f32; 3], ax: f32, ay: f32, u: [f32; 2]) -> [f32; 3] {
    let vh = normalize([ax * wo_local[0], ay * wo_local[1], wo_local[2]]);
    let lensq = vh[0] * vh[0] + vh[1] * vh[1];
    let t1 = if lensq > 1e-12 {
        let inv = lensq.sqrt().recip();
        [-vh[1] * inv, vh[0] * inv, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let t2 = cross(vh, t1);

    let r = clamp01(u[0]).sqrt();
    let phi = 2.0 * PI * clamp01(u[1]);
    let t_1 = r * phi.cos();
    let mut t_2 = r * phi.sin();
    let s = 0.5 * (1.0 + vh[2]);
    t_2 = (1.0 - s) * (1.0 - t_1 * t_1).max(0.0).sqrt() + s * t_2;

    let nz = (1.0 - t_1 * t_1 - t_2 * t_2).max(0.0).sqrt();
    let nh = add(scale(t1, t_1), add(scale(t2, t_2), scale(vh, nz)));

    normalize([ax * nh[0], ay * nh[1], nh[2].max(0.0)])
}

/// Cosine-weighted hemisphere sampling in local space (`n = +Z`).
fn sample_cosine_hemisphere(u: [f32; 2]) -> [f32; 3] {
    let r = clamp01(u[0]).sqrt();
    let phi = 2.0 * PI * clamp01(u[1]);
    let x = r * phi.cos();
    let y = r * phi.sin();
    let z = (1.0 - x * x - y * y).max(0.0).sqrt();
    [x, y, z]
}

#[inline]
fn reflect(v: [f32; 3], n: [f32; 3]) -> [f32; 3] {
    let d = 2.0 * dot(v, n);
    [d * n[0] - v[0], d * n[1] - v[1], d * n[2] - v[2]]
}

#[derive(Debug, Clone, Copy)]
struct LobeProbs {
    p_clearcoat: f32,
    p_glass: f32,
    p_spec: f32,
    p_back: f32,
    p_diff: f32,
}

fn compute_lobe_probs(mat: &PtMat, n_dot_wo: f32) -> LobeProbs {
    let metallic = clamp01(mat.metallic);
    let transmission = clamp01(mat.transmission) * (1.0 - metallic);
    let clearcoat = clamp01(mat.clearcoat);
    let translucency = clamp01(mat.translucency) * (1.0 - metallic) * (1.0 - transmission);
    let sss = clamp01(mat.sss_weight) * (1.0 - metallic) * (1.0 - transmission);
    let base_luma = luminance(clamp_color(mat.base_color)).max(0.05);
    let f0_diel = f0_from_ior(mat.ior);

    let w_cc = if clearcoat > 0.0 {
        clearcoat * fresnel_schlick_scalar(0.04, n_dot_wo).max(0.04)
    } else {
        0.0
    };

    let w_glass = if transmission > 0.0 { transmission } else { 0.0 };

    let w_spec = if transmission < 1.0 {
        let f_diel = fresnel_schlick_scalar(f0_diel, n_dot_wo);
        (1.0 - transmission) * lerp_f32(f_diel, 1.0, metallic).max(0.02)
    } else {
        0.0
    };

    let back_weight = (translucency + sss).min(1.0);
    let w_back = if back_weight > 0.0 {
        (1.0 - metallic) * (1.0 - transmission) * back_weight * base_luma
    } else {
        0.0
    };

    let diff_weight = (1.0 - metallic) * (1.0 - transmission) * (1.0 - translucency).max(0.0);
    let w_diff = if diff_weight > 0.0 {
        diff_weight * (1.0 - f0_diel) * base_luma
    } else {
        0.0
    };

    let sum = w_cc + w_glass + w_spec + w_back + w_diff;
    if sum <= 1e-12 {
        return LobeProbs {
            p_clearcoat: 0.0,
            p_glass: 0.0,
            p_spec: 0.0,
            p_back: 0.0,
            p_diff: 1.0,
        };
    }

    let inv = sum.recip();
    LobeProbs {
        p_clearcoat: w_cc * inv,
        p_glass: w_glass * inv,
        p_spec: w_spec * inv,
        p_back: w_back * inv,
        p_diff: w_diff * inv,
    }
}

// ============================================================================
// 5. Public BSDF Evaluation, Sampling & MIS
// ============================================================================

/// MIS power heuristic `a^2 / (a^2 + b^2)`, NaN and zero safe.
pub fn power_heuristic(pdf_a: f32, pdf_b: f32) -> f32 {
    if !pdf_a.is_finite() || pdf_a <= 0.0 {
        return 0.0;
    }
    if !pdf_b.is_finite() || pdf_b <= 0.0 {
        return 1.0;
    }
    let a2 = pdf_a * pdf_a;
    let b2 = pdf_b * pdf_b;
    let denom = a2 + b2;
    if denom > 0.0 && denom.is_finite() {
        (a2 / denom).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Evaluates all non-delta BSDF lobes for `(wo, wi)` and returns `(f, pdf)`.
pub fn eval_bsdf(mat: &PtMat, n: [f32; 3], wo: [f32; 3], wi: [f32; 3]) -> ([f32; 3], f32) {
    eval_bsdf_sided(mat, n, wo, wi, true)
}

pub fn eval_bsdf_sided(
    mat: &PtMat,
    n: [f32; 3],
    wo: [f32; 3],
    wi: [f32; 3],
    front_face: bool,
) -> ([f32; 3], f32) {
    let n = normalize(n);
    let wo = normalize(wo);
    let wi = normalize(wi);

    let n_dot_wo = dot(n, wo);
    if n_dot_wo <= 1e-6 {
        return ([0.0; 3], 0.0);
    }

    let n_dot_wi = dot(n, wi);
    let probs = compute_lobe_probs(mat, n_dot_wo);

    let base_color = clamp_color(mat.base_color);
    let metallic = clamp01(mat.metallic);
    let transmission = clamp01(mat.transmission) * (1.0 - metallic);
    let clearcoat = clamp01(mat.clearcoat);
    let translucency = clamp01(mat.translucency) * (1.0 - metallic) * (1.0 - transmission);
    let sss = clamp01(mat.sss_weight) * (1.0 - metallic) * (1.0 - transmission);
    let roughness = mat.roughness.clamp(0.04, 1.0);
    let alpha = (roughness * roughness).max(1e-3);
    let cc_rough = mat.clearcoat_roughness.clamp(0.04, 1.0);
    let alpha_cc = (cc_rough * cc_rough).max(1e-3);
    let ior = if mat.ior.is_finite() && mat.ior > 1.0 { mat.ior } else { 1.5 };
    let f0_diel = f0_from_ior(ior);

    let mut f_total = [0.0_f32; 3];
    let mut pdf_total = 0.0_f32;

    if n_dot_wi > 1e-6 {
        let h = normalize(add(wo, wi));
        let n_dot_h = dot(n, h).max(0.0);
        let wo_dot_h = dot(wo, h).max(0.0);

        // Clearcoat lobe (F0 = 0.04)
        let mut cc_atten = 1.0;
        if clearcoat > 0.0 {
            let d_cc = ggx_d(n_dot_h, alpha_cc);
            let g1_cc = ggx_g1(n_dot_wo, alpha_cc);
            let g2_cc = ggx_g2(n_dot_wo, n_dot_wi, alpha_cc);
            let f_cc = fresnel_schlick_scalar(0.04, wo_dot_h);
            let spec_cc = 0.25 * clearcoat * f_cc * d_cc * g2_cc / (4.0 * n_dot_wo * n_dot_wi).max(1e-7);
            f_total = add(f_total, [spec_cc; 3]);
            let pdf_cc = d_cc * g1_cc / (4.0 * n_dot_wo).max(1e-7);
            pdf_total += probs.p_clearcoat * pdf_cc;
            cc_atten = 1.0 - 0.25 * clearcoat * fresnel_schlick_scalar(0.04, n_dot_wo);
        }

        // Base GGX specular lobe (Heitz VNDF, anisotropic when |anisotropy| > 1e-3)
        if probs.p_spec > 0.0 {
            let (d, g1, g2) = if mat.anisotropy.is_finite() && mat.anisotropy.abs() > 1e-3 {
                let onb = Onb::from_normal(n);
                let wo_local = onb.to_local(wo);
                let wi_local = onb.to_local(wi);
                let h_local = onb.to_local(h);
                let (ax, ay) = aniso_alphas(alpha, mat.anisotropy);
                (
                    ggx_d_aniso(h_local, ax, ay),
                    ggx_g1_aniso(wo_local, ax, ay),
                    ggx_g2_aniso(wo_local, wi_local, ax, ay),
                )
            } else {
                (
                    ggx_d(n_dot_h, alpha),
                    ggx_g1(n_dot_wo, alpha),
                    ggx_g2(n_dot_wo, n_dot_wi, alpha),
                )
            };
            let f0 = lerp3([f0_diel; 3], base_color, metallic);
            let fresnel = fresnel_schlick3(f0, wo_dot_h);
            let denom = (4.0 * n_dot_wo * n_dot_wi).max(1e-7);
            let spec = scale(fresnel, cc_atten * (1.0 - transmission) * d * g2 / denom);
            f_total = add(f_total, spec);
            let pdf_spec = d * g1 / (4.0 * n_dot_wo).max(1e-7);
            pdf_total += probs.p_spec * pdf_spec;
        }

        // Rough dielectric reflection when transmission > 0 and roughness >= 0.04
        if probs.p_glass > 0.0 && mat.roughness >= 0.04 {
            let d = ggx_d(n_dot_h, alpha);
            let g1 = ggx_g1(n_dot_wo, alpha);
            let g2 = ggx_g2(n_dot_wo, n_dot_wi, alpha);
            let f_diel = fresnel_schlick_scalar(f0_diel, wo_dot_h);
            let denom = (4.0 * n_dot_wo * n_dot_wi).max(1e-7);
            let refl = cc_atten * transmission * f_diel * d * g2 / denom;
            f_total = add(f_total, [refl; 3]);
            let pdf_glass_refl = f_diel * d * g1 / (4.0 * n_dot_wo).max(1e-7);
            pdf_total += probs.p_glass * pdf_glass_refl;
        }

        // Lambertian diffuse lobe + Charlie sheen (front-face reflection only)
        if probs.p_diff > 0.0 {
            let sheen = if front_face && mat.sheen.is_finite() {
                clamp01(mat.sheen)
            } else {
                0.0
            };
            let mut sheen_atten = 1.0_f32;
            if sheen > 0.0 {
                let lum = luminance(base_color);
                let tint = if lum > 1e-4 {
                    [
                        (base_color[0] / lum).clamp(0.0, 1.0),
                        (base_color[1] / lum).clamp(0.0, 1.0),
                        (base_color[2] / lum).clamp(0.0, 1.0),
                    ]
                } else {
                    [1.0; 3]
                };
                let max_tint = tint[0].max(tint[1]).max(tint[2]);
                sheen_atten = (1.0 - 0.25 * sheen * max_tint).max(0.0);

                let sr = mat.sheen_roughness.clamp(0.04, 1.0);
                let a_sheen = (sr * sr).max(1e-3);
                let inv_a = 1.0 / a_sheen;
                let sin_h = (1.0 - n_dot_h * n_dot_h).max(0.0).sqrt();
                let d_charlie = (2.0 + inv_a) * sin_h.powf(inv_a) / (2.0 * PI);
                let v_charlie =
                    1.0 / (4.0 * (n_dot_wi + n_dot_wo - n_dot_wi * n_dot_wo)).max(1e-4);
                let sheen_factor = cc_atten * (1.0 - metallic) * (1.0 - transmission) * sheen * d_charlie * v_charlie;
                f_total = add(f_total, scale(tint, sheen_factor));
            }

            let f_wo = fresnel_schlick_scalar(f0_diel, n_dot_wo);
            let f_wi = fresnel_schlick_scalar(f0_diel, n_dot_wi);
            let diff_scale = cc_atten
                * sheen_atten
                * (1.0 - metallic)
                * (1.0 - transmission)
                * (1.0 - translucency)
                * (1.0 - 0.5 * (f_wo + f_wi))
                / PI;
            f_total = add(f_total, scale(base_color, diff_scale));
            if sss > 0.0 {
                let sss_tint = clamp_color(mat.sss_color);
                let wrap = 0.35 * sss;
                let wrap_term = ((n_dot_wi + wrap) / (1.0 + wrap)).max(0.0) - n_dot_wi.max(0.0);
                if wrap_term > 0.0 {
                    let wrap_scale = cc_atten
                        * sheen_atten
                        * (1.0 - metallic)
                        * (1.0 - transmission)
                        * (sss * 0.45 / PI)
                        * wrap_term;
                    let tinted = [
                        base_color[0] * sss_tint[0],
                        base_color[1] * sss_tint[1],
                        base_color[2] * sss_tint[2],
                    ];
                    f_total = add(f_total, scale(tinted, wrap_scale));
                }
            }
            pdf_total += probs.p_diff * (n_dot_wi / PI);
        }
    } else if n_dot_wi < -1e-6 {
        let abs_cos_wi = -n_dot_wi;

        // Back-hemisphere thin-walled foliage translucency + tinted SSS lobe
        if probs.p_back > 0.0 {
            let sss_tint = clamp_color(mat.sss_color);
            let trans_part = translucency / PI;
            let sss_part = sss / PI;
            let back_rgb = [
                base_color[0] * (trans_part + sss_part * sss_tint[0]),
                base_color[1] * (trans_part + sss_part * sss_tint[1]),
                base_color[2] * (trans_part + sss_part * sss_tint[2]),
            ];
            f_total = add(f_total, back_rgb);
            pdf_total += probs.p_back * (abs_cos_wi / PI);
        }

        // Rough dielectric refraction when transmission > 0 and roughness >= 0.04
        if probs.p_glass > 0.0 && mat.roughness >= 0.04 {
            let eta_t_over_i = if front_face { ior } else { 1.0 / ior };
            let mut h = normalize(add(wo, scale(wi, eta_t_over_i)));
            if dot(h, n) < 0.0 {
                h = scale(h, -1.0);
            }
            let n_dot_h = dot(n, h).max(0.0);
            let wo_dot_h = dot(wo, h);
            let wi_dot_h = dot(wi, h);
            if wo_dot_h > 1e-6 && wi_dot_h < -1e-6 {
                let d = ggx_d(n_dot_h, alpha);
                let g1 = ggx_g1(n_dot_wo, alpha);
                let g2 = ggx_g2(n_dot_wo, abs_cos_wi, alpha);
                let f_diel = fresnel_schlick_scalar(f0_diel, wo_dot_h);
                let sqrt_denom = wo_dot_h + eta_t_over_i * wi_dot_h;
                let denom2 = (sqrt_denom * sqrt_denom).max(1e-7);
                let jacobian = (eta_t_over_i * eta_t_over_i * (-wi_dot_h)) / denom2;
                let btdf = transmission
                    * (1.0 - f_diel)
                    * (wo_dot_h * (-wi_dot_h) / (n_dot_wo * abs_cos_wi).max(1e-7))
                    * d
                    * g2
                    * jacobian;
                f_total = add(f_total, scale(base_color, btdf));
                let pdf_h = d * g1 * wo_dot_h / n_dot_wo.max(1e-7);
                let pdf_refract = (1.0 - f_diel) * pdf_h * jacobian;
                pdf_total += probs.p_glass * pdf_refract;
            }
        }
    }

    if !f_total[0].is_finite()
        || !f_total[1].is_finite()
        || !f_total[2].is_finite()
        || !pdf_total.is_finite()
        || pdf_total <= 0.0
    {
        ([0.0; 3], 0.0)
    } else {
        (f_total, pdf_total)
    }
}

/// Importance-samples the BSDF given surface normal `n`, outgoing vector `wo`,
/// `front_face` flag, lobe selector `u_lobe`, and 2D random sample `u`.
pub fn sample_bsdf(
    mat: &PtMat,
    n: [f32; 3],
    wo: [f32; 3],
    front_face: bool,
    u_lobe: f32,
    u: [f32; 2],
) -> Option<BsdfSample> {
    let n_raw = normalize(n);
    let wo = normalize(wo);
    let n_wo = if dot(n_raw, wo) >= 0.0 {
        n_raw
    } else {
        scale(n_raw, -1.0)
    };
    let n_dot_wo = dot(n_wo, wo);
    if n_dot_wo <= 1e-6 {
        return None;
    }

    let probs = compute_lobe_probs(mat, n_dot_wo);
    let onb = Onb::from_normal(n_wo);
    let wo_local = onb.to_local(wo);

    let ul = clamp01(u_lobe);
    let c0 = probs.p_clearcoat;
    let c1 = c0 + probs.p_glass;
    let c2 = c1 + probs.p_spec;
    let c3 = c2 + probs.p_back;

    let ior = if mat.ior.is_finite() && mat.ior > 1.0 { mat.ior } else { 1.5 };
    let transmission = clamp01(mat.transmission) * (1.0 - clamp01(mat.metallic));

    // Lobe 2: Dielectric Glass (Delta or Rough)
    if ul >= c0 && ul < c1 && probs.p_glass > 0.0 {
        if mat.roughness < 0.04 {
            let eta = if front_face { 1.0 / ior } else { ior };
            let cos_i = n_dot_wo.clamp(0.0, 1.0);
            let sin2_t = eta * eta * (1.0 - cos_i * cos_i);
            let tir = sin2_t >= 1.0;

            let f0 = f0_from_ior(ior);
            let fresnel = if tir {
                1.0
            } else {
                let cos_theta = if front_face {
                    cos_i
                } else {
                    (1.0 - sin2_t).max(0.0).sqrt()
                };
                fresnel_schlick_scalar(f0, cos_theta)
            };

            if tir || clamp01(u[0]) < fresnel {
                let wi = normalize(reflect(wo, n_wo));
                let cos_wi = dot(n_wo, wi).abs().max(1e-6);
                let f = scale([1.0; 3], transmission * fresnel / cos_wi);
                let pdf = (probs.p_glass * fresnel).max(1e-7);
                return Some(BsdfSample {
                    wi,
                    f,
                    pdf,
                    is_delta: true,
                });
            } else {
                let cos_t = (1.0 - sin2_t).max(0.0).sqrt();
                let wi = normalize(add(
                    scale(wo, -eta),
                    scale(n_wo, eta * cos_i - cos_t),
                ));
                let cos_wi = dot(n_wo, wi).abs().max(1e-6);
                let base_color = clamp_color(mat.base_color);
                let f = scale(base_color, transmission * (1.0 - fresnel) / cos_wi);
                let pdf = (probs.p_glass * (1.0 - fresnel)).max(1e-7);
                return Some(BsdfSample {
                    wi,
                    f,
                    pdf,
                    is_delta: true,
                });
            }
        } else {
            // Rough dielectric glass using GGX VNDF
            let roughness = mat.roughness.clamp(0.04, 1.0);
            let alpha = (roughness * roughness).max(1e-3);
            let h_local = sample_ggx_vndf(wo_local, alpha, u);
            let h = onb.to_world(h_local);
            let wo_dot_h = dot(wo, h).clamp(0.0, 1.0);
            let eta = if front_face { 1.0 / ior } else { ior };
            let sin2_t = eta * eta * (1.0 - wo_dot_h * wo_dot_h);
            let tir = sin2_t >= 1.0;
            let f0 = f0_from_ior(ior);
            let fresnel = if tir {
                1.0
            } else {
                fresnel_schlick_scalar(f0, wo_dot_h)
            };

            let u_sel = if probs.p_glass > 1e-7 {
                ((ul - c0) / probs.p_glass).clamp(0.0, 1.0)
            } else {
                0.5
            };

            let wi = if tir || u_sel < fresnel {
                normalize(reflect(wo, h))
            } else {
                let cos_t = (1.0 - sin2_t).max(0.0).sqrt();
                normalize(add(scale(wo, -eta), scale(h, eta * wo_dot_h - cos_t)))
            };

            let (f, pdf) = eval_bsdf_sided(mat, n_wo, wo, wi, front_face);
            if pdf <= 0.0 {
                return None;
            }
            return Some(BsdfSample {
                wi,
                f,
                pdf,
                is_delta: false,
            });
        }
    }

    // Select non-delta direction `wi`
    let wi = if ul < c0 && probs.p_clearcoat > 0.0 {
        // Lobe 1: Clearcoat GGX VNDF
        let cc_rough = mat.clearcoat_roughness.clamp(0.04, 1.0);
        let alpha_cc = (cc_rough * cc_rough).max(1e-3);
        let h_local = sample_ggx_vndf(wo_local, alpha_cc, u);
        let wi_local = reflect(wo_local, h_local);
        if wi_local[2] <= 1e-6 {
            return None;
        }
        onb.to_world(wi_local)
    } else if ul < c2 && probs.p_spec > 0.0 {
        // Lobe 3: Base GGX VNDF specular (anisotropic when |anisotropy| > 1e-3)
        let roughness = mat.roughness.clamp(0.04, 1.0);
        let alpha = (roughness * roughness).max(1e-3);
        let h_local = if mat.anisotropy.is_finite() && mat.anisotropy.abs() > 1e-3 {
            let (ax, ay) = aniso_alphas(alpha, mat.anisotropy);
            sample_ggx_vndf_aniso(wo_local, ax, ay, u)
        } else {
            sample_ggx_vndf(wo_local, alpha, u)
        };
        let wi_local = reflect(wo_local, h_local);
        if wi_local[2] <= 1e-6 {
            return None;
        }
        onb.to_world(wi_local)
    } else if ul < c3 && probs.p_back > 0.0 {
        // Lobe 4: Back-hemisphere foliage translucency / SSS
        let mut wi_local = sample_cosine_hemisphere(u);
        wi_local[2] = -wi_local[2];
        if wi_local[2] >= -1e-6 {
            return None;
        }
        onb.to_world(wi_local)
    } else {
        // Lobe 5: Cosine-weighted Lambertian diffuse
        let wi_local = sample_cosine_hemisphere(u);
        if wi_local[2] <= 1e-6 {
            return None;
        }
        onb.to_world(wi_local)
    };

    let (f, pdf) = eval_bsdf_sided(mat, n_wo, wo, wi, front_face);
    if pdf <= 0.0 {
        return None;
    }

    Some(BsdfSample {
        wi: normalize(wi),
        f,
        pdf,
        is_delta: false,
    })
}

// ============================================================================
// 6. Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn white_furnace_energy_conservation() {
        let n = [0.0, 0.0, 1.0];
        let wo = normalize([0.3, 0.2, 0.9]);
        let n_samples = 4096;

        let mats = [
            PtMat {
                base_color: [1.0; 3],
                metallic: 0.0,
                roughness: 0.5,
                ..Default::default()
            },
            PtMat {
                base_color: [1.0; 3],
                metallic: 1.0,
                roughness: 0.5,
                ..Default::default()
            },
        ];

        for (m_idx, mat) in mats.iter().enumerate() {
            let mut rng = Rng::seed(m_idx as u32 + 1, 0, 42);
            let mut sum = [0.0_f32; 3];
            for _ in 0..n_samples {
                let u_lobe = rng.next_f32();
                let u = rng.next_2d();
                if let Some(s) = sample_bsdf(mat, n, wo, true, u_lobe, u) {
                    let cos_theta = dot(n, s.wi).abs();
                    for c in 0..3 {
                        sum[c] += s.f[c] * cos_theta / s.pdf;
                    }
                }
            }
            for c in 0..3 {
                let avg = sum[c] / (n_samples as f32);
                assert!(
                    (0.85..=1.05).contains(&avg),
                    "mat {m_idx} channel {c} white furnace avg = {avg} out of [0.85, 1.05]"
                );
            }
        }
    }

    #[test]
    fn eval_bsdf_matches_sample_pdf_and_is_finite() {
        let n = normalize([0.2, -0.3, 0.93]);
        let wo = normalize([0.4, 0.1, 0.91]);

        let mats = [
            PtMat::default(),
            PtMat {
                base_color: [0.8, 0.3, 0.2],
                metallic: 1.0,
                roughness: 0.35,
                ..Default::default()
            },
            PtMat {
                base_color: [0.4, 0.6, 0.9],
                metallic: 0.0,
                roughness: 0.4,
                clearcoat: 0.8,
                clearcoat_roughness: 0.1,
                ..Default::default()
            },
            PtMat {
                base_color: [0.2, 0.7, 0.15],
                roughness: 0.6,
                translucency: 0.5,
                sss_weight: 0.2,
                ..Default::default()
            },
        ];

        let mut rng = Rng::seed(7, 13, 99);
        for mat in &mats {
            for _ in 0..64 {
                let u_lobe = rng.next_f32();
                let u = rng.next_2d();
                if let Some(s) = sample_bsdf(mat, n, wo, true, u_lobe, u) {
                    assert!(s.pdf.is_finite() && s.pdf > 0.0);
                    assert!(s.f.iter().all(|v| v.is_finite() && *v >= 0.0));
                    if !s.is_delta {
                        let (f_eval, pdf_eval) = eval_bsdf(mat, n, wo, s.wi);
                        assert!(
                            (pdf_eval - s.pdf).abs() < 1e-4,
                            "pdf mismatch: sample={}, eval={}",
                            s.pdf,
                            pdf_eval
                        );
                        for c in 0..3 {
                            assert!(
                                (f_eval[c] - s.f[c]).abs() < 1e-4,
                                "f[{c}] mismatch: sample={}, eval={}",
                                s.f[c],
                                f_eval[c]
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn foliage_translucency_transmits_back_hemisphere() {
        let foliage = PtMat {
            base_color: [0.2, 0.75, 0.15],
            roughness: 0.6,
            translucency: 0.6,
            ..Default::default()
        };
        let n = [0.0, 0.0, 1.0];
        let wo = normalize([0.2, 0.0, 0.98]);
        let wi_back = normalize([0.1, -0.2, -0.97]);

        let (f, pdf) = eval_bsdf(&foliage, n, wo, wi_back);
        assert!(pdf > 0.0);
        assert!(f[1] > f[0] && f[1] > f[2]);

        let mut rng = Rng::seed(10, 0, 1);
        let mut saw_back = false;
        for _ in 0..256 {
            if let Some(s) = sample_bsdf(&foliage, n, wo, true, rng.next_f32(), rng.next_2d()) {
                if dot(n, s.wi) < 0.0 {
                    saw_back = true;
                    break;
                }
            }
        }
        assert!(saw_back, "expected foliage sampling to produce back-hemisphere rays");
    }

    #[test]
    fn glass_transmission_refracts_and_handles_tir() {
        let glass = PtMat {
            base_color: [1.0; 3],
            roughness: 0.01,
            transmission: 1.0,
            ior: 1.5,
            ..Default::default()
        };
        let n = [0.0, 0.0, 1.0];

        // Normal incidence entering -> refracts into back hemisphere
        let wo_enter = [0.0, 0.0, 1.0];
        let s_refract = sample_bsdf(&glass, n, wo_enter, true, 0.5, [0.9, 0.5])
            .expect("glass refraction should succeed");
        assert!(s_refract.is_delta);
        assert!(dot(n, s_refract.wi) < -0.9);

        // Grazing incidence exiting denser medium -> Total Internal Reflection
        // Critical angle for ior=1.5 is arcsin(1/1.5) ≈ 41.8 deg. Use 70 deg from normal.
        let wo_tir = normalize([0.94, 0.0, 0.34]);
        let s_tir = sample_bsdf(&glass, n, wo_tir, false, 0.5, [0.99, 0.5])
            .expect("glass TIR should succeed");
        assert!(s_tir.is_delta);
        assert!(dot(n, s_tir.wi) > 0.0, "TIR must reflect back into same hemisphere");
    }

    #[test]
    fn power_heuristic_sums_to_one() {
        for &(a, b) in &[(0.5, 0.5), (1.0, 3.0), (0.01, 10.0), (4.2, 1.7)] {
            let sum = power_heuristic(a, b) + power_heuristic(b, a);
            assert!((sum - 1.0).abs() < 1e-6, "sum={sum} for ({a}, {b})");
        }
        assert_eq!(power_heuristic(0.0, 0.0), 0.0);
        assert_eq!(power_heuristic(1.0, 0.0), 1.0);
        assert_eq!(power_heuristic(f32::NAN, 1.0), 0.0);
    }

    #[test]
    fn sheen_adds_grazing_energy() {
        let n = [0.0, 0.0, 1.0];
        let wo = normalize([0.92, 0.0, 0.39]);
        // Non-mirror grazing direction so sin_h > 0 for Charlie sheen.
        let wi = normalize([0.85, 0.25, 0.46]);

        let base = PtMat {
            base_color: [0.5, 0.5, 0.5],
            metallic: 0.0,
            roughness: 0.8,
            sheen: 0.0,
            ..Default::default()
        };
        let with_sheen = PtMat {
            sheen: 1.0,
            sheen_roughness: 0.5,
            ..base
        };

        let (f0, p0) = eval_bsdf_sided(&base, n, wo, wi, true);
        let (f1, p1) = eval_bsdf_sided(&with_sheen, n, wo, wi, true);
        assert!((p1 - p0).abs() < 1e-6, "cosine pdf should stay unchanged");
        assert!(
            luminance(f1) > luminance(f0),
            "expected sheen to add grazing energy: f0={f0:?}, f1={f1:?}"
        );
    }

    #[test]
    fn aniso_equals_iso_at_zero() {
        let n = normalize([0.1, -0.2, 0.97]);
        let wo = normalize([0.4, 0.3, 0.86]);
        let wi = normalize([-0.2, 0.5, 0.84]);
        let iso = PtMat {
            base_color: [0.8, 0.7, 0.6],
            metallic: 1.0,
            roughness: 0.35,
            anisotropy: 0.0,
            ..Default::default()
        };
        let near_zero = PtMat {
            anisotropy: 0.0005,
            ..iso
        };
        let (f_iso, p_iso) = eval_bsdf_sided(&iso, n, wo, wi, true);
        let (f_nz, p_nz) = eval_bsdf_sided(&near_zero, n, wo, wi, true);
        assert_eq!(f_iso, f_nz);
        assert_eq!(p_iso, p_nz);
    }

    #[test]
    fn aniso_sample_pdf_positive_and_finite() {
        let n = normalize([0.15, 0.1, 0.98]);
        let wo = normalize([0.5, -0.2, 0.84]);
        let mat = PtMat {
            base_color: [0.9, 0.85, 0.75],
            metallic: 1.0,
            roughness: 0.3,
            anisotropy: 0.85,
            ..Default::default()
        };
        let mut rng = Rng::seed(31, 7, 11);
        let mut ok_count = 0usize;
        for _ in 0..128 {
            if let Some(s) = sample_bsdf(&mat, n, wo, true, 0.5, rng.next_2d()) {
                assert!(s.pdf.is_finite() && s.pdf > 0.0);
                assert!(s.f.iter().all(|v| v.is_finite() && *v >= 0.0));
                let (f_eval, pdf_eval) = eval_bsdf_sided(&mat, n, wo, s.wi, true);
                assert!(
                    (pdf_eval - s.pdf).abs() < 1e-4,
                    "aniso pdf mismatch: sample={}, eval={}",
                    s.pdf,
                    pdf_eval
                );
                for c in 0..3 {
                    assert!(
                        (f_eval[c] - s.f[c]).abs() < 1e-4,
                        "aniso f[{c}] mismatch: sample={}, eval={}",
                        s.f[c],
                        f_eval[c]
                    );
                }
                ok_count += 1;
            }
        }
        assert!(ok_count > 64, "expected many valid aniso samples, got {ok_count}");
    }
}
