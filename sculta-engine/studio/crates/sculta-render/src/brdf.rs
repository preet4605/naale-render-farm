//! Cook-Torrance GGX microfacet BRDF and split-sum IBL approximation.

use std::f32::consts::PI;

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn mul(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
}

fn scale(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len.is_finite() && len > 1e-6 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0, 0.0, 1.0]
    }
}

fn clamp_f(x: f32, lo: f32, hi: f32) -> f32 {
    if x.is_nan() {
        lo
    } else {
        x.clamp(lo, hi)
    }
}

/// Evaluates the Trowbridge-Reitz GGX normal distribution function `D`.
pub fn ggx_ndf(n_dot_h: f32, alpha: f32) -> f32 {
    let nh = clamp_f(n_dot_h, 0.0, 1.0);
    let a = alpha.max(0.0);
    let a2 = a * a;
    let d = nh * nh * (a2 - 1.0) + 1.0;
    let denom = PI * d * d;
    if denom > 1e-20 {
        a2 / denom
    } else {
        0.0
    }
}

/// Evaluates height-correlated Smith GGX visibility `V = G2 / (4 * n_dot_l * n_dot_v)`.
pub fn smith_ggx_correlated(n_dot_v: f32, n_dot_l: f32, alpha: f32) -> f32 {
    let nv = clamp_f(n_dot_v, 0.0, 1.0);
    let nl = clamp_f(n_dot_l, 0.0, 1.0);
    let a = alpha.max(0.0);
    let a2 = a * a;
    let ggx_v = nl * (nv * nv * (1.0 - a2) + a2).max(0.0).sqrt();
    let ggx_l = nv * (nl * nl * (1.0 - a2) + a2).max(0.0).sqrt();
    let denom = (ggx_v + ggx_l).max(1e-6);
    0.5 / denom
}

/// Evaluates Schlick Fresnel reflectance for base reflectivity `f0`.
pub fn fresnel_schlick(f0: [f32; 3], v_dot_h: f32) -> [f32; 3] {
    let t = 1.0 - clamp_f(v_dot_h, 0.0, 1.0);
    let t2 = t * t;
    let t5 = t2 * t2 * t;
    [
        f0[0] + (1.0 - f0[0]) * t5,
        f0[1] + (1.0 - f0[1]) * t5,
        f0[2] + (1.0 - f0[2]) * t5,
    ]
}

/// Metallic-roughness PBR surface parameters in linear color space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Surface {
    /// Linear-light base color (albedo for dielectrics, F0 tint for metals).
    pub base_color: [f32; 3],
    /// Metalness factor in `[0, 1]`.
    pub metallic: f32,
    /// Perceptual roughness in `[0, 1]`.
    pub roughness: f32,
}

impl Surface {
    /// Returns normal-incidence Fresnel reflectance `F0`.
    pub fn f0(&self) -> [f32; 3] {
        let m = clamp_f(self.metallic, 0.0, 1.0);
        lerp3([0.04, 0.04, 0.04], self.base_color, m)
    }

    /// Returns the diffuse albedo attenuated by `1 - metallic`.
    pub fn diffuse_color(&self) -> [f32; 3] {
        let m = clamp_f(self.metallic, 0.0, 1.0);
        scale(self.base_color, 1.0 - m)
    }
}

/// Exactly the same signed light hemisphere test used by eval_direct.
pub(crate) fn rejects_direct_light(n: [f32; 3], l: [f32; 3]) -> bool {
    dot(normalize(n), normalize(l)) <= 0.0
}

/// Evaluates direct lighting for a surface point with normal `n`, view `v`, and light `l`.
pub fn eval_direct(
    s: &Surface,
    n: [f32; 3],
    v: [f32; 3],
    l: [f32; 3],
    radiance: [f32; 3],
) -> [f32; 3] {
    let n = normalize(n);
    let v = normalize(v);
    let l = normalize(l);
    let n_dot_l = dot(n, l);
    if n_dot_l <= 0.0 {
        return [0.0, 0.0, 0.0];
    }
    let n_dot_v = clamp_f(dot(n, v), 0.0, 1.0);
    let h = normalize(add(v, l));
    let n_dot_h = clamp_f(dot(n, h), 0.0, 1.0);
    let v_dot_h = clamp_f(dot(v, h), 0.0, 1.0);

    let r = clamp_f(s.roughness, 0.045, 1.0);
    let alpha = r * r;
    let f = fresnel_schlick(s.f0(), v_dot_h);
    let d = ggx_ndf(n_dot_h, alpha);
    let vis = smith_ggx_correlated(n_dot_v, n_dot_l, alpha);

    let kd = [1.0 - f[0], 1.0 - f[1], 1.0 - f[2]];
    let diffuse = scale(mul(s.diffuse_color(), kd), 1.0 / PI);
    let specular = scale(f, d * vis);
    scale(mul(radiance, add(diffuse, specular)), n_dot_l)
}

