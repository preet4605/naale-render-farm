//! A crowd of small flying robots with lit eyes.
//! `{"kind": "swarm", "at": [x, y, z], "count": 24, "spread": [6, 2, 4], "color": "#8a93a0", "eyes": "#5fe0ff", "speed": 0.35}`
//! `at` is the middle of the crowd; `speed` brings it toward the camera, metres a second.
use super::{within, Extra, Now};
use crate::json::*;
use crate::mats::Mats;
use crate::solid::*;
use crate::stage::Stage;
use reelcore::{m::*, scene::*};
use std::sync::Arc;

struct Swarm { at: V, spread: V, count: i32, speed: f32, body: u8, dark: u8, eye: u8, glow: V }

pub fn read(n: &N, ms: &mut Mats, point: &dyn Fn(&N) -> V) -> Arc<dyn Extra> {
    n.only(&["kind", "at", "count", "spread", "color", "eyes", "speed"]);
    let at = if n.has("at") { point(&n.get("at")) } else { v(0., 2.3, -5.) };
    let c = if n.has("color") { color(&n.get("color")) } else { color_word("#8a93a0").unwrap() };
    let e = if n.has("eyes") { color(&n.get("eyes")) } else { color_word("#5fe0ff").unwrap() };
    let body = { let mut d = ms.def("metal", Some(c), None); d.ro = 0.42; d.sp = 0.35; ms.add(d) };
    let dark = ms.quick("metal", "#23262c");
    let eye = { let mut d = ms.def("glow", Some(e), None); d.glow = 6.; ms.add(d) };
    Arc::new(Swarm { at, spread: n.v("spread", v(5., 2., 4.)), count: within(n, "count", 24., 1., 60.) as i32, speed: within(n, "speed", 0.35, -3., 3.), body, dark, eye, glow: e })
}
impl Extra for Swarm {
    fn draw(&self, st: &mut Stage, now: &Now) {
        for i in 0..self.count {
            let h = |k| hash(i, k, 521);
            // spread through a box, each bobbing on its own
            let home = self.at + v((h(1) - 0.5) * self.spread.0, (h(2) - 0.5) * self.spread.1, (h(3) - 0.5) * self.spread.2);
            let bob = v(0.07 * (now.t * (1.1 + h(4)) + 6.3 * h(5)).sin(), 0.09 * (now.t * (1.7 + h(6)) + 6.3 * h(7)).sin(), 0.);
            let fly = { let d = now.cam - self.at; v(d.0, 0., d.2).norm() };
            let p = home + bob + fly * (self.speed * now.t * (0.6 + 0.8 * h(8)));
            if (p - now.cam).len() < 1.0 { continue }
            let s = 0.75 + 0.7 * h(9);
            let mut parts = vec![
                Solid::one(S::Box(v(0.085, 0.085, 0.060), 0.035), v(0., 0., 0.), self.body),
                Solid::one(S::Box(v(0.070, 0.055, 0.055), 0.028), v(0., 0.150, 0.), self.body),
                Solid::new(vec![Prim::new(S::Box(v(0.052, 0.024, 0.008), 0.006), v(0., 0.152, 0.052)), Prim::new(S::Rod(v(0., 0.070, 0.), 0.006, 0.004), v(0.02, 0.19, 0.)), Prim::new(S::Rod(v(0.090, -0.075, 0.02), 0.020, 0.016), v(0.085, 0.03, 0.)), Prim::new(S::Rod(v(-0.090, -0.075, 0.02), 0.020, 0.016), v(-0.085, 0.03, 0.))], self.dark),
                Solid::new(vec![Prim::new(S::Ball(0.014), v(-0.023, 0.153, 0.060)), Prim::new(S::Ball(0.014), v(0.023, 0.153, 0.060)), Prim::new(S::Ball(0.018), v(0., -0.10, 0.))], self.eye),
            ];
            let look = now.cam - p;
            let rot = turned(v(6. * (now.t * 2. + h(10) * 6.).sin(), look.0.atan2(look.2).to_degrees(), 8. * (now.t * 1.4 + h(11) * 6.).sin()));
            for x in &mut parts { x.place(s, &rot, p) }
            st.solids.extend(parts);
            st.f.parts.push(Part { p: p - v(0., 0.15 * s, 0.), r: 0.022 * s, c: self.glow * (0.6 * now.dim) });
        }
    }
}
