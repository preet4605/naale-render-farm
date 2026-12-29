//! Four camera-matched procedural effects for Episode 3 (world metres, Z up):
//! `atmos`, `beam`, `shock`, `burst`.
//!
//! Pure functions of time `ft` (seconds, derived from `time / 24.0`, may be fractional)
//! with zero cross-frame state, so single-frame renders and motion-blur sub-frames match.
//! Everything behind the camera (`depth < 0.05` m) is clipped.

use crate::effects::{
    cam_basis, fbm2, noise2, premul_to_straight_rgba, project_point, render_rows, seg_dist,
    CamRow, Params,
};
use crate::m::*;
use std::f32::consts::TAU;

const NEAR_CLIP: f32 = 0.05;

#[inline(always)]
fn hash_u(n: u32) -> f32 {
    let mut h = n.wrapping_mul(0x8da6b343);
    h = (h ^ (h >> 13)).wrapping_mul(0x5bd1e995);
    h ^= h >> 15;
    h = h.wrapping_mul(0x27d4eb2d);
    h ^= h >> 14;
    (h & 0x00ff_ffff) as f32 / 16_777_216.0
}

#[inline(always)]
fn wrap_range(x: f32, lo: f32, hi: f32) -> f32 {
    let span = hi - lo;
    let mut r = (x - lo) % span;
    if r < 0.0 {
        r += span;
    }
    lo + r
}

/// Closest point distance between a camera ray `eye + d * t (t >= NEAR_CLIP)` and a 3D segment `a..b`.
/// Returns `(dist, t_ray, u_seg)` where `u_seg` is in `[0, 1]`.
#[inline(always)]
fn ray_seg_closest(eye: V, d: V, a: V, b: V) -> (f32, f32, f32) {
    let ab = b - a;
    let ao = eye - a;
    let ab_ab = ab.dot(ab);
    if ab_ab < 1e-8 {
        let t = (a - eye).dot(d).max(NEAR_CLIP);
        let dist = ((eye + d * t) - a).len();
        return (dist, t, 0.0);
    }
    let d_ab = d.dot(ab);
    let d_ao = d.dot(ao);
    let ab_ao = ab.dot(ao);
    let denom = ab_ab - d_ab * d_ab;
    let (mut t, mut u) = if denom.abs() > 1e-6 {
        let u0 = (ab_ao - d_ab * d_ao) / denom;
        let u_clamped = sat(u0);
        let t0 = d_ab * u_clamped - d_ao;
        (t0, u_clamped)
    } else {
        let t0 = (-d_ao).max(NEAR_CLIP);
        let u0 = sat((eye + d * t0 - a).dot(ab) / ab_ab);
        (t0, u0)
    };
    if t < NEAR_CLIP {
        t = NEAR_CLIP;
        u = sat((eye + d * t - a).dot(ab) / ab_ab);
    }
    let p_ray = eye + d * t;
    let p_seg = a + ab * u;
    ((p_ray - p_seg).len(), t, u)
}

/// Clip a world segment `a..b` against camera near plane `z >= NEAR_CLIP`.
#[inline(always)]
fn clip_segment_near(a: V, b: V, eye: V, f: V) -> Option<(V, V)> {
    let za = (a - eye).dot(f);
    let zb = (b - eye).dot(f);
    if za < NEAR_CLIP && zb < NEAR_CLIP {
        return None;
    }
    if za >= NEAR_CLIP && zb >= NEAR_CLIP {
        return Some((a, b));
    }
    let t = ((NEAR_CLIP - za) / (zb - za)).clamp(0.0, 1.0);
    let mid = mixv(a, b, t);
    if za < NEAR_CLIP {
        Some((mid, b))
    } else {
        Some((a, mid))
    }
}

/// 2D particle projected onto pixel space for fast per-row culling.
#[derive(Clone, Copy)]
struct ScreenDisc {
    sx: f32,
    sy: f32,
    rad: f32,
    alpha: f32,
    col: V,
    bokeh: bool,
}

#[derive(Clone, Copy)]
struct ScreenStreak {
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    rad: f32,
    alpha: f32,
    col: V,
}

// =============================================================================
// 1. ATMOS (light shafts, dust motes, embers, floor haze, falling dust)
// =============================================================================

