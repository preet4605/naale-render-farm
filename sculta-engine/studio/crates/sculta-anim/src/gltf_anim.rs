//! Pure data producers for glTF 2.0 animation channels and binary buffers.

use std::fmt::Write as _;

use crate::fcurve::FCurve;

/// Target property path for a glTF animation channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelPath {
    /// Node translation (`"translation"`, 3 floats per sample).
    Translation,
    /// Node rotation quaternion `xyzw` (`"rotation"`, 4 floats per sample).
    Rotation,
    /// Node scale (`"scale"`, 3 floats per sample).
    Scale,
    /// Morph target weights (`"weights"`, 1+ floats per sample).
    Weights,
}

impl ChannelPath {
    fn as_str(self) -> &'static str {
        match self {
            ChannelPath::Translation => "translation",
            ChannelPath::Rotation => "rotation",
            ChannelPath::Scale => "scale",
            ChannelPath::Weights => "weights",
        }
    }
}

/// Interpolation mode for a glTF animation sampler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GltfInterp {
    /// Linear interpolation (`"LINEAR"`).
    Linear,
    /// Constant / stepped interpolation (`"STEP"`).
    Step,
    /// Cubic spline interpolation (`"CUBICSPLINE"`).
    CubicSpline,
}

impl GltfInterp {
    fn as_str(self) -> &'static str {
        match self {
            GltfInterp::Linear => "LINEAR",
            GltfInterp::Step => "STEP",
            GltfInterp::CubicSpline => "CUBICSPLINE",
        }
    }
}

/// Sampled glTF animation channel data ready for serialization.
#[derive(Debug, Clone, PartialEq)]
pub struct Channel {
    /// Target glTF node index.
    pub node: usize,
    /// Target TRS or weights path.
    pub path: ChannelPath,
    /// Keyframe timestamps in seconds.
    pub times: Vec<f32>,
    /// Packed scalar values matching `path` and `times.len()`.
    pub values: Vec<f32>,
    /// Sampler interpolation mode.
    pub interp: GltfInterp,
}

/// Uniformly samples `curves` at `1 / fps` over `[start, end]` into a linear `Channel`.
///
/// `Rotation` expects 4 `xyzw` curves and normalizes each sampled quaternion.
/// `Translation` and `Scale` expect 3 `xyz` curves; `Weights` samples all given curves.
pub fn sample_curve_to_channel(
    node: usize,
    path: ChannelPath,
    curves: &[&FCurve],
    fps: f32,
    start: f32,
    end: f32,
) -> Channel {
    if !fps.is_finite() || fps <= 0.0 || !start.is_finite() || !end.is_finite() || end < start {
        return Channel {
            node,
            path,
            times: Vec::new(),
            values: Vec::new(),
            interp: GltfInterp::Linear,
        };
    }

    let span = end as f64 - start as f64;
    let steps = (span * fps as f64).ceil().clamp(1.0, 100_000.0) as usize;
    let sample_count = steps + 1;
    let components = match path {
        ChannelPath::Translation | ChannelPath::Scale => 3,
        ChannelPath::Rotation => 4,
        ChannelPath::Weights => curves.len(),
    };

    let mut times = Vec::with_capacity(sample_count);
    let mut values = Vec::with_capacity(sample_count * components);

    for i in 0..sample_count {
        let t = if sample_count > 1 && i == sample_count - 1 {
            end
        } else {
            (start + i as f32 / fps).min(end)
        };
        if times.last().is_some_and(|&prev| t <= prev) {
            continue;
        }
        times.push(t);
        match path {
            ChannelPath::Translation => {
                for c in 0..3 {
                    let v = curves.get(c).map_or(0.0, |curve| curve.eval(t));
                    values.push(v);
                }
            }
            ChannelPath::Scale => {
                for c in 0..3 {
                    let v = curves.get(c).map_or(1.0, |curve| curve.eval(t));
                    values.push(v);
                }
            }
            ChannelPath::Rotation => {
                let x = curves.first().map_or(0.0, |curve| curve.eval(t)) as f64;
                let y = curves.get(1).map_or(0.0, |curve| curve.eval(t)) as f64;
                let z = curves.get(2).map_or(0.0, |curve| curve.eval(t)) as f64;
                let w = curves.get(3).map_or(1.0, |curve| curve.eval(t)) as f64;
                let len_sq = x * x + y * y + z * z + w * w;
                if len_sq.is_finite() && len_sq > 1e-24 {
                    let inv = 1.0 / len_sq.sqrt();
                    values.push((x * inv) as f32);
                    values.push((y * inv) as f32);
                    values.push((z * inv) as f32);
                    values.push((w * inv) as f32);
                } else {
                    values.extend_from_slice(&[0.0, 0.0, 0.0, 1.0]);
                }
            }
            ChannelPath::Weights => {
                for curve in curves {
                    values.push(curve.eval(t));
                }
            }
        }
    }

    Channel {
        node,
        path,
        times,
        values,
        interp: GltfInterp::Linear,
    }
}

