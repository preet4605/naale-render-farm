//! Moves and fights. A move is a file in `library/moves/`: key poses with their times (second 0 is the moment that
//! counts: contact, or the start). A shot lists who does which, when and to whom:
//! `"moves": [{"t": 1.2, "who": "a", "do": "front_kick", "to": "b", "part": "belly"}]`
//! Everything that depends on two bodies (the step in, where the blow lands, how the other one takes it) is worked
//! out once, when the film is read.
use super::*;
use std::sync::Arc;

pub const KINDS: [&str; 7] = ["strike", "guard", "dodge", "fall", "throw", "swing", "slide"];
pub(super) const STRIKE: usize = 0;
const GUARD: usize = 1;
const DODGE: usize = 2;
const FALL: usize = 3;
const THROW: usize = 4;
const SLIDE: usize = 6;
/// Even = hand, foot, knee, elbow of the right side; odd = the left one.
pub const LIMBS: [&str; 8] = ["right_hand", "left_hand", "right_foot", "left_foot", "right_knee", "left_knee", "right_elbow", "left_elbow"];
const REACT: [&str; 4] = ["auto", "none", "knockback", "knockdown"];

#[derive(Clone)]
struct K { t: f32, p: P, root: V }

/// What one move file says.
#[derive(Clone)]
pub struct Def { pub name: String, pub(super) kind: usize, pub(super) limb: Option<usize>, power: f32, part: usize, stays: bool, land: Option<f32>, grab: Option<(f32, f32)>, keys: Vec<K> }

/// One move of one person in one shot.
#[derive(Clone)]
pub struct Mv {
    pub(super) def: Arc<Def>,
    /// The second, on the body's clock, that the file counts from.
    pub t: f32,
    pub(super) target: Option<usize>, power: f32, part: usize, react: usize, style: Option<usize>,
    /// Which way to face from this move on, and the direction its "root" is measured in.
    face: Option<V>, basis: V,
    /// The step in that the blow needs, and where the hand or foot has to stop.
    step: V, mark: Option<(V, V)>,
    /// A move that holds its last pose stops holding it here.
    until: f32,
}

fn mirrored(mut p: P) -> P {
    p.hand.swap(0, 1); p.hf.swap(0, 1); p.hn.swap(0, 1); p.pole.swap(0, 1); p.curl.swap(0, 1); p.spread.swap(0, 1); p.thumb.swap(0, 1); p.foot.swap(0, 1); p.knee.swap(0, 1); p.heel.swap(0, 1);
    p.pelvis[0] = -p.pelvis[0]; p.tilt = -p.tilt; p.twist = -p.twist; p.head[1] = -p.head[1]; p.head[2] = -p.head[2];
    p
}

/// Read `library/moves/NAME.json`.
fn def(dir: &str, name: &str, path: &str, mirror: bool) -> Def {
    let j = crate::library::file(dir, "moves", name, path);
    let n = N { j: &j, path: format!("library/moves/{name}.json") };
    n.only(&["about", "kind", "stance", "limb", "part", "power", "stays", "land", "grab", "keys"]);
    let k = n.s("kind", "swing");
    let kind = n.get("kind").pick(k, &KINDS);
    let stance = n.s("stance", "guard");
    n.get("stance").pick(stance, &POSES);
    let mut limb = { let q = n.get("limb"); if q.none() { None } else { Some(q.pick(q.str(), &LIMBS)) } };
    if mirror { limb = limb.map(|l| l ^ 1) }
    if matches!(kind, STRIKE) && limb.is_none() { n.bad("a strike needs \"limb\"") }
    let part = { let q = n.s("part", "chest"); n.get("part").pick(q, &impact::PARTS) };
    let mut keys = vec![];
    for q in n.get("keys").items() {
        q.only(&["t", "name", "root", "base", "pelvis", "lean", "tilt", "twist", "curve", "head", "right", "left", "feet", "knees", "heel", "lay", "lift"]);
        if !q.has("t") { q.bad("needs \"t\": seconds, 0 = the moment that counts") }
        let (_, mut p) = pose_fields(&q, stance);
        let mut root = q.v("root", v(0., 0., 0.));
        if mirror { p = mirrored(p); root.0 = -root.0 }
        let t = q.f("t", 0.);
        if keys.last().is_some_and(|l: &K| l.t >= t) { q.get("t").bad("keys go forward in time") }
        keys.push(K { t, p, root });
    }
    if keys.len() < 2 { n.bad("needs two or more \"keys\"") }
    let grab = if n.has("grab") { let a = n.get("grab").nums(); if a.len() != 2 { n.get("grab").bad("[from, till] in seconds") } Some((a[0], a[1])) } else { None };
    Def { name: name.to_string(), kind, limb, power: n.f("power", 0.6), part, stays: n.b("stays", false), land: if n.has("land") { Some(n.f("land", 0.)) } else { None }, grab, keys }
}