pub(crate) fn render_atmos(
    cam: &CamRow,
    wd: usize,
    ht: usize,
    ft: f32,
    frame: f32,
    params: &Params,
) -> Vec<u8> {
    let shafts_amt = sat(params.scalar("shafts", 0.6, frame));
    let motes_amt = sat(params.scalar("motes", 0.7, frame));
    let embers_amt = sat(params.scalar("embers", 0.6, frame));
    let haze_amt = sat(params.scalar("haze", 0.25, frame));
    let falling_amt = sat(params.scalar("falling", 0.0, frame));
    let seed = params.scalar("seed", 1.0, frame);
    let sd = (seed * 97.0) as i32;

    if shafts_amt <= 0.001
        && motes_amt <= 0.001
        && embers_amt <= 0.001
        && haze_amt <= 0.001
        && falling_amt <= 0.001
    {
        return vec![0u8; wd * ht * 4];
    }

    let (f, r, u, th) = cam_basis(cam);
    let asp = wd as f32 / ht as f32;
    let px_scale = (ht as f32 * 0.5) / th;

    // 4 slanted light shafts: feet at exact spec positions, tops at z=14 leaning 18 deg to +X
    let lean_tan = 18.0_f32.to_radians().tan();
    let feet = [
        v(-4.5, 5.5, 0.0),
        v(0.8, 7.5, 0.0),
        v(5.2, 5.0, 0.0),
        v(-7.0, 1.5, 0.0),
    ];
    let shaft_col = v(0.55, 0.75, 1.0);
    let shaft_top_z = 14.0_f32;
    let shaft_dir = v(lean_tan, 0.0, 1.0).norm(); // points up along the slanted cone

    // Precompute 700 dust motes in box x,y in [-9,9], z in [0,6], radius 8-18 mm, alpha <= 0.6
    // Plus 14 explicit near-lens bokeh discs within 1.5 m of the lens (12-40 px at 540 width, alpha <= 0.12)
    let w_scale = wd as f32 / 540.0;
    let mut discs: Vec<ScreenDisc> = Vec::new();
    if motes_amt > 0.001 {
        discs.reserve(714);
        for i in 0..700u32 {
            let b = i.wrapping_mul(11).wrapping_add((sd.max(0) as u32).wrapping_mul(31));
            let x0 = mix(-9.0, 9.0, hash_u(b + 1));
            let y0 = mix(-9.0, 9.0, hash_u(b + 2));
            let z0 = mix(0.0, 6.0, hash_u(b + 3));
            let spd = mix(0.05, 0.15, hash_u(b + 4));
            let az = hash_u(b + 5) * TAU;
            let vx = az.cos() * spd;
            let vy = az.sin() * spd * 0.8;
            let vz = mix(-0.04, 0.06, hash_u(b + 6));
            let wx = wrap_range(x0 + vx * ft + 0.18 * (ft * 0.45 + hash_u(b + 7) * TAU).sin(), -9.0, 9.0);
            let wy = wrap_range(y0 + vy * ft + 0.15 * (ft * 0.35 + hash_u(b + 8) * TAU).cos(), -9.0, 9.0);
            let wz = wrap_range(z0 + vz * ft, 0.0, 6.0);
            let p = v(wx, wy, wz);
            let (sx, sy, z) = project_point(p, cam.eye, f, r, u, th, asp, wd, ht);
            if z < NEAR_CLIP || z > 32.0 {
                continue;
            }
            let world_r = mix(0.008, 0.018, hash_u(b + 9));
            let twinkle = 0.65 + 0.35 * (ft * mix(0.8, 2.1, hash_u(b + 10)) + hash_u(b + 11) * TAU).sin();
            let near_bokeh = z < 1.5;
            let (rad, alpha) = if near_bokeh {
                let rr = mix(12.0, 40.0, hash_u(b + 14)) * w_scale;
                let aa = mix(0.05, 0.12, hash_u(b + 15)) * twinkle * motes_amt;
                (rr, aa.min(0.12))
            } else {
                let rr = ((world_r / z) * px_scale).max(1.4 * w_scale);
                let dist_fade = ss(28.0, 5.0, z);
                let aa = (mix(0.28, 0.60, hash_u(b + 12)) * twinkle * dist_fade * motes_amt).min(0.60);
                (rr, aa)
            };
            if sx + rad < 0.0 || sx - rad > wd as f32 || sy + rad < 0.0 || sy - rad > ht as f32 {
                continue;
            }
            let tint = mixv(v(0.76, 0.86, 1.0), v(1.0, 0.94, 0.86), hash_u(b + 13) * 0.45);
            discs.push(ScreenDisc {
                sx,
                sy,
                rad,
                alpha,
                col: tint,
                bokeh: near_bokeh,
            });
        }

        // 14 guaranteed near-lens bokeh motes within 1.5 m of the camera
        for i in 0..14u32 {
            let b = i
                .wrapping_mul(29)
                .wrapping_add((sd.max(0) as u32).wrapping_mul(73))
                .wrapping_add(9000);
            let z = mix(0.45, 1.42, hash_u(b + 1));
            let drift_x = 0.18 * (ft * mix(0.35, 0.75, hash_u(b + 2)) + hash_u(b + 3) * TAU).sin();
            let drift_y = 0.14 * (ft * mix(0.28, 0.65, hash_u(b + 4)) + hash_u(b + 5) * TAU).cos();
            let nx = mix(-0.88, 0.88, hash_u(b + 6)) + drift_x * 0.35;
            let ny = mix(-0.88, 0.88, hash_u(b + 7)) + drift_y * 0.35;
            let sx = (nx * 0.5 + 0.5) * wd as f32;
            let sy = (ny * 0.5 + 0.5) * ht as f32;
            let rr = mix(12.0, 40.0, hash_u(b + 8)) * w_scale;
            let twinkle = 0.72 + 0.28 * (ft * mix(0.7, 1.5, hash_u(b + 9)) + hash_u(b + 10) * TAU).sin();
            let alpha = (mix(0.05, 0.12, hash_u(b + 11)) * twinkle * motes_amt).min(0.12);
            if z >= NEAR_CLIP
                && z <= 1.5
                && sx + rr >= 0.0
                && sx - rr <= wd as f32
                && sy + rr >= 0.0
                && sy - rr <= ht as f32
            {
                let tint = mixv(v(0.78, 0.88, 1.0), v(1.0, 0.93, 0.82), hash_u(b + 12) * 0.5);
                discs.push(ScreenDisc {
                    sx,
                    sy,
                    rad: rr,
                    alpha,
                    col: tint,
                    bokeh: true,
                });
            }
        }
    }

    // Extra falling dust grains from ceiling (when falling > 0)
    let mut streaks: Vec<ScreenStreak> = Vec::new();
    if falling_amt > 0.001 {
        let count = 140u32;
        for i in 0..count {
            let b = i
                .wrapping_mul(17)
                .wrapping_add((sd.max(0) as u32).wrapping_mul(101))
                .wrapping_add(5000);
            let x0 = mix(-9.0, 9.0, hash_u(b + 1));
            let y0 = mix(-9.0, 9.0, hash_u(b + 2));
            let z0 = mix(0.0, 10.0, hash_u(b + 3));
            let fall_spd = mix(0.85, 1.65, hash_u(b + 4));
            let sway_ph = hash_u(b + 5) * TAU;
            let px = wrap_range(x0 + (ft * 0.9 + sway_ph).sin() * 0.14, -9.0, 9.0);
            let py = wrap_range(y0 + (ft * 0.7 + sway_ph).cos() * 0.12, -9.0, 9.0);
            let pz = wrap_range(z0 - fall_spd * ft, 0.0, 10.0);
            let p_now = v(px, py, pz);
            let dt = 1.0 / 24.0;
            let p_prev = v(px, py, pz + fall_spd * dt * 1.15);
            let Some((ca, cb)) = clip_segment_near(p_prev, p_now, cam.eye, f) else {
                continue;
            };
            let (ax, ay, za) = project_point(ca, cam.eye, f, r, u, th, asp, wd, ht);
            let (bx, by, zb) = project_point(cb, cam.eye, f, r, u, th, asp, wd, ht);
            let z = 0.5 * (za + zb);
            let rad = ((0.007 / z.max(0.2)) * px_scale).clamp(0.9, 3.2);
            let margin = rad + 2.0;
            if ax.max(bx) < -margin
                || ax.min(bx) > wd as f32 + margin
                || ay.max(by) < -margin
                || ay.min(by) > ht as f32 + margin
            {
                continue;
            }
            let aa = mix(0.18, 0.42, hash_u(b + 6)) * ss(26.0, 4.0, z) * falling_amt;
            streaks.push(ScreenStreak {
                ax,
                ay,
                bx,
                by,
                rad,
                alpha: aa,
                col: v(0.80, 0.88, 1.0),
            });
        }
    }

    // Precompute 260 rising orange embers (1.0, 0.42, 0.10), streak length 2-9 px at 540 width, brighter core
    if embers_amt > 0.001 {
        let ember_col = v(1.0, 0.42, 0.10);
        for i in 0..260u32 {
            let b = i
                .wrapping_mul(19)
                .wrapping_add((sd.max(0) as u32).wrapping_mul(53))
                .wrapping_add(12000);
            let x0 = mix(-7.5, 7.5, hash_u(b + 1));
            let y0 = mix(-2.0, 10.0, hash_u(b + 2));
            let z0 = mix(0.0, 6.5, hash_u(b + 3));
            let rise = mix(0.45, 1.05, hash_u(b + 4));
            let sway_amp = mix(0.12, 0.42, hash_u(b + 5));
            let sway_freq = mix(1.0, 2.4, hash_u(b + 6));
            let ph = hash_u(b + 7) * TAU;
            let pos_at = |t: f32| {
                let wx = wrap_range(x0 + (t * sway_freq + ph).sin() * sway_amp, -7.5, 7.5);
                let wy = wrap_range(y0 + (t * sway_freq * 0.7 + ph * 1.3).cos() * sway_amp * 0.6, -2.0, 10.0);
                let wz = wrap_range(z0 + rise * t, 0.0, 6.5);
                v(wx, wy, wz)
            };
            let p_now = pos_at(ft);
            let p_prev = pos_at(ft - 0.045);
            // Avoid wrap jump streaks
            if (p_now - p_prev).len() > 0.45 {
                continue;
            }
            let Some((ca, cb)) = clip_segment_near(p_prev, p_now, cam.eye, f) else {
                continue;
            };
            let (mut ax, mut ay, za) = project_point(ca, cam.eye, f, r, u, th, asp, wd, ht);
            let (bx, by, zb) = project_point(cb, cam.eye, f, r, u, th, asp, wd, ht);
            let dx = ax - bx;
            let dy = ay - by;
            let cur_len = (dx * dx + dy * dy).sqrt();
            let min_len = 2.0 * w_scale;
            let max_len = 9.0 * w_scale;
            let target_len = cur_len.clamp(min_len, max_len);
            if cur_len > 1e-4 {
                let sc = target_len / cur_len;
                ax = bx + dx * sc;
                ay = by + dy * sc;
            } else {
                ay = by + min_len;
            }
            let z = 0.5 * (za + zb);
            let rad = ((mix(0.008, 0.016, hash_u(b + 8)) / z.max(0.25)) * px_scale).clamp(1.1 * w_scale, 3.8 * w_scale);
            let margin = rad + 3.0;
            if ax.max(bx) < -margin
                || ax.min(bx) > wd as f32 + margin
                || ay.max(by) < -margin
                || ay.min(by) > ht as f32 + margin
            {
                continue;
            }
            let flicker = 0.60 + 0.40 * (ft * mix(5.0, 12.0, hash_u(b + 9)) + ph).sin();
            let hot = mixv(ember_col, v(1.0, 0.90, 0.60), 0.35 + hash_u(b + 10) * 0.45 * flicker);
            let aa = mix(0.55, 0.98, hash_u(b + 11)) * flicker * ss(28.0, 3.5, z) * embers_amt;
            streaks.push(ScreenStreak {
                ax,
                ay,
                bx,
                by,
                rad,
                alpha: aa,
                col: hot,
            });
        }
    }

    let haze_col = v(0.20, 0.30, 0.45);
    let max_march = 28.0_f32;
    let inv_steps = 1.0 / 24.0;

    render_rows(wd, ht, |y, row| {
        let sy = (1.0 - (y as f32 + 0.5) / ht as f32 * 2.0) * th;
        let py_f = y as f32 + 0.5;

        // Pre-filter particles touching this scanline
        let row_discs: Vec<&ScreenDisc> = discs
            .iter()
            .filter(|d| (py_f - d.sy).abs() <= d.rad + 1.5)
            .collect();
        let row_streaks: Vec<&ScreenStreak> = streaks
            .iter()
            .filter(|s| py_f >= s.ay.min(s.by) - s.rad - 2.0 && py_f <= s.ay.max(s.by) + s.rad + 2.0)
            .collect();

        for x in 0..wd {
            let sx = ((x as f32 + 0.5) / wd as f32 * 2.0 - 1.0) * th * asp;
            let d = (f + r * sx + u * sy).norm();
            let px_f = x as f32 + 0.5;

            let mut pm = v(0.0, 0.0, 0.0);
            let mut a_acc = 0.0_f32;

            // 1. Slanted volumetric light shafts (24-step ray march)
            if shafts_amt > 0.001 {
                let mut shaft_sum = 0.0_f32;
                let dt = max_march * inv_steps;
                for i in 0..24 {
                    let t = NEAR_CLIP + (i as f32 + 0.5) * dt;
                    let p = cam.eye + d * t;
                    if p.2 < -0.1 || p.2 > shaft_top_z + 0.5 {
                        continue;
                    }
                    let z_frac = sat(p.2 / shaft_top_z);
                    let cone_r = mix(1.1, 0.35, z_frac);
                    let mut best = 0.0_f32;
                    for (si, &foot) in feet.iter().enumerate() {
                        let s_pos = foot + shaft_dir * ((p.2 - foot.2) / shaft_dir.2);
                        let dist = (p - s_pos).len();
                        // Smooth radial cone falloff + height fade (no hard outer edge)
                        let rn = dist / cone_r;
                        if rn < 1.35 {
                            let edge = (1.0 - ss(0.08, 1.25, rn)).powf(1.35);
                            let n = fbm2(
                                p.0 * 0.35 + p.2 * 0.08 + ft * 0.09 + si as f32 * 5.7,
                                p.2 * 0.22 - ft * 0.06,
                                sd + si as i32 * 13,
                                2,
                            );
                            let h_fade = ss(0.0, 0.9, p.2) * ss(shaft_top_z, shaft_top_z - 2.6, p.2);
                            best = best.max(edge * (0.55 + 0.70 * n) * h_fade);
                        }
                    }
                    shaft_sum += best * dt;
                }
                let sa = (shaft_sum * 0.055 * shafts_amt).clamp(0.0, 0.22);
                if sa > 0.0005 {
                    pm += shaft_col * sa;
                    a_acc = 1.0 - (1.0 - a_acc) * (1.0 - sa);
                }
            }

            // 2. Low floor mist haze (3D fbm along ray between z 0 and 0.7, 12 steps, per-pixel jitter)
            if haze_amt > 0.001 {
                let z_lo = 0.0_f32;
                let z_hi = 0.7_f32;
                let max_h_dist = 20.0_f32;
                let (mut t_enter, mut t_exit) = (NEAR_CLIP, max_h_dist);
                if d.2.abs() > 1e-5 {
                    let t0 = (z_lo - cam.eye.2) / d.2;
                    let t1 = (z_hi - cam.eye.2) / d.2;
                    t_enter = t_enter.max(t0.min(t1));
                    t_exit = t_exit.min(t0.max(t1));
                } else if cam.eye.2 < z_lo || cam.eye.2 > z_hi {
                    t_exit = t_enter;
                }
                if t_exit > t_enter + 1e-3 {
                    let h_steps = 12;
                    let hdt = (t_exit - t_enter) / h_steps as f32;
                    let jit = hash_u((y as u32).wrapping_mul(7919) ^ (x as u32).wrapping_mul(6271) ^ (sd.max(0) as u32).wrapping_mul(313));
                    let mut h_sum = 0.0_f32;
                    for i in 0..h_steps {
                        let t = t_enter + (i as f32 + jit) * hdt;
                        let p = cam.eye + d * t;
                        let zn = sat(p.2 / z_hi);
                        // Smooth fade with zero derivative at z=0.7 (no top/horizon line)
                        let top_fade = (1.0 - zn) * (1.0 - zn);
                        let n = fbm(v(p.0 * 0.28 + ft * 0.12, p.1 * 0.28 - ft * 0.08, p.2 * 1.4 + seed * 0.73), 3);
                        let d_fade = ss(max_h_dist, 3.0, t);
                        h_sum += top_fade * (0.30 + 0.75 * n) * d_fade * hdt;
                    }
                    let ha = (h_sum * 0.075 * haze_amt).clamp(0.0, 0.34);
                    if ha > 0.0005 {
                        pm += haze_col * ha * (1.0 - a_acc);
                        a_acc = 1.0 - (1.0 - a_acc) * (1.0 - ha);
                    }
                }
            }

            // 3. Dust motes & bokeh
            for m in &row_discs {
                let dx = px_f - m.sx;
                let dy = py_f - m.sy;
                let d2 = dx * dx + dy * dy;
                let r2 = m.rad * m.rad;
                if d2 < r2 {
                    let rn = (d2 / r2).sqrt();
                    let w = if m.bokeh {
                        // Soft lens bokeh disc with very faint bright edge
                        ss(1.0, 0.72, rn) * (0.65 + 0.35 * ss(0.45, 0.85, rn))
                    } else {
                        ss(1.0, 0.0, rn).powf(1.4)
                    };
                    let ma = (m.alpha * w).clamp(0.0, 0.6);
                    if ma > 0.001 {
                        pm += m.col * ma * (1.0 - a_acc * 0.4);
                        a_acc = 1.0 - (1.0 - a_acc) * (1.0 - ma);
                    }
                }
            }

            // 4. Rising embers & falling dust streaks (brighter hot core on embers)
            for s in &row_streaks {
                let (dist, t_seg) = seg_dist(px_f, py_f, s.ax, s.ay, s.bx, s.by);
                if dist < s.rad {
                    let body = ss(s.rad, 0.0, dist) * (0.35 + 0.65 * t_seg);
                    let core = ss(s.rad * 0.48, 0.0, dist) * ss(0.35, 1.0, t_seg);
                    let sa = (s.alpha * body).clamp(0.0, 0.96);
                    if sa > 0.001 {
                        let col = mixv(s.col, v(1.0, 0.96, 0.85), core * 0.72);
                        pm += col * (sa * (1.05 + 0.45 * core));
                        a_acc = 1.0 - (1.0 - a_acc) * (1.0 - sa);
                    }
                }
            }

            if a_acc > 0.001 {
                let rgba = premul_to_straight_rgba(pm, a_acc.clamp(0.0, 1.0));
                row[x * 4..x * 4 + 4].copy_from_slice(&rgba);
            }
        }
    })
}

