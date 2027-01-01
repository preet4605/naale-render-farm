//! Looking over a character: each costume part is put on by itself and measured against the bare body and the other
//! parts. It finds parts that float, hide inside the body, let the body show through or go into something in a pose,
//! counts shapes and cost, and says which dots of each picture belong to which part (for the too dark / burnt out test).
//!
//! The film it is given has one shot per view, one second long, in this order (film.py build writes it):
//! front, side, back, face, then the hard poses.
use super::*;
use crate::costume::{self, Costume, Piece};
use crate::face::Head;
use crate::person::{self, Fig, Size};
use crate::solid::Solid;
use reelcore::scene::{map, Frame as Lens, Group, World};

const POSED: usize = 4;

struct Body { f: Lens, groups: Vec<Group>, heads: Vec<Head>, solids: Vec<Solid> }
impl World for Body {
    fn fr(&self) -> &Lens { &self.f }
    fn groups(&self) -> &[Group] { &self.groups }
    fn is_shell(&self, g: &Group) -> bool { person::is_shell(g) }
    fn shell(&self, g: &Group, p: V, d0: f32) -> (f32, u8) { person::shell(g, p, d0) }
    fn finish(&self, g: &Group, d: f32, p: V) -> f32 { person::finish(g, d, p) }
    fn heads(&self) -> usize { self.heads.len() }
    fn head_ball(&self, i: usize) -> (V, f32) { let h = &self.heads[i]; (h.pos, face::ball(h)) }
    fn head(&self, i: usize, p: V) -> (f32, u8) { face::head(&self.heads[i], p) }
    fn material(&self, _p: V, _n: V, _m: u8, _g: i16) -> reelcore::scene::Mat { reelcore::scene::Mat::plain(v(0.5, 0.5, 0.5), 0.8, 0.02) }
}
impl Body {
    fn d(&self, p: V) -> f32 { self.solids.iter().fold(map(self, p).0, |m, s| if s.bound(p) < m { m.min(s.d(p)) } else { m }) }
}

/// One part as it sits in one pose.
struct Worn { solids: Vec<Solid>, groups: Vec<Group>, pts: Vec<V> }
impl Worn {
    fn d(&self, p: V) -> f32 {
        let mut d = self.solids.iter().fold(1e9f32, |m, s| m.min(s.d(p)));
        for g in &self.groups { let mut x = 1e9f32; for c in &g.caps { x = smin(x, c.d(p), g.k) } d = d.min(x) }
        d
    }
}
fn slope(f: &dyn Fn(V) -> f32, p: V) -> V {
    let e = 0.002;
    v(f(p + v(e, 0., 0.)) - f(p - v(e, 0., 0.)), f(p + v(0., e, 0.)) - f(p - v(0., e, 0.)), f(p + v(0., 0., e)) - f(p - v(0., 0., e))).norm()
}
/// `n` directions spread evenly over the ball.
fn around(i: usize, n: usize) -> V { let y = 1. - 2. * (i as f32 + 0.5) / n as f32; let r = (1. - y * y).sqrt(); let a = i as f32 * 2.399963; v(a.cos() * r, y, a.sin() * r) }
/// Dots on the skin of a part, found by walking in from outside.
fn surface(w: &Worn) -> Vec<V> {
    let mut out = vec![];
    let mut walk = |from: V, to: V| {
        let dir = (to - from).norm();
        let far = (to - from).len() * 1.6;
        let mut t = 0.;
        for _ in 0..80 {
            let p = from + dir * t;
            let d = w.d(p);
            if d < 0.0008 { out.push(p); return }
            t += d.max(0.001);
            if t > far { return }
        }
    };
    for s in &w.solids {
        let r = s.r.min(0.8) * 1.15;
        // toward the middle, and toward the middle of each shape in it
        for i in 0..90 { walk(s.c + around(i, 90) * r, s.c) }
        if s.add.len() > 1 { for q in &s.add { for i in 0..24 { walk(q.at + around(i, 24) * r, q.at) } } }
    }
    for g in &w.groups { for c in &g.caps { for j in 0..4 { let m = mixv(c.a, c.b, j as f32 / 3.); for i in 0..10 { walk(m + around(i, 10) * (c.ra * 3.), m) } } } }
    out
}

