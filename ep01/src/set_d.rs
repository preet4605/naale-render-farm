//! Set D: Lang kitchen, fridge interior, phone, Cassie silhouette, cake card, tear.
//! Shots: 4, 5, 14, 16, 17, 19, 20, 21.
use crate::antman::*;
use crate::engine::*;
use crate::m::*;
use crate::shots::Ctx;
use std::f32::consts::PI;

pub fn render(c: &Ctx) -> Vec<u8> {
    match c.shot {
        4 => shot_04(c),
        5 => shot_05(c),
        14 => shot_14(c),
        16 => shot_16(c),
        17 => shot_17(c),
        19 => shot_19(c),
        20 => shot_20(c),
        21 => shot_21(c),
        _ => vec![0u8; c.w * c.h * 3],
    }
}

// ---------------------------------------------------------------------------
// Shared private helpers (2D stroke font, shake, fridge SDF)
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
        'D' => &[
            ((0.18, 0.1), (0.18, 0.9)),
            ((0.18, 0.9), (0.62, 0.9)),
            ((0.62, 0.9), (0.84, 0.68)),
            ((0.84, 0.68), (0.84, 0.32)),
            ((0.84, 0.32), (0.62, 0.1)),
            ((0.62, 0.1), (0.18, 0.1)),
        ],
        'E' => &[
            ((0.82, 0.9), (0.20, 0.9)),
            ((0.20, 0.9), (0.20, 0.1)),
            ((0.20, 0.1), (0.82, 0.1)),
            ((0.20, 0.52), (0.70, 0.52)),
        ],
        'G' => &[
            ((0.82, 0.78), (0.68, 0.9)),
            ((0.68, 0.9), (0.28, 0.9)),
            ((0.28, 0.9), (0.15, 0.70)),
            ((0.15, 0.70), (0.15, 0.28)),
            ((0.15, 0.28), (0.28, 0.1)),
            ((0.28, 0.1), (0.70, 0.1)),
            ((0.70, 0.1), (0.84, 0.28)),
            ((0.84, 0.28), (0.84, 0.48)),
            ((0.84, 0.48), (0.52, 0.48)),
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
        _ => &[],
    }
}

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

const M_FRIDGE_WALL: u8 = 10;
const M_GLASS_SHELF: u8 = 11;
const M_MILK: u8 = 12;
const M_MILK_CAP: u8 = 13;
const M_EGG_TRAY: u8 = 14;
const M_EGG: u8 = 15;
const M_JAR: u8 = 16;
const M_DOOR: u8 = 17;
const M_KITCH_WALL: u8 = 18;
const M_WOOD: u8 = 19;
const M_SKIN: u8 = 20;
const M_PHONE_BODY: u8 = 21;
const M_PHONE_SCRN: u8 = 22;
const M_DARK_SIL: u8 = 23;
const M_CARD: u8 = 24;
const M_MAGNET: u8 = 25;
const M_TEAR: u8 = 26;
const M_WINDOW_GLOW: u8 = 27;

/// Fridge interior, milk bottle, egg tray with 6 eggs, optional mustard jar, swinging door.
struct FridgeSet {
    door_ang: f32, // 0 = closed, 1.5 rad = wide open
    glove_grp: Option<Group>,
    vials: Vec<(V, V)>,
    hidden_glow: f32,
    show_jar: bool,
    frost_rings: bool,
    kitchen_bg: bool,
}

impl FridgeSet {
    fn map_fridge_interior(&self, p: V) -> (f32, u8) {
        let mut best = (if p.2 >= 0.54 { p.2 - 0.52 } else { 1e9f32 }, M_FRIDGE_WALL);
        // Walls: x in [-0.28, 0.28], z in [0, 0.50], shelf y = 0, next shelf y = 0.34
        if p.2 < 0.54 {
            let back = p.2;
            let left = p.0 + 0.28;
            let right = 0.28 - p.0;
            let top = 0.34 - p.1;
            let bot = p.1 + 0.02;
            let wall = back.min(left).min(right).min(top).min(bot);
            if wall < best.0 {
                best = (wall, M_FRIDGE_WALL);
            }
            // Glass shelf at y = 0
            let shelf = p.1.abs().max((p.0.abs() - 0.27).max((p.2 - 0.24).abs() - 0.25)) - 0.004;
            if shelf < best.0 {
                best = (shelf, M_GLASS_SHELF);
            }
        }

        // Milk bottle at (-0.17, 0, 0.17), radius 0.038, height 0.22
        let mp = p - v(-0.17, 0.0, 0.17);
        if mp.len() < 0.28 {
            let body = cyl(mp - v(0., 0.085, 0.), 0.038, 0.085) - 0.006;
            let neck = cap_d(mp, &cap_new(v(0., 0.165, 0.), v(0., 0.205, 0.), 0.028, 0.017));
            let bottle = smin(body, neck, 0.010);
            if bottle < best.0 {
                best = (bottle, M_MILK);
            }
            let cap_d = cyl(mp - v(0., 0.212, 0.), 0.019, 0.009) - 0.001;
            if cap_d < best.0 {
                best = (cap_d, M_MILK_CAP);
            }
        }

        // Egg tray with 6 eggs at (0.15, 0, 0.20)
        let ep = p - v(0.15, 0.0, 0.20);
        if ep.len() < 0.18 {
            let tray = rbx(ep - v(0., 0.012, 0.), v(0.056, 0.012, 0.082), 0.005);
            if tray < best.0 {
                best = (tray, M_EGG_TRAY);
            }
            for ix in 0..2 {
                for iz in 0..3 {
                    let ex = (ix as f32 - 0.5) * 0.048;
                    let ez = (iz as f32 - 1.0) * 0.050;
                    let egg = ell(ep - v(ex, 0.036, ez), v(0.020, 0.027, 0.020));
                    if egg < best.0 {
                        best = (egg, M_EGG);
                    }
                }
            }
        }

        // Foreground mustard jar hiding the 4 tiny objects in shots 4 & 5
        if self.show_jar {
            let jp = p - v(-0.06, 0., 0.22);
            if jp.len() < 0.14 {
                let jar = cyl(jp - v(0., 0.044, 0.), 0.026, 0.044) - 0.004;
                if jar < best.0 {
                    best = (jar, M_JAR);
                }
            }
        }

        // Swinging door hinged at x = -0.28, z = 0.50
        if self.door_ang < 1.45 {
            let q = p - v(-0.28, 0.17, 0.50);
            let (sn, cs) = (-self.door_ang).sin_cos();
            let dq = v(q.0 * cs + q.2 * sn, q.1, -q.0 * sn + q.2 * cs);
            let door = rbx(dq - v(0.28, 0.0, 0.025), v(0.29, 0.22, 0.025), 0.005);
            if door < best.0 {
                best = (door, M_DOOR);
            }
        }

        // Warm kitchen wall beyond fridge opening
        if self.kitchen_bg {
            let kwall = 1.95 - p.2;
            if kwall < best.0 {
                best = (kwall, M_KITCH_WALL);
            }
            let table = rbx(p - v(0.15, -0.18, 1.35), v(0.65, 0.03, 0.35), 0.008);
            if table < best.0 {
                best = (table, M_WOOD);
            }
        }

        best
    }
}

