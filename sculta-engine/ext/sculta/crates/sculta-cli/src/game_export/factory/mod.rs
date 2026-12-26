//! Agent-facing compiler for a small, physically valid masonry kit. The job owns
//! recipes and revisions; the existing Sculta packer and chart baker own exchange
//! geometry/normal-map data. No external script is required to author the kit.
mod compile;
mod job;
mod stair;
mod wall_tile;

use super::{Chart, Stone};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub(crate) const USAGE: &str = "asset-factory init NEW-JOB [demo|fault]\n  sculta asset-factory run JOB [--review-before-publish ASSET]\n  sculta asset-factory inspect JOB\n  sculta asset-factory revise JOB ASSET NEW-RECIPE.json --expect OLD-BUILD-KEY\n  sculta asset-factory resume JOB\n  sculta asset-factory export JOB NEW-DIR";

pub(crate) fn run(args: &[String]) -> Result<Value, String> {
    job::run(args)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    content = "settings",
    rename_all = "kebab-case",
    deny_unknown_fields
)]
pub(super) enum Recipe {
    CornerWall(CornerWall),
    FloorTile(Tile),
    CurvedStair(Stair),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Tile {
    pub size_m: f64,
    pub thickness_m: f64,
    pub relief_m: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CornerWall {
    pub run_x_m: f64,
    pub run_z_m: f64,
    pub thickness_m: f64,
    pub height_m: f64,
    pub relief_m: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Stair {
    pub inner_m: f64,
    pub outer_m: f64,
    pub rises_m: Vec<f64>,
    pub wear_m: f64,
}

#[derive(Clone, Debug, Serialize)]
pub(super) struct Hull {
    pub id: String,
    /// First four vertices on bottom in cyclic order, next four paired vertically.
    pub points: [[f64; 3]; 8],
}

#[derive(Clone, Debug, Serialize)]
pub(super) struct Port {
    pub id: String,
    pub origin: [f64; 3],
    pub normal: [f64; 3],
    pub width_m: f64,
}

#[derive(Debug)]
pub(super) struct Model {
    pub stones: Vec<Stone>,
    pub hulls: Vec<Hull>,
    pub ports: Vec<Port>,
}

fn range(field: &str, value: f64, lo: f64, hi: f64) -> Result<(), String> {
    if (lo..=hi).contains(&value) {
        Ok(())
    } else {
        Err(format!(
            "{field} must be a finite value in {lo}..={hi} metres"
        ))
    }
}

impl Recipe {
    pub(super) fn id(&self) -> &'static str {
        match self {
            Self::CornerWall(_) => "corner-wall",
            Self::FloorTile(_) => "floor-tile",
            Self::CurvedStair(_) => "curved-stair",
        }
    }

    pub(super) fn validate(&self) -> Result<(), String> {
        match self {
            Self::CornerWall(w) => {
                range("run_x_m", w.run_x_m, 1.2, 4.0)?;
                range("run_z_m", w.run_z_m, 1.2, 4.0)?;
                range("thickness_m", w.thickness_m, 0.14, 0.40)?;
                range("height_m", w.height_m, 0.90, 2.2)?;
                range("relief_m", w.relief_m, 0.0, 0.012)
            }
            Self::FloorTile(t) => {
                range("size_m", t.size_m, 0.5, 2.0)?;
                range("thickness_m", t.thickness_m, 0.08, 0.25)?;
                range("relief_m", t.relief_m, 0.0, 0.01)
            }
            Self::CurvedStair(s) => {
                range("inner_m", s.inner_m, 0.75, 2.0)?;
                range("outer_m", s.outer_m, 2.05, 4.2)?;
                range("stair clear radial width", s.outer_m - s.inner_m, 1.2, 2.5)?;
                range("wear_m", s.wear_m, 0.0, 0.008)?;
                if s.rises_m.len() != 8 {
                    return Err("the quarter-turn profile requires exactly eight rises".into());
                }
                for (i, step) in s.rises_m.iter().copied().enumerate() {
                    range(&format!("rises_m[{i}]"), step, 0.055, 0.28)?;
                }
                range("total stair rise", s.rises_m.iter().sum(), 0.85, 1.7)
            }
        }
    }

    pub(super) fn model(&self, n: usize, sculpt: bool) -> Result<Model, String> {
        match self {
            Self::CornerWall(w) => wall_tile::wall(w, n, sculpt),
            Self::FloorTile(t) => wall_tile::tile(t, n, sculpt),
            Self::CurvedStair(s) => stair::build(s, n, sculpt),
        }
    }
}

pub(super) fn demo(fault: bool) -> Vec<Recipe> {
    let mut rises = vec![0.15; 8];
    if fault {
        rises[3] = 0.24;
        rises[4] = 0.06;
    }
    vec![
        Recipe::CornerWall(CornerWall {
            run_x_m: 2.0,
            run_z_m: 2.0,
            thickness_m: 0.22,
            height_m: 1.35,
            relief_m: 0.009,
        }),
        Recipe::FloorTile(Tile {
            size_m: 1.0,
            thickness_m: 0.12,
            relief_m: 0.009,
        }),
        Recipe::CurvedStair(Stair {
            inner_m: 1.0,
            outer_m: 3.0,
            rises_m: rises,
            wear_m: 0.007,
        }),
    ]
}

fn minus(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Build the actual triangulated chart used by Sculta's existing GLB emitter.
/// Derive vertex normals from those triangles; do not differentiate a separate
/// analytic shading function. s,t are direct chart/pixel-row coordinates.
pub(super) fn grid(n: usize, point: impl Fn(f64, f64) -> [f64; 3]) -> Result<Chart, String> {
    if !(1..=32).contains(&n) {
        return Err("chart grid is outside the scoped sample range".into());
    }
    let row = n + 1;
    let mut positions = Vec::with_capacity(row * row);
    for j in 0..=n {
        for i in 0..=n {
            let p = point(i as f64 / n as f64, j as f64 / n as f64);
            if p.iter().any(|v| !v.is_finite() || v.abs() >= 12.0) {
                return Err("chart sample exceeds finite native mesh limits".into());
            }
            positions.push(p);
        }
    }
    let mut normals = vec![[0.0; 3]; positions.len()];
    for j in 0..n {
        for i in 0..n {
            let k = j * row + i;
            for tri in [[k, k + 1, k + 1 + row], [k, k + 1 + row, k + row]] {
                let [a, b, c] = tri.map(|p| positions[p]);
                let normal = cross(minus(b, a), minus(c, a));
                if normal.iter().map(|x| x * x).sum::<f64>() <= 1e-24 {
                    return Err(format!("collapsed chart triangle at {i}, {j}"));
                }
                for v in tri {
                    for (dst, src) in normals[v].iter_mut().zip(normal) {
                        *dst += src;
                    }
                }
            }
        }
    }
    for n in &mut normals {
        let len = n.iter().map(|x| x * x).sum::<f64>().sqrt();
        if !len.is_finite() || len < 1e-12 {
            return Err("native chart normals cancel or collapse".into());
        }
        for x in n {
            *x /= len;
        }
    }
    Ok(Chart {
        n,
        positions,
        normals,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_fault_is_an_editable_geometry_retake_not_an_altered_landing() {
        let good = demo(false);
        let fault = demo(true);
        assert_eq!(&good[..2], &fault[..2]);
        let Recipe::CurvedStair(a) = &good[2] else {
            panic!("no default stair")
        };
        let Recipe::CurvedStair(b) = &fault[2] else {
            panic!("no faulty stair")
        };
        assert_eq!(
            (a.inner_m, a.outer_m, a.wear_m),
            (b.inner_m, b.outer_m, b.wear_m)
        );
        assert!((a.rises_m.iter().sum::<f64>() - b.rises_m.iter().sum::<f64>()).abs() < 1e-12);
        assert!(good.iter().chain(&fault).all(|x| x.validate().is_ok()));
    }

    #[test]
    fn chart_normals_come_from_outward_native_triangle_areas() {
        let flat = grid(2, |u, v| [u, 0.0, -v]).unwrap();
        assert!(flat.normals.iter().all(|&n| n == [0.0, 1.0, 0.0]));
        let bump = grid(4, |u, v| [u, 0.04 * (1.0 - u) * u * (1.0 - v) * v, -v]).unwrap();
        assert!(bump.normals.iter().any(|n| n[0].abs() > 0.0001));
        assert!(grid(1, |_, _| [1.0, 0.0, 0.0]).is_err());
    }
}