fn put_on(c: &Costume, i: usize, g: &Fig, head: &Head, z: &Size) -> Worn {
    let one = costume::alone(c, i);
    let (mut solids, mut groups, mut lamps) = (vec![], vec![], vec![]);
    let mut hd = head.clone();
    costume::wear(&one, &[], 0., g, Some(&mut hd), z, 1., &mut solids, &mut groups, &mut lamps);
    let mut w = Worn { solids, groups, pts: vec![] };
    w.pts = surface(&w);
    w
}

/// The stretches that touch each other: the trunk carries upper arms and thighs; each limb carries its lower half.
fn next_to(a: usize, b: usize) -> bool {
    let (a, b) = (a.min(b), a.max(b));
    a == b || (a == 0 && (b % 4 == 1 || b % 4 == 3)) || (a % 4 == 1 && b == a + 1) || (a % 4 == 3 && b == a + 1)
}
const STRETCH: [&str; 9] = ["trunk", "right upper arm", "right forearm", "right thigh", "right shin", "left upper arm", "left forearm", "left thigh", "left shin"];
fn seg_dist(p: V, a: V, b: V) -> f32 { let e = b - a; let t = sat((p - a).dot(e) / e.dot(e).max(1e-6)); (p - a - e * t).len() }

/// The dots of `pts` that can be seen by the camera of this picture, as (x, y) in 0..1 from the top left.
fn seen(stage: &Stage, pts: &[V], most: usize) -> Vec<(f32, f32)> {
    let (f, r, u, th) = crate::mblur::lens(stage);
    let cam = stage.f.cam;
    let (w, h) = (9f32, 16f32);
    let mut out = vec![];
    let step = (pts.len() / (most * 2)).max(1);
    for p in pts.iter().step_by(step) {
        if out.len() >= most { break }
        let d = *p - cam;
        let z = d.dot(f);
        if z < 0.05 { continue }
        let (x, y) = (d.dot(r) / (z * th * w / h) * 0.5 + 0.5, 0.5 - d.dot(u) / (z * th) * 0.5);
        if !(0. ..1.).contains(&x) || !(0. ..1.).contains(&y) { continue }
        let far = d.len();
        let dir = d * (1. / far);
        // walk from just before the dot back to the camera: anything in the way hides it
        let mut t = far - 0.012;
        let mut open = true;
        for _ in 0..90 {
            let q = map(stage, cam + dir * t).0;
            if q < 0.0004 { open = false; break }
            t -= q.max(0.004);
            if t < far - 1.2 { break }
        }
        if open { out.push((x, y)) }
    }
    out
}

