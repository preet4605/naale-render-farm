//! Glowing floor cracks that race forward with branches, tilted stone slabs, dust and an amber light.
//! `{"kind": "cracks", "t0": 0.0, "from": [0,0,-5], "to": [0.9,0,-15.5], "speed": 14, "width": 0.09, "branches": 7, "glow": "#ff6a1c", "heat": 1, "stop_z": -1.5, "seed": 303}`
use super::{within, Extra, Now};
use crate::json::*;
use crate::mats::Mats;
use crate::solid::*;
use crate::stage::Stage;
use reelcore::{m::*, scene::*};
use std::sync::Arc;

struct Seg {
    a: V,
    b: V,
    dist: f32,
    len: f32,
    w: f32,
    has_glow: bool,
}

struct Slab {
    p: V,
    dist: f32,
    size: V,
    yaw: f32,
    tilt_deg: f32,
    sgn: f32,
}

struct Cracks {
    t0: f32,
    speed: f32,
    main: Vec<Seg>,
    branches: Vec<Vec<Seg>>,
    slabs: Vec<Slab>,
    dark: u8,
    slab_mat: u8,
    glow_mats: [u8; 3],
    glow_col: V,
    heat: f32,
    stop_z: Option<f32>,
    total_len: f32,
    seed: i32,
}

fn seg_prim(a: V, b: V, w: f32, h: f32, y_top: f32) -> Prim {
    let d = b - a;
    let len = (d.0 * d.0 + d.2 * d.2).sqrt().max(1e-4);
    let y_center = y_top - h * 0.5;
    let mid = v((a.0 + b.0) * 0.5, y_center, (a.2 + b.2) * 0.5);
    let yaw = d.0.atan2(d.2).to_degrees();
    let mut pr = Prim::new(S::Box(v(w * 0.5, h * 0.5, len * 0.52), h * 0.2), mid);
    pr.r = turned(v(0., yaw, 0.));
    pr
}

fn push_grouped(st: &mut Stage, prims: Vec<Prim>, mat: u8, added: &mut usize, max_solids: usize) {
    for chunk in prims.chunks(8) {
        if *added >= max_solids {
            break;
        }
        st.solids.push(Solid::new(chunk.to_vec(), mat));
        *added += 1;
    }
}

