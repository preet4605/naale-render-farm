//! Patterns made in code, wear, and how much a surface mirrors the place round it.
//! Everything is worked out from a point in the owner's own space, so it stays put while the owner moves.
//! "Surfaces: patterns, wear and shine" in FILM.md lists the keys.
use crate::json::*;
use crate::solid::outline;
use reelcore::{m::*, scene::Mat};

pub const PATTERNS: [&str; 7] = ["lines", "chevrons", "scales", "weave", "hexagons", "stitching", "symbol"];
const LINES: usize = 0;
const CHEVRONS: usize = 1;
const SCALES: usize = 2;
const WEAVE: usize = 3;
const HEXAGONS: usize = 4;
const STITCHING: usize = 5;
const SYMBOL: usize = 6;

#[derive(Clone, PartialEq, Debug)]
pub struct Pattern { pub kind: usize, pub color: Option<V>, pub size: f32, pub width: f32, pub turn: (f32, f32), pub at: (f32, f32), pub repeat: f32, pub raise: f32, pub glow: f32, pub pts: Vec<[f32; 2]> }
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Wear { pub scratches: f32, pub dirt: f32, pub edges: f32, pub cracks: f32, pub color: V }
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Extra { pub pattern: Option<Pattern>, pub wear: Option<Wear>, pub reflect: f32 }

/// Where a point lies on its owner. `p`: in the owner's space. `n`: which way the side faces there.
/// `wrap`: around and along, for things that are round a bone, with the distance once round. `edge`: to the nearest edge of the part.
#[derive(Clone, Copy)]
pub struct At { pub p: V, pub n: V, pub wrap: Option<(f32, f32, f32)>, pub edge: Option<f32> }

fn within(n: &N, k: &str, d: f32, lo: f32, hi: f32) -> f32 { let x = n.f(k, d); if !(lo..=hi).contains(&x) { n.get(k).bad(&format!("keep \"{k}\" between {lo} and {hi}")) } x }

pub fn pattern(n: &N) -> Pattern {
    let obj = n.is_obj();
    if obj { n.only(&["kind", "color", "size", "width", "turn", "at", "repeat", "raise", "glow", "points"]) }
    let name = if obj { n.s("kind", "lines") } else { n.str() };
    let kind = if obj { n.get("kind").pick(name, &PATTERNS) } else { n.pick(name, &PATTERNS) };
    let mut p = Pattern { kind, color: None, size: [0.05, 0.06, 0.04, 0.022, 0.035, 0.045, 0.09][kind], width: [0.3, 0.3, 0.14, 0.5, 0.12, 0.3, 0.5][kind], turn: (0., 1.), at: (0., 0.), repeat: 0., raise: [0.0006, 0.0006, 0.0018, 0.0012, 0.0012, 0.0008, 0.0012][kind], glow: 0., pts: vec![] };
    if obj {
        if n.has("color") { p.color = Some(color(&n.get("color"))) }
        p.size = within(n, "size", p.size, 0.006, 1.);
        p.width = within(n, "width", p.width, 0.02, 0.95);
        let t = within(n, "turn", 0., -360., 360.).to_radians();
        p.turn = t.sin_cos();
        if n.has("at") { let a = n.get("at").nums(); if a.len() != 2 { n.get("at").bad("[around, along] in metres from the middle of the part") } p.at = (a[0], a[1]) }
        p.repeat = within(n, "repeat", 0., 0., 2.);
        p.raise = within(n, "raise", p.raise, -0.006, 0.006);
        p.glow = within(n, "glow", 0., 0., 8.);
        for q in n.get("points").items() { let a = q.nums(); if a.len() != 2 || a.iter().any(|x| x.abs() > 1.) { q.bad("[x, y], each between -0.5 and 0.5 of the symbol's size") } p.pts.push([a[0], a[1]]) }
    }
    if kind == SYMBOL && (p.pts.len() < 3 || p.pts.len() > 24) { n.bad("a symbol needs \"points\": 3 to 24 [x, y] corners of its outline, each from -0.5 to 0.5") }
    if kind != SYMBOL && !p.pts.is_empty() { n.get("points").bad("only a \"symbol\" takes points") }
    p
}
pub fn wear(n: &N) -> Wear {
    let dirt = hex("#3d2f20").unwrap();
    if !n.is_obj() { let x = n.num(); if !(0. ..=1.).contains(&x) { n.bad("how worn, 0 to 1") } return Wear { scratches: x, dirt: x, edges: x, cracks: 0., color: dirt } }
    n.only(&["scratches", "dirt", "edges", "cracks", "color"]);
    let f = |k: &str| within(n, k, 0., 0., 1.);
    Wear { scratches: f("scratches"), dirt: f("dirt"), edges: f("edges"), cracks: f("cracks"), color: if n.has("color") { color(&n.get("color")) } else { dirt } }
}

