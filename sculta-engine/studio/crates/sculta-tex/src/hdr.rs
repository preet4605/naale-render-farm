//! Pure-Rust Radiance HDR (RGBE) decoder and equirectangular environment helpers.

use std::f32::consts::PI;
use std::fmt;

/// Decoded linear-light HDR image in row-major order.
#[derive(Debug, Clone, PartialEq)]
pub struct HdrImage {
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Linear RGB pixel values (`width * height` elements).
    pub rgb: Vec<[f32; 3]>,
}

/// Errors returned while decoding a Radiance HDR byte stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HdrError {
    /// Input did not have a valid `#?RADIANCE` / `#?RGBE` header or resolution line.
    BadHeader,
    /// Input ended before the header or scanline data finished.
    Truncated,
    /// Unsupported HDR format, orientation, or encoding variant.
    Unsupported(String),
    /// Image pixel count exceeded `max_pixels`.
    TooLarge,
}

impl fmt::Display for HdrError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadHeader => write!(f, "invalid Radiance HDR header"),
            Self::Truncated => write!(f, "truncated Radiance HDR stream"),
            Self::Unsupported(msg) => write!(f, "unsupported Radiance HDR feature: {msg}"),
            Self::TooLarge => write!(f, "HDR image exceeds maximum allowed pixels"),
        }
    }
}

impl std::error::Error for HdrError {}

impl HdrImage {
    /// Samples the equirectangular environment map along world direction `dir` (Z-up convention).
    ///
    /// Uses bilinear filtering with horizontal wrap and vertical clamp.
    pub fn sample_equirect(&self, dir: [f32; 3]) -> [f32; 3] {
        if self.width == 0 || self.height == 0 || self.rgb.is_empty() {
            return [0.0, 0.0, 0.0];
        }
        let len_sq = dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2];
        if len_sq <= 0.0 || !len_sq.is_finite() {
            return [0.0, 0.0, 0.0];
        }
        let inv_len = 1.0 / len_sq.sqrt();
        let dx = dir[0] * inv_len;
        let dy = dir[1] * inv_len;
        let dz = (dir[2] * inv_len).clamp(-1.0, 1.0);

        let u = (0.5 + dy.atan2(dx) / (2.0 * PI)).rem_euclid(1.0);
        let v = (dz.acos() / PI).clamp(0.0, 1.0);

        let w = self.width as usize;
        let h = self.height as usize;

        let fx = u * (w as f32) - 0.5;
        let x0_i = fx.floor() as isize;
        let tx = fx - (x0_i as f32);
        let x0 = x0_i.rem_euclid(w as isize) as usize;
        let x1 = (x0_i + 1).rem_euclid(w as isize) as usize;

        let fy = (v * (h as f32) - 0.5).clamp(0.0, (h - 1) as f32);
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(h - 1);
        let ty = fy - (y0 as f32);

        let c00 = self.rgb.get(y0 * w + x0).copied().unwrap_or([0.0; 3]);
        let c10 = self.rgb.get(y0 * w + x1).copied().unwrap_or([0.0; 3]);
        let c01 = self.rgb.get(y1 * w + x0).copied().unwrap_or([0.0; 3]);
        let c11 = self.rgb.get(y1 * w + x1).copied().unwrap_or([0.0; 3]);

        let w00 = (1.0 - tx) * (1.0 - ty);
        let w10 = tx * (1.0 - ty);
        let w01 = (1.0 - tx) * ty;
        let w11 = tx * ty;

        [
            c00[0] * w00 + c10[0] * w10 + c01[0] * w01 + c11[0] * w11,
            c00[1] * w00 + c10[1] * w10 + c01[1] * w01 + c11[1] * w11,
            c00[2] * w00 + c10[2] * w10 + c01[2] * w01 + c11[2] * w11,
        ]
    }

    /// Downsamples the image by 2x in each dimension using a 2x2 box average (minimum 1x1).
    pub fn downsample_half(&self) -> HdrImage {
        if self.width == 0 || self.height == 0 || self.rgb.is_empty() {
            return HdrImage {
                width: 0,
                height: 0,
                rgb: Vec::new(),
            };
        }
        let src_w = self.width as usize;
        let src_h = self.height as usize;
        let dst_w = (self.width / 2).max(1);
        let dst_h = (self.height / 2).max(1);
        let mut out = Vec::with_capacity((dst_w as usize) * (dst_h as usize));

        for ny in 0..(dst_h as usize) {
            let sy0 = ny * 2;
            let sy1 = (sy0 + 1).min(src_h - 1);
            for nx in 0..(dst_w as usize) {
                let sx0 = nx * 2;
                let sx1 = (sx0 + 1).min(src_w - 1);

                let c00 = self.rgb.get(sy0 * src_w + sx0).copied().unwrap_or([0.0; 3]);
                let c10 = self.rgb.get(sy0 * src_w + sx1).copied().unwrap_or([0.0; 3]);
                let c01 = self.rgb.get(sy1 * src_w + sx0).copied().unwrap_or([0.0; 3]);
                let c11 = self.rgb.get(sy1 * src_w + sx1).copied().unwrap_or([0.0; 3]);

                out.push([
                    0.25 * (c00[0] + c10[0] + c01[0] + c11[0]),
                    0.25 * (c00[1] + c10[1] + c01[1] + c11[1]),
                    0.25 * (c00[2] + c10[2] + c01[2] + c11[2]),
                ]);
            }
        }

        HdrImage {
            width: dst_w,
            height: dst_h,
            rgb: out,
        }
    }
}

