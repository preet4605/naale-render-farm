//! Geodesic Voxel Binding skin weights (Dionne & de Lasa 2013) and Laplacian weight smoothing.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, VecDeque};

use crate::rig::VertexSkin;

const MAX_VOXELS: usize = 4_000_000;
const MAX_BONES: usize = 65_536;

#[derive(Clone, Copy, PartialEq)]
struct HeapNode {
    cost: f32,
    idx: usize,
}

impl Eq for HeapNode {}

impl Ord for HeapNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .cost
            .total_cmp(&self.cost)
            .then_with(|| other.idx.cmp(&self.idx))
    }
}

impl PartialOrd for HeapNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Geodesic voxel binding. `segments[j]` = (head, tail) of bone j in the same space as `positions`.
pub fn geodesic_voxel_weights(
    positions: &[[f32; 3]],
    triangles: &[[u32; 3]],
    segments: &[([f32; 3], [f32; 3])],
    res: u32,
    alpha: f32,
    max_influences: usize,
) -> Result<Vec<VertexSkin>, String> {
    if !(16..=256).contains(&res) {
        return Err(format!("res must be in 16..=256, got {res}"));
    }
    if !(0.0..=1.0).contains(&alpha) {
        return Err(format!("alpha must be in 0.0..=1.0, got {alpha}"));
    }
    if !(1..=4).contains(&max_influences) {
        return Err(format!(
            "max_influences must be in 1..=4, got {max_influences}"
        ));
    }
    if segments.is_empty() || segments.len() > MAX_BONES {
        return Err(format!(
            "segments count must be in 1..={MAX_BONES}, got {}",
            segments.len()
        ));
    }
    for (ti, tri) in triangles.iter().enumerate() {
        for &vi in tri {
            if vi as usize >= positions.len() {
                return Err(format!(
                    "triangle {ti} vertex index {vi} out of range for {} positions",
                    positions.len()
                ));
            }
        }
    }
    if positions.is_empty() {
        return Ok(Vec::new());
    }

    // 2. Bounding box of positions ∪ segment endpoints, padded by 2 voxels.
    let mut min_p = [f64::INFINITY; 3];
    let mut max_p = [f64::NEG_INFINITY; 3];
    for p in positions {
        for axis in 0..3 {
            let v = p[axis] as f64;
            min_p[axis] = min_p[axis].min(v);
            max_p[axis] = max_p[axis].max(v);
        }
    }
    for &(a, b) in segments {
        for p in [a, b] {
            for axis in 0..3 {
                let v = p[axis] as f64;
                min_p[axis] = min_p[axis].min(v);
                max_p[axis] = max_p[axis].max(v);
            }
        }
    }

    let raw_extent = [
        max_p[0] - min_p[0],
        max_p[1] - min_p[1],
        max_p[2] - min_p[2],
    ];
    let longest = raw_extent[0].max(raw_extent[1]).max(raw_extent[2]);
    let mut size = if longest > 1e-12 {
        longest / res as f64
    } else {
        1.0 / res as f64
    };
    let diag = {
        let d2 = raw_extent[0] * raw_extent[0]
            + raw_extent[1] * raw_extent[1]
            + raw_extent[2] * raw_extent[2];
        if d2 > 1e-24 {
            d2.sqrt()
        } else {
            size * 3.0_f64.sqrt()
        }
    };

    let compute_grid = |sz: f64| -> Result<([f64; 3], [usize; 3], usize), String> {
        let pad = 2.0 * sz;
        let origin = [min_p[0] - pad, min_p[1] - pad, min_p[2] - pad];
        let dims = [
            ((raw_extent[0] + 2.0 * pad) / sz).ceil() as usize + 1,
            ((raw_extent[1] + 2.0 * pad) / sz).ceil() as usize + 1,
            ((raw_extent[2] + 2.0 * pad) / sz).ceil() as usize + 1,
        ];
        let total_voxels = dims[0]
            .checked_mul(dims[1])
            .and_then(|v| v.checked_mul(dims[2]))
            .ok_or_else(|| "voxel grid dimensions overflow".to_string())?;
        Ok((origin, dims, total_voxels))
    };

    let (mut origin, mut dims, mut total_voxels) = compute_grid(size)?;
    for _ in 0..4 {
        if total_voxels <= MAX_VOXELS {
            break;
        }
        size *= (total_voxels as f64 / MAX_VOXELS as f64).cbrt() * 1.01;
        (origin, dims, total_voxels) = compute_grid(size)?;
    }
    if total_voxels > MAX_VOXELS {
        return Err(format!(
            "voxel grid size {total_voxels} ({}x{}x{}) exceeds cap of {MAX_VOXELS}",
            dims[0], dims[1], dims[2]
        ));
    }

    let grid = Grid { origin, size, dims };

    // 3. Conservative surface voxelization via barycentric sampling (<= 0.5 voxel step).
    let mut is_surface = vec![false; total_voxels];
    for tri in triangles {
        let p0 = to_f64(positions[tri[0] as usize]);
        let p1 = to_f64(positions[tri[1] as usize]);
        let p2 = to_f64(positions[tri[2] as usize]);
        let e01 = dist3(p0, p1) / size;
        let e12 = dist3(p1, p2) / size;
        let e20 = dist3(p2, p0) / size;
        let max_edge = e01.max(e12).max(e20);
        let steps = (max_edge / 0.4).ceil().max(1.0) as usize;
        let inv_steps = 1.0 / steps as f64;

        for i in 0..=steps {
            let u = i as f64 * inv_steps;
            for j in 0..=(steps - i) {
                let v = j as f64 * inv_steps;
                let w = 1.0 - u - v;
                let p = [
                    w * p0[0] + u * p1[0] + v * p2[0],
                    w * p0[1] + u * p1[1] + v * p2[1],
                    w * p0[2] + u * p1[2] + v * p2[2],
                ];
                let (vx, vy, vz) = grid.point_to_voxel(p);
                is_surface[grid.index(vx, vy, vz)] = true;
            }
        }
    }

    // 4. Exterior 6-connected BFS flood fill from (0, 0, 0); inside = !exterior.
    let mut is_exterior = vec![false; total_voxels];
    let mut queue = VecDeque::new();
    if !is_surface[0] {
        is_exterior[0] = true;
        queue.push_back(0usize);
    }
    while let Some(idx) = queue.pop_front() {
        let (x, y, z) = grid.coords(idx);
        let neighbors = [
            (x > 0).then(|| (x - 1, y, z)),
            (x + 1 < dims[0]).then(|| (x + 1, y, z)),
            (y > 0).then(|| (x, y - 1, z)),
            (y + 1 < dims[1]).then(|| (x, y + 1, z)),
            (z > 0).then(|| (x, y, z - 1)),
            (z + 1 < dims[2]).then(|| (x, y, z + 1)),
        ];
        for n in neighbors.into_iter().flatten() {
            let nidx = grid.index(n.0, n.1, n.2);
            if !is_surface[nidx] && !is_exterior[nidx] {
                is_exterior[nidx] = true;
                queue.push_back(nidx);
            }
        }
    }
    let is_inside: Vec<bool> = is_exterior.into_iter().map(|ext| !ext).collect();

    // Precompute nearest inside voxel per vertex (shared across all bones).
    let vertex_voxels: Vec<Option<usize>> = positions
        .iter()
        .map(|&p| nearest_inside_voxel(&grid, &is_inside, to_f64(p)))
        .collect();

    // 5. Dijkstra per bone over inside voxels (parallelized deterministically over bones).
    let n_bones = segments.len();
    let n_verts = positions.len();
    let max_threads = std::thread::available_parallelism()
        .map(|n| n.get().min(8))
        .unwrap_or(4)
        .min(n_bones)
        .max(1);

    let mut bone_dists: Vec<Vec<f32>> = vec![Vec::new(); n_bones];
    let chunk_size = n_bones.div_ceil(max_threads);

    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(max_threads);
        for (chunk_idx, out_chunk) in bone_dists.chunks_mut(chunk_size).enumerate() {
            let bone_start = chunk_idx * chunk_size;
            let grid_ref = &grid;
            let inside_ref = &is_inside;
            let vv_ref = &vertex_voxels;
            handles.push(scope.spawn(move || {
                let mut dist_buf = vec![f32::INFINITY; total_voxels];
                for (offset, out_vec) in out_chunk.iter_mut().enumerate() {
                    let seg = segments[bone_start + offset];
                    dist_buf.fill(f32::INFINITY);
                    run_bone_dijkstra(grid_ref, inside_ref, seg, &mut dist_buf);
                    let mut v_dists = Vec::with_capacity(n_verts);
                    for &vv in vv_ref {
                        v_dists.push(match vv {
                            Some(idx) => dist_buf[idx],
                            None => f32::INFINITY,
                        });
                    }
                    *out_vec = v_dists;
                }
            }));
        }
        for h in handles {
            if let Err(payload) = h.join() {
                std::panic::resume_unwind(payload);
            }
        }
    });

    // 6. Per-vertex weighting, top-max_influences, normalization, and Euclidean fallback.
    let alpha_f64 = alpha as f64;
    let mut result = Vec::with_capacity(n_verts);
    let mut candidates: Vec<(usize, f64)> = Vec::with_capacity(n_bones);

    for (vi, &pos_f32) in positions.iter().enumerate() {
        let pos = to_f64(pos_f32);
        candidates.clear();

        if let Some(vox_idx) = vertex_voxels[vi] {
            let (vx, vy, vz) = grid.coords(vox_idx);
            let vc = grid.voxel_center(vx, vy, vz);
            let pos_to_vc = dist3(pos, vc);

            for (bj, b_dists) in bone_dists.iter().enumerate() {
                let gd = b_dists[vi];
                if !gd.is_finite() {
                    continue;
                }
                let d = ((gd as f64 + pos_to_vc) / diag).clamp(1e-4, 1.0);
                let denom = (1.0 - alpha_f64) * d + alpha_f64 * d * d;
                let w = (1.0 / denom).powi(2);
                if w > 0.0 && w.is_finite() {
                    candidates.push((bj, w));
                }
            }
        }

        candidates.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        candidates.truncate(max_influences);

        let sum: f64 = candidates.iter().map(|c| c.1).sum();
        if sum <= 0.0 {
            let mut best_bone = 0usize;
            let mut best_d2 = f64::INFINITY;
            for (bj, &(a, b)) in segments.iter().enumerate() {
                let d2 = point_to_segment_dist2(pos, to_f64(a), to_f64(b));
                if d2 < best_d2 {
                    best_d2 = d2;
                    best_bone = bj;
                }
            }
            result.push(VertexSkin {
                joints: [best_bone as u16, 0, 0, 0],
                weights: [1.0, 0.0, 0.0, 0.0],
            });
        } else {
            let mut joints = [0u16; 4];
            let mut weights = [0.0f32; 4];
            let inv_sum = 1.0 / sum;
            for (slot, &(bj, w)) in candidates.iter().enumerate() {
                joints[slot] = bj as u16;
                weights[slot] = (w * inv_sum) as f32;
            }
            result.push(VertexSkin { joints, weights });
        }
    }

    Ok(result)
}

