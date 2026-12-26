//! Walkable quarter-turn stair. Each tread is a closed six-chart stone with a
//! flat, matching structural prism underneath. The bake can therefore retain
//! carved wear without letting a renderer's LOD affect the walk profile.

use super::super::{Chart, Stone};
use super::{grid, Hull, Model, Port, Stair};
use std::f64::consts::FRAC_PI_2;

const TREADS: usize = 8;
const MIN_EDGE_M: f64 = 0.001;

// A small hand-chosen palette of dry limestone, not a procedural map. Each
// block retains its value at every resolution and all detail is actual relief.
const LIMESTONE: [[f32; 3]; TREADS] = [
    [0.630, 0.593, 0.518],
    [0.647, 0.609, 0.535],
    [0.622, 0.588, 0.522],
    [0.658, 0.623, 0.548],
    [0.635, 0.606, 0.540],
    [0.624, 0.591, 0.520],
    [0.651, 0.615, 0.545],
    [0.641, 0.602, 0.526],
];

#[derive(Clone, Copy)]
enum Face {
    Tread,
    Bottom,
    Outer,
    Inner,
    Riser,
    Back,
}

struct Wedge {
    index: usize,
    inner: f64,
    outer: f64,
    top: f64,
    wear: f64,
}

pub(super) fn build(recipe: &Stair, n: usize, sculpt: bool) -> Result<Model, String> {
    if !(1..=32).contains(&n) {
        return Err("stair chart needs 1..=32 grid intervals".into());
    }
    let (inner, outer) = (recipe.inner_m, recipe.outer_m);
    let width = outer - inner;
    if !inner.is_finite() || !outer.is_finite() || inner < MIN_EDGE_M || width < MIN_EDGE_M {
        return Err("stair needs ordered positive inner and outer radii".into());
    }
    if recipe.rises_m.len() != TREADS
        || recipe
            .rises_m
            .iter()
            .any(|&rise| !rise.is_finite() || rise < MIN_EDGE_M)
    {
        return Err("quarter-turn stair needs eight finite positive rises".into());
    }
    if !recipe.wear_m.is_finite()
        || recipe.wear_m < 0.0
        || recipe.wear_m >= (width * 0.25).min(recipe.rises_m[0] * 0.5)
    {
        return Err("stair wear must be nonnegative and leave structural stone".into());
    }

    let mut stones = Vec::with_capacity(TREADS);
    let mut hulls = Vec::with_capacity(TREADS);
    let (mut top, mut roundoff) = (0.0, 0.0);
    for (index, (&rise, &color_srgb)) in recipe.rises_m.iter().zip(&LIMESTONE).enumerate() {
        // Preserve equal route endpoints when a revision redistributes rises.
        let adjusted = rise - roundoff;
        let next = top + adjusted;
        roundoff = (next - top) - adjusted;
        if !next.is_finite() || next <= top {
            return Err("stair cumulative tread height collapsed".into());
        }
        top = next;
        let wedge = Wedge {
            index,
            inner,
            outer,
            top,
            wear: if sculpt { recipe.wear_m } else { 0.0 },
        };
        let id = format!("tread-{:02}", index + 1);
        hulls.push(wedge.hull(id.clone()));
        stones.push(Stone {
            id,
            color_srgb,
            charts: wedge.charts(n)?,
        });
    }
    let center = inner + width * 0.5;
    let ports = vec![
        Port {
            id: "entry".into(),
            origin: [center, 0.0, 0.0],
            normal: [0.0, 0.0, -1.0],
            width_m: width,
        },
        Port {
            id: "exit".into(),
            origin: [0.0, top, center],
            normal: [-1.0, 0.0, 0.0],
            width_m: width,
        },
    ];
    Ok(Model {
        stones,
        hulls,
        ports,
    })
}

