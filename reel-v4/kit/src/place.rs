//! Places: ready-made things, and skies with the light that belongs to them.
use crate::json::*;
use crate::mats::*;
use crate::solid::*;
use reelcore::{m::*, scene::*};

/// A lamp that belongs to a thing. `kind`: 0 steady, 1 flame, 2 faulty tube.
#[derive(Clone, Copy, Debug)]
pub struct Lamp { pub p: V, pub c: V, pub pw: f32, pub kind: u8, pub fog: f32, pub skip: f32, pub at: Option<(V, f32, f32)>, pub soft: f32 }
/// A built thing in its own space, ready to be put anywhere.
#[derive(Clone, Default)]
pub struct Thing { pub solids: Vec<Solid>, pub groups: Vec<Group>, pub lamps: Vec<Lamp>, pub flames: Vec<(V, f32)>,
    /// where steam rises from
    pub steam: Vec<V>, /// what the film calls each thing, its middle and half size: only for asking what is on screen
    pub marks: Vec<(String, V, V)> }
impl Thing {
    pub fn place(&mut self, k: f32, rot: &[V; 3], at: V) {
        for s in &mut self.solids { s.place(k, rot, at) }
        for g in &mut self.groups {
            let caps = g.caps.iter().map(|q| c(out_of(rot, q.a * k) + at, out_of(rot, q.b * k) + at, q.ra * k, q.rb * k)).collect();
            *g = Group { boxy: g.boxy, ..Group::new(caps, g.k * k, g.mat, g.disp) };
        }
        for l in &mut self.lamps { l.p = out_of(rot, l.p * k) + at; if let Some(q) = &mut l.at { q.0 = out_of(rot, q.0) } }
        for f in &mut self.flames { f.0 = out_of(rot, f.0 * k) + at; f.1 *= k }
        for q in &mut self.steam { *q = out_of(rot, *q * k) + at }
        for m in &mut self.marks { m.1 = out_of(rot, m.1 * k) + at; let w = m.2 .0.max(m.2 .2) * k; m.2 = v(w, m.2 .1 * k, w) }
    }
    pub fn add(&mut self, mut t: Thing) { self.solids.append(&mut t.solids); self.groups.append(&mut t.groups); self.lamps.append(&mut t.lamps); self.flames.append(&mut t.flames); self.steam.append(&mut t.steam); self.marks.append(&mut t.marks) }
    /// Gives everything built so far one name and one box.
    pub fn name_it(&mut self, name: String) {
        let (mut lo, mut hi) = (v(1e9, 1e9, 1e9), v(-1e9, -1e9, -1e9));
        for (c, r) in self.solids.iter().filter(|s| !s.endless()).map(|s| (s.c, s.r * 0.75)).chain(self.groups.iter().map(|g| (g.c, g.r * 0.75))) {
            lo = v(lo.0.min(c.0 - r), lo.1.min(c.1 - r), lo.2.min(c.2 - r));
            hi = v(hi.0.max(c.0 + r), hi.1.max(c.1 + r), hi.2.max(c.2 + r));
        }
        self.marks = if lo.0 > hi.0 { vec![] } else { vec![(name, (lo + hi) * 0.5, (hi - lo) * 0.5)] };
    }
}
pub const THINGS: [&str; 67] = ["onlooker", "box", "ball", "cylinder", "cone", "egg", "ring", "rod", "roof", "pot", "room", "wall", "house", "hut", "building", "door", "window", "fence", "well", "lamp_post", "tree", "pine", "palm", "dead_tree", "bush", "rock", "table", "chair", "stool", "bed", "charpai", "shelf", "sofa", "tv", "sign", "lantern", "bulb", "diya", "candle", "car", "auto", "boat", "stairs", "crate", "barrel", "books", "cup", "phone", "laptop", "clock", "gate", "pillar", "bench", "cart", "mountain", "tower", "tube", "campfire", "curtain", "rug", "picture", "gift", "coin", "timber_house", "plinth", "planet", "bowl"];
const WARM: V = v(1., 0.60, 0.29);
fn fl(k: f32) -> impl Fn(f32, f32, f32) -> V { move |x, y, z| v(x * k, y * k, z * k) }

