//! What the renderer needs to know about a world. Metres, y up.
use crate::accel::Rec;
use crate::m::*;

#[derive(Clone, Copy)]
pub struct Cap { pub a: V, pub b: V, pub ra: f32, pub rb: f32, pub ba: V, pub iv: f32 }
pub fn c(a: V, b: V, ra: f32, rb: f32) -> Cap {
    let ba = b - a;
    Cap { a, b, ra, rb, ba, iv: 1. / ba.dot(ba).max(1e-9) }
}
impl Cap {
    #[inline(always)]
    pub fn d(&self, p: V) -> f32 {
        let pa = p - self.a;
        let h = sat(pa.dot(self.ba) * self.iv);
        (pa - self.ba * h).len() - mix(self.ra, self.rb, h)
    }
}
/// Capsules melted together with softness `k`. `disp` picks the surface detail in `World::finish` or a shaped shell in
/// `World::shell`. `band`: point, direction and width of a coloured border on cloth. `boxy`: bounded by its box, not a ball.
#[derive(Clone)]
pub struct Group { pub extent: V, pub c: V, pub r: f32, pub caps: Vec<Cap>, pub k: f32, pub mat: u8, pub disp: u8, pub band: Option<(V, V, f32)>, pub side: V, pub cut: Option<f32>, pub boxy: bool }
impl Group {
    pub fn new(caps: Vec<Cap>, k: f32, mat: u8, disp: u8) -> Group {
        assert!(caps.len() <= 512, "a group holds at most 512 capsules, this one has {}", caps.len());
        let mut lo = v(1e9, 1e9, 1e9);
        let mut hi = -lo;
        for c in &caps {
            for (p, r) in [(c.a, c.ra), (c.b, c.rb)] {
                lo = v(lo.0.min(p.0 - r), lo.1.min(p.1 - r), lo.2.min(p.2 - r));
                hi = v(hi.0.max(p.0 + r), hi.1.max(p.1 + r), hi.2.max(p.2 + r))
            }
        }
        let c = (lo + hi) * 0.5;
        Group { extent: hi - c + v(0.022, 0.022, 0.022), c, r: (hi - c).len() + 0.022, caps, k, mat, disp, band: None, side: v(1., 0., 0.), cut: None, boxy: false }
    }
    #[inline(always)]
    pub fn bound(&self, p: V) -> f32 { if self.boxy { bx(p - self.c, self.extent) } else { (p - self.c).len() - self.r } }
}
/// `ci`, `co`: cosines of the inner and outer cone; `co` of -2 = shines everywhere. `soft`: higher is a harder shadow, 0 = casts none.
/// `fog`: glow in the air. `skip`: length near the lamp that casts no shadow (its own glass). `sun`: parallel light coming FROM `dir`.
#[derive(Clone, Copy)]
pub struct Light { pub p: V, pub c: V, pub dir: V, pub ci: f32, pub co: f32, pub soft: f32, pub fog: f32, pub skip: f32, pub sun: bool, pub gobo: u8, pub range: f32 }
impl Light { pub const DEF: Light = Light { p: v(0., 2., 0.), c: v(1., 1., 1.), dir: v(0., -1., 0.), ci: 0., co: -2., soft: 14., fog: 0., skip: 0.05, sun: false, gobo: 0, range: 0. }; }
/// Soft glowing dot (dust, embers).
#[derive(Clone, Copy)]
pub struct Part { pub p: V, pub r: f32, pub c: V }
/// Dot or streak in front of the picture. `to`: other end of a streak. `cover` 0 adds light, 1 covers what is behind.
#[derive(Clone, Copy)]
pub struct Sprite { pub p: V, pub to: V, pub r: f32, pub c: V, pub cover: f32 }

/// A shaft of light in the air: a cone from `p` along `d`, `len` metres long. `ci`, `co`: cosines of the inner and outer half angle. `dust` 0..1: how uneven the air is.
#[derive(Clone, Copy)]
pub struct Beam { pub p: V, pub d: V, pub ci: f32, pub co: f32, pub len: f32, pub c: V, pub dust: f32 }
/// Rays spreading from a bright spot, broken by whatever stands in front of it. `r`: size of the spot in metres.
#[derive(Clone, Copy)]
pub struct Rays { pub p: V, pub r: f32, pub c: V }

