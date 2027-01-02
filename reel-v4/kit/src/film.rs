//! Reads a film file and builds the scene for any frame. Every frame depends only on its number.
use crate::beast::{self, Beast, Beat, BEASTS};
use crate::face;
use crate::json::*;
use crate::mats::*;
use crate::motion::{self, act_curve, Act, ACTS, GAITS};
use crate::person::{self, *};
use crate::place::*;
use crate::solid::*;
use crate::stage::Stage;
use reelcore::{m::*, scene::*, vol::Vol};
use std::sync::Arc;

include!("props.rs");
pub enum Kind { Person(Box<Person>), Beast(Beast) }
pub struct Cast { pub name: String, pub kind: Kind }
#[derive(Clone, Debug)]
pub enum To { Nothing, Cam, Who(usize), Point(V) }
/// A way along the ground: points with times, walked at a changing pace.
#[derive(Clone)]
pub struct Path { pts: Vec<V>, len: Vec<f32>, s: Key<f32>, t0: f32, t1: f32 }
impl Path {
    fn at(&self, s: f32) -> V {
        let n = self.pts.len();
        let i = self.len.iter().position(|l| *l > s).unwrap_or(n - 1).clamp(1, n - 1);
        let u = (s - self.len[i - 1]) / (self.len[i] - self.len[i - 1]).max(1e-4);
        mixv(self.pts[i - 1], self.pts[i], u)
    }
    /// Corners are rounded off.
    fn soft(&self, s: f32) -> V { let e = 0.30f32.min(self.total() * 0.2); let c = |x: f32| self.at(x.clamp(0., self.total())); if s < 1e-4 || s > self.total() - 1e-4 { c(s) } else { let k = e * sat(s / e).min(sat((self.total() - s) / e)); (c(s - k) + c(s) * 2. + c(s + k)) * 0.25 } }
    fn dir(&self, s: f32) -> V { let t = self.total(); let (a, b) = ((s - 0.2).clamp(0., t), (s + 0.2).clamp(0., t)); (self.at(b) - self.at(a)).norm() }
    fn total(&self) -> f32 { *self.len.last().unwrap() }
    fn speed(&self) -> f32 { self.total() / (self.t1 - self.t0).max(0.1) }
    fn dist(&self, t: f32) -> f32 { self.s.at(t).clamp(0., self.total()) }
}
#[derive(Clone)]
pub struct Beat1 { t: f32, what: String, to: To, dur: f32 }
pub struct Held { label: String, blade:Option<f32>, pen:Option<Pen>, hand: usize, thing: Thing, how: u8, from: f32, till: f32 }
pub struct Actor {
    ghost: Option<crate::ghost::Ghost>,
    shed:Vec<(f32,String)>, growth:Option<Key<f32>>, ash:Option<Key<f32>>,
    stop: Option<f32>, drain: Option<Key<f32>>, amber: Option<Key<f32>>,
    tremble: [Option<Key<f32>>;2],
    smile: Option<Key<f32>>,
    say: Vec<crate::speech::Line>,
    glance: Option<Key<V>>, lids: Key<f32>, lift: Option<f32>, blow: Option<Key<V>>,
    led: Option<(Key<f32>, u8, u8)>, gripped: Option<(usize, usize, V)>,
    pub who: usize, at: Key<V>, face: To, turn: Option<Key<f32>>, path: Option<Path>, pose: Vec<Beat1>, feel: Vec<Beat1>, look: Vec<Beat1>, arm: [Vec<Beat1>; 2], talk: Vec<(f32, f32)>, cue: Option<usize>, hold: Vec<Held>, seat: Option<f32>, up: Key<f32>, scale: Key<f32>, mouth: Key<f32>, jaw: Key<f32>, show: (f32, f32), blink: bool, seed: i32, face_deg: Option<f32>, energy: f32, acts: Vec<Act>, gait: usize, still: bool, becomes: Vec<(f32, usize)>,
    moves: Vec<moves::Mv>,
}
pub struct Moving { ledger: Option<Ledger>, thing: Thing, at: Key<V>, turn: Key<V>, scale: Key<f32>, show: (f32, f32) }
pub struct PlaceDef { name: String, still: Thing, moving: Vec<Moving>, sky: Sky, fog: f32, fogc: Option<V>, fogh: f32, wet: f32, sea: f32, lights: Vec<LightDef>, wind: V, inside: bool, far: f32 }
#[derive(Clone)]
pub struct LightDef { at: Key<V>, on: Option<usize>, to: To, cone: Option<(f32, f32)>, color: V, power: Key<f32>, soft: f32, fog: f32, gobo: u8, flicker: u8 }
#[derive(Clone)]
pub struct Rig { name: usize, on: To, power: Key<f32>, side: f32, color: Option<V> }
pub struct Cam { /// degrees the camera stands above (+) or below (-) the one it frames
    angle: Option<Key<f32>>, /// something out of focus close to the lens, and which side it is on (-1 left, 1 right)
    through: Option<(u8, f32)>, from: Option<Key<V>>, at: Option<Key<V>>, at_who: To, follow: Option<usize>, fov: Key<f32>, roll: Key<f32>, shake: f32, blur: f32, focus: To, frame: usize, on: Vec<usize>, side: Key<f32>, height: Option<Key<f32>>, dist: Key<f32>, push: f32, flat: f32, focus_m: Option<Key<f32>>, aim: V, moves: Vec<Move>, rack: Vec<Beat1> }
/// One camera technique: which, how strong, from when till when, toward whom.
#[derive(Clone)]
pub struct Move { what: usize, k: f32, t: (f32, f32), to: To }
#[derive(Clone)]
pub enum Fx { Firework(Firework), Rain { k: f32 }, Snow { k: f32 }, Dust { k: f32, c: V }, Embers { k: f32, at: Option<V>, c: V }, Flies { k: f32, c: V }, Leaves { k: f32, c: V }, Fire { at: To, size: f32, on: (f32, f32) }, Smoke { at: To, size: f32, c: V, k: f32, on: (f32, f32) }, Glow { at: To, size: f32, c: V, k: Key<f32> }, Aura { who: usize, c: V, k: Key<f32> }, Lightning { t: Vec<f32> }, Flash { t: f32, c: V }, Sparks { at: To, t: f32, c: V, k: f32 }, Shake { t: f32, k: f32, dur: f32 }, Bubbles { k: f32 } }
#[path = "impact.rs"]
pub mod impact;
#[path = "moves.rs"]
pub mod moves;
#[path = "power.rs"]
pub mod power;
#[path = "charcheck.rs"]
mod charcheck;
pub struct Shot { pub cine: crate::cinema::Cinema, pub aura: Option<(usize, Key<f32>)>, pub jolt: Option<(f32, f32)>, pub flash: Option<Key<f32>>, pub shock: Option<(f32, V, V, V)>, pub print: Option<(V, V, f32, u8, u8)>, pub puff: Vec<(f32, V, V, f32)>, pub drain: (f32, u8), pub dusty: Option<(u8, V)>, pub id: String, pub f0: i32, pub f1: i32, pub place: usize, pub cam: Cam, pub actors: Vec<Actor>, extra: Thing, moving: Vec<Moving>, lights: Vec<LightDef>, rigs: Vec<Rig>, fx: Vec<Fx>, look: Look, expo: f32, fade: [(u8, f32); 2], pub ok: Vec<usize>, dim: Key<f32>, freeze: Option<f32>, twos: i32, slow: f32, lamps: f32, ext: Vec<Arc<dyn crate::ext::Extra>>, clay: Option<Key<f32>>, pub hits: Vec<impact::Impact>, fight: bool, mblur: f32, manga: u8, power: Vec<power::Power>, damage: Vec<power::Damage>, fresh: bool, rimlight: Option<RimLight> }
/// A thin light along the outline of the people in a shot, from behind them: colour, strength, side, how thin, how much the other side gets, who (empty = everyone).
#[derive(Clone)]
pub struct RimLight { col: V, k: f32, side: f32, sharp: f32, other: f32, who: Vec<usize> }
pub struct Film { pub fps: f32, pub frames: i32, pub size: (usize, usize), pub render: (usize, usize), pub cast: Vec<Cast>, pub mats: Mats, pub places: Vec<PlaceDef>, pub shots: Vec<Shot>, pub sharp: f32, cues: Vec<(String, Vec<f32>)>, pub lazy: f32, pub lean: bool, pub speed: u8, pub natural: bool, poses: Vec<(String, String, P)>, art: Option<crate::art::Art>, move_notes: Vec<(usize, String)>, pub lively: bool }

pub const LOOKS: [&str; 23] = ["manga", "manga_color", "manga_horror", "manga_action", "manga_comedy", "manga_drama", "cold_cinema", "painted_comic", "warm_miniature", "film", "horror", "bright", "anime", "clay", "neon", "pastel", "noir", "sepia", "paper", "dream", "documentary", "vhs", "epic"];
fn look(name: &str) -> Look {
    let d = Look::default();
    match name {
        "horror" => Look { sat: 0.92, vig: 0.30, grain: 0.034, ..d },
        "bright" => Look { tone: 0.35, corner: 0.25, grain: 0.006, bloom: 0.35, shadow_tint: v(0., 0., 0.004), gain: v(1.03, 1.01, 0.98), sat: 1.10, ..d },
        "anime" => Look { tone: 0.25, corner: 0.15, grain: 0., bloom: 0.8, shadow_tint: v(0., 0., 0.012), gain: v(1.02, 1., 1.02), sat: 1.18, toon: 1., line: 1.6, ..d },
        "clay" => Look { tone: 0.55, corner: 0.45, grain: 0.010, bloom: 0.5, gain: v(1.04, 1., 0.95), sat: 1.04, ..d },
        "neon" => Look { sat: 1.22, bloom: 1.9, corner: 0.9, grain: 0.022, shadow_tint: v(0.006, -0.002, 0.016), ..d },
        "pastel" => Look { tone: 0.2, corner: 0.1, grain: 0.004, bloom: 0.6, gain: v(1.05, 1.03, 1.02), sat: 0.82, contrast: 0.86, ..d },
        "noir" => Look { sat: 0., contrast: 1.18, vig: 0.25, grain: 0.045, shadow_tint: v(0., 0., 0.), ..d },
        "sepia" => Look { sat: 0.25, gain: v(1.12, 1., 0.80), vig: 0.25, grain: 0.045, contrast: 0.95, shadow_tint: v(0.012, 0.005, -0.004), ..d },
        "paper" => Look { tone: 0., corner: 0., grain: 0.010, bloom: 0., sat: 1., toon: 0.85, shadow_tint: v(0., 0., 0.), gain: v(1., 1., 1.), ..d },
        "dream" => Look { bloom: 2.4, sat: 0.95, edge_blur: 0.8, corner: 0.5, grain: 0.012, gain: v(1.04, 1.01, 1.03), ..d },
        "documentary" => Look { tone: 0.8, corner: 0.5, grain: 0.016, bloom: 0.5, shadow_tint: v(-0.002, 0.001, 0.004), sat: 0.98, ..d },
        "vhs" => Look { sat: 0.72, contrast: 0.90, vig: 0.15, grain: 0.085, shadow_tint: v(0.004, 0.010, 0.008), bloom: 1.5, ..d },
        "epic" => Look { sat: 1.05, contrast: 1.08, vig: 0.18, bloom: 1.25, grain: 0.018, shadow_tint: v(-0.008, 0.002, 0.014), gain: v(1.06, 1., 0.97), ..d },
        // the three named looks: see art.rs for what else they change
        // manga.rs redraws the picture afterwards: here only a flat, evenly lit base for it
        "manga" => Look { tone: 0.30, corner: 0., vig: 0., grain: 0., bloom: 0., sat: 0.6, contrast: 1.0, toon: 0.35, line: 0., shadow_tint: v(0., 0., 0.), gain: v(1., 1., 1.), ..d },
        "manga_horror" => Look { tone: 0.55, corner: 0.55, vig: 0.20, grain: 0., bloom: 0.2, sat: 0.9, contrast: 1.12, toon: 0.35, line: 0., shadow_tint: v(-0.004, 0.002, 0.004), gain: v(0.98, 1.01, 0.98), ..d },
        "manga_action" => Look { tone: 0.35, corner: 0.15, vig: 0., grain: 0., bloom: 0.5, sat: 1.35, contrast: 1.08, toon: 0.40, line: 0., shadow_tint: v(-0.006, -0.002, 0.018), gain: v(1.05, 1., 0.98), ..d },
        "manga_comedy" => Look { tone: 0.20, corner: 0., vig: 0., grain: 0., bloom: 0.5, sat: 1.12, contrast: 0.92, toon: 0.35, line: 0., shadow_tint: v(0.006, 0., 0.006), gain: v(1.05, 1.02, 1.), ..d },
        "manga_drama" => Look { tone: 0.30, corner: 0.2, vig: 0.08, grain: 0., bloom: 0.6, sat: 0.9, contrast: 0.98, toon: 0.25, line: 0., shadow_tint: v(0.006, 0., -0.002), gain: v(1.06, 1., 0.93), ..d },
        "manga_color" => Look { tone: 0.30, corner: 0., vig: 0., grain: 0., bloom: 0.3, sat: 1.15, contrast: 1.0, toon: 0.35, line: 0., shadow_tint: v(0., 0., 0.), gain: v(1.02, 1., 1.), ..d },
        "cold_cinema" => Look { sat: 0.84, contrast: 1.16, vig: 0.34, grain: 0.034, bloom: 1.1, shadow_tint: v(-0.016, -0.008, -0.004), gain: v(0.97, 1.01, 1.03), ..d },
        "painted_comic" => Look { tone: 0.25, corner: 0.15, grain: 0., bloom: 0.8, shadow_tint: v(-0.004, -0.006, 0.040), gain: v(1.02, 1., 1.02), sat: 1.25, contrast: 1.14, toon: 0.5, line: 1.6, ..d },
        "warm_miniature" => Look { tone: 0.55, corner: 0.6, vig: 0.18, grain: 0.008, bloom: 0.8, gain: v(1.10, 1.0, 0.86), sat: 1.14, contrast: 1.04, ..d },
        _ => d,
    }
}
pub const RIGS: [&str; 8] = ["soft", "horror", "side", "under", "rim", "back", "hero", "flat"];
pub const FRAMES: [&str; 11] = ["face", "eyes", "close", "medium", "waist", "full", "wide", "far", "top", "over", "pov"];
pub const MOVES: [&str; 24] = ["dolly_in", "dolly_out", "truck_left", "truck_right", "crane_up", "crane_down", "orbit_left", "orbit_right", "pan_left", "pan_right", "tilt_up", "tilt_down", "zoom_in", "zoom_out", "snap_zoom", "dolly_zoom", "whip_pan", "dutch", "handheld", "reveal_left", "reveal_right", "follow", "impact", "creep_in"];
pub const ARMS: [&str; 27] = ["shoulder", "back", "embrace", "hand", "head", "thumbs_up", "rest", "wave", "point", "reach", "fist", "open", "hip", "chin", "chest", "ear", "raise", "eyes", "give", "stop", "count1", "count2", "count3", "palm", "clasp", "shush", "jab"];
/// Warnings a shot may declare as meant, and the words that mark them.
pub const OKS: [&str; 9] = ["covered", "noface", "held", "slide", "cut", "caption", "inside", "dark", "camera"];
const OK_WORDS: [&[&str]; 9] = [&["covers a face"], &["nobody's face"], &["holds one pose", "nobody does anything", "without a camera move"], &["foot slides", "looks like sliding"], &["cut off"], &[], &["inside each other", "head is inside", "stands inside", "sits on nothing", "cannot reach", "goes through", "pass through", "arms are crossed"], &["too dark", "blown out"], &[]];
pub const FXS: [&str; 16] = ["firework", "rain", "snow", "dust", "embers", "fireflies", "leaves", "fire", "smoke", "glow", "aura", "lightning", "flash", "sparks", "shake", "bubbles"];

struct Names<'a> { cast: &'a [Cast], poses: &'a [(String, String, P)] }
impl Names<'_> {
    fn who(&self, n: &N) -> usize { let all: Vec<&str> = self.cast.iter().map(|c| c.name.as_str()).collect(); n.pick(n.str(), &all) }
    fn to(&self, n: &N) -> To { match n.j { J::Null => To::Nothing, J::Str(s) if s == "cam" => To::Cam, J::Str(s) if s == "none" => To::Nothing, J::Str(_) => To::Who(self.who(n)), _ => To::Point(n.v3()) } }
}
/// `"sit"` or `[[0, "stand"], [1.2, "sit"], [3, "look", "dog"], [4, "sit", 1.5]]`: time, what, and optionally at whom or how long it takes.
fn beats(n: &N, k: &str, first: &str, all: &[&str], nm: &Names) -> Vec<Beat1> {
    let q = n.get(k);
    if q.none() { return vec![Beat1 { t: -99., what: first.into(), to: To::Nothing, dur: 0. }] }
    if let J::Str(s) = q.j { if !all.is_empty() { q.pick(s, all); return vec![Beat1 { t: -99., what: s.clone(), to: To::Nothing, dur: 0. }] } return vec![Beat1 { t: -99., what: String::new(), to: nm.to(&q), dur: 0. }] }
    let l = q.items();
    if all.is_empty() && l.iter().all(|x| matches!(x.j, J::Num(_))) { return vec![Beat1 { t: -99., what: String::new(), to: nm.to(&q), dur: 0. }] }
    let mut o: Vec<Beat1> = vec![];
    for x in l {
        let a = x.items();
        if a.len() < 2 { x.bad("write [time, what] here") }
        let mut b = Beat1 { t: a[0].num(), what: String::new(), to: To::Nothing, dur: -1. };
        if all.is_empty() { b.to = nm.to(&a[1]) } else { a[1].pick(a[1].str(), all); b.what = a[1].str().into() }
        for y in &a[2..] { if let J::Num(z) = y.j { b.dur = *z as f32 } else { b.to = nm.to(y) } }
        if let Some(p) = o.last() { if b.t <= p.t { x.bad("times must go up") } }
        o.push(b);
    }
    o
}
/// The entry in force at `t`, the one before it, and how far the change has come.
fn now_u<'a>(l: &'a [Beat1], t: f32, dur: f32) -> (&'a Beat1, &'a Beat1, f32) {
    let i = l.iter().rposition(|b| b.t <= t).unwrap_or(0);
    let b = &l[i];
    if i == 0 { return (b, b, 1.) }
    let mut d = if b.dur >= 0. { b.dur } else { dur };
    if let Some(n) = l.get(i + 1) { d = d.min(n.t - b.t) }
    (&l[i - 1], b, if d <= 0. { 1. } else { sat((t - b.t) / d) })
}
fn now<'a>(l: &'a [Beat1], t: f32, dur: f32) -> (&'a Beat1, &'a Beat1, f32) { let (a, b, k) = now_u(l, t, dur); (a, b, k * k * (3. - 2. * k)) }
fn span(n: &N) -> (f32, f32) { let a = n.nums(); if a.len() == 2 { (a[0], a[1]) } else { n.bad("write [from, till] in seconds") } }

