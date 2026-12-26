//! RFC 1950 zlib and RFC 1951 DEFLATE decompressor.

use std::fmt;

const MAX_BITS: usize = 15;
const MAX_CL_BITS: usize = 7;

const CL_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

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

/// Errors returned during DEFLATE or zlib decompression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InflateError {
    /// Input ended unexpectedly before the stream or block finished.
    Truncated,
    /// Invalid zlib header (CMF/FLG mismatch, unsupported method, or preset dictionary).
    BadHeader,
    /// Invalid DEFLATE block header or stored block length check failure.
    BadBlock,
    /// Malformed or oversubscribed Huffman code table or unassigned code in stream.
    BadHuffman,
    /// Invalid back-reference distance (zero, beyond output start, or reserved code).
    BadDistance,
    /// Decompressed output exceeded the caller-supplied `max_out` limit.
    OutputTooLarge,
    /// Trailing Adler-32 checksum did not match the decompressed data.
    BadChecksum,
}

impl fmt::Display for InflateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("truncated deflate/zlib stream"),
            Self::BadHeader => f.write_str("invalid zlib header"),
            Self::BadBlock => f.write_str("invalid deflate block"),
            Self::BadHuffman => f.write_str("invalid huffman table or code"),
            Self::BadDistance => f.write_str("invalid back-reference distance"),
            Self::OutputTooLarge => f.write_str("decompressed output exceeds limit"),
            Self::BadChecksum => f.write_str("adler-32 checksum mismatch"),
        }
    }
}

impl std::error::Error for InflateError {}

/// LSB-first bit reader that pulls one byte at a time so `pos` is always the exact
/// next unread byte boundary.
struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    bit_buf: u8,
    bit_count: u8,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            bit_buf: 0,
            bit_count: 0,
        }
    }

    fn read_bit(&mut self) -> Result<u32, InflateError> {
        if self.bit_count == 0 {
            let byte = self.data.get(self.pos).copied().ok_or(InflateError::Truncated)?;
            self.pos += 1;
            self.bit_buf = byte;
            self.bit_count = 8;
        }
        let bit = u32::from(self.bit_buf & 1);
        self.bit_buf >>= 1;
        self.bit_count -= 1;
        Ok(bit)
    }

    fn read_bits_lsb(&mut self, n: u8) -> Result<u32, InflateError> {
        let mut val = 0u32;
        for shift in 0..n {
            val |= self.read_bit()? << shift;
        }
        Ok(val)
    }

    fn align_to_byte(&mut self) {
        self.bit_buf = 0;
        self.bit_count = 0;
    }

    fn read_u16_le(&mut self) -> Result<u16, InflateError> {
        let b0 = self.data.get(self.pos).copied().ok_or(InflateError::Truncated)?;
        let b1 = self
            .data
            .get(self.pos + 1)
            .copied()
            .ok_or(InflateError::Truncated)?;
        self.pos += 2;
        Ok(u16::from_le_bytes([b0, b1]))
    }

    fn read_slice(&mut self, len: usize) -> Result<&'a [u8], InflateError> {
        let end = self.pos.checked_add(len).ok_or(InflateError::Truncated)?;
        let slice = self.data.get(self.pos..end).ok_or(InflateError::Truncated)?;
        self.pos = end;
        Ok(slice)
    }

    fn bytes_consumed(&self) -> usize {
        self.pos
    }
}

/// Canonical Huffman table with per-length counts and sorted symbols.
struct HuffmanTable {
    count: [u16; MAX_BITS + 1],
    symbols: Vec<u16>,
    max_len: usize,
}

