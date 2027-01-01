//! Power moves and what they do to a place. A shot lists them:
//! `"power": [{"t": 0.3, "who": "a", "do": "charge", "color": "#40d0ff"}, {"t": 1.8, "who": "a", "do": "slam"}]`
//! charge: eyes and aura light up in the colour, pebbles lift, the floor cracks underfoot, hair and cloth fly.
//! slam: the fist hits the floor: crater, cracks, flying rock, dust, a wave that runs out and throws people.
//! blast: a wave of air bursts from the body and throws people.
//! crater: damage that is already there.
//! What breaks stays broken in later shots of the same place, until a shot says "fresh": true.
//! Everything is worked out from the time, so the same film always gives the same picture.
use super::*;

pub const DOES: [&str; 5] = ["charge", "slam", "blast", "crater", "glow"];
const CHARGE: usize = 0;
const SLAM: usize = 1;
const BLAST: usize = 2;
const CRATER: usize = 3;
/// Eyes and aura only: nothing breaks.
const GLOW: usize = 4;
const PKEYS: [&str; 8] = ["t", "who", "do", "color", "k", "till", "at", "push"];
const DEFAULT: &str = "#46c8ff";

#[derive(Clone)]
pub struct Power { pub t: f32, pub till: f32, pub who: Option<usize>, pub kind: usize, pub col: Option<V>, pub eyes: bool, pub k: f32, pub at: Option<V>, pub push: bool }

/// Broken ground. `t` is on the bodies' clock of the shot; far below zero = it was already there.
#[derive(Clone)]
pub struct Damage { pub t: f32, pub at: V, pub r: f32, pub depth: f32, pub reach: f32, pub col: V, pub k: f32, pub seed: i32, pub kind: usize }

/// What the surface shader draws: the cracks of one place of damage, as they stand now.
#[derive(Clone)]
pub struct Scar { pub at: V, pub r: f32, pub depth: f32, pub reach: f32, pub glow: V, pub seed: i32 }

impl Scar {
    pub fn paint(&self, m: &mut Mat, p: V, n: V) {
        let q = p - self.at;
        if q.1 > 0.10 || q.1 < -self.depth - 0.10 || n.1 < 0.25 { return }
        let d2 = q.0 * q.0 + q.2 * q.2;
        if d2 > self.reach * self.reach { return }
        let d = d2.sqrt();
        let s = self.seed as f32 * 0.37;
        let mut line = 0f32;
        const N: i32 = 11;
        for i in 0..N {
            let h = |j: i32| hash(i, self.seed, 300 + j);
            let an = (i as f32 + 0.75 * h(1)) / N as f32 * std::f32::consts::TAU;
            let (sa, ca) = an.sin_cos();
            let (along, side) = (q.0 * ca + q.2 * sa, -q.0 * sa + q.2 * ca);
            let len = self.reach * (0.45 + 0.55 * h(2));
            if along <= 0. || along > len { continue }
            // a jagged path: a slow wander plus sharp kinks
            let wander = (noise(v(along * 2.3, i as f32 * 7.3, s)) - 0.5) * 0.34 + (noise(v(along * 9., i as f32 * 3.1, s)) - 0.5) * 0.09;
            let off = (side - wander * (along * 2.).min(1.)).abs();
            let w = 0.034 * (1. - along / len) + 0.004;
            if off < w { line = line.max(ss(w, w * 0.35, off)) }
            // one side branch
            let from = len * (0.30 + 0.3 * h(3));
            let b = along - from;
            if b > 0. && b < len * 0.35 {
                let off = (side - wander * (along * 2.).min(1.) - b * if h(4) < 0.5 { 0.75 } else { -0.75 }).abs();
                let w = 0.014 * (1. - b / (len * 0.35)) + 0.002;
                if off < w { line = line.max(ss(w, w * 0.35, off)) }
            }
        }
        // broken rings round a crater
        if self.r > 0. {
            for (j, mul) in [1.18f32, 1.75].iter().enumerate() {
                let rr = self.r * mul * (1. + 0.16 * (noise(v(q.0 * 4., q.2 * 4., s + j as f32)) - 0.5));
                let off = (d - rr).abs();
                if d < self.reach && off < 0.016 && noise(v(q.0 * 2.2, q.2 * 2.2, s + 9. + j as f32)) > 0.46 { line = line.max(ss(0.016, 0.005, off)) }
            }
            if d < self.r { let k = 0.50 * ss(self.r, self.r * 0.45, d) + 0.30 * noise(v(q.0 * 11., q.2 * 11., s)) * ss(self.r, self.r * 0.7, d) + 0.22 * ss(0.55, 0.8, noise(v(q.0 * 27., q.2 * 27., s + 3.))); m.a = mixv(m.a, v(0.085, 0.058, 0.038), 0.45 * ss(self.r, self.r * 0.75, d)) * (1. - k.min(0.85)); m.sp *= 0.4 }
        }
        if line > 0. {
            m.a = m.a * (1. - 0.88 * line);
            m.sp *= 1. - line;
            m.e = m.e + self.glow * (line * (1. - 0.55 * d / self.reach));
        }
    }
}

