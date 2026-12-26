//! Organic and clothing modeling kernel: shrinkwrap draping, loop bridging,
//! trivariate Bernstein/Bezier FFD lattice, and boundary loop extraction.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::math::Vec3;
use crate::mesh::PolyMesh;
use crate::sdf::{make_sdf, SdfMeshOpts, SdfNode};

const MAX_TARGET_TRIS: usize = 200_000;
const MAX_SRC_VERTS: usize = 500_000;
const BVH_LEAF_SIZE: usize = 4;

/// Options for [`shrinkwrap`].
#[derive(Clone, Copy, Debug)]
pub struct ShrinkwrapOpts {
    /// Offset distance along the target surface normal after projection.
    pub offset: f64,
    /// Vertices farther than this from the target surface are left unchanged.
    /// Use `f64::INFINITY` for no limit.
    pub max_dist: f64,
    /// If `true`, only project vertices that lie on the positive (outside/above)
    /// side of the target surface normal. If `false`, project all vertices.
    pub keep_above: bool,
    /// Number of umbrella Laplacian smoothing passes on moved vertices (`0..=10`).
    pub smooth_iters: u32,
}

#[derive(Clone, Copy)]
struct Tri {
    a: Vec3,
    b: Vec3,
    c: Vec3,
    normal: Vec3,
    centroid: Vec3,
    min: Vec3,
    max: Vec3,
}

struct BvhNode {
    min: Vec3,
    max: Vec3,
    start: usize,
    count: usize,
    left: usize,
    right: usize,
}

struct Bvh {
    tris: Vec<Tri>,
    indices: Vec<usize>,
    nodes: Vec<BvhNode>,
}

impl Bvh {
    fn build(tris: Vec<Tri>) -> Self {
        let n = tris.len();
        let indices: Vec<usize> = (0..n).collect();
        let mut bvh = Self {
            tris,
            indices,
            nodes: Vec::with_capacity(n.saturating_mul(2).max(1)),
        };
        if n > 0 {
            bvh.build_node(0, n);
        }
        bvh
    }

    fn build_node(&mut self, start: usize, end: usize) -> usize {
        let count = end - start;
        let mut min = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        let mut max = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        let mut cmin = min;
        let mut cmax = max;

        for &idx in &self.indices[start..end] {
            let t = &self.tris[idx];
            min = min.min(t.min);
            max = max.max(t.max);
            cmin = cmin.min(t.centroid);
            cmax = cmax.max(t.centroid);
        }

        let node_idx = self.nodes.len();
        self.nodes.push(BvhNode {
            min,
            max,
            start,
            count: 0,
            left: 0,
            right: 0,
        });

        if count <= BVH_LEAF_SIZE {
            self.nodes[node_idx].count = count;
            return node_idx;
        }

        let ext = cmax - cmin;
        let axis = if ext.x >= ext.y && ext.x >= ext.z {
            0
        } else if ext.y >= ext.z {
            1
        } else {
            2
        };

        let mid = start + count / 2;
        let tris = &self.tris;
        self.indices[start..end].select_nth_unstable_by(mid - start, |&ia, &ib| {
            let va = match axis {
                0 => tris[ia].centroid.x,
                1 => tris[ia].centroid.y,
                _ => tris[ia].centroid.z,
            };
            let vb = match axis {
                0 => tris[ib].centroid.x,
                1 => tris[ib].centroid.y,
                _ => tris[ib].centroid.z,
            };
            va.total_cmp(&vb)
        });

        let left = self.build_node(start, mid);
        let right = self.build_node(mid, end);
        self.nodes[node_idx].left = left;
        self.nodes[node_idx].right = right;
        node_idx
    }

    fn closest(&self, p: Vec3, max_dist_sq: f64) -> Option<(Vec3, Vec3, f64)> {
        if self.nodes.is_empty() {
            return None;
        }
        let root_d2 = aabb_dist_sq(p, self.nodes[0].min, self.nodes[0].max);
        if root_d2 > max_dist_sq {
            return None;
        }

        let mut best_d2 = max_dist_sq;
        let mut best_pt = Vec3::ZERO;
        let mut best_n = Vec3::Z;
        let mut found = false;

        let mut stack = vec![0usize];
        while let Some(ni) = stack.pop() {
            let node = &self.nodes[ni];
            let d2 = aabb_dist_sq(p, node.min, node.max);
            if d2 > best_d2 || (found && d2 >= best_d2) {
                continue;
            }
            if node.count > 0 {
                let end = node.start + node.count;
                for &ti in &self.indices[node.start..end] {
                    let t = &self.tris[ti];
                    let q = closest_point_on_triangle(p, t.a, t.b, t.c);
                    let qd2 = (p - q).len_sq();
                    if qd2 < best_d2 || (!found && qd2 <= best_d2) {
                        best_d2 = qd2;
                        best_pt = q;
                        best_n = t.normal;
                        found = true;
                    }
                }
            } else {
                let l = node.left;
                let r = node.right;
                let dl = aabb_dist_sq(p, self.nodes[l].min, self.nodes[l].max);
                let dr = aabb_dist_sq(p, self.nodes[r].min, self.nodes[r].max);
                if dl < dr {
                    if dr <= best_d2 {
                        stack.push(r);
                    }
                    if dl <= best_d2 {
                        stack.push(l);
                    }
                } else {
                    if dl <= best_d2 {
                        stack.push(l);
                    }
                    if dr <= best_d2 {
                        stack.push(r);
                    }
                }
            }
        }

        if found {
            Some((best_pt, best_n, best_d2))
        } else {
            None
        }
    }
}