impl Mv {
    fn first(&self) -> f32 { self.def.keys[0].t }
    fn last(&self) -> f32 { self.def.keys.last().unwrap().t }
    /// The keys on both sides of `tau` and how far between them. A blow arrives fast; everything else eases.
    fn at(&self, tau: f32) -> (&K, &K, f32) {
        let k = &self.def.keys;
        let i = k.iter().rposition(|x| x.t <= tau).unwrap_or(0);
        let (a, b) = (&k[i], &k[(i + 1).min(k.len() - 1)]);
        if b.t <= a.t { return (a, b, 1.) }
        let u = sat((tau - a.t) / (b.t - a.t));
        let blow = matches!(self.def.kind, STRIKE) && b.t.abs() < 1e-3;
        (a, b, if blow { u * u * (2. - u) } else { u * u * (3. - 2. * u) })
    }
    /// How much of the pose this move has taken over at `t`.
    fn weight(&self, t: f32) -> f32 {
        if t >= self.until || self.def.kind == SLIDE { return 0. }
        let tau = t - self.t;
        ss(self.first() - 0.16, self.first(), tau) * if self.def.stays { 1. } else { ss(self.last() + 0.24, self.last(), tau) }
    }
    /// How far the move has carried the body by `t`, in body heights of its own directions, and the step in.
    fn carried(&self, t: f32, tall: f32) -> V {
        let tau = t - self.t;
        let (a, b, u) = self.at(tau);
        // a move that starts in the air is there from the start; all others start where the body already is
        let r = if tau < self.first() && self.def.keys[0].root.1 <= 0. { v(0., 0., 0.) } else { mixv(a.root, b.root, u) };
        let f = self.basis;
        let side = f.cross(UP).norm();
        let step = self.step * ss(self.first(), if self.def.kind == THROW { self.def.grab.map_or(-0.3, |g| g.0) } else { -0.05 }, tau);
        (side * r.0 + UP * r.1 + f * r.2) * tall + step
    }
}

