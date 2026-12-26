//! Deterministic scatter: Bridson Poisson-disk sampling and terrain-aware placement.
//!
//! Pure Rust, zero dependencies, deterministic. Z is up.

use crate::terrain::Heightfield;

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

/// One scattered instance on the terrain surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScatterPoint {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub yaw: f32,
    pub scale: f32,
}

/// Placement filters and RNG seed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScatterOpts {
    pub seed: u32,
    pub min_dist: f32,
    pub max_points: usize,
    pub min_slope_deg: f32,
    pub max_slope_deg: f32,
    pub min_height: f32,
    pub max_height: f32,
}

fn cell_index(p: [f32; 2], cell_size: f32, gw: usize, gh: usize) -> usize {
    let cx = ((p[0] / cell_size) as usize).min(gw - 1);
    let cy = ((p[1] / cell_size) as usize).min(gh - 1);
    cy * gw + cx
}

fn fits(
    samples: &[[f32; 2]],
    grid: &[usize],
    p: [f32; 2],
    min_dist: f32,
    cell_size: f32,
    gw: usize,
    gh: usize,
) -> bool {
    let cx = (p[0] / cell_size) as isize;
    let cy = (p[1] / cell_size) as isize;
    let r2 = min_dist * min_dist;
    for dy in -2..=2isize {
        for dx in -2..=2isize {
            let gx = cx + dx;
            let gy = cy + dy;
            if gx < 0 || gy < 0 || gx >= gw as isize || gy >= gh as isize {
                continue;
            }
            let idx = grid[gy as usize * gw + gx as usize];
            if idx == usize::MAX {
                continue;
            }
            let q = samples[idx];
            let ddx = q[0] - p[0];
            let ddy = q[1] - p[1];
            if ddx * ddx + ddy * ddy < r2 {
                return false;
            }
        }
    }
    true
}

/// Bridson Poisson-disk sampling on `[0, width] x [0, height]`.
///
/// Deterministic for a given seed. All pairwise distances are at least `min_dist`.
/// Returns an empty vector when `min_dist <= 0`, the domain is empty, or
/// `max_points == 0`.
pub fn poisson_disk_2d(
    seed: u32,
    width: f32,
    height: f32,
    min_dist: f32,
    max_points: usize,
) -> Vec<[f32; 2]> {
    if !min_dist.is_finite()
        || min_dist <= 0.0
        || !width.is_finite()
        || !height.is_finite()
        || width <= 0.0
        || height <= 0.0
        || max_points == 0
    {
        return Vec::new();
    }

    const K: u32 = 30;
    let cell_size = min_dist / std::f32::consts::SQRT_2;
    let gw = ((width / cell_size).ceil() as usize).saturating_add(1);
    let gh = ((height / cell_size).ceil() as usize).saturating_add(1);
    if gw.saturating_mul(gh) > 4_000_000 {
        return Vec::new();
    }
    let mut grid = vec![usize::MAX; gw * gh];
    let mut rng = Rng32::new(seed);
    let mut samples: Vec<[f32; 2]> = Vec::with_capacity(max_points);
    let mut active: Vec<usize> = Vec::new();

    let first = [rng.next_f32() * width, rng.next_f32() * height];
    samples.push(first);
    active.push(0);
    grid[cell_index(first, cell_size, gw, gh)] = 0;

    while !active.is_empty() && samples.len() < max_points {
        let ai = (rng.next_u32() as usize) % active.len();
        let p = samples[active[ai]];
        let mut accepted = false;
        for _ in 0..K {
            let angle = rng.next_f32() * std::f32::consts::TAU;
            let radius = min_dist * (1.0 + rng.next_f32());
            let c = [
                p[0] + angle.cos() * radius,
                p[1] + angle.sin() * radius,
            ];
            if !(0.0..=width).contains(&c[0]) || !(0.0..=height).contains(&c[1]) {
                continue;
            }
            if !fits(&samples, &grid, c, min_dist, cell_size, gw, gh) {
                continue;
            }
            let idx = samples.len();
            grid[cell_index(c, cell_size, gw, gh)] = idx;
            samples.push(c);
            active.push(idx);
            accepted = true;
            break;
        }
        if !accepted {
            active.swap_remove(ai);
        }
    }

    samples
}

