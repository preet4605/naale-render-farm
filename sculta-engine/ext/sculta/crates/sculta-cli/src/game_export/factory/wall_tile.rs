//! Two authored static masonry families. The cuts are in the high vertices;
//! the render LODs and the collision compound preserve the mating planes.

use super::super::{Chart, Stone};
use super::{grid, CornerWall, Hull, Model, Port, Tile};
use std::f64::consts::{PI, TAU};

type V3 = [f64; 3];

#[derive(Clone, Copy)]
struct BoxBounds {
    lo: V3,
    hi: V3,
}

#[derive(Clone, Copy)]
enum Face {
    PosZ,
    NegZ,
    NegX,
    PosX,
    NegY,
    PosY,
}

const FACES: [Face; 6] = [
    Face::PosZ,
    Face::NegZ,
    Face::NegX,
    Face::PosX,
    Face::NegY,
    Face::PosY,
];

impl Face {
    fn coordinates(self, s: f64, t: f64, n: usize) -> V3 {
        // ds × dt points outward. Reverse the grid index rather than doing
        // 1-q: that gives bit-identical samples on both sides of each weld.
        let intervals = n as f64;
        let reverse = |q: f64| (intervals - (q * intervals).round()) / intervals;
        match self {
            Self::PosZ => [s, t, 1.0],
            Self::NegZ => [reverse(s), t, 0.0],
            Self::NegX => [0.0, t, s],
            Self::PosX => [1.0, t, reverse(s)],
            Self::NegY => [s, 0.0, t],
            Self::PosY => [s, 1.0, reverse(t)],
        }
    }

    fn axis_and_sign(self) -> (usize, f64) {
        match self {
            Self::PosZ => (2, 1.0),
            Self::NegZ => (2, -1.0),
            Self::NegX => (0, -1.0),
            Self::PosX => (0, 1.0),
            Self::NegY => (1, -1.0),
            Self::PosY => (1, 1.0),
        }
    }
}

impl BoxBounds {
    fn point(self, uvw: V3) -> V3 {
        std::array::from_fn(|a| match uvw[a] {
            0.0 => self.lo[a],
            1.0 => self.hi[a],
            q => self.lo[a] + q * (self.hi[a] - self.lo[a]),
        })
    }

    fn hull(self, id: &str) -> Hull {
        let [x0, y0, z0] = self.lo;
        let [x1, y1, z1] = self.hi;
        Hull {
            id: id.into(),
            // A cyclic XZ footprint at y0, then the four paired tops.
            points: [
                [x0, y0, z0],
                [x1, y0, z0],
                [x1, y0, z1],
                [x0, y0, z1],
                [x0, y1, z0],
                [x1, y1, z0],
                [x1, y1, z1],
                [x0, y1, z1],
            ],
        }
    }

    fn stone(
        self,
        id: String,
        color_srgb: [f32; 3],
        n: usize,
        incision: impl Fn(Face, f64, f64, V3) -> f64,
    ) -> Result<Stone, String> {
        let charts = FACES
            .into_iter()
            .enumerate()
            .map(|(index, face)| {
                grid(n, |s, t| {
                    let mut p = self.point(face.coordinates(s, t, n));
                    let depth = incision(face, s, t, p);
                    if depth > 0.0 {
                        let (axis, sign) = face.axis_and_sign();
                        p[axis] -= sign * depth;
                    }
                    p
                })
                .map_err(|err| format!("{id} chart {index}: {err}"))
            })
            .collect::<Result<Vec<Chart>, _>>()?;
        Ok(Stone {
            id,
            color_srgb,
            charts,
        })
    }
}

fn validate(n: usize, metres: &[f64], relief_m: f64) -> Result<(), String> {
    if !(1..=32).contains(&n)
        || metres.iter().any(|&v| !(0.0 < v && v < 12.0))
        || !relief_m.is_finite()
        || relief_m < 0.0
    {
        return Err("invalid masonry dimension, relief, or chart resolution".into());
    }
    Ok(())
}

