//! sRGB conversions, Rec.709 luminance, and HDR tonemapping operators.

/// Converts a single sRGB channel in `[0, 1]` to linear light.
pub fn srgb_to_linear(c: f32) -> f32 {
    let c = c.max(0.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Converts a single linear-light channel to sRGB.
pub fn linear_to_srgb(c: f32) -> f32 {
    let c = c.max(0.0);
    if c <= 0.0031308 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// Converts a 3-channel sRGB color to linear light.
pub fn srgb3_to_linear(rgb: [f32; 3]) -> [f32; 3] {
    [
        srgb_to_linear(rgb[0]),
        srgb_to_linear(rgb[1]),
        srgb_to_linear(rgb[2]),
    ]
}

/// Converts a 3-channel linear-light color to sRGB.
pub fn linear3_to_srgb(rgb: [f32; 3]) -> [f32; 3] {
    [
        linear_to_srgb(rgb[0]),
        linear_to_srgb(rgb[1]),
        linear_to_srgb(rgb[2]),
    ]
}

/// Computes Rec.709 relative luminance for a linear-light RGB triple.
pub fn luminance(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

/// Applies per-channel Reinhard tonemapping returning display-linear values in `[0, 1]`.
pub fn tonemap_reinhard(rgb: [f32; 3]) -> [f32; 3] {
    [
        reinhard_channel(rgb[0]),
        reinhard_channel(rgb[1]),
        reinhard_channel(rgb[2]),
    ]
}

fn clamp_f(x: f32, lo: f32, hi: f32) -> f32 {
    if x.is_nan() {
        lo
    } else {
        x.clamp(lo, hi)
    }
}

fn reinhard_channel(c: f32) -> f32 {
    let x = c.max(0.0);
    if x.is_infinite() {
        1.0
    } else {
        clamp_f(x / (1.0 + x), 0.0, 1.0)
    }
}

/// Applies per-channel Narkowicz ACES filmic tonemapping returning display-linear values in `[0, 1]`.
pub fn tonemap_aces(rgb: [f32; 3]) -> [f32; 3] {
    [
        aces_channel(rgb[0]),
        aces_channel(rgb[1]),
        aces_channel(rgb[2]),
    ]
}

fn aces_channel(c: f32) -> f32 {
    let x = c.max(0.0);
    if x.is_infinite() {
        return 1.0;
    }
    let num = x * (2.51 * x + 0.03);
    let den = (x * (2.43 * x + 0.59) + 0.14).max(1e-6);
    clamp_f(num / den, 0.0, 1.0)
}

/// Multiplies a 3-vector by a column-major 3x3 matrix (`[col0, col1, col2]`).
fn mat3_mul_vec3(cols: [[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [
        cols[0][0] * v[0] + cols[1][0] * v[1] + cols[2][0] * v[2],
        cols[0][1] * v[0] + cols[1][1] * v[1] + cols[2][1] * v[2],
        cols[0][2] * v[0] + cols[1][2] * v[1] + cols[2][2] * v[2],
    ]
}

fn agx_default_contrast_approx(x: f32) -> f32 {
    let x2 = x * x;
    let x4 = x2 * x2;
    15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x
        + 0.4298 * x2
        + 0.1191 * x
        - 0.00232
}

/// Applies three.js `AgXToneMapping` (exposure 1.0) returning display-linear sRGB values in `[0, 1]`.
pub fn tonemap_agx(rgb: [f32; 3]) -> [f32; 3] {
    const LINEAR_SRGB_TO_LINEAR_REC2020: [[f32; 3]; 3] = [
        [0.6274, 0.0691, 0.0164],
        [0.3293, 0.9195, 0.0880],
        [0.0433, 0.0113, 0.8956],
    ];
    const LINEAR_REC2020_TO_LINEAR_SRGB: [[f32; 3]; 3] = [
        [1.6605, -0.1246, -0.0182],
        [-0.5876, 1.1329, -0.1006],
        [-0.0728, -0.0083, 1.1187],
    ];
    const AGX_INSET_MATRIX: [[f32; 3]; 3] = [
        [0.856_627_17, 0.137_318_97, 0.111_898_21],
        [0.095_121_24, 0.761_242, 0.076_799_415],
        [0.048_251_607, 0.101_439_04, 0.811_302_36],
    ];
    const AGX_OUTSET_MATRIX: [[f32; 3]; 3] = [
        [1.127_100_6, -0.141_329_77, -0.141_329_77],
        [-0.110_606_64, 1.157_823_7, -0.110_606_64],
        [-0.016_493_939, -0.016_493_939, 1.251_936_4],
    ];
    const AGX_MIN_EV: f32 = -12.47393;
    const AGX_MAX_EV: f32 = 4.026069;

    let clean = [
        clamp_f(rgb[0], 0.0, 1e30),
        clamp_f(rgb[1], 0.0, 1e30),
        clamp_f(rgb[2], 0.0, 1e30),
    ];
    let rec2020 = mat3_mul_vec3(LINEAR_SRGB_TO_LINEAR_REC2020, clean);
    let inset = mat3_mul_vec3(AGX_INSET_MATRIX, rec2020);
    let ev_span = AGX_MAX_EV - AGX_MIN_EV;
    let shaped = [
        agx_default_contrast_approx(clamp_f(
            (inset[0].max(1e-10).log2() - AGX_MIN_EV) / ev_span,
            0.0,
            1.0,
        )),
        agx_default_contrast_approx(clamp_f(
            (inset[1].max(1e-10).log2() - AGX_MIN_EV) / ev_span,
            0.0,
            1.0,
        )),
        agx_default_contrast_approx(clamp_f(
            (inset[2].max(1e-10).log2() - AGX_MIN_EV) / ev_span,
            0.0,
            1.0,
        )),
    ];
    let outset = mat3_mul_vec3(AGX_OUTSET_MATRIX, shaped);
    let linear_rec2020 = [
        outset[0].max(0.0).powf(2.2),
        outset[1].max(0.0).powf(2.2),
        outset[2].max(0.0).powf(2.2),
    ];
    let linear_srgb = mat3_mul_vec3(LINEAR_REC2020_TO_LINEAR_SRGB, linear_rec2020);
    [
        clamp_f(linear_srgb[0], 0.0, 1.0),
        clamp_f(linear_srgb[1], 0.0, 1.0),
        clamp_f(linear_srgb[2], 0.0, 1.0),
    ]
}

/// Applies Blender Filmic High Contrast look, returning display-linear values in `[0, 1]`.
pub fn tonemap_filmic_high_contrast(rgb: [f32; 3]) -> [f32; 3] {
    const FILMIC_MIN_EV: f32 = -10.0;
    const FILMIC_MAX_EV: f32 = 6.5;
    const EV_SPAN: f32 = FILMIC_MAX_EV - FILMIC_MIN_EV;
    const CONTRAST_POWER: f32 = 1.65;

    let clean = [
        clamp_f(rgb[0], 0.0, 1e30),
        clamp_f(rgb[1], 0.0, 1e30),
        clamp_f(rgb[2], 0.0, 1e30),
    ];
    // Mild highlight desaturation in linear space for natural shoulder rolloff.
    let luma_lin = luminance(clean);
    let peak_lin = clean[0].max(clean[1]).max(clean[2]);
    let desat = if peak_lin > 1.0 {
        clamp_f((peak_lin - 1.0) / (peak_lin + 4.0), 0.0, 0.25)
    } else {
        0.0
    };

    let mut lin = [0.0_f32; 3];
    for ch in 0..3 {
        let c = clean[ch] + (luma_lin - clean[ch]) * desat;
        if c <= 0.0 {
            lin[ch] = 0.0;
            continue;
        }
        let t = clamp_f(
            (c.max(1e-10).log2() - FILMIC_MIN_EV) / EV_SPAN,
            0.0,
            1.0,
        );
        let tp = t.powf(CONTRAST_POWER);
        let omp = (1.0 - t).powf(CONTRAST_POWER);
        let denom = (tp + omp).max(1e-6);
        let srgb = clamp_f(tp / denom, 0.0, 1.0);
        lin[ch] = clamp_f(srgb_to_linear(srgb), 0.0, 1.0);
    }
    lin
}

/// Applies AgX Punchy / High Contrast look (`tonemap_agx` + S-curve contrast + subtle saturation lift).
pub fn tonemap_agx_high_contrast(rgb: [f32; 3]) -> [f32; 3] {
    const S_CURVE_STRENGTH: f32 = 0.45;
    const SAT_LIFT: f32 = 1.12;

    let base = tonemap_agx(rgb);
    let srgb = linear3_to_srgb(base);
    let mut contrasted_srgb = [0.0_f32; 3];
    for ch in 0..3 {
        let t = clamp_f(srgb[ch], 0.0, 1.0);
        let smooth = t * t * (3.0 - 2.0 * t);
        contrasted_srgb[ch] = clamp_f(t + S_CURVE_STRENGTH * (smooth - t), 0.0, 1.0);
    }
    let lin = srgb3_to_linear(contrasted_srgb);
    let luma = luminance(lin);
    [
        clamp_f(luma + (lin[0] - luma) * SAT_LIFT, 0.0, 1.0),
        clamp_f(luma + (lin[1] - luma) * SAT_LIFT, 0.0, 1.0),
        clamp_f(luma + (lin[2] - luma) * SAT_LIFT, 0.0, 1.0),
    ]
}

/// Converts a Planckian blackbody color temperature in `[1000.0, 40000.0]` K to normalized linear RGB.
pub fn kelvin_to_linear_rgb(kelvin: f32) -> [f32; 3] {
    let k = if kelvin.is_nan() {
        6500.0
    } else {
        kelvin.clamp(1000.0, 40000.0)
    };
    let t = k / 100.0;

    let r = if t <= 66.0 {
        255.0
    } else {
        329.698_73 * (t - 60.0).powf(-0.133_204_76)
    };

    let g = if t <= 66.0 {
        99.470_8 * t.ln() - 161.119_57
    } else {
        288.122_16 * (t - 60.0).powf(-0.075_514_85)
    };

    let b = if t >= 66.0 {
        255.0
    } else if t <= 19.0 {
        0.0
    } else {
        138.517_73 * (t - 10.0).ln() - 305.044_8
    };

    let srgb = [
        (r / 255.0).clamp(0.0, 1.0),
        (g / 255.0).clamp(0.0, 1.0),
        (b / 255.0).clamp(0.0, 1.0),
    ];
    let lin = srgb3_to_linear(srgb);
    let max_c = lin[0].max(lin[1]).max(lin[2]);
    if max_c > 1e-6 {
        [lin[0] / max_c, lin[1] / max_c, lin[2] / max_c]
    } else {
        [1.0, 1.0, 1.0]
    }
}

/// Selectable HDR-to-display tonemapping operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tonemap {
    /// Clamps linear RGB to `[0, 1]` without curve compression.
    None,
    /// Per-channel Reinhard operator.
    Reinhard,
    /// Narkowicz ACES filmic approximation.
    Aces,
    /// Three.js AgX tonemapping operator.
    Agx,
    /// Blender Filmic High Contrast look.
    FilmicHighContrast,
    /// AgX Punchy / High Contrast look.
    AgxHighContrast,
}

impl Tonemap {
    /// Applies the selected tonemapping operator, returning display-linear values in `[0, 1]`.
    pub fn apply(self, rgb: [f32; 3]) -> [f32; 3] {
        match self {
            Self::None => [
                clamp_f(rgb[0], 0.0, 1.0),
                clamp_f(rgb[1], 0.0, 1.0),
                clamp_f(rgb[2], 0.0, 1.0),
            ],
            Self::Reinhard => tonemap_reinhard(rgb),
            Self::Aces => tonemap_aces(rgb),
            Self::Agx => tonemap_agx(rgb),
            Self::FilmicHighContrast => tonemap_filmic_high_contrast(rgb),
            Self::AgxHighContrast => tonemap_agx_high_contrast(rgb),
        }
    }

    /// Parses a tonemap operator by name (`"none"`, `"reinhard"`, `"aces"`, `"agx"`, `"filmic_high_contrast"`, `"agx_high_contrast"`).
    pub fn from_name(name: &str) -> Option<Tonemap> {
        if name.eq_ignore_ascii_case("none") {
            Some(Self::None)
        } else if name.eq_ignore_ascii_case("reinhard") {
            Some(Self::Reinhard)
        } else if name.eq_ignore_ascii_case("aces") {
            Some(Self::Aces)
        } else if name.eq_ignore_ascii_case("agx") {
            Some(Self::Agx)
        } else if name.eq_ignore_ascii_case("filmic_high_contrast")
            || name.eq_ignore_ascii_case("filmic-high-contrast")
        {
            Some(Self::FilmicHighContrast)
        } else if name.eq_ignore_ascii_case("agx_high_contrast")
            || name.eq_ignore_ascii_case("agx-high-contrast")
        {
            Some(Self::AgxHighContrast)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        kelvin_to_linear_rgb, linear3_to_srgb, linear_to_srgb, luminance, srgb3_to_linear,
        srgb_to_linear, tonemap_aces, tonemap_agx, tonemap_agx_high_contrast,
        tonemap_filmic_high_contrast, tonemap_reinhard, Tonemap,
    };

    #[test]
    fn srgb_round_trip() {
        for i in 0..=100 {
            let x = i as f32 / 100.0;
            let lin = srgb_to_linear(x);
            let back = linear_to_srgb(lin);
            assert!(
                (back - x).abs() < 1e-5,
                "round-trip failed at {x}: {back}"
            );
            let v = [x, x * 0.5, x * 0.25];
            let v_back = linear3_to_srgb(srgb3_to_linear(v));
            for c in 0..3 {
                assert!((v_back[c] - v[c]).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn tonemap_endpoints() {
        let zero = [0.0, 0.0, 0.0];
        let bright = [1000.0, 1000.0, 1000.0];
        for tm in [
            Tonemap::None,
            Tonemap::Reinhard,
            Tonemap::Aces,
            Tonemap::Agx,
            Tonemap::FilmicHighContrast,
            Tonemap::AgxHighContrast,
        ] {
            let z = tm.apply(zero);
            let b = tm.apply(bright);
            for c in 0..3 {
                assert!(z[c] >= 0.0 && z[c] < 1e-3, "{tm:?} zero[{c}] = {}", z[c]);
                assert!(b[c] >= 0.0 && b[c] <= 1.0, "{tm:?} bright[{c}] = {}", b[c]);
            }
        }
        assert!(tonemap_reinhard(bright)[0] <= 1.0);
        assert!(tonemap_aces(bright)[0] <= 1.0);
        assert!(tonemap_agx(bright)[0] <= 1.0);
    }

    #[test]
    fn agx_monotonic_on_grey_ramp() {
        let mut prev_lum = -1.0_f32;
        for i in 0..=64 {
            let v = if i == 0 {
                0.0
            } else {
                2.0_f32.powf((i as f32 - 32.0) * 0.25)
            };
            let out = tonemap_agx([v, v, v]);
            let lum = luminance(out);
            assert!(
                lum >= prev_lum - 1e-6,
                "non-monotonic at step {i} (v={v}): {lum} < {prev_lum}"
            );
            prev_lum = lum;
        }
    }

    #[test]
    fn tonemap_from_name() {
        assert_eq!(Tonemap::from_name("none"), Some(Tonemap::None));
        assert_eq!(Tonemap::from_name("reinhard"), Some(Tonemap::Reinhard));
        assert_eq!(Tonemap::from_name("aces"), Some(Tonemap::Aces));
        assert_eq!(Tonemap::from_name("agx"), Some(Tonemap::Agx));
        assert_eq!(
            Tonemap::from_name("filmic_high_contrast"),
            Some(Tonemap::FilmicHighContrast)
        );
        assert_eq!(
            Tonemap::from_name("agx_high_contrast"),
            Some(Tonemap::AgxHighContrast)
        );
        assert_eq!(Tonemap::from_name("unknown"), None);
    }

    #[test]
    fn filmic_hc_monotonic_and_bounded() {
        let mut prev_lum = -1.0_f32;
        for i in 0..=64 {
            let v = if i == 0 {
                0.0
            } else {
                2.0_f32.powf((i as f32 - 32.0) * 0.25)
            };
            let out = tonemap_filmic_high_contrast([v, v, v]);
            for ch in out {
                assert!(
                    ch.is_finite() && (0.0..=1.0).contains(&ch),
                    "out of bounds at {v}: {out:?}"
                );
            }
            let lum = luminance(out);
            assert!(
                lum >= prev_lum - 1e-6,
                "non-monotonic at step {i} (v={v}): {lum} < {prev_lum}"
            );
            prev_lum = lum;
        }
        let nan_neg = tonemap_filmic_high_contrast([f32::NAN, -1.0, 0.0]);
        assert_eq!(nan_neg, [0.0, 0.0, 0.0]);
        let inf_blue = tonemap_filmic_high_contrast([f32::NAN, -1.0, f32::INFINITY]);
        assert!(inf_blue.iter().all(|c| c.is_finite() && (0.0..=1.0).contains(c)));
        assert!(inf_blue[2] > 0.99 && inf_blue[2] <= 1.0);
    }

    #[test]
    fn agx_hc_has_higher_contrast_than_agx() {
        let dark = [0.05_f32, 0.05, 0.05];
        let bright = [2.0_f32, 2.0, 2.0];
        let agx_span = luminance(tonemap_agx(bright)) - luminance(tonemap_agx(dark));
        let hc_span = luminance(tonemap_agx_high_contrast(bright))
            - luminance(tonemap_agx_high_contrast(dark));
        assert!(
            hc_span > agx_span,
            "expected AgX HC span ({hc_span}) > AgX span ({agx_span})"
        );
    }

    #[test]
    fn kelvin_warm_vs_cool_order() {
        let warm = kelvin_to_linear_rgb(2700.0);
        let neutral = kelvin_to_linear_rgb(6500.0);
        let cool = kelvin_to_linear_rgb(10000.0);

        assert!(warm[0] > warm[2], "2700K should have R > B: {warm:?}");
        assert!(cool[2] > cool[0], "10000K should have B > R: {cool:?}");
        for ch in neutral {
            assert!(
                (ch - 1.0).abs() < 0.08,
                "6500K should be near white: {neutral:?}"
            );
        }
    }
}
