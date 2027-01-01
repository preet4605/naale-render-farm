//! Helmets, hoods and face masks. They are part of the head's own shape, so they move with it, and the head
//! under them is cut to stay inside: no hair, ear or nose can ever come through.
//!
//! Everything is in head space (x to the character's left, y up, z forward, before `Head::s`) and fitted once to
//! the wearer's own skull, jaw, nose and ears.
use crate::face::{self, Head};
use crate::json::*;
use crate::mats::Mats;
use reelcore::{m::*, scene::Light};

pub const HELMET: u8 = 0;
pub const HOOD: u8 = 1;
pub const MASK: u8 = 2;
/// Material codes of a head's gear: `FIRST - (slot * 4 + role)`; role 0 shell, 1 trim, 2 visor, 3 mouth plate.
pub const FIRST: u8 = 245;
pub const LAST: u8 = 238;
pub fn code(slot: usize, role: usize) -> u8 { FIRST - (slot * 4 + role) as u8 }
pub fn slot_role(m: u8) -> (usize, usize) { let i = (FIRST - m) as usize; (i / 4, i % 4) }

pub const EYES: [&str; 5] = ["open", "band", "slits", "round", "tee"];
pub const MOUTHS: [&str; 4] = ["solid", "plate", "grille", "open"];
pub const COVERS: [&str; 3] = ["eyes", "mouth", "face"];

#[derive(Clone, Debug)]
pub struct Gear {
    pub kind: u8, pub eyes: u8, pub mouth: u8, pub cover: u8, pub mats: [u8; 4],
    /// middle of the shell, half width, height above and below, depth in front and behind
    c: V, rx: f32, up: f32, dn: f32, front: f32, back: f32,
    /// how much narrower the shell is at the chin than at the ears
    jaw: f32, th: f32,
    /// lower edge at the front and at the back
    low: f32, low_back: f32,
    /// eye height, eye distance from the middle, nose tip, mouth
    ey: f32, ex: f32, nose: f32, mouth_y: f32,
    pub crest: f32, pub visor: bool, rim: f32, pub open: f32, pub seal: bool,
    /// radius round the head that holds it
    pub reach: f32,
}

/// Rounded box in a plane.
#[inline(always)]
fn rbox(p: (f32, f32), h: (f32, f32), r: f32) -> f32 { let q = (p.0.abs() - h.0 + r, p.1.abs() - h.1 + r); (q.0.max(0.).powi(2) + q.1.max(0.).powi(2)).sqrt() + q.0.max(q.1).min(0.) - r }

