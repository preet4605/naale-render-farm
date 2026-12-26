//! Procedural 2D/3D texture patterns, color ramps, and bump-to-normal conversion.

/// Sanitizes a single float so non-finite values become `0.0`.
#[inline]
fn finite_or_zero(x: f32) -> f32 {
    if x.is_finite() { x } else { 0.0 }
}

/// Sanitizes an RGBA color so all channels are finite.
#[inline]
fn sanitize_rgba(c: [f32; 4]) -> [f32; 4] {
    [
        finite_or_zero(c[0]),
        finite_or_zero(c[1]),
        finite_or_zero(c[2]),
        finite_or_zero(c[3]),
    ]
}

/// 3D checkerboard pattern returning `0.0` for even cells and `1.0` for odd cells.
pub fn checker(p: [f32; 3]) -> f32 {
    let x = finite_or_zero(p[0]).floor() as i32;
    let y = finite_or_zero(p[1]).floor() as i32;
    let z = finite_or_zero(p[2]).floor() as i32;
    if (x.wrapping_add(y).wrapping_add(z) & 1) == 0 {
        0.0
    } else {
        1.0
    }
}

/// Unit-period triangle wave in `[0, 1]` (`0.0` at integers, `1.0` at half-integers).
pub fn triangle_wave(t: f32) -> f32 {
    if !t.is_finite() {
        return 0.0;
    }
    let frac = (t - t.floor()).clamp(0.0, 1.0);
    (1.0 - (2.0 * frac - 1.0).abs()).clamp(0.0, 1.0)
}

/// Configuration parameters for a 2D procedural brick pattern.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Brick {
    /// Width of a brick cell in UV units.
    pub brick_w: f32,
    /// Height of a brick row in UV units.
    pub brick_h: f32,
    /// Mortar gap thickness in UV units.
    pub mortar: f32,
    /// Horizontal offset applied to odd rows as a fraction of `brick_w`.
    pub row_offset: f32,
}

/// 2D procedural brick pattern returning `1.0` inside bricks and `0.0` in mortar.
pub fn brick(uv: [f32; 2], params: &Brick) -> f32 {
    let x = finite_or_zero(uv[0]);
    let y = finite_or_zero(uv[1]);
    if !params.brick_w.is_finite()
        || params.brick_w <= 0.0
        || !params.brick_h.is_finite()
        || params.brick_h <= 0.0
    {
        return 0.0;
    }
    let mortar = if params.mortar.is_finite() && params.mortar > 0.0 {
        params.mortar
    } else {
        0.0
    };
    let row_offset = finite_or_zero(params.row_offset);

    let row_coord = y / params.brick_h;
    if !row_coord.is_finite() {
        return 0.0;
    }
    let row_floor = row_coord.floor();
    let row = row_floor as i32;
    let local_y = (row_coord - row_floor) * params.brick_h;

    let x_shifted = if (row & 1) != 0 {
        x + row_offset * params.brick_w
    } else {
        x
    };
    let col_coord = x_shifted / params.brick_w;
    if !col_coord.is_finite() {
        return 0.0;
    }
    let col_floor = col_coord.floor();
    let local_x = (col_coord - col_floor) * params.brick_w;

    let half_m = mortar * 0.5;
    if local_x < half_m
        || local_x > params.brick_w - half_m
        || local_y < half_m
        || local_y > params.brick_h - half_m
    {
        0.0
    } else {
        1.0
    }
}

/// Piecewise-linear RGBA color ramp over ordered `(position, rgba)` stops.
#[derive(Debug, Clone, PartialEq)]
pub struct ColorRamp {
    stops: Vec<(f32, [f32; 4])>,
}

impl ColorRamp {
    /// Creates a new color ramp, sanitizing stops and sorting them by position.
    pub fn new(stops: Vec<(f32, [f32; 4])>) -> Self {
        let mut clean: Vec<(f32, [f32; 4])> = stops
            .into_iter()
            .map(|(pos, rgba)| (finite_or_zero(pos), sanitize_rgba(rgba)))
            .collect();
        clean.sort_by(|a, b| a.0.total_cmp(&b.0));
        Self { stops: clean }
    }