impl HuffmanTable {
    fn from_lengths(lengths: &[u8], max_allowed_bits: usize) -> Result<Self, InflateError> {
        let mut count = [0u16; MAX_BITS + 1];
        let mut max_len = 0usize;

        for &len in lengths {
            let l = usize::from(len);
            if l > max_allowed_bits || l > MAX_BITS {
                return Err(InflateError::BadHuffman);
            }
            if l > 0 {
                if let Some(c) = count.get_mut(l) {
                    *c = c.checked_add(1).ok_or(InflateError::BadHuffman)?;
                }
                if l > max_len {
                    max_len = l;
                }
            }
        }

        if max_len == 0 {
            return Ok(Self {
                count,
                symbols: Vec::new(),
                max_len: 0,
            });
        }

        // Check for oversubscribed tree. Incomplete trees are permitted per RFC 1951
        // (e.g. single-code distance tree or unused distance tree).
        let mut left = 1u32;
        for bits in 1..=max_len {
            left <<= 1;
            let c = u32::from(count.get(bits).copied().unwrap_or(0));
            if c > left {
                return Err(InflateError::BadHuffman);
            }
            left -= c;
        }

        let mut offsets = [0usize; MAX_BITS + 1];
        let mut total = 0usize;
        for bits in 1..=max_len {
            if let Some(off) = offsets.get_mut(bits) {
                *off = total;
            }
            total += usize::from(count.get(bits).copied().unwrap_or(0));
        }

        let mut symbols = vec![0u16; total];
        for (sym, &len) in lengths.iter().enumerate() {
            let l = usize::from(len);
            if l > 0 {
                let off_slot = offsets.get_mut(l).ok_or(InflateError::BadHuffman)?;
                let dst = symbols.get_mut(*off_slot).ok_or(InflateError::BadHuffman)?;
                *dst = u16::try_from(sym).map_err(|_| InflateError::BadHuffman)?;
                *off_slot += 1;
            }
        }

        Ok(Self {
            count,
            symbols,
            max_len,
        })
    }

    fn decode(&self, reader: &mut BitReader<'_>) -> Result<u16, InflateError> {
        if self.max_len == 0 {
            return Err(InflateError::BadHuffman);
        }
        let mut code = 0u32;
        let mut first = 0u32;
        let mut index = 0usize;

        for len in 1..=self.max_len {
            code |= reader.read_bit()?;
            let c = u32::from(self.count.get(len).copied().unwrap_or(0));
            // Invariant: code >= first at every iteration.
            let diff = code - first;
            if diff < c {
                let sym_idx = index + diff as usize;
                return self
                    .symbols
                    .get(sym_idx)
                    .copied()
                    .ok_or(InflateError::BadHuffman);
            }
            index += c as usize;
            first += c;
            first <<= 1;
            code <<= 1;
        }

        Err(InflateError::BadHuffman)
    }
}

fn build_fixed_tables() -> Result<(HuffmanTable, HuffmanTable), InflateError> {
    let mut lit_lens = [0u8; 288];
    for slot in lit_lens.get_mut(0..=143).into_iter().flatten() {
        *slot = 8;
    }
    for slot in lit_lens.get_mut(144..=255).into_iter().flatten() {
        *slot = 9;
    }
    for slot in lit_lens.get_mut(256..=279).into_iter().flatten() {
        *slot = 7;
    }
    for slot in lit_lens.get_mut(280..=287).into_iter().flatten() {
        *slot = 8;
    }
    let dist_lens = [5u8; 32];
    let lit = HuffmanTable::from_lengths(&lit_lens, MAX_BITS)?;
    let dist = HuffmanTable::from_lengths(&dist_lens, MAX_BITS)?;
    Ok((lit, dist))
}

