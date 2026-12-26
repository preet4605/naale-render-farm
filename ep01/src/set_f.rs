//! Set F: Quantum Realm (shots 39, 40, 41, 42, 45, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56)
use crate::antman::*;
use crate::engine::*;
use crate::m::*;
use crate::shots::Ctx;
use std::f32::consts::TAU;

const GROUND: u8 = 1;
const SPIRE: u8 = 2;
const CORAL: u8 = 3;
const PEBBLE: u8 = 4;
const REG_SILVER: u8 = 5;
const REG_DARK: u8 = 6;
const SHARD: u8 = 7;
const EMPTY_VIAL: u8 = 8;

const CRATER_C: V = v(0., 0., -46.);
const CRATER_R: f32 = 7.0;
const VAULT_Y: f32 = 60.0;

#[derive(Clone, Copy)]
struct Spire {
    base: V,
    mid: V,
    tip: V,
    rb: f32,
    rm: f32,
    rt: f32,
    bc: V,
    br: f32,
}

#[derive(Clone, Copy)]
struct CoralIsland {
    c: V,
    rx: f32,
    ry: f32,
    rz: f32,
    br: f32,
    branches: [(V, V, f32, f32); 4],
}

#[derive(Clone, Copy)]
struct Pebble {
    p: V,
    r: f32,
}

#[derive(Clone, Copy)]
struct PalmProp {
    centre: V,
    vials: [(V, V); 4],
    shards: [(V, V); 8],
    ring_n: V,
}

struct Set {
    shot: i32,
    u: f32,
    t: f32,
    ft: f32,
    man: Option<Man>,
    palm_glove: Option<Group>,
    palm: Option<PalmProp>,
    spires: Vec<Spire>,
    corals: Vec<CoralIsland>,
    pebbles: Vec<Pebble>,
    peb_lo: V,
    peb_hi: V,
    vault_closed: f32,
    vault_dim: bool,
    vault_impact: f32,
    sheet_y: f32,
    sheet_on: f32,
    col_h: f32,
    col_on: f32,
    seam_open: f32,
    seam_bright: f32,
    crater_blue: f32,
    dark_mode: bool,
    cam: V,
}

/// Closest distance between the ray and a line through a with unit direction l, and ray distance.
#[inline(always)]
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

#[inline(always)]
fn tri_wave(x: f32) -> f32 {
    (2. * (x - x.floor()) - 1.).abs() * 2. - 1.
}

/// 2D hexagonal grid distance to cell border and integer cell coordinates.
fn hex_cell(px: f32, pz: f32, scale: f32) -> (f32, i32, i32) {
    let x = px / scale;
    let z = pz / scale;
    let s3 = 1.7320508f32;
    let row = (z / (s3 * 0.5)).round();
    let col = (x - if (row as i32) & 1 != 0 { 0.5 } else { 0.0 }).round();

    let mut best_d = 1e9f32;
    let mut best_i = 0i32;
    let mut best_j = 0i32;
    let mut second_d = 1e9f32;

    let ir = row as i32;
    let ic = col as i32;
    for dr in -1..=1 {
        let rr = ir + dr;
        let off = if rr & 1 != 0 { 0.5 } else { 0.0 };
        let cz = rr as f32 * s3 * 0.5;
        for dc in -1..=1 {
            let cc = ic + dc;
            let cx = cc as f32 + off;
            let dx = x - cx;
            let dz = z - cz;
            let dist = (dx * dx + dz * dz).sqrt();
            if dist < best_d {
                second_d = best_d;
                best_d = dist;
                best_i = cc;
                best_j = rr;
            } else if dist < second_d {
                second_d = dist;
            }
        }
    }
    ((second_d - best_d) * scale, best_i, best_j)
}

/// Distance to two winding frozen rivers on the ground (returns distance, normalized u along river).
fn river_dist(x: f32, z: f32) -> (f32, f32) {
    // River 1: winds down the left side
    let c1 = -5.8 + 2.8 * (z * 0.085 + 0.5).sin() + 1.1 * (z * 0.21 - 1.2).sin();
    let w1 = 1.15 + 0.35 * (z * 0.14).sin();
    let d1 = (x - c1).abs() - w1;
    // River 2: winds down the right side
    let c2 = 6.2 + 3.1 * (z * 0.072 - 0.8).sin() + 1.2 * (z * 0.18 + 0.4).sin();
    let w2 = 1.05 + 0.30 * (z * 0.11 + 2.0).sin();
    let d2 = (x - c2).abs() - w2;
    if d1 < d2 {
        (d1, (x - c1) / w1)
    } else {
        (d2, (x - c2) / w2)
    }
}

/// Large cracked rock vein mask (0..1) on ground.
fn rock_crack(x: f32, z: f32) -> f32 {
    let wx = x + 0.9 * (z * 0.42).sin() + 0.35 * (x * 0.77 + z * 0.51).sin();
    let wz = z + 0.85 * (x * 0.38).cos() + 0.35 * (z * 0.71 - x * 0.44).sin();
    let gx = (wx * 0.24 - (wx * 0.24).round()).abs();
    let gz = (wz * 0.24 - (wz * 0.24).round()).abs();
    let c = gx.min(gz);
    ss(0.022, 0.002, c)
}

/// Ground height function (NO fbm here; fast analytic math only).
#[inline(always)]
fn ground_h(x: f32, z: f32) -> f32 {
    let r = (x * x + z * z).sqrt();
    let flat = ss(4.8, 7.6, r);
    let mut h = 0.5 * (x * 0.21 + 0.6).sin() * (z * 0.17).sin() * flat;

    // Crater at (0, 0, -46), radius 7, raised rim 1.6 m
    let dx = x - CRATER_C.0;
    let dz = z - CRATER_C.2;
    let cr = (dx * dx + dz * dz).sqrt();
    if cr < 16.0 {
        let rim = (-((cr - CRATER_R) / 2.2).powi(2)).exp() * 1.6;
        let bowl = -1.65 * ss(CRATER_R * 0.95, 2.2, cr);
        h += rim + bowl;
    }
    h
}

fn build_spires() -> Vec<Spire> {
    let mut out = Vec::with_capacity(14);
    for i in 0..14 {
        let a = hash(i, 3, 17) * TAU;
        let dist = 14.0 + hash(i, 7, 29) * 36.0;
        let x = a.cos() * dist;
        let z = a.sin() * dist;
        // Keep spires clear of camera behind-origin and crater interior
        let dc = ((x - CRATER_C.0).powi(2) + (z - CRATER_C.2).powi(2)).sqrt();
        let (x, z) = if dc < 11.5 { (x + 12.0, z) } else { (x, z) };
        let x = if z < 0.0 && x.abs() < 6.0 {
            if x < 0.0 { -8.0 } else { 8.0 }
        } else {
            x
        };
        let h = 3.0 + hash(i, 11, 41) * 11.0;
        let rb = 0.65 + hash(i, 13, 53) * 1.45;
        let rm = rb * 0.55;
        let rt = 0.08 + hash(i, 19, 61) * 0.16;
        let bend_a = hash(i, 23, 71) * TAU;
        let bend_m = (0.4 + hash(i, 29, 83) * 1.4) * (h / 10.0);
        let gy = ground_h(x, z) - 0.3;
        let base = v(x, gy, z);
        let mid = v(
            x + bend_a.cos() * bend_m * 0.45,
            gy + h * 0.52,
            z + bend_a.sin() * bend_m * 0.45,
        );
        let tip = v(
            x + bend_a.cos() * bend_m,
            gy + h,
            z + bend_a.sin() * bend_m,
        );
        let bc = (base + tip) * 0.5;
        let br = (tip - base).len() * 0.5 + rb + 0.6;
        out.push(Spire {
            base,
            mid,
            tip,
            rb,
            rm,
            rt,
            bc,
            br,
        });
    }
    out
}

fn build_corals(ft: f32) -> Vec<CoralIsland> {
    let mut out = Vec::with_capacity(9);
    for i in 0..9 {
        let a = if i < 3 {
            // Ensure several islands sit prominently in the -z view for wide shot 40
            -std::f32::consts::FRAC_PI_2 + (i as f32 - 1.0) * 0.55 + (hash(i, 31, 5) - 0.5) * 0.2
        } else {
            hash(i, 31, 97) * TAU
        };
        let dist = 12.0 + hash(i, 37, 101) * 33.0;
        let base_y = 6.0 + hash(i, 41, 107) * 14.0;
        let bob = (ft * (0.28 + hash(i, 43, 109) * 0.22) + hash(i, 47, 113) * TAU).sin() * 0.45;
        let c = v(a.cos() * dist, base_y + bob, a.sin() * dist);
        let s = 0.8 + hash(i, 53, 127) * 1.4;
        let rx = 2.0 * s;
        let ry = 0.85 * s;
        let rz = 1.6 * s;
        let mut branches = [(v(0., 0., 0.), v(0., 0., 0.), 0.1, 0.05); 4];
        for b in 0..4 {
            let ba = hash(i * 7 + b as i32, 59, 131) * TAU;
            let br0 = v(ba.cos() * rx * 0.45, ry * 0.25, ba.sin() * rz * 0.45);
            let blen = (1.3 + hash(i * 7 + b as i32, 61, 137) * 1.8) * s;
            let tilt = 0.45 + hash(i * 7 + b as i32, 67, 139) * 0.45;
            let tip = br0 + v(ba.cos() * tilt * blen, blen, ba.sin() * tilt * blen);
            branches[b] = (br0, tip, 0.22 * s, 0.055 * s);
        }
        let br = rx.max(rz) + 2.8 * s;
        out.push(CoralIsland {
            c,
            rx,
            ry,
            rz,
            br,
            branches,
        });
    }
    out
}

