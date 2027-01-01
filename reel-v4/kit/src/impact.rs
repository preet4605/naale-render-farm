//! Impact frames: one key on a shot makes a whole hit.
//! `"impact": [{"t": 0.95, "from": "a", "to": "b", "part": "chest", "style": "ink", "power": 0.8}]`
//! Timing, the striking limb, the hit body, the camera and the light are worked out here. The drawing is in `draw.rs`.
use super::*;
use crate::draw::{Paint, Surface};
use crate::face::Head;

pub const PARTS: [&str; 13] = ["head", "face", "chest", "belly", "hips", "shoulder", "upper_arm", "forearm", "hand", "thigh", "shin", "foot", "ground"];
pub const STYLES: [&str; 6] = ["ink", "invert", "colour", "silhouette", "crack", "real"];
pub const STRIKES: [&str; 5] = ["punch", "kick", "flying_kick", "slam", "none"];
pub const KEYS: [&str; 26] = ["t", "from", "to", "part", "at", "dir", "power", "style", "move", "limb", "colours", "frames", "hold", "smear", "dark", "core", "lines", "ring", "debris", "light", "bend", "shake", "kick", "zoom", "roll", "split"];
const PUNCH: usize = 0;
const KICK: usize = 1;
const FLY: usize = 2;
const SLAM: usize = 3;
const NONE: usize = 4;

/// One hit, as written in the film.
#[derive(Clone)]
pub struct Impact {
    pub t: f32, pub from: Option<usize>, pub to: Option<usize>, pub at: Option<V>, pub part: usize, dir: Option<V>, pub power: f32,
    pub styles: Vec<usize>, pub mv: usize, limb: usize, colours: [V; 3],
    /// Frames of: wind before contact, drawn pictures, hit-stop, release, settle.
    pub before: i32, pub drawn: i32, pub hold: i32, pub release: i32, pub settle: i32,
    pub smear: f32, pub dark: f32, pub core: f32, pub lines: f32, pub ring: f32, pub debris: f32, pub light: f32, pub bend: f32, pub shake: f32, pub kick: f32, pub zoom: f32, pub roll: f32, pub split: f32,
    /// Contact picture, counted from the start of the shot.
    pub c: i32,
    /// Where it lands, worked out once: hits made by moves carry it.
    pub(super) solved: Option<Box<Hit>>,
}

/// An on/off or strength key: missing = the default, `false` = off, a number = that strength.
fn part_of(q: &N, k: &str, d: f32) -> f32 { let n = q.get(k); match n.j { J::Null => d, J::Bool(b) => if *b { d.max(1.) } else { 0. }, _ => { let x = n.num(); if !(0. ..=3.).contains(&x) { n.bad("a strength from 0 (off) to 3, 1 = normal") } x * if d > 0. { d } else { 1. } } } }

