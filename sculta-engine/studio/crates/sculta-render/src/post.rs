//! Linear-light post-processing passes: half-resolution bloom and radial vignette.

use crate::color::luminance;

const BLUR_RADIUS: usize = 8;

fn gaussian_weights_r8() -> [f32; BLUR_RADIUS + 1] {
    let sigma = 4.0_f32;
    let inv_2s2 = 1.0 / (2.0 * sigma * sigma);
    let mut w = [0.0_f32; BLUR_RADIUS + 1];
    let mut sum = 0.0_f32;
    for (i, slot) in w.iter_mut().enumerate() {
        let d = i as f32;
        let val = (-d * d * inv_2s2).exp();
        *slot = val;
        sum += if i == 0 { val } else { 2.0 * val };
    }
    let inv_sum = 1.0 / sum;
    for slot in &mut w {
        *slot *= inv_sum;
    }
    w
}

fn clean_rgb(c: [f32; 3]) -> [f32; 3] {
    [
        if c[0].is_finite() { c[0].max(0.0) } else { 0.0 },
        if c[1].is_finite() { c[1].max(0.0) } else { 0.0 },
        if c[2].is_finite() { c[2].max(0.0) } else { 0.0 },
    ]
}

fn sample_bilinear(buf: &[[f32; 3]], w: usize, h: usize, fx: f32, fy: f32) -> [f32; 3] {
    let cx = fx.clamp(0.0, (w - 1) as f32);
    let cy = fy.clamp(0.0, (h - 1) as f32);
    let x0 = cx.floor() as usize;
    let y0 = cy.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = cx - x0 as f32;
    let ty = cy - y0 as f32;

    let c00 = buf[y0 * w + x0];
    let c10 = buf[y0 * w + x1];
    let c01 = buf[y1 * w + x0];
    let c11 = buf[y1 * w + x1];

    let mut out = [0.0_f32; 3];
    for ch in 0..3 {
        let top = c00[ch] + (c10[ch] - c00[ch]) * tx;
        let bot = c01[ch] + (c11[ch] - c01[ch]) * tx;
        out[ch] = top + (bot - top) * ty;
    }
    out
}

/// Applies thresholded HDR bloom using a half-resolution separable Gaussian blur (radius 8).
pub fn bloom(rgb_linear: &mut [[f32; 3]], w: usize, h: usize, threshold: f32, strength: f32) {
    if w == 0
        || h == 0
        || rgb_linear.len() != w * h
        || !strength.is_finite()
        || strength <= 0.0
    {
        return;
    }

    let thresh = if threshold.is_finite() {
        threshold.max(0.0)
    } else {
        0.0
    };

    let hw = w.div_ceil(2);
    let hh = h.div_ceil(2);
    let mut half_a = vec![[0.0_f32; 3]; hw * hh];

    // Bright-pass threshold + 2x2 box downsample into half-resolution buffer.
    for hy in 0..hh {
        for hx in 0..hw {
            let mut sum = [0.0_f32; 3];
            let mut count = 0_u32;
            for oy in 0..2 {
                let y = hy * 2 + oy;
                if y >= h {
                    continue;
                }
                for ox in 0..2 {
                    let x = hx * 2 + ox;
                    if x >= w {
                        continue;
                    }
                    let c = clean_rgb(rgb_linear[y * w + x]);
                    let lum = luminance(c);
                    if lum > thresh {
                        let scale = if lum > 1e-6 {
                            (lum - thresh) / lum
                        } else {
                            0.0
                        };
                        sum[0] += c[0] * scale;
                        sum[1] += c[1] * scale;
                        sum[2] += c[2] * scale;
                    }
                    count += 1;
                }
            }
            if count > 0 {
                let inv = 1.0 / count as f32;
                half_a[hy * hw + hx] = [sum[0] * inv, sum[1] * inv, sum[2] * inv];
            }
        }
    }

    let weights = gaussian_weights_r8();
    let mut half_b = vec![[0.0_f32; 3]; hw * hh];

    // Horizontal separable blur (radius 8, zero outside bounds).
    for y in 0..hh {
        let row_off = y * hw;
        for x in 0..hw {
            let mut acc = [
                half_a[row_off + x][0] * weights[0],
                half_a[row_off + x][1] * weights[0],
                half_a[row_off + x][2] * weights[0],
            ];
            for (k, &wt) in weights.iter().enumerate().skip(1) {
                if x >= k {
                    let c = half_a[row_off + x - k];
                    acc[0] += c[0] * wt;
                    acc[1] += c[1] * wt;
                    acc[2] += c[2] * wt;
                }
                if x + k < hw {
                    let c = half_a[row_off + x + k];
                    acc[0] += c[0] * wt;
                    acc[1] += c[1] * wt;
                    acc[2] += c[2] * wt;
                }
            }
            half_b[row_off + x] = acc;
        }
    }

    // Vertical separable blur (radius 8, zero outside bounds).
    for y in 0..hh {
        for x in 0..hw {
            let center = half_b[y * hw + x];
            let mut acc = [
                center[0] * weights[0],
                center[1] * weights[0],
                center[2] * weights[0],
            ];
            for (k, &wt) in weights.iter().enumerate().skip(1) {
                if y >= k {
                    let c = half_b[(y - k) * hw + x];
                    acc[0] += c[0] * wt;
                    acc[1] += c[1] * wt;
                    acc[2] += c[2] * wt;
                }
                if y + k < hh {
                    let c = half_b[(y + k) * hw + x];
                    acc[0] += c[0] * wt;
                    acc[1] += c[1] * wt;
                    acc[2] += c[2] * wt;
                }
            }
            half_a[y * hw + x] = acc;
        }
    }

    // Bilinear upsample and additive blend back into the full-resolution buffer.
    for y in 0..h {
        let fy = (y as f32 + 0.5) * 0.5 - 0.5;
        for x in 0..w {
            let fx = (x as f32 + 0.5) * 0.5 - 0.5;
            let b = sample_bilinear(&half_a, hw, hh, fx, fy);
            let px = &mut rgb_linear[y * w + x];
            px[0] += b[0] * strength;
            px[1] += b[1] * strength;
            px[2] += b[2] * strength;
        }
    }
}

/// Applies radial corner darkening (vignette) with `strength` in `[0, 1]`.
pub fn vignette(rgb: &mut [[f32; 3]], w: usize, h: usize, strength: f32) {
    if w == 0 || h == 0 || rgb.len() != w * h || !strength.is_finite() || strength <= 0.0 {
        return;
    }

    let s = strength.clamp(0.0, 1.0);
    let inv_w = 1.0 / w as f32;
    let inv_h = 1.0 / h as f32;

    for y in 0..h {
        let ny = (y as f32 + 0.5) * inv_h * 2.0 - 1.0;
        for x in 0..w {
            let nx = (x as f32 + 0.5) * inv_w * 2.0 - 1.0;
            let r2 = ((nx * nx + ny * ny) * 0.5).clamp(0.0, 1.0);
            let atten = (1.0 - s * r2).max(0.0);
            let px = &mut rgb[y * w + x];
            px[0] *= atten;
            px[1] *= atten;
            px[2] *= atten;
        }
    }
}

