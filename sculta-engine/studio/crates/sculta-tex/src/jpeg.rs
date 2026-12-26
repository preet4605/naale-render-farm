//! Pure-Rust baseline and extended sequential JPEG decoder producing RGBA8 pixels.

use std::f32::consts::PI;
use std::fmt;

use crate::png::Rgba8;

/// Errors returned while decoding a JPEG byte stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JpegError {
    /// Input did not start with the JPEG SOI marker (`0xFF 0xD8`).
    BadSignature,
    /// Input ended before the JPEG image stream completed.
    Truncated,
    /// Unsupported JPEG coding mode, precision, or subsampling configuration.
    Unsupported(String),
    /// Malformed marker, Huffman code, or scan data.
    InvalidData(String),
    /// Image pixel count exceeded `max_pixels`.
    TooLarge,
}

impl fmt::Display for JpegError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadSignature => write!(f, "invalid JPEG signature"),
            Self::Truncated => write!(f, "truncated JPEG stream"),
            Self::Unsupported(msg) => write!(f, "unsupported JPEG feature: {msg}"),
            Self::InvalidData(msg) => write!(f, "invalid JPEG data: {msg}"),
            Self::TooLarge => write!(f, "JPEG image exceeds maximum allowed pixels"),
        }
    }
}

impl std::error::Error for JpegError {}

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

#[derive(Clone)]
struct HuffmanTable {
    mincode: [i32; 17],
    maxcode: [i32; 17],
    valptr: [i32; 17],
    symbols: Vec<u8>,
}

impl HuffmanTable {
    fn from_counts_and_symbols(counts: &[u8; 16], symbols: Vec<u8>) -> Self {
        let mut mincode = [0i32; 17];
        let mut maxcode = [-1i32; 17];
        let mut valptr = [0i32; 17];

        let mut code: i32 = 0;
        let mut sym_idx: i32 = 0;
        for len in 1..=16 {
            let count = counts[len - 1] as i32;
            if count > 0 {
                valptr[len] = sym_idx;
                mincode[len] = code;
                code += count - 1;
                maxcode[len] = code;
                code += 1;
                sym_idx += count;
            }
            code <<= 1;
        }

        Self {
            mincode,
            maxcode,
            valptr,
            symbols,
        }
    }
}

#[derive(Clone, Copy)]
struct ComponentSpec {
    id: u8,
    h_samp: u8,
    v_samp: u8,
    qt_id: u8,
}

struct FrameInfo {
    width: u16,
    height: u16,
    components: Vec<ComponentSpec>,
    max_h: u8,
    max_v: u8,
}

struct BitReader<'a> {
    bytes: &'a [u8],
    pos: usize,
    bit_buf: u32,
    bit_count: u8,
}

impl<'a> BitReader<'a> {
    fn new(bytes: &'a [u8], pos: usize) -> Self {
        Self {
            bytes,
            pos,
            bit_buf: 0,
            bit_count: 0,
        }
    }

    fn align_to_byte(&mut self) {
        self.bit_buf = 0;
        self.bit_count = 0;
    }

    fn next_entropy_byte(&mut self) -> Result<u8, JpegError> {
        let b = self
            .bytes
            .get(self.pos)
            .copied()
            .ok_or(JpegError::Truncated)?;
        self.pos += 1;
        if b == 0xFF {
            loop {
                let b2 = self
                    .bytes
                    .get(self.pos)
                    .copied()
                    .ok_or(JpegError::Truncated)?;
                self.pos += 1;
                if b2 == 0x00 {
                    return Ok(0xFF);
                }
                if b2 == 0xFF {
                    continue;
                }
                return Err(JpegError::InvalidData(format!(
                    "unexpected marker 0xFF{b2:02X} inside entropy stream"
                )));
            }
        }
        Ok(b)
    }

    fn read_bit(&mut self) -> Result<u32, JpegError> {
        if self.bit_count == 0 {
            let byte = self.next_entropy_byte()?;
            self.bit_buf = byte as u32;
            self.bit_count = 8;
        }
        self.bit_count -= 1;
        Ok((self.bit_buf >> self.bit_count) & 1)
    }

    fn read_bits(&mut self, count: u8) -> Result<i32, JpegError> {
        let mut val = 0i32;
        for _ in 0..count {
            val = (val << 1) | (self.read_bit()? as i32);
        }
        Ok(val)
    }

    fn decode_huffman(&mut self, table: &HuffmanTable) -> Result<u8, JpegError> {
        let mut code: i32 = 0;
        for len in 1..=16 {
            code = (code << 1) | (self.read_bit()? as i32);
            if code <= table.maxcode[len] {
                let idx = (table.valptr[len] + (code - table.mincode[len])) as usize;
                return table.symbols.get(idx).copied().ok_or_else(|| {
                    JpegError::InvalidData("huffman symbol index out of range".into())
                });
            }
        }
        Err(JpegError::InvalidData("invalid huffman code".into()))
    }