/// Laplacian smoothing over mesh 1-ring neighbours: `w_i ← (1-λ) w_i + λ·mean(w_neighbours)`,
/// then keep top-`max_influences` and renormalize to sum 1.
pub fn smooth_weights(
    weights: &mut [VertexSkin],
    n_bones: usize,
    triangles: &[[u32; 3]],
    iterations: u32,
    lambda: f32,
    max_influences: usize,
) {
    let n_verts = weights.len();
    if n_verts == 0 || n_bones == 0 || iterations == 0 {
        return;
    }
    let max_inf = max_influences.clamp(1, 4);
    let lam = (lambda as f64).clamp(0.0, 1.0);
    let one_minus_lam = 1.0 - lam;

    let mut neighbors: Vec<Vec<usize>> = vec![Vec::new(); n_verts];
    for &[a, b, c] in triangles {
        let (a, b, c) = (a as usize, b as usize, c as usize);
        if a < n_verts && b < n_verts && c < n_verts {
            if a != b {
                neighbors[a].push(b);
                neighbors[b].push(a);
            }
            if b != c {
                neighbors[b].push(c);
                neighbors[c].push(b);
            }
            if c != a {
                neighbors[c].push(a);
                neighbors[a].push(c);
            }
        }
    }
    for list in &mut neighbors {
        list.sort_unstable();
        list.dedup();
    }

    let mut next_weights = weights.to_vec();
    let mut accum = vec![0.0f64; n_bones];
    let mut seen = vec![false; n_bones];
    let mut touched: Vec<usize> = Vec::with_capacity(16);
    let mut candidates: Vec<(usize, f64)> = Vec::with_capacity(16);

    for _ in 0..iterations {
        for (vi, nb_list) in neighbors.iter().enumerate() {
            if nb_list.is_empty() {
                next_weights[vi] = weights[vi];
                continue;
            }

            touched.clear();
            for s in 0..4 {
                let w = weights[vi].weights[s] as f64;
                if w > 0.0 {
                    let j = weights[vi].joints[s] as usize;
                    if j < n_bones {
                        if !seen[j] {
                            seen[j] = true;
                            touched.push(j);
                        }
                        accum[j] += one_minus_lam * w;
                    }
                }
            }

            let inv_deg = lam / nb_list.len() as f64;
            for &nb in nb_list {
                for s in 0..4 {
                    let w = weights[nb].weights[s] as f64;
                    if w > 0.0 {
                        let j = weights[nb].joints[s] as usize;
                        if j < n_bones {
                            if !seen[j] {
                                seen[j] = true;
                                touched.push(j);
                            }
                            accum[j] += inv_deg * w;
                        }
                    }
                }
            }

            candidates.clear();
            for &j in &touched {
                let val = accum[j];
                accum[j] = 0.0;
                seen[j] = false;
                if val > 0.0 {
                    candidates.push((j, val));
                }
            }

            candidates.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            candidates.truncate(max_inf);

            let sum: f64 = candidates.iter().map(|c| c.1).sum();
            if sum > 0.0 {
                let mut joints = [0u16; 4];
                let mut w_arr = [0.0f32; 4];
                let inv_sum = 1.0 / sum;
                for (slot, &(j, w)) in candidates.iter().enumerate() {
                    joints[slot] = j as u16;
                    w_arr[slot] = (w * inv_sum) as f32;
                }
                next_weights[vi] = VertexSkin {
                    joints,
                    weights: w_arr,
                };
            } else {
                next_weights[vi] = weights[vi];
            }
        }

        weights.copy_from_slice(&next_weights);
    }
}