/// Poisson-scatter points onto a heightfield, filtered by slope and height range.
///
/// Yaw is uniform in `[0, 2*pi)` and scale in `[0.8, 1.2)`, both from the seeded RNG.
pub fn scatter_on_terrain(h: &Heightfield, o: &ScatterOpts) -> Vec<ScatterPoint> {
    if o.max_points == 0 {
        return Vec::new();
    }
    let width = (h.w - 1) as f32 * h.cell;
    let height = (h.h - 1) as f32 * h.cell;
    let candidates = poisson_disk_2d(
        o.seed,
        width,
        height,
        o.min_dist,
        o.max_points.saturating_mul(4),
    );
    let mut rng = Rng32::new(o.seed ^ 0x5EED_1234);
    let mut out = Vec::new();
    for p in candidates {
        if out.len() >= o.max_points {
            break;
        }
        let slope = h.slope_deg(p[0], p[1]);
        let z = h.height_at(p[0], p[1]);
        if slope < o.min_slope_deg || slope > o.max_slope_deg {
            continue;
        }
        if z < o.min_height || z > o.max_height {
            continue;
        }
        out.push(ScatterPoint {
            pos: [p[0], p[1], z],
            normal: h.normal_at(p[0], p[1]),
            yaw: rng.next_f32() * std::f32::consts::TAU,
            scale: 0.8 + 0.4 * rng.next_f32(),
        });
    }
    out.truncate(o.max_points);
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn opts(seed: u32, max_points: usize) -> ScatterOpts {
        ScatterOpts {
            seed,
            min_dist: 0.75,
            max_points,
            min_slope_deg: 0.0,
            max_slope_deg: 90.0,
            min_height: -1e6,
            max_height: 1e6,
        }
    }

    #[test]
    fn poisson_min_distance_and_count() {
        let pts = poisson_disk_2d(42, 30.0, 30.0, 1.0, 500);
        assert_eq!(pts.len(), 500, "expected 500 points, got {}", pts.len());
        for i in 0..pts.len() {
            for j in i + 1..pts.len() {
                let dx = pts[i][0] - pts[j][0];
                let dy = pts[i][1] - pts[j][1];
                let d = (dx * dx + dy * dy).sqrt();
                assert!(d >= 0.999, "points {i} and {j} are {d} apart");
            }
        }
        assert!(pts
            .iter()
            .all(|p| (0.0..=30.0).contains(&p[0]) && (0.0..=30.0).contains(&p[1])));
    }

    #[test]
    fn poisson_is_deterministic() {
        let a = poisson_disk_2d(9, 12.0, 8.0, 0.5, 100);
        let b = poisson_disk_2d(9, 12.0, 8.0, 0.5, 100);
        assert_eq!(a, b);
        let c = poisson_disk_2d(10, 12.0, 8.0, 0.5, 100);
        assert_ne!(a, c);
    }

    #[test]
    fn poisson_respects_max_points_and_bad_input() {
        let pts = poisson_disk_2d(1, 10.0, 10.0, 0.1, 7);
        assert!(pts.len() <= 7);
        assert!(poisson_disk_2d(1, 10.0, 10.0, 0.0, 10).is_empty());
        assert!(poisson_disk_2d(1, 10.0, 10.0, -1.0, 10).is_empty());
        assert!(poisson_disk_2d(1, 10.0, 10.0, 0.5, 0).is_empty());
    }

    #[test]
    fn scatter_points_lie_on_surface() {
        let hf = Heightfield::from_fn(24, 24, 1.0, |x, y| {
            (x * 0.2).sin() + (y * 0.15).cos() * 0.5
        });
        let pts = scatter_on_terrain(&hf, &opts(3, 80));
        assert!(!pts.is_empty());
        assert!(pts.len() <= 80);
        for p in &pts {
            let surf = hf.height_at(p.pos[0], p.pos[1]);
            assert!((p.pos[2] - surf).abs() < 1e-4, "off surface by {}", p.pos[2] - surf);
            let len = (p.normal[0] * p.normal[0]
                + p.normal[1] * p.normal[1]
                + p.normal[2] * p.normal[2])
                .sqrt();
            assert!((len - 1.0).abs() < 1e-4);
            assert!((0.8..1.2).contains(&p.scale));
            assert!((0.0..std::f32::consts::TAU).contains(&p.yaw));
        }
    }

    #[test]
    fn scatter_slope_filter_excludes_steep_face() {
        // Flat, then a 63.4 degree ramp, then a high plateau.
        let hf = Heightfield::from_fn(25, 25, 1.0, |x, _y| ((x - 8.0) * 2.0).clamp(0.0, 16.0));
        let mut o = opts(11, 200);
        o.max_slope_deg = 20.0;
        o.min_height = -1.0;
        o.max_height = 5.0;
        let pts = scatter_on_terrain(&hf, &o);
        assert!(!pts.is_empty(), "flat area should have points");
        for p in &pts {
            let slope = hf.slope_deg(p.pos[0], p.pos[1]);
            assert!(slope <= 20.0 + 1e-3, "slope {slope} at x={}", p.pos[0]);
            assert!(p.pos[0] < 8.0, "point at x={} on steep face", p.pos[0]);
            assert!(p.pos[2].abs() < 1e-4);
        }
    }

    #[test]
    fn scatter_is_deterministic() {
        let hf = Heightfield::from_fn(16, 16, 1.0, |x, y| (x * 0.3).sin() * (y * 0.2).cos());
        let a = scatter_on_terrain(&hf, &opts(77, 50));
        let b = scatter_on_terrain(&hf, &opts(77, 50));
        assert_eq!(a, b);
    }

    #[test]
    fn poisson_huge_grid_returns_empty_quickly() {
        let start = std::time::Instant::now();
        let pts = poisson_disk_2d(1, 1e6, 1e6, 1e-3, 10);
        assert!(pts.is_empty());
        assert!(start.elapsed().as_secs_f32() < 1.0);
    }

    #[test]
    fn scatter_half_flat_half_steep_reaches_max_points() {
        let hf = Heightfield::from_fn(100, 100, 1.0, |x, _y| {
            if x < 50.0 {
                0.0
            } else {
                2.0 * (x - 50.0)
            }
        });
        let o = ScatterOpts {
            seed: 1,
            min_dist: 3.0,
            max_points: 50,
            min_slope_deg: 0.0,
            max_slope_deg: 20.0,
            min_height: -1e6,
            max_height: 1e6,
        };
        let pts = scatter_on_terrain(&hf, &o);
        assert_eq!(pts.len(), 50);
        for p in &pts {
            assert!(hf.slope_deg(p.pos[0], p.pos[1]) <= 20.0);
        }
    }
}
