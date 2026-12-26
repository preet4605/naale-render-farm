//! Pure-Rust PNG encoder for RGBA8 pixel buffers using Sub filtering and
//! RFC 1951 Fixed-Huffman LZ77 DEFLATE compression.

use crate::inflate::adler32;
use crate::png::crc32;

const PNG_SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
const MAX_STORED_BLOCK: usize = u16::MAX as usize;
const MAX_PNG_DIM: usize = 0x7FFF_FFFF;

const HASH_BITS: usize = 15;
const HASH_SIZE: usize = 1 << HASH_BITS;
const WINDOW_SIZE: usize = 32768;
const WINDOW_MASK: usize = WINDOW_SIZE - 1;
const MIN_MATCH: usize = 3;
const MAX_MATCH: usize = 258;
const MAX_DIST: usize = 32768;
const MAX_CHAIN: usize = 8;

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];

const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];

const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];

const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

struct BitWriter {
    out: Vec<u8>,
    buf: u32,
    bits: u8,
}

impl BitWriter {
    fn with_capacity(cap: usize) -> Self {
        Self {
            out: Vec::with_capacity(cap),
            buf: 0,
            bits: 0,
        }
    }

    #[inline]
    fn write_bits(&mut self, val: u32, n: u8) {
        self.buf |= val << self.bits;
        self.bits += n;
        while self.bits >= 8 {
            self.out.push((self.buf & 0xFF) as u8);
            self.buf >>= 8;
            self.bits -= 8;
        }
    }

