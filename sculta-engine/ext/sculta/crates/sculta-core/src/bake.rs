//! CPU geometry baking: ambient occlusion, mean curvature, edge wear, and vertex scalar colors.
//!
//! Uses a small self-contained BVH with median centroid splits, slab ray-AABB tests,
//! Möller–Trumbore ray-triangle intersection, and a deterministic `xorshift32` PRNG.

use crate::math::Vec3;
use crate::mesh::PolyMesh;
use std::collections::HashSet;
use std::f64::consts::PI;

const MAX_VERTS: usize = 400_000;
const MAX_TRIS: usize = 300_000;
const LEAF_SIZE: usize = 4;

/// Options for [`bake_ao`].
#[derive(Debug, Clone, PartialEq)]
pub struct AoOpts {
    /// Hemisphere samples per vertex (`4..=256`).
    pub samples: u32,
    /// Maximum occlusion ray distance (`> 0`).
    pub max_dist: f64,
    /// Self-intersection ray bias (default `1e-4`).
    pub bias: f64,
    /// Deterministic RNG seed mixed with each vertex index.
    pub seed: u32,
}

impl Default for AoOpts {
    fn default() -> Self {
        Self {
            samples: 32,
            max_dist: 1.0,
            bias: 1e-4,
            seed: 1,
        }
    }
}

#[derive(Clone, Copy)]
struct Tri {
    a: Vec3,
    b: Vec3,
    c: Vec3,
    centroid: Vec3,
    bmin: Vec3,
    bmax: Vec3,
}

#[derive(Clone, Copy)]
struct BvhNode {
    bmin: Vec3,
    bmax: Vec3,
    /// For internal nodes (`count == 0`): indices of left and right children.
    /// For leaf nodes (`count > 0`): `left_or_first` is the starting index in `tris`.
    left_or_first: u32,
    right: u32,
    count: u32,
}

struct Bvh {
    tris: Vec<Tri>,
    nodes: Vec<BvhNode>,
}

impl Bvh {
    fn build(mut tris: Vec<Tri>) -> Self {
        if tris.is_empty() {
            return Self {
                tris,
                nodes: Vec::new(),
            };
        }
        let mut nodes = Vec::with_capacity(tris.len() * 2);
        let n = tris.len();
        Self::build_node(&mut tris, &mut nodes, 0, n);
        Self { tris, nodes }
    }

    fn build_node(tris: &mut [Tri], nodes: &mut Vec<BvhNode>, start: usize, end: usize) -> usize {
        let mut bmin = Vec3::splat(f64::INFINITY);
        let mut bmax = Vec3::splat(f64::NEG_INFINITY);
        let mut cmin = Vec3::splat(f64::INFINITY);
        let mut cmax = Vec3::splat(f64::NEG_INFINITY);
        for t in &tris[start..end] {
            bmin = bmin.min(t.bmin);
            bmax = bmax.max(t.bmax);
            cmin = cmin.min(t.centroid);
            cmax = cmax.max(t.centroid);
        }
        let node_idx = nodes.len();
        let count = end - start;
        nodes.push(BvhNode {
            bmin,
            bmax,
            left_or_first: start as u32,
            right: 0,
            count: count as u32,
        });
        if count <= LEAF_SIZE {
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
        let slice = &mut tris[start..end];
        let mid_local = count / 2;
        slice.select_nth_unstable_by(mid_local, |t1, t2| {
            let v1 = [t1.centroid.x, t1.centroid.y, t1.centroid.z][axis];
            let v2 = [t2.centroid.x, t2.centroid.y, t2.centroid.z][axis];
            v1.partial_cmp(&v2).unwrap_or(std::cmp::Ordering::Equal)
        });
        let mid = start + mid_local;
        let left = Self::build_node(tris, nodes, start, mid);
        let right = Self::build_node(tris, nodes, mid, end);
        nodes[node_idx].left_or_first = left as u32;
        nodes[node_idx].right = right as u32;
        nodes[node_idx].count = 0;
        node_idx
    }

    fn any_hit(&self, origin: Vec3, dir: Vec3, t_min: f64, t_max: f64) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let inv_dir = Vec3::new(1.0 / dir.x, 1.0 / dir.y, 1.0 / dir.z);
        let mut stack = [0usize; 64];
        let mut sp = 1usize;
        stack[0] = 0;
        while sp > 0 {
            sp -= 1;
            let node = self.nodes[stack[sp]];
            if !slab_hit(origin, inv_dir, node.bmin, node.bmax, t_min, t_max) {
                continue;
            }
            if node.count > 0 {
                let first = node.left_or_first as usize;
                let end = first + node.count as usize;
                for t in &self.tris[first..end] {
                    if moller_trumbore_hit(origin, dir, t.a, t.b, t.c, t_min, t_max) {
                        return true;
                    }
                }
            } else {
                let left = node.left_or_first as usize;
                let right = node.right as usize;
                if sp + 2 <= stack.len() {
                    stack[sp] = left;
                    stack[sp + 1] = right;
                    sp += 2;
                }
            }
        }
        false
    }
}