pub fn read(n: &N, ms: &mut Mats, point: &dyn Fn(&N) -> V) -> Arc<dyn Extra> {
    n.only(&["kind", "t0", "from", "to", "speed", "width", "branches", "glow", "heat", "stop_z", "seed"]);
    let t0 = within(n, "t0", 0., -10., 30.);
    let from = if n.has("from") { point(&n.get("from")) } else { v(0., 0., -5.) };
    let to = if n.has("to") { point(&n.get("to")) } else { v(0.9, 0., -15.5) };
    let from = v(from.0, 0., from.2);
    let to = v(to.0, 0., to.2);
    let speed = within(n, "speed", 14., 1., 60.);
    let width = within(n, "width", 0.09, 0.02, 0.4);
    let n_branches = within(n, "branches", 7., 0., 16.) as i32;
    let glow_col = if n.has("glow") { color(&n.get("glow")) } else { color_word("#ff6a1c").unwrap() };
    let heat = within(n, "heat", 1., 0., 2.);
    let stop_z = if n.has("stop_z") { Some(n.f("stop_z", 1e9)) } else { None };
    let seed = within(n, "seed", 303., -1e6, 1e6) as i32;

    let dark = ms.quick("stone", "#07080a");
    let slab_mat = ms.quick("stone", "#2a2d33");
    let mut glow_mats = [0u8; 3];
    for (idx, level) in [1.0f32, 0.60, 0.30].iter().enumerate() {
        let mut d = ms.def("glow", Some(glow_col), None);
        d.glow = 2.2 * heat * level;
        glow_mats[idx] = ms.add(d);
    }

    let axis = to - from;
    let total_dist_straight = axis.len().max(0.1);
    let dir = axis * (1. / total_dist_straight);
    let side = v(-dir.2, 0., dir.0);

    // Main line: 34 pieces with uneven lengths
    let n_main = 34usize;
    let mut weights = Vec::with_capacity(n_main);
    let mut w_sum = 0f32;
    for i in 0..n_main {
        let wt = 0.5 + hash(i as i32, 1, seed);
        weights.push(wt);
        w_sum += wt;
    }

    let mut fracs = Vec::with_capacity(n_main + 1);
    fracs.push(0f32);
    let mut wf = 0f32;
    for wt in &weights {
        wf += wt / w_sum;
        fracs.push(wf);
    }
    fracs[n_main] = 1.0;

    let mut pts = Vec::with_capacity(n_main + 1);
    pts.push(from);
    for i in 1..n_main {
        let f = fracs[i];
        let h2 = hash(i as i32, 2, seed);
        let n_val = noise(v(f * 3.0, seed as f32 * 0.37, 0.0));
        let off = (0.34 * (2. * n_val - 1.) + 0.09 * (2. * h2 - 1.)) * ss(0., 0.06, f) * ss(1., 0.96, f);
        let mut p = mixv(from, to, f) + side * off;
        if let Some(sz) = stop_z {
            p.2 = p.2.min(sz - 0.05);
        }
        pts.push(p);
    }
    let mut end_p = to;
    if let Some(sz) = stop_z {
        end_p.2 = end_p.2.min(sz - 0.05);
    }
    pts.push(end_p);

    let mut main = Vec::with_capacity(n_main);
    let mut acc = 0f32;
    for i in 0..n_main {
        let a = pts[i];
        let b = pts[i + 1];
        let l = (b - a).len().max(0.01);
        let f = fracs[i];
        let h3 = hash(i as i32, 3, seed);
        let h4 = hash(i as i32, 4, seed);
        let seg_w = width * (0.5 + 1.1 * h3) * mix(1.25, 0.7, f);
        main.push(Seg { a, b, dist: acc, len: l, w: seg_w, has_glow: h4 >= 0.22 });
        acc += l;
    }

    // 22 broken stone slabs along both edges at random distances
    let mut slabs = Vec::with_capacity(22);
    for i in 0..22 {
        let h = |k: i32| hash(i + 200, k, seed + 57);
        let target_d = (0.04 + 0.92 * h(1)) * acc;
        let seg = main.iter().find(|s| target_d >= s.dist && target_d <= s.dist + s.len).unwrap_or(&main[main.len() - 1]);
        let sf = ((target_d - seg.dist) / seg.len).clamp(0., 1.);
        let sdir = (seg.b - seg.a).norm();
        let sside = v(-sdir.2, 0., sdir.0);
        let sgn = if h(2) > 0.5 { 1. } else { -1. };
        let slab_l = 0.14 + 0.28 * h(3);
        let slab_w = slab_l * 0.6;
        let slab_h = 0.045;
        let offset = 0.5 * seg.w + 0.3 * slab_w;
        let cp = mixv(seg.a, seg.b, sf) + sside * (sgn * offset);
        if stop_z.map_or(true, |sz| cp.2 <= sz - 0.10) {
            let yaw = sdir.0.atan2(sdir.2).to_degrees() + (h(4) - 0.5) * 28.;
            let tilt_deg = 8. + 18. * h(5);
            slabs.push(Slab {
                p: v(cp.0, slab_h * 0.5, cp.2),
                dist: target_d,
                size: v(slab_w * 0.5, slab_h * 0.5, slab_l * 0.5),
                yaw,
                tilt_deg,
                sgn,
            });
        }
    }
    slabs.sort_by(|a, b| a.dist.total_cmp(&b.dist));

    // Branches: 4..6 pieces each, angle 20..65°, tapering 0.55..0.12 of main width, glow on first half only
    let mut branches = Vec::new();
    for bi in 0..n_branches {
        let h = |k: i32| hash(bi * 13 + 7, k, seed + 101);
        let seg_idx = (2 + ((bi * 7 + (h(8) * 5.) as i32) as usize % (n_main - 4))).min(n_main - 1);
        let base = &main[seg_idx];
        let start = mixv(base.a, base.b, 0.2 + 0.6 * h(1));
        let start_dist = base.dist + base.len * 0.5;
        let sgn = if bi % 2 == 0 { 1. } else { -1. };
        let ang = (20. + 45. * h(2)).to_radians() * sgn;
        let (sa, ca) = ang.sin_cos();
        let mut bdir = (dir * ca + side * sa).norm();
        let n_seg = 4 + ((h(3) * 3.) as usize).min(2);
        let br_len = 0.7 + 1.4 * h(4);
        let step_len = br_len / n_seg as f32;
        let mut cur = start;
        let mut d_acc = start_dist;
        let mut b_segs = Vec::with_capacity(n_seg);
        let half = n_seg / 2;
        for si in 0..n_seg {
            let jitter = (h(10 + si as i32) - 0.5) * 0.45;
            let (sj, cj) = jitter.sin_cos();
            let sdir = (bdir * cj + v(-bdir.2, 0., bdir.0) * sj).norm();
            let nxt = cur + sdir * step_len;
            if let Some(sz) = stop_z {
                if nxt.2 > sz - 0.05 {
                    break;
                }
            }
            let frac_b = if n_seg > 1 { si as f32 / (n_seg - 1) as f32 } else { 0. };
            let w_b = base.w * mix(0.55, 0.12, frac_b);
            b_segs.push(Seg { a: cur, b: nxt, dist: d_acc, len: step_len, w: w_b, has_glow: si < half });
            cur = nxt;
            bdir = sdir;
            d_acc += step_len;
        }
        if !b_segs.is_empty() {
            branches.push(b_segs);
        }
    }

    Arc::new(Cracks { t0, speed, main, branches, slabs, dark, slab_mat, glow_mats, glow_col, heat, stop_z, total_len: acc, seed })
}

