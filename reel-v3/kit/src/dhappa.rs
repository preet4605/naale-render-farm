//! Small additions for the DHAPPA reel: touch, handprint, dust, shoe lights, ankle grip.
use crate::person;
use reelcore::{m::*, scene::*};

const UP: V = v(0., 1., 0.);

/// Distance to the cloth and skin already in the scene (only what is near `p` is measured).
pub fn body_d(groups: &[Group], p: V) -> f32 {
    let mut b = 1e9f32;
    for g in groups {
        let bd = g.bound(p);
        if bd >= b { continue }
        if bd > 0.08 { b = b.min(bd.max(0.05)); continue }
        let d = if person::is_shell(g) {
            let mut d0 = 1e9f32;
            for c in &g.caps[2..] { d0 = smin(d0, c.d(p), g.k) }
            person::shell(g, p, d0).0
        } else {
            let mut d = 1e9f32;
            for c in &g.caps { d = smin(d, c.d(p), g.k) }
            person::finish(g, d, p)
        };
        b = b.min(d);
    }
    b
}
/// Walks from `from` along `dir` until something is hit. Gives the point and the way the surface faces.
pub fn hit(groups: &[Group], from: V, dir: V) -> Option<(V, V)> {
    let dir = dir.norm();
    let mut t = 0.;
    for _ in 0..600 {
        let p = from + dir * t;
        let d = body_d(groups, p);
        if d < 0.0006 {
            let e = 0.012;
            let g = v(body_d(groups, p + v(e, 0., 0.)) - body_d(groups, p - v(e, 0., 0.)), body_d(groups, p + v(0., e, 0.)) - body_d(groups, p - v(0., e, 0.)), body_d(groups, p + v(0., 0., e)) - body_d(groups, p - v(0., 0., e)));
            return Some((p, if g.len() > 1e-6 { g.norm() } else { -dir }));
        }
        t += (d * 0.6).clamp(0.0004, 0.05);
        if t > 1.6 { return None }
    }
    None
}

/// A hand-shaped flat patch: distance in the picture plane, `s` = hand size (1 = grown-up).
/// x to the right, y up (toward the finger tips), origin in the middle of the palm.
pub fn hand_2d(x: f32, y: f32, s: f32) -> f32 {
    let (x, y) = (x / s, y / s);
    let seg = |a: (f32, f32), b: (f32, f32), ra: f32, rb: f32| { let (px, py, bx, by) = (x - a.0, y - a.1, b.0 - a.0, b.1 - a.1); let h = sat((px * bx + py * by) / (bx * bx + by * by)); ((px - bx * h).powi(2) + (py - by * h).powi(2)).sqrt() - mix(ra, rb, h) };
    let mut d = seg((-0.010, -0.022), (-0.012, 0.012), 0.032, 0.033).min(seg((0.014, -0.022), (0.016, 0.014), 0.028, 0.029));
    d = d.min(seg((-0.016, -0.004), (0.016, -0.002), 0.030, 0.030));
    for (bx, ang, len) in [(-0.030f32, -0.30f32, 0.052f32), (-0.010, -0.09, 0.068), (0.012, 0.08, 0.066), (0.032, 0.28, 0.050)] {
        let b = (bx, 0.028);
        d = d.min(seg(b, (b.0 + ang.sin() * len, b.1 + ang.cos() * len), 0.0108, 0.0100));
    }
    d = d.min(seg((-0.030, -0.028), (-0.068, 0.014), 0.017, 0.0115));
    d * s
}

