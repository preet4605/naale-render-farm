//! Set C: Inserts, macro hardware, holograms, visor HUD, silhouettes, and cosmic shots.
//! Shots: 8, 9, 11, 22, 23, 24, 25, 30, 43, 44, 46 (reuses shot_42).
use crate::antman::*;
use crate::engine::*;
use crate::m::*;
use crate::shots::Ctx;
use std::f32::consts::{PI, TAU};

pub fn render(c: &Ctx) -> Vec<u8> {
    match c.shot {
        8 => shot_08(c),
        9 => shot_09(c),
        11 => shot_11(c),
        22 => shot_22(c),
        23 => shot_23(c),
        24 => shot_24(c),
        25 => shot_25(c),
        30 => shot_30(c),
        43 => shot_43(c),
        44 => shot_44(c),
        46 => shot_42(c),
        _ => vec![0u8; c.w * c.h * 3],
    }
}

// ---------------------------------------------------------------------------
// Shared private helpers (fire/volume, ray_line, 2D stroke font, rot helpers)
// ---------------------------------------------------------------------------

#[inline(always)]
fn seg2(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let pax = p.0 - a.0;
    let pay = p.1 - a.1;
    let bax = b.0 - a.0;
    let bay = b.1 - a.1;
    let denom = (bax * bax + bay * bay).max(1e-9);
    let h = sat((pax * bax + pay * bay) / denom);
    let dx = pax - bax * h;
    let dy = pay - bay * h;
    (dx * dx + dy * dy).sqrt()
}

fn glyph_segs(ch: char) -> &'static [((f32, f32), (f32, f32))] {
    match ch {
        '0' => &[
            ((0.15, 0.1), (0.85, 0.1)),
            ((0.85, 0.1), (0.85, 0.9)),
            ((0.85, 0.9), (0.15, 0.9)),
            ((0.15, 0.9), (0.15, 0.1)),
            ((0.18, 0.15), (0.82, 0.85)),
        ],
        '1' => &[
            ((0.28, 0.72), (0.55, 0.9)),
            ((0.55, 0.9), (0.55, 0.1)),
            ((0.25, 0.1), (0.85, 0.1)),
        ],
        '2' => &[
            ((0.15, 0.76), (0.30, 0.9)),
            ((0.30, 0.9), (0.72, 0.9)),
            ((0.72, 0.9), (0.85, 0.74)),
            ((0.85, 0.74), (0.85, 0.56)),
            ((0.85, 0.56), (0.15, 0.1)),
            ((0.15, 0.1), (0.85, 0.1)),
        ],
        '3' => &[
            ((0.15, 0.86), (0.78, 0.86)),
            ((0.78, 0.86), (0.85, 0.68)),
            ((0.85, 0.68), (0.68, 0.52)),
            ((0.34, 0.52), (0.68, 0.52)),
            ((0.68, 0.52), (0.85, 0.34)),
            ((0.85, 0.34), (0.75, 0.1)),
            ((0.75, 0.1), (0.15, 0.1)),
        ],
        '4' => &[
            ((0.72, 0.1), (0.72, 0.9)),
            ((0.72, 0.9), (0.12, 0.34)),
            ((0.12, 0.34), (0.90, 0.34)),
        ],
        'A' => &[
            ((0.12, 0.1), (0.50, 0.9)),
            ((0.50, 0.9), (0.88, 0.1)),
            ((0.26, 0.38), (0.74, 0.38)),
        ],
        'I' => &[
            ((0.28, 0.9), (0.72, 0.9)),
            ((0.50, 0.9), (0.50, 0.1)),
            ((0.28, 0.1), (0.72, 0.1)),
        ],
        'L' => &[
            ((0.20, 0.9), (0.20, 0.1)),
            ((0.20, 0.1), (0.85, 0.1)),
        ],
        'R' => &[
            ((0.18, 0.1), (0.18, 0.9)),
            ((0.18, 0.9), (0.72, 0.9)),
            ((0.72, 0.9), (0.84, 0.72)),
            ((0.84, 0.72), (0.72, 0.52)),
            ((0.72, 0.52), (0.18, 0.52)),
            ((0.48, 0.52), (0.85, 0.1)),
        ],
        'S' => &[
            ((0.84, 0.80), (0.70, 0.9)),
            ((0.70, 0.9), (0.26, 0.9)),
            ((0.26, 0.9), (0.15, 0.72)),
            ((0.15, 0.72), (0.26, 0.54)),
            ((0.26, 0.54), (0.74, 0.46)),
            ((0.74, 0.46), (0.85, 0.28)),
            ((0.85, 0.28), (0.70, 0.1)),
            ((0.70, 0.1), (0.24, 0.1)),
            ((0.24, 0.1), (0.15, 0.22)),
        ],
        'U' => &[
            ((0.18, 0.9), (0.18, 0.24)),
            ((0.18, 0.24), (0.32, 0.1)),
            ((0.32, 0.1), (0.68, 0.1)),
            ((0.68, 0.1), (0.82, 0.24)),
            ((0.82, 0.24), (0.82, 0.9)),
        ],
        'V' => &[
            ((0.14, 0.9), (0.50, 0.1)),
            ((0.50, 0.1), (0.86, 0.9)),
        ],
        '%' => &[
            ((0.16, 0.12), (0.84, 0.88)),
            ((0.16, 0.84), (0.34, 0.84)),
            ((0.34, 0.84), (0.34, 0.66)),
            ((0.34, 0.66), (0.16, 0.66)),
            ((0.16, 0.66), (0.16, 0.84)),
            ((0.66, 0.34), (0.84, 0.34)),
            ((0.84, 0.34), (0.84, 0.16)),
            ((0.84, 0.16), (0.66, 0.16)),
            ((0.66, 0.16), (0.66, 0.34)),
        ],
        _ => &[],
    }
}

/// Distance from 2D point `(x, y)` to centered text string where each char cell is `w x h` with pitch `w * 1.25`.
fn text_d(x: f32, y: f32, s: &str, ch_w: f32, ch_h: f32) -> f32 {
    let n = s.chars().count() as f32;
    if n <= 0. {
        return 1e9;
    }
    let pitch = ch_w * 1.25;
    let total_w = (n - 1.) * pitch + ch_w;
    let x0 = -total_w * 0.5;
    let y0 = -ch_h * 0.5;
    let mut best = 1e9f32;
    for (i, ch) in s.chars().enumerate() {
        let cx = x0 + i as f32 * pitch;
        let lx = (x - cx) / ch_w;
        let ly = (y - y0) / ch_h;
        if lx < -0.35 || lx > 1.35 || ly < -0.35 || ly > 1.35 {
            continue;
        }
        for &(a, b) in glyph_segs(ch) {
            best = best.min(seg2((lx, ly), a, b));
        }
    }
    best * ch_w.min(ch_h)
}

#[inline(always)]
fn shake(ft: f32, seed: f32, k: f32) -> f32 {
    noise(v(ft * 9., seed, k)) - 0.5
}

fn fire_col(k: f32) -> V {
    mixv(
        v(0.9, 0.10, 0.01),
        mixv(v(3.0, 1.0, 0.18), v(7.0, 6.2, 5.2), ss(0.45, 0.85, k)),
        ss(0.08, 0.45, k),
    )
}

fn volume(o: V, d: V, a: f32, b: f32, n: i32, gain: f32, den: impl Fn(V) -> f32) -> V {
    if b <= a {
        return v(0., 0., 0.);
    }
    let st = (b - a) / n as f32;
    let mut out = v(0., 0., 0.);
    let mut tr = 1.0f32;
    let j = hash((d.0 * 9e4) as i32, (d.1 * 9e4) as i32, (d.2 * 9e4) as i32);
    for i in 0..n {
        let k = den(o + d * (a + st * (i as f32 + j)));
        if k <= 0.003 {
            continue;
        }
        let ab = 1. - (-k * st * gain).exp();
        out += fire_col(k) * (tr * ab);
        tr *= 1. - ab;
        if tr < 0.03 {
            break;
        }
    }
    out
}

fn ray_line(o: V, d: V, a: V, l: V) -> (f32, f32) {
    let w = o - a;
    let b = d.dot(l);
    let dd = d.dot(w);
    let e = l.dot(w);
    let q = (1. - b * b).max(1e-5);
    let t = (b * e - dd) / q;
    let s = e + b * t;
    ((o + d * t - (a + l * s)).len(), t)
}

fn rot_y(p: V, a: f32) -> V {
    let (s, c) = a.sin_cos();
    v(p.0 * c + p.2 * s, p.1, -p.0 * s + p.2 * c)
}

// ---------------------------------------------------------------------------
// SHOT 8: Doom's steel gauntlet turns brass lock ring; emerald traces light up
// ---------------------------------------------------------------------------

const M_STEEL_BLK: u8 = 10;
const M_BRASS_RING: u8 = 11;
const M_GAUNTLET: u8 = 12;
const M_CUFF: u8 = 13;
const M_JOINT_RING: u8 = 14;
const M_TRACE: u8 = 15;

struct Set08 {
    gaunt: Group,
    joints: Vec<(V, V, f32)>,
    cuff_a: V,
    cuff_b: V,
    ring_ang: f32,
    pulse_r: f32,
    pulse_on: f32,
}

impl Set08 {
    fn trace_dist(x: f32, z: f32) -> (f32, f32) {
        let mut best = 1e9f32;
        let mut best_r = 0.0f32;
        for i in 0..8 {
            let a = i as f32 * (TAU / 8.0) + 0.19;
            let (sn, cs) = a.sin_cos();
            // Radial segment from ring edge (0.075) to 0.155, then jog 22 deg outward
            let p0 = (cs * 0.072, sn * 0.072);
            let p1 = (cs * 0.140, sn * 0.140);
            let a2 = a + if i % 2 == 0 { 0.36 } else { -0.36 };
            let p2 = (p1.0 + a2.cos() * 0.15, p1.1 + a2.sin() * 0.15);
            let d1 = seg2((x, z), p0, p1);
            let d2 = seg2((x, z), p1, p2);
            let d = d1.min(d2);
            if d < best {
                best = d;
                best_r = (x * x + z * z).sqrt();
            }
        }
        (best, best_r)
    }
}