pub(super) fn read(q: &N, cast: &[Cast], here: &[usize], fps: f32) -> Impact {
    q.only(&KEYS);
    let who = |k: &str| if q.has(k) { let n = q.get(k); let all: Vec<&str> = cast.iter().map(|c| c.name.as_str()).collect(); let w = n.pick(n.str(), &all); if !here.contains(&w) { n.bad("this one is not in the shot") } if !matches!(cast[w].kind, Kind::Person(_)) { n.bad("only people can hit and be hit") } Some(w) } else { None };
    if !q.has("t") { q.bad("needs \"t\": the second the hit lands") }
    let (from, to) = (who("from"), who("to"));
    if from.is_some() && from == to { q.bad("\"from\" and \"to\" must be two different people") }
    let at = if q.has("at") { Some(q.get("at").v3()) } else { None };
    if at.is_none() && to.is_none() { q.bad("say what is hit: \"to\": a name (with \"part\"), or \"at\": [x, y, z]") }
    let part = q.s("part", if at.is_some() && to.is_none() { "ground" } else { "chest" });
    let part = q.get("part").pick(part, &PARTS);
    let t = q.f("t", 1.);
    let power = q.f("power", 0.8);
    if !(0. ..=1.).contains(&power) { q.get("power").bad("0 to 1") }
    let word = |n: &N| n.pick(if n.str() == "color" { "colour" } else { n.str() }, &STYLES);
    let st = q.get("style");
    let styles = match st.j { J::Null => vec![5], J::Arr(_) => st.items().iter().map(|x| word(x)).collect(), _ => vec![word(&st)] };
    if styles.is_empty() || styles.len() > 3 { st.bad("one style, or up to three in order") }
    let plain = styles.iter().all(|&x| x == 5);
    let mv = { let d = if from.is_none() { "none" } else if part == 12 && at.map_or(true, |a: V| a.1 < 0.3) { "slam" } else { "punch" }; let w = q.s("move", d); q.get("move").pick(w, &STRIKES) };
    if mv != NONE && from.is_none() { q.bad("a move needs \"from\": who does it") }
    let limb = { let w = q.s("limb", "auto"); q.get("limb").pick(w, &["auto", "right", "left"]) };
    let mut colours = [hex("#0d0b14").unwrap(), hex("#c4571c").unwrap(), hex("#f4e3b8").unwrap()];
    let cl = q.get("colours");
    if !cl.none() { let a = cl.items(); if !(2..=3).contains(&a.len()) { cl.bad("two or three colours: background, shadow side, lit side") } let c: Vec<V> = a.iter().map(|x| color(x)).collect(); colours = if c.len() == 3 { [c[0], c[1], c[2]] } else { [c[0], c[0], c[1]] } }
    let big = power >= 0.75;
    let light = power < 0.45;
    let drawn = if light { 0 } else if styles.len() > 1 { styles.len() as i32 } else if big { 3 } else { 2 };
    let n = |k: &str, d: i32, lo: f32, hi: f32| if q.has(k) { let x = q.f(k, 0.); if !(lo..=hi).contains(&x) { q.get(k).bad(&format!("{lo} to {hi} pictures")) } x as i32 } else { d };
    let drawn = n("frames", drawn, 0., 3.);
    let hold = n("hold", if light { 2 } else { 2 + (2. * power).round() as i32 }, 0., 8.);
    Impact {
        t, from, to, at, part, dir: if q.has("dir") { let d = q.get("dir").v3(); if d.len() < 0.01 { q.get("dir").bad("a direction, not zero") } Some(d.norm()) } else { None }, power, styles, mv, limb, colours,
        before: if light { 2 } else { 3 }, drawn, hold, release: if light { 3 } else { 3 + (2. * power).round() as i32 }, settle: 6 + (4. * power).round() as i32,
        smear: part_of(q, "smear", 1.), dark: part_of(q, "dark", 1.), core: part_of(q, "core", 1.), lines: part_of(q, "lines", if plain { 0. } else if light { 0.6 } else { 1. }), ring: part_of(q, "ring", if light { 0. } else { 1. }), debris: part_of(q, "debris", 1.), light: part_of(q, "light", 1.), bend: part_of(q, "bend", 1.), shake: part_of(q, "shake", 1.), kick: part_of(q, "kick", 1.), zoom: part_of(q, "zoom", if light { 0. } else { 1. }), roll: part_of(q, "roll", if big { 1. } else { 0. }), split: part_of(q, "split", if big { 1. } else { 0. }),
        c: (t * fps).round() as i32, solved: None,
    }
}
impl Impact {
    /// A hit that a move brings with it: the move poses the bodies, this adds the light, the camera and the debris.
    pub(super) fn made(t: f32, fps: f32, from: Option<usize>, to: Option<usize>, at: Option<V>, part: usize, power: f32) -> Impact {
        let (big, light) = (power >= 0.75, power < 0.45);
        let on = |x: bool| if x { 1. } else { 0. };
        Impact { t, from, to, at, part, dir: None, power, styles: vec![5], mv: NONE, limb: 0, colours: [hex("#0d0b14").unwrap(), hex("#c4571c").unwrap(), hex("#f4e3b8").unwrap()],
            before: if light { 2 } else { 3 }, drawn: 0, hold: if light { 1 } else { 1 + (2. * power).round() as i32 }, release: if light { 3 } else { 3 + (2. * power).round() as i32 }, settle: 6 + (4. * power).round() as i32,
            smear: 1., dark: 0.6, core: 1., lines: 0., ring: on(!light), debris: 1., light: 1., bend: 1., shake: 0.7, kick: 0.7, zoom: on(!light) * 0.6, roll: on(big) * 0.6, split: on(big) * 0.5,
            c: (t * fps).round() as i32, solved: None }
    }
    pub(super) fn set_dir(&mut self, d: V) { self.dir = Some(d) }
    /// The floor-breaking blow of a power move; `posed` = a person does it with their own body.
    pub(super) fn slam(t: f32, fps: f32, from: Option<usize>, posed: bool, at: V, power: f32, col: V) -> Impact {
        let mut h = Impact::made(t, fps, if posed { from } else { None }, None, Some(at), 12, power);
        h.mv = if posed && from.is_some() { SLAM } else { NONE };
        h.colours = [col * 0.12, col * 0.6, col];
        h.split = 0.; h.zoom *= 0.6;
        h
    }
    pub(super) fn debris_only(&mut self) { self.bend = 0.; self.core = 0.5; self.dark = 0.; self.zoom = 0.; self.roll = 0. }
    /// Keep where it landed, and say whether the usual bend of the body goes with it.
    pub(super) fn finish(&mut self, hit: Hit, bend: bool, style: Option<usize>) {
        // a body a move throws is not also bent here, but its guard still gives way
        if !bend { self.bend = 0.001 }
        if let Some(s) = style { self.styles = vec![s]; if s != 5 { self.drawn = if self.power >= 0.75 { 3 } else { 2 }; self.lines = 1. } }
        self.solved = Some(Box::new(hit));
    }
    /// Only the dust and a small jolt: something heavy comes down.
    pub(super) fn dust_only(&mut self, hit: Hit) { self.bend = 0.; self.debris = 0.5; self.core = 0.; self.light = 0.; self.dark = 0.; self.ring = 0.; self.split = 0.; self.zoom = 0.; self.roll = 0.; self.kick = 0.; self.hold = 0; self.release = 1; self.solved = Some(Box::new(hit)) }
}