/// Scalar work shared by the ambient and direct PBR lobes of *one*
/// covered raster sample. Not a cache: every pixel, frame and edit rebuilds it.
pub(crate) struct PreparedDirect {
    n: [f32;3], v: [f32;3], nv:f32, f0:[f32;3], diffuse:[f32;3], alpha:f32,
}
impl PreparedDirect {
    #[inline]
    pub(crate) fn new(s:&Surface,n:[f32;3],v:[f32;3]) -> Self {
        let n=normalize(n); let v=normalize(v);
        let r=clamp_f(s.roughness,0.045,1.0);
        Self {n,v,nv:clamp_f(dot(n,v),0.0,1.0),f0:s.f0(),
            diffuse:s.diffuse_color(),alpha:r*r}
    }
    #[inline]
    pub(crate) fn light(&self, l:[f32;3])->([f32;3],f32){
        let l=normalize(l); (l,dot(self.n,l))
    }
    #[inline]
    pub(crate) fn eval(&self, l:[f32;3], nl:f32, rad:[f32;3])->[f32;3]{
        if nl<=0.0 { return [0.0;3]; }
        let h=normalize(add(self.v,l));
        let nh=clamp_f(dot(self.n,h),0.0,1.0);
        let vh=clamp_f(dot(self.v,h),0.0,1.0);
        let f=fresnel_schlick(self.f0,vh);
        let d=ggx_ndf(nh,self.alpha);
        let vis=smith_ggx_correlated(self.nv,nl,self.alpha);
        let kd=f.map(|c|1.0-c);
        let diffuse=scale(mul(self.diffuse,kd),1.0/PI);
        let spec=scale(f,d*vis);
        scale(mul(rad,add(diffuse,spec)),nl)
    }
    #[inline]
    pub(crate) fn ambient(&self,rough:f32,diff:[f32;3],spec:[f32;3],ao:f32)->[f32;3]{
        let ab=env_brdf_approx(self.nv,rough);
        let factor=self.f0.map(|f|f*ab[0]+ab[1]);
        scale(add(mul(self.diffuse,diff),mul(spec,factor)),ao.max(0.0))
    }
}

/// Karis mobile analytic split-sum BRDF LUT approximation returning `(scale, bias)`.
pub fn env_brdf_approx(n_dot_v: f32, roughness: f32) -> [f32; 2] {
    let nv = clamp_f(n_dot_v, 0.0, 1.0);
    let rough = clamp_f(roughness, 0.0, 1.0);
    let c0 = [-1.0_f32, -0.0275, -0.572, 0.022];
    let c1 = [1.0_f32, 0.0425, 1.04, -0.04];
    let r = [
        rough * c0[0] + c1[0],
        rough * c0[1] + c1[1],
        rough * c0[2] + c1[2],
        rough * c0[3] + c1[3],
    ];
    let a004 = (r[0] * r[0]).min((-9.28 * nv).exp2()) * r[0] + r[1];
    [
        (-1.04 * a004 + r[2]).max(0.0),
        (1.04 * a004 + r[3]).max(0.0),
    ]
}

