//! Parametric, six-chart stone cells, in metres. No geology is painted onto the
//! asset: edge dressing and the high-only dressed faces are mesh positions.
//! The shared chart parameterization is retained by every distance mesh.

use super::{Chart, Recipe, Stone};
use std::f64::consts::{PI, TAU};

type V3 = [f64; 3];

#[derive(Clone, Copy)]
struct Cell {
    // Lengths in the local (u,v,w) metric, even when the wedge has angled sides.
    size: V3,
    frame: Frame,
    keep_floor: bool,
}

#[derive(Clone, Copy)]
enum Frame {
    Pier {
        min_x: f64,
        min_y: f64,
    },
    Wedge {
        inner: f64,
        spring: f64,
        mid: f64,
        half: f64,
    },
}

#[derive(Clone, Copy)]
enum Side {
    Front,
    Back,
    LowU,
    HighU,
    LowV,
    HighV,
}

const SIDES: [Side; 6] = [
    Side::Front,
    Side::Back,
    Side::LowU,
    Side::HighU,
    Side::LowV,
    Side::HighV,
];

impl Side {
    fn cube_indices(self, i: usize, j: usize, n: usize) -> [usize; 3] {
        // Reverse indices, not floating coordinates. Welded chart boundaries
        // go through the exact same local-position arithmetic.
        match self {
            Self::Front => [i, j, n],
            Self::Back => [n - i, j, 0],
            Self::LowU => [0, j, i],
            Self::HighU => [n, j, n - i],
            Self::LowV => [i, 0, j],
            Self::HighV => [i, n, n - j],
        }
    }
}

impl Cell {
    fn position(self, xyz: V3) -> V3 {
        let z = xyz[2] - self.size[2] * 0.5;
        match self.frame {
            Frame::Pier { min_x, min_y } => [min_x + xyz[0], min_y + xyz[1], z],
            Frame::Wedge {
                inner,
                spring,
                mid,
                half,
            } => {
                // Intrados is a plane tangent to the intended circular
                // opening, not its chord. Even a one-cell LOD cannot intrude
                // into the nominal aperture when projected across the wedge.
                let radial = inner + xyz[0];
                let tangent = (2.0 * xyz[1] / self.size[1] - 1.0) * radial * half.tan();
                let (sm, cm) = mid.sin_cos();
                [
                    radial * cm - tangent * sm,
                    spring + radial * sm + tangent * cm,
                    z,
                ]
            }
        }
    }

    fn outward(self, side: Side) -> V3 {
        match side {
            Side::Front => [0.0, 0.0, 1.0],
            Side::Back => [0.0, 0.0, -1.0],
            _ => match self.frame {
                Frame::Pier { .. } => match side {
                    Side::LowU => [-1.0, 0.0, 0.0],
                    Side::HighU => [1.0, 0.0, 0.0],
                    Side::LowV => [0.0, -1.0, 0.0],
                    Side::HighV => [0.0, 1.0, 0.0],
                    _ => unreachable!(),
                },
                Frame::Wedge { mid, half, .. } => match side {
                    Side::LowU => [-mid.cos(), -mid.sin(), 0.0],
                    Side::HighU => [mid.cos(), mid.sin(), 0.0],
                    Side::LowV => [(mid - half).sin(), -(mid - half).cos(), 0.0],
                    Side::HighV => [-(mid + half).sin(), (mid + half).cos(), 0.0],
                    _ => unreachable!(),
                },
            },
        }
    }

    fn rounded(self, uvw: V3, worn: f64, key: u32) -> V3 {
        // Parameter samples are crowded just enough near the edges of each
        // face to resolve a genuine rounded chamfer in the sculpt. Same curve
        // at every n: chessboard-free, repeatable low/high correspondence.
        let p: V3 = std::array::from_fn(|a| packed(uvw[a]) * self.size[a]);
        let phase = unit(key, 11);
        let radius = ((0.011 + 0.47 * worn)
            * (0.91
                + 0.18 * unit(key, 12)
                + 0.15 * (TAU * (0.7 * uvw[0] - 0.51 * uvw[1] + 0.42 * uvw[2] + phase)).sin()
                + 0.08 * (TAU * (1.46 * uvw[0] + 0.21 * uvw[1] + uvw[2] + phase)).cos()))
        .min(0.115 * self.size.into_iter().fold(f64::INFINITY, f64::min));
        let center: V3 = std::array::from_fn(|a| {
            let lo = if self.keep_floor && a == 1 {
                0.0
            } else {
                radius
            };
            p[a].clamp(lo, self.size[a] - radius)
        });
        let d = sub(p, center);
        let len = dot(d, d).sqrt();
        // On the foundation we spare the footing plane (y=0); it remains
        // exactly level all the way to the visible rim. When d is shorter
        // than radius there is no surface projection to do on this plane.
        if len <= radius * (1.0 + 1e-12) {
            p
        } else {
            std::array::from_fn(|a| (center[a] + d[a] * radius / len).clamp(0.0, self.size[a]))
        }
    }
}