/// Dust that bursts off a surface, then drifts down. `dt` seconds since the burst.
pub fn puff(sprites: &mut Vec<Sprite>, at: V, n: V, dt: f32, k: f32, seed: i32) {
    if dt < 0. { return }
    let n = n.norm();
    let side = n.cross(UP).norm();
    let up = side.cross(n).norm();
    for i in 0..(520. * k) as i32 {
        let h = |j| hash(i, j, 900 + seed);
        let a = h(1) * std::f32::consts::TAU;
        let r = h(2).sqrt();
        let start = at + side * (a.cos() * r * 0.07) + up * (a.sin() * r * 0.09) + n * 0.012;
        let vel = n * (0.25 + 1.1 * h(3).powi(2)) + (side * a.cos() + up * a.sin()) * (0.15 + 0.9 * h(4)) * r + v(h(5) - 0.5, h(6) - 0.5, h(7) - 0.5) * 0.35;
        let pos = |x: f32| { let x = x.max(0.); let q = (1. - (-5.5 * x).exp()) / 5.5; start + vel * q + v((x * 2.1 + h(8) * 9.).sin() * 0.012 * x, -(0.030 + 0.085 * h(9)) * x * x.min(1.2), (x * 1.7 + h(10) * 9.).cos() * 0.012 * x) };
        let fade = 1. - ss(1.1 + h(11) * 0.9, 2.4 + h(11), dt);
        if fade <= 0. { continue }
        let big = h(12) > 0.93;
        let rad = if big { 0.0028 + 0.0024 * h(13) } else { 0.0008 + 0.0017 * h(13) };
        let c = v(0.23, 0.215, 0.19) * (0.55 + 0.75 * h(14));
        sprites.push(Sprite { p: pos(dt), to: pos(dt - 0.022), r: rad * (0.5 + 0.5 * fade), c, cover: (if big { 0.45 } else { 0.85 }) * fade });
    }
}