impl Gear {
    /// Distance to the outer face of the shell (negative inside).
    #[inline]
    pub fn outer(&self, q: V) -> f32 {
        let p = q - self.c;
        let low = sat(-p.1 / self.dn);
        let rx = self.rx * (1. - self.jaw * low * low);
        let ry = if p.1 >= 0. { self.up } else { self.dn };
        // the face of a helmet steps back at eye level, so the eyes are not at the bottom of two wells
        let dip = if self.kind == HELMET && p.2 > 0. { let t = 1. - sat((q.1 - self.ey).abs() / 0.040); 0.11 * t * t * (3. - 2. * t) } else { 0. };
        let rz = if p.2 >= 0. { self.front * (1. - dip) } else { self.back };
        let (a, b, c) = ((p.0 / rx).powi(2), (p.1 / ry).powi(2), (p.2 / rz).powi(2));
        // between an egg and a rounded box, as a helmet is
        let e = mix((a + b + c).sqrt(), (a * a + b * b + c * c).sqrt().sqrt(), 0.35);
        let len = p.len();
        let mut d = if e > 1e-4 { (len - len / e) * 0.9 } else { -rx.min(rz) };
        if self.kind == HELMET && d.abs() < 0.03 {
            // a brow that stands out over the eyes, and a ridge along each jaw
            let front = sat((p.2 / self.front - 0.25) * 2.4);
            let brow = 1. - sat((q.1 - self.ey - 0.026 + 0.9 * q.0 * q.0).abs() / 0.012);
            let jaw = 1. - sat((q.1 - self.nose + 0.012 - (q.2 - self.c.2) * 0.25 + 0.006).abs() / 0.009);
            d -= front * (0.0055 * brow * brow + 0.0030 * jaw * jaw);
        }
        if self.crest > 0. && p.1 > 0. { let w = p.0 / 0.016; if w.abs() < 1. { d -= self.crest * (1. - w * w) * sat(p.1 / self.up * 1.6 - 0.35) } }
        d
    }
    /// Distance in the front view to the opening the wearer looks or breathes through (negative inside it).
    #[inline]
    pub fn opening(&self, q: V) -> f32 {
        let x = q.0.abs();
        let mut o;
        match self.kind {
            HOOD => {
                // a tall oval round the face
                let (a, b) = (q.0 / (0.067 * self.open), (q.1 - (self.ey - 0.022)) / (0.090 * self.open));
                o = ((a * a + b * b).sqrt() - 1.) * 0.067 * self.open;
            }
            _ => {
                let s = self.open;
                match self.eyes {
                    // no eye shape asked for: the whole face below the brow is free
                    0 => o = rbox((q.0, q.1 - (self.ey - 0.075)), (0.052 * s, 0.100), 0.030),
                    1 => o = rbox((q.0, q.1 - self.ey - 0.001), (0.064 * s, 0.0165 * s), 0.010),
                    2 => o = rbox((x - self.ex - 0.002, q.1 - self.ey - (x - self.ex) * 0.22), (0.022 * s, 0.0085 * s), 0.007),
                    3 => o = ((x - self.ex).powi(2) + (q.1 - self.ey).powi(2)).sqrt() - 0.0175 * s,
                    _ => o = rbox((q.0, q.1 - self.ey - 0.002), (0.062 * s, 0.015 * s), 0.008).min(rbox((q.0, q.1 - (self.ey - 0.062)), (0.0095 * s, 0.062), 0.006)),
                }
                if self.mouth == 3 { o = o.min(rbox((q.0, q.1 - (self.mouth_y - 0.012)), (0.036 * s, 0.026 * s), 0.014)) }
            }
        }
        o
    }
    /// The shell, trim, visor and mouth plate at `q`. `floor`: nothing below this plane (the wearer's collar).
    /// Returns (distance, role).
    fn shell(&self, q: V, out: f32, floor: (V, f32)) -> (f32, usize) {
        let th = self.th;
        let front = sat((q.2 - self.c.2) / 0.03 + 0.5);
        let low = mix(self.low_back, self.low, front);
        let under = (low - q.1).max(-(floor.0.dot(q) + floor.1));
        // filled in behind the opening rather than a thin wall: thin walls let light through, and the head fills it anyway
        let mut d = out.max(under);
        let o = self.opening(q);
        // only the front half is opened
        let behind = self.c.2 + 0.004 - q.2;
        d = d.max(-o.max(behind));
        let mut role = 0;
        // a band of trim round the opening and along the lower edge
        if self.rim > 0. && d < 0.004 && (o < self.rim && behind < 0. || q.1 - low < self.rim) { role = 1; d -= 0.0012 * sat((self.rim - (o.max(0.)).min(q.1 - low)) * 500.) }
        if self.crest > 0. && role == 0 && q.0.abs() < 0.010 && q.1 > self.c.1 + self.up * 0.45 { role = 1 }
        if self.kind == HELMET {
            // a raised plate over nose and mouth
            if self.mouth == 1 || self.mouth == 2 {
                let top = self.nose - 0.004 - q.0.abs() * 0.30;
                let region = (q.1 - top).max(q.0.abs() - 0.052).max(behind - 0.02);
                let mut p = (out - 0.008).max(region).max(under);
                if self.mouth == 2 {
                    // upright slots
                    let m = (q.0 / 0.013).round() * 0.013;
                    let slot = rbox((q.0 - m, q.1 - (self.mouth_y - 0.006)), (0.0028, 0.019), 0.0028).max(q.0.abs() - 0.036);
                    p = p.max(-slot.max(behind));
                    d = d.max(-slot.max(behind));
                }
                if p < d { d = p; role = 3 }
            }
        }
        if self.visor {
            // set a little way into the shell, and wider than the opening so no edge shows
            let v = ((out + th * 0.55).abs() - 0.0016).max(o - 0.006).max(behind).max(under);
            if v < d { d = v; role = 2 }
        }
        (d, role)
    }
    /// Height of the lower edge in head space.
    pub fn bottom(&self) -> f32 { self.low }
    /// Is this point of the shell well inside it, where the lining is?
    pub fn lining(&self, q: V) -> bool { self.outer(q) < -self.th * 1.3 }
    /// Panel joins pressed into a metal shell: one over the crown, one round the brow.
    pub fn seam(&self, q: V, role: usize) -> f32 {
        // cloth falls in soft folds
        if self.kind == HOOD && role == 0 { return 0.0060 * (noise(v(q.0 * 34., q.1 * 16., q.2 * 30.)) - 0.5) }
        if self.kind != HELMET || role != 0 { return 0. }
        let over = if q.1 > self.ey + 0.030 { q.0.abs() } else { 1. };
        let brow = (q.1 - self.ey - 0.032 - 0.25 * (q.2 - self.c.2).max(0.).min(0.06)).abs();
        -0.0020 * (1. - ss(0.0008, 0.0030, over.min(brow)))
    }
    /// A mask lies on the face itself.
    fn mask(&self, q: V, skin: f32) -> (f32, usize) {
        let x = q.0.abs();
        let eye = ((x - self.ex).powi(2) * 0.50 + (q.1 - self.ey).powi(2) * 1.5).sqrt() - 0.0145 * self.open;
        let (outline, holes, wide) = match self.cover {
            0 => ((q.1 - (self.ey + 0.026 - 2.6 * q.0 * q.0)).max(self.ey - 0.022 + 1.6 * q.0 * q.0 - q.1), true, 0.080),
            1 => ((q.1 - (self.nose + 0.004 - 0.20 * x)).max(self.nose - 0.072 - q.1), false, 0.074),
            _ => ((q.1 - (self.ey + 0.064 - 9.0 * q.0 * q.0)).max(self.nose - 0.072 - q.1 + 2.0 * q.0 * q.0), true, 0.068),
        };
        let outline = outline.max(0.022 - q.2).max(x - wide);
        let region = if holes { outline.max(-eye) } else { outline };
        let mut role = 0;
        let d = (skin - 0.0042).max(region);
        if self.rim > 0. && outline > -self.rim { role = 1 }
        if self.cover != 0 && self.mouth == 2 && q.1 < self.nose - 0.012 && x < 0.026 { let m = (q.0 / 0.010).round() * 0.010; if (q.0 - m).abs() < 0.0018 && (q.1 - self.mouth_y).abs() < 0.014 { role = 3 } }
        (d, role)
    }
}

