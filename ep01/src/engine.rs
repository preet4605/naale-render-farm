//! Generic SDF raymarch renderer, shading, and camera post-processing.
use crate::m::*;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone, Copy, Debug)]
pub struct Mat {
    pub a: V,
    pub ro: f32,
    pub sp: f32,
    pub e: V,
    pub refl: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Light {
    pub p: V,
    pub c: V,
    pub dir: V,
    pub ci: f32,
    pub co: f32,
    pub soft: f32,
    pub fog: f32,
    pub skip: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub p: V,
    pub r: f32,
    pub c: V,
}

#[derive(Clone, Debug)]
pub struct View {
    pub cam: V,
    pub tgt: V,
    pub fov: f32,
    pub roll: f32,
    pub focus: f32,
    pub dof: f32,
    pub amb: V,
    pub exposure: f32,
    pub fade: f32,
    pub tmax: f32,
    pub frame: i32,
    pub lights: Vec<Light>,
    pub parts: Vec<Part>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            cam: v(0., 1., 3.6),
            tgt: v(0., 1., 0.),
            fov: 36.,
            roll: 0.,
            focus: 3.6,
            dof: 0.,
            amb: v(0.012, 0.014, 0.018),
            exposure: 1.,
            fade: 0.,
            tmax: 16.,
            frame: 0,
            lights: vec![],
            parts: vec![],
        }
    }
}

pub trait World: Sync {
    fn map(&self, p: V) -> (f32, u8);
    fn mat(&self, p: V, n: V, m: u8) -> Mat;
    fn bump(&self, _p: V, _m: u8) -> f32 {
        0.
    }
    fn sky(&self, _d: V) -> V {
        v(0., 0., 0.)
    }
    fn glow(&self, _o: V, _d: V, _t: f32) -> V {
        v(0., 0., 0.)
    }
}

fn march(w: &dyn World, o: V, d: V, tmax: f32, steps: i32) -> (f32, u8) {
    let mut t = 0.01;
    let mut m = 0u8;
    let mut best = (1e9f32, 0f32, 0u8);
    for _ in 0..steps {
        let r = w.map(o + d * t);
        m = r.1;
        let eps = 0.00045 + 0.0006 * t;
        if r.0 < eps {
            return (t, m);
        }
        if r.0 / t < best.0 {
            best = (r.0 / t, t, m);
        }
        t += r.0 * 0.93;
        if t > tmax {
            return (1e9, 0);
        }
    }
    if best.0 < 0.004 {
        (best.1, best.2)
    } else {
        (t, m)
    }
}

fn shadow(w: &dyn World, o: V, d: V, tmax: f32, k: f32) -> f32 {
    let mut t = 0.012;
    let mut r = 1f32;
    let steps = if k > 100. { 90 } else { 34 };
    for _ in 0..steps {
        let h = w.map(o + d * t).0;
        r = r.min(0.5 + 0.5 * k * h / t);
        if r < 0.005 {
            return 0.;
        }
        t += h.clamp(0.008, 0.35);
        if t > tmax {
            break;
        }
    }
    let r = sat(r.max(0.));
    r * r * (3. - 2. * r)
}

fn direct(w: &dyn World, s: &View, p: V, n: V, rd: V, mt: &Mat) -> V {
    let mut o = v(0., 0., 0.);
    let vd = -rd;
    for l in &s.lights {
        let ld = l.p - p;
        let dist = ld.len();
        if dist < 1e-6 {
            continue;
        }
        let ld = ld * (1. / dist);
        let nl = n.dot(ld);
        if nl <= 0. {
            continue;
        }
        let mut at = 1. / (dist * dist + 0.02);
        if l.co > -1. {
            let c = (-ld).dot(l.dir.norm());
            at *= ss(l.co, l.ci, c);
        }
        if at * l.c.0.max(l.c.2) < 0.0012 {
            continue;
        }
        let sh = shadow(w, p + n * 0.004, ld, dist - l.skip, l.soft);
        if sh <= 0. {
            continue;
        }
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
        o += l.c * (mt.a * nlc + v(sp, sp, sp) * 3.1416) * (at * sh);
    }
    o
}