/// Builds a glTF 2.0 animation JSON object and its little-endian `f32` binary buffer.
///
/// JSON shape:
/// `{"name":..,"samplers":[{"input":A,"output":B,"interpolation":"LINEAR"}],"channels":[{"sampler":i,"target":{"node":n,"path":"translation"}}]}`
///
/// Accessor indices start at `accessor_base`: channel `i` uses `accessor_base + 2 * i`
/// for `times` and `accessor_base + 2 * i + 1` for `values`. The returned buffer stores
/// each channel's `times` followed by its `values` as little-endian `f32`s, padded to 4 bytes.
pub fn build_animation_json(
    name: &str,
    channels: &[Channel],
    accessor_base: usize,
) -> (String, Vec<u8>) {
    let mut json = String::new();
    json.push_str("{\"name\":\"");
    push_json_escaped(&mut json, name);
    json.push_str("\",\"samplers\":[");

    for (i, ch) in channels.iter().enumerate() {
        if i > 0 {
            json.push(',');
        }
        let input = accessor_base + 2 * i;
        let output = input + 1;
        let _ = write!(
            json,
            "{{\"input\":{},\"output\":{},\"interpolation\":\"{}\"}}",
            input,
            output,
            ch.interp.as_str()
        );
    }

    json.push_str("],\"channels\":[");
    for (i, ch) in channels.iter().enumerate() {
        if i > 0 {
            json.push(',');
        }
        let _ = write!(
            json,
            "{{\"sampler\":{},\"target\":{{\"node\":{},\"path\":\"{}\"}}}}",
            i,
            ch.node,
            ch.path.as_str()
        );
    }
    json.push_str("]}");

    let total_floats: usize = channels
        .iter()
        .map(|ch| ch.times.len() + ch.values.len())
        .sum();
    let mut buf = Vec::with_capacity(total_floats * 4);
    for ch in channels {
        for &t in &ch.times {
            buf.extend_from_slice(&t.to_le_bytes());
        }
        pad_to_4(&mut buf);
        for &v in &ch.values {
            buf.extend_from_slice(&v.to_le_bytes());
        }
        pad_to_4(&mut buf);
    }

    (json, buf)
}

fn pad_to_4(buf: &mut Vec<u8>) {
    while buf.len() % 4 != 0 {
        buf.push(0);
    }
}