/// The shot's "power" list.
pub(super) fn read(q: &N, nm: &Names, len: f32) -> Vec<Power> {
    let mut out: Vec<Power> = q.get("power").items().iter().map(|x| {
        x.only(&PKEYS);
        if !x.has("do") { x.bad("needs \"do\": charge, slam, blast, crater or glow") }
        let kind = x.get("do").pick(x.s("do", ""), &DOES);
        let who = if x.has("who") { Some(nm.who(&x.get("who"))) } else { None };
        let at = if x.has("at") { Some(x.get("at").v3()) } else { None };
        if who.is_none() && !(kind == CRATER && at.is_some()) { x.bad("needs \"who\": the one who does it (a crater may give \"at\" instead)") }
        let plain = x.s("color", "") == "none";
        let col = if x.has("color") && !plain { Some(color(&x.get("color"))) } else { None };
        let t = x.f("t", if kind == CRATER { 0. } else { 0.8 });
        if !(0. ..len).contains(&t) { x.get("t").bad(&format!("a time inside the shot, 0 to {len} s")) }
        if kind == SLAM && (t < 0.6 || t > len - 0.6) { x.get("t").bad(&format!("a slam needs 0.6 s to swing before it and 0.6 s to be seen after: 0.6 to {:.2} in this shot", (len - 0.6).max(0.6))) }
        let k = x.f("k", 1.);
        if !(0.2..=1.5).contains(&k) { x.get("k").bad("0.2 (small) to 1.5 (huge)") }
        Power { t, till: x.f("till", len + 1.), who, kind, col, eyes: !plain, k, at, push: x.b("push", true) }
    }).collect();
    out.sort_by(|a, b| a.t.total_cmp(&b.t));
    out
}

fn default_col() -> V { crate::json::color_word(DEFAULT).unwrap() }
pub(super) fn even(c: V) -> f32 { (0.34 / (0.3 * c.0 + 0.6 * c.1 + 0.1 * c.2).max(0.01)).clamp(0.45, 1.) }
fn flat(a: V) -> V { let d = v(a.0, 0., a.2); if d.len() < 1e-4 { v(0., 0., 1.) } else { d.norm() } }
/// The radius of the ball whose cap makes a crater `r` wide and `depth` deep.
fn cap(r: f32, depth: f32) -> f32 { (r * r + depth * depth) / (2. * depth) }
/// How much of the damage has happened `age` seconds after the blow (a held picture already shows it).
fn grown(age: f32) -> f32 { 0.55 + 0.45 * ss(0., 0.14, age) }
fn ease_out(x: f32) -> f32 { let u = 1. - sat(x); 1. - u * u * u }

