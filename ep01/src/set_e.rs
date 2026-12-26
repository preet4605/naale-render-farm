//! Subatomic fall
use crate::engine::*;
use crate::m::*;
use crate::shots::Ctx;

const STEEL: u8 = 1;
const PI: f32 = std::f32::consts::PI;
const TAU: f32 = std::f32::consts::TAU;

fn shake(ft: f32, seed: f32, amp: f32) -> V {
    v(noise(v(ft * 9., seed, 1.)) - 0.5, noise(v(ft * 9., seed, 2.)) - 0.5, noise(v(ft * 9., seed, 3.)) - 0.5) * amp
}

fn light(p: V, c: V, soft: f32, fog: f32) -> Light {
    Light { p, c, dir: v(0., 0., 1.), ci: -2., co: -2., soft, fog, skip: 0.03 }
}

/// Hero red spark, soft halo and ten fading trail parts above it.
fn hero_spark(y: f32, t: f32) -> Vec<Part> {
    let mut ps = Vec::with_capacity(12);
    ps.push(Part { p: v(0., y, 0.), r: 0.085, c: v(0.55, 0.025, 0.020) });
    for i in 1..=10 {
        let k = i as f32 / 10.;
        let w = 0.02 * ss(0., 1., t);
        ps.push(Part {
            p: v(w * (i as f32 * 1.7 + t * 4.).sin(), y + k * 0.62, w * (i as f32 * 2.3 + t * 3.).cos()),
            r: 0.017 * (1. - 0.6 * k),
            c: v(3.2, 0.16, 0.11) * (1. - k).powi(2),
        });
    }
    ps.push(Part { p: v(0., y, 0.), r: 0.020, c: v(7.0, 0.5, 0.35) });
    ps
}

/// Closest distance between ray and a line through a with unit direction l,
/// plus the ray distance and the signed distance along l.
fn ray_line3(o: V, d: V, a: V, l: V) -> (f32, f32, f32) {
    let w = o - a;
    let b = d.dot(l);
    let dd = d.dot(w);
    let e = l.dot(w);
    let q = (1. - b * b).max(1e-5);
    let t = (b * e - dd) / q;
    let s = e + b * t;
    ((o + d * t - (a + l * s)).len(), t, s)
}

#[derive(Clone, Copy)]
struct Atom {
    p: V,
    r: f32,
}

#[derive(Clone, Copy)]
struct Thread {
    x: f32,
    z: f32,
    wob: f32,
    dir: V,
    phase: f32,
    col: V,
    rad: f32,
}

/// (cos, sin, r0, r1, brightness) for each radial streak of shot 33.
#[derive(Clone, Copy)]
struct Streak {
    cs: f32,
    sn: f32,
    r0: f32,
    r1: f32,
    b: f32,
}

struct Set {
    shot: i32,
    y0: f32,
    t: f32,
    ft: f32,
    sky: V,
    atoms: Vec<Atom>,
    threads: Vec<Thread>,
    streaks: Vec<Streak>,
    ring1: (f32, f32, f32),
    ring2: (f32, f32, f32),
}

impl Set {
    fn new(shot: i32, c: &Ctx) -> Self {
        let ft = c.f as f32 / 24.;
        let y0 = -9.0 * ft;
        let t = c.t;
        let mut atoms = vec![];
        let mut threads = vec![];
        let mut streaks = vec![];
        let mut ring1 = (0., 0., 0.);
        let mut ring2 = (0., 0., 0.);
        let sky = match shot {
            32 | 33 => {
                if shot == 33 {
                    let tr = t - 0.125;
                    if tr > 0. {
                        let g = if tr < 0.425 { ss(0., 0.425, tr) } else { 1. + (tr - 0.425) * 1.8 };
                        let b1 = ss(0.125, 0.22, t) * (1. - ss(0.55, 1.30, t));
                        ring1 = (0.64 * g, 0.022 + 0.045 * g, b1);
                    }
                    let tr2 = tr - 0.15;
                    if tr2 > 0. {
                        let g2 = if tr2 < 0.425 { ss(0., 0.425, tr2) } else { 1. + (tr2 - 0.425) * 1.8 };
                        let b2 = ss(0.275, 0.36, t) * (1. - ss(0.70, 1.32, t));
                        ring2 = (0.55 * g2, 0.010 + 0.018 * g2, b2);
                    }
                    let grow = eout(0.125, 1.0, t);
                    for i in 0..90 {
                        let ph = hash(i, 1, 19) * TAU;
                        let sp = 0.35 + 1.1 * hash(i, 2, 23);
                        let b = ss(0.125, 0.25, t) * (1. - ss(0.75, 1.35, t)) * (0.7 + 0.6 * hash(i, 3, 29));
                        streaks.push(Streak {
                            cs: ph.cos(),
                            sn: ph.sin(),
                            r0: sp * grow * 0.35,
                            r1: sp * grow + 0.14,
                            b,
                        });
                    }
                    v(0.030, 0.008, 0.062) * ss(0.50, 1.38, t)
                } else {
                    v(0., 0., 0.)
                }
            }
            36 => v(0.002, 0.004, 0.012),
            37 => v(0.020, 0.015, 0.055),
            _ => v(0.008, 0.006, 0.024),
        };
        if shot == 37 {
            let ys = -9.0 * (1526.0 / 24.0);
            for i in 0..16 {
                let a = hash(i, 11, 3) * TAU;
                let rad = 2.0 + 5.0 * hash(i, 5, 7);
                atoms.push(Atom {
                    p: v(a.cos() * rad, ys + 11.0 - i as f32 * 2.1 + (hash(i, 9, 1) - 0.5), a.sin() * rad),
                    r: 0.8 + 0.5 * hash(i, 13, 2),
                });
            }
        }
        if shot == 38 {
            for i in 0..170 {
                let a = hash(i, 1, 31) * TAU;
                let rad = 0.7 + 7.3 * hash(i, 2, 37);
                let col = if hash(i, 4, 43) > 0.5 { v(1.30, 0.85, 0.35) } else { v(0.55, 0.85, 1.35) };
                let phase = hash(i, 3, 41) * TAU;
                let ph = (y0 + 0.9) * 3. + ft * 20. + phase;
                let slope = 0.09 * ph.cos();
                let inv = 1. / (1. + slope * slope).sqrt();
                threads.push(Thread {
                    x: a.cos() * rad,
                    z: a.sin() * rad,
                    wob: 0.03 * ph.sin(),
                    dir: v(slope * inv, inv, 0.),
                    phase,
                    col,
                    rad,
                });
            }
        }
        Set { shot, y0, t, ft, sky, atoms, threads, streaks, ring1, ring2 }
    }
}

