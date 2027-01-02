//! "through": something dark and out of focus close to the lens (a door frame, bars, leaves, a curtain), so a shot is
//! seen from somewhere instead of from nowhere. It is painted on the finished picture, at the edges only, and slides
//! a little against the picture when the camera travels.
use reelcore::m::*;

pub const KINDS: [&str; 5] = ["door", "window", "bars", "leaves", "curtain"];

pub struct Through { pub kind: u8, /// -1: on the left, 1: on the right
    pub side: f32, pub dx: f32, pub dy: f32, pub grow: f32 }

impl Through {
    /// How much this dot is covered (0..1). `u` runs from the left edge (0) to the right (1), `v` from the top, both
    /// already turned so that the chosen side is the left one. `asp`: width over height.
    fn cover(&self, u: f32, v_: f32, asp: f32, soft: f32) -> f32 {
        // distance inside the shape, in parts of the picture's height
        let edge = |d: f32| sat(0.5 + d / soft);
        match self.kind {
            // a door frame at a slant, with the room's edge of the next panel behind it
            0 => edge((0.17 + 0.035 * v_ - u) * asp).max(edge((0.012 - (u - 0.215 - 0.035 * v_).abs()) * asp) * 0.85),
            // a window frame: all four sides, rounded inner corners
            1 => {
                let (x, y) = ((u - 0.5) * asp, v_ - 0.5);
                let (hx, hy, r) = (0.5 * asp - 0.075 * asp, 0.5 - 0.055, 0.035);
                let (qx, qy) = (x.abs() - hx + r, y.abs() - hy + r);
                let d = (qx.max(0.).powi(2) + qy.max(0.).powi(2)).sqrt() + qx.max(qy).min(0.) - r;
                edge(d)
            }
            // bars: two close on one side, one far over on the other
            2 => [0.075f32, 0.215, 0.935].iter().map(|&x| edge((0.020 - (u - x - 0.012 * v_).abs()) * asp)).fold(0., f32::max),
            // leaves in two corners
            3 => {
                let mut c = 0f32;
                for i in 0..46 {
                    let h = |k: i32| hash(i, k, 31);
                    let top = i < 28;
                    let (cx, cy) = if top { (h(1) * h(1) * 0.52, h(2) * h(2) * 0.30 * (1. - h(1) * 0.7)) } else { (1. - h(1) * h(1) * 0.46, 1. - h(2) * h(2) * 0.22) };
                    let a = h(3) * 6.3;
                    let (sn, cs) = a.sin_cos();
                    let (dx, dy) = ((u - cx) * asp, v_ - cy);
                    let (x, y) = (dx * cs + dy * sn, -dx * sn + dy * cs);
                    let (l, w) = (0.030 + 0.034 * h(4), 0.010 + 0.014 * h(5));
                    if x.abs() > l + soft || y.abs() > w + soft { continue }
                    let t = x / l;
                    c = c.max(edge(w * (1. - t * t).max(0.) - y.abs()) * if x.abs() < l { 1. } else { 0. });
                }
                c
            }
            // a curtain with soft folds
            _ => edge((0.16 + 0.045 * (v_ * 11.).sin() * v_ + 0.02 * (v_ * 29.).sin() + 0.05 * v_ * v_ - u) * asp),
        }
    }

    pub fn draw(&self, img: &mut [u8], w: usize, h: usize) {
        let asp = w as f32 / h as f32;
        // wide pictures need less of the edge than tall ones
        let narrow = if asp > 1. { 0.75 } else { 1. };
        let soft = if self.kind == 2 { 0.022 } else { 0.014 };
        let rows = h.div_ceil(16);
        std::thread::scope(|sc| {
            for (band, part) in img.chunks_mut(rows * w * 3).enumerate() {
                sc.spawn(move || {
                    for (off, p) in part.chunks_mut(3).enumerate() {
                        let i = band * rows * w + off;
                        let (x, y) = (((i % w) as f32 + 0.5) / w as f32, ((i / w) as f32 + 0.5) / h as f32);
                        let (mut u, mut v_) = (x - self.dx, y - self.dy);
                        // it grows about the middle as the camera closes in
                        u = 0.5 + (u - 0.5) / self.grow;
                        v_ = 0.5 + (v_ - 0.5) / self.grow;
                        if self.side > 0. && self.kind != 3 { u = 1. - u }
                        let c = self.cover(u / narrow + if u > 0.5 { (narrow - 1.) / narrow } else { 0. }, v_, asp, soft);
                        if c <= 0. { continue }
                        // almost black, keeping a breath of what lies behind, with grain so it does not band
                        let g = (hash((i % w) as i32, (i / w) as i32, 5) - 0.5) * 3.;
                        for (k, tint) in [9f32, 8., 11.].iter().enumerate() {
                            // solid things catch a little light along their inner edge, so they read even against night
                            let rim = if matches!(self.kind, 0 | 1 | 4) { 4. * c * (1. - c) * [30f32, 36., 50.][k] } else { 0. };
                            let dark = p[k] as f32 * 0.07 + tint + g + rim;
                            p[k] = (p[k] as f32 + (dark - p[k] as f32) * c * 0.97).clamp(0., 255.) as u8;
                        }
                    }
                });
            }
        });
    }
}