/// Final look. The defaults are the dark filmic grade of the first film.
#[derive(Clone, Copy)]
pub struct Look {
    pub sat: f32, pub contrast: f32, pub vig: f32, pub corner: f32, pub grain: f32, pub bloom: f32, pub tone: f32,
    pub shadow_tint: V, pub gain: V, pub toon: f32, pub line: f32, pub line_c: V, pub edge_blur: f32, pub invert: bool, pub fade: f32, pub fade_c: V,
}
impl Default for Look {
    fn default() -> Look { Look { sat: 1., contrast: 1., vig: 0., corner: 1.15, grain: 0.030, bloom: 1., tone: 1., shadow_tint: v(-0.006, 0.002, 0.010), gain: v(1.02, 1., 1.02), toon: 0., line: 0., line_c: v(0.02, 0.018, 0.03), edge_blur: 0., invert: false, fade: 0., fade_c: v(0., 0., 0.) } }
}
/// Camera, light and grade of one frame.
#[derive(Clone)]
pub struct Frame {
    /// Rings of bent air running outward from a point. Empty = none.
    pub ripples: Vec<Ripple>,
    pub cam: V, pub tgt: V, pub fov: f32, pub roll: f32, pub focus: f32, pub dof: f32, pub t: f32, pub fr: i32,
    /// Half picture height in metres for a camera without perspective; 0 = normal lens.
    pub ortho: f32,
    pub lights: Vec<Light>, pub parts: Vec<Part>, pub sprites: Vec<Sprite>, pub vols: Vec<crate::vol::Vol>,
    /// Cinema light, drawn small and laid over the picture. Empty and 0 = none.
    pub beams: Vec<Beam>, pub rays: Vec<Rays>, pub streak: f32,
    pub amb: V, pub hemi: (V, V), pub exposure: f32, pub look: Look,
    /// Ray steps and longest ray. Above 16 m a second, coarser grid carries the distance.
    pub steps: i32, pub tmax: f32,
    /// Fixed corner of the fine grid (32 x 12 x 32 m). None = placed around what the camera looks at.
    pub org: Option<V>,
    /// Match detail to the lens. Off only for the first film, which was tuned without it.
    pub lod: bool,
    /// How unlike four corner pixels may be (0..1 of screen brightness) before the pixels between them are traced too. 0 = trace all.
    pub lazy: f32,
    /// Extra samples on an edge pixel (3 = best), and how alike four corners' shadow must be to fill between them.
    pub aa: u8, pub vis_tol: f32,
    /// A lamp giving less than this share of the light at a point casts no shadow there. 0 = every lamp does.
    pub shadow_cut: f32,
}
#[derive(Clone, Copy)]
pub struct Ripple { pub p: V, /// radius and width of the ring in metres
    pub r: f32, pub w: f32, pub k: f32 }
impl Default for Frame {
    fn default() -> Frame { Frame { ripples: vec![], cam: v(0., 1., 2.), tgt: v(0., 1., 0.), fov: 40., roll: 0., focus: 2., dof: 0., t: 0., fr: 0, ortho: 0., lights: vec![], parts: vec![], sprites: vec![], vols: vec![], beams: vec![], rays: vec![], streak: 0., amb: v(0.010, 0.010, 0.014), hemi: (v(0.55, 0.5, 0.48), v(1., 1., 1.1)), exposure: 1., look: Look::default(), steps: 190, tmax: 16., org: None, lod: true, lazy: 0.004, aa: 3, vis_tol: 0.08, shadow_cut: 0. } }
}
/// Surface: albedo, roughness, specular, glow, light under the skin, mirror amount.
pub struct Mat { pub a: V, pub ro: f32, pub sp: f32, pub e: V, pub sss: f32, pub refl: f32, /// how much of the place round it the surface mirrors in its own colour (polished metal), 0 = none
    pub env: f32 }
impl Mat { pub fn plain(a: V, ro: f32, sp: f32) -> Mat { Mat { a, ro, sp, e: v(0., 0., 0.), sss: 0., refl: 0., env: 0. } } }

/// Distance, material, owner. Owners: group index, 1000 + head index, -1 the set, anything else is the world's own.
pub type D3 = (f32, u8, i16);