impl World for Set {
    fn map(&self, p: V) -> (f32, u8) {
        if self.shot != 36 {
            return (1e9, STEEL);
        }
        let cell = 2.6;
        let ix = (p.0 / cell).round() as i32;
        let iy = (p.1 / cell).round() as i32;
        let iz = (p.2 / cell).round() as i32;
        let cx = ix as f32 * cell;
        let cz = iz as f32 * cell;
        let rad = (cx * cx + cz * cz).sqrt();
        // Free shaft of radius 1.5 m round the falling line
        if rad < 2.0 {
            return ((1.50 - rad).max(0.1) * 0.7, STEEL);
        }
        let h1 = hash(ix, iy, iz);
        let h2 = hash(ix + 31, iy, iz + 7);
        let h3 = hash(ix, iy + 17, iz + 3);
        let tilt = 12.0f32.to_radians() * h1;
        let phi = h2 * TAU;
        let ax = v(phi.cos(), 0., phi.sin());
        let c = v(cx, iy as f32 * cell, cz);
        let q = (p - c).rot(ax, -tilt);
        let sz = 0.85 + 0.08 * h3;
        (rbx(q, v(sz, sz, sz), 0.09) * 0.75, STEEL)
    }

    fn mat(&self, _p: V, _n: V, _m: u8) -> Mat {
        Mat { a: v(0.055, 0.065, 0.085), ro: 0.34, sp: 0.40, e: v(0., 0., 0.), refl: 0.05 }
    }

    fn sky(&self, d: V) -> V {
        if self.shot == 37 {
            return mixv(self.sky * 1.25, self.sky * 0.55, sat(d.1 * 0.5 + 0.5));
        }
        self.sky
    }

    fn glow(&self, o: V, d: V, te: f32) -> V {
        let mut out = v(0., 0., 0.);
        match self.shot {
            33 => {
                let ax = d.0 / (-d.2).max(1e-4);
                let ay = d.1 / (-d.2).max(1e-4);
                let rr = (ax * ax + ay * ay).sqrt();
                let ang = rr.atan();
                if self.ring1.2 > 0.001 {
                    let dd = (ang - self.ring1.0).abs();
                    let w = self.ring1.1;
                    let core = (-(dd / (w * 0.32)).powi(2)).exp();
                    let soft = (-(dd / w).powi(2)).exp();
                    out += (v(3.6, 1.05, 0.85) * core + v(1.9, 0.12, 0.08) * soft) * self.ring1.2;
                }
                if self.ring2.2 > 0.001 {
                    let dd = (ang - self.ring2.0).abs();
                    let w = self.ring2.1;
                    out += v(1.6, 0.06, 0.05) * (-(dd / w).powi(2)).exp() * self.ring2.2;
                }
                if rr > 0.02 {
                    for s in &self.streaks {
                        if s.b <= 0.001 || rr > s.r1 + 0.04 || rr < s.r0 - 0.04 {
                            continue;
                        }
                        let trans = (ax * (-s.sn) + ay * s.cs).abs();
                        if trans > 0.03 {
                            continue;
                        }
                        let along = ax * s.cs + ay * s.sn;
                        if along < s.r0 - 0.03 || along > s.r1 + 0.03 {
                            continue;
                        }
                        let k = (-(trans / 0.005).powi(2)).exp()
                            * ss(s.r0 - 0.03, s.r0 + 0.02, rr) * ss(s.r1 + 0.03, s.r1 - 0.02, rr);
                        out += v(2.6, 0.25, 0.18) * (k * s.b);
                    }
                }
            }
            37 => {
                for a in &self.atoms {
                    let tc = (a.p - o).dot(d);
                    if tc <= 0.05 || tc >= te {
                        continue;
                    }
                    let b = (o + d * tc - a.p).len();
                    let rim = (-((b - a.r).abs()) * 14.).exp();
                    let fill = (-((b / a.r) * (b / a.r)) * 1.4).exp() * 0.10;
                    out += v(0.35, 0.62, 1.25) * rim * 1.1 + v(0.10, 0.16, 0.35) * fill;
                }
            }
            38 => {
                let yref = o.1;
                for t in &self.threads {
                    let a = v(t.x + t.wob, yref, t.z);
                    let (dist, tc, sl) = ray_line3(o, d, a, t.dir);
                    if tc <= 0.05 || tc >= te || dist > 0.12 {
                        continue;
                    }
                    let w = 0.006 + 0.004 * t.rad;
                    let line = (-(dist / w).powi(2)).exp();
                    if line < 0.002 {
                        continue;
                    }
                    let fade = 1. / (1. + 0.08 * tc * tc) * (0.45 + 0.55 * (-t.rad * 0.22).exp()) * ss(0.15, 1.2, tc);
                    let dy = ((sl - (self.ft * 7.0 + t.phase * 0.5)).rem_euclid(3.0) - 1.5).abs();
                    let bead = (-dy * dy * 24.).exp() * 1.6;
                    out += (t.col * line + v(2.2, 2.0, 1.7) * (bead * line)) * fade * 0.65;
                }
            }
            _ => {}
        }
        out
    }
}

