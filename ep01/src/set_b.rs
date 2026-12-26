//! Set B — cannon conduit (shots 7, 10, 12, 13, 15, 18, 26, 27, 28, 29, 31).
use crate::antman::*;
use crate::engine::*;
use crate::m::*;
use crate::shots::Ctx;
use std::f32::consts::{PI, TAU};

const FLOOR: u8 = 1;
const WALL: u8 = 2;
const RIB: u8 = 3;
const CABLE: u8 = 4;
const FLANGE: u8 = 5;
const PLUG: u8 = 6;
const BOLT: u8 = 7;
const HANDLE: u8 = 8;
const SOCKET_CORE: u8 = 9;
const WIN_FRAME: u8 = 10;
const EARTH1: u8 = 11;
const EARTH2: u8 = 12;
const EAR_LED: u8 = 13;

const TUNNEL_CY: f32 = 1.35;
const TUNNEL_R: f32 = 2.30;
const END_Z: f32 = -1.20;
const FAR_Z: f32 = 40.0;
const PLUG_CY: f32 = 1.25;
const WIN_C: V = v(-2.2, 1.7, 0.9);
const WIN_R: f32 = 0.75;
const E1_C: V = v(-9.0, 3.1, 1.6);
const E2_C: V = v(-9.0, -0.5, 0.4);
const E_R: f32 = 3.0;
const S27_FOV: f32 = 58.;

fn s27_cam(slide: f32) -> V {
    v(1.28, 2.00, 0.04 - slide * 0.22)
}

fn s27_shake(ft: f32) -> V {
    shake(ft, 27.0, 0.008 + 0.045 * (1. - (ft - 48.6).abs() * 6.0).max(0.))
}

fn s27_tgt(slide: f32) -> V {
    v(0., 1.24, -0.14 + slide)
}

fn fire_col(k: f32) -> V {
    mixv(
        v(0.9, 0.10, 0.01),
        mixv(v(3.0, 1.0, 0.18), v(7.0, 6.2, 5.2), ss(0.45, 0.85, k)),
        ss(0.08, 0.45, k),
    )
}

/// Adds light of a volume between ray distances a and b. den(p) returns 0..1.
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

/// Same raymarch integration but tinted to a custom colour (used for red mist).
fn volume_tint(
    o: V,
    d: V,
    a: f32,
    b: f32,
    n: i32,
    gain: f32,
    col: V,
    den: impl Fn(V) -> f32,
) -> V {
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
        out += col * (k * tr * ab);
        tr *= 1. - ab;
        if tr < 0.03 {
            break;
        }
    }
    out
}

/// Closest distance between ray (o, d) and a line segment [a, b], returning (dist, ray_t).
fn ray_seg(o: V, d: V, a: V, b: V) -> (f32, f32) {
    let ba = b - a;
    let len = ba.len().max(1e-6);
    let l = ba * (1. / len);
    let w = o - a;
    let bb = d.dot(l);
    let dd = d.dot(w);
    let e = l.dot(w);
    let q = (1. - bb * bb).max(1e-5);
    let t = ((bb * e - dd) / q).max(0.);
    let s = (e + bb * t).clamp(0., len);
    let t2 = (l * s - w).dot(d).max(0.);
    ((o + d * t2 - (a + l * s)).len(), t2)
}

/// Handheld shake vector from film time and seed.
fn shake(ft: f32, seed: f32, amp: f32) -> V {
    v(
        noise(v(ft * 9.0, seed, 1.3)) - 0.5,
        noise(v(ft * 9.0, seed, 4.7)) - 0.5,
        noise(v(ft * 9.0, seed, 8.1)) - 0.5,
    ) * (2.0 * amp)
}

/// Distance to a 2D line segment in the (x, y) plane.
#[inline(always)]
fn seg2(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let h = sat((pax * bax + pay * bay) / (bax * bax + bay * bay).max(1e-9));
    let dx = pax - bax * h;
    let dy = pay - bay * h;
    (dx * dx + dy * dy).sqrt()
}

/// Stroke glyph segments in a normalized 0..1 box (y=0 bottom, y=1 top).
fn glyph_d(u: f32, w: f32, ch: char) -> f32 {
    let mut d = 1e9f32;
    let mut seg = |ax: f32, ay: f32, bx: f32, by: f32| {
        d = d.min(seg2(u, w, ax, ay, bx, by));
    };
    match ch {
        '4' => {
            seg(0.75, 0.0, 0.75, 1.0);
            seg(0.10, 0.35, 0.90, 0.35);
            seg(0.10, 0.35, 0.75, 1.0);
        }
        '0' => {
            seg(0.18, 0.0, 0.82, 0.0);
            seg(0.82, 0.0, 0.82, 1.0);
            seg(0.82, 1.0, 0.18, 1.0);
            seg(0.18, 1.0, 0.18, 0.0);
            seg(0.20, 0.12, 0.80, 0.88);
        }
        ':' => {
            seg(0.50, 0.25, 0.50, 0.33);
            seg(0.50, 0.67, 0.50, 0.75);
        }
        'E' => {
            seg(0.18, 0.0, 0.18, 1.0);
            seg(0.18, 1.0, 0.85, 1.0);
            seg(0.18, 0.50, 0.72, 0.50);
            seg(0.18, 0.0, 0.85, 0.0);
        }
        'S' => {
            seg(0.82, 0.88, 0.68, 1.0);
            seg(0.68, 1.0, 0.28, 1.0);
            seg(0.28, 1.0, 0.16, 0.82);
            seg(0.16, 0.82, 0.16, 0.60);
            seg(0.16, 0.60, 0.84, 0.42);
            seg(0.84, 0.42, 0.84, 0.16);
            seg(0.84, 0.16, 0.68, 0.0);
            seg(0.68, 0.0, 0.26, 0.0);
            seg(0.26, 0.0, 0.14, 0.14);
        }
        'C' => {
            seg(0.84, 0.86, 0.68, 1.0);
            seg(0.68, 1.0, 0.30, 1.0);
            seg(0.30, 1.0, 0.16, 0.82);
            seg(0.16, 0.82, 0.16, 0.18);
            seg(0.16, 0.18, 0.30, 0.0);
            seg(0.30, 0.0, 0.68, 0.0);
            seg(0.68, 0.0, 0.84, 0.14);
        }
        'A' => {
            seg(0.10, 0.0, 0.50, 1.0);
            seg(0.50, 1.0, 0.90, 0.0);
            seg(0.26, 0.35, 0.74, 0.35);
        }
        'P' => {
            seg(0.18, 0.0, 0.18, 1.0);
            seg(0.18, 1.0, 0.74, 1.0);
            seg(0.74, 1.0, 0.86, 0.82);
            seg(0.86, 0.82, 0.86, 0.62);
            seg(0.86, 0.62, 0.74, 0.48);
            seg(0.74, 0.48, 0.18, 0.48);
        }
        'N' => {
            seg(0.16, 0.0, 0.16, 1.0);
            seg(0.16, 1.0, 0.84, 0.0);
            seg(0.84, 0.0, 0.84, 1.0);
        }
        'O' => {
            seg(0.28, 0.0, 0.72, 0.0);
            seg(0.72, 0.0, 0.86, 0.18);
            seg(0.86, 0.18, 0.86, 0.82);
            seg(0.86, 0.82, 0.72, 1.0);
            seg(0.72, 1.0, 0.28, 1.0);
            seg(0.28, 1.0, 0.14, 0.82);
            seg(0.14, 0.82, 0.14, 0.18);
            seg(0.14, 0.18, 0.28, 0.0);
        }
        'T' => {
            seg(0.10, 1.0, 0.90, 1.0);
            seg(0.50, 0.0, 0.50, 1.0);
        }
        'F' => {
            seg(0.18, 0.0, 0.18, 1.0);
            seg(0.18, 1.0, 0.84, 1.0);
            seg(0.18, 0.52, 0.72, 0.52);
        }
        'U' => {
            seg(0.16, 1.0, 0.16, 0.20);
            seg(0.16, 0.20, 0.30, 0.0);
            seg(0.30, 0.0, 0.70, 0.0);
            seg(0.70, 0.0, 0.84, 0.20);
            seg(0.84, 0.20, 0.84, 1.0);
        }
        'D' => {
            seg(0.16, 0.0, 0.16, 1.0);
            seg(0.16, 1.0, 0.64, 1.0);
            seg(0.64, 1.0, 0.84, 0.78);
            seg(0.84, 0.78, 0.84, 0.22);
            seg(0.84, 0.22, 0.64, 0.0);
            seg(0.64, 0.0, 0.16, 0.0);
        }
        _ => {}
    }
    d
}

