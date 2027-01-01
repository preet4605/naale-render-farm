//! Cinema light and custom effects asked for in film.json. Nothing here runs unless a shot names it.
use crate::json::*;
use crate::person::UP;
use crate::stage::Stage;
use reelcore::{m::*, scene::*};

/// Ready-made film lighting, placed round the first person (or "on") and the camera.
pub const CINE: [&str; 10] = ["moon_shaft", "sun_shaft", "god_rays", "spotlight", "eerie", "golden", "teal_orange", "neon", "showdown", "cozy"];
pub const VFX: [&str; 8] = ["burst", "rise", "swirl", "fall", "ring", "bolt", "halo", "pillar"];

/// A point in the film: fixed, or a person (their head).
#[derive(Clone, Copy)]
pub enum Spot { At(V), Who(usize) }
impl Spot {
    fn find(self, heads: &[(usize, V)]) -> Option<V> { match self { Spot::At(p) => Some(p), Spot::Who(w) => heads.iter().find(|h| h.0 == w).map(|h| h.1) } }
}
#[derive(Clone)]
pub struct Preset { pub what: usize, pub on: Option<usize>, pub k: f32, pub color: Option<V> }
#[derive(Clone)]
pub struct BeamDef { from: Spot, to: Spot, angle: f32, color: V, k: f32, dust: f32, light: bool }
#[derive(Clone)]
pub struct RayDef { at: Spot, color: V, k: f32, size: f32 }
#[derive(Clone)]
pub struct Effect { what: usize, at: Spot, to: Spot, t: f32, dur: f32, color: V, k: f32, count: usize, size: f32, speed: f32, radius: f32, gravity: f32 }
#[derive(Clone, Default)]
pub struct Cinema { pub preset: Option<Preset>, pub beams: Vec<BeamDef>, pub rays: Vec<RayDef>, pub vfx: Vec<Effect>, pub streak: f32 }

fn within(q: &N, k: &str, d: f32, lo: f32, hi: f32) -> f32 {
    let x = q.f(k, d);
    if !(lo..=hi).contains(&x) { q.get(k).bad(&format!("{x} is out of range: keep \"{k}\" between {lo} and {hi}")) }
    x
}
fn tint(q: &N, d: &str) -> V { if q.has("color") { color(&q.get("color")) } else { color_word(d).unwrap() } }