/// The poses of the moves under way at `t`, on top of `p`. Returns how much of the body they hold.
pub fn pose_in(moves: &[Mv], p: &mut P, t: f32) -> f32 {
    let mut most = 0f32;
    for m in moves {
        let w = m.weight(t);
        if w <= 0. { continue }
        let (a, b, u) = m.at(t - m.t);
        let q = P::mix(&a.p, &b.p, u);
        *p = P::mix(p, &q, w);
        most = most.max(w);
    }
    most
}
/// Where the moves so far have taken the body.
pub fn carried(moves: &[Mv], t: f32, tall: f32) -> V { moves.iter().fold(v(0., 0., 0.), |o, m| o + m.carried(t, tall)) }
/// Which way the body faces: each move with a direction turns it, and it stays so until the next.
pub fn facing(moves: &[Mv], mut f: V, t: f32) -> V {
    for m in moves { if let Some(d) = m.face { let from = m.t + m.first(); let w = ss(from - 0.22, from + 0.02, t); if w > 0. { f = turn_to(f, d, w) } } }
    f
}
/// How high off the ground the moves have the body, as a part of its height.
pub fn airborne(moves: &[Mv], t: f32) -> f32 { moves.iter().map(|m| if m.def.kind == SLIDE { 0. } else { let (a, b, u) = m.at(t - m.t); mix(a.root.1, b.root.1, u).max(0.) * if t >= m.t + m.first() - 0.16 && t <= m.t + m.last() { 1. } else { 0. } }).fold(0., f32::max) }
/// Is the body going down, flying or getting up at `t`? Its feet may then skid.
pub fn falling(moves: &[Mv], t: f32) -> bool { moves.iter().any(|m| m.def.kind == FALL && t >= m.t + m.first() && t <= m.t + m.last()) }
/// The hand or foot a strike is holding on its mark: (limb, point, direction, strength).
pub fn marks(moves: &[Mv], t: f32) -> Option<(usize, V, V, f32)> {
    moves.iter().rev().find_map(|m| {
        let ((point, dir), limb) = (m.mark?, m.def.limb?);
        let tau = t - m.t;
        let before = m.def.keys.iter().rfind(|k| k.t < -1e-3).map_or(-0.12, |k| k.t);
        let w = ss(before, -0.005, tau) * ss(0.20, 0.03, tau);
        if w > 0.001 { Some((limb, point, dir, w)) } else { None }
    })
}
/// Who this body is taking hold of, and how firmly.
pub fn grabs(moves: &[Mv], t: f32) -> Option<(usize, f32)> {
    moves.iter().find_map(|m| { let (a, b) = m.def.grab?; let tau = t - m.t; let w = ss(a - 0.14, a, tau) * ss(b + 0.10, b, tau); if w > 0.001 { m.target.map(|o| (o, w)) } else { None } })
}
/// The tip of a limb: what does the hitting.
pub fn tip(g: &Fig, z: &Size, limb: usize) -> V {
    let i = limb & 1;
    match limb / 2 { 0 => g.hands[i].pos + g.hands[i].f * (0.062 * z.hand), 1 => g.feet[i] + g.footf[i] * (0.060 * z.k) + UP * (0.030 * z.k), 2 => g.knee[i], _ => g.el[i] }
}

/// The list under a shot's "moves" key, added to the people in the shot.
pub(super) fn read(q: &N, cast: &[Cast], actors: &mut [Actor], fps: f32, slow: f32, len: f32, dir: &str) {
    for x in q.get("moves").items() {
        x.only(&["t", "who", "do", "to", "part", "power", "side", "react", "style"]);
        let all: Vec<&str> = cast.iter().map(|c| c.name.as_str()).collect();
        let person = |k: &str| { let n = x.get(k); let w = n.pick(n.str(), &all); if !matches!(cast[w].kind, Kind::Person(_)) { n.bad("only people can do moves") } if !actors.iter().any(|a| a.who == w) { n.bad("this one is not in the shot") } w };
        if !x.has("t") || !x.has("who") || !x.has("do") { x.bad("a move needs \"t\", \"who\" and \"do\"") }
        let who = person("who");
        let to = if x.has("to") { Some(person("to")) } else { None };
        if to == Some(who) { x.bad("\"who\" and \"to\" must be two different people") }
        let t = x.f("t", 0.);
        if !(-5. ..len).contains(&t) { x.get("t").bad(&format!("outside this shot of {len} s (it may start up to 5 s before it)")) }
        let side = { let s = x.s("side", "as written"); x.get("side").pick(s, &["as written", "left", "right"]) };
        let name = x.s("do", "");
        let mut d = def(dir, name, &x.get("do").path, false);
        // "side" says which hand or foot does it; the file is mirrored if it uses the other one
        if let Some(l) = d.limb { if side != 0 && (l & 1 == 1) != (side == 1) { d = def(dir, name, &x.get("do").path, true) } } else if side == 1 { d = def(dir, name, &x.get("do").path, true) }
        if to.is_some() && !matches!(d.kind, STRIKE | THROW) { x.get("to").bad("only a blow or a throw is aimed at someone") }
        if d.kind == THROW && to.is_none() { x.bad("a throw needs \"to\"") }
        let power = x.f("power", d.power);
        if !(0. ..=1.).contains(&power) { x.get("power").bad("0 to 1") }
        let part = if x.has("part") { let p = x.s("part", ""); x.get("part").pick(p, &impact::PARTS) } else { d.part };
        let react = { let r = x.s("react", "auto"); x.get("react").pick(r, &REACT) };
        let style = if x.has("style") { let s = x.s("style", ""); Some(x.get("style").pick(s, &impact::STYLES)) } else { None };
        let tc = (t * fps).round() / fps * slow;
        let a = actors.iter_mut().find(|a| a.who == who).unwrap();
        a.moves.push(Mv { def: Arc::new(d), t: tc, target: to, power, part, react, style, face: None, basis: v(0., 0., 1.), step: v(0., 0., 0.), mark: None, until: f32::MAX });
        a.moves.sort_by(|p, q| p.t.total_cmp(&q.t));
    }
}

