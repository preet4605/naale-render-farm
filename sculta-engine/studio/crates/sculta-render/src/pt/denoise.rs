//! AOV-guided edge-stopping À-Trous Wavelet denoiser & firefly clamp (Step 110).

const KERNEL_1D: [f32; 5] = [1.0 / 16.0, 0.25, 3.0 / 8.0, 0.25, 1.0 / 16.0];

#[inline]
fn sanitize_channel(v: f32) -> f32 {
    if v.is_finite() && v > 0.0 {
        v
    } else {
        0.0
    }
}

#[inline]
fn rec709_luma(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

#[inline]
fn dist2(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dr = a[0] - b[0];
    let dg = a[1] - b[1];
    let db = a[2] - b[2];
    dr * dr + dg * dg + db * db
}

#[inline]
fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn is_valid_normal(n: [f32; 3]) -> bool {
    n[0].is_finite() && n[1].is_finite() && n[2].is_finite() && dot3(n, n) > 1e-6
}

/// Sanitizes NaN/negative channels to `0.0` and clamps Rec.709 luminance to
/// `max_luma` (when `max_luma > 0.0`) while preserving hue.
pub fn clamp_fireflies(rgb: [f32; 3], max_luma: f32) -> [f32; 3] {
    let r = sanitize_channel(rgb[0]);
    let g = sanitize_channel(rgb[1]);
    let b = sanitize_channel(rgb[2]);
    let clean = [r, g, b];

    if max_luma > 0.0 && max_luma.is_finite() {
        let luma = rec709_luma(clean);
        if luma > max_luma {
            let scale = max_luma / luma;
            return [r * scale, g * scale, b * scale];
        }
    }

    clean
}

#[allow(clippy::too_many_arguments)]
fn denoise_band(
    src: &[[f32; 3]],
    dst: &mut [[f32; 3]],
    albedo: &[[f32; 3]],
    normal: &[[f32; 3]],
    depth: &[f32],
    w: usize,
    h: usize,
    y_start: usize,
    step: usize,
    pass: usize,
) {
    let color_scale = 0.5_f32.powi(pass as i32);
    let inv_phi_a2 = 1.0 / (0.12_f32 * 0.12_f32);
    let rows = dst.len() / w;

    for local_y in 0..rows {
        let y = y_start + local_y;
        let row_out = &mut dst[local_y * w..(local_y + 1) * w];

        for (x, out_px) in row_out.iter_mut().enumerate() {
            let p_idx = y * w + x;
            let c_p = src[p_idx];
            let alb_p = albedo[p_idx];
            let n_p = normal[p_idx];
            let d_p = depth[p_idx];

            let p_is_sky = !d_p.is_finite();
            let n_p_valid = is_valid_normal(n_p);
            let luma_p = rec709_luma(c_p).max(0.0);
            let phi_c = 0.45 * (luma_p + 0.15) * color_scale;
            let inv_phi_c2 = 1.0 / (phi_c * phi_c);
            let depth_denom = 0.05 * d_p.max(0.1) * step as f32 + 1e-4;

            let mut sum = [0.0_f32; 3];
            let mut sum_w = 0.0_f32;

            for (ky_idx, &ky) in KERNEL_1D.iter().enumerate() {
                let dy = ky_idx as isize - 2;
                let ny = y as isize + dy * step as isize;
                if ny < 0 || ny >= h as isize {
                    continue;
                }
                let ny_u = ny as usize;

                for (kx_idx, &kx) in KERNEL_1D.iter().enumerate() {
                    let dx = kx_idx as isize - 2;
                    let nx = x as isize + dx * step as isize;
                    if nx < 0 || nx >= w as isize {
                        continue;
                    }
                    let q_idx = ny_u * w + nx as usize;
                    let k_w = kx * ky;

                    let d_q = depth[q_idx];
                    let q_is_sky = !d_q.is_finite();

                    // Sky/background pixels only blend with other sky pixels.
                    if p_is_sky != q_is_sky {
                        continue;
                    }

                    let c_q = src[q_idx];
                    let w_c = (-dist2(c_p, c_q) * inv_phi_c2).exp();
                    let w_a = (-dist2(alb_p, albedo[q_idx]) * inv_phi_a2).exp();

                    let n_q = normal[q_idx];
                    let w_n = if !p_is_sky && n_p_valid && is_valid_normal(n_q) {
                        dot3(n_p, n_q).max(0.0).powf(64.0)
                    } else {
                        1.0
                    };

                    let w_d = if p_is_sky {
                        1.0
                    } else {
                        (-(d_p - d_q).abs() / depth_denom).exp()
                    };

                    let weight = k_w * w_c * w_a * w_n * w_d;
                    sum[0] += weight * c_q[0];
                    sum[1] += weight * c_q[1];
                    sum[2] += weight * c_q[2];
                    sum_w += weight;
                }
            }

            *out_px = if sum_w > 0.0 {
                let inv_w = 1.0 / sum_w;
                [sum[0] * inv_w, sum[1] * inv_w, sum[2] * inv_w]
            } else {
                c_p
            };
        }
    }
}

/// Runs an AOV-guided edge-stopping À-Trous wavelet filter in place over `beauty`.
pub fn denoise_atrous(
    beauty: &mut [[f32; 3]],
    albedo: &[[f32; 3]],
    normal: &[[f32; 3]],
    depth: &[f32],
    w: usize,
    h: usize,
    passes: usize,
) {
    if w == 0 || h == 0 || passes == 0 {
        return;
    }
    let Some(expected_len) = w.checked_mul(h) else {
        return;
    };
    if beauty.len() != expected_len
        || albedo.len() != expected_len
        || normal.len() != expected_len
        || depth.len() != expected_len
    {
        return;
    }

    let n_passes = passes.min(6);
    let n_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .clamp(1, 8);

    let mut src = beauty.to_vec();
    let mut dst = vec![[0.0_f32; 3]; expected_len];

    for pass in 0..n_passes {
        let step = 1_usize << pass;

        if n_threads > 1 && h >= 32 {
            let band_rows = h.div_ceil(n_threads);
            let band_elems = band_rows * w;
            let src_ref = &src;

            std::thread::scope(|scope| {
                for (band_idx, dst_band) in dst.chunks_mut(band_elems).enumerate() {
                    let y_start = band_idx * band_rows;
                    scope.spawn(move || {
                        denoise_band(
                            src_ref, dst_band, albedo, normal, depth, w, h, y_start, step, pass,
                        );
                    });
                }
            });
        } else {
            denoise_band(&src, &mut dst, albedo, normal, depth, w, h, 0, step, pass);
        }

        std::mem::swap(&mut src, &mut dst);
    }

    beauty.copy_from_slice(&src);
}

#[allow(clippy::too_many_arguments)]
fn denoise_band_var(
    src: &[[f32; 3]],
    var_src: &[f32],
    dst: &mut [[f32; 3]],
    var_dst: &mut [f32],
    albedo: &[[f32; 3]],
    normal: &[[f32; 3]],
    depth: &[f32],
    w: usize,
    h: usize,
    y_start: usize,
    step: usize,
) {
    let inv_phi_a2 = 1.0 / (0.12_f32 * 0.12_f32);
    let rows = dst.len() / w;

    for local_y in 0..rows {
        let y = y_start + local_y;
        let row_out = &mut dst[local_y * w..(local_y + 1) * w];
        let var_row_out = &mut var_dst[local_y * w..(local_y + 1) * w];

        for x in 0..w {
            let p_idx = y * w + x;
            let c_p = src[p_idx];
            let alb_p = albedo[p_idx];
            let n_p = normal[p_idx];
            let d_p = depth[p_idx];
            let var_p = var_src[p_idx].max(0.0);

            let p_is_sky = !d_p.is_finite();
            let n_p_valid = is_valid_normal(n_p);
            let l_p = rec709_luma(c_p).max(0.0);
            let luma_denom = 4.0 * var_p.sqrt() + 1e-3;
            let depth_denom = 0.05 * d_p.max(0.1) * step as f32 + 1e-4;

            let mut sum = [0.0_f32; 3];
            let mut sum_w = 0.0_f32;
            let mut sum_w2_var = 0.0_f32;

            for (ky_idx, &ky) in KERNEL_1D.iter().enumerate() {
                let dy = ky_idx as isize - 2;
                let ny = y as isize + dy * step as isize;
                if ny < 0 || ny >= h as isize {
                    continue;
                }
                let ny_u = ny as usize;

                for (kx_idx, &kx) in KERNEL_1D.iter().enumerate() {
                    let dx = kx_idx as isize - 2;
                    let nx = x as isize + dx * step as isize;
                    if nx < 0 || nx >= w as isize {
                        continue;
                    }
                    let q_idx = ny_u * w + nx as usize;
                    let k_w = kx * ky;

                    let d_q = depth[q_idx];
                    let q_is_sky = !d_q.is_finite();

                    if p_is_sky != q_is_sky {
                        continue;
                    }

                    let c_q = src[q_idx];
                    let l_q = rec709_luma(c_q).max(0.0);
                    let w_l = (-(l_p - l_q).abs() / luma_denom).exp();
                    let w_a = (-dist2(alb_p, albedo[q_idx]) * inv_phi_a2).exp();

                    let n_q = normal[q_idx];
                    let w_n = if !p_is_sky && n_p_valid && is_valid_normal(n_q) {
                        dot3(n_p, n_q).max(0.0).powf(64.0)
                    } else {
                        1.0
                    };

                    let w_d = if p_is_sky {
                        1.0
                    } else {
                        (-(d_p - d_q).abs() / depth_denom).exp()
                    };

                    let weight = k_w * w_l * w_a * w_n * w_d;
                    sum[0] += weight * c_q[0];
                    sum[1] += weight * c_q[1];
                    sum[2] += weight * c_q[2];
                    sum_w += weight;
                    sum_w2_var += weight * weight * var_src[q_idx].max(0.0);
                }
            }

            if sum_w > 0.0 {
                let inv_w = 1.0 / sum_w;
                row_out[x] = [sum[0] * inv_w, sum[1] * inv_w, sum[2] * inv_w];
                var_row_out[x] = sum_w2_var * inv_w * inv_w;
            } else {
                row_out[x] = c_p;
                var_row_out[x] = var_p;
            }
        }
    }
}

/// Runs a variance-guided AOV edge-stopping À-Trous wavelet filter in place over `beauty`.
#[allow(clippy::too_many_arguments)]
pub fn denoise_atrous_var(
    beauty: &mut [[f32; 3]],
    albedo: &[[f32; 3]],
    normal: &[[f32; 3]],
    depth: &[f32],
    variance: &[f32],
    w: usize,
    h: usize,
    passes: usize,
) {
    if w == 0 || h == 0 || passes == 0 {
        return;
    }
    let Some(expected_len) = w.checked_mul(h) else {
        return;
    };
    if beauty.len() != expected_len
        || albedo.len() != expected_len
        || normal.len() != expected_len
        || depth.len() != expected_len
        || variance.len() != expected_len
    {
        return;
    }

    let n_passes = passes.min(6);
    let n_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .clamp(1, 8);

    // Prefilter variance once with a 3x3 box filter.
    let mut var_src = vec![0.0_f32; expected_len];
    for y in 0..h {
        for x in 0..w {
            let mut sum = 0.0_f32;
            let mut cnt = 0.0_f32;
            for dy in -1_isize..=1 {
                let ny = y as isize + dy;
                if ny < 0 || ny >= h as isize {
                    continue;
                }
                for dx in -1_isize..=1 {
                    let nx = x as isize + dx;
                    if nx < 0 || nx >= w as isize {
                        continue;
                    }
                    let v = variance[ny as usize * w + nx as usize];
                    sum += if v.is_finite() && v > 0.0 { v } else { 0.0 };
                    cnt += 1.0;
                }
            }
            var_src[y * w + x] = if cnt > 0.0 { sum / cnt } else { 0.0 };
        }
    }
    let mut var_dst = vec![0.0_f32; expected_len];

    let mut src = beauty.to_vec();
    let mut dst = vec![[0.0_f32; 3]; expected_len];

    for pass in 0..n_passes {
        let step = 1_usize << pass;

        if n_threads > 1 && h >= 32 {
            let band_rows = h.div_ceil(n_threads);
            let band_elems = band_rows * w;
            let src_ref = &src;
            let var_src_ref = &var_src;

            std::thread::scope(|scope| {
                for (band_idx, (dst_band, var_dst_band)) in dst
                    .chunks_mut(band_elems)
                    .zip(var_dst.chunks_mut(band_elems))
                    .enumerate()
                {
                    let y_start = band_idx * band_rows;
                    scope.spawn(move || {
                        denoise_band_var(
                            src_ref,
                            var_src_ref,
                            dst_band,
                            var_dst_band,
                            albedo,
                            normal,
                            depth,
                            w,
                            h,
                            y_start,
                            step,
                        );
                    });
                }
            });
        } else {
            denoise_band_var(
                &src,
                &var_src,
                &mut dst,
                &mut var_dst,
                albedo,
                normal,
                depth,
                w,
                h,
                0,
                step,
            );
        }

        std::mem::swap(&mut src, &mut dst);
        std::mem::swap(&mut var_src, &mut var_dst);
    }

    beauty.copy_from_slice(&src);
}

#[cfg(test)]
mod tests {
    use super::{clamp_fireflies, denoise_atrous, denoise_atrous_var};

    #[test]
    fn clamp_fireflies_caps_spike_and_preserves_hue() {
        let spike = [100.0, 50.0, 25.0];
        let clamped = clamp_fireflies(spike, 10.0);

        let luma = 0.2126 * clamped[0] + 0.7152 * clamped[1] + 0.0722 * clamped[2];
        assert!((luma - 10.0).abs() < 1e-4, "expected luma 10.0, got {luma}");

        // Hue ratio r:g:b = 4:2:1 must be preserved.
        assert!((clamped[0] / clamped[1] - 2.0).abs() < 1e-5);
        assert!((clamped[1] / clamped[2] - 2.0).abs() < 1e-5);

        // NaN and negative values are sanitized to 0.0.
        let dirty = clamp_fireflies([f32::NAN, -3.5, 0.5], 10.0);
        assert_eq!(dirty, [0.0, 0.0, 0.5]);
    }

    #[test]
    fn atrous_reduces_noise_variance_by_over_50_percent() {
        let w = 48;
        let h = 48;
        let n = w * h;
        let target = [0.5_f32, 0.4_f32, 0.3_f32];

        let mut beauty = Vec::with_capacity(n);
        let albedo = vec![[0.5, 0.5, 0.5]; n];
        let normal = vec![[0.0, 0.0, 1.0]; n];
        let depth = vec![5.0_f32; n];

        // Deterministic pseudo-random zero-mean noise around `target`.
        let mut seed: u32 = 0x1234_5678;
        for _ in 0..n {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let u1 = ((seed >> 8) as f32) / ((1u32 << 24) as f32) - 0.5;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let u2 = ((seed >> 8) as f32) / ((1u32 << 24) as f32) - 0.5;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let u3 = ((seed >> 8) as f32) / ((1u32 << 24) as f32) - 0.5;
            beauty.push([
                (target[0] + u1 * 0.4).max(0.0),
                (target[1] + u2 * 0.4).max(0.0),
                (target[2] + u3 * 0.4).max(0.0),
            ]);
        }

        let mse = |buf: &[[f32; 3]]| -> f32 {
            let sum: f32 = buf
                .iter()
                .map(|c| {
                    let dr = c[0] - target[0];
                    let dg = c[1] - target[1];
                    let db = c[2] - target[2];
                    dr * dr + dg * dg + db * db
                })
                .sum();
            sum / buf.len() as f32
        };

        let before_var = mse(&beauty);
        denoise_atrous(&mut beauty, &albedo, &normal, &depth, w, h, 4);
        let after_var = mse(&beauty);

        assert!(
            after_var < before_var * 0.5,
            "expected >50% variance reduction: before={before_var}, after={after_var}"
        );
    }

    #[test]
    fn atrous_preserves_sharp_albedo_and_normal_edge() {
        let w = 32;
        let h = 32;
        let mid = w / 2;
        let n = w * h;

        let mut beauty = Vec::with_capacity(n);
        let mut albedo = Vec::with_capacity(n);
        let mut normal = Vec::with_capacity(n);
        let depth = vec![4.0_f32; n];

        for _y in 0..h {
            for x in 0..w {
                if x < mid {
                    beauty.push([1.0, 0.0, 0.0]);
                    albedo.push([1.0, 0.0, 0.0]);
                    normal.push([0.0, 0.0, 1.0]);
                } else {
                    beauty.push([0.0, 0.0, 1.0]);
                    albedo.push([0.0, 0.0, 1.0]);
                    normal.push([1.0, 0.0, 0.0]);
                }
            }
        }

        denoise_atrous(&mut beauty, &albedo, &normal, &depth, w, h, 5);

        // Check pixels immediately adjacent to the vertical boundary.
        for y in 0..h {
            let left_edge = beauty[y * w + (mid - 1)];
            let right_edge = beauty[y * w + mid];
            assert!(
                left_edge[0] > 0.99 && left_edge[2] < 0.01,
                "left edge bled at y={y}: {left_edge:?}"
            );
            assert!(
                right_edge[2] > 0.99 && right_edge[0] < 0.01,
                "right edge bled at y={y}: {right_edge:?}"
            );
        }
    }

    #[test]
    fn variance_denoise_reduces_noise_keeps_edge() {
        let w = 64;
        let h = 64;
        let mid = w / 2;
        let n = w * h;
        let sigma = 0.1_f32;
        let var_val = sigma * sigma;

        let mut clean = Vec::with_capacity(n);
        let mut beauty = Vec::with_capacity(n);
        let albedo = vec![[0.5, 0.5, 0.5]; n];
        let normal = vec![[0.0, 0.0, 1.0]; n];
        let depth = vec![5.0_f32; n];
        let variance = vec![var_val; n];

        let hash_u01 = |mut x: u32| -> f32 {
            x ^= x >> 16;
            x = x.wrapping_mul(0x85eb_ca6b);
            x ^= x >> 13;
            x = x.wrapping_mul(0xc2b2_ae35);
            x ^= x >> 16;
            (x >> 8) as f32 * (1.0 / 16_777_216.0)
        };

        for y in 0..h {
            for x in 0..w {
                let base = if x < mid { 0.2_f32 } else { 0.8_f32 };
                clean.push([base; 3]);
                let idx = (y * w + x) as u32;
                // Sum of 3 uniform [-0.5, 0.5] scaled so std dev is ~sigma (0.1).
                let u = (hash_u01(idx.wrapping_mul(3).wrapping_add(1))
                    + hash_u01(idx.wrapping_mul(3).wrapping_add(2))
                    + hash_u01(idx.wrapping_mul(3).wrapping_add(3))
                    - 1.5)
                    * (sigma * 2.0);
                let v = (base + u).max(0.0);
                beauty.push([v; 3]);
            }
        }

        let mse = |buf: &[[f32; 3]]| -> f32 {
            let mut sum = 0.0_f32;
            for (c, t) in buf.iter().zip(clean.iter()) {
                let d0 = c[0] - t[0];
                let d1 = c[1] - t[1];
                let d2 = c[2] - t[2];
                sum += d0 * d0 + d1 * d1 + d2 * d2;
            }
            sum / buf.len() as f32
        };

        let before = mse(&beauty);
        denoise_atrous_var(&mut beauty, &albedo, &normal, &depth, &variance, w, h, 5);
        let after = mse(&beauty);

        assert!(
            after <= before * 0.4,
            "expected >=60% MSE reduction: before={before}, after={after}"
        );

        let mut left_sum = 0.0_f32;
        let mut right_sum = 0.0_f32;
        let mut left_cnt = 0.0_f32;
        let mut right_cnt = 0.0_f32;
        for y in 0..h {
            for x in 0..w {
                let l = 0.2126 * beauty[y * w + x][0]
                    + 0.7152 * beauty[y * w + x][1]
                    + 0.0722 * beauty[y * w + x][2];
                if x < mid {
                    left_sum += l;
                    left_cnt += 1.0;
                } else {
                    right_sum += l;
                    right_cnt += 1.0;
                }
            }
        }
        let left_mean = left_sum / left_cnt;
        let right_mean = right_sum / right_cnt;
        assert!(
            (left_mean - 0.2).abs() <= 0.03,
            "left mean drifted: {left_mean}"
        );
        assert!(
            (right_mean - 0.8).abs() <= 0.03,
            "right mean drifted: {right_mean}"
        );
    }
}