fn build_pebbles(ft: f32) -> (Vec<Pebble>, V, V) {
    let mut out = Vec::with_capacity(40);
    let mut lo = v(1e9, 1e9, 1e9);
    let mut hi = v(-1e9, -1e9, -1e9);
    for i in 0..40 {
        let px = (hash(i, 1, 7) - 0.5) * 0.72;
        let pz = 0.18 + hash(i, 2, 13) * 0.62;
        let r = 0.005 + hash(i, 3, 19) * 0.015; // 1-4 cm diameter -> 0.5-2 cm radius
        let mut y = ground_h(px, pz) + r * 0.85;

        // Shot 46: hop from film time 81.9, higher and higher, all hang in the air from 82.6
        if ft > 81.9 {
            let phase_off = hash(i, 4, 23) * 0.22;
            let dt = (ft - (81.9 + phase_off * 0.6)).max(0.0);
            if ft < 82.6 {
                let ramp = ss(0.0, 0.65, dt);
                let hop_freq = 6.5 + hash(i, 5, 29) * 5.0;
                let hop = (dt * hop_freq * TAU * 0.5).sin().abs();
                let amp = (0.018 + hash(i, 6, 31) * 0.045) * (0.25 + 1.8 * ramp);
                y += hop * amp;
            } else {
                // Smoothly lock into hanging air height at 82.6
                let target_h = 0.055 + hash(i, 8, 37) * 0.20;
                let hang_k = ss(82.42, 82.62, ft);
                let drift = ((ft - 82.6) * (0.7 + hash(i, 9, 41) * 0.8) + i as f32).sin() * 0.008;
                y += mix(0.04, target_h + drift, hang_k);
            }
        }

        let p = v(px, y, pz);
        lo = v(lo.0.min(p.0 - r), lo.1.min(p.1 - r), lo.2.min(p.2 - r));
        hi = v(hi.0.max(p.0 + r), hi.1.max(p.1 + r), hi.2.max(p.2 + r));
        out.push(Pebble { p, r });
    }
    (out, lo - v(0.03, 0.03, 0.03), hi + v(0.03, 0.03, 0.03))
}

fn vault_progress(ft: f32) -> f32 {
    if ft < 71.0 {
        0.08
    } else if ft < 72.9 {
        // Three pushes at 71.3, 71.85, 72.4
        let p1 = eout(71.05, 71.35, ft) * 0.34;
        let p2 = eout(71.60, 71.88, ft) * 0.32;
        let p3 = eout(72.12, 72.40, ft) * 0.26;
        (0.08 + p1 + p2 + p3).min(1.0)
    } else {
        1.0
    }
}

fn make_damaged_man(pose: &Pose) -> Man {
    let mut m = Man::new(pose);
    m.crack = 1.0;
    m.scorch = 0.7;
    m.broken = true;
    m.vials = 0;
    m.lens = 0.8;
    m
}

/// Slide pose for shot 39: side-on to +x travel, left leg forward (+x), right hand on ground behind (-x).
fn slide_pose(x: f32, settle: f32) -> Pose {
    let f = v(0., 0., 1.); // chest faces camera (+z), so +x is his LEFT
    let up = v(0., 1., 0.);
    let side = f.cross(up).norm(); // (-1, 0, 0) = his right
    let dip = settle * 0.045;
    let pelvis = v(x, 0.23 - dip, 0.0);
    let chest = v(x - 0.14, 0.51 - dip * 0.8, 0.05);
    let head = v(x - 0.155, 0.78 - dip * 0.8, 0.09);
    let hf = v(0.55, 0.10, 0.83).norm();
    let hu = v(0.08, 0.99, -0.05).norm();

    let hands = [
        // Right hand touching ground behind (-x)
        Hand {
            pos: v(x - 0.40, 0.042, 0.06),
            f: v(-0.85, -0.15, 0.50).norm(),
            n: v(0.10, -0.98, 0.12).norm(),
            curl: [0.08, 0.12, 0.14, 0.16, 0.20],
            spread: 0.08,
            thumb: 0.18,
        },
        // Left arm back/up for balance
        Hand {
            pos: v(x - 0.23, 0.72 - dip, -0.23),
            f: v(-0.78, 0.28, -0.56).norm(),
            n: v(-0.20, -0.94, 0.24).norm(),
            curl: [0.25, 0.35, 0.42, 0.48, 0.52],
            spread: 0.05,
            thumb: 0.3,
        },
    ];
    let epole = [v(-0.4, 0.6, -0.7).norm(), v(-0.6, 0.3, -0.7).norm()];
    let feet = [
        // Right leg tucked deeply beneath him
        v(x + 0.02, 0.085, -0.18),
        // Left leg stretched forward along +x
        v(x + 0.78, 0.095, 0.12),
    ];
    let kpole = [v(0.55, 0.65, 0.52).norm(), v(0.25, 0.75, 0.60).norm()];
    let footf = [v(0.85, 0., 0.52).norm(), v(0.92, 0., 0.38).norm()];

    Pose {
        pelvis,
        chest,
        head,
        hf,
        hu,
        side,
        hands,
        epole,
        feet,
        kpole,
        footf,
    }
}

/// Kneeling -> standing interpolation for shot 44.
fn kneel_to_stand(k: f32) -> Pose {
    let f = v(0.0, 0.0, 1.0);
    let up = v(0.0, 1.0, 0.0);
    let side = f.cross(up).norm(); // (-1, 0, 0) = his right
    let st = stand(v(0.0, 0.0, 0.0), f);

    // Lower torso ease keeps shoulder within 0.55 m of planted hand1 during ss(0.15, 0.55, k) lift
    let tk = ss(0.10, 1.0, k);
    let lift = ss(0.15, 0.55, k);

    let kn_pelvis = v(0.0, 0.28, -0.05);
    let kn_chest = v(0.0, 0.52, 0.18);
    let kn_head = v(0.0, 0.77, 0.28);

    let pelvis = mixv(kn_pelvis, st.pelvis, tk);
    let chest = mixv(kn_chest, st.chest, tk);
    let head = mixv(kn_head, st.head, tk);
    let hf = mixv(v(0.05, -0.22, 0.97).norm(), v(0.08, 0.12, 0.99).norm(), tk).norm();

    // Raise end wrist targets slightly so shoulder-to-wrist stays <= 0.55 m at k = 1.0
    let end_h0 = st.hands[0].pos + v(0.0, 0.055, 0.0);
    let end_h1 = st.hands[1].pos + v(0.0, 0.055, 0.0);

    let hands = [
        Hand {
            pos: mixv(v(-0.22, 0.34, 0.34), end_h0, tk),
            f: mixv(v(0.0, -0.5, 0.86).norm(), st.hands[0].f, tk).norm(),
            n: mixv(v(0.0, -0.95, 0.3).norm(), st.hands[0].n, tk).norm(),
            curl: st.hands[0].curl,
            spread: 0.05,
            thumb: 0.35,
        },
        Hand {
            pos: mixv(v(0.24, 0.06, 0.18), end_h1, lift),
            f: mixv(v(0.1, -0.2, 0.97).norm(), st.hands[1].f, lift).norm(),
            n: mixv(v(0.0, -0.98, 0.15).norm(), st.hands[1].n, lift).norm(),
            curl: st.hands[1].curl,
            spread: 0.05,
            thumb: 0.35,
        },
    ];
    let feet = [
        mixv(v(-0.14, 0.085, 0.28), st.feet[0], tk),
        mixv(v(0.12, 0.085, -0.12), st.feet[1], tk),
    ];
    let kpole = [
        mixv(v(-0.1, 0.3, 0.95).norm(), st.kpole[0], tk).norm(),
        mixv(v(0.4, 0.0, 1.0).norm(), st.kpole[1], tk).norm(),
    ];

    Pose {
        pelvis,
        chest,
        head,
        hf,
        hu: up,
        side,
        hands,
        epole: st.epole,
        feet,
        kpole,
        footf: st.footf,
    }
}

/// Build open left palm glove and resting broken regulator + 4 empty clear vials at (0.1, 1.12, 0.36).
fn build_palm(u_palm: f32) -> (Group, PalmProp) {
    let centre = v(0.1, 1.12, 0.36);
    let h = Hand {
        pos: centre + v(0.0, -0.024, -0.042),
        f: v(0.0, 0.02, 1.0).norm(),
        n: v(0.0, 1.0, 0.0),
        curl: [0.10, 0.12, 0.14, 0.16, 0.20],
        spread: 0.048,
        thumb: 0.24,
    };
    let g = Group::new(glove(&h, false), 0.007);

    // Light taps mapped across u_palm -> each vial rocks briefly
    let tap_u = [0.18f32, 0.31, 0.43, 0.55];
    let base_offsets = [
        v(-0.022, 0.009, -0.018),
        v(-0.019, 0.009, 0.000),
        v(-0.023, 0.009, 0.018),
        v(-0.017, 0.009, 0.036),
    ];
    let mut vials = [(v(0., 0., 0.), v(0., 0., 0.)); 4];
    for i in 0..4 {
        let dt = (u_palm - tap_u[i]) * 2.4;
        let rock = if dt > 0.0 && dt < 0.28 {
            (-dt * 12.0).exp() * (dt * 42.0).sin() * 0.0038
        } else {
            0.0
        };
        let a = centre + base_offsets[i] + v(0., rock.abs() * 0.5, rock);
        let b = a + v(0.030, rock * 0.35, 0.0);
        vials[i] = (a, b);
    }

    let mut shards = [(v(0., 0., 0.), v(0., 0., 0.)); 8];
    for i in 0..8 {
        let ang = i as f32 * (TAU / 8.0) + 0.3;
        let r0 = 0.040 + hash(i, 3, 5) * 0.008;
        let a = centre + v(ang.cos() * r0, 0.010, ang.sin() * r0 + 0.010);
        let len = 0.010 + hash(i, 7, 11) * 0.009;
        let b = a + v((ang + 0.4).cos() * len, 0.003 + hash(i, 9, 13) * 0.003, (ang + 0.4).sin() * len);
        shards[i as usize] = (a, b);
    }

    (
        g,
        PalmProp {
            centre: centre + v(0.0, 0.004, 0.010),
            vials,
            shards,
            ring_n: v(0., 1., 0.),
        },
    )
}

