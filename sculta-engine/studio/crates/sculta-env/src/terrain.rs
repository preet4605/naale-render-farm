//! Heightfield terrain: generation, sampling, hydraulic erosion and mesh output.
//!
//! Pure Rust, zero dependencies, deterministic. Z is up.

/// Tiny xorshift32 RNG, local to this module so the crate stays dependency-free.
struct Rng32 {
    state: u32,
}

impl Rng32 {
    fn new(seed: u32) -> Self {
        Self {
            state: if seed == 0 { 0x9E37_79B9 } else { seed },
        }
    }

    fn next_u32(&mut self) -> u32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.state = x;
        x
    }

    /// Uniform in `[0, 1)`.
    fn next_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }
}

/// A regular grid of heights, `w * h` samples spaced `cell` apart on the XY plane.
#[derive(Clone, Debug, PartialEq)]
pub struct Heightfield {
    pub w: usize,
    pub h: usize,
    pub cell: f32,
    pub z: Vec<f32>,
}

impl Heightfield {
    /// All-zero field. `w` and `h` are clamped to at least 2.
    pub fn new(w: usize, h: usize, cell: f32) -> Self {
        let w = w.max(2);
        let h = h.max(2);
        let cell = if cell.is_finite() {
            cell.clamp(1e-6, 1e6)
        } else {
            1.0
        };
        Self {
            w,
            h,
            cell,
            z: vec![0.0; w * h],
        }
    }

    /// Sample `f(x * cell, y * cell)` into a new field. Non-finite samples become 0.
    pub fn from_fn(w: usize, h: usize, cell: f32, f: impl Fn(f32, f32) -> f32) -> Self {
        let mut hf = Self::new(w, h, cell);
        for y in 0..hf.h {
            for x in 0..hf.w {
                let v = f(x as f32 * hf.cell, y as f32 * hf.cell);
                hf.z[y * hf.w + x] = if v.is_finite() { v } else { 0.0 };
            }
        }
        hf
    }

    /// Bilinear height at world position, clamped to the field edges.
    pub fn height_at(&self, x: f32, y: f32) -> f32 {
        if !x.is_finite() || !y.is_finite() {
            return 0.0;
        }
        let gx = (x / self.cell).clamp(0.0, (self.w - 1) as f32);
        let gy = (y / self.cell).clamp(0.0, (self.h - 1) as f32);
        let x0 = gx.floor();
        let y0 = gy.floor();
        let fx = gx - x0;
        let fy = gy - y0;
        let ix = (x0 as usize).min(self.w - 1);
        let iy = (y0 as usize).min(self.h - 1);
        let ix1 = (ix + 1).min(self.w - 1);
        let iy1 = (iy + 1).min(self.h - 1);
        let z00 = self.z[iy * self.w + ix];
        let z10 = self.z[iy * self.w + ix1];
        let z01 = self.z[iy1 * self.w + ix];
        let z11 = self.z[iy1 * self.w + ix1];
        let a = z00 + (z10 - z00) * fx;
        let b = z01 + (z11 - z01) * fx;
        a + (b - a) * fy
    }

    /// Unit surface normal from central differences.
    pub fn normal_at(&self, x: f32, y: f32) -> [f32; 3] {
        let c = self.cell;
        let dx = (self.height_at(x + c, y) - self.height_at(x - c, y)) / (2.0 * c);
        let dy = (self.height_at(x, y + c) - self.height_at(x, y - c)) / (2.0 * c);
        let inv = 1.0 / (dx * dx + dy * dy + 1.0).sqrt();
        [-dx * inv, -dy * inv, inv]
    }

    /// Slope angle in degrees above the horizontal (0 = flat, 90 = vertical).
    pub fn slope_deg(&self, x: f32, y: f32) -> f32 {
        let c = self.cell;
        let dx = (self.height_at(x + c, y) - self.height_at(x - c, y)) / (2.0 * c);
        let dy = (self.height_at(x, y + c) - self.height_at(x, y - c)) / (2.0 * c);
        dx.hypot(dy).atan().to_degrees().clamp(0.0, 90.0)
    }

