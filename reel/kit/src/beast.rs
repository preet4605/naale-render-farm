//! Animals: four-legged ones from one plan, plus bird, snake and spider.
use crate::person::{Out, UP};
use reelcore::{m::*, scene::*};

pub const BEASTS: [&str; 11] = ["dog", "wolf", "cat", "cow", "horse", "goat", "rat", "deer", "bird", "snake", "spider"];
#[derive(Clone, Debug)]
pub struct Beast { pub kind: usize, pub size: f32, pub fur: u8, pub belly: u8, pub eye: u8, pub dark: u8 }
/// Measures at size 1, metres: shoulder height, body length, chest radius, leg radius, neck length, head radius, muzzle length,
/// muzzle radius, ear (length, 0 up .. 1 hanging), tail (length, radius, lift), horn.
struct Plan { h: f32, l: f32, r: f32, leg: f32, neck: f32, head: f32, mz: f32, mr: f32, ear: f32, flop: f32, tail: (f32, f32, f32), horn: f32, hoof: bool }
fn plan(k: usize) -> Plan {
    let p = |h, l, r, leg, neck, head, mz, mr, ear, flop, tail, horn, hoof| Plan { h, l, r, leg, neck, head, mz, mr, ear, flop, tail, horn, hoof };
    match BEASTS[k] {
        "wolf" => p(0.78, 0.72, 0.175, 0.034, 0.26, 0.105, 0.150, 0.046, 0.105, 0., (0.48, 0.050, -0.35), 0., false),
        "cat" => p(0.27, 0.30, 0.072, 0.0165, 0.08, 0.052, 0.022, 0.020, 0.045, 0., (0.30, 0.0135, 0.75), 0., false),
        "cow" => p(1.35, 1.35, 0.36, 0.062, 0.48, 0.150, 0.250, 0.092, 0.170, 0.75, (0.85, 0.018, -0.95), 0.24, true),
        "horse" => p(1.55, 1.35, 0.31, 0.052, 0.78, 0.130, 0.330, 0.078, 0.130, 0., (0.75, 0.060, -0.75), 0., true),
        "goat" => p(0.68, 0.66, 0.165, 0.026, 0.26, 0.078, 0.120, 0.040, 0.120, 0.85, (0.13, 0.026, 0.55), 0.20, true),
        "deer" => p(1.02, 0.90, 0.180, 0.026, 0.48, 0.084, 0.135, 0.038, 0.140, 0.25, (0.14, 0.030, 0.2), 0.42, true),
        "rat" => p(0.075, 0.15, 0.042, 0.0085, 0.02, 0.026, 0.034, 0.012, 0.024, 0., (0.20, 0.0042, -0.2), 0., false),
        _ => p(0.56, 0.54, 0.132, 0.027, 0.18, 0.090, 0.105, 0.041, 0.090, 0.8, (0.32, 0.024, 0.65), 0., false),
    }
}
/// What the animal is doing. `pose`: 0 stand, 1 sit, 2 lie, 3 head down, 4 head thrown back. `feet`: planted feet from the walk.
#[derive(Clone)]
pub struct Beat { pub o: V, pub f: V, pub t: f32, pub speed: f32, pub gait: f32, pub pose: [f32; 5], pub look: Option<V>, pub mouth: f32, pub feet: Option<[V; 4]>, pub trail: Vec<V>, pub life: Life }
/// Movement on top of the pose: head turn, dip and roll (radians), each ear's flick, tail swing and lift, crouch 0..1, height off the ground, lean forward in body lengths, gallop 0..1.
#[derive(Clone, Copy, Default)]
pub struct Life { pub yaw: f32, pub dip: f32, pub roll: f32, pub ear: [f32; 2], pub tail: f32, pub lift: f32, pub crouch: f32, pub hop: f32, pub lean: f32, pub gallop: f32, pub shake: f32, pub sink: f32 }
/// Where each foot rests: (forward, to the right) from the middle of the body.
pub fn rest(b: &Beast, i: usize) -> (f32, f32) { let p = plan(b.kind); let x = if i % 2 == 0 { 1. } else { -1. }; ((if i < 2 { p.l * 0.5 + 0.02 } else { -p.l * 0.5 - 0.05 }) * b.size, x * p.r * 0.60 * b.size) }
pub fn height(b: &Beast) -> f32 { match BEASTS[b.kind] { "bird" => 0.24 * b.size, "snake" => 0.12 * b.size, "spider" => 0.2 * b.size, _ => { let p = plan(b.kind); (p.h + p.neck * 0.6 + p.head) * b.size } } }
pub fn stride(b: &Beast, speed: f32) -> f32 { let p = plan(b.kind); let l = p.h * b.size; l * (1.0 + 0.55 * speed / (l * 2.2)).min(2.6) }