// =============================================================================
// 2. BEAM (Kang's energy beam with core, plasma ribbons, head flare, splash)
// =============================================================================

pub(crate) fn render_beam(
    cam: &CamRow,
    wd: usize,
    ht: usize,
    ft: f32,
    frame: f32,
    params: &Params,
) -> Vec<u8> {
    let from = params.vec3("from", v(0.0, 4.0, 1.6), frame);
    let to = params.vec3("to", v(0.0, -2.0, 1.2), frame);
    let on = sat(params.scalar("on", 1.0, frame));
    let width = params.scalar("width", 0.10, frame).max(0.005);
    let head = sat(params.scalar("head", 1.0, frame));
    let splash = sat(params.scalar("splash", 0.0, frame));
    let seed = params.scalar("seed", 1.0, frame);
    let color = params.vec3("color", v(0.35, 0.72, 1.0), frame);
    let sd = (seed * 113.0) as i32;

    if on <= 0.001 || (head <= 0.001 && splash <= 0.001) {
        return vec![0u8; wd * ht * 4];
    }

    let (f, r, u, th) = cam_basis(cam);
    let asp = wd as f32 / ht as f32;
    let px_scale = (ht as f32 * 0.5) / th;

    let tip = mixv(from, to, head);
    let beam_len = (to - from).len().max(1e-4);
    let clipped_beam = clip_segment_near(from, tip, cam.eye, f);
    let core_col = mixv(color, v(1.0, 1.0, 1.0), 0.78);
    let rim_col = mixv(color, v(0.25, 0.55, 1.0), 0.35);

    // Precompute splash spark streaks at `to`
    let mut sparks: Vec<ScreenStreak> = Vec::new();
    if splash > 0.001 {
        let mut t1 = (to - from).norm().cross(v(0.0, 0.0, 1.0));
        if t1.len() < 0.01 {
            t1 = v(1.0, 0.0, 0.0);
        } else {
            t1 = t1.norm();
        }
        let bdir = (from - to).norm();
        let t2 = bdir.cross(t1).norm();
        for i in 0..36u32 {
            let b = i.wrapping_mul(13).wrapping_add((sd.max(0) as u32).wrapping_mul(41));
            let az = hash_u(b + 1) * TAU + ft * 0.5;
            let el = mix(0.15, 0.95, hash_u(b + 2));
            let dir = (t1 * az.cos() + t2 * az.sin()) * el.cos() + bdir * el.sin();
            let cyc = (ft * mix(1.6, 3.0, hash_u(b + 3)) + hash_u(b + 4)) % 1.0;
            let r0 = cyc * mix(0.45, 1.45, hash_u(b + 5)) * (0.5 + 0.5 * splash);
            let r1 = r0 + mix(0.08, 0.28, hash_u(b + 6));
            let pa = to + dir * r0;
            let pb = to + dir * r1;
            let Some((ca, cb)) = clip_segment_near(pa, pb, cam.eye, f) else {
                continue;
            };
            let (ax, ay, za) = project_point(ca, cam.eye, f, r, u, th, asp, wd, ht);
            let (bx, by, zb) = project_point(cb, cam.eye, f, r, u, th, asp, wd, ht);
            let z = 0.5 * (za + zb);
            let rad = ((0.012 / z.max(0.15)) * px_scale).clamp(1.0, 4.0);
            sparks.push(ScreenStreak {
                ax,
                ay,
                bx,
                by,
                rad,
                alpha: (1.0 - cyc) * splash * on * 0.95,
                col: mixv(color, v(1.0, 0.96, 0.88), 0.55),
            });
        }
    }

    let head_flare_active = head > 0.01 && head < 0.995;

    render_rows(wd, ht, |y, row| {
        let sy = (1.0 - (y as f32 + 0.5) / ht as f32 * 2.0) * th;
        let py_f = y as f32 + 0.5;
        let row_sparks: Vec<&ScreenStreak> = sparks
            .iter()
            .filter(|s| py_f >= s.ay.min(s.by) - s.rad - 2.0 && py_f <= s.ay.max(s.by) + s.rad + 2.0)
            .collect();

        for x in 0..wd {
            let sx = ((x as f32 + 0.5) / wd as f32 * 2.0 - 1.0) * th * asp;
            let d = (f + r * sx + u * sy).norm();
            let px_f = x as f32 + 0.5;

            let mut pm = v(0.0, 0.0, 0.0);
            let mut a_acc = 0.0_f32;

            // Main beam body
            if let Some((ba, bb)) = clipped_beam {
                let (dist, t_ray, u_seg) = ray_seg_closest(cam.eye, d, ba, bb);
                if t_ray >= NEAR_CLIP {
                    let world_u = u_seg * head * beam_len;
                    let pulse = 0.82
                        + 0.18 * (world_u * 4.5 - ft * 22.0).sin()
                        + 0.12 * noise2(world_u * 3.0 - ft * 12.0, seed, sd);
                    let w_eff = width * pulse;
                    let max_r = w_eff * 6.5;
                    if dist < max_r {
                        let env_cut = ss(max_r, max_r * 0.62, dist);
                        let core = (-(dist / (w_eff * 0.36)).powi(2)).exp();
                        let body = (-(dist / (w_eff * 0.95)).powi(2)).exp();
                        let halo = (-(dist / (w_eff * 2.5)).powi(2)).exp() * 0.45 * env_cut;
                        // Swirling plasma ripple along beam edge
                        let rib_n = fbm2(world_u * 2.8 - ft * 14.0, dist / w_eff * 2.2, sd + 7, 2);
                        let ribbon = (-(dist / (w_eff * 1.40)).powi(2)).exp() * ss(0.32, 0.82, rib_n) * 0.65 * env_cut;
                        let taper_start = ss(0.0, 0.04, u_seg);
                        let intensity = (core * 1.45 + body * 0.95 + halo + ribbon) * on * (0.45 + 0.55 * taper_start);
                        let col_pm = core_col * (core * 1.35 * on)
                            + color * ((body * 0.95 + ribbon * 0.8) * on)
                            + rim_col * (halo * on);
                        let ba_alpha = (intensity * 0.92).clamp(0.0, 1.0);
                        pm += col_pm;
                        a_acc = 1.0 - (1.0 - a_acc) * (1.0 - ba_alpha);
                    }
                }
            }

            // Travelling front flare at `tip`
            if head_flare_active {
                let t_tip = (tip - cam.eye).dot(d);
                if t_tip >= NEAR_CLIP {
                    let dist = ((cam.eye + d * t_tip) - tip).len();
                    let fr = width * 3.8;
                    if dist < fr * 2.2 {
                        let fcore = (-(dist / (width * 0.95)).powi(2)).exp();
                        let fhalo = (-(dist / (width * 2.6)).powi(2)).exp() * 0.55;
                        pm += core_col * (fcore * 1.5 * on) + color * (fhalo * on);
                        let fa = ((fcore + fhalo) * on).clamp(0.0, 1.0);
                        a_acc = 1.0 - (1.0 - a_acc) * (1.0 - fa);
                    }
                }
            }

            // Impact splash flare at `to`
            if splash > 0.001 {
                let t_to = (to - cam.eye).dot(d);
                if t_to >= NEAR_CLIP {
                    let rel = (cam.eye + d * t_to) - to;
                    let dist = rel.len();
                    let sr = width * (3.2 + 5.0 * splash);
                    let sr_cut = sr * 2.8;
                    if dist < sr_cut {
                        let env_cut = ss(sr_cut, sr * 1.5, dist);
                        let ca = rel.dot(r) / dist.max(1e-4);
                        let sa = rel.dot(u) / dist.max(1e-4);
                        let corona = 0.68 + 0.32 * fbm2(ca * 2.4 + ft * 4.5, sa * 2.4 - dist * 1.4, sd + 23, 2);
                        let sc = (-(dist / (width * (1.1 + 1.4 * splash))).powi(2)).exp();
                        let sh = (-(dist / sr).powi(2)).exp() * corona * 0.65 * env_cut;
                        let s_amt = (sc * 1.55 + sh) * splash * on;
                        pm += core_col * (sc * 1.55 * splash * on) + color * (sh * splash * on);
                        a_acc = 1.0 - (1.0 - a_acc) * (1.0 - s_amt.clamp(0.0, 1.0));
                    }
                }
            }

            // Splash sparks
            for s in &row_sparks {
                let (dist, t_seg) = seg_dist(px_f, py_f, s.ax, s.ay, s.bx, s.by);
                if dist < s.rad {
                    let w = ss(s.rad, 0.0, dist) * (0.25 + 0.75 * t_seg);
                    let sa = (s.alpha * w).clamp(0.0, 0.95);
                    if sa > 0.001 {
                        pm += s.col * (sa * 1.3);
                        a_acc = 1.0 - (1.0 - a_acc) * (1.0 - sa);
                    }
                }
            }

            if a_acc > 0.001 {
                let rgba = premul_to_straight_rgba(pm, a_acc.clamp(0.0, 1.0));
                row[x * 4..x * 4 + 4].copy_from_slice(&rgba);
            }
        }
    })
}