    /// Add `amount` (may be negative) to the four cells around a grid position.
    fn add_at(&mut self, px: f32, py: f32, amount: f32) {
        if !amount.is_finite() || amount == 0.0 {
            return;
        }
        let x0 = px.floor();
        let y0 = py.floor();
        let fx = px - x0;
        let fy = py - y0;
        let ix = x0 as isize;
        let iy = y0 as isize;
        if ix < 0 || iy < 0 || ix + 1 >= self.w as isize || iy + 1 >= self.h as isize {
            return;
        }
        let (ix, iy) = (ix as usize, iy as usize);
        let weights = [
            (iy * self.w + ix, (1.0 - fx) * (1.0 - fy)),
            (iy * self.w + ix + 1, fx * (1.0 - fy)),
            ((iy + 1) * self.w + ix, (1.0 - fx) * fy),
            ((iy + 1) * self.w + ix + 1, fx * fy),
        ];
        for (idx, w) in weights {
            let v = self.z[idx] + amount * w;
            if v.is_finite() {
                self.z[idx] = v;
            }
        }
    }

    /// Deterministic particle-based hydraulic erosion.
    ///
    /// Droplets follow the downhill gradient with a little inertia, eroding where
    /// they are fast and steep and depositing where they slow down.
    pub fn erode(&mut self, seed: u32, droplets: u32, iterations_per_drop: u32) {
        if self.w < 2 || self.h < 2 || droplets == 0 {
            return;
        }
        const INERTIA: f32 = 0.05;
        const CAPACITY: f32 = 4.0;
        const ERODE_RATE: f32 = 0.3;
        const DEPOSIT_RATE: f32 = 0.3;
        const EVAPORATE: f32 = 0.01;

        let mut rng = Rng32::new(seed);
        let max_x = (self.w - 1) as f32;
        let max_y = (self.h - 1) as f32;
        let cell = self.cell;
        let steps = iterations_per_drop.max(1) as usize;

        for _ in 0..droplets {
            let mut px = rng.next_f32() * max_x;
            let mut py = rng.next_f32() * max_y;
            let mut dir = [0.0f32; 2];
            let mut speed = 1.0f32;
            let mut water = 1.0f32;
            let mut sediment = 0.0f32;

            for _ in 0..steps {
                if !(0.0..=max_x).contains(&px) || !(0.0..=max_y).contains(&py) {
                    break;
                }
                let old_x = px;
                let old_y = py;
                let h_old = self.height_at(old_x * cell, old_y * cell);

                let gx = self.height_at((old_x + 0.5) * cell, old_y * cell)
                    - self.height_at((old_x - 0.5) * cell, old_y * cell);
                let gy = self.height_at(old_x * cell, (old_y + 0.5) * cell)
                    - self.height_at(old_x * cell, (old_y - 0.5) * cell);

                dir[0] = dir[0] * INERTIA - gx * (1.0 - INERTIA);
                dir[1] = dir[1] * INERTIA - gy * (1.0 - INERTIA);
                let len = (dir[0] * dir[0] + dir[1] * dir[1]).sqrt();
                if !len.is_finite() {
                    break;
                }
                if len < 1e-6 {
                    let angle = rng.next_f32() * std::f32::consts::TAU;
                    dir = [angle.cos(), angle.sin()];
                } else {
                    dir[0] /= len;
                    dir[1] /= len;
                }

                px = old_x + dir[0];
                py = old_y + dir[1];
                if !(0.0..=max_x).contains(&px) || !(0.0..=max_y).contains(&py) {
                    break;
                }

                let h_new = self.height_at(px * cell, py * cell);
                let delta = h_new - h_old;
                if !delta.is_finite() {
                    break;
                }
                speed = (speed * speed - delta * 2.0).max(0.0).sqrt();
                let capacity = (-delta).max(0.01) * speed * water * CAPACITY;

                if sediment > capacity || delta > 0.0 {
                    let amount = if delta > 0.0 {
                        delta.min(sediment)
                    } else {
                        (sediment - capacity) * DEPOSIT_RATE
                    };
                    let amount = amount.max(0.0);
                    self.add_at(old_x, old_y, amount);
                    sediment -= amount;
                } else {
                    let amount = ((capacity - sediment) * ERODE_RATE)
                        .min(-delta)
                        .max(0.0);
                    self.add_at(old_x, old_y, -amount);
                    sediment += amount;
                }

                water *= 1.0 - EVAPORATE;
                if !water.is_finite() {
                    break;
                }
            }
        }
    }

