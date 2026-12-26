//! Streaming 230k snow/spray particle emitter & compact binary `.spart` cache.
//! Pure Rust, zero dependencies, deterministic O(N) stateless evaluation.

use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;

const SPART_MAGIC: &[u8; 4] = b"SPRT";
const SPART_VERSION: u32 = 1;
const SPART_HEADER_BYTES: usize = 16;
const SPART_RECORD_BYTES: usize = 16;

/// Compact 16-byte particle record (`230k` particles = `3.68 MB/frame`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Particle {
    pub pos: [f32; 3],
    pub radius: f32,
}

/// Configuration for the stateless deterministic snow/spray emitter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnowEmitterCfg {
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub count: usize,
    pub fall_speed: f32,
    pub wind: [f32; 3],
    pub turbulence: f32,
    pub radius_min: f32,
    pub radius_max: f32,
    pub seed: u32,
}

impl Default for SnowEmitterCfg {
    fn default() -> Self {
        Self {
            bounds_min: [-15.0, -15.0, 0.0],
            bounds_max: [15.0, 15.0, 12.0],
            count: 50_000,
            fall_speed: 1.4,
            wind: [0.6, 0.2, 0.0],
            turbulence: 0.35,
            radius_min: 0.012,
            radius_max: 0.025,
            seed: 0x517c_c1b7,
        }
    }
}

#[inline]
fn mix_u64(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

#[inline]
fn hash_f01(seed: u32, idx: u64, channel: u64) -> f32 {
    let key = (seed as u64)
        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ idx.wrapping_mul(0xbf58_476d_1ce4_e5b9)
        ^ channel.wrapping_mul(0x94d0_49bb_1331_11eb);
    let h = mix_u64(key);
    ((h >> 40) as f32) * (1.0 / 16_777_216.0)
}

#[inline]
fn wrap_axis(raw: f32, min: f32, extent: f32) -> f32 {
    if extent > 0.0 && extent.is_finite() {
        let mut w = (raw - min).rem_euclid(extent);
        if w >= extent {
            w = 0.0;
        }
        min + w
    } else {
        min
    }
}

/// Evaluates a single snow frame at `t_sec` in O(N) time and O(1) extra memory.
///
/// Each particle `i` gets deterministic initial coordinates, speed variation in `0.75..1.25`,
/// turbulence phase, and radius from `(cfg.seed, i)`, then wraps toroidally inside
/// `[cfg.bounds_min, cfg.bounds_max]`.
pub fn eval_snow_frame(cfg: &SnowEmitterCfg, t_sec: f32) -> Vec<Particle> {
    if cfg.count == 0 {
        return Vec::new();
    }

    let extent = [
        cfg.bounds_max[0] - cfg.bounds_min[0],
        cfg.bounds_max[1] - cfg.bounds_min[1],
        cfg.bounds_max[2] - cfg.bounds_min[2],
    ];
    let r_span = cfg.radius_max - cfg.radius_min;
    let mut out = Vec::with_capacity(cfg.count);

    for i in 0..cfg.count {
        let idx = i as u64;
        let u0 = hash_f01(cfg.seed, idx, 0);
        let u1 = hash_f01(cfg.seed, idx, 1);
        let u2 = hash_f01(cfg.seed, idx, 2);
        let u3 = hash_f01(cfg.seed, idx, 3);
        let u4 = hash_f01(cfg.seed, idx, 4);
        let u5 = hash_f01(cfg.seed, idx, 5);
        let u6 = hash_f01(cfg.seed, idx, 6);

        let x0 = cfg.bounds_min[0] + u0 * extent[0];
        let y0 = cfg.bounds_min[1] + u1 * extent[1];
        let z0 = cfg.bounds_min[2] + u2 * extent[2];

        let speed_var = 0.75 + 0.50 * u3;
        let phase = u4 * std::f32::consts::TAU;
        let radius = cfg.radius_min + r_span * u5;
        let freq = 1.7 + 0.8 * u6;

        let flutter_x = cfg.turbulence * (t_sec * freq + phase).sin();
        let flutter_y = cfg.turbulence * (t_sec * freq * 0.87 + phase + std::f32::consts::FRAC_PI_2).cos();

        let vx = cfg.wind[0] * speed_var;
        let vy = cfg.wind[1] * speed_var;
        let vz = (cfg.wind[2] - cfg.fall_speed) * speed_var;

        let x = wrap_axis(x0 + vx * t_sec + flutter_x, cfg.bounds_min[0], extent[0]);
        let y = wrap_axis(y0 + vy * t_sec + flutter_y, cfg.bounds_min[1], extent[1]);
        let z = wrap_axis(z0 + vz * t_sec, cfg.bounds_min[2], extent[2]);

        out.push(Particle {
            pos: [x, y, z],
            radius,
        });
    }

    out
}

#[inline]
fn encode_header(time_sec: f32, count: u32) -> [u8; SPART_HEADER_BYTES] {
    let mut hdr = [0u8; SPART_HEADER_BYTES];
    hdr[0..4].copy_from_slice(SPART_MAGIC);
    hdr[4..8].copy_from_slice(&SPART_VERSION.to_le_bytes());
    hdr[8..12].copy_from_slice(&count.to_le_bytes());
    hdr[12..16].copy_from_slice(&time_sec.to_le_bytes());
    hdr
}

#[inline]
fn encode_particle(p: &Particle) -> [u8; SPART_RECORD_BYTES] {
    let mut rec = [0u8; SPART_RECORD_BYTES];
    rec[0..4].copy_from_slice(&p.pos[0].to_le_bytes());
    rec[4..8].copy_from_slice(&p.pos[1].to_le_bytes());
    rec[8..12].copy_from_slice(&p.pos[2].to_le_bytes());
    rec[12..16].copy_from_slice(&p.radius.to_le_bytes());
    rec
}

#[inline]
fn decode_header(hdr: &[u8; SPART_HEADER_BYTES]) -> Result<(u32, f32), String> {
    if &hdr[0..4] != SPART_MAGIC {
        return Err("invalid .spart magic: expected SPRT".to_string());
    }
    let version = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]);
    if version != SPART_VERSION {
        return Err(format!("unsupported .spart version: {version}"));
    }
    let count = u32::from_le_bytes([hdr[8], hdr[9], hdr[10], hdr[11]]);
    let time_sec = f32::from_le_bytes([hdr[12], hdr[13], hdr[14], hdr[15]]);
    Ok((count, time_sec))
}

