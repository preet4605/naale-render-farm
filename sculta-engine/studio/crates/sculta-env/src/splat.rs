//! Terrain layer splatting: smooth height/slope masks and RGBA8 weight maps.
//!
//! Pure Rust, zero dependencies, deterministic. Z is up.

use crate::terrain::Heightfield;

/// One terrain layer's height and slope acceptance range.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    pub min_height: f32,
    pub max_height: f32,
    pub min_slope_deg: f32,
    pub max_slope_deg: f32,
    /// Soft edge width in height units; the slope edge width is `blend * 10` degrees.
    pub blend: f32,
}

/// Hermite smoothstep from 0 at `edge0` to 1 at `edge1`.
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let d = edge1 - edge0;
    if !d.is_finite() {
        return if x <= edge0 {
            0.0
        } else if x >= edge1 {
            1.0
        } else {
            0.5
        };
    }
    if d <= 0.0 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / d).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Soft (or hard when `blend <= 0`) 1D range mask for `x` in `[lo, hi]`.
fn range_mask(x: f32, lo: f32, hi: f32, blend: f32) -> f32 {
    if !x.is_finite() || lo.is_nan() || hi.is_nan() {
        return 0.0;
    }
    let soft = blend.is_finite() && blend > 0.0;
    let rise = if lo == f32::NEG_INFINITY {
        1.0
    } else if soft {
        smoothstep(lo, lo + blend, x)
    } else if x >= lo {
        1.0
    } else {
        0.0
    };
    let fall = if hi == f32::INFINITY {
        1.0
    } else if soft {
        1.0 - smoothstep(hi - blend, hi, x)
    } else if x <= hi {
        1.0
    } else {
        0.0
    };
    rise * fall
}

fn layer_weight(layer: &Layer, height: f32, slope: f32) -> f32 {
    let hm = range_mask(height, layer.min_height, layer.max_height, layer.blend);
    let slope_blend = layer.blend * 10.0;
    let sm = range_mask(slope, layer.min_slope_deg, layer.max_slope_deg, slope_blend);
    let w = hm * sm;
    if w.is_finite() && w > 0.0 {
        w
    } else {
        0.0
    }
}

/// Per-layer weights at world position `(x, y)`, normalized to sum to 1.
///
/// Each weight is the product of a smooth height mask and a smooth slope mask.
/// If every layer mask is zero, the last layer receives weight 1. An empty
/// `layers` slice yields an empty vector.
pub fn splat_weights(h: &Heightfield, x: f32, y: f32, layers: &[Layer]) -> Vec<f32> {
    if layers.is_empty() {
        return Vec::new();
    }
    let height = h.height_at(x, y);
    let slope = h.slope_deg(x, y);
    let mut weights: Vec<f32> = layers
        .iter()
        .map(|l| layer_weight(l, height, slope))
        .collect();
    let sum: f32 = weights.iter().sum();
    if sum.is_finite() && sum > 0.0 {
        for w in &mut weights {
            *w /= sum;
        }
    } else {
        weights.fill(0.0);
        if let Some(last) = weights.last_mut() {
            *last = 1.0;
        }
    }
    weights
}

