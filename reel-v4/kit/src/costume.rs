//! Costumes built from data: shapes fixed to body parts, fitted to the size of whoever wears them.
//!
//! A part is written in the body part's own units: x in radii (positive = away from the middle), `along` in
//! fractions of the part's length (0 = the end nearer the head), z in radii (positive = front). The body is
//! measured once per character, so the same file fits thin, big, tall and short people. Each picture only the
//! placing is done again.
use crate::face::{self, Do, Head};
use crate::json::*;
use crate::mats::Mats;
use crate::person::{self, Fig, Out, Person, Size};
use crate::solid::*;
use reelcore::{m::*, scene::*};

pub const SEGS: [&str; 11] = ["head", "neck", "chest", "belly", "hips", "upperarm", "forearm", "hand", "thigh", "shin", "foot"];
const HEAD: usize = 0; const NECK: usize = 1; const CHEST: usize = 2; const BELLY: usize = 3; const HIPS: usize = 4; const UARM: usize = 5; const FARM: usize = 6; const HAND: usize = 7; const THIGH: usize = 8; const SHIN: usize = 9; const FOOT: usize = 10;
/// Parts that come in a left and a right.
fn limb(s: usize) -> bool { s >= UARM }
pub const SHAPES: [&str; 14] = ["plate", "box", "bevel", "wedge", "ball", "egg", "cylinder", "cone", "spike", "blade", "ring", "tube", "flat", "lathe"];
const UP: V = v(0., 1., 0.);
const AT: [f32; 6] = [0.04, 0.22, 0.40, 0.60, 0.78, 0.96];

/// Where one body part is: `o` at along = 0, `y` points to along = 1.
#[derive(Clone, Copy)]
struct Frame { o: V, x: V, y: V, z: V, len: f32 }
impl Frame {
    fn pt(&self, p: V) -> V { self.o + self.x * p.0 + self.y * p.1 + self.z * p.2 }
    fn flip(mut self) -> Frame { self.x = -self.x; self }
}
/// The measured body part: length, and at six places along it the distance to the skin outward, in front, behind.
#[derive(Clone, Copy, Default, Debug)]
pub struct Meas { pub len: f32, pub r: [[f32; 3]; 6], /// distance at 45 degrees, front and back, as a part of what an oval would give
    pub corner: [f32; 6] }
