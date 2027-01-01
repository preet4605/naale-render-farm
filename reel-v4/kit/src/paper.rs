//! The paper stage: flat cut-out scenes built from triangles, for reels that need a new picture for nearly every
//! spoken line. A film says `"stage": "paper"` and nothing here touches the ordinary films.
//!
//! Colours are plain screen colours. A surface is lit in two or three flat steps, lamps add warm steps on top,
//! every part gets an ink line round it and the finished frame gets a paper grain.
use crate::json::{color_word, J, N};
use reelcore::m::*;
use std::io::Write;

const UP: V = v(0., 1., 0.);
const INK: V = v(0.055, 0.035, 0.055);
const CREAM: V = v(0.90, 0.82, 0.62);
const AMBER: V = v(1.0, 0.68, 0.24);

// ------------------------------------------------------------------ what a scene is made of
#[derive(Clone, Copy, PartialEq)]
enum Mat { Flat, Plank, Print, Rolled, Ribs, Glow, Snow, Label, Cut, Quilt, Paper, Paint, Wood, Cloth, Grain }

#[derive(Clone)]
struct Tri { p: [V; 3], n: [V; 3], uv: [[f32; 2]; 3], col: V, mat: Mat, tex: u16, id: u16, emit: f32, rim: bool }
struct Lamp { p: V, col: V, range: f32 }
struct Tex { w: usize, h: usize, a: Vec<u8> }
impl Tex {
    fn at(&self, u: f32, v_: f32) -> f32 {
        if !(0. ..=1.).contains(&u) || !(0. ..=1.).contains(&v_) { return 0. }
        let (x, y) = (u * (self.w - 1) as f32, v_ * (self.h - 1) as f32);
        let (i, j) = (x as usize, y as usize);
        let (fx, fy) = (x - i as f32, y - j as f32);
        let g = |i: usize, j: usize| self.a[j.min(self.h - 1) * self.w + i.min(self.w - 1)] as f32 / 255.;
        mix(mix(g(i, j), g(i + 1, j), fx), mix(g(i, j + 1), g(i + 1, j + 1), fx), fy)
    }
}

#[derive(Clone, Copy)]
struct Place { o: V, yaw: f32, roll: f32, s: f32 }
impl Place {
    fn turn(&self, q: V) -> V {
        let (s, c) = self.roll.sin_cos();
        let q = v(q.0 * c - q.1 * s, q.0 * s + q.1 * c, q.2);
        let (s, c) = self.yaw.sin_cos();
        v(q.0 * c + q.2 * s, q.1, -q.0 * s + q.2 * c)
    }
}

struct Build<'a> {
    tri: Vec<Tri>, lamps: Vec<Lamp>, shadows: Vec<(V, f32)>, stack: Vec<Place>, id: u16,
    sky_top: V, sky_low: V, fog: V, fog_near: f32, fog_far: f32, key: V, shade: V, stars: f32,
    /// parts built while this is set get a coloured edge of light
    rimming: bool, rim: V,
    texts: &'a [(String, Tex)],
}

impl Build<'_> {
    fn at(&self, q: V) -> V { self.stack.iter().rev().fold(q, |q, t| t.o + t.turn(q * t.s)) }
    fn dir(&self, q: V) -> V { self.stack.iter().rev().fold(q, |q, t| t.turn(q)) }
    fn size(&self) -> f32 { self.stack.iter().map(|t| t.s).product() }
    fn push(&mut self, o: V, yaw: f32, roll: f32, s: f32) { self.stack.push(Place { o, yaw, roll, s }) }
    fn pop(&mut self) { self.stack.pop(); }
    fn part(&mut self) -> u16 { self.id = self.id.wrapping_add(1); self.id }
    #[allow(clippy::too_many_arguments)]
    fn raw(&mut self, p: [V; 3], n: [V; 3], uv: [[f32; 2]; 3], col: V, mat: Mat, tex: u16, id: u16, emit: f32) {
        let q = [self.at(p[0]), self.at(p[1]), self.at(p[2])];
        let m = [self.dir(n[0]), self.dir(n[1]), self.dir(n[2])];
        self.tri.push(Tri { p: q, n: m, uv, col, mat, tex, id, emit, rim: self.rimming })
    }
    /// A four cornered face: corners in order round it, uv 0..1 from the first corner unless `uv` says otherwise.
    #[allow(clippy::too_many_arguments)]
    fn face(&mut self, c: [V; 4], uv: [[f32; 2]; 4], col: V, mat: Mat, tex: u16, id: u16, emit: f32) {
        let mut n = (c[1] - c[0]).cross(c[2] - c[0]);
        if n.len() < 1e-9 { n = (c[2] - c[0]).cross(c[3] - c[0]) }
        let n = n.norm();
        self.raw([c[0], c[1], c[2]], [n; 3], [uv[0], uv[1], uv[2]], col, mat, tex, id, emit);
        self.raw([c[0], c[2], c[3]], [n; 3], [uv[0], uv[2], uv[3]], col, mat, tex, id, emit);
    }
    fn quad(&mut self, c: [V; 4], col: V, mat: Mat, emit: f32) { let id = self.part(); self.face(c, [[0., 0.], [1., 0.], [1., 1.], [0., 1.]], col, mat, 0, id, emit) }
    fn boxx(&mut self, m: V, h: V, col: V) {
        let id = self.part();
        let p = |x: f32, y: f32, z: f32| m + v(h.0 * x, h.1 * y, h.2 * z);
        let uv = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
        for f in [[p(-1., -1., 1.), p(1., -1., 1.), p(1., 1., 1.), p(-1., 1., 1.)], [p(1., -1., -1.), p(-1., -1., -1.), p(-1., 1., -1.), p(1., 1., -1.)], [p(1., -1., 1.), p(1., -1., -1.), p(1., 1., -1.), p(1., 1., 1.)], [p(-1., -1., -1.), p(-1., -1., 1.), p(-1., 1., 1.), p(-1., 1., -1.)], [p(-1., 1., 1.), p(1., 1., 1.), p(1., 1., -1.), p(-1., 1., -1.)], [p(-1., -1., -1.), p(1., -1., -1.), p(1., -1., 1.), p(-1., -1., 1.)]] { self.face(f, uv, col, Mat::Flat, 0, id, 0.) }
    }
    /// A shape turned round the y axis: (radius, height) from bottom to top.
    fn lathe(&mut self, m: V, prof: &[(f32, f32)], segs: usize, col: V, mat: Mat, emit: f32) {
        let id = self.part();
        let nor = |i: usize| { let a = prof[i.saturating_sub(1)]; let b = prof[(i + 1).min(prof.len() - 1)]; let (dr, dy) = (b.0 - a.0, b.1 - a.1); let l = (dr * dr + dy * dy).sqrt().max(1e-6); (dy / l, -dr / l) };
        for i in 0..prof.len() - 1 {
            for k in 0..segs {
                let (a0, a1) = (k as f32 / segs as f32 * 6.2832, (k + 1) as f32 / segs as f32 * 6.2832);
                let p = |a: f32, j: usize| m + v(a.sin() * prof[j].0, prof[j].1, a.cos() * prof[j].0);
                let n = |a: f32, j: usize| { let q = nor(j); v(a.sin() * q.0, q.1, a.cos() * q.0).norm() };
                let (u0, u1) = (k as f32 / segs as f32, (k + 1) as f32 / segs as f32);
                let (w0, w1) = (i as f32 / (prof.len() - 1) as f32, (i + 1) as f32 / (prof.len() - 1) as f32);
                self.raw([p(a0, i), p(a1, i), p(a1, i + 1)], [n(a0, i), n(a1, i), n(a1, i + 1)], [[u0, w0], [u1, w0], [u1, w1]], col, mat, 0, id, emit);
                self.raw([p(a0, i), p(a1, i + 1), p(a0, i + 1)], [n(a0, i), n(a1, i + 1), n(a0, i + 1)], [[u0, w0], [u1, w1], [u0, w1]], col, mat, 0, id, emit);
            }
        }
    }
    fn ball(&mut self, m: V, r: V, col: V, mat: Mat, emit: f32) {
        let id = self.part();
        let (nu, nv) = (28usize, 16usize);
        let p = |i: usize, j: usize| { let (a, b) = (i as f32 / nu as f32 * 6.2832, j as f32 / nv as f32 * 3.14159 - 1.5708); let d = v(a.sin() * b.cos(), b.sin(), a.cos() * b.cos()); (m + d * r, v(d.0 / r.0, d.1 / r.1, d.2 / r.2).norm(), [i as f32 / nu as f32, j as f32 / nv as f32]) };
        for i in 0..nu { for j in 0..nv {
            let (a, b, c, d) = (p(i, j), p(i + 1, j), p(i + 1, j + 1), p(i, j + 1));
            self.raw([a.0, b.0, c.0], [a.1, b.1, c.1], [a.2, b.2, c.2], col, mat, 0, id, emit);
            self.raw([a.0, c.0, d.0], [a.1, c.1, d.1], [a.2, c.2, d.2], col, mat, 0, id, emit);
        } }
    }
    /// A tapering round bar from a to b.
    fn rod(&mut self, a: V, b: V, ra: f32, rb: f32, col: V, mat: Mat) {
        let id = self.part();
        let d = (b - a).norm();
        let s = d.cross(if d.1.abs() < 0.9 { UP } else { v(1., 0., 0.) }).norm();
        let t = d.cross(s);
        let segs = 12;
        for k in 0..segs {
            let n = |k: usize| { let q = k as f32 / segs as f32 * 6.2832; s * q.cos() + t * q.sin() };
            let (n0, n1) = (n(k), n(k + 1));
            let (u0, u1) = (k as f32 / segs as f32, (k + 1) as f32 / segs as f32);
            self.raw([a + n0 * ra, a + n1 * ra, b + n1 * rb], [n0, n1, n1], [[u0, 0.], [u1, 0.], [u1, 1.]], col, mat, 0, id, 0.);
            self.raw([a + n0 * ra, b + n1 * rb, b + n0 * rb], [n0, n1, n0], [[u0, 0.], [u1, 1.], [u0, 1.]], col, mat, 0, id, 0.);
        }
        self.ball(a, v(ra, ra, ra), col, mat, 0.);
        self.ball(b, v(rb, rb, rb), col, mat, 0.);
    }
    /// A flat round (or ring) facing +z.
    fn disc(&mut self, m: V, r0: (f32, f32), r1: (f32, f32), col: V, mat: Mat, emit: f32) {
        let id = self.part();
        let segs = 40;
        for k in 0..segs {
            let (a, b) = (k as f32 / segs as f32 * 6.2832, (k + 1) as f32 / segs as f32 * 6.2832);
            let p = |a: f32, r: (f32, f32)| m + v(a.cos() * r.0, a.sin() * r.1, 0.);
            let uv = |a: f32, q: f32| [0.5 + a.cos() * q * 0.5, 0.5 + a.sin() * q * 0.5];
            let inner = if r1.0 > 0. { r0.0 / r1.0 } else { 0. };
            self.face([p(a, r0), p(a, r1), p(b, r1), p(b, r0)], [uv(a, inner), uv(a, 1.), uv(b, 1.), uv(b, inner)], col, mat, 0, id, emit);
        }
    }
    /// A flat strip along points, `side` giving half its width at each. uv: length along, then across.
    fn strip(&mut self, pts: &[(V, V)], col: V, mat: Mat, tex: u16, emit: f32) {
        if pts.len() < 2 { return }
        let id = self.part();
        let n = (pts.len() - 1) as f32;
        for i in 0..pts.len() - 1 {
            let ((a, s), (b, t)) = (pts[i], pts[i + 1]);
            let (u0, u1) = (i as f32 / n, (i + 1) as f32 / n);
            self.face([a - s, b - t, b + t, a + s], [[u0, 1.], [u1, 1.], [u1, 0.], [u0, 0.]], col, mat, tex, id, emit);
        }
    }
    fn label_of(&self, text: &str) -> Option<u16> { self.texts.iter().position(|t| t.0 == text).map(|i| i as u16) }
    /// A card with words on it, facing +z, `h` tall; the width follows the words.
    fn words(&mut self, m: V, h: f32, text: &str, col: V, mat: Mat, emit: f32) -> f32 {
        let Some(t) = self.label_of(text) else { return 0. };
        let w = h * self.texts[t as usize].1.w as f32 / self.texts[t as usize].1.h as f32;
        let id = self.part();
        let (x, y) = (w * 0.5, h * 0.5);
        self.face([m + v(-x, -y, 0.), m + v(x, -y, 0.), m + v(x, y, 0.), m + v(-x, y, 0.)], [[0., 1.], [1., 1.], [1., 0.], [0., 0.]], col, mat, t, id, emit);
        w
    }
    fn lamp(&mut self, p: V, col: V, range: f32) { let p = self.at(p); let r = range * self.size(); self.lamps.push(Lamp { p, col, range: r }) }
    fn shadow(&mut self, p: V, r: f32) { let p = self.at(p); let r = r * self.size(); self.shadows.push((p, r)) }
}

// ------------------------------------------------------------------ the mascot: Batti, the night keeper: a caged paper lantern
// for a head, slit eyes, a ragged indigo cloak under a collar of cut-paper blades, long dark fingers and a crooked staff
impl Build<'_> {
    /// One flat cut piece with its own outline.
    fn cut(&mut self, pts: &[V], col: V, mat: Mat, emit: f32) {
        if pts.len() < 3 { return }
        let id = self.part();
        for k in 1..pts.len() - 1 {
            let n = (pts[k] - pts[0]).cross(pts[k + 1] - pts[0]);
            if n.len() < 1e-10 { continue }
            self.raw([pts[0], pts[k], pts[k + 1]], [n.norm(); 3], [[0.5, 0.5], [0., 0.], [1., 0.]], col, mat, 0, id, emit);
        }
    }
}

/// A cloth hanging round the y axis: (height, radius) rings from the top down, its lower edge torn into points.
fn cloak(b: &mut Build, rings: &[(f32, f32)], col: V, jag: f32, t: f32, seed: i32) {
    const N_: usize = 30;
    let id = b.part();
    let ring = |i: usize, k: usize| {
        let (mut y, mut r) = rings[i];
        let kk = k % N_;
        let a = kk as f32 / N_ as f32 * 6.2832;
        let low = i as f32 / (rings.len() - 1) as f32;
        r *= 1. + (if kk % 2 == 0 { 0.10 } else { -0.05 }) * low + 0.055 * low * (t * 2.6 + a * 3. + seed as f32).sin();
        if i == rings.len() - 1 { y += if kk % 2 == 0 { -jag * (0.4 + 0.9 * hash(kk as i32, seed, 3)) } else { jag * (0.5 + hash(kk as i32, seed, 4)) } }
        v(a.sin() * r, y, a.cos() * r * 0.82)
    };
    for i in 0..rings.len() - 1 {
        for k in 0..N_ {
            let (p, q, r, o) = (ring(i, k), ring(i, k + 1), ring(i + 1, k + 1), ring(i + 1, k));
            let n = |p: V| v(p.0, 0.12, p.2 / 0.67).norm();
            let (u0, u1) = (k as f32 / N_ as f32, (k + 1) as f32 / N_ as f32);
            let (w0, w1) = (i as f32 / rings.len() as f32, (i + 1) as f32 / rings.len() as f32);
            b.raw([p, q, r], [n(p), n(q), n(r)], [[u0, w0], [u1, w0], [u1, w1]], col, Mat::Cloth, 0, id, 0.);
            b.raw([p, r, o], [n(p), n(r), n(o)], [[u0, w0], [u1, w1], [u0, w1]], col, Mat::Cloth, 0, id, 0.);
        }
    }
}

