//! Movement: actions with stages, body language, idle life, ways of walking, planted feet. Everything is a function of time alone.
use crate::person::{grip, P};
use reelcore::m::*;

pub const ACTS: [&str; 26] = ["flinch", "startle", "look_back", "nod", "shake_head", "tilt_head", "shiver", "breathe", "step_back", "step_forward", "lunge", "recoil", "stumble", "grab", "swipe", "laugh", "sob", "jump", "stomp", "twitch", "peek", "sniff", "dance", "clap", "wipe_eyes", "bang"];
pub const GAITS: [&str; 12] = ["auto", "sneak", "limp", "stomp", "drunk", "shuffle", "march", "drag", "bouncy", "stalk", "jerky", "proud"];

/// One action: when, what, how long, how strong, toward what.
#[derive(Clone, Debug)]
pub struct Act { pub t: f32, pub what: usize, pub dur: f32, pub k: f32, pub side: f32 }
/// Natural length of each action in seconds.
pub fn length(i: usize) -> f32 {
    match ACTS[i] { "flinch" => 0.9, "startle" => 1.2, "look_back" => 1.9, "nod" => 0.8, "shake_head" => 1.0, "tilt_head" => 1.6, "shiver" => 1.6, "breathe" => 2.4, "step_back" | "step_forward" => 0.8, "lunge" => 0.8, "recoil" => 0.9, "stumble" => 1.4, "grab" => 0.9, "swipe" => 0.8, "laugh" => 1.8, "sob" => 2.0, "jump" => 0.95, "stomp" => 0.8, "twitch" => 0.7, "peek" => 2.0, "sniff" => 1.2, "dance" => 4., "clap" => 1.6, "wipe_eyes" => 1.4, _ => 1.5 }
}
/// Smooth curve through (time, value) pairs.
fn trk(t: f32, k: &[(f32, f32)]) -> f32 {
    if t <= k[0].0 { return k[0].1 }
    for w in k.windows(2) { if t < w[1].0 { let u = (t - w[0].0) / (w[1].0 - w[0].0); return mix(w[0].1, w[1].1, u * u * (3. - 2. * u)) } }
    k[k.len() - 1].1
}
/// Steps between random levels: quick change, then a hold. -1..1
pub fn dart(t: f32, rate: f32, seed: i32) -> f32 {
    let x = t * rate + hash(seed, 3, 90);
    let i = x.floor();
    let h = |i: f32| hash(i as i32, seed, 91) * 2. - 1.;
    mix(h(i), h(i + 1.), ss(0.70, 1., x - i))
}
/// Slow drift, -1..1.
pub fn drift(t: f32, rate: f32, seed: f32) -> f32 { (noise(v(t * rate, seed * 1.7, 5.3)) - 0.5) * 2. }
/// Moving in bursts with holds in between, same pace overall.
pub fn jerk(t: f32, seed: i32) -> f32 {
    if t <= 0. { return t }
    let (mut a, mut i) = (0f32, 0);
    loop { let l = 0.14 + 0.40 * hash(i, seed, 92).powi(2); if t < a + l || i > 4000 { return a + l * ss(0., 0.42, (t - a) / l) } a += l; i += 1 }
}
/// How far a pose change has come: a small wind-up, a little too far, then rest.
pub fn act_curve(u: f32) -> f32 { let u = sat(u); ss(0.10, 0.70, u) - 0.045 * (std::f32::consts::PI * sat(u / 0.24)).sin() + 0.065 * (std::f32::consts::PI * sat((u - 0.56) / 0.44)).sin() }

