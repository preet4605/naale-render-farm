//! Participating media / volumetric fog & light-cone scattering (Step 109).

use std::f32::consts::PI;

use crate::pt::accel::{Ray, Tlas};
use crate::pt::bsdf::Rng;
use crate::pt::lights::LightSampler;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VolumeBox {
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub density: f32,
    pub anisotropy: f32,
    pub albedo: [f32; 3],
    pub emission: [f32; 3],
    pub step_size: f32,
    pub max_steps: usize,
}

impl Default for VolumeBox {
    fn default() -> Self {
        Self {
            min: [-100.0; 3],
            max: [100.0; 3],
            density: 0.0,
            anisotropy: 0.5,
            albedo: [0.85, 0.88, 0.92],
            emission: [0.0; 3],
            step_size: 0.75,
            max_steps: 64,
        }
    }
}

#[inline]
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn intersect_aabb(
    origin: [f32; 3],
    dir: [f32; 3],
    min: [f32; 3],
    max: [f32; 3],
    t_min: f32,
    t_max: f32,
) -> Option<(f32, f32)> {
    let mut t0 = t_min;
    let mut t1 = t_max;
    for i in 0..3 {
        if dir[i].abs() < 1e-12 {
            if origin[i] < min[i] || origin[i] > max[i] {
                return None;
            }
        } else {
            let inv = 1.0 / dir[i];
            let mut a = (min[i] - origin[i]) * inv;
            let mut b = (max[i] - origin[i]) * inv;
            if a > b {
                std::mem::swap(&mut a, &mut b);
            }
            t0 = t0.max(a);
            t1 = t1.min(b);
            if t0 >= t1 {
                return None;
            }
        }
    }
    if t0 < t1 {
        Some((t0, t1))
    } else {
        None
    }
}

/// Henyey-Greenstein phase function.
pub fn hg_phase(cos_theta: f32, g: f32) -> f32 {
    let g = g.clamp(-0.95, 0.95);
    let cos_theta = cos_theta.clamp(-1.0, 1.0);
    let g2 = g * g;
    let denom = (1.0 + g2 - 2.0 * g * cos_theta).max(1e-6);
    (1.0 - g2) / (4.0 * PI * denom * denom.sqrt())
}