/// Builds one thing from its description. `n`: the film file's entry.
pub fn thing(n: &N, ms: &mut Mats) -> Thing {
    let kind = n.s("kind", "box");
    n.get("kind").pick(kind, &THINGS);
    let mut t = Thing::default();
    let sz = |w: f32, h: f32, d: f32| { let q = n.get("size"); if q.none() { v(w, h, d) } else { match q.j { J::Num(x) => v(*x as f32, *x as f32, *x as f32), _ => { let a = q.nums(); if a.len() != 3 { q.bad("size is [width, height, depth] in metres, or one number") } v(a[0], a[1], a[2]) } } } };
    let r = n.f("round", 0.01);
    let mut mat = |k: &str, w: &str| { let q = n.get(k); if q.none() { let mut it = w.splitn(2, ' '); let kd = it.next().unwrap(); match it.next() { Some(c) => ms.quick(kd, c), None => { let d = ms.def(kd, None, None); ms.add(d) } } } else { ms.read(&q, w.split(' ').next().unwrap()) } };
    let on = n.b("on", !matches!(kind, "car" | "auto"));
    let bx_ = |hw: f32, hh: f32, hd: f32, r: f32| S::Box(v(hw, hh, hd), r);
    macro_rules! one { ($s:expr, $a:expr, $m:expr) => { t.solids.push(Solid::one($s, $a, $m)) } }
    macro_rules! many { ($m:expr; $($s:expr, $a:expr);+ $(;)?) => { t.solids.push(Solid::new(vec![$(Prim::new($s, $a)),+], $m)) } }
    match kind {
        "box" => { let s = sz(0.5, 0.5, 0.5) * 0.5; let m = mat("mat", "plain"); one!(S::Box(s, r.min(s.0.min(s.1).min(s.2) * 0.95)), v(0., s.1, 0.), m) }
        "ball" => { let s = sz(0.5, 0.5, 0.5) * 0.5; let m = mat("mat", "plain"); one!(S::Ball(s.0), v(0., s.0, 0.), m) }
        "egg" => { let s = sz(0.4, 0.5, 0.4) * 0.5; let m = mat("mat", "plain"); one!(S::Egg(s), v(0., s.1, 0.), m) }
        "cylinder" => { let s = sz(0.4, 0.6, 0.4) * 0.5; let m = mat("mat", "plain"); one!(S::Cyl(s.0, s.1, r.min(s.0 * 0.9).min(s.1 * 0.9)), v(0., s.1, 0.), m) }
        "cone" => { let s = sz(0.5, 0.8, 0.5) * 0.5; let m = mat("mat", "plain"); one!(S::Cone(s.0, n.f("tip", 0.01), s.1), v(0., s.1, 0.), m) }
        "ring" => { let s = sz(0.5, 0.06, 0.5) * 0.5; let m = mat("mat", "plain"); one!(S::Ring(s.0 - s.1, s.1), v(0., s.1, 0.), m) }
        "rod" => { let to = n.v("to", v(0., 1., 0.)); let k = n.f("thick", 0.04) * 0.5; let m = mat("mat", "plain"); one!(S::Rod(to, k, n.f("tip", k * 2.) * if n.has("tip") { 1. } else { 0.5 }), v(0., 0., 0.), m) }
        "roof" => { let s = sz(3., 1.2, 3.); let m = mat("mat", "tiles rust"); one!(S::Gable(s.0 * 0.5, s.1, s.2 * 0.5), v(0., 0., 0.), m) }
        "pot" => { let s = sz(0.36, 0.40, 0.36) * 0.5; let m = mat("mat", "plain rust"); one!(S::Pot(s.0, s.1, 0.012), v(0., s.1, 0.), m) }
        "room" => {
            // floor at 0, centre of the floor at the origin; the front (+z) is open unless "front" is true
            let s = sz(4.4, 2.8, 4.4);
            let (w, f, ce) = (mat("wall", "plaster cream"), mat("floor", "planks"), mat("ceiling", "plaster white"));
            let (hw, hd, e) = (s.0 * 0.5, s.2 * 0.5, 0.08);
            one!(bx_(hw + e * 2., e, hd + e * 2., 0.), v(0., -e, 0.), f);
            if n.b("ceiling_on", true) { one!(bx_(hw + e * 2., e, hd + e * 2., 0.), v(0., s.1 + e, 0.), ce) }
            let holes = |x: &str| -> Vec<(f32, f32, f32, f32)> { n.get("holes").items().iter().filter(|q| q.s("side", "back") == x).map(|q| { q.only(&["side", "at", "size", "up"]); let z = q.get("size").nums(); if z.len() != 2 { q.bad("a hole needs size [width, height]") } (q.f("at", 0.), q.f("up", 0.), z[0], z[1]) }).collect() };
            for (x, at, half, along) in [("back", v(0., s.1 * 0.5, -hd - e), v(hw + e * 2., s.1 * 0.5, e), v(1., 0., 0.)), ("left", v(-hw - e, s.1 * 0.5, 0.), v(e, s.1 * 0.5, hd), v(0., 0., 1.)), ("right", v(hw + e, s.1 * 0.5, 0.), v(e, s.1 * 0.5, hd), v(0., 0., 1.)), ("front", v(0., s.1 * 0.5, hd + e), v(hw + e * 2., s.1 * 0.5, e), v(1., 0., 0.))] {
                if x == "front" && !n.b("front", false) { continue }
                if n.get("open").items().iter().any(|q| q.str() == x) { continue }
                let mut q = Solid::one(S::Box(half, 0.), at, w);
                for (a, up, hw_, hh) in holes(x) { let hs = if along.0 > 0. { v(hw_ * 0.5, hh * 0.5 + 0.001, 0.5) } else { v(0.5, hh * 0.5 + 0.001, hw_ * 0.5) }; q.cut.push(Prim::new(S::Box(hs, 0.), v(at.0 * (1. - along.0) + a * along.0, up + hh * 0.5, at.2 * (1. - along.2) + a * along.2))) }
                t.solids.push(q);
            }
            if n.b("skirting", true) { let sk = mat("trim", "wood brown"); for (a, h) in [(v(0., 0.05, -hd + 0.01), v(hw, 0.05, 0.012)), (v(-hw + 0.01, 0.05, 0.), v(0.012, 0.05, hd)), (v(hw - 0.01, 0.05, 0.), v(0.012, 0.05, hd))] { if n.has("holes") { continue } one!(S::Box(h, 0.004), a, sk) } }
        }
        "wall" => { let s = sz(4., 2.6, 0.2) * 0.5; let m = mat("mat", "brick"); let mut q = Solid::one(S::Box(s, 0.005), v(0., s.1, 0.), m); for h in n.get("holes").items() { h.only(&["at", "size", "up"]); let z = h.get("size").nums(); if z.len() != 2 { h.bad("a hole needs size [width, height]") } q.cut.push(Prim::new(S::Box(v(z[0] * 0.5, z[1] * 0.5 + 0.001, 1.), 0.), v(h.f("at", 0.), h.f("up", 0.) + z[1] * 0.5, 0.))) } t.solids.push(q) }
        "house" => {
            let s = sz(5., 3., 4.);
            let (w, rf, wd) = (mat("wall", "plaster"), mat("roof", "tiles rust"), mat("trim", "wood brown"));
            let hs = s * 0.5;
            let dark = ms.quick("plain", "#0b0c10");
            let gl = { let mut d = ms.def("glow", color_word("#ffc47a"), None); d.glow = if n.b("lit", false) { 2.2 } else { 0.02 }; ms.add(d) };
            t.solids.push(Solid::one(S::Box(hs, 0.02), v(0., hs.1, 0.), w).cut(bx_(0.48, 1.05, 0.12, 0.), v(-s.0 * 0.18, 1.05, hs.2)).cut(bx_(0.45, 0.42, 0.10, 0.), v(s.0 * 0.22, 1.55, hs.2)));
            one!(S::Gable(hs.0 + 0.45, s.1 * 0.42, hs.2 + 0.4), v(0., s.1, 0.), rf);
            one!(bx_(0.46, 1.02, 0.03, 0.01), v(-s.0 * 0.18, 1.02, hs.2 - 0.09), wd);
            one!(bx_(0.44, 0.41, 0.01, 0.), v(s.0 * 0.22, 1.55, hs.2 - 0.09), gl);
            many!(wd; bx_(0.50, 0.03, 0.05, 0.005), v(s.0 * 0.22, 1.11, hs.2 + 0.01); bx_(0.50, 0.03, 0.05, 0.005), v(s.0 * 0.22, 1.99, hs.2 + 0.01); bx_(0.02, 0.42, 0.03, 0.005), v(s.0 * 0.22, 1.55, hs.2 - 0.04); bx_(0.45, 0.02, 0.03, 0.005), v(s.0 * 0.22, 1.55, hs.2 - 0.04));
            for x in [-1f32, 1.] { one!(bx_(0.012, 0.35, 0.35, 0.), v(x * hs.0, 1.6, 0.), if n.b("lit", false) { gl } else { dark }) }
            if n.b("lit", false) { t.lamps.push(Lamp { p: v(s.0 * 0.22, 1.5, hs.2 + 0.5), c: WARM, pw: 0.9, kind: 0, fog: 0.004, skip: 0.6, at: None, soft: 0. }) }
        }
        "timber_house" => {
            // old village house: pale plaster, dark beams, a steep roof, warm windows
            let s = sz(4., 2.6, 3.);
            let (w, rf, wd) = (mat("wall", "plaster #b9ab90"), mat("roof", "thatch #5d4f3a"), mat("trim", "wood #2e2018"));
            let hs = s * 0.5;
            let gl = { let mut d = ms.def("glow", color_word("#ff9c3c"), None); d.glow = if n.b("lit", true) { 2.6 } else { 0.02 }; ms.add(d) };
            one!(bx_(hs.0, hs.1, hs.2, 0.02), v(0., hs.1, 0.), w);
            one!(S::Gable(hs.0 + 0.30, s.1 * 0.75, hs.2 + 0.35), v(0., s.1, 0.), rf);
            let f = hs.2 + 0.01;
            let mut beams = vec![Prim::new(bx_(hs.0 + 0.02, 0.06, 0.03, 0.01), v(0., s.1 - 0.05, f)), Prim::new(bx_(hs.0 + 0.02, 0.05, 0.03, 0.01), v(0., s.1 * 0.52, f)), Prim::new(bx_(hs.0 + 0.04, 0.10, 0.05, 0.01), v(0., 0.10, f))];
            for i in 0..5 { beams.push(Prim::new(bx_(0.055, hs.1, 0.03, 0.01), v(-hs.0 + s.0 * i as f32 / 4., hs.1, f))) }
            for (x, up) in [(-0.375f32, 1f32), (0.125, -1.)] { beams.push(Prim::new(S::Rod(v(s.0 * 0.25 * up * 0.9, s.1 * 0.42, 0.), 0.04, 0.04), v(s.0 * x - s.0 * 0.11 * up, s.1 * 0.04, f))) }
            t.solids.push(Solid::new(beams, wd));
            for x in [-0.375f32, 0.125] { one!(bx_(s.0 * 0.065, s.1 * 0.10, 0.02, 0.004), v(s.0 * x, s.1 * 0.74, f), gl) }
            one!(bx_(s.0 * 0.07, s.1 * 0.19, 0.02, 0.01), v(s.0 * 0.375, s.1 * 0.20, f + 0.01), wd);
            one!(bx_(0.16, 0.45, 0.16, 0.02), v(hs.0 * 0.55, s.1 + s.1 * 0.55, -0.2), w);
            if n.b("lit", true) { t.lamps.push(Lamp { p: v(s.0 * 0.125, s.1 * 0.74, f + 0.3), c: WARM, pw: 0.35, kind: 0, fog: 0.006, skip: 0.3, at: None, soft: 0. }) }
        }
        "plinth" => {
            // a round carved stone seat; its top is "size" height above the floor
            let s = sz(1.1, 0.42, 1.1);
            let m = mat("mat", "concrete #aaa496");
            let (r_, h) = (s.0 * 0.5, s.1);
            many!(m; S::Cyl(r_ * 1.08, h * 0.11, 0.025), v(0., h * 0.11, 0.); S::Cyl(r_ * 0.90, h * 0.36, 0.015), v(0., h * 0.50, 0.); S::Cyl(r_, h * 0.14, 0.04), v(0., h * 0.86, 0.));
            // carved bosses round the drum
            for i in 0..12 { let a = i as f32 * 0.5236; one!(S::Ball(h * 0.115), v(a.cos() * r_ * 0.875, h * 0.47, a.sin() * r_ * 0.875), m) }
        }
        "planet" => {
            let s = sz(6., 6., 6.).0 * 0.5;
            let m = mat("mat", "earth");
            one!(S::Ball(s), v(0., 0., 0.), m)
        }
        "hut" => {
            let s = sz(3.6, 2.1, 3.6);
            let (w, rf, wd) = (mat("wall", "mud"), mat("roof", "thatch"), mat("trim", "wood brown"));
            t.solids.push(Solid::one(S::Cyl(s.0 * 0.5, s.1 * 0.5, 0.05), v(0., s.1 * 0.5, 0.), w).cut(bx_(0.42, 0.92, 0.6, 0.), v(0., 0.92, s.0 * 0.5)).cut(S::Cyl(s.0 * 0.5 - 0.16, s.1 * 0.5 - 0.02, 0.), v(0., s.1 * 0.5, 0.)));
            one!(S::Cone(s.0 * 0.70, 0.05, s.1 * 0.40), v(0., s.1 * 1.34, 0.), rf);
            many!(wd; bx_(0.04, 0.95, 0.05, 0.01), v(-0.45, 0.95, s.0 * 0.485); bx_(0.04, 0.95, 0.05, 0.01), v(0.45, 0.95, s.0 * 0.485); bx_(0.50, 0.04, 0.05, 0.01), v(0., 1.88, s.0 * 0.485));
            if n.b("lit", false) { t.lamps.push(Lamp { p: v(0., 1.2, 0.), c: WARM, pw: 1.6, kind: 1, fog: 0.004, skip: 0.1, at: None, soft: 8. }) }
        }
        "building" => { let s = sz(8., 18., 8.) * 0.5; let m = { let q = n.get("mat"); let mut d = if q.none() { ms.def("windows", None, None) } else { ms.full(&q, "windows") }; if !n.b("lit", true) { d.glow = 0. } else if d.glow == 0. { d.glow = 1.6 } ms.add(d) }; let k = ms.quick("concrete", "grey"); one!(S::Box(s, 0.02), v(0., s.1, 0.), m); many!(k; bx_(s.0 + 0.12, 0.18, s.2 + 0.12, 0.02), v(0., s.1 * 2., 0.); bx_(s.0 * 0.3, 0.9, s.2 * 0.3, 0.02), v(s.0 * 0.3, s.1 * 2. + 0.9, 0.)) }
        "door" => {
            // hinge on the left edge; "open" in degrees
            let s = sz(0.95, 2.05, 0.05);
            let (m, k) = (mat("mat", "wood brown"), mat("knob", "metal gold"));
            let a = n.f("open", 0.);
            let hw = s.0 * 0.5;
            let mut l = Thing::default();
            let mut b = Solid::one(S::Box(v(hw, s.1 * 0.5, s.2 * 0.5), 0.006), v(hw, s.1 * 0.5, 0.), m);
            for (y, h) in [(0.30, 0.18), (0.70, 0.17)] { for x in [0.28f32, 0.72] { for z in [-1f32, 1.] { b.cut.push(Prim::new(bx_(s.0 * 0.16, s.1 * h, 0.006, 0.), v(s.0 * x, s.1 * y, z * s.2 * 0.5))) } } }
            l.solids.push(b);
            l.solids.push(Solid::new(vec![Prim::new(S::Ball(0.028), v(s.0 * 0.92, 1.0, 0.055)), Prim::new(S::Ball(0.028), v(s.0 * 0.92, 1.0, -0.055)), Prim::new(S::Rod(v(0., 0., 0.10), 0.010, 0.010), v(s.0 * 0.92, 1.0, -0.05))], k));
            l.place(1., &turned(v(0., -a, 0.)), v(-hw, 0., 0.));
            t.add(l);
            if n.b("frame", true) { let e = 0.045; many!(m; bx_(e, s.1 * 0.5 + e, 0.09, 0.006), v(-hw - e, s.1 * 0.5 + e, 0.); bx_(e, s.1 * 0.5 + e, 0.09, 0.006), v(hw + e, s.1 * 0.5 + e, 0.); bx_(hw + e * 2., e, 0.09, 0.006), v(0., s.1 + e, 0.)) }
        }
        "window" => {
            let s = sz(1.1, 1.1, 0.1) * 0.5;
            let m = mat("mat", "wood brown");
            let e = 0.03;
            many!(m; bx_(s.0 + e, e, 0.06, 0.005), v(0., -s.1, 0.); bx_(s.0 + e, e, 0.06, 0.005), v(0., s.1, 0.); bx_(e, s.1, 0.06, 0.005), v(-s.0, 0., 0.); bx_(e, s.1, 0.06, 0.005), v(s.0, 0., 0.); bx_(0.016, s.1, 0.03, 0.004), v(0., 0., 0.); bx_(s.0, 0.016, 0.03, 0.004), v(0., 0.05, 0.); bx_(s.0 + 0.07, 0.018, 0.10, 0.006), v(0., -s.1 - 0.03, 0.05));
            if n.b("bars", false) { let k = ms.quick("metal", "charcoal"); let c_ = 6; t.solids.push(Solid::new((1..c_).map(|i| Prim::new(S::Rod(v(0., s.1 * 2., 0.), 0.008, 0.008), v(-s.0 + s.0 * 2. * i as f32 / c_ as f32, -s.1, -0.03))).collect(), k)) }
            if n.has("glow") { let mut d = ms.def("glow", color_word("#bcd0ff"), None); d.glow = n.f("glow", 1.); let g = ms.add(d); one!(bx_(s.0, s.1, 0.004, 0.), v(0., 0., -0.05), g) }
        }
        "fence" => { let s = sz(4., 1., 0.05); let m = mat("mat", "wood"); let k = (s.0 / 0.16).round().max(2.) as i32; t.solids.push(Solid::new(vec![Prim::new(bx_(s.0 * 0.5, 0.035, 0.015, 0.004), v(0., s.1 * 0.30, -0.025)), Prim::new(bx_(s.0 * 0.5, 0.035, 0.015, 0.004), v(0., s.1 * 0.75, -0.025))], m)); for i in 0..k { let x = -s.0 * 0.5 + (i as f32 + 0.5) * s.0 / k as f32; let h = s.1 * (0.94 + 0.10 * hash(i, 1, 2)); one!(bx_(0.055, h * 0.5, 0.012, 0.004), v(x, h * 0.5, 0.), m) } }
        "well" => { let (m, w, r_) = (mat("mat", "stone"), mat("trim", "wood brown"), mat("rope", "cloth tan")); let q = Solid::one(S::Cyl(0.75, 0.42, 0.03), v(0., 0.42, 0.), m).cut(S::Cyl(0.56, 0.8, 0.), v(0., 0.86, 0.)); t.solids.push(q); let b = ms.quick("water", "black"); one!(S::Cyl(0.56, 0.01, 0.), v(0., 0.12, 0.), b); many!(w; bx_(0.05, 0.95, 0.05, 0.01), v(-0.70, 0.95, 0.); bx_(0.05, 0.95, 0.05, 0.01), v(0.70, 0.95, 0.); S::Rod(v(1.5, 0., 0.), 0.045, 0.045), v(-0.75, 1.62, 0.)); one!(S::Rod(v(0., -0.72, 0.), 0.010, 0.010), v(0., 1.60, 0.), r_); one!(S::Pot(0.13, 0.13, 0.01), v(0., 0.82, 0.), w) }
        "lamp_post" => { let m = mat("mat", "metal charcoal"); let h = sz(0.2, 3.6, 0.2).1; let g = { let mut d = ms.def("glow", color_word("#ffd9a0"), None); if n.has("light") { d.a = color(&n.get("light")); } d.glow = if on { 7. } else { 0.02 }; ms.add(d) }; many!(m; S::Cyl(0.05, h * 0.5, 0.01), v(0., h * 0.5, 0.); S::Cyl(0.10, 0.12, 0.02), v(0., 0.12, 0.); S::Rod(v(0.55, 0.18, 0.), 0.026, 0.022), v(0., h - 0.05, 0.); S::Cone(0.16, 0.05, 0.05), v(0.60, h + 0.12, 0.)); one!(S::Egg(v(0.085, 0.05, 0.085)), v(0.60, h + 0.06, 0.), g); if on { let c_ = ms.d[g as usize].a; t.lamps.push(Lamp { p: v(0.60, h - 0.02, 0.), c: c_, pw: n.f("power", 9.), kind: n.f("flicker", 0.) as u8 * 2, fog: 0.010, skip: 0.02, at: Some((v(0., -1., 0.), 38., 74.)), soft: 16. }) } }
        "tree" | "dead_tree" => {
            let h = sz(3., 4.6, 3.).1;
            let (b, l) = (mat("mat", "bark"), mat("leaves", "leaf"));
            let seed = n.f("seed", 1.) as i32;
            let q = |k: i32| hash(seed, k, 23) - 0.5;
            let mut caps = vec![];
            let mut tips = vec![];
            let (mut p, mut d, mut r_) = (v(0., -0.1, 0.), v(0.30 * q(1), 1., 0.30 * q(2)).norm(), h * (0.032 + 0.010 * q(3)));
            let dead = kind == "dead_tree";
            for s in 0..4 {
                let nx = p + d * (h * (0.23 + 0.05 * q(10 + s)));
                caps.push(c(p, nx, r_ * if s == 0 { 1.35 } else { 1. }, r_ * 0.74));
                if s > 0 { for b_ in 0..3 {
                    let k = 30 + s * 5 + b_;
                    let an = 6.28 * hash(seed, k, 5);
                    let bd = v(an.cos(), 0.45 + 0.5 * hash(seed, k, 6), an.sin()).norm();
                    let st = mixv(p, nx, 0.35 + 0.5 * hash(seed, k, 7));
                    let m = st + bd * (h * (0.11 + 0.08 * hash(seed, k, 8)));
                    let e = m + (bd + v(0.7 * (hash(seed, k, 9) - 0.5), 0.35, 0.7 * (hash(seed, k, 10) - 0.5))).norm() * (h * 0.12);
                    caps.push(c(st, m, r_ * 0.46, r_ * 0.26));
                    caps.push(c(m, e, r_ * 0.26, 0.006));
                    caps.push(c(m, m + v(bd.2, 0.5, -bd.0).norm() * (h * 0.09), r_ * 0.20, 0.004));
                    if dead { for w in 0..3 { let z = mixv(m, e, 0.3 + 0.3 * w as f32); caps.push(c(z, z + v(hash(seed, k * 7 + w, 1) - 0.5, 0.25, hash(seed, k * 7 + w, 2) - 0.5).norm() * (h * 0.07), 0.010, 0.003)) } }
                    tips.push(e);
                } }
                p = nx;
                r_ *= 0.74;
                d = (d + v(0.5 * q(50 + s), 0.1, 0.5 * q(60 + s))).norm();
            }
            tips.push(p);
            t.groups.push(Group { boxy: true, ..Group::new(caps, 0.03, b, 0) });
            if !dead { for (i, e) in tips.iter().enumerate() { let z = h * (0.125 + 0.05 * hash(seed, i as i32, 40)); let mut s = Solid::one(S::Egg(v(z * 1.15, z * 0.85, z * 1.1)), *e + v(0., z * 0.2, 0.), l); s.rough = 0.13 * z / 0.6; s.fit(); t.solids.push(s) } }
        }
        "pine" => { let h = sz(2., 5., 2.).1; let (b, l) = (mat("mat", "bark"), mat("leaves", "leaf #2f5b38")); one!(S::Cone(h * 0.030, h * 0.012, h * 0.5), v(0., h * 0.5, 0.), b); for i in 0..5 { let u = i as f32 / 5.; let r_ = h * mix(0.23, 0.07, u); let mut s = Solid::one(S::Cone(r_, r_ * 0.12, h * 0.115), v(0., h * (0.27 + 0.155 * i as f32), 0.), l); s.rough = 0.075; s.fit(); t.solids.push(s) } }
        "palm" => { let h = sz(3., 5., 3.).1; let (b, l) = (mat("mat", "bark"), mat("leaves", "leaf")); let le = n.f("lean", 0.12); let at = |u: f32| v(le * h * u * u, h * u, 0.); let caps = (0..8).map(|i| { let u = i as f32 / 8.; c(at(u), at(u + 0.125), h * mix(0.034, 0.020, u) * 1.12, h * mix(0.034, 0.020, u + 0.125) * 0.94) }).collect(); t.groups.push(Group { boxy: true, ..Group::new(caps, 0.01, b, 12) }); let o = at(1.); for i in 0..9 { let a = i as f32 * 0.698 + 0.2; let d = v(a.cos(), 0., a.sin()); let ln = h * (0.32 + 0.05 * hash(i, 1, 6)); let f = |u: f32| o + d * (ln * u) + v(0., ln * (0.42 * u - 0.95 * u * u), 0.); let mut fr = vec![]; let sd = d.cross(v(0., 1., 0.)); for k in 0..6 { let u = k as f32 / 6.; let w = ln * 0.16 * (u * 3.0).sin().max(0.25); fr.push(c(f(u), f(u + 0.167), 0.020, 0.014)); for s in [-1f32, 1.] { let p = f(u + 0.08); fr.push(c(p, p + (sd * s + d * 0.7).norm() * w - v(0., w * 0.45, 0.), 0.022, 0.004)); let p = f(u + 0.16); fr.push(c(p, p + (sd * s + d * 0.7).norm() * w - v(0., w * 0.45, 0.), 0.022, 0.004)) } } t.groups.push(Group { boxy: true, ..Group::new(fr, 0.008, l, 0) }) } }
        "bush" => { let s = sz(1.1, 0.8, 1.1); let l = mat("mat", "leaf"); let sd = n.f("seed", 1.) as i32; let mut a = vec![]; for i in 0..4 { let q = |k| hash(sd * 9 + i, k, 31) - 0.5; let z = s.0 * (0.26 + 0.08 * q(1)); a.push(Prim::new(S::Egg(v(z, z * s.1 / s.0 * 1.1, z)), v(q(2) * s.0 * 0.6, z * 0.72 * s.1 / s.0, q(3) * s.2 * 0.6))) } let mut q = Solid::new(a, l).soft(0.05); q.rough = 0.10 * s.0; q.fit(); t.solids.push(q) }
        "rock" => { let s = sz(0.8, 0.5, 0.7) * 0.5; let m = mat("mat", "concrete"); let sd = n.f("seed", 1.); let mut q = Solid::new(vec![Prim::new(S::Box(s * 0.86, s.0.min(s.1).min(s.2) * 0.5), v(sd * 0.01, s.1 * 0.72, 0.))], m).turn(v(6. * (sd * 3.).sin(), sd * 47., 5. * (sd * 5.).cos())); q.rough = s.0 * 0.24; q.fit(); t.solids.push(q) }
        "table" => { let s = sz(1.2, 0.75, 0.7); let m = mat("mat", "wood"); let (x, z) = (s.0 * 0.5 - 0.06, s.2 * 0.5 - 0.06); let mut a = vec![Prim::new(bx_(s.0 * 0.5, 0.018, s.2 * 0.5, 0.006), v(0., s.1 - 0.018, 0.)), Prim::new(bx_(x, 0.035, 0.012, 0.), v(0., s.1 - 0.07, z)), Prim::new(bx_(x, 0.035, 0.012, 0.), v(0., s.1 - 0.07, -z))]; for i in [-1f32, 1.] { for j in [-1f32, 1.] { a.push(Prim::new(bx_(0.026, s.1 * 0.5 - 0.02, 0.026, 0.006), v(i * x, s.1 * 0.5 - 0.02, j * z))) } } t.solids.push(Solid::new(a, m)) }
        "chair" => { let s = sz(0.44, 0.92, 0.44); let m = mat("mat", "wood"); let (x, h) = (s.0 * 0.5 - 0.02, 0.45); let mut a = vec![Prim::new(bx_(s.0 * 0.5, 0.018, s.2 * 0.5, 0.010), v(0., h - 0.018, 0.))]; for i in [-1f32, 1.] { a.push(Prim::new(bx_(0.018, h * 0.5 - 0.02, 0.018, 0.006), v(i * x, h * 0.5 - 0.02, x))); a.push(Prim::new(bx_(0.018, s.1 * 0.5, 0.018, 0.006), v(i * x, s.1 * 0.5, -x))) } for y in [0.62f32, 0.74, 0.86] { a.push(Prim::new(bx_(x, 0.028, 0.009, 0.006), v(0., y * s.1 / 0.92, -x))) } t.solids.push(Solid::new(a, m)) }
        "stool" => { let s = sz(0.34, 0.45, 0.34); let m = mat("mat", "wood"); let mut a = vec![Prim::new(S::Cyl(s.0 * 0.5, 0.018, 0.006), v(0., s.1 - 0.018, 0.))]; for i in 0..3 { let q = i as f32 * 2.094 + 0.5; let e = v(q.cos(), 0., q.sin()); a.push(Prim::new(S::Rod(e * (s.0 * 0.15) + v(0., -s.1 + 0.03, 0.), 0.016, 0.013), e * (s.0 * 0.32) + v(0., s.1 - 0.02, 0.))) } t.solids.push(Solid::new(a, m)) }
        "bed" => { let s = sz(1.5, 0.5, 2.05); let (w, m, b) = (mat("mat", "wood brown"), mat("sheet", "cloth cream"), mat("blanket", "cloth maroon")); many!(w; bx_(s.0 * 0.5, 0.10, s.2 * 0.5, 0.01), v(0., 0.26, 0.); bx_(s.0 * 0.5 + 0.02, 0.48, 0.03, 0.02), v(0., 0.48, -s.2 * 0.5); bx_(s.0 * 0.5 + 0.02, 0.25, 0.03, 0.02), v(0., 0.25, s.2 * 0.5)); one!(bx_(s.0 * 0.5 - 0.03, 0.085, s.2 * 0.5 - 0.04, 0.05), v(0., s.1 - 0.075, 0.), m); let mut q = Solid::one(bx_(s.0 * 0.5 + 0.01, 0.075, s.2 * 0.32, 0.05), v(0., s.1 - 0.05, s.2 * 0.15), b); q.rough = 0.02; q.fit(); t.solids.push(q); for x in [-1f32, 1.] { one!(S::Egg(v(s.0 * 0.20, 0.07, 0.17)), v(x * s.0 * 0.23, s.1 + 0.05, -s.2 * 0.5 + 0.26), m) } }
        "charpai" => { let s = sz(0.95, 0.45, 1.9); let (w, r_) = (mat("mat", "wood"), mat("rope", "cloth beige")); let (x, z, y) = (s.0 * 0.5, s.2 * 0.5, s.1 - 0.04); let mut a = vec![]; for i in [-1f32, 1.] { a.push(Prim::new(S::Rod(v(0., 0., z * 2.), 0.028, 0.028), v(i * x, y, -z))); a.push(Prim::new(S::Rod(v(x * 2., 0., 0.), 0.028, 0.028), v(-x, y, i * z))); for j in [-1f32, 1.] { a.push(Prim::new(S::Cyl(0.034, s.1 * 0.5 + 0.03, 0.01), v(i * x, s.1 * 0.5 + 0.03, j * z))) } } t.solids.push(Solid::new(a, w)); let mut l = vec![]; for i in 0..15 { let q = -x + (i as f32 + 0.5) * x * 2. / 15.; l.push(c(v(q, y + 0.006, -z), v(q, y - 0.022, 0.), 0.0075, 0.0075)); l.push(c(v(q, y - 0.022, 0.), v(q, y + 0.006, z), 0.0075, 0.0075)) } for i in 0..28 { let q = -z + (i as f32 + 0.5) * z * 2. / 28.; let sg = -0.022 * (1. - (q / z).abs()); l.push(c(v(-x, y + 0.004, q), v(x, y + 0.004 + sg * 0.3, q), 0.0075, 0.0075)) } t.groups.push(Group { boxy: true, ..Group::new(l, 0.002, r_, 0) }) }
        "shelf" => { let s = sz(0.9, 1.7, 0.3); let m = mat("mat", "wood"); let k = n.f("rows", 4.).max(1.) as i32; let mut a = vec![Prim::new(bx_(0.012, s.1 * 0.5, s.2 * 0.5, 0.003), v(-s.0 * 0.5, s.1 * 0.5, 0.)), Prim::new(bx_(0.012, s.1 * 0.5, s.2 * 0.5, 0.003), v(s.0 * 0.5, s.1 * 0.5, 0.)), Prim::new(bx_(s.0 * 0.5, s.1 * 0.5, 0.006, 0.), v(0., s.1 * 0.5, -s.2 * 0.5))]; for i in 0..=k { a.push(Prim::new(bx_(s.0 * 0.5, 0.012, s.2 * 0.5, 0.003), v(0., 0.02 + (s.1 - 0.03) * i as f32 / k as f32, 0.))) } t.solids.push(Solid::new(a, m)); if n.b("books", true) { let cs = ["maroon", "navy", "olive", "tan", "teal", "mustard", "charcoal"]; for i in 0..k { let mut x = -s.0 * 0.5 + 0.05; let y = 0.032 + (s.1 - 0.03) * i as f32 / k as f32; let mut j = 0; while x < s.0 * 0.5 - 0.08 { let h_ = |q| hash(i * 40 + j, q, 77); let (w, h) = (0.018 + 0.026 * h_(1), (s.1 / k as f32) * (0.55 + 0.28 * h_(2))); if h_(3) < 0.86 { let cm = ms.quick("paper", cs[(h_(4) * 6.99) as usize]); one!(bx_(w * 0.5 - 0.001, h * 0.5, s.2 * 0.36, 0.002), v(x + w * 0.5, y + h * 0.5, 0.02), cm) } x += w; j += 1 } } } }
        "sofa" => { let s = sz(1.9, 0.8, 0.85); let m = mat("mat", "cloth teal"); t.solids.push(Solid::new(vec![Prim::new(bx_(s.0 * 0.5, 0.16, s.2 * 0.5, 0.05), v(0., 0.20, 0.)), Prim::new(bx_(s.0 * 0.5, s.1 * 0.5 - 0.02, 0.11, 0.08), v(0., s.1 * 0.5 + 0.02, -s.2 * 0.5 + 0.10)), Prim::new(bx_(0.10, 0.28, s.2 * 0.5, 0.08), v(-s.0 * 0.5 + 0.10, 0.30, 0.)), Prim::new(bx_(0.10, 0.28, s.2 * 0.5, 0.08), v(s.0 * 0.5 - 0.10, 0.30, 0.))], m).soft(0.02)); for x in [-1f32, 1.] { one!(bx_(s.0 * 0.20, 0.075, s.2 * 0.36, 0.055), v(x * s.0 * 0.202, 0.41, 0.06), m) } }
        "tv" | "laptop" | "phone" | "picture" | "sign" => {
            let s = match kind { "tv" => sz(1.1, 0.64, 0.05), "laptop" => sz(0.34, 0.22, 0.012), "phone" => sz(0.074, 0.155, 0.009), "picture" => sz(0.5, 0.65, 0.03), _ => sz(1.6, 0.5, 0.05) } * 0.5;
            let f = mat("mat", match kind { "picture" | "sign" => "wood brown", _ => "plain charcoal" });
            let scr = { let q = n.get("screen"); let mut d = if q.none() { ms.def(if matches!(kind, "picture" | "sign") { "paper" } else { "glow" }, color_word(if kind == "sign" { "navy" } else if kind == "picture" { "#d8cbb0" } else { "#9cc4ff" }), color_word("ivory")) } else { ms.full(&q, if matches!(kind, "picture" | "sign") { "paper" } else { "glow" }) }; if !matches!(kind, "picture" | "sign") { if !q.has("glow") { d.glow = 1.6 } if !on { d.glow = 0.01; d.a = v(0.01, 0.01, 0.012); d.ro = 0.08 } } ms.add(d) };
            let e = match kind { "tv" => 0.02, "laptop" => 0.010, "phone" => 0.004, "picture" => 0.035, _ => 0.03 };
            let mut l = Thing::default();
            l.solids.push(Solid::one(S::Box(v(s.0 + e, s.1 + e, s.2), (s.2 * 0.8).min(0.01)), v(0., s.1 + e, 0.), f));
            l.solids.push(Solid::one(S::Box(v(s.0, s.1, 0.0015), 0.), v(0., s.1 + e, s.2 + 0.0006), scr));
            if kind == "laptop" { l.place(1., &turned(v(-18., 0., 0.)), v(0., 0.012, 0.)); one!(bx_(s.0 + e, 0.007, 0.115, 0.004), v(0., 0.007, 0.115), f); let k = ms.quick("plain", "black"); one!(bx_(s.0 * 0.88, 0.0015, 0.055, 0.), v(0., 0.0146, 0.085), k) }
            t.add(l);
            if on && !matches!(kind, "picture" | "sign") { let c_ = ms.d[scr as usize].a; let lm = (c_.0 + c_.1 + c_.2).max(0.2); t.lamps.push(Lamp { p: v(0., s.1 + e, s.2 + 0.06 + s.0 * 0.3), c: c_ * (1.6 / lm), pw: n.f("power", s.0 * s.1 * 2.4 + 0.012), kind: if kind == "tv" { 2 } else { 0 }, fog: 0., skip: 0.03, at: None, soft: if kind == "phone" { 0. } else { 7. } }) }
        }
        "lantern" => { let m = mat("mat", "rusty"); many!(m; S::Cyl(0.066, 0.026, 0.006), v(0., 0.028, 0.); S::Cyl(0.036, 0.014, 0.003), v(0., 0.066, 0.); S::Cyl(0.036, 0.012, 0.004), v(0., 0.222, 0.); S::Cone(0.034, 0.012, 0.016), v(0., 0.250, 0.); S::Ring(0.053, 0.002), v(0., 0.105, 0.); S::Ring(0.053, 0.002), v(0., 0.175, 0.); S::Rod(v(0., 0.17, 0.), 0.0045, 0.0045), v(0.064, 0.04, 0.); S::Rod(v(0., 0.17, 0.), 0.0045, 0.0045), v(-0.064, 0.04, 0.)); if on { t.flames.push((v(0., 0.088, 0.), 0.052)); t.lamps.push(Lamp { p: v(0., 0.125, 0.), c: WARM, pw: n.f("power", 1.3), kind: 1, fog: 0.006, skip: 0.10, at: None, soft: 16. }) } }
        "bulb" => { let k = mat("mat", "plain black"); let g = { let mut d = ms.def("glow", color_word("#ffe2b0"), None); if n.has("light") { d.a = color(&n.get("light")) } d.glow = if on { 9. } else { 0.05 }; ms.add(d) }; let dr = n.f("drop", 0.6); one!(S::Egg(v(0.032, 0.042, 0.032)), v(0., -dr, 0.), g); many!(k; S::Rod(v(0., -dr + 0.05, 0.), 0.004, 0.004), v(0., 0., 0.); S::Cyl(0.018, 0.022, 0.004), v(0., -dr + 0.055, 0.)); if on { let c_ = ms.d[g as usize].a; t.lamps.push(Lamp { p: v(0., -dr, 0.), c: c_, pw: n.f("power", 1.8), kind: n.f("flicker", 0.) as u8 * 2, fog: 0.005, skip: 0.055, at: None, soft: 14. }) } }
        "tube" => { let k = mat("mat", "metal"); let g = { let mut d = ms.def("glow", color_word("#e6f0ff"), None); if n.has("light") { d.a = color(&n.get("light")) } d.glow = if on { 6. } else { 0.05 }; ms.add(d) }; let w = n.f("wide", 1.2) * 0.5; one!(S::Rod(v(w * 2., 0., 0.), 0.016, 0.016), v(-w, 0., 0.), g); one!(bx_(w + 0.03, 0.014, 0.022, 0.004), v(0., 0.032, 0.), k); if on { let c_ = ms.d[g as usize].a; t.lamps.push(Lamp { p: v(0., -0.05, 0.03), c: c_, pw: n.f("power", 2.4), kind: n.f("flicker", 0.) as u8 * 2, fog: 0.004, skip: 0.06, at: None, soft: 6. }) } }
        "diya" | "candle" => { if kind == "diya" { let m = mat("mat", "plain rust"); t.solids.push(Solid::one(S::Egg(v(0.045, 0.020, 0.045)), v(0., 0.018, 0.), m).cut(S::Egg(v(0.036, 0.014, 0.036)), v(0., 0.032, 0.))); if on { t.flames.push((v(0.026, 0.026, 0.), 0.034)) } } else { let m = mat("mat", "plain ivory"); let h = sz(0.04, 0.16, 0.04).1; one!(S::Cyl(0.020, h * 0.5, 0.005), v(0., h * 0.5, 0.), m); if on { t.flames.push((v(0., h, 0.), 0.036)) } } if on { let f = t.flames[0].0; t.lamps.push(Lamp { p: f + v(0., 0.03, 0.), c: WARM, pw: n.f("power", 0.22), kind: 1, fog: 0.003, skip: 0.03, at: None, soft: 12. }) } }
        "campfire" => { let (m, w) = (mat("stones", "stone"), mat("mat", "bark")); for i in 0..9 { let a = i as f32 * 0.698; let mut s = Solid::one(S::Egg(v(0.10, 0.07, 0.085)), v(a.cos() * 0.40, 0.05, a.sin() * 0.40), m); s.rough = 0.02; s.fit(); t.solids.push(s) } let mut l = vec![]; for i in 0..5 { let a = i as f32 * 1.257 + 0.3; l.push(c(v(a.cos() * 0.30, 0.05, a.sin() * 0.30), v(-a.cos() * 0.06, 0.24, -a.sin() * 0.06), 0.040, 0.032)) } t.groups.push(Group::new(l, 0.004, w, 12)); if on { t.flames.push((v(0., 0.10, 0.), 0.9)); t.lamps.push(Lamp { p: v(0., 0.55, 0.), c: v(1., 0.48, 0.16), pw: n.f("power", 6.), kind: 1, fog: 0.012, skip: 0.45, at: None, soft: 7. }) } }
        "car" | "auto" => {
            let (m, k, gl) = (mat("mat", if kind == "car" { "plain red" } else { "plain green" }), mat("tyre", "plain black"), ms.quick("tiles", "#10151c"));
            let hub = ms.quick("metal", "silver");
            let lit = |ms: &mut Mats, a: &str, g: f32| { let mut d = ms.def("glow", color_word(a), None); d.glow = g; ms.add(d) };
            let (hl, tl) = (lit(ms, "#fff2d0", if on { 8. } else { 0.3 }), lit(ms, "#ff2a1a", if on { 3. } else { 0.2 }));
            let wheel = |t: &mut Thing, x: f32, z: f32, r: f32, w: f32| { t.solids.push(Solid::one(S::Cyl(r, w, 0.035), v(x, r, z), k).turn(v(0., 0., 90.))); t.solids.push(Solid::one(S::Cyl(r * 0.58, w + 0.006, 0.01), v(x, r, z), hub).turn(v(0., 0., 90.))) };
            if kind == "car" {
                let mut b = Solid::new(vec![Prim::new(bx_(0.86, 0.27, 2.05, 0.16), v(0., 0.58, 0.)), Prim::new(bx_(0.72, 0.30, 1.02, 0.20), v(0., 1.08, -0.20))], m).soft(0.10);
                for x in [-1f32, 1.] { for z in [-1.25f32, 1.28] { let mut p = Prim::new(S::Cyl(0.40, 0.18, 0.), v(x * 0.82, 0.34, z)); p.r = turned(v(0., 0., 90.)); b.cut.push(p) } }
                t.solids.push(b);
                many!(gl; bx_(0.735, 0.17, 0.80, 0.08), v(0., 1.12, -0.20); bx_(0.62, 0.17, 1.035, 0.08), v(0., 1.12, -0.20));
                for x in [-1f32, 1.] { for z in [-1.25f32, 1.28] { wheel(&mut t, x * 0.76, z, 0.33, 0.10) } one!(S::Egg(v(0.13, 0.07, 0.04)), v(x * 0.60, 0.66, 2.03), hl); one!(bx_(0.13, 0.05, 0.02, 0.01), v(x * 0.62, 0.70, -2.045), tl); if on { t.lamps.push(Lamp { p: v(x * 0.60, 0.66, 2.10), c: v(1., 0.92, 0.75), pw: 14., kind: 0, fog: 0.02, skip: 0.05, at: Some((v(0., -0.06, 1.), 14., 30.)), soft: 0. }) } }
                let ch = ms.quick("metal", "charcoal");
                many!(ch; bx_(0.45, 0.07, 0.02, 0.01), v(0., 0.56, 2.045); bx_(0.80, 0.06, 0.05, 0.03), v(0., 0.38, 2.04); bx_(0.80, 0.06, 0.05, 0.03), v(0., 0.38, -2.04));
            } else {
                let y = ms.quick("plain", "yellow");
                t.solids.push(Solid::new(vec![Prim::new(bx_(0.62, 0.32, 0.75, 0.10), v(0., 0.62, -0.45)), Prim::new(bx_(0.40, 0.34, 0.35, 0.16), v(0., 0.66, 0.85))], m).soft(0.10));
                one!(bx_(0.64, 0.09, 1.20, 0.09), v(0., 1.72, -0.10), y);
                many!(m; S::Rod(v(-0.12, 0.80, -0.35), 0.022, 0.022), v(0.46, 0.92, 1.0); S::Rod(v(0.12, 0.80, -0.35), 0.022, 0.022), v(-0.46, 0.92, 1.0); S::Rod(v(0., 0.80, 0.), 0.022, 0.022), v(0.56, 0.90, -1.12); S::Rod(v(0., 0.80, 0.), 0.022, 0.022), v(-0.56, 0.90, -1.12));
                let st = ms.quick("leather", "maroon"); many!(st; bx_(0.52, 0.07, 0.26, 0.05), v(0., 0.98, -0.72); bx_(0.52, 0.26, 0.06, 0.05), v(0., 1.24, -1.05); bx_(0.24, 0.07, 0.18, 0.05), v(0., 0.95, 0.12));
                one!(bx_(0.36, 0.22, 0.008, 0.004), v(0., 1.38, 0.86), gl);
                wheel(&mut t, 0., 1.15, 0.24, 0.06); wheel(&mut t, 0.56, -0.70, 0.24, 0.06); wheel(&mut t, -0.56, -0.70, 0.24, 0.06);
                one!(S::Egg(v(0.09, 0.09, 0.05)), v(0., 0.80, 1.19), hl);
                if on { t.lamps.push(Lamp { p: v(0., 0.80, 1.28), c: v(1., 0.88, 0.62), pw: 9., kind: 0, fog: 0.02, skip: 0.05, at: Some((v(0., -0.08, 1.), 16., 34.)), soft: 0. }) }
            }
        }
        "boat" => { let s = sz(1.0, 0.45, 3.4); let m = mat("mat", "wood"); let l = s.2 * 0.5; let mut a = Solid::one(S::Egg(v(s.0 * 0.5, s.1, l)), v(0., s.1 * 0.62, 0.), m); a.cut.push(Prim::new(S::Egg(v(s.0 * 0.5 - 0.045, s.1 - 0.05, l - 0.10)), v(0., s.1 * 0.68, 0.))); a.cut.push(Prim::new(S::Box(v(4., 1., 8.), 0.), v(0., s.1 * 0.62 + 1., 0.))); t.solids.push(a); many!(m; bx_(s.0 * 0.45, 0.016, 0.12, 0.004), v(0., s.1 * 0.48, -l * 0.35); bx_(s.0 * 0.45, 0.016, 0.12, 0.004), v(0., s.1 * 0.48, l * 0.30)) }
        "stairs" => { let s = sz(1.2, 1.6, 2.4); let m = mat("mat", "concrete"); let k = n.f("steps", 8.).max(1.) as i32; for i in 0..k { let h = s.1 * (i + 1) as f32 / k as f32; let d = s.2 / k as f32; one!(bx_(s.0 * 0.5, h * 0.5, d * 0.5, 0.006), v(0., h * 0.5, s.2 * 0.5 - d * (i as f32 + 0.5)), m) } }
        "crate" => { let s = sz(0.6, 0.6, 0.6) * 0.5; let m = mat("mat", "planks"); let e = 0.03; one!(S::Box(s - v(e, e, e), 0.004), v(0., s.1, 0.), m); let mut a = vec![]; for x in [-1f32, 1.] { for y in [-1f32, 1.] { a.push(Prim::new(bx_(s.0, 0.04, 0.012, 0.004), v(0., s.1 + y * (s.1 - 0.04), x * (s.2 - 0.012)))); a.push(Prim::new(bx_(0.012, 0.04, s.2, 0.004), v(x * (s.0 - 0.012), s.1 + y * (s.1 - 0.04), 0.))); a.push(Prim::new(bx_(0.04, s.1, 0.012, 0.004), v(y * (s.0 - 0.04), s.1, x * (s.2 - 0.012)))) } } let w = ms.quick("wood", "tan"); t.solids.push(Solid::new(a, w)) }
        "barrel" => { let s = sz(0.55, 0.85, 0.55) * 0.5; let (m, k) = (mat("mat", "planks"), mat("trim", "rusty")); t.solids.push(Solid::one(S::Egg(v(s.0 * 1.08, s.1 * 2.1, s.0 * 1.08)), v(0., s.1, 0.), m).cut(S::Box(v(1., 1., 1.), 0.), v(0., s.1 * 2. + 1., 0.)).cut(S::Box(v(1., 1., 1.), 0.), v(0., -1., 0.))); for y in [0.22f32, 0.78] { one!(S::Ring(s.0 * 1.02, 0.013), v(0., s.1 * 2. * y, 0.), k) } }
        "books" => { let k = n.f("count", 4.) as i32; let cs = ["maroon", "navy", "olive", "tan", "teal", "mustard"]; let mut y = 0.; for i in 0..k { let h = 0.018 + 0.018 * hash(i, 1, 8); let m = ms.quick("paper", cs[(i % 6) as usize]); t.solids.push(Solid::one(bx_(0.085 + 0.02 * hash(i, 2, 8), h, 0.12, 0.003), v(0., y + h, 0.), m).turn(v(0., 24. * (hash(i, 3, 8) - 0.5), 0.))); y += h * 2. } }
        "bowl" => {
            // a wooden bowl of something hot
            let m = mat("mat", "wood #8a5a30");
            let s = sz(0.15, 0.07, 0.15);
            t.solids.push(Solid::one(S::Cone(s.0 * 0.30, s.0 * 0.5, s.1 * 0.5), v(0., s.1 * 0.5, 0.), m).cut(S::Egg(v(s.0 * 0.44, s.1 * 0.75, s.0 * 0.44)), v(0., s.1 * 1.05, 0.)));
            one!(S::Ring(s.0 * 0.475, s.0 * 0.035), v(0., s.1, 0.), m);
            let q = ms.quick("plain", "#c98a3a");
            one!(S::Cyl(s.0 * 0.40, 0.003, 0.), v(0., s.1 * 0.80, 0.), q);
            if n.b("hot", true) { t.steam.push(v(0., s.1 + 0.07, 0.)) }
        }
        "cup" => { let m = mat("mat", "tiles white"); let s = sz(0.08, 0.09, 0.08); t.solids.push(Solid::one(S::Cone(s.0 * 0.38, s.0 * 0.5, s.1 * 0.5), v(0., s.1 * 0.5, 0.), m).cut(S::Cone(s.0 * 0.30, s.0 * 0.44, s.1 * 0.5), v(0., s.1 * 0.5 + 0.008, 0.))); let mut h = Solid::one(S::Ring(s.1 * 0.26, 0.005), v(s.0 * 0.52, s.1 * 0.5, 0.), m).turn(v(90., 0., 0.)); h.fit(); t.solids.push(h); let q = ms.quick("plain", "#3a1e0f"); one!(S::Cyl(s.0 * 0.40, 0.002, 0.), v(0., s.1 * 0.86, 0.), q) }
        "clock" => { let r_ = sz(0.32, 0.32, 0.04).0 * 0.5; let (m, w, k) = (mat("mat", "wood brown"), ms.quick("paper", "ivory"), ms.quick("plain", "black")); let q = v(90., 0., 0.); t.solids.push(Solid::one(S::Ring(r_, 0.016), v(0., r_, 0.), m).turn(q)); t.solids.push(Solid::one(S::Cyl(r_, 0.008, 0.), v(0., r_, 0.), w).turn(q)); let (hh, mm) = (n.f("hour", 3.), n.f("minute", 0.)); let hand = |a: f32, l: f32, th: f32| Prim::new(S::Rod(v(a.sin() * l, a.cos() * l, 0.), th, th * 0.6), v(0., r_, 0.014)); let mut a = vec![hand((hh + mm / 60.) * 0.5236, r_ * 0.52, 0.006), hand(mm * 0.10472, r_ * 0.78, 0.004)]; for i in 0..12 { let e = i as f32 * 0.5236; a.push(Prim::new(S::Rod(v(e.sin(), e.cos(), 0.) * (r_ * 0.10), 0.003, 0.003), v(e.sin() * r_ * 0.82, r_ + e.cos() * r_ * 0.82, 0.010))) } t.solids.push(Solid::new(a, k)) }
        "gate" => { let s = sz(3., 2.4, 0.4); let (m, k) = (mat("mat", "stone"), mat("bars", "metal charcoal")); for x in [-1f32, 1.] { one!(bx_(0.22, s.1 * 0.5, 0.22, 0.01), v(x * (s.0 * 0.5 + 0.22), s.1 * 0.5, 0.), m); one!(S::Cone(0.26, 0.05, 0.12), v(x * (s.0 * 0.5 + 0.22), s.1 + 0.12, 0.), m); let mut l = Thing::default(); let w = s.0 * 0.5; let mut a = vec![Prim::new(S::Rod(v(w, 0., 0.), 0.018, 0.018), v(0., 0.25, 0.)), Prim::new(S::Rod(v(w, 0., 0.), 0.018, 0.018), v(0., s.1 * 0.80, 0.))]; for i in 0..9 { a.push(Prim::new(S::Rod(v(0., s.1 * (0.86 + 0.06 * (i as f32 * 0.39).sin()), 0.), 0.011, 0.011), v(0.03 + i as f32 * (w - 0.06) / 8., 0.06, 0.))) } l.solids.push(Solid::new(a, k)); l.place(1., &turned(v(0., if x < 0. { -n.f("open", 0.) } else { 180. + n.f("open", 0.) }, 0.)), v(x * w, 0., 0.)); t.add(l) } }
        "pillar" => { let s = sz(0.5, 3.2, 0.5); let m = mat("mat", "stone"); let r_ = s.0 * 0.5; many!(m; S::Cyl(r_ * 0.8, s.1 * 0.5, 0.01), v(0., s.1 * 0.5, 0.); bx_(r_, 0.09, r_, 0.02), v(0., 0.09, 0.); bx_(r_, 0.09, r_, 0.02), v(0., s.1 - 0.09, 0.)) }
        "bench" => { let s = sz(1.5, 0.45, 0.4); let m = mat("mat", "wood"); many!(m; bx_(s.0 * 0.5, 0.022, s.2 * 0.5, 0.006), v(0., s.1 - 0.022, 0.); bx_(0.03, s.1 * 0.5 - 0.02, s.2 * 0.42, 0.006), v(-s.0 * 0.40, s.1 * 0.5 - 0.02, 0.); bx_(0.03, s.1 * 0.5 - 0.02, s.2 * 0.42, 0.006), v(s.0 * 0.40, s.1 * 0.5 - 0.02, 0.)) }
        "cart" => { let (m, k) = (mat("mat", "wood"), mat("cloth", "stripes red")); many!(m; bx_(0.80, 0.03, 0.50, 0.006), v(0., 0.82, 0.); bx_(0.80, 0.09, 0.015, 0.004), v(0., 0.90, 0.50); bx_(0.80, 0.09, 0.015, 0.004), v(0., 0.90, -0.50); bx_(0.015, 0.09, 0.50, 0.004), v(0.80, 0.90, 0.); bx_(0.015, 0.09, 0.50, 0.004), v(-0.80, 0.90, 0.)); let mut a = vec![]; for x in [-1f32, 1.] { for z in [-1f32, 1.] { a.push(Prim::new(S::Rod(v(0., 1.15, 0.), 0.018, 0.018), v(x * 0.76, 0.82, z * 0.46))); let mut p = Prim::new(S::Ring(0.27, 0.022), v(x * 0.55, 0.29, z * 0.54)); p.r = turned(v(90., 0., 0.)); a.push(p); for i in 0..4 { let e = i as f32 * 0.785; a.push(Prim::new(S::Rod(v(e.cos(), e.sin(), 0.) * 0.54, 0.010, 0.010), v(x * 0.55 - e.cos() * 0.27, 0.29 - e.sin() * 0.27, z * 0.54))) } } } t.solids.push(Solid::new(a, m)); one!(S::Gable(0.98, 0.26, 0.66), v(0., 1.96, 0.), k) }
        "mountain" => { let s = sz(40., 16., 30.); let m = mat("mat", "stone"); let mut q = Solid::one(S::Cone(s.0 * 0.5, s.0 * 0.03, s.1 * 0.5), v(0., s.1 * 0.5 - 0.5, 0.), m); q.rough = s.1 * 0.16; q.fit(); t.solids.push(q) }
        "tower" => { let s = sz(4., 14., 4.); let (m, g) = (mat("mat", "stone"), { let mut d = ms.def("glow", color_word("#ffb85c"), None); d.glow = if n.b("lit", true) { 2.4 } else { 0. }; ms.add(d) }); let r_ = s.0 * 0.5; let mut b = Solid::new(vec![Prim::new(S::Cone(r_, r_ * 0.78, s.1 * 0.5), v(0., s.1 * 0.5, 0.)), Prim::new(S::Cyl(r_ * 0.98, s.1 * 0.045, 0.05), v(0., s.1, 0.))], m); for i in 0..8 { let a = i as f32 * 0.785; b.cut.push(Prim::new(bx_(r_ * 0.16, s.1 * 0.03, r_ * 0.16, 0.), v(a.cos() * r_ * 0.92, s.1 * 1.045, a.sin() * r_ * 0.92))) } t.solids.push(b); for (y, a) in [(0.35f32, 0.4f32), (0.55, 1.6), (0.75, 0.9), (0.82, 2.2)] { let rr = r_ * mix(1., 0.78, y); one!(bx_(r_ * 0.10, s.1 * 0.028, r_ * 0.10, 0.01), v(a.cos() * rr * 0.95, s.1 * y, a.sin() * rr * 0.95), g) } }
        "curtain" => { let s = sz(0.9, 1.9, 0.1); let m = mat("mat", "cloth maroon"); let k = 9; let l = (0..k).map(|i| { let x = -s.0 * 0.5 + (i as f32 + 0.5) * s.0 / k as f32; let z = 0.022 * (i as f32 * 2.4).sin(); let r_ = s.0 / k as f32 * 0.72; c(v(x, s.1, z * 0.5), v(x * 1.06, 0.03, z * 1.6), r_ * 0.9, r_) }).collect(); t.groups.push(Group { boxy: true, ..Group::new(l, 0.030, m, 6) }) }
        // a simple far-off person for crowds: cheap to draw, not for close-ups
        "onlooker" => {
            let s = sz(0.46, 1.66, 0.28);
            let (top, leg, skin, hair) = (mat("mat", "cloth #4a5a6e"), mat("legs", "cloth #26262c"), mat("skin", "plain #9a6a48"), mat("hair", "plain #15100c"));
            let (w, h, d) = (s.0, s.1, s.2);
            for x in [-1f32, 1.] { one!(S::Rod(v(x * w * 0.01, h * 0.47, 0.), w * 0.11, w * 0.14), v(x * w * 0.17, 0.05, 0.), leg) }
            many!(top; S::Egg(v(w * 0.34, h * 0.19, d * 0.36)), v(0., h * 0.645, 0.); S::Egg(v(w * 0.31, h * 0.11, d * 0.34)), v(0., h * 0.52, 0.));
            for x in [-1f32, 1.] { one!(S::Rod(v(x * w * 0.07, -h * 0.33, 0.), w * 0.085, w * 0.055), v(x * w * 0.37, h * 0.775, 0.), top) }
            one!(S::Egg(v(h * 0.052, h * 0.068, h * 0.058)), v(0., h * 0.915, 0.), skin);
            one!(S::Egg(v(h * 0.058, h * 0.046, h * 0.064)), v(0., h * 0.952, -h * 0.010), hair);
        }
        "rug" => { let s = sz(2., 0.02, 1.4) * 0.5; let m = mat("mat", "stripes"); one!(S::Box(s, 0.004), v(0., s.1 + 0.002, 0.), m) }
        "gift" => { let s = sz(0.3, 0.26, 0.3) * 0.5; let (m, k) = (mat("mat", "paper red"), mat("ribbon", "silk gold")); one!(S::Box(s, 0.006), v(0., s.1, 0.), m); many!(k; S::Box(v(0.022, s.1 + 0.003, s.2 + 0.003), 0.), v(0., s.1, 0.); S::Box(v(s.0 + 0.003, s.1 + 0.003, 0.022), 0.), v(0., s.1, 0.)); let y = s.1 * 2. + 0.02; t.groups.push(Group::new(vec![c(v(0., y, 0.), v(0.05, y + 0.03, 0.01), 0.008, 0.020), c(v(0., y, 0.), v(-0.05, y + 0.03, -0.01), 0.008, 0.020)], 0.004, k, 0)) }
        "coin" => { let m = mat("mat", "metal gold"); let r_ = sz(0.12, 0.12, 0.02).0 * 0.5; let a = Solid::new(vec![Prim::new(S::Cyl(r_, r_ * 0.13, r_ * 0.06), v(0., 0., 0.))], m); let mut a = a.cut(S::Cyl(r_ * 0.82, 0.02, 0.), v(0., r_ * 0.11 + 0.02, 0.)).cut(S::Cyl(r_ * 0.82, 0.02, 0.), v(0., -r_ * 0.11 - 0.02, 0.)); a.place(1., &turned(v(90., 0., 0.)), v(0., r_, 0.)); t.solids.push(a) }
        _ => unreachable!(),
    }
    let _ = fl;
    t
}
/// Keys every thing understands, and the extra ones by kind.
pub fn thing_keys() -> Vec<&'static str> {
    vec!["kind", "at", "turn", "scale", "name", "size", "mat", "round", "repeat", "scatter", "tip", "to", "thick", "wall", "floor", "ceiling", "ceiling_on", "front", "open", "holes", "skirting", "trim", "roof", "lit", "knob", "frame", "bars", "glow", "rope", "leaves", "seed", "lean", "light", "power", "flicker", "on", "sheet", "blanket", "rows", "books", "screen", "drop", "wide", "stones", "tyre", "steps", "count", "hour", "minute", "cloth", "ribbon", "use", "parts", "hide", "spin", "legs", "skin", "hair"]
}