// ---- "lively": anticipation, follow-through. (Squash and stretch is in film.rs.) Only films that ask for it use these.
/// A change of pose or gesture with a wind-up and a swing past that can be seen.
pub fn lively_curve(u: f32) -> f32 { let u = sat(u); ss(0.18, 0.66, u) - 0.15 * (std::f32::consts::PI * sat(u / 0.28)).sin() + 0.14 * (std::f32::consts::PI * sat((u - 0.56) / 0.44)).sin() }
/// A swing that dies away, `s` seconds after a stop: first onward, then a little back, then still.
pub fn swing_out(s: f32, rate: f32) -> f32 { if s <= 0. || s > 1.4 { 0. } else { (s * rate * std::f32::consts::TAU).sin() * (-3.0 * s).exp() * ss(1.4, 1.0, s) } }
/// One hump from `a` to `b`.
pub fn hump(t: f32, a: f32, b: f32) -> f32 { (std::f32::consts::PI * sat((t - a) / (b - a).max(1e-3))).sin().max(0.) }
/// The other way first, and on past the end: for the actions in "do".
pub fn carry(p: &mut P, acts: &[Act], t: f32) {
    for a in acts {
        let u = (t - a.t) / a.dur;
        if u <= 0. { continue }
        let k = a.k;
        let i = if a.side >= 0. { 0 } else { 1 };
        if ACTS[a.what] == "look_back" { p.head[0] += (0.24 * hump(u, 0.06, 0.38) + 0.18 * hump(u, 0.70, 1.0)) * k }
        // (how far the chest goes on, how far the head, how far the hands, when it stops as a part of the action)
        let (chest, head, hands, stop) = match ACTS[a.what] {
            "step_forward" => { let w = hump(u, 0., 0.30) * k; p.lean -= 0.12 * w; p.pelvis[1] -= 0.035 * w; for j in 0..2 { p.hand[j][2] -= 0.14 * w } (0.13, 0.11, 0.18, 0.78) }
            "step_back" => { let w = hump(u, 0., 0.30) * k; p.lean += 0.11 * w; p.pelvis[1] -= 0.030 * w; for j in 0..2 { p.hand[j][2] += 0.10 * w } (-0.11, -0.09, -0.14, 0.78) }
            "jump" => { let w = hump(u, 0.02, 0.28) * k; p.pelvis[1] -= 0.05 * w; p.lean += 0.08 * w; for j in 0..2 { p.hand[j][2] -= 0.18 * w } (0.10, 0.16, -0.16, 0.86) }
            "lunge" => (0.08, 0.14, 0.12, 0.70),
            "swipe" | "grab" => { p.hand[1 - i][2] -= 0.08 * hump(u, 0., 0.30) * k; (0.05, 0.10, 0.10, 0.70) }
            "startle" | "flinch" => (-0.07, -0.16, 0.14, 0.52),
            "recoil" | "stumble" => (-0.06, -0.14, -0.14, 0.72),
            _ => continue,
        };
        let s = t - a.t - stop * a.dur;
        p.lean += 1.6 * chest * swing_out(s, 1.3) * k;
        p.head[0] += 1.6 * head * swing_out(s - 0.08, 1.4) * k;
        for j in 0..2 { p.hand[j][2] += 1.6 * hands * swing_out(s - 0.12, 1.2) * k }
    }
}

/// The height of the hips through one step, from one foot landing (0) to the other (1): contact, down (lowest, the
/// weight arriving), passing (the free leg goes by), up (highest, pushing off). 0 is standing height, -1 the dip.
pub fn step_height(q: f32) -> f32 { trk(q, &[(0., -0.35), (0.18, -1.0), (0.60, -0.05), (0.82, 0.05), (1., -0.35)]) }
/// Bigger shapes, so they read on a phone: the chest and head go further from standing straight.
pub fn exaggerate(p: &mut P) {
    p.lean = 0.02 + (p.lean - 0.02) * 1.35; p.curve = 0.03 + (p.curve - 0.03) * 1.35;
    p.tilt *= 1.35; p.twist *= 1.3; p.head[2] *= 1.3;
}
/// A small second thing the body does while it holds a feeling: wringing hands, holding an arm, rocking on the
/// heels. `w`: how strongly, `t`: seconds.
pub fn secondary(p: &mut P, feel: &str, w: f32, t: f32, seed: i32) {
    if w <= 0.01 { return }
    let s = seed as f32;
    match feel {
        // hands come together low in front and will not keep still; the eyes keep checking the sides
        "scared" | "shock" => { for j in 0..2 { let g = (t * 7.3 + s + 3.14 * j as f32).sin(); p.hand[j] = to3(p.hand[j], [-0.17 + 0.035 * g, -0.56 + 0.03 * (t * 5.1 + s + j as f32).sin(), 0.44], 0.8 * w); p.curl[j] = lerp5(p.curl[j], grip(0.55 + 0.35 * g), w) } p.head[1] += 0.26 * dart(t, 1.4, seed + 70) * w }
        // one hand holds the other arm and rubs it
        "sad" | "cry" | "tired" => { let r = (t * 2.4 + s).sin(); p.hand[0] = to3(p.hand[0], [-0.12, -0.74, 0.24], 0.9 * w); p.hand[1] = to3(p.hand[1], [-0.36, -0.68 + 0.03 * r, 0.27], 0.9 * w); p.curl[1] = lerp5(p.curl[1], grip(0.7), w); p.curve += 0.05 * ((t * 1.1 + s).sin().max(0.)).powi(6) * w }
        "angry" => { let g = (t * 4.2 + s).sin(); for j in 0..2 { p.curl[j] = lerp5(p.curl[j], grip(1.05 + 0.3 * g), w); p.hand[j][0] += 0.03 * g * w } p.head[1] += 0.06 * (t * 2.3).sin() * w }
        "happy" | "laugh" => { let g = (t * 3.4 + s).sin(); p.heel[0] += 0.55 * g.max(0.) * w; p.heel[1] += 0.55 * (-g).max(0.) * w; p.pelvis[0] += 0.02 * g * w; p.head[2] += 0.05 * g * w }
        // nothing much on the mind: now and then a hand smooths the clothes
        _ => { let x = t / 3.2 + hash(seed, 2, 99); let u = x - x.floor(); let e = ss(0.10, 0.28, u) * ss(0.62, 0.46, u) * w; let j = (hash(x.floor() as i32, seed, 98) > 0.5) as usize; p.hand[j] = to3(p.hand[j], [-0.10, -0.62 + 0.07 * (t * 8.).sin(), 0.36], 0.85 * e); p.head[0] += 0.07 * e }
    }
}