pub(super) fn build(r: &Recipe, n: usize, sculpt: bool) -> Result<Vec<Stone>, String> {
    // Check the local numeric domain too; in particular don't allow invalid
    // dimensions to reach clamps or a huge n to allocate chart meshes.
    let dims = [r.clear_width_m, r.spring_y_m, r.ring_m, r.depth_m];
    if n == 0
        || n > 64
        || !(3..=25).contains(&r.voussoirs)
        || !(1..=24).contains(&r.courses)
        || dims.into_iter().any(|x| !(x.is_finite() && x > 0.0))
        || [r.joint_m, r.worn_m, r.chisel_m]
            .into_iter()
            .any(|x| !(x.is_finite() && x >= 0.0))
    {
        return Err("invalid dimension or resolution for a stone chart".into());
    }
    let inner = r.clear_width_m * 0.5;
    let rise = r.spring_y_m / f64::from(r.courses);
    let step = PI / f64::from(r.voussoirs);
    let half_gap = (r.joint_m / (2.0 * inner)).asin();
    let half = step * 0.5 - half_gap;
    // Use the same outer plane as the compound collider: its endpoints reach
    // the nominal outer radius before angular joints and bevels are inset.
    let outer_plane = (inner + r.ring_m) * (step * 0.5).cos();
    let wedge_thickness = outer_plane - inner;
    if rise <= r.joint_m
        || !half.is_finite()
        || half <= 0.0
        || !(wedge_thickness.is_finite() && wedge_thickness > 0.0)
    {
        return Err("joints or annular planes consume a stone cell".into());
    }

    let mut stones = Vec::with_capacity((r.courses * 2 + r.voussoirs) as usize);
    for (is_left, side_name) in [(true, "left"), (false, "right")] {
        let min_x = if is_left { -inner - r.ring_m } else { inner };
        for course in 0..r.courses {
            let keep_floor = course == 0;
            let min_y = f64::from(course) * rise + if keep_floor { 0.0 } else { r.joint_m * 0.5 };
            let max_y = f64::from(course + 1) * rise - r.joint_m * 0.5;
            stones.push(stone(
                r,
                n,
                sculpt,
                Cell {
                    size: [r.ring_m, max_y - min_y, r.depth_m],
                    frame: Frame::Pier { min_x, min_y },
                    keep_floor,
                },
                format!("pier_{side_name}_{:02}", course + 1),
                r.seed
                    ^ if is_left { 0x1403_bf51 } else { 0x7738_43d5 }
                    ^ course.wrapping_mul(0xf4ce_171f),
                false,
            )?);
        }
    }

    for arch in 0..r.voussoirs {
        let mid = (f64::from(arch) + 0.5) * step;
        let middle_width = 2.0 * (inner + wedge_thickness * 0.5) * half.tan();
        let hero = arch == r.voussoirs / 2;
        stones.push(stone(
            r,
            n,
            sculpt,
            Cell {
                size: [wedge_thickness, middle_width, r.depth_m],
                frame: Frame::Wedge {
                    inner,
                    spring: r.spring_y_m,
                    mid,
                    half,
                },
                keep_floor: false,
            },
            format!("ring_{:02}", arch + 1),
            r.seed ^ 0xae13_0c47 ^ arch.wrapping_mul(0x9af8_b30d),
            hero,
        )?);
    }
    Ok(stones)
}

fn stone(
    r: &Recipe,
    n: usize,
    sculpt: bool,
    cell: Cell,
    id: String,
    key: u32,
    hero: bool,
) -> Result<Stone, String> {
    let mut charts = Vec::with_capacity(6);
    for (chart_id, side) in SIDES.into_iter().enumerate() {
        let chart = chart(r, n, sculpt, cell, side, key, chart_id, hero)
            .map_err(|err| format!("{id} chart {chart_id}: {err}"))?;
        charts.push(chart);
    }
    // The exact same quiet limestone palette on every mesh, no separate
    // high-poly color accents disguising the relief.
    let light = 0.46 + 0.13 * unit(key, 51) + if hero { 0.022 } else { 0.0 };
    let warmth = 0.025 * unit(key, 52);
    let color_srgb = [
        (light + 0.066 + warmth) as f32,
        (light + 0.052) as f32,
        (light + 0.024 - 0.40 * warmth) as f32,
    ];
    Ok(Stone {
        id,
        color_srgb,
        charts,
    })
}

