//! Analytic Nishita-style single-scattering sky and L2 spherical harmonics irradiance.

use std::f32::consts::PI;

fn clamp_f(x: f32, lo: f32, hi: f32) -> f32 {
    if x.is_nan() {
        lo
    } else {
        x.clamp(lo, hi)
    }
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn length(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = length(v);
    if len.is_finite() && len > 1e-6 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0, 0.0, 1.0]
    }
}

/// Returns the positive exit distance along `dir` from `orig` inside a sphere of `radius`.
fn ray_sphere_exit(orig: [f32; 3], dir: [f32; 3], radius: f32) -> f32 {
    let len = length(orig);
    let b = dot(orig, dir);
    let c = (len - radius) * (len + radius);
    if b * b - c < 0.0 {
        return 0.0;
    }
    let disc = (b * b - c).max(0.0);
    (-b + disc.sqrt()).max(0.0)
}

/// Returns true if the forward ray `(orig, dir)` hits a centered sphere of `radius`.
fn ray_hits_sphere(orig: [f32; 3], dir: [f32; 3], radius: f32) -> bool {
    let len = length(orig);
    if len <= radius {
        return true;
    }
    let b = dot(orig, dir);
    if b >= 0.0 {
        return false;
    }
    let c = (len - radius) * (len + radius);
    b * b - c > 0.0
}

/// Physical parameters for the analytic single-scattering atmosphere model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkyParams {
    /// Unit direction toward the sun (`y` up).
    pub sun_dir: [f32; 3],
    /// Solar irradiance scale factor.
    pub sun_intensity: f32,
    /// Rayleigh scattering coefficients `(R, G, B)` in `m^-1`.
    pub rayleigh: [f32; 3],
    /// Mie scattering coefficient in `m^-1`.
    pub mie: f32,
    /// Planet radius in meters.
    pub earth_radius: f32,
    /// Outer atmosphere radius in meters.
    pub atmosphere_radius: f32,
    /// Rayleigh density scale height in meters.
    pub h_rayleigh: f32,
    /// Mie density scale height in meters.
    pub h_mie: f32,
    /// Mie phase asymmetry parameter `g`.
    pub mie_g: f32,
}

impl Default for SkyParams {
    fn default() -> Self {
        Self::with_sun_elevation_deg(45.0)
    }
}

impl SkyParams {
    /// Creates default sky parameters with the sun at `deg` degrees elevation toward `+x`.
    pub fn with_sun_elevation_deg(deg: f32) -> Self {
        let (sin_e, cos_e) = deg.to_radians().sin_cos();
        Self {
            sun_dir: normalize([cos_e, sin_e, 0.0]),
            sun_intensity: 22.0,
            rayleigh: [5.5e-6, 13.0e-6, 22.4e-6],
            mie: 21e-6,
            earth_radius: 6360e3,
            atmosphere_radius: 6420e3,
            h_rayleigh: 7994.0,
            h_mie: 1200.0,
            mie_g: 0.76,
        }
    }
}