    /// Evaluates the ramp at `t`, clamping outside the stop range.
    pub fn eval(&self, t: f32) -> [f32; 4] {
        let Some(first) = self.stops.first() else {
            return [0.0, 0.0, 0.0, 1.0];
        };
        let Some(last) = self.stops.last() else {
            return [0.0, 0.0, 0.0, 1.0];
        };

        let t = if t.is_nan() || t == f32::NEG_INFINITY {
            first.0
        } else if t == f32::INFINITY {
            last.0
        } else {
            t
        };

        if t <= first.0 {
            return first.1;
        }
        if t >= last.0 {
            return last.1;
        }

        for pair in self.stops.windows(2) {
            let (p0, c0) = pair[0];
            let (p1, c1) = pair[1];
            if t <= p1 {
                let span = p1 - p0;
                if span <= 1e-12 {
                    return c0;
                }
                let raw = (t - p0) / span;
                let u = if raw.is_finite() { raw.clamp(0.0, 1.0) } else { 0.0 };
                return [
                    c0[0] + u * (c1[0] - c0[0]),
                    c0[1] + u * (c1[1] - c0[1]),
                    c0[2] + u * (c1[2] - c0[2]),
                    c0[3] + u * (c1[3] - c0[3]),
                ];
            }
        }

        last.1
    }
}

/// Converts a 2D heightfield (`width * height`) into unit tangent-space normals.
pub fn bump_to_normal(
    heights: &[f32],
    width: usize,
    height: usize,
    strength: f32,
) -> Vec<[f32; 3]> {
    let Some(total) = width.checked_mul(height) else {
        return Vec::new();
    };
    if width == 0 || height == 0 || heights.len() < total {
        return Vec::new();
    }

    let strength = finite_or_zero(strength);
    let sample = |x: usize, y: usize| -> f32 { finite_or_zero(heights[y * width + x]) };

    let mut normals = Vec::with_capacity(total);
    for y in 0..height {
        let ym = y.saturating_sub(1);
        let yp = if y + 1 < height { y + 1 } else { height - 1 };
        let dy_step = (yp - ym) as f32;

        for x in 0..width {
            let xm = x.saturating_sub(1);
            let xp = if x + 1 < width { x + 1 } else { width - 1 };
            let dx_step = (xp - xm) as f32;

            let dh_dx = if dx_step > 0.0 {
                (sample(xp, y) - sample(xm, y)) / dx_step
            } else {
                0.0
            };
            let dh_dy = if dy_step > 0.0 {
                (sample(x, yp) - sample(x, ym)) / dy_step
            } else {
                0.0
            };

            let nx = -dh_dx * strength;
            let ny = -dh_dy * strength;
            let nz = 1.0_f32;
            let len_sq = nx * nx + ny * ny + nz * nz;
            if !len_sq.is_finite() || len_sq == 0.0 {
                normals.push([0.0, 0.0, 1.0]);
            } else {
                let inv = 1.0 / len_sq.sqrt();
                let n = [nx * inv, ny * inv, nz * inv];
                if n[0].is_finite() && n[1].is_finite() && n[2].is_finite() {
                    normals.push(n);
                } else {
                    normals.push([0.0, 0.0, 1.0]);
                }
            }
        }
    }
    normals
}

#[cfg(test)]
mod tests {
    use super::{Brick, ColorRamp, brick, bump_to_normal, checker, triangle_wave};

    #[test]
    fn checker_alternates_along_all_axes() {
        assert_eq!(checker([0.2, 0.2, 0.2]), 0.0);
        assert_eq!(checker([1.2, 0.2, 0.2]), 1.0);
        assert_eq!(checker([0.2, 1.2, 0.2]), 1.0);
        assert_eq!(checker([0.2, 0.2, 1.2]), 1.0);
        assert_eq!(checker([1.2, 1.2, 0.2]), 0.0);
        assert_eq!(checker([-0.5, 0.2, 0.2]), 1.0);
    }