fn batti(b: &mut Build, n: &N, t: f32) {
    let pose = n.s("pose", "stand");
    let poses = ["stand", "hush", "point", "hold", "cower", "up", "sleep"];
    n.get("pose").bad_unless(poses.contains(&pose), "stand, hush, point, hold, cower, up or sleep");
    let lit = n.f("light", 1.);
    let eyes = n.s("eyes", "open");
    let turn = n.f("look", 0.).to_radians();
    let cower = if pose == "cower" { 1. } else { 0. };
    let shake = cower * (t * 31.).sin() * 0.008;
    let breathe = (t * 2.1).sin() * 0.008;
    let indigo = v(0.115, 0.085, 0.235);
    let dark = v(0.055, 0.040, 0.095);
    let rust = v(0.56, 0.115, 0.075);
    let skin = v(0.13, 0.085, 0.12);
    b.shadow(v(0., 0., 0.), 0.46);
    b.push(v(shake, 0., 0.), 0., 0., 0.86);
    b.rimming = true;
    // under robe, then the torn cloak over it
    cloak(b, &[(0.80, 0.14), (0.40, 0.21), (0.05, 0.30)], dark, 0.03, t, 2);
    cloak(b, &[(1.10, 0.19), (0.88, 0.26), (0.58, 0.29), (0.24, 0.41)], indigo, 0.12, t, 9);
    for x in [-1f32, 1.] { b.ball(v(x * 0.11, 0.035, 0.09), v(0.07, 0.035, 0.12), dark, Mat::Flat, 0.) }
    // the sash, with two tails that stir
    b.lathe(v(0., 0., 0.), &[(0.282, 0.60), (0.272, 0.69)], 28, rust, Mat::Cloth, 0.);
    for (k, x) in [(0, -0.03f32), (1, 0.07)] {
        let sw = (t * 2.3 + k as f32 * 2.).sin() * 0.03;
        b.cut(&[v(x, 0.62, 0.26), v(x + 0.065, 0.61, 0.255), v(x + 0.09 + sw, 0.25 - 0.06 * k as f32, 0.40), v(x + 0.045 + sw, 0.30 - 0.06 * k as f32, 0.40), v(x - 0.005 + sw, 0.23 - 0.06 * k as f32, 0.40)], rust * 0.86, Mat::Cloth, 0.);
    }
    b.disc(v(0., 0.645, 0.268), (0., 0.), (0.045, 0.045), v(0.86, 0.62, 0.22), Mat::Flat, 0.);
    // collar of cut blades, two layers; the outer ones stick out past the shoulders
    let rise = 0.07 * cower;
    for layer in 0..2 {
        let count = if layer == 0 { 13 } else { 11 };
        for i in 0..count {
            let a = (i as f32 + 0.5) / count as f32 * 6.2832 + layer as f32 * 0.24;
            let (sn, cs) = a.sin_cos();
            let (r0, y0) = (0.15 + 0.02 * layer as f32, 1.12 - 0.035 * layer as f32 + rise);
            let side = sn.abs();
            let tip = v(sn * (0.31 + 0.20 * side * side - 0.05 * layer as f32), 0.87 - 0.05 * layer as f32 + 0.20 * side.powi(6) * (1 - layer) as f32 + rise + 0.012 * (t * 2.8 + a).sin(), cs * (0.30 - 0.04 * layer as f32));
            let across = v(cs, 0., -sn) * 0.085;
            let root = v(sn * r0, y0, cs * r0 * 0.9);
            let c = if layer == 0 { if i % 2 == 0 { indigo * 1.35 } else { dark * 1.4 } } else if i % 2 == 0 { rust * 0.9 } else { indigo };
            b.cut(&[root - across * 0.7, mixv(root, tip, 0.55) - across * 0.8, tip, mixv(root, tip, 0.55) + across * 0.8, root + across * 0.7], c, Mat::Cloth, 0.);
        }
    }
    // two tall collar points behind the head
    for x in [-1f32, 1.] { b.cut(&[v(x * 0.08, 1.08 + rise, -0.07), v(x * 0.34, 1.47 + rise * 2., -0.16), v(x * 0.25, 1.04 + rise, -0.10)], rust * 0.75, Mat::Cloth, 0.) }
    // the head
    let hy = 1.33 + breathe - 0.10 * cower;
    b.push(v(0., hy, 0.02), turn, (t * 1.3).sin() * 0.03 + 0.13 * cower, 1.);
    let flick = 1. + 0.09 * (noise(v(t * 9., 0.3, 0.)) - 0.5);
    let paper = mixv(v(0.13, 0.12, 0.23), v(0.82, 0.60, 0.34), lit) * flick;
    b.ball(v(0., 0., 0.), v(0.200, 0.250, 0.195), paper, Mat::Ribs, 0.18 * lit);
    // the iron cage round the paper
    for k in 0..8 {
        let a = (k as f32 + 0.5) * 0.7854;
        if a.cos() > 0.85 { continue }
        let p = |q: f32| { let y = (q - 0.5) * 0.47; let r = (1. - (y / 0.24).powi(2)).max(0.04).sqrt(); v(a.sin() * 0.222 * r, y, a.cos() * 0.212 * r) };
        for j in 0..7 { b.rod(p(j as f32 / 7.), p((j + 1) as f32 / 7.), 0.0085, 0.0085, INK, Mat::Flat) }
    }
    b.lathe(v(0., 0., 0.), &[(0.10, 0.195), (0.255, 0.215), (0.115, 0.275), (0.055, 0.34), (0.002, 0.355)], 10, dark, Mat::Flat, 0.);
    for x in [-1f32, 1.] {
        b.rod(v(x * 0.23, 0.22, 0.), v(x * 0.34, 0.265, 0.), 0.022, 0.014, dark, Mat::Flat);
        b.rod(v(x * 0.34, 0.265, 0.), v(x * 0.365, 0.37, 0.), 0.014, 0.003, dark, Mat::Flat);
    }
    b.disc(v(0., 0.40, 0.), (0.030, 0.030), (0.052, 0.052), dark, Mat::Flat, 0.);
    b.lathe(v(0., 0., 0.), &[(0.002, -0.30), (0.085, -0.27), (0.13, -0.205)], 10, dark, Mat::Flat, 0.);
    // slit eyes, slanted down to the middle
    let blink = (t * 0.9 + 0.3).fract() < 0.035 && eyes == "open";
    let open = match eyes { "wide" => 1.45, "shut" => 0.10, "narrow" => 0.55, _ if blink => 0.12, _ => 1. };
    let eye = if lit > 0.5 { v(1.0, 0.50, 0.08) } else { v(0.62, 1.0, 0.86) };
    for x in [-1f32, 1.] {
        b.push(v(x * 0.080, 0.012, 0.207), (x * 0.080 / 0.215f32).asin() * 0.85, 0., 1.);
        let shape = |g: f32, h: f32, z: f32| [v(-x * 0.058 * g, -0.022 * h, z), v(-x * 0.012 * g, -0.031 * h, z), v(x * 0.052 * g, 0.004 * h, z), v(x * 0.068 * g, 0.046 * h, z), v(x * 0.008 * g, 0.022 * h, z)];
        b.cut(&shape(1.45, open * 1.60 + 0.24, 0.004), INK, Mat::Glow, 0.);
        b.cut(&shape(1.0, open, 0.012), eye, Mat::Glow, 1.5);
        if eyes != "shut" { b.disc(v(x * 0.002, -0.002, 0.018), (0., 0.), (0.007, (0.019 * open).min(0.021)), if lit > 0.5 { v(1.0, 0.98, 0.80) } else { INK }, Mat::Glow, 0.8) }
        b.pop();
    }
    if lit > 0.05 { b.lamp(v(0., 0., 0.32), v(1.0, 0.50, 0.16) * (0.80 * lit * flick), 1.7) }
    b.pop();
    // arms: wide sleeves, long dark fingers
    let staff_at = v(-0.50, 0., 0.10);
    let holds_staff = !matches!(pose, "cower" | "up" | "sleep");
    for x in [-1f32, 1.] {
        let sh = v(x * 0.20, 0.98, 0.02);
        let right = x > 0.;
        let sway = (t * 1.7 + x).sin() * 0.014;
        let mut h = if !right && holds_staff { v(-0.465, 0.86 + sway, 0.14) } else { v(x * 0.40, 0.56 + sway, 0.14) };
        match pose {
            "hush" if right => h = v(0.045, 1.165, 0.36),
            "point" if right => h = v(0.64, 1.10 + sway, 0.22),
            "hold" if right => h = v(0.46, 0.92 + sway, 0.34),
            "up" => h = v(x * 0.55, 1.38 + sway * 2., 0.12),
            "cower" => h = v(x * 0.19, 1.08, 0.36),
            _ => {}
        }
        let el = match pose { "hush" if right => v(0.38, 0.86, 0.26), "cower" => v(x * 0.36, 0.76, 0.20), _ => (sh + h) * 0.5 + v(x * 0.09, -0.06, 0.) };
        b.rod(sh, el, 0.075, 0.070, indigo, Mat::Cloth);
        b.rod(el, mixv(el, h, 0.80), 0.065, 0.100, indigo, Mat::Cloth);
        let d = (h - el).norm();
        if pose == "hush" && right { b.ball(h, v(0.045, 0.045, 0.045), skin, Mat::Flat, 0.); b.rod(h, h + v(-0.022, 0.135, 0.01), 0.017, 0.007, skin, Mat::Flat) }
        else if !right && holds_staff { b.ball(h, v(0.048, 0.048, 0.048), skin, Mat::Flat, 0.) }
        else { hand(b, h, v(d.0, d.1, 0.02), 0.17, skin, if pose == "point" { 0.0 } else { 0.35 }) }
        if pose == "hold" && right { lantern(b, h + v(0.02, -0.22, 0.02), 0.085, 1., t) }
    }
    if holds_staff {
        let wood = v(0.20, 0.105, 0.065);
        let pts = [v(0.02, 0.02, 0.), v(-0.01, 0.55, 0.), v(0.025, 1.05, 0.), v(0., 1.55, 0.), v(0.02, 1.76, 0.), v(0.10, 1.87, 0.), v(0.20, 1.84, 0.), v(0.22, 1.73, 0.)];
        for (i, w) in pts.windows(2).enumerate() { b.rod(staff_at + w[0], staff_at + w[1], 0.022 - 0.0012 * i as f32, 0.022 - 0.0012 * (i + 1) as f32, wood, Mat::Wood) }
        let sw = (t * 2.4).sin() * 0.035;
        let hang = staff_at + v(0.22 + sw, 1.60, 0.02);
        b.rod(staff_at + v(0.22, 1.73, 0.), hang, 0.004, 0.004, INK, Mat::Flat);
        b.lathe(hang + v(0., -0.09, 0.), &[(0.062, 0.), (0.05, 0.045), (0.028, 0.085), (0.002, 0.095)], 14, v(0.80, 0.56, 0.20), Mat::Flat, 0.);
        let tip = (t * 3.1).sin() * 0.04;
        b.cut(&[staff_at + v(-0.02, 1.52, 0.03), staff_at + v(0.06, 1.52, 0.03), staff_at + v(0.085 + tip, 1.22, 0.04), staff_at + v(0.04 + tip, 1.25, 0.04), staff_at + v(-0.005 + tip, 1.21, 0.04)], CREAM, Mat::Paper, 0.);
        b.disc(staff_at + v(0.027 + tip * 0.5, 1.40, 0.045), (0., 0.), (0.018, 0.026), rust, Mat::Flat, 0.);
    }
    b.rimming = false;
    b.pop();
}

fn lantern(b: &mut Build, m: V, r: f32, lit: f32, t: f32) {
    let flick = 1. + 0.08 * (noise(v(t * 11., m.0 * 7., 0.)) - 0.5);
    let col = mixv(v(0.36, 0.30, 0.28), v(1.0, 0.78, 0.44), lit) * flick;
    b.ball(m, v(r, r * 1.2, r), col, Mat::Ribs, 0.8 * lit);
    let d = v(0.09, 0.05, 0.06);
    b.lathe(m, &[(r * 0.62, r * 1.02), (r * 0.6, r * 1.30), (0.002, r * 1.32)], 16, d, Mat::Flat, 0.);
    b.lathe(m, &[(0.002, -r * 1.32), (r * 0.6, -r * 1.30), (r * 0.62, -r * 1.02)], 16, d, Mat::Flat, 0.);
    b.rod(m + v(0., -r * 1.3, 0.), m + v(0., -r * 2.1, 0.), r * 0.14, r * 0.05, v(0.86, 0.42, 0.16), Mat::Flat);
    if lit > 0.05 { b.lamp(m + v(0., 0., r), v(1.0, 0.60, 0.24) * (0.9 * lit * flick), r * 14.) }
}

/// A roll of paper seen end on: the spiral of its layers, the printed outside, and a tail on the floor.
#[allow(clippy::too_many_arguments)]
fn coil(b: &mut Build, m: V, r: f32, turns: f32, w: f32, spin: f32, col: V) {
    let steps = (turns * 30.) as usize;
    let r0 = r * 0.16;
    let gap = (r - r0) / turns;
    let th = gap * 0.66;
    let at = |i: usize| { let q = i as f32 / steps as f32; let a = q * turns * 6.2832 + spin - (turns * 6.2832 + 1.5708); (r0 + (r - r0 - th) * q, a) };
    let (wall, end) = (b.part(), b.part());
    for i in 0..steps {
        let (ra, aa) = at(i);
        let (rb, ab) = at(i + 1);
        let p = |rr: f32, a: f32, z: f32| m + v(a.cos() * rr, a.sin() * rr, z);
        let (u0, u1) = (i as f32 / steps as f32 * turns * 2.2, (i + 1) as f32 / steps as f32 * turns * 2.2);
        // the outside of this layer, then its cut edge
        b.face([p(ra + th, aa, -w * 0.5), p(ra + th, aa, w * 0.5), p(rb + th, ab, w * 0.5), p(rb + th, ab, -w * 0.5)], [[u0, 0.], [u0, 1.], [u1, 1.], [u1, 0.]], col, Mat::Print, 0, wall, 0.);
        b.face([p(ra, aa, w * 0.5), p(ra + th, aa, w * 0.5), p(rb + th, ab, w * 0.5), p(rb, ab, w * 0.5)], [[0., 0.], [1., 0.], [1., 1.], [0., 1.]], col * 1.06, Mat::Paper, 0, end, 0.);
    }
    b.disc(m + v(0., 0., -w * 0.4), (0., 0.), (r * 0.96, r * 0.96), col * 0.30, Mat::Flat, 0.);
}

