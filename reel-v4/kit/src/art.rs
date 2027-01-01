//! The three named looks. A film's own "look" picks one, and it then sets more than the grade:
//! the light, the indoor haze, how the set is painted or worn, how people are built and how soft
//! the background is. Anything the film writes itself still wins. Every other look leaves all of this alone.
use crate::json::hex;
use crate::mats::{k, Def, Mats};
use crate::surface::{Extra, Wear};
use reelcore::{m::*, scene::Mat};

/// How people are built when the film does not say. 1 = as usual.
#[derive(Clone, Copy)]
pub struct Build { pub head: f32, pub neck: f32, pub legs: f32, pub fingers: f32, pub eyes: f32, pub chin: f32, pub nose_width: f32, pub nose_length: f32, pub ears: f32, pub brows: f32, /// how wide the lower face is
    pub jaw: f32, pub lines: [f32; 4] }
pub const PLAIN_BUILD: Build = Build { head: 1., neck: 1., legs: 1., fingers: 1., eyes: 1., chin: 1., nose_width: 1., nose_length: 1., ears: 1., brows: 1., jaw: 1., lines: [0.; 4] };

#[derive(Clone, Copy)]
pub struct Art {
    pub build: Build,
    /// Fill light from all round, and from the sky and floor: under 1 gives deeper blacks.
    pub amb: f32, pub hemi: f32,
    /// Colour of the fill from all round.
    pub air: V,
    /// Lamps: how much colour they keep, then what the strongest one and all the others are multiplied by.
    pub chroma: f32, pub key: V, pub fill: V,
    /// Haze of an indoor place that names none.
    pub haze: f32, pub haze_color: &'static str,
    /// The set: how far its texture is smoothed to one flat colour, and how strong that colour is.
    pub flat: f32, pub color: f32,
    /// Depth blur of a camera that writes no "blur".
    pub blur: f32,
    /// Wear on the set, as numbers in `Mats::extras` plus one: rough stuff, smooth stuff, metal. 0 = none.
    pub wear: [u16; 3],
}

