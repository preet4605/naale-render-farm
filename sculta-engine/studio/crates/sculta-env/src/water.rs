//! Closed watertight Gerstner-wave water volume generator.
//! Pure Rust, zero dependencies, deterministic. Z-up coordinates.

use std::f32::consts::{PI, TAU};

const GRAVITY: f32 = 9.81;

/// Parameters controlling a closed Gerstner-wave water volume mesh.
#[derive(Clone, Debug)]
pub struct WaterSpec {
    pub size: f32,
    pub subdiv: usize,
    pub level: f32,
    pub amplitude: f32,
    pub wavelength: f32,
    pub steepness: f32,
    pub time: f32,
    pub depth: f32,
    pub seed: u32,
}

impl Default for WaterSpec {
    fn default() -> Self {
        Self {
            size: 10.0,
            subdiv: 32,
            level: 0.0,
            amplitude: 0.06,
            wavelength: 2.2,
            steepness: 0.35,
            time: 0.0,
            depth: 0.5,
            seed: 1,
        }
    }
}

struct GerstnerWave {
    dx: f32,
    dy: f32,
    k: f32,
    omega: f32,
    amp: f32,
    q: f32,
    phase: f32,
}

fn next_hash(state: &mut u64) -> f32 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    ((z >> 40) as f32) * (1.0 / 16_777_216.0)
}