/// Integrates volumetric emission and single-scattering along `ray` inside `vol`.
pub fn integrate_volume_ray(
    vol: &VolumeBox,
    ray: &Ray,
    t_hit: f32,
    lights: &LightSampler,
    tlas: &Tlas,
    t_ray: f32,
    rng: &mut Rng,
) -> ([f32; 3], f32) {
    if vol.density <= 0.0 || vol.max_steps == 0 || !vol.density.is_finite() {
        return ([0.0; 3], 1.0);
    }

    let max_t = if t_hit.is_finite() {
        t_hit.min(2000.0)
    } else {
        2000.0
    };
    if max_t <= 0.0 {
        return ([0.0; 3], 1.0);
    }

    let Some((t_enter, t_exit)) = intersect_aabb(ray.origin, ray.dir, vol.min, vol.max, 0.0, max_t)
    else {
        return ([0.0; 3], 1.0);
    };
    if t_enter >= t_exit {
        return ([0.0; 3], 1.0);
    }

    let n_steps = (((t_exit - t_enter) / vol.step_size.max(0.05)).ceil() as usize)
        .clamp(1, vol.max_steps);
    let dt = (t_exit - t_enter) / n_steps as f32;
    let step_tr = (-vol.density * dt).exp();

    if !lights.is_empty() {
        let t_mid = 0.5 * (t_enter + t_exit);
        let mid = [
            ray.origin[0] + ray.dir[0] * t_mid,
            ray.origin[1] + ray.dir[1] * t_mid,
            ray.origin[2] + ray.dir[2] * t_mid,
        ];
        let u_pick = rng.next_f32();
        let u_pos = rng.next_2d();
        if let Some(ls0) = lights.sample(mid, u_pick, u_pos) {
            if ls0.pdf > 1e-8 && ls0.dist.is_finite() && ls0.dist < 1e4 {
                let lp = [
                    mid[0] + ls0.wi[0] * ls0.dist,
                    mid[1] + ls0.wi[1] * ls0.dist,
                    mid[2] + ls0.wi[2] * ls0.dist,
                ];
                let to_lp = [
                    lp[0] - ray.origin[0],
                    lp[1] - ray.origin[1],
                    lp[2] - ray.origin[2],
                ];
                let delta = dot(to_lp, ray.dir);
                let perp = [
                    lp[0] - (ray.origin[0] + ray.dir[0] * delta),
                    lp[1] - (ray.origin[1] + ray.dir[1] * delta),
                    lp[2] - (ray.origin[2] + ray.dir[2] * delta),
                ];
                let d_perp = dot(perp, perp).sqrt().max(1e-3);
                let theta_a = ((t_enter - delta) / d_perp).atan();
                let theta_b = ((t_exit - delta) / d_perp).atan();
                let theta_range = theta_b - theta_a;

                if theta_range.abs() > 1e-7 {
                    let mut accum = [0.0_f32; 3];
                    let inv_n = 1.0 / n_steps as f32;

                    for i in 0..n_steps {
                        let u = (i as f32 + rng.next_f32()) * inv_n;
                        let t = (delta + d_perp * (theta_a + u * theta_range).tan())
                            .clamp(t_enter, t_exit);
                        let t_diff = t - delta;
                        let pdf_t = d_perp / (theta_range * (d_perp * d_perp + t_diff * t_diff));
                        let pos = [
                            ray.origin[0] + ray.dir[0] * t,
                            ray.origin[1] + ray.dir[1] * t,
                            ray.origin[2] + ray.dir[2] * t,
                        ];
                        let lv = [lp[0] - pos[0], lp[1] - pos[1], lp[2] - pos[2]];
                        let d_i = dot(lv, lv).sqrt().max(1e-3);
                        let wi_i = [lv[0] / d_i, lv[1] / d_i, lv[2] / d_i];

                        let shadow_ray = Ray {
                            origin: pos,
                            dir: wi_i,
                        };
                        if !tlas.occluded(&shadow_ray, 1e-3, (d_i - 1e-3).max(1e-3), t_ray) {
                            if let Some(ls_i) = lights.sample(pos, u_pick, u_pos) {
                                if ls_i.pdf > 1e-8 {
                                    let tr_t = (-vol.density * (t - t_enter)).exp();
                                    let light_tr = (-vol.density * d_i.min(80.0)).exp();
                                    let p = hg_phase(dot(ray.dir, wi_i), vol.anisotropy);
                                    let scatter = tr_t * vol.density * p * light_tr
                                        / (ls_i.pdf * pdf_t * n_steps as f32);
                                    for c in 0..3 {
                                        accum[c] += scatter * vol.albedo[c] * ls_i.radiance[c];
                                    }
                                }
                            }
                        }
                    }

                    // Keep volume emission integrated via uniform steps (independent of lights).
                    let mut em_tr = 1.0_f32;
                    for _ in 0..n_steps {
                        for c in 0..3 {
                            accum[c] += em_tr * vol.emission[c] * dt;
                        }
                        em_tr *= step_tr;
                        if em_tr < 1e-3 {
                            break;
                        }
                    }

                    let final_tr = (-vol.density * (t_exit - t_enter)).exp();
                    return (accum, final_tr);
                }
            }
        }
    }

    let mut transmittance = 1.0_f32;
    let mut accum = [0.0_f32; 3];

    for step in 0..n_steps {
        let t = t_enter + (step as f32 + rng.next_f32()) * dt;
        let pos = [
            ray.origin[0] + ray.dir[0] * t,
            ray.origin[1] + ray.dir[1] * t,
            ray.origin[2] + ray.dir[2] * t,
        ];

        for c in 0..3 {
            accum[c] += transmittance * vol.emission[c] * dt;
        }

        if !lights.is_empty() {
            if let Some(ls) = lights.sample(pos, rng.next_f32(), rng.next_2d()) {
                if ls.pdf > 1e-8 {
                    let shadow_ray = Ray {
                        origin: pos,
                        dir: ls.wi,
                    };
                    if !tlas.occluded(&shadow_ray, 1e-3, (ls.dist - 1e-3).max(1e-3), t_ray) {
                        let light_tr = (-vol.density * ls.dist.min(80.0)).exp();
                        let p = hg_phase(dot(ray.dir, ls.wi), vol.anisotropy);
                        let scatter = transmittance * vol.density * dt * p * light_tr / ls.pdf;
                        for c in 0..3 {
                            accum[c] += scatter * vol.albedo[c] * ls.radiance[c];
                        }
                    }
                }
            }
        }

        transmittance *= step_tr;
        if transmittance < 1e-3 {
            break;
        }
    }

    (accum, transmittance)
}

