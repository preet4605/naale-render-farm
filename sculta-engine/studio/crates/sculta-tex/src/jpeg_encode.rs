//! Pure-Rust baseline sequential YCbCr 4:4:4 JPEG encoder (JFIF / ITU-T T.81).

use std::f32::consts::{FRAC_1_SQRT_2, PI};

const MAX_JPEG_DIM: usize = 16384;

#[rustfmt::skip]
const ZIGZAG: [usize; 64] = [
     0,  1,  8, 16,  9,  2,  3, 10,
    17, 24, 32, 25, 18, 11,  4,  5,
    12, 19, 26, 33, 40, 48, 41, 34,
    27, 20, 13,  6,  7, 14, 21, 28,
    35, 42, 49, 56, 57, 50, 43, 36,
    29, 22, 15, 23, 30, 37, 44, 51,
    58, 59, 52, 45, 38, 31, 39, 46,
    53, 60, 61, 54, 47, 55, 62, 63,
];

/// ITU-T T.81 Annex K.1 standard luminance quantization table (natural 8x8 order).
#[rustfmt::skip]
const STD_LUMA_Q: [u8; 64] = [
    16, 11, 10, 16,  24,  40,  51,  61,
    12, 12, 14, 19,  26,  58,  60,  55,
    14, 13, 16, 24,  40,  57,  69,  56,
    14, 17, 22, 29,  51,  87,  80,  62,
    18, 22, 37, 56,  68, 109, 103,  77,
    24, 35, 55, 64,  81, 104, 113,  92,
    49, 64, 78, 87, 103, 121, 120, 101,
    72, 92, 95, 98, 112, 100, 103,  99,
];

/// ITU-T T.81 Annex K.1 standard chrominance quantization table (natural 8x8 order).
#[rustfmt::skip]
const STD_CHROMA_Q: [u8; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99,
    18, 21, 26, 66, 99, 99, 99, 99,
    24, 26, 56, 99, 99, 99, 99, 99,
    47, 66, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99,
];

// ITU-T T.81 Annex K.3 standard Huffman tables.
const DC_LUMA_BITS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
const DC_LUMA_VALS: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];

const DC_CHROMA_BITS: [u8; 16] = [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
const DC_CHROMA_VALS: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];

const AC_LUMA_BITS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 125];
#[rustfmt::skip]
const AC_LUMA_VALS: [u8; 162] = [
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12,
    0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07,
    0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xA1, 0x08,
    0x23, 0x42, 0xB1, 0xC1, 0x15, 0x52, 0xD1, 0xF0,
    0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0A, 0x16,
    0x17, 0x18, 0x19, 0x1A, 0x25, 0x26, 0x27, 0x28,
    0x29, 0x2A, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39,
    0x3A, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49,
    0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59,
    0x5A, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69,
    0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79,
    0x7A, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89,
    0x8A, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98,
    0x99, 0x9A, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7,
    0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6,
    0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3, 0xC4, 0xC5,
    0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2, 0xD3, 0xD4,
    0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA, 0xE1, 0xE2,
    0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, 0xEA,
    0xF1, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8,
    0xF9, 0xFA,
];

const AC_CHROMA_BITS: [u8; 16] = [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 119];
#[rustfmt::skip]
const AC_CHROMA_VALS: [u8; 162] = [
    0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21,
    0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71,
    0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91,
    0xA1, 0xB1, 0xC1, 0x09, 0x23, 0x33, 0x52, 0xF0,
    0x15, 0x62, 0x72, 0xD1, 0x0A, 0x16, 0x24, 0x34,
    0xE1, 0x25, 0xF1, 0x17, 0x18, 0x19, 0x1A, 0x26,
    0x27, 0x28, 0x29, 0x2A, 0x35, 0x36, 0x37, 0x38,
    0x39, 0x3A, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48,
    0x49, 0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58,
    0x59, 0x5A, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68,
    0x69, 0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78,
    0x79, 0x7A, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87,
    0x88, 0x89, 0x8A, 0x92, 0x93, 0x94, 0x95, 0x96,
    0x97, 0x98, 0x99, 0x9A, 0xA2, 0xA3, 0xA4, 0xA5,
    0xA6, 0xA7, 0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4,
    0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3,
    0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2,
    0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA,
    0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9,
    0xEA, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8,
    0xF9, 0xFA,
];