impl World for Set08 {
    fn map(&self, p: V) -> (f32, u8) {
        // Dark steel block top at y = 0
        let block = rbx(p - v(0., -0.055, 0.), v(0.28, 0.055, 0.28), 0.008);
        let mut best = (block, M_STEEL_BLK);

        // Recessed circuit trace groove on top surface
        if p.1 > -0.015 && p.1 < 0.025 {
            let r = (p.0 * p.0 + p.2 * p.2).sqrt();
            if r > 0.070 && r < 0.28 {
                let (td, _) = Self::trace_dist(p.0, p.2);
                if td < 0.0036 && p.1 < 0.0015 {
                    let floor_d = (p.1 + 0.0018).max(td - 0.0032);
                    if floor_d < best.0 {
                        best = (best.0.max(0.0018 - td.max(0.)), M_STEEL_BLK);
                    }
                    if td < 0.0028 && p.1 < 0.0025 {
                        best = (p.1.abs().min(0.0025 - p.1), M_TRACE);
                    }
                }
            }
        }

        // Brass lock ring (outer 0.075, inner 0.052, height 0.024, 12 notches)
        let r = (p.0 * p.0 + p.2 * p.2).sqrt();
        if r < 0.10 && p.1 > -0.02 && p.1 < 0.05 {
            let ang = p.2.atan2(p.0) - self.ring_ang;
            let notch = (ang * 12.0).cos();
            let outer_r = 0.075 - 0.0045 * ss(0.35, 0.90, notch);
            let ring_rad = (r - outer_r).max(0.052 - r);
            let ring_d = ring_rad.max((p.1 - 0.012).abs() - 0.012) - 0.0015;
            if ring_d < best.0 {
                best = (ring_d, M_BRASS_RING);
            }
            // Inner recessed core
            let core_d = cyl(p - v(0., 0.004, 0.), 0.051, 0.005);
            if core_d < best.0 {
                best = (core_d, M_STEEL_BLK);
            }
        }

        // Gauntlet group
        if let Some(gd) = self.gaunt.map(p, best.0) {
            let m = match gd.1 {
                SUIT | RED | GUN => M_GAUNTLET,
                _ => gd.1,
            };
            if gd.0 < best.0 {
                best = (gd.0, m);
            }
        }

        // Plate rings on finger joints
        for &(c, ax, rad) in &self.joints {
            let q = p - c;
            if q.len() > rad + 0.02 {
                continue;
            }
            let h = q.dot(ax);
            let pr = (q - ax * h).len();
            let jr = (pr - rad).abs().max(h.abs() - 0.0032) - 0.0012;
            if jr < best.0 {
                best = (jr, M_JOINT_RING);
            }
        }

        // Green cloth cuff at wrist
        let cuff = cap_d(p, &cap_new(self.cuff_a, self.cuff_b, 0.036, 0.044));
        if cuff < best.0 {
            best = (cuff, M_CUFF);
        }

        best
    }

    fn mat(&self, p: V, _n: V, m: u8) -> Mat {
        match m {
            M_STEEL_BLK => {
                let sc = fbm(v(p.0 * 90., p.1 * 30., p.2 * 90.), 2);
                let (td, tr) = Self::trace_dist(p.0, p.2);
                let mut e = v(0., 0., 0.);
                if self.pulse_on > 0. && tr > 0.072 && td < 0.0042 {
                    let wave = ss(0.06, 0.0, (tr - self.pulse_r).abs());
                    let trail = ss(self.pulse_r + 0.02, self.pulse_r - 0.08, tr) * 0.55;
                    let k = (wave + trail).min(1.2) * self.pulse_on * ss(0.0042, 0.0010, td);
                    e = v(0.05, 2.2, 0.6) * k;
                }
                Mat {
                    a: v(0.045, 0.048, 0.054) * mix(0.75, 1.15, sc),
                    ro: mix(0.32, 0.50, sc),
                    sp: 0.35,
                    e,
                    refl: 0.06,
                }
            }
            M_TRACE => {
                let tr = (p.0 * p.0 + p.2 * p.2).sqrt();
                let wave = ss(0.055, 0.0, (tr - self.pulse_r).abs());
                let trail = ss(self.pulse_r + 0.02, self.pulse_r - 0.12, tr) * 0.65;
                let k = (wave + trail).min(1.2) * self.pulse_on;
                Mat {
                    a: v(0.02, 0.05, 0.03),
                    ro: 0.22,
                    sp: 0.20,
                    e: v(0.05, 2.2, 0.6) * k,
                    refl: 0.,
                }
            }
            M_BRASS_RING => {
                let pat = fbm(p * 85., 2);
                let mut e = v(0., 0., 0.);
                if self.pulse_on > 0. {
                    let glow_in = ss(0.058, 0.052, (p.0 * p.0 + p.2 * p.2).sqrt());
                    e = v(0.05, 1.8, 0.45) * (glow_in * self.pulse_on * 0.55);
                }
                Mat {
                    a: v(0.46, 0.33, 0.12) * mix(0.78, 1.12, pat),
                    ro: mix(0.24, 0.40, pat),
                    sp: 0.55,
                    e,
                    refl: 0.12,
                }
            }
            M_GAUNTLET | M_JOINT_RING => {
                let sc = fbm(v(p.0 * 140., p.1 * 60., p.2 * 140.), 2);
                let scratch = ss(0.62, 0.85, noise(v(p.0 * 280., p.1 * 45., p.2 * 280.)));
                let col = if m == M_JOINT_RING {
                    v(0.13, 0.135, 0.145)
                } else {
                    v(0.10, 0.105, 0.11)
                };
                Mat {
                    a: col * mix(0.82, 1.28, scratch.max(sc * 0.5)),
                    ro: mix(0.26, 0.44, sc * (1. - 0.5 * scratch)),
                    sp: 0.45,
                    e: v(0., 0., 0.),
                    refl: 0.10,
                }
            }
            M_CUFF => {
                let weave = 0.5 + 0.5 * (p.0 * 480.).sin() * (p.2 * 480.).sin();
                Mat {
                    a: v(0.032, 0.105, 0.048) * mix(0.82, 1.12, weave),
                    ro: 0.86,
                    sp: 0.03,
                    e: v(0., 0., 0.),
                    refl: 0.,
                }
            }
            _ => Mat {
                a: v(0.05, 0.05, 0.05),
                ro: 0.5,
                sp: 0.04,
                e: v(0., 0., 0.),
                refl: 0.,
            },
        }
    }

    fn bump(&self, p: V, m: u8) -> f32 {
        match m {
            M_GAUNTLET | M_JOINT_RING => {
                0.0005 * noise(v(p.0 * 260., p.1 * 50., p.2 * 260.))
            }
            M_STEEL_BLK => 0.0003 * noise(v(p.0 * 120., p.1 * 40., p.2 * 120.)),
            M_CUFF => 0.0006 * (p.0 * 500.).sin() * (p.2 * 500.).sin(),
            _ => 0.,
        }
    }

    fn sky(&self, _d: V) -> V {
        v(0.004, 0.005, 0.008)
    }

    fn glow(&self, o: V, d: V, tmax: f32) -> V {
        if self.pulse_on <= 0.01 {
            return v(0., 0., 0.);
        }
        // Subtle emerald halo rising from the ring rim after 3rd turn
        if d.1.abs() < 1e-4 {
            return v(0., 0., 0.);
        }
        let t = (0.012 - o.1) / d.1;
        if t < 0.01 || t > tmax {
            return v(0., 0., 0.);
        }
        let p = o + d * t;
        let r = (p.0 * p.0 + p.2 * p.2).sqrt();
        let ring_g = ss(0.025, 0.0, (r - self.pulse_r).abs()) * 0.22;
        let core_g = ss(0.085, 0.055, r) * 0.16;
        v(0.05, 2.2, 0.6) * ((ring_g + core_g) * self.pulse_on)
    }
}

fn shot_08(c: &Ctx) -> Vec<u8> {
    let ft = c.f as f32 / 24.0;
    // Three 30-degree turns at 9.75, 10.35, 10.95
    let t1 = eout(9.75, 9.95, ft);
    let t2 = eout(10.35, 10.55, ft);
    let t3 = eout(10.95, 11.15, ft);
    let ring_ang = (t1 + t2 + t3) * (PI / 6.0);

    let pulse_on = ss(10.95, 11.12, ft);
    let pulse_r = 0.074 + (ft - 10.95).max(0.0) * 0.24;

    // Gauntlet hovering right above the ring, gripping its outer rim
    let hand_rot = ring_ang * 0.65;
    let wrist_dir = v(hand_rot.sin(), 0., -hand_rot.cos()).norm();
    let wrist_pos = wrist_dir * 0.088 + v(0., 0.088, 0.);
    let hand_f = (-wrist_dir * 0.72 + v(0., -0.69, 0.)).norm();
    let hand_n = (wrist_dir * 0.69 + v(0., -0.72, 0.)).norm();
    let h = Hand {
        pos: wrist_pos,
        f: hand_f,
        n: hand_n,
        curl: [0.68, 0.78, 0.82, 0.80, 0.76],
        spread: 0.08,
        thumb: 0.35,
    };
    let gaunt = Group::new(glove(&h, true), 0.006);

    // Plate rings along finger joints
    let mut joints = Vec::new();
    let sd = hand_f.cross(hand_n).norm();
    for i in 0..4 {
        let o = (1.5 - i as f32) * 0.0205;
        let base = wrist_pos + hand_f * (0.088 - [0.004, 0., 0.003, 0.012][i]) + sd * o;
        let a0 = (1.5 - i as f32) * h.spread;
        let cu = h.curl[i + 1];
        let l = [0.040, 0.045, 0.042, 0.033][i];
        let mut d = (hand_f + sd * a0).norm();
        let ax = d.cross(hand_n).norm();
        let mut p = base;
        let mut r = 0.0092 * 1.12;
        for k in 0..2 {
            d = d.rot(ax, cu * [0.75, 1.05][k]);
            let q = p + d * (l * [1., 0.66][k]);
            joints.push((q, d, r * 1.08));
            p = q;
            r *= 0.9;
        }
    }
    let cuff_a = wrist_pos - hand_f * 0.022;
    let cuff_b = wrist_pos - hand_f * 0.145;

    let world = Set08 {
        gaunt,
        joints,
        cuff_a,
        cuff_b,
        ring_ang,
        pulse_r,
        pulse_on,
    };

    // Camera 0.50 m away (widened from 0.38 for 9:16 framing), 35 degrees above, then tilts along traces after 10.95
    let elev = 35.0f32.to_radians();
    let tilt_u = ss(10.95, 11.75, ft);
    let cam = v(
        0.04 + 0.03 * tilt_u + 0.003 * shake(ft, 8.1, 1.0),
        0.50 * elev.sin() - 0.04 * tilt_u,
        0.50 * elev.cos() + 0.02 * tilt_u,
    );
    let tgt = mixv(v(0.0, 0.018, 0.0), v(0.03, 0.0, 0.11), tilt_u);

    let key_c = mixv(v(0.75, 0.85, 1.0) * 0.25, v(0.18, 1.45, 0.55) * 1.1, pulse_on);
    let lights = vec![
        Light {
            p: v(-0.28, 0.24, 0.18),
            c: key_c,
            dir: v(1., -0.7, -0.5).norm(),
            ci: -2.,
            co: -2.,
            soft: 10.,
            fog: 0.,
            skip: 0.02,
        },
        Light {
            p: v(0.22, 0.18, -0.24),
            c: v(0.55, 0.72, 1.0) * 0.12,
            dir: v(-0.6, -0.5, 0.8).norm(),
            ci: -2.,
            co: -2.,
            soft: 8.,
            fog: 0.,
            skip: 0.02,
        },
        Light {
            p: v(0.0, 0.06, 0.02),
            c: v(0.05, 2.2, 0.6) * (0.28 * pulse_on),
            dir: v(0., -1., 0.),
            ci: -2.,
            co: -2.,
            soft: 6.,
            fog: 0.08 * pulse_on,
            skip: 0.01,
        },
    ];

    let view = View {
        cam,
        tgt,
        fov: 38.,
        focus: (tgt - cam).len(),
        dof: 0.008,
        amb: v(0.004, 0.005, 0.007),
        exposure: 1.0,
        tmax: 4.0,
        frame: c.f,
        lights,
        parts: vec![],
        ..View::default()
    };
    frame(&world, &view, c.w, c.h)
}