/// Evaluates linear HDR sky radiance in direction `dir` using 16x8 single scattering.
pub fn sky_radiance(p: &SkyParams, dir: [f32; 3]) -> [f32; 3] {
    const VIEW_SAMPLES: usize = 16;
    const LIGHT_SAMPLES: usize = 8;

    // A deliberately black environment must not keep the legacy lower-hemisphere fill.
    // Leave every positive-intensity sky unchanged, including its existing ground model.
    if p.sun_intensity == 0.0 {
        return [0.0; 3];
    }
    let dir = normalize(dir);
    let sun_dir = normalize(p.sun_dir);

    if dir[1] < 0.0 {
        let g = sun_dir[1].max(0.02);
        return [0.04 * g, 0.04 * g, 0.04 * g];
    }

    let orig = [0.0, p.earth_radius + 1.0, 0.0];
    let t_max = ray_sphere_exit(orig, dir, p.atmosphere_radius);
    if t_max <= 0.0 {
        return [0.0, 0.0, 0.0];
    }

    let segment_len = t_max / VIEW_SAMPLES as f32;
    let h_r_inv = 1.0 / p.h_rayleigh.max(1e-6);
    let h_m_inv = 1.0 / p.h_mie.max(1e-6);

    let mut optical_depth_r = 0.0_f32;
    let mut optical_depth_m = 0.0_f32;
    let mut sum_r = [0.0_f32; 3];
    let mut sum_m = [0.0_f32; 3];

    for i in 0..VIEW_SAMPLES {
        let t = (i as f32 + 0.5) * segment_len;
        let sample_pos = add(orig, scale(dir, t));
        let height = (length(sample_pos) - p.earth_radius).max(0.0);
        let hr = (-height * h_r_inv).exp() * segment_len;
        let hm = (-height * h_m_inv).exp() * segment_len;
        optical_depth_r += hr;
        optical_depth_m += hm;

        if ray_hits_sphere(sample_pos, sun_dir, p.earth_radius) {
            continue;
        }

        let t_max_l = ray_sphere_exit(sample_pos, sun_dir, p.atmosphere_radius);
        let segment_len_l = t_max_l / LIGHT_SAMPLES as f32;
        let mut optical_depth_light_r = 0.0_f32;
        let mut optical_depth_light_m = 0.0_f32;

        for j in 0..LIGHT_SAMPLES {
            let t_l = (j as f32 + 0.5) * segment_len_l;
            let sample_pos_l = add(sample_pos, scale(sun_dir, t_l));
            let height_l = (length(sample_pos_l) - p.earth_radius).max(0.0);
            optical_depth_light_r += (-height_l * h_r_inv).exp() * segment_len_l;
            optical_depth_light_m += (-height_l * h_m_inv).exp() * segment_len_l;
        }

        let total_r = optical_depth_r + optical_depth_light_r;
        let total_m = optical_depth_m + optical_depth_light_m;
        for c in 0..3 {
            let tau = p.rayleigh[c] * total_r + p.mie * 1.1 * total_m;
            let atten = (-tau).exp();
            sum_r[c] += atten * hr;
            sum_m[c] += atten * hm;
        }
    }

    let mu = clamp_f(dot(dir, sun_dir), -1.0, 1.0);
    let mu2 = mu * mu;
    let phase_r = 3.0 / (16.0 * PI) * (1.0 + mu2);

    let g = clamp_f(p.mie_g, -0.99, 0.99);
    let g2 = g * g;
    let hg_denom = ((2.0 + g2) * (1.0 + g2 - 2.0 * g * mu).max(1e-6).powf(1.5)).max(1e-6);
    let phase_m = 3.0 / (8.0 * PI) * ((1.0 - g2) * (1.0 + mu2)) / hg_denom;

    let intensity = p.sun_intensity.max(0.0);
    [
        ((sum_r[0] * p.rayleigh[0] * phase_r + sum_m[0] * p.mie * phase_m) * intensity).max(0.0),
        ((sum_r[1] * p.rayleigh[1] * phase_r + sum_m[1] * p.mie * phase_m) * intensity).max(0.0),
        ((sum_r[2] * p.rayleigh[2] * phase_r + sum_m[2] * p.mie * phase_m) * intensity).max(0.0),
    ]
}

/// Evaluates the direct solar disk contribution in direction `dir`.
pub fn sun_disk_radiance(p: &SkyParams, dir: [f32; 3]) -> [f32; 3] {
    let dir = normalize(dir);
    let sun_dir = normalize(p.sun_dir);
    if dot(dir, sun_dir) > 0.00465_f32.cos() {
        let s = 20.0 * p.sun_intensity.max(0.0) / 22.0;
        [s, s, s]
    } else {
        [0.0, 0.0, 0.0]
    }
}

fn sh_basis(d: [f32; 3]) -> [f32; 9] {
    let [x, y, z] = d;
    [
        0.282095,
        0.488603 * y,
        0.488603 * z,
        0.488603 * x,
        1.092548 * x * y,
        1.092548 * y * z,
        0.315392 * (3.0 * z * z - 1.0),
        1.092548 * x * z,
        0.546274 * (x * x - y * y),
    ]
}

fn band_solid_angle(it: usize, dtheta: f32, dphi: f32) -> f32 {
    let lo = it as f32 * dtheta;
    (lo.cos() - (lo + dtheta).cos()) * dphi
}

/// Projects `sky_radiance` onto 9 real L2 spherical harmonics over a fixed 16x32 midpoint grid.
pub fn sky_sh9(p: &SkyParams) -> [[f32; 3]; 9] {
    const N_THETA: usize = 16;
    const N_PHI: usize = 32;

    let dtheta = PI / N_THETA as f32;
    let dphi = 2.0 * PI / N_PHI as f32;
    let mut coeffs = [[0.0_f32; 3]; 9];

    for it in 0..N_THETA {
        let theta = (it as f32 + 0.5) * dtheta;
        let (sin_t, cos_t) = theta.sin_cos();
        let weight = band_solid_angle(it, dtheta, dphi);

        for ip in 0..N_PHI {
            let phi = (ip as f32 + 0.5) * dphi;
            let (sin_p, cos_p) = phi.sin_cos();
            let dir = [sin_t * cos_p, cos_t, sin_t * sin_p];
            let rad = sky_radiance(p, dir);
            let y = sh_basis(dir);

            for k in 0..9 {
                let w = weight * y[k];
                coeffs[k][0] += rad[0] * w;
                coeffs[k][1] += rad[1] * w;
                coeffs[k][2] += rad[2] * w;
            }
        }
    }

    coeffs
}