/// A frozen moment of a film. Every distance must be true or too short, never too long.
pub trait World: Sync {
    fn fr(&self) -> &Frame;
    fn groups(&self) -> &[Group] { &[] }
    fn is_shell(&self, _g: &Group) -> bool { false }
    /// Shaped cloth: `d0` is the smooth union of `caps[2..]`.
    fn shell(&self, g: &Group, _p: V, d0: f32) -> (f32, u8) { (d0, g.mat) }
    /// Surface detail of a plain group, within 2 cm of the plain shape.
    fn finish(&self, _g: &Group, d: f32, _p: V) -> f32 { d }
    fn heads(&self) -> usize { 0 }
    /// Centre and radius that surely hold head `i`.
    fn head_ball(&self, _i: usize) -> (V, f32) { (v(0., 0., 0.), 0.) }
    fn head(&self, _i: usize, _p: V) -> (f32, u8) { (1e9, 0) }
    /// Hand-written set with numbered parts 0..128 (see `accel::Rec`).
    fn room<R: Rec>(&self, _p: V, _rc: &mut R) -> (f32, u8) { (1e9, 0) }
    const ROOM: bool = false;
    /// Free-standing things, any number.
    fn props(&self) -> i32 { 0 }
    fn prop(&self, _i: i32, _p: V, _b: &mut D3) {}
    /// Quick lower bound for prop `i`; must be cheap.
    fn prop_bound(&self, i: i32, p: V) -> f32 { let mut b = (1e9, 0, 0); self.prop(i, p, &mut b); b.0 }
    /// Small surface relief in metres.
    fn height(&self, _p: V, _m: u8, _g: i16) -> f32 { 0. }
    fn material(&self, p: V, n: V, m: u8, g: i16) -> Mat;
    fn sky(&self, _o: V, _d: V) -> V { v(0., 0., 0.) }
    /// What a polished surface at `p` sees along `r`: sky, ground and lamps, without tracing. Asked only where `Mat::env` is set.
    fn env(&self, p: V, r: V, _ro: f32) -> V { self.sky(p, r) }
    /// Air between the camera and what was hit (`t` is 1000 for sky): mist, haze.
    fn air(&self, _o: V, _d: V, _t: f32, col: V) -> V { col }
    /// Pattern a lamp throws (slats, leaves), 0..1. Asked only for lights that shine everywhere (`co` below -1) or have `gobo`.
    fn gobo(&self, _l: &Light, _p: V) -> f32 { 1. }
    /// Drawing on the finished picture (lines, flecks, drawn looks). `drawing` true asks for `Screen::n` to be filled.
    fn drawing(&self) -> bool { false }
    fn draw_ortho(&self) -> bool { false }
    fn draw(&self, _img: &mut [u8], _s: &Screen) {}
    /// Two pictures with the same number here have the same shapes, lights and camera, so the traced one is used again.
    fn same_as(&self) -> Option<u64> { None }
}
/// What lies behind each dot of a finished picture: how far, whose (`Hit` number) and which way the surface faces, and the lens.
pub struct Screen<'a> { pub w: usize, pub h: usize, pub cam: V, pub f: V, pub r: V, pub u: V, pub th: f32, pub z: &'a [f32], pub id: &'a [u32], pub n: &'a [V] }
impl Screen<'_> {
    /// Point in the world to (x, y in dots, depth along the lens, dots per metre there).
    pub fn project(&self, p: V) -> Option<(f32, f32, f32, f32)> {
        let d = p - self.cam;
        let z = d.dot(self.f);
        if z < 0.05 { return None }
        let q = z * self.th;
        let asp = self.w as f32 / self.h as f32;
        Some(((d.dot(self.r) / (q * asp) * 0.5 + 0.5) * self.w as f32, (0.5 - d.dot(self.u) / q * 0.5) * self.h as f32, z, 0.5 * self.h as f32 / q))
    }
    /// The ray through a dot.
    pub fn ray(&self, x: f32, y: f32) -> V {
        let asp = self.w as f32 / self.h as f32;
        let sx = (x / self.w as f32 * 2. - 1.) * self.th * asp;
        let sy = (1. - y / self.h as f32 * 2.) * self.th;
        (self.f + self.r * sx + self.u * sy).norm()
    }
    /// Group or head number of what is seen at dot `i`: None for sky.
    pub fn owner(&self, i: usize) -> Option<i32> { let id = self.id[i]; if id == u32::MAX { None } else { Some((id >> 8) as i32 - 5) } }
}
/// The whole scene at one point, nothing skipped. `accel` must agree with this.
pub fn map<W: World>(w: &W, p: V) -> D3 {
    let mut b = if W::ROOM { let r = w.room(p, &mut crate::accel::All); (r.0, r.1, -1i16) } else { (1e9, 0, -1i16) };
    for (i, g) in w.groups().iter().enumerate() {
        let bd = g.bound(p);
        if bd >= b.0 { continue }
        if bd > 0.08 { b = (bd.max(0.05), g.mat, i as i16); continue }
        if w.is_shell(g) {
            let mut d0 = 1e9f32;
            for c in &g.caps[2..] { d0 = smin(d0, c.d(p), g.k) }
            let d = w.shell(g, p, d0);
            if d.0 < b.0 { b = (d.0, d.1, i as i16) }
            continue;
        }
        let mut d = 1e9f32;
        for c in &g.caps { d = smin(d, c.d(p), g.k) }
        let d = w.finish(g, d, p);
        if d < b.0 { b = (d * 0.95, g.mat, i as i16) }
    }
    for i in 0..w.heads() {
        let (o, r) = w.head_ball(i);
        let bd = (p - o).len() - r;
        if bd >= b.0 { continue }
        if bd > 0.1 { b = (bd.max(0.04), 0, 1000 + i as i16); continue }
        let d = w.head(i, p);
        if d.0 < b.0 { b = (d.0, d.1, 1000 + i as i16) }
    }
    for i in 0..w.props() { if w.prop_bound(i, p) < b.0 { w.prop(i, p, &mut b) } }
    b
}