// ---------------------------------------------------------------------------
// SHOT 9: Hologram cutaway of cannon — plug, line, barrel, red line & figure
// ---------------------------------------------------------------------------

struct Set09 {
    t: f32,
    plane_ang: f32,
}

impl World for Set09 {
    fn map(&self, p: V) -> (f32, u8) {
        let q = rot_y(p, -self.plane_ang);
        (q.2.abs(), 1)
    }

    fn mat(&self, p: V, _n: V, _m: u8) -> Mat {
        let q = rot_y(p, -self.plane_ang);
        let x = q.0;
        let y = q.1;

        let cyan = v(0.42, 1.35, 1.65);
        let red = v(2.6, 0.14, 0.08);
        let mut e = v(0.008, 0.016, 0.024);

        // Subtle grid
        let gx = ((x + 1.0) * 16.0).fract();
        let gy = ((y + 1.0) * 16.0).fract();
        let grid = ss(0.035, 0.0, gx.min(1. - gx)).max(ss(0.035, 0.0, gy.min(1. - gy)));
        e += v(0.03, 0.10, 0.14) * grid;

        // Scanlines
        let scan = 0.86 + 0.14 * (y * 220.0 + self.t * 14.0).sin();

        // Cannon cutaway centered in upper-middle (y0 = 0.07)
        let cy = 0.07;
        // Plug on the left
        let plug_x = -0.155;
        let plug_d = seg2((x, y), (plug_x - 0.024, cy - 0.035), (plug_x + 0.024, cy - 0.035))
            .min(seg2((x, y), (plug_x + 0.024, cy - 0.035), (plug_x + 0.024, cy + 0.035)))
            .min(seg2((x, y), (plug_x + 0.024, cy + 0.035), (plug_x - 0.024, cy + 0.035)))
            .min(seg2((x, y), (plug_x - 0.024, cy + 0.035), (plug_x - 0.024, cy - 0.035)))
            .min(seg2((x, y), (plug_x - 0.042, cy - 0.016), (plug_x - 0.024, cy - 0.016)))
            .min(seg2((x, y), (plug_x - 0.042, cy + 0.016), (plug_x - 0.024, cy + 0.016)));

        // Barrel outline on the right (long horizontal cutaway)
        let bx0 = -0.020;
        let bx1 = 0.175;
        let bh = 0.052;
        let barrel_d = seg2((x, y), (bx0, cy - bh), (bx1, cy - bh))
            .min(seg2((x, y), (bx0, cy + bh), (bx1, cy + bh)))
            .min(seg2((x, y), (bx0, cy - bh), (bx0, cy + bh)))
            .min(seg2((x, y), (bx1, cy - bh), (bx1, cy - bh * 0.45)))
            .min(seg2((x, y), (bx1, cy + bh), (bx1, cy + bh * 0.45)))
            .min(seg2((x, y), (bx0 + 0.04, cy - bh), (bx0 + 0.04, cy - bh * 0.72)))
            .min(seg2((x, y), (bx0 + 0.04, cy + bh), (bx0 + 0.04, cy + bh * 0.72)))
            .min(seg2((x, y), (bx0 + 0.09, cy - bh), (bx0 + 0.09, cy - bh * 0.72)))
            .min(seg2((x, y), (bx0 + 0.09, cy + bh), (bx0 + 0.09, cy + bh * 0.72)));

        let holo_d = plug_d.min(barrel_d);
        e += cyan * (ss(0.0045, 0.0010, holo_d) * 1.15);

        // Connecting feed line from plug to human figure inside barrel
        let fx = 0.115;
        let lx0 = plug_x + 0.024;
        let lx1 = fx - 0.012;
        let line_d = seg2((x, y), (lx0, cy), (lx1, cy));
        let prog = ss(0.4, 1.6, self.t);
        let red_x = mix(lx0, lx1, prog);
        let line_m = ss(0.0055, 0.0012, line_d);
        let is_red = ss(red_x + 0.004, red_x - 0.004, x);
        e += mixv(cyan, red, is_red) * (line_m * 1.35);

        // Small standing human figure outline inside the barrel on the right
        let head = ((x - fx).powi(2) + (y - (cy + 0.024)).powi(2)).sqrt() - 0.009;
        let fig_d = head.abs()
            .min(seg2((x, y), (fx, cy + 0.015), (fx, cy - 0.009)))
            .min(seg2((x, y), (fx - 0.013, cy + 0.008), (fx + 0.013, cy + 0.008)))
            .min(seg2((x, y), (fx - 0.013, cy + 0.008), (fx - 0.015, cy - 0.006)))
            .min(seg2((x, y), (fx + 0.013, cy + 0.008), (fx + 0.015, cy - 0.006)))
            .min(seg2((x, y), (fx, cy - 0.009), (fx - 0.010, cy - 0.032)))
            .min(seg2((x, y), (fx, cy - 0.009), (fx + 0.010, cy - 0.032)));

        let b1 = ss(1.60, 1.64, self.t) * (1. - ss(1.78, 1.82, self.t));
        let b2 = ss(1.90, 1.94, self.t) * (1. - ss(2.08, 2.12, self.t));
        let fig_red = (b1 + b2).max(ss(1.58, 1.62, self.t) * 0.35);
        let fig_col = mixv(cyan, red * 1.35, fig_red);
        e += fig_col * (ss(0.0042, 0.0010, fig_d) * 1.3);

        // Moving pulse dot on line during 0.4..1.6
        if self.t >= 0.4 && self.t <= 1.65 {
            let pd = ((x - red_x).powi(2) + (y - cy).powi(2)).sqrt();
            e += red * (ss(0.014, 0.0, pd) * 1.8);
        }

        // Outer frame brackets
        let fr_d = seg2((x, y), (-0.19, 0.20), (-0.14, 0.20))
            .min(seg2((x, y), (-0.19, 0.20), (-0.19, 0.15)))
            .min(seg2((x, y), (0.19, 0.20), (0.14, 0.20)))
            .min(seg2((x, y), (0.19, 0.20), (0.19, 0.15)))
            .min(seg2((x, y), (-0.19, -0.08), (-0.14, -0.08)))
            .min(seg2((x, y), (-0.19, -0.08), (-0.19, -0.03)))
            .min(seg2((x, y), (0.19, -0.08), (0.14, -0.08)))
            .min(seg2((x, y), (0.19, -0.08), (0.19, -0.03)));
        e += cyan * (ss(0.0032, 0.0008, fr_d) * 0.5);

        Mat {
            a: v(0., 0., 0.),
            ro: 1.,
            sp: 0.,
            e: e * scan,
            refl: 0.,
        }
    }
}

fn shot_09(c: &Ctx) -> Vec<u8> {
    let plane_ang = mix(-4.0, 4.0, ss(0., 1., c.u)).to_radians();
    let world = Set09 { t: c.t, plane_ang };
    let view = View {
        cam: v(0., 0.02, 1.25),
        tgt: v(0., 0.02, 0.0),
        fov: 38.,
        focus: 1.25,
        dof: 0.004,
        amb: v(0., 0., 0.),
        exposure: 1.0,
        tmax: 3.0,
        frame: c.f,
        lights: vec![],
        parts: vec![],
        ..View::default()
    };
    frame(&world, &view, c.w, c.h)
}

// ---------------------------------------------------------------------------
// SHOT 11: Inside the visor — SURVIVAL 41%, 12%, 3%, 0% + circular gauge
// ---------------------------------------------------------------------------

struct Set11 {
    ft: f32,
}

impl World for Set11 {
    fn map(&self, p: V) -> (f32, u8) {
        (p.2.abs(), 1)
    }

    fn mat(&self, p: V, _n: V, _m: u8) -> Mat {
        let x = p.0;
        let y = p.1;
        // Aspect-corrected blurred copper glow behind visor
        let bg_r = ((x * 2.2).powi(2) + ((y - 0.04) * 1.8).powi(2)).sqrt();
        let copper = v(0.75, 0.30, 0.10) * (0.42 * (-bg_r * 5.2).exp() + 0.08 * fbm(v(x * 7., y * 7., self.ft * 0.25), 2));
        let mut e = copper;

        // Curved dark red-tinted visor frame at edges
        let edge_r = (x * x * 14.0 + y * y * 4.5).sqrt();
        let frame_k = ss(0.70, 1.02, edge_r);
        e = mixv(e, v(0.18, 0.015, 0.012), frame_k * 0.88);

        // Select survival stage by film time: 15.65, 15.95, 16.25, 16.55
        let (label, frac, num_col) = if self.ft < 15.95 {
            ("41%", 0.41, v(2.8, 2.9, 3.1))
        } else if self.ft < 16.25 {
            ("12%", 0.12, v(2.8, 2.9, 3.1))
        } else if self.ft < 16.55 {
            ("3%", 0.03, v(2.8, 2.9, 3.1))
        } else {
            ("0%", 0.00, v(4.2, 0.18, 0.08))
        };

        // Thin circular gauge centered in upper half (cy = 0.065)
        let cy = 0.065;
        let gx = x;
        let gy = y - cy;
        let gr = (gx * gx + gy * gy).sqrt();
        let ring_r = 0.145;
        let ring_d = (gr - ring_r).abs();
        let ang = gauge_angle(gx, gy); // 0 at top, clockwise
        let gauge_col = if frac > 0.01 { v(1.9, 2.1, 2.4) } else { v(3.6, 0.15, 0.08) };
        let on_arc = if ang / TAU <= frac + 0.005 { 1.0 } else { 0.18 };
        e += gauge_col * (ss(0.0045, 0.0012, ring_d) * on_arc);

        // SURVIVAL label above center
        let d_lbl = text_d(gx, gy - 0.055, "SURVIVAL", 0.020, 0.032);
        e += v(2.0, 2.1, 2.3) * ss(0.0038, 0.0009, d_lbl);

        // Large percentage number
        let d_num = text_d(gx, gy + 0.015, label, 0.050, 0.090);
        e += num_col * ss(0.0072, 0.0018, d_num);

        Mat {
            a: v(0., 0., 0.),
            ro: 1.,
            sp: 0.,
            e,
            refl: 0.,
        }
    }
}