// =============================================================================
// 3. SHOCK (dust ring driven over the floor + thin pressure wave + pebbles)
// =============================================================================

#[derive(Clone, Copy)]
struct DustPuff {
    sx: f32,
    sy: f32,
    rad_px: f32,
    z_cam: f32,
    col: V,
    alpha: f32,
    spin: f32,
    ox: f32,
    oy: f32,
    seed: i32,
    erode: f32,
}

#[derive(Clone, Copy)]
struct PebbleDot {
    sx: f32,
    sy: f32,
    rad_px: f32,
    z_cam: f32,
    alpha: f32,
}

pub(crate) fn render_shock(
    cam: &CamRow,
    wd: usize,
    ht: usize,
    _ft: f32,
    frame: f32,
    params: &Params,
) -> Vec<u8> {
    let center = params.vec3("center", v(0.0, 0.0, 0.0), frame);
    let f0 = params.scalar("f0", 0.0, frame);
    let life = params.scalar("life", 14.0, frame);
    let radius = params.scalar("radius", 5.0, frame).max(0.05);
    let strength = sat(params.scalar("strength", 1.0, frame));
    let color = params.vec3("color", v(0.75, 0.85, 1.0), frame);
    let dust_amt = sat(params.scalar("dust", 1.0, frame));
    let seed = params.scalar("seed", 1.0, frame);
    let sd = (seed * 131.0) as i32;

    if life <= 1e-4 || strength <= 0.001 || frame < f0 || frame >= f0 + life {
        return vec![0u8; wd * ht * 4];
    }

    let dt = (frame - f0).max(0.0);
    let u = (dt / life).clamp(0.0, 1.0);
    let r_cur = radius * (1.0 - (1.0 - u).powi(3));

    let (f, r, u_cam, th) = cam_basis(cam);
    let asp = wd as f32 / ht as f32;
    let px_scale = (ht as f32 * 0.5) / th;
    let light_dir = v(-0.55, 0.65, 0.52).norm();

    // Thin pressure wave on plane z = center.z (no white core, no glow wider than 0.3 m)
    let sigma = (0.06 * r_cur + 0.05).min(0.11);
    let wave_fade = (1.0 - u).powf(1.5) * strength;

    // 110 soft dust puffs on circle R*(0.80..1.0), z in 0..h, sorted back to front
    let mut puffs: Vec<DustPuff> = Vec::new();
    if dust_amt > 0.001 {
        let h_wall = 0.9 * (1.0 - 0.6 * u);
        let dust_fade = ss(1.0, 0.60, u) * ss(0.0, 0.08, u) * dust_amt * strength;
        puffs.reserve(110);
        for i in 0..110u32 {
            let b = i.wrapping_mul(17).wrapping_add((sd.max(0) as u32).wrapping_mul(43));
            let az = hash_u(b + 1) * TAU + (hash_u(b + 2) - 0.5) * 0.25;
            let r_frac = mix(0.80, 1.0, hash_u(b + 3));
            let p_r = r_cur * r_frac;
            let puff_r = mix(0.18, 0.45, u) * mix(0.72, 1.24, hash_u(b + 4));
            let pz = center.2 + hash_u(b + 5) * h_wall + puff_r * 0.35;
            let pos = v(center.0 + az.cos() * p_r, center.1 + az.sin() * p_r, pz);
            let (sx, sy, z_cam) = project_point(pos, cam.eye, f, r, u_cam, th, asp, wd, ht);
            if z_cam < NEAR_CLIP {
                continue;
            }
            let rad_px = ((puff_r / z_cam) * px_scale).clamp(2.0, wd as f32 * 0.55);
            if sx + rad_px < 0.0 || sx - rad_px > wd as f32 || sy + rad_px < 0.0 || sy - rad_px > ht as f32 {
                continue;
            }
            let col = mixv(v(0.30, 0.28, 0.26), v(0.52, 0.49, 0.45), hash_u(b + 6));
            let alpha = (mix(0.38, 0.60, hash_u(b + 7)) * dust_fade).clamp(0.0, 0.60);
            if alpha <= 0.002 {
                continue;
            }
            puffs.push(DustPuff {
                sx,
                sy,
                rad_px,
                z_cam,
                col,
                alpha,
                spin: (hash_u(b + 8) - 0.5) * 1.1 * u + hash_u(b + 9) * TAU,
                ox: hash_u(b + 10) * 19.0,
                oy: hash_u(b + 11) * 19.0,
                seed: sd + (i as i32) * 7,
                erode: mix(0.18, 0.46, u),
            });
        }
        puffs.sort_by(|a, b| b.z_cam.partial_cmp(&a.z_cam).unwrap_or(std::cmp::Ordering::Equal));
    }

    // 60 pebbles (1-3 cm) hopping outward behind the ring, ballistic
    let mut pebbles: Vec<PebbleDot> = Vec::new();
    let t_s = dt / 24.0;
    pebbles.reserve(60);
    for i in 0..60u32 {
        let b = i.wrapping_mul(23).wrapping_add((sd.max(0) as u32).wrapping_mul(61)).wrapping_add(4000);
        let az = hash_u(b + 1) * TAU;
        let launch_frac = mix(0.20, 0.86, hash_u(b + 2));
        let pr = r_cur * launch_frac + mix(0.05, 0.45, hash_u(b + 3)) * t_s;
        let vz = mix(1.4, 3.2, hash_u(b + 4));
        let mut pz_rel = vz * t_s - 0.5 * 9.81 * t_s * t_s;
        if pz_rel < 0.0 {
            // Simple damped single hop after floor contact
            let t_land = 2.0 * vz / 9.81;
            let t_b = (t_s - t_land).max(0.0);
            let vz2 = vz * 0.42;
            pz_rel = (vz2 * t_b - 0.5 * 9.81 * t_b * t_b).max(0.0);
        }
        let world_r = mix(0.01, 0.03, hash_u(b + 5));
        let pos = v(center.0 + az.cos() * pr, center.1 + az.sin() * pr, center.2 + pz_rel + world_r);
        let (sx, sy, z_cam) = project_point(pos, cam.eye, f, r, u_cam, th, asp, wd, ht);
        if z_cam < NEAR_CLIP {
            continue;
        }
        let rad_px = ((world_r / z_cam) * px_scale).clamp(1.25, 9.0);
        if sx + rad_px < 0.0 || sx - rad_px > wd as f32 || sy + rad_px < 0.0 || sy - rad_px > ht as f32 {
            continue;
        }
        let alpha = (ss(1.0, 0.72, u) * strength).clamp(0.0, 0.95);
        pebbles.push(PebbleDot {
            sx,
            sy,
            rad_px,
            z_cam,
            alpha,
        });
    }
    pebbles.sort_by(|a, b| b.z_cam.partial_cmp(&a.z_cam).unwrap_or(std::cmp::Ordering::Equal));

    render_rows(wd, ht, |y, row| {
        let sy = (1.0 - (y as f32 + 0.5) / ht as f32 * 2.0) * th;
        let py_f = y as f32 + 0.5;
        let row_puffs: Vec<&DustPuff> = puffs
            .iter()
            .filter(|p| (py_f - p.sy).abs() <= p.rad_px + 1.0)
            .collect();
        let row_pebs: Vec<&PebbleDot> = pebbles
            .iter()
            .filter(|p| (py_f - p.sy).abs() <= p.rad_px + 1.0)
            .collect();

        for x in 0..wd {
            let sx = ((x as f32 + 0.5) / wd as f32 * 2.0 - 1.0) * th * asp;
            let d = (f + r * sx + u_cam * sy).norm();
            let px_f = x as f32 + 0.5;

            let mut pm = v(0.0, 0.0, 0.0);
            let mut a_acc = 0.0_f32;

            // Layer 1: Thin broken pressure wave on z = center.z
            let denom = d.2;
            if denom.abs() > 1e-4 && wave_fade > 0.001 {
                let tp = (center.2 - cam.eye.2) / denom;
                if tp >= NEAR_CLIP {
                    let hit = cam.eye + d * tp;
                    let rx = hit.0 - center.0;
                    let ry = hit.1 - center.1;
                    let dist = (rx * rx + ry * ry).sqrt();
                    if (dist - r_cur).abs() <= 0.30 {
                        let inv_d = 1.0 / dist.max(1e-4);
                        let ca = rx * inv_d;
                        let sa = ry * inv_d;
                        let n_ang = fbm2(ca * 3.8 + seed * 1.7, sa * 3.8 - seed * 2.1, sd, 3);
                        let n_rad = fbm2(ca * 7.2 + dist * 1.4, sa * 7.2 - dist * 1.1, sd + 19, 3);
                        // At least 35% of ring clearly weaker, uneven outer edge with radial streaks
                        let gap = ss(0.36, 0.72, n_ang);
                        let edge_jit = (n_ang - 0.5) * 0.09 + (n_rad - 0.5) * if dist > r_cur { 0.14 } else { 0.05 };
                        let band = (-(((dist - r_cur - edge_jit) / sigma).powi(2))).exp();
                        let streaks = 0.55 + 0.65 * n_rad;
                        let band_a = (band * (0.14 + 0.86 * gap) * streaks * 0.52 * wave_fade).clamp(0.0, 0.55);
                        if band_a > 0.001 {
                            pm = color * band_a;
                            a_acc = band_a;
                        }
                    }
                }
            }

            // Layer 2: 110 dust puffs (sorted back to front)
            for p in &row_puffs {
                let dx = (px_f - p.sx) / p.rad_px;
                let dy = (p.sy - py_f) / p.rad_px;
                let r2 = dx * dx + dy * dy;
                if r2 >= 1.0 {
                    continue;
                }
                let rn = r2.sqrt();
                let (sn, cs) = p.spin.sin_cos();
                let rnx = dx * cs - dy * sn;
                let rny = dx * sn + dy * cs;
                let n = fbm2(rnx * 2.0 + p.ox, rny * 2.0 + p.oy, p.seed, 3);
                let edge = ss(1.0, 0.25, rn + (0.5 - n) * 0.62) * ss(p.erode, p.erode + 0.34, n + (1.0 - rn) * 0.22);
                let src_a = (p.alpha * edge).clamp(0.0, 0.60);
                if src_a <= 0.002 {
                    continue;
                }
                let nz = (1.0 - r2).max(0.0).sqrt();
                let ndl = (dx * light_dir.0 + dy * light_dir.1 + nz * light_dir.2).clamp(-1.0, 1.0);
                let shade = mix(0.45, 1.08, sat(ndl * 0.5 + 0.5));
                let src_col = p.col * (shade * (0.72 + 0.38 * n));
                pm = pm * (1.0 - src_a) + src_col * src_a;
                a_acc = a_acc * (1.0 - src_a) + src_a;
            }

            // Layer 3: 60 ballistic pebbles (dark stone with light upper edge)
            for pb in &row_pebs {
                let dx = (px_f - pb.sx) / pb.rad_px;
                let dy = (pb.sy - py_f) / pb.rad_px;
                let r2 = dx * dx + dy * dy;
                if r2 >= 1.0 {
                    continue;
                }
                let edge = ss(1.0, 0.55, r2.sqrt());
                let src_a = (pb.alpha * edge).clamp(0.0, 0.95);
                let rim = sat(dy * 0.7 - dx * 0.4 + 0.25);
                let src_col = mixv(v(0.11, 0.10, 0.10), v(0.46, 0.43, 0.39), rim * 0.75);
                pm = pm * (1.0 - src_a) + src_col * src_a;
                a_acc = a_acc * (1.0 - src_a) + src_a;
            }

            if a_acc > 0.001 {
                let rgba = premul_to_straight_rgba(pm, a_acc.clamp(0.0, 1.0));
                row[x * 4..x * 4 + 4].copy_from_slice(&rgba);
            }
        }
    })
}

