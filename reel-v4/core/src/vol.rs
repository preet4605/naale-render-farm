//! Fire and smoke: glowing or grey air inside an upright ellipsoid, stepped along each ray.
use crate::m::*;
/// `kind` 0 fire, 1 smoke or steam, 2 magic glow. `r` half width, `h` height above `p`. `c` colour, `pw` strength.
#[derive(Clone, Copy)]
pub struct Vol { pub kind: u8, pub p: V, pub r: f32, pub h: f32, pub c: V, pub pw: f32, pub lean: V, pub seed: f32 }
/// Light added and share of the background that still shows.
pub fn march(q: &Vol, o: V, d: V, tmax: f32, t: f32, j: f32) -> (V, f32) {
    // ball in squashed space
    let c = q.p + v(0., q.h * 0.5, 0.);
    let s = v(1. / (q.r * 1.25), 1. / (q.h * 0.56), 1. / (q.r * 1.25));
    let (oo, dd) = ((o - c) * s, d * s);
    let (a, b, e) = (dd.dot(dd), oo.dot(dd), oo.dot(oo) - 1.);
    let disc = b * b - a * e;
    if disc <= 0. { return (v(0., 0., 0.), 1.) }
    let sq = disc.sqrt();
    let (t0, t1) = (((-b - sq) / a).max(0.), ((-b + sq) / a).min(tmax));
    if t1 <= t0 { return (v(0., 0., 0.), 1.) }
    let n = 22;
    let st = (t1 - t0) / n as f32;
    let (mut col, mut tr) = (v(0., 0., 0.), 1f32);
    for i in 0..n {
        let p = o + d * (t0 + st * (i as f32 + j));
        let mut l = p - q.p;
        let y = l.1 / q.h;
        if !(0. ..1.).contains(&y) { continue }
        l = l - q.lean * (y * y);
        let r = (l.0 * l.0 + l.2 * l.2).sqrt() / q.r;
        match q.kind {
            0 => {
                let w = v(l.0, l.1 * 0.55 - t * (0.9 + q.h * 0.55), l.2) * (2.6 / q.r.max(0.02)) + v(q.seed, 0., q.seed * 1.7);
                let n = fbm(w, 3);
                let shape = (1. - y).powf(0.7) * ss(0., 0.10, y);
                let k = ss(0.02, 0.50, shape * 1.15 - r * (0.55 + 0.75 * y) - (0.62 - n) * (0.35 + 1.5 * y));
                if k <= 0. { continue }
                let hot = k * (1. - 0.75 * y);
                let c = mixv(v(1.0, 0.13, 0.015), v(1.0, 0.62, 0.20), ss(0.15, 0.75, hot));
                col += c * q.c * (tr * k * st / q.r * 7.5 * q.pw);
                tr *= (-k * st / q.r * 0.9).exp();
            }
            1 => {
                let w = v(l.0, l.1 - t * 0.32, l.2) * (1.5 / q.r.max(0.02)) + v(q.seed, 0., q.seed * 1.7);
                let n = fbm(w + v(0.4 * (t * 0.3).sin(), 0., 0.), 4);
                let k = ss(0.38, 0.72, n) * ss(1.1, 0.35, r / (0.45 + 0.55 * y)) * ss(0., 0.12, y) * ss(1., 0.55, y);
                let a = 1. - (-k * st / q.r * 2.2 * q.pw).exp();
                col += q.c * (tr * a);
                tr *= 1. - a;
            }
            3 => {
                // flame of any colour, white at its heart
                let w = v(l.0, l.1 * 0.55 - t * (1.1 + q.h * 0.55), l.2) * (2.6 / q.r.max(0.02)) + v(q.seed, 0., q.seed * 1.7);
                let n = fbm(w, 3);
                let shape = (1. - y).powf(0.6) * ss(0., 0.10, y);
                // thin in the middle, so that the one inside still reads
                let k = ss(0.02, 0.50, shape * 1.15 - r * (0.50 + 0.70 * y) - (0.62 - n) * (0.9 + 2.2 * y)) * (0.06 + 0.94 * ss(0.22, 0.75, r * (1. + y * 0.6))) * (0.3 + 0.7 * ss(0.05, 0.5, y));
                if k <= 0. { continue }
                let hot = k * (1. - 0.75 * y);
                let white = v(1., 1., 1.) * q.c.0.max(q.c.1).max(q.c.2);
                col += mixv(q.c, white, 0.28 * ss(0.55, 0.95, hot)) * (tr * k * st / q.r * 6. * q.pw);
                tr *= (-k * st / q.r * 0.6).exp();
            }
            _ => {
                let n = fbm(l * (3.2 / q.r) + v(0., -t * 1.6, q.seed), 3);
                let k = ss(1., 0.1, r + (y - 0.5).abs() * 1.4) * ss(0.35, 0.7, n);
                col += q.c * (k * st / q.r * 3. * q.pw);
            }
        }
    }
    (col, tr)
}