struct Grid {
    origin: [f64; 3],
    size: f64,
    dims: [usize; 3],
}

impl Grid {
    #[inline]
    fn index(&self, x: usize, y: usize, z: usize) -> usize {
        (z * self.dims[1] + y) * self.dims[0] + x
    }

    #[inline]
    fn coords(&self, idx: usize) -> (usize, usize, usize) {
        let xy = self.dims[0] * self.dims[1];
        let z = idx / xy;
        let rem = idx % xy;
        let y = rem / self.dims[0];
        let x = rem % self.dims[0];
        (x, y, z)
    }

    #[inline]
    fn voxel_center(&self, x: usize, y: usize, z: usize) -> [f64; 3] {
        [
            self.origin[0] + (x as f64 + 0.5) * self.size,
            self.origin[1] + (y as f64 + 0.5) * self.size,
            self.origin[2] + (z as f64 + 0.5) * self.size,
        ]
    }

    #[inline]
    fn point_to_voxel(&self, p: [f64; 3]) -> (usize, usize, usize) {
        let vx = (((p[0] - self.origin[0]) / self.size).floor() as isize)
            .clamp(0, self.dims[0] as isize - 1) as usize;
        let vy = (((p[1] - self.origin[1]) / self.size).floor() as isize)
            .clamp(0, self.dims[1] as isize - 1) as usize;
        let vz = (((p[2] - self.origin[2]) / self.size).floor() as isize)
            .clamp(0, self.dims[2] as isize - 1) as usize;
        (vx, vy, vz)
    }
}

