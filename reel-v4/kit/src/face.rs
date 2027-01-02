//! One face that covers child to elder, woman to man, human to monster, by blending measured shapes.
//! Head space: x to the character's left, y up, z forward, before `Head::s`.
use reelcore::m::*;

/// Material codes a head answers with; `Stage::material` turns them into colours.
pub const SKIN: u8 = 255;
pub const HAIR: u8 = 254;
pub const EYE: u8 = 253;
pub const MAW: u8 = 252;
pub const LIP: u8 = 251;
pub const TOOTH: u8 = 250;
/// Extra parts of toy and animal heads: the two colours of their own, a thing in the mouth, sweets.
pub const ACC: u8 = 249;
pub const ACC2: u8 = 248;
pub const ITEM: u8 = 247;
pub const CANDY: u8 = 246;

/// 18 rows, see `row` below.
pub type Shape = [V; 18];
#[allow(dead_code)]
mod row { pub const SKULL_C: usize = 0; pub const SKULL_R: usize = 1; pub const JAW_C: usize = 2; pub const JAW_R: usize = 3; pub const CHEEK_C: usize = 4; pub const CHEEK_R: usize = 5;
    /// (y, z, radius)
    pub const NOSE_TOP: usize = 6; pub const NOSE_TIP: usize = 7; pub const NOSTRIL: usize = 8;
    /// (nostril radius, hole radius, brow ridge radius)
    pub const NOSE_R: usize = 9; pub const EYE_C: usize = 10;
    /// (ball, lid, half width)
    pub const EYE_R: usize = 11;
    /// (half height, socket z, socket radius)
    pub const EYE_H: usize = 12;
    /// (y, z, half width)
    pub const MOUTH: usize = 13;
    /// (upper lip, lower lip, jowl)
    pub const LIPS: usize = 14; pub const EAR: usize = 15;
    /// (ear size, eyebrow y, eyebrow thickness)
    pub const EAR_S: usize = 16;
    /// (jaw softness, cheek softness, eye rim)
    pub const SOFT: usize = 17; }
use row::*;
const CHILD: Shape = [v(0., 0.030, -0.008), v(0.079, 0.090, 0.094), v(0., -0.035, 0.022), v(0.048, 0.041, 0.052), v(0.036, -0.013, 0.044), v(0.030, 0.027, 0.029), v(0.016, 0.082, 0.004), v(-0.006, 0.0892, 0.006), v(0.005, -0.008, 0.0874), v(0.004, 0.0012, 0.), v(0.033, 0.021, 0.070), v(0.0180, 0.0205, 0.0190), v(0.0112, 0.105, 0.022), v(-0.032, 0.084, 0.0122), v(0.00253, 0.00275, 0.), v(0.076, 0., -0.010), v(0.80, 0.046, 0.0009), v(0.042, 0.030, 0.024)];
const WOMAN: Shape = [v(0., 0.033, -0.010), v(0.0770, 0.0915, 0.0950), v(0., -0.044, 0.0245), v(0.0440, 0.0460, 0.0505), v(0.038, -0.0145, 0.0475), v(0.0265, 0.0215, 0.0265), v(0.016, 0.0830, 0.0044), v(-0.0125, 0.0955, 0.0064), v(0.0068, -0.0148, 0.0905), v(0.0048, 0.0020, 0.), v(0.0325, 0.0145, 0.0700), v(0.0172, 0.0196, 0.0186), v(0.0094, 0.1045, 0.0215), v(-0.0440, 0.0835, 0.0172), v(0.0026, 0.0034, 0.), v(0.0750, -0.002, -0.010), v(0.90, 0.0385, 0.0013), v(0.045, 0.028, 0.0230)];
const MAN: Shape = [v(0., 0.033, -0.011), v(0.0775, 0.0920, 0.0960), v(0., -0.0510, 0.0255), v(0.0505, 0.0520, 0.0540), v(0.041, -0.0140, 0.0500), v(0.0240, 0.0190, 0.0250), v(0.018, 0.0835, 0.0056), v(-0.0175, 0.1015, 0.0082), v(0.0088, -0.0205, 0.0925), v(0.0062, 0.0026, 0.0070), v(0.0320, 0.0100, 0.0700), v(0.0160, 0.0183, 0.0174), v(0.0081, 0.1030, 0.0205), v(-0.0530, 0.0843, 0.0205), v(0.0024, 0.0034, 0.), v(0.0750, -0.003, -0.011), v(1.00, 0.0300, 0.0023), v(0.045, 0.024, 0.0218)];
const GRANNY: Shape = [v(0., 0.033, -0.012), v(0.0765, 0.090, 0.095), v(0., -0.050, 0.026), v(0.046, 0.049, 0.052), v(0.040, -0.014, 0.050), v(0.025, 0.019, 0.026), v(0.018, 0.083, 0.0058), v(-0.017, 0.101, 0.0090), v(0.0098, -0.0205, 0.0915), v(0.0072, 0.0030, 0.0055), v(0.0320, 0.0085, 0.0700), v(0.0156, 0.0179, 0.0168), v(0.0082, 0.102, 0.0205), v(-0.0535, 0.0835, 0.0178), v(0.0033, 0.0040, 0.021), v(0.0745, -0.004, -0.010), v(1.02, 0.0290, 0.0014), v(0.045, 0.026, 0.0215)];
const GRANDPA: Shape = [v(0., 0.034, -0.012), v(0.0745, 0.092, 0.096), v(0., -0.052, 0.026), v(0.049, 0.056, 0.056), v(0.042, -0.012, 0.053), v(0.023, 0.017, 0.025), v(0.020, 0.084, 0.0065), v(-0.021, 0.108, 0.0105), v(0.0105, -0.0245, 0.094), v(0.0085, 0.0036, 0.0088), v(0.0315, 0.0065, 0.0715), v(0.0148, 0.0170, 0.0158), v(0.0077, 0.103, 0.019), v(-0.0600, 0.0845, 0.0215), v(0.0044, 0.0052, 0.014), v(0.0750, -0.002, -0.012), v(1.06, 0.0300, 0.0026), v(0.045, 0.022, 0.0210)];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Do { Bald, Buzz, Short, Neat, Curly, Bob, Long, Bun, Tail, Plaits, Spiky, Messy, Hood, LowBun, Locks }
/// Hair made of separate locks, each following its own curve. Lengths are metres; see "Hair" in FILM.md.
#[derive(Clone, Copy)]
pub struct Locks { pub length: f32, pub count: u32, pub curl: f32, pub thick: f32, pub part: f32, pub fringe: f32, pub lift: f32 }
impl Default for Locks { fn default() -> Locks { Locks { length: 0.14, count: 70, curl: 0., thick: 1., part: 0.35, fringe: 0., lift: 0.3 } } }
pub const DOS: [&str; 15] = ["bald", "buzz", "short", "neat", "curly", "bob", "long", "bun", "ponytail", "plaits", "spiky", "messy", "covered", "low_bun", "locks"];
pub fn hairdo(i: usize) -> Do { [Do::Bald, Do::Buzz, Do::Short, Do::Neat, Do::Curly, Do::Bob, Do::Long, Do::Bun, Do::Tail, Do::Plaits, Do::Spiky, Do::Messy, Do::Hood, Do::LowBun, Do::Locks][i] }
#[derive(Clone)]
pub struct Def { pub aarav: bool, pub part1: bool, pub beard_full: f32, pub brow_bushy: f32, pub hair_rough: f32, pub s: Shape, pub wrinkle: f32, pub gaunt: f32, pub hair: Do, pub beard: f32, pub tache: f32, pub glasses: bool, pub fangs: f32, pub skin: V, pub hairc: V, pub iris: V, pub white: V, pub glow: f32, pub lip: V, pub rot: f32, pub nose: f32, pub old: f32, pub teeth: u8, pub pupil: f32, pub natural: bool,
    /// see `toy`: 0 = an ordinary face
    pub toy: u8, pub bite: u8, pub acc: [V; 2],
    /// helmets, hoods and masks; and how much glowing eyes light what is round them
    pub gear: Vec<crate::headgear::Gear>, pub eye_light: f32, pub more: More, pub locks: Locks }
