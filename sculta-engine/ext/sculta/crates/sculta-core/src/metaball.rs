//! Smooth-union SDF metaballs meshed via Surface Nets.

use crate::invariants::MeshInvariants;
use crate::math::Vec3;
use crate::mesh::PolyMesh;
use smallvec::smallvec;

const MAX_BALLS: usize = 256;
const MAX_AXIS_SAMPLES: usize = 400;
const MAX_TOTAL_CORNERS: usize = 16_000_000;
const MAX_THREADS: usize = 8;

/// Polynomial smooth minimum of `a` and `b` with smoothing radius `k`.
#[inline]
fn smin(a: f64, b: f64, k: f64) -> f64 {
    if k <= 0.0 {
        a.min(b)
    } else {
        let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
        b + (a - b) * h - k * h * (1.0 - h)
    }
}

/// Evaluate the smooth-union SDF of `balls` at point `p`.
#[inline]
fn eval_sdf(p: Vec3, balls: &[([f64; 3], f64)], smooth: f64) -> f64 {
    let (c0, r0) = balls[0];
    let mut d = (p - Vec3::new(c0[0], c0[1], c0[2])).len() - r0;
    for &(c, r) in &balls[1..] {
        let di = (p - Vec3::new(c[0], c[1], c[2])).len() - r;
        d = smin(d, di, smooth);
    }
    d
}