/// The look of this name, with its set wear added to `ms`. None for every ordinary look.
pub fn of(name: &str, ms: &mut Mats) -> Option<Art> {
    let mut add = |dirt: f32, scratches: f32, edges: f32, cracks: f32, reflect: f32| {
        ms.extras.push(Extra { pattern: None, wear: Some(Wear { scratches, dirt, edges, cracks, color: hex("#1f241f").unwrap() }), reflect });
        ms.extras.len() as u16
    };
    let a = Art { build: PLAIN_BUILD, amb: 1., hemi: 1., air: v(1., 1., 1.), chroma: 1., key: v(1., 1., 1.), fill: v(1., 1., 1.), haze: 0., haze_color: "#000000", flat: 0., color: 1., blur: 0., wear: [0; 3] };
    Some(match name {
        "cold_cinema" => Art {
            build: Build { brows: 1.15, lines: [0., 0., 0.4, 0.3], ..PLAIN_BUILD },
            amb: 0.5, hemi: 0.55, air: v(0.85, 1.00, 1.10), key: v(0.92, 1.00, 1.06), fill: v(0.72, 1.00, 1.08), haze: 0.008, haze_color: "#07100e",
            wear: [add(0.45, 0., 0., 0.3, 0.), add(0.40, 0.25, 0.3, 0., 0.), add(0.35, 0.6, 0.4, 0., 0.35)],
            ..a
        },
        "manga" | "manga_color" | "manga_horror" | "manga_action" | "manga_comedy" | "manga_drama" => {
            // a drawn face: big head and eyes, small chin and nose; each genre bends this and its light
            let build = Build { head: 1.14, neck: 0.88, eyes: 1.26, chin: 0.68, nose_width: 0.70, nose_length: 0.80, brows: 1.25, jaw: 0.84, ears: 0.85, ..PLAIN_BUILD };
            match name {
                "manga_horror" => Art { build: Build { head: 1.08, chin: 0.62, jaw: 0.80, ..build }, amb: 0.75, hemi: 0.8, air: v(0.9, 1.0, 1.0), ..a },
                "manga_action" => Art { build: Build { head: 1.06, neck: 0.95, chin: 0.85, brows: 1.5, jaw: 0.94, ..build }, amb: 1.25, hemi: 1.05, chroma: 1.1, key: v(1.08, 1.0, 0.92), fill: v(0.90, 0.95, 1.15), ..a },
                "manga_comedy" => Art { build: Build { head: 1.28, neck: 0.75, legs: 0.86, eyes: 1.36, chin: 0.62, ..build }, amb: 1.5, hemi: 1.2, chroma: 1.25, ..a },
                "manga_drama" => Art { build, amb: 1.15, hemi: 1.05, chroma: 0.9, key: v(1.15, 1.0, 0.82), ..a },
                _ => Art { build, amb: 1.35, hemi: 1.15, chroma: if name == "manga_color" { 1.25 } else { 1. }, ..a },
            }
        }
        "painted_comic" => Art {
            build: Build { head: 1.16, neck: 0.9, eyes: 1.28, chin: 0.8, nose_width: 0.85, nose_length: 0.85, brows: 1.4, ..PLAIN_BUILD },
            amb: 1.15, hemi: 0.9, air: v(0.75, 0.75, 1.55), chroma: 1.6, key: v(1.20, 1.00, 0.72), fill: v(0.62, 0.78, 1.55), haze: 0.005, haze_color: "#1a1f48", flat: 0.85, color: 1.45,
            ..a
        },
        "warm_miniature" => Art {
            build: Build { head: 1.32, neck: 0.75, legs: 0.8, fingers: 1.2, eyes: 1.34, chin: 0.76, nose_width: 1.2, ears: 1.2, brows: 1.5, ..PLAIN_BUILD },
            amb: 0.8, hemi: 0.8, air: v(1.15, 0.98, 0.85), chroma: 1.2, key: v(1.28, 1.00, 0.66), fill: v(0.82, 0.96, 1.18), haze: 0.010, haze_color: "#241a14", flat: 0.4, color: 1.15, blur: 1.5,
            wear: [add(0., 0., 0.45, 0., 0.), add(0., 0.15, 0.5, 0., 0.), add(0., 0., 0.5, 0., 0.25)],
            ..a
        },
        _ => return None,
    })
}

impl Art {
    /// Which wear a set surface takes. A surface with its own "pattern", "wear" or picture keeps just that.
    pub fn worn(&self, d: &Def) -> u16 {
        if d.extra > 0 || d.tex >= 0 { return d.extra }
        match d.kind {
            k::PLASTER | k::BRICK | k::STONE | k::CONCRETE => self.wear[0],
            k::WOOD | k::PLANKS | k::TILES | k::LEATHER => self.wear[1],
            k::METAL | k::RUSTY => self.wear[2],
            _ => 0,
        }
    }
    /// Paint a set surface the way this look does, before any wear goes on it.
    pub fn paint(&self, r: &mut Mat, d: &Def) {
        if d.tex >= 0 || matches!(d.kind, k::GLOW | k::WINDOWS | k::WATER | k::MIRROR | k::EARTH) { return }
        if self.flat > 0. { r.a = mixv(r.a, d.a, self.flat) }
        if self.color != 1. { r.a = vivid(r.a, self.color) }
    }
    /// One lamp's colour under this look. `key`: it is the strongest lamp of the picture.
    pub fn lamp(&self, c: V, key: bool) -> V { vivid(c, self.chroma) * if key { self.key } else { self.fill } }
}
/// A colour further from (or nearer) grey, never under black.
fn vivid(c: V, k: f32) -> V { let l = c.dot(v(0.3, 0.6, 0.1)); let q = mixv(v(l, l, l), c, k); v(q.0.max(0.), q.1.max(0.), q.2.max(0.)) }
