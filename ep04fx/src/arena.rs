//! Episode 4 world effects (world metres, Z up). Reuses the Episode 2/3 camera, row and colour code.
//!
//! `arena`    opaque backdrop: brass sky, 45 m stands, torn awnings, light beams, ~23,000 people
//! `sandwall` 15 m ejecta curtain, dust column and base surge lit from inside by the pod
//! `spray`    red sand thrown by a boot, slide, body or blow
//! `prints`   boot or three-toed prints pressed into the sand
//! `star`     falling star, white-out and after-glow
//! `glass`    crystal edges of an invisible force wall with sand sliding off it
//!
//! Every effect is a pure function of time: a frame rendered alone equals the same frame in a range.

use crate::effects::{cam_basis, fbm2, noise2, premul_to_straight_rgba, project_point, seg_dist, CamRow, Params};
use crate::m::*;
use std::f32::consts::{PI, TAU};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

const NEAR: f32 = 0.05;

// ---------------------------------------------------------------- arena plan (shared with ep04/assets/arena)
pub const R_FLOOR: f32 = 40.0;
pub const WALL_H: f32 = 6.0;
pub const R_TOP: f32 = 77.7;
pub const Z_TOP: f32 = 45.0;
const ARCHES: f32 = 72.0;
const STRIPS: f32 = 44.0;
/// Direction TOWARDS the low brass key light (+Y, a little right, 33 degrees up).
pub fn key_dir() -> V { v(0.25, 0.80, 0.545).norm() }
const SAND: V = v(0.265, 0.070, 0.042);

#[inline(always)]
fn hu(n: u32) -> f32 {
    let mut h = n.wrapping_mul(0x8da6b343);
    h = (h ^ (h >> 13)).wrapping_mul(0x5bd1e995);
    h ^= h >> 15;
    h = h.wrapping_mul(0x27d4eb2d);
    h ^= h >> 14;
    (h & 0x00ff_ffff) as f32 / 16_777_216.0
}
fn threads() -> usize { std::thread::available_parallelism().map(|x| x.get()).unwrap_or(2).min(3) }

/// Tileable 64^3 three-octave noise, sampled trilinearly. Built once.
const NV: usize = 64;
fn vol() -> &'static Vec<f32> {
    static T: OnceLock<Vec<f32>> = OnceLock::new();
    T.get_or_init(|| {
        let mut o = vec![0f32; NV * NV * NV];
        let mut amp = 0.5;
        for (oc, cell) in [16usize, 8, 4, 2].iter().enumerate() {
            let n = NV / cell;
            let h = |x: usize, y: usize, z: usize| hash((x % n) as i32, (y % n) as i32, (z % n) as i32 + 101 * oc as i32);
            for z in 0..NV { for y in 0..NV { for x in 0..NV {
                let (gx, gy, gz) = (x / cell, y / cell, z / cell);
                let q = |a: usize| { let t = (a % cell) as f32 / *cell as f32; t * t * (3. - 2. * t) };
                let (u, w, s) = (q(x), q(y), q(z));
                let a = mix(mix(h(gx, gy, gz), h(gx + 1, gy, gz), u), mix(h(gx, gy + 1, gz), h(gx + 1, gy + 1, gz), u), w);
                let b = mix(mix(h(gx, gy, gz + 1), h(gx + 1, gy, gz + 1), u), mix(h(gx, gy + 1, gz + 1), h(gx + 1, gy + 1, gz + 1), u), w);
                o[(z * NV + y) * NV + x] += amp * mix(a, b, s);
            }}}
            amp *= 0.55;
        }
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for &a in &o { lo = lo.min(a); hi = hi.max(a) }
        for a in &mut o { *a = (*a - lo) / (hi - lo) }
        o
    })
}
/// `p` in tiles: the pattern repeats every 1.0.
#[inline(always)]
fn tx(t: &[f32], p: V) -> f32 {
    let n = NV as f32;
    let (x, y, z) = (p.0 * n, p.1 * n, p.2 * n);
    let (fx, fy, fz) = (x.floor(), y.floor(), z.floor());
    let m = (NV - 1) as i32;
    let (ix, iy, iz) = (fx as i32, fy as i32, fz as i32);
    let (u, w, q) = (x - fx, y - fy, z - fz);
    let g = |a: i32, b: i32, c: i32| t[((((iz + c) & m) as usize) * NV + ((iy + b) & m) as usize) * NV + ((ix + a) & m) as usize];
    mix(mix(mix(g(0, 0, 0), g(1, 0, 0), u), mix(g(0, 1, 0), g(1, 1, 0), u), w),
        mix(mix(g(0, 0, 1), g(1, 0, 1), u), mix(g(0, 1, 1), g(1, 1, 1), u), w), q)
}

/// Premultiplied linear layer; `T` per pixel worker over horizontal bands.
fn bands<T: Send + Clone + Copy, F: Fn(usize, usize, &mut [T]) + Sync>(wd: usize, ht: usize, zero: T, f: F) -> Vec<T> {
    let mut out = vec![zero; wd * ht];
    let bh = 32usize;
    let n = ht.div_ceil(bh);
    let next = AtomicUsize::new(0);
    let slots: Vec<std::sync::Mutex<Option<&mut [T]>>> = out.chunks_mut(wd * bh).map(|c| std::sync::Mutex::new(Some(c))).collect();
    std::thread::scope(|sc| {
        for _ in 0..threads() {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= n { break }
                let s = slots[i].lock().unwrap().take().unwrap();
                let y0 = i * bh;
                f(y0, (y0 + bh).min(ht), s);
            });
        }
    });
    drop(slots);
    out
}
type Px = (V, f32);
fn encode(b: &[Px]) -> Vec<u8> {
    let mut o = Vec::with_capacity(b.len() * 4);
    for (c, a) in b { o.extend_from_slice(&premul_to_straight_rgba(*c, *a)) }
    o
}
/// Opaque output with a one-level dither so dark gradients do not band.
fn encode_opaque(b: &[Px]) -> Vec<u8> {
    let mut o = Vec::with_capacity(b.len() * 4);
    for (i, (c, _)) in b.iter().enumerate() {
        let d = hu(i as u32 + 77) - 0.5;
        for x in [c.0, c.1, c.2] {
            let x = x.max(0.0);
            let x = if x > 0.8 { 0.8 + 0.2 * (1.0 - (-(x - 0.8) / 0.2).exp()) } else { x };
            let s = if x <= 0.0031308 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 };
            o.push((s * 255.0 + 0.5 + d).clamp(0.0, 255.0) as u8);
        }
        o.push(255);
    }
    o
}
#[inline(always)]
fn over(dst: &mut Px, c: V, a: f32) { dst.0 = dst.0 * (1.0 - a) + c * a; dst.1 = dst.1 * (1.0 - a) + a }

struct Cam { eye: V, f: V, r: V, u: V, th: f32, asp: f32, px: f32, wd: usize, ht: usize }
impl Cam {
    fn new(c: &CamRow, wd: usize, ht: usize) -> Cam {
        let (f, r, u, th) = cam_basis(c);
        Cam { eye: c.eye, f, r, u, th, asp: wd as f32 / ht as f32, px: ht as f32 * 0.5 / th, wd, ht }
    }
    #[inline(always)] fn ray(&self, x: f32, y: f32) -> V {
        let sx = (x / self.wd as f32 * 2.0 - 1.0) * self.th * self.asp;
        let sy = (1.0 - y / self.ht as f32 * 2.0) * self.th;
        (self.f + self.r * sx + self.u * sy).norm()
    }
    #[inline(always)] fn proj(&self, p: V) -> (f32, f32, f32) {
        project_point(p, self.eye, self.f, self.r, self.u, self.th, self.asp, self.wd, self.ht)
    }
}

// ======================================================================= 1. ARENA
#[derive(Clone, Copy)]
struct Riser { r: f32, z0: f32, z1: f32, kind: u8, row: i32 }
/// kind 0 arena wall, 1 podium parapet, 2 seat riser, 3 tier wall, 4 arcade
fn profile() -> &'static Vec<Riser> {
    static P: OnceLock<Vec<Riser>> = OnceLock::new();
    P.get_or_init(|| {
        let mut o = vec![Riser { r: R_FLOOR, z0: 0.0, z1: WALL_H, kind: 0, row: -1 }];
        let (mut r, mut z, mut row) = (42.0, WALL_H, 0);
        for (n, depth, rise) in [(14, 0.85, 0.62), (14, 0.80, 0.66), (11, 0.75, 0.70)] {
            for _ in 0..n { o.push(Riser { r, z0: z, z1: z + rise, kind: 2, row }); z += rise; r += depth; row += 1 }
            if row < 39 { r += 1.4 - depth; o.push(Riser { r, z0: z, z1: z + 2.8, kind: 3, row }); z += 2.8; r += 1.0 }
        }
        o.push(Riser { r: R_TOP, z0: z, z1: Z_TOP, kind: 4, row });
        o
    })
}
#[inline(always)]
fn exit_t(e: V, d: V, rr: f32) -> Option<f32> {
    let a = d.0 * d.0 + d.1 * d.1;
    if a < 1e-9 { return None }
    let b = e.0 * d.0 + e.1 * d.1;
    let c = e.0 * e.0 + e.1 * e.1 - rr * rr;
    let q = b * b - a * c;
    if q <= 0.0 { return None }
    let t = (-b + q.sqrt()) / a;
    if t > NEAR { Some(t) } else { None }
}
/// 1 = stone, 0 = open, for the arcade on top of the stands.
#[inline(always)]
fn arcade(az: f32, z: f32) -> f32 {
    let u = (az / TAU * ARCHES).rem_euclid(1.0) - 0.5;
    let w = TAU * R_TOP / ARCHES * u;           // metres from the arch centre
    let (hw, base, spring) = (1.95, Z_TOP - 6.9, Z_TOP - 3.4);
    let d = if z > spring { (w * w + (z - spring) * (z - spring)).sqrt() - hw } else { w.abs() - hw };
    let id = (az / TAU * ARCHES).floor() as i32;
    let broken = if hash(id, 3, 9) < 0.12 { 0.9 } else { 0.0 };   // fallen crowns
    if z < base { 1.0 } else { ss(-0.06, 0.06, d + broken) * if z > Z_TOP - 0.05 - broken * 3.0 * (0.3 + noise2(az * 60.0, 1.0, 5)) { 0.0 } else { 1.0 } }
}
#[inline(always)]
fn awn_z(r: f32) -> f32 { 48.6 - (R_TOP - r) * 0.10 }
/// Coverage of the torn awning at azimuth/radius (0 open .. 1 cloth).
#[inline(always)]
fn awning(az: f32, r: f32, ft: f32) -> f32 {
    if !(38.0..R_TOP + 0.8).contains(&r) { return 0.0 }
    let s = az / TAU * STRIPS;
    let id = s.floor() as i32;
    let u = s - s.floor();
    let h = hash(id, 11, 5);
    if h < 0.20 { return 0.0 }                                  // lost strips
    let w = 0.46 - 0.05 * noise2(r * 0.35, id as f32, 3) - 0.03 * (r * 0.3 + ft * 1.3 + h * 9.0).sin();
    let side = ss(w, w - 0.03, (u - 0.5).abs());
    let inner = 39.0 + 17.0 * hash(id, 5, 1).powi(2) + 9.0 * fbm2(u * 6.0 + h * 40.0, 0.3, 7, 4) + 0.35 * (ft * 2.1 + u * 7.0 + h * 20.0).sin();
    let front = ss(inner, inner + 0.25, r);
    let n = fbm2(r * 0.16 + h * 31.0, u * 6.5 + h * 7.0, 21, 4);
    side * front * ss(0.30, 0.33, n + 0.10 * ss(46.0, 66.0, r))
}
/// How much of the key light reaches a point inside the arena.
#[inline(always)]
fn key_vis(p: V, l: V, ft: f32) -> f32 {
    let mut vis = 1.0;
    if let Some(t) = exit_t(p, l, R_TOP) {
        let z = p.2 + l.2 * t;
        if z < Z_TOP {
            let q = p + l * t;
            vis *= 0.75 * (1.0 - arcade(q.1.atan2(q.0), z));
            if vis < 0.01 { return 0.0 }
        }
    }
    let t = (47.2 - p.2) / l.2;
    if t > 0.0 {
        let q = p + l * t;
        let r = (q.0 * q.0 + q.1 * q.1).sqrt();
        vis *= 1.0 - 0.93 * awning(q.1.atan2(q.0), r, ft);
    }
    vis
}
fn sky(d: V, ft: f32) -> V {
    let el = d.2.max(0.0);
    let hd = sat(d.0 * 0.30 + d.1 * 0.95) * 0.75 + 0.25;
    let band = (-(el / 0.62).powi(2)).exp();
    let hot = (-((el - 0.30) / 0.17).powi(2)).exp();
    let inv = 1.0 / (d.2.max(0.02) + 0.16);
    let n = fbm2(d.0 * inv * 0.9 + ft * 0.010, d.1 * inv * 0.9, 41, 5);
    let n2 = fbm2(d.0 * inv * 2.6 - ft * 0.014, d.1 * inv * 1.1 + 4.0, 43, 4);
    let cloud = ss(0.38, 0.64, n * 0.7 + n2 * 0.3);
    let base = v(0.020, 0.012, 0.010);
    let band = band * mix(1.0, 0.42, ss(0.42, 0.85, el));
    let c = base + v(0.62, 0.285, 0.080) * (band * hd * 0.58) + v(1.0, 0.60, 0.20) * (hot * hd * hd * 0.95);
    c * mix(1.18, 0.16, cloud * ss(0.0, 0.35, el + 0.08)) + v(0.55, 0.22, 0.07) * (cloud * (1.0 - cloud) * band * hd * 0.55)
}
/// Bump normal of raked, wind-rippled sand.
fn sand_shade(p: V, l: V, dist: f32) -> (f32, f32) {
    let e = 0.02 + dist * 0.0016;
    let h = |x: f32, y: f32| {
        let w = fbm2(x * 0.23, y * 0.23, 61, 4);
        // wind ripples come in patches; between them the sand is trampled
        let patch = ss(0.44, 0.62, fbm2(x * 0.13 + 7.0, y * 0.13, 62, 3));
        0.17 * fbm2(x * 0.9, y * 0.9, 63, 4) + 0.017 * ((x * 0.35 + y * 0.94) * 13.0 + w * 34.0).sin() * patch * ss(9.0, 1.0, dist * 0.25)
            + 0.03 * noise2(x * 7.0, y * 7.0, 65) * ss(24.0, 4.0, dist)
    };
    let h0 = h(p.0, p.1);
    let near = ss(16.0, 1.0, dist);
    let g = if near > 0.0 { (noise2(p.0 * 210.0, p.1 * 210.0, 67) - 0.5) * 0.42 + (noise2(p.0 * 58.0, p.1 * 58.0, 68) - 0.5) * 0.34 + (noise2(p.0 * 19.0, p.1 * 19.0, 69) - 0.5) * 0.20 } else { 0.0 } * near;
    let g2 = if near > 0.0 { (noise2(p.0 * 58.0 + 7.0, p.1 * 58.0, 70) - 0.5) * 0.45 * near } else { 0.0 };
    let n = v(-(h(p.0 + e, p.1) - h0) / e + g2, -(h(p.0, p.1 + e) - h0) / e + g, 1.0).norm();
    // very low light would turn every grain black: keep a little of the flat response
    (mix(n.dot(l).max(0.0), l.2.max(0.0), 0.25), h0)
}