/// Sky, sun or moon, and how the air looks.
#[derive(Clone, Debug)]
pub struct Sky { pub top: V, pub low: V, pub ground: V, pub sun: V, pub sunc: V, pub power: f32, pub disc: f32, pub stars: f32, pub clouds: f32, pub cloud: V, pub shade: V, pub amb: V, pub hemi: (V, V), pub fog: f32, pub fogc: Option<V>, pub fogh: f32, pub exposure: f32, pub soft: f32 }
pub const SKIES: [&str; 13] = ["day", "morning", "sunset", "overcast", "night", "moon", "storm", "space", "studio", "white", "black", "neon", "hell"];
pub fn sky(name: &str) -> Sky {
    let h = |s: &str| hex(s).unwrap();
    let day = Sky { top: h("#3f7fc9"), low: h("#b9d6ea"), ground: h("#8a8f8a"), sun: v(0.45, 0.72, 0.52).norm(), sunc: v(1., 0.94, 0.82), power: 2.5, disc: 1., stars: 0., clouds: 0.5, cloud: v(1., 1., 1.), shade: v(0.62, 0.68, 0.76), amb: v(0.52, 0.60, 0.72), hemi: (v(0.55, 0.52, 0.46), v(1., 1., 1.05)), fog: 0.004, fogc: None, fogh: 0., exposure: 0.80, soft: 60. };
    match name {
        "morning" => Sky { top: h("#6fa3cf"), low: h("#f3d9b4"), sun: v(0.75, 0.34, 0.40).norm(), sunc: v(1., 0.82, 0.60), power: 2.3, amb: v(0.42, 0.44, 0.50), fog: 0.014, clouds: 0.35, shade: v(0.72, 0.68, 0.72), ..day },
        "sunset" => Sky { top: h("#3a4a86"), low: h("#f79a5a"), ground: h("#7a5a50"), sun: v(-0.70, 0.16, -0.62).norm(), sunc: v(1., 0.55, 0.26), power: 2.6, amb: v(0.26, 0.24, 0.34), hemi: (v(0.75, 0.50, 0.42), v(0.95, 0.95, 1.15)), clouds: 0.55, cloud: v(1., 0.62, 0.42), shade: v(0.42, 0.30, 0.42), fog: 0.010, exposure: 0.92, ..day },
        "overcast" => Sky { top: h("#9aa6b2"), low: h("#c3cad0"), sunc: v(0.95, 0.97, 1.), power: 0.7, disc: 0., clouds: 0.9, cloud: v(0.78, 0.80, 0.83), shade: v(0.55, 0.58, 0.63), amb: v(0.62, 0.66, 0.72), fog: 0.018, soft: 7., ..day },
        "night" => Sky { top: h("#0a1024"), low: h("#1c2a44"), ground: h("#0a0d14"), sun: v(-0.42, 0.62, 0.35).norm(), sunc: v(0.62, 0.76, 1.), power: 0.20, disc: 0., stars: 0.8, clouds: 0.25, cloud: v(0.035, 0.045, 0.070), shade: v(0.010, 0.014, 0.024), amb: v(0.040, 0.050, 0.076), hemi: (v(0.55, 0.55, 0.60), v(1., 1., 1.1)), fog: 0.020, exposure: 1.25, soft: 26., ..day },
        "moon" => Sky { top: h("#101a36"), low: h("#30466c"), ground: h("#0e131d"), sun: v(-0.38, 0.46, -0.72).norm(), sunc: v(0.60, 0.76, 1.), power: 0.62, disc: 2., stars: 0.6, clouds: 0.45, cloud: v(0.16, 0.21, 0.31), shade: v(0.022, 0.032, 0.056), amb: v(0.060, 0.078, 0.118), hemi: (v(0.55, 0.55, 0.60), v(1., 1., 1.1)), fog: 0.024, exposure: 1.2, soft: 26., ..day },
        "storm" => Sky { top: h("#1c232c"), low: h("#4a5560"), ground: h("#20262c"), sun: v(0.30, 0.80, 0.30).norm(), sunc: v(0.75, 0.84, 1.), power: 0.28, disc: 0., clouds: 1., cloud: v(0.105, 0.125, 0.150), shade: v(0.022, 0.028, 0.036), amb: v(0.125, 0.145, 0.175), fog: 0.030, exposure: 1.1, soft: 8., ..day },
        "space" => Sky { top: h("#03040a"), low: h("#060a18"), ground: h("#020308"), sun: v(0.6, 0.45, 0.62).norm(), sunc: v(1., 0.97, 0.92), power: 2.8, disc: 1., stars: 1.4, clouds: 0., amb: v(0.045, 0.055, 0.085), fog: 0., exposure: 1., ..day },
        "studio" => Sky { top: h("#d8dde2"), low: h("#f1efe9"), ground: h("#e4e0d8"), sun: v(0.42, 0.80, 0.50).norm(), sunc: v(1., 0.97, 0.92), power: 1.55, disc: 0., clouds: 0., amb: v(0.56, 0.57, 0.60), hemi: (v(0.80, 0.78, 0.75), v(1., 1., 1.02)), fog: 0., exposure: 0.88, soft: 9., ..day },
        "white" => Sky { top: v(1., 1., 1.), low: v(1., 1., 1.), ground: v(1., 1., 1.), sun: v(0.35, 0.86, 0.45).norm(), sunc: v(1., 1., 1.), power: 0.9, disc: 0., clouds: 0., amb: v(0.75, 0.75, 0.77), hemi: (v(0.9, 0.9, 0.9), v(1., 1., 1.)), fog: 0., exposure: 0.95, soft: 7., ..day },
        "black" => Sky { top: v(0., 0., 0.), low: v(0.002, 0.002, 0.003), ground: v(0., 0., 0.), power: 0., disc: 0., clouds: 0., amb: v(0.016, 0.017, 0.022), fog: 0., exposure: 1.1, ..day },
        "neon" => Sky { top: h("#0b0820"), low: h("#4a1a5e"), ground: h("#0a0714"), sun: v(-0.5, 0.5, 0.45).norm(), sunc: v(0.55, 0.45, 1.), power: 0.40, disc: 0., stars: 0.2, clouds: 0.5, cloud: v(0.20, 0.06, 0.26), shade: v(0.03, 0.015, 0.06), amb: v(0.085, 0.055, 0.150), hemi: (v(1.1, 0.5, 1.0), v(0.7, 0.8, 1.2)), fog: 0.016, exposure: 1.15, soft: 12., ..day },
        "hell" => Sky { top: h("#14060a"), low: h("#7a2414"), ground: h("#14080a"), sun: v(-0.4, 0.30, -0.70).norm(), sunc: v(1., 0.36, 0.15), power: 1.1, disc: 0., clouds: 0.9, cloud: v(0.30, 0.06, 0.03), shade: v(0.030, 0.008, 0.008), amb: v(0.110, 0.052, 0.046), hemi: (v(1.3, 0.6, 0.4), v(0.9, 0.8, 0.9)), fog: 0.022, exposure: 1.1, soft: 12., ..day },
        _ => day,
    }
}
impl Sky {
    /// What a ray that hits nothing sees. `t` moves the clouds.
    pub fn look(&self, d: V, t: f32) -> V {
        if d.1 < 0. { return mixv(self.haze(d), self.ground, ss(0., -0.12, d.1)) }
        let mut c = mixv(self.haze(d), self.top, sat(d.1 * 1.35).powf(0.62));
        if self.stars > 0. && d.1 > 0.02 {
            // stars sit in cells on a cube around the camera
            let a = d.abs();
            let m = a.0.max(a.1).max(a.2);
            let (f, x, y) = if m == a.1 { (1, d.0 / m, d.2 / m) } else if m == a.0 { (if d.0 > 0. { 2 } else { 3 }, d.1 / m, d.2 / m) } else { (if d.2 > 0. { 4 } else { 5 }, d.0 / m, d.1 / m) };
            let g = 42.;
            let (i, j) = ((x * g).floor(), (y * g).floor());
            let h = |k: i32| hash(i as i32 + f * 911, j as i32, k);
            if h(1) < 0.40 { let (u, w) = (x * g - i - 0.2 - 0.6 * h(2), y * g - j - 0.2 - 0.6 * h(3)); let b = h(4).powi(5) * 1.3 + 0.07; let r = 0.045 + 0.05 * h(4).powi(8); let tw = 0.8 + 0.2 * (t * (2. + 4. * h(5)) + 40. * h(6)).sin(); c += v(0.9, 0.95, 1.05) * (self.stars * b * tw * ss(r * 2., 0., (u * u + w * w).sqrt()) * ss(0.02, 0.18, d.1)) }
        }
        let sd = d.dot(self.sun);
        if self.disc > 0. {
            if self.disc >= 2. {
                // a moon with a face
                let r = 0.040;
                let e = (1. - sd * sd).max(0.).sqrt();
                if sd > 0. && e < r { let s = self.sun.cross(v(0., 1., 0.)).norm(); let u = s.cross(self.sun); let (x, y) = (d.dot(s) / r, d.dot(u) / r); let m = fbm(v(x * 2.2 + 3., y * 2.2, 1.), 4); let lim = (1. - x * x - y * y).max(0.).sqrt(); c = mixv(c, v(0.95, 0.94, 0.86) * (mix(0.42, 1.15, ss(0.32, 0.62, m)) * (0.55 + 0.45 * lim) * 0.95), ss(r, r * 0.95, e)) }
                c += self.sunc * (0.10 * sat(sd).powi(180) + 0.05 * sat(sd).powi(18));
            } else { c += self.sunc * (9. * ss(0.99965, 0.99985, sd) + 0.35 * sat(sd).powi(300) + 0.16 * sat(sd).powi(24)) }
        }
        if self.clouds > 0. && d.1 > 0.01 {
            let q = v(d.0 / (d.1 + 0.10), 0., d.2 / (d.1 + 0.10)) * 1.1 + v(t * 0.012, t * 0.006, 0.);
            let n = fbm(q, 5);
            let k = ss(0.66 - 0.34 * self.clouds, 0.92 - 0.32 * self.clouds, n) * ss(0.01, 0.22, d.1);
            if k > 0. { let l = fbm(q + v(self.sun.0, 0., self.sun.2) * 0.16, 4); let lit = sat(0.55 + (n - l) * 3.2); c = mixv(c, mixv(self.shade, self.cloud, lit) + self.sunc * (0.25 * sat(sd).powi(8) * (1. - k) * self.power * 0.3), k * 0.94) }
        }
        c
    }
    /// Colour of far air in a direction.
    pub fn haze(&self, d: V) -> V { let f = self.fogc.unwrap_or(self.low); f + self.sunc * (0.16 * self.power.min(1.5) * sat(d.dot(self.sun)).powi(8)) }
}