#[inline]
fn decode_particle(rec: &[u8; SPART_RECORD_BYTES]) -> Particle {
    Particle {
        pos: [
            f32::from_le_bytes([rec[0], rec[1], rec[2], rec[3]]),
            f32::from_le_bytes([rec[4], rec[5], rec[6], rec[7]]),
            f32::from_le_bytes([rec[8], rec[9], rec[10], rec[11]]),
        ],
        radius: f32::from_le_bytes([rec[12], rec[13], rec[14], rec[15]]),
    }
}

/// Encodes a particle frame into the compact binary `.spart` format.
pub fn encode_spart(time_sec: f32, particles: &[Particle]) -> Vec<u8> {
    let count = u32::try_from(particles.len()).unwrap_or(u32::MAX);
    let n = count as usize;
    let mut out = Vec::with_capacity(SPART_HEADER_BYTES + n * SPART_RECORD_BYTES);
    out.extend_from_slice(&encode_header(time_sec, count));
    for p in &particles[..n] {
        out.extend_from_slice(&encode_particle(p));
    }
    out
}

/// Decodes a `.spart` byte slice into `(time_sec, particles)`.
pub fn decode_spart(bytes: &[u8]) -> Result<(f32, Vec<Particle>), String> {
    if bytes.len() < SPART_HEADER_BYTES {
        return Err(format!(
            ".spart buffer too short for header: {} bytes",
            bytes.len()
        ));
    }
    let mut hdr = [0u8; SPART_HEADER_BYTES];
    hdr.copy_from_slice(&bytes[0..SPART_HEADER_BYTES]);
    let (count, time_sec) = decode_header(&hdr)?;

    let body_bytes = (count as usize)
        .checked_mul(SPART_RECORD_BYTES)
        .ok_or_else(|| "particle count overflow".to_string())?;
    let expected_len = SPART_HEADER_BYTES
        .checked_add(body_bytes)
        .ok_or_else(|| ".spart byte length overflow".to_string())?;
    if bytes.len() != expected_len {
        return Err(format!(
            ".spart length mismatch: got {} bytes, expected {}",
            bytes.len(),
            expected_len
        ));
    }

    let mut particles = Vec::with_capacity(count as usize);
    for chunk in bytes[SPART_HEADER_BYTES..].chunks_exact(SPART_RECORD_BYTES) {
        let mut rec = [0u8; SPART_RECORD_BYTES];
        rec.copy_from_slice(chunk);
        particles.push(decode_particle(&rec));
    }
    Ok((time_sec, particles))
}

/// Streams a particle frame directly to a `.spart` file without allocating an intermediate buffer.
pub fn write_spart(path: &Path, time_sec: f32, particles: &[Particle]) -> Result<(), String> {
    let count = u32::try_from(particles.len())
        .map_err(|_| format!("particle count {} exceeds u32::MAX", particles.len()))?;
    let file = File::create(path)
        .map_err(|e| format!("failed to create {}: {e}", path.display()))?;
    let mut writer = BufWriter::with_capacity(64 * 1024, file);
    writer
        .write_all(&encode_header(time_sec, count))
        .map_err(|e| format!("failed to write .spart header to {}: {e}", path.display()))?;
    for p in particles {
        writer
            .write_all(&encode_particle(p))
            .map_err(|e| format!("failed to write .spart record to {}: {e}", path.display()))?;
    }
    writer
        .flush()
        .map_err(|e| format!("failed to flush {}: {e}", path.display()))?;
    Ok(())
}