/// Pack the first four layer weights into an RGBA8 map of `w * h * 4` bytes.
///
/// Grid sample `(gx, gy)` sits at world `(gx * cell, gy * cell)`. Missing layers
/// pack as 0, and an empty layer list yields an all-zero buffer.
pub fn splat_map(h: &Heightfield, layers: &[Layer]) -> Vec<u8> {
    let mut out = vec![0u8; h.w * h.h * 4];
    if layers.is_empty() {
        return out;
    }
    for gy in 0..h.h {
        for gx in 0..h.w {
            let x = gx as f32 * h.cell;
            let y = gy as f32 * h.cell;
            let weights = splat_weights(h, x, y, layers);
            let base = (gy * h.w + gx) * 4;
            for (c, slot) in out[base..base + 4].iter_mut().enumerate() {
                let v = weights.get(c).copied().unwrap_or(0.0);
                let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
                *slot = (v * 255.0 + 0.5) as u8;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn grass() -> Layer {
        Layer {
            min_height: -1.0,
            max_height: 10.0,
            min_slope_deg: 0.0,
            max_slope_deg: 10.0,
            blend: 1.0,
        }
    }

    fn rock() -> Layer {
        Layer {
            min_height: -10.0,
            max_height: 100.0,
            min_slope_deg: 40.0,
            max_slope_deg: 90.0,
            blend: 1.0,
        }
    }

    #[test]
    fn flat_low_ground_goes_to_grass() {
        let hf = Heightfield::from_fn(8, 8, 1.0, |_, _| 2.0);
        let layers = [rock(), grass()];
        let w = splat_weights(&hf, 3.0, 4.0, &layers);
        assert_eq!(w.len(), 2);
        assert!((w[1] - 1.0).abs() < 1e-5, "grass weight = {}", w[1]);
        assert!(w[0] < 1e-5, "rock weight = {}", w[0]);
    }

    #[test]
    fn steep_face_goes_to_rock() {
        // atan(2) ~= 63.4 degrees.
        let hf = Heightfield::from_fn(8, 8, 1.0, |x, _| x * 2.0);
        assert!(hf.slope_deg(3.0, 3.0) > 60.0);
        let layers = [grass(), rock()];
        let w = splat_weights(&hf, 3.0, 3.0, &layers);
        assert!((w[1] - 1.0).abs() < 1e-5, "rock weight = {}", w[1]);
        assert!(w[0] < 1e-5, "grass weight = {}", w[0]);
    }

    #[test]
    fn noisy_field_weights_sum_to_one() {
        let hf = Heightfield::from_fn(16, 16, 1.0, |x, y| {
            (x * 0.7).sin() * 4.0 + (y * 0.43 + x * 0.2).cos() * 3.0 + 5.0
        });
        let layers = [
            grass(),
            rock(),
            Layer {
                min_height: 8.0,
                max_height: 20.0,
                min_slope_deg: 0.0,
                max_slope_deg: 90.0,
                blend: 2.0,
            },
            Layer {
                min_height: 1000.0,
                max_height: 2000.0,
                min_slope_deg: 0.0,
                max_slope_deg: 90.0,
                blend: 0.0,
            },
        ];
        for gy in 0..16 {
            for gx in 0..16 {
                let w = splat_weights(&hf, gx as f32, gy as f32, &layers);
                assert_eq!(w.len(), layers.len());
                let sum: f32 = w.iter().sum();
                assert!((sum - 1.0).abs() < 1e-5, "sum = {sum}");
                assert!(w.iter().all(|v| v.is_finite() && *v >= 0.0));
            }
        }
    }

    #[test]
    fn empty_layers_and_last_layer_fallback() {
        let hf = Heightfield::from_fn(4, 4, 1.0, |_, _| 0.0);
        assert!(splat_weights(&hf, 1.0, 1.0, &[]).is_empty());
        assert!(splat_map(&hf, &[]).iter().all(|&b| b == 0));
        assert_eq!(splat_map(&hf, &[]).len(), 4 * 4 * 4);

        let no_match = Layer {
            min_height: 500.0,
            max_height: 600.0,
            min_slope_deg: 0.0,
            max_slope_deg: 90.0,
            blend: 0.0,
        };
        let w = splat_weights(&hf, 1.0, 1.0, &[no_match, no_match]);
        assert_eq!(w, vec![0.0, 1.0]);
    }

    #[test]
    fn splat_map_length_and_determinism() {
        let hf = Heightfield::from_fn(6, 5, 2.0, |x, y| (x * 0.3).sin() * 3.0 + y * 0.4);
        let layers = [grass(), rock()];
        let a = splat_map(&hf, &layers);
        let b = splat_map(&hf, &layers);
        assert_eq!(a.len(), 6 * 5 * 4);
        assert_eq!(a, b);
        // Missing layers (only 2 supplied) pack as 0 in B and A.
        for px in a.chunks_exact(4) {
            assert_eq!(px[2], 0);
            assert_eq!(px[3], 0);
            let sum = px[0] as u32 + px[1] as u32;
            assert!((254..=256).contains(&sum), "packed sum = {sum}");
        }
    }

    #[test]
    fn hard_mask_without_blend() {
        let hf = Heightfield::from_fn(4, 4, 1.0, |_, _| 3.0);
        let l = Layer {
            min_height: 0.0,
            max_height: 10.0,
            min_slope_deg: 0.0,
            max_slope_deg: 10.0,
            blend: 0.0,
        };
        let w = splat_weights(&hf, 1.0, 1.0, &[l]);
        assert_eq!(w, vec![1.0]);
    }
}