impl Film {
    /// Work out, once, where every power move lands, who it throws and what stays broken.
    pub(super) fn solve_power(&mut self) {
        let dir = self.mats.dir.clone();
        let fps = self.fps;
        let mut carried: Vec<(usize, Damage)> = vec![];
        for si in 0..self.shots.len() {
            let place = self.shots[si].place;
            if self.shots[si].fresh { carried.retain(|c| c.0 != place) }
            let old: Vec<Damage> = carried.iter().filter(|c| c.0 == place).map(|c| { let mut d = c.1.clone(); d.t = -100.; d }).collect();
            self.shots[si].damage = old.clone();
            let evs = self.shots[si].power.clone();
            if evs.is_empty() { continue }
            let mut new: Vec<Damage> = vec![];
            let slow = self.shots[si].slow;
            for (i, e) in evs.iter().enumerate() {
                // a move without its own colour takes the one this person already glows in
                let col = e.col.or_else(|| evs.iter().find(|x| x.who == e.who && x.eyes && x.col.is_some()).and_then(|x| x.col)).unwrap_or_else(default_col);
                // "color": "none" = plain force: nothing glows
                let col = if e.eyes { col } else { v(0., 0., 0.) };
                self.shots[si].power[i].col = Some(col);
                let tc = (e.t * fps).round() / fps;
                let tt = tc * slow;
                let ai = e.who.and_then(|w| self.shots[si].actors.iter().position(|a| a.who == w));
                if e.who.is_some() && ai.is_none() { continue }
                let person = e.who.and_then(|w| match &self.cast[w].kind { Kind::Person(q) => Some(q.h / 1.51), _ => None });
                let size = e.who.map(|w| match &self.cast[w].kind { Kind::Person(q) => q.h / 1.51, Kind::Beast(b) => (beast::height(b) / 1.1).clamp(0.5, 3.) }).unwrap_or(1.);
                let (o, f) = ai.map(|ai| { let g = self.ground(&self.shots[si], &self.shots[si].actors[ai], tt); (g.0, g.1) }).unwrap_or((v(0., 0., 0.), v(0., 0., 1.)));
                let seed = 1000 + si as i32 * 31 + i as i32 * 7;
                match e.kind {
                    CHARGE => {
                        new.push(Damage { t: tt, at: o, r: 0., depth: 0., reach: 1.25 * size * e.k, col, k: e.k, seed, kind: CHARGE });
                        if person.is_some() { self.stance_move(si, ai.unwrap(), "power_up", tt, f, &dir) }
                    }
                    SLAM => {
                        let mut at = e.at.unwrap_or(o + f * (0.40 * size));
                        at.1 = o.1;
                        let pw = (0.62 + 0.36 * e.k).min(1.);
                        let mut hit = impact::Impact::slam(tc, fps, e.who, person.is_some(), at + UP * 0.02, pw, if e.eyes { col } else { v(0.8, 0.7, 0.55) });
                        if person.is_none() { hit.debris_only() }
                        let s = &mut self.shots[si];
                        s.hits.push(hit);
                        s.hits.sort_by(|a, b| a.t.total_cmp(&b.t));
                        let reach = (2.4 + 2.0 * e.k) * size;
                        new.push(Damage { t: tt, at, r: (0.55 + 0.45 * e.k) * size, depth: (0.26 * e.k * size).min(0.46), reach, col, k: e.k, seed, kind: SLAM });
                        if e.push { self.wave(si, e.who, at, tt, reach, 9., &dir) }
                    }
                    BLAST => {
                        let reach = (2.0 + 1.6 * e.k) * size;
                        new.push(Damage { t: tt, at: o, r: 0., depth: 0., reach: reach * 0.55, col, k: e.k, seed, kind: BLAST });
                        if person.is_some() { self.stance_move(si, ai.unwrap(), "power_blast", tt, f, &dir) }
                        if e.push { self.wave(si, e.who, o, tt, reach, 12., &dir) }
                    }
                    CRATER => {
                        let at = e.at.unwrap_or(o);
                        let reach = (2.4 + 2.0 * e.k) * size;
                        let d = Damage { t: -100., at, r: (0.55 + 0.45 * e.k) * size, depth: (0.26 * e.k * size).min(0.46), reach, col, k: e.k, seed, kind: SLAM };
                        self.shots[si].damage.push(d.clone());
                        carried.push((place, d));
                    }
                    _ => {}
                }
            }
            self.shots[si].damage.extend(new.iter().cloned());
            carried.extend(new.into_iter().map(|d| (place, d)));
        }
    }

    /// Add the pose of a power move, unless the film already has this body doing a move then.
    fn stance_move(&mut self, si: usize, ai: usize, name: &str, t: f32, f: V, dir: &str) {
        if self.shots[si].actors[ai].moves.iter().any(|m| (m.t - t).abs() < 0.7) { return }
        self.react(si, ai, name, t, f, dir);
        self.shots[si].fight = true;
    }

