//! People: proportions from age and build, poses as numbers that blend, clothes, hair, hands.
use crate::face::{self, Do, Head};
use crate::solid::*;
use reelcore::{m::*, scene::*};
use std::sync::Arc;

pub const UP: V = v(0., 1., 0.);
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Top { Tee, Shirt, Kurta, Sweater, Hoodie, Jacket, Suit, Coat, Frock, Sari, Robe, Vest, Armor, Rags, Pinafore, Bodysuit }
pub const TOPS: [&str; 16] = ["tee", "shirt", "kurta", "sweater", "hoodie", "jacket", "suit", "coat", "frock", "sari", "robe", "vest", "armor", "rags", "pinafore", "bodysuit"];
pub fn top(i: usize) -> Top { use Top::*; [Tee, Shirt, Kurta, Sweater, Hoodie, Jacket, Suit, Coat, Frock, Sari, Robe, Vest, Armor, Rags, Pinafore, Bodysuit][i] }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Bottom { Trousers, Loose, Shorts, Skirt, Wrap, Tight }
pub const BOTTOMS: [&str; 6] = ["trousers", "loose", "shorts", "skirt", "wrap", "tight"];
pub fn bottom(i: usize) -> Bottom { use Bottom::*; [Trousers, Loose, Shorts, Skirt, Wrap, Tight][i] }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shoe { Bare, Shoes, Boots, Sandals }
pub const SHOES: [&str; 4] = ["bare", "shoes", "boots", "sandals"];
pub fn shoe(i: usize) -> Shoe { [Shoe::Bare, Shoe::Shoes, Shoe::Boots, Shoe::Sandals][i] }
pub const EXTRAS: [&str; 19] = ["shawl", "scarf", "cape", "cap", "turban", "hood", "backpack", "belt", "horns", "helmet", "tie", "ribbon", "placket", "crown", "pauldrons","ribs","torn_wrap","shirt_collar","shirt_straight"];

#[derive(Clone)]
pub struct Person { pub growth:f32, pub hand_long:f32, pub hand_thin:f32, pub part1:bool, pub feet_full:f32,
    pub h: f32, pub age: f32, pub man: f32, pub build: f32, pub face: Arc<face::Def>,
    /// shapes built from data and worn over the body (see `costume`)
    pub costume: Option<Arc<crate::costume::Costume>>,
    pub skin: u8, pub nail: u8, pub hair: u8, pub top: Top, pub topm: u8, pub under: u8, pub bottom: Bottom, pub botm: u8, pub shoe: Shoe, pub shoem: u8, pub sole: u8,
    /// (which of EXTRAS, material; the next material number is its trim)
    pub extra: Vec<(usize, u8)>,
    pub arms: f32, pub legs: f32, pub neck: f32, pub head: f32, pub fingers: f32, pub chalk: Option<[u8; 3]>, pub loose: f32, pub claws: bool,
}
impl Person { pub fn has(&self, e: &str) -> Option<u8> { self.extra.iter().find(|q| EXTRAS[q.0] == e).map(|q| q.1) } }
/// Lengths in metres.
#[derive(Clone, Copy)]
pub struct Size { pub ph: f32, pub l1: f32, pub l2: f32, pub l3: f32, pub sw: f32, pub ua: f32, pub fa: f32, pub th: f32, pub sn: f32, pub hw: f32, pub ank: f32, pub hs: f32, pub nr: f32, pub hand: f32, pub k: f32, pub wide: f32 }
pub fn size(q: &Person) -> Size {
    if q.face.aarav {
        return Size { ph: 0.91, l1: 0.37, l2: 0.195, l3: 0.15, sw: 0.178, ua: 0.29, fa: 0.26,
            th: 0.43, sn: 0.42, hw: 0.09, ank: 0.075, hs: 1., nr: 0.047, hand: 1., k: 1., wide: 1. }
    }
    if q.part1 {
        return Size { ph: 0.90, l1: 0.36, l2: 0.185, l3: 0.14, sw: 0.175, ua: 0.29, fa: 0.255,
            th: 0.43, sn: 0.42, hw: 0.095, ank: 0.079, hs: 1., nr: 0.045, hand: 1., k: 1., wide: 1. }
    }
    let c = 1. - ss(9., 19., q.age);
    let h = q.h;
    let m = |a: f32, b: f32| mix(a, b, c);
    let man = q.man * (1. - c);
    let lk = q.legs;
    let ank = m(0.042, 0.045) * h;
    let ph = (m(0.530, 0.504) * h - ank) * lk + ank;
    let mut z = Size { ph, l1: m(0.2085, 0.2114) * h, l2: m(0.0985, 0.1010) * h * mix(1., q.neck, 0.6), l3: m(0.0690, 0.0880) * h * mix(1., q.neck, 0.35) * q.head.max(0.8), sw: (m(0.087, 0.077) + 0.014 * man) * h * (1. + 0.10 * q.build), ua: m(0.169, 0.167) * h * q.arms, fa: m(0.149, 0.154) * h * q.arms,
        th: m(0.252, 0.236) * h * lk, sn: m(0.245, 0.232) * h * lk, hw: m(0.053, 0.047) * h * (1. - 0.06 * man), ank, hs: m(1.09 + 0.05 * man, 1.085) * (h / m(1.62, 1.23)).powf(0.35) * q.head, nr: m(0.0325, 0.0240) + 0.012 * man + 0.006 * q.build.max(0.), hand: m(0.90, 0.74) * (h / m(1.55, 1.23)).powf(0.8) * (1. + 0.05 * man), k: h / 1.51, wide: 1. + 0.24 * q.build + 0.05 * man };
    if q.face.toy != 0 { z.wide *= 1.08; z.hw *= 1.16; z.nr *= 1.45; z.hand *= 1.18; z.hs *= 1.0 }
    z
}

