//! Screen-space ambient occlusion (world-space, deterministic) over GBuffer-like inputs.

use std::f32::consts::PI;

fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn len3(v: [f32; 3]) -> f32 {
    dot3(v, v).sqrt()
}

fn normalize3(v: [f32; 3]) -> Option<[f32; 3]> {
    let l2 = dot3(v, v);
    if !l2.is_finite() || l2 < 1e-12 {
        return None;
    }
    let inv = 1.0 / l2.sqrt();
    Some([v[0] * inv, v[1] * inv, v[2] * inv])
}

fn finite3(v: [f32; 3]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
}

fn fract(x: f32) -> f32 {
    x - x.floor()
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span = edge1 - edge0;
    if span <= 0.0 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / span).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[allow(clippy::too_many_arguments)]
fn ssao_sample_row(
    y: usize,
    w: usize,
    h: usize,
    world_pos: &[[f32; 3]],
    world_norm: &[[f32; 3]],
    covered: &[bool],
    cam_eye: [f32; 3],
    tan_half_fov: f32,
    inv_h: f32,
    inv_samples: f32,
    golden_angle: f32,
    radius_world: f32,
    strength: f32,
    samples: usize,
    raw_row: &mut [f32],
    dist_row: &mut [f32],
    norm_row: &mut [[f32; 3]],
    valid_row: &mut [bool],
) {
    for x in 0..w {
        let idx = y * w + x;
        if !covered[idx] {
            continue;
        }
        let p = world_pos[idx];
        if !finite3(p) {
            continue;
        }
        let Some(norm) = normalize3(world_norm[idx]) else {
            continue;
        };
        let dist = len3(sub3(p, cam_eye));
        if !dist.is_finite() || dist < 1e-6 {
            continue;
        }

        dist_row[x] = dist;
        norm_row[x] = norm;
        valid_row[x] = true;

        let footprint = 2.0 * dist * tan_half_fov * inv_h;
        if footprint <= 0.0 || !footprint.is_finite() {
            continue;
        }
        let r_px = (radius_world / footprint).clamp(2.0, 64.0);
        let jitter = 2.0
            * PI
            * fract(52.982_918 * fract(0.067_110_56 * (x as f32) + 0.005_837_15 * (y as f32)));

        let mut occ_sum = 0.0_f32;
        for k in 0..samples {
            let kf = k as f32;
            let angle = kf * golden_angle + jitter;
            let rad = r_px * ((kf + 0.5) * inv_samples).sqrt();
            let sx = (x as f32 + rad * angle.cos()).round() as isize;
            let sy = (y as f32 + rad * angle.sin()).round() as isize;
            if sx < 0 || sy < 0 || sx >= w as isize || sy >= h as isize {
                continue;
            }
            let q_idx = (sy as usize) * w + (sx as usize);
            if !covered[q_idx] {
                continue;
            }
            let q = world_pos[q_idx];
            if !finite3(q) {
                continue;
            }
            let v = sub3(q, p);
            let d = len3(v);
            if d < 1e-5 {
                continue;
            }
            let ndotv = dot3(norm, v) / d;
            let occ_k = (ndotv - 0.05).max(0.0)
                * (1.0 - smoothstep(0.5 * radius_world, radius_world, d));
            occ_sum += occ_k;
        }

        raw_row[x] = (1.0 - strength * (occ_sum * inv_samples) * 2.0).clamp(0.0, 1.0);
    }
}

#[allow(clippy::too_many_arguments)]
fn ssao_blur_row(
    y: usize,
    w: usize,
    h: usize,
    valid: &[bool],
    dists: &[f32],
    norms: &[[f32; 3]],
    raw_ao: &[f32],
    out_row: &mut [f32],
) {
    for x in 0..w {
        let idx = y * w + x;
        if !valid[idx] {
            continue;
        }
        let dist_c = dists[idx];
        let norm_c = norms[idx];
        let dist_thresh = 0.1 * dist_c;

        let mut sum = 0.0_f32;
        let mut count = 0_u32;
        for dy in -2_isize..=2 {
            let ny = y as isize + dy;
            if ny < 0 || ny >= h as isize {
                continue;
            }
            for dx in -2_isize..=2 {
                let nx = x as isize + dx;
                if nx < 0 || nx >= w as isize {
                    continue;
                }
                let n_idx = (ny as usize) * w + (nx as usize);
                if !valid[n_idx] {
                    continue;
                }
                if (dists[n_idx] - dist_c).abs() < dist_thresh
                    && dot3(norm_c, norms[n_idx]) > 0.8
                {
                    sum += raw_ao[n_idx];
                    count += 1;
                }
            }
        }

        out_row[x] = if count > 0 {
            (sum / (count as f32)).clamp(0.0, 1.0)
        } else {
            raw_ao[idx]
        };
    }
}