struct Mood { cheer: f32, hush: f32, chant: f32, hit: f32, star: V, star_pow: f32, star_rows: f32, key: f32, look: V, hitc: V }

#[derive(Clone, Copy)]
struct Person { sx: f32, sy: f32, z: f32, t: f32, m: f32, seed: u32, cheer: f32, duck: f32, lit: f32, star: f32, face: f32, turn: f32, rimx: f32, grp: f32, tribe: f32, up: f32, lift: f32 }

/// Vertical offset and side sway of a person: some sit, some stand on the bench.
#[inline(always)]
fn pose(p: &Person, ft: f32) -> (f32, f32) {
    let h = |k: u32| hu(p.seed.wrapping_mul(31).wrapping_add(k));
    let (ph, sp) = (h(1) * TAU, 5.0 + 4.0 * h(2));
    // `up` 0 sits on the bench, 1 stands, above 1 climbs on it. Neighbours in a clump rise together.
    let sit = mix(-0.46, 0.0, sat(p.up)) + 0.34 * sat(p.up - 1.0);
    (sit + 0.16 * (h(22) - 0.5) + p.cheer * (0.12 * (ft * sp + ph).sin().max(0.0)) - 0.42 * p.duck, 0.05 * p.cheer * (ft * sp * 0.5 + ph).sin() + 0.16 * (h(23) - 0.5))
}
/// 2D body in metres (x across, y up from the feet). Returns (distance, part) part 0 cloth 1 head 2 arm 3 pole/flag.
#[inline(always)]
fn body(x: f32, y: f32, p: &Person, ft: f32) -> (f32, u8) {
    let h = |k: u32| hu(p.seed.wrapping_mul(31).wrapping_add(k));
    let seg = |ax: f32, ay: f32, bx: f32, by: f32, r: f32| seg_dist(x, y, ax, ay, bx, by).0 - r;
    let ph = h(1) * TAU;
    let sp = 5.0 + 4.0 * h(2);
    let (bob, sway) = pose(p, ft);
    let sh = 1.40 + bob;                               // shoulder line
    let hw = 0.185 + 0.05 * h(3);
    // robe: wide at the hip, square at the shoulder
    let ty = sat((y - 0.1) / (sh - 0.1));
    let w = mix(hw + 0.05, hw + 0.01, ty.powf(0.7)) - ss(sh - 0.10, sh + 0.03, y) * 0.10;
    let mut d = ((x - sway * ty).abs() - w).max(y - sh - 0.02);
    let mut part = 0u8;
    // head, sometimes hooded
    let (hx, hy) = (sway * 1.3 + 0.03 * (h(24) - 0.5), sh + 0.165);
    let hr = 0.112;
    let mut dh = (((x - hx) / 0.92).powi(2) + ((y - hy) / 1.16).powi(2)).sqrt() - hr;
    if h(4) < 0.30 { dh = dh.min(seg(hx, hy - 0.02, hx * 0.8, sh - 0.06, 0.125)) }
    dh = dh.min(seg(hx, hy - 0.1, sway, sh - 0.05, 0.062));
    if dh < d { d = dh; part = 1 }
    // arms
    for s in [-1.0f32, 1.0] {
        let k = if s < 0.0 { 5 } else { 9 };
        // an arm is up or down: each one has its own point where it flies up, so few hang half way
        let up = ss(0.0, 0.16, p.cheer - 0.16 - 0.62 * h(k)) * (0.90 + 0.10 * (ft * sp + ph + s).sin());
        let a = mix(-1.42 + 0.22 * h(k + 2), 1.18 + 0.38 * h(k + 1), up) + 0.16 * p.cheer * (ft * sp * 1.1 + ph * s).sin();
        let (x0, y0) = (s * (hw - 0.03) + sway, sh - 0.06);
        let (c, sn) = (a.cos() * s, a.sin());
        let (x1, y1) = (x0 + 0.27 * c, y0 + 0.27 * sn);
        let b = a + mix(0.1, 0.55, up);
        let (x2, y2) = (x1 + 0.25 * b.cos() * s, y1 + 0.25 * b.sin());
        let da = seg(x0, y0, x1, y1, 0.062).min(seg(x1, y1, x2, y2, 0.048)).min(((x - x2).powi(2) + (y - y2).powi(2)).sqrt() - 0.052);
        if da < d { d = da; part = 2 }
        // one in 45 carries a pole with a torn pennant
        if s > 0.0 && h(13) < 0.022 {
            let fl = 0.10 * (ft * 6.0 + ph + (x - x2) * 4.0).sin();
            let pole = seg(x2, y2 - 0.5, x2 + 0.10, y2 + 1.7, 0.018);
            let fx = x - x2 - 0.08;
            let fy = y - (y2 + 1.25) - fl * fx;
            let tip = 0.42 * (1.0 - fx / (0.95 + 0.25 * h(14)));
            let flag = (-fx).max(fy.abs() - tip);
            let q = pole.min(flag);
            if q < d { d = q; part = 3 }
        }
    }
    (d, part)
}