fn nearest_inside_voxel(grid: &Grid, is_inside: &[bool], pos: [f64; 3]) -> Option<usize> {
    let (vx, vy, vz) = grid.point_to_voxel(pos);
    let own = grid.index(vx, vy, vz);
    if is_inside[own] {
        return Some(own);
    }

    for radius in [1isize, 2isize] {
        let mut best: Option<(f64, usize)> = None;
        for dz in -radius..=radius {
            let nz = vz as isize + dz;
            if nz < 0 || nz >= grid.dims[2] as isize {
                continue;
            }
            for dy in -radius..=radius {
                let ny = vy as isize + dy;
                if ny < 0 || ny >= grid.dims[1] as isize {
                    continue;
                }
                for dx in -radius..=radius {
                    let nx = vx as isize + dx;
                    if nx < 0 || nx >= grid.dims[0] as isize {
                        continue;
                    }
                    let nidx = grid.index(nx as usize, ny as usize, nz as usize);
                    if is_inside[nidx] {
                        let vc = grid.voxel_center(nx as usize, ny as usize, nz as usize);
                        let d2 = dist2(pos, vc);
                        let replace = match best {
                            None => true,
                            Some((bd2, bidx)) => d2 < bd2 || (d2 == bd2 && nidx < bidx),
                        };
                        if replace {
                            best = Some((d2, nidx));
                        }
                    }
                }
            }
        }
        if let Some((_, idx)) = best {
            return Some(idx);
        }
    }

    None
}