impl Film {
    /// Fights: a hand or foot that goes deep into the other person near the moment of a blow.
    pub(super) fn through(&self) -> Vec<(usize, String)> {
        let mut out = vec![];
        for (si, s) in self.shots.iter().enumerate() {
            for a in &s.actors {
                for m in &a.moves {
                    if m.def.kind != moves::STRIKE { continue }
                    let (Some(to), Some(limb)) = (m.target, m.def.limb) else { continue };
                    let mut deep = (-9f32, 0i32);
                    let at = s.f0 + (m.t * self.fps) as i32;
                    for fr in (at - 3).max(s.f0)..(at + 5).min(s.f1) {
                        let stage = self.stage(fr);
                        let (Some((_, g, z)), Some((_, h, y))) = (stage.figs.iter().find(|x| x.0 == a.who), stage.figs.iter().find(|x| x.0 == to)) else { continue };
                        let Kind::Person(q) = &self.cast[to].kind else { continue };
                        let mood = person::feel("calm");
                        let mut o = person::Out::default();
                        person::dress(&mut o, q, y, h, &mood, 0., v(0., 0., 0.), v(0., 0., 0.));
                        let body = Body { f: Lens::default(), groups: o.groups, heads: o.heads, solids: o.solids };
                        let d = -body.d(moves::tip(g, z, limb));
                        if d > deep.0 { deep = (d, fr - s.f0) }
                    }
                    if deep.0 > 0.06 { out.push((si, format!("the {} of {} goes {:.0} cm into {} at {:.2} s. Aim it with \"part\", or start them a little further apart", m.def.name, self.cast[a.who].name, deep.0 * 100., self.cast[to].name, deep.1 as f32 / self.fps))) }
                }
            }
        }
        out
    }
    /// What is wrong with one person's costume, and where each part is seen in each picture. As JSON.
    pub fn charcheck(&self, who: &str) -> String {
        let Some(w) = self.cast.iter().position(|c| c.name == who) else { crate::json::fail("build", &format!("there is nobody called \"{who}\" in the film")) };
        let q = match &self.cast[w].kind { Kind::Person(q) => (**q).clone(), Kind::Beast(_) => return "{\"kind\":\"creature\",\"warnings\":[],\"parts\":[],\"shapes\":0}".into() };
        let Some(c) = q.costume.clone() else { return "{\"kind\":\"person\",\"warnings\":[],\"parts\":[],\"shapes\":0}".into() };
        let mut bare = q.clone();
        bare.costume = None;
        let shots: Vec<i32> = self.shots.iter().map(|s| s.f0 + (s.f1 - s.f0) / 2).collect();
        let n = c.pieces.len();
        let mut warn: Vec<String> = vec![];
        let mut seen_at: Vec<Vec<Vec<(f32, f32)>>> = vec![vec![]; n + 1];
        let mut base_in = vec![[0f32; 9]; n];
        let mut base_hit = vec![vec![0f32; n]; n];
        let mut said = std::collections::HashSet::new();
        let mut eval = vec![0f32; n];
        let mut size_r = vec![0f32; n];
        let mood = person::feel("calm");
        for (view, &fr) in shots.iter().enumerate() {
            let stage = self.stage(fr);
            let Some((_, g, z)) = stage.figs.iter().find(|x| x.0 == w).map(|x| (x.0, x.1.clone(), x.2)) else { continue };
            let head = person::head_of(&q, &z, &g, &mood);
            let mut o = person::Out::default();
            person::dress(&mut o, &bare, &z, &g, &mood, 0., v(0., 0., 0.), v(0., 0., 0.));
            let body = Body { f: Lens::default(), groups: o.groups, heads: o.heads, solids: o.solids };
            let worn: Vec<Worn> = (0..n).map(|i| put_on(&c, i, &g, &head, &z)).collect();
            for i in 0..n { seen_at[i].push(seen(&stage, &worn[i].pts, 60)) }
            // the face and the skin of the body itself, for the light test
            let face: Vec<V> = (0..160).map(|i| around(i, 160)).filter(|d| d.dot(g.hf) > 0.55).filter_map(|d| { let mut t = 0.3; for _ in 0..60 { let p = g.head + d * t; let x = body.d(p); if x < 0.001 { return Some(p) } t -= x.max(0.002); if t < 0. { break } } None }).collect();
            seen_at[n].push(seen(&stage, &face, 60));
            let bones = costume::bones(&g, &head, &z);
            let pose = if view >= POSED { Some(self.shots[view].id.clone()) } else { None };
            if view != 0 && pose.is_none() { continue }
            // ---- each part against the others
            for i in 0..n {
                let p: &Piece = &c.pieces[i];
                let mine = costume::stretch(p);
                let pts = &worn[i].pts;
                if pts.len() < 8 { if view == 0 && said.insert((i, 0)) { warn.push(format!("part \"{}\" has no surface: it is thinner than can be drawn, or \"cut\" takes all of it away. Make \"size\" or \"thick\" bigger, or remove it", p.name)) } continue }
                let count = pts.len() as f32;
                // where the body itself is folded onto itself (hands on thighs in a squat) that is the pose, not the part
                let limb_len = |b: &costume::Bone| (b.o, b.o + b.y * b.len);
                let folded: Vec<bool> = (0..9).map(|s| { let (a0, a1) = limb_len(&bones[mine]); let (b0, b1) = limb_len(&bones[s]); (0..=8).any(|k| seg_dist(mixv(a0, a1, k as f32 / 8.), b0, b1) < (bones[mine].r + bones[s].r) * 1.5) }).collect();
                // inside other stretches of the body
                let mut inside = [0f32; 9];
                for (s, b) in bones.iter().enumerate() {
                    if next_to(mine, s) || (view != 0 && folded[s]) { continue }
                    inside[s] = pts.iter().filter(|x| seg_dist(**x, b.o, b.o + b.y * b.len) < b.r * 0.8).count() as f32 / count;
                }
                let mut hit = vec![0f32; n];
                for j in 0..n {
                    if j == i || next_to(mine, costume::stretch(&c.pieces[j])) || (view != 0 && folded[costume::stretch(&c.pieces[j])]) { continue }
                    hit[j] = pts.iter().filter(|x| worn[j].d(**x) < -0.006).count() as f32 / count;
                }
                if view == 0 {
                    base_in[i] = inside; base_hit[i] = hit;
                    for s in 0..9 { if inside[s] > 0.30 { warn.push(format!("part \"{}\" goes into the {} even standing still ({:.0}% of it). Move \"at\" outward, make it shorter with \"span\", or smaller", p.name, STRETCH[s], inside[s] * 100.)) } }
                } else {
                    let pose = pose.as_deref().unwrap_or("");
                    for s in 0..9 { if inside[s] > base_in[i][s] + 0.10 && said.insert((i, 10 + s)) { warn.push(format!("part \"{}\" goes into the {} in the \"{pose}\" pose ({:.0}% of it). Make it shorter with \"span\", or smaller, or move \"at\" to the other side", p.name, STRETCH[s], (inside[s] - base_in[i][s]) * 100.)) } }
                    for j in 0..n { if hit[j] > base_hit[i][j] + 0.10 && said.insert((i, 100 + j)) && said.insert((j, 100 + i)) { warn.push(format!("parts \"{}\" and \"{}\" cross in the \"{pose}\" pose. Make one of them smaller, or shorten its \"span\"", p.name, c.pieces[j].name)) } }
                    continue;
                }
                // ---- standing only: sunk in, shows skin, floating, cost
                let dist: Vec<f32> = pts.iter().map(|x| body.d(*x)).collect();
                let shows = dist.iter().enumerate().filter(|(k, d)| **d > -0.002 && (0..n).all(|j| j == i || worn[j].d(pts[*k]) > -0.002)).count() as f32 / count;
                if shows < 0.06 { warn.push(format!("part \"{}\" is hidden inside the body or another part (only {:.0}% of it shows). Move \"at\" outward (bigger x or z), make \"size\" bigger, or remove it", p.name, shows * 100.)) }
                else if !p.name.is_empty() {
                    // its own outer side: where the part's skin faces away from the body
                    let mut outer = 0;
                    let mut sunk = 0;
                    let bf = |x: V| body.d(x);
                    for (k, x) in pts.iter().enumerate().step_by((pts.len() / 60).max(1)) {
                        let mine_n = slope(&|y| worn[i].d(y), *x);
                        if mine_n.dot(slope(&bf, *x)) > 0.5 { outer += 1; if dist[k] < -0.006 { sunk += 1 } }
                    }
                    if outer > 8 && sunk as f32 > outer as f32 * 0.30 { warn.push(format!("part \"{}\" sinks into the body and the body shows through it ({:.0}% of its outer side). Make it thicker or bigger (\"size\", \"thick\", \"gap\"), or move it out", p.name, sunk as f32 * 100. / outer as f32)) }
                }
                // cost: how many shapes have to be measured, times how big the part is (the same on every run)
                eval[i] = worn[i].solids.iter().map(|x| (x.add.len() + x.cut.len() + x.keep.len()) as f32).sum::<f32>() + worn[i].groups.iter().map(|g| g.caps.len() as f32).sum::<f32>();
                let mid = pts.iter().fold(v(0., 0., 0.), |m, x| m + *x) * (1. / count);
                size_r[i] = pts.iter().map(|x| (*x - mid).len()).fold(0., f32::max);
            }
            if view == 0 {
                // floating: what touches the body, then what touches that, and so on
                let mut held: Vec<bool> = (0..n).map(|i| worn[i].pts.is_empty() || worn[i].pts.iter().any(|x| body.d(*x) < 0.012)).collect();
                loop {
                    let more: Vec<usize> = (0..n).filter(|&i| !held[i] && (0..n).any(|j| held[j] && !worn[j].pts.is_empty() && (worn[i].pts.iter().any(|x| worn[j].d(*x) < 0.012) || worn[j].pts.iter().any(|x| worn[i].d(*x) < 0.012)))).collect();
                    if more.is_empty() { break }
                    for i in more { held[i] = true }
                }
                for i in 0..n { if !held[i] { let gap = worn[i].pts.iter().map(|x| body.d(*x)).fold(1e9, f32::min); warn.push(format!("part \"{}\" floats {:.0} cm off the body and touches nothing. Bring \"at\" nearer the body (smaller x or z) or make it bigger", c.pieces[i].name, gap * 100.)) } }
            }
        }
        // ---- colour that gives no shape away, however it is lit
        for (i, p) in c.pieces.iter().enumerate() {
            let m = &self.mats.d[costume::mat_of(p) as usize];
            let light = |a: V| a.0 * 0.21 + a.1 * 0.72 + a.2 * 0.07;
            if light(m.a) < 0.003 && !seen_at[i].iter().all(|v| v.is_empty()) { warn.push(format!("part \"{}\" is so dark that its shape will not read, even in good light. Use a lighter colour in \"mat\" (#16161a or lighter)", p.name)) }
        }
        // ---- how heavy
        let shapes: usize = c.pieces.iter().map(|p| p.shapes).sum();
        for p in &c.pieces { if p.shapes > 9 && said.insert((usize::MAX, p.shapes)) { warn.push(format!("part \"{}\" is made of {} shapes. Keep a part to 9 or fewer: draw small details with \"lines\", \"rivets\" or a surface", p.name, p.shapes)) } }
        if n > 60 { warn.push(format!("{n} parts ({shapes} shapes) is a lot: above 60 a picture gets slow. Join small parts or turn them into \"lines\" and \"rivets\"")) }
        let cost: Vec<f32> = (0..n).map(|i| eval[i] * size_r[i] * size_r[i]).collect();
        let all: f32 = cost.iter().sum();
        if n >= 5 { for i in 0..n { if cost[i] > all * 0.30 { warn.push(format!("part \"{}\" is the slow one: about {:.0}% of the costume's drawing work (an estimate). Make it smaller, use fewer shapes in it, or drop \"soft\"", c.pieces[i].name, cost[i] * 100. / all)) } } }
        let mut names: Vec<String> = c.pieces.iter().map(|p| p.name.clone()).collect();
        names.push("face".into());
        let parts = names.iter().zip(&seen_at).map(|(n, views)| format!("{{\"name\":{},\"seen\":[{}]}}", crate::json::J::Str(n.clone()).dump(), views.iter().map(|v| format!("[{}]", v.iter().map(|p| format!("[{:.4},{:.4}]", p.0, p.1)).collect::<Vec<_>>().join(","))).collect::<Vec<_>>().join(","))).collect::<Vec<_>>().join(",");
        format!("{{\"kind\":\"person\",\"shapes\":{shapes},\"count\":{n},\"warnings\":[{}],\"parts\":[{parts}]}}", warn.iter().map(|s| crate::json::J::Str(s.clone()).dump()).collect::<Vec<_>>().join(","))
    }
}