fn normal(w: &dyn World, p: V, m: u8, t: f32) -> V {
    let e = 0.0006 + 0.00035 * t;
    let mut n = v(0., 0., 0.);
    for k in [
        v(1., -1., -1.),
        v(-1., -1., 1.),
        v(-1., 1., -1.),
        v(1., 1., 1.),
    ] {
        n += k * w.map(p + k * e).0;
    }
    let n = n.norm();
    let h0 = w.bump(p, m);
    let q = 0.0009 + 0.0004 * t;
    let gr = v(
        w.bump(p + v(q, 0., 0.), m) - h0,
        w.bump(p + v(0., q, 0.), m) - h0,
        w.bump(p + v(0., 0., q), m) - h0,
    ) * (1. / q);
    (n - (gr - n * gr.dot(n)) * 0.75).norm()
}

fn ao(w: &dyn World, p: V, n: V) -> f32 {
    let mut o = 0.;
    let mut wt = 1.;
    for i in 1..5 {
        let h = 0.018 * (i * i) as f32;
        o += (h - w.map(p + n * h).0).max(0.) * wt / h * 0.42;
        wt *= 0.68;
    }
    sat(1. - o)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct AirProfile {
    ext: f32,
    cap: f32,
    tint: V,
    low_boost: bool,
    soft_vis: bool,
    shaft_cap: f32,
    amb: f32,
}

const AIR_A: AirProfile = AirProfile { ext: 0.010, cap: 12., tint: v(1.0, 0.88, 0.72), low_boost: false, soft_vis: true,  shaft_cap: 0.20, amb: 0.008 };
const AIR_B: AirProfile = AirProfile { ext: 0.075, cap: 10., tint: v(0.95, 0.62, 0.42), low_boost: false, soft_vis: false, shaft_cap: 1.2,  amb: 0.035 };
const AIR_C: AirProfile = AirProfile { ext: 0.08,  cap: 1.,  tint: v(1.0, 1.0, 1.0),   low_boost: false, soft_vis: false, shaft_cap: 1.2,  amb: 0.035 };
const AIR_D: AirProfile = AirProfile { ext: 0.085, cap: 5.,  tint: v(1.0, 0.94, 0.84), low_boost: false, soft_vis: false, shaft_cap: 1.2,  amb: 0.035 };
const AIR_E: AirProfile = AirProfile { ext: 0.045, cap: 14., tint: v(0.45, 0.88, 1.0), low_boost: false, soft_vis: false, shaft_cap: 1.2,  amb: 0.035 };
const AIR_F: AirProfile = AirProfile { ext: 0.010, cap: 55., tint: v(0.68, 0.48, 0.96), low_boost: true,  soft_vis: true,  shaft_cap: 0.12, amb: 0.014 };

fn air_profile(frame: i32) -> Option<AirProfile> {
    if frame >= 9000 {
        return None;
    }
    let &(_, _, set, shot) = crate::shots::SHOTS
        .iter()
        .find(|s| frame >= s.0 && frame < s.1)?;
    match set {
        b'A' => Some(AIR_A),
        b'B' => Some(AIR_B),
        b'C' if shot == 46 => Some(AIR_F),
        b'C' => Some(AIR_C),
        b'D' => Some(AIR_D),
        b'E' => Some(AIR_E),
        b'F' => Some(AIR_F),
        _ => None,
    }
}

fn air_vis(w: &dyn World, p: V, lp: V) -> f32 {
    let to_l = lp - p;
    let dist = to_l.len();
    if dist < 1e-4 {
        return 1.;
    }
    let ld = to_l * (1. / dist);
    let max_t = (dist - 0.05).max(0.);
    let mut t = 0.04;
    for _ in 0..8 {
        if t >= max_t {
            break;
        }
        let h = w.map(p + ld * t).0;
        if h < 0.004 + 0.002 * t {
            return 0.;
        }
        t += h.max(0.02);
    }
    1.
}

fn soft_air_vis(w: &dyn World, p: V, lp: V) -> f32 {
    let to_l = lp - p;
    let dist = to_l.len();
    if dist < 1e-4 {
        return 1.;
    }
    let ld = to_l * (1. / dist);
    let max_t = (dist - 0.05).max(0.);
    let mut t = 0.04;
    let mut vis = 1f32;
    for _ in 0..8 {
        if t >= max_t {
            break;
        }
        let h = w.map(p + ld * t).0;
        if h <= 0. {
            return 0.;
        }
        vis = vis.min(ss(0., 0.18, h / t.max(0.08)));
        t += h.max(0.004);
    }
    vis
}

fn apply_air(
    w: &dyn World,
    s: &View,
    o: V,
    d: V,
    te: f32,
    ft: f32,
    col: V,
    ap: AirProfile,
) -> V {
    let end_t = te.min(ap.cap);
    if end_t <= 1e-5 {
        return col;
    }
    let mid = o + d * (end_t * 0.5);
    let mut best_l: Option<&Light> = None;
    let mut best_score = 0f32;
    for l in &s.lights {
        let to_l = l.p - mid;
        let d2 = to_l.dot(to_l);
        let lum = l.c.0 * 0.3 + l.c.1 * 0.59 + l.c.2 * 0.11;
        let score = lum / (0.5 + d2);
        if score > best_score {
            best_score = score;
            best_l = Some(l);
        }
    }
    let (v0, v1) = if !ap.soft_vis {
        if let Some(l) = best_l {
            (
                air_vis(w, o + d * (end_t * 0.25), l.p),
                air_vis(w, o + d * (end_t * 0.75), l.p),
            )
        } else {
            (0., 0.)
        }
    } else {
        (0., 0.)
    };
    let ds = end_t / 8.;
    let mut tr = 1f32;
    let mut scatter = v(0., 0., 0.);
    let drift1 = v(ft * 0.08, ft * 0.03, ft * 0.05);
    let drift2 = v(-ft * 0.14, ft * 0.07, -ft * 0.09);
    for i in 0..8 {
        let u_t = (i as f32 + 0.5) / 8.;
        let p = o + d * (end_t * u_t);
        let n1 = noise(p * 0.35 + drift1);
        let n2 = noise(p * 1.15 + drift2);
        let dens_mod = 0.45 + 1.10 * sat(n1 * 0.65 + n2 * 0.35);
        let h_mult = if ap.low_boost && p.1 < 1.5 { 2.0 } else { 1.0 };
        let sigma = ap.ext * dens_mod * h_mult;
        let mut source = ap.tint * ap.amb;
        if let Some(l) = best_l {
            let wl = p - l.p;
            let d2 = wl.dot(wl);
            let mut at = 1. / (0.5 + d2);
            if l.co > -1. {
                at *= ss(l.co, l.ci, wl.norm().dot(l.dir.norm()));
            }
            let lr = if ap.soft_vis {
                let rad = l.c * at;
                if rad.0.max(rad.1).max(rad.2) < 0.002 {
                    v(0., 0., 0.)
                } else {
                    rad * soft_air_vis(w, p, l.p)
                }
            } else {
                let vis = mix(v0, v1, sat((u_t - 0.25) / 0.5));
                l.c * (at * vis)
            };
            let sc = ap.shaft_cap;
            let shaft = v(lr.0.clamp(0., sc), lr.1.clamp(0., sc), lr.2.clamp(0., sc));
            source += shaft * ap.tint;
        }
        let tr_step = (-sigma * ds).exp();
        scatter += source * ((1. - tr_step) * tr);
        tr *= tr_step;
    }
    col * tr + scatter
}

fn shade(w: &dyn World, s: &View, o: V, d: V, depth: i32, air: Option<AirProfile>) -> (V, f32, u32) {
    let steps = if depth == 0 { 150 } else { 60 };
    let (t, m) = march(w, o, d, s.tmax, steps);
    let hit = t < s.tmax;
    let mut col;
    let id;
    if !hit {
        col = w.sky(d);
        id = 9999;
    } else {
        let p = o + d * t;
        let n = normal(w, p, m, t);
        let mt = w.mat(p, n, m);
        let a = ao(w, p, n);
        let hemi = mixv(v(0.55, 0.5, 0.48), v(1., 1., 1.1), 0.5 + 0.5 * n.1);
        col = direct(w, s, p, n, d, &mt) + mt.a * s.amb * hemi * a + mt.e;
        if mt.refl > 0.02 && depth == 0 {
            let r = d - n * (2. * d.dot(n));
            let f = 0.04 + 0.96 * (1. - sat(-d.dot(n))).powi(5);
            let c = shade(w, s, p + n * 0.006, r, 1, None).0;
            col += c * (f * mt.refl * 1.3);
        } else if depth == 0 && mt.ro < 0.3 {
            let f = 0.03 + 0.5 * (1. - sat(-d.dot(n))).powi(5);
            col += s.amb * (f * 2.);
        }
        id = m as u32;
    }
    let te = t.min(s.tmax);
    // Light scattering in the air
    let ft = s.frame as f32 / 24.;
    let fog_scale = if air.is_some() { 0.5 } else { 1.0 };
    for l in &s.lights {
        if l.fog <= 0. {
            continue;
        }
        let q = o - l.p;
        let b = q.dot(d);
        let h = (q.dot(q) - b * b).max(0.0006).sqrt();
        let sc = (((te + b) / h).atan() - (b / h).atan()) / h;
        let mut k = l.fog * sc;
        if l.co > -1. {
            let mut kk = 0.;
            for i in 0..8 {
                let p = o + d * (te.min(4.) * (i as f32 + 0.5) / 8.);
                let wl = p - l.p;
                kk += ss(l.co, l.ci, wl.norm().dot(l.dir.norm())) / 8.
                    * (0.6 + 0.8 * noise(p * 5. + v(0., ft * 0.2, ft * 0.1)));
            }
            k *= kk;
        }
        col += l.c * (k * fog_scale);
    }
    col += w.glow(o, d, te);
    if let Some(ap) = air {
        col = apply_air(w, s, o, d, te, ft, col, ap);
    }
    (col, te, id)
}

/// Renders one frame to RGB24 bytes.
pub fn frame(w: &dyn World, s: &View, wd: usize, ht: usize) -> Vec<u8> {
    if s.fade >= 1. {
        return vec![0u8; wd * ht * 3];
    }
    let f = (s.tgt - s.cam).norm();
    let r0 = f.cross(v(0., 1., 0.)).norm();
    let u0 = r0.cross(f);
    let (sn, cs) = s.roll.to_radians().sin_cos();
    let r = r0 * cs + u0 * sn;
    let u = u0 * cs - r0 * sn;
    let th = (s.fov.to_radians() * 0.5).tan();
    let asp = wd as f32 / ht as f32;
    let n = wd * ht;
    let mut buf = vec![(v(0., 0., 0.), 0f32, 0u32); n];
    let nt = std::thread::available_parallelism()
        .map(|x| x.get())
        .unwrap_or(4);
    let ray = |x: f32, y: f32| {
        let sx = (x / wd as f32 * 2. - 1.) * th * asp;
        let sy = (1. - y / ht as f32 * 2.) * th;
        (f + r * sx + u * sy).norm()
    };

    let air = air_profile(s.frame);
    let next = AtomicUsize::new(0);
    let ptr = buf.as_mut_ptr() as usize;
    std::thread::scope(|sc| {
        for _ in 0..nt {
            sc.spawn(|| loop {
                let y = next.fetch_add(1, Ordering::Relaxed);
                if y >= ht {
                    break;
                }
                let row = unsafe {
                    std::slice::from_raw_parts_mut((ptr as *mut (V, f32, u32)).add(y * wd), wd)
                };
                for x in 0..wd {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    row[x] = shade(w, s, s.cam, ray(px, py), 0, air);
                }
            });
        }
    });

    // Edge anti-aliasing
    let src = buf.clone();
    let next = AtomicUsize::new(1);
    let ptr = buf.as_mut_ptr() as usize;
    let tm = |c: V| {
        let l = (c.0 + c.1 + c.2) * 0.6;
        l / (1. + l)
    };
    std::thread::scope(|sc| {
        for _ in 0..nt {
            sc.spawn(|| loop {
                let y = next.fetch_add(1, Ordering::Relaxed);
                if y >= ht.saturating_sub(1) {
                    break;
                }
                let row = unsafe {
                    std::slice::from_raw_parts_mut((ptr as *mut (V, f32, u32)).add(y * wd), wd)
                };
                for x in 1..wd.saturating_sub(1) {
                    let c = &src[y * wd + x];
                    let l = tm(c.0);
                    let mut e = false;
                    for q in [
                        y * wd + x - 1,
                        y * wd + x + 1,
                        (y - 1) * wd + x,
                        (y + 1) * wd + x,
                    ] {
                        let o = &src[q];
                        let dl = (tm(o.0) - l).abs();
                        if (o.2 != c.2 || (o.1 - c.1).abs() > 0.05 * c.1) && dl > 0.012
                            || dl > 0.075
                        {
                            e = true;
                            break;
                        }
                    }
                    if e {
                        let mut a = c.0 * (1. / (1. + tm(c.0) * 3.));
                        let mut wt = 1. / (1. + tm(c.0) * 3.);
                        for (dx, dy) in [(0.17, 0.25), (0.85, 0.40), (0.42, 0.88)] {
                            let (px, py) = (x as f32 + dx, y as f32 + dy);
                            let q = shade(w, s, s.cam, ray(px, py), 0, air).0;
                            let k = 1. / (1. + tm(q) * 3.);
                            a += q * k;
                            wt += k;
                        }
                        row[x].0 = a * (1. / wt);
                    }
                }
            });
        }
    });

    let mut col: Vec<V> = buf.iter().map(|b| b.0).collect();

    // Particles
    for q in &s.parts {
        if q.r <= 0. {
            continue;
        }
        let d = q.p - s.cam;
        let z = d.dot(f);
        if z < 0.05 {
            continue;
        }
        let sx = (d.dot(r) / (z * th * asp) * 0.5 + 0.5) * wd as f32;
        let sy = (0.5 - d.dot(u) / (z * th) * 0.5) * ht as f32;
        let coc = s.dof * (1. / z - 1. / s.focus).abs() * ht as f32 * 0.5;
        let r0 = q.r / (z * th) * 0.5 * ht as f32;
        let rr = (r0 * r0 + coc * coc).sqrt().max(0.7);
        let k = (r0 * r0 / (rr * rr)).min(1.);
        let re = (rr * 2.2).ceil() as i32;
        for y in (sy as i32 - re).max(0)..(sy as i32 + re + 1).min(ht as i32) {
            for x in (sx as i32 - re).max(0)..(sx as i32 + re + 1).min(wd as i32) {
                let i = y as usize * wd + x as usize;
                if buf[i].1 < z - 0.02 {
                    continue;
                }
                let dd = ((x as f32 - sx).powi(2) + (y as f32 - sy).powi(2)) / (rr * rr);
                col[i] += q.c * (k * (-dd * 1.4).exp());
            }
        }
    }

    // Depth of field
    if s.dof > 0. {
        let mx = ht as f32 * 0.016;
        let coc: Vec<f32> = buf
            .iter()
            .map(|b| (s.dof * (1. / b.1.max(0.05) - 1. / s.focus) * ht as f32 * 0.5).clamp(-mx, mx))
            .collect();
        let src = col.clone();
        let next = AtomicUsize::new(0);
        let ptr = col.as_mut_ptr() as usize;
        std::thread::scope(|sc| {
            for _ in 0..nt {
                sc.spawn(|| loop {
                    let y = next.fetch_add(1, Ordering::Relaxed);
                    if y >= ht {
                        break;
                    }
                    let row = unsafe {
                        std::slice::from_raw_parts_mut((ptr as *mut V).add(y * wd), wd)
                    };
                    for x in 0..wd {
                        let i = y * wd + x;
                        let c0 = coc[i];
                        let mut a = src[i];
                        let mut wt = 1.;
                        let jr = hash(x as i32, y as i32, 1) * 6.28;
                        for k in 1..40 {
                            let rr = mx * (k as f32 / 40.).sqrt();
                            let an = k as f32 * 2.39996 + jr;
                            let (xx, yy) = (x as f32 + rr * an.cos(), y as f32 + rr * an.sin());
                            if xx < 0. || yy < 0. || xx >= wd as f32 || yy >= ht as f32 {
                                continue;
                            }
                            let j = yy as usize * wd + xx as usize;
                            let mut cj = coc[j].abs();
                            if coc[j] < c0 {
                                cj = cj.min(c0.abs().max(0.) + 0.2);
                            }
                            let q = ss(rr - 1., rr + 1., cj);
                            if q > 0. {
                                a += src[j] * q;
                                wt += q;
                            }
                        }
                        row[x] = a * (1. / wt);
                    }
                });
            }
        });
    }

    // Bloom at quarter size
    let (bw, bh) = ((wd / 4).max(2), (ht / 4).max(2));
    let mut b = vec![v(0., 0., 0.); bw * bh];
    if wd >= 8 && ht >= 8 {
        for y in 0..bh {
            for x in 0..bw {
                let mut a = v(0., 0., 0.);
                for j in 0..4 {
                    for i in 0..4 {
                        let sy = (y * 4 + j).min(ht - 1);
                        let sx = (x * 4 + i).min(wd - 1);
                        let c = col[sy * wd + sx];
                        let l = c.0.max(c.1).max(c.2);
                        a += c * (ss(0.25, 1.3, l) * (1. / (1. + l * 0.18)));
                    }
                }
                b[y * bw + x] = a * (1. / 16.);
            }
        }
    }
    let wide = blur(&blur(&b, bw, bh, bh as f32 * 0.030), bw, bh, bh as f32 * 0.030);
    let tight = blur(&b, bw, bh, bh as f32 * 0.008);

    let mut out = vec![0u8; n * 3];
    let seed = s.frame;
    let next = AtomicUsize::new(0);
    let ptr = out.as_mut_ptr() as usize;
    std::thread::scope(|sc| {
        for _ in 0..nt {
            sc.spawn(|| loop {
                let y = next.fetch_add(1, Ordering::Relaxed);
                if y >= ht {
                    break;
                }
                let row = unsafe {
                    std::slice::from_raw_parts_mut((ptr as *mut u8).add(y * wd * 3), wd * 3)
                };
                for x in 0..wd {
                    let mut c = col[y * wd + x];
                    let (bx, by) = ((x as f32 / 4. - 0.5).max(0.), (y as f32 / 4. - 0.5).max(0.));
                    let sm = |b: &Vec<V>| {
                        let (i, j) = ((bx as usize).min(bw - 2), (by as usize).min(bh - 2));
                        let (a, q) = (sat(bx - i as f32), sat(by - j as f32));
                        mixv(
                            mixv(b[j * bw + i], b[j * bw + i + 1], a),
                            mixv(b[(j + 1) * bw + i], b[(j + 1) * bw + i + 1], a),
                            q,
                        )
                    };
                    c += sm(&wide) * 0.20 + sm(&tight) * 0.16;
                    let (nx, ny) = (x as f32 / wd as f32 - 0.5, y as f32 / ht as f32 - 0.5);
                    c = c * (s.exposure * (1. - 1.15 * (nx * nx * 0.9 + ny * ny * 0.75)));
                    let ac = |x: f32| sat((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14));
                    let mut c = v(ac(c.0 * 1.02), ac(c.1), ac(c.2 * 1.02));
                    let l = c.0 * 0.3 + c.1 * 0.59 + c.2 * 0.11;
                    let sh = 1. - ss(0., 0.32, l);
                    c = c + v(-0.006, 0.002, 0.010) * sh * ss(0.0, 0.03, l + 0.01);
                    c = mixv(v(l, l, l), c, 1.08);
                    let g = |x: f32| sat(x).powf(1. / 2.2);
                    let mut c = v(g(c.0), g(c.1), g(c.2));
                    let l = (c.0 + c.1 + c.2) / 3.;
                    let gr = (hash(x as i32, y as i32, seed)
                        + hash(x as i32, y as i32, seed + 977)
                        - 1.)
                        * (0.030 * (1. - 0.6 * l));
                    c = c + v(gr, gr, gr);
                    let k = 1. - s.fade;
                    for (i, q) in [c.0, c.1, c.2].iter().enumerate() {
                        row[x * 3 + i] = (sat(*q * k) * 255. + 0.5) as u8;
                    }
                }
            });
        }
    });
    out
}

fn blur(b: &[V], w: usize, h: usize, s: f32) -> Vec<V> {
    let s = s.max(0.5);
    let r = (s * 2.).ceil() as i32;
    let k: Vec<f32> = (-r..=r).map(|i| (-(i * i) as f32 / (2. * s * s)).exp()).collect();
    let sm: f32 = k.iter().sum();
    let mut t = vec![v(0., 0., 0.); w * h];
    for y in 0..h {
        for x in 0..w {
            let mut a = v(0., 0., 0.);
            for i in -r..=r {
                a += b[y * w + (x as i32 + i).clamp(0, w as i32 - 1) as usize] * k[(i + r) as usize];
            }
            t[y * w + x] = a * (1. / sm);
        }
    }
    let mut o = vec![v(0., 0., 0.); w * h];
    for y in 0..h {
        for x in 0..w {
            let mut a = v(0., 0., 0.);
            for i in -r..=r {
                a += t[(y as i32 + i).clamp(0, h as i32 - 1) as usize * w + x] * k[(i + r) as usize];
            }
            o[y * w + x] = a * (1. / sm);
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    struct EmptyWorld;
    impl World for EmptyWorld {
        fn map(&self, _p: V) -> (f32, u8) {
            (100., 0)
        }
        fn mat(&self, _p: V, _n: V, _m: u8) -> Mat {
            Mat { a: v(0., 0., 0.), ro: 0.5, sp: 0., e: v(0., 0., 0.), refl: 0. }
        }
    }

    struct WallWorld {
        z: f32,
    }
    impl World for WallWorld {
        fn map(&self, p: V) -> (f32, u8) {
            ((p.2 - self.z).abs() - 0.1, 1)
        }
        fn mat(&self, _p: V, _n: V, _m: u8) -> Mat {
            Mat { a: v(0., 0., 0.), ro: 0.5, sp: 0., e: v(0., 0., 0.), refl: 0. }
        }
    }

    #[test]
    fn transmittance_decreases_with_distance() {
        let w = EmptyWorld;
        let s = View::default();
        let src = v(1., 1., 1.);
        let near = apply_air(&w, &s, v(0., 2., 0.), v(0., 0., -1.), 2., 0., src, AIR_A);
        let far = apply_air(&w, &s, v(0., 2., 0.), v(0., 0., -1.), 20., 0., src, AIR_A);
        let zero = apply_air(&w, &s, v(0., 2., 0.), v(0., 0., -1.), 20., 0., v(0., 0., 0.), AIR_A);
        let t_near = (near.0 - apply_air(&w, &s, v(0., 2., 0.), v(0., 0., -1.), 2., 0., v(0., 0., 0.), AIR_A).0) / src.0;
        let t_far = (far.0 - zero.0) / src.0;
        assert!(t_near < 1. && t_far < t_near, "t_near={t_near} t_far={t_far}");
    }

    #[test]
    fn opaque_blocker_suppresses_light() {
        let clear = EmptyWorld;
        let blocked = WallWorld { z: -3.2 };
        let s = View {
            lights: vec![Light {
                p: v(0., 2., -4.),
                c: v(20., 20., 20.),
                dir: v(0., 0., 1.),
                ci: -2.,
                co: -2.,
                soft: 10.,
                fog: 0.,
                skip: 0.,
            }],
            ..View::default()
        };
        let c_clear = apply_air(&clear, &s, v(0., 2., 0.), v(0., 0., -1.), 3., 0., v(0., 0., 0.), AIR_A);
        let c_block = apply_air(&blocked, &s, v(0., 2., 0.), v(0., 0., -1.), 3., 0., v(0., 0., 0.), AIR_A);
        assert!(c_block.0 < c_clear.0 * 0.5, "clear={c_clear:?} blocked={c_block:?}");
    }

    struct PlaneWorld {
        y: f32,
    }
    impl World for PlaneWorld {
        fn map(&self, p: V) -> (f32, u8) {
            ((p.1 - self.y).abs(), 1)
        }
        fn mat(&self, _p: V, _n: V, _m: u8) -> Mat {
            Mat { a: v(0., 0., 0.), ro: 0.5, sp: 0., e: v(0., 0., 0.), refl: 0. }
        }
    }

    #[test]
    fn soft_air_vis_clear() {
        let w = EmptyWorld;
        let vis = soft_air_vis(&w, v(0., 0., 0.), v(0., 0., -2.));
        assert_eq!(vis, 1., "clear ray must return 1.0, got {vis}");
    }

    #[test]
    fn soft_air_vis_occluded() {
        let w = WallWorld { z: -1. };
        let vis = soft_air_vis(&w, v(0., 0., 0.), v(0., 0., -2.));
        assert_eq!(vis, 0., "occluded ray must return 0.0, got {vis}");
    }

    #[test]
    fn soft_air_vis_grazing() {
        let w = PlaneWorld { y: 0.03 };
        let vis = soft_air_vis(&w, v(0., 0., 0.), v(0., 0., -2.));
        assert!(vis > 0. && vis < 1., "grazing ray must return intermediate visibility, got {vis}");
    }

    #[test]
    fn look_and_title_untouched() {
        for f in 9000..=9007 {
            assert_eq!(air_profile(f), None, "look frame {f} must have no air profile");
        }
        assert_eq!(air_profile(2242), None, "title shot 53 must have no air profile");
        assert_eq!(air_profile(2279), None, "title shot 53 must have no air profile");
        assert_eq!(air_profile(1750), Some(AIR_F), "shot 42 must use profile F");
        assert_eq!(air_profile(230), Some(AIR_C), "other C shot must use profile C");
    }
}