fn person(n: &N, ms: &mut Mats, natural: bool, build: &crate::art::Build) -> Person {
    let model=if n.has("model") { n.get("model").pick(n.get("model").str(), &["dada_part1","aarav_part1"])+1 } else { 0 };
    let (part1,aarav)=(model==1,model==2);
    n.only(&["eye_light","hand_long","hand_thin","model", "kind", "age", "sex", "height", "build", "skin", "hair", "loose", "feet_full", "white_thumb", "beard_full", "brow_bushy", "hair_rough", "beard", "moustache", "glasses", "top", "bottom", "shoes", "wear", "eyes", "face", "arms", "legs", "neck", "head", "fingers", "claws", "rot", "fangs", "nose", "wrinkles", "gaunt", "glow_eyes", "lips", "style", "animal", "bite", "costume"]);
    // proportions beyond these no longer read as a body (hands through hips, a head wider than the shoulders)
    for (k, lo, hi) in [("build", -1., 1.5), ("arms", 0.7, 1.5), ("legs", 0.7, 1.4), ("neck", 0.5, 2.), ("head", 0.6, 1.8), ("fingers", 0.7, 2.)] { if n.has(k) { let x = n.f(k, 1.); if !(lo..=hi).contains(&x) { n.get(k).bad(&format!("{x} would not look like a body: keep \"{k}\" between {lo} and {hi}")) } } }
    let age = n.f("age", 28.);
    let man = match n.s("sex", "f") { "m" | "man" | "boy" | "male" => 1f32, "f" | "woman" | "girl" | "female" => 0., _ => n.get("sex").bad("use \"m\" or \"f\"") };
    let grown = mix(1.60, 1.74, man);
    let h = n.f("height", if age < 18. { mix(0.80, grown, ss(1.5, 17.5, age).powf(0.85)).min(grown) } else { grown - 0.10 * ss(60., 85., age) });
    if !(0.4..=4.).contains(&h) { n.get("height").bad("height is in metres, 0.4 to 4") }
    let tones = [("fair", "#dba983"), ("light", "#c88f68"), ("wheat", "#b47c54"), ("brown", "#935f3e"), ("dark", "#6a4029"), ("deep", "#472a1c"), ("grey", "#6f7a74"), ("green", "#66804f"), ("blue", "#5b7f9e"), ("white", "#cfd3d1"), ("red", "#8e2f28")];
    let skin = { let q = n.get("skin"); if q.none() { hex("#a86f4a").unwrap() } else { match tones.iter().find(|t| t.0 == q.str()) { Some(t) => hex(t.1).unwrap(), None => hex(q.str()).unwrap_or_else(|| q.bad(&format!("use \"#rrggbb\" or one of: {}", tones.map(|t| t.0).join(", ")))) } } };
    let old = ss(48., 74., age);
    let (hs, hc) = { let q = n.get("hair"); let dflt = if man > 0.5 { "short" } else { "bun" }; if q.is_obj() { q.only(&["style", "color", "length", "count", "curl", "thick", "part", "fringe", "lift"]); let z = q.get("color"); (q.s("style", dflt), if z.none() { None } else { Some(color(&z)) }) } else if q.none() { (dflt, None) } else { let mut w = q.str().split_whitespace(); let s = w.next().unwrap_or(dflt); (s, w.next().map(|c| color_word(c).unwrap_or_else(|| q.bad("write the hair as \"style colour\", like \"long black\"")))) } };
    let q = n.get("hair");
    let hair = face::hairdo(q.pick(hs, &face::DOS));
    let mut locks = face::Locks::default();
    if q.is_obj() {
        for (k, lo, hi) in [("length", 0.02f32, 0.7f32), ("count", 12., 160.), ("curl", 0., 1.), ("thick", 0.3, 2.5), ("part", -1., 1.), ("fringe", 0., 1.), ("lift", 0., 1.)] {
            if !q.has(k) { continue }
            if hair != face::Do::Locks { q.get(k).bad(&format!("\"{k}\" only shapes \"locks\" hair: set \"style\": \"locks\"")) }
            let x = q.f(k, 0.);
            if !(lo..=hi).contains(&x) { q.get(k).bad(&format!("keep \"{k}\" between {lo} and {hi}")) }
            match k { "length" => locks.length = x, "count" => locks.count = x as u32, "curl" => locks.curl = x, "thick" => locks.thick = x, "part" => locks.part = x, "fringe" => locks.fringe = x, _ => locks.lift = x }
        }
    }
    let hairc = hc.unwrap_or(mixv(v(0.016, 0.012, 0.010), v(0.46, 0.45, 0.43), ss(46., 68., age)));
    let toy = if n.has("animal") { 2 + n.get("animal").pick(n.s("animal", ""), &crate::toy::ANIMALS) as u8 } else { let q = n.get("style"); if q.none() { 0 } else { q.pick(q.str(), &["normal", "toy"]) as u8 } };
    let animal = toy >= 2;
    let bite = { let q = n.get("bite"); if q.none() { 0 } else { q.pick(q.str(), &crate::toy::BITES) as u8 } };
    // toy figures and animals have their own build; a named look leaves them alone
    let lk = if toy == 0 { *build } else { crate::art::PLAIN_BUILD };
    let mut shape = face::shape(age, man);
    let fc = n.get("face");
    fc.only(&["eyes", "jaw", "mouth", "cheeks", "ears", "wide", "long", "teeth", "pupil", "forehead", "brow", "brows", "brow_height", "brow_tilt", "eye_gap", "eye_tilt", "lids", "nose_width", "nose_length", "nose_tip", "nose_bridge", "cheekbones", "chin", "chin_out", "lips", "ear_out", "lines"]);
    // how far each may go before it stops reading as a face
    let fv = |k: &str, d: f32, lo: f32, hi: f32| { let x = fc.f(k, d); if !(lo..=hi).contains(&x) { fc.get(k).bad(&format!("{x} would not look like a face: keep \"{k}\" between {lo} and {hi}")) } x };
    let lines = { let q = fc.get("lines"); match q.j { J::Null => if age >= 18. { lk.lines } else { [0.; 4] }, J::Num(x) => [(*x as f32).clamp(0., 2.); 4], _ => { q.only(&["forehead", "frown", "eyes", "mouth"]); ["forehead", "frown", "eyes", "mouth"].map(|k| q.f(k, 0.).clamp(0., 2.)) } } };
    let more = face::More { brow_tilt: fv("brow_tilt", 0., -1., 1.), lids: fv("lids", 0., 0., 1.), eye_tilt: fv("eye_tilt", 0., -1., 1.), cheekbones: fv("cheekbones", 0., 0., 1.5), chin: fv("chin", lk.chin, 0.4, 2.) - 1., chin_out: fv("chin_out", 0., -1., 1.), bridge: fv("nose_bridge", 0., -1., 1.), ear_out: fv("ear_out", 0., 0., 1.), lines };
    let e = fc.f("eyes", lk.eyes);
    for r in [11, 12] { let z = shape[r]; shape[r] = v(z.0 * e, if r == 11 { z.1 * e } else { z.1 }, z.2 * e) }
    shape[17].2 *= e;
    shape[3] = shape[3] * v(fc.f("jaw", 1.) * fc.f("wide", 1.), fc.f("long", 1.), 1.);
    // a drawn look narrows the lower face
    if lk.jaw != 1. { let up = 0.5 + 0.5 * lk.jaw; shape[2].1 *= up; shape[3].1 *= up; shape[3].0 *= lk.jaw; shape[4].0 *= 0.5 + 0.5 * lk.jaw; shape[5].0 *= 0.4 + 0.6 * lk.jaw }
    shape[2].1 *= fc.f("long", 1.);
    shape[1].0 *= fc.f("wide", 1.);
    shape[15].0 *= fc.f("wide", 1.);
    shape[4].0 *= fc.f("wide", 1.);
    shape[13].2 *= fc.f("mouth", 1.);
    shape[5] = shape[5] * fc.f("cheeks", 1.);
    shape[16].0 *= fc.f("ears", lk.ears);
    if fc.has("forehead") { let k = fv("forehead", 1., 0.88, 1.15); shape[1].1 *= k; shape[0].1 += (k - 1.) * 0.030 }
    // the ridge of bone over the eyes
    if fc.has("brow") { shape[9].2 = (shape[9].2 + (fv("brow", 1., 0., 2.) - 1.) * 0.0068).max(0.) }
    if fc.has("brows") || lk.brows != 1. { shape[16].2 *= fv("brows", lk.brows, 0.2, 3.) }
    if fc.has("brow_height") { shape[16].1 += 0.0065 * fv("brow_height", 0., -1., 1.) }
    if fc.has("eye_gap") { shape[10].0 *= fv("eye_gap", 1., 0.86, 1.16) }
    if fc.has("nose_width") || lk.nose_width != 1. { let k = fv("nose_width", lk.nose_width, 0.6, 1.8); shape[8].0 *= k; shape[9].0 *= k.sqrt(); shape[7].2 *= 1. + (k - 1.) * 0.55 }
    if fc.has("nose_length") || lk.nose_length != 1. { let k = (fv("nose_length", lk.nose_length, 0.7, 1.4) - 1.) * 0.022; shape[7].0 -= k; shape[8].1 -= k * 0.85 }
    if fc.has("nose_tip") { let k = fv("nose_tip", 0., -1., 1.) * 0.0070; shape[7].0 += k; shape[8].1 += k * 0.4 }
    // a hollow bridge; a hooked one is added in `face`
    if more.bridge < 0. { shape[6].1 += 0.008 * more.bridge }
    if fc.has("lips") { let k = fv("lips", 1., 0.35, 2.); shape[14].0 *= k; shape[14].1 *= k }
    // adults: brows that read at a distance and eyes a little larger
    if natural && age >= 13. { let k = ss(13., 20., age); shape[16].2 *= 1. + 0.55 * k; let e = 1. + 0.05 * k; for r in [11, 12] { let z = shape[r]; shape[r] = v(z.0 * e, if r == 11 { z.1 * e } else { z.1 }, z.2 * e) } shape[17].2 *= e; }
    if toy != 0 { shape = crate::toy::shape(shape, toy) }
    let rot = n.f("rot", 0.);
    let glow = n.get("glow_eyes");
    let iris = { let q = n.get("eyes"); if !glow.none() { color(&glow) } else if q.none() { v(0.085, 0.040, 0.018) } else { color(&q) } };
    let skin = { let l = skin.dot(v(0.3, 0.6, 0.1)); mixv(skin, v(l, l, l), 0.24) };
    let skin = if animal && !n.has("skin") { hex(["#e6e1d6", "#8c5a33", "#e4e1de"][(toy - 2) as usize]).unwrap() } else { skin };
    let iris = if animal && !n.has("eyes") && glow.none() { hex(["#8a5a06", "#1c0f08", "#3a0d12"][(toy - 2) as usize]).unwrap() } else { iris };
    let hair = if animal { face::Do::Bald } else { hair };
    let hairc = if animal { v(0.035, 0.022, 0.014) } else { hairc };
    let acc = match toy { 2 => [v(0.50, 0.012, 0.02), v(0.82, 0.42, 0.015)], 3 => [v(0.62, 0.42, 0.24), v(0.25, 0.42, 0.12)], 4 => [v(0.78, 0.30, 0.34), v(0.25, 0.42, 0.12)], _ => [v(0.80, 0.14, 0.30), v(0.10, 0.28, 0.06)] };
    let lipc = { let q = n.get("lips"); if q.none() { v(skin.0 * mix(0.74, 0.62, man), skin.1 * mix(0.30, 0.38, man), skin.2 * mix(0.36, 0.42, man)) } else { color(&q) } };
    if part1 || aarav {
        shape = face::shape(75., 1.);
        shape[12].0 = 0.0095;
        shape[13] = v(-0.059, 0.086, 0.020);
    }
    let d = face::Def { aarav, part1, s: shape, wrinkle: n.f("wrinkles", old), gaunt: n.f("gaunt", 0.), hair, beard_full: n.f("beard_full", 0.).clamp(0., 1.), brow_bushy: n.f("brow_bushy", 0.).clamp(0., 1.), hair_rough: n.f("hair_rough", 0.).clamp(0., 1.), beard: n.f("beard", 0.), tache: n.f("moustache", 0.), glasses: n.b("glasses", false), fangs: n.f("fangs", 0.), skin, hairc, iris, white: if rot > 0. { v(0.40, 0.42, 0.38) } else { mixv(v(0.52, 0.50, 0.475), v(0.47, 0.43, 0.375), old) }, glow: if glow.none() { 0. } else { 5. }, lip: lipc, rot, nose: n.f("nose", 1.), old, teeth:fc.f("teeth", 1.) as u8, pupil: fc.f("pupil", 1.), natural, toy, bite, acc, gear: vec![], eye_light: n.f("eye_light", 0.).clamp(0., 3.), more, locks };

    let sk = if aarav { ms.add(ms.aarav("skin")) } else if part1 { ms.add(ms.dada("skin")) } else { let mut q = ms.def(if rot > 0. { "wet" } else if animal { "fur" } else { "skin" }, Some(skin), if rot > 0. { Some(skin * 0.4) } else { None }); if rot > 0. { q.sss = 0.3; q.ro = 0.6 } ms.add(q) };
    let nail = { let mut q = ms.def("plain", Some(if rot > 0. { skin * 0.35 } else { v((skin.0 * 1.25).min(0.8), skin.1 * 1.08, skin.2 * 1.10) }), None); q.ro = 0.28; q.sp = 0.045; q.sss = 0.4; ms.add(q) };
    let hm = { let mut q = ms.def("hair", Some(hairc), None); if rot > 0. { q.ro = 0.42; q.sp = 0.015; } ms.add(q) };
    let part = |n: &N, k: &str, dk: &str, dc: &str| -> (String, Vec<String>) { let q = n.get(k); if q.none() { (dk.into(), vec![dc.into()]) } else { let mut w = q.str().split_whitespace(); (w.next().unwrap_or(dk).into(), w.map(|x| x.to_string()).collect()) } };
    let cloth = |ms: &mut Mats, q: &N, kind: &str, w: &[String], i: usize, d: &str| -> Def { let c_ = w.get(i).cloned().unwrap_or(d.into()); if let Some(m) = w.get(i).and_then(|x| ms.names.iter().find(|q| q.0 == *x)) { return ms.d[m.1 as usize].clone() } let kd = w.iter().find(|x| KINDS.contains(&x.as_str())).cloned(); let c2 = color_word(&c_).or_else(|| if KINDS.contains(&c_.as_str()) { w.iter().find_map(|x| color_word(x)).or(color_word(d)) } else { None }).unwrap_or_else(|| q.bad(&format!("\"{c_}\" is no colour. Write it as \"shirt blue\" or \"suit charcoal white\""))); ms.def(kd.as_deref().unwrap_or(kind), Some(c2), None) };
    let (tn, tw) = part(n, "top", if man > 0.5 { "shirt" } else { "kurta" }, if man > 0.5 { "blue" } else { "teal" });
    let q = n.get("top");
    let tp = person::top(q.pick(&tn, &TOPS));
    let kd = match tp { Top::Sweater | Top::Hoodie if toy != 0 => "cable", Top::Sweater | Top::Hoodie => "knit", Top::Armor => "metal", Top::Bodysuit => "leather", Top::Sari => "silk", Top::Jacket => "leather", Top::Rags => "wet", _ => "cloth" };
    // tops with trims need their colours side by side: main, border, under
    let a = cloth(ms, &q, kd, &tw, 0, "cream");
    let topm = ms.fresh(if aarav { ms.aarav("shirt") } else if part1 { ms.dada("shirt") } else { a });
    let trim = cloth(ms, &q, kd, &tw, 1, if tp == Top::Sari { "maroon" } else { "white" });
    let trimm = ms.fresh(trim);
    let und = cloth(ms, &q, "cloth", &tw, if tp == Top::Sari { 2 } else { 1 }, if tp == Top::Sari { "brown" } else if tp == Top::Hoodie { "ivory" } else if tp == Top::Armor { "silver" } else { "white" });
    let und = { let mut u = und; if tp == Top::Armor { u.kind = ms.def("metal", None, None).kind; u.ro = 0.25; u.sp = 0.6; u.sss = 0. } u };
    let under = ms.fresh(und);
    if tp == Top::Armor { let mut g = ms.def("glow", tw.get(2).and_then(|c| color_word(c)).or(color_word("cyan")), None); g.glow = 5.; ms.fresh(g); }
    let _ = trimm;
    let (bn, bw) = part(n, "bottom", if tp == Top::Kurta { "loose" } else { "trousers" }, if man > 0.5 { "charcoal" } else { "cream" });
    let q = n.get("bottom");
    let bottom = person::bottom(q.pick(&bn, &BOTTOMS));
    let bd = cloth(ms, &q, "cloth", &bw, 0, "charcoal");
    let botm = ms.add(if aarav { ms.aarav("pants") } else if part1 { ms.dada("lungi") } else { bd });
    let (sn, sw) = part(n, "shoes", if tp == Top::Sari || tp == Top::Kurta { "sandals" } else { "shoes" }, "brown");
    let q = n.get("shoes");
    let shoe = person::shoe(q.pick(&sn, &SHOES));
    let sd = cloth(ms, &q, "leather", &sw, 0, "brown");
    let shoem = ms.add(sd);
    let sole = ms.quick("plain", "#1c1814");
    let mut extra = vec![];
    for q in n.get("wear").items() {
        let mut w = q.str().split_whitespace();
        let e = w.next().unwrap_or("");
        let i = q.pick(e, &EXTRAS);
        let w: Vec<String> = w.map(|x| x.to_string()).collect();
        let (kd, dc) = match e { "shawl" | "scarf" if toy != 0 => ("cable", "maroon"), "shawl" | "scarf" => ("knit", "maroon"), "helmet" | "pauldrons" => ("metal", "#3b424e"), "crown" => ("metal", "gold"), "horns" => ("bark", "#3a2c22"), "belt" => ("leather", "brown"), "tie" => ("silk", "maroon"), "ribbon" => ("silk", "#c4141c"), _ => ("cloth", "maroon") };
        let d = cloth(ms, &q, kd, &w, 0, dc);
        let m = ms.fresh(d);
        let g = if e == "placket" { ms.def("plain", color_word("#17130f"), None) } else { ms.def("metal", color_word("gold"), None) };
        ms.fresh(g);
        extra.push((i, m));
    }
    let chalk = if n.b("white_thumb", false) {
        Some([0.35, 0.70, 1.].map(|t| ms.add(ms.def("plain", Some(mixv(skin, v(0.92,0.89,0.82), t)), None))))
    } else { None };
    // a hen stands on thin yellow legs
    let shoem = if toy == 2 && !n.has("shoes") { let mut d = ms.def("leather", color_word("#e0a020"), None); d.ro = 0.4; ms.add(d) } else { shoem };
    let shoe = if animal && !n.has("shoes") { Shoe::Bare } else { shoe };
    let t = toy != 0;
    let mut who = Person { growth:1., hand_long:n.f("hand_long",1.),hand_thin:n.f("hand_thin",1.),part1, chalk, feet_full: n.f("feet_full", 0.).clamp(0., 1.), loose: n.f("loose", 0.).clamp(0., 1.), costume: None, h, age, man, build: n.f("build", 0.) + if toy == 2 { 0.75 } else if t { 0.45 } else { 0. }, face: Arc::new(d), skin: sk, nail, hair: hm, top: tp, topm, under, bottom, botm, shoe, shoem, sole, extra, arms: n.f("arms", if toy == 2 { 0.74 } else if t { 0.90 } else { 1. }), legs: n.f("legs", if toy == 2 { 0.56 } else if t { 0.63 } else { lk.legs }), neck: n.f("neck", if t { 0.72 } else { lk.neck }), head: n.f("head", if t { 1.76 } else { lk.head }), fingers: n.f("fingers", if t { 1.45 } else if man > 0.5 { 1.05 * lk.fingers } else { 1.08 * lk.fingers }), claws: n.b("claws", false) };
    if n.has("costume") {
        let c = crate::costume::read(&n.get("costume"), ms, &who);
        if !c.gear.is_empty() {
            if who.face.toy != 0 { n.get("costume").bad("helmets and masks don't fit toy or animal heads") }
            let d = Arc::make_mut(&mut who.face);
            d.gear = c.gear.clone();
            // a closed shell holds all the hair
            if c.gear.iter().any(|g| g.kind != crate::headgear::MASK) { d.hair = face::Do::Bald }
        }
        who.costume = Some(Arc::new(c))
    }
    who
}
fn animal(n: &N, ms: &mut Mats) -> Beast {
    n.only(&["kind", "size", "fur", "belly", "eyes", "glow_eyes"]);
    let kind = BEASTS.iter().position(|b| *b == n.s("kind", "dog")).unwrap();
    let dc = ["#a8763f", "#5c5a58", "#c07a3a", "#efe6da", "#6b3f22", "#d8d0c4", "#5a5048", "#a87848", "#16171b", "#5a6b2f", "#1a1512"][kind];
    let fk = match BEASTS[kind] { "snake" => "leather", "bird" => "cloth", _ => "fur" };
    let fur = { let q = n.get("fur"); if q.none() { let d = ms.def(fk, color_word(dc), None); ms.add(d) } else { ms.read(&q, fk) } };
    let belly = { let q = n.get("belly"); if q.none() { let mut d = ms.d[fur as usize].clone(); d.a = d.a * 1.15; ms.add(d) } else { ms.read(&q, fk) } };
    let eye = { let g = n.get("glow_eyes"); if !g.none() { let mut d = ms.def("glow", Some(color(&g)), None); d.glow = 5.; ms.add(d) } else { let q = n.get("eyes"); let mut d = ms.def("plain", Some(if q.none() { v(0.012, 0.009, 0.007) } else { color(&q) }), None); d.ro = 0.05; d.sp = 0.08; ms.add(d) } };
    // hoof and nose, teeth, tongue sit side by side
    let dark = { let mut d = ms.def("plain", color_word("#1b1614"), None); d.ro = 0.35; ms.fresh(d) };
    let d = ms.def("plain", color_word("ivory"), None);
    ms.fresh(d);
    let mut d = ms.def("plain", color_word("#a8484c"), None);
    d.ro = 0.35;
    ms.fresh(d);
    Beast { kind, size: n.f("size", 1.), fur, belly, eye, dark }
}
/// Things with `repeat`, `scatter`, `parts` and `use`, put where they belong.
fn things(nm:&Names,n: &N, ms: &mut Mats, models: &[(String, N)], still: &mut Thing, moving: &mut Vec<Moving>) {
    let keys_ = thing_keys();
    let mut ks = keys_.clone();
    ks.push("show");
    for q in n.items() {
        if q.s("kind","")=="ledger" {
            moving.push(Moving{ledger:Some(Ledger::read(&q,ms,nm)),thing:Thing::default(),at:kv(&q,"at",v(0.,0.,0.)),turn:kv(&q,"rotate",v(0.,0.,0.)),scale:kf(&q,"scale",1.),show:if q.has("show"){span(&q.get("show"))}else{(-1e9,1e9)}});
            continue
        }
        q.only(&ks);
        let one = |q: &N, ms: &mut Mats| -> Thing {
            if q.has("use") || q.has("parts") {
                let l = if q.has("parts") { q.get("parts") } else { let u = q.get("use"); let names: Vec<&str> = models.iter().map(|m| m.0.as_str()).collect(); models[u.pick(u.str(), &names)].1.clone() };
                let mut t = Thing::default();
                let mut mv = vec![];
                for p in l.items() { if p.has("use") { p.get("use").bad("a model can't use another model") } p.only(&keys_); let mut a = thing(&p, ms); let tn = p.get("turn"); a.place(p.f("scale", 1.), &turned(if tn.none() { v(0., 0., 0.) } else { angles(&tn) }), p.v("at", v(0., 0., 0.))); t.add(a) }
                let _ = &mut mv as &mut Vec<Moving>;
                t
            } else { thing(q, ms) }
        };
        let mut t = one(&q, ms);
        let label = ["name", "use", "kind"].iter().find(|k| q.has(k)).map_or("box", |k| q.s(k, "box"));
        t.name_it(label.to_string());
        let at = { let a = q.get("at"); if a.none() { Key::still(v(0., 0., 0.)) } else { keys(&a, |x| x.v3()) } };
        let turn = { let a = q.get("turn"); if a.none() { Key::still(v(0., 0., 0.)) } else if matches!(a.j, J::Arr(x) if x.len() == 3 && x.iter().all(|y| matches!(y, J::Num(_)))) { Key::still(a.v3()) } else { keys(&a, angles) } };
        let scale = kf(&q, "scale", 1.);
        let show = { let s = q.get("show"); if s.none() { (-1e9, 1e9) } else { span(&s) } };
        let mut spots = vec![(v(0., 0., 0.), 0f32, 1f32)];
        let r = q.get("repeat");
        if !r.none() { let a = r.items(); if a.len() != 2 { r.bad("repeat is [how many, [x, y, z] step]") } let (k, d) = (a[0].num() as i32, a[1].v3()); spots = (0..k.clamp(1, 400)).map(|i| (d * i as f32, 0., 1.)).collect() }
        let s = q.get("scatter");
        if !s.none() {
            s.only(&["count", "area", "clear", "vary", "seed", "ring"]);
            let (k, a, cl, va, sd) = (s.f("count", 20.) as i32, s.v("area", v(20., 0., 20.)), s.f("clear", 0.), s.f("vary", 0.3), s.f("seed", 1.) as i32);
            spots.clear();
            let mut i = 0;
            let mut tries = 0;
            while i < k.min(600) && tries < 9000 { tries += 1; let h = |j| hash(tries, j, 400 + sd); let p = v((h(1) - 0.5) * a.0, 0., (h(2) - 0.5) * a.2); let l = v(p.0, 0., p.2).len(); if l < cl || s.has("ring") && l > s.f("ring", 1e9) { continue } spots.push((p, h(3) * 360., 1. + va * (h(4) * 2. - 1.))); i += 1 }
        }
        if at.moves() || turn.moves() || scale.moves() || show.0 > -1e8 { if spots.len() > 1 { q.bad("a moving or timed thing can't use repeat or scatter") } moving.push(Moving { ledger:None, thing: t, at, turn, scale, show }) } else {
            for (o, tn, k) in spots { let mut c_ = t.clone(); let a = turn.at(0.); c_.place(scale.at(0.) * k, &turned(v(a.0, a.1 + tn, a.2)), at.at(0.) + o); still.add(c_) }
        }
    }
}
/// A pose written in the film file: a built-in one with some numbers changed.
fn custom_pose(name: &str, n: &N) -> (String, String, P) {
    n.only(&["base", "pelvis", "lean", "tilt", "twist", "curve", "head", "right", "left", "feet", "knees", "heel", "lay", "lift"]);
    if POSES.contains(&name) { n.bad("this name is a built-in pose; choose another") }
    let (base, p) = pose_fields(n, "stand");
    (name.to_string(), base, p)
}
/// A pose written as a built-in one plus changes. Returns the built-in it came from.
fn pose_fields(n: &N, stance: &str) -> (String, P) {
    let base = n.s("base", stance);
    n.get("base").pick(base, &POSES);
    let mut p = person::pose(base);
    let three = |q: &N| -> [f32; 3] { let a = q.nums(); if a.len() != 3 { q.bad("three numbers") } [a[0], a[1], a[2]] };
    let within = |q: &N, x: f32, lo: f32, hi: f32| { if !(lo..=hi).contains(&x) { q.bad(&format!("{x} is more than a body can do: keep it between {lo} and {hi}")) } };
    for (k, lo, hi) in [("lean", -1.2, 1.6), ("tilt", -0.8, 0.8), ("twist", -1.2, 1.2), ("curve", -0.5, 0.8), ("lay", -1., 1.), ("lift", -0.2, 1.5)] { if n.has(k) { within(&n.get(k), n.f(k, 0.), lo, hi) } }
    for (k, lo, hi) in [("pelvis", -0.6, 1.3), ("head", -1.4, 1.4)] { if n.has(k) { let q = n.get(k); for x in q.nums() { within(&q, x, lo, hi) } } }
    for side in ["right", "left"] { let h = n.get(side); if h.has("at") { let q = h.get("at"); let a = q.nums(); if a.iter().map(|x| x * x).sum::<f32>() > 1.44 { q.bad("the hand is further away than the arm is long: keep [out, up, forward] within 1.2 arm lengths") } } if h.has("curl") { within(&h.get("curl"), h.f("curl", 0.), 0., 1.4) } if h.has("spread") { within(&h.get("spread"), h.f("spread", 0.), 0., 0.25) } }
    for k in ["feet", "knees"] { if n.has(k) { let q = n.get(k); for side in q.items() { for x in side.nums() { within(&q, x, -1.5, 1.5) } } } }
    if n.has("pelvis") { p.pelvis = three(&n.get("pelvis")) }
    if n.has("head") { p.head = three(&n.get("head")) }
    (p.lean, p.tilt, p.twist, p.curve) = (n.f("lean", p.lean), n.f("tilt", p.tilt), n.f("twist", p.twist), n.f("curve", p.curve));
    (p.lay, p.lift) = (n.f("lay", p.lay), n.f("lift", p.lift));
    for (i, side) in ["right", "left"].iter().enumerate() {
        let h = n.get(side);
        h.only(&["at", "fingers", "palm", "elbow", "curl", "spread"]);
        if h.has("at") { p.hand[i] = three(&h.get("at")) }
        if h.has("fingers") { p.hf[i] = three(&h.get("fingers")) }
        if h.has("palm") { p.hn[i] = three(&h.get("palm")) }
        if h.has("elbow") { p.pole[i] = three(&h.get("elbow")) }
        if h.has("curl") { let c = h.f("curl", 0.1); p.curl[i] = grip(c); if c > 1. { p.thumb[i] = -2. } }
        p.spread[i] = h.f("spread", p.spread[i]);
    }
    for (k, out) in [("feet", &mut p.foot), ("knees", &mut p.knee)] { let q = n.get(k); if !q.none() { let a = q.items(); if a.len() != 2 { q.bad("[right, left], three numbers each") } *out = [three(&a[0]), three(&a[1])] } }
    if n.has("heel") { let a = n.get("heel").nums(); if a.len() != 2 { n.get("heel").bad("[right, left]") } p.heel = [a[0], a[1]] }
    (base.to_string(), p)
}
/// The person an arm is reaching for, if it is a person.
fn other<'a>(all: &'a [(usize, Fig, Size)], b: &Beat1) -> Option<&'a (usize, Fig, Size)> { match b.to { To::Who(w) => all.iter().find(|x| x.0 == w), _ => None } }
fn angles(x: &N) -> V { match x.j { J::Num(a) => v(0., *a as f32, 0.), _ => x.v3() } }
fn lights(n: &N, nm: &Names) -> Vec<LightDef> {
    n.items().iter().map(|q| {
        q.only(&["at", "on", "to", "cone", "color", "power", "soft", "fog", "gobo", "flicker"]);
        let to = q.get("to");
        LightDef { at: kv(q, "at", v(0., 2.2, 1.5)), on: if q.has("on") { Some(nm.who(&q.get("on"))) } else { None }, to: nm.to(&to), cone: if q.has("cone") { let c_ = q.get("cone"); Some(match c_.j { J::Num(a) => (*a as f32 * 0.7, *a as f32), _ => { let a = c_.nums(); if a.len() != 2 { c_.bad("cone is [inner, outer] in degrees") } (a[0], a[1]) } }) } else if to.none() { None } else { Some((22., 34.)) }, color: if q.has("color") { color(&q.get("color")) } else { v(1., 0.92, 0.82) }, power: kf(q, "power", 1.), soft: q.f("soft", 14.), fog: q.f("fog", 0.), gobo: { let g = q.s("gobo", "none"); q.get("gobo").pick(g, &["none", "slats", "leaves"]) as u8 }, flicker: { let g = q.s("flicker", "none"); q.get("flicker").pick(g, &["none", "flame", "faulty"]) as u8 } }
    }).collect()
}
fn actor(n: &N, nm: &Names, ms: &mut Mats, cues: &[(String, Vec<f32>)], seed: i32) -> Actor {
    n.only(&["who", "at", "face", "turn", "walk", "pose", "feel", "look", "right", "left", "talk", "cue", "hold", "seat", "up", "scale", "mouth", "jaw", "show", "blink", "energy", "do", "gait", "still", "led", "gripped", "glance", "lids", "lift", "blow", "become", "stop", "drain", "amber", "smile","shed","finger_grow","ash","ghost"]);
    let who = nm.who(&n.get("who"));
    let person = matches!(nm.cast[who].kind, Kind::Person(_));
    let path = { let w = n.get("walk"); if w.none() { None } else {
        let mut ts = vec![];
        let mut pts = vec![];
        let mut es = vec![];
        for q in w.items() { let l = q.items(); if l.len() < 3 { q.bad("walk is a list of [time, x, z]") } let a = [l[0].num(), l[1].num(), l[2].num()]; es.push(match l.get(3) { Some(e) => ease(e), None => Ease::Flow }); if ts.last().is_some_and(|t| a[0] <= *t) { q.bad("times must go up") } ts.push(a[0]); pts.push(v(a[1], 0., a[2])) }
        if pts.len() < 2 { w.bad("walk needs at least two points") }
        let mut len = vec![0f32];
        for i in 1..pts.len() { len.push(len[i - 1] + (pts[i] - pts[i - 1]).len().max(1e-3)) }
        let s = Key { k: ts.iter().zip(&len).zip(&es).map(|((t, l), e)| (*t, *l, *e)).collect() };
        Some(Path { t0: ts[0], t1: *ts.last().unwrap(), pts, len, s })
    } };
    let own: Vec<&str> = POSES.iter().copied().chain(nm.poses.iter().map(|p| p.0.as_str())).collect();
    let all: &[&str] = if person { &own } else { &["stand", "sit", "lie", "down", "howl", "graze"] };
    let mut hold = vec![];
    for (i, side) in ["right", "left"].iter().enumerate() {
        let h = n.get("hold");
        h.only(&["right", "left"]);
        let q = h.get(side);
        if q.none() { continue }
        let j;
        let t = if let J::Str(s) = q.j { j = J::Obj(vec![("kind".into(), J::Str(s.clone()))]); N { j: &j, path: q.path.clone() } } else { q.clone() };
        let k = t.s("kind", "box");
        let custom=k=="sword" && (["len","wide","mat","chips"].iter().any(|key|t.has(key)) || t.b("broken",false));
        let (thing, how) = match k {
            "sword" if custom => (sword(&t,ms),0),
            // things made only for hands
            "pen" => (Thing::default(),0),
            "flashlight" => { let m = ms.quick("metal", "charcoal"); let mut g = ms.def("glow", color_word("#fff6dc"), None); g.glow = 9.; let g = ms.add(g); (Thing { solids: vec![Solid::new(vec![Prim::new(S::Rod(v(0., 0., 0.16), 0.016, 0.016), v(0., 0., -0.07)), Prim::new(S::Rod(v(0., 0., 0.03), 0.018, 0.027), v(0., 0., 0.09))], m), Solid::one(S::Ball(0.021), v(0., 0., 0.128), g)], lamps: vec![Lamp { p: v(0., 0., 0.16), c: v(1., 0.93, 0.78), pw: t.f("power", 9.), kind: 0, fog: 0.035, skip: 0.03, at: Some((v(0., 0., 1.), 9., 21.)), soft: 26. }], ..Default::default() }, 1) }
            "sword" => { let (m, g) = (ms.quick("metal", "silver"), ms.quick("leather", "brown")); (Thing { solids: vec![Solid::new(vec![Prim::new(S::Box(v(0.020, 0.40, 0.0035), 0.002), v(0., 0.50, 0.)), Prim::new(S::Cone(0.020, 0.001, 0.05), v(0., 0.94, 0.))], m), Solid::new(vec![Prim::new(S::Rod(v(0., 0.17, 0.), 0.014, 0.014), v(0., -0.09, 0.)), Prim::new(S::Box(v(0.075, 0.012, 0.012), 0.005), v(0., 0.095, 0.)), Prim::new(S::Ball(0.021), v(0., -0.10, 0.))], g)], ..Default::default() }, 0) }
            "staff" => { let m = ms.quick("wood", "brown"); let mut g = ms.def("glow", Some(if t.has("light") { color(&t.get("light")) } else { color_word("cyan").unwrap() }), None); g.glow = 5.; let g = ms.add(g); let c_ = ms.d[g as usize].a; (Thing { solids: vec![Solid::one(S::Rod(v(0., 1.55, 0.), 0.016, 0.022), v(0., -0.85, 0.), m), Solid::one(S::Ball(0.045), v(0., 0.76, 0.), g)], lamps: vec![Lamp { p: v(0., 0.76, 0.), c: c_, pw: t.f("power", 0.8), kind: 0, fog: 0.012, skip: 0.06, at: None, soft: 0. }], ..Default::default() }, 0) }
            "umbrella" => { let (m, w) = ({ let q = t.get("mat"); if q.none() { ms.quick("cloth", "black") } else { ms.read(&q, "cloth") } }, ms.quick("metal", "charcoal")); let mut top = Solid::one(S::Egg(v(0.58, 0.26, 0.58)), v(0., 0.66, 0.), m); top.cut = vec![Prim::new(S::Egg(v(0.572, 0.25, 0.572)), v(0., 0.652, 0.)), Prim::new(S::Box(v(2., 1., 2.), 0.), v(0., -0.30, 0.))]; (Thing { solids: vec![top, Solid::one(S::Rod(v(0., 1.05, 0.), 0.007, 0.007), v(0., -0.10, 0.), w)], ..Default::default() }, 2) }
            _ => { let mut ks = thing_keys(); ks.extend(["from", "till", "how"]); t.only(&ks); let inner = J::Obj(match t.j { J::Obj(o) => o.iter().filter(|(k, _)| !["from", "till", "how"].contains(&k.as_str())).cloned().collect(), _ => vec![] }); let how = match k { "phone" => 3, "lantern" => 4, "bowl" | "cup" | "diya" | "candle" | "gift" | "books" | "pot" => 2, _ => 0 }; (thing(&N { j: &inner, path: t.path.clone() }, ms), how) }
        };
        let how = if t.has("how") { t.get("how").pick(t.s("how", "stick"), &["stick", "ahead", "upright", "facing", "hanging"]) as u8 } else { how };
        hold.push(Held { label: k.to_string(), blade:custom.then(||if t.b("broken",false){0.12}else{t.f("len",0.89)}), pen:(k=="pen").then(||Pen::read(&t,ms)), hand: i, thing, how, from: t.f("from", -1e9), till: t.f("till", 1e9) });
    }
    let fq = n.get("face");
    let (face, deg) = match fq.j { J::Num(d) => (To::Nothing, Some(*d as f32)), J::Null => (To::Nothing, None), _ => (nm.to(&fq), None) };
    let at = { let a = n.get("at"); if a.none() { Key::still(path.as_ref().map(|p| p.pts[0]).unwrap_or(v(0., 0., 0.))) } else { if path.is_some() { a.bad("use either \"at\" or \"walk\", not both") } keys(&a, |x| x.v3()) } };
    let led = if n.has("led") { let off = ms.quick("plain", "#4a1210"); let mut d = ms.def("glow", color_word("#ff1a0a"), None); d.glow = 7.; let on = ms.add(d); Some((kf(n, "led", 0.), on, off)) } else { None };
    let gripped = if n.has("gripped") { let q = n.get("gripped"); let a = q.items(); if a.len() != 3 { q.bad("[who, foot, from]") } Some((nm.who(&a[0]), a[1].num() as usize, a[2].v3())) } else { None };
    let becomes: Vec<(f32, usize)> = n.get("become").items().iter().map(|x| { let a = x.items(); if a.len() != 2 { x.bad("write [second, \"cast name\"] here") } let w = nm.who(&a[1]); if !matches!(nm.cast[w].kind, Kind::Person(_)) || !person { x.bad("only a person can turn into another person") } (a[0].num(), w) }).collect();
    let shed=n.get("shed").items().iter().map(|x|{
        let pair=x.items();
        if pair.len()!=2 { x.bad("expected [second, costume name prefix]") }
        let prefix=pair[1].str();
        let valid=|id:usize| matches!(&nm.cast[id].kind,Kind::Person(p) if p.costume.as_ref().is_some_and(|c|c.pieces.iter().any(|b|b.name.starts_with(prefix))));
        if prefix.is_empty() || !(valid(who) || becomes.iter().any(|&(_,id)|valid(id))) {
            x.bad(&format!("unknown costume prefix {prefix:?} for this actor"))
        }
        (pair[0].num(),prefix.to_owned())
    }).collect();
    let control=|name:&str,min:f32,max:f32| n.has(name).then(||{
        let key=kf(n,name,min);
        if !person || key.k.iter().any(|(_,v,_)| !(min..=max).contains(v)) {
            n.get(name).bad(&format!("expected a person and values between {min} and {max}"))
        }
        key
    });
    Actor {
        ghost: crate::ghost::Ghost::read(n), moves: vec![], shed,growth:control("finger_grow",1.,2.4),ash:control("ash",0.,1.),
        stop: n.has("stop").then(|| n.f("stop",0.)), drain: n.has("drain").then(|| kf(n,"drain",0.)), amber: n.has("amber").then(|| kf(n,"amber",0.)),
        tremble: ["right","left"].map(|side| {
            let h=n.get(side);
            if !h.is_obj(){return None}
            h.only(&["target","tremble"]);
            Some(kf(&h,"tremble",0.))
        }),
        becomes, blow: if n.has("blow") { Some(kv(n, "blow", v(0., 0., 0.))) } else { None }, lift: if n.has("lift") { Some(n.f("lift", 0.)) } else { None }, glance: if n.has("glance") { Some(kv(n, "glance", v(0., 1., 0.))) } else { None }, lids: kf(n, "lids", 0.), led, gripped, who, at, face, face_deg: deg, turn: if n.has("turn") { Some(kf(n, "turn", 0.)) } else { None }, path, pose: beats(n, "pose", "stand", all, nm), feel: beats(n, "feel", "calm", &FEELS, nm), look: beats(n, "look", "", &[], nm), arm: ["right","left"].map(|side| {let h=n.get(side);if h.is_obj(){beats(&h,"target","rest",&ARMS,nm)}else{beats(n,side,"rest",&ARMS,nm)}}),
        say: n.get("talk").items().iter().filter_map(|x| { let a = x.items(); if a.len() == 3 { Some(crate::speech::Line::new(a[0].num(), a[1].num(), a[2].str())) } else { None } }).collect(),
        talk: n.get("talk").items().iter().map(|x| { let a = x.items(); if a.len() == 3 { (a[0].num(), a[1].num()) } else { span(x) } }).collect(), cue: if n.has("cue") { let q = n.get("cue"); let all: Vec<&str> = cues.iter().map(|c| c.0.as_str()).collect(); Some(q.pick(q.str(), &all)) } else { None }, hold,
        seat: if n.has("seat") { Some(n.f("seat", 0.45)) } else { None }, up: kf(n, "up", 0.), scale: kf(n, "scale", 1.), mouth: kf(n, "mouth", 0.), jaw: kf(n, "jaw", 0.), smile: n.has("smile").then(|| kf(n,"smile",0.)), show: if n.has("show") { span(&n.get("show")) } else { (-1e9, 1e9) }, blink: n.b("blink", true), seed, energy: if n.b("still", false) { 0.12 } else { n.f("energy", 1.) }, still: n.b("still", false), gait: { let q = n.get("gait"); if q.none() { 0 } else { q.pick(q.str(), &GAITS) } }, acts: acts(n),
    }
}
/// `"do": [[0.4, "flinch"], [1.2, "look_back", 1, 2.0, "left"]]`: second, what, how strong, how many seconds, which side.
fn acts(n: &N) -> Vec<Act> {
    let mut o = vec![];
    for x in n.get("do").items() {
        let a = x.items();
        if a.len() < 2 { x.bad("write [second, \"action\"] here") }
        let what = a[1].pick(a[1].str(), &ACTS);
        let mut z = Act { t: a[0].num(), what, dur: motion::length(what), k: 1., side: 1. };
        let mut n = 0;
        for y in &a[2..] { if let J::Num(q) = y.j { if n == 0 { z.k = *q as f32 } else { z.dur = (*q as f32).max(0.1) } n += 1 } else { z.side = [1., -1.][y.pick(y.str(), &["right", "left"])] } }
        o.push(z);
    }
    o
}
fn camera(n: &N, nm: &Names, here: &[usize]) -> Cam {
    n.only(&["from", "at", "follow", "fov", "roll", "shake", "blur", "focus", "frame", "on", "side", "height", "dist", "push", "flat", "aim", "move", "angle", "through"]);
    let through = { let q = n.get("through"); if q.none() { None } else { let w = q.str(); let (base, side) = match w.strip_suffix("_right") { Some(b) => (b, 1.), None => (w.strip_suffix("_left").unwrap_or(w), -1.) }; Some((q.pick(base, &crate::through::KINDS) as u8, side)) } };
    let at = n.get("at");
    let (atk, atw) = match at.j { J::Null => (None, To::Nothing), J::Str(_) => (None, nm.to(&at)), _ => (Some(keys(&at, |x| x.v3())), To::Nothing) };
    let on = { let q = n.get("on"); match q.j { J::Null => if here.is_empty() { vec![] } else { vec![here[0]] }, J::Str(_) => vec![nm.who(&q)], _ => q.items().iter().map(|x| nm.who(x)).collect() } };
    if !n.has("from") && on.is_empty() { n.bad("say where the camera is: \"from\": [x, y, z] and \"at\", or \"frame\" with someone in the shot") }
    for o in &on { if !here.contains(o) { n.get("on").bad(&format!("\"{}\" is not in this shot", nm.cast[*o].name)) } }
    if n.has("from") && at.none() { n.bad("\"from\" needs \"at\": a point [x, y, z] or a name") }
    let mut moves = vec![];
    let mq = n.get("move");
    let ml = match mq.j { J::Null => vec![], J::Arr(_) => mq.items(), _ => vec![mq.clone()] };
    for x in &ml {
        let (what, k, t, to) = if let J::Str(w) = x.j { (x.pick(w, &MOVES), 1., None, To::Nothing) } else {
            x.only(&["kind", "k", "t", "to"]);
            let q = x.get("t");
            (x.get("kind").pick(x.s("kind", ""), &MOVES), x.f("k", 1.), match q.j { J::Null => None, J::Num(a) => Some((*a as f32, -1.)), _ => Some(span(&q)) }, nm.to(&x.get("to")))
        };
        let quick = match MOVES[what] { "whip_pan" => 0.30, "snap_zoom" => 0.22, "impact" => 0.6, _ => -1. };
        if quick > 0. && t.is_none() { x.bad("needs \"t\": the second it happens, like {\"kind\": \"snap_zoom\", \"t\": 1.2}") }
        if MOVES[what] == "whip_pan" && matches!(to, To::Nothing) { x.bad("whip_pan needs \"to\": a name or a point") }
        let t = match t { None => (0., -1.), Some((a, b)) if b < 0. && quick > 0. => (a, a + quick), Some(x) => x };
        moves.push(Move { what, k, t, to });
    }
    let f = n.get("focus");
    let racked = matches!(f.j, J::Arr(l) if l.iter().any(|x| matches!(x, J::Arr(y) if matches!(y.get(1), Some(J::Str(_))))));
    let rack = if racked { beats(n, "focus", "", &[], nm) } else { vec![] };
    let f = if racked { n.get("nothing here") } else { f };
    let (fm, fw) = match f.j { J::Null => (None, To::Nothing), J::Str(_) => (None, nm.to(&f)), _ => (Some(keys(&f, |x| x.num())), To::Nothing) };
    Cam { angle: if n.has("angle") { Some(kf(n, "angle", 0.)) } else { None }, through, from: if n.has("from") { Some(kv(n, "from", v(0., 1., 3.))) } else { None }, at: atk, at_who: atw, follow: if n.has("follow") { Some(nm.who(&n.get("follow"))) } else { None }, fov: kf(n, "fov", 0.), roll: kf(n, "roll", 0.), shake: n.f("shake", 0.15), blur: n.f("blur", 0.25), focus: fw, focus_m: fm, frame: { let q = n.s("frame", "medium"); n.get("frame").pick(q, &FRAMES) }, on, side: kf(n, "side", 25.), height: if n.has("height") { Some(kf(n, "height", 0.)) } else { None }, dist: kf(n, "dist", 1.), push: n.f("push", 0.05), flat: n.f("flat", 0.), aim: n.v("aim", v(0., 0., 0.)), moves, rack }
}
fn effects(n: &N, nm: &Names) -> Vec<Fx> {
    n.items().iter().map(|q| {
        if q.s("kind","")=="firework" { return Fx::Firework(Firework::read(q)) }
        q.only(&["kind", "k", "color", "at", "size", "on", "who", "t", "dur"]);
        let kd = q.s("kind", "");
        q.get("kind").pick(kd, &FXS);
        let k = if matches!(kd, "glow" | "aura") { 1. } else { q.f("k", 1.) };
        let col = |d: &str| if q.has("color") { color(&q.get("color")) } else { color_word(d).unwrap() };
        let on = if q.has("on") { span(&q.get("on")) } else { (-1e9, 1e9) };
        let at = || nm.to(&q.get("at"));
        let need_t = || { if !q.has("t") { q.bad("needs \"t\": the second it happens") } q.f("t", 0.) };
        match kd {
            "rain" => Fx::Rain { k }, "snow" => Fx::Snow { k }, "dust" => Fx::Dust { k, c: col("#ffe2b8") },
            "embers" => Fx::Embers { k, at: if q.has("at") { Some(q.v("at", v(0., 0., 0.))) } else { None }, c: col("#ff7a24") },
            "fireflies" => Fx::Flies { k, c: col("#d6ff70") }, "leaves" => Fx::Leaves { k, c: col("#b8652a") }, "bubbles" => Fx::Bubbles { k },
            "fire" => Fx::Fire { at: at(), size: q.f("size", 0.8), on }, "smoke" => Fx::Smoke { at: at(), size: q.f("size", 1.2), c: col("#8d9096"), k, on },
            "glow" => Fx::Glow { at: at(), size: q.f("size", 0.4), c: col("cyan"), k: kf(q, "k", 1.) },
            "aura" => { if !q.has("who") { q.bad("needs \"who\"") } Fx::Aura { who: nm.who(&q.get("who")), c: col("#5aa8ff"), k: kf(q, "k", 1.) } }
            "lightning" => { let t = q.get("t"); Fx::Lightning { t: if matches!(t.j, J::Num(_)) { vec![t.num()] } else { t.nums() } } }
            "flash" => Fx::Flash { t: need_t(), c: col("white") }, "sparks" => Fx::Sparks { at: at(), t: need_t(), c: col("#ffb050"), k }, _ => Fx::Shake { t: need_t(), k, dur: q.f("dur", 0.5) },
        }
    }).collect()
}
const TOP_KEYS: [&str; 25] = ["lively", "poses", "people", "title", "size", "render", "fps", "length", "audio", "look", "materials", "models", "cast", "places", "shots", "captions", "titles", "cues", "sharp", "caption_style", "images", "overlay", "fast", "lean", "sound"];