/// Evaluates diffuse and specular image-based ambient lighting with ambient occlusion.
pub fn ibl_ambient(
    s: &Surface,
    n: [f32; 3],
    v: [f32; 3],
    diffuse_irradiance: [f32; 3],
    specular_radiance: [f32; 3],
    ao: f32,
) -> [f32; 3] {
    let n = normalize(n);
    let v = normalize(v);
    let n_dot_v = clamp_f(dot(n, v), 0.0, 1.0);
    let ab = env_brdf_approx(n_dot_v, s.roughness);
    let f0 = s.f0();
    let spec_factor = [
        f0[0] * ab[0] + ab[1],
        f0[1] * ab[0] + ab[1],
        f0[2] * ab[0] + ab[1],
    ];
    let diff = mul(s.diffuse_color(), diffuse_irradiance);
    let spec = mul(specular_radiance, spec_factor);
    scale(add(diff, spec), ao.max(0.0))
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use super::{env_brdf_approx, eval_direct, ggx_ndf, ibl_ambient, Surface};

    #[test]
    fn ggx_peaks_at_one() {
        let alpha = 0.25;
        let peak = ggx_ndf(1.0, alpha);
        assert!(peak > 0.0);
        for i in 0..10 {
            let nh = i as f32 / 10.0;
            let val = ggx_ndf(nh, alpha);
            assert!(val >= 0.0 && val <= peak);
        }
    }

    #[test]
    fn rough_white_dielectric_normal_lit() {
        let s = Surface {
            base_color: [1.0, 1.0, 1.0],
            metallic: 0.0,
            roughness: 1.0,
        };
        let n = [0.0, 0.0, 1.0];
        let v = [0.0, 0.0, 1.0];
        let l = [0.0, 0.0, 1.0];
        let rad = [2.0, 2.0, 2.0];
        let out = eval_direct(&s, n, v, l, rad);
        let diffuse_ref = 2.0 * (1.0 - 0.04) / PI;
        let spec_ref = 2.0 * 0.04 * (1.0 / PI) * 0.25;
        let expected = diffuse_ref + spec_ref;
        for c in out {
            assert!((c - expected).abs() / expected < 0.05);
        }
    }

    #[test]
    fn metallic_has_zero_diffuse() {
        let s = Surface {
            base_color: [0.8, 0.5, 0.2],
            metallic: 1.0,
            roughness: 0.5,
        };
        assert_eq!(s.diffuse_color(), [0.0, 0.0, 0.0]);
        let ibl = ibl_ambient(
            &s,
            [0.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [10.0, 10.0, 10.0],
            [0.0, 0.0, 0.0],
            1.0,
        );
        assert_eq!(ibl, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn env_brdf_bounds() {
        for iv in 0..=10 {
            for ir in 0..=10 {
                let ab = env_brdf_approx(iv as f32 / 10.0, ir as f32 / 10.0);
                assert!(ab[0] >= 0.0 && ab[0] <= 1.2, "ab[0]={}", ab[0]);
                assert!(ab[1] >= 0.0 && ab[1] <= 1.2, "ab[1]={}", ab[1]);
            }
        }
    }

    #[test]
    fn direct_reject_predicate_matches_zero_lobe() {
        let surface = Surface { base_color: [0.55, 0.23, 0.78], metallic: 0.25, roughness: 0.35 };
        let view = [0.2, 0.5, 1.0];
        // Include exact grazing, the normalization fallback, non-unit vectors,
        // and ordinary front/back configurations. Reject only the exact zero branch.
        for n in [[0., 0., 1.], [0., 0., -2.], [0., 0., 0.], [0.2, 0.8, 0.55]] {
            for l in [[1., 0., 0.], [0., 0., 1.], [0., 0., -1.], [0., 0., 0.], [0.4, 0.2, -2.0]] {
                if super::rejects_direct_light(n, l) {
                    assert_eq!(eval_direct(&surface, n, view, l, [1.; 3]), [0.; 3]);
                }
            }
        }
        assert!(!super::rejects_direct_light([0., 0., 1.], [0., 0., 1.]));
    }

    #[test]
    fn edge_cases_no_nan() {
        let s = Surface {
            base_color: [1.0, 1.0, 1.0],
            metallic: 0.0,
            roughness: 0.0,
        };
        let cases = [
            ([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, 1.0]),
            ([0.0, 0.0, 1.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            ([0.0, 0.0, 1.0], [0.0, 0.0, 1.0], [0.0, 0.0, 0.0]),
            ([0.0, 0.0, 1.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
            ([0.0, 0.0, 1.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]),
        ];
        for (n, v, l) in cases {
            let d = eval_direct(&s, n, v, l, [1.0, 1.0, 1.0]);
            for c in d {
                assert!(c.is_finite(), "direct NaN/inf: {d:?}");
            }
            let a = ibl_ambient(&s, n, v, [1.0, 1.0, 1.0], [1.0, 1.0, 1.0], 1.0);
            for c in a {
                assert!(c.is_finite(), "ibl NaN/inf: {a:?}");
            }
        }
        assert!(ggx_ndf(1.0, 0.0).is_finite());
    }
}