impl World for FridgeSet {
    fn map(&self, p: V) -> (f32, u8) {
        let mut best = self.map_fridge_interior(p);
        if let Some(g) = &self.glove_grp {
            if let Some(gd) = g.map(p, best.0) {
                if gd.0 < best.0 {
                    best = gd;
                }
            }
        }
        for &(a, b) in &self.vials {
            let (d, vm) = vial_sdf(p, a, b);
            if d < best.0 {
                best = (d, vm);
            }
        }
        best
    }

    fn mat(&self, p: V, n: V, m: u8) -> Mat {
        match m {
            M_FRIDGE_WALL | M_DOOR => Mat {
                a: v(0.68, 0.72, 0.75),
                ro: 0.34,
                sp: 0.08,
                e: v(0., 0., 0.),
                refl: 0.05,
            },
            M_GLASS_SHELF => {
                let mut e = v(0., 0., 0.);
                let mut a = v(0.45, 0.52, 0.56);
                let mut ro = 0.08;
                // Subtle red shine on glass shelf in shots 4 & 5 (secret!)
                if self.hidden_glow > 0.01 {
                    let r = ((p.0).powi(2) + (p.2 - 0.20).powi(2)).sqrt();
                    e += v(1.3, 0.05, 0.03) * (ss(0.11, 0.0, r) * 0.26 * self.hidden_glow);
                }
                // Four clean round rings in white frost (shot 20)
                if self.frost_rings {
                    let frost = 0.6 + 0.4 * noise(v(p.0 * 90., 0., p.2 * 90.));
                    a = mixv(a, v(0.32, 0.40, 0.48), frost * 0.55);
                    ro = mix(0.08, 0.48, frost * 0.5);
                    for i in 0..4 {
                        let rx = 0.01 + (i as f32 - 1.5) * 0.030;
                        let rz = 0.20;
                        let rr = ((p.0 - rx).powi(2) + (p.2 - rz).powi(2)).sqrt();
                        let ring = ss(0.0022, 0.0005, (rr - 0.010).abs());
                        let inside = ss(0.010, 0.0085, rr);
                        a = mixv(a, v(0.92, 0.96, 1.0), ring * 0.85);
                        ro = mix(ro, 0.05, inside * 0.7);
                        e += v(0.18, 0.24, 0.34) * ring;
                    }
                }
                Mat { a, ro, sp: 0.08, e, refl: 0.22 }
            }
            M_MILK => Mat {
                a: v(0.84, 0.82, 0.76),
                ro: 0.28,
                sp: 0.06,
                e: v(0., 0., 0.),
                refl: 0.04,
            },
            M_MILK_CAP => Mat {
                a: v(0.08, 0.22, 0.62),
                ro: 0.32,
                sp: 0.05,
                e: v(0., 0., 0.),
                refl: 0.,
            },
            M_EGG_TRAY => Mat {
                a: v(0.46, 0.42, 0.36),
                ro: 0.88,
                sp: 0.02,
                e: v(0., 0., 0.),
                refl: 0.,
            },
            M_EGG => Mat {
                a: v(0.82, 0.74, 0.62),
                ro: 0.46,
                sp: 0.04,
                e: v(0., 0., 0.),
                refl: 0.,
            },
            M_JAR => Mat {
                a: v(0.56, 0.40, 0.06),
                ro: 0.24,
                sp: 0.06,
                e: v(0., 0., 0.),
                refl: 0.04,
            },
            M_KITCH_WALL => {
                let win = ss(0.48, 0.44, (p.0 - 0.12).abs()) * ss(0.50, 0.46, (p.1 - 0.25).abs());
                Mat {
                    a: v(0.76, 0.68, 0.56),
                    ro: 0.78,
                    sp: 0.02,
                    e: v(1.0, 0.72, 0.42) * (win * 0.95),
                    refl: 0.,
                }
            }
            M_WOOD => {
                let gr = 0.5 + 0.5 * (p.0 * 35. + noise(p * 12.) * 2.5).sin();
                Mat {
                    a: mixv(v(0.24, 0.14, 0.07), v(0.36, 0.22, 0.11), gr),
                    ro: 0.52,
                    sp: 0.04,
                    e: v(0., 0., 0.),
                    refl: 0.,
                }
            }
            _ => suit_mat(p, m, 0.0, 1.35 + 0.0 * n.1),
        }
    }

    fn bump(&self, p: V, m: u8) -> f32 {
        if m == M_FRIDGE_WALL && p.2 < 0.02 {
            return 0.0012 * noise(v(p.0 * 65., p.1 * 65., 0.));
        }
        suit_bump(p, m)
    }

    fn sky(&self, _d: V) -> V {
        v(0.08, 0.06, 0.04)
    }
}

// ---------------------------------------------------------------------------
// SHOT 4: Fridge door opens, red glove reaches in; objects stay hidden
// ---------------------------------------------------------------------------

