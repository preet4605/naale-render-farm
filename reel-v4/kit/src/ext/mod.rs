//! Add-on effects, one file each, so that something new can be built without touching the engine's core.
//! A film names them per shot: `"ext": [{"kind": "swarm", "count": 24}]`.
//!
//! To add one: copy `debris.rs` to `yourname.rs`, then add `mod yourname;` and one line in `LIST` below.
//! Then run `sh build.sh`, `python3 tools/guard.py check` (old films must draw the same) and look at a sheet.
//! See skill/reel-engine/references/extend.md.
use crate::json::*;
use crate::mats::Mats;
use crate::stage::Stage;
use reelcore::m::*;
use std::sync::Arc;

mod army;
mod cracks;
mod debris;
mod groundring;
mod plates;
mod shatter;
mod swarm;

/// What an add-on knows about the moment it draws.
#[allow(dead_code)] // not every add-on needs all of it
pub struct Now<'a> {
    /// Who is where: (cast number, head position).
    pub heads: &'a [(usize, V)],
    pub cam: V,
    pub tgt: V,
    /// Seconds since the shot began.
    pub t: f32,
    /// 0 when the shot is faded to dark, 1 normally.
    pub dim: f32,
}
pub trait Extra: Send + Sync {
    /// Add solids (`st.solids`), dots (`st.f.parts`), streaks (`st.f.sprites`) or lamps (`st.f.lights`).
    fn draw(&self, st: &mut Stage, now: &Now);
}
/// Reads the entry of the film file. `point` turns a name or [x, y, z] into a place.
pub type Read = fn(&N, &mut Mats, &dyn Fn(&N) -> V) -> Arc<dyn Extra>;
pub const LIST: [(&str, Read); 7] = [
    ("swarm", swarm::read),
    ("debris", debris::read),
    ("shatter", shatter::read),
    ("plates", plates::read),
    ("cracks", cracks::read),
    ("groundring", groundring::read),
    ("army", army::read),
];

pub fn read(q: &N, ms: &mut Mats, point: &dyn Fn(&N) -> V) -> Vec<Arc<dyn Extra>> {
    let l = q.items();
    if l.len() > 4 { q.bad("4 add-ons at most in one shot") }
    let names: Vec<&str> = LIST.iter().map(|x| x.0).collect();
    l.iter().map(|n| { let i = n.get("kind").pick(n.s("kind", ""), &names); (LIST[i].1)(n, ms, point) }).collect()
}
/// A number of the entry that must stay in range.
pub fn within(n: &N, k: &str, d: f32, lo: f32, hi: f32) -> f32 {
    let x = n.f(k, d);
    if !(lo..=hi).contains(&x) { n.get(k).bad(&format!("{x} is out of range: keep \"{k}\" between {lo} and {hi}")) }
    x
}