/// Heterogeneous 3D procedural fBM volume (clouds, smoke, nebula, atmosphere).
#[derive(Debug, Clone, PartialEq)]
pub struct NoiseVolume {
    pub min: [f32; 3],
    pub max: [f32; 3],
    /// When true, uses an inscribed ellipsoid/sphere inside `[min, max]` with soft radial edge falloff.
    pub is_sphere: bool,
    pub density: f32,
    pub noise_scale: f32,
    pub octaves: u32,
    /// Remaps fBM `[0,1]` via `((n - coverage) / (1 - coverage)).max(0)`; 0.0 = filled, 0.5 = patchy clouds.
    pub coverage: f32,
    pub height_falloff: f32,
    pub anisotropy: f32,
    pub albedo: [f32; 3],
    pub emission: [f32; 3],
    pub step_size: f32,
    pub max_steps: usize,
    pub seed: u32,
}

impl Default for NoiseVolume {
    fn default() -> Self {
        Self {
            min: [-10.0; 3],
            max: [10.0; 3],
            is_sphere: false,
            density: 0.4,
            noise_scale: 0.35,
            octaves: 4,
            coverage: 0.38,
            height_falloff: 0.0,
            anisotropy: 0.55,
            albedo: [0.92, 0.94, 0.97],
            emission: [0.0; 3],
            step_size: 0.35,
            max_steps: 48,
            seed: 1,
        }
    }
}

#[inline]
fn smoothstep_vol(e0: f32, e1: f32, x: f32) -> f32 {
    let d = e1 - e0;
    if !d.is_finite() || d.abs() < 1e-8 {
        return if x >= e1 { 1.0 } else { 0.0 };
    }
    let t = ((x - e0) / d).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn hash3_vol(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x as u32)
        .wrapping_mul(0x9E37_79B1)
        .wrapping_add((y as u32).wrapping_mul(0x85EB_CA77))
        .wrapping_add((z as u32).wrapping_mul(0xC2B2_AE3D))
        .wrapping_add(seed.wrapping_mul(0x27D4_EB2F));
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    ((h >> 8) as f32) * (1.0 / 16_777_216.0)
}

fn value_noise3_vol(p: [f32; 3], seed: u32) -> f32 {
    if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
        return 0.5;
    }
    let fx0 = p[0].floor();
    let fy0 = p[1].floor();
    let fz0 = p[2].floor();
    let ix = fx0 as i32;
    let iy = fy0 as i32;
    let iz = fz0 as i32;
    let tx = p[0] - fx0;
    let ty = p[1] - fy0;
    let tz = p[2] - fz0;
    let ux = tx * tx * (3.0 - 2.0 * tx);
    let uy = ty * ty * (3.0 - 2.0 * ty);
    let uz = tz * tz * (3.0 - 2.0 * tz);
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;

    let c000 = hash3_vol(ix, iy, iz, seed);
    let c100 = hash3_vol(ix.wrapping_add(1), iy, iz, seed);
    let c010 = hash3_vol(ix, iy.wrapping_add(1), iz, seed);
    let c110 = hash3_vol(ix.wrapping_add(1), iy.wrapping_add(1), iz, seed);
    let c001 = hash3_vol(ix, iy, iz.wrapping_add(1), seed);
    let c101 = hash3_vol(ix.wrapping_add(1), iy, iz.wrapping_add(1), seed);
    let c011 = hash3_vol(ix, iy.wrapping_add(1), iz.wrapping_add(1), seed);
    let c111 = hash3_vol(ix.wrapping_add(1), iy.wrapping_add(1), iz.wrapping_add(1), seed);

    let x00 = lerp(c000, c100, ux);
    let x10 = lerp(c010, c110, ux);
    let x01 = lerp(c001, c101, ux);
    let x11 = lerp(c011, c111, ux);
    lerp(lerp(x00, x10, uy), lerp(x01, x11, uy), uz).clamp(0.0, 1.0)
}