    fn consume_restart_marker(&mut self) -> Result<(), JpegError> {
        self.align_to_byte();
        while let Some(&b) = self.bytes.get(self.pos) {
            if b == 0xFF {
                self.pos += 1;
                while self.bytes.get(self.pos) == Some(&0xFF) {
                    self.pos += 1;
                }
                let marker = self
                    .bytes
                    .get(self.pos)
                    .copied()
                    .ok_or(JpegError::Truncated)?;
                self.pos += 1;
                if (0xD0..=0xD7).contains(&marker) {
                    return Ok(());
                }
                return Err(JpegError::InvalidData(format!(
                    "expected RSTm marker, found 0xFF{marker:02X}"
                )));
            } else {
                return Err(JpegError::InvalidData(
                    "missing RSTm marker at restart interval".into(),
                ));
            }
        }
        Err(JpegError::Truncated)
    }
}

#[inline]
fn extend(v: i32, t: u8) -> i32 {
    if t == 0 {
        return 0;
    }
    let threshold = 1i32 << (t - 1);
    if v < threshold {
        v - ((1i32 << t) - 1)
    } else {
        v
    }
}

fn build_idct_cos_table() -> [[f32; 8]; 8] {
    let mut table = [[0.0_f32; 8]; 8];
    let inv_sqrt2 = std::f32::consts::FRAC_1_SQRT_2;
    for (u, row) in table.iter_mut().enumerate() {
        let cu = if u == 0 { inv_sqrt2 } else { 1.0 };
        for (x, cell) in row.iter_mut().enumerate() {
            *cell = 0.5 * cu * (((2 * x + 1) * u) as f32 * PI / 16.0).cos();
        }
    }
    table
}

fn idct_8x8(coeffs: &[i32; 64], cos_table: &[[f32; 8]; 8], out: &mut [u8; 64]) {
    let mut tmp = [0.0_f32; 64];

    // 1D IDCT on rows
    for y in 0..8 {
        let row_off = y * 8;
        for x in 0..8 {
            let mut sum = 0.0_f32;
            for u in 0..8 {
                sum += (coeffs[row_off + u] as f32) * cos_table[u][x];
            }
            tmp[row_off + x] = sum;
        }
    }

    // 1D IDCT on columns + level shift (+128) + clamp [0, 255]
    for x in 0..8 {
        for y in 0..8 {
            let mut sum = 0.0_f32;
            for v in 0..8 {
                sum += tmp[v * 8 + x] * cos_table[v][y];
            }
            let val = (sum + 128.0).round().clamp(0.0, 255.0) as u8;
            out[y * 8 + x] = val;
        }
    }
}

fn decode_block(
    reader: &mut BitReader<'_>,
    dc_table: &HuffmanTable,
    ac_table: &HuffmanTable,
    qt: &[u16; 64],
    dc_pred: &mut i32,
    cos_table: &[[f32; 8]; 8],
    out: &mut [u8; 64],
) -> Result<(), JpegError> {
    let mut zz = [0i32; 64];

    let dc_cat = reader.decode_huffman(dc_table)?;
    if dc_cat > 15 {
        return Err(JpegError::InvalidData(format!(
            "invalid DC category {dc_cat}"
        )));
    }
    let dc_bits = reader.read_bits(dc_cat)?;
    let dc_diff = extend(dc_bits, dc_cat);
    *dc_pred = dc_pred.wrapping_add(dc_diff);
    zz[0] = *dc_pred;

    let mut k = 1usize;
    while k < 64 {
        let rs = reader.decode_huffman(ac_table)?;
        let run = (rs >> 4) as usize;
        let size = rs & 0x0F;
        if size == 0 {
            if run == 0 {
                break; // EOB
            }
            if run == 15 {
                k += 16; // ZRL
                continue;
            }
            return Err(JpegError::InvalidData(format!(
                "invalid AC symbol 0x{rs:02X}"
            )));
        }
        k += run;
        if k >= 64 {
            return Err(JpegError::InvalidData(
                "AC coefficient index out of range".into(),
            ));
        }
        let ac_bits = reader.read_bits(size)?;
        zz[k] = extend(ac_bits, size);
        k += 1;
    }

    let mut natural = [0i32; 64];
    for i in 0..64 {
        natural[ZIGZAG[i]] = zz[i].saturating_mul(qt[i] as i32);
    }

    idct_8x8(&natural, cos_table, out);
    Ok(())
}

fn read_u16_be(bytes: &[u8], pos: &mut usize) -> Result<u16, JpegError> {
    let hi = bytes.get(*pos).copied().ok_or(JpegError::Truncated)?;
    let lo = bytes.get(*pos + 1).copied().ok_or(JpegError::Truncated)?;
    *pos += 2;
    Ok(u16::from_be_bytes([hi, lo]))
}

fn read_u8(bytes: &[u8], pos: &mut usize) -> Result<u8, JpegError> {
    let b = bytes.get(*pos).copied().ok_or(JpegError::Truncated)?;
    *pos += 1;
    Ok(b)
}

