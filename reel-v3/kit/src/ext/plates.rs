//! Armour plates bursting outward group by group, bouncing once and coming to rest on the floor.
//! `{"kind": "plates", "t0": 1.6, "groups": [{"t": 0.0, "at": [x,y,z], "size": 0.45, "count": 7}], "push": [0,0.15,-1], "seed": 202, "mat": "metal #15171A", "rim": "metal #6B5330", "keep_clear": {"at": [x,y,z], "r": 0.45}}`
use super::{within, Extra, Now};
use crate::json::*;
use crate::mats::Mats;
use crate::solid::*;
use crate::stage::Stage;
use reelcore::{m::*, scene::*};
use std::sync::Arc;

struct PlateGroup {
    t: f32,
    at: V,
    size: f32,
    count: i32,
}

struct Plates {
    t0: f32,
    groups: Vec<PlateGroup>,
    push: V,
    seed: i32,
    mat: u8,
    rim: u8,
    keep_clear: Option<(V, f32)>,
}

fn push_clear(p: V, kc: Option<(V, f32)>, cam: V) -> V {
    let Some((at, r)) = kc else { return p };
    let d = p - at;
    let l = d.len();
    if l >= r {
        return p;
    }
    let n = if l > 1e-4 { d * (1. / l) } else { (at - cam).norm() };
    let to_cam = (cam - at).norm();
    let n = if n.dot(to_cam) > 0.35 {
        (n - to_cam * (2. * n.dot(to_cam))).norm()
    } else {
        n
    };
    at + n * (r + 0.01)
}

pub fn read(n: &N, ms: &mut Mats, point: &dyn Fn(&N) -> V) -> Arc<dyn Extra> {
    n.only(&["kind", "t0", "groups", "push", "seed", "mat", "rim", "keep_clear"]);
    let t0 = within(n, "t0", 0., -10., 30.);
    let push = if n.has("push") { n.v("push", v(0., 0.15, -1.)) } else { v(0., 0.15, -1.) };
    let push = if push.len() > 1e-4 { push.norm() } else { v(0., 0.15, -1.).norm() };
    let seed = within(n, "seed", 202., -1e6, 1e6) as i32;
    let mat = if n.has("mat") { ms.read(&n.get("mat"), "metal") } else { ms.quick("metal", "#15171A") };
    let rim = if n.has("rim") { ms.read(&n.get("rim"), "metal") } else { ms.quick("metal", "#6B5330") };
    let keep_clear = if n.has("keep_clear") {
        let kc = n.get("keep_clear");
        kc.only(&["at", "r"]);
        let kc_at = if kc.has("at") { point(&kc.get("at")) } else { kc.bad("keep_clear needs \"at\"") };
        let kc_r = within(&kc, "r", 0.45, 0., 5.);
        Some((kc_at, kc_r))
    } else {
        None
    };

    let mut groups = Vec::new();
    let mut total = 0i32;
    if n.has("groups") {
        for g in n.get("groups").items() {
            g.only(&["t", "at", "size", "count"]);
            let gt = within(&g, "t", 0., -10., 30.);
            let at = if g.has("at") { point(&g.get("at")) } else { v(0., 1.1, -5.) };
            let size = within(&g, "size", 0.45, 0.05, 3.);
            let count = within(&g, "count", 7., 1., 48.) as i32;
            total += count;
            groups.push(PlateGroup { t: gt, at, size, count });
        }
    }
    if total > 48 {
        n.bad(&format!("plates: {total} total plates exceeds maximum of 48"));
    }

    Arc::new(Plates { t0, groups, push, seed, mat, rim, keep_clear })
}