#[inline]
fn aabb_dist_sq(p: Vec3, min: Vec3, max: Vec3) -> f64 {
    let dx = if p.x < min.x {
        min.x - p.x
    } else if p.x > max.x {
        p.x - max.x
    } else {
        0.0
    };
    let dy = if p.y < min.y {
        min.y - p.y
    } else if p.y > max.y {
        p.y - max.y
    } else {
        0.0
    };
    let dz = if p.z < min.z {
        min.z - p.z
    } else if p.z > max.z {
        p.z - max.z
    } else {
        0.0
    };
    dx * dx + dy * dy + dz * dz
}

/// Ericson, *Real-Time Collision Detection*, §5.1.5: closest point on triangle (a, b, c) to `p`.
fn closest_point_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }

    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }

    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let denom = d1 - d3;
        let v = if denom.abs() > 0.0 { d1 / denom } else { 0.0 };
        return a + ab * v;
    }

    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }

    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let denom = d2 - d6;
        let w = if denom.abs() > 0.0 { d2 / denom } else { 0.0 };
        return a + ac * w;
    }

    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let denom = (d4 - d3) + (d5 - d6);
        let w = if denom.abs() > 0.0 {
            (d4 - d3) / denom
        } else {
            0.0
        };
        return b + (c - b) * w;
    }

    let denom = va + vb + vc;
    if denom.abs() <= 1e-30 {
        return a;
    }
    let inv = 1.0 / denom;
    let v = vb * inv;
    let w = vc * inv;
    a + ab * v + ac * w
}

/// Drape `src` onto `target`: move every vertex of `src` to the closest point on
/// `target`'s surface plus `offset` along the target's surface normal there.
/// Returns the number of vertices moved.
pub fn shrinkwrap(
    src: &mut PolyMesh,
    target: &PolyMesh,
    opts: &ShrinkwrapOpts,
) -> Result<usize, String> {
    if src.verts.len() > MAX_SRC_VERTS {
        return Err(format!(
            "shrinkwrap: src has {} vertices (limit {MAX_SRC_VERTS})",
            src.verts.len()
        ));
    }
    if !opts.offset.is_finite() {
        return Err("shrinkwrap: offset must be finite".into());
    }
    if opts.max_dist.is_nan() || opts.max_dist < 0.0 {
        return Err("shrinkwrap: max_dist must be non-negative and not NaN".into());
    }

    let mut tris = Vec::new();
    for f in &target.faces {
        let fv = &f.verts;
        if fv.len() < 3 {
            continue;
        }
        let a = target.verts[fv[0]];
        for i in 1..(fv.len() - 1) {
            if tris.len() >= MAX_TARGET_TRIS {
                return Err(format!(
                    "shrinkwrap: target exceeds triangle limit ({MAX_TARGET_TRIS})"
                ));
            }
            let b = target.verts[fv[i]];
            let c = target.verts[fv[i + 1]];
            let raw_n = (b - a).cross(c - a);
            if raw_n.len_sq() <= 1e-24 {
                continue;
            }
            let normal = raw_n.normalized();
            let centroid = (a + b + c) * (1.0 / 3.0);
            let min = a.min(b).min(c);
            let max = a.max(b).max(c);
            tris.push(Tri {
                a,
                b,
                c,
                normal,
                centroid,
                min,
                max,
            });
        }
    }

    if tris.is_empty() {
        return Err("shrinkwrap: target has no valid triangles".into());
    }

    let bvh = Bvh::build(tris);
    let max_dist_sq = if opts.max_dist.is_finite() {
        opts.max_dist * opts.max_dist
    } else {
        f64::INFINITY
    };

    let mut moved = vec![false; src.verts.len()];
    let mut moved_count = 0usize;

    for (i, v) in src.verts.iter_mut().enumerate() {
        let p = *v;
        if let Some((closest, normal, dist_sq)) = bvh.closest(p, max_dist_sq) {
            if opts.max_dist.is_finite() && dist_sq > max_dist_sq {
                continue;
            }
            if opts.keep_above {
                let side = (p - closest).dot(normal);
                if side < 0.0 {
                    continue;
                }
            }
            *v = closest + normal * opts.offset;
            moved[i] = true;
            moved_count += 1;
        }
    }

    let smooth_iters = opts.smooth_iters.min(10);
    if smooth_iters > 0 && moved_count > 0 {
        let n_verts = src.verts.len();
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n_verts];
        for f in &src.faces {
            let fv = &f.verts;
            let len = fv.len();
            for i in 0..len {
                let u = fv[i];
                let w = fv[(i + 1) % len];
                if u != w && u < n_verts && w < n_verts {
                    adj[u].push(w);
                    adj[w].push(u);
                }
            }
        }
        for neighbors in &mut adj {
            neighbors.sort_unstable();
            neighbors.dedup();
        }

        let mut next = src.verts.clone();
        for _ in 0..smooth_iters {
            next.copy_from_slice(&src.verts);
            for i in 0..n_verts {
                if !moved[i] || adj[i].is_empty() {
                    continue;
                }
                let mut sum = Vec3::ZERO;
                for &nb in &adj[i] {
                    sum = sum + src.verts[nb];
                }
                let avg = sum * (1.0 / adj[i].len() as f64);
                next[i] = src.verts[i] + (avg - src.verts[i]) * 0.5;
            }
            std::mem::swap(&mut src.verts, &mut next);
        }
    }

    Ok(moved_count)
}