#[allow(clippy::too_many_arguments)]
fn chart(
    r: &Recipe,
    n: usize,
    sculpt: bool,
    cell: Cell,
    side: Side,
    key: u32,
    chart_id: usize,
    hero: bool,
) -> Result<Chart, String> {
    let count = (n + 1) * (n + 1);
    let mut positions = Vec::with_capacity(count);
    let outward = cell.outward(side);
    let chart_key = key ^ (chart_id as u32 + 1).wrapping_mul(0xa57d_304b);
    let cut_cap = 0.15 * cell.size.into_iter().fold(f64::INFINITY, f64::min);
    for j in 0..=n {
        for i in 0..=n {
            let uvw = side.cube_indices(i, j, n).map(|x| x as f64 / n as f64);
            let mut pos = cell.position(cell.rounded(uvw, r.worn_m, key));
            if sculpt && i > 0 && i < n && j > 0 && j < n {
                let s = i as f64 / n as f64;
                let t = j as f64 / n as f64;
                let visible = match side {
                    Side::Front | Side::Back => 1.0,
                    Side::LowU | Side::HighU => 0.55,
                    // The joints and bottom are mostly tooling-flat. In
                    // particular, no recess may take the footing off y=0.
                    Side::LowV | Side::HighV => 0.0,
                };
                let depth = visible * r.worn_m * wear(s, t, chart_key)
                    + if hero && chart_id == 0 {
                        r.chisel_m * maker_mark(s, t)
                    } else {
                        0.0
                    };
                // Bound displacement by the smallest metric dimension; all
                // cuts recess the surface, never grow into the opening.
                let cut = depth.min(cut_cap);
                if cut > 0.0 {
                    pos = std::array::from_fn(|a| pos[a] - cut * outward[a]);
                }
            }
            positions.push(pos);
        }
    }

    let mut normals = vec![[0.0; 3]; count];
    for j in 0..n {
        for i in 0..n {
            let a = j * (n + 1) + i;
            let b = a + 1;
            let d = a + n + 1;
            let c = d + 1;
            for [v0, v1, v2] in [[a, b, c], [a, c, d]] {
                let raw = cross(
                    sub(positions[v1], positions[v0]),
                    sub(positions[v2], positions[v0]),
                );
                let facing = dot(raw, outward);
                if !(facing.is_finite() && facing > 0.0) || dot(raw, raw) == 0.0 {
                    return Err("surface triangulation folded or degenerated".into());
                }
                for v in [v0, v1, v2] {
                    for (acc, d) in normals[v].iter_mut().zip(raw) {
                        *acc += d;
                    }
                }
            }
        }
    }

    for normal in &mut normals {
        let len = dot(*normal, *normal).sqrt();
        if !(len.is_finite() && len > 0.0) {
            return Err("vertex has no finite area-weighted normal".into());
        }
        *normal = normal.map(|x| x / len);
    }
    Ok(Chart {
        n,
        positions,
        normals,
    })
}

fn packed(x: f64) -> f64 {
    if x == 0.0 || x == 1.0 {
        x
    } else {
        x - 0.090 * (TAU * x).sin()
    }
}

fn smooth(lo: f64, hi: f64, x: f64) -> f64 {
    let v = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    v * v * (3.0 - 2.0 * v)
}

fn edge_fade(s: f64, t: f64) -> f64 {
    smooth(0.065, 0.215, s.min(1.0 - s)) * smooth(0.065, 0.215, t.min(1.0 - t))
}

fn ellipse(s: f64, t: f64, x: f64, y: f64, sx: f64, sy: f64) -> f64 {
    (-((s - x) / sx).powi(2) - ((t - y) / sy).powi(2)).exp()
}