impl Set {
    fn map_palm(&self, p: V) -> (f32, u8) {
        let Some(pp) = &self.palm else { return (1e9, REG_SILVER); };
        let bd = (p - pp.centre).len() - 0.14;
        if bd > 0.08 {
            return (bd, REG_SILVER);
        }
        let mut best = (1e9f32, REG_SILVER);
        let q = p - pp.centre;
        // Broken silver regulator ring (missing a ~55 deg wedge)
        let r_ring = (q.0 * q.0 + q.2 * q.2).sqrt() - 0.047;
        let ring = (r_ring * r_ring + q.1 * q.1).sqrt() - 0.0075;
        let ang = q.2.atan2(q.0);
        let gap = 0.9 - (ang - 0.6).abs();
        let broken_ring = smax(ring, -gap * 0.02, 0.002);
        if broken_ring < best.0 {
            best = (broken_ring, REG_SILVER);
        }
        // Dark recessed backing rim
        let back = cyl(q + v(0., 0.004, 0.), 0.042, 0.0025);
        if back < best.0 {
            best = (back, REG_DARK);
        }
        // Four empty clear vials
        for &(a, b) in &pp.vials {
            let ax = (b - a).norm();
            let len = (b - a).len();
            let tt = (p - a).dot(ax);
            let rr = (p - a - ax * tt).len();
            let tube = smax(rr - 0.0056, (tt - len * 0.5).abs() - len * 0.5, 0.0012);
            let e = (tt - len * 0.5).abs() - len * 0.5;
            let cap_d = smax(rr - 0.0074, (e + 0.0022).abs() - 0.0028, 0.001);
            let (vd, vm) = if cap_d < tube {
                (cap_d, REG_SILVER)
            } else {
                (tube, EMPTY_VIAL)
            };
            if vd < best.0 {
                best = (vd, vm);
            }
        }
        // Glass shards
        for &(a, b) in &pp.shards {
            let sd = cap(p, a, b, 0.0038, 0.0007);
            if sd < best.0 {
                best = (sd, SHARD);
            }
        }
        let _ = pp.ring_n;
        best
    }

    fn vault_col(&self, o: V, d: V) -> V {
        if d.1 <= 0.002 {
            return v(0., 0., 0.);
        }
        let tv = (VAULT_Y - o.1) / d.1;
        if tv <= 0.0 || tv > 260.0 {
            return v(0., 0., 0.);
        }
        let mut vp = o + d * tv;
        let dist_origin = (vp.0 * vp.0 + vp.2 * vp.2).sqrt();

        // Plates tremble after impact at 86.9
        if self.vault_impact > 0.0 {
            let decay = (-self.vault_impact * 1.4).exp();
            vp.0 += (noise(v(self.ft * 14.0, 1.3, 2.7)) - 0.5) * 0.35 * decay;
            vp.2 += (noise(v(self.ft * 14.0, 5.1, 8.9)) - 0.5) * 0.35 * decay;
        }

        // Open hole radius over origin shrinks to 0 at closed == 1.0
        let hole_r = (1.0 - self.vault_closed) * 44.0;
        if dist_origin < hole_r {
            return v(0., 0., 0.);
        }

        // Plates slide inward from edges as vault closes
        let slide_in = (1.0 - self.vault_closed) * 18.0;
        let dir_xz = if dist_origin > 0.01 {
            v(vp.0 / dist_origin, 0., vp.2 / dist_origin)
        } else {
            v(0., 0., 0.)
        };
        let sx = vp.0 - dir_xz.0 * slide_in;
        let sz = vp.2 - dir_xz.2 * slide_in;

        let (ed, ci, cj) = hex_cell(sx, sz, 9.0);
        let seam = ss(0.32, 0.06, ed);
        let plate_v = 0.78 + 0.34 * hash(ci, cj, 73);

        let (gold, seam_col) = if self.vault_dim {
            (v(0.10, 0.075, 0.020) * plate_v, v(0.02, 0.35, 0.12))
        } else {
            // Closing in shot 41: brighter emerald-gold so it lights up the rock
            (v(0.28, 0.21, 0.055) * plate_v, v(0.08, 1.15, 0.42))
        };

        let mut col = mixv(gold, seam_col, seam);

        // Edge highlight around the closing gap
        if hole_r > 0.1 {
            let rim = ss(3.5, 0.0, dist_origin - hole_r);
            col += v(0.15, 1.4, 0.55) * rim;
        }

        // Shot 49: impact at film time 86.9 -> blue ring wave over plates + spreading cracks
        if self.vault_impact > 0.0 {
            let dc = ((vp.0 - CRATER_C.0).powi(2) + (vp.2 - CRATER_C.2).powi(2)).sqrt();
            let wave_r = self.vault_impact * 28.0;
            let wave = ss(4.2, 0.0, (dc - wave_r).abs()) * (-self.vault_impact * 0.55).exp();
            col += v(0.25, 0.95, 2.8) * (wave * 1.8);

            // Spreading cracks from impact point
            let crack_reach = self.vault_impact * 22.0;
            if dc < crack_reach {
                let c_mask = rock_crack(vp.0 * 0.7, vp.2 * 0.7) * ss(crack_reach, crack_reach * 0.45, dc);
                col += v(0.35, 1.1, 3.2) * (c_mask * 1.6);
            }
        }

        // Distance fade near horizon
        let fade = ss(0.03, 0.24, d.1);
        col * fade
    }

    fn lightning_col(&self, d: V) -> V {
        // 1 bolt per 1.3 s, 4 frames each; always violet, never blue
        let period = 1.3f32;
        let cyc = (self.ft / period).floor() as i32;
        let phase = self.ft - cyc as f32 * period;
        let active_dur = 4.0 / 24.0;

        // In shot 41 (73.3..78.7 s), ensure a bolt appears clearly in view around 74.5..74.85 s
        let (is_on, p_norm, az) = if self.shot == 41 && self.ft >= 74.5 && self.ft <= 74.85 {
            let pn = (self.ft - 74.5) / active_dur;
            (pn >= 0.0 && pn <= 1.0, pn, -std::f32::consts::FRAC_PI_2 - 0.18)
        } else {
            let pn = phase / active_dur;
            let a = -std::f32::consts::FRAC_PI_2 + (hash(cyc, 13, 29) - 0.5) * 1.8;
            (pn >= 0.0 && pn <= 1.0, pn, a)
        };

        if !is_on || d.1 < -0.01 || d.1 > 0.42 {
            return v(0., 0., 0.);
        }

        // Upward growth from ground at horizon
        let top = 0.08 + 0.28 * ss(0.0, 0.65, p_norm);
        if d.1 > top + 0.04 {
            return v(0., 0., 0.);
        }
        let fade = ss(1.0, 0.15, p_norm) * ss(top + 0.02, top - 0.03, d.1);
        let d_az = d.2.atan2(d.0);
        let jag = 0.022 * tri_wave(d.1 * 19.0 + cyc as f32 * 0.37)
            + 0.010 * tri_wave(d.1 * 47.0 + cyc as f32 * 0.71);
        let mut da = (d_az - (az + jag)).abs();
        if da > std::f32::consts::PI {
            da = TAU - da;
        }
        let core = ss(0.0085, 0.0, da);
        let halo = (-da * 26.0).exp() * 0.22;
        v(1.6, 0.45, 2.8) * ((core * 2.2 + halo) * fade)
    }

    /// Analytic crater smoke (thin dark volume, max 12 samples).
    fn crater_smoke(&self, o: V, d: V, tmax: f32) -> V {
        let mut sum = 0.0f32;
        let (a, b, j, tint) = if self.shot == 51 {
            let tc = (CRATER_C - o).dot(d);
            let a = (tc - 12.0).max(0.0);
            let b = (tc + 12.0).min(tmax);
            if b <= a {
                return v(0., 0., 0.);
            }
            (a, b, 0.5, v(0.12, 0.06, 0.19))
        } else {
            let a = 12.0f32.max(0.5);
            let b = (tmax.min(82.0)).max(a);
            let j = hash((d.0 * 9e4) as i32, (d.1 * 9e4) as i32, (d.2 * 9e4) as i32);
            (a, b, j, v(0.018, 0.010, 0.028))
        };
        let n = 12;
        let st = (b - a) / n as f32;
        for i in 0..n {
            let p = o + d * (a + st * (i as f32 + j));
            let dx = p.0 - CRATER_C.0;
            let dz = p.2 - CRATER_C.2;
            let r = (dx * dx + dz * dz).sqrt();
            if p.1 < 0.2 || p.1 > 16.0 || r > 8.5 {
                continue;
            }
            let radial = ss(8.5, 2.2, r);
            let vert = ss(0.2, 2.2, p.1) * ss(16.0, 4.5, p.1);
            let nval = noise(v(p.0 * 0.28, p.1 * 0.22 - self.ft * 0.35, p.2 * 0.28));
            sum += radial * vert * ss(0.32, 0.85, nval) * st * 0.09;
        }
        // Subtle bruised violet-charcoal smoke tint (never grey fog)
        tint * sum.min(0.65)
    }