/// Reads "cine", "beams", "godrays", "vfx" and "streak" of a shot. `spot` turns a name or [x, y, z] into a point.
pub fn read(q: &N, who: &dyn Fn(&N) -> usize, spot: &dyn Fn(&N) -> Spot) -> Cinema {
    let mut c = Cinema { streak: within(q, "streak", 0., 0., 2.), ..Default::default() };
    if q.has("cine") {
        let n = q.get("cine");
        c.preset = Some(if n.is_obj() {
            n.only(&["name", "on", "k", "color"]);
            let what = n.get("name").pick(n.s("name", ""), &CINE);
            Preset { what, on: if n.has("on") { Some(who(&n.get("on"))) } else { None }, k: within(&n, "k", 1., 0., 2.), color: if n.has("color") { Some(color(&n.get("color"))) } else { None } }
        } else { Preset { what: n.pick(n.str(), &CINE), on: None, k: 1., color: None } });
    }
    let list = |k: &str, max: usize| { let n = q.get(k); let l = n.items(); if l.len() > max { n.bad(&format!("{max} at most in one shot")) } l };
    for n in list("beams", 4) {
        n.only(&["from", "to", "angle", "color", "k", "dust", "light"]);
        if !n.has("from") || !n.has("to") { n.bad("a beam needs \"from\" and \"to\"") }
        c.beams.push(BeamDef { from: spot(&n.get("from")), to: spot(&n.get("to")), angle: within(&n, "angle", 14., 2., 40.), color: tint(&n, "#ffe2b8"), k: within(&n, "k", 1., 0., 3.), dust: within(&n, "dust", 0.5, 0., 1.), light: n.b("light", true) });
    }
    for n in list("godrays", 2) {
        n.only(&["at", "color", "k", "size"]);
        if !n.has("at") { n.bad("god rays need \"at\": where the bright spot is") }
        c.rays.push(RayDef { at: spot(&n.get("at")), color: tint(&n, "#ffcf8a"), k: within(&n, "k", 1., 0., 3.), size: within(&n, "size", 0.5, 0.05, 3.) });
    }
    let mut total = 0;
    for n in list("vfx", 8) {
        n.only(&["kind", "at", "to", "t", "dur", "color", "k", "count", "size", "speed", "radius", "gravity"]);
        let what = n.get("kind").pick(n.s("kind", ""), &VFX);
        if !n.has("at") { n.bad("needs \"at\": a person or [x, y, z]") }
        if VFX[what] == "bolt" && !n.has("to") { n.bad("a bolt needs \"to\": where it strikes") }
        let (count, size, speed, radius, gravity, dur) = match VFX[what] { "burst" => (140., 0.008, 2.6, 0.1, 2.0, 1.2), "rise" => (60., 0.009, 0.35, 0.8, 0., 60.), "swirl" => (90., 0.008, 1.0, 0.55, 0., 60.), "fall" => (120., 0.010, 0.45, 2.0, 0., 60.), "ring" => (90., 0.010, 2.2, 1.6, 0., 0.7), "halo" => (30., 0.012, 1., 1., 0., 1.1), "pillar" => (130., 0.012, 2.6, 0.55, 0., 60.), _ => (26., 0.008, 1., 0.12, 0., 0.45) };
        let count = within(&n, "count", count, 1., 500.) as usize;
        total += count;
        if total > 1500 { n.bad("too many particles in one shot: 1500 at most, all effects together") }
        c.vfx.push(Effect { what, at: spot(&n.get("at")), to: if n.has("to") { spot(&n.get("to")) } else { Spot::At(v(0., 0., 0.)) }, t: within(&n, "t", 0., 0., 600.), dur: within(&n, "dur", dur, 0.05, 600.), color: tint(&n, "#ffd27a"), k: within(&n, "k", 1., 0., 3.), count, size: within(&n, "size", size, 0.002, 0.05), speed: within(&n, "speed", speed, 0., 8.), radius: within(&n, "radius", radius, 0., 6.), gravity: within(&n, "gravity", gravity, -5., 10.) });
    }
    c
}

/// What the preset needs to know about the shot it is in.
pub struct View<'a> { pub heads: &'a [(usize, V)], pub first: Option<usize>, pub height: f32, pub cam: V, pub tgt: V, pub t: f32, pub dim: f32 }

fn beam(st: &mut Stage, from: V, to: V, angle: f32, c: V, dust: f32) {
    let d = to - from;
    let len = d.len().max(0.1);
    st.f.beams.push(Beam { p: from, d: d * (1. / len), ci: (angle * 0.35).to_radians().cos(), co: angle.to_radians().cos(), len: len * 1.35, c, dust });
}
/// Slow specks that catch the light inside a shaft.
fn motes(st: &mut Stage, from: V, to: V, angle: f32, c: V, n: i32, t: f32) {
    let d = to - from;
    let len = d.len().max(0.1);
    let a = d * (1. / len);
    let r = a.cross(if a.1.abs() > 0.9 { v(1., 0., 0.) } else { UP }).norm();
    let u = a.cross(r);
    let tan = angle.to_radians().tan();
    for i in 0..n {
        let h = |k| hash(i, k, 191);
        let s = (0.25 + 0.95 * h(1) + t * 0.012 * (h(2) - 0.3)).rem_euclid(1.2) * len;
        let (ang, rad) = (h(3) * 6.283 + t * (0.25 * (h(4) - 0.5)), h(5).sqrt() * s * tan * 0.8);
        let p = from + a * s + r * (ang.cos() * rad) + u * (ang.sin() * rad);
        if p.1 > 0.02 { st.f.parts.push(Part { p, r: 0.0012 + 0.0022 * h(6) * h(6), c: c * (0.25 + 0.5 * h(7)) }) }
    }
}
fn grade(l: &mut Look, gain: V, shade: V, sat_: f32, vig: f32, contrast: f32) {
    l.gain = v(l.gain.0 * gain.0, l.gain.1 * gain.1, l.gain.2 * gain.2);
    l.shadow_tint = l.shadow_tint + shade;
    l.sat *= sat_;
    l.vig = l.vig.max(vig);
    l.contrast *= contrast;
}