fn build_huffman_lut(bits: &[u8; 16], vals: &[u8]) -> [(u16, u8); 256] {
    let mut lut = [(0u16, 0u8); 256];
    let mut code: u16 = 0;
    let mut idx = 0usize;
    for len in 1..=16u8 {
        let count = bits[(len - 1) as usize] as usize;
        for _ in 0..count {
            let sym = vals[idx] as usize;
            lut[sym] = (code, len);
            code = code.wrapping_add(1);
            idx += 1;
        }
        code <<= 1;
    }
    lut
}

fn scale_quant_table(base: &[u8; 64], quality: u8) -> [u8; 64] {
    let q = u32::from(quality.clamp(1, 100));
    let scale = if q < 50 { 5000 / q } else { 200 - 2 * q };
    let mut out = [0u8; 64];
    for i in 0..64 {
        let val = (u32::from(base[i]) * scale + 50) / 100;
        out[i] = val.clamp(1, 255) as u8;
    }
    out
}

fn build_cos_table() -> [[f32; 8]; 8] {
    let mut table = [[0.0_f32; 8]; 8];
    for (k, row) in table.iter_mut().enumerate() {
        let alpha = if k == 0 { FRAC_1_SQRT_2 } else { 1.0 };
        for (n, cell) in row.iter_mut().enumerate() {
            *cell = alpha * (((2 * n + 1) * k) as f32 * PI / 16.0).cos();
        }
    }
    table
}

fn fdct_8x8(input: &[f32; 64], cos_table: &[[f32; 8]; 8], out: &mut [f32; 64]) {
    let mut tmp = [0.0_f32; 64];
    for y in 0..8 {
        let row_off = y * 8;
        for u in 0..8 {
            let mut sum = 0.0_f32;
            for x in 0..8 {
                sum += input[row_off + x] * cos_table[u][x];
            }
            tmp[row_off + u] = sum;
        }
    }
    for v in 0..8 {
        let out_off = v * 8;
        for u in 0..8 {
            let mut sum = 0.0_f32;
            for y in 0..8 {
                sum += tmp[y * 8 + u] * cos_table[v][y];
            }
            out[out_off + u] = 0.25 * sum;
        }
    }
}

struct BitWriter<'a> {
    out: &'a mut Vec<u8>,
    bit_buf: u32,
    bit_count: u8,
}

impl<'a> BitWriter<'a> {
    fn new(out: &'a mut Vec<u8>) -> Self {
        Self {
            out,
            bit_buf: 0,
            bit_count: 0,
        }
    }

    #[inline]
    fn emit_byte(&mut self, b: u8) {
        self.out.push(b);
        if b == 0xFF {
            self.out.push(0x00);
        }
    }

    #[inline]
    fn write_bits(&mut self, code: u16, n: u8) {
        if n == 0 {
            return;
        }
        let mask = (1u32 << n) - 1;
        self.bit_buf = (self.bit_buf << n) | (u32::from(code) & mask);
        self.bit_count += n;
        while self.bit_count >= 8 {
            self.bit_count -= 8;
            let byte = ((self.bit_buf >> self.bit_count) & 0xFF) as u8;
            self.emit_byte(byte);
        }
    }

    fn flush(mut self) {
        if self.bit_count > 0 {
            let pad = 8 - self.bit_count;
            let byte = (((self.bit_buf << pad) | ((1u32 << pad) - 1)) & 0xFF) as u8;
            self.emit_byte(byte);
        }
    }
}

#[inline]
fn encode_magnitude(val: i32) -> (u8, u16) {
    if val == 0 {
        return (0, 0);
    }
    if val > 0 {
        let size = (32 - (val as u32).leading_zeros()) as u8;
        (size, val as u16)
    } else {
        let abs_val = (-val) as u32;
        let size = (32 - abs_val.leading_zeros()) as u8;
        let mask = (1u32 << size) - 1;
        (size, (mask - abs_val) as u16)
    }
}