fn run_bone_dijkstra(
    grid: &Grid,
    is_inside: &[bool],
    seg: ([f32; 3], [f32; 3]),
    dist: &mut [f32],
) {
    let a = to_f64(seg.0);
    let b = to_f64(seg.1);
    let seg_len = dist3(a, b);
    let step_len = 0.25 * grid.size;
    let samples = (seg_len / step_len).ceil().max(1.0) as usize;
    let max_seed_d2 = (0.75 * grid.size) * (0.75 * grid.size);

    let mut heap = BinaryHeap::new();

    for k in 0..=samples {
        let t = k as f64 / samples as f64;
        let pt = [
            a[0] + t * (b[0] - a[0]),
            a[1] + t * (b[1] - a[1]),
            a[2] + t * (b[2] - a[2]),
        ];
        let (vx, vy, vz) = grid.point_to_voxel(pt);
        for dz in -1isize..=1 {
            let nz = vz as isize + dz;
            if nz < 0 || nz >= grid.dims[2] as isize {
                continue;
            }
            for dy in -1isize..=1 {
                let ny = vy as isize + dy;
                if ny < 0 || ny >= grid.dims[1] as isize {
                    continue;
                }
                for dx in -1isize..=1 {
                    let nx = vx as isize + dx;
                    if nx < 0 || nx >= grid.dims[0] as isize {
                        continue;
                    }
                    let nidx = grid.index(nx as usize, ny as usize, nz as usize);
                    if is_inside[nidx] && dist[nidx] != 0.0 {
                        let vc = grid.voxel_center(nx as usize, ny as usize, nz as usize);
                        if point_to_segment_dist2(vc, a, b) <= max_seed_d2 {
                            dist[nidx] = 0.0;
                            heap.push(HeapNode {
                                cost: 0.0,
                                idx: nidx,
                            });
                        }
                    }
                }
            }
        }
    }

    if heap.is_empty() {
        let mid = [
            0.5 * (a[0] + b[0]),
            0.5 * (a[1] + b[1]),
            0.5 * (a[2] + b[2]),
        ];
        let mut best: Option<(f64, usize)> = None;
        for (idx, &inside) in is_inside.iter().enumerate() {
            if !inside {
                continue;
            }
            let (x, y, z) = grid.coords(idx);
            let vc = grid.voxel_center(x, y, z);
            let d2 = dist2(mid, vc);
            let replace = match best {
                None => true,
                Some((bd2, _)) => d2 < bd2,
            };
            if replace {
                best = Some((d2, idx));
            }
        }
        if let Some((_, idx)) = best {
            dist[idx] = 0.0;
            heap.push(HeapNode { cost: 0.0, idx });
        }
    }

    let step_costs = [
        0.0f32,
        grid.size as f32,
        (std::f64::consts::SQRT_2 * grid.size) as f32,
        (3.0_f64.sqrt() * grid.size) as f32,
    ];

    while let Some(HeapNode { cost, idx }) = heap.pop() {
        if cost > dist[idx] {
            continue;
        }
        let (x, y, z) = grid.coords(idx);
        for dz in -1isize..=1 {
            let nz = z as isize + dz;
            if nz < 0 || nz >= grid.dims[2] as isize {
                continue;
            }
            for dy in -1isize..=1 {
                let ny = y as isize + dy;
                if ny < 0 || ny >= grid.dims[1] as isize {
                    continue;
                }
                for dx in -1isize..=1 {
                    if dx == 0 && dy == 0 && dz == 0 {
                        continue;
                    }
                    let nx = x as isize + dx;
                    if nx < 0 || nx >= grid.dims[0] as isize {
                        continue;
                    }
                    let nidx = grid.index(nx as usize, ny as usize, nz as usize);
                    if !is_inside[nidx] {
                        continue;
                    }
                    let manhattan = (dx.abs() + dy.abs() + dz.abs()) as usize;
                    let next_cost = cost + step_costs[manhattan];
                    if next_cost < dist[nidx] {
                        dist[nidx] = next_cost;
                        heap.push(HeapNode {
                            cost: next_cost,
                            idx: nidx,
                        });
                    }
                }
            }
        }
    }
}

