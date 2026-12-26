//! 700k-capable arbitrary-mesh scatter engine matching `blender-forest`'s 13 GN scatter layers.
//!
//! Pure Rust, zero dependencies, deterministic. Z is up.

use std::collections::HashMap;
use std::f32::consts::TAU;

/// Compact 48-byte instance record (700k instances ~ 33.6 MB RAM).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScatterInstance {
    pub pos: [f32; 3],
    pub rot_quat: [f32; 4],
    pub scale: [f32; 3],
    pub proto_idx: u16,
    pub lod: u8,
    pub seed: u32,
}

/// Configuration for [`scatter_on_mesh`].
#[derive(Debug, Clone, PartialEq)]
pub struct MeshScatterCfg {
    pub density_per_m2: f32,
    /// Minimum 2D spacing in metres. Values `<= 0.0` skip spatial Poisson rejection
    /// (for ultra-dense layers such as leaves at `36/m^2`).
    pub min_dist: f32,
    /// Number of prototype variants (clamped `>= 1`).
    pub proto_count: u16,
    /// `0.0` = world `+Z` up, `1.0` = surface normal.
    pub normal_up_blend: f32,
    /// Random tilt around horizontal axes in `[-tilt_deg, tilt_deg]`.
    pub tilt_deg: f32,
    pub scale_min: f32,
    pub scale_max: f32,
    pub z_offset: f32,
    pub seed: u32,
    pub max_instances: usize,
    /// Optional XY polyline for gravel path clearing.
    pub path_clear_pts: Vec<[f32; 2]>,
    /// Distance in metres cleared around `path_clear_pts`.
    pub path_clear_radius: f32,
    /// Frequency scale for 2D fBM clustering mask (`<= 0.0` disables masking).
    pub fbm_scale: f32,
    /// Reject candidate points where 2D fBM `< fbm_threshold`.
    pub fbm_threshold: f32,
    pub lod_cam_pos: Option<[f32; 3]>,
    /// Distance threshold for LOD swap (`lod = 1` when distance `> lod_swap_dist`, else `0`).
    pub lod_swap_dist: f32,
}

impl Default for MeshScatterCfg {
    fn default() -> Self {
        Self {
            density_per_m2: 1.0,
            min_dist: 0.0,
            proto_count: 1,
            normal_up_blend: 0.0,
            tilt_deg: 0.0,
            scale_min: 1.0,
            scale_max: 1.0,
            z_offset: 0.0,
            seed: 1,
            max_instances: 750_000,
            path_clear_pts: Vec::new(),
            path_clear_radius: 0.0,
            fbm_scale: 0.0,
            fbm_threshold: 0.0,
            lod_cam_pos: None,
            lod_swap_dist: 30.0,
        }
    }
}

/// Fast deterministic SplitMix64 RNG.
struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    fn new(seed: u32) -> Self {
        Self {
            state: (seed as u64).wrapping_add(0x9E37_79B9_7F4A_7C15),
        }
    }

    #[inline]
    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[inline]
    fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }

    /// Uniform in `[0, 1)`.
    #[inline]
    fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) * (1.0 / 16_777_216.0)
    }

    /// Uniform `f64` in `[0, 1)`.
    #[inline]
    fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / 9_007_199_254_740_992.0)
    }
}

#[derive(Clone, Copy)]
struct TriData {
    a: [f32; 3],
    b: [f32; 3],
    c: [f32; 3],
    normal: [f32; 3],
}

#[inline]
fn dist_sq_to_segment_2d(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let abx = b[0] - a[0];
    let aby = b[1] - a[1];
    let apx = p[0] - a[0];
    let apy = p[1] - a[1];
    let len_sq = abx * abx + aby * aby;
    if len_sq <= 1e-12 {
        return apx * apx + apy * apy;
    }
    let t = ((apx * abx + apy * aby) / len_sq).clamp(0.0, 1.0);
    let cx = a[0] + t * abx - p[0];
    let cy = a[1] + t * aby - p[1];
    cx * cx + cy * cy
}

fn is_cleared_by_path(xy: [f32; 2], pts: &[[f32; 2]], radius_sq: f32) -> bool {
    if pts.len() == 1 {
        let dx = xy[0] - pts[0][0];
        let dy = xy[1] - pts[0][1];
        return dx * dx + dy * dy < radius_sq;
    }
    for seg in pts.windows(2) {
        if dist_sq_to_segment_2d(xy, seg[0], seg[1]) < radius_sq {
            return true;
        }
    }
    false
}