/// The head with its gear: `skin` is the bare head's own answer (distance, material) at `q`.
pub fn wear(h: &Head, q: V, skin: impl FnOnce() -> (f32, u8)) -> (f32, u8) {
    let gears = &h.d.gear;
    let shell = gears.iter().position(|g| g.kind != MASK);
    let out = shell.map(|i| gears[i].outer(q));
    // far outside a closed shell the face under it does not need working out
    let hidden = match shell { Some(i) => { let g = &gears[i]; q.1 > g.low + 0.02 && (q.2 < g.c.2 - 0.01 || g.opening(q) > 0.012) } None => false };
    let (mut d, mut m) = if hidden { (1e9, face::SKIN) } else { skin() };
    if !hidden {
        for (i, g) in gears.iter().enumerate() {
            if g.kind != MASK { continue }
            let (x, role) = g.mask(q, d);
            if x < d { d = x; m = code(i, role) }
        }
    }
    if let (Some(i), Some(o)) = (shell, out) {
        let g = &gears[i];
        // what is under the shell stays inside it; below the lower edge the neck goes on as it was
        let inside = (o + 0.003).min(q.1 - g.low - 0.006);
        if inside > d { d = inside }
        // a closed helmet with a neck seal shows no chin or jaw under its edge, only the seal
        if g.seal && g.kind == HELMET && g.eyes != 0 && g.mouth != 3 { d = d.max(g.low + 0.004 - q.1) }
        let (x, role) = g.shell(q, o, h.floor);
        if x < d { d = x; m = code(i, role) }
    }
    (d, m)
}

