//! One frozen moment built from data, in the shape the renderer asks for.
use crate::face::{self, Head};
use crate::mats::*;
use crate::person;
use crate::place::Sky;
use crate::solid::*;
use crate::surface::At;
use reelcore::{m::*, scene::*};

pub struct Edge { pub groups: (usize, usize), pub heads: (usize, usize), pub solids: (usize, usize), pub col: V, /// toward the light
    pub from: V, pub sharp: f32, pub other: f32 }
pub struct Stage<'a> {
    pub ghosts: Vec<crate::ghost::Mask>, pub clean: Vec<u8>, pub background: bool,
    pub ashes:Vec<(usize,usize,usize,u8,u8,f32)>,
    pub drains: Vec<([usize; 3], [usize; 3], f32)>,
    /// Rim light along the outlines of people.
    pub edges: Vec<Edge>,
    /// Rim light of people using a power: (first group, end group, head, colour). Cracks in the floor.
    pub rims: Vec<(usize, usize, usize, V)>, pub scars: Vec<crate::film::power::Scar>,
    /// Something out of focus close to the lens.
    pub through: Option<crate::through::Through>,
    pub f: Frame, pub groups: Vec<Group>, pub heads: Vec<Head>, pub solids: Vec<Solid>, pub mats: &'a Mats, pub sky: Sky,
    pub fog: f32, pub fogh: f32, pub wet: f32, pub sea: f32, pub lit_sky: f32,
    /// Handprint in the dust: centre, way the surface faces, up, hand size, coat surface, clean surface.
    pub print: Option<(V, V, V, f32, u8, u8)>,
    /// Colour drained from everything but this surface.
    pub drain: (f32, u8),
    /// Coat surface that gathers dust, and the dust colour.
    pub dusty: Option<(u8, V)>,
    /// For the checker: hands that could not reach whom they touch (who, whom, metres short), sitting hips, and middles of bodies.
    pub short: Vec<(usize, usize, f32)>, pub sits: Vec<(usize, V, bool)>, pub middles: Vec<(usize, V)>, pub figs: Vec<(usize, crate::person::Fig, crate::person::Size)>,
    /// A rim of light on one person: their shape groups, head number, colour.
    pub aura: Option<(usize, usize, usize, V)>,
    /// For patterned and worn clothes: shape groups of one person (from, to) and the frames of their body.
    pub skins: Vec<(usize, usize, Vec<crate::costume::Bone>)>,
    /// What is drawn over the finished picture for a hit, and the number that lets a held picture be traced once.
    pub paint: Vec<crate::draw::Paint>, pub same: Option<u64>,
    /// Clay view below a line of the picture: camera, forward, up, tangent of half the view, line (0 top .. 1 bottom).
    pub clay: Option<(V, V, V, f32, f32)>,
    pub art: Option<crate::art::Art>,
    /// Solids before this number are the set and its things; the rest are parts of people and creatures.
    pub set_end: usize,
    /// Which shapes belong to whom: (who, groups, heads, solids), and what is in whose hand: (who, hand, solids).
    pub parts: Vec<(usize, (usize, usize), (usize, usize), (usize, usize))>,
    pub held: Vec<(usize, usize, usize, usize)>,
    pub blur: Option<Box<crate::mblur::Blur>>,
    /// Redraw the finished picture as a pencil manga page.
    pub manga: u8,
}
impl Stage<'_> {
    fn surface(&self, p: V, n: V, m: u8, g: i16) -> Mat {
        if g >= 1000 && g < 2000 { return self.face_mat(&self.heads[g as usize - 1000], p, n, m) }
        let mut m = m as usize;
        if g >= 0 && g < 1000 { if let Some((o, d, w)) = self.groups[g as usize].band { let k = (p - o).dot(d); if k > 0. && k < w && m + 1 < self.mats.d.len() { m += 1 } } }
        let mut clean = 0f32;
        let mut rim = 0f32;
        if let Some((o, nn, up, s, coat, cm)) = self.print { if m == coat as usize {
            let q = p - o;
            if q.dot(nn).abs() < 0.10 {
                let r = up.cross(nn).norm();
                let e = 0.004 * (noise(p * 140.) - 0.5);
                let d = crate::dhappa::hand_2d(q.dot(r), q.dot(up), s) + e;
                clean = ss(0.0022, -0.0012, d);
                rim = ss(0.013, 0.002, d) * (1. - clean);
                if clean > 0.5 { m = cm as usize }
            }
        } }
        let Some(d) = self.mats.d.get(m) else { return Mat::plain(v(0.5, 0., 0.5), 0.8, 0.02) };
        let (mut q, ln, uv) = self.place(p, g);
        // a patterned or worn cloth keeps its own grain fixed to the bone too
        if d.extra > 0 && (0..1000).contains(&g) { q = self.spot(p, n, g).p }
        if g >= 2000 { if let Some(page) = &self.solids[g as usize-2000].page { return page.paint(self.mats,d,q,ln,uv,p) } }
        let mut r = shade(d, &self.mats.tex, q, p, if g >= 2000 { ln } else { n }, if g >= 2000 || g < 0 { self.wet * ss(0.2, 0.8, n.1.max(0.35)) } else { self.wet * 0.25 }, uv);
        if let Some(a) = self.set_art(g) { a.paint(&mut r, d) }
        if let Some((coat, dc)) = self.dusty { if m == coat as usize {
            // dust lies on whatever faces up, and in blotches lower down
            let k = sat(ss(0.30, 0.95, n.1) * 0.55 + ss(0.50, 0.82, fbm(p * 5., 4)) * 0.22 + ss(0.66, 0.86, noise(p * 120.)) * 0.20) * (1. - clean);
            r.a = mixv(r.a, dc * (0.85 + 0.3 * noise(p * 210.)), k);
        } }
        if rim > 0. { if let Some((_, dc)) = self.dusty { r.a = mixv(r.a, dc * 1.1, rim * (0.25 + 0.55 * noise(p * 260.))) } }
        if self.drain.0 > 0. && m != self.drain.1 as usize { let l = r.a.dot(v(0.3, 0.6, 0.1)); r.a = mixv(r.a, v(l, l, l), self.drain.0); let le = r.e.dot(v(0.3, 0.6, 0.1)); r.e = mixv(r.e, v(le, le, le), self.drain.0) }
        // the blue air round a planet, thickest at its edge
        if d.kind == crate::mats::k::EARTH { let view = (self.f.cam - p).norm(); r.e = r.e + v(0.10, 0.32, 0.85) * (1. - n.dot(view).clamp(0., 1.)).powf(2.6) }
        if let Some((_, k)) = self.detail(p, g) { r.a = r.a * k }
        if let Some(e) = self.extra_at(d, g) { e.paint(&mut r, &self.spot(p, n, g), self.dot(p)) }
        if g < 0 || g >= 2000 { for s in &self.scars { s.paint(&mut r, p, n) } }
        r
    }
    /// Is this direction from the camera in the part of the picture shown as clay?
    #[inline(always)]
    fn is_clay(&self, d: V) -> bool { match self.clay { Some((_, f, u, tan, line)) => { let z = d.dot(f); z > 0. && 0.5 - d.dot(u) / z / tan * 0.5 > line } None => false } }
    #[inline(always)]
    fn place(&self, p: V, g: i16) -> (V, V, Option<(f32, f32)>) {
        if g >= 2000 {
            let s = &self.solids[g as usize - 2000];
            if s.endless() { return (p, v(0., 1., 0.), None) }
            let (i, q) = s.local(p);
            let (n, uv) = side(&s.add[i].s, q);
            // walls bigger than a person keep world-sized patterns that run on across parts
            (if let S::Cyl(r, ..) = s.add[i].s { if n.2 > 0.5 && r > 0.1 { v(q.0.atan2(q.2) * r, q.1, 0.) } else { q } } else { q }, n, uv)
        } else if g >= 1000 { (self.heads[g as usize - 1000].local(p), v(0., 0., 1.), None) } else if g >= 0 { (p - self.groups[g as usize].c, v(0., 0., 1.), None) } else { (p, v(0., 1., 0.), None) }
    }
    /// Lines and rivets of a costume part at this point: (raise, colour)
    #[inline(always)]
    fn detail(&self, p: V, g: i16) -> Option<(f32, f32)> {
        if g < 2000 { return None }
        let s = &self.solids[g as usize - 2000];
        let d = s.detail?;
        let (i, q) = s.local(p);
        if i != 0 { return None }
        Some(d.at(d.surf(q)))
    }
    /// The named look, if this hit is part of the set and not a person or creature.
    fn set_art(&self, g: i16) -> Option<&crate::art::Art> { if g < 0 || (g >= 2000 && (g as usize - 2000) < self.set_end) { self.art.as_ref() } else { None } }
    /// Patterns and wear on a hit: the surface's own, else what the named look puts on the set.
    fn extra_at(&self, d: &Def, g: i16) -> Option<&crate::surface::Extra> { let n = self.set_art(g).map_or(d.extra, |a| a.worn(d)); if n == 0 { None } else { self.mats.extras.get(n as usize - 1) } }
    fn extra(&self, d: &Def) -> Option<&crate::surface::Extra> { if d.extra == 0 { None } else { self.mats.extras.get(d.extra as usize - 1) } }
    /// How much surface one dot of a full-size picture covers at `p`.
    #[inline(always)]
    fn dot(&self, p: V) -> f32 { let far = if self.f.ortho > 0. { self.f.ortho * 2. } else { (self.f.cam - p).len() * self.f.fov.to_radians() }; (far / 900.).max(0.0004) }
    /// Where a point of headgear lies: round the head like a cap, flat on its crown.
    fn gear_at(&self, h: &Head, p: V, n: V, slot: usize) -> At {
        let q = h.local(p);
        let nl = v(n.dot(h.r), n.dot(h.u), n.dot(h.f));
        let r = 0.095;
        let wrap = if nl.1.abs() < 0.80 { Some((q.0.atan2(q.2) * r * h.s, q.1 * h.s, std::f32::consts::TAU * r * h.s)) } else { None };
        let edge = h.d.gear.get(slot).filter(|g| g.kind != crate::headgear::MASK).map(|g| (q.1 - g.bottom()).abs() * h.s);
        At { p: q * h.s, n: nl, wrap, edge }
    }
    /// Where a point lies on whatever owns it, in that owner's space.
    fn spot(&self, p: V, n: V, g: i16) -> At {
        let plain = At { p, n, wrap: None, edge: None };
        if g >= 2000 {
            let s = &self.solids[g as usize - 2000];
            if s.endless() { return plain }
            let a = &s.add[0];
            let q = into(&a.r, p - a.at);
            let mut nl = into(&a.r, n);
            // asked for the relief, before any normal exists: the side of the shape the point lies against
            if n.0 == 0. && n.1 == 0. && n.2 == 0. {
                nl = match a.s {
                    S::Box(b, _) | S::Chamfer(b, ..) | S::Wedge(b, _) => { let d = q.abs() - b; if d.0 >= d.1 && d.0 >= d.2 { v(q.0.signum(), 0., 0.) } else if d.1 >= d.2 { v(0., q.1.signum(), 0.) } else { v(0., 0., q.2.signum()) } }
                    _ => q.norm(),
                }
            }
            let mut x = At { p: q, n: nl, wrap: None, edge: None };
            let second = |b: V| { let (a, b, c) = (b.0 - q.0.abs(), b.1 - q.1.abs(), b.2 - q.2.abs()); a.max(b).min(a.min(b).max(c)).abs() };
            match a.s {
                S::Plate(pl, k) => {
                    let mean = ((pl.rx[0] + pl.rx[1] + pl.rz[0] + pl.rz[1]) * 0.25 + pl.th) * k;
                    let (sm, cm) = pl.mid.sin_cos();
                    let (px, pz) = (q.0, q.2 - (pl.cz[0] + pl.cz[1]) * 0.5 * k);
                    let u = (px * cm - pz * sm).atan2(px * sm + pz * cm) * mean;
                    x.wrap = Some((u, q.1, std::f32::consts::TAU * mean));
                    let mut e = pl.hy * k - q.1.abs();
                    if pl.half < std::f32::consts::PI - 0.02 { e = e.min(pl.half * mean - u.abs()) }
                    x.edge = Some(e.abs());
                }
                S::Box(b, _) | S::Chamfer(b, ..) | S::Wedge(b, _) => x.edge = Some(second(b)),
                S::Cyl(r, h, _) => if nl.1.abs() < 0.7 { x.wrap = Some((q.0.atan2(q.2) * r, q.1, std::f32::consts::TAU * r)); x.edge = Some((h - q.1.abs()).abs()) } else { x.edge = Some((r - (q.0 * q.0 + q.2 * q.2).sqrt()).abs()) },
                _ => {}
            }
            return x;
        }
        if g >= 0 && g < 1000 {
            // clothes: in the space of the nearest bone, so a pattern turns and bends with the limb
            let g = g as usize;
            if let Some((_, _, bones)) = self.skins.iter().find(|s| g >= s.0 && g < s.1) {
                let mut best = (1e9f32, 0);
                for (i, b) in bones.iter().enumerate() {
                    let q = p - b.o;
                    let t = q.dot(b.y).clamp(0., b.len);
                    let d = (q - b.y * t).len() - b.r;
                    if d < best.0 { best = (d, i) }
                }
                let b = &bones[best.1];
                let q = p - b.o;
                let q = v(q.dot(b.x), q.dot(b.y), q.dot(b.z));
                let nl = v(n.dot(b.x), n.dot(b.y), n.dot(b.z));
                return At { p: q, n: nl, wrap: Some((q.0.atan2(q.2) * b.r, q.1, std::f32::consts::TAU * b.r)), edge: None };
            }
            return At { p: p - self.groups[g].c, ..plain };
        }
        plain
    }
    fn face_mat(&self, h: &Head, p: V, n: V, m: u8) -> Mat {
        let d = &*h.d;
        let q = h.local(p);
        if d.part1 || d.aarav { return dada_face(h, q, m) }
        let a = v(q.0.abs(), q.1, q.2);
        let e0 = h.eye();
        let mut r = Mat { a: d.skin, ro: 0.58, sp: 0.028, e: v(0., 0., 0.), sss: 0.95, refl: 0., env: 0. };
        if (crate::headgear::LAST..=crate::headgear::FIRST).contains(&m) {
            let (slot, role) = crate::headgear::slot_role(m);
            let def = d.gear.get(slot).and_then(|g| self.mats.d.get(g.mats[role] as usize));
            let front = (h.f * 0.6 + (p - h.pos).norm()).norm();
            let mut x = def.map_or(r, |def| shade(def, &self.mats.tex, q, p, front, self.wet * 0.25, None));
            if let Some(e) = def.and_then(|d| self.extra(d)) { e.paint(&mut x, &self.gear_at(h, p, n, slot), self.dot(p)) }
            // the inside of a helmet or hood is dark cloth
            if role == 0 && d.gear.get(slot).is_some_and(|g| g.kind != crate::headgear::MASK && g.lining(q)) { x.a = x.a * 0.22; x.ro = 0.9; x.sp = 0.008 }
            return x;
        }
        match m {
            face::EYE => {
                let e = (q - v(e0.0 * q.0.signum(), e0.1, e0.2)).norm();
                let gz = h.gaze.norm();
                let an = e.dot(gz).clamp(-1., 1.).acos();
                let (ri, rp) = (mix(0.68, 0.58, d.old), mix(0.31, 0.25, d.old) * d.pupil);
                let ir = ss(ri, ri - 0.08, an);
                let lim = ss(ri - 0.16, ri - 0.05, an) * ir;
                let pu = ss(rp, rp - 0.06, an);
                let sx = 0.65 + 0.7 * noise(v(an * 9., (e.1 - gz.1).atan2(e.0 - gz.0) * 9., 1.));
                r.a = mixv(d.white, d.iris * sx, ir) * (1. - 0.65 * lim) * (1. - 0.97 * pu);
                if d.rot > 0. { r.a = r.a * (1. - 0.5 * ss(0.5, 1.15, an)) }
                r.ro = 0.03;
                r.sp = 0.07;
                r.sss = 0.;
                let cl = ss(0.13, 0.03, (e - (gz + v(-0.24, 0.28, 0.)).norm()).len());
                r.e = v(1.5, 1.42, 1.3) * (cl * 0.85 * self.f.exposure.recip().min(1.4));
                if d.glow > 0. {
                    let k = if d.rot > 0. { 0.72 * ir * (1. - 0.96 * pu) } else { ss(ri * 1.5, ri * 0.4, an) };
                    r.e += d.iris * (d.glow * k);
                }
            }
            face::HAIR if d.toy != 0 => { r.a = d.hairc * mix(0.85, 1.2, noise(v(q.0 * 90., q.1 * 30., q.2 * 60.))); r.ro = 0.36; r.sp = 0.045; r.sss = 0.05 }
            face::HAIR => { let n = noise(v(q.0 * 260., q.1 * 34., q.2 * 90.)); r.a = d.hairc * mix(0.55, 1.35, n); r.ro = 0.70; r.sp = 0.016; r.sss = 0.1 }
            face::MAW => { r.a = v(0.035, 0.008, 0.008); r.ro = 0.8; r.sp = 0.01; r.sss = 0. }
            face::ACC | face::ACC2 => { r.a = d.acc[(m == face::ACC2) as usize] * mix(0.9, 1.08, noise(q * 90.)); r.ro = 0.42; r.sp = 0.035; r.sss = 0.4 }
            face::ITEM => { r.a = v(0.32, 0.18, 0.08) * mix(0.8, 1.15, noise(v(q.0 * 40., q.1 * 160., q.2 * 160.))); r.ro = 0.45; r.sp = 0.035; r.sss = 0. }
            face::CANDY => {
                // a red and white twist
                let c = q - crate::toy::candy_at(d.s[13].0, d.s[13].1);
                let u = if d.bite == 3 { (q.1 * 260. + q.0 * 260.).sin() } else { (c.1.atan2(c.0) * 3. + (c.0 * c.0 + c.1 * c.1).sqrt() * 340.).sin() };
                r.a = mixv(v(0.62, 0.012, 0.02), v(0.82, 0.80, 0.76), ss(-0.15, 0.15, u)); r.ro = 0.12; r.sp = 0.06; r.sss = 0.2
            }
            face::SKIN if d.toy != 0 => {
                let warm = ss(0.036, 0., (a - v(0.040, -0.018, 0.074)).len());
                r.a = d.skin * mix(0.96, 1.05, noise(q * 45.));
                r.a = v(r.a.0 * (1. + 0.16 * warm), r.a.1 * (1. - 0.09 * warm), r.a.2 * (1. - 0.09 * warm));
                r.ro = 0.46; r.sp = 0.030; r.sss = 0.6;
            }
            face::TOOTH => { r.a = if d.rot > 0. { v(0.34, 0.30, 0.17) } else { v(0.72, 0.69, 0.60) }; r.ro = 0.25; r.sp = 0.05; r.sss = 0.4 }
            _ => {
                let f = fbm(q * 55., 3);
                r.a = d.skin * mix(0.92, 1.08, f);
                r.ro = mix(0.60, 0.54, f);
                let sock = ss(0.030, 0.012, (a - e0 - v(0., 0., 0.018)).len());
                r.a = mixv(r.a, v(r.a.0 * 0.70, r.a.1 * 0.56, r.a.2 * 0.58), sock * (0.05 + 0.42 * d.old));
                // blood under the skin of cheeks, nose and ears
                let warm = ss(0.034, 0., (a - v(0.040, -0.017, 0.072)).len()) + 0.6 * ss(0.016, 0., (q - v(0., d.s[7].0, d.s[7].1)).len()) + 0.5 * ss(0.070, 0.080, a.0);
                if d.rot <= 0. { r.a = v(r.a.0 * (1. + 0.14 * warm), r.a.1 * (1. - 0.08 * warm), r.a.2 * (1. - 0.08 * warm)) }
                if d.beard > 0. { let b = ss(-0.022, -0.045, q.1 - 0.5 * (0.05 - q.2).max(0.)) * ss(0., 0.03, q.2); r.a = mixv(r.a, r.a * 0.72, b * 0.6) }
                if d.rot > 0. {
                    let ve = (fbm(v(q.0 * 24., q.1 * 9., q.2 * 24.), 3) - 0.5).abs();
                    let k = ss(0.44, 0.62, fbm(q * 15. + v(2., 5., 1.), 4));
                    r.a = mixv(r.a, r.a * 0.32, k * 0.7 * d.rot) * mix(1., mix(0.60, 1., ss(0., 0.024, ve)), d.rot);
                    r.a = mixv(r.a, r.a * 0.18, ss(0.036, 0.014, (a - e0 - v(0., 0., 0.016)).len()) * d.rot);
                    r.ro = mix(0.55, 0.85, k); r.sp = 0.025;
                    r.sss = 0.35;
                }
                if d.natural && d.rot <= 0. {
                    // skin that is not one flat colour: blotches, a little red, shade round the nose and under the lip
                    let n1 = noise(q * 38. + v(3., 1., 7.)) - 0.5;
                    let n2 = noise(q * 150.) - 0.5;
                    r.a = v(r.a.0 * (1. + 0.10 * n1 + 0.07 * n2), r.a.1 * (1. - 0.02 * n1 + 0.07 * n2), r.a.2 * (1. - 0.06 * n1 + 0.07 * n2));
                    let under = ss(0.017, 0.004, (v(q.0 * 0.6, q.1, q.2) - v(0., d.s[13].0 - 0.0165, d.s[13].1 - 0.004)).len());
                    let side = ss(0.011, 0.002, (a - v(d.s[8].0 + 0.007, d.s[8].1 + 0.004, d.s[8].2 - 0.012)).len());
                    let k = 0.16 * under + 0.20 * side;
                    r.a = v(r.a.0 * (1. - 0.75 * k), r.a.1 * (1. - k), r.a.2 * (1. - k));
                }
                if m == face::LIP { r.a = mixv(r.a, d.lip, 0.70); r.ro = 0.50; r.sp = 0.03 }
                if m == face::LIP && d.natural {
                    // softer shine and a dark line where the lips meet
                    r.ro = 0.64; r.sp = 0.018;
                    let y = q.1 - d.s[13].0 - h.smile * mix(13., 7., sat((d.s[13].2 - 0.011) / 0.01)) * a.0 * a.0;
                    let seam = ss(0.0016, 0.0002, y.abs()) * ss(0.2, 0.0, h.mouth);
                    r.a = r.a * (1. - 0.55 * seam);
                }
                if h.tear > 0. { let t = ss(0.0045, 0.002, (a.0 - e0.0 - 0.003 * (q.1 * 90.).sin()).abs()) * ss(e0.1 - 0.012, e0.1 - 0.02, q.1) * ss(-0.062, -0.03, q.1) * h.tear; r.ro = mix(r.ro, 0.05, t); r.sp = mix(r.sp, 0.08, t) }
            }
        }
        r
    }
}
impl World for Stage<'_> {
    fn fr(&self) -> &Frame { &self.f }
    fn draw_ortho(&self) -> bool { !self.clean.is_empty() }
    fn drawing(&self) -> bool { !self.background && (!self.ghosts.is_empty() || !self.paint.is_empty() || self.blur.is_some() || self.manga > 0 || self.through.is_some()) }
    fn draw(&self, img: &mut [u8], s: &Screen) { if !self.clean.is_empty() { crate::ghost::blend(img,&self.clean,s,&self.ghosts,self.f.t,self.f.ortho); if self.f.ortho>0. { return } } if let Some(b) = &self.blur { b.draw(img, s, &self.held) } if self.manga > 0 { let near = self.paint.iter().find(|p| p.n >= -1 && p.n <= p.stop + p.release).map(|p| p.point); self.manga(img, s, near) } else { crate::draw::draw(&self.paint, img, s) } if let Some(t) = &self.through { t.draw(img, s.w, s.h) } }
    fn same_as(&self) -> Option<u64> { self.same }
    #[inline(always)] fn groups(&self) -> &[Group] { &self.groups }
    #[inline(always)] fn is_shell(&self, g: &Group) -> bool { person::is_shell(g) }
    #[inline(always)] fn shell(&self, g: &Group, p: V, d0: f32) -> (f32, u8) { person::shell(g, p, d0) }
    #[inline(always)] fn finish(&self, g: &Group, d: f32, p: V) -> f32 { person::finish(g, d, p) }
    fn heads(&self) -> usize { self.heads.len() }
    #[inline(always)] fn head_ball(&self, i: usize) -> (V, f32) { let h = &self.heads[i]; (h.pos, face::ball(h)) }
    #[inline(always)] fn head(&self, i: usize, p: V) -> (f32, u8) { face::head(&self.heads[i], p) }
    fn props(&self) -> i32 { self.solids.len() as i32 }
    #[inline(always)] fn prop(&self, i: i32, p: V, b: &mut D3) { self.solids[i as usize].hit(i, p, b) }
    #[inline(always)] fn prop_bound(&self, i: i32, p: V) -> f32 { self.solids[i as usize].bound(p) }
    fn height(&self, p: V, m: u8, g: i16) -> f32 {
        if g >= 1000 && g < 2000 { let h = &self.heads[g as usize - 1000]; let q = h.local(p); if (crate::headgear::LAST..=crate::headgear::FIRST).contains(&m) { let (slot, role) = crate::headgear::slot_role(m); let Some(x) = self.heads[g as usize - 1000].d.gear.get(slot) else { return 0. }; return self.mats.d.get(x.mats[role] as usize).map_or(0., |d| relief(d, q, p, v(0., 0., 1.), self.f.t, self.sea) + self.extra(d).filter(|e| e.raised() && self.dot(p) < 0.003).map_or(0., |e| e.height(&self.gear_at(&self.heads[g as usize - 1000], p, (p - self.heads[g as usize - 1000].pos).norm(), slot), self.dot(p)))) + x.seam(q, role) } if h.d.aarav && m==face::SKIN { return aarav_height(q) } if h.d.part1 || h.d.aarav { return dada_height(q, m) } return if m == face::SKIN || m == face::LIP { 0.00020 * noise(q * 420.) + 0.00022 * fbm(q * 95., 2) * (1. + 2. * self.heads[g as usize - 1000].d.old) } else { 0. } }
        let Some(d) = self.mats.d.get(m as usize) else { return 0. };
        let (mut q, n, _) = self.place(p, g);
        if d.extra > 0 && (0..1000).contains(&g) { q = self.spot(p, v(0., 0., 0.), g).p }
        // a painted set is flat
        let rough = if self.set_art(g).is_some_and(|a| a.flat > 0.5) { 0. } else { 1. };
        rough * relief(d, q, p, n, self.f.t, self.sea) + self.detail(p, g).map_or(0., |x| x.0) + self.extra_at(d, g).filter(|e| e.raised() && self.dot(p) < 0.003).map_or(0., |e| e.height(&self.spot(p, v(0., 0., 0.), g), self.dot(p)))
    }
    fn material(&self, p: V, n: V, m: u8, g: i16) -> Mat {
        if self.clay.is_some_and(|c| self.is_clay(p - c.0)) { return Mat { a: v(0.60, 0.59, 0.56), ro: 0.85, sp: 0.015, e: v(0., 0., 0.), sss: 0.15, refl: 0., env: 0. } }
        let glow = |r: &mut Mat| { for &(a, b, head, c) in self.aura.iter().chain(&self.rims) {
            let mine = (g >= 0 && (g as usize) >= a && (g as usize) < b) || g as i32 == 1000 + head as i32;
            if mine {
                let view = (self.f.cam - p).norm();
                let edge = (1. - n.dot(view).abs()).clamp(0., 1.).powf(2.2);
                let lick = 0.65 + 0.7 * noise(v(p.0 * 14., p.1 * 9. - self.f.t * 7., p.2 * 14.));
                r.e += c * (edge * lick);
            }
        }
            // rim light: only where the surface turns away from the lens, brighter on the side of the light
            for e in &self.edges {
                let i = g as usize;
                let face = g >= 1000 && g < 2000;
                let mine = g >= 0 && if face { (e.heads.0..e.heads.1).contains(&(i - 1000)) } else if g >= 2000 { (e.solids.0..e.solids.1).contains(&(i - 2000)) } else { (e.groups.0..e.groups.1).contains(&i) };
                if !mine { continue }
                let view = (self.f.cam - p).norm();
                let turn = (1. - n.dot(view).abs()).clamp(0., 1.);
                let side = e.other + (1. - e.other) * ss(-0.15, 0.65, n.dot(e.from));
                let grey = (e.col.0 + e.col.1 + e.col.2) / 3.;
                if self.manga > 0 {
                    // a drawn look takes a crisp narrow line, paler than the light, not a soft wash that turns into patches
                    let pale = e.col * 0.6 + v(grey, grey, grey) * 0.4;
                    r.e += pale * (ss(0.70, 0.82, turn) * side * if face { 0.16 } else { 0.28 });
                } else {
                    // faces keep a thinner, weaker edge, so that they are never washed out
                    let edge = turn.powf(e.sharp + if face { 0.9 } else { 0. });
                    let lit = 0.45 + (r.a.0 + r.a.1 + r.a.2).min(1.8) * 0.28;
                    r.e += e.col * (edge * side * lit * if face { 0.6 } else { 1. });
                }
            }
        };
        let mut mat = self.surface(p,n,m,g);
        for &(lo,hi,head,skin,nail,k) in &self.ashes {
            let body=g>=0 && g<1000 && (lo..hi).contains(&(g as usize)) && (m==skin || m==nail);
            let face=g as usize==1000+head && (m==face::SKIN || m==face::LIP);
            if body || face {
                let q=if face { self.heads[head].local(p) } else { self.place(p,g).0 };
                let vein=ss(0.036,0.003,(fbm(v(q.0*42.,q.1*16.,q.2*38.),3)-0.5).abs());
                mat.a=mixv(mat.a,crate::json::hex("#6f7270").unwrap()*(1.-0.19*vein),k);
                break
            }
        }
        if !self.drains.is_empty() && g >= 0 {
            let (kind, index) = if g >= 2000 { (2, g - 2000) } else if g >= 1000 { (1, g - 1000) } else { (0, g) };
            for (lo, hi, k) in &self.drains {
                if (lo[kind]..hi[kind]).contains(&(index as usize)) {
                    let tint = v(0.5840784, 0.6724432, 0.7912979); // linear sRGB #c9d6e6
                    let grey = |c: V| mixv(c, tint * c.dot(v(0.2126,0.7152,0.0722)), *k);
                    mat.a = grey(mat.a);
                    mat.e = grey(mat.e);
                    break;
                }
            }
        }
        glow(&mut mat);
        mat
    }
    fn env(&self, p: V, r: V, ro: f32) -> V {
        // what reads as polished metal is contrast: a bright horizon, a darker zenith, dark ground,
        // and each lamp as a patch with a soft upright strip under it. No stars: they would sparkle.
        let s = &self.sky;
        let low = s.haze(r);
        let blur = 0.04 + 0.55 * ro * ro;
        let mut c = mixv(low * 0.22 + s.ground * 0.16, mixv(low * 0.85, s.top * 0.35, sat(r.1 * 1.5).powf(0.55)), ss(-blur, blur, r.1));
        c = c * (1. + self.lit_sky) + s.amb * 0.20;
        let band = (r.1 - 0.14) / (0.06 + blur);
        c += (low * 0.45 + s.amb * 0.4) * (-band * band).exp();
        let soft = 0.008 + ro * ro * 0.40;
        let flat = (r.0 * r.0 + r.2 * r.2).sqrt().max(1e-4);
        for l in &self.f.lights {
            let q = l.p - p;
            let d = q.len();
            let (ld, mut at) = if l.sun { (l.dir, 1.) } else { (q * (1. / d.max(1e-4)), 1. / (d * d + 0.6)) };
            if l.range > 0. { let k = 1. - (d / l.range).powi(2); if k <= 0. { continue } at *= k * k }
            let spot = ss(1. - soft * 3., 1. - soft * 0.4, r.dot(ld));
            let turn = (r.0 * ld.0 + r.2 * ld.2) / (flat * (ld.0 * ld.0 + ld.2 * ld.2).sqrt().max(1e-4));
            let strip = ss(1. - soft * 4., 1. - soft, turn) * ss(-0.35, -0.1, r.1) * ss(0.85, 0.5, r.1);
            c += l.c * (at * (spot * 1.8 + strip * 0.55) / (1. + 2.5 * ro));
        }
        c
    }
    fn sky(&self, _o: V, d: V) -> V { if self.clay.is_some() && self.is_clay(d) { return v(0.56, 0.56, 0.54) } self.sky.look(d, self.f.t) * (1. + self.lit_sky) }
    fn air(&self, o: V, d: V, t: f32, col: V) -> V {
        if self.fog <= 0. { return col }
        let t = if t > 900. { if self.fogh > 0. { 160. } else { return col } } else { t };
        // thicker near the ground when `fogh` is set
        let k = if self.fogh > 0. { let (y0, y1) = (o.1.max(0.), (o.1 + d.1 * t).max(0.)); let a = |y: f32| (-y / self.fogh).exp(); let m = if (y1 - y0).abs() < 0.05 { a(y0) } else { self.fogh * (a(y0) - a(y1)) / (y1 - y0) }; let p = o + d * t.min(9.) * 0.6; m * (0.72 + 0.56 * fbm(v(p.0 * 0.45 + self.f.t * 0.10, p.1 * 0.8, p.2 * 0.45), 3)) } else { 1. };
        let a = 1. - (-(t * self.fog * k).powf(1.25)).exp();
        mixv(col, self.sky.haze(d) * (1. + self.lit_sky), a)
    }
    fn gobo(&self, l: &Light, p: V) -> f32 {
        match l.gobo {
            1 => { let q = (p - l.p).norm(); let a = q.1 / (q.0 * q.0 + q.2 * q.2).sqrt().max(0.05) * 13.; let q = (a - a.floor() - 0.5).abs(); 0.03 + 0.97 * ss(0.27, 0.17, q) }
            2 => { let q = if l.sun { p - l.dir * (p.1 / l.dir.1.max(0.1)) } else { (p - l.p).norm() * 6. }; ss(0.40, 0.56, fbm(q * 1.5 + v(0.12 * (self.f.t * 0.9).sin(), 0., 0.10 * (self.f.t * 0.7).cos()), 3)) }
            _ => 1.,
        }
    }
}