fn loop_newell_normal(mesh: &PolyMesh, lp: &[usize]) -> Vec3 {
    let mut n = Vec3::ZERO;
    let len = lp.len();
    for i in 0..len {
        let a = mesh.verts[lp[i]];
        let b = mesh.verts[lp[(i + 1) % len]];
        n.x += (a.y - b.y) * (a.z + b.z);
        n.y += (a.z - b.z) * (a.x + b.x);
        n.z += (a.x - b.x) * (a.y + b.y);
    }
    n
}

/// Bridge two boundary edge loops (each a slice of vertex indices forming a closed loop,
/// same length >= 3, with `twist` rotating the pairing) with a quad strip; appends faces
/// to `mesh` and returns the number of faces added.
pub fn bridge_loops(
    mesh: &mut PolyMesh,
    loop_a: &[usize],
    loop_b: &[usize],
    twist: usize,
    op_id: u32,
) -> Result<usize, String> {
    let n = loop_a.len();
    if n < 3 {
        return Err("bridge_loops: loops must have at least 3 vertices".into());
    }
    if loop_b.len() != n {
        return Err(format!(
            "bridge_loops: loop length mismatch ({n} vs {})",
            loop_b.len()
        ));
    }
    let vlen = mesh.verts.len();
    for &idx in loop_a {
        if idx >= vlen {
            return Err(format!(
                "bridge_loops: loop_a vertex index {idx} out of range (len {vlen})"
            ));
        }
    }
    for &idx in loop_b {
        if idx >= vlen {
            return Err(format!(
                "bridge_loops: loop_b vertex index {idx} out of range (len {vlen})"
            ));
        }
    }
    let mut seen = HashSet::with_capacity(n * 2);
    for &idx in loop_a.iter().chain(loop_b) {
        if !seen.insert(idx) {
            return Err(format!("bridge_loops: duplicate vertex index {idx}"));
        }
    }

    let na = loop_newell_normal(mesh, loop_a);
    let nb = loop_newell_normal(mesh, loop_b);
    let (da, db) = if na.x.abs() >= na.y.abs() && na.x.abs() >= na.z.abs() {
        (na.x, nb.x)
    } else if na.y.abs() >= na.z.abs() {
        (na.y, nb.y)
    } else {
        (na.z, nb.z)
    };

    let mut b_oriented: Vec<usize> = loop_b.to_vec();
    if da * db < 0.0 {
        b_oriented.reverse();
    }

    let t = twist % n;
    for i in 0..n {
        let a0 = loop_a[i];
        let a1 = loop_a[(i + 1) % n];
        let b0 = b_oriented[(i + t) % n];
        let b1 = b_oriented[(i + 1 + t) % n];
        mesh.add_face([a0, a1, b1, b0], op_id, Some("bridge"));
    }

    Ok(n)
}

fn binom(n: usize, k: usize) -> f64 {
    let k = k.min(n - k);
    let mut r = 1.0_f64;
    for i in 0..k {
        r *= (n - i) as f64;
        r /= (i + 1) as f64;
    }
    r
}

fn bernstein_basis(count: usize, t: f64, out: &mut [f64]) {
    let deg = count - 1;
    let one_m_t = 1.0 - t;
    for (i, slot) in out.iter_mut().enumerate().take(count) {
        *slot = binom(deg, i) * t.powi(i as i32) * one_m_t.powi((deg - i) as i32);
    }
}