/// Computes deterministic world-space screen-space ambient occlusion in `[0, 1]`
/// (`1.0` = unoccluded; uncovered pixels always return `1.0`).
///
/// Uses spiral sampling with interleaved gradient noise jitter followed by a
/// 5x5 depth- and normal-aware bilateral blur.
#[allow(clippy::too_many_arguments)]
pub fn ssao(
    world_pos: &[[f32; 3]],
    world_norm: &[[f32; 3]],
    covered: &[bool],
    w: usize,
    h: usize,
    cam_eye: [f32; 3],
    fov_y_deg: f32,
    radius_world: f32,
    strength: f32,
    samples: usize,
) -> Vec<f32> {
    let Some(n) = w.checked_mul(h) else {
        return Vec::new();
    };
    if n == 0 {
        return Vec::new();
    }
    if world_pos.len() != n
        || world_norm.len() != n
        || covered.len() != n
        || !finite3(cam_eye)
        || !fov_y_deg.is_finite()
        || fov_y_deg <= 0.0
        || fov_y_deg >= 180.0
        || !radius_world.is_finite()
        || radius_world <= 0.0
        || !strength.is_finite()
        || strength <= 0.0
        || samples == 0
    {
        return vec![1.0; n];
    }

    let tan_half_fov = (0.5 * fov_y_deg.to_radians()).tan();
    let inv_h = 1.0 / (h as f32);
    let inv_samples = 1.0 / (samples as f32);
    let golden_angle = 2.399_963_2_f32;

    let mut raw_ao = vec![1.0_f32; n];
    let mut dists = vec![0.0_f32; n];
    let mut norms = vec![[0.0_f32; 3]; n];
    let mut valid = vec![false; n];

    let n_threads = std::thread::available_parallelism().map_or(1, |n| n.get().clamp(1, 8));
    if n_threads > 1 && h >= 32 {
        let band_rows = h.div_ceil(n_threads);
        let band_len = band_rows * w;
        std::thread::scope(|s| {
            for (band_idx, (((raw_band, dist_band), norm_band), valid_band)) in raw_ao
                .chunks_mut(band_len)
                .zip(dists.chunks_mut(band_len))
                .zip(norms.chunks_mut(band_len))
                .zip(valid.chunks_mut(band_len))
                .enumerate()
            {
                let y_start = band_idx * band_rows;
                let band_h = raw_band.len() / w;
                s.spawn(move || {
                    for local_y in 0..band_h {
                        let y = y_start + local_y;
                        let off = local_y * w;
                        ssao_sample_row(
                            y,
                            w,
                            h,
                            world_pos,
                            world_norm,
                            covered,
                            cam_eye,
                            tan_half_fov,
                            inv_h,
                            inv_samples,
                            golden_angle,
                            radius_world,
                            strength,
                            samples,
                            &mut raw_band[off..off + w],
                            &mut dist_band[off..off + w],
                            &mut norm_band[off..off + w],
                            &mut valid_band[off..off + w],
                        );
                    }
                });
            }
        });
    } else {
        for y in 0..h {
            let off = y * w;
            ssao_sample_row(
                y,
                w,
                h,
                world_pos,
                world_norm,
                covered,
                cam_eye,
                tan_half_fov,
                inv_h,
                inv_samples,
                golden_angle,
                radius_world,
                strength,
                samples,
                &mut raw_ao[off..off + w],
                &mut dists[off..off + w],
                &mut norms[off..off + w],
                &mut valid[off..off + w],
            );
        }
    }

    // 5x5 depth- and normal-aware blur.
    let mut out = vec![1.0_f32; n];
    if n_threads > 1 && h >= 32 {
        let band_rows = h.div_ceil(n_threads);
        let band_len = band_rows * w;
        let valid_ref = &valid;
        let dists_ref = &dists;
        let norms_ref = &norms;
        let raw_ao_ref = &raw_ao;
        std::thread::scope(|s| {
            for (band_idx, out_band) in out.chunks_mut(band_len).enumerate() {
                let y_start = band_idx * band_rows;
                let band_h = out_band.len() / w;
                s.spawn(move || {
                    for local_y in 0..band_h {
                        let y = y_start + local_y;
                        let off = local_y * w;
                        ssao_blur_row(
                            y,
                            w,
                            h,
                            valid_ref,
                            dists_ref,
                            norms_ref,
                            raw_ao_ref,
                            &mut out_band[off..off + w],
                        );
                    }
                });
            }
        });
    } else {
        for y in 0..h {
            let off = y * w;
            ssao_blur_row(
                y,
                w,
                h,
                &valid,
                &dists,
                &norms,
                &raw_ao,
                &mut out[off..off + w],
            );
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::ssao;

    #[test]
    fn ssao_flat_plane_is_unoccluded() {
        let w = 32;
        let h = 32;
        let mut world_pos = Vec::with_capacity(w * h);
        let world_norm = vec![[0.0_f32, 1.0, 0.0]; w * h];
        let covered = vec![true; w * h];

        for z in 0..h {
            for x in 0..w {
                world_pos.push([x as f32 * 0.1, 0.0, z as f32 * 0.1]);
            }
        }

        let ao = ssao(
            &world_pos,
            &world_norm,
            &covered,
            w,
            h,
            [1.6, 3.0, 1.6],
            60.0,
            0.8,
            1.0,
            12,
        );
        assert_eq!(ao.len(), w * h);
        for (i, &val) in ao.iter().enumerate() {
            assert!(val > 0.95, "pixel {i} had ao={val}");
        }
    }

    #[test]
    fn ssao_corner_is_darker() {
        let w = 32;
        let h = 32;
        let mut world_pos = Vec::with_capacity(w * h);
        let mut world_norm = Vec::with_capacity(w * h);
        let covered = vec![true; w * h];

        // Floor on x < 16 (normal +Y), vertical wall on x >= 16 (normal -X).
        for z in 0..h {
            for x in 0..w {
                if x < 16 {
                    world_pos.push([x as f32 * 0.1, 0.0, z as f32 * 0.1]);
                    world_norm.push([0.0, 1.0, 0.0]);
                } else {
                    world_pos.push([1.6, (x - 16) as f32 * 0.1, z as f32 * 0.1]);
                    world_norm.push([-1.0, 0.0, 0.0]);
                }
            }
        }

        let ao = ssao(
            &world_pos,
            &world_norm,
            &covered,
            w,
            h,
            [1.6, 3.0, 1.6],
            60.0,
            0.8,
            1.0,
            12,
        );

        let near_wall = ao[16 * w + 15];
        let far_from_wall = ao[16 * w + 2];
        assert!(
            near_wall < 0.85,
            "expected floor pixel near wall to be occluded (< 0.85), got {near_wall}"
        );
        assert!(
            far_from_wall > 0.95,
            "expected floor pixel far from wall to be unoccluded (> 0.95), got {far_from_wall}"
        );
    }

    #[test]
    fn ssao_bad_input_returns_ones() {
        let w = 4;
        let h = 4;
        let pos = vec![[0.0_f32; 3]; w * h];
        let norm = vec![[0.0_f32, 1.0, 0.0]; w * h];
        let cov = vec![true; w * h];

        // Mismatched lengths.
        let bad_len = ssao(&pos[..w * h - 1], &norm, &cov, w, h, [0.0, 2.0, 0.0], 60.0, 0.5, 1.0, 12);
        assert_eq!(bad_len, vec![1.0; w * h]);

        // Non-positive strength.
        let zero_strength = ssao(&pos, &norm, &cov, w, h, [0.0, 2.0, 0.0], 60.0, 0.5, 0.0, 12);
        assert_eq!(zero_strength, vec![1.0; w * h]);

        // Non-positive radius.
        let neg_radius = ssao(&pos, &norm, &cov, w, h, [0.0, 2.0, 0.0], 60.0, -0.5, 1.0, 12);
        assert_eq!(neg_radius, vec![1.0; w * h]);
    }
}
