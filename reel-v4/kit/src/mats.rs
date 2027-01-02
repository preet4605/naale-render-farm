//! Surfaces as data. A film names them: "brick", "cloth #aa3322", or {"kind": "wood", "color": "tan", "color2": "brown", "scale": 2}.
use crate::json::*;
use reelcore::{m::*, scene::Mat, tex::Tex};

pub const KINDS: [&str; 37] = ["plain", "skin", "cloth", "knit", "wood", "planks", "plaster", "brick", "stone", "tiles", "metal", "rusty", "concrete", "asphalt", "grass", "sand", "snow", "mud", "water", "mirror", "leaf", "fur", "hair", "paper", "glow", "windows", "leather", "silk", "bark", "eye", "wet", "gravel", "thatch", "stripes", "cable", "earth", "checks"];
#[allow(dead_code)]
pub mod k { pub const PLAIN: u8 = 0; pub const SKIN: u8 = 1; pub const CLOTH: u8 = 2; pub const KNIT: u8 = 3; pub const WOOD: u8 = 4; pub const PLANKS: u8 = 5; pub const PLASTER: u8 = 6; pub const BRICK: u8 = 7; pub const STONE: u8 = 8; pub const TILES: u8 = 9; pub const METAL: u8 = 10; pub const RUSTY: u8 = 11; pub const CONCRETE: u8 = 12; pub const ASPHALT: u8 = 13; pub const GRASS: u8 = 14; pub const SAND: u8 = 15; pub const SNOW: u8 = 16; pub const MUD: u8 = 17; pub const WATER: u8 = 18; pub const MIRROR: u8 = 19; pub const LEAF: u8 = 20; pub const FUR: u8 = 21; pub const HAIR: u8 = 22; pub const PAPER: u8 = 23; pub const GLOW: u8 = 24; pub const WINDOWS: u8 = 25; pub const LEATHER: u8 = 26; pub const SILK: u8 = 27; pub const BARK: u8 = 28; pub const EYE: u8 = 29; pub const WET: u8 = 30; pub const GRAVEL: u8 = 31; pub const THATCH: u8 = 32; pub const STRIPES: u8 = 33; pub const CABLE: u8 = 34; pub const EARTH: u8 = 35; pub const CHECKS: u8 = 36; }
#[derive(Clone, PartialEq, Debug)]
pub struct Def { aarav: bool, part1: bool, pub kind: u8, pub a: V, pub b: V, pub ro: f32, pub sp: f32, pub glow: f32, pub sss: f32, pub refl: f32, pub scale: f32, pub bump: f32, pub tex: i32, /// patterns, wear, shine: a number in `Mats::extras` plus one, 0 = none
    pub extra: u16 }