fn read_line(bytes: &[u8], pos: &mut usize) -> Result<String, HdrError> {
    if *pos >= bytes.len() {
        return Err(HdrError::Truncated);
    }
    let start = *pos;
    while *pos < bytes.len() && bytes[*pos] != b'\n' {
        *pos += 1;
    }
    if *pos >= bytes.len() {
        return Err(HdrError::Truncated);
    }
    let mut end = *pos;
    if end > start && bytes[end - 1] == b'\r' {
        end -= 1;
    }
    *pos += 1; // consume '\n'
    let line = std::str::from_utf8(&bytes[start..end]).map_err(|_| HdrError::BadHeader)?;
    Ok(line.to_owned())
}

#[inline]
fn rgbe_to_linear(r: u8, g: u8, b: u8, e: u8, inv_exposure: f32) -> [f32; 3] {
    if e == 0 {
        [0.0, 0.0, 0.0]
    } else {
        let scale = 2.0_f32.powi((e as i32) - 128 - 8) * inv_exposure;
        [
            (r as f32 + 0.5) * scale,
            (g as f32 + 0.5) * scale,
            (b as f32 + 0.5) * scale,
        ]
    }
}

fn decode_rle_channel(bytes: &[u8], pos: &mut usize, width: usize, out: &mut [u8]) -> Result<(), HdrError> {
    let mut col = 0usize;
    while col < width {
        let code = bytes.get(*pos).copied().ok_or(HdrError::Truncated)?;
        *pos += 1;
        if code > 128 {
            let count = (code - 128) as usize;
            let val = bytes.get(*pos).copied().ok_or(HdrError::Truncated)?;
            *pos += 1;
            if col + count > width {
                return Err(HdrError::BadHeader);
            }
            out[col..col + count].fill(val);
            col += count;
        } else {
            let count = code as usize;
            if count == 0 || col + count > width {
                return Err(HdrError::BadHeader);
            }
            let end = pos.checked_add(count).ok_or(HdrError::Truncated)?;
            let slice = bytes.get(*pos..end).ok_or(HdrError::Truncated)?;
            out[col..col + count].copy_from_slice(slice);
            *pos = end;
            col += count;
        }
    }
    Ok(())
}