fn shot_11(c: &Ctx) -> Vec<u8> {
    let ft = c.f as f32 / 24.0;
    let world = Set11 { ft };
    let view = View {
        cam: v(0.002 * shake(ft, 11.1, 1.0), 0.002 * shake(ft, 11.2, 2.0), 1.0),
        tgt: v(0., 0., 0.),
        fov: 38.,
        focus: 1.0,
        dof: 0.005,
        amb: v(0., 0., 0.),
        exposure: 1.0,
        tmax: 3.0,
        frame: c.f,
        lights: vec![],
        parts: vec![],
        ..View::default()
    };
    frame(&world, &view, c.w, c.h)
}

// ---------------------------------------------------------------------------
// SHOT 22: Four vials standing upright on black glossy plane
// ---------------------------------------------------------------------------

const M_GLOSS_FLOOR: u8 = 20;
const M_VIAL_GLASS: u8 = 21;
const M_VIAL_CAP: u8 = 22;

struct Set22 {
    ft: f32,
    lit: [f32; 4],
}

impl Set22 {
    const XS: [f32; 4] = [-0.051, -0.017, 0.017, 0.051];

    fn closest_vial(&self, p: V) -> usize {
        let mut best = 0;
        let mut bd = 1e9f32;
        for (i, &vx) in Self::XS.iter().enumerate() {
            let d = (p.0 - vx).abs();
            if d < bd {
                bd = d;
                best = i;
            }
        }
        best
    }
}

impl World for Set22 {
    fn map(&self, p: V) -> (f32, u8) {
        let mut best = (p.1, M_GLOSS_FLOOR);
        for &vx in &Self::XS {
            let q = p - v(vx, 0.023, 0.);
            if q.len() > 0.08 {
                continue;
            }
            let r = (q.0 * q.0 + q.2 * q.2).sqrt();
            let tube = (r - 0.008).max(q.1.abs() - 0.023) - 0.0008;
            let cap_bot = (r - 0.0092).max((q.1 + 0.020).abs() - 0.0040) - 0.0008;
            let cap_top = (r - 0.0092).max((q.1 - 0.020).abs() - 0.0040) - 0.0008;
            let cap_d = cap_bot.min(cap_top);
            if tube < best.0 {
                best = (tube, M_VIAL_GLASS);
            }
            if cap_d < best.0 {
                best = (cap_d, M_VIAL_CAP);
            }
        }
        best
    }

    fn mat(&self, p: V, _n: V, m: u8) -> Mat {
        match m {
            M_GLOSS_FLOOR => Mat {
                a: v(0.008, 0.008, 0.010),
                ro: 0.06,
                sp: 0.06,
                e: v(0., 0., 0.),
                refl: 0.35,
            },
            M_VIAL_CAP => Mat {
                a: v(0.55, 0.56, 0.60),
                ro: 0.20,
                sp: 0.65,
                e: v(0., 0., 0.),
                refl: 0.16,
            },
            M_VIAL_GLASS => {
                let idx = self.closest_vial(p);
                let l = self.lit[idx];
                let ang = (p.2).atan2(p.0 - Self::XS[idx]);
                let swirl = 0.5 + 0.5 * (p.1 * 210.0 + ang * 2.0 - self.ft * 2.4).sin();
                let rich = 0.58 + 0.68 * mix(swirl, fbm(p * 180. + v(0., -self.ft * 0.6, 0.), 2), 0.55);
                Mat {
                    a: v(0.28, 0.006, 0.008),
                    ro: 0.06,
                    sp: 0.08,
                    e: v(1.6, 0.025, 0.018) * (l * rich),
                    refl: 0.22,
                }
            }
            _ => Mat {
                a: v(0.02, 0.02, 0.02),
                ro: 0.5,
                sp: 0.04,
                e: v(0., 0., 0.),
                refl: 0.,
            },
        }
    }

    fn sky(&self, _d: V) -> V {
        v(0.003, 0.003, 0.005)
    }

    fn glow(&self, o: V, d: V, tmax: f32) -> V {
        let mut out = v(0., 0., 0.);
        for (i, &vx) in Self::XS.iter().enumerate() {
            if self.lit[i] <= 0.01 {
                continue;
            }
            let (dist, t) = ray_line(o, d, v(vx, 0.023, 0.), v(0., 1., 0.));
            if t > 0.01 && t < tmax + 0.04 {
                let p = o + d * t;
                let vy = (p.1 - 0.023).abs();
                if vy < 0.038 {
                    let g = (-(dist * dist) / 0.00055).exp() * ss(0.038, 0.016, vy);
                    out += v(2.2, 0.04, 0.03) * (g * 0.22 * self.lit[i]);
                }
            }
        }
        out
    }
}

fn shot_22(c: &Ctx) -> Vec<u8> {
    let ft = c.f as f32 / 24.0;
    let on = [37.4f32, 37.8, 38.2, 38.6];
    let lit = [
        ss(on[0], on[0] + 0.125, ft),
        ss(on[1], on[1] + 0.125, ft),
        ss(on[2], on[2] + 0.125, ft),
        ss(on[3], on[3] + 0.125, ft),
    ];
    let world = Set22 { ft, lit };

    let sx = mix(-0.030, 0.030, ss(0., 1., c.u));
    let cam = v(sx, 0.035, 0.46);
    let tgt = v(sx * 0.35, 0.020, 0.0);

    let mut lights = vec![
        Light {
            p: v(-0.08, 0.26, -0.14),
            c: v(0.85, 0.90, 1.0) * 0.20,
            dir: (v(0., 0.02, 0.) - v(-0.08, 0.26, -0.14)).norm(),
            ci: -2.,
            co: -2.,
            soft: 12.,
            fog: 0.,
            skip: 0.01,
        },
        Light {
            p: v(0.10, 0.10, 0.18),
            c: v(1.0, 0.95, 0.90) * 0.06,
            dir: v(-0.5, -0.4, -0.8).norm(),
            ci: -2.,
            co: -2.,
            soft: 8.,
            fog: 0.,
            skip: 0.01,
        },
    ];
    for (i, &vx) in Set22::XS.iter().enumerate() {
        if lit[i] > 0.01 {
            lights.push(Light {
                p: v(vx, 0.024, 0.018),
                c: v(1.6, 0.04, 0.03) * (0.045 * lit[i]),
                dir: v(0., -1., -0.3).norm(),
                ci: -2.,
                co: -2.,
                soft: 6.,
                fog: 0.,
                skip: 0.008,
            });
        }
    }

    let view = View {
        cam,
        tgt,
        fov: 34.,
        focus: (tgt - cam).len(),
        dof: 0.005,
        amb: v(0.010, 0.011, 0.014),
        exposure: 1.0,
        tmax: 3.0,
        frame: c.f,
        lights,
        parts: vec![],
        ..View::default()
    };
    frame(&world, &view, c.w, c.h)
}

// ---------------------------------------------------------------------------
// SHOT 23: Belt regulator close up; four vials fly in from right and lock
// ---------------------------------------------------------------------------

struct Set23 {
    man: Man,
    flying: Vec<(V, V)>,
}

impl World for Set23 {
    fn map(&self, p: V) -> (f32, u8) {
        let mut best = self.man.map(p);
        for &(a, b) in &self.flying {
            let (d, vm) = vial_sdf(p, a, b);
            if d < best.0 {
                best = (d, vm);
            }
        }
        best
    }

    fn mat(&self, p: V, n: V, m: u8) -> Mat {
        self.man.mat(p, n, m)
    }

    fn bump(&self, p: V, m: u8) -> f32 {
        self.man.bump(p, m)
    }

    fn sky(&self, _d: V) -> V {
        v(0.008, 0.010, 0.015)
    }
}

fn shot_23(c: &Ctx) -> Vec<u8> {
    let ft = c.f as f32 / 24.0;
    let lock_t = [39.15f32, 39.60, 40.05, 40.50];
    let offsets = [
        v(-0.020, 0.014, 0.),
        v(0.020, 0.014, 0.),
        v(-0.020, -0.014, 0.),
        v(0.020, -0.014, 0.),
    ];

    let pose = stand(v(0., 0., 0.), v(0., 0., 1.));
    let mut man = Man::new(&pose);
    let locked = lock_t.iter().filter(|&&lt| ft >= lt).count() as i32;
    man.vials = locked;

    let reg_o = pose.pelvis + v(0., 0., 0.138);
    let mut flying = Vec::new();
    for (i, &lt) in lock_t.iter().enumerate() {
        if ft < lt && ft >= lt - 0.35 {
            let k = eout(lt - 0.25, lt, ft);
            let slot = reg_o + offsets[i] + v(0., 0., 0.022);
            let start = slot + v(0.11 * (1. - k), 0.012 * (1. - k), 0.12 * (1. - k));
            flying.push((start + v(-0.015, 0., 0.), start + v(0.015, 0., 0.)));
        }
    }

    let world = Set23 { man, flying };

    // Camera pulled back to 0.44 for 9:16 framing, punching 3% nearer at each lock
    let mut dist = 0.44f32;
    for &lt in &lock_t {
        dist *= mix(1.0, 0.97, eout(lt, lt + 0.08, ft));
    }
    let tgt = pose.pelvis + v(0., 0., 0.14);
    let dir = v(-0.08, 0.04, 0.31).norm();
    let cam = tgt + dir * dist + v(0.0015 * shake(ft, 23.1, 1.0), 0.0015 * shake(ft, 23.2, 2.0), 0.);

    let lights = vec![
        Light {
            p: tgt + v(0.24, 0.28, 0.26),
            c: v(1.0, 0.95, 0.90) * (1.15 * 0.45),
            dir: (tgt - (tgt + v(0.24, 0.28, 0.26))).norm(),
            ci: -2.,
            co: -2.,
            soft: 12.,
            fog: 0.,
            skip: 0.02,
        },
        Light {
            p: tgt + v(-0.22, 0.18, -0.18),
            c: v(0.55, 0.72, 1.0) * (0.9 * 0.45),
            dir: (tgt - (tgt + v(-0.22, 0.18, -0.18))).norm(),
            ci: -2.,
            co: -2.,
            soft: 10.,
            fog: 0.,
            skip: 0.02,
        },
    ];

    let view = View {
        cam,
        tgt,
        fov: 34.,
        focus: dist,
        dof: 0.006,
        amb: v(0.018, 0.020, 0.026),
        exposure: 1.0,
        tmax: 6.0,
        frame: c.f,
        lights,
        parts: vec![],
        ..View::default()
    };
    frame(&world, &view, c.w, c.h)
}

// ---------------------------------------------------------------------------
// SHOT 24: Hologram man collapses to ant on fingertip + label "1 VIAL"
// ---------------------------------------------------------------------------