fn wear(s: f64, t: f64, key: u32) -> f64 {
    let seed = unit(key, 1);
    // A soft depression, one irregular layer of stone, and short tapered
    // tooling marks follow different directions. No per-vertex random spikes
    // or tiled oscillations in both axes masquerading as stone.
    let bowl = 0.47
        * ellipse(
            s,
            t,
            0.30 + 0.36 * seed,
            0.27 + 0.46 * unit(key, 2),
            0.17,
            0.21,
        );
    let layer_center =
        0.34 + 0.22 * unit(key, 3) + 0.20 * (s - 0.5) + 0.042 * (TAU * (0.88 * s + seed)).sin();
    let layer = 0.31
        * (-((t - layer_center) / 0.048).powi(2)).exp()
        * (0.80 + 0.20 * (TAU * (1.25 * s + seed)).cos());
    let scallop = 0.37
        * ellipse(
            s,
            t,
            0.18 + 0.07 * unit(key, 4),
            0.25 + 0.47 * seed,
            0.098,
            0.13,
        );
    let striae = 0.19
        * ellipse(s, t, 0.65, 0.27 + 0.46 * unit(key, 5), 0.23, 0.28)
        * (0.5 + 0.5 * (TAU * (4.8 * s - 3.2 * t + 0.43 * s * t + seed)).sin()).powi(2);
    edge_fade(s, t) * (0.060 + bowl + layer + scallop + striae)
}

fn groove(s: f64, t: f64, a: [f64; 2], b: [f64; 2], bend: f64, half: f64) -> f64 {
    let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
    let [x, y] = [s - a[0], t - a[1]];
    let len_sq = dx * dx + dy * dy;
    let q = (x * dx + y * dy) / len_sq;
    let d = (y * dx - x * dy) / len_sq.sqrt() - bend * (PI * q.clamp(0.0, 1.0)).sin();
    let width = half * if d < 0.0 { 0.78 } else { 1.22 };
    let bowled = (1.0 - (d / width).powi(2)).max(0.0).powi(2);
    bowled * smooth(-0.07, 0.16, q) * (1.0 - smooth(0.80, 1.06, q))
}

// Keystones use ring_{(voussoirs/2)+1:02}; the default is ring_05.
// Chart 0 is +Z. s is inner→outer; t is the CCW/tangential direction.
// Main-groove flank ROI in groove coordinates is q in [0.56,0.83] and
// d in [-0.065,-0.028] / [+0.037,+0.092]; it avoids the branch and endcaps.
fn maker_mark(s: f64, t: f64) -> f64 {
    let cut = groove(s, t, [0.23, 0.30], [0.76, 0.69], 0.030, 0.098);
    let fork = 0.82 * groove(s, t, [0.43, 0.50], [0.65, 0.23], -0.018, 0.073);
    let nick = 0.54 * groove(s, t, [0.27, 0.58], [0.40, 0.76], 0.013, 0.059);
    // Bounded compound incision, with a narrow asymmetric main flank and
    // two uneven offshoots. No material or color contribution.
    edge_fade(s, t) * (1.0 - (1.0 - cut) * (1.0 - fork) * (1.0 - nick))
}

fn unit(key: u32, salt: u32) -> f64 {
    let mut x = key.wrapping_add(salt.wrapping_mul(0x9e37_79b9));
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    f64::from(x) / f64::from(u32::MAX)
}