/// Decodes a Radiance HDR (`.hdr`) byte stream into a linear-light [`HdrImage`].
pub fn decode_hdr(bytes: &[u8], max_pixels: u64) -> Result<HdrImage, HdrError> {
    let mut pos = 0usize;
    let first_line = read_line(bytes, &mut pos).map_err(|e| match e {
        HdrError::Truncated if bytes.is_empty() => HdrError::BadHeader,
        other => other,
    })?;

    if !first_line.starts_with("#?RADIANCE") && !first_line.starts_with("#?RGBE") {
        return Err(HdrError::BadHeader);
    }

    let mut exposure = 1.0_f32;
    loop {
        let line = read_line(bytes, &mut pos)?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if trimmed.starts_with('#') {
            continue;
        }
        if let Some((key, val)) = trimmed.split_once('=') {
            let key = key.trim();
            let val = val.trim();
            if key.eq_ignore_ascii_case("FORMAT") {
                if val != "32-bit_rle_rgbe" {
                    return Err(HdrError::Unsupported(format!("FORMAT={val}")));
                }
            } else if key.eq_ignore_ascii_case("EXPOSURE") {
                if let Ok(exp_val) = val.parse::<f32>() {
                    if exp_val.is_finite() && exp_val > 0.0 {
                        exposure *= exp_val;
                    }
                }
            }
        }
    }

    let inv_exposure = if exposure > 0.0 && exposure.is_finite() {
        1.0 / exposure
    } else {
        1.0
    };

    let res_line = read_line(bytes, &mut pos)?;
    let parts: Vec<&str> = res_line.split_whitespace().collect();
    if parts.len() != 4 {
        return Err(HdrError::BadHeader);
    }

    let flip_y = match parts[0] {
        "-Y" => false,
        "+Y" => true,
        other => return Err(HdrError::Unsupported(format!("vertical axis {other}"))),
    };
    let height: u32 = parts[1].parse().map_err(|_| HdrError::BadHeader)?;

    let flip_x = match parts[2] {
        "+X" => false,
        "-X" => true,
        other => return Err(HdrError::Unsupported(format!("horizontal axis {other}"))),
    };
    let width: u32 = parts[3].parse().map_err(|_| HdrError::BadHeader)?;

    if width == 0 || height == 0 {
        return Err(HdrError::BadHeader);
    }

    let total_pixels = (width as u64)
        .checked_mul(height as u64)
        .ok_or(HdrError::TooLarge)?;
    if total_pixels > max_pixels {
        return Err(HdrError::TooLarge);
    }

    let w = width as usize;
    let h = height as usize;
    let mut rgb = vec![[0.0_f32; 3]; w * h];
    let mut scanline_r = vec![0u8; w];
    let mut scanline_g = vec![0u8; w];
    let mut scanline_b = vec![0u8; w];
    let mut scanline_e = vec![0u8; w];

    for y in 0..h {
        let dst_y = if flip_y { h - 1 - y } else { y };
        let header = bytes.get(pos..pos + 4).ok_or(HdrError::Truncated)?;
        let is_new_rle = w >= 8
            && w <= 32767
            && header[0] == 2
            && header[1] == 2
            && (((header[2] as usize) << 8) | (header[3] as usize)) == w;

        if is_new_rle {
            pos += 4;
            decode_rle_channel(bytes, &mut pos, w, &mut scanline_r)?;
            decode_rle_channel(bytes, &mut pos, w, &mut scanline_g)?;
            decode_rle_channel(bytes, &mut pos, w, &mut scanline_b)?;
            decode_rle_channel(bytes, &mut pos, w, &mut scanline_e)?;

            for x in 0..w {
                let dst_x = if flip_x { w - 1 - x } else { x };
                rgb[dst_y * w + dst_x] = rgbe_to_linear(
                    scanline_r[x],
                    scanline_g[x],
                    scanline_b[x],
                    scanline_e[x],
                    inv_exposure,
                );
            }
        } else {
            let needed = w.checked_mul(4).ok_or(HdrError::TooLarge)?;
            let end = pos.checked_add(needed).ok_or(HdrError::Truncated)?;
            let raw = bytes.get(pos..end).ok_or(HdrError::Truncated)?;
            pos = end;

            for x in 0..w {
                let dst_x = if flip_x { w - 1 - x } else { x };
                let base = x * 4;
                rgb[dst_y * w + dst_x] = rgbe_to_linear(
                    raw[base],
                    raw[base + 1],
                    raw[base + 2],
                    raw[base + 3],
                    inv_exposure,
                );
            }
        }
    }

    Ok(HdrImage { width, height, rgb })
}

#[cfg(test)]
mod tests {
    use super::{decode_hdr, HdrError, HdrImage};

    fn linear_to_rgbe(rgb: [f32; 3]) -> [u8; 4] {
        let max_c = rgb[0].max(rgb[1]).max(rgb[2]);
        if max_c < 1e-32 {
            return [0, 0, 0, 0];
        }
        let exp = max_c.log2().floor() as i32 + 1;
        let scale = 2.0_f32.powi(exp - 8);
        let r = (rgb[0] / scale).floor().clamp(0.0, 255.0) as u8;
        let g = (rgb[1] / scale).floor().clamp(0.0, 255.0) as u8;
        let b = (rgb[2] / scale).floor().clamp(0.0, 255.0) as u8;
        let e = (exp + 128).clamp(1, 255) as u8;
        [r, g, b, e]
    }

    fn encode_rle_channel(data: &[u8], out: &mut Vec<u8>) {
        let mut i = 0;
        while i < data.len() {
            let mut run = 1usize;
            while i + run < data.len() && data[i + run] == data[i] && run < 127 {
                run += 1;
            }
            if run >= 3 {
                out.push((128 + run) as u8);
                out.push(data[i]);
                i += run;
            } else {
                let start = i;
                while i < data.len() && (i - start) < 128 {
                    let mut look = 1usize;
                    while i + look < data.len() && data[i + look] == data[i] && look < 3 {
                        look += 1;
                    }
                    if look >= 3 && i > start {
                        break;
                    }
                    i += 1;
                }
                let lit_len = i - start;
                out.push(lit_len as u8);
                out.extend_from_slice(&data[start..i]);
            }
        }
    }