fn pine(b: &mut Build, m: V, h: f32) {
    b.rod(m, m + v(0., h * 0.25, 0.), h * 0.035, h * 0.03, v(0.14, 0.09, 0.09), Mat::Flat);
    for i in 0..4 {
        let u = i as f32;
        let (y, r, tall) = (h * (0.17 + 0.19 * u), h * (0.27 - 0.045 * u), h * 0.27);
        b.lathe(m, &[(0.01, y), (r, y), (r * 0.35, y + tall * 0.65)], 14, v(0.07, 0.19, 0.24), Mat::Flat, 0.);
        b.lathe(m, &[(r * 0.355, y + tall * 0.64), (r * 0.001, y + tall)], 14, v(0.78, 0.85, 0.95), Mat::Flat, 0.);
    }
}

/// A cut-paper pine bough: flat clumps of needles on a dark branch.
fn bough(b: &mut Build, m: V, s: f32, col: V, seed: i32) {
    b.rod(m, m + v(s * 0.9, s * 0.10, 0.), s * 0.035, s * 0.012, col * 0.8, Mat::Flat);
    for i in 0..5 {
        let q = |k: i32| hash(i + seed * 7, k, 53);
        let c = m + v(s * (0.15 + 0.19 * i as f32), s * (0.06 + (q(1) - 0.35) * 0.30), 0.004 * i as f32);
        let pts: Vec<V> = (0..14).map(|k| { let a = k as f32 / 14. * 6.2832; let jag = if k % 2 == 0 { 1.0 } else { 0.62 }; c + v(a.cos() * s * 0.22 * jag, a.sin() * s * if a.sin() > 0. { 0.11 } else { 0.045 } * jag, 0.) }).collect();
        b.cut(&pts, col * (0.85 + 0.3 * q(2)), Mat::Flat, 0.);
    }
}
fn bamboo(b: &mut Build, m: V, tall: f32, col: V, seed: i32, t: f32) {
    let r = 0.032;
    for i in 0..((tall / 0.34) as i32 + 1) {
        let y = i as f32 * 0.34;
        b.rod(m + v(0., y + 0.012, 0.), m + v(0., y + 0.33, 0.), r, r * 0.95, col, Mat::Wood);
        b.lathe(m + v(0., y, 0.), &[(r * 1.25, 0.), (r * 1.25, 0.016)], 10, col * 0.6, Mat::Flat, 0.);
        let q = |k: i32| hash(i + seed * 13, k, 57);
        if q(0) < 0.65 {
            let dir = if q(1) < 0.5 { -1. } else { 1. };
            for k in 0..3 {
                let a = 0.25 - 0.45 * k as f32 + (t * 1.6 + q(2) * 6.).sin() * 0.06;
                let from = m + v(0., y + 0.01, 0.);
                let d = v(dir * a.cos(), a.sin(), 0.);
                let up = v(-d.1, d.0, 0.);
                b.cut(&[from, from + d * 0.14 + up * 0.028, from + d * 0.34, from + d * 0.14 - up * 0.028], col * (0.8 + 0.35 * q(3 + k)), Mat::Flat, 0.);
            }
        }
    }
}
/// A folding screen with painted paper leaves and pine boughs cut out on them.
fn paint_screen(b: &mut Build, n: &N, paper: V, t: f32) {
    let (panels, w, h) = (n.f("count", 4.).max(1.) as i32, n.f("wide", 0.62), n.f("tall", 2.25));
    let total = panels as f32 * w;
    for i in 0..panels {
        let x = -total * 0.5 + w * (i as f32 + 0.5);
        let fold = if i % 2 == 0 { 9f32 } else { -9. };
        b.push(v(x, 0., 0.), fold.to_radians(), 0., 1.);
        b.quad([v(-w * 0.5, 0.06, 0.), v(w * 0.5, 0.06, 0.), v(w * 0.5, h, 0.), v(-w * 0.5, h, 0.)], paper, Mat::Paint, n.f("glow", 0.12));
        let bar = v(0.20, 0.055, 0.055);
        for xx in [-0.5f32, 0.5] { b.boxx(v(xx * w, h * 0.5 + 0.03, 0.012), v(0.018, h * 0.5 - 0.03, 0.012), bar) }
        for y in [0.06, h] { b.boxx(v(0., y, 0.014), v(w * 0.5 + 0.015, 0.032, 0.014), bar) }
        let q = |k: i32| hash(i, k, 71);
        let ink = v(0.075, 0.045, 0.050);
        if n.b("trees", true) {
            b.rod(v(-w * 0.28 + q(1) * w * 0.3, 0.07, 0.03), v(-w * 0.1 + q(2) * w * 0.2, h * (0.55 + 0.2 * q(3)), 0.03), 0.030, 0.012, ink, Mat::Flat);
            for k in 0..3 { let side = if (k + i) % 2 == 0 { 1. } else { -1. }; b.push(v(0., h * (0.30 + 0.17 * k as f32 + 0.06 * q(4 + k)), 0.028 + 0.002 * k as f32), 0., 0., 1.); b.push(v(0., 0., 0.), if side < 0. { 3.14159 } else { 0. }, 0., 1.); bough(b, v(-0.04, 0., 0.), w * (0.46 + 0.16 * q(8 + k)), ink, i * 5 + k); b.pop(); b.pop(); }
        }
        b.pop();
    }
    let _ = t;
}

fn flame(b: &mut Build, m: V, h: f32, w: f32, col: V, emit: f32, t: f32, seed: f32) {
    let lean = (noise(v(t * 3.2 + seed, seed, 0.)) - 0.5) * w * 1.6;
    let hh = h * (0.85 + 0.3 * noise(v(t * 5. + seed * 3., 1., seed)));
    let id = b.part();
    let shape = [(0.0f32, 0.0f32), (0.55, 0.10), (0.50, 0.30), (0.30, 0.52), (0.34, 0.66), (0.12, 0.80), (0.0, 1.0), (-0.16, 0.72), (-0.22, 0.55), (-0.46, 0.38), (-0.55, 0.14)];
    let p = |i: usize| { let (x, y) = shape[i]; m + v(x * w + lean * y * y, y * hh, 0.) };
    let c = m + v(0., h * 0.22, 0.);
    for i in 0..shape.len() {
        let j = (i + 1) % shape.len();
        let n = v(0., 0., 1.);
        b.raw([c, p(i), p(j)], [n; 3], [[0.; 2]; 3], col, Mat::Glow, 0, id, emit);
    }
}
fn fire(b: &mut Build, m: V, s: f32, t: f32) {
    for i in 0..9 {
        let q = |k: i32| hash(i, k, 61);
        let x = (q(1) - 0.5) * s * 1.5;
        let z = (q(2) - 0.5) * s * 0.5;
        flame(b, m + v(x, 0., z - 0.02), s * (0.8 + 0.7 * q(3)) * (1. - (x / s).abs() * 0.5), s * 0.40, v(0.80, 0.18, 0.08), 0.5, t, i as f32);
        flame(b, m + v(x, 0., z), s * (0.55 + 0.45 * q(4)) * (1. - (x / s).abs() * 0.5), s * 0.28, v(0.98, 0.47, 0.09), 0.9, t, i as f32 + 20.);
        if i % 2 == 0 { flame(b, m + v(x * 0.6, 0., z + 0.02), s * (0.35 + 0.3 * q(5)), s * 0.18, v(1.0, 0.86, 0.38), 1.3, t, i as f32 + 40.) }
    }
    b.lamp(m + v(0., s * 0.5, s * 0.4), v(1.0, 0.45, 0.12) * (1.1 + 0.25 * noise(v(t * 8., 0., 0.))), s * 4.5);
}

/// A paper hand: a broad palm and long fingers spread flat to the lens, pointing along `d`.
fn hand(b: &mut Build, m: V, d: V, s: f32, col: V, curl: f32) {
    let d = d.norm();
    let mut side = d.cross(v(0., 0., 1.)).norm();
    if side.1 < 0. { side = -side }
    b.ball(m + d * (s * 0.10), v(s * 0.30, s * 0.30, s * 0.07), col, Mat::Flat, 0.);
    for i in 0..4 {
        let o = i as f32 - 1.5;
        let spread = d.rot(v(0., 0., 1.), o * 0.30 * if d.0 < 0. { -1. } else { 1. });
        let a = m + side * (s * o * 0.14) + d * (s * 0.20);
        let bend = a + spread * (s * (0.52 - 0.06 * o.abs()));
        let tip = bend + (spread * (1. - curl) - UP * curl).norm() * (s * 0.46);
        b.rod(a, bend, s * 0.082, s * 0.060, col, Mat::Flat);
        b.rod(bend, tip, s * 0.060, s * 0.008, col, Mat::Flat);
    }
    b.rod(m - side * (s * 0.16), m - side * (s * 0.52) + d * (s * 0.30), s * 0.095, s * 0.012, col, Mat::Flat);
}

const KINDS: [&str; 35] = ["batti", "coil", "roll", "scroll", "pile", "fire", "lantern", "candle", "clock", "door", "bed", "well", "rings", "ribbon", "tag", "shadow", "hands", "eyes", "word", "screen", "pine", "moon", "particles", "bar", "stack", "lens", "paint", "bamboo", "bough", "post", "shelf", "talisman", "pedestal", "log", "cloth"];

fn window(n: &N, key: &str, t: f32) -> Option<f32> {
    let q = n.get(key);
    if q.none() { return None }
    let a = q.nums();
    if a.len() < 2 { q.bad("[from, till] in seconds") }
    Some(ss(a[0], a[1].max(a[0] + 0.001), t))
}

const KEYS: [&str; 40] = ["trees", "kind", "at", "size", "turn", "roll", "t", "color", "pose", "light", "eyes", "look", "spin", "turns", "wide", "loop", "unroll", "count", "spread", "tall", "out", "hang", "from", "to", "over", "open", "under", "feet", "glow", "every", "path", "text", "fit", "sway", "strings", "reach", "far", "float", "what", "n"];