    #[inline]
    fn write_bits_msb(&mut self, code: u32, n: u8) {
        for i in (0..n).rev() {
            self.write_bits((code >> i) & 1, 1);
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.bits > 0 {
            self.out.push((self.buf & 0xFF) as u8);
        }
        self.out
    }
}

#[inline]
fn write_litlen(bw: &mut BitWriter, sym: u16) {
    debug_assert!(sym <= 287);
    if sym <= 143 {
        bw.write_bits_msb(0x30 + u32::from(sym), 8);
    } else if sym <= 255 {
        bw.write_bits_msb(0x190 + u32::from(sym - 144), 9);
    } else if sym <= 279 {
        bw.write_bits_msb(u32::from(sym - 256), 7);
    } else {
        bw.write_bits_msb(0xC0 + u32::from(sym - 280), 8);
    }
}

#[inline]
fn write_match(bw: &mut BitWriter, len: usize, dist: usize) {
    let mut len_idx = 0usize;
    while len_idx + 1 < LEN_BASE.len() && usize::from(LEN_BASE[len_idx + 1]) <= len {
        len_idx += 1;
    }
    let sym = 257 + len_idx as u16;
    write_litlen(bw, sym);
    let lex = LEN_EXTRA[len_idx];
    if lex > 0 {
        let extra = (len - usize::from(LEN_BASE[len_idx])) as u32;
        bw.write_bits(extra, lex);
    }

    let mut dist_idx = 0usize;
    while dist_idx + 1 < DIST_BASE.len() && usize::from(DIST_BASE[dist_idx + 1]) <= dist {
        dist_idx += 1;
    }
    bw.write_bits_msb(dist_idx as u32, 5);
    let dex = DIST_EXTRA[dist_idx];
    if dex > 0 {
        let extra = (dist - usize::from(DIST_BASE[dist_idx])) as u32;
        bw.write_bits(extra, dex);
    }
}

#[inline]
fn hash3(data: &[u8], pos: usize) -> usize {
    let v = (u32::from(data[pos]) << 16)
        | (u32::from(data[pos + 1]) << 8)
        | u32::from(data[pos + 2]);
    (v.wrapping_mul(0x9E37_79B1) >> (32 - HASH_BITS)) as usize
}

/// Compresses `data` into a single RFC 1951 Fixed-Huffman DEFLATE block (`BFINAL=1`, `BTYPE=01`).
fn deflate_fixed_huffman(data: &[u8]) -> Vec<u8> {
    let mut bw = BitWriter::with_capacity(data.len() / 2 + 16);
    // Block header (LSB-first): BFINAL=1, BTYPE=01 (Fixed Huffman) => 0b01_1 = 0b011 = 3.
    bw.write_bits(0b011, 3);

    let mut head = vec![u32::MAX; HASH_SIZE];
    let mut prev = vec![u32::MAX; WINDOW_SIZE];

    let n = data.len();
    let mut pos = 0usize;

    while pos < n {
        let mut best_len = 0usize;
        let mut best_dist = 0usize;

        if pos + MIN_MATCH <= n {
            let h = hash3(data, pos);
            let mut cand = head[h];
            prev[pos & WINDOW_MASK] = cand;
            head[h] = pos as u32;

            let max_len = MAX_MATCH.min(n - pos);
            let mut steps = 0usize;
            while cand != u32::MAX && steps < MAX_CHAIN {
                let cpos = cand as usize;
                if cpos >= pos {
                    break;
                }
                let dist = pos - cpos;
                if dist > MAX_DIST {
                    break;
                }

                // Quick reject on the byte at current best length.
                if best_len < max_len
                    && (best_len < MIN_MATCH || data[cpos + best_len] == data[pos + best_len])
                    && data[cpos] == data[pos]
                    && data[cpos + 1] == data[pos + 1]
                    && data[cpos + 2] == data[pos + 2]
                {
                    let mut mlen = 3usize;
                    while mlen < max_len && data[cpos + mlen] == data[pos + mlen] {
                        mlen += 1;
                    }
                    if mlen > best_len {
                        best_len = mlen;
                        best_dist = dist;
                        if mlen == max_len {
                            break;
                        }
                    }
                }

                let next = prev[cpos & WINDOW_MASK];
                if next == u32::MAX || (next as usize) >= cpos {
                    break;
                }
                cand = next;
                steps += 1;
            }
        }

        if best_len >= MIN_MATCH {
            write_match(&mut bw, best_len, best_dist);
            let end = pos + best_len;
            pos += 1;
            while pos < end {
                if pos + MIN_MATCH <= n {
                    let h = hash3(data, pos);
                    prev[pos & WINDOW_MASK] = head[h];
                    head[h] = pos as u32;
                }
                pos += 1;
            }
        } else {
            write_litlen(&mut bw, u16::from(data[pos]));
            pos += 1;
        }
    }

    // End-of-block symbol 256 (7 bits of 0).
    write_litlen(&mut bw, 256);
    bw.finish()
}

fn push_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) -> Result<(), String> {
    let len = u32::try_from(data.len())
        .ok()
        .filter(|&n| n <= 0x7FFF_FFFF)
        .ok_or_else(|| "PNG chunk exceeds maximum size".to_owned())?;

    out.extend_from_slice(&len.to_be_bytes());
    let crc_start = out.len();
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(data);
    let crc = crc32(out.get(crc_start..).unwrap_or(&[]));
    out.extend_from_slice(&crc.to_be_bytes());
    Ok(())
}

