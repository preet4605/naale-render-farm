//! Ray marching, light, lens and grade. Everything here works on any `World`.
use crate::accel::{Accel, Mem, SAFE, SBAND};
use crate::m::*;
use crate::scene::*;
use std::sync::atomic::*;

const CUT: f32 = 0.0012; // light weaker than this is skipped
const MISS: f32 = 1e8;
const TILE: usize = 32;
const STEP: usize = 4;
const NL: usize = 16;

/// Long steps come from the saved distances, the last few from the shapes themselves.
/// Last value: true if the ray passed something closer than `cone` (width per metre) without hitting it.
fn march<W: World>(sc: &Accel<W>, o: V, d: V, t0: f32, tmax: f32, steps: i32, cone: f32) -> (f32, u8, i16, bool) {
    let mut t = t0;
    let mut m = (0u8, -1i16);
    let mut best = (1e9f32, 0f32, 0u8, -1i16);
    let (mut last, mut falling, mut graze) = (1e9f32, false, false);
    for _ in 0..steps {
        let p = o + d * t;
        let (h, e) = sc.dist(p);
        if e == SAFE { t += h; falling = false; last = 1e9 } else {
            if h > last && falling && last < cone * sc.apparent(t) { graze = true }
            falling = h < last;
            last = h;
            let s = h - e;
            if s > 0.0016 { t += s * 0.95 } else {
                let r = sc.map(p);
                m = (r.1, r.2);
                let eps = 0.00045 + 0.0006 * sc.apparent(t);
                if r.0 < eps { return (t + r.0 * 0.9, m.0, m.1, graze) }
                if r.0 / t < best.0 { best = (r.0 / t, t, r.1, r.2) }
                t += r.0 * 0.93
            }
        }
        if t > tmax { return (1e9, 0, -1, graze) }
    }
    if best.0 < if tmax > 16. { 0.0004 } else { 0.004 } { return (best.1, best.2, best.3, true) }
    if tmax <= 16. { return (t, m.0, m.1, true) }
    // out of steps while skimming something far away: take it if it is within a pixel or two, else let the air have it
    let r = sc.map(o + d * t);
    if r.0 < 0.004 * t { (t, r.1, r.2, true) } else { (1e9, 0, -1, true) }
}
fn shadow<W: World>(sc: &Accel<W>, o: V, d: V, tmax: f32, k: f32) -> f32 {
    let mut t = 0.012;
    let mut r = 1f32;
    let far = sc.w.fr().tmax > 16.;
    for _ in 0..if k > 100. { 90 } else if far { 60 } else { 34 } {
        let p = o + d * t;
        let (mut h, e) = sc.dist(p);
        if e == SAFE { t += h } else {
            if e > 0.0008 && (h - e < SBAND || t < 0.04) { h = sc.map(p).0 }
            r = r.min(0.5 + 0.5 * k * h / t);
            if r < 0.005 { return 0. }
            t += h.clamp(0.008, if far { 0.35f32.max(t * 0.25) } else { 0.35 });
        }
        if t > tmax { break }
    }
    let r = r.max(0.);
    let r = sat(r);
    r * r * (3. - 2. * r)
}
/// Light `l` at `p`: direction, distance, wrapped cosine, plain cosine, falloff. None = it adds nothing.
#[inline(always)]
fn reach<W: World>(w: &W, l: &Light, p: V, n: V, sss: f32, cut: f32) -> Option<(V, f32, V, f32, f32)> {
    let (ld, dist) = if l.sun { (l.dir, 1e3) } else { let ld = l.p - p; let dist = ld.len(); (ld * (1. / dist), dist) };
    let nl = n.dot(ld);
    if nl < -0.4 && sss <= 0. { return None }
    let mut at = if l.sun { 1. } else { 1. / (dist * dist + 0.02) };
    if l.co < -1. || l.gobo != 0 { at *= w.gobo(l, p) }
    if l.co > -1. { let c = (-ld).dot(l.dir.norm()); at *= ss(l.co, l.ci, c) }
    // a short burst of light reaches only so far: nothing further away pays for its shadow
    if l.range > 0. { let q = 1. - (dist / l.range).powi(2); if q <= 0. { return None } at *= q * q }
    if at * l.c.0.max(l.c.2) < cut { return None }
    let wr = if sss > 0. { v(sat((nl + 0.30 * sss) / (1. + 0.30 * sss)), sat((nl + 0.16 * sss) / (1. + 0.16 * sss)), sat((nl + 0.10 * sss) / (1. + 0.10 * sss))) } else { let x = sat(nl); v(x, x, x) };
    if wr.0 <= 0. { return None }
    Some((ld, dist, wr, nl, at))
}
/// `vis(i, light, direction, distance)` answers how much of light i arrives.
#[inline(always)]
fn direct<W: World>(w: &W, p: V, n: V, rd: V, mt: &Mat, cut: f32, mut vis: impl FnMut(usize, &Light, V, f32) -> f32) -> V {
    let mut o = v(0., 0., 0.);
    let vd = -rd;
    let toon = w.fr().look.toon;
    for (i, l) in w.fr().lights.iter().enumerate() {
        let Some((ld, dist, wr, nl, at)) = reach(w, l, p, n, mt.sss, cut) else { continue };
        let sh = vis(i, l, ld, dist);
        if toon > 0. {
            // two flat steps of light with a thin soft edge
            let s = sat(nl * 0.5 + 0.5) * mix(0.55, 1., sh);
            let s = 0.62 * ss(0.44, 0.50, s) + 0.38 * ss(0.78, 0.84, s);
            let h = (ld + vd).norm();
            let g = if mt.ro < 0.45 { ss(0.965, 0.975, sat(n.dot(h))) * sh * (0.45 - mt.ro) } else { 0. };
            o += l.c * (mt.a * mix(sat(nl) * sh, s, toon) + v(g, g, g)) * at;
            continue;
        }
        if sh <= 0. { continue }
        let h = (ld + vd).norm();
        let nh = sat(n.dot(h));
        let nv = sat(n.dot(vd)).max(0.02);
        let a = (mt.ro * mt.ro).max(0.004);
        let a2 = a * a;
        let dn = nh * nh * (a2 - 1.) + 1.;
        let ndf = a2 / (3.1416 * dn * dn);
        let kk = (mt.ro + 1.).powi(2) / 8.;
        let nlc = sat(nl);
        let gg = 1. / ((nlc * (1. - kk) + kk) * (nv * (1. - kk) + kk) * 4.);
        let fr = mt.sp + (1. - mt.sp) * (1. - sat(h.dot(vd))).powi(5);
        let sp = (ndf * gg * fr * nlc).min(24.);
        o += l.c * (mt.a * wr + v(sp, sp, sp) * 3.1416) * (at * sh);
    }
    o
}
/// Shaded normal (with surface relief) and plain normal.
fn normal<W: World>(sc: &Accel<W>, p: V, m: u8, g: i16, t: f32) -> (V, V) {
    let w = sc.w;
    let t = sc.apparent(t);
    let e = 0.0006 + 0.00035 * t;
    let mut n = v(0., 0., 0.);
    for k in [v(1., -1., -1.), v(-1., -1., 1.), v(-1., 1., -1.), v(1., 1., 1.)] { n += k * sc.map(p + k * e).0 }
    let n = n.norm();
    let h0 = w.height(p, m, g);
    let q = 0.0009 + 0.0004 * t;
    let gr = v(w.height(p + v(q, 0., 0.), m, g) - h0, w.height(p + v(0., q, 0.), m, g) - h0, w.height(p + v(0., 0., q), m, g) - h0) * (1. / q);
    ((n - (gr - n * gr.dot(n)) * 0.75).norm(), n)
}
fn ao<W: World>(sc: &Accel<W>, p: V, n: V) -> f32 {
    let mut o = 0.;
    let mut w = 1.;
    for i in 1..5 {
        let h = 0.018 * (i * i) as f32;
        o += (h - if i < 2 { sc.map(p + n * h).0 } else { sc.dist(p + n * h).0 }).max(0.) * w / h * 0.42;
        w *= 0.68
    }
    sat(1. - o)
}
/// What a camera ray found: everything about the surface except how much light arrives.
struct Hit { t: f32, m: u8, g: i16, p: V, n: V, gn: V, mt: Mat, graze: bool }
fn trace<W: World>(sc: &Accel<W>, o: V, d: V, t0: f32, depth: i32, cone: f32) -> Hit {
    let f = sc.w.fr();
    let (t, m, g, graze) = march(sc, o, d, t0, f.tmax, if depth == 0 { f.steps } else { 60 }, cone);
    if t >= MISS { return Hit { t, m, g, p: o, n: -d, gn: -d, mt: Mat { a: o, ro: 1., sp: 0., e: o, sss: 0., refl: 0., env: 0. }, graze } }
    let p = o + d * t;
    let (n, gn) = normal(sc, p, m, g, t);
    let mt = sc.w.material(p, n, m, g);
    Hit { t, m, g, p, n, gn, mt, graze }
}
fn hid(x: &Hit) -> u32 { if x.t >= MISS { u32::MAX } else { x.m as u32 + ((x.g as i32 + 5) as u32) * 256 } }
#[inline(always)]
fn sun<W: World>(sc: &Accel<W>, x: &Hit, l: &Light, ld: V, dist: f32) -> f32 {
    if l.soft <= 0. { return 1. }
    // a lamp behind the surface can't light it, whatever stands between
    shadow(sc, x.p + x.gn * 0.004, ld, if l.sun { sc.w.fr().tmax * 0.6 } else { dist - l.skip }, l.soft)
}
/// A reflection. `w`: how much of it reaches the picture; lights too weak to show at that weight are skipped.
fn shade<W: World>(sc: &Accel<W>, o: V, d: V, w: f32) -> V {
    let x = trace(sc, o, d, 0.01, 1, 0.);
    // outdoors a faint mirror image does without its own shadows
    if sc.w.fr().tmax > 16. && w < 0.30 { return light(sc, o, d, &x, 0.8, |_, _, _, _| 0.8, 1, CUT * 4. / w.clamp(0.02, 1.), 0.5) }
    let a = if x.t < MISS { ao(sc, x.p, x.gn) } else { 1. };
    light(sc, o, d, &x, a, |_, l, ld, dist| sun(sc, &x, l, ld, dist), 1, CUT / w.clamp(0.02, 1.), 0.5)
}
/// Longest depth the lens and the air care about.
fn zmax(f: &Frame) -> f32 { if f.tmax > 16. { f.tmax } else { 14. } }
fn light<W: World>(sc: &Accel<W>, o: V, d: V, x: &Hit, a: f32, vis: impl FnMut(usize, &Light, V, f32) -> f32, depth: i32, cut: f32, jit: f32) -> V {
    let w = sc.w;
    let f = w.fr();
    let (t, p, n, mt) = (x.t, x.p, x.n, &x.mt);
    let hit = t < MISS;
    let mut col;
    if !hit { col = w.sky(o, d) } else {
        let hemi = mixv(f.hemi.0, f.hemi.1, 0.5 + 0.5 * n.1);
        col = direct(w, p, n, d, mt, cut, vis) + mt.a * f.amb * hemi * a + mt.e;
        // polished metal: the surroundings, in the metal's own colour, in place of part of its flat shade
        if mt.env > 0. && depth == 0 {
            let r = d - n * (2. * d.dot(n));
            let edge = (1. - sat(-d.dot(n))).powi(5);
            let seen = w.env(p, r, mt.ro);
            let tint = mixv(mt.a * 1.35, v(1., 1., 1.), edge * 0.6);
            col = (col - mt.e) * (1. - 0.80 * mt.env) + mt.e + tint * seen * (mt.env * (0.35 + 0.65 * a));
        }
        if mt.refl > 0.02 && depth == 0 {
            let r = d - n * (2. * d.dot(n));
            let f = 0.04 + 0.96 * (1. - sat(-d.dot(n))).powi(5);
            let k = f * mt.refl * 1.3;
            let c = if k < 0.04 && w.fr().tmax > 16. { w.sky(p, r) } else { shade(sc, p + n * 0.006, r, k) };
            col += c * k
        } else if depth == 0 && mt.ro < 0.3 && f.look.toon <= 0. {
            let k = 0.03 + 0.5 * (1. - sat(-d.dot(n))).powi(5);
            col += f.amb * (k * 2.)
        }
    }
    let te = t.min(zmax(f));
    col = w.air(o, d, if hit { t } else { 1e3 }, col);
    for q in &f.vols { let (c, tr) = crate::vol::march(q, o, d, te, f.t, jit); col = col * tr + c }
    // light scattering in the air
    for l in &f.lights {
        if l.fog <= 0. || l.sun { continue }
        let q = o - l.p;
        let b = q.dot(d);
        let h = (q.dot(q) - b * b).max(0.0006).sqrt();
        let s = (((te + b) / h).atan() - (b / h).atan()) / h;
        let mut k = l.fog * s;
        if l.co > -1. {
            let mut kk = 0.;
            for i in 0..8 {
                let p = o + d * (te.min(4.) * (i as f32 + 0.5) / 8.);
                let w = p - l.p;
                kk += ss(l.co, l.ci, w.norm().dot(l.dir.norm())) / 8. * (0.6 + 0.8 * noise(p * 5. + v(0., f.t * 0.2, f.t * 0.1)))
            }
            k *= kk
        }
        col += l.c * k;
    }
    col
}
/// How far the whole bundle of rays around `d` can travel before touching anything. `c0 + c*t`: its half width.
fn bundle<W: World>(sc: &Accel<W>, o: V, d: V, c0: f32, c: f32) -> f32 {
    let tmax = sc.w.fr().tmax;
    let mut t = 0.01;
    for _ in 0..60 {
        let (h, e) = sc.dist(o + d * t);
        let h = if e == SAFE { h } else { h - e };
        let s = h - c * t - c0;
        if s < 0.004 + 0.002 * t { break }
        t += s * 0.95;
        if t > tmax { break }
    }
    t
}
#[derive(Clone)]
struct Pix { c: V, z: f32, id: u32, vis: [f32; NL] }
/// The picture plane. `px`: width of a pixel per metre of distance, `px0`: fixed width for a flat camera.
struct View { w: usize, h: usize, px: f32, px0: f32 }
/// Screen brightness 0..1, near enough to compare pixels.
#[inline(always)]
fn tm(c: V) -> f32 { let l = (c.0 + c.1 + c.2) * 0.6; l / (1. + l) }
/// One tile: trace, work out light and AO on every 4th pixel, and per pixel only where those disagree.
/// With `lazy` set, 2x2 squares whose corners agree in everything are filled in instead of traced.
fn tile<W: World>(sc: &Accel<W>, x0: usize, y0: usize, vw: &View, ray: &(impl Fn(f32, f32) -> (V, V) + Sync), buf: *mut Pix, starts: *mut f32, normals: *mut V) -> usize {
    let (w, h) = (vw.w, vw.h);
    let f = sc.w.fr();
    let nl = f.lights.len().min(NL - 1);
    let zm = zmax(f);
    let cone = if vw.px0 > 0. { 1.5 * vw.px0 / sc.apparent(1.) } else { 1.5 * vw.px / sc.apparent(1.).max(1e-6) };
    let (x1, y1) = ((x0 + TILE).min(w - 1), (y0 + TILE).min(h - 1));
    let (gw, gh) = (x1 - x0 + 1, y1 - y0 + 1);
    let mut hits: Vec<Option<Hit>> = (0..gw * gh).map(|_| None).collect();
    let mut t0 = [0f32; (TILE / 8 + 1) * (TILE / 8 + 1)];
    let bw = TILE / 8 + 1;
    for j in 0..gh.div_ceil(8) {
        for i in 0..gw.div_ceil(8) {
            let r = ray((x0 + i * 8) as f32 + 4., (y0 + j * 8) as f32 + 4.);
            t0[j * bw + i] = bundle(sc, r.0, r.1, vw.px0 * 6.2, vw.px * 6.2);
            if x0 + i * 8 < w && y0 + j * 8 < h { unsafe { *starts.add((y0 / 8 + j) * w.div_ceil(8) + x0 / 8 + i) = t0[j * bw + i] } }
        }
    }
    let (ox, oy) = ((w - x0).min(TILE), (h - y0).min(TILE));
    let lazy = f.lazy > 0.;
    let shoot = |i: usize, j: usize| { let r = ray((x0 + i) as f32 + 0.5, (y0 + j) as f32 + 0.5); trace(sc, r.0, r.1, t0[j / 8 * bw + i / 8], 0, cone) };
    for j in 0..gh { for i in 0..gw { if !lazy || i % 2 == 0 && j % 2 == 0 { hits[j * gw + i] = Some(shoot(i, j)) } } }
    // channel 0 is AO, then one per light; NaN = not worked out yet
    let mut ch = vec![[f32::NAN; NL]; gw * gh];
    let mut traced = 0;
    // colour of one traced pixel
    let mut paint = |hits: &[Option<Hit>], i: usize, j: usize| -> Pix {
        let k = j * gw + i;
        let x = hits[k].as_ref().unwrap();
        let id = hid(x);
        let (o, d) = ray((x0 + i) as f32 + 0.5, (y0 + j) as f32 + 0.5);
        let mut get = |k: usize, c: usize| -> f32 {
            let e = &mut ch[k][c];
            if e.is_nan() {
                let x = hits[k].as_ref().unwrap();
                *e = if c == 0 { ao(sc, x.p, x.gn) } else { let l = &f.lights[c - 1]; if l.sun { sun(sc, x, l, l.dir, 1e3) } else { let ld = l.p - x.p; let dist = ld.len(); sun(sc, x, l, ld * (1. / dist), dist) } }
            }
            *e
        };
        let mut vis = [-1f32; NL];
        if x.t < MISS {
            // corners of the 4x4 square around the pixel, then of the 2x2 one
            let sq = |s: usize| -> Option<([usize; 4], f32, f32)> {
                let (ci, cj) = (i / s * s, j / s * s);
                if ci + s >= gw || cj + s >= gh { return None }
                let q = [cj * gw + ci, cj * gw + ci + s, (cj + s) * gw + ci, (cj + s) * gw + ci + s];
                let (fx, fy) = ((i - ci) as f32 / s as f32, (j - cj) as f32 / s as f32);
                let hq = q.map(|k| hits[k].as_ref().unwrap());
                let m = hq.map(|h| h.t);
                if hq.iter().all(|h| hid(h) == id && h.gn.dot(x.gn) > 0.85) && (mix(mix(m[0], m[1], fx), mix(m[2], m[3], fx), fy) - x.t).abs() < 0.004 * x.t { Some((q, fx, fy)) } else { None }
            };
            let sqs = [sq(STEP), sq(2)];
            // how much each lamp gives here, to leave out the shadows of those that hardly count
            let mut give = [0f32; NL];
            let mut all = 0f32;
            if f.shadow_cut > 0. { for c in 1..=nl { if let Some((_, _, wr, _, at)) = reach(sc.w, &f.lights[c - 1], x.p, x.n, x.mt.sss, CUT) { let l = &f.lights[c - 1]; give[c] = at * l.c.0.max(l.c.2) * wr.0; all += give[c] } } }
            for c in 0..=nl {
                if c > 0 && reach(sc.w, &f.lights[c - 1], x.p, x.n, x.mt.sss, CUT).is_none() { continue }
                if c > 0 && (f.lights[c - 1].soft <= 0. || give[c] < f.shadow_cut * all) { vis[c] = 1.; continue }
                for s in &sqs {
                    if let Some((q, fx, fy)) = s {
                        let a = [get(q[0], c), get(q[1], c), get(q[2], c), get(q[3], c)];
                        let (lo, hi) = (a[0].min(a[1]).min(a[2]).min(a[3]), a[0].max(a[1]).max(a[2]).max(a[3]));
                        if hi - lo < f.vis_tol { vis[c] = mix(mix(a[0], a[1], *fx), mix(a[2], a[3], *fx), *fy); break }
                    }
                }
                if vis[c] < 0. { vis[c] = get(k, c) }
            }
        }
        let c = light(sc, o, d, x, vis[0], |i, l, ld, dist| if i + 1 < NL { vis[i + 1] } else { sun(sc, x, l, ld, dist) }, 0, CUT, hash((x0 + i) as i32, (y0 + j) as i32, 7));
        traced += 1;
        if !normals.is_null() { unsafe { std::ptr::write(normals.add((y0 + j) * w + x0 + i), x.n) } }
        Pix { c, z: x.t.min(zm), id, vis }
    };
    let put = |i: usize, j: usize, p: Pix| unsafe { std::ptr::write(buf.add((y0 + j) * w + x0 + i), p) };
    if !lazy {
        for j in 0..oy { for i in 0..ox { let p = paint(&hits, i, j); put(i, j, p) } }
        return traced;
    }
    let (qw, qh) = (gw.div_ceil(2), gh.div_ceil(2));
    let mut even: Vec<Pix> = Vec::with_capacity(qw * qh);
    for j in 0..qh { for i in 0..qw { even.push(paint(&hits, i * 2, j * 2)) } }
    for j in (0..oy).step_by(2) {
        for i in (0..ox).step_by(2) {
            let e = |a: usize, b: usize| &even[(j / 2 + b) * qw + i / 2 + a];
            put(i, j, e(0, 0).clone());
            let mut same = i + 2 < gw && j + 2 < gh;
            if same {
                let h = |a: usize, b: usize| hits[(j + b) * gw + i + a].as_ref().unwrap();
                let (q, hq) = ([e(0, 0), e(1, 0), e(0, 1), e(1, 1)], [h(0, 0), h(2, 0), h(0, 2), h(2, 2)]);
                same = hq.iter().all(|h| !h.graze) && q.iter().all(|p| p.id == q[0].id) && hq.iter().all(|h| h.gn.dot(hq[0].gn) > 0.97) && (q[0].z + q[3].z - q[1].z - q[2].z).abs() < 0.01 * q[0].z;
                if same {
                    // compared after exposure, as the eye will see them
                    let s = q.map(|p| p.c * f.exposure);
                    for g in [|c: V| c.0, |c: V| c.1, |c: V| c.2] {
                        let g = |c: V| { let x = g(c).max(0.); (x / (x + 0.35)).sqrt() };
                        let a = s.map(g);
                        let (lo, hi) = (a[0].min(a[1]).min(a[2]).min(a[3]), a[0].max(a[1]).max(a[2]).max(a[3]));
                        // a steady slope is fine, texture is not
                        if hi - lo > f.lazy * 6. || (a[0] + a[3] - a[1] - a[2]).abs() > f.lazy { same = false }
                    }
                }
            }
            for (a, b) in [(1, 0), (0, 1), (1, 1)] {
                let (x, y) = (i + a, j + b);
                if x >= ox || y >= oy { continue }
                if same {
                    let (fx, fy) = (a as f32 * 0.5, b as f32 * 0.5);
                    let l = |f: &dyn Fn(&Pix) -> f32| mix(mix(f(e(0, 0)), f(e(1, 0)), fx), mix(f(e(0, 1)), f(e(1, 1)), fx), fy);
                    let c = mixv(mixv(e(0, 0).c, e(1, 0).c, fx), mixv(e(0, 1).c, e(1, 1).c, fx), fy);
                    put(x, y, Pix { c, z: l(&|p| p.z), id: e(0, 0).id, vis: e(0, 0).vis });
                    if !normals.is_null() { unsafe { let n = std::ptr::read(normals.add((y0 + j) * w + x0 + i)); std::ptr::write(normals.add((y0 + y) * w + x0 + x), n) } }
                } else {
                    hits[y * gw + x] = Some(shoot(x, y));
                    let p = paint(&hits, x, y);
                    put(x, y, p)
                }
            }
        }
    }
    traced
}
/// Extra sample inside a pixel. Light already worked out for the same surface next door is reused.
fn extra<W: World>(sc: &Accel<W>, o: V, d: V, t0: f32, near: [&Pix; 5], jit: f32) -> V {
    let x = trace(sc, o, d, t0, 0, 0.);
    let id = hid(&x);
    let z = x.t.min(zmax(sc.w.fr()));
    let q = near.into_iter().find(|q| q.id == id && (q.z - z).abs() < 0.01 * z);
    let a = if x.t >= MISS { 1. } else if let Some(q) = q { q.vis[0] } else { ao(sc, x.p, x.gn) };
    light(sc, o, d, &x, a, |i, l, ld, dist| match q { Some(q) if i + 1 < NL && q.vis[i + 1] >= 0. => q.vis[i + 1], _ => sun(sc, &x, l, ld, dist) }, 0, CUT, jit)
}
fn pool(n: usize, f: &(dyn Fn(usize) + Sync)) {
    let nt = std::thread::available_parallelism().map(|x| x.get()).unwrap_or(4);
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| for _ in 0..nt { s.spawn(|| loop { let i = next.fetch_add(1, Ordering::Relaxed); if i >= n { break } f(i) }); });
}
/// Reads a quarter-size picture smoothly.
fn quarter(b: &[V], qw: usize, qh: usize, x: usize, y: usize) -> V {
    let (bx, by) = ((x as f32 / 4. - 0.5).max(0.), (y as f32 / 4. - 0.5).max(0.));
    let (i, j) = ((bx as usize).min(qw - 2), (by as usize).min(qh - 2));
    let (a, q) = (sat(bx - i as f32), sat(by - j as f32));
    mixv(mixv(b[j * qw + i], b[j * qw + i + 1], a), mixv(b[(j + 1) * qw + i], b[(j + 1) * qw + i + 1], a), q)
}
/// Renders one frame to RGB8.
pub fn frame<W: World>(world: &W, mem: &mut Mem, w: usize, h: usize) -> Vec<u8> {
    let clock = std::time::Instant::now();
    let pr = std::env::var("TIMING").is_ok();
    let tick = |n: &str| if pr { eprint!("{n} {:.3}  ", clock.elapsed().as_secs_f64()) };
    let st = world.fr();
    let lk = &st.look;
    let out8 = |x: f32| (sat(x) * 255. + 0.5) as u8;
    if lk.fade >= 1. { let c = [out8(lk.fade_c.0), out8(lk.fade_c.1), out8(lk.fade_c.2)]; return c.iter().copied().cycle().take(w * h * 3).collect() }
    let f = (st.tgt - st.cam).norm();
    let r0 = if f.1.abs() > 0.9995 { v(1., 0., 0.) } else { f.cross(v(0., 1., 0.)).norm() };
    let u0 = r0.cross(f);
    let (sn, cs) = (st.roll.to_radians()).sin_cos();
    let r = r0 * cs + u0 * sn;
    let u = u0 * cs - r0 * sn;
    let th = (st.fov.to_radians() * 0.5).tan();
    let asp = w as f32 / h as f32;
    let n = w * h;
    let flat = st.ortho > 0.;
    let mut buf = vec![Pix { c: v(0., 0., 0.), z: 0., id: 0, vis: [0.; NL] }; n];
    let ray = |x: f32, y: f32| {
        if flat { let sx = (x / w as f32 * 2. - 1.) * st.ortho * asp; let sy = (1. - y / h as f32 * 2.) * st.ortho; return (st.cam + r * sx + u * sy, f) }
        let sx = (x / w as f32 * 2. - 1.) * th * asp;
        let sy = (1. - y / h as f32 * 2.) * th;
        (st.cam, (f + r * sx + u * sy).norm())
    };
    let want = world.drawing();
    let key = world.same_as().map(|k| k ^ ((w as u64) << 48) ^ ((h as u64) << 32));
    let kept = key.and_then(|k| mem.keep.iter().find(|q| q.0 == k).and_then(|q| q.1.downcast_ref::<(Vec<Pix>, Vec<V>, Vec<V>)>()).map(|q| q.clone()));
    let (buf, mut col, normals) = if let Some(q) = kept { q } else {
    let mut normals = vec![v(0., 0., 0.); if want { n } else { 0 }];
    let np = if want { normals.as_mut_ptr() as usize } else { 0 };
    let acc = Accel::new(world, mem);
    let sc = &acc;
    let vw = &if flat { View { w, h, px: 0., px0: 2. * st.ortho / h as f32 } } else { View { w, h, px: 2. * th / h as f32, px0: 0. } };
    let sw = w.div_ceil(8);
    let mut starts = vec![0.01f32; sw * h.div_ceil(8)];
    let sp = starts.as_mut_ptr() as usize;
    let bp = buf.as_mut_ptr() as usize;
    let (tx, ty) = (w.div_ceil(TILE), h.div_ceil(TILE));
    let seen = AtomicUsize::new(0);
    pool(tx * ty, &|i| { seen.fetch_add(tile(sc, i % tx * TILE, i / tx * TILE, vw, &ray, bp as *mut Pix, sp as *mut f32, np as *mut V), Ordering::Relaxed); });
    tick("rays");
    if pr { eprint!("traced {:.0}%  ", seen.load(Ordering::Relaxed) as f32 / n as f32 * 100.) }
    // extra samples only where edges alias
    let mut col: Vec<V> = buf.iter().map(|b| b.c).collect();
    let cp = col.as_mut_ptr() as usize;
    pool(tx * ty, &|i| {
        let (x0, y0) = (i % tx * TILE, i / tx * TILE);
        for y in y0.max(1)..(y0 + TILE).min(h - 1) {
            for x in x0.max(1)..(x0 + TILE).min(w - 1) {
                let k = y * w + x;
                let c = &buf[k];
                let l = tm(c.c);
                let mut e = false;
                for q in [k - 1, k + 1, k - w, k + w] {
                    let o = &buf[q];
                    let dl = (tm(o.c) - l).abs();
                    if (o.id != c.id || (o.z - c.z).abs() > 0.05 * c.z) && dl > 0.012 || dl > 0.075 { e = true; break }
                }
                if e && st.aa > 0 {
                    let near = [c, &buf[k - 1], &buf[k + 1], &buf[k - w], &buf[k + w]];
                    let mut a = c.c * (1. / (1. + tm(c.c) * 3.));
                    let mut wt = 1. / (1. + tm(c.c) * 3.);
                    for &(dx, dy) in [(0.17, 0.25), (0.85, 0.40), (0.42, 0.88)].iter().take(st.aa as usize) {
                        let rr = ray(x as f32 + dx, y as f32 + dy);
                        let q = extra(sc, rr.0, rr.1, starts[y / 8 * sw + x / 8], near, hash(x as i32, y as i32, 8));
                        let k = 1. / (1. + tm(q) * 3.);
                        a += q * k;
                        wt += k
                    }
                    unsafe { *(cp as *mut V).add(k) = a * (1. / wt) }
                }
            }
        }
    });
    tick("aa");
    drop(acc);
    if let Some(k) = key { if mem.keep.len() >= 3 { mem.keep.remove(0); } mem.keep.push((k, Box::new((buf.clone(), col.clone(), normals.clone())))) }
    (buf, col, normals) };
    if lk.line > 0. { ink(&mut col, &buf, w, h, lk) }
    // dust, embers, rain
    let project = |p: V| -> Option<(f32, f32, f32, f32)> { let d = p - st.cam; let z = d.dot(f); if z < 0.05 { return None } let q = if flat { st.ortho } else { z * th }; Some(((d.dot(r) / (q * asp) * 0.5 + 0.5) * w as f32, (0.5 - d.dot(u) / q * 0.5) * h as f32, z, 0.5 * h as f32 / q)) };
    for q in &st.parts {
        if q.r <= 0. { continue }
        let Some((sx, sy, z, m)) = project(q.p) else { continue };
        let coc = st.dof * (1. / z - 1. / st.focus).abs() * h as f32 * 0.5;
        let r0 = q.r * m;
        let rr = (r0 * r0 + coc * coc).sqrt().max(0.7);
        let k = (r0 * r0 / (rr * rr)).min(1.);
        let re = (rr * 2.2).ceil() as i32;
        for y in (sy as i32 - re).max(0)..(sy as i32 + re + 1).min(h as i32) {
            for x in (sx as i32 - re).max(0)..(sx as i32 + re + 1).min(w as i32) {
                let i = y as usize * w + x as usize;
                if buf[i].z < z - 0.02 { continue }
                let dd = ((x as f32 - sx).powi(2) + (y as f32 - sy).powi(2)) / (rr * rr);
                col[i] += q.c * (k * (-dd * 1.4).exp());
            }
        }
    }
    for q in &st.sprites {
        let (Some((ax, ay, z, m)), Some((bx, by, _, _))) = (project(q.p), project(q.to)) else { continue };
        let coc = st.dof * (1. / z - 1. / st.focus).abs() * h as f32 * 0.5;
        let r0 = q.r * m;
        let rr = (r0 * r0 + coc * coc).sqrt().max(0.75);
        let (dx, dy) = (bx - ax, by - ay);
        let ln = (dx * dx + dy * dy).sqrt();
        // energy spreads out as blur widens the mark
        let k = (r0 / rr).min(1.) * ((r0 * 2. + ln) / (rr * 2. + ln)).min(1.);
        let re = rr * 1.6 + 1.;
        let (x0, x1) = ((ax.min(bx) - re).max(0.) as i32, ((ax.max(bx) + re) as i32 + 1).min(w as i32));
        let (y0, y1) = ((ay.min(by) - re).max(0.) as i32, ((ay.max(by) + re) as i32 + 1).min(h as i32));
        let l2 = (dx * dx + dy * dy).max(1e-4);
        for y in y0..y1 {
            for x in x0..x1 {
                let i = y as usize * w + x as usize;
                if buf[i].z < z - 0.02 { continue }
                let (px, py) = (x as f32 + 0.5 - ax, y as f32 + 0.5 - ay);
                let t = sat((px * dx + py * dy) / l2);
                let d = ((px - dx * t).powi(2) + (py - dy * t).powi(2)).sqrt() / rr;
                let a = k * ss(1.4, 0.5, d);
                if a <= 0. { continue }
                col[i] = col[i] * (1. - a * q.cover) + q.c * a;
            }
        }
    }
    for q in &st.ripples {
        // the air bends in a ring: pixels are pulled from nearer the middle, with a pale edge
        let Some((sx, sy, z, m)) = project(q.p) else { continue };
        let (rp, wp) = (q.r * m, (q.w * m).max(3.));
        let out = rp + wp;
        if out < 1. || rp - wp > ((w * w + h * h) as f32).sqrt() * 2. { continue }
        let was = col.clone();
        let (x0, x1) = ((sx - out).max(0.) as i32, ((sx + out) as i32 + 1).min(w as i32));
        let (y0, y1) = ((sy - out).max(0.) as i32, ((sy + out) as i32 + 1).min(h as i32));
        for y in y0..y1 {
            for x in x0..x1 {
                let (dx, dy) = (x as f32 + 0.5 - sx, y as f32 + 0.5 - sy);
                let d = (dx * dx + dy * dy).sqrt();
                let e = (d - rp) / wp;
                if e.abs() >= 1. || d < 1. { continue }
                let i = y as usize * w + x as usize;
                if buf[i].z < z - q.r * 0.8 { continue }
                let bell = (1. - e * e) * (1. - e * e);
                let shift = q.k * wp * 0.55 * bell;
                let (fx, fy) = ((x as f32 - dx / d * shift).clamp(0., w as f32 - 1.001), (y as f32 - dy / d * shift).clamp(0., h as f32 - 1.001));
                let (ix, iy) = (fx as usize, fy as usize);
                let (ax, ay) = (fx - ix as f32, fy - iy as f32);
                let at = |i: usize, j: usize| was[j * w + i];
                let c = mixv(mixv(at(ix, iy), at(ix + 1, iy), ax), mixv(at(ix, iy + 1), at(ix + 1, iy + 1), ax), ay);
                let rim = (1. - ((e - 0.35) * 2.2).powi(2)).max(0.) * q.k;
                col[i] = c * (1. + 0.35 * q.k * bell) + v(0.055, 0.065, 0.08) * rim;
            }
        }
    }
    if st.dof > 0. { lens_blur(&mut col, &buf, st, w, h) }
    let (qw, qh) = (w / 4, h / 4);
    if !st.beams.is_empty() { beams(&mut col, &buf, st, w, h, &ray); tick("beams"); }
    if !st.rays.is_empty() { let at: Vec<_> = st.rays.iter().filter_map(|q| project(q.p).map(|(x, y, z, m)| (x / 4., y / 4., z, (q.r * m / 4.).max(2.), q.c))).collect(); rays(&mut col, &buf, &at, st.fr, w, h); tick("godrays"); }
    if st.streak > 0. { streak(&mut col, st.streak, w, h) }
    // soft edges
    if lk.edge_blur > 0. {
        let mut s4 = vec![v(0., 0., 0.); qw * qh];
        for y in 0..qh { for x in 0..qw { let mut a = v(0., 0., 0.); for j in 0..4 { for i in 0..4 { a += col[(y * 4 + j) * w + x * 4 + i] } } s4[y * qw + x] = a * (1. / 16.) } }
        let s4 = blur(&s4, qw, qh, qh as f32 * 0.010);
        for y in 0..h {
            for x in 0..w {
                let (nx, ny) = ((x as f32 / w as f32 - 0.5) * 0.75, y as f32 / h as f32 - 0.5);
                let k = lk.edge_blur * ss(0.25, 0.50, (nx * nx + ny * ny).sqrt());
                if k > 0. {
                    let (bx, by) = ((x as f32 / 4. - 0.5).clamp(0., qw as f32 - 1.001), (y as f32 / 4. - 0.5).clamp(0., qh as f32 - 1.001));
                    let (i, j) = ((bx as usize).min(qw - 2), (by as usize).min(qh - 2));
                    let (a, q) = (bx - i as f32, by - j as f32);
                    let b = mixv(mixv(s4[j * qw + i], s4[j * qw + i + 1], a), mixv(s4[(j + 1) * qw + i], s4[(j + 1) * qw + i + 1], a), q);
                    col[y * w + x] = mixv(col[y * w + x], b, k)
                }
            }
        }
    }
    tick("lens");
    // bloom at quarter size
    let mut b = vec![v(0., 0., 0.); qw * qh];
    let bp = b.as_mut_ptr() as usize;
    pool(qh, &|y| for x in 0..qw {
        let mut a = v(0., 0., 0.);
        for j in 0..4 { for i in 0..4 { let c = col[(y * 4 + j) * w + x * 4 + i]; let l = c.0.max(c.1).max(c.2); if l > 0.25 { a += c * (ss(0.25, 1.3, l) * (1. / (1. + l * 0.18))) } } }
        unsafe { *(bp as *mut V).add(y * qw + x) = a * (1. / 16.) }
    });
    let mut two = [vec![], vec![]];
    { let (p, q) = two.split_at_mut(1); std::thread::scope(|s| { s.spawn(|| p[0] = blur(&blur(&b, qw, qh, qh as f32 * 0.030), qw, qh, qh as f32 * 0.030)); q[0] = blur(&b, qw, qh, qh as f32 * 0.008); }); }
    let [wide, tight] = two;
    let mut out = vec![0u8; n * 3];
    let ptr = out.as_mut_ptr() as usize;
    let seed = st.fr;
    let fade = 1. - lk.fade;
    pool(h, &|y| {
        let row = unsafe { std::slice::from_raw_parts_mut((ptr as *mut u8).add(y * w * 3), w * 3) };
        for x in 0..w {
            let mut c = col[y * w + x];
            c += quarter(&wide, qw, qh, x, y) * (0.20 * lk.bloom) + quarter(&tight, qw, qh, x, y) * (0.16 * lk.bloom);
            let (nx, ny) = (x as f32 / w as f32 - 0.5, y as f32 / h as f32 - 0.5);
            c = c * (st.exposure * (1. - lk.corner * (nx * nx * 0.9 + ny * ny * 0.75)) * (1. - lk.vig * ss(0.12, 0.55, (nx * nx + ny * ny).sqrt())));
            // filmic curve, or a near-straight one for bright flat looks
            let ac = |x: f32| sat((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14));
            c = v(c.0 * lk.gain.0, c.1 * lk.gain.1, c.2 * lk.gain.2);
            let film = v(ac(c.0), ac(c.1), ac(c.2));
            let mut c = if lk.tone >= 1. { film } else { let s = |x: f32| if x < 0.7 { x.max(0.) } else { 1. - 0.3 * (-(x - 0.7) / 0.3).exp() }; mixv(v(s(c.0), s(c.1), s(c.2)), film, lk.tone) };
            let l = c.0 * 0.3 + c.1 * 0.59 + c.2 * 0.11;
            let sh = 1. - ss(0., 0.32, l);
            c = c + lk.shadow_tint * sh * ss(0.0, 0.03, l + 0.01);
            c = mixv(v(l, l, l), c, 1.08 * lk.sat);
            let g = |x: f32| sat(x).powf(1. / 2.2);
            let mut c = v(g(c.0), g(c.1), g(c.2));
            if lk.contrast != 1. { let k = |x: f32| sat((x - 0.45) * lk.contrast + 0.45); c = v(k(c.0), k(c.1), k(c.2)) }
            let l = (c.0 + c.1 + c.2) / 3.;
            let gr = (hash(x as i32, y as i32, seed) + hash(x as i32, y as i32, seed + 977) - 1.) * (lk.grain * (1. - 0.6 * l));
            c = c + v(gr, gr, gr);
            if lk.invert { let m = 1. - ss(0.03, 0.45, (c.0 + c.1 + c.2) / 3.); c = v(m, m * 0.95, m * 0.86) }
            for (i, (q, z)) in [(c.0, lk.fade_c.0), (c.1, lk.fade_c.1), (c.2, lk.fade_c.2)].iter().enumerate() { row[x * 3 + i] = out8(q * fade + z * lk.fade) }
        }
    });
    tick("grade");
    if want && (!flat || world.draw_ortho()) {
        let (z, id): (Vec<f32>, Vec<u32>) = buf.iter().map(|b| (b.z, b.id)).unzip();
        world.draw(&mut out, &Screen { w, h, cam: st.cam, f, r, u, th, z: &z, id: &id, n: &normals });
        tick("draw");
    }
    if pr { eprintln!() }
    out
}
/// Drawn outlines where one thing stands in front of another.
fn ink(col: &mut [V], buf: &[Pix], w: usize, h: usize, lk: &Look) {
    let rad = (lk.line * h as f32 / 1280.).max(0.6);
    let re = rad.ceil() as i32;
    let ptr = col.as_mut_ptr() as usize;
    pool(h, &|y| for x in 0..w {
        let c = &buf[y * w + x];
        let mut k = 0f32;
        for dy in -re..=re {
            for dx in -re..=re {
                let (i, j) = (x as i32 + dx, y as i32 + dy);
                if i < 0 || j < 0 || i >= w as i32 || j >= h as i32 { continue }
                let o = &buf[j as usize * w + i as usize];
                // the line belongs to the nearer thing's outer edge
                let e = if o.id != c.id { if o.id >> 8 != c.id >> 8 || (o.z - c.z).abs() > 0.02 * c.z { 1f32 } else { 0.55 } } else if (o.z - c.z).abs() > 0.06 * c.z.min(o.z) { 1. } else { 0. };
                if e > 0. { k = k.max(e * sat(rad + 0.5 - ((dx * dx + dy * dy) as f32).sqrt())) }
            }
        }
        if k > 0. { unsafe { let p = (ptr as *mut V).add(y * w + x); *p = mixv(*p, lk.line_c, k * 0.9) } }
    });
}
/// Light shafts, worked out on every 4th pixel each way and clipped where something solid is nearer.
fn beams(col: &mut [V], buf: &[Pix], st: &Frame, w: usize, h: usize, ray: &(impl Fn(f32, f32) -> (V, V) + Sync)) {
    let (qw, qh) = (w / 4, h / 4);
    let mut q = vec![(v(0., 0., 0.), 0f32); qw * qh];
    let qp = q.as_mut_ptr() as usize;
    pool(qh, &|y| for x in 0..qw {
        let z = buf[(y * 4 + 2) * w + x * 4 + 2].z;
        let (o, d) = ray((x * 4) as f32 + 2., (y * 4) as f32 + 2.);
        let mut sum = v(0., 0., 0.);
        for b in &st.beams {
            // the stretch of this ray that passes the ball holding the cone
            let tan = (1. - b.co * b.co).max(0.).sqrt() / b.co.max(0.05);
            let half = b.len * 0.5;
            let oc = o - (b.p + b.d * half);
            let rr = half * half + (b.len * tan).powi(2);
            let mid = -oc.dot(d);
            let disc = mid * mid - oc.dot(oc) + rr;
            if disc <= 0. { continue }
            let (t0, t1) = ((mid - disc.sqrt()).max(0.05), (mid + disc.sqrt()).min(z));
            if t1 <= t0 { continue }
            const N: usize = 24;
            let dt = (t1 - t0) / N as f32;
            let j = hash(x as i32, y as i32, st.fr);
            let mut a = 0f32;
            for i in 0..N {
                let p = o + d * (t0 + (i as f32 + j) * dt);
                let e = p - b.p;
                let s = e.dot(b.d);
                if s <= 0. || s >= b.len { continue }
                let cs = s / e.len().max(1e-4);
                if cs <= b.co { continue }
                let n = if b.dust > 0. { 1. - b.dust + b.dust * 2. * noise(p * 2.6 + v(st.t * 0.05, -st.t * 0.11, st.t * 0.07)) } else { 1. };
                a += ss(b.co, b.ci.max(b.co + 1e-3), cs) * ss(0., 0.35, s) * (1. - s / b.len) / (1. + s * s * 0.04) * n * dt;
            }
            sum += b.c * a;
        }
        unsafe { *(qp as *mut (V, f32)).add(y * qw + x) = (sum, z) }
    });
    // smooth away the sampling grain, then enlarge, keeping edges of nearer things sharp
    let mut s = q.clone();
    for y in 0..qh { for x in 0..qw {
        let (c0, z0) = q[y * qw + x];
        let (mut a, mut n) = (c0 * 2., 2.);
        for (i, j) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] { if i < qw && j < qh { let (c, z) = q[j * qw + i]; if (z - z0).abs() < 0.08 * z0 + 0.05 { a += c; n += 1. } } }
        s[y * qw + x] = (a * (1. / n), z0);
    } }
    let ptr = col.as_mut_ptr() as usize;
    pool(h, &|y| for x in 0..w {
        let z = buf[y * w + x].z;
        let (bx, by) = ((x as f32 / 4. - 0.5).clamp(0., qw as f32 - 1.001), (y as f32 / 4. - 0.5).clamp(0., qh as f32 - 1.001));
        let (i, j) = (bx as usize, by as usize);
        let (fx, fy) = (bx - i as f32, by - j as f32);
        let (mut a, mut n) = (v(0., 0., 0.), 0f32);
        for (di, dj, k) in [(0, 0, (1. - fx) * (1. - fy)), (1, 0, fx * (1. - fy)), (0, 1, (1. - fx) * fy), (1, 1, fx * fy)] {
            let (c, zq) = s[((j + dj).min(qh - 1)) * qw + (i + di).min(qw - 1)];
            let k = (k + 0.01) / (1. + (zq - z).abs() / (0.03 * z + 0.02));
            a += c * k;
            n += k;
        }
        unsafe { *(ptr as *mut V).add(y * w + x) += a * (1. / n) }
    });
}
/// God rays: each point gathers the bright spot along the line toward it. Solid things in front leave dark streaks.
fn rays(col: &mut [V], buf: &[Pix], at: &[(f32, f32, f32, f32, V)], fr: i32, w: usize, h: usize) {
    let (qw, qh) = (w / 4, h / 4);
    for &(sx, sy, z, r, c) in at {
        let mut sum = vec![v(0., 0., 0.); qw * qh];
        // the spot, only where nothing nearer than it stands in the way
        let spot: Vec<f32> = (0..qw * qh).map(|i| {
            let (x, y) = (i % qw, i / qw);
            let d = ((x as f32 + 0.5 - sx).powi(2) + (y as f32 + 0.5 - sy).powi(2)).sqrt() / r;
            if d >= 1. || buf[(y * 4 + 2) * w + x * 4 + 2].z < z - 0.25 { 0. } else { (1. - d * d).powi(2) }
        }).collect();
        if spot.iter().all(|x| *x <= 0.) { continue }
        let get = |x: f32, y: f32| if x < 0. || y < 0. || x >= qw as f32 || y >= qh as f32 { 0. } else { spot[y as usize * qw + x as usize] };
        let sp = sum.as_mut_ptr() as usize;
        pool(qh, &|y| for x in 0..qw {
            const N: usize = 44;
            let (dx, dy) = (sx - (x as f32 + 0.5), sy - (y as f32 + 0.5));
            let j = hash(x as i32, y as i32, fr + 7);
            let (mut a, mut k) = (0f32, 1f32);
            for i in 0..N {
                let u = (i as f32 + j) / N as f32;
                a += get(x as f32 + 0.5 + dx * u, y as f32 + 0.5 + dy * u) * k;
                k *= 0.965;
            }
            // shafts fade with distance from the spot
            let far = 1. / (1. + (dx * dx + dy * dy) / (qh as f32 * qh as f32 * 0.18));
            unsafe { *(sp as *mut V).add(y * qw + x) = c * (a / 22. * far + get(x as f32 + 0.5, y as f32 + 0.5) * 0.35) }
        });
        let soft = blur(&sum, qw, qh, 1.2);
        let ptr = col.as_mut_ptr() as usize;
        pool(h, &|y| for x in 0..w {
            // air in front of a nearer thing is thinner, so faces stay clear
            let k = 0.4 + 0.6 * ss(z - 0.9, z - 0.2, buf[y * w + x].z);
            unsafe { *(ptr as *mut V).add(y * w + x) += quarter(&soft, qw, qh, x, y) * k }
        });
    }
}
/// A wide lens: the brightest points smear sideways in blue.
fn streak(col: &mut [V], k: f32, w: usize, h: usize) {
    let (qw, qh) = (w / 4, h / 4);
    let hot: Vec<V> = (0..qw * qh).map(|i| { let c = col[(i / qw * 4 + 2) * w + i % qw * 4 + 2]; let l = c.0.max(c.1).max(c.2); if l > 0.9 { v(0.35, 0.55, 1.) * ((l - 0.9).min(2.)) } else { v(0., 0., 0.) } }).collect();
    let reach = (qw / 3).max(8) as i32;
    let mut out = vec![v(0., 0., 0.); qw * qh];
    for y in 0..qh { for x in 0..qw {
        let c = hot[y * qw + x];
        if c.2 <= 0. { continue }
        for d in -reach..=reach { let i = x as i32 + d; if i >= 0 && i < qw as i32 { let f = 1. - (d.abs() as f32 / reach as f32); out[y * qw + i as usize] += c * (f * f * 0.09 * k) } }
    } }
    let ptr = col.as_mut_ptr() as usize;
    pool(h, &|y| for x in 0..w { unsafe { *(ptr as *mut V).add(y * w + x) += quarter(&out, qw, qh, x, y) } });
}
fn lens_blur(col: &mut [V], buf: &[Pix], st: &Frame, w: usize, h: usize) {
    let mx = h as f32 * 0.016;
    let coc: Vec<f32> = buf.iter().map(|b| (st.dof * (1. / b.z.max(0.05) - 1. / st.focus) * h as f32 * 0.5).clamp(-mx, mx)).collect();
    let src = col.to_vec();
    let ptr = col.as_mut_ptr() as usize;
    // widest blur in each 16 px block and its neighbours: taps further out than that add nothing
    let (kw, kh) = (w.div_ceil(16), h.div_ceil(16));
    let mut m0 = vec![0f32; kw * kh];
    for y in 0..h { for x in 0..w { let e = &mut m0[y / 16 * kw + x / 16]; *e = e.max(coc[y * w + x].abs()) } }
    let rb = (mx / 16.).ceil() as i32;
    let wid: Vec<f32> = (0..kw * kh).map(|i| {
        let (x, y) = ((i % kw) as i32, (i / kw) as i32);
        let mut a = 0f32;
        for j in (y - rb).max(0)..=(y + rb).min(kh as i32 - 1) { for i in (x - rb).max(0)..=(x + rb).min(kw as i32 - 1) { a = a.max(m0[j as usize * kw + i as usize]) } }
        a
    }).collect();
    let taps: Vec<(f32, f32, f32)> = (1..40).map(|k| { let rr = mx * (k as f32 / 40.).sqrt(); let (s, c) = (k as f32 * 2.39996).sin_cos(); (rr, rr * c, rr * s) }).collect();
    pool(h, &|y| {
        let row = unsafe { std::slice::from_raw_parts_mut((ptr as *mut V).add(y * w), w) };
        for x in 0..w {
            let i = y * w + x;
            let c0 = coc[i];
            let mut a = src[i];
            let mut wt = 1.;
            let lim = wid[y / 16 * kw + x / 16] + 1.;
            if mx * (1f32 / 40.).sqrt() >= lim { continue }
            let (sn, cs) = (hash(x as i32, y as i32, 1) * 6.28).sin_cos();
            for &(rr, dx, dy) in &taps {
                if rr >= lim { break }
                let (xx, yy) = (x as f32 + dx * cs - dy * sn, y as f32 + dx * sn + dy * cs);
                if xx < 0. || yy < 0. || xx >= w as f32 || yy >= h as f32 { continue }
                let j = yy as usize * w + xx as usize;
                let mut cj = coc[j].abs();
                if coc[j] < c0 { cj = cj.min(c0.abs() + 0.2) }
                if cj <= rr - 1. { continue }
                let q = ss(rr - 1., rr + 1., cj);
                a += src[j] * q;
                wt += q
            }
            row[x] = a * (1. / wt);
        }
    });
}
fn blur(b: &[V], w: usize, h: usize, s: f32) -> Vec<V> {
    let r = (s * 2.).ceil() as i32;
    let k: Vec<f32> = (-r..=r).map(|i| (-(i * i) as f32 / (2. * s * s)).exp()).collect();
    let sm: f32 = k.iter().sum();
    let mut t = vec![v(0., 0., 0.); w * h];
    for y in 0..h { for x in 0..w { let mut a = v(0., 0., 0.); for i in -r..=r { a += b[y * w + (x as i32 + i).clamp(0, w as i32 - 1) as usize] * k[(i + r) as usize] } t[y * w + x] = a * (1. / sm) } }
    let mut o = vec![v(0., 0., 0.); w * h];
    for y in 0..h { for x in 0..w { let mut a = v(0., 0., 0.); for i in -r..=r { a += t[(y as i32 + i).clamp(0, h as i32 - 1) as usize * w + x] * k[(i + r) as usize] } o[y * w + x] = a * (1. / sm) } }
    o
}