fn prop(b: &mut Build, n: &N, t: f32) {
    n.only(&KEYS);
    let kind = n.s("kind", "");
    n.get("kind").bad_unless(KINDS.contains(&kind), &format!("one of {}", KINDS.join(" ")));
    let start = n.f("t", -1.);
    if start >= 0. && t < start { return }
    // pops up with a little overshoot
    let pop = if start < 0. { 1. } else { let x = sat((t - start) / 0.28); 1. + 2.7 * (x - 1.).powi(3) + 1.7 * (x - 1.).powi(2) };
    if pop <= 0.01 { return }
    let at = n.v("at", v(0., 0., 0.));
    let s = n.f("size", 1.);
    let col = |d: V| { let q = n.get("color"); if q.none() { d } else { color_word(q.str()).unwrap_or_else(|| q.bad("\"#rrggbb\" or a colour name")) } };
    b.push(at, n.f("turn", 0.).to_radians(), n.f("roll", 0.).to_radians(), pop);
    let o = v(0., 0., 0.);
    match kind {
        "batti" => { b.push(o, 0., 0., s); batti(b, n, t); b.pop() }
        "coil" => {
            let r = 0.40 * s;
            let spin = -(t * n.f("spin", 0.25));
            coil(b, v(0., r, 0.), r, n.f("turns", 4.), n.f("wide", 0.42) * s, spin, col(CREAM));
            b.shadow(o, r * 1.3);
        }
        "roll" => {
            // a long coil of rolled paper lying on the floor, as a loop
            let r = n.f("loop", 0.55) * s;
            let tube = 0.13 * s;
            let grow = window(n, "unroll", t).unwrap_or(1.);
            let segs = 44;
            let count = ((segs as f32) * grow) as usize;
            let id = b.part();
            let mid = |i: usize| { let a = i as f32 / segs as f32 * 5.6 + 2.2; let rr = r * (1. - 0.22 * (i as f32 / segs as f32)); (v(a.cos() * rr, tube + 0.05 * s * (i as f32 * 0.31).sin().max(0.), a.sin() * rr * 0.6), v(-a.sin(), 0., a.cos() * 0.6).norm()) };
            for i in 0..count {
                let ((p, d), (q, e)) = (mid(i), mid(i + 1));
                for k in 0..14 {
                    let ring = |c: V, d: V, k: usize| { let a = k as f32 / 14. * 6.2832; let s1 = d.cross(UP).norm(); let s2 = s1.cross(d).norm(); let n = s1 * a.cos() + s2 * a.sin(); (c + n * tube, n) };
                    let (a0, a1, a2, a3) = (ring(p, d, k), ring(p, d, k + 1), ring(q, e, k + 1), ring(q, e, k));
                    let (u0, u1, w0, w1) = (i as f32 * 0.16, (i + 1) as f32 * 0.16, k as f32 / 14., (k + 1) as f32 / 14.);
                    let c = col(CREAM) * if i % 6 == 0 { 0.82 } else { 1. };
                    b.raw([a0.0, a1.0, a2.0], [a0.1, a1.1, a2.1], [[u0, w0 * 2.], [u0, w1 * 2.], [u1, w1 * 2.]], c, Mat::Print, 0, id, 0.);
                    b.raw([a0.0, a2.0, a3.0], [a0.1, a2.1, a3.1], [[u0, w0 * 2.], [u1, w1 * 2.], [u1, w0 * 2.]], c, Mat::Print, 0, id, 0.);
                }
            }
            let (p, d) = mid(count);
            let yaw = d.0.atan2(d.2);
            b.push(p, yaw, 0., 1.); coil(b, o, tube * 1.25, 3., tube * 0.5, 0., col(CREAM)); b.pop();
        }
        "scroll" => {
            let (len, r) = (0.36 * s, 0.065 * s);
            b.rod(v(-len * 0.5, r, 0.), v(len * 0.5, r, 0.), r, r, col(CREAM), Mat::Print);
            for x in [-1f32, 1.] { b.push(v(x * (len * 0.5 + r * 0.9), r, 0.), 1.5708 * x, 0., 1.); b.disc(o, (0., 0.), (r, r), col(CREAM), Mat::Rolled, 0.); b.pop() }
            b.rod(v(0., r, 0.), v(0.012 * s, r, 0.), r * 1.05, r * 1.05, v(0.70, 0.14, 0.12), Mat::Flat);
        }
        "pile" => {
            let (count, spread, tall) = (n.f("count", 46.) as i32, n.f("spread", 0.75) * s, n.f("tall", 0.55) * s);
            for i in 0..count {
                let q = |k: i32| hash(i, k, 91);
                let (a, d) = (q(1) * 6.283, q(2).sqrt());
                let y = (1. - d) * tall * (0.4 + 0.6 * q(3));
                let (len, r) = ((0.24 + 0.2 * q(4)) * s, (0.045 + 0.03 * q(5)) * s);
                b.push(v(a.cos() * d * spread, y, a.sin() * d * spread * 0.6), q(6) * 3.1416, (q(7) - 0.5) * 0.5, 1.);
                let c = col(CREAM) * (0.75 + 0.35 * q(8));
                b.rod(v(-len * 0.5, r, 0.), v(len * 0.5, r, 0.), r, r, c, Mat::Print);
                for x in [-1f32, 1.] { b.push(v(x * (len * 0.5 + r * 0.9), r, 0.), 1.5708 * x, 0., 1.); b.disc(o, (0., 0.), (r, r), c, Mat::Rolled, 0.); b.pop() }
                b.pop();
            }
            b.shadow(o, spread * 1.2);
        }
        "fire" => fire(b, o, 0.5 * s, t),
        "lantern" => {
            let lit = n.f("light", 1.);
            let sway = (t * 1.4 + at.0).sin() * 0.05;
            let hang = n.b("hang", false);
            b.push(o, 0., if hang { sway } else { 0. }, 1.);
            lantern(b, o, 0.13 * s, lit, t);
            if hang { b.rod(v(0., 0.17 * s, 0.), v(0., 2.5, 0.), 0.006, 0.006, v(0.45, 0.10, 0.09), Mat::Flat) }
            b.pop();
        }
        "candle" => {
            b.rod(o, v(0., 0.20 * s, 0.), 0.045 * s, 0.043 * s, v(0.85, 0.80, 0.70), Mat::Flat);
            let lit = n.f("light", 1.);
            let out = window(n, "out", t).unwrap_or(0.);
            if lit * (1. - out) > 0.05 {
                flame(b, v(0., 0.22 * s, 0.01), 0.14 * s, 0.07 * s, v(1.0, 0.62, 0.15), 1.4, t, 3.);
                b.lamp(v(0., 0.30 * s, 0.1), v(1.0, 0.55, 0.18) * (lit * (1. - out)), 2.2 * s);
            } else {
                for i in 0..14 { let q = i as f32 / 14.; b.ball(v((q * 9. + t * 2.).sin() * 0.03 * q, (0.22 + q * 0.5) * s, 0.), v(0.008, 0.02, 0.008), v(0.55, 0.60, 0.70) * (1. - q * 0.5), Mat::Glow, 0.) }
            }
            b.shadow(o, 0.08 * s);
        }
        "clock" => {
            let r = 0.5 * s;
            b.disc(v(0., 0., -0.02), (0., 0.), (r * 1.12, r * 1.12), v(0.16, 0.09, 0.08), Mat::Flat, 0.);
            b.disc(v(0., 0., 0.), (0., 0.), (r, r), CREAM, Mat::Paper, 0.25);
            b.disc(v(0., 0., 0.005), (r * 0.94, r * 0.94), (r * 0.97, r * 0.97), INK, Mat::Flat, 0.);
            for i in 0..12 { let a = i as f32 * 0.5236; b.push(v(a.sin() * r * 0.82, a.cos() * r * 0.82, 0.012), 0., -a, 1.); b.boxx(o, v(r * if i % 3 == 0 { 0.028 } else { 0.012 }, r * 0.075, 0.004), INK); b.pop() }
            let from = n.f("from", 1.);
            let h = mix(from, n.f("to", from), window(n, "over", t).unwrap_or(1.));
            for (a, len, w) in [(h * 0.5236, 0.48, 0.040), ((h.fract()) * 6.2832, 0.72, 0.022)] {
                b.push(v(0., 0., 0.03), 0., -a, 1.);
                b.boxx(v(0., r * len * 0.45, 0.), v(r * w, r * len * 0.55, 0.005), INK);
                b.pop();
            }
            b.disc(v(0., 0., 0.05), (0., 0.), (r * 0.07, r * 0.07), v(0.70, 0.14, 0.12), Mat::Flat, 0.);
        }
        "door" => {
            let (w, h) = (0.52 * s, 1.75 * s);
            let wood = col(v(0.34, 0.12, 0.11));
            let open = window(n, "over", t).unwrap_or(0.) * n.f("open", 0.);
            let light = { let q = n.get("glow"); if q.none() { v(0.25, 0.85, 0.75) } else { color_word(q.str()).unwrap_or_else(|| q.bad("a colour")) } };
            b.quad([v(-w, 0., -0.08), v(w, 0., -0.08), v(w, h, -0.08), v(-w, h, -0.08)], light * (0.10 + 0.45 * sat(open / 40.)), Mat::Glow, 0.);
            for x in [-1f32, 1.] { b.boxx(v(x * (w + 0.06 * s), h * 0.5, 0.), v(0.06 * s, h * 0.5, 0.09), INK * 1.6) }
            b.boxx(v(0., h + 0.07 * s, 0.), v(w + 0.17 * s, 0.07 * s, 0.11), INK * 1.6);
            b.push(v(-w, 0., 0.02), -open.to_radians(), 0., 1.);
            b.boxx(v(w, h * 0.5, 0.), v(w - 0.01, h * 0.5 - 0.02, 0.025), wood);
            for y in [0.28, 0.72] { b.boxx(v(w, h * y, 0.03), v(w * 0.68, h * 0.17, 0.006), wood * 0.78) }
            b.ball(v(2. * w - 0.09 * s, h * 0.5, 0.06), v(0.035, 0.035, 0.035), v(0.88, 0.66, 0.28), Mat::Flat, 0.);
            b.pop();
            let under = n.f("under", 0.);
            if under > 0. {
                b.quad([v(-w, 0.004, 0.06), v(w, 0.004, 0.06), v(w * 1.25, 0.004, 0.65), v(-w * 1.25, 0.004, 0.65)], light * 0.55 * under, Mat::Glow, 0.);
                b.lamp(v(0., 0.1, 0.4), light * under, 1.5);
            }
            // two feet standing in the light under the door
            if let Some(q) = window(n, "feet", t) {
                for x in [-1f32, 1.] { b.ball(v(x * 0.13 * s + (1. - q) * 1.2, 0.030, 0.12), v(0.095 * s, 0.040, 0.105), INK * 0.4, Mat::Glow, 0.) }
            }
            if open > 2. || under > 0. { b.lamp(v(0., h * 0.4, 0.25), light * (0.5 * sat(open / 40.)), 2.2) }
        }
        "bed" => {
            let w = v(0.30, 0.17, 0.11);
            b.boxx(v(0., 0.16, 0.), v(0.86, 0.07, 0.36), w);
            for x in [-0.82f32, 0.82] { for z in [-0.32f32, 0.32] { b.boxx(v(x, 0.08, z), v(0.04, 0.08, 0.04), w) } }
            b.boxx(v(-0.88, 0.38, 0.), v(0.035, 0.30, 0.38), w);
            b.boxx(v(0., 0.27, 0.), v(0.82, 0.05, 0.34), v(0.82, 0.78, 0.70));
            let breathe = (t * 2.4).sin() * 0.018;
            b.ball(v(0.16, 0.34, 0.), v(0.66, 0.20 + breathe, 0.36), col(v(0.16, 0.42, 0.46)), Mat::Quilt, 0.);
            b.ball(v(-0.62, 0.37, 0.), v(0.17, 0.08, 0.24), v(0.90, 0.88, 0.84), Mat::Flat, 0.);
            b.ball(v(-0.55, 0.50, 0.08), v(0.135, 0.135, 0.135), v(0.80, 0.56, 0.40), Mat::Flat, 0.);
            b.ball(v(-0.60, 0.545, 0.04), v(0.15, 0.125, 0.15), v(0.10, 0.07, 0.09), Mat::Flat, 0.);
            b.ball(v(-0.70, 0.50, 0.0), v(0.09, 0.09, 0.09), v(0.10, 0.07, 0.09), Mat::Flat, 0.);
            let hair = v(0.085, 0.055, 0.075);
            let face = |x: f32, y: f32| v(-0.55 + x, 0.50 + y, 0.212);
            for x in [-0.055f32, 0.050] { b.rod(face(x - 0.022, 0.004), face(x + 0.022, -0.004), 0.0065, 0.0065, INK, Mat::Flat); b.rod(face(x - 0.028, 0.043), face(x + 0.020, 0.040), 0.006, 0.004, hair, Mat::Flat) }
            b.ball(face(0.0, -0.028), v(0.018, 0.022, 0.018), v(0.74, 0.50, 0.35), Mat::Flat, 0.);
            b.rod(face(-0.020, -0.068), face(0.022, -0.070), 0.006, 0.006, v(0.55, 0.20, 0.20), Mat::Flat);
            b.disc(face(0.0, 0.066), (0., 0.), (0.012, 0.012), v(0.75, 0.10, 0.08), Mat::Glow, 0.);
            b.ball(v(-0.55, 0.615, 0.075), v(0.135, 0.050, 0.095), hair, Mat::Flat, 0.);
            b.rod(v(-0.69, 0.47, 0.12), v(-0.64, 0.36, 0.33), 0.045, 0.018, hair, Mat::Flat);
            b.shadow(o, 1.0);
        }
        "well" => {
            let r = 0.42 * s;
            let stone = v(0.34, 0.36, 0.44);
            for row in 0..3 { for i in 0..14 {
                let a = (i as f32 + 0.5 * (row % 2) as f32) * 0.4488;
                let k = 0.82 + 0.3 * hash(i, row, 5);
                b.push(v(a.sin() * r, 0.07 * s + row as f32 * 0.125 * s, a.cos() * r), a, 0., 1.);
                b.boxx(o, v(r * 0.205, 0.058 * s, 0.055 * s), stone * k);
                b.pop();
            } }
            b.lathe(o, &[(0.001, 0.22 * s), (r * 0.9, 0.22 * s)], 24, v(0.015, 0.02, 0.035), Mat::Glow, 0.);
            b.shadow(o, r * 1.5);
        }
        "rings" => {
            let every = n.f("every", 0.42);
            let c = col(v(0.55, 0.95, 0.90));
            for i in 0..6 {
                let age = t - i as f32 * every - n.f("from", 0.);
                if !(0. ..1.5).contains(&age) { continue }
                let r = (0.08 + age * 0.55) * s;
                let w = 0.030 * s * (1. - age / 1.5);
                b.disc(o + v(0., age * 0.18, 0.), (r - w, (r - w) * 0.72), (r, r * 0.72), c * (1. - age * 0.35), Mat::Glow, 0.4);
            }
        }
        "ribbon" => {
            let path: Vec<V> = n.get("path").items().iter().map(|p| p.v3()).collect();
            if path.len() < 2 { n.get("path").bad("two or more [x, y, z]") }
            let grow = window(n, "unroll", t).unwrap_or(1.);
            let w = n.f("wide", 0.24) * s * 0.5;
            let total = (path.len() - 1) as f32;
            let point = |q: f32| { let x = (q * total).min(total - 0.001).max(0.); let i = x as usize; let f = x - i as f32; let p = |k: isize| path[(i as isize + k).clamp(0, total as isize) as usize]; let (a, bb, c, d) = (p(-1), p(0), p(1), p(2)); bb + ((c - a) * f + (a * 2. - bb * 5. + c * 4. - d) * (f * f) + (bb * 3. - a - c * 3. + d) * (f * f * f)) * 0.5 };
            let steps = 60;
            let pts: Vec<(V, V)> = (0..=steps).map(|i| { let q = i as f32 / steps as f32 * grow; let p = point(q); let d = (point((q + 0.02).min(1.)) - point((q - 0.02).max(0.))).norm(); let mut side = d.cross(v(0., 0., 1.)).norm(); if side.1 < 0. { side = -side } (p + v(0., 0., 0.012 * (q * 11. + t * 2.).sin()), side * w) }).collect();
            let c = col(CREAM);
            // words are printed on it when it has any
            match n.get("text").j { J::Str(x) => match b.label_of(x) {
                Some(tex) => { let tw = b.texts[tex as usize].1.w as f32 / b.texts[tex as usize].1.h as f32; let long: f32 = (1..path.len()).map(|i| (path[i] - path[i - 1]).len()).sum(); let share = (tw * w * 1.7 / long.max(0.01)).min(0.96);
                    let from = 1. - share - 0.02;
                    let id = b.part();
                    for i in 0..steps {
                        let ((a, sa), (bb, sb)) = (pts[i], pts[i + 1]);
                        let u = |i: usize| (i as f32 / steps as f32 * grow - from) / share;
                        let lift = v(0., 0., 0.);
                        b.face([a - sa + lift, bb - sb + lift, bb + sb + lift, a + sa + lift], [[u(i), 1.15], [u(i + 1), 1.15], [u(i + 1), -0.15], [u(i), -0.15]], c, Mat::Label, tex, id, 0.15);
                    } }
                None => b.strip(&pts, c, Mat::Print, 0, 0.15) },
                _ => b.strip(&pts, c, Mat::Print, 0, 0.15) }
            let (p, _) = pts[steps];
            b.push(p, 0., 0., 1.); coil(b, o, w * 0.9, 2.5, w * 1.2, -t * 3., c); b.pop();
        }
        "tag" => {
            let text = n.s("text", "");
            let ratio = b.label_of(text).map_or(1., |x| b.texts[x as usize].1.w as f32 / b.texts[x as usize].1.h as f32);
            let h = (0.20 * s).min(n.f("fit", 0.86) / ratio.max(0.1));
            let sway = (t * 2.2 + at.0 * 3.).sin() * 0.04 * n.f("sway", 1.);
            let wide = ratio * h;
            b.push(o, 0., sway, 1.);
            b.boxx(v(0., 0., -0.03), v(wide * 0.5 + 0.05 * s, h * 0.62, 0.02), col(v(0.80, 0.56, 0.28)));
            b.words(v(0., 0., 0.0), h, text, INK, Mat::Cut, 0.);
            if n.b("strings", true) { for x in [-1f32, 1.] { b.rod(v(x * wide * 0.42, h * 0.6, -0.03), v(x * wide * 0.42, 2.6, -0.03), 0.006, 0.006, v(0.55, 0.12, 0.10), Mat::Flat) } }
            b.pop();
        }
        "shadow" => {
            // a tall black cut-out of a woman: long hair, a sari, arms that are too long
            let c = col(v(0.012, 0.010, 0.022));
            let reach = window(n, "reach", t).unwrap_or(0.);
            let sway = (t * 1.1).sin() * 0.03;
            b.push(o, 0., sway * 0.5, s);
            b.lathe(o, &[(0.30, 0.), (0.19, 0.55), (0.11, 0.98), (0.17, 1.20), (0.05, 1.34)], 20, c, Mat::Glow, 0.);
            b.ball(v(0.03, 1.47, 0.), v(0.125, 0.150, 0.08), c, Mat::Glow, 0.);
            b.ball(v(-0.07, 1.30, -0.02), v(0.15, 0.32, 0.06), c, Mat::Glow, 0.);
            b.ball(v(0.14, 1.52, -0.02), v(0.085, 0.085, 0.06), c, Mat::Glow, 0.);
            for x in [-1f32, 1.] {
                let sh = v(x * 0.15, 1.18, 0.);
                let el = v(x * (0.36 + 0.10 * reach), 0.86 + 0.18 * reach, 0.02);
                let hd = v(x * (0.44 + 0.28 * reach), 0.40 + 0.75 * reach, 0.06);
                b.rod(sh, el, 0.035, 0.022, c, Mat::Glow);
                b.rod(el, hd, 0.022, 0.014, c, Mat::Glow);
                for k in 0..4 { let a = (k as f32 - 1.5) * 0.35; let d = v(x * (a.cos() * (0.3 + 0.7 * reach) + 0.1), -1. + reach * 0.7 + a * 0.6 * x, 0.).norm(); b.rod(hd, hd + d * 0.17, 0.010, 0.002, c, Mat::Glow) }
            }
            if n.b("eyes", false) { for x in [-1f32, 1.] { b.disc(v(0.03 + x * 0.045, 1.48, 0.085), (0., 0.), (0.022, 0.011), v(0.75, 1.0, 0.9), Mat::Glow, 1.5) } }
            b.pop();
        }
        "hands" => {
            b.rimming = true;
            let reach = window(n, "reach", t).unwrap_or(1.);
            let from = n.v("from", v(0.9, 0., 0.));
            let c = col(v(0.035, 0.022, 0.06));
            for (i, (dy, dz, late)) in [(0.28f32, 0.0f32, 0.0f32), (-0.20, 0.08, 0.18), (0.05, -0.10, 0.34)].iter().enumerate() {
                if i as f32 >= n.f("count", 3.) { break }
                let q = sat((reach - late) / (1. - late));
                let q = q * q * (3. - 2. * q);
                let a = from + v(0., *dy, *dz);
                let tip = mixv(a, v(0., *dy * 0.5, *dz), q * n.f("far", 0.75));
                let wrist = mixv(a, tip, 0.9);
                let bend = mixv(a, wrist, 0.5) + v(0., (t * 3. + i as f32 * 2.).sin() * 0.05 + 0.07, 0.);
                b.rod(a, bend, 0.06 * s, 0.045 * s, c * 0.85, Mat::Flat);
                b.rod(bend, wrist, 0.045 * s, 0.035 * s, c, Mat::Flat);
                hand(b, wrist, tip - a, 0.40 * s, c, 0.10 + 0.25 * (t * 4. + i as f32).sin().abs());
            }
        }
        "eyes" => {
            let open = window(n, "open", t).unwrap_or(1.);
            let c = col(v(0.78, 1.0, 0.90));
            if open > 0.02 {
                for x in [-1f32, 1.] {
                    b.push(v(x * 0.13 * s, 0., 0.), 0., x * 0.28, 1.);
                    b.disc(o, (0., 0.), (0.085 * s, 0.033 * s * open), c, Mat::Glow, 1.5);
                    b.disc(v(0., 0., 0.004), (0., 0.), (0.012 * s, 0.028 * s * open), INK, Mat::Glow, 0.);
                    b.pop();
                }
            }
        }
        "word" => {
            let text = n.s("text", "");
            let float = n.f("float", 0.);
            let y = if float > 0. { ((t - start.max(0.)) * float * 0.25).fract() * 0.5 } else { 0. };
            b.words(v((y * 9.).sin() * 0.03 * float, y, 0.), 0.22 * s, text, col(CREAM), Mat::Cut, n.f("glow", 0.5));
        }
        "screen" => {
            let (w, h) = (n.f("wide", 1.5) * 0.5, n.f("tall", 2.1));
            let paper = col(v(0.16, 0.40, 0.44));
            b.quad([v(-w, 0., 0.), v(w, 0., 0.), v(w, h, 0.), v(-w, h, 0.)], paper, Mat::Paper, n.f("glow", 0.25));
            let bar = v(0.07, 0.04, 0.06);
            let (cols, rows) = ((w / 0.21).round().max(2.) as i32, (h / 0.35).round().max(2.) as i32);
            for i in 0..=cols { let x = -w + 2. * w * i as f32 / cols as f32; b.boxx(v(x, h * 0.5, 0.015), v(if i == 0 || i == cols { 0.04 } else { 0.010 }, h * 0.5, 0.012), bar) }
            for j in 0..=rows { let y = h * j as f32 / rows as f32; b.boxx(v(0., y, 0.018), v(w, if j == 0 || j == rows { 0.04 } else { 0.010 }, 0.012), bar) }
        }
        "pine" => pine(b, o, 2.0 * s),
        "moon" => {
            let r = 0.5 * s;
            let c = col(v(0.86, 0.90, 0.80));
            b.disc(o, (0., 0.), (r, r), c, Mat::Glow, n.f("glow", 0.35));
            for i in 0..6 { let q = |k: i32| hash(i, k, 13) - 0.5; b.disc(v(q(1) * r * 1.1, q(2) * r * 1.1, 0.01 + i as f32 * 0.002), (0., 0.), (r * (0.07 + 0.10 * (q(3) + 0.5)), r * (0.06 + 0.07 * (q(3) + 0.5))), c * 0.91, Mat::Glow, n.f("glow", 0.35)) }
        }
        "particles" => {
            let what = n.s("what", "dust");
            n.get("what").bad_unless(["snow", "ash", "embers", "dust", "paper"].contains(&what), "snow, ash, embers, dust or paper");
            let (count, w, h) = (n.f("count", 120.) as i32, n.f("wide", 2.4), n.f("tall", 2.8));
            for i in 0..count {
                let q = |k: i32| hash(i, k, 47);
                let (vy, r, c, e) = match what { "snow" => (-0.35, 0.010, v(0.90, 0.94, 1.0), 0.0), "embers" => (0.55, 0.008, v(1.0, 0.55, 0.14), 1.2), "ash" => (-0.12, 0.009, v(0.45, 0.42, 0.45), 0.0), "paper" => (-0.55, 0.035, CREAM, 0.1), _ => (0.04, 0.004, v(0.75, 0.70, 0.55), 0.4) };
                let y = (q(2) * h + t * vy * (0.6 + q(4))).rem_euclid(h);
                let x = (q(1) - 0.5) * w + (t * (0.7 + q(5)) + q(6) * 6.).sin() * 0.06;
                b.push(v(x, y, (q(3) - 0.5) * 1.6), (t * 2. + q(7) * 6.) * if what == "paper" { 1. } else { 0. }, t * q(8) * 3., 1.);
                let rr = r * s * (0.6 + 0.8 * q(9));
                b.face([v(-rr, -rr * 0.7, 0.), v(rr, -rr * 0.7, 0.), v(rr, rr * 0.7, 0.), v(-rr, rr * 0.7, 0.)], [[0.; 2]; 4], c, Mat::Glow, 0, 0, e);
                b.pop();
            }
        }
        "bar" => {
            let (w, h) = (0.52 * s, 0.075 * s);
            let from = n.f("from", 0.);
            let q = sat(mix(from, n.f("to", 1.), window(n, "over", t).unwrap_or(1.)));
            b.boxx(v(0., 0., -0.04), v(w + 0.06, h + 0.06, 0.02), v(0.10, 0.07, 0.10));
            b.boxx(v(0., 0., -0.01), v(w, h, 0.008), v(0.24, 0.20, 0.24));
            if q > 0.01 { b.quad([v(-w, -h, 0.012), v(-w + 2. * w * q, -h, 0.012), v(-w + 2. * w * q, h, 0.012), v(-w, h, 0.012)], col(v(0.95, 0.60, 0.16)), Mat::Glow, 0.3) }
            let text = n.s("text", "");
            if !text.is_empty() { b.words(v(0., h + 0.16 * s, 0.), 0.13 * s, text, CREAM, Mat::Cut, 0.5); }
        }
        "stack" => {
            let count = n.f("count", 12.) as i32;
            let shown = (window(n, "over", t).unwrap_or(1.) * count as f32).ceil() as i32;
            for i in 0..shown.min(count) {
                let q = |k: i32| hash(i, k, 17) - 0.5;
                b.push(v(q(1) * 0.05 * s, i as f32 * 0.075 * s, q(2) * 0.05 * s), q(3) * 0.6, 0., 1.);
                b.boxx(v(0., 0.036 * s, 0.), v(0.22 * s, 0.033 * s, 0.16 * s), col(CREAM) * (0.8 + 0.3 * (q(4) + 0.5)));
                b.pop();
            }
            b.shadow(o, 0.4 * s);
        }
        "lens" => {
            let r = 0.28 * s;
            let bob = (t * 1.8).sin() * 0.02;
            b.disc(v(0., bob, 0.), (r, r), (r * 1.16, r * 1.16), v(0.80, 0.55, 0.22), Mat::Flat, 0.);
            b.rod(v(r * 0.78, bob - r * 0.78, 0.), v(r * 1.75, bob - r * 1.75, 0.), r * 0.10, r * 0.13, v(0.40, 0.18, 0.12), Mat::Flat);
            let text = n.s("text", "");
            b.disc(v(0., bob, -0.03), (0., 0.), (r, r), v(0.13, 0.24, 0.30), Mat::Glow, 0.);
            if !text.is_empty() { b.words(v(0., bob, -0.005), r * 0.62, text, CREAM, Mat::Cut, 0.5); }
        }
        "paint" => paint_screen(b, n, col(v(0.74, 0.40, 0.10)), t),
        "bamboo" => { for i in 0..n.f("count", 3.) as i32 { let q = |k: i32| hash(i, k, 59) - 0.5; bamboo(b, v(i as f32 * 0.17 * s + q(1) * 0.08, 0., q(2) * 0.2), n.f("tall", 2.8), col(v(0.10, 0.17, 0.11)), i + (at.0 * 10.) as i32, t) } }
        "bough" => { b.push(o, 0., (t * 1.3 + at.0).sin() * 0.025, 1.); bough(b, o, s, col(v(0.050, 0.035, 0.045)), (at.0 * 7.) as i32); b.pop() }
        "post" => {
            let h = n.f("tall", 3.2);
            let w = 0.09 * s;
            b.boxx(v(0., h * 0.5, 0.), v(w, h * 0.5, w), col(v(0.135, 0.065, 0.055)));
            for y in [0.24, 1.55] { b.boxx(v(0., y, 0.), v(w * 1.18, 0.035, w * 1.18), v(0.50, 0.11, 0.08)) }
        }
        "shelf" => {
            let (w, rows) = (n.f("wide", 2.6) * 0.5, n.f("count", 5.) as i32);
            let wood = col(v(0.19, 0.10, 0.075));
            b.quad([v(-w, 0., -0.20), v(w, 0., -0.20), v(w, rows as f32 * 0.46 + 0.1, -0.20), v(-w, rows as f32 * 0.46 + 0.1, -0.20)], wood * 0.42, Mat::Wood, 0.);
            for j in 0..=rows { b.boxx(v(0., j as f32 * 0.46 + 0.05, 0.), v(w, 0.022, 0.16), wood) }
            for i in 0..=((w * 2. / 0.65) as i32) { b.boxx(v(-w + i as f32 * 0.65, rows as f32 * 0.23 + 0.05, 0.), v(0.025, rows as f32 * 0.23, 0.17), wood * 0.85) }
            for j in 0..rows {
                let y = j as f32 * 0.46 + 0.075;
                let mut x = -w + 0.08;
                let mut k = 0;
                while x < w - 0.10 {
                    let q = |m: i32| hash(j * 97 + k, m, 73);
                    if q(0) < 0.40 { let r = 0.055 + 0.035 * q(1); b.push(v(x + r, y + r, 0.08), 0., 0., 1.); b.disc(o, (0., 0.), (r, r), CREAM * (0.6 + 0.3 * q(2)), Mat::Rolled, 0.); b.pop(); x += r * 2.05 }
                    else if q(0) < 0.85 { let (tw, th) = (0.028 + 0.03 * q(3), 0.22 + 0.14 * q(4)); let c = [v(0.42, 0.12, 0.09), v(0.10, 0.22, 0.24), v(0.50, 0.36, 0.14), v(0.30, 0.27, 0.22)][(q(5) * 3.99) as usize]; b.boxx(v(x + tw, y + th * 0.5, 0.05), v(tw * 0.9, th * 0.5, 0.07), c); x += tw * 2.05 }
                    else { x += 0.09 }
                    k += 1;
                }
            }
        }
        "talisman" => {
            for i in 0..n.f("count", 3.) as i32 {
                let q = |k: i32| hash(i + (at.0 * 11.) as i32, k, 79);
                let x = i as f32 * 0.17 * s;
                let drop = q(1) * 0.28 * s;
                let sw = (t * 2.0 + q(2) * 6.).sin() * 0.03;
                b.rod(v(x, 1.4, 0.), v(x, -drop, 0.), 0.003, 0.003, v(0.45, 0.10, 0.08), Mat::Flat);
                b.cut(&[v(x - 0.045 * s, -drop, 0.01), v(x + 0.045 * s, -drop, 0.01), v(x + 0.045 * s + sw, -drop - 0.34 * s, 0.01), v(x + sw, -drop - 0.31 * s, 0.01), v(x - 0.045 * s + sw, -drop - 0.34 * s, 0.01)], col(CREAM * 0.92), Mat::Paper, 0.05);
                for k in 0..4 { let y = -drop - (0.05 + 0.062 * k as f32) * s; b.boxx(v(x + sw * (k as f32 / 4.), y, 0.016), v(0.022 * s * (0.6 + 0.6 * q(3 + k)), 0.009 * s, 0.002), v(0.55, 0.10, 0.07)) }
            }
        }
        "pedestal" => {
            let h = n.f("tall", 0.55) * s;
            let r = 0.14 * s;
            b.lathe(o, &[(r * 1.12, 0.), (r, 0.05), (r, h - 0.05), (r * 1.12, h)], 18, col(v(0.085, 0.045, 0.06)), Mat::Wood, 0.);
            b.lathe(o, &[(r * 1.02, h * 0.52), (r * 1.02, h * 0.70)], 18, v(0.55, 0.11, 0.08), Mat::Cloth, 0.);
            b.lathe(o, &[(r * 1.12, h), (0.002, h)], 18, v(0.62, 0.44, 0.22), Mat::Flat, 0.);
            b.rod(v(-r * 0.9, h + 0.055 * s, 0.), v(r * 0.9, h + 0.055 * s, 0.), 0.052 * s, 0.052 * s, CREAM, Mat::Print);
            b.rod(v(-0.012, h + 0.055 * s, 0.), v(0.012, h + 0.055 * s, 0.), 0.056 * s, 0.056 * s, v(0.66, 0.12, 0.09), Mat::Flat);
            b.shadow(o, r * 1.6);
        }
        "log" => {
            let r = 0.4 * s;
            b.disc(v(0., 0., 0.), (0., 0.), (r, r), col(v(0.70, 0.45, 0.22)), Mat::Grain, 0.08);
            b.disc(v(0., 0., -0.01), (r, r), (r * 1.09, r * 1.09), v(0.16, 0.09, 0.07), Mat::Flat, 0.);
        }
        "cloth" => {
            let (w, h) = (n.f("wide", 0.5) * 0.5, n.f("tall", 1.0));
            let c = col(v(0.46, 0.095, 0.075));
            let pts: Vec<(f32, f32)> = (0..=8).map(|i| { let q = i as f32 / 8.; (q * h, (t * 2.2 + q * 5. + at.0).sin() * 0.05 * q) }).collect();
            for p in pts.windows(2) { b.quad([v(-w + p[0].1, -p[0].0, p[0].1), v(w + p[0].1, -p[0].0, p[0].1), v(w + p[1].1, -p[1].0, p[1].1), v(-w + p[1].1, -p[1].0, p[1].1)], c, Mat::Cloth, 0.) }
            b.boxx(v(0., 0.015, 0.), v(w + 0.04, 0.02, 0.02), v(0.16, 0.08, 0.05));
        }
        _ => unreachable!(),
    }
    b.rimming = false;
    b.pop();
}