/// Streams a `.spart` file from disk into `(time_sec, particles)` without reading a duplicate buffer.
pub fn read_spart(path: &Path) -> Result<(f32, Vec<Particle>), String> {
    let file = File::open(path)
        .map_err(|e| format!("failed to open {}: {e}", path.display()))?;
    let mut reader = BufReader::with_capacity(64 * 1024, file);
    let mut hdr = [0u8; SPART_HEADER_BYTES];
    reader
        .read_exact(&mut hdr)
        .map_err(|e| format!("failed to read .spart header from {}: {e}", path.display()))?;
    let (count, time_sec) = decode_header(&hdr)?;

    let mut particles = Vec::with_capacity(count as usize);
    let mut rec = [0u8; SPART_RECORD_BYTES];
    for i in 0..count {
        reader.read_exact(&mut rec).map_err(|e| {
            format!(
                "failed to read .spart record {i}/{count} from {}: {e}",
                path.display()
            )
        })?;
        particles.push(decode_particle(&rec));
    }
    Ok((time_sec, particles))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::size_of;
    use std::time::Instant;

    #[test]
    fn snow_emitter_stays_in_bounds_and_advances_with_time() {
        assert_eq!(size_of::<Particle>(), 16);

        let cfg = SnowEmitterCfg {
            bounds_min: [-10.0, -5.0, 0.0],
            bounds_max: [10.0, 5.0, 8.0],
            count: 2_048,
            ..SnowEmitterCfg::default()
        };

        let f0 = eval_snow_frame(&cfg, 0.0);
        let f1 = eval_snow_frame(&cfg, 1.25);
        assert_eq!(f0.len(), cfg.count);
        assert_eq!(f1.len(), cfg.count);

        for p in f0.iter().chain(f1.iter()) {
            for k in 0..3 {
                assert!(p.pos[k].is_finite());
                assert!(
                    p.pos[k] >= cfg.bounds_min[k] && p.pos[k] <= cfg.bounds_max[k],
                    "axis {k} out of bounds: {}",
                    p.pos[k]
                );
            }
            assert!(p.radius >= cfg.radius_min && p.radius <= cfg.radius_max);
        }

        // Stateless determinism: same cfg + t_sec yields bit-identical output.
        let f1_again = eval_snow_frame(&cfg, 1.25);
        assert_eq!(f1, f1_again);

        // Advancing time moves particles.
        let moved = f0.iter().zip(f1.iter()).filter(|(a, b)| a.pos != b.pos).count();
        assert_eq!(moved, cfg.count);
    }

    #[test]
    fn spart_binary_roundtrip_exact() {
        let cfg = SnowEmitterCfg {
            count: 512,
            ..SnowEmitterCfg::default()
        };
        let t_sec = 3.75_f32;
        let particles = eval_snow_frame(&cfg, t_sec);

        let encoded = encode_spart(t_sec, &particles);
        assert_eq!(encoded.len(), 16 + particles.len() * 16);
        assert_eq!(&encoded[0..4], b"SPRT");

        let (dec_t, dec_p) = decode_spart(&encoded).expect("decode_spart should succeed");
        assert_eq!(dec_t, t_sec);
        assert_eq!(dec_p, particles);

        let tmp_path = std::env::temp_dir().join("sculta_phys_spart_roundtrip_test.spart");
        write_spart(&tmp_path, t_sec, &particles).expect("write_spart should succeed");
        let (file_t, file_p) = read_spart(&tmp_path).expect("read_spart should succeed");
        let _ = std::fs::remove_file(&tmp_path);

        assert_eq!(file_t, t_sec);
        assert_eq!(file_p, particles);
    }

    #[test]
    fn snow_230k_flakes_evaluates_fast_and_valid() {
        let cfg = SnowEmitterCfg {
            count: 230_000,
            ..SnowEmitterCfg::default()
        };

        let start = Instant::now();
        let particles = eval_snow_frame(&cfg, 2.5);
        let elapsed = start.elapsed();

        assert_eq!(particles.len(), 230_000);
        // 230k * 16B = 3.68 MB
        assert_eq!(particles.len() * size_of::<Particle>(), 3_680_000);

        for (i, p) in particles.iter().enumerate() {
            assert!(
                p.pos[0].is_finite() && p.pos[1].is_finite() && p.pos[2].is_finite(),
                "non-finite pos at {i}"
            );
            assert!(p.radius.is_finite() && p.radius > 0.0, "invalid radius at {i}");
        }

        // Generous upper bound even in unoptimized debug builds on ARM64 phone.
        assert!(
            elapsed.as_secs_f32() < 5.0,
            "230k snow evaluation took too long: {elapsed:?}"
        );
    }
}