fn hash_u32(x: u32, y: u32, seed: u32) -> u32 {
    let mut h = x.wrapping_mul(0x9E37_79B9)
        ^ y.wrapping_mul(0x85EB_CA6B)
        ^ seed.wrapping_mul(0xC2B2_AE35);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846C_A68B);
    h ^= h >> 16;
    h
}

fn hash_to_unit_f32(h: u32) -> f32 {
    (h >> 8) as f32 * (1.0 / 16_777_215.0)
}

/// Applies deterministic shadow-weighted film grain to display-referred RGB values in `[0, 1]`.
pub fn film_grain(rgb: &mut [[f32; 3]], w: usize, h: usize, strength: f32, seed: u32) {
    let Some(total) = w.checked_mul(h) else {
        return;
    };
    if total == 0 || rgb.len() != total || !strength.is_finite() || strength <= 0.0 {
        return;
    }

    for y in 0..h {
        for x in 0..w {
            let n = hash_to_unit_f32(hash_u32(x as u32, y as u32, seed)) * 2.0 - 1.0;
            let px = &mut rgb[y * w + x];
            let luma = luminance(*px).clamp(0.0, 1.0);
            let delta = strength * n * (0.25 + 0.75 * (1.0 - luma));
            px[0] = (px[0] + delta).clamp(0.0, 1.0);
            px[1] = (px[1] + delta).clamp(0.0, 1.0);
            px[2] = (px[2] + delta).clamp(0.0, 1.0);
        }
    }
}

/// Quantizes a `[0, 1]` channel value to `u8` with ±1 LSB triangular-PDF dithering.
pub fn dither_to_u8(v: f32, x: usize, y: usize) -> u8 {
    let vc = if v.is_finite() { v } else { 0.0 };
    let u0 = hash_to_unit_f32(hash_u32(x as u32, y as u32, 0x1234_5678));
    let u1 = hash_to_unit_f32(hash_u32(x as u32, y as u32, 0x9ABC_DEF0));
    let d = u0 - u1;
    (vc * 255.0 + d).round().clamp(0.0, 255.0) as u8
}

/// Applies anamorphic horizontal bright-pass glare streaks in linear light.
pub fn glare_streaks(
    rgb_linear: &mut [[f32; 3]],
    w: usize,
    h: usize,
    threshold: f32,
    strength: f32,
    length: usize,
) {
    let Some(total) = w.checked_mul(h) else {
        return;
    };
    if total == 0
        || rgb_linear.len() != total
        || !strength.is_finite()
        || strength <= 0.0
        || length == 0
    {
        return;
    }

    let thresh = if threshold.is_finite() {
        threshold.max(0.0)
    } else {
        0.0
    };
    let decay = (1.0 - 1.0 / length.max(1) as f32).clamp(0.5, 0.995);
    // Normalize the bidirectional IIR accumulation: each direction's steady-state gain on a
    // constant input is `1 / (1 - decay)`, and the two passes sum to twice that. Scaling by
    // `(1 - decay) * 0.5` keeps a bright region at its own brightness instead of integrating it
    // up to `length` times brighter (which produced a solid bar instead of a translucent flare).
    let streak_norm = (1.0 - decay) * 0.5;

    let mut bright = vec![[0.0_f32; 3]; w];
    let mut streak = vec![[0.0_f32; 3]; w];

    for y in 0..h {
        let row_off = y * w;
        for x in 0..w {
            let c = clean_rgb(rgb_linear[row_off + x]);
            let lum = luminance(c);
            if lum > thresh {
                let scale = if lum > 1e-6 {
                    (lum - thresh) / lum
                } else {
                    0.0
                };
                bright[x] = [c[0] * scale, c[1] * scale, c[2] * scale];
            } else {
                bright[x] = [0.0, 0.0, 0.0];
            }
        }

        let mut acc_ltr = [0.0_f32; 3];
        for x in 0..w {
            for ch in 0..3 {
                acc_ltr[ch] = acc_ltr[ch] * decay + bright[x][ch];
                streak[x][ch] = acc_ltr[ch];
            }
        }

        let mut acc_rtl = [0.0_f32; 3];
        for x in (0..w).rev() {
            for ch in 0..3 {
                acc_rtl[ch] = acc_rtl[ch] * decay + bright[x][ch];
                streak[x][ch] += acc_rtl[ch];
                rgb_linear[row_off + x][ch] += strength * streak_norm * streak[x][ch];
            }
        }
    }
}

/// Applies radial lens distortion and chromatic dispersion matching Blender `CompositorNodeLensdist`.
pub fn lens_distortion(
    rgb: &mut [[f32; 3]],
    w: usize,
    h: usize,
    distortion: f32,
    dispersion: f32,
    fit: bool,
) {
    let Some(total) = w.checked_mul(h) else {
        return;
    };
    if total == 0 || rgb.len() != total {
        return;
    }
    let dist = if distortion.is_finite() {
        distortion
    } else {
        0.0
    };
    let disp = if dispersion.is_finite() {
        dispersion
    } else {
        0.0
    };
    if dist == 0.0 && disp == 0.0 {
        return;
    }

    let src = rgb.to_vec();
    let ks = [dist - disp, dist, dist + disp];
    let fit_scale = if fit {
        let max_k = ks[0].max(ks[1]).max(ks[2]);
        (1.0 + max_k * 2.0).max(1.0)
    } else {
        1.0
    };

    let inv_w = 1.0 / w as f32;
    let inv_h = 1.0 / h as f32;
    let wf = w as f32;
    let hf = h as f32;

    for y in 0..h {
        let ny = (y as f32 + 0.5) * inv_h * 2.0 - 1.0;
        for x in 0..w {
            let nx = (x as f32 + 0.5) * inv_w * 2.0 - 1.0;
            let r2 = nx * nx + ny * ny;
            let mut out = [0.0_f32; 3];
            for ch in 0..3 {
                let scale = (1.0 + ks[ch] * r2) / fit_scale;
                let sx = nx * scale;
                let sy = ny * scale;
                let fx = (sx + 1.0) * 0.5 * wf - 0.5;
                let fy = (sy + 1.0) * 0.5 * hf - 0.5;
                out[ch] = sample_bilinear(&src, w, h, fx, fy)[ch];
            }
            rgb[y * w + x] = out;
        }
    }
}