/// Free-form deformation lattice with `NxMxK` control points (each in `2..=8`)
/// spanning the AABB `[min, max]`. `displacements` has `N*M*K` entries
/// (x-fastest, then y, then z) added to the rest control points. Uses trivariate
/// Bernstein/Bezier interpolation; vertices outside the box are clamped into `[0, 1]`.
pub fn ffd_lattice(
    mesh: &mut PolyMesh,
    min: [f64; 3],
    max: [f64; 3],
    dims: [usize; 3],
    displacements: &[[f64; 3]],
) -> Result<(), String> {
    let [nx, ny, nz] = dims;
    for (axis, &d) in dims.iter().enumerate() {
        if !(2..=8).contains(&d) {
            return Err(format!(
                "ffd_lattice: dims[{axis}] must be in 2..=8 (got {d})"
            ));
        }
    }
    for axis in 0..3 {
        if !min[axis].is_finite() || !max[axis].is_finite() {
            return Err(format!(
                "ffd_lattice: non-finite bound on axis {axis}"
            ));
        }
        if max[axis] <= min[axis] {
            return Err(format!(
                "ffd_lattice: max[{axis}] ({}) must be > min[{axis}] ({})",
                max[axis], min[axis]
            ));
        }
    }

    let expected = nx * ny * nz;
    if displacements.len() != expected {
        return Err(format!(
            "ffd_lattice: expected {expected} displacements, got {}",
            displacements.len()
        ));
    }
    for (i, d) in displacements.iter().enumerate() {
        if !d[0].is_finite() || !d[1].is_finite() || !d[2].is_finite() {
            return Err(format!(
                "ffd_lattice: non-finite displacement at index {i}"
            ));
        }
    }

    let sx = max[0] - min[0];
    let sy = max[1] - min[1];
    let sz = max[2] - min[2];

    let mut cp = Vec::with_capacity(expected);
    for k in 0..nz {
        let z = min[2] + (k as f64 / (nz - 1) as f64) * sz;
        for j in 0..ny {
            let y = min[1] + (j as f64 / (ny - 1) as f64) * sy;
            for i in 0..nx {
                let x = min[0] + (i as f64 / (nx - 1) as f64) * sx;
                let idx = i + nx * (j + ny * k);
                let d = displacements[idx];
                cp.push(Vec3::new(x + d[0], y + d[1], z + d[2]));
            }
        }
    }

    let mut bu = [0.0_f64; 8];
    let mut bv = [0.0_f64; 8];
    let mut bw = [0.0_f64; 8];

    for v in &mut mesh.verts {
        let u = ((v.x - min[0]) / sx).clamp(0.0, 1.0);
        let vv = ((v.y - min[1]) / sy).clamp(0.0, 1.0);
        let w = ((v.z - min[2]) / sz).clamp(0.0, 1.0);

        bernstein_basis(nx, u, &mut bu);
        bernstein_basis(ny, vv, &mut bv);
        bernstein_basis(nz, w, &mut bw);

        let mut p = Vec3::ZERO;
        for k in 0..nz {
            let wk = bw[k];
            let k_off = k * ny;
            for j in 0..ny {
                let wjk = wk * bv[j];
                let row = (k_off + j) * nx;
                for i in 0..nx {
                    p = p + cp[row + i] * (wjk * bu[i]);
                }
            }
        }
        *v = p;
    }

    Ok(())
}

/// Extract closed boundary edge loops of an open mesh (edges whose directed edge is
/// used once without a matching reverse directed edge). Returns loops as ordered
/// vertex index lists in deterministic order (sorted by lowest start vertex index).
pub fn boundary_loops(mesh: &PolyMesh) -> Vec<Vec<usize>> {
    let mut edge_counts: HashMap<(usize, usize), usize> = HashMap::new();
    for f in &mesh.faces {
        let fv = &f.verts;
        let len = fv.len();
        if len < 3 {
            continue;
        }
        if (0..len).any(|i| fv[i + 1..].contains(&fv[i])) {
            continue;
        }
        for i in 0..len {
            let u = fv[i];
            let v = fv[(i + 1) % len];
            *edge_counts.entry((u, v)).or_insert(0) += 1;
        }
    }

    let mut outgoing: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut boundary_edges: Vec<(usize, usize)> = Vec::new();
    for (&(u, v), &cnt) in &edge_counts {
        if cnt == 1 && !edge_counts.contains_key(&(v, u)) {
            outgoing.entry(u).or_default().push(v);
            boundary_edges.push((u, v));
        }
    }
    boundary_edges.sort_unstable();
    for targets in outgoing.values_mut() {
        targets.sort_unstable();
    }

    let mut visited: HashMap<(usize, usize), bool> = HashMap::with_capacity(boundary_edges.len());
    for &e in &boundary_edges {
        visited.insert(e, false);
    }

    let mut loops = Vec::new();
    for &(start, next) in &boundary_edges {
        if visited.get(&(start, next)).copied().unwrap_or(true) {
            continue;
        }
        visited.insert((start, next), true);
        let mut lp = vec![start];
        let mut cur = next;
        let mut closed = false;

        loop {
            if cur == start {
                closed = true;
                break;
            }
            lp.push(cur);
            let Some(targets) = outgoing.get(&cur) else {
                break;
            };
            let next_v = targets
                .iter()
                .copied()
                .find(|&t| !visited.get(&(cur, t)).copied().unwrap_or(true));
            match next_v {
                Some(nv) => {
                    visited.insert((cur, nv), true);
                    cur = nv;
                }
                None => break,
            }
        }

        if closed && lp.len() >= 3 {
            if let Some((min_pos, _)) = lp.iter().enumerate().min_by_key(|&(_, &v)| v) {
                lp.rotate_left(min_pos);
            }
            loops.push(lp);
        }
    }

    loops.sort_by_key(|lp| lp[0]);
    loops
}

const MAX_SKIN_NODES: usize = 64;
const MAX_SKIN_EDGES: usize = 128;
const MAX_SKIN_PRIMITIVES: usize = 250;

