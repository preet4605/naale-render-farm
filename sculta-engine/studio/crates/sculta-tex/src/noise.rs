//! Deterministic 3D procedural noise primitives (pure `f32`, zero dependencies).

/// Golden-ratio mixing constant used across noise octaves.
const HASH_MIX: u32 = 0x9E37_79B9;

/// Sanitizes a coordinate triple so non-finite components become `0.0`.
#[inline]
fn sanitize3(p: [f32; 3]) -> [f32; 3] {
    [
        if p[0].is_finite() { p[0] } else { 0.0 },
        if p[1].is_finite() { p[1] } else { 0.0 },
        if p[2].is_finite() { p[2] } else { 0.0 },
    ]
}

/// Linear interpolation between `a` and `b` by factor `t`.
#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + t * (b - a)
}

/// 3D integer lattice hash returning a pseudo-random `u32`.
pub fn hash3(seed: u32, x: i32, y: i32, z: i32) -> u32 {
    let mut h = seed
        ^ (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0xd816_3841)
        ^ (z as u32).wrapping_mul(0xcb1a_b31f);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    h
}

/// Maps a 32-bit hash into a unit float in `[0, 1)`.
pub fn hash_to_unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

/// Quintic Perlin fade curve `6t^5 - 15t^4 + 10t^3`.
pub fn fade(t: f32) -> f32 {
    if !t.is_finite() {
        return 0.0;
    }
    let t = t.clamp(-1000.0, 1000.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// 3D value noise via trilinear fade interpolation of lattice hashes in `[0, 1]`.
pub fn value_noise(seed: u32, p: [f32; 3]) -> f32 {
    let p = sanitize3(p);
    let fx = p[0].floor();
    let fy = p[1].floor();
    let fz = p[2].floor();
    let ix = fx as i32;
    let iy = fy as i32;
    let iz = fz as i32;

    let tx = (p[0] - fx).clamp(0.0, 1.0);
    let ty = (p[1] - fy).clamp(0.0, 1.0);
    let tz = (p[2] - fz).clamp(0.0, 1.0);

    let u = fade(tx);
    let v = fade(ty);
    let w = fade(tz);

    let ix1 = ix.wrapping_add(1);
    let iy1 = iy.wrapping_add(1);
    let iz1 = iz.wrapping_add(1);

    let c000 = hash_to_unit(hash3(seed, ix, iy, iz));
    let c100 = hash_to_unit(hash3(seed, ix1, iy, iz));
    let c010 = hash_to_unit(hash3(seed, ix, iy1, iz));
    let c110 = hash_to_unit(hash3(seed, ix1, iy1, iz));
    let c001 = hash_to_unit(hash3(seed, ix, iy, iz1));
    let c101 = hash_to_unit(hash3(seed, ix1, iy, iz1));
    let c011 = hash_to_unit(hash3(seed, ix, iy1, iz1));
    let c111 = hash_to_unit(hash3(seed, ix1, iy1, iz1));

    let x00 = lerp(c000, c100, u);
    let x10 = lerp(c010, c110, u);
    let x01 = lerp(c001, c101, u);
    let x11 = lerp(c011, c111, u);

    let y0 = lerp(x00, x10, v);
    let y1 = lerp(x01, x11, v);

    lerp(y0, y1, w).clamp(0.0, 1.0)
}

/// 12 improved-Perlin 3D gradient vectors.
const GRADIENTS: [[f32; 3]; 12] = [
    [1.0, 1.0, 0.0],
    [-1.0, 1.0, 0.0],
    [1.0, -1.0, 0.0],
    [-1.0, -1.0, 0.0],
    [1.0, 0.0, 1.0],
    [-1.0, 0.0, 1.0],
    [1.0, 0.0, -1.0],
    [-1.0, 0.0, -1.0],
    [0.0, 1.0, 1.0],
    [0.0, -1.0, 1.0],
    [0.0, 1.0, -1.0],
    [0.0, -1.0, -1.0],
];

/// Evaluates the gradient dot product at lattice corner `(gx, gy, gz)` with offset `(dx, dy, dz)`.
#[inline]
fn grad_dot(seed: u32, gx: i32, gy: i32, gz: i32, dx: f32, dy: f32, dz: f32) -> f32 {
    let idx = (hash3(seed, gx, gy, gz) % 12) as usize;
    let g = GRADIENTS[idx];
    g[0] * dx + g[1] * dy + g[2] * dz
}

/// 3D improved-Perlin gradient noise scaled by `0.9` and clamped to `[-1, 1]`.
pub fn gradient_noise(seed: u32, p: [f32; 3]) -> f32 {
    let p = sanitize3(p);
    let fx = p[0].floor();
    let fy = p[1].floor();
    let fz = p[2].floor();
    let ix = fx as i32;
    let iy = fy as i32;
    let iz = fz as i32;

    let tx = (p[0] - fx).clamp(0.0, 1.0);
    let ty = (p[1] - fy).clamp(0.0, 1.0);
    let tz = (p[2] - fz).clamp(0.0, 1.0);

    let u = fade(tx);
    let v = fade(ty);
    let w = fade(tz);

    let ix1 = ix.wrapping_add(1);
    let iy1 = iy.wrapping_add(1);
    let iz1 = iz.wrapping_add(1);

    let tx1 = tx - 1.0;
    let ty1 = ty - 1.0;
    let tz1 = tz - 1.0;

    let c000 = grad_dot(seed, ix, iy, iz, tx, ty, tz);
    let c100 = grad_dot(seed, ix1, iy, iz, tx1, ty, tz);
    let c010 = grad_dot(seed, ix, iy1, iz, tx, ty1, tz);
    let c110 = grad_dot(seed, ix1, iy1, iz, tx1, ty1, tz);
    let c001 = grad_dot(seed, ix, iy, iz1, tx, ty, tz1);
    let c101 = grad_dot(seed, ix1, iy, iz1, tx1, ty, tz1);
    let c011 = grad_dot(seed, ix, iy1, iz1, tx, ty1, tz1);
    let c111 = grad_dot(seed, ix1, iy1, iz1, tx1, ty1, tz1);

    let x00 = lerp(c000, c100, u);
    let x10 = lerp(c010, c110, u);
    let x01 = lerp(c001, c101, u);
    let x11 = lerp(c011, c111, u);

    let y0 = lerp(x00, x10, v);
    let y1 = lerp(x01, x11, v);

    (lerp(y0, y1, w) * 0.9).clamp(-1.0, 1.0)
}

/// Normalized fractal Brownian motion over `gradient_noise`, clamped to `[-1, 1]`.
pub fn fbm(seed: u32, p: [f32; 3], octaves: u32, lacunarity: f32, gain: f32) -> f32 {
    let p = sanitize3(p);
    let octaves = octaves.clamp(1, 16);
    let lac = if lacunarity.is_finite() { lacunarity } else { 2.0 };
    let gain = if gain.is_finite() { gain } else { 0.5 };

    let mut freq = 1.0_f32;
    let mut amp = 1.0_f32;
    let mut sum = 0.0_f32;
    let mut amp_sum = 0.0_f32;

    for i in 0..octaves {
        if !freq.is_finite() || !amp.is_finite() {
            break;
        }
        let oct_seed = seed.wrapping_add(i.wrapping_mul(HASH_MIX));
        let sp = [p[0] * freq, p[1] * freq, p[2] * freq];
        sum += amp * gradient_noise(oct_seed, sp);
        amp_sum += amp;
        freq *= lac;
        amp *= gain;
    }

    if !sum.is_finite() || !amp_sum.is_finite() || amp_sum == 0.0 {
        return 0.0;
    }
    let out = (sum / amp_sum).clamp(-1.0, 1.0);
    if out.is_finite() { out } else { 0.0 }
}

/// Output of a 3D Voronoi cellular noise evaluation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Voronoi {
    /// Distance to the nearest cell feature point.
    pub f1: f32,
    /// Distance to the second-nearest cell feature point.
    pub f2: f32,
    /// Deterministic hash identifier of the nearest cell.
    pub cell_id: u32,
    /// World-space position of the nearest cell's feature point.
    pub cell_pos: [f32; 3],
}

/// 3D Voronoi cellular noise over a 3x3x3 neighborhood around `floor(p)`.
pub fn voronoi(seed: u32, p: [f32; 3]) -> Voronoi {
    let p = sanitize3(p);
    let bx = p[0].floor();
    let by = p[1].floor();
    let bz = p[2].floor();
    let ix = bx as i32;
    let iy = by as i32;
    let iz = bz as i32;

    let fx = p[0] - bx;
    let fy = p[1] - by;
    let fz = p[2] - bz;

    let mut f1_sq = f32::MAX;
    let mut f2_sq = f32::MAX;
    let mut best_id = 0_u32;
    let mut best_pos = [bx, by, bz];

    for dz in -1_i32..=1 {
        let cz = iz.wrapping_add(dz);
        for dy in -1_i32..=1 {
            let cy = iy.wrapping_add(dy);
            for dx in -1_i32..=1 {
                let cx = ix.wrapping_add(dx);
                let h0 = hash3(seed, cx, cy, cz);
                let h1 = hash3(seed.wrapping_add(1), cx, cy, cz);
                let h2 = hash3(seed.wrapping_add(2), cx, cy, cz);

                let ox = hash_to_unit(h0);
                let oy = hash_to_unit(h1);
                let oz = hash_to_unit(h2);

                let vx = (dx as f32 + ox) - fx;
                let vy = (dy as f32 + oy) - fy;
                let vz = (dz as f32 + oz) - fz;
                let d_sq = vx * vx + vy * vy + vz * vz;

                if d_sq < f1_sq {
                    f2_sq = f1_sq;
                    f1_sq = d_sq;
                    best_id = h0;
                    best_pos = [
                        bx + dx as f32 + ox,
                        by + dy as f32 + oy,
                        bz + dz as f32 + oz,
                    ];
                } else if d_sq < f2_sq {
                    f2_sq = d_sq;
                }
            }
        }
    }

    Voronoi {
        f1: f1_sq.sqrt(),
        f2: f2_sq.sqrt(),
        cell_id: best_id,
        cell_pos: best_pos,
    }
}

#[cfg(test)]
mod tests {
    use super::{fade, fbm, gradient_noise, hash3, hash_to_unit, value_noise, voronoi};

    #[test]
    fn hash_and_fade_properties() {
        let h0 = hash3(7, -3, 11, 42);
        assert_eq!(h0, hash3(7, -3, 11, 42));
        assert_ne!(h0, hash3(7, -3, 11, 43));

        let u = hash_to_unit(h0);
        assert!((0.0..1.0).contains(&u));
        assert_eq!(hash_to_unit(0), 0.0);
        assert!(hash_to_unit(u32::MAX) < 1.0);

        assert_eq!(fade(0.0), 0.0);
        assert_eq!(fade(0.5), 0.5);
        assert_eq!(fade(1.0), 1.0);
        assert!(fade(0.25) < fade(0.5));
        assert!(fade(0.5) < fade(0.75));
    }

    #[test]
    fn value_noise_range_and_continuity() {
        for y in -4..4 {
            for x in -4..4 {
                let p = [x as f32 * 0.37, y as f32 * 0.41, 0.25];
                let v = value_noise(42, p);
                assert!((0.0..=1.0).contains(&v), "out of range: {v}");
            }
        }
        let a = value_noise(42, [1.25, 2.5, 3.75]);
        let b = value_noise(42, [1.250_1, 2.5, 3.75]);
        assert!((a - b).abs() < 0.01);
    }

    #[test]
    fn gradient_noise_range_and_lattice_zeros() {
        for z in -2..=2 {
            for y in -2..=2 {
                for x in -2..=2 {
                    let g = gradient_noise(7, [x as f32, y as f32, z as f32]);
                    assert!(g.abs() < 1e-6, "expected 0 at lattice point, got {g}");
                }
            }
        }
        for y in -8..8 {
            for x in -8..8 {
                let g = gradient_noise(7, [x as f32 * 0.31, y as f32 * 0.29, 0.45]);
                assert!((-1.0..=1.0).contains(&g), "out of range: {g}");
            }
        }
    }

    #[test]
    fn fbm_octaves_and_bounds() {
        let p = [1.3, -2.7, 0.5];
        assert_eq!(fbm(7, p, 0, 2.0, 0.5), fbm(7, p, 1, 2.0, 0.5));
        assert_eq!(fbm(7, p, 32, 2.0, 0.5), fbm(7, p, 16, 2.0, 0.5));
        for oct in 1..=8 {
            let v = fbm(7, p, oct, 2.0, 0.5);
            assert!((-1.0..=1.0).contains(&v), "out of range: {v}");
        }
    }

    #[test]
    fn voronoi_invariants() {
        for y in -4..4 {
            for x in -4..4 {
                let p = [x as f32 * 0.43, y as f32 * 0.39, 0.17];
                let res = voronoi(7, p);
                assert!(res.f1 >= 0.0);
                assert!(res.f2 >= res.f1);
                let dx = res.cell_pos[0] - p[0];
                let dy = res.cell_pos[1] - p[1];
                let dz = res.cell_pos[2] - p[2];
                let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                assert!((dist - res.f1).abs() < 1e-5);
            }
        }
        let far = voronoi(7, [1_000_000.25, -1_000_000.75, 0.5]);
        assert!(far.f1.is_finite() && far.f1 >= 0.0 && far.f2 >= far.f1);
    }

    #[test]
    fn non_finite_inputs_no_panic() {
        let bad = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
        assert!(fade(f32::NAN).is_finite());
        assert!(fade(f32::INFINITY).is_finite());
        let vn = value_noise(7, bad);
        assert!(vn.is_finite() && (0.0..=1.0).contains(&vn));
        let gn = gradient_noise(7, bad);
        assert!(gn.is_finite() && (-1.0..=1.0).contains(&gn));
        let fb = fbm(7, bad, 4, f32::NAN, f32::INFINITY);
        assert!(fb.is_finite() && (-1.0..=1.0).contains(&fb));
        let fb_huge = fbm(7, [1.0, 2.0, 3.0], 16, 1e20, 1e20);
        assert!(fb_huge.is_finite() && (-1.0..=1.0).contains(&fb_huge));
        let vr = voronoi(7, bad);
        assert!(vr.f1.is_finite() && vr.f2.is_finite());
        assert!(vr.cell_pos.iter().all(|c| c.is_finite()));
    }

    #[test]
    fn golden_checksums_16x16() {
        let mut g_sum = 0_u64;
        let mut f_sum = 0_u64;
        let mut v_sum = 0_u64;
        for y in 0..16 {
            for x in 0..16 {
                let p = [x as f32 * 0.173, y as f32 * 0.173, 0.37];
                g_sum = g_sum.wrapping_add(gradient_noise(7, p).to_bits() as u64);
                f_sum = f_sum.wrapping_add(fbm(7, p, 4, 2.0, 0.5).to_bits() as u64);
                v_sum = v_sum.wrapping_add(voronoi(7, p).f1.to_bits() as u64);
            }
        }
        assert_eq!(g_sum, 564_920_415_000);
        assert_eq!(f_sum, 559_150_335_176);
        assert_eq!(v_sum, 270_530_980_811);
    }

    #[test]
    fn fade_extreme_inputs_finite() {
        assert!(fade(1e30).is_finite());
        assert!(fade(-1e30).is_finite());
        assert!(fade(f32::MAX).is_finite());
        assert_eq!(fade(0.0), 0.0);
        assert_eq!(fade(1.0), 1.0);
    }
}
