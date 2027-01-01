//! What a hit draws over the finished picture: drawn impact pictures, speed lines, cracks, smear, ring, debris, dust.
//! Everything works on screen dots with the engine's own depth, surface direction and who-is-who, and is a function of the
//! film and the picture number only.
use reelcore::{m::*, scene::Screen};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Style { Ink, Invert, Colour, Silhouette, Crack, Real }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Surface { Ground, Air, Skin, Cloth, Metal }

/// One hit at one picture.
#[derive(Clone)]
pub struct Paint {
    /// Picture counted from contact, and the length of each stage.
    pub n: i32, pub before: i32, pub drawn: i32, pub stop: i32, pub release: i32, pub settle: i32, pub fps: f32, pub power: f32,
    pub style: Style, pub cracked: bool, pub colours: [V; 3],
    pub point: V, pub dir: V, pub normal: V, pub surface: Surface, pub albedo: V,
    pub smear: f32, pub dark: f32, pub core: f32, pub lines: f32, pub ring: f32, pub debris: f32, pub split: f32, pub slam: bool, pub seed: i32,
    /// Path of the striking hand or foot over the last picture and a half, and its thickness in metres.
    pub trail: Vec<V>, pub trail_r: f32,
    /// Heads in the picture: middle and radius. Lines keep off them.
    pub faces: Vec<(V, f32)>,
    /// Who is who: shape groups (from, to, layer) and a layer for each head. 1 = who hits, 2 = who is hit, 3 = others.
    pub layers: Vec<(usize, usize, u8)>, pub heads: Vec<u8>,
}

struct Canvas<'a> { img: &'a mut [u8], w: usize, h: usize }
impl Canvas<'_> {
    #[inline(always)] fn get(&self, i: usize) -> V { v(self.img[i * 3] as f32 / 255., self.img[i * 3 + 1] as f32 / 255., self.img[i * 3 + 2] as f32 / 255.) }
    #[inline(always)] fn put(&mut self, i: usize, c: V) { self.img[i * 3] = (sat(c.0) * 255. + 0.5) as u8; self.img[i * 3 + 1] = (sat(c.1) * 255. + 0.5) as u8; self.img[i * 3 + 2] = (sat(c.2) * 255. + 0.5) as u8 }
    #[inline(always)] fn blend(&mut self, i: usize, c: V, a: f32) { if a > 0.004 { let o = self.get(i); self.put(i, mixv(o, c, a.min(1.))) } }
    /// A tapered line with round ends; `keep` says which dots may be painted.
    #[allow(clippy::too_many_arguments)]
    fn line(&mut self, a: (f32, f32), b: (f32, f32), wa: f32, wb: f32, c: V, al: f32, keep: &dyn Fn(usize, f32, f32) -> bool) {
        let m = wa.max(wb) * 0.5 + 1.;
        let (x0, x1) = ((a.0.min(b.0) - m).max(0.) as usize, ((a.0.max(b.0) + m).max(0.) as usize + 1).min(self.w));
        let (y0, y1) = ((a.1.min(b.1) - m).max(0.) as usize, ((a.1.max(b.1) + m).max(0.) as usize + 1).min(self.h));
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l2 = (dx * dx + dy * dy).max(1e-4);
        for y in y0..y1 { for x in x0..x1 {
            let (px, py) = (x as f32 + 0.5 - a.0, y as f32 + 0.5 - a.1);
            let t = sat((px * dx + py * dy) / l2);
            let d = ((px - dx * t).powi(2) + (py - dy * t).powi(2)).sqrt();
            let k = sat(mix(wa, wb, t) * 0.5 + 0.5 - d);
            if k > 0. { let i = y * self.w + x; if keep(i, x as f32, y as f32) { self.blend(i, c, k * al) } }
        } }
    }
    /// A soft round spot.
    fn spot(&mut self, at: (f32, f32), r: f32, c: V, al: f32, keep: &dyn Fn(usize, f32, f32) -> bool) {
        if r < 0.3 { return }
        let (x0, x1) = ((at.0 - r).max(0.) as usize, ((at.0 + r).max(0.) as usize + 1).min(self.w));
        let (y0, y1) = ((at.1 - r).max(0.) as usize, ((at.1 + r).max(0.) as usize + 1).min(self.h));
        for y in y0..y1 { for x in x0..x1 {
            let d = ((x as f32 + 0.5 - at.0).powi(2) + (y as f32 + 0.5 - at.1).powi(2)).sqrt() / r;
            if d < 1. { let i = y * self.w + x; if keep(i, x as f32, y as f32) { self.blend(i, c, al * (1. - d * d).powi(2)) } }
        } }
    }
    /// A small sharp flake.
    fn chip(&mut self, at: (f32, f32), r: f32, turn: f32, c: V, al: f32, keep: &dyn Fn(usize, f32, f32) -> bool) {
        let p: [(f32, f32); 3] = std::array::from_fn(|k| { let a = turn + k as f32 * 2.094 + if k == 1 { 0.5 } else { 0. }; let l = r * [1.6, 0.9, 0.7][k]; (at.0 + a.cos() * l, at.1 + a.sin() * l) });
        let (x0, x1) = ((at.0 - 2. * r).max(0.) as usize, ((at.0 + 2. * r).max(0.) as usize + 1).min(self.w));
        let (y0, y1) = ((at.1 - 2. * r).max(0.) as usize, ((at.1 + 2. * r).max(0.) as usize + 1).min(self.h));
        let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[1].1 - p[0].1) * (p[2].0 - p[0].0);
        let sg = if area >= 0. { 1. } else { -1. };
        for y in y0..y1 { for x in x0..x1 {
            let (qx, qy) = (x as f32 + 0.5, y as f32 + 0.5);
            let mut inside = 1e9f32;
            for k in 0..3 { let (a, b) = (p[k], p[(k + 1) % 3]); let (ex, ey) = (b.0 - a.0, b.1 - a.1); let l = (ex * ex + ey * ey).sqrt().max(1e-4); inside = inside.min(sg * (ex * (qy - a.1) - ey * (qx - a.0)) / l) }
            let k = sat(inside + 0.5);
            if k > 0. { let i = y * self.w + x; if keep(i, x as f32, y as f32) { self.blend(i, c, k * al) } }
        } }
    }
}