pub fn build(out: &mut Out, b: &Beast, q: &Beat) -> V {
    match BEASTS[b.kind] { "bird" => return bird(out, b, q), "snake" => return snake(out, b, q), "spider" => return spider(out, b, q), _ => {} }
    let p = plan(b.kind);
    let k = b.size;
    let f = v(q.f.0, 0., q.f.2).norm();
    let s = f.cross(UP).norm();
    let m = |x: f32| x * k;
    let [_, sit, lie, down, back] = q.pose;
    let run = ss(1.2, 3.0, q.speed / (p.h * k).max(0.1) * 0.55);
    let l = q.life;
    let go = sat(q.speed * 2.);
    let bob = 0.018 * p.h * k * (q.gait * 12.566).sin() * go * (1. + run);
    let ground = q.o;
    // the back rocks: front and rear take turns, wide in a gallop
    let rock = (q.gait * 6.283 + 0.6).sin() * go * mix(0.012, 0.085, l.gallop) * p.h * k;
    let sway = (q.gait * 6.283).cos() * go * 0.05 * p.r * k * (1. - l.gallop);
    let low = l.crouch * 0.30 * p.h * k;
    let hsh = m(p.h) * mix(1., 0.36, lie) + bob + rock - low * 1.15 + l.hop - l.sink * 0.20 * p.h * k;
    let hhp = m(p.h) * 0.98 * mix(1., 0.36, lie) * mix(1., 0.42, sit) + bob - rock - low * 0.8 + l.hop;
    let hl = m(p.l) * 0.5;
    let sho = ground + s * sway + f * (l.lean * m(p.l)) + f * (hl * mix(1., 0.72, sit)) + UP * (hsh - m(p.r) * 0.35);
    let hip = ground - s * sway + f * (l.lean * m(p.l) * 0.7) - f * (hl * mix(1., 0.80, sit)) + UP * (hhp - m(p.r) * 0.32);
    let mid = mixv(sho, hip, 0.52) + UP * (m(p.r) * 0.10 * (1. - p.hoof as i32 as f32 * 0.8));
    let br = 1. + 0.015 * (q.t * 2.6).sin();
    // body
    let mut body = vec![c(sho - UP * m(p.r * 0.15), mid - UP * m(p.r * 0.10), m(p.r) * br, m(p.r * 0.90) * br), c(mid - UP * m(p.r * 0.05), hip, m(p.r * 0.88) * br, m(p.r * 0.80)), c(hip, hip - f * m(p.r * 0.35), m(p.r * 0.78), m(p.r * 0.62))];
    // neck and head
    let up_n = mix(mix(0.62, -0.55, down), 1.15, back);
    let nod = (q.gait * 12.566 - 0.8).sin() * go * mix(0.09, 0.16, l.gallop);
    let nd = (f * mix(0.75, 0.55, back) + UP * (up_n - l.dip * 0.9 - nod - l.crouch * 0.55 - 0.30 * l.gallop) + s * (l.yaw * 0.55)).norm();
    let nb = sho + f * m(p.r * 0.45) + UP * m(p.r * 0.25);
    let mut hp = nb + nd * m(p.neck + p.head * 0.55);
    if down > 0. || l.dip > 0.2 { hp.1 = hp.1.max(ground.1 + m(p.head * 1.05)) }
    let mut hd = (f * mix(1., 0.75, down) + UP * mix(mix(-0.12, -0.75, down), 0.95, back)).norm();
    if let Some(at) = q.look { let w = (at - hp).norm(); let w = if w.dot(f) < -0.1 { (w - f * (w.dot(f) + 0.1)).norm() } else { w }; hd = mixv(hd, w, 0.75).norm() }
    hd = (hd.rot(UP, -l.yaw * 0.9) - UP * (l.dip * 0.7 + nod * 0.4)).norm();
    if l.shake != 0. { hd = hd.rot(f, l.shake * 0.5) }
    let hr = { let r = hd.cross(UP); if r.len() < 0.1 { s } else { r.norm() } };
    let hr = (hr * (l.roll + l.shake).cos() + hr.cross(hd) * (l.roll + l.shake).sin()).norm();
    let hu = hr.cross(hd);
    body.push(c(nb, hp - hd * m(p.head * 0.35), m(p.r * 0.60), m(p.head * 0.72)));
    out.g(body, m(p.r * 0.34), b.fur, 11);
    let mz = hp + hd * m(p.head * 0.62) - hu * m(p.head * 0.28);
    let jaw = q.mouth * 0.55;
    let tip = mz + hd * m(p.mz);
    let mut h = vec![c(hp - hd * m(p.head * 0.12), hp + hd * m(p.head * 0.10), m(p.head * 0.94), m(p.head * 0.90)), c(mz - hd * m(p.head * 0.2), tip, m(p.mr * 1.28), m(p.mr * 0.86))];
    for x in [-1f32, 1.] { h.push(c(hp + hr * (x * m(p.head * 0.45)) - hu * m(p.head * 0.25), hp + hr * (x * m(p.head * 0.25)) + hd * m(p.head * 0.8) - hu * m(p.head * 0.35), m(p.head * 0.42), m(p.mr * 0.8))) }
    out.g(h, m(p.head * 0.30), b.fur, 11);
    // lower jaw
    let jd = (hd * jaw.cos() - hu * jaw.sin()).norm();
    let ja = mz - hu * m(p.mr * 0.72) - hd * m(p.head * 0.1);
    out.g(vec![c(ja, ja + jd * m(p.mz * 0.92), m(p.mr * 0.66), m(p.mr * 0.44))], m(0.004), b.belly, 11);
    if q.mouth > 0.15 && !p.hoof { let mut t = vec![]; for x in [-1f32, 1.] { let a = tip - hd * m(p.mr * 0.7) + hr * (x * m(p.mr * 0.55)) - hu * m(p.mr * 0.62); t.push(c(a, a - hu * m(p.mr * 0.62), m(p.mr * 0.15), m(0.001))); let a = ja + jd * m(p.mz * 0.78) + hr * (x * m(p.mr * 0.36)) + hu * m(p.mr * 0.3); t.push(c(a, a + hu * m(p.mr * 0.5), m(p.mr * 0.13), m(0.001))) } out.g(t, 0.001, b.dark + 1, 0); let a = ja + hu * m(p.mr * 0.42); out.g(vec![c(a, a + jd * m(p.mz * 0.75), m(p.mr * 0.36), m(p.mr * 0.30))], 0.001, b.dark + 2, 0) }
    let n = tip + hd * m(p.mr * 0.55) + hu * m(p.mr * 0.32);
    out.g(vec![c(n - hr * m(p.mr * 0.24), n + hr * m(p.mr * 0.24), m(p.mr * 0.36), m(p.mr * 0.36))], m(0.004), b.dark, 0);
    for x in [-1f32, 1.] {
        let side = if p.hoof { 0.78 } else { 0.50 };
        let e = hp + (hd * (1. - side * 0.62) + hr * (x * side) + hu * 0.34).norm() * m(p.head * 0.92);
        out.g(vec![c(e, e + hd * m(0.0008), m(p.head * 0.175), m(p.head * 0.175))], 0.001, b.eye, 0);
        // ears
        let a = hp + hr * (x * m(p.head * 0.62)) + hu * m(p.head * 0.62) - hd * m(p.head * 0.22);
        let fl = l.ear[if x > 0. { 0 } else { 1 }];
        let d = (hu * (mix(1., -0.35, p.flop) + fl * mix(-0.5, 0.8, p.flop)) + hr * (x * (mix(0.35, 0.95, p.flop) + 0.4 * fl)) - hd * (0.12 + 0.9 * fl) - UP * (nod * 1.2 * p.flop)).norm();
        let w = m(p.ear * 0.24);
        let e = a + d * m(p.ear) - UP * m(p.ear * 0.35 * p.flop);
        let g = hr * (x * w * 0.4) * (1. - p.flop) + hd * (w * 0.55 * p.flop);
        out.g(vec![c(a - g, e, w * 0.62, w * 0.16), c(a + g, e, w * 0.62, w * 0.16)], w * 0.5, b.fur, 11);
        if p.horn > 0. { let mut z = hp + hr * (x * m(p.head * 0.42)) + hu * m(p.head * 0.78); let mut d = (hu + hr * (x * 0.7)).norm(); let mut l = vec![]; let n = 6; for j in 0..n { let r = m(p.head * 0.17) * (1. - j as f32 / n as f32 * 0.85); let e = z + d * m(p.horn / n as f32); l.push(c(z, e, r, r * 0.86)); if BEASTS[b.kind] == "deer" && j % 2 == 1 { l.push(c(e, e + (hd * 0.8 + hu * 0.6 + hr * (x * 0.2)).norm() * m(p.horn * 0.32), r * 0.8, m(0.003))) } z = e; d = (d + if BEASTS[b.kind] == "goat" { -hd * 0.30 } else { hu * 0.25 - hr * (x * 0.10) + hd * 0.05 }).norm() } out.g(l, 0.003, b.dark, 12) }
    }
    // tail
    let mut z = hip - f * m(p.r * 0.72) + UP * m(p.r * 0.42);
    let wag = (q.t * if BEASTS[b.kind] == "dog" { 9. } else { 1.8 }).sin();
    let mut d = (-f + UP * (p.tail.2 + l.lift) + s * (l.tail * 0.6)).norm();
    let mut l = vec![];
    for j in 0..6 { let e = z + d * m(p.tail.0 / 6.); let u = j as f32 / 6.; let r = |u: f32| m(p.tail.1) * if p.tail.1 > 0.04 { (0.55 + 1.1 * (u * 2.9).sin()).max(0.3) } else { 1. - 0.45 * u }; l.push(c(z, e, r(u), r(u + 0.166))); z = e; d = (d + s * (wag * 0.13 + q.life.tail * 0.22 * ((j as f32) * 0.7 - q.t * 3.).cos()) + UP * if p.tail.2 > 0. { 0.10 } else { -0.05 }).norm(); if z.1 < ground.1 + m(0.05) { d.1 = d.1.max(0.) } }
    out.g(l, m(p.tail.1 * 0.6), b.fur, 11);
    // legs: front pair, hind pair
    for i in 0..4 {
        let front = i < 2;
        let x = if i % 2 == 0 { 1. } else { -1. };
        let root = if front { sho } else { hip } + s * (x * m(p.r * 0.58)) - UP * m(p.r * 0.10);
        let mut foot = match &q.feet { Some(a) => a[i], None => { let z = if front { sho } else { hip }; v(z.0, ground.1, z.2) + s * (x * m(p.r * 0.60)) + f * m(if front { 0.02 } else { -0.05 }) } };
        if sit > 0. && !front { foot = mixv(foot, v(hip.0, ground.1, hip.2) + s * (x * m(p.r * 1.0)) + f * m(p.h * 0.34), sit) }
        if lie > 0. { let z = if front { sho } else { hip }; foot = mixv(foot, v(z.0, ground.1, z.2) + s * (x * m(p.r * 0.85)) + f * m(p.h * if front { 0.48 } else { 0.30 }), lie) }
        let ank = foot + UP * m(p.leg * 1.05);
        let tot = if front { (p.h * 0.90 - p.r * 0.45 - p.leg * 1.05) / 0.90 * 1.03 } else { (p.h * 0.72 - p.r * 0.42 - p.leg * 1.05) / 0.82 * 1.09 }.max(p.h * 0.6) * m(1.);
        let r = m(p.leg);
        if front {
            let el = ik(root, ank + UP * m(p.h * 0.10), tot * 0.46, tot * 0.44, -f);
            let w = ank + UP * m(p.h * 0.10) - f * m(0.004);
            out.g(vec![c(root, el, r * 2.1, r * 1.35), c(el, w, r * 1.30, r * 0.92), c(w, ank, r * 0.95, r * 0.92), c(ank, ank + f * m(p.leg * 0.9) - UP * m(p.leg * 0.25), r * 1.12, r * 0.85)], r * 1.1, b.fur, 11);
        } else {
            let hock = ank + UP * m(p.h * 0.27) - f * m(p.h * 0.10 * (1. - lie * 0.5));
            let kn = ik(root, hock, tot * 0.42, tot * 0.40, f);
            out.g(vec![c(root, kn, r * 3.0, r * 1.75), c(kn, hock, r * 1.55, r * 0.92), c(hock, ank, r * 0.95, r * 0.88), c(ank, ank + f * m(p.leg * 0.9) - UP * m(p.leg * 0.25), r * 1.12, r * 0.85)], r * 1.1, b.fur, 11);
        }
        if p.hoof { out.g(vec![c(foot + UP * m(p.leg * 0.35), foot + UP * m(p.leg * 1.0), r * 1.22, r * 0.98)], 0.002, b.dark, 0) } else { let mut t = vec![]; for j in 0..3 { let a = ank + f * m(p.leg * 0.9) + s * ((j as f32 - 1.) * r * 0.62) - UP * m(p.leg * 0.30); t.push(c(a, a + f * m(p.leg * 0.75) - UP * m(p.leg * 0.22), r * 0.52, r * 0.42)) } out.g(t, r * 0.4, b.fur, 11) }
    }
    hp
}
fn bird(out: &mut Out, b: &Beast, q: &Beat) -> V {
    let k = b.size;
    let f = v(q.f.0, q.f.1 * 0.6, q.f.2).norm();
    
    
    let fly = ss(0.15, 0.6, q.o.1 - 0.0).max(ss(1.1, 2.0, q.speed));
    let f = f.rot(UP, -q.life.yaw * 0.25);
    let hopping = (q.gait * 6.283).sin().abs() * sat(q.speed * 5.) * (1. - fly);
    let m = |x: f32| x * k;
    let o = q.o + UP * m(0.045 * hopping - 0.02 * q.life.dip) + UP * m(mix(0.115, 0., fly)) + UP * (m(0.018) * (q.t * 11.).cos() * fly);
    let ax = (f + UP * (mix(0.45, 0.05, fly) - 0.9 * q.life.dip)).norm();
    out.g(vec![c(o - ax * m(0.045), o + ax * m(0.050), m(0.046), m(0.054)), c(o + ax * m(0.05), o + ax * m(0.088) + UP * m(0.022), m(0.044), m(0.032))], m(0.03), b.fur, 11);
    let h = o + ax * m(0.105) + UP * m(0.040);
    let f = (f.rot(UP, -q.life.yaw) - UP * (0.8 * q.life.dip)).norm();
    let s = f.cross(UP).norm();
    let u = s.cross(f);
    out.g(vec![c(h, h + f * m(0.006), m(0.035), m(0.033))], m(0.01), b.fur, 11);
    let open = q.mouth * 0.35;
    let bk = h + f * m(0.030);
    out.g(vec![c(bk, bk + (f + u * open).norm() * m(0.046) - u * m(0.006), m(0.0105), m(0.0018)), c(bk - u * m(0.004), bk + (f - u * open).norm() * m(0.038) - u * m(0.006), m(0.0080), m(0.0016))], m(0.002), b.dark, 0);
    for x in [-1f32, 1.] { let e = h + s * (x * m(0.028)) + f * m(0.014) + u * m(0.007); out.g(vec![c(e, e + f * 0.0005, m(0.0072), m(0.0072))], 0.001, b.eye, 0) }
    let mut l = vec![];
    for j in 0..5 { let y = (j as f32 - 2.) * 0.16; let d = (-ax + s * y - u * 0.12).norm(); let a = o - ax * m(0.075); l.push(c(a, a + d * m(0.115), m(0.013), m(0.011))) }
    out.g(l, m(0.008), b.fur, 0);
    // wings: folded along the body, or beating
    let beat = (q.t * 11.).sin();
    for x in [-1f32, 1.] {
        let r = o + ax * m(0.035) + s * (x * m(0.040)) + UP * m(0.018);
        let up1 = mix(0., 0.25 + 0.75 * beat, fly);
        let out1 = mix(0.25, 1., fly);
        let e = r + (s * (x * out1) + UP * up1 - ax * mix(1.0, -0.10, fly)).norm() * m(mix(0.075, 0.15, fly));
        let up2 = mix(0., 0.05 + 0.85 * (q.t * 11. - 0.7).sin(), fly);
        let e2 = e + (s * (x * out1 * 0.8) + UP * up2 - ax * mix(1.2, 0.25, fly)).norm() * m(mix(0.085, 0.17, fly));
        let mut w = vec![c(r, e, m(0.016), m(0.013)), c(e, e2, m(0.013), m(0.008))];
        for j in 0..9 { let t = j as f32 / 8.; let a = if t < 0.5 { mixv(r, e, t * 2.) } else { mixv(e, e2, t * 2. - 1.) }; let d = (-ax + s * (x * mix(0., 0.75, t) * fly) - UP * 0.05).norm(); w.push(c(a, a + d * m(mix(0.05, 0.105, fly) * (1. - 0.25 * t)), m(0.0125), m(0.0075))) }
        out.g(w, m(0.008), b.fur, 0);
        if fly < 0.6 { let a = o - UP * m(0.045) + s * (x * m(0.020)); let g = v(a.0, q.o.1 + m(0.006), a.2) + f * m(0.004); let mut l = vec![c(a, g, m(0.0055), m(0.0040))]; for j in -1..=2 { let d = if j == 2 { -f } else { (f + s * (j as f32 * 0.55)).norm() }; l.push(c(g, g + d * m(0.030), m(0.0040), m(0.0025))) } out.g(l, m(0.003), b.dark, 0) }
    }
    h
}
fn snake(out: &mut Out, b: &Beast, q: &Beat) -> V {
    let k = b.size;
    let n = q.trail.len();
    if n < 4 { return q.o }
    let r = |u: f32| k * 0.034 * (0.35 + 1.0 * (sat(u * 1.25 + 0.10) * 3.0).sin().max(0.0)).min(1.) * mix(1., 0.14, ss(0.55, 1., u));
    let rear = q.pose[4];
    let mut p: Vec<V> = q.trail.iter().enumerate().map(|(i, a)| *a + UP * r(i as f32 / n as f32)).collect();
    // raised front
    for i in 0..n { let u = i as f32 / n as f32; let w = ss(0.34, 0., u) * rear; p[i] = p[i] + UP * (0.42 * k * w) - q.f * (0.10 * k * (w * 3.14).sin()) }
    let l: Vec<Cap> = (0..n - 1).map(|i| c(p[i], p[i + 1], r(i as f32 / n as f32), r((i + 1) as f32 / n as f32))).collect();
    for g in l.chunks(12) { out.g(g.to_vec(), 0.006 * k, b.fur, 12) }
    let hd = (q.f + UP * 0.1 * rear).norm();
    let hd = match q.look { Some(a) if (a - p[0]).norm().dot(hd) > 0. => mixv(hd, (a - p[0]).norm(), 0.6).norm(), _ => hd };
    let s = hd.cross(UP).norm();
    let h = p[0] + hd * (0.030 * k);
    if rear > 0.1 { let mut l = vec![]; for x in -2..=2 { let a = p[1] + s * (x as f32 * 0.024 * k * rear); l.push(c(a + UP * 0.005 * k, p[3] + s * (x as f32 * 0.020 * k * rear) - UP * (0.045 * k), 0.017 * k, 0.012 * k)) } out.g(l, 0.02 * k, b.fur, 12) }
    out.g(vec![c(p[0], h, 0.027 * k, 0.034 * k), c(h, h + hd * (0.048 * k) - UP * (0.004 * k), 0.032 * k, 0.018 * k)], 0.012 * k, b.fur, 12);
    for x in [-1f32, 1.] { let e = h + hd * (0.022 * k) + s * (x * 0.024 * k) + UP * (0.014 * k); out.g(vec![c(e, e + hd * 0.0005, 0.0065 * k, 0.0065 * k)], 0.001, b.eye, 0) }
    if (q.t * 1.3).fract() < 0.22 { let a = h + hd * (0.064 * k) - UP * (0.006 * k); let e = a + hd * (0.030 * k); out.g(vec![c(a, e, 0.0024 * k, 0.002 * k), c(e, e + (hd + s * 0.6).norm() * (0.014 * k), 0.002 * k, 0.0008 * k), c(e, e + (hd - s * 0.6).norm() * (0.014 * k), 0.002 * k, 0.0008 * k)], 0.001, b.dark + 2, 0) }
    h
}
fn spider(out: &mut Out, b: &Beast, q: &Beat) -> V {
    let k = b.size;
    let f = v(q.f.0, 0., q.f.2).norm();
    let s = f.cross(UP).norm();
    let o = q.o + UP * (0.085 * k + 0.004 * k * (q.t * 2.).sin());
    out.g(vec![c(o + f * 0.02 * k, o + f * (0.055 * k), 0.034 * k, 0.029 * k), c(o - f * (0.030 * k), o - f * (0.095 * k) + UP * (0.012 * k), 0.026 * k, 0.062 * k)], 0.018 * k, b.fur, 11);
    for i in 0..6 { let x = (i % 2) as f32 * 2. - 1.; let e = o + f * (0.080 * k) + s * (x * (0.007 + 0.007 * (i / 2) as f32) * k) + UP * ((0.012 + 0.006 * (i / 2) as f32) * k); out.g(vec![c(e, e + f * 0.0003, 0.0048 * k, 0.0048 * k)], 0.0005, b.eye, 0) }
    for i in 0..8 {
        let x = if i % 2 == 0 { 1. } else { -1. };
        let j = i / 2;
        let a = 0.95 - j as f32 * 0.62;
        let d = (f * a.sin() + s * (x * a.cos().abs().max(0.35))).norm();
        // legs step in two sets
        let ph = (q.gait * 2. + ((i / 2 + i % 2) % 2) as f32 * 0.5).fract();
        let mv = sat(q.speed * 6.);
        let (st, lift) = if ph < 0.5 { (0.5 - ph * 2., 0.) } else { ((ph - 0.5) * 2. - 0.5, ((ph - 0.5) * 6.283).sin()) };
        let g = q.o + d * (0.215 * k) + f * (st * 0.09 * k * mv) + UP * (lift * 0.035 * k * mv + 0.003 * k);
        let r = o + d * (0.030 * k) + f * (0.02 * k);
        let kn = ik(r, g, 0.150 * k, 0.175 * k, UP);
        out.g(vec![c(r, kn, 0.0095 * k, 0.0075 * k), c(kn, g, 0.0070 * k, 0.0020 * k)], 0.003 * k, b.fur, 11);
    }
    o + f * 0.08 * k
}