impl Cinema {
    pub fn is_empty(&self) -> bool { self.preset.is_none() && self.beams.is_empty() && self.rays.is_empty() && self.vfx.is_empty() && self.streak == 0. }

    pub fn apply(&self, st: &mut Stage, w: &View) {
        if let Some(p) = &self.preset { self.preset(p, st, w) }
        for b in &self.beams {
            let (Some(from), Some(to)) = (b.from.find(w.heads), b.to.find(w.heads)) else { continue };
            let c = b.color * (b.k * w.dim);
            beam(st, from, to, b.angle, c * 0.75, b.dust);
            motes(st, from, to, b.angle, c, (70. * b.dust) as i32, w.t);
            if b.light { let d = (to - from).norm(); let far = (to - from).len(); st.f.lights.push(Light { p: from, c: c * (1.1 * far * far), dir: d, ci: (b.angle * 0.6).to_radians().cos(), co: (b.angle * 1.15).to_radians().cos(), soft: 10., ..Light::DEF }) }
        }
        for r in &self.rays {
            let Some(p) = r.at.find(w.heads) else { continue };
            st.f.rays.push(Rays { p, r: r.size, c: r.color * (r.k * w.dim) });
        }
        for (i, e) in self.vfx.iter().enumerate() { effect(st, e, w, i as i32) }
        st.f.streak += self.streak;
    }