fn lum(c: V) -> f32 { c.0 * 0.3 + c.1 * 0.59 + c.2 * 0.11 }
/// A surface colour of the film (linear light) as it looks on screen.
fn screen(c: V) -> V { v(sat(c.0).powf(0.4545), sat(c.1).powf(0.4545), sat(c.2).powf(0.4545)) }
/// Saturated red is not allowed to fill the screen: push such a colour toward orange and darken it.
fn calm(c: V) -> V { if c.0 > 0.55 && c.1 < 0.25 * c.0 && c.2 < 0.25 * c.0 { v(c.0 * 0.80, c.0 * 0.24, c.2) } else { c } }

pub fn draw(all: &[Paint], img: &mut [u8], s: &Screen) {
    let (w, h) = (s.w, s.h);
    let mut cv = Canvas { img, w, h };
    for p in all { one(p, &mut cv, s) }
}

fn one(p: &Paint, cv: &mut Canvas, s: &Screen) {
    let (w, h) = (s.w, s.h);
    let px = h as f32 / 960.;
    let n = p.n;
    let stop = p.stop;
    // who is seen at each dot
    let layer: Vec<u8> = (0..w * h).map(|i| match s.owner(i) {
        Some(g) if (1000..2000).contains(&g) => p.heads.get(g as usize - 1000).copied().unwrap_or(3),
        Some(g) if (0..1000).contains(&g) || g >= 2000 => p.layers.iter().find(|l| (g as usize) >= l.0 && (g as usize) < l.1).map(|l| l.2).unwrap_or(0),
        _ => 0,
    }).collect();
    let mark = s.project(p.point);
    let c2 = mark.map(|m| (m.0, m.1)).unwrap_or((w as f32 * 0.5, h as f32 * 0.5));
    let dir2 = match (mark, s.project(p.point + p.dir * 0.25)) { (Some(a), Some(b)) => { let (x, y) = (b.0 - a.0, b.1 - a.1); let l = (x * x + y * y).sqrt(); if l > 1. { (x / l, y / l) } else { (1., 0.) } } _ => (1., 0.) };
    let faces: Vec<(f32, f32, f32)> = p.faces.iter().filter_map(|(c, r)| s.project(*c).map(|q| (q.0, q.1, r * q.3))).collect();
    let core_r = 0.038 * h as f32;
    // lines never cover a face or the point of contact
    let open = |x: f32, y: f32| faces.iter().all(|f| (x - f.0).powi(2) + (y - f.1).powi(2) > f.2 * f.2) && (x - c2.0).powi(2) + (y - c2.1).powi(2) > core_r * core_r;
    let pic = n + 40;
    let rnd = |i: i32, k: i32| hash(i, k, p.seed);
    let flick = |i: i32, k: i32| hash(i * 31 + pic, k, p.seed + 5) - 0.5;
    let drawn = p.style != Style::Real && p.style != Style::Crack;
    // ---- the background steps back just before and during the hit
    if !drawn && p.dark > 0. {
        let k = 0.34 * p.power * p.dark * ss(-4., -1., n as f32) * (1. - ss(stop as f32, (stop + p.release) as f32, n as f32));
        if k > 0.005 { for i in 0..w * h { if layer[i] == 0 { let c = cv.get(i); cv.put(i, c * (1. - k)) } } }
    }
    if n >= 1 && n <= p.drawn && p.style != Style::Real { styled(p, cv, s, &layer, c2, pic) }
    // ---- smear along the real path of the fist or foot
    if n < 0 && p.smear > 0. && p.trail.len() > 1 {
        let pts: Vec<(f32, f32, f32, f32)> = p.trail.iter().filter_map(|q| s.project(*q)).collect();
        if pts.len() == p.trail.len() {
            let last = pts[pts.len() - 1];
            let (x, y) = ((last.0 as i32).clamp(0, w as i32 - 1) as usize, (last.1 as i32).clamp(0, h as i32 - 1) as usize);
            let mut col = v(0., 0., 0.); let mut cnt = 0.;
            for dy in -2i32..=2 { for dx in -2i32..=2 { let j = ((y as i32 + dy * 2).clamp(0, h as i32 - 1) as usize) * w + (x as i32 + dx * 2).clamp(0, w as i32 - 1) as usize; if layer[j] != 0 { col += cv.get(j); cnt += 1. } } }
            let col = if cnt > 0. { mixv(col * (1. / cnt), v(1., 0.95, 0.85), 0.35) } else { v(0.9, 0.86, 0.78) };
            let near = last.2;
            let keep = |i: usize, x: f32, y: f32| s.z[i] > near - 0.10 && faces.iter().all(|f| (x - f.0).powi(2) + (y - f.1).powi(2) > f.2 * f.2 * 0.8);
            for lane in -2i32..=2 {
                for k in 0..pts.len() - 1 {
                    let (a, b) = (pts[k], pts[k + 1]);
                    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                    let l = (dx * dx + dy * dy).sqrt();
                    if l < 0.5 { continue }
                    let r = p.trail_r * b.3;
                    let off = (-dy / l * lane as f32 * r * 0.42, dx / l * lane as f32 * r * 0.42);
                    let t = (k + 1) as f32 / (pts.len() - 1) as f32;
                    let wd = r * (0.20 + 0.55 * t) * (1. - 0.16 * lane.abs() as f32) * (0.8 + 0.4 * rnd(lane + 9, 3));
                    cv.line((a.0 + off.0, a.1 + off.1), (b.0 + off.0, b.1 + off.1), wd * 0.8, wd, col, p.smear * (0.10 + 0.55 * t * t), &keep);
                }
            }
        }
    }
    // ---- cracks from the point
    if p.cracked && n >= 1 && n <= stop && mark.is_some() {
        let keep = |_: usize, x: f32, y: f32| open(x, y);
        let grow = ss(0., 2., n as f32);
        for b in 0..9 {
            let mut a = (b as f32 + 0.8 * rnd(b, 11)) / 9. * std::f32::consts::TAU;
            let mut q = (c2.0 + a.cos() * core_r, c2.1 + a.sin() * core_r);
            let segs = 3 + (rnd(b, 12) * 5.) as i32;
            for k in 0..segs {
                a += (rnd(b * 17 + k, 13) - 0.5) * 1.5 + flick(b * 17 + k, 14) * 0.10;
                let l = (0.018 + 0.045 * rnd(b * 17 + k, 15)) * h as f32 * grow * (0.6 + 0.6 * p.power);
                let e = (q.0 + a.cos() * l, q.1 + a.sin() * l);
                let wd = |k: i32| (4.2 * (1. - k as f32 / segs as f32) + 0.8) * px;
                cv.line(q, e, wd(k) + 2.4 * px, wd(k + 1) + 2.4 * px, v(0.02, 0.02, 0.04), 0.85, &keep);
                cv.line(q, e, wd(k), wd(k + 1), v(0.96, 0.96, 1.), 1., &keep);
                if k == 1 && rnd(b, 16) > 0.45 {
                    let a2 = a + if rnd(b, 17) > 0.5 { 0.9 } else { -0.9 };
                    let e2 = (e.0 + a2.cos() * l * 0.9, e.1 + a2.sin() * l * 0.9);
                    cv.line(e, e2, wd(k) * 0.7, 0.8 * px, v(0.96, 0.96, 1.), 1., &keep);
                }
                q = e;
            }
        }
    }
    // ---- speed lines along the blow
    if p.lines > 0. && n >= 0 && n <= stop + 2 && mark.is_some() {
        let base = dir2.1.atan2(dir2.0);
        let count = ((10. + 30. * p.power) * p.lines) as i32;
        let al = if n >= 1 && n <= p.drawn.max(1) { 1. } else if n == 0 { 0.6 } else { 0.55 * (1. - ss(p.drawn as f32, stop as f32 + 1., n as f32)) };
        let keep = |_: usize, x: f32, y: f32| open(x, y);
        for k in 0..count {
            let ahead = rnd(k, 1) < 0.70;
            let a = base + if ahead { (rnd(k, 2) - 0.5) * 1.8 } else { std::f32::consts::PI + (rnd(k, 2) - 0.5) * 0.9 } + flick(k, 3) * 0.09;
            let r0 = h as f32 * (0.050 + 0.13 * rnd(k, 4) + 0.02 * flick(k, 5));
            let len = h as f32 * (0.04 + 0.34 * rnd(k, 6).powf(1.6)) * (0.55 + 0.6 * p.power);
            let wd = px * (2.2 + 11. * rnd(k, 7).powi(3)) * p.power.sqrt();
            let at = |r: f32| (c2.0 + a.cos() * r, c2.1 + a.sin() * r);
            let mid = at(r0 + len * 0.5);
            let (x, y) = ((mid.0 as i32).clamp(0, w as i32 - 1) as usize, (mid.1 as i32).clamp(0, h as i32 - 1) as usize);
            // black lines belong to the drawn pictures only
            let col = if n >= 1 && n <= p.drawn && lum(cv.get(y * w + x)) > 0.55 { v(0.02, 0.02, 0.03) } else { v(0.97, 0.95, 0.90) };
            if rnd(k, 8) < 0.3 {
                cv.line(at(r0), at(r0 + len * 0.45), wd * 0.1, wd * 0.6, col, al, &keep);
                cv.line(at(r0 + len * (0.58 + 0.1 * rnd(k, 9))), at(r0 + len), wd * 0.6, wd, col, al, &keep);
            } else { cv.line(at(r0), at(r0 + len), wd * 0.1, wd, col, al, &keep) }
        }
    }
    let age = (n - stop) as f32 / p.fps;
    // ---- shock ring: bends the picture, lies on the ground, the wall or across the blow
    if p.ring > 0. && n > stop && age < 0.30 {
        let (centre, normal) = if p.slam || p.point.1 < 0.40 { (v(p.point.0, 0.02, p.point.2), v(0., 1., 0.)) } else { (p.point, (p.dir + (s.cam - p.point).norm() * 0.75 + p.normal * -0.2).norm()) };
        let e1 = normal.cross(if normal.1.abs() > 0.9 { v(1., 0., 0.) } else { v(0., 1., 0.) }).norm();
        let e2 = normal.cross(e1);
        let r = (0.08 + 0.95 * p.power * (1. - (-6.0 * age).exp())) * p.ring.min(2.);
        let fade = 1. - ss(0.06, 0.30, age);
        let pts: Vec<Option<(f32, f32, f32, f32)>> = (0..=64).map(|k| { let a = k as f32 / 64. * std::f32::consts::TAU; let rr = r * (1. + 0.05 * (noise(v(k as f32 * 0.4, age * 9., p.seed as f32)) - 0.5) * 2.); s.project(centre + (e1 * a.cos() + e2 * a.sin()) * rr) }).collect();
        let band = h as f32 * 0.016 * (1. + age * 2.);
        let mut best = vec![(1e9f32, 0f32, 0f32); w * h];
        for k in 0..64 {
            let (Some(a), Some(b)) = (pts[k], pts[k + 1]) else { continue };
            let (x0, x1) = ((a.0.min(b.0) - band).max(0.) as usize, ((a.0.max(b.0) + band).max(0.) as usize + 1).min(w));
            let (y0, y1) = ((a.1.min(b.1) - band).max(0.) as usize, ((a.1.max(b.1) + band).max(0.) as usize + 1).min(h));
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let l2 = (dx * dx + dy * dy).max(1e-4);
            let ln = l2.sqrt();
            for y in y0..y1 { for x in x0..x1 {
                let (qx, qy) = (x as f32 + 0.5 - a.0, y as f32 + 0.5 - a.1);
                let t = sat((qx * dx + qy * dy) / l2);
                let d = ((qx - dx * t).powi(2) + (qy - dy * t).powi(2)).sqrt();
                let i = y * w + x;
                if d < best[i].0 && s.z[i] > mix(a.2, b.2, t) - 0.15 {
                    let side = if qx * dy - qy * dx >= 0. { 1. } else { -1. };
                    best[i] = (d, dy / ln * side, -dx / ln * side);
                }
            } }
        }
        let src = cv.img.to_vec();
        let amp = h as f32 * 0.024 * fade * p.power;
        for y in 0..h { for x in 0..w {
            let i = y * w + x;
            let (d, ox, oy) = best[i];
            if d >= band { continue }
            // never over a face: bent eyes and mouths read as two faces
            if faces.iter().any(|f| (x as f32 - f.0).powi(2) + (y as f32 - f.1).powi(2) < f.2 * f.2 * 2.0) { continue }
            let k = 1. - d / band;
            let (sx, sy) = ((x as f32 - ox * amp * k).clamp(0., w as f32 - 1.) as usize, (y as f32 - oy * amp * k).clamp(0., h as f32 - 1.) as usize);
            let j = sy * w + sx;
            let c = v(src[j * 3] as f32, src[j * 3 + 1] as f32, src[j * 3 + 2] as f32) * (1. / 255.);
            let light = if p.slam { 0.24 } else { 0.13 } * fade * k * k;
            cv.put(i, c + v(light, light, light));
        } }
    }
    // ---- debris and dust, thrown along the blow; slow while everything stands still
    if p.debris > 0. && n >= 1 && n <= stop + p.release + p.settle + 14 {
        let tau = if n <= stop { (n - 1) as f32 / p.fps * 0.22 } else { (stop - 1).max(0) as f32 / p.fps * 0.22 + age };
        let ground = p.surface == Surface::Ground || p.slam;
        let base = match p.surface { Surface::Skin => v(0.75, 0.62, 0.55), _ => screen(p.albedo) };
        let up = if ground { 1.0f32 } else { 0.25 };
        let push = if ground { v(p.dir.0, 0., p.dir.2) * 0.35 } else { p.dir };
        // dust first, then the harder bits over it
        let dust = v(0.52, 0.48, 0.43);
        // no cloud while everything is held: it rolls out when the body is let loose
        let fall = ss(0.04, 0.16, tau) * (1. - ss(0.45, 1.25, tau));
        for k in 0..((8. + 22. * p.power) * p.debris * if ground { 2.2 } else { 1. }) as i32 {
            let a = rnd(k, 31) * std::f32::consts::TAU;
            let spread = v(a.cos(), if ground { 0.15 * rnd(k, 32) } else { rnd(k, 32) - 0.4 }, a.sin());
            let vel = push * (0.25 + 0.9 * rnd(k, 33)) * p.power + spread * (if ground { 0.7 + 1.1 * rnd(k, 34) } else { 0.12 + 0.35 * rnd(k, 34) });
            // off the ground the dust runs out in a wide ring along the floor
            let q = if ground { v(p.point.0, 0.05 + (0.10 + 0.25 * rnd(k, 37)) * tau, p.point.2) + v(a.cos(), 0., a.sin()) * ((0.30 + 0.85 * p.power * (1. - (-3.5 * tau).exp())) * (0.65 + 0.55 * rnd(k, 34))) + push * 0.15 }
                else { p.point + spread * 0.04 + vel * ((1. - (-4. * tau).exp()) / 4.) + v(0., 0.06 * tau, 0.) };
            let Some(at) = s.project(q) else { continue };
            let r = (0.022 + 0.075 * (1. - (-3.5 * tau).exp()) * (0.4 + rnd(k, 35))) * at.3 * (0.5 + 0.6 * p.power);
            let near = at.2;
            let keep = |i: usize, x: f32, y: f32| s.z[i] > near - 0.12 && faces.iter().all(|f| (x - f.0).powi(2) + (y - f.1).powi(2) > f.2 * f.2);
            cv.spot((at.0, at.1), r * if ground { 2.5 } else { 1. }, mixv(dust, base, 0.35) * (0.8 + 0.4 * rnd(k, 36)) * if ground { 1.3 } else { 1. }, if ground { 0.40 } else if p.surface == Surface::Metal { 0.04 } else { 0.11 } * fall, &keep);
        }
        for k in 0..((18. + 60. * p.power) * p.debris) as i32 {
            let d = v(rnd(k, 41) - 0.5, rnd(k, 42) - 0.5, rnd(k, 43) - 0.5).norm();
            let vel = push * (0.5 + 2.6 * rnd(k, 44)) * p.power + d * (0.2 + 1.2 * rnd(k, 45)) + v(0., up * (0.4 + 1.3 * rnd(k, 46)), 0.);
            let pos = |t: f32| { let q = p.point + d * 0.025 + vel * ((1. - (-2.2 * t).exp()) / 2.2) - v(0., 2.4 * t * t, 0.); v(q.0, q.1.max(0.012), q.2) };
            let q = pos(tau);
            let Some(at) = s.project(q) else { continue };
            let near = at.2;
            let keep = |i: usize, x: f32, y: f32| s.z[i] > near - 0.08 && open(x, y);
            let al = 1. - ss(0.55, 1.1, tau + 0.3 * rnd(k, 47));
            if p.surface == Surface::Metal && k % 2 == 0 {
                // metal throws sparks
                if tau < 0.45 { if let Some(b) = s.project(pos((tau - 0.035).max(0.))) { cv.line((b.0, b.1), (at.0, at.1), 0.4 * px, (1.2 + 1.8 * rnd(k, 48)) * px, v(1., 0.80, 0.38), 1. - ss(0.25, 0.45, tau), &keep) } }
                continue
            }
            let r = ((0.004 + 0.017 * rnd(k, 48).powi(3)) * at.3 * if ground { 1.6 } else { 1. }).max(0.9 * px);
            let shade = 0.45 + 0.75 * rnd(k, 49);
            cv.chip((at.0, at.1), r, rnd(k, 50) * 6.3 + tau * (rnd(k, 51) - 0.5) * 30., base * shade, al, &keep);
        }
    }
    // ---- the small bright core at the point, on the contact picture
    if p.core > 0. && (n == 0 || n == 1 && p.drawn == 0) && mark.is_some() {
        let r = h as f32 * 0.030 * (0.5 + p.power) * p.core * if n == 0 { 1. } else { 0.6 };
        let all = |_: usize, _: f32, _: f32| true;
        cv.spot(c2, r * 1.9, v(1., 0.72, 0.35), 0.75, &all);
        cv.spot(c2, r, v(1., 0.95, 0.80), 1., &all);
        for k in 0..7 { let a = (k as f32 + rnd(k, 61)) / 7. * std::f32::consts::TAU; let l = r * (1.3 + 1.9 * rnd(k, 62)); cv.line((c2.0 + a.cos() * r * 0.5, c2.1 + a.sin() * r * 0.5), (c2.0 + a.cos() * l, c2.1 + a.sin() * l), 3.0 * px, 0.4 * px, v(1., 0.92, 0.72), 0.95, &all) }
    }
    // ---- colour split at the edges, two pictures at most
    if p.split > 0. && (n == 1 || n == 2) {
        let src = cv.img.to_vec();
        let k = h as f32 * 0.0048 * p.split * p.power * if n == 1 { 1. } else { 0.55 };
        for y in 0..h { for x in 0..w {
            let (dx, dy) = ((x as f32 / w as f32 - 0.5) * 2., (y as f32 / h as f32 - 0.5) * 2.);
            let rr = (dx * dx + dy * dy).sqrt();
            let e = ss(0.35, 1.0, rr);
            if e <= 0. { continue }
            let at = |sg: f32| { let xx = (x as f32 + sg * dx / rr * k * e).clamp(0., w as f32 - 1.) as usize; let yy = (y as f32 + sg * dy / rr * k * e).clamp(0., h as f32 - 1.) as usize; (yy * w + xx) * 3 };
            let i = (y * w + x) * 3;
            cv.img[i] = src[at(-1.)];
            cv.img[i + 2] = src[at(1.) + 2];
        } }
    }
}