/// Deterministic 3D fBM noise in `[0.0, 1.0]` for heterogeneous volumes.
pub fn fbm3_vol(p: [f32; 3], octaves: u32, seed: u32) -> f32 {
    if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
        return 0.5;
    }
    let oct = octaves.clamp(1, 6);
    let mut sum = 0.0_f32;
    let mut amp = 0.5_f32;
    let mut norm = 0.0_f32;
    let mut freq = 1.0_f32;
    for i in 0..oct {
        let q = [p[0] * freq, p[1] * freq, p[2] * freq];
        sum += amp * value_noise3_vol(q, seed.wrapping_add(i.wrapping_mul(1013)));
        norm += amp;
        freq *= 2.02;
        amp *= 0.5;
    }
    if norm > 0.0 {
        (sum / norm).clamp(0.0, 1.0)
    } else {
        0.5
    }
}

/// Evaluates heterogeneous fBM volume density at world position `p`.
pub fn eval_noise_density(vol: &NoiseVolume, p: [f32; 3]) -> f32 {
    if vol.density <= 0.0 || !vol.density.is_finite() {
        return 0.0;
    }

    let edge_w = if vol.is_sphere {
        let cx = 0.5 * (vol.min[0] + vol.max[0]);
        let cy = 0.5 * (vol.min[1] + vol.max[1]);
        let cz = 0.5 * (vol.min[2] + vol.max[2]);
        let hx = (0.5 * (vol.max[0] - vol.min[0])).max(1e-4);
        let hy = (0.5 * (vol.max[1] - vol.min[1])).max(1e-4);
        let hz = (0.5 * (vol.max[2] - vol.min[2])).max(1e-4);
        let dx = (p[0] - cx) / hx;
        let dy = (p[1] - cy) / hy;
        let dz = (p[2] - cz) / hz;
        let r = (dx * dx + dy * dy + dz * dz).sqrt();
        if r >= 1.0 {
            return 0.0;
        }
        smoothstep_vol(1.0, 0.72, r)
    } else {
        let mut w = 1.0_f32;
        for i in 0..3 {
            if p[i] <= vol.min[i] || p[i] >= vol.max[i] {
                return 0.0;
            }
            let half = (0.5 * (vol.max[i] - vol.min[i])).max(1e-4);
            let fade = (half * 0.1).max(1e-4);
            let dist_edge = (p[i] - vol.min[i]).min(vol.max[i] - p[i]);
            w *= smoothstep_vol(0.0, fade, dist_edge);
        }
        w
    };

    let scale = vol.noise_scale.max(0.0);
    let n = fbm3_vol(
        [p[0] * scale, p[1] * scale, p[2] * scale],
        vol.octaves.clamp(1, 6),
        vol.seed,
    );
    let cov = vol.coverage.clamp(0.0, 0.95);
    let shaped = ((n - cov) / (1.0 - cov).max(1e-4)).clamp(0.0, 1.0);
    let height_w = if vol.height_falloff > 0.0 {
        (-vol.height_falloff * (p[1] - vol.min[1]).max(0.0)).exp()
    } else {
        1.0
    };

    vol.density.max(0.0) * edge_w * shaped * height_w
}