/// Snap endpoints of every chart to the same stored values, rather than
/// relying on the endpoint of arithmetic interpolation to round back to them.
fn span(lo: f64, hi: f64, t: f64) -> f64 {
    if t == 0.0 {
        lo
    } else if t == 1.0 {
        hi
    } else {
        lo + (hi - lo) * t
    }
}

fn rim_fade(x: f64) -> f64 {
    let t = (x.min(1.0 - x) / 0.14).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn groove(x: f64, half_width: f64) -> f64 {
    let t = (1.0 - (x / half_width).powi(2)).max(0.0);
    t * t
}

impl Wedge {
    fn polar(&self, t: f64, radius: f64, y: f64) -> [f64; 3] {
        let fraction = (self.index as f64 + t) / TREADS as f64;
        // Exact start and end rays for landings and shared angular divisions.
        if fraction == 0.0 {
            [radius, y, 0.0]
        } else if fraction == 1.0 {
            [0.0, y, radius]
        } else {
            let (s, c) = (fraction * FRAC_PI_2).sin_cos();
            [radius * c, y, radius * s]
        }
    }

    fn top_wear(&self, u: f64, v: f64) -> f64 {
        let fade = rim_fade(u) * rim_fade(v);
        if self.wear == 0.0 || fade == 0.0 {
            return 0.0;
        }
        let drift = (self.index as f64 - 3.5) * 0.008;
        // A shallow, foot-worn trough over the middle of the stone, then
        // slanted cross-tread chisel marks and a short interrupted fracture.
        let polish = groove(v - 0.52 - drift, 0.40) * groove(u - 0.50, 0.49);
        let pick_a = groove(u - 0.26 - 0.19 * v - drift, 0.068);
        let pick_b = groove(u - 0.71 + 0.13 * v - drift, 0.072);
        let hairline = groove(v - 0.23 - 0.17 * u + drift, 0.066) * groove(u - 0.70, 0.22);
        self.wear * fade * (0.32 * polish + 0.40 * pick_a + 0.27 * pick_b + 0.18 * hairline)
    }

    fn flank_wear(&self, angle_t: f64, height_t: f64) -> f64 {
        let fade = rim_fade(angle_t) * rim_fade(height_t);
        if self.wear == 0.0 || fade == 0.0 {
            return 0.0;
        }
        let delta = (self.index as f64 - 3.5) * 0.010;
        let bedding = groove(height_t - 0.44 - 0.15 * angle_t - delta, 0.080);
        let tool =
            groove(angle_t - 0.64 + 0.18 * height_t - delta, 0.085) * groove(height_t - 0.46, 0.39);
        self.wear * fade * (0.30 * bedding + 0.30 * tool)
    }

    fn charts(&self, n: usize) -> Result<Vec<Chart>, String> {
        // Choose (u,v) in each chart so dP/du × dP/dv faces out, matching
        // grid's [00,10,11] / [00,11,01] triangle winding.
        [
            Face::Tread,
            Face::Bottom,
            Face::Outer,
            Face::Inner,
            Face::Riser,
            Face::Back,
        ]
        .into_iter()
        .map(|face| {
            grid(n, |u, v| {
                let radius = |t| span(self.inner, self.outer, t);
                let y = |t| span(0.0, self.top, t);
                match face {
                    Face::Tread => self.polar(u, radius(v), self.top - self.top_wear(u, v)),
                    Face::Bottom => self.polar(v, radius(u), 0.0),
                    Face::Outer => self.polar(v, self.outer - self.flank_wear(v, u), y(u)),
                    Face::Inner => self.polar(u, self.inner + self.flank_wear(u, v), y(v)),
                    // Continuous cap planes butt on the exact neighboring ray.
                    Face::Riser => self.polar(0.0, radius(v), y(u)),
                    Face::Back => self.polar(1.0, radius(u), y(v)),
                }
            })
            .map_err(|err| format!("tread {:02} chart: {err}", self.index + 1))
        })
        .collect()
    }

    fn hull(&self, id: String) -> Hull {
        // This eight-point convex trapezoidal prism is precisely the n=1
        // stair wedge in XZ. One chord per rise keeps the runtime simple.
        // It intentionally simplifies the LOD0 arc, not its y-support planes.
        let perimeter = [
            (0.0, self.inner),
            (0.0, self.outer),
            (1.0, self.outer),
            (1.0, self.inner),
        ];
        Hull {
            id,
            points: std::array::from_fn(|i| {
                let (t, radius) = perimeter[i % 4];
                self.polar(t, radius, if i < 4 { 0.0 } else { self.top })
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::bake::bake;
    use super::*;
    use std::collections::BTreeMap;

    fn recipe() -> Stair {
        Stair {
            inner_m: 1.0,
            outer_m: 3.0,
            rises_m: vec![0.15; TREADS],
            wear_m: 0.007,
        }
    }

    fn edge_witness(stone: &Stone) {
        // Each boundary segment is matched bit-for-bit, with opposite
        // winding, on exactly one other chart of the closed shell.
        let mut edges = BTreeMap::<_, (u32, i32)>::new();
        for chart in &stone.charts {
            let n = chart.n;
            let bits_at = |i: usize, j: usize| chart.positions[j * (n + 1) + i].map(f64::to_bits);
            let mut edge = |a, b| {
                let (key, direction) = if a < b { ((a, b), 1) } else { ((b, a), -1) };
                let stat = edges.entry(key).or_default();
                stat.0 += 1;
                stat.1 += direction;
            };
            for i in 0..n {
                edge(bits_at(i, 0), bits_at(i + 1, 0));
                edge(bits_at(n, i), bits_at(n, i + 1));
                edge(bits_at(i + 1, n), bits_at(i, n));
                edge(bits_at(0, i + 1), bits_at(0, i));
            }
        }
        assert!(!edges.is_empty());
        assert!(edges.values().all(|&count| count == (2, 0)), "{}", stone.id);
    }

    fn anchors(chart: &Chart) -> [[u64; 3]; 4] {
        let n = chart.n;
        [0, n, n * (n + 1), n * (n + 2)].map(|i| chart.positions[i].map(f64::to_bits))
    }

    #[test]
    fn chart_shells_weld_at_every_lod_and_preserve_anchors() {
        let high = build(&recipe(), 24, true).expect("sculpted stair");
        for n in [24, 4, 2, 1] {
            let low = build(&recipe(), n, false).expect("flat structural stair");
            for (a, b) in high.stones.iter().zip(&low.stones) {
                assert_eq!(a.id, b.id);
                assert_eq!(a.color_srgb, b.color_srgb);
                assert_eq!(a.charts.len(), 6);
                assert_eq!(b.charts.len(), 6);
                edge_witness(a);
                edge_witness(b);
                for (hi, lo) in a.charts.iter().zip(&b.charts) {
                    assert_eq!(anchors(hi), anchors(lo));
                }
            }
        }
    }

    #[test]
    fn actual_cut_geometry_drives_bakes_without_changing_riser_caps() {
        let r = recipe();
        let smooth = build(&r, 24, false).expect("no relief");
        let incised = build(&r, 24, true).expect("cut limestone");
        for (flat, cut) in smooth.stones.iter().zip(&incised.stones) {
            let depth = flat.charts[0]
                .positions
                .iter()
                .zip(&cut.charts[0].positions)
                .map(|(a, b)| {
                    assert_eq!([a[0], a[2]], [b[0], b[2]]);
                    assert!(b[1] <= a[1]);
                    a[1] - b[1]
                })
                .fold(0.0, f64::max);
            assert!(depth > 0.002 && depth < r.wear_m);
            for i in [1, 4, 5] {
                assert_eq!(flat.charts[i].positions, cut.charts[i].positions);
                assert_eq!(flat.charts[i].normals, cut.charts[i].normals);
            }
        }
        for n in [4, 2, 1] {
            let low = build(&r, n, false).expect("runtime LOD");
            let clean = bake(&smooth.stones, &low.stones, 256).expect("smooth negative control");
            let rough = bake(&incised.stones, &low.stones, 256).expect("real high-mesh bake");
            assert_ne!(clean.png, rough.png);
            assert_eq!(clean.interior_texels, rough.interior_texels);
            assert!(rough.nonflat_texels > clean.nonflat_texels + 100);
        }
    }

    #[test]
    fn collision_matches_lod2_and_the_bad_rise_moves_its_actual_tread() {
        let baseline = build(&recipe(), 1, false).expect("baseline stair");
        let mut fault_recipe = recipe();
        fault_recipe.rises_m[3] = 0.24;
        fault_recipe.rises_m[4] = 0.06;
        let fault = build(&fault_recipe, 1, false).expect("raised fourth tread");
        assert_eq!(baseline.ports[0].id, "entry");
        assert_eq!(baseline.ports[1].id, "exit");
        assert_eq!(baseline.ports[0].origin, [2.0, 0.0, 0.0]);
        assert_eq!(baseline.ports[0].normal, [0.0, 0.0, -1.0]);
        assert_eq!(baseline.ports[1].origin, [0.0, 1.2, 2.0]);
        assert_eq!(baseline.ports[1].normal, [-1.0, 0.0, 0.0]);
        for (a, b) in baseline.ports.iter().zip(&fault.ports) {
            assert_eq!(a.origin, b.origin);
            assert_eq!(a.width_m, b.width_m);
        }

        let mut last_top = 0.0;
        for (index, (old, bad)) in baseline.hulls.iter().zip(&fault.hulls).enumerate() {
            assert_eq!(old.id, bad.id);
            assert_eq!(&old.points[..4], &bad.points[..4]);
            for p in &bad.points[4..] {
                assert_eq!(p[1], bad.points[4][1]);
                assert!(fault.stones[index].charts[0].positions.contains(p));
            }
            let measured_rise = bad.points[4][1] - last_top;
            assert!((measured_rise - fault_recipe.rises_m[index]).abs() < 1e-12);
            last_top = bad.points[4][1];
            if index == 3 {
                assert!((bad.points[4][1] - old.points[4][1] - 0.09).abs() < 1e-12);
                assert!(measured_rise > 0.18);
            } else {
                assert_eq!(old.points, bad.points);
                assert_eq!(
                    baseline.stones[index].charts[0].positions,
                    fault.stones[index].charts[0].positions
                );
            }

            for radius in [1.65, 2.0, 2.35] {
                for stride in [0.1, 0.5, 0.9] {
                    let angle = (index as f64 + stride) * FRAC_PI_2 / TREADS as f64;
                    let route = [radius * angle.cos(), radius * angle.sin()];
                    // Strictly inside the horizontal cross section at each
                    // sample, with a consistently oriented convex footprint.
                    for j in 0..4 {
                        let a = bad.points[j];
                        let b = bad.points[(j + 1) % 4];
                        let side =
                            (b[0] - a[0]) * (route[1] - a[2]) - (b[2] - a[2]) * (route[0] - a[0]);
                        assert!(side > 1e-4);
                    }
                }
            }
        }
        for adjacent in fault.hulls.windows(2) {
            assert_eq!(adjacent[0].points[2], adjacent[1].points[1]);
            assert_eq!(adjacent[0].points[3], adjacent[1].points[0]);
        }
    }

    #[test]
    fn invalid_local_recipe_does_not_generate_degenerate_charts() {
        let mut r = recipe();
        assert!(build(&r, 0, false).is_err());
        r.rises_m[2] = f64::NAN;
        assert!(build(&r, 4, false).is_err());
        r = recipe();
        r.outer_m = r.inner_m;
        assert!(build(&r, 4, false).is_err());
        r = recipe();
        r.wear_m = 0.12;
        assert!(build(&r, 24, true).is_err());
    }
}