/// Encodes an RGBA8 image (`width * height * 4` bytes, row-major) into a valid PNG byte stream
/// using Sub filtering (for images >= 64 filtered bytes) and Fixed-Huffman LZ77 DEFLATE
/// compression (falling back to stored blocks if incompressible) inside a single `IDAT` chunk.
pub fn encode_png_rgba8(width: usize, height: usize, rgba: &[u8]) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("image dimensions must be non-zero".to_owned());
    }
    if width > MAX_PNG_DIM || height > MAX_PNG_DIM {
        return Err("image dimensions exceed PNG maximum".to_owned());
    }

    let row_bytes = width
        .checked_mul(4)
        .ok_or_else(|| "image row byte count overflows usize".to_owned())?;
    let expected_len = row_bytes
        .checked_mul(height)
        .ok_or_else(|| "image byte count overflows usize".to_owned())?;
    if rgba.len() != expected_len {
        return Err(format!(
            "rgba length mismatch: expected {expected_len}, got {}",
            rgba.len()
        ));
    }

    let scanline_stride = row_bytes
        .checked_add(1)
        .ok_or_else(|| "scanline stride overflows usize".to_owned())?;
    let filtered_len = scanline_stride
        .checked_mul(height)
        .ok_or_else(|| "filtered buffer size overflows usize".to_owned())?;

    let use_sub = filtered_len >= 64;
    let mut filtered = Vec::with_capacity(filtered_len);
    for row in rgba.chunks_exact(row_bytes) {
        if use_sub {
            filtered.push(1);
            for (x, &byte) in row.iter().enumerate() {
                let left = if x >= 4 { row[x - 4] } else { 0 };
                filtered.push(byte.wrapping_sub(left));
            }
        } else {
            filtered.push(0);
            filtered.extend_from_slice(row);
        }
    }

    let deflated = deflate_fixed_huffman(&filtered);
    let block_count = filtered.len().div_ceil(MAX_STORED_BLOCK);
    let stored_payload_len = filtered
        .len()
        .checked_add(block_count * 5)
        .ok_or_else(|| "zlib stream size overflows usize".to_owned())?;

    let use_stored = deflated.len() > stored_payload_len;
    let payload_len = if use_stored {
        stored_payload_len
    } else {
        deflated.len()
    };
    let zlib_len = 2usize
        .checked_add(payload_len)
        .and_then(|n| n.checked_add(4))
        .ok_or_else(|| "zlib stream size overflows usize".to_owned())?;

    let mut zlib = Vec::with_capacity(zlib_len);
    // CMF=0x78 (DEFLATE, 32 KiB window), FLG=0x01 (no preset dict, FCHECK valid: 0x7801 % 31 == 0).
    zlib.extend_from_slice(&[0x78, 0x01]);
    if use_stored {
        for (idx, block) in filtered.chunks(MAX_STORED_BLOCK).enumerate() {
            let is_final = idx + 1 == block_count;
            let bfinal = u8::from(is_final);
            let len = u16::try_from(block.len())
                .map_err(|_| "stored block length exceeds u16::MAX".to_owned())?;
            let nlen = !len;
            zlib.push(bfinal);
            zlib.extend_from_slice(&len.to_le_bytes());
            zlib.extend_from_slice(&nlen.to_le_bytes());
            zlib.extend_from_slice(block);
        }
    } else {
        zlib.extend_from_slice(&deflated);
    }
    zlib.extend_from_slice(&adler32(&filtered).to_be_bytes());

    let total_est = 8 + (12 + 13) + (12 + zlib.len()) + 12;
    let mut png = Vec::with_capacity(total_est);
    png.extend_from_slice(&PNG_SIGNATURE);

    let mut ihdr = [0u8; 13];
    let w_u32 = u32::try_from(width).map_err(|_| "width exceeds u32".to_owned())?;
    let h_u32 = u32::try_from(height).map_err(|_| "height exceeds u32".to_owned())?;
    ihdr[0..4].copy_from_slice(&w_u32.to_be_bytes());
    ihdr[4..8].copy_from_slice(&h_u32.to_be_bytes());
    ihdr[8] = 8; // bit depth: 8
    ihdr[9] = 6; // color type: RGBA
    ihdr[10] = 0; // compression method: DEFLATE
    ihdr[11] = 0; // filter method: adaptive
    ihdr[12] = 0; // interlace method: none
    push_chunk(&mut png, b"IHDR", &ihdr)?;

    push_chunk(&mut png, b"IDAT", &zlib)?;
    push_chunk(&mut png, b"IEND", &[])?;

    Ok(png)
}