/// Applies Lift/Gamma/Gain color balance and Rec.709 luminance saturation in linear light.
pub fn color_grade(
    rgb_linear: &mut [[f32; 3]],
    lift: [f32; 3],
    gamma: [f32; 3],
    gain: [f32; 3],
    saturation: f32,
) {
    let sat = if saturation.is_finite() {
        saturation.max(0.0)
    } else {
        1.0
    };
    let sat_is_identity = (sat - 1.0).abs() <= 1e-6;

    for px in rgb_linear.iter_mut() {
        let mut graded = [0.0_f32; 3];
        for ch in 0..3 {
            let c = if px[ch].is_finite() { px[ch] } else { 0.0 };
            let gn = if gain[ch].is_finite() { gain[ch] } else { 1.0 };
            let lf = if lift[ch].is_finite() { lift[ch] } else { 0.0 };
            let gm = if gamma[ch].is_finite() {
                gamma[ch].max(1e-4)
            } else {
                1.0
            };
            let v = (c * gn + lf).max(0.0);
            graded[ch] = if (gm - 1.0).abs() > 1e-6 {
                v.powf(1.0 / gm)
            } else {
                v
            };
        }

        if sat_is_identity {
            *px = graded;
        } else {
            let luma = luminance(graded);
            *px = [
                (luma + (graded[0] - luma) * sat).max(0.0),
                (luma + (graded[1] - luma) * sat).max(0.0),
                (luma + (graded[2] - luma) * sat).max(0.0),
            ];
        }
    }
}

/// Applies linear or quadratic mist haze to covered geometry (`depth > 0` and finite), skipping sky.
#[allow(clippy::too_many_arguments)]
pub fn mist_haze(
    rgb_linear: &mut [[f32; 3]],
    depth: &[f32],
    w: usize,
    h: usize,
    start: f32,
    depth_range: f32,
    color: [f32; 3],
    quadratic: bool,
) {
    let Some(total) = w.checked_mul(h) else {
        return;
    };
    if total == 0 || rgb_linear.len() != total || depth.len() != total {
        return;
    }

    let start_d = if start.is_finite() { start } else { 0.0 };
    let range = if depth_range.is_finite() {
        depth_range.max(1e-4)
    } else {
        1e-4
    };

    for (px, &d) in rgb_linear.iter_mut().zip(depth.iter()) {
        if !d.is_finite() || d <= 0.0 {
            continue;
        }
        let t = ((d - start_d) / range).clamp(0.0, 1.0);
        let f = if quadratic { t * t } else { t };
        for ch in 0..3 {
            px[ch] += (color[ch] - px[ch]) * f;
        }
    }
}

/// Screen-space AOV outline pass parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutlineOpts {
    /// Outline stroke width in pixels (`<= 0.0` disables the pass).
    pub width_px: f32,
    /// Relative depth discontinuity threshold (`> 0.0` enables depth edges).
    pub depth_thresh: f32,
    /// Normal dot-product discontinuity threshold (`> 0.0` enables normal crease edges).
    pub normal_thresh: f32,
    /// When `true`, object ID changes (including foreground/background silhouettes) trigger edges.
    pub id_edges: bool,
    /// Optional fixed linear RGB ink color; `None` darkens surface albedo by `darken_albedo`.
    pub color: Option<[f32; 3]>,
    /// Multiplier applied to surface albedo when `color` is `None`.
    pub darken_albedo: f32,
}

impl Default for OutlineOpts {
    fn default() -> Self {
        Self {
            width_px: 2.0,
            depth_thresh: 0.05,
            normal_thresh: 0.35,
            id_edges: true,
            color: None,
            darken_albedo: 0.25,
        }
    }
}

/// Applies a screen-space Roberts-cross AOV outline pass to `rgb_linear`.
pub fn apply_outline(
    rgb_linear: &mut [[f32; 3]],
    depth: &[f32],
    normal: &[[f32; 3]],
    object_id: &[u32],
    albedo: &[[f32; 3]],
    w: usize,
    h: usize,
    opts: &OutlineOpts,
) {
    let Some(total) = w.checked_mul(h) else {
        return;
    };
    if w < 2
        || h < 2
        || !opts.width_px.is_finite()
        || opts.width_px <= 0.0
        || rgb_linear.len() != total
        || depth.len() != total
        || normal.len() != total
        || object_id.len() != total
        || albedo.len() != total
    {
        return;
    }

    let check_depth = opts.depth_thresh.is_finite() && opts.depth_thresh > 0.0;
    let check_normal = opts.normal_thresh.is_finite() && opts.normal_thresh > 0.0;

    let pair_is_edge = |a: usize, b: usize| -> bool {
        let oa = object_id[a];
        let ob = object_id[b];
        if opts.id_edges && oa != ob {
            return true;
        }
        if oa != 0 && ob != 0 {
            if check_depth {
                let da = depth[a];
                let db = depth[b];
                if da.is_finite()
                    && db.is_finite()
                    && da > 0.0
                    && db > 0.0
                    && (da - db).abs() / da.min(db).max(1e-4) > opts.depth_thresh
                {
                    return true;
                }
            }
            if check_normal {
                let na = normal[a];
                let nb = normal[b];
                let d = na[0] * nb[0] + na[1] * nb[1] + na[2] * nb[2];
                if (1.0 - d) > opts.normal_thresh {
                    return true;
                }
            }
        }
        false
    };

    let mut edge = vec![false; total];
    for y in 0..h - 1 {
        let row = y * w;
        let next_row = (y + 1) * w;
        for x in 0..w - 1 {
            if pair_is_edge(row + x, next_row + x + 1) || pair_is_edge(row + x + 1, next_row + x) {
                edge[row + x] = true;
            }
        }
    }

    let r = ((opts.width_px - 1.0) * 0.5).round().clamp(0.0, 6.0) as isize;
    let dilated = if r == 0 {
        edge
    } else {
        let mut out = vec![false; total];
        for y in 0..h {
            for x in 0..w {
                if !edge[y * w + x] {
                    continue;
                }
                for dy in -r..=r {
                    let ny = y as isize + dy;
                    if ny < 0 || ny >= h as isize {
                        continue;
                    }
                    for dx in -r..=r {
                        if r >= 2 && dx * dx + dy * dy > r * r {
                            continue;
                        }
                        let nx = x as isize + dx;
                        if nx < 0 || nx >= w as isize {
                            continue;
                        }
                        out[ny as usize * w + nx as usize] = true;
                    }
                }
            }
        }
        out
    };

    let darken = if opts.darken_albedo.is_finite() {
        opts.darken_albedo.clamp(0.0, 1.0)
    } else {
        0.25
    };
    let search_r = r.max(1);

    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if !dilated[i] {
                continue;
            }
            let ink = if let Some(c) = opts.color {
                c
            } else if object_id[i] != 0 {
                let a = albedo[i];
                [a[0] * darken, a[1] * darken, a[2] * darken]
            } else {
                let mut best_d2 = isize::MAX;
                let mut best_albedo = [0.0_f32; 3];
                for dy in -search_r..=search_r {
                    let ny = y as isize + dy;
                    if ny < 0 || ny >= h as isize {
                        continue;
                    }
                    for dx in -search_r..=search_r {
                        if search_r >= 2 && dx * dx + dy * dy > search_r * search_r {
                            continue;
                        }
                        let nx = x as isize + dx;
                        if nx < 0 || nx >= w as isize {
                            continue;
                        }
                        let ni = ny as usize * w + nx as usize;
                        if object_id[ni] != 0 {
                            let d2 = dx * dx + dy * dy;
                            if d2 < best_d2 {
                                best_d2 = d2;
                                best_albedo = albedo[ni];
                            }
                        }
                    }
                }
                [
                    best_albedo[0] * darken,
                    best_albedo[1] * darken,
                    best_albedo[2] * darken,
                ]
            };
            rgb_linear[i] = ink;
        }
    }
}