#[inline]
fn to_f64(p: [f32; 3]) -> [f64; 3] {
    [p[0] as f64, p[1] as f64, p[2] as f64]
}

#[inline]
fn dist2(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

#[inline]
fn dist3(a: [f64; 3], b: [f64; 3]) -> f64 {
    dist2(a, b).sqrt()
}

fn point_to_segment_dist2(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ap = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    let ab2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
    if ab2 <= 1e-24 {
        return dist2(p, a);
    }
    let t = ((ap[0] * ab[0] + ap[1] * ab[1] + ap[2] * ab[2]) / ab2).clamp(0.0, 1.0);
    let proj = [a[0] + t * ab[0], a[1] + t * ab[1], a[2] + t * ab[2]];
    dist2(p, proj)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn build_closed_cylinder(
        radius: f32,
        z_min: f32,
        z_max: f32,
        seg_count: usize,
        ring_count: usize,
    ) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
        let mut positions = Vec::new();
        let mut triangles = Vec::new();

        for r in 0..ring_count {
            let t = r as f32 / (ring_count - 1) as f32;
            let z = z_min + t * (z_max - z_min);
            for s in 0..seg_count {
                let angle = 2.0 * std::f32::consts::PI * (s as f32) / (seg_count as f32);
                positions.push([radius * angle.cos(), radius * angle.sin(), z]);
            }
        }

        for r in 0..(ring_count - 1) {
            let row0 = r * seg_count;
            let row1 = (r + 1) * seg_count;
            for s in 0..seg_count {
                let s_next = (s + 1) % seg_count;
                let a = (row0 + s) as u32;
                let b = (row0 + s_next) as u32;
                let c = (row1 + s_next) as u32;
                let d = (row1 + s) as u32;
                triangles.push([a, b, c]);
                triangles.push([a, c, d]);
            }
        }

        // Bottom cap
        let bot_center = positions.len() as u32;
        positions.push([0.0, 0.0, z_min]);
        for s in 0..seg_count {
            let s_next = (s + 1) % seg_count;
            triangles.push([bot_center, s_next as u32, s as u32]);
        }

        // Top cap
        let top_center = positions.len() as u32;
        positions.push([0.0, 0.0, z_max]);
        let top_row = (ring_count - 1) * seg_count;
        for s in 0..seg_count {
            let s_next = (s + 1) % seg_count;
            triangles.push([top_center, (top_row + s) as u32, (top_row + s_next) as u32]);
        }

        (positions, triangles)
    }

    fn append_subdivided_box(
        positions: &mut Vec<[f32; 3]>,
        triangles: &mut Vec<[u32; 3]>,
        min: [f32; 3],
        max: [f32; 3],
        nx: usize,
        ny: usize,
        nz: usize,
    ) {
        let mut add_quad_grid =
            |u_steps: usize, v_steps: usize, eval: &dyn Fn(f32, f32) -> [f32; 3]| {
                let base = positions.len() as u32;
                for iv in 0..=v_steps {
                    let v = iv as f32 / v_steps as f32;
                    for iu in 0..=u_steps {
                        let u = iu as f32 / u_steps as f32;
                        positions.push(eval(u, v));
                    }
                }
                let stride = (u_steps + 1) as u32;
                for iv in 0..v_steps as u32 {
                    for iu in 0..u_steps as u32 {
                        let a = base + iv * stride + iu;
                        let b = a + 1;
                        let c = a + stride + 1;
                        let d = a + stride;
                        triangles.push([a, b, c]);
                        triangles.push([a, c, d]);
                    }
                }
            };

        let lerp = |a: f32, b: f32, t: f32| a + t * (b - a);
        // -X, +X
        add_quad_grid(ny, nz, &|u, v| {
            [min[0], lerp(max[1], min[1], u), lerp(min[2], max[2], v)]
        });
        add_quad_grid(ny, nz, &|u, v| {
            [max[0], lerp(min[1], max[1], u), lerp(min[2], max[2], v)]
        });
        // -Y, +Y
        add_quad_grid(nx, nz, &|u, v| {
            [lerp(min[0], max[0], u), min[1], lerp(min[2], max[2], v)]
        });
        add_quad_grid(nx, nz, &|u, v| {
            [lerp(max[0], min[0], u), max[1], lerp(min[2], max[2], v)]
        });
        // -Z, +Z
        add_quad_grid(nx, ny, &|u, v| {
            [lerp(min[0], max[0], u), lerp(max[1], min[1], v), min[2]]
        });
        add_quad_grid(nx, ny, &|u, v| {
            [lerp(min[0], max[0], u), lerp(min[1], max[1], v), max[2]]
        });
    }

    fn bone_weight(skin: &VertexSkin, bone_idx: u16) -> f32 {
        let mut total = 0.0f32;
        for i in 0..4 {
            if skin.joints[i] == bone_idx {
                total += skin.weights[i];
            }
        }
        total
    }

    #[test]
    fn cylinder_two_bones_split_cleanly() {
        let (positions, triangles) = build_closed_cylinder(0.2, 0.0, 2.0, 24, 20);
        let segments = [
            ([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            ([0.0, 0.0, 1.0], [0.0, 0.0, 2.0]),
        ];

        let t0 = Instant::now();
        let skins = geodesic_voxel_weights(&positions, &triangles, &segments, 48, 0.5, 4)
            .expect("cylinder geodesic weights should succeed");
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        eprintln!("cylinder_two_bones_split_cleanly: {elapsed_ms:.2} ms");

        assert_eq!(skins.len(), positions.len());
        for (i, (&pos, skin)) in positions.iter().zip(skins.iter()).enumerate() {
            let sum: f32 = skin.weights.iter().sum();
            assert!(
                (sum - 1.0).abs() <= 1e-5,
                "vertex {i} weight sum {sum} not within 1e-5 of 1.0"
            );
            if pos[2] < 0.4 {
                let wa = bone_weight(skin, 0);
                assert!(wa > 0.9, "vertex {i} at z={} had wa={wa}", pos[2]);
            }
            if pos[2] > 1.6 {
                let wb = bone_weight(skin, 1);
                assert!(wb > 0.9, "vertex {i} at z={} had wb={wb}", pos[2]);
            }
        }
    }

    #[test]
    fn u_shape_no_leak_across_gap() {
        let mut positions = Vec::new();
        let mut triangles = Vec::new();
        // Left leg: x in [-0.65, -0.35], y in [-0.15, 0.15], z in [0.0, 2.0]
        append_subdivided_box(
            &mut positions,
            &mut triangles,
            [-0.65, -0.15, 0.0],
            [-0.35, 0.15, 2.0],
            2,
            2,
            10,
        );
        // Right leg: x in [0.35, 0.65], y in [-0.15, 0.15], z in [0.0, 2.0]
        append_subdivided_box(
            &mut positions,
            &mut triangles,
            [0.35, -0.15, 0.0],
            [0.65, 0.15, 2.0],
            2,
            2,
            10,
        );
        // Top bridge: x in [-0.65, 0.65], y in [-0.15, 0.15], z in [2.0, 2.3]
        append_subdivided_box(
            &mut positions,
            &mut triangles,
            [-0.65, -0.15, 2.0],
            [0.65, 0.15, 2.3],
            8,
            2,
            2,
        );

        let segments = [
            ([-0.5, 0.0, 0.1], [-0.5, 0.0, 1.9]),
            ([0.5, 0.0, 0.1], [0.5, 0.0, 1.9]),
        ];

        let skins = geodesic_voxel_weights(&positions, &triangles, &segments, 64, 0.5, 4)
            .expect("u_shape geodesic weights should succeed");

        let mut checked = 0usize;
        for (i, (&pos, skin)) in positions.iter().zip(skins.iter()).enumerate() {
            if (pos[0] - (-0.35)).abs() < 1e-4 && pos[2] < 1.0 {
                let w_left = bone_weight(skin, 0);
                assert!(
                    w_left > 0.9,
                    "inner face vertex {i} at {:?} leaked: w_left={w_left}, skin={skin:?}",
                    pos
                );
                checked += 1;
            }
        }
        assert!(checked > 0, "expected inner face vertices to be tested");
    }

    #[test]
    fn smooth_weights_keeps_normalized() {
        let (positions, triangles) = build_closed_cylinder(0.2, 0.0, 2.0, 24, 20);
        let segments = [
            ([0.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            ([0.0, 0.0, 1.0], [0.0, 0.0, 2.0]),
        ];
        let mut skins =
            geodesic_voxel_weights(&positions, &triangles, &segments, 32, 0.5, 4).unwrap();

        let max_inf = 2;
        smooth_weights(&mut skins, 2, &triangles, 2, 0.4, max_inf);

        for (i, skin) in skins.iter().enumerate() {
            let sum: f32 = skin.weights.iter().sum();
            assert!(
                (sum - 1.0).abs() <= 1e-5,
                "smoothed vertex {i} sum {sum} not within 1e-5 of 1.0"
            );
            let nonzero = skin.weights.iter().filter(|&&w| w > 0.0).count();
            assert!(
                nonzero <= max_inf,
                "smoothed vertex {i} has {nonzero} non-zero weights (> {max_inf})"
            );
        }
    }

    #[test]
    fn rejects_bad_params() {
        let pos = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let tris = [[0, 1, 2]];
        let segs = [([0.0, 0.0, 0.0], [1.0, 0.0, 0.0])];

        assert!(geodesic_voxel_weights(&pos, &tris, &segs, 8, 0.5, 4).is_err());
        assert!(geodesic_voxel_weights(&pos, &tris, &segs, 48, 2.0, 4).is_err());
    }

    #[test]
    fn res_256_cube_downscales_instead_of_failing() {
        let positions = [
            [-0.5, -0.5, -0.5],
            [0.5, -0.5, -0.5],
            [0.5, 0.5, -0.5],
            [-0.5, 0.5, -0.5],
            [-0.5, -0.5, 0.5],
            [0.5, -0.5, 0.5],
            [0.5, 0.5, 0.5],
            [-0.5, 0.5, 0.5],
        ];
        let triangles = [
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [2, 3, 7],
            [2, 7, 6],
            [0, 4, 7],
            [0, 7, 3],
            [1, 2, 6],
            [1, 6, 5],
        ];
        let segments = [
            ([0.0, 0.0, -0.4], [0.0, 0.0, 0.0]),
            ([0.0, 0.0, 0.0], [0.0, 0.0, 0.4]),
        ];
        let skins = geodesic_voxel_weights(&positions, &triangles, &segments, 256, 0.5, 4)
            .expect("res=256 unit cube should downscale instead of failing");
        assert_eq!(skins.len(), positions.len());
        for (i, skin) in skins.iter().enumerate() {
            let sum: f32 = skin.weights.iter().sum();
            assert!(
                (sum - 1.0).abs() <= 1e-5,
                "vertex {i} weight sum {sum} not within 1e-5 of 1.0"
            );
        }
    }
}