/// Generate a watertight, manifold mesh from smooth-unioned spheres via Surface Nets.
///
/// Each entry in `balls` is `(center, radius)` in metres (Z-up).
/// `voxel` sets the grid cell size, and `smooth` sets the polynomial smooth-min radius (`>= 0`).
pub fn make_metaball(
    balls: &[([f64; 3], f64)],
    voxel: f64,
    smooth: f64,
    op_id: u32,
) -> Result<PolyMesh, String> {
    if balls.is_empty() || balls.len() > MAX_BALLS {
        return Err(format!(
            "metaball: expected 1..={MAX_BALLS} balls, got {}",
            balls.len()
        ));
    }
    if !voxel.is_finite() || voxel <= 0.0 {
        return Err(format!(
            "metaball: voxel must be finite and > 0 (got {voxel})"
        ));
    }
    if !smooth.is_finite() || smooth < 0.0 {
        return Err(format!(
            "metaball: smooth must be finite and >= 0 (got {smooth})"
        ));
    }

    let mut min_pt = [f64::INFINITY; 3];
    let mut max_pt = [f64::NEG_INFINITY; 3];
    for (i, &(c, r)) in balls.iter().enumerate() {
        if !c[0].is_finite() || !c[1].is_finite() || !c[2].is_finite() {
            return Err(format!("metaball: ball {i} has non-finite centre"));
        }
        if !r.is_finite() || r <= 0.0 {
            return Err(format!(
                "metaball: ball {i} radius must be finite and > 0 (got {r})"
            ));
        }
        for axis in 0..3 {
            min_pt[axis] = min_pt[axis].min(c[axis] - r);
            max_pt[axis] = max_pt[axis].max(c[axis] + r);
        }
    }

    let pad = smooth + 2.0 * voxel;
    let origin = Vec3::new(min_pt[0] - pad, min_pt[1] - pad, min_pt[2] - pad);
    let extent = [
        (max_pt[0] + pad) - origin.x,
        (max_pt[1] + pad) - origin.y,
        (max_pt[2] + pad) - origin.z,
    ];

    let nx_f = (extent[0] / voxel).ceil() + 1.0;
    let ny_f = (extent[1] / voxel).ceil() + 1.0;
    let nz_f = (extent[2] / voxel).ceil() + 1.0;
    let nx_u64 = if nx_f.is_finite() { nx_f as u64 } else { u64::MAX };
    let ny_u64 = if ny_f.is_finite() { ny_f as u64 } else { u64::MAX };
    let nz_u64 = if nz_f.is_finite() { nz_f as u64 } else { u64::MAX };

    let total_u128 = (nx_u64 as u128)
        .saturating_mul(ny_u64 as u128)
        .saturating_mul(nz_u64 as u128);
    if nx_u64 > MAX_AXIS_SAMPLES as u64
        || ny_u64 > MAX_AXIS_SAMPLES as u64
        || nz_u64 > MAX_AXIS_SAMPLES as u64
        || total_u128 > MAX_TOTAL_CORNERS as u128
    {
        let max_extent = extent[0].max(extent[1]).max(extent[2]);
        let suggest_axis = max_extent / ((MAX_AXIS_SAMPLES - 1) as f64);
        let vol = extent[0].max(voxel) * extent[1].max(voxel) * extent[2].max(voxel);
        let suggest_vol = (vol / (MAX_TOTAL_CORNERS as f64)).cbrt();
        let suggest = suggest_axis.max(suggest_vol);
        return Err(format!(
            "metaball: grid {nx_u64}x{ny_u64}x{nz_u64} too fine — raise voxel to at least {suggest:.4}"
        ));
    }

    let nx = nx_u64 as usize;
    let ny = ny_u64 as usize;
    let nz = nz_u64 as usize;

    // Sample SDF at all grid corners, parallelised over z-slices.
    let slice_len = nx * ny;
    let mut field = vec![0.0_f64; slice_len * nz];
    let n_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, MAX_THREADS)
        .min(nz);
    let slices_per_chunk = nz.div_ceil(n_threads);

    std::thread::scope(|scope| {
        for (chunk_idx, chunk) in field.chunks_mut(slices_per_chunk * slice_len).enumerate() {
            let z_start = chunk_idx * slices_per_chunk;
            scope.spawn(move || {
                for (local_z, slice) in chunk.chunks_exact_mut(slice_len).enumerate() {
                    let z = z_start + local_z;
                    let pz = origin.z + (z as f64) * voxel;
                    for y in 0..ny {
                        let py = origin.y + (y as f64) * voxel;
                        let row = &mut slice[y * nx..(y + 1) * nx];
                        for (x, slot) in row.iter_mut().enumerate() {
                            let px = origin.x + (x as f64) * voxel;
                            *slot = eval_sdf(Vec3::new(px, py, pz), balls, smooth);
                        }
                    }
                }
            });
        }
    });

    let idx3 = |x: usize, y: usize, z: usize| -> usize { (z * ny + y) * nx + x };

    let mut inside: Vec<bool> = field.iter().map(|&v| v < 0.0).collect();

    // Eliminate non-manifold 2x2 edge-pinch checkerboards and 2x2x2 vertex-pinches
    // using the same Q_3 6-connectivity repair as `remesh_voxel`.
    const fn is_connected_q3(sub: u8) -> bool {
        if sub == 0 {
            return true;
        }
        let start = sub.trailing_zeros() as u8;
        let mut vis = 1u8 << start;
        let mut frontier = vis;
        while frontier != 0 {
            let mut next = 0u8;
            let mut f = frontier;
            while f != 0 {
                let c = f.trailing_zeros() as u8;
                f &= f - 1;
                next |= (1u8 << (c ^ 1)) | (1u8 << (c ^ 2)) | (1u8 << (c ^ 4));
            }
            frontier = next & sub & !vis;
            vis |= frontier;
        }
        vis == sub
    }
    const MANIFOLD_MASK: [bool; 256] = {
        let mut tbl = [false; 256];
        let mut m = 0usize;
        while m < 256 {
            let b = m as u8;
            tbl[m] = b == 0 || b == 255 || (is_connected_q3(b) && is_connected_q3(!b));
            m += 1;
        }
        tbl
    };

    let max_passes = (nx + ny + nz).max(64);
    for _pass in 0..max_passes {
        let mut changed = false;
        for z in 0..(nz - 1) {
            let z0_in = z >= 1 && z <= nz - 2;
            let z1_in = z < nz - 2;
            for y in 0..(ny - 1) {
                let y0_in = y >= 1 && y <= ny - 2;
                let y1_in = y < ny - 2;
                for x in 0..(nx - 1) {
                    let mut mask = 0u8;
                    if inside[idx3(x, y, z)] { mask |= 1; }
                    if inside[idx3(x + 1, y, z)] { mask |= 2; }
                    if inside[idx3(x, y + 1, z)] { mask |= 4; }
                    if inside[idx3(x + 1, y + 1, z)] { mask |= 8; }
                    if inside[idx3(x, y, z + 1)] { mask |= 16; }
                    if inside[idx3(x + 1, y, z + 1)] { mask |= 32; }
                    if inside[idx3(x, y + 1, z + 1)] { mask |= 64; }
                    if inside[idx3(x + 1, y + 1, z + 1)] { mask |= 128; }
                    if MANIFOLD_MASK[mask as usize] {
                        continue;
                    }
                    let x0_in = x >= 1 && x <= nx - 2;
                    let x1_in = x < nx - 2;
                    let mut interior = 0u8;
                    if x0_in && y0_in && z0_in { interior |= 1; }
                    if x1_in && y0_in && z0_in { interior |= 2; }
                    if x0_in && y1_in && z0_in { interior |= 4; }
                    if x1_in && y1_in && z0_in { interior |= 8; }
                    if x0_in && y0_in && z1_in { interior |= 16; }
                    if x1_in && y0_in && z1_in { interior |= 32; }
                    if x0_in && y1_in && z1_in { interior |= 64; }
                    if x1_in && y1_in && z1_in { interior |= 128; }
                    let avail = interior & !mask;
                    let mut best_add = avail;
                    let mut best_cnt = avail.count_ones() + 1;
                    let mut sub = avail;
                    while sub != 0 {
                        let cnt = sub.count_ones();
                        if cnt <= best_cnt
                            && MANIFOLD_MASK[(mask | sub) as usize]
                            && (cnt < best_cnt || sub < best_add)
                        {
                            best_cnt = cnt;
                            best_add = sub;
                        }
                        sub = (sub - 1) & avail;
                    }
                    if best_add != 0 {
                        if best_add & 1 != 0 { inside[idx3(x, y, z)] = true; }
                        if best_add & 2 != 0 { inside[idx3(x + 1, y, z)] = true; }
                        if best_add & 4 != 0 { inside[idx3(x, y + 1, z)] = true; }
                        if best_add & 8 != 0 { inside[idx3(x + 1, y + 1, z)] = true; }
                        if best_add & 16 != 0 { inside[idx3(x, y, z + 1)] = true; }
                        if best_add & 32 != 0 { inside[idx3(x + 1, y, z + 1)] = true; }
                        if best_add & 64 != 0 { inside[idx3(x, y + 1, z + 1)] = true; }
                        if best_add & 128 != 0 { inside[idx3(x + 1, y + 1, z + 1)] = true; }
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }

    let mut mesh = PolyMesh::new();
    let mut cell_vert = vec![u32::MAX; nx * ny * nz];

    const CUBE_EDGES: [(usize, usize); 12] = [
        (0, 1), (2, 3), (4, 5), (6, 7),
        (0, 2), (1, 3), (4, 6), (5, 7),
        (0, 4), (1, 5), (2, 6), (3, 7),
    ];

    let eps = voxel * 0.5;
    let inv_two_eps = 1.0 / voxel;

    for z in 0..(nz - 1) {
        let pz0 = origin.z + (z as f64) * voxel;
        for y in 0..(ny - 1) {
            let py0 = origin.y + (y as f64) * voxel;
            for x in 0..(nx - 1) {
                let c_in = [
                    inside[idx3(x, y, z)],
                    inside[idx3(x + 1, y, z)],
                    inside[idx3(x, y + 1, z)],
                    inside[idx3(x + 1, y + 1, z)],
                    inside[idx3(x, y, z + 1)],
                    inside[idx3(x + 1, y, z + 1)],
                    inside[idx3(x, y + 1, z + 1)],
                    inside[idx3(x + 1, y + 1, z + 1)],
                ];
                let mut mask = 0u8;
                for (ci, &is_in) in c_in.iter().enumerate() {
                    if is_in {
                        mask |= 1 << ci;
                    }
                }
                if mask == 0 || mask == 255 {
                    continue;
                }

                let f = [
                    field[idx3(x, y, z)],
                    field[idx3(x + 1, y, z)],
                    field[idx3(x, y + 1, z)],
                    field[idx3(x + 1, y + 1, z)],
                    field[idx3(x, y, z + 1)],
                    field[idx3(x + 1, y, z + 1)],
                    field[idx3(x, y + 1, z + 1)],
                    field[idx3(x + 1, y + 1, z + 1)],
                ];

                let px0 = origin.x + (x as f64) * voxel;
                let corners = [
                    Vec3::new(px0, py0, pz0),
                    Vec3::new(px0 + voxel, py0, pz0),
                    Vec3::new(px0, py0 + voxel, pz0),
                    Vec3::new(px0 + voxel, py0 + voxel, pz0),
                    Vec3::new(px0, py0, pz0 + voxel),
                    Vec3::new(px0 + voxel, py0, pz0 + voxel),
                    Vec3::new(px0, py0 + voxel, pz0 + voxel),
                    Vec3::new(px0 + voxel, py0 + voxel, pz0 + voxel),
                ];

                let mut sum = Vec3::ZERO;
                let mut cnt = 0usize;
                for &(a, b) in &CUBE_EDGES {
                    if ((mask >> a) & 1) != ((mask >> b) & 1) {
                        let fa = f[a];
                        let fb = f[b];
                        let t = if (fa < 0.0) != (fb < 0.0) && (fa - fb).abs() > 1e-12 {
                            (fa / (fa - fb)).clamp(0.0, 1.0)
                        } else {
                            0.5
                        };
                        sum += corners[a] + (corners[b] - corners[a]) * t;
                        cnt += 1;
                    }
                }

                if cnt > 0 {
                    let mut p = sum / (cnt as f64);
                    // Project once along numerical gradient to sharpen the surface.
                    let gx = (eval_sdf(Vec3::new(p.x + eps, p.y, p.z), balls, smooth)
                        - eval_sdf(Vec3::new(p.x - eps, p.y, p.z), balls, smooth))
                        * inv_two_eps;
                    let gy = (eval_sdf(Vec3::new(p.x, p.y + eps, p.z), balls, smooth)
                        - eval_sdf(Vec3::new(p.x, p.y - eps, p.z), balls, smooth))
                        * inv_two_eps;
                    let gz = (eval_sdf(Vec3::new(p.x, p.y, p.z + eps), balls, smooth)
                        - eval_sdf(Vec3::new(p.x, p.y, p.z - eps), balls, smooth))
                        * inv_two_eps;
                    let grad = Vec3::new(gx, gy, gz);
                    let grad_sq = grad.len_sq();
                    if grad_sq > 1e-18 {
                        let fp = eval_sdf(p, balls, smooth);
                        p = p - grad * (fp / grad_sq);
                    }

                    let vi = mesh.add_vert(p);
                    cell_vert[idx3(x, y, z)] = vi as u32;
                }
            }
        }
    }

    for z in 1..(nz - 1) {
        for y in 1..(ny - 1) {
            for x in 1..(nx - 1) {
                let in0 = inside[idx3(x, y, z)];

                if x + 1 < nx && in0 != inside[idx3(x + 1, y, z)] {
                    let v00 = cell_vert[idx3(x, y - 1, z - 1)];
                    let v10 = cell_vert[idx3(x, y, z - 1)];
                    let v11 = cell_vert[idx3(x, y, z)];
                    let v01 = cell_vert[idx3(x, y - 1, z)];
                    if v00 != u32::MAX && v10 != u32::MAX && v11 != u32::MAX && v01 != u32::MAX {
                        let q = if in0 {
                            smallvec![v00 as usize, v10 as usize, v11 as usize, v01 as usize]
                        } else {
                            smallvec![v00 as usize, v01 as usize, v11 as usize, v10 as usize]
                        };
                        mesh.add_face(q, op_id, None);
                    }
                }

                if y + 1 < ny && in0 != inside[idx3(x, y + 1, z)] {
                    let v00 = cell_vert[idx3(x - 1, y, z - 1)];
                    let v01 = cell_vert[idx3(x - 1, y, z)];
                    let v11 = cell_vert[idx3(x, y, z)];
                    let v10 = cell_vert[idx3(x, y, z - 1)];
                    if v00 != u32::MAX && v10 != u32::MAX && v11 != u32::MAX && v01 != u32::MAX {
                        let q = if in0 {
                            smallvec![v00 as usize, v01 as usize, v11 as usize, v10 as usize]
                        } else {
                            smallvec![v00 as usize, v10 as usize, v11 as usize, v01 as usize]
                        };
                        mesh.add_face(q, op_id, None);
                    }
                }

                if z + 1 < nz && in0 != inside[idx3(x, y, z + 1)] {
                    let v00 = cell_vert[idx3(x - 1, y - 1, z)];
                    let v10 = cell_vert[idx3(x, y - 1, z)];
                    let v11 = cell_vert[idx3(x, y, z)];
                    let v01 = cell_vert[idx3(x - 1, y, z)];
                    if v00 != u32::MAX && v10 != u32::MAX && v11 != u32::MAX && v01 != u32::MAX {
                        let q = if in0 {
                            smallvec![v00 as usize, v10 as usize, v11 as usize, v01 as usize]
                        } else {
                            smallvec![v00 as usize, v01 as usize, v11 as usize, v10 as usize]
                        };
                        mesh.add_face(q, op_id, None);
                    }
                }
            }
        }
    }

    let inv = MeshInvariants::compute(&mesh);
    if mesh.faces.is_empty() || !inv.watertight || inv.non_manifold_edges > 0 {
        return Err(format!(
            "metaball: surface is not manifold at voxel={voxel}; try a slightly different voxel size"
        ));
    }

    Ok(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;
    use std::time::Instant;

    #[test]
    fn metaball_single_sphere() {
        let mesh = make_metaball(&[([0.0, 0.0, 0.0], 1.0)], 0.05, 0.0, 1)
            .expect("single sphere metaball should succeed");
        let inv = MeshInvariants::compute(&mesh);
        println!(
            "metaball test(a): verts={} faces={} vol={:.6}",
            inv.verts, inv.faces, inv.volume
        );
        assert!(inv.watertight, "expected watertight mesh");
        assert_eq!(inv.non_manifold_edges, 0, "expected 0 non-manifold edges");
        assert_eq!(inv.genus, 0, "expected genus 0");
        let exact_vol = (4.0 / 3.0) * PI;
        let rel_err = (inv.volume - exact_vol).abs() / exact_vol;
        assert!(
            rel_err < 0.03,
            "volume relative error too high: {rel_err} (got {}, expected {exact_vol})",
            inv.volume
        );
    }

    #[test]
    fn metaball_two_balls_smooth_blend() {
        let balls = [([-0.5, 0.0, 0.0], 0.6), ([0.5, 0.0, 0.0], 0.6)];
        let smooth_mesh = make_metaball(&balls, 0.035, 0.3, 1)
            .expect("smooth metaball pair should succeed");
        let sharp_mesh = make_metaball(&balls, 0.035, 0.0, 2)
            .expect("sharp metaball pair should succeed");

        let inv_smooth = MeshInvariants::compute(&smooth_mesh);
        let inv_sharp = MeshInvariants::compute(&sharp_mesh);

        assert!(inv_smooth.watertight);
        assert_eq!(inv_smooth.non_manifold_edges, 0);
        assert_eq!(inv_smooth.genus, 0);
        assert_eq!(inv_smooth.components, 1);
        assert!(
            inv_smooth.volume > inv_sharp.volume,
            "smooth volume {} should exceed sharp volume {}",
            inv_smooth.volume,
            inv_sharp.volume
        );
    }

    #[test]
    fn metaball_two_disjoint_shells() {
        let balls = [([-2.5, 0.0, 0.0], 0.5), ([2.5, 0.0, 0.0], 0.5)];
        let mesh = make_metaball(&balls, 0.05, 0.1, 1)
            .expect("disjoint metaballs should succeed");
        let inv = MeshInvariants::compute(&mesh);
        assert!(inv.watertight);
        assert_eq!(inv.non_manifold_edges, 0);
        assert_eq!(inv.components, 2);
    }

    #[test]
    fn metaball_bad_params_return_err() {
        assert!(make_metaball(&[], 0.1, 0.0, 1).is_err());
        assert!(make_metaball(&[([0.0, 0.0, 0.0], 0.0)], 0.1, 0.0, 1).is_err());
        assert!(make_metaball(&[([0.0, 0.0, 0.0], 1.0)], 0.0, 0.0, 1).is_err());
        assert!(make_metaball(&[([0.0, 0.0, 0.0], 1.0)], 0.001, 0.0, 1).is_err());
    }

    #[test]
    fn metaball_timing_four_balls() {
        let balls = [
            ([-0.4, -0.4, 0.0], 0.5),
            ([0.4, -0.4, 0.0], 0.5),
            ([0.0, 0.4, 0.0], 0.5),
            ([0.0, 0.0, 0.4], 0.5),
        ];
        let t0 = Instant::now();
        let mesh = make_metaball(&balls, 0.02, 0.2, 1).expect("4-ball timing run should succeed");
        let elapsed = t0.elapsed();
        println!(
            "metaball timing (4 balls, voxel=0.02): {:.3?} (verts={}, faces={})",
            elapsed,
            mesh.verts.len(),
            mesh.faces.len()
        );
    }
}
