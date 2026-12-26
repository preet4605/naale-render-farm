//! Cannon exterior
use crate::antman::*;
use crate::engine::*;
use crate::m::*;
use crate::shots::Ctx;

const SAND: u8 = 1;
const STEEL: u8 = 2;
const BAND: u8 = 3;
const EMERALD: u8 = 4;
const PI: f32 = std::f32::consts::PI;
const TAU: f32 = std::f32::consts::TAU;

fn fire_col(k: f32) -> V {
    mixv(v(0.9, 0.10, 0.01), mixv(v(3.0, 1.0, 0.18), v(7.0, 6.2, 5.2), ss(0.45, 0.85, k)), ss(0.08, 0.45, k))
}
/// Adds light of a volume between ray distances a and b. den(p) returns 0..1.
fn volume(o: V, d: V, a: f32, b: f32, n: i32, gain: f32, den: impl Fn(V) -> f32) -> V {
    if b <= a {
        return v(0., 0., 0.);
    }
    let st = (b - a) / n as f32;
    let mut out = v(0., 0., 0.);
    let mut tr = 1.0f32;
    let j = hash((d.0 * 9e4) as i32, (d.1 * 9e4) as i32, (d.2 * 9e4) as i32);
    for i in 0..n {
        let k = den(o + d * (a + st * (i as f32 + j)));
        if k <= 0.003 {
            continue;
        }
        let ab = 1. - (-k * st * gain).exp();
        out += fire_col(k) * (tr * ab);
        tr *= 1. - ab;
        if tr < 0.03 {
            break;
        }
    }
    out
}

#[inline(always)]
fn cz(p: V, r: f32, h: f32) -> f32 {
    let dr = (p.0 * p.0 + p.1 * p.1).sqrt() - r;
    let dz = p.2.abs() - h;
    dr.max(dz).min(0.) + (dr.max(0.).powi(2) + dz.max(0.).powi(2)).sqrt()
}

fn sphere_ray(o: V, d: V, c: V, r: f32) -> (f32, f32) {
    let oc = o - c;
    let b = oc.dot(d);
    let q = oc.dot(oc) - r * r;
    let h = b * b - q;
    if h < 0. {
        (1e9, -1e9)
    } else {
        (-b - h.sqrt(), -b + h.sqrt())
    }
}

fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

fn shake(ft: f32, seed: f32, amp: f32) -> V {
    v(noise(v(ft * 9., seed, 1.)) - 0.5, noise(v(ft * 9., seed, 2.)) - 0.5, noise(v(ft * 9., seed, 3.)) - 0.5) * amp
}

fn light(p: V, c: V, soft: f32, fog: f32) -> Light {
    Light { p, c, dir: v(0., 0., 1.), ci: -2., co: -2., soft, fog, skip: 0.05 }
}

fn sparks(t: f32, u: f32) -> Vec<Part> {
    let mut out = Vec::with_capacity(120);
    let fade = 1. - ss(0.55, 1.3, t);
    for i in 0..120 {
        let h1 = hash(i, 1, 7);
        let h2 = hash(i, 2, 9);
        let h3 = hash(i, 3, 11);
        let ang = h1 * TAU;
        let el = (h2 - 0.30) * 1.15;
        let dir = v(ang.cos() * el.cos(), el.sin(), ang.sin() * el.cos());
        let sp = 3.0 + 9.0 * h3;
        let p = v(0., 1.6, -1.4) + dir * (sp * t) + v(0., -4.9 * t * t, 0.);
        let c = mixv(v(3.6, 1.15, 0.30), v(1.1, 0.32, 0.06), h2) * fade;
        out.push(Part { p, r: 0.008 + 0.012 * h1, c });
    }
    let _ = u;
    out
}

