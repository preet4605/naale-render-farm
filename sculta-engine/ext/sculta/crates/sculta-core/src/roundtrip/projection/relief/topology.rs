//! Exact-position seam classes and manifold links. No spatial welding of nearby shells.
use super::{Mesh, R, V};
use std::collections::{HashMap, HashSet};
type PKey = [u64; 3];
fn px(p: V) -> PKey {
    p.to_array().map(|v| if v == 0. { 0 } else { v.to_bits() })
}
fn edge_key(a: V, b: V) -> (PKey, PKey) {
    let (a, b) = (px(a), px(b));
    (a.min(b), a.max(b))
}

struct Sets(Vec<usize>);
impl Sets {
    fn find(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i]
        }
        i
    }
    fn join(&mut self, i: usize, j: usize) {
        let (a, b) = (self.find(i), self.find(j));
        self.0[a.max(b)] = a.min(b);
    }
}
pub(super) struct Topo {
    pub ids: Vec<usize>,
    pub reps: Vec<usize>,
    pub edge: Vec<bool>,
    pub border: HashSet<(PKey, PKey)>,
}
pub(super) fn check(m: &Mesh, compatible: bool) -> R<Topo> {
    let mut ids = Vec::with_capacity(m.p.len());
    let mut reps = Vec::new();
    let mut mapping = HashMap::new();
    for (i, p) in m.p.iter().enumerate() {
        let bits = px(*p);
        let id = *mapping.entry(bits).or_insert_with(|| {
            reps.push(i);
            reps.len() - 1
        });
        if compatible && (m.n[i] - m.n[reps[id]]).len() > 1e-6 {
            return Err("hard-normal seam has incompatible displacement directions; split into a separately bounded receiver".into());
        }
        ids.push(id)
    }
    let mut sets = Sets((0..m.tri.len() * 3).collect());
    let mut edges = HashMap::new();
    for (fi, t) in m.tri.iter().enumerate() {
        for k in 0..3 {
            let next = (k + 1) % 3;
            let (a, b) = (ids[t[k] as usize], ids[t[next] as usize]);
            if a == b {
                return Err("collapsed triangle".into());
            }
            let (key, c, d) = if a < b {
                ((a, b), 3 * fi + k, 3 * fi + next)
            } else {
                ((b, a), 3 * fi + next, 3 * fi + k)
            };
            let e = edges.entry(key).or_insert((0usize, 0usize, false, 0u8));
            match e.3 {
                0 => *e = (c, d, a < b, 1),
                1 => {
                    if e.2 == (a < b) {
                        return Err("inconsistent manifold edge orientation".into());
                    }
                    sets.join(c, e.0);
                    sets.join(d, e.1);
                    e.3 = 2;
                }
                _ => return Err("nonmanifold edge with three or more faces".into()),
            }
        }
    }
    let mut first = vec![usize::MAX; reps.len()];
    let mut referenced = vec![false; m.p.len()];
    for (fi, t) in m.tri.iter().enumerate() {
        for k in 0..3 {
            let i = t[k] as usize;
            referenced[i] = true;
            let id = ids[i];
            let root = sets.find(3 * fi + k);
            if first[id] != usize::MAX && first[id] != root {
                return Err("nonmanifold vertex: disconnected face fan".into());
            }
            first[id] = root;
        }
    }
    if referenced.contains(&false) {
        return Err("unreferenced receiver or donor vertices; prune before projecting".into());
    }
    let mut edge = vec![false; reps.len()];
    let mut border = HashSet::new();
    for ((a, b), e) in edges {
        if e.3 == 1 {
            edge[a] = true;
            edge[b] = true;
            border.insert(edge_key(m.p[reps[a]], m.p[reps[b]]));
        }
    }
    Ok(Topo {
        ids,
        reps,
        edge,
        border,
    })
}
pub(super) fn subdivide(m: &mut Mesh, levels: usize) -> R<()> {
    if levels > 5
        || m.tri
            .len()
            .checked_mul(4usize.pow(levels as u32))
            .is_none_or(|v| v > 131072)
    {
        return Err("refinement exceeds 5 levels or 131072 output triangles".into());
    }
    if !m.t.is_empty()
        && m.tri.iter().any(|t| {
            t.iter()
                .any(|&i| m.t[i as usize][3] != m.t[t[0] as usize][3])
        })
    {
        return Err("split authored tangent handedness changes before displacement".into());
    }
    let border = check(m, true)?.border;
    for _ in 0..levels {
        let prev = std::mem::take(&mut m.tri);
        let mut edges = HashMap::new();
        let mut faces = Vec::with_capacity(prev.len() * 4);
        for [a, b, c] in prev {
            let mut mid = |i: u32, j: u32| -> R<Option<u32>> {
                if border.contains(&edge_key(m.p[i as usize], m.p[j as usize])) {
                    return Ok(None);
                }
                let key = (i.min(j), i.max(j));
                if let Some(&mid) = edges.get(&key) {
                    return Ok(Some(mid));
                }
                if m.p.len() >= 160000 {
                    return Err("refinement exceeds 160000 UV-vertex records".into());
                }
                let (i, j) = (i as usize, j as usize);
                let mid = m.p.len() as u32;
                m.p.push((m.p[i] + m.p[j]) * 0.5);
                m.n.push((m.n[i] + m.n[j]) * 0.5);
                m.uv.push(std::array::from_fn(|k| (m.uv[i][k] + m.uv[j][k]) * 0.5));
                if !m.t.is_empty() {
                    m.t.push(std::array::from_fn(|k| {
                        if k == 3 {
                            m.t[i][3]
                        } else {
                            (m.t[i][k] + m.t[j][k]) * 0.5
                        }
                    }));
                }
                edges.insert(key, mid);
                Ok(Some(mid))
            };
            let (ab, bc, ca) = (mid(a, b)?, mid(b, c)?, mid(c, a)?);
            match (ab, bc, ca) {
                (Some(x), Some(y), Some(z)) => {
                    faces.extend_from_slice(&[[a, x, z], [x, b, y], [z, y, c], [x, y, z]])
                }
                (Some(x), None, None) => faces.extend_from_slice(&[[a, x, c], [x, b, c]]),
                (None, Some(x), None) => faces.extend_from_slice(&[[b, x, a], [x, c, a]]),
                (None, None, Some(x)) => faces.extend_from_slice(&[[c, x, b], [x, a, b]]),
                (x, y, z) if x.is_some() as u8 + y.is_some() as u8 + z.is_some() as u8 == 2 => {
                    let (a, b, c, x, y) = match (x, y, z) {
                        (Some(x), Some(y), None) => (a, b, c, x, y),
                        (None, Some(x), Some(y)) => (b, c, a, x, y),
                        (Some(y), None, Some(x)) => (c, a, b, x, y),
                        _ => unreachable!(),
                    };
                    faces.push([x, b, y]);
                    let p = |i: u32| m.p[i as usize];
                    if (p(a) - p(y)).len_sq() <= (p(x) - p(c)).len_sq() {
                        faces.extend_from_slice(&[[a, x, y], [a, y, c]])
                    } else {
                        faces.extend_from_slice(&[[a, x, c], [x, y, c]])
                    }
                }
                (None, None, None) => {
                    if m.p.len() >= 160000 {
                        return Err("refinement vertex budget".into());
                    }
                    let id = m.p.len() as u32;
                    let [i, j, k] = [a, b, c].map(|x| x as usize);
                    m.p.push((m.p[i] + m.p[j] + m.p[k]) / 3.);
                    m.n.push((m.n[i] + m.n[j] + m.n[k]) / 3.);
                    m.uv.push(std::array::from_fn(|q| {
                        (m.uv[i][q] + m.uv[j][q] + m.uv[k][q]) / 3.
                    }));
                    if !m.t.is_empty() {
                        m.t.push(std::array::from_fn(|q| {
                            if q == 3 {
                                m.t[i][3]
                            } else {
                                (m.t[i][q] + m.t[j][q] + m.t[k][q]) / 3.
                            }
                        }));
                    }
                    faces.extend_from_slice(&[[a, b, id], [b, c, id], [c, a, id]]);
                }
                _ => unreachable!(),
            }
        }
        m.tri = faces;
    }
    for n in &mut m.n {
        *n = super::unit(*n)?;
    }
    Ok(())
}
// Rotates an authored shading normal by the actual area-normal change, leaving the original
// shading intact on unchanged surfaces rather than replacing it with a flat geometric normal.
pub(super) fn normals(m: &Mesh, p: &[V], top: &Topo) -> R<Vec<V>> {
    let mut a = vec![V::ZERO; top.reps.len()];
    let mut b = a.clone();
    for face in &m.tri {
        let i = face.map(|v| v as usize);
        let g = (m.p[i[1]] - m.p[i[0]]).cross(m.p[i[2]] - m.p[i[0]]);
        let q = (p[i[1]] - p[i[0]]).cross(p[i[2]] - p[i[0]]);
        if !q.is_finite() || q.len() < 1e-16 || g.dot(q) <= g.len() * q.len() * 1e-6 {
            return Err("displacement folds, reverses, or collapses a receiver triangle".into());
        }
        for j in i {
            let k = top.ids[j];
            a[k] = a[k] + g;
            b[k] = b[k] + q;
        }
    }
    let mut out = Vec::with_capacity(m.n.len());
    for (i, &k) in top.ids.iter().enumerate() {
        let area_unit = |v: V| -> R<V> {
            let len = v.len();
            if !len.is_finite() || len < 1e-16 {
                Err("degenerate incident area in displaced vertex fan".into())
            } else {
                Ok(v / len)
            }
        };
        let g = area_unit(a[k])?;
        let q = area_unit(b[k])?;
        let v = g.cross(q);
        let cos = g.dot(q);
        if cos < -0.99999 {
            return Err("displacement reverses a vertex fan".into());
        }
        let n = m.n[top.reps[k]];
        let out_n = super::unit(n + v.cross(n) + v.cross(v.cross(n)) / (1. + cos))?;
        debug_assert_eq!(out.len(), i);
        out.push(out_n);
    }
    Ok(out)
}
pub(super) fn tangents(m: &Mesh, p: &[V], n: &[V]) -> R<Vec<[f32; 4]>> {
    let mut tv = vec![V::ZERO; p.len()];
    let mut bv = tv.clone();
    let mut hand = vec![0i8; p.len()];
    for t in &m.tri {
        let [a, b, c] = t.map(|i| i as usize);
        let (u, v, w) = (m.uv[a], m.uv[b], m.uv[c]);
        let det = super::super::det(u, v, w);
        if det.abs() <= 1e-14 {
            return Err("degenerate textured triangle: cannot rebuild authored tangents".into());
        }
        let (e, f) = (p[b] - p[a], p[c] - p[a]);
        let ta = (e * (w[1] - u[1]) - f * (v[1] - u[1])) / det;
        let bi = (f * (v[0] - u[0]) - e * (w[0] - u[0])) / det;
        for i in [a, b, c] {
            if hand[i] != 0 && hand[i] != det.signum() as i8 {
                return Err("split mirrored tangent vertices before displacement".into());
            }
            hand[i] = det.signum() as i8;
            tv[i] = tv[i] + ta;
            bv[i] = bv[i] + bi;
        }
    }
    (0..p.len())
        .map(|i| {
            let t = super::unit(tv[i] - n[i] * n[i].dot(tv[i]))?;
            let s = n[i].cross(t).dot(bv[i]);
            if s.abs() < 1e-10 {
                return Err("ambiguous displaced tangent".into());
            }
            Ok([t.x as f32, t.y as f32, t.z as f32, s.signum() as f32])
        })
        .collect()
}

/// Preserve authored twist relative to each UV frame; a tangent need not point along +U.
pub(super) fn authored_tangents(m: &Mesh, p: &[V], ns: &[V]) -> R<Vec<[f32; 4]>> {
    let rest = tangents(m, &m.p, &m.n)?;
    let dst = tangents(m, p, ns)?;
    let v = |a: [f32; 4]| V::new(a[0] as f64, a[1] as f64, a[2] as f64);
    (0..p.len())
        .map(|i| {
            let n = m.n[i];
            let nr = ns[i];
            let local = super::unit(v(m.t[i]) - n * n.dot(v(m.t[i])))?;
            let a = v(rest[i]);
            let b = v(dst[i]);
            let t = super::unit(b * local.dot(a) + nr.cross(b) * local.dot(n.cross(a)))?;
            Ok([t.x as f32, t.y as f32, t.z as f32, m.t[i][3]])
        })
        .collect()
}