/// Generate a closed watertight Gerstner-wave water volume mesh `(positions, uvs, indices)`.
///
/// Triangles are wound CCW-outward on the displaced top surface, the 4 vertical
/// perimeter skirts, and the flat bottom cap at `z = level - depth`.
pub fn generate_water_mesh(spec: &WaterSpec) -> (Vec<[f32; 3]>, Vec<[f32; 2]>, Vec<u32>) {
    let n = spec.subdiv.clamp(2, 128);
    let size = if spec.size.is_finite() {
        spec.size.max(0.1)
    } else {
        10.0
    };
    let level = if spec.level.is_finite() {
        spec.level
    } else {
        0.0
    };
    let depth = if spec.depth.is_finite() {
        spec.depth.max(0.02)
    } else {
        0.5
    };
    let wavelength = if spec.wavelength.is_finite() {
        spec.wavelength.max(0.1)
    } else {
        2.2
    };
    let amplitude = if spec.amplitude.is_finite() {
        spec.amplitude.max(0.0)
    } else {
        0.0
    };
    let steepness = if spec.steepness.is_finite() {
        spec.steepness.clamp(0.0, 0.8)
    } else {
        0.35
    };
    let time = if spec.time.is_finite() {
        spec.time
    } else {
        0.0
    };

    let mut hash = (spec.seed as u64).wrapping_add(0x517C_C1B7_2722_0A95);
    let wave_ratios: [(f32, f32); 4] = [
        (1.00, 0.42),
        (0.73, 0.28),
        (0.49, 0.18),
        (0.31, 0.12),
    ];
    let waves: Vec<GerstnerWave> = wave_ratios
        .iter()
        .map(|&(len_scale, amp_weight)| {
            let angle = next_hash(&mut hash) * TAU;
            let phase = next_hash(&mut hash) * TAU;
            let wl = (wavelength * len_scale).max(0.05);
            let k = 2.0 * PI / wl;
            let omega = (GRAVITY * k).sqrt();
            let amp = amplitude * amp_weight;
            let denom = 4.0 * k * amp;
            let q = if denom > 1e-8 {
                (steepness / denom).clamp(0.0, 0.25 / (k * amp))
            } else {
                0.0
            };
            GerstnerWave {
                dx: angle.cos(),
                dy: angle.sin(),
                k,
                omega,
                amp,
                q,
                phase,
            }
        })
        .collect();

    let side = n + 1;
    let top_count = side * side;
    let ring_count = 4 * n;
    let mut positions = Vec::with_capacity(top_count + ring_count + 1);
    let mut uvs = Vec::with_capacity(top_count + ring_count + 1);

    let half = size * 0.5;
    let uv_scale = size / wavelength;
    let fade_dist = (n as f32 * 0.15).max(1.0);

    for j in 0..=n {
        let v = j as f32 / n as f32;
        let base_y = -half + v * size;
        let dist_j = j.min(n - j) as f32;
        for i in 0..=n {
            let u = i as f32 / n as f32;
            let base_x = -half + u * size;
            let dist_i = i.min(n - i) as f32;
            let horiz_fade = if i == 0 || i == n || j == 0 || j == n {
                0.0
            } else {
                (dist_i.min(dist_j) / fade_dist).clamp(0.0, 1.0)
            };

            let mut disp_x = 0.0_f32;
            let mut disp_y = 0.0_f32;
            let mut disp_z = 0.0_f32;
            for w in &waves {
                let theta = w.k * (w.dx * base_x + w.dy * base_y) - w.omega * time + w.phase;
                let (st, ct) = theta.sin_cos();
                disp_x += w.q * w.amp * w.dx * ct;
                disp_y += w.q * w.amp * w.dy * ct;
                disp_z += w.amp * st;
            }

            positions.push([
                base_x + disp_x * horiz_fade,
                base_y + disp_y * horiz_fade,
                level + disp_z,
            ]);
            uvs.push([u * uv_scale, v * uv_scale]);
        }
    }

    let mut indices = Vec::with_capacity((2 * n * n + 12 * n) * 3);

    // Top surface quads (CCW, normal +Z).
    let top_idx = |i: usize, j: usize| -> u32 { (j * side + i) as u32 };
    for j in 0..n {
        for i in 0..n {
            let a = top_idx(i, j);
            let b = top_idx(i + 1, j);
            let c = top_idx(i + 1, j + 1);
            let d = top_idx(i, j + 1);
            indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }

    // Perimeter ring ordered CCW when viewed from +Z.
    let mut top_ring = Vec::with_capacity(ring_count);
    // South edge (j = 0, i = 0..n)
    for i in 0..n {
        top_ring.push(top_idx(i, 0));
    }
    // East edge (i = n, j = 0..n)
    for j in 0..n {
        top_ring.push(top_idx(n, j));
    }
    // North edge (j = n, i = n..1)
    for i in (1..=n).rev() {
        top_ring.push(top_idx(i, n));
    }
    // West edge (i = 0, j = n..1)
    for j in (1..=n).rev() {
        top_ring.push(top_idx(0, j));
    }

    // Bottom border vertices directly beneath the vertical perimeter vertices.
    let bot_z = level - depth;
    let bot_ring_start = positions.len() as u32;
    let mut bot_ring = Vec::with_capacity(ring_count);
    for (k, &ti) in top_ring.iter().enumerate() {
        let p = positions[ti as usize];
        positions.push([p[0], p[1], bot_z]);
        uvs.push(uvs[ti as usize]);
        bot_ring.push(bot_ring_start + k as u32);
    }

    let bot_center = positions.len() as u32;
    positions.push([0.0, 0.0, bot_z]);
    uvs.push([0.5 * uv_scale, 0.5 * uv_scale]);

    // 4 vertical side skirts + bottom fan cap sharing the exact perimeter vertices.
    for k in 0..ring_count {
        let next = (k + 1) % ring_count;
        let t0 = top_ring[k];
        let t1 = top_ring[next];
        let b0 = bot_ring[k];
        let b1 = bot_ring[next];
        // Skirt quad: top edge opposite top surface (t1 -> t0), outward normal.
        indices.extend_from_slice(&[t1, t0, b0, t1, b0, b1]);
        // Bottom cap triangle: bottom edge opposite skirt (b1 -> b0), normal -Z.
        indices.extend_from_slice(&[bot_center, b1, b0]);
    }

    (positions, uvs, indices)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::collections::HashMap;

    use super::*;

    #[test]
    fn water_mesh_is_watertight_and_displaced() {
        let spec = WaterSpec {
            subdiv: 12,
            ..WaterSpec::default()
        };
        let (pos, uvs, idx) = generate_water_mesh(&spec);
        assert_eq!(pos.len(), uvs.len());
        assert!(!idx.is_empty() && idx.len() % 3 == 0);
        for p in &pos {
            assert!(p.iter().all(|v| v.is_finite()));
        }
        let max_z = pos.iter().map(|p| p[2]).fold(f32::MIN, f32::max);
        assert!(max_z > spec.level, "expected wave crest above level");

        // Every undirected edge must appear exactly twice with opposite orientations.
        let mut edge_counts: HashMap<(u32, u32), (u32, u32)> = HashMap::new();
        for tri in idx.chunks_exact(3) {
            let edges = [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])];
            for (a, b) in edges {
                assert!((a as usize) < pos.len() && (b as usize) < pos.len());
                let key = if a < b { (a, b) } else { (b, a) };
                let entry = edge_counts.entry(key).or_insert((0, 0));
                if a < b {
                    entry.0 += 1;
                } else {
                    entry.1 += 1;
                }
            }
        }
        for (edge, (fwd, rev)) in edge_counts {
            assert_eq!(
                (fwd, rev),
                (1, 1),
                "non-manifold edge {edge:?}: fwd={fwd}, rev={rev}"
            );
        }
    }

    #[test]
    fn water_mesh_changes_with_time() {
        let s0 = WaterSpec {
            subdiv: 8,
            time: 0.0,
            ..WaterSpec::default()
        };
        let s1 = WaterSpec {
            subdiv: 8,
            time: 0.75,
            ..WaterSpec::default()
        };
        let (p0, _, i0) = generate_water_mesh(&s0);
        let (p1, _, i1) = generate_water_mesh(&s1);
        assert_eq!(i0, i1);
        assert_ne!(p0, p1);
    }
}