fn push_json_escaped(out: &mut String, s: &str) {
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04X}", c as u32);
            }
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{build_animation_json, sample_curve_to_channel, ChannelPath, GltfInterp};
    use crate::fcurve::{Extrapolate, FCurve, Interp, Key};

    fn linear_curve(t0: f32, v0: f32, t1: f32, v1: f32) -> FCurve {
        let mut c = FCurve::new(Extrapolate::Constant);
        c.insert_key(Key::new(t0, v0, Interp::Linear));
        c.insert_key(Key::new(t1, v1, Interp::Linear));
        c
    }

    fn braces_balanced(s: &str) -> bool {
        let mut curly = 0_i32;
        let mut square = 0_i32;
        let mut in_string = false;
        let mut escaped = false;
        for ch in s.chars() {
            if in_string {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    in_string = false;
                }
                continue;
            }
            match ch {
                '"' => in_string = true,
                '{' => curly += 1,
                '}' => {
                    curly -= 1;
                    if curly < 0 {
                        return false;
                    }
                }
                '[' => square += 1,
                ']' => {
                    square -= 1;
                    if square < 0 {
                        return false;
                    }
                }
                _ => {}
            }
        }
        !in_string && curly == 0 && square == 0
    }

    #[test]
    fn sample_linear_24fps_midpoint_and_count() {
        let x = linear_curve(0.0, 0.0, 1.0, 10.0);
        let y = linear_curve(0.0, 2.0, 1.0, 6.0);
        let z = linear_curve(0.0, -4.0, 1.0, 4.0);
        let ch = sample_curve_to_channel(3, ChannelPath::Translation, &[&x, &y, &z], 24.0, 0.0, 1.0);

        assert_eq!(ch.node, 3);
        assert_eq!(ch.path, ChannelPath::Translation);
        assert_eq!(ch.interp, GltfInterp::Linear);
        assert_eq!(ch.times.len(), 25);
        assert_eq!(ch.values.len(), 25 * 3);
        assert!((ch.times[12] - 0.5).abs() < 1e-6);
        assert!((ch.values[12 * 3] - 5.0).abs() < 1e-5);
        assert!((ch.values[12 * 3 + 1] - 4.0).abs() < 1e-5);
        assert!((ch.values[12 * 3 + 2] - 0.0).abs() < 1e-5);
    }

    #[test]
    fn rotation_samples_are_unit_length() {
        let x = linear_curve(0.0, 0.0, 1.0, 1.0);
        let y = linear_curve(0.0, 1.0, 1.0, 0.0);
        let z = linear_curve(0.0, 0.0, 1.0, 0.5);
        let w = linear_curve(0.0, 1.0, 1.0, 1.0);
        let ch = sample_curve_to_channel(0, ChannelPath::Rotation, &[&x, &y, &z, &w], 12.0, 0.0, 1.0);

        assert_eq!(ch.times.len(), 13);
        assert_eq!(ch.values.len(), 13 * 4);
        for chunk in ch.values.chunks_exact(4) {
            let norm = (chunk[0] * chunk[0]
                + chunk[1] * chunk[1]
                + chunk[2] * chunk[2]
                + chunk[3] * chunk[3])
                .sqrt();
            assert!((norm - 1.0).abs() < 1e-5, "non-unit quat norm {}", norm);
        }
    }

    #[test]
    fn json_shape_escaping_and_buffer_layout() {
        let x = linear_curve(0.0, 1.0, 1.0, 2.0);
        let y = linear_curve(0.0, 0.0, 1.0, 0.0);
        let z = linear_curve(0.0, 0.0, 1.0, 0.0);
        let ch0 = sample_curve_to_channel(2, ChannelPath::Translation, &[&x, &y, &z], 24.0, 0.0, 1.0);
        let ch1 = sample_curve_to_channel(5, ChannelPath::Weights, &[&x], 10.0, 0.0, 0.5);

        let (json, buf) = build_animation_json("walk\"cycle", &[ch0.clone(), ch1.clone()], 4);
        assert!(braces_balanced(&json), "unbalanced json: {}", json);
        assert!(json.contains("\"name\":\"walk\\\"cycle\""));
        assert!(json.contains("\"samplers\":[{\"input\":4,\"output\":5,\"interpolation\":\"LINEAR\"},{\"input\":6,\"output\":7,\"interpolation\":\"LINEAR\"}]"));
        assert!(json.contains("\"channels\":[{\"sampler\":0,\"target\":{\"node\":2,\"path\":\"translation\"}},{\"sampler\":1,\"target\":{\"node\":5,\"path\":\"weights\"}}]"));

        let expected_bytes =
            4 * (ch0.times.len() + ch0.values.len() + ch1.times.len() + ch1.values.len());
        assert_eq!(buf.len(), expected_bytes);
        assert_eq!(&buf[0..4], &ch0.times[0].to_le_bytes());
        let first_val_offset = ch0.times.len() * 4;
        assert_eq!(
            &buf[first_val_offset..first_val_offset + 4],
            &ch0.values[0].to_le_bytes()
        );
    }

    #[test]
    fn huge_span_clamped_and_strictly_increasing() {
        let x = linear_curve(0.0, 0.0, 1e9, 100.0);
        let y = linear_curve(0.0, 0.0, 1e9, 0.0);
        let z = linear_curve(0.0, 0.0, 1e9, 0.0);
        let ch = sample_curve_to_channel(0, ChannelPath::Translation, &[&x, &y, &z], 60.0, 0.0, 1e9);
        assert!(!ch.times.is_empty());
        assert!(ch.times.len() <= 100_001);
        assert_eq!(ch.values.len(), ch.times.len() * 3);
        assert!(ch.times.windows(2).all(|w| w[1] > w[0]));
        assert_eq!(ch.times.last().copied(), Some(1e9));
    }
}