impl Extra for Cracks {
    fn draw(&self, st: &mut Stage, now: &Now) {
        let u = now.t - self.t0;
        if u < 0. {
            return;
        }
        let front = self.speed * u;
        let mut added = 0usize;
        let max_solids = 70usize;

        let pick_glow_idx = |age: f32| -> usize {
            if age < 0.45 {
                0
            } else if age < 1.2 {
                1
            } else {
                2
            }
        };

        let mut front_pos = self.main[0].a;
        let mut main_dark = Vec::new();
        let mut main_glow: [Vec<Prim>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        for seg in &self.main {
            if seg.dist >= front {
                break;
            }
            let frac = ((front - seg.dist) / seg.len).clamp(0., 1.);
            let b_cur = mixv(seg.a, seg.b, frac);
            front_pos = b_cur;
            main_dark.push(seg_prim(seg.a, b_cur, seg.w, 0.010, 0.010));
            if seg.has_glow {
                let age = (front - seg.dist) / self.speed;
                main_glow[pick_glow_idx(age)].push(seg_prim(seg.a, b_cur, seg.w * 0.18, 0.006, 0.012));
            }
        }
        push_grouped(st, main_dark, self.dark, &mut added, max_solids);
        for (gi, gprims) in main_glow.into_iter().enumerate() {
            if !gprims.is_empty() {
                push_grouped(st, gprims, self.glow_mats[gi], &mut added, max_solids);
            }
        }

        // Slabs rise from flat over 0.14 s as front passes, grouped by 8
        let mut slab_prims = Vec::new();
        for slab in &self.slabs {
            if slab.dist >= front {
                continue;
            }
            let rise = ss(0., 0.14, (front - slab.dist) / self.speed);
            let tilt = slab.tilt_deg * rise;
            // With sdir along +z, sside is (-1, 0, 0): sgn=+1 is at -x (crack edge is +x), so tilt +z raises +x
            let roll = if slab.sgn > 0. { tilt } else { -tilt };
            let lift = slab.size.0 * tilt.to_radians().sin().max(0.);
            let mut pr = Prim::new(S::Box(slab.size, 0.006), v(slab.p.0, slab.p.1 + lift * 0.5, slab.p.2));
            pr.r = turned(v(0., slab.yaw, roll));
            slab_prims.push(pr);
        }
        push_grouped(st, slab_prims, self.slab_mat, &mut added, max_solids);

        // Branches
        for br in &self.branches {
            let mut dark_prims = Vec::new();
            let mut glow_prims = Vec::new();
            let mut newest_age = 10f32;
            for seg in br {
                if seg.dist >= front {
                    break;
                }
                let frac = ((front - seg.dist) / seg.len).clamp(0., 1.);
                let b_cur = mixv(seg.a, seg.b, frac);
                dark_prims.push(seg_prim(seg.a, b_cur, seg.w, 0.010, 0.010));
                if seg.has_glow {
                    glow_prims.push(seg_prim(seg.a, b_cur, seg.w * 0.18, 0.006, 0.012));
                    newest_age = newest_age.min((front - seg.dist) / self.speed);
                }
            }
            if !dark_prims.is_empty() {
                push_grouped(st, dark_prims, self.dark, &mut added, max_solids);
            }
            if !glow_prims.is_empty() {
                push_grouped(st, glow_prims, self.glow_mats[pick_glow_idx(newest_age)], &mut added, max_solids);
            }
        }

        // Dust at moving front
        if front < self.total_len + 0.5 && self.stop_z.map_or(true, |sz| front_pos.2 <= sz) {
            for i in 0..7 {
                let h = |k: i32| hash(i, k, self.seed + 311);
                let p = front_pos + v((h(1) - 0.5) * 0.45, 0.06 + 0.22 * h(2), (h(3) - 0.5) * 0.45);
                st.f.parts.push(Part {
                    p,
                    r: (0.09 + 0.14 * h(4)) * 1.8,
                    c: v(0.28, 0.24, 0.21) * (0.16 * now.dim),
                });
            }
        }

        if st.f.lights.len() < 15 {
            let fade = if front > self.total_len { 0.45 } else { 1.0 };
            let lp = v(front_pos.0, 0.25, front_pos.2);
            st.f.lights.push(Light {
                p: lp,
                c: self.glow_col * (2.0 * self.heat * fade * now.dim),
                soft: 0.,
                range: 4.0,
                ..Light::DEF
            });
        }
    }
}