pub(crate) fn render_arena(c: &CamRow, wd: usize, ht: usize, ft: f32, fr: f32, p: &Params) -> Vec<u8> {
    let cam = Cam::new(c, wd, ht);
    let l = key_dir();
    let m = Mood {
        cheer: sat(p.scalar("cheer", 1.0, fr)), hush: sat(p.scalar("hush", 0.0, fr)), chant: sat(p.scalar("chant", 0.0, fr)),
        hit: p.scalar("hit", -1.0, fr), star: p.vec3("star", v(0.0, 60.0, 120.0), fr), star_pow: p.scalar("starlight", 0.0, fr).max(0.0),
        star_rows: p.scalar("starrows", 1.0, fr), key: p.scalar("key", 1.0, fr).max(0.0), look: p.vec3("look", v(0.0, 0.0, 1.5), fr),
        hitc: p.vec3("hitpos", v(0.0, 22.0, 0.0), fr),
    };
    let crowd = sat(p.scalar("crowd", 1.0, fr));
    let eyes = p.scalar("eyes", 1.0, fr).max(0.0);
    let beams = p.scalar("beams", 1.0, fr).max(0.0);
    let haze = p.scalar("haze", 1.0, fr).max(0.0);
    let floor = p.scalar("floor", 1.0, fr) > 0.5;
    let awn = p.scalar("awnings", 1.0, fr) > 0.5;
    let prof = profile();
    let key_c = v(1.0, 0.60, 0.235) * (2.1 * m.key);
    let amb = v(0.060, 0.034, 0.022) * (0.35 + 0.65 * m.key);
    let star_c = v(0.80, 0.93, 1.0) * m.star_pow;
    let star_at = |q: V, row: f32| -> f32 {
        // rows light up from the front (row 0) to the back as `starrows` goes 0..1
        if m.star_pow <= 0.0 { 0.0 } else { ss(row / 39.0 - 0.06, row / 39.0 + 0.10, m.star_rows * 1.16 - 0.06) * (90.0 / (q - m.star).len().max(12.0)).powi(2) / (1.0 + 0.35 * (90.0 / (q - m.star).len().max(12.0)).powi(2)) }
    };
    let fog_c = |d: V| { let s = sat(d.0 * l.0 + d.1 * l.1); v(0.34, 0.160, 0.058) * ((0.10 + 0.60 * s * s) * m.key) + v(0.16, 0.19, 0.22) * (0.22 * m.star_pow * m.star_rows.min(1.0)) };

    // ---------- pass 1: architecture and depth
    let shade = |sx: f32, sy: f32| -> Px {
            let d = cam.ray(sx, sy);
            let e = cam.eye;
            let mut hit = f32::MAX;
            let mut col = sky(d, ft) * (0.25 + 0.75 * m.key);
            let mut lvl = 0.0f32;
            for rs in prof.iter() {
                let Some(t) = exit_t(e, d, rs.r) else { continue };
                let z = e.2 + d.2 * t;
                if z >= rs.z1 { lvl = rs.z1; continue }
                let (t, tread) = if z < rs.z0 && d.2 < -1e-5 { ((lvl - e.2) / d.2, true) } else { (t, false) };
                if t < NEAR { continue }
                let q = e + d * t;
                let az = q.1.atan2(q.0);
                let r = (q.0 * q.0 + q.1 * q.1).sqrt();
                if !tread && rs.kind == 4 {
                    if arcade(az, q.2) < 0.5 { lvl = rs.z1; continue }
                }
                hit = t;
                let rad = v(q.0 / r.max(1e-3), q.1 / r.max(1e-3), 0.0);
                if tread && lvl <= 0.0 {
                    if !floor { hit = f32::MAX; col = v(0., 0., 0.); break }
                    let vis = key_vis(q, l, ft) * m.key;
                    let (nd, h0) = sand_shade(q, l, t);
                    let stain = fbm2(q.0 * 0.16, q.1 * 0.16, 71, 4);
                    let al = SAND * mix(0.55, 1.18, stain) * (0.80 + 2.2 * h0);
                    let wall_ao = 0.45 + 0.55 * ss(R_FLOOR, R_FLOOR - 5.0, r);
                    let sl = (m.star - q).norm();
                    col = al * (key_c * (nd * vis * 1.15) + amb * (2.6 * wall_ao) + star_c * (sand_shade(q, sl, t).0 * star_at(q, 0.0) * 1.1));
                } else {
                    // stone: blocks, joints, stains, then trim for each kind of wall
                    let arc = az * rs.r;
                    let (bw, bh) = match rs.kind { 0 => (2.1, 1.0), 3 | 4 => (1.5, 0.70), _ => (1.7, 0.62) };
                    let cy = ((q.2 - rs.z0) / bh).floor();
                    let bx = arc / bw + 0.5 * (cy as i32 & 1) as f32;
                    let (fx, fy) = (bx - bx.floor(), (q.2 - rs.z0) / bh - cy);
                    let lod = ss(130.0, 40.0, t);
                    let jw = (0.02 + t / cam.px * 0.7) / bw;
                    let joint = (1.0 - ss(jw, jw * 2.2, fx.min(1.0 - fx)) * ss(jw * bw / bh, jw * 2.2 * bw / bh, fy.min(1.0 - fy))) * lod;
                    let tone = 0.70 + 0.5 * hash(bx.floor() as i32, cy as i32, rs.row + 40);
                    let grime = fbm2(arc * 0.5, q.2 * 0.8 + r, 81, 4);
                    let streak = fbm2(arc * 2.2, q.2 * 0.25, 83, 3);
                    let mut al = v(0.215, 0.150, 0.105) * tone * mix(0.45, 1.25, grime) * mix(0.70, 1.1, streak);
                    let mut n = if tread { v(0., 0., 1.) } else { rad * -1.0 };
                    if !tread {
                        al = al * (1.0 - 0.72 * joint);
                        n = (n + v(-rad.1, rad.0, 0.0) * ((noise2(arc * 1.3, q.2 * 1.3, 85) - 0.5) * 0.5) + v(0., 0., (noise2(arc * 1.3, q.2 * 1.3, 87) - 0.5) * 0.5)).norm();
                    }
                    let mut ao = 1.0;
                    let hz = q.2 - rs.z0;
                    match rs.kind {
                        _ if tread => { ao = 0.55; al = al * 0.8 }
                        0 => {
                            // pilasters, brass rail, four gates
                            let pil = ((az / TAU * 48.0).rem_euclid(1.0) - 0.5).abs();
                            if pil < 0.075 { al = al * 1.25 } else if pil < 0.095 { al = al * 0.35 }
                            if hz > 5.45 { al = v(0.42, 0.24, 0.085) * (0.6 + 0.6 * grime) }
                            if hz > 5.30 && hz < 5.45 { al = al * 0.25 }
                            ao = 0.35 + 0.65 * ss(0.0, 2.2, hz);
                            let g = ((az / (PI / 2.0)).round() * (PI / 2.0) - az) * R_FLOOR;
                            let gh = if g.abs() < 2.6 { 2.6 + (2.6f32 * 2.6 - g * g).sqrt() } else { 0.0 };
                            if hz < gh { al = al * 0.02 } else if g.abs() < 3.2 && hz < 2.6 + (3.2f32 * 3.2 - g * g).max(0.0).sqrt() { al = v(0.42, 0.24, 0.085) * 0.7 }
                        }
                        3 | 4 => {
                            let span = if rs.kind == 3 { 2.8 } else { 6.0 };
                            ao = 0.45 + 0.55 * ss(0.0, 1.4, hz) * ss(span, span - 0.5, hz).max(0.4);
                            if rs.kind == 3 {
                                // dark vomitory arches and hanging red cloths, no emblem
                                let k = (az / TAU * 60.0).rem_euclid(1.0) - 0.5;
                                let kw = k * TAU * rs.r / 60.0;
                                let id = (az / TAU * 60.0).floor() as i32;
                                if hash(id, 7, rs.row) < 0.45 {
                                    let ah = if kw.abs() < 0.75 { 1.35 + (0.5625 - kw * kw).sqrt() } else { 0.0 };
                                    if hz < ah { al = al * 0.03 }
                                } else if kw.abs() < 1.0 - 0.10 * noise2(hz * 4.0, id as f32, 5) && hz > 0.25 + 0.55 * noise2(kw * 3.0 + id as f32, 0.0, 9) {
                                    let fold = (kw * 7.0 + noise2(kw * 2.0, id as f32, 3) * 3.0).sin();
                                    al = v(0.155, 0.018, 0.014) * (0.75 + 0.35 * fold);
                                    if hz > 2.45 { al = v(0.40, 0.23, 0.08) }
                                }
                                if hz > 2.62 { al = v(0.26, 0.18, 0.12) * (0.7 + 0.5 * grime); ao = 1.0 }
                            }
                        }
                        _ => { ao = 0.40 + 0.60 * ss(0.0, 0.5, hz) }
                    }
                    let nl = n.dot(l).max(0.0);
                    let vis = if nl > 0.0 || tread { key_vis(q + n * 0.05, l, ft) } else { 0.0 };
                    let up = 0.55 + 0.45 * n.2;
                    // light bounced from the sand warms everything low that faces the floor
                    let bounce = v(0.10, 0.030, 0.012) * (ss(30.0, 2.0, q.2) * (1.0 - n.2).max(0.0) * m.key);
                    let sl = (m.star - q).norm();
                    let row = rs.row.max(0) as f32;
                    col = al * (key_c * (nl * vis) + (amb * (2.0 * up) + bounce) * ao + star_c * (n.dot(sl).max(0.0) * star_at(q, row)));
                }
                break;
            }
            // torn awning in front of sky and stands
            if awn && d.2 > 0.02 {
                let mut t = (46.5 - e.2) / d.2;
                for _ in 0..3 { let q = e + d * t; t = (awn_z((q.0 * q.0 + q.1 * q.1).sqrt()) - e.2) / d.2 }
                if t > 0.0 && t < hit {
                    let q = e + d * t;
                    let r = (q.0 * q.0 + q.1 * q.1).sqrt();
                    let az = q.1.atan2(q.0);
                    let a = awning(az, r, ft);
                    if a > 0.003 {
                        let u = (az / TAU * STRIPS).rem_euclid(1.0);
                        let fold = 0.5 + 0.5 * (u * 21.0 + 0.5 * (r * 0.12 + ft * 0.8 + (az / TAU * STRIPS).floor()).sin()).sin();
                        let n = fbm2(r * 0.5, az * 90.0, 91, 4);
                        let seam = ss(0.03, 0.0, ((r * 0.33).rem_euclid(1.0) - 0.5).abs());
                        let thin = ss(0.45, 0.30, n);
                        let toward = sat(d.0 * l.0 + d.1 * l.1).powi(2);
                        let through = v(0.62, 0.17, 0.050) * (m.key * (0.035 + 0.30 * toward) * (0.45 + 0.8 * n) * (0.7 + 0.5 * fold) * (1.0 + 1.6 * thin) * (1.0 - 0.6 * seam));
                        let star_u = v(0.26, 0.19, 0.17) * (star_at(q, 39.0) * m.star_pow * 0.30 * (0.5 + n) * (0.6 + 0.7 * fold));
                        let cc = v(0.010, 0.006, 0.005) + through + star_u;
                        col = col * (1.0 - a) + cc * a;
                        if a > 0.5 { hit = hit.min(t) }
                    }
                    // ropes that hold the strips
                    let s = az / TAU * STRIPS;
                    let ds = (s - s.round()).abs() * TAU * r / STRIPS;
                    let rw = 0.05f32.max(t / cam.px * 0.45);
                    if (36.0..R_TOP).contains(&r) { let a = ss(rw * 1.6, rw * 0.6, ds) * 0.8 * (0.05 / rw).min(1.0).max(0.35); col = col * (1.0 - a) + v(0.012, 0.008, 0.006) * a }
                }
            }
            if hit < 1e6 {
                let f = 1.0 - (-hit * 0.0027 * haze).exp();
                col = col * (1.0 - f) + fog_c(d) * f;
            }
            (col, hit)
    };
    let first = bands(wd, ht, (v(0., 0., 0.), 0f32), |y0, y1, out| {
        for y in y0..y1 { for x in 0..wd { out[(y - y0) * wd + x] = shade(x as f32 + 0.5, y as f32 + 0.5) }}
    });
    // edges only: four more rays per pixel where depth or brightness jumps
    let fr_ = &first;
    let base = bands(wd, ht, (v(0., 0., 0.), 0f32), |y0, y1, out| {
        let lum = |p: &Px| (p.0.0 * 0.4 + p.0.1 * 0.5 + p.0.2 * 0.1).max(0.0).sqrt();
        for y in y0..y1 { for x in 0..wd {
            let c = fr_[y * wd + x];
            let mut o = c;
            let far = |q: &Px| (q.1.min(500.0) - c.1.min(500.0)).abs() > 0.05 * c.1.min(500.0) || (lum(q) - lum(&c)).abs() > 0.055;
            let nb = [(x.saturating_sub(1), y), ((x + 1).min(wd - 1), y), (x, y.saturating_sub(1)), (x, (y + 1).min(ht - 1))];
            if nb.iter().any(|(a, b)| far(&fr_[b * wd + a])) {
                let mut s = v(0., 0., 0.);
                for (a, b) in [(0.125, 0.625), (0.375, 0.125), (0.625, 0.875), (0.875, 0.375)] { s += shade(x as f32 + a, y as f32 + b).0 }
                o.0 = s * 0.25;
            }
            out[(y - y0) * wd + x] = o;
        }}
    });

    // ---------- pass 2: people, far to near
    let mut ppl: Vec<Person> = Vec::new();
    if crowd > 0.0 {
        for rs in prof.iter().filter(|r| r.kind == 2) {
            let r = rs.r + 0.40;
            let n = (TAU * r / 0.60) as u32;
            for i in 0..n {
                let id = (rs.row as u32).wrapping_mul(4099).wrapping_add(i);
                if hu(id ^ 0x51) > 0.94 * crowd { continue }
                let aisle = ((i as f32 / n as f32) * 30.0).rem_euclid(1.0);
                if aisle < 0.022 { continue }
                let az = (i as f32 + 0.5 + 0.85 * (hu(id ^ 0x99) - 0.5)) / n as f32 * TAU;
                // clumps: packed knots, thin patches and bare benches, about 3 to 8 m across
                let (arc, rowf) = (az * 58.0 + 400.0, rs.row as f32);
                let knot = 0.62 * noise2(arc / 5.5, rowf / 3.6, 301) + 0.38 * noise2(arc / 1.9, rowf / 1.7, 302);
                if hu(id ^ 0x52) > ss(0.24, 0.47, knot) * 0.90 + 0.10 { continue }
                let foot = v(az.cos() * r, az.sin() * r, rs.z1);
                let (sx, sy, z) = cam.proj(foot);
                if z < 1.0 { continue }
                let mpx = cam.px / z;                           // pixels per metre
                if sx < -mpx * 1.6 || sx > wd as f32 + mpx * 1.6 || sy < -mpx || sy > ht as f32 + mpx * 3.4 { continue }
                let row = rs.row as f32;
                let quiet = ss(row / 39.0 - 0.05, row / 39.0 + 0.03, m.hush * 1.10 - 0.04 + 0.05 * (hu(id ^ 0x31) - 0.5));
                // three crests run round the bowl, a little ahead on the upper rows; each person answers late or early
                let grp = noise2(arc / 3.2, rowf / 2.4, 303);
                let run = |k: f32, speed: f32, off: f32| { let a = ((az * k - ft * speed + rowf * 0.035 + off + 0.30 * (hu(id ^ 0x78) - 0.5) + 0.5 * (grp - 0.5)) / TAU).rem_euclid(1.0) - 0.5; ss(-0.26, -0.13, a) * ss(0.10, -0.02, a) };
                let crest = run(5.0, 1.9, 0.0).max(0.55 * run(7.0, -1.3, 2.1)) * ss(0.02, 0.35, m.cheer);
                let own = ss(0.50, 0.74, 0.75 * grp + 0.25 * hu(id ^ 0x77));
                let mut ch = m.cheer * sat(mix(0.10, 0.75, own) + crest * mix(0.65, 1.1, hu(id ^ 0x79)));
                if m.chant > 0.0 { let k = (ft * 24.0 / 18.0).fract(); ch = mix(ch, 0.12 + 0.88 * ss(0.0, 0.18, k) * ss(0.75, 0.35, k), m.chant) }
                ch *= 1.0 - quiet;
                let mut duck = 0.0;
                if m.hit >= 0.0 {
                    let q = foot - m.hitc;
                    let dt = fr - m.hit - q.len() / 70.0 * 24.0 - 3.0 * hu(id ^ 0x15);
                    let power = ss(34.0, 4.0, row) * (0.6 + 0.4 * hu(id ^ 0x16));
                    duck = power * ss(0.0, 5.0, dt) * (1.0 - 0.75 * ss(26.0, 58.0, dt));
                    ch *= 1.0 - ss(0.0, 4.0, dt) * (1.0 - 0.5 * ss(50.0, 90.0, dt));
                }
                let up = (ss(0.20, 0.62, ch) + if hu(id ^ 0x7a) < 0.22 + 0.45 * own { 1.0 } else { 0.0 }).min(1.0) + ss(0.62, 0.95, ch) * if hu(id ^ 0x7b) < 0.30 { 1.0 } else { 0.0 };
                let up = mix(up, up.min(1.0) * 0.5 + 0.5 * f32::from(hu(id ^ 0x7a) < 0.6), quiet);
                let size = mix(0.86, 1.13, hu(id ^ 0x7c)) * if hu(id ^ 0x7d) < 0.05 { 0.72 } else { 1.0 };
                let body_p = foot + v(0.0, 0.0, 1.3);
                let to_cam = (cam.eye - body_p).norm();
                let fd = (m.look - body_p).norm();
                let side = v(cam.r.0, cam.r.1, cam.r.2);
                ppl.push(Person {
                    sx, sy, z, t: (foot + v(0., 0., 1.2) - cam.eye).len(), m: mpx * size, seed: id.wrapping_add(17), cheer: ch, duck,
                    lit: key_vis(body_p, l, ft) * m.key, star: star_at(body_p, row), face: v(fd.0, fd.1, 0.).norm().dot(v(to_cam.0, to_cam.1, 0.).norm()) * if hu(id ^ 0x7f) < 0.26 * (1.0 - quiet) { 0.05 } else { 1.0 },
                    turn: fd.dot(side), rimx: l.dot(side), grp, tribe: noise2(arc / 11.0, rowf / 8.0, 304) * 0.75 + 0.25 * hu(id ^ 0x7e), up, lift: rs.z1,
                });
            }
        }
        ppl.sort_by(|a, b| b.z.total_cmp(&a.z));
    }
    let upv = cam.u.2.max(0.3);                                   // foreshortening of upright bodies
    let back = sat(cam.f.0 * l.0 + cam.f.1 * l.1);
    let base_r = &base;
    let ppl_r = &ppl;
    let mut img = bands(wd, ht, (v(0., 0., 0.), 1f32), |y0, y1, out| {
        out.copy_from_slice(&base_r[y0 * wd..y1 * wd].iter().map(|p| (p.0, 1.0)).collect::<Vec<_>>());
        for p in ppl_r {
            let mpy = p.m * upv;
            let has_flag = hu(p.seed.wrapping_mul(31).wrapping_add(13)) < 0.022;
            let (rx, ryu) = if has_flag { (1.7, 3.9) } else { (0.80, 2.45) };
            let (ya, yb) = ((p.sy - ryu * mpy).floor().max(y0 as f32) as usize, (p.sy.ceil().max(0.0) as usize).min(y1));
            if ya >= yb { continue }
            let (xa, xb) = ((p.sx - rx * p.m).floor().max(0.0) as usize, ((p.sx + rx * p.m).ceil().max(0.0) as usize).min(wd));
            let h = |k: u32| hu(p.seed.wrapping_mul(53).wrapping_add(k));
            // whole blocks of the stands wear like colours: ash, rust, ochre, bone
            let pick = p.tribe + 0.10 * (h(1) - 0.5);
            let robe = if h(6) < 0.10 { v(0.36, 0.29, 0.21) } else if pick < 0.36 { v(0.085, 0.075, 0.075) } else if pick < 0.47 { v(0.22, 0.062, 0.036) } else if pick < 0.58 { v(0.27, 0.165, 0.070) } else { v(0.31, 0.245, 0.170) } * (0.55 + 0.75 * h(2));
            let skin = v(0.30, 0.17, 0.11) * (0.45 + 0.75 * h(3));
            let fog = 1.0 - (-p.t * 0.0027 * haze).exp();
            let ipx = 1.0 / p.m;
            let p_bob = pose(p, ft).0;
            for y in ya..yb { for x in xa..xb {
                let o = &mut out[(y - y0) * wd + x];
                if base_r[y * wd + x].1 < p.t - 0.9 { continue }
                let bx = (x as f32 + 0.5 - p.sx) * ipx;
                let by = (p.sy - y as f32 - 0.5) / mpy;
                let (d, part) = body(bx, by, p, ft);
                let a = sat(0.5 - d * p.m);
                if a <= 0.004 { continue }
                let hair = if h(7) < 0.88 { ss(0.02, 0.05, by - (1.565 + p_bob) + 0.10 * (bx * bx * 60.0).min(0.5) * h(8)) } else { 0.0 };
                let al = match part { 1 => mixv(skin, v(0.030, 0.022, 0.018) * (0.6 + 2.2 * h(11) * h(11)), hair), 2 => mixv(robe, skin, ss(1.45, 1.7, by)), 3 => v(0.17, 0.02, 0.015), _ => robe * (0.82 + 0.30 * (bx * 30.0 + h(5) * 9.0).sin() * 0.5) };
                // edge light: the key sits behind the far stands, so it wraps shoulders, heads and raised arms
                let edge = ss(-0.070, -0.004, d);
                let gy = if edge > 0.02 { let e = 0.02; sat((body(bx, by + e, p, ft).0 - d) / e * 0.80 + 0.20 + (body(bx + e, by, p, ft).0 - d) / e * 0.45 * p.rimx) } else { 0.0 };
                let nx = sat(0.5 + bx * 3.2 * p.rimx.signum() * p.rimx.abs().max(0.35));
                let top = ss(0.9, 1.65, by);
                let rim = edge * gy * (0.45 + 0.55 * nx) * (0.25 + 0.75 * top) * (0.25 + 0.75 * back);
                let form = (1.0 - back) * 0.6 + 0.10;
                let depth_ao = mix(0.06, 1.0, ss(0.45, 1.50, by));
                // soft light from the open roof on heads and shoulders, warm light from the sand on the low rows
                let roof = edge * sat(gy * 1.2) * ss(1.0, 1.5, by);
                let warm = v(0.30, 0.125, 0.060) * (m.key * ss(34.0, 4.0, p.lift) * depth_ao * (0.7 + 0.5 * p.grp));
                let starl = p.star * p.face.max(0.0) * (0.55 + 0.45 * ss(0.02, -0.08, d)) * if part == 1 { 1.5 } else { 0.55 };
                let gain = 0.62 + 1.05 * ss(0.15, 0.85, p.cheer);        // those on their feet catch the light, so a wave shows from far off
                let c = al * (((amb * 5.2) * depth_ao + warm) * gain + key_c * (p.lit * form * 0.75) + star_c * starl)
                    + v(1.0, 0.55, 0.20) * (rim * m.key * (0.20 + 0.55 * p.lit)) + star_c * (rim * p.star * 0.10) + mixv(v(0.17, 0.115, 0.070), al * 1.2, 0.35) * (roof * (0.25 + 0.75 * m.key) * 0.62 * gain);
                let c = c * (1.0 - fog) + fog_c(cam.ray(x as f32, y as f32)) * fog;
                o.0 = o.0 * (1.0 - a) + c * a;
            }}
            // eyes: two green points on the head, dimmer when hushed is not wanted, white under the star
            if p.face > 0.10 && eyes > 0.0 {
                let ph = hu(p.seed.wrapping_mul(31).wrapping_add(1)) * TAU;
                let (bob, sway) = pose(p, ft);
                let ey = p.sy - (1.40 + bob + 0.180) * mpy;
                let blink = if ((ft * 0.9 + ph * 3.0) % 4.0) < 0.12 { 0.0 } else { 1.0 };
                let sep = 0.036 * p.m * p.face.sqrt();
                let cx = p.sx + (sway * 1.3 + 0.055 * p.turn) * p.m;
                let rad = (0.0135 * p.m).max(0.62);
                let e0 = (0.0135 * p.m / rad).powf(1.45) * blink * eyes * (0.35 + 1.0 * h(9)) * (0.60 + 0.75 * p.grp) * (0.85 + 0.55 * p.cheer) * (1.0 - 0.60 * fog);
                let reach = rad * 3.4 + 1.0;
                let (ya, yb) = (((ey - reach).floor().max(y0 as f32)) as usize, ((ey + reach).ceil().max(0.0) as usize).min(y1));
                let (xa, xb) = (((cx - sep - reach).floor().max(0.0)) as usize, ((cx + sep + reach).ceil().max(0.0) as usize).min(wd));
                for y in ya..yb.max(ya) { for x in xa..xb.max(xa) {
                    if base_r[y * wd + x].1 < p.t - 0.9 { continue }
                    let mut g = 0.0; let mut core = 0.0;
                    for s in [-1.0f32, 1.0] {
                        let q = ((x as f32 + 0.5 - cx - s * sep).powi(2) + (y as f32 + 0.5 - ey).powi(2)) / (rad * rad);
                        core += (-q * 1.1).exp(); g += (-q * 0.22).exp() * 0.16;
                    }
                    let o = &mut out[(y - y0) * wd + x];
                    o.0 += v(0.10, 1.0, 0.20) * ((core * 1.7 + g) * e0) + v(0.45, 0.45, 0.35) * (core * e0 * 0.5);
                }}
            }
        }
    });

    // ---------- pass 3: light beams through the awning (half size, then smoothed)
    if beams > 0.0 && m.key > 0.0 {
        let (hw, hh) = (wd.div_ceil(2), ht.div_ceil(2));
        let n3 = vol();
        let lo = bands(hw, hh, 0f32, |y0, y1, out| {
            for y in y0..y1 { for x in 0..hw {
                let (fx, fy) = ((x * 2 + 1).min(wd - 1), (y * 2 + 1).min(ht - 1));
                let d = cam.ray(fx as f32, fy as f32);
                let tmax = base_r[fy * wd + fx].1.min(125.0);
                let n = 40;
                let dt = tmax / n as f32;
                let j = hu((x as u32).wrapping_mul(7919) ^ (y as u32).wrapping_mul(6271));
                let mut s = 0.0;
                for i in 0..n {
                    let q = cam.eye + d * ((i as f32 + j) * dt);
                    if q.2 > 47.0 { break }
                    let k = key_vis(q, l, ft);
                    if k > 0.01 {
                        let dust = tx(n3, v(q.0 * 0.022 + ft * 0.006, q.1 * 0.022, q.2 * 0.022 - ft * 0.004));
                        s += k * ss(0.22, 0.85, dust) * (0.45 + 0.55 * ss(46.0, 0.0, q.2)) * dt;
                    }
                }
                let ph = 0.22 + 0.78 * sat(d.dot(l)).powi(3);
                out[(y - y0) * hw + x] = 1.0 - (-s * 0.0085 * ph * beams).exp();
            }}
        });
        let lo = blur3(&lo, hw, hh, 2);
        for y in 0..ht { for x in 0..wd {
            let a = bilin(&lo, hw, hh, (x as f32 - 0.5) * 0.5, (y as f32 - 0.5) * 0.5);
            let o = &mut img[y * wd + x];
            o.0 = o.0 * (1.0 - a * 0.55) + v(0.80, 0.42, 0.145) * (a * m.key);
        }}
    }
    encode_opaque(&img)
}