impl Extra for Plates {
    fn draw(&self, st: &mut Stage, now: &Now) {
        let u = now.t - self.t0;
        if u < 0. {
            return;
        }
        let mut idx = 0i32;
        for (gi, g) in self.groups.iter().enumerate() {
            let dt = u - g.t;
            if dt < 0. {
                idx += g.count;
                continue;
            }
            for j in 0..g.count {
                let i = idx + j;
                let h = |k: i32| hash(i, k, self.seed);
                let off = v((h(1) - 0.5) * g.size, (h(2) - 0.5) * g.size * 0.8, (h(3) - 0.5) * g.size);
                let p0 = g.at + off;
                let spd = 2.5 + 2.5 * h(4);
                let spread = v((h(5) - 0.5) * 3.0, 0., (h(6) - 0.5) * 3.0);
                let vel = self.push * spd + spread + v(0., 1.0 + 1.5 * h(7), 0.);

                let floor_y = 0.015;
                let drop = (p0.1 - floor_y).max(0.);
                let t1 = (vel.1 + (vel.1 * vel.1 + 19.6 * drop).sqrt()) / 9.8;
                let vy_hit = (vel.1 - 9.8 * t1).abs();
                let vy2 = vy_hit * 0.25;
                let vx2 = vel.0 * 0.25;
                let vz2 = vel.2 * 0.25;
                let t2 = 2. * vy2 / 9.8;

                let spin = v(
                    (3. + 6. * h(8)) * 57.2958 * if h(9) > 0.5 { 1. } else { -1. },
                    (2. + 5. * h(10)) * 57.2958 * if h(11) > 0.5 { 1. } else { -1. },
                    (3. + 6. * h(12)) * 57.2958 * if h(13) > 0.5 { 1. } else { -1. },
                );

                let (p, rot) = if dt < t1 {
                    let pn = p0 + vel * dt + v(0., -4.9 * dt * dt, 0.);
                    (v(pn.0, pn.1.max(floor_y), pn.2), turned(spin * dt + v(h(14) * 360., h(15) * 360., 0.)))
                } else if dt < t1 + t2 {
                    let b = dt - t1;
                    let p1 = v(p0.0 + vel.0 * t1, floor_y, p0.2 + vel.2 * t1);
                    let pn = p1 + v(vx2 * b, vy2 * b - 4.9 * b * b, vz2 * b);
                    (v(pn.0, pn.1.max(floor_y), pn.2), turned(spin * (t1 + b * 0.25) + v(h(14) * 360., h(15) * 360., 0.)))
                } else {
                    let p_end = v(p0.0 + vel.0 * t1 + vx2 * t2, floor_y, p0.2 + vel.2 * t1 + vz2 * t2);
                    let yaw = spin.1 * (t1 + t2 * 0.25) + h(15) * 360.;
                    (p_end, turned(v(0., yaw, h(16) * 8. - 4.)))
                };

                let p = push_clear(p, self.keep_clear, now.cam);
                if (p - now.cam).len() < 0.7 {
                    continue;
                }
                let pw = 0.14 + 0.24 * h(17);
                let pl = 0.14 + 0.24 * h(18);
                let m = if j % 3 == 2 { self.rim } else { self.mat };
                let mut s = Solid::one(S::Box(v(pw * 0.5, 0.009, pl * 0.5), 0.005), v(0., 0., 0.), m);
                s.place(1., &rot, p);
                st.solids.push(s);
            }
            idx += g.count;

            if dt <= 0.30 {
                let fade = 1. - ss(0.06, 0.30, dt);
                for s_i in 0..8 {
                    let h = |k: i32| hash(gi as i32 * 31 + s_i, k, self.seed + 19);
                    let dir = (v((h(1) - 0.5) * 2., h(2) * 1.3, (h(3) - 0.5) * 2.) + self.push).norm();
                    let spd = 2.0 + 4.0 * h(4);
                    let p = g.at + dir * (0.08 + spd * dt);
                    let to = p - dir * (0.07 + 0.09 * h(5));
                    let col = mixv(v(1.0, 0.58, 0.2), v(1.0, 0.92, 0.75), h(6)) * (fade * 4.5 * now.dim);
                    st.f.sprites.push(Sprite { p, to, r: 0.007 + 0.005 * h(7), c: col, cover: 0. });
                }
            }
            if dt <= 1.4 {
                let fade = 1. - ss(0.25, 1.4, dt);
                for d_i in 0..6 {
                    let h = |k: i32| hash(gi as i32 * 17 + d_i, k, self.seed + 53);
                    let a = h(1) * 6.283;
                    let r = g.size * 0.5 + dt * (0.35 + 0.55 * h(2));
                    let p = g.at + v(a.cos() * r, 0.06 + dt * (0.2 + 0.25 * h(3)), a.sin() * r);
                    st.f.parts.push(Part {
                        p,
                        r: 0.06 + 0.14 * dt + 0.05 * h(4),
                        c: v(0.26, 0.25, 0.24) * (fade * 0.65 * now.dim),
                    });
                }
            }
        }
    }
}