    /// The wave throws whoever it reaches: those close are floored, those further out stagger back.
    fn wave(&mut self, si: usize, from: Option<usize>, at: V, t: f32, reach: f32, speed: f32, dir: &str) {
        let len = (self.shots[si].f1 - self.shots[si].f0) as f32 / self.fps * self.shots[si].slow;
        for bi in 0..self.shots[si].actors.len() {
            let s = &self.shots[si];
            let b = &s.actors[bi];
            if Some(b.who) == from || !matches!(self.cast[b.who].kind, Kind::Person(_)) || t < b.show.0 || t >= b.show.1 { continue }
            let (pos, face, ..) = self.ground(s, b, t);
            let d = v(pos.0 - at.0, 0., pos.2 - at.2).len();
            if d > reach * 0.9 { continue }
            let ta = t + d / speed;
            // a move written in the film wins, and a body already down stays down
            if ta >= len || b.moves.iter().any(|m| (m.t - ta).abs() < 0.6) { continue }
            if b.moves.iter().rev().find(|m| m.t < ta && (m.def.name.starts_with("knockdown") || m.def.name == "get_up")).is_some_and(|m| m.def.name != "get_up") { continue }
            let away = flat(pos - at);
            let front = -away.dot(face);
            let (name, turn) = if d < reach * 0.45 { if front > -0.3 { ("knockdown", -away) } else { ("knockdown_front", away) } } else { ("knockback", if front > -0.3 { -away } else { away }) };
            self.react(si, bi, name, ta, turn, dir);
            self.shots[si].fight = true;
        }
    }

    /// How far the floor has dropped where someone stands.
    pub(super) fn crater_drop(s: &Shot, p: V, t: f32) -> f32 {
        let mut down = 0f32;
        for d in &s.damage {
            if d.depth <= 0. || t < d.t { continue }
            let x2 = (p.0 - d.at.0).powi(2) + (p.2 - d.at.2).powi(2);
            if x2 >= d.r * d.r || (p.1 - d.at.1).abs() > 0.4 { continue }
            let rs = cap(d.r, d.depth);
            down = down.max(((rs * rs - x2).sqrt() - (rs - d.depth)) * grown(t - d.t));
        }
        down
    }