struct Set {
    shot: i32,
    split: f32,
    man: Option<Man>,
    man_o: V,
    man_s: f32,
    fire: bool,
    blast: bool,
    fire_t: f32,
    fire_fz: f32,
    u: f32,
    t: f32,
    glow_in: V,
    smoke: bool,
    smoke_t: f32,
    ring_r: f32,
    ring_w: f32,
    ring_b: f32,
    spark_p: V,
    spark_glow: f32,
}

impl Set {
    fn fire_den(&self, p: V) -> f32 {
        if self.blast {
            if p.2 < -4.05 || p.2 > 0.3 {
                return 0.;
            }
            let rr = (p.0 * p.0 + (p.1 - 1.60) * (p.1 - 1.60)).sqrt();
            if rr > 0.62 {
                return 0.;
            }
            let edge = ss(0.62, 0.22, rr);
            let n = fbm(v(p.0 * 2.1, p.1 * 2.1, p.2 * 1.6 - self.fire_t * 9.0), 3);
            return sat((n - 0.20) * 2.2) * edge * (1. - 0.45 * self.u);
        }
        let z = p.2;
        if z < -4.05 || z > 3.6 {
            return 0.;
        }
        let rad = if z > 0. { 0.44 + 0.38 * z } else { 0.44 };
        let rr = (p.0 * p.0 + (p.1 - 1.60) * (p.1 - 1.60)).sqrt();
        if rr > rad {
            return 0.;
        }
        let front = ss(self.fire_fz + 0.35, self.fire_fz - 0.35, z);
        if front <= 0.001 {
            return 0.;
        }
        let edge = ss(rad, rad * 0.30, rr);
        let n = fbm(v(p.0 * 1.6, p.1 * 1.6, z * 1.15 - self.fire_t * 6.0), 3);
        sat((n - 0.28) * 1.95) * front * edge
    }

    fn smoke_vol(&self, o: V, d: V, te: f32) -> V {
        let (a0, b0) = sphere_ray(o, d, v(0., 1.6, -1.8), 3.3);
        let a = a0.max(0.);
        let b = b0.min(te);
        if b <= a {
            return v(0., 0., 0.);
        }
        let n = 14;
        let st = (b - a) / n as f32;
        let j = hash((d.0 * 9e4) as i32, (d.1 * 9e4) as i32, (d.2 * 9e4) as i32);
        let gap = 0.10 + 1.15 * ss(0., 1.4, self.smoke_t);
        let mut out = v(0., 0., 0.);
        let mut tr = 1.0f32;
        for i in 0..n {
            let p = o + d * (a + st * (i as f32 + j));
            if p.2 < -4.0 || p.2 > 1.3 {
                continue;
            }
            let rr = (p.0 * p.0 + (p.1 - 1.60) * (p.1 - 1.60)).sqrt();
            let k = sat((fbm(p * 1.1 + v(0., 0., -self.smoke_t * 0.5), 3) - 0.40) * 2.0)
                * ss(gap * 0.55, gap, rr) * ss(1.35, 0.75, rr);
            if k <= 0.003 {
                continue;
            }
            let ab = 1. - (-k * st * 1.3).exp();
            out += v(0.10, 0.10, 0.11) * (tr * ab);
            tr *= 1. - ab;
            if tr < 0.03 {
                break;
            }
        }
        out
    }
}