fn decode_dynamic_tables(
    reader: &mut BitReader<'_>,
) -> Result<(HuffmanTable, HuffmanTable), InflateError> {
    let hlit = reader.read_bits_lsb(5)? as usize + 257;
    if hlit > 286 {
        return Err(InflateError::BadBlock);
    }
    let hdist = reader.read_bits_lsb(5)? as usize + 1;
    if hdist > 30 {
        return Err(InflateError::BadBlock);
    }
    let hclen = reader.read_bits_lsb(4)? as usize + 4;

    let mut cl_lens = [0u8; 19];
    for &idx in CL_ORDER.get(..hclen).ok_or(InflateError::BadHuffman)? {
        let len = reader.read_bits_lsb(3)? as u8;
        if let Some(slot) = cl_lens.get_mut(idx) {
            *slot = len;
        }
    }

    let cl_table = HuffmanTable::from_lengths(&cl_lens, MAX_CL_BITS)?;
    let total_lens = hlit + hdist;
    let mut lengths = Vec::with_capacity(total_lens);

    while lengths.len() < total_lens {
        let sym = cl_table.decode(reader)?;
        match sym {
            0..=15 => lengths.push(sym as u8),
            16 => {
                let prev = lengths.last().copied().ok_or(InflateError::BadHuffman)?;
                let repeat = reader.read_bits_lsb(2)? as usize + 3;
                if lengths.len() + repeat > total_lens {
                    return Err(InflateError::BadHuffman);
                }
                lengths.resize(lengths.len() + repeat, prev);
            }
            17 => {
                let repeat = reader.read_bits_lsb(3)? as usize + 3;
                if lengths.len() + repeat > total_lens {
                    return Err(InflateError::BadHuffman);
                }
                lengths.resize(lengths.len() + repeat, 0);
            }
            18 => {
                let repeat = reader.read_bits_lsb(7)? as usize + 11;
                if lengths.len() + repeat > total_lens {
                    return Err(InflateError::BadHuffman);
                }
                lengths.resize(lengths.len() + repeat, 0);
            }
            _ => return Err(InflateError::BadHuffman),
        }
    }

    let lit_lens = lengths.get(..hlit).ok_or(InflateError::BadHuffman)?;
    if lit_lens.get(256).copied().unwrap_or(0) == 0 {
        return Err(InflateError::BadHuffman);
    }
    let dist_lens = lengths.get(hlit..).ok_or(InflateError::BadHuffman)?;

    let lit_table = HuffmanTable::from_lengths(lit_lens, MAX_BITS)?;
    let dist_table = HuffmanTable::from_lengths(dist_lens, MAX_BITS)?;
    Ok((lit_table, dist_table))
}

fn decode_huffman_block(
    reader: &mut BitReader<'_>,
    lit_table: &HuffmanTable,
    dist_table: &HuffmanTable,
    out: &mut Vec<u8>,
    max_out: usize,
) -> Result<(), InflateError> {
    loop {
        let sym = lit_table.decode(reader)?;
        match sym {
            0..=255 => {
                if out.len() >= max_out {
                    return Err(InflateError::OutputTooLarge);
                }
                out.push(sym as u8);
            }
            256 => return Ok(()),
            257..=285 => {
                let idx = usize::from(sym - 257);
                let base_len = usize::from(
                    LEN_BASE
                        .get(idx)
                        .copied()
                        .ok_or(InflateError::BadHuffman)?,
                );
                let extra_bits = LEN_EXTRA
                    .get(idx)
                    .copied()
                    .ok_or(InflateError::BadHuffman)?;
                let len = base_len + reader.read_bits_lsb(extra_bits)? as usize;

                let dist_sym = usize::from(dist_table.decode(reader)?);
                let base_dist = usize::from(
                    DIST_BASE
                        .get(dist_sym)
                        .copied()
                        .ok_or(InflateError::BadDistance)?,
                );
                let dist_extra = DIST_EXTRA
                    .get(dist_sym)
                    .copied()
                    .ok_or(InflateError::BadDistance)?;
                let distance = base_dist + reader.read_bits_lsb(dist_extra)? as usize;

                if distance == 0 || distance > out.len() {
                    return Err(InflateError::BadDistance);
                }
                let new_len = out
                    .len()
                    .checked_add(len)
                    .ok_or(InflateError::OutputTooLarge)?;
                if new_len > max_out {
                    return Err(InflateError::OutputTooLarge);
                }

                for _ in 0..len {
                    let src_idx = out
                        .len()
                        .checked_sub(distance)
                        .ok_or(InflateError::BadDistance)?;
                    let byte = out.get(src_idx).copied().ok_or(InflateError::BadDistance)?;
                    out.push(byte);
                }
            }
            _ => return Err(InflateError::BadHuffman),
        }
    }
}