/// Lasting shift of the whole body along (forward, to the right), in metres at 1.5 m tall.
pub fn shift(acts: &[Act], t: f32) -> (f32, f32) {
    let mut o = (0f32, 0f32);
    for a in acts {
        let u = (t - a.t) / a.dur;
        if u <= 0. { continue }
        match ACTS[a.what] {
            "step_back" => o.0 -= 0.30 * a.k * ss(0.05, 0.9, u),
            "step_forward" => o.0 += 0.34 * a.k * ss(0.05, 0.9, u),
            "lunge" => o.0 += a.k * trk(u, &[(0., 0.), (0.22, -0.05), (0.52, 0.52), (1., 0.50)]),
            "recoil" => o.0 -= a.k * trk(u, &[(0., 0.), (0.35, 0.30), (0.75, 0.42), (1., 0.42)]),
            "stumble" => { o.0 += a.k * trk(u, &[(0., 0.), (0.25, 0.16), (0.5, 0.40), (0.75, 0.46), (1., 0.48)]); o.1 += a.k * a.side * trk(u, &[(0., 0.), (0.3, 0.10), (0.6, 0.02), (1., 0.05)]) }
            _ => {}
        }
    }
    o
}
/// Adds every running action to the pose. Returns how much the action takes over the head (0..1).
pub fn play(p: &mut P, acts: &[Act], t: f32) -> f32 {
    let mut free = 0f32;
    for a in acts {
        let u = (t - a.t) / a.dur;
        if !(0. ..1.).contains(&u) { continue }
        let k = a.k;
        let (on, off) = (ss(0., 0.12, u), ss(1., 0.75, u));
        let w = on * off * k;
        let q = u * a.dur;
        let i = if a.side >= 0. { 0 } else { 1 };
        match ACTS[a.what] {
            "flinch" => {
                let h = trk(u, &[(0., 0.), (0.10, 1.05), (0.20, 0.92), (0.45, 0.85), (1., 0.)]) * k;
                p.curve += 0.36 * h; p.lean -= 0.10 * h; p.head[0] += 0.26 * h; p.head[1] -= 0.45 * h * a.side; p.twist += 0.22 * h * a.side; p.pelvis[1] -= 0.05 * h; p.pelvis[2] -= 0.05 * h;
                for j in 0..2 { let d = if j == i { 1. } else { 0.7 }; p.hand[j][1] += 0.62 * h * d; p.hand[j][2] += 0.34 * h * d; p.hand[j][0] -= 0.12 * h; p.hf[j] = to3(p.hf[j], [-0.2, 0.95, 0.1], sat(h)); p.hn[j] = to3(p.hn[j], [-0.1, 0., 1.], sat(h)) }
                free = free.max(sat(h) * 0.7);
            }
            "startle" => {
                let h = trk(u, &[(0., 0.), (0.07, 1.15), (0.16, 0.95), (0.55, 0.75), (1., 0.)]) * k;
                p.lean -= 0.20 * h; p.curve -= 0.05 * h; p.head[0] -= 0.12 * h; p.pelvis[1] += trk(u, &[(0., 0.), (0.07, 0.03), (0.2, -0.05), (1., 0.)]) * k; p.pelvis[2] -= 0.06 * h;
                for j in 0..2 { p.hand[j][0] += 0.24 * h; p.hand[j][1] += 0.44 * h; p.hand[j][2] += 0.22 * h; p.spread[j] += 0.12 * h; p.hf[j] = to3(p.hf[j], [0.2, 0.8, 0.5], sat(h)); p.hn[j] = to3(p.hn[j], [0., -0.2, 1.], sat(h)); p.curl[j] = lerp5(p.curl[j], grip(0.), sat(h)) }
                shake(p, t, 0.012 * h);
            }
            "look_back" => {
                let h = trk(u, &[(0., 0.), (0.10, -0.06), (0.34, 1.05), (0.44, 1.), (0.74, 0.97), (1., 0.)]) * k;
                let b = trk(u, &[(0., 0.), (0.16, 0.), (0.46, 1.), (0.70, 1.), (1., 0.)]) * k;
                p.head[1] += 1.05 * h * a.side; p.twist -= 0.62 * b * a.side; p.tilt -= 0.05 * b * a.side; p.lean -= 0.05 * b; p.pelvis[0] -= 0.03 * b * a.side;
                p.hand[i][2] -= 0.16 * b; p.hand[1 - i][2] += 0.14 * b;
                free = free.max(sat(h.abs() * 1.2));
            }
            "nod" => { let h = trk(u, &[(0., 0.), (0.12, -0.25), (0.32, 1.), (0.50, -0.15), (0.70, 0.65), (1., 0.)]) * k; p.head[0] += 0.26 * h; p.curve += 0.05 * h; free = free.max(0.55 * w) }
            "shake_head" => { let h = (u * 6.283 * 2.5).sin() * w; p.head[1] += 0.42 * h; p.head[2] += 0.05 * h; p.twist -= 0.06 * h; free = free.max(0.8 * w) }
            "tilt_head" => { let h = trk(u, &[(0., 0.), (0.30, 1.04), (0.42, 1.), (0.78, 1.), (1., 0.)]) * k * a.side; p.head[2] += 0.42 * h; p.tilt += 0.05 * h; p.head[1] += 0.08 * h }
            "shiver" => { shake(p, t, 0.016 * w); p.curve += 0.14 * w; for j in 0..2 { p.hand[j][0] -= 0.14 * w; p.hand[j][1] += 0.16 * w; p.hand[j][2] += 0.18 * w } }
            "breathe" => { let h = (q * 5.2).sin() * w; p.lean -= 0.045 * h; p.curve -= 0.07 * h; p.pelvis[1] += 0.008 * h; p.head[0] -= 0.05 * h; for j in 0..2 { p.hand[j][1] += 0.035 * h; p.hand[j][0] += 0.03 * h } }
            "step_back" => { p.lean -= 0.12 * w; for j in 0..2 { p.hand[j][1] += 0.18 * w; p.hand[j][2] += 0.16 * w } }
            "step_forward" => { p.lean += 0.10 * w; p.head[0] -= 0.04 * w }
            "lunge" => {
                let h = trk(u, &[(0., 0.), (0.22, -0.45), (0.50, 1.10), (0.70, 1.), (1., 0.)]) * k;
                p.lean += 0.42 * h; p.pelvis[1] -= 0.10 * h.abs(); p.curve += 0.10 * h; p.head[0] -= 0.34 * h;
                for j in 0..2 { p.hand[j][1] += 0.80 * h; p.hand[j][2] += 0.80 * h; p.spread[j] += 0.14 * h.max(0.); p.hf[j] = to3(p.hf[j], [-0.1, 0.35, 0.95], sat(h)); p.hn[j] = to3(p.hn[j], [0., -0.8, 0.6], sat(h)); p.curl[j] = lerp5(p.curl[j], grip(0.30), sat(h)) }
                p.foot[i][2] += 0.24 * h.max(0.); p.foot[1 - i][2] -= 0.12 * h.max(0.);
            }
            "recoil" => {
                let h = trk(u, &[(0., 0.), (0.16, 1.1), (0.45, 0.8), (1., 0.)]) * k;
                p.lean -= 0.34 * h; p.curve += 0.16 * h; p.head[0] += 0.20 * h; p.pelvis[1] -= 0.04 * h;
                for j in 0..2 { p.hand[j][0] += 0.18 * h; p.hand[j][1] += 0.46 * h; p.hand[j][2] += 0.42 * h; p.hf[j] = to3(p.hf[j], [0., 1., 0.2], sat(h)); p.hn[j] = to3(p.hn[j], [0., 0., 1.], sat(h)) }
            }
            "stumble" => {
                let h = trk(u, &[(0., 0.), (0.18, 1.), (0.42, 0.55), (0.62, 0.85), (1., 0.)]) * k;
                let s = trk(u, &[(0., 0.), (0.25, 1.), (0.55, -0.8), (0.8, 0.3), (1., 0.)]) * k * a.side;
                p.lean += 0.46 * h; p.pelvis[1] -= 0.09 * h; p.tilt += 0.24 * s; p.head[0] -= 0.22 * h;
                p.hand[0][0] += 0.30 * h + 0.2 * s; p.hand[1][0] += 0.30 * h - 0.2 * s; p.hand[0][1] += 0.42 * h + 0.2 * s; p.hand[1][1] += 0.42 * h - 0.2 * s; for j in 0..2 { p.hand[j][2] += 0.20 * h }
            }
            "grab" => {
                let h = trk(u, &[(0., 0.), (0.20, -0.30), (0.46, 1.08), (0.58, 1.), (0.72, 0.80), (1., 0.)]) * k;
                p.hand[i][0] = mix(p.hand[i][0], 0.0, sat(h)); p.hand[i][1] = mix(p.hand[i][1], -0.10, sat(h)); p.hand[i][2] += (0.86 - p.hand[i][2]) * h; p.hf[i] = to3(p.hf[i], [-0.1, 0.1, 1.], sat(h * 1.5)); p.hn[i] = to3(p.hn[i], [-0.6, -0.8, 0.], sat(h * 1.5));
                p.curl[i] = lerp5(p.curl[i], grip(trk(u, &[(0., 0.2), (0.40, 0.), (0.50, 1.05), (1., 1.05)])), on * off); p.lean += 0.16 * h; p.twist += 0.34 * h * a.side.signum();
            }
            "swipe" => {
                let (x, y, z) = (trk(u, &[(0., 0.), (0.26, 0.55), (0.48, -0.55), (0.62, -0.62), (1., 0.)]), trk(u, &[(0., 0.), (0.26, 1.30), (0.48, 0.70), (0.62, 0.35), (1., 0.)]), trk(u, &[(0., 0.), (0.26, 0.0), (0.42, 0.85), (0.62, 0.45), (1., 0.)]));
                p.hand[i][0] += x * k; p.hand[i][1] += y * k; p.hand[i][2] += z * k; p.hf[i] = to3(p.hf[i], [-0.3, 0.7, 0.6], w); p.hn[i] = to3(p.hn[i], [-0.7, -0.3, 0.6], w); p.curl[i] = lerp5(p.curl[i], grip(0.35), w); p.spread[i] += 0.14 * w;
                let h = trk(u, &[(0., 0.), (0.26, -0.55), (0.50, 0.65), (0.62, 0.7), (1., 0.)]) * k; p.twist += 0.75 * h * a.side.signum(); p.lean += 0.20 * h; p.pelvis[1] -= 0.04 * h.abs();
            }
            "laugh" => { let b = (q * 27.).sin(); p.lean += (-0.12 + 0.035 * b) * w; p.curve += (0.06 + 0.05 * b) * w; p.head[0] += (-0.16 + 0.05 * b) * w; p.pelvis[1] += 0.007 * b * w; p.tilt += 0.05 * (q * 3.).sin() * w; for j in 0..2 { p.hand[j][1] += (0.10 + 0.02 * b) * w; p.hand[j][2] += 0.12 * w } }
            "sob" => { let b = ((q * 9.).sin().max(0.)).powi(3); p.curve += (0.26 + 0.09 * b) * w; p.head[0] += (0.26 + 0.05 * b) * w; p.pelvis[1] += (0.010 * b - 0.012) * w; for j in 0..2 { p.hand[j][1] += (0.10 + 0.05 * b) * w } }
            "jump" => {
                let c = trk(u, &[(0., 0.), (0.24, 1.), (0.36, -0.15), (0.70, 0.), (0.80, 0.85), (1., 0.)]) * k;
                let h = if (0.34..0.72).contains(&u) { let x = (u - 0.34) / 0.38; 4. * x * (1. - x) } else { 0. } * k;
                p.pelvis[1] -= 0.17 * c.max(0.); p.lean += 0.32 * c.max(0.); p.lift += 0.26 * h;
                for j in 0..2 { p.pole[j] = to3(p.pole[j], [0.45, -1., 0.1], trk(u, &[(0., 0.), (0.3, 1.), (0.8, 1.), (1., 0.)]) * k); p.hand[j][1] += trk(u, &[(0., 0.), (0.24, 0.05), (0.42, 1.2), (0.7, 0.75), (1., 0.)]) * k; p.hand[j][2] += trk(u, &[(0., 0.), (0.24, -0.45), (0.42, 0.45), (0.7, 0.3), (1., 0.)]) * k; p.foot[j][1] += 0.10 * h; p.heel[j] += 0.8 * h }
            }
            "stomp" => { let h = trk(u, &[(0., 0.), (0.30, 1.), (0.44, 0.), (1., 0.)]) * k; let s = trk(u, &[(0., 0.), (0.30, -0.4), (0.46, 1.), (0.60, 0.4), (1., 0.)]) * k; p.foot[i][1] += 0.28 * h; p.foot[i][2] += 0.14 * h; p.knee[i][2] += 0.4 * h; p.pelvis[0] -= 0.04 * h * a.side; p.pelvis[1] -= 0.035 * s; p.lean += 0.12 * s; p.curve += 0.05 * s; for j in 0..2 { p.curl[j] = lerp5(p.curl[j], grip(1.1), w); p.hand[j][1] += 0.10 * w } }
            "twitch" => { let z = |j: i32| { let x = q * 13.; let n = x.floor() as i32; (hash(n, j, 93) * 2. - 1.) * if hash(n, j, 94) > 0.35 { 1. } else { 0. } }; p.head[1] += 0.50 * z(1) * w; p.head[2] += 0.45 * z(2) * w; p.head[0] += 0.18 * z(3) * w; p.twist += 0.20 * z(4) * w; p.hand[0][1] += 0.12 * z(5) * w; p.hand[1][0] += 0.12 * z(6) * w; free = free.max(0.7 * w) }
            "peek" => { let h = trk(u, &[(0., 0.), (0.28, 1.05), (0.40, 1.), (0.80, 1.), (0.92, 0.), (1., 0.)]) * k * a.side; p.tilt += 0.34 * h; p.pelvis[0] += 0.09 * h; p.head[2] -= 0.12 * h; p.pelvis[1] -= 0.03 * h.abs() }
            "sniff" => { let b = (q * 16.).sin(); p.head[0] -= (0.16 + 0.03 * b) * w; p.lean += 0.08 * w; p.head[1] += 0.22 * (q * 2.6).sin() * w; free = free.max(0.5 * w) }
            "dance" => { let b = q * 6.283 * 1.9; let (s, c) = (b * 0.5).sin_cos(); let e = ss(0., 0.4, q) * ss(a.dur, a.dur - 0.4, q) * k; p.pelvis[0] += 0.07 * s * e; p.pelvis[1] -= (0.028 + 0.028 * (b).cos()) * e; p.tilt -= 0.14 * s * e; p.twist += 0.28 * c * e; p.head[2] += 0.12 * s * e; for j in 0..2 { let g = if j == 0 { 1. } else { -1. }; p.hand[j][1] += (0.52 + 0.24 * g * s) * e; p.hand[j][2] += (0.42 + 0.12 * c * g) * e; p.hand[j][0] += (0.10 + 0.08 * g * s) * e; p.hf[j] = to3(p.hf[j], [0.1, 0.7, 0.6], e); p.curl[j] = lerp5(p.curl[j], grip(0.6), e); p.heel[j] += 0.35 * (g * s).max(0.) * e } }
            "clap" => { let e = on * off * k; let o = 0.5 + 0.5 * (q * 6.283 * 3.1).cos(); for j in 0..2 { p.hand[j] = to3(p.hand[j], [-0.245 + 0.26 * o, -0.22, 0.50], e); p.hf[j] = to3(p.hf[j], [0., 0.72, 0.6], e); p.hn[j] = to3(p.hn[j], [-1., 0., 0.], e); p.curl[j] = lerp5(p.curl[j], grip(0.02), e) } p.pelvis[1] += 0.006 * (1. - o) * e; p.head[0] += 0.04 * (1. - o) * e }
            "wipe_eyes" => { let e = trk(u, &[(0., 0.), (0.26, 1.), (0.74, 1.), (1., 0.)]) * k; let m = (q * 7.).sin(); p.hand[i] = to3(p.hand[i], [-0.24 + 0.05 * m, 0.30, 0.34], e); p.pole[i] = to3(p.pole[i], [0.55, -1., 0.3], e); p.hf[i] = to3(p.hf[i], [-0.7, 0.7, -0.2], e); p.hn[i] = to3(p.hn[i], [0., 0.2, -1.], e); p.curl[i] = lerp5(p.curl[i], grip(0.35), e); p.head[0] += 0.24 * e; p.curve += 0.08 * e }
            // fists on a door
            _ => { let e = ss(0., 0.15, u) * off * k; let b = (q * 6.283 * 2.6).sin(); for j in 0..2 { let g = if j == 0 { b } else { -b }; p.hand[j] = to3(p.hand[j], [-0.02, 0.22, 0.52 + 0.26 * g], e); p.pole[j] = to3(p.pole[j], [0.5, -1., 0.], e); p.hf[j] = to3(p.hf[j], [0., 0.85, 0.5], e); p.hn[j] = to3(p.hn[j], [0., -0.3, 1.], e); p.curl[j] = lerp5(p.curl[j], grip(1.2), e) } p.twist += 0.16 * b * e; p.lean += (0.10 + 0.03 * b.abs()) * e }
        }
    }
    free
}
fn to3(a: [f32; 3], b: [f32; 3], w: f32) -> [f32; 3] { std::array::from_fn(|i| mix(a[i], b[i], w)) }
fn lerp5(a: [f32; 5], b: [f32; 5], w: f32) -> [f32; 5] { std::array::from_fn(|i| mix(a[i], b[i], w)) }
fn shake(p: &mut P, t: f32, k: f32) { p.head[1] += 1.6 * k * (t * 37.).sin(); p.head[0] += k * (t * 43.).sin(); p.tilt += 0.5 * k * (t * 41.).sin(); for j in 0..2 { p.hand[j][0] += k * (t * (33. + 4. * j as f32)).sin(); p.hand[j][1] += k * (t * (39. - 3. * j as f32)).sin() } }