impl World for Set {
    fn map(&self, p: V) -> (f32, u8) {
        let r = (p.0 * p.0 + p.2 * p.2).sqrt();
        let dune = if r > 5. {
            0.22 * (p.0 * 0.35 + 1.).sin() * (p.2 * 0.28).sin() * ss(5., 7.5, r)
        } else {
            0.
        };
        let mut best = (p.1 - dune, SAND);

        let cb = (p - v(0., 1.5, -2.0)).len() - 2.6;
        if cb < best.0 {
            let rz = (p.0 * p.0 + (p.1 - 1.60) * (p.1 - 1.60)).sqrt();
            // Rear intact section -4.0..-3.2, closed at -3.9, band at -3.7
            if p.2 < -2.9 {
                let qr = p - v(0., 1.60, -3.6);
                let rear = smax(cz(qr, 0.62, 0.4), -cz(qr, 0.44, 0.42), 0.01);
                let back = cz(p - v(0., 1.60, -3.95), 0.62, 0.05);
                let mut d = rear.min(back);
                if (p.2 + 3.7).abs() < 0.25 {
                    let b = smax(cz(p - v(0., 1.60, -3.7), 0.70, 0.09), 0.58 - rz, 0.008);
                    if b < d {
                        d = b;
                        if d < best.0 { best = (d, BAND); }
                    }
                }
                if d < best.0 { best = (d, STEEL); }
            }
            // Three petals from z=-3.2 forward
            let ang = 16.0f32.to_radians() * self.split;
            let hinge = v(0., 1.60, -3.2);
            for k in 0..3 {
                let tc = 5.0 * PI / 6.0 + k as f32 * TAU / 3.0;
                let ax = v(-tc.sin(), tc.cos(), 0.);
                let q = (p - hinge).rot(ax, -ang) + hinge;
                let qa = q - v(0., 1.60, -2.0);
                let qrz = (qa.0 * qa.0 + qa.1 * qa.1).sqrt();
                let shell = smax(cz(qa, 0.62, 2.0), -cz(qa, 0.44, 2.02), 0.01);
                let along = qa.0 * tc.cos() + qa.1 * tc.sin();
                let across = qa.1 * tc.cos() - qa.0 * tc.sin();
                let dsec = 0.5 * across.abs() - 0.8660254 * along;
                let mut d = smax(smax(shell, dsec, 0.004), -3.2 - q.2, 0.01);
                let mut m = STEEL;
                for &zb in &[-0.15f32, -1.0, -1.9, -2.8] {
                    let b = smax(cz(q - v(0., 1.60, zb), 0.70, 0.09), 0.58 - qrz, 0.008).max(dsec);
                    if b < d {
                        d = b;
                        m = BAND;
                    }
                }
                for &zr in &[-0.55f32, -2.35] {
                    let rg = (((qrz - 0.635).powi(2) + (q.2 - zr).powi(2)).sqrt() - 0.020).max(dsec);
                    if rg < d {
                        d = rg;
                        m = EMERALD;
                    }
                }
                d *= 0.8;
                if d < best.0 {
                    best = (d, m);
                }
            }
            // A-shaped legs, crossbars and base ring
            for &zl in &[-1.0f32, -3.0] {
                for s in [-1.0f32, 1.0] {
                    let d = cap_d(p, &cap_new(v(s * 0.66, 1.55, zl), v(s * 0.95, 0.06, zl), 0.072, 0.082));
                    if d < best.0 { best = (d, STEEL); }
                }
                let d = cap_d(p, &cap_new(v(-0.80, 0.68, zl), v(0.80, 0.68, zl), 0.045, 0.045));
                if d < best.0 { best = (d, STEEL); }
            }
            let br = (((p.0 * p.0 + (p.2 + 2.0).powi(2)).sqrt() - 1.85).powi(2) + (p.1 - 0.06).powi(2)).sqrt() - 0.055;
            if br < best.0 { best = (br, STEEL); }
        }

        if let Some(m) = &self.man {
            let q = (p - self.man_o) * (1.0 / self.man_s);
            let md = m.map(q);
            let d = (md.0 * self.man_s, md.1);
            if d.0 < best.0 {
                best = d;
            }
        }
        best
    }