#[cfg(test)]
mod tests {
    use super::encode_png_rgba8;
    use crate::png::decode_png;

    #[test]
    fn round_trip_1x1() {
        let pixels = [12, 34, 56, 255];
        let Ok(encoded) = encode_png_rgba8(1, 1, &pixels) else {
            panic!("encode_png_rgba8 failed for 1x1");
        };
        let Ok(decoded) = decode_png(&encoded, 16) else {
            panic!("decode_png failed for 1x1");
        };
        assert_eq!(decoded.width, 1);
        assert_eq!(decoded.height, 1);
        assert_eq!(decoded.data, pixels);
    }

    #[test]
    fn round_trip_7x5_gradient() {
        let (w, h) = (7, 5);
        let mut pixels = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                let r = ((x * 255) / (w - 1)) as u8;
                let g = ((y * 255) / (h - 1)) as u8;
                let b = ((x + y) * 20) as u8;
                let a = 200u8.saturating_add((x as u8) * 5);
                pixels.extend_from_slice(&[r, g, b, a]);
            }
        }
        let Ok(encoded) = encode_png_rgba8(w, h, &pixels) else {
            panic!("encode_png_rgba8 failed for 7x5");
        };
        let Ok(decoded) = decode_png(&encoded, 1024) else {
            panic!("decode_png failed for 7x5");
        };
        assert_eq!(decoded.width, 7);
        assert_eq!(decoded.height, 5);
        assert_eq!(decoded.data, pixels);
    }

    #[test]
    fn round_trip_300x300_multi_stored_blocks() {
        let (w, h) = (300, 300);
        let mut pixels = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                let r = (x & 0xFF) as u8;
                let g = (y & 0xFF) as u8;
                let b = ((x ^ y) & 0xFF) as u8;
                let a = 255;
                pixels.extend_from_slice(&[r, g, b, a]);
            }
        }
        assert!(pixels.len() > 65535);
        let Ok(encoded) = encode_png_rgba8(w, h, &pixels) else {
            panic!("encode_png_rgba8 failed for 300x300");
        };
        let Ok(decoded) = decode_png(&encoded, 100_000) else {
            panic!("decode_png failed for 300x300");
        };
        assert_eq!(decoded.width, 300);
        assert_eq!(decoded.height, 300);
        assert_eq!(decoded.data, pixels);
    }

    #[test]
    fn deflate_png_roundtrips_and_compresses() {
        let (w, h) = (128, 128);
        let mut pixels = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                if x < 64 && y < 64 {
                    // Solid color block.
                    pixels.extend_from_slice(&[40, 120, 220, 255]);
                } else {
                    // Smooth gradient region.
                    let r = ((x * 2) & 0xFF) as u8;
                    let g = ((y * 2) & 0xFF) as u8;
                    let b = (((x + y) / 2) & 0xFF) as u8;
                    pixels.extend_from_slice(&[r, g, b, 255]);
                }
            }
        }
        let Ok(png) = encode_png_rgba8(w, h, &pixels) else {
            panic!("encode_png_rgba8 failed for 128x128");
        };
        let Ok(decoded) = decode_png(&png, 100_000) else {
            panic!("decode_png failed for 128x128");
        };
        assert_eq!(decoded.width, w as u32);
        assert_eq!(decoded.height, h as u32);
        assert_eq!(decoded.data, pixels);
        assert!(
            png.len() < w * h * 4 / 3,
            "expected >3x compression, got {} bytes for {} raw bytes",
            png.len(),
            w * h * 4
        );
    }

    #[test]
    fn invalid_inputs_return_err() {
        assert!(encode_png_rgba8(0, 4, &[]).is_err());
        assert!(encode_png_rgba8(4, 0, &[]).is_err());
        assert!(encode_png_rgba8(2, 2, &[0u8; 15]).is_err());
        assert!(encode_png_rgba8(2, 2, &[0u8; 17]).is_err());
    }
}