/// Signed distance to centered string in glyph-height units (u right, w up, origin at text centre).
fn text_d(u: f32, w: f32, s: &str) -> f32 {
    let n = s.chars().count() as f32;
    let cw = 0.72f32;
    let sp = 0.22f32;
    let step = cw + sp;
    let total = n * step - sp;
    let x0 = -0.5 * total;
    let py = w + 0.5;
    if py < -0.35 || py > 1.35 {
        return 1e9;
    }
    let mut best = 1e9f32;
    for (i, ch) in s.chars().enumerate() {
        if ch == ' ' {
            continue;
        }
        let lx = (u - (x0 + i as f32 * step)) / cw;
        if lx < -0.45 || lx > 1.45 {
            continue;
        }
        best = best.min(glyph_d(lx, py, ch) * cw);
    }
    best
}

struct Conduit {
    shot: i32,
    ft: f32,
    man: Option<Man>,
    show_plug: bool,
    show_handle: bool,
    show_window: bool,
    show_earths: bool,
    plug_z: f32,
    socket_glow: f32,
    ear_led_on: f32,
    ear_led_pos: V,
    lens_refl: f32,
    lens_text: bool,
    fire_z: f32,
    fire_active: bool,
    fire_slow: bool,
    red_mist: f32,
}

impl Conduit {
    fn copper_mat(&self, p: V, is_rib: bool) -> Mat {
        let stain = fbm(p * 3.5 + v(1.7, 3.1, 5.2), 3);
        let mut base = v(0.42, 0.17, 0.075) * mix(0.68, 1.18, stain);
        // Green-brown patina in grooves near rib edges / floor seam
        let mut groove = if is_rib {
            let dz = (p.2 + 0.6).rem_euclid(1.2) - 0.6;
            ss(0.06, 0.12, dz.abs()) * ss(0.45, 0.72, stain)
        } else {
            let r_xy = (p.0 * p.0 + (p.1 - TUNNEL_CY).powi(2)).sqrt();
            ss(0.68, 0.94, r_xy.rem_euclid(1.0)) * ss(0.50, 0.78, stain) * 0.55
        };
        groove = groove.max(ss(0.28, 0.02, p.1) * 0.45);
        base = mixv(base, v(0.11, 0.19, 0.13), groove * 0.65);

        let mut e = v(0., 0., 0.);
        if self.shot == 28 && is_rib {
            let dist = p.2 - self.fire_z;
            if dist > -0.8 && dist < 3.5 {
                let heat = ss(3.5, 0.0, dist) * ss(-0.8, 0.1, dist);
                e = mixv(v(1.6, 0.28, 0.02), v(5.5, 2.2, 0.45), heat * heat) * heat;
            }
        }
        Mat {
            a: base,
            ro: (0.34 + 0.18 * stain).clamp(0.16, 0.72),
            sp: 0.55,
            e,
            refl: 0.06,
        }
    }

    fn earth_mat(&self, p: V, c: V, other_c: V) -> Mat {
        let d_other = (p - other_c).len() - E_R;
        let seam = ss(0.28, 0.02, d_other.abs());
        let n = (p - c).norm();
        let land_n = fbm(n * 3.8 + v(c.1 * 0.3, 1.2, 2.4), 4);
        let land = ss(0.49, 0.55, land_n);
        let ocean = mixv(v(0.015, 0.065, 0.22), v(0.04, 0.18, 0.42), ss(0.25, 0.49, land_n));
        let ground = mixv(v(0.08, 0.18, 0.06), v(0.24, 0.17, 0.09), ss(0.56, 0.74, land_n));
        let mut a = mixv(ocean, ground, land);
        let cloud = ss(0.53, 0.72, fbm(n * 5.6 + v(0.4, 2.8, self.ft * 0.03), 3));
        a = mixv(a, v(0.75, 0.78, 0.84), cloud * 0.72);
        let pulse = 0.65 + 0.35 * (self.ft * TAU).sin();
        let crack_e = mixv(v(1.6, 0.18, 0.04), v(6.5, 4.2, 3.4), seam * seam) * (seam * pulse * 1.4);
        // Subtle sunlit terminator from upper-left space
        let lit = sat(n.dot(v(0.65, 0.42, 0.62).norm()) * 0.9 + 0.20);
        let earth_e = a * (lit * 0.85) + crack_e;
        Mat {
            a,
            ro: mix(0.28, 0.72, land),
            sp: mix(0.22, 0.04, land),
            e: earth_e,
            refl: 0.,
        }
    }

    fn fire_density_wall(&self, p: V) -> f32 {
        let r_xy = (p.0 * p.0 + (p.1 - TUNNEL_CY).powi(2)).sqrt();
        if r_xy > TUNNEL_R + 0.15 {
            return 0.;
        }
        let dz = p.2 - self.fire_z;
        if dz < -0.55 || dz > 5.0 {
            return 0.;
        }
        let warp = fbm(v(p.0 * 1.2, p.1 * 1.2, p.2 * 0.8 - self.ft * 1.8), 3);
        let front = -0.35 * (1. - (r_xy / TUNNEL_R).min(1.).powi(2)) + (warp - 0.5) * 0.85;
        let in_front = ss(front - 0.32, front + 0.42, dz);
        let back = ss(5.0, 1.5, dz);
        let core = ss(0.2, 0.9, warp * 0.7 + 0.5 * in_front);
        sat(in_front * back * (0.45 + 0.75 * core))
    }

    fn fire_density_frozen(&self, p: V) -> f32 {
        let dy = p.1 - 1.55;
        let dx = p.0;
        let rad = (dx * dx + dy * dy).sqrt();
        if rad > 1.45 {
            return 0.;
        }
        let ts = self.ft * 0.08;
        // Rounded fire front standing strictly at z >= +0.185 (gap 0.055 m from visor front z=0.13)
        let curve = 0.22 * rad * rad;
        let turb = fbm(v(dx * 5.0, dy * 5.0, p.2 * 4.0 - ts * 2.5), 3);
        let surface_z = (0.185 + curve + (turb - 0.5) * 0.025).max(0.185);
        let front = ss(surface_z - 0.008, surface_z + 0.035, p.2);
        let fade_r = ss(1.40, 0.25, rad);
        let back = ss(1.6, 0.45, p.2);
        sat(front * fade_r * back * (0.55 + 0.65 * turb))
    }
}