#[inline]
fn slab_axis(o: f64, inv: f64, lo: f64, hi: f64, tmin: &mut f64, tmax: &mut f64) -> bool {
    if inv.is_infinite() {
        return o >= lo && o <= hi;
    }
    let t1 = (lo - o) * inv;
    let t2 = (hi - o) * inv;
    *tmin = (*tmin).max(t1.min(t2));
    *tmax = (*tmax).min(t1.max(t2));
    true
}

#[inline]
fn slab_hit(origin: Vec3, inv_dir: Vec3, bmin: Vec3, bmax: Vec3, t_min: f64, t_max: f64) -> bool {
    let mut tmin = t_min;
    let mut tmax = t_max;
    slab_axis(origin.x, inv_dir.x, bmin.x, bmax.x, &mut tmin, &mut tmax)
        && slab_axis(origin.y, inv_dir.y, bmin.y, bmax.y, &mut tmin, &mut tmax)
        && slab_axis(origin.z, inv_dir.z, bmin.z, bmax.z, &mut tmin, &mut tmax)
        && tmax >= tmin
}

#[inline]
fn moller_trumbore_hit(
    origin: Vec3,
    dir: Vec3,
    a: Vec3,
    b: Vec3,
    c: Vec3,
    t_min: f64,
    t_max: f64,
) -> bool {
    let e1 = b - a;
    let e2 = c - a;
    let h = dir.cross(e2);
    let det = e1.dot(h);
    if det.abs() < 1e-12 {
        return false;
    }
    let inv_det = 1.0 / det;
    let s = origin - a;
    let u = inv_det * s.dot(h);
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let q = s.cross(e1);
    let v = inv_det * dir.dot(q);
    if v < 0.0 || u + v > 1.0 {
        return false;
    }
    let t = inv_det * e2.dot(q);
    t > t_min && t < t_max
}

#[inline]
fn xorshift32(state: &mut u32) -> u32 {
    let mut x = *state;
    if x == 0 {
        x = 0x9e37_79b9;
    }
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    x
}

#[inline]
fn rand_01(state: &mut u32) -> f64 {
    (xorshift32(state) as f64) * (1.0 / 4_294_967_296.0)
}

#[inline]
fn ortho_basis(n: Vec3) -> (Vec3, Vec3) {
    let up = if n.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
    let t = up.cross(n).normalized();
    let b = n.cross(t).normalized();
    (t, b)
}

fn check_mesh_limits(mesh: &PolyMesh) -> Result<usize, String> {
    if mesh.verts.len() > MAX_VERTS {
        return Err(format!(
            "bake: vertex count {} exceeds limit {}",
            mesh.verts.len(),
            MAX_VERTS
        ));
    }
    let mut tri_count = 0usize;
    for f in &mesh.faces {
        if f.verts.len() >= 3 {
            tri_count += f.verts.len() - 2;
        }
    }
    if tri_count > MAX_TRIS {
        return Err(format!(
            "bake: triangle count {} exceeds limit {}",
            tri_count, MAX_TRIS
        ));
    }
    Ok(tri_count)
}

fn fan_tris_and_normals(mesh: &PolyMesh, tri_count: usize) -> (Vec<Tri>, Vec<Vec3>) {
    let mut tris = Vec::with_capacity(tri_count);
    let mut normals = vec![Vec3::ZERO; mesh.verts.len()];
    for f in &mesh.faces {
        let k = f.verts.len();
        if k < 3 {
            continue;
        }
        let i0 = f.verts[0];
        let a = mesh.verts[i0];
        for i in 1..k - 1 {
            let i1 = f.verts[i];
            let i2 = f.verts[i + 1];
            let b = mesh.verts[i1];
            let c = mesh.verts[i2];
            let n = (b - a).cross(c - a); // magnitude = 2 * area
            normals[i0] += n;
            normals[i1] += n;
            normals[i2] += n;
            let bmin = a.min(b).min(c);
            let bmax = a.max(b).max(c);
            let centroid = (a + b + c) * (1.0 / 3.0);
            tris.push(Tri {
                a,
                b,
                c,
                centroid,
                bmin,
                bmax,
            });
        }
    }
    for n in &mut normals {
        let len_sq = n.len_sq();
        *n = if len_sq > 1e-18 {
            *n * (1.0 / len_sq.sqrt())
        } else {
            Vec3::Z
        };
    }
    (tris, normals)
}

