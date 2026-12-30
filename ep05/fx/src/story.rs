//! Three story-driven procedural effects for Episode 3 (world metres, Z up):
//! `river`, `lightfall`, `ghostrush`.
//!
//! Pure functions of film-frame time `time` (may be fractional) with zero
//! cross-frame state. Everything behind the camera (`depth < 0.05` m) is clipped.

use crate::effects::{
    cam_basis, premul_to_straight_rgba, project_point, render_rows, seg_dist, CamRow, Params,
};
use crate::m::*;
use std::f32::consts::{PI, TAU};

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

#[inline(always)]
fn catmull_rom(p0: V, p1: V, p2: V, p3: V, t: f32) -> V {
    let t2 = t * t;
    let t3 = t2 * t;
    (p1 * 2.0
        + (p2 - p0) * t
        + (p0 * 2.0 - p1 * 5.0 + p2 * 4.0 - p3) * t2
        + (-p0 + p1 * 3.0 - p2 * 3.0 + p3) * t3)
        * 0.5
}

// =============================================================================
// 1. RIVER (deep flowing stream of light with braided strands, knots & veins)
// =============================================================================

#[derive(Clone, Copy)]
struct RiverSeg {
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    rad: f32,
    depth: f32,
    alpha: f32,
    col: V,
    is_vein: bool,
    softness: f32, // 0 = crisp strand, 1 = wide soft glow
    phase: f32,
    seed_f: f32,
}

#[derive(Clone, Copy)]
struct RiverSpark {
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    rad: f32,
    alpha: f32,
    col: V,
}

struct CurveSample {
    pos: V,
    tan: V,
    nrm: V,
    bin: V,
    arc: f32,
}

fn build_river_curve(raw_pts: &[V; 6], n_samples: usize) -> (Vec<CurveSample>, f32) {
    // Deduplicate consecutive identical points (unused points repeat the last)
    let mut ctrl: Vec<V> = Vec::with_capacity(6);
    for &p in raw_pts {
        if ctrl.is_empty() || (p - *ctrl.last().unwrap()).len() > 1e-4 {
            ctrl.push(p);
        }
    }
    if ctrl.len() < 2 {
        return (Vec::new(), 0.0);
    }

    let mut positions = Vec::with_capacity(n_samples);
    let m = ctrl.len();
    for i in 0..n_samples {
        let u = i as f32 / (n_samples - 1) as f32;
        let pos = if m == 2 {
            mixv(ctrl[0], ctrl[1], u)
        } else {
            let scaled = u * (m - 1) as f32;
            let seg = (scaled.floor() as usize).min(m - 2);
            let lt = scaled - seg as f32;
            let p0 = if seg == 0 {
                ctrl[0] + (ctrl[0] - ctrl[1])
            } else {
                ctrl[seg - 1]
            };
            let p1 = ctrl[seg];
            let p2 = ctrl[seg + 1];
            let p3 = if seg + 2 >= m {
                ctrl[m - 1] + (ctrl[m - 1] - ctrl[m - 2])
            } else {
                ctrl[seg + 2]
            };
            catmull_rom(p0, p1, p2, p3, lt)
        };
        positions.push(pos);
    }

    let mut samples = Vec::with_capacity(n_samples);
    let mut arc = 0.0f32;
    let mut prev_nrm = v(1.0, 0.0, 0.0);
    for i in 0..n_samples {
        if i > 0 {
            arc += (positions[i] - positions[i - 1]).len();
        }
        let tan = if i == 0 {
            (positions[1] - positions[0]).norm()
        } else if i + 1 == n_samples {
            (positions[n_samples - 1] - positions[n_samples - 2]).norm()
        } else {
            (positions[i + 1] - positions[i - 1]).norm()
        };
        let nrm = if i == 0 {
            let ref_up = if tan.2.abs() > 0.9 {
                v(1.0, 0.0, 0.0)
            } else {
                v(0.0, 0.0, 1.0)
            };
            tan.cross(ref_up).norm()
        } else {
            // Parallel transport to avoid frame flips
            let proj = prev_nrm - tan * prev_nrm.dot(tan);
            if proj.len() > 1e-5 {
                proj.norm()
            } else {
                prev_nrm
            }
        };
        let bin = tan.cross(nrm).norm();
        prev_nrm = nrm;
        samples.push(CurveSample {
            pos: positions[i],
            tan,
            nrm,
            bin,
            arc,
        });
    }
    (samples, arc)
}