#[allow(clippy::too_many_arguments)]
fn encode_block(
    bw: &mut BitWriter<'_>,
    samples: &[f32; 64],
    cos_table: &[[f32; 8]; 8],
    qt_natural: &[u8; 64],
    dc_lut: &[(u16, u8); 256],
    ac_lut: &[(u16, u8); 256],
    dc_pred: &mut i32,
) {
    let mut dct = [0.0_f32; 64];
    fdct_8x8(samples, cos_table, &mut dct);

    let mut q_natural = [0i32; 64];
    for i in 0..64 {
        q_natural[i] = (dct[i] / f32::from(qt_natural[i])).round() as i32;
    }

    let mut zz = [0i32; 64];
    for i in 0..64 {
        zz[i] = q_natural[ZIGZAG[i]];
    }

    // DC coefficient (differential from previous block of same component).
    let diff = zz[0] - *dc_pred;
    *dc_pred = zz[0];
    let (dc_cat, dc_bits) = encode_magnitude(diff);
    let (code, len) = dc_lut[dc_cat as usize];
    bw.write_bits(code, len);
    bw.write_bits(dc_bits, dc_cat);

    // AC coefficients.
    let mut zero_run = 0usize;
    for &coeff in &zz[1..64] {
        if coeff == 0 {
            zero_run += 1;
        } else {
            while zero_run >= 16 {
                let (zrl_code, zrl_len) = ac_lut[0xF0];
                bw.write_bits(zrl_code, zrl_len);
                zero_run -= 16;
            }
            let (ac_cat, ac_bits) = encode_magnitude(coeff);
            let rs = ((zero_run as u8) << 4) | ac_cat;
            let (ac_code, ac_len) = ac_lut[rs as usize];
            bw.write_bits(ac_code, ac_len);
            bw.write_bits(ac_bits, ac_cat);
            zero_run = 0;
        }
    }
    if zero_run > 0 {
        let (eob_code, eob_len) = ac_lut[0x00];
        bw.write_bits(eob_code, eob_len);
    }
}

fn write_dqt(out: &mut Vec<u8>, id: u8, qt_natural: &[u8; 64]) {
    out.extend_from_slice(&[0xFF, 0xDB, 0x00, 67, id]);
    for &zz_idx in &ZIGZAG {
        out.push(qt_natural[zz_idx]);
    }
}

fn write_dht(out: &mut Vec<u8>, class_and_id: u8, bits: &[u8; 16], vals: &[u8]) {
    let len = (2 + 1 + 16 + vals.len()) as u16;
    out.extend_from_slice(&[0xFF, 0xC4]);
    out.extend_from_slice(&len.to_be_bytes());
    out.push(class_and_id);
    out.extend_from_slice(bits);
    out.extend_from_slice(vals);
}