/// Glowing eyes and visors light what is just round them: a weak, short lamp in front, never a shadow.
pub fn eye_light(h: &Head, mats: &Mats, lights: &mut Vec<Light>) {
    let visor = h.d.gear.iter().find(|g| g.visor && mats.d.get(g.mats[2] as usize).is_some_and(|d| d.glow > 0.));
    let (c, k) = match visor {
        Some(g) => { let d = &mats.d[g.mats[2] as usize]; (d.a, if h.d.eye_light > 0. { h.d.eye_light } else { 1. }) }
        None if h.d.eye_light > 0. && h.d.glow > 0. => (h.d.iris, h.d.eye_light),
        None => return,
    };
    let e = h.d.s[10];
    let out = h.d.gear.iter().filter(|g| g.kind != MASK).map(|g| g.c.2 + g.front).fold(e.2 + 0.02, f32::max);
    lights.push(Light { p: h.world(v(0., e.1 - 0.004, out + 0.030)), c: c * (0.008 * k), soft: 0., skip: 0.02, range: 0.40 * h.s, ..Light::DEF });
}
/// How far the bare head reaches in each direction.
struct Bare { x: f32, top: f32, front: f32, back: f32, pts: Vec<V> }
fn bare(head: &Head) -> Bare {
    let mut b = Bare { x: 0., top: 0., front: 0., back: 0., pts: vec![] };
    let mid = v(0., 0.012, 0.);
    for i in 0..26 {
        for j in 0..13 {
            let (a, e) = (i as f32 / 26. * std::f32::consts::TAU, (j as f32 / 12. - 0.5) * std::f32::consts::PI);
            let dir = v(a.sin() * e.cos(), e.sin(), a.cos() * e.cos());
            let mut r = 0.2f32;
            for _ in 0..160 { let d = face::head(head, mid + dir * r).0; if d < 0.0004 { break } r -= d.clamp(0.0004, 0.02); if r <= 0. { break } }
            let p = mid + dir * r;
            // below the jaw is neck
            if p.1 < -0.092 { continue }
            b.x = b.x.max(p.0.abs()); b.top = b.top.max(p.1); b.front = b.front.max(p.2); b.back = b.back.max(-p.2);
            b.pts.push(p);
        }
    }
    b
}

pub const KEYS: [&str; 16] = ["name", "on", "shape", "eyes", "mouth", "cover", "mat", "trim", "visor", "plate", "pad", "thick", "crest", "rim", "open", "seal"];