const SETS: [&str; 5] = ["hall", "wood", "snow", "void", "field"];

fn set(b: &mut Build, name: &str, tint: &str, t: f32) {
    let wall = match tint { "plum" => v(0.34, 0.075, 0.16), "amber" => v(0.74, 0.40, 0.085), "teal" => v(0.055, 0.22, 0.23), "night" => v(0.065, 0.075, 0.21), "red" => v(0.46, 0.055, 0.045), _ => v(0.055, 0.22, 0.23) };
    b.sky_top = v(0.012, 0.008, 0.024);
    b.sky_low = wall * 0.52;
    b.fog = v(0.030, 0.012, 0.022);
    b.fog_near = 4.6; b.fog_far = 12.5;
    b.key = v(-0.52, 0.66, 0.54).norm();
    b.shade = v(0.34, 0.27, 0.46);
    let floor = |b: &mut Build, col: V| { let id = b.part(); b.face([v(-7., 0., -6.), v(-7., 0., 7.), v(7., 0., 7.), v(7., 0., -6.)], [[-7., -6.], [-7., 7.], [7., 7.], [7., -6.]], col, Mat::Plank, 0, id, 0.) };
    let wood = v(0.255, 0.125, 0.085);
    // posts and a beam, the frame every room has
    let frame = |b: &mut Build, z: f32| {
        let c = v(0.115, 0.052, 0.048);
        for x in [-1.42f32, 1.42] { b.boxx(v(x, 1.7, z), v(0.085, 1.7, 0.085), c); for y in [0.22, 1.9] { b.boxx(v(x, y, z), v(0.10, 0.032, 0.10), v(0.46, 0.09, 0.065)) } }
        b.boxx(v(0., 2.66, z), v(3., 0.075, 0.07), c);
        b.boxx(v(0., 2.50, z), v(3., 0.022, 0.05), v(0.46, 0.09, 0.065));
    };
    match name {
        "hall" => {
            floor(b, wood);
            let z = -1.75;
            b.quad([v(-4., 0., z), v(4., 0., z), v(4., 3.6, z), v(-4., 3.6, z)], wall, Mat::Paint, 0.20);
            let bar = v(0.075, 0.032, 0.045);
            for i in -10..=10 { let x = i as f32 * 0.40; b.boxx(v(x, 1.8, z + 0.02), v(if i % 4 == 0 { 0.045 } else { 0.012 }, 1.8, 0.015), bar) }
            for j in 0..8 { b.boxx(v(0., 0.06 + j as f32 * 0.46, z + 0.03), v(4., if j == 0 || j == 5 { 0.055 } else { 0.012 }, 0.012), bar) }
            // painted boughs on the paper
            for (x, y, w, f) in [(-1.25f32, 1.75f32, 0.85f32, false), (1.30, 1.25, 0.90, true), (-1.0, 0.75, 0.6, false), (0.95, 2.15, 0.65, true)] {
                b.push(v(x, y, z + 0.012), if f { 3.14159 } else { 0. }, 0., 1.);
                bough(b, v(0., 0., 0.), w, v(0.080, 0.040, 0.046), (x * 3.) as i32);
                b.pop();
            }
            frame(b, -1.45);
        }
        "wood" => {
            floor(b, wood);
            let z = -1.75;
            b.quad([v(-4., 0., z - 0.03), v(4., 0., z - 0.03), v(4., 3.6, z - 0.03), v(-4., 3.6, z - 0.03)], INK, Mat::Flat, 0.);
            for i in -14..14 { let x = i as f32 * 0.29; let k = 0.75 + 0.40 * hash(i, 1, 9); b.quad([v(x + 0.008, 0., z), v(x + 0.282, 0., z), v(x + 0.282, 3.6, z), v(x + 0.008, 3.6, z)], v(0.235, 0.105, 0.085) * k, Mat::Wood, 0.) }
            for y in [0.20, 2.16] { b.boxx(v(0., y, z + 0.04), v(4., 0.04, 0.02), v(0.46, 0.085, 0.065)) }
            frame(b, -1.5);
        }
        "snow" => {
            let id = b.part();
            b.face([v(-14., 0., -14.), v(-14., 0., 7.), v(14., 0., 7.), v(14., 0., -14.)], [[-14., -14.], [-14., 7.], [14., 7.], [14., -14.]], v(0.40, 0.50, 0.70), Mat::Snow, 0, id, 0.);
            b.sky_top = v(0.010, 0.018, 0.055); b.sky_low = v(0.085, 0.16, 0.30); b.fog = v(0.055, 0.10, 0.21); b.fog_far = 17.; b.stars = 1.; b.shade = v(0.34, 0.36, 0.60);
            for i in 0..26 { let q = |k: i32| hash(i, k, 23); let x = (i as f32 - 12.5) * 0.40 + (q(1) - 0.5) * 0.5; pine(b, v(x, 0., -2.6 - q(2) * 4.5), 1.4 + q(3) * 1.6) }
        }
        "void" => {
            floor(b, wood * 0.72);
            b.sky_top = v(0.012, 0.006, 0.020); b.sky_low = wall * 0.62; b.fog = wall * 0.24; b.fog_near = 3.8; b.fog_far = 10.; b.stars = 0.8;
            for (x, z) in [(-1.35f32, -1.9f32), (1.45, -2.2)] { for i in 0..4 { bamboo(b, v(x + i as f32 * 0.16 - 0.24, 0., z - hash(i, 3, 61) * 0.5), 3.4, wall * 0.40 + v(0.01, 0.02, 0.01), i + (x * 5.) as i32, t) } }
        }
        _ => {
            floor(b, v(0.20, 0.24, 0.20));
            b.stars = 1.;
        }
    }
}