const M_HOLO_PLANE: u8 = 30;
const M_FINGERTIP: u8 = 31;

struct Set24 {
    t: f32,
    k: f32, // 0 = standing man, 1 = ant
}

impl World for Set24 {
    fn map(&self, p: V) -> (f32, u8) {
        let mut best = (p.2.abs(), M_HOLO_PLANE);
        // Huge solid glove finger rising from the bottom
        let tip = v(0.0, -0.185, 0.04);
        let base = v(0.02, -0.58, 0.06);
        let finger = cap_d(p, &cap_new(base, tip, 0.062, 0.048));
        if finger < best.0 {
            best = (finger, M_FINGERTIP);
        }
        best
    }

    fn mat(&self, p: V, _n: V, m: u8) -> Mat {
        if m == M_FINGERTIP {
            let sc = fbm(p * 45., 2);
            return Mat {
                a: v(0.06, 0.062, 0.068) * mix(0.8, 1.15, sc),
                ro: 0.34,
                sp: 0.25,
                e: v(0., 0., 0.),
                refl: 0.06,
            };
        }
        let x = p.0;
        let y = p.1;
        let cyan = v(0.45, 1.45, 1.75);
        let mut e = v(0.006, 0.014, 0.022);
        let scan = 0.88 + 0.12 * (y * 240.0 + self.t * 12.0).sin();

        // Standing man outline (height 0.50) centered above fingertip
        let ft_y = -0.138;
        let mh = mix(0.50, 0.035, self.k);
        let my0 = ft_y;
        let ms = mh / 0.50;
        let mx = x;
        let my = y - my0;
        let man_d = ((mx).powi(2) + (my - 0.44 * ms).powi(2)).sqrt() - 0.055 * ms;
        let man_line = man_d.abs()
            .min(seg2((mx, my), (0., 0.38 * ms), (0., 0.20 * ms)))
            .min(seg2((mx, my), (-0.11 * ms, 0.34 * ms), (0.11 * ms, 0.34 * ms)))
            .min(seg2((mx, my), (-0.11 * ms, 0.34 * ms), (-0.14 * ms, 0.18 * ms)))
            .min(seg2((mx, my), (0.11 * ms, 0.34 * ms), (0.14 * ms, 0.18 * ms)))
            .min(seg2((mx, my), (0., 0.20 * ms), (-0.07 * ms, 0.)))
            .min(seg2((mx, my), (0., 0.20 * ms), (0.07 * ms, 0.)));

        // Ant outline: 3 ovals, 6 legs, 2 feelers
        let asc = 0.035;
        let ax = x;
        let ay = y - (ft_y + 0.012);
        let head = ((ax - 0.018).powi(2) / (0.009 * 0.009) + ay.powi(2) / (0.007 * 0.007)).sqrt() - 1.0;
        let thor = (ax.powi(2) / (0.010 * 0.010) + ay.powi(2) / (0.006 * 0.006)).sqrt() - 1.0;
        let abd = ((ax + 0.022).powi(2) / (0.014 * 0.014) + ay.powi(2) / (0.009 * 0.009)).sqrt() - 1.0;
        let ant_d = (head.abs().min(thor.abs()).min(abd.abs()) * 0.007)
            .min(seg2((ax, ay), (-0.006, 0.), (-0.015, -0.012)))
            .min(seg2((ax, ay), (0.0, 0.), (0.0, -0.012)))
            .min(seg2((ax, ay), (0.006, 0.), (0.015, -0.012)))
            .min(seg2((ax, ay), (0.024, 0.005), (0.034, 0.014)))
            .min(seg2((ax, ay), (0.024, 0.002), (0.036, 0.007)));

        let man_w = 1.0 - ss(0.45, 0.85, self.k);
        let ant_w = ss(0.35, 0.85, self.k);
        let stroke = 0.0032 * mix(1.0, 0.65, self.k);
        e += cyan * (ss(stroke, stroke * 0.25, man_line) * man_w * 1.4);
        e += cyan * (ss(0.0026, 0.0006, ant_d) * ant_w * 1.5);
        // Subtle shrink halo
        if self.k > 0.05 && self.k < 0.95 {
            let hr = ((x).powi(2) + (y - (ft_y + mh * 0.4)).powi(2)).sqrt();
            e += cyan * (ss(asc * 2.5, 0., (hr - mh * 0.65).abs()) * 0.55);
        }

        // Small label "1 VIAL" beside it
        let lbl_d = text_d(x - 0.032, y - (ft_y + 0.088), "1 VIAL", 0.014, 0.022);
        e += cyan * (ss(0.0030, 0.0007, lbl_d) * 1.2);

        Mat {
            a: v(0., 0., 0.),
            ro: 1.,
            sp: 0.,
            e: e * scan,
            refl: 0.,
        }
    }
}

fn shot_24(c: &Ctx) -> Vec<u8> {
    let k = ss(0.35, 0.85, c.t);
    let world = Set24 { t: c.t, k };
    let tgt = mixv(v(0.01, 0.08, 0.0), v(0.01, -0.11, 0.0), k);
    let dist = mix(1.05, 0.48, ss(0.25, 1.0, c.u));
    let cam = tgt + v(0.0, 0.03 * (1. - k), dist);
    let lights = vec![Light {
        p: v(0.15, 0.12, 0.28),
        c: v(0.45, 1.1, 1.4) * 0.35,
        dir: v(-0.2, -0.7, -0.6).norm(),
        ci: -2.,
        co: -2.,
        soft: 10.,
        fog: 0.,
        skip: 0.01,
    }];
    let view = View {
        cam,
        tgt,
        fov: 38.,
        focus: dist,
        dof: 0.006,
        amb: v(0.008, 0.010, 0.014),
        exposure: 1.0,
        tmax: 3.0,
        frame: c.f,
        lights,
        parts: vec![],
        ..View::default()
    };
    frame(&world, &view, c.w, c.h)
}

// ---------------------------------------------------------------------------
// SHOT 25: Round regulator gauge — needle 0..4, shakes, glass cracks
// ---------------------------------------------------------------------------

const M_GAUGE_RIM: u8 = 40;
const M_GAUGE_DIAL: u8 = 41;
const M_GAUGE_NEEDLE: u8 = 42;

struct Set25 {
    ft: f32,
    val: f32, // 0..4
    crack: f32,
}

impl Set25 {
    fn val_to_ang(val: f32) -> f32 {
        // 0 at -120 deg (bottom-left), 4 at +120 deg (bottom-right), clockwise
        mix(-120.0f32, 120.0f32, val / 4.0).to_radians()
    }
}

impl World for Set25 {
    fn map(&self, p: V) -> (f32, u8) {
        let mut best = (p.2 + 0.012, M_GAUGE_DIAL);
        let r = (p.0 * p.0 + p.1 * p.1).sqrt();
        // Brass rim outer 0.056, inner 0.048
        let rim = (r - 0.052).abs().max(p.2.abs() - 0.010) - 0.004;
        if rim < best.0 {
            best = (rim, M_GAUGE_RIM);
        }
        // Dial plate at z = -0.002
        let dial = (r - 0.049).max((p.2 + 0.002).abs() - 0.003);
        if dial < best.0 {
            best = (dial, M_GAUGE_DIAL);
        }
        // Needle radius 0.040
        let ang = Self::val_to_ang(self.val);
        let tip = v(ang.sin() * 0.040, ang.cos() * 0.040, 0.003);
        let nd = cap_d(p, &cap_new(v(0., 0., 0.003), tip, 0.0026, 0.0009));
        let hub = ell(p - v(0., 0., 0.004), v(0.0055, 0.0055, 0.0035));
        let needle_d = nd.min(hub);
        if needle_d < best.0 {
            best = (needle_d, M_GAUGE_NEEDLE);
        }
        best
    }

    fn mat(&self, p: V, _n: V, m: u8) -> Mat {
        match m {
            M_GAUGE_RIM => Mat {
                a: v(0.56, 0.40, 0.16),
                ro: 0.24,
                sp: 0.62,
                e: v(0., 0., 0.),
                refl: 0.16,
            },
            M_GAUGE_NEEDLE => Mat {
                a: v(0.75, 0.04, 0.03),
                ro: 0.22,
                sp: 0.20,
                e: v(0.95, 0.04, 0.02),
                refl: 0.,
            },
            M_GAUGE_DIAL => {
                let x = p.0;
                let y = p.1;
                let r = (x * x + y * y).sqrt();
                let mut e = v(0., 0., 0.);
                let mut a = v(0.015, 0.016, 0.018);

                // Angle clockwise from top (+y): 0 at top, -120..+120
                let ang = x.atan2(y);
                let ang_deg = ang.to_degrees();

                // Red zone arc from 3.5 to 4.0 (90..120 deg)
                if r > 0.036 && r < 0.043 && ang_deg >= 90.0 && ang_deg <= 122.0 {
                    a = v(0.65, 0.02, 0.02);
                    e += v(1.1, 0.04, 0.02);
                }
                // White tick marks for 0, 1, 2, 3, 4
                for i in 0..=4 {
                    let ta = Self::val_to_ang(i as f32);
                    let dx = ta.sin();
                    let dy = ta.cos();
                    let td = seg2((x, y), (dx * 0.033, dy * 0.033), (dx * 0.043, dy * 0.043));
                    let m_tick = ss(0.0018, 0.0005, td);
                    e += v(1.4, 1.45, 1.55) * m_tick;

                    let ch_str = ["0", "1", "2", "3", "4"][i];
                    let dl = text_d(x - dx * 0.025, y - dy * 0.025, ch_str, 0.007, 0.011);
                    e += v(1.5, 1.55, 1.65) * ss(0.0015, 0.0004, dl);
                }
                // One sharp diagonal glass crack after hitting end stop
                if self.crack > 0.01 {
                    let ck = seg2((x, y), (-0.038, 0.022), (0.006, 0.002))
                        .min(seg2((x, y), (0.006, 0.002), (0.041, -0.024)));
                    e += v(2.4, 2.6, 3.0) * (ss(0.0014, 0.0003, ck) * self.crack);
                }
                Mat {
                    a,
                    ro: 0.25,
                    sp: 0.08,
                    e,
                    refl: 0.14,
                }
            }
            _ => Mat {
                a: v(0.02, 0.02, 0.02),
                ro: 0.5,
                sp: 0.04,
                e: v(0., 0., 0.),
                refl: 0.,
            },
        }
    }

    fn sky(&self, _d: V) -> V {
        v(0.004, 0.004, 0.006)
    }
}