fn blur3(b: &[f32], w: usize, h: usize, n: usize) -> Vec<f32> {
    let mut a = b.to_vec();
    for _ in 0..n {
        let s = a.clone();
        for y in 0..h { for x in 0..w { a[y * w + x] = (s[y * w + x.saturating_sub(1)] + 2.0 * s[y * w + x] + s[y * w + (x + 1).min(w - 1)]) * 0.25 }}
        let s = a.clone();
        for y in 0..h { let (u, d) = (y.saturating_sub(1) * w, (y + 1).min(h - 1) * w); for x in 0..w { a[y * w + x] = (s[u + x] + 2.0 * s[y * w + x] + s[d + x]) * 0.25 }}
    }
    a
}
#[inline(always)]
fn bilin(b: &[f32], w: usize, h: usize, x: f32, y: f32) -> f32 {
    let (x, y) = (x.clamp(0.0, w as f32 - 1.001), y.clamp(0.0, h as f32 - 1.001));
    let (ix, iy) = (x as usize, y as usize);
    let (u, q) = (x - ix as f32, y - iy as f32);
    let (x1, y1) = ((ix + 1).min(w - 1), (iy + 1).min(h - 1));
    mix(mix(b[iy * w + ix], b[iy * w + x1], u), mix(b[y1 * w + ix], b[y1 * w + x1], u), q)
}