fn port(id: &str, origin: V3, normal: V3, width_m: f64) -> Port {
    Port {
        id: id.into(),
        origin,
        normal,
        width_m,
    }
}

fn smooth(lo: f64, hi: f64, x: f64) -> f64 {
    let q = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    q * q * (3.0 - 2.0 * q)
}

fn gaussian(x: f64) -> f64 {
    (-x * x).exp()
}

fn stroke(p: [f64; 2], a: [f64; 2], b: [f64; 2], bend: f64, width: f64) -> f64 {
    let [x, y] = [p[0] - a[0], p[1] - a[1]];
    let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
    let len2 = dx * dx + dy * dy;
    let q = (x * dx + y * dy) / len2;
    let d = (dx * y - dy * x) / len2.sqrt() - bend * (PI * q.clamp(0.0, 1.0)).sin();
    // One flank is steeper than the other. This is an actual channel profile,
    // not making a dark line in the material to fake the cut.
    let half = width * if d < 0.0 { 0.82 } else { 1.18 };
    (1.0 - (d / half).powi(2)).max(0.0).powi(2)
        * smooth(-0.05, 0.17, q)
        * (1.0 - smooth(0.79, 1.06, q))
}

fn tile_cut(x: f64, z: f64) -> f64 {
    // The support/normal collar starts with a 1/8-width, exactly flat plateau.
    // At source n=24 the first three intervals have no displacement; each
    // boundary vertex and its adjacent high faces have a pure +Y normal.
    let rim = x.min(1.0 - x).min(z).min(1.0 - z);
    let fade = smooth(0.125, 0.238, rim);
    if fade == 0.0 {
        return 0.0;
    }
    let p = [x, z];
    // Cool limestone with a worn, asymmetric three-vein tide mark.
    let vein = stroke(p, [0.25, 0.25], [0.74, 0.73], 0.024, 0.092);
    let branch_a = 0.78 * stroke(p, [0.39, 0.39], [0.28, 0.72], 0.019, 0.073);
    let branch_b = 0.64 * stroke(p, [0.56, 0.55], [0.79, 0.36], -0.019, 0.076);
    let branch_c = 0.68 * stroke(p, [0.61, 0.60], [0.46, 0.78], -0.008, 0.069);
    let channels = 1.0 - (1.0 - vein) * (1.0 - branch_a) * (1.0 - branch_b) * (1.0 - branch_c);
    let wear = gaussian((x - 0.62) / 0.27) * gaussian((z - 0.48) / 0.26);
    let grain = (0.5 + 0.5 * (TAU * (5.2 * x - 2.2 * z + x * z)).sin()).powi(2);
    fade * (0.79 * channels + 0.15 * wear + 0.06 * wear * grain)
}

pub(super) fn tile(r: &Tile, n: usize, sculpt: bool) -> Result<Model, String> {
    let d = r.size_m;
    validate(n, &[d, r.thickness_m], r.relief_m)?;
    let bounds = BoxBounds {
        lo: [0.0, -r.thickness_m, 0.0],
        hi: [d, 0.0, d],
    };
    let depth = r.relief_m.min(r.thickness_m * 0.20);
    let stone = bounds.stone(
        "tide-mark-paver".into(),
        [0.55, 0.59, 0.62],
        n,
        |face, s, t, _| {
            if sculpt && matches!(face, Face::PosY) {
                depth * tile_cut(s, 1.0 - t)
            } else {
                0.0
            }
        },
    )?;
    let half = d * 0.5;
    Ok(Model {
        stones: vec![stone],
        hulls: vec![bounds.hull("paver-slab")],
        ports: vec![
            port("edge-x-neg", [0.0, 0.0, half], [-1.0, 0.0, 0.0], d),
            port("edge-x-pos", [d, 0.0, half], [1.0, 0.0, 0.0], d),
            port("edge-z-neg", [half, 0.0, 0.0], [0.0, 0.0, -1.0], d),
            port("edge-z-pos", [half, 0.0, d], [0.0, 0.0, 1.0], d),
        ],
    })
}