fn shot_25(c: &Ctx) -> Vec<u8> {
    let ft = c.f as f32 / 24.0;
    let mut val = 0.0f32;
    val += eout(43.4, 43.62, ft);
    val += eout(43.9, 44.10, ft);
    val += eout(44.3, 44.48, ft);
    val += eout(44.6, 44.74, ft);
    if ft >= 44.68 {
        val += 0.08 * (ft * 75.0).sin() * (0.4 + 0.6 * noise(v(ft * 20., 2., 3.)));
    }
    let crack = ss(44.65, 44.72, ft);

    let world = Set25 { ft, val, crack };
    let cam = v(0.0015 * shake(ft, 25.1, 1.0), 0.008, 0.34);
    let tgt = v(0., 0.005, 0.);
    let lights = vec![
        Light {
            p: v(-0.14, 0.16, 0.16),
            c: v(1.0, 0.96, 0.90) * 0.12,
            dir: (tgt - v(-0.14, 0.16, 0.16)).norm(),
            ci: -2.,
            co: -2.,
            soft: 10.,
            fog: 0.,
            skip: 0.01,
        },
        Light {
            p: v(0.14, -0.06, 0.12),
            c: v(0.95, 0.25, 0.15) * (0.08 + 0.08 * ss(3.5, 4.0, val)),
            dir: (tgt - v(0.14, -0.06, 0.12)).norm(),
            ci: -2.,
            co: -2.,
            soft: 8.,
            fog: 0.,
            skip: 0.01,
        },
    ];
    let view = View {
        cam,
        tgt,
        fov: 38.,
        roll: 6.0,
        focus: 0.34,
        dof: 0.004,
        amb: v(0.014, 0.014, 0.018),
        exposure: 1.0,
        tmax: 3.0,
        frame: c.f,
        lights,
        parts: vec![],
        ..View::default()
    };
    frame(&world, &view, c.w, c.h)
}

// ---------------------------------------------------------------------------
// SHOT 30: Broken regulator in slow motion — thumb smash, shards, vial bursts
// ---------------------------------------------------------------------------

struct Set30 {
    man: Man,
    thumb: Group,
    burst_t: [f32; 4],
    ft: f32,
}

impl World for Set30 {
    fn map(&self, p: V) -> (f32, u8) {
        let mut best = self.man.map(p);
        if let Some(td) = self.thumb.map(p, best.0) {
            if td.0 < best.0 {
                best = td;
            }
        }
        best
    }

    fn mat(&self, p: V, n: V, m: u8) -> Mat {
        self.man.mat(p, n, m)
    }

    fn bump(&self, p: V, m: u8) -> f32 {
        self.man.bump(p, m)
    }

    fn sky(&self, _d: V) -> V {
        v(0.008, 0.006, 0.008)
    }

    fn glow(&self, o: V, d: V, tmax: f32) -> V {
        let offsets = [
            v(-0.020, 0.014, 0.),
            v(0.020, 0.014, 0.),
            v(-0.020, -0.014, 0.),
            v(0.020, -0.014, 0.),
        ];
        let reg_o = v(0., 0.945, 0.160);
        let mut out = v(0., 0., 0.);
        for i in 0..4 {
            let dt = self.ft - self.burst_t[i];
            if dt <= 0. {
                continue;
            }
            let center = reg_o + offsets[i] + v(0., 0., 0.02 + dt * 0.06);
            let rad = 0.018 + dt * 0.16;
            let b = (o - center).dot(d);
            let c2 = (o - center).dot(o - center) - rad * rad;
            let disc = b * b - c2;
            if disc <= 0. {
                continue;
            }
            let sd = disc.sqrt();
            let t0 = (-b - sd).max(0.01);
            let t1 = (-b + sd).min(tmax);
            if t1 > t0 {
                out += volume(o, d, t0, t1, 10, 4.8, |p| {
                    let q = p - center;
                    let nr = q.len() / rad;
                    if nr >= 1. {
                        return 0.;
                    }
                    let n = noise(q * 38. + v(i as f32 * 3.1, -dt * 2.0, 0.));
                    (1. - nr * nr) * (0.45 + 0.55 * n) * 0.85
                }) * v(1.3, 0.08, 0.04);
            }
        }
        out
    }
}

fn shot_30(c: &Ctx) -> Vec<u8> {
    let ft = c.f as f32 / 24.0;
    let smash_t = 53.60;
    let burst_t = [53.68f32, 53.74, 53.80, 53.86];

    let pose = stand(v(0., 0., 0.), v(0., 0., 1.));
    let mut man = Man::new(&pose);
    man.broken = ft >= smash_t;
    man.vials = burst_t.iter().filter(|&&bt| ft < bt).count() as i32;

    // Gloved thumb coming from the right and punching through the glass at 53.60
    let punch = eout(52.85, smash_t, ft);
    let reg_o = pose.pelvis + v(0., 0., 0.138);
    let thumb_pos = reg_o + v(mix(0.11, 0.01, punch), 0.0, mix(0.12, 0.025, punch));
    let th = Hand {
        pos: thumb_pos,
        f: v(-0.75, 0., -0.66).norm(),
        n: v(0., 1., 0.),
        curl: [0.25, 0.9, 0.95, 0.95, 0.95],
        spread: 0.02,
        thumb: 0.95,
    };
    let thumb = Group::new(glove(&th, true), 0.006);

    let world = Set30 { man, thumb, burst_t, ft };

    // 40 glass shards + red burst droplets
    let mut parts = Vec::with_capacity(96);
    if ft >= smash_t {
        let dt = ft - smash_t;
        for i in 0..40 {
            let rx = hash(i, 1, 30) - 0.5;
            let ry = hash(i, 2, 30) - 0.5;
            let rz = 0.4 + 0.6 * hash(i, 3, 30);
            let vel = v(rx * 0.22, ry * 0.22 + 0.03, rz * 0.18);
            let p = reg_o + v(0., 0., 0.022) + vel * dt;
            parts.push(Part {
                p,
                r: 0.0028 + 0.0030 * hash(i, 4, 30),
                c: v(1.4, 1.5, 1.8) * (1. - ss(0.7, 1.4, dt)),
            });
        }
    }
    for (bi, &bt) in burst_t.iter().enumerate() {
        let dt = ft - bt;
        if dt > 0. {
            for i in 0..14 {
                let s = bi as i32 * 100 + i;
                let dir = v(
                    hash(s, 7, 11) - 0.5,
                    hash(s, 8, 13) - 0.5,
                    hash(s, 9, 17) * 0.9 + 0.1,
                )
                .norm();
                let sp = 0.06 + 0.16 * hash(s, 10, 19);
                parts.push(Part {
                    p: reg_o + v(0., 0., 0.022) + dir * (sp * dt),
                    r: 0.004 + 0.006 * hash(s, 11, 23),
                    c: v(2.6, 0.10, 0.05) * ss(1.4, 0.1, dt),
                });
            }
        }
    }

    let cam = reg_o + v(-0.02 + 0.002 * shake(ft, 30.1, 1.0), 0.015, 0.38);
    let lights = vec![
        Light {
            p: reg_o + v(0.18, 0.22, 0.22),
            c: v(1.0, 0.94, 0.88) * 0.30,
            dir: (reg_o - (reg_o + v(0.18, 0.22, 0.22))).norm(),
            ci: -2.,
            co: -2.,
            soft: 10.,
            fog: 0.,
            skip: 0.02,
        },
        Light {
            p: reg_o + v(0., 0., 0.08),
            c: v(2.2, 0.08, 0.04) * (0.25 + 0.9 * ss(53.68, 54.1, ft)),
            dir: v(0., 0., -1.),
            ci: -2.,
            co: -2.,
            soft: 6.,
            fog: 0.15 * ss(53.68, 54.2, ft),
            skip: 0.01,
        },
    ];
    let view = View {
        cam,
        tgt: reg_o,
        fov: 38.,
        focus: (reg_o - cam).len(),
        dof: 0.006,
        amb: v(0.014, 0.012, 0.014),
        exposure: 1.0,
        tmax: 5.0,
        frame: c.f,
        lights,
        parts,
        ..View::default()
    };
    frame(&world, &view, c.w, c.h)
}

// ---------------------------------------------------------------------------
// SHOT 42: Seven plain black standing shapes in green backlight; eyes turn on
// ---------------------------------------------------------------------------

const M_SIL: u8 = 50;
const M_EYE_G: u8 = 51;

struct Set42 {
    xs: [f32; 7],
    hs: [f32; 7],
    ws: [f32; 7],
    eye_on: [f32; 7],
}

impl World for Set42 {
    fn map(&self, p: V) -> (f32, u8) {
        let mut best = (p.1, M_SIL);
        for i in 0..7 {
            let x = self.xs[i];
            let h = self.hs[i];
            let w = self.ws[i];
            if (p.0 - x).abs() > w + 0.25 || p.2.abs() > 0.35 {
                best.0 = best.0.min(((p.0 - x).abs() - w - 0.15).max(p.2.abs() - 0.30));
                continue;
            }
            let head_y = h - 0.13;
            let sh_y = h - 0.34;
            let torso = cap_d(p, &cap_new(v(x, 0.90, 0.), v(x, sh_y, 0.), w * 0.56, w * 0.72));
            let legs = cap_d(p, &cap_new(v(x - w * 0.28, 0., 0.), v(x - w * 0.24, 0.92, 0.), 0.068, 0.088))
                .min(cap_d(p, &cap_new(v(x + w * 0.28, 0., 0.), v(x + w * 0.24, 0.92, 0.), 0.068, 0.088)));
            let arms = cap_d(p, &cap_new(v(x - w * 0.78, sh_y, 0.), v(x - w * 0.86, 0.88, 0.), 0.056, 0.044))
                .min(cap_d(p, &cap_new(v(x + w * 0.78, sh_y, 0.), v(x + w * 0.86, 0.88, 0.), 0.056, 0.044)));
            let head = ell(p - v(x, head_y, 0.), v(0.095, 0.125, 0.105));
            let d = smin(smin(torso, legs, 0.04), arms, 0.03).min(head);
            if d < best.0 {
                best = (d, M_SIL);
            }
            // Two small eyes on the front (+z) face of the head
            if self.eye_on[i] > 0.05 {
                let le = ell(p - v(x - 0.032, head_y + 0.015, 0.106), v(0.014, 0.008, 0.008));
                let re = ell(p - v(x + 0.032, head_y + 0.015, 0.106), v(0.014, 0.008, 0.008));
                let ed = le.min(re);
                if ed < best.0 {
                    best = (ed, M_EYE_G);
                }
            }
        }
        best
    }

    fn mat(&self, p: V, _n: V, m: u8) -> Mat {
        if m == M_EYE_G {
            let mut k = 0.0f32;
            for i in 0..7 {
                if (p.0 - self.xs[i]).abs() < 0.12 {
                    k = self.eye_on[i];
                }
            }
            return Mat {
                a: v(0., 0.1, 0.02),
                ro: 0.1,
                sp: 0.04,
                e: v(0.0, 2.0, 0.5) * k,
                refl: 0.,
            };
        }
        Mat {
            a: v(0.002, 0.003, 0.003),
            ro: 0.92,
            sp: 0.01,
            e: v(0., 0., 0.),
            refl: 0.,
        }
    }

