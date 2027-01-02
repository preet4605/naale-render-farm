//! Toy figures: a rounded block head with painted-doll eyes and thick sculpted hair, animal mascot heads,
//! and small things held in the mouth. Head space: x to the character's left, y up, z forward, before `Head::s`.
use crate::face::*;
use reelcore::m::*;

/// What `Def::toy` says.
pub const HEN: u8 = 2;
pub const TEDDY: u8 = 3;
pub const BUNNY: u8 = 4;
pub const ANIMALS: [&str; 3] = ["hen", "teddy", "bunny"];
pub const BITES: [&str; 5] = ["none", "spoon", "lollipop", "straw", "flower"];

/// Cylinder with round edges standing on y: radius, half height, edge radius.
#[inline(always)]
fn drum(q: V, r: f32, h: f32, e: f32) -> f32 {
    let (a, b) = ((q.0 * q.0 + q.2 * q.2 * 1.12).sqrt() - r + e, q.1.abs() - h + e);
    a.max(b).min(0.) + (a.max(0.).powi(2) + b.max(0.).powi(2)).sqrt() - e
}
#[inline(always)]
fn put(best: &mut (f32, u8), d: f32, m: u8) { if d < best.0 { *best = (d, m) } }

/// How far the eyes are open, and the doll's two eyes with lids and brows.
fn eyes(h: &Head, a: V, q: V, at: V, size: f32, brow: bool, lid: u8, best: &mut (f32, u8)) {
    let e = a - at;
    let near = e.len() - 0.034 * size;
    if near > 0.012 { best.0 = best.0.min(near); return }
    let (rx, ry) = (0.0140 * size, 0.0120 * size);
    let ball = ell(e, v(rx, ry, 0.0120 * size));
    // lids come down from above; relaxed eyes are a little heavy
    let open = sat(h.open * 0.80);
    let edge = -ry * 0.95 + ry * 1.75 * open - 0.0016 * size * (e.0 / rx).powi(2) + (at.0 - a.0) * h.brow.clamp(-1., 1.) * 0.22;
    if h.open > 0.06 { put(best, ball, EYE) }
    let shell = ell(e, v(rx + 0.0022, ry + 0.0022, 0.0142 * size));
    let top = shell.max(edge - e.1);
    put(best, top, lid);
    let low = shell.max(e.1 + ry * 0.72);
    put(best, low, lid);
    // the lash line along the upper lid
    let lash = (top.max(e.1 - edge - 0.0024 * size)).max(-e.2 + 0.004);
    if lash < best.0 + 0.0006 && h.open > 0.06 { *best = (lash - 0.0004, MAW) }
    if h.open <= 0.06 { let seam = shell.max((e.1 + ry * 0.45).abs() - 0.0014).max(-e.2 + 0.004); if seam < best.0 + 0.0006 { *best = (seam - 0.0004, MAW) } }
    if brow {
        let y = at.1 + 0.0245 * size + 0.002 * h.brow.abs();
        let inner = v(at.0 - 0.014 * size, y + 0.010 * h.brow, at.2 + 0.0135);
        let outer = v(at.0 + 0.016 * size, y - 0.001 - 0.002 * h.brow, at.2 + 0.0060);
        let _ = q;
        put(best, cap(a, inner, outer, 0.0042 * size, 0.0030 * size), HAIR);
    }
}
/// A painted mouth: a curve that smiles, opening to a round hole for speech.
fn mouth(h: &Head, q: V, a: V, y: f32, z: f32, w: f32, lip: u8, d: &mut (f32, u8)) {
    let open = (h.mouth * 0.9).max(h.jaw);
    let w = w * (1. - 0.30 * h.round) * (1. + 0.18 * h.smile.max(0.));
    if open < 0.12 {
        let at = |u: f32| v(w * u, y + h.smile * 0.0085 * (u * u - 0.35), z - w * w * u * u * 5.5);
        let mut m = 1e9f32;
        for i in 0..3 { m = m.min(cap(a, at(i as f32 / 3.), at((i + 1) as f32 / 3.), 0.0021, 0.0017)) }
        put(d, m, lip);
    } else {
        let c = v(0., y - 0.004 * open, z);
        let r = v(w * (0.72 + 0.2 * h.smile.max(0.)), 0.0025 + 0.013 * open, 0.018);
        let cav = ell(q - c, r);
        if cav < 0.0025 {
            let inside = -cav;
            let lipr = (cav.abs() - 0.0018).max(d.0 - 0.0014);
            if lipr < d.0 { *d = (lipr, lip) }
            if inside > d.0 - 0.0006 { d.1 = MAW }
            d.0 = d.0.max(inside);
            if open > 0.3 { let t = rbx(q - v(0., c.1 + r.1 * 0.62, z - 0.008), v(w * 0.55, 0.0028, 0.003), 0.0015); put(d, t, TOOTH) }
        }
    }
}
/// Thick hair made like modelled clay: rope-like strands, round curls or pointed locks.
fn hair(h: &Head, q: V, a: V, best: &mut (f32, u8)) {
    let g = &*h.d;
    if matches!(g.hair, Do::Bald | Do::Hood) { return }
    let grow = if g.hair == Do::Buzz { 0.004 } else { 0.013 };
    let base = drum(q - v(0., 0.006, -0.003), 0.083 + grow, 0.080 + grow, 0.040 + grow);
    if base > 0.075 { best.0 = best.0.min(base - 0.05); return }
    // hairline: high over the forehead, low behind, the ears left free
    let man = matches!(g.hair, Do::Short | Do::Neat | Do::Spiky | Do::Messy | Do::Buzz | Do::Curly);
    let low = if man { -0.040 } else if g.hair == Do::Bob { -0.078 } else { -0.064 };
    let front = if man { 0.047 } else { 0.044 - 0.55 * (a.0 - 0.020).max(0.) };
    let mut cut = mix(low, front, ss(-0.012, 0.046, q.2));
    if man { cut = cut.max(0.014 - (((q.2 + 0.006).powi(2) + (q.1 + 0.004).powi(2)).sqrt() - 0.022) * 3.) }
    let cut = if man && a.0 < 0.066 && q.2 < 0.02 { cut.min(low) } else { cut };
    let mut d;
    match g.hair {
        Do::Buzz => d = base - 0.0012 * noise(q * 320.),
        Do::Curly => {
            let c = q * (1. / 0.026) + v(0.35 * noise(q * 30.), 0.35 * noise(q * 30. + v(7., 0., 0.)), 0.);
            let f = v(c.0 - c.0.floor() - 0.5, c.1 - c.1.floor() - 0.5, c.2 - c.2.floor() - 0.5);
            d = (base - 0.006 - 0.0115 * (1. - (f.dot(f) * 3.3).min(1.))) * 0.45
        }
        Do::Spiky | Do::Messy => {
            let u = (q.0 * 1.3 + q.2 * 0.7 + 0.012 * noise(q * 25.)) / 0.019 * std::f32::consts::PI;
            d = (base - 0.006 * (u.sin().abs().sqrt() - 0.55)) * 0.55;
            let up = if g.hair == Do::Spiky { 1. } else { 0.45 };
            for i in 0..16 {
                let r = |k| hash(i, k, 71);
                let an = i as f32 * 2.4;
                let rad = (i as f32 / 16.).sqrt() * 0.072;
                let p = v(an.cos() * rad, 0.090 - 6.0 * rad * rad, an.sin() * rad - 0.008);
                let dir = v(p.0 * 9. + (r(1) - 0.5) * 0.7, 0.9 * up, p.2 * 7. + 0.55 + (r(2) - 0.5) * 0.7).norm();
                d = smin(d, cap(q, p, p + dir * (0.030 + 0.030 * r(3) * up), 0.017, 0.0022), 0.008);
            }
        }
        _ => {
            // strands combed up and over to one side
            let lump = if man || matches!(g.hair, Do::Bun | Do::Tail) { ell(q - v(0.014, 0.078, 0.034), v(0.066, 0.034, 0.052)) } else { 1e9 };
            let shape = smin(base, lump, 0.030);
            let along = if man { q.0 + 0.42 * q.2 + 0.30 * q.1 + 0.010 * (q.2 * 34.).sin() } else { q.0 * (1. + 0.5 * q.1.min(0.)) + 0.008 * (q.1 * 40.).sin() };
            let ridge = (along / 0.0215 * std::f32::consts::PI).sin().abs();
            d = (shape - 0.0075 * (ridge.sqrt() - 0.62)) * 0.5;
            if g.hair == Do::Bun { d = smin(d, ell(q - v(0., 0.070, -0.082), v(0.040, 0.038, 0.038)) - 0.004 * ((q.1 + q.0) * 180.).sin(), 0.01) }
        }
    }
    let d = smax(d, (cut - q.1) * 0.7, 0.008);
    put(best, d, HAIR);
}
/// Things held in the mouth. `y`, `z`: where the lips are.
pub fn bite(kind: u8, q: V, y: f32, z: f32, best: &mut (f32, u8)) {
    if kind == 0 { return }
    let at = v(0.006, y, z - 0.004);
    if (q - at).len() > 0.17 { return }
    match BITES[kind as usize] {
        "spoon" => {
            let e = v(0.088, y - 0.006, z + 0.038);
            put(best, cap(q, at, e, 0.0042, 0.0050), ITEM);
            put(best, ell(q - (e + v(0.018, -0.002, 0.006)), v(0.023, 0.0095, 0.016)), ITEM);
        }
        "lollipop" => {
            let e = v(0.082, y - 0.014, z + 0.034);
            put(best, cap(q, at, e, 0.0033, 0.0033), ITEM);
            put(best, drum((q - candy_at(y, z)).rot(v(1., 0., 0.), 1.5708), 0.030, 0.008, 0.007), CANDY);
        }
        "straw" => put(best, cap(q, at, v(0.040, y - 0.085, z + 0.050), 0.0048, 0.0048), CANDY),
        _ => {
            let e = v(0.086, y + 0.020, z + 0.030);
            put(best, cap(q, at, e, 0.0030, 0.0028), ACC2);
            for i in 0..6 { let an = i as f32 * 1.047; put(best, (q - e - v(an.cos() * 0.013, an.sin() * 0.013, 0.)).len() - 0.0095, ACC) }
            put(best, (q - e - v(0., 0., 0.006)).len() - 0.008, ITEM);
        }
    }
}
/// Middle of the lollipop's disc.
pub fn candy_at(y: f32, z: f32) -> V { v(0.100, y - 0.018, z + 0.042) }