// ------------------------------------------------------------------ drawing
struct Cam { p: V, f: V, r: V, u: V, focal: f32 }
#[derive(Clone, Copy)]
struct Px { z: f32, tri: u32, b1: f32, b2: f32 }
struct Flat { x: [f32; 3], y: [f32; 3], iz: [f32; 3], w: [[f32; 2]; 3], tri: u32 }

fn threads() -> usize { std::thread::available_parallelism().map(|x| x.get()).unwrap_or(4) }
fn bands<T: Send>(buf: &mut [T], w: usize, rows: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    let work = std::sync::Mutex::new(buf.chunks_mut(w * rows).enumerate());
    std::thread::scope(|s| for _ in 0..threads() { s.spawn(|| loop { let next = work.lock().unwrap().next(); let Some((i, c)) = next else { break }; f(i * rows, c) }); });
}

/// Puts each triangle on the screen, cut where it passes behind the lens.
fn project(tris: &[Tri], c: &Cam, w: f32, h: f32) -> Vec<Flat> {
    const NEAR: f32 = 0.06;
    let mut out = Vec::with_capacity(tris.len());
    for (i, t) in tris.iter().enumerate() {
        let cs: Vec<(V, [f32; 2])> = (0..3).map(|k| { let d = t.p[k] - c.p; (v(d.dot(c.r), d.dot(c.u), d.dot(c.f)), [(k == 1) as i32 as f32, (k == 2) as i32 as f32]) }).collect();
        let mut poly: Vec<(V, [f32; 2])> = Vec::with_capacity(4);
        for k in 0..3 {
            let (a, b) = (cs[k], cs[(k + 1) % 3]);
            if a.0.2 >= NEAR { poly.push(a) }
            if (a.0.2 >= NEAR) != (b.0.2 >= NEAR) { let q = (NEAR - a.0.2) / (b.0.2 - a.0.2); poly.push((mixv(a.0, b.0, q), [mix(a.1[0], b.1[0], q), mix(a.1[1], b.1[1], q)])) }
        }
        for k in 1..poly.len().saturating_sub(1) {
            let q = [poly[0], poly[k], poly[k + 1]];
            let x = [0, 1, 2].map(|j| w * 0.5 + q[j].0.0 / q[j].0.2 * c.focal);
            let y = [0, 1, 2].map(|j| h * 0.5 - q[j].0.1 / q[j].0.2 * c.focal);
            if x.iter().all(|a| *a < 0.) || x.iter().all(|a| *a > w) || y.iter().all(|a| *a < 0.) || y.iter().all(|a| *a > h) { continue }
            out.push(Flat { x, y, iz: [0, 1, 2].map(|j| 1. / q[j].0.2), w: [q[0].1, q[1].1, q[2].1], tri: i as u32 });
        }
    }
    out
}

fn raster(flats: &[Flat], tris: &[Tri], texts: &[(String, Tex)], buf: &mut [Px], w: usize) {
    bands(buf, w, 48, |y0, rows| {
        let y1 = y0 + rows.len() / w;
        for f in flats {
            let miny = f.y[0].min(f.y[1]).min(f.y[2]);
            let maxy = f.y[0].max(f.y[1]).max(f.y[2]);
            if maxy < y0 as f32 || miny >= y1 as f32 { continue }
            let area = (f.x[1] - f.x[0]) * (f.y[2] - f.y[0]) - (f.x[2] - f.x[0]) * (f.y[1] - f.y[0]);
            if area.abs() < 1e-6 { continue }
            let t = &tris[f.tri as usize];
            let (xa, xb) = (f.x[0].min(f.x[1]).min(f.x[2]).floor().max(0.) as usize, (f.x[0].max(f.x[1]).max(f.x[2]).ceil().max(0.) as usize).min(w));
            let (ya, yb) = (miny.floor().max(y0 as f32) as usize, (maxy.ceil().max(0.) as usize).min(y1));
            for y in ya..yb {
                let py = y as f32 + 0.5;
                for x in xa..xb {
                    let px = x as f32 + 0.5;
                    let e = |a: usize, b: usize| ((f.x[b] - f.x[a]) * (py - f.y[a]) - (px - f.x[a]) * (f.y[b] - f.y[a])) / area;
                    let (l2, l0) = (e(0, 1), e(1, 2));
                    let l1 = 1. - l0 - l2;
                    if l0 < -1e-5 || l1 < -1e-5 || l2 < -1e-5 { continue }
                    let iz = l0 * f.iz[0] + l1 * f.iz[1] + l2 * f.iz[2];
                    let z = 1. / iz;
                    let p = &mut rows[(y - y0) * w + x];
                    if z >= p.z { continue }
                    let k = [l0 * f.iz[0] * z, l1 * f.iz[1] * z, l2 * f.iz[2] * z];
                    let b1 = k[0] * f.w[0][0] + k[1] * f.w[1][0] + k[2] * f.w[2][0];
                    let b2 = k[0] * f.w[0][1] + k[1] * f.w[1][1] + k[2] * f.w[2][1];
                    if t.mat == Mat::Cut {
                        let b0 = 1. - b1 - b2;
                        let u = t.uv[0][0] * b0 + t.uv[1][0] * b1 + t.uv[2][0] * b2;
                        let v_ = t.uv[0][1] * b0 + t.uv[1][1] * b1 + t.uv[2][1] * b2;
                        if texts[t.tex as usize].1.at(u, v_) < 0.45 { continue }
                    }
                    *p = Px { z, tri: f.tri, b1, b2 };
                }
            }
        }
    });
}

#[derive(Clone, Copy)]
struct Out { c: V, glow: V, n: V, z: f32, id: u32, rim: bool }

/// Depth as the key light sees it, for hard paper shadows.
struct ShadowMap { s: V, t: V, d: V, depth: Vec<f32> }
const SM: usize = 1024;
const SPAN: f32 = 7.0;
impl ShadowMap {
    fn to(&self, p: V) -> (f32, f32, f32) { ((p.dot(self.s) / SPAN + 0.5) * SM as f32, (p.dot(self.t) / SPAN + 0.5) * SM as f32, p.dot(self.d)) }
    fn of(tris: &[Tri], key: V) -> ShadowMap {
        let d = -key;
        let s = key.cross(UP).norm();
        let mut m = ShadowMap { s, t: s.cross(key).norm(), d, depth: vec![1e9; SM * SM] };
        for tri in tris {
            if matches!(tri.mat, Mat::Glow | Mat::Cut | Mat::Snow | Mat::Plank) { continue }
            let q = [m.to(tri.p[0]), m.to(tri.p[1]), m.to(tri.p[2])];
            let area = (q[1].0 - q[0].0) * (q[2].1 - q[0].1) - (q[2].0 - q[0].0) * (q[1].1 - q[0].1);
            if area.abs() < 1e-6 { continue }
            let (xa, xb) = (q[0].0.min(q[1].0).min(q[2].0).floor().max(0.) as usize, q[0].0.max(q[1].0).max(q[2].0).ceil().clamp(0., SM as f32) as usize);
            let (ya, yb) = (q[0].1.min(q[1].1).min(q[2].1).floor().max(0.) as usize, q[0].1.max(q[1].1).max(q[2].1).ceil().clamp(0., SM as f32) as usize);
            for y in ya..yb { for x in xa..xb {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let e = |a: usize, b: usize| ((q[b].0 - q[a].0) * (py - q[a].1) - (px - q[a].0) * (q[b].1 - q[a].1)) / area;
                let (l2, l0) = (e(0, 1), e(1, 2));
                let l1 = 1. - l0 - l2;
                if l0 < -0.01 || l1 < -0.01 || l2 < -0.01 { continue }
                let z = l0 * q[0].2 + l1 * q[1].2 + l2 * q[2].2;
                if z < m.depth[y * SM + x] { m.depth[y * SM + x] = z }
            } }
        }
        m
    }
    /// 1 in the light, 0 in shadow, softened over a few dots.
    fn lit(&self, p: V) -> f32 {
        let (x, y, z) = self.to(p);
        let mut k = 0.;
        for (dx, dy) in [(-2.5f32, -1.0f32), (1.0, -2.5), (2.5, 1.0), (-1.0, 2.5)] {
            let (i, j) = ((x + dx) as isize, (y + dy) as isize);
            k += if i < 0 || j < 0 || i >= SM as isize || j >= SM as isize || self.depth[j as usize * SM + i as usize] > z - 0.035 { 0.25 } else { 0. };
        }
        k
    }
}