// ======================================================================= 2. SAND WALL
struct Wall<'a> { c: V, t: f32, vz: f32, vr: f32, r0: f32, h: f32, seed: f32, dust: f32, tex: &'a [f32] }
impl Wall<'_> {
    /// Highest launch fraction at an azimuth: uneven, with a few tall fingers.
    #[inline(always)]
    fn smax(&self, cx: f32, sy: f32) -> f32 {
        let a = tx(self.tex, v(cx * 0.19 + self.seed * 0.37, sy * 0.19, 0.31));
        let b = tx(self.tex, v(cx * 0.62, sy * 0.62 + self.seed * 0.21, 0.71));
        0.80 + 0.28 * ss(0.34, 0.70, a * 0.45 + b * 0.55)
    }
    fn density(&self, p: V, fine: bool) -> f32 {
        let t = self.t;
        let (x, y, z) = (p.0 - self.c.0, p.1 - self.c.1, p.2 - self.c.2);
        if z < 0.0 { return 0.0 }
        let r = (x * x + y * y).sqrt().max(1e-3);
        let (cx, sy) = (x / r, y / r);
        let mut o = 0.0;
        // 1. curtain of thrown sand: every grain is ballistic, so the wall is a cone that stretches, peaks and drops
        let s = (z + 4.905 * t * t) / (self.vz * t).max(1e-3);
        let sm = self.smax(cx, sy);
        if s < sm * 1.05 {
            let lean = 0.80 + 0.40 * tx(self.tex, v(cx * 0.36, sy * 0.36, 0.55));
            let bulge = (tx(self.tex, v(cx * 0.95, sy * 0.95, s * 0.55 + 0.4)) - 0.5) * (0.6 + 2.6 * t)
                + if fine { (tx(self.tex, v(cx * 3.3, sy * 3.3, s * 2.3 + 0.7)) - 0.5) * (0.4 + 1.5 * t) } else { 0.0 };
            let rc = self.r0 + s * self.vr * t * lean + bulge;
            let th = 0.40 + 0.55 * t;
            let e = (r - rc) / th;
            if e.abs() < 2.2 {
                // texture rides with the sand: ropes and sheets, fine across, long along the throw
                let n1 = tx(self.tex, v(cx * 1.9, sy * 1.9, s * 0.40 + self.seed * 0.13));
                let n2 = tx(self.tex, v(cx * 0.8 + 0.3, sy * 0.8, s * 1.10 + 0.2));
                let mut n = n1 * 0.55 + n2 * 0.45;
                if fine { n += (tx(self.tex, v(cx * 6.1, sy * 6.1, s * 2.4)) - 0.5) * 0.62
                    // the throw stretches as it climbs, so late frames need lumps of a fixed size too
                    + (tx(self.tex, v(x * 0.17, y * 0.17, (z + 4.905 * t * t) * 0.13)) - 0.5) * 0.75 * ss(0.5, 1.5, t) }
                let top = ss(sm * 1.04, sm * 0.62, s);
                let lo = mix(0.50, 0.17, top) + 0.18 * ss(1.7, 3.2, t);
                let k = ss(lo, lo + 0.13, n - 0.07 * e.abs());
                o += (-(e * e) * 1.5).exp() * k * (0.35 + 0.65 * n) * 13.0 / (1.0 + 0.8 * t);
            }
        }
        // 2. fine dust inside the curtain: billows, open at the edge
        let grow = 1.0 - (-t / 0.75).exp();
        let hd = self.h * 0.72 * grow;
        let rd = self.r0 * 0.9 + 5.6 * (1.0 - (-t / 1.2).exp()) * (0.45 + 0.55 * z / self.h.max(1.0));
        let q = v(x * 0.062 - cx * t * 0.05, y * 0.062 - sy * t * 0.05, (z - 3.4 * t.min(2.4)) * 0.062);
        let mut nb = tx(self.tex, q);
        if fine { nb = nb * 0.60 + tx(self.tex, v(q.0 * 2.9 + 0.3, q.1 * 2.9, q.2 * 2.9)) * 0.28 + tx(self.tex, v(q.0 * 7.3 + 0.1, q.1 * 7.3, q.2 * 7.3)) * 0.12 }
        let env = ss(hd * 1.20, hd * 0.50, z + (nb - 0.5) * 9.0) * ss(rd * 1.25, rd * 0.60, r + (nb - 0.5) * 9.0);
        o += env * ss(0.40, 0.60, nb + 0.12 * env) * 1.6 * self.dust * ss(0.10, 0.55, t) / (1.0 + 0.35 * t);
        // 3. base surge: a low rolling front that runs over the floor and thins as it spreads
        let fr = self.r0 + 21.0 * (1.0 - (-t / 1.5).exp());
        let hs = (0.5 + 2.3 * (1.0 - (-t / 0.9).exp())) * (0.35 + 1.3 * tx(self.tex, v(cx * 0.5, sy * 0.5, 0.9))) * mix(1.0, 0.45, sat(r / fr.max(1.0)));
        if r < fr * 1.15 && z < hs * 1.8 {
            let ns = tx(self.tex, v(cx * r * 0.085 - cx * t * 0.42, sy * r * 0.085 - sy * t * 0.42, z * 0.16 + t * 0.10));
            let nn = ns * 0.68 + if fine { tx(self.tex, v(x * 0.33 - cx * t * 1.1, y * 0.33 - sy * t * 1.1, z * 0.40)) * 0.32 } else { 0.16 };
            let front = ss(fr * 1.06, fr * 0.86, r + (nn - 0.5) * 6.0);
            let cap = ss(hs * 1.4, hs * 0.30, z + (nn - 0.5) * 2.6);
            let thin = 1.0 / (1.0 + (r / 11.0).powi(2));
            o += front * cap * ss(0.38, 0.60, nn + 0.08) * 2.6 * thin * self.dust * ss(0.02, 0.2, t);
        }
        o
    }
}
#[derive(Clone, Copy)]
struct VPx { c: V, a: f32, tr: [f32; 6] }

pub(crate) fn render_sandwall(c: &CamRow, wd: usize, ht: usize, _ft: f32, fr: f32, p: &Params) -> Vec<u8> {
    let f0 = p.scalar("f0", 0.0, fr);
    let strength = sat(p.scalar("strength", 1.0, fr));
    let h = p.scalar("height", 15.0, fr).max(0.5);
    if fr <= f0 || strength <= 0.001 { return vec![0; wd * ht * 4] }
    let cam = Cam::new(c, wd, ht);
    let t = (fr - f0) / 24.0;
    let vz = (2.0 * 9.81 * h).sqrt();
    let seed = p.scalar("seed", 1.0, fr);
    let w = Wall { c: p.vec3("center", v(0.0, 22.0, 0.0), fr), t, vz, vr: vz * p.scalar("lean", 0.36, fr), r0: p.scalar("radius", 4.5, fr), h, seed, dust: p.scalar("dust", 1.0, fr), tex: vol() };
    let light = p.scalar("light", 1.0, fr).max(0.0);
    let lcol = p.vec3("color", v(0.80, 0.92, 1.0), fr);
    let sand = p.vec3("sand", SAND * 1.25, fr);
    let warm = p.scalar("key", 1.0, fr).max(0.0);
    let lp = w.c + v(0.0, 0.0, 2.2);
    let kd = key_dir();
    let rmax = w.r0 + 32.0;
    let zmax = h * 1.12;
    let (hw, hh) = (wd.div_ceil(2), ht.div_ceil(2));
    let zero = VPx { c: v(0., 0., 0.), a: 0.0, tr: [1.0; 6] };
    let dcam = ((cam.eye - w.c).len() - rmax).max(0.0);
    let bin = |d: f32| ((d - dcam) / (2.0 * rmax) * 6.0).clamp(0.0, 5.0);
    let lo = bands(hw, hh, zero, |y0, y1, out| {
        for y in y0..y1 { for x in 0..hw {
            let d = cam.ray(((x * 2 + 1) as f32).min(wd as f32), ((y * 2 + 1) as f32).min(ht as f32));
            // slab 0..zmax and cylinder rmax
            let (mut a, mut b) = (NEAR, 140.0f32);
            let e = cam.eye - w.c;
            if d.2.abs() > 1e-5 { let (p0, p1) = (-e.2 / d.2, (zmax - e.2) / d.2); a = a.max(p0.min(p1)); b = b.min(p0.max(p1)) } else if e.2 < 0.0 || e.2 > zmax { continue }
            let qa = d.0 * d.0 + d.1 * d.1; let qb = e.0 * d.0 + e.1 * d.1; let qc = e.0 * e.0 + e.1 * e.1 - rmax * rmax;
            let q = qb * qb - qa * qc;
            if q <= 0.0 { continue }
            a = a.max((-qb - q.sqrt()) / qa); b = b.min((-qb + q.sqrt()) / qa);
            if b <= a { continue }
            let n = 72;
            let dt = (b - a) / n as f32;
            let j = hu((x as u32).wrapping_mul(7919) ^ (y as u32).wrapping_mul(6271));
            let (mut tr, mut col) = (1.0f32, v(0., 0., 0.));
            let mut bins = [1.0f32; 6];
            let hg = |mu: f32, g: f32| (1.0 - g * g) / (1.0 + g * g - 2.0 * g * mu).powf(1.5);
            for i in 0..n {
                let s = a + (i as f32 + j) * dt;
                let q = cam.eye + d * s;
                let den = w.density(q, true) * strength;
                if den > 0.004 {
                    let sg = den * 0.62 * (0.7 + 0.6 * tx(w.tex, v(q.0 * 0.45, q.1 * 0.45, q.2 * 0.30 - t * 0.12)));
                    // light from inside the crater, thinned by the sand between
                    let tl = lp - q; let dl = tl.len(); let ld = tl * (1.0 / dl.max(0.1));
                    let mut tau = 0.0;
                    // short step first: lumps shade each other, not only the wall as a whole
                    for (o, st) in [(0.30f32, 0.55f32), (1.0, 1.1), (2.6, 2.4), (5.2, 2.6)] { if o < dl { tau += w.density(q + ld * o, o < 2.0) * st } }
                    let li = (0.90 * (-tau * 0.55).exp() + 0.10 * (-tau * 0.12).exp()) * light * 30.0 / (6.0 + dl * dl * 0.34);
                    let mut tk = 0.0;
                    for (o, st) in [(0.4f32, 0.8f32), (2.0, 2.4)] { tk += w.density(q + kd * o, o < 1.0) * st }
                    let lk = (-tk * 0.42).exp() * warm;
                    let mu = d.dot(ld); let mk = d.dot(kd);
                    let e_in = lcol * (li * (0.30 + 0.32 * hg(mu, 0.55)))
                        + v(1.0, 0.60, 0.235) * (lk * (0.030 + 0.085 * hg(mk, 0.45)))
                        + v(0.040, 0.026, 0.024) * (0.25 + 0.75 * (-tk * 0.3).exp()) * (0.35 + 0.65 * warm);
                    let da = 1.0 - (-sg * dt).exp();
                    // fine dust is paler than sand, strongest in silver light
                    let alb = mixv(sand * 1.55, v(0.50, 0.38, 0.35), sat(0.16 + 0.42 * li));
                    col += v(alb.0 * e_in.0, alb.1 * e_in.1, alb.2 * e_in.2) * (da * tr * 2.1);
                    tr *= 1.0 - da;
                }
                let bi = bin(s) as usize;
                for z in bins.iter_mut().skip(bi) { *z = tr }
                if tr < 0.012 { break }
            }
            for z in bins.iter_mut() { *z = z.max(0.0) }
            out[(y - y0) * hw + x] = VPx { c: col, a: 1.0 - tr, tr: bins };
        }}
    });
    // planes, one light blur to remove the jitter
    let plane = |f: &dyn Fn(&VPx) -> f32| blur3(&lo.iter().map(f).collect::<Vec<_>>(), hw, hh, 1);
    let (cr, cg, cb, ca) = (plane(&|p| p.c.0), plane(&|p| p.c.1), plane(&|p| p.c.2), plane(&|p| p.a));
    let mut img: Vec<Px> = vec![(v(0., 0., 0.), 0.0); wd * ht];
    for y in 0..ht { for x in 0..wd {
        let (u, q) = ((x as f32 - 0.5) * 0.5, (y as f32 - 0.5) * 0.5);
        img[y * wd + x] = (v(bilin(&cr, hw, hh, u, q), bilin(&cg, hw, hh, u, q), bilin(&cb, hw, hh, u, q)), bilin(&ca, hw, hh, u, q));
    }}
    // clods and glass-hot crumbs at full size: ballistic streaks, hidden by the sand in front of them
    let clods = (p.scalar("clods", 1.0, fr) * 12000.0) as u32;
    let sd = (seed * 97.0) as u32;
    let shutter = 0.5 / 24.0;
    for i in 0..clods {
        let b = i.wrapping_mul(37).wrapping_add(sd.wrapping_mul(101)).wrapping_add(900_000);
        let az = hu(b + 1) * TAU;
        let (sn, cs) = az.sin_cos();
        let s = hu(b + 2).powf(0.65) * w.smax(cs, sn) * 1.13;
        let lean = 0.62 + 0.85 * hu(b + 3);
        let big = hu(b + 4).powi(26);
        let pos = |t: f32| { let t = t.max(0.0); let k = 1.0 - 0.06 * t; v(w.c.0 + cs * (w.r0 + s * w.vr * lean * t * k), w.c.1 + sn * (w.r0 + s * w.vr * lean * t * k), w.c.2 + s * vz * t - 4.905 * t * t) };
        let (q0, q1) = (pos(t - shutter), pos(t));
        if q1.2 < 0.0 { continue }
        let (ax, ay, za) = cam.proj(q0); let (bx, by, zb) = cam.proj(q1);
        if za < 0.3 || zb < 0.3 { continue }
        let size = 0.014 + 0.05 * hu(b + 5).powi(3) + 0.34 * big;
        let rad = (size * cam.px / zb * 0.5).max(0.45);
        // big lumps tumble instead of smearing into rods
        let (ax, ay) = if rad > 2.5 { (mix(bx, ax, 0.25), mix(by, ay, 0.25)) } else { (ax, ay) };
        let cov = (size * cam.px / zb * 0.5 / rad).min(1.0);
        let (xa, xb) = ((ax.min(bx) - rad - 1.0).floor().max(0.0) as usize, ((ax.max(bx) + rad + 1.0).ceil().max(0.0) as usize).min(wd));
        let (ya, yb) = ((ay.min(by) - rad - 1.0).floor().max(0.0) as usize, ((ay.max(by) + rad + 1.0).ceil().max(0.0) as usize).min(ht));
        if xa >= xb || ya >= yb { continue }
        let dist = (q1 - cam.eye).len();
        let bi = bin(dist) as usize;
        let tr = lo[(ya / 2).min(hh - 1) * hw + (xa / 2).min(hw - 1)].tr[bi.saturating_sub(1)];
        // a lump is either in front of the sand or gone in it, never see-through
        let tr = if size > 0.10 { ss(0.45, 0.75, tr) } else { tr };
        if tr < 0.03 { continue }
        let tl = lp - q1; let dl = tl.len();
        let li = light * 24.0 / (6.0 + dl * dl * 0.42);
        let hot = if hu(b + 6) < 0.02 { (1.0 - t * 1.1).max(0.0) } else { 0.0 };
        let c0 = sand * (0.10 + 0.25 * hu(b + 7)) * (0.55 + 0.45 * warm);
        let sil = sat(cam.f.dot(tl * (1.0 / dl.max(0.1))));
        for y in ya..yb { for x in xa..xb {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let (d, _) = seg_dist(px, py, ax, ay, bx, by);
            // broken, angular outline for anything big enough to show one
            let mut facet = 0.0;
            let d = if rad > 3.0 { let a = (py - by).atan2(px - bx) + hu(b + 9) * TAU + t * (hu(b + 10) - 0.5) * 9.0; let k = 5.0 + (hu(b + 11) * 3.0).floor(); let u = (a / TAU * k).rem_euclid(1.0) - 0.5; facet = hash((a / TAU * k).floor() as i32, b as i32, 8) * sat(0.5 - (py - by) / rad); d * ((u * TAU / k).cos() / (PI / k).cos()) * (0.95 + 0.45 * hash((a / TAU * k).floor() as i32, b as i32, 3)) } else { d };
            let a = sat(rad - d + 0.5) * cov * tr * strength;
            if a < 0.004 { continue }
            let cc = c0 * (0.7 + 1.1 * facet) + lcol * (li * (0.012 + 0.03 * facet * (1.0 - 0.6 * sil))) + v(1.0, 0.55, 0.22) * (hot * 1.6);
            over(&mut img[y * wd + x], cc, a.min(1.0));
        }}
    }
    encode(&img)
}