/// Finer face controls. All zero = the face as its age and sex give it.
#[derive(Clone, Copy, Default)]
pub struct More { pub brow_tilt: f32, pub lids: f32, pub eye_tilt: f32, pub cheekbones: f32, pub chin: f32, pub chin_out: f32, pub bridge: f32, pub ear_out: f32, /// forehead, frown, eyes, mouth
    pub lines: [f32; 4] }
#[derive(Clone)]
pub struct Head { pub amber: f32, pub pos: V, pub r: V, pub u: V, pub f: V, pub s: f32, pub neck: V, pub nr: f32, pub open: f32, pub gaze: V, pub brow: f32, pub mouth: f32, pub jaw: f32, pub smile: f32, pub tear: f32, pub round: f32, pub blow: V, /// helmets stay on this side of the plane (the wearer's collar): dot(n, q) + d >= 0
    pub floor: (V, f32), pub d: std::sync::Arc<Def> }

/// Face for an age (years) and `man` 0..1.
pub fn shape(age: f32, man: f32) -> Shape {
    let l = |a: &Shape, b: &Shape, t: f32| { let mut o = *a; for i in 0..18 { o[i] = mixv(a[i], b[i], t) } o };
    let grown = l(&WOMAN, &MAN, man);
    if age < 24. { l(&CHILD, &grown, ss(8., 22., age)) } else { l(&grown, &l(&GRANNY, &GRANDPA, man), ss(38., 72., age)) }
}
impl Head {
    #[inline(always)]
    pub fn local(&self, p: V) -> V { let q = p - self.pos; v(q.dot(self.r), q.dot(self.u), q.dot(self.f)) * (1. / self.s) }
    pub fn world(&self, q: V) -> V { self.pos + (self.r * q.0 + self.u * q.1 + self.f * q.2) * self.s }
    pub fn eye(&self) -> V { self.d.s[EYE_C] }
    pub fn mouth_at(&self) -> V { v(0., self.d.s[MOUTH].0, self.d.s[MOUTH].1) }
}
/// Cuts a soft fold between two points: `w` width, `k` depth. Depth into the face counts little, so a crease follows the surface.
#[inline(always)]
fn fold(a: V, p0: V, p1: V, w: f32, k: f32) -> f32 {
    let z = |q: V| v(q.0, q.1, q.2 * 0.2);
    let d = cap(z(a), z(p0), z(p1), 0., 0.) / w;
    if d > 3. { 0. } else { k * (-d * d).exp() }
}
/// Outer ear: rim, inner fold, bowl, small front flap and lobe. `e`: x outward, y up, z forward.
fn ear(e: V, s: f32) -> f32 {
    let q = e * (1. / s);
    if q.len() > 0.075 { return (q.len() - 0.045) * s }
    let q = v(q.0 + q.2 * 0.42, q.1, q.2 + q.1 * 0.16);
    let egg = 1. - 0.22 * sat(-q.1 / 0.03);
    let l = |ru: f32, rv: f32, oy: f32, oz: f32| { let (u, w) = ((q.2 - oz) / (ru * egg), (q.1 - oy) / rv); ((u * u + w * w).sqrt() - 1.) * ru.min(rv) * 1.15 };
    let plate = smax(l(0.0165, 0.0275, 0., 0.), (q.0 - 0.001).abs() - 0.0030, 0.003);
    let front_low = ss(0.002, 0.012, q.2) * ss(0.006, -0.010, q.1);
    let rim = (l(0.0165, 0.0275, 0., 0.).powi(2) + (q.0 - 0.0035).powi(2)).sqrt() - 0.0033 + 0.006 * front_low;
    let anti = (l(0.0100, 0.0175, -0.001, 0.001).powi(2) + (q.0 - 0.0030).powi(2)).sqrt() - 0.0024 + 0.008 * ss(0.000, 0.007, q.2);
    let bowl = ell(q - v(0.004, -0.0035, 0.0025), v(0.0062, 0.0115, 0.0085));
    let trag = cap(q, v(0.0030, -0.0010, 0.0135), v(0.0050, -0.0065, 0.0110), 0.0038, 0.0030);
    let lobe = ell(q - v(0.0015, -0.0285, 0.0045), v(0.0050, 0.0088, 0.0078));
    let mut d = smin(plate, rim, 0.004);
    d = smin(d, anti, 0.003);
    d = smax(d, -bowl, 0.003);
    d = smin(d, trag, 0.003);
    d = smin(d, lobe, 0.006);
    d * s * 0.8
}
/// Radius around `pos` that holds the head with any hair it carries itself.
pub fn ball(h: &Head) -> f32 { let worn = h.d.gear.iter().map(|g| g.reach * h.s + 0.02).fold(0., f32::max); worn.max(bare_ball(h)) }
fn bare_ball(h: &Head) -> f32 { if h.d.toy != 0 { return 0.262 * h.s + 0.02 } if h.d.bite != 0 { return 0.24 * h.s + 0.02 } (0.20 + 0.075 * h.jaw + if matches!(h.d.hair, Do::Bob | Do::Hood) { 0.035 } else { 0. }) * h.s + 0.02 }