    fn sky(&self, d: V) -> V {
        let glow = ss(0.45, -0.05, d.1.abs());
        let haze = 0.72 + 0.28 * fbm(v(d.0 * 4., d.1 * 6., 1.2), 2);
        v(0.04, 0.58, 0.18) * (glow * haze * 0.95)
    }
}

fn shot_42(c: &Ctx) -> Vec<u8> {
    let xs = [-1.56, -1.04, -0.52, 0.0, 0.52, 1.04, 1.56];
    let hs = [1.74, 1.86, 1.68, 1.82, 1.76, 1.90, 1.72];
    let ws = [0.22, 0.25, 0.20, 0.24, 0.21, 0.26, 0.22];
    let mut eye_on = [0.0f32; 7];
    for i in 0..7 {
        let t0 = 0.48 + i as f32 * 0.2;
        eye_on[i] = ss(t0, t0 + 0.08, c.t);
    }

    let world = Set42 { xs, hs, ws, eye_on };
    let sx = mix(-0.14, 0.14, ss(0., 1., c.u));
    let cam = v(sx, 1.5, 2.4);
    let tgt = v(sx * 0.6, 1.48, 0.0);
    let lights = vec![Light {
        p: v(0., 1.7, -2.5),
        c: v(0.08, 1.6, 0.45) * 4.5,
        dir: v(0., 0., 1.),
        ci: -2.,
        co: -2.,
        soft: 12.,
        fog: 0.04,
        skip: 0.05,
    }];
    let view = View {
        cam,
        tgt,
        fov: 49.0,
        focus: 2.4,
        dof: 0.008,
        amb: v(0.006, 0.012, 0.008),
        exposure: 1.0,
        tmax: 12.0,
        frame: c.f,
        lights,
        parts: vec![],
        ..View::default()
    };
    frame(&world, &view, c.w, c.h)
}

// ---------------------------------------------------------------------------
// SHOT 43 (NEW): Two Earths colliding & shattering in deep space (82.2-86.4s)
// ---------------------------------------------------------------------------

const M_EARTH_A: u8 = 52;
const M_EARTH_B: u8 = 53;
const M_SHARD_E: u8 = 54;

fn starfield(d: V) -> V {
    let q = v((d.0 * 90.0).floor(), (d.1 * 90.0).floor(), (d.2 * 90.0).floor());
    let h = hash(q.0 as i32, q.1 as i32, q.2 as i32);
    let mut col = v(0.003, 0.004, 0.009);
    if h > 0.992 {
        let b = ((h - 0.992) / 0.008).powi(2) * 1.4;
        let tint = if hash(q.0 as i32 + 7, q.1 as i32, q.2 as i32) > 0.5 {
            v(0.85, 0.92, 1.0)
        } else {
            v(1.0, 0.88, 0.72)
        };
        col += tint * b;
    }
    let neb = fbm(d * 2.2, 2);
    col += v(0.012, 0.018, 0.042) * ss(0.45, 0.85, neb);
    col
}

struct Set43 {
    u: f32,
    t: f32,
    c1: V,
    c2: V,
    r: f32,
    shards: [(V, V, f32); 12], // (pos, half-extents, rot)
}

impl World for Set43 {
    fn map(&self, p: V) -> (f32, u8) {
        let mut best = (1e9f32, M_EARTH_A);
        if self.u < 0.45 {
            let d1 = (p - self.c1).len() - self.r;
            let d2 = (p - self.c2).len() - self.r;
            if d1 < best.0 {
                best = (d1, M_EARTH_A);
            }
            if d2 < best.0 {
                best = (d2, M_EARTH_B);
            }
        } else {
            for i in 0..12 {
                let (sp, he, ang) = self.shards[i];
                let q = p - sp;
                let max_e = he.0.max(he.1).max(he.2);
                let bd = q.len() - max_e * 1.8;
                if bd < best.0 {
                    let rq = rot_y(q, ang);
                    let sd = rbx(rq, he, max_e * 0.14);
                    if sd < best.0 {
                        best = (sd, M_SHARD_E);
                    }
                }
            }
        }
        best
    }

    fn mat(&self, p: V, _n: V, m: u8) -> Mat {
        match m {
            M_EARTH_A | M_EARTH_B => {
                let c = if m == M_EARTH_A { self.c1 } else { self.c2 };
                let lp = rot_y((p - c).norm(), self.t * (if m == M_EARTH_A { 0.18 } else { -0.14 }));
                let cont = fbm(lp * 3.1 + if m == M_EARTH_A { v(1.2, 0.4, 2.1) } else { v(5.4, 1.8, -0.9) }, 3);
                let cloud = fbm(lp * 5.2 + v(self.t * 0.08, 0.0, 1.7), 2);
                let land = ss(0.46, 0.56, cont);
                let mut a = if m == M_EARTH_A {
                    mixv(v(0.05, 0.18, 0.48), v(0.16, 0.34, 0.14), land)
                } else {
                    mixv(v(0.08, 0.16, 0.42), v(0.44, 0.28, 0.14), land)
                };
                a = mixv(a, v(0.88, 0.90, 0.94), ss(0.58, 0.80, cloud) * 0.65);

                // Intensifying white-orange magma seam where the two Earths crush together
                let other = if m == M_EARTH_A { self.c2 } else { self.c1 };
                let seam_d = (p - (c + other) * 0.5).len();
                let crush = ss(0.05, 0.45, self.u);
                let seam_w = ss(0.95, 0.22, seam_d) * crush;
                let crack = ss(0.42, 0.72, fbm(p * 3.8, 2)) * seam_w;
                let e = mixv(v(1.8, 0.45, 0.08), v(3.6, 2.4, 1.2), seam_w) * (seam_w * 0.8 + crack * 1.4);

                Mat {
                    a,
                    ro: mix(0.28, 0.72, land),
                    sp: mix(0.35, 0.06, land),
                    e,
                    refl: 0.08,
                }
            }
            _ => {
                let f = fbm(p * 4.5, 2);
                let glow = ss(0.45, 0.82, f) * (1.0 - ss(0.45, 1.0, self.u) * 0.55);
                Mat {
                    a: mixv(v(0.06, 0.06, 0.09), v(0.18, 0.14, 0.12), f),
                    ro: 0.68,
                    sp: 0.15,
                    e: v(2.6, 0.85, 0.18) * glow * 1.15,
                    refl: 0.05,
                }
            }
        }
    }

    fn sky(&self, d: V) -> V {
        starfield(d)
    }

    fn glow(&self, o: V, d: V, _t: f32) -> V {
        if d.2.abs() < 1e-4 {
            return v(0., 0., 0.);
        }
        let tz = (0.0 - o.2) / d.2;
        if tz <= 0.0 {
            return v(0., 0., 0.);
        }
        let hp = o + d * tz;
        let dist = (hp.0 * hp.0 + hp.1 * hp.1).sqrt();
        if self.u < 0.45 {
            // Building orange-white impact core at collision seam
            let k = ss(0.18, 0.45, self.u);
            let core = (-dist * dist * 3.8).exp() * k;
            v(3.2, 1.4, 0.38) * (core * 1.45)
        } else {
            // Expanding orange-white shockwave ring + fading flash
            let su = (self.u - 0.45) / 0.55;
            let ring_r = 0.25 + su * 3.1;
            let ring = (-((dist - ring_r) / (0.14 + su * 0.18)).powi(2)).exp() * (1.0 - su);
            let flash = (-dist * dist * 1.6).exp() * (-su * 5.0).exp();
            v(3.4, 1.7, 0.55) * (ring * 1.85 + flash * 2.2)
        }
    }
}

fn shot_43(c: &Ctx) -> Vec<u8> {
    let r = 0.82;
    let crush = ss(0.0, 0.45, c.u);
    let sep = mix(1.05, 0.52, crush);
    let c1 = v(-sep, 0.08 * (1.0 - crush), 0.0);
    let c2 = v(sep, -0.08 * (1.0 - crush), 0.0);

    let su = ((c.u - 0.45) / 0.55).max(0.0);
    let mut shards = [(v(0., 0., 0.), v(0.2, 0.12, 0.18), 0.0); 12];
    for i in 0..12 {
        let a = hash(i, 3, 19) * TAU;
        let el = (hash(i, 7, 23) - 0.5) * 1.7;
        let spd = 0.9 + hash(i, 11, 31) * 2.2;
        let dir = v(a.cos() * el.cos(), el.sin(), a.sin() * el.cos() * 0.55).norm();
        let pos = dir * (0.15 + spd * su.powf(0.85));
        let sz = 0.11 + hash(i, 13, 37) * 0.17;
        let he = v(sz, sz * (0.45 + hash(i, 17, 41) * 0.45), sz * (0.55 + hash(i, 19, 43) * 0.45));
        shards[i as usize] = (pos, he, hash(i, 23, 47) * TAU + su * 2.4);
    }

    let world = Set43 { u: c.u, t: c.t, c1, c2, r, shards };
    let dist = mix(4.6, 5.2, ss(0.45, 1.0, c.u));
    let cam = v(0.0, 0.18, dist);
    let tgt = v(0.0, 0.0, 0.0);
    let lights = vec![
        Light {
            p: v(3.5, 2.8, 3.8),
            c: v(1.0, 0.95, 0.88) * 18.0,
            dir: v(-0.6, -0.4, -0.6).norm(),
            ci: -2.,
            co: -2.,
            soft: 12.,
            fog: 0.,
            skip: 0.05,
        },
        Light {
            p: v(-3.0, -1.8, 2.6),
            c: v(0.35, 0.55, 1.0) * 6.5,
            dir: v(0.6, 0.3, -0.5).norm(),
            ci: -2.,
            co: -2.,
            soft: 10.,
            fog: 0.,
            skip: 0.05,
        },
    ];
    let mut parts = Vec::new();
    if c.u >= 0.45 {
        for i in 0..28 {
            let a = hash(i, 5, 59) * TAU;
            let el = (hash(i, 9, 61) - 0.5) * 1.6;
            let spd = 1.4 + hash(i, 11, 67) * 2.8;
            let p = v(a.cos() * el.cos(), el.sin(), a.sin() * el.cos() * 0.4) * (spd * su);
            parts.push(Part {
                p,
                r: 0.018 + hash(i, 13, 71) * 0.022,
                c: v(3.2, 1.4, 0.32) * (1.0 - su * 0.7),
            });
        }
    }
    let view = View {
        cam,
        tgt,
        fov: 46.0,
        focus: dist,
        dof: 0.0,
        amb: v(0.010, 0.012, 0.022),
        exposure: 1.05,
        tmax: 18.0,
        frame: c.f,
        lights,
        parts,
        ..View::default()
    };
    frame(&world, &view, c.w, c.h)
}