#[inline]
fn hash_2d(ix: i32, iy: i32, seed: u32) -> f32 {
    let mut h = (ix as u32).wrapping_mul(0x27D4_EB2D);
    h ^= (iy as u32).wrapping_mul(0x1656_67B1);
    h ^= seed.wrapping_mul(0x9E37_79B9);
    h = (h ^ (h >> 15)).wrapping_mul(0x85EB_CA6B);
    h = (h ^ (h >> 13)).wrapping_mul(0xC2B2_AE35);
    h ^= h >> 16;
    (h >> 8) as f32 * (1.0 / 16_777_216.0)
}

fn value_noise_2d(x: f32, y: f32, seed: u32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);

    let v00 = hash_2d(ix, iy, seed);
    let v10 = hash_2d(ix + 1, iy, seed);
    let v01 = hash_2d(ix, iy + 1, seed);
    let v11 = hash_2d(ix + 1, iy + 1, seed);

    let nx0 = v00 + (v10 - v00) * ux;
    let nx1 = v01 + (v11 - v01) * ux;
    nx0 + (nx1 - nx0) * uy
}

/// 4-octave 2D fBM in `[0, 1]`.
fn fbm_2d(x: f32, y: f32, seed: u32) -> f32 {
    let mut sum = 0.0_f32;
    let mut amp = 0.5_f32;
    let mut freq = 1.0_f32;
    let mut norm = 0.0_f32;
    for oct in 0..4u32 {
        sum += amp * value_noise_2d(x * freq, y * freq, seed.wrapping_add(oct * 1013));
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    sum / norm
}

#[inline]
fn quat_mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

#[inline]
fn quat_normalize(q: [f32; 4]) -> [f32; 4] {
    let len_sq = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3];
    if len_sq <= 1e-12 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let inv = 1.0 / len_sq.sqrt();
    [q[0] * inv, q[1] * inv, q[2] * inv, q[3] * inv]
}

/// Shortest-arc unit quaternion rotating world `+Z` (`[0, 0, 1]`) onto unit `up`.
#[inline]
fn quat_from_z_to_up(up: [f32; 3]) -> [f32; 4] {
    let dot = up[2];
    if dot > 0.999_999 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    if dot < -0.999_999 {
        return [1.0, 0.0, 0.0, 0.0];
    }
    quat_normalize([-up[1], up[0], 0.0, 1.0 + dot])
}