/// Default first colour, second colour, roughness, specular.
fn base(k: usize) -> (&'static str, &'static str, f32, f32) {
    match KINDS[k] {
        "skin" => ("#a9744f", "#8d5b3d", 0.60, 0.028), "cloth" => ("#4a6a8a", "#4a6a8a", 0.90, 0.018), "knit" => ("#8a3b3b", "#8a3b3b", 0.96, 0.012), "wood" => ("#8a5a34", "#4c2f1c", 0.55, 0.040),
        "planks" => ("#86603f", "#4b3324", 0.55, 0.040), "plaster" => ("#c9bda4", "#a89a80", 0.92, 0.020), "brick" => ("#96503a", "#b5aa98", 0.90, 0.020), "stone" => ("#84807a", "#5d5a56", 0.85, 0.030),
        "tiles" => ("#c9c4b8", "#8f8a80", 0.25, 0.045), "metal" => ("#a9adb3", "#7d8086", 0.28, 0.60), "rusty" => ("#6e6a68", "#7a4020", 0.60, 0.25), "concrete" => ("#9a9892", "#7f7d78", 0.90, 0.025),
        "asphalt" => ("#4b4c50", "#36373a", 0.85, 0.035), "grass" => ("#667f3e", "#42592b", 0.95, 0.015), "sand" => ("#d3b483", "#b9966a", 0.95, 0.015), "snow" => ("#e9eef5", "#cfdaea", 0.70, 0.030),
        "mud" => ("#6b5540", "#4a3a2c", 0.62, 0.040), "water" => ("#0b2128", "#0b2128", 0.05, 0.030), "mirror" => ("#101214", "#101214", 0.03, 0.040), "leaf" => ("#4f8a3a", "#2f5a24", 0.60, 0.035),
        "fur" => ("#7a5a3c", "#54391f", 0.95, 0.012), "hair" => ("#1d1714", "#1d1714", 0.70, 0.016), "paper" => ("#efe9da", "#efe9da", 0.95, 0.010), "glow" => ("#ffd890", "#ffd890", 0.90, 0.010),
        "windows" => ("#5a5f6b", "#ffcf87", 0.60, 0.040), "leather" => ("#4a2e1e", "#33200f", 0.45, 0.045), "silk" => ("#8a2f5a", "#8a2f5a", 0.66, 0.030), "bark" => ("#5a4634", "#35291f", 0.92, 0.015),
        "eye" => ("#f0eee8", "#4a2c18", 0.03, 0.070), "wet" => ("#3c4a48", "#222c2a", 0.15, 0.050), "gravel" => ("#8b857a", "#5d584f", 0.90, 0.020), "thatch" => ("#a58a58", "#6e5936", 0.95, 0.010), "checks" => ("#654735", "#ceb58e", 0.9, 0.018), "stripes" => ("#d9d2c2", "#a33a34", 0.88, 0.020), "cable" => ("#c99418", "#c99418", 0.92, 0.014), "earth" => ("#0f3d7a", "#3f6a2c", 0.55, 0.020),
        _ => ("#b9b4aa", "#b9b4aa", 0.65, 0.040),
    }
}
#[derive(Default)]
pub struct Mats { pub d: Vec<Def>, pub tex: Vec<Tex>, pub names: Vec<(String, u8)>, pub dir: String, pub texn: Vec<String>, pub extras: Vec<crate::surface::Extra> }
impl Mats {
    pub fn add(&mut self, d: Def) -> u8 {
        if let Some(i) = self.d.iter().position(|q| *q == d) { return i as u8 }
        if self.d.len() >= 250 { fail("materials", "a film can hold 250 different surfaces") }
        self.d.push(d);
        self.d.len() as u8 - 1
    }
    /// Always a new number, for surfaces that come in pairs (cloth and its border sit next to each other).
    pub fn fresh(&mut self, d: Def) -> u8 { if self.d.len() >= 250 { fail("materials", "a film can hold 250 different surfaces") } self.d.push(d); self.d.len() as u8 - 1 }
    pub fn def(&self, kind: &str, a: Option<V>, b: Option<V>) -> Def {
        let k = KINDS.iter().position(|q| *q == kind).unwrap();
        let q = base(k);
        let (ca, cb) = (a.unwrap_or(hex(q.0).unwrap()), b.unwrap_or(if let Some(a) = a { if q.0 == q.1 { a } else { let (x, y) = (hex(q.0).unwrap(), hex(q.1).unwrap()); v(a.0 * y.0 / x.0, a.1 * y.1 / x.1, a.2 * y.2 / x.2) } } else { hex(q.1).unwrap() }));
        Def { aarav: false, part1: false, kind: k as u8, a: ca, b: cb, ro: q.2, sp: q.3, glow: if kind == "glow" { 4. } else { 0. }, sss: match kind { "skin" => 0.95, "cloth" | "knit" | "cable" | "snow" => 0.25, "leaf" => 0.5, "fur" => 0.3, "paper" | "silk" => 0.2, _ => 0. }, refl: match kind { "water" | "mirror" => 1., _ => 0. }, scale: 1., bump: 1., tex: -1, extra: 0 }
    }
    pub fn aarav(&self,surface:&str)->Def {
        let mut d=self.def(match surface { "skin"=>"skin","shirt"=>"cloth","pants"=>"checks",_=>unreachable!() },None,None);
        d.aarav=true;
        d
    }
    pub fn dada(&self, surface: &str) -> Def {
        let mut d = self.def(match surface {
            "skin" => "skin", "shirt" => "cloth", "lungi" => "checks", _ => unreachable!(),
        }, None, None);
        d.part1 = true;
        d
    }
    pub fn quick(&mut self, kind: &str, a: &str) -> u8 { let c = color_word(a); let d = self.def(kind, c, None); self.add(d) }
    /// "brick", "red", "#aa3322", "cloth red", a name from the film's `materials`, or a full description.
    pub fn read(&mut self, n: &N, kind: &str) -> u8 {
        if let J::Str(s) = n.j {
            if let Some(q) = self.names.iter().find(|q| q.0 == *s) { return q.1 }
            let d = self.words(n, s, kind);
            return self.add(d);
        }
        let d = self.full(n, kind);
        self.add(d)
    }
    fn words(&self, n: &N, s: &str, kind: &str) -> Def {
        let mut k = kind;
        let mut cs = vec![];
        for w in s.split_whitespace() {
            if let Some(c) = color_word(w) { cs.push(c) } else if KINDS.contains(&w) { k = KINDS[KINDS.iter().position(|q| *q == w).unwrap()] } else {
                let all: Vec<&str> = KINDS.iter().copied().chain(COLORS.iter().map(|c| c.0)).chain(self.names.iter().map(|c| c.0.as_str())).collect();
                n.bad(&format!("\"{w}\" is no surface or colour.{} Surfaces: {}. Colours: \"#rrggbb\" or names like red, teal, cream", nearest(w, &all).map(|n| format!(" Did you mean \"{n}\"?")).unwrap_or_default(), KINDS.join(", ")))
            }
        }
        self.def(k, cs.first().copied(), cs.get(1).copied())
    }
    pub fn full(&mut self, n: &N, kind: &str) -> Def {
        if let J::Str(s) = n.j { if let Some(q) = self.names.iter().find(|q| q.0 == *s) { return self.d[q.1 as usize].clone() } return self.words(n, s, kind) }
        n.only(&["kind", "color", "color2", "rough", "shine", "glow", "mirror", "scale", "bump", "picture", "pattern", "wear", "reflect", "base"]);
        // "base" starts from a surface named in "materials" and changes only what is written
        let from = if n.has("base") { let b = n.get("base"); match self.names.iter().find(|q| q.0 == b.str()) { Some(q) => Some(self.d[q.1 as usize].clone()), None => b.bad("\"base\" names a surface from \"materials\"") } } else { None };
        let k = n.s("kind", from.as_ref().map_or(kind, |d| KINDS[d.kind as usize]));
        n.get("kind").pick(k, &KINDS);
        let c = |k: &str| { let q = n.get(k); if q.none() { None } else { Some(color(&q)) } };
        let mut d = match from { Some(mut d) => { if let Some(a) = c("color") { d.a = a; d.b = c("color2").unwrap_or(a) } else if let Some(b) = c("color2") { d.b = b } d } None => self.def(k, c("color"), c("color2")) };
        d.ro = n.f("rough", d.ro).clamp(0.02, 1.);
        d.sp = n.f("shine", d.sp);
        d.glow = n.f("glow", d.glow);
        d.refl = n.f("mirror", d.refl);
        d.scale = n.f("scale", d.scale).max(0.01);
        d.bump = n.f("bump", d.bump);
        if n.has("pattern") || n.has("wear") || n.has("reflect") {
            let mut x = if d.extra > 0 { self.extras[d.extra as usize - 1].clone() } else { Default::default() };
            if n.has("pattern") { x.pattern = Some(crate::surface::pattern(&n.get("pattern"))) }
            if n.has("wear") { x.wear = Some(crate::surface::wear(&n.get("wear"))) }
            if n.has("reflect") { x.reflect = n.f("reflect", 0.); if !(0. ..=1.).contains(&x.reflect) { n.get("reflect").bad("how much it mirrors the place round it, 0 to 1") } }
            d.extra = match self.extras.iter().position(|q| *q == x) { Some(i) => i as u16 + 1, None => { self.extras.push(x); self.extras.len() as u16 } };
        }
        if n.has("picture") { let p = n.get("picture"); d.tex = self.picture(&p) }
        d
    }
    /// Grey picture from the film's folder. `film.py` turns PNG and text signs into these PGM files.
    fn picture(&mut self, n: &N) -> i32 {
        let f = n.str();
        if let Some(i) = self.texn.iter().position(|q| q == f) { return i as i32 }
        let p = format!("{}/{}", self.dir, f);
        match Tex::load(&p) { Ok(t) => { self.tex.push(t); self.texn.push(f.into()); self.tex.len() as i32 - 1 } Err(e) => n.bad(&e) }
    }
}
/// Mortar or gap between rectangles: (0 at the gap .. 1, cell x, cell y).
fn cells(u: f32, w: f32, lu: f32, lw: f32, shift: f32, gap: f32) -> (f32, f32, f32) {
    let j = (w / lw).floor();
    let u = u + (j.rem_euclid(2.)) * shift * lu;
    let i = (u / lu).floor();
    let (a, b) = (u - i * lu, w - j * lw);
    let e = a.min(lu - a).min(b).min(lw - b);
    (ss(gap * 0.4, gap, e), i, j)
}
/// Picks the two coordinates that lie in the surface. `n` is the plain direction it faces.
fn flat(q: V, n: V) -> (f32, f32) { let a = n.abs(); if a.1 > a.0 && a.1 > a.2 { (q.0, q.2) } else if a.0 > a.2 { (q.2, q.1) } else { (q.0, q.1) } }