/// Coverage of a band of half width `h` round distance 0, softened over `f`.
#[inline(always)]
fn band(d: f32, h: f32, f: f32) -> f32 { ss(h + f, h - f, d) }
/// Distance to the nearest multiple of `p`.
#[inline(always)]
fn near(x: f32, p: f32) -> f32 { (x - (x / p).round() * p).abs() }

impl Pattern {
    /// (how much of the pattern colour, height 0..1) at surface point (u, v); `pu`: the period round a closed part.
    fn flat(&self, u: f32, v_: f32, f: f32, pu: f32) -> (f32, f32) {
        let (s, w) = (self.size, self.width);
        let (u, v_) = if self.turn == (0., 1.) { (u, v_) } else { (u * self.turn.1 + v_ * self.turn.0, v_ * self.turn.1 - u * self.turn.0) };
        let f = f.max(0.0004);
        // finer than the picture can show: settle to the average, so nothing sparkles or crawls
        let fade = ss(s * 0.22, s * 0.55, f);
        let mix_ = |m: f32, avg: f32| mix(m, avg, fade);
        match self.kind {
            LINES => { let m = band(near(v_, s), s * w * 0.5, f); (mix_(m, w), m) }
            CHEVRONS => {
                let q = (u / pu).rem_euclid(1.);
                let m = band(near(v_ + (q - 0.5).abs() * pu * 0.9, s), s * w * 0.5, f);
                (mix_(m, w), m)
            }
            SCALES => {
                // rows of round scales, each overlapping the one below
                let row = s * 0.52;
                let j = (v_ / row).floor();
                let mut hit = (0f32, 0f32);
                for dj in [1., 0.] {
                    let y = j + dj;
                    let x = (u / pu - 0.5 * y.rem_euclid(2.)).round() * pu + 0.5 * y.rem_euclid(2.) * pu;
                    let d = ((u - x).powi(2) + (v_ - y * row).powi(2)).sqrt() - s * 0.58;
                    if d < f { let edge = band(d.abs(), s * w * 0.35, f); hit = (edge, sat(-d / (s * 0.3))); break }
                }
                (mix_(hit.0, w), hit.1)
            }
            WEAVE => {
                let (a, b) = ((u / pu).floor(), (v_ / s).floor());
                let (x, y) = ((u / pu - a - 0.5).abs() * 2., (v_ / s - b - 0.5).abs() * 2.);
                let up = (a + b).rem_euclid(2.) < 1.;
                let across = if up { x } else { y };
                let m = if up { 1. } else { 0. };
                // each strand is round across and dips under at its ends
                let h = (1. - across * across).max(0.).sqrt();
                (mix_(m * (0.65 + 0.35 * h), w * 0.8), mix_(h, 0.6))
            }
            HEXAGONS => {
                let (hx, hy) = (pu, s * 1.732);
                let cell = |ox: f32, oy: f32| { let x = u - ((u - ox) / hx).round() * hx - ox; let y = v_ - ((v_ - oy) / hy).round() * hy - oy; (x, y) };
                let (a, b) = (cell(0., 0.), cell(hx * 0.5, hy * 0.5));
                let q = if a.0 * a.0 + a.1 * a.1 < b.0 * b.0 + b.1 * b.1 { a } else { b };
                let (x, y) = (q.0.abs() * s / pu, q.1.abs());
                let e = s * 0.5 - x.max(x * 0.5 + y * 0.866);
                let m = band(e, s * w * 0.5, f);
                (mix_(m, w * 1.6), 1. - m)
            }
            STITCHING => {
                let dash = pu / (pu / (s * 0.22)).round().max(1.);
                let t = (u / dash).rem_euclid(1.);
                let on = ss(0.02, 0.02 + f / dash, t) * ss(0.68, 0.68 - f / dash, t);
                let m = band(near(v_, s), w * 0.004, f) * on;
                (mix_(m, w * 0.08), m)
            }
            _ => {
                let (mut x, mut y) = (u - self.at.0, v_ - self.at.1);
                if self.repeat > 0. { x -= (x / self.repeat).round() * self.repeat; y -= (y / self.repeat).round() * self.repeat }
                if x.abs() > s || y.abs() > s { return (0., 0.) }
                let d = outline((x / s, y / s), &self.pts) * s;
                let m = ss(f, -f, d);
                (m, m)
            }
        }
    }
    /// Same over any surface: wrapped where the part is round a bone, otherwise blended from the three flat views.
    fn on(&self, a: &At, f: f32) -> (f32, f32) {
        if let Some((u, y, round)) = a.wrap {
            // a whole number of repeats once round, so there is no seam
            let pu = if self.kind == SYMBOL || self.turn != (0., 1.) { self.size } else {
                let want = match self.kind { CHEVRONS => self.size * 2., SCALES => self.size * 1.04, HEXAGONS => self.size, _ => self.size };
                let mut n = (round / want).round().max(1.);
                if matches!(self.kind, WEAVE) { n = ((n / 2.).round() * 2.).max(2.) }
                round / n
            };
            return self.flat(u, y, f, pu);
        }
        let pu = match self.kind { CHEVRONS => self.size * 2., SCALES => self.size * 1.04, _ => self.size };
        let m = a.n.abs();
        let mut w = v(m.0.powi(6), m.1.powi(6), m.2.powi(6));
        w = w * (1. / (w.0 + w.1 + w.2).max(1e-9));
        let p = a.p;
        let (mut c, mut h) = (0., 0.);
        if w.0 > 0.02 { let r = self.flat(p.2 * a.n.0.signum(), p.1, f, pu); c += r.0 * w.0; h += r.1 * w.0 }
        if w.1 > 0.02 { let r = self.flat(p.0, p.2, f, pu); c += r.0 * w.1; h += r.1 * w.1 }
        if w.2 > 0.02 { let r = self.flat(p.0, p.1, f, pu); c += r.0 * w.2; h += r.1 * w.2 }
        (c, h)
    }
}