/// Scatter instances deterministically across an arbitrary triangle mesh.
pub fn scatter_on_mesh(
    positions: &[[f32; 3]],
    indices: &[u32],
    cfg: &MeshScatterCfg,
) -> Vec<ScatterInstance> {
    if positions.is_empty()
        || indices.len() < 3
        || !cfg.density_per_m2.is_finite()
        || cfg.density_per_m2 <= 0.0
        || cfg.max_instances == 0
    {
        return Vec::new();
    }

    let mut tris = Vec::with_capacity(indices.len() / 3);
    let mut cdf = Vec::with_capacity(indices.len() / 3);
    let mut total_area = 0.0_f64;

    for tri in indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= positions.len() || i1 >= positions.len() || i2 >= positions.len() {
            continue;
        }
        let a = positions[i0];
        let b = positions[i1];
        let c = positions[i2];

        let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let cross = [
            ab[1] * ac[2] - ab[2] * ac[1],
            ab[2] * ac[0] - ab[0] * ac[2],
            ab[0] * ac[1] - ab[1] * ac[0],
        ];
        let area2 = (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
        if !area2.is_finite() || area2 <= 1e-12 {
            continue;
        }

        let inv_area2 = 1.0 / area2;
        let normal = [
            cross[0] * inv_area2,
            cross[1] * inv_area2,
            cross[2] * inv_area2,
        ];
        total_area += 0.5 * area2 as f64;
        tris.push(TriData { a, b, c, normal });
        cdf.push(total_area);
    }

    if tris.is_empty() || total_area <= 0.0 {
        return Vec::new();
    }

    let target_count =
        ((total_area * cfg.density_per_m2 as f64).round() as usize).min(cfg.max_instances);
    if target_count == 0 {
        return Vec::new();
    }

    let use_path_clear = !cfg.path_clear_pts.is_empty() && cfg.path_clear_radius > 0.0;
    let path_radius_sq = cfg.path_clear_radius * cfg.path_clear_radius;
    let use_fbm = cfg.fbm_scale > 0.0;
    let use_min_dist = cfg.min_dist.is_finite() && cfg.min_dist > 0.0;
    let min_dist_sq = cfg.min_dist * cfg.min_dist;

    let blend = cfg.normal_up_blend.clamp(0.0, 1.0);
    let tilt_rad = cfg.tilt_deg.to_radians();
    let s_min = cfg.scale_min.min(cfg.scale_max);
    let s_max = cfg.scale_min.max(cfg.scale_max);
    let s_span = s_max - s_min;
    let proto_count = cfg.proto_count.max(1) as u32;
    let lod_swap_sq = cfg.lod_swap_dist * cfg.lod_swap_dist;

    let mut rng = SplitMix64::new(cfg.seed);
    let mut instances: Vec<ScatterInstance> = Vec::with_capacity(target_count);
    let mut grid: HashMap<(i32, i32), Vec<usize>> = if use_min_dist {
        HashMap::with_capacity(target_count)
    } else {
        HashMap::new()
    };

    let max_attempts = target_count.saturating_mul(8).max(1024);
    for _ in 0..max_attempts {
        if instances.len() >= target_count {
            break;
        }

        let u = rng.next_f64() * total_area;
        let tri_idx = cdf.partition_point(|&c| c < u).min(tris.len() - 1);
        let tri = tris[tri_idx];

        let r1 = rng.next_f32();
        let r2 = rng.next_f32();
        let sq_r1 = r1.sqrt();
        let w0 = 1.0 - sq_r1;
        let w1 = sq_r1 * (1.0 - r2);
        let w2 = sq_r1 * r2;

        let mut pos = [
            tri.a[0] * w0 + tri.b[0] * w1 + tri.c[0] * w2,
            tri.a[1] * w0 + tri.b[1] * w1 + tri.c[1] * w2,
            tri.a[2] * w0 + tri.b[2] * w1 + tri.c[2] * w2,
        ];

        if use_path_clear && is_cleared_by_path([pos[0], pos[1]], &cfg.path_clear_pts, path_radius_sq)
        {
            continue;
        }

        if use_fbm
            && fbm_2d(pos[0] * cfg.fbm_scale, pos[1] * cfg.fbm_scale, cfg.seed) < cfg.fbm_threshold
        {
            continue;
        }

        let cell = if use_min_dist {
            let cx = (pos[0] / cfg.min_dist).floor() as i32;
            let cy = (pos[1] / cfg.min_dist).floor() as i32;
            let mut too_close = false;
            'neighbor: for dy in -1..=1 {
                for dx in -1..=1 {
                    if let Some(bucket) = grid.get(&(cx + dx, cy + dy)) {
                        for &idx in bucket {
                            let q = instances[idx].pos;
                            let ddx = q[0] - pos[0];
                            let ddy = q[1] - pos[1];
                            if ddx * ddx + ddy * ddy < min_dist_sq {
                                too_close = true;
                                break 'neighbor;
                            }
                        }
                    }
                }
            }
            if too_close {
                continue;
            }
            Some((cx, cy))
        } else {
            None
        };

        let up_raw = [
            tri.normal[0] * blend,
            tri.normal[1] * blend,
            (1.0 - blend) + tri.normal[2] * blend,
        ];
        let up_len = (up_raw[0] * up_raw[0] + up_raw[1] * up_raw[1] + up_raw[2] * up_raw[2]).sqrt();
        let up = if up_len > 1e-6 {
            [up_raw[0] / up_len, up_raw[1] / up_len, up_raw[2] / up_len]
        } else {
            [0.0, 0.0, 1.0]
        };

        let q_up = quat_from_z_to_up(up);
        let yaw = rng.next_f32() * TAU;
        let q_yaw = [0.0, 0.0, (0.5 * yaw).sin(), (0.5 * yaw).cos()];

        let q_local = if tilt_rad != 0.0 {
            let tx = (rng.next_f32() * 2.0 - 1.0) * tilt_rad;
            let ty = (rng.next_f32() * 2.0 - 1.0) * tilt_rad;
            let qx = [(0.5 * tx).sin(), 0.0, 0.0, (0.5 * tx).cos()];
            let qy = [0.0, (0.5 * ty).sin(), 0.0, (0.5 * ty).cos()];
            quat_mul(q_yaw, quat_mul(qy, qx))
        } else {
            q_yaw
        };
        let rot_quat = quat_normalize(quat_mul(q_up, q_local));

        let s = s_min + rng.next_f32() * s_span;
        let scale = [s, s, s];

        pos[2] += cfg.z_offset;

        let proto_idx = (rng.next_u32() % proto_count) as u16;
        let lod = match cfg.lod_cam_pos {
            Some(cam) => {
                let dx = pos[0] - cam[0];
                let dy = pos[1] - cam[1];
                let dz = pos[2] - cam[2];
                u8::from(dx * dx + dy * dy + dz * dz > lod_swap_sq)
            }
            None => 0,
        };
        let inst_seed = rng.next_u32();

        if let Some(c) = cell {
            grid.entry(c).or_default().push(instances.len());
        }

        instances.push(ScatterInstance {
            pos,
            rot_quat,
            scale,
            proto_idx,
            lod,
            seed: inst_seed,
        });
    }

    instances
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn make_quad(size: f32) -> (Vec<[f32; 3]>, Vec<u32>) {
        let positions = vec![
            [0.0, 0.0, 0.0],
            [size, 0.0, 0.0],
            [size, size, 0.0],
            [0.0, size, 0.0],
        ];
        let indices = vec![0, 1, 2, 0, 2, 3];
        (positions, indices)
    }

    #[test]
    fn scatter_on_mesh_respects_density_and_min_dist() {
        assert_eq!(std::mem::size_of::<ScatterInstance>(), 48);

        let (positions, indices) = make_quad(20.0); // 400 m^2
        let cfg = MeshScatterCfg {
            density_per_m2: 0.5, // target = 200
            min_dist: 0.8,
            proto_count: 4,
            normal_up_blend: 0.5,
            tilt_deg: 5.0,
            scale_min: 0.8,
            scale_max: 1.4,
            z_offset: 0.1,
            seed: 42,
            ..Default::default()
        };

        let out = scatter_on_mesh(&positions, &indices, &cfg);
        assert_eq!(out.len(), 200);

        // Determinism check
        let out2 = scatter_on_mesh(&positions, &indices, &cfg);
        assert_eq!(out, out2);

        let min_d2 = cfg.min_dist * cfg.min_dist - 1e-5;
        for (i, inst) in out.iter().enumerate() {
            assert!((0.0..=20.0).contains(&inst.pos[0]));
            assert!((0.0..=20.0).contains(&inst.pos[1]));
            assert!((inst.pos[2] - 0.1).abs() < 1e-5);
            assert!(inst.proto_idx < 4);
            assert!(inst.scale[0] >= 0.8 && inst.scale[0] <= 1.4);
            let q_len = (inst.rot_quat[0].powi(2)
                + inst.rot_quat[1].powi(2)
                + inst.rot_quat[2].powi(2)
                + inst.rot_quat[3].powi(2))
            .sqrt();
            assert!((q_len - 1.0).abs() < 1e-4);

            for other in &out[i + 1..] {
                let dx = inst.pos[0] - other.pos[0];
                let dy = inst.pos[1] - other.pos[1];
                assert!(dx * dx + dy * dy >= min_d2);
            }
        }
    }

    #[test]
    fn scatter_clears_path_corridor_and_assigns_lod() {
        let (positions, indices) = make_quad(100.0); // 10,000 m^2
        let cfg = MeshScatterCfg {
            density_per_m2: 0.1, // target = 1000
            min_dist: 0.0,
            path_clear_pts: vec![[0.0, 50.0], [100.0, 50.0]],
            path_clear_radius: 5.0,
            lod_cam_pos: Some([50.0, 50.0, 0.0]),
            lod_swap_dist: 30.0,
            seed: 7,
            ..Default::default()
        };

        let out = scatter_on_mesh(&positions, &indices, &cfg);
        assert!(!out.is_empty());

        let mut has_lod0 = false;
        let mut has_lod1 = false;
        for inst in &out {
            assert!(
                (inst.pos[1] - 50.0).abs() >= 5.0 - 1e-5,
                "instance inside cleared path corridor: y={}",
                inst.pos[1]
            );
            let dx = inst.pos[0] - 50.0;
            let dy = inst.pos[1] - 50.0;
            let dz = inst.pos[2];
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            if dist > 30.0 {
                assert_eq!(inst.lod, 1);
                has_lod1 = true;
            } else {
                assert_eq!(inst.lod, 0);
                has_lod0 = true;
            }
        }
        assert!(has_lod0 && has_lod1);
    }

    #[test]
    fn scatter_100k_instances_is_fast_and_valid() {
        let (positions, indices) = make_quad(100.0); // 10,000 m^2
        let cfg = MeshScatterCfg {
            density_per_m2: 10.0, // target = 100,000
            min_dist: 0.0,        // ultra-dense path (like leaves 36/m^2)
            proto_count: 3,
            seed: 123,
            ..Default::default()
        };

        let t0 = Instant::now();
        let out = scatter_on_mesh(&positions, &indices, &cfg);
        let elapsed = t0.elapsed();

        assert_eq!(out.len(), 100_000);
        assert!(
            elapsed.as_secs_f32() < 5.0,
            "100k scatter took too long: {elapsed:?}"
        );
        for inst in out.iter().step_by(997) {
            assert!((0.0..=100.0).contains(&inst.pos[0]));
            assert!((0.0..=100.0).contains(&inst.pos[1]));
            assert!(inst.proto_idx < 3);
        }
    }
}