impl World for Conduit {
    fn map(&self, p: V) -> (f32, u8) {
        let mut best = (1e9f32, WALL);

        // Two Earth spheres outside window (shot 10 only)
        if self.show_earths {
            let d1 = (p - E1_C).len() - E_R;
            let d2 = (p - E2_C).len() - E_R;
            if d1 < best.0 {
                best = (d1, EARTH1);
            }
            if d2 < best.0 {
                best = (d2, EARTH2);
            }
        }

        // Flat grated floor at y = 0 (inside tunnel)
        if p.2 >= END_Z - 0.2 && p.2 <= FAR_Z + 0.2 && p.0.abs() < TUNNEL_R + 0.2 {
            let fl = p.1;
            if fl < best.0 {
                best = (fl, FLOOR);
            }
        }

        // Tunnel outer wall + end wall + copper ribs + window cutout
        let r_xy = (p.0 * p.0 + (p.1 - TUNNEL_CY).powi(2)).sqrt();
        let wall_cyl = TUNNEL_R - r_xy;
        let end_w = p.2 - END_Z;
        let far_w = FAR_Z - p.2;
        let mut shell = wall_cyl.min(end_w).min(far_w);
        let mut shell_m = WALL;

        // Copper ribs every 1.2 m (radius 2.30 to 2.08, thickness 0.22 along z)
        if p.2 > END_Z + 0.15 && p.2 < FAR_Z - 0.2 && r_xy > 1.85 {
            let dz = (p.2 + 0.6).rem_euclid(1.2) - 0.6;
            let rib_z = dz.abs() - 0.11;
            let rib_r = (TUNNEL_R - 0.22) - r_xy;
            let rib_d = rib_z.max(rib_r);
            if rib_d < shell {
                shell = rib_d;
                shell_m = RIB;
            }
        }

        // Cut window hole on left wall for shot 10
        if self.show_window && p.0 < -1.0 {
            let wy = p.1 - WIN_C.1;
            let wz = p.2 - WIN_C.2;
            let wr = (wy * wy + wz * wz).sqrt();
            let hole = wr - WIN_R;
            shell = shell.max(-p.0 - TUNNEL_R - 0.12);
            let cut = smax(shell, -hole, 0.012);
            if cut > shell {
                shell = cut;
                shell_m = WALL;
            }
            // Round metallic window frame
            let frame_d = (wr - WIN_R).abs().max((p.0 - WIN_C.0).abs() - 0.16) - 0.045;
            if frame_d < best.0 {
                best = (frame_d, WIN_FRAME);
            }
        }

        if shell < best.0 {
            best = (shell, shell_m);
        }

        // 8 straight cable runs along z between ribs (upper arch above floor)
        if r_xy > 2.02 && p.1 > 0.10 && p.2 > END_Z + 0.05 && p.2 < FAR_Z - 0.1 {
            let mut skip = false;
            if self.show_window && p.0 < -1.2 {
                let wr = ((p.1 - WIN_C.1).powi(2) + (p.2 - WIN_C.2).powi(2)).sqrt();
                if wr < WIN_R + 0.10 {
                    skip = true;
                }
            }
            if !skip {
                let mut cd = 1e9f32;
                let cr = TUNNEL_R - 0.045;
                for i in 0..8 {
                    let ang = mix(-0.18, PI + 0.18, i as f32 / 7.0);
                    let cx = cr * ang.cos();
                    let cy = TUNNEL_CY + cr * ang.sin();
                    let dd = ((p.0 - cx).powi(2) + (p.1 - cy).powi(2)).sqrt() - 0.032;
                    if dd < cd {
                        cd = dd;
                    }
                }
                if cd < best.0 {
                    best = (cd, CABLE);
                }
            }
        }

        // Socket flange on end wall: radius 1.55, thickness 0.18, center (0, 1.25), z -1.2..-1.02
        if p.2 < 0.8 {
            let pr = (p.0 * p.0 + (p.1 - PLUG_CY).powi(2)).sqrt();
            let flange_d = (pr - 1.55).max((p.2 - (END_Z + 0.09)).abs() - 0.09) - 0.008;
            // Socket cavity behind plug when pulling out
            let cavity = (pr - 0.94).max(p.2 - (END_Z + 0.19));
            let flange_cut = if self.plug_z > 0.005 {
                smax(flange_d, -cavity, 0.008)
            } else {
                flange_d
            };
            if flange_cut < best.0 {
                best = (flange_cut, FLANGE);
            }

            if self.plug_z > 0.005 {
                let core_d = (pr - 0.91).max((p.2 - (END_Z + 0.03)).abs() - 0.04);
                if core_d < best.0 {
                    best = (core_d, SOCKET_CORE);
                }
            }

            // Four big bolts on flange at radius 1.22
            if pr > 0.95 && pr < 1.48 && p.2 > END_Z - 0.02 && p.2 < END_Z + 0.30 {
                for i in 0..4 {
                    let ang = (i as f32 + 0.5) * (PI * 0.5);
                    let bx_c = 1.22 * ang.cos();
                    let by_c = PLUG_CY + 1.22 * ang.sin();
                    let br = ((p.0 - bx_c).powi(2) + (p.1 - by_c).powi(2)).sqrt();
                    let bd = (br - 0.075).max((p.2 - (END_Z + 0.21)).abs() - 0.055) - 0.006;
                    if bd < best.0 {
                        best = (bd, BOLT);
                    }
                }
            }

            // Stepped copper plug: radius 0.92 then 0.70, centre (0, 1.25), z -1.2..-0.40 + plug_z
            if self.show_plug {
                let pz = p.2 - self.plug_z;
                let s1 = (pr - 0.92).max((pz - (-0.86)).abs() - 0.22) - 0.012;
                let s2 = (pr - 0.70).max((pz - (-0.54)).abs() - 0.14) - 0.012;
                let plug_d = smin(s1, s2, 0.018);
                if plug_d < best.0 {
                    best = (plug_d, PLUG);
                }
            }

            // Bar handle along x at (y=1.22, z=-0.14+plug_z), radius 0.045, length 1.3, two brackets
            if self.show_handle {
                let hz = -0.14 + self.plug_z;
                let bar = cap(p, v(-0.65, 1.22, hz), v(0.65, 1.22, hz), 0.045, 0.045);
                if bar < best.0 {
                    best = (bar, HANDLE);
                }
                if self.show_plug {
                    for sx in [-0.46f32, 0.46f32] {
                        let brk = cap(
                            p,
                            v(sx, 1.22, -0.42 + self.plug_z),
                            v(sx, 1.22, hz),
                            0.036,
                            0.036,
                        );
                        if brk < best.0 {
                            best = (brk, HANDLE);
                        }
                    }
                }
            }
        }

        // Ant-Man
        if let Some(m) = &self.man {
            let md = m.map(p);
            if md.0 < best.0 {
                best = md;
            }
        }

        // Blue ear comm LED dot on left ear disc (shots 13, 15)
        if self.ear_led_on > 0.01 {
            let ld = (p - self.ear_led_pos).len() - 0.011;
            if ld < best.0 {
                best = (ld, EAR_LED);
            }
        }

        best
    }