/// Reads one helmet, hood or mask and fits it to `head` (a bare, upright head at the origin, size 1).
pub fn read(n: &N, ms: &mut Mats, head: &Head) -> Gear {
    n.only(&KEYS);
    let kind = match n.s("shape", "") { "helmet" => HELMET, "hood" => HOOD, _ => MASK };
    let within = |k: &str, d: f32, lo: f32, hi: f32| { let x = n.f(k, d); if !(lo..=hi).contains(&x) { n.get(k).bad(&format!("{x}: keep \"{k}\" between {lo} and {hi}")) } x };
    let pick = |k: &str, d: &'static str, all: &[&str]| -> u8 { let s = if n.has(k) { n.get(k).str() } else { d }; n.get(k).pick(s, all) as u8 };
    let eyes = pick("eyes", if kind == HELMET { "band" } else { "open" }, &EYES);
    let mouth = pick("mouth", "solid", &MOUTHS);
    let cover = pick("cover", "eyes", &COVERS);
    for (k, ok) in [("eyes", kind == HELMET), ("cover", kind == MASK), ("crest", kind == HELMET), ("seal", kind != MASK), ("pad", kind != MASK), ("thick", kind != MASK), ("visor", kind == HELMET)] { if n.has(k) && !ok { n.get(k).bad(&format!("a {} has no \"{k}\"", n.s("shape", ""))) } }
    let b = bare(head);
    let s = &head.d.s;
    let (ey, ex) = (s[10].1, s[10].0);
    let nose = s[7].0;
    let mouth_y = s[13].0;
    let chin = s[2].1 - s[3].1;
    let pad = within("pad", if kind == HOOD { 0.014 } else { 0.006 }, 0.002, 0.06);
    let th = within("thick", if kind == HOOD { 0.011 } else { 0.0085 }, 0.003, 0.03);
    let c = v(0., ey, (b.front - b.back) * 0.5 - 0.006);
    let low = if kind == HOOD { chin - 0.030 } else if eyes == 0 { chin + 0.004 } else { chin - 0.008 };
    let low_back = if kind == HOOD { chin - 0.012 } else { chin + 0.022 };
    let mut g = Gear {
        kind, eyes, mouth, cover, mats: [0; 4], c,
        rx: b.x + pad + th, up: b.top - c.1 + pad + th, dn: c.1 - chin + pad + th, front: b.front - c.2 + pad + th, back: b.back + c.2 + pad + th,
        jaw: if kind == HOOD { 0.06 } else { 0.30 }, th, low, low_back, ey, ex, nose, mouth_y,
        crest: within("crest", 0., 0., 0.05), visor: false, rim: within("rim", if kind == MASK { 0.0045 } else { 0.007 }, 0., 0.02), open: within("open", 1., 0.6, 1.5), seal: n.b("seal", kind != MASK), reach: 0.,
    };
    if kind != MASK {
        // grow until every point of the head, ears and nose included, is inside the inner face
        let crest = g.crest;
        g.crest = 0.;
        for _ in 0..12 {
            let worst = b.pts.iter().filter(|p| p.1 > g.low + 0.004).map(|p| g.outer(*p) + g.th + pad * 0.5).fold(-1f32, f32::max);
            if worst <= 0. { break }
            g.rx += worst * 0.5; g.up += worst * 0.5; g.dn += worst * 0.3; g.front += worst * 0.6; g.back += worst * 0.4;
        }
        g.crest = crest;
    }
    let mat = |ms: &mut Mats, k: &str, kind_: &str, col: &str| { if n.has(k) { ms.read(&n.get(k), kind_) } else { ms.quick(kind_, col) } };
    let shell = if kind == HOOD { mat(ms, "mat", "cloth", "#5a1f24") } else { mat(ms, "mat", "metal", "#2b4a78") };
    // polished unless the file says otherwise, as for the rest of a costume
    let polish = |ms: &mut Mats, m: u8| { let mut d = ms.d[m as usize].clone(); if d.kind == crate::mats::k::METAL && d.scale == 1. && d.bump == 1. { d.scale = 40.; d.bump = 0.; ms.add(d) } else { m } };
    let shell = polish(ms, shell);
    let trim = mat(ms, "trim", if kind == HOOD { "cloth" } else { "metal" }, if kind == HOOD { "#d9801c" } else { "#b0762c" });
    let trim = polish(ms, trim);
    let visor = if n.has("visor") { g.visor = true; ms.read(&n.get("visor"), "mirror") } else { shell };
    let plate = if n.has("plate") { ms.read(&n.get("plate"), "metal") } else { trim };
    let plate = polish(ms, plate);
    g.mats = [shell, trim, visor, plate];
    g.reach = if kind == MASK { 0.15 } else { let r = g.rx.max(g.front + g.c.2.abs()).max(g.back + g.c.2.abs()).max(g.up + g.c.1).max(g.c.1.abs() + g.dn) + g.crest; (r * 1.25).min(0.24) };
    g
}