impl Meas {
    fn at(&self, u: f32) -> (f32, f32, f32) {
        let u = u.clamp(AT[0], AT[5]);
        let i = AT.iter().rposition(|a| *a <= u).unwrap_or(0).min(4);
        let t = (u - AT[i]) / (AT[i + 1] - AT[i]);
        (mix(self.r[i][0], self.r[i + 1][0], t), mix(self.r[i][1], self.r[i + 1][1], t), mix(self.r[i][2], self.r[i + 1][2], t))
    }
    /// A point written in body units, in metres in the part's frame (x, along, z).
    fn pt(&self, a: [f32; 3]) -> V {
        let (rx, rf, rb) = self.at(a[1]);
        v(a[0] * rx, a[1] * self.len, (rf - rb) * 0.5 + a[2] * (rf + rb) * 0.5)
    }
}
/// A shape in the part's frame: place (x, along in metres, z), axes (x right, y toward the head, z front).
#[derive(Clone, Copy)]
struct Bit { s: S, p: V, r: [V; 3], k: f32 }
#[derive(Clone)]
struct Soft { pts: Vec<(V, V, f32)> }
#[derive(Clone)]
pub struct Piece { named: bool, pub name: String, pub shapes: usize, pub seg: usize, pub side: usize, flip: bool, add: Vec<Bit>, cut: Vec<Bit>, keep: Vec<Bit>, mat: u8, detail: Option<&'static Detail>, soft: Option<Soft>, overlap: bool, span: (f32, f32) }
pub struct Costume { pub pieces: Vec<Piece>, pub fit: [Meas; 11], pub gear: Vec<crate::headgear::Gear>,
    /// glowing parts that light what is near: (piece, colour, strength)
    lights: Vec<(usize, V, f32)>,
    /// the sleeve that closes the gap between a helmet or hood and the collar
    seal: Option<u8> }

/// Turns `v` by the shortest way that brings `a` onto `b` (both of length 1).
fn swing(a: V, b: V, p: V, alt: V) -> V {
    let c = a.dot(b);
    if c < -0.999 { return alt * (2. * alt.dot(p)) - p }
    let k = a.cross(b);
    p * c + k.cross(p) + k * (k.dot(p) / (1. + c))
}
/// `x` made square to `y`.
fn square(x: V, y: V) -> V { let q = x - y * x.dot(y); if q.len() < 1e-4 { y.cross(v(0.3, 0.2, 0.9)).norm() } else { q.norm() } }

fn frame(g: &Fig, hd: &Head, z: &Size, seg: usize, i: usize, len: f32) -> Frame {
    let k = z.k;
    let sg = if i == 0 { 1. } else { -1. };
    let torso = |top: V, bot: V, side: V, l: f32| { let y = (bot - top).norm(); let x = square(side, y); let mut f = x.cross(y); if f.dot(g.fwd) < 0. { f = -f } Frame { o: top, x, y, z: f, len: l } };
    let limbf = |a: V, b: V, rest: V, x0: V| { let y = (b - a).norm(); let f = square(swing(rest, y, g.fwd, x0), y); let mut x = square(swing(rest, y, x0, g.fwd), y); x = square(x - f * x.dot(f), y); Frame { o: a, x, y, z: f, len: (b - a).len() } };
    let spine = |u: f32| mixv(g.pelvis, g.chest, u);
    let out = g.side * sg;
    let mut f = match seg {
        HEAD => { let s = hd.s; Frame { o: hd.pos + hd.u * (0.135 * s), x: -hd.r, y: -hd.u, z: hd.f, len: 0.25 * s } }
        NECK => torso(mixv(g.neck, hd.pos, 0.55), g.neck - g.up * (0.010 * k), g.side, 0.),
        CHEST => torso(g.chest + g.up * (0.095 * k), spine(0.55), g.side, 0.),
        BELLY => torso(spine(0.55), spine(0.12), mixv(g.side, g.hside, 0.5), 0.),
        HIPS => { let d = (g.chest - g.pelvis).norm(); torso(spine(0.12), g.pelvis - d * (0.090 * k), g.hside, 0.) }
        UARM => limbf(g.sho[i], g.el[i], out, g.up),
        FARM => { let (a, b) = (g.el[i], g.hands[i].pos); let y = (b - a).norm(); let x = square(-g.hands[i].n, y); let mut f = x.cross(y); if i == 1 { f = -f } Frame { o: a, x, y, z: f, len: (b - a).len() } }
        HAND => { let h = &g.hands[i]; let y = h.f.norm(); let x = square(-h.n, y); let mut f = x.cross(y); if i == 1 { f = -f } Frame { o: h.pos, x, y, z: f, len: 0.175 * z.hand } }
        THIGH => limbf(g.hip[i], g.knee[i], -UP, g.hside * sg),
        SHIN => limbf(g.knee[i], g.feet[i], -UP, g.hside * sg),
        _ => { let y = g.footf[i].norm(); let top = square(UP, y); let x = square(g.hside * sg - top * top.dot(g.hside * sg), y); Frame { o: g.feet[i] - y * (0.045 * k) - top * (0.012 * k), x, y, z: top, len: 0.205 * k } }
    };
    if len > 0. && (seg == HEAD || seg == HAND || seg == FOOT) { f.len = len } else if f.len == 0. { f.len = if len > 0. { len } else { 0.2 * k } }
    f
}

/// Distance from the body drawn by `groups`.
fn skin(groups: &[Group], p: V) -> f32 {
    let mut b = 1e9f32;
    for g in groups {
        if g.bound(p) >= b.min(0.3) { continue }
        let caps = if person::is_shell(g) { &g.caps[2..] } else { &g.caps[..] };
        let mut d = 1e9f32;
        for c in caps { d = smin(d, c.d(p), g.k) }
        if person::is_shell(g) { d = person::shell(g, p, d).0 }
        b = b.min(d)
    }
    b
}
/// How far from `o` the body ends going along `d` (None: `o` is not inside it).
fn reach(dist: &dyn Fn(V) -> f32, o: V, d: V) -> Option<f32> {
    let mut t = 0.;
    for _ in 0..400 {
        let x = dist(o + d * t);
        if x >= 0. { return if t > 0. { Some(t) } else { None } }
        t += (-x).max(0.0025);
        if t > 0.6 { break }
    }
    Some(t.min(0.6))
}

/// The body in a pose that keeps arms and legs clear of the trunk, measured part by part.
pub fn measure(q: &Person) -> [Meas; 11] {
    let mut bare = q.clone();
    bare.extra.clear();
    bare.costume = None;
    { let mut d = (*bare.face).clone(); d.hair = Do::Bald; d.beard = 0.; bare.face = std::sync::Arc::new(d) }
    let z = person::size(&bare);
    let mut p = person::pose("stand");
    for i in 0..2 {
        p.hand[i] = [0.985, -0.02, 0.02]; p.hf[i] = [1., 0., 0.]; p.hn[i] = [0., -1., 0.]; p.pole[i] = [0., -0.3, -1.];
        p.foot[i] = [0.17, 0., 0.02]; p.curl[i] = [0.05; 5];
    }
    (p.lean, p.curve, p.tilt, p.twist) = (0., 0., 0., 0.);
    let ov = person::Over { feet: None, hands: [None, None], look: None, bob: 0., breath: 0., toes: None, palms: None };
    let f = v(0., 0., 1.);
    let g = person::figure(&bare, &z, &p, v(0., 0., 0.), f, &ov);
    let mood = person::feel("calm");
    let hd = person::head_of(&bare, &z, &g, &mood);
    let mut o = Out::default();
    person::dress(&mut o, &bare, &z, &g, &mood, 0., v(0., 0., 0.), v(0., 0., 0.));
    let mut hair = hd.clone();
    hair.d = q.face.clone();
    let mut fit = [Meas::default(); 11];
    for s in 0..11 {
        let fr = frame(&g, &hd, &z, s, 0, 0.);
        let body = |p: V| skin(&o.groups, p);
        let head = |p: V| face::head(&hair, p).0;
        let dist: &dyn Fn(V) -> f32 = if s == HEAD { &head } else { &body };
        let mut m = Meas { len: fr.len, r: [[0.; 3]; 6], corner: [1.; 6] };
        for (j, u) in AT.iter().enumerate() {
            let at = fr.o + fr.y * (u * fr.len);
            for (a, d) in [fr.x, fr.z, -fr.z].into_iter().enumerate() { m.r[j][a] = reach(dist, at, d).unwrap_or(0.) }
        }
        // the trunk stops at the shoulders: a ray that runs on into an arm is cut short
        let cap = match s { CHEST | BELLY | HIPS => z.sw * 1.06, NECK => z.nr * 1.6, FOOT => 0.075 * z.k, _ => 0.6 };
        for a in 0..3 {
            for j in 0..6 { m.r[j][a] = m.r[j][a].min(cap) }
            // places where the line of measuring ran outside the body take the nearest good value
            for j in 0..6 { if m.r[j][a] < 0.012 { m.r[j][a] = (1..6).flat_map(|n| [j as i32 - n, j as i32 + n]).filter(|x| (0..6).contains(x)).map(|x| m.r[x as usize][a]).find(|r| *r >= 0.012).unwrap_or(0.04) } }
        }
        // how much fuller than an oval the section is between the side and the front or back
        if s != HEAD { for (j, u) in AT.iter().enumerate() {
            let at = fr.o + fr.y * (u * fr.len);
            let (rx, rf, rb) = (m.r[j][0], m.r[j][1], m.r[j][2]);
            let mut most = 1f32;
            for (rz, f) in [(rf, fr.z), (rb, -fr.z)] {
                let oval = std::f32::consts::SQRT_2 / (1. / (rx * rx) + 1. / (rz * rz)).sqrt();
                if let Some(d) = reach(dist, at, (fr.x + f).norm()) { if d < cap { most = most.max(d / oval) } }
            }
            m.corner[j] = most;
        } }
        fit[s] = m;
    }
    fit
}

fn three(n: &N) -> [f32; 3] { let a = n.nums(); if a.len() != 3 { n.bad("write [out, along, front]") } [a[0], a[1], a[2]] }
fn two(n: &N, d: [f32; 2]) -> [f32; 2] { if n.none() { return d } let a = n.nums(); if a.len() != 2 { n.bad("write two numbers [from, to]") } [a[0], a[1]] }
fn side_name(n: &N) -> Option<usize> { match n.s("side", "") { "" | "both" => None, "right" => Some(0), "left" => Some(1), _ => n.get("side").bad("use \"right\", \"left\" or \"both\"") } }
fn within(n: &N, k: &str, d: f32, lo: f32, hi: f32) -> f32 { let x = n.f(k, d); if !(lo..=hi).contains(&x) { n.get(k).bad(&format!("{x}: keep \"{k}\" between {lo} and {hi}")) } x }

const PART_KEYS: [&str; 35] = ["name", "on", "side", "mirror", "shape", "at", "size", "span", "around", "scale", "flare", "vee", "neck_vee", "thick", "gap", "round", "rim", "rim_height", "bevel", "tip", "turn", "aim", "mat", "soft", "overlap", "lines", "inset", "rivets", "grooves", "path", "radius", "points", "profile", "out", "light"];
const EXTRA_KEYS: [&str; 3] = ["cut", "add", "keep"];
const SUB_KEYS: [&str; 17] = ["shape", "at", "size", "span", "around", "scale", "thick", "gap", "round", "bevel", "tip", "turn", "aim", "path", "radius", "soft", "out"];

/// Axes of a shape in the part's frame from "turn" [tilt, turn, roll] and "aim".
fn axes(n: &N) -> [V; 3] {
    let mut r = if n.has("turn") { let a = n.get("turn").nums(); if a.len() != 3 { n.get("turn").bad("write [tilt, turn, roll] in degrees") } turned(v(a[0], a[1], a[2])) } else { EYE3 };
    if n.has("aim") {
        let q = n.get("aim");
        let d = match q.j { J::Str(s) => match q.pick(s, &["up", "down", "out", "in", "front", "back"]) { 0 => v(0., 1., 0.), 1 => v(0., -1., 0.), 2 => v(1., 0., 0.), 3 => v(-1., 0., 0.), 4 => v(0., 0., 1.), _ => v(0., 0., -1.) }, _ => { let a = q.v3(); if a.len() < 1e-3 { q.bad("a direction [out, up, front]") } a.norm() } };
        let up = v(0., 1., 0.);
        for a in r.iter_mut() { *a = swing(up, d, *a, v(0., 0., 1.)) }
    }
    r
}
/// One shape of a part. Returns the pieces of shape (a tube is several) and the part of the length it covers.
fn shape(n: &N, m: &Meas, main: bool) -> (Vec<Bit>, (f32, f32), Option<Detail>) {
    let name = n.s("shape", "plate");
    if main && !SHAPES.contains(&name) { let all: Vec<&str> = SHAPES.iter().copied().chain(["helmet", "hood", "mask"]).collect(); n.get("shape").pick(name, &all); } else { n.get("shape").pick(name, &SHAPES); }
    // a part's "soft" says it bends; on an added or cut shape it is the softness of the join, in metres
    let k = if main { 0. } else { within(n, "soft", 0., 0., 0.08) };
    let r = axes(n);
    let round = within(n, "round", 0.004, 0., 0.1);
    let up_axis = |p: V, s: S, lo: f32, hi: f32, det: Option<Detail>| (vec![Bit { s, p, r, k }], (lo, hi), det);
    match name {
        "plate" => {
            let span = two(&n.get("span"), [0.1, 0.9]);
            if !(-1. ..=3.).contains(&span[0]) || !(-1. ..=3.).contains(&span[1]) || span[1] <= span[0] { n.get("span").bad("[from, to] along the part, from less than to (0 = head end, 1 = far end)") }
            let ar = two(&n.get("around"), [-180., 180.]);
            if ar[1] <= ar[0] || ar[1] - ar[0] > 360.01 { n.get("around").bad("[from, to] in degrees, from less than to; 0 = front, 90 = outer side, 180 = back") }
            let (scale, flare, gap) = (within(n, "scale", 1., 0.3, 4.), within(n, "flare", 1., 0.3, 4.), within(n, "gap", 0.004, -0.02, 0.2));
            let th = within(n, "thick", 0.012, 0.003, 0.2);
            // radii of an ellipse that clears the body everywhere the plate covers: a straight taper, pushed out where needed
            let get = |u: f32| { let (rx, rf, rb) = m.at(u); [rx, (rf + rb) * 0.5, (rf - rb) * 0.5] };
            let (top, bot) = (get(span[0]), get(span[1]));
            let mut push = [0f32; 2];
            let mut cz = [0f32; 2];
            for j in 0..9 { let t = j as f32 / 8.; let q = get(mix(span[0], span[1], t)); for a in 0..2 { push[a] = push[a].max(q[a] - mix(top[a], bot[a], t)) } }
            cz[0] = bot[2]; cz[1] = top[2];
            let rx = [(bot[0] + push[0]) * scale * flare + gap, (top[0] + push[0]) * scale + gap];
            let rz = [(bot[1] + push[1]) * scale * flare + gap, (top[1] + push[1]) * scale + gap];
            let hy = (span[1] - span[0]) * m.len * 0.5;
            let (mid, half) = (((ar[0] + ar[1]) * 0.5).to_radians(), ((ar[1] - ar[0]) * 0.5).to_radians());
            let vee = [within(n, "vee", 0., -0.3, 0.3), within(n, "neck_vee", 0., -0.3, 0.3)];
            let rim = within(n, "rim", 0., 0., 0.2);
            // a squarish section reaches 1.19 times as far as an oval at 45 degrees
            let full = (0..6).filter(|j| AT[*j] >= span[0] - 0.12 && AT[*j] <= span[1] + 0.12).map(|j| m.corner[j]).fold(1f32, f32::max);
            let square = ((full - 1.) / 0.189).clamp(0., 1.);
            let grow = (full / (1. + 0.189 * square)).clamp(1., 1.25);
            let (rx, rz) = ([rx[0] * grow, rx[1] * grow], [rz[0] * grow, rz[1] * grow]);
            let pl: &'static Plate = Box::leak(Box::new(Plate { square, rx, rz, cz, hy, mid, half, th, round: round.min(th * 0.45).min(hy * 0.5), vee, rim, rim_up: if rim > 0. { within(n, "rim_height", 0.006, 0., 0.05) } else { 0. }, turn: (0., 1.), open: (0., -1.), ball: (v(0., 0., 0.), 0.) }.ready()));
            let mean = (rx[0] + rx[1] + rz[0] + rz[1]) * 0.25 + th;
            let det = Detail { half: (half * mean, hy), wrap: Some((mean, mid, (cz[0] + cz[1]) * 0.5)), ..Detail::default() };
            let c = (span[0] + span[1]) * 0.5 * m.len;
            (vec![Bit { s: S::Plate(pl, 1.), p: v(0., c, 0.), r, k }], (span[0], span[1]), Some(det))
        }
        "tube" => {
            let path: Vec<[f32; 3]> = n.get("path").items().iter().map(three).collect();
            if path.len() < 2 || path.len() > 8 { n.get("path").bad("a tube needs 2 to 8 points [out, along, front]") }
            let rad = two(&n.get("radius"), [0.25, 0.25]);
            if rad.iter().any(|x| !(0.02..=3.).contains(x)) { n.get("radius").bad("[at the start, at the end] in body radii, 0.02 to 3") }
            let p: Vec<V> = path.iter().map(|a| m.pt(*a)).collect();
            let each = if p.len() == 2 { 1 } else { 4 };
            let total = (p.len() - 1) * each;
            let mut pts = vec![];
            for i in 0..=total {
                let j = (i / each).min(p.len() - 2);
                let t = (i - j * each) as f32 / each as f32;
                let at = |x: i32| p[x.clamp(0, p.len() as i32 - 1) as usize];
                let (a, b, c, d) = (at(j as i32 - 1), at(j as i32), at(j as i32 + 1), at(j as i32 + 2));
                let q = (b * 2. + (c - a) * t + (a * 2. - b * 5. + c * 4. - d) * (t * t) + (b * 3. - a - c * 3. + d) * (t * t * t)) * 0.5;
                let u = i as f32 / total as f32;
                pts.push((q, mix(rad[0], rad[1], u) * m.at(q.1 / m.len).0));
            }
            // the frame's y runs along the part, a shape's y runs toward the head
            let flip = |q: V| v(q.0, -q.1, q.2);
            let bits = pts.windows(2).map(|w| Bit { s: S::Rod(flip(w[1].0 - w[0].0), w[0].1, w[1].1), p: w[0].0, r: EYE3, k: if main { 0. } else { k } }).collect();
            let (lo, hi) = path.iter().fold((9f32, -9f32), |a, q| (a.0.min(q[1]), a.1.max(q[1])));
            (bits, (lo, hi), None)
        }
        _ => {
            let at = if n.has("at") { three(&n.get("at")) } else { [0., 0.5, 0.] };
            // "out": metres further from the body than "at" says, to sit on top of a plate
            let out = within(n, "out", 0., -0.2, 0.5);
            let p = m.pt(at) + if at[2].abs() >= at[0].abs() { v(0., 0., out * if at[2] < 0. { -1. } else { 1. }) } else { v(out * at[0].signum(), 0., 0.) };
            let (rx, rf, rb) = m.at(at[1]);
            let rz = (rf + rb) * 0.5;
            let size = |d: [f32; 3]| { let s = if n.has("size") { three(&n.get("size")) } else { d }; if s.iter().any(|x| !(0.005..=12.).contains(x)) { n.get("size").bad("[width in radii, height in lengths, depth in radii], each above 0.005") } v(s[0] * rx * 0.5, s[1] * m.len * 0.5, s[2] * rz * 0.5) };
            let cover = |h: f32| (at[1] - h / m.len, at[1] + h / m.len);
            let small = |b: V, x: f32| x.min(b.0.min(b.1).min(b.2) * 0.9);
            let front = |b: V| Detail { half: (b.0, b.1), ..Detail::default() };
            match name {
                "box" => { let b = size([1., 0.3, 1.]); let (lo, hi) = cover(b.1); up_axis(p, S::Box(b, small(b, round)), lo, hi, Some(front(b))) }
                "bevel" => { let b = size([1., 0.3, 1.]); let c = within(n, "bevel", 0.008, 0., 0.1); let (lo, hi) = cover(b.1); up_axis(p, S::Chamfer(b, small(b, c), small(b, round.min(0.004))), lo, hi, Some(front(b))) }
                "wedge" => { let b = size([1., 0.3, 1.]); let (lo, hi) = cover(b.1); up_axis(p, S::Wedge(b, small(b, round)), lo, hi, Some(front(b))) }
                "ball" => { let b = size([1., 0.3, 1.]); let (lo, hi) = cover(b.0); up_axis(p, S::Ball(b.0), lo, hi, None) }
                "egg" => { let b = size([1., 0.3, 1.]); let (lo, hi) = cover(b.1); up_axis(p, S::Egg(b), lo, hi, None) }
                "cylinder" => { let b = size([1., 0.3, 1.]); let (lo, hi) = cover(b.1); up_axis(p, S::Cyl(b.0, b.1, round.min(b.0.min(b.1) * 0.9)), lo, hi, None) }
                "cone" | "spike" => { let b = size(if name == "spike" { [0.5, 0.3, 0.5] } else { [1., 0.3, 1.] }); let tip = if name == "spike" { 0.0015 } else { within(n, "tip", 0.5, 0., 4.) * rx * 0.5 }; let (lo, hi) = cover(b.1); up_axis(p, S::Cone(b.0, tip, b.1), lo, hi, None) }
                "ring" => { let b = size([2.2, 0.05, 2.2]); let th = within(n, "thick", 0.012, 0.003, 0.2) * 0.5; let (lo, hi) = cover(th); up_axis(p, S::Ring(b.0, th), lo, hi, None) }
                "blade" => { let b = size([0.8, 1.2, 0.1]); let (lo, hi) = cover(b.1); up_axis(p, S::Blade(b.0, b.1, b.2), lo, hi, None) }
                "flat" | "lathe" => {
                    let key = if name == "flat" { "points" } else { "profile" };
                    let l = n.get(key).items();
                    if l.len() < if name == "flat" { 3 } else { 2 } || l.len() > 24 { n.get(key).bad(if name == "flat" { "3 to 24 points [out, along] round the outline" } else { "2 to 24 points [radius, along] from one end to the other" }) }
                    let mut pts: Vec<[f32; 2]> = l.iter().map(|q| { let a = q.nums(); if a.len() != 2 { q.bad("two numbers") } [a[0] * rx, -a[1] * m.len] }).collect();
                    let (lo, hi) = l.iter().map(|q| q.nums()[1]).fold((9f32, -9f32), |a, y| (a.0.min(y), a.1.max(y)));
                    let s = if name == "flat" {
                        let th = within(n, "thick", 0.012, 0.003, 0.2) * 0.5;
                        S::Flat(Box::leak(pts.into_boxed_slice()), th, round.min(th * 0.9), 1.)
                    } else {
                        let (a, b) = (pts[0][1], pts[pts.len() - 1][1]);
                        pts.push([0., b]); pts.push([0., a]);
                        S::Lathe(Box::leak(pts.into_boxed_slice()), round, 1.)
                    };
                    up_axis(p, s, at[1] + lo, at[1] + hi, None)
                }
                _ => n.get("shape").bad("unknown shape"),
            }
        }
    }
}
fn details(n: &N, d: &mut Detail) -> bool {
    let (hw, hh) = d.half;
    for q in n.get("lines").items() {
        let mut w = q.str().split_whitespace();
        let kind = w.next().unwrap_or("");
        let f: f32 = w.next().and_then(|x| x.parse().ok()).filter(|f| (0. ..=1.).contains(f)).unwrap_or_else(|| q.bad("write a line as \"across 0.5\" (height from the top) or \"down 0.5\" (from the left edge)"));
        match kind { "across" => d.across.push(hh - f * 2. * hh), "down" => d.down.push(f * 2. * hw - hw), _ => q.bad("a line is \"across f\" or \"down f\"") }
    }
    let gr = within(n, "grooves", 0., 0., 24.) as usize;
    for j in 1..=gr { d.across.push(hh - j as f32 / (gr + 1) as f32 * 2. * hh) }
    d.inset = within(n, "inset", 0., 0., 0.2);
    let rv = within(n, "rivets", 0., 0., 24.) as usize;
    if rv > 0 {
        let row = rv.div_ceil(2);
        for j in 0..rv { let (i, top) = (j / 2, j % 2 == 0); let x = if row < 2 { 0. } else { (i as f32 / (row - 1) as f32 * 2. - 1.) * (hw - 0.022).max(0.) }; d.rivets.push((x, if top { hh - 0.020 } else { 0.020 - hh })) }
    }
    !d.across.is_empty() || !d.down.is_empty() || d.inset > 0. || !d.rivets.is_empty()
}

/// Reads a character's "costume" list and fits it to that body.
pub fn read(list: &N, ms: &mut Mats, q: &Person) -> Costume {
    let fit = measure(q);
    let mut pieces: Vec<Piece> = vec![];
    let mut gear: Vec<crate::headgear::Gear> = vec![];
    let mut lights = vec![];
    // a bare upright head of the wearer's own, to fit helmets and masks to
    let head = { let mut d = (*q.face).clone(); d.hair = Do::Bald; d.beard = 0.; d.tache = 0.; d.glasses = false;
        Head { amber: 0., pos: v(0., 0., 0.), r: v(1., 0., 0.), u: UP, f: v(0., 0., 1.), s: 1., neck: v(0., -0.12, -0.02), nr: 0.03, open: 1., gaze: v(0., 0., 1.), brow: 0., mouth: 0., jaw: 0., smile: 0., tear: 0., round: 0., blow: v(0., 0., 0.), floor: (UP, 1e3), d: std::sync::Arc::new(d) } };
    for n in list.items().iter() {
        if matches!(n.s("shape", ""), "helmet" | "hood" | "mask") {
            if n.s("on", "head") != "head" { n.get("on").bad("a helmet, hood or mask goes \"on\": \"head\"") }
            if gear.len() == 2 { n.bad("two pieces of head gear at most (say a mask under a hood)") }
            let g = crate::headgear::read(&n, ms, &head);
            if g.kind != crate::headgear::MASK && gear.iter().any(|x| x.kind != crate::headgear::MASK) { n.bad("one helmet or hood at a time") }
            gear.push(g);
            continue;
        }
        let keys: Vec<&str> = PART_KEYS.iter().chain(EXTRA_KEYS.iter()).copied().collect();
        n.only(&keys);
        if !n.has("on") { n.bad(&format!("needs \"on\": the body part it is fixed to, one of {}", SEGS.join(", "))) }
        let on = n.get("on").str().replace([' ', '_'], "");
        let seg = n.get("on").pick(&on, &SEGS);
        let m = fit[seg];
        let (add, span, det) = shape(n, &m, true);
        let mut add = add;
        let mut extra: [Vec<Bit>; 2] = [vec![], vec![]];
        for (j, k) in ["cut", "keep"].into_iter().enumerate() { for s in n.get(k).items() { s.only(&SUB_KEYS); extra[j].extend(shape(&s, &m, false).0) } }
        for s in n.get("add").items() { s.only(&SUB_KEYS); add.extend(shape(&s, &m, false).0) }
        let mat = if n.has("mat") { ms.read(&n.get("mat"), "metal") } else { ms.quick("metal", "#59606c") };
        // armour is polished: the blotches and grain that suit a railing are smoothed out unless asked for
        let mat = { let mut d = ms.d[mat as usize].clone(); if d.kind == crate::mats::k::METAL && d.scale == 1. && d.bump == 1. { d.scale = 40.; d.bump = 0.; ms.add(d) } else { mat } };
        let detail = det.and_then(|mut d| if details(n, &mut d) { Some(&*Box::leak(Box::new(d))) } else { None });
        let [cut, keep] = extra;
        let soft = if n.b("soft", false) { Some(soften(n, &m)) } else { None };
        let overlap = n.b("overlap", false);
        let mirror = n.b("mirror", false);
        let side = side_name(n);
        if n.has("light") {
            let k = within(n, "light", 1., 0., 3.);
            let c = ms.d[mat as usize].a;
            lights.push((pieces.len(), c, k));
        }
        let name = match n.s("name", "") { "" => format!("{} on {}", n.s("shape", "part"), SEGS[seg]), x => x.to_string() };
        let shapes = add.len() + cut.len() + keep.len();
        let mut put = |side: usize, flip: bool| pieces.push(Piece { named: n.s("name","") != "", name: format!("{name}{}", if limb(seg) { [" (right)", " (left)"][side] } else if flip { " (mirrored)" } else { "" }), shapes, seg, side, flip, add: add.clone(), cut: cut.clone(), keep: keep.clone(), mat, detail, soft: soft.clone(), overlap, span });
        if limb(seg) {
            match (side, mirror) { (Some(s), false) => put(s, false), (s, true) => { put(s.unwrap_or(0), false); put(1 - s.unwrap_or(0), false) } (None, false) => if n.s("side", "") == "both" { put(0, false); put(1, false) } else { put(0, false) } }
        } else {
            if side.is_some() { n.get("side").bad("only arms and legs have a \"side\"; place this with \"at\" and use \"mirror\"") }
            put(0, false);
            if mirror { put(0, true) }
        }
    }
    if pieces.len() > 120 { list.bad(&format!("{} parts is too many to stay fast: 120 at most (a mirrored part counts twice)", pieces.len())) }
    let seal = if gear.iter().any(|g| g.seal && g.kind != crate::headgear::MASK) { let mut d = ms.def("leather", color_word("#15171e"), None); d.ro = 0.55; Some(ms.add(d)) } else { None };
    Costume { pieces, fit, gear, lights, seal }
}

/// Soft parts as rows of round strips, in the part's frame: (from, to, thickness radius).
fn soften(n: &N, m: &Meas) -> Soft {
    let mut pts = vec![];
    match n.s("shape", "plate") {
        "plate" => {
            let span = two(&n.get("span"), [0.1, 0.9]);
            let ar = two(&n.get("around"), [-180., 180.]);
            let (scale, flare, gap, th) = (within(n, "scale", 1., 0.3, 4.), within(n, "flare", 1., 0.3, 4.), within(n, "gap", 0.004, -0.02, 0.2), within(n, "thick", 0.012, 0.003, 0.2));
            let h = (span[1] - span[0]) * m.len;
            let rows = ((h / (th.max(0.016))).ceil() as usize).clamp(2, 30);
            let rad = (h / rows as f32 * 0.62).max(th * 0.5);
            let (rx, rf, rb) = m.at((span[0] + span[1]) * 0.5);
            let arc = (ar[1] - ar[0]).to_radians() * (rx + rf + rb) / 3. * scale;
            let cols = ((arc / 0.045).ceil() as usize).clamp(3, (480 / (rows + 1)).max(3));
            for i in 0..=rows {
                let t = i as f32 / rows as f32;
                let u = mix(span[0], span[1], t);
                let (rx, rf, rb) = m.at(u);
                let f = mix(1., flare, t) * scale;
                let p = |j: usize| { let a = mix(ar[0], ar[1], j as f32 / cols as f32).to_radians(); let (s, c) = a.sin_cos(); v(s * (rx * f + gap + th * 0.5), u * m.len, (rf - rb) * 0.5 + c * ((rf + rb) * 0.5 * f + gap + th * 0.5)) };
                for j in 0..cols { pts.push((p(j), p(j + 1), rad)) }
            }
        }
        "tube" => {
            let (bits, _, _) = shape(n, m, true);
            for b in bits { if let S::Rod(e, a, _) = b.s { pts.push((b.p, b.p + v(e.0, -e.1, e.2), a)) } }
        }
        _ => n.get("soft").bad("only a \"plate\" or a \"tube\" can be soft: hard shapes stay rigid"),
    }
    Soft { pts }
}
/// The part that follows another, down the body.
fn next(s: usize) -> Option<usize> { match s { NECK => Some(CHEST), CHEST => Some(BELLY), BELLY => Some(HIPS), UARM => Some(FARM), FARM => Some(HAND), THIGH => Some(SHIN), SHIN => Some(FOOT), _ => None } }
fn prev(s: usize) -> Option<usize> { match s { CHEST => Some(NECK), BELLY => Some(CHEST), HIPS => Some(BELLY), FARM => Some(UARM), HAND => Some(FARM), SHIN => Some(THIGH), FOOT => Some(SHIN), _ => None } }

/// One stretch of the body, for things that have to stay fixed to it: start, axes, length, thickness.
#[derive(Clone, Copy)]
pub struct Bone { pub o: V, pub x: V, pub y: V, pub z: V, pub len: f32, pub r: f32 }
/// The stretches of a posed body that clothes lie on: trunk, upper arms, forearms, thighs, shins.
pub fn bones(g: &Fig, head: &Head, z: &Size) -> Vec<Bone> {
    let k = z.k;
    let chest = frame(g, head, z, CHEST, 0, 0.);
    let low = g.pelvis - (g.chest - g.pelvis).norm() * (0.09 * k);
    let mut out = vec![Bone { o: chest.o, x: chest.x, y: (low - chest.o).norm(), z: chest.z, len: (low - chest.o).len(), r: 0.11 * k * z.wide }];
    for i in 0..2 {
        for (seg, r) in [(UARM, 0.036), (FARM, 0.028), (THIGH, 0.062), (SHIN, 0.042)] {
            let f = frame(g, head, z, seg, i, 0.);
            out.push(Bone { o: f.o, x: f.x, y: f.y, z: f.z, len: f.len, r: r * k });
        }
    }
    out
}

/// The costume with only one of its parts, for looking at that part by itself.
pub fn alone(c: &Costume, i: usize) -> Costume { Costume { pieces: vec![c.pieces[i].clone()], fit: c.fit, gear: vec![], lights: vec![], seal: None } }
/// Which of the posed body's stretches (see `bones`) a part lies on.
pub fn mat_of(p: &Piece) -> u8 { p.mat }
pub fn stretch(p: &Piece) -> usize { match p.seg { UARM => 1 + 4 * p.side, FARM | HAND => 2 + 4 * p.side, THIGH => 3 + 4 * p.side, SHIN | FOOT => 4 + 4 * p.side, _ => 0 } }
/// Puts a costume on a posed body. `scale`: how much the body is scaled now.
#[allow(clippy::too_many_arguments)]
pub fn wear(c: &Costume, shed: &[(f32,String)], t: f32, g: &Fig, head: Option<&mut Head>, z: &Size, scale: f32, solids: &mut Vec<Solid>, groups: &mut Vec<Group>, lamps: &mut Vec<Light>) {
    let Some(head) = head else { return };
    let hd = &head.clone();
    let at = |s: usize, i: usize| frame(g, hd, z, s, i, c.fit[s].len * scale);
    if c.gear.iter().any(|x| x.kind != crate::headgear::MASK) {
        // the helmet stops at the top of whatever stands up round the neck, so neither cuts into the other
        let top = at(CHEST, 0);
        let rise = c.pieces.iter().filter(|p| p.seg == CHEST && p.soft.is_none()).map(|p| -p.span.0).fold(0f32, f32::max);
        let up = -top.y;
        let lip = top.o + up * (rise * top.len + 0.004 * scale);
        head.floor = (v(up.dot(hd.r), up.dot(hd.u), up.dot(hd.f)), up.dot(hd.pos - lip) / hd.s);
        if let Some(m) = c.seal {
            // a soft sleeve from inside the helmet to inside the collar, whatever way the head turns
            let a = hd.world(v(0., -0.082, -0.026));
            let b = g.neck - g.up * (0.035 * z.k);
            let r = z.nr * 1.08;
            let mid = mixv(a, b, 0.5);
            groups.push(Group::new(vec![reelcore::scene::c(a, mid, r * 0.94, r), reelcore::scene::c(mid, b, r, r * 1.08)], 0.01, m, 0));
        }
    }
    for (index, p) in c.pieces.iter().enumerate() {
        if p.named && shed.iter().any(|(time,key)| (*time<=0. || t>=*time) && p.name.starts_with(key)) { continue }
        let fr = at(p.seg, p.side);
        let fr = if p.flip { fr.flip() } else { fr };
        if let Some(soft) = &p.soft {
            // a point beyond this part's end moves with the next one, with a smooth change over the joint
            let place = |q: V| {
                let mut u = q.1 * scale / fr.len;
                let (mut s, mut a) = (p.seg, fr);
                let (x, w) = (q.0 * scale, q.2 * scale);
                let pos = |f: &Frame, u: f32| f.pt(v(x, u * f.len, w));
                let blend = 0.22;
                loop {
                    if u > 1. - blend { if let Some(n) = next(s) {
                        let b = at(n, p.side);
                        let b = if p.flip { b.flip() } else { b };
                        let v_ = (u - 1.) * a.len / b.len;
                        if u < 1. + blend { return mixv(pos(&a, u), pos(&b, v_), ss(1. - blend, 1. + blend, u)) }
                        (s, a, u) = (n, b, v_);
                        continue;
                    } }
                    if u < blend { if let Some(n) = prev(s) {
                        let b = at(n, p.side);
                        let b = if p.flip { b.flip() } else { b };
                        let v_ = 1. + u * a.len / b.len;
                        if u < -blend { (s, a, u) = (n, b, v_); continue }
                        return mixv(pos(&b, v_), pos(&a, u), ss(-blend, blend, u));
                    } }
                    return pos(&a, u);
                }
            };
            let caps: Vec<Cap> = soft.pts.iter().map(|(a, b, r)| reelcore::scene::c(place(*a), place(*b), r * scale, r * scale)).collect();
            if !caps.is_empty() { let k = caps[0].ra * 2.6; let mut gr = Group::new(caps, k, p.mat, 0); gr.boxy = true; groups.push(gr) }
            continue;
        }
        let (ax, ay, az) = (fr.x, -fr.y, fr.z);
        let w = |a: V| ax * a.0 + ay * a.1 + az * a.2;
        let prim = |b: &Bit| Prim { s: b.s.grow(scale), at: fr.pt(b.p * scale), r: [w(b.r[0]), w(b.r[1]), w(b.r[2])], k: b.k * scale };
        let mut s = Solid { page: None, add: p.add.iter().map(prim).collect(), cut: p.cut.iter().map(prim).collect(), keep: p.keep.iter().map(prim).collect(), k: if p.add.len() > 1 { 0.004 * scale } else { 0. }, mat: p.mat, c: v(0., 0., 0.), r: 0., rough: 0., hidden: false, worn: true, detail: p.detail };
        // hard parts stop short of the joint, on the plane that halves the bend, so neighbours never pass through
        if !p.overlap {
            let i = p.side;
            let spine = |u: f32| mixv(g.pelvis, g.chest, u);
            let dir = |s: usize| at(s, i).y;
            let mut trim = |joint: V, n: V, keep_before: bool| {
                let n = if keep_before { n } else { -n };
                let gap = 0.003 * scale;
                s.keep.push(Prim { s: S::Half, at: joint - n * gap, r: [EYE3[0], n, EYE3[2]], k: 0. });
            };
            let (lo, hi) = p.span;
            let ends = hi > 0.82;
            let starts = lo < 0.18;
            let mut joint = |j: V, a: usize, b: usize, before: bool| { let n = (dir(a) + dir(b)).norm(); trim(j, n, before) };
            match p.seg {
                UARM if ends => joint(g.el[i], UARM, FARM, true),
                FARM => { if starts { joint(g.el[i], UARM, FARM, false) } if ends { joint(g.hands[i].pos, FARM, HAND, true) } }
                HAND if starts => joint(g.hands[i].pos, FARM, HAND, false),
                THIGH if ends => joint(g.knee[i], THIGH, SHIN, true),
                SHIN => { if starts { joint(g.knee[i], THIGH, SHIN, false) } if ends { joint(g.feet[i], SHIN, SHIN, true) } }
                CHEST if ends => joint(spine(0.55), CHEST, BELLY, true),
                BELLY => { if starts { joint(spine(0.55), CHEST, BELLY, false) } if ends { joint(spine(0.12), BELLY, HIPS, true) } }
                HIPS if starts => joint(spine(0.12), BELLY, HIPS, false),
                _ => {}
            }
        }
        s.fit();
        for (_, colour, power) in c.lights.iter().filter(|l| l.0 == index) {
            // just outside the part, away from the body
            let out = (s.c - mixv(g.pelvis, g.chest, 0.6)).norm();
            lamps.push(Light { p: s.c + out * (0.05 * scale), c: *colour * (0.012 * power), soft: 0., skip: 0.02, range: 0.45 * scale, ..Light::DEF });
        }
        solids.push(s);
    }
}