pub fn head(h: &Head, p: V) -> (f32, u8) {
    if h.d.part1 || h.d.aarav { return dada_part1(h,p) }
    let q = h.local(p);
    if h.d.toy != 0 { return crate::toy::head(h, p, q) }
    let nk = cap(p, h.pos - h.u * (0.05 * h.s) - h.f * (0.018 * h.s), h.neck, h.nr, h.nr * 1.15);
    let b = q.len() - (0.19 + 0.03 * h.d.beard_full) - 0.05 * h.jaw;
    // headgear reaches further than the head (the bare sum above is left as it was, so old pictures don't move)
    let b = if h.d.gear.is_empty() { b } else { h.d.gear.iter().map(|g| q.len() - g.reach).fold(b, f32::min) };
    if b > 0.06 { return if nk < b * h.s { (nk, SKIN) } else { (b * h.s, SKIN) } }
    let (mut d, mut m) = if h.d.gear.is_empty() { skin(h, q, nk / h.s) } else { crate::headgear::wear(h, q, || skin(h, q, nk / h.s)) };
    if h.d.bite != 0 { let mut b = (d, m); crate::toy::bite(h.d.bite, q, h.d.s[13].0, h.d.s[13].1, &mut b); (d, m) = b }
    let step = if h.d.beard_full + h.d.brow_bushy + h.d.hair_rough > 0. { 0.46 } else { 0.85 };
    (d * h.s * step, m)
}
fn skin(h: &Head, q: V, nk: f32) -> (f32, u8) {
    let g = &*h.d;
    let s = &g.s;
    let a = v(q.0.abs(), q.1, q.2);
    let sm = h.smile;
    let up = sm.max(0.);
    let j = h.jaw;
    let old = g.wrinkle;
    let mut m = SKIN;
    let mut d = ell(q - s[SKULL_C], s[SKULL_R]);
    let drop = 0.35 * h.mouth * 0.010 + 0.066 * j;
    let jc = s[JAW_C] + v(0., -drop, -0.014 * j);
    d = smin(d, ell(q - jc, s[JAW_R]), s[SOFT].0);
    d = smin(d, ell(a - s[CHEEK_C] - v(0.002 * up, 0.005 * up, 0.), s[CHEEK_R] + v(0., 0., 0.003 * up)), s[SOFT].1);
    if g.gaunt > 0. { d = smax(d, -((a - v(0.056, -0.044 - 0.03 * j, 0.062)).len() - 0.021 * g.gaunt), 0.022) }
    if s[LIPS].2 > 0.003 { d = smin(d, ell(a - v(0.033, -0.056 - 0.5 * drop, 0.034), v(s[LIPS].2, s[LIPS].2, 0.028)), 0.020) }
    if s[NOSE_R].2 > 0.002 { let y = s[EYE_C].1 + 0.0195; d = smin(d, cap(a, v(0.045, y - 0.001, s[EYE_C].2 - 0.002), v(0.013, y + 0.005 * h.brow, s[EYE_C].2 + 0.0145), s[NOSE_R].2, s[NOSE_R].2), 0.020) }
    // nose
    let (n0, n1) = (s[NOSE_TOP], s[NOSE_TIP]);
    let k = g.nose;
    d = smin(d, cap(q, v(0., n0.0, n0.1), v(0., n1.0, n1.1 + 0.012 * (k - 1.)), n0.2 * k.sqrt(), n1.2 * k), 0.013);
    d = smin(d, (a - v(s[NOSTRIL].0 * k, s[NOSTRIL].1, s[NOSTRIL].2)).len() - s[NOSE_R].0 * k, 0.008);
    if d.abs() < 0.01 { d = smax(d, -((a - v(s[NOSTRIL].0 * 0.55, s[NOSTRIL].1 - 0.0062, s[NOSTRIL].2 + 0.0045)).len() - s[NOSE_R].1), 0.0035) }
    let more = &g.more;
    if more.bridge > 0. { let y = mix(n0.0, n1.0, 0.36); let z = mix(n0.1, n1.1, 0.36) + 0.003; d = smin(d, ell(q - v(0., y, z), v(0.0055, 0.012, 0.0065) * (0.75 + 0.55 * more.bridge)), 0.006) }
    if more.cheekbones > 0. { d = smin(d, ell(a - v(0.046, -0.006, 0.054), v(0.017, 0.010, 0.015) * (0.7 + 0.6 * more.cheekbones)), 0.014 - 0.006 * more.cheekbones.min(1.)) }
    if more.chin != 0. || more.chin_out != 0. { let k = 1. + 0.45 * more.chin; d = smin(d, ell(q - v(0., jc.1 - s[JAW_R].1 + 0.017, jc.2 + s[JAW_R].2 - 0.018 + 0.010 * more.chin_out), v(0.021, 0.0155, 0.0165) * k), 0.012) }
    // eyes
    let ec = s[EYE_C];
    d = smax(d, -((a - v(ec.0, ec.1, s[EYE_H].1)).len() - s[EYE_H].2), 0.016);
    let e = a - ec;
    let el = e.len();
    let (ball, lid_r, hw) = (s[EYE_R].0, s[EYE_R].1, s[EYE_R].2);
    let ww = 1. - (e.0 / hw).powi(2);
    // a smile lifts the lower lid a little, worry tilts the opening
    let hi = s[EYE_H].0 * 0.90 * h.open * ww.max(0.).powf(0.50) * (1. - 0.38 * more.lids);
    let mid = 0.16 * more.eye_tilt * (a.0 - ec.0) - 0.0016 * more.lids + -0.0010 * sat(2. - h.open) + 0.0006 - 0.0035 * sat(1. - h.open) + 0.0012 * up + 0.05 * (0.032 - a.0) * h.brow.clamp(-1., 1.) * 0.6;
    let gap = ((e.1 - mid).abs() - hi).max(e.0.abs() - hw);
    let mut eye = 1f32;
    if h.open > 0.02 {
        d = smin(d, smax(el - lid_r, -gap, 0.0022), 0.007);
        d = smax(d, -gap.max(-(e.2 - 0.004)).max(el - s[SOFT].2), 0.0015);
        eye = el - ball;
    } else {
        d = smin(d, el - lid_r, 0.007);
        let seam = (e.1 - mid + 0.0020 * ww).abs();
        if e.0.abs() < hw && e.2 > 0. { d += 0.0016 * ss(0.0022, 0., seam) }
    }
    if more.lids > 0. { d = smin(d, cap(a, v(ec.0 - 0.012, ec.1 + 0.0105, ec.2 + 0.0150), v(ec.0 + 0.014, ec.1 + 0.0065, ec.2 + 0.0040), 0.0036 * more.lids, 0.0042 * more.lids), 0.007) }
    let l = more.lines;
    if (l[0] > 0. || l[1] > 0. || l[2] > 0. || l[3] > 0.) && d.abs() < 0.012 {
        if l[0] > 0. { for (y, k) in [(0.046f32, 0.8f32), (0.0555, 1.), (0.065, 0.7)] { d += fold(v(q.0, q.1 - 0.0022 * (q.0 * 95.).cos(), q.2), v(-0.032, y, 0.080), v(0.032, y, 0.080), 0.0016, 0.0010 * k * l[0]) * ss(0.036, 0.020, a.0) } }
        if l[1] > 0. { for x in [0.0048f32, 0.011] { d += fold(a, v(x, ec.1 + 0.031, 0.092), v(x * 0.7, ec.1 + 0.011, 0.090), 0.0013, 0.0010 * l[1]) } }
        if l[2] > 0. { for (y, n) in [(0.014f32, 0.010f32), (0.0075, 0.014), (0.001, 0.012)] { d += fold(a, v(0.0525, y * 0.7 + 0.002, 0.064), v(0.0525 + n, y * 1.9 - 0.006, 0.050), 0.0012, 0.0010 * l[2]) }; d += fold(a, v(ec.0 - 0.012, ec.1 - 0.018, 0.090), v(ec.0 + 0.014, ec.1 - 0.017, 0.084), 0.0017, 0.0009 * l[2]) }
        if l[3] > 0. { d += fold(a, v(0.0165, -0.018, 0.095), v(0.0300, -0.046, 0.080), 0.0028, 0.0018 * l[3]); d += fold(a, v(0.0300, -0.046, 0.080), v(0.0295, -0.068, 0.068), 0.0022, 0.0011 * l[3]) }
    }
    if old > 0.05 {
        // heavy lid, bags and lines
        d = smin(d, cap(a, v(ec.0 - 0.014, ec.1 + 0.013, ec.2 + 0.015), v(ec.0 + 0.015, ec.1 + 0.008, ec.2 + 0.0015), 0.0036 * old, 0.0036 * old), 0.009);
        d = smin(d, cap(a, v(ec.0 - 0.010, ec.1 - 0.0175, ec.2 + 0.016), v(ec.0 + 0.011, ec.1 - 0.0145, ec.2 + 0.0045), 0.0030 * old, 0.0026 * old), 0.008);
        if d.abs() < 0.012 {
            d += fold(a, v(0.0165, -0.018, 0.095), v(0.0300, -0.046, 0.080), 0.0021, 0.0032 * old);
            d += fold(a, v(0.0300, -0.046, 0.080), v(0.0300, -0.066, 0.068), 0.0018, 0.0018 * old);
            for (y, l) in [(0.014f32, 0.010f32), (0.0075, 0.013), (0.001, 0.011)] { d += fold(a, v(0.0525, y * 0.7 + 0.002, 0.064), v(0.0525 + l, y * 1.9 - 0.006, 0.050), 0.0010, 0.0014 * old * (1. + 0.6 * up)) }
            for (y, k) in [(0.052f32, 1f32), (0.0615, 0.8)] { d += fold(v(q.0, q.1 - 0.0022 * (q.0 * 95.).cos(), q.2), v(-0.030, y, 0.079), v(0.030, y, 0.079), 0.0013, 0.0012 * k * old) * ss(0.034, 0.018, a.0); }
            d += 0.0006 * old * (noise(q * 75.) - 0.5);
        }
    }
    if h.brow < -0.2 && d.abs() < 0.01 { for x in [0.0045f32, 0.010] { d += fold(a, v(x, ec.1 + 0.030, 0.092), v(x * 0.7, ec.1 + 0.012, 0.090), 0.0012, 0.0014 * -h.brow) } }
    if h.brow > 0.5 && d.abs() < 0.01 { for y in [0.052f32, 0.061] { d += fold(v(q.0, q.1 - 0.0022 * (q.0 * 95.).cos(), q.2), v(-0.026, y, 0.081), v(0.026, y, 0.081), 0.0013, 0.0009 * h.brow) } }
    if g.rot > 0. && d.abs() < 0.009 { d += g.rot * (0.0022 * (noise(q * 85.) - 0.5) + 0.0040 * (noise(q * 31.) - 0.5) + 0.0010 * (noise(q * 190.) - 0.5)) }
    // mouth
    let (my, mz) = (s[MOUTH].0 - 0.037 * j, s[MOUTH].1 - 0.006 * j);
    let w = s[MOUTH].2 * (1. + 0.75 * up * (0.0185 / s[MOUTH].2).min(1.5) - 0.10 * sm.min(0.).abs() - 0.18 * h.mouth * (1. - up)) * (1. + 0.25 * j) * (1. - 0.34 * h.round);
    let y = q.1 - my - sm * mix(13., 7., sat((s[MOUTH].2 - 0.011) / 0.01)) * a.0 * a.0 + 0.0014 * sm;
    let z = q.2 + q.0 * q.0 * 6.5;
    let (lu, ll) = (s[LIPS].0, s[LIPS].1);
    let op = h.mouth;
    if j < 0.15 {
        let ul = cap(v(a.0, y, z), v(0., lu * 0.95 + op * 0.0022, mz - 0.0022), v(w * 0.94, 0.0006, mz - 0.0062), lu, lu * 0.55);
        let lo = cap(v(a.0, y, z), v(0., -lu - op * 0.0118, mz - 0.0027), v(w * 0.84, -0.0012 - op * 0.003, mz - 0.0064), ll, ll * 0.55);
        let l = smin(ul, lo, 0.002);
        if l < d + 0.0016 { m = LIP }
        d = smin(d, l, 0.0075);
    }
    let open = 0.0005 + 0.0080 * op + 0.037 * j;
    let cav = ell(v(q.0, y + op * 0.0055, q.2 - mz + 0.004 * j), v(w * mix(0.88, 0.98, j), open, 0.0145 + 0.026 * j));
    if j >= 0.15 { let r = (cav.abs() - 0.0022).max(d - 0.0016); if r < d && q.2 > 0.03 { m = LIP } d = smin(d, r, 0.004) }
    if -cav > d - 0.0006 { m = MAW }
    d = smax(d, -cav, 0.002);
    let mut e_ = a - s[EAR];
    // an ear that stands out turns about its front edge
    if more.ear_out > 0. { e_.0 -= more.ear_out * (0.004 + 0.55 * (0.012 - e_.2).clamp(0., 0.04)) }
    d = smin(d, ear(e_, s[EAR_S].0), 0.006);
    d = smin(d, nk, 0.028);
    let mut best = (d, m);
    if (op > 0.25 || j > 0.1) && g.teeth > 0 {
        // teeth sit behind the upper lip
        let ty = open * 0.72 - op * 0.0055;
        let t = rbx(v(q.0, y - ty, q.2 - mz + 0.0075 + q.0 * q.0 * 9.), v(w * 0.62, 0.0026 + 0.003 * j, 0.0022), 0.0012);
        let t = if g.teeth == 2 { t.max(0.0021 - (q.0 + 0.0004).abs()) } else { t };
        if t < best.0 && g.fangs <= 0. { best = (t, TOOTH) }
    }
    if g.fangs > 0. && open > 0.004 {
        let per = 0.0062;
        let i = (q.0 / per).round().clamp(-(w / per).floor(), (w / per).floor());
        let x = q.0 - i * per;
        let edge = open * (1. - (i * per / (w * 1.02)).powi(2)).max(0.).sqrt();
        let len = (0.006 + 0.010 * hash(i as i32, 1, 9)) * g.fangs * (0.35 + 0.65 * sat(open / 0.02));
        for sg in [1f32, -1.] { let t = cap(v(x, y + op * 0.0055, q.2 - mz + 0.006 + q.0 * q.0 * 9.), v(0., sg * edge, 0.), v(0.0004, sg * (edge - len), 0.002), 0.0024, 0.0003); if t < best.0 { best = (t, TOOTH) } }
    }
    if eye < best.0 { best = (eye, EYE) }
    let lash = if g.natural { 1.35 + 0.35 * sat(e.0.abs() / hw) * if s[NOSE_R].2 < 0.004 { 1. } else { 0.3 } } else { 1. };
    if best.1 == SKIN && h.open > 0.05 && (e.1 - mid - hi - 0.0008).abs() < mix(0.0015, 0.0007, s[NOSE_R].2 / 0.008) * lash && e.0.abs() < hw * 0.98 && e.2 > 0.004 { best.1 = HAIR }
    if best.1 == SKIN && h.open <= 0.05 && (e.1 - mid + 0.0020 * ww).abs() < 0.0007 && e.0.abs() < hw * 0.95 && e.2 > 0.002 { best.1 = HAIR }
    // eyebrows: painted for children, raised hair for adults
    let by = s[EAR_S].1;
    let th = s[EAR_S].2;
    if th > 0.0002 && q.2 > 0.04 {
        let arch = by - 9. * (a.0 - 0.034).powi(2) + h.brow * (0.044 - a.0) * 0.26 + 0.0030 * h.brow.max(0.) + g.more.brow_tilt * (a.0 - 0.032) * 0.30;
        let t = th * ss(0.053, 0.040, a.0) * ss(0.011, 0.017, a.0);
        let bd = (q.1 - arch).abs() - t;
        if g.brow_bushy > 0. && (q.1-arch).abs() < 0.025 && a.0 < 0.07 {
            let tuft = noise(q*135.)*0.0026 + noise(v(q.0*410., q.1*150., q.2*250.))*0.0018;
            let taper = ss(0.055,0.033,a.0)*ss(0.009,0.016,a.0);
            let radius = (0.003 + tuft)*g.brow_bushy*taper;
            let band = smax(bd-radius + (0.0022-tuft)*0.6, (a.0-0.032).abs()-0.022, 0.004);
            let brow = smax(best.0-radius,band,0.004);
            if brow < best.0 { best = (brow, HAIR) }
        } else if bd < 0. && best.1 == SKIN && best.0.abs() < 0.004 { best = (best.0 - 0.0007 * sat(th / 0.0015), HAIR) }
    }
    // loose hair swings the way the blast goes, most at the tips
    let swing = ss(0.06, -0.08, q.1);
    let qh = q - h.blow * (0.075 * swing);
    hair(g, qh, v(qh.0.abs(), qh.1, qh.2), &mut best);
    if g.beard_full > 0. {
        // Fan the locks toward the chin, with finer channels inside each clump.
        let strand = q.0 * (1. + 0.22*ss(my, my-0.080, q.1));
        let grain = noise(v(strand*190.,q.1*43.,q.2*165.));
        let grooves = grain*0.006 + noise(q*60.)*0.006
            + 0.0017*noise(v(strand*455.,q.1*63.,q.2*405.))
            + 0.00065*(strand*1720. + q.2*530. + grain*3.).sin();
        let jaw = ell(q-v(0.,my-0.015,mz-0.052),v(0.060,0.061,0.060));
        let side = cap(a,v(0.049,my-0.003,0.038),v(0.067,0.003,0.006),0.018,0.007);
        let beard = smin(jaw,side,0.014) - grooves;
        let tuft = cap(v(a.0,y,z),v(0.002,0.012,mz+0.005),v(w*1.23,0.002,mz-0.003),0.008,0.006);
        let hair = smin(beard,tuft-grooves*0.55,0.008) + (1.-g.beard_full)*0.026;
        // Lip clearance follows the animated smile and lower lip.
        let gap = ell(v(q.0,y+op*0.006,0.),v(w+0.002,0.008+op*0.009,0.030));
        let coat = smax(hair,-gap,0.002);
        if coat < best.0 { best.1 = HAIR }
        best.0 = smin(best.0,coat,0.0015);
    } else if g.beard > 0. || g.tache > 0. {
        let n = noise(v(q.0 * 170., q.1 * 60., q.2 * 120.)) * 0.0022;
        if g.beard > 0. {
            let edge = ss(0.010, -0.002, q.1 - mix(my - 0.004, -0.012, ss(0.020, 0.066, a.0)) - 0.9 * (0.030 - q.2).max(0.) * ss(0.055, 0.070, a.0));
            let lipd = v(q.0 / (w + 0.006), y / (0.0085 + 0.010 * op), 0.).len();
            let t = (0.0040 * g.beard.min(1.) + 0.0140 * (g.beard - 1.).max(0.)) * edge * ss(0.95, 1.25, lipd) * ss(-0.088 - 0.030 * g.beard, -0.078 - 0.022 * g.beard, q.1) * ss(0.075, 0.069, a.0 + 0.4 * (q.1 + 0.02).max(0.)) * ss(-0.02, 0.012, q.2);
            if t > 0.0004 { let bd = d - t + n * edge; if bd < best.0 { best = (bd * 0.85, HAIR) } }
        }
        if g.tache > 0. {
            let my = my + lu + 0.0035;
            let t = cap(v(a.0, q.1, z), v(0.002, my + 0.0030, mz + 0.0065), v(w * 1.18, my - 0.0030 - 0.002 * g.tache, mz - 0.001), 0.0032 * g.tache, 0.0014) - n * 0.4;
            if t < best.0 { best = (t * 0.85, HAIR) }
        }
    }
    if g.glasses {
        let c = v(ec.0 + 0.0005, ec.1 - 0.003, ec.2 + 0.0315);
        let t = v(a.0 - c.0, q.1 - c.1, q.2 - c.2 + a.0 * 0.16);
        let ring = (((t.0 * t.0 + t.1 * t.1 * 1.10).sqrt() - 0.0238).powi(2) + t.2 * t.2).sqrt() - 0.0009;
        let bridge = cap(a, v(0., c.1 + 0.006, c.2 + 0.003), v(0.0098, c.1 + 0.0035, c.2 - 0.0012), 0.0009, 0.0009);
        let arm = cap(a, v(0.0555, c.1 + 0.0035, c.2 - 0.0085), v(0.0790, 0.0100, 0.0000), 0.0009, 0.0009);
        let gl = ring.min(bridge).min(arm);
        if gl < best.0 { best = (gl, MAW) }
    }
    best
}
/// Hair that moves with the skull. Long hanging parts are built from capsules in `person`.
fn hair(g: &Def, q: V, a: V, best: &mut (f32, u8)) {
    if g.hair == Do::Bald || g.hair == Do::Hood { return }
    let s = &g.s;
    let (thick, man) = match g.hair { Do::Buzz => (0.0022, 1f32), Do::Short => (0.0085, 1.), Do::Neat => (0.0085, 1.), Do::Curly => (0.019, 0.5), Do::Spiky => (0.008, 1.), Do::Messy => (0.015, 0.8), Do::Bob => (0.0095, 0.), Do::Locks => (0.0050, 0.9), _ => (0.0055, 0.) };
    let hb = ell(q - s[SKULL_C] - v(0., 0.004, -0.002), s[SKULL_R] + v(thick * 0.9, thick * 0.9, thick));
    if hb > 0.05 { let h = hb - 0.032; if h < best.0 { *best = (h, HAIR) } return }
    let n = match g.hair {
        Do::Buzz => 0.0012 * noise(q * 420.),
        Do::Curly => 0.0165 * noise(q * 62.) + 0.006 * noise(q * 130.),
        Do::Messy => { let f = v(q.0 * 62. + 5. * noise(q * 14.), q.1 * 24. + q.0 * 22., q.2 * 40.); 0.012 * noise(f) + 0.004 * noise(f * 2.7) }
        Do::Short | Do::Spiky => 0.0052 * noise(v(q.0 * 95. + q.2 * 40., q.1 * 28., q.2 * 34.)) + 0.0018 * noise(v(q.0 * 260., q.1 * 50., q.2 * 90.)),
        Do::Neat => { let f = (q.0 + 0.018).signum() * (q.0 + 0.018).abs().sqrt(); 0.0030 * noise(v(f * 40., q.2 * 90. + q.1 * 20., 3.)) + 0.0012 * (q.2 * 420. + q.0 * 60.).sin() + 0.004 * ss(0.004, 0., (q.0 + 0.030).abs()) * ss(-0.02, 0.03, q.2) }
        // under the locks: a close mat of hair, so no scalp shows between them
        Do::Locks => 0.0022 * noise(v(q.0 * 220., q.1 * 70., q.2 * 220.)),
        _ => 0.0030 * noise(v(q.0 * 140., q.1 * 30., q.2 * 60.)),
    };
    // hairline: high in front, down behind the ears
    let front = mix(0.076 - 0.47 * a.0, 0.071 - 0.16 * a.0 + 0.009 * ss(0.02, 0.0, a.0) - 0.012 * ss(0.030, 0.045, a.0), man);
    let mut cut = front - mix(0.64, 0.80, man) * (0.065 - q.2).max(0.) + 0.002 * (a.0 * 190.).sin();
    if man > 0.4 { cut = cut.max(mix(-0.2, -0.045, man) + 0.9 * (q.2 + 0.03).max(0.) * ss(0.045, 0.06, a.0) * 0.6) }
    if g.hair == Do::Short && g.hair_rough > 0. {
        let radial = q - s[SKULL_C];
        let p = radial * (0.10 / radial.len().max(0.05));
        let comb = p.0 + 0.18*p.2 + 0.09*p.1;
        let lock = noise(v(comb*136.,p.1*52.,p.2*56.));
        let fine = noise(v(comb*460.,p.1*152.,p.2*100.));
        let line = cut + 0.012 + 0.005*ss(0.018,0.046,a.0)
            + (fine-0.5)*0.006 + (lock-0.5)*0.005;
        let ear = a - s[EAR];
        let edge = (q.1-line).min(v(ear.2*1.4,ear.1,0.).len()-0.032);
        let fade = ss(0.,0.012,edge);
        let depth = mix(0.003,0.007,ss(0.025,0.085,p.1))
            + g.hair_rough*((lock-0.5)*0.0035 + (fine-0.5)*0.0023
                + 0.0006*(comb*1770. + lock*3.).sin());
        let hr = ell(radial,s[SKULL_R]) - depth*fade + 0.001*(1.-fade);
        if hr.max(-edge) < best.0 { *best = (hr.max(-edge), HAIR) }
        return
    }
    let mut hr = smax(hb - n, (cut - q.1) * 0.82, 0.009);
    if man < 0.5 && g.hair != Do::Curly { hr = hr.max((0.0017 - a.0).min(q.1 - 0.072)) }
    if g.hair == Do::Bob {
        // curtain to the chin, open at the face
        let cu = ell(q - v(0., -0.010, -0.018), v(0.092, 0.092, 0.092));
        let fl = (cu.abs() - 0.0085) - n * 0.8 - 0.0015 * (a.0.atan2(-q.2 + 0.02) * 46.).sin();
        let fc = (0.050 - a.0 - 0.6 * (0.02 - q.2).max(0.)).max(-0.2);
        let c2 = smax(smax(fl, fc, 0.01), (q.1 - 0.05).max(-0.082 - q.1 + 0.004 * (a.0 * 80.).sin()), 0.008);
        hr = smin(hr, c2, 0.012);
    }
    if hr * 0.8 < best.0 { *best = (hr * 0.8, HAIR) }
}