fn shot_04(c: &Ctx) -> Vec<u8> {
    let ft = c.f as f32 / 24.0;
    let open = ss(0.05, 0.50, c.t);
    let reach = eout(0.70, 1.55, c.t);
    let glove_grp = if c.t >= 0.65 {
        let hp = mixv(v(-0.04, 0.13, 0.58), v(0.01, 0.065, 0.28), reach);
        let h = Hand {
            pos: hp,
            f: v(0.06, -0.35, -0.93).norm(),
            n: v(0.0, -0.93, 0.35).norm(), // palm down
            curl: [0.18, 0.22, 0.24, 0.26, 0.30],
            spread: 0.06,
            thumb: 0.35,
        };
        Some(Group::new(glove(&h, true), 0.007))
    } else {
        None
    };

    let world = FridgeSet {
        door_ang: open * 1.48,
        glove_grp,
        vials: vec![],
        hidden_glow: 0.45 * open,
        show_jar: true,
        frost_rings: false,
        kitchen_bg: true,
    };

    let cam = v(0.0 + 0.002 * shake(ft, 4.1, 1.0), 0.13, 0.03);
    let tgt = v(0.0, 0.10, 0.60);
    let lights = vec![
        Light {
            p: v(0., 0.32, 0.40),
            c: v(0.75, 0.88, 1.0) * (0.16 * (0.08 + 0.92 * open)),
            dir: v(0., -1., -0.25).norm(),
            ci: -2.,
            co: -2.,
            soft: 10.,
            fog: 0.,
            skip: 0.02,
        },
        Light {
            p: v(0.35, 0.38, 1.15),
            c: v(1.0, 0.72, 0.42) * (0.95 * open),
            dir: v(-0.2, -0.3, -1.).norm(),
            ci: -2.,
            co: -2.,
            soft: 8.,
            fog: 0.,
            skip: 0.04,
        },
    ];
    let view = View {
        cam,
        tgt,
        fov: 74.,
        focus: (v(0.0, 0.065, 0.28) - cam).len(),
        dof: 0.002,
        amb: v(0.004, 0.005, 0.006) + v(0.014, 0.016, 0.020) * open,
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
// SHOT 5: Fingers close over hidden objects, red leaks, door shuts -> black
// ---------------------------------------------------------------------------

const S05_S21_PALM_START: V = v(0.0, 0.038, 0.20);
const S05_S21_CAM_START: V = v(0.0, 0.10, 0.01);
const S05_S21_TGT_START: V = v(0.0, 0.045, 0.26);
const S05_S21_FOV: f32 = 58.0;
const S05_S21_RED_LEAK_START: f32 = 0.85 * 0.7;
const S05_S21_AMB_START: V = v(0.012, 0.014, 0.018);

fn s05_s21_hand_axes(open: f32) -> (V, V) {
    let rot_ang = open * PI; // 0 = palm down, PI = palm up
    let f = v(0.0, -0.15 * (1.0 - open), -0.99).norm();
    let n = v(rot_ang.sin() * 0.98, -rot_ang.cos() * 0.98, 0.15).norm();
    (f, n)
}

fn s05_s21_lights(hp: V, door_close: f32, red_leak: f32) -> Vec<Light> {
    vec![
        Light {
            p: v(0.0, 0.32, 0.40),
            c: v(0.75, 0.88, 1.0) * (0.25 * (1.0 - door_close)),
            dir: v(0.0, -1.0, -0.2).norm(),
            ci: -2.0,
            co: -2.0,
            soft: 10.0,
            fog: 0.0,
            skip: 0.02,
        },
        Light {
            p: hp + v(-0.02, 0.0, -0.02),
            c: v(1.4, 0.05, 0.03) * red_leak,
            dir: v(-1.0, 0.0, -0.2).norm(),
            ci: -2.0,
            co: -2.0,
            soft: 6.0,
            fog: 0.0,
            skip: 0.01,
        },
    ]
}

fn shot_05_cam(u: f32) -> V {
    let cam_z = (0.26 - (0.26 - (0.03 + 0.10 * ss(0.0, 1.0, u))) * 1.15).max(0.01);
    v(S05_S21_CAM_START.0, S05_S21_CAM_START.1, cam_z)
}

fn shot_05(c: &Ctx) -> Vec<u8> {
    let ft = c.f as f32 / 24.0;
    let close_k = ss(0.0, 0.90, c.t);
    let pull_k = ss(1.10, 1.65, c.t);
    let door_close = ss(1.25, 1.72, c.t);
    let mut jolt = 0.0f32;
    for &jt in &[5.75f32, 6.05, 6.35, 6.65] {
        let d = (ft - jt).abs();
        if d < 0.06 {
            jolt += 1.0 - d / 0.06;
        }
    }

    let base_p = mixv(S05_S21_PALM_START, v(0.0, 0.070, 0.56), pull_k);
    let hp = base_p + v(0.0, -0.006 * jolt, 0.0);
    let (f, n) = s05_s21_hand_axes(0.0);
    let curl_v = mix(0.28, 0.92, close_k);
    let h = Hand {
        pos: hp,
        f,
        n, // palm down
        curl: [curl_v * 0.85, curl_v, curl_v, curl_v, curl_v],
        spread: mix(0.06, 0.02, close_k),
        thumb: mix(0.35, 0.85, close_k),
    };
    let glove_grp = Some(Group::new(glove(&h, true), 0.007));

    let world = FridgeSet {
        door_ang: (1.0 - door_close) * 1.48,
        glove_grp,
        vials: vec![], // SECRET: no vials visible!
        hidden_glow: 1.0,
        show_jar: false,
        frost_rings: false,
        kitchen_bg: true,
    };

    let cam = shot_05_cam(c.u);
    let tgt = S05_S21_TGT_START;
    let red_leak = 0.85 * (1.0 - door_close) * (0.7 + 0.3 * jolt);
    let lights = s05_s21_lights(hp, door_close, red_leak);
    let fade = ss(7.20, 7.30, ft);
    let view = View {
        cam,
        tgt,
        fov: S05_S21_FOV,
        focus: (tgt - cam).len(),
        dof: 0.006,
        amb: S05_S21_AMB_START * (1.0 - door_close),
        exposure: 1.0,
        fade,
        tmax: 4.0,
        frame: c.f,
        lights,
        parts: vec![],
        ..View::default()
    };
    frame(&world, &view, c.w, c.h)
}

// ---------------------------------------------------------------------------
// SHOT 21: Same start as shot 5 — glove turns palm up and reveals 4 vials
// ---------------------------------------------------------------------------

fn shot_21_palm(open: f32) -> V {
    // Clear the shelf even as the outer cap swings below the palm.
    v(
        S05_S21_PALM_START.0,
        S05_S21_PALM_START.1 + 0.007 * open,
        S05_S21_PALM_START.2,
    )
}

fn shot_21_vial_dz(i: usize) -> f32 {
    match i {
        0 => 0.0006,
        3 => -0.0006,
        _ => 0.0,
    }
}

fn shot_21_vials(hp: V, _open: f32, rot_ang: f32) -> Vec<(V, V)> {
    let ax = v(0.0, 0.0, 1.0);
    let z_rot = rot_ang - PI;
    (0..4)
        .map(|i| {
            let z = -0.024 - i as f32 * 0.016;
            let dz = shot_21_vial_dz(i);
            let half_x = (0.015_f32.powi(2) - dz * dz).sqrt();
            (
                hp + v(-half_x, 0.022, z + dz).rot(ax, z_rot),
                hp + v(half_x, 0.022, z - dz).rot(ax, z_rot),
            )
        })
        .collect()
}

fn shot_21_cam(u: f32, open: f32) -> (V, V) {
    let ease = ss(0.0, 0.38, u);
    let hp = shot_21_palm(open);
    let cam_z = (0.20 - (0.20 - (0.03 + 0.07 * ss(0.0, 1.0, u))) * 1.15 - 0.04 * open).max(0.01);
    let cam = v(
        S05_S21_CAM_START.0,
        mix(S05_S21_CAM_START.1, mix(0.15, 0.26, open), ease),
        cam_z,
    );
    let tgt = mixv(S05_S21_TGT_START, hp + v(0.0, 0.022, -0.048) * open, ease);
    (cam, tgt)
}

fn shot_21_lights(hp: V, u: f32, open: f32) -> (Vec<Light>, V) {
    let ease = ss(0.0, 0.38, u);
    let mut lights = s05_s21_lights(hp, 0.0, S05_S21_RED_LEAK_START);
    lights[1] = Light {
        p: mixv(lights[1].p, hp + v(0.0, 0.04, -0.02), ease),
        c: mixv(lights[1].c, v(1.6, 0.05, 0.03) * (0.14 + 0.08 * open), ease),
        dir: mixv(lights[1].dir, v(0.0, -1.0, 0.0), ease).norm(),
        ci: -2.0,
        co: -2.0,
        soft: 6.0,
        fog: 0.0,
        skip: 0.01,
    };
    let amb = mixv(S05_S21_AMB_START, v(0.014, 0.016, 0.020), ease);
    (lights, amb)
}

fn shot_21_scene(c: &Ctx) -> (FridgeSet, View) {
    let open = ss(0.38, 0.72, c.u);
    let rot_ang = open * PI; // 0 = palm down, PI = palm up
    let hp = shot_21_palm(open);
    let (f, n) = s05_s21_hand_axes(open);
    let curl_v = mix(0.92, 0.14, open);
    let h = Hand {
        pos: hp,
        f,
        n,
        curl: [curl_v * 0.85, curl_v, curl_v, curl_v, curl_v],
        spread: mix(0.02, 0.055, open),
        thumb: mix(0.85, 0.25, open),
    };
    let glove_grp = Some(Group::new(glove(&h, true), 0.007));

    // Four vials rigidly held with the palm throughout the turn
    let vials = shot_21_vials(hp, open, rot_ang);

    let world = FridgeSet {
        door_ang: 1.48,
        glove_grp,
        vials,
        hidden_glow: 1.0 - open,
        show_jar: false,
        frost_rings: false,
        kitchen_bg: true,
    };

    let (cam, tgt) = shot_21_cam(c.u, open);
    let (lights, amb) = shot_21_lights(hp, c.u, open);
    let view = View {
        cam,
        tgt,
        fov: S05_S21_FOV,
        focus: (tgt - cam).len(),
        dof: 0.002,
        amb,
        exposure: 1.0,
        tmax: 4.0,
        frame: c.f,
        lights,
        parts: vec![],
        ..View::default()
    };
    (world, view)
}

fn shot_21(c: &Ctx) -> Vec<u8> {
    let (world, view) = shot_21_scene(c);
    frame(&world, &view, c.w, c.h)
}

// ---------------------------------------------------------------------------
// SHOT 14: Top-down wooden table, phone "DAD" buzzing, bare hand grabs it
// ---------------------------------------------------------------------------

struct Set14 {
    phone_c: V,
    phone_yaw: f32,
    hand: Option<Group>,
    screen_on: f32,
}

impl World for Set14 {
    fn map(&self, p: V) -> (f32, u8) {
        let mut best = (p.1 - 0.76, M_WOOD);
        // Phone body (.074 x .155 x .008)
        let q = p - self.phone_c;
        let (sn, cs) = (-self.phone_yaw).sin_cos();
        let lp = v(q.0 * cs + q.2 * sn, q.1, -q.0 * sn + q.2 * cs);
        let body = rbx(lp, v(0.037, 0.004, 0.0775), 0.003);
        if body < best.0 {
            best = (body, M_PHONE_BODY);
        }
        let scrn = rbx(lp - v(0., 0.0042, 0.), v(0.033, 0.0008, 0.071), 0.001);
        if scrn < best.0 {
            best = (scrn, M_PHONE_SCRN);
        }
        if let Some(g) = &self.hand {
            if let Some(hd) = g.map(p, best.0) {
                if hd.0 < best.0 {
                    best = (hd.0, M_SKIN);
                }
            }
        }
        best
    }

    fn mat(&self, p: V, _n: V, m: u8) -> Mat {
        match m {
            M_WOOD => {
                let gr = 0.5 + 0.5 * (p.2 * 48. + noise(p * 14.) * 2.8).sin();
                // Window-frame shadow stripes from warm left light
                let win_sh = ss(0.02, 0.0, (p.0 - 0.06).abs()).max(ss(0.02, 0.0, (p.2 + 0.04).abs()));
                let col = mixv(v(0.28, 0.16, 0.08), v(0.42, 0.25, 0.13), gr) * mix(1.0, 0.45, win_sh);
                Mat { a: col, ro: 0.48, sp: 0.05, e: v(0., 0., 0.), refl: 0.04 }
            }
            M_PHONE_BODY => Mat {
                a: v(0.04, 0.042, 0.048),
                ro: 0.22,
                sp: 0.18,
                e: v(0., 0., 0.),
                refl: 0.15,
            },
            M_PHONE_SCRN => {
                let q = p - self.phone_c;
                let (sn, cs) = (-self.phone_yaw).sin_cos();
                let lx = q.0 * cs + q.2 * sn;
                let lz = -q.0 * sn + q.2 * cs;
                // Camera looks down with -z as UP on screen
                let sx = lx;
                let sy = -lz;
                let mut e = v(0.012, 0.016, 0.024) * self.screen_on;
                // Large "DAD"
                let td = text_d(sx, sy - 0.020, "DAD", 0.015, 0.024);
                e += v(2.1, 2.2, 2.4) * (ss(0.0022, 0.0005, td) * self.screen_on);
                // Green and red circles below
                let dg = ((sx + 0.016).powi(2) + (sy + 0.036).powi(2)).sqrt();
                let dr = ((sx - 0.016).powi(2) + (sy + 0.036).powi(2)).sqrt();
                e += v(0.08, 1.8, 0.35) * (ss(0.011, 0.009, dg) * self.screen_on);
                e += v(2.0, 0.10, 0.08) * (ss(0.011, 0.009, dr) * self.screen_on);
                Mat { a: v(0.01, 0.01, 0.012), ro: 0.08, sp: 0.06, e, refl: 0.18 }
            }
            M_SKIN => Mat {
                a: v(0.42, 0.25, 0.17),
                ro: 0.56,
                sp: 0.04,
                e: v(0., 0., 0.),
                refl: 0.,
            },
            _ => Mat { a: v(0.05, 0.05, 0.05), ro: 0.5, sp: 0.04, e: v(0., 0., 0.), refl: 0. },
        }
    }
}

fn shot_14(c: &Ctx) -> Vec<u8> {
    let ft = c.f as f32 / 24.0;
    let buzz1 = (ft >= 20.85 && ft <= 21.25) as i32 as f32;
    let buzz2 = (ft >= 21.45 && ft <= 21.85) as i32 as f32;
    let buzz = buzz1 + buzz2;
    let jx = buzz * 0.0045 * (ft * 85.0).sin();
    let jyaw = buzz * 0.05 * (ft * 72.0).cos();

    let phone_c = v(jx, 0.764, -0.025);
    let hand = if ft >= 22.15 {
        let gk = eout(22.20, 22.45, ft);
        let hp = mixv(v(0.01, 0.80, 0.22), v(0.005, 0.785, 0.04), gk);
        let h = Hand {
            pos: hp,
            f: v(0., -0.15, -0.99).norm(),
            n: v(0., -0.99, 0.15).norm(),
            curl: [mix(0.2, 0.65, gk), mix(0.2, 0.72, gk), mix(0.2, 0.72, gk), mix(0.2, 0.72, gk), mix(0.2, 0.70, gk)],
            spread: 0.04,
            thumb: 0.5,
        };
        let mut caps = glove(&h, true);
        for (cap, _) in &mut caps {
            cap.ra *= 0.82;
            cap.rb *= 0.82;
        }
        Some(Group::new(caps, 0.006))
    } else {
        None
    };

    let world = Set14 { phone_c, phone_yaw: jyaw, hand, screen_on: ss(0., 0.15, c.t) };
    let cam = v(0.0, 1.55, 0.05);
    let tgt = v(0.0, 0.76, 0.0);
    let lights = vec![Light {
        p: v(-0.95, 1.35, -0.15),
        c: v(1.0, 0.78, 0.48) * 3.8,
        dir: (tgt - v(-0.95, 1.35, -0.15)).norm(),
        ci: -2.,
        co: -2.,
        soft: 12.,
        fog: 0.,
        skip: 0.05,
    }];
    let view = View {
        cam,
        tgt,
        fov: 34.,
        focus: 0.79,
        dof: 0.006,
        amb: v(0.018, 0.016, 0.014),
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
// SHOT 16: Cassie silhouette against window; sky tears open crimson-white
// ---------------------------------------------------------------------------

struct Set16 {
    u: f32,
}

impl World for Set16 {
    fn map(&self, p: V) -> (f32, u8) {
        // Wall at z = -0.9 with 1.0 x 1.3 m window opening
        let wall_d = (p.2 + 0.90).abs().max((0.50 - p.0.abs()).min(0.65 - (p.1 - 1.52).abs()));
        let mut best = (wall_d, M_DARK_SIL);

        // Cassie silhouette centered at (0, 0, 0), head at y = 1.60
        let head = ell(p - v(0., 1.62, 0.), v(0.095, 0.120, 0.105));
        let hair_top = ell(p - v(0., 1.64, -0.015), v(0.112, 0.128, 0.118));
        let hair_l = cap_d(p, &cap_new(v(-0.088, 1.62, -0.01), v(-0.105, 1.38, -0.01), 0.042, 0.036));
        let hair_r = cap_d(p, &cap_new(v(0.088, 1.62, -0.01), v(0.105, 1.38, -0.01), 0.042, 0.036));
        let neck = cap_d(p, &cap_new(v(0., 1.44, 0.), v(0., 1.56, 0.), 0.048, 0.046));
        let torso = cap_d(p, &cap_new(v(0., 0.85, 0.), v(0., 1.38, 0.), 0.14, 0.17));
        let sh = cap_d(p, &cap_new(v(-0.19, 1.36, 0.), v(0.19, 1.36, 0.), 0.072, 0.072));
        let arm_r = cap_d(p, &cap_new(v(0.19, 1.36, 0.), v(0.24, 1.24, 0.05), 0.045, 0.038))
            .min(cap_d(p, &cap_new(v(0.24, 1.24, 0.05), v(0.13, 1.56, 0.04), 0.038, 0.030)));
        let phone = rbx(p - v(0.112, 1.58, 0.035), v(0.008, 0.068, 0.032), 0.003);
        let sil = smin(smin(smin(head, hair_top, 0.015), hair_l.min(hair_r), 0.02), neck, 0.02)
            .min(smin(torso, sh, 0.04))
            .min(arm_r)
            .min(phone);
        if sil < best.0 {
            best = (sil, M_DARK_SIL);
        }
        best
    }

    fn mat(&self, _p: V, _n: V, _m: u8) -> Mat {
        Mat { a: v(0.004, 0.003, 0.005), ro: 0.90, sp: 0.02, e: v(0., 0., 0.), refl: 0. }
    }

    fn sky(&self, d: V) -> V {
        let base_blue = v(0.18, 0.34, 0.62);
        let crimson = v(1.35, 0.14, 0.09);
        let split_k = ss(0.0, 1.0, self.u);
        let mut col = mixv(base_blue, crimson, split_k * 0.85);
        // Jagged white crack spreading diagonally across sky
        let diag = (d.0 - d.1 * 0.55 + 0.05 * (d.1 * 28.0).sin() + 0.025 * (d.1 * 64.0).sin()).abs();
        let spread = mix(0.006, 0.042, split_k);
        let crack = ss(spread, 0.0, diag);
        let cloud = fbm(v(d.0 * 4.5 + split_k * 0.4 * d.0.signum(), d.1 * 6.0, self.u * 0.6), 2);
        col = col * (0.65 + 0.55 * cloud);
        col += v(4.5, 3.8, 3.5) * crack;
        col
    }
}

fn shot_16(c: &Ctx) -> Vec<u8> {
    let world = Set16 { u: c.u };
    let z = mix(1.9, 1.7, ss(0., 1., c.u));
    let cam = v(0., 1.50, z);
    let tgt = v(0., 1.52, 0.0);
    let lights = vec![Light {
        p: v(0., 1.75, -1.6),
        c: mixv(v(0.5, 0.7, 1.0), v(2.2, 0.25, 0.16), c.u) * 4.2,
        dir: v(0., -0.1, 1.).norm(),
        ci: -2.,
        co: -2.,
        soft: 12.,
        fog: 0.,
        skip: 0.05,
    }];
    let view = View {
        cam,
        tgt,
        fov: 42.,
        focus: z,
        dof: 0.006,
        amb: v(0.005, 0.004, 0.006),
        exposure: 1.0,
        tmax: 8.0,
        frame: c.f,
        lights,
        parts: vec![],
        ..View::default()
    };
    frame(&world, &view, c.w, c.h)
}

// ---------------------------------------------------------------------------
// SHOT 17: Recipe card on white enamel fridge door, "4 EGGS" underlined twice
// ---------------------------------------------------------------------------

struct Set17 {
    u: f32,
}

impl World for Set17 {
    fn map(&self, p: V) -> (f32, u8) {
        let mut best = (p.2.abs(), M_FRIDGE_WALL);
        // Cream recipe card in upper half
        let card = rbx(p - v(0., 0.04, 0.002), v(0.088, 0.115, 0.0015), 0.002);
        if card < best.0 {
            best = (card, M_CARD);
        }
        // Round red magnet near top center of card
        let mag = cyl(v(p.0, p.2 - 0.006, p.1 - 0.132), 0.015, 0.005) - 0.0015;
        if mag < best.0 {
            best = (mag, M_MAGNET);
        }
        best
    }

    fn mat(&self, p: V, _n: V, m: u8) -> Mat {
        match m {
            M_FRIDGE_WALL => Mat {
                a: v(0.72, 0.74, 0.76),
                ro: 0.24,
                sp: 0.08,
                e: v(0., 0., 0.),
                refl: 0.08,
            },
            M_MAGNET => Mat {
                a: v(0.68, 0.04, 0.04),
                ro: 0.22,
                sp: 0.08,
                e: v(0., 0., 0.),
                refl: 0.10,
            },
            M_CARD => {
                let x = p.0;
                let y = p.1 - 0.04;
                let mut col = v(0.55, 0.50, 0.42) * (0.94 + 0.06 * noise(p * 120.));
                let ink = v(0.02, 0.04, 0.16);
                // Small cake sketch above
                let cake = seg2((x, y), (-0.025, 0.038), (0.025, 0.038))
                    .min(seg2((x, y), (-0.025, 0.038), (-0.025, 0.062)))
                    .min(seg2((x, y), (0.025, 0.038), (0.025, 0.062)))
                    .min(seg2((x, y), (-0.025, 0.062), (0.025, 0.062)))
                    .min(seg2((x, y), (0.0, 0.062), (0.0, 0.075)));
                col = mixv(col, v(0.18, 0.20, 0.26), ss(0.0022, 0.0006, cake));
                // Three faint lines
                for ly in [0.018f32, 0.004, -0.058] {
                    let ld = seg2((x, y), (-0.062, ly), (0.058, ly));
                    col = mixv(col, v(0.45, 0.42, 0.38), ss(0.0014, 0.0004, ld) * 0.6);
                }
                // Large dark-blue "4 EGGS" underlined twice
                let td = text_d(x, y + 0.020, "4 EGGS", 0.020, 0.034);
                let u1 = seg2((x, y), (-0.066, -0.044), (0.066, -0.042));
                let u2 = seg2((x, y), (-0.064, -0.051), (0.068, -0.049));
                let k = ss(0.0032, 0.0008, td).max(ss(0.0026, 0.0007, u1.min(u2)));
                col = mixv(col, ink, k);
                // Crimson light crawling across card
                let crawl = ss(-0.14, 0.14, x - mix(-0.18, 0.14, self.u));
                Mat {
                    a: col,
                    ro: 0.72,
                    sp: 0.02,
                    e: v(0.02, 0.008, 0.006) * (1.0 - crawl),
                    refl: 0.,
                }
            }
            _ => Mat { a: v(0.5, 0.5, 0.5), ro: 0.5, sp: 0.04, e: v(0., 0., 0.), refl: 0. },
        }
    }

    fn bump(&self, p: V, m: u8) -> f32 {
        if m == M_FRIDGE_WALL {
            return 0.0003 * noise(v(p.0 * 90., p.1 * 90., 0.));
        }
        0.
    }
}

fn shot_17(c: &Ctx) -> Vec<u8> {
    let world = Set17 { u: c.u };
    let z = mix(0.68, 0.54, ss(0., 1., c.u));
    let cam = v(0.0, 0.02, z);
    let tgt = v(0.0, 0.02, 0.0);
    let lights = vec![
        Light {
            p: v(-0.45, 0.35, 0.55),
            c: v(1.0, 0.88, 0.74) * 0.55,
            dir: (tgt - v(-0.45, 0.35, 0.55)).norm(),
            ci: -2.,
            co: -2.,
            soft: 10.,
            fog: 0.,
            skip: 0.02,
        },
        Light {
            p: v(mix(-0.45, 0.25, c.u), 0.10, 0.40),
            c: v(2.2, 0.14, 0.09) * 0.22,
            dir: v(0., 0., -1.),
            ci: -2.,
            co: -2.,
            soft: 8.,
            fog: 0.,
            skip: 0.02,
        },
    ];
    let view = View {
        cam,
        tgt,
        fov: 36.,
        focus: z,
        dof: 0.005,
        amb: v(0.018, 0.016, 0.018),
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
// SHOT 19: Macro — dark hand tightens on phone; tear falls & splashes on wood
// ---------------------------------------------------------------------------

struct Set19 {
    hand: Group,
    phone_c: V,
    tear_p: Option<V>,
    wet_r: f32,
}

impl World for Set19 {
    fn map(&self, p: V) -> (f32, u8) {
        let mut best = (p.1, M_WOOD);
        // Phone upright in hand
        let ph = rbx(p - self.phone_c, v(0.036, 0.072, 0.005), 0.003);
        if ph < best.0 {
            best = (ph, M_PHONE_BODY);
        }
        if let Some(hd) = self.hand.map(p, best.0) {
            if hd.0 < best.0 {
                best = (hd.0, M_DARK_SIL);
            }
        }
        if let Some(tp) = self.tear_p {
            let td = ell(p - tp, v(0.003, 0.005, 0.003));
            if td < best.0 {
                best = (td, M_TEAR);
            }
        }
        // Background glowing window plane
        let win = p.2 + 0.9;
        if win < best.0 {
            best = (win, M_WINDOW_GLOW);
        }
        best
    }

    fn mat(&self, p: V, _n: V, m: u8) -> Mat {
        match m {
            M_WOOD => {
                let gr = 0.5 + 0.5 * (p.0 * 65. + noise(p * 24.) * 2.5).sin();
                let r = (p.0 * p.0 + (p.2 - 0.06).powi(2)).sqrt();
                let wet = if self.wet_r > 0. { ss(self.wet_r, self.wet_r * 0.55, r) } else { 0. };
                let col = mixv(v(0.24, 0.14, 0.07), v(0.35, 0.20, 0.10), gr) * mix(1.0, 0.42, wet);
                Mat { a: col, ro: mix(0.55, 0.08, wet), sp: 0.05, e: v(0., 0., 0.), refl: 0.30 * wet }
            }
            M_DARK_SIL => Mat {
                a: v(0.16, 0.073, 0.048),
                ro: 0.64,
                sp: 0.05,
                e: v(0.0, 0.0, 0.0),
                refl: 0.0,
            },
            M_PHONE_BODY => Mat {
                a: v(0.010, 0.008, 0.010),
                ro: 0.52,
                sp: 0.04,
                e: v(0.0, 0.0, 0.0),
                refl: 0.0,
            },
            M_TEAR => Mat {
                a: v(0.08, 0.10, 0.14),
                ro: 0.03,
                sp: 0.35,
                e: v(0.025, 0.018, 0.02),
                refl: 0.65,
            },
            M_WINDOW_GLOW => Mat {
                a: v(0., 0., 0.),
                ro: 1.,
                sp: 0.,
                e: v(1.35, 0.16, 0.11) * (0.65 + 0.35 * fbm(p * 2.5, 2)),
                refl: 0.,
            },
            _ => Mat { a: v(0.02, 0.02, 0.02), ro: 0.5, sp: 0.04, e: v(0., 0., 0.), refl: 0. },
        }
    }
}

fn shot_19(c: &Ctx) -> Vec<u8> {
    let ft = c.f as f32 / 24.0;
    let base_curl = [0.55f32, 0.65, 0.68, 0.70, 0.72];
    let mut curl = [0.0f32; 5];
    for i in 0..5 {
        curl[i] = base_curl[i] + 0.15 * ss(0.75 + 0.06 * i as f32, 1.35, c.t);
    }
    let phone_c = v(-0.02, 0.095, -0.02);
    let h = Hand {
        pos: v(0.03, 0.06, -0.02),
        f: v(-0.65, 0.45, 0.15).norm(),
        n: v(-0.2, 0.1, 0.97).norm(),
        curl,
        spread: 0.03,
        thumb: 0.75,
    };
    let mut caps = glove(&h, true);
    for (cap, _) in &mut caps {
        cap.ra *= 0.80;
        cap.rb *= 0.80;
    }
    let hand = Group::new(caps, 0.006);

    let tear_p = if ft >= 31.70 && ft < 31.90 {
        let k = (ft - 31.70) / 0.20;
        Some(v(0.0, mix(0.16, 0.005, k * k), 0.06))
    } else {
        None
    };
    let wet_r = if ft >= 31.90 {
        0.008 + 0.028 * eout(31.90, 32.60, ft)
    } else {
        0.0
    };

    let mut parts = Vec::new();
    if ft >= 31.90 && ft < 32.25 {
        let dt = ft - 31.90;
        for i in 0..8 {
            let a = i as f32 * (PI * 0.25);
            let r = 0.006 + dt * 0.09;
            let y = (dt * 0.18 - 0.55 * dt * dt).max(0.002);
            parts.push(Part {
                p: v(a.cos() * r, y, 0.06 + a.sin() * r),
                r: 0.0022,
                c: v(1.8, 0.85, 0.75) * (1. - ss(0.18, 0.35, dt)),
            });
        }
    }

    let world = Set19 { hand, phone_c, tear_p, wet_r };
    let cam = v(0.0, 0.055, 0.35);
    let tgt = v(0.0, 0.055, 0.0);
    let lights = vec![
        Light {
            p: v(0.0, 0.22, -0.55),
            c: v(1.8, 0.20, 0.14) * 0.85,
            dir: v(0.0, -0.2, 1.0).norm(),
            ci: -2.0,
            co: -2.0,
            soft: 10.0,
            fog: 0.0,
            skip: 0.02,
        },
        Light {
            p: v(0.20, 0.14, 0.30),
            c: v(0.45, 0.58, 0.85) * 0.065,
            dir: v(0.0, 0.0, -1.0),
            ci: -2.0,
            co: -2.0,
            soft: 10.0,
            fog: 0.0,
            skip: 0.01,
        },
    ];
    let view = View {
        cam,
        tgt,
        fov: 38.,
        focus: 0.35,
        dof: 0.012,
        amb: v(0.014, 0.010, 0.012),
        exposure: 1.0,
        tmax: 3.0,
        frame: c.f,
        lights,
        parts,
        ..View::default()
    };
    frame(&world, &view, c.w, c.h)
}

// ---------------------------------------------------------------------------
// SHOT 20: Continuous 1.2 m push past blurred hand into fridge: eggs + 4 rings
// ---------------------------------------------------------------------------

fn shot_20(c: &Ctx) -> Vec<u8> {
    let k = ss(0., 1., c.u);
    let cam = mixv(v(-0.18, 0.22, 1.38), v(0.05, 0.18, 0.38), k);
    let tgt = mixv(v(0.0, 0.10, 0.25), v(0.06, 0.0, 0.20), k);

    // Blurred dark hand holding phone at the left edge near start of push
    let h = Hand {
        pos: v(-0.26, 0.18, 1.15),
        f: v(0.4, 0.3, -0.85).norm(),
        n: v(0.2, 0.9, 0.3).norm(),
        curl: [0.6, 0.7, 0.7, 0.7, 0.7],
        spread: 0.03,
        thumb: 0.6,
    };
    let glove_grp = if c.u < 0.45 {
        Some(Group::new(glove(&h, true), 0.006))
    } else {
        None
    };

    let world = FridgeSet {
        door_ang: 1.50,
        glove_grp,
        vials: vec![],
        hidden_glow: 0.0,
        show_jar: false,
        frost_rings: true,
        kitchen_bg: false,
    };

    let lights = vec![Light {
        p: v(0., 0.32, 0.40),
        c: v(0.75, 0.88, 1.0) * 0.18,
        dir: v(0.1, -1., -0.3).norm(),
        ci: -2.,
        co: -2.,
        soft: 12.,
        fog: 0.,
        skip: 0.02,
    }];
    let view = View {
        cam,
        tgt,
        fov: 46.,
        focus: mix(0.95, 0.26, k),
        dof: mix(0.010, 0.005, k),
        amb: v(0.016, 0.020, 0.026),
        exposure: 1.0,
        tmax: 4.0,
        frame: c.f,
        lights,
        parts: vec![],
        ..View::default()
    };
    frame(&world, &view, c.w, c.h)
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
    fn shot_16_head_ray_hits_before_backdrop() {
        let world = Set16 { u: 0.5 };
        let (t, m) = march_test(&world, v(0.0, 1.62, 1.8), v(0.0, 0.0, -1.0), 8.0);
        assert!(t < 2.0, "expected shot 16 head hit before backdrop, got t={t}, m={m}");
        assert_eq!(m, M_DARK_SIL);
    }

    #[test]
    fn shot_20_fridge_ray_hits_before_backdrop() {
        let world = FridgeSet {
            door_ang: 1.50,
            glove_grp: None,
            vials: vec![],
            hidden_glow: 0.0,
            show_jar: false,
            frost_rings: true,
            kitchen_bg: false,
        };
        let (t, m) = march_test(&world, v(0.0, 0.15, 0.90), v(0.0, 0.0, -1.0), 4.0);
        assert!(t < 1.5, "expected shot 20 fridge hit before backdrop, got t={t}, m={m}");
        assert_eq!(m, M_FRIDGE_WALL);
    }

    #[test]
    fn shot_05_and_21_share_start_state() {
        assert_eq!(shot_21_palm(0.0), S05_S21_PALM_START);
        assert_eq!(shot_05_cam(0.0), S05_S21_CAM_START);
        let (cam0, tgt0) = shot_21_cam(0.0, 0.0);
        assert_eq!(cam0, S05_S21_CAM_START);
        assert_eq!(tgt0, S05_S21_TGT_START);

        let (f0, n0) = s05_s21_hand_axes(0.0);
        assert!((f0 - v(0.0, -0.15, -0.99).norm()).len() < 1e-6);
        assert!((n0 - v(0.0, -0.98, 0.15).norm()).len() < 1e-6);

        let l05 = s05_s21_lights(S05_S21_PALM_START, 0.0, S05_S21_RED_LEAK_START);
        let (l21, amb21) = shot_21_lights(S05_S21_PALM_START, 0.0, 0.0);
        assert_eq!(l21.len(), 2);
        assert_eq!(l05.len(), 2);
        for i in 0..2 {
            assert!((l21[i].p - l05[i].p).len() < 1e-6, "light {i} position mismatch");
            assert!((l21[i].c - l05[i].c).len() < 1e-6, "light {i} color mismatch");
            assert!((l21[i].dir - l05[i].dir).len() < 1e-6, "light {i} dir mismatch");
            assert_eq!(l21[i].soft, l05[i].soft);
            assert_eq!(l21[i].skip, l05[i].skip);
        }
        assert!((amb21 - S05_S21_AMB_START).len() < 1e-6);

        // Final framing stays on the existing shot 21 curve.
        let (cam_fin, tgt_fin) = shot_21_cam(1.0, 1.0);
        let hp_fin = shot_21_palm(1.0);
        assert!((cam_fin.1 - 0.26).abs() < 1e-6);
        assert!((tgt_fin - (hp_fin + v(0.0, 0.022, -0.048))).len() < 1e-6);
    }

    #[test]
    fn shot_21_vials_closed_halfway_and_final() {
        let at_u = |u: f32| {
            let open = ss(0.38, 0.72, u);
            let rot_ang = open * PI;
            let hp = shot_21_palm(open);
            let (f_dir, n_raw) = s05_s21_hand_axes(open);
            let n_palm = (n_raw - f_dir * n_raw.dot(f_dir)).norm();
            (hp, open, n_palm, shot_21_vials(hp, open, rot_ang))
        };

        // Rigidly present at every frame 845..893 (exclusive)
        let mut prev_mids: Option<[V; 4]> = None;
        for f in 845..893 {
            let u = (f - 845) as f32 / (893 - 845) as f32;
            let (hp, _open, n_palm, vials) = at_u(u);
            assert_eq!(vials.len(), 4, "expected 4 vials at frame {f}");
            let mut mids = [v(0.0, 0.0, 0.0); 4];
            for (i, &(a, b)) in vials.iter().enumerate() {
                let axis_y = (b - a).norm().1.abs();
                let bottom = a.1.min(b.1) - 0.0008 * axis_y
                    - 0.0074 * (1.0 - axis_y * axis_y).max(0.0).sqrt();
                assert!(bottom >= 0.004, "vial {i} clips shelf at frame {f}");
                assert!(((b - a).len() - 0.030).abs() < 1e-5, "length mismatch at frame {f} vial {i}");
                let mid = (a + b) * 0.5;
                let perp = v(mid.0 - hp.0, mid.1 - hp.1, 0.0);
                assert!((perp.len() - 0.022).abs() < 1e-5, "offset mismatch at frame {f} vial {i}");
                assert!(perp.norm().dot(n_palm) > 0.98, "palm alignment mismatch at frame {f} vial {i}");
                mids[i] = mid;
            }
            for i in 0..3 {
                assert!(((mids[i + 1] - mids[i]).len() - 0.016).abs() < 1e-5, "spacing mismatch at frame {f} pair {i}");
                let da = (vials[i + 1].0 - vials[i].0).len();
                let db = (vials[i + 1].1 - vials[i].1).len();
                assert!(da >= 0.0149, "end a distance {da} < 0.0149 at frame {f} pair {i}");
                assert!(db >= 0.0149, "end b distance {db} < 0.0149 at frame {f} pair {i}");
            }
            if let Some(pm) = prev_mids {
                for i in 0..4 {
                    let disp = (mids[i] - pm[i]).len();
                    assert!(disp < 0.009, "midpoint displacement {disp} >= 0.009 at frame {f} vial {i}");
                }
            }
            prev_mids = Some(mids);
        }

        // Closed: all 4 rigidly present
        let (_, open_closed, _, vials_closed) = at_u(0.0);
        assert_eq!(open_closed, 0.0);
        assert_eq!(vials_closed.len(), 4);

        // Halfway (u=0.55 => open=0.50): all 4 rigidly present
        let (_, open_mid, _, vials_mid) = at_u(0.55);
        assert!((open_mid - 0.5).abs() < 1e-5, "expected open=0.5 at u=0.55, got {open_mid}");
        assert_eq!(vials_mid.len(), 4);

        // Just past reveal (u=0.60 => open > 0.55): 4 vials rotated with palm, 0.016 spacing
        let (hp_rev, open_rev, _, vials_rev) = at_u(0.60);
        assert!(open_rev > 0.55 && open_rev < 1.0);
        assert_eq!(vials_rev.len(), 4);
        for i in 0..3 {
            let c0 = (vials_rev[i].0 + vials_rev[i].1) * 0.5;
            let c1 = (vials_rev[i + 1].0 + vials_rev[i + 1].1) * 0.5;
            assert!(((c1 - c0).len() - 0.016).abs() < 1e-5);
        }
        assert!((vials_rev[0].0.0 - (hp_rev.0 - 0.015)).abs() > 1e-4, "expected rotated offset");

        // Final full open (u=1.0 => open=1.0): 4 vials with outer two tilted in palm plane
        let (hp_fin, open_fin, _, vials_fin) = at_u(1.0);
        assert!((open_fin - 1.0).abs() < 1e-6);
        assert_eq!(vials_fin.len(), 4);
        for (i, &(a, b)) in vials_fin.iter().enumerate() {
            let z = hp_fin.2 - 0.024 - i as f32 * 0.016;
            let dz = shot_21_vial_dz(i);
            let half_x = (0.015_f32.powi(2) - dz * dz).sqrt();
            let y = hp_fin.1 + 0.022;
            assert!((a - v(hp_fin.0 - half_x, y, z + dz)).len() < 1e-5);
            assert!((b - v(hp_fin.0 + half_x, y, z - dz)).len() < 1e-5);
            assert!(((b - a).len() - 0.030).abs() < 1e-5);
            let mid = (a + b) * 0.5;
            assert!((mid - v(hp_fin.0, y, z)).len() < 1e-5);
        }
        for i in 0..3 {
            let c0 = (vials_fin[i].0 + vials_fin[i].1) * 0.5;
            let c1 = (vials_fin[i + 1].0 + vials_fin[i + 1].1) * 0.5;
            assert!(((c1 - c0).len() - 0.016).abs() < 1e-5);
        }
    }

    #[test]
    fn shot_21_closed_concealment() {
        let (wd, ht) = (54usize, 96usize);
        let frames = [845i32, 854, 863, 866, 888];
        for &f in &frames {
            let u = (f - 845) as f32 / (893 - 845) as f32;
            let t = (f - 845) as f32 / 24.0;
            let c = Ctx { f, shot: 21, u, t, w: wd, h: ht };
            let (mut world, view) = shot_21_scene(&c);

            let fwd = (view.tgt - view.cam).norm();
            let r0 = fwd.cross(v(0., 1., 0.)).norm();
            let u0 = r0.cross(fwd);
            let (sn, cs) = view.roll.to_radians().sin_cos();
            let r = r0 * cs + u0 * sn;
            let up = u0 * cs - r0 * sn;
            let th = (view.fov.to_radians() * 0.5).tan();
            let asp = wd as f32 / ht as f32;

            let mut vial_hits = 0usize;
            let mut tube_hits = 0usize;
            let mut cap_hits = 0usize;
            let mut false_pos = 0usize;

            for y in 0..ht {
                for x in 0..wd {
                    let sx = ((x as f32 + 0.5) / wd as f32 * 2. - 1.) * th * asp;
                    let sy = (1. - (y as f32 + 0.5) / ht as f32 * 2.) * th;
                    let rd = (fwd + r * sx + up * sy).norm();
                    let (hit_t, m) = march_test(&world, view.cam, rd, view.tmax);
                    if hit_t >= view.tmax {
                        continue;
                    }
                    let p = view.cam + rd * hit_t;
                    let mut candidate = false;
                    for &(a, b) in &world.vials {
                        let (vd, vm) = vial_sdf(p, a, b);
                        if vd < 0.0015 && vm == m {
                            candidate = true;
                            break;
                        }
                    }
                    if candidate {
                        let saved = std::mem::take(&mut world.vials);
                        let (t_no, m_no) = march_test(&world, view.cam, rd, view.tmax);
                        world.vials = saved;
                        if hit_t < t_no - 0.0001 || m != m_no {
                            vial_hits += 1;
                            if m == VIAL {
                                tube_hits += 1;
                            } else if m == SILVER {
                                cap_hits += 1;
                            }
                        } else {
                            false_pos += 1;
                        }
                    }
                }
            }

            println!(
                "frame={f} u={u:.4} vial_hits={vial_hits} (tube={tube_hits}, cap={cap_hits}) silver_false_pos={false_pos}"
            );
            if f == 845 || f == 854 || f == 863 {
                assert_eq!(
                    vial_hits, 0,
                    "expected no direct vial hits while closed at frame {f}, got {vial_hits} (tube={tube_hits}, cap={cap_hits})"
                );
            } else if f == 888 {
                assert!(
                    vial_hits > 0,
                    "expected visible vials at frame {f}, got 0"
                );
            }
        }
    }
}