impl Film {
    pub fn load(j: &J, dir: &str) -> Film {
        let r = N::root(j);
        r.only(&TOP_KEYS);
        let fps = r.f("fps", 24.);
        if !(1. ..=120.).contains(&fps) { r.get("fps").bad("1 to 120") }
        let two = |k: &str, d: (usize, usize)| { let q = r.get(k); if q.none() { d } else { let a = q.nums(); if a.len() != 2 || a.iter().any(|x| *x < 16. || *x > 7680. || *x % 2. != 0.) { q.bad("[width, height] in even pixels") } (a[0] as usize, a[1] as usize) } };
        let size = two("size", (1080, 1920));
        // two thirds of the final size, enlarged with a sharp filter
        let e = |x: usize| ((x as f32 * 2. / 3. / 8.).round() as usize * 8).max(16);
        let render = two("render", (e(size.0), e(size.1)));
        let mut ms = Mats { dir: dir.into(), ..Mats::default() };
        for (k, q) in r.get("materials").pairs() { let d = ms.full(&q, "plain"); let i = ms.add(d); ms.names.push((k.into(), i)) }
        let base = r.s("look", "film");
        r.get("look").pick(base, &LOOKS);
        // one of the three named looks also sets light, haze, set and build (art.rs)
        let art = crate::art::of(base, &mut ms);
        let build = art.map_or(crate::art::PLAIN_BUILD, |a| a.build);
        // "natural": lashes, brows, uneven skin, relaxed hands and weight on one leg. "classic": the smooth dolls of before.
        let natural = { let q = r.get("people"); if q.none() { true } else { q.pick(q.str(), &["natural", "classic"]) == 0 } };
        let mut cast = vec![];
        for (k, q) in r.get("cast").pairs() {
            let kd = q.s("kind", "person");
            let mut all = vec!["person"];
            all.extend(BEASTS);
            q.get("kind").pick(kd, &all);
            if k == "cam" || k == "none" { q.bad("that name is taken") }
            cast.push(Cast { name: k.into(), kind: if kd == "person" { Kind::Person(Box::new(person(&q, &mut ms, natural, &build))) } else { Kind::Beast(animal(&q, &mut ms)) } });
        }
        let mut cues = vec![];
        for (k, q) in r.get("cues").pairs() {
            // loudness per frame, 0..1, made by `film.py cues`
            let p = format!("{dir}/{}", q.str());
            let t = std::fs::read_to_string(&p).unwrap_or_else(|e| q.bad(&format!("{p}: {e}")));
            let j = parse(&t).unwrap_or_else(|e| q.bad(&format!("{p}: {e}")));
            cues.push((k.to_string(), N { j: &j, path: p }.nums()));
        }
        let models: Vec<(String, N)> = r.get("models").pairs().into_iter().map(|(k, q)| (k.to_string(), q)).collect();
        let poses: Vec<(String, String, P)> = r.get("poses").pairs().into_iter().map(|(k, q)| custom_pose(k, &q)).collect();
        let nm = Names { cast: &cast, poses: &poses };
        let mut places = vec![];
        for (k, q) in r.get("places").pairs() {
            q.only(&["sky", "sun", "ground", "things", "lights", "fog", "fog_color", "fog_height", "wet", "water", "wind", "inside", "exposure", "far", "ambient", "clouds", "stars"]);
            let sk = q.s("sky", "day");
            q.get("sky").pick(sk, &SKIES);
            let mut sky = place::sky(sk);
            if q.has("sun") { let s = q.get("sun"); s.only(&["from", "color", "power", "soft"]); if s.has("from") { let f = s.v("from", sky.sun); if f.1 <= 0. { s.get("from").bad("the sun must be above the ground (y over 0)") } sky.sun = f.norm() } if s.has("color") { sky.sunc = color(&s.get("color")) } sky.power = s.f("power", sky.power); sky.soft = s.f("soft", sky.soft) }
            sky.clouds = q.f("clouds", sky.clouds);
            sky.stars = q.f("stars", sky.stars);
            sky.exposure = q.f("exposure", sky.exposure);
            if q.has("ambient") { let a = q.f("ambient", 1.); sky.amb = sky.amb * a }
            let mut still = Thing::default();
            let g = q.get("ground");
            if g.none() { let c_ = if matches!(sk, "white" | "studio") { ms.quick("plain", "white") } else { ms.quick("mud", "brown") }; if !matches!(sk, "space" | "black") { still.solids.push(Solid::one(S::Ground(0., 1., 0.), v(0., 0., 0.), c_)) } } else if g.is_obj() && (g.has("hills") || g.has("mat") || g.has("y")) {
                g.only(&["mat", "hills", "hill_size", "flat", "y"]);
                let m = ms.read(&g.get("mat"), "grass");
                still.solids.push(Solid::one(S::Ground(g.f("hills", 0.), g.f("hill_size", 14.), g.f("flat", 6.)), v(0., g.f("y", 0.), 0.), m));
            } else if g.j != &J::Str("none".into()) { let m = ms.read(&g, "mud"); still.solids.push(Solid::one(S::Ground(0., 1., 0.), v(0., 0., 0.), m)) }
            let w = q.get("water");
            let mut sea = 0.;
            if !w.none() { w.only(&["y", "waves", "color"]); sea = w.f("waves", 0.5); let mut d = ms.def("water", if w.has("color") { Some(color(&w.get("color"))) } else { None }, None); d.refl = 0.9; let m = ms.add(d); still.solids.push(Solid::one(S::Sea, v(0., w.f("y", 0.05), 0.), m)) }
            let mut moving = vec![];
            things(&nm,&q.get("things"), &mut ms, &models, &mut still, &mut moving);
            let inside = q.b("inside", false);
            let haze = art.filter(|_| inside && !q.has("fog"));
            places.push(PlaceDef { name: k.into(), still, moving, fog: q.f("fog", if inside { haze.map_or(0., |a| a.haze) } else { sky.fog }), fogc: if q.has("fog_color") { Some(color(&q.get("fog_color"))) } else { haze.and_then(|a| hex(a.haze_color)) }, fogh: q.f("fog_height", sky.fogh), sky, wet: q.f("wet", 0.), sea, lights: lights(&q.get("lights"), &nm), wind: q.v("wind", v(0.25, 0., 0.05)), inside, far: q.f("far", if inside { 24. } else { 120. }) });
        }
        if places.is_empty() { places.push(PlaceDef { name: "empty".into(), still: Thing::default(), moving: vec![], sky: place::sky("black"), fog: 0., fogc: None, fogh: 0., wet: 0., sea: 0., lights: vec![], wind: v(0., 0., 0.), inside: true, far: 24. }) }
        let mut shots = vec![];
        let mut t0 = 0f32;
        for (i, q) in r.get("shots").items().iter().enumerate() {
            q.only(&["id", "len", "place", "cam", "cast", "things", "lights", "rig", "fx", "look", "exposure", "in", "out", "dim", "freeze", "twos", "speed", "lamps", "print", "puff", "drain", "dusty", "ok", "aura", "jolt", "flash", "shock", "cine", "beams", "godrays", "vfx", "streak", "ext", "clay", "impact", "moves", "mblur", "power", "fresh", "hush", "rim_light"]);
            if !q.has("len") { q.bad("needs \"len\": how many seconds the shot lasts") }
            let len = q.f("len", 1.);
            if len * fps < 1. { q.get("len").bad("shorter than one frame") }
            let pn: Vec<&str> = places.iter().map(|p: &PlaceDef| p.name.as_str()).collect();
            let place = if q.has("place") { q.get("place").pick(q.s("place", ""), &pn) } else { 0 };
            let mut actors: Vec<Actor> = q.get("cast").items().iter().enumerate().map(|(j, a)| actor(a, &nm, &mut ms, &cues, (i * 17 + j * 5) as i32)).collect();
            let here: Vec<usize> = actors.iter().map(|a| a.who).collect();
            for (a, b) in here.iter().enumerate() { if here[..a].contains(b) { q.get("cast").bad(&format!("\"{}\" is in this shot twice; make a second cast entry for a double", cast[*b].name)) } }
            let mut extra = Thing::default();
            let mut moving = vec![];
            things(&nm,&q.get("things"), &mut ms, &models, &mut extra, &mut moving);
            let coat_of = |n: &N| -> (u8, u8, u8, u8) { match &cast[nm.who(n)].kind { Kind::Person(p) => (p.topm, p.skin, p.nail, p.under), _ => n.bad("a person") } };
            let dusty = if q.has("dusty") { let d = q.get("dusty"); let a = d.items(); if a.len() != 2 { d.bad("[who, colour]") } Some((coat_of(&a[0]).0, color(&a[1]))) } else { None };
            let print = if q.has("print") { let d = q.get("print"); d.only(&["who", "at", "n", "size", "color"]); let coat = coat_of(&d.get("who")).0; let mut cd = ms.d[coat as usize].clone(); cd.a = color(&d.get("color")); cd.b = cd.a; let cm = ms.fresh(cd); Some((d.v("at", v(0., 0., 0.)), d.v("n", v(0., 0., 1.)), d.f("size", 0.8), coat, cm)) } else { None };
            let puff: Vec<(f32, V, V, f32)> = q.get("puff").items().iter().map(|d| { d.only(&["t", "at", "n", "k"]); (d.f("t", 0.), d.v("at", v(0., 0., 0.)), d.v("n", v(0., 0., 1.)), d.f("k", 1.)) }).collect();
            let drain = if q.has("drain") { let d = q.get("drain"); let a = d.items(); if a.len() != 2 { d.bad("[amount, who keeps a ribbon]") } let w = match &cast[nm.who(&a[1])].kind { Kind::Person(p) => p.extra.iter().find(|e| EXTRAS[e.0] == "ribbon").map(|e| e.1).unwrap_or(255), _ => 255 }; (a[0].num(), w) } else { (0., 255) };
            let aura = if q.has("aura") { let d = q.get("aura"); d.only(&["who", "k"]); Some((nm.who(&d.get("who")), kf(&d, "k", 1.))) } else { None };
            let jolt = if q.has("jolt") { let a = q.get("jolt").nums(); if a.len() != 2 { q.get("jolt").bad("[second, strength]") } Some((a[0], a[1])) } else { None };
            let flash = if q.has("flash") { Some(kf(q, "flash", 0.)) } else { None };
            let shock = if q.has("shock") { let d = q.get("shock"); d.only(&["t", "at", "n", "ground"]); Some((d.f("t", 0.), d.v("at", v(0., 0., 0.)), d.v("n", v(0., 0., 1.)), d.v("ground", v(0., 0., 0.)))) } else { None };
            let lk = q.get("look");
            let (ln, lo) = if lk.is_obj() { lk.only(&["base", "sat", "contrast", "vignette", "grain", "bloom", "line", "toon", "edge_blur", "invert"]); lk.get("base").pick(lk.s("base", base), &LOOKS); (lk.s("base", base), Some(lk.clone())) } else if lk.none() { (base, None) } else { lk.pick(lk.str(), &LOOKS); (lk.str(), None) };
            let mut l = look(ln);
            if let Some(o) = lo { l.sat = o.f("sat", l.sat); l.contrast = o.f("contrast", l.contrast); l.vig = o.f("vignette", l.vig); l.grain = o.f("grain", l.grain); l.bloom = o.f("bloom", l.bloom); l.line = o.f("line", l.line); l.toon = o.f("toon", l.toon); l.edge_blur = o.f("edge_blur", l.edge_blur); l.invert = o.b("invert", false) }
            let rg = q.get("rig");
            let rig1 = |x: &N| { if let J::Str(s) = x.j { return Rig { name: x.pick(s, &RIGS), on: here.first().map(|h| To::Who(*h)).unwrap_or(To::Nothing), power: Key::still(1.), side: 1., color: None } } x.only(&["name", "on", "power", "side", "color"]); let s = x.s("name", "soft"); x.get("name").pick(s, &RIGS); Rig { name: RIGS.iter().position(|r| *r == s).unwrap(), on: if x.has("on") { nm.to(&x.get("on")) } else { here.first().map(|h| To::Who(*h)).unwrap_or(To::Nothing) }, power: kf(x, "power", 1.), side: x.f("side", 1.), color: if x.has("color") { Some(color(&x.get("color"))) } else { None } } };
            let rigs = match rg.j { J::Null => vec![], J::Arr(_) => rg.items().iter().map(rig1).collect(), _ => vec![rig1(&rg)] };
            let ok: Vec<usize> = q.get("ok").items().iter().map(|x| x.pick(x.str(), &OKS)).collect();
            let fd = |k: &str| { let z = q.get(k); if z.none() { (0u8, 0f32) } else if let J::Str(s) = z.j { (z.pick(s, &["cut", "fade", "white", "red"]) as u8, 0.4) } else { let a = z.items(); if a.len() != 2 { z.bad("[\"fade\", seconds]") } (a[0].pick(a[0].str(), &["cut", "fade", "white", "red"]) as u8, a[1].num()) } };
            let c_ = q.get("cam");
            if c_.none() { q.bad("needs \"cam\"") }
            let f0 = (t0 * fps).round() as i32;
            t0 += len;
            let cine = crate::cinema::read(&q, &|n| nm.who(n), &|n| match nm.to(n) { To::Who(w) => crate::cinema::Spot::Who(w), To::Point(p) => crate::cinema::Spot::At(p), _ => n.bad("write a person's name or [x, y, z]") });
            let ext = crate::ext::read(&q.get("ext"), &mut ms, &|n| match nm.to(n) { To::Point(p) => p, To::Who(w) => actors.iter().find(|a| a.who == w).map(|a| a.path.as_ref().map(|p| p.at(1e9)).unwrap_or(a.at.at(0.))).unwrap_or(v(0., 0., 0.)), _ => n.bad("write a person's name or [x, y, z]") });
            let mut hits: Vec<impact::Impact> = q.get("impact").items().iter().map(|x| impact::read(x, &cast, &here, fps)).collect();
            hits.sort_by(|a, b| a.t.total_cmp(&b.t));
            for x in &hits { if x.t < 0. || x.t >= len { q.get("impact").bad(&format!("a hit at {} s is outside this shot of {len} s", x.t)) } }
            moves::read(q, &cast, &mut actors, fps, q.f("speed", 1.), len, &ms.dir);
            let fight = actors.iter().any(|a| !a.moves.is_empty());
            let power = power::read(&q, &nm, len);
            let fresh = q.has("fresh") && q.b("fresh", false);
            let rimlight = if q.has("rim_light") { let d = q.get("rim_light"); d.only(&["color", "k", "side", "sharp", "other", "who"]); let k = d.f("k", 1.); if !(0. ..=3.).contains(&k) { d.get("k").bad("0 to 3") } let sharp = d.f("sharp", 2.8); if !(1. ..=8.).contains(&sharp) { d.get("sharp").bad("1 (wide) to 8 (hair thin)") } Some(RimLight { col: if d.has("color") { color(&d.get("color")) } else { crate::json::color_word("#8fb8ff").unwrap() }, k, side: d.f("side", 1.), sharp, other: d.f("other", 0.25).clamp(0., 1.), who: d.get("who").items().iter().map(|x| nm.who(x)).collect() }) } else { None };
            let mut cam = camera(&c_, &nm, &here);
            if let Some(a) = art { if a.blur > 0. && !c_.has("blur") { cam.blur = a.blur; if !c_.has("focus") { if let Some(h) = here.first() { cam.focus = To::Who(*h) } } } }
            shots.push(Shot { power, damage: vec![], fresh, rimlight, manga: { let q = q.get("look"); let n = if q.is_obj() { q.s("base", base) } else if q.none() { base } else { q.str() }; crate::manga::code(n) }, fight, mblur: q.f("mblur", if fight { 1. } else { 0. }), hits, ext, clay: if q.has("clay") { Some(kf(&q, "clay", 0.)) } else { None }, cine, aura, jolt, flash, shock, ok, print, puff, drain, dusty, id: q.s("id", "").to_string(), f0, f1: ((t0 * fps).round() as i32).max(f0 + 1), place, cam, actors, extra, moving, lights: lights(&q.get("lights"), &nm), rigs, fx: effects(&q.get("fx"), &nm), look: l, expo: q.f("exposure", 1.), fade: [fd("in"), fd("out")], dim: kf(q, "dim", 1.), freeze: if q.has("freeze") { Some(q.f("freeze", 0.)) } else { None }, twos: q.f("twos", 1.).max(1.) as i32, slow: q.f("speed", 1.), lamps: q.f("lamps", 1.) });
        }
        if shots.is_empty() { r.bad("needs at least one entry in \"shots\"") }
        let frames = if r.has("length") { (r.f("length", 0.) * fps).round() as i32 } else { shots.last().unwrap().f1 };
        let last = shots.last().unwrap().f1;
        if frames > last + 1 { r.get("length").bad(&format!("the shots only add up to {:.2} s", last as f32 / fps)) }
        let mut film = Film { move_notes: vec![], fps, frames, size, render, cast, mats: ms, places, shots, sharp: r.f("sharp", 0.35), cues, lazy: r.f("fast", 0.004), lean: r.has("lean") && r.b("lean", false), speed: 0, natural, poses, art, lively: r.has("lively") && r.b("lively", false) };
        film.solve_power();
        film.solve_moves();
        film
    }
    pub fn shot_at(&self, fr: i32) -> usize { self.shots.iter().position(|s| fr >= s.f0 && fr < s.f1).unwrap_or(self.shots.len() - 1) }
    /// Where someone stands and which way they look, before poses.
    fn ground(&self, s: &Shot, a: &Actor, t: f32) -> (V, V, f32, f32) {
        let t = a.stop.map_or(t, |s| t.min(s));
        let (mut o, mut f, sp, d) = self.unpushed(s, a, t);
        if s.fight {
            f = moves::facing(&a.moves, f, t);
            o += self.apart(s, a, o, t);
        }
        if !s.damage.is_empty() { o.1 -= Film::crater_drop(s, o, t) }
        (o, f, sp, d)
    }
    /// The film's place for a body, its own actions and its moves: everything but the other bodies.
    fn unpushed(&self, s: &Shot, a: &Actor, t: f32) -> (V, V, f32, f32) {
        let t = a.stop.map_or(t, |s| t.min(s));
        let (o, f, sp, d) = self.ground0(s, a, t);
        let (x, y) = motion::shift(&a.acts, t);
        let k = match &self.cast[a.who].kind { Kind::Person(q) => q.h / 1.51, Kind::Beast(b) => beast::height(b) } * a.scale.at(t);
        let mut o = o + f * (x * k) + f.cross(UP).norm() * (y * k);
        if !a.moves.is_empty() { if let Kind::Person(q) = &self.cast[a.who].kind { o += moves::carried(&a.moves, t, q.h * a.scale.at(t)) } }
        (o, f, sp, d)
    }
    /// Two people never stand in one another: each gives half of the overlap.
    fn apart(&self, s: &Shot, a: &Actor, at: V, t: f32) -> V {
        let Kind::Person(q) = &self.cast[a.who].kind else { return v(0., 0., 0.) };
        let wide = |q: &Person, k: f32| 0.125 * q.h / 1.51 * k * (1. + 0.24 * q.build + 0.05 * q.man);
        // bodies that are down or in the air are left alone
        let loose = |b: &Actor| { let mut p = person::pose("stand"); moves::pose_in(&b.moves, &mut p, t); p.lay.abs() > 0.3 || moves::airborne(&b.moves, t) > 0.12 };
        if loose(a) { return v(0., 0., 0.) }
        let mut push = v(0., 0., 0.);
        for b in &s.actors {
            if b.who == a.who || t < b.show.0 || t >= b.show.1 || loose(b) { continue }
            let Kind::Person(p) = &self.cast[b.who].kind else { continue };
            let o = self.unpushed(s, b, t).0;
            let d = v(at.0 - o.0, 0., at.2 - o.2);
            let need = wide(q, a.scale.at(t)) + wide(p, b.scale.at(t));
            let len = d.len();
            if len < need { let dir = if len > 1e-3 { d * (1. / len) } else { v(if a.who < b.who { -1. } else { 1. }, 0., 0.) }; push += dir * ((need - len) * 0.5) }
        }
        push
    }
    fn ground0(&self, s: &Shot, a: &Actor, t: f32) -> (V, V, f32, f32) {
        let t = a.stop.map_or(t, |s| t.min(s));
        let up = UP * a.up.at(t);
        let hill = |p: V| { for q in &self.places[s.place].still.solids { if let S::Ground(h, z, f) = q.add[0].s { return q.add[0].at.1 + hills(p.0, p.2, h, z, f) } } 0. };
        if let Some(p) = &a.path {
            let d = p.dist(t);
            let o = p.soft(d);
            let sp = (p.dist(t + 0.04) - p.dist(t - 0.04)) / 0.08;
            let mut f = p.dir(d);
            // after arriving, turn to `face`
            if t > p.t1 { if let Some(g) = self.facing(s, a, o, t) { f = turn_to(f, g, ss(0., 0.6, t - p.t1)) } }
            if t < p.t0 { if let Some(g) = self.facing(s, a, o, t) { f = turn_to(g, f, ss(-0.4, 0., t - p.t0)) } }
            return (o + up + UP * hill(o), f, sp, d);
        }
        let o = a.at.at(t);
        let sp = if a.at.moves() { (a.at.at(t + 0.04) - a.at.at(t - 0.04)).len() / 0.08 } else { 0. };
        let o = if o.1 == 0. { o + UP * hill(o) } else { o };
        (o + up, self.facing(s, a, o, t).unwrap_or(v(0., 0., 1.)), sp, 0.)
    }
    fn facing(&self, s: &Shot, a: &Actor, o: V, t: f32) -> Option<V> {
        let flat = |p: V| { let d = p - o; let d = v(d.0, 0., d.2); if d.len() < 1e-3 { v(0., 0., 1.) } else { d.norm() } };
        let f = if let Some(d) = a.face_deg { Some(v(d.to_radians().sin(), 0., d.to_radians().cos())) } else { match &a.face { To::Cam => Some(flat(s.cam.from.as_ref().map(|c| c.at(t)).unwrap_or(o + v(0., 0., 5.)))), To::Who(w) => s.actors.iter().find(|b| b.who == *w).map(|b| flat(if let Some(p) = &b.path { p.at(p.dist(t)) } else { b.at.at(t) })), To::Point(p) => Some(flat(*p)), To::Nothing => None } };
        match &a.turn { Some(k) => { let r = k.at(t).to_radians(); let f = f.unwrap_or(v(0., 0., 1.)); Some(v(f.0 * r.cos() + f.2 * r.sin(), 0., -f.0 * r.sin() + f.2 * r.cos())) } None => f }
    }
    /// The built-in pose a film's own pose was made from (they behave like it).
    fn base<'a>(&'a self, name: &'a str) -> &'a str { self.poses.iter().find(|q| q.0 == name).map(|q| q.1.as_str()).unwrap_or(name) }
    /// The pose the film file asks for. Hips go first, then chest, arms, head and fingers, each a moment later.
    fn asked(&self, a: &Actor, t: f32, z: &Size) -> P {
        let get = |b: &Beat1| {
            let mut p = self.poses.iter().find(|q| q.0 == b.what).map(|q| q.2).unwrap_or_else(|| person::pose(&b.what));
            if let Some(h) = a.seat { if matches!(self.base(&b.what), "sit" | "drive") { p.pelvis[1] = (h + 0.088 * z.k) / z.ph; let leg = z.th + z.sn; for f in &mut p.foot { f[2] = (z.th * 0.95) / leg } } }
            p
        };
        let at = |t: f32, over: bool| { let (p0, p1, u) = now_u(&a.pose, t, 0.70); let k = if over && a.pose.len() > 1 { if self.lively { motion::lively_curve(u) } else { act_curve(u) } } else { u * u * (3. - 2. * u) }; let (x, y) = (get(p0), get(p1)); let mut p = P::mix(&x, &y, k);
            // getting up or down: the chest tips over the feet
            let h = (x.pelvis[1] - y.pelvis[1]).abs() * (1. - (x.lay - y.lay).abs().min(1.)); p.lean += 1.1 * h * (k.clamp(0., 1.) * std::f32::consts::PI).sin(); p };
        let mut p = at(t, false);
        if a.pose.len() > 1 {
            let late = if self.lively { 1.6 } else { 1. };
            let (c, h, f, e) = (at(t - 0.04, true), at(t - 0.07 * late, true), at(t - 0.12 * late, true), at(t - 0.09 * late, true));
            (p.lean, p.tilt, p.twist, p.curve) = (c.lean, c.tilt, c.twist, c.curve);
            (p.hand, p.pole) = (h.hand, h.pole);
            (p.hf, p.hn, p.curl, p.spread, p.thumb) = (f.hf, f.hn, f.curl, f.spread, f.thumb);
            p.head = e.head;
        }
        if self.lively && a.pose.len() > 1 {
            // a dip before a real change of place
            let (p0, p1, u) = now_u(&a.pose, t, 0.70);
            let (x, y) = (get(p0), get(p1));
            let far = (x.pelvis[1] - y.pelvis[1]).abs() * 3. + (0..2).map(|j| (0..3).map(|c| (x.hand[j][c] - y.hand[j][c]).abs()).sum::<f32>()).sum::<f32>() * 0.25 + (x.lean - y.lean).abs();
            p.pelvis[1] -= 0.045 * sat(far) * motion::hump(u, 0., 0.30) * (1. - x.lay.abs().max(y.lay.abs()).min(1.));
            // arcs: nothing goes from here to there in a straight line
            let bow = motion::hump(u, 0.16, 0.84);
            for j in 0..2 { let dv: [f32; 3] = std::array::from_fn(|c| y.hand[j][c] - x.hand[j][c]); let dist = dv.iter().map(|q| q * q).sum::<f32>().sqrt(); p.hand[j][2] += 0.24 * dist * bow; p.hand[j][0] += 0.14 * dist * bow; p.head[0] += 0.04 * sat(dist) * bow }
            p.head[0] += 0.25 * (y.head[1] - x.head[1]).abs() * bow;
        }
        p
    }
    /// What a move asks of hands and feet: lifted feet leave the ground, and a blow ends on its mark.
    #[allow(clippy::too_many_arguments)]
    fn limbs(&self, s: &Shot, a: &Actor, q: &Person, z: &Size, p: &P, o: V, f: V, t: f32, ov: &mut Over, arm: &mut [Option<(Hand, f32)>; 2]) {
        let free = Over::default();
        let g = figure(q, z, p, o, f, &free);
        if ov.feet.is_some() && a.path.is_none() {
            // Feet are planted. When a move carries the body or changes the stance, one foot steps and then the
            // other; a foot the pose lifts, or a body in the air, goes with the pose.
            let up = moves::airborne(&a.moves, t);
            let (mut ft, mut toes, mut hl) = (g.feet, g.footf, p.heel);
            for i in 0..2 {
                // where this foot stands is looked up at beats, each foot half a beat after the other
                let (every, ph) = (0.18, i as f32 * 0.09);
                let k = ((t - ph) / every).floor();
                let u = (t - ph) / every - k;
                let (x, y) = (self.footprint(s, a, ph + k * every, z, i).0, self.footprint(s, a, ph + (k + 1.) * every, z, i).0);
                let at = mixv(x, y, ss(0.10, 0.90, u));
                let far = v(y.0 - x.0, 0., y.2 - x.2).len();
                let hop = if far < 0.008 { 0. } else { (sat((u - 0.06) / 0.88) * std::f32::consts::PI).sin().max(0.).sqrt() * (far * 0.5).clamp(0.014 * z.k, 0.07 * z.k) };
                let free = ss(0.03, 0.14, p.foot[i][1]).max(ss(0.02, 0.07, up));
                let planted = v(at.0, g.feet[i].1 + hop, at.2);
                ft[i] = mixv(planted, g.feet[i], free);
                hl[i] = p.heel[i];
                toes[i] = g.footf[i];
            }
            ov.feet = Some((ft, hl, 1.));
            ov.toes = Some(toes);
        }
        if let Some((limb, point, dir, w)) = moves::marks(&a.moves, t) {
            let i = limb & 1;
            let now = figure(q, z, p, o, f, ov);
            if limb / 2 == 0 {
                let h = now.hands[i];
                let wrist = point - h.f.norm() * (0.062 * z.hand) - dir * (0.012 * z.k);
                arm[i] = Some((Hand { pos: wrist, ..h }, w));
            } else if limb / 2 == 1 {
                let ankle = point - dir * (0.060 * z.k) - UP * (0.045 * z.k);
                let (mut ft, mut hl) = ov.feet.map_or((now.feet, now.heel), |x| (x.0, x.1));
                ft[i] = mixv(now.feet[i], ankle, w);
                hl[i] *= 1. - w;
                ov.feet = Some((ft, hl, 1.));
                let mut toes = ov.toes.unwrap_or(now.footf);
                toes[i] = mixv(toes[i], (dir * 0.6 + UP * 0.6).norm(), w).norm();
                ov.toes = Some(toes);
            }
        }
        let _ = s;
    }
    /// Where the foot wants to be: under the body as posed, on the ground.
    fn footprint(&self, s: &Shot, a: &Actor, t: f32, z: &Size, i: usize) -> (V, V) {
        let t = t.max(0.);
        let mut p = self.asked(a, t, z);
        motion::play(&mut p, &a.acts, t);
        moves::pose_in(&a.moves, &mut p, t);
        let (o, f, ..) = self.ground(s, a, t);
        let sd = f.cross(UP).norm() * if i == 0 { 1. } else { -1. };
        let leg = z.th + z.sn;
        (o + sd * (p.foot[i][0] * leg) + f * (p.foot[i][2] * leg), (f + sd * 0.16).norm())
    }
    /// Feet of someone who isn't walking along a path. Each stands still and takes a step when the body has moved on or turned.
    fn stand(&self, s: &Shot, a: &Actor, t: f32, z: &Size, p: &P) -> ([V; 2], [V; 2], [f32; 2]) {
        let every = 0.42 * z.k.max(0.3).sqrt();
        let leg = z.th + z.sn;
        let mut ft = [v(0., 0., 0.); 2];
        let mut dir = ft;
        let mut heel = p.heel;
        for i in 0..2 {
            let ph = i as f32 * 0.5 * every;
            let x = (t - ph) / every;
            let (k, u) = (x.floor(), x - x.floor());
            let at = |k: f32| self.footprint(s, a, ph + (k + 0.24) * every, z, i);
            let (a0, b0) = (at(k), at(k + 1.));
            let e = ss(0.46, 0.98, u);
            let far = (b0.0 - a0.0).len() + 0.10 * z.k * (1. - a0.1.dot(b0.1)).max(0.).sqrt();
            let up = (sat((u - 0.46) / 0.52) * std::f32::consts::PI).sin() * ss(0.006, 0.09, far) * (0.035 + 0.16 * far.min(0.6)) * z.k;
            ft[i] = mixv(a0.0, b0.0, e) + UP * (up + z.ank + p.foot[i][1] * leg + p.lift * z.k + p.heel[i].max(0.) * 0.045 * z.k);
            dir[i] = mixv(a0.1, b0.1, e).norm();
            heel[i] += up / z.k * 5.;
        }
        (ft, dir, heel)
    }
    /// Everything about a body before it looks or reaches: size, pose, place, planted feet and hands. `look`: point and weight.
    fn body(&self, s: &Shot, a: &Actor, q: &Person, t: f32, look: Option<(V, f32)>, talk: f32) -> Body {
        let mut b = self.body0(s, a, q, t, look, talk);
        if !self.lively || b.p.lay.abs() > 0.3 || a.still { return b }
        // squash and stretch from how the hips are speeding up: long in the air and on the way up, short on landing
        // or arriving. Mild: these are people, not rubber.
        let d = 0.07;
        let h = |x: &Body| figure(q, &x.z, &x.p, x.o, x.f, &x.ov).pelvis.1;
        let acc = (h(&self.body0(s, a, q, t + d, look, talk)) - 2. * h(&b) + h(&self.body0(s, a, q, t - d, look, talk))) / (d * d) / b.z.k.max(0.3);
        let sy = (1. - acc * 0.008).clamp(0.93, 1.05);
        b.z.l1 *= sy; b.z.l2 *= sy; b.z.l3 *= sy;
        b.z.wide *= (1. / sy).sqrt();
        if sy < 1. { b.p.pelvis[1] -= (1. - sy) * 0.45 }
        b
    }
    fn body0(&self, s: &Shot, a: &Actor, q: &Person, t: f32, look: Option<(V, f32)>, talk: f32) -> Body {
        let z = scaled(person::size(q), a.scale.at(t));
        let (o, f, sp, d) = self.ground(s, a, t);
        let mut p = self.asked(a, t, &z);
        let (p0, p1, _) = now(&a.pose, t, 0.70);
        let low = |n: &str| matches!(n, "sit" | "floor" | "sprawl" | "squat" | "kneel" | "lie" | "sleep" | "crawl" | "drive" | "climb" | "spider");
        let standing = !low(self.base(&p1.what)) && !low(self.base(&p0.what)) && self.base(&p1.what) != "float";
        let easy = |n: &str| matches!(n, "stand" | "relaxed" | "sit" | "hunch" | "floor" | "explain");
        let rest: [bool; 2] = std::array::from_fn(|i| { let (x, y, _) = now(&a.arm[i], t, 0.4); x.what == "rest" && y.what == "rest" && easy(self.base(&p0.what)) && easy(self.base(&p1.what)) && !a.hold.iter().any(|h| h.hand == i && t >= h.from && t < h.till) });
        let going = a.path.is_some() && sp > 0.02;
        let crawl = matches!(self.base(&p1.what), "crawl" | "spider");
        let mut ov = Over::default();
        let mut laid = p.lay.abs() > 0.02;
        // ---- feeling, idle life, speech
        let (m0, m1, mk) = now(&a.feel, t, 0.45);
        let show = if laid || a.still { 0.15 } else if p1.what == m1.what { 0.35 } else if easy(self.base(&p1.what)) { 1. } else { 0.55 } * a.energy.min(1.3) * if going { 0.6 } else { 1. };
        let show = if self.lively { show * 1.3 } else { show };
        if self.lively && standing && !laid { motion::exaggerate(&mut p) }
        if !crawl { motion::language(&mut p, &m0.what, (1. - mk) * show, t, a.seed as f32, rest); motion::language(&mut p, &m1.what, mk * show, t, a.seed as f32, rest); }
        motion::idle(&mut p, t, a.energy * 1.4 * if laid { 0.25 } else if going { 0.35 } else if crawl { 0.4 } else { 1. }, a.seed, q.age, standing && !going, if going { [false; 2] } else { rest });
        if self.natural && !laid && !crawl && !a.still {
            // nobody holds their hands flat or stands square: fingers curl, the weight sits on one side
            for i in 0..2 { if rest[i] { let c = grip(if i == a.seed as usize % 2 { 0.30 } else { 0.22 }); for j in 0..5 { p.curl[i][j] = p.curl[i][j].max(c[j]) } } }
            if standing && !going && matches!(self.base(&p1.what), "stand" | "relaxed") {
                let s = if hash(a.who as i32, a.seed, 77) < 0.5 { -1. } else { 1. };
                p.pelvis[0] += 0.022 * s; p.tilt -= 0.028 * s; p.twist += 0.07 * s; p.head[1] -= 0.04 * s; p.head[2] += 0.035 * s;
            }
        }
        if standing || self.base(&p1.what) == "sit" { motion::talk(&mut p, talk * if going { 0.4 } else { 1. } * a.energy.min(1.), t, a.seed, rest, self.base(&p1.what) == "sit") }
        if self.lively && standing && !going && !a.still && rest[0] && rest[1] && a.moves.is_empty() && talk < 0.5 {
            // not while a big "do" action is under way: one thing at a time reads. Small ones (breathing, a nod) go along.
            let busy = a.acts.iter().filter(|x| !matches!(motion::ACTS[x.what], "breathe" | "nod" | "tilt_head" | "shake_head" | "look_back" | "sniff" | "shiver")).fold(0f32, |m, x| m.max(ss(x.t - 0.2, x.t + 0.1, t) * ss(x.t + x.dur + 0.5, x.t + x.dur, t)));
            let w = ss(0.5, 1.3, t) * (1. - busy) * a.energy.min(1.);
            motion::secondary(&mut p, &m0.what, (1. - mk) * w, t, a.seed);
            motion::secondary(&mut p, &m1.what, mk * w, t, a.seed);
        }
        let big: Vec<motion::Act>;
        let acts: &[motion::Act] = if self.lively { big = a.acts.iter().map(|x| motion::Act { k: x.k * 1.25, ..x.clone() }).collect(); &big } else { &a.acts };
        let mut free = motion::play(&mut p, acts, t);
        if self.lively { motion::carry(&mut p, acts, t) }
        let moving = moves::pose_in(&a.moves, &mut p, t);
        if moving > 0. { laid = p.lay.abs() > 0.02; free = free.max(moving * 0.8) }
        // the chest follows a long look
        if let Some((at, w)) = look { let dv = at - (o + UP * (z.ph * 1.5)); let yaw = dv.dot(f.cross(UP).norm()).atan2(dv.dot(f)); if yaw.abs() < 2.6 && !laid && !crawl { p.twist -= 0.34 * yaw.clamp(-1.3, 1.3) * w * (1. - free) * if a.still { 0.4 } else { 1. } } }
        let mut gait = 0.;
        let mut place = [v(0., 0., 0.); 2];
        if let (Some(path), false) = (&a.path, matches!(self.base(&p1.what), "lie" | "float" | "sit" | "drive" | "floor" | "sprawl")) {
            let wk = motion::walk(GAITS[a.gait], q.age, q.man);
            let v0 = path.speed();
            let leg = z.th + z.sn;
            let run = ss(1.7, 3.0, v0 / z.k.max(0.4)) * if crawl { 0. } else { 1. };
            let mut sl = leg * wk.stride * mix(0.95 + 0.50 * v0 / (leg * 1.7), 1.9 + 0.25 * v0 / leg, run) * if crawl { 0.80 } else { 1. };
            // a whole number of half strides, so both feet stand at the end
            sl = 2. * path.total() / (2. * path.total() / sl).round().max(1.);
            gait = d / sl;
            let duty = mix(0.62, 0.36, run);
            let g = path.dir(d);
            let rt = g.cross(UP).norm();
            let tau = std::f32::consts::TAU;
            let w = ss(0.03, 0.45, sp);
            if crawl {
                // hands and knees, or hands and feet: all four are planted
                let g0 = figure(q, &z, &p, o, f, &Over::default());
                let mut ft = [v(0., 0., 0.); 2];
                for i in 0..2 {
                    let (q0, up, _) = step(path, d, sl, if i == 0 { 0.5 } else { 0. }, 0.66);
                    let r = g0.feet[i] - o;
                    ft[i] = q0 + g * r.dot(f) + rt * r.dot(f.cross(UP).norm()) + UP * (g0.feet[i].1 + up * 0.05 * z.k);
                    let (q1, up, _) = step(path, d, sl, if i == 0 { 0.08 } else { 0.58 }, 0.62);
                    let r = g0.hands[i].pos - o;
                    place[i] = q1 + g * r.dot(f) + rt * r.dot(f.cross(UP).norm()) + UP * (g0.hands[i].pos.1 + up * 0.10 * z.k);
                }
                ov.feet = Some((ft, p.heel, 1.));
                let c = (gait * tau).cos();
                p.pelvis[0] += 0.045 * c * w; p.twist += 0.20 * c * w; p.tilt += 0.06 * c * w; p.head[1] += 0.10 * c * w; p.pelvis[1] += 0.012 * (gait * 2. * tau).cos() * w;
                ov.palms = Some((place, w.max(ss(0., 0.02, path.dist(t)))));
            } else {
                let mut ft = [v(0., 0., 0.); 2];
                let mut hl = [0f32; 2];
                for i in 0..2 {
                    let sg = if i == 0 { 1. } else { -1. };
                    let (at, up, heel) = step(path, d, sl, if i == 0 { 0. } else { 0.5 }, duty);
                    let up = up * if i == 0 { 1. - 0.9 * wk.drag } else { 1. };
                    let gd = path.dir(d);
                    hl[i] = heel * mix(0.75, 1.2, run) * if i == 0 { 1. - 0.6 * wk.drag } else { 1. };
                    let wob = if wk.sway > 3. { 0.09 * (hash((d / sl + sg * 0.25).round() as i32, i as i32, 99) - 0.5) } else { 0. };
                    ft[i] = at + gd.cross(UP) * (sg * 0.070 * z.k * wk.wide + wob * z.k) + gd * (0.02 * z.k) + UP * (o.1 + z.ank + up * leg * mix(0.10 * wk.lift * if self.lively { 1.28 } else { 1. }, 0.34, run) + hl[i].max(0.) * 0.05 * z.k);
                }
                // from standing into the walk and back
                let into = ss(path.t0 - 0.05, path.t0 + 0.20, t) * ss(path.t1 + 0.45, path.t1 + 0.05, t);
                let (sf, sd, sh) = self.stand(s, a, t, &z, &p);
                let along = (f + rt * 0.).norm();
                // one foot after the other, lifted while it changes place
                let into2: [f32; 2] = std::array::from_fn(|i| { let q = i as f32 * 0.16; ss(path.t0 - 0.05 + q * 0.5, path.t0 + 0.14 + q * 0.5, t) * ss(path.t1 + 0.24 + q, path.t1 + 0.02 + q, t) });
                ov.feet = Some((std::array::from_fn(|i| { let w = into2[i]; let far = v(sf[i].0 - ft[i].0, 0., sf[i].2 - ft[i].2).len(); mixv(sf[i], ft[i], w) + UP * (4. * w * (1. - w) * (far * 0.35).min(0.07)) }), std::array::from_fn(|i| mix(sh[i], hl[i], into2[i])), 1.));
                ov.toes = Some(std::array::from_fn(|i| mixv(sd[i], (along + f.cross(UP).norm() * if i == 0 { 0.10 } else { -0.10 }).norm(), into).norm()));
                let (sn, cs) = (gait * tau).sin_cos();
                ov.bob = -(0.018 + 0.03 * run) * leg * wk.bob * (0.5 - (if run > 0.5 { -0.5 } else { 0.5 }) * (gait * 2. * tau).cos()) * w;
                if self.lively && run < 0.5 {
                    // a foot lands half a step ahead of the middle of its time on the ground
                    let q = (2. * (gait - (0.5 - duty * 0.5))).rem_euclid(1.);
                    ov.bob = 0.030 * leg * wk.bob * motion::step_height(q) * w;
                }
                let limp = wk.limp * sat(cs) * w;
                p.pelvis[0] += 0.022 * wk.sway * cs * w * (1. - 0.5 * run); p.tilt -= 0.030 * wk.sway * cs * w; p.tilt += 0.16 * limp; p.pelvis[1] -= 0.040 * limp;
                p.head[2] += 0.018 * wk.sway * cs * w;
                p.pelvis[1] -= wk.crouch * w + w * mix(0.012, 0.045, run);
                p.curve += wk.curve * w; p.head[0] += wk.head * w;
                if self.lively {
                    let k = (v0 / z.k.max(0.4)).clamp(0.4, 1.3);
                    if path.t0 >= 0.25 {
                        // weight goes down and back before the first step
                        let w0 = motion::hump(t, path.t0 - 0.36, path.t0 + 0.06);
                        p.pelvis[1] -= 0.065 * w0; p.lean -= 0.17 * w0; p.head[0] += 0.10 * w0;
                        for i in 0..2 { if rest[i] { p.hand[i][2] -= 0.28 * w0 } }
                    }
                    // the feet stop first; chest, then head, then hands go on and swing back
                    let after = t - (path.t1 - 0.06);
                    p.lean += 0.24 * k * motion::swing_out(after, 1.3);
                    p.head[0] += 0.14 * k * motion::swing_out(after - 0.09, 1.4);
                    p.pelvis[1] -= 0.035 * k * motion::swing_out(after, 1.3).max(0.);
                    for i in 0..2 { if rest[i] { p.hand[i][2] += 0.42 * k * motion::swing_out(after - 0.13, 1.2) } }
                }
                // starting leans in, stopping leans back
                let e = 0.12; let acc = (path.dist(t + e) - 2. * path.dist(t) + path.dist(t - e)) / (e * e);
                p.lean += w * (mix(0.03, 0.20, run) + wk.lean) + (acc * 0.035 / z.k.max(0.3)).clamp(-0.16, 0.18);
                p.twist += -sn * w * mix(0.09, 0.18, run) * wk.arms.min(1.4);
                p.head[1] += sn * w * 0.05;
                let lag = (gait * tau - 0.35).sin();
                for i in 0..2 {
                    let g = if i == 0 { 1. } else { -1. };
                    let loose = if rest[i] || matches!(self.base(&p1.what), "stand" | "relaxed" | "hunch") && !a.hold.iter().any(|h| h.hand == i) { 1. } else { 0.18 };
                    let amp = w * loose * mix(0.30, 0.55, run) * wk.arms * if self.lively { 1.3 } else { 1. };
                    let sw = -lag * g;
                    p.hand[i][2] += sw * amp + 0.05 * amp;
                    p.hand[i][1] += amp * (0.10 * sw.abs() + 0.34 * sw.max(0.)) + run * w * loose * 0.42;
                    p.hand[i][0] = mix(p.hand[i][0], 0.0, run * w * loose) - 0.10 * amp * sw.max(0.);
                    p.hand[i][2] += run * w * loose * 0.24;
                    p.hf[i] = [mix(p.hf[i][0], -0.1, run * w * loose), mix(p.hf[i][1], 0.25, run * w * loose), mix(p.hf[i][2], 1., run * w * loose) + 0.5 * amp * sw];
                    for c in &mut p.curl[i] { *c = mix(*c, 1.1, run * w * loose) }
                }
            }
        } else if !laid && !matches!(self.base(&p1.what), "float" | "crawl" | "spider" | "climb") && self.base(&p0.what) != "float" && self.base(&p0.what) != "crawl" {
            let (ft, sd, hl) = self.stand(s, a, t, &z, &p);
            ov.feet = Some((ft, hl, 1.));
            ov.toes = Some(sd);
        }
        let mut arm = [None, None];
        if !a.moves.is_empty() { self.limbs(s, a, q, &z, &p, o, f, t, &mut ov, &mut arm) }
        Body { z, p, o, f, ov, free, gait, arm }
    }
    /// Where a target is, for eyes and hands.
    fn spot(&self, s: &Shot, to: &To, heads: &[(usize, V)], t: f32, cam: V) -> Option<V> { let _ = (s, t); match to { To::Nothing => None, To::Cam => Some(cam), To::Point(p) => Some(*p), To::Who(w) => heads.iter().find(|h| h.0 == *w).map(|h| h.1) } }
    pub fn stage(&self, fr: i32) -> Stage<'_> {
        let mut st = self.frame_at(fr);
        let s = &self.shots[self.shot_at(fr)];
        // where everything was a picture ago, for the blur of what moved since
        if s.mblur > 0. && fr > s.f0 { st.blur = Some(Box::new(crate::mblur::Blur::between(&st, &self.frame_at(fr - 1), s.mblur))) }
        st
    }
    fn frame_at(&self, fr: i32) -> Stage<'_> { self.assemble(fr,false) }
    pub fn clean_stage(&self, fr:i32) -> Stage<'_> { self.assemble(fr,true) }
    fn assemble(&self, fr:i32, background:bool) -> Stage<'_> {
        let si = self.shot_at(fr);
        let s = &self.shots[si];
        let pl = &self.places[s.place];
        let fq = (fr - s.f0) / s.twos * s.twos;
        // a hit holds the clock of everything for a few pictures
        let raw = if s.hits.is_empty() { fq as f32 / self.fps } else { impact::warp(&s.hits, fq, self.fps) };
        let mut t = raw * s.slow;
        if let Some(z) = s.freeze { t = t.min(z) }
        let gt = s.f0 as f32 / self.fps + t; // running time for wind, water and flames
        let mut st = Stage { ghosts:vec![], clean:vec![], background, ashes: vec![], drains: vec![], f: Frame { t: gt, fr, steps: 300, tmax: pl.far, lazy: self.lazy, amb: pl.sky.amb, hemi: pl.sky.hemi, ..Frame::default() }, groups: pl.still.groups.clone(), heads: vec![], solids: pl.still.solids.clone(), mats: &self.mats, art: self.art, set_end: usize::MAX, parts: vec![], held: vec![], blur: None, manga: s.manga, through: None, sky: pl.sky.clone(), fog: pl.fog, fogh: pl.fogh, wet: pl.wet, sea: pl.sea, lit_sky: 0., short: vec![], sits: vec![], middles: vec![], figs: vec![], aura: None, rims: vec![], edges: vec![], scars: vec![], skins: vec![], clay: None, paint: vec![], same: None, drain: s.drain, dusty: s.dusty, print: s.print.map(|(at, n, size, coat, cm)| { let n = n.norm(); let up = (UP - n * n.1).norm(); (at, n, up, size, coat, cm) }) };
        st.sky.fogc = pl.fogc;
        // fast drafts: fewer edge samples, more sharing between neighbouring pixels
        // "lean": the same picture for less work. Turbo (speed 3) adds it to any film.
        if self.lean || self.speed == 3 { st.f.aa = st.f.aa.min(2); st.f.vis_tol = st.f.vis_tol.max(0.2); st.f.shadow_cut = 0.07; if st.f.lazy > 0. { st.f.lazy = st.f.lazy.max(0.011) } }
        if self.speed == 1 || self.speed == 2 { st.f.aa = if self.speed == 1 { 1 } else { 0 }; st.f.vis_tol = 0.2; if st.f.lazy > 0. { st.f.lazy = st.f.lazy.max(0.012) } }
        st.f.look = s.look;
        st.f.exposure = pl.sky.exposure * s.expo;
        if !pl.inside { st.f.look.corner = s.look.corner * 0.6 }
        let mut lamps: Vec<Lamp> = pl.still.lamps.clone();
        let mut flames = pl.still.flames.clone();
        let put = |x: Thing, st: &mut Stage, lamps: &mut Vec<Lamp>, flames: &mut Vec<(V, f32)>| { st.solids.extend(x.solids); st.groups.extend(x.groups); lamps.extend(x.lamps); flames.extend(x.flames) };
        put(s.extra.clone(), &mut st, &mut lamps, &mut flames);
        for m in pl.moving.iter().chain(&s.moving) { if t < m.show.0 || t >= m.show.1 { continue } let mut x = if let Some(l)=&m.ledger {l.draw(t)} else {m.thing.clone()}; x.place(m.scale.at(t).max(1e-3), &turned(m.turn.at(t)), m.at.at(t)); put(x, &mut st, &mut lamps, &mut flames) }
        // ---- first pass: where every head is
        let mut out = Out::default();
        let live: Vec<&Actor> = s.actors.iter().filter(|a| t >= a.show.0 && t < a.show.1).collect();
        let targets = |t: f32| {
            let mut heads: Vec<(usize, V)> = vec![];
            let mut feet: Vec<(usize, V, V, f32)> = vec![];
            // where everyone's body is, so that one can touch another
            let mut bodies: Vec<(usize, Fig, Size)> = vec![];
            for a in s.actors.iter().filter(|a| t >= a.show.0 && t < a.show.1) {
                let (o, f, ..) = self.ground(s, a, a.clock(t));
                let k = a.scale.at(a.stop.map_or(t, |s| t.min(s)));
                let h = match self.shown(a, t) {
                    Kind::Person(q) => { let b = self.body(s, a, q, a.clock(t), None, 0.); let g = figure(q, &b.z, &b.p, b.o, b.f, &b.ov); let h = g.head; bodies.push((a.who, g, b.z)); h }
                    Kind::Beast(b) => { let hh = beast::height(b) * k; o + UP * (hh * 0.92) + f * (hh * 0.35) }
                };
                heads.push((a.who, h));
                feet.push((a.who, o, f, k));
            }
            (heads, feet, bodies)
        };
        let (mut heads, feet, bodies) = targets(t);
        // ---- camera
        let (cam, tgt) = self.lens(s, t, raw, &heads, &feet, &mut st);
        // hits that are under way, with where and how they land
        let hits: Vec<(usize, &impact::Impact, impact::Hit, f32)> = s.hits.iter().enumerate().filter_map(|(i, h)| { let n = (fq - h.c) as f32; if n >= -15. { Some((i, h, self.contact(s, h), n)) } else { None } }).collect();
        let mut owners: Vec<(usize, usize, usize, usize, usize)> = vec![];
        // costume parts of each person: (who, from, to) in `out.solids`
        let mut worn: Vec<(usize, usize, usize)> = vec![];
        let mut trails: Vec<(usize, Vec<V>, f32)> = vec![];
        let mut keep_in: Vec<V> = vec![];
        self.broken(s, t, cam, &mut st);
        let mut powered: Vec<(usize, usize, usize, V, f32, bool, usize, V, V)> = vec![];
        // ---- bodies
        // where each one's parts begin: (who, groups, heads, solids)
        let mut starts: Vec<(usize, usize, usize, usize)> = vec![];
        let mut lit: Option<(usize, usize, usize, V, f32)> = None;
        for a in &live {
            // through someone's eyes: their own body isn't drawn
            if FRAMES[s.cam.frame] == "pov" && s.cam.from.is_none() && s.cam.on.last() == Some(&a.who) { continue }
            if background && a.ghost.is_some() { continue }
            let held_start = [st.groups.len(),0,st.solids.len()];
            starts.push((a.who, out.groups.len(), out.heads.len(), out.solids.len()));
            let drain = a.drain.as_ref().map(|k| sat(k.at(t)));
            let real = a.stop.map_or(t, |s| t.min(s));
            let gt = a.stop.map_or(gt, |_| s.f0 as f32 / self.fps + real);
            // Snapshot moving gaze and reach targets too. The real lens stays live.
            let snapshot = a.stop.filter(|&stop| t >= stop).map(|stop| {
                let (h, f, _) = targets(stop);
                let frame = std::mem::take(&mut st.f);
                let eye = self.lens(s, stop, stop / s.slow.max(0.001), &h, &f, &mut st).0;
                st.f = frame;
                (h, eye)
            });
            let (aim_heads, cam) = snapshot.as_ref().map_or((&heads, cam), |(h, c)| (h, *c));
            let t = a.clock(t);
            let (o, f, sp, d) = self.ground(s, a, t);
            let k = a.scale.at(t);
            let look = { let (l0, l1, w) = now(&a.look, t, 0.35); let g = |b: &Beat1| self.spot(s, &b.to, aim_heads, t, cam); match (g(l0), g(l1)) { (Some(x), Some(y)) => Some((mixv(x, y, w) - UP * if self.lively { (y - x).len() * 0.22 * (sat(w) * std::f32::consts::PI).sin() } else { 0. }, 1.)), (None, Some(y)) => Some((y, w)), (Some(x), None) => Some((x, 1. - w)), _ => None } };
            let look = look.map(|(p, w)| { let far = heads.iter().find(|h| h.0 == a.who).map(|h| (p - h.1).len()).unwrap_or(1.); let q = 0.035 * far * a.energy.min(1.); (p + v(motion::dart(t, 0.9, a.seed + 60), 0.6 * motion::dart(t, 0.8, a.seed + 61), 0.) * q, w) });
            let (m0, m1, mk) = now(&a.feel, t, 0.35);
            let mut mood = Mood::mix(person::feel(&m0.what), person::feel(&m1.what), mk);
            if a.blink { if let Some(b) = a.look.iter().skip(1).rfind(|b| b.t <= t) { if (0.03..0.16).contains(&(t - b.t)) { mood.open *= 0.1 } } let i = (t * 24. / 84.).floor() as i32; let b = i as f32 * 3.5 + 0.35 + hash(i, a.seed, 31) * 2.7; let q = (t - b) * 24.; if (0. ..5.).contains(&q) { mood.open *= [0.45, 0.05, 0., 0.35, 0.8][q as usize] } }
            let mut talk = a.mouth.at(t);
            for (x, y) in &a.talk { if a.say.iter().any(|l| l.at((x + y) * 0.5).is_some()) { continue } let w = ss(*x, x + 0.08, t) * ss(*y, y - 0.10, t); let q = noise(v(t * 9.5, a.seed as f32, 0.)) * 0.75 + 0.45 * (t * 21.).sin().abs() * noise(v(t * 3., 7., 0.)); talk = talk.max(w * sat(q * 1.35 - 0.18)) }
            if let Some(c_) = a.cue { let i = (gt * self.fps).round() as i32; let l = &self.cues[c_].1; let g = |j: i32| l.get(j.max(0) as usize).copied().unwrap_or(0.); talk = talk.max(0.25 * g(i - 1) + 0.5 * g(i) + 0.25 * g(i + 1)) }
            // words given: the mouth makes their shapes; a voice track, if any, says how loudly
            if let Some((open, round)) = a.say.iter().find_map(|l| l.at(t)) { talk = if a.cue.is_some() { open * sat(talk * 2.2) } else { open }; mood.round = round }
            mood.mouth = mood.mouth.max(talk * 0.95);
            mood.jaw = a.jaw.at(t);
            mood.open *= 1. - sat(a.lids.at(t));
            if talk > 0. { mood.smile *= 1. - 0.45 * talk }
            match self.shown(a, real) {
                Kind::Beast(b0) => {
                    let mut b = b0.clone();
                    b.size *= k;
                    let (p0, p1, w) = now(&a.pose, t, 0.6);
                    let ix = |q: &Beat1| ["stand", "sit", "lie", "down", "howl", "", ""].iter().position(|x| *x == q.what).unwrap_or(if q.what == "graze" { 3 } else { 0 });
                    let mut pose = [0f32; 5];
                    pose[ix(p0)] += 1. - w;
                    pose[ix(p1)] += w;
                    let fast = a.path.as_ref().map(|p| p.speed()).unwrap_or(sp);
                    let hh = beast::height(&b);
                    let (mut life, free) = beast_life(a, &b, t, fast, &p1.what, &mood);
                    // distance covered, so legs and wings keep pace even when moved by hand
                    let d = if a.path.is_some() { d } else { let n = (t * 24.).ceil().max(0.) as i32; (0..n).map(|i| { let (x, y) = (i as f32 / 24., (i + 1) as f32 / 24.); (self.ground(s, a, y.min(t)).0 - self.ground(s, a, x).0).len() }).sum() };
                    if a.path.is_none() || sp < 0.05 { life.gallop = 0. }
                    let sl = beast::stride(&b, fast);
                    let feet4 = if b.kind >= 8 || pose[1] + pose[2] > 0.5 { None } else if let Some(p) = &a.path { Some({
                        // walk: four beats; faster: diagonal pairs
                        let tr = ss(0.8, 1.6, fast / (beast::height(&b) * 1.1));
                        let gl = life.gallop;
                        let phases = [mix(0.0f32, 0.10, gl), mix(0.5, 0.0, gl), mix(mix(0.75, 0.5, tr), 0.58, gl), mix(mix(0.25, 0.0, tr), 0.46, gl)];
                                                let mut z = [v(0., 0., 0.); 4];
                        for i in 0..4 { let (along, across) = beast::rest(&b, i); let (q, up, _) = step(p, d, sl, phases[i], mix(mix(0.66, 0.48, tr), 0.30, gl)); let g = p.dir(d); let rt = g.cross(UP); z[i] = q + g * along + rt * across + UP * (o.1 + up * hh * mix(0.10, 0.20, gl) + life.hop) }
                        z
                    }) } else {
                        // standing: a foot steps only when the body has moved on or turned
                        let every = 0.46 * hh.max(0.15).sqrt();
                        Some(std::array::from_fn(|i| {
                            let ph = [0., 0.5, 0.75, 0.25][i] * every;
                            let x = (t - ph) / every; let (k, u) = (x.floor(), x - x.floor());
                            let (along, across) = beast::rest(&b, i);
                            let at = |k: f32| { let (o, f, ..) = self.ground(s, a, (ph + (k + 0.3) * every).max(0.)); o + f * along + f.cross(UP).norm() * across };
                            let (x, y) = (at(k), at(k + 1.)); let far = (y - x).len();
                            mixv(x, y, ss(0.6, 0.98, u)) + UP * ((sat((u - 0.6) / 0.38) * std::f32::consts::PI).sin() * ss(0.01, 0.10, far) * hh * 0.09 + life.hop)
                        }))
                    };
                    let trail = if BEASTS[b.kind] == "snake" { let n = 30; let ln = 1.25 * b.size; (0..n).map(|i| { let u = i as f32 / (n - 1) as f32; let (q, g) = match &a.path { Some(p) => { let x = d - u * ln; (if x >= 0. { p.soft(x) } else { p.at(0.) + p.dir(0.) * x }, p.dir(x.max(0.))) } None => { let e = u * 5.2; if pose[4] > 0.3 || pose[2] > 0.3 || pose[1] > 0.3 { let r = b.size * (0.05 + 0.10 * u.max(0.12)); (o + v(e * 1.5, 0., 0.) * 0. + v((e * 1.9).sin(), 0., (e * 1.9).cos()) * r * ss(0.05, 0.25, u) + f * (b.size * 0.08 * (1. - u)) + UP * (0.045 * b.size * (1. - u)), f) } else { (o - f * (u * ln), f) } } }; let sdx = g.cross(UP).norm(); let wv = (u * 11. - d * 9. / b.size.max(0.2)).sin() * 0.075 * b.size * ss(0., 0.2, u) * if a.path.is_some() || pose[0] > 0.5 { 1. } else { 0. }; q + sdx * wv + UP * o.1 * if a.path.is_some() { 1. } else { 0. } }).collect() } else { vec![] };
                    let bq = Beat { o, f, t: t + a.seed as f32, speed: sp, gait: d / sl, pose, look: look.filter(|l| l.1 > 0.3 && free < 0.6).map(|l| l.0), mouth: life_chew(&p1.what, t, talk).max(if pose[4] > 0.5 { 0.6 } else { 0. }).max(mood.jaw), feet: feet4, trail, life };
                    let _ = free;
                    let h = beast::build(&mut out, &b, &bq);
                    if let Some(x) = heads.iter_mut().find(|x| x.0 == a.who) { x.1 = h }
                }
                Kind::Person(q) => {
                    if q.part1 || q.face.aarav { mood.smile = a.smile.as_ref().map_or(0., |x| sat(x.at(t))); mood.amber = a.amber.as_ref().map_or(0., |x| sat(x.at(t))); }
                    let on = { let mut on = 0f32; for (x, y) in &a.talk { on = on.max(ss(*x - 0.1, x + 0.2, real) * ss(y + 0.25, y - 0.05, real)) } if a.cue.is_some() { on = on.max(sat(talk * 1.6)) } on };
                    let bd = self.body(s, a, q, t, look, on);
                    let (z, mut p, mut ov) = (bd.z, bd.p, bd.ov);
                    ov.look = look.map(|(p, w)| (p, w * (1. - bd.free)));
                    ov.breath = (t * 1.9 + a.seed as f32).sin();
                    let mut o = o;
                    let mut struck: Vec<impact::Ask> = vec![];
                    for (i, h, hit, n) in &hits {
                        if h.from != Some(a.who) && h.to != Some(a.who) { continue }
                        // the path of the striking hand or foot over the last picture and a half, for the smear
                        if h.from == Some(a.who) && (-(h.before as f32)..0.).contains(n) {
                            let pts: Vec<V> = (0..6).map(|j| { let m = n - 1.6 + 1.6 * j as f32 / 5.; let (mut p2, mut ov2) = (p, ov.clone()); let ask = self.strike(h, hit, a.who, m, q, &z, &mut p2, o, f, &mut ov2); if let Some((feet, ..)) = &mut ov2.feet { for x in feet.iter_mut() { *x += ask.root } } for j in 0..2 { if let Some(x) = ask.arm[j] { ov2.hands[j] = Some(x) } } let g = figure(q, &z, &p2, o + ask.root, f, &ov2); if h.mv == 1 || h.mv == 2 { g.feet[hit.limb] + g.footf[hit.limb] * (0.06 * z.k) } else { g.hands[hit.limb].pos + g.hands[hit.limb].f * (0.06 * z.hand) } }).collect();
                            trails.push((*i, pts, 0.055 * z.k));
                        }
                        let ask = self.strike(h, hit, a.who, *n, q, &z, &mut p, o, f, &mut ov);
                        o += ask.root;
                        if let Some((feet, ..)) = &mut ov.feet { for x in feet.iter_mut() { *x += ask.root } }
                        if ask.free { ov.feet = None; ov.toes = None }
                        struck.push(ask);
                    }
                    // hands with their own errand
                    let g0 = figure(q, &z, &p, o, f, &ov);
                    let hd0 = person::head_of(q, &z, &g0, &mood);
                    let mut arm = [None, None];
                    for i in 0..2 {
                        let (b0, b1, w) = now_u(&a.arm[i], t, 0.5);
                        let w = if b0.t == b1.t { w } else if self.lively { motion::lively_curve(w) } else { act_curve(w) };
                        let h0 = self.errand(b0, i, &g0, &hd0, &z, t, b0.to_spot(self, s, aim_heads, t, cam), &out.groups, other(&bodies, b0));
                        let h1 = self.errand(b1, i, &g0, &hd0, &z, t, b1.to_spot(self, s, aim_heads, t, cam), &out.groups, other(&bodies, b1));
                        arm[i] = match (h0, h1) { (Some(x), Some(y)) => Some((Hand { pos: mixv(x.pos, y.pos, w) + (g0.fwd * 0.8 + g0.side * if i == 0 { 0.35 } else { -0.35 }) * ((x.pos - y.pos).len() * if self.lively { 0.36 } else { 0.22 } * (sat(w) * std::f32::consts::PI).sin()), f: mixv(x.f, y.f, w).norm(), n: mixv(x.n, y.n, w).norm(), curl: std::array::from_fn(|j| mix(x.curl[j], y.curl[j], w)), spread: mix(x.spread, y.spread, w), thumb: mix(x.thumb, y.thumb, w) }, 1.)), (None, Some(y)) => Some((if self.lively { Hand { pos: y.pos + arc(&g0, i, y.pos, w), ..y } } else { y }, w)), (Some(x), None) => Some((if self.lively { Hand { pos: x.pos + arc(&g0, i, x.pos, 1. - w), ..x } } else { x }, 1. - w)), _ => None };
                    }
                    let (h0, h1, hw) = now(&a.pose, t, 0.55);
                    let hush = (if h1.what == "hush" { hw } else { 0. }) + (if h0.what == "hush" { 1. - hw } else { 0. });
                    if hush > 0.02 { let c_ = person::cover_mouth(&g0, &hd0, &z, q.fingers); for i in 0..2 { if arm[i].is_none() { arm[i] = Some((c_[i], hush)) } } }
                    for h in &a.hold { if t >= h.from && t < h.till { let c_ = if h.how == 2 || h.how == 3 { 0.72 } else { 0.98 }; if let Some((x, _)) = &mut arm[h.hand] { x.curl = grip(c_) } else { let y = g0.hands[h.hand]; arm[h.hand] = Some((Hand { curl: grip(c_), spread: 0.01, thumb: 0.35, ..y }, 1.)) } } }
                    for i in 0..2 {
                        if let Some(k)=&a.tremble[i] {
                            let a=arm[i].get_or_insert((g0.hands[i],1.));
                            a.0.pos+=hand_shake(t,k.at(t));
                        }
                    }
                    if let Some(t0) = a.lift { for x in arm.iter_mut().flatten() { for j in 1..5 { let start = t0 + if j <= 2 { 0. } else { 0.17 }; x.0.curl[j] -= 1.05 * ss(start, start + 0.11, t); } x.0.spread += 0.07 * ss(t0, t0 + 0.3, t); } }
                    // hands that are meant to rest on someone, and where they were sent
                    let touch: [Option<(V, usize)>; 2] = std::array::from_fn(|i| { let (_, b, w) = now_u(&a.arm[i], t, 0.5); match (b.to.clone(), arm[i]) { (To::Who(o), Some((h, k))) if w >= 1. && k > 0.99 && matches!(b.what.as_str(), "shoulder" | "back" | "embrace" | "head" | "hand" | "jab") => Some((h.pos, o)), _ => None } });
                    for ask in &struck { for i in 0..2 { if let Some((h, w)) = ask.arm[i] {
                        let base = arm[i].unwrap_or((g0.hands[i], 0.));
                        let x = if base.1 > 0. { base.0 } else { g0.hands[i] };
                        arm[i] = Some((Hand { pos: mixv(x.pos, h.pos, w), f: mixv(x.f, h.f, w).norm(), n: mixv(x.n, h.n, w).norm(), curl: std::array::from_fn(|j| mix(x.curl[j], h.curl[j], w)), spread: mix(x.spread, h.spread, w), thumb: if w > 0.5 { h.thumb } else { x.thumb } }, w.max(base.1)));
                    } } }
                    if !a.moves.is_empty() {
                        for i in 0..2 { if let Some((h, w)) = bd.arm[i] { let x = arm[i].map_or(g0.hands[i], |x| x.0); let had = arm[i].map_or(0., |x| x.1); arm[i] = Some((Hand { pos: mixv(x.pos, h.pos, w), ..x }, had.max(w))) } }
                        // both hands close on the other one's clothes and stay there
                        if let Some((other, w)) = moves::grabs(&a.moves, t) { if let Some((_, og, oz)) = bodies.iter().find(|b| b.0 == other) {
                            let to = (og.chest - g0.chest).norm();
                            let side = to.cross(UP).norm();
                            for i in 0..2 {
                                let sg = if i == 0 { 1. } else { -1. };
                                let x = arm[i].map_or(g0.hands[i], |x| x.0);
                                let pos = og.chest - to * (0.13 * oz.k) + side * (sg * 0.09 * oz.k) + UP * (0.03 * oz.k);
                                arm[i] = Some((Hand { pos: mixv(x.pos, pos, w), f: mixv(x.f, to, w).norm(), n: mixv(x.n, -side * sg, w).norm(), curl: grip(0.9), spread: 0., thumb: 0.3 }, 1.));
                            }
                        } }
                    }
                    ov.hands = arm;
                    let mut g = figure(q, &z, &p, o, f, &ov);
                    if !struck.is_empty() { keep_in.push(g.chest); keep_in.push(g.head) }
                    if let Some(k) = &a.glance { g.gaze = (k.at(t) - g.head).norm() }
                    for i in 0..2 { if let Some((want, o)) = touch[i] { let miss = (g.hands[i].pos - want).len(); if miss > 0.09 { st.short.push((a.who, o, miss)) } } }
                    { let (_, p1, u) = now_u(&a.pose, t, 0.70); if u >= 1. && matches!(self.base(&p1.what), "sit" | "drive") { let under = g.pelvis - UP * (0.13 * z.k); let held = st.solids.iter().any(|x| !x.endless() && x.d(under) < 0.08) || st.groups.iter().any(|x| x.caps.iter().any(|c| { let ab = c.b - c.a; let n = sat((under - c.a).dot(ab) / ab.dot(ab).max(1e-6)); (under - c.a - ab * n).len() - c.ra.min(c.rb) < 0.12 })); st.sits.push((a.who, g.pelvis, held)) } }
                    st.middles.push((a.who, mixv(g.pelvis, g.chest, 0.5)));
                    // loose hair and cloth trail behind the head and chest
                    let vel = { let tip = |t: f32| { let b = self.body(s, a, q, t, None, 0.); let g = figure(q, &b.z, &b.p, b.o, b.f, &b.ov); (g.head - g.hf * (0.12 * b.z.k)) * 0.6 + g.chest * 0.4 }; let (x, y, w) = (tip(t), tip(t - 0.09), tip(t - 0.20)); let mut d = (x - y) * (0.45 / 0.09) + (y - w) * (0.55 / 0.11); if self.lively { let older = (tip(t - 0.24) - tip(t - 0.40)) * (1. / 0.16); d += (d - older) * 0.9 } d * (3.2 / d.len().max(3.2)) };
                    let wind = pl.wind * (0.8 + 0.5 * noise(v(gt * 0.9, 3., 0.)));
                    let first = [out.groups.len(), out.heads.len(), out.solids.len()];
                    let (g0n, h0n) = (out.groups.len(), out.heads.len());
                    let mut blow = a.blow.as_ref().map(|k| k.at(t)).unwrap_or(v(0., 0., 0.));
                    let mut vel = vel;
                    for ask in &struck { blow += ask.blow; vel += ask.vel }
                    if !s.power.is_empty() || !s.damage.is_empty() { let (b, w) = Film::power_wind(s, a.who, o, t, raw); blow += b; vel += w }
                    let mut grown;
                    let q=if let Some(key)=&a.growth {
                        grown=q.clone();
                        grown.growth=key.at(raw).clamp(1.,2.4);
                        &grown
                    } else { q };
                    person::dress(&mut out, q, &z, &g, &mood, gt, vel + wind, blow);
                    if let Some(key)=&a.ash {
                        st.ashes.push((g0n,out.groups.len(),h0n,q.skin,q.nail,sat(key.at(raw))));
                    }
                    if let Some(c) = &q.costume { let s0 = out.solids.len(); let mut hd = out.heads.last().cloned(); crate::costume::wear(c, &a.shed, raw, &g, hd.as_mut(), &z, a.scale.at(t), &mut out.solids, &mut out.groups, &mut st.f.lights); if let (Some(x), Some(y)) = (hd, out.heads.last_mut()) { y.floor = x.floor } worn.push((a.who, s0, out.solids.len())) }
                    let power = if s.power.is_empty() { None } else { Film::power_on(s, a.who, raw) };
                    if let (Some((col, k, _)), Some(h)) = (power, out.heads.last_mut()) { Film::power_eyes(h, col, k, cam, &mut st.f.lights, &mut st.f.sprites) }
                    if let Some(h) = out.heads.last() { crate::headgear::eye_light(h, &self.mats, &mut st.f.lights) }
                    if let Some((col, k, charge)) = power { powered.push((g0n, out.groups.len(), h0n, col, k, charge, a.who, v(g.pelvis.0, g.o.1, g.pelvis.2), g.head)) }
                    owners.push((a.who, g0n, out.groups.len(), h0n, out.heads.len()));
                    // patterns and wear on clothes need to know where the bones are
                    if out.groups[g0n..].iter().any(|x| self.mats.d.get(x.mat as usize).is_some_and(|d| d.extra > 0)) {
                        if let Some(h) = out.heads.last() { st.skins.push((g0n, out.groups.len(), crate::costume::bones(&g, h, &z))) }
                    }
                    if let Some((who, k)) = &s.aura { if *who == a.who { lit = Some((g0n, out.groups.len(), h0n, v(g.pelvis.0, g.o.1, g.pelvis.2), k.at(raw))) } }
                    if let Some((key, on, off)) = &a.led { let p = sat(key.at(t)); for i in 0..2 {
                        crate::dhappa::leds(&mut out.groups, g.feet[i], g.footf[i], z.k, if p > 0.5 { *on } else { *off });
                        if p > 0.02 { st.f.lights.push(Light { p: g.feet[i] + g.footf[i] * 0.07 - UP * (0.045 * z.k) + g.side * (if i == 0 { 0.06 } else { -0.06 }), c: v(1., 0.05, 0.02) * (0.055 * p), soft: 0., skip: 0.02, ..Light::DEF }) }
                    } }
                    if let Some((who, foot, from)) = a.gripped { if let Kind::Person(p) = &self.cast[who].kind { let i = foot.min(1); crate::dhappa::grip_ankle(&mut out.groups, g.feet[i] + (g.knee[i] - g.feet[i]).norm() * 0.035, g.knee[i], from, p.skin, p.nail, p.topm) } }
                    if let Some(k) = drain {
                        st.drains.push((first, [out.groups.len(), out.heads.len(), out.solids.len()], k));
                    }
                    for h in &a.hold { if t < h.from || t >= h.till { continue } let mut x = if let Some(p)=&h.pen { p.make(t,v(0.,-0.045,0.),UP) }else{h.thing.clone()}; let (mut r, mut at) = in_hand(&g, h.hand, h.how, &z);
                        if let Some(len)=h.blade {
                            let weight=|name:&str| match name {
                                "sword_drag"=> (1.,0.), "sword_high"|"sword_down"=>(0.,1.), _=>(0.,0.)
                            };
                            let (a,b)=(weight(&h0.what),weight(&h1.what));
                            let (drag,both)=(mix(a.0,b.0,hw),mix(a.1,b.1,hw));
                            if drag+both>0. {
                                let dy=(-at.1/(len+0.15)).clamp(-1.,1.);
                                let back=UP*dy-(g.fwd-UP*g.fwd.1).norm()*(1.-dy*dy).sqrt();
                                let axis=(at-in_hand(&g,1-h.hand,0,&z).1).norm();
                                let y=(r[1]*(1.-drag-both)+back*drag+axis*both).norm();
                                let z=g.side.cross(y).norm();
                                r=[y.cross(z),y,z];
                            }
                        }
                        st.held.push((a.who, h.hand, st.solids.len(), st.solids.len() + x.solids.len()));
                        // a toy's big hand holds a bowl on top of it
                        if q.face.toy != 0 && h.how == 2 { at = at + UP * (0.050 * z.k) + g.fwd * (0.025 * z.k) }
                        x.place(if h.blade.is_some() {1.} else {z.k.max(0.75).min(1.15) * if q.face.toy != 0 { 1.25 } else { 1. }}, &r, at);
                        for p in &x.steam { st.f.vols.push(Vol { kind: 1, p: *p + UP * (0.015 * (gt * 2.).sin()), r: 0.035, h: 0.15, c: v(0.55, 0.55, 0.55), pw: 0.55, lean: v(0.012, 0., 0.), seed: 9. + a.seed as f32 }) }
                        st.solids.extend(x.solids); st.groups.extend(x.groups); lamps.extend(x.lamps); flames.extend(x.flames) }
                    st.figs.push((a.who, g.clone(), z));
                    if let Some(x) = heads.iter_mut().find(|x| x.0 == a.who) { x.1 = g.head }
                }
            }
            if let Some(effect) = &a.ghost {
                let (_,base,forward,_) = *feet.iter().find(|x|x.0==a.who).unwrap();
                let head = heads.iter().find(|x|x.0==a.who).unwrap().1;
                let (origin,side,top) = st.figs.last().filter(|x|x.0==a.who).map_or(
                    (base,UP.cross(forward),head.1+0.1),
                    |(_,g,z)| (v(g.o.0,g.feet[0].1.min(g.feet[1].1)-z.ank,g.o.2),g.side,g.head.1+0.12*z.hs));
                let mut mask = effect.sample(raw,origin,side,top-origin.1,(held_start,[st.groups.len(),0,st.solids.len()]));
                let (_,b,h,p) = *starts.last().unwrap();
                mask.body=([b,h,p],[out.groups.len(),out.heads.len(),out.solids.len()]);
                st.ghosts.push(mask);
            }
        }
        // Held objects and scenery precede body geometry in the stage.
        for mask in &mut st.ghosts {
            for edge in [&mut mask.body.0,&mut mask.body.1] { edge[0]+=st.groups.len(); edge[2]+=st.solids.len(); }
        }
        for (lo, hi, _) in &mut st.drains {
            for edge in [lo, hi] { edge[0] += st.groups.len(); edge[2] += st.solids.len(); }
        }
        for a in &mut st.ashes { a.0+=st.groups.len(); a.1+=st.groups.len(); }
        let ends: Vec<(usize, usize, usize)> = starts.iter().skip(1).map(|s| (s.1, s.2, s.3)).chain([(out.groups.len(), out.heads.len(), out.solids.len())]).collect();
        let gbase = st.groups.len();
        st.groups.append(&mut out.groups);
        for x in &mut st.skins { x.0 += gbase; x.1 += gbase }
        st.heads = out.heads;
        let pbase = st.solids.len();
        st.set_end = pbase;
        st.solids.append(&mut out.solids);
        st.parts = owners.iter().map(|o| { let w = worn.iter().find(|x| x.0 == o.0).map_or((0, 0), |x| (pbase + x.1, pbase + x.2)); (o.0, (gbase + o.1, gbase + o.2), (o.3, o.4), w) }).collect();
        // the camera goes with the blow so both stay inside the picture; if they no longer fit, it opens wider
        // a fight shot keeps the camera the film gave it: re-framing by itself made the picture jump
        if !keep_in.is_empty() && !s.fight {
            let fw = (st.f.tgt - st.f.cam).norm();
            let r = fw.cross(UP).norm();
            let up = r.cross(fw);
            let tall = (st.f.fov.to_radians() * 0.5).tan();
            let wide = tall * self.render.0 as f32 / self.render.1 as f32;
            // how far off the middle each one is, as a part of half the picture, at the depth of the middle one
            let d = (keep_in.iter().map(|c| (*c - st.f.cam).dot(fw)).sum::<f32>() / keep_in.len() as f32).max(0.5);
            let (mut x0, mut x1, mut y0, mut y1) = (9f32, -9f32, 9f32, -9f32);
            for c in &keep_in { let rel = *c - st.f.cam; let dd = rel.dot(fw).max(0.3); let x = rel.dot(r) / (dd * wide); let y = rel.dot(up) / (dd * tall); x0 = x0.min(x); x1 = x1.max(x); y0 = y0.min(y); y1 = y1.max(y) }
            let open = (((x1 - x0) / 1.40).max((y1 - y0) / 1.60)).max(1.);
            let edge = 0.70 * open;
            let shift = if x1 - x0 > 2. * edge { (x0 + x1) * 0.5 } else if x1 > edge { x1 - edge } else if x0 < -edge { x0 + edge } else { 0. };
            let lift = if y1 > 0.80 * open { y1 - 0.80 * open } else { 0. };
            let off = r * (shift * d * wide) + up * (lift * d * tall);
            st.f.cam = st.f.cam + off;
            st.f.tgt = st.f.tgt + off;
            if open > 1. { st.f.fov = 2. * (tall * open).atan().to_degrees() }
        }
        for (i, h, hit, n) in &hits {
            let n = *n;
            // the burst of light at the point, casting real shadows
            let stop = h.stop() as f32;
            let k = if n < 0. { 0. } else { 1. - ss(stop, stop + 4., n) };
            if k > 0. && h.light > 0. {
                let toward = (st.f.cam - hit.point).norm();
                st.f.lights.push(Light { p: hit.point + toward * 0.36 - hit.dir * 0.08, c: v(1., 0.80, 0.52) * (if hit.surface == crate::draw::Surface::Metal { 0.20 } else { 0.34 } * h.power * h.light * k * 1.25), soft: 9., skip: 0.03, range: 1.3, ..Light::DEF });
            }
            // one hard kick along the blow when the body is let loose, then a quickly fading shake
            let d = (n - stop - 1.) / self.fps;
            if d >= 0. && d < 1.2 {
                let fw = (st.f.tgt - st.f.cam).norm();
                let r = fw.cross(UP).norm();
                let up = r.cross(fw);
                let mut along = r * hit.dir.dot(r) + up * hit.dir.dot(up);
                if along.len() < 0.2 { along = -up }
                let dist = (st.f.tgt - st.f.cam).len();
                let w = (-d * 8.).exp() * h.power;
                let off = along.norm() * (0.030 * dist * w * h.kick * (d * 40.).cos());
                st.f.cam = st.f.cam + off;
                st.f.tgt = st.f.tgt + off;
                st.f.roll += 1.8 * w * h.roll * if hit.dir.dot(r) >= 0. { 1. } else { -1. };
                st.f.fov *= 1. - 0.075 * w * h.zoom * ss(0., 2. / self.fps, d + 1. / self.fps);
            }
            if let Some(mut paint) = self.paint(h, hit, n as i32, *i) {
                for (t_i, pts, r) in &trails { if t_i == i { paint.trail = pts.clone(); paint.trail_r = *r } }
                let side_of = |who: usize| if h.from == Some(who) { 1u8 } else if h.to == Some(who) { 2 } else { 3 };
                paint.layers = owners.iter().filter(|o| o.2 > o.1).map(|o| (gbase + o.1, gbase + o.2, side_of(o.0))).collect();
                paint.layers.extend(worn.iter().filter(|o| o.2 > o.1).map(|o| (2000 + pbase + o.1, 2000 + pbase + o.2, side_of(o.0))));
                let mut hl = vec![3u8; st.heads.len()];
                for o in &owners { for k in o.3..o.4 { hl[k] = if h.from == Some(o.0) { 1 } else if h.to == Some(o.0) { 2 } else { 3 } } }
                paint.heads = hl;
                paint.faces = st.heads.iter().map(|x| (x.pos, 0.13 * x.s)).collect();
                st.paint.push(paint);
            }
        }
        // while everything stands still only the small shake changes, so a traced picture is used again
        if let Some((i, h, _, n)) = hits.iter().find(|x| x.3 >= 1. && x.3 <= x.1.stop() as f32) {
            if !background && hits.len() == 1 && s.cam.shake + st.f.dof * 0. >= 0. { st.same = Some(((si as u64) << 24) ^ ((*i as u64) << 16) ^ ((h.c as u64) << 2) ^ ((*n as u64) % 2)) }
        }
        if let Some((a, b, head, feet_at, k)) = lit { if k > 0. {
            st.aura = Some((gbase + a, gbase + b, head, v(1.25, 0.74, 0.24) * k));
            let now_ = s.f0 as f32 / self.fps + raw;
            crate::dhappa::motes(&mut st.f.sprites, feet_at, k, now_);
            let away = v(feet_at.0 - cam.0, 0., feet_at.2 - cam.2).norm();
            st.f.lights.push(Light { p: feet_at + away * 0.55 + UP * 1.35, c: v(1., 0.66, 0.26) * (0.75 * k), soft: 0., ..Light::DEF });
            st.f.lights.push(Light { p: feet_at - away * 0.25 + UP * 0.10, c: v(1., 0.62, 0.22) * (0.22 * k), soft: 0., skip: 0.02, ..Light::DEF });
        } }
        if let Some(r) = &s.rimlight {
            // the light stands behind them, to one side and above, as the camera sees it
            let fw = (st.f.tgt - st.f.cam).norm();
            let right = fw.cross(UP).norm();
            let from = (right * (0.85 * r.side) + UP * 0.45 + fw * 0.30).norm();
            for (a, e) in starts.iter().zip(&ends) {
                if !r.who.is_empty() && !r.who.contains(&a.0) { continue }
                st.edges.push(crate::stage::Edge { groups: (gbase + a.1, gbase + e.0), heads: (a.2, e.1), solids: (pbase + a.3, pbase + e.2), col: r.col * r.k, from, sharp: r.sharp, other: r.other });
            }
        }
        for &(a, b, head, col, k, charge, who, feet_at, head_at) in &powered {
            st.rims.push((gbase + a, gbase + b, head, col * (1.15 * k * power::even(col))));
            self.power_aura(s, feet_at, head_at, col, k, charge, who, t, cam, &mut st);
        }
        if !s.power.is_empty() { Film::power_shake(s, raw, t, &mut st) }
        if let Some((t0, at, n, ground)) = s.shock { crate::dhappa::shock(&mut st.f.sprites, at, n, ground, raw - t0) }
        if let Some(k) = &s.flash { let q = k.at(raw); if q > st.f.look.fade { st.f.look.fade = q; st.f.look.fade_c = v(1., 0.90, 0.70) } }
        // the camera takes the hit too: thrown, then settling
        if let Some((t0, k)) = s.jolt { let d = raw - t0; if (0. ..0.9).contains(&d) {
            let w = (-d * 7.5).exp() * k;
            let fw = (st.f.tgt - st.f.cam).norm();
            let side = fw.cross(UP).norm();
            let up = side.cross(fw).norm();
            let dist = (st.f.tgt - st.f.cam).len();
            let off = side * ((d * 70.).sin() * 0.020 * w * dist) + up * ((d * 55. + 1.3).sin() * 0.028 * w * dist);
            st.f.cam = st.f.cam + off + fw * (0.10 * dist * (-d * 10.).exp() * k);
            st.f.tgt = st.f.tgt + off * 0.35;
            st.f.roll += (d * 48.).sin() * 2.6 * w;
            st.f.fov *= 1. - 0.07 * (-d * 12.).exp() * k;
        } }
        // ---- light
        let dim = s.dim.at(t);
        if pl.sky.power > 0. { st.f.lights.push(Light { dir: pl.sky.sun, c: pl.sky.sunc * (pl.sky.power * dim), sun: true, soft: pl.sky.soft, ..Light::DEF }) }
        let flick = |k: u8, sd: f32| match k { 1 => 1. + 0.05 * (gt * 11. + sd).sin() + 0.04 * (gt * 17.3 + 1. + sd).sin() + 0.10 * (noise(v(gt * 6., sd, 0.)) - 0.5), 2 => { let n = noise(v(gt * 7., sd, 4.)); if n < 0.30 { 0.12 } else if n < 0.36 { 0.6 } else { 1. } } _ => 1. };
        let fc = (tgt - cam).norm();
        for (i, l) in lamps.iter().enumerate() {
            // far lamps behind the lens add nothing
            if (l.p - cam).len() > 45. && (l.p - cam).dot(fc) < 0. { continue }
            let p = l.pw * dim * s.lamps * flick(l.kind, i as f32 * 3.7);
            let (dir, ci, co) = l.at.map(|(d, a, b)| (d, a.to_radians().cos(), b.to_radians().cos())).unwrap_or((UP, 0., -2.));
            st.f.lights.push(Light { p: l.p, c: l.c * p, dir, ci, co, soft: l.soft, fog: l.fog, skip: l.skip, ..Light::DEF });
        }
        for l in pl.lights.iter().chain(&s.lights) {
            let base = l.on.and_then(|w| heads.iter().find(|h| h.0 == w)).map(|h| h.1).unwrap_or(v(0., 0., 0.));
            let p = base + l.at.at(t);
            let pw = l.power.at(t) * dim * flick(l.flicker, p.0);
            let to = self.spot(s, &l.to, &heads, t, cam);
            let (dir, ci, co) = match (to, l.cone) { (Some(q), Some((a, b))) => (q - p, a.to_radians().cos(), b.to_radians().cos()), (None, Some((a, b))) => (v(0., -1., 0.), a.to_radians().cos(), b.to_radians().cos()), _ => (UP, 0., -2.) };
            st.f.lights.push(Light { p, c: l.color * pw, dir, ci, co, soft: l.soft, fog: l.fog, gobo: l.gobo, ..Light::DEF });
        }
        for r in &s.rigs { self.rig(r, s, &heads, &feet, cam, t, dim, &mut st) }
        for (p, h) in &flames { st.f.vols.push(Vol { kind: 0, p: *p, r: h * if *h > 0.4 { 0.36 } else { 0.17 }, h: *h, c: v(1., 1., 1.) * 3.2, pw: 1., lean: pl.wind * (h * 0.25), seed: p.0 * 3.1 + p.2 }) }
        self.weather(s, pl, t, gt, cam, tgt, &heads, &feet, &mut st);
        if !s.cine.is_empty() {
            let first = s.actors.first().map(|a| a.who);
            let height = first.map(|w| match &self.cast[w].kind { Kind::Person(q) => q.h / 1.5, Kind::Beast(b) => (beast::height(b) / 0.9).max(0.5) }).unwrap_or(1.);
            s.cine.apply(&mut st, &crate::cinema::View { heads: &heads, first, height, cam, tgt, t, dim });
        }
        for x in &s.ext { x.draw(&mut st, &crate::ext::Now { heads: &heads, cam, tgt, t, dim }) }
        if let Some(k) = &s.clay {
            // a clay view, wiped in from the top: everything below the line is bare white clay
            let line = k.at(raw);
            if line < 1. {
                let f = (st.f.tgt - st.f.cam).norm();
                let r = f.cross(UP).norm();
                let u = r.cross(f);
                let tan = (st.f.fov.to_radians() * 0.5).tan();
                st.clay = Some((st.f.cam, f, u, tan, line));
                if line > 0.005 {
                    let wide = tan * self.render.0 as f32 / self.render.1 as f32;
                    let p = st.f.cam + (f + u * (tan * (1. - 2. * line))) * 0.3;
                    for (w, k) in [(0.0016f32, 3.0f32), (0.006, 0.45)] { st.f.sprites.push(Sprite { p: p - r * (wide * 0.33), to: p + r * (wide * 0.33), r: w * tan, c: v(1., 0.86, 0.55) * k, cover: 0. }) }
                }
            }
        }
        for (i, (t0, at, n, k)) in s.puff.iter().enumerate() { let dt = raw * s.slow - t0; crate::dhappa::puff(&mut st.f.sprites, *at, *n, dt, *k, i as i32);
            if dt >= 0. && dt < 2.2 { let g = 1. - (-4. * dt).exp(); st.f.vols.push(Vol { kind: 1, p: *at + n.norm() * (0.04 + 0.10 * g) - UP * (0.06 + 0.05 * g + 0.03 * dt), r: 0.05 + 0.13 * g + 0.02 * dt, h: 0.12 + 0.22 * g, c: v(0.20, 0.19, 0.17), pw: 0.75 * k * (1. - ss(0.2, 2.0, dt)), lean: v(0., 0., 0.), seed: 4. + i as f32 }) } }
        st.f.amb = st.f.amb * mix(0.25, 1., sat(dim));
        // strongest lights first: the renderer shares work for the first 15
        let near = tgt;
        st.f.lights.sort_by(|a, b| { let k = |l: &Light| if l.sun { 1e6 } else { l.c.0.max(l.c.2) / ((l.p - near).dot(l.p - near) + 0.3) }; k(b).total_cmp(&k(a)) });
        st.f.lights.truncate(15);
        if let Some(a) = self.art {
            st.f.amb = st.f.amb * a.amb * a.air;
            st.f.hemi = (st.f.hemi.0 * a.hemi, st.f.hemi.1);
            for (i, l) in st.f.lights.iter_mut().filter(|l| !l.sun).enumerate() { l.c = a.lamp(l.c, i == 0) }
        }
        // fades
        let dur = (s.f1 - s.f0) as f32 / self.fps;
        for (i, (k, d)) in s.fade.iter().enumerate() { if *k == 0 || *d <= 0. { continue } let q = if i == 0 { 1. - raw / d } else { (raw + 1. / self.fps - (dur - d)) / d }; let q = sat(q); if q > st.f.look.fade { st.f.look.fade = q; st.f.look.fade_c = [v(0., 0., 0.), v(0., 0., 0.), v(1., 1., 1.), v(0.45, 0.01, 0.01)][*k as usize] } }
        st
    }
    /// Who this actor looks like at this moment: themselves, or whoever they have turned into.
    fn shown(&self, a: &Actor, t: f32) -> &Kind { &self.cast[a.becomes.iter().rfind(|b| b.0 <= t).map(|b| b.1).unwrap_or(a.who)].kind }
    /// Head, feet and direction of someone, averaged over the moments around `t`, for a camera that doesn't bob along.
    fn steady(&self, s: &Shot, h: &(usize, V), f: &(usize, V, V, f32), t: f32, dur: f32) -> ((usize, V), (usize, V, V, f32)) {
        let Some(a) = s.actors.iter().find(|a| a.who == h.0) else { return (*h, *f) };
        let mut o = (v(0., 0., 0.), v(0., 0., 0.), v(0., 0., 0.));
        let n = 7;
        for i in 0..n {
            let t = (t + (i as f32 - 3.) * 0.12).clamp(0., dur);
            let (g, d, ..) = self.ground(s, a, t);
            let hd = match self.shown(a, t) { Kind::Person(q) => { let b = self.body(s, a, q, t, None, 0.); figure(q, &b.z, &b.p, b.o, b.f, &b.ov).head } Kind::Beast(b) => { let hh = beast::height(b) * a.scale.at(t); g + UP * (hh * 0.92) + d * (hh * 0.35) } };
            o = (o.0 + hd * (1. / n as f32), o.1 + g * (1. / n as f32), o.2 + d);
        }
        // someone who only turns on the spot turns inside the picture; the camera doesn't swing round with them
        let dir = if a.path.is_some() { o.2.norm() } else { self.ground(s, a, 0.).1 };
        ((h.0, o.0), (f.0, o.1, dir, f.3))
    }
    fn lens(&self, s: &Shot, t: f32, raw: f32, heads: &[(usize, V)], feet: &[(usize, V, V, f32)], st: &mut Stage) -> (V, V) {
        let c = &s.cam;
        let dur = (s.f1 - s.f0) as f32 / self.fps;
        // camera moves start and stop softly but keep an even pace between
        let soft = |x: f32| { let x = sat(x); let a = 0.16; let v0 = 1. / (1. - a); if x < a { v0 * x * x / (2. * a) } else if x > 1. - a { 1. - v0 * (1. - x) * (1. - x) / (2. * a) } else { v0 * (x - a * 0.5) } };
        let u = soft(raw / dur.max(0.01));
        // the picture follows the person, not every bob of the head
        let (heads0, feet0) = (heads, feet);
        let calm: Vec<_> = heads.iter().zip(feet).map(|(h, f)| self.steady(s, h, f, t, dur)).collect();
        let heads: Vec<(usize, V)> = calm.iter().map(|c| c.0).collect();
        let feet: Vec<(usize, V, V, f32)> = calm.iter().map(|c| c.1).collect();
        let (heads, feet) = (heads.as_slice(), feet.as_slice());
        let _ = feet0;
        let asp = self.render.0 as f32 / self.render.1 as f32;
        let mut fov = c.fov.at(raw);
        let (mut cam, mut tgt);
        let mut fh = 0.;
        if let Some(k) = &c.from {
            cam = k.at(raw);
            tgt = match (&c.at, &c.at_who) { (Some(a), _) => a.at(raw), (_, To::Who(w)) => heads.iter().find(|h| h.0 == *w).map(|h| h.1).unwrap_or(v(0., 1., 0.)), _ => v(0., 1., 0.) };
            if let Some(w) = c.follow { let o = feet.iter().find(|h| h.0 == w).map(|h| h.1).unwrap_or(v(0., 0., 0.)); cam += o; if c.at.is_some() { tgt += o } }
            if fov <= 0. { fov = 40. }
            cam = mixv(cam, tgt, if k.moves() { 0. } else { c.push * u });
        } else {
            // frame someone: height of the picture in heads or bodies
            let l: Vec<_> = c.on.iter().filter_map(|w| heads.iter().zip(feet).find(|h| h.0.0 == *w)).collect();
            if l.is_empty() { return (v(0., 1., 3.), v(0., 1., 0.)) }
            let kind = FRAMES[c.frame];
            if kind == "over" || kind == "pov" {
                let size = |i: usize| match &self.cast[l[i].0.0].kind { Kind::Person(q) => q.h / 1.5, Kind::Beast(b) => beast::height(b) / 1.2 } * l[i].1.3;
                let j = l.len() - 1;
                let me = l[j].0.1;
                let aim = if let (true, To::Nothing) = (kind == "pov", &c.at_who) { let a = s.actors.iter().find(|a| a.who == l[j].0.0); a.and_then(|a| self.spot(s, &now(&a.look, t, 0.35).1.to, heads0, t, me)).unwrap_or(me + l[j].1.2 * 3.) } else if kind == "pov" { self.spot(s, &c.at_who, heads, t, me).unwrap_or(me) } else { l[0].0.1 };
                let d = (aim - me).norm();
                let r = d.cross(UP).norm() * if c.side.at(raw) >= 0. { 1. } else { -1. };
                if fov <= 0. { fov = if kind == "pov" { 48. } else { 34. } }
                if kind == "pov" { cam = me + d * (0.17 * size(j)) + UP * (0.02 * size(j)); tgt = aim } else {
                    cam = me - d * (1.10 * size(j) * c.dist.at(raw)) + r * (0.29 * size(j)) + UP * (0.05 * size(j) + c.height.as_ref().map(|h| h.at(raw)).unwrap_or(0.));
                    tgt = aim - r * (0.05 * size(j)) - UP * (0.05 * size(j));
                    cam = mixv(cam, tgt, c.push * u);
                }
            } else {
            let n = l.len() as f32;
            let hd = l.iter().fold(v(0., 0., 0.), |a, x| a + x.0.1) * (1. / n);
            let ft = l.iter().fold(v(0., 0., 0.), |a, x| a + x.1.1) * (1. / n);
            let fwd = { let f = l.iter().fold(v(0., 0., 0.), |a, x| a + x.1.2); if v(f.0, 0., f.2).len() < 0.3 { v(l[0].1.2.2, 0., -l[0].1.2.0) } else { f.norm() } };
            let bh = l.iter().map(|x| match &self.cast[x.0.0].kind { Kind::Person(q) => q.h, Kind::Beast(b) => beast::height(b) * 1.05 } * x.1.3).fold(0., f32::max);
            let bh = bh.max((hd.1 - ft.1) * 1.05);
            let bsc = match &self.cast[l[0].0.0].kind { Kind::Person(q) => person::size(q).hs * 0.25 * l[0].1.3, Kind::Beast(b) => beast::height(b) * 0.30 * l[0].1.3 };
            let (h, aim) = match FRAMES[c.frame] { "eyes" => (bsc * 0.62, hd + UP * bsc * 0.05), "face" => (bsc * 1.55, hd), "close" => (bsc * 2.6, hd - UP * (bsc * 0.45)), "medium" => (bh * 0.56, hd - UP * (bh * 0.15)), "waist" => (bh * 0.74, hd - UP * (bh * 0.23)), "full" => (bh * 1.28, ft + UP * (bh * 0.50)), "wide" => (bh * 2.1, ft + UP * (bh * 0.72)), "far" => (bh * 4.6, ft + UP * (bh * 1.3)), _ => (bh * 2.4, ft + UP * (bh * 0.4)) };
            // people side by side need width too; so does a narrow picture of a wide animal
            let sp = l.iter().map(|x| { let d = x.0.1 - hd; v(d.0, 0., d.2).len() }).fold(0., f32::max) * 2.;
            let wide = match &self.cast[l[0].0.0].kind { Kind::Beast(b) if c.frame >= 3 => beast::height(b) * 1.5, _ => 0. };
            let h = h.max((sp + if n > 1. { bh * 0.42 } else { 0. } + wide) / asp.min(1.6)).max(if asp < 0.8 && c.frame < 5 { bsc * 1.35 / asp * (0.62 + 0.38 * c.frame as f32 / 4.) } else { 0. });
            if fov <= 0. { fov = if c.frame <= 2 { 26. } else if c.frame >= 6 { 38. } else { 32. } }
            fh = h;
            let d = h * 0.5 / (fov.to_radians() * 0.5).tan() * c.dist.at(raw);
            let a = c.side.at(raw).to_radians();
            let dir = v(fwd.0 * a.cos() + fwd.2 * a.sin(), 0., -fwd.0 * a.sin() + fwd.2 * a.cos());
            let el = match &c.angle { Some(k) => k.at(raw).clamp(-55., 80.).to_radians(), None => if FRAMES[c.frame] == "top" { 1.35f32 } else { 0.04 } };
            cam = aim + (dir * el.cos() + UP * el.sin()) * d;
            if let Some(k) = &c.height { cam.1 = aim.1 + k.at(raw) }
            tgt = aim;
            cam = mixv(cam, tgt, c.push * u);
            cam.1 = cam.1.max(ft.1.min(0.) + 0.06);
            }
        }
        // what stands close to the lens slides against the picture as the camera travels
        st.through = c.through.map(|(kind, side)| {
            let (mut dx, mut dy, mut grow) = (0f32, 0f32, 1f32);
            for m in &c.moves {
                let b = if m.t.1 < 0. { dur } else { m.t.1 };
                let q = soft((raw - m.t.0) / (b - m.t.0).max(0.01));
                match MOVES[m.what] { "truck_right" | "orbit_right" | "reveal_right" => dx -= 0.16 * m.k * (q - 0.5), "truck_left" | "orbit_left" | "reveal_left" => dx += 0.16 * m.k * (q - 0.5), "crane_up" => dy += 0.10 * m.k * (q - 0.3), "crane_down" => dy -= 0.10 * m.k * (q - 0.3), "dolly_in" | "creep_in" => grow += 0.16 * m.k * q, "dolly_out" => grow += 0.16 * m.k * (1. - q), _ => {} }
            }
            crate::through::Through { kind, side, dx, dy, grow }
        });
        // ---- techniques on top of the base picture
        let mut roll = 0.;
        let mut hand = 0f32;
        let mut kick = v(0., 0., 0.);
        for m in &c.moves {
            let (a, b) = (m.t.0, if m.t.1 < 0. { dur } else { m.t.1 });
            let x = (raw - a) / (b - a).max(0.01);
            let q = soft(x);
            let k = m.k;
            let f = tgt - cam;
            let d = f.len();
            let r = f.cross(UP).norm();
            let swing = |v0: V, an: f32| v0.rot(UP, -an);
            let after = |x: f32| { let x = sat(x); let p = 1. - x; 1. - p * p * p };
            // going closer also means going to the face
            let near = match MOVES[m.what] { "dolly_in" => 0.55 * q, "creep_in" => 0.25 * q, "zoom_in" => 0.7 * q, "snap_zoom" => act_curve(x), _ => 0. };
            if near != 0. && c.from.is_none() { if let Some(h) = c.on.first().and_then(|w| heads.iter().find(|h| h.0 == *w)) { tgt = mixv(tgt, h.1, near * k.clamp(0., 1.)) } }
            let f = if near != 0. { tgt - cam } else { f };
            match MOVES[m.what] {
                "dolly_in" => cam = cam + f * (0.34 * k * q),
                "creep_in" => cam = cam + f * (0.14 * k * q),
                "dolly_out" => cam = cam + f * (0.36 * k * (1. - q)),
                "truck_right" => { let o = r * (d * 0.42 * k * (q - 0.5)); cam += o; tgt += o * 0.72 }
                "truck_left" => { let o = r * (-d * 0.42 * k * (q - 0.5)); cam += o; tgt += o * 0.72 }
                "crane_up" => { cam += UP * (d * 0.62 * k * (q - 0.30)); cam.1 = cam.1.max(0.08) }
                "crane_down" => { cam += UP * (d * 0.62 * k * (0.70 - q)); cam.1 = cam.1.max(0.08) }
                "orbit_right" => cam = tgt - swing(f, -0.85 * k * (q - 0.5)),
                "orbit_left" => cam = tgt - swing(f, 0.85 * k * (q - 0.5)),
                "pan_right" => tgt = cam + swing(f, -0.55 * k * (1. - after(x))),
                "pan_left" => tgt = cam + swing(f, 0.55 * k * (1. - after(x))),
                "tilt_up" => tgt += UP * (d * -0.55 * k * (1. - after(x))),
                "tilt_down" => tgt += UP * (d * 0.55 * k * (1. - after(x))),
                "zoom_in" => fov /= 1. + 0.45 * k * q,
                "zoom_out" => fov /= 1. + 0.45 * k * (1. - q),
                "snap_zoom" => fov /= 1. + 0.75 * k * act_curve(x),
                "dolly_zoom" => { let z = if k >= 0. { 1. + 1.1 * k * q } else { 1. / (1. - 1.1 * k * q) }; cam = tgt - f * z; fov = 2. * ((fov.to_radians() * 0.5).tan() / z).atan().to_degrees() }
                "whip_pan" => if let Some(p) = self.spot(s, &m.to, heads, t, cam) { let w = act_curve(x); let g = p - cam; tgt = cam + (f.norm() * (1. - w) + g.norm() * w).norm() * mix(d, g.len(), sat(w)); let fast = (sat(x) * std::f32::consts::PI).sin(); st.f.look.edge_blur += 2.2 * fast }
                "dutch" => roll += 13. * k * if m.t.1 < 0. && a <= 0. { 0.55 + 0.45 * q } else { act_curve(x) },
                "handheld" => hand += 1.5 * k,
                "reveal_right" => { let o = r * (-d * 0.55 * k * (1. - after(x * 0.96))); cam += o; tgt += o * 0.80 }
                "reveal_left" => { let o = r * (d * 0.55 * k * (1. - after(x * 0.96))); cam += o; tgt += o * 0.80 }
                "follow" => { let w = match m.to { To::Who(w) => Some(w), _ => c.on.first().copied() }; if let (Some(w), true) = (w, c.from.is_some()) { if let (Some(h), Some(f)) = (heads0.iter().find(|h| h.0 == w), feet0.iter().find(|f| f.0 == w)) { let o = self.steady(s, h, f, (t - 0.12).max(0.), dur).1.1 - self.steady(s, h, f, 0., dur).1.1; cam += o * k; tgt += o * k } } }
                // a blow: the camera is knocked and swings back
                _ => if x > 0. { let e = (-6.5 * (raw - a)).exp(); let w = ((raw - a) * 34.).sin() * e; kick += (UP * (0.050 * w) + r * (0.032 * ((raw - a) * 27.).cos() * e) - f.norm() * (0.06 * e)) * (k * d.min(4.)); roll += 2.6 * k * w }
            }
        }
        cam += kick * 0.4;
        tgt += kick;
        // turn the picture so the subject sits off the middle
        if c.aim.len() > 0. { let f = (tgt - cam).norm(); let r = f.cross(UP).norm(); let up = r.cross(f); let d = (tgt - cam).len() * (fov.to_radians() * 0.5).tan(); tgt = tgt - r * (c.aim.0 * d * asp) - up * (c.aim.1 * d) }
        // a hand holds the camera
        let mut sh = c.shake + hand;
        for x in &s.fx { if let Fx::Shake { t: a, k, dur } = x { sh += k * 6. * ss(*a - 0.02, *a, t) * (1. - sat((t - a) / dur)).powi(2) } }
        let d = (tgt - cam).len();
        let sd = s.f0 as f32;
        let w = |f: f32, k: f32| fbm(v(raw * f + sd * 0.37, k, 0.), 3) - 0.5;
        let f = if sh > 1. { 9. } else { 0.9 };
        let f = if hand > 0. && sh < 6. { 1.5 } else { f };
        let j = v(w(f, 1.), w(f, 5.), w(f, 9.)) * (0.045 * sh * d);
        cam += j * 0.35;
        tgt += j;
        st.f.cam = cam;
        st.f.tgt = tgt;
        st.f.fov = fov;
        st.f.roll = roll + c.roll.at(raw) + w(0.7, 13.) * sh * 1.6;
        if c.flat > 0. { st.f.ortho = c.flat; } else if fh > 0. && false { st.f.ortho = 0. }
        let fd = if !c.rack.is_empty() { let (a, b, w) = now(&c.rack, raw, 0.55); let g = |b: &Beat1| self.spot(s, &b.to, heads, t, cam).map(|p| (p - cam).dot((tgt - cam).norm())).unwrap_or(d); mix(g(a), g(b), w) } else { match (&c.focus_m, &c.focus) { (Some(k), _) => k.at(raw), (_, To::Nothing) => (tgt - cam).len(), (_, q) => self.spot(s, q, heads, t, cam).map(|p| (p - cam).dot((tgt - cam).norm())).unwrap_or(d) } };
        st.f.focus = fd.max(0.05);
        // same softness on every lens: blur grows with closeness
        st.f.dof = if c.flat > 0. { 0. } else { c.blur * 0.030 * (fd * 0.35).min(1.2) };
        (cam, tgt)
    }
    fn rig(&self, r: &Rig, s: &Shot, heads: &[(usize, V)], feet: &[(usize, V, V, f32)], cam: V, t: f32, dim: f32, st: &mut Stage) {
        let Some(h) = self.spot(s, &r.on, heads, t, cam) else { return };
        let k = feet.iter().find(|f| matches!(r.on, To::Who(w) if w == f.0)).map(|f| f.3).unwrap_or(1.);
        let body = match r.on { To::Who(w) => match &self.cast[w].kind { Kind::Person(q) => q.h / 1.5, Kind::Beast(b) => (beast::height(b) / 0.9).max(0.5) }, _ => 1. } * k;
        let to = { let d = cam - h; v(d.0, 0., d.2).norm() };
        let rt = to.cross(UP).norm() * r.side;
        let pw = r.power.at(t) * dim * body * body;
        let c = |d: V| r.color.unwrap_or(d);
        let mut l = |p: V, cc: V, soft: f32| st.f.lights.push(Light { p: h + p * body, c: cc * pw, soft, ..Light::DEF });
        let (warm, cool) = (v(1., 0.80, 0.60), v(0.62, 0.78, 1.));
        match RIGS[r.name] {
            "soft" => { l(to * 1.05 + rt * 0.80 + UP * 0.55, c(v(1., 0.90, 0.78)) * 2.2, 8.); l(to * 1.2 - rt * 0.9 + UP * 0.05, v(0.86, 0.90, 1.) * 0.55, 0.); l(-to * 0.8 - rt * 0.6 + UP * 0.6, cool * 0.9, 0.) }
            "horror" => { l(to * 0.62 + rt * 0.60 + UP * 0.34, c(warm) * 0.62, 14.); l(to * 0.8 - rt * 0.6 - UP * 0.05, v(1., 0.80, 0.64) * 0.10, 0.); l(-to * 0.55 - rt * 0.60 + UP * 0.40, cool * 0.75, 0.) }
            "side" => { l(rt * 1.0 + to * 0.12 + UP * 0.18, c(warm) * 1.7, 12.); l(-rt * 0.9 - to * 0.3 + UP * 0.3, cool * 0.30, 0.) }
            "under" => { l(to * 0.45 - UP * 0.55, c(v(1., 0.62, 0.34)) * 0.70, 12.); l(-to * 0.6 + rt * 0.5 + UP * 0.4, cool * 0.45, 0.) }
            "rim" => { l(-to * 0.75 + rt * 0.65 + UP * 0.45, c(cool) * 2.6, 0.); l(-to * 0.75 - rt * 0.65 + UP * 0.35, c(cool) * 1.7, 0.); l(to * 1.1 + rt * 0.3 + UP * 0.1, v(0.8, 0.85, 1.) * 0.10, 0.) }
            "back" => { l(-to * 1.1 + UP * 0.7, c(v(1., 0.92, 0.80)) * 4.5, 14.); l(to * 1.2 + UP * 0.2, v(0.8, 0.88, 1.) * 0.16, 0.) }
            "hero" => { l(to * 0.9 + rt * 0.95 + UP * 0.80, c(warm) * 2.2, 12.); l(-to * 0.8 - rt * 0.75 + UP * 0.5, cool * 2.6, 0.); l(-to * 0.8 + rt * 0.75 + UP * 0.3, v(1., 0.6, 0.35) * 1.2, 0.); l(to * 1.2 - rt * 0.6, v(0.8, 0.86, 1.) * 0.20, 0.) }
            _ => { l(to * 1.5 + UP * 0.6, c(v(1., 0.98, 0.95)) * 2.6, 0.) }
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn weather(&self, s: &Shot, pl: &PlaceDef, t: f32, gt: f32, cam: V, tgt: V, heads: &[(usize, V)], feet: &[(usize, V, V, f32)], st: &mut Stage) {
        let fw = (tgt - cam).norm();
        let gl = st.f.amb;
        // falling things live in boxes that wrap around the camera
        let wrap = |i: i32, sz: V, vel: V, sd: i32| { let h = |k| hash(i, k, sd); let b = cam + fw * (sz.2 * 0.42) - sz * 0.5; let p = v(h(1) * sz.0, h(2) * sz.1, h(3) * sz.2) + vel * gt; let m = |x: f32, b: f32, z: f32| b + (x - b).rem_euclid(z); v(m(p.0, b.0, sz.0), m(p.1, b.1, sz.1), m(p.2, b.2, sz.2)) };
        for x in &s.fx {
            match x {
                Fx::Firework(f)=>f.draw(t,&mut st.f),
                Fx::Rain { k } => { let c_ = gl * 1.3 + v(0.055, 0.065, 0.08); for (n, sz, r, a) in [(420, v(5., 5., 6.), 0.0011, 0.55), (900, v(16., 10., 18.), 0.0022, 0.42)] { for i in 0..(n as f32 * k) as i32 { let vel = pl.wind * 2. - UP * (8.5 + 1.5 * hash(i, 9, 71)); let p = wrap(i, sz, vel, 70); if p.1 < 0. { continue } st.f.sprites.push(Sprite { p, to: p - vel * 0.022, r, c: c_ * a, cover: 0.12 }) } }
                    // drops bursting on the ground
                    for i in 0..(160. * k) as i32 { let q = (gt * 3. + hash(i, 1, 72)).fract(); let n = (gt * 3. + hash(i, 1, 72)).floor() as i32; let b = cam + fw * 4.; let p = v(b.0 + (hash(i, n, 73) - 0.5) * 9., 0.012, b.2 + (hash(i, n, 74) - 0.5) * 9.); let r = 0.012 + 0.05 * q; for j in 0..4 { let a = j as f32 * 1.57 + i as f32; let d = v(a.cos(), 0., a.sin()); st.f.sprites.push(Sprite { p: p + d * r + UP * (0.05 * q * (1. - q) * 4.), to: p + d * (r + 0.012) + UP * (0.05 * q * (1. - q) * 4.), r: 0.0016, c: c_ * (0.8 * (1. - q)), cover: 0. }) } } }
                Fx::Snow { k } => for i in 0..(900. * k) as i32 { let w = 0.25 * (gt * 0.8 + i as f32).sin(); let p = wrap(i, v(11., 7., 12.), pl.wind - UP * (0.55 + 0.4 * hash(i, 9, 75)), 76) + v(w, 0., w * 0.6); if p.1 > 0. { st.f.sprites.push(Sprite { p, to: p, r: 0.004 + 0.007 * hash(i, 5, 75), c: (st.f.amb * 1.4 + pl.sky.sunc * (pl.sky.power * 0.22)) * 1.0, cover: 0.85 }) } },
                Fx::Dust { k, c } => for i in 0..(220. * k) as i32 { let w = v((gt * 0.31 + i as f32).sin(), (gt * 0.23 + i as f32 * 1.7).sin() * 0.6, (gt * 0.27 + i as f32 * 2.3).cos()) * 0.10; let p = wrap(i, v(4., 3., 5.), v(0.02, -0.01, 0.01), 77) + w; st.f.parts.push(Part { p, r: 0.0010 + 0.0022 * hash(i, 5, 77).powi(2), c: *c * (0.10 + 0.25 * hash(i, 6, 77)) }) },
                Fx::Embers { k, at, c } => for i in 0..(150. * k) as i32 { let h = |q| hash(i, q, 78); let life = 2.2 + 2. * h(1); let a = (gt + h(2) * life).rem_euclid(life); let b = at.unwrap_or(v(cam.0 + fw.0 * 3.5, 0., cam.2 + fw.2 * 3.5)); let sp = if at.is_some() { 0.35 } else { 4. }; let p = b + v((h(3) - 0.5) * sp, 0.1 + a * (0.65 + 0.5 * h(4)), (h(5) - 0.5) * sp) + pl.wind * (a * 0.6) + v((a * 3. + h(6) * 9.).sin(), 0., (a * 2.6 + h(7) * 9.).cos()) * (0.07 * a); st.f.parts.push(Part { p, r: 0.0022 + 0.0030 * h(8), c: *c * (2.6 * (1. - a / life).powf(0.6) * (0.6 + 0.4 * (gt * 14. + i as f32).sin())) }) },
                Fx::Flies { k, c } => for i in 0..(40. * k) as i32 { let q = i as f32; let p = wrap(i, v(8., 1.8, 9.), v(0., 0., 0.), 79) + v((gt * 0.6 + q).sin(), (gt * 0.8 + q * 2.).sin() * 0.4, (gt * 0.5 + q * 3.).cos()) * 0.35; let b = ss(0.2, 0.9, (gt * 1.6 + q * 2.4).sin()); st.f.parts.push(Part { p, r: 0.008, c: *c * (1.6 * b) }) },
                Fx::Bubbles { k } => for i in 0..(70. * k) as i32 { let p = wrap(i, v(5., 4., 6.), UP * (0.25 + 0.25 * hash(i, 9, 80)), 80) + v((gt * 1.7 + i as f32).sin() * 0.05, 0., 0.); st.f.sprites.push(Sprite { p, to: p, r: 0.006 + 0.016 * hash(i, 5, 80).powi(2), c: gl * 1.2 + v(0.03, 0.05, 0.06), cover: 0.12 }) },
                Fx::Leaves { k, c } => for i in 0..(60. * k) as i32 { let q = i as f32; let p = wrap(i, v(8., 4., 9.), pl.wind * 1.6 - UP * (0.45 + 0.3 * hash(i, 9, 81)), 81) + v((gt * 1.6 + q).sin(), 0., (gt * 1.3 + q).cos()) * 0.22; if p.1 < 0.02 { continue } let a = gt * (2. + 2. * hash(i, 4, 81)) + q; let d = v(a.cos(), 0.5 * (a * 1.3).sin(), a.sin()) * 0.024; st.f.sprites.push(Sprite { p: p - d, to: p + d, r: 0.011, c: *c * (0.35 + 0.65 * (0.5 + 0.5 * a.sin())) * (gl.0 + pl.sky.power * 0.4), cover: 1. }) },
                Fx::Fire { at, size, on } => { if t < on.0 || t >= on.1 { continue } let Some(p) = self.spot(s, at, feet_as_heads(feet).as_slice(), t, cam) else { continue }; let g = sat((t - on.0) / 0.4); let h = size * g; st.f.vols.push(Vol { kind: 0, p, r: h * 0.36, h, c: v(1., 1., 1.) * 3., pw: 1., lean: pl.wind * (h * 0.4), seed: 3. }); st.f.lights.push(Light { p: p + UP * (h * 0.55), c: v(1., 0.46, 0.15) * (5.5 * h * h * (1. + 0.12 * (noise(v(gt * 7., 0., 0.)) - 0.5) * 4.)), soft: 7., fog: 0.010, skip: h * 0.4, ..Light::DEF }) }
                Fx::Smoke { at, size, c, k, on } => { if t < on.0 || t >= on.1 { continue } if let Some(p) = self.spot(s, at, feet_as_heads(feet).as_slice(), t, cam) { let lit = st.f.amb * 1.3 + pl.sky.sunc * (pl.sky.power * 0.35); st.f.vols.push(Vol { kind: 1, p, r: size * 0.42, h: *size, c: *c * lit, pw: *k * sat((t - on.0) / 0.6), lean: pl.wind * (size * 0.5), seed: 5. }) } }
                Fx::Glow { at, size, c, k } => if let Some(p) = self.spot(s, at, heads, t, cam) { let q = k.at(t); if q > 0. { st.f.vols.push(Vol { kind: 2, p: p - UP * (size * 0.5), r: size * 0.5, h: *size, c: *c * 3., pw: q, lean: v(0., 0., 0.), seed: 1. }); st.f.lights.push(Light { p, c: *c * (1.8 * q), soft: 0., fog: 0.02, ..Light::DEF }) } },
                Fx::Aura { who, c, k } => { let (Some(f), Some(h)) = (feet.iter().find(|f| f.0 == *who), heads.iter().find(|f| f.0 == *who)) else { continue }; let q = k.at(t); if q <= 0. { continue } let hh = (h.1.1 - f.1.1).max(0.3); st.f.vols.push(Vol { kind: 0, p: f.1 - UP * 0.05, r: hh * 0.36, h: hh * 1.55, c: *c * 1.5, pw: q * 0.45, lean: v(0., 0., 0.), seed: 9. }); let back = (h.1 - cam).norm(); st.f.lights.push(Light { p: mixv(f.1, h.1, 0.6) + back * 0.75, c: *c * (3.4 * q), soft: 0., fog: 0.03, ..Light::DEF }); st.f.lights.push(Light { p: f.1 + UP * 0.15 - back * 0.6, c: *c * (0.9 * q), soft: 0., ..Light::DEF });
                    for i in 0..(90. * q) as i32 { let e = |j| hash(i, j, 82); let a = (gt * (0.5 + 0.5 * e(1)) + e(2)).fract(); let an = e(3) * 6.283 + a * 1.5; let r = hh * (0.24 + 0.22 * e(4)); st.f.parts.push(Part { p: f.1 + v(an.cos() * r, a * hh * 1.7, an.sin() * r), r: 0.0028 + 0.0032 * e(5), c: *c * (3.2 * (1. - a) * q) }) } }
                Fx::Lightning { t: l } => for a in l { let q = t - a; if !(0. ..0.55).contains(&q) { continue } let b = [1f32, 0.15, 0.8, 0.45, 0.2, 0.08][((q * 12.) as usize).min(5)]; st.lit_sky += b * 2.6; st.f.lights.push(Light { dir: v(-0.35, 0.75, 0.55).norm(), c: v(0.72, 0.82, 1.) * (3.4 * b), sun: true, soft: 40., ..Light::DEF }); st.f.amb = st.f.amb + v(0.20, 0.24, 0.32) * b },
                Fx::Flash { t: a, c } => { let q = t - a; if (0. ..0.35).contains(&q) { st.f.look.fade = (1. - q / 0.35).powi(2) * 0.95; st.f.look.fade_c = *c } }
                Fx::Sparks { at, t: a, c, k } => { let q = t - a; if !(0. ..1.2).contains(&q) { continue } let Some(p) = self.spot(s, at, heads, t, cam) else { continue }; for i in 0..(90. * k) as i32 { let e = |j| hash(i, j, 83) - 0.5; let d = v(e(1), e(2) + 0.35, e(3)).norm() * (1.4 + 3.2 * (e(4) + 0.5)); let pos = |x: f32| p + d * x * (1. - 0.3 * x) - UP * (4.9 * x * x); let b = 2.8 * sat(1. - q / (0.4 + 0.8 * (e(5) + 0.5))); if b > 0. && pos(q).1 > 0. { st.f.sprites.push(Sprite { p: pos(q), to: pos((q - 0.02).max(0.)), r: 0.0022, c: *c * b, cover: 0. }) } } if q < 0.15 { st.f.lights.push(Light { p, c: *c * (4. * (1. - q / 0.15)), soft: 0., ..Light::DEF }) } }
                Fx::Shake { .. } => {}
            }
        }
    }
    fn errand(&self, b: &Beat1, i: usize, g: &Fig, hd: &face::Head, z: &Size, t: f32, to: Option<V>, groups: &[Group], them: Option<&(usize, Fig, Size)>) -> Option<Hand> {
        let sg = if i == 0 { 1. } else { -1. };
        let arm = z.ua + z.fa;
        let sho = g.sho[i];
        let (s, f) = (g.side * sg, g.f);
        let h = |pos: V, f: V, n: V, c: f32, spread: f32| Some(Hand { pos, f: f.norm(), n: n.norm(), curl: grip(c), spread, thumb: if c > 1. { -2. } else { 0.5 } });
        match b.what.as_str() {
            "wave" => { let w = (t * 9.).sin(); h(sho + (s * (0.42 + 0.10 * w) + UP * 0.55 + f * 0.38) * arm, UP + s * (0.45 * w), f, 0.0, 0.09) }
            "point" | "give" | "reach" | "stop" => {
                let d = to.map(|p| (p - sho).norm()).unwrap_or(f);
                let far = to.map(|p| (p - sho).len()).unwrap_or(9.);
                let r = d.cross(UP).norm() * sg;
                match b.what.as_str() {
                    "point" => { let mut q = h(sho + d * (arm * 0.93), d, -UP - r * 0.3, 0.0, 0.0).unwrap(); q.curl = [0.7, -0.05, 1.35, 1.40, 1.42]; q.thumb = -2.; Some(q) }
                    "reach" => h(sho + d * (arm * 0.97).min((far - 0.16 * z.hand).max(0.15)), d, -UP + r * -0.4, 0.12, 0.06),
                    "give" => h(sho + (d - UP * 0.25).norm() * (arm * 0.80), d + UP * 0.05, UP - r * 0.2, 0.15, 0.03),
                    _ => h(sho + d * (arm * 0.86), UP + d * 0.25, d, 0.0, 0.05),
                }
            }
            // open palm laid flat on whatever lies between the shoulder and the named point
            "palm" => {
                let p = to?;
                let d = v(p.0 - sho.0, 0., p.2 - sho.2).norm();
                let (at, nn) = crate::dhappa::hit(groups, p - d * 0.55, d)?;
                let up = (UP - nn * nn.1).norm();
                let up = up.rot(nn, -0.22 * sg);
                let mut q = h(at + nn * (0.0175 * z.hand) - up * (0.062 * z.hand), up, -nn, 0.0, 0.17).unwrap();
                q.curl = [-0.05, 0.02, 0.0, 0.02, 0.04]; q.thumb = 0.;
                Some(q)
            }
            // hands held: both meet at the named point
            "clasp" => {
                let p = to?;
                let d = (p - sho).norm();
                let ax = g.side * sg;
                Some(Hand { pos: p - d * (0.045 * z.hand) + ax * (0.010 * z.hand), f: d, n: -ax, curl: [0.45, 0.72, 0.78, 0.82, 0.86], spread: 0.01, thumb: 0.35 })
            }
            // ---- touching someone: the hand is placed on their body, not just sent toward them
            "shoulder" | "back" | "embrace" | "head" => {
                let p = to?;
                let flat = |a: V| v(a.0, 0., a.2).norm();
                let (at, nn, fd) = match them {
                    Some((_, o, oz)) => {
                        let k = oz.k * oz.wide;
                        match b.what.as_str() {
                            // from close by the arm goes round them to the far shoulder; fingers hang over the front
                            "shoulder" => { let near = if (o.sho[0] - sho).len() < (o.sho[1] - sho).len() { 0 } else { 1 }; let j = if (o.sho[near] - sho).len() < 0.45 * arm { 1 - near } else { near }; let at = o.sho[j] + UP * (0.048 * oz.k); (at, UP, flat(o.fwd * 1.0 + flat(at - sho) * 0.35)) }
                            "head" => { let at = o.head + UP * (0.112 * oz.hs); (at, UP, flat(at - sho)) }
                            // on their back; for an embrace the right arm sits higher than the left and both reach a little past the middle
                            w => { let h = if w == "back" { 0.85 } else if i == 0 { 0.92 } else { 0.45 }; let over = if w == "back" { 0.05 } else { -0.035 }; let mine = (sho - o.chest).dot(o.side).signum(); let at = mixv(o.pelvis, o.chest, h) - o.fwd * (0.112 * k) + o.side * (mine * over * oz.k); (at, -o.fwd, flat(-s + f * 0.25) + UP * 0.2) }
                        }
                    }
                    // an animal or a plain point
                    None => (p + UP * 0.08, UP, flat(p - sho)),
                };
                // lay the hand on the real surface there if it is already built
                let at = crate::dhappa::hit(groups, at + nn * 0.14, -nn).map(|x| x.0).filter(|x| (*x - at).len() < 0.09).unwrap_or(at);
                let fd = (fd - nn * fd.dot(nn)).norm();
                let pat = if b.what == "head" { nn * (0.016 * (t * 9.).sin().max(0.)) } else { v(0., 0., 0.) };
                let mut q = h(at + nn * (0.017 * z.hand) - fd * (0.060 * z.hand) + pat, fd, -nn, 0.12, 0.05).unwrap();
                q.thumb = 0.3;
                Some(q)
            }
            // holding hands: both people's hands meet half-way at hip height
            "hand" => {
                let p = to?;
                let meet = match them { Some((_, o, _)) => { let j = if (o.sho[0] - sho).len() < (o.sho[1] - sho).len() { 0 } else { 1 }; let m = (sho + o.sho[j]) * 0.5; v(m.0, (g.pelvis.1 + o.pelvis.1) * 0.5 - 0.07 * z.k, m.2) } None => p };
                let d = (meet - sho).norm();
                Some(Hand { pos: meet - d * (0.055 * z.hand), f: d, n: -s, curl: [0.45, 0.72, 0.78, 0.82, 0.86], spread: 0.01, thumb: 0.35 })
            }
            // a punch that lands: the fist stops with the knuckles on the face
            "jab" => {
                let mut p = match them { Some((_, o, oz)) => { let d = sho - o.head; o.head + v(d.0, 0., d.2).norm() * (0.100 * oz.hs) - UP * (0.025 * oz.hs) } None => to? };
                // someone much taller is hit as high as the fist can go
                p.1 = p.1.min(sho.1 + 0.20 * arm);
                let d = (p - sho).norm();
                let n = (-UP + d * d.1).norm();
                let mut q = h(p - d * (0.085 * z.hand), d, n, 1.35, 0.).unwrap();
                q.thumb = 0.5;
                Some(q)
            }
            "thumbs_up" => { let mut q = h(sho + (s * 0.10 - UP * 0.10 + f * 0.62) * arm, f, -s, 1.3, 0.).unwrap(); q.curl[0] = -0.1; q.thumb = 0.; Some(q) }
            // one finger on the lips
            "shush" => {
                let tip = hd.world(v(0.004, -0.050, 0.112));
                let f = (hd.u * 0.98 + hd.r * (sg * 0.16)).norm();
                let n = (hd.r * (sg * 0.9) - hd.f * 0.35).norm();
                let mut sd = f.cross(n); if i != 0 { sd = -sd }
                let mut q = h(tip - f * (0.170 * z.hand) - sd * (0.030 * z.hand), f, n, 1.3, 0.).unwrap();
                q.curl = [0.75, -0.02, 1.38, 1.42, 1.44]; q.thumb = -2.;
                Some(q)
            }
            "fist" => { let p = g.hands[i]; h(p.pos, p.f, p.n, 1.2, 0.) }
            "open" => { let p = g.hands[i]; h(p.pos, p.f, p.n, 0., 0.10) }
            "hip" => h(g.hip[i] + s * (0.085 * z.k) + UP * (0.075 * z.k) + f * (0.02 * z.k), f * 0.5 - s * 0.45 - UP * 0.7, -s + f * -0.4, 0.35, 0.02),
            "chin" => h(hd.world(v(-sg * 0.030, -0.120, 0.090)), hd.u * 0.8 - hd.r * (sg * 0.35), -hd.f, 0.8, 0.0),
            "chest" => h(g.chest + g.fwd * (0.125 * z.k * z.wide) + s * (0.07 * z.k), -s * 0.95 + UP * 0.25, -g.fwd, 0.1, 0.03),
            "ear" => h(hd.world(v(-sg * 0.105, -0.060, 0.010)) , hd.u * 0.9 + hd.f * 0.1 + hd.r * (sg * 0.15), hd.f * 0.75 - s * 0.6, 0.22, 0.02),
            "eyes" => h(hd.world(v(-sg * 0.085, -0.055, 0.105)), hd.u * 0.75 - s * 0.55, -hd.f, 0.12, 0.02),
            "raise" => h(sho + (s * 0.12 + UP * 0.95 + f * 0.12) * arm, UP, f, 0.0, 0.05),
            "count1" | "count2" | "count3" => { let n = b.what.as_bytes()[5] - b'0'; let mut q = h(sho + (s * 0.16 + UP * 0.18 + f * 0.62) * arm, UP + f * 0.06, f, 1.2, 0.08).unwrap(); for j in 0..n as usize { q.curl[j + 1] = 0.02 } q.thumb = -3.; Some(q) }
            _ => None,
        }
    }
    /// Things a person would only see after rendering. `(shot, message)`.
    pub fn check(&self) -> Vec<String> {
        let through = self.through();
        let mut o = vec![];
        for (i, s) in self.shots.iter().enumerate() {
            let nm = if s.id.is_empty() { format!("shot {}", i + 1) } else { format!("shot {} \"{}\"", i + 1, s.id) };
            let dur = (s.f1 - s.f0) as f32 / self.fps;
            let mut seen = std::collections::BTreeSet::new();
            let mut cut_seen = std::collections::BTreeSet::new();
            let mut say = |m: String| { if s.ok.iter().any(|k| OK_WORDS[*k].iter().any(|w| m.contains(w))) { return } if seen.insert(m.clone()) { o.push(format!("{nm}: {m}")) } };
            self.motion_check(s, dur, &mut say);
            self.arm_check(s, dur, &mut say);
            self.hit_check(s, &mut say);
            for (si, m) in &self.move_notes { if *si == i { say(m.clone()) } }
            for (si, m) in &through { if *si == i { say(m.clone()) } }
            for a in &s.actors { if let Some(p) = &a.path { let h = match &self.cast[a.who].kind { Kind::Person(q) => q.h, Kind::Beast(b) => beast::height(b) * 1.6 }; let sp = p.speed(); if sp > h * 4.2 { say(format!("{} covers {:.1} m in {:.1} s: too fast to look real. Give it more time or a shorter way", self.cast[a.who].name, p.total(), p.t1 - p.t0)) } else if sp < 0.25 * h && p.total() > 0.3 { say(format!("{} walks at {sp:.2} m/s, which looks like sliding. Shorten the time", self.cast[a.who].name)) } } if let Some(x) = a.talk.iter().find(|x| x.0 >= dur || x.1 > dur + 0.3) { say(format!("{} is still talking at {:.1} s, but the shot ends at {dur:.1} s. Make the shot longer or the span shorter", self.cast[a.who].name, x.1)) } for l in [&a.pose, &a.feel, &a.look, &a.arm[0], &a.arm[1]] { if let Some(b) = l.iter().find(|b| b.t >= dur) { say(format!("{} has something at {} s, but the shot ends at {dur:.1} s", self.cast[a.who].name, b.t)) } } }
            for k in 0..5 {
                let fr = s.f0 + ((s.f1 - 1 - s.f0) as f32 * k as f32 / 4.) as i32;
                let st = self.stage(fr);
                let f = &st.f;
                let at = (fr - s.f0) as f32 / self.fps;
                let d = map(&st, f.cam);
                if f.ortho <= 0. && d.0 < 0.04 { say(format!("the camera is inside or touching something at {at:.1} s ({})", self.owner(&st, d.2))) }
                let fw = (f.tgt - f.cam).norm();
                let r = fw.cross(UP).norm();
                let u = r.cross(fw);
                let th = (f.fov.to_radians() * 0.5).tan();
                let asp = self.render.0 as f32 / self.render.1 as f32;
                let mut any = s.actors.is_empty() || st.heads.is_empty();
                for (hi, h) in st.heads.iter().enumerate() {
                    let q = h.pos - f.cam;
                    let z = q.dot(fw);
                    let (x, y) = if f.ortho > 0. { (q.dot(r) / (f.ortho * asp), q.dot(u) / f.ortho) } else { (q.dot(r) / (z * th * asp), q.dot(u) / (z * th)) };
                    let inside = z > 0.05 && x.abs() < 1. && y.abs() < 1.;
                    if inside {
                        any = true;
                        // is something standing in front of the face?
                        let dir = q.norm();
                        let mut t = 0.05;
                        let end = q.len() - 0.17 * h.s;
                        if h.f.dot(-dir) < -0.15 { t = end }
                        while t < end { let m = map(&st, f.cam + dir * t); if m.0 < 0.004 { if s.cam.frame < 6 && m.2 != 1000 + hi as i16 && s.power.is_empty() { say(format!("something covers a face at {at:.1} s ({})", self.owner(&st, m.2))) } break } t += m.0.max(0.01) }
                    }
                    // cut off by the edge of the picture
                    let moves = s.cam.moves.iter().any(|m| matches!(MOVES[m.what], "pan_left" | "pan_right" | "tilt_up" | "tilt_down" | "reveal_left" | "reveal_right" | "whip_pan" | "follow"));
                    if z > 0.3 && f.ortho <= 0. && !moves && s.cam.frame != 8 && FRAMES[s.cam.frame] != "pov" {
                        let (rx, ry) = (0.11 * h.s / (z * th * asp), 0.12 * h.s / (z * th));
                        // how much of the head's width or height is outside
                        let outx = ((x.abs() + rx - 1.) / (2. * rx)).clamp(0., 1.);
                        let outy = ((y + ry - 1.) / (2. * ry)).clamp(0., 1.);
                        let tight = s.cam.from.is_none() && s.cam.frame <= 2;
                        let big = if tight { 0.45 } else { 0.22 };
                        if x.abs() < 1. + rx && y.abs() < 1. + ry && (outx > big || outy > big) { let who = s.actors.iter().filter(|a| matches!(self.cast[a.who].kind, Kind::Person(_))).map(|a| (self.ground(s, a, at).0, a.who)).min_by(|a, b| { let d = |p: V| v(p.0 - h.pos.0, 0., p.2 - h.pos.2).len(); d(a.0).total_cmp(&d(b.0)) }).map(|x| self.cast[x.1].name.clone()).unwrap_or("someone".into()); if cut_seen.insert(who.clone()) { say(format!("{who}'s head is cut off at the {} of the picture at {at:.1} s", if outx > outy { "side" } else { "top" })) } }
                    }
                    // another solid thing inside the head
                    for (j, g) in st.solids.iter().enumerate() { if !g.endless() && !g.worn && g.r > 0.12 && (g.c - h.pos).len() < g.r + 0.05 && g.d(h.pos) < -0.02 { say(format!("a head is inside a {} at {at:.1} s", self.mat_name(g.mat, j))) } }
                }
                for (who, whom, miss) in &st.short { say(format!("{}'s hand cannot reach {} at {at:.1} s ({miss:.1} m short). Stand them 0.3 to 0.6 m apart, or drop the touch", self.cast[*who].name, self.cast[*whom].name)) }
                for (who, hips, held) in &st.sits { if !held { say(format!("{} sits on nothing at {at:.1} s. Put a stool, chair, bed or charpai under them (at [{:.1}, 0, {:.1}]), or use the pose \"floor\"", self.cast[*who].name, hips.0, hips.2)) } }
                for (who, mid) in &st.middles { if let Some(g) = st.solids.iter().find(|g| !g.endless() && !g.worn && g.r > 0.15 && (g.c - *mid).len() < g.r && g.d(*mid) < -0.04) { say(format!("{} stands inside a {} at {at:.1} s. Move them, or move the thing", self.cast[*who].name, self.mat_name(g.mat, 0))) } }
                let hides = s.cam.moves.iter().any(|m| matches!(MOVES[m.what], "pan_left" | "pan_right" | "tilt_up" | "tilt_down" | "reveal_left" | "reveal_right" | "whip_pan")) || FRAMES[s.cam.frame] == "pov";
                if !any && s.cam.from.is_none() && (!hides || k == 4) { say(format!("nobody's face is in the picture at {at:.1} s")) }
                for (j, a) in s.actors.iter().enumerate() { for b in &s.actors[j + 1..] { if let (Kind::Person(_), Kind::Person(_)) = (&self.cast[a.who].kind, &self.cast[b.who].kind) { let (p, q) = (self.ground(s, a, at).0, self.ground(s, b, at).0); if v(p.0 - q.0, 0., p.2 - q.2).len() < 0.22 { say(format!("{} and {} stand inside each other at {at:.1} s", self.cast[a.who].name, self.cast[b.who].name)) } } } }
                if f.lights.is_empty() && f.amb.0 < 0.05 { say("no light at all. Add a \"rig\", a lamp or \"lights\"".into()) }
            }
        }
        self.hit_rhythm(&mut o);
        o
    }
    /// Where faces and signs are on the picture, a few times a second, for the caption check. Positions 0..1.
    pub fn boxes(&self) -> String {
        let mut o = vec![];
        let step = ((self.fps / 6.).round() as i32).max(1);
        let asp = self.render.0 as f32 / self.render.1 as f32;
        let mut fr = 0;
        while fr < self.frames {
            let si = self.shot_at(fr);
            let st = self.stage(fr);
            let f = &st.f;
            let fw = (f.tgt - f.cam).norm();
            let r = fw.cross(UP).norm();
            let u = r.cross(fw);
            let th = (f.fov.to_radians() * 0.5).tan();
            // x, y of the middle, half width, half height, in parts of the picture
            let spot = |p: V, size: f32| -> Option<(f32, f32, f32, f32)> {
                let q = p - f.cam;
                let z = q.dot(fw);
                if z < 0.15 { return None }
                let (hy, hx) = if f.ortho > 0. { (f.ortho, f.ortho * asp) } else { (z * th, z * th * asp) };
                let (x, y) = (q.dot(r) / hx, q.dot(u) / hy);
                if x.abs() > 1.1 || y.abs() > 1.1 { return None }
                Some((0.5 + 0.5 * x, 0.5 - 0.5 * y, 0.5 * size / hx, 0.5 * size / hy))
            };
            let mut add = |kind: &str, b: (f32, f32, f32, f32)| o.push(format!("[{fr},{si},\"{kind}\",{:.4},{:.4},{:.4},{:.4}]", b.0, b.1, b.2, b.3));
            if !self.shots[si].ok.contains(&5) {
                for h in &st.heads {
                    // from behind there is no face to keep clear
                    if h.f.dot((f.cam - h.pos).norm()) < 0.05 { continue }
                    if let Some(b) = spot(h.pos - h.u * (0.015 * h.s), 0.085 * h.s) { add("face", b) }
                }
                for s in &st.solids { if s.endless() || self.mats.d.get(s.mat as usize).is_none_or(|d| d.tex < 0) { continue } if let Some(b) = spot(s.c, s.r * 0.6) { add("sign", b) } }
            }
            fr += step;
        }
        format!("[{}]", o.join(","))
    }
    /// For the script checker: which people, faces, things and held items can be seen, and where, six times a second.
    /// Each entry: frame, shot, name, middle x and y, half width and height, in parts of the picture.
    pub fn seen(&self) -> String {
        let mut o = vec![];
        let step = ((self.fps / 6.).round() as i32).max(1);
        let asp = self.render.0 as f32 / self.render.1 as f32;
        let mut fr = 0;
        while fr < self.frames {
            let si = self.shot_at(fr);
            let s = &self.shots[si];
            let at = (fr - s.f0) as f32 / self.fps;
            let st = self.stage(fr);
            let f = &st.f;
            let fw = (f.tgt - f.cam).norm();
            let r = fw.cross(UP).norm();
            let u = r.cross(fw);
            let th = (f.fov.to_radians() * 0.5).tan();
            let spot = |p: V| -> Option<(f32, f32, f32, f32)> {
                let q = p - f.cam;
                let z = q.dot(fw);
                if z < 0.12 { return None }
                let (hy, hx) = if f.ortho > 0. { (f.ortho, f.ortho * asp) } else { (z * th, z * th * asp) };
                Some((0.5 + 0.5 * q.dot(r) / hx, 0.5 - 0.5 * q.dot(u) / hy, 0.5 / hx, 0.5 / hy))
            };
            let within = |b: &(f32, f32, f32, f32)| b.0 > 0.02 && b.0 < 0.98 && b.1 > 0.02 && b.1 < 0.98;
            // nothing solid between the lens and the point (`near`: how close to it the ray may stop)
            // `own`: the head asked about, which does not hide itself
            let clear_of = |p: V, near: f32, own: i16| -> bool {
                let d = p - f.cam;
                let (dir, end) = (d.norm(), d.len() - near);
                let mut t = 0.05;
                let mut n = 0;
                while t < end && n < 200 { let m = map(&st, f.cam + dir * t); if m.0 < 0.003 { return m.2 == own } t += m.0.max(0.01); n += 1 }
                true
            };
            let clear = |p: V, near: f32| clear_of(p, near, -1);
            let mut add = |name: &str, x: f32, y: f32, hw: f32, hh: f32| o.push(format!("[{fr},{si},\"{}\",{x:.4},{y:.4},{hw:.4},{hh:.4}]", name.replace(['\\', '"'], "")));
            for a in &s.actors {
                if at < a.show.0 || at >= a.show.1 { continue }
                let name = &self.cast[a.who].name;
                let (ground, ..) = self.ground(s, a, at);
                let h = match &self.cast[a.who].kind { Kind::Person(q) => q.h, Kind::Beast(b) => beast::height(b) } * a.scale.at(at);
                let pts: Vec<_> = [0.92f32, 0.65, 0.35, 0.08].iter().filter_map(|e| { let p = ground + UP * (h * e); spot(p).filter(within).filter(|_| clear(p, 0.25 * h)).map(|b| (b, *e)) }).collect();
                let (Some(head), Some(feet)) = (spot(ground + UP * h), spot(ground)) else { continue };
                if !pts.is_empty() { let tall = (feet.1.min(1.) - head.1.max(0.)).max(0.); add(name, head.0, head.1.max(0.) + tall * 0.5, tall * 0.18 / asp.max(0.3), tall * 0.5) }
                // the face: the head of theirs that is turned this way, in the picture and not behind something
                let near = st.heads.iter().enumerate().min_by(|x, y| { let d = |p: V| v(p.0 - ground.0, 0., p.2 - ground.2).len(); d(x.1.pos).total_cmp(&d(y.1.pos)) });
                if let Some((hi, hd)) = near {
                    let toward = (f.cam - hd.pos).norm();
                    if hd.f.dot(toward) > 0.25 { if let Some(b) = spot(hd.pos).filter(within) { if clear_of(hd.pos, 0.02, 1000 + hi as i16) { add(&format!("face:{name}"), b.0, b.1, b.2 * 0.085 * hd.s, b.3 * 0.085 * hd.s) } } }
                }
                for h in &a.hold {
                    if at < h.from || at >= h.till { continue }
                    if let Some((_, g, _)) = st.figs.iter().find(|g| g.0 == a.who) { let p = g.hands[h.hand].pos; if let Some(b) = spot(p).filter(within) { if clear(p, 0.16) { add(&h.label, b.0, b.1, b.2 * 0.09, b.3 * 0.09) } } }
                }
            }
            let place = &self.places[s.place];
            let mut marks: Vec<(String, V, V)> = place.still.marks.iter().chain(&s.extra.marks).cloned().collect();
            for m in place.moving.iter().chain(&s.moving) { if at < m.show.0 || at >= m.show.1 { continue } let mut x = Thing { marks: m.thing.marks.clone(), ..Thing::default() }; x.place(m.scale.at(at).max(1e-3), &turned(m.turn.at(at)), m.at.at(at)); marks.append(&mut x.marks) }
            for (name, c, half) in &marks {
                let reach = half.0.max(half.1).max(half.2);
                // its middle, or a part of it nearer an edge of it
                let pts = [v(0., 0., 0.), v(0., half.1 * 0.6, 0.), v(0., -half.1 * 0.6, 0.), r * (half.0 * 0.6), r * (-half.0 * 0.6)];
                if let Some(b) = pts.iter().map(|d| *c + *d).find_map(|p| spot(p).filter(within).filter(|_| clear(p, reach * 1.1))) { add(name, b.0, b.1, b.2 * half.0, b.3 * half.1) }
            }
            fr += step;
        }
        format!("[{}]", o.join(","))
    }
    /// Held poses, sliding, dead shots.
    fn motion_check(&self, s: &Shot, dur: f32, say: &mut dyn FnMut(String)) {
        let hz = 12.;
        let n = (dur * hz) as i32;
        let views: Vec<Option<(V, V, f32, f32, f32)>> = (0..5).map(|k| { let fr = s.f0 + ((s.f1 - 1 - s.f0) as f32 * k as f32 / 4.) as i32; let f = self.stage(fr).f; let th = if f.ortho > 0. { 10. } else { (f.fov.to_radians() * 0.5).tan() }; Some((f.cam, (f.tgt - f.cam).norm(), th * self.render.0 as f32 / self.render.1 as f32, th, (fr - s.f0) as f32 / self.fps)) }).collect();
        let mut busy = false; // someone does something you could name
        for a in &s.actors {
            let name = &self.cast[a.who].name;
            if a.show.1 - a.show.0.max(0.) < 0.4 { continue }
            // only who is in the picture
            let seen = (0..5).any(|k| views[k].as_ref().is_some_and(|(c, fw, tx, ty, t)| { let (o, ..) = self.ground(s, a, *t); let h = match &self.cast[a.who].kind { Kind::Person(q) => q.h, Kind::Beast(b) => beast::height(b) }; let r = fw.cross(UP).norm(); let u = r.cross(*fw); [0.35, 0.65, 0.92].iter().any(|e| { let q = o + UP * (h * e) - *c; let z = q.dot(*fw); z > 0.05 && (q.dot(r) / z).abs() < *tx && (q.dot(u) / z).abs() < *ty }) }));
            if !seen { continue }
            let t1 = |i: i32| i as f32 / hz;
            let mut body = BodyWatch::default();
            let own_pose = a.pose.iter().any(|b| self.poses.iter().any(|q| q.0 == b.what));
            // joints that matter, scaled to a grown person
            let mut l: Vec<(Vec<V>, [V; 2], f32)> = vec![];
            for i in 0..=n {
                let t = a.clock(t1(i).min(dur));
                match &self.cast[a.who].kind {
                    Kind::Person(q) => {
                        let h0: Vec<(usize, V)> = s.actors.iter().map(|b| { let (o, ..) = self.ground(s, b, t); (b.who, o + UP * match &self.cast[b.who].kind { Kind::Person(q) => q.h * 0.92, Kind::Beast(b) => beast::height(b) * 0.9 }) }).collect();
                        let me = h0.iter().find(|h| h.0 == a.who).map(|h| h.1).unwrap_or(UP);
                        let look = { let (b0, b1, w) = now(&a.look, t, 0.35); let g = |b: &Beat1| self.spot(s, &b.to, &h0, t, v(0., 1.4, 4.)); match (g(b0), g(b1)) { (Some(x), Some(y)) => Some((mixv(x, y, w), 1.)), (Some(x), None) => Some((x, 1. - w)), (None, Some(y)) => Some((y, w)), _ => None } };
                        let on = if a.talk.iter().any(|x| t > x.0 && t < x.1) || a.cue.is_some() { 1. } else { 0. };
                        let b = self.body(s, a, q, t, look, on);
                        let mut ov = b.ov;
                        ov.look = look.map(|(p, w)| (p, w * (1. - b.free)));
                        let g = figure(q, &b.z, &b.p, b.o, b.f, &ov);
                        let sudden = GAITS[a.gait] == "jerky" || { let mut p = person::pose("stand"); moves::pose_in(&a.moves, &mut p, t1(i)) > 0. } || a.acts.iter().any(|x| matches!(ACTS[x.what], "twitch" | "startle" | "flinch" | "lunge" | "recoil" | "stumble" | "swipe") && t1(i) > x.t - 0.1 && t1(i) < x.t + x.dur + 0.3);
                        body.see(&g, &b.z, t1(i).min(dur), own_pose, sudden);
                        let k = 1. / b.z.k;
                        let (mut h0, mut h1) = (g.hands[0].pos, g.hands[1].pos);
                        // errands move the hands too
                        for (j, h) in [&mut h0, &mut h1].into_iter().enumerate() { let (_, y, w) = now(&a.arm[j], t, 0.5); if a.arm[j].len() > 1 && w < 1. { *h += UP * (w * 0.5) } else if y.what == "wave" { *h += UP * (0.2 * (t * 9.).sin()) } }
                        l.push((vec![g.head * k, (g.head + g.hf * 0.25) * k, h0 * k, h1 * k, g.chest * k, g.pelvis * k], [g.feet[0], g.feet[1]], if moves::falling(&a.moves, t) { -1e9 } else { b.z.ank + b.o.1 }));
                    }
                    Kind::Beast(b) => { let (o, f, sp, _) = self.ground(s, a, t); let hh = beast::height(b); let k = 1.2 / hh.max(0.05); let (_, p1, _) = now(&a.pose, t, 0.6); let (z, _) = beast_life(a, b, t, sp, &p1.what, &person::feel("calm")); let h = o + f * (hh * 0.6) + UP * (hh * (1. - z.dip * 0.5) + z.hop - z.crouch * 0.3 * hh) + f.cross(UP) * (z.yaw * hh * 0.4) + f * (z.lean * hh); l.push((vec![h * k, (h + UP * (z.roll + z.shake) * 0.3 * hh) * k], [o, o], -1e9)) }
                }
            }
            if body.turn.0 > 45. { say(format!("{name} spins round in an instant at {:.1} s. Give the turn (\"turn\", \"face\" or the walk's corner) half a second or more", body.turn.1)) }
            if body.head.0 > 45. { say(format!("{name}'s head snaps round at {:.1} s. Turn more slowly, or change what they \"look\" at later", body.head.1)) }
            if body.neck.0 > 100. { say(format!("{name}'s head is turned further than a neck goes at {:.1} s ({:.0} degrees). Make \"head\" or \"twist\" in the pose smaller", body.neck.1, body.neck.0)) }
            if body.knee.0 > 0.05 { say(format!("{name}'s knee bends backwards at {:.1} s. In the pose's \"knees\" keep the forward number above 0", body.knee.1)) }
            // longest time with nothing moving more than 3 cm
            if !a.still {
                let mut i = (a.show.0.max(0.) * hz).ceil() as usize;
                let i0 = i;
                let mut worst = (0usize, 0usize);
                for j in i0 + 1..l.len().min((a.show.1.min(1e3) * hz) as usize) { while i < j && l[i].0.iter().zip(&l[j].0).any(|(x, y)| (*x - *y).len() > 0.030) { i += 1 } if j - i > worst.0 { worst = (j - i, i) } }
                let w = worst.0 as f32 / hz;
                // someone who hits or is hit does move: that is not seen by this measure
                if w > 1.5 && a.moves.is_empty() && !s.power.iter().any(|p| p.who == Some(a.who)) && !s.hits.iter().any(|h| h.from == Some(a.who) || h.to == Some(a.who)) { say(format!("{name} holds one pose for {w:.1} s from {:.1} s. Give them an action (\"do\"), a new pose, a look or something to say; if the stillness is meant, write \"still\": true", worst.1 as f32 / hz)) }
            }
            // a foot on the ground must stay where it is
            let mut slide = (0f32, 0f32);
            for j in 1..l.len() { for i in 0..2 { let (x, y) = (l[j - 1].1[i], l[j].1[i]); if x.1 < l[j].2 + 0.006 && y.1 < l[j].2 + 0.006 { let d = v(x.0 - y.0, 0., x.2 - y.2).len() * hz; if d > slide.0 && !a.at.moves() { slide = (d, j as f32 / hz) } } } }
            if slide.0 > 0.45 && !matches!(GAITS[a.gait], "drag" | "shuffle") { say(format!("{name}'s foot slides at {:.1} s ({:.1} m/s)", slide.1, slide.0)) }
            if a.at.moves() { let h = match &self.cast[a.who].kind { Kind::Person(q) => q.h, Kind::Beast(b) => beast::height(b) * 1.4 }; let mut m = 0f32; for j in 1..l.len() { let d = self.ground(s, a, t1(j as i32)).0 - self.ground(s, a, t1(j as i32 - 1)).0; m = m.max(v(d.0, 0., d.2).len() * hz) } if m > h * 0.2 && matches!(self.cast[a.who].kind, Kind::Person(_)) && !a.pose.iter().any(|p| matches!(self.base(&p.what), "float" | "sit" | "drive" | "lie" | "sleep" | "fall" | "climb")) { say(format!("{name} slides over the floor at {m:.1} m/s (moved with \"at\" keys). Use \"walk\" so the legs step")) } }
            let reach = |k: usize| l.iter().map(|x| (x.0[k] - l[0].0[k]).len()).fold(0f32, f32::max);
            busy |= a.still || !a.moves.is_empty() || a.path.is_some() || !a.acts.is_empty() || !a.talk.is_empty() || a.cue.is_some() || a.at.moves() || a.turn.is_some() || a.pose.len() > 1 || a.arm.iter().any(|x| x.len() > 1 || matches!(x[0].what.as_str(), "wave")) || reach(0) > 0.12;
        }
        let c = &s.cam;
        let cam = c.from.as_ref().is_some_and(|k| k.moves()) || c.at.as_ref().is_some_and(|k| k.moves()) || c.push.abs() > 0.09 || c.side.moves() || c.dist.moves() || c.fov.moves() || c.follow.is_some() || c.moves.iter().any(|m| !matches!(MOVES[m.what], "handheld" | "dutch"));
        let things = !s.moving.is_empty() || s.actors.is_empty();
        if dur > 1.6 && !busy && !things && s.hits.is_empty() && s.power.is_empty() { say(format!("{dur:.1} s in which nobody does anything{}. Every shot needs one action you can name: \"do\", a pose change, a walk, a turn, a line to say", if cam { " (only the camera moves)" } else { " and the camera hardly moves" })) }
        if dur > 3. && !cam && c.flat <= 0. { say(format!("{dur:.1} s without a camera move. Pick one that serves the beat: \"move\": \"dolly_in\", \"follow\", \"orbit_left\" ...")) }
    }
    /// Arms through bodies and each other, looked at five times a second.
    fn arm_check(&self, s: &Shot, dur: f32, say: &mut dyn FnMut(String)) {
        let people = s.actors.iter().filter(|a| matches!(self.cast[a.who].kind, Kind::Person(_))).count();
        // the built-in poses and actions are drawn right; look at what the film puts on top of them
        let mine = |a: &Actor| a.pose.iter().any(|b| self.poses.iter().any(|q| q.0 == b.what)) || a.arm.iter().any(|x| x.len() > 1 || x[0].what != "rest");
        if people < 2 && !s.actors.iter().any(|a| mine(a)) { return }
        let n = ((dur * 5.) as i32).max(1);
        for k in 0..=n {
            let fr = (s.f0 + ((dur * k as f32 / n as f32) * self.fps) as i32).min(s.f1 - 1);
            let at = (fr - s.f0) as f32 / self.fps;
            let st = self.stage(fr);
            for (who, g, z) in &st.figs {
                let name = &self.cast[*who].name;
                let Some(a) = s.actors.iter().find(|a| a.who == *who) else { continue };
                if at < a.show.0 || at > a.show.1 || !mine(a) { continue }
                let (own, near, swapped) = limbs(g, z);
                if own > 0.65 { say(format!("{name}'s arm goes through their own body. Use the other hand (the one on the side they are reaching to), or move that hand further out and forward")) }
                if near < 0.045 && !a.pose.iter().any(|b| matches!(b.what.as_str(), "cross" | "namaste" | "cry" | "hush" | "cower" | "sleep" | "read" | "aim" | "think" | "shrink" | "hug" | "drive")) && !a.arm.iter().flatten().any(|b| matches!(b.what.as_str(), "clasp" | "jab")) { say(format!("{name}'s two arms pass through each other. Keep the hands apart, or use the pose \"cross\" or \"namaste\"")) }
                if swapped > 0.08 && !a.pose.iter().any(|b| matches!(b.what.as_str(), "cross" | "cry" | "cower" | "think" | "hug" | "hush" | "aim" | "shrink")) && !a.arm.iter().flatten().any(|b| b.what == "jab") { say(format!("{name}'s arms are crossed: the right hand is left of the left hand. Give each hand its own side (a positive first number in \"at\"), or use the pose \"cross\" if you mean it")) }
            }
            for (who, g, z) in &st.figs { for (other, o, oz) in &st.figs {
                if who == other { continue }
                let deep = (0..2).flat_map(|i| [0.35, 0.7, 1., 1.5].map(|u| (i, u))).map(|(i, u)| { let p = if u > 1. { g.hands[i].pos + g.hands[i].f * (0.13 * z.hand) } else { mixv(g.el[i], g.hands[i].pos, u) }; if (p - o.head).len() < 0.075 * oz.hs { 1. } else { inside_torso(o, oz, p) } }).fold(0f32, f32::max);
                // a blow is checked on its own (hit_check); an arm laid round or on them is meant to meet their body
                if s.hits.iter().any(|h| h.from == Some(*who) && h.to == Some(*other) || h.to == Some(*who) && h.from == Some(*other)) { continue }
                if s.actors.iter().find(|a| a.who == *who).is_some_and(|a| a.arm.iter().flatten().any(|b| matches!(b.what.as_str(), "embrace" | "back" | "shoulder" | "head" | "palm" | "reach" | "jab") && matches!(b.to, To::Who(w) if w == *other))) { continue }
                if deep > 0.6 { say(format!("{}'s arm goes through {}. Stand them further apart, or drop the reach", self.cast[*who].name, self.cast[*other].name)) }
            } }
        }
    }
    fn mat_name(&self, m: u8, _j: usize) -> String { self.mats.d.get(m as usize).map(|d| format!("thing made of {}", KINDS[d.kind as usize])).unwrap_or("thing".into()) }
    fn owner(&self, st: &Stage, g: i16) -> String { if g >= 2000 { self.mat_name(st.solids[g as usize - 2000].mat, 0) } else if g >= 1000 { "a head".into() } else if g >= 0 { self.mat_name(st.groups[g as usize].mat, 0) } else { "the set".into() } }
}
/// What a body must not do, judged over one shot at 12 pictures a second.
#[derive(Default)]
struct BodyWatch { head: (f32, f32), turn: (f32, f32), neck: (f32, f32), knee: (f32, f32), last: Option<(V, V)> }
// sudden: an action or gait that is meant to jerk is running, so speed is not judged
impl BodyWatch {
    fn see(&mut self, g: &person::Fig, z: &Size, t: f32, own: bool, sudden: bool) {
        let worse = |m: &mut (f32, f32), x: f32| { if x > m.0 { *m = (x, t) } };
        let flat = |a: V| v(a.0, 0., a.2).norm();
        if let Some((hf, f)) = self.last.filter(|_| !sudden) { worse(&mut self.head, g.hf.dot(hf).clamp(-1., 1.).acos().to_degrees()); worse(&mut self.turn, flat(g.fwd).dot(f).clamp(-1., 1.).acos().to_degrees()) }
        self.last = Some((g.hf, flat(g.fwd)));
        // joints are judged only on poses of the film's own: the built-in ones bend as drawn
        if own { worse(&mut self.neck, g.hf.dot(g.fwd).clamp(-1., 1.).acos().to_degrees()); for i in 0..2 { let mid = mixv(g.hip[i], g.feet[i], 0.5); worse(&mut self.knee, -(g.knee[i] - mid).dot(g.fwd) / z.k) } }
    }
}
/// 0 outside the chest and belly, up to 1 at their middle line.
fn inside_torso(g: &person::Fig, z: &Size, p: V) -> f32 {
    let ax = g.chest + g.up * (0.05 * z.k) - g.pelvis;
    let l = ax.len();
    let y = (p - g.pelvis).dot(ax) / l;
    if y < 0.02 * z.k || y > l - 0.04 * z.k { return 0. }
    let q = p - (g.pelvis + ax * (y / l));
    let (x, w) = (q.dot(g.side), q.dot(g.fwd));
    let e = ((x / (0.150 * z.k * z.wide)).powi(2) + (w / (0.105 * z.k * z.wide)).powi(2)).sqrt();
    (1. - e).max(0.)
}
/// Arms: how deep a forearm is in its own body, how near the two arms come (m, grown size), how far the hands have swapped sides (m).
fn limbs(g: &person::Fig, z: &Size) -> (f32, f32, f32) {
    let mut own = 0f32;
    for i in 0..2 { for u in [0., 0.35, 0.7, 1.] { own = own.max(inside_torso(g, z, mixv(g.el[i], g.hands[i].pos, u))) } for u in [0.6, 0.8] { own = own.max(inside_torso(g, z, mixv(g.sho[i], g.el[i], u))) } }
    let tip = |i: usize| g.hands[i].pos + g.hands[i].f * (0.08 * z.hand);
    let at = |i: usize, n: i32| if n < 4 { mixv(g.el[i], g.hands[i].pos, n as f32 / 3.) } else { mixv(g.hands[i].pos, tip(i), (n - 3) as f32 / 4.) };
    let mut near = 9f32;
    for a in 0..8 { for b in 0..8 { near = near.min((at(0, a) - at(1, b)).len() / z.k) } }
    (own, near, (g.hands[1].pos - g.hands[0].pos).dot(g.side) / z.k)
}
impl Actor { /// Time as this body lives it: "jerky" ones move in bursts.
    fn clock(&self, t: f32) -> f32 { let t = self.stop.map_or(t, |s| t.min(s)); if GAITS[self.gait] == "jerky" { motion::jerk(t, self.seed) } else { t } } }
impl Beat1 { fn to_spot(&self, f: &Film, s: &Shot, h: &[(usize, V)], t: f32, cam: V) -> Option<V> { f.spot(s, &self.to, h, t, cam) } }
/// See `Film::body`.
pub struct Body { z: Size, p: P, o: V, f: V, ov: Over, free: f32, #[allow(dead_code)] gait: f32, arm: [Option<(Hand, f32)>; 2] }
/// Grazing jaws.
fn life_chew(pose: &str, t: f32, m: f32) -> f32 { if pose == "graze" { m.max(0.30 * (t * 9.).sin().max(0.) * ss(-0.3, 0.3, (t * 1.1).sin())) } else { m } }
/// What an animal does by itself and on command. Second value: how much an action takes over the head.
fn beast_life(a: &Actor, b: &Beast, t: f32, fast: f32, pose: &str, mood: &Mood) -> (beast::Life, f32) {
    let e = a.energy.min(1.5);
    let sd = a.seed;
    let hh = beast::height(b);
    let small = ss(0.7, 0.2, hh);
    let rate = mix(0.45, 1.1, small);
    let mut l = beast::Life::default();
    let calm = if a.look.iter().any(|b| !matches!(b.to, To::Nothing)) { 0.25 } else { 1. };
    l.yaw = 0.55 * motion::dart(t, rate, sd) * e * calm;
    l.dip = 0.12 * motion::dart(t, rate * 0.8, sd + 3) * e;
    l.roll = 0.16 * motion::dart(t, rate * 0.6, sd + 5) * e * calm;
    for i in 0..2 { let x = t * 0.9 + hash(sd, i as i32, 90) * 5.; let u = x.fract(); if hash(x.floor() as i32, sd + i as i32, 91) > 0.45 { l.ear[i] = (u * 6.283 * 3.).sin().abs() * ss(0.5, 0.0, u) * 0.9 * e } }
    l.tail = 0.9 * motion::drift(t, 0.9, sd as f32) * e;
    l.gallop = ss(1.5, 2.3, fast / (hh * 1.1).max(0.1));
    l.lean = 0.012 * motion::drift(t, 0.5, sd as f32 + 4.) * e;
    if pose == "graze" { l.yaw += 0.25 * (t * 0.7 + sd as f32).sin(); l.dip += 0.05 * (t * 5.).sin().max(0.) }
    if mood.brow > 0.7 { l.ear = [0.8, 0.8]; l.crouch += 0.25 }
    if mood.brow < -0.6 { l.crouch += 0.18; l.dip += 0.20; l.tail += 0.4; l.ear = [l.ear[0].max(0.6), l.ear[1].max(0.6)] }
    let mut free = 0f32;
    for z in &a.acts {
        let u = (t - z.t) / z.dur;
        if !(0. ..1.).contains(&u) { continue }
        let w = ss(0., 0.12, u) * ss(1., 0.75, u) * z.k;
        let q = u * z.dur;
        let hit = |a: f32| { let x = u / a; if x < 1. { x * x * (3. - 2. * x) } else { ss(1., a + 0.3, u) } };
        match ACTS[z.what] {
            "startle" | "flinch" | "recoil" => { let h = hit(0.12) * z.k; l.crouch += 0.45 * h; l.dip -= 0.55 * h; l.ear = [1. * h, 1. * h]; l.lift += 0.7 * h; l.lean -= 0.10 * h; l.hop += 0.10 * hh * (sat(u / 0.28) * std::f32::consts::PI).sin() * z.k }
            "look_back" => { l.yaw += 1.35 * w * z.side; free = free.max(w) }
            "nod" => { l.dip += 0.55 * (u * 6.283 * 2.).sin().max(0.) * w }
            "shake_head" | "shiver" | "twitch" => { l.shake += 0.75 * (q * 34.).sin() * w; l.ear = [0.8 * (q * 34.).cos() * w, -0.8 * (q * 34.).cos() * w]; free = free.max(0.6 * w) }
            "tilt_head" => { l.roll += 0.5 * w * z.side }
            "sniff" => { l.dip += (0.75 + 0.06 * (q * 18.).sin()) * w; l.yaw += 0.4 * (q * 2.2).sin() * w; free = free.max(w) }
            "lunge" | "swipe" | "grab" => { let c = ss(0., 0.30, u) * ss(0.42, 0.34, u); let j = sat((u - 0.36) / 0.40); let h = (j * std::f32::consts::PI).sin(); l.crouch += 0.9 * c * z.k; l.lean += (0.16 * h - 0.10 * c) * z.k; l.hop += 0.22 * hh * h * z.k; l.dip -= 0.3 * h; l.ear = [0.9 * w, 0.9 * w] }
            "jump" => { let c = ss(0., 0.24, u) * ss(0.38, 0.30, u) + ss(0.70, 0.80, u) * ss(1., 0.85, u); let j = sat((u - 0.32) / 0.40); l.crouch += 0.8 * c * z.k; l.hop += 0.45 * hh * 4. * j * (1. - j) * z.k }
            "stomp" => { l.sink += 0.35 * (u * 6.283 * 2.).sin().max(0.) * w; l.dip += 0.35 * w }
            "stumble" => { l.sink += 0.9 * hit(0.3) * z.k; l.dip += 0.3 * w }
            "peek" => { l.lean += 0.12 * w; l.yaw += 0.5 * z.side * w }
            _ => {}
        }
    }
    (l, free)
}
/// The bow of a hand on its way to or from `to`: out and forward of the straight line, most in the middle.
/// `w` is how far the hand has gone; the result is added to the target, which counts only `w` of it.
fn arc(g: &person::Fig, i: usize, to: V, w: f32) -> V {
    let k = sat(w);
    if k <= 0.02 || k >= 0.98 { return v(0., 0., 0.) }
    (g.fwd * 0.8 + g.side * if i == 0 { 0.5 } else { -0.5 }) * ((to - g.hands[i].pos).len() * 0.30 * (k * std::f32::consts::PI).sin() / k.max(0.3))
}
fn feet_as_heads(f: &[(usize, V, V, f32)]) -> Vec<(usize, V)> { f.iter().map(|x| (x.0, x.1)).collect() }
fn turn_to(a: V, b: V, k: f32) -> V { let (x, y) = (a.0.atan2(a.2), b.0.atan2(b.2)); let mut d = y - x; while d > std::f32::consts::PI { d -= std::f32::consts::TAU } while d < -std::f32::consts::PI { d += std::f32::consts::TAU } let r = x + d * k; v(r.sin(), 0., r.cos()) }
fn scaled(z: Size, k: f32) -> Size { if k == 1. { z } else { Size { ph: z.ph * k, l1: z.l1 * k, l2: z.l2 * k, l3: z.l3 * k, sw: z.sw * k, ua: z.ua * k, fa: z.fa * k, th: z.th * k, sn: z.sn * k, hw: z.hw * k, ank: z.ank * k, hs: z.hs * k, nr: z.nr * k, hand: z.hand * k, k: z.k * k, wide: z.wide } } }
/// One foot at distance `d` along a path: where it is, how high (0..1), how far the heel is up. It stands still while it carries weight.
fn step(p: &Path, d: f32, stride: f32, phase: f32, duty: f32) -> (V, f32, f32) {
    let tot = p.total();
    let k = ((d / stride - phase) + 0.5).floor();
    let mid = |k: f32| (k + phase) * stride;
    let half = duty * 0.5 * stride;
    let at = |k: f32| p.at(mid(k).clamp(0., tot));
    // leaves the ground at `lv`, lands at `ar`; first and last steps are squeezed into the walk
    let lv = |k: f32| (mid(k) + half).max(0.);
    let ar = |k: f32| (mid(k) - half).min(tot).max(0.);
    let sw = |k: f32| { let (a, b) = (lv(k), ar(k + 1.)); if b <= a { return (at(k + 1.), 0., 0.) } let u = sat((d - a) / (b - a)); let e = u * u * (3. - 2. * u); (mixv(at(k), at(k + 1.), e), (u * std::f32::consts::PI).sin(), (1. - u) * 0.8 - 0.35 * ss(0.6, 1., u) * ss(1.01, 0.9, u)) };
    if d > lv(k) { return sw(k) }
    if d < ar(k) { return sw(k - 1.) }
    // on the ground: the heel peels off near the end, unless this is the last step
    let u = (d - mid(k)) / half;
    let last = mid(k + 1.) - stride * 0.5 >= tot;
    (at(k), 0., if last { 0. } else { 0.8 * ss(0.45, 1., u) })
}
/// How a held thing sits in the hand: 0 stick, 1 pointing ahead, 2 upright, 3 facing its owner, 4 hanging.
fn in_hand(g: &Fig, i: usize, how: u8, z: &Size) -> ([V; 3], V) {
    let h = &g.hands[i];
    let f = h.f.norm();
    let n = (h.n - f * h.n.dot(f)).norm();
    let sd = f.cross(n) * if i == 0 { 1. } else { -1. };
    let palm = h.pos + f * (0.072 * z.hand) + n * (0.030 * z.hand);
    let fr = |x: V, y: V| { let y = y.norm(); let z = x.cross(y).norm(); let x = y.cross(z); [x, y, z] };
    let rows = |a: [V; 3]| a;
    match how {
        1 => (rows(fr(UP.cross(f).norm(), f.cross(UP.cross(f).norm()))), palm),
        2 => (rows(fr(g.side, UP)), palm + n * (0.012 * z.hand) - UP * (0.045 * z.hand)),
        3 => { let y = f; let zz = n; let x = y.cross(zz); ([x, y, zz], palm - f * (0.055 * z.hand) + n * (0.002 * z.hand)) }
        4 => (rows(fr(g.side, UP)), palm - UP * (0.30 * z.k.max(0.75))),
        _ => (rows(fr(f, sd)), palm),
    }
}
mod place { pub use crate::place::sky; }

// Custom swords use metres even on a giant. Origin at the forward palm.
fn sword(t:&N,ms:&mut Mats)->Thing {
    let len=t.f("len",0.89);
    let w=t.f("wide",0.04)*0.5;
    if len<=0. || w<=0. { t.bad("sword len and wide must be positive metres") }
    let broken=t.b("broken",false);
    let chips=match t.get("chips").j {
        J::Bool(true)=>5, J::Bool(false)|J::Null=>0,
        _=>{let n=t.f("chips",0.); if !(0. ..=24.).contains(&n)||n.fract()!=0. {t.bad("chips must be boolean or 0 to 24")} n as usize}
    };
    let mat=if t.has("mat"){ms.read(&t.get("mat"),"metal")}else{ms.quick("metal","silver")};
    let bronze=ms.quick("metal","#6b5330");
    let leather=ms.quick("leather","#321e18");
    let mut pts=vec![[-w,0.],[w,0.]];
    if broken {
        pts.extend([[w,0.052],[0.48*w,0.094],[0.26*w,0.054],[-0.31*w,0.12],[-0.53*w,0.068],[-w,0.09]]);
    } else {
        for sign in [1.,-1.] {
            for i in 0..chips {
                let j=if sign>0. {i} else {chips-1-i};
                if (j%2==0)!=(sign>0.) {continue}
                let u=0.82*(j+1) as f32/(chips+1) as f32;
                let d=(0.013f32).min(0.24/(chips+1) as f32);
                let x=w*sign*(1.-0.21*u);
                pts.extend([[x,len*(u-d*sign)],[x*(0.68+0.06*(j%4) as f32),len*u],[x,len*(u+d*sign)]]);
            }
            if sign>0. { pts.extend([[0.82*w,len*0.87],[0.,len],[-0.82*w,len*0.87]]) }
        }
    }
    let blade=Solid::one(S::Flat(Box::leak(pts.into_boxed_slice()),w*0.12,w*0.035,1.),v(0.,0.15,0.),mat);
    let mut trim=vec![Prim::new(S::Box(v(w*2.8,0.029,0.045),0.012),v(0.,0.13,0.)),Prim::new(S::Ball(0.055),v(0.,-0.45,0.))];
    for i in 0..14 {trim.push(Prim::new(S::Ring(0.032,0.003),v(0.,-0.425+i as f32*0.039,0.)))}
    let grip=Solid::one(S::Rod(v(0.,0.55,0.),0.032,0.032),v(0.,-0.45,0.),leather);
    Thing { solids:vec![blade,Solid::new(trim,bronze),grip],..Default::default() }
}