    fn preset(&self, p: &Preset, st: &mut Stage, w: &View) {
        let head = p.on.or(w.first).and_then(|i| w.heads.iter().find(|h| h.0 == i)).map(|h| h.1).unwrap_or(w.tgt);
        let b = w.height.clamp(0.4, 2.5);
        let to = { let d = w.cam - head; v(d.0, 0., d.2).norm() };
        let rt = to.cross(UP).norm();
        let at = |x: f32, y: f32, z: f32| head + (rt * x + UP * y + to * z) * b;
        let q = p.k * w.dim;
        let col = |d: V| p.color.unwrap_or(d);
        // a lamp at `s` (in body heights from the head: right, up, toward the camera)
        let lamp = |st: &mut Stage, s: [f32; 3], c: V, soft: f32| st.f.lights.push(Light { p: at(s[0], s[1], s[2]), c: c * (q * b * b), soft, ..Light::DEF });
        // a shaft from `from` onto the person, with the light it throws and the dust in it
        let shaft = |st: &mut Stage, from: V, aim: V, angle: f32, c: V, power: f32| {
            let far = (aim - from).len();
            beam(st, from, aim, angle, c * (0.75 * q), 0.55);
            motes(st, from, aim, angle, c * q, 80, w.t);
            st.f.lights.push(Light { p: from, c: c * (power * far * far * q), dir: (aim - from).norm(), ci: (angle * 0.6).to_radians().cos(), co: (angle * 1.2).to_radians().cos(), soft: 10., ..Light::DEF });
        };
        match CINE[p.what] {
            "moon_shaft" => {
                let c = col(v(0.42, 0.60, 1.0));
                shaft(st, at(1.25, 1.35, -1.1), at(0., -0.45, 0.), 13., c, 0.75);
                lamp(st, [0.5, 0.25, 1.2], v(0.55, 0.68, 1.) * 0.55, 0.);
                lamp(st, [-0.8, 0.45, -0.6], c * 1.2, 0.);
                grade(&mut st.f.look, v(0.95, 1.0, 1.08), v(-0.006, 0.001, 0.014), 0.94, 0.25, 1.03);
            }
            "sun_shaft" => {
                let c = col(v(1.0, 0.74, 0.40));
                shaft(st, at(-1.3, 1.3, -0.9), at(0., -0.45, 0.), 14., c, 0.95);
                lamp(st, [0.8, 0.1, 1.2], v(1., 0.86, 0.72) * 0.45, 0.);
                grade(&mut st.f.look, v(1.07, 1.0, 0.91), v(0.006, 0.002, -0.004), 1.04, 0.15, 1.02);
            }
            "god_rays" => {
                let c = col(v(1.0, 0.70, 0.36));
                st.f.rays.push(Rays { p: at(0.22, 0.20, -1.7), r: 0.60 * b, c: c * (1.15 * q) });
                lamp(st, [-0.75, 0.55, -0.85], c * 2.6, 0.);
                lamp(st, [0.75, 0.45, -0.85], c * 1.5, 0.);
                lamp(st, [-0.4, 0.15, 1.2], v(0.75, 0.82, 1.) * 0.55, 0.);
                grade(&mut st.f.look, v(1.06, 1.0, 0.93), v(0.004, 0.0, 0.004), 1.02, 0.25, 1.04);
            }
            "spotlight" => {
                let c = col(v(1.0, 0.95, 0.86));
                st.f.amb = st.f.amb * 0.3;
                st.f.hemi = (st.f.hemi.0 * 0.3, st.f.hemi.1 * 0.3);
                for l in &mut st.f.lights { l.c = l.c * 0.35 }
                st.lit_sky -= 0.82;
                shaft(st, at(0.15, 1.6, -0.55), at(0., -0.55, 0.05), 15., c, 1.25);
                if let Some(b) = st.f.beams.last_mut() { b.c = b.c * 0.5 }
                lamp(st, [-0.3, 0.9, 0.9], c * 1.3, 8.);
                lamp(st, [0.35, 0.10, 1.4], c * 0.75, 0.);
                grade(&mut st.f.look, v(1., 1., 1.), v(0., 0., 0.), 1.0, 0.45, 1.06);
            }
            "eerie" => {
                let c = col(v(0.30, 1.0, 0.52));
                st.f.hemi = (st.f.hemi.0 * 0.5, st.f.hemi.1 * 0.5);
                st.f.rays.push(Rays { p: at(-0.25, -0.35, -1.6), r: 0.55 * b, c: c * (0.55 * q) });
                lamp(st, [-0.7, 0.35, -0.7], c * 1.9, 0.);
                lamp(st, [0.3, -0.75, 0.55], v(0.80, 0.95, 0.70) * 0.34, 10.);
                lamp(st, [0.9, 0.2, -0.3], v(1.0, 0.12, 0.08) * 0.8, 0.);
                grade(&mut st.f.look, v(0.95, 1.03, 0.96), v(-0.004, 0.010, 0.004), 0.86, 0.38, 1.05);
            }
            "golden" => {
                let c = col(v(1.0, 0.62, 0.26));
                st.f.rays.push(Rays { p: at(0.62, 0.42, -2.4), r: 0.70 * b, c: c * (0.95 * q) });
                lamp(st, [1.2, 0.35, -0.6], c * 3.2, 8.);
                lamp(st, [0.7, 0.2, 1.1], v(1., 0.80, 0.60) * 0.85, 8.);
                lamp(st, [-1.1, 0.3, 0.5], v(0.60, 0.72, 1.) * 0.30, 0.);
                grade(&mut st.f.look, v(1.10, 1.0, 0.86), v(0.008, 0.002, -0.006), 1.08, 0.18, 1.02);
            }
            "teal_orange" => {
                lamp(st, [0.9, 0.45, 0.8], col(v(1.0, 0.70, 0.44)) * 1.9, 12.);
                lamp(st, [-1.0, 0.25, -0.35], v(0.20, 0.80, 0.92) * 2.1, 0.);
                lamp(st, [-0.8, 0.0, 0.9], v(0.35, 0.75, 0.90) * 0.35, 0.);
                grade(&mut st.f.look, v(1.05, 1.0, 0.96), v(-0.010, 0.006, 0.012), 1.08, 0.2, 1.06);
            }
            "neon" => {
                lamp(st, [-1.0, 0.2, 0.25], col(v(1.0, 0.14, 0.55)) * 1.6, 0.);
                lamp(st, [1.0, 0.3, -0.35], v(0.10, 0.85, 1.0) * 2.6, 0.);
                lamp(st, [0.2, 0.3, 1.2], v(0.95, 0.85, 0.85) * 0.6, 0.);
                st.f.streak += 0.7;
                st.f.look.bloom = st.f.look.bloom.max(1.6);
                grade(&mut st.f.look, v(1., 1., 1.04), v(0.006, -0.002, 0.016), 1.15, 0.25, 1.05);
            }
            "cozy" => {
                // soft picture-book light: a big warm key, a cool fill and a warm edge from behind
                let c = col(v(1.0, 0.80, 0.56));
                lamp(st, [0.9, 0.75, 1.0], c * 1.9, 6.);
                lamp(st, [-1.1, 0.15, 0.9], v(0.55, 0.68, 0.95) * 0.55, 0.);
                lamp(st, [-0.8, 0.65, -0.75], c * 2.3, 0.);
                lamp(st, [0.9, 0.35, -0.65], v(0.75, 0.85, 1.0) * 1.1, 0.);
                grade(&mut st.f.look, v(1.04, 1.0, 0.94), v(-0.002, 0.003, 0.008), 1.06, 0.30, 1.05);
            }
            _ => {
                // hard light from both sides and a low dusty shaft
                let c = col(v(1.0, 0.46, 0.14));
                lamp(st, [1.1, 0.25, -0.55], c * 3.4, 8.);
                lamp(st, [-1.1, 0.30, -0.55], v(0.30, 0.55, 1.0) * 3.0, 0.);
                lamp(st, [0.35, 0.45, 1.0], v(1., 0.85, 0.72) * 0.9, 10.);
                beam(st, at(1.8, 0.9, -1.8), at(-0.3, -0.9, -0.5), 12., c * (0.55 * q), 0.8);
                grade(&mut st.f.look, v(1.05, 0.99, 0.94), v(-0.006, 0.0, 0.008), 1.04, 0.3, 1.12);
            }
        }
    }
}