/// How a feeling sits in the body: posture, breath, trembling. `w`: how strongly it shows.
pub fn language(p: &mut P, feel: &str, w: f32, t: f32, seed: f32, rest: [bool; 2]) {
    if w <= 0.01 { return }
    let br = |f: f32| (t * f + seed).sin();
    match feel {
        "scared" => { p.curve += 0.13 * w; p.lean -= 0.05 * w; p.pelvis[1] -= 0.022 * w; p.head[0] += 0.05 * w; for j in 0..2 { if rest[j] { p.hand[j][1] += 0.13 * w; p.hand[j][0] -= 0.05 * w; p.hand[j][2] += 0.14 * w } } shake(p, t, 0.0065 * w); p.lean += 0.020 * br(7.5) * w; p.curve -= 0.028 * br(7.5) * w }
        "shock" => { p.lean -= 0.10 * w; p.curve -= 0.04 * w; for j in 0..2 { if rest[j] { p.hand[j][0] += 0.07 * w; p.hand[j][1] += 0.07 * w; p.spread[j] += 0.08 * w } } p.curve -= 0.02 * br(8.) * w }
        "angry" => { p.lean += 0.09 * w; p.head[0] += 0.07 * w; p.curve += 0.04 * w; for j in 0..2 { if rest[j] { p.hand[j][0] += 0.07 * w; p.hand[j][1] += 0.05 * w; p.curl[j] = lerp5(p.curl[j], grip(1.1), w); if w > 0.5 { p.thumb[j] = -2. } } } p.curve -= 0.045 * br(4.8) * w; p.lean -= 0.02 * br(4.8) * w }
        "happy" => { p.curve -= 0.05 * w; p.head[2] += 0.05 * br(1.7) * w; p.pelvis[1] += 0.004 * br(5.) * w; p.tilt += 0.03 * br(2.1) * w }
        "laugh" => { let b = (t * 26. + seed).sin() * (0.55 + 0.45 * (t * 2.1 + seed).sin()); p.lean += (-0.05 + 0.03 * b) * w; p.curve += 0.05 * b * w; p.head[0] += (-0.08 + 0.05 * b) * w; p.pelvis[1] += 0.005 * b * w; p.tilt += 0.04 * br(2.3) * w }
        "sad" => { p.curve += 0.18 * w; p.head[0] += 0.20 * w; p.pelvis[1] -= 0.008 * w; p.curve -= 0.03 * br(1.5) * w }
        "cry" => { let b = ((t * 8. + seed).sin().max(0.)).powi(3); p.curve += (0.18 + 0.07 * b) * w; p.head[0] += (0.18 + 0.05 * b) * w; p.pelvis[1] += 0.007 * b * w }
        "tired" => { p.curve += 0.16 * w; p.head[0] += (0.14 + 0.08 * ss(0.5, 1., br(0.9))) * w; p.curve -= 0.035 * br(1.4) * w }
        "evil" => { p.head[0] += 0.12 * w; p.head[2] += 0.16 * br(0.9) * w; p.lean += 0.05 * w; p.tilt += 0.04 * br(0.7) * w; for j in 0..2 { if rest[j] { p.spread[j] += 0.08 * w; p.curl[j][1] += 0.18 * br(2.2 + j as f32) * w; p.curl[j][3] += 0.18 * br(2.7 + j as f32) * w } } }
        "focus" => { p.lean += 0.05 * w; p.head[0] += 0.03 * w }
        "smirk" => { p.head[2] += 0.08 * w; p.tilt += 0.03 * w; p.lean -= 0.03 * w }
        _ => {}
    }
}
/// Life while nothing is asked: weight from foot to foot, breath, a turning head, restless hands. Different for every seed and age.
pub fn idle(p: &mut P, t: f32, e: f32, seed: i32, age: f32, standing: bool, rest: [bool; 2]) {
    let s = seed as f32;
    let child = 1. - ss(8., 17., age);
    let old = ss(58., 78., age);
    let e = e * mix(mix(1., 1.5, child), 0.75, old);
    let br = (t * mix(mix(1.75, 2.3, child), 1.5, old) + s).sin();
    p.curve -= 0.018 * br * e.min(1.2);
    p.lean -= 0.006 * br;
    if standing {
        let w = dart(t, mix(0.30, 0.55, child), seed) * e;
        p.pelvis[0] += 0.034 * w; p.tilt -= 0.045 * w; p.head[2] += 0.035 * w; p.pelvis[1] -= 0.006 * w.abs();
        p.knee[0][2] += 0.1 * w;
        p.lean += 0.018 * drift(t, 0.35, s + 2.) * e;
    }
    p.twist += 0.075 * drift(t, 0.40, s) * e;
    p.head[1] += (0.10 * drift(t, 0.5, s + 5.) + 0.10 * dart(t, 0.45, seed + 7)) * e;
    p.head[0] += 0.045 * drift(t, 0.6, s + 8.) * e;
    p.head[2] += 0.035 * drift(t, 0.45, s + 11.) * e;
    for j in 0..2 {
        if !rest[j] { p.hand[j][1] += 0.010 * drift(t, 0.8, s + 20. + j as f32) * e; continue }
        p.hand[j][0] += 0.022 * drift(t, 0.45, s + 14. + 3. * j as f32) * e;
        p.hand[j][2] += 0.040 * drift(t, 0.40, s + 15. + 3. * j as f32) * e;
        for i in 0..5 { p.curl[j][i] += 0.12 * drift(t, 0.7, s + 30. + 5. * j as f32 + 0.6 * i as f32) * e }
    }
    if old > 0. { p.head[1] += 0.012 * old * (t * 31.).sin(); p.hand[0][1] += 0.007 * old * (t * 33.).sin(); p.curve += 0.09 * old; p.head[0] -= 0.04 * old }
    if child > 0. && standing { p.pelvis[1] += 0.006 * child * e * (t * 5.3 + s).sin().max(0.) * sat(0.5 + drift(t, 0.3, s + 40.)) }
}
/// Hands and head that go with speech. `on`: 0..1 while talking.
pub fn talk(p: &mut P, on: f32, t: f32, seed: i32, rest: [bool; 2], seated: bool) {
    if on <= 0. { return }
    p.head[0] += 0.055 * (t * 5.1 + seed as f32).sin() * on * noise(v(t * 1.3, seed as f32, 2.));
    p.head[2] += 0.05 * dart(t, 1.1, seed + 50) * on;
    p.lean += 0.03 * dart(t, 0.8, seed + 51) * on;
    let x = t * 0.95 + hash(seed, 1, 95);
    let (i, u) = (x.floor() as i32, x.fract());
    // up, a beat or two, down a little; hands take turns, now and then both
    let h = trk(u, &[(0., 0.18), (0.24, 1.05), (0.38, 0.78), (0.52, 1.), (0.66, 0.80), (1., 0.18)]) * on;
    let pick = hash(i, seed, 96);
    for j in 0..2 {
        if !rest[j] { continue }
        let w = h * if pick > 0.72 { 1. } else if (pick * 10.) as i32 % 2 == j as i32 { 0.95 } else { 0.22 };
        let o = 0.10 * (hash(i, seed + j as i32, 97) - 0.3);
        p.hand[j] = to3(p.hand[j], [0.02 + o, if seated { -0.34 } else { -0.40 } + o, 0.52], w * 0.9);
        p.hf[j] = to3(p.hf[j], [-0.05 + o, 0.22, 0.95], w * 0.9);
        p.hn[j] = to3(p.hn[j], [-0.75, 0.55, 0.], w * 0.9);
        p.curl[j] = lerp5(p.curl[j], grip(0.12 + 0.3 * hash(i, 5, 98)), w);
        p.spread[j] += 0.05 * w;
    }
}
/// A way of walking.
#[derive(Clone, Copy)]
pub struct Walk { pub stride: f32, pub lift: f32, pub crouch: f32, pub bob: f32, pub sway: f32, pub lean: f32, pub arms: f32, pub wide: f32, pub limp: f32, pub drag: f32, pub curve: f32, pub head: f32 }
pub fn walk(name: &str, age: f32, man: f32) -> Walk {
    let old = ss(60., 78., age);
    let child = 1. - ss(8., 16., age);
    let n = Walk { stride: mix(mix(1., 0.92, child), 0.80, old), lift: mix(mix(1., 1.25, child), 0.65, old), crouch: 0.02 * old, bob: mix(mix(1., 1.7, child), 0.6, old), sway: mix(1.25, 0.85, man), lean: 0.10 * old, arms: mix(mix(1., 1.25, child), 0.55, old), wide: mix(0.85, 1.05, man), limp: 0., drag: 0., curve: 0.12 * old, head: 0. };
    match name {
        "sneak" => Walk { stride: 0.80, lift: 1.9, crouch: 0.13, bob: 0.5, lean: 0.24, arms: 0.35, curve: 0.22, head: -0.28, ..n },
        "limp" => Walk { stride: 0.78, limp: 1., bob: 1.2, arms: 0.7, lean: 0.06, ..n },
        "stomp" => Walk { lift: 1.9, bob: 2.4, lean: 0.12, arms: 1.35, wide: 1.4, sway: 1.5, ..n },
        "drunk" => Walk { sway: 5.0, wide: 1.7, arms: 0.8, lift: 1.1, head: 0.10, limp: 0.25, ..n },
        "shuffle" => Walk { stride: 0.55, lift: 0.28, bob: 0.3, arms: 0.25, lean: 0.10, curve: 0.14, head: 0.12, ..n },
        "march" => Walk { stride: 1.05, lift: 2.6, bob: 1.1, arms: 1.7, lean: -0.05, curve: -0.05, ..n },
        "drag" => Walk { stride: 0.72, drag: 1., limp: 0.8, sway: 2.4, arms: 0.2, lean: 0.20, curve: 0.25, crouch: 0.05, head: -0.15, ..n },
        "bouncy" => Walk { lift: 1.4, bob: 2.3, arms: 1.35, sway: 1.5, ..n },
        "stalk" => Walk { stride: 0.95, lift: 1.3, crouch: 0.10, bob: 0.4, lean: 0.34, arms: 0.45, curve: 0.34, head: -0.50, sway: 2.0, ..n },
        "proud" => Walk { bob: 1.2, sway: 1.7, arms: 1.3, lean: -0.07, curve: -0.08, head: -0.06, ..n },
        _ => n,
    }
}
