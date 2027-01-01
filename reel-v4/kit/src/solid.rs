//! Hard things: boxes, cylinders and so on, joined, cut and turned. Everything built from data ends up here.
use reelcore::{m::*, scene::D3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum S {
    /// half sizes, rounding
    Box(V, f32),
    /// radius, half height, rounding
    Cyl(f32, f32, f32),
    /// radius at the bottom, at the top, half height
    Cone(f32, f32, f32),
    Ball(f32),
    Egg(V),
    /// ring lying flat: big radius, tube radius
    Ring(f32, f32),
    /// from the origin to a point, two radii
    Rod(V, f32, f32),
    /// roof shape: half width (x), height, half length (z)
    Gable(f32, f32, f32),
    /// hollow open pot: radius, half height, wall
    Pot(f32, f32, f32),
    /// endless ground; y = 0. Height of the hills, size of the hills, radius of the flat middle.
    Ground(f32, f32, f32),
    /// endless water surface at y = 0
    Sea,
    /// everything below y = 0 (used to trim parts of a costume)
    Half,
    /// box with its edges cut flat: half sizes, width of the cut, rounding
    Chamfer(V, f32, f32),
    /// ramp: half width, half height, half depth, rounding. Full height at the back, nothing at the front.
    Wedge(V, f32),
    /// curved plate that wraps a body part
    Plate(&'static Plate, f32),
    /// flat outline with thickness: points (x, y), half depth, rounding, size
    Flat(&'static [[f32; 2]], f32, f32, f32),
    /// turned on a lathe: profile points (radius, y), rounding, size
    Lathe(&'static [[f32; 2]], f32, f32),
    /// blade standing on y, flat in z, pointed at the top: half width, half length, half thickness
    Blade(f32, f32, f32),
}
/// A shell round the y axis. Radii are those of its inner face at the bottom and at the top, `cz` moves the middle forward.
/// `mid`, `half`: the angle range in radians (0 = front). `vee`: how far the bottom (b) and top (t) edges drop in the middle.
#[derive(Debug, PartialEq)]
pub struct Plate { /// 0 = a round (oval) section, 1 = squarish, as a trunk is
    pub square: f32, pub rx: [f32; 2], pub rz: [f32; 2], pub cz: [f32; 2], pub hy: f32, pub mid: f32, pub half: f32, pub th: f32, pub round: f32, pub vee: [f32; 2], pub rim: f32, pub rim_up: f32,
    /// worked out once: sine and cosine of `mid` and of `half`, and the smallest ball that holds it
    pub turn: (f32, f32), pub open: (f32, f32), pub ball: (V, f32) }
impl Plate {
    #[inline]
    pub fn d(&self, p: V) -> f32 {
        let t = sat((p.1 + self.hy) / (2. * self.hy));
        let (rx, rz, cz) = (mix(self.rx[0], self.rx[1], t), mix(self.rz[0], self.rz[1], t), mix(self.cz[0], self.cz[1], t));
        let (x, z) = (p.0, p.2 - cz);
        let (a, b) = ((x / rx).powi(2), (z / rz).powi(2));
        let e = mix((a + b).sqrt(), (a * a + b * b).sqrt().sqrt(), self.square);
        let len = (x * x + z * z).sqrt();
        // distance out from the inner face, measured along the line from the middle
        let out = if e > 1e-4 { len - len / e } else { -rx.min(rz) };
        let (sm, cm) = self.turn;
        let (u, w) = ((x * cm - z * sm).abs(), x * sm + z * cm);
        // distance past the side edges of the arc (negative inside it), from the edge's own line
        let (sh, ch) = self.open;
        let across = u * ch - w * sh;
        let sector = if self.half >= 3.14 { -1. } else if across < 0. || u * sh + w * ch > 0. { across } else { len };
        // a dropped edge: how far round from the middle, 0..1 at the sides
        let (lo, hi) = if self.vee[0] != 0. || self.vee[1] != 0. { let q = sat(u.atan2(w) / self.half.max(1e-3)); (-self.hy - self.vee[0] * (1. - q), self.hy - self.vee[1] * (1. - q)) } else { (-self.hy, self.hy) };
        let slab = (lo - p.1).max(p.1 - hi);
        let mut th = self.th;
        if self.rim > 0. {
            let edge = (p.1 - lo).min(hi - p.1).min(if self.half >= 3.14 { 1e9 } else { -sector });
            th += self.rim_up * sat((self.rim - edge) * 400.);
        }
        let shell = (out - th * 0.5).abs() - th * 0.5;
        let r = self.round;
        let (a, b, c) = (shell + r, slab + r, sector + r);
        let inside = a.max(b).max(c).min(0.);
        let outside = (a.max(0.).powi(2) + b.max(0.).powi(2) + c.max(0.).powi(2)).sqrt();
        (inside + outside - r) * 0.92
    }
    /// Fills in what is worked out once.
    pub fn ready(mut self) -> Plate {
        self.turn = self.mid.sin_cos();
        self.open = self.half.min(std::f32::consts::PI).sin_cos();
        // the ball round the points of the arc that the plate really covers
        let (mut lo, mut hi) = ((9f32, 9f32), (-9f32, -9f32));
        let out = self.th + self.rim_up;
        let mut pts = vec![];
        for i in 0..=48 {
            let a = self.mid - self.half.min(std::f32::consts::PI) + i as f32 / 48. * 2. * self.half.min(std::f32::consts::PI);
            let (s, c) = a.sin_cos();
            for j in 0..2 {
                // the section reaches furthest when square
                let (x, z) = (s * self.rx[j], c * self.rz[j]);
                let k = mix(1., 1.19, self.square * (2. * a).sin().abs());
                for t in [0., out] { let p = (x * k + s * t, self.cz[j] + z * k + c * t); lo = (lo.0.min(p.0), lo.1.min(p.1)); hi = (hi.0.max(p.0), hi.1.max(p.1)); pts.push(p) }
            }
        }
        let c = ((lo.0 + hi.0) * 0.5, (lo.1 + hi.1) * 0.5);
        let r = pts.iter().map(|p| (p.0 - c.0).hypot(p.1 - c.1)).fold(0., f32::max) + 0.004;
        let h = self.hy + self.vee[0].abs().max(self.vee[1].abs());
        self.ball = (v(c.0, 0., c.1), (r * r + h * h).sqrt());
        self
    }
}
/// Signed distance to a closed outline in a plane.
pub fn outline(p: (f32, f32), pts: &[[f32; 2]]) -> f32 {
    let n = pts.len();
    let mut d = (p.0 - pts[0][0]).powi(2) + (p.1 - pts[0][1]).powi(2);
    let mut s = 1f32;
    let mut j = n - 1;
    for i in 0..n {
        let (e, w) = ((pts[j][0] - pts[i][0], pts[j][1] - pts[i][1]), (p.0 - pts[i][0], p.1 - pts[i][1]));
        let h = sat((w.0 * e.0 + w.1 * e.1) / (e.0 * e.0 + e.1 * e.1).max(1e-12));
        d = d.min((w.0 - e.0 * h).powi(2) + (w.1 - e.1 * h).powi(2));
        let c = (p.1 >= pts[i][1], p.1 < pts[j][1], e.0 * w.1 > e.1 * w.0);
        if (c.0 && c.1 && c.2) || (!c.0 && !c.1 && !c.2) { s = -s }
        j = i;
    }
    s * d.sqrt()
}
/// Two flat distances put together with a rounded edge.
#[inline(always)]
fn join2(a: f32, b: f32, r: f32) -> f32 { let (a, b) = (a + r, b + r); a.max(b).min(0.) + (a.max(0.).powi(2) + b.max(0.).powi(2)).sqrt() - r }
#[derive(Clone, Copy, Debug)]
pub struct Prim { pub s: S, pub at: V, pub r: [V; 3], /// softness of this part's join (0 = a sharp edge)
    pub k: f32 }
pub const EYE3: [V; 3] = [v(1., 0., 0.), v(0., 1., 0.), v(0., 0., 1.)];
/// Rows of the matrix that takes the world into the turned thing. Degrees: turn (about y), tilt (x), roll (z).
pub fn turned(t: V) -> [V; 3] {
    let (sy, cy) = t.1.to_radians().sin_cos();
    let (sx, cx) = t.0.to_radians().sin_cos();
    let (sz, cz) = t.2.to_radians().sin_cos();
    let f = |p: V| { // roll, then tilt, then turn
        let p = v(p.0 * cz - p.1 * sz, p.0 * sz + p.1 * cz, p.2);
        let p = v(p.0, p.1 * cx - p.2 * sx, p.1 * sx + p.2 * cx);
        v(p.0 * cy + p.2 * sy, p.1, -p.0 * sy + p.2 * cy)
    };
    [f(EYE3[0]), f(EYE3[1]), f(EYE3[2])]
}
#[inline(always)]
pub fn into(r: &[V; 3], q: V) -> V { v(r[0].dot(q), r[1].dot(q), r[2].dot(q)) }
pub fn out_of(r: &[V; 3], q: V) -> V { r[0] * q.0 + r[1] * q.1 + r[2] * q.2 }
pub fn hills(x: f32, z: f32, h: f32, size: f32, flat: f32) -> f32 {
    if h == 0. { return 0. }
    let k = ss(flat, flat + size * 1.2, (x * x + z * z).sqrt());
    if k <= 0. { return 0. }
    k * h * (fbm(v(x / size + 7.3, 2., z / size + 1.9), 4) * 1.7 - 0.35).max(-0.1)
}
impl S {
    #[inline(always)]
    pub fn d(&self, p: V) -> f32 {
        match *self {
            S::Box(b, r) => rbx(p, b, r),
            S::Cyl(r, h, e) => cyl(p, r - e, h - e) - e,
            S::Cone(a, b, h) => {
                let q = ((p.0 * p.0 + p.2 * p.2).sqrt(), p.1);
                let (k1, k2) = ((b, h), (b - a, 2. * h));
                let ca = (q.0 - q.0.min(if q.1 < 0. { a } else { b }), q.1.abs() - h);
                let t = sat(((k1.0 - q.0) * k2.0 + (k1.1 - q.1) * k2.1) / (k2.0 * k2.0 + k2.1 * k2.1));
                let cb = (q.0 - k1.0 + k2.0 * t, q.1 - k1.1 + k2.1 * t);
                let s = if cb.0 < 0. && ca.1 < 0. { -1. } else { 1. };
                s * (ca.0 * ca.0 + ca.1 * ca.1).min(cb.0 * cb.0 + cb.1 * cb.1).sqrt()
            }
            S::Ball(r) => p.len() - r,
            S::Egg(r) => { let d = ell(p, r); if d > 0. { d.min((p.len() - r.0.min(r.1).min(r.2)).max(0.)).max(p.len() - r.0.max(r.1).max(r.2)) } else { d } }
            S::Ring(a, b) => (((p.0 * p.0 + p.2 * p.2).sqrt() - a).powi(2) + p.1 * p.1).sqrt() - b,
            S::Rod(e, a, b) => cap(p, v(0., 0., 0.), e, a, b),
            S::Gable(w, h, l) => {
                let k = (h * h + w * w).sqrt();
                let sl = (p.0.abs() * h + (p.1 - h) * w) / k;
                let e = v(sl.max(-p.1).max(0.), (p.2.abs() - l).max(0.), 0.).len();
                if e > 0. { e } else { sl.max(-p.1).max(p.2.abs() - l) }
            }
            S::Pot(r, h, w) => {
                // round belly, narrow neck
                let y = p.1 / h;
                let q = (p.0 * p.0 + p.2 * p.2).sqrt();
                let rr = r * (0.62 + 0.38 * (1. - (y + 0.15).powi(2)).max(0.) - 0.10 * ss(0.5, 1., y));
                let wall = (q - rr).abs() - w;
                let d = wall.max(p.1.abs() - h).min((q - rr).max((p.1 + h - w).abs() - w));
                d * 0.7
            }
            S::Ground(h, s, f) => if h == 0. { p.1 } else { let y = p.1 - h * 1.4; if y > 1.5 + h * 0.3 { y } else { (p.1 - hills(p.0, p.2, h, s, f)) * (1. / (1. + (2.4 * h / s).powi(2)).sqrt()) } },
            S::Sea | S::Half => p.1,
            S::Chamfer(b, c, r) => {
                let q = p.abs() - b;
                let k = std::f32::consts::FRAC_1_SQRT_2;
                let cut = ((q.0 + q.1 + c) * k).max((q.1 + q.2 + c) * k).max((q.0 + q.2 + c) * k);
                join2(q.0.max(q.1).max(q.2), cut, r)
            }
            S::Wedge(b, r) => {
                let q = p.abs() - b;
                let slope = (p.1 * b.2 + p.2 * b.1) / (b.1 * b.1 + b.2 * b.2).sqrt();
                join2(q.0.max(q.1).max(q.2), slope, r)
            }
            S::Plate(q, k) => q.d(p * (1. / k)) * k,
            S::Flat(pts, hz, r, k) => { let p = p * (1. / k); join2(outline((p.0, p.1), pts), p.2.abs() - hz, r) * k }
            S::Lathe(pts, r, k) => { let p = p * (1. / k); (outline(((p.0 * p.0 + p.2 * p.2).sqrt(), p.1), pts) - r) * k }
            S::Blade(w, h, t) => {
                // the last third narrows to a point
                let n = sat((h - p.1) / (0.66 * h));
                let (wy, ty) = ((w * n).max(1e-4), t * (0.35 + 0.65 * n));
                let edge = (p.0.abs() * ty + p.2.abs() * wy - wy * ty) / (wy * wy + ty * ty).sqrt();
                edge.max(p.1.abs() - h) * 0.8
            }
        }
    }
    /// Distance from the middle that surely holds it.
    pub fn radius(&self) -> f32 {
        match *self { S::Box(b, _) => b.len(), S::Cyl(r, h, _) | S::Pot(r, h, _) => (r * r + h * h).sqrt() * 1.02, S::Cone(a, b, h) => (a.max(b).powi(2) + h * h).sqrt(), S::Ball(r) => r, S::Egg(r) => r.0.max(r.1).max(r.2), S::Ring(a, b) => a + b, S::Rod(e, a, b) => e.len() + a.max(b), S::Gable(w, h, l) => (w * w + h * h + l * l).sqrt(), S::Ground(..) | S::Sea | S::Half => 1e9, S::Chamfer(b, ..) | S::Wedge(b, _) => b.len(), S::Plate(q, k) => q.ball.1 * k,
            S::Flat(pts, hz, _, k) => (pts.iter().map(|q| q[0] * q[0] + q[1] * q[1]).fold(0., f32::max) + hz * hz).sqrt() * k,
            S::Lathe(pts, r, k) => (pts.iter().map(|q| q[0] * q[0] + q[1] * q[1]).fold(0., f32::max).sqrt() + r) * k,
            S::Blade(w, h, t) => (w * w + h * h + t * t).sqrt() }
    }
    pub fn grow(&self, k: f32) -> S {
        match *self { S::Box(b, r) => S::Box(b * k, r * k), S::Cyl(r, h, e) => S::Cyl(r * k, h * k, e * k), S::Cone(a, b, h) => S::Cone(a * k, b * k, h * k), S::Ball(r) => S::Ball(r * k), S::Egg(r) => S::Egg(r * k), S::Ring(a, b) => S::Ring(a * k, b * k), S::Rod(e, a, b) => S::Rod(e * k, a * k, b * k), S::Gable(w, h, l) => S::Gable(w * k, h * k, l * k), S::Pot(r, h, w) => S::Pot(r * k, h * k, w * k), S::Chamfer(b, c, r) => S::Chamfer(b * k, c * k, r * k), S::Wedge(b, r) => S::Wedge(b * k, r * k), S::Blade(w, h, t) => S::Blade(w * k, h * k, t * k),
            S::Flat(p, hz, r, q) => S::Flat(p, hz, r, q * k), S::Lathe(p, r, q) => S::Lathe(p, r, q * k), S::Plate(p, q) => S::Plate(p, q * k), q => q }
    }
}
impl Prim {
    pub fn new(s: S, at: V) -> Prim { Prim { s, at, r: EYE3, k: 0. } }
    #[inline(always)]
    pub fn d(&self, p: V) -> f32 { self.s.d(into(&self.r, p - self.at)) }
}
/// One material: shapes added together (softness `k`), then holes cut out.
#[derive(Clone, Debug)]
pub struct Solid { pub page: Option<Box<crate::film::Page>>, pub add: Vec<Prim>, pub cut: Vec<Prim>, /// only what is also inside these is kept
    pub keep: Vec<Prim>, pub k: f32, pub mat: u8, pub c: V, pub r: f32, pub rough: f32, pub hidden: bool,
    /// part of someone's costume: never counted as furniture by the checks
    pub worn: bool, pub detail: Option<&'static Detail> }
/// Lines, grooves and rivets drawn into the surface of a part, in metres on its front face: no extra shapes.
#[derive(Debug, Default)]
pub struct Detail { pub across: Vec<f32>, pub down: Vec<f32>, pub inset: f32, pub rivets: Vec<(f32, f32)>, pub half: (f32, f32), /// a wrapped plate: radius, middle angle, forward offset
    pub wrap: Option<(f32, f32, f32)> }
impl Detail {
    /// where a point of the part (in its own space) lies on its front face
    pub fn surf(&self, q: V) -> (f32, f32) {
        match self.wrap { Some((r, mid, cz)) => { let (sm, cm) = mid.sin_cos(); let (x, z) = (q.0, q.2 - cz); ((x * cm - z * sm).atan2(x * sm + z * cm) * r, q.1) } None => (q.0, q.1) }
    }
    /// (how far the surface is raised in metres, how much the colour is multiplied)
    pub fn at(&self, q: (f32, f32)) -> (f32, f32) {
        let mut line = 1e9f32;
        for y in &self.across { line = line.min((q.1 - y).abs()) }
        for x in &self.down { line = line.min((q.0 - x).abs()) }
        if self.inset > 0. {
            let e = (self.half.0 - q.0.abs()).min(self.half.1 - q.1.abs());
            line = line.min((e - self.inset).abs());
        }
        let g = 1. - ss(0.0012, 0.0042, line);
        let mut bump = 0f32;
        for r in &self.rivets { let d = ((q.0 - r.0).powi(2) + (q.1 - r.1).powi(2)).sqrt() / 0.0065; if d < 1. { bump = bump.max(1. - d * d) } }
        (-0.0022 * g + 0.0032 * bump.sqrt(), (1. - 0.62 * g) * (1. + 0.35 * bump))
    }
}
impl Solid {
    pub fn new(add: Vec<Prim>, mat: u8) -> Solid { let mut s = Solid { page: None, add, cut: vec![], keep: vec![], k: 0., mat, c: v(0., 0., 0.), r: 0., rough: 0., hidden: false, worn: false, detail: None }; s.fit(); s }
    pub fn one(s: S, at: V, mat: u8) -> Solid { Solid::new(vec![Prim::new(s, at)], mat) }
    pub fn cut(mut self, s: S, at: V) -> Solid { self.cut.push(Prim::new(s, at)); self }
    pub fn soft(mut self, k: f32) -> Solid { self.k = k; self.fit(); self }
    pub fn turn(mut self, t: V) -> Solid { let r = turned(t); for p in self.add.iter_mut().chain(self.cut.iter_mut()) { p.r = r } self.fit(); self }
    pub fn endless(&self) -> bool { self.r > 1e6 }
    pub fn fit(&mut self) {
        let mut c = v(0., 0., 0.);
        for p in &self.add { c += p.middle() }
        self.c = c * (1. / self.add.len().max(1) as f32);
        self.r = self.add.iter().map(|p| (p.middle() - self.c).len() + if let S::Rod(e, a, b) = p.s { e.len() * 0.5 + a.max(b) } else { p.s.radius() }).fold(0., f32::max) + self.add.iter().map(|p| p.k).fold(self.k, f32::max) * 0.25 + 0.002 + self.rough;
    }
    /// Grows, turns and moves the whole thing.
    pub fn place(&mut self, scale: f32, rot: &[V; 3], at: V) {
        for p in self.add.iter_mut().chain(self.cut.iter_mut()).chain(self.keep.iter_mut()) {
            p.k *= scale;
            p.s = p.s.grow(scale);
            p.at = out_of(rot, p.at * scale) + at;
            p.r = [out_of(rot, p.r[0]), out_of(rot, p.r[1]), out_of(rot, p.r[2])];
        }
        self.k *= scale;
        self.rough *= scale;
        self.fit();
    }
    #[inline(always)]
    pub fn bound(&self, p: V) -> f32 { if self.r > 1e6 { self.d(p) - self.rough } else if self.add.len() == 1 && self.r > 0.8 { self.add[0].d(p) - self.rough } else { (p - self.c).len() - self.r } }
    #[inline(always)]
    pub fn d(&self, p: V) -> f32 {
        let mut d = 1e9f32;
        for q in &self.add { let x = q.d(p); let k = self.k.max(q.k); d = if k > 0. { smin(d, x, k) } else { d.min(x) } }
        for q in &self.cut { let x = -q.d(p); d = if q.k > 0. { smax(d, x, q.k) } else { d.max(x) } }
        for q in &self.keep { let x = q.d(p); d = if q.k > 0. { smax(d, x, q.k) } else { d.max(x) } }
        // lumps: leaves, rocks
        if self.rough > 0. && d < self.rough * 1.5 { let s = 1. / self.rough; d = (d - self.rough * (fbm(p * (s * 0.42), 3) * 1.9 - 0.55)) * 0.55 }
        d
    }
    /// Which part is nearest, and the point in that part's own space.
    pub fn local(&self, p: V) -> (usize, V) {
        let mut b = (1e9f32, 0);
        if self.add.len() > 1 { for (i, q) in self.add.iter().enumerate() { let x = q.d(p); if x < b.0 { b = (x, i) } } }
        let q = &self.add[b.1];
        (b.1, into(&q.r, p - q.at))
    }
    #[inline(always)]
    pub fn hit(&self, i: i32, p: V, b: &mut D3) {
        if self.r < 1e6 && (p - self.c).len() - self.r >= b.0 { return }
        let d = self.d(p);
        if d < b.0 { *b = (d, self.mat, 2000 + i as i16) }
    }
}
impl Prim { fn middle(&self) -> V { match self.s { S::Rod(e, ..) => self.at + out_of(&self.r, e * 0.5), S::Plate(q, k) => self.at + out_of(&self.r, q.ball.0 * k), _ => self.at } } }
/// Which way the nearest side faces, in the part's own space, and where on its front the point lies (0..1 each way).
pub fn side(s: &S, q: V) -> (V, Option<(f32, f32)>) {
    match *s {
        S::Box(b, _) => {
            let e = q.abs() - b;
            if e.2 >= e.0 && e.2 >= e.1 { (v(0., 0., q.2.signum()), if q.2 > 0. { Some((0.5 + q.0 / b.0 * 0.5, 0.5 - q.1 / b.1 * 0.5)) } else { None }) } else if e.0 >= e.1 { (v(q.0.signum(), 0., 0.), None) } else { (v(0., q.1.signum(), 0.), None) }
        }
        S::Cyl(_, h, _) => if q.1.abs() > h - 0.004 { (v(0., 1., 0.), None) } else { (v(0., 0., 1.), None) },
        S::Ground(..) | S::Sea => (v(0., 1., 0.), None),
        S::Gable(..) => (v(if q.0 > 0. { 0.6 } else { -0.6 }, 0.7, 0.), None),
        _ => (v(0., 0., 1.), None),
    }
}