fn deflate_decompress_with_len(
    data: &[u8],
    max_out: usize,
) -> Result<(Vec<u8>, usize), InflateError> {
    let mut reader = BitReader::new(data);
    let mut out = Vec::with_capacity(max_out.min(64 * 1024));

    loop {
        let bfinal = reader.read_bit()?;
        let btype = reader.read_bits_lsb(2)?;

        match btype {
            0 => {
                reader.align_to_byte();
                let len = reader.read_u16_le()?;
                let nlen = reader.read_u16_le()?;
                if len != !nlen {
                    return Err(InflateError::BadBlock);
                }
                let len_usize = usize::from(len);
                let new_len = out
                    .len()
                    .checked_add(len_usize)
                    .ok_or(InflateError::OutputTooLarge)?;
                if new_len > max_out {
                    return Err(InflateError::OutputTooLarge);
                }
                let payload = reader.read_slice(len_usize)?;
                out.extend_from_slice(payload);
            }
            1 => {
                let (lit_table, dist_table) = build_fixed_tables()?;
                decode_huffman_block(&mut reader, &lit_table, &dist_table, &mut out, max_out)?;
            }
            2 => {
                let (lit_table, dist_table) = decode_dynamic_tables(&mut reader)?;
                decode_huffman_block(&mut reader, &lit_table, &dist_table, &mut out, max_out)?;
            }
            _ => return Err(InflateError::BadBlock),
        }

        if bfinal == 1 {
            break;
        }
    }

    Ok((out, reader.bytes_consumed()))
}

/// Decompresses a raw RFC 1951 DEFLATE stream, failing with [`InflateError::OutputTooLarge`]
/// as soon as output would exceed `max_out` bytes.
pub fn deflate_decompress(data: &[u8], max_out: usize) -> Result<Vec<u8>, InflateError> {
    let (out, _) = deflate_decompress_with_len(data, max_out)?;
    Ok(out)
}

/// Decompresses an RFC 1950 zlib stream, verifying the CMF/FLG header and trailing Adler-32.
pub fn zlib_decompress(data: &[u8], max_out: usize) -> Result<Vec<u8>, InflateError> {
    let cmf = data.first().copied().ok_or(InflateError::Truncated)?;
    let flg = data.get(1).copied().ok_or(InflateError::Truncated)?;

    let cm = cmf & 0x0F;
    let cinfo = cmf >> 4;
    let fdict = (flg & 0x20) != 0;
    let check = (u16::from(cmf) * 256 + u16::from(flg)) % 31;

    if cm != 8 || cinfo > 7 || fdict || check != 0 {
        return Err(InflateError::BadHeader);
    }

    let payload = data.get(2..).ok_or(InflateError::Truncated)?;
    let (out, consumed) = deflate_decompress_with_len(payload, max_out)?;

    let trailer_start = 2 + consumed;
    let trailer_end = trailer_start
        .checked_add(4)
        .ok_or(InflateError::Truncated)?;
    let trailer = data
        .get(trailer_start..trailer_end)
        .ok_or(InflateError::Truncated)?;
    let expected = u32::from_be_bytes([
        trailer.first().copied().ok_or(InflateError::Truncated)?,
        trailer.get(1).copied().ok_or(InflateError::Truncated)?,
        trailer.get(2).copied().ok_or(InflateError::Truncated)?,
        trailer.get(3).copied().ok_or(InflateError::Truncated)?,
    ]);

    if adler32(&out) != expected {
        return Err(InflateError::BadChecksum);
    }

    Ok(out)
}