    /// Sapphire eye seam opening in the crater (shots 51 & 52).
    fn seam_glow(&self, o: V, d: V) -> V {
        if self.seam_open <= 0.001 && self.seam_bright <= 0.001 {
            return v(0., 0., 0.);
        }
        // Plane at z = -46
        if d.2.abs() < 1e-5 {
            return v(0., 0., 0.);
        }
        let tz = (CRATER_C.2 - o.2) / d.2;
        if tz <= 0.0 {
            return v(0., 0., 0.);
        }
        let hp = o + d * tz;
        let dx = hp.0 - CRATER_C.0;
        let dy = hp.1 - 1.15;
        let half_w = 1.65;
        let half_h = (self.seam_open * 0.9).max(0.015);
        // Almond shape: height tapers smoothly to 0 at |dx| = half_w
        let nx = dx / half_w;
        if nx.abs() > 1.35 || dy.abs() > half_h * 2.2 {
            return v(0., 0., 0.);
        }
        let almond = (1.0 - nx * nx).max(0.0);
        let lim = half_h * almond.powf(0.85);
        let ed = (dy.abs() - lim).max(0.0);
        let inside = if dy.abs() < lim && nx.abs() < 1.0 { 1.0 } else { 0.0 };
        let core = inside * ss(0.0, 0.25, almond) * (0.75 + 0.25 * (1.0 - dy.abs() / lim.max(0.01)));
        let halo = (-ed * 2.8).exp() * (-nx * nx * 1.1).exp() * ss(0.0, 0.15, self.seam_open + 0.12);
        let white_blue = v(3.2, 5.4, 9.5);
        let sapphire = v(0.10, 0.42, 1.9);
        (white_blue * core + sapphire * (halo * 0.95)) * self.seam_bright
    }
}

impl World for Set {
    fn map(&self, p: V) -> (f32, u8) {
        let mut best = (p.1 - ground_h(p.0, p.2), GROUND);

        if let Some(m) = &self.man {
            let d = m.map(p);
            if d.0 < best.0 {
                best = d;
            }
        }

        if let Some(g) = &self.palm_glove {
            if let Some(d) = g.map(p, best.0) {
                if d.0 < best.0 {
                    best = d;
                }
            }
        }

        if self.palm.is_some() {
            let d = self.map_palm(p);
            if d.0 < best.0 {
                best = d;
            }
        }

        if !self.dark_mode {
            for sp in &self.spires {
                let bd = (p - sp.bc).len() - sp.br;
                if bd < best.0 {
                    let d1 = cap(p, sp.base, sp.mid, sp.rb, sp.rm);
                    let d2 = cap(p, sp.mid, sp.tip, sp.rm, sp.rt);
                    let d = smin(d1, d2, 0.25);
                    if d < best.0 {
                        best = (d, SPIRE);
                    }
                }
            }

            for co in &self.corals {
                let bd = (p - co.c).len() - co.br;
                if bd < best.0 {
                    let q = p - co.c;
                    let mut d = ell(q, v(co.rx, co.ry, co.rz));
                    for &(a, b, ra, rb) in &co.branches {
                        d = smin(d, cap(q, a, b, ra, rb), 0.14);
                    }
                    if d < best.0 {
                        best = (d, CORAL);
                    }
                }
            }
        }

        if !self.pebbles.is_empty() {
            let q = p - (self.peb_lo + self.peb_hi) * 0.5;
            let b_half = (self.peb_hi - self.peb_lo) * 0.5;
            if bx(q, b_half) < best.0 {
                for peb in &self.pebbles {
                    let d = (p - peb.p).len() - peb.r;
                    if d < best.0 {
                        best = (d, PEBBLE);
                    }
                }
            }
        }

        best
    }

    fn mat(&self, p: V, n: V, m: u8) -> Mat {
        match m {
            GROUND => {
                if self.dark_mode {
                    return Mat {
                        a: v(0.015, 0.006, 0.016),
                        ro: 0.85,
                        sp: 0.02,
                        e: v(0., 0., 0.),
                        refl: 0.,
                    };
                }
                let f = fbm(p * 0.42, 3);
                let mut a = mixv(v(0.06, 0.025, 0.075), v(0.17, 0.045, 0.11), f);
                let mut e = v(0., 0., 0.);
                let mut ro = 0.80;

                // Large rock cracks with faint violet light (never blue)
                let ck = rock_crack(p.0, p.2);
                e += v(0.28, 0.08, 0.52) * (ck * 0.45);

                // Two frozen rivers of light (static ripples, violet not blue)
                let (rd, ru) = river_dist(p.0, p.2);
                if rd < 0.8 {
                    let r_mask = ss(0.45, -0.15, rd);
                    let ripple = 0.5 + 0.5 * (p.2 * 3.1 + p.0 * 1.4 + ru * 7.5).sin();
                    let band = ss(1.0, 0.15, ru.abs());
                    let emit = (0.35 + 0.45 * ripple) * r_mask * band * 0.5;
                    e += v(0.42, 0.18, 0.62) * emit;
                    a = mixv(a, v(0.09, 0.04, 0.14), r_mask * 0.6);
                    ro = mix(ro, 0.22, r_mask);
                }

                // Faint blue glow inside the crater from shot 47 on
                if self.crater_blue > 0.0 {
                    let dc = ((p.0 - CRATER_C.0).powi(2) + (p.2 - CRATER_C.2).powi(2)).sqrt();
                    let inside = ss(CRATER_R * 0.95, 1.5, dc);
                    e += v(0.06, 0.24, 0.85) * (inside * self.crater_blue);
                }

                Mat {
                    a,
                    ro,
                    sp: 0.04,
                    e,
                    refl: 0.,
                }
            }
            SPIRE => {
                let f = fbm(p * 0.8, 2);
                Mat {
                    a: mixv(v(0.05, 0.022, 0.065), v(0.14, 0.04, 0.095), f),
                    ro: 0.84,
                    sp: 0.03,
                    e: v(0., 0., 0.),
                    refl: 0.,
                }
            }
            CORAL => {
                let f = fbm(p * 0.9, 2);
                Mat {
                    a: mixv(v(0.08, 0.045, 0.085), v(0.16, 0.085, 0.13), f),
                    ro: 0.86,
                    sp: 0.03,
                    e: v(0., 0., 0.),
                    refl: 0.,
                }
            }
            PEBBLE => {
                let f = noise(p * 55.0);
                Mat {
                    a: mixv(v(0.07, 0.03, 0.08), v(0.18, 0.055, 0.12), f),
                    ro: 0.78,
                    sp: 0.04,
                    e: v(0., 0., 0.),
                    refl: 0.,
                }
            }
            REG_SILVER => Mat {
                a: v(0.46, 0.47, 0.50),
                ro: 0.24,
                sp: 0.62,
                e: v(0., 0., 0.),
                refl: 0.12,
            },
            REG_DARK => Mat {
                a: v(0.04, 0.04, 0.048),
                ro: 0.42,
                sp: 0.25,
                e: v(0., 0., 0.),
                refl: 0.,
            },
            SHARD => Mat {
                a: v(0.16, 0.18, 0.22),
                ro: 0.05,
                sp: 0.45,
                e: v(0., 0., 0.),
                refl: 0.35,
            },
            EMPTY_VIAL => Mat {
                a: v(0.22, 0.23, 0.25),
                ro: 0.06,
                sp: 0.35,
                e: v(0., 0., 0.),
                refl: 0.30,
            },
            _ => {
                if let Some(man) = &self.man {
                    man.mat(p, n, m)
                } else {
                    suit_mat(p, m, 0.8, 0.0)
                }
            }
        }
    }

    fn bump(&self, p: V, m: u8) -> f32 {
        match m {
            GROUND => {
                fbm(p * 3.8, 2) * 0.035 + noise(p * 18.0) * 0.008
            }
            SPIRE | CORAL => fbm(p * 2.6, 2) * 0.04,
            PEBBLE => noise(p * 90.0) * 0.004,
            REG_SILVER | REG_DARK | SHARD | EMPTY_VIAL => 0.0,
            _ => {
                if let Some(man) = &self.man {
                    man.bump(p, m)
                } else {
                    suit_bump(p, m)
                }
            }
        }
    }

    fn sky(&self, d: V) -> V {
        if self.dark_mode {
            return v(0.002, 0.001, 0.006);
        }
        let h = sat(d.1 * 1.6);
        let mut col = mixv(v(0.020, 0.008, 0.040), v(0.004, 0.003, 0.014), h);
        // Slow nebula veins with fbm
        let n1 = fbm(d * 3.4 + v(self.ft * 0.008, 0.0, -self.ft * 0.006), 3);
        let vein = ss(0.42, 0.78, n1) * (1.0 - ss(0.75, 1.0, h));
        col += v(0.055, 0.014, 0.088) * (vein * 0.65);

        // Vault hexagonal plates at y = 60
        col += self.vault_col(self.cam, d);
        // Violet lightning growing upward from horizon
        col += self.lightning_col(d);
        col
    }