#[derive(Clone, Copy)]
enum Run {
    X,
    Z,
}

impl Run {
    fn length_coordinate(self, face: Face, s: f64) -> Option<f64> {
        match (self, face) {
            (Self::X, Face::PosZ) | (Self::Z, Face::NegX) => Some(s),
            (Self::X, Face::NegZ) | (Self::Z, Face::PosX) => Some(1.0 - s),
            // End, footprint, and course bed faces are deliberately untouched.
            _ => None,
        }
    }
}

fn wall_cut(s: f64, y: f64, course: usize, run: Run) -> f64 {
    let margin = smooth(0.043, 0.127, s.min(1.0 - s)) * smooth(0.042, 0.123, y.min(1.0 - y));
    if margin == 0.0 {
        return 0.0;
    }
    let phase = 0.1 + 0.19 * course as f64 + if matches!(run, Run::Z) { 0.25 } else { 0.0 };
    // Staggered cut lines pick out the quoin and its return. Tool marks and
    // the shallow bed-rake follow the course, not a repeating noise map.
    let q = if course % 2 == 0 { 0.176 } else { 0.253 }
        + if matches!(run, Run::Z) { -0.029 } else { 0.0 };
    let quoin = stroke([s, y], [q - 0.017, 0.08], [q + 0.009, 0.92], 0.014, 0.056);
    let skive = stroke(
        [s, y],
        [0.32 + 0.033 * (course % 2) as f64, 0.29],
        [0.78, 0.61],
        -0.070,
        0.084,
    );
    let lower_bed = gaussian((y - 0.138 - 0.023 * (TAU * (s + phase)).sin()) / 0.066);
    let upper_bed = gaussian((y - 0.86 - 0.020 * (TAU * (0.71 * s + phase)).cos()) / 0.063);
    let striae = gaussian((y - 0.62 + 0.093 * (s - 0.5)) / 0.25)
        * gaussian((s - 0.64) / 0.27)
        * (0.5 + 0.5 * (TAU * (8.5 * s - 1.2 * y + phase)).sin()).powi(2);
    margin * (0.43 * quoin + 0.17 * skive + 0.15 * lower_bed + 0.15 * upper_bed + 0.10 * striae)
}