/// Encodes an RGBA8 image (`width * height * 4` bytes, row-major; alpha ignored) into a baseline
/// sequential YCbCr 4:4:4 JPEG (JFIF) byte stream. `quality` is clamped to `1..=100`.
pub fn encode_jpeg_rgba8(
    width: usize,
    height: usize,
    rgba: &[u8],
    quality: u8,
) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("image dimensions must be non-zero".to_owned());
    }
    if width > MAX_JPEG_DIM || height > MAX_JPEG_DIM {
        return Err("image dimensions exceed JPEG maximum (16384)".to_owned());
    }
    let expected_len = width
        .checked_mul(height)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "image byte count overflows usize".to_owned())?;
    if rgba.len() != expected_len {
        return Err(format!(
            "rgba length mismatch: expected {expected_len}, got {}",
            rgba.len()
        ));
    }

    let q_luma = scale_quant_table(&STD_LUMA_Q, quality);
    let q_chroma = scale_quant_table(&STD_CHROMA_Q, quality);

    let dc_luma_lut = build_huffman_lut(&DC_LUMA_BITS, &DC_LUMA_VALS);
    let dc_chroma_lut = build_huffman_lut(&DC_CHROMA_BITS, &DC_CHROMA_VALS);
    let ac_luma_lut = build_huffman_lut(&AC_LUMA_BITS, &AC_LUMA_VALS);
    let ac_chroma_lut = build_huffman_lut(&AC_CHROMA_BITS, &AC_CHROMA_VALS);
    let cos_table = build_cos_table();

    let mut out = Vec::with_capacity(width * height / 2 + 1024);

    // SOI
    out.extend_from_slice(&[0xFF, 0xD8]);

    // APP0 (JFIF 1.01)
    out.extend_from_slice(&[
        0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00, 0x00, 0x01, 0x00,
        0x01, 0x00, 0x00,
    ]);

    // DQT (luminance id=0, chrominance id=1, zigzag order)
    write_dqt(&mut out, 0, &q_luma);
    write_dqt(&mut out, 1, &q_chroma);

    // SOF0 (Baseline DCT, 8-bit, 3 components, 4:4:4 sampling 0x11)
    let w_u16 = width as u16;
    let h_u16 = height as u16;
    out.extend_from_slice(&[0xFF, 0xC0, 0x00, 17, 8]);
    out.extend_from_slice(&h_u16.to_be_bytes());
    out.extend_from_slice(&w_u16.to_be_bytes());
    out.extend_from_slice(&[
        3, // component count
        1, 0x11, 0, // Y: id=1, samp=1x1, qt=0
        2, 0x11, 1, // Cb: id=2, samp=1x1, qt=1
        3, 0x11, 1, // Cr: id=3, samp=1x1, qt=1
    ]);

    // DHT (DC luma 0x00, AC luma 0x10, DC chroma 0x01, AC chroma 0x11)
    write_dht(&mut out, 0x00, &DC_LUMA_BITS, &DC_LUMA_VALS);
    write_dht(&mut out, 0x10, &AC_LUMA_BITS, &AC_LUMA_VALS);
    write_dht(&mut out, 0x01, &DC_CHROMA_BITS, &DC_CHROMA_VALS);
    write_dht(&mut out, 0x11, &AC_CHROMA_BITS, &AC_CHROMA_VALS);

    // SOS (Start of Scan)
    out.extend_from_slice(&[
        0xFF, 0xDA, 0x00, 12, 3, // component count
        1, 0x00, // Y: DC 0, AC 0
        2, 0x11, // Cb: DC 1, AC 1
        3, 0x11, // Cr: DC 1, AC 1
        0, 63, 0, // Ss, Se, Ah/Al
    ]);

    // Entropy-coded MCU data (8x8 blocks, 4:4:4).
    let mut bw = BitWriter::new(&mut out);
    let mut dc_y = 0i32;
    let mut dc_cb = 0i32;
    let mut dc_cr = 0i32;

    let mut block_y = [0.0_f32; 64];
    let mut block_cb = [0.0_f32; 64];
    let mut block_cr = [0.0_f32; 64];

    let max_x = width - 1;
    let max_y = height - 1;

    let mut my = 0usize;
    while my < height {
        let mut mx = 0usize;
        while mx < width {
            for dy in 0..8 {
                let sy = (my + dy).min(max_y);
                let row_off = sy * width;
                for dx in 0..8 {
                    let sx = (mx + dx).min(max_x);
                    let px = (row_off + sx) * 4;
                    let r = f32::from(rgba[px]);
                    let g = f32::from(rgba[px + 1]);
                    let b = f32::from(rgba[px + 2]);
                    let i = dy * 8 + dx;
                    block_y[i] = 0.299 * r + 0.587 * g + 0.114 * b - 128.0;
                    block_cb[i] = -0.168_736 * r - 0.331_264 * g + 0.5 * b;
                    block_cr[i] = 0.5 * r - 0.418_688 * g - 0.081_312 * b;
                }
            }

            encode_block(
                &mut bw,
                &block_y,
                &cos_table,
                &q_luma,
                &dc_luma_lut,
                &ac_luma_lut,
                &mut dc_y,
            );
            encode_block(
                &mut bw,
                &block_cb,
                &cos_table,
                &q_chroma,
                &dc_chroma_lut,
                &ac_chroma_lut,
                &mut dc_cb,
            );
            encode_block(
                &mut bw,
                &block_cr,
                &cos_table,
                &q_chroma,
                &dc_chroma_lut,
                &ac_chroma_lut,
                &mut dc_cr,
            );

            mx += 8;
        }
        my += 8;
    }

    bw.flush();

    // EOI
    out.extend_from_slice(&[0xFF, 0xD9]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::encode_jpeg_rgba8;
    use crate::jpeg::decode_jpeg;

    fn make_test_image(w: usize, h: usize) -> Vec<u8> {
        let mut rgba = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                let (r, g, b) = if x < w / 3 && y < h / 2 {
                    (220u8, 60u8, 40u8)
                } else if x >= (2 * w) / 3 && y >= h / 2 {
                    (40u8, 180u8, 220u8)
                } else {
                    let r = ((x * 255) / w.max(1)) as u8;
                    let g = ((y * 255) / h.max(1)) as u8;
                    let b = (((x + y) * 128) / (w + h).max(1)) as u8;
                    (r, g, b)
                };
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
        }
        rgba
    }

    fn mean_abs_rgb_err(a: &[u8], b: &[u8]) -> f64 {
        let pixels = a.len() / 4;
        let mut sum = 0u64;
        for i in 0..pixels {
            let p = i * 4;
            sum += (a[p] as i32 - b[p] as i32).unsigned_abs() as u64;
            sum += (a[p + 1] as i32 - b[p + 1] as i32).unsigned_abs() as u64;
            sum += (a[p + 2] as i32 - b[p + 2] as i32).unsigned_abs() as u64;
        }
        sum as f64 / (pixels * 3) as f64
    }

    #[test]
    fn jpeg_encode_roundtrips_through_decode_jpeg() {
        let (w, h) = (64, 48);
        let rgba = make_test_image(w, h);
        let Ok(bytes) = encode_jpeg_rgba8(w, h, &rgba, 85) else {
            panic!("encode_jpeg_rgba8 failed for 64x48");
        };
        let Ok(decoded) = decode_jpeg(&bytes, 1_000_000) else {
            panic!("decode_jpeg failed for 64x48");
        };
        assert_eq!(decoded.width, w as u32);
        assert_eq!(decoded.height, h as u32);
        let mae = mean_abs_rgb_err(&rgba, &decoded.data);
        assert!(mae < 6.0, "expected mean abs RGB error < 6.0, got {mae:.3}");
        assert!(
            bytes.len() < w * h * 3 / 3,
            "expected >3x compression, got {} bytes for {} RGB bytes",
            bytes.len(),
            w * h * 3
        );
    }

    #[test]
    fn jpeg_encode_handles_non_multiple_of_8() {
        let (w, h) = (37, 29);
        let rgba = make_test_image(w, h);
        let Ok(bytes) = encode_jpeg_rgba8(w, h, &rgba, 85) else {
            panic!("encode_jpeg_rgba8 failed for 37x29");
        };
        let Ok(decoded) = decode_jpeg(&bytes, 1_000_000) else {
            panic!("decode_jpeg failed for 37x29");
        };
        assert_eq!(decoded.width, w as u32);
        assert_eq!(decoded.height, h as u32);
        let mae = mean_abs_rgb_err(&rgba, &decoded.data);
        assert!(mae < 8.0, "expected mean abs RGB error < 8.0, got {mae:.3}");
    }

    #[test]
    fn invalid_inputs_return_err() {
        assert!(encode_jpeg_rgba8(0, 8, &[], 85).is_err());
        assert!(encode_jpeg_rgba8(8, 0, &[], 85).is_err());
        assert!(encode_jpeg_rgba8(2, 2, &[0u8; 12], 85).is_err());
        assert!(encode_jpeg_rgba8(16385, 1, &[], 85).is_err());
    }
}