// ======================================================================= 3. SPRAY
pub(crate) fn render_spray(c: &CamRow, wd: usize, ht: usize, _ft: f32, fr: f32, p: &Params) -> Vec<u8> {
    let f0 = p.scalar("f0", 0.0, fr);
    let life = p.scalar("life", 26.0, fr).max(1.0);
    let strength = sat(p.scalar("strength", 1.0, fr));
    if fr <= f0 || fr >= f0 + life || strength <= 0.001 { return vec![0; wd * ht * 4] }
    let cam = Cam::new(c, wd, ht);
    let ctr = p.vec3("center", v(0., 0., 0.), fr);
    let dir0 = p.vec3("dir", v(0., 0., 1.), fr).norm();
    let size = p.scalar("size", 1.0, fr).max(0.05);
    let ring = p.scalar("ring", 0.0, fr) > 0.5;
    let spread = p.scalar("spread", 0.55, fr);
    let sand = p.vec3("sand", SAND, fr);
    let back = p.scalar("backlight", 1.0, fr);
    let seed = (p.scalar("seed", 1.0, fr) * 71.0) as u32;
    let light = p.scalar("light", 1.0, fr);
    // a body landing: sand squeezed out along the line center..to, low and to both sides
    let end = p.vec3("to", ctr, fr);
    let line = (end - ctr).len();
    let along = if line > 0.05 { (end - ctr) * (1.0 / line) } else { v(1., 0., 0.) };
    let across = v(-along.1, along.0, 0.0);
    let many = 1.0 + (line / 2.5).min(3.0);
    // drawn in two passes when a model stands in the cloud: part 1 is what lies beyond `cut` metres, part 2 what is nearer
    let (part, cut) = (p.scalar("part", 0.0, fr) as i32, p.scalar("cut", 0.0, fr));
    let skip = |z: f32| (part == 1 && z < cut) || (part == 2 && z >= cut);
    let place = |b: u32, az: f32, lift: f32| -> (V, V) {
        let u = hu(b + 11); let s = if az < PI { 1.0 } else { -1.0 };
        let tip = (u - 0.5) * 1.5;
        (ctr + along * (line * u) + across * (s * size * 0.42 * (1.0 - 0.5 * (2.0 * u - 1.0).abs())), (across * s + along * (tip + 0.5 * (hu(b + 12) - 0.5)) + v(0., 0., lift)).norm())
    };
    let t = (fr - f0) / 24.0;
    let kd = key_dir();
    let mut img: Vec<Px> = vec![(v(0., 0., 0.), 0.0); wd * ht];
    let bas = |n: V| { let a = if n.2.abs() > 0.9 { v(1., 0., 0.) } else { v(0., 0., 1.) }; let x = n.cross(a).norm(); (x, n.cross(x)) };
    let fade = ss(life, life * 0.55, fr - f0) * strength;
    let toward = sat(cam.f.dot(v(kd.0, kd.1, 0.0).norm()));
    // soft puffs under the grains
    let mut puffs: Vec<(f32, V, f32, u32)> = (0..(90.0 * many) as u32).map(|i| {
        let b = i.wrapping_mul(41).wrapping_add(seed.wrapping_mul(17)).wrapping_add(31);
        let az = hu(b) * TAU;
        let (org, dl) = place(b, az, 0.10 + 0.42 * hu(b + 1).powi(2));
        let d = if line > 0.05 { dl } else if ring { v(az.cos(), az.sin(), 0.18 + 0.35 * hu(b + 1)) } else { let (x, y) = bas(dir0); (dir0 + (x * az.cos() + y * az.sin()) * (spread * 1.2 * hu(b + 1).sqrt())).norm() };
        let v0 = (1.2 + 5.2 * hu(b + 2)) * size.sqrt();
        let tau = 0.20;
        let mut q = org * f32::from(line > 0.05) + ctr * f32::from(line <= 0.05) + d * (v0 * tau * (1.0 - (-t / tau).exp()) * 1.5 + if ring { size * 0.35 } else { 0.0 });
        q.2 = (q.2 + 0.05).max(0.03);
        (cam.proj(q).2, q, size * (0.10 + 0.34 * (t / 0.5).sqrt()) * (0.6 + 0.8 * hu(b + 3)), b)
    }).collect();
    puffs.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (z, q, r, b) in puffs {
        if z < 0.15 || skip(z) { continue }
        let (sx, sy, _) = cam.proj(q);
        let rp = (r * cam.px / z).min(wd as f32 * 0.6);
        let (xa, xb) = ((sx - rp).floor().max(0.) as usize, ((sx + rp).ceil().max(0.) as usize).min(wd));
        let (ya, yb) = ((sy - rp).floor().max(0.) as usize, ((sy + rp).ceil().max(0.) as usize).min(ht));
        let al = (0.30 + 0.25 * hu(b + 5)) * fade * ss(0.0, 0.06, t);
        for y in ya..yb.max(ya) { for x in xa..xb.max(xa) {
            let (dx, dy) = ((x as f32 + 0.5 - sx) / rp, (sy - y as f32 - 0.5) / rp);
            let r2 = dx * dx + dy * dy;
            if r2 >= 1.0 { continue }
            let n = fbm2(dx * 1.7 + hu(b + 6) * 30.0, dy * 1.7 - t * 0.8 + hu(b + 7) * 30.0, 7, 4);
            let a = al * ss(1.0, 0.2, r2.sqrt() + (0.5 - n) * 0.9) * ss(0.25, 0.62, n + 0.15 * (1.0 - r2));
            if a < 0.003 { continue }
            let lit = sat(0.5 + 0.55 * dy + 0.2 * dx);
            let col = sand * ((0.45 + 1.0 * lit) * light) + v(0.62, 0.30, 0.11) * (back * toward * ss(0.65, 0.2, n) * lit * 0.55 * light);
            over(&mut img[y * wd + x], col, a);
        }}
    }
    // grains: thousands of short ballistic streaks that catch the low light
    let n = (p.scalar("grains", 1.0, fr) * 9000.0 * many) as u32;
    for i in 0..n {
        let b = i.wrapping_mul(29).wrapping_add(seed.wrapping_mul(43)).wrapping_add(50_000);
        let az = hu(b) * TAU;
        let (org, dl) = place(b, az, 0.25 + 1.0 * hu(b + 1).powi(2));
        let d = if line > 0.05 { dl } else if ring { v(az.cos(), az.sin(), 0.35 + 1.1 * hu(b + 1)).norm() } else { let (x, y) = bas(dir0); (dir0 + (x * az.cos() + y * az.sin()) * (spread * hu(b + 1).sqrt())).norm() };
        let v0 = (0.8 + 6.4 * hu(b + 2).powf(1.4)) * size.sqrt();
        let start = if line > 0.05 { org } else { ctr } + if line > 0.05 { v(0., 0., 0.) } else if ring { v(az.cos(), az.sin(), 0.0) * (size * (0.25 + 0.3 * hu(b + 3))) } else { v(hu(b + 3) - 0.5, hu(b + 4) - 0.5, 0.0) * (0.3 * size) };
        let at = |t: f32| { let t = t.max(0.0); let k = (1.0 - (-1.4 * t).exp()) / 1.4; start + d * (v0 * k) + v(0., 0., -4.905 * t * t) };
        let q1 = at(t);
        if q1.2 < 0.0 { continue }
        let q0 = at(t - 0.4 / 24.0);
        let (ax, ay, za) = cam.proj(q0); let (bx, by, zb) = cam.proj(q1);
        if za < 0.1 || zb < 0.1 || skip(zb) { continue }
        let s = 0.0008 + 0.0022 * hu(b + 5).powi(2) + 0.009 * hu(b + 6).powi(24) * size.sqrt();
        let rw = s * cam.px / zb;
        let rad = rw.clamp(0.42, 9.0);
        let cov = (rw / rad).min(1.0).max(0.30);
        let (xa, xb) = ((ax.min(bx) - rad - 1.).floor().max(0.) as usize, ((ax.max(bx) + rad + 1.).ceil().max(0.) as usize).min(wd));
        let (ya, yb) = ((ay.min(by) - rad - 1.).floor().max(0.) as usize, ((ay.max(by) + rad + 1.).ceil().max(0.) as usize).min(ht));
        let glint = back * toward * hu(b + 7).powi(3);
        let col = sand * ((0.35 + 1.2 * hu(b + 8)) * light) + v(1.0, 0.50, 0.17) * (glint * 0.75 * light);
        for y in ya..yb.max(ya) { for x in xa..xb.max(xa) {
            let (dd, _) = seg_dist(x as f32 + 0.5, y as f32 + 0.5, ax, ay, bx, by);
            let a = sat(rad - dd + 0.5) * cov * fade;
            if a > 0.004 { over(&mut img[y * wd + x], col, a.min(1.0)) }
        }}
    }
    encode(&img)
}