pub(super) fn wall(r: &CornerWall, n: usize, sculpt: bool) -> Result<Model, String> {
    let t = r.thickness_m;
    validate(n, &[r.run_x_m, r.run_z_m, t, r.height_m], r.relief_m)?;
    if r.run_x_m <= t || r.run_z_m <= t {
        return Err("both wall runs must extend past the joined corner".into());
    }
    let x = BoxBounds {
        lo: [0.0, 0.0, 0.0],
        hi: [r.run_x_m, r.height_m, t],
    };
    let z = BoxBounds {
        lo: [0.0, 0.0, t],
        hi: [t, r.height_m, r.run_z_m],
    };
    // Protect the whole butt interface, not just chart samples inside it.
    // A triangle can straddle x=thickness, so keep one more interval flat
    // before carving on the exposed part of the X leg's +Z face.
    let join_plateau_end = t + r.run_x_m / n as f64;
    let join_ramp_end = join_plateau_end + 0.074 * (r.run_x_m - t);
    let beds = [0.0, 0.237, 0.496, 0.754, 1.0].map(|y| y * r.height_m);
    let palette = [
        [0.39, 0.43, 0.47],
        [0.49, 0.50, 0.49],
        [0.42, 0.47, 0.50],
        [0.55, 0.55, 0.51],
    ];
    let mut stones = Vec::with_capacity(palette.len() * 2);
    for (course, (ys, color)) in beds.windows(2).zip(palette).enumerate() {
        let depth = r.relief_m.min(t * 0.20).min((ys[1] - ys[0]) * 0.18);
        for (run, name, mut bounds) in [(Run::X, "x", x), (Run::Z, "z", z)] {
            bounds.lo[1] = ys[0];
            bounds.hi[1] = ys[1];
            stones.push(bounds.stone(
                format!("run-{name}-course-{:02}", course + 1),
                color,
                n,
                |face, s, y, p| match run.length_coordinate(face, s) {
                    Some(along) if sculpt => {
                        // Keep the complete load-bearing butt interface
                        // [0, thickness] × [0, height] at z=thickness flat.
                        let join = if matches!((run, face), (Run::X, Face::PosZ)) {
                            smooth(join_plateau_end, join_ramp_end, p[0])
                        } else {
                            1.0
                        };
                        depth * join * wall_cut(along, y, course, run)
                    }
                    _ => 0.0,
                },
            )?);
        }
    }
    Ok(Model {
        stones,
        hulls: vec![x.hull("run-x"), z.hull("run-z")],
        ports: vec![
            port("end-x", [r.run_x_m, 0.0, t * 0.5], [1.0, 0.0, 0.0], t),
            port("end-z", [t * 0.5, 0.0, r.run_z_m], [0.0, 0.0, 1.0], t),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_export::{bake, native};
    use std::collections::BTreeMap;

    fn assert_exact_edges(stones: &[Stone], n: usize) {
        for s in stones {
            let mut points = BTreeMap::new();
            for c in &s.charts {
                assert_eq!(c.n, n);
                for j in 0..=n {
                    for i in 0..=n {
                        if i == 0 || j == 0 || i == n || j == n {
                            let key = c.positions[j * (n + 1) + i].map(f64::to_bits);
                            *points.entry(key).or_insert(0) += 1;
                        }
                    }
                }
            }
            assert_eq!(points.len(), 8 + 12 * (n - 1), "{}", s.id);
            assert_eq!(points.values().filter(|&&v| v == 3).count(), 8, "{}", s.id);
            assert!(points.values().all(|&v| v == 2 || v == 3), "{}", s.id);
        }
    }

    fn z_on_triangle(c: &Chart, u: f64, v: f64) -> f64 {
        let n = c.n as f64;
        let i = (u * n).floor().min(n - 1.0) as usize;
        let j = (v * n).floor().min(n - 1.0) as usize;
        let (f, g) = (u * n - i as f64, v * n - j as f64);
        let a = j * (c.n + 1) + i;
        let d = a + c.n + 1;
        let [z00, z10, z01, z11] = [a, a + 1, d, d + 1].map(|k| c.positions[k][2]);
        if f >= g {
            z00 + f * (z10 - z00) + g * (z11 - z10)
        } else {
            z00 + g * (z01 - z00) + f * (z11 - z01)
        }
    }

    fn paver() -> Tile {
        Tile {
            size_m: 1.0,
            thickness_m: 0.12,
            relief_m: 0.009,
        }
    }

    fn basalt() -> CornerWall {
        CornerWall {
            run_x_m: 2.0,
            run_z_m: 2.0,
            thickness_m: 0.22,
            height_m: 1.35,
            relief_m: 0.009,
        }
    }

    #[test]
    fn paver_keeps_true_plane_and_normals_across_rotated_edges() {
        let r = paver();
        for (n, sculpt) in [(24, true), (4, false), (2, false), (1, false)] {
            let m = tile(&r, n, sculpt).unwrap();
            assert_exact_edges(&m.stones, n);
            assert_eq!(m.hulls.len(), 1);
            assert_eq!(m.ports.len(), 4);
            let top = &m.stones[0].charts[5];
            for j in 0..=n {
                for i in 0..=n {
                    let k = j * (n + 1) + i;
                    let rim = i.min(n - i).min(j.min(n - j));
                    let p = top.positions[k];
                    let q = top.normals[k];
                    // +90° Y rotation leaves the normal +Y. These boundary
                    // points can be placed against any other side of a copy.
                    if !sculpt || rim <= 3 {
                        assert_eq!(p[1], 0.0);
                    }
                    if !sculpt || rim <= 1 {
                        assert!(q[0].abs() < 1e-13 && (q[1] - 1.0).abs() < 1e-13);
                        assert!(q[2].abs() < 1e-13);
                    }
                    assert!(p[1] >= -r.relief_m);
                }
            }
            if sculpt {
                assert!(top.positions.iter().any(|p| p[1] < -0.005));
            }
        }
    }

    #[test]
    fn orthogonal_wall_support_and_mating_end_planes_are_uncut() {
        let r = basalt();
        for (n, sculpt) in [(24, true), (4, false), (2, false), (1, false)] {
            let m = wall(&r, n, sculpt).unwrap();
            assert_exact_edges(&m.stones, n);
            let t = r.thickness_m;
            assert_eq!(m.hulls.len(), 2);
            assert_eq!(m.ports[0].origin, [r.run_x_m, 0.0, t * 0.5]);
            assert_eq!(m.ports[1].origin, [t * 0.5, 0.0, r.run_z_m]);
            assert_eq!(m.hulls[0].points[7][2], t);
            assert_eq!(m.hulls[1].points[0][2], t);
            assert_eq!(m.hulls[1].points[2][0], t);
            assert_eq!(m.stones.len(), 8);
            for courses in m.stones.chunks_exact(2) {
                let [x, z] = [&courses[0], &courses[1]];
                assert_eq!(x.color_srgb, z.color_srgb);
                assert!(x.charts[3].positions.iter().all(|p| p[0] == r.run_x_m));
                assert!(z.charts[0].positions.iter().all(|p| p[2] == r.run_z_m));
                assert!(z.charts[1].positions.iter().all(|p| p[2] == t));
                assert!(x.charts[0].positions.iter().all(|p| p[0] > t || p[2] == t));
                // The line x=thickness crosses triangle diagonals between
                // samples. Check each piecewise-linear interval's breakpoints.
                let seam = t / r.run_x_m;
                for u in [seam * 0.5, seam] {
                    let f = (u * n as f64).fract();
                    for j in 0..n {
                        for row_fraction in [0.0, f, 1.0] {
                            let v = (j as f64 + row_fraction) / n as f64;
                            assert_eq!(z_on_triangle(&x.charts[0], u, v), t);
                        }
                    }
                }
                if sculpt {
                    assert!(x.charts[1].positions.iter().any(|p| p[2] > 0.002));
                    assert!(z.charts[2].positions.iter().any(|p| p[0] > 0.002));
                }
            }
            assert_ne!(m.stones[0].color_srgb, m.stones[2].color_srgb);
        }
    }

    #[test]
    fn high_only_geometry_drives_baseline_bake_and_native_weld() {
        let r = paver();
        let no_relief = Tile { relief_m: 0.0, ..r };
        let high = tile(&r, 24, true).unwrap();
        let flat_high = tile(&no_relief, 24, true).unwrap();
        let low = tile(&r, 4, false).unwrap();
        let baked = bake::bake(&high.stones, &low.stones, 128).unwrap();
        let neutral = bake::bake(&flat_high.stones, &low.stones, 128).unwrap();
        assert!(baked.nonflat_texels > 24);
        assert_eq!(neutral.nonflat_texels, 0);
        assert_ne!(baked.png, neutral.png);
        native::glb(&high.stones, &baked.rects, None).unwrap();
        native::glb(&low.stones, &baked.rects, Some(&baked.png)).unwrap();

        let r = basalt();
        let high = wall(&r, 24, true).unwrap();
        let low = wall(&r, 4, false).unwrap();
        let baked = bake::bake(&high.stones, &low.stones, 256).unwrap();
        assert!(baked.nonflat_texels > 60);
        native::glb(&high.stones, &baked.rects, None).unwrap();
        native::glb(&low.stones, &baked.rects, Some(&baked.png)).unwrap();
    }
}
