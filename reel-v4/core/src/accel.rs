//! Per-frame cell grid over the distance field ("Lipschitz pruning", Barbier et al. 2025, on the CPU).
//! Cells are analysed the first time a ray enters. Empty cells hold one safe step length; others hold only the shapes,
//! and of those only the capsules, that can matter inside, plus saved distances on a fine grid.
//! Two sizes: 1/16 m cells around the action, and 1/2 m cells for everything up to 128 m away (only when `Frame::tmax` > 16).
use crate::{m::*, scene::*};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};

pub const SAFE: f32 = -1.;
pub const SBAND: f32 = 0.002; // how close soft shadows need to look, which forgive more
const NEAR: f32 = 0.08; // shapes further than this are only looked at when nothing nearer was found
const FINE: f32 = 2.; // metres from the camera
const NB: (usize, usize, usize) = (64, 24, 64); // blocks of 8x8x8 cells
const BLOCKS: usize = NB.0 * NB.1 * NB.2;
const POOL: usize = 1 << 29;
const LISTS: i32 = 48; // more props than this and each block keeps its own short list

/// How `World::room` reports its parts. Part numbers are 0..128 and must be unique per line.
pub trait Rec { fn want(&self, id: u32) -> bool; fn put(&mut self, id: u32, d: f32);
    #[inline(always)] fn any(&self, ids: &[u32]) -> bool { ids.iter().any(|i| self.want(*i)) } }
pub struct All;
impl Rec for All { #[inline(always)] fn want(&self, _: u32) -> bool { true } #[inline(always)] fn put(&mut self, _: u32, _: f32) {} }
pub struct Only(pub u128);
impl Rec for Only { #[inline(always)] fn want(&self, id: u32) -> bool { self.0 >> id & 1 != 0 } #[inline(always)] fn put(&mut self, _: u32, _: f32) {} }
struct Probe([f32; 128]);
impl Rec for Probe { fn want(&self, _: u32) -> bool { true } fn put(&mut self, id: u32, d: f32) { let e = &mut self.0[id as usize]; *e = e.min(d) } }

/// Zeroed memory from the system; pages cost nothing until touched.
struct Raw { p: *mut u32, _v: Vec<u32> }
impl Raw { fn new(n: usize) -> Raw { let mut v = vec![0u32; n]; Raw { p: ((v.as_mut_ptr() as usize + 31) & !31) as *mut u32, _v: v } } }
/// Grid memory, kept from frame to frame so the system does not hand out fresh pages every time.
pub struct Mem { blk: [Option<Raw>; 2], idx: [Option<Raw>; 2], pool: Raw,
    /// The last traced pictures that may be used again (see `World::same_as`).
    pub keep: Vec<(u64, Box<dyn std::any::Any + Send>)> }
unsafe impl Send for Mem {}
unsafe impl Sync for Mem {}
impl Mem {
    pub fn new() -> Mem { Mem { blk: [Some(Raw::new(BLOCKS + 8)), None], idx: [Some(Raw::new(BLOCKS * 512 + 8)), None], pool: Raw::new(POOL + 8), keep: vec![] } }
    /// Forgets the last frame: only blocks that were looked into are wiped.
    fn reset(&mut self, far: bool) {
        for l in 0..if far { 2 } else { 1 } {
            if self.blk[l].is_none() { self.blk[l] = Some(Raw::new(BLOCKS + 8)); self.idx[l] = Some(Raw::new(BLOCKS * 512 + 8)); continue }
            let (b, i) = (self.blk[l].as_ref().unwrap().p, self.idx[l].as_ref().unwrap().p);
            unsafe { for k in 0..BLOCKS { if *b.add(k) != 0 { *b.add(k) = 0; std::ptr::write_bytes(i.add(k * 512), 0, 512) } } }
        }
    }
}
impl Default for Mem { fn default() -> Mem { Mem::new() } }

/// One grid. Lengths in metres.
#[derive(Clone, Copy)]
struct Lv { inv: f32, half: f32, bhalf: f32, org: V, reach: f32, near: f32, big: f32, blk: *const u32, idx: *const u32 }
impl Lv { fn new(inv: f32, org: V, blk: *const u32, idx: *const u32) -> Lv { let k = 16. / inv; Lv { inv, half: 0.8661 / inv, bhalf: 0.8661 * 8. / inv, org, reach: 0.35 * k, near: NEAR * k, big: k, blk, idx } } }
pub struct Accel<'a, W: World> { pub w: &'a W, lv: [Lv; 2], n: usize, pool: *mut u32, top: AtomicUsize, cam: V, zk: f32, zo: f32 }
unsafe impl<W: World> Sync for Accel<'_, W> {}

const HEAD_W: usize = 16; // header; then the shapes; then the saved distances
const PK: usize = 72; // 8 capsules: ax ay az bx by bz iv ra (rb-ra)
#[inline(always)]
unsafe fn caps8(k: *const f32, p: V) -> [f32; 8] {
    let k = &*(k as *const [[f32; 8]; 9]);
    let mut o = [0f32; 8];
    for i in 0..8 {
        let (x, y, z) = (p.0 - k[0][i], p.1 - k[1][i], p.2 - k[2][i]);
        let h = ((x * k[3][i] + y * k[4][i] + z * k[5][i]) * k[6][i]).max(0.).min(1.);
        let (x, y, z) = (x - k[3][i] * h, y - k[4][i] * h, z - k[5][i] * h);
        o[i] = (x * x + y * y + z * z).sqrt() - (k[7][i] + k[8][i] * h);
    }
    o
}
/// Smooth union of `n` packs. Capsules further than `kk` above the smallest one do not touch the result.
#[inline(always)]
unsafe fn caps(k: *const f32, n: usize, p: V, kk: f32) -> f32 {
    if n == 0 { return 1e9 }
    let mut o = [[0f32; 8]; 64];
    let mut m = 1e9f32;
    for j in 0..n {
        let q = caps8(k.add(j * PK), p);
        for i in 0..8 { m = if q[i] < m { q[i] } else { m } }
        *o.get_unchecked_mut(j) = q;
    }
    if m > 0.10 { return m }
    let mut d = 1e9f32;
    let lim = m + kk;
    let q4 = 0.25 / kk;
    for j in 0..n {
        let q = o.get_unchecked(j);
        let mut b = 0u32;
        for i in 0..8 { b |= ((q[i] < lim) as u32) << i }
        while b != 0 { let x = *q.get_unchecked((b.trailing_zeros() & 7) as usize); let h = (kk - (d - x).abs()).max(0.); d = d.min(x) - h * h * q4; b &= b - 1 }
    }
    d
}
struct Item { id: i32, kind: u32, lb: f32, caps: Vec<Cap> }
const CAPS: u32 = 0; const PROXY: u32 = 1; const HEAD: u32 = 2; const PROP: u32 = 3; const CHECK: u32 = 4;

impl<'a, W: World> Accel<'a, W> {
    pub fn new(w: &'a W, mem: &'a mut Mem) -> Accel<'a, W> {
        let f = w.fr();
        let far = f.tmax > 16.;
        mem.reset(far);
        let dir = (f.tgt - f.cam).norm();
        let snap = |c: V, b: f32| { let q = |x: f32| (x / b).round() * b; v(q(c.0), q(c.1), q(c.2)) };
        let o0 = f.org.unwrap_or_else(|| {
            let far = (f.tgt - f.cam).len();
            let c = if far < 14. { f.cam + dir * 8. } else { f.tgt };
            let c = v(c.0, c.1.clamp(f.tgt.1.min(f.cam.1), f.tgt.1.max(f.cam.1)), c.2);
            snap(c - v(16., 5., 16.), 0.5)
        });
        let c1 = f.cam + dir * 80.;
        let o1 = snap(v(c1.0 - 128., f.tgt.1.min(f.cam.1).min(20.) - 30., c1.2 - 128.), 4.);
        let g = |l: usize, inv: f32, o: V| { let l = if mem.blk[l].is_some() { l } else { 0 }; Lv::new(inv, o, mem.blk[l].as_ref().unwrap().p, mem.idx[l].as_ref().unwrap().p) };
        let zk = if f.lod { (f.fov.to_radians() * 0.5).tan() / 0.364 } else { 1. };
        Accel { w, lv: [g(0, 16., o0), g(1, 2., o1)], n: if far { 2 } else { 1 }, pool: mem.pool.p, top: AtomicUsize::new(16), cam: f.cam, zk, zo: if f.ortho > 0. { f.ortho / 0.364 } else { 0. } }
    }
    /// How far away something would look through the first film's lens; sets how fine to work there.
    #[inline(always)]
    pub fn apparent(&self, t: f32) -> f32 { if self.zo > 0. { self.zo } else { t * self.zk } }
    #[inline(always)]
    fn slot(&self, p: V) -> Option<(usize, usize, [i32; 3])> {
        for l in 0..self.n {
            let g = &self.lv[l];
            let q = (p - g.org) * g.inv;
            if !(q.0 >= 0. && q.1 >= 0. && q.2 >= 0. && q.0 < (NB.0 * 8) as f32 && q.1 < (NB.1 * 8) as f32 && q.2 < (NB.2 * 8) as f32) { continue }
            let (x, y, z) = (q.0 as usize, q.1 as usize, q.2 as usize);
            let b = (z >> 3) * NB.0 * NB.1 + (y >> 3) * NB.0 + (x >> 3);
            return Some((l, b * 512 + ((z & 7) << 6 | (y & 7) << 3 | (x & 7)), [x as i32, y as i32, z as i32]))
        }
        None
    }
    #[inline(always)]
    fn entry(&self, l: usize, s: usize, c: [i32; 3]) -> u32 {
        let a = unsafe { &*(self.lv[l].idx.add(s) as *const AtomicU32) };
        let mut e = a.load(std::sync::atomic::Ordering::Acquire);
        if e == 0 { e = self.cell(l, s, c); a.store(e, std::sync::atomic::Ordering::Release) }
        e
    }
    /// Distance, material, owner. Same meaning as `scene::map`.
    #[inline(always)]
    pub fn map(&self, p: V) -> D3 {
        let Some((l, s, c)) = self.slot(p) else { return map(self.w, p) };
        let e = self.entry(l, s, c);
        if e & 1 != 0 { return ((e >> 1) as f32 * (1. / 1024.), 0, -1) }
        unsafe { self.eval(self.pool.add((e >> 1) as usize * 8), p, self.lv[l].near) }
    }
    /// Distance only, with its doubt. SAFE: a step this long is free. Otherwise read between saved
    /// samples, and the doubt says how unlike a plain surface the samples look.
    #[inline(always)]
    pub fn dist(&self, p: V) -> (f32, f32) {
        let Some((l, s, c)) = self.slot(p) else { return (map(self.w, p).0, SAFE) };
        let e = self.entry(l, s, c);
        if e & 1 != 0 { return ((e >> 1) as f32 * (1. / 1024.), SAFE) }
        let lv = &self.lv[l];
        unsafe {
            let r = self.pool.add((e >> 1) as usize * 8);
            let (n, g) = (*r.add(3) as i32, r.add(*r.add(12) as usize)); // steps per cell edge, first sample
            let w = n as usize + 1;
            let q = ((p - lv.org) * lv.inv - v(c[0] as f32, c[1] as f32, c[2] as f32)) * n as f32;
            let (x, y, z) = ((q.0 as i32).clamp(0, n - 1) as usize, (q.1 as i32).clamp(0, n - 1) as usize, (q.2 as i32).clamp(0, n - 1) as usize);
            let (fx, fy, fz) = (q.0 - x as f32, q.1 - y as f32, q.2 - z as f32);
            let o = (z * w + y) * w + x;
            let mut h = [0f32; 8];
            for (i, k) in [0usize, 1, w, w + 1, w * w, w * w + 1, w * w + w, w * w + w + 1].into_iter().enumerate() {
                let a = &*(g.add(o + k) as *const AtomicU32);
                let mut b = a.load(Relaxed);
                if b == 0 { b = self.sample(lv, r, c, o + k, w); a.store(b, Relaxed) }
                h[i] = f32::from_bits(b);
            }
            let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
            // Doubt: how far the samples are from one slope (folds, corners), and how much flatter than a distance
            // should be (something thin sits between them).
            let e = (h[0] - h[1] - h[2] + h[3]).abs() + (h[4] - h[5] - h[6] + h[7]).abs() + (h[0] - h[1] - h[4] + h[5]).abs() + (h[2] - h[3] - h[6] + h[7]).abs() + (h[0] - h[2] - h[4] + h[6]).abs() + (h[1] - h[3] - h[5] + h[7]).abs();
            let (l0, l1, l2, l3) = (l(h[0], h[1], fx), l(h[2], h[3], fx), l(h[4], h[5], fx), l(h[6], h[7], fx));
            let (m0, m1) = (l(l0, l1, fy), l(l2, l3, fy));
            let gx = l(l(h[1] - h[0], h[3] - h[2], fy), l(h[5] - h[4], h[7] - h[6], fy), fz);
            let gy = l(l1 - l0, l3 - l2, fz);
            let gz = m1 - m0;
            let sp = 1. / (lv.inv * n as f32);
            let flat = 0.875 * (sp - (gx * gx + gy * gy + gz * gz) / sp);
            (l(m0, m1, fz), (e * 0.25).max(flat) + 1e-6)
        }
    }
    #[cold]
    #[inline(never)]
    unsafe fn sample(&self, lv: &Lv, r: *const u32, c: [i32; 3], k: usize, w: usize) -> u32 {
        let e = 1. / (w - 1) as f32;
        let q = v(c[0] as f32 + (k % w) as f32 * e, c[1] as f32 + (k / w % w) as f32 * e, c[2] as f32 + (k / w / w) as f32 * e);
        self.eval(r, lv.org + q * (1. / lv.inv), lv.near).0.to_bits().max(1)
    }
    unsafe fn eval(&self, c: *const u32, p: V, nr: f32) -> D3 {
        let f = c as *const f32;
        let m = c.add(4) as *const u128;
        let mut b = (*f, 0u8, -1i16);
        if W::ROOM { let near = m.read_unaligned(); if near != 0 { let r = self.w.room(p, &mut Only(near)); if r.0 < b.0 { b = (r.0, r.1, -1) } } }
        let mut at = c.add(HEAD_W) as *const u32;
        self.items(&mut at, *c.add(1), p, &mut b);
        if W::ROOM && b.0 > nr {
            let far = m.add(1).read_unaligned();
            if far != 0 { let r = self.w.room(p, &mut Only(far)); if r.0 < b.0 { b = (r.0, r.1, -1) } }
        }
        b
    }
    #[inline(always)]
    unsafe fn items(&self, at: &mut *const u32, n: u32, p: V, b: &mut D3) {
        let w = self.w;
        for _ in 0..n {
            let (id, kind, np) = (*(*at) as i32, *at.add(1), *at.add(2) as usize);
            if *(at.add(3) as *const f32) >= b.0 { return } // sorted: nothing further can win
            let k = at.add(8) as *const f32;
            *at = at.add(8 + np * PK);
            match kind & 3 {
                CAPS | PROXY => {
                    let g = w.groups().get_unchecked(id as usize);
                    if kind != CAPS {
                        let bd = g.bound(p);
                        if bd >= b.0 { continue }
                        if bd > 0.08 { *b = (bd, g.mat, id as i16); continue }
                    }
                    let d = caps(k, np, p, g.k);
                    if w.is_shell(g) { let d = w.shell(g, p, d); if d.0 < b.0 { *b = (d.0, d.1, id as i16) } }
                    else { let d = w.finish(g, d, p); if d < b.0 { *b = (d * 0.95, g.mat, id as i16) } }
                }
                HEAD => {
                    let (o, r) = w.head_ball(id as usize);
                    let bd = (p - o).len() - r;
                    if bd >= b.0 { continue }
                    if bd > 0.1 { *b = (bd, 0, 1000 + id as i16); continue }
                    let d = w.head(id as usize, p);
                    if d.0 < b.0 { *b = (d.0, d.1, 1000 + id as i16) }
                }
                _ => w.prop(id, p, b),
            }
        }
    }
    /// A block of 8x8x8 cells is tested first; most of the outside is settled here.
    #[cold]
    #[inline(never)]
    fn cell(&self, l: usize, s: usize, c: [i32; 3]) -> u32 {
        let lv = &self.lv[l];
        let a = unsafe { &*(lv.blk.add(s / 512) as *const AtomicU32) };
        let mut e = a.load(std::sync::atomic::Ordering::Acquire);
        if e == 0 {
            let q = v((c[0] & !7) as f32 + 4., (c[1] & !7) as f32 + 4., (c[2] & !7) as f32 + 4.) * (1. / lv.inv);
            let mut near = vec![];
            let far = self.far(lv.org + q, lv.bhalf, &mut near);
            e = if far >= lv.reach { ((far.min(200.) * 1024.) as u32) << 1 | 1 } else if self.w.props() > LISTS {
                // the props that can matter in this block
                let words = (near.len() + 2 + 7) & !7;
                let at = self.top.fetch_add(words, Relaxed);
                assert!(at + words <= POOL, "cell pool full");
                unsafe { *self.pool.add(at) = near.len() as u32; for (i, x) in near.iter().enumerate() { *self.pool.add(at + 1 + i) = *x as u32 } }
                (at as u32 / 8 + 1) << 1
            } else { 2 };
            a.store(e, std::sync::atomic::Ordering::Release);
        }
        if e & 1 != 0 { return e }
        let nx = (e >> 1) - 1;
        if nx == 0 { self.build(lv, c, None) } else { let a = nx as usize * 8; let list = unsafe { std::slice::from_raw_parts(self.pool.add(a + 1), *self.pool.add(a) as usize) }; self.build(lv, c, Some(list)) }
    }
    /// Lower bound of the distance to anything, within `half` of `p`. `near`: props closer than one reach.
    fn far(&self, p: V, half: f32, near: &mut Vec<i32>) -> f32 {
        let w = self.w;
        let mut f = if W::ROOM { w.room(p, &mut All).0 - half * 1.2 } else { 1e9 };
        for g in w.groups() { f = f.min(g.bound(p) - half) }
        for i in 0..w.heads() { let (o, r) = w.head_ball(i); f = f.min((p - o).len() - r - half) }
        let lim = self.lv.iter().take(self.n).find(|l| l.bhalf == half).map(|l| l.reach).unwrap_or(1e9) * 3.;
        let mut b = (1e9f32, 0u8, 0i16);
        for i in 0..w.props() {
            let q = w.prop_bound(i, p);
            if q - half * 1.3 < lim { near.push(i); w.prop(i, p, &mut b) } else { b.0 = b.0.min(q) }
        }
        f.min(b.0 - half * 1.3)
    }
    fn build(&self, lv: &Lv, c: [i32; 3], list: Option<&[u32]>) -> u32 {
        let w = self.w;
        let half = lv.half;
        let p = lv.org + v(c[0] as f32 + 0.5, c[1] as f32 + 0.5, c[2] as f32 + 0.5) * (1. / lv.inv);
        let mut far = if list.is_some() { lv.reach * 3. } else { 1e3f32 };
        let mut rec = Probe([f32::NAN; 128]);
        let (mut near_m, mut far_m) = (0u128, 0u128);
        let mut any = false;
        if W::ROOM {
            w.room(p, &mut rec);
            for i in 0..128 {
                let lb = rec.0[i] - half * 1.2;
                if lb >= lv.reach { far = far.min(lb) } // NaN = not reached from the centre: keep it
                else if lb >= lv.near { far_m |= 1 << i; any = true } else { near_m |= 1 << i; any |= !lb.is_nan() }
            }
            if !any { near_m = 0; far_m = 0 }
        }
        let mut it: Vec<Item> = vec![];
        for (i, g) in w.groups().iter().enumerate() {
            let bd = g.bound(p);
            if bd - half >= lv.reach { far = far.min(bd - half); continue }
            if bd - half > 0.08 { it.push(Item { id: i as i32, kind: PROXY, lb: bd - half, caps: vec![] }); continue }
            let inside = bd + half <= 0.08;
            let sh = w.is_shell(g);
            let src = if sh { &g.caps[2..] } else { &g.caps[..] };
            let mut q: Vec<f32> = Vec::with_capacity(src.len());
            let (mut m, mut d) = (1e9f32, 1e9f32);
            for c in src { let x = c.d(p); m = m.min(x); d = smin(d, x, g.k); q.push(x) }
            let mut lb = if sh { w.shell(g, p, d).0 - half * 1.3 } else { let l = d - half * 1.05 - 0.020; if l > 0. { l * 0.8 } else { l } };
            if inside && lb >= lv.reach { far = far.min(lb); continue }
            if !inside { lb = lb.min(0.08) }
            let cut = m + half * 2.1 + 2. * g.k;
            it.push(Item { id: i as i32, kind: if inside { CAPS } else { CHECK }, lb, caps: src.iter().zip(&q).filter(|(_, x)| **x <= cut).map(|(c, _)| *c).collect() });
        }
        for i in 0..w.heads() {
            let (o, r) = w.head_ball(i);
            let bd = (p - o).len() - r;
            if bd - half >= lv.reach { far = far.min(bd - half); continue }
            it.push(Item { id: i as i32, kind: HEAD, lb: if bd - half > 0.1 { bd - half } else { 0. }, caps: vec![] });
        }
        let mut one = |i: i32| {
            let q = w.prop_bound(i, p) - half * 1.3;
            if q >= lv.reach { far = far.min(q); return }
            let mut b = (1e9f32, 0u8, 0i16);
            w.prop(i, p, &mut b);
            let lb = b.0 - half * 1.3;
            if lb >= lv.reach { far = far.min(lb) } else { it.push(Item { id: i, kind: PROP, lb, caps: vec![] }) }
        };
        match list { Some(l) => for i in l { one(*i as i32) }, None => for i in 0..w.props() { one(i) } }
        if it.is_empty() && !any { return ((far.min(200.) * 1024.) as u32) << 1 | 1 }
        it.sort_by(|a, b| a.lb.total_cmp(&b.lb));
        let words = HEAD_W + it.iter().map(|i| 8 + (i.caps.len() + 7) / 8 * PK).sum::<usize>();
        let words = (words + 7) & !7;
        // finer samples where the camera is close and many pixels share the cell
        let z = self.apparent((p - self.cam).len()) / lv.big;
        let touch = it.iter().any(|i| i.lb <= 0.) || rec.0.iter().any(|d| *d < half * 1.2);
        let n = if touch && z < FINE { 8 } else if z < 1.6 * FINE { 4 } else { 2usize };
        let grid = words;
        let cube = (n + 1) * (n + 1) * (n + 1);
        let words = (words + cube + 7) & !7;
        let at = self.top.fetch_add(words, Relaxed);
        assert!(at + words <= POOL, "cell pool full");
        unsafe {
            let c = self.pool.add(at);
            std::ptr::write_bytes(c.add(grid), 0, cube);
            *(c as *mut f32) = far;
            *c.add(1) = it.len() as u32;
            *c.add(3) = n as u32;
            *c.add(12) = grid as u32;
            (c.add(4) as *mut u128).write_unaligned(near_m);
            (c.add(8) as *mut u128).write_unaligned(far_m);
            let mut w = c.add(HEAD_W);
            for i in &it {
                let np = (i.caps.len() + 7) / 8;
                *w = i.id as u32; *w.add(1) = i.kind; *w.add(2) = np as u32; *(w.add(3) as *mut f32) = i.lb;
                let k = w.add(8) as *mut f32;
                for j in 0..np * 8 {
                    let v9 = match i.caps.get(j) { Some(c) => [c.a.0, c.a.1, c.a.2, c.ba.0, c.ba.1, c.ba.2, c.iv, c.ra, c.rb - c.ra], None => [1e4, 1e4, 1e4, 0., 0., 0., 0., 0., 0.] };
                    for (f, x) in v9.iter().enumerate() { *k.add(j / 8 * PK + f * 8 + j % 8) = *x }
                }
                w = w.add(8 + np * PK);
            }
        }
        ((at / 8) as u32) << 1
    }
    pub fn stats(&self) -> usize { self.top.load(Relaxed) }
}