// =============================================================================
// 4. BURST (exploding stone, rolling cauliflower dust, dark splinters)
// =============================================================================

#[derive(Clone, Copy)]
struct SplinterStreak {
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    rad: f32,
    alpha: f32,
    hot: f32,
}

pub(crate) fn render_burst(
    cam: &CamRow,
    wd: usize,
    ht: usize,
    _ft: f32,
    frame: f32,
    params: &Params,
) -> Vec<u8> {
    let center = params.vec3("center", v(0.0, 0.0, 1.0), frame);
    let f0 = params.scalar("f0", 0.0, frame);
    let life = params.scalar("life", 30.0, frame);
    let size = params.scalar("size", 1.4, frame).max(0.05);
    let raw_dir = params.vec3("dir", v(0.0, 0.0, 1.0), frame);
    let glow_amt = sat(params.scalar("glow", 0.4, frame));
    let strength = sat(params.scalar("strength", 1.0, frame));
    let seed = params.scalar("seed", 1.0, frame);
    let sd = (seed * 151.0) as i32;

    if life <= 1e-4 || strength <= 0.001 || frame < f0 || frame >= f0 + life {
        return vec![0u8; wd * ht * 4];
    }

    let dt = (frame - f0).max(0.0); // frames
    let u = (dt / life).clamp(0.0, 1.0);
    let dir_n = if raw_dir.len() > 1e-5 { raw_dir.norm() } else { v(0.0, 0.0, 1.0) };

    // Orthonormal basis around `dir_n`
    let mut b1 = dir_n.cross(v(0.0, 0.0, 1.0));
    if b1.len() < 0.01 {
        b1 = dir_n.cross(v(0.0, 1.0, 0.0));
    }
    b1 = b1.norm();
    let b2 = dir_n.cross(b1).norm();

    let (f, r, u_cam, th) = cam_basis(cam);
    let asp = wd as f32 / ht as f32;
    let px_scale = (ht as f32 * 0.5) / th;
    let light_dir = v(-0.55, 0.65, 0.52).norm();

    // Glow only in the first 5 frames, brightening puffs within 0.5*size of centre
    let glow_env = if dt < 5.0 { (1.0 - dt / 5.0).powf(1.4) * glow_amt } else { 0.0 };
    let max_spread = 70.0_f32.to_radians();
    let tau = 5.0_f32;
    let drag_disp = tau * (1.0 - (-dt / tau).exp());
    let sink = 0.15 * (dt / 24.0);
    let grow_u = u.sqrt();

    // Dense centre until u=0.35, then break into separate wisps and thin to 0
    let wisp_t = ss(0.35, 0.95, u);
    let alpha_env = ss(0.0, 0.04, u) * (1.0 - ss(0.35, 1.0, u)) * strength;

    // 80 rolling dust puffs sorted back to front
    let mut puffs: Vec<DustPuff> = Vec::with_capacity(80);
    for i in 0..80u32 {
        let b = i.wrapping_mul(29).wrapping_add((sd.max(0) as u32).wrapping_mul(83));
        let theta = max_spread * hash_u(b + 1).sqrt();
        let phi = hash_u(b + 2) * TAU;
        let p_dir = (dir_n * theta.cos() + (b1 * phi.cos() + b2 * phi.sin()) * theta.sin()).norm();

        // First 20% of puffs move slower so the cloud core stays dense until u=0.35
        let base_spd = mix(2.0, 9.0, hash_u(b + 3)) * size;
        let spd_mps = if i < 16 { base_spd * 0.36 } else { base_spd };
        let spd_per_frame = spd_mps / 24.0;

        let pos = center + p_dir * (spd_per_frame * drag_disp) + v(0.0, 0.0, -sink);
        let (sx, sy, z_cam) = project_point(pos, cam.eye, f, r, u_cam, th, asp, wd, ht);
        if z_cam < NEAR_CLIP {
            continue;
        }
        let puff_r = mix(0.12, 0.60, grow_u) * size * mix(0.70, 1.22, hash_u(b + 4));
        let rad_px = ((puff_r / z_cam) * px_scale).clamp(2.5, wd as f32 * 0.68);
        if sx + rad_px < 0.0 || sx - rad_px > wd as f32 || sy + rad_px < 0.0 || sy - rad_px > ht as f32 {
            continue;
        }

        let mut col = mixv(v(0.22, 0.20, 0.19), v(0.55, 0.51, 0.46), hash_u(b + 5));
        if glow_env > 0.001 {
            let dist_c = (pos - center).len();
            let near_c = ss(0.5 * size, 0.0, dist_c);
            col += v(1.0, 0.55, 0.20) * (glow_env * near_c * 3.1);
        }

        let core_boost = if i < 16 && u < 0.35 { 1.15 } else { 1.0 };
        let alpha = (mix(0.26, 0.50, hash_u(b + 6)) * core_boost * alpha_env).clamp(0.0, 0.55);
        if alpha <= 0.002 {
            continue;
        }
        puffs.push(DustPuff {
            sx,
            sy,
            rad_px,
            z_cam,
            col,
            alpha,
            spin: (hash_u(b + 7) - 0.5) * 1.4 * u + hash_u(b + 8) * TAU,
            ox: hash_u(b + 9) * 23.0,
            oy: hash_u(b + 10) * 23.0,
            seed: sd + (i as i32) * 11,
            erode: mix(0.16, 0.64, wisp_t),
        });
    }
    puffs.sort_by(|a, b| b.z_cam.partial_cmp(&a.z_cam).unwrap_or(std::cmp::Ordering::Equal));

    // 100 dark stone splinters (2-9 cm), ballistic g=9.81, speed 4-13 m/s, half-frame streak; first 25 glow orange and cool in 10 frames
    let mut splinters: Vec<SplinterStreak> = Vec::with_capacity(100);
    let t_now = dt / 24.0;
    let t_prev = (dt - 0.5).max(0.0) / 24.0;
    let grav = v(0.0, 0.0, -9.81);
    let cool_hot = (1.0 - sat(dt / 10.0)).powf(1.4);
    for i in 0..100u32 {
        let b = i.wrapping_mul(31).wrapping_add((sd.max(0) as u32).wrapping_mul(97)).wrapping_add(7000);
        let theta = 75.0_f32.to_radians() * hash_u(b + 1).sqrt();
        let phi = hash_u(b + 2) * TAU;
        let s_dir = (dir_n * theta.cos() + (b1 * phi.cos() + b2 * phi.sin()) * theta.sin()).norm();
        let spd = mix(4.0, 13.0, hash_u(b + 3));
        let v0 = s_dir * spd;
        // Slight origin stagger avoids a pinwheel hub on frame 1
        let start = center + s_dir * (mix(0.03, 0.18, hash_u(b + 5)) * size);
        let p_now = start + v0 * t_now + grav * (0.5 * t_now * t_now);
        let p_prev = start + v0 * t_prev + grav * (0.5 * t_prev * t_prev);
        let Some((ca, cb)) = clip_segment_near(p_prev, p_now, cam.eye, f) else {
            continue;
        };
        let (ax, ay, za) = project_point(ca, cam.eye, f, r, u_cam, th, asp, wd, ht);
        let (bx, by, zb) = project_point(cb, cam.eye, f, r, u_cam, th, asp, wd, ht);
        let z = 0.5 * (za + zb);
        let world_sz = mix(0.02, 0.09, hash_u(b + 4));
        let rad = ((world_sz * 0.24 / z.max(0.2)) * px_scale).clamp(0.85, 3.4);
        let margin = rad + 3.0;
        if ax.max(bx) < -margin
            || ax.min(bx) > wd as f32 + margin
            || ay.max(by) < -margin
            || ay.min(by) > ht as f32 + margin
        {
            continue;
        }
        let hot = if i < 25 { cool_hot } else { 0.0 };
        let alpha = (ss(1.0, 0.65, u) * strength).clamp(0.0, 0.96);
        splinters.push(SplinterStreak {
            ax,
            ay,
            bx,
            by,
            rad,
            alpha,
            hot,
        });
    }

    render_rows(wd, ht, |y, row| {
        let py_f = y as f32 + 0.5;
        let row_puffs: Vec<&DustPuff> = puffs
            .iter()
            .filter(|p| (py_f - p.sy).abs() <= p.rad_px + 1.0)
            .collect();
        let row_splinters: Vec<&SplinterStreak> = splinters
            .iter()
            .filter(|s| py_f >= s.ay.min(s.by) - s.rad - 2.0 && py_f <= s.ay.max(s.by) + s.rad + 2.0)
            .collect();

        for x in 0..wd {
            let px_f = x as f32 + 0.5;
            let mut pm = v(0.0, 0.0, 0.0);
            let mut a_acc = 0.0_f32;

            // Rolling dust puffs (4-octave fbm, ball lighting from upper left, sorted back to front)
            for p in &row_puffs {
                let dx = (px_f - p.sx) / p.rad_px;
                let dy = (p.sy - py_f) / p.rad_px;
                let r2 = dx * dx + dy * dy;
                if r2 >= 1.0 {
                    continue;
                }
                let rn = r2.sqrt();
                let (sn, cs) = p.spin.sin_cos();
                let rnx = dx * cs - dy * sn;
                let rny = dx * sn + dy * cs;
                let n = fbm2(rnx * 2.25 + p.ox, rny * 2.25 + p.oy, p.seed, 4);
                let edge = ss(1.0, 0.25, rn + (0.5 - n) * 0.68)
                    * ss(p.erode, p.erode + 0.28, n + (1.0 - rn) * 0.16);
                let src_a = (p.alpha * edge).clamp(0.0, 0.55);
                if src_a <= 0.002 {
                    continue;
                }
                let nz = (1.0 - r2).max(0.0).sqrt();
                let ndl = (dx * light_dir.0 + dy * light_dir.1 + nz * light_dir.2).clamp(-1.0, 1.0);
                let shade = mix(0.45, 1.00, sat(ndl * 0.5 + 0.5));
                let inner = 0.44 + 0.78 * ss(0.26, 0.80, n);
                let src_col = p.col * (shade * inner);
                pm = pm * (1.0 - src_a) + src_col * src_a;
                a_acc = a_acc * (1.0 - src_a) + src_a;
            }

            // Stone splinter streaks (tapered tail, dark with light upper edge; 25 cooling orange embers)
            for s in &row_splinters {
                let (dist, t_seg) = seg_dist(px_f, py_f, s.ax, s.ay, s.bx, s.by);
                let r_eff = s.rad * (0.35 + 0.65 * t_seg);
                if dist < r_eff {
                    let w = ss(r_eff, r_eff * 0.20, dist) * (0.28 + 0.72 * t_seg);
                    let src_a = (s.alpha * w).clamp(0.0, 0.96);
                    if src_a <= 0.002 {
                        continue;
                    }
                    // Light upper edge relative to streak midpoint
                    let my = 0.5 * (s.ay + s.by);
                    let top_rim = sat((my - py_f) / s.rad.max(1.0) * 0.8 + 0.35);
                    let stone_col = mixv(v(0.10, 0.10, 0.11), v(0.44, 0.41, 0.38), top_rim * 0.7);
                    let src_col = mixv(stone_col, v(1.0, 0.52, 0.16) * 1.4, s.hot);
                    pm = pm * (1.0 - src_a) + src_col * src_a;
                    a_acc = a_acc * (1.0 - src_a) + src_a;
                }
            }

            if a_acc > 0.001 {
                let rgba = premul_to_straight_rgba(pm, a_acc.clamp(0.0, 1.0));
                row[x * 4..x * 4 + 4].copy_from_slice(&rgba);
            }
        }
    })
}

