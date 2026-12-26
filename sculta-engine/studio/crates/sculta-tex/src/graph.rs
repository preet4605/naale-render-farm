//! Per-texel procedural shader DAG and texture baking utilities.

use crate::noise::{fbm, gradient_noise, voronoi};
use crate::patterns::{brick, bump_to_normal, checker, triangle_wave, Brick, ColorRamp};

/// Maximum number of nodes permitted in a [`Graph`].
pub const MAX_GRAPH_NODES: usize = 64;

/// Intermediate value produced by evaluating a [`Node`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value {
    /// Scalar float value.
    S(f32),
    /// RGB color triple.
    C([f32; 3]),
}

impl Value {
    /// Converts this value to a scalar float, taking the channel mean for colors.
    #[inline]
    pub fn as_scalar(self) -> f32 {
        match self {
            Self::S(s) => s,
            Self::C(c) => (c[0] + c[1] + c[2]) / 3.0,
        }
    }

    /// Converts this value to an RGB color, splatting scalars across all three channels.
    #[inline]
    pub fn as_rgb(self) -> [f32; 3] {
        match self {
            Self::S(s) => [s, s, s],
            Self::C(c) => c,
        }
    }
}

/// A single node in a procedural shader DAG.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    /// Constant scalar value.
    Const(f32),
    /// Wrapped U texture coordinate in `[0, 1]`.
    UvX,
    /// Wrapped V texture coordinate in `[0, 1]`.
    UvY,
    /// 2D gradient noise remapped to `[0, 1]`.
    Noise { scale: f32, seed: u32 },
    /// 2D fractal Brownian motion remapped to `[0, 1]`.
    Fbm {
        scale: f32,
        seed: u32,
        octaves: u32,
    },
    /// 2D Voronoi cellular distance (`f1`).
    Voronoi { scale: f32, seed: u32 },
    /// 2D checkerboard pattern (`0.0` or `1.0`).
    Checker { scale: f32 },
    /// 2D brick pattern (`1.0` in brick, `0.0` in mortar).
    Brick {
        brick_w: f32,
        brick_h: f32,
        mortar: f32,
        row_offset: f32,
    },
    /// Horizontal UV gradient (equivalent to `UvX`).
    Gradient,
    /// 1D triangle wave along U with frequency `scale` and offset `phase`.
    Wave { scale: f32, phase: f32 },
    /// Scalar sum of two node outputs.
    Add(usize, usize),
    /// Scalar product of two node outputs.
    Mul(usize, usize),
    /// Scalar linear interpolation between `a` and `b` using clamped `t`.
    Mix { a: usize, b: usize, t: usize },
    /// Clamps a scalar node output to `[0, 1]`.
    Clamp(usize),
    /// Computes `1.0 - x` on a scalar node output.
    Invert(usize),
    /// Evaluates a [`ColorRamp`] on a scalar input and yields an RGB color.
    Ramp { input: usize, ramp: ColorRamp },
}

/// Topologically ordered shader DAG evaluated per texel.
#[derive(Debug, Clone, PartialEq)]
pub struct Graph {
    /// List of shader nodes in topological order (`deps < own_index`).
    pub nodes: Vec<Node>,
    /// Index of the output node in `nodes`.
    pub output: usize,
}