    fn mat(&self, p: V, n: V, m: u8) -> Mat {
        if m >= 100 {
            if let Some(man) = &self.man {
                let q = (p - self.man_o) * (1.0 / self.man_s);
                return man.mat(q, n, m);
            }
        }
        if m == SAND {
            let mut e = v(0., 0., 0.);
            if self.ring_b > 0. {
                let rr = (p.0 * p.0 + (p.2 + 1.8).powi(2)).sqrt();
                let k = ss(self.ring_w * 1.7, self.ring_w * 0.15, (rr - self.ring_r).abs()) * self.ring_b * 0.8;
                e += v(1., 0.98, 0.90) * k;
            }
            return Mat { a: v(0.16, 0.10, 0.06), ro: 0.9, sp: 0.02, e, refl: 0. };
        }
        if m == EMERALD {
            return Mat { a: v(0., 0.10, 0.04), ro: 0.3, sp: 0.2, e: v(0., 1.1, 0.35), refl: 0. };
        }
        let mut e = v(0., 0., 0.);
        if m == STEEL {
            let q = p - v(0., 1.60, 0.);
            let rz = (q.0 * q.0 + q.1 * q.1).sqrt();
            let inner = ss(0.50, 0.45, rz);
            if inner > 0. && (self.glow_in.0 + self.glow_in.1 + self.glow_in.2) > 0. {
                let a = q.1.atan2(q.0);
                let mut dm: f32 = 10.;
                for k in 0..3 {
                    let seam = PI / 2. + k as f32 * TAU / 3.0;
                    dm = dm.min(wrap(a - seam).abs());
                }
                let near = ss(0.78, 0.0, dm);
                e += self.glow_in * inner * (0.22 + 1.5 * near) * (-self.t * 0.9).exp();
            }
            if self.spark_glow > 0. {
                e += v(2.2, 0.11, 0.06) * (-((p - self.spark_p).len()) * 5.5).exp() * self.spark_glow;
            }
        }
        if m == BAND {
            Mat { a: v(0.045, 0.050, 0.060), ro: 0.30, sp: 0.40, e, refl: 0. }
        } else {
            Mat { a: v(0.05, 0.055, 0.065), ro: 0.35, sp: 0.35, e, refl: 0. }
        }
    }

    fn bump(&self, p: V, m: u8) -> f32 {
        if m >= 100 {
            if let Some(man) = &self.man {
                let q = (p - self.man_o) * (1.0 / self.man_s);
                return man.bump(q, m);
            }
            return 0.;
        }
        if m == SAND {
            return 0.003 * (p.0 * 7. + 0.6 * (p.2 * 2.3).sin()).sin() * (p.2 * 1.3).sin();
        }
        if m == STEEL || m == BAND {
            let g = (p.2 * 2.0).rem_euclid(1.0);
            let gd = g.min(1. - g);
            return -0.0025 * ss(0.035, 0.0, gd) + 0.00025 * noise(p * 90.);
        }
        0.
    }

    fn sky(&self, d: V) -> V {
        let h = sat(d.1);
        let mut c = mixv(v(0.006, 0.012, 0.035), v(0.001, 0.003, 0.012), h);
        let s = d * 190.;
        let f = v(s.0.floor(), s.1.floor(), s.2.floor());
        let i = (f.0 as i32, f.1 as i32, f.2 as i32);
        let u = s - f;
        let hh = hash(i.0, i.1, i.2);
        if hh > 0.992 {
            let ctr = v(hash(i.0 + 7, i.1, i.2), hash(i.0, i.1 + 7, i.2), hash(i.0, i.1, i.2 + 7)) * 0.6 + v(0.2, 0.2, 0.2);
            let dd = (u - ctr).len();
            c += v(0.55, 0.65, 0.9) * ss(0.16, 0.02, dd) * ((hh - 0.992) / 0.008) * (0.4 + 0.6 * h);
        }
        c
    }