fn sample_plane_bilinear(
    plane: &[u8],
    plane_w: usize,
    plane_h: usize,
    h_samp: u8,
    v_samp: u8,
    max_h: u8,
    max_v: u8,
    x: usize,
    y: usize,
) -> f32 {
    if h_samp == max_h && v_samp == max_v {
        return plane.get(y * plane_w + x).copied().unwrap_or(0) as f32;
    }

    let sx = ((x as f32 + 0.5) * (h_samp as f32 / max_h as f32) - 0.5)
        .clamp(0.0, (plane_w.saturating_sub(1)) as f32);
    let sy = ((y as f32 + 0.5) * (v_samp as f32 / max_v as f32) - 0.5)
        .clamp(0.0, (plane_h.saturating_sub(1)) as f32);

    let x0 = sx.floor() as usize;
    let y0 = sy.floor() as usize;
    let x1 = (x0 + 1).min(plane_w.saturating_sub(1));
    let y1 = (y0 + 1).min(plane_h.saturating_sub(1));
    let tx = sx - (x0 as f32);
    let ty = sy - (y0 as f32);

    let c00 = plane.get(y0 * plane_w + x0).copied().unwrap_or(0) as f32;
    let c10 = plane.get(y0 * plane_w + x1).copied().unwrap_or(0) as f32;
    let c01 = plane.get(y1 * plane_w + x0).copied().unwrap_or(0) as f32;
    let c11 = plane.get(y1 * plane_w + x1).copied().unwrap_or(0) as f32;

    let top = c00 + (c10 - c00) * tx;
    let bot = c01 + (c11 - c01) * tx;
    top + (bot - top) * ty
}