fn sub(a: V3, b: V3) -> V3 {
    std::array::from_fn(|i| a[i] - b[i])
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn triangles(n: usize) -> impl Iterator<Item = [usize; 3]> {
        (0..n).flat_map(move |j| {
            (0..n).flat_map(move |i| {
                let a = j * (n + 1) + i;
                let d = a + n + 1;
                [[a, a + 1, d + 1], [a, d + 1, d]]
            })
        })
    }

    #[test]
    fn grids_close_by_exact_weld_and_have_outward_volume() {
        let r = Recipe::default();
        for (n, sculpt) in [(1, false), (2, false), (4, false), (28, true)] {
            let stones = build(&r, n, sculpt).unwrap();
            assert_eq!(stones.len(), (r.courses * 2 + r.voussoirs) as usize);
            for stone in stones {
                type Key = [u64; 3];
                let mut edges = HashMap::<(Key, Key), (u32, i32)>::new();
                let mut volume = 0.0;
                for ch in stone.charts {
                    assert_eq!(ch.n, n);
                    assert!(ch.normals.iter().all(|&d| (dot(d, d) - 1.0).abs() < 1e-12));
                    for [a, b, c] in triangles(n) {
                        let [x, y, z] = [ch.positions[a], ch.positions[b], ch.positions[c]];
                        volume += dot(x, cross(y, z)) / 6.0;
                        let [x, y, z] = [x, y, z].map(|p| p.map(f64::to_bits));
                        for (a, b) in [(x, y), (y, z), (z, x)] {
                            assert_ne!(a, b, "{} contains an exact zero edge", stone.id);
                            let record = if a < b { ((a, b), 1) } else { ((b, a), -1) };
                            let counts = edges.entry(record.0).or_default();
                            counts.0 += 1;
                            counts.1 += record.1;
                        }
                    }
                }
                assert!(volume > 0.0, "inward or zero volume on {}", stone.id);
                assert!(
                    edges.values().all(|e| *e == (2, 0)),
                    "broken edge on {}",
                    stone.id
                );
            }
        }
    }

    #[test]
    fn every_level_preserves_aperture_and_foundations() {
        let r = Recipe::default();
        let inner = r.clear_width_m * 0.5;
        let outer_plane = (inner + r.ring_m) * (0.5 * PI / f64::from(r.voussoirs)).cos();
        for (n, sculpt) in [(1, false), (2, false), (4, false), (28, true)] {
            let stones = build(&r, n, sculpt).unwrap();
            let courses = r.courses as usize;
            for (i, stone) in stones.iter().enumerate() {
                let mid =
                    PI * (i.saturating_sub(courses * 2) as f64 + 0.5) / f64::from(r.voussoirs);
                let (sm, cm) = mid.sin_cos();
                let all_positions = || {
                    stone
                        .charts
                        .iter()
                        .flat_map(|ch| ch.positions.iter().copied())
                };
                for [x, y, _] in all_positions() {
                    let clearance = if i < courses {
                        -x
                    } else if i < 2 * courses {
                        x
                    } else {
                        cm * x + sm * (y - r.spring_y_m)
                    };
                    assert!(
                        clearance >= inner - 1e-12,
                        "{} intrudes into opening",
                        stone.id
                    );
                    if i >= courses * 2 {
                        assert!(
                            clearance <= outer_plane + 1e-12,
                            "{} exceeds collider's outer plane",
                            stone.id
                        );
                    }
                    assert!(y >= 0.0);
                }
                if i == 0 || i == courses {
                    assert!(all_positions().any(|p| p[1] == 0.0));
                    assert!(stone.charts[4].positions.iter().all(|p| p[1] == 0.0));
                }
            }
        }
    }

    #[test]
    fn sculpt_leaves_all_shared_lod_rim_samples_bit_identical() {
        let r = Recipe::default();
        let high = build(&r, 28, true).unwrap();
        for n in [1, 2, 4] {
            let low = build(&r, n, false).unwrap();
            let ratio = 28 / n;
            for (h, lo) in high.iter().zip(low) {
                assert_eq!(h.id, lo.id);
                assert_eq!(h.color_srgb, lo.color_srgb);
                for (hc, lc) in h.charts.iter().zip(lo.charts) {
                    for j in 0..=n {
                        for i in 0..=n {
                            if i == 0 || i == n || j == 0 || j == n {
                                assert_eq!(
                                    hc.positions[(j * 29 + i) * ratio].map(f64::to_bits),
                                    lc.positions[j * (n + 1) + i].map(f64::to_bits),
                                    "changed a protected rim sample on {}",
                                    h.id
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn unpainted_hero_incision_is_real_local_mesh_relief() {
        let mut r = Recipe::default();
        r.worn_m = 0.0;
        assert!(
            r.chisel_m > 0.0,
            "the production fixture must visibly carve the keystone"
        );
        let n = 28;
        let high = build(&r, n, true).unwrap();
        let plain = build(&r, n, false).unwrap();
        let hero = (r.courses * 2 + r.voussoirs / 2) as usize;
        let foil = &high[hero].charts[0];
        let base = &plain[hero].charts[0];
        let cut = base
            .positions
            .iter()
            .zip(&foil.positions)
            .map(|(a, b)| a[2] - b[2])
            .fold(0.0, f64::max);
        assert!(cut > 0.60 * r.chisel_m && cut <= r.chisel_m + 1e-12);
        for (i, (flat, detailed)) in plain.iter().zip(&high).enumerate() {
            assert_eq!(flat.id, detailed.id);
            assert_eq!(flat.color_srgb, detailed.color_srgb);
            for (j, (a, b)) in flat.charts.iter().zip(&detailed.charts).enumerate() {
                if (i, j) != (hero, 0) {
                    assert_eq!(a.positions, b.positions);
                }
            }
        }
        assert!(foil
            .normals
            .iter()
            .zip(&base.normals)
            .any(|(&a, &b)| dot(a, b) < 0.985));
    }
}