/// Computes the RFC 1950 Adler-32 checksum of `data`.
pub fn adler32(data: &[u8]) -> u32 {
    const MOD_ADLER: u32 = 65521;
    let mut s1 = 1u32;
    let mut s2 = 0u32;

    for chunk in data.chunks(3800) {
        for &b in chunk {
            s1 += u32::from(b);
            s2 += s1;
        }
        s1 %= MOD_ADLER;
        s2 %= MOD_ADLER;
    }

    (s2 << 16) | s1
}

#[cfg(test)]
mod tests {
    use super::{adler32, deflate_decompress, zlib_decompress, InflateError};

    const FIXED_ZLIB: &[u8] = &[
        0x78, 0x01, 0xf3, 0x48, 0xcd, 0xc9, 0xc9, 0xd7, 0x51, 0x70, 0x71, 0x75, 0xf3, 0x71, 0x0c,
        0x71, 0x55, 0x48, 0xcb, 0xac, 0x48, 0x4d, 0x51, 0xf0, 0x28, 0x4d, 0x4b, 0xcb, 0x4d, 0xcc,
        0x53, 0x28, 0xcf, 0x2f, 0xca, 0x49, 0x51, 0x54, 0xf0, 0x40, 0x51, 0xa3, 0xa8, 0x60, 0x68,
        0x64, 0x6c, 0x62, 0x6a, 0x66, 0x6e, 0x61, 0x69, 0x00, 0x00, 0x6c, 0xd6, 0x12, 0x57,
    ];

    const DYNAMIC_ZLIB: &[u8] = &[
        0x78, 0x9c, 0x0d, 0xce, 0x0b, 0x92, 0x84, 0x20, 0x0c, 0x05, 0xc0, 0x24, 0xbc, 0x24, 0x38,
        0x25, 0xf8, 0x65, 0x16, 0xd0, 0x91, 0xfb, 0xdf, 0x72, 0xbd, 0x40, 0x57, 0xeb, 0xd6, 0x70,
        0x1c, 0x83, 0x49, 0xf3, 0x0c, 0x12, 0x5a, 0x65, 0xd7, 0xdc, 0x3c, 0xc8, 0x4c, 0x35, 0x24,
        0x0b, 0x34, 0xe5, 0x53, 0xb2, 0x7a, 0x46, 0xa9, 0x63, 0x3a, 0x8c, 0xd8, 0xad, 0xd0, 0xe8,
        0xb7, 0xdf, 0xc4, 0x12, 0x5d, 0x00, 0xa7, 0xd3, 0x30, 0x2f, 0xbc, 0xa8, 0x90, 0x5c, 0xfd,
        0xee, 0x3d, 0x24, 0xbc, 0xc2, 0xc9, 0xbf, 0xd2, 0x84, 0x9c, 0xad, 0x05, 0x0c, 0x07, 0x3e,
        0xce, 0x97, 0x48, 0xb7, 0xb0, 0x47, 0xf1, 0x30, 0x3a, 0x11, 0xb7, 0x24, 0x6e, 0xbc, 0xb0,
        0x98, 0x8b, 0xb8, 0x7c, 0xa7, 0x13, 0x11, 0x0b, 0xd5, 0x51, 0xaf, 0x15, 0x27, 0x7b, 0x69,
        0xb4, 0x89, 0xf2, 0x37, 0x4d, 0x3b, 0xc5, 0x67, 0x37, 0x81, 0xfa, 0xf6, 0x85, 0x94, 0x27,
        0x2c, 0xf7, 0xf3, 0xe1, 0x27, 0x66, 0x08, 0xd5, 0xcb, 0xe0, 0xe6, 0xf4, 0xdb, 0x90, 0x8c,
        0x55, 0x92, 0xd3, 0x9f, 0x02, 0x97, 0xcf, 0x03, 0x45, 0x35, 0x00, 0xa1, 0x7a, 0x64, 0x75,
        0x7d, 0x5b, 0x4a, 0xeb, 0xfe, 0x66, 0x1e, 0xb5, 0x20, 0x25, 0xfe, 0x03, 0x44, 0x80, 0x0a,
        0x54,
    ];

