//! Height fog and water surface shading.
//!
//! Pure Rust, zero dependencies, deterministic. Z is up.

/// Exponential height fog.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fog {
    pub density: f32,
    pub height_falloff: f32,
    pub color: [f32; 3],
    /// Distance before fog starts; distances below this produce no fog.
    pub start: f32,
}

/// Analytic optical depth of exponential height fog along a ray.
///
/// Integrates `density * exp(-falloff * h)` from `eye_height` to `point_height`
/// over the ray distance reduced by `start`, then returns `1 - exp(-optical)`
/// clamped to `0..=1`.
pub fn fog_factor(f: &Fog, distance: f32, eye_height: f32, point_height: f32) -> f32 {
    if !distance.is_finite() {
        if distance > 0.0 && f.density.is_finite() && f.density > 0.0 {
            return 1.0;
        }
        return 0.0;
    }
    let d = (distance - f.start).max(0.0);
    if !d.is_finite() || d <= 0.0 {
        return 0.0;
    }
    let density = if f.density.is_finite() && f.density > 0.0 {
        f.density
    } else {
        return 0.0;
    };
    let k = if f.height_falloff.is_finite() {
        f.height_falloff
    } else {
        0.0
    };
    let h0 = if eye_height.is_finite() {
        eye_height
    } else {
        0.0
    };
    let h1 = if point_height.is_finite() {
        point_height
    } else {
        0.0
    };
    let dh = h1 - h0;
    let optical = if k > 0.0 && (k * dh.abs()) >= 1e-4 {
        // density * d * (exp(-k h0) - exp(-k h1)) / (k (h1 - h0))
        // written via expm1 to avoid cancellation for small k*dh.
        let x = k * dh;
        density * d * (-k * h0).exp() * (-(-x).exp_m1()) / x
    } else {
        let h_mid = 0.5 * (h0 + h1);
        density * (-k * h_mid).exp() * d
    };
    let factor = if optical.is_nan() || optical <= 0.0 {
        0.0
    } else if optical.is_infinite() {
        1.0
    } else {
        1.0 - (-optical).exp()
    };
    factor.clamp(0.0, 1.0)
}

/// Blend `rgb` toward the fog colour by `factor` (clamped to `0..=1`).
pub fn apply_fog(rgb: [f32; 3], f: &Fog, factor: f32) -> [f32; 3] {
    let t = if factor.is_finite() {
        factor.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut out = [0.0f32; 3];
    for ((o, &c), &fc) in out.iter_mut().zip(rgb.iter()).zip(f.color.iter()) {
        let c = if c.is_finite() { c } else { 0.0 };
        let fc = if fc.is_finite() { fc } else { 0.0 };
        *o = c + (fc - c) * t;
    }
    out
}

/// Water surface parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Water {
    pub level: f32,
    pub color: [f32; 3],
    pub opacity: f32,
    pub roughness: f32,
}