// ---------------------------------------------------------------------------
// SHOT 44 (NEW): Doom's gauntlet pulls shards into Battleworld (86.4-92.0s)
// ---------------------------------------------------------------------------

const M_BW_PLANET: u8 = 55;
const M_BW_SHARD: u8 = 56;

struct Set44 {
    u: f32,
    t: f32,
    gaunt: Group,
    palm_p: V,
    planet_c: V,
    planet_r: f32,
    shards: [(V, V, f32); 10],
    tendrils: [(V, V); 6],
}

impl World for Set44 {
    fn map(&self, p: V) -> (f32, u8) {
        let mut best = (1e9f32, M_BW_PLANET);

        // Doom's dark metal gauntlet in lower foreground (reusing M_GAUNTLET / glove from shot_08)
        if let Some(gd) = self.gaunt.map(p, best.0) {
            if gd.0 < best.0 {
                best = (gd.0, M_GAUNTLET);
            }
        }

        // Central Battleworld sphere growing/solidifying as shards pull inward by u = 0.78
        let core_k = ss(0.15, 0.78, self.u);
        if core_k > 0.02 {
            let pd = (p - self.planet_c).len() - self.planet_r * mix(0.45, 1.0, core_k);
            if pd < best.0 {
                best = (pd, M_BW_PLANET);
            }
        }

        // 10 continental shards pulling inward and snapping together by u = 0.78
        if self.u < 0.80 {
            for i in 0..10 {
                let (sp, he, ang) = self.shards[i];
                let q = p - sp;
                let max_e = he.0.max(he.1).max(he.2);
                let bd = q.len() - max_e * 1.8;
                if bd < best.0 {
                    let rq = rot_y(q, ang);
                    let sd = rbx(rq, he, max_e * 0.14);
                    if sd < best.0 {
                        best = (sd, M_BW_SHARD);
                    }
                }
            }
        }
        best
    }

    fn mat(&self, p: V, _n: V, m: u8) -> Mat {
        match m {
            M_GAUNTLET => {
                let sc = fbm(v(p.0 * 140., p.1 * 60., p.2 * 140.), 2);
                let scratch = ss(0.62, 0.85, noise(v(p.0 * 280., p.1 * 45., p.2 * 280.)));
                Mat {
                    a: v(0.10, 0.105, 0.11) * mix(0.82, 1.28, scratch.max(sc * 0.5)),
                    ro: mix(0.24, 0.42, sc),
                    sp: 0.55,
                    e: v(0., 0., 0.),
                    refl: 0.12,
                }
            }
            M_BW_PLANET => {
                let lp = rot_y((p - self.planet_c).norm(), self.t * 0.22);
                // Dark patchwork continents crisscrossed by bright emerald glowing seams
                let n1 = (lp.0 * 5.0 + lp.1 * 3.0).sin().abs();
                let n2 = (lp.2 * 4.6 - lp.0 * 2.8).sin().abs();
                let n3 = (lp.1 * 5.4 + lp.2 * 2.4).sin().abs();
                let seam = ss(0.11, 0.015, n1.min(n2).min(n3));
                let patch = fbm(lp * 3.6, 2);
                let a = mixv(v(0.035, 0.045, 0.055), v(0.11, 0.12, 0.14), patch);
                let e = v(0.08, 2.2, 0.65) * (seam * (0.75 + 0.55 * ss(0.55, 0.82, self.u)));
                Mat {
                    a,
                    ro: mix(0.58, 0.22, seam),
                    sp: 0.35,
                    e,
                    refl: 0.06,
                }
            }
            _ => {
                let f = fbm(p * 6.5, 2);
                let rim = ss(0.45, 0.80, f);
                Mat {
                    a: mixv(v(0.05, 0.06, 0.07), v(0.15, 0.17, 0.16), f),
                    ro: 0.50,
                    sp: 0.25,
                    e: v(0.08, 2.0, 0.62) * rim * 0.9,
                    refl: 0.06,
                }
            }
        }
    }

    fn sky(&self, d: V) -> V {
        starfield(d)
    }

    fn glow(&self, o: V, d: V, tmax: f32) -> V {
        let mut out = v(0., 0., 0.);
        // Emerald energy tendrils reaching up from Doom's palm to the assembling sphere
        let t_on = 1.0 - ss(0.84, 1.0, self.u) * 0.45;
        for &(a, b) in &self.tendrils {
            let ab = b - a;
            let len = ab.len();
            if len < 1e-4 {
                continue;
            }
            let dir = ab * (1.0 / len);
            let (dist, tr) = ray_line(o, d, a, dir);
            if tr > 0.0 && tr < tmax + 0.5 {
                let hp = o + d * tr;
                let s = (hp - a).dot(dir);
                if s >= 0.0 && s <= len {
                    let wave = 0.72 + 0.28 * (s * 18.0 - self.t * 8.0).sin();
                    let core = ss(0.018, 0.0, dist);
                    let halo = (-dist * 26.0).exp() * 0.22;
                    out += v(0.10, 2.2, 0.65) * ((core * 1.4 + halo) * wave * t_on);
                }
            }
        }
        out
    }
}

fn shot_44(c: &Ctx) -> Vec<u8> {
    let planet_c = v(0.0, 0.24, 0.0);
    let planet_r = 0.34;
    let palm_p = v(0.0, -0.34, 0.62);

    // Reuse glove SDF from antman.rs / shot_08 rising in lower foreground, palm open upward
    let h = Hand {
        pos: palm_p + v(0.0, -0.04, 0.06),
        f: v(0.0, 0.52, -0.85).norm(),
        n: v(0.0, 0.85, 0.52).norm(),
        curl: [0.35, 0.38, 0.42, 0.46, 0.40],
        spread: 0.06,
        thumb: 0.28,
    };
    let gaunt = Group::new(glove(&h, true), 0.008);

    // 10 continental shards pull inward and snap together by u = 0.78
    let pull = ss(0.0, 0.78, c.u);
    let mut shards = [(v(0., 0., 0.), v(0.08, 0.05, 0.08), 0.0); 10];
    let mut tendrils = [(palm_p, planet_c); 6];
    for i in 0..10 {
        let a = i as f32 * (TAU / 10.0) + 0.3;
        let el = (hash(i, 3, 29) - 0.5) * 1.2;
        let start_d = 0.62 + hash(i, 7, 31) * 0.45;
        let dir = v(a.cos() * el.cos(), el.sin(), a.sin() * el.cos() * 0.6).norm();
        let pos = planet_c + dir * mix(start_d, planet_r * 0.72, pull);
        let sz = 0.075 + hash(i, 11, 37) * 0.045;
        let he = v(sz, sz * 0.55, sz * 0.78);
        shards[i as usize] = (pos, he, a + c.t * 0.4);
        if i < 6 {
            tendrils[i as usize] = (palm_p + v((i as f32 - 2.5) * 0.022, 0.02, -0.02), pos);
        }
    }

    let world = Set44 {
        u: c.u,
        t: c.t,
        gaunt,
        palm_p,
        planet_c,
        planet_r,
        shards,
        tendrils,
    };

    let dist = mix(1.85, 1.52, ss(0.0, 1.0, c.u));
    let cam = v(0.0, -0.06, dist);
    let tgt = v(0.0, 0.08, 0.0);
    let lights = vec![
        // Emerald energy pool above Doom's palm illuminating both gauntlet and planet underside
        Light {
            p: v(0.0, -0.08, 0.34),
            c: v(0.12, 1.85, 0.55) * 1.6,
            dir: v(0.0, 0.2, -1.0).norm(),
            ci: -2.,
            co: -2.,
            soft: 12.,
            fog: 0.,
            skip: 0.02,
        },
        Light {
            p: v(1.4, 1.5, 1.8),
            c: v(0.85, 0.92, 1.0) * 5.2,
            dir: v(-0.6, -0.5, -0.6).norm(),
            ci: -2.,
            co: -2.,
            soft: 10.,
            fog: 0.,
            skip: 0.04,
        },
    ];
    let mut parts = Vec::with_capacity(14);
    for i in 0..14 {
        let life = ((c.t * 0.75 + hash(i, 5, 43)) % 1.0).max(0.0);
        let p = mixv(palm_p + v((hash(i, 1, 13) - 0.5) * 0.14, 0.02, 0.0), planet_c, life);
        parts.push(Part {
            p,
            r: 0.008 + (1.0 - life) * 0.006,
            c: v(0.18, 2.6, 0.78) * (1.0 - life * 0.5),
        });
    }
    let view = View {
        cam,
        tgt,
        fov: 44.0,
        focus: dist,
        dof: 0.0,
        amb: v(0.008, 0.014, 0.012),
        exposure: 1.05,
        tmax: 12.0,
        frame: c.f,
        lights,
        parts,
        ..View::default()
    };
    frame(&world, &view, c.w, c.h)
}

fn gauge_angle(gx: f32, gy: f32) -> f32 {
    gx.atan2(gy).rem_euclid(TAU)
}

#[test]
fn gauge_starts_at_top_clockwise() {
    let eps = 1e-5;
    assert!((gauge_angle(0.0, 1.0) - 0.0).abs() < eps);
    assert!((gauge_angle(1.0, 0.0) - PI / 2.0).abs() < eps);
    assert!((gauge_angle(0.0, -1.0) - PI).abs() < eps);
    assert!((gauge_angle(-1.0, 0.0) - 3.0 * PI / 2.0).abs() < eps);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn march_test(w: &dyn World, o: V, d: V, tmax: f32) -> (f32, u8) {
        let mut t = 0.01f32;
        let mut m = 0u8;
        let mut best = (1e9f32, 0f32, 0u8);
        for _ in 0..150 {
            let r = w.map(o + d * t);
            m = r.1;
            let eps = 0.00045 + 0.0006 * t;
            if r.0 < eps {
                return (t, m);
            }
            if r.0 / t < best.0 {
                best = (r.0 / t, t, m);
            }
            t += r.0 * 0.93;
            if t > tmax {
                return (1e9, 0);
            }
        }
        if best.0 < 0.004 { (best.1, best.2) } else { (t, m) }
    }

    #[test]
    fn shot_42_head_ray_hits_before_backdrop() {
        let world = Set42 {
            xs: [-1.56, -1.04, -0.52, 0.0, 0.52, 1.04, 1.56],
            hs: [1.74, 1.86, 1.68, 1.82, 1.76, 1.90, 1.72],
            ws: [0.22, 0.25, 0.20, 0.24, 0.21, 0.26, 0.22],
            eye_on: [1.0; 7],
        };
        let head_y = 1.82 - 0.13;
        let (t, m) = march_test(&world, v(0.0, head_y, 2.4), v(0.0, 0.0, -1.0), 12.0);
        assert!(t < 2.5, "expected shot 42 head hit before backdrop, got t={t}, m={m}");
        assert!(m == M_SIL || m == M_EYE_G, "unexpected material {m}");
    }
}