pub fn render(c: &Ctx) -> Vec<u8> {
    let set = Set::new(c.shot, c);
    let ft = c.f as f32 / 24.;
    let y0 = set.y0;
    let mut view = View { frame: c.f, ..View::default() };
    view.amb = v(0.010, 0.014, 0.026);
    view.tmax = 28.;
    view.exposure = 1.;

    match c.shot {
        32 => {
            view.exposure = 0.;
            view.amb = v(0., 0., 0.);
            view.cam = v(0., 0., 0.);
            view.tgt = v(0., 0., -1.);
            let mut out = frame(&set, &view, c.w, c.h);
            // Pure black, no grain: one steady red point, .5% of the height, exactly centred.
            out.fill(0);
            let cx = c.w as f32 * 0.5 - 0.5;
            let cy = c.h as f32 * 0.5 - 0.5;
            let rad = (c.h as f32 * 0.0025).max(1.0);
            let re = (rad * 2.2).ceil() as i32;
            for y in (cy as i32 - re).max(0)..(cy as i32 + re + 1).min(c.h as i32) {
                for x in (cx as i32 - re).max(0)..(cx as i32 + re + 1).min(c.w as i32) {
                    let dd = (((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt() / rad);
                    let k = (-dd * dd * 2.2).exp();
                    if k > 0.01 {
                        let i = (y as usize * c.w + x as usize) * 3;
                        out[i] = (255. * k).min(255.) as u8;
                        out[i + 1] = (55. * k).min(255.) as u8;
                        out[i + 2] = (40. * k).min(255.) as u8;
                    }
                }
            }
            return out;
        }
        33 => {
            view.cam = v(0., 0., 0.);
            view.tgt = v(0., 0., -1.);
            view.fov = 50.;
            if c.f - 1358 < 3 {
                let k = 1. - (c.f - 1358) as f32 / 3.;
                view.parts.push(Part { p: v(0., 0., -2.), r: 0.00465 * k, c: v(7., 0.5, 0.35) });
            }
        }
        36 => {
            // 1.8 m behind the spark along the open diagonal channel between blocks
            view.cam = v(-1.27 + 0.03 * (c.t * 1.7).sin(), y0 + 2.6, -1.27);
            view.tgt = v(0., y0 - 1.2, 0.2);
            view.fov = 62.;
            view.lights = vec![
                light(v(0., y0 + 5.0, 0.), v(0.38, 0.58, 1.0) * 20., 10., 0.0008),
                light(v(0., y0, 0.), v(8.0, 0.45, 0.28), 12., 0.0008),
            ];
            view.parts = hero_spark(y0, ft);
        }
        37 => {
            view.cam = v(0., y0 + 0.15, -3.0) + shake(ft, 7.1, 0.012);
            view.tgt = v(0., y0 - 0.30, 0.);
            view.roll = 20.0 * ss(0., 1.3, c.t);
            view.fov = 50.;
            for a in &set.atoms {
                view.parts.push(Part { p: a.p, r: 0.04, c: v(5.0, 4.2, 2.6) });
            }
            view.parts.extend(hero_spark(y0, ft));
        }
        _ => {
            view.cam = v(0., y0 + 0.9, -3.2) + shake(ft, 9.3, 0.010);
            view.tgt = v(0., y0 - 0.25, 0.);
            view.fov = 54.;
            view.parts = hero_spark(y0, ft);
        }
    }
    frame(&set, &view, c.w, c.h)
}