fn human(h: &Head, q: V, a: V) -> (f32, u8) {
    let g = &*h.d;
    let j = h.jaw;
    let mut d = drum(q - v(0., -0.006 * j, 0.), 0.083, 0.078 + 0.006 * j, 0.042);
    d = smin(d, (q - v(0., -0.012, 0.080)).len() - 0.0135 * g.nose, 0.006);
    d = smin(d, ell(a - v(0.084, -0.008, -0.006), v(0.0105, 0.021, 0.016)), 0.006);
    let mut best = (d, SKIN);
    let (my, mz) = (g.s[13].0, g.s[13].1);
    mouth(h, q, a, my, mz, 0.021, LIP, &mut best);
    let ec = g.s[10];
    eyes(h, a, q, ec, 1., true, SKIN, &mut best);
    if g.tache > 0. {
        let t = cap(a, v(0.002, my + 0.011, mz + 0.004), v(0.030, my + 0.004, mz - 0.006), 0.0070 * g.tache, 0.0046 * g.tache).min(cap(a, v(0.030, my + 0.004, mz - 0.006), v(0.047, my + 0.012, mz - 0.016), 0.0046 * g.tache, 0.0018));
        put(&mut best, t, HAIR);
    }
    if g.beard > 0. {
        let t = drum(q - v(0., -0.006, 0.002), 0.087 + 0.003 * g.beard, 0.082, 0.042).max(q.1 - (my - 0.006 + 9. * q.0 * q.0)).max(-q.2 - 0.004);
        put(&mut best, t - 0.002 * noise(q * 160.), HAIR);
    }
    if g.glasses {
        let t = a - v(ec.0 + 0.002, ec.1 - 0.002, mz + 0.012);
        let ring = (((t.0 * t.0 + t.1 * t.1).sqrt() - 0.020).powi(2) + (t.2 + a.0 * 0.20).powi(2)).sqrt() - 0.0017;
        let bridge = cap(a, v(0., ec.1 + 0.002, mz + 0.012), v(0.012, ec.1 + 0.002, mz + 0.012), 0.0015, 0.0015);
        put(&mut best, ring.min(bridge), MAW);
    }
    hair(h, q - h.blow * (0.05 * ss(0.06, -0.08, q.1)), a, &mut best);
    best
}
fn hen(h: &Head, q: V, a: V) -> (f32, u8) {
    let fl = 0.0022 * noise(q * 130.) + 0.003 * noise(v(q.0 * 60., q.1 * 25., q.2 * 60.));
    let mut d = ell(q - v(0., 0.002, -0.002), v(0.078, 0.092, 0.075)) - fl;
    d = smin(d, ell(q - v(0., -0.058, -0.012), v(0.064, 0.050, 0.060)) - fl, 0.03);
    let mut best = (d, SKIN);
    eyes(h, a, q, h.d.s[10], 0.95, true, SKIN, &mut best);
    // beak: the lower half drops when the hen talks
    let open = (h.mouth * 0.8).max(h.jaw);
    let up = cap(q, v(0., -0.012, 0.064), v(0., -0.022, 0.122), 0.023, 0.0035).max(-(q.1 + 0.022 + (q.2 - 0.07) * 0.12));
    put(&mut best, up, ACC2);
    let low = cap(q, v(0., -0.026, 0.062), v(0., -0.030 - 0.030 * open, 0.103), 0.016, 0.003);
    put(&mut best, low, ACC2);
    let comb = cap(q, v(0., 0.072, 0.040), v(0., 0.122, 0.048), 0.015, 0.013).min(cap(q, v(0., 0.078, 0.010), v(0., 0.138, 0.004), 0.017, 0.015)).min(cap(q, v(0., 0.072, -0.022), v(0., 0.118, -0.046), 0.015, 0.012)).min(cap(q, v(0., 0.084, 0.042), v(0., 0.084, -0.030), 0.012, 0.012));
    put(&mut best, comb, ACC);
    put(&mut best, cap(a, v(0.008, -0.040, 0.066), v(0.013, -0.070, 0.064), 0.0075, 0.0125), ACC);
    best
}
fn teddy(h: &Head, q: V, a: V) -> (f32, u8) {
    let fl = 0.0030 * noise(q * 170.);
    let mut d = (q - v(0., 0.002, -0.004)).len() - 0.087 - fl;
    let ear = (a - v(0.066, 0.072, -0.006)).len() - 0.034 - fl;
    d = smin(d, ear.max(-((a - v(0.066, 0.072, 0.028)).len() - 0.022)), 0.008);
    let mut best = (d, SKIN);
    put(&mut best, (a - v(0.064, 0.070, 0.012)).len() - 0.020, ACC);
    let muzzle = ell(q - v(0., -0.024, 0.070), v(0.036, 0.030, 0.030));
    put(&mut best, muzzle, ACC);
    put(&mut best, ell(q - v(0., -0.010, 0.100), v(0.014, 0.010, 0.008)), MAW);
    mouth(h, q, a, -0.033, 0.099, 0.017, MAW, &mut best);
    eyes(h, a, q, h.d.s[10], 0.85, true, SKIN, &mut best);
    best
}
fn bunny(h: &Head, q: V, a: V) -> (f32, u8) {
    let fl = 0.0022 * noise(q * 150.);
    let mut d = ell(q - v(0., -0.004, -0.002), v(0.078, 0.076, 0.072)) - fl;
    // ears sway with the wind and droop when sad
    let tip = v(0.046, 0.198 - 0.05 * h.tear, -0.020) + h.blow * 0.04;
    let ear = cap(v(a.0, a.1, a.2 * 1.9), v(0.028, 0.060, -0.008), v(tip.0, tip.1, tip.2 * 1.9), 0.017, 0.026);
    let cut = cap(a, v(0.030, 0.085, 0.012), v(tip.0 - 0.002, tip.1 - 0.014, tip.2 + 0.020), 0.008, 0.012);
    d = smin(d, ear * 0.6, 0.008);
    let mut best = (d, SKIN);
    put(&mut best, cut, ACC);
    put(&mut best, (a - v(0.016, -0.028, 0.062)).len() - 0.021, SKIN);
    put(&mut best, ell(q - v(0., -0.012, 0.083), v(0.0095, 0.0070, 0.006)), ACC);
    mouth(h, q, a, -0.040, 0.076, 0.015, MAW, &mut best);
    if h.mouth < 0.15 { put(&mut best, rbx(q - v(0., -0.049, 0.070), v(0.0085, 0.008, 0.004), 0.0015), TOOTH) }
    eyes(h, a, q, h.d.s[10], 1., true, SKIN, &mut best);
    best
}

