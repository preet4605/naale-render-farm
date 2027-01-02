//! The manga looks: the finished picture redrawn as a drawn page. Outlines come from the shapes themselves (edges,
//! turns of a surface, one thing in front of another), shading from how light the 3D picture is, and faces are drawn
//! afresh on the heads: big eyes, inked brows and lids, a small nose, a mouth that shows the feeling. The features are
//! placed in the head's own space, so they turn, hide and grow with the head.
//!
//! One word picks the style: manga (black and white pencil), manga_color, manga_horror, manga_action, manga_comedy,
//! manga_drama.
use crate::face::{EYE, HAIR, LIP, MAW, SKIN, TOOTH};
use crate::stage::Stage;
use reelcore::{m::*, scene::Screen};

pub const NAMES: [&str; 6] = ["manga", "manga_color", "manga_horror", "manga_action", "manga_comedy", "manga_drama"];
/// The number a shot carries: 0 = not manga.
pub fn code(name: &str) -> u8 { NAMES.iter().position(|n| *n == name).map_or(0, |i| i as u8 + 1) }

/// How one genre is coloured and inked.
struct Style {
    colour: bool,
    paper: V,
    ink: V,
    /// how much of each thing's own colour stays; reds may be kept stronger
    sat: f32, red: f32,
    /// the tone under which the page goes solid black, and how much lighter or darker the washes are
    black: f32, lift: f32,
    /// pencil strokes on the set and in the shadows
    hatch: f32,
    /// heaviness of the outlines
    line: f32,
    /// eyes: how big, how far open, how big the iris
    eye: f32, open: f32, iris: f32,
    blush: f32, gloom: f32,
    /// how strongly the small marks of the set (grass, mortar, grain) are drawn
    detail: f32,
}
fn style(code: u8) -> Style {
    let s = Style { colour: true, paper: v(0.965, 0.950, 0.915), ink: v(0.115, 0.105, 0.135), sat: 1.15, red: 1., black: 0., lift: 0., hatch: 0.28, line: 1., eye: 1., open: 1., iris: 1., blush: 0., gloom: 0., detail: 1. };
    match code {
        1 => Style { colour: false, ink: v(0.115, 0.112, 0.130), hatch: 1., ..s },
        3 => Style { paper: v(0.855, 0.865, 0.815), ink: v(0.055, 0.045, 0.065), sat: 0.30, red: 3.6, black: 0.27, lift: -0.08, hatch: 0.75, line: 1.25, eye: 0.98, open: 1.08, iris: 0.52, gloom: 1., ..s },
        4 => Style { paper: v(0.975, 0.955, 0.920), ink: v(0.075, 0.060, 0.120), sat: 1.28, red: 1.1, black: 0.10, hatch: 0.40, line: 1.35, eye: 0.95, open: 0.78, iris: 0.92, ..s },
        5 => Style { paper: v(0.995, 0.975, 0.940), ink: v(0.230, 0.130, 0.170), sat: 1.18, lift: 0.17, hatch: 0.08, line: 1.15, eye: 1.14, iris: 1.08, blush: 1., detail: 0.25, ..s },
        6 => Style { paper: v(0.970, 0.925, 0.855), ink: v(0.200, 0.120, 0.110), sat: 0.72, lift: 0.06, hatch: 0.22, line: 0.85, iris: 1.05, blush: 0.45, detail: 0.7, ..s },
        _ => s,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Of { Set, Body, Head }

fn blur(a: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut t = vec![0f32; w * h];
    let mut out = vec![0f32; w * h];
    for y in 0..h {
        let row = &a[y * w..(y + 1) * w];
        let mut s = 0.;
        for i in 0..=2 * r { s += row[(i.saturating_sub(r)).min(w - 1)] }
        for x in 0..w { t[y * w + x] = s / (2 * r + 1) as f32; s += row[(x + r + 1).min(w - 1)] - row[x.saturating_sub(r)] }
    }
    for x in 0..w {
        let mut s = 0.;
        for i in 0..=2 * r { s += t[(i.saturating_sub(r)).min(h - 1) * w + x] }
        for y in 0..h { out[y * w + x] = s / (2 * r + 1) as f32; s += t[(y + r + 1).min(h - 1) * w + x] - t[y.saturating_sub(r) * w + x] }
    }
    out
}
/// One layer of pencil strokes: how much of this dot they cover. `a` is their slant, `gap` the space between them.
fn strokes(x: f32, y: f32, a: f32, gap: f32, wide: f32, k: f32) -> f32 {
    let (s, c) = a.sin_cos();
    let bend = noise(v(x / (55. * k), y / (55. * k), a)) * 5. * k;
    let u = x * c + y * s + bend;
    let n = (u / gap).floor();
    let along = -x * s + y * c;
    // each stroke is lifted and pressed on its own
    let press = noise(v(along / (38. * k), n * 7.31, a * 3.));
    let d = ((u / gap - n) - 0.5).abs() * gap;
    if press < 0.24 { return 0. }
    sat(wide * (0.4 + 0.9 * press) - d + 0.5)
}
/// Rows of dots, as printed tone: `much` 0..1 is how dark.
fn dots(x: f32, y: f32, gap: f32, much: f32) -> f32 {
    let (u, w) = ((x + y) * 0.7071, (y - x) * 0.7071);
    let du = (u / gap - (u / gap).floor() - 0.5) * gap;
    let dw = (w / gap - (w / gap).floor() - 0.5) * gap;
    sat(gap * (much / std::f32::consts::PI).sqrt() - (du * du + dw * dw).sqrt() + 0.5)
}
/// Distance from a point to a stretch of line on the face.
fn seg(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (ex, ey) = (b.0 - a.0, b.1 - a.1);
    let t = sat(((p.0 - a.0) * ex + (p.1 - a.1) * ey) / (ex * ex + ey * ey).max(1e-9));
    ((p.0 - a.0 - ex * t).powi(2) + (p.1 - a.1 - ey * t).powi(2)).sqrt()
}
fn srgb(c: V) -> V { v(c.0.max(0.).powf(0.4545), c.1.max(0.).powf(0.4545), c.2.max(0.).powf(0.4545)) }
/// Skin: one flat wash, warm and clean as drawn skin is painted, with one hard-edged shadow.
fn skin_wash(st: &Style, albedo: V, lit: bool) -> V {
    let mut skin = srgb(albedo);
    let grey = skin.0 * 0.3 + skin.1 * 0.6 + skin.2 * 0.1;
    skin = mixv(v(grey, grey, grey), skin, st.sat.min(1.05));
    skin = mixv(skin, v(1., 0.88, 0.76), (0.34 + st.lift) * st.sat.min(1.));
    let c = if st.colour { v(st.paper.0 * skin.0, st.paper.1 * skin.1, st.paper.2 * skin.2) } else { st.paper };
    if lit { c } else if st.colour { c * if st.gloom > 0. { 0.66 } else { 0.80 } } else { mixv(c, st.ink, 0.13) }
}

impl Stage<'_> {
    fn whose(&self, g: i32) -> Of {
        if (1000..2000).contains(&g) { return Of::Head }
        let mine = self.parts.iter().any(|o| {
            let within = |r: (usize, usize), base: i32| g - base >= r.0 as i32 && g - base < r.1 as i32;
            (0..1000).contains(&g) && within(o.1, 0) || g >= 2000 && within(o.3, 2000)
        }) || g >= 2000 && (g - 2000) as usize >= self.set_end;
        if mine { Of::Body } else { Of::Set }
    }

    /// The drawn face: the colour of one dot of the front of head `i`, or None where there is no face. `q` is the dot in
    /// the head's own space, `px` how much of that space one dot of the picture covers, `lit` false where it is in shadow.
    fn face_art(&self, st: &Style, i: usize, q: V, px: f32, m: u8, lamp: V, dim: bool) -> Option<V> {
        let h = self.heads.get(i)?;
        let d = &*h.d;
        // toy and animal heads keep their own faces, and only bare skin and its features are drawn on
        if d.toy != 0 || !matches!(m, SKIN | HAIR | EYE | LIP | MAW | TOOTH) { return None }
        let (ec, ball, mo, tip, ears) = (d.s[10], d.s[11], d.s[13], d.s[7], d.s[16]);
        let a = q.0.abs();
        let w = (ball.2 * 1.30 * st.eye).clamp(0.0150, 0.0238);
        let open = (h.open * st.open).clamp(0., 1.3);
        let hh = w * 0.64 * open.max(0.05) * st.eye.max(1.).sqrt();
        let (ex, ey) = (ec.0.max(w * 0.98 + 0.005), ec.1 + 0.001);
        let front = q.2 > 0.028;
        let in_features = front && (a - ex).abs() < w * 1.5 && (q.1 - ey).abs() < hh + 0.022;
        // hair stays hair; only the brows and lashes the shape carries are painted over
        if m == HAIR && !in_features { return None }
        let cov = |dist: f32| sat(0.5 - dist / px);
        let line = |dist: f32, half: f32| sat(0.5 - (dist - half.max(px * 0.62)) / px);
        let paper = st.paper;
        let egg = v(q.0 / 0.0064, (q.1 + 0.005) / 0.0121, q.2 / 0.0090).norm();
        let lit = !dim && egg.dot(v(lamp.dot(h.r), lamp.dot(h.u), lamp.dot(h.f))) > 0.16;
        let mix_to = |c: &mut V, to: V, k: f32| if k > 0. { *c = mixv(*c, to, k.min(1.)) };
        let mut c = skin_wash(st, d.skin, lit);
        // ---- horror: the top of the face falls into shadow, with hanging lines
        if st.gloom > 0. && front {
            mix_to(&mut c, st.ink, ss(ey - 0.010, ey + 0.045, q.1) * 0.62);
            let u = q.0 / 0.0052 + 0.35 * noise(v(q.1 * 60., q.0 * 400., 3.));
            let n = u.floor();
            let fall = ey + 0.012 - 0.050 * hash(n as i32, 7, i as i32);
            if a < 0.052 && hash(n as i32, 9, i as i32) > 0.38 && q.1 > fall { mix_to(&mut c, st.ink, line((u - n - 0.5).abs() * 0.0052, 0.00045) * 0.85 * ss(fall, fall + 0.016, q.1)) }
        }
        if !front { return Some(c) }
        // ---- blush
        if st.blush > 0. && (h.smile > 0.2 || st.blush >= 1.) {
            let (dx, dy) = ((a - ex - 0.005) / 0.014, (q.1 - (ey - hh - 0.015)) / 0.0070);
            let soft = sat(1. - (dx * dx + dy * dy).sqrt());
            if soft > 0. {
                if st.colour { mix_to(&mut c, v(0.96, 0.47, 0.47), (soft * 1.7).min(0.55) * st.blush) }
                let u = (a + q.1 * 0.55) / 0.0058;
                let red = if st.colour { mixv(st.ink, v(0.8, 0.25, 0.28), 0.7) } else { st.ink };
                mix_to(&mut c, red, line((u - u.floor() - 0.5).abs() * 0.0058, 0.00035) * ss(0.05, 0.35, soft) * 0.75 * st.blush);
            }
        }
        // ---- eyes
        let sg = if q.0 >= 0. { 1. } else { -1. };
        let u = (a - ex) / w;
        let y = q.1 - ey;
        let lid_w = 0.0030 * st.line;
        if open < 0.12 || (st.blush >= 1. && h.smile > 0.9 && h.open < 0.5) {
            // shut, or creased shut with laughing: one curved stroke
            let dy = y - (0.30 * w * (u * u - 0.6) * if h.smile > 0.5 { -1. } else { 1. });
            if u.abs() < 1.05 { mix_to(&mut c, st.ink, line(dy.abs(), lid_w * 0.8)) }
        } else if u.abs() < 1.35 && y.abs() < hh * 2.2 + 0.012 {
            let uu = (1. - u * u).max(0.);
            // upper lid flatter and heavier, lifted at the outer corner; the lower one rounder
            let upper = hh * (uu.powf(0.42) + 0.16 * u) + 0.0012 * st.eye;
            let lower = -hh * 0.86 * uu.powf(0.60);
            if u.abs() < 1. && y < upper && y > lower {
                let white = mixv(paper, v(1., 1., 1.), 0.6) * if st.gloom > 0. { 0.90 } else { 1. };
                c = mixv(white, st.ink, 0.22 * ss(upper - hh * 0.55, upper, y));
                // the iris follows where they look
                let (ix, iy) = (sg * ex + h.gaze.0.clamp(-0.6, 0.6) * w * 0.80, ey + h.gaze.1.clamp(-0.6, 0.6) * hh * 0.75);
                let ri = (w * 0.56).min(hh * 1.08).max(w * 0.30) * st.iris;
                let (dx, dy) = (q.0 - ix, q.1 - iy);
                let r = (dx * dx * 1.18 + dy * dy).sqrt();
                let mut tint = srgb(d.iris);
                if d.glow <= 0. { tint = if st.colour { mixv(tint, v(tint.0 * 1.3, tint.1 * 1.15, tint.2), 0.5) } else { v(0.22, 0.22, 0.24) } }
                let iris = mixv(tint * 0.45, tint, sat(0.5 - dy / ri));
                mix_to(&mut c, iris, cov(r - ri));
                mix_to(&mut c, st.ink, line((r - ri).abs(), 0.0007));
                if d.glow <= 0. {
                    mix_to(&mut c, st.ink, cov(r - ri * if st.gloom > 0. { 0.30 } else { 0.48 }));
                    // two spots of light
                    let s1 = ((dx + ri * 0.34).powi(2) + (dy - ri * 0.36).powi(2)).sqrt();
                    mix_to(&mut c, v(1., 1., 1.), cov(s1 - ri * if st.gloom > 0. { 0.14 } else { 0.30 }));
                    let s2 = ((dx - ri * 0.36).powi(2) + (dy + ri * 0.42).powi(2)).sqrt();
                    if st.gloom == 0. { mix_to(&mut c, v(1., 1., 1.), cov(s2 - ri * 0.14)) }
                }
            }
            if u.abs() < 1.06 { mix_to(&mut c, st.ink, line((y - upper).abs(), lid_w * (0.65 + 0.55 * sat((u + 0.4) * 0.8)))) }
            // the lash that flicks out, and a short lower lid
            mix_to(&mut c, st.ink, line(seg((a, q.1), (ex + w * 0.94, ey + hh * 0.18), (ex + w * 1.26, ey + hh * 0.52)), lid_w * 0.42));
            if u > -0.35 && u < 0.82 { mix_to(&mut c, st.ink, line((y - lower).abs(), 0.00050 * st.line) * 0.85) }
            // crease above
            if u.abs() < 0.70 { mix_to(&mut c, st.ink, line((y - upper - 0.0062).abs(), 0.00035) * 0.6) }
        }
        // hatched rings under the eyes
        if st.gloom > 0. && u.abs() < 0.70 && y < -hh * 0.95 && y > -hh - 0.008 {
            let s = (a - q.1 * 0.8) / 0.0036;
            mix_to(&mut c, st.ink, line((s - s.floor() - 0.5).abs() * 0.0036, 0.00028) * 0.8 * sat(1. - u.abs()));
        }
        // ---- brows: thick at the nose, thinning out; raised or drawn down by the feeling
        let (x0, x1) = (ex - w * 0.92, ex + w * 1.08);
        if a > x0 && a < x1 {
            let lift = ey + hh + 0.0105 + 0.0025 * h.brow.max(0.);
            let t = sat((a - x0) / (x1 - x0));
            let arch = lift + h.brow * 0.0085 * (1. - t) * 1.4 - h.brow * 0.0035 * t + 0.0030 * (t * std::f32::consts::PI).sin() + (ears.1 - 0.036).clamp(-0.004, 0.004) * 0.3;
            let thick = (ears.2 * 1.55).clamp(0.0012, 0.0036) * (1. - 0.62 * t);
            let ink = if st.colour { mixv(st.ink, srgb(d.hairc), 0.25) } else { st.ink };
            mix_to(&mut c, ink, line((q.1 - arch).abs(), thick));
        }
        // ---- nose: only a small stroke
        mix_to(&mut c, st.ink, line(seg((q.0, q.1), (0.0012, tip.0 + 0.0095), (0.0062, tip.0 - 0.0005)), 0.00045 * st.line) * 0.9);
        mix_to(&mut c, st.ink, line(seg((q.0, q.1), (0.0062, tip.0 - 0.0005), (0.0008, tip.0 - 0.0022)), 0.00045 * st.line) * 0.9);
        // ---- mouth
        let my = mo.0 - 0.037 * h.jaw;
        let wide = mo.2 * (1. + 0.45 * h.smile.max(0.)) * (1. - 0.3 * h.round);
        let gape = (0.036 * h.jaw + 0.012 * (h.mouth - 0.18).max(0.)).max(0.);
        let t = q.0 / wide.max(0.006);
        if gape < 0.0022 {
            let curve = my + h.smile * 0.0062 * (t * t - 0.45);
            if t.abs() < 0.86 { mix_to(&mut c, st.ink, line((q.1 - curve).abs(), 0.00085 * st.line * (1. - 0.4 * t * t))) }
            if t.abs() < 0.30 { mix_to(&mut c, st.ink, line((q.1 - (curve - 0.0085)).abs(), 0.00030) * 0.55) }
        } else if t.abs() < 1.15 {
            let tt = (1. - t * t).max(0.);
            let upper = my + h.smile * 0.0045 * (t * t - 0.4) + gape * 0.20 * tt.sqrt();
            let lower = my + h.smile * 0.0045 * (t * t - 0.4) - gape * 1.05 * tt.powf(0.60);
            if t.abs() < 1. && q.1 < upper && q.1 > lower {
                c = if st.colour { v(0.33, 0.07, 0.10) } else { st.ink };
                if st.colour { mix_to(&mut c, v(0.80, 0.34, 0.36), ss(0.45, 0.05, (q.1 - lower) / (upper - lower).max(0.001))) }
                // teeth: a white band, ragged in horror
                let band = gape * 0.24 + 0.0012;
                let bite = if d.fangs > 0. || st.gloom > 0. { 0.6 + 0.9 * ((q.0 * 520.).sin().abs()) } else { 1. };
                if d.teeth > 0 && q.1 > upper - band * bite { c = mixv(paper, v(1., 1., 1.), 0.5) }
            }
            if t.abs() < 1.04 { mix_to(&mut c, st.ink, line((q.1 - upper).abs(), 0.0009 * st.line).max(line((q.1 - lower).abs(), 0.0008 * st.line))) }
        }
        // tears
        if h.tear > 0.3 && (a - ex - w * 0.35).abs() < 0.006 && y < -hh * 0.7 && y > -hh - 0.052 {
            let dist = (a - ex - w * 0.35 - 0.0015 * (q.1 * 300.).sin()).abs();
            mix_to(&mut c, v(0.80, 0.90, 1.0), cov(dist - 0.0022));
            mix_to(&mut c, st.ink, line((dist - 0.0022).abs(), 0.0003) * 0.7);
        }
        Some(c)
    }

    /// Redraws `img` in the manga style of `self.manga`. `focus`: where a blow lands, for speed lines.
    pub fn manga(&self, img: &mut [u8], s: &Screen, focus: Option<V>) {
        let st = style(self.manga);
        let (w, h) = (s.w, s.h);
        let n = w * h;
        let k = h as f32 / 1920.;
        let lum: Vec<f32> = (0..n).map(|i| (img[i * 3] as f32 * 0.24 + img[i * 3 + 1] as f32 * 0.66 + img[i * 3 + 2] as f32 * 0.10) / 255.).collect();
        let r1 = (1.5 * k).round().max(1.) as usize;
        let fine = blur(&lum, w, h, r1);
        let wide = blur(&lum, w, h, (7. * k).round().max(2.) as usize);
        // tone is read from a softened picture, so grain and brick texture do not turn into noise
        let soft = blur(&blur(&lum, w, h, (5. * k).round().max(1.) as usize), w, h, (5. * k).round().max(1.) as usize);
        let owners: Vec<i32> = (0..n).map(|i| s.owner(i).unwrap_or(-1)).collect();
        let mut seen = std::collections::HashMap::new();
        let whose: Vec<Of> = owners.iter().map(|&g| if g < 0 { Of::Set } else { *seen.entry(g).or_insert_with(|| self.whose(g)) }).collect();
        let focus = focus.and_then(|p| s.project(p));
        let at = |x: f32, y: f32| (y.clamp(0., h as f32 - 1.) as usize) * w + x.clamp(0., w as f32 - 1.) as usize;
        // where a head dot is on its own head
        let place = |i: usize| -> Option<(usize, V, f32)> {
            let g = owners[i];
            if !(1000..2000).contains(&g) { return None }
            let head = self.heads.get(g as usize - 1000)?;
            let p = s.cam + s.ray((i % w) as f32 + 0.5, (i / w) as f32 + 0.5) * s.z[i];
            Some((g as usize - 1000, head.local(p), s.z[i] * 2. * s.th / h as f32 / head.s))
        };
        let lamp = (s.u * 0.55 - s.f * 0.62 - s.r * 0.45).norm();
        let face: Vec<Option<V>> = (0..n).map(|i| {
            let (head, q, px) = place(i)?;
            self.face_art(&st, head, q, px, (s.id[i] & 255) as u8, lamp, soft[i] <= 0.07)
        }).collect();
        // hair: solid, in its own colour, whatever the lamps do to it
        let hair: Vec<Option<V>> = (0..n).map(|i| {
            let (g, m) = (owners[i], (s.id[i] & 255) as u8);
            if g < 0 || face[i].is_some() { return None }
            if (1000..2000).contains(&g) { return if m == HAIR { self.heads.get(g as usize - 1000).map(|h| h.d.hairc) } else { None } }
            if whose[i] == Of::Set { return None }
            self.mats.d.get(m as usize).filter(|d| d.kind == crate::mats::k::HAIR).map(|d| d.a)
        }).collect();
        // bare hands are painted like the face, and grass, gravel and the like as one calm colour
        use crate::mats::k;
        let kind: Vec<u8> = (0..n).map(|i| if owners[i] < 0 { k::PLAIN } else { self.mats.d.get((s.id[i] & 255) as usize).map_or(k::PLAIN, |d| d.kind) }).collect();
        let bare: Vec<Option<V>> = (0..n).map(|i| if whose[i] == Of::Body && kind[i] == k::SKIN { self.mats.d.get((s.id[i] & 255) as usize).map(|d| d.a) } else { None }).collect();
        let loose: Vec<bool> = (0..n).map(|i| whose[i] == Of::Set && matches!(kind[i], k::GRASS | k::GRAVEL | k::SAND | k::EARTH | k::MUD | k::LEAF | k::ASPHALT | k::CONCRETE)).collect();
        // an outline at this place: how strong, looking `r` dots around
        let edge = |x: f32, y: f32, r: f32| -> f32 {
            let i = at(x, y);
            let (z, g, nm) = (s.z[i], owners[i], s.n[i]);
            let mut e = 0f32;
            for (dx, dy) in [(1f32, 0f32), (-1., 0.), (0., 1.), (0., -1.), (0.7, 0.7), (-0.7, 0.7), (0.7, -0.7), (-0.7, -0.7)] {
                let j = at(x + dx * r, y + dy * r);
                let (z2, g2) = (s.z[j], owners[j]);
                let jump = (z2 - z) / z.max(0.1);
                // inside a drawn face only the edge of the face itself is a line
                if face[i].is_some() { if jump > 0.030 && face[j].is_none() { e = e.max(1.) } continue }
                if face[j].is_some() && jump.abs() < 0.030 { continue }
                // far off, the set is left to its colours: only its shape against the sky is drawn
                if z > 9. && whose[i] == Of::Set && whose[j] == Of::Set && g >= 0 && g2 >= 0 { continue }
                // the line belongs to the nearer thing, and is heavier round a person
                // one flat surface seen at a slant is not an edge, however fast its distance changes
                if jump > 0.030 && !(g == g2 && nm.dot(s.n[j]) > 0.96 && whose[i] == Of::Set) { e = e.max(if whose[i] == Of::Set { 0.75 } else { 1. }) }
                else if g != g2 && jump > -0.004 { e = e.max(match (whose[i], whose[j]) { (Of::Set, Of::Set) => 0.55, (Of::Head, _) | (_, Of::Head) => 0.65, _ => 0.6 }) }
                else if jump.abs() < 0.02 && z < 11. && !loose[i] && nm.dot(s.n[j]) < if whose[i] == Of::Set { 0.72 } else { 0.55 } && nm.len() > 0.5 && s.n[j].len() > 0.5 { e = e.max(0.5) }
            }
            e
        };
        // coloured page: each thing's own colour, evened out without bleeding over its edges
        let flat: Vec<V> = if !st.colour { vec![] } else {
            let raw: Vec<V> = (0..n).map(|i| v(img[i * 3] as f32 / 255., img[i * 3 + 1] as f32 / 255., img[i * 3 + 2] as f32 / 255.)).collect();
            let r = (6. * k).round().max(1.) as isize;
            let pass = |from: &[V], along: isize, len: isize| -> Vec<V> {
                (0..n).map(|i| {
                    let pos = if along == 1 { (i % w) as isize } else { (i / w) as isize };
                    let (mut sum, mut got) = (v(0., 0., 0.), 0.);
                    for d in -r..=r { if pos + d < 0 || pos + d >= len { continue } let j = (i as isize + d * along) as usize; if owners[j] == owners[i] { sum += from[j]; got += 1. } }
                    sum * (1. / got)
                }).collect()
            };
            let a = pass(&raw, 1, w as isize);
            let mut even = pass(&a, w as isize, h as isize);
            if loose.iter().any(|&l| l) {
                let r = (22. * k).round().max(2.) as usize;
                // only ground is averaged with ground, so nothing standing on it bleeds into it
                let twice = |a: Vec<f32>| blur(&blur(&a, w, h, r), w, h, r);
                let share = twice(loose.iter().map(|&l| l as u8 as f32).collect());
                for c in 0..3 {
                    let calm = twice((0..n).map(|i| if loose[i] { [even[i].0, even[i].1, even[i].2][c] } else { 0. }).collect());
                    for i in 0..n { if loose[i] { let p = &mut even[i]; *(match c { 0 => &mut p.0, 1 => &mut p.1, _ => &mut p.2 }) = calm[i] / share[i].max(1e-3) } }
                }
            }
            even
        };
        // pencil shading and drawn lines, each on its own sheet
        let mut out = vec![(0f32, 0f32); n];
        let rows = h.div_ceil(16);
        std::thread::scope(|sc| {
            for (band, part) in out.chunks_mut(rows * w).enumerate() {
                let (st, fine, wide, soft, owners, whose, edge, face, hair, bare, loose) = (&st, &fine, &wide, &soft, &owners, &whose, &edge, &face, &hair, &bare, &loose);
                sc.spawn(move || {
                    for (off, o) in part.iter_mut().enumerate() {
                        let i = band * rows * w + off;
                        let (x, y) = ((i % w) as f32, (i / w) as f32);
                        let who = whose[i];
                        let nm = s.n[i];
                        let mut t = ((soft[i].max(0.).powf(0.84) - 0.08) * 1.12).max(0.);
                        if who == Of::Head { t = 1. - (1. - t) * 0.55 }
                        if who == Of::Body { t = (t * 1.04 - 0.01).max(0.) }
                        let slant = if nm.1.abs() > 0.75 { 0.12 } else if nm.0 > 0.35 { 1.05 } else if nm.0 < -0.35 { -0.95 } else { 0.70 };
                        let ramp = |a: f32, b: f32| ss(a + 0.025, b - 0.025, t);
                        let mut a = 0f32;
                        match who {
                            _ if face[i].is_some() => {}
                            Of::Set => {
                                if owners[i] >= 0 {
                                    a = a.max(0.48 * ramp(0.74, 0.58) * strokes(x, y, slant, 13. * k, 0.9 * k, k));
                                    a = a.max(0.62 * ramp(0.52, 0.40) * strokes(x, y, slant + 0.07, 8. * k, 1.2 * k, k));
                                    a = a.max(0.70 * ramp(0.36, 0.24) * strokes(x, y, slant + 1.35, 8. * k, 1.3 * k, k));
                                    a = a.max(0.80 * ramp(0.24, 0.13) * strokes(x, y, slant - 0.75, 6. * k, 1.6 * k, k));
                                    a = a.max(ramp(0.15, 0.06) * (0.80 + 0.18 * strokes(x, y, slant + 0.4, 5. * k, 1.4 * k, k)));
                                } else {
                                    // open sky: flat strokes that thicken as it darkens
                                    a = 0.55 * ramp(0.60, 0.20) * strokes(x, y, 0.10, 9. * k, 1.5 * k, k);
                                    a = a.max(0.85 * ramp(0.18, 0.05));
                                }
                            }
                            Of::Body => {
                                if t < 0.72 { a = 0.72 * dots(x, y, 9. * k, 0.20 + 0.35 * ramp(0.62, 0.34)) * ramp(0.72, 0.66) }
                                a = a.max(0.55 * ramp(0.42, 0.28) * strokes(x, y, slant, 7. * k, 1.2 * k, k));
                                a = a.max(ramp(0.30, 0.16) * (0.86 + 0.12 * strokes(x, y, slant + 1.2, 5. * k, 1.4 * k, k)));
                            }
                            Of::Head => {
                                a = 0.45 * ramp(0.70, 0.52) * strokes(x, y, slant, 7. * k, 0.8 * k, k);
                                a = a.max(ramp(0.34, 0.18) * 0.8);
                            }
                        }
                        // ---- drawn detail that is only in the colours: mortar, seams, patterns
                        let mut mark = 0f32;
                        // small marks fade out far away, and loose ground and bare hands carry none
                        if face[i].is_none() && hair[i].is_none() && bare[i].is_none() && !(st.colour && loose[i]) {
                            let dip = wide[i] - fine[i];
                            let need = match who { Of::Head => 0.045, Of::Body => 0.050, Of::Set => 0.060 };
                            mark = ss(need, need * 2.2, dip) * match who { Of::Head => 0.70, Of::Body => 0.70, Of::Set => 0.42 * st.detail * ss(12., 6., s.z[i]) };
                            a = a.max(mark);
                            // in the dark the same details show as paper left white
                            if a > 0.7 { a -= 0.40 * ss(0.035, 0.12, fine[i] - wide[i]) }
                        }
                        // ---- outlines, drawn twice by a hand that does not hit the same line
                        let w1 = (noise(v(x / (21. * k), y / (21. * k), 1.)) - 0.5) * 3.2 * k;
                        let w2 = (noise(v(x / (21. * k), y / (21. * k), 9.)) - 0.5) * 3.2 * k;
                        let press = (0.6 + 0.8 * noise(v(x / (60. * k), y / (60. * k), 4.))) * st.line;
                        let line = edge(x + w1, y + w2, (2.1 * k * press).max(0.8));
                        let ghost = edge(x - w2 * 2.2 + 1.5 * k, y + w1 * 2.2, (0.9 * k).max(0.6));
                        a = a.max(line * 0.97).max(ghost * 0.38);
                        mark = mark.max(line * 0.97).max(ghost * 0.38);
                        // graphite sits on the tooth of the paper
                        let tooth = noise(v(x / (1.7 * k).max(1.), y / (1.7 * k).max(1.), 2.));
                        *o = (sat(a * (0.80 + 0.40 * tooth)), sat(mark * (0.86 + 0.28 * tooth)));
                    }
                });
            }
        });
        // folds in the clothes where a body bends: short strokes across the elbow, knee, armpit and waist
        let mut folds = vec![0f32; n];
        for (_, g, z) in &self.figs {
            let joints = [(g.el[0], g.sho[0], 1.0f32), (g.el[1], g.sho[1], 1.0), (g.knee[0], g.hip[0], 1.2), (g.knee[1], g.hip[1], 1.2), (g.pelvis, g.chest, 1.4)];
            for (j, (p, from, size)) in joints.into_iter().enumerate() {
                let (Some(c), Some(f)) = (s.project(p), s.project(from)) else { continue };
                let (dx, dy) = (f.0 - c.0, f.1 - c.1);
                let l = (dx * dx + dy * dy).sqrt().max(1.);
                let (ax, ay) = (dx / l, dy / l);
                let len = 0.052 * z.k * size * c.3;
                for fold in 0..2 {
                    let r = |m: i32| hash(j as i32 * 7 + fold, m, 5);
                    let along = (fold as f32 - 0.4) * len * 0.45 + (r(1) - 0.5) * len * 0.3;
                    let side = (r(2) - 0.5) * len * 0.5;
                    let tilt = (r(3) - 0.5) * 0.35;
                    let (ux, uy) = (-ay + ax * tilt, ax + ay * tilt);
                    let a0 = (c.0 + ax * along + ux * side, c.1 + ay * along + uy * side);
                    let half = len * (0.35 + 0.35 * r(4));
                    let (x0, x1) = (a0.0 - ux * half, a0.0 + ux * half);
                    let (y0, y1) = (a0.1 - uy * half, a0.1 + uy * half);
                    let thick = (1.4 * k * st.line).max(0.7);
                    for y in (y0.min(y1) - thick).max(0.) as usize..((y0.max(y1) + thick + 1.).max(0.) as usize).min(h) {
                        for x in (x0.min(x1) - thick).max(0.) as usize..((x0.max(x1) + thick + 1.).max(0.) as usize).min(w) {
                            let i = y * w + x;
                            if whose[i] != Of::Body || (s.z[i] - c.2).abs() > 0.16 || hair[i].is_some() { continue }
                            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                            let t = sat(((px - x0) * (x1 - x0) + (py - y0) * (y1 - y0)) / (4. * half * half * (ux * ux + uy * uy)).max(1e-3));
                            let d = ((px - x0 - (x1 - x0) * t).powi(2) + (py - y0 - (y1 - y0) * t).powi(2)).sqrt();
                            // thick in the middle, gone at both ends
                            folds[i] = folds[i].max(sat(thick * (t * std::f32::consts::PI).sin() - d + 0.5) * 0.85);
                        }
                    }
                }
            }
        }
        for i in 0..n {
            let (x, y) = ((i % w) as f32, (i / w) as f32);
            let who = whose[i];
            let mut lead = if st.colour { out[i].1 } else { out[i].0 }.max(folds[i]);
            let mut white = 0.;
            let grain = (hash(x as i32, y as i32, 11) - 0.5) * 0.045 + (noise(v(x / (9. * k), y / (9. * k), 5.)) - 0.5) * 0.035;
            let paper = st.paper + v(grain, grain, grain);
            let mut ground = paper;
            if st.colour {
                // washes of the thing's own colour, as a cel painter would lay them
                let mut f = flat[i];
                let l = f.0 * 0.24 + f.1 * 0.66 + f.2 * 0.10;
                let mut t = ((l.max(0.).powf(0.84) - 0.05) * 1.08).max(0.);
                if who == Of::Head { t = 1. - (1. - t) * 0.65 }
                let level = (0.16 + 0.18 * ss(0.14, 0.19, t) + 0.24 * ss(0.28, 0.33, t) + 0.24 * ss(0.45, 0.50, t) + 0.14 * ss(0.68, 0.74, t) + st.lift).clamp(0., 1.);
                f = f * (1. / l.max(0.10));
                let red = sat((f.0 / f.1.max(f.2).max(0.05) - 1.5) * 1.2);
                let keep = mix(st.sat * 1.13, st.red * 1.25, if st.red > st.sat { red } else { 0. }) * if who == Of::Head { 0.85 } else { 1. };
                let rich = mixv(v(1., 1., 1.), f, keep);
                let mut wash = v(sat(rich.0 * level), sat(rich.1 * level), sat(rich.2 * level));
                // the paper shows through, more where the brush ran dry
                let dry = 0.04 + 0.08 * ss(0.55, 0.80, noise(v(x / (42. * k), y / (42. * k), 7.))) + st.lift.max(0.) * 0.5;
                wash = mixv(wash, v(1., 1., 1.), dry);
                ground = v(paper.0 * wash.0, paper.1 * wash.1, paper.2 * wash.2);
                // pencil left in the shadows
                lead = lead.max(out[i].0 * st.hatch * ss(0.48, 0.22, t));
                // a few short tufts keep loose ground from going blank
                if loose[i] { lead = lead.max(strokes(x, y, 1.45, 11. * k, 1.0 * k, k) * ss(0.66, 0.74, noise(v(x / (26. * k), y / (17. * k), 14.))) * 0.5 * st.detail.max(0.5)) }
                if st.black > 0. && face[i].is_none() && bare[i].is_none() { lead = lead.max(ss(st.black + 0.03, st.black - 0.04, t) * 0.94 * if red > 0.5 { 0.35 } else { 1. }) }
            }
            if let Some(c) = hair[i] {
                let c = srgb(c);
                let grey = c.0 * 0.3 + c.1 * 0.6 + c.2 * 0.1;
                let dark = grey < 0.36;
                let mut tone = if !st.colour { if dark { st.ink } else { paper * (0.45 + 0.55 * grey) } }
                    else { let c = mixv(v(grey, grey, grey), c, st.sat.min(1.3)); let c = if dark { c * 0.62 + v(0.01, 0.01, 0.05) } else { c }; v(paper.0 * c.0, paper.1 * c.1, paper.2 * c.2) };
                // the ring of shine and a few strands, placed on the head so they turn with it
                if let Some((head, q, px)) = place(i) {
                    let ey = self.heads[head].d.s[10].1;
                    let turn = q.0.atan2(q.2 + 0.015);
                    let tooth = (turn * 17.).sin() * 0.0055 + (noise(v(turn * 23., 2., head as f32)) - 0.5) * 0.009;
                    let band = (q.1 - (ey + 0.070) - tooth).abs();
                    let much = sat(0.5 - (band - 0.0038 * noise(v(turn * 9., 5., 1.))) / px);
                    let shine = if dark { mixv(tone, v(0.62, 0.68, 0.86), if st.colour { 0.70 } else { 0.85 }) } else { mixv(tone, paper, 0.8) };
                    tone = mixv(tone, shine, much * 0.75);
                    let u = turn * 14. + noise(v(q.1 * 30., turn * 3., 8.)) * 1.4;
                    let strand = sat(0.5 - ((u - u.floor() - 0.5).abs() / 14. * 0.09 - 0.0004) / px) * ss(0.5, 0.75, noise(v(u.floor() * 3.1, q.1 * 45., 4.)));
                    tone = mixv(tone, if dark { v(0.45, 0.48, 0.62) } else { st.ink }, strand * 0.45);
                }
                ground = tone;
                lead = out[i].1;
            }
            if let Some(c) = face[i] { ground = c + v(grain, grain, grain); lead = out[i].1 }
            if let Some(a) = bare[i] { ground = skin_wash(&st, a, s.n[i].dot(lamp) > 0.05 && soft[i] > 0.07) + v(grain, grain, grain); lead = out[i].1.max(folds[i]) }
            if st.gloom > 0. && face[i].is_none() {
                let (dx, dy) = ((x / w as f32 - 0.5) * 1.5, y / h as f32 - 0.46);
                let dark = ss(0.42, 0.78, (dx * dx + dy * dy).sqrt() + 0.10 * noise(v(x / (90. * k), y / (90. * k), 12.)));
                lead = lead.max(dark * (0.55 + 0.42 * strokes(x, y, 0.9, 7. * k, 2.2 * k, k)));
            }
            if let Some((fx, fy, _, _)) = focus {
                let (dx, dy) = (x - fx, y - fy);
                let r = (dx * dx + dy * dy).sqrt();
                // lines that rush in toward the blow, behind the people, and clear paper right at it
                let turn = (dy.atan2(dx) + 3.15) * 55.;
                let ray = turn.floor();
                if hash(ray as i32, 3, 1) > 0.55 && who == Of::Set {
                    let from = (300. + 420. * hash(ray as i32, 5, 2)) * k;
                    let thin = (1. - ((turn - ray) - 0.5).abs() * 2.) * sat((r - from) / (260. * k));
                    lead = lead.max(sat(thin * 2.2 - 0.55) * 0.85);
                }
                let star = 46. * k * (1. + 1.4 * sat((dy.atan2(dx) * 7.).sin().abs().powf(6.)));
                white = sat((star - r) / (2. * k) + 0.5);
                if r > star && r < star + 5. * k { lead = 0.9 }
            }
            let c = mixv(mixv(ground, st.ink, lead), paper + v(0.03, 0.03, 0.03), white);
            img[i * 3] = (sat(c.0) * 255. + 0.5) as u8;
            img[i * 3 + 1] = (sat(c.1) * 255. + 0.5) as u8;
            img[i * 3 + 2] = (sat(c.2) * 255. + 0.5) as u8;
        }
    }
}