    fn glow(&self, o: V, d: V, te: f32) -> V {
        let mut out = v(0., 0., 0.);
        if self.fire {
            let (a0, b0) = sphere_ray(o, d, v(0., 1.6, -0.3), if self.blast { 3.5 } else { 4.6 });
            let a = a0.max(0.);
            let b = b0.min(te);
            if b > a {
                let n = if self.blast { 18 } else { 16 };
                out += volume(o, d, a, b, n, if self.blast { 2.9 } else { 1.9 }, |p| self.fire_den(p));
            }
        }
        if self.smoke {
            out += self.smoke_vol(o, d, te);
        }
        if self.spark_glow > 0. {
            let tc = (self.spark_p - o).dot(d);
            if tc > 0.02 && tc < te {
                let b = (o + d * tc - self.spark_p).len();
                out += v(1.8, 0.08, 0.05) * (-b * 14.).exp() * 0.45 * self.spark_glow;
            }
        }
        out
    }
}

/// Builds the Set and View for shots 1, 2, 3, 34, 35 at a given local time.
fn make_state(shot: i32, t: f32, u: f32, frame: i32) -> (Set, View) {
    let ft = frame as f32 / 24.;
    let mut s = Set {
        shot,
        split: 0.,
        man: None,
        man_o: v(0., 1.16, -0.60),
        man_s: 0.42,
        fire: false,
        blast: false,
        fire_t: t,
        fire_fz: -3.,
        u,
        t,
        glow_in: v(0., 0., 0.),
        smoke: false,
        smoke_t: 0.,
        ring_r: 0.,
        ring_w: 0.,
        ring_b: 0.,
        spark_p: v(0., 1.19, -1.6),
        spark_glow: 0.,
    };
    let mut view = View { frame, ..View::default() };
    view.amb = v(0.012, 0.016, 0.028);
    view.tmax = 32.;

    match shot {
        1 => {
            s.split = 0.;
            s.fire = true;
            s.fire_t = t;
            s.fire_fz = if t < 0.75 {
                mix(-1.12, -0.91, sat(t / 0.75))
            } else {
                mix(-0.91, 3.2, sat((t - 0.75) / 0.45).powf(1.2))
            };
            let mut pose = stand(v(0., 0., 0.), v(0., 0., 1.));
            for i in 0..2 {
                let sg = if i == 0 { 1. } else { -1. };
                pose.hands[i].pos = pose.hands[i].pos + pose.side * (sg * 0.10) + v(0., 0.02, 0.);
            }
            let mut man = Man::new(&pose);
            man.lens = 0.8;
            man.vial = 0.8;
            s.man = Some(man);
            s.glow_in = v(0.9, 0.32, 0.08);
            let k = ss(0., 1.25, t);
            view.cam = mixv(v(0.25, 1.25, 3.0), v(0.20, 1.30, 2.5), k) + shake(ft, 1.7, 0.015);
            view.tgt = v(0., 1.66, -0.60);
            view.fov = 42.;
            let fl = 0.88 + 0.24 * noise(v(t * 14., 3., 1.));
            view.lights = vec![
                light(v(0., 1.6, -0.95), v(1.0, 0.78, 0.55) * (12. * fl), 8., 0.0025),
                light(v(-3., 3.2, -5.), v(0.25, 0.38, 0.75) * 1.4, 6., 0.),
            ];
        }
        2 | 34 => {
            s.split = eout(0., 0.5, t);
            s.fire = true;
            s.blast = true;
            s.fire_t = t;
            s.glow_in = v(1.5, 0.55, 0.12);
            s.ring_r = 1. + 16. * u;
            s.ring_w = 0.15 + 0.5 * u;
            s.ring_b = 4.5 * (1. - u).powf(1.4);
            let tgt = v(0., 1.75, -1.7);
            let base = v(6.4, 2.1, 4.6);
            let mut cam = base + (base - tgt).norm() * (0.4 * eout(0., 0.25, t))
                + shake(ft, 3.1, 0.06 * (1. - ss(0., 1.0, t)));
            if shot == 34 {
                cam = tgt + (cam - tgt) * 0.9;
            }
            view.cam = cam;
            view.tgt = tgt;
            view.fov = 50.;
            let fl = 0.90 + 0.20 * noise(v(t * 13., 7., 2.));
            view.lights = vec![
                light(v(0., 1.6, -1.5), v(1.0, 0.86, 0.65) * (35. * (1. - 0.35 * u) * fl), 8., 0.002),
                light(v(4., 3.5, -6.), v(0.30, 0.45, 0.85) * 2.0, 6., 0.),
            ];
            view.parts = sparks(t, u);
        }
        3 | 35 => {
            s.split = 1.;
            s.smoke = true;
            s.smoke_t = t;
            s.glow_in = v(1.6, 0.45, 0.08);
            let tgt3 = v(0., 1.60, -2.2);
            if shot == 3 {
                let k = ss(0., 1.42, t);
                view.cam = mixv(v(0.15, 1.78, 2.7), v(0.15, 1.78, 1.7), k) + shake(ft, 5.3, 0.012);
                view.tgt = tgt3;
                view.fov = 40.;
            } else {
                let z05 = mix(2.7, 1.7, ss(0., 1.42, 0.5));
                let z = if t < 0.5 {
                    mix(2.7, 1.7, ss(0., 1.42, t))
                } else {
                    mix(z05, -0.5, ss(0.5, 1.79, t))
                };
                view.cam = v(0.15, 1.78, z) + shake(ft, 5.3, 0.012);
                view.tgt = mixv(tgt3, v(0., 0.95, -1.6), ss(0.35, 1.15, t));
                view.fov = 40.;
                let sink = ss(0.65, 1.0, u);
                s.spark_p = v(0., 1.19 - 0.32 * sink, -1.6);
                s.spark_glow = 1. - 0.35 * sink;
                view.parts.push(Part { p: s.spark_p, r: 0.012, c: v(6., 0.4, 0.3) });
            }
            view.lights = vec![
                light(v(0., 1.6, -1.8), v(1.0, 0.32, 0.06) * (3.0 * (1. - 0.55 * u)), 8., 0.0008),
                light(v(-3., 3., 5.), v(0.25, 0.40, 0.80) * 1.2, 6., 0.),
            ];
            if shot == 35 {
                view.lights.push(Light { p: s.spark_p, c: v(1.8, 0.10, 0.07), dir: v(0., 0., 1.), ci: -2., co: -2., soft: 10., fog: 0., skip: 0.02 });
            }
        }
        _ => unreachable!(),
    }
    (s, view)
}

