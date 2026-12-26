//! Median BVH. Index-only tree, bounded leaves/depth, exact segment barycentrics;
//! AO's boolean any_hit cannot distinguish ambiguous layers or return normals.
use super::{axis, mix, unit, Mesh, R, V};
#[derive(Clone, Copy)]
struct Node {
    min: V,
    max: V,
    left: usize,
    right: usize,
    first: usize,
    count: usize,
}
pub(super) struct Tree<'a> {
    mesh: &'a Mesh,
    ids: Vec<u32>,
    nodes: Vec<Node>,
}
#[derive(Clone, Copy)]
struct Hit {
    t: f64,
    n: V,
    tri: u32,
    support: [bool; 3],
}
// Closest-surface projection shares this geometry BVH but is not ray sampling.
mod nearest;
impl<'a> Tree<'a> {
    pub fn new(m: &'a Mesh) -> Self {
        let mut s = Self {
            mesh: m,
            ids: (0..m.tri.len() as u32).collect(),
            nodes: Vec::with_capacity((m.tri.len() / 4 + 1) * 2),
        };
        s.build(0, m.tri.len());
        s
    }
    fn build(&mut self, start: usize, end: usize) -> usize {
        let mut lo = V::splat(f64::INFINITY);
        let mut hi = V::splat(f64::NEG_INFINITY);
        let mut cl = lo;
        let mut ch = hi;
        let m = self.mesh;
        let pts = |i: u32| m.tri[i as usize].map(|v| m.p[v as usize]);
        for &id in &self.ids[start..end] {
            let [a, b, c] = pts(id);
            lo = lo.min(a).min(b).min(c);
            hi = hi.max(a).max(b).max(c);
            let ctr = (a + b + c) / 3.;
            cl = cl.min(ctr);
            ch = ch.max(ctr);
        }
        let slot = self.nodes.len();
        self.nodes.push(Node {
            min: lo,
            max: hi,
            left: 0,
            right: 0,
            first: start,
            count: end - start,
        });
        if end - start > 8 {
            let ext = ch - cl;
            let ax = if ext.x >= ext.y && ext.x >= ext.z {
                0
            } else if ext.y >= ext.z {
                1
            } else {
                2
            };
            let mid = (start + end) / 2;
            self.ids[start..end].select_nth_unstable_by(mid - start, |&x, &y| {
                let center = |id| {
                    let [a, b, c] = pts(id);
                    axis(a, ax) + axis(b, ax) + axis(c, ax)
                };
                center(x).total_cmp(&center(y)).then_with(|| x.cmp(&y))
            });
            let left = self.build(start, mid);
            let right = self.build(mid, end);
            self.nodes[slot].count = 0;
            self.nodes[slot].left = left;
            self.nodes[slot].right = right;
        }
        slot
    }
    pub fn bytes(&self) -> usize {
        self.nodes.capacity() * std::mem::size_of::<Node>() + self.ids.capacity() * 4
    }
    pub(super) fn geometric_normal(&self, id: u32) -> R<V> {
        let [a, b, c] = self.mesh.tri[id as usize].map(|v| self.mesh.p[v as usize]);
        let g = (b - a).cross(c - a);
        let len = g.len();
        // The donor passed read_mesh's geometry-relative degeneracy test. Do not apply
        // the unit-vector tangent threshold in square metres to this triangle's area.
        if !len.is_finite() || len < 1e-16 {
            return Err("degenerate donor geometric normal".into());
        }
        Ok(g / len)
    }
    pub(super) fn occluded(
        &self,
        o: V,
        d: V,
        far: f64,
        near: f64,
        ignore: u32,
        work: &mut u64,
    ) -> R<bool> {
        let inf = V::from_array([d.x, d.y, d.z].map(|v| if v == 0. { 0. } else { v.recip() }));
        let mut stack = [0usize; 64];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let node = &self.nodes[stack[top]];
            *work += 1;
            if *work > 320_000_000 {
                return Err(
                    "AO exceeded bounded BVH work; reduce resolution, samples, or simplify donor"
                        .into(),
                );
            }
            let mut lo = near;
            let mut hi = far;
            for ax in 0..3 {
                let x = axis(o, ax);
                let inv = axis(inf, ax);
                let a = axis(node.min, ax);
                let b = axis(node.max, ax);
                if inv == 0. {
                    if x < a || x > b {
                        hi = -1.;
                        break;
                    }
                } else {
                    let t0 = (a - x) * inv;
                    let t1 = (b - x) * inv;
                    lo = lo.max(t0.min(t1));
                    hi = hi.min(t0.max(t1));
                    if lo > hi {
                        break;
                    }
                }
            }
            if lo > hi {
                continue;
            }
            if node.count == 0 {
                if top + 2 > stack.len() {
                    return Err("AO traversal depth exceeded".into());
                }
                stack[top] = node.left;
                stack[top + 1] = node.right;
                top += 2;
                continue;
            }
            for &id in &self.ids[node.first..node.first + node.count] {
                if id == ignore {
                    continue;
                }
                let [a, b, c] = self.mesh.tri[id as usize].map(|i| self.mesh.p[i as usize]);
                let e = b - a;
                let f = c - a;
                let p = d.cross(f);
                let det = e.dot(p);
                if det.abs() <= 1e-12 * e.len() * f.len() {
                    continue;
                }
                let s = o - a;
                let u = s.dot(p) / det;
                if !(0.0..=1.0).contains(&u) {
                    continue;
                }
                let q = s.cross(e);
                let v = d.dot(q) / det;
                if v < 0. || v + u > 1. {
                    continue;
                }
                let t = f.dot(q) / det;
                if t > near && t <= far {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
    fn equivalent_boundary(&self, old: Hit, new: Hit, eps: f64) -> bool {
        if (old.t - new.t).abs() > eps || old.n.dot(new.n) < 0.999999 {
            return false;
        }
        let a = self.mesh.tri[old.tri as usize];
        let b = self.mesh.tri[new.tri as usize];
        let active = old.support.iter().filter(|&&v| v).count();
        if active > 2 || active != new.support.iter().filter(|&&v| v).count() {
            return false;
        }
        // Same physical edge/vertex, shared position and shading normal. Different
        // material splits can duplicate per-corner vertices; compare positions, not IDs.
        for k in 0..3 {
            if old.support[k]
                && !(0..3).any(|j| {
                    new.support[j] && self.mesh.p[a[k] as usize] == self.mesh.p[b[j] as usize]
                })
            {
                return false;
            }
        }
        true
    }
    pub fn sample(&self, o: V, dir: V, half: f64, work: &mut u64) -> R<(V, f64, u32)> {
        let eps = (half * 1e-9).max(1e-12);
        let mut stack = [0usize; 64];
        let mut top = 1;
        let mut found: Option<Hit> = None;
        while top > 0 {
            top -= 1;
            let node = self.nodes[stack[top]];
            let mut lo = -half - eps;
            let mut hi = half + eps;
            let mut outside = false;
            for k in 0..3 {
                let x = axis(o, k);
                let d = axis(dir, k);
                let a = axis(node.min, k) - eps;
                let b = axis(node.max, k) + eps;
                if d == 0. {
                    if x < a || x > b {
                        outside = true;
                        break;
                    }
                } else {
                    let t0 = (a - x) / d;
                    let t1 = (b - x) / d;
                    lo = lo.max(t0.min(t1));
                    hi = hi.min(t0.max(t1));
                    if hi < lo {
                        outside = true;
                        break;
                    }
                }
            }
            if outside {
                continue;
            }
            *work += 1;
            if *work > 180_000_000 {
                return Err("projection exceeded bounded BVH query work".into());
            }
            if node.count == 0 {
                if top + 2 > stack.len() {
                    return Err("BVH depth exceeds traversal budget".into());
                }
                stack[top] = node.left;
                stack[top + 1] = node.right;
                top += 2;
                continue;
            }
            for &id in &self.ids[node.first..node.first + node.count] {
                let tri = self.mesh.tri[id as usize];
                let [a, b, c] = tri.map(|i| self.mesh.p[i as usize]);
                let e1 = b - a;
                let e2 = c - a;
                let q = dir.cross(e2);
                let den = e1.dot(q);
                if den.abs() <= e1.len() * e2.len() * 1e-11 {
                    continue;
                }
                let s = o - a;
                let u = s.dot(q) / den;
                if !(-1e-9..=1.000000001).contains(&u) {
                    continue;
                }
                let r = s.cross(e1);
                let v = dir.dot(r) / den;
                let w = 1. - u - v;
                if v < -1e-9 || w < -1e-9 {
                    continue;
                }
                let t = e2.dot(r) / den;
                if t < -half - eps || t > half + eps {
                    continue;
                }
                let weights = [w, u, v];
                let n = unit(mix(tri.map(|i| self.mesh.n[i as usize]), weights))?;
                if e1.cross(e2).dot(dir) <= 0. || n.dot(dir) <= 1e-5 {
                    return Err("back-facing high surface or grazing normal in envelope".into());
                }
                let hit = Hit {
                    t,
                    n,
                    tri: id,
                    support: weights.map(|v| v > 2e-9),
                };
                if let Some(prev) = found {
                    if !self.equivalent_boundary(prev, hit, eps) {
                        return Err("ambiguous high layers inside ray envelope".into());
                    }
                    if id < prev.tri {
                        found = Some(hit)
                    }
                } else {
                    found = Some(hit)
                }
            }
        }
        found
            .map(|h| (h.n, h.t, h.tri))
            .ok_or_else(|| "ray missed high surface within envelope".into())
    }
}