fn effect(st: &mut Stage, e: &Effect, w: &View, seed: i32) {
    let age = w.t - e.t;
    if age < 0. || age > e.dur + 1.0 { return }
    let Some(p) = e.at.find(w.heads) else { return };
    // fades in quickly, out over the last fifth
    let life = sat(age / 0.15) * ss(e.dur, e.dur * 0.8, age);
    let c = e.color * (e.k * w.dim * 2.2);
    let h = |i: i32, k: i32| hash(i, k, 211 + seed * 17);
    let glow = |st: &mut Stage, at: V, power: f32| if power > 0. { st.f.lights.push(Light { p: at, c: e.color * (power * w.dim), soft: 0., ..Light::DEF }) };
    let n = e.count as i32;
    match VFX[e.what] {
        "burst" => {
            if age > e.dur { return }
            for i in 0..n {
                let d = v(h(i, 1) - 0.5, h(i, 2) - 0.45, h(i, 3) - 0.5).norm();
                let sp = e.speed * (0.35 + 0.65 * h(i, 4));
                // slows down as it flies
                let pos = |a: f32| p + d * (sp * (1. - (-2.6 * a).exp()) / 2.6 + e.radius * h(i, 6)) - UP * (e.gravity * 0.5 * a * a);
                let b = sat(1. - age / (e.dur * (0.5 + 0.5 * h(i, 5))));
                let q = pos(age);
                if b > 0. && q.1 > 0. { st.f.sprites.push(Sprite { p: q, to: pos((age - 0.035).max(0.)), r: e.size * (0.4 + 0.6 * b), c: c * b, cover: 0. }) }
            }
            glow(st, p, 3.5 * e.k * (1. - sat(age / 0.25)));
        }
        "rise" | "fall" => {
            if age > e.dur { return }
            let up = if VFX[e.what] == "rise" { 1. } else { -1. };
            let tall = 2.2;
            for i in 0..n {
                let s = (h(i, 1) * tall + age * e.speed * (0.6 + 0.8 * h(i, 2))).rem_euclid(tall);
                let y = if up > 0. { s } else { tall - s };
                let a = h(i, 3) * 6.283;
                let r = e.radius * h(i, 4).sqrt();
                let sway = v((age * 1.3 + h(i, 5) * 9.).sin(), 0., (age * 1.1 + h(i, 6) * 9.).cos()) * 0.06;
                let q = v(p.0 + a.cos() * r, y, p.2 + a.sin() * r) + sway;
                let b = life * ss(0., 0.2, s) * ss(tall, tall - 0.5, s);
                if b > 0. { st.f.parts.push(Part { p: q, r: e.size * (0.4 + 0.9 * h(i, 7)), c: c * (b * (0.3 + 0.7 * h(i, 8))) }) }
            }
            if up > 0. { glow(st, p - UP * 0.5, 0.5 * e.k * life) }
        }
        "swirl" => {
            if age > e.dur { return }
            for i in 0..n {
                let s = (h(i, 1) + age * 0.18 * e.speed).fract();
                let pos = |a: f32| { let an = h(i, 2) * 6.283 + a * e.speed * 2.6; let r = e.radius * (0.75 + 0.35 * h(i, 3)); v(p.0 + an.cos() * r, p.1 - 1.25 + s * 1.6, p.2 + an.sin() * r) };
                let b = life * ss(0., 0.15, s) * ss(1., 0.75, s);
                let q = pos(age);
                if b > 0. && q.1 > 0. { st.f.sprites.push(Sprite { p: q, to: pos(age - 0.022), r: e.size * (0.35 + 0.65 * h(i, 4)), c: c * b, cover: 0. }) }
            }
            glow(st, p - UP * 0.4, 0.4 * e.k * life);
        }
        "ring" => {
            if age > e.dur { return }
            let u = sat(age / e.dur);
            let r = e.radius * (1. - (1. - u) * (1. - u));
            // lies flat when it starts near the floor, else faces the camera
            let (a, b) = if p.1 < 0.35 { (v(1., 0., 0.), v(0., 0., 1.)) } else { let f = (w.cam - p).norm(); let x = UP.cross(f).norm(); (x, f.cross(x)) };
            let fade = (1. - u) * (1. - u * 0.5);
            for i in 0..n {
                let pt = |k: i32, rr: f32| { let an = (k as f32 + 0.4 * h(k, 1)) / n as f32 * 6.283; p + a * (an.cos() * rr) + b * (an.sin() * rr) };
                st.f.sprites.push(Sprite { p: pt(i, r), to: pt(i + 1, r), r: e.size * (1.2 - 0.6 * u), c: c * (fade * 0.8), cover: 0. });
                if i % 2 == 0 { st.f.sprites.push(Sprite { p: pt(i, r * 0.86), to: pt(i, r * 0.97), r: e.size * 0.5, c: c * (fade * 0.5), cover: 0. }) }
            }
            glow(st, p + UP * 0.2, 2.5 * e.k * (1. - u));
        }
        "halo" => {
            // a ring of little stars round a whole person, for a change that happens in a blink
            if age > e.dur { return }
            let u = sat(age / e.dur);
            let f = (w.cam - p).norm();
            let x = UP.cross(f).norm();
            let mid = p - UP * (0.36 * e.radius) + f * 0.22;
            let grow = 1. - (1. - sat(age / 0.25)).powi(3);
            let fade = ss(1., 0.65, u) * sat(age / 0.05);
            for i in 0..n {
                let an = i as f32 / n as f32 * 6.283 + age * 2.2 * e.speed;
                let q = mid + x * (an.cos() * 0.42 * e.radius * grow) + UP * (an.sin() * 0.58 * e.radius * grow);
                let tw = 0.45 + 0.55 * (age * 11. + 7. * h(i, 1)).sin().abs();
                let s = e.size * (0.55 + 0.95 * h(i, 2)) * tw;
                for (dx, dy) in [(1f32, 0f32), (0., 1.)] { let o = (x * dx + UP * dy) * (s * 2.4); st.f.sprites.push(Sprite { p: q - o, to: q + o, r: s * 0.22, c: c * (fade * 1.3), cover: 0. }) }
                st.f.parts.push(Part { p: q, r: s * 0.55, c: c * (fade * 1.2) });
                let q2 = mid + x * ((an + 0.1).cos() * 0.42 * e.radius * grow) + UP * ((an + 0.1).sin() * 0.58 * e.radius * grow);
                st.f.sprites.push(Sprite { p: q, to: q2, r: e.size * 0.45, c: c * (fade * 0.30), cover: 0. });
            }
            glow(st, mid + f * 0.35, 1.6 * e.k * (1. - u));
        }
        "pillar" => {
            // a column of light bursting out of the ground, with sparks flying up round it
            if age > e.dur { return }
            let foot = v(p.0, 0., p.2);
            let on = sat(age / 0.35);
            st.f.beams.push(Beam { p: foot + UP * 9., d: -UP, ci: (e.radius / 9. * 0.35).atan().cos(), co: (e.radius / 9. * 1.2).atan().cos(), len: 9.4, c: e.color * (1.5 * e.k * on * w.dim), dust: 0.8 });
            // the bright core
            let top = foot + UP * 8.;
            for (r, k) in [(0.10f32, 1.4f32), (0.24, 0.35), (0.50, 0.10)] { st.f.sprites.push(Sprite { p: foot, to: top, r: r * e.radius * (0.92 + 0.08 * (w.t * 23.).sin()) * on, c: c * (k * 0.55), cover: 0. }) }
            for i in 0..n {
                let tall = 4.5;
                let s = (h(i, 1) * tall + age * e.speed * (0.5 + h(i, 2))).rem_euclid(tall);
                let an = h(i, 3) * 6.283;
                let r = e.radius * (0.6 + 2.4 * h(i, 4) * h(i, 4));
                let q = foot + v(an.cos() * r, s, an.sin() * r);
                if (q - w.cam).len() < 0.7 { continue }
                let b = on * ss(0., 0.3, s) * ss(tall, tall - 1.2, s);
                st.f.sprites.push(Sprite { p: q, to: q - UP * (0.05 + 0.22 * h(i, 5)), r: e.size * (0.25 + 0.4 * h(i, 6)), c: c * (b * 0.9), cover: 0. });
            }
            glow(st, foot + UP * 0.25, 4.5 * e.k * on);
            glow(st, foot + UP * 2.2, 2.5 * e.k * on);
        }
        _ => {
            if age > e.dur { return }
            let Some(q) = e.to.find(w.heads) else { return };
            // redrawn 18 times a second
            let step = (w.t * 18.) as i32;
            let d = q - p;
            let side = d.norm().cross((w.cam - p).norm()).norm();
            let segs = n.clamp(6, 60);
            let jag = |i: i32| { let u = i as f32 / segs as f32; p + d * u + side * ((h(i, step) - 0.5) * 2. * e.radius * (u * (1. - u) * 4.).sqrt()) + UP * ((h(i, step + 99) - 0.5) * e.radius * u * (1. - u) * 3.) };
            let flick = 0.6 + 0.4 * h(step, 5);
            for i in 0..segs {
                st.f.sprites.push(Sprite { p: jag(i), to: jag(i + 1), r: e.size, c: c * (1.6 * flick * life), cover: 0. });
                st.f.sprites.push(Sprite { p: jag(i), to: jag(i + 1), r: e.size * 3.2, c: c * (0.22 * flick * life), cover: 0. });
                if h(i, step + 7) > 0.86 { let tip = jag(i) + side * ((h(i, 8) - 0.5) * 0.7) - UP * (0.25 * h(i, 9)); st.f.sprites.push(Sprite { p: jag(i), to: tip, r: e.size * 0.55, c: c * (0.8 * flick * life), cover: 0. }) }
            }
            glow(st, q, 4. * e.k * flick * life);
            glow(st, p + d * 0.5, 2. * e.k * flick * life);
        }
    }
}