    fn mat(&self, p: V, n: V, m: u8) -> Mat {
        match m {
            FLOOR => {
                let gx = (p.0 * 10.0).rem_euclid(1.0);
                let gz = (p.2 * 10.0).rem_euclid(1.0);
                let bar = ss(0.18, 0.24, gx).min(ss(0.18, 0.24, gz));
                let grime = fbm(p * 4.5, 2);
                let a = mixv(v(0.018, 0.016, 0.016), v(0.075, 0.068, 0.064), bar)
                    * mix(0.7, 1.15, grime);
                Mat {
                    a,
                    ro: mix(0.82, 0.42, bar),
                    sp: mix(0.03, 0.26, bar),
                    e: v(0., 0., 0.),
                    refl: 0.,
                }
            }
            WALL => {
                let stain = fbm(p * 2.8, 3);
                let seam_z = (p.2 + 0.6).rem_euclid(1.2) - 0.6;
                let seam = ss(0.025, 0.0, (seam_z.abs() - 0.12).abs());
                let a = v(0.032, 0.036, 0.044) * mix(0.72, 1.25, stain) * mix(1.0, 0.55, seam);
                Mat {
                    a,
                    ro: (0.48 + 0.22 * stain).clamp(0.28, 0.85),
                    sp: 0.22,
                    e: v(0., 0., 0.),
                    refl: 0.,
                }
            }
            RIB => self.copper_mat(p, true),
            PLUG => self.copper_mat(p, false),
            CABLE => Mat {
                a: v(0.018, 0.020, 0.024),
                ro: 0.62,
                sp: 0.06,
                e: v(0., 0., 0.),
                refl: 0.,
            },
            FLANGE => {
                let pr = (p.0 * p.0 + (p.1 - PLUG_CY).powi(2)).sqrt();
                let ang = (p.1 - PLUG_CY).atan2(p.0);
                let pulse = 0.55 + 0.45 * (self.ft * 1.4).sin();
                // Thin emerald lock rings + 4 radial lock lines
                let r1 = ss(0.016, 0.004, (pr - 1.40).abs());
                let r2 = ss(0.014, 0.004, (pr - 1.05).abs());
                let rad_line =
                    ss(0.018, 0.004, ((ang * 2.0).sin()).abs() * pr) * ss(0.95, 1.05, pr) * ss(1.52, 1.42, pr);
                let em = (r1 + r2 + rad_line * 0.8).clamp(0., 1.);
                let mut mt = Mat {
                    a: v(0.048, 0.052, 0.056) * mix(0.75, 1.15, fbm(p * 6., 2)),
                    ro: 0.36,
                    sp: 0.34,
                    e: v(0.06, 1.25, 0.52) * (em * pulse),
                    refl: 0.,
                };
                if em > 0.2 {
                    mt.ro = 0.14;
                }
                mt
            }
            BOLT => Mat {
                a: v(0.16, 0.14, 0.13),
                ro: 0.32,
                sp: 0.42,
                e: v(0., 0., 0.),
                refl: 0.,
            },
            HANDLE => {
                let mut mt = self.copper_mat(p, false);
                mt.a = mixv(mt.a, v(0.28, 0.13, 0.06), 0.35);
                mt.ro = 0.28;
                mt
            }
            SOCKET_CORE => Mat {
                a: v(1., 1., 1.),
                ro: 0.2,
                sp: 0.0,
                e: v(8.5, 8.2, 7.6) * self.socket_glow,
                refl: 0.,
            },
            WIN_FRAME => Mat {
                a: v(0.065, 0.062, 0.060),
                ro: 0.34,
                sp: 0.35,
                e: v(0., 0., 0.),
                refl: 0.,
            },
            EARTH1 => self.earth_mat(p, E1_C, E2_C),
            EARTH2 => self.earth_mat(p, E2_C, E1_C),
            EAR_LED => Mat {
                a: v(0.1, 0.3, 0.8),
                ro: 0.1,
                sp: 0.0,
                e: v(0.4, 1.6, 4.2) * self.ear_led_on,
                refl: 0.,
            },
            _ => {
                if let Some(man) = &self.man {
                    let mut mt = man.mat(p, n, m);
                    if m == LENS {
                        mt.refl = self.lens_refl;
                        // Shot 12 frames 430-432: dark stroke text on his LEFT lens (q.0 < 0)
                        if self.lens_text {
                            let q = man.head_f.to_local(p);
                            if q.0 < 0.0 {
                                // Looking from plug side (+z), head_f.x points screen-LEFT, so negate u
                                let u = -(q.0 + 0.043) / 0.0068;
                                let w = (q.1 - 0.012) / 0.0068;
                                let d1 = text_d(u, w - 1.30, "404:");
                                let d2 = text_d(u, w, "ESCAPE");
                                let d3 = text_d(u, w + 1.30, "NOT FOUND");
                                let d = d1.min(d2).min(d3);
                                let ink = ss(0.14, 0.05, d);
                                if ink > 0.01 {
                                    mt.a = mixv(mt.a, v(0.01, 0.0, 0.0), ink);
                                    mt.e = mt.e * mix(1.0, 0.04, ink);
                                }
                            }
                        }
                    }
                    mt
                } else {
                    Mat {
                        a: v(0.05, 0.05, 0.05),
                        ro: 0.5,
                        sp: 0.04,
                        e: v(0., 0., 0.),
                        refl: 0.,
                    }
                }
            }
        }
    }

    fn bump(&self, p: V, m: u8) -> f32 {
        match m {
            FLOOR => {
                let gx = (p.0 * 10.0).rem_euclid(1.0);
                let gz = (p.2 * 10.0).rem_euclid(1.0);
                let bar = ss(0.18, 0.24, gx).min(ss(0.18, 0.24, gz));
                0.0028 * bar
            }
            RIB | PLUG | HANDLE => 0.0012 * noise(p * 24.0),
            WALL => 0.0010 * noise(p * 14.0),
            _ => {
                if let Some(man) = &self.man {
                    man.bump(p, m)
                } else {
                    0.
                }
            }
        }
    }

    fn sky(&self, d: V) -> V {
        if self.show_earths {
            // Black space with sparse faint stars
            let s = hash(
                (d.0 * 220.0) as i32,
                (d.1 * 220.0) as i32,
                (d.2 * 220.0) as i32,
            );
            let star = if s > 0.9965 { (s - 0.9965) * 400.0 } else { 0.0 };
            return v(0.002, 0.003, 0.006) + v(0.75, 0.85, 1.0) * star;
        }
        v(0.008, 0.008, 0.012)
    }