/// Decodes a baseline (`SOF0`) or extended sequential (`SOF1`) JPEG byte stream into [`Rgba8`].
pub fn decode_jpeg(bytes: &[u8], max_pixels: u64) -> Result<Rgba8, JpegError> {
    if bytes.len() < 2 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return Err(JpegError::BadSignature);
    }

    let mut pos = 2usize;
    let mut quant_tables: [Option<[u16; 64]>; 4] = [None, None, None, None];
    let mut dc_tables: [Option<HuffmanTable>; 4] = [None, None, None, None];
    let mut ac_tables: [Option<HuffmanTable>; 4] = [None, None, None, None];
    let mut restart_interval: u16 = 0;
    let mut frame: Option<FrameInfo> = None;
    let mut planes: Vec<Vec<u8>> = Vec::new();
    let mut plane_dims: Vec<(usize, usize)> = Vec::new();
    let mut decoded_any_scan = false;
    let cos_table = build_idct_cos_table();

    while pos < bytes.len() {
        // Find next marker
        let first = read_u8(bytes, &mut pos)?;
        if first != 0xFF {
            return Err(JpegError::InvalidData(format!(
                "expected marker prefix 0xFF, got 0x{first:02X}"
            )));
        }
        let mut marker = read_u8(bytes, &mut pos)?;
        while marker == 0xFF {
            marker = read_u8(bytes, &mut pos)?;
        }

        match marker {
            0x00 => {
                return Err(JpegError::InvalidData(
                    "unexpected 0xFF00 outside scan".into(),
                ));
            }
            0xD9 => {
                // EOI
                break;
            }
            0xD0..=0xD7 | 0x01 => {
                // RSTm / TEM (no length)
                continue;
            }
            0xE0..=0xEF | 0xFE | 0xDC | 0xDF => {
                // APP0..APP15, COM, DNL, EXP
                let len = read_u16_be(bytes, &mut pos)? as usize;
                if len < 2 {
                    return Err(JpegError::InvalidData("segment length < 2".into()));
                }
                let skip = len - 2;
                let end = pos.checked_add(skip).ok_or(JpegError::Truncated)?;
                if end > bytes.len() {
                    return Err(JpegError::Truncated);
                }
                pos = end;
            }
            0xDB => {
                // DQT
                let len = read_u16_be(bytes, &mut pos)? as usize;
                if len < 2 {
                    return Err(JpegError::InvalidData("DQT length < 2".into()));
                }
                let end = pos.checked_add(len - 2).ok_or(JpegError::Truncated)?;
                if end > bytes.len() {
                    return Err(JpegError::Truncated);
                }
                while pos < end {
                    let pq_tq = read_u8(bytes, &mut pos)?;
                    let pq = pq_tq >> 4;
                    let tq = (pq_tq & 0x0F) as usize;
                    if tq >= 4 {
                        return Err(JpegError::InvalidData(format!("invalid DQT id {tq}")));
                    }
                    let mut qt = [0u16; 64];
                    match pq {
                        0 => {
                            if pos + 64 > end {
                                return Err(JpegError::Truncated);
                            }
                            for entry in &mut qt {
                                *entry = read_u8(bytes, &mut pos)? as u16;
                            }
                        }
                        1 => {
                            if pos + 128 > end {
                                return Err(JpegError::Truncated);
                            }
                            for entry in &mut qt {
                                *entry = read_u16_be(bytes, &mut pos)?;
                            }
                        }
                        _ => {
                            return Err(JpegError::InvalidData(format!(
                                "invalid DQT precision {pq}"
                            )));
                        }
                    }
                    quant_tables[tq] = Some(qt);
                }
            }
            0xC4 => {
                // DHT
                let len = read_u16_be(bytes, &mut pos)? as usize;
                if len < 2 {
                    return Err(JpegError::InvalidData("DHT length < 2".into()));
                }
                let end = pos.checked_add(len - 2).ok_or(JpegError::Truncated)?;
                if end > bytes.len() {
                    return Err(JpegError::Truncated);
                }
                while pos < end {
                    let tc_th = read_u8(bytes, &mut pos)?;
                    let tc = tc_th >> 4;
                    let th = (tc_th & 0x0F) as usize;
                    if tc > 1 || th >= 4 {
                        return Err(JpegError::InvalidData(format!(
                            "invalid DHT class/id {tc}/{th}"
                        )));
                    }
                    if pos + 16 > end {
                        return Err(JpegError::Truncated);
                    }
                    let mut counts = [0u8; 16];
                    let mut total = 0usize;
                    for c in &mut counts {
                        let v = read_u8(bytes, &mut pos)?;
                        *c = v;
                        total += v as usize;
                    }
                    if total > 256 || pos + total > end {
                        return Err(JpegError::InvalidData("invalid DHT symbol count".into()));
                    }
                    let symbols = bytes[pos..pos + total].to_vec();
                    pos += total;
                    let table = HuffmanTable::from_counts_and_symbols(&counts, symbols);
                    if tc == 0 {
                        dc_tables[th] = Some(table);
                    } else {
                        ac_tables[th] = Some(table);
                    }
                }
            }
            0xDD => {
                // DRI
                let len = read_u16_be(bytes, &mut pos)? as usize;
                if len != 4 {
                    return Err(JpegError::InvalidData("invalid DRI length".into()));
                }
                restart_interval = read_u16_be(bytes, &mut pos)?;
            }
            0xC0 | 0xC1 => {
                // One frame can contain multiple scans but not repeated SOFs.
                // Reject before allocating/replacing component planes. Otherwise
                // a small first-frame header could conceal a larger allocation.
                if frame.is_some() {
                    return Err(JpegError::InvalidData("duplicate SOF frame header".into()));
                }
                // SOF0 (baseline) / SOF1 (extended sequential)
                let len = read_u16_be(bytes, &mut pos)? as usize;
                if len < 8 {
                    return Err(JpegError::InvalidData("SOF length < 8".into()));
                }
                let end = pos.checked_add(len - 2).ok_or(JpegError::Truncated)?;
                if end > bytes.len() {
                    return Err(JpegError::Truncated);
                }

                let precision = read_u8(bytes, &mut pos)?;
                if precision != 8 {
                    return Err(JpegError::Unsupported(format!(
                        "sample precision {precision}"
                    )));
                }
                let height = read_u16_be(bytes, &mut pos)?;
                let width = read_u16_be(bytes, &mut pos)?;
                let num_components = read_u8(bytes, &mut pos)?;

                if width == 0 || height == 0 {
                    return Err(JpegError::InvalidData("zero image dimensions".into()));
                }
                let total_pixels = (width as u64) * (height as u64);
                if total_pixels > max_pixels {
                    return Err(JpegError::TooLarge);
                }
                if num_components != 1 && num_components != 3 {
                    return Err(JpegError::Unsupported(format!(
                        "component count {num_components}"
                    )));
                }
                if pos + (num_components as usize) * 3 != end {
                    return Err(JpegError::InvalidData(
                        "SOF component length mismatch".into(),
                    ));
                }

                let mut components = Vec::with_capacity(num_components as usize);
                let mut max_h = 1u8;
                let mut max_v = 1u8;
                for _ in 0..num_components {
                    let id = read_u8(bytes, &mut pos)?;
                    let hv = read_u8(bytes, &mut pos)?;
                    let h_samp = hv >> 4;
                    let v_samp = hv & 0x0F;
                    let qt_id = read_u8(bytes, &mut pos)?;
                    if h_samp == 0 || v_samp == 0 || h_samp > 2 || v_samp > 2 {
                        return Err(JpegError::Unsupported(format!(
                            "sampling factor {h_samp}x{v_samp}"
                        )));
                    }
                    if qt_id >= 4 {
                        return Err(JpegError::InvalidData(format!("invalid qt_id {qt_id}")));
                    }
                    max_h = max_h.max(h_samp);
                    max_v = max_v.max(v_samp);
                    components.push(ComponentSpec {
                        id,
                        h_samp,
                        v_samp,
                        qt_id,
                    });
                }

                if num_components == 3
                    && (components[1].h_samp != 1
                        || components[1].v_samp != 1
                        || components[2].h_samp != 1
                        || components[2].v_samp != 1)
                {
                    return Err(JpegError::Unsupported(
                        "chroma sampling factor other than 1x1".into(),
                    ));
                }

                let mcu_w = (max_h as usize) * 8;
                let mcu_h = (max_v as usize) * 8;
                let mcu_cols = (width as usize).div_ceil(mcu_w);
                let mcu_rows = (height as usize).div_ceil(mcu_h);

                planes.clear();
                plane_dims.clear();
                for c in &components {
                    let pw = mcu_cols * (c.h_samp as usize) * 8;
                    let ph = mcu_rows * (c.v_samp as usize) * 8;
                    planes.push(vec![0u8; pw * ph]);
                    plane_dims.push((pw, ph));
                }

                frame = Some(FrameInfo {
                    width,
                    height,
                    components,
                    max_h,
                    max_v,
                });
            }
            0xC2..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                return Err(JpegError::Unsupported(format!(
                    "SOF marker 0xFF{marker:02X}"
                )));
            }
            0xDA => {
                // SOS
                let f = frame
                    .as_ref()
                    .ok_or_else(|| JpegError::InvalidData("SOS before SOF".into()))?;
                let len = read_u16_be(bytes, &mut pos)? as usize;
                if len < 6 {
                    return Err(JpegError::InvalidData("SOS length < 6".into()));
                }
                let end = pos.checked_add(len - 2).ok_or(JpegError::Truncated)?;
                if end > bytes.len() {
                    return Err(JpegError::Truncated);
                }

                let ns = read_u8(bytes, &mut pos)? as usize;
                if ns == 0 || ns > f.components.len() || pos + ns * 2 + 3 != end {
                    return Err(JpegError::InvalidData("invalid SOS component count".into()));
                }

                let mut scan_comps = Vec::with_capacity(ns);
                for _ in 0..ns {
                    let comp_id = read_u8(bytes, &mut pos)?;
                    let td_ta = read_u8(bytes, &mut pos)?;
                    let dc_id = (td_ta >> 4) as usize;
                    let ac_id = (td_ta & 0x0F) as usize;
                    if dc_id >= 4 || ac_id >= 4 {
                        return Err(JpegError::InvalidData(
                            "invalid Huffman table selector".into(),
                        ));
                    }
                    let comp_idx = f
                        .components
                        .iter()
                        .position(|c| c.id == comp_id)
                        .ok_or_else(|| {
                            JpegError::InvalidData(format!("unknown component id {comp_id}"))
                        })?;
                    scan_comps.push((comp_idx, dc_id, ac_id));
                }

                let ss = read_u8(bytes, &mut pos)?;
                let se = read_u8(bytes, &mut pos)?;
                let ah_al = read_u8(bytes, &mut pos)?;
                if ss != 0 || se != 63 || ah_al != 0 {
                    return Err(JpegError::Unsupported(
                        "progressive or lossless scan parameters".into(),
                    ));
                }

                let mut reader = BitReader::new(bytes, pos);
                let mut dc_pred = [0i32; 4];
                let mut block_pixels = [0u8; 64];

                if ns == 1 {
                    let (comp_idx, dc_id, ac_id) = scan_comps[0];
                    let comp = f.components[comp_idx];
                    let dc_table = dc_tables[dc_id]
                        .as_ref()
                        .ok_or_else(|| JpegError::InvalidData("missing DC table".into()))?;
                    let ac_table = ac_tables[ac_id]
                        .as_ref()
                        .ok_or_else(|| JpegError::InvalidData("missing AC table".into()))?;
                    let qt = quant_tables[comp.qt_id as usize]
                        .as_ref()
                        .ok_or_else(|| JpegError::InvalidData("missing DQT table".into()))?;

                    let (pw, _) = plane_dims[comp_idx];
                    let comp_w =
                        (f.width as usize * comp.h_samp as usize).div_ceil(f.max_h as usize);
                    let comp_h =
                        (f.height as usize * comp.v_samp as usize).div_ceil(f.max_v as usize);
                    let blocks_x = comp_w.div_ceil(8);
                    let blocks_y = comp_h.div_ceil(8);
                    let total_mcus = blocks_x * blocks_y;

                    for mcu_idx in 0..total_mcus {
                        if restart_interval > 0
                            && mcu_idx > 0
                            && (mcu_idx % (restart_interval as usize)) == 0
                        {
                            reader.consume_restart_marker()?;
                            dc_pred = [0i32; 4];
                        }
                        let bx = mcu_idx % blocks_x;
                        let by = mcu_idx / blocks_x;
                        decode_block(
                            &mut reader,
                            dc_table,
                            ac_table,
                            qt,
                            &mut dc_pred[comp_idx],
                            &cos_table,
                            &mut block_pixels,
                        )?;
                        let plane = &mut planes[comp_idx];
                        for row in 0..8 {
                            let dst_start = (by * 8 + row) * pw + bx * 8;
                            plane[dst_start..dst_start + 8]
                                .copy_from_slice(&block_pixels[row * 8..row * 8 + 8]);
                        }
                    }
                } else {
                    let mcu_w = (f.max_h as usize) * 8;
                    let mcu_h = (f.max_v as usize) * 8;
                    let mcu_cols = (f.width as usize).div_ceil(mcu_w);
                    let mcu_rows = (f.height as usize).div_ceil(mcu_h);
                    let total_mcus = mcu_cols * mcu_rows;

                    for mcu_idx in 0..total_mcus {
                        if restart_interval > 0
                            && mcu_idx > 0
                            && (mcu_idx % (restart_interval as usize)) == 0
                        {
                            reader.consume_restart_marker()?;
                            dc_pred = [0i32; 4];
                        }
                        let mcu_x = mcu_idx % mcu_cols;
                        let mcu_y = mcu_idx / mcu_cols;

                        for &(comp_idx, dc_id, ac_id) in &scan_comps {
                            let comp = f.components[comp_idx];
                            let dc_table = dc_tables[dc_id]
                                .as_ref()
                                .ok_or_else(|| JpegError::InvalidData("missing DC table".into()))?;
                            let ac_table = ac_tables[ac_id]
                                .as_ref()
                                .ok_or_else(|| JpegError::InvalidData("missing AC table".into()))?;
                            let qt =
                                quant_tables[comp.qt_id as usize].as_ref().ok_or_else(|| {
                                    JpegError::InvalidData("missing DQT table".into())
                                })?;

                            let (pw, _) = plane_dims[comp_idx];
                            let plane = &mut planes[comp_idx];

                            for vy in 0..(comp.v_samp as usize) {
                                for hx in 0..(comp.h_samp as usize) {
                                    decode_block(
                                        &mut reader,
                                        dc_table,
                                        ac_table,
                                        qt,
                                        &mut dc_pred[comp_idx],
                                        &cos_table,
                                        &mut block_pixels,
                                    )?;
                                    let bx = mcu_x * (comp.h_samp as usize) + hx;
                                    let by = mcu_y * (comp.v_samp as usize) + vy;
                                    for row in 0..8 {
                                        let dst_start = (by * 8 + row) * pw + bx * 8;
                                        plane[dst_start..dst_start + 8]
                                            .copy_from_slice(&block_pixels[row * 8..row * 8 + 8]);
                                    }
                                }
                            }
                        }
                    }
                }

                pos = reader.pos;
                decoded_any_scan = true;
            }
            _ => {
                // Unknown marker with length
                let len = read_u16_be(bytes, &mut pos)? as usize;
                if len < 2 {
                    return Err(JpegError::InvalidData("marker segment length < 2".into()));
                }
                let end = pos.checked_add(len - 2).ok_or(JpegError::Truncated)?;
                if end > bytes.len() {
                    return Err(JpegError::Truncated);
                }
                pos = end;
            }
        }
    }

    let f = frame.ok_or_else(|| JpegError::InvalidData("missing SOF marker".into()))?;
    if !decoded_any_scan {
        return Err(JpegError::Truncated);
    }

    let w = f.width as usize;
    let h = f.height as usize;
    let mut rgba = Vec::with_capacity(w * h * 4);

    if f.components.len() == 1 {
        let (pw, _) = plane_dims[0];
        let y_plane = &planes[0];
        for y in 0..h {
            for x in 0..w {
                let luma = y_plane[y * pw + x];
                rgba.extend_from_slice(&[luma, luma, luma, 255]);
            }
        }
    } else {
        let (yw, yh) = plane_dims[0];
        let (cbw, cbh) = plane_dims[1];
        let (crw, crh) = plane_dims[2];
        let yc = f.components[0];
        let cbc = f.components[1];
        let crc = f.components[2];

        for y in 0..h {
            for x in 0..w {
                let y_val = sample_plane_bilinear(
                    &planes[0], yw, yh, yc.h_samp, yc.v_samp, f.max_h, f.max_v, x, y,
                );
                let cb_val = sample_plane_bilinear(
                    &planes[1], cbw, cbh, cbc.h_samp, cbc.v_samp, f.max_h, f.max_v, x, y,
                ) - 128.0;
                let cr_val = sample_plane_bilinear(
                    &planes[2], crw, crh, crc.h_samp, crc.v_samp, f.max_h, f.max_v, x, y,
                ) - 128.0;

                let r = (y_val + 1.402 * cr_val).round().clamp(0.0, 255.0) as u8;
                let g = (y_val - 0.344136 * cb_val - 0.714136 * cr_val)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                let b = (y_val + 1.772 * cb_val).round().clamp(0.0, 255.0) as u8;
                rgba.extend_from_slice(&[r, g, b, 255]);
            }
        }
    }

    Ok(Rgba8 {
        width: f.width as u32,
        height: f.height as u32,
        data: rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::{decode_jpeg, JpegError};

    struct BitWriter {
        bytes: Vec<u8>,
        cur_byte: u8,
        bit_count: u8,
    }

    impl BitWriter {
        fn new() -> Self {
            Self {
                bytes: Vec::new(),
                cur_byte: 0,
                bit_count: 0,
            }
        }

        fn push_bit(&mut self, bit: u8) {
            self.cur_byte = (self.cur_byte << 1) | (bit & 1);
            self.bit_count += 1;
            if self.bit_count == 8 {
                self.bytes.push(self.cur_byte);
                if self.cur_byte == 0xFF {
                    self.bytes.push(0x00);
                }
                self.cur_byte = 0;
                self.bit_count = 0;
            }
        }

        fn push_bits(&mut self, val: u32, count: u8) {
            for i in (0..count).rev() {
                self.push_bit(((val >> i) & 1) as u8);
            }
        }

        fn flush(mut self) -> Vec<u8> {
            if self.bit_count > 0 {
                let pad = 8 - self.bit_count;
                for _ in 0..pad {
                    self.push_bit(1);
                }
            }
            self.bytes
        }
    }

    fn encode_dc_value(writer: &mut BitWriter, diff: i32) {
        // Minimal DC Huffman table:
        // code 0 (1 bit) -> cat 0
        // code 10 (2 bits) -> cat 7
        // code 110 (3 bits) -> cat 8
        // code 1110 (4 bits) -> cat 9
        if diff == 0 {
            writer.push_bits(0b0, 1);
            return;
        }
        let abs_v = diff.unsigned_abs();
        let cat = (32 - abs_v.leading_zeros()) as u8;
        match cat {
            7 => writer.push_bits(0b10, 2),
            8 => writer.push_bits(0b110, 3),
            9 => writer.push_bits(0b1110, 4),
            _ => panic!("unexpected dc cat {cat} for diff {diff}"),
        }
        let bits = if diff > 0 {
            diff as u32
        } else {
            ((1i32 << cat) - 1 + diff) as u32
        };
        writer.push_bits(bits, cat);
    }

    fn write_minimal_dht(out: &mut Vec<u8>) {
        // DC table 0: len1=1 (cat 0), len2=1 (cat 7), len3=1 (cat 8), len4=1 (cat 9)
        let mut dc_payload = vec![0x00u8]; // tc=0, th=0
        let mut dc_counts = [0u8; 16];
        dc_counts[0] = 1;
        dc_counts[1] = 1;
        dc_counts[2] = 1;
        dc_counts[3] = 1;
        dc_payload.extend_from_slice(&dc_counts);
        dc_payload.extend_from_slice(&[0, 7, 8, 9]);

        // AC table 0: len1=1 (EOB=0x00)
        let mut ac_payload = vec![0x10u8]; // tc=1, th=0
        let mut ac_counts = [0u8; 16];
        ac_counts[0] = 1;
        ac_payload.extend_from_slice(&ac_counts);
        ac_payload.push(0x00);

        let total_len = 2 + dc_payload.len() + ac_payload.len();
        out.extend_from_slice(&[0xFF, 0xC4]);
        out.extend_from_slice(&(total_len as u16).to_be_bytes());
        out.extend_from_slice(&dc_payload);
        out.extend_from_slice(&ac_payload);
    }

    fn write_unit_dqt(out: &mut Vec<u8>) {
        out.extend_from_slice(&[0xFF, 0xDB]);
        out.extend_from_slice(&(67u16).to_be_bytes());
        out.push(0x00); // pq=0, tq=0
        out.extend_from_slice(&[1u8; 64]);
    }

    #[test]
    fn decode_jpeg_rejects_bad_signature_and_truncated() {
        assert_eq!(decode_jpeg(b"NOTJPEG", 1000), Err(JpegError::BadSignature));
        assert_eq!(
            decode_jpeg(&[0xFF, 0xD8, 0xFF], 1000),
            Err(JpegError::Truncated)
        );
    }

    #[test]
    fn decode_jpeg_rejects_too_large() {
        let mut jpg = vec![0xFF, 0xD8];
        // SOF0: 16x16 grayscale
        jpg.extend_from_slice(&[0xFF, 0xC0, 0, 11, 8, 0, 16, 0, 16, 1, 1, 0x11, 0]);
        jpg.extend_from_slice(&[0xFF, 0xD9]);
        assert_eq!(decode_jpeg(&jpg, 100), Err(JpegError::TooLarge));
    }

    #[test]
    fn duplicate_sof_rejected_before_second_frame_storage() {
        // Normal 8x8 baseline scan below would decode; prefixing an otherwise
        // valid 1x1 SOF must not fool a header-based memory or dimension limit.
        let mut jpg = vec![0xff, 0xd8];
        write_unit_dqt(&mut jpg);
        write_minimal_dht(&mut jpg);
        let pos = jpg.len();
        jpg.extend_from_slice(&[0xff, 0xc0, 0, 11, 8, 0, 8, 0, 8, 1, 1, 0x11, 0]);
        jpg.extend_from_slice(&[0xff, 0xda, 0, 8, 1, 1, 0x00, 0, 63, 0]);
        let mut bw = BitWriter::new();
        encode_dc_value(&mut bw, 256);
        bw.push_bits(0b0, 1);
        jpg.extend_from_slice(&bw.flush());
        jpg.extend_from_slice(&[0xff, 0xd9]);
        assert!(decode_jpeg(&jpg, 64).is_ok());
        jpg.splice(pos..pos, [0xff, 0xc0, 0, 11, 8, 0, 1, 0, 1, 1, 1, 0x11, 0]);
        assert_eq!(
            decode_jpeg(&jpg, 64),
            Err(JpegError::InvalidData("duplicate SOF frame header".into()))
        );
        // A much larger second frame must be stopped by duplicate-header
        // validation, not by checking its pixel count after entering the branch.
        jpg[pos + 13 + 7] = 16;
        jpg[pos + 13 + 8] = 0;
        assert_eq!(
            decode_jpeg(&jpg, 64),
            Err(JpegError::InvalidData("duplicate SOF frame header".into()))
        );
    }

    #[test]
    fn decode_jpeg_grayscale_8x8() {
        // Constant luma = 200 -> level-shifted = 72 -> DC coeff = 72 * 8 = 576?
        // Wait: F(0,0) = 0.25 * (1/sqrt(2))^2 * 64 * 72 = 8 * 72 = 576 -> cat 10!
        // Let's use luma = 160 -> level-shifted = 32 -> DC coeff = 32 * 8 = 256 (cat 9!).
        let mut jpg = vec![0xFF, 0xD8];
        write_unit_dqt(&mut jpg);
        write_minimal_dht(&mut jpg);

        // SOF0: 8x8, 1 component (id=1, 1x1, qt=0)
        jpg.extend_from_slice(&[0xFF, 0xC0, 0, 11, 8, 0, 8, 0, 8, 1, 1, 0x11, 0]);

        // SOS: 1 component (id=1, dc=0, ac=0)
        jpg.extend_from_slice(&[0xFF, 0xDA, 0, 8, 1, 1, 0x00, 0, 63, 0]);

        let mut bw = BitWriter::new();
        encode_dc_value(&mut bw, 256); // luma 128 + 32 = 160
        bw.push_bits(0b0, 1); // EOB
        jpg.extend_from_slice(&bw.flush());
        jpg.extend_from_slice(&[0xFF, 0xD9]);

        let img = decode_jpeg(&jpg, 1000).expect("valid 8x8 grayscale jpeg");
        assert_eq!(img.width, 8);
        assert_eq!(img.height, 8);
        assert_eq!(img.data.len(), 8 * 8 * 4);
        for px in img.data.chunks_exact(4) {
            assert!((px[0] as i32 - 160).abs() <= 1, "got luma {}", px[0]);
            assert_eq!(px[0], px[1]);
            assert_eq!(px[1], px[2]);
            assert_eq!(px[3], 255);
        }
    }

    #[test]
    fn decode_jpeg_ycbcr_420_16x16() {
        // Constant color: Y = 160 (DC=256), Cb = 96 (diff=-32 -> DC=-256), Cr = 192 (diff=+64 -> DC=512? wait 512 is cat 10).
        // Let's use Cb = 104 (diff=-24 -> DC=-192, cat 8), Cr = 160 (diff=+32 -> DC=256, cat 9).
        // Expected BT.601 RGB:
        // y=160, cb=-24, cr=+32
        // r = 160 + 1.402 * 32 = 204.86 -> 205
        // g = 160 - 0.344136 * (-24) - 0.714136 * 32 = 160 + 8.26 - 22.85 = 145.41 -> 145
        // b = 160 + 1.772 * (-24) = 117.47 -> 117
        let mut jpg = vec![0xFF, 0xD8];
        write_unit_dqt(&mut jpg);
        write_minimal_dht(&mut jpg);

        // SOF0: 16x16, 3 components: Y(1, 2x2, qt=0), Cb(2, 1x1, qt=0), Cr(3, 1x1, qt=0)
        jpg.extend_from_slice(&[
            0xFF, 0xC0, 0, 17, 8, 0, 16, 0, 16, 3, 1, 0x22, 0, 2, 0x11, 0, 3, 0x11, 0,
        ]);

        // SOS: 3 components
        jpg.extend_from_slice(&[0xFF, 0xDA, 0, 12, 3, 1, 0x00, 2, 0x00, 3, 0x00, 0, 63, 0]);

        let mut bw = BitWriter::new();
        // 4 Y blocks in 1 MCU
        encode_dc_value(&mut bw, 256);
        bw.push_bits(0b0, 1); // EOB
        for _ in 0..3 {
            encode_dc_value(&mut bw, 0); // diff=0 -> same DC 256
            bw.push_bits(0b0, 1);
        }
        // 1 Cb block
        encode_dc_value(&mut bw, -192);
        bw.push_bits(0b0, 1);
        // 1 Cr block
        encode_dc_value(&mut bw, 256);
        bw.push_bits(0b0, 1);

        jpg.extend_from_slice(&bw.flush());
        jpg.extend_from_slice(&[0xFF, 0xD9]);

        let img = decode_jpeg(&jpg, 1000).expect("valid 16x16 4:2:0 jpeg");
        assert_eq!(img.width, 16);
        assert_eq!(img.height, 16);
        assert_eq!(img.data.len(), 16 * 16 * 4);
        for px in img.data.chunks_exact(4) {
            assert!((px[0] as i32 - 205).abs() <= 2, "R got {}", px[0]);
            assert!((px[1] as i32 - 145).abs() <= 2, "G got {}", px[1]);
            assert!((px[2] as i32 - 117).abs() <= 2, "B got {}", px[2]);
            assert_eq!(px[3], 255);
        }
    }
}
