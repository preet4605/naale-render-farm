//! Lumps of rock and turf torn up from the ground, turning as they rise.
//! `{"kind": "debris", "at": [x, y, z] or a name, "count": 40, "radius": 2.0, "speed": 0.35, "size": 1.0}`
use super::{within, Extra, Now};
use crate::json::*;
use crate::mats::Mats;
use crate::solid::*;
use crate::stage::Stage;
use reelcore::m::*;
use std::sync::Arc;

struct Debris { at: V, count: i32, radius: f32, speed: f32, size: f32, rock: u8, turf: u8 }

pub fn read(n: &N, ms: &mut Mats, point: &dyn Fn(&N) -> V) -> Arc<dyn Extra> {
    n.only(&["kind", "at", "count", "radius", "speed", "size"]);
    let at = if n.has("at") { point(&n.get("at")) } else { v(0., 0., 0.) };
    Arc::new(Debris { at: v(at.0, 0., at.2), count: within(n, "count", 46., 1., 80.) as i32, radius: within(n, "radius", 1.15, 0.5, 8.), speed: within(n, "speed", 0.30, 0., 3.), size: within(n, "size", 1., 0.3, 3.), rock: ms.quick("stone", "#7a6a55"), turf: ms.quick("grass", "#5d7a2c") })
}
impl Extra for Debris {
    fn draw(&self, st: &mut Stage, now: &Now) {
        for i in 0..self.count {
            let h = |k| hash(i, k, 457);
            let a = h(1) * 6.283 + now.t * 0.10 * (h(2) - 0.5);
            let r = self.radius * (0.45 + 0.75 * h(3).sqrt());
            let y = (h(4) * 3.0 + now.t * self.speed * (0.5 + h(5))).rem_euclid(3.0) + 0.05;
            let p = self.at + v(a.cos() * r, y, a.sin() * r * 0.8 - 0.3);
            // nothing right in front of the lens
            if (p - now.cam).len() < 0.9 { continue }
            let s = (0.020 + 0.070 * h(6) * h(6)) * self.size * ss(0., 0.25, y) * ss(3.0, 2.6, y);
            if s < 0.006 { continue }
            let mut t = vec![Solid::one(S::Box(v(s, s * (0.45 + 0.4 * h(7)), s * (0.6 + 0.5 * h(8))), s * 0.25), v(0., 0., 0.), self.rock)];
            if i % 3 == 0 { t.push(Solid::one(S::Box(v(s * 1.04, s * 0.14, s * 0.9), s * 0.1), v(0., s * 0.62, 0.), self.turf)) }
            let rot = turned(v(h(9) * 360. + now.t * 40. * (h(10) - 0.5), h(11) * 360. + now.t * 30., h(12) * 360.));
            for mut x in t { x.place(1., &rot, p); st.solids.push(x) }
        }
    }
}
