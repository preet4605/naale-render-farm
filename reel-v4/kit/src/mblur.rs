//! Motion blur as a finishing pass: fast hands, feet, knees and held things leave a smear, and so does a camera that
//! sweeps. The picture before this one is set up (not drawn) to know where everything was, so it costs a few taps per
//! dot where something moved and nothing where nothing did.
use crate::stage::Stage;
use reelcore::{m::*, scene::Screen};

/// Part of the time between two pictures that the shutter is open.
const OPEN: f32 = 0.65;

struct Limb { a: V, b: V, a0: V, b0: V, r: f32, who: usize }
pub struct Blur {
    cam: V, f: V, r: V, u: V, th: f32,
    limbs: Vec<Limb>,
    /// Who owns which shapes in this picture: (who, groups, heads, solids).
    own: Vec<(usize, (usize, usize), (usize, usize), (usize, usize))>,
    k: f32,
}

/// The lens of a frame: forward, right, up and half the picture's height at one metre.
pub fn lens(s: &Stage) -> (V, V, V, f32) {
    let st = &s.f;
    let f = (st.tgt - st.cam).norm();
    let r0 = if f.1.abs() > 0.9995 { v(1., 0., 0.) } else { f.cross(v(0., 1., 0.)).norm() };
    let u0 = r0.cross(f);
    let (sn, cs) = st.roll.to_radians().sin_cos();
    (f, r0 * cs + u0 * sn, u0 * cs - r0 * sn, (st.fov.to_radians() * 0.5).tan())
}
/// The far end of a held thing: the part of it furthest from the hand.
fn end_of(s: &Stage, from: V, s0: usize, s1: usize) -> Option<V> {
    s.solids.get(s0..s1)?.iter().filter(|x| !x.endless() && x.r < 2.).map(|x| { let d = x.c - from; let l = d.len(); (l + x.r * 0.8, from + if l > 1e-4 { d * ((l + x.r * 0.8) / l) } else { d }) }).max_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
}

impl Blur {
    /// `now` and the same shot one picture earlier.
    pub fn between(now: &Stage, before: &Stage, k: f32) -> Blur {
        let (f, r, u, th) = lens(before);
        let mut limbs = vec![];
        for (who, g, z) in &now.figs {
            let Some((_, p, _)) = before.figs.iter().find(|x| x.0 == *who) else { continue };
            for i in 0..2 {
                let hand = |g: &crate::person::Fig| g.hands[i].pos + g.hands[i].f * (0.075 * z.hand);
                let toe = |g: &crate::person::Fig| g.feet[i] + g.footf[i] * (0.11 * z.k);
                let mut add = |a: V, b: V, a0: V, b0: V, r: f32| limbs.push(Limb { a, b, a0, b0, r: r * z.k, who: *who });
                add(g.el[i], hand(g), p.el[i], hand(p), 0.055);
                add(g.sho[i], g.el[i], p.sho[i], p.el[i], 0.060);
                add(g.knee[i], g.feet[i], p.knee[i], p.feet[i], 0.065);
                add(g.feet[i], toe(g), p.feet[i], toe(p), 0.060);
                add(g.hip[i], g.knee[i], p.hip[i], p.knee[i], 0.085);
            }
        }
        // what is held swings furthest
        for &(who, hand, s0, s1) in &now.held {
            let (Some((_, g, _)), Some((_, p, _))) = (now.figs.iter().find(|x| x.0 == who), before.figs.iter().find(|x| x.0 == who)) else { continue };
            let h = g.hands[hand].pos;
            let Some(tip) = end_of(now, h, s0, s1) else { continue };
            let Some(&(_, _, q0, q1)) = before.held.iter().find(|x| x.0 == who && x.1 == hand) else { continue };
            let h0 = p.hands[hand].pos;
            let Some(tip0) = end_of(before, h0, q0, q1) else { continue };
            limbs.push(Limb { a: h, b: tip, a0: h0, b0: tip0, r: 0.05, who });
        }
        let own = now.parts.clone();
        Blur { cam: before.f.cam, f, r, u, th, limbs, own, k }
    }

    fn mine(&self, owner: Option<i32>, who: usize, held: &[(usize, usize, usize, usize)]) -> bool {
        let Some(g) = owner else { return false };
        let g = g as i64;
        let within = |r: (usize, usize), base: i64| g - base >= r.0 as i64 && g - base < r.1 as i64;
        self.own.iter().any(|o| o.0 == who && (g < 1000 && g >= 0 && within(o.1, 0) || (1000..2000).contains(&g) && within(o.2, 1000) || g >= 2000 && within(o.3, 2000)))
            || g >= 2000 && held.iter().any(|h| h.0 == who && within((h.2, h.3), 2000))
    }