/// Parsed Adobe `.cube` 3D LUT.
#[derive(Debug, Clone, PartialEq)]
pub struct CubeLut {
    pub size: usize,
    pub data: Vec<[f32; 3]>,
}

/// Parses an Adobe `.cube` 3D LUT from text.
pub fn parse_cube_lut(text: &str) -> Result<CubeLut, String> {
    let mut size: Option<usize> = None;
    let mut data: Vec<[f32; 3]> = Vec::new();

    for (line_idx, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(first) = parts.next() else {
            continue;
        };
        if first.eq_ignore_ascii_case("TITLE")
            || first.eq_ignore_ascii_case("DOMAIN_MIN")
            || first.eq_ignore_ascii_case("DOMAIN_MAX")
        {
            continue;
        }
        if first.eq_ignore_ascii_case("LUT_3D_SIZE") {
            if size.is_some() {
                return Err(format!("duplicate LUT_3D_SIZE at line {}", line_idx + 1));
            }
            let n_str = parts
                .next()
                .ok_or_else(|| format!("missing LUT_3D_SIZE value at line {}", line_idx + 1))?;
            let n: usize = n_str
                .parse()
                .map_err(|_| format!("invalid LUT_3D_SIZE '{n_str}' at line {}", line_idx + 1))?;
            if !(2..=128).contains(&n) {
                return Err(format!(
                    "LUT_3D_SIZE must be in 2..=128, got {n} at line {}",
                    line_idx + 1
                ));
            }
            size = Some(n);
            data.reserve(n * n * n);
            continue;
        }

        let r: f32 = first
            .parse()
            .map_err(|_| format!("invalid LUT entry '{first}' at line {}", line_idx + 1))?;
        let g_str = parts
            .next()
            .ok_or_else(|| format!("incomplete LUT RGB triple at line {}", line_idx + 1))?;
        let b_str = parts
            .next()
            .ok_or_else(|| format!("incomplete LUT RGB triple at line {}", line_idx + 1))?;
        if parts.next().is_some() {
            return Err(format!("unexpected extra token at line {}", line_idx + 1));
        }
        let g: f32 = g_str
            .parse()
            .map_err(|_| format!("invalid LUT entry '{g_str}' at line {}", line_idx + 1))?;
        let b: f32 = b_str
            .parse()
            .map_err(|_| format!("invalid LUT entry '{b_str}' at line {}", line_idx + 1))?;
        if !r.is_finite() || !g.is_finite() || !b.is_finite() {
            return Err(format!("non-finite LUT entry at line {}", line_idx + 1));
        }
        data.push([r, g, b]);
    }

    let size = size.ok_or_else(|| "missing LUT_3D_SIZE header".to_string())?;
    let expected = size * size * size;
    if data.len() != expected {
        return Err(format!(
            "expected {expected} LUT entries for size {size}, got {}",
            data.len()
        ));
    }
    Ok(CubeLut { size, data })
}

impl CubeLut {
    /// Trilinearly samples the 3D LUT at display sRGB `rgb` in `[0, 1]`.
    pub fn sample(&self, rgb: [f32; 3]) -> [f32; 3] {
        let clamp01 = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        let r_in = clamp01(rgb[0]);
        let g_in = clamp01(rgb[1]);
        let b_in = clamp01(rgb[2]);

        let n = self.size;
        if n < 2 || self.data.len() != n * n * n {
            return [r_in, g_in, b_in];
        }

        let max_i = (n - 1) as f32;
        let rf = r_in * max_i;
        let gf = g_in * max_i;
        let bf = b_in * max_i;

        let r0 = (rf.floor() as usize).min(n - 1);
        let g0 = (gf.floor() as usize).min(n - 1);
        let b0 = (bf.floor() as usize).min(n - 1);
        let r1 = (r0 + 1).min(n - 1);
        let g1 = (g0 + 1).min(n - 1);
        let b1 = (b0 + 1).min(n - 1);

        let tr = rf - r0 as f32;
        let tg = gf - g0 as f32;
        let tb = bf - b0 as f32;

        let at = |ri: usize, gi: usize, bi: usize| -> [f32; 3] {
            self.data[(bi * n + gi) * n + ri]
        };

        let c000 = at(r0, g0, b0);
        let c100 = at(r1, g0, b0);
        let c010 = at(r0, g1, b0);
        let c110 = at(r1, g1, b0);
        let c001 = at(r0, g0, b1);
        let c101 = at(r1, g0, b1);
        let c011 = at(r0, g1, b1);
        let c111 = at(r1, g1, b1);

        let mut out = [0.0_f32; 3];
        for ch in 0..3 {
            let c00 = c000[ch] + (c100[ch] - c000[ch]) * tr;
            let c10 = c010[ch] + (c110[ch] - c010[ch]) * tr;
            let c01 = c001[ch] + (c101[ch] - c001[ch]) * tr;
            let c11 = c011[ch] + (c111[ch] - c011[ch]) * tr;
            let c0 = c00 + (c10 - c00) * tg;
            let c1 = c01 + (c11 - c01) * tg;
            out[ch] = clamp01(c0 + (c1 - c0) * tb);
        }
        out
    }
}

/// Non-photorealistic and stylization post-processing options.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StylizeOpts {
    pub kuwahara_radius: u32,
    pub tilt_shift: Option<(f32, f32, f32)>,
    pub pixelate: Option<(u32, f32)>,
    pub posterize_levels: u32,
    pub palette: Vec<[f32; 3]>,
    pub halftone: Option<(f32, bool)>,
    pub lut: Option<CubeLut>,
}

impl StylizeOpts {
    /// Returns `true` when no stylize passes are configured.
    pub fn is_empty(&self) -> bool {
        self.kuwahara_radius == 0
            && self.tilt_shift.is_none()
            && self.pixelate.is_none()
            && self.posterize_levels == 0
            && self.palette.is_empty()
            && self.halftone.is_none()
            && self.lut.is_none()
    }
}