    fn glow(&self, o: V, d: V, t: f32) -> V {
        let mut out = v(0., 0., 0.);

        // Crater smoke volume (shots where crater is visible)
        if !self.dark_mode && matches!(self.shot, 41 | 51 | 52 | 53 | 55) {
            out += self.crater_smoke(o, d, t);
        }

        // Shot 43: thin horizontal rippled sheet of green light falling from y=14 to y=3.4
        if self.sheet_on > 0.001 && d.1.abs() > 1e-4 {
            let ts = (self.sheet_y - o.1) / d.1;
            if ts > 0.0 && ts < t + 1.0 {
                let hp = o + d * ts;
                let r = (hp.0 * hp.0 + (hp.2 + 1.5).powi(2)).sqrt();
                if r < 10.5 {
                    let ripple = 0.65 + 0.35 * (hp.0 * 1.9 + self.ft * 2.5).sin() * (hp.2 * 1.7 - self.ft * 1.9).cos();
                    let mask = ss(10.5, 2.5, r) * ripple;
                    out += v(0.18, 2.1, 0.65) * (mask * self.sheet_on * 0.9);
                }
            }
        }

        // Shots 48 & 49: sapphire column shooting up from crater (0,0,-46) to vault (0,60,-46)
        if self.col_on > 0.001 && self.col_h > 0.05 {
            let (dist, tr) = ray_line(o, d, CRATER_C, v(0., 1., 0.));
            if tr > 0.0 && tr < t + 2.0 {
                let hp = o + d * tr;
                if hp.1 >= -0.5 && hp.1 <= self.col_h {
                    let core = ss(1.6, 0.15, dist);
                    let halo = (-dist * 0.55).exp() * ss(self.col_h, self.col_h - 1.5, hp.1);
                    let pulse = 0.9 + 0.1 * (hp.1 * 0.8 - self.ft * 18.0).sin();
                    out += (v(3.0, 5.0, 9.0) * core + v(0.05, 0.30, 1.4) * (halo * 0.85))
                        * (self.col_on * pulse);
                }
            }
        }

        // Shots 51 & 52: sapphire eye seam in the crater
        out += self.seam_glow(o, d);

        out
    }
}

fn base_lights(man_pos: V, ft: f32) -> Vec<Light> {
    let key_p = man_pos + v(4., 6., 3.);
    let rim_p = man_pos + v(-3., 2.5, -4.);
    let flick = 1.0 + 0.04 * (noise(v(ft * 6.0, 2.1, 4.3)) - 0.5);
    vec![
        Light {
            p: key_p,
            c: v(0.75, 0.60, 1.0) * (32.0 * flick),
            dir: (man_pos - key_p).norm(),
            ci: -2.,
            co: -2.,
            soft: 12.,
            fog: 0.,
            skip: 0.05,
        },
        Light {
            p: rim_p,
            c: v(1.0, 0.25, 0.60) * 14.0,
            dir: (man_pos - rim_p).norm(),
            ci: -2.,
            co: -2.,
            soft: 10.,
            fog: 0.,
            skip: 0.05,
        },
    ]
}

fn steam_parts(origin: V, ft: f32, count: i32, burst: f32) -> Vec<Part> {
    let mut parts = Vec::with_capacity(count as usize);
    for i in 0..count {
        let side = if i & 1 == 0 { 0.20 } else { -0.20 };
        let life = ((ft * 0.85 + hash(i, 3, 19)) % 1.0).max(0.0);
        let spread = 0.08 + life * (0.28 + burst * 0.45);
        let px = origin.0 + side + (hash(i, 5, 23) - 0.5) * spread;
        let py = origin.1 + 1.38 + life * (0.45 + burst * 0.55);
        let pz = origin.2 - 0.08 + (hash(i, 7, 29) - 0.5) * spread;
        let alpha = (1.0 - life) * (0.045 + burst * 0.065);
        parts.push(Part {
            p: v(px, py, pz),
            r: 0.032 + life * 0.045,
            c: v(0.75, 0.68, 0.90) * alpha,
        });
    }
    parts
}

fn s47_cam(wt: f32) -> (V, V, f32) {
    let cam_s = ss(0.0, 1.0, wt);
    let cam = v(0.52 * cam_s, mix(1.6, 3.8, cam_s), 1.1);
    let dir_end = (v(0.0, 2.4, -46.0) - cam).norm();
    let fov = mix(40.0, 26.0, eout(0.0, 1.0, wt));
    (cam, dir_end, fov)
}