/// Cable knit: two ropes of yarn that cross, small stitches between. Returns (rope 0..1, stitch 0..1).
fn cable(q: V) -> (f32, f32) {
    let h = q.0 + q.2 * 0.55;
    // chunky ropes, as on a thick hand-knitted toy sweater
    let x = ((h / 0.060).rem_euclid(1.) - 0.5) * 0.060;
    let off = 0.0112 * (q.1 * 88.).sin();
    let rope = (1. - ((x - off) / 0.0102).powi(2)).max(1. - ((x + off) / 0.0102).powi(2)).max(1. - ((x.abs() - 0.0285) / 0.0040).powi(2)).max(0.);
    let st = ((q.1 + ((h / 0.0072).rem_euclid(1.) - 0.5).abs() * 0.0075) / 0.0062 * std::f32::consts::PI).sin().abs();
    (rope.sqrt(), st)
}
/// Land, sea and cloud of a planet seen from far off; `q` from its middle.
fn earth(q: V) -> (f32, f32, f32) {
    let s = q.norm();
    // bent noise: ragged coasts and swirling cloud instead of round blobs
    let w = v(fbm(s * 3.1 + v(1., 9., 2.), 3), fbm(s * 3.1 + v(7., 3., 5.), 3), fbm(s * 3.1 + v(4., 6., 8.), 3)) - v(0.5, 0.5, 0.5);
    let high = fbm(s * 2.1 + w * 1.9 + v(3., 1., 7.), 6);
    let cloud = ss(0.54, 0.80, fbm(v(s.0 * 2.6, s.1 * 6.5, s.2 * 2.6) + w * 3.4 + v(9., 2., 4.), 5));
    (high, cloud, ss(0.84, 0.92, s.1.abs() + w.0 * 0.3))
}
/// Relief in metres at `q`, a point in the owner's own space. `w` is the same point in the world, `n` which way the side faces.
pub fn relief(d: &Def, q: V, w: V, n: V, t: f32, sea: f32) -> f32 {
    if d.aarav && d.kind==k::SKIN { return aarav_height(q) }
    if d.part1 || d.aarav {
        return if d.kind == k::SKIN { dada_skin_height(q) }
            else { 0.0040 * fbm(q * 22., 3) + 0.0004 * noise(q * 420.) }
    }
    let s = q * (1. / d.scale);
    let h = match d.kind {
        k::SKIN => 0.00022 * noise(q * 400.) + 0.0002 * fbm(q * 95., 2),
        k::CLOTH | k::CHECKS | k::STRIPES => 0.0034 * fbm(q * 20., 3) + 0.0004 * noise(q * 420.),
        k::KNIT => 0.0016 * fbm(q * 24., 2) + 0.0010 * noise(v(q.0 * 260., q.1 * 90., q.2 * 260.)) + 0.0008 * noise(q * 300.),
        k::WOOD => 0.0012 * fbm(v(s.0 * 40., s.1 * 7., s.2 * 40.), 3),
        k::PLANKS => { let (u, y) = flat(s, n); let (e, i, j) = cells(y, u, 1.9, 0.165, 0.37, 0.005); 0.0032 * e + 0.0018 * fbm(v(u * 60., y * 3.5, i + j * 7.), 3) }
        k::PLASTER => 0.0045 * fbm(s * 5.5, 4) + 0.0008 * noise(q * 85.),
        k::BRICK => { let (u, y) = flat(s, n); let (e, i, j) = cells(u, y, 0.23, 0.076, 0.5, 0.009); 0.007 * e + 0.003 * fbm(s * 40., 2) + 0.003 * hash(i as i32, j as i32, 3) * e }
        k::STONE => { let (u, y) = flat(s, n); let z = 0.05 * fbm(s * 5., 2); let (e, i, j) = cells(u + z, y + z, 0.46, 0.27, 0.43, 0.028); 0.018 * e + 0.007 * fbm(s * 18., 3) + 0.010 * hash(i as i32, j as i32, 5) * e }
        k::TILES => { let (u, y) = flat(s, n); 0.0022 * cells(u, y, 0.30, 0.30, 0., 0.006).0 }
        k::METAL => 0.00022 * noise(q * 140.),
        k::RUSTY => 0.0010 * fbm(q * 60., 3),
        k::CONCRETE => 0.0022 * fbm(s * 12., 4) + 0.0005 * noise(q * 160.),
        k::ASPHALT => 0.0032 * noise(q * 95.) + 0.004 * fbm(s * 3., 3),
        k::GRASS => 0.020 * noise(v(w.0 * 65., w.1 * 8., w.2 * 65.)) + 0.035 * fbm(w * 5., 3),
        k::SAND => 0.010 * (s.0 * 28. + 9. * fbm(s * 1.3, 3)).sin().abs() + 0.0010 * noise(q * 260.),
        k::SNOW => 0.030 * fbm(s * 2.5, 3) + 0.0014 * noise(q * 170.),
        k::MUD => 0.028 * fbm(s * 5., 4) + 0.003 * noise(q * 60.),
        k::GRAVEL => 0.013 * noise(q * 42.) + 0.02 * fbm(s * 4., 3),
        k::WATER => { let a = v(w.0 * 1.6 - t * 0.35, t * 0.45, w.2 * 1.6); sea * (0.030 * noise(a) + 0.012 * noise(v(w.0 * 5. + t * 0.6, t * 0.9, w.2 * 5.)) + 0.0025 * noise(v(w.0 * 19., t * 1.8, w.2 * 19. - t))) }
        k::LEAF => 0.022 * noise(q * 34.) + 0.010 * noise(q * 90.),
        k::FUR => 0.0045 * noise(v(q.0 * 150., q.1 * 45., q.2 * 110.)) + 0.002 * noise(q * 300.),
        k::HAIR => 0.0012 * noise(v(q.0 * 760., q.1 * 50., q.2 * 700.)),
        k::CABLE => { let (r, st) = cable(s); 0.0092 * r + 0.0016 * st }
        k::LEATHER => 0.0007 * noise(q * 210.) + 0.0010 * fbm(q * 40., 2),
        k::SILK => 0.0022 * fbm(v(q.0 * 26., q.1 * 9., q.2 * 26.), 3),
        k::BARK => 0.018 * fbm(v(s.0 * 14., s.1 * 3., s.2 * 14.), 3),
        k::WET => 0.0040 * fbm(q * 30., 4) + 0.0006 * noise(q * 330.),
        k::WINDOWS => { let (u, y) = flat(s, n); if n.1.abs() > 0.7 { 0. } else { 0.02 * cells(u, y, 1.5, 3., 0., 0.35).0 } }
        k::THATCH => 0.022 * noise(v(s.0 * 60., s.1 * 9., s.2 * 60.)) + 0.012 * noise(v(s.0 * 110., s.1 * 16., s.2 * 110.)),
        _ => 0.,
    };
    h * d.bump
}
/// `wet` 0..1 darkens and polishes everything that faces up (rain).
pub fn shade(d: &Def, tex: &[Tex], q: V, w: V, n: V, wet: f32, uv: Option<(f32, f32)>) -> Mat {
    if d.aarav {
        return match d.kind {
            k::SKIN=>aarav_skin(q),
            k::CLOTH=>Mat::plain(v(0.155,0.162,0.185),0.95,0.015),
            _=>Mat::plain(v(0.018,0.030,0.052),0.9,0.02),
        }
    }
    if d.part1 {
        if d.kind == k::SKIN { return dada_skin(q) }
        if d.kind == k::CLOTH {
            let mut r = Mat::plain(v(0.66, 0.56, 0.42), 0.92, 0.015);
            r.sss = 0.2;
            return r
        }
        let stripe = |x: f32| {
            let k = x / 0.075 - (x / 0.075).floor();
            ss(0.42, 0.46, k) * ss(0.94, 0.90, k)
        };
        let k = stripe(q.1 + q.0 * 0.4) * 0.5 + stripe(q.2 + 0.3 * q.0) * 0.5;
        return Mat::plain(mixv(v(0.185, 0.085, 0.038), v(0.045, 0.018, 0.012), k), 0.93, 0.015)
    }
    let s = q * (1. / d.scale);
    let mut r = Mat { a: d.a, ro: d.ro, sp: d.sp, e: v(0., 0., 0.), sss: d.sss, refl: d.refl, env: 0. };
    let f = |k: f32, o: i32| fbm(s * k, o);
    match d.kind {
        k::SKIN => { r.a = d.a * mix(0.90, 1.10, f(55., 3)) }
        k::CLOTH | k::KNIT => { let z = f(35., 3); r.a = d.a * (0.84 + 0.30 * z); if d.a != d.b { r.a = mixv(r.a, d.b, ss(0.48, 0.56, f(6., 3))) } }
        k::CHECKS => {
            let (u,v) = flat(s,n);
            let stripe = |x: f32| ss(0.004,0.001,(x.rem_euclid(0.052)-0.026).abs());
            r.a = mixv(d.a,d.b,0.43*(stripe(u)+stripe(v))) * (0.86+0.26*f(35.,3))
        }
        k::CABLE => { let (ro, st) = cable(s); r.a = d.a * (0.42 + 0.58 * ro + 0.20 * st) * (0.90 + 0.20 * f(40., 2)) }
        k::EARTH => {
            let (high, cloud, ice) = earth(q);
            let land = ss(0.505, 0.520, high);
            // deep water, paler over the shelf; then coast, forest, dry country and mountain
            let sea = mixv(d.a * 0.55, d.a * 1.5 + v(0., 0.05, 0.04), ss(0.44, 0.51, high));
            let dry = ss(0.46, 0.60, fbm(q.norm() * 5.5 + v(2., 2., 2.), 4));
            let green = mixv(d.b * 0.55, d.b, f(14., 3));
            let ground = mixv(mixv(green, v(0.42, 0.29, 0.13), dry), v(0.19, 0.14, 0.10), ss(0.56, 0.63, high));
            let ground = mixv(ground, v(0.75, 0.76, 0.78), ss(0.63, 0.67, high));
            r.a = mixv(sea, ground, land);
            r.a = mixv(r.a, v(0.86, 0.88, 0.92), (cloud * 0.95).max(ice));
            r.ro = if land > 0.5 || cloud > 0.3 { 0.85 } else { 0.22 }
        }
        k::STRIPES => { let z = (s.1 / 0.05).floor().rem_euclid(2.); r.a = mixv(d.a, d.b, z) * (0.86 + 0.26 * f(35., 3)) }
        k::SILK => { r.a = d.a * (0.80 + 0.4 * f(14., 3)) }
        k::WOOD => { let g = fbm(v(s.0 * 30., s.1 * 4., s.2 * 30.), 4); r.a = mixv(d.a, d.b, ss(0.3, 0.7, g)) }
        k::PLANKS => { let (u, y) = flat(s, n); let (e, i, j) = cells(y, u, 1.9, 0.165, 0.37, 0.005); let g = fbm(v(u * 42., y * 2.4, i + j * 5.), 4); r.a = mixv(d.a, d.b, ss(0.3, 0.7, g)) * mix(0.7, 1.2, hash(i as i32, j as i32, 9)) * mix(0.25, 1., e); r.ro = mix(d.ro - 0.1, d.ro + 0.1, g) }
        k::PLASTER => { let (a, b) = (f(1.3, 4), f(5., 4)); r.a = mixv(d.a, d.b, ss(0.35, 0.7, a)) * mix(0.80, 1.10, b) }
        k::BRICK => { let (u, y) = flat(s, n); let (e, i, j) = cells(u, y, 0.23, 0.076, 0.5, 0.009); r.a = mixv(d.b * 0.7, d.a * mix(0.62, 1.25, hash(i as i32, j as i32, 3)), e) * mix(0.8, 1.1, f(4., 3)) }
        k::STONE => { let (u, y) = flat(s, n); let z = 0.05 * fbm(s * 5., 2); let (e, i, j) = cells(u + z, y + z, 0.46, 0.27, 0.43, 0.028); r.a = mixv(d.b * 0.4, mixv(d.a, d.b, hash(i as i32, j as i32, 5)), e) * mix(0.75, 1.15, f(9., 3)) }
        k::TILES => { let (u, y) = flat(s, n); let (e, i, j) = cells(u, y, 0.30, 0.30, 0., 0.006); r.a = mixv(d.b * 0.5, d.a * mix(0.88, 1.06, hash(i as i32, j as i32, 4)), e); r.ro = mix(0.8, d.ro, e) }
        k::METAL => { let z = f(24., 3); r.a = d.a * mix(0.8, 1.08, z); r.ro = d.ro * mix(0.8, 1.3, z) }
        k::RUSTY => { let z = ss(0.40, 0.62, f(9., 4)); r.a = mixv(d.a * 0.6, d.b * mix(0.6, 1.2, f(40., 2)), z); r.ro = mix(0.35, 0.9, z); r.sp = mix(0.35, 0.02, z) }
        k::CONCRETE | k::ASPHALT => { r.a = mixv(d.a, d.b, ss(0.3, 0.7, f(1.1, 4))) * mix(0.82, 1.12, noise(q * 60.)) }
        k::GRASS => { let z = fbm(w * 0.7, 3); let b = noise(v(w.0 * 65., w.1 * 8., w.2 * 65.)); r.a = mixv(d.b, d.a, ss(0.25, 0.75, z * 0.6 + b * 0.4)) * mix(0.55, 1.2, b) }
        k::SAND | k::MUD | k::GRAVEL | k::SNOW => { r.a = mixv(d.a, d.b, ss(0.32, 0.68, f(2.2, 4))) * mix(0.88, 1.08, noise(q * 70.)); if d.kind == k::GRAVEL { r.a = r.a * mix(0.6, 1.25, noise(q * 42.)) } }
        k::LEAF => { let z = noise(q * 34.); r.a = mixv(d.b, d.a, ss(0.2, 0.8, 0.5 * z + 0.5 * f(4., 3))) * mix(0.6, 1.15, z) }
        k::FUR => { let z = noise(v(q.0 * 150., q.1 * 45., q.2 * 110.)); r.a = mixv(d.a, d.b, ss(0.35, 0.65, f(5., 3))) * mix(0.65, 1.2, z) }
        k::HAIR => { r.a = d.a * mix(0.6, 1.4, noise(v(q.0 * 700., q.1 * 36., q.2 * 650.))) }
        k::LEATHER => { r.a = mixv(d.a, d.b, f(8., 3)) }
        k::BARK => { r.a = mixv(d.a, d.b, ss(0.3, 0.7, fbm(v(s.0 * 14., s.1 * 3., s.2 * 14.), 3))) }
        k::THATCH => { r.a = mixv(d.a, d.b, noise(v(s.0 * 60., s.1 * 9., s.2 * 60.))) }
        k::WET => { let z = f(12., 4); r.a = mixv(d.a, d.b, ss(0.25, 0.75, z)); let s = ss(0.52, 0.66, f(17., 3)); r.ro = mix(0.88, 0.60, s); r.sp = mix(0.010, 0.024, s); r.a = r.a * mix(1.12, 0.62, s) }
        k::WINDOWS => if n.1.abs() < 0.7 {
            // wall with rows of windows; `glow` lights some of them with the second colour
            let (u, y) = flat(s, n);
            let (e, i, j) = cells(u, y, 1.5, 3., 0., 0.35);
            let on = hash(i as i32, j as i32, 11 + (n.0 * 3.) as i32);
            r.a = d.a * mix(0.8, 1.1, f(0.8, 3));
            if e > 0.5 { r.a = v(0.02, 0.025, 0.035); r.ro = 0.12; r.sp = 0.05; if on < 0.42 { r.e = d.b * (d.glow * (0.35 + 1.3 * on)) } }
        },
        _ => {}
    }
    if d.tex >= 0 {
        // the picture: black shows the first colour, white the second
        if let Some((u, y)) = uv { let k = tex[d.tex as usize].s(u, y); r.a = mixv(r.a, d.b, k); if d.glow > 0. { r.e = mixv(d.a * 0.12, d.b, k) * d.glow } }
    } else if d.glow > 0. && d.kind != k::WINDOWS { r.e = d.a * d.glow; }
    if wet > 0. && d.refl <= 0. && d.glow <= 0. {
        let up = ss(0.3, 0.9, n.1);
        let pud = up * ss(0.46, 0.60, fbm(v(w.0 * 0.9, 1., w.2 * 0.9), 3)) * wet;
        let k = wet * (0.35 + 0.65 * up);
        r.a = r.a * mix(1., 0.55, k);
        r.ro = mix(r.ro, 0.30, k * 0.8);
        if pud > 0.05 { r.ro = mix(r.ro, 0.05, pud); r.refl = 0.75 * pud; r.a = r.a * mix(1., 0.4, pud) }
    }
    r
}