    fn glow(&self, o: V, d: V, t: f32) -> V {
        let mut out = v(0., 0., 0.);

        // Soft blue halo on ear comm LED (shots 13, 15)
        if self.ear_led_on > 0.01 {
            let (dist, rt) = ray_seg(o, d, self.ear_led_pos, self.ear_led_pos + v(0., 1e-4, 0.));
            if rt < t {
                let g = (-dist * dist / (0.022 * 0.022)).exp();
                out += v(0.20, 0.55, 1.0) * (g * 0.9 * self.ear_led_on);
            }
        }

        // White light ring leaking around socket when plug breaks free (shot 27)
        if self.socket_glow > 0.05 && d.2 < -0.05 {
            let tz = (END_Z + 0.14 - o.2) / d.2;
            if tz > 0. && tz < t {
                let hp = o + d * tz;
                let pr = (hp.0 * hp.0 + (hp.1 - PLUG_CY).powi(2)).sqrt();
                let ring = (pr - 0.93).abs();
                let g = (-ring * ring / (0.08 * 0.08)).exp();
                out += v(1.0, 0.95, 0.88) * (g * 2.2 * self.socket_glow);
            }
        }

        // Shot 28: rushing wall of white fire (volume, 22 samples)
        if self.fire_active && !self.fire_slow {
            let a = if d.2.abs() > 1e-4 {
                ((self.fire_z - 0.6) - o.2) / d.2
            } else {
                0.0
            };
            let b = if d.2.abs() > 1e-4 {
                ((self.fire_z + 4.8) - o.2) / d.2
            } else {
                t
            };
            let (ta, tb) = (a.min(b).max(0.05), a.max(b).min(t));
            if tb > ta {
                out += volume(o, d, ta, tb, 22, 0.8, |p| self.fire_density_wall(p));
            }
        }

        // Shot 29: rounded frozen white fire front standing at z = +0.185 (gap 0.055 m from visor z=0.13)
        if self.fire_active && self.fire_slow {
            let a = if d.2.abs() > 1e-4 {
                (0.16 - o.2) / d.2
            } else {
                0.0
            };
            let b = if d.2.abs() > 1e-4 {
                (1.55 - o.2) / d.2
            } else {
                t
            };
            let (ta, tb) = (a.min(b).max(0.05), a.max(b).min(t));
            if tb > ta {
                out += volume(o, d, ta, tb, 22, 0.95, |p| self.fire_density_frozen(p));
            }
        }

        // Shot 31: red mist volume drifting in front of him
        if self.red_mist > 0.01 {
            let ta = 0.12f32;
            let tb = t.min(2.2);
            if tb > ta {
                out += volume_tint(
                    o,
                    d,
                    ta,
                    tb,
                    16,
                    0.55 * self.red_mist,
                    v(1.0, 0.06, 0.03),
                    |p| {
                        let n = noise(p * 2.4 + v(0., -self.ft * 0.25, self.ft * 0.12));
                        let radial = ss(2.2, 0.2, (p.0 * p.0 + (p.1 - 1.45).powi(2)).sqrt());
                        sat(n * radial)
                    },
                );
            }
        }

        out
    }
}

fn hold_pose(ft: f32) -> Pose {
    let breath = 0.006 * (ft * 0.4 * TAU).sin();
    let hand_r = Hand {
        pos: v(0.28, 1.265, -0.03),
        f: v(0., -0.35, -1.).norm(),
        n: v(0., -1., 0.2).norm(),
        curl: [0.5, 0.95, 0.95, 0.95, 0.95],
        spread: 0.04,
        thumb: 0.5,
    };
    let hand_l = Hand {
        pos: v(-0.28, 1.265, -0.03),
        f: v(0., -0.35, -1.).norm(),
        n: v(0., -1., 0.2).norm(),
        curl: [0.5, 0.95, 0.95, 0.95, 0.95],
        spread: 0.04,
        thumb: 0.5,
    };
    Pose {
        pelvis: v(0., 0.86, 0.62),
        chest: v(0., 1.28 + breath, 0.42),
        head: v(0., 1.54 + breath * 0.6, 0.30),
        hf: v(0., -0.05, -1.).norm(),
        hu: v(0., 1., 0.),
        side: v(1., 0., 0.),
        hands: [hand_r, hand_l],
        epole: [v(0.85, -0.5, 0.35).norm(), v(-0.85, -0.5, 0.35).norm()],
        feet: [v(0.17, 0.085, 0.45), v(-0.17, 0.085, 0.93)],
        kpole: [v(0., 0., -1.), v(0., 0., -1.)],
        footf: [v(0.05, 0., -1.).norm(), v(-0.05, 0., -1.).norm()],
    }
}

fn s27_pose(ft: f32) -> (Pose, f32, f32) {
    let mut pose = hold_pose(ft);
    let free = ss(48.58, 48.72, ft);
    let pull_u = lin(47.20, 48.60, ft);
    // Stick-slip jerks during pull
    let jerk = (pull_u * 18.0).sin().max(0.0) * 0.025 * (1.0 - free);
    let slide = 0.35 * ss(0.0, 1.0, pull_u) + jerk + 0.20 * eout(48.58, 48.80, ft);
    let socket_glow = ss(48.55, 48.65, ft) * 1.6 + 0.35 * pull_u;

    let lean = 0.16 * ss(0.0, 0.85, pull_u) + 0.09 * ss(48.705, 48.845, ft);
    pose.pelvis.2 += lean;
    pose.chest.2 += lean * 1.15;
    pose.head.2 += lean * 1.1;
    pose.chest.1 -= 0.03 * lean;
    let bar_z = -0.03 + slide;
    pose.hands[0].pos.2 = bar_z;
    pose.hands[1].pos.2 = bar_z;
    (pose, slide, socket_glow)
}

fn facing_fire_pose(ft: f32) -> Pose {
    let breath = 0.006 * (ft * 0.4 * TAU).sin();
    let head = v(0., 1.55, 0.);
    // Facing +z: right is -x, left is +x
    let hand_r = Hand {
        pos: v(-0.25, 0.92, -0.02),
        f: v(0., -0.92, 0.38).norm(),
        n: v(1., 0., 0.15).norm(),
        curl: [0.4, 0.45, 0.45, 0.45, 0.45],
        spread: 0.04,
        thumb: 0.4,
    };
    let hand_l = Hand {
        pos: v(0.25, 0.92, -0.02),
        f: v(0., -0.92, 0.38).norm(),
        n: v(-1., 0., 0.15).norm(),
        curl: [0.4, 0.45, 0.45, 0.45, 0.45],
        spread: 0.04,
        thumb: 0.4,
    };
    Pose {
        pelvis: v(0., 0.86, -0.14),
        chest: v(0., 1.29 + breath, -0.06),
        head,
        hf: v(0., 0., 1.),
        hu: v(0., 1., 0.),
        side: v(-1., 0., 0.),
        hands: [hand_r, hand_l],
        epole: [v(-0.4, 0.1, -0.9).norm(), v(0.4, 0.1, -0.9).norm()],
        feet: [v(-0.14, 0.085, -0.16), v(0.14, 0.085, -0.10)],
        kpole: [v(0., 0., 1.), v(0., 0., 1.)],
        footf: [v(-0.08, 0., 1.).norm(), v(0.08, 0., 1.).norm()],
    }
}

fn base_lights(ft: f32, alarm_on: bool) -> Vec<Light> {
    let mut lights = vec![
        // Warm copper glow from below
        Light {
            p: v(0., 0.15, -0.7),
            c: v(1.0, 0.45, 0.15) * 3.0,
            dir: v(0., 1., 0.),
            ci: -2.,
            co: -2.,
            soft: 10.,
            fog: 0.015,
            skip: 0.08,
        },
        // Cool weak rim from the far tunnel
        Light {
            p: v(0., 2.2, 6.0),
            c: v(0.5, 0.7, 1.0) * 8.0,
            dir: v(0., -0.2, -1.),
            ci: -2.,
            co: -2.,
            soft: 10.,
            fog: 0.010,
            skip: 0.12,
        },
    ];
    if alarm_on {
        let pulse = 0.25 + 0.75 * (0.5 + 0.5 * (ft * TAU).sin()).powi(2);
        lights.push(Light {
            p: v(1.2, 2.6, -0.6),
            c: v(1.0, 0.06, 0.04) * (2.5 * pulse),
            dir: v(-0.4, -0.8, 0.3).norm(),
            ci: -2.,
            co: -2.,
            soft: 10.,
            fog: 0.012,
            skip: 0.10,
        });
    }
    lights
}

fn falling_sparks(ft: f32, count: i32, z_center: f32, x_span: f32) -> Vec<Part> {
    let mut parts = Vec::with_capacity(count as usize);
    for i in 0..count {
        let ph = (ft * (0.9 + 0.8 * hash(i, 3, 1)) + hash(i, 7, 2)).rem_euclid(1.0);
        let x = (hash(i, 11, 4) - 0.5) * x_span;
        let z = z_center + (hash(i, 13, 5) - 0.5) * 0.9;
        let y = mix(2.75, 0.05, ph * ph);
        let c = mixv(v(3.5, 1.3, 0.25), v(7.5, 5.8, 3.4), hash(i, 19, 6));
        parts.push(Part {
            p: v(x, y, z),
            r: 0.008 + 0.008 * hash(i, 23, 7),
            c: c * (1. - 0.5 * ph),
        });
    }
    parts
}

