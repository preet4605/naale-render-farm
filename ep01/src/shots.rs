//! Shot list and look-development test frames 9000-9007.
use crate::antman::*;
use crate::engine::*;
use crate::m::*;

pub const FLOOR: u8 = 1;

pub enum Kind {
    Look(i32),
}

struct LookWorld {
    man: Option<Man>,
    glove_grp: Option<Group>,
    vials: Vec<(V, V)>,
    black_sil: bool,
    show_floor: bool,
}

impl World for LookWorld {
    fn map(&self, p: V) -> (f32, u8) {
        let mut best = if self.show_floor {
            (p.1, FLOOR)
        } else {
            (1e9, FLOOR)
        };
        if let Some(m) = &self.man {
            let d = m.map(p);
            if d.0 < best.0 {
                best = d;
            }
        }
        if let Some(g) = &self.glove_grp {
            if let Some(d) = g.map(p, best.0) {
                if d.0 < best.0 {
                    best = d;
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
        if m == FLOOR {
            let a = if self.black_sil {
                v(0.55, 0.55, 0.58)
            } else {
                v(0.05, 0.05, 0.05)
            };
            return Mat {
                a,
                ro: 0.5,
                sp: 0.04,
                e: if self.black_sil {
                    v(0.45, 0.45, 0.48)
                } else {
                    v(0., 0., 0.)
                },
                refl: 0.,
            };
        }
        if let Some(man) = &self.man {
            return man.mat(p, n, m);
        }
        // Glove-only insert shot (9007)
        suit_mat(p, m, 1., 1.)
    }

    fn bump(&self, p: V, m: u8) -> f32 {
        if m == FLOOR {
            return 0.;
        }
        if let Some(man) = &self.man {
            return man.bump(p, m);
        }
        suit_bump(p, m)
    }

    fn sky(&self, _d: V) -> V {
        if self.black_sil {
            v(0.55, 0.55, 0.58)
        } else {
            v(0.012, 0.014, 0.020)
        }
    }
}

fn look_lights(tgt: V, scale: f32) -> Vec<Light> {
    let key_p = tgt + v(2.2, 2.6, 2.4) * scale;
    let rim_p = tgt + v(-2.0, 2.2, -2.2) * scale;
    let fill_p = tgt + v(-2.4, 1.2, 2.0) * scale;
    let s2 = scale * scale;
    vec![
        Light {
            p: key_p,
            c: v(1.0, 0.96, 0.90) * (9.0 * s2),
            dir: (tgt - key_p).norm(),
            ci: -2.,
            co: -2.,
            soft: 12.,
            fog: 0.,
            skip: 0.05,
        },
        Light {
            p: rim_p,
            c: v(0.5, 0.7, 1.0) * (10.0 * s2),
            dir: (tgt - rim_p).norm(),
            ci: -2.,
            co: -2.,
            soft: 10.,
            fog: 0.,
            skip: 0.05,
        },
        Light {
            p: fill_p,
            c: v(0.85, 0.90, 1.0) * (1.6 * s2),
            dir: (tgt - fill_p).norm(),
            ci: -2.,
            co: -2.,
            soft: 8.,
            fog: 0.,
            skip: 0.05,
        },
    ]
}

/// first frame, end frame (exclusive), set, shot number
pub const SHOTS: [(i32, i32, u8, i32); 57] = [
    (0, 31, b'A', 1),
    (31, 62, b'A', 2),
    (62, 96, b'A', 3),
    (96, 134, b'D', 4),
    (134, 178, b'D', 5),
    (178, 192, b'A', 6),
    (192, 230, b'B', 7),
    (230, 283, b'C', 8),
    (283, 336, b'C', 9),
    (336, 374, b'B', 10),
    (374, 408, b'C', 11),
    (408, 451, b'B', 12),
    (451, 499, b'B', 13),
    (499, 542, b'D', 14),
    (542, 598, b'B', 15),
    (598, 641, b'D', 16),
    (641, 686, b'D', 17),
    (686, 734, b'B', 18),
    (734, 787, b'D', 19),
    (787, 845, b'D', 20),
    (845, 893, b'D', 21),
    (893, 936, b'C', 22),
    (936, 984, b'C', 23),
    (984, 1030, b'C', 24),
    (1030, 1082, b'C', 25),
    (1082, 1133, b'B', 26),
    (1133, 1181, b'B', 27),
    (1181, 1224, b'B', 28),
    (1224, 1267, b'B', 29),
    (1267, 1310, b'C', 30),
    (1310, 1339, b'B', 31),
    (1339, 1358, b'E', 32),
    (1358, 1392, b'E', 33),
    (1392, 1435, b'A', 34),
    (1435, 1478, b'A', 35),
    (1478, 1526, b'E', 36),
    (1526, 1570, b'E', 37),
    (1570, 1608, b'E', 38),
    (1608, 1656, b'F', 39),
    (1656, 1759, b'F', 40),
    (1759, 1889, b'F', 41),
    (1889, 1973, b'F', 42),
    (1973, 2074, b'C', 43),
    (2074, 2208, b'C', 44),
    (2208, 2285, b'F', 45),
    (2285, 2376, b'C', 46),
    (2376, 2453, b'F', 47),
    (2453, 2532, b'F', 48),
    (2532, 2657, b'F', 49),
    (2657, 2686, b'F', 50),
    (2686, 2724, b'F', 51),
    (2724, 2774, b'F', 52),
    (2774, 2827, b'F', 53),
    (2827, 2870, b'F', 54),
    (2870, 2914, b'F', 55),
    (2914, 2938, b'F', 56),
    (2938, 2976, b'T', 57),
];

pub fn render_frame(f: i32, w: usize, h: usize) -> Vec<u8> {
    if f >= 9000 { return look_frame(f, w, h); }
    let Some(&(a, b, set, shot)) = SHOTS.iter().find(|s| f >= s.0 && f < s.1) else { return vec![0u8; w * h * 3]; };
    let u = (f - a) as f32 / (b - a) as f32; // 0..1 inside the shot
    let t = (f - a) as f32 / 24.0;           // seconds since the cut
    let c = Ctx { f, shot, u, t, w, h };
    match set {
        b'A' => crate::set_a::render(&c), b'B' => crate::set_b::render(&c), b'C' => crate::set_c::render(&c),
        b'D' => crate::set_d::render(&c), b'E' => crate::set_e::render(&c), b'F' => crate::set_f::render(&c),
        _ => vec![0u8; w * h * 3],
    }
}

#[derive(Clone, Copy)]
pub struct Ctx { pub f: i32, pub shot: i32, pub u: f32, pub t: f32, pub w: usize, pub h: usize }

pub fn look_frame(f: i32, w: usize, h: usize) -> Vec<u8> {
    if !(9000..=9007).contains(&f) {
        return vec![0u8; w * h * 3];
    }

    let pose = stand(v(0., 0., 0.), v(0., 0., 1.));

    let (world, view) = match f {
        9000 => {
            let man = Man::new(&pose);
            let tgt = v(0., 0.95, 0.);
            (
                LookWorld {
                    man: Some(man),
                    glove_grp: None,
                    vials: vec![],
                    black_sil: false,
                    show_floor: true,
                },
                View {
                    cam: v(0., 1.05, 3.6),
                    tgt,
                    fov: 36.,
                    focus: 3.6,
                    dof: 0.,
                    amb: v(0.025, 0.028, 0.035),
                    exposure: 1.0,
                    fade: 0.,
                    tmax: 16.,
                    frame: f,
                    lights: look_lights(v(0., 0., 0.), 1.0),
                    parts: vec![],
                    ..View::default()
                },
            )
        }
        9001 => {
            // His right side (facing +z, his right is -x)
            let man = Man::new(&pose);
            (
                LookWorld {
                    man: Some(man),
                    glove_grp: None,
                    vials: vec![],
                    black_sil: false,
                    show_floor: true,
                },
                View {
                    cam: v(-3.6, 1.05, 0.),
                    tgt: v(0., 0.95, 0.),
                    fov: 36.,
                    focus: 3.6,
                    dof: 0.,
                    amb: v(0.025, 0.028, 0.035),
                    exposure: 1.0,
                    tmax: 16.,
                    frame: f,
                    lights: look_lights(v(0., 0., 0.), 1.0),
                    ..View::default()
                },
            )
        }
        9002 => {
            let man = Man::new(&pose);
            (
                LookWorld {
                    man: Some(man),
                    glove_grp: None,
                    vials: vec![],
                    black_sil: false,
                    show_floor: true,
                },
                View {
                    cam: v(0., 1.05, -3.6),
                    tgt: v(0., 0.95, 0.),
                    fov: 36.,
                    focus: 3.6,
                    dof: 0.,
                    amb: v(0.025, 0.028, 0.035),
                    exposure: 1.0,
                    tmax: 16.,
                    frame: f,
                    lights: look_lights(v(0., 0., 0.), 1.0),
                    ..View::default()
                },
            )
        }
        9003 | 9004 => {
            let mut man = Man::new(&pose);
            if f == 9004 {
                man.crack = 1.0;
                man.scorch = 0.7;
            }
            let tgt = pose.head + v(0., 0.015, 0.0);
            let cam_dir = v(-0.34, 0.12, 0.93).norm();
            (
                LookWorld {
                    man: Some(man),
                    glove_grp: None,
                    vials: vec![],
                    black_sil: false,
                    show_floor: true,
                },
                View {
                    cam: tgt + cam_dir * 0.62,
                    tgt,
                    fov: 34.,
                    focus: 0.62,
                    dof: 0.,
                    amb: v(0.028, 0.030, 0.038),
                    exposure: 1.0,
                    tmax: 10.,
                    frame: f,
                    lights: look_lights(tgt, 0.45),
                    ..View::default()
                },
            )
        }
        9005 => {
            let mut man = Man::new(&pose);
            man.all_black = true;
            (
                LookWorld {
                    man: Some(man),
                    glove_grp: None,
                    vials: vec![],
                    black_sil: true,
                    show_floor: true,
                },
                View {
                    cam: v(0., 1.05, 3.6),
                    tgt: v(0., 0.95, 0.),
                    fov: 36.,
                    focus: 3.6,
                    dof: 0.,
                    amb: v(0., 0., 0.),
                    exposure: 1.0,
                    tmax: 16.,
                    frame: f,
                    lights: vec![],
                    ..View::default()
                },
            )
        }
        9006 => {
            let man = Man::new(&pose);
            let tgt = pose.pelvis + v(0., 0., 0.14);
            let cam = tgt + v(-0.08, 0.04, 0.31).norm() * 0.32;
            (
                LookWorld {
                    man: Some(man),
                    glove_grp: None,
                    vials: vec![],
                    black_sil: false,
                    show_floor: true,
                },
                View {
                    cam,
                    tgt,
                    fov: 34.,
                    focus: 0.32,
                    dof: 0.,
                    amb: v(0.025, 0.028, 0.035),
                    exposure: 1.0,
                    tmax: 10.,
                    frame: f,
                    lights: look_lights(tgt, 0.35),
                    ..View::default()
                },
            )
        }
        9007 => {
            // Glove alone, open palm up, four VIAL capsules lying on it
            let h = Hand {
                pos: v(0., 0.06, -0.04),
                f: v(0., 0., 1.),
                n: v(0., 1., 0.),
                curl: [0.12, 0.14, 0.16, 0.18, 0.22],
                spread: 0.05,
                thumb: 0.25,
            };
            let caps = glove(&h, true);
            let g = Group::new(caps, 0.007);
            let vials = vec![
                (v(-0.020, 0.085, -0.008), v(0.010, 0.085, -0.008)),
                (v(-0.017, 0.085, 0.011), v(0.013, 0.085, 0.011)),
                (v(-0.021, 0.085, 0.030), v(0.009, 0.085, 0.030)),
                (v(-0.016, 0.085, 0.049), v(0.014, 0.085, 0.049)),
            ];
            let tgt = v(-0.004, 0.078, 0.032);
            (
                LookWorld {
                    man: None,
                    glove_grp: Some(g),
                    vials,
                    black_sil: false,
                    show_floor: false,
                },
                View {
                    cam: tgt + v(-0.14, 0.25, 0.25),
                    tgt,
                    fov: 38.,
                    focus: 0.36,
                    dof: 0.,
                    amb: v(0.025, 0.028, 0.035),
                    exposure: 1.0,
                    tmax: 10.,
                    frame: f,
                    lights: look_lights(tgt, 0.35),
                    ..View::default()
                },
            )
        }
        _ => unreachable!(),
    };

    frame(&world, &view, w, h)
}