impl Impact {
    /// Last picture of the hit-stop, counted from contact.
    pub fn stop(&self) -> i32 { self.drawn + self.hold }
    fn end(&self) -> i32 { self.stop() + self.release + self.settle }
    fn active(&self, n: f32) -> bool { n >= -15. }
}

/// Where the clock of the bodies stands at picture `fr` of the shot: held still through the hit, then catching up fast.
pub(super) fn warp(hits: &[Impact], fr: i32, fps: f32) -> f32 {
    let mut raw = fr as f32 / fps;
    for h in hits {
        let n = fr - h.c;
        if n <= 0 { continue }
        let tc = h.c as f32 / fps;
        if n <= h.stop() { raw = tc } else if n < h.stop() + h.release {
            let u = (n - h.stop()) as f32 / h.release as f32;
            raw = tc + (raw - tc) * (1. - (1. - u) * (1. - u));
        }
    }
    raw
}

/// What is known about the moment of contact.
#[derive(Clone)]
pub(super) struct Hit {
    pub point: V, pub dir: V, pub normal: V, pub surface: Surface, pub albedo: V,
    /// How far the hitter's fist or foot ends up from the surface it meant to meet (negative = inside).
    pub limb: usize, pub met: bool }

/// A frozen body, to find its surface with.
struct Body1 { f: Frame, groups: Vec<Group>, heads: Vec<Head> }
impl World for Body1 {
    fn fr(&self) -> &Frame { &self.f }
    fn groups(&self) -> &[Group] { &self.groups }
    fn is_shell(&self, g: &Group) -> bool { person::is_shell(g) }
    fn shell(&self, g: &Group, p: V, d0: f32) -> (f32, u8) { person::shell(g, p, d0) }
    fn finish(&self, g: &Group, d: f32, p: V) -> f32 { person::finish(g, d, p) }
    fn heads(&self) -> usize { self.heads.len() }
    fn head_ball(&self, i: usize) -> (V, f32) { let h = &self.heads[i]; (h.pos, face::ball(h)) }
    fn head(&self, i: usize, p: V) -> (f32, u8) { face::head(&self.heads[i], p) }
    fn material(&self, _p: V, _n: V, _m: u8, _g: i16) -> Mat { Mat::plain(v(0.5, 0.5, 0.5), 0.8, 0.02) }
}

fn flat(a: V) -> V { v(a.0, 0., a.2).norm() }
/// Nearness to the end of a move: slow start, fast arrival.
fn go(n: f32, len: f32) -> f32 { let u = sat((n + len) / len); u * u * (2. - u) }

/// What a hit asks of one body at one picture.
pub(super) struct Ask { pub root: V, pub arm: [Option<(Hand, f32)>; 2], pub blow: V, pub vel: V,
    /// The feet leave the ground.
    pub free: bool }