    /// The broken floor, the flying rock, the dust, the light and the waves of one shot at time `t`.
    pub(super) fn broken(&self, s: &Shot, t: f32, cam: V, st: &mut Stage) {
        if s.damage.is_empty() { return }
        let floor_mat = |st: &Stage, at: V| st.solids.iter().find(|x| x.d(at - UP * 0.03) < 0.).map(|x| x.mat);
        let mats: Vec<u8> = s.damage.iter().map(|d| floor_mat(st, d.at).or_else(|| st.solids.first().map(|x| x.mat)).unwrap_or(0)).collect();
        // carve the craters first, so that rubble added after is never carved away
        let set = st.solids.len();
        for d in &s.damage {
            if d.depth <= 0. || t < d.t { continue }
            let depth = d.depth * grown(t - d.t);
            let rs = cap(d.r, depth);
            let under = d.at - UP * 0.03;
            for x in st.solids[..set].iter_mut() {
                if x.d(under) < 0. || x.d(d.at - UP * depth * 0.6) < 0. { x.cut.push(Prim::new(S::Ball(rs), d.at + UP * (rs - depth))) }
            }
        }
        for (d, &mat) in s.damage.iter().zip(&mats) {
            let age = t - d.t;
            if age < 0. { continue }
            let old = age > 50.;
            let h = |i: i32, j: i32| hash(i, d.seed, j);
            // cracks: they run out over half a second (a charge creeps them slowly) and glow, then go dark
            let run = match d.kind { CHARGE => ease_out(age / 1.6), _ => 0.45 + 0.55 * ease_out(age / 0.45) };
            let glow = match d.kind { CHARGE => 1.6 * ss(0., 0.5, age) * ss(2.8, 1.4, age), _ => 2.4 * ss(2.6, 0.35, age) };
            if st.scars.len() < 12 { st.scars.push(Scar { at: d.at, r: d.r * grown(age), depth: d.depth, reach: d.reach * match d.kind { SLAM => 0.8, _ => 1. } * if old { 1. } else { run }, glow: d.col * if old { 0. } else { glow }, seed: d.seed }) }
            if !old && glow > 0.01 { st.f.lights.push(Light { p: d.at + UP * (0.22 - d.depth * 0.5), c: d.col * (glow * if d.kind == CHARGE { 0.22 } else { 0.5 } * d.k), soft: 0., skip: 0.02, ..Light::DEF }) }
            if d.kind == SLAM {
                let rock = |st: &mut Stage, p: V, half: V, axes: [V; 3], rough: f32| {
                    if (p - cam).len() < 0.55 { return }
                    let mut x = Solid::one(S::Box(half, half.1.min(half.0).min(half.2) * 0.35), p, mat);
                    x.add[0].r = axes;
                    x.rough = rough;
                    x.fit();
                    st.solids.push(x);
                };
                let turn = |an: f32, tip: f32| { let u = v(an.cos(), 0., an.sin()); let (s, c) = tip.sin_cos(); let ez = u * c + UP * s; let ey = UP * c - u * s; [ey.cross(ez).norm(), ey, ez] };
                if d.depth > 0. { rock(st, d.at - UP * (d.depth + 0.07), v(d.r * 0.62, 0.05, d.r * 0.62), turn(0.7, 0.), 0.) }
                // rubble lying in the bowl
                for i in 0..26 {
                    let an = h(i, 91) * std::f32::consts::TAU;
                    let rr = d.r * (0.18 + 0.72 * h(i, 92).sqrt());
                    let rs = cap(d.r, d.depth);
                    let low = (rs * rs - rr * rr).max(0.).sqrt() - (rs - d.depth);
                    let sz = 0.014 + 0.040 * h(i, 93).powi(2);
                    rock(st, d.at + v(an.cos() * rr, -low * grown(age) + sz * 0.35, an.sin() * rr), v(sz, sz * 0.55, sz * 0.8), turned(v(h(i, 94) * 50., h(i, 95) * 360., h(i, 96) * 50.)), sz * 0.25);
                }
                // slabs of floor heaved up round the edge
                let n = (d.r * std::f32::consts::TAU / 0.30).round() as i32;
                for i in 0..n {
                    let an = (i as f32 + 0.6 * h(i, 11)) / n as f32 * std::f32::consts::TAU;
                    let len = 0.08 + 0.09 * h(i, 12);
                    let tip = (0.22 + 0.55 * h(i, 13)) * grown(age);
                    let rr = d.r * (0.94 + 0.16 * h(i, 14));
                    let u = v(an.cos(), 0., an.sin());
                    rock(st, d.at + u * rr + UP * (len * tip.sin() * 0.55 - 0.012), v(0.07 + 0.08 * h(i, 15), 0.022 + 0.016 * h(i, 16), len), turn(an, tip), 0.008);
                }
                // the wave in the floor: slabs jump as it passes under them, some stay tilted
                let (from, to) = (d.r * 1.35, d.reach * 0.85);
                for i in 0..46 {
                    let an = h(i, 21) * std::f32::consts::TAU;
                    let rr = from + (to - from) * h(i, 22);
                    let stays = h(i, 23) < 0.22;
                    let arrive = 0.55 * (rr - from) / (to - from).max(0.1);
                    let u_ = (age - arrive) / 0.42;
                    let up = if (0. ..1.).contains(&u_) { (u_ * std::f32::consts::PI).sin() } else { 0. };
                    let rest = if stays && u_ >= 0.5 { 1. } else { 0. };
                    if up <= 0.02 && rest == 0. { continue }
                    let fade = 1. - 0.6 * (rr - from) / (to - from).max(0.1);
                    let lift = (0.22 * up * d.k * fade).max(0.018 * rest);
                    let tip = (0.75 * up * fade).max(0.22 * rest);
                    let u = v(an.cos(), 0., an.sin());
                    rock(st, d.at + u * rr + UP * (lift - 0.018), v(0.08 + 0.09 * h(i, 24), 0.024, 0.05 + 0.07 * h(i, 25)), turn(an, tip), 0.008);
                }
                // big pieces thrown out: they fly, tumble and stay where they land
                let n = (14. + 10. * d.k) as i32;
                for i in 0..n {
                    let an = h(i, 31) * std::f32::consts::TAU;
                    let u = v(an.cos(), 0., an.sin());
                    let sz = (0.035 + 0.085 * h(i, 32).powi(2)) * d.k.sqrt();
                    let start = d.at + u * (d.r * (0.25 + 0.6 * h(i, 33)));
                    let vel = u * (0.7 + 2.4 * h(i, 34)) * d.k.sqrt() + UP * (2.0 + 3.4 * h(i, 35)) * d.k.sqrt();
                    let land = (vel.1 + (vel.1 * vel.1 + 2. * 9.8 * 0.05).sqrt()) / 9.8;
                    let x = (age + 0.05).min(land);
                    let mut p = start + vel * x - UP * (4.9 * x * x);
                    p.1 = p.1.max(d.at.1 + sz * 0.45);
                    let spin = (x * (4. + 7. * h(i, 36)), h(i, 37) * 6.283);
                    let rot = turned(v(spin.0 * 57.3 * 0.7 + h(i, 38) * 40., spin.1 * 57.3, spin.0 * 57.3));
                    rock(st, p, v(sz, sz * (0.45 + 0.4 * h(i, 39)), sz * (0.6 + 0.5 * h(i, 40))), rot, sz * 0.22);
                }
                // dust: a ring that rolls outward along the floor and clouds that swell behind it
                if age < 2.8 {
                    let rw = d.r * 0.8 + (d.reach - d.r * 0.8) * ease_out(age / 0.85);
                    let fade = ss(1.5, 0.25, age);
                    if fade > 0. { for i in 0..560 {
                        let an = h(i, 41) * std::f32::consts::TAU;
                        let r = rw * (0.84 + 0.26 * h(i, 42));
                        let p = d.at + v(an.cos() * r, 0.02 + (0.03 + 0.34 * h(i, 43).powi(2)) * ease_out(age / 0.5), an.sin() * r);
                        st.f.sprites.push(Sprite { p, to: p, r: 0.004 + 0.012 * h(i, 44).powi(2), c: v(0.24, 0.205, 0.165) * (0.6 + 0.7 * h(i, 45)), cover: 0.6 * fade });
                    } }
                    // grit thrown straight up out of the middle
                    if age < 1.1 { for i in 0..140 {
                        let an = h(i, 51) * std::f32::consts::TAU;
                        let vel = v(an.cos(), 0., an.sin()) * (0.4 + 2.6 * h(i, 52)) + UP * (2.2 + 4.2 * h(i, 53));
                        let at = |x: f32| d.at + vel * x - UP * (4.9 * x * x);
                        let (a, b) = (at(age + 0.018), at((age + 0.002).max(0.)));
                        if a.1 > d.at.1 { st.f.sprites.push(Sprite { p: a, to: b, r: 0.003 + 0.007 * h(i, 54), c: v(0.20, 0.17, 0.135), cover: 0.95 * ss(1.1, 0.6, age) }) }
                    } }
                    let g = ease_out(age / 0.7);
                    for i in 0..9 {
                        let an = (i as f32 + h(i, 61)) / 9. * std::f32::consts::TAU;
                        let r = d.r * 0.5 + (rw - d.r * 0.5) * (0.55 + 0.3 * h(i, 62));
                        st.f.vols.push(Vol { kind: 1, p: d.at + v(an.cos() * r, -0.05, an.sin() * r), r: 0.18 + 0.36 * g + 0.05 * age, h: 0.22 + 0.62 * g * d.k * (0.6 + 0.8 * h(i, 63)), c: v(0.17, 0.148, 0.122), pw: 0.5 * d.k * ss(0., 0.08, age) * ss(2.8, 0.5, age), lean: v(an.cos(), 0., an.sin()) * 0.12, seed: d.seed as f32 * 0.1 + i as f32 });
                    }
                }
            }
            if d.kind == BLAST && age < 1.6 {
                let rw = 0.25 + (d.reach * 1.5 - 0.25) * ease_out(age / 0.8);
                let fade = ss(1.4, 0.25, age);
                for i in 0..420 {
                    let an = h(i, 81) * std::f32::consts::TAU;
                    let r = rw * (0.86 + 0.22 * h(i, 82));
                    let p = d.at + v(an.cos() * r, 0.02 + (0.02 + 0.22 * h(i, 83).powi(2)) * ease_out(age / 0.4), an.sin() * r);
                    st.f.sprites.push(Sprite { p, to: p, r: 0.004 + 0.010 * h(i, 84).powi(2), c: v(0.24, 0.205, 0.165) * (0.6 + 0.7 * h(i, 85)), cover: 0.55 * fade });
                }
            }
            // the wave through the air
            if (d.kind == SLAM || d.kind == BLAST) && age < 0.6 {
                let centre = d.at + UP * if d.kind == SLAM { 0.15 } else { 0.85 };
                let r = 0.3 + 11. * age * (1. - 0.45 * age);
                let k = (1. - age / 0.6) * d.k.min(1.2);
                st.f.ripples.push(Ripple { p: centre, r, w: 0.16 + 0.22 * age, k });
                if d.kind == BLAST { for i in 0..300 {
                    let an = h(i, 71) * std::f32::consts::TAU;
                    let u = v(an.cos(), (h(i, 72) - 0.5) * 0.34, an.sin());
                    let p = centre + u * (r * (0.93 + 0.1 * h(i, 73)));
                    st.f.sprites.push(Sprite { p, to: p + u * (0.10 + 0.22 * h(i, 74)) * k, r: 0.003 + 0.004 * h(i, 75), c: if d.col.len() > 0.01 { d.col } else { v(0.22, 0.23, 0.25) } * (1.5 * k), cover: 0. });
                } }
                if age < 0.25 { st.f.lights.push(Light { p: centre + UP * 0.3, c: d.col * (3.5 * d.k * (1. - age / 0.25)), soft: 0., ..Light::DEF }) }
            }
        }
    }