fn eval_curve(samples: &[CurveSample], total_len: f32, s: f32) -> (V, V, V, V) {
    let sc = s.clamp(0.0, total_len);
    let last = samples.len() - 1;
    if sc <= 0.0 {
        let c = &samples[0];
        return (c.pos, c.tan, c.nrm, c.bin);
    }
    if sc >= total_len {
        let c = &samples[last];
        return (c.pos, c.tan, c.nrm, c.bin);
    }
    // Binary search for segment containing sc
    let mut lo = 0usize;
    let mut hi = last;
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        if samples[mid].arc <= sc {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let a = &samples[lo];
    let b = &samples[hi];
    let t = ((sc - a.arc) / (b.arc - a.arc).max(1e-6)).clamp(0.0, 1.0);
    let pos = mixv(a.pos, b.pos, t);
    let tan = mixv(a.tan, b.tan, t).norm();
    let nrm = mixv(a.nrm, b.nrm, t).norm();
    let bin = tan.cross(nrm).norm();
    (pos, tan, nrm, bin)
}

pub(crate) fn render_river(
    cam: &CamRow,
    wd: usize,
    ht: usize,
    ft: f32,
    frame: f32,
    params: &Params,
) -> Vec<u8> {
    let on = sat(params.scalar("on", 1.0, frame));
    let fill = sat(params.scalar("fill", 1.0, frame));
    let width = params.scalar("width", 0.8, frame).max(0.0);
    if on <= 0.001 || fill <= 0.001 || width <= 0.001 {
        return vec![0u8; wd * ht * 4];
    }
    let speed = params.scalar("speed", 9.0, frame);
    let color = params.vec3("color", v(1.0, 0.72, 0.22), frame);
    let vein = sat(params.scalar("vein", 0.0, frame));
    let sparks_amt = sat(params.scalar("sparks", 0.8, frame));
    let seed = params.scalar("seed", 1.0, frame);
    let sd = (seed * 131.0).abs() as u32;

    let p0 = params.vec3("p0", v(0.0, 6.0, 9.0), frame);
    let p1 = params.vec3("p1", p0, frame);
    let p2 = params.vec3("p2", p1, frame);
    let p3 = params.vec3("p3", p2, frame);
    let p4 = params.vec3("p4", p3, frame);
    let p5 = params.vec3("p5", p4, frame);

    let raw_pts = [p0, p1, p2, p3, p4, p5];
    let (curve, total_len) = build_river_curve(&raw_pts, 64);
    if curve.len() < 2 || total_len < 1e-4 {
        return vec![0u8; wd * ht * 4];
    }

    let s_front = fill * total_len;
    let (f, r, u_cam, th) = cam_basis(cam);
    let asp = wd as f32 / ht as f32;
    let px_scale = (ht as f32 * 0.5) / th;
    let w_scale = wd as f32 / 540.0;

    // Color harmonies: keep red saturated crimson-red, gold rich molten gold, white luminous cool-white
    let col_max = color.0.max(color.1).max(color.2).max(1e-4);
    let col_norm = color * (1.0 / col_max);
    let hot_col = mixv(col_norm, v(1.0, 0.96, 0.90), 0.36);
    let deep_col = col_norm * 0.42;

    let mut segs: Vec<RiverSeg> = Vec::with_capacity(2800);

    // 1. Soft atmospheric outer glow (up to ~3 widths) & inner luminous body
    let glow_steps = 26usize;
    let glow_ds = s_front / glow_steps as f32;
    for i in 0..glow_steps {
        let sa = i as f32 * glow_ds;
        let sb = (i + 1) as f32 * glow_ds;
        let (pa, _, _, _) = eval_curve(&curve, total_len, sa);
        let (pb, _, _, _) = eval_curve(&curve, total_len, sb);
        let Some((ca, cb)) = clip_segment_near(pa, pb, cam.eye, f) else {
            continue;
        };
        let (ax, ay, za) = project_point(ca, cam.eye, f, r, u_cam, th, asp, wd, ht);
        let (bx, by, zb) = project_point(cb, cam.eye, f, r, u_cam, th, asp, wd, ht);
        let zm = 0.5 * (za + zb);
        let u_mid = ((sa + sb) * 0.5 / s_front.max(1e-4)).clamp(0.0, 1.0);
        let head_fade = if fill < 0.999 {
            ss(1.0, 0.90, u_mid)
        } else {
            1.0
        };
        let pulse = 0.84 + 0.16 * ((sa * 0.9 - speed * ft * 0.75) * 1.4).sin();

        // Wide soft outer halo (3 widths)
        let rad_outer = ((width * 1.45) / zm * px_scale).clamp(4.0 * w_scale, ht as f32 * 0.60);
        segs.push(RiverSeg {
            ax,
            ay,
            bx,
            by,
            rad: rad_outer,
            depth: zm + width * 0.8,
            alpha: (0.11 * pulse * head_fade * on).clamp(0.0, 0.22),
            col: col_norm * 0.88,
            is_vein: false,
            softness: 1.0,
            phase: sa,
            seed_f: seed,
        });

        // Inner volumetric mist core (keeps rich hue instead of blowing to white)
        let rad_inner = ((width * 0.56) / zm * px_scale).clamp(2.5 * w_scale, ht as f32 * 0.32);
        segs.push(RiverSeg {
            ax,
            ay,
            bx,
            by,
            rad: rad_inner,
            depth: zm + width * 0.28,
            alpha: (0.20 * pulse * head_fade * on).clamp(0.0, 0.34),
            col: mixv(col_norm, hot_col, 0.18),
            is_vein: false,
            softness: 0.75,
            phase: sa,
            seed_f: seed,
        });
    }

    // 2. 60 braided flowing strands with smooth curves, depth contrast, and bright travelling knots
    let strand_steps = 36usize;
    let ds = s_front / strand_steps as f32;
    let flow = speed * ft;

    for si in 0..60u32 {
        let b = si.wrapping_mul(19).wrapping_add(sd.wrapping_mul(37));
        let h_r = hash_u(b + 1);
        let h_phi = hash_u(b + 2);
        let h_tw = hash_u(b + 3);
        let h_br = hash_u(b + 4);
        let h_w = hash_u(b + 5);
        let h_spd = hash_u(b + 6);
        let h_wob = hash_u(b + 7);
        let h_knot = hash_u(b + 8);

        // Radial distribution: concentrated core + wide sweeping outer filaments
        let base_r = width * (0.04 + 0.48 * h_r.powf(0.84));
        let phi0 = h_phi * TAU;
        let tw_sign = if h_tw > 0.42 { 1.0 } else { -1.0 };
        let twist_rate = tw_sign * mix(0.32, 1.15, hash_u(b + 9));
        let strand_spd = mix(0.75, 1.38, h_spd);
        let strand_br = mix(0.24, 0.96, h_br.powf(0.90));
        let strand_w_world = width * mix(0.022, 0.068, h_w);
        let wobble_freq = mix(0.55, 1.35, h_wob);

        // Tint each strand for rich depth (never blowing out whole stream to pastel)
        let tint_t = hash_u(b + 10);
        let base_col = mixv(deep_col, mixv(col_norm, hot_col, 0.32), tint_t);

        let mut prev_p = v(0.0, 0.0, 0.0);
        let mut has_prev = false;
        for step in 0..=strand_steps {
            let s = (step as f32 * ds).min(s_front);
            let u_s = s / s_front.max(1e-4);
            let (pos, _, nrm, bin) = eval_curve(&curve, total_len, s);

            let travel = s - flow * strand_spd;
            let wave = 0.16 * (travel * wobble_freq * 0.6 + phi0).sin();
            let env_w = mix(0.92, 1.18, ss(0.0, 0.5, u_s))
                * mix(1.0, 0.72, ss(0.82, 1.0, u_s));
            let rad_local = base_r * env_w * (0.86 + 0.22 * (travel * 0.45 + h_wob * TAU).cos());
            let ang = phi0 + s * twist_rate - flow * 0.28 * tw_sign + wave;
            let cur_p = pos + (nrm * ang.cos() + bin * ang.sin()) * rad_local;

            if has_prev {
                if let Some((ca, cb)) = clip_segment_near(prev_p, cur_p, cam.eye, f) {
                    let (ax, ay, za) = project_point(ca, cam.eye, f, r, u_cam, th, asp, wd, ht);
                    let (bx, by, zb) = project_point(cb, cam.eye, f, r, u_cam, th, asp, wd, ht);
                    let zm = 0.5 * (za + zb);
                    let u_mid = ((step as f32 - 0.5) / strand_steps as f32).clamp(0.0, 1.0);
                    let head_env = if fill < 0.999 {
                        ss(1.0, 0.91, u_mid) * (1.0 + 0.50 * ss(0.86, 0.96, u_mid))
                    } else {
                        1.0
                    };
                    let start_env = ss(0.0, 0.04, u_mid);

                    // Distinct travelling bright knots moving down each strand
                    let knot_wave = (travel * mix(0.60, 1.25, h_knot) + h_knot * 19.0).sin();
                    let knot = ss(0.74, 0.995, knot_wave);
                    let knot2 = ss(0.86, 1.0, (travel * 1.85 + h_phi * 11.0).sin());
                    let k_boost = (knot * 1.15 + knot2 * 0.60).clamp(0.0, 1.35);

                    let rad_px = ((strand_w_world * (1.0 + 0.55 * knot)) / zm * px_scale)
                        .clamp(0.80 * w_scale, 30.0 * w_scale);
                    let col = mixv(base_col, hot_col, (0.08 + 0.68 * (k_boost / 1.35)).clamp(0.0, 0.78))
                        * (0.48 + 0.48 * strand_br + 0.58 * k_boost);
                    let alpha = ((0.18 + 0.42 * strand_br + 0.30 * knot) * head_env * start_env * on)
                        .clamp(0.0, 0.85);
                    segs.push(RiverSeg {
                        ax,
                        ay,
                        bx,
                        by,
                        rad: rad_px,
                        depth: zm,
                        alpha,
                        col,
                        is_vein: false,
                        softness: 0.16,
                        phase: travel,
                        seed_f: si as f32 * 3.7 + seed,
                    });
                }
            }
            prev_p = cur_p;
            has_prev = true;
        }
    }

    // 3. Twisted black smoky vein threads inside/around the river (for Sentry)
    if vein > 0.001 {
        let vein_steps = 36usize;
        let v_ds = s_front / vein_steps as f32;
        let n_veins = 16u32;
        for vi in 0..n_veins {
            let b = vi.wrapping_mul(29).wrapping_add(sd.wrapping_mul(53)).wrapping_add(7001);
            let base_r = width * mix(0.12, 0.46, hash_u(b + 1));
            let phi0 = hash_u(b + 2) * TAU;
            let tw_sign = if hash_u(b + 3) > 0.5 { 1.0 } else { -1.0 };
            let twist_rate = tw_sign * mix(0.75, 1.65, hash_u(b + 4));
            let v_spd = mix(0.55, 1.05, hash_u(b + 5));
            let v_w_world = width * mix(0.052, 0.115, hash_u(b + 6));
            let v_alpha_base = mix(0.72, 0.96, hash_u(b + 7));

            let mut prev_p = v(0.0, 0.0, 0.0);
            let mut has_prev = false;
            for step in 0..=vein_steps {
                let s = (step as f32 * v_ds).min(s_front);
                let u_s = s / s_front.max(1e-4);
                let (pos, _, nrm, bin) = eval_curve(&curve, total_len, s);
                let travel = s - flow * v_spd;
                let jitter = 0.24 * (travel * 1.15 + phi0 * 2.0).sin();
                let rad_local = base_r * (0.84 + 0.24 * (travel * 0.55 + vi as f32).cos())
                    * mix(1.0, 0.74, ss(0.84, 1.0, u_s));
                let ang = phi0 + s * twist_rate - flow * 0.24 * tw_sign + jitter;
                let cur_p = pos + (nrm * ang.cos() + bin * ang.sin()) * rad_local;

                if has_prev {
                    if let Some((ca, cb)) = clip_segment_near(prev_p, cur_p, cam.eye, f) {
                        let (ax, ay, za) = project_point(ca, cam.eye, f, r, u_cam, th, asp, wd, ht);
                        let (bx, by, zb) = project_point(cb, cam.eye, f, r, u_cam, th, asp, wd, ht);
                        let zm = 0.5 * (za + zb);
                        let u_mid = ((step as f32 - 0.5) / vein_steps as f32).clamp(0.0, 1.0);
                        let head_env = if fill < 0.999 { ss(1.0, 0.90, u_mid) } else { 1.0 };
                        let smoke_mod = 0.72 + 0.28 * (travel * 0.75 + vi as f32 * 1.7).sin();
                        let rad_px = (v_w_world * (0.88 + 0.28 * smoke_mod) / zm * px_scale)
                            .clamp(1.6 * w_scale, 38.0 * w_scale);
                        segs.push(RiverSeg {
                            ax,
                            ay,
                            bx,
                            by,
                            rad: rad_px,
                            depth: zm,
                            alpha: (v_alpha_base * smoke_mod * head_env * vein * on).clamp(0.0, 0.96),
                            col: v(0.010, 0.008, 0.014),
                            is_vein: true,
                            softness: 0.45,
                            phase: travel,
                            seed_f: vi as f32 * 5.3 + seed,
                        });
                    }
                }
                prev_p = cur_p;
                has_prev = true;
            }
        }
    }

    // Sort back-to-front so strands and smoky veins weave in true 3D depth order
    segs.sort_by(|a, b| b.depth.partial_cmp(&a.depth).unwrap_or(std::cmp::Ordering::Equal));

    // 4. Small stars / sparks leaving the river sideways
    let mut sparks: Vec<RiverSpark> = Vec::new();
    if sparks_amt > 0.001 {
        sparks.reserve(140);
        for i in 0..140u32 {
            let b = i.wrapping_mul(23).wrapping_add(sd.wrapping_mul(41)).wrapping_add(13001);
            let cycle = mix(0.65, 1.45, hash_u(b + 1));
            let phase = (ft + hash_u(b + 2) * cycle) / cycle;
            let gen = phase.floor() as u32;
            let age = phase.fract(); // 0..1

            let bg = b.wrapping_add(gen.wrapping_mul(97));
            let s0 = hash_u(bg + 1) * total_len;
            if s0 > s_front {
                continue;
            }
            let (base_p, tan, nrm, bin) = eval_curve(&curve, total_len, s0);
            let ang = hash_u(bg + 2) * TAU;
            let radial = nrm * ang.cos() + bin * ang.sin();
            let start_p = base_p + radial * (width * mix(0.18, 0.55, hash_u(bg + 3)));
            let out_spd = mix(0.65, 2.35, hash_u(bg + 4)) * width.max(0.4);
            let along_spd = mix(0.8, 2.8, hash_u(bg + 5)) * (speed / 9.0).max(0.2);

            let t_sec = age * cycle;
            let p_now = start_p
                + radial * (out_spd * t_sec)
                + tan * (along_spd * t_sec * 0.55)
                + v(0.0, 0.0, -0.55 * t_sec * t_sec);
            let dt = 0.032;
            let p_prev = start_p
                + radial * (out_spd * (t_sec - dt).max(0.0))
                + tan * (along_spd * (t_sec - dt).max(0.0) * 0.55)
                + v(0.0, 0.0, -0.55 * (t_sec - dt).max(0.0).powi(2));

            let Some((ca, cb)) = clip_segment_near(p_prev, p_now, cam.eye, f) else {
                continue;
            };
            let (ax, ay, _za) = project_point(ca, cam.eye, f, r, u_cam, th, asp, wd, ht);
            let (bx, by, zb) = project_point(cb, cam.eye, f, r, u_cam, th, asp, wd, ht);
            let zm = zb.max(NEAR_CLIP);
            let fade = ss(0.0, 0.10, age) * ss(1.0, 0.25, age);
            let twinkle = 0.65 + 0.35 * (age * 17.0 + hash_u(bg + 6) * TAU).sin();
            let rad_px = (mix(0.012, 0.032, hash_u(bg + 7)) / zm * px_scale)
                .clamp(0.9 * w_scale, 5.5 * w_scale);
            let scol = mixv(col_norm, v(1.0, 0.99, 0.96), mix(0.35, 0.92, hash_u(bg + 8)));
            sparks.push(RiverSpark {
                ax,
                ay,
                bx,
                by,
                rad: rad_px,
                alpha: (fade * twinkle * mix(0.55, 1.0, hash_u(bg + 9)) * sparks_amt * on).clamp(0.0, 0.95),
                col: scol * 1.35,
            });
        }
    }

    // Per-row binning for fast 1080x1920 rasterization
    let mut seg_bins: Vec<Vec<u32>> = vec![Vec::new(); ht];
    for (idx, s) in segs.iter().enumerate() {
        let pad = s.rad + 1.0;
        let ymin = (s.ay.min(s.by) - pad).floor().max(0.0) as isize;
        let ymax = (s.ay.max(s.by) + pad).ceil().min((ht - 1) as f32) as isize;
        let xmin = s.ax.min(s.bx) - pad;
        let xmax = s.ax.max(s.bx) + pad;
        if xmax < 0.0 || xmin > wd as f32 || ymax < ymin {
            continue;
        }
        for y in ymin..=ymax {
            seg_bins[y as usize].push(idx as u32);
        }
    }

    let mut spark_bins: Vec<Vec<u32>> = vec![Vec::new(); ht];
    for (idx, s) in sparks.iter().enumerate() {
        let pad = s.rad + 1.0;
        let ymin = (s.ay.min(s.by) - pad).floor().max(0.0) as isize;
        let ymax = (s.ay.max(s.by) + pad).ceil().min((ht - 1) as f32) as isize;
        let xmin = s.ax.min(s.bx) - pad;
        let xmax = s.ax.max(s.bx) + pad;
        if xmax < 0.0 || xmin > wd as f32 || ymax < ymin {
            continue;
        }
        for y in ymin..=ymax {
            spark_bins[y as usize].push(idx as u32);
        }
    }

    render_rows(wd, ht, |y, row| {
        let py_f = y as f32 + 0.5;
        let s_list = &seg_bins[y];
        let k_list = &spark_bins[y];
        if s_list.is_empty() && k_list.is_empty() {
            return;
        }
        for x in 0..wd {
            let px_f = x as f32 + 0.5;
            let mut pm = v(0.0, 0.0, 0.0);
            let mut a_acc = 0.0f32;

            for &idx in s_list {
                let s = &segs[idx as usize];
                let (d, _) = seg_dist(px_f, py_f, s.ax, s.ay, s.bx, s.by);
                if d >= s.rad {
                    continue;
                }
                let q = d / s.rad;
                if s.is_vein {
                    // Smoky dark thread: eats light beneath it cleanly with soft organic edges
                    let w = (1.0 - q * q).max(0.0);
                    let w_s = w * w * (3.0 - 2.0 * w);
                    let noise_mod = 0.72 + 0.28 * (px_f * 0.14 + py_f * 0.09 + s.phase * 1.4 + s.seed_f).sin();
                    let src_a = (s.alpha * w_s * noise_mod).clamp(0.0, 0.92);
                    pm = pm * (1.0 - src_a) + s.col * src_a;
                    a_acc = a_acc * (1.0 - src_a) + src_a;
                } else if s.softness > 0.5 {
                    // Soft glow: gentle gaussian-like falloff, additive-screened into light
                    let w = (-q * q * 3.2).exp() * (1.0 - q * q).max(0.0);
                    let src_a = (s.alpha * w).clamp(0.0, 0.5);
                    pm += s.col * (src_a * (1.0 - a_acc * 0.35));
                    a_acc = a_acc + src_a * (1.0 - a_acc);
                } else {
                    // Crisp braided strand: blend strongly over back strands to preserve depth & color saturation
                    let core = (-q * q * 6.2).exp();
                    let body = (1.0 - q).max(0.0);
                    let w = (core * 0.62 + body * body * 0.42).clamp(0.0, 1.0);
                    let src_a = (s.alpha * w).clamp(0.0, 0.88);
                    pm = pm * (1.0 - src_a * 0.72) + s.col * src_a;
                    a_acc = a_acc + src_a * (1.0 - a_acc);
                }
            }

            for &idx in k_list {
                let s = &sparks[idx as usize];
                let (d, _) = seg_dist(px_f, py_f, s.ax, s.ay, s.bx, s.by);
                if d >= s.rad {
                    continue;
                }
                let q = d / s.rad;
                let w = (-q * q * 4.5).exp() * (1.0 - q);
                let src_a = (s.alpha * w).clamp(0.0, 0.95);
                pm += s.col * src_a;
                a_acc = a_acc + src_a * (1.0 - a_acc);
            }

            if a_acc > 0.001 || pm.0 > 0.001 || pm.1 > 0.001 || pm.2 > 0.001 {
                let rgba = premul_to_straight_rgba(pm, a_acc.clamp(0.0, 1.0));
                row[x * 4..x * 4 + 4].copy_from_slice(&rgba);
            }
        }
    })
}

// =============================================================================
// 2. LIGHTFALL (woman's figure dissolving into rising swirling light flakes)
// =============================================================================

#[derive(Clone, Copy)]
struct LightFlake {
    sx: f32,
    sy: f32,
    rx: f32,
    ry: f32,
    depth: f32,
    alpha: f32,
    col: V,
    glow_r: f32,
}

/// Sample a recognizable feminine human silhouette surface (facing -Y, feet at z=0, height=1.0).
fn sample_woman_body(i: u32, sd: u32, h: f32, r_scale: f32) -> (V, f32) {
    let b = i.wrapping_mul(29).wrapping_add(sd.wrapping_mul(71)).wrapping_add(503);
    let u1 = hash_u(b + 1);
    let u2 = hash_u(b + 2);
    let u3 = hash_u(b + 3);
    let ang = u1 * TAU;
    let rx_unit = r_scale / 0.35; // 1.0 at default radius 0.35m

    let (x, y, z) = if i < 115 {
        // Head + subtle chin-length bob hair volume (z: 0.845..1.00)
        let theta = (u2 * 2.0 - 1.0).clamp(-1.0, 1.0);
        let ring = (1.0 - theta * theta).sqrt();
        let shell = mix(0.84, 1.02, u3);
        let is_hair = i >= 85;
        let rx = if is_hair { 0.078 } else { 0.062 } * h * rx_unit;
        let ry = if is_hair { 0.088 } else { 0.074 } * h;
        let rz = if is_hair { 0.090 } else { 0.082 } * h;
        let hx = rx * ring * ang.cos() * shell;
        let mut hy = ry * ring * ang.sin() * shell;
        let hz = (if is_hair { 0.922 } else { 0.926 }) * h + rz * theta * shell;
        if is_hair {
            // Keep hair mostly on back & sides of head, open face toward -Y
            if hy < -0.02 * h {
                hy = -hy * 0.5 + 0.015 * h;
            }
        }
        (hx, hy, hz)
    } else if i < 145 {
        // Neck (z: 0.795..0.855)
        let t = u2;
        let shell = mix(0.75, 1.0, u3);
        let rx = mix(0.040, 0.032, t) * h * rx_unit;
        let ry = mix(0.038, 0.032, t) * h;
        (rx * ang.cos() * shell, ry * ang.sin() * shell, mix(0.795, 0.855, t) * h)
    } else if i < 340 {
        // Upper torso: graceful feminine shoulders tapering to bust & ribcage (z: 0.635..0.810)
        let t = u2; // 0 = ribcage, 1 = shoulder line
        let bust = (-((t - 0.50) / 0.22).powi(2)).exp();
        let half_w = mix(0.098, 0.148, ss(0.0, 0.92, t)) * h * rx_unit;
        let half_d = (mix(0.068, 0.080, t) + 0.030 * bust) * h;
        let shell = mix(0.75, 1.0, u3);
        let y_shift = -0.022 * bust * h;
        (half_w * ang.cos() * shell, y_shift + half_d * ang.sin() * shell, mix(0.635, 0.810, t) * h)
    } else if i < 420 {
        // Narrow feminine waist (z: 0.550..0.640)
        let t = u2;
        let pinch = (-((t - 0.45) / 0.42).powi(2)).exp();
        let half_w = mix(0.116, 0.088, pinch) * h * rx_unit;
        let half_d = mix(0.072, 0.062, pinch) * h;
        let shell = mix(0.78, 1.0, u3);
        (half_w * ang.cos() * shell, half_d * ang.sin() * shell, mix(0.550, 0.640, t) * h)
    } else if i < 535 {
        // Rounded hips & pelvis (z: 0.455..0.560)
        let t = u2;
        let curve = (t * PI).sin();
        let half_w = mix(0.118, 0.148, curve) * h * rx_unit;
        let half_d = mix(0.076, 0.096, curve) * h;
        let shell = mix(0.76, 1.0, u3);
        let y_shift = 0.015 * curve * h;
        (half_w * ang.cos() * shell, y_shift + half_d * ang.sin() * shell, mix(0.455, 0.560, t) * h)
    } else if i < 675 {
        // Slender left & right arms (separated slightly from waist for clear silhouette)
        let side = if i < 605 { -1.0f32 } else { 1.0f32 };
        let t = u2; // 0 = shoulder, 1 = hand
        let (cx, cy, cz, arm_r) = if t < 0.48 {
            let k = t / 0.48;
            (
                side * mix(0.155, 0.205, k) * h * rx_unit,
                mix(0.005, 0.018, k) * h,
                mix(0.780, 0.625, k) * h,
                mix(0.033, 0.027, k) * h,
            )
        } else {
            let k = (t - 0.48) / 0.52;
            (
                side * mix(0.205, 0.238, k) * h * rx_unit,
                mix(0.018, -0.024, k) * h,
                mix(0.625, 0.465, k) * h,
                mix(0.027, 0.018, k) * h,
            )
        };
        let shell = mix(0.60, 1.0, u3);
        (cx + arm_r * ang.cos() * shell, cy + arm_r * ang.sin() * shell, cz)
    } else {
        // Graceful left & right legs (distinct thighs, calves, ankles with clear gap)
        let side = if i < 788 { -1.0f32 } else { 1.0f32 };
        let t = u2; // 0 = foot, 1 = hip
        let (cx, cy, leg_r) = if t < 0.48 {
            let k = t / 0.48;
            let calf = (-((k - 0.65) / 0.25).powi(2)).exp();
            (
                side * mix(0.062, 0.072, k) * h * rx_unit,
                mix(0.0, 0.008, calf) * h,
                (mix(0.022, 0.038, k) + 0.008 * calf) * h,
            )
        } else {
            let k = (t - 0.48) / 0.52;
            (
                side * mix(0.072, 0.082, k) * h * rx_unit,
                mix(-0.006, 0.0, k) * h,
                mix(0.038, 0.060, k) * h,
            )
        };
        let shell = mix(0.70, 1.0, u3);
        (cx + leg_r * ang.cos() * shell, cy + leg_r * ang.sin() * shell, mix(0.015, 0.475, t) * h)
    };

    let z_norm = (z / h.max(1e-4)).clamp(0.0, 1.0);
    (v(x, y, z), z_norm)
}

pub(crate) fn render_lightfall(
    cam: &CamRow,
    wd: usize,
    ht: usize,
    _ft: f32,
    frame: f32,
    params: &Params,
) -> Vec<u8> {
    let f0 = params.scalar("f0", 0.0, frame);
    let life = params.scalar("life", 32.0, frame).max(0.001);
    let amount = sat(params.scalar("amount", 1.0, frame));
    if amount <= 0.001 {
        return vec![0u8; wd * ht * 4];
    }
    let u_raw = (frame - f0) / life;
    if u_raw < 0.0 || u_raw >= 1.0 {
        return vec![0u8; wd * ht * 4];
    }
    let mode = params.scalar("mode", 0.0, frame);
    // mode 0 = apart (0 -> 1), mode 1 = gather (exact reverse 1 -> 0)
    let u_eff = if mode >= 0.5 { 1.0 - u_raw } else { u_raw };

    let center = params.vec3("center", v(0.0, 0.0, 0.0), frame);
    let height = params.scalar("height", 1.7, frame).max(0.1);
    let radius = params.scalar("radius", 0.35, frame).max(0.05);
    let rise = params.scalar("rise", 1.6, frame);
    let drift = params.vec3("drift", v(0.0, 0.0, 0.0), frame);
    let color = params.vec3("color", v(0.88, 0.94, 1.0), frame);
    let seed = params.scalar("seed", 1.0, frame);
    let sd = (seed * 149.0).abs() as u32;

    let (f, r, u_cam, th) = cam_basis(cam);
    let asp = wd as f32 / ht as f32;
    let px_scale = (ht as f32 * 0.5) / th;
    let w_scale = wd as f32 / 540.0;

    let hot_col = mixv(color, v(1.0, 0.99, 0.96), 0.72);
    let mut flakes: Vec<LightFlake> = Vec::with_capacity(900);

    for i in 0..900u32 {
        let b = i.wrapping_mul(37).wrapping_add(sd.wrapping_mul(67)).wrapping_add(19001);
        let (local_p, z_norm) = sample_woman_body(i, sd, height, radius);

        // Leave from the head downward: head releases near u=0.04, feet near u=0.46
        let h_delay = hash_u(b + 1);
        let u_start = ((1.0 - z_norm) * 0.42 + h_delay * 0.14 + 0.02).clamp(0.0, 0.75);
        // Each flake dies after 10-20 frames once it leaves
        let du_life = mix(10.0, 20.0, hash_u(b + 2)) / life;

        let (p, alpha, scale_mul, heat) = if u_eff < u_start {
            // Still resting on the woman's body surface with gentle living shimmer
            let breath = 0.008 * (u_eff * TAU * 1.3 + h_delay * TAU).sin();
            let shimmer = 0.78 + 0.22 * (u_eff * 24.0 + i as f32 * 1.7).sin();
            let wp = center + local_p + v(0.0, breath, 0.0);
            (wp, shimmer * 0.92, 1.0, 0.15)
        } else {
            let age = (u_eff - u_start) / du_life;
            if age >= 1.0 {
                continue;
            }
            // First slowly, then swirling upward as rising sparks
            let slow_fast = 0.28 * age + 0.72 * age * age;
            let swirl_dir = if hash_u(b + 3) > 0.5 { 1.0 } else { -1.0 };
            let swirl_ang = swirl_dir * mix(1.4, 3.8, hash_u(b + 4)) * age * age;
            let r_expand = mix(0.18, 0.92, hash_u(b + 5)) * slow_fast;
            let r0 = v(local_p.0, local_p.1, 0.0);
            let r_rot = if r0.len() > 1e-4 {
                let (sn, cs) = swirl_ang.sin_cos();
                v(r0.0 * cs - r0.1 * sn, r0.0 * sn + r0.1 * cs, 0.0)
                    + r0.norm() * r_expand
            } else {
                v(swirl_ang.cos() * r_expand, swirl_ang.sin() * r_expand, 0.0)
            };
            let dz = rise * mix(0.65, 1.38, hash_u(b + 6)) * slow_fast;
            let wp = center + v(r_rot.0, r_rot.1, local_p.2 + dz) + drift * slow_fast;

            let release_flash = ss(0.0, 0.08, age) * (1.0 - ss(0.08, 0.26, age));
            let fade_out = ss(1.0, 0.28, age);
            let twinkle = 0.72 + 0.28 * (age * 22.0 + h_delay * TAU).sin();
            let a = (fade_out * twinkle * (0.85 + 0.35 * release_flash)).clamp(0.0, 1.0);
            let sc = mix(1.12, 0.58, age);
            (wp, a, sc, (0.25 + 0.75 * release_flash + 0.35 * age).clamp(0.0, 1.0))
        };

        let (sx, sy, z) = project_point(p, cam.eye, f, r, u_cam, th, asp, wd, ht);
        if z < NEAR_CLIP || z > 60.0 {
            continue;
        }
        let base_world_r = mix(0.0065, 0.0145, hash_u(b + 7)) * scale_mul;
        let rx_px = ((base_world_r / z) * px_scale).clamp(1.0 * w_scale, 5.8 * w_scale);
        let ry_px = rx_px * mix(0.62, 1.32, hash_u(b + 8));
        let glow_r = rx_px * 2.15;
        if sx + glow_r < 0.0 || sx - glow_r > wd as f32 || sy + glow_r < 0.0 || sy - glow_r > ht as f32 {
            continue;
        }
        let col = mixv(color, hot_col, heat * 0.85) * (0.95 + 0.42 * heat);
        flakes.push(LightFlake {
            sx,
            sy,
            rx: rx_px,
            ry: ry_px,
            depth: z,
            alpha: (alpha * 0.86 * amount).clamp(0.0, 1.0),
            col,
            glow_r,
        });
    }

    flakes.sort_by(|a, b| b.depth.partial_cmp(&a.depth).unwrap_or(std::cmp::Ordering::Equal));

    let mut bins: Vec<Vec<u32>> = vec![Vec::new(); ht];
    for (idx, fl) in flakes.iter().enumerate() {
        let pad = fl.glow_r + 1.0;
        let ymin = (fl.sy - pad).floor().max(0.0) as isize;
        let ymax = (fl.sy + pad).ceil().min((ht - 1) as f32) as isize;
        if ymax < ymin {
            continue;
        }
        for y in ymin..=ymax {
            bins[y as usize].push(idx as u32);
        }
    }

    render_rows(wd, ht, |y, row| {
        let py_f = y as f32 + 0.5;
        let list = &bins[y];
        if list.is_empty() {
            return;
        }
        for x in 0..wd {
            let px_f = x as f32 + 0.5;
            let mut pm = v(0.0, 0.0, 0.0);
            let mut a_acc = 0.0f32;
            for &idx in list {
                let fl = &flakes[idx as usize];
                let dx = px_f - fl.sx;
                let dy = py_f - fl.sy;
                let d2 = dx * dx + dy * dy;
                let g2 = fl.glow_r * fl.glow_r;
                if d2 >= g2 {
                    continue;
                }
                let q_ell = ((dx / fl.rx).powi(2) + (dy / fl.ry).powi(2)).sqrt();
                let core = ss(1.0, 0.18, q_ell);
                let halo = (-d2 / (g2 * 0.24)).exp() * 0.34;
                let w = (core + halo).clamp(0.0, 1.0);
                let src_a = (fl.alpha * w).clamp(0.0, 0.96);
                pm = pm * (1.0 - src_a * 0.35) + fl.col * src_a;
                a_acc = a_acc + src_a * (1.0 - a_acc);
            }
            if a_acc > 0.001 || pm.0 > 0.001 || pm.1 > 0.001 || pm.2 > 0.001 {
                let rgba = premul_to_straight_rgba(pm, a_acc.clamp(0.0, 1.0));
                row[x * 4..x * 4 + 4].copy_from_slice(&rgba);
            }
        }
    })
}

// =============================================================================
// 3. GHOSTRUSH (human-like blue-white wisps flying in curved streams + flash)
// =============================================================================

#[derive(Clone, Copy)]
struct GhostWisp {
    sx: f32,
    sy: f32,
    fwd_x: f32,
    fwd_y: f32,
    scale_px: f32,
    depth: f32,
    alpha: f32,
    col: V,
    variant: u8,
    phase: f32,
    min_y: isize,
    max_y: isize,
    min_x: isize,
    max_x: isize,
}

#[derive(Clone, Copy)]
struct ArrivalFlash {
    sx: f32,
    sy: f32,
    rad: f32,
    alpha: f32,
    col: V,
}

#[inline(always)]
fn eval_ghost_wisp(s: f32, t: f32, variant: u8, phase: f32) -> (f32, f32) {
    // s runs along motion (+ forward = head, - backward = tail), t is lateral
    // Organic swept shoulders curving seamlessly into ragged ghostly tail ribbons (no sword crossguard).
    let (head_s, head_r, sh_s, sh_w, tail_len, lean) = match variant {
        0 => (0.34, 0.135, 0.08, 0.23, 1.18, 0.06),
        1 => (0.32, 0.128, 0.09, 0.25, 1.34, -0.05),
        2 => (0.36, 0.140, 0.07, 0.21, 1.06, 0.04),
        3 => (0.33, 0.132, 0.10, 0.24, 1.26, -0.07),
        4 => (0.31, 0.142, 0.06, 0.22, 1.38, 0.08),
        _ => (0.35, 0.130, 0.09, 0.26, 1.14, -0.04),
    };

    // 1. Distinct glowing human-like head
    let dh = ((s - head_s) / (head_r * 1.16)).powi(2) + (t / (head_r * 0.90)).powi(2);
    let head = (-dh * 2.4).exp() * 1.15;

    // 2. Narrow neck pinch separating head from shoulders
    let neck = (-((s - (head_s + sh_s) * 0.5) / 0.095).powi(2) - (t / 0.082).powi(2)).exp() * 0.52;

    // 3. Swept-back cloak shoulders (curved arch instead of flat horizontal bar)
    let arch_s = sh_s - 0.85 * t * t;
    let sh_d = ((s - arch_s) / 0.14).powi(2) + (t / sh_w).powi(2);
    let shoulders = (-sh_d * 2.0).exp() * 0.94;

    // 4. Organic ragged torn tail tapering back from the shoulders
    let mut tail = 0.0f32;
    let mut tail_core = 0.0f32;
    if s < sh_s + 0.05 && s > -tail_len {
        let u = ((sh_s + 0.05 - s) / (tail_len + sh_s + 0.05)).clamp(0.0, 1.0);
        let taper = (1.0 - u).powf(0.82);
        let sway = (u * 4.4 - phase * 3.2).sin() * 0.11 * u + lean * u * u;
        let width_here = mix(sh_w * 0.92, 0.065, u.powf(0.85));

        let d_body = (t - sway).abs() / width_here.max(0.03);
        let shroud = (-d_body * d_body * 1.9).exp() * taper * 0.82;

        // Soft organic wisps/tears (low-freq split so it looks like torn smoke, not comb stripes)
        let wisp_a = 0.5 + 0.5 * ((t - sway) / width_here.max(0.04) * 5.2 + u * 3.4 + phase * 1.2).sin();
        let wisp_b = 0.5 + 0.5 * ((t + sway * 0.5) / width_here.max(0.04) * 3.1 - u * 4.8 - phase * 0.7).cos();
        let tear = (wisp_a * 0.6 + wisp_b * 0.4).clamp(0.0, 1.0);
        let tear_mask = mix(1.0, ss(0.16, 0.86, tear), ss(0.14, 0.58, u));
        let seam_fade = ss(sh_s + 0.05, sh_s - 0.14, s);
        tail = shroud * tear_mask * seam_fade;
        tail_core = (-d_body * d_body * 5.2).exp() * taper * (1.0 - u) * seam_fade * 0.45;
    }

    let density = (head + neck + shoulders + tail).clamp(0.0, 1.35);
    let core = (head * 0.82 + shoulders * 0.36 + tail_core).clamp(0.0, 1.15);
    (density, core)
}

pub(crate) fn render_ghostrush(
    cam: &CamRow,
    wd: usize,
    ht: usize,
    _ft: f32,
    frame: f32,
    params: &Params,
) -> Vec<u8> {
    let f0 = params.scalar("f0", 0.0, frame);
    let life = params.scalar("life", 48.0, frame).max(0.001);
    let count = params.scalar("count", 100.0, frame);
    let size = params.scalar("size", 0.55, frame).max(0.0);
    if frame < f0 || frame >= f0 + life || count <= 0.0 || size <= 0.001 {
        return vec![0u8; wd * ht * 4];
    }

    let from = params.vec3("from", v(-4.0, 14.0, 5.0), frame);
    let to = params.vec3("to", v(0.0, 10.0, 2.0), frame);
    let spread = params.scalar("spread", 3.5, frame).max(0.0);
    let color = params.vec3("color", v(0.35, 0.72, 1.0), frame);
    let seed = params.scalar("seed", 1.0, frame);
    let sd = (seed * 163.0).abs() as u32;

    let (f, r, u_cam, th) = cam_basis(cam);
    let asp = wd as f32 / ht as f32;
    let px_scale = (ht as f32 * 0.5) / th;
    let w_scale = wd as f32 / 540.0;

    let n = (count.round() as usize).clamp(0, 600);
    let main_dir = (to - from).norm();
    let ref_up = if main_dir.2.abs() > 0.9 {
        v(1.0, 0.0, 0.0)
    } else {
        v(0.0, 0.0, 1.0)
    };
    let side_a = main_dir.cross(ref_up).norm();
    let side_b = main_dir.cross(side_a).norm();
    let hot_col = mixv(color, v(0.88, 0.96, 1.0), 0.56);

    let mut wisps: Vec<GhostWisp> = Vec::with_capacity(n);
    let mut flashes: Vec<ArrivalFlash> = Vec::new();

    let bezier = |p0: V, p1: V, p2: V, u: f32| -> V {
        let iu = 1.0 - u;
        p0 * (iu * iu) + p1 * (2.0 * iu * u) + p2 * (u * u)
    };

    for i in 0..n as u32 {
        let b = i.wrapping_mul(43).wrapping_add(sd.wrapping_mul(89)).wrapping_add(27001);
        let u_start = mix(0.0, 0.52, hash_u(b + 1));
        let u_dur = mix(0.26, 0.56, hash_u(b + 2));
        let u_arr = (u_start + u_dur).min(0.96);

        let t_start = f0 + u_start * life;
        let t_arr = f0 + u_arr * life;

        // 2-frame arrival flash at `to`
        if frame >= t_arr && frame < t_arr + 2.0 {
            let f_age = (frame - t_arr) / 2.0; // 0..1 over 2 frames
            let f_off = (side_a * (hash_u(b + 11) - 0.5) + side_b * (hash_u(b + 12) - 0.5))
                * (size * 0.35);
            let fp = to + f_off;
            let (fx, fy, fz) = project_point(fp, cam.eye, f, r, u_cam, th, asp, wd, ht);
            if fz >= NEAR_CLIP && fz < 120.0 {
                let rad = ((size * 0.85 * (0.65 + 0.75 * f_age)) / fz * px_scale)
                    .clamp(3.0 * w_scale, 80.0 * w_scale);
                flashes.push(ArrivalFlash {
                    sx: fx,
                    sy: fy,
                    rad,
                    alpha: (1.0 - f_age).powf(0.85) * 0.88,
                    col: hot_col * 1.5,
                });
            }
        }

        if frame < t_start || frame >= t_arr {
            continue;
        }
        let u_fly = ((frame - t_start) / (t_arr - t_start).max(1e-4)).clamp(0.0, 1.0);

        // Start point in cloud around `from`
        let sa = hash_u(b + 3) * TAU;
        let sr = spread * hash_u(b + 4).sqrt();
        let sz_off = (hash_u(b + 5) - 0.5) * spread * 0.9;
        let p0 = from + (side_a * sa.cos() + side_b * sa.sin()) * sr + main_dir * sz_off;

        // Curved midpoint bending smoothly into `to`
        let bend_ang = hash_u(b + 6) * TAU;
        let bend_r = spread * mix(0.35, 1.25, hash_u(b + 7));
        let p1 = mixv(p0, to, mix(0.32, 0.62, hash_u(b + 8)))
            + (side_a * bend_ang.cos() + side_b * bend_ang.sin()) * bend_r;

        let p_now = bezier(p0, p1, to, u_fly);
        let p_next = bezier(p0, p1, to, (u_fly + 0.03).min(1.0));
        let (sx, sy, z) = project_point(p_now, cam.eye, f, r, u_cam, th, asp, wd, ht);
        if z < NEAR_CLIP || z > 120.0 {
            continue;
        }
        let (nx, ny, nz) = project_point(p_next, cam.eye, f, r, u_cam, th, asp, wd, ht);
        let (mut fwd_x, mut fwd_y) = if nz >= NEAR_CLIP {
            (nx - sx, ny - sy)
        } else {
            (0.0, -1.0)
        };
        let flen = (fwd_x * fwd_x + fwd_y * fwd_y).sqrt();
        if flen < 1e-4 {
            fwd_x = 0.0;
            fwd_y = -1.0;
        } else {
            fwd_x /= flen;
            fwd_y /= flen;
        }

        let w_size = size * mix(0.76, 1.32, hash_u(b + 9));
        let scale_px = ((w_size / z) * px_scale).clamp(4.5 * w_scale, 95.0 * w_scale);
        let pad = scale_px * 1.48;
        let min_x = (sx - pad).floor().max(0.0) as isize;
        let max_x = (sx + pad).ceil().min((wd - 1) as f32) as isize;
        let min_y = (sy - pad).floor().max(0.0) as isize;
        let max_y = (sy + pad).ceil().min((ht - 1) as f32) as isize;
        if max_x < min_x || max_y < min_y {
            continue;
        }

        // Brighter when near, gentle fade in at start and squeeze into flash at end
        let near_boost = (1.0 / (0.30 + z * 0.055)).clamp(0.45, 1.55);
        let env = ss(0.0, 0.14, u_fly) * ss(1.0, 0.88, u_fly);
        let alpha = (env * mix(0.48, 0.88, hash_u(b + 10)) * near_boost).clamp(0.0, 0.94);

        wisps.push(GhostWisp {
            sx,
            sy,
            fwd_x,
            fwd_y,
            scale_px,
            depth: z,
            alpha,
            col: mixv(color, hot_col, mix(0.15, 0.55, hash_u(b + 13))),
            variant: (i % 6) as u8,
            phase: u_fly * 4.2 + hash_u(b + 14) * TAU,
            min_y,
            max_y,
            min_x,
            max_x,
        });
    }

    wisps.sort_by(|a, b| b.depth.partial_cmp(&a.depth).unwrap_or(std::cmp::Ordering::Equal));

    let mut wisp_bins: Vec<Vec<u32>> = vec![Vec::new(); ht];
    for (idx, w) in wisps.iter().enumerate() {
        for y in w.min_y..=w.max_y {
            wisp_bins[y as usize].push(idx as u32);
        }
    }

    let mut flash_bins: Vec<Vec<u32>> = vec![Vec::new(); ht];
    for (idx, fl) in flashes.iter().enumerate() {
        let pad = fl.rad + 1.0;
        let ymin = (fl.sy - pad).floor().max(0.0) as isize;
        let ymax = (fl.sy + pad).ceil().min((ht - 1) as f32) as isize;
        if ymax < ymin {
            continue;
        }
        for y in ymin..=ymax {
            flash_bins[y as usize].push(idx as u32);
        }
    }

    render_rows(wd, ht, |y, row| {
        let py_f = y as f32 + 0.5;
        let w_list = &wisp_bins[y];
        let f_list = &flash_bins[y];
        if w_list.is_empty() && f_list.is_empty() {
            return;
        }
        for x in 0..wd {
            let px_f = x as f32 + 0.5;
            let mut pm = v(0.0, 0.0, 0.0);
            let mut a_acc = 0.0f32;

            for &idx in w_list {
                let w = &wisps[idx as usize];
                let xi = x as isize;
                if xi < w.min_x || xi > w.max_x {
                    continue;
                }
                let dx = px_f - w.sx;
                let dy = py_f - w.sy;
                let inv_sc = 1.0 / w.scale_px;
                let s = (dx * w.fwd_x + dy * w.fwd_y) * inv_sc;
                let t = (-dx * w.fwd_y + dy * w.fwd_x) * inv_sc;
                if s > 0.68 || s < -1.42 || t.abs() > 0.62 {
                    continue;
                }
                let (dens, core) = eval_ghost_wisp(s, t, w.variant, w.phase);
                if dens <= 0.01 {
                    continue;
                }
                let src_a = (dens * w.alpha * 0.72).clamp(0.0, 0.92);
                let src_col = mixv(w.col, hot_col, (core * 0.75).clamp(0.0, 0.85)) * (0.85 + 0.45 * core);
                pm = pm * (1.0 - src_a * 0.52) + src_col * src_a;
                a_acc = a_acc + src_a * (1.0 - a_acc);
            }

            for &idx in f_list {
                let fl = &flashes[idx as usize];
                let dx = px_f - fl.sx;
                let dy = py_f - fl.sy;
                let d2 = dx * dx + dy * dy;
                let r2 = fl.rad * fl.rad;
                if d2 >= r2 {
                    continue;
                }
                let q = (d2 / r2).sqrt();
                let w = (-q * q * 6.5).exp() * (1.0 - q);
                let src_a = (fl.alpha * w).clamp(0.0, 0.95);
                pm += fl.col * src_a;
                a_acc = a_acc + src_a * (1.0 - a_acc);
            }

            if a_acc > 0.001 || pm.0 > 0.001 || pm.1 > 0.001 || pm.2 > 0.001 {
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
            eye: v(0.6, -4.0, 1.2),
            tgt: v(0.0, 3.2, 3.5),
            fov: 60.0,
            roll: 0.0,
        }
    }

    fn all_transparent(rgba: &[u8]) -> bool {
        rgba.iter().skip(3).step_by(4).all(|&a| a == 0)
    }

    #[test]
    fn river_off_values() {
        let cam = test_cam();
        let (w, h) = (54, 96);
        let p_on = parse_params("river", "p0 0 6 9\np1 0 3.2 1.75\non 0\nfill 1").unwrap();
        assert!(all_transparent(&render_effect("river", &cam, w, h, 4.0, &p_on).unwrap()));
        let p_fill = parse_params("river", "p0 0 6 9\np1 0 3.2 1.75\non 1\nfill 0").unwrap();
        assert!(all_transparent(&render_effect("river", &cam, w, h, 4.0, &p_fill).unwrap()));
    }

    #[test]
    fn lightfall_off_values() {
        let cam = CamRow {
            frame: 0,
            eye: v(0.0, -3.5, 1.0),
            tgt: v(0.0, 0.0, 1.0),
            fov: 46.0,
            roll: 0.0,
        };
        let (w, h) = (54, 96);
        let p = parse_params("lightfall", "f0 10\nlife 32\namount 1").unwrap();
        assert!(all_transparent(&render_effect("lightfall", &cam, w, h, 9.5, &p).unwrap()));
        assert!(all_transparent(&render_effect("lightfall", &cam, w, h, 42.0, &p).unwrap()));
        let p_zero = parse_params("lightfall", "f0 0\nlife 32\namount 0").unwrap();
        assert!(all_transparent(&render_effect("lightfall", &cam, w, h, 8.0, &p_zero).unwrap()));
    }

    #[test]
    fn ghostrush_off_values() {
        let cam = CamRow {
            frame: 0,
            eye: v(0.0, -2.0, 2.0),
            tgt: v(0.0, 10.0, 2.5),
            fov: 50.0,
            roll: 0.0,
        };
        let (w, h) = (54, 96);
        let p = parse_params("ghostrush", "f0 10\nlife 48\ncount 100").unwrap();
        assert!(all_transparent(&render_effect("ghostrush", &cam, w, h, 9.9, &p).unwrap()));
        assert!(all_transparent(&render_effect("ghostrush", &cam, w, h, 58.0, &p).unwrap()));
        let p_zero = parse_params("ghostrush", "f0 0\nlife 48\ncount 0").unwrap();
        assert!(all_transparent(&render_effect("ghostrush", &cam, w, h, 10.0, &p_zero).unwrap()));
    }

    #[test]
    fn story_alone_equals_range() {
        let cam = CamRow {
            frame: 0,
            eye: v(0.6, -4.0, 1.2),
            tgt: v(0.0, 3.2, 2.8),
            fov: 58.0,
            roll: 0.0,
        };
        let (w, h) = (54, 96);
        let fb = w * h * 4;
        for (eff, ptxt, t) in [
            ("river", "p0 0 6 9\np1 0 3.2 1.75\non 1\nfill 1\nvein 0.5", 5.0),
            ("lightfall", "center 0 2 0.2\nf0 0\nlife 32\namount 1", 5.0),
            ("ghostrush", "from -3 10 4\nto 1 8 2\nf0 0\nlife 48\ncount 80", 12.0),
        ] {
            let p = parse_params(eff, ptxt).unwrap();
            let alone = render_effect(eff, &cam, w, h, t, &p).unwrap();
            let mut range = Vec::with_capacity(fb * 3);
            for fr in (t as i32 - 1)..=(t as i32 + 1) {
                range.extend_from_slice(&render_effect(eff, &cam, w, h, fr as f64, &p).unwrap());
            }
            assert_eq!(alone, &range[fb..fb * 2], "determinism failed for {eff}");
        }
    }

    #[test]
    fn story_fractional_time() {
        let cam = CamRow {
            frame: 0,
            eye: v(0.6, -4.0, 1.2),
            tgt: v(0.0, 3.2, 2.8),
            fov: 58.0,
            roll: 0.0,
        };
        let (w, h) = (54, 96);
        for (eff, ptxt, t1, t2) in [
            ("river", "p0 0 6 9\np1 0 3.2 1.75\non 1\nfill 1", 6.25, 6.75),
            ("lightfall", "center 0 2 0.2\nf0 0\nlife 32\namount 1", 8.25, 8.75),
            ("ghostrush", "from -3 10 4\nto 1 8 2\nf0 0\nlife 48\ncount 80", 14.25, 14.75),
        ] {
            let p = parse_params(eff, ptxt).unwrap();
            let a = render_effect(eff, &cam, w, h, t1, &p).unwrap();
            let b = render_effect(eff, &cam, w, h, t2, &p).unwrap();
            assert_eq!(a.len(), w * h * 4);
            assert_ne!(a, b, "fractional time should advance {eff}");
        }
    }

    #[test]
    fn lightfall_modes_are_reverse() {
        let cam = CamRow {
            frame: 0,
            eye: v(0.0, -3.6, 1.1),
            tgt: v(0.0, 0.0, 1.1),
            fov: 48.0,
            roll: 0.0,
        };
        let (w, h) = (54, 96);
        let p0 = parse_params("lightfall", "center 0 0 0\nf0 0\nlife 32\namount 1\nmode 0\nseed 3").unwrap();
        let p1 = parse_params("lightfall", "center 0 0 0\nf0 0\nlife 32\namount 1\nmode 1\nseed 3").unwrap();
        for u in [0.125_f64, 0.25, 0.5, 0.75, 0.875] {
            let a = render_effect("lightfall", &cam, w, h, u * 32.0, &p0).unwrap();
            let b = render_effect("lightfall", &cam, w, h, (1.0 - u) * 32.0, &p1).unwrap();
            assert_eq!(a, b, "mode 0 at u={u} != mode 1 at 1-u");
            assert!(!all_transparent(&a), "expected visible lightfall at u={u}");
        }
    }

    #[test]
    fn story_unknown_key_rejected() {
        assert!(parse_params("river", "bogus 1.0").is_err());
        assert!(parse_params("river", "p6 0 0 0").is_err());
        assert!(parse_params("lightfall", "bogus 1.0").is_err());
        assert!(parse_params("lightfall", "intensity 1.0").is_err());
        assert!(parse_params("ghostrush", "bogus 1.0").is_err());
        assert!(parse_params("ghostrush", "speed 2.0").is_err());
    }
}