pub fn render(c: &Ctx) -> Vec<u8> {
    // Remap shots 50..56 back by -696 frames so old 46..52 (including Shot 50 bridge) match v1 identically.
    let ft = if c.shot >= 50 {
        (c.f - 696) as f32 / 24.0
    } else {
        c.f as f32 / 24.0
    };
    let spires = build_spires();
    let corals = build_corals(ft);
    let vault_closed = if c.shot <= 42 {
        0.08
    } else if c.shot == 45 {
        let p1 = eout(0.04, 0.28, c.u) * 0.34;
        let p2 = eout(0.32, 0.52, c.u) * 0.32;
        let p3 = eout(0.55, 0.76, c.u) * 0.26;
        (0.08 + p1 + p2 + p3).min(1.0)
    } else if c.shot >= 47 {
        1.0
    } else {
        vault_progress(ft)
    };

    let mut set = Set {
        shot: c.shot,
        u: c.u,
        t: c.t,
        ft,
        man: None,
        palm_glove: None,
        palm: None,
        spires,
        corals,
        pebbles: vec![],
        peb_lo: v(0., 0., 0.),
        peb_hi: v(0., 0., 0.),
        vault_closed,
        vault_dim: c.shot >= 47,
        vault_impact: 0.0,
        sheet_y: 14.0,
        sheet_on: 0.0,
        col_h: 0.0,
        col_on: 0.0,
        seam_open: 0.0,
        seam_bright: 0.0,
        crater_blue: if c.shot >= 51 { 0.42 } else { 0.0 },
        dark_mode: false,
        cam: v(0., 1.2, 3.0),
    };

    let mut view = View {
        cam: v(0., 1.2, 3.0),
        tgt: v(0., 1.0, 0.),
        fov: 40.,
        roll: 0.,
        focus: 3.0,
        dof: 0.,
        amb: v(0.016, 0.010, 0.026),
        exposure: 1.05,
        fade: 0.,
        tmax: 140.,
        frame: c.f,
        lights: base_lights(v(0., 0., 0.), ft),
        parts: vec![],
    };

    match c.shot {
        39 => {
            // Slides in from left (-3.2 -> 0), stops at t=0.5 (film 67.5), small settle at 68.4
            let k = eout(0.0, 0.5, c.t);
            let x = mix(-3.2, 0.0, k);
            let settle = (-(ft - 68.4).abs() * 14.0).exp() * ss(68.25, 68.4, ft);
            let pose = slide_pose(x, settle);
            set.man = Some(make_damaged_man(&pose));
            view.lights = base_lights(v(x, 0., 0.), ft);

            view.cam = v(1.2 + x * 0.5, 0.45, 4.2);
            view.tgt = v(x * 0.78, 0.7, 0.0);
            view.fov = 40.0;
            view.focus = (view.tgt - view.cam).len();

            // Rock dust & sparks from boots and hand + steam trail
            let skid = 1.0 - ss(0.45, 0.85, c.t);
            for i in 0..22 {
                let life = (c.t * 2.4 + hash(i, 1, 11)) % 1.0;
                let px = x - life * 0.85 + (hash(i, 2, 13) - 0.5) * 0.25;
                let py = 0.03 + life * (0.26 + hash(i, 3, 17) * 0.22);
                let pz = (hash(i, 4, 19) - 0.5) * 0.28;
                let is_spark = i % 3 == 0;
                let col = if is_spark {
                    v(1.6, 0.85, 0.35) * (skid * (1.0 - life))
                } else {
                    v(0.28, 0.14, 0.26) * ((1.0 - life) * (0.25 + 0.55 * skid))
                };
                view.parts.push(Part {
                    p: v(px, py, pz),
                    r: if is_spark { 0.014 } else { 0.045 },
                    c: col,
                });
            }
            view.parts.extend(steam_parts(v(x, -0.35, 0.0), ft, 10, skid * 0.4));
        }

        40 => {
            // NEW: Scott wakes up kneeling low on magenta rock, cracked visor, steam, violet lightning flicker
            let lift = ss(0.18, 0.92, c.u);
            let mut pose = kneel_to_stand(0.0);
            pose.pelvis = v(0.0, 0.24, -0.04);
            pose.chest = v(0.0, mix(0.46, 0.56, lift), mix(0.22, 0.14, lift));
            pose.head = v(0.0, mix(0.70, 0.82, lift), mix(0.32, 0.20, lift));
            pose.hf = mixv(v(0.04, -0.45, 0.89).norm(), v(0.06, 0.14, 0.99).norm(), lift).norm();
            pose.hands[0].pos = v(-0.22, 0.06, 0.36);
            pose.hands[1].pos = v(0.22, 0.06, 0.28);
            set.man = Some(make_damaged_man(&pose));

            let cm = ss(0.0, 1.0, c.u);
            view.cam = mixv(v(-0.26, 0.62, 1.18), v(-0.20, 0.72, 1.08), cm);
            view.tgt = pose.head + v(0.0, -0.03, 0.0);
            view.fov = 28.0; // tight ~50mm low-angle close-up
            view.focus = (view.tgt - view.cam).len();
            view.dof = 0.008;

            // Magenta/violet rim + subtle violet lightning flicker around u=0.35 and u=0.75
            let l1 = (-((c.u - 0.35) / 0.045).powi(2)).exp();
            let l2 = (-((c.u - 0.75) / 0.040).powi(2)).exp();
            let v_flash = (l1 + l2).min(1.0);
            let rp = pose.head + v(0.55, 0.28, -0.45);
            view.lights.push(Light {
                p: rp,
                c: v(0.85, 0.28, 1.45) * (2.6 + 5.5 * v_flash),
                dir: (pose.head - rp).norm(),
                ci: -2.,
                co: -2.,
                soft: 12.,
                fog: 0.,
                skip: 0.05,
            });
            let kp = pose.head + v(-0.35, 0.22, 0.75);
            view.lights.push(Light {
                p: kp,
                c: v(0.95, 0.40, 0.85) * (1.8 + 3.0 * v_flash),
                dir: (pose.head - kp).norm(),
                ci: -2.,
                co: -2.,
                soft: 12.,
                fog: 0.,
                skip: 0.05,
            });

            // Venting steam particles rising past helmet & shoulders
            for i in 0..16 {
                let side = if i & 1 == 0 { 0.17 } else { -0.17 };
                let life = ((ft * 0.9 + hash(i, 3, 19)) % 1.0).max(0.0);
                let spread = 0.04 + life * 0.16;
                let px = pose.chest.0 + side + (hash(i, 5, 23) - 0.5) * spread;
                let py = pose.chest.1 + 0.08 + life * 0.36;
                let pz = pose.chest.2 - 0.06 + (hash(i, 7, 29) - 0.5) * spread;
                let alpha = (1.0 - life) * 0.075;
                view.parts.push(Part {
                    p: v(px, py, pz),
                    r: 0.024 + life * 0.032,
                    c: v(0.82, 0.62, 0.95) * alpha,
                });
            }
        }

        41 => {
            // EXTENDED old shot 40: very wide crane up
            let pose = stand(v(0., 0., 0.), v(0., 0., -1.));
            set.man = Some(make_damaged_man(&pose));
            let s = ss(0.0, 1.0, c.u);
            view.cam = mixv(v(2.0, 1.6, 9.0), v(3.0, 7.5, 13.0), s);
            view.tgt = v(0.0, 3.0 + 2.0 * c.u, -14.0);
            view.fov = 62.0;
            view.focus = 18.0;
            view.tmax = 180.0;
            view.parts.extend(steam_parts(v(0., 0., 0.), ft, 6, 0.0));
        }

        42 => {
            // NEW: Side/3-quarter close-up on Scott's cracked helmet; gloved hand taps broken blue comm button
            let mut pose = stand(v(0.0, 0.0, 0.0), v(0.0, 0.0, 1.0));
            let droop = ss(0.70, 0.98, c.u);
            pose.hf = mixv(v(-0.18, 0.04, 0.98).norm(), v(-0.18, -0.22, 0.96).norm(), droop).norm();
            pose.head.1 -= droop * 0.015;
            // Temple comm button sits on his right side (-x) near the ear cup
            let comm_p = pose.head + v(-0.095, -0.008, 0.020);
            // Rhythmic tapping motion before comm dies at u=0.70
            let tap = if c.u < 0.68 {
                (c.u * 26.0).sin().max(0.0) * 0.022
            } else {
                0.0
            };
            let drop_h = ss(0.72, 1.0, c.u) * 0.06;
            pose.hands[0] = Hand {
                pos: comm_p + v(-0.038 - tap, -0.025 - drop_h, 0.028),
                f: v(0.68, 0.45, -0.58).norm(),
                n: v(0.50, -0.82, 0.28).norm(),
                curl: [0.05, 0.65, 0.72, 0.78, 0.80],
                spread: 0.03,
                thumb: 0.3,
            };
            set.man = Some(make_damaged_man(&pose));

            let cm = ss(0.0, 1.0, c.u);
            view.cam = mixv(v(-0.46, 1.62, 0.48), v(-0.42, 1.60, 0.44), cm);
            view.tgt = pose.head + v(-0.03, -0.01, 0.01);
            view.fov = 29.0;
            view.focus = (view.tgt - view.cam).len();
            view.dof = 0.007;

            // Blue comm LED flickers weakly for u < 0.65, sparks at 0.55..0.68, dead for u >= 0.70
            let flick = if c.u < 0.65 {
                let n = noise(v(c.t * 28.0, 3.1, 7.7));
                if n > 0.35 { 0.35 + 0.65 * n } else { 0.08 }
            } else if c.u < 0.70 {
                (1.0 - ss(0.65, 0.70, c.u)) * 0.3
            } else {
                0.0
            };
            if flick > 0.01 {
                view.parts.push(Part {
                    p: comm_p + v(-0.006, 0.0, 0.006),
                    r: 0.0075,
                    c: v(0.25, 0.85, 3.2) * flick,
                });
                view.lights.push(Light {
                    p: comm_p + v(-0.03, 0.0, 0.03),
                    c: v(0.18, 0.65, 1.9) * (0.28 * flick),
                    dir: (pose.head - comm_p).norm(),
                    ci: -2.,
                    co: -2.,
                    soft: 14.,
                    fog: 0.,
                    skip: 0.01,
                });
            }
            // Weak sparks bursting at u=0.55..0.68
            if c.u >= 0.55 && c.u <= 0.68 {
                let sp_k = ss(0.55, 0.58, c.u) * (1.0 - ss(0.64, 0.68, c.u));
                let dt = (c.u - 0.55) * 3.5;
                for i in 0..14 {
                    let a = hash(i, 3, 17) * TAU;
                    let b = (hash(i, 7, 29) - 0.3) * 1.4;
                    let spd = 0.05 + hash(i, 11, 41) * 0.12;
                    let px = comm_p.0 - 0.01 - spd * dt * (0.5 + a.cos().abs());
                    let py = comm_p.1 + b * spd * dt - 0.09 * dt * dt;
                    let pz = comm_p.2 + a.sin() * spd * dt;
                    let is_white = i % 3 == 0;
                    let col = if is_white {
                        v(2.6, 2.8, 3.4)
                    } else {
                        v(0.45, 1.4, 3.6)
                    };
                    view.parts.push(Part {
                        p: v(px, py, pz),
                        r: 0.0045,
                        c: col * sp_k,
                    });
                }
            }
            view.parts.extend(steam_parts(v(0., -0.04, 0.), ft, 6, 0.0));
        }

        45 => {
            // Vault plates closing (old shot 41); dust falls on pushes (u=0.25, 0.50, 0.74)
            let pose = stand(v(0., 0., 0.), v(0., 0., -1.));
            set.man = Some(make_damaged_man(&pose));
            view.cam = v(0.0, 1.2, 2.2);
            view.tgt = v(0.0, 30.0, -14.0);
            view.fov = 66.0;
            view.roll = mix(-2.0, 2.0, ss(0.0, 1.0, c.u));
            view.focus = 25.0;
            view.tmax = 180.0;

            // Green-gold light reflected on rock as vault closes
            let gp = v(0.0, 18.0, -6.0);
            view.lights.push(Light {
                p: gp,
                c: v(0.18, 0.95, 0.38) * (420.0 * ss(0.0, 0.8, vault_closed)),
                dir: v(0., -1., 0.),
                ci: -2.,
                co: -2.,
                soft: 8.,
                fog: 0.,
                skip: 0.2,
            });

            // Dust falls on every push (u=0.25, 0.50, 0.74)
            let mut push_amp = 0.15f32;
            for pu in [0.25f32, 0.50, 0.74] {
                let du = c.u - pu;
                if du >= 0.0 && du < 0.22 {
                    push_amp += (-du * 14.0).exp() * 0.85;
                }
            }
            for i in 0..32 {
                let px = (hash(i, 1, 41) - 0.5) * 4.5;
                let pz = -1.5 - hash(i, 2, 43) * 6.5;
                let py = 6.0 - ((ft * 1.4 + hash(i, 3, 47)) % 1.0) * 5.2;
                view.parts.push(Part {
                    p: v(px, py, pz),
                    r: 0.018,
                    c: v(0.45, 0.85, 0.38) * (0.28 * push_amp),
                });
            }
        }

        47 => {
            // Green sheet falls from y=14 to y=3.4 and breaks into sparks (old shot 43)
            let pose = stand(v(0., 0., 0.), v(0., 0., -1.));
            set.man = Some(make_damaged_man(&pose));
            view.cam = v(1.5, 0.9, 2.6);
            view.tgt = v(0.0, 2.3, -2.0);
            view.fov = 56.0;
            view.focus = 4.0;

            let fall = ss(0.0, 0.52, c.u);
            set.sheet_y = mix(14.0, 3.4, fall);
            set.sheet_on = ss(0.0, 0.07, c.u) * (1.0 - ss(0.62, 0.78, c.u));

            if set.sheet_on > 0.02 {
                let sp = v(0.0, set.sheet_y + 0.3, -1.5);
                view.lights.push(Light {
                    p: sp,
                    c: v(0.16, 1.0, 0.38) * (65.0 * set.sheet_on),
                    dir: v(0., -1., 0.),
                    ci: -2.,
                    co: -2.,
                    soft: 8.,
                    fog: 0.,
                    skip: 0.1,
                });
            }

            // Sparks breaking off at y=3.4
            if c.u > 0.44 && c.u < 0.85 {
                let s_on = ss(0.44, 0.51, c.u) * (1.0 - ss(0.68, 0.85, c.u));
                let dt = (c.u - 0.46).max(0.0) * 2.17;
                for i in 0..48 {
                    let a = hash(i, 7, 53) * TAU;
                    let r = hash(i, 9, 59) * 2.6;
                    let vx = a.cos() * (0.6 + hash(i, 11, 61) * 1.4);
                    let vz = a.sin() * (0.6 + hash(i, 13, 67) * 1.4);
                    let px = a.cos() * r + vx * dt;
                    let pz = -1.5 + a.sin() * r + vz * dt;
                    let py = 3.4 - dt * (0.5 + hash(i, 17, 71) * 0.9) - 0.8 * dt * dt;
                    view.parts.push(Part {
                        p: v(px, py.max(2.3), pz),
                        r: 0.022,
                        c: v(0.35, 2.8, 0.95) * (s_on * 0.9),
                    });
                }
            }
        }

        48 => {
            // Rises from one knee to standing by ss(.05, .7, u); steam bursts (old shot 44)
            let k = ss(0.05, 0.70, c.u);
            let pose = kneel_to_stand(k);
            set.man = Some(make_damaged_man(&pose));

            let cm = ss(0.0, 1.0, c.u);
            view.cam = mixv(v(-0.9, 0.9, 2.3), v(-0.75, 1.45, 2.0), cm);
            view.tgt = mixv(pose.chest, pose.head, cm);
            view.fov = 38.0;
            view.focus = (view.tgt - view.cam).len();

            // Violet light sliding over cracked visor
            let vx = mix(-0.85, 0.85, c.u);
            let vp = pose.head + v(vx, 0.16, 0.68);
            view.lights.push(Light {
                p: vp,
                c: v(0.75, 0.42, 1.0) * 3.8,
                dir: (pose.head - vp).norm(),
                ci: -2.,
                co: -2.,
                soft: 12.,
                fog: 0.,
                skip: 0.05,
            });

            let burst = (-(c.u - 0.15).abs() * 18.0).exp() * ss(0.12, 0.15, c.u)
                + (-(c.u - 0.50).abs() * 18.0).exp() * ss(0.47, 0.50, c.u);
            view.parts.extend(steam_parts(v(0., k * 0.1, 0.), ft, 18, burst));
        }

        49 => {
            // EXTENDED old shot 45: u < 0.52 palm/regulator/4 empty vials; u >= 0.52 tight 85mm close-up on cracked visor looking up at sealed green sky
            if c.u < 0.52 {
                let u_palm = c.u / 0.52;
                let (g, prop) = build_palm(u_palm);
                set.palm_glove = Some(g);
                set.palm = Some(prop);

                let palm_tgt = v(0.1, 1.12, 0.36);
                let top_cam = palm_tgt + v(-0.04, 0.40, 0.12); // ~0.42 m above palm
                let tilt = ss(0.70, 1.0, u_palm);
                view.cam = mixv(top_cam, palm_tgt + v(0.0, 0.24, 0.36), tilt);
                view.tgt = mixv(palm_tgt, v(0.0, 3.2, -32.0), tilt);
                view.fov = 38.0;
                view.focus = mix(0.42, 24.0, tilt);
                view.dof = 0.012;

                // Tight close-up key + magenta rim calibrated for ~0.4 m
                let kp = palm_tgt + v(0.28, 0.36, 0.24);
                let rp = palm_tgt + v(-0.28, 0.20, -0.25);
                view.lights = vec![
                    Light {
                        p: kp,
                        c: v(0.85, 0.72, 1.0) * 0.32,
                        dir: (palm_tgt - kp).norm(),
                        ci: -2.,
                        co: -2.,
                        soft: 16.,
                        fog: 0.,
                        skip: 0.02,
                    },
                    Light {
                        p: rp,
                        c: v(1.0, 0.30, 0.65) * 0.18,
                        dir: (palm_tgt - rp).norm(),
                        ci: -2.,
                        co: -2.,
                        soft: 12.,
                        fog: 0.,
                        skip: 0.02,
                    },
                ];
            } else {
                let u_vis = (c.u - 0.52) / 0.48;
                let mut pose = stand(v(0.0, 0.0, 0.0), v(0.0, 0.0, 1.0));
                pose.hf = v(0.08, 0.34, 0.94).norm(); // looking up at sealed green sky in dread
                let breath = 0.002 * (std::f32::consts::PI * u_vis).sin();
                pose.chest.1 += breath;
                pose.head.1 += breath;
                set.man = Some(make_damaged_man(&pose));

                let dist = mix(0.62, 0.59, ss(0.0, 1.0, u_vis)); // slow 3cm push-in
                let cam_dir = v(-0.18, -0.14, 0.97).norm();
                view.tgt = pose.head + v(0.0, 0.02, 0.0);
                view.cam = view.tgt + cam_dir * dist;
                view.fov = 20.0; // tight 85mm close-up
                view.focus = dist;
                view.dof = 0.006;

                // Faint emerald reflection from the sealed vault sky on the cracked visor
                let gp = pose.head + v(0.18, 0.36, 0.42);
                view.lights.push(Light {
                    p: gp,
                    c: v(0.14, 1.15, 0.42) * 0.55,
                    dir: (pose.head - gp).norm(),
                    ci: -2.,
                    co: -2.,
                    soft: 14.,
                    fog: 0.,
                    skip: 0.04,
                });
            }
        }

        50 => {
            // SEAMLESS BRIDGE = old shot 46 (pebbles hopping; ft is remapped -696 frames)
            let pose = stand(v(0., 0., -0.45), v(0., 0., 1.));
            set.man = Some(make_damaged_man(&pose));
            let (pebs, lo, hi) = build_pebbles(ft);
            set.pebbles = pebs;
            set.peb_lo = lo;
            set.peb_hi = hi;

            view.cam = v(0.0, 0.06, 1.1);
            view.tgt = v(0.0, 0.10, 0.0);
            view.fov = 38.0;
            view.focus = 0.65;
            view.dof = 0.018;
        }

        51 => {
            // old shot 47: helmet front -> turns head to his right -> whip pan in 6 frames to crater with overshoot
            let torso_lead = 8.0_f32.to_radians() * ss(0.02, 0.32, c.u);
            let turn = ss(0.06, 0.42, c.u);
            let mut pose = stand(v(0.0, 0.0, 0.0), v(0.0, 0.0, 1.0));
            // Subtle torso lead rotating chest orientation toward -X before head finishes
            pose.side = pose.side.rot(v(0.0, 1.0, 0.0), -torso_lead).norm();
            // His right when facing +z is -x
            pose.hf = v(-0.78 * turn, 0.05, mix(1.0, 0.62, turn)).norm();
            set.man = Some(make_damaged_man(&pose));

            // Whip pan: 6 frames (0.25 s) starting at t=0.45
            let wt = lin(0.45, 0.70, c.t);
            let (cam, dir_end, fov) = s47_cam(wt);
            view.cam = cam;
            let overshoot = if c.t > 0.62 {
                let dt = c.t - 0.70;
                (-dt.max(0.0) * 14.0).exp() * (dt * 22.0).sin() * 0.08 * ss(0.62, 0.70, c.t)
            } else {
                0.0
            };
            let dir_start = (pose.head - view.cam).norm();
            let whip = eout(0.0, 1.0, wt);
            // Quick horizontal whip impulse toward his right (-x) settling straight onto crater
            let whip_x = -0.35 * (wt * std::f32::consts::PI).sin() + overshoot;
            let rot_d = (mixv(dir_start, dir_end, whip) + v(whip_x, 0.0, 0.0)).norm();
            view.tgt = view.cam + rot_d * 20.0;
            view.fov = fov;
            view.focus = mix(1.1, 46.0, whip);
            view.tmax = 160.0;
        }

        52 => {
            // old shot 48: wide, man is dark shape at LEFT edge from behind; sapphire column shoots up
            let pose = stand(v(0.08, 0.0, 0.0), v(0., 0., -1.));
            let mut man = make_damaged_man(&pose);
            man.lens = 0.25;
            set.man = Some(man);

            view.cam = v(0.9, 1.55, 3.0);
            view.tgt = v(0.0, 6.0, -46.0);
            view.fov = 56.0;
            view.focus = 45.0;
            view.tmax = 180.0;

            let shoot = lin(0.15, 0.15 + 5.0 / 24.0, c.t);
            set.col_h = shoot * VAULT_Y;
            set.col_on = ss(0.14, 0.18, c.t);

            if set.col_on > 0.01 {
                view.lights.push(Light {
                    p: v(0.0, 8.0, -46.0),
                    c: v(0.15, 0.45, 1.0) * (9000.0 * set.col_on),
                    dir: v(0., -1., 0.),
                    ci: -2.,
                    co: -2.,
                    soft: 8.,
                    fog: 0.,
                    skip: 0.5,
                });
            }
        }

        53 => {
            // old shot 49: near crater looking up the column; impact at film 86.9 (remapped ft)
            set.col_h = VAULT_Y;
            set.col_on = 1.0;
            set.vault_impact = (ft - 86.9).max(0.0);

            let shk = if set.vault_impact > 0.0 {
                0.05 * (-set.vault_impact * 1.1).exp()
            } else {
                0.008
            };
            let shake = v(
                noise(v(ft * 9.0, 1.1, 2.3)) - 0.5,
                noise(v(ft * 9.0, 3.7, 5.1)) - 0.5,
                0.0,
            ) * shk;

            view.cam = v(3.0, 1.2, -32.0) + shake;
            view.tgt = v(0.0, 40.0, -46.0);
            view.fov = 60.0;
            view.focus = 42.0;
            view.tmax = 180.0;

            view.lights.push(Light {
                p: v(0.0, 22.0, -46.0),
                c: v(0.15, 0.45, 1.0) * 6500.0,
                dir: v(0., -1., 0.),
                ci: -2.,
                co: -2.,
                soft: 8.,
                fog: 0.,
                skip: 0.5,
            });

            if set.vault_impact > 0.0 {
                let dt = set.vault_impact;
                for i in 0..250 {
                    let a = hash(i, 1, 89) * TAU;
                    let r = 1.0 + hash(i, 2, 97) * 14.0;
                    let spd = 2.6 + hash(i, 3, 101) * 4.5;
                    let sway = (ft * 1.7 + i as f32).sin() * 0.35;
                    let px = a.cos() * r + sway;
                    let pz = CRATER_C.2 + a.sin() * r;
                    let py = VAULT_Y - dt * spd - hash(i, 4, 103) * 12.0;
                    if py > 0.5 && py < VAULT_Y {
                        view.parts.push(Part {
                            p: v(px, py, pz),
                            r: 0.055 + hash(i, 5, 107) * 0.055,
                            c: v(1.5, 1.15, 0.32) * (0.45 + 0.45 * hash(i, 6, 109)),
                        });
                    }
                }
            }
        }

        54 => {
            // old shot 50: helmet front close-up; gold dust settles; blue light moves across both lenses L->R
            let mut pose = stand(v(0.0, 0.0, 0.0), v(0.0, 0.0, 1.0));
            let breath = 0.002 * (std::f32::consts::PI * c.u).sin();
            pose.chest.1 += breath;
            pose.head.1 += breath;
            set.man = Some(make_damaged_man(&pose));
            view.cam = v(0.12, 1.63, 0.62);
            view.tgt = pose.head + v(0., 0.01, 0.);
            view.fov = 34.0;
            view.focus = 0.62;
            view.dof = 0.008;
            view.lights[0].c = view.lights[0].c * 0.5;

            // Blue light sweeping across both lenses from left to right
            let lx = mix(-0.42, 0.42, ss(0.0, 1.0, c.u));
            let lp = pose.head + v(lx, 0.04, 0.36);
            view.lights.push(Light {
                p: lp,
                c: v(0.20, 0.60, 1.8) * 0.22,
                dir: (pose.head - lp).norm(),
                ci: -2.,
                co: -2.,
                soft: 16.,
                fog: 0.,
                skip: 0.04,
            });

            // Quiet settling gold dust
            for i in 0..38 {
                let px = (hash(i, 1, 131) - 0.5) * 0.48;
                let pz = (hash(i, 2, 137) - 0.5) * 0.48 + 0.12;
                let py = pose.head.1 + 0.24 - ((c.t * 0.18 + hash(i, 3, 139)) % 1.0) * 0.46;
                view.parts.push(Part {
                    p: v(px, py, pz),
                    r: 0.0038 + hash(i, 4, 149) * 0.003,
                    c: v(1.3, 0.95, 0.25) * 0.72,
                });
            }
        }

        55 => {
            // old shot 51: over his shoulder to crater; blue seam opens like an eye
            let mut pose = stand(v(0.0, 0.0, 0.0), v(0.0, 0.0, -1.0));
            let cant = 2.0_f32.to_radians() * ss(0.35, 0.72, c.u);
            pose.hu = pose.hu.rot(pose.hf, cant).norm();
            set.man = Some(make_damaged_man(&pose));
            let push = ss(0.0, 1.0, c.u);
            view.cam = mixv(v(0.31, 1.80, 1.22), v(0.24, 1.74, 0.94), push);
            view.tgt = v(-0.2, 1.0, -46.0);
            view.fov = 40.0;
            view.focus = 46.0;
            view.tmax = 160.0;

            set.seam_open = ss(0.40, 1.0, c.u);
            set.seam_bright = ss(0.35, 0.65, c.u) * 1.15;

            if set.seam_bright > 0.01 {
                view.lights.push(Light {
                    p: v(0.0, 1.8, -44.5),
                    c: v(0.12, 0.48, 1.6) * (650.0 * set.seam_bright),
                    dir: v(0., 0., 1.),
                    ci: -2.,
                    co: -2.,
                    soft: 8.,
                    fog: 0.,
                    skip: 0.5,
                });
            }
        }

        56 => {
            // old shot 52: only the seam in darkness, pulses at remapped ft 92.6 & 93.0, black last 3 frames
            set.dark_mode = true;
            set.seam_open = 1.0;
            let p1 = if ft >= 92.55 {
                ss(92.55, 92.62, ft) * (-(ft - 92.62).max(0.0) * 5.2).exp()
            } else {
                0.0
            };
            let p2 = if ft >= 92.95 {
                ss(92.95, 93.02, ft) * (-(ft - 93.02).max(0.0) * 5.2).exp()
            } else {
                0.0
            };
            let base_b = 0.28 + 1.45 * (p1 + p2).min(1.2);
            // Fade to black over the last 3 frames (2935..2938, i.e. remapped 2239..2242)
            let fade_out = ss(2934.5, 2937.5, c.f as f32);
            set.seam_bright = base_b * (1.0 - fade_out);

            view.cam = v(0.0, 1.2, -37.0); // 9 m from crater centre z=-46
            view.tgt = v(0.0, 1.15, -46.0);
            view.fov = 38.0;
            view.amb = v(0.002, 0.002, 0.005);
            view.exposure = 1.0;
            view.fade = fade_out;
            view.lights = vec![];
            view.tmax = 90.0;
        }

        _ => {}
    }

    set.cam = view.cam;
    frame(&set, &view, c.w, c.h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s44_kneel_to_stand_wrist_reach_and_neck() {
        let p0 = kneel_to_stand(0.0);
        let p_hold = kneel_to_stand(0.15);
        let p_end_lift = kneel_to_stand(0.55);
        assert!(
            p0.hands[1].pos.1 <= 0.08,
            "initial hand1 should be supported near ground, got y={}",
            p0.hands[1].pos.1
        );
        assert!(
            (p_hold.hands[1].pos - p0.hands[1].pos).len() < 1e-4,
            "hand1 should stay planted until k=0.15"
        );
        assert!(
            (p_end_lift.hands[1].pos - kneel_to_stand(1.0).hands[1].pos).len() < 1e-4,
            "hand1 should finish lift by k=0.55"
        );

        for i in 0..=100 {
            let k = i as f32 / 100.0;
            let pose = kneel_to_stand(k);
            let man = Man::new(&pose);
            for h in 0..2 {
                let d = (pose.hands[h].pos - man.shoulders[h]).len();
                assert!(
                    d <= 0.55,
                    "k={k:.2} hand{h} wrist-to-shoulder distance {d:.4} m exceeds 0.55 m"
                );
                let ky = man.thigh_plates[h].1.1;
                assert!(
                    ky >= 0.058,
                    "k={k:.2} leg{h} knee y {ky:.4} m is below 0.058 m"
                );
            }
            let up_body = (pose.chest - pose.pelvis).norm();
            let neck_base = pose.chest + up_body * 0.125;
            let neck_top = pose.head - man.head_f.y * 0.075 - man.head_f.z * 0.01;
            let neck_len = (neck_top - neck_base).len();
            assert!(
                neck_len > 0.02 && neck_len < 0.12,
                "k={k:.2} neck length {neck_len:.4} m out of connected range"
            );
        }
    }

    #[test]
    fn s39_slide_contact_reach_and_neck() {
        for i in 0..=100 {
            let settle = i as f32 / 100.0;
            let pose = slide_pose(0.0, settle);
            let man = Man::new(&pose);
            assert!(
                (pose.hands[0].pos.1 - 0.042).abs() < 1e-4,
                "settle={settle:.2} contact hand0 y={} != 0.042",
                pose.hands[0].pos.1
            );
            for h in 0..2 {
                let d = (pose.hands[h].pos - man.shoulders[h]).len();
                assert!(
                    d <= 0.55,
                    "settle={settle:.2} hand{h} wrist-to-shoulder distance {d:.4} m exceeds 0.55 m"
                );
            }
            let up_body = (pose.chest - pose.pelvis).norm();
            let neck_base = pose.chest + up_body * 0.125;
            let neck_top = pose.head - man.head_f.y * 0.075 - man.head_f.z * 0.01;
            let neck_len = (neck_top - neck_base).len();
            assert!(
                neck_len > 0.02 && neck_len < 0.12,
                "settle={settle:.2} neck length {neck_len:.4} m out of connected range"
            );
        }
    }

    #[test]
    fn s47_end_ray_above_ground_and_short_ray_smoke_zero() {
        let (cam0, _, fov0) = s47_cam(0.0);
        assert!((cam0.1 - 1.6).abs() < 1e-5 && (fov0 - 40.0).abs() < 1e-5);

        let (cam, dir_end, fov) = s47_cam(1.0);
        assert!((cam.0 - 0.52).abs() < 1e-5 && (cam.1 - 3.8).abs() < 1e-5);
        assert!((fov - 26.0).abs() < 1e-5);

        let crater_t = (CRATER_C - cam).dot(dir_end);
        for i in 0..=48 {
            let t = crater_t * (i as f32 / 48.0);
            let p = cam + dir_end * t;
            let gy = ground_h(p.0, p.2);
            assert!(
                p.1 > gy,
                "t={t:.2} ray y={:.3} does not clear ground y={gy:.3}",
                p.1
            );
        }

        let set = Set {
            shot: 51,
            u: 1.0,
            t: 1.0,
            ft: 2024.0 / 24.0,
            man: None,
            palm_glove: None,
            palm: None,
            spires: vec![],
            corals: vec![],
            pebbles: vec![],
            peb_lo: v(0., 0., 0.),
            peb_hi: v(0., 0., 0.),
            vault_closed: 1.0,
            vault_dim: true,
            vault_impact: 0.0,
            sheet_y: 14.0,
            sheet_on: 0.0,
            col_h: 0.0,
            col_on: 0.0,
            seam_open: 0.0,
            seam_bright: 0.0,
            crater_blue: 0.42,
            dark_mode: false,
            cam,
        };
        let short_smoke = set.crater_smoke(cam, dir_end, crater_t - 13.0);
        assert_eq!(short_smoke.0, 0.0);
        assert_eq!(short_smoke.1, 0.0);
        assert_eq!(short_smoke.2, 0.0);
    }
}
