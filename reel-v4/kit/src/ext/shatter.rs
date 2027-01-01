//! A blade breaks into spinning shards that fall in slowed time and lie flat on the floor.
//! `{"kind": "shatter", "t0": 0.5, "a": [x,y,z], "b": [x,y,z], "hit": [x,y,z], "away": [0,0.2,-1], "slow": [[0,0.15],[1.2,0.25],[1.6,1]], "count": 34, "seed": 101, "mat": "metal #15171A", "keep_clear": {"at": [x,y,z], "r": 0.45}, "clear_line": 0.30}`
//! Optional `clear_line` (0..2, default 0 = off) pushes shards off the camera-to-keep_clear line so they frame the face instead of covering it.
use super::{within, Extra, Now};
use crate::json::*;
use crate::mats::Mats;
use crate::solid::*;
use crate::stage::Stage;
use reelcore::{m::*, scene::*};
use std::sync::Arc;

struct Shatter {
    t0: f32,
    a: V,
    b: V,
    hit: V,
    away: V,
    slow: Vec<(f32, f32)>,
    count: i32,
    seed: i32,
    mat: u8,
    keep_clear: Option<(V, f32)>,
    clear_line: f32,
}

fn integrate_slow(curve: &[(f32, f32)], u: f32) -> f32 {
    if u <= 0. || curve.is_empty() {
        return u.max(0.);
    }
    let mut area = 0.;
    let (t0, s0) = curve[0];
    if u <= t0 {
        return u * s0;
    }
    area += t0 * s0;
    for w in curve.windows(2) {
        let ((ta, sa), (tb, sb)) = (w[0], w[1]);
        if u <= ta {
            return area;
        }
        let end = u.min(tb);
        let dt = (end - ta).max(0.);
        if tb > ta {
            let s_end = sa + (sb - sa) * ((end - ta) / (tb - ta));
            area += 0.5 * (sa + s_end) * dt;
        }
        if u <= tb {
            return area;
        }
    }
    let (tl, sl) = *curve.last().unwrap();
    if u > tl {
        area += (u - tl) * sl;
    }
    area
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

fn push_line(p: V, at: V, cam: V, r: f32) -> V {
    let axis = at - cam;
    let l = axis.len();
    if r <= 0. || l < 1e-4 { return p; }
    let dir = axis * (1. / l);
    let s = (p - cam).dot(dir);
    if s <= 0. || s >= l { return p; }
    let foot = cam + dir * s;
    let side = p - foot;
    let d = side.len();
    let n = if d > 1e-4 { side * (1. / d) } else { v(1., 0., 0.) };
    let rr = r * s / l;
    foot + n * (d * d + rr * rr).sqrt()
}

pub fn read(n: &N, ms: &mut Mats, point: &dyn Fn(&N) -> V) -> Arc<dyn Extra> {
    n.only(&["kind", "t0", "a", "b", "hit", "away", "slow", "count", "seed", "mat", "keep_clear", "clear_line"]);
    let t0 = within(n, "t0", 0., -10., 30.);
    let a = if n.has("a") { point(&n.get("a")) } else { v(0., 1.0, -4.0) };
    let b = if n.has("b") { point(&n.get("b")) } else { v(0., 1.8, -4.0) };
    let hit = if n.has("hit") { point(&n.get("hit")) } else { (a + b) * 0.5 };
    let away = if n.has("away") { n.v("away", v(0., 0.2, -1.)) } else { v(0., 0.2, -1.) };
    let away = if away.len() > 1e-4 { away.norm() } else { v(0., 0.2, -1.).norm() };
    let mut slow = if n.has("slow") {
        let mut pts = Vec::new();
        for item in n.get("slow").items() {
            let pair = item.nums();
            if pair.len() != 2 {
                item.bad("each slow entry must be [u, speed]");
            }
            pts.push((pair[0].max(0.), pair[1].max(0.)));
        }
        pts.sort_by(|x, y| x.0.total_cmp(&y.0));
        pts
    } else {
        vec![(0., 0.15), (1.2, 0.25), (1.6, 1.0)]
    };
    if slow.is_empty() {
        slow.push((0., 1.0));
    }
    let count = within(n, "count", 34., 10., 60.) as i32;
    let seed = within(n, "seed", 101., -1e6, 1e6) as i32;
    let mat = if n.has("mat") { ms.read(&n.get("mat"), "metal") } else { ms.quick("metal", "#15171A") };
    let keep_clear = if n.has("keep_clear") {
        let kc = n.get("keep_clear");
        kc.only(&["at", "r"]);
        let kc_at = if kc.has("at") { point(&kc.get("at")) } else { kc.bad("keep_clear needs \"at\"") };
        let kc_r = within(&kc, "r", 0.45, 0., 5.);
        Some((kc_at, kc_r))
    } else {
        None
    };
    let clear_line = within(n, "clear_line", 0., 0., 2.);
    Arc::new(Shatter { t0, a, b, hit, away, slow, count, seed, mat, keep_clear, clear_line })
}

impl Extra for Shatter {
    fn draw(&self, st: &mut Stage, now: &Now) {
        let u = now.t - self.t0;
        if u < 0. {
            return;
        }
        let tau_u = integrate_slow(&self.slow, u);
        let blade_dir = self.b - self.a;
        let blade_yaw = blade_dir.0.atan2(blade_dir.2).to_degrees();

        for i in 0..self.count {
            let h = |k: i32| hash(i, k, self.seed);
            let f = (i as f32 + 0.5) / self.count as f32;
            let p0 = mixv(self.a, self.b, f) + v((h(1) - 0.5) * 0.02, 0., (h(2) - 0.5) * 0.02);
            let delay = (p0 - self.hit).len() * 0.2;
            let tau_d = integrate_slow(&self.slow, delay);
            let dt = (tau_u - tau_d).max(0.);

            let spd = 1.2 + 1.8 * h(3);
            let out = v((h(4) - 0.5) * 1.6, 0., (h(5) - 0.5) * 1.6);
            let vel = self.away * spd + out + v(0., 0.4 + 1.2 * h(6), 0.);

            let drop = (p0.1 - 0.01).max(0.);
            let t_hit = (vel.1 + (vel.1 * vel.1 + 19.6 * drop).sqrt()) / 9.8;

            let (p, rot) = if dt <= 0. {
                (p0, turned(v(h(7) * 12. - 6., blade_yaw + h(8) * 10. - 5., h(9) * 12. - 6.)))
            } else if dt >= t_hit {
                let p_end = v(p0.0 + vel.0 * t_hit, 0.01, p0.2 + vel.2 * t_hit);
                let yaw = blade_yaw + (2. + 7. * h(10)) * t_hit * 57.2958 * if h(11) > 0.5 { 1. } else { -1. };
                (p_end, turned(v(90., yaw, h(12) * 18. - 9.)))
            } else {
                let p_now = p0 + vel * dt + v(0., -4.9 * dt * dt, 0.);
                let p_now = v(p_now.0, p_now.1.max(0.01), p_now.2);
                let wx = (2. + 7. * h(10)) * 57.2958 * if h(11) > 0.5 { 1. } else { -1. };
                let wy = (2. + 7. * h(12)) * 57.2958 * if h(13) > 0.5 { 1. } else { -1. };
                let wz = (2. + 7. * h(14)) * 57.2958 * if h(15) > 0.5 { 1. } else { -1. };
                (p_now, turned(v(wx * dt + h(7) * 30., blade_yaw + wy * dt, wz * dt + h(9) * 30.)))
            };

            let p = push_clear(p, self.keep_clear, now.cam);
            let p = match self.keep_clear { Some((at, _)) => push_line(p, at, now.cam, self.clear_line), None => p };
            if (p - now.cam).len() < 0.7 {
                continue;
            }
            let len = 0.05 + 0.19 * h(16);
            let wid = 0.03 + 0.07 * h(17);
            let shape = if i % 3 == 0 {
                S::Blade(wid * 0.5, len * 0.5, 0.004)
            } else {
                const OUTLINE: [&[[f32; 2]]; 4] = [
                    &[[-0.30,-0.72],[0.02,-1.0],[0.34,-0.55],[0.30,0.35],[0.12,1.0],[-0.05,0.48],[-0.26,0.62]],
                    &[[-0.16,-0.55],[-0.09,-1.0],[0.03,-0.59],[0.17,-0.72],[0.10,1.0],[-0.13,0.42]],
                    &[[-0.44,-0.63],[-0.13,-0.51],[0.42,-1.0],[0.45,0.65],[0.19,0.88],[0.04,0.27],[-0.41,1.0]],
                    &[[-0.42,-1.0],[-0.06,-0.65],[0.13,-0.81],[0.38,-0.51],[-0.14,1.0],[-0.33,0.18]],
                ];
                let size = len * 0.5;
                S::Flat(OUTLINE[(h(18) * 4.) as usize % 4], 0.004 / size, 0.001 / size, size)
            };
            let mut s = Solid::one(shape, v(0., 0., 0.), self.mat);
            s.place(1., &rot, p);
            st.solids.push(s);
        }

        if u <= 0.25 {
            let fade = 1. - ss(0.05, 0.25, u);
            for i in 0..24 {
                let h = |k: i32| hash(i + 200, k, self.seed);
                let dir = (v((h(1) - 0.5) * 2., h(2) * 1.4 - 0.2, (h(3) - 0.5) * 2.) + self.away * 0.8).norm();
                let spd = 2.0 + 4.5 * h(4);
                let start = self.hit + dir * (0.04 + spd * u);
                let tail = start - dir * (0.06 + 0.10 * h(5));
                let col = mixv(v(1.0, 0.55, 0.18), v(1.0, 0.94, 0.78), h(6)) * (fade * 5.0 * now.dim);
                st.f.sprites.push(Sprite { p: start, to: tail, r: 0.006 + 0.005 * h(7), c: col, cover: 0. });
            }
        }
    }
}