    #[test]
    fn decode_hdr_uncompressed_preserves_hdr_values() {
        let mut data = Vec::new();
        data.extend_from_slice(b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\nEXPOSURE=2.0\n\n-Y 1 +X 2\n");
        let p0 = linear_to_rgbe([24.0, 2.0, 0.5]);
        let p1 = [0, 0, 0, 0];
        data.extend_from_slice(&p0);
        data.extend_from_slice(&p1);

        let img = decode_hdr(&data, 100).expect("valid uncompressed hdr");
        assert_eq!(img.width, 2);
        assert_eq!(img.height, 1);
        // EXPOSURE=2.0 divides pixel values by 2.0, so 24.0 -> ~12.0 (> 10.0)
        assert!(img.rgb[0][0] > 10.0 && (img.rgb[0][0] - 12.0).abs() < 0.2);
        assert!((img.rgb[0][1] - 1.0).abs() < 0.1);
        assert_eq!(img.rgb[1], [0.0, 0.0, 0.0]);
    }

    #[test]
    fn decode_hdr_new_rle_roundtrip() {
        let w = 16usize;
        let h = 4usize;
        let mut src = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                if x < 6 {
                    // Constant run segment
                    src.push([4.0, 1.0, 0.25]);
                } else {
                    // Varying literal segment
                    src.push([(x as f32) * 0.5, (y as f32) + 0.5, 2.0]);
                }
            }
        }

        let mut data = Vec::new();
        data.extend_from_slice(b"#?RGBE\nFORMAT=32-bit_rle_rgbe\n\n-Y 4 +X 16\n");
        for y in 0..h {
            data.extend_from_slice(&[2, 2, 0, w as u8]);
            let mut r_ch = Vec::with_capacity(w);
            let mut g_ch = Vec::with_capacity(w);
            let mut b_ch = Vec::with_capacity(w);
            let mut e_ch = Vec::with_capacity(w);
            for x in 0..w {
                let rgbe = linear_to_rgbe(src[y * w + x]);
                r_ch.push(rgbe[0]);
                g_ch.push(rgbe[1]);
                b_ch.push(rgbe[2]);
                e_ch.push(rgbe[3]);
            }
            encode_rle_channel(&r_ch, &mut data);
            encode_rle_channel(&g_ch, &mut data);
            encode_rle_channel(&b_ch, &mut data);
            encode_rle_channel(&e_ch, &mut data);
        }

        let img = decode_hdr(&data, 1024).expect("valid rle hdr");
        assert_eq!(img.width, 16);
        assert_eq!(img.height, 4);
        for (idx, (&got, &orig)) in img.rgb.iter().zip(src.iter()).enumerate() {
            let rgbe = linear_to_rgbe(orig);
            let scale = 2.0_f32.powi((rgbe[3] as i32) - 128 - 8);
            let expected = [
                (rgbe[0] as f32 + 0.5) * scale,
                (rgbe[1] as f32 + 0.5) * scale,
                (rgbe[2] as f32 + 0.5) * scale,
            ];
            for c in 0..3 {
                assert!(
                    (got[c] - expected[c]).abs() < 1e-6,
                    "mismatch at pixel {idx} channel {c}: got {} expected {}",
                    got[c],
                    expected[c]
                );
            }
        }

        assert_eq!(decode_hdr(&data, 10), Err(HdrError::TooLarge));
    }

    #[test]
    fn hdr_sample_equirect_and_downsample() {
        let img = HdrImage {
            width: 4,
            height: 2,
            rgb: vec![
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
                [1.0, 1.0, 0.0],
                [1.0, 0.0, 1.0],
                [0.0, 1.0, 1.0],
                [1.0, 1.0, 1.0],
                [0.5, 0.5, 0.5],
            ],
        };

        let north = img.sample_equirect([0.0, 0.0, 1.0]);
        assert!(north[0] >= 0.0 && north[1] >= 0.0 && north[2] >= 0.0);

        let down = img.downsample_half();
        assert_eq!(down.width, 2);
        assert_eq!(down.height, 1);
        assert_eq!(down.rgb.len(), 2);
        // Box average of first 2x2: (1,0,0), (0,1,0), (1,0,1), (0,1,1) -> (0.5, 0.5, 0.5)
        assert!((down.rgb[0][0] - 0.5).abs() < 1e-6);
        assert!((down.rgb[0][1] - 0.5).abs() < 1e-6);
        assert!((down.rgb[0][2] - 0.5).abs() < 1e-6);

        let down_min = down.downsample_half();
        assert_eq!(down_min.width, 1);
        assert_eq!(down_min.height, 1);
    }
}
