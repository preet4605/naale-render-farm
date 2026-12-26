//! XZ contours for the neutral plaza gate, sampled once and reused across pieces.

use super::spec::Gate;
use std::f64::consts::PI;

/// Sample the half-ellipse left to right. Mirrored samples use the same angle,
/// so an asymmetric tessellation error cannot shift the opening off center.
pub(super) fn opening(g: &Gate) -> Vec<(f64, f64)> {
    let a = g.opening_width * 0.5;
    let n = g.segments;
    let mut arc = Vec::with_capacity(n + 1);
    arc.push((-a, g.spring));
    for i in 1..n {
        let from_edge = i.min(n - i);
        let theta = PI * (from_edge as f64) / (n as f64);
        let (sin, cos) = theta.sin_cos();
        let x = if i == n - i {
            0.0
        } else if i < n - i {
            -a * cos
        } else {
            a * cos
        };
        arc.push((x, g.spring + g.rise * sin));
    }
    arc.push((a, g.spring));
    arc
}

/// A CCW wall silhouette with an opening that reaches grade. The opening is
/// part of the outer contour, not a hole sharing an edge with a separate loop.
pub(super) fn wall(g: &Gate, arc: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let a = g.opening_width * 0.5;
    let x = g.wall_width * 0.5;
    let mut profile = Vec::with_capacity(arc.len() + 6);
    profile.push((-x, 0.0));
    if g.spring > 0.0 {
        profile.push((-a, 0.0));
    }
    profile.extend_from_slice(arc);
    if g.spring > 0.0 {
        profile.push((a, 0.0));
    }
    profile.extend_from_slice(&[(x, 0.0), (x, g.wall_height), (-x, g.wall_height)]);
    profile
}

/// A CCW ribbon with the same inner edge as the opening. The outer samples
/// increase both ellipse radii; they are not a constant normal-distance offset.
pub(super) fn arch_trim(g: &Gate, arc: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let a = g.opening_width * 0.5;
    let mut profile = Vec::with_capacity(2 * arc.len());
    profile.extend_from_slice(arc);
    profile.extend(arc.iter().rev().map(|&(x, z)| {
        let dx = x / a * g.trim_width;
        let dz = (z - g.spring) / g.rise * g.trim_width;
        (x + dx, z + dz)
    }));
    profile
}

#[cfg(test)]
mod tests {
    use super::{arch_trim, opening, wall, Gate, PI};

    fn gate(width: f64, rise: f64, spring: f64, segments: usize) -> Gate {
        Gate {
            wall_width: 8.0,
            wall_height: 5.0,
            depth: 0.8,
            opening_width: width,
            spring,
            rise,
            trim_width: 0.22,
            segments,
        }
    }

    fn signed_area(poly: &[(f64, f64)]) -> f64 {
        0.5 * (0..poly.len())
            .map(|i| {
                let (ax, az) = poly[i];
                let (bx, bz) = poly[(i + 1) % poly.len()];
                ax * bz - az * bx
            })
            .sum::<f64>()
    }

    fn cross(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> f64 {
        (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
    }

    fn check_simple_ccw(poly: &[(f64, f64)], expected_area: f64) {
        let n = poly.len();
        let area = signed_area(poly);
        assert!(area > 0.0 && (area - expected_area).abs() < 1.0e-11);
        for i in 0..n {
            let a = poly[i];
            let b = poly[(i + 1) % n];
            assert!(a.0.is_finite() && a.1.is_finite());
            assert!(cross(a, b, poly[(i + 2) % n]).abs() > 1.0e-12);
            for j in (i + 1)..n {
                let c = poly[j];
                assert_ne!(a, c);
                if j == i + 1 || (i == 0 && j == n - 1) {
                    continue;
                }
                let d = poly[(j + 1) % n];
                let crosses = cross(a, b, c) * cross(a, b, d) < 0.0
                    && cross(c, d, a) * cross(c, d, b) < 0.0;
                assert!(!crosses, "profile edges {i} and {j} cross");
            }
        }
    }

    fn height_at(arc: &[(f64, f64)], x: f64) -> f64 {
        for pair in arc.windows(2) {
            let [(x0, z0), (x1, z1)] = [pair[0], pair[1]];
            if x0 <= x && x <= x1 {
                let t = (x - x0) / (x1 - x0);
                return z0 + t * (z1 - z0);
            }
        }
        panic!("x={x} is outside the contour");
    }

    #[test]
    fn opening_matches_exact_shoulders_and_is_symmetric() {
        for n in [9, 12, 31, 64] {
            let g = gate(2.4, 0.9, 1.8, n);
            let arc = opening(&g);
            let a = 0.5 * g.opening_width;
            assert_eq!(arc.len(), n + 1);
            assert_eq!(arc[0], (-a, g.spring));
            assert_eq!(arc[n], (a, g.spring));
            assert!(arc.windows(2).all(|p| p[0].0 < p[1].0));
            for ((x, z), (mirror_x, mirror_z)) in arc.iter().zip(arc.iter().rev()) {
                assert_eq!(*x, -*mirror_x);
                assert_eq!(*z, *mirror_z);
            }
            if n % 2 == 0 {
                assert_eq!(arc[n / 2], (0.0, g.spring + g.rise));
            }
        }
    }

    #[test]
    fn wall_and_trim_keep_the_clearance_for_wide_and_tall_ellipses() {
        for g in [gate(4.0, 0.65, 1.5, 31), gate(1.7, 2.3, 0.0, 32)] {
            let arc = opening(&g);
            let wall = wall(&g, &arc);
            let trim = arch_trim(&g, &arc);
            let a = 0.5 * g.opening_width;
            let b = g.rise;
            let t = g.trim_width;
            let n = g.segments as f64;
            let area_factor = 0.5 * n * (PI / n).sin();
            check_simple_ccw(
                &wall,
                g.wall_width * g.wall_height - g.opening_width * g.spring - area_factor * a * b,
            );
            check_simple_ccw(&trim, area_factor * ((a + t) * (b + t) - a * b));
            assert_eq!(&trim[..arc.len()], arc.as_slice());
            let outer: Vec<_> = trim[arc.len()..].iter().rev().copied().collect();
            assert_eq!(outer[0], (-a - t, g.spring));
            assert_eq!(outer[g.segments], (a + t, g.spring));
            for i in 0..=100 {
                let x = a * (2.0 * f64::from(i) / 100.0 - 1.0);
                assert!(height_at(&outer, x) > height_at(&arc, x));
            }
        }
    }
}
