//! A low expanding wave of light and dust built from a thin uneven front line and soft Gaussian trailing layers.
//! `{"kind": "groundring", "t0": 0.0, "at": [0,0,-5], "speed": 12, "r1": 40, "height": 0.45, "color": "#ffb04a", "power": 1, "dust": 1, "back": 1, "seed": 404}`
use super::{within, Extra, Now};
use crate::json::*;
use crate::mats::Mats;
use crate::stage::Stage;
use reelcore::{m::*, scene::*};
use std::sync::Arc;

struct GroundRing {
    t0: f32,
    at: V,
    speed: f32,
    r1: f32,
    height: f32,
    color: V,
    power: f32,
    dust: f32,
    back: bool,
    seed: i32,
}

pub fn read(n: &N, _ms: &mut Mats, point: &dyn Fn(&N) -> V) -> Arc<dyn Extra> {
    n.only(&["kind", "t0", "at", "speed", "r1", "height", "color", "power", "dust", "back", "seed"]);
    let t0 = within(n, "t0", 0., -10., 30.);
    let at = if n.has("at") { point(&n.get("at")) } else { v(0., 0., -5.) };
    let at = v(at.0, 0., at.2);
    let speed = within(n, "speed", 12., 1., 60.);
    let r1 = within(n, "r1", 40., 2., 120.);
    let height = within(n, "height", 0.45, 0.05, 0.6);
    let col = if n.has("color") { color(&n.get("color")) } else { color_word("#ffb04a").unwrap() };
    let power = within(n, "power", 1., 0., 4.);
    let dust = within(n, "dust", 1., 0., 3.);
    let back = within(n, "back", 1., 0., 1.) > 0.5;
    let seed = within(n, "seed", 404., -1e6, 1e6) as i32;
    Arc::new(GroundRing { t0, at, speed, r1, height, color: col, power, dust, back, seed })
}

impl Extra for GroundRing {
    fn draw(&self, st: &mut Stage, now: &Now) {
        let u = now.t - self.t0;
        if u < 0. {
            return;
        }
        let r = self.speed * u * (1. + 0.35 * (1. - (-u * 5.).exp()));
        if r < 0.05 || r >= self.r1 {
            return;
        }
        let fade_dist = 1. / (1. + r / 18.);
        let fade_end = ss(self.r1, self.r1 * 0.72, r);
        let base_pw = self.power * fade_dist * fade_end * now.dim;
        if base_pw < 0.005 {
            return;
        }

        let tau = std::f32::consts::TAU;
        let z_seed = self.seed as f32 * 0.01 + r * 0.06;
        let n_ring = |a: f32, s: f32| noise(v(a.cos() * s + 7.3, a.sin() * s + 2.1, z_seed));
        let g_at = |a: f32| ss(0.30, 0.72, 0.65 * n_ring(a, 2.2) + 0.35 * n_ring(a, 9.0));
        let rr = |a: f32| r + 0.22 * (2. * n_ring(a, 5.0) - 1.);

        // Thin uneven front line: non-overlapping sprites
        let count = (tau * r / 0.16).clamp(120., 520.) as i32;
        let seg_a = tau / count as f32;
        for i in 0..count {
            let a0 = i as f32 * seg_a;
            let a1 = a0 + seg_a;
            let am = (a0 + a1) * 0.5;
            let g = g_at(am);
            if g < 0.06 {
                continue;
            }
            let r0 = rr(a0);
            let r1_a = rr(a1);
            let p0 = v(self.at.0 + a0.cos() * r0, 0.03, self.at.2 + a0.sin() * r0);
            let p1 = v(self.at.0 + a1.cos() * r1_a, 0.03, self.at.2 + a1.sin() * r1_a);
            if !self.back && ((p0.2 + p1.2) * 0.5) >= self.at.2 {
                continue;
            }
            st.f.sprites.push(Sprite {
                p: p0,
                to: p1,
                r: 0.016,
                c: self.color * (base_pw * 1.15 * g),
                cover: 0.,
            });
        }

        // Three soft Gaussian trailing layers of Parts
        let h_scale = self.height / 0.45;
        for (behind, part_r, y_c, strength) in [
            (0.10f32, 0.16f32, 0.08f32, 0.26f32),
            (0.55f32, 0.28f32, 0.14f32, 0.085f32),
            (1.30f32, 0.42f32, 0.20f32, 0.035f32),
        ] {
            let r_layer = r - behind;
            if r_layer < 0.1 {
                continue;
            }
            let base_r = part_r * h_scale;
            let base_y = y_c * h_scale;
            let raw_count = (tau * r_layer / (0.75 * base_r)).max(1.);
            let (l_count, r_eff) = if raw_count > 420. {
                let k = raw_count / 420.;
                (420i32, base_r * k)
            } else {
                (raw_count.ceil() as i32, base_r)
            };
            let step = tau / l_count as f32;
            for i in 0..l_count {
                let a = i as f32 * step;
                let g = g_at(a);
                if g < 0.06 {
                    continue;
                }
                let rad = (rr(a) - behind).max(0.05);
                let p = v(self.at.0 + a.cos() * rad, base_y, self.at.2 + a.sin() * rad);
                if !self.back && p.2 >= self.at.2 {
                    continue;
                }
                st.f.parts.push(Part {
                    p,
                    r: r_eff,
                    c: self.color * (base_pw * strength * g),
                });
            }
        }

        // Trailing dust 0.3..2.2 m behind the uneven front
        if self.dust > 0. {
            let dust_count = (count / 3).max(1);
            let dust_step = tau / dust_count as f32;
            for i in 0..dust_count {
                let am = i as f32 * dust_step;
                let h = |k: i32| hash(i, k, self.seed);
                let rd = (rr(am) - (0.3 + 1.9 * h(1))).max(0.1);
                let dp = v(
                    self.at.0 + am.cos() * rd,
                    0.06 + self.height * (0.35 + 0.75 * h(2)),
                    self.at.2 + am.sin() * rd,
                );
                if !self.back && dp.2 >= self.at.2 {
                    continue;
                }
                st.f.parts.push(Part {
                    p: dp,
                    r: 0.22 + 0.33 * h(3),
                    c: v(0.24, 0.22, 0.20) * (0.10 * self.dust * fade_dist * fade_end * now.dim),
                });
            }
        }

        if u < 0.5 && st.f.lights.len() < 15 {
            let lfade = 1. - ss(0.12, 0.5, u);
            st.f.lights.push(Light {
                p: v(self.at.0, 0.3, self.at.2),
                c: self.color * (5.5 * self.power * lfade * now.dim),
                soft: 0.,
                range: 14.,
                ..Light::DEF
            });
        }
    }
}