/// Thin jagged lines where the surface has split: the walls between uneven cells, shown only in places. 0..1.
fn crack(p: V, k: f32, f: f32) -> f32 {
    let where_ = ss(0.62 - 0.30 * k, 0.70 - 0.30 * k, noise(p * 9. + v(2., 9., 4.)));
    if where_ <= 0. { return 0. }
    const C: f32 = 0.038;
    let jag = v(noise(p * 130.), noise(p * 130. + v(5., 1., 3.)), noise(p * 130. + v(1., 7., 2.))) - v(0.5, 0.5, 0.5);
    let q = p * (1. / C) + jag * 0.22;
    // the eight cells round the point hold the two nearest middles nearly always
    let base = v((q.0 - 0.5).floor(), (q.1 - 0.5).floor(), (q.2 - 0.5).floor());
    let (mut a, mut b) = (9f32, 9f32);
    for i in 0..8 {
        let c = base + v((i & 1) as f32, ((i >> 1) & 1) as f32, ((i >> 2) & 1) as f32);
        let h = |n: i32| hash(c.0 as i32, c.1 as i32, c.2 as i32 * 7 + n);
        let d = (c + v(0.15 + 0.7 * h(1), 0.15 + 0.7 * h(2), 0.15 + 0.7 * h(3)) - q).len();
        if d < a { b = a; a = d } else if d < b { b = d }
    }
    let wall = (b - a) * 0.5 * C;
    // wide in the middle of a split, running out to nothing
    band(wall, (0.0002 + 0.0009 * k) * where_, f.max(0.00035)) * sat(where_ * 2.)
}
/// A few fine straight marks in every small square: 0..1.
fn scratches(u: f32, v_: f32, k: f32, f: f32) -> f32 {
    const C: f32 = 0.034;
    let (i, j) = ((u / C).floor() as i32, (v_ / C).floor() as i32);
    let mut out = 0f32;
    for di in -1..=1 { for dj in -1..=1 {
        let (a, b) = (i + di, j + dj);
        let h = |n: i32| hash(a, b, n);
        if h(1) > k * 0.85 { continue }
        let c = ((a as f32 + h(2)) * C, (b as f32 + h(3)) * C);
        // mostly one way, as things get knocked and wiped
        let (s, co) = (-0.6 + 0.9 * h(4) + if h(5) > 0.8 { 1.6 } else { 0. }).sin_cos();
        let half = 0.006 + 0.022 * h(6) * h(6);
        let (x, y) = (u - c.0, v_ - c.1);
        let along = (x * co + y * s).clamp(-half, half);
        let d = ((x - co * along).powi(2) + (y - s * along).powi(2)).sqrt();
        let thin = 0.00025 + 0.0003 * h(7);
        out = out.max(band(d, thin, f.max(0.0003)) * (1. - (along / half).powi(2) * 0.7) * sat(thin * 2.5 / f.max(1e-4)));
    } }
    out
}