pub fn render(c: &Ctx) -> Vec<u8> {
    if c.shot == 6 {
        let fl = (c.f - 178).max(0);
        let narrow = 8. * (fl as f32 / 13.);
        let (set, mut view) = if fl < 8 {
            let k = fl as f32 / 7.;
            let tr = 1.25 * (1. - k);
            make_state(2, tr, tr / 1.29, c.f)
        } else {
            let k = (fl - 8) as f32 / 5.;
            let tr = 1.20 * (1. - k);
            make_state(1, tr, tr / 1.25, c.f)
        };
        view.fov -= narrow;
        return frame(&set, &view, c.w, c.h);
    }
    let (set, view) = make_state(c.shot, c.t, c.u, c.f);
    frame(&set, &view, c.w, c.h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shot1_fire_front_timing() {
        let (mid, _) = make_state(1, 0.625, 0.5, 15);
        assert!(mid.fire_fz < -0.85, "expected fire_fz < -0.85 at t=0.625, got {}", mid.fire_fz);
        let (end, _) = make_state(1, 1.2, 0.96, 29);
        assert!(end.fire_fz > 3.0, "expected fire_fz > 3.0 at t=1.2, got {}", end.fire_fz);
    }

    #[test]
    fn split_barrel_centerline_clear() {
        let (set, _) = make_state(3, 0.5, 12.0 / 34.0, 74);
        for &z in &[-2.8f32, -2.35, -1.9, -1.0, -0.55, -0.15] {
            let (d, _) = set.map(v(0., 1.60, z));
            assert!(d > 0.1, "expected centerline clear (>0.1) at z={z}, got {d}");
        }
    }
}