    fn dynamic_expected() -> Vec<u8> {
        let mut vals = Vec::with_capacity(256);
        let mut x = 1u32;
        for _ in 0..256 {
            x = (x * 75 + 74) % 65537;
            let b = if (x & 0x40) != 0 {
                (x & 0x1f) as u8
            } else {
                (x & 0x07) as u8
            };
            vals.push(b);
        }
        vals
    }

    #[test]
    fn stored_block_round_trip() {
        let payload = b"sculta stored";
        let len = payload.len() as u16;
        let nlen = !len;
        let mut stream = Vec::new();
        stream.extend_from_slice(&[0x78, 0x01]);
        stream.push(0x01); // BFINAL=1, BTYPE=00
        stream.extend_from_slice(&len.to_le_bytes());
        stream.extend_from_slice(&nlen.to_le_bytes());
        stream.extend_from_slice(payload);
        stream.extend_from_slice(&adler32(payload).to_be_bytes());

        let out = zlib_decompress(&stream, 64);
        assert_eq!(out, Ok(payload.to_vec()));
        let raw = deflate_decompress(&stream[2..stream.len() - 4], 64);
        assert_eq!(raw, Ok(payload.to_vec()));
    }

    #[test]
    fn fixed_huffman_stream() {
        let expected = b"Hello, DEFLATE fixed Huffman world! Hello, DEFLATE! 1234567890";
        assert_eq!(zlib_decompress(FIXED_ZLIB, 256), Ok(expected.to_vec()));
    }

    #[test]
    fn dynamic_huffman_stream() {
        let expected = dynamic_expected();
        assert_eq!(zlib_decompress(DYNAMIC_ZLIB, 1024), Ok(expected));
    }

    #[test]
    fn truncated_never_panics_and_errs() {
        for stream in [FIXED_ZLIB, DYNAMIC_ZLIB] {
            for cut in 0..stream.len() {
                let res = zlib_decompress(&stream[..cut], 1024);
                assert!(res.is_err(), "expected Err at cut={cut}");
            }
            let raw = &stream[2..stream.len() - 4];
            for cut in 0..raw.len() {
                let res = deflate_decompress(&raw[..cut], 1024);
                assert!(res.is_err(), "expected raw Err at cut={cut}");
            }
        }
    }

    #[test]
    fn output_too_large_and_bad_checksum_and_bad_header() {
        assert_eq!(
            zlib_decompress(FIXED_ZLIB, 4),
            Err(InflateError::OutputTooLarge)
        );
        assert_eq!(
            zlib_decompress(DYNAMIC_ZLIB, 16),
            Err(InflateError::OutputTooLarge)
        );

        let mut bad_crc = FIXED_ZLIB.to_vec();
        let last = bad_crc.len() - 1;
        bad_crc[last] ^= 0x01;
        assert_eq!(zlib_decompress(&bad_crc, 256), Err(InflateError::BadChecksum));

        // Bad CM != 8, bad FCHECK, FDICT set
        assert_eq!(
            zlib_decompress(&[0x79, 0x01, 0, 0, 0, 0], 64),
            Err(InflateError::BadHeader)
        );
        assert_eq!(
            zlib_decompress(&[0x78, 0x02, 0, 0, 0, 0], 64),
            Err(InflateError::BadHeader)
        );
        // 0x78 0xbb has FDICT=1 and (0x78*256 + 0xbb) % 31 == 0
        assert_eq!(
            zlib_decompress(&[0x78, 0xbb, 0, 0, 0, 0], 64),
            Err(InflateError::BadHeader)
        );
    }

    #[test]
    fn dynamic_block_hdist_over_30_rejected() {
        assert_eq!(
            deflate_decompress(&[0x05, 0x3e, 0x20, 0x49, 0xd7, 0xaf, 0x3b, 0x05, 0x00], 1024),
            Err(InflateError::BadBlock)
        );
    }
}