    pub fn draw(&self, img: &mut [u8], s: &Screen, held: &[(usize, usize, usize, usize)]) {
        let (w, h) = (s.w, s.h);
        let px = h as f32 / 960.;
        let src = img.to_vec();
        let k = self.k * OPEN;
        let get = |i: usize| v(src[i * 3] as f32, src[i * 3 + 1] as f32, src[i * 3 + 2] as f32);
        let put = |img: &mut [u8], i: usize, c: V| { img[i * 3] = (c.0 + 0.5) as u8; img[i * 3 + 1] = (c.1 + 0.5) as u8; img[i * 3 + 2] = (c.2 + 0.5) as u8 };
        let at = |x: f32, y: f32| (y.clamp(0., h as f32 - 1.) as usize) * w + x.clamp(0., w as f32 - 1.) as usize;
        // ---- the camera: everything slides the way it moved across the picture
        if (s.cam - self.cam).len() > 1e-4 || s.f.dot(self.f) < 0.999999 || s.u.dot(self.u) < 0.999999 {
            let asp = w as f32 / h as f32;
            for y in 0..h { for x in 0..w {
                let i = y * w + x;
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let p = s.cam + s.ray(fx, fy) * s.z[i].clamp(0.05, 300.);
                let d = p - self.cam;
                let z = d.dot(self.f);
                if z < 0.05 { continue }
                let q = z * self.th;
                let (x0, y0) = ((d.dot(self.r) / (q * asp) * 0.5 + 0.5) * w as f32, (0.5 - d.dot(self.u) / q * 0.5) * h as f32);
                let (mut mx, mut my) = ((fx - x0) * k, (fy - y0) * k);
                let l = (mx * mx + my * my).sqrt();
                if l < 2.5 * px { continue }
                let most = 60. * px;
                if l > most { mx *= most / l; my *= most / l }
                let n = ((l.min(most) / (2.5 * px)) as usize).clamp(2, 10);
                let mut c = v(0., 0., 0.);
                for j in 0..n { let t = j as f32 / (n - 1) as f32 - 0.5; c += get(at(fx + mx * t, fy + my * t)) }
                put(img, i, c * (1. / n as f32));
            } }
        }
        // ---- limbs and held things: a smear trailing where they came from
        let src2 = img.to_vec();
        let get2 = |i: usize| v(src2[i * 3] as f32, src2[i * 3 + 1] as f32, src2[i * 3 + 2] as f32);
        let mut done = vec![false; w * h];
        for m in &self.limbs {
            let (Some(a), Some(b), Some(a0), Some(b0)) = (s.project(m.a), s.project(m.b), s.project(m.a0), s.project(m.b0)) else { continue };
            // how each end has moved on screen, with the camera's own motion taken out
            let seen0 = |p: V, q: (f32, f32, f32, f32)| { let cam = s.project(p); cam.map_or((0., 0.), |c| ((c.0 - q.0) * k, (c.1 - q.1) * k)) };
            let (ma, mb) = (seen0(m.a, a0), seen0(m.b, b0));
            let far = (ma.0 * ma.0 + ma.1 * ma.1).max(mb.0 * mb.0 + mb.1 * mb.1).sqrt();
            if far < 7. * px { continue }
            let most = 70. * px;
            let cut = (most / far).min(1.);
            let (ma, mb) = ((ma.0 * cut, ma.1 * cut), (mb.0 * cut, mb.1 * cut));
            let (ra, rb) = (m.r * a.3, m.r * b.3);
            let rmax = ra.max(rb);
            let (ex, ey) = (b.0 - a.0, b.1 - a.1);
            let el = (ex * ex + ey * ey).max(1e-3);
            let xs = [a.0, b.0, a.0 - ma.0, b.0 - mb.0];
            let ys = [a.1, b.1, a.1 - ma.1, b.1 - mb.1];
            let lo = |q: [f32; 4]| q.iter().fold(f32::MAX, |m, x| m.min(*x)) - rmax - 2.;
            let hi = |q: [f32; 4]| q.iter().fold(f32::MIN, |m, x| m.max(*x)) + rmax + 2.;
            let (x0, x1) = (lo(xs).max(0.) as usize, (hi(xs).max(0.) as usize + 1).min(w));
            let (y0, y1) = (lo(ys).max(0.) as usize, (hi(ys).max(0.) as usize + 1).min(h));
            let near = a.2.min(b.2);
            for y in y0..y1 { for x in x0..x1 {
                let i = y * w + x;
                if done[i] { continue }
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                // the nearest place along the limb, looking half a smear ahead
                let half = ((ma.0 + mb.0) * 0.25, (ma.1 + mb.1) * 0.25);
                let t = sat(((fx + half.0 - a.0) * ex + (fy + half.1 - a.1) * ey) / el);
                let (mx, my) = (mix(ma.0, mb.0, t), mix(ma.1, mb.1, t));
                let l = (mx * mx + my * my).sqrt();
                if l < 2. * px { continue }
                let n = ((l / (2. * px)) as usize).clamp(6, 24);
                // taps start at a different place in every dot, so the trail has no bands
                let jit = (52.9829189 * (0.06711056 * fx + 0.00583715 * fy).fract()).fract();
                let mut c = v(0., 0., 0.);
                let mut hits = 0.;
                for j in 1..=n {
                    let u = (j as f32 - jit) / n as f32;
                    let (qx, qy) = (fx + mx * u, fy + my * u);
                    let s_ = sat(((qx - a.0) * ex + (qy - a.1) * ey) / el);
                    let (cx, cy) = (a.0 + ex * s_, a.1 + ey * s_);
                    if (qx - cx).powi(2) + (qy - cy).powi(2) > mix(ra, rb, s_).powi(2) || qx < 0. || qy < 0. || qx >= w as f32 || qy >= h as f32 { continue }
                    let q = at(qx, qy);
                    if !self.mine(s.owner(q), m.who, held) { continue }
                    // newest first: the trail fades toward where the limb was
                    let fade = 1. - 0.7 * u;
                    c += get2(q) * fade;
                    hits += fade;
                }
                // something in front of the limb is not smeared over
                if hits <= 0. || s.z[i] < near - 0.30 { continue }
                let cover = sat(hits / (n as f32 * 0.45)) * 0.68;
                put(img, i, mixv(get2(i), c * (1. / hits), cover));
                done[i] = true;
            } }
        }
    }
}