/// Evaluates normalized diffuse irradiance `E(n) / PI` from L2 SH coefficients, clamped `>= 0`.
pub fn eval_irradiance_sh9(sh: &[[f32; 3]; 9], n: [f32; 3]) -> [f32; 3] {
    const BAND_FACTORS: [f32; 9] = [
        PI,
        2.0 * PI / 3.0,
        2.0 * PI / 3.0,
        2.0 * PI / 3.0,
        PI / 4.0,
        PI / 4.0,
        PI / 4.0,
        PI / 4.0,
        PI / 4.0,
    ];

    let n = normalize(n);
    let y = sh_basis(n);
    let mut acc = [0.0_f32; 3];

    for k in 0..9 {
        let w = BAND_FACTORS[k] * y[k];
        acc[0] += sh[k][0] * w;
        acc[1] += sh[k][1] * w;
        acc[2] += sh[k][2] * w;
    }

    [
        (acc[0] / PI).max(0.0),
        (acc[1] / PI).max(0.0),
        (acc[2] / PI).max(0.0),
    ]
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use super::{
        band_solid_angle, eval_irradiance_sh9, normalize, ray_sphere_exit, sky_radiance, sky_sh9,
        sun_disk_radiance, SkyParams,
    };

    #[test]
    fn zenith_blue_gt_red_at_high_sun() {
        let p = SkyParams::with_sun_elevation_deg(60.0);
        let z = sky_radiance(&p, [0.0, 1.0, 0.0]);
        assert!(z[2] > z[0], "expected blue > red at zenith: {z:?}");
    }

    #[test]
    fn sunset_horizon_red_gt_blue() {
        let p = SkyParams::with_sun_elevation_deg(2.0);
        let dir = normalize([1.0, 0.02, 0.0]);
        let h = sky_radiance(&p, dir);
        assert!(h[0] > h[2], "expected red > blue near low sun horizon: {h:?}");
    }

    #[test]
    fn sky_radiance_finite_non_negative_200_dirs() {
        let p = SkyParams::default();
        for i in 0..200 {
            let t = i as f32 / 199.0;
            let phi = i as f32 * 2.399_963_2;
            let y = 1.0 - 2.0 * t;
            let r = (1.0 - y * y).max(0.0).sqrt();
            let dir = [r * phi.cos(), y, r * phi.sin()];
            let rad = sky_radiance(&p, dir);
            let disk = sun_disk_radiance(&p, dir);
            for c in 0..3 {
                assert!(rad[c].is_finite() && rad[c] >= 0.0, "bad rad: {rad:?}");
                assert!(disk[c].is_finite() && disk[c] >= 0.0, "bad disk: {disk:?}");
            }
        }
    }

    #[test]
    fn constant_sh9_returns_constant_radiance() {
        let l = [1.5_f32, 0.75, 0.25];
        let mut sh = [[0.0_f32; 3]; 9];
        sh[0] = [l[0] / 0.282095, l[1] / 0.282095, l[2] / 0.282095];
        for n in [[0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, -1.0, 0.0]] {
            let irr = eval_irradiance_sh9(&sh, n);
            for c in 0..3 {
                assert!((irr[c] - l[c]).abs() < 1e-4, "irr={irr:?}, l={l:?}");
            }
        }
    }

    #[test]
    fn deterministic_bits() {
        let p = SkyParams::with_sun_elevation_deg(35.0);
        let a = sky_sh9(&p);
        let b = sky_sh9(&p);
        for k in 0..9 {
            for c in 0..3 {
                assert_eq!(a[k][c].to_bits(), b[k][c].to_bits());
            }
        }
    }

    #[test]
    fn ray_sphere_exit_miss_is_zero() {
        assert_eq!(
            ray_sphere_exit([0.0, 7000.0, 0.0], [1.0, 0.0, 0.0], 6000.0),
            0.0
        );
    }

    #[test]
    fn sh9_weights_sum_to_sphere_area() {
        let dtheta = PI / 16.0;
        let dphi = 2.0 * PI / 32.0;
        let sum: f32 = (0..16)
            .map(|it| band_solid_angle(it, dtheta, dphi) * 32.0)
            .sum();
        assert!((sum - 4.0 * PI).abs() < 1e-4, "sum was {sum}");
    }
}


#[cfg(test)]
mod zero_environment_tests {
    #[test]
    fn explicitly_black_sky_has_no_ground_or_upper_fill() {
        use super::{sky_radiance,sky_sh9,SkyParams};
        let mut p=SkyParams::default();p.sun_intensity=0.;
        for d in [[0.,-1.,0.],[0.,1.,0.],[1.,0.,0.]] {
            assert_eq!(sky_radiance(&p,d),[0.;3]);
        }
        assert_eq!(sky_sh9(&p),[[0.;3];9]);
    }
}