impl Film {
    fn hit_time(&self, s: &Shot, h: &Impact) -> f32 { (h.c as f32 / self.fps) * s.slow }
    /// The one who is hit, as their body stands at time `t`: size, pose, place.
    fn stance<'a>(&'a self, s: &Shot, who: usize, t: f32, at_who: Option<V>) -> Option<(&'a Person, Actor1)> {
        let a = s.actors.iter().find(|a| a.who == who)?;
        let t = a.clock(t);
        let Kind::Person(q) = self.shown(a, t) else { return None };
        let q: &Person = q;
        let look = at_who.map(|p| (p, 1.));
        let b = self.body(s, a, q, t, look, 0.);
        let mut ov = b.ov;
        ov.look = look.map(|(p, w)| (p, w * (1. - b.free)));
        ov.breath = (t * 1.9 + a.seed as f32).sin();
        Some((q, Actor1 { z: b.z, p: b.p, o: b.o, f: b.f, ov }))
    }
    /// The contact point, its direction and what it is made of.
    pub(super) fn contact(&self, s: &Shot, h: &Impact) -> Hit {
        if let Some(x) = &h.solved { return (**x).clone() }
        let tc = self.hit_time(s, h);
        let mut moved: Vec<(usize, V)> = vec![];
        for e in s.hits.iter().filter(|e| e.c < h.c && e.bend > 0. && e.mv != SLAM && e.solved.is_none()) {
            if let Some(w) = e.to { if Some(w) == h.to || Some(w) == h.from { let pw = e.power * e.bend; let d = flat(self.contact(s, e).dir); moved.push((w, d * if e.power >= 0.75 { 0.60 * pw * pw } else { 0.16 * pw })) } }
        }
        let by = |w: usize| moved.iter().filter(|m| m.0 == w).fold(v(0., 0., 0.), |a, m| a + m.1);
        let chest = |who: Option<usize>| who.and_then(|w| self.stance(s, w, tc, None).map(|(q, b)| figure(q, &b.z, &b.p, b.o, b.f, &b.ov).chest + by(w)));
        let (cf, ct) = (chest(h.from), chest(h.to));
        let mut dir = h.dir.unwrap_or_else(|| match (cf, ct.or(h.at)) { (Some(a), Some(b)) => flat(b - a), _ => v(1., 0., 0.) });
        if h.mv == SLAM && h.dir.is_none() { dir = (dir * 0.35 - UP).norm() }
        let mut point = h.at.unwrap_or(v(0., 0., 0.));
        let mut met = h.at.is_some() || h.to.is_none();
        let mut normal = -dir;
        let mut surface = if point.1 < 0.12 { Surface::Ground } else { Surface::Air };
        let mut albedo = v(0.35, 0.30, 0.25);
        // the hand or foot on the side nearer to what is hit, unless the film says which
        let mut limb = if h.limb == 2 { 1 } else { 0 };
        if h.limb == 0 { if let (Some(w), Some(mark)) = (h.from, ct.or(h.at)) { if let Some((q, b)) = self.stance(s, w, tc, None) { let g = figure(q, &b.z, &b.p, b.o, b.f, &b.ov); limb = if (g.sho[0] - mark).len() <= (g.sho[1] - mark).len() + 0.02 { 0 } else { 1 } } } }
        if let (Some(w), None) = (h.to, h.at) {
            if let Some((q, mut b)) = self.stance(s, w, tc, cf.map(|c| c + UP * 0.2)) {
                // the little give there already is at the moment of contact
                let so_far = Hit { point, dir, normal, surface, albedo, limb, met };
                let mut ask = Ask { root: v(0., 0., 0.), arm: [None, None], blow: v(0., 0., 0.), vel: v(0., 0., 0.), free: false };
                self.victim(h, &so_far, 0., 0., &b.z, &mut b.p, b.f, &mut ask);
                if ask.free { b.ov.feet = None; b.ov.toes = None }
                b.o += by(w);
                let g = figure(q, &b.z, &b.p, b.o, b.f, &b.ov);
                // the side nearer to the one who hits
                let near = |a: [V; 2]| { let from = cf.unwrap_or(g.chest - dir); if (a[0] - from).len() <= (a[1] - from).len() { 0 } else { 1 } };
                let mid = |a: V, b: V| mixv(a, b, 0.5);
                let c = match PARTS[h.part] {
                    "head" => g.head, "face" => g.head + g.hf * (0.05 * b.z.hs) - g.hu * (0.01 * b.z.hs),
                    "belly" => mixv(g.pelvis, g.chest, 0.55), "hips" => g.pelvis,
                    "shoulder" => g.sho[near(g.sho)],
                    "upper_arm" => { let i = near(g.sho); mid(g.sho[i], g.el[i]) }
                    "forearm" => { let i = near(g.el); mid(g.el[i], g.hands[i].pos) }
                    "hand" => g.hands[near([g.hands[0].pos, g.hands[1].pos])].pos,
                    "thigh" => { let i = near(g.hip); mid(g.hip[i], g.knee[i]) }
                    "shin" => { let i = near(g.knee); mid(g.knee[i], g.feet[i]) }
                    "foot" => g.feet[near(g.feet)],
                    _ => g.chest + g.up * (0.02 * b.z.k),
                };
                let mut out = person::Out::default();
                person::dress(&mut out, q, &b.z, &g, &person::feel("shock"), tc, v(0., 0., 0.), v(0., 0., 0.));
                let body = Body1 { f: Frame::default(), groups: out.groups, heads: out.heads };
                // walk in from outside along the way the blow comes until the surface is met
                let (from, mut t) = (c - dir * 1.0, 0f32);
                point = c - dir * (0.09 * b.z.k);
                for _ in 0..200 {
                    let p = from + dir * t;
                    let d = map(&body, p);
                    if d.0 < 0.0015 { met = true; point = p; let e = 0.004; let g = |q: V| map(&body, q).0; normal = v(g(p + v(e, 0., 0.)) - g(p - v(e, 0., 0.)), g(p + v(0., e, 0.)) - g(p - v(0., e, 0.)), g(p + v(0., 0., e)) - g(p - v(0., 0., e))).norm(); surface = if d.2 >= 1000 { Surface::Skin } else if self.mats.d.get(d.1 as usize).is_some_and(|m| m.kind == crate::mats::k::METAL || m.kind == crate::mats::k::RUSTY) { Surface::Metal } else { Surface::Cloth }; albedo = self.mats.d.get(d.1 as usize).map(|m| m.a).unwrap_or(albedo); break }
                    t += (d.0 * 0.8).clamp(0.003, 0.08);
                    if t > 1.6 { break }
                }
            }
        }
        if h.to.is_none() || h.at.is_some() {
            let pl = &self.places[s.place];
            if surface == Surface::Ground { if let Some(g) = pl.still.solids.iter().find(|x| matches!(x.add[0].s, S::Ground(..))) { albedo = self.mats.d.get(g.mat as usize).map(|m| m.a).unwrap_or(albedo) } normal = UP }
        }
        Hit { point, dir, normal, surface, albedo, limb, met }
    }

    /// Bends the pose of whoever takes part in a hit at picture `n` (from contact), and says where their hands and body go.
    pub(super) fn strike(&self, h: &Impact, hit: &Hit, who: usize, n: f32, q: &Person, z: &Size, p: &mut P, o: V, f: V, ov: &mut Over) -> Ask {
        let mut ask = Ask { root: v(0., 0., 0.), arm: [None, None], blow: v(0., 0., 0.), vel: v(0., 0., 0.), free: false };
        if !h.active(n) { return ask }
        let stop = h.stop() as f32;
        let back = ss(stop + h.release as f32, h.end() as f32, n);
        if h.from == Some(who) && h.mv != NONE { self.hitter(h, hit, n, back, q, z, p, o, f, ov, &mut ask) }
        if h.to == Some(who) { self.victim(h, hit, n, back, z, p, f, &mut ask) }
        ask
    }
    #[allow(clippy::too_many_arguments)]
    fn hitter(&self, h: &Impact, hit: &Hit, n: f32, back: f32, q: &Person, z: &Size, p: &mut P, o: V, f: V, ov: &mut Over, ask: &mut Ask) {
        let k = z.k;
        let i = hit.limb;
        let sg = if i == 0 { 1. } else { -1. };
        let stop = h.stop() as f32;
        let dh = flat(hit.dir);
        // carries on a little past the point while the other body gives way
        let through = dh * (0.10 * h.power * k * ss(stop, stop + 3., n));
        let wind = ss(-10., -5., n) * (1. - back);
        let strike = go(n, 3.) * (1. - back);
        let w = wind.max(strike);
        match h.mv {
            PUNCH => {
                let pose_at = |p: &mut P, wind: f32, strike: f32| {
                    p.twist += sg * (-0.40 * wind * (1. - strike) + 0.42 * strike);
                    p.lean += 0.06 * wind * (1. - strike) + 0.18 * strike;
                    p.pelvis[1] -= 0.05 * wind + 0.02 * strike;
                    p.head[0] += 0.10 * strike; p.head[1] -= sg * 0.30 * strike;
                };
                // the step in that the reach asks for is measured at the pose of contact
                let mut at = *p;
                pose_at(&mut at, 0., 1.);
                let g = figure(q, z, &at, o, f, ov);
                let wrist = hit.point - hit.dir * (0.085 * z.hand);
                let arm = z.ua + z.fa;
                let d = wrist - g.sho[i];
                let flat_d = v(d.0, 0., d.2);
                let want = ((0.93 * arm) * (0.93 * arm) - d.1 * d.1).max(0.02 * arm * arm).sqrt();
                let step = if flat_d.len() > want { flat_d * (1. - want / flat_d.len()) } else if flat_d.len() < 0.62 * want { flat_d * (1. - 0.62 * want / flat_d.len().max(0.01)) } else { v(0., 0., 0.) };
                ask.root = step * (ss(-9., -2., n) * (1. - back));
                pose_at(p, wind, strike);
                let now_ = figure(q, z, p, o + ask.root, f, ov);
                let start = now_.sho[i] - now_.fwd * (0.02 * k) + now_.side * (sg * 0.09 * k) - UP * (0.06 * k);
                let pos = mixv(start, wrist, go(n, 3.)) + now_.side * (sg * 0.05 * k * (go(n, 3.) * std::f32::consts::PI).sin()) + through * (1. - back);
                let dir = mixv(now_.fwd, hit.dir, go(n, 3.)).norm();
                let down = (-UP + dir * dir.1).norm();
                if w > 0.001 { ask.arm[i] = Some((Hand { pos, f: dir, n: down, curl: person::grip(1.25), spread: 0., thumb: -2. }, w)) }
                // the other hand guards
                let j = 1 - i;
                let gd = now_.chest + now_.fwd * (0.22 * k) - now_.side * (sg * 0.08 * k) + UP * (0.06 * k);
                if w > 0.001 { ask.arm[j] = Some((Hand { pos: gd, f: (UP + now_.fwd * 0.3).norm(), n: now_.side * sg, curl: person::grip(1.2), spread: 0., thumb: -2. }, w * 0.8)) }
            }
            KICK | FLY => {
                let fly = h.mv == FLY;
                let mut at = *p;
                let pose_at = |p: &mut P, k_: f32| {
                    let mut t = *p;
                    t.lean = -0.42; t.curve = 0.10; t.twist = sg * 0.35; t.head[0] = 0.35;
                    t.hand = [[0.45, -0.35, 0.05], [0.30, -0.10, 0.35]];
                    t.foot[i] = [0.06, if fly { 0.40 } else { 0.55 }, 0.90];
                    t.foot[1 - i] = if fly { [0.10, 0.42, 0.05] } else { [0.10, 0.0, -0.05] };
                    t.knee[1 - i] = [0.2, 0.3, 1.0];
                    *p = P::mix(p, &t, k_)
                };
                pose_at(&mut at, 1.);
                let feet_free = ov.feet.take();
                let g = figure(q, z, &at, o, f, ov);
                // the ankle stops short of the point by the thickness of the foot, and low enough that the sole (toes up) is on it
                let ankle = hit.point - hit.dir * (0.060 * k) - UP * (0.085 * k);
                let d = ankle - g.feet[i];
                let full = if fly { d } else { v(d.0, 0., d.2) };
                let (u, arc) = if fly { let u = sat((n + 9.) / 9.); (u, (u * std::f32::consts::PI).sin() * 0.22 * k) } else { (ss(-8., -2., n), 0.) };
                let land = ss(stop + 2., stop + 10., n);
                let after = dh * (0.28 * h.power * k * ss(stop, stop + 6., n));
                let off = v(full.0 * u, full.1 * u * (1. - land) + arc, full.2 * u) + after;
                let weight = if fly { ss(-9., -4., n) * (1. - ss(stop + 4., stop + 12., n)) } else { go(n, 4.) * (1. - ss(stop + 1., stop + 7., n)) };
                let crouch = ss(-14., -10., n) * (1. - ss(-9., -5., n));
                p.pelvis[1] -= 0.22 * crouch; p.lean += 0.35 * crouch;
                if weight <= 0.001 { ov.feet = feet_free; ask.root = off * (1. - back); return }
                pose_at(p, weight);
                ask.root = off * (1. - back);
                // the foot is put exactly on its mark
                let g = figure(q, z, p, o + ask.root, f, ov);
                let mut feet = g.feet;
                let exact = go(n, 2.) * (1. - ss(stop, stop + 4., n));
                feet[i] = mixv(feet[i], ankle + through * 0.5, exact);
                let mut heel = p.heel;
                heel[i] = 0.;
                // the film moves planted feet along with the body, so take that move off again here
                for x in feet.iter_mut() { *x = *x - ask.root }
                ov.feet = Some((feet, heel, 1.));
                let mut toes = g.footf;
                toes[i] = mixv(toes[i], (UP + hit.dir * 0.45).norm(), go(n, 3.) * (1. - ss(stop, stop + 5., n))).norm();
                ov.toes = Some(toes);
            }
            SLAM => {
                let mut at = *p;
                let pose_at = |p: &mut P, k_: f32| {
                    let mut t = *p;
                    t.pelvis = [0., 0.50, 0.05]; t.lean = 0.95; t.curve = 0.30; t.head[0] = -0.40;
                    t.foot = [[0.16, 0., -0.30], [0.16, 0., 0.28]]; t.heel = [0.6, 0.];
                    t.hand[1 - i] = [0.35, -0.20, -0.20];
                    *p = P::mix(p, &t, k_)
                };
                pose_at(&mut at, 1.);
                let feet_free = ov.feet.take();
                let g = figure(q, z, &at, o, f, ov);
                let wrist = hit.point - hit.dir * (0.085 * z.hand);
                let sho = wrist - hit.dir * (0.90 * (z.ua + z.fa));
                let d = sho - g.sho[i];
                let off = v(d.0, 0., d.2);
                let u = sat((n + 9.) / 9.);
                let weight = ss(-6., -1., n) * (1. - back);
                let up = (u * std::f32::consts::PI).sin() * 0.45 * k * (1. - back);
                ask.root = off * (ss(-10., -1., n) * (1. - back)) + UP * up;
                // in the air: arm drawn back high; then down hard
                let air = ss(-10., -7., n) * (1. - ss(-3., -1., n));
                p.pelvis[1] += 0.0; p.lean -= 0.20 * air;
                if weight <= 0.001 && air <= 0.001 { ov.feet = feet_free; return }
                pose_at(p, weight);
                if up > 0.05 * k { ov.feet = None } else { ov.feet = feet_free }
                let now_ = figure(q, z, p, o + ask.root, f, ov);
                let high = now_.sho[i] + UP * (0.30 * k) - now_.fwd * (0.12 * k) + now_.side * (sg * 0.05 * k);
                let pos = mixv(high, wrist, go(n, 3.));
                let dir = mixv(UP, hit.dir, go(n, 3.)).norm();
                let w = ss(-10., -7., n) * (1. - back);
                if w > 0.001 { ask.arm[i] = Some((Hand { pos, f: dir, n: -now_.fwd, curl: person::grip(1.25), spread: 0., thumb: -2. }, w)) }
            }
            _ => {}
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn victim(&self, h: &Impact, hit: &Hit, n: f32, back: f32, z: &Size, p: &mut P, f: V, ask: &mut Ask) {
        if h.bend <= 0. { return }
        let fps = self.fps;
        let k = z.k;
        let dh = flat(hit.dir);
        let side = f.cross(UP).norm();
        let stop = h.stop() as f32;
        let pw = h.power * h.bend;
        if h.mv == SLAM {
            // thrown flat on their back just before the fist arrives, and staying down
            let w = ss(-9., -2., n);
            if w > 0. { *p = P::mix(p, &person::pose("lie"), w); ask.free = w > 0.5; if n >= 0. { let bounce = (sat((n - stop) / 5.) * std::f32::consts::PI).sin(); p.lift += 0.08 * bounce * pw; p.foot[0][1] += 0.20 * bounce; p.foot[1][1] += 0.14 * bounce; p.head[0] -= 0.30 * bounce; for j in 0..2 { p.hand[j][2] += 0.35 * bounce; p.hand[j][0] += 0.20 * bounce } } }
            return
        }
        // the guard is beaten: hands leave the way just before a blow to the head or body gets through
        if matches!(PARTS[h.part], "head" | "face" | "chest" | "belly" | "hips" | "shoulder") {
            let w = ss(-6., -2., n) * (1. - back);
            let high = matches!(PARTS[h.part], "head" | "face" | "chest" | "shoulder");
            for j in 0..2 { let to = if high { [0.62, -0.62, 0.10] } else { [0.70, -0.20, 0.20] }; p.hand[j] = std::array::from_fn(|i| mix(p.hand[j][i], to[i], w)) }
        }
        if n < 0. { return }
        // how much the blow comes from the front, and from which side
        let front = -dh.dot(f);
        let across = dh.dot(side);
        let torso = !matches!(PARTS[h.part], "head" | "face");
        // at contact and through the stop the body only begins to give; it goes when let loose
        let r = (n - stop) / fps;
        let a = 0.22 + 0.78 * ss(0., 2.5 / fps, r) * (1. - 0.6 * ss(0.12, (h.release + h.settle) as f32 / fps, r));
        let late = |lag: f32| ss(lag, lag + 3. / fps, r) * (1. - 0.6 * ss(0.2 + lag, (h.release + h.settle) as f32 / fps + lag, r));
        let a = if n <= stop { 0.22 } else { a };
        let fade = 1. - back * 0.8;
        let (a, b, c) = (a * pw * fade, late(1.5 / fps) * pw * fade, late(3.0 / fps) * pw * fade);
        if torso {
            let low = matches!(PARTS[h.part], "belly" | "hips");
            p.curve += 0.62 * a * front.max(0.);
            p.lean += if low { 0.20 * a * front } else { -0.34 * a * front + if front < 0. { -0.5 * a * front } else { 0. } };
            p.tilt -= 0.30 * a * across;
            p.twist += 0.35 * a * across + if h.from.is_some() { 0.20 * a * if hit.limb == 0 { -1. } else { 1. } } else { 0. };
            // the head and arms follow late
            p.head[0] += 0.55 * b * front - 0.75 * c * front;
            for j in 0..2 { p.hand[j][2] += 0.18 * b * front; p.hand[j][1] += 0.40 * b; p.hand[j][0] += 0.22 * b; p.spread[j] += 0.10 * b }
        } else {
            p.head[0] -= 0.95 * a * front;
            p.head[2] -= 0.55 * a * across; p.head[1] += 0.8 * a * across;
            p.lean -= 0.30 * b * front; p.tilt -= 0.20 * b * across; p.curve += 0.10 * b;
            for j in 0..2 { p.hand[j][2] += 0.28 * c * front; p.hand[j][1] += 0.28 * c; p.hand[j][0] += 0.20 * c }
        }
        if n > stop {
            let throw = 1. - (-r * 9.).exp();
            let far = dh * (0.60 * pw * pw * throw * k);
            if h.power >= 0.75 {
                // lifted off the feet
                let hop = (sat(r / 0.38) * std::f32::consts::PI).sin();
                ask.root += far + UP * (0.16 * pw * hop * k);
            } else {
                // feet stay planted: only the hips give
                let d = dh * (0.16 * pw * throw);
                p.pelvis[0] += d.dot(side); p.pelvis[2] += d.dot(f); p.pelvis[1] -= 0.04 * a;
            }
            let pulse = ss(0., 3. / fps, r) * (1. - ss(0.1, 0.45, r));
            ask.blow += -dh * (1.4 * pw * pulse);
            ask.vel += dh * (2.5 * pw * pulse);
        } else if n >= 1. {
            // a tiny shake while everything else stands still
            let e = if (n as i32) % 2 == 0 { 1. } else { -1. };
            ask.root += dh.cross(UP).norm() * (0.011 * h.power * h.shake * e * k);
        }
    }

    /// What the picture needs drawn for this hit at picture `n` from contact.
    pub(super) fn paint(&self, h: &Impact, hit: &Hit, n: i32, idx: usize) -> Option<Paint> {
        if n < -h.before || n > h.stop() + h.release + h.settle + 14 { return None }
        Some(Paint {
            n, before: h.before, drawn: h.drawn, stop: h.stop(), release: h.release, settle: h.settle, fps: self.fps, power: h.power,
            style: if n >= 1 && n <= h.drawn { STYLES_DRAWN[h.styles[((n - 1) as usize).min(h.styles.len() - 1)]] } else { crate::draw::Style::Real },
            cracked: h.styles.contains(&4), colours: h.colours, point: hit.point, dir: hit.dir, normal: hit.normal, surface: hit.surface, albedo: hit.albedo,
            smear: h.smear, dark: h.dark, core: h.core, lines: h.lines, ring: h.ring, debris: h.debris, split: h.split, slam: h.mv == SLAM, seed: 7000 + idx as i32 * 97 + h.c,
            trail: vec![], trail_r: 0., faces: vec![], layers: vec![], heads: vec![],
        })
    }
}
const STYLES_DRAWN: [crate::draw::Style; 6] = [crate::draw::Style::Ink, crate::draw::Style::Invert, crate::draw::Style::Colour, crate::draw::Style::Silhouette, crate::draw::Style::Crack, crate::draw::Style::Real];

/// A body on its own, for working out where it will be.
pub(super) struct Actor1 { pub z: Size, pub p: P, pub o: V, pub f: V, pub ov: Over }

impl Film {
    /// What `check` says about the hits of one shot.
    pub(super) fn hit_check(&self, s: &Shot, say: &mut dyn FnMut(String)) {
        let len = s.f1 - s.f0;
        let fps = self.fps;
        for h in &s.hits {
            let t = h.c as f32 / fps;
            if h.c < 4 { say(format!("hit at {t:.2} s: there is no room for the wind-up before it. Put it at {:.2} s or later", 4. / fps)) }
            if len - h.c < 12 { say(format!("hit at {t:.2} s: the shot ends before the body has gone and the camera has settled. Make the shot at least {:.2} s long", (h.c + 14) as f32 / fps)) }
            let hit = self.contact(s, h);
            let who = |w: Option<usize>| w.map(|w| self.cast[w].name.clone()).unwrap_or("the hit".into());
            if !hit.met { say(format!("hit at {t:.2} s misses: nothing of {} is met on the way to the {}. Try another \"part\" or give \"dir\"", who(h.to), PARTS[h.part])) }
            if let (Some(w), true) = (h.from, h.mv != NONE) {
                if let Some((q, mut b)) = self.stance(s, w, self.hit_time(s, h), None) {
                    let ask = self.strike(h, &hit, w, 0., q, &b.z, &mut b.p, b.o, b.f, &mut b.ov);
                    if let Some((feet, ..)) = &mut b.ov.feet { for x in feet.iter_mut() { *x += ask.root } }
                    for j in 0..2 { if let Some(x) = ask.arm[j] { b.ov.hands[j] = Some(x) } }
                    let g = figure(q, &b.z, &b.p, b.o + ask.root, b.f, &b.ov);
                    let tip = if h.mv == KICK || h.mv == FLY { g.feet[hit.limb] + g.footf[hit.limb] * (0.06 * b.z.k) + UP * (0.04 * b.z.k) } else { g.hands[hit.limb].pos + g.hands[hit.limb].f * (0.06 * b.z.hand) };
                    let past = (tip - hit.point).dot(hit.dir);
                    if (tip - hit.point).len() > 0.16 && past < 0.08 { say(format!("hit at {t:.2} s falls {:.0} cm short of the body. Stand {} and {} closer", (tip - hit.point).len() * 100., who(h.from), who(h.to))) }
                    else if past >= 0.08 { say(format!("hit at {t:.2} s goes {:.0} cm into the body. Stand them further apart", past * 100.)) }
                    let slide = v(ask.root.0, 0., ask.root.2).len();
                    if h.mv == PUNCH && slide > 0.55 { say(format!("hit at {t:.2} s: {} has to slide {slide:.1} m to reach. Stand them closer, or walk in first", who(h.from))) }
                }
            }
            // can the point of contact be seen?
            let st = self.stage(s.f0 + h.c);
            let f = &st.f;
            let fw = (f.tgt - f.cam).norm();
            let r = fw.cross(UP).norm();
            let u = r.cross(fw);
            let th = (f.fov.to_radians() * 0.5).tan();
            let q = hit.point - f.cam;
            let z = q.dot(fw).max(0.05);
            let (x, y) = (q.dot(r) / (z * th * self.render.0 as f32 / self.render.1 as f32), q.dot(u) / (z * th));
            if x.abs() > 0.92 || y.abs() > 0.92 { say(format!("hit at {t:.2} s: the point of contact is at the edge of the picture or outside it. Widen the camera or move it")) }
            let dist = q.len();
            let dir = q.norm();
            let mut m = 0.05f32;
            // flying rubble hides things on purpose in a power shot
            while s.power.is_empty() && m < dist - 0.22 { let d = map(&st, f.cam + dir * m); if d.0 < 0.004 { say(format!("hit at {t:.2} s: the fist or foot cannot be read, something stands in front of it ({}). Turn the camera more to the side", self.owner(&st, d.2))); break } m += d.0.max(0.01) }
            // other effects belong on the contact picture
            let mut near: Vec<(&str, f32)> = vec![];
            for x in &s.fx { match x { Fx::Flash { t, .. } => near.push(("flash", *t)), Fx::Sparks { t, .. } => near.push(("sparks", *t)), Fx::Shake { t, .. } => near.push(("shake", *t)), Fx::Lightning { t } => for a in t { near.push(("lightning", *a)) }, _ => {} } }
            if let Some(j) = s.jolt { near.push(("jolt", j.0)) }
            if let Some(k) = s.shock { near.push(("shock", k.0)) }
            for p in &s.puff { near.push(("puff", p.0)) }
            for (name, at) in near { let d = (at * fps).round() as i32 - h.c; if d != 0 && d.abs() <= 8 { say(format!("\"{name}\" starts {} pictures {} the hit at {t:.2} s. Set it to {t:.3}, or take it out: the hit brings its own", d.abs(), if d < 0 { "before" } else { "after" })) } }
        }
    }
    /// Strong hits too close together, over the whole film.
    pub(super) fn hit_rhythm(&self, o: &mut Vec<String>) {
        let mut all: Vec<f32> = self.shots.iter().flat_map(|s| s.hits.iter().filter(|h| h.power >= 0.75).map(move |h| (s.f0 + h.c) as f32 / self.fps)).collect();
        all.sort_by(|a, b| a.total_cmp(b));
        for w in all.windows(2) { if w[1] - w[0] < 1.2 { o.push(format!("film: two full-power hits {:.1} s apart (at {:.2} and {:.2} s). Give them 1.2 s or more, or lower one \"power\" so the big one is felt", w[1] - w[0], w[0], w[1])) } }
    }
}