pub fn head(h: &Head, p: V, q: V) -> (f32, u8) {
    let nk = cap(p, h.pos - h.u * (0.050 * h.s) - h.f * (0.008 * h.s), h.neck, h.nr * 1.1, h.nr * 1.2);
    let b = q.len() - 0.245;
    if b > 0.05 { return if nk < b * h.s { (nk, SKIN) } else { (b * h.s, SKIN) } }
    let a = v(q.0.abs(), q.1, q.2);
    let mut best = match h.d.toy { HEN => hen(h, q, a), TEDDY => teddy(h, q, a), BUNNY => bunny(h, q, a), _ => human(h, q, a) };
    let (my, mz) = match h.d.toy { HEN => (-0.024, 0.090), TEDDY => (-0.033, 0.099), BUNNY => (-0.042, 0.076), _ => (h.d.s[13].0, h.d.s[13].1) };
    bite(h.d.bite, q, my, mz, &mut best);
    best.0 = smin(best.0, nk / h.s, 0.012);
    (best.0 * h.s * 0.85, best.1)
}
/// The numbers of a face that the painter and the hats read: eye and mouth places, skull size.
pub fn shape(mut s: Shape, kind: u8) -> Shape {
    s[0] = v(0., 0.006, 0.);
    s[1] = v(0.090, 0.090, 0.084);
    let (eye, mouth) = match kind { HEN => (v(0.034, 0.014, 0.056), v(-0.024, 0.090, 0.018)), TEDDY => (v(0.031, 0.020, 0.069), v(-0.033, 0.099, 0.017)), BUNNY => (v(0.030, 0.008, 0.059), v(-0.040, 0.076, 0.015)), _ => (v(0.031, 0.008, 0.066), v(-0.040, 0.0775, 0.021)) };
    s[10] = eye;
    s[13] = mouth;
    s[7] = v(-0.012, 0.085, 0.01);
    s
}