/// Applies pre-tonemap linear-light stylization passes (Kuwahara filter).
pub fn apply_stylize_pre_tonemap(
    rgb_linear: &mut [[f32; 3]],
    w: usize,
    h: usize,
    opts: &StylizeOpts,
) {
    let Some(total) = w.checked_mul(h) else {
        return;
    };
    if total == 0 || rgb_linear.len() != total {
        return;
    }

    if opts.kuwahara_radius >= 1 {
        let r = opts.kuwahara_radius.min(6) as isize;
        let src = rgb_linear.to_vec();
        let wi = w as isize;
        let hi = h as isize;
        let quadrants: [(isize, isize, isize, isize); 4] = [
            (-r, 0, -r, 0),
            (0, r, -r, 0),
            (-r, 0, 0, r),
            (0, r, 0, r),
        ];

        for y in 0..hi {
            for x in 0..wi {
                let mut best_var = f32::INFINITY;
                let mut best_mean = [0.0_f32; 3];
                for &(dx0, dx1, dy0, dy1) in &quadrants {
                    let mut sum_rgb = [0.0_f32; 3];
                    let mut sum_lum = 0.0_f32;
                    let mut sum_lum2 = 0.0_f32;
                    let mut count = 0_u32;
                    for dy in dy0..=dy1 {
                        let ny = y + dy;
                        if ny < 0 || ny >= hi {
                            continue;
                        }
                        let row_off = ny as usize * w;
                        for dx in dx0..=dx1 {
                            let nx = x + dx;
                            if nx < 0 || nx >= wi {
                                continue;
                            }
                            let c = clean_rgb(src[row_off + nx as usize]);
                            let lum = luminance(c);
                            sum_rgb[0] += c[0];
                            sum_rgb[1] += c[1];
                            sum_rgb[2] += c[2];
                            sum_lum += lum;
                            sum_lum2 += lum * lum;
                            count += 1;
                        }
                    }
                    if count > 0 {
                        let inv = 1.0 / count as f32;
                        let mean_lum = sum_lum * inv;
                        let var = (sum_lum2 * inv - mean_lum * mean_lum).max(0.0);
                        if var < best_var {
                            best_var = var;
                            best_mean = [sum_rgb[0] * inv, sum_rgb[1] * inv, sum_rgb[2] * inv];
                        }
                    }
                }
                rgb_linear[y as usize * w + x as usize] = best_mean;
            }
        }
    }
}