// ======================================================================= 4. FOOTPRINTS
/// Height of one print in local metres: x across, y forward. kind 0 boot, 1 three-toed giant (unit = length 1).
fn print_h(x: f32, y: f32, kind: f32) -> f32 {
    let d = if kind < 0.5 {
        let sole = (((x + 0.02 * (y * 3.0).sin()) / 0.17).powi(2) + ((y - 0.17) / 0.30).powi(2)).sqrt() - 1.0;
        let heel = ((x / 0.14).powi(2) + ((y + 0.31) / 0.16).powi(2)).sqrt() - 1.0;
        smin(sole * 0.17, heel * 0.14, 0.05)
    } else {
        let pad = ((x / 0.20).powi(2) + ((y + 0.22) / 0.22).powi(2)).sqrt() * 0.20 - 0.20;
        let toe = |ex: f32, ey: f32| cap(v(x, y, 0.), v(ex * 0.18, -0.10, 0.), v(ex, ey, 0.), 0.105, 0.045);
        smin(smin(pad, toe(0.0, 0.50), 0.06), smin(toe(-0.33, 0.30), toe(0.33, 0.30), 0.02), 0.06)
    };
    let tread = if kind < 0.5 { 0.07 * ((y * 44.0).sin() * 0.5 + 0.5) } else { 0.0 };
    // slumped edge: dry sand never keeps a sharp wall
    let n = fbm2(x * 9.0, y * 9.0, 12, 3) - 0.5;
    let d = d + n * 0.050;
    -ss(0.035, -0.085, d) * (1.0 - tread) * (0.9 + 0.5 * n) + 0.30 * (-((d - 0.055) / 0.055).powi(2)).exp() * (1.0 + 1.4 * n)
}
pub(crate) fn render_prints(c: &CamRow, wd: usize, ht: usize, _ft: f32, fr: f32, p: &Params) -> Vec<u8> {
    let cam = Cam::new(c, wd, ht);
    let (a, b) = (p.vec3("from", v(0., 0., 0.), fr), p.vec3("to", v(0., 6., 0.), fr));
    let len = p.scalar("size", 0.32, fr).max(0.02);
    let stride = p.scalar("stride", 0.78, fr).max(0.05);
    let gauge = p.scalar("gauge", 0.13, fr);
    let kind = p.scalar("kind", 0.0, fr);
    let f0 = p.scalar("f0", -1000.0, fr);
    let rate = p.scalar("rate", 11.0, fr).max(0.1);
    let op = sat(p.scalar("strength", 1.0, fr));
    let key = p.scalar("key", 1.0, fr);
    let n = (((b - a).len() / stride) as i32 + 1).min(400);
    let dir = (b - a).norm();
    let side = v(dir.1, -dir.0, 0.0);
    let shown = ((fr - f0) / rate).floor() as i32 + 1;
    if op <= 0.0 { return vec![0; wd * ht * 4] }
    let l = key_dir();
    let img = bands(wd, ht, (v(0., 0., 0.), 0f32), |y0, y1, out| {
        for y in y0..y1 { for x in 0..wd {
            let d = cam.ray(x as f32 + 0.5, y as f32 + 0.5);
            if d.2 > -1e-4 { continue }
            let t = (a.2 - cam.eye.2) / d.2;
            let q = cam.eye + d * t - a;
            let (al, ac) = (q.dot(dir), q.dot(side));
            let h = |al: f32, ac: f32| -> f32 {
                let mut o = 0.0;
                let i0 = (al / stride).round() as i32;
                for i in i0 - 1..=i0 + 1 {
                    if i < 0 || i >= n || i >= shown { continue }
                    let sg = if i & 1 == 0 { 1.0 } else { -1.0 };
                    let j = 0.10 * (hu(i as u32 + 9) - 0.5);
                    let (px, py) = ((ac - sg * gauge + j * len * 0.4) / len, (al - i as f32 * stride) / len);
                    let (s, c) = (sg * 0.10 + j).sin_cos();
                    let (px, py) = (px * c - py * s, px * s + py * c);
                    if px.abs() < 0.9 && py.abs() < 0.95 { o += print_h(px, py, kind) * (0.85 + 0.3 * hu(i as u32 + 77)) }
                }
                o
            };
            let e = (t / cam.px * 1.2).max(len * 0.02);
            let h0 = h(al, ac);
            let (gx, gy) = ((h(al + e, ac) - h0) / e, (h(al, ac + e) - h0) / e);
            if h0.abs() + (gx.abs() + gy.abs()) * len < 0.01 { continue }
            let depth = 0.11 * len;
            let nrm = (v(0., 0., 1.) - dir * (gx * depth) - side * (gy * depth)).norm();
            let flat = l.2.max(0.05);
            let rel = nrm.dot(l).max(0.0) / flat;                 // 1 = same as the floor around it
            let ao = 1.0 - 0.45 * sat(-h0);
            let vis = key_vis(cam.eye + d * t, l, _ft) * key;
            // in shade only the soft sky shapes the print
            let k = mix(1.0 - 0.30 * sat(-h0) + 0.10 * sat(h0) + 0.25 * (nrm.2 - 1.0), rel * ao, 0.15 + 0.85 * sat(vis));
            let o = &mut out[(y - y0) * wd + x];
            if k < 1.0 { let s = sat((1.0 - k) * 1.05) * op * 0.86; *o = (v(0.010, 0.004, 0.003) * s, s) }
            else { let s = sat((k - 1.0) * 0.55) * op * 0.85; *o = (v(0.80, 0.34, 0.13) * (s * (0.08 + 0.72 * sat(vis))), s * (0.25 + 0.75 * sat(vis))) }
        }}
    });
    encode(&img)
}

// ======================================================================= 5. STAR / FLASH
pub(crate) fn render_star(c: &CamRow, wd: usize, ht: usize, ft: f32, fr: f32, p: &Params) -> Vec<u8> {
    let pw = p.scalar("power", 0.0, fr).max(0.0);
    let white = sat(p.scalar("white", 0.0, fr));
    let glow = p.scalar("glow", 0.0, fr).max(0.0);
    if pw <= 0.0005 && white <= 0.0 && glow <= 0.0 { return vec![0; wd * ht * 4] }
    let cam = Cam::new(c, wd, ht);
    let pos = p.vec3("pos", v(0., 60., 120.), fr);
    let tail = p.vec3("tail", v(0.12, 0.10, 1.0), fr).norm();
    let col = p.vec3("color", v(0.72, 0.90, 1.0), fr);
    let (sx, sy, z) = cam.proj(pos);
    let (tx_, ty_, _) = cam.proj(pos + tail * 10.0);
    let vis = z > 0.1;
    let s = wd as f32 / 540.0;
    let core = (1.1 + 7.0 * pw.sqrt() + 14.0 * pw * pw) * s;
    let (mut dx, mut dy) = (tx_ - sx, ty_ - sy);
    let dl = (dx * dx + dy * dy).sqrt().max(1e-3);
    dx /= dl; dy /= dl;
    let tl = (10.0 + 150.0 * pw) * s;
    let img = bands(wd, ht, (v(0., 0., 0.), 0f32), |y0, y1, out| {
        for y in y0..y1 { for x in 0..wd {
            let mut e = v(0., 0., 0.);
            if vis && pw > 0.0 {
                let (ax, ay) = (x as f32 + 0.5 - sx, y as f32 + 0.5 - sy);
                let r = (ax * ax + ay * ay).sqrt();
                let hot = (-(r / core).powi(2)).exp() * 2.6 * pw.min(1.0).powf(0.25);
                let halo = 0.55 * pw / (1.0 + (r / (core * 1.9)).powi(2)) + 0.10 * pw / (1.0 + (r / (core * 9.0)).powi(2));
                // short cross made by the lens, uneven so it does not look like clip art
                let sp = |u: f32, w: f32, l: f32, k: f32| (-(w / (0.55 * s + 0.05 * core)).abs()).exp() * (-(u / (l * core)).abs()).exp() * k;
                let cross = sp(ax, ay, 5.2, 0.85) + sp(ay, ax, 2.6, 0.55);
                // tail back along the path, broken by turbulence
                let (al, ac) = (ax * dx + ay * dy, ax * -dy + ay * dx);
                let mut tw = 0.0;
                if al > 0.0 {
                    let k = al / tl;
                    let n = noise2(al / (9.0 * s) + ft * 22.0, ac / (3.0 * s), 5);
                    tw = (-k * 2.4).exp() * (-(ac / (core * 0.55 * (1.0 + 1.4 * k)) + (n - 0.5) * 0.9 * k).powi(2)).exp() * (0.55 + 0.7 * n);
                }
                e = v(1., 1., 1.) * hot + col * (halo + cross * pw.min(1.0) + tw * pw.min(1.2));
            }
            if glow > 0.0 && vis {
                let r = ((x as f32 + 0.5 - sx).powi(2) + (y as f32 + 0.5 - sy).powi(2)).sqrt() / (ht as f32);
                e += col * (glow * (0.9 * (-(r / 0.16).powi(2)).exp() + 0.42 / (1.0 + (r / 0.13).powi(2))));
            }
            let a = sat(e.0.max(e.1).max(e.2) * 0.85);
            let mut o = (e, a);
            if white > 0.0 { o.0 = o.0 * (1.0 - white) + v(1.0, 1.0, 1.0) * white; o.1 = o.1 * (1.0 - white) + white }
            out[(y - y0) * wd + x] = o;
        }}
    });
    encode(&img)
}