    #[test]
    fn triangle_wave_shape_and_period() {
        assert_eq!(triangle_wave(0.0), 0.0);
        assert!((triangle_wave(0.25) - 0.5).abs() < 1e-6);
        assert!((triangle_wave(0.5) - 1.0).abs() < 1e-6);
        assert!((triangle_wave(0.75) - 0.5).abs() < 1e-6);
        assert!((triangle_wave(1.5) - 1.0).abs() < 1e-6);
        assert!((triangle_wave(-0.5) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn brick_faces_mortar_and_row_offset() {
        let params = Brick {
            brick_w: 1.0,
            brick_h: 0.5,
            mortar: 0.1,
            row_offset: 0.5,
        };
        assert_eq!(brick([0.5, 0.25], &params), 1.0);
        assert_eq!(brick([0.01, 0.25], &params), 0.0);
        assert_eq!(brick([0.5, 0.01], &params), 0.0);
        // Odd row (y = 0.75 -> row 1) is shifted by +0.5 * 1.0:
        // x = 0.5 maps to shifted x = 1.0, which lands in the vertical mortar joint.
        assert_eq!(brick([0.5, 0.75], &params), 0.0);
        assert_eq!(brick([0.0, 0.75], &params), 1.0);
    }

    #[test]
    fn color_ramp_interpolation_and_clamping() {
        let ramp = ColorRamp::new(vec![
            (1.0, [1.0, 0.0, 0.0, 1.0]),
            (0.0, [0.0, 0.0, 1.0, 1.0]),
        ]);
        assert_eq!(ramp.eval(-0.5), [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(ramp.eval(2.0), [1.0, 0.0, 0.0, 1.0]);
        let mid = ramp.eval(0.25);
        assert!((mid[0] - 0.25).abs() < 1e-6);
        assert!((mid[2] - 0.75).abs() < 1e-6);
        assert!((mid[3] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn color_ramp_empty_and_duplicate_stops() {
        let empty = ColorRamp::new(Vec::new());
        assert_eq!(empty.eval(0.5), [0.0, 0.0, 0.0, 1.0]);

        let dup = ColorRamp::new(vec![
            (0.5, [0.2, 0.4, 0.6, 1.0]),
            (0.5, [0.8, 0.8, 0.8, 1.0]),
        ]);
        let c = dup.eval(0.5);
        assert!(c.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn bump_to_normal_flat_and_sloped() {
        let flat = [0.5_f32; 9];
        let normals = bump_to_normal(&flat, 3, 3, 2.0);
        assert_eq!(normals.len(), 9);
        for n in &normals {
            assert_eq!(*n, [0.0, 0.0, 1.0]);
        }

        let ramp_x = [0.0, 1.0, 2.0, 0.0, 1.0, 2.0];
        let sloped = bump_to_normal(&ramp_x, 3, 2, 1.0);
        assert_eq!(sloped.len(), 6);
        for n in &sloped {
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            assert!((len - 1.0).abs() < 1e-6);
            assert!(n[0] < 0.0);
            assert!(n[1].abs() < 1e-6);
            assert!(n[2] > 0.0);
        }

        assert!(bump_to_normal(&[1.0, 2.0], 2, 2, 1.0).is_empty());
        assert!(bump_to_normal(&[], 0, 0, 1.0).is_empty());
    }

    #[test]
    fn non_finite_inputs_no_panic() {
        let c = checker([f32::NAN, f32::INFINITY, f32::NEG_INFINITY]);
        assert!(c == 0.0 || c == 1.0);
        assert!(triangle_wave(f32::NAN).is_finite());
        assert!(triangle_wave(f32::INFINITY).is_finite());

        let bad_brick = Brick {
            brick_w: 0.0,
            brick_h: f32::NAN,
            mortar: f32::INFINITY,
            row_offset: f32::NEG_INFINITY,
        };
        assert_eq!(brick([f32::NAN, f32::INFINITY], &bad_brick), 0.0);

        let ramp = ColorRamp::new(vec![
            (f32::NAN, [f32::INFINITY, 0.0, 0.0, 1.0]),
            (1.0, [0.0, 1.0, 0.0, 1.0]),
        ]);
        assert!(ramp.eval(f32::NAN).iter().all(|v| v.is_finite()));
        assert!(ramp.eval(f32::INFINITY).iter().all(|v| v.is_finite()));

        let normals = bump_to_normal(&[f32::NAN, f32::INFINITY, 0.0, -1.0], 2, 2, f32::NAN);
        assert_eq!(normals.len(), 4);
        assert!(normals.iter().all(|n| n.iter().all(|v| v.is_finite())));
    }

    #[test]
    fn color_ramp_extreme_stops_finite() {
        let ramp = ColorRamp::new(vec![(-f32::MAX, [0.0; 4]), (f32::MAX, [1.0; 4])]);
        let c1 = ramp.eval(1e38);
        assert!(c1.iter().all(|v| v.is_finite()));
        let c2 = ramp.eval(0.0);
        assert!(c2.iter().all(|v| v.is_finite()));
    }
}