/// Integrates heterogeneous fBM volume emission and single-scattering along `ray`.
pub fn integrate_noise_volume_ray(
    vol: &NoiseVolume,
    ray: &Ray,
    t_hit: f32,
    lights: &LightSampler,
    tlas: &Tlas,
    t_ray: f32,
    rng: &mut Rng,
) -> ([f32; 3], f32) {
    if vol.density <= 0.0 || !vol.density.is_finite() || vol.max_steps == 0 {
        return ([0.0; 3], 1.0);
    }

    let max_t = if t_hit.is_finite() {
        t_hit.min(2000.0)
    } else {
        2000.0
    };
    if max_t <= 0.0 {
        return ([0.0; 3], 1.0);
    }

    let Some((t_enter, t_exit)) = intersect_aabb(ray.origin, ray.dir, vol.min, vol.max, 0.0, max_t)
    else {
        return ([0.0; 3], 1.0);
    };
    let span = t_exit - t_enter;
    if span <= 1e-6 {
        return ([0.0; 3], 1.0);
    }

    let steps = ((span / vol.step_size.max(0.02)).ceil() as usize)
        .clamp(4, vol.max_steps.clamp(4, 128));
    let dt = span / steps as f32;
    let t0 = t_enter + rng.next_f32() * dt;

    let mut inscatter = [0.0_f32; 3];
    let mut transmittance = 1.0_f32;

    for i in 0..steps {
        let t = t0 + i as f32 * dt;
        if t >= t_exit {
            break;
        }
        let pos = [
            ray.origin[0] + ray.dir[0] * t,
            ray.origin[1] + ray.dir[1] * t,
            ray.origin[2] + ray.dir[2] * t,
        ];
        let sigma_t = eval_noise_density(vol, pos);
        if sigma_t <= 1e-5 {
            continue;
        }

        let step_tr = (-sigma_t * dt).exp();
        let scatter_weight = 1.0 - step_tr;

        for c in 0..3 {
            inscatter[c] += transmittance * scatter_weight * vol.emission[c];
        }

        if !lights.is_empty() {
            if let Some(ls) = lights.sample(pos, rng.next_f32(), rng.next_2d()) {
                if ls.pdf > 1e-8 {
                    let shadow_ray = Ray {
                        origin: pos,
                        dir: ls.wi,
                    };
                    if !tlas.occluded(&shadow_ray, 1e-3, (ls.dist - 1e-3).max(1e-3), t_ray) {
                        let shadow_dist = ls.dist.min(span * 0.6);
                        let s_dt = shadow_dist / 4.0;
                        let mut shadow_tau = 0.0_f32;
                        if s_dt > 1e-5 {
                            for s_i in 1..=4 {
                                let st = s_i as f32 * s_dt;
                                let sp = [
                                    pos[0] + ls.wi[0] * st,
                                    pos[1] + ls.wi[1] * st,
                                    pos[2] + ls.wi[2] * st,
                                ];
                                shadow_tau += eval_noise_density(vol, sp) * s_dt;
                            }
                        }
                        let shadow_tr = (-shadow_tau).exp();
                        let cos_theta = dot(ray.dir, ls.wi);
                        let phase = 0.7 * hg_phase(cos_theta, vol.anisotropy)
                            + 0.3 * hg_phase(cos_theta, -0.3 * vol.anisotropy)
                            + 0.06;
                        let coeff = transmittance * scatter_weight * shadow_tr * phase
                            / ls.pdf.max(1e-6);
                        for c in 0..3 {
                            inscatter[c] += coeff * vol.albedo[c] * ls.radiance[c];
                        }
                    }
                }
            }
        }

        transmittance *= step_tr;
        if transmittance < 0.01 {
            transmittance = 0.0;
            break;
        }
    }

    (inscatter, transmittance)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pt::lights::PtLight;

    #[test]
    fn hg_phase_peaks_forward_for_positive_g() {
        let forward = hg_phase(1.0, 0.7);
        let side = hg_phase(0.0, 0.7);
        let backward = hg_phase(-1.0, 0.7);

        assert!(forward > side, "expected forward ({forward}) > side ({side})");
        assert!(side > backward, "expected side ({side}) > backward ({backward})");

        let iso_a = hg_phase(0.4, 0.0);
        let iso_b = hg_phase(-0.8, 0.0);
        let expected_iso = 1.0 / (4.0 * PI);
        assert!((iso_a - expected_iso).abs() < 1e-5);
        assert!((iso_b - expected_iso).abs() < 1e-5);
    }

    #[test]
    fn volume_box_attenuates_and_scatters_spotlight_cone() {
        let vol = VolumeBox {
            min: [-5.0, -5.0, -5.0],
            max: [5.0, 5.0, 5.0],
            density: 0.25,
            anisotropy: 0.6,
            albedo: [0.9, 0.9, 0.9],
            emission: [0.0; 3],
            step_size: 0.5,
            max_steps: 32,
        };

        let spot = PtLight::Spot {
            pos: [0.0, 4.0, 0.0],
            dir: [0.0, -1.0, 0.0],
            color: [1.0, 0.95, 0.85],
            intensity: 150.0,
            inner_cos: 0.92,
            outer_cos: 0.75,
            radius: 0.0,
        };
        let lights = LightSampler::build(vec![spot]);
        let tlas = Tlas::build(Vec::new(), Vec::new());
        let ray = Ray {
            origin: [0.0, 0.0, -10.0],
            dir: [0.0, 0.0, 1.0],
        };
        let mut rng = Rng::seed(1, 0, 0);

        let (radiance, tr) = integrate_volume_ray(&vol, &ray, 50.0, &lights, &tlas, 0.0, &mut rng);

        assert!(tr < 1.0, "expected transmittance < 1.0, got {tr}");
        assert!(tr > 0.0, "expected transmittance > 0.0, got {tr}");
        assert!(
            radiance[0] > 0.0 && radiance[1] > 0.0 && radiance[2] > 0.0,
            "expected positive scattered radiance, got {radiance:?}"
        );
    }

    #[test]
    fn volume_emission_glows_without_lights() {
        let vol = VolumeBox {
            min: [-2.0, -2.0, -2.0],
            max: [2.0, 2.0, 2.0],
            density: 0.2,
            anisotropy: 0.0,
            albedo: [0.8; 3],
            emission: [0.5, 0.25, 0.1],
            step_size: 0.5,
            max_steps: 16,
        };

        let lights = LightSampler::build(Vec::new());
        let tlas = Tlas::build(Vec::new(), Vec::new());
        let ray = Ray {
            origin: [0.0, 0.0, -5.0],
            dir: [0.0, 0.0, 1.0],
        };
        let mut rng = Rng::seed(7, 0, 0);

        let (radiance, tr) = integrate_volume_ray(&vol, &ray, 20.0, &lights, &tlas, 0.0, &mut rng);

        assert!(tr < 1.0, "expected transmittance < 1.0, got {tr}");
        assert!(
            radiance[0] > radiance[1] && radiance[1] > radiance[2] && radiance[2] > 0.0,
            "expected glowing emission proportional to vol.emission, got {radiance:?}"
        );
    }

    #[test]
    fn equiangular_matches_uniform_march_mean() {
        let vol = VolumeBox {
            min: [-5.0, -5.0, -5.0],
            max: [5.0, 5.0, 5.0],
            density: 0.15,
            anisotropy: 0.4,
            albedo: [0.9, 0.85, 0.8],
            emission: [0.0; 3],
            step_size: 0.5,
            max_steps: 32,
        };
        let point = PtLight::Point {
            pos: [0.5, 0.6, 0.2],
            color: [1.0, 0.9, 0.75],
            intensity: 80.0,
            radius: 0.0,
        };
        let lights = LightSampler::build(vec![point]);
        let tlas = Tlas::build(Vec::new(), Vec::new());
        let ray = Ray {
            origin: [0.0, 0.0, -10.0],
            dir: [0.0, 0.0, 1.0],
        };

        // 4096-step uniform reference.
        let (t_enter, t_exit) =
            intersect_aabb(ray.origin, ray.dir, vol.min, vol.max, 0.0, 200.0).unwrap();
        let ref_steps = 4096_usize;
        let dt = (t_exit - t_enter) / ref_steps as f32;
        let mut ref_rad = [0.0_f32; 3];
        for i in 0..ref_steps {
            let t = t_enter + (i as f32 + 0.5) * dt;
            let pos = [
                ray.origin[0] + ray.dir[0] * t,
                ray.origin[1] + ray.dir[1] * t,
                ray.origin[2] + ray.dir[2] * t,
            ];
            let ls = lights.sample(pos, 0.5, [0.5, 0.5]).unwrap();
            let tr_t = (-vol.density * (t - t_enter)).exp();
            let light_tr = (-vol.density * ls.dist.min(80.0)).exp();
            let p = hg_phase(dot(ray.dir, ls.wi), vol.anisotropy);
            let scatter = tr_t * vol.density * dt * p * light_tr / ls.pdf;
            for c in 0..3 {
                ref_rad[c] += scatter * vol.albedo[c] * ls.radiance[c];
            }
        }

        let n_seeds = 256_u32;
        let mut mean_rad = [0.0_f32; 3];
        for seed in 0..n_seeds {
            let mut rng = Rng::seed(seed, 0, 12345);
            let (rad, _) = integrate_volume_ray(&vol, &ray, 50.0, &lights, &tlas, 0.0, &mut rng);
            for c in 0..3 {
                mean_rad[c] += rad[c];
            }
        }
        for c in 0..3 {
            mean_rad[c] /= n_seeds as f32;
            let rel_err = (mean_rad[c] - ref_rad[c]).abs() / ref_rad[c].max(1e-6);
            assert!(
                rel_err < 0.12,
                "channel {c} rel_err={rel_err:.4} (equi={:?}, ref={:?})",
                mean_rad,
                ref_rad
            );
        }
    }

    #[test]
    fn equiangular_spot_cone_not_frozen_at_midpoint() {
        let vol = VolumeBox {
            min: [-10.0, -5.0, -5.0],
            max: [10.0, 5.0, 5.0],
            density: 0.15,
            anisotropy: 0.4,
            albedo: [0.9, 0.85, 0.8],
            emission: [0.0; 3],
            step_size: 0.5,
            max_steps: 32,
        };
        let spot = PtLight::Spot {
            pos: [-8.0, 2.0, 0.0],
            dir: [0.0, -1.0, 0.0],
            color: [1.0, 1.0, 1.0],
            intensity: 200.0,
            inner_cos: 0.99,
            outer_cos: 0.95,
            radius: 0.0,
        };
        let lights = LightSampler::build(vec![spot]);
        let tlas = Tlas::build(Vec::new(), Vec::new());
        let ray = Ray {
            origin: [-15.0, 0.0, 0.0],
            dir: [1.0, 0.0, 0.0],
        };

        let n_seeds = 64_u32;
        let mut sum_lum = 0.0_f32;
        for i in 0..n_seeds {
            let mut rng = Rng::seed(i, 0, 0);
            let (rad, _) = integrate_volume_ray(&vol, &ray, 50.0, &lights, &tlas, 0.0, &mut rng);
            assert!(
                rad[0].is_finite() && rad[1].is_finite() && rad[2].is_finite(),
                "non-finite in-scatter for seed {i}: {rad:?}"
            );
            let lum = 0.2126 * rad[0] + 0.7152 * rad[1] + 0.0722 * rad[2];
            sum_lum += lum;
        }
        let mean_lum = sum_lum / n_seeds as f32;
        assert!(
            mean_lum > 1e-4,
            "expected mean luminance > 1e-4 for spot cone missing midpoint, got {mean_lum}"
        );
    }

    #[test]
    fn noise_volume_sphere_density_and_inscatter() {
        let vol = NoiseVolume {
            min: [-4.0, -4.0, -4.0],
            max: [4.0, 4.0, 4.0],
            is_sphere: true,
            density: 0.8,
            noise_scale: 0.4,
            octaves: 3,
            coverage: 0.0,
            height_falloff: 0.0,
            anisotropy: 0.5,
            albedo: [0.9, 0.92, 0.95],
            emission: [0.0; 3],
            step_size: 0.25,
            max_steps: 48,
            seed: 42,
        };

        // Outside the inscribed sphere must be zero density.
        assert_eq!(eval_noise_density(&vol, [3.5, 3.5, 3.5]), 0.0);
        assert_eq!(eval_noise_density(&vol, [4.5, 0.0, 0.0]), 0.0);
        // Inside the sphere with coverage=0.0 must be positive.
        assert!(eval_noise_density(&vol, [0.0, 0.0, 0.0]) > 0.0);

        let point = PtLight::Point {
            pos: [0.0, 6.0, 0.0],
            color: [1.0, 0.95, 0.85],
            intensity: 200.0,
            radius: 0.0,
        };
        let lights = LightSampler::build(vec![point]);
        let tlas = Tlas::build(Vec::new(), Vec::new());
        let ray = Ray {
            origin: [0.0, 0.0, -10.0],
            dir: [0.0, 0.0, 1.0],
        };
        let mut rng = Rng::seed(3, 0, 0);

        let (rad, tr) = integrate_noise_volume_ray(&vol, &ray, 50.0, &lights, &tlas, 0.0, &mut rng);
        assert!(tr < 1.0 && tr >= 0.0, "expected attenuated transmittance, got {tr}");
        assert!(
            rad[0] > 0.0 && rad[1] > 0.0 && rad[2] > 0.0,
            "expected positive scattered radiance, got {rad:?}"
        );
    }
}