/// One drawn impact picture: background, the two fighters and the edges between them each get their own treatment.
fn styled(p: &Paint, cv: &mut Canvas, s: &Screen, layer: &[u8], c2: (f32, f32), pic: i32) {
    let (w, h) = (s.w, s.h);
    let px = h as f32 / 960.;
    let src = cv.img.to_vec();
    let get = |i: usize| v(src[i * 3] as f32, src[i * 3 + 1] as f32, src[i * 3 + 2] as f32) * (1. / 255.);
    let lamp = p.point + (s.cam - p.point).norm() * 0.45 - p.dir * 0.15;
    let [c0, c1, c3] = [calm(p.colours[0]), calm(p.colours[1]), calm(p.colours[2])];
    // film colours are given as seen on screen
    let [c0, c1, c3] = [screen(c0), screen(c1), screen(c3)];
    let seed = p.seed as f32 * 0.13 + pic as f32 * 7.1;
    // rows are shared between the processor's threads; each dot depends only on the picture as it was
    let dot = |x: usize, y: usize| -> V {
        let i = y * w + x;
        let me = layer[i];
        // rough ink edges: the reach of a line wavers along it
        let wob = noise(v(x as f32 / (22. * px), y as f32 / (22. * px), seed));
        let reach = ((1.2 + 3.4 * wob * wob) * px).round().max(1.) as i32;
        let (mut outline, mut fold, mut seam, mut near_fighter, mut between) = (false, false, false, 0u8, false);
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            for (k, r) in [(0, reach), (1, (reach / 2).max(1))] {
                let (xx, yy) = (x as i32 + dx * r, y as i32 + dy * r);
                if xx < 0 || yy < 0 || xx >= w as i32 || yy >= h as i32 { continue }
                let j = yy as usize * w + xx as usize;
                let o = layer[j];
                if o != me { if me != 0 && o == 0 { outline = true } if me == 0 && o != 0 { near_fighter = o } if me != 0 && o != 0 { between = true } }
                else if k == 1 { if (s.z[j] - s.z[i]).abs() > 0.035 * s.z[i] { fold = true } else if s.id[j] != s.id[i] { seam = true } }
            }
        }
        let l = lum(get(i));
        let n = s.n.get(i).copied().unwrap_or(v(0., 0., 1.));
        // only the fighters are lit anew, so only their dots pay for it
        let facing = if me != 0 { let at = s.cam + s.ray(x as f32 + 0.5, y as f32 + 0.5) * s.z[i]; n.dot((lamp - at).norm()) } else { 0. };
        // how lit, mixing the light of the burst with the picture as it was
        let tone = if me != 0 { 0.55 * sat(facing) + 0.75 * l + 0.10 * (noise(v(x as f32 / (3.5 * px), y as f32 / (3.5 * px), seed)) - 0.5) } else { 0. };
        let face = me != 0 && s.owner(i).is_some_and(|g| (1000..2000).contains(&g));
        let lit = tone > if face { 0.34 } else { 0.52 };
        let c = match p.style {
            Style::Ink => {
                if me != 0 { if outline || between || fold || (seam && face) { v(0.02, 0.02, 0.02) } else if lit { v(0.93, 0.92, 0.88) } else { v(0.07, 0.07, 0.07) } }
                else if near_fighter != 0 { v(0.93, 0.92, 0.88) }
                else if (fold || seam) && wob > 0.42 { v(0.50, 0.49, 0.47) } else if l > 0.82 { v(0.75, 0.74, 0.70) } else { v(0.035, 0.035, 0.04) }
            }
            Style::Invert => {
                if me != 0 { let ink = if face && seam { !(l < 0.45) } else { l > 0.40 || facing > 0.75 }; if outline || between { v(0.03, 0.03, 0.04) } else if ink { v(0.06, 0.06, 0.08) } else { v(0.92, 0.93, 0.95) } }
                else if near_fighter != 0 { v(0.04, 0.04, 0.05) }
                // one clean paper tone with the set's edges drawn on it; what was black stays dark
                else if fold || seam && wob > 0.55 { v(0.10, 0.10, 0.12) } else if l < 0.10 || l > 0.86 { v(0.20, 0.20, 0.22) } else { v(0.74, 0.74, 0.76) }
            }
            Style::Colour => {
                if me != 0 { if outline || between || fold { c0 } else if seam && face { c0 } else if lit { c3 } else { c1 } }
                else if near_fighter != 0 { c3 }
                else if (fold || seam) && wob > 0.45 { c1 } else { c0 }
            }
            Style::Silhouette => {
                let (dx, dy) = (x as f32 - c2.0, y as f32 - c2.1);
                let d = (dx * dx + dy * dy).sqrt() / h as f32;
                let a = dy.atan2(dx);
                let ray = noise(v(a.cos() * 7.5, a.sin() * 7.5, seed * 0.07));
                let burst = ss(0.62, 0.04, d * (0.55 + 0.95 * ray));
                if me != 0 {
                    if between && !outline { v(0.95, 0.78, 0.45) }
                    else if (outline || fold) && facing > 0.30 && d < 0.42 { v(0.98, 0.66, 0.26) }
                    else if face && seam { v(0.16, 0.08, 0.05) } else { v(0.025, 0.018, 0.022) }
                } else if near_fighter != 0 { v(0.96, 0.84, 0.56) }
                else { let c = mixv(v(0.13, 0.045, 0.035), v(0.93, 0.70, 0.36), burst); let c = mixv(c, v(0.97, 0.90, 0.70), ss(0.75, 1.0, burst)); if fold { c * 0.55 } else { c } }
            }
            _ => get(i),
        };
        c
    };
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).min(16);
    let per = (h + threads - 1) / threads;
    let sum: f32 = std::thread::scope(|sc| {
        let parts: Vec<_> = cv.img.chunks_mut(w * 3 * per).enumerate().map(|(k, out)| { let dot = &dot; sc.spawn(move || {
            let mut part = Canvas { img: out, w, h: 0 };
            let mut sum = 0.;
            for i in 0..part.img.len() / 3 { let c = dot(i % w, k * per + i / w); sum += lum(c); part.put(i, c) }
            sum
        }) }).collect();
        parts.into_iter().map(|p| p.join().unwrap_or(0.)).sum()
    });
    // never a white screen
    let mean = sum / (w * h) as f32;
    if mean > 0.70 { let k = 0.70 / mean; for i in 0..w * h { let c = cv.get(i); cv.put(i, c * k) } }
    // crack pictures keep the real colours, harder
    if p.style == Style::Crack { for i in 0..w * h { let c = cv.get(i); let k = if layer[i] == 0 { 0.55 } else { 1.0 }; let hard = |x: f32| (x - 0.42) * 1.30 + 0.42; cv.put(i, v(hard(c.0), hard(c.1), hard(c.2)) * k) } }
}