// Part 1 uses group-local coordinates on the body and head-local coordinates on the face.
pub fn aarav_height(q:V)->f32 { 0.00055*noise(q*420.)+0.0004*noise(q*120.) }
fn aarav_skin(q:V)->Mat {
    let mut r=Mat::plain(v(0.44,0.245,0.145)*mix(0.86,1.1,fbm(q*55.,3)),0.45,0.04);
    r.sss=1.;
    r
}
fn dada_skin_height(q: V) -> f32 {
    0.00055 * noise(q * 420.) + 0.0006 * fbm(q * 95., 2)
}

fn dada_skin(q: V) -> Mat {
    let mut r = Mat::plain(v(0.30, 0.172, 0.108) * mix(0.72, 1.15, fbm(q * 55., 3)), 0.5, 0.04);
    r.sss = 0.9;
    r
}

pub fn dada_height(q: V, m: u8) -> f32 {
    match m {
        crate::face::SKIN => dada_skin_height(q),
        crate::face::HAIR => 0.0022 * noise(v(q.0 * 330., q.1 * 60., q.2 * 200.)),
        _ => 0.,
    }
}

pub fn dada_face(h: &crate::face::Head, q: V, m: u8) -> Mat {
    use crate::face;
    match m {
        face::HAIR if h.d.aarav => Mat::plain(v(0.014,0.011,0.009),0.52,0.035),
        face::HAIR => {
            let n = noise(v(q.0 * 260., q.1 * 60., q.2 * 200.));
            let mut r = Mat::plain(v(0.62, 0.58, 0.52) * mix(0.55, 1.1, n), 0.7, 0.03);
            r.sss = 0.4;
            r
        }
        face::EYE => {
            let e = (q - v(0.0315 * q.0.signum(), 0.0065, 0.0715)).norm();
            let an = e.dot(h.gaze.norm()).clamp(-1., 1.).acos();
            let ir = ss(0.50, 0.44, an);
            let lim = ss(0.36, 0.46, an) * ir;
            let pu = ss(0.24, 0.19, an);
            let stx = 0.6 + 0.8 * noise(v(an * 9., (e.1 - h.gaze.1).atan2(e.0 - h.gaze.0) * 9., 1.));
            let a = mixv(v(0.62, 0.55, 0.48), v(0.125, 0.055, 0.020) * stx, ir);
            let mut r = Mat::plain(a * (1. - 0.7 * lim) * (1. - 0.97 * pu) * 0.9, 0.045, 0.045);
            if h.amber > 0. {
                // Naale Baa part 2: amber iris with a dark pupil.
                let c = mixv(v(0.05, 0.045, 0.04), v(0.10, 0.055, 0.012), ss(0.95, 0.75, an));
                r.a = mixv(r.a, c, h.amber);
                r.e = mixv(v(0.10, 0.045, 0.008), v(1.7, 0.80, 0.16), ss(0.62, 0.25, an)) * (1. - pu * 0.97) * 0.8 * h.amber;
            }
            r
        }
        _ => {
            let mut r = if h.d.aarav { aarav_skin(q) } else { dada_skin(q) };
            let a = v(q.0.abs(), q.1, q.2);
            let sock = ss(0.030, 0.012, (a - v(0.0315, 0.004, 0.088)).len());
            r.a = mixv(r.a, v(r.a.0 * 0.62, r.a.1 * 0.45, r.a.2 * 0.48), sock * 0.7);
            let warm = ss(0.03, 0., (a - v(0., -0.022, 0.108)).len())
                + ss(0.03, 0., (a - v(0.045, -0.018, 0.07)).len()) * 0.6;
            r.a = v(r.a.0 * (1. + 0.12 * warm), r.a.1 * (1. - 0.12 * warm), r.a.2 * (1. - 0.1 * warm));
            if h.d.aarav { r.a=r.a*(1.-0.42*(ss(-0.028,-0.05,q.1)*ss(0.02,0.05,q.2)*noise(q*900.))) }
            if m == face::LIP {
                r.a = mixv(r.a, if h.d.aarav { v(0.30,0.105,0.075) } else { v(0.17, 0.065, 0.045) }, 0.75);
                r.ro = 0.33;
            }
            r
        }
    }
}
