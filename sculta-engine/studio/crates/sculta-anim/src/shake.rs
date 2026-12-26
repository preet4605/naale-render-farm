//! F-curve `Noise` modifier and Shakify-style camera-shake presets.

/// Procedural 1D multi-octave smooth value-noise modifier matching Blender's F-curve `NOISE`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoiseMod {
    /// Wavelength in frames (larger values produce slower motion).
    pub scale: f64,
    /// Output amplitude in `[-strength, +strength]`.
    pub strength: f64,
    /// Phase offset applied after scaling.
    pub phase: f64,
    /// Number of octaves (clamped to `1..=8`).
    pub depth: u32,
    /// Deterministic seed.
    pub seed: u32,
}

impl NoiseMod {
    /// Evaluates the noise modifier at `frame`.
    pub fn eval(&self, frame: f64) -> f64 {
        if !self.strength.is_finite()
            || self.strength == 0.0
            || !frame.is_finite()
            || !self.scale.is_finite()
            || !self.phase.is_finite()
        {
            return 0.0;
        }

        let inv_scale = if self.scale.abs() < 1e-12 {
            0.0
        } else {
            1.0 / self.scale
        };
        let x = frame * inv_scale + self.phase;
        let octaves = self.depth.clamp(1, 8);

        let mut sum = 0.0;
        let mut norm = 0.0;
        let mut freq = 1.0;
        let mut amp = 1.0;

        for o in 0..octaves {
            let oct_seed = self.seed.wrapping_add(o.wrapping_mul(0x9E37_79B9));
            sum += value_noise_1d(x * freq, oct_seed) * amp;
            norm += amp;
            freq *= 2.0;
            amp *= 0.5;
        }

        if norm <= 0.0 {
            0.0
        } else {
            (sum / norm) * self.strength
        }
    }
}

/// Smooth 1D value noise in `[-1.0, 1.0]`.
fn value_noise_1d(x: f64, seed: u32) -> f64 {
    let i0 = x.floor();
    let t = x - i0;
    // Quintic smoothstep for C2 continuity.
    let u = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let idx0 = i0 as i64;
    let idx1 = idx0.wrapping_add(1);
    let v0 = hash_to_unit(idx0, seed);
    let v1 = hash_to_unit(idx1, seed);
    v0 + (v1 - v0) * u
}

/// Deterministic integer hash mapped to `[-1.0, 1.0]`.
fn hash_to_unit(index: i64, seed: u32) -> f64 {
    let mut z = (index as u64).wrapping_add((seed as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    // Map top 53 bits uniformly to [-1.0, 1.0].
    let unit = (z >> 11) as f64 / ((1_u64 << 53) - 1) as f64;
    unit * 2.0 - 1.0
}

/// Built-in camera-shake presets inspired by Shakify.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShakePreset {
    Investigation,
    TheCloseup,
    Handheld,
    CarWindow,
}

impl ShakePreset {
    /// Parses a preset name case-insensitively.
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "investigation" => Some(Self::Investigation),
            "the_closeup" => Some(Self::TheCloseup),
            "handheld" => Some(Self::Handheld),
            "car_window" => Some(Self::CarWindow),
            _ => None,
        }
    }
}

struct PresetLayer {
    primary_scale: f64,
    primary_strength: f64,
    primary_depth: u32,
    secondary_scale: f64,
    secondary_strength: f64,
    secondary_depth: u32,
}

fn eval_axis(layer: &PresetLayer, frame: f64, seed: u32) -> f64 {
    let primary = NoiseMod {
        scale: layer.primary_scale,
        strength: layer.primary_strength,
        phase: 0.0,
        depth: layer.primary_depth,
        seed,
    };
    let secondary = NoiseMod {
        scale: layer.secondary_scale,
        strength: layer.secondary_strength,
        phase: 13.7,
        depth: layer.secondary_depth,
        seed: seed.wrapping_add(50),
    };
    primary.eval(frame) + secondary.eval(frame)
}