/// A move that holds its last pose lets go when the next one of that body has taken over.
fn let_go(moves: &mut [Mv]) {
    for i in 0..moves.len() {
        if !moves[i].def.stays { continue }
        moves[i].until = moves[i + 1..].iter().find(|m| m.def.kind != SLIDE).map_or(f32::MAX, |m| m.t + m.first());
    }
}

impl Film {
    /// A body with its moves, as it stands at `t`.
    fn posed(&self, s: &Shot, ai: usize, t: f32) -> Option<(Fig, Size)> {
        let a = &s.actors[ai];
        let Kind::Person(q) = self.shown(a, t) else { return None };
        let b = self.body(s, a, q, t, None, 0.);
        let mut ov = b.ov;
        for j in 0..2 { if b.arm[j].is_some() { ov.hands[j] = b.arm[j] } }
        Some((figure(q, &b.z, &b.p, b.o, b.f, &ov), b.z))
    }
    /// Work out every blow, throw and fall of the film, in the order they happen.
    pub(super) fn solve_moves(&mut self) {
        let dir = self.mats.dir.clone();
        for si in 0..self.shots.len() {
            if !self.shots[si].fight { continue }
            let mut all: Vec<(f32, usize, usize)> = self.shots[si].actors.iter().flat_map(|a| a.moves.iter().map(|m| (m.t, a.who, 0))).collect();
            all.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            all.dedup();
            let mut done: Vec<(usize, f32, String)> = vec![];
            for (t, who, _) in all {
                let Some(ai) = self.shots[si].actors.iter().position(|a| a.who == who) else { continue };
                let Some(mi) = self.shots[si].actors[ai].moves.iter().position(|m| m.t == t && !done.iter().any(|d| d.0 == who && d.1 == t && d.2 == m.def.name)) else { continue };
                done.push((who, t, self.shots[si].actors[ai].moves[mi].def.name.clone()));
                self.solve_one(si, ai, mi, &dir);
            }
            self.land(si);
        }
    }
    fn solve_one(&mut self, si: usize, ai: usize, mi: usize, dir_: &str) {
        let m = self.shots[si].actors[ai].moves[mi].clone();
        if !matches!(m.def.kind, STRIKE | THROW) || m.target.is_none() {
            // a move with no one to aim at is measured the way the body faces when it starts
            if m.face.is_none() { let f = self.ground(&self.shots[si], &self.shots[si].actors[ai], m.t + m.first() - 0.3).1; self.shots[si].actors[ai].moves[mi].basis = f }
            return;
        }
        let b = m.target.unwrap();
        let Some(bi) = self.shots[si].actors.iter().position(|a| a.who == b) else { return };
        let tc = m.t;
        let who = self.cast[self.shots[si].actors[ai].who].name.clone();
        let other = self.cast[b].name.clone();
        let flat = |a: V| { let d = v(a.0, 0., a.2); if d.len() < 1e-4 { v(0., 0., 1.) } else { d.norm() } };
        // the blow is aimed at where the other one would be without getting out of the way
        let mine = |x: &Mv| (x.t - tc).abs() < 0.35;
        let dodges: Vec<Mv> = self.shots[si].actors[bi].moves.iter().filter(|x| x.def.kind == DODGE && mine(x)).cloned().collect();
        self.shots[si].actors[bi].moves.retain(|x| !(x.def.kind == DODGE && mine(x)));
        let guarded = self.shots[si].actors[bi].moves.iter().any(|x| x.def.kind == GUARD && mine(x));
        let put_back = |f: &mut Film| { let a = &mut f.shots[si].actors[bi]; a.moves.extend(dodges.iter().cloned()); a.moves.sort_by(|p, q| p.t.total_cmp(&q.t)); };
        let (Some((ga, _)), Some((gb, zb))) = (self.posed(&self.shots[si], ai, tc), self.posed(&self.shots[si], bi, tc)) else { put_back(self); return };
        let aim = flat(gb.chest - ga.pelvis);
        { let x = &mut self.shots[si].actors[ai].moves[mi]; x.face = Some(aim); x.basis = aim; }
        let at = |f: &Film, t: f32| f.posed(&f.shots[si], ai, t).unwrap();
        if m.def.kind == THROW {
            // close enough that both hands close on the clothes
            let g = m.def.grab.map_or(-0.4, |g| g.0);
            let (gn, za) = at(self, tc + g);
            let (gv, _) = self.posed(&self.shots[si], bi, tc + g).unwrap();
            let gap = flat_len(gv.chest - gn.pelvis);
            let want = 0.70 * (za.ua + za.fa) + 0.13 * zb.k;
            self.shots[si].actors[ai].moves[mi].step = aim * (gap - want);
            self.react(si, bi, "thrown", tc, -aim, dir_);
            self.shots[si].actors[bi].moves.iter_mut().filter(|x| x.t == tc && x.def.name == "thrown").for_each(|x| x.basis = -aim);
            put_back(self);
            if gap - want > 1.0 { self.move_notes.push((si, format!("{who} has to slide {:.1} m to take hold of {other}. Stand them closer, or walk in first", gap - want))) }
            return;
        }
        let limb = m.def.limb.unwrap_or(0);
        let before = m.def.keys.iter().rfind(|k| k.t < -1e-3).map_or(-0.12, |k| k.t);
        let (g0, z) = at(self, tc + before);
        let (g1, _) = at(self, tc);
        let travel = tip(&g1, &z, limb) - tip(&g0, &z, limb);
        let mut way = (if travel.len() > 0.03 { travel.norm() * 0.7 } else { v(0., 0., 0.) } + aim * 0.6).norm();
        way = v(way.0, way.1.clamp(-0.5, 0.7), way.2).norm();
        // a blow on a raised guard lands on the forearm
        let part = if guarded { impact::PARTS.iter().position(|p| *p == "forearm").unwrap() } else { m.part };
        let power = if guarded { m.power * 0.4 } else { m.power };
        let mut hit = impact::Impact::made(tc, self.fps, Some(who_index(&self.shots[si], ai)), Some(b), None, part, power);
        hit.set_dir(way);
        let found = self.contact(&self.shots[si], &hit);
        // step in until the limb ends on the surface
        let want = found.point - way * (0.015 * z.k);
        let mut step = v(0., 0., 0.);
        for _ in 0..3 {
            let (g, _) = at(self, tc);
            let d = want - tip(&g, &z, limb);
            step += v(d.0, 0., d.2);
            self.shots[si].actors[ai].moves[mi].step = step;
        }
        self.shots[si].actors[ai].moves[mi].mark = Some((found.point, way));
        let (g, _) = at(self, tc);
        let short = (tip(&g, &z, limb) - found.point).len();
        let secs = tc / self.shots[si].slow;
        if !found.met { self.move_notes.push((si, format!("the {} of {who} at {secs:.2} s misses: nothing of {other} is met on the way to the {}. Try another \"part\"", m.def.name, impact::PARTS[part]))) }
        else if short > 0.17 && dodges.is_empty() { self.move_notes.push((si, format!("the {} of {who} at {secs:.2} s ends {:.0} cm from the {} of {other}: that part is out of its reach. Aim at another \"part\" or use another move", m.def.name, short * 100., impact::PARTS[part]))) }
        if step.len() > 1.0 { self.move_notes.push((si, format!("{who} has to slide {:.1} m for the {} at {secs:.2} s. Stand them closer, or walk in first", step.len(), m.def.name))) }
        if dodges.is_empty() {
            let away = flat(way);
            let front = -away.dot(gb.f);
            let down = m.react == 3 || m.react == 0 && power >= 0.9;
            let back = m.react == 2 || m.react == 0 && power >= 0.75;
            let mut bend = m.react != 1;
            if guarded { self.react(si, bi, "blocked", tc, -away, dir_); bend = false }
            else if down { if front > -0.3 { self.react(si, bi, "knockdown", tc, -away, dir_) } else { self.react(si, bi, "knockdown_front", tc, away, dir_) } bend = false }
            else if back { self.react(si, bi, "knockback", tc, if front > -0.3 { -away } else { away }, dir_); bend = false }
            hit.finish(found, bend, m.style);
            let s = &mut self.shots[si];
            s.hits.push(hit);
            s.hits.sort_by(|a, b| a.t.total_cmp(&b.t));
        }
        put_back(self);
    }
    /// Add the move by which someone takes a blow; they face `face` while they do.
    pub(super) fn react(&mut self, si: usize, bi: usize, name: &str, t: f32, face: V, dir_: &str) {
        let d = def(dir_, name, "film.moves", false);
        let a = &mut self.shots[si].actors[bi];
        let face = v(face.0, 0., face.2).norm();
        let turns = d.kind != SLIDE;
        a.moves.push(Mv { def: Arc::new(d), t, target: None, power: 0., part: 0, react: 0, style: None, face: if turns { Some(face) } else { None }, basis: face, step: v(0., 0., 0.), mark: None, until: f32::MAX });
        a.moves.sort_by(|p, q| p.t.total_cmp(&q.t));
        let_go(&mut a.moves);
    }
    /// Dust where bodies come down.
    fn land(&mut self, si: usize) {
        for a in &mut self.shots[si].actors { let_go(&mut a.moves) }
        let mut hits = vec![];
        let s = &self.shots[si];
        for (ai, a) in s.actors.iter().enumerate() {
            for m in &a.moves {
                let Some(at) = m.def.land else { continue };
                let t = m.t + at;
                let frame = (t / s.slow * self.fps).round() as i32;
                if frame >= s.f1 - s.f0 || frame < 3 { continue }
                let Some((g, _)) = self.posed(s, ai, t) else { continue };
                let p = v(g.pelvis.0, g.o.1 + 0.02, g.pelvis.2);
                let mut h = impact::Impact::made(t / s.slow, self.fps, None, None, Some(p), 12, 0.55);
                h.dust_only(self.contact(s, &h));
                hits.push(h);
            }
        }
        let s = &mut self.shots[si];
        s.hits.extend(hits);
        s.hits.sort_by(|a, b| a.t.total_cmp(&b.t));
    }
}
fn who_index(s: &Shot, ai: usize) -> usize { s.actors[ai].who }
fn flat_len(a: V) -> f32 { v(a.0, 0., a.2).len() }