// =============================================================================
// Unit tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::{parse_params, render_effect};

    fn test_cam() -> CamRow {
        CamRow {
            frame: 0,
            eye: v(1.2, -2.5, 0.7),
            tgt: v(0.1, 0.2, 1.05),
            fov: 46.0,
            roll: 0.0,
        }
    }

    fn all_transparent(rgba: &[u8]) -> bool {
        rgba.iter().skip(3).step_by(4).all(|&a| a == 0)
    }

    #[test]
    fn shock_off_values() {
        let cam = test_cam();
        let (w, h) = (54, 96);
        let p = parse_params("shock", "f0 10\nlife 14\nstrength 1").unwrap();
        assert!(all_transparent(&render_effect("shock", &cam, w, h, 9.5, &p).unwrap()));
        assert!(all_transparent(&render_effect("shock", &cam, w, h, 24.0, &p).unwrap()));
        let p_zero = parse_params("shock", "f0 0\nlife 14\nstrength 0").unwrap();
        assert!(all_transparent(&render_effect("shock", &cam, w, h, 4.0, &p_zero).unwrap()));
    }

    #[test]
    fn burst_off_values() {
        let cam = test_cam();
        let (w, h) = (54, 96);
        let p = parse_params("burst", "f0 10\nlife 30\nstrength 1").unwrap();
        assert!(all_transparent(&render_effect("burst", &cam, w, h, 9.9, &p).unwrap()));
        assert!(all_transparent(&render_effect("burst", &cam, w, h, 40.0, &p).unwrap()));
        let p_zero = parse_params("burst", "f0 0\nlife 30\nstrength 0").unwrap();
        assert!(all_transparent(&render_effect("burst", &cam, w, h, 6.0, &p_zero).unwrap()));
    }

    #[test]
    fn duel_alone_equals_range() {
        let cam = test_cam();
        let (w, h) = (54, 96);
        let fb = w * h * 4;
        for (eff, ptxt, t) in [
            ("atmos", "shafts 0.7\nmotes 0.8\nembers 0.6\nhaze 0.3", 5.0),
            ("beam", "from 0 4 1.6\nto 0 -1 1.2\non 1\nhead 1", 5.0),
            ("shock", "center 0.2 0.8 0\nf0 0\nlife 14", 5.0),
            ("burst", "center 0.2 1.6 1.4\nf0 0\nlife 30\ndir -0.5 -0.6 0.4", 5.0),
        ] {
            let p = parse_params(eff, ptxt).unwrap();
            let alone = render_effect(eff, &cam, w, h, t, &p).unwrap();
            let mut range = Vec::with_capacity(fb * 3);
            for fr in 4..=6 {
                range.extend_from_slice(&render_effect(eff, &cam, w, h, fr as f64, &p).unwrap());
            }
            assert_eq!(alone, &range[fb..fb * 2], "determinism failed for {eff}");
        }
    }

    #[test]
    fn duel_fractional_time() {
        let cam = test_cam();
        let (w, h) = (54, 96);
        for (eff, ptxt) in [
            ("atmos", "motes 0.8\nembers 0.6\nhaze 0.3"),
            ("beam", "from 0 4 1.6\nto 0 -1 1.2\non 1"),
            ("shock", "center 0.2 0.8 0\nf0 2\nlife 14"),
            ("burst", "center 0.2 1.6 1.4\nf0 2\nlife 30\ndir 0 0 1"),
        ] {
            let p = parse_params(eff, ptxt).unwrap();
            let a = render_effect(eff, &cam, w, h, 6.25, &p).unwrap();
            let b = render_effect(eff, &cam, w, h, 6.75, &p).unwrap();
            assert_eq!(a.len(), w * h * 4);
            assert_ne!(a, b, "fractional time should advance {eff}");
        }
    }

    #[test]
    fn shock_camera_inside_ring() {
        let cam = CamRow {
            frame: 0,
            eye: v(0.0, 0.0, 0.7),
            tgt: v(0.0, 3.0, 0.4),
            fov: 50.0,
            roll: 0.0,
        };
        let p = parse_params("shock", "center 0 0 0\nf0 0\nlife 14\nradius 6\nstrength 1\ndust 1").unwrap();
        let out = render_effect("shock", &cam, 54, 96, 7.0, &p).unwrap();
        assert_eq!(out.len(), 54 * 96 * 4);
        assert!(out.iter().skip(3).step_by(4).any(|&a| a > 0));
    }

    #[test]
    fn beam_one_end_behind_camera() {
        let cam = CamRow {
            frame: 0,
            eye: v(0.0, -2.0, 1.4),
            tgt: v(0.0, 3.0, 1.4),
            fov: 46.0,
            roll: 0.0,
        };
        let p = parse_params("beam", "from 0 -4.0 1.4\nto 0 3.0 1.4\non 1\nhead 1").unwrap();
        let out = render_effect("beam", &cam, 54, 96, 3.0, &p).unwrap();
        assert_eq!(out.len(), 54 * 96 * 4);
        assert!(out.iter().skip(3).step_by(4).any(|&a| a > 0));
    }

    #[test]
    fn old_keys_rejected() {
        for eff in ["shock", "burst"] {
            assert!(parse_params(eff, "progress 0.5").is_err(), "{eff} accepted progress");
            assert!(parse_params(eff, "intensity 1.0").is_err(), "{eff} accepted intensity");
        }
        assert!(parse_params("shock", "thickness 0.3").is_err());
        assert!(parse_params("shock", "tilt 0").is_err());
    }

    #[test]
    fn burst_not_symmetric() {
        let cam = CamRow {
            frame: 0,
            eye: v(0.0, -4.5, 1.2),
            tgt: v(0.0, 0.0, 1.2),
            fov: 46.0,
            roll: 0.0,
        };
        let (w, h) = (108usize, 192usize);
        let p = parse_params(
            "burst",
            "center 0 0 1.2\nf0 0\nlife 30\nsize 1.4\ndir 1 0 0.3\nglow 0.4\nstrength 1\nseed 1",
        )
        .unwrap();
        let out = render_effect("burst", &cam, w, h, 6.0, &p).unwrap();
        let (f, r, u_cam, th) = cam_basis(&cam);
        let asp = w as f32 / h as f32;
        let (cx, cy, _cz) = project_point(v(0.0, 0.0, 1.2), cam.eye, f, r, u_cam, th, asp, w, h);

        let mut sums = [0.0_f64; 8];
        let mut counts = [0u64; 8];
        for y in 0..h {
            for x in 0..w {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let dist = (dx * dx + dy * dy).sqrt();
                if dist < 4.0 {
                    continue;
                }
                let mut ang = dy.atan2(dx);
                if ang < 0.0 {
                    ang += TAU;
                }
                let sec = ((ang / TAU) * 8.0).floor().clamp(0.0, 7.0) as usize;
                sums[sec] += out[(y * w + x) * 4 + 3] as f64;
                counts[sec] += 1;
            }
        }
        let means: Vec<f64> = (0..8)
            .map(|i| if counts[i] > 0 { sums[i] / counts[i] as f64 } else { 0.0 })
            .collect();
        let max_m = means.iter().cloned().fold(0.0_f64, f64::max);
        let min_m = means.iter().cloned().fold(f64::INFINITY, f64::min);
        assert!(max_m > 0.0, "burst produced no visible alpha");
        let diff = (max_m - min_m) / max_m;
        assert!(
            diff >= 0.25,
            "burst too symmetric: min={min_m:.2} max={max_m:.2} diff={diff:.3} means={means:?}"
        );
    }
}