/// Bake per-vertex ambient occlusion (`1.0` = open, `0.0` = occluded) using cosine-weighted
/// hemisphere rays around each vertex's area-weighted normal against the mesh's own triangles.
pub fn bake_ao(mesh: &PolyMesh, opts: &AoOpts) -> Result<Vec<f32>, String> {
    if !(4..=256).contains(&opts.samples) {
        return Err(format!(
            "bake_ao: samples must be in 4..=256, got {}",
            opts.samples
        ));
    }
    if !opts.max_dist.is_finite() || opts.max_dist <= 0.0 {
        return Err(format!(
            "bake_ao: max_dist must be finite and > 0, got {}",
            opts.max_dist
        ));
    }
    if !opts.bias.is_finite() || opts.bias < 0.0 {
        return Err(format!(
            "bake_ao: bias must be finite and >= 0, got {}",
            opts.bias
        ));
    }
    let tri_count = check_mesh_limits(mesh)?;
    if mesh.verts.is_empty() {
        return Ok(Vec::new());
    }
    let (tris, normals) = fan_tris_and_normals(mesh, tri_count);
    let bvh = Bvh::build(tris);
    let t_min = opts.bias.max(1e-6);
    let inv_samples = 1.0 / opts.samples as f64;
    let mut out = Vec::with_capacity(mesh.verts.len());

    for (vi, &p) in mesh.verts.iter().enumerate() {
        let n = normals[vi];
        let (t, b) = ortho_basis(n);
        let origin = p + n * opts.bias;
        let mut rng = (vi as u32) ^ opts.seed;
        if rng == 0 {
            rng = 0x9e37_79b9;
        }
        let mut occluded = 0u32;
        for _ in 0..opts.samples {
            let u1 = rand_01(&mut rng);
            let u2 = rand_01(&mut rng);
            let r = u1.sqrt();
            let phi = 2.0 * PI * u2;
            let lx = r * phi.cos();
            let ly = r * phi.sin();
            let lz = (1.0 - u1).max(0.0).sqrt();
            let dir = (t * lx + b * ly + n * lz).normalized();
            if bvh.any_hit(origin, dir, t_min, opts.max_dist) {
                occluded += 1;
            }
        }
        out.push((1.0 - occluded as f64 * inv_samples) as f32);
    }

    Ok(out)
}

/// Bake per-vertex signed mean curvature normalised to `[-1.0, 1.0]` by the 98th percentile of `|H|`.
///
/// Positive values indicate convex regions, negative values indicate concave regions.
pub fn bake_curvature(mesh: &PolyMesh) -> Result<Vec<f32>, String> {
    let tri_count = check_mesh_limits(mesh)?;
    let nv = mesh.verts.len();
    if nv == 0 {
        return Ok(Vec::new());
    }
    let (_, normals) = fan_tris_and_normals(mesh, tri_count);

    // Build deduplicated undirected 1-ring adjacency from face boundary edges.
    let mut neighbors: Vec<HashSet<usize>> = vec![HashSet::new(); nv];
    for f in &mesh.faces {
        let k = f.verts.len();
        if k < 2 {
            continue;
        }
        for i in 0..k {
            let a = f.verts[i];
            let b = f.verts[(i + 1) % k];
            if a != b {
                neighbors[a].insert(b);
                neighbors[b].insert(a);
            }
        }
    }

    // Umbrella Laplacian L(p) = p - avg(neighbors) so dot(L(p), outward_normal) is
    // positive on convex surfaces and negative on concave surfaces.
    let mut raw = vec![0.0f64; nv];
    let mut abs_vals = Vec::with_capacity(nv);
    for i in 0..nv {
        let ring = &neighbors[i];
        if ring.is_empty() {
            continue;
        }
        let mut avg = Vec3::ZERO;
        for &j in ring {
            avg += mesh.verts[j];
        }
        avg = avg * (1.0 / ring.len() as f64);
        let lap = mesh.verts[i] - avg;
        let h_mag = 0.5 * lap.len();
        let signed = if lap.dot(normals[i]) >= 0.0 {
            h_mag
        } else {
            -h_mag
        };
        raw[i] = signed;
        abs_vals.push(h_mag);
    }

    if abs_vals.is_empty() {
        return Ok(vec![0.0; nv]);
    }
    abs_vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let p98_idx = ((abs_vals.len() - 1) as f64 * 0.98).round() as usize;
    let p98 = abs_vals[p98_idx];
    if !p98.is_finite() || p98 <= 1e-18 {
        return Ok(vec![0.0; nv]);
    }

    Ok(raw
        .into_iter()
        .map(|h| (h / p98).clamp(-1.0, 1.0) as f32)
        .collect())
}