/// Dashes of print on paper: `u` runs along the lines, `v` counts down them.
fn print(u: f32, v_: f32) -> f32 {
    // ruled columns of small marks that read as writing from a little way off
    let line = v_ * 11.;
    let (row, f) = (line.floor(), line.fract());
    if v_.fract() < 0.07 || v_.fract() > 0.93 { return if v_.fract() < 0.03 || v_.fract() > 0.97 { 0.55 } else { 1. } }
    if u.fract() < 0.05 || u.fract() > 0.95 { return 1. }
    let g = (u * 64. + row * 0.37).floor();
    let word = (u * 11. + row * 0.61).floor();
    if hash(word as i32, row as i32, 3) < 0.16 || (u * 11. + row * 0.61).fract() > 0.88 { return 1. }
    let (tall, low) = (0.20 + 0.20 * hash(g as i32, row as i32, 4), 0.26 + 0.18 * hash(g as i32, row as i32, 5));
    let x = (u * 64. + row * 0.37).fract();
    if f < low || f > low + tall + 0.16 || x > 0.72 { return 1. }
    if hash((u * 190.) as i32, (line * 5.) as i32, 6) < 0.30 { return 0.90 }
    0.30
}
fn shade(b: &Build, sm: &ShadowMap, t: &Tri, q: &Px, p: V, view: V, z: f32) -> Out {
    let (b1, b2) = (q.b1, q.b2);
    let b0 = 1. - b1 - b2;
    let uv = [t.uv[0][0] * b0 + t.uv[1][0] * b1 + t.uv[2][0] * b2, t.uv[0][1] * b0 + t.uv[1][1] * b1 + t.uv[2][1] * b2];
    let mut n = (t.n[0] * b0 + t.n[1] * b1 + t.n[2] * b2).norm();
    if n.dot(view) > 0. { n = -n }
    let mut col = t.col;
    let mut emit = t.emit;
    match t.mat {
        Mat::Paint => {
            // gold-leaf squares, water stains in three tones and a diagonal print hatch
            col = col * (0.90 + 0.20 * hash((p.0 / 0.19).floor() as i32, (p.1 / 0.19).floor() as i32, 11));
            let n1 = noise(v(p.0 * 2.4, p.1 * 1.7, p.2 * 2.4)) * 0.65 + noise(v(p.0 * 7.0, p.1 * 5.0, p.2 * 7.0)) * 0.35;
            if n1 > 0.60 { col = col * 1.28 } else if n1 < 0.40 { col = col * 0.64 }
            if ((p.0 + p.1) * 34.).rem_euclid(1.) < 0.22 && noise(v(p.0 * 1.3, p.1 * 1.3, 4.)) > 0.45 { col = col * 0.80 }
        }
        Mat::Wood => {
            let g = (uv[0] * 7. + noise(v(uv[0] * 3., uv[1] * 2.5, 0.)) * 2.6 + p.1 * 0.7).rem_euclid(1.);
            col = col * if g < 0.16 { 0.62 } else if g > 0.72 { 1.18 } else { 1. };
        }
        Mat::Cloth => {
            let fold = noise(v(uv[0] * 26., uv[1] * 2.2, 1.));
            col = col * if fold > 0.62 { 1.45 } else if fold < 0.38 { 0.62 } else { 1. };
            if noise(v(p.0 * 60., p.1 * 60., p.2 * 60.)) > 0.68 { col = col * 1.18 }
        }
        Mat::Grain => {
            let d = v(uv[0] - 0.5, uv[1] - 0.5, 0.).len() * 2.;
            let w = d * 13. + noise(v(uv[0] * 9., uv[1] * 9., 2.)) * 1.6;
            if w.fract() < 0.24 { col = col * 0.55 }
            if d > 0.88 { col = col * 0.40 }
            let a = (uv[1] - 0.5).atan2(uv[0] - 0.5);
            if (a * 2.3 + noise(v(d * 9., 0., 0.))).rem_euclid(1.) < 0.035 && d > 0.2 { col = col * 0.5 }
        }
        Mat::Plank => {
            let board = (uv[0] / 0.30).floor();
            let along = uv[1] + hash(board as i32, 0, 5) * 3.;
            col = col * (0.78 + 0.40 * hash(board as i32, (along / 1.6).floor() as i32, 7));
            let gap = (uv[0] / 0.30).fract();
            if !(0.035..0.965).contains(&gap) || (along / 1.6).fract() < 0.008 { col = col * 0.35 }
            let g = (uv[0] * 26. + noise(v(uv[0] * 4., uv[1] * 1.6, board)) * 3.).rem_euclid(1.);
            col = col * if g < 0.18 { 0.70 } else if g > 0.80 { 1.22 } else { 1. };
        }
        Mat::Print => col = col * print(uv[0], uv[1]),
        Mat::Rolled => { let d = v(uv[0] - 0.5, uv[1] - 0.5, 0.).len() * 2.; let a = (uv[1] - 0.5).atan2(uv[0] - 0.5) / 6.2832; if (d * 4.2 + a).fract() < 0.28 && d > 0.12 { col = col * 0.48 } }
        Mat::Ribs => { let r = (uv[1] * 11.).fract(); if r < 0.16 { col = col * 0.68 } let mid = 1. - (uv[1] - 0.5).abs() * 2.; col = col * v(0.78 + 0.28 * mid, 0.68 + 0.40 * mid, 0.62 + 0.46 * mid * mid) }
        Mat::Snow => { col = col * (0.88 + 0.22 * sat((noise(v(uv[0] * 0.9, uv[1] * 1.6, 0.)) - 0.35) * 2.2)) }
        Mat::Quilt => { let (x, y) = (uv[0] * 20., uv[1] * 12.); if (x.fract() - 0.5).abs() + (y.fract() - 0.5).abs() < 0.28 { col = mixv(col, CREAM, 0.55) } }
        Mat::Paper => col = col * (0.88 + 0.24 * noise(v(p.0 * 3.1, p.1 * 2.3, p.2 * 3.1))) * (0.96 + 0.08 * noise(v(p.0 * 31., p.1 * 17., p.2 * 31.))),
        Mat::Label => { let a = b.texts[t.tex as usize].1.at(uv[0], uv[1]); col = mixv(col, INK, a) }
        _ => {}
    }
    let mut out = col;
    if t.mat != Mat::Glow && t.mat != Mat::Cut {
        // three flat steps of the moon, then the lamps in steps of their own
        let k = n.dot(b.key);
        let step = (0.55 * ss(-0.05, 0.02, k) + 0.45 * ss(0.48, 0.55, k)) * sm.lit(p + n * 0.012);
        out = col * mixv(b.shade, v(1.00, 0.95, 0.88), step);
        // shadow side: the print hatch of a cut-paper poster
        if step < 0.2 && t.mat != Mat::Plank && (p.0 * 31. + p.1 * 43. + p.2 * 17.).rem_euclid(1.) < 0.20 { out = out * 0.82 }
        let mut add = v(0., 0., 0.);
        for l in &b.lamps {
            let d = l.p - p;
            let dist = d.len();
            if dist >= l.range { continue }
            let facing = n.dot(d * (1. / dist.max(1e-4)));
            let q = (1. - dist / l.range).powi(2) * sat(facing * 0.8 + 0.35) * 2.2;
            let steps = 0.34 * (ss(0.10, 0.14, q) + ss(0.34, 0.38, q) + ss(0.72, 0.76, q)) + q * 0.12;
            add += l.col * steps;
        }
        out = out + (col * 0.90 + v(0.035, 0.028, 0.02)) * add * 0.85;
        for (s, r) in &b.shadows {
            if p.1 > s.1 + 0.03 || p.1 < s.1 - 0.03 { continue }
            let d = ((p.0 - s.0).powi(2) + ((p.2 - s.2) * 1.35).powi(2)).sqrt() / r;
            if d < 1. { out = out * (0.48 + 0.52 * ss(0.72, 0.98, d)) }
        }
    }
    let mut glow = v(0., 0., 0.);
    if emit > 0. {
        let lifted = col * (1. + 0.30 * emit.min(1.));
        out = mixv(out, lifted, emit.min(1.));
        if t.mat == Mat::Paper { emit = 0. }
        glow = lifted * (emit - 0.35).max(0.);
    }
    let fog = sat((z - b.fog_near) / (b.fog_far - b.fog_near)) * 0.92;
    if t.mat != Mat::Glow || emit < 0.3 { out = mixv(out, b.fog, fog) }
    Out { c: out, glow, n, z, id: t.id as u32, rim: t.rim }
}

fn blur3(a: &mut Vec<V>, w: usize, h: usize, r: usize) {
    let mut t = vec![v(0., 0., 0.); w * h];
    for _ in 0..2 {
        for y in 0..h { let mut s = v(0., 0., 0.); let row = &a[y * w..(y + 1) * w]; for i in 0..=2 * r { s += row[i.saturating_sub(r).min(w - 1)] } for x in 0..w { t[y * w + x] = s * (1. / (2 * r + 1) as f32); s = s + row[(x + r + 1).min(w - 1)] - row[x.saturating_sub(r)] } }
        for x in 0..w { let mut s = v(0., 0., 0.); for i in 0..=2 * r { s += t[i.saturating_sub(r).min(h - 1) * w + x] } for y in 0..h { a[y * w + x] = s * (1. / (2 * r + 1) as f32); s = s + t[(y + r + 1).min(h - 1) * w + x] - t[y.saturating_sub(r) * w + x] } }
    }
}

fn box_blur(a: &[V], w: usize, h: usize, r: usize) -> Vec<V> { let mut c = a.to_vec(); blur3(&mut c, w, h, r); c }

fn draw(b: &Build, c: &Cam, ow: usize, oh: usize, focal_out: f32, focus: f32, fade: f32) -> Vec<u8> {
    let (w, h) = (ow * 2, oh * 2);
    let cam = Cam { p: c.p, f: c.f, r: c.r, u: c.u, focal: focal_out * 2. };
    let flats = project(&b.tri, &cam, w as f32, h as f32);
    let mut px = vec![Px { z: 1e9, tri: u32::MAX, b1: 0., b2: 0. }; w * h];
    raster(&flats, &b.tri, b.texts, &mut px, w);
    let sm = ShadowMap::of(&b.tri, b.key);
    let mut lit = vec![Out { c: v(0., 0., 0.), glow: v(0., 0., 0.), n: v(0., 0., 1.), z: 1e9, id: u32::MAX, rim: false }; w * h];
    bands(&mut lit, w, 32, |y0, rows| {
        for (i, o) in rows.iter_mut().enumerate() {
            let (x, y) = (i % w, y0 + i / w);
            let q = &px[y * w + x];
            let ray = cam.f + cam.r * ((x as f32 + 0.5 - w as f32 * 0.5) / cam.focal) + cam.u * ((h as f32 * 0.5 - y as f32 - 0.5) / cam.focal);
            if q.tri == u32::MAX {
                let d = ray.norm();
                let mut col = mixv(b.sky_low, b.sky_top, ss(-0.02, 0.42, d.1));
                let cloud = noise(v(d.0 * 4., d.1 * 11., 3.));
                if cloud > 0.56 { col = col * 1.22 }
                if b.stars > 0. {
                    let g = v(d.0.atan2(-d.2) * 170., d.1 * 170., 0.);
                    let (gx, gy) = (g.0.floor() as i32, g.1.floor() as i32);
                    if hash(gx, gy, 29) > 0.990 && d.1 > 0.06 { let r = v(g.0.rem_euclid(1.) - 0.5, g.1.rem_euclid(1.) - 0.5, 0.).len(); if r < 0.34 { col = col + v(0.8, 0.8, 0.85) * (b.stars * (1. - r * 2.)) } }
                }
                *o = Out { c: col, glow: v(0., 0., 0.), n: v(0., 0., 1.), z: 1e9, id: u32::MAX, rim: false };
            } else {
                let p = cam.p + ray * q.z;
                *o = shade(b, &sm, &b.tri[q.tri as usize], q, p, ray.norm(), q.z);
            }
        }
    });
    // ink lines, the shadow each cut-out throws on what is behind it, and the coloured edge on figures
    let k_ = w as f32 / 1440.;
    let at = |x: isize, y: isize| &lit[y.clamp(0, h as isize - 1) as usize * w + x.clamp(0, w as isize - 1) as usize];
    let lw = (3. * k_).round().max(1.) as isize;
    let off = |q: f32| (q * k_).round() as isize;
    let mut inked = vec![v(0., 0., 0.); w * h];
    bands(&mut inked, w, 32, |y0, rows| {
        for (i, o) in rows.iter_mut().enumerate() {
            let (x, y) = ((i % w) as isize, (y0 + i / w) as isize);
            let a = at(x, y);
            let mut col = a.c;
            // thrown shadow: something nearer up and to the left
            if a.glow.0 < 0.2 {
                let mut k = 0.;
                for (d, s) in [(9., 0.16f32), (18., 0.11), (30., 0.07)] { let q = at(x - off(d), y - off(d * 1.1)); if q.id != a.id && q.z < a.z - 0.09 { k += s } }
                col = col * (1. - k);
            }
            // rim: this dot belongs to a figure and just beyond it, up and to the right, there is something farther away
            if a.rim {
                let q = at(x + off(9.), y - off(6.));
                if !q.rim && q.z > a.z + 0.06 { col = mixv(col, b.rim, 0.92) }
                else { let q = at(x - off(6.), y - off(3.)); if !q.rim && q.z > a.z + 0.06 { col = mixv(col, b.rim * 0.55, 0.65) } }
            }
            let mut k: f32 = 0.;
            for (dx, dy) in [(lw, 0), (0, lw), (-lw, 0), (0, -lw)] {
                let q = at(x + dx, y + dy);
                // the line is drawn on the side that is behind, so that thin things keep their own colour
                if q.z > a.z + 1e-4 { continue }
                let gap = (a.z - q.z) / q.z.max(0.1);
                if q.id != a.id && gap > 0.004 { k = k.max(if gap > 0.02 { 1. } else { 0.8 }) }
                else if q.id == a.id && q.id != u32::MAX && (gap > 0.06 || a.n.dot(q.n) < 0.35) { k = k.max(0.65) }
            }
            *o = mixv(col, INK, k * if a.glow.0 > 0.5 { 0.25 } else { 0.96 });
        }
    });
    let mut img = vec![v(0., 0., 0.); ow * oh];
    let mut coc = vec![0f32; ow * oh];
    for y in 0..oh { for x in 0..ow {
        let i = y * 2 * w + x * 2;
        img[y * ow + x] = (inked[i] + inked[i + 1] + inked[i + w] + inked[i + w + 1]) * 0.25;
        let z = lit[i].z;
        coc[y * ow + x] = if z > 1e8 { 0.35 } else if z > focus { sat((z - focus - 0.75) / 2.2) * 0.85 } else { sat((focus - z - 1.35) / 0.9) };
    } }
    // the lens: what is well in front of or behind the subject goes soft
    let soft = box_blur(&img, ow, oh, (ow / 150).max(1));
    let mut coc3: Vec<V> = coc.iter().map(|&c| v(c, c, c)).collect();
    blur3(&mut coc3, ow, oh, (ow / 240).max(1));
    for i in 0..img.len() { img[i] = mixv(img[i], soft[i], coc3[i].0) }
    // light spills round what glows, close and wide
    let (gw, gh) = (ow / 4, oh / 4);
    let mut g = vec![v(0., 0., 0.); gw * gh];
    for y in 0..gh * 8 { for x in 0..gw * 8 { g[(y / 8) * gw + x / 8] += lit[y * w + x].glow * (1. / 64.) } }
    let wide = box_blur(&g, gw, gh, (gw / 12).max(1));
    blur3(&mut g, gw, gh, (gw / 60).max(1));
    for i in 0..g.len() { g[i] = g[i] * 0.8 + wide[i] * 1.1 }
    let k = 720. / ow as f32;
    let mut bytes = vec![0u8; ow * oh * 3];
    bands(&mut bytes, ow * 3, 16, |y0, rows| {
        for (i, o) in rows.chunks_mut(3).enumerate() {
            let (x, y) = (i % ow, y0 + i / ow);
            let (fx, fy) = ((x as f32 / 4. - 0.5).max(0.), (y as f32 / 4. - 0.5).max(0.));
            let (ix, iy) = ((fx as usize).min(gw - 1), (fy as usize).min(gh - 1));
            let (jx, jy) = ((ix + 1).min(gw - 1), (iy + 1).min(gh - 1));
            let glow = mixv(mixv(g[iy * gw + ix], g[iy * gw + jx], fx.fract()), mixv(g[jy * gw + ix], g[jy * gw + jx], fx.fract()), fy.fract());
            let mut c = img[y * ow + x];
            c = v(1. - (1. - sat(c.0)) * (1. - sat(glow.0 * 0.8)), 1. - (1. - sat(c.1)) * (1. - sat(glow.1 * 0.8)), 1. - (1. - sat(c.2)) * (1. - sat(glow.2 * 0.8)));
            // poster grade: deeper darks, warmer lights
            let s = |q: f32| mix(q, q * q * (3. - 2. * q), 0.45);
            c = v(s(c.0) * 1.03, s(c.1), s(c.2) * 0.97);
            // paper: a fixed grain, fibres and blotches, then darker toward the edges
            let (px_, py_) = (x as f32 * k, y as f32 * k);
            let grain = (hash((px_ / 1.4) as i32, (py_ / 1.4) as i32, 7) - 0.5) * 0.13 + (noise(v(px_ * 0.05, py_ * 0.34, 2.)) - 0.5) * 0.11 + (noise(v(px_ * 0.34, py_ * 0.05, 8.)) - 0.5) * 0.08 + (noise(v(px_ * 0.012, py_ * 0.012, 5.)) - 0.5) * 0.16;
            c = c * (1. + grain);
            let (dx, dy) = (x as f32 / ow as f32 - 0.5, y as f32 / oh as f32 - 0.5);
            c = c * (1. - 0.72 * sat((dx * dx * 1.7 + dy * dy) * 1.5 - 0.10)) * fade;
            o[0] = (sat(c.0) * 255. + 0.5) as u8;
            o[1] = (sat(c.1) * 255. + 0.5) as u8;
            o[2] = (sat(c.2) * 255. + 0.5) as u8;
        }
    });
    bytes
}