/// Evaluates `(loc_offset_m, rot_offset_deg)` for a camera-shake `preset` at `t_sec`.
pub fn eval_camera_shake(
    preset: ShakePreset,
    t_sec: f64,
    influence: f64,
    speed: f64,
) -> ([f64; 3], [f64; 3]) {
    if !t_sec.is_finite() || !influence.is_finite() || !speed.is_finite() || influence <= 0.0 {
        return ([0.0; 3], [0.0; 3]);
    }

    let frame = t_sec * speed * 24.0;
    let (base_seed, loc_layer, rot_layer) = match preset {
        ShakePreset::Investigation => (
            1000_u32,
            PresetLayer {
                primary_scale: 28.0,
                primary_strength: 0.012,
                primary_depth: 2,
                secondary_scale: 7.0,
                secondary_strength: 0.003,
                secondary_depth: 2,
            },
            PresetLayer {
                primary_scale: 32.0,
                primary_strength: 0.65,
                primary_depth: 2,
                secondary_scale: 8.0,
                secondary_strength: 0.15,
                secondary_depth: 2,
            },
        ),
        ShakePreset::TheCloseup => (
            2000_u32,
            PresetLayer {
                primary_scale: 18.0,
                primary_strength: 0.005,
                primary_depth: 2,
                secondary_scale: 2.5,
                secondary_strength: 0.003,
                secondary_depth: 3,
            },
            PresetLayer {
                primary_scale: 20.0,
                primary_strength: 0.30,
                primary_depth: 2,
                secondary_scale: 2.8,
                secondary_strength: 0.15,
                secondary_depth: 3,
            },
        ),
        ShakePreset::Handheld => (
            3000_u32,
            PresetLayer {
                primary_scale: 16.0,
                primary_strength: 0.018,
                primary_depth: 3,
                secondary_scale: 4.5,
                secondary_strength: 0.007,
                secondary_depth: 2,
            },
            PresetLayer {
                primary_scale: 18.0,
                primary_strength: 1.05,
                primary_depth: 3,
                secondary_scale: 5.0,
                secondary_strength: 0.35,
                secondary_depth: 2,
            },
        ),
        ShakePreset::CarWindow => (
            4000_u32,
            PresetLayer {
                primary_scale: 2.0,
                primary_strength: 0.008,
                primary_depth: 3,
                secondary_scale: 22.0,
                secondary_strength: 0.004,
                secondary_depth: 2,
            },
            PresetLayer {
                primary_scale: 24.0,
                primary_strength: 0.45,
                primary_depth: 2,
                secondary_scale: 2.2,
                secondary_strength: 0.20,
                secondary_depth: 3,
            },
        ),
    };

    let loc = [
        eval_axis(&loc_layer, frame, base_seed) * influence,
        eval_axis(&loc_layer, frame, base_seed + 101) * influence,
        eval_axis(&loc_layer, frame, base_seed + 202) * influence,
    ];
    let rot = [
        eval_axis(&rot_layer, frame, base_seed + 303) * influence,
        eval_axis(&rot_layer, frame, base_seed + 404) * influence,
        eval_axis(&rot_layer, frame, base_seed + 505) * influence,
    ];
    (loc, rot)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_mod_deterministic_and_bounded() {
        let m = NoiseMod {
            scale: 26.0,
            strength: 1.2,
            phase: 3.5,
            depth: 4,
            seed: 42,
        };
        for i in 0..200 {
            let f = i as f64 * 0.37;
            let a = m.eval(f);
            let b = m.eval(f);
            assert_eq!(a, b);
            assert!(a.abs() <= m.strength + 1e-12);
        }

        let zero = NoiseMod {
            strength: 0.0,
            ..m
        };
        assert_eq!(zero.eval(10.0), 0.0);

        let nan_m = NoiseMod {
            strength: f64::NAN,
            ..m
        };
        assert_eq!(nan_m.eval(10.0), 0.0);
    }

    #[test]
    fn shake_presets_parse_and_zero_at_zero_influence() {
        assert_eq!(
            ShakePreset::parse("investigation"),
            Some(ShakePreset::Investigation)
        );
        assert_eq!(
            ShakePreset::parse("The_Closeup"),
            Some(ShakePreset::TheCloseup)
        );
        assert_eq!(ShakePreset::parse("HANDHELD"), Some(ShakePreset::Handheld));
        assert_eq!(
            ShakePreset::parse("car_window"),
            Some(ShakePreset::CarWindow)
        );
        assert_eq!(ShakePreset::parse("unknown"), None);

        for preset in [
            ShakePreset::Investigation,
            ShakePreset::TheCloseup,
            ShakePreset::Handheld,
            ShakePreset::CarWindow,
        ] {
            let (loc, rot) = eval_camera_shake(preset, 1.25, 0.0, 1.0);
            assert_eq!(loc, [0.0; 3]);
            assert_eq!(rot, [0.0; 3]);
        }
    }

    #[test]
    fn shake_presets_smooth_and_non_constant() {
        for preset in [
            ShakePreset::Investigation,
            ShakePreset::TheCloseup,
            ShakePreset::Handheld,
            ShakePreset::CarWindow,
        ] {
            let (l0, r0) = eval_camera_shake(preset, 0.0, 1.0, 1.0);
            let (l1, r1) = eval_camera_shake(preset, 0.001, 1.0, 1.0);
            let (l2, r2) = eval_camera_shake(preset, 1.5, 1.0, 1.0);

            assert_ne!(l0, l2);
            assert_ne!(r0, r2);
            for i in 0..3 {
                assert!((l1[i] - l0[i]).abs() < 0.01);
                assert!((r1[i] - r0[i]).abs() < 0.5);
            }
        }
    }
}