/// Write per-vertex scalar values as greyscale RGBA (`[v, v, v, 1.0]`) onto every face corner.
pub fn write_vertex_scalar_colors(mesh: &mut PolyMesh, values: &[f32]) -> Result<(), String> {
    if values.len() != mesh.verts.len() {
        return Err(format!(
            "write_vertex_scalar_colors: expected {} values, got {}",
            mesh.verts.len(),
            values.len()
        ));
    }
    for f in &mut mesh.faces {
        f.colors = f
            .verts
            .iter()
            .map(|&vi| {
                let v = values[vi].clamp(0.0, 1.0);
                [v, v, v, 1.0]
            })
            .collect();
    }
    Ok(())
}

/// Compute per-vertex edge wear: `clamp(max(curvature, 0) * (1 - ao) * gain + bias, 0, 1)`.
pub fn edge_wear(mesh: &PolyMesh, gain: f64, bias: f64, ao: &AoOpts) -> Result<Vec<f32>, String> {
    if !gain.is_finite() || !bias.is_finite() {
        return Err("edge_wear: gain and bias must be finite".into());
    }
    let curv = bake_curvature(mesh)?;
    let occ = bake_ao(mesh, ao)?;
    Ok(curv
        .into_iter()
        .zip(occ)
        .map(|(c, a)| {
            let w = (c.max(0.0) as f64) * (1.0 - a as f64) * gain + bias;
            w.clamp(0.0, 1.0) as f32
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primitives::{make_box, make_icosphere, make_plane};
    use smallvec::SmallVec;

    fn make_l_shape() -> PolyMesh {
        // Two perpendicular subdivided planes meeting along the X axis (y = 0, z = 0).
        // Floor lies in XY with +Z normal; wall lies in XZ with +Y normal.
        let n = 4usize;
        let size = 4.0f64;
        let mut mesh = PolyMesh::new();
        let mut grid_floor = vec![vec![0usize; n + 1]; n + 1];
        for iy in 0..=n {
            for ix in 0..=n {
                let x = size * (ix as f64 / n as f64);
                let y = size * (iy as f64 / n as f64);
                grid_floor[iy][ix] = mesh.verts.len();
                mesh.verts.push(Vec3::new(x, y, 0.0));
            }
        }
        let mut grid_wall = vec![vec![0usize; n + 1]; n + 1];
        for iz in 0..=n {
            for ix in 0..=n {
                if iz == 0 {
                    // Share crease vertices along y = 0, z = 0.
                    grid_wall[0][ix] = grid_floor[0][ix];
                } else {
                    let x = size * (ix as f64 / n as f64);
                    let z = size * (iz as f64 / n as f64);
                    grid_wall[iz][ix] = mesh.verts.len();
                    mesh.verts.push(Vec3::new(x, 0.0, z));
                }
            }
        }
        for iy in 0..n {
            for ix in 0..n {
                let v0 = grid_floor[iy][ix];
                let v1 = grid_floor[iy][ix + 1];
                let v2 = grid_floor[iy + 1][ix + 1];
                let v3 = grid_floor[iy + 1][ix];
                mesh.add_face(SmallVec::from_slice(&[v0, v1, v2, v3]), 1, None);
            }
        }
        for iz in 0..n {
            for ix in 0..n {
                let v0 = grid_wall[iz][ix];
                let v1 = grid_wall[iz + 1][ix];
                let v2 = grid_wall[iz + 1][ix + 1];
                let v3 = grid_wall[iz][ix + 1];
                mesh.add_face(SmallVec::from_slice(&[v0, v1, v2, v3]), 1, None);
            }
        }
        mesh
    }

    #[test]
    fn ao_open_plane_is_one() {
        let mesh = make_plane(4.0, 4.0, 4, 4, 1).unwrap();
        let opts = AoOpts {
            samples: 32,
            max_dist: 2.0,
            bias: 1e-4,
            seed: 42,
        };
        let ao = bake_ao(&mesh, &opts).unwrap();
        assert_eq!(ao.len(), mesh.verts.len());
        for (i, &v) in ao.iter().enumerate() {
            assert!((v - 1.0).abs() < 1e-5, "vertex {i} AO={v}, expected 1.0");
        }
    }

    #[test]
    fn ao_inside_corner_darker_than_flat() {
        let mesh = make_l_shape();
        let opts = AoOpts {
            samples: 128,
            max_dist: 1.5,
            bias: 1e-4,
            seed: 7,
        };
        let ao = bake_ao(&mesh, &opts).unwrap();
        // Interior crease vertex at (2, 0, 0) vs far corner vertex at (4, 4, 0).
        let crease = mesh
            .verts
            .iter()
            .position(|v| (v.x - 2.0).abs() < 1e-6 && v.y.abs() < 1e-6 && v.z.abs() < 1e-6)
            .unwrap();
        let far = mesh
            .verts
            .iter()
            .position(|v| (v.x - 4.0).abs() < 1e-6 && (v.y - 4.0).abs() < 1e-6 && v.z.abs() < 1e-6)
            .unwrap();
        assert!(
            ao[crease] < 0.8,
            "crease vertex AO={} should be < 0.8",
            ao[crease]
        );
        assert!(ao[far] > 0.95, "far vertex AO={} should be > 0.95", ao[far]);
    }

    #[test]
    fn curvature_sign_convex_sphere_vs_concave() {
        let convex = make_icosphere(1.0, 2, 1);
        let c_pos = bake_curvature(&convex).unwrap();
        let mean_pos: f64 = c_pos.iter().map(|&x| x as f64).sum::<f64>() / c_pos.len() as f64;
        assert!(mean_pos > 0.0, "convex icosphere mean curvature {mean_pos} should be > 0");

        let mut concave = convex.clone();
        for f in &mut concave.faces {
            f.verts.reverse();
        }
        let c_neg = bake_curvature(&concave).unwrap();
        let mean_neg: f64 = c_neg.iter().map(|&x| x as f64).sum::<f64>() / c_neg.len() as f64;
        assert!(mean_neg < 0.0, "concave icosphere mean curvature {mean_neg} should be < 0");
    }

    #[test]
    fn edge_wear_in_unit_range() {
        let mesh = make_box(2.0, 2.0, 2.0, 1);
        let opts = AoOpts {
            samples: 16,
            max_dist: 1.0,
            bias: 1e-4,
            seed: 3,
        };
        let wear = edge_wear(&mesh, 2.0, 0.1, &opts).unwrap();
        assert_eq!(wear.len(), mesh.verts.len());
        for (i, &w) in wear.iter().enumerate() {
            assert!((0.0..=1.0).contains(&w), "wear[{i}]={w} outside [0,1]");
        }
    }

    #[test]
    fn vertex_scalar_colors_written() {
        let mut mesh = make_box(1.0, 1.0, 1.0, 1);
        let vals: Vec<f32> = (0..mesh.verts.len())
            .map(|i| i as f32 / (mesh.verts.len() - 1) as f32)
            .collect();
        write_vertex_scalar_colors(&mut mesh, &vals).unwrap();
        for f in &mesh.faces {
            assert_eq!(f.colors.len(), f.verts.len());
            for (ci, &vi) in f.verts.iter().enumerate() {
                let c = f.colors[ci];
                assert!((c[0] - vals[vi]).abs() < 1e-6);
                assert!((c[1] - vals[vi]).abs() < 1e-6);
                assert!((c[2] - vals[vi]).abs() < 1e-6);
                assert!((c[3] - 1.0).abs() < 1e-6);
            }
        }
        assert!(write_vertex_scalar_colors(&mut mesh, &[0.5]).is_err());
    }

    #[test]
    fn slab_hit_parallel_on_face() {
        let inv_dir = Vec3::new(f64::INFINITY, 1.0, f64::INFINITY);
        let bmin = Vec3::new(0.0, 0.0, 0.0);
        let bmax = Vec3::new(1.0, 1.0, 1.0);
        assert!(slab_hit(Vec3::new(0.0, 0.0, 0.0), inv_dir, bmin, bmax, 0.001, 1.0));
        assert!(!slab_hit(Vec3::new(-0.1, 0.0, 0.0), inv_dir, bmin, bmax, 0.001, 1.0));
    }

    #[test]
    fn edge_wear_rejects_non_finite() {
        let mesh = make_box(1.0, 1.0, 1.0, 1);
        let opts = AoOpts {
            samples: 4,
            max_dist: 1.0,
            bias: 1e-4,
            seed: 1,
        };
        assert!(edge_wear(&mesh, f64::NAN, 0.0, &opts).is_err());
        assert!(edge_wear(&mesh, f64::INFINITY, 0.0, &opts).is_err());
        assert!(edge_wear(&mesh, 1.0, f64::NAN, &opts).is_err());
        assert!(edge_wear(&mesh, 1.0, f64::NEG_INFINITY, &opts).is_err());
    }
}