    /// How strongly someone's power shows at screen time `raw`: colour, 0..1, and whether it is a held charge.
    pub(super) fn power_on(s: &Shot, who: usize, raw: f32) -> Option<(V, f32, bool)> {
        let mut best: Option<(V, f32, bool)> = None;
        for e in s.power.iter().filter(|e| e.who == Some(who) && e.kind != CRATER && e.eyes) {
            let q = match e.kind { CHARGE | GLOW => ss(e.t - 0.1, e.t + 0.55, raw) * ss(e.till + 0.35, e.till - 0.05, raw), _ => ss(e.t - 0.6, e.t - 0.15, raw) * ss(e.t + 1.5, e.t + 0.8, raw) };
            if q > best.map_or(0.001, |b| b.1) { best = Some((e.col.unwrap_or_else(default_col), q, e.kind == CHARGE || best.is_some_and(|b| b.2))) }
        }
        best
    }

    /// What the power does to someone's hair and clothes: their own charge lifts them, others' waves push them.
    pub(super) fn power_wind(s: &Shot, who: usize, at: V, t: f32, raw: f32) -> (V, V) {
        let (mut blow, mut vel) = (v(0., 0., 0.), v(0., 0., 0.));
        if let Some((_, q, charge)) = Film::power_on(s, who, raw) {
            let flap = noise(v(t * 9., who as f32, 1.)) - 0.5;
            let k = q * if charge { 1. } else { 0.4 };
            blow += UP * ((1.5 + 1.2 * flap) * k);
            vel += UP * (1.2 * k);
        }
        for d in &s.damage {
            if !(d.kind == SLAM || d.kind == BLAST) || d.t < -50. { continue }
            let away = v(at.0 - d.at.0, 0., at.2 - d.at.2);
            let age = t - d.t - away.len() / 10.;
            if age < 0. || age > 1.5 { continue }
            let env = ss(0., 0.07, age) * (-age * 2.6).exp() * d.k * if d.kind == BLAST { 1.4 } else { 1. };
            let dir = flat(away);
            blow += dir * (2.6 * env);
            vel += dir * (2.2 * env);
        }
        (blow, vel)
    }