/// Part 1 scene.rs, specialized to Who::Dada.
fn dada_part1(h: &Head, p: V) -> (f32, u8) {
    let pw = p;
    let q = h.local(p);
    let b = q.len()-0.19;
    let nk = cap(pw, h.pos-h.u*0.05*h.s-h.f*0.018*h.s, h.neck, h.nr, h.nr*1.15);
    if b>0.06{return if nk<b*h.s{(nk, SKIN)}else{(b*h.s, SKIN)}}
    let a = v(q.0.abs(), q.1, q.2);
    let smile = sat(h.smile);
    let mut d = ell(q-v(0., 0.034, -0.012), v(0.0745, 0.092, 0.096));
    d = smin(d, ell(q-v(0., -0.052, 0.026), if h.d.aarav { v(0.052,0.056,0.058) } else { v(0.049, 0.056, 0.056) }), 0.045);
    d = smin(d, ell(a-v(0.043, -0.012+0.003*smile, 0.052), v(0.022, 0.015, 0.024)), 0.03);
    if !h.d.aarav {d = smax(d, -((a-v(0.056, -0.046, 0.062)).len()-0.014), 0.03);
    }
    d = smin(d, cap(a, v(0.046, 0.026+h.brow*0.004, 0.070), v(0.013, 0.025-h.brow*0.005, 0.086), 0.009, 0.009), 0.02);
    // nose
    let ns = 1f32;
    d = smin(d, cap(q, v(0., 0.020, 0.084), v(0., -0.021, 0.084+0.024*ns), 0.0065, 0.0105*ns.max(0.7)), 0.016);
    d = smin(d, (a-v(0.0105, -0.0245, 0.089+0.005*ns)).len()-0.0085*ns, 0.010);
    d = smax(d, -((a-v(0.0058, -0.0325, 0.096+0.004*ns)).len()-0.0036), 0.004);
    // sockets, eyeballs, lids
    let ec = v(0.0315, 0.0065, 0.0715);
    d = smax(d, -((a-v(0.032, 0.007, 0.103)).len()-0.019), 0.016);
    let e = a-ec;
    let el = e.len();
    let eye = el-0.0148;
    let lid = el-0.0170;
    let ww = 1.-(e.0/0.0158).powi(2);
    let hi = 0.0095*h.open*ww.max(0.).sqrt();
    let lift = hi*0.15*smile;
    let gap = ((e.1-0.0006-lift).abs()-hi+lift).max(e.0.abs()-0.0158);
    let lid = smax(lid, -gap, 0.0022);
    d = smin(d, lid, 0.007);
    d = smax(d, -gap.max(-(e.2-0.004)).max(el-0.021), 0.0015);
    // mouth
    let rise = smile*0.006*ss(0.004, 0.020, a.0);
    let my = -0.0590+rise;
    let wide = 0.003*smile;
    let mz = 0.086;
    let cv = q.0*q.0*6.5;
    let mut m = SKIN;
    {
        let up = cap(v(a.0, q.1, q.2+cv), v(0., my+0.0042+h.mouth*0.002, mz-0.0015), v(0.020+wide, my+0.0012, mz-0.006), 0.0055, 0.0025);
        let lo = cap(v(a.0, q.1, q.2+cv), v(0., my-0.0052-h.mouth*0.012, mz-0.002), v(0.018+wide, my-0.002-h.mouth*0.004, mz-0.0065), 0.0062, 0.003);
        let l = smin(up, lo, 0.002);
        if l<d+0.001{m = LIP}
        d = smin(d, l, 0.006);
        d = smax(d, -(ell(q-v(0., my-h.mouth*0.006, mz), v(0.017+wide, 0.0009+h.mouth*0.008, 0.014))), 0.002);
    }
    // ears
    let er = a-v(0.0755, -0.002, -0.012);
    let ear = ell(v(er.0-er.2*-0.25, er.1, er.2), v(0.0075, 0.029, 0.018));
    let ear = smax(ear, -(ell(er-v(0.007, 0.002, 0.003), v(0.006, 0.019, 0.011))), 0.004);
    d = smin(d, ear*1., 0.009);
    if !h.d.aarav {// skin folds
        d+=0.0011*((q.1*430.+(a.0*60.).sin()*1.3).sin())*ss(0.035, 0.055, q.1)*ss(0.06, 0.09, q.2)+0.0012*((a.0*300.+q.1*380.).sin())*ss(0.045, 0.055, a.0)*ss(0.03, 0.0, (q.1-0.005).abs())*ss(0.03, 0.05, q.2);
    }
    d = smin(d, nk/h.s, 0.028);
    let mut best = (d, m);
    if eye<best.0{best = (eye, EYE)}
    if h.d.aarav {
        let far=ell(q-v(0.,0.040,-0.016),v(0.086,0.100,0.105));if far>0.045{let e=far-0.03;if e<best.0{best=(e,HAIR)}return(best.0*h.s*0.85,best.1)}let n=noise(v(q.0*150.+q.1*30.,q.1*26.,q.2*46.))*0.012+noise(q*38.)*0.012;let cut=0.052-0.42*(0.075-q.2).max(0.)-n*0.9;let mut hr=ell(q-v(0.,0.040,-0.016),v(0.086,0.100,0.105))-n+0.006;hr=smax(hr,(cut-q.1)*0.8,0.012);
   for(x0,x1,y1)in[(-0.045f32,-0.052f32,0.036f32),(-0.022,-0.032,0.028),(0.004,-0.012,0.030),(0.028,0.012,0.037),(0.05,0.044,0.040)]{hr=smin(hr,cap(q,v(x0,0.105,0.064),v(x1,y1,0.098-x1.abs()*0.32),0.014,0.0025)-n*0.12,0.012);}
   if hr<best.0{best=(hr*0.75,HAIR)}let eb=cap(a,v(0.049,0.0275+h.brow*0.003,0.073),v(0.016,0.0275-h.brow*0.006,0.0925),0.0022,0.0042)+0.0012*noise(q*500.);if eb<best.0{best=(eb,HAIR)}
        return (best.0*h.s*0.85,best.1)
    }
    let far = ell(q-v(0., 0.036, -0.016), v(0.0815, 0.096, 0.1005)).min(ell(q-v(0., -0.066, 0.036), v(0.0585, 0.066, 0.062)));
    if far>0.04{
        let e = far-0.025;
        if e<best.0{best = (e, HAIR)}
        return(best.0*h.s*0.85, best.1)
    }
    let n = noise(v(q.0*210., q.1*52., q.2*210.))*0.007+noise(q*60.)*0.006;
    let mut br = ell(q-v(0., -0.072, 0.034), v(0.0585, 0.062, 0.062))-n+0.003;
    br = smax(br, q.1+0.034+0.0-(a.0-0.035).max(0.)*2.2, 0.008);
    br = smax(br, -(ell(q-v(0., -0.0605+rise, 0.092), v(0.0215+wide, 0.0075+0.008*h.mouth, 0.03))), 0.006);
    let mu = cap(v(a.0, q.1, q.2+cv), v(0.003, -0.0445, 0.0965), v(0.030, -0.058+rise, 0.083), 0.0068, 0.004)-n*0.35+0.001;
    br = smin(br, mu, 0.006);
    let hr = smax(ell(q-v(0., 0.036, -0.016), v(0.0815, 0.096, 0.1005))-n*0.8+0.003, 0.070-0.95*(0.052-q.2).max(0.)-q.1-n, 0.008);
    let eb = cap(a, v(0.050, 0.0285, 0.074), v(0.015, 0.0265, 0.0935), 0.003, 0.005)-0.002*noise(q*400.);
    let w = br.min(hr).min(eb);
    if w<best.0{best = (w*0.8, HAIR)}
    (best.0*h.s*0.85, best.1)
}