fn clamp01_rgb(c: [f32; 3]) -> [f32; 3] {
    [
        if c[0].is_finite() { c[0].clamp(0.0, 1.0) } else { 0.0 },
        if c[1].is_finite() { c[1].clamp(0.0, 1.0) } else { 0.0 },
        if c[2].is_finite() { c[2].clamp(0.0, 1.0) } else { 0.0 },
    ]
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn halftone_dot(x: f32, y: f32, freq: f32, angle_deg: f32, ink_val: f32) -> f32 {
    let val = if ink_val.is_finite() {
        ink_val.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if val <= 1e-6 {
        return 0.0;
    }
    let (s, c) = angle_deg.to_radians().sin_cos();
    let u = x * c + y * s;
    let v = -x * s + y * c;
    let fx = u.rem_euclid(freq) / freq - 0.5;
    let fy = v.rem_euclid(freq) / freq - 0.5;
    let dist = (fx * fx + fy * fy).sqrt();
    let radius = 0.7 * val.sqrt();
    if dist <= radius {
        1.0
    } else {
        0.0
    }
}

/// Applies post-tonemap display-sRGB stylization passes in order:
/// `lut` -> `tilt_shift` -> `pixelate` -> `posterize` -> `palette` -> `halftone`.
pub fn apply_stylize_post_tonemap(
    srgb: &mut [[f32; 3]],
    w: usize,
    h: usize,
    opts: &StylizeOpts,
) {
    let Some(total) = w.checked_mul(h) else {
        return;
    };
    if total == 0 || srgb.len() != total {
        return;
    }

    for px in srgb.iter_mut() {
        *px = clamp01_rgb(*px);
    }

    if let Some(lut) = &opts.lut {
        for px in srgb.iter_mut() {
            *px = lut.sample(*px);
        }
    }

    if let Some((band, blur_px, sat)) = opts.tilt_shift {
        let band = if band.is_finite() {
            band.clamp(0.0, 0.5)
        } else {
            0.2
        };
        let blur_px = if blur_px.is_finite() {
            blur_px.clamp(0.0, 64.0)
        } else {
            0.0
        };
        let sat = if sat.is_finite() {
            sat.clamp(0.0, 4.0)
        } else {
            1.0
        };

        if blur_px > 0.0 {
            let mut radii = vec![0_usize; h];
            for (y, slot) in radii.iter_mut().enumerate() {
                let ny = ((y as f32 + 0.5) / h as f32 - 0.5).abs();
                *slot = (smoothstep(band, band + 0.25, ny) * blur_px).round() as usize;
            }

            let mut horiz = vec![[0.0_f32; 3]; total];
            let mut prefix = vec![[0.0_f32; 3]; w + 1];
            for y in 0..h {
                let row_off = y * w;
                let r = radii[y];
                if r == 0 {
                    horiz[row_off..row_off + w].copy_from_slice(&srgb[row_off..row_off + w]);
                    continue;
                }
                prefix[0] = [0.0, 0.0, 0.0];
                for x in 0..w {
                    let c = srgb[row_off + x];
                    prefix[x + 1] = [
                        prefix[x][0] + c[0],
                        prefix[x][1] + c[1],
                        prefix[x][2] + c[2],
                    ];
                }
                for x in 0..w {
                    let x0 = x.saturating_sub(r);
                    let x1 = (x + r).min(w - 1);
                    let inv = 1.0 / (x1 - x0 + 1) as f32;
                    horiz[row_off + x] = [
                        (prefix[x1 + 1][0] - prefix[x0][0]) * inv,
                        (prefix[x1 + 1][1] - prefix[x0][1]) * inv,
                        (prefix[x1 + 1][2] - prefix[x0][2]) * inv,
                    ];
                }
            }

            let mut col_prefix = vec![[0.0_f32; 3]; h + 1];
            for x in 0..w {
                col_prefix[0] = [0.0, 0.0, 0.0];
                for y in 0..h {
                    let c = horiz[y * w + x];
                    col_prefix[y + 1] = [
                        col_prefix[y][0] + c[0],
                        col_prefix[y][1] + c[1],
                        col_prefix[y][2] + c[2],
                    ];
                }
                for y in 0..h {
                    let r = radii[y];
                    if r == 0 {
                        srgb[y * w + x] = clamp01_rgb(horiz[y * w + x]);
                    } else {
                        let y0 = y.saturating_sub(r);
                        let y1 = (y + r).min(h - 1);
                        let inv = 1.0 / (y1 - y0 + 1) as f32;
                        srgb[y * w + x] = clamp01_rgb([
                            (col_prefix[y1 + 1][0] - col_prefix[y0][0]) * inv,
                            (col_prefix[y1 + 1][1] - col_prefix[y0][1]) * inv,
                            (col_prefix[y1 + 1][2] - col_prefix[y0][2]) * inv,
                        ]);
                    }
                }
            }
        }

        if (sat - 1.0).abs() > 1e-6 {
            for px in srgb.iter_mut() {
                let l = luminance(*px);
                *px = clamp01_rgb([
                    l + (px[0] - l) * sat,
                    l + (px[1] - l) * sat,
                    l + (px[2] - l) * sat,
                ]);
            }
        }
    }

    if let Some((scale, dither)) = opts.pixelate {
        if scale >= 2 {
            const BAYER4: [[f32; 4]; 4] = [
                [0.0, 8.0, 2.0, 10.0],
                [12.0, 4.0, 14.0, 6.0],
                [3.0, 11.0, 1.0, 9.0],
                [15.0, 7.0, 13.0, 5.0],
            ];
            let s = scale as usize;
            let d = if dither.is_finite() {
                dither.clamp(0.0, 0.5)
            } else {
                0.0
            };
            let mut y0 = 0;
            while y0 < h {
                let y1 = (y0 + s).min(h);
                let mut x0 = 0;
                while x0 < w {
                    let x1 = (x0 + s).min(w);
                    let mut sum = [0.0_f32; 3];
                    let mut count = 0_u32;
                    for y in y0..y1 {
                        let row = y * w;
                        for x in x0..x1 {
                            let c = srgb[row + x];
                            sum[0] += c[0];
                            sum[1] += c[1];
                            sum[2] += c[2];
                            count += 1;
                        }
                    }
                    let inv = 1.0 / count.max(1) as f32;
                    let avg = [sum[0] * inv, sum[1] * inv, sum[2] * inv];
                    for y in y0..y1 {
                        let row = y * w;
                        for x in x0..x1 {
                            let b = (BAYER4[y % 4][x % 4] / 16.0 - 0.5) * d;
                            srgb[row + x] = clamp01_rgb([avg[0] + b, avg[1] + b, avg[2] + b]);
                        }
                    }
                    x0 = x1;
                }
                y0 = y1;
            }
        }
    }

    if opts.posterize_levels >= 2 {
        let steps = (opts.posterize_levels.clamp(2, 32) - 1) as f32;
        for px in srgb.iter_mut() {
            *px = clamp01_rgb([
                (px[0] * steps).round() / steps,
                (px[1] * steps).round() / steps,
                (px[2] * steps).round() / steps,
            ]);
        }
    }

    if !opts.palette.is_empty() {
        for px in srgb.iter_mut() {
            let c = *px;
            let mut best = opts.palette[0];
            let mut best_d2 = f32::INFINITY;
            for &p in &opts.palette {
                let p = clamp01_rgb(p);
                let dr = c[0] - p[0];
                let dg = c[1] - p[1];
                let db = c[2] - p[2];
                let d2 = dr * dr + dg * dg + db * db;
                if d2 < best_d2 {
                    best_d2 = d2;
                    best = p;
                }
            }
            *px = best;
        }
    }

    if let Some((freq_px, cmyk)) = opts.halftone {
        if freq_px.is_finite() && freq_px >= 2.0 {
            for y in 0..h {
                let py = y as f32 + 0.5;
                let row = y * w;
                for x in 0..w {
                    let px_x = x as f32 + 0.5;
                    let c = srgb[row + x];
                    srgb[row + x] = if cmyk {
                        let k = (1.0 - c[0].max(c[1]).max(c[2])).clamp(0.0, 1.0);
                        let (cyan, mag, yel) = if k >= 1.0 - 1e-6 {
                            (0.0, 0.0, 0.0)
                        } else {
                            let inv = 1.0 / (1.0 - k);
                            (
                                ((1.0 - c[0] - k) * inv).clamp(0.0, 1.0),
                                ((1.0 - c[1] - k) * inv).clamp(0.0, 1.0),
                                ((1.0 - c[2] - k) * inv).clamp(0.0, 1.0),
                            )
                        };
                        let dc = halftone_dot(px_x, py, freq_px, 15.0, cyan);
                        let dm = halftone_dot(px_x, py, freq_px, 75.0, mag);
                        let dy = halftone_dot(px_x, py, freq_px, 0.0, yel);
                        let dk = halftone_dot(px_x, py, freq_px, 45.0, k);
                        clamp01_rgb([
                            (1.0 - dc) * (1.0 - dk),
                            (1.0 - dm) * (1.0 - dk),
                            (1.0 - dy) * (1.0 - dk),
                        ])
                    } else {
                        let lum = luminance(c).clamp(0.0, 1.0);
                        let ink = halftone_dot(px_x, py, freq_px, 45.0, 1.0 - lum);
                        let v = (1.0 - ink).clamp(0.0, 1.0);
                        [v, v, v]
                    };
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        apply_outline, apply_stylize_post_tonemap, apply_stylize_pre_tonemap, bloom, color_grade,
        dither_to_u8, film_grain, glare_streaks, lens_distortion, mist_haze, parse_cube_lut,
        vignette, OutlineOpts, StylizeOpts,
    };

    #[test]
    fn bloom_spreads_bright_pixel_and_preserves_black() {
        let w = 32;
        let h = 32;

        let mut black = vec![[0.0_f32; 3]; w * h];
        bloom(&mut black, w, h, 1.0, 0.5);
        for px in &black {
            assert_eq!(*px, [0.0, 0.0, 0.0]);
        }

        let mut img = vec![[0.0_f32; 3]; w * h];
        let cx = 16;
        let cy = 16;
        img[cy * w + cx] = [20.0, 20.0, 20.0];
        bloom(&mut img, w, h, 1.0, 0.5);

        let neighbor = img[cy * w + (cx + 2)];
        let far_neighbor = img[cy * w + (cx + 6)];
        assert!(
            neighbor[0] > 0.0 && neighbor[1] > 0.0 && neighbor[2] > 0.0,
            "expected energy spread to neighbor, got {neighbor:?}"
        );
        assert!(
            far_neighbor[0] > 0.0 && neighbor[0] > far_neighbor[0],
            "expected radial falloff, near={neighbor:?} far={far_neighbor:?}"
        );
    }

    #[test]
    fn bloom_is_deterministic() {
        let w = 24;
        let h = 24;
        let mut init = vec![[0.1_f32; 3]; w * h];
        init[12 * w + 12] = [12.0, 6.0, 3.0];

        let mut a = init.clone();
        let mut b = init;
        bloom(&mut a, w, h, 1.0, 0.4);
        bloom(&mut b, w, h, 1.0, 0.4);

        for (pa, pb) in a.iter().zip(b.iter()) {
            for ch in 0..3 {
                assert_eq!(pa[ch].to_bits(), pb[ch].to_bits());
            }
        }
    }

    #[test]
    fn vignette_darkens_corners_more_than_center() {
        let w = 16;
        let h = 16;
        let mut img = vec![[1.0_f32; 3]; w * h];
        vignette(&mut img, w, h, 0.6);
        let center = img[8 * w + 8][0];
        let corner = img[0][0];
        assert!(center > corner, "center={center}, corner={corner}");
        assert!(center > 0.95);
    }

    #[test]
    fn film_grain_is_deterministic_and_bounded() {
        let w = 16;
        let h = 16;
        let init = vec![[0.2_f32, 0.4, 0.6]; w * h];
        let mut a = init.clone();
        let mut b = init;
        film_grain(&mut a, w, h, 0.1, 42);
        film_grain(&mut b, w, h, 0.1, 42);

        let mut any_changed = false;
        for (pa, pb) in a.iter().zip(b.iter()) {
            for ch in 0..3 {
                assert_eq!(pa[ch].to_bits(), pb[ch].to_bits());
                assert!((0.0..=1.0).contains(&pa[ch]));
                if (pa[ch] - [0.2, 0.4, 0.6][ch]).abs() > 1e-6 {
                    any_changed = true;
                }
            }
        }
        assert!(any_changed, "expected film_grain to modify pixels");
    }

    #[test]
    fn film_grain_zero_is_noop() {
        let w = 8;
        let h = 8;
        let orig = vec![[0.3_f32, 0.5, 0.7]; w * h];
        let mut img = orig.clone();
        film_grain(&mut img, w, h, 0.0, 7);
        assert_eq!(img, orig);
    }

    #[test]
    fn dither_mean_is_unbiased() {
        let w = 64;
        let h = 64;
        let v = 100.4_f32 / 255.0;
        let mut sum = 0_u64;
        for y in 0..h {
            for x in 0..w {
                sum += u64::from(dither_to_u8(v, x, y));
            }
        }
        let mean = sum as f64 / (w * h) as f64;
        assert!(
            (mean - 100.4).abs() < 0.1,
            "expected mean within 0.1 of 100.4, got {mean}"
        );
    }

    #[test]
    fn glare_streaks_spreads_horizontally_only() {
        let w = 21;
        let h = 9;
        let mut img = vec![[0.0_f32; 3]; w * h];
        let cx = 10;
        let cy = 4;
        img[cy * w + cx] = [10.0, 10.0, 10.0];

        glare_streaks(&mut img, w, h, 1.0, 0.5, 8);

        assert!(img[cy * w + (cx + 4)][0] > 0.0);
        assert!(img[cy * w + (cx - 4)][0] > 0.0);
        assert_eq!(img[(cy - 1) * w + cx], [0.0, 0.0, 0.0]);
        assert_eq!(img[(cy + 1) * w + cx], [0.0, 0.0, 0.0]);
        // Normalized accumulation keeps the added flare bounded near `strength * (1 - decay) *
        // bright` (~0.56 here); the old unnormalized IIR added 9.0 at the emitter pixel.
        let added = img[cy * w + cx][0] - 10.0;
        assert!(
            added > 0.0 && added < 1.0,
            "expected normalized bounded glare contribution, got {added}"
        );
    }

    #[test]
    fn lens_distortion_separates_rgb_channels() {
        let w = 32;
        let h = 32;
        let mut img = vec![[0.0_f32; 3]; w * h];
        // White vertical bar at x = 6 (off-center so dispersion shifts R/G/B differently).
        for y in 0..h {
            img[y * w + 6] = [1.0, 1.0, 1.0];
        }
        lens_distortion(&mut img, w, h, 0.0, 0.15, false);

        let mut max_diff = 0.0_f32;
        for px in &img {
            let diff = (px[0] - px[2]).abs();
            if diff > max_diff {
                max_diff = diff;
            }
        }
        assert!(
            max_diff > 0.05,
            "expected chromatic dispersion to separate R and B channels, max_diff={max_diff}"
        );
    }

    #[test]
    fn color_grade_identity_is_noop_and_gain_scales() {
        let orig = vec![[0.2_f32, 0.4, 0.6], [0.8, 0.1, 0.3]];
        let mut id = orig.clone();
        color_grade(&mut id, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [1.0, 1.0, 1.0], 1.0);
        assert_eq!(id, orig);

        let mut scaled = orig.clone();
        color_grade(
            &mut scaled,
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [2.0, 1.0, 0.5],
            1.0,
        );
        assert!((scaled[0][0] - 0.4).abs() < 1e-6);
        assert!((scaled[0][1] - 0.4).abs() < 1e-6);
        assert!((scaled[0][2] - 0.3).abs() < 1e-6);
    }

    #[test]
    fn mist_haze_skips_sky_and_blends_far_geometry() {
        let w = 4;
        let h = 1;
        let mut img = vec![[0.1_f32, 0.2, 0.3]; w * h];
        // Pixel 0: sky (inf), Pixel 1: sky (<= 0), Pixel 2: near (before start), Pixel 3: far (beyond start + range)
        let depth = [f32::INFINITY, 0.0, 5.0, 30.0];
        let haze_color = [0.8, 0.85, 0.9];

        mist_haze(&mut img, &depth, w, h, 10.0, 10.0, haze_color, false);

        assert_eq!(img[0], [0.1, 0.2, 0.3]);
        assert_eq!(img[1], [0.1, 0.2, 0.3]);
        assert_eq!(img[2], [0.1, 0.2, 0.3]);
        assert_eq!(img[3], haze_color);
    }

    #[test]
    fn outline_draws_silhouette_and_crease_edges() {
        let w = 16;
        let h = 16;
        let bg_rgb = [0.8_f32, 0.8, 0.8];
        let obj_rgb = [0.8_f32, 0.4, 0.2];
        let mut rgb = vec![bg_rgb; w * h];
        let mut depth = vec![1.0_f32; w * h];
        let mut normal = vec![[0.0_f32, 0.0, 0.0]; w * h];
        let mut obj_id = vec![0_u32; w * h];
        let mut albedo = vec![[0.0_f32, 0.0, 0.0]; w * h];

        for y in 3..13 {
            for x in 3..13 {
                let i = y * w + x;
                rgb[i] = obj_rgb;
                albedo[i] = obj_rgb;
                depth[i] = 0.5;
                obj_id[i] = 1;
                normal[i] = if x < 8 {
                    [0.0, 0.0, 1.0]
                } else {
                    [1.0, 0.0, 0.0]
                };
            }
        }

        // width_px <= 0.0 must be a complete no-op.
        let mut noop_rgb = rgb.clone();
        apply_outline(
            &mut noop_rgb,
            &depth,
            &normal,
            &obj_id,
            &albedo,
            w,
            h,
            &OutlineOpts {
                width_px: 0.0,
                ..OutlineOpts::default()
            },
        );
        assert_eq!(noop_rgb, rgb);

        apply_outline(
            &mut rgb,
            &depth,
            &normal,
            &obj_id,
            &albedo,
            w,
            h,
            &OutlineOpts::default(),
        );

        let expected_ink = [obj_rgb[0] * 0.25, obj_rgb[1] * 0.25, obj_rgb[2] * 0.25];
        // Silhouette edge at (3, 8) and (2, 8) should be darkened.
        assert_eq!(rgb[8 * w + 3], expected_ink);
        assert_eq!(rgb[8 * w + 2], expected_ink);
        // 90-degree normal crease at (7, 8) and (8, 8) should be darkened.
        assert_eq!(rgb[8 * w + 7], expected_ink);
        assert_eq!(rgb[8 * w + 8], expected_ink);
        // Flat interior pixels far from silhouette and crease should be untouched.
        assert_eq!(rgb[8 * w + 5], obj_rgb);
        assert_eq!(rgb[8 * w + 10], obj_rgb);
        // Distant background pixel should be untouched.
        assert_eq!(rgb[0], bg_rgb);
    }

    #[test]
    fn stylize_posterize_palette_pixelate_kuwahara_halftone_and_lut() {
        // 1. Identity 2x2x2 .cube LUT preserves RGB.
        let cube_text = "\
# Comment line
TITLE \"Identity 2x2x2\"
DOMAIN_MIN 0.0 0.0 0.0
DOMAIN_MAX 1.0 1.0 1.0
LUT_3D_SIZE 2
0.0 0.0 0.0
1.0 0.0 0.0
0.0 1.0 0.0
1.0 1.0 0.0
0.0 0.0 1.0
1.0 0.0 1.0
0.0 1.0 1.0
1.0 1.0 1.0
";
        let lut = parse_cube_lut(cube_text).expect("parse identity lut");
        assert_eq!(lut.size, 2);
        for &c in &[
            [0.0, 0.0, 0.0],
            [0.25, 0.6, 0.85],
            [0.9, 0.1, 0.4],
            [1.0, 1.0, 1.0],
        ] {
            let s = lut.sample(c);
            for ch in 0..3 {
                assert!((s[ch] - c[ch]).abs() < 1e-5, "c={c:?} s={s:?}");
            }
        }

        // 2. Posterize: 4 levels -> {0, 1/3, 2/3, 1}.
        let mut post_buf = vec![[0.1_f32, 0.45, 0.85]; 4];
        apply_stylize_post_tonemap(
            &mut post_buf,
            2,
            2,
            &StylizeOpts {
                posterize_levels: 4,
                ..StylizeOpts::default()
            },
        );
        assert!((post_buf[0][0] - 0.0).abs() < 1e-5);
        assert!((post_buf[0][1] - 1.0 / 3.0).abs() < 1e-5);
        assert!((post_buf[0][2] - 1.0).abs() < 1e-5);

        // 3. Palette snapping.
        let pal = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        let mut pal_buf = vec![[0.8, 0.1, 0.1], [0.1, 0.1, 0.9]];
        apply_stylize_post_tonemap(
            &mut pal_buf,
            2,
            1,
            &StylizeOpts {
                palette: pal,
                ..StylizeOpts::default()
            },
        );
        assert_eq!(pal_buf[0], [1.0, 0.0, 0.0]);
        assert_eq!(pal_buf[1], [0.0, 0.0, 1.0]);

        // 4. Pixelate: 4x4 block averaging with zero dither.
        let mut pix_buf = vec![[0.0_f32; 3]; 16];
        pix_buf[0] = [1.0, 1.0, 1.0];
        pix_buf[1] = [0.0, 0.0, 0.0];
        apply_stylize_post_tonemap(
            &mut pix_buf,
            4,
            4,
            &StylizeOpts {
                pixelate: Some((4, 0.0)),
                ..StylizeOpts::default()
            },
        );
        for px in &pix_buf {
            assert!((px[0] - 1.0 / 16.0).abs() < 1e-5);
        }

        // 5. Tilt-shift: blurs top/bottom edges more than center band.
        let w = 16;
        let h = 16;
        let mut ts_buf = vec![[0.0_f32; 3]; w * h];
        for y in 0..h {
            ts_buf[y * w + 8] = [1.0, 1.0, 1.0];
        }
        apply_stylize_post_tonemap(
            &mut ts_buf,
            w,
            h,
            &StylizeOpts {
                tilt_shift: Some((0.1, 4.0, 1.0)),
                ..StylizeOpts::default()
            },
        );
        assert!(
            ts_buf[8 * w + 8][0] > ts_buf[8][0],
            "center={:?} edge={:?}",
            ts_buf[8 * w + 8],
            ts_buf[8]
        );

        // 6. Kuwahara pre-tonemap: preserves sharp step edge while smoothing flat noise.
        let mut kuw_buf = vec![[0.1_f32, 0.1, 0.1]; 8 * 8];
        for y in 0..8 {
            for x in 4..8 {
                kuw_buf[y * 8 + x] = [0.9, 0.9, 0.9];
            }
        }
        apply_stylize_pre_tonemap(
            &mut kuw_buf,
            8,
            8,
            &StylizeOpts {
                kuwahara_radius: 2,
                ..StylizeOpts::default()
            },
        );
        assert!((kuw_buf[4 * 8 + 1][0] - 0.1).abs() < 1e-5);
        assert!((kuw_buf[4 * 8 + 6][0] - 0.9).abs() < 1e-5);

        // 7. Halftone (mono & cmyk): mid-gray produces both ink and paper pixels.
        let mut ht_mono = vec![[0.5_f32, 0.5, 0.5]; 16 * 16];
        apply_stylize_post_tonemap(
            &mut ht_mono,
            16,
            16,
            &StylizeOpts {
                halftone: Some((4.0, false)),
                ..StylizeOpts::default()
            },
        );
        assert!(ht_mono.iter().any(|p| p[0] < 0.1));
        assert!(ht_mono.iter().any(|p| p[0] > 0.9));

        let mut ht_cmyk = vec![[0.4_f32, 0.6, 0.2]; 16 * 16];
        apply_stylize_post_tonemap(
            &mut ht_cmyk,
            16,
            16,
            &StylizeOpts {
                halftone: Some((4.0, true)),
                ..StylizeOpts::default()
            },
        );
        assert!(ht_cmyk.iter().all(|p| p.iter().all(|c| (0.0..=1.0).contains(c))));
    }
}