pub fn render(c: &Ctx) -> Vec<u8> {
    let ft = c.f as f32 / 24.0;
    let alarm_on = (12..=28).contains(&c.shot);

    let mut set = Conduit {
        shot: c.shot,
        ft,
        man: None,
        show_plug: true,
        show_handle: true,
        show_window: false,
        show_earths: false,
        plug_z: 0.,
        socket_glow: 0.,
        ear_led_on: 0.,
        ear_led_pos: v(-0.120, 1.54, 0.292),
        lens_refl: 0.18,
        lens_text: false,
        fire_z: 30.,
        fire_active: false,
        fire_slow: false,
        red_mist: 0.,
    };

    let mut lights = base_lights(ft, alarm_on);
    let mut parts = vec![];
    let mut cam = v(1.0, 1.7, 2.4);
    let mut tgt = v(0., 1.25, -0.3);
    let mut fov = 46.;
    let mut amb = v(0.014, 0.015, 0.018);
    let mut exposure = 1.0f32;
    let mut tmax = 18.0f32;
    let mut roll = 0.0f32;

    match c.shot {
        7 => {
            let pose = hold_pose(ft);
            set.man = Some(Man::new(&pose));
            let s = ss(0., 1., c.u);
            cam = mixv(v(1.05, 1.75, 2.5), v(0.95, 1.70, 2.2), s);
            tgt = v(0., 1.25, -0.3);
            fov = 48.;
        }
        10 => {
            let pose = hold_pose(ft);
            let man = Man::new(&pose);
            let head_pos = man.head_f.o;
            set.man = Some(man);
            set.show_window = true;
            set.show_earths = true;
            let s = ss(0.1, 0.6, c.u);
            cam = mixv(v(0.9, 1.6, -0.7), v(-0.7, 1.65, 0.55), s);
            tgt = mixv(head_pos, v(-2.2, 1.7, 0.95), s);
            fov = 58.;
            tmax = 20.;
            let pulse = 0.45 + 0.55 * (0.5 + 0.5 * (ft * TAU).sin());
            lights.push(Light {
                p: v(-5.4, 1.5, 1.0),
                c: v(1.0, 0.35, 0.18) * (14.0 * pulse),
                dir: v(1., 0., 0.),
                ci: -2.,
                co: -2.,
                soft: 8.,
                fog: 0.008,
                skip: 0.15,
            });
            // Rising debris Parts outside the window near the overlap crack
            for i in 0..22 {
                let ph = (ft * 0.22 + hash(i, 5, 9)).rem_euclid(1.0);
                let x = mix(-5.8, -7.2, hash(i, 2, 11));
                let y = mix(0.3, 3.6, ph);
                let z = mix(-0.4, 2.2, hash(i, 8, 13));
                parts.push(Part {
                    p: v(x, y, z),
                    r: 0.025 + 0.035 * hash(i, 15, 3),
                    c: mixv(v(2.6, 0.55, 0.12), v(5.5, 4.0, 2.8), hash(i, 19, 7)) * pulse,
                });
            }
        }
        12 => {
            let pose = hold_pose(ft);
            let mut man = Man::new(&pose);
            man.lens = 1.35;
            set.man = Some(man);
            set.show_plug = false;
            set.show_handle = false;
            set.lens_text = (430..=432).contains(&c.f);
            let s = ss(0., 1., c.u);
            cam = mixv(v(0.10, 1.55, -0.42), v(0.09, 1.55, -0.40), s);
            tgt = v(0., 1.55, 0.28);
            fov = 34.;
        }
        13 => {
            let mut pose = hold_pose(ft);
            let man_ref = Man::new(&pose);
            let ear_target = man_ref.head_f.to_world(v(-0.145, 0.0, -0.008));
            // Left hand leaves bar, moves in 0.5 s to ear disc, taps at t = 0.8
            let move_in = eout(0.0, 0.5, c.t);
            let tap = ss(0.68, 0.80, c.t) * (1. - ss(0.80, 0.94, c.t));
            let w_pos = mixv(pose.hands[1].pos, ear_target + v(-0.022, 0.0, 0.0), move_in)
                + v(0.024 * tap, 0., 0.);
            pose.hands[1].pos = w_pos;
            pose.hands[1].f = mixv(
                pose.hands[1].f,
                v(0.18, 0.94, 0.22).norm(),
                move_in,
            )
            .norm();
            pose.hands[1].n = mixv(
                pose.hands[1].n,
                v(1., 0., 0.),
                move_in,
            )
            .norm();
            pose.hands[1].curl = [
                mix(0.5, 0.35, move_in),
                mix(0.95, 0.12, move_in),
                mix(0.95, 0.65, move_in),
                mix(0.95, 0.72, move_in),
                mix(0.95, 0.78, move_in),
            ];
            let man = Man::new(&pose);
            let ear_led = man.head_f.to_world(v(-0.123, -0.006, -0.008));
            set.ear_led_pos = ear_led;
            set.ear_led_on = ss(0.76, 0.86, c.t);
            set.man = Some(man);
            cam = v(-1.18, 1.6, 0.20) + shake(ft, 13.0, 0.004);
            tgt = v(0., 1.55, 0.22);
            fov = 36.;
            if set.ear_led_on > 0.01 {
                lights.push(Light {
                    p: ear_led + v(-0.08, 0.01, -0.02),
                    c: v(0.20, 0.55, 1.0) * (0.28 * set.ear_led_on),
                    dir: v(1., 0., 0.),
                    ci: -2.,
                    co: -2.,
                    soft: 6.,
                    fog: 0.,
                    skip: 0.04,
                });
            }
        }
        15 => {
            let mut pose = hold_pose(ft);
            // Head sinks 9 degrees forward from film time 23.9 to 24.7
            let drop = 9.0f32.to_radians() * ss(23.9, 24.7, ft);
            pose.hf = pose.hf.rot(v(1.0, 0.0, 0.0), -drop).norm();
            let man = Man::new(&pose);
            let ear_led = man.head_f.to_world(v(-0.123, -0.006, -0.008));
            set.ear_led_pos = ear_led;
            set.ear_led_on = 1.0;
            set.man = Some(man);
            set.show_plug = false;
            set.show_handle = false;
            cam = v(0.32, 1.52, -0.45) + shake(ft, 15.0, 0.005);
            tgt = v(0., 1.52, 0.28);
            fov = 38.;
            lights.push(Light {
                p: ear_led + v(-0.08, 0.01, -0.02),
                c: v(0.20, 0.55, 1.0) * 0.28,
                dir: v(1., 0., 0.),
                ci: -2.,
                co: -2.,
                soft: 6.,
                fog: 0.,
                skip: 0.04,
            });
            parts = falling_sparks(ft, 24, 0.25, 1.4);
        }
        18 => {
            let pose = hold_pose(ft);
            let mut man = Man::new(&pose);
            // Lens light dips from 1.0 to 0.25 across 28.35..29.75 ("FOUR EGGS bilkul mat bhoolna!"), then recovers to 0.55 across 29.95..30.6
            let dip = mix(1.0, 0.25, ss(28.35, 29.75, ft));
            man.lens = mix(dip, 0.55, ss(29.95, 30.6, ft));
            let lens_c = man.head_f.to_world(v(0.043, 0.012, 0.118));
            let lens_fwd = man.head_f.z;
            set.man = Some(man);
            set.show_plug = true; // visible in reflection on lens!
            set.show_handle = true;
            set.lens_refl = 0.85;
            cam = lens_c + lens_fwd * 0.17;
            tgt = lens_c;
            fov = 34.;
        }
        26 => {
            let mut pose = hold_pose(ft);
            let brace = eout(0.0, 0.6, c.t);
            pose.feet[0].0 += 0.05 * brace;
            pose.feet[1].0 -= 0.05 * brace;
            pose.hands[0].curl = [0.6, 0.99, 0.99, 0.99, 0.99];
            pose.hands[1].curl = [0.6, 0.99, 0.99, 0.99, 0.99];
            let s = ss(0., 1., c.u);
            cam = mixv(v(0., 0.75, -0.32), v(0., 0.90, -0.28), s);
            tgt = v(0., 1.5, 0.35);
            let look = ss(0.15, 0.85, c.t);
            pose.hf = mixv(pose.hf, (cam - pose.head).norm(), look).norm();
            set.man = Some(Man::new(&pose));
            set.show_plug = false;
            set.show_handle = true; // hands grip bar above camera line of sight
            fov = 56.;
        }
        27 => {
            let (pose, slide, socket_glow) = s27_pose(ft);
            set.plug_z = slide;
            set.socket_glow = socket_glow;
            set.man = Some(Man::new(&pose));

            cam = s27_cam(slide) + s27_shake(ft);
            tgt = s27_tgt(slide);
            fov = S27_FOV;

            if set.socket_glow > 0.05 {
                lights.push(Light {
                    p: v(0., PLUG_CY, -0.85),
                    c: v(1.0, 0.96, 0.88) * (14.0 * set.socket_glow),
                    dir: v(0., 0., 1.),
                    ci: -2.,
                    co: -2.,
                    soft: 6.,
                    fog: 0.008,
                    skip: 0.08,
                });
            }
            if ft >= 48.56 {
                let dt = (ft - 48.56).max(0.);
                for i in 0..32 {
                    let ang = hash(i, 1, 7) * TAU;
                    let spd = 1.4 + 2.8 * hash(i, 2, 9);
                    let r = 0.92 + spd * dt * 0.65;
                    let z = -1.00 + (0.8 + 2.2 * hash(i, 3, 11)) * dt;
                    parts.push(Part {
                        p: v(r * ang.cos(), PLUG_CY + r * ang.sin() - 1.5 * dt * dt, z),
                        r: 0.012 + 0.012 * hash(i, 4, 13),
                        c: mixv(v(5.0, 2.2, 0.4), v(8.5, 7.8, 6.5), hash(i, 5, 17)),
                    });
                }
            }
        }
        28 => {
            // No man. Fire wall rushes from z=30 to z=1.5 (slow at first, then fast: ein)
            set.man = None;
            set.fire_active = true;
            set.fire_slow = false;
            let k = ein(0., 1., c.u);
            set.fire_z = mix(30.0, 1.5, k);
            cam = v(0., TUNNEL_CY, mix(1.5, -0.5, ss(0., 1., c.u))) + shake(ft, 28.0, 0.012 * k);
            tgt = v(0., TUNNEL_CY, 30.0);
            fov = 60.;
            tmax = 38.0;
            lights.push(Light {
                p: v(0., TUNNEL_CY, (set.fire_z - 0.8).max(0.2)),
                c: v(1.0, 0.65, 0.30) * 32.0,
                dir: v(0., 0., -1.),
                ci: -2.,
                co: -2.,
                soft: 8.,
                fog: 0.025,
                skip: 0.15,
            });
            // Sparks flying ahead of the fire wall toward -z
            for i in 0..36 {
                let ph = (ft * 1.4 + hash(i, 9, 3)).rem_euclid(1.0);
                let ang = hash(i, 4, 1) * TAU;
                let rad = 0.25 + 1.85 * hash(i, 6, 2);
                let z = set.fire_z - mix(0.2, 9.5, ph);
                parts.push(Part {
                    p: v(rad * ang.cos(), TUNNEL_CY + rad * ang.sin(), z),
                    r: 0.016 + 0.020 * hash(i, 12, 8),
                    c: mixv(v(4.0, 1.4, 0.2), v(8.0, 6.8, 5.2), hash(i, 15, 5)),
                });
            }
        }
        29 => {
            // Faces +z toward the fire, head at (0, 1.55, 0)
            let pose = facing_fire_pose(ft);
            let mut man = Man::new(&pose);
            man.crack = ss(0.15, 0.80, c.u);
            set.man = Some(man);
            set.fire_active = true;
            set.fire_slow = true;
            // Camera at (1.15, 1.55, 0.12) looking at (0.02, 1.55, 0.14): helmet RIGHT, fire LEFT, gap center
            cam = v(1.15, 1.55, 0.12) + shake(ft, 29.0, 0.002);
            tgt = v(0.02, 1.55, 0.14);
            fov = 32.;
            // Orange-white light right in front of the visor from the fire surface
            lights.push(Light {
                p: v(0., 1.55, 0.26),
                c: v(1.0, 0.72, 0.42) * 1.4,
                dir: v(0., 0., -1.),
                ci: -2.,
                co: -2.,
                soft: 8.,
                fog: 0.018,
                skip: 0.04,
            });
            amb = v(0.012, 0.012, 0.015);
        }
        31 => {
            // Faces +z, cracked helmet, red flood from below, fire falling away, red mist, tilt/nod/half shrug
            let mut pose = facing_fire_pose(ft);
            let nod = 3.5f32.to_radians() * ss(0.35, 0.72, c.u);
            let roll_h = 5.0f32.to_radians() * ss(0.08, 0.45, c.u);
            pose.hf = v(0.0, -nod.sin(), nod.cos()).norm();
            pose.hu = v(roll_h.sin(), roll_h.cos(), 0.0).norm();
            // Subtle half shrug lifting chest slightly
            pose.chest.1 += 0.012 * ss(0.15, 0.60, c.u);
            let mut man = Man::new(&pose);
            man.crack = 1.0;
            set.man = Some(man);
            let red_in = ss(0.0, 0.30, c.t);
            let fire_out = 1.0 - ss(0.0, 0.85, c.u);
            set.red_mist = 0.14 * red_in;
            cam = v(0.06, 1.52, 0.62) + shake(ft, 31.0, 0.001);
            tgt = v(0., 1.55, 0.02);
            fov = 42.;
            roll = 0.;
            // Red light flood from below rising in 0.3 s
            lights.push(Light {
                p: v(0., 1.1, 0.3),
                c: v(1.0, 0.05, 0.03) * (0.65 * red_in),
                dir: v(0., 1., -0.5).norm(),
                ci: -2.,
                co: -2.,
                soft: 8.,
                fog: 0.022,
                skip: 0.05,
            });
            // White fire light from the front falling away
            lights.push(Light {
                p: v(0.08, 1.58, 0.55),
                c: v(1.0, 0.72, 0.45) * (0.15 * fire_out),
                dir: v(0., 0., -1.),
                ci: -2.,
                co: -2.,
                soft: 8.,
                fog: 0.,
                skip: 0.05,
            });
            exposure = 0.90;
        }
        _ => {}
    }

    let view = View {
        cam,
        tgt,
        fov,
        roll,
        focus: (tgt - cam).len().max(0.1),
        dof: 0.,
        amb,
        exposure,
        fade: 0.,
        tmax,
        frame: c.f,
        lights,
        parts,
    };

    frame(&set, &view, c.w, c.h)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_conduit(shot: i32, show_window: bool, show_earths: bool) -> Conduit {
        Conduit {
            shot,
            ft: 10.0,
            man: Some(Man::new(&hold_pose(10.0))),
            show_plug: true,
            show_handle: true,
            show_window,
            show_earths,
            plug_z: 0.,
            socket_glow: 0.,
            ear_led_on: 0.,
            ear_led_pos: v(-0.120, 1.54, 0.292),
            lens_refl: 0.18,
            lens_text: false,
            fire_z: 30.,
            fire_active: false,
            fire_slow: false,
            red_mist: 0.,
        }
    }

    #[test]
    fn s10_window_axis_unobstructed_to_exterior() {
        let set = test_conduit(10, true, true);
        for i in 0..=35 {
            let x = mix(-2.0, -5.5, i as f32 / 35.0);
            let p = v(x, WIN_C.1, WIN_C.2);
            let (d, m) = set.map(p);
            assert!(
                d > 0.05,
                "S10 window axis blocked at x={x:.2}: d={d:.4}, mat={m}"
            );
        }
        let (d_e1, m_e1) = set.map(v(E1_C.0 + E_R, E1_C.1, E1_C.2));
        assert_eq!(m_e1, EARTH1, "E1 surface not visible outside window");
        assert!(d_e1.abs() < 0.05, "E1 surface offset too large: {d_e1}");
        let (d_e2, m_e2) = set.map(v(E2_C.0 + E_R, E2_C.1, E2_C.2));
        assert_eq!(m_e2, EARTH2, "E2 surface not visible outside window");
        assert!(d_e2.abs() < 0.05, "E2 surface offset too large: {d_e2}");
    }

    #[test]
    fn s27_camera_outside_rib() {
        for f in 1133..1181 {
            let ft = f as f32 / 24.0;
            let (pose, slide, socket_glow) = s27_pose(ft);
            let mut set = test_conduit(27, false, false);
            set.ft = ft;
            set.plug_z = slide;
            set.socket_glow = socket_glow;
            set.man = Some(Man::new(&pose));
            let base = s27_cam(slide);
            for (label, cam) in [("base", base), ("shake", base + s27_shake(ft))] {
                let r_xy = (cam.0 * cam.0 + (cam.1 - TUNNEL_CY).powi(2)).sqrt();
                assert!(
                    r_xy < TUNNEL_R - 0.22,
                    "S27 {label} camera radius {r_xy:.3} at f={f} intersects rib inner radius {}",
                    TUNNEL_R - 0.22
                );
                let (d, m) = set.map(cam);
                assert!(
                    d > 0.2,
                    "S27 {label} camera too close to geometry at f={f}: d={d:.4}, mat={m}"
                );
            }
        }
    }

    #[test]
    fn s27_wrist_lock_and_reach_through_release() {
        let th = (S27_FOV.to_radians() * 0.5).tan();
        let asp = 9.0 / 16.0;
        for f in 1133..1181 {
            let ft = f as f32 / 24.0;
            let (pose, slide, _) = s27_pose(ft);
            let target_z = -0.03 + slide;
            let tgt = s27_tgt(slide);
            let base = s27_cam(slide);
            for (label, cam) in [("base", base), ("shake", base + s27_shake(ft))] {
                let fwd = (tgt - cam).norm();
                let right = fwd.cross(v(0., 1., 0.)).norm();
                let up = right.cross(fwd);
                for i in 0..2 {
                    assert!(
                        (pose.hands[i].pos.2 - target_z).abs() < 1e-5,
                        "S27 hand {i} wrist Z mismatch at frame {f}: got {}, want {target_z}",
                        pose.hands[i].pos.2
                    );
                    let rel = pose.hands[i].pos - cam;
                    let z = rel.dot(fwd);
                    assert!(
                        z > 0.0,
                        "S27 {label} hand {i} behind camera at frame {f}: z={z:.4}"
                    );
                    let ndc_x = rel.dot(right) / (z * th * asp);
                    let ndc_y = rel.dot(up) / (z * th);
                    assert!(
                        ndc_x.abs() <= 0.85 && ndc_y.abs() <= 0.85,
                        "S27 {label} hand {i} wrist NDC out of bounds at frame {f}: ({ndc_x:.3}, {ndc_y:.3})"
                    );
                }
            }
            let man = Man::new(&pose);
            for i in 0..2 {
                let d = (pose.hands[i].pos - man.shoulders[i]).len();
                assert!(
                    d <= 0.555,
                    "S27 hand {i} over-extended at frame {f}: dist={d:.4} > 0.555"
                );
            }
        }
    }

    #[test]
    fn s27_wrist_sightlines_clear() {
        for f in 1133..1181 {
            let ft = f as f32 / 24.0;
            let (pose, slide, socket_glow) = s27_pose(ft);
            let man = Man::new(&pose);
            let mut set_no_man = test_conduit(27, false, false);
            set_no_man.ft = ft;
            set_no_man.plug_z = slide;
            set_no_man.socket_glow = socket_glow;
            set_no_man.man = None;

            // Reproduce antman.rs Man::groups[0] torso group exactly (groups field is private).
            let up_body = (pose.chest - pose.pelvis).norm();
            let side = pose.side.norm();
            let sh_w = 0.195;
            let waist = mixv(pose.pelvis, pose.chest, 0.42);
            let neck_base = pose.chest + up_body * 0.125;
            let neck_top = pose.head - man.head_f.y * 0.075 - man.head_f.z * 0.01;
            let torso = Group::new(
                vec![
                    (cap_new(pose.pelvis - up_body * 0.02, waist, 0.122, 0.112), SUIT),
                    (cap_new(waist, pose.chest + up_body * 0.03, 0.112, 0.165), SUIT),
                    (
                        cap_new(
                            pose.chest + side * (sh_w * 0.72) + up_body * 0.06,
                            pose.chest - side * (sh_w * 0.72) + up_body * 0.06,
                            0.085,
                            0.085,
                        ),
                        SUIT,
                    ),
                    (cap_new(neck_base, neck_top, 0.058, 0.055), SUIT),
                ],
                0.055,
            );

            let base = s27_cam(slide);
            for (label, cam) in [("base", base), ("shake", base + s27_shake(ft))] {
                for i in 0..2 {
                    let rel = pose.hands[i].pos - cam;
                    let dist = rel.len();
                    let end_s = (dist - 0.08).max(0.0);
                    let steps = ((end_s / 0.01).ceil() as usize).max(1);
                    let dir = rel * (1.0 / dist.max(1e-6));
                    for k in 0..=steps {
                        let s = end_s * (k as f32 / steps as f32);
                        let p = cam + dir * s;
                        if let Some((td, _)) = torso.map(p, 1e9) {
                            assert!(
                                td > 0.0,
                                "S27 {label} torso occludes wrist {i} at f={f} s={s:.3}: td={td:.4}"
                            );
                        }
                        let hd = (p - man.head_f.o).len() - 0.145;
                        assert!(
                            hd > 0.0,
                            "S27 {label} head occludes wrist {i} at f={f} s={s:.3}: hd={hd:.4}"
                        );
                        let (cd, cm) = set_no_man.map(p);
                        assert!(
                            cd > 0.0,
                            "S27 {label} conduit occludes wrist {i} at f={f} s={s:.3}: cd={cd:.4} mat={cm}"
                        );
                    }
                }
            }
        }
    }
}