    /// Triangle grid: `w * h` vertices, two CCW (seen from +Z) triangles per cell.
    pub fn to_mesh(&self) -> (Vec<[f32; 3]>, Vec<u32>) {
        let mut positions = Vec::with_capacity(self.w * self.h);
        for y in 0..self.h {
            for x in 0..self.w {
                positions.push([
                    x as f32 * self.cell,
                    y as f32 * self.cell,
                    self.z[y * self.w + x],
                ]);
            }
        }
        let mut indices = Vec::with_capacity(2 * (self.w - 1) * (self.h - 1) * 3);
        for y in 0..self.h - 1 {
            for x in 0..self.w - 1 {
                let v00 = (y * self.w + x) as u32;
                let v10 = v00 + 1;
                let v01 = v00 + self.w as u32;
                let v11 = v01 + 1;
                indices.extend_from_slice(&[v00, v10, v11, v00, v11, v01]);
            }
        }
        (positions, indices)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn bilinear_midpoint() {
        let mut hf = Heightfield::new(2, 2, 1.0);
        hf.z = vec![0.0, 1.0, 2.0, 3.0];
        let mid = hf.height_at(0.5, 0.5);
        assert!((mid - 1.5).abs() < 1e-5, "mid = {mid}");
        assert!((hf.height_at(0.0, 0.0) - 0.0).abs() < 1e-6);
        assert!((hf.height_at(5.0, 5.0) - 3.0).abs() < 1e-6);
    }

    #[test]
    fn flat_field_normal_and_slope() {
        let hf = Heightfield::new(4, 4, 1.0);
        let n = hf.normal_at(1.5, 1.5);
        assert!((n[0]).abs() < 1e-6);
        assert!((n[1]).abs() < 1e-6);
        assert!((n[2] - 1.0).abs() < 1e-6);
        assert!(hf.slope_deg(1.5, 1.5) < 1e-4);
    }

    #[test]
    fn ramp_slope_is_45_degrees() {
        let hf = Heightfield::from_fn(8, 8, 1.0, |x, _y| x);
        let slope = hf.slope_deg(3.0, 3.0);
        assert!((slope - 45.0).abs() < 1e-3, "slope = {slope}");
        let n = hf.normal_at(3.0, 3.0);
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        assert!((len - 1.0).abs() < 1e-5, "normal not unit: {len}");
        assert!(n[2] > 0.7);
    }

    #[test]
    fn erode_is_deterministic_and_finite() {
        let mut a = Heightfield::from_fn(24, 24, 1.0, |x, y| {
            let dx = x - 12.0;
            let dy = y - 12.0;
            10.0 * (-(dx * dx + dy * dy) / 8.0).exp()
        });
        let mut b = a.clone();
        a.erode(7, 4000, 64);
        b.erode(7, 4000, 64);
        assert_eq!(a.z, b.z, "erosion must be deterministic");
        assert!(a.z.iter().all(|v| v.is_finite()));
        let max_a = a.z.iter().copied().fold(f32::MIN, f32::max);
        let max_b = b.z.iter().copied().fold(f32::MIN, f32::max);
        assert!(max_a < 9.9, "spike should erode, max = {max_a}");
        assert!(max_a <= max_b);
    }

    #[test]
    fn mesh_counts() {
        let hf = Heightfield::new(5, 3, 2.0);
        let (pos, idx) = hf.to_mesh();
        assert_eq!(pos.len(), 5 * 3);
        assert_eq!(idx.len(), 2 * (5 - 1) * (3 - 1) * 3);
        assert_eq!(pos[1], [2.0, 0.0, 0.0]);
        assert_eq!(idx[0], 0);
        assert_eq!(idx[1], 1);
        assert_eq!(idx[2], 5 + 1);
    }

    #[test]
    fn height_at_non_finite_returns_zero() {
        let hf = Heightfield::new(2, 2, 1.0);
        assert_eq!(hf.height_at(f32::NAN, 0.0), 0.0);
        assert_eq!(hf.height_at(f32::INFINITY, 0.0), 0.0);
        assert_eq!(hf.height_at(0.0, f32::NAN), 0.0);
        assert_eq!(hf.height_at(0.0, f32::NEG_INFINITY), 0.0);

        let hf_nonzero = Heightfield::from_fn(2, 2, 1.0, |_, _| 42.0);
        assert_eq!(hf_nonzero.height_at(f32::INFINITY, 0.0), 0.0);
    }
}