// ======================================================================= 6. GLASS
pub(crate) fn render_glass(c: &CamRow, wd: usize, ht: usize, ft: f32, fr: f32, p: &Params) -> Vec<u8> {
    let on = sat(p.scalar("on", 1.0, fr));
    if on <= 0.001 { return vec![0; wd * ht * 4] }
    let cam = Cam::new(c, wd, ht);
    let ctr = p.vec3("center", v(0., 0., 0.), fr);
    let sz = p.vec3("size", v(1.6, 1.6, 2.2), fr);
    let yaw = p.scalar("yaw", 0.0, fr).to_radians();
    let col = p.vec3("color", v(0.80, 0.74, 1.0), fr);
    let shake = sat(p.scalar("shake", 0.0, fr));
    let dust = sat(p.scalar("dust", 1.0, fr));
    let seed = (p.scalar("seed", 1.0, fr) * 37.0) as u32;
    let (sn, cs) = yaw.sin_cos();
    let wp = |x: f32, y: f32, z: f32| ctr + v(x * cs - y * sn, x * sn + y * cs, z);
    let (hx, hy, hz) = (sz.0 * 0.5, sz.1 * 0.5, sz.2);
    let corner = |i: u32| wp(if i & 1 == 0 { -hx } else { hx }, if i & 2 == 0 { -hy } else { hy }, if i & 4 == 0 { 0.0 } else { hz });
    let mut img: Vec<Px> = vec![(v(0., 0., 0.), 0.0); wd * ht];
    let s = wd as f32 / 540.0;
    let flick = 1.0 - shake * (0.35 + 0.65 * noise2(ft * 21.0, 0.5, seed as i32));
    let mut add = |x: usize, y: usize, e: V| { let o = &mut img[y * wd + x]; o.0 += e; o.1 = o.1.max(sat(e.0.max(e.1).max(e.2))) };
    let mut line = |a: V, b: V, id: u32, k: f32| {
        let (za, zb) = ((a - cam.eye).dot(cam.f), (b - cam.eye).dot(cam.f));
        if za < NEAR && zb < NEAR { return }
        let cl = |p: V, q: V, zp: f32, zq: f32| if zp < NEAR { mixv(p, q, (NEAR - zp) / (zq - zp)) } else { p };
        let (a2, b2) = (cl(a, b, za, zb), cl(b, a, zb, za));
        let (ax, ay, z0) = cam.proj(a2); let (bx, by, z1) = cam.proj(b2);
        let len = (b - a).len();
        let reach = 11.0 * s;
        let (xa, xb) = ((ax.min(bx) - reach).floor().max(0.) as usize, ((ax.max(bx) + reach).ceil().max(0.) as usize).min(wd));
        let (ya, yb) = ((ay.min(by) - reach).floor().max(0.) as usize, ((ay.max(by) + reach).ceil().max(0.) as usize).min(ht));
        for y in ya..yb.max(ya) { for x in xa..xb.max(xa) {
            let (d, u) = seg_dist(x as f32 + 0.5, y as f32 + 0.5, ax, ay, bx, by);
            if d > reach { continue }
            let uw = u * z0 / mix(z1, z0, u).max(1e-4);             // perspective-correct place on the edge
            let m = uw * len;
            // broken light: most of the edge is nearly invisible, facets catch and a glint runs along
            let facet = ss(0.46, 0.80, noise2(m * 3.1 + id as f32 * 7.7, ft * 0.35, 3));
            let run = (-(((ft * 0.55 + hu(seed + id)) % 1.6 - 0.3 - uw) / 0.055).powi(2)).exp();
            let ends = (-(m.min(len - m) / 0.05).powi(2)).exp();
            let i = (0.13 + 0.62 * facet + 1.5 * run + 0.55 * ends) * k * flick * on;
            let core = (-(d / (0.62 * s)).powi(2)).exp();
            let halo = (-(d / (3.3 * s)).powi(2)).exp() * 0.16 + 0.03 / (1.0 + (d / (3.0 * s)).powi(2)) * ss(reach, reach * 0.5, d);
            let e = mixv(col, v(1., 1., 1.), 0.55) * (core * i) + col * (halo * i);
            if e.1 > 0.002 { add(x, y, e) }
        }}
    };
    for (a, b) in [(0, 1), (2, 3), (0, 2), (1, 3), (4, 5), (6, 7), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)] {
        let floor = a < 4 && b < 4;
        line(corner(a), corner(b), a * 9 + b, if floor { 0.8 } else { 1.0 });
    }
    // sand landing on the invisible top, sliding to its edge and falling off
    if dust > 0.0 {
        for i in 0..(2400.0 * dust) as u32 {
            let b = i.wrapping_mul(23).wrapping_add(seed * 91).wrapping_add(777);
            let cyc = 1.1 + 0.9 * hu(b);
            let k = (ft / cyc + hu(b + 1)).fract() * cyc;
            let side = (hu(b + 2) * 4.0) as u32;
            let along = (hu(b + 3) - 0.5) * 2.0;
            let (ox, oy) = match side { 0 => (1.0, along), 1 => (-1.0, along), 2 => (along, 1.0), _ => (along, -1.0) };
            let at = |k: f32| -> V {
                let slide = 0.55 + 0.2 * hu(b + 4);
                if k < slide { let q = k / slide; let m = mix(0.25 + 0.4 * hu(b + 5), 1.0, q * q); let (x, y) = if side < 2 { (ox * m * hx, oy * hy) } else { (ox * hx, oy * m * hy) }; wp(x, y, hz + 0.006) }
                else { let f = k - slide; let o = 0.35 * f; let (x, y) = if side < 2 { (ox * (hx + o), oy * hy) } else { (ox * hx, oy * (hy + o)) }; wp(x, y, hz - 4.905 * f * f) }
            };
            let (q0, q1) = (at((k - 0.012).max(0.0)), at(k));
            if q1.2 < ctr.2 { continue }
            let (ax, ay, za) = cam.proj(q0); let (bx, by, zb) = cam.proj(q1);
            if za < 0.1 || zb < 0.1 { continue }
            let rw = (0.0010 + 0.0022 * hu(b + 7).powi(3)) * cam.px / zb; let rad = rw.clamp(0.45, 3.0); let gcov = (rw / rad).min(1.0).max(0.35);
            let (xa, xb) = ((ax.min(bx) - rad - 1.).floor().max(0.) as usize, ((ax.max(bx) + rad + 1.).ceil().max(0.) as usize).min(wd));
            let (ya, yb) = ((ay.min(by) - rad - 1.).floor().max(0.) as usize, ((ay.max(by) + rad + 1.).ceil().max(0.) as usize).min(ht));
            for y in ya..yb.max(ya) { for x in xa..xb.max(xa) {
                let (d, _) = seg_dist(x as f32 + 0.5, y as f32 + 0.5, ax, ay, bx, by);
                let a = sat(rad - d + 0.5) * 0.85 * gcov * on;
                if a > 0.004 { over(&mut img[y * wd + x], v(0.40, 0.27, 0.24) * (0.5 + 0.9 * hu(b + 6)), a) }
            }}
        }
    }
    encode(&img)
}

// ======================================================================= 7. DUMMY (scale stand-in for tests, never for a film)
/// Plain grey mannequin, 1 unit tall. pose 0 stands looking up, 1 shields someone on the ground, 2 lies on its back.
fn dummy_sd(p: V, pose: f32) -> f32 {
    let k = ss(0.0, 1.0, pose.min(1.0));
    let lie = ss(1.0, 2.0, pose);
    let p = if lie > 0.0 { let a = lie * PI * 0.5; v(p.0, p.1 * a.cos() - (p.2 - 0.075 * lie) * a.sin(), p.1 * a.sin() + (p.2 - 0.075 * lie) * a.cos()) } else { p };
    let m = |a: V, b: V| mixv(a, b, k * (1.0 - lie));
    let hip = m(v(0., 0., 0.52), v(0., 0.10, 0.30));
    let chest = m(v(0., 0.01, 0.745), v(0., -0.10, 0.47));
    let neck = m(v(0., 0.015, 0.845), v(0., -0.19, 0.525));
    let head = m(v(0., -0.005, 0.935), v(0., -0.245, 0.50));
    let q = v(p.0.abs(), p.1, p.2);
    let mut d = cap(v(p.0 * 0.72, p.1, p.2), hip, chest, 0.068, 0.082);
    d = smin(d, cap(q, chest + v(0.0, 0., 0.045), chest + v(0.115, 0., 0.045), 0.055, 0.045), 0.05);
    d = smin(d, cap(p, neck, neck + (head - neck) * 0.4, 0.034, 0.032), 0.02);
    d = d.min(ell(p - head, v(0.050, 0.060, 0.072)));
    let sg = if p.0 > 0.0 { 1.0 } else { -1.0 };
    let knee = m(v(0.062, -0.015, 0.285), v(0.085, if sg > 0.0 { -0.09 } else { 0.10 }, if sg > 0.0 { 0.25 } else { 0.05 }));
    let foot = m(v(0.070, 0.0, 0.045), v(0.085, if sg > 0.0 { -0.05 } else { 0.32 }, 0.040));
    d = smin(d, cap(q, hip + v(0.045, 0., -0.01), knee, 0.056, 0.038), 0.03);
    d = d.min(cap(q, knee, foot, 0.038, 0.024));
    d = d.min(cap(q, foot + v(0., 0.02, -0.02), foot + v(0.006, -0.085, -0.024), 0.024, 0.018));
    let sh = chest + v(0.122, 0., 0.045);
    let el = m(v(0.150, 0.015, 0.63), v(0.15, -0.21, 0.42));
    let ha = m(v(0.150, -0.030, 0.48), v(0.06, -0.33, 0.36));
    d = d.min(cap(q, sh, el, 0.034, 0.026)).min(cap(q, el, ha, 0.026, 0.020)).min(ell(q - ha, v(0.022, 0.028, 0.038)));
    d
}
pub(crate) fn render_dummy(c: &CamRow, wd: usize, ht: usize, ft: f32, fr: f32, p: &Params) -> Vec<u8> {
    let cam = Cam::new(c, wd, ht);
    let at = p.vec3("at", v(0., 0., 0.), fr);
    let hgt = p.scalar("height", 1.9, fr);
    let pose = p.scalar("pose", 0.0, fr);
    let (sn, cs) = p.scalar("yaw", 0.0, fr).to_radians().sin_cos();
    let key = p.scalar("key", 1.0, fr);
    let (star, sp) = (p.vec3("star", v(0., 60., 120.), fr), p.scalar("starlight", 0.0, fr));
    let l = key_dir();
    let col = p.vec3("color", v(0.27, 0.26, 0.25), fr);
    let sd = |w: V| { let q = (w - at) * (1.0 / hgt); dummy_sd(v(q.0 * cs + q.1 * sn, -q.0 * sn + q.1 * cs, q.2), pose) * hgt };
    let shade = |q: V, dir: V, far: f32| { let (mut t, mut s) = (0.03 * hgt, 1.0f32); for _ in 0..36 { let d = sd(q + dir * t); if d < 0.002 { return 0.0 } s = s.min(9.0 * d / t); t += d.clamp(0.015, 0.4); if t > far { break } } sat(s) };
    let vis = key_vis(at + v(0., 0., hgt * 0.6), l, ft) * key;
    let mid = at + v(0., 0., hgt * 0.5);
    let img = bands(wd, ht, (v(0., 0., 0.), 0f32), |y0, y1, out| {
        for y in y0..y1 { for x in 0..wd {
            let mut acc = (v(0., 0., 0.), 0.0f32);
            for (ox, oy) in [(0.25, 0.25), (0.75, 0.75)] {
                let d = cam.ray(x as f32 + ox, y as f32 + oy);
                let near = { let t = (mid - cam.eye).dot(d); (cam.eye + d * t - mid).len() };
                let mut hit = -1.0;
                if near < hgt * 0.85 {
                    let mut t = ((mid - cam.eye).len() - hgt).max(0.05);
                    for _ in 0..90 { let k = sd(cam.eye + d * t); if k < 0.0012 * t.max(0.6) * 0.5 { hit = t; break } t += k; if t > (mid - cam.eye).len() + hgt { break } }
                }
                if hit > 0.0 {
                    let q = cam.eye + d * hit; let e = 0.004 * hgt;
                    let n = v(sd(q + v(e, 0., 0.)) - sd(q - v(e, 0., 0.)), sd(q + v(0., e, 0.)) - sd(q - v(0., e, 0.)), sd(q + v(0., 0., e)) - sd(q - v(0., 0., e))).norm();
                    let sl = (star - q).norm();
                    let ao = 0.35 + 0.65 * sat(sd(q + n * (0.10 * hgt)) / (0.10 * hgt));
                    let fres = (1.0 + n.dot(d)).max(0.0).powi(3);
                    let kl = n.dot(l).max(0.0) * vis; let st = n.dot(sl).max(0.0);
                    let c = v(col.0 * 1.0, col.1 * 0.62, col.2 * 0.27) * (kl * 2.4 * if kl > 0.0 { shade(q + n * 0.01, l, 4.0) } else { 0.0 })
                        + v(col.0 * 0.80, col.1 * 0.92, col.2) * (st * sp * if st > 0.0 { shade(q + n * 0.01, sl, 4.0) } else { 0.0 })
                        + col * 0.16 * ao * (0.4 + 0.6 * key) + v(1.0, 0.55, 0.22) * (fres * vis * 0.35 * sat(n.dot(l) + 0.4)) + v(0.8, 0.92, 1.0) * (fres * sp.min(2.0) * 0.30 * sat(n.dot(sl) + 0.4));
                    acc.0 += c * 0.5; acc.1 += 0.5;
                } else if d.2 < -1e-4 {
                    let t = (at.2 - cam.eye.2) / d.2; let q = cam.eye + d * t;
                    if (q - at).len() < hgt * 3.2 {
                        let sl = (star - q).norm();
                        let kv = vis; let sv = sp * sl.2.max(0.0);
                        let a = (kv * (1.0 - shade(q, l, hgt * 3.0)) + sv * (1.0 - shade(q, sl, hgt * 3.0))) / (kv + sv + 0.10);
                        let ct = 0.55 * (1.0 - sat(sd(q) / (0.12 * hgt)));
                        let a = (a * 0.80 + ct * (1.0 - a)).clamp(0.0, 0.88) * ss(hgt * 3.2, hgt * 2.0, (q - at).len());
                        acc.0 += v(0.006, 0.002, 0.002) * (a * 0.5); acc.1 += a * 0.5;
                    }
                }
            }
            out[(y - y0) * wd + x] = acc;
        }}
    });
    encode(&img)
}

// ======================================================================= schema
pub(crate) fn schema(effect: &str, key: &str) -> Option<bool> {
    let (sc, ve): (&[&str], &[&str]) = match effect {
        "arena" => (&["cheer", "hush", "chant", "hit", "starlight", "starrows", "key", "crowd", "eyes", "beams", "haze", "floor", "awnings"], &["star", "look", "hitpos"]),
        "sandwall" => (&["f0", "strength", "height", "seed", "lean", "radius", "dust", "light", "key", "clods"], &["center", "color", "sand"]),
        "spray" => (&["f0", "life", "strength", "size", "ring", "spread", "backlight", "seed", "grains", "light", "part", "cut"], &["center", "to", "dir", "sand"]),
        "prints" => (&["size", "stride", "gauge", "kind", "f0", "rate", "strength", "key"], &["from", "to"]),
        "star" => (&["power", "white", "glow"], &["pos", "tail", "color"]),
        "glass" => (&["on", "yaw", "shake", "dust", "seed"], &["center", "size", "color"]),
        "dummy" => (&["height", "pose", "yaw", "key", "starlight"], &["at", "star", "color"]),
        _ => return None,
    };
    if sc.contains(&key) { Some(false) } else if ve.contains(&key) { Some(true) } else { None }
}