/// Blender-skin-modifier style character/creature base: a smooth, closed, quad-dominant manifold
/// mesh around a skeleton graph.
///
/// `nodes`: `(position, radius)` per joint (Z-up metres). `edges`: index pairs.
/// `voxel`: mesh resolution (`> 0`). `smooth`: smooth-union radius `k >= 0` (`0` = hard union).
/// `mirror_x`: wrap the result in [`SdfNode::MirrorX`] (nodes with `x < 0` are ignored for the
/// mirrored half; the resulting field mirrors the `x >= 0` half across the YZ plane).
pub fn skin_mesh(
    nodes: &[([f64; 3], f64)],
    edges: &[(usize, usize)],
    voxel: f64,
    smooth: f64,
    mirror_x: bool,
    op_id: u32,
) -> Result<PolyMesh, String> {
    if nodes.is_empty() || nodes.len() > MAX_SKIN_NODES {
        return Err(format!(
            "skin_mesh: node count must be in 1..={MAX_SKIN_NODES} (got {})",
            nodes.len()
        ));
    }
    if edges.len() > MAX_SKIN_EDGES {
        return Err(format!(
            "skin_mesh: edge count {} exceeds limit {MAX_SKIN_EDGES}",
            edges.len()
        ));
    }
    if !voxel.is_finite() || voxel <= 0.0 {
        return Err(format!(
            "skin_mesh: voxel must be finite and > 0 (got {voxel})"
        ));
    }
    if !smooth.is_finite() || smooth < 0.0 {
        return Err(format!(
            "skin_mesh: smooth must be finite and >= 0 (got {smooth})"
        ));
    }

    let mut max_radius = 0.0_f64;
    let mut min_b = [f64::INFINITY; 3];
    let mut max_b = [f64::NEG_INFINITY; 3];

    for (i, &(p, r)) in nodes.iter().enumerate() {
        if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
            return Err(format!("skin_mesh: node {i} has non-finite position"));
        }
        if !r.is_finite() || r <= 0.0 {
            return Err(format!(
                "skin_mesh: node {i} radius must be finite and > 0 (got {r})"
            ));
        }
        if r > max_radius {
            max_radius = r;
        }
        for axis in 0..3 {
            min_b[axis] = min_b[axis].min(p[axis] - r);
            max_b[axis] = max_b[axis].max(p[axis] + r);
        }
    }

    let mut used = vec![false; nodes.len()];
    for (ei, &(a, b)) in edges.iter().enumerate() {
        if a >= nodes.len() || b >= nodes.len() {
            return Err(format!(
                "skin_mesh: edge {ei} index ({a}, {b}) out of range (nodes len {})",
                nodes.len()
            ));
        }
        if a == b {
            return Err(format!(
                "skin_mesh: edge {ei} is a self-loop ({a} == {b})"
            ));
        }
        used[a] = true;
        used[b] = true;
    }

    let mut prims: Vec<SdfNode> = Vec::new();
    for (i, &(p, r)) in nodes.iter().enumerate() {
        if !used[i] {
            if prims.len() >= MAX_SKIN_PRIMITIVES {
                return Err(format!(
                    "skin_mesh: too many primitives (limit {MAX_SKIN_PRIMITIVES})"
                ));
            }
            prims.push(SdfNode::Sphere { c: p, r });
        }
    }

    for &(a, b) in edges {
        let (pa, ra) = nodes[a];
        let (pb, rb) = nodes[b];
        let dx = pb[0] - pa[0];
        let dy = pb[1] - pa[1];
        let dz = pb[2] - pa[2];
        let len = (dx * dx + dy * dy + dz * dz).sqrt();
        let n_seg = ((len / (2.0 * voxel)).ceil() as usize).clamp(1, 8);
        if prims.len() + n_seg > MAX_SKIN_PRIMITIVES {
            return Err(format!(
                "skin_mesh: too many primitives ({}, limit {MAX_SKIN_PRIMITIVES})",
                prims.len() + n_seg
            ));
        }
        for i in 0..n_seg {
            let t0 = i as f64 / n_seg as f64;
            let t1 = (i + 1) as f64 / n_seg as f64;
            let tm = (i as f64 + 0.5) / n_seg as f64;
            let sa = [
                pa[0] + dx * t0,
                pa[1] + dy * t0,
                pa[2] + dz * t0,
            ];
            let sb = [
                pa[0] + dx * t1,
                pa[1] + dy * t1,
                pa[2] + dz * t1,
            ];
            let sr = ra + (rb - ra) * tm;
            prims.push(SdfNode::Capsule { a: sa, b: sb, r: sr });
        }
    }

    while prims.len() > 1 {
        let mut next = Vec::with_capacity((prims.len() + 1) / 2);
        let mut iter = prims.into_iter();
        while let Some(a) = iter.next() {
            if let Some(b) = iter.next() {
                let node = if smooth > 0.0 {
                    SdfNode::SmoothUnion(Box::new(a), Box::new(b), smooth)
                } else {
                    SdfNode::Union(Box::new(a), Box::new(b))
                };
                next.push(node);
            } else {
                next.push(a);
            }
        }
        prims = next;
    }

    let mut root = prims
        .pop()
        .ok_or_else(|| "skin_mesh: no primitives generated".to_string())?;
    if mirror_x {
        root = SdfNode::MirrorX(Box::new(root));
    }

    let pad = max_radius + 2.0 * smooth + 3.0 * voxel;
    let mut min = [min_b[0] - pad, min_b[1] - pad, min_b[2] - pad];
    let mut max = [max_b[0] + pad, max_b[1] + pad, max_b[2] + pad];
    if mirror_x {
        // Snap half-extent to an exact multiple of `voxel` so x = 0 lies on a grid sample plane.
        let half_steps = (min[0].abs().max(max[0].abs()) / voxel).ceil();
        let max_abs_x = half_steps * voxel;
        min[0] = -max_abs_x;
        max[0] = max_abs_x;
    }

    let opts = SdfMeshOpts {
        voxel,
        min,
        max,
        sharp_deg: 0.0,
        decimate_ratio: 0.0,
        op_id,
    };
    make_sdf(&root, &opts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::invariants::MeshInvariants;
    use crate::primitives::{make_box, make_icosphere, make_plane};

    #[test]
    fn shrinkwrap_projects_plane_onto_sphere() {
        let sphere = make_icosphere(1.0, 3, 1);
        let mut plane = make_plane(1.2, 1.2, 8, 8, 2).expect("make_plane");
        for v in &mut plane.verts {
            v.z = 1.3;
        }

        let opts = ShrinkwrapOpts {
            offset: 0.0,
            max_dist: f64::INFINITY,
            keep_above: false,
            smooth_iters: 0,
        };
        let moved = shrinkwrap(&mut plane, &sphere, &opts).expect("shrinkwrap");
        assert!(moved > 0);
        for v in &plane.verts {
            let r = v.len();
            assert!((r - 1.0).abs() < 0.03, "expected radius ~1.0, got {r}");
        }
    }

    #[test]
    fn shrinkwrap_offset_and_max_dist() {
        let sphere = make_icosphere(1.0, 3, 1);
        let mut plane = make_plane(1.2, 1.2, 6, 6, 2).expect("make_plane");
        for v in &mut plane.verts {
            v.z = 1.3;
        }

        let opts_offset = ShrinkwrapOpts {
            offset: 0.05,
            max_dist: f64::INFINITY,
            keep_above: false,
            smooth_iters: 0,
        };
        let moved = shrinkwrap(&mut plane, &sphere, &opts_offset).expect("shrinkwrap offset");
        assert!(moved > 0);
        for v in &plane.verts {
            let r = v.len();
            assert!((r - 1.05).abs() < 0.03, "expected radius ~1.05, got {r}");
        }

        let mut far_plane = make_plane(1.0, 1.0, 4, 4, 3).expect("make_plane");
        for v in &mut far_plane.verts {
            v.z = 1.3;
        }
        let orig = far_plane.verts.clone();
        let opts_dist = ShrinkwrapOpts {
            offset: 0.0,
            max_dist: 0.1,
            keep_above: false,
            smooth_iters: 0,
        };
        let moved_far = shrinkwrap(&mut far_plane, &sphere, &opts_dist).expect("shrinkwrap max_dist");
        assert_eq!(moved_far, 0);
        assert_eq!(far_plane.verts, orig);
    }

    #[test]
    fn shrinkwrap_keep_above_skips_inside() {
        let sphere = make_icosphere(1.0, 3, 1);
        let mut mesh = PolyMesh::new();
        let v_inside = mesh.add_vert(Vec3::new(0.0, 0.0, 0.5));
        let v_outside = mesh.add_vert(Vec3::new(0.0, 0.0, 1.5));
        let v_other = mesh.add_vert(Vec3::new(0.2, 0.0, 1.5));
        mesh.add_face(&[v_inside, v_outside, v_other][..], 1, None);

        let opts = ShrinkwrapOpts {
            offset: 0.0,
            max_dist: f64::INFINITY,
            keep_above: true,
            smooth_iters: 0,
        };
        let moved = shrinkwrap(&mut mesh, &sphere, &opts).expect("shrinkwrap keep_above");
        assert_eq!(moved, 2);
        assert!((mesh.verts[v_inside] - Vec3::new(0.0, 0.0, 0.5)).len() < 1e-12);
        assert!((mesh.verts[v_outside].len() - 1.0).abs() < 0.03);
        assert!((mesh.verts[v_other].len() - 1.0).abs() < 0.03);
    }

    #[test]
    fn bridge_two_rings_makes_closed_tube() {
        let mut mesh = PolyMesh::new();
        let n = 8usize;
        let mut ring_a = Vec::with_capacity(n);
        let mut ring_b = Vec::with_capacity(n);
        for i in 0..n {
            let ang = 2.0 * std::f64::consts::PI * (i as f64 / n as f64);
            let x = ang.cos();
            let y = ang.sin();
            ring_a.push(mesh.add_vert(Vec3::new(x, y, 0.0)));
            ring_b.push(mesh.add_vert(Vec3::new(x, y, 1.0)));
        }

        let added = bridge_loops(&mut mesh, &ring_a, &ring_b, 0, 10).expect("bridge_loops");
        assert_eq!(added, 8);

        // Add bottom and top end caps so the tube is watertight.
        let cap_a: Vec<usize> = ring_a.iter().copied().rev().collect();
        mesh.add_face(cap_a, 11, Some("cap"));
        mesh.add_face(ring_b.clone(), 11, Some("cap"));

        let inv = MeshInvariants::compute(&mesh);
        assert_eq!(inv.boundary_edges, 0);
        assert_eq!(inv.non_manifold_edges, 0);
        assert!(inv.signed_volume > 0.0);
        assert!(inv.is_valid_solid());
    }

    #[test]
    fn bridge_rejects_length_mismatch() {
        let mut mesh = PolyMesh::new();
        for i in 0..7 {
            mesh.add_vert(Vec3::new(i as f64, 0.0, 0.0));
        }
        let err = bridge_loops(&mut mesh, &[0, 1, 2], &[3, 4, 5, 6], 0, 1)
            .expect_err("expected length mismatch error");
        assert!(err.contains("mismatch") || err.contains("length"));
    }

    #[test]
    fn bridge_loops_rejects_duplicates() {
        let mut mesh = PolyMesh::new();
        for i in 0..5 {
            mesh.add_vert(Vec3::new(i as f64, 0.0, 0.0));
        }
        assert!(bridge_loops(&mut mesh, &[0, 0, 1], &[2, 3, 4], 0, 1).is_err());
        assert!(bridge_loops(&mut mesh, &[0, 1, 2], &[2, 3, 4], 0, 1).is_err());
    }

    #[test]
    fn ffd_identity_zero_displacement() {
        let mut mesh = make_box(2.0, 2.0, 2.0, 1);
        let orig = mesh.verts.clone();
        let disps = vec![[0.0, 0.0, 0.0]; 3 * 3 * 3];
        ffd_lattice(&mut mesh, [-1.0, -1.0, -1.0], [1.0, 1.0, 1.0], [3, 3, 3], &disps)
            .expect("ffd identity");
        for (a, b) in orig.iter().zip(&mesh.verts) {
            assert!((*a - *b).len() < 1e-9, "drift: {a:?} vs {b:?}");
        }
    }

    #[test]
    fn ffd_uniform_translation() {
        let mut mesh = make_box(2.0, 2.0, 2.0, 1);
        let orig = mesh.verts.clone();
        let disps = vec![[0.0, 0.0, 0.5]; 2 * 3 * 4];
        ffd_lattice(&mut mesh, [-1.0, -1.0, -1.0], [1.0, 1.0, 1.0], [2, 3, 4], &disps)
            .expect("ffd uniform");
        for (a, b) in orig.iter().zip(&mesh.verts) {
            let expected = Vec3::new(a.x, a.y, a.z + 0.5);
            assert!(
                (*b - expected).len() < 1e-9,
                "expected {expected:?}, got {b:?}"
            );
        }
    }

    #[test]
    fn ffd_bulge_moves_center_more() {
        let mut plane = make_plane(2.0, 2.0, 4, 4, 1).expect("make_plane");
        let mut disps = vec![[0.0, 0.0, 0.0]; 3 * 3 * 3];
        // Center control point (i=1, j=1, k=1) in x-fastest order.
        let center_idx = 1 + 3 * (1 + 3 * 1);
        disps[center_idx] = [0.0, 0.0, 1.0];

        ffd_lattice(&mut plane, [-1.0, -1.0, -1.0], [1.0, 1.0, 1.0], [3, 3, 3], &disps)
            .expect("ffd bulge");

        let center_v = plane
            .verts
            .iter()
            .find(|v| v.x.abs() < 1e-6 && v.y.abs() < 1e-6)
            .expect("center vert");
        let corner_v = plane
            .verts
            .iter()
            .find(|v| (v.x - 1.0).abs() < 1e-6 && (v.y - 1.0).abs() < 1e-6)
            .expect("corner vert");
        assert!(
            center_v.z > corner_v.z,
            "expected center z ({}) > corner z ({})",
            center_v.z,
            corner_v.z
        );
    }

    #[test]
    fn boundary_loops_of_open_plane() {
        let plane = make_plane(2.0, 2.0, 3, 3, 1).expect("make_plane"); // 4x4 vertex grid = 12 boundary verts
        let loops = boundary_loops(&plane);
        assert_eq!(loops.len(), 1);
        assert_eq!(loops[0].len(), 12);

        let cube = make_box(1.0, 1.0, 1.0, 2);
        let cube_loops = boundary_loops(&cube);
        assert_eq!(cube_loops.len(), 0);
    }

    #[test]
    fn boundary_loops_skips_degenerate_faces() {
        let mut mesh = PolyMesh::new();
        mesh.add_vert(Vec3::new(0.0, 0.0, 0.0));
        mesh.add_vert(Vec3::new(1.0, 0.0, 0.0));
        mesh.add_vert(Vec3::new(0.0, 1.0, 0.0));
        mesh.add_face([0, 1, 2, 0], 1, None);
        assert!(boundary_loops(&mesh).is_empty());
    }

    #[test]
    fn skin_single_edge_volume() {
        use std::f64::consts::PI;
        let r = 0.1;
        let len = 1.0;
        let nodes = [([0.0, 0.0, 0.0], r), ([len, 0.0, 0.0], r)];
        let edges = [(0, 1)];
        let mesh = skin_mesh(&nodes, &edges, 0.02, 0.0, false, 1)
            .expect("skin_single_edge_volume");
        let inv = MeshInvariants::compute(&mesh);
        assert!(inv.watertight, "expected watertight mesh");
        assert_eq!(inv.non_manifold_edges, 0, "expected manifold mesh");
        let exact = PI * r * r * len + (4.0 / 3.0) * PI * r * r * r;
        let rel_err = (inv.volume - exact).abs() / exact;
        assert!(
            rel_err < 0.08,
            "volume relative error too high: {rel_err} (got {}, expected {exact})",
            inv.volume
        );
    }

    #[test]
    fn skin_branching_is_one_closed_manifold() {
        let nodes = [
            ([0.0, 0.0, 0.0], 0.12),
            ([0.6, 0.0, 0.0], 0.08),
            ([-0.3, 0.5, 0.0], 0.08),
            ([0.0, 0.0, 0.7], 0.08),
        ];
        let edges = [(0, 1), (0, 2), (0, 3)];
        let mesh = skin_mesh(&nodes, &edges, 0.04, 0.05, false, 2)
            .expect("skin_branching_is_one_closed_manifold");
        let inv = MeshInvariants::compute(&mesh);
        assert!(inv.watertight, "expected closed watertight mesh");
        assert_eq!(inv.non_manifold_edges, 0, "expected 0 non-manifold edges");

        let n_verts = mesh.verts.len();
        let mut parent: Vec<usize> = (0..n_verts).collect();
        fn find(parent: &mut [usize], mut x: usize) -> usize {
            while parent[x] != x {
                parent[x] = parent[parent[x]];
                x = parent[x];
            }
            x
        }
        for f in &mesh.faces {
            if f.verts.len() < 2 {
                continue;
            }
            let r0 = find(&mut parent, f.verts[0]);
            for &v in &f.verts[1..] {
                let rv = find(&mut parent, v);
                if rv != r0 {
                    parent[rv] = r0;
                }
            }
        }
        let mut roots = std::collections::HashSet::new();
        for f in &mesh.faces {
            for &v in &f.verts {
                roots.insert(find(&mut parent, v));
            }
        }
        assert_eq!(
            roots.len(),
            1,
            "expected 1 connected component, got {}",
            roots.len()
        );
    }

    #[test]
    fn skin_taper_radius_monotonic() {
        let nodes = [([0.0, 0.0, 0.0], 0.2), ([1.0, 0.0, 0.0], 0.05)];
        let edges = [(0, 1)];
        let mesh = skin_mesh(&nodes, &edges, 0.03, 0.02, false, 3)
            .expect("skin_taper_radius_monotonic");
        let mut max_thick = 0.0_f64;
        let mut max_thin = 0.0_f64;
        for v in &mesh.verts {
            let radial = (v.y * v.y + v.z * v.z).sqrt();
            if v.x.abs() <= 0.1 {
                max_thick = max_thick.max(radial);
            }
            if (v.x - 1.0).abs() <= 0.1 {
                max_thin = max_thin.max(radial);
            }
        }
        assert!(
            max_thick > max_thin,
            "expected thick end radial ({max_thick}) > thin end radial ({max_thin})"
        );
    }

    #[test]
    fn skin_mirror_x_is_symmetric() {
        let voxel = 0.05;
        let nodes = [
            ([0.2, 0.0, 0.0], 0.1),
            ([0.6, 0.1, 0.2], 0.08),
        ];
        let edges = [(0, 1)];
        let mesh = skin_mesh(&nodes, &edges, voxel, 0.02, true, 4)
            .expect("skin_mirror_x_is_symmetric");
        let tol = 0.5 * voxel;
        for v in &mesh.verts {
            let mirrored = Vec3::new(-v.x, v.y, v.z);
            let min_d = mesh
                .verts
                .iter()
                .map(|u| (*u - mirrored).len())
                .fold(f64::INFINITY, f64::min);
            assert!(
                min_d <= tol,
                "vertex {v:?} missing mirrored partner within {tol} (nearest dist {min_d})"
            );
        }
    }

    #[test]
    fn skin_rejects_bad_input() {
        let ok_nodes = [([0.0, 0.0, 0.0], 0.1), ([0.5, 0.0, 0.0], 0.1)];
        assert!(skin_mesh(&ok_nodes, &[(0, 5)], 0.05, 0.0, false, 1).is_err());
        assert!(skin_mesh(&ok_nodes, &[(0, 0)], 0.05, 0.0, false, 1).is_err());
        assert!(skin_mesh(&[([0.0, 0.0, 0.0], 0.0)], &[], 0.05, 0.0, false, 1).is_err());
        assert!(skin_mesh(&ok_nodes, &[(0, 1)], f64::NAN, 0.0, false, 1).is_err());
        let nodes_65 = vec![([0.0, 0.0, 0.0], 0.1); 65];
        assert!(skin_mesh(&nodes_65, &[], 0.05, 0.0, false, 1).is_err());
        let edges_300 = vec![(0, 1); 300];
        assert!(skin_mesh(&ok_nodes, &edges_300, 0.05, 0.0, false, 1).is_err());
    }

    #[test]
    fn skin_too_many_primitives_errors() {
        let nodes: Vec<([f64; 3], f64)> = (0..33)
            .map(|i| ([i as f64, 0.0, 0.0], 0.1))
            .collect();
        let edges: Vec<(usize, usize)> = (0..32).map(|i| (i, i + 1)).collect();
        let err = skin_mesh(&nodes, &edges, 0.05, 0.0, false, 1)
            .expect_err("expected too many primitives error");
        assert!(
            err.contains("too many"),
            "expected error containing 'too many', got: {err}"
        );
    }
}