// ------------------------------------------------------------------ the film
pub struct Film<'a> { j: &'a J, fps: f32, size: (usize, usize), shots: Vec<(i32, i32, String)>, texts: Vec<(String, Tex)> }

/// The name of a text's picture: the same sum film.py works out.
fn sum(s: &str) -> u64 { s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)) }

fn read_pgm(path: &str) -> Option<Tex> {
    let b = std::fs::read(path).ok()?;
    let mut i = 0;
    let mut word = || { while i < b.len() && b[i].is_ascii_whitespace() { i += 1 } let s = i; while i < b.len() && !b[i].is_ascii_whitespace() { i += 1 } std::str::from_utf8(&b[s..i]).ok().map(|x| x.to_string()) };
    if word()? != "P5" { return None }
    let (w, h, _) = (word()?.parse::<usize>().ok()?, word()?.parse::<usize>().ok()?, word()?);
    let a = b.get(i + 1..i + 1 + w * h)?.to_vec();
    Some(Tex { w, h, a })
}

impl<'a> Film<'a> {
    pub fn load(j: &'a J, dir: &str) -> Film<'a> {
        let q = N::root(j);
        q.only(&["stage", "title", "size", "render", "fps", "shots", "captions", "caption_style", "titles", "overlay", "sound", "audio", "look"]);
        let fps = q.f("fps", 24.);
        let size = { let s = q.get("size"); if s.none() { (720, 1280) } else { let a = s.nums(); if a.len() != 2 || a[0] < 16. || a[1] < 16. { s.bad("[width, height]") } (a[0] as usize, a[1] as usize) } };
        let mut shots = vec![];
        let mut texts: Vec<(String, Tex)> = vec![];
        let mut t = 0.;
        for (i, s) in q.get("shots").items().iter().enumerate() {
            s.only(&["id", "len", "set", "tint", "cam", "props", "in", "out", "rim", "hush"]);
            let len = s.f("len", 2.);
            if !(0.2..=30.).contains(&len) { s.get("len").bad("0.2 to 30 seconds") }
            let name = s.s("set", "hall");
            s.get("set").bad_unless(SETS.contains(&name), "hall, wood, snow, void or field");
            let f0 = (t * fps as f64).round() as i32;
            t += len as f64;
            shots.push((f0, ((t * fps as f64).round() as i32).max(f0 + 1), s.s("id", &format!("s{}", i + 1)).to_string()));
            for p in s.get("props").items() {
                let w = p.get("text");
                if w.none() { continue }
                let text = w.str();
                if text.is_empty() || texts.iter().any(|x| x.0 == text) { continue }
                let path = format!("{dir}/out/paper/{:016x}.pgm", sum(text));
                match read_pgm(&path) { Some(tex) => texts.push((text.to_string(), tex)), None => w.bad("its picture is not made yet: run it through tools/film.py, which makes it") }
            }
        }
        if shots.is_empty() { q.bad("a film needs \"shots\"") }
        Film { j, fps, size, shots, texts }
    }

    /// One finished frame. The first few frames of a shot that names a way "in" are mixed with the end of the one before.
    pub fn frame(&self, fr: i32, w: usize, h: usize) -> Vec<u8> {
        let i = self.shots.iter().position(|s| fr >= s.0 && fr < s.1).unwrap_or(self.shots.len() - 1);
        let all = N::root(self.j).get("shots").items();
        let how = all[i].s("in", "");
        all[i].get("in").bad_unless(["", "cut", "fade", "whip", "tear", "punch", "rise"].contains(&how), "cut, fade, whip, tear, punch or rise");
        const LEN: f32 = 5.;
        let k = (fr - self.shots[i].0) as f32 / LEN;
        let new = self.shot(i, fr, w, h);
        if i == 0 || k >= 1. || !matches!(how, "whip" | "tear" | "rise") { return new }
        let old = self.shot(i - 1, self.shots[i - 1].1 - 1, w, h);
        let e = ss(0., 1., (k + 1. / LEN).min(1.));
        let mut out = new.clone();
        for y in 0..h { for x in 0..w {
            let o = (y * w + x) * 3;
            let px: [u8; 3] = match how {
                "whip" => {
                    // the two pictures slide past together, smeared along the way
                    let shift = (e * w as f32) as isize;
                    let blur = ((1. - (2. * e - 1.).abs()) * w as f32 * 0.16) as isize;
                    let mut sum = [0u32; 3];
                    for s in 0..25isize { let sx = x as isize + shift + blur * (s - 12) / 24; let src = if sx < w as isize { (&old, sx.max(0) as usize) } else { (&new, (sx - w as isize).clamp(0, w as isize - 1) as usize) }; let q = (y * w + src.1) * 3; for c in 0..3 { sum[c] += src.0[q + c] as u32 } }
                    [(sum[0] / 25) as u8, (sum[1] / 25) as u8, (sum[2] / 25) as u8]
                }
                "rise" | _ => {
                    // a torn sheet pulls across, its ragged pale edge leading
                    let rag = (noise(v(x as f32 * 22. / w as f32, y as f32 * 22. / w as f32, 1.)) - 0.5) * 0.10 + (noise(v(x as f32 * 90. / w as f32, y as f32 * 90. / w as f32, 2.)) - 0.5) * 0.025;
                    let (u, q) = (x as f32 / w as f32, y as f32 / h as f32);
                    let along = if how == "tear" { u * 0.75 + q * 0.25 } else { 1. - q };
                    let d = along + rag - (e * 1.25 - 0.12);
                    if d < 0. { [new[o], new[o + 1], new[o + 2]] } else if d < 0.035 { [226, 212, 176] } else if d < 0.055 { [old[o] / 3, old[o + 1] / 3, old[o + 2] / 3] } else { [old[o], old[o + 1], old[o + 2]] }
                }
            };
            out[o..o + 3].copy_from_slice(&px);
        } }
        out
    }

    fn shot(&self, i: usize, fr: i32, w: usize, h: usize) -> Vec<u8> {
        let all = N::root(self.j).get("shots").items();
        let s = &all[i];
        let (f0, f1, _) = &self.shots[i];
        let len = (f1 - f0) as f32 / self.fps;
        let t = (fr - f0) as f32 / self.fps;
        let mut b = Build { rimming: false, rim: v(1.0, 0.36, 0.14), tri: vec![], lamps: vec![], shadows: vec![], stack: vec![], id: 0, sky_top: v(0., 0., 0.), sky_low: v(0., 0., 0.), fog: v(0., 0., 0.), fog_near: 5., fog_far: 12., key: UP, shade: v(0.5, 0.5, 0.6), stars: 0., texts: &self.texts };
        set(&mut b, s.s("set", "hall"), s.s("tint", "teal"), t);
        if !s.get("rim").none() { let q = s.get("rim"); b.rim = color_word(q.str()).unwrap_or_else(|| q.bad("\"#rrggbb\" or a colour name")) }
        for p in s.get("props").items() { prop(&mut b, &p, t) }
        // the camera glides from where it starts to where it ends
        let c = s.get("cam");
        if !c.none() { c.only(&["from", "to", "look", "look_to", "fov", "fov_to", "shake", "roll"]) }
        let u = { let x = sat(t / len); 0.55 * x + 0.45 * (1. - (1. - x) * (1. - x)) };
        let from = c.v("from", v(0., 1.15, 4.2));
        let p = mixv(from, c.v("to", from), u);
        let look = c.v("look", v(0., 0.95, 0.));
        let mut tg = mixv(look, c.v("look_to", look), u);
        let sh = c.f("shake", 0.) * (1. - sat(t / 0.5)).powi(2);
        tg = tg + v((noise(v(t * 23., 1., 0.)) - 0.5) * sh, (noise(v(t * 19., 2., 0.)) - 0.5) * sh, 0.);
        let punch = if s.s("in", "") == "punch" { 1. - 0.16 * (1. - sat(t / 0.22)).powi(2) } else { 1. };
        let fov = (mix(c.f("fov", 34.), c.f("fov_to", c.f("fov", 34.)), u) * punch).to_radians();
        // never quite still: a slow hand-held drift
        let p = p + v((noise(v(t * 0.9 + i as f32 * 7., 0., 0.)) - 0.5) * 0.045, (noise(v(t * 1.1 + i as f32 * 3., 5., 0.)) - 0.5) * 0.030, 0.);
        let f = (tg - p).norm();
        let mut r = f.cross(UP).norm();
        let mut up = r.cross(f);
        let roll = c.f("roll", 0.).to_radians();
        if roll != 0. { let (sn, cs) = roll.sin_cos(); let (a, d) = (r, up); r = a * cs + d * sn; up = d * cs - a * sn }
        let cam = Cam { p, f, r, u: up, focal: h as f32 * 0.5 / (fov * 0.5).tan() };
        let mut fade = 1.;
        if s.s("in", "") == "fade" { fade *= sat(0.15 + t / 0.3) }
        if s.s("out", "") == "black" { fade *= sat((len - t) / 0.45) }
        let focal = cam.focal;
        draw(&b, &cam, w, h, focal, (tg - p).len(), fade)
    }

    /// reel FILM info | check | frames FROM TILL [STEP] [WxH]
    pub fn run(&self, a: &[String]) {
        let total = self.shots.last().map_or(0, |s| s.1);
        match a[2].as_str() {
            "info" => {
                let shots = self.shots.iter().map(|s| format!("[{},{},{}]", s.0, s.1, J::Str(s.2.clone()).dump())).collect::<Vec<_>>().join(",");
                println!("{{\"fps\":{},\"frames\":{total},\"size\":[{},{}],\"render\":[{},{}],\"shots\":[{shots}],\"film\":{}}}", self.fps, self.size.0, self.size.1, self.size.0, self.size.1, self.j.dump());
            }
            "check" => {
                // one frame of every shot is built, so a wrong word shows now and not during the render
                for s in &self.shots { self.frame((s.0 + s.1) / 2, 72, 128); }
                println!("{total} frames, {:.2} s, {} shots on the paper stage. Nothing suspicious.", total as f32 / self.fps, self.shots.len());
            }
            "frames" => {
                let n = |i: usize, d: i32| a.get(i).map(|s| s.parse().unwrap_or_else(|_| crate::json::fail("command", "frame numbers must be whole numbers"))).unwrap_or(d);
                let (s, e, st) = (n(3, 0), n(4, 1), n(5, 1).max(1));
                let (w, h) = a.get(6).map(|q| { let mut w = q.split('x').map(|x| x.parse::<usize>().unwrap_or(0)); (w.next().unwrap_or(0).max(16), w.next().unwrap_or(0).max(16)) }).unwrap_or(self.size);
                let mut o = std::io::stdout().lock();
                for fr in (s..e).step_by(st as usize) { if o.write_all(&self.frame(fr, w, h)).is_err() { return } }
            }
            x => crate::json::fail("command", &format!("\"{x}\" is not known for a paper film: use frames, check or info")),
        }
    }
}