/// The giant's hand closed round a child's ankle: fingers, palm, thumb, then his arm going away to `from`.
pub fn grip_ankle(groups: &mut Vec<Group>, ankle: V, knee: V, from: V, skin: u8, nail: u8, coat: u8) {
    let u = (knee - ankle).norm();
    let w = { let w = from - ankle; (w - u * w.dot(u)).norm() };
    let s = u.cross(w).norm();
    let at = |ang: f32, r: f32, o: f32| ankle + u * o + w * (ang.cos() * r) + s * (ang.sin() * r);
    let mut hand = vec![];
    let mut nails = vec![];
    // four fingers round the front of the ankle
    for f in 0..4 {
        let o = 0.078 - 0.029 * f as f32;
        let end = 3.95 + [0.0f32, 0.28, 0.18, -0.15][f];
        let n = 9;
        let pts: Vec<V> = (0..=n).map(|i| { let t = i as f32 / n as f32; let knuckle = (-((t - 0.36) / 0.07).powi(2)).exp() + (-((t - 0.68) / 0.07).powi(2)).exp(); at(0.30 + (end - 0.30) * t, 0.054 + 0.006 * knuckle - 0.006 * t, o - 0.020 * t * t) }).collect();
        for i in 0..n {
            let (t0, t1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
            let rr = |t: f32| 0.0152 - 0.0052 * t + 0.0022 * ((-((t - 0.36) / 0.08).powi(2)).exp() + (-((t - 0.68) / 0.08).powi(2)).exp());
            hand.push(c(pts[i], pts[i + 1], rr(t0), rr(t1)));
        }
        let (a, b) = (pts[n - 1], pts[n]);
        let out = (b - ankle - u * (b - ankle).dot(u)).norm();
        nails.push(c(mixv(a, b, 0.55) + out * 0.0085, b + out * 0.0068 + (b - a).norm() * 0.006, 0.0062, 0.0036));
        // long bone of the palm back to the wrist
        hand.push(c(pts[0], ankle + w * 0.125 + u * (o * 0.35 + 0.004), 0.0170, 0.0210));
    }
    // thumb round the other side
    let n = 7;
    let pts: Vec<V> = (0..=n).map(|i| { let t = i as f32 / n as f32; at(-0.55 - 2.35 * t, 0.058 - 0.008 * t, -0.030 + 0.020 * t) }).collect();
    for i in 0..n { hand.push(c(pts[i], pts[i + 1], 0.019 - 0.0075 * i as f32 / n as f32, 0.019 - 0.0075 * (i + 1) as f32 / n as f32)) }
    let wrist = ankle + w * 0.155 + u * 0.004;
    hand.push(c(pts[0], wrist, 0.023, 0.028));
    hand.push(c(ankle + w * 0.115, wrist, 0.033, 0.031));
    let elbow = mixv(wrist, from, 0.42);
    hand.push(c(wrist, elbow, 0.029, 0.040));
    groups.push(Group::new(hand, 0.011, skin, 1));
    groups.push(Group::new(nails, 0.002, nail, 0));
    let cuff = mixv(wrist, from, 0.22);
    groups.push(Group::new(vec![c(cuff, mixv(wrist, from, 0.6), 0.058, 0.082), c(mixv(wrist, from, 0.6), from, 0.082, 0.100)], 0.03, coat, 6));
}

/// Small red lamps round the sole of a trainer.
pub fn leds(groups: &mut Vec<Group>, foot: V, ahead: V, k: f32, mat: u8) {
    let across = ahead.cross(UP).norm();
    let mut b = vec![];
    for s in [-1f32, 1.] {
        for (d, w) in [(-0.010f32, 0.0345f32), (0.030, 0.0350), (0.072, 0.0345), (0.112, 0.0325)] {
            let p = foot + ahead * (d * k) + across * (s * w * k) - UP * (0.057 * k);
            b.push(c(p, p + ahead * (0.016 * k), 0.0062 * k, 0.0062 * k));
        }
    }
    groups.push(Group::new(b, 0.001, mat, 0));
}

/// Small warm sparks and dust lifting off the ground round someone: the air answering them.
pub fn motes(sprites: &mut Vec<Sprite>, feet: V, k: f32, t: f32) {
    if k <= 0.01 { return }
    for i in 0..90 {
        let h = |j| hash(i, j, 951);
        let life = (t * (0.45 + 0.75 * h(1)) + h(2)).fract();
        let a = h(3) * std::f32::consts::TAU + t * (0.8 + h(4)) * 1.3;
        let r = 0.17 + 0.20 * h(5) + 0.05 * life;
        let p = feet + v(a.cos() * r, 0.02 + life * (0.55 + 0.95 * h(6)), a.sin() * r);
        let fade = ss(0., 0.12, life) * (1. - life) * k;
        if fade <= 0.01 { continue }
        let gold = i % 3 != 0;
        let c = if gold { v(1.5, 0.92, 0.34) } else { v(0.30, 0.27, 0.22) };
        sprites.push(Sprite { p, to: p - v(0., 0.018 + 0.03 * h(7), 0.), r: 0.0011 + 0.0016 * h(8), c: c * fade, cover: if gold { 0. } else { 0.7 * fade } });
    }
}
/// The hit: a thin bright ring on the surface, and a ring of dust racing over the ground.
pub fn shock(sprites: &mut Vec<Sprite>, at: V, n: V, ground: V, dt: f32) {
    if !(0. ..1.4).contains(&dt) { return }
    let n = n.norm();
    let side = n.cross(UP).norm();
    let up = side.cross(n).norm();
    let fade = 1. - ss(0.03, 0.24, dt);
    if fade > 0. {
        let r = 0.07 + 0.55 * (1. - (-11. * dt).exp());
        // an uneven burst of short streaks, not a drawn circle
        for i in 0..110 {
            let h = |j| hash(i, j, 977);
            let a = h(0) * std::f32::consts::TAU;
            let d = side * a.cos() + up * a.sin();
            let p = at + n * 0.05 + d * (r * (0.60 + 0.65 * h(1)));
            sprites.push(Sprite { p, to: p + d * ((0.02 + 0.20 * h(2) * h(2)) * fade), r: 0.0012 + 0.0022 * h(3), c: v(2.2, 1.7, 1.05) * (fade * (0.4 + 0.8 * h(4))), cover: 0. });
        }
    }
    let gfade = 1. - ss(0.25, 1.3, dt);
    let gr = 0.14 + 1.15 * (1. - (-5.5 * dt).exp());
    for i in 0..520 {
        let h = |j| hash(i, j, 983);
        let a = h(1) * std::f32::consts::TAU;
        let r = gr * (0.82 + 0.30 * h(2));
        let p = ground + v(a.cos() * r, 0.012 + (0.02 + 0.20 * h(3).powi(2)) * (1. - (-4. * dt).exp()), a.sin() * r);
        sprites.push(Sprite { p, to: p, r: 0.0035 + 0.0075 * h(4).powi(2), c: v(0.24, 0.20, 0.15) * (0.6 + 0.7 * h(5)), cover: 0.55 * gfade });
    }
}