    /// Glowing eyes, and a small halo round each so that they read from far off.
    pub(super) fn power_eyes(head: &mut face::Head, col: V, q: f32, cam: V, lights: &mut Vec<Light>, sprites: &mut Vec<Sprite>) {
        let mut d = (*head.d).clone();
        d.iris = mixv(d.iris, col, sat(q * 1.6));
        d.white = mixv(d.white, col, 0.55 * q);
        d.glow = d.glow.max(6. * q);
        d.natural = false;
        head.d = Arc::new(d);
        let e = head.d.s[10];
        for side in [-1f32, 1.] {
            let p = head.world(v(side * e.0, e.1, e.2 + 0.012));
            let to = (cam - p).norm();
            let seen = sat((head.f.dot(to) - 0.15) * 2.);
            if seen <= 0. { continue }
            let p = p + to * (0.035 * head.s);
            sprites.push(Sprite { p, to: p, r: 0.0085 * head.s, c: col * (1.5 * q * seen), cover: 0. });
            lights.push(Light { p: p + to * 0.015, c: col * (0.007 * q), soft: 0., skip: 0.02, range: 0.30 * head.s, ..Light::DEF });
        }
    }

    /// The glow round the body of someone using their power, and the pebbles that lift around a charge.
    pub(super) fn power_aura(&self, s: &Shot, feet_at: V, head_at: V, col: V, q: f32, charge: bool, who: usize, t: f32, cam: V, st: &mut Stage) {
        let tall = (head_at.1 - feet_at.1).max(0.4);
        // pale and yellow colours carry far more light than blue or red: hold them back
        let q = q * even(col);
        st.f.vols.push(Vol { kind: 3, p: feet_at - UP * 0.05, r: tall * 0.42 * (0.7 + 0.3 * q), h: tall * 1.55 * (0.6 + 0.4 * q), c: col * 0.95, pw: q * if charge { 0.20 } else { 0.11 }, lean: v(0., 0., 0.), seed: 9. + who as f32 });
        let back = (head_at - cam).norm();
        st.f.lights.push(Light { p: mixv(feet_at, head_at, 0.6) + back * 0.7, c: col * (1.25 * q), soft: 0., fog: 0.018, ..Light::DEF });
        st.f.lights.push(Light { p: feet_at + UP * 0.2 - back * 0.55, c: col * (0.55 * q), soft: 0., skip: 0.02, ..Light::DEF });
        for i in 0..(46. * q) as i32 {
            let e = |j| hash(i, who as i32, 400 + j);
            let a = (t * (0.5 + 0.6 * e(1)) + e(2)).fract();
            let an = e(3) * std::f32::consts::TAU + a * 1.7;
            let r = tall * (0.20 + 0.28 * e(4));
            let p = feet_at + v(an.cos() * r, a * tall * 1.6, an.sin() * r);
            st.f.sprites.push(Sprite { p, to: p - UP * (0.008 + 0.022 * e(6)), r: 0.0025 + 0.0035 * e(5), c: col * (3. * (1. - a) * q), cover: 0. });
        }
        if !charge { return }
        let mat = st.solids.iter().find(|x| x.d(feet_at - UP * 0.03) < 0.).map(|x| x.mat);
        let Some(mat) = mat else { return };
        let started = s.power.iter().filter(|e| e.who == Some(who) && e.kind == CHARGE).map(|e| e.t * s.slow).fold(1e9, f32::min);
        for i in 0..16 {
            let h = |j| hash(i, who as i32, 500 + j);
            let an = h(1) * std::f32::consts::TAU;
            let r = 0.30 + 0.75 * h(2);
            let age = (t - started - 0.5 * h(3)).max(0.);
            let lift = q * (0.12 + 1.0 * h(4).powi(2)) * ease_out(age / 1.8) * tall * 0.75 + 0.015 * q * (t * 5. + h(5) * 6.).sin();
            let sz = 0.012 + 0.032 * h(6).powi(2);
            let p = feet_at + v(an.cos() * r, sz * 0.5 + lift, an.sin() * r);
            if (p - cam).len() < 0.5 { continue }
            let mut x = Solid::one(S::Box(v(sz, sz * 0.6, sz * 0.8), sz * 0.2), p, mat);
            x.add[0].r = turned(v(t * 90. * h(7) + 360. * h(8), t * 70. + 360. * h(9), t * 110. * h(10)));
            x.rough = sz * 0.25;
            x.fit();
            st.solids.push(x);
        }
    }

    /// The camera trembles with a charge and is shaken by the wave.
    pub(super) fn power_shake(s: &Shot, raw: f32, t: f32, st: &mut Stage) {
        let mut a = 0f32;
        for e in &s.power {
            match e.kind {
                CHARGE => a = a.max(0.0022 * e.k * ss(e.t, e.t + 0.8, raw) * ss(e.till + 0.2, e.till - 0.1, raw)),
                SLAM | BLAST => { let age = raw - e.t - 0.06; if age > 0. && age < 1.4 { a += 0.016 * e.k * (-age * 3.6).exp() } }
                _ => {}
            }
        }
        if a <= 0. { return }
        let dist = (st.f.tgt - st.f.cam).len();
        let fw = (st.f.tgt - st.f.cam).norm();
        let side = fw.cross(UP).norm();
        let off = side * ((noise(v(t * 27., 0.3, 0.)) - 0.5) * 2. * a * dist) + UP * ((noise(v(t * 31., 7.1, 0.)) - 0.5) * 2. * a * dist);
        st.f.cam = st.f.cam + off;
        st.f.tgt = st.f.tgt + off * 0.5;
    }
}