impl Extra {
    /// Colour, shine and glow of the surface at `a`. `f`: how much of the surface one dot of the picture covers, metres.
    pub fn paint(&self, r: &mut Mat, a: &At, f: f32) {
        r.env = self.reflect;
        if let Some(q) = &self.pattern {
            let (m, h) = q.on(a, f);
            let c = q.color.unwrap_or(if r.a.dot(v(0.3, 0.6, 0.1)) > 0.12 { r.a * 0.35 } else { r.a * 2.2 + v(0.06, 0.06, 0.06) });
            r.a = mixv(r.a, c, m);
            if q.glow > 0. { r.e += c * (q.glow * m) }
            // shade the low places of raised work a little, so it reads even in flat light
            if matches!(q.kind, SCALES | WEAVE) { r.a = r.a * (0.72 + 0.28 * h) }
        }
        let Some(w) = &self.wear else { return };
        let p = a.p;
        if w.edges > 0. { if let Some(e) = a.edge {
            let rough = noise(p * 190.) - 0.5;
            let m = ss(0.004 + 0.010 * w.edges, 0.001, e + 0.009 * rough + 0.004 * (noise(p * 60.) - 0.5)) * sat(w.edges * 1.6);
            r.a = mixv(r.a, r.a * 1.5 + v(0.22, 0.20, 0.17), m);
            r.ro = mix(r.ro, 0.30, m);
        } }
        if w.scratches > 0. {
            let (u, y) = match a.wrap { Some((u, y, _)) => (u, y), None => { let m = a.n.abs(); if m.0 >= m.1 && m.0 >= m.2 { (p.2, p.1) } else if m.1 >= m.2 { (p.0, p.2) } else { (p.0, p.1) } } };
            let s = scratches(u, y, w.scratches, f);
            r.a = mixv(r.a, r.a * 1.6 + v(0.16, 0.16, 0.16), s * 0.85);
            r.ro = mix(r.ro, 0.5, s);
        }
        if w.dirt > 0. {
            // soft patches broken up by grain, never a hard outline
            let blot = fbm(p * 14., 4) + 0.22 * (noise(p * 70.) - 0.5) + 0.16 * (noise(p * 240.) - 0.5);
            let m = ss(0.58 - 0.26 * w.dirt, 0.88 - 0.18 * w.dirt, blot);
            // and a film of it everywhere, heavier in patches
            let film = w.dirt * (0.12 + 0.34 * fbm(p * 5. + v(7., 3., 1.), 3));
            let k = (m * m * 0.80 + film).min(0.88);
            r.a = mixv(r.a, w.color * (0.75 + 0.5 * noise(p * 140.)), k);
            r.ro = mix(r.ro, 0.92, k);
            r.sp *= 1. - 0.8 * k;
            r.env *= 1. - k;
        }
        if w.cracks > 0. {
            let c = crack(p, w.cracks, f);
            r.a = r.a * (1. - 0.82 * c);
            r.sp *= 1. - c;
            r.env *= 1. - c;
        }
    }
    /// Raise of the surface in metres: pattern work stands out, cracks go in.
    pub fn height(&self, a: &At, f: f32) -> f32 {
        let mut h = 0.;
        // relief too fine to be seen from here is left out (its colour stays), which is most of its cost
        if let Some(q) = &self.pattern { let seen = ss(0.0030, 0.0018, f); if q.raise != 0. && seen > 0. { h += q.raise * seen * q.on(a, f).1 } }
        if let Some(w) = &self.wear { let seen = ss(0.0016, 0.0010, f); if w.cracks > 0. && seen > 0. { h -= 0.0022 * seen * crack(a.p, w.cracks, f) } }
        h
    }
    /// Is anything here that changes the surface's relief?
    pub fn raised(&self) -> bool { self.pattern.as_ref().is_some_and(|p| p.raise != 0.) || self.wear.as_ref().is_some_and(|w| w.cracks > 0.) }
}