#[inline]
fn finite_or_zero(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

#[inline]
fn fract01(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    (x - x.floor()).clamp(0.0, 1.0)
}

#[inline]
fn f32_to_u8(x: f32) -> u8 {
    if !x.is_finite() {
        return 0;
    }
    (x.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[inline]
fn texel_uv(x: usize, y: usize, w: usize, h: usize) -> [f32; 2] {
    [(x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32]
}

impl Graph {
    /// Validates topological ordering (`dep < index`), `output` bounds, and `<= 64` nodes.
    pub fn validate(&self) -> Result<(), String> {
        if self.nodes.is_empty() {
            return Err("graph contains no nodes".to_owned());
        }
        if self.nodes.len() > MAX_GRAPH_NODES {
            return Err(format!(
                "graph exceeds maximum of {MAX_GRAPH_NODES} nodes (got {})",
                self.nodes.len()
            ));
        }
        if self.output >= self.nodes.len() {
            return Err(format!(
                "output index {} out of range for {} nodes",
                self.output,
                self.nodes.len()
            ));
        }

        for (idx, node) in self.nodes.iter().enumerate() {
            let check = |dep: usize| -> Result<(), String> {
                if dep >= idx {
                    return Err(format!(
                        "node {idx} references index {dep} which is not strictly before it"
                    ));
                }
                Ok(())
            };

            match node {
                Node::Const(_)
                | Node::UvX
                | Node::UvY
                | Node::Noise { .. }
                | Node::Fbm { .. }
                | Node::Voronoi { .. }
                | Node::Checker { .. }
                | Node::Brick { .. }
                | Node::Gradient
                | Node::Wave { .. } => {}
                Node::Add(a, b) | Node::Mul(a, b) => {
                    check(*a)?;
                    check(*b)?;
                }
                Node::Mix { a, b, t } => {
                    check(*a)?;
                    check(*b)?;
                    check(*t)?;
                }
                Node::Clamp(a) | Node::Invert(a) => {
                    check(*a)?;
                }
                Node::Ramp { input, .. } => {
                    check(*input)?;
                }
            }
        }

        Ok(())
    }

    fn eval_value(&self, uv: [f32; 2]) -> Value {
        if self.validate().is_err() {
            return Value::S(0.0);
        }

        let u = fract01(uv[0]);
        let v = fract01(uv[1]);
        let mut values = [Value::S(0.0); MAX_GRAPH_NODES];

        let scalar_at = |vals: &[Value; MAX_GRAPH_NODES], idx: usize| -> f32 {
            vals.get(idx).copied().map_or(0.0, Value::as_scalar)
        };

        for (idx, node) in self.nodes.iter().enumerate().take(self.output + 1) {
            let val = match node {
                Node::Const(c) => Value::S(finite_or_zero(*c)),
                Node::UvX | Node::Gradient => Value::S(u),
                Node::UvY => Value::S(v),
                Node::Noise { scale, seed } => {
                    let s = finite_or_zero(*scale);
                    let n = gradient_noise(*seed, [u * s, v * s, 0.0]);
                    Value::S((n * 0.5 + 0.5).clamp(0.0, 1.0))
                }
                Node::Fbm {
                    scale,
                    seed,
                    octaves,
                } => {
                    let s = finite_or_zero(*scale);
                    let n = fbm(*seed, [u * s, v * s, 0.0], *octaves, 2.0, 0.5);
                    Value::S((n * 0.5 + 0.5).clamp(0.0, 1.0))
                }
                Node::Voronoi { scale, seed } => {
                    let s = finite_or_zero(*scale);
                    Value::S(voronoi(*seed, [u * s, v * s, 0.0]).f1)
                }
                Node::Checker { scale } => {
                    let s = finite_or_zero(*scale);
                    Value::S(checker([u * s, v * s, 0.0]))
                }
                Node::Brick {
                    brick_w,
                    brick_h,
                    mortar,
                    row_offset,
                } => {
                    let params = Brick {
                        brick_w: *brick_w,
                        brick_h: *brick_h,
                        mortar: *mortar,
                        row_offset: *row_offset,
                    };
                    Value::S(brick([u, v], &params))
                }
                Node::Wave { scale, phase } => {
                    let s = finite_or_zero(*scale);
                    let p = finite_or_zero(*phase);
                    Value::S(triangle_wave(u * s + p))
                }
                Node::Add(a, b) => {
                    Value::S(scalar_at(&values, *a) + scalar_at(&values, *b))
                }
                Node::Mul(a, b) => {
                    Value::S(scalar_at(&values, *a) * scalar_at(&values, *b))
                }
                Node::Mix { a, b, t } => {
                    let va = scalar_at(&values, *a);
                    let vb = scalar_at(&values, *b);
                    let vt = scalar_at(&values, *t).clamp(0.0, 1.0);
                    Value::S(va + vt * (vb - va))
                }
                Node::Clamp(a) => Value::S(scalar_at(&values, *a).clamp(0.0, 1.0)),
                Node::Invert(a) => Value::S(1.0 - scalar_at(&values, *a)),
                Node::Ramp { input, ramp } => {
                    let c = ramp.eval(scalar_at(&values, *input));
                    Value::C([c[0], c[1], c[2]])
                }
            };
            if let Some(slot) = values.get_mut(idx) {
                *slot = val;
            }
        }

        values.get(self.output).copied().unwrap_or(Value::S(0.0))
    }

    /// Evaluates the graph at `uv` (wrapped with `fract` into `[0, 1]`), returning RGB.
    pub fn eval(&self, uv: [f32; 2]) -> [f32; 3] {
        self.eval_value(uv).as_rgb()
    }
}

/// Bakes a graph into a display-sRGB RGBA8 buffer (`w * h * 4` bytes, alpha `255`).
pub fn bake_basecolor(g: &Graph, w: usize, h: usize) -> Vec<u8> {
    let Some(total_bytes) = w.checked_mul(h).and_then(|p| p.checked_mul(4)) else {
        return Vec::new();
    };
    if w == 0 || h == 0 {
        return Vec::new();
    }

    let mut out = Vec::with_capacity(total_bytes);
    for y in 0..h {
        for x in 0..w {
            let rgb = g.eval(texel_uv(x, y, w, h));
            out.push(f32_to_u8(rgb[0]));
            out.push(f32_to_u8(rgb[1]));
            out.push(f32_to_u8(rgb[2]));
            out.push(255);
        }
    }
    out
}

/// Treats the graph's scalar output as a height map and bakes tangent-space normals to RGBA8 (`alpha = 255`).
pub fn bake_normal(g: &Graph, w: usize, h: usize, strength: f32) -> Vec<u8> {
    let Some(total_pixels) = w.checked_mul(h) else {
        return Vec::new();
    };
    let Some(total_bytes) = total_pixels.checked_mul(4) else {
        return Vec::new();
    };
    if w == 0 || h == 0 {
        return Vec::new();
    }

    let mut heights = Vec::with_capacity(total_pixels);
    for y in 0..h {
        for x in 0..w {
            heights.push(g.eval_value(texel_uv(x, y, w, h)).as_scalar());
        }
    }

    let normals = bump_to_normal(&heights, w, h, strength);
    let mut out = Vec::with_capacity(total_bytes);
    for n in normals {
        out.push(f32_to_u8(n[0] * 0.5 + 0.5));
        out.push(f32_to_u8(n[1] * 0.5 + 0.5));
        out.push(f32_to_u8(n[2] * 0.5 + 0.5));
        out.push(255);
    }
    out
}

/// Bakes glTF ORM channels (`R = occlusion`, `G = roughness`, `B = metallic`, `A = 255`).
pub fn bake_orm(
    occlusion: &Graph,
    roughness: &Graph,
    metallic: &Graph,
    w: usize,
    h: usize,
) -> Vec<u8> {
    let Some(total_bytes) = w.checked_mul(h).and_then(|p| p.checked_mul(4)) else {
        return Vec::new();
    };
    if w == 0 || h == 0 {
        return Vec::new();
    }

    let mut out = Vec::with_capacity(total_bytes);
    for y in 0..h {
        for x in 0..w {
            let uv = texel_uv(x, y, w, h);
            let r = f32_to_u8(occlusion.eval_value(uv).as_scalar());
            let g = f32_to_u8(roughness.eval_value(uv).as_scalar());
            let b = f32_to_u8(metallic.eval_value(uv).as_scalar());
            out.extend_from_slice(&[r, g, b, 255]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{
        bake_basecolor, bake_normal, bake_orm, Graph, Node, Value, MAX_GRAPH_NODES,
    };
    use crate::patterns::ColorRamp;
    use crate::png::decode_png;
    use crate::png_encode::encode_png_rgba8;

    #[test]
    fn validate_rejects_forward_reference_out_of_range_and_over_64_nodes() {
        let forward = Graph {
            nodes: vec![Node::Invert(1), Node::Const(0.5)],
            output: 0,
        };
        assert!(forward.validate().is_err());

        let self_ref = Graph {
            nodes: vec![Node::Invert(0)],
            output: 0,
        };
        assert!(self_ref.validate().is_err());

        let bad_output = Graph {
            nodes: vec![Node::Const(1.0)],
            output: 1,
        };
        assert!(bad_output.validate().is_err());

        let too_many = Graph {
            nodes: vec![Node::Const(0.0); MAX_GRAPH_NODES + 1],
            output: 0,
        };
        assert!(too_many.validate().is_err());

        let empty = Graph {
            nodes: Vec::new(),
            output: 0,
        };
        assert!(empty.validate().is_err());

        let at_limit = Graph {
            nodes: vec![Node::Const(0.5); MAX_GRAPH_NODES],
            output: MAX_GRAPH_NODES - 1,
        };
        assert!(at_limit.validate().is_ok());
    }

    #[test]
    fn eval_mul_const() {
        let g = Graph {
            nodes: vec![Node::Const(2.0), Node::Const(3.0), Node::Mul(0, 1)],
            output: 2,
        };
        assert!(g.validate().is_ok());
        assert_eq!(g.eval([0.25, 0.75]), [6.0, 6.0, 6.0]);
    }

    #[test]
    fn eval_scalar_ops_on_color_use_mean_and_uv_wraps() {
        let ramp = ColorRamp::new(vec![
            (0.0, [0.0, 0.0, 0.0, 1.0]),
            (1.0, [0.3, 0.6, 0.9, 1.0]),
        ]);
        let g = Graph {
            nodes: vec![
                Node::Gradient,
                Node::Ramp { input: 0, ramp },
                Node::Invert(1),
            ],
            output: 2,
        };
        assert!(g.validate().is_ok());
        // At u = 1.5 -> fract(1.5) = 0.5 -> ramp = [0.15, 0.30, 0.45], mean = 0.30, invert = 0.70.
        let out = g.eval([1.5, 0.0]);
        assert!((out[0] - 0.70).abs() < 1e-6);
        assert!((out[1] - 0.70).abs() < 1e-6);
        assert!((out[2] - 0.70).abs() < 1e-6);

        let val = Value::C([0.3, 0.6, 0.9]);
        assert!((val.as_scalar() - 0.6).abs() < 1e-6);
    }

    #[test]
    fn bake_is_deterministic_and_correct_length() {
        let ramp = ColorRamp::new(vec![
            (0.0, [0.1, 0.2, 0.3, 1.0]),
            (1.0, [0.9, 0.8, 0.4, 1.0]),
        ]);
        let g = Graph {
            nodes: vec![
                Node::Fbm {
                    scale: 4.0,
                    seed: 42,
                    octaves: 3,
                },
                Node::Noise {
                    scale: 8.0,
                    seed: 7,
                },
                Node::Voronoi {
                    scale: 3.0,
                    seed: 9,
                },
                Node::Checker { scale: 4.0 },
                Node::Brick {
                    brick_w: 0.5,
                    brick_h: 0.25,
                    mortar: 0.05,
                    row_offset: 0.5,
                },
                Node::Wave {
                    scale: 2.0,
                    phase: 0.1,
                },
                Node::Mix { a: 0, b: 1, t: 3 },
                Node::Add(2, 4),
                Node::Mul(6, 5),
                Node::Clamp(8),
                Node::Ramp { input: 9, ramp },
            ],
            output: 10,
        };
        assert!(g.validate().is_ok());

        let a = bake_basecolor(&g, 16, 12);
        let b = bake_basecolor(&g, 16, 12);
        assert_eq!(a.len(), 16 * 12 * 4);
        assert_eq!(a, b);
    }

    #[test]
    fn bake_normal_of_constant_height_is_flat_up() {
        let g = Graph {
            nodes: vec![Node::Const(0.42)],
            output: 0,
        };
        let n = bake_normal(&g, 8, 6, 2.0);
        assert_eq!(n.len(), 8 * 6 * 4);
        for px in n.chunks_exact(4) {
            assert_eq!(px, [128, 128, 255, 255]);
        }
    }

    #[test]
    fn bake_orm_channels_match_graphs() {
        let occ = Graph {
            nodes: vec![Node::Const(0.2)],
            output: 0,
        };
        let rough = Graph {
            nodes: vec![Node::Const(0.6)],
            output: 0,
        };
        let metal = Graph {
            nodes: vec![Node::Const(1.0)],
            output: 0,
        };
        let orm = bake_orm(&occ, &rough, &metal, 4, 3);
        assert_eq!(orm.len(), 4 * 3 * 4);
        for px in orm.chunks_exact(4) {
            assert_eq!(px, [51, 153, 255, 255]);
        }
    }

    #[test]
    fn baked_png_round_trips_through_decode_png() {
        let ramp = ColorRamp::new(vec![
            (0.0, [0.0, 0.25, 0.5, 1.0]),
            (1.0, [1.0, 0.75, 0.0, 1.0]),
        ]);
        let g = Graph {
            nodes: vec![Node::UvX, Node::UvY, Node::Mix { a: 0, b: 1, t: 0 }, Node::Ramp { input: 2, ramp }],
            output: 3,
        };
        let (w, h) = (17, 13);
        let baked = bake_basecolor(&g, w, h);
        let Ok(png_bytes) = encode_png_rgba8(w, h, &baked) else {
            panic!("encode_png_rgba8 failed");
        };
        let Ok(decoded) = decode_png(&png_bytes, 1024) else {
            panic!("decode_png failed");
        };
        assert_eq!(decoded.width, w as u32);
        assert_eq!(decoded.height, h as u32);
        assert_eq!(decoded.data, baked);
    }
}