/// Shade a water surface with Schlick fresnel and a sky reflection.
///
/// Fresnel uses `F0 = 0.02` on the angle between the up axis `(0, 0, 1)` and
/// `-view_dir`. The reflected colour mixes the sky and water colour, then is
/// blended over the water colour by `opacity`. Always finite.
pub fn water_surface_color(w: &Water, view_dir: [f32; 3], sky: [f32; 3]) -> [f32; 3] {
    let len = (view_dir[0] * view_dir[0]
        + view_dir[1] * view_dir[1]
        + view_dir[2] * view_dir[2])
        .sqrt();
    let cos_theta = if len.is_finite() && len > 1e-8 {
        let nz = -view_dir[2] / len;
        if nz.is_finite() {
            nz.clamp(0.0, 1.0)
        } else {
            0.0
        }
    } else {
        // Degenerate view direction: treat as looking straight down.
        1.0
    };
    const F0: f32 = 0.02;
    let one_minus = 1.0 - cos_theta;
    let fresnel = F0 + (1.0 - F0) * one_minus.powi(5);
    let opacity = if w.opacity.is_finite() {
        w.opacity.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let mut out = [0.0f32; 3];
    for ((o, &wc), &sc) in out.iter_mut().zip(w.color.iter()).zip(sky.iter()) {
        let wc = if wc.is_finite() { wc } else { 0.0 };
        let sc = if sc.is_finite() { sc } else { 0.0 };
        let reflected = wc + (sc - wc) * fresnel;
        *o = wc + (reflected - wc) * opacity;
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn fog() -> Fog {
        Fog {
            density: 0.02,
            height_falloff: 0.15,
            color: [0.7, 0.8, 0.9],
            start: 0.0,
        }
    }

    #[test]
    fn factor_zero_at_zero_and_monotonic() {
        let f = fog();
        assert_eq!(fog_factor(&f, 0.0, 5.0, 2.0), 0.0);
        assert_eq!(fog_factor(&f, -10.0, 5.0, 2.0), 0.0);
        let mut prev = 0.0f32;
        for i in 1..=500 {
            let d = i as f32;
            let v = fog_factor(&f, d, 5.0, 2.0);
            assert!((0.0..=1.0).contains(&v));
            assert!(v >= prev, "non-monotonic at d={d}: {v} < {prev}");
            prev = v;
        }
        assert!(prev > 0.5);
        let mut f_start = f;
        f_start.start = 50.0;
        assert_eq!(fog_factor(&f_start, 40.0, 5.0, 2.0), 0.0);
        assert!(fog_factor(&f_start, 60.0, 5.0, 2.0) > 0.0);
    }

    #[test]
    fn zero_density_gives_zero() {
        let mut f = fog();
        f.density = 0.0;
        for d in [0.0, 1.0, 50.0, 1000.0] {
            assert_eq!(fog_factor(&f, d, 10.0, 0.0), 0.0);
        }
    }

    #[test]
    fn higher_eye_lowers_factor() {
        let mut f = fog();
        f.density = 0.05;
        f.height_falloff = 0.4;
        f.start = 0.0;
        let low = fog_factor(&f, 100.0, 1.0, 0.5);
        let high = fog_factor(&f, 100.0, 20.0, 0.5);
        assert!(high < low, "high eye {high} should be below low eye {low}");
        // Flat ray uses the fallback path.
        let flat = fog_factor(&f, 100.0, 3.0, 3.0);
        assert!((0.0..=1.0).contains(&flat) && flat > 0.0);
    }

    #[test]
    fn apply_fog_endpoints_and_midpoint() {
        let f = fog();
        let rgb = [0.1, 0.2, 0.3];
        assert_eq!(apply_fog(rgb, &f, 0.0), rgb);
        assert_eq!(apply_fog(rgb, &f, 1.0), f.color);
        let mid = apply_fog(rgb, &f, 0.5);
        for (i, &m) in mid.iter().enumerate() {
            let want = rgb[i] + (f.color[i] - rgb[i]) * 0.5;
            assert!((m - want).abs() < 1e-6);
        }
        assert_eq!(apply_fog(rgb, &f, -3.0), rgb);
        assert_eq!(apply_fog(rgb, &f, 9.0), f.color);
    }

    #[test]
    fn water_fresnel_grazing_brighter_than_down() {
        let w = Water {
            level: 0.0,
            color: [0.0, 0.0, 0.0],
            opacity: 1.0,
            roughness: 0.1,
        };
        let sky = [1.0, 1.0, 1.0];
        let down = water_surface_color(&w, [0.0, 0.0, -1.0], sky);
        let grazing = water_surface_color(&w, [1.0, 0.0, 0.0], sky);
        assert!(down[0] < 0.05, "straight down = {down:?}");
        assert!(grazing[0] > 0.95, "grazing = {grazing:?}");
        assert!(grazing[0] > down[0]);
        // Opacity blend extreme.
        let opaque0 = Water {
            opacity: 0.0,
            ..w
        };
        assert_eq!(water_surface_color(&opaque0, [1.0, 0.0, 0.0], sky), w.color);
    }

    #[test]
    fn water_outputs_finite_on_direction_grid() {
        let w = Water {
            level: 1.5,
            color: [0.05, 0.2, 0.25],
            opacity: 0.7,
            roughness: 0.2,
        };
        let sky = [0.5, 0.7, 0.95];
        for i in -10..=10 {
            for j in -10..=10 {
                let theta = i as f32 * 0.3;
                let phi = j as f32 * 0.3;
                let dir = [theta.sin() * phi.cos(), theta.sin() * phi.sin(), theta.cos()];
                let c = water_surface_color(&w, dir, sky);
                assert!(c.iter().all(|v| v.is_finite()));
            }
        }
        // Degenerate zero direction stays finite too.
        let c = water_surface_color(&w, [0.0, 0.0, 0.0], sky);
        assert!(c.iter().all(|v| v.is_finite()));
    }
}