/// A pose. All numbers, so any two poses blend. Sideways values count outward from the body on both sides.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct P {
    /// out to the right, height (1 = standing), forward
    pub pelvis: [f32; 3],
    /// bend forward, sideways, shoulders turned against the hips, rounding of the upper back (radians)
    pub lean: f32, pub tilt: f32, pub twist: f32, pub curve: f32,
    /// down, to the right, onto the right shoulder
    pub head: [f32; 3],
    /// from the shoulder in arm lengths (out, up, forward); finger direction; palm direction; where the elbow goes
    pub hand: [[f32; 3]; 2], pub hf: [[f32; 3]; 2], pub hn: [[f32; 3]; 2], pub pole: [[f32; 3]; 2],
    /// thumb and four fingers: 0 straight, 1.4 closed
    pub curl: [[f32; 5]; 2], pub spread: [f32; 2], pub thumb: [f32; 2],
    /// from the point under the pelvis in leg lengths
    pub foot: [[f32; 3]; 2], pub knee: [[f32; 3]; 2], pub heel: [f32; 2],
    /// 1 = on the back, -1 = face down; height off the ground in metres at 1.5 m tall
    pub lay: f32, pub lift: f32,
}
const NP: usize = std::mem::size_of::<P>() / 4;
impl P {
    pub fn mix(a: &P, b: &P, t: f32) -> P {
        // SAFETY: P is repr(C) and holds nothing but f32
        unsafe { let (x, y): ([f32; NP], [f32; NP]) = (std::mem::transmute(*a), std::mem::transmute(*b)); let mut o = [0f32; NP]; for i in 0..NP { o[i] = x[i] + (y[i] - x[i]) * t } std::mem::transmute(o) }
    }
    fn hands(mut self, at: [f32; 3], f: [f32; 3], n: [f32; 3], c: f32) -> P { for i in 0..2 { self = self.one(i, at, f, n, c) } self }
    pub fn one(mut self, i: usize, at: [f32; 3], f: [f32; 3], n: [f32; 3], c: f32) -> P { self.hand[i] = at; self.hf[i] = f; self.hn[i] = n; self.curl[i] = grip(c); if c > 1. { self.thumb[i] = -2. } self }
    fn elbows(mut self, q: [f32; 3]) -> P { self.pole = [q, q]; self }
    fn feet(mut self, a: [f32; 3], b: [f32; 3]) -> P { self.foot = [a, b]; self }
    fn knees(mut self, a: [f32; 3]) -> P { self.knee = [a, a]; self }
}
pub fn grip(c: f32) -> [f32; 5] { if c > 1. { [0.95, 1.40, 1.42, 1.44, 1.46] } else { [0.25 + 0.5 * c, 0.24 + 0.95 * c, 0.30 + 0.95 * c, 0.35 + 0.95 * c, 0.42 + 0.92 * c] } }
pub const POSES: [&str; 43] = ["stand", "relaxed", "sit", "floor", "squat", "kneel", "lie", "sleep", "crawl", "hunch", "bow", "cross", "hips", "surrender", "cheer", "scared", "cower", "hush", "namaste", "phone", "read", "think", "guard", "punch", "power", "float", "carry", "push", "fall", "zombie", "aim", "shrug", "explain", "listen", "hold", "cry", "salute", "drive", "climb", "hug", "spider", "sprawl", "shrink"];
pub fn pose(name: &str) -> P {
    let st = P { pelvis: [0., 1., 0.], lean: 0.02, tilt: 0., twist: 0., curve: 0.03, head: [0.; 3], hand: [[0.10, -0.94, 0.09]; 2], hf: [[0.02, -1., 0.14]; 2], hn: [[-1., 0., 0.]; 2], pole: [[0.35, 0., -1.]; 2], curl: [grip(0.05); 2], spread: [0.04; 2], thumb: [0.7; 2], foot: [[0.095, 0., 0.02]; 2], knee: [[0.12, 0., 1.]; 2], heel: [0.; 2], lay: 0., lift: 0. };
    let sit = { let mut p = st.hands([-0.06, -0.60, 0.62], [-0.18, -0.10, 1.], [0., -1., 0.], 0.05).feet([0.11, 0., 0.50], [0.11, 0., 0.46]).elbows([0.9, -0.4, -0.4]); p.pelvis = [0., 0.56, 0.]; p.lean = 0.05; p };
    match name {
        "stand" => st,
        "relaxed" => { let mut p = st; p.pelvis[0] = 0.035; p.tilt = -0.05; p.foot = [[0.075, 0., 0.], [0.16, 0., 0.09]]; p.curve = 0.08; p.head[2] = 0.05; p }
        "sit" => sit,
        "floor" => { let mut p = st.hands([-0.10, -0.52, 0.52], [-0.4, -0.35, 0.8], [0., -1., 0.], 0.1).feet([-0.02, 0.03, 0.34], [0.06, 0.03, 0.24]).knees([1.3, 0.45, 0.6]).elbows([1., -0.3, -0.3]); p.pelvis = [0., 0.135, 0.]; p.lean = 0.10; p.curve = 0.12; p }
        "squat" => { let mut p = st.hands([-0.05, -0.55, 0.62], [-0.3, -0.7, 0.6], [-0.6, -0.4, 0.], 0.2).feet([0.15, 0., 0.10], [0.15, 0., 0.10]).knees([0.55, 0.5, 1.]); p.pelvis = [0., 0.30, -0.08]; p.lean = 0.50; p.curve = 0.15; p.head[0] = -0.35; p.heel = [0.1; 2]; p }
        "kneel" => { let mut p = st.hands([0.02, -0.80, 0.30], [0., -0.8, 0.6], [-0.5, -0.4, 0.], 0.1).feet([0.10, 0., -0.36], [0.12, 0., 0.42]).elbows([0.6, 0., -1.]); p.pelvis = [0., 0.58, 0.]; p.lean = 0.12; p.heel = [1.2, 0.]; p }
        "lie" => { let mut p = st.hands([0.20, -0.92, 0.02], [0.05, -1., 0.], [-1., 0., 0.2], 0.1); p.lay = 1.; p.lift = 0.105; p.foot = [[0.10, 0.02, 0.02]; 2]; p }
        "sleep" => { let mut p = st.hands([-0.35, -0.42, 0.42], [-0.7, 0.2, 0.5], [0., -0.2, -1.], 0.2).elbows([0.9, -0.5, 0.]); p.lay = 1.; p.lift = 0.105; p.head = [0.10, 0.35, 0.]; p }
        "crawl" => { let mut p = st.hands([0.06, -0.10, 0.97], [0., 0.25, 1.], [0., -0.2, 1.], 0.0).feet([0.10, 0., -0.46], [0.10, 0., -0.46]).knees([0.2, -1., 0.4]).elbows([0.8, 0., -0.6]); p.pelvis = [0., 0.52, 0.]; p.lean = 1.36; p.head[0] = -1.05; p.heel = [1.3; 2]; p.hand = [[0.05, -0.93, 0.18], [0.05, -0.93, 0.30]]; p.hf = [[0., 0.0, 1.]; 2]; p.hn = [[0., -1., 0.]; 2]; p }
        "hunch" => { let mut p = st.hands([0.16, -0.86, 0.34], [0., -1., 0.35], [-0.8, 0., -0.3], 0.45); p.lean = 0.34; p.curve = 0.50; p.head[0] = -0.42; p.pelvis = [0., 0.93, -0.03]; p }
        // on hands and feet with the joints up: for things that are no longer people
        "spider" => { let mut p = st.feet([0.34, 0., -0.30], [0.34, 0., -0.24]).knees([1.1, 1.2, -0.2]).elbows([1., 0.9, -0.3]); p.pelvis = [0., 0.44, 0.]; p.lean = 1.42; p.curve = 0.05; p.head = [-1.25, 0., 0.5]; p.heel = [0.9; 2]; p.hand = [[0.42, -0.72, 0.22], [0.42, -0.72, 0.34]]; p.hf = [[0.3, 0., 1.]; 2]; p.hn = [[0., -1., 0.]; 2]; p.spread = [0.16; 2]; p }
        "bow" => { let mut p = st.hands([0.06, -0.88, 0.30], [0., -1., 0.3], [-0.6, 0., -0.5], 0.1); p.lean = 0.85; p.curve = 0.2; p.pelvis = [0., 0.98, -0.12]; p.head[0] = 0.15; p }
        "cross" => { let mut p = st.one(0, [-0.62, -0.42, 0.44], [-0.95, 0.10, 0.10], [0., -0.3, -1.], 0.35).one(1, [-0.52, -0.50, 0.52], [-0.95, 0.22, -0.05], [0., -0.2, -1.], 0.35).elbows([0.75, -0.7, 0.1]); p.curve = 0.02; p }
        "hips" => st.hands([0.02, -0.72, 0.08], [-0.45, -0.75, 0.45], [-0.8, 0.1, -0.5], 0.35).elbows([1., 0., -0.55]),
        "surrender" => { let mut p = st.hands([0.32, 0.42, 0.34], [0.05, 1., 0.05], [0., 0., 1.], 0.0).elbows([1., -0.5, 0.]); p.spread = [0.12; 2]; p }
        "cheer" => { let mut p = st.hands([0.38, 0.86, 0.12], [0.2, 1., 0.05], [-0.2, 0., 1.], 1.2).elbows([1., 0., 0.]); p.head[0] = -0.22; p }
        "scared" => { let mut p = st.hands([-0.12, -0.16, 0.50], [-0.10, 0.95, -0.10], [-0.2, 0., 1.], 0.10).elbows([0.75, -0.9, 0.]); p.pelvis = [0., 0.955, -0.05]; p.lean = -0.10; p.curve = 0.18; p.spread = [0.13; 2]; p.head = [0.05, 0., 0.]; p.foot = [[0.10, 0., 0.03], [0.12, 0., -0.12]]; p }
        "cower" => { let mut p = st.hands([-0.30, 0.18, 0.46], [-0.45, 0.80, -0.35], [0.1, -0.2, -1.], 0.25).feet([0.13, 0., 0.12], [0.15, 0., 0.02]).knees([0.3, 0.4, 1.]).elbows([0.5, -0.8, 0.5]); p.pelvis = [0., 0.36, -0.06]; p.lean = 0.62; p.curve = 0.45; p.head[0] = 0.45; p.heel = [0.3; 2]; p }
        "sprawl" => { let mut p = st.hands([0.10, -0.60, 0.10], [0.2, -0.3, 0.9], [0., -1., 0.], 0.2).feet([0.10, 0.02, 0.88], [0.09, 0.02, 0.80]).knees([0.15, 1., 0.3]).elbows([0.8, -0.2, -0.8]); p.pelvis = [0., 0.135, 0.]; p.lean = -0.16; p.curve = 0.16; p }
        "shrink" => { let mut p = st.hands([-0.20, 0.02, 0.44], [-0.15, 0.95, -0.10], [-0.2, 0., 1.], 0.15).elbows([0.55, -0.95, 0.25]).knees([0.22, 0.2, 1.]).feet([0.12, 0., 0.02], [0.13, 0., -0.06]); p.pelvis = [0., 0.70, -0.12]; p.lean = 0.22; p.curve = 0.40; p.head = [0.16, 0., 0.]; p.spread = [0.14; 2]; p }
        "hush" => { let mut p = st.hands([-0.40, 0.10, 0.42], [-0.9, 0.22, 0.], [0., 0., -1.], 0.1).elbows([0.75, -0.9, 0.15]); p.curve = 0.10; p.pelvis = [0., 0.97, -0.03]; p }
        "namaste" => { let mut p = st.hands([-0.232, -0.20, 0.47], [0.02, 1., 0.22], [-1., 0., 0.05], 0.0).elbows([1., -0.5, -0.1]); p.spread = [0.; 2]; p.thumb = [1.; 2]; p.head[0] = 0.18; p.lean = 0.08; p }
        "phone" => { let mut p = st.one(0, [-0.30, -0.34, 0.56], [-0.30, 0.65, 0.40], [-0.2, 0.5, -0.9], 0.5); p.pole[0] = [0.6, -1., 0.]; p.head[0] = 0.42; p.curve = 0.16; p }
        "read" => { let mut p = st.hands([-0.18, -0.36, 0.58], [-0.35, 0.35, 0.8], [-0.5, 0.75, -0.2], 0.35).elbows([0.6, -1., 0.]); p.head[0] = 0.46; p.curve = 0.14; p }
        "think" => { let mut p = st.one(0, [-0.42, 0.06, 0.42], [-0.35, 0.85, -0.10], [-0.4, 0., -1.], 0.75).one(1, [-0.62, -0.46, 0.42], [-1., 0., 0.1], [0., 0.8, -0.4], 0.4); p.pole = [[0.2, -1., 0.3], [0.8, -0.6, 0.]]; p.head = [0.08, 0., 0.10]; p }
        "guard" => { let mut p = st.one(0, [-0.18, -0.02, 0.46], [-0.1, 0.55, 0.8], [-0.8, 0., -0.3], 1.2).one(1, [-0.05, -0.02, 0.62], [-0.1, 0.45, 0.9], [-0.8, 0., -0.3], 1.2).feet([0.16, 0., -0.24], [0.13, 0., 0.24]).elbows([0.5, -1., 0.]); p.pelvis = [0., 0.92, 0.]; p.twist = -0.35; p.lean = 0.12; p.head[0] = 0.12; p.head[1] = -0.3; p }
        "punch" => { let mut p = st.one(0, [-0.25, 0.02, 0.96], [0., 0., 1.], [0., -1., 0.], 1.2).one(1, [-0.10, -0.10, 0.36], [-0.1, 0.5, 0.8], [-0.8, 0., -0.3], 1.2).feet([0.17, 0., -0.36], [0.13, 0., 0.34]).elbows([0.6, -1., 0.]); p.pelvis = [0., 0.88, 0.06]; p.twist = 0.55; p.lean = 0.20; p.heel = [0.5, 0.]; p.head[1] = 0.25; p }
        "power" => { let mut p = st.hands([0.42, -0.74, 0.02], [0.35, -0.9, 0.15], [-0.4, 0.1, 0.9], 0.45).feet([0.24, 0., 0.02], [0.24, 0., 0.]).elbows([1., 0.1, -0.5]); p.pelvis = [0., 0.955, 0.]; p.lean = -0.08; p.head[0] = 0.10; p.spread = [0.15; 2]; p }
        "float" => { let mut p = st.hands([0.50, -0.62, 0.12], [0.55, -0.7, 0.2], [-0.2, -0.4, 0.8], 0.15).feet([0.05, 0.05, -0.06], [0.07, 0.16, -0.14]); p.lift = 0.45; p.heel = [1.1; 2]; p.head[0] = -0.12; p.lean = -0.08; p }
        "carry" => st.hands([-0.05, -0.44, 0.66], [-0.45, 0.05, 0.9], [-0.7, 0.7, 0.], 0.35).elbows([0.5, -1., -0.2]),
        "push" => { let mut p = st.hands([-0.05, -0.08, 0.86], [0., 0.9, 0.35], [0., -0.1, 1.], 0.0).feet([0.10, 0., -0.42], [0.10, 0., 0.12]).elbows([0.7, -0.8, 0.]); p.pelvis = [0., 0.88, -0.04]; p.lean = 0.42; p.heel = [0.6, 0.]; p.head[0] = -0.2; p }
        "fall" => { let mut p = st.hands([0.55, 0.45, 0.30], [0.4, 0.8, 0.2], [0., 0.2, 1.], 0.05).feet([0.15, 0.16, 0.30], [0.22, 0.08, -0.05]).elbows([1., 0., 0.]); p.lean = -0.55; p.pelvis = [0., 0.86, -0.05]; p.spread = [0.15; 2]; p.head[0] = 0.25; p }
        "zombie" => { let mut p = st.hands([0.0, -0.06, 0.90], [0., -0.35, 0.9], [0., -1., 0.], 0.35).elbows([0.9, -0.3, 0.]); p.head = [0.12, 0., 0.32]; p.tilt = 0.10; p.lean = 0.10; p.foot = [[0.10, 0., 0.10], [0.13, 0., -0.12]]; p }
        "aim" => { let mut p = st.one(0, [-0.36, -0.02, 0.86], [-0.05, 0.05, 1.], [-1., 0., 0.], 0.85).one(1, [-0.44, -0.10, 0.74], [-0.45, 0.2, 0.9], [-0.7, 0.4, 0.], 0.75).feet([0.14, 0., -0.16], [0.13, 0., 0.18]).elbows([0.7, -1., 0.]); p.lean = 0.06; p }
        "shrug" => { let mut p = st.hands([0.30, -0.42, 0.46], [0.75, 0.10, 0.6], [0., 1., 0.1], 0.1).elbows([0.4, -1., -0.3]); p.curve = 0.12; p.head[2] = 0.16; p }
        "explain" => { let mut p = st.one(0, [0.08, -0.32, 0.60], [0.15, 0.25, 0.95], [-0.5, 0.8, 0.], 0.15).one(1, [-0.02, -0.46, 0.56], [-0.2, 0.2, 0.95], [-0.7, 0.6, 0.], 0.2).elbows([0.7, -1., -0.2]); p.spread = [0.09; 2]; p }
        "listen" => { let mut p = st.one(0, [-0.10, 0.36, 0.10], [-0.35, 0.8, -0.35], [-0.6, 0., 0.7], 0.25); p.pole[0] = [1., -0.3, 0.2]; p.head = [0.02, -0.25, 0.22]; p.lean = 0.10; p }
        "hold" => { let mut p = st.one(0, [-0.02, -0.36, 0.60], [-0.10, 0.10, 1.], [-1., 0., 0.], 0.9); p.pole[0] = [0.4, -1., -0.2]; p }
        "cry" => { let mut p = st.hands([-0.38, 0.20, 0.36], [-0.25, 0.95, -0.15], [0., 0.1, -1.], 0.22).elbows([0.55, -1., 0.3]); p.head[0] = 0.40; p.curve = 0.30; p.lean = 0.10; p }
        "salute" => { let mut p = st.one(0, [0.02, 0.44, 0.26], [-0.80, 0.42, 0.05], [0., -0.55, 0.6], 0.0); p.pole[0] = [1., 0., 0.2]; p.spread[0] = 0.; p }
        "drive" => { let mut p = sit.hands([-0.12, -0.24, 0.80], [-0.4, 0.6, 0.6], [-0.4, -0.5, 0.6], 0.9).feet([0.09, 0.04, 0.66], [0.09, 0.04, 0.62]).elbows([0.8, -0.8, 0.]); p.pelvis = [0., 0.48, 0.]; p.lean = -0.10; p }
        "climb" => { let mut p = st.one(0, [0.02, 0.86, 0.34], [0., 1., 0.1], [0., 0., 1.], 0.7).one(1, [0.05, 0.40, 0.55], [0., 1., 0.1], [0., 0., 1.], 0.7).feet([0.12, 0.26, 0.20], [0.12, 0.02, 0.18]).knees([0.6, 0., 1.]); p.head[0] = -0.35; p }
        "hug" => { let mut p = st.one(0, [-0.55, -0.12, 0.60], [-0.95, 0.15, 0.1], [0., 0., -1.], 0.2).one(1, [-0.45, -0.32, 0.62], [-0.95, 0.1, 0.1], [0., 0., -1.], 0.2).elbows([1., -0.4, 0.1]); p.head = [0.15, 0., 0.22]; p }
        _ => st,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Hand { pub pos: V, pub f: V, pub n: V, pub curl: [f32; 5], pub spread: f32, pub thumb: f32 }
/// World positions of the joints. Index 0 = the person's right.
#[derive(Clone)]
pub struct Fig { pub pelvis: V, pub chest: V, pub neck: V, pub head: V, pub side: V, pub hside: V, pub up: V, pub fwd: V, pub hf: V, pub hu: V, pub gaze: V, pub hands: [Hand; 2], pub sho: [V; 2], pub el: [V; 2], pub hip: [V; 2], pub knee: [V; 2], pub feet: [V; 2], pub footf: [V; 2], pub heel: [f32; 2], pub kpole: [V; 2], pub o: V, pub f: V }
/// What the scene asks of the body on top of the pose.
#[derive(Clone, Default)]
pub struct Over { pub feet: Option<([V; 2], [f32; 2], f32)>, pub hands: [Option<(Hand, f32)>; 2], pub look: Option<(V, f32)>, pub bob: f32, pub breath: f32, pub toes: Option<[V; 2]>, pub palms: Option<([V; 2], f32)> }

pub fn figure(q: &Person, z: &Size, p: &P, o: V, f: V, ov: &Over) -> Fig {
    let f = v(f.0, 0., f.2).norm();
    let s = f.cross(UP).norm();
    // lying down tips the whole frame over
    let a = p.lay * std::f32::consts::FRAC_PI_2;
    let (u, fw) = (UP * a.cos() - f * a.sin(), f * a.cos() + UP * a.sin());
    let lift = p.lift * z.k;
    let o2 = o + UP * lift - u * (z.ph * p.lay.abs() * 0.9);
    let basis = |x: f32, y: f32, w: f32| s * x + u * y + fw * w;
    let hs = s.rot(u, 0.);
    let leg = z.th + z.sn;
    let mut pelvis = o2 + basis(p.pelvis[0] * z.k, p.pelvis[1] * z.ph + ov.bob, p.pelvis[2] * z.ph);
    let sit = o2 + basis(p.pelvis[0] * z.k * 0., 0., p.pelvis[2] * 0.);
    let bend = |l: f32, t: f32| { let d = u * l.cos() + fw * l.sin(); (d + s * t).norm() };
    let d1 = bend(p.lean, p.tilt);
    let d2 = bend(p.lean + p.curve, p.tilt * 1.2);
    let d3 = bend(p.lean + p.curve * 1.5 + p.head[0] * 0.35, p.tilt + p.head[2] * 0.35);
    let b = ov.breath;
    let chest = pelvis + d1 * z.l1 + UP * (0.0035 * b * z.k);
    let neck = chest + d2 * z.l2 + fw * (0.010 * z.k) + UP * (0.001 * b);
    let head0 = neck + d3 * z.l3 + fw * (0.018 * z.k);
    let side = (s.rot(d1, -p.twist)).norm();
    let side = (side - d1 * side.dot(d1)).norm();
    let up = d1;
    let fwd = up.cross(side).norm();
    // head: pose first, then what it looks at
    let (sy, cy) = (p.head[1] + 0.35 * -p.twist).sin_cos();
    let (sp, cp) = (p.head[0] + (p.lean + p.curve) * 0.35).sin_cos();
    let flat = fw * cy + s * sy;
    let mut hf = (flat * cp - u * sp).norm();
    let mut hu = (u * cp + flat * sp).norm();
    let mut gaze = hf;
    if let Some((at, w)) = ov.look {
        let want = (at - head0).norm();
        // the neck turns at most 70 degrees and tips 45; the eyes do the rest
        let rel = v(want.dot(s), want.dot(u), want.dot(fw));
        let yaw = rel.0.atan2(rel.2).clamp(-1.2, 1.2) * 0.80;
        let pit = rel.1.clamp(-0.99, 0.99).asin().clamp(-0.8, 0.8) * 0.72;
        let t = (fw * yaw.cos() + s * yaw.sin()) * pit.cos() + u * pit.sin();
        hf = mixv(hf, t, w).norm();
        hu = (mixv(hu, u, w) - hf * mixv(hu, u, w).dot(hf)).norm();
        gaze = mixv(gaze, want, w).norm();
    }
    let hs_ = hu.cross(hf);
    hu = (hu * p.head[2].cos() - hs_ * p.head[2].sin()).norm();
    let head = head0;
    let hip = [pelvis + hs * z.hw, pelvis - hs * z.hw];
    let ground = v(sit.0, 0., sit.2);
    let mut feet = [v(0., 0., 0.); 2];
    let mut kpole = feet;
    let mut heel = p.heel;
    let mut footf = [f; 2];
    for i in 0..2 {
        let sg = if i == 0 { 1. } else { -1. };
        let q = p.foot[i];
        feet[i] = if p.lay == 0. { ground + UP * (o.1 + z.ank + q[1] * leg + lift + p.heel[i] * 0.045 * z.k) + s * (sg * q[0] * leg) + f * (q[2] * leg) } else { o2 + basis(sg * q[0] * leg, z.ank + q[1] * leg, q[2] * leg) };
        kpole[i] = basis(sg * p.knee[i][0], p.knee[i][1], p.knee[i][2]).norm();
        footf[i] = if p.lay == 0. { (f + s * (sg * 0.16)).norm() } else { fw };
        if let Some((w, hl, k)) = &ov.feet { feet[i] = mixv(feet[i], w[i], *k); heel[i] = mix(heel[i], hl[i], *k); footf[i] = mixv(footf[i], f, k * 0.7).norm() }
        if let Some(d) = &ov.toes { footf[i] = d[i] }
        // a foot that is out of reach pulls the hips down a little instead of floating
        let d = (hip[i] - feet[i]).len() - leg * 0.998;
        if d > 0. { pelvis = pelvis - UP * (d * 0.5) }
    }
    let hip = [pelvis + hs * z.hw, pelvis - hs * z.hw];
    let knee = [ik(hip[0], feet[0], z.th, z.sn, kpole[0]), ik(hip[1], feet[1], z.th, z.sn, kpole[1])];
    let arm = z.ua + z.fa;
    let mut hands = [Hand { pos: chest, f, n: f, curl: [0.; 5], spread: 0., thumb: 0. }; 2];
    let mut sho = [chest; 2];
    let mut el = [chest; 2];
    for i in 0..2 {
        let sg = if i == 0 { 1. } else { -1. };
        let raise = ss(-0.1, 0.9, p.hand[i][1]) * 0.03;
        sho[i] = chest + side * (sg * z.sw) + up * if q.part1 || q.face.aarav { 0.075 } else { (0.034 + raise + 0.0030 * b) * z.k };
        // arm space follows the chest's turn but stays upright
        let af = (fwd - u * fwd.dot(u) * mix(1., 0., p.lay.abs())).norm();
        let inw = z.sw / arm / 0.30;
        let ab = |q: [f32; 3]| side * (sg * q[0]) + u * q[1] + af * q[2];
        let mut h = Hand { pos: sho[i] + ab([if p.hand[i][0] < 0. { p.hand[i][0] * inw } else { p.hand[i][0] }, p.hand[i][1], p.hand[i][2]]) * arm, f: ab(p.hf[i]).norm(), n: ab(p.hn[i]).norm(), curl: p.curl[i], spread: p.spread[i], thumb: p.thumb[i] };
        let mut pole = ab(p.pole[i]).norm();
        if let Some((g, w)) = &ov.hands[i] {
            let mut c = h.curl;
            for j in 0..5 { c[j] = mix(h.curl[j], g.curl[j], *w) }
            h = Hand { pos: mixv(h.pos, g.pos, *w), f: mixv(h.f, g.f, *w).norm(), n: mixv(h.n, g.n, *w).norm(), curl: c, spread: mix(h.spread, g.spread, *w), thumb: mix(h.thumb, g.thumb, *w) };
            pole = mixv(pole, (side * (sg * 0.7) - UP * 0.9).norm(), *w).norm();
        }
        if let Some((g, w)) = &ov.palms { h.pos = mixv(h.pos, g[i], *w) }
        // a hand never goes into its own body: it slides along the outside
        if p.lay == 0. {
            let ax = chest + up * (0.05 * z.k) - pelvis;
            let l = ax.len();
            let y = (h.pos - pelvis).dot(ax) / l;
            if y > -0.10 * z.k && y < l {
                let q = h.pos - (pelvis + ax * (y / l));
                let (x, w) = (q.dot(side), q.dot(fwd));
                let (rx, rz) = (0.165 * z.k * z.wide, 0.128 * z.k * z.wide);
                let w1 = if w > -0.04 * z.k { w.max(0.03 * z.k) } else { w };
                let e = ((x / rx).powi(2) + (w1 / rz).powi(2)).sqrt();
                if e < 1. { let c = ss(0., 0.05 * z.k, y + 0.10 * z.k) * ss(l, l - 0.04 * z.k, y); h.pos += (side * (x / e - x) + fwd * (w1 / e - w)) * c }
            }
        }
        let d = h.pos - sho[i];
        if d.len() > arm * 0.995 { h.pos = sho[i] + d.norm() * (arm * 0.995) }
        // the wrist can't bend further than about 75 degrees
        el[i] = ik(sho[i], h.pos, z.ua, z.fa, pole);
        let ax = (h.pos - el[i]).norm();
        let c = h.f.dot(ax);
        if c < 0.25 { h.f = (h.f + ax * (0.25 - c + 0.15)).norm() }
        hands[i] = h;
    }
    let _ = q;
    Fig { pelvis, chest, neck, head, side, hside: hs, up, fwd, hf, hu, gaze, hands, sho, el, hip, knee, feet, footf, heel, kpole, o, f }
}

/// Hand capsules in a fixed order: per finger [palm bone, 3 joints] x 4, thumb x 4, heel, 2 pads. Second list is the nails.
pub fn hand_caps(h: &Hand, right: bool, s: f32, fl: f32, fat: f32) -> (Vec<Cap>, Vec<Cap>) {
    growing_hand(h,right,s,fl,fat,1.)
}
fn growing_hand(h: &Hand, right: bool, s: f32, fl: f32, fat: f32, growth:f32) -> (Vec<Cap>, Vec<Cap>) {
    let f = h.f.norm();
    let n = (h.n - f * h.n.dot(f)).norm();
    let mut sd = f.cross(n);
    if !right { sd = -sd }
    let w = h.pos;
    let mut cs = vec![];
    let mut nails = vec![];
    for i in 0..4 {
        let o = (1.5 - i as f32) * 0.0200 * s;
        let base = w + f * ((0.087 - [0.003, 0., 0.003, 0.011][i]) * s) + sd * o - n * ([0.001, 0.0025, 0.001, -0.002][i] * s);
        let r0 = [0.0100, 0.0102, 0.0096, 0.0084][i] * s * fat;
        cs.push(c(w + sd * (o * 0.55) + f * (0.014 * s), base, 0.0135 * s * fat, r0 * 1.12));
        let a0 = (1.5 - i as f32) * h.spread;
        let l = [0.040, 0.0445, 0.0415, 0.0325][i] * s * fl * growth;
        let mut d = (f + sd * a0).norm();
        let ax = d.cross(n).norm();
        let mut p = base;
        let mut r = r0;
        for k in 0..3 {
            // a closing finger bends most at the knuckle, so the middle bone lies flat over the palm
            let cl = ss(1.10, 1.36, h.curl[i + 1]);
            d = d.rot(ax, h.curl[i + 1] * mix([0.75, 1.05, 0.7][k], [1.06, 1.16, 0.42][k], cl));
            let q = p + d * (l * [1., 0.66, 0.50][k]);
            let r2 = r * [0.90, 0.92, 0.86][k];
            cs.push(c(p, q, r, r2));
            p = q;
            r = r2;
            if k == 2 { let up = -(ax.cross(d)).norm(); nails.push(c(p - d * (0.0062 * s) + up * (r * 0.60), p + d * (0.0018 * s) + up * (r * 0.44), r * 0.56, r * 0.52)) }
        }
    }
    // knuckles and the middle joints stand up a little on the back of the hand
    let mut bumps = vec![];
    for i in 0..4 {
        let (bone, a, b) = (cs[i * 4], cs[i * 4 + 1], cs[i * 4 + 2]);
        let fd = (a.b - a.a).norm();
        let up = (fd.cross(sd.cross(fd))).norm();
        let bk = if up.dot(n) > 0. { -up } else { up };
        bumps.push(c(bone.b - f * (0.004 * s) + (bk - n).norm() * (0.0030 * s), bone.b + fd * (0.003 * s) + (bk - n).norm() * (0.0028 * s), a.ra * 0.90, a.ra * 0.86));
        bumps.push(c(b.a - fd * (0.003 * s) + bk * (0.0014 * s), b.a + (b.b - b.a).norm() * (0.003 * s) + bk * (0.0010 * s), b.ra * 1.02, b.ra * 1.0));
        // soft pad under the first bone
        bumps.push(c(mixv(a.a, a.b, 0.35) - bk * (0.0022 * s), mixv(a.a, a.b, 0.72) - bk * (0.0020 * s), a.ra * 0.93, a.rb * 0.95));
    }
    let tb = w + f * (0.024 * s) + sd * (0.024 * s) + n * (0.004 * s);
    let td = (f * mix(0.75, 1.0, h.thumb.max(0.)) + sd * mix(0.75, 0.12, h.thumb.max(0.)) + n * 0.28).norm();
    let m1 = tb + td * (0.040 * s);
    let ax = td.cross(n).norm();
    let d2 = (td + f * 0.35).norm().rot(ax, h.curl[0] * 0.6);
    let m2 = m1 + d2 * (0.034 * s * growth);
    let d3 = d2.rot(ax, h.curl[0] * 0.8);
    let m3 = m2 + d3 * (0.024 * s * growth);
    let q = s * fat;
    cs.push(c(w + f * (0.008 * s), tb, 0.0165 * q, 0.0165 * q));
    cs.push(c(tb, m1, 0.0168 * q, 0.0120 * q));
    cs.push(c(m1, m2, 0.0120 * q, 0.0108 * q));
    cs.push(c(m2, m3, 0.0108 * q, 0.0090 * q));
    nails.push(c(m3 - d3 * (0.007 * s) - n * (0.0068 * q), m3 + d3 * (0.003 * s) - n * (0.0056 * q), 0.0062 * q, 0.0056 * q));
    cs.push(c(w - f * (0.030 * s), w + f * (0.045 * s), 0.0165 * q, 0.0170 * q));
    // fleshy edge below the little finger
    cs.push(c(w + f * (0.020 * s) - sd * (0.020 * s) + n * (0.004 * s), w + f * (0.066 * s) - sd * (0.026 * s) + n * (0.003 * s), 0.0130 * q, 0.0105 * q));
    if h.thumb < 0. {
        // thumb laid across the front of the folded fingers; -1 ends on the index, -2 on the middle finger and so on
        let u = (-h.thumb - 1.).clamp(0., 3.);
        let j = (u as usize).min(3);
        let on = |j: usize| { let mb = cs[j * 4 + 2]; mixv(mb.a, mb.b, 0.55) + n * (mb.ra + 0.0090 * q) };
        let e = if u - j as f32 > 0.001 { mixv(on(j), on(j + 1), u - j as f32) } else { on(j) };
        let k = sat(-h.thumb);
        let m1 = mixv(m1, mixv(tb, e, 0.42) + n * (0.014 * s) + sd * (0.012 * s) - f * (0.004 * s), k);
        let m2 = mixv(m2, mixv(m1, e, 0.55) + n * (0.005 * s), k);
        let e = mixv(m3, e, k);
        cs[17] = c(tb, m1, 0.0165 * q, 0.0125 * q);
        cs[18] = c(m1, m2, 0.0122 * q, 0.0110 * q);
        cs[19] = c(m2, e, 0.0110 * q, 0.0094 * q);
        let d = (e - m2).norm();
        nails[4] = c(e - d * (0.007 * s) + n * (0.0062 * q), e + d * (0.002 * s) + n * (0.0054 * q), 0.0060 * q, 0.0054 * q);
    }
    cs.extend(bumps);
    (cs, nails)
}
/// Moves a hand along `dir` until its palm just touches `solid`, then closes each finger until it touches. Never cuts in.
pub fn fit_hand(h: &mut Hand, right: bool, s: f32, fl: f32, dir: V, max_curl: f32, solid: &dyn Fn(V) -> f32) {
    let pen = |cs: &[Cap]| { let mut m = 1e9f32; for q in cs { for j in 0..=5 { let t = j as f32 / 5.; m = m.min(solid(mixv(q.a, q.b, t)) - mix(q.ra, q.rb, t)) } } m };
    let dir = dir.norm();
    for _ in 0..14 {
        let cs = hand_caps(h, right, s, fl, 1.).0;
        let palm: Vec<Cap> = [0, 4, 8, 12, 16, 17, 20].iter().map(|&i| cs[i]).collect();
        let d = pen(&palm) - 0.0008;
        h.pos = h.pos + dir * d.clamp(-0.03, 0.03);
        if d.abs() < 0.0003 { break }
    }
    for i in 0..5 {
        let (mut best, mut room, mut k) = (0.3, -1e9f32, if i == 0 { -0.6 } else { -0.15 });
        while k < if i == 0 { 0.95 } else { max_curl + 0.05 * i as f32 } {
            h.curl[i] = k;
            let cs = hand_caps(h, right, s, fl, 1.).0;
            let q = pen(if i == 0 { &cs[18..20] } else { &cs[i * 4 - 3..i * 4] }).min(0.0004);
            if q >= room { room = q; best = k }
            k += 0.03;
        }
        h.curl[i] = best;
    }
}
/// Both hands over the mouth, fingers fitted to the face.
pub fn cover_mouth(g: &Fig, hd: &Head, z: &Size, fl: f32) -> [Hand; 2] {
    let (f, u, r) = (hd.f, hd.u, hd.r);
    let hf = |q: V| face::head(hd, q).0;
    let mut out = g.hands;
    let mut under: Vec<Cap> = vec![];
    for i in 0..2 {
        let s = if i == 0 { 1. } else { -1. };
        let dir = (r * (s * 0.90) + u * if i == 0 { 0.20 } else { 0.24 }).norm();
        let palm = hd.world(hd.mouth_at()) + f * (0.030 + 0.020 * i as f32) - u * (if i == 0 { 0.011 } else { 0.014 } * hd.s);
        let mut h = Hand { pos: palm - dir * (0.104 * z.hand), f: dir, n: -f, curl: [0.1; 5], spread: if i == 0 { 0.035 } else { 0.075 }, thumb: 1. };
        if i == 0 { fit_hand(&mut h, true, z.hand, fl, -f, 1.0, &hf); under = hand_caps(&h, true, z.hand, fl, 1.).0 } else {
            let both = |q: V| { let mut d = hf(q); for c in &under { d = d.min(c.d(q)) } d };
            fit_hand(&mut h, false, z.hand, fl, -f, 0.40, &both);
        }
        out[i] = h;
    }
    out
}

/// What the face does. All 0..1 unless noted.
#[derive(Clone, Copy, Debug)]
pub struct Mood { pub open: f32, pub brow: f32, pub smile: f32, pub mouth: f32, pub jaw: f32, pub tear: f32, pub amber: f32, pub round: f32 }
pub const FEELS: [&str; 16] = ["calm", "happy", "laugh", "sad", "cry", "angry", "scared", "shock", "smirk", "tired", "sleep", "focus", "evil", "disgust", "grin", "frozen"];
pub fn feel(name: &str) -> Mood {
    let m = |open, brow, smile, mouth, jaw, tear| Mood { open, brow, smile, mouth, jaw, tear, amber: 0., round: 0. };
    match name { "happy" => m(0.86, 0.25, 0.85, 0.05, 0., 0.), "laugh" => m(0.42, 0.35, 1.05, 0.75, 0., 0.), "sad" => m(0.72, 0.75, -0.55, 0., 0., 0.), "cry" => m(0.36, 0.95, -0.75, 0.35, 0., 1.), "angry" => m(0.80, -0.95, -0.40, 0.05, 0., 0.), "scared" => m(1.18, 0.95, -0.25, 0.30, 0., 0.), "shock" => m(1.24, 0.85, 0., 1.0, 0., 0.), "smirk" => m(0.74, -0.15, 0.50, 0., 0., 0.), "tired" => m(0.46, 0.35, -0.15, 0., 0., 0.), "sleep" => m(0., 0.1, 0.05, 0., 0., 0.), "focus" => m(0.76, -0.45, -0.05, 0., 0., 0.), "evil" => m(0.70, -0.85, 0.95, 0.15, 0., 0.), "disgust" => m(0.60, -0.50, -0.60, 0.10, 0., 0.), "grin" => m(0.80, 0.20, 1.05, 0.46, 0., 0.), "frozen" => m(1.30, 1.0, 0.80, 0.05, 0., 0.), _ => m(0.90, 0.05, 0.34, 0., 0., 0.) }
}
impl Mood { pub fn mix(a: Mood, b: Mood, t: f32) -> Mood { Mood { open: mix(a.open, b.open, t), brow: mix(a.brow, b.brow, t), smile: mix(a.smile, b.smile, t), mouth: mix(a.mouth, b.mouth, t), jaw: mix(a.jaw, b.jaw, t), tear: mix(a.tear, b.tear, t), amber: mix(a.amber, b.amber, t), round: mix(a.round, b.round, t) } } }

pub fn head_of(q: &Person, z: &Size, g: &Fig, m: &Mood) -> Head {
    let f = g.hf.norm();
    let u = (g.hu - f * g.hu.dot(f)).norm();
    let r = u.cross(f);
    let gz = g.gaze.norm();
    let ca = gz.dot(f);
    let gz = if ca < 0.86 { let e = (gz - f * ca).norm(); f * 0.86 + e * 0.51 } else { gz };
    Head { floor: (v(0., 1., 0.), 1e3), pos: g.head, r, u, f, s: z.hs, neck: g.neck, nr: z.nr, open: m.open, gaze: v(gz.dot(r), gz.dot(u), gz.dot(f)), brow: m.brow, mouth: if q.part1 || q.face.aarav { m.mouth.max(m.jaw) } else { m.mouth }, jaw: m.jaw, smile: m.smile, tear: m.tear, amber: m.amber, round: m.round, blow: v(0., 0., 0.), d: q.face.clone() }
}

/// Everything a body adds to the scene.
#[derive(Default)]
pub struct Out { pub groups: Vec<Group>, pub heads: Vec<Head>, pub solids: Vec<Solid> }
impl Out {
    pub fn g(&mut self, caps: Vec<Cap>, k: f32, mat: u8, disp: u8) { if !caps.is_empty() { self.groups.push(Group::new(caps, k, mat, disp)) } }
    /// Shaped cloth: axis, side direction, radius that bounds it, size against 1.5 m, real shape.
    fn shell(&mut self, a: V, b: V, side: V, r: (f32, f32), sc: f32, mut base: Vec<Cap>, k: f32, mat: u8, id: u8) -> &mut Group {
        let mut caps = vec![c(a, b, r.0, r.1), c(a, a + side * 0.02, 0., 0.)];
        caps.append(&mut base);
        let mut g = Group::new(caps, k, mat, id);
        g.cut = Some(sc);
        self.groups.push(g);
        self.groups.last_mut().unwrap()
    }
}
/// Adds one person. `drift`: how the body moved lately plus wind; loose things trail behind it.
pub fn dress(o: &mut Out, q: &Person, z: &Size, g: &Fig, m: &Mood, t: f32, drift: V, blow: V) {
    let (side, up, fwd, k) = (g.side, g.up, g.fwd, z.k);
    let mut hd = head_of(q, z, g, m);
    hd.blow = v(blow.dot(hd.r), blow.dot(hd.u), blow.dot(hd.f));
    let w = z.wide;
    let child = 1. - ss(9., 19., q.age);
    let man = q.man * (1. - child);
    let waist = g.pelvis + up * (0.100 * k);
    let mid = mixv(g.pelvis, g.chest, 0.55);
    let belly = 0.014 * q.build.max(0.) * 3.;
    // one torso under all tops
    let tw = |x: f32| x * k * w;
    let torso = vec![
        c(waist - side * tw(0.040), waist + side * tw(0.040), tw(0.077 + 0.003 * man), tw(0.077 + 0.003 * man)),
        c(mid - side * tw(0.044) + fwd * tw(belly * 0.6), mid + side * tw(0.044) + fwd * tw(belly * 0.6), tw(0.082 + 0.006 * man + 0.4 * belly), tw(0.082 + 0.006 * man + 0.4 * belly)),
        c(g.chest - side * tw(0.058 + 0.012 * man) + fwd * (0.008 * k), g.chest + side * tw(0.058 + 0.012 * man) + fwd * (0.008 * k), tw(0.089 + 0.003 * man), tw(0.089 + 0.003 * man)),
        c(g.sho[0] - side * (0.030 * k) + up * (0.008 * k), g.sho[1] + side * (0.030 * k) + up * (0.008 * k), 0.040 * k, 0.040 * k),
        c(g.chest + up * (0.078 * k), mixv(g.chest + up * (0.078 * k), g.neck, 0.45), 0.064 * k, 0.030 * k + z.nr * 0.55),
    ];
    let torso = if q.top == Top::Robe { let mut t = torso; t[1] = c(mid - side * tw(0.040), mid + side * tw(0.040), tw(0.086), tw(0.086)); t[2] = c(g.chest - side * tw(0.052) - fwd * (0.004 * k), g.chest + side * tw(0.052) - fwd * (0.004 * k), tw(0.079), tw(0.079)); t } else { torso };
    let hips = |r: f32| vec![c(g.pelvis - side * tw(0.045), g.pelvis + side * tw(0.045), tw(r), tw(r)), c(waist, g.pelvis, tw(0.080), tw(r))];
    let thigh = (g.knee[0] - g.hip[0]).norm().dot(up);
    let lim = if matches!(q.top, Top::Sari | Top::Robe) || q.bottom == Bottom::Wrap { -0.42 } else { -0.28 };
    let bent = thigh > lim || (g.knee[1] - g.hip[1]).norm().dot(up) > lim;
    let ax = [(g.hands[0].pos - g.el[0]).norm(), (g.hands[1].pos - g.el[1]).norm()];
    // ---- legs
    let covered = matches!(q.top, Top::Frock | Top::Sari | Top::Robe | Top::Pinafore);
    let base = o.groups.len();
    let heap = q.top == Top::Robe && q.has("placket").is_some() && bent;
    // toy limbs are thick
    let chunk = if q.face.toy != 0 { 1.38 } else { 1. };
    let hen = q.face.toy == crate::toy::HEN;
    let leg = |o: &mut Out, i: usize, r: (f32, f32, f32), end: f32, mat: u8, disp: u8| {
        let r = (r.0 * (1. + (chunk - 1.) * 0.35), r.1 * chunk, r.2 * chunk);
        let (h, kn, ft) = (g.hip[i], g.knee[i], g.feet[i]);
        let calf = mixv(kn, ft, 0.30) - g.kpole[i] * (0.006 * k);
        let e = mixv(kn, ft, end);
        o.g(vec![c(h - (h - g.pelvis) * 0.25, kn, r.0 * k * w.sqrt(), r.1 * k), c(kn, calf, r.1 * k * 0.97, r.1 * k * 0.96), c(calf, e, r.1 * k * 0.96, r.2 * k)], 0.024, mat, disp)
    };
    let bare_from = |o: &mut Out, i: usize| {
        let (h, kn, ft) = (g.hip[i], g.knee[i], g.feet[i]);
        let k = k * chunk;
        if hen {
            o.g(vec![c(mixv(g.pelvis, h, 0.5), mixv(h, kn, 0.55), 0.052 * k, 0.034 * k)], 0.02, q.skin, 1);
            o.g(vec![c(mixv(h, kn, 0.5), kn, 0.016 * k, 0.012 * k), c(kn, ft, 0.012 * k, 0.011 * k)], 0.006, q.shoem, 0);
            return
        }
        // a long dress hides the leg down to the ankle
        if !bent && (matches!(q.top, Top::Sari | Top::Robe) || !covered && q.top != Top::Rags && q.bottom == Bottom::Wrap) { o.g(vec![c(mixv(kn, ft, 0.72), ft, 0.030 * k, 0.0235 * k)], 0.02, q.skin, 1); return }
        let calf = mixv(kn, ft, 0.30) - g.kpole[i] * (0.006 * k);
        o.g(vec![c(mixv(h, kn, 0.3), kn, 0.056 * k, 0.043 * k), c(kn, kn + g.kpole[i] * (0.004 * k), 0.043 * k, 0.040 * k), c(kn, calf, 0.041 * k, 0.043 * k), c(calf, ft, 0.043 * k, 0.0235 * k)], 0.022, q.skin, 1)
    };
    for i in 0..2 {
        let sg = if i == 0 { 1. } else { -1. };
        if hen { bare_from(o, i); bird_foot(o, q, g, i, k * chunk); continue }
        if q.face.aarav { if i == 0 { aarav_clothes(o,q,g) } continue }
        if q.part1 { if i == 0 { part1_clothes(o, q, g, bent) } } else if heap {} else if covered || matches!(q.bottom, Bottom::Skirt | Bottom::Wrap) || q.top == Top::Rags { bare_from(o, i) } else {
            match q.bottom {
                Bottom::Shorts => { bare_from(o, i); let kn = mixv(g.hip[i], g.knee[i], 0.80); o.g(vec![c(g.hip[i], kn, 0.082 * k * w.sqrt(), 0.071 * k)], 0.02, q.botm, 4) }
                Bottom::Loose => leg(o, i, (if q.top == Top::Kurta { 0.074 } else { 0.088 }, 0.070, 0.054), 0.94, q.botm, 4),
                Bottom::Tight => leg(o, i, (0.070, 0.045, 0.030), 0.98, q.botm, 0),
                _ => leg(o, i, (0.079, 0.055, 0.043), if q.shoe == Shoe::Boots { 0.80 } else { 0.95 }, q.botm, 4),
            }
        }
        foot(o, q, g, i, sg, k);
    }
    // ---- arms and hands
    for i in 0..2 {
        let wr = g.hands[i].pos;
        let (sh, el) = (g.sho[i], g.el[i]);
        if !q.part1 && !q.face.aarav {
        let short = matches!(q.top, Top::Tee | Top::Vest | Top::Frock | Top::Sari | Top::Rags);
        // the blouse sleeve reaches the elbow, so the skin starts under it
        let sh_skin = if q.top == Top::Pinafore { mixv(sh, el, 0.60) } else { sh };
        let thick = (1. + 0.08 * man + 0.12 * q.build) * if q.face.toy != 0 { 1.28 } else { 1. };
        if q.top == Top::Pinafore { o.g(vec![c(sh_skin, el, 0.028 * k * thick, 0.0245 * k * thick), c(el, mixv(el, wr, 0.3), 0.0245 * k * thick, 0.0265 * k * thick), c(mixv(el, wr, 0.3), wr, 0.0265 * k * thick, 0.0180 * k * thick)], 0.018, q.skin, 1) } else if short { o.g(vec![c(sh, mixv(sh, el, 0.5), 0.036 * k * thick, 0.034 * k * thick), c(mixv(sh, el, 0.5), el, 0.034 * k * thick, 0.0265 * k * thick), c(el, mixv(el, wr, 0.3), 0.0265 * k * thick, 0.0275 * k * thick), c(mixv(el, wr, 0.3), wr, 0.0275 * k * thick, 0.0185 * k * thick)], 0.018, q.skin, 1) } else { o.g(vec![c(el, wr, 0.026 * k, 0.0185 * k * thick)], 0.01, q.skin, 1) }
        let r = match q.top { Top::Hoodie | Top::Sweater | Top::Coat => (0.047, 0.041, 0.034), Top::Robe if q.loose > 0. => (0.054, 0.052, 0.060), Top::Robe => (0.044, 0.038, 0.047), Top::Kurta => (0.043, 0.038, 0.035), Top::Armor => (0.054, 0.042, 0.036), _ => (0.042, 0.035, 0.030) };
        let r = (r.0 * k * thick + q.loose*0.025, r.1 * k * thick + q.loose*0.014, r.2 * k * thick);
        let disp = if matches!(q.top, Top::Armor | Top::Bodysuit) { 0 } else { 6 };
        match q.top {
            Top::Vest | Top::Rags => {}
            Top::Pinafore => {
                let e = mixv(sh, el, 0.96);
                o.g(vec![c(sh, mixv(sh, el, 0.45), 0.047 * k, 0.042 * k), c(mixv(sh, el, 0.45), e, 0.042 * k, 0.034 * k)], 0.018, q.under, 6);
                o.g(vec![c(mixv(sh, el, 0.90), mixv(sh, el, 1.02), 0.0358 * k, 0.0352 * k)], 0.002, q.under, 0);
            }
            Top::Tee | Top::Frock => { let e = mixv(sh, el, 0.62); o.g(vec![c(sh, e, r.0 * 1.02, r.0 * 0.92)], 0.02, q.topm, 6) }
            Top::Sari => { let e = mixv(sh, el, 0.70); o.g(vec![c(sh, e, r.0 * 1.02, r.0 * 0.96)], 0.02, q.under, 6) }
            Top::Shirt | Top::Suit => o.g(vec![c(sh, el, r.0, r.1), c(el, wr - ax[i] * (0.026 * k), r.1, r.2), c(wr - ax[i] * (0.044 * k), wr - ax[i] * (0.018 * k), r.2 * 1.16, r.2 * 1.18)], 0.008, q.topm, disp),
            _ => o.g(vec![c(sh, el, r.0, r.1), c(el, wr - ax[i] * (0.018 * k), r.1, r.2)], 0.025, q.topm, disp),
        }
        }
        let fat = (1. + 0.06 * man + 0.05 * q.build) * if q.face.toy != 0 { 1.22 } else { 1. };
        let (mut cs, nails) = growing_hand(&g.hands[i], i == 0, z.hand, q.fingers*q.hand_long, fat*q.hand_thin,q.growth);
        // a sharply bent wrist: the heel of the hand follows the forearm, so it can't poke through the sleeve
        let b = ss(0.92, 0.60, g.hands[i].f.dot(ax[i]));
        if b > 0. { let e = cs[20]; cs[20] = c(mixv(e.a, wr - ax[i] * 0.012, b), e.b, e.ra, e.rb) }
        if q.claws { for j in 0..4 { let e = cs[j * 4 + 3]; let d = (e.b - e.a).norm(); cs[j * 4 + 3] = c(e.a, e.b + d * (0.016 * z.hand), e.ra, 0.0012) } }
        let mut nails = nails;
        if let Some(chalk) = q.chalk.filter(|_| i == 0) {
            let (joint, tip) = (cs[18], cs[19]);
            let band = |u: f32| mixv(joint.a, joint.b, u);
            for (j,mat) in chalk.iter().enumerate() {
                let u = 0.50 + j as f32*0.18;
                o.g(vec![c(band(u),band(u+0.18),joint.rb+0.0008,joint.rb+0.0008)],0.001,*mat,0);
            }
            o.g(vec![c(tip.a,tip.b,tip.ra+0.001,tip.rb+0.001),nails.remove(4)],0.002,chalk[2],0);
        }
        o.g(cs, 0.0062 * z.hand, q.skin, 1);
        o.g(nails, 0.002, q.nail, 0);
    }
    if q.part1 || q.face.aarav {
        if q.has("shirt_collar").is_some() { shirt_collar(o, q, z, g, base); }
        o.heads.push(hd);
        return
    }
    // ---- tops
    let seat = |o: &mut Out, mat: u8, r: f32, down: f32, disp: u8| {
        // cloth over both thighs that falls from the knees
        let mut l = hips(0.116);
        let (f0, f1) = (mixv(g.knee[0], g.feet[0], down), mixv(g.knee[1], g.feet[1], down));
        for j in 0..=5 {
            let u = j as f32 / 5.;
            let kn = mixv(g.knee[0], g.knee[1], u) - UP * (0.020 * k * 4. * u * (1. - u));
            l.push(c(g.pelvis + side * ((0.5 - u) * 0.17 * k), kn, r * k, r * 0.82 * k));
            if down > 0.05 { l.push(c(kn, mixv(f0, f1, u) + g.f * (0.014 * k), r * 0.82 * k, r * 0.76 * k)) }
        }
        o.g(l, 0.040, mat, disp);
        o.groups.last_mut().unwrap().side = side;
    };
    let km = mixv(g.knee[0], g.knee[1], 0.5);
    let hang = mixv(up, (waist - km).norm(), 0.85).norm();
    match q.top {
        Top::Tee | Top::Shirt | Top::Sweater | Top::Hoodie | Top::Vest | Top::Kurta | Top::Armor | Top::Bodysuit => {
            let mut b = torso.clone();
            b.extend(hips(if q.top == Top::Hoodie || q.top == Top::Sweater { 0.106 } else if q.top == Top::Kurta { 0.088 } else { 0.098 }));
            if q.loose > 0. {
                for part in &mut b { part.ra += 0.025*q.loose; part.rb += 0.025*q.loose }
            }
            let kk = if q.top == Top::Armor { 0.02 } else if q.top == Top::Bodysuit { 0.040 } else { 0.060 };
            o.g(b, kk, q.topm, match q.top { Top::Sweater | Top::Hoodie => 10, Top::Armor => 0, Top::Bodysuit => 0, _ => 3 });
            let upright = !bent && up.1 > 0.93;
            if upright && q.top != Top::Kurta { o.groups.last_mut().unwrap().cut = Some(g.pelvis.1 - 0.050 * k) }
            // hem line so it reads as a garment, not paint
            if !matches!(q.top, Top::Kurta | Top::Bodysuit) { let h = g.pelvis - up * (0.045 * k); let n = 18; let e = |a: f32| h + side * (a.cos() * tw(0.139)) + fwd * (a.sin() * tw(0.094)); let mut r = vec![]; for i in 0..n { let a = i as f32 / n as f32 * 6.2832; r.push(c(e(a), e(a + 6.2832 / n as f32), 0.0075 * k, 0.0075 * k)) } if upright { o.g(r, 0.012, q.topm, 0) } }
            if q.top == Top::Kurta { if bent { seat(o, q.topm, 0.098, 0.30, 9) } else { o.shell(waist + hang * (0.02 * k), waist - hang * (0.42 * k), g.hside, (0.133 * w, 0.170 * w), k, vec![], 0.001, q.topm, 21); } }
            if q.loose == 0. && matches!(q.top, Top::Shirt | Top::Kurta) { collar(o, q, z, g, q.topm, k); }
            if q.top == Top::Hoodie {
                let n = g.neck - fwd * (0.020 * k);
                let mut b = vec![];
                for i in 0..10 { let a = |i: i32| { let a = -2.5 + i as f32 * 0.5; n + side * (a.sin() * 0.084 * k) - fwd * (a.cos() * 0.088 * k - 0.018 * k) - up * ((0.018 + 0.030 * a.cos().max(-0.3)) * k) }; let rr = |i: i32| (0.036 - 0.0052 * (i as f32 - 5.).abs()) * k; b.push(c(a(i), a(i + 1), rr(i), rr(i + 1))) }
                o.g(b, 0.014, q.topm, 0);
                let pk = mixv(waist, mid, 0.2) + fwd * tw(0.088);
                o.g(vec![c(pk - side * (0.050 * k), pk + side * (0.050 * k), 0.028 * k, 0.028 * k), c(pk - side * (0.070 * k) - up * (0.030 * k), pk + side * (0.070 * k) - up * (0.030 * k), 0.026 * k, 0.026 * k)], 0.02, q.topm, 10);
                for s in [-1f32, 1.] { let a = g.neck + fwd * (0.066 * k) + side * (s * 0.030 * k) - up * (0.035 * k); let b = a - up * (0.085 * k) + fwd * (0.022 * k); o.g(vec![c(a, b, 0.0035 * k, 0.0035 * k), c(b, b - up * 0.012 * k, 0.005 * k, 0.005 * k)], 0.002, q.under, 0) }
            }
            if q.top == Top::Armor { armor(o, q, g, z, k, w) }
        }
        Top::Jacket | Top::Suit | Top::Coat => {
            let mut b = torso.clone();
            b.extend(hips(0.100));
            o.g(b.clone(), 0.045, q.under, 3);
            if !bent && up.1 > 0.93 { o.groups.last_mut().unwrap().cut = Some(g.pelvis.1 + 0.018 * k) }
            let low = if q.top == Top::Coat { 0.02 } else { 0.10 };
            let hip = g.pelvis - up * (0.045 * k);
            b.push(c(waist, hip, tw(0.092), tw(0.112)));
            o.shell(hip - up * (0.02 * k), g.neck + up * (0.004 * k), side, (0.17 * w, 0.17 * w), k, b, 0.045, q.topm, 14);
            if q.top == Top::Coat { if bent { seat(o, q.topm, 0.100, 0.25, 9) } else { o.shell(waist + hang * (0.01 * k), waist - hang * (0.50 * k), g.hside, (0.148 * w, 0.185 * w), k, vec![], 0.001, q.topm, 22); } }
            let _ = low;
            if q.top == Top::Suit { collar(o, q, z, g, q.under, k) }
        }
        Top::Frock => {
            o.g(torso.clone(), 0.04, q.topm, 0);
            if bent { seat(o, q.topm, 0.086, 0.44, 4) } else { o.shell(waist + hang * (0.012 * k), waist - hang * (0.36 * k), g.hside, (0.112 * w, 0.200 * w), k, vec![], 0.001, q.topm, 20); }
        }
        Top::Pinafore => {
            // white blouse, navy pinafore over it
            o.g(torso.clone(), 0.04, q.under, 0);
            let mut low = hips(0.090);
            low.push(c(waist - side * tw(0.040), waist + side * tw(0.040), tw(0.0815), tw(0.0815)));
            low.push(c(mid - side * tw(0.044), mid + side * tw(0.044), tw(0.0850), tw(0.0850)));
            o.g(low, 0.03, q.topm, 0);
            // waist band
            { let h = waist + up * (0.004 * k); let n = 22; let e = |a: f32| h + side * (a.cos() * tw(0.119)) + fwd * (a.sin() * tw(0.080)); let r = (0..n).map(|i| { let a = i as f32 / n as f32 * 6.2832; c(e(a), e(a + 6.2832 / n as f32), 0.010 * k, 0.010 * k) }).collect(); o.g(r, 0.006, q.topm, 0); }
            // bib on the chest and two straps over the shoulders
            let surf = |p: V, d: V, groups: &[Group]| crate::dhappa::hit(groups, p + d * (0.40 * k), -d).map(|h| h.0 + d * (0.004 * k)).unwrap_or(p);
            let mine: Vec<Group> = o.groups[base..].iter().filter(|g| g.mat == q.under || g.mat == q.topm).cloned().collect();
            let mut bib = vec![];
            for j in 0..11 { let y = mixv(mid, g.chest + up * (0.038 * k), j as f32 / 10.); let half = 0.050 - 0.0008 * j as f32; let pts: Vec<V> = (0..6).map(|i| surf(y + side * ((i as f32 / 5. - 0.5) * 2. * half * k * w), fwd, &mine) - fwd * (0.006 * k)).collect(); for i in 0..5 { bib.push(c(pts[i], pts[i + 1], 0.0125 * k, 0.0125 * k)) } }
            o.g(bib, 0.024, q.topm, 0);
            for sg in [-1f32, 1.] {
                let x = side * (sg * 0.047 * k * w);
                let front = [surf(g.chest + x + up * (0.035 * k), fwd, &mine), surf(g.chest + x + up * (0.072 * k), (fwd + up * 0.4).norm(), &mine), surf(g.chest + x * 1.15 + up * (0.085 * k), (up + fwd * 0.3).norm(), &mine), surf(g.chest + x * 1.15 + up * (0.085 * k), up, &mine), surf(g.chest + x * 1.05 + up * (0.075 * k), (up - fwd * 0.8).norm(), &mine), surf(g.chest + x * 0.8 + up * (0.020 * k), -fwd, &mine), surf(mid + x * 0.3, -fwd, &mine), surf(waist - x * 0.2, -fwd, &mine)];
                o.g((0..7).map(|i| c(front[i], front[i + 1], 0.0095 * k, 0.0095 * k)).collect(), 0.006, q.topm, 0);
                let b = front[0] + fwd * (0.006 * k);
                o.g(vec![c(b, b + fwd * 0.002, 0.0075 * k, 0.0065 * k)], 0.001, q.shoem, 0);
                // round white collar
                let n = g.neck - up * (0.016 * k);
                let a = [n + side * (sg * 0.006 * k) + fwd * (0.050 * k), n + side * (sg * 0.040 * k) + fwd * (0.046 * k) - up * (0.004 * k), n + side * (sg * 0.055 * k) + fwd * (0.020 * k) + up * (0.004 * k)];
                let t = [surf(a[0] - up * (0.020 * k), fwd, &mine), surf(a[1] - up * (0.022 * k), fwd, &mine)];
                o.g(vec![c(a[0], a[1], 0.009 * k, 0.010 * k), c(a[1], a[2], 0.010 * k, 0.008 * k), c(a[0], t[0], 0.008 * k, 0.010 * k), c(t[0], t[1], 0.012 * k, 0.012 * k), c(a[1], t[1], 0.010 * k, 0.010 * k)], 0.006, q.under, 0);
            }
            if bent { seat(o, q.topm, 0.099, 0.44, 4) } else { o.shell(waist + hang * (0.012 * k), waist - hang * (0.36 * k) + blow * (0.11 * k), g.hside, (0.116 * w, 0.205 * w), k, vec![], 0.001, q.topm, 20); }
        }
        Top::Robe => {
            o.g(torso.clone(), 0.04, q.topm, 3);
            if heap {
                let fm = (g.feet[0] + g.feet[1]) * 0.5;
                let low = v(mix(fm.0, g.pelvis.0, 0.55), g.o.1 + 0.09 * k, mix(fm.2, g.pelvis.2, 0.55));
                let mut b = vec![c(g.chest, g.pelvis, 0.092 * k, 0.108 * k), c(g.pelvis, low, 0.108 * k, 0.165 * k), c(low, v(mix(low.0, fm.0, 0.8), low.1, mix(low.2, fm.2, 0.8)), 0.150 * k, 0.085 * k)];
                for i in 0..2 { b.push(c(mixv(g.pelvis, g.knee[i], 0.8), low, 0.060 * k, 0.120 * k)) }
                o.g(b, 0.085 * k, q.topm, 3);
                o.groups.last_mut().unwrap().cut = Some(g.o.1 + 0.012);
            } else if bent { seat(o, q.topm, 0.088, 0.90, 4) } else { let fm = (g.feet[0] + g.feet[1]) * 0.5; let gr = v(mix(waist.0, fm.0, 0.8), g.o.1.max(fm.1 - z.ank) + 0.02, mix(waist.2, fm.2, 0.8)) - drift * 0.05; let coat = q.has("placket").is_some(); let rr = if coat { (0.108, 0.192) } else { (0.118, 0.225) }; o.shell(if coat { g.chest + up * (0.020 * k) } else { waist + up * (0.04 * k) }, gr + blow * (0.09 * k), g.hside, (rr.0 * w, rr.1 * w), k, vec![], 0.001, q.topm, 21); }
        }
        Top::Sari => {
            o.shell(g.pelvis, g.neck, side, (0.19 * w, 0.19 * w), k, torso.clone(), 0.05, q.topm, 16);
            if bent {
                seat(o, q.topm, 0.100, 0.86, 9);
                let b = o.groups.last_mut().unwrap();
                b.band = Some((v(0., -0.05, 0.), UP, mix(g.knee[0].1, g.feet[0].1, 0.86) + 0.05 + 0.016));
            } else {
                let fm = (g.feet[0] + g.feet[1]) * 0.5;
                let gr = v(mix(waist.0, fm.0, 0.8), fm.1 - z.ank + 0.028, mix(waist.2, fm.2, 0.8));
                let axs = (waist - gr).norm();
                let b = o.shell(waist + up * (0.045 * k), gr, g.hside, (0.17 * w, 0.24 * w), k, vec![], 0.001, q.topm, 17);
                b.band = Some((gr - axs * 0.02, axs, 0.055 * k));
            }
            // the loose end over the left shoulder
            let ls = g.chest - side * (0.070 * k);
            let mut tail = vec![];
            for j in 0..6 {
                let x = side * ((j as f32 / 5. - 0.5) * 0.115 * k);
                let (a, mm) = (ls + x + up * (0.105 * k) - fwd * (0.030 * k), ls + x * 1.1 - up * (0.10 * k) - fwd * (0.125 * k) - drift * 0.02);
                let mut b = ls + x * 1.35 - fwd * (0.150 * k) - drift * 0.09;
                b.1 = g.pelvis.1 - (0.13 - 0.02 * (j as f32 * 1.7).sin()) * k;
                tail.push(c(a, mm, 0.012 * k, 0.013 * k));
                tail.push(c(mm, b, 0.013 * k, 0.013 * k));
            }
            o.g(tail, 0.014, q.topm, 6);
            o.groups.last_mut().unwrap().band = Some((v(0., g.pelvis.1 - 0.20 * k, 0.), UP, 0.095 * k));
        }
        Top::Rags => {
            let mut b = torso.clone();
            b.extend(hips(0.104));
            // knees above the hips (on all fours the wrong way): the cloth clings to the body
            let clings = (g.knee[0].1 + g.knee[1].1) * 0.5 > g.pelvis.1 - 0.12 * k && up.1 < 0.6;
            if !clings { for j in 0..=4 { let u = j as f32 / 4.; b.push(c(mixv(g.hip[0], g.hip[1], u), mixv(g.knee[0], g.knee[1], u) + fwd * (0.01 * k), 0.082 * k, 0.066 * k)) } } else { for i in 0..2 { b.push(c(g.hip[i], mixv(g.hip[i], g.knee[i], 0.45), 0.080 * k, 0.062 * k)) } }
            o.g(b, 0.055, q.topm, 8);
            let e = o.groups.last_mut().unwrap();
            e.side = side;
            if !clings { e.cut = Some((g.knee[0].1 + g.knee[1].1) * 0.5 - 0.02 * k) }
        }
    }
    if !covered && q.top != Top::Rags {
        if matches!(q.top, Top::Tee | Top::Shirt | Top::Vest | Top::Sweater | Top::Hoodie | Top::Jacket | Top::Suit | Top::Armor | Top::Kurta | Top::Coat | Top::Bodysuit) && !matches!(q.bottom, Bottom::Skirt | Bottom::Wrap) { o.g(hips(if q.top == Top::Kurta { 0.076 } else { 0.086 }), 0.03, q.botm, 0) }
        match q.bottom {
            Bottom::Skirt => if bent { seat(o, q.botm, 0.086, 0.40, 4) } else { o.shell(waist + hang * (0.012 * k), waist - hang * (0.36 * k), g.hside, (0.104 * w, 0.185 * w), k, vec![], 0.001, q.botm, 20); },
            Bottom::Wrap => if bent { seat(o, q.botm, 0.096, 0.88, 9) } else { let fm = (g.feet[0] + g.feet[1]) * 0.5; let gr = v(mix(waist.0, fm.0, 0.8), fm.1 - z.ank * 0.3, mix(waist.2, fm.2, 0.8)); o.shell(waist + up * (0.02 * k), gr, g.hside, (0.112 * w, 0.165 * w), k, vec![], 0.001, q.botm, 21); },
            _ => {}
        }
    }
    // cloth lies over a lifted thigh
    if !bent {
        let (mat, end, r, dp) = if q.top == Top::Kurta { (q.topm, 0.36, 0.080, 9) } else if q.top == Top::Coat { (q.topm, 0.44, 0.092, 9) } else if q.top == Top::Frock || q.top == Top::Pinafore { (q.topm, 0.34, 0.072, 4) } else if q.bottom == Bottom::Skirt { (q.botm, 0.34, 0.072, 4) } else { (0, 0., 0., 0) };
        if end > 0. { let mut b = vec![]; for i in 0..2 {
            let d = (g.knee[i] - g.hip[i]).norm();
            let off = sat((d - hang * d.dot(hang)).len() * 3.2 - 0.22);
            if off > 0. { let e = g.hip[i] + d * ((end - 0.05f32).min((g.knee[i] - g.hip[i]).len() / k) * k); b.push(c(g.hip[i], e, (r * k) * mix(0.75, 1., off), (r + 0.006) * k * mix(0.70, 1., off))) }
        } if !b.is_empty() { let h = g.hip[0] + g.hip[1]; b.push(c(h * 0.5, h * 0.5 - hang * (0.10 * k), 0.09 * k, 0.09 * k)); o.g(b, 0.05, mat, dp) } }
    }
    if q.face.toy == crate::toy::HEN {
        let mid = g.pelvis + g.up * (0.035 * k);
        o.g(vec![c(mid - g.side * (0.045 * k), mid + g.side * (0.045 * k), 0.125 * k, 0.125 * k), c(mid - g.fwd * (0.02 * k), mid - g.up * (0.040 * k), 0.110 * k, 0.085 * k)], 0.05, q.skin, 1);
    }
    if q.face.toy >= 2 {
        let at = g.pelvis - g.fwd * (0.105 * k * z.wide) + g.up * (0.010 * k);
        match q.face.toy {
            crate::toy::HEN => { let tip = at - g.fwd * (0.13 * k) + g.up * (0.14 * k) + g.side * (0.015 * (t * 3.).sin() * k); o.g(vec![c(at, tip, 0.050 * k, 0.012 * k), c(at, tip + g.side * (0.055 * k) - g.up * (0.035 * k), 0.040 * k, 0.010 * k), c(at, tip - g.side * (0.055 * k) - g.up * (0.035 * k), 0.040 * k, 0.010 * k)], 0.02, q.skin, 1) }
            _ => o.g(vec![c(at, at - g.fwd * (0.030 * k), 0.045 * k, 0.050 * k)], 0.01, q.skin, 1),
        }
    }
    extras(o, q, z, g, &hd, t, drift, &torso, base);
    long_hair(o, q, z, g, &hd, t, drift);
    o.heads.push(hd);
}
// Part 1 body capsules, attached to the kit's pose joints.
fn part1_clothes(o: &mut Out, q: &Person, g: &Fig, bent: bool) {
    let (side, up, fwd) = (g.side, g.up, g.fwd);
    let (p, ch) = (g.pelvis, g.chest);
    let cross = |pt: V, w: f32, r: f32| c(pt-side*w, pt+side*w, r, r);
    let n = ch+up*0.10;
    let straight = q.has("shirt_straight").is_some();
    let mut shirt = if straight {
        vec![cross(p+up*0.03,0.055,0.124),cross(p+up*0.02,0.064,0.100),
            cross(mixv(p,ch,0.25),0.059,0.100),cross((p+ch)*0.5,0.057,0.094),
            cross(mixv(p,ch,0.75),0.076,0.095),cross(ch,0.075,0.090)]
    } else {
        vec![cross(p+up*0.03,0.05,0.124),cross(p+up*0.02,0.055,0.118*0.8),
            cross((p+ch)*0.5,0.05,0.108*0.8),cross(ch,0.075,0.118*0.8)]
    };
    shirt.extend([cross(ch+up*0.085,0.13,0.066),
        c(n,mixv(n,g.neck,0.35),0.072,0.062)]);
    let a = ch-side*0.115;
    o.g(vec![c(a+up*0.135+fwd*0.01,a+up*0.03+fwd*0.105,0.030,0.036),
        c(a+up*0.03+fwd*0.105,a-up*0.26+fwd*0.105+side*0.01,0.036,0.042),
        c(a+up*0.135+fwd*0.01,a-fwd*0.105,0.030,0.036),
        c(a-fwd*0.105,a-up*0.20-fwd*0.110,0.036,0.040)],0.03,q.botm,4);
    let mut legs = vec![];
    let mut skin = vec![];
    let mut ends = g.feet;
    for i in 0..2 {
        let (el,wr,kn,ft) = (g.el[i],g.hands[i].pos,g.knee[i],g.feet[i]);
        let cuff = mixv(el,wr,0.45);
        if straight {
            shirt.push(c(g.sho[i], mixv(g.sho[i], el, 0.22), 0.060, 0.056));
            o.g(vec![c(g.sho[i], el, 0.060, 0.056), c(el, cuff, 0.055, 0.054)], 0.018, q.topm, 3);
        } else {
            shirt.push(c(g.sho[i],el,0.060,0.056));
            shirt.push(c(el,cuff,0.055,0.054));
        }
        o.shell(cuff,cuff+(wr-el).norm()*0.026,if (wr-el).norm().dot(side).abs()>0.9 { up } else { side },(0.057,0.057),1.,vec![],0.001,q.topm,31);
        skin.push(c(el,wr,0.036,0.024));
        skin.push(c(kn,ft,0.045,0.030));
        legs.push(c(g.hip[i],kn,0.105,0.098));
        legs.push(c(kn,mixv(kn,ft,0.80),0.098,0.092));
        ends[i] = mixv(kn,ft,0.78);
        let dir = (kn-g.hip[i]).norm();
        let hem = g.hip[i]+dir*0.09+up*0.032;
        shirt.push(c(g.hip[i]+up*0.065,hem,0.109,0.112));
    }
    let [k0,k1] = g.knee;
    let [f0,f1] = ends;
    // Only lateral separation should open the cloth across the thighs.
    let leg = |i: usize| (g.hip[i]-g.knee[i]).len() + (g.knee[i]-g.feet[i]).len();
    let spread = (g.feet[1]-g.feet[0]).dot(side).abs() / ((leg(0)+leg(1))*0.5);
    let w = if bent { 0. } else { ss(0.36, 0.459, spread) };
    if w <= 0. {
        legs.extend([c(k0,k1,0.092,0.092), c(f0,f1,0.088,0.088), c((k0+k1)*0.5,(f0+f1)*0.5,0.09,0.09)]);
    } else {
        for i in 0..2 {
            let taper = mix(0.098,0.065,w);
            legs[2*i] = c(g.hip[i],g.knee[i],0.105,taper);
            legs[2*i+1] = c(g.knee[i],mixv(g.knee[i],g.feet[i],0.80),taper,0.092);
        }
        let knee = mix(0.092, 0.075, w);
        let mid = mix(0.09, 0.081, w);
        legs.extend([c(k0,k1,knee,knee), c(f0,f1,0.088,0.088),
            c((k0+k1)*0.5,(f0+f1)*0.5,mid,mid)]);
        let panel = fwd*(0.009*w);
        let r = 0.090*w;
        let [h0,h1] = g.hip;
        for t in [0.25,0.50,0.75] {
            legs.push(c(mixv(h0,k0,t)+panel,mixv(h1,k1,t)+panel,r,r));
        }
        for t in [0.30,0.60] {
            legs.push(c(mixv(k0,f0,t)+panel,mixv(k1,f1,t)+panel,r,r));
        }
        let ridge = fwd*(0.109*w);
        for (h,k) in [(h0,k1),(h1,k0)] {
            legs.push(c(mixv(h,k,0.12)+ridge,mixv(h,k,0.92)+ridge,0.015*w,0.010*w));
        }
    }
    o.g(legs,0.06,q.botm,4);
    o.g(skin,0.018,q.skin,1);
    if !bent {
        // the shirt tail drapes over whatever the thighs do under it
        let low = mix(0.098, 0.065, w) + 0.012;
        for i in 0..2 { shirt.push(c(g.hip[i], g.knee[i], 0.117, low)) }
        shirt.push(c(k0, k1, mix(0.092, 0.075, w) + 0.012, mix(0.092, 0.075, w) + 0.012));
    }
    o.shell(p,ch,side,(0.23,0.23),1.,shirt,0.05,q.topm,if bent { 30 } else { 29 });
}

/// Three toes forward and one back.
fn bird_foot(o: &mut Out, q: &Person, g: &Fig, i: usize, k: f32) {
    let ft = g.feet[i] - UP * (0.030 * k);
    let d = g.footf[i];
    let across = d.cross(UP).norm();
    let ground = ft - UP * (0.012 * k);
    let mut t = vec![c(g.feet[i], ft, 0.012 * k, 0.015 * k)];
    for (x, z) in [(-0.055f32, 0.085f32), (0., 0.115), (0.055, 0.085), (0., -0.050)] { t.push(c(ft, ground + d * (z * k) + across * (x * k), 0.013 * k, 0.008 * k)) }
    o.g(t, 0.008 * k, q.shoem, 0);
}
fn foot(o: &mut Out, q: &Person, g: &Fig, i: usize, s: f32, k: f32) {
    let ft = g.feet[i];
    let d = g.footf[i];
    let across = d.cross(UP).norm();
    // a raised heel tips the foot over its toes
    let a = g.heel[i].clamp(-0.5, 1.4);
    let tip = |p: V| { let piv = ft + d * (0.10 * k) - v(0., 0.050 * k, 0.); let r = p - piv; piv + across * r.dot(across) + (d * r.dot(d) + UP * r.1).rot(across, -a * 0.75) };
    let dn = v(0., -1., 0.);
    let k = k * (1. + 0.10 * q.man);
    let full = if q.part1 { q.feet_full } else { 0. };
    if matches!(q.shoe, Shoe::Bare | Shoe::Sandals) {
        let ball = ft + d * (0.106 * k) + dn * (0.046 * k);
        let mut t = vec![c(tip(ball - across * (0.0195 * k)), tip(ball + across * (0.0195 * k)), 0.018 * k, 0.018 * k)];
        for j in 0..5 {
            let e = ball + across * (s * (j as f32 - 2.) * (0.0140 + full*0.002) * k);
            let big = if j == 0 { 1.25 } else { 1. };
            t.push(c(tip(e), tip(e + d * ((0.048 - 0.005 * j as f32) * k) + dn * (0.009 * k)), (0.0092 + full*0.002) * k * big, (0.0087 + full*0.0015 - 0.0006 * j as f32) * k * big));
        }
        t.push(c(ft, tip(ball), 0.0245 * k, 0.018 * k));
        t.push(c(tip(ft - d * (0.017 * k) + dn * (0.040 * k)), tip(ball), 0.0225 * k, 0.019 * k));
        o.g(t, 0.007 * k, q.skin, 1);
        if q.shoe == Shoe::Sandals {
            if full > 0. {
                let instep = |x: f32, y: f32| tip(ft + (d*0.073 + across*x + dn*y)*k);
                for sign in [-1., 1.] {
                    o.g(vec![c(instep(sign*0.039,0.062),instep(sign*0.028,0.026),0.007*full,0.009*full),
                        c(instep(sign*0.028,0.026),instep(0.,0.019),0.009*full,0.009*full)],0.004,q.shoem,0);
                }
            }
            let y = dn * (0.068 * k);
            o.g(vec![c(tip(ft - d * (0.03 * k) + y), tip(ft + d * (0.13 * k) + y), 0.026 * k, 0.034 * k)], 0.004, q.sole, 13);
            let e = ft + d * (0.115 * k) + dn * (0.030 * k);
            o.g(vec![c(tip(e), tip(ft + d * (0.055 * k) + across * (0.034 * k) + dn * (0.050 * k)), 0.006 * k, 0.007 * k), c(tip(e), tip(ft + d * (0.055 * k) - across * (0.034 * k) + dn * (0.050 * k)), 0.006 * k, 0.007 * k)], 0.004, q.shoem, 0);
        }
        return;
    }
    let y = |v_: f32| dn * (v_ * k);
    let mut b = vec![c(tip(ft - d * (0.020 * k) + y(0.030)), tip(ft + d * (0.075 * k) + y(0.036)), 0.036 * k, 0.033 * k), c(tip(ft + d * (0.075 * k) + y(0.036)), tip(ft + d * (0.150 * k) + y(0.044)), 0.034 * k, 0.026 * k), c(ft + UP * (0.005 * k), tip(ft + d * (0.050 * k) + y(0.024)), 0.033 * k, 0.028 * k)];
    if q.shoe == Shoe::Boots { let up = mixv(ft, g.knee[i], 0.34); b.push(c(ft, up, 0.036 * k, 0.047 * k)); b.push(c(up, up + (g.knee[i] - ft).norm() * (0.01 * k), 0.051 * k, 0.051 * k)) }
    o.g(b, 0.018 * k, q.shoem, 0);
    let y = dn * (0.062 * k);
    o.g(vec![c(tip(ft - d * (0.024 * k) + y), tip(ft + d * (0.150 * k) + y), 0.034 * k, 0.029 * k)], 0.004, q.sole, 13);
}
fn collar(o: &mut Out, q: &Person, z: &Size, g: &Fig, mat: u8, k: f32) {
    let r = z.nr + 0.013 * k;
    let n = g.neck - g.up * (0.030 * k);
    let mut b = vec![];
    let kurta = q.top == Top::Kurta;
    let nn = 26;
    for i in 0..nn {
        let p = |i: i32, dr: f32, dy: f32| { let a = 0.16 + i as f32 * (6.2832 - 0.32) / nn as f32; let front = 0.5 + 0.5 * a.cos(); n + g.side * (a.sin() * (r + dr)) + g.fwd * (a.cos() * (r + dr)) + g.up * ((dy - 0.014 * front - if dr > 0. { 0.020 * front.powi(6) } else { 0. }) * k) };
        b.push(c(p(i, 0., 0.004), p(i + 1, 0., 0.004), 0.0042 * k, 0.0042 * k));
        if kurta { b.push(c(p(i, 0., -0.004), p(i + 1, 0., -0.004), 0.0045 * k, 0.0045 * k)) } else { b.push(c(p(i, 0.006 * k, -0.007), p(i + 1, 0.006 * k, -0.007), 0.0050 * k, 0.0050 * k)); b.push(c(p(i, 0.012 * k, -0.017), p(i + 1, 0.012 * k, -0.017), 0.0045 * k, 0.0045 * k)) }
    }
    o.g(b, 0.010 * k, mat, 0);
    let w = z.wide * k;
    let a = g.chest + g.up * (0.075 * k) + g.fwd * (0.080 * w);
    let e = mixv(g.pelvis, g.chest, 0.35) + g.fwd * (0.103 * w);
    if q.has("tie").is_none() {
        let m = g.chest + g.fwd * (0.106 * w);
        o.g(vec![c(a, m, 0.0075 * k, 0.0075 * k), c(m, if q.top == Top::Kurta { mixv(m, e, 0.4) } else { e }, 0.0036 * k, 0.0036 * k)], 0.003, mat, 0);
        let n = if q.top == Top::Kurta { 3 } else { 5 };
        o.g((0..n).map(|j| { let u = j as f32 / 5.; let p = (if j == 0 { mixv(a, m, 0.6) } else { mixv(m, e, u - 0.1) }) + g.fwd * (0.0045 * k); c(p, p + g.fwd * 0.0015, 0.0046 * k, 0.0040 * k) }).collect(), 0.001, q.under, 0);
    }
}
fn armor(o: &mut Out, q: &Person, g: &Fig, z: &Size, k: f32, w: f32) {
    let (s, u, f) = (g.side, g.up, g.fwd);
    let ch = g.chest + f * (0.050 * k * w);
    let m = q.under;
    for x in [-1f32, 1.] {
        o.g(vec![c(ch + s * (x * 0.048 * k) + u * (0.030 * k), ch + s * (x * 0.060 * k) - u * (0.035 * k), 0.066 * k * w, 0.058 * k * w)], 0.01, m, 0);
        let i = if x > 0. { 0 } else { 1 };
        let a = g.sho[i] + s * (x * 0.018 * k) + u * (0.012 * k);
        o.g(vec![c(a, a + (g.el[i] - g.sho[i]).norm() * (0.045 * k), 0.076 * k, 0.066 * k)], 0.01, m, 0);
        let d = (g.hands[i].pos - g.el[i]).norm();
        o.g(vec![c(g.el[i] + d * (0.05 * k), g.hands[i].pos - d * (0.03 * k), 0.052 * k, 0.040 * k)], 0.01, m, 0);
        let kn = g.knee[i] + g.kpole[i] * (0.022 * k);
        o.g(vec![c(kn, kn + UP * 0.002, 0.050 * k, 0.050 * k)], 0.01, m, 0);
        let d = (g.feet[i] - g.knee[i]).norm();
        o.g(vec![c(g.knee[i] + d * (0.09 * k), g.feet[i] - d * (0.03 * k), 0.060 * k, 0.048 * k)], 0.01, m, 0);
    }
    for j in 0..3 { let p = mixv(g.chest, g.pelvis, 0.38 + 0.18 * j as f32) + f * (0.060 * k * w); o.g(vec![c(p - s * (0.040 * k), p + s * (0.040 * k), 0.044 * k * w, 0.044 * k * w)], 0.01, m, 0) }
    // a light in the middle of the chest
    let p = ch + f * (0.056 * k * w) + u * (0.006 * k);
    o.g(vec![c(p, p + f * 0.004, 0.019 * k, 0.018 * k)], 0.001, m + 1, 0);
    let _ = z;
}
fn shirt_collar(o: &mut Out, q: &Person, z: &Size, g: &Fig, base: usize) {
    let (side, up, fwd, k) = (g.side, g.up, g.fwd, z.k);
    // Sample only the original shirt, in torso coordinates even when leaning.
    let mine: Vec<Group> = o.groups[base..].iter().filter(|g| g.mat == q.topm).cloned().collect();
    let surf = |a: V| crate::dhappa::hit(&mine, a + fwd * 0.9, -fwd).map(|h| h.0);
    let start = g.chest + up * (0.135 * k);
    let end = g.pelvis - up * (0.015 * k);
    let mut strip = vec![];
    for j in -5..=5 {
        let x = j as f32 * 0.003;
        let line: Vec<V> = (0..=32).filter_map(|i| {
            surf(mixv(start, end, i as f32 / 32.) + side * (x * k)).map(|p| p - fwd * (0.003 * k))
        }).collect();
        strip.extend(line.windows(2).map(|w| c(w[0], w[1], 0.006 * k, 0.006 * k)));
    }
    if !strip.is_empty() { o.g(strip, 0.001 * k, q.topm, 0); }
    let mut buttons = vec![];
    for i in 0..7 {
        if let Some(p) = surf(mixv(start, end, 0.07 + 0.125 * i as f32)) {
            let p = p + fwd * (0.005 * k);
            // Parallel chords form a shallow round disc.
            for j in -3..=3 {
                let y = j as f32 * 0.0014;
                let dx = side * ((0.0045_f32.powi(2) - y*y).sqrt() * k);
                let a = p + up * (y*k);
                buttons.push(c(a-dx, a+dx, 0.0012*k, 0.0012*k));
            }
        }
    }
    if !buttons.is_empty() { o.g(buttons, 0.001*k, q.under, 0); }

    let mut cloth = vec![];
    let n = g.neck - up * (0.010 * k);
    let band = |a: f32, t: f32| {
        let r = z.nr + (0.018 + 0.019 * t) * k;
        n + (side * a.sin() + fwd * a.cos()) * r
            - up * ((0.027 * t + 0.017 * (0.5 + 0.5 * a.cos())) * k)
    };
    let rows = 10;
    for row in 0..rows {
        let t = row as f32 / (rows - 1) as f32;
        let at = |i: i32| band(0.30 + i as f32 * (6.2832 - 0.60) / 26., t);
        for i in 0..26 { cloth.push(c(at(i), at(i + 1), 0.005 * k, 0.005 * k)); }
    }
    for sign in [-1.0_f32, 1.] {
        for j in 0..=15 {
            let s = j as f32 / 15.;
            let a = sign * mix(0.30, 0.95, s);
            let from = band(a, 1.);                       // exactly on the band's lower edge
            let tip = g.chest + (side * (sign * mix(0.044, 0.054, s)) + up * 0.075) * k;
            let tip = surf(tip).map(|p| p + fwd * (0.003 * k)).unwrap_or(tip);
            let at = |u: f32| {
                let p = mixv(from, tip, u);
                match surf(p) {
                    // never sink into the shirt; settle onto it toward the tip
                    Some(h) => { let d = (h - p).dot(fwd) + 0.003 * k; p + fwd * d.max(d * u) }
                    None => p,
                }
            };
            for i in 0..6 {
                let (u0, u1) = (i as f32 / 6., (i + 1) as f32 / 6.);
                cloth.push(c(at(u0), at(u1), mix(0.005, 0.003, u0) * k, mix(0.005, 0.003, u1) * k));
            }
        }
    }
    o.g(cloth, 0.001 * k, q.topm, 0);
}

fn extras(o: &mut Out, q: &Person, z: &Size, g: &Fig, hd: &Head, t: f32, drift: V, torso: &[Cap], base: usize) {
    let (side, up, fwd, k, w) = (g.side, g.up, g.fwd, z.k, z.wide);
    let rows = [hd.r, hd.u, hd.f];
    let top = hd.world(hd.d.s[0]);
    let sr = hd.d.s[1];
    for &(e, m) in &q.extra {
        match EXTRAS[e] {
            "ribbon" => {
                // one red bow on the right side of the head, tails moving with the wind
                let kn = hd.world(v(0.070, 0.088, 0.035));
                let (r, u, f) = (hd.r, hd.u, hd.f);
                let s = hd.s;
                let mut b = vec![];
                for (dx, dy) in [(-0.040f32, 0.022f32), (0.036, -0.004)] {
                    let tip = kn + r * (dx * s) + u * (dy * s) + f * (0.006 * s);
                    let up_ = kn + r * (dx * 0.72 * s) + u * ((dy + 0.022) * s);
                    let dn = kn + r * (dx * 0.72 * s) + u * ((dy - 0.022) * s);
                    b.push(c(kn, up_, 0.006 * s, 0.009 * s)); b.push(c(up_, tip, 0.009 * s, 0.0085 * s)); b.push(c(tip, dn, 0.0085 * s, 0.009 * s)); b.push(c(dn, kn, 0.009 * s, 0.006 * s));
                    b.push(c(kn, tip, 0.006 * s, 0.006 * s));
                }
                b.push(c(kn, kn + f * (0.006 * s), 0.0125 * s, 0.011 * s));
                for j in [0f32, 1.] { let a = kn + r * ((0.006 + 0.016 * j) * s) - u * (0.038 * s) + f * (0.008 * s) - drift * 0.012 + (hd.r * hd.blow.0 + hd.u * hd.blow.1 + hd.f * hd.blow.2) * (0.035 * s); let e = a + r * ((0.004 + 0.010 * j) * s) - u * (0.036 * s) - drift * 0.022 + (hd.r * hd.blow.0 + hd.u * hd.blow.1 + hd.f * hd.blow.2) * (0.085 * s); b.push(c(kn, a, 0.0065 * s, 0.0075 * s)); b.push(c(a, e, 0.0075 * s, 0.0065 * s)); }
                o.g(b, 0.003, m, 0);
            }
            "crown" => {
                let s = hd.s;
                let y = if hd.d.toy != 0 { 0.098 } else { sr.1 * 0.86 };
                let rr = if hd.d.toy != 0 { 0.086 } else { sr.0 * 0.90 };
                let at = |a: f32, up_: f32, grow: f32| hd.world(v(a.cos() * rr * grow, y + up_, a.sin() * rr * grow - 0.006));
                let mut band = vec![];
                for i in 0..16 { let a = i as f32 * 0.3927; band.push(c(at(a, 0., 1.), at(a + 0.3927, 0., 1.), 0.012 * s, 0.012 * s)) }
                for i in 0..8 { let a = i as f32 * 0.7854 + 1.5708; let tall = if i == 0 { 0.075 } else if i % 2 == 0 { 0.058 } else { 0.042 }; band.push(c(at(a, 0.004, 1.), at(a, tall, 1.10), 0.011 * s, 0.0022 * s)); band.push(c(at(a, tall, 1.10), at(a, tall + 0.004, 1.10), 0.0052 * s, 0.0052 * s)) }
                o.g(band, 0.004, m, 0);
            }
            "pauldrons" => {
                for i in 0..2 {
                    let sg = if i == 0 { 1. } else { -1. };
                    let top = g.sho[i] + up * (0.030 * k) + side * (sg * 0.012 * k);
                    o.g(vec![c(top - side * (sg * 0.020 * k), top + side * (sg * 0.028 * k) - up * (0.030 * k), 0.062 * k * w, 0.050 * k * w)], 0.01, m, 0);
                    o.g(vec![c(top + up * (0.020 * k), top + up * (0.085 * k) + side * (sg * 0.045 * k), 0.016 * k, 0.002 * k), c(top + side * (sg * 0.040 * k), top + side * (sg * 0.105 * k) + up * (0.035 * k), 0.014 * k, 0.002 * k)], 0.005, m, 0);
                    o.g((0..3).map(|j| { let e = mixv(g.sho[i], g.el[i], 0.18 + 0.16 * j as f32); let ax_ = (g.el[i] - g.sho[i]).norm(); c(e, e + ax_ * (0.012 * k), (0.055 - 0.004 * j as f32) * k * w, (0.052 - 0.004 * j as f32) * k * w) }).collect(), 0.001, m, 0);
                }
            }
            "shirt_straight" => {},
            "shirt_collar" => shirt_collar(o, q, z, g, base),
            "placket" => {
                // standing open collar, front seam, buttons, torn hem
                let mine: Vec<Group> = o.groups[base..].iter().filter(|g| g.mat == q.topm).cloned().collect();
                let n = g.neck - up * (0.016 * k);
                let rr = z.nr + 0.002 * k;
                let mut b = vec![];
                let nn = 24;
                for i in 0..nn {
                    let p = |i: i32, lift: f32, out: f32| { let a = 0.26 + i as f32 * (6.2832 - 0.52) / nn as f32; let front = 0.5 + 0.5 * a.cos(); n + side * (a.sin() * (rr + out)) + fwd * (a.cos() * (rr + out)) + up * ((lift * (1. - 0.55 * front)) * k) };
                    b.push(c(p(i, -0.010, 0.007 * k), p(i + 1, -0.010, 0.007 * k), 0.0085 * k, 0.0085 * k));
                    b.push(c(p(i, 0.016, 0.006 * k), p(i + 1, 0.016, 0.006 * k), 0.0050 * k, 0.0050 * k));
                }
                o.g(b, 0.012 * k, m, 0);
                let fm = (g.feet[0] + g.feet[1]) * 0.5;
                let waist = g.pelvis + up * (0.100 * k);
                let low_y = g.o.1.max(fm.1 - z.ank) + 0.02;
                let top_y = g.chest.1 + 0.040 * k;
                let axis = |y: f32| { if y > waist.1 { mixv(waist, g.chest, sat((y - waist.1) / (g.chest.1 - waist.1).max(0.01))) } else { let t = sat((waist.1 - y) / (waist.1 - low_y).max(0.01)); mixv(waist, v(mix(waist.0, fm.0, 0.8), low_y, mix(waist.2, fm.2, 0.8)), t) } };
                let surf = |y: f32, d: V| { let a = axis(y); let a = v(a.0, y, a.2); crate::dhappa::hit(&mine, a + d * 0.9, -d).map(|h| h.0) };
                let ys: Vec<f32> = (0..=26).map(|i| mix(top_y, low_y + 0.10, i as f32 / 26.)).collect();
                let line: Vec<V> = ys.iter().filter_map(|&y| surf(y, fwd)).collect();
                let edge = |d: f32| line.windows(2).map(|w| c(w[0] + side * d + fwd * (0.002 * k), w[1] + side * d + fwd * (0.002 * k), 0.0048 * k, 0.0048 * k)).collect::<Vec<_>>();
                if line.len() > 1 { o.g(edge(0.014 * k), 0.002, m, 0); }
                let mut bt = vec![];
                for i in 0..6 { let y = mix(top_y - 0.045 * k, waist.1 - 0.10 * k, i as f32 / 5.); if let Some(p) = surf(y, fwd) { let p = p - side * (0.008 * k) + fwd * (0.006 * k); bt.push(c(p, p + fwd * (0.004 * k), 0.0135 * k, 0.0110 * k)) } }
                if !bt.is_empty() { o.g(bt, 0.001, m + 1, 0); }
                let mut hem = vec![];
                for i in 0..34 {
                    let a = i as f32 / 34. * 6.2832 + 0.09;
                    let d = side * a.sin() + fwd * a.cos();
                    if let Some(p) = surf(low_y + 0.075, d) {
                        let h = |j| hash(i, j, 611);
                        let len = (0.045 + 0.085 * h(1)) * (p.1 - low_y).max(0.02) / 0.075;
                        let e = p - d * (0.006 * k) - UP * len.min((p.1 - g.o.1 - 0.008).max(0.01)) + side * ((h(2) - 0.5) * 0.05);
                        hem.push(c(p - d * (0.016 * k), e, (0.012 + 0.010 * h(3)) * k, 0.0022 * k));
                    }
                }
                if !hem.is_empty() { o.g(hem, 0.006, q.topm, 0); }
            }
            "ribs" => {
                let mut bones=vec![];
                for sign in [-1.,1.] {
                    let x=side*sign;
                    let at=|a,b,d| g.chest+(x*(a*w)+up*b+fwd*(d*w))*k;
                    bones.push(c(at(0.012,0.055,0.085),at(0.139,0.048,0.058),0.009*k,0.008*k));
                    for i in 0..5 {
                        let u=i as f32;
                        let a=at(0.019,-u*0.029,0.100+u*0.002);
                        let b=at(0.082,-u*0.029-0.012,0.099-u*0.002);
                        let d=at(0.135-u*0.004,-u*0.029-0.030,0.062);
                        bones.extend([c(a,b,0.005*k,0.008*k),c(b,d,0.008*k,0.004*k)]);
                    }
                }
                o.g(bones,0.006*k,m,1);
            }
            "torn_wrap" => {
                let mut cloth=vec![];
                for i in 0..24 {
                    let a=i as f32*std::f32::consts::TAU/24.;
                    let out=(g.hside*(a.cos()*0.143)+fwd*(a.sin()*0.108))*k*w;
                    let top=g.pelvis+out+up*(0.038*k);
                    let end=g.pelvis+out*1.08-up*((0.13+0.068*(i*7%11) as f32/10.)*k);
                    cloth.push(c(top,mixv(top,end,0.66),0.026*k,0.025*k));
                    cloth.push(c(mixv(top,end,0.66),end,0.025*k,0.004*k));
                }
                o.g(cloth,0.009*k,m,4);
            }
            "shawl" => {
                let mut b = torso.to_vec();
                for i in 0..2 { b.push(c(g.sho[i], mixv(g.sho[i], g.el[i], 0.85), 0.046 * k, 0.044 * k)) }
                o.shell(g.pelvis + up * (0.05 * k), g.neck + up * (0.004 * k), side, (0.24 * w, 0.24 * w), k, b, 0.06, m, 15);
            }
            "scarf" => {
                // toys wear it thick and well clear of the chest
                let (grow, thick, out) = if q.face.toy != 0 { (0.020 * k, 0.027 * k, 0.050 * k * z.wide) } else { (0., 0.019 * k, 0.) };
                let r = z.nr + 0.026 * k + grow;
                let n = g.neck - up * (0.018 * k) + up * (grow * 0.6);
                let mut b = vec![];
                for l in 0..2 { for i in 0..12 { let p = |i: i32| { let a = i as f32 * 0.5236; n + side * (a.sin() * r * 1.05) + fwd * (a.cos() * r) + up * ((l as f32 * 0.022 - 0.010 * a.cos()) * k) }; b.push(c(p(i), p(i + 1), thick, thick)) } }
                o.g(b, 0.012, m, 6);
                // two ends that trail behind the movement
                for x in [-1f32, 1.] {
                    let a = n + fwd * (r + 0.010 * k + out * 0.5) + side * (x * 0.025 * k);
                    let mut p = a;
                    let mut l = vec![];
                    for j in 1..=6 { let u = j as f32 / 6.; let nx = a + fwd * ((0.040 * k + out) * (u * 2.).min(1.)) - UP * (0.42 * k * u) + side * (x * 0.02 * k * u) - drift * (0.16 * u * u) + side * (0.010 * u * (t * 2.6 + x + u * 3.).sin()); for y in [-1.5f32, -0.5, 0.5, 1.5] { l.push(c(p + side * (y * 0.016 * k), nx + side * (y * 0.017 * k), 0.0105 * k, 0.0105 * k)) } p = nx }
                    o.g(l, 0.014, m, 6);
                }
            }
            "cape" => {
                let n = 9;
                let ln = z.ph * 1.38;
                let mut rows_: Vec<Vec<V>> = vec![];
                for i in 0..=7 {
                    let u = i as f32 / 7.;
                    let wd = mix(z.sw * 1.05, z.sw * 2.1, u.powf(0.7));
                    let bk = 0.105 * k * w + 0.05 * k * u;
                    rows_.push((0..n).map(|j| { let x = j as f32 / (n - 1) as f32 * 2. - 1.; let wave = 0.030 * k * u * ((x * 7. + t * 1.4).sin() + 0.6 * (x * 13. - t * 2.3 + u * 4.).sin()); let mut p = g.chest + up * (0.092 * k) + side * (x * wd) - fwd * (bk * (1. - 0.62 * x * x * (1. - u))) - UP * (ln * u) - drift * (0.34 * u * u) - fwd * wave; p.1 = p.1.max(g.o.1 + 0.025); p }).collect());
                }
                for i in 0..7 { let mut l = vec![]; for j in 0..n { let th = z.sw * 2.1 / n as f32 * mix(0.75, 1.15, i as f32 / 7.); l.push(c(rows_[i][j], rows_[i + 1][j], th, th * 1.05)) } for c_ in &mut l { c_.ra = c_.ra.min(0.034); c_.rb = c_.rb.min(0.036) } o.g(l, 0.034, m, 6) }
            }
            "cap" => {
                let mut s = Solid::new(vec![Prim::new(S::Egg((sr + v(0.013, 0.012, 0.013)) * z.hs), top + hd.u * (0.006 * z.hs))], m);
                s.add[0].r = rows;
                let mut cu = Prim::new(S::Box(v(0.2, 0.1, 0.2) * z.hs, 0.), top - hd.u * ((0.1 - 0.036) * z.hs));
                cu.r = rows;
                s.cut.push(cu);
                s.fit();
                o.solids.push(s);
                let b = top + hd.u * (0.036 * z.hs) + hd.f * (0.080 * z.hs);
                o.g((0..7).map(|i| { let x = (i as f32 / 6. - 0.5) * 2.; c(b + hd.r * (x * 0.062 * z.hs), b + hd.r * (x * 0.050 * z.hs) + (hd.f - hd.u * 0.22) * (0.066 * z.hs * (1. - 0.35 * x * x)), 0.0075 * z.hs, 0.0065 * z.hs) }).collect(), 0.012, m, 0);
            }
            "turban" => {
                let mut b = vec![];
                for l in 0..9 {
                    let u = l as f32 / 8.;
                    let r = (0.088 + 0.016 * (u * 2.6).sin()) * z.hs * mix(1., 0.50, u.powi(3));
                    let ti = if l % 2 == 0 { 0.34 } else { -0.28 } * (1. - 0.5 * u);
                    for i in 0..18 { let p = |i: i32| { let a = i as f32 * 0.34907; top + hd.r * (a.sin() * r * 0.96) + hd.f * (a.cos() * r * 1.10 - 0.004) + hd.u * ((0.030 + 0.070 * u + ti * 0.075 * a.sin() + 0.010 * a.cos()) * z.hs) }; b.push(c(p(i), p(i + 1), 0.0135 * z.hs, 0.0135 * z.hs)) }
                }
                o.g(b, 0.005, m, 0);
                let mut s = Solid::new(vec![Prim::new(S::Egg((sr + v(0.012, 0.016, 0.012)) * z.hs), top + hd.u * (0.012 * z.hs))], m);
                s.add[0].r = rows;
                let mut cu = Prim::new(S::Box(v(0.2, 0.1, 0.2) * z.hs, 0.), top - hd.u * ((0.1 - 0.036) * z.hs));
                cu.r = rows;
                s.cut.push(cu);
                s.fit();
                o.solids.push(s);
            }
            "hood" | "helmet" => {
                let hood = EXTRAS[e] == "hood";
                let gr = if hood { v(0.022, 0.024, 0.024) } else { v(0.018, 0.020, 0.020) };
                let mut s = Solid::new(vec![Prim::new(S::Egg((sr + gr) * z.hs), top + hd.u * (0.004 * z.hs))], m);
                if hood { s.add.push(Prim::new(S::Egg(v(0.092, 0.080, 0.090) * z.hs), hd.world(v(0., -0.062, -0.030)))); s.k = 0.03 }
                for a in &mut s.add { a.r = rows }
                let mut cu = Prim::new(S::Egg(v(0.074, if hood { 0.108 } else { 0.082 }, 0.075) * z.hs), hd.world(v(0., if hood { -0.012 } else { -0.030 }, 0.100)));
                cu.r = rows;
                s.cut.push(cu);
                let mut inn = Prim::new(S::Egg((sr + gr * 0.55) * z.hs), top + hd.u * (0.004 * z.hs));
                inn.r = rows;
                s.cut.push(inn);
                if hood { let mut i2 = Prim::new(S::Egg(v(0.080, 0.078, 0.082) * z.hs), hd.world(v(0., -0.062, -0.022))); i2.r = rows; s.cut.push(i2) }
                s.fit();
                o.solids.push(s);
            }
            "backpack" => {
                let p = g.chest - fwd * (0.150 * k * w) - up * (0.060 * k);
                let mut s = Solid::new(vec![Prim::new(S::Box(v(0.105, 0.150, 0.062) * k, 0.030 * k), p), Prim::new(S::Box(v(0.080, 0.070, 0.025) * k, 0.018 * k), p - fwd * (0.070 * k) - up * (0.055 * k))], m);
                for a in &mut s.add { a.r = [side, up, side.cross(up)] }
                s.k = 0.01;
                s.fit();
                o.solids.push(s);
                let thick = if matches!(q.top, Top::Hoodie | Top::Sweater | Top::Jacket | Top::Coat) { 0.012 } else { 0.004 };
                let rr = 0.098 * w + thick;
                for x in [-1f32, 1.] {
                    let at = |a: f32, sx: f32, dy: f32| g.chest + side * (x * sx * k) + up * ((0.030 + dy + 0.090 * a.cos()) * k) + fwd * ((0.008 + rr * a.sin()) * k);
                    let l: Vec<V> = vec![at(-1.3, 0.074, 0.01), at(-0.7, 0.070, 0.026), at(-0.1, 0.068, 0.030), at(0.5, 0.068, 0.020), at(1.0, 0.070, 0.004), at(1.5, 0.074, -0.03), at(1.5, 0.082, -0.075), at(1.25, 0.092, -0.145), at(0.7, 0.108, -0.205)];
                    let mut c_ = vec![];
                    for i in 0..l.len() - 1 { for y in [-0.5f32, 0.5] { c_.push(c(l[i] + side * (y * 0.012 * k), l[i + 1] + side * (y * 0.012 * k), 0.0085 * k, 0.0085 * k)) } }
                    o.g(c_, 0.006, m, 0)
                }
            }
            "belt" => {
                let p = g.pelvis + up * (0.040 * k);
                o.g((0..16).map(|i| { let e = |i: i32| { let a = i as f32 * 0.3927; p + side * (a.sin() * 0.136 * k * w) + fwd * (a.cos() * 0.102 * k * w) }; c(e(i), e(i + 1), 0.014 * k, 0.014 * k) }).collect(), 0.004, m, 0);
                let b = p + fwd * (0.108 * k * w);
                o.g(vec![c(b - side * (0.014 * k), b + side * (0.014 * k), 0.017 * k, 0.017 * k)], 0.002, m + 1, 0);
            }
            "tie" => {
                let a = g.neck + fwd * (z.nr + 0.028 * k) - up * (0.042 * k);
                let ch = g.chest + fwd * (0.112 * k * w);
                let e = mixv(g.pelvis, g.chest, 0.30) + fwd * (0.112 * k * w);
                o.g(vec![c(a, a - up * 0.012 * k, 0.013 * k, 0.009 * k), c(a, ch, 0.0075 * k, 0.0125 * k), c(ch, e, 0.0125 * k, 0.018 * k), c(e, e - up * (0.025 * k), 0.018 * k, 0.004 * k)], 0.004, m, 0);
            }
            "horns" => for x in [-1f32, 1.] {
                let mut p = hd.world(v(x * 0.045, 0.100, 0.030));
                let mut d = (hd.u + hd.r * (x * 0.8) + hd.f * 0.2).norm();
                let mut l = vec![];
                for j in 0..7 { let r = 0.017 * (1. - j as f32 / 7.3) * z.hs; let n = p + d * (0.026 * z.hs); l.push(c(p, n, r * 1.05, 0.017 * (1. - (j + 1) as f32 / 7.3) * z.hs)); p = n; d = (d + hd.u * 0.16 - hd.r * (x * 0.13) - hd.f * 0.05).norm() }
                o.g(l, 0.002, m, 12);
            },
            _ => {}
        }
    }
}
/// Locks of hair: each starts on the scalp, is combed away from the crown and then falls under its own weight,
/// staying outside the skull, clear of the eyes, and resting on neck and shoulders.
fn locks(o: &mut Out, q: &Person, z: &Size, g: &Fig, h: &Head, t: f32, calm: V) {
    let o_ = h.d.locks;
    let (c0, r) = (h.d.s[0], h.d.s[1]);
    let s = h.s;
    let n = o_.count.max(1) as usize;
    // evenly over the part of the head that grows hair: not the face, not the ears
    let mut roots = vec![];
    for i in 0..n * 3 {
        let y = 1. - (i as f32 + 0.5) / (n * 3) as f32 * 1.35;
        let ring = (1. - y * y).max(0.).sqrt();
        let a = i as f32 * 2.399963;
        let d = v(a.sin() * ring, y, a.cos() * ring);
        if (d.2 > 0.12 && d.1 < 0.56) || (d.2 > -0.45 && d.1 < 0.12) { continue }
        roots.push(d);
    }
    let pick = n.min(roots.len());
    let curly = sat(o_.curl);
    let steps = if curly > 0.05 { 18 } else if o_.length > 0.22 { 8 } else { 5 };
    let mut groups: Vec<Vec<Cap>> = vec![vec![]; 8];
    for i in 0..pick {
        let d = roots[i * roots.len() / pick];
        let rnd = |k: i32| hash(i as i32, k, 917);
        let d = (d + v(rnd(1) - 0.5, 0., rnd(2) - 0.5) * 0.10).norm();
        let root = c0 + v(d.0 * r.0, d.1 * r.1, d.2 * r.2) * 1.02;
        let px = o_.part * 0.040;
        let side = if root.0 >= px { 1. } else { -1. };
        let mut flow = root - (c0 + v(px, r.1, -0.022));
        if d.2 > 0.12 { flow = mixv(v(side, -0.20, -0.75), v(side * 0.25, -0.45, 1.0), sat(o_.fringe)) }
        let nl = v(d.0 / r.0, d.1 / r.1, d.2 / r.2).norm();
        let flow = (flow - nl * flow.dot(nl)).norm();
        let normal = h.r * nl.0 + h.u * nl.1 + h.f * nl.2;
        let mut dir = ((h.r * flow.0 + h.u * flow.1 + h.f * flow.2) + normal * (0.15 + 0.85 * o_.lift)).norm();
        let len = o_.length * (0.82 + 0.36 * rnd(3)) * if d.2 > 0.12 && o_.fringe > 0. { 0.45 + 0.35 * (1. - o_.fringe) } else { 1. };
        let seg = len / steps as f32;
        // outside the skull by a little more for each layer, and never over the eyes
        let stand = 0.004 + 0.010 * o_.lift + 0.006 * rnd(4);
        let keep = |p: V| -> V {
            let mut q = h.local(p);
            let rr = r + v(stand, stand, stand);
            let e = v((q.0 - c0.0) / rr.0, (q.1 - c0.1) / rr.1, (q.2 - c0.2) / rr.2);
            let l = e.len();
            if l < 1. && l > 1e-4 { q = c0 + v(e.0 * rr.0, e.1 * rr.1, e.2 * rr.2) * (1. / l) }
            let brow = 0.062 - 0.026 * o_.fringe;
            if q.2 > 0.030 && q.1 < brow && q.1 > -0.13 && q.0.abs() < 0.070 { q.0 = side * 0.070 }
            let mut p = h.world(q);
            // the neck, then the chest and shoulders
            let a = p - h.neck;
            let flat = a - UP * a.dot(UP);
            let need = h.nr + 0.012 * z.k;
            if a.dot(UP) < 0.02 && flat.len() < need && flat.len() > 1e-4 { p = p + flat * (need / flat.len() - 1.) }
            let a = p - g.chest;
            let b = a - g.up * a.dot(g.up);
            let need = 0.128 * z.k * z.wide;
            let l = b.len();
            if a.dot(g.up) < 0.11 * z.k && l < need && l > 1e-4 { p = p + b * ((need - l) / l) }
            p
        };
        let mut at = keep(h.world(root));
        let mut last = at;
        let thick = 0.0074 * o_.thick * s * (0.8 + 0.4 * rnd(5));
        let sector = (((d.0.atan2(d.2) + std::f32::consts::PI) / std::f32::consts::TAU * 8.) as usize).min(7);
        for j in 0..steps {
            let w = (j + 1) as f32 / steps as f32;
            dir = (dir - UP * (seg * (9. + 7. * w))).norm();
            at = keep(at + dir * seg);
            let mut p = at;
            if curly > 0.05 {
                let a = dir.cross(normal).norm();
                let b = dir.cross(a);
                // the same turns per metre however long the lock is
                let ph = rnd(6) * 6.28 + (j + 1) as f32 * (seg * 110.).min(1.5);
                p = keep(p + (a * ph.cos() + b * ph.sin()) * (0.010 * curly * s * (w * 3.).min(1.)));
            }
            // longer hair moves
            let loose = w * w * (len / 0.25).min(1.4);
            p = p + v((t * 1.1 + i as f32 * 0.7).sin(), 0., (t * 0.9 + i as f32 * 1.9).cos()) * (0.006 * loose) - calm * loose;
            let rad = |w: f32| thick * (1. - 0.72 * w * w);
            groups[sector].push(c(last, p, rad(j as f32 / steps as f32), rad(w)));
            last = p;
        }
    }
    for l in groups {
        for part in l.chunks(120) { o.g(part.to_vec(), 0.0035, q.hair, 7); o.groups.last_mut().unwrap().boxy = true }
    }
}
/// Hanging hair: ropes, bun, tail, plaits, spikes.
fn long_hair(o: &mut Out, q: &Person, z: &Size, g: &Fig, h: &Head, t: f32, drift: V) {
    let s = h.s;
    let m = q.hair;
    let ctr = h.pos + h.u * (0.034 * s) - h.f * (0.014 * s);
    let out = |p: V, r: f32| { let d = p - ctr; let l = d.len(); if l < r { ctr + d * (r / l.max(1e-4)) } else { p } };
    let calm = drift * 0.10;
    match h.d.hair {
        Do::Long => {
            let n = 42;
            let mut ropes: Vec<Vec<Cap>> = vec![vec![]; 6];
            for i in 0..n {
                let q = |k| hash(i, k, 61);
                let an = 1.62 + (i as f32 + 0.6 * (q(9) - 0.5)) / (n - 1) as f32 * (std::f32::consts::TAU - 3.24);
                let (sn, cs) = an.sin_cos();
                let dir = (h.r * sn + h.f * cs).norm();
                let root = ctr + h.u * (0.040 * s) + dir * (0.062 * s);
                let lay = (i % 3) as f32 * 0.005 + 0.010 * (-cs).max(0.);
                let m1 = out(ctr - h.u * (0.022 * s) + dir * (0.074 * s), (0.077 + lay) * s);
                let m2 = out(mixv(m1 - h.u * (0.03 * s), m1 - UP * (0.085 * s), 0.75) + dir * (0.004 * s), (0.080 + lay) * s);
                let len = (0.20 + 0.13 * q(2)) * z.k.max(0.8) * 1.2;
                // rests on the back and shoulders instead of passing through
                let push = |p: V| { let a = p - g.chest; let b = a - g.up * a.dot(g.up); let need = 0.125 * z.k * z.wide; let l = b.len(); if a.dot(g.up) < 0.10 * z.k && l < need { p + b.norm() * (need - l) } else { p } };
                let sway = v(0.010 * (t * 1.1 + i as f32 * 0.7).sin(), 0., 0.010 * (t * 0.9 + i as f32 * 1.9).cos());
                let e1 = push(m2 - UP * (len * 0.5) + dir * 0.010 + v(0.022 * (q(4) - 0.5), 0., 0.022 * (q(5) - 0.5)) + sway * 0.5 - calm * 0.5);
                let e2 = push(e1 - h.f * (0.030 * dir.dot(h.r).abs() * z.k) - UP * (len * 0.5) + v(0.026 * (q(6) - 0.5), 0., 0.026 * (q(7) - 0.5)) + sway - calm * 1.4);
                let w = (0.0092 + 0.0045 * q(8)) * s;
                let r = &mut ropes[(i * 6 / n) as usize];
                r.push(c(root, m1, w * 1.1, w * 1.15));
                r.push(c(m1, m2, w * 1.15, w * 1.1));
                r.push(c(m2, e1, w * 1.1, w));
                r.push(c(e1, e2, w, 0.004));
            }
            for r in ropes { if r.is_empty() { continue } o.g(r, 0.014, m, 5); o.groups.last_mut().unwrap().boxy = true }
        }
        Do::Bun | Do::LowBun => {
            let b = h.world(if q.face.hair == Do::LowBun { v(0.,-0.048,-0.099) } else { v(0., 0.018, -0.118) });
            let mut l = vec![c(b, b + h.f * 0.004, 0.034 * s, 0.034 * s)];
            for i in 0..12 { let p = |i: i32| { let a = i as f32 * 0.5236; b + h.r * (a.sin() * 0.026 * s) + h.u * (a.cos() * 0.026 * s) - h.f * (0.008 * s) }; l.push(c(p(i), p(i + 1), 0.0125 * s, 0.0125 * s)) }
            o.g(l, 0.006, m, 5);
        }
        Do::Tail => {
            let a = h.world(v(0., 0.052, -0.108));
            let mut l = vec![c(a, h.world(v(0., 0.045, -0.090)), 0.017 * s, 0.022 * s)];
            for j in 0..7 { let an = j as f32 * 0.9; let of = h.r * (an.sin() * 0.011 * s) + h.u * (an.cos() * 0.008 * s); let mid = a - h.f * (0.045 * s) - UP * (0.055 * s) + of * 1.7 - calm * 0.6; let e = a - h.f * (0.040 * s) - UP * ((0.20 + 0.04 * hash(j, 1, 3)) * s) + of * 1.2 - calm * 2.2 + v(0.012 * (t * 2.3).sin(), 0., 0.); l.push(c(a + of * 0.5, mid, 0.011 * s, 0.014 * s)); l.push(c(mid, e, 0.014 * s, 0.003)) }
            o.g(l, 0.012, m, 5);
        }
        Do::Plaits => {
            let f = g.fwd;
            for x in [-1f32, 1.] {
                let mut pl = vec![];
                let root = h.pos + h.r * (x * 0.084 * s) - h.u * (0.013 * s);
                let bend = g.neck - g.side * (x * 0.076 * z.k) + f * (0.060 * z.k) + g.up * (0.034 * z.k);
                let bc = g.chest - g.side * (x * 0.064 * z.k) + f * (0.114 * z.k * z.wide) - calm * 0.5 + h.r * (0.004 * (t * 2.4 + x).sin());
                pl.push(c(root, bend, 0.0165 * s, 0.015 * s));
                for i in 0..6 { let u = i as f32 / 6.; let pt = |a| mixv(bend, bc, a); for j in [-1f32, 1.] { let d = g.side * (j * x); pl.push(c(pt(u) + d * 0.0075, pt(u + 0.17) - d * 0.0065 + f * (j * 0.005), (0.0105 - 0.003 * u) * s, (0.0085 - 0.002 * u) * s)) } }
                pl.push(c(bc, bc - g.up * 0.045 + f * 0.004, 0.007, 0.0035));
                o.g(pl, 0.004, m, 0);
                let mut b = vec![c(bc - g.side * 0.002, bc + g.side * 0.002, 0.0085, 0.0085)];
                for j in [-1f32, 1.] { b.push(c(bc, bc + g.side * (j * 0.021) + g.up * 0.007, 0.0045, 0.0115)); b.push(c(bc, bc + g.side * (j * 0.012) - g.up * 0.032 + f * 0.004, 0.005, 0.0035)) }
                o.g(b, 0.002, q.under, 0);
            }
        }
        Do::Locks => locks(o, q, z, g, h, t, calm),
        Do::Spiky => {
            let mut l = vec![];
            for i in 0..26 {
                let (a, e) = (hash(i, 1, 5) * 6.2832, 0.15 + 1.05 * hash(i, 2, 5));
                let d = v(a.sin() * e.cos(), e.sin(), a.cos() * e.cos());
                if d.2 > 0.55 && d.1 < 0.55 { continue }
                let b = h.d.s[0] + v(d.0 * 0.080, d.1 * 0.092, d.2 * 0.094);
                let ln = 0.045 + 0.045 * hash(i, 3, 5);
                let tip = b + (d + v(0., 0.35, -0.25)).norm() * ln;
                l.push(c(h.world(b), h.world(tip) - calm * 0.3, 0.021 * s, 0.0012));
            }
            o.g(l, 0.010, m, 5);
        }
        _ => {}
    }
}

/// Shaped cloth. `d0`: smooth union of `caps[2..]` at `p`. Works in the size of a 1.5 m person and scales back.
pub fn shell(g: &Group, p: V, d0: f32) -> (f32, u8) {
    let sc = g.cut.unwrap_or(1.);
    let i = 1. / sc;
    let axis = &g.caps[0];
    let len = 1. / axis.iv.sqrt();
    let y = axis.ba * (1. / len);
    let q = (p - axis.a) * i;
    let len = len * i;
    let h = q.dot(y);
    let x = g.caps[1].ba.norm();
    let x = (x - y * x.dot(y)).norm();
    let z = y.cross(x);
    let (u, w) = (q.dot(x), q.dot(z));
    let t = sat(h / len);
    let d0 = d0 * i;
    let (ra, rb) = (axis.ra, axis.rb);
    let (d, m) = match g.disp {
        31 => ((v(u,w,0.).len()-mix(ra,rb,t)).max(-h).max(h-len),g.mat),
        29 | 30 => {
            let fold = (u*83.+(h*23.).sin()).sin()*ss(0.30,0.10,h);
            let mut d = d0-0.003*fold;
            if h < 0.22 {
                let edge = if g.disp == 29 { -0.116-h } else { (w-0.185).min(0.16-h) };
                d = smax(d-0.003*ss(-0.016,-0.012,edge),edge,0.003);
            }
            (d*0.78,g.mat)
        }
        // pleated skirt
        20 => {
            let a = u.atan2(w);
            let fold = (7. * a + 0.15 * t).cos();
            let r = ra * 0.80 + (rb - ra * 0.80) * t.powf(0.85) + (0.001 + 0.010 * t) * fold + 0.002 * (18. * a).cos() * (1. - t) * t;
            (smax(v(u, w * 1.10, 0.).len() - r, h - len, 0.008).max(-h) * 0.72, g.mat)
        }
        // straight hanging cloth: kurta tails, lungi, robe; 22 = coat tails, open in front
        21 | 22 => {
            let a = u.atan2(w);
            let n = noise(v(a.sin() * 1.6 + 5., t * 1.3, a.cos() * 1.6)) * 5.;
            let fold = (0.0012 + 0.0095 * t) * (a * 9. + n).sin() + 0.0035 * t * (a * 19. - n * 1.6).sin();
            let r = mix(ra, rb, t.powf(0.8));
            let hem = h + 0.008 * (a * 5. + n).sin() * t;
            let mut d = smax(v(u, w * mix(1.32, 1.12, t), 0.).len() - r - fold, hem - len, 0.010).max(-h);
            if g.disp == 22 { let f = if y.1 < 0. { -w } else { w }; if f > 0. { d = smax(d, 0.030 + 0.05 * t - u.abs(), 0.006) } }
            (d * 0.62, g.mat)
        }
        // jacket, open down the front
        14 => {
            let d = d0 - 0.0095 - 0.0022 * (noise(v(u * 22., h * 16., w * 22.)) - 0.5);
            let ow = mix(0.052, 0.034, t) + 0.045 * ss(0.62, 1.0, t);
            let mut d = d.max(-h);
            if w > 0. { d = smax(d, ow - u.abs(), 0.005) }
            // lapels stand off a little
            if w > 0. { d -= 0.004 * ss(0.50, 0.62, t) * ss(0.034, 0.010, (u.abs() - ow - 0.012).abs()) }
            (smax(d, h - len * 0.955, 0.006) * 0.85, g.mat)
        }
        // shawl over the shoulders
        15 => {
            let a = u.atan2(w);
            let nz = noise(v(a.sin() * 1.7 + 5., h * 3., a.cos() * 1.7));
            let fall = ss(0.80, 0.15, t);
            let ph = a * 9. + nz * 5. + 0.8 * (h * 14.).sin();
            let fold = (0.0020 + 0.0110 * fall) * (0.5 + 0.5 * ph.sin()).powf(0.7) + 0.0035 * fall * (a * 21. - nz * 6.).sin();
            let sag = 0.0045 * ((h + 0.35 * u * u) * 62. + nz * 4.).sin() * ss(0.35, 0.75, t) * ss(1.0, 0.85, t);
            let mut d = d0 - 0.0215 - fold - sag;
            let low = -0.03 - 0.10 * ss(0.4, -0.6, w / 0.1) + 0.016 * (a * 3. + nz * 4.).sin();
            d = smax(d, low - h, 0.006);
            if w > 0. { d = smax(d, mix(0.066, 0.036, t) + 0.006 * (h * 30.).sin() - (u + 0.012).abs(), 0.008) }
            (smax(d, h - len * 0.97, 0.010) * 0.66, g.mat)
        }
        // blouse with the sari end drawn across it, right hip to left shoulder
        16 => {
            let b = d0;
            let hu = u + 0.075 - 0.21 * (1. - ss(0.02, len * 0.95, h));
            let edge = hu.abs() - 0.082;
            let back = (u + 0.070).abs() - 0.062;
            let e = if w > -0.02 { edge } else { back };
            let ple = 0.0034 * (hu * 150.).sin();
            let sari = smax(b - 0.0085 - ple - 0.012 * ss(0.20, 0.12, h), e, 0.006).max(h - len * 0.94).max(0.090 - h + 0.010 * (hu * 60.).sin());
            let bl = smax(b, h - len * 0.88, 0.01);
            if sari < bl { (sari * 0.8, if e > -0.017 && h > 0.11 { g.mat + 1 } else { g.mat }) } else { (bl * 0.9, g.mat + 2) }
        }
        // standing sari: pleats bunched at the front
        _ => {
            let w = -w; // this axis runs down, so the cross product points backward
            let a = u.atan2(w);
            let front = ss(0.075, 0.045, (u + 0.012).abs()) * ss(0., 0.03, w);
            let saw = (0.5 - 0.5 * (((u + 0.012) / 0.0185 + 0.35 * t) * std::f32::consts::TAU).cos()).powf(0.8);
            let n = noise(v(a.sin() * 1.6 + 5., t * 1.3, a.cos() * 1.6)) * 5.;
            let soft = (0.0015 + 0.012 * t) * (a * 11. + n).sin() + 0.0035 * t * (a * 23. - n * 1.6).sin();
            let pull = 0.0035 * (1. - t).powi(3) * (h * 70. + a.sin() * 9.).sin();
            let fold = mix(soft + pull, 0.006 + 0.008 * saw * ss(0., 0.12, t), front);
            let r = mix(0.140, 0.186, t.powf(0.75)) * (rb / 0.24);
            let l = v(u, w * mix(1.30, 1.10, ss(0., 0.5, t)), 0.).len();
            let top = -h + 0.006 * (a * 5.).sin();
            let h = h + 0.010 * (a * 7. + n).sin() * t;
            (smax(smax(l - r - fold, h - len, 0.010), top, 0.018) * 0.42, g.mat)
        }
    };
    (d * sc, m)
}
/// Surface detail of a plain capsule group, within 2 cm of the plain shape.
#[inline(always)]
pub fn finish(g: &Group, mut d: f32, p: V) -> f32 {
    if d < 0.06 {
        let q = p - g.c;
        match g.disp {
            3 => { let n = noise(v(q.0 * 9. + q.1 * 6., q.1 * 7., q.2 * 9.)) * 2.2; let low = ss(0.05, -0.20, q.1); d += (0.0030 + 0.0042 * low) * ((q.1 * 40. + n * 7. + q.0.abs() * 34.).sin()) * 0.5 + 0.0050 * (noise(v(q.0 * 17., q.1 * 6.5, q.2 * 17.)) - 0.5) - 0.0015; if let Some(y) = g.cut { d = smax(d, y - p.1, 0.005) } d *= 0.85 }
            4 => { let n = noise(q * 7.) * 3.; d += 0.0042 * ((q.0 * 44. + q.2 * 48. + n * 3.).sin()) * 0.5 + 0.0022 * ((q.1 * 88. + n * 5. + q.0 * 40.).sin()) * ss(-0.12, -0.34, q.1); d *= 0.82 }
            // one lock: fine strands along it
            7 => { d += 0.0016 * (noise(v(q.0 * 300., q.1 * 45., q.2 * 300.)) - 0.5); d *= 0.88 }
            5 => { d += 0.0022 * (noise(v(q.0 * 190., q.1 * 9., q.2 * 190.)) - 0.5) + 0.0012 * ((q.1 * 70. + q.0 * 60.).sin()); d *= 0.82 }
            6 => { let n = noise(v(q.0 * 9. + q.1 * 6., q.1 * 7., q.2 * 9.)) * 4.4; d += 0.0050 * (noise(q * 15.) - 0.5) + 0.0052 * ((q.1 * 74. + n * 2.2 + q.2 * 34. + q.0 * 30.).sin()) * 0.5 - 0.0010; d *= 0.85 }
            // torn wet cloth
            8 => { let n = noise(v(q.0 * 9., q.1 * 3.5, q.2 * 9.)) * 9.; let x = q.dot(g.side); let z = q.dot(v(-g.side.2, 0., g.side.0));
                let low = ss(0.15, -0.35, q.1);
                d += (0.004 + 0.009 * low) * (0.5 - 0.5 * (x * 62. + z * 40. + n).sin()).powi(2) - 0.003;
                d += 0.0040 * ((q.1 * 58. + x * 30. + n * 1.7).sin() * ss(0.5, 0.0, low)) + 0.0060 * (noise(v(q.0 * 26., q.1 * 9., q.2 * 26.)) - 0.5);
                if let Some(y) = g.cut { let j = 0.075 * noise(v(x * 17., z * 17., 4.)) + 0.030 * noise(v(x * 60., z * 60., 1.)); d = smax(d, y + j - p.1, 0.004) }
                d *= 0.66 }
            9 => { let x = q.dot(g.side); let n = noise(q * 5.) * 3.; d += 0.0075 * (0.5 - 0.5 * (x * 74. + n + 0.8 * (q.1 * 9.).sin()).sin()).powi(2) - 0.003 + 0.0030 * ((x * 160. + n * 2.).sin()); d *= 0.74 }
            10 => { let n = noise(v(q.0 * 9. + q.1 * 6., q.1 * 7., q.2 * 9.)) * 2.2; let low = ss(0.05, -0.20, q.1); d += (0.0020 + 0.0040 * low) * ((q.1 * 38. + n * 4. + q.0 * 14.).sin()) * 0.5 + 0.0020 * (noise(q * 40.) - 0.5); if let Some(y) = g.cut { d = smax(d, y - p.1, 0.008) } d *= 0.85 }
            11 => { d += 0.0070 * (noise(v(q.0 * 120., q.1 * 40., q.2 * 90.)) - 0.5) + 0.0045 * (noise(q * 28.) - 0.5); d *= 0.72 }
            12 => { d += 0.0014 * (q.1 * 380.).sin(); d *= 0.8 }
            // flat sole: cut level a little under the middle
            13 => { d = d.max((p.1 - g.c.1).abs() - 0.011) }
            _ => {}
        }
    }
    d
}
pub fn is_shell(g: &Group) -> bool { g.disp >= 14 }

// Naale Baa scene.rs body(), Who::Aarav. The kit supplies the animated joints.
fn aarav_clothes(o:&mut Out,q:&Person,g:&Fig) {
    let (side,up,p,ch)=(g.side,g.up,g.pelvis,g.chest);
    let cross=|pt:V,w:f32,r:f32| c(pt-side*w,pt+side*w,r,r);
    let n=ch+up*0.10;
    let mut shirt=vec![cross(p+up*0.02,0.055,0.118*0.94),cross((p+ch)*0.5,0.05,0.108*0.94),
        cross(ch,0.075,0.118*0.94),cross(ch+up*0.085,0.13,0.066),c(n,mixv(n,g.neck,0.35),0.072,0.062)];
    let (mut legs,mut skin)=(vec![],vec![]);
    for i in 0..2 {
        let (sh,el,wr,kn,ft,ff)=(g.sho[i],g.el[i],g.hands[i].pos,g.knee[i],g.feet[i],g.footf[i].norm());
        shirt.push(c(sh,mixv(sh,el,0.72),0.066,0.066));
        skin.push(c(sh,el,0.044,0.039));
        skin.push(c(el,wr,0.040,0.0255));
        legs.push(c(g.hip[i],kn,0.090,0.068));
        legs.push(c(kn,mixv(kn,ft,0.93),0.066,0.054));
        skin.push(c(mixv(kn,ft,0.8),ft,0.036,0.034));
        o.g(vec![c(ft,ft+ff*0.10-UP*0.045,0.040,0.026),c(ft-ff*0.03-UP*0.04,ft+ff*0.16-UP*0.055,0.030,0.019)],0.03,q.skin,1);
    }
    o.g(shirt,0.05,q.topm,3);
    o.g(legs,0.06,q.botm,4);
    o.g(skin,0.018,q.skin,1);
}
