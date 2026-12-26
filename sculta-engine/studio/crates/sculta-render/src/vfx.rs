//! Bounded, deterministic volumetric VFX for the CPU raster beauty pass.
//!
//! Inputs are finite, world-anchored spheres, capsules and axis-aligned ellipsoids,
//! in the renderer's Y-up metre space. Intersections are computed along the actual
//! camera ray and clipped to its nearest rasterized surface. Only the surviving
//! material is accumulated in linear HDR before supersampling resolve and tonemap.
//! Smoke uses procedural density and approximate local lighting, not a fluid sim
//! or a multiple-scattering solver. VFX do not write mesh IDs or cast shadows.

use super::{add, dot, scale, sub, CamBasis, CameraIn, GBuffer, RenderOpts};
use crate::proc_surface::{fbm3, smoothstep};

type V = [f32; 3];
const TILE: usize = 16;
const SMOKE_STEPS: usize = 8;
const EMISSION_STEPS: usize = 3;
/// Hard cap per evaluated frame; exceeding budgets is an error, never a silent drop.
pub const MAX_PRIMITIVES: usize = 1024;
const MAX_SUBPIXELS: usize = 4_194_304;
const MAX_TILE_WORK: u64 = 100_000_000;

/// Linear-RGB native volumes. Only `Smoke` absorbs backdrop radiance; sparks
/// and trails contribute local radiance. `density` is extinction per metre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VfxPrimitive {
    Glow {
        center: V,
        radius: f32,
        color: V,
        intensity: f32,
    },
    Streak {
        a: V,
        b: V,
        radius: f32,
        color: V,
        intensity: f32,
    },
    Smoke {
        center: V,
        radii: V,
        color: V,
        density: f32,
        seed: u32,
        phase: f32,
    },
}

impl VfxPrimitive {
    /// Validate even primitives which would be entirely off camera.
    pub fn validate(&self) -> Result<(), String> {
        let pos = |p: V| p.iter().all(|v| v.is_finite() && v.abs() <= 512.0);
        let radius = |r: f32| r.is_finite() && (0.00005..=64.0).contains(&r);
        let swatch = |c: V| c.iter().all(|v| (0.0..=1.0).contains(v));
        let gain = |i: f32| (0.0..=128.0).contains(&i);
        let ok = match *self {
            Self::Glow {
                center,
                radius: r,
                color,
                intensity,
            } => pos(center) && radius(r) && swatch(color) && gain(intensity),
            Self::Streak {
                a,
                b,
                radius: r,
                color,
                intensity,
            } => pos(a) && pos(b) && radius(r) && swatch(color) && gain(intensity),
            Self::Smoke {
                center,
                radii,
                color,
                density,
                phase,
                ..
            } => {
                pos(center)
                    && radii.into_iter().all(radius)
                    && swatch(color)
                    && gain(density)
                    && phase.is_finite()
                    && phase.abs() <= 32768.0
            }
        };
        if ok {
            Ok(())
        } else {
            Err(
                "E_VFX_PRIMITIVE: invalid finite world position, radius, linear swatch or gain"
                    .into(),
            )
        }
    }

    fn weight(self) -> usize {
        match self {
            Self::Smoke { .. } => SMOKE_STEPS * 2,
            _ => EMISSION_STEPS,
        }
    }

    /// Conservative camera-space bounds; clipping these against the near plane
    /// before perspective division also handles on-camera and off-camera cells.
    fn screen_rect(self, c: &CamBasis, w: usize, h: usize) -> Option<Rect> {
        let (a, b, r) = match self {
            Self::Glow {
                center,
                radius,
                intensity,
                color,
            } => {
                if intensity == 0.0 || color == [0.0; 3] {
                    return None;
                }
                let p = c.to_cam_space(center);
                (p, p, [radius; 3])
            }
            Self::Streak {
                a,
                b,
                radius,
                intensity,
                color,
            } => {
                if intensity == 0.0 || color == [0.0; 3] {
                    return None;
                }
                (c.to_cam_space(a), c.to_cam_space(b), [radius; 3])
            }
            Self::Smoke {
                center,
                radii,
                density,
                ..
            } => {
                if density == 0.0 {
                    return None;
                }
                let ext = [c.right, c.up, c.forward].map(|v| {
                    let axis: V = std::array::from_fn(|i| v[i] * radii[i]);
                    dot(axis, axis).sqrt()
                });
                let p = c.to_cam_space(center);
                (p, p, ext)
            }
        };
        let lo: V = std::array::from_fn(|i| a[i].min(b[i]) - r[i]);
        let hi: V = std::array::from_fn(|i| a[i].max(b[i]) + r[i]);
        let (z0, z1) = (lo[2].max(c.near), hi[2].min(c.far));
        if z1 <= z0 {
            return None;
        }
        let projected = |i: usize, f: f32| {
            let v = [lo[i] / z0, lo[i] / z1, hi[i] / z0, hi[i] / z1];
            [
                v.into_iter().fold(f32::INFINITY, f32::min) / f,
                v.into_iter().fold(f32::NEG_INFINITY, f32::max) / f,
            ]
        };
        let x = projected(0, c.tan_half_fov * c.aspect);
        let y = projected(1, c.tan_half_fov);
        let edge = |x: f32, n: usize, upper: bool| {
            let u = (x * 0.5 + 0.5) * n as f32;
            (if upper { u.ceil() } else { u.floor() }).clamp(0., n as f32) as usize
        };
        let rect = Rect {
            x0: edge(x[0], w, false),
            x1: edge(x[1], w, true),
            y0: edge(-y[1], h, false),
            y1: edge(-y[0], h, true),
        };
        (rect.x0 < rect.x1 && rect.y0 < rect.y1).then_some(rect)
    }
}

#[derive(Clone, Copy, Default)]
struct Rect {
    x0: usize,
    x1: usize,
    y0: usize,
    y1: usize,
}

pub(super) struct Pass<'a> {
    primitives: &'a [VfxPrimitive],
    boxes: Vec<Rect>,
    tiles: Vec<Vec<u16>>,
    columns: usize,
    active: bool,
}

impl<'a> Pass<'a> {
    pub(super) fn prepare(
        cam: &CameraIn,
        opts: &RenderOpts,
        fx: &'a [VfxPrimitive],
    ) -> Result<Self, String> {
        if fx.len() > MAX_PRIMITIVES {
            return Err(format!(
                "E_VFX_BUDGET: more than {MAX_PRIMITIVES} primitives"
            ));
        }
        let aa = match opts.aa {
            2 => 2,
            4 => 4,
            _ => 1,
        };
        let (w, h) = (
            opts.width.saturating_mul(aa),
            opts.height.saturating_mul(aa),
        );
        if w == 0 || h == 0 || w.saturating_mul(h) > MAX_SUBPIXELS {
            return Err(
                "E_VFX_RASTER_BUDGET: invalid or excessive supersampled pixel count".into(),
            );
        }
        let c = CamBasis::from_camera(cam, opts.width, opts.height);
        let cols = w.div_ceil(TILE);
        let rows = h.div_ceil(TILE);
        let mut tiles = vec![Vec::new(); cols * rows];
        let mut boxes = vec![Rect::default(); fx.len()];
        let mut work = 0_u64;
        for (i, p) in fx.iter().enumerate() {
            p.validate()?;
            let Some(rect) = p.screen_rect(&c, w, h) else {
                continue;
            };
            let (left, right, top, bottom) = (
                rect.x0 / TILE,
                rect.x1.div_ceil(TILE),
                rect.y0 / TILE,
                rect.y1.div_ceil(TILE),
            );
            work += ((right - left) * (bottom - top) * TILE * TILE * p.weight()) as u64;
            if work > MAX_TILE_WORK {
                return Err("E_VFX_RASTER_BUDGET: excessive projected coverage; reduce count, footprint or render size".into());
            }
            boxes[i] = rect;
            for row in top..bottom {
                for col in left..right {
                    tiles[row * cols + col].push(i as u16);
                }
            }
        }
        Ok(Self {
            primitives: fx,
            boxes,
            tiles,
            columns: cols,
            active: work > 0,
        })
    }

    pub(super) fn apply(
        &self,
        c: &CamBasis,
        g: &GBuffer,
        rgb: &mut [V],
        alpha: &mut [f32],
        aa: usize,
        transparent: bool,
    ) {
        if !self.active {
            return;
        }
        let workers = std::thread::available_parallelism().map_or(1, |n| n.get().clamp(1, 8));
        let rows = g.h.div_ceil(workers);
        let chunk = rows * g.w;
        std::thread::scope(|s| {
            for (i, (colors, alphas)) in rgb
                .chunks_mut(chunk)
                .zip(alpha.chunks_mut(chunk))
                .enumerate()
            {
                s.spawn(move || self.band(c, g, colors, alphas, i * rows, aa, transparent));
            }
        });
    }

    fn band(
        &self,
        c: &CamBasis,
        g: &GBuffer,
        rgb: &mut [V],
        alpha: &mut [f32],
        row0: usize,
        aa: usize,
        transparent: bool,
    ) {
        let mut layers = Vec::<Layer>::with_capacity(32);
        for (ly, row) in rgb.chunks_mut(g.w).enumerate() {
            let y = ly + row0;
            for (col, band) in row.chunks_mut(TILE).enumerate() {
                let entries = &self.tiles[(y / TILE) * self.columns + col];
                if entries.is_empty() {
                    continue;
                }
                for (xoff, pixel) in band.iter_mut().enumerate() {
                    let x = col * TILE + xoff;
                    let idx = y * g.w + x;
                    let d = c.ray_dir((x as f32 + 0.5) / g.w as f32, (y as f32 + 0.5) / g.h as f32);
                    let cos = dot(d, c.forward);
                    let first = c.near / cos;
                    // The interpolated position is from this exact pixel/sample and this exact
                    // rasterized solid (including actors, cut-out holes, yawed parts and roll).
                    let mut last = c.far / cos;
                    if g.object_id[idx] != 0 {
                        last = last.min(dot(sub(g.world_pos[idx], c.eye), d));
                    }
                    if last <= first {
                        continue;
                    }
                    layers.clear();
                    for &id in entries {
                        let id = id as usize;
                        let r = self.boxes[id];
                        if x >= r.x0 && x < r.x1 && y >= r.y0 && y < r.y1 {
                            sample(self.primitives[id], c.eye, d, first, last, &mut layers);
                        }
                    }
                    if layers.is_empty() {
                        continue;
                    }
                    // Canonical tie break for exactly coincident segments (e.g. multiple
                    // emissive channels). No temporal buffers or insertion-order dependence.
                    layers.sort_unstable_by(|a, b| {
                        b.t.total_cmp(&a.t)
                            .then_with(|| a.absorb.total_cmp(&b.absorb))
                            .then_with(|| a.rgb[0].total_cmp(&b.rgb[0]))
                            .then_with(|| a.rgb[1].total_cmp(&b.rgb[1]))
                            .then_with(|| a.rgb[2].total_cmp(&b.rgb[2]))
                    });
                    let old_alpha = alpha[ly * g.w + x];
                    let mut coverage = old_alpha;
                    let mut col = if transparent {
                        scale(*pixel, old_alpha)
                    } else {
                        *pixel
                    };
                    for l in &layers {
                        col = add(scale(col, 1. - l.absorb), l.rgb);
                        coverage += (1. - coverage) * l.cover;
                    }
                    // AA>1 already unpremultiplies in the native resolve. AA1 emits straight RGB.
                    if transparent && aa == 1 && coverage > 1e-6 {
                        col = scale(col, 1. / coverage);
                    }
                    *pixel = col;
                    alpha[ly * g.w + x] = coverage;
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Layer {
    t: f32,
    absorb: f32,
    cover: f32,
    rgb: V,
}

/// Closest-approach quadratic form is numerically preferable to subtracting two
/// large squared distances (small sparks can be far from the camera).
fn sphere_at(o: V, d: V, c: V, r: f32) -> Option<(f32, f32)> {
    let q = sub(o, c);
    let mid = -dot(q, d);
    let p = add(q, scale(d, mid));
    let h = r * r - dot(p, p);
    if h <= 0. {
        None
    } else {
        let h = h.sqrt();
        Some((mid - h, mid + h))
    }
}
fn ellipsoid_at(o: V, d: V, c: V, r: V) -> Option<(f32, f32)> {
    let q: V = std::array::from_fn(|i| (o[i] - c[i]) / r[i]);
    let dv: V = std::array::from_fn(|i| d[i] / r[i]);
    let a = dot(dv, dv);
    let mid = -dot(q, dv) / a;
    let close = add(q, scale(dv, mid));
    let h = (1. - dot(close, close)) / a;
    if h <= 0. {
        None
    } else {
        let h = h.sqrt();
        Some((mid - h, mid + h))
    }
}

/// A finite capsule is the union of its finite cylinder and two spheres. The
/// union is convex; the extrema of the intersecting pieces bound one interval.
fn capsule_at(o: V, d: V, a: V, b: V, r: f32) -> Option<(f32, f32)> {
    let ab = sub(b, a);
    let len = dot(ab, ab).sqrt();
    if len < 1e-7 {
        return sphere_at(o, d, a, r);
    }
    let axis = scale(ab, 1. / len);
    let op = sub(o, a);
    let od = dot(op, axis);
    let dd = dot(d, axis);
    let q = sub(op, scale(axis, od));
    let dv = sub(d, scale(axis, dd));
    let k = dot(dv, dv);
    let radial = if k > 1e-12 {
        let mid = -dot(q, dv) / k;
        let nearest = add(q, scale(dv, mid));
        let h = (r * r - dot(nearest, nearest)) / k;
        (h > 0.).then(|| {
            let h = h.sqrt();
            (mid - h, mid + h)
        })
    } else {
        (dot(q, q) < r * r).then_some((f32::NEG_INFINITY, f32::INFINITY))
    };
    let axial = if dd.abs() > 1e-8 {
        let (x, y) = (-od / dd, (len - od) / dd);
        Some((x.min(y), x.max(y)))
    } else {
        (0.0..=len)
            .contains(&od)
            .then_some((f32::NEG_INFINITY, f32::INFINITY))
    };
    let cyl = radial.zip(axial).and_then(|(x, y)| {
        let t = (x.0.max(y.0), x.1.min(y.1));
        (t.0 < t.1).then_some(t)
    });
    [sphere_at(o, d, a, r), sphere_at(o, d, b, r), cyl]
        .into_iter()
        .flatten()
        .reduce(|x, y| (x.0.min(y.0), x.1.max(y.1)))
}

fn sample(p: VfxPrimitive, o: V, d: V, first: f32, last: f32, out: &mut Vec<Layer>) {
    let (span, steps) = match p {
        VfxPrimitive::Glow { center, radius, .. } => {
            (sphere_at(o, d, center, radius), EMISSION_STEPS)
        }
        VfxPrimitive::Streak { a, b, radius, .. } => {
            (capsule_at(o, d, a, b, radius), EMISSION_STEPS)
        }
        VfxPrimitive::Smoke { center, radii, .. } => {
            (ellipsoid_at(o, d, center, radii), SMOKE_STEPS)
        }
    };
    let Some((enter, exit)) = span else {
        return;
    };
    if exit <= first || enter >= last {
        return;
    }
    let size = (exit - enter) / steps as f32;
    // Anchor quadrature cells to the whole volume. A moving foreground surface
    // shortens the last visible cell; it cannot redistribute samples in front.
    for i in 0..steps {
        let lo = (enter + i as f32 * size).max(first);
        let hi = (enter + (i + 1) as f32 * size).min(last);
        let dt = hi - lo;
        if dt <= 0. {
            continue;
        }
        let t = (lo + hi) * 0.5;
        let pt = add(o, scale(d, t));
        match p {
            VfxPrimitive::Smoke {
                center,
                radii,
                color,
                density,
                seed,
                phase,
            } => {
                let q: V = std::array::from_fn(|j| (pt[j] - center[j]) / radii[j]);
                let edge = (1. - dot(q, q)).max(0.);
                let flow = [
                    2.4 * q[0] + 0.38 * q[1] + 0.19 * phase,
                    2.1 * q[1] - 0.33 * phase,
                    2.4 * q[2] + 0.22 * q[0] + 0.11 * phase,
                ];
                let n = fbm3(flow, 2, seed);
                let w = edge * (0.12 + 1.6 * smoothstep(0.29, 0.76, n));
                let a = -(-density * w * dt).exp_m1();
                if a <= 0. {
                    continue;
                }
                let light = 0.62 + 0.2 * q[1] + 0.32 * n;
                out.push(Layer {
                    t,
                    absorb: a,
                    cover: a,
                    rgb: scale(color, a * light),
                });
            }
            VfxPrimitive::Glow {
                center: a,
                radius,
                color,
                intensity,
            }
            | VfxPrimitive::Streak {
                a,
                radius,
                color,
                intensity,
                ..
            } => {
                let v = match p {
                    VfxPrimitive::Streak { b, .. } => {
                        let ab = sub(b, a);
                        let u = (dot(sub(pt, a), ab) / dot(ab, ab).max(1e-15)).clamp(0., 1.);
                        sub(pt, add(a, scale(ab, u)))
                    }
                    _ => sub(pt, a),
                };
                let q = (1. - dot(v, v) / (radius * radius)).max(0.);
                let weight = intensity * (dt / radius) * (0.18 * q + 0.82 * q.powi(4));
                if weight <= 0. {
                    continue;
                }
                let rgb = scale(color, weight);
                let cover = -(-rgb[0].max(rgb[1]).max(rgb[2])).exp_m1();
                out.push(Layer {
                    t,
                    absorb: 0.,
                    cover,
                    rgb,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster::{
        default_material, render, render_with_material_textures_and_vfx, tests::default_opts,
        Frame, MeshIn,
    };
    use crate::texture::MaterialTextureOptions;

    fn camera() -> CameraIn {
        CameraIn {
            eye: [0., 0., 4.],
            target: [0., 0., 0.],
            up: [0., 1., 0.],
            fov_y_deg: 48.,
            near: 0.1,
            far: 12.,
        }
    }
    fn fixture(
        p: &[V; 4],
        cam: &CameraIn,
        opts: &RenderOpts,
        fx: &[VfxPrimitive],
        wall: bool,
    ) -> Frame {
        let normals = [[0., 0., 1.]; 4];
        let faces = [0, 1, 2, 2, 3, 0];
        let mesh = MeshIn {
            positions: p,
            normals: &normals,
            uvs: None,
            colors: None,
            indices: &faces,
            material: 0,
        };
        let mesh_slice = std::slice::from_ref(&mesh);
        let meshes = if wall { mesh_slice } else { &[] };
        let m = default_material();
        render_with_material_textures_and_vfx(
            meshes,
            &[m],
            &[],
            cam,
            opts,
            MaterialTextureOptions::default(),
            fx,
        )
        .expect("native raster")
        .frame
    }
    fn quad(xlo: f32, xhi: f32, ylo: f32, yhi: f32, z: f32) -> [V; 4] {
        [[xlo, ylo, z], [xhi, ylo, z], [xhi, yhi, z], [xlo, yhi, z]]
    }
    fn kinds() -> [VfxPrimitive; 3] {
        [
            VfxPrimitive::Glow {
                center: [0.; 3],
                radius: 0.48,
                color: [1., 0.01, 0.003],
                intensity: 1.8,
            },
            VfxPrimitive::Streak {
                a: [-0.4, -0.1, 0.],
                b: [0.4, 0.1, 0.],
                radius: 0.24,
                color: [1., 0.05, 0.],
                intensity: 1.8,
            },
            VfxPrimitive::Smoke {
                center: [0.; 3],
                radii: [0.54, 0.44, 0.4],
                color: [1., 0.22, 0.04],
                density: 7.,
                seed: 129,
                phase: 0.27,
            },
        ]
    }
    #[test]
    fn each_family_is_occluded_by_real_triangles_but_visible_in_the_aperture() {
        let c = camera();
        let opts = default_opts(72, 72);
        let p = quad(-3., 0., -3., 3., 1.0);
        let full = quad(-3., 3., -3., 3., 1.0);
        let base = fixture(&p, &c, &opts, &[], true);
        let all_wall = fixture(&full, &c, &opts, &[], true);
        for prim in kinds() {
            let fx = fixture(&p, &c, &opts, &[prim], true);
            assert_eq!(base.object_id, fx.object_id);
            assert_eq!(base.depth, fx.depth);
            let mut open = 0;
            let mut wall = 0;
            for i in 0..(opts.width * opts.height) {
                if base.rgba[i * 4..i * 4 + 4] != fx.rgba[i * 4..i * 4 + 4] {
                    if base.object_id[i] == 0 {
                        open += 1;
                    } else {
                        wall += 1;
                    }
                }
            }
            assert!(open >= 45, "{prim:?}: {open} visible pixels");
            assert_eq!(wall, 0, "{prim:?}");
            assert_eq!(
                all_wall.rgba,
                fixture(&full, &c, &opts, &[prim], true).rgba,
                "no one-pixel leak from fully hidden {prim:?}"
            );
        }
    }
    #[test]
    fn opaque_surface_inside_effect_shortens_its_contribution_not_just_its_center() {
        let opts = default_opts(65, 65);
        let c = camera();
        let center = (32 * 65 + 32) * 4;
        for prim in kinds() {
            let delta = |z| {
                let q = quad(-3., 3., -3., 3., z);
                let a = fixture(&q, &c, &opts, &[], true);
                let b = fixture(&q, &c, &opts, &[prim], true);
                i32::from(b.rgba[center]) - i32::from(a.rgba[center])
            };
            let visible = delta(-0.7);
            let bisected = delta(0.0);
            let hidden = delta(0.7);
            assert_eq!(hidden, 0);
            assert!(
                bisected > 5 && visible > bisected + 3,
                "{prim:?} central red deltas: {hidden},{bisected},{visible}"
            );
        }
    }
    fn centroid(vals: impl Iterator<Item = (usize, f32)>, w: usize) -> (f32, f32) {
        let (mut x, mut y, mut k) = (0., 0., 0.);
        for (i, a) in vals {
            x += ((i % w) as f32 + 0.5) * a;
            y += ((i / w) as f32 + 0.5) * a;
            k += a;
        }
        assert!(k > 0.);
        (x / k, y / k)
    }
    #[test]
    fn moving_and_rolled_perspective_views_register_with_an_independent_mesh_marker() {
        let opts = default_opts(96, 72);
        let p = [0.67, 0.4, -0.35];
        let q = quad(p[0] - 0.13, p[0] + 0.13, p[1] - 0.13, p[1] + 0.13, p[2]);
        let fx = VfxPrimitive::Glow {
            center: p,
            radius: 0.18,
            color: [1., 0., 0.],
            intensity: 2.,
        };
        let mut seen = Vec::new();
        for c in [
            camera(),
            CameraIn {
                eye: [2.2, 1.1, 3.5],
                target: [-0.15, 0.1, 0.0],
                up: [0.62, 0.78, -0.08],
                ..camera()
            },
        ] {
            let no = fixture(&q, &c, &opts, &[], false);
            let light = fixture(&q, &c, &opts, &[fx], false);
            let marker = fixture(&q, &c, &opts, &[], true);
            let a = centroid(
                marker
                    .object_id
                    .iter()
                    .enumerate()
                    .map(|(i, &id)| (i, (id != 0) as i32 as f32)),
                opts.width,
            );
            let b = centroid(
                light
                    .rgba
                    .chunks_exact(4)
                    .zip(no.rgba.chunks_exact(4))
                    .enumerate()
                    .map(|(i, (x, y))| (i, x[0].saturating_sub(y[0]) as f32)),
                opts.width,
            );
            assert!(
                (a.0 - b.0).hypot(a.1 - b.1) < 1.0,
                "raster marker {a:?}, world glow {b:?}"
            );
            seen.push(b);
        }
        assert!((seen[0].0 - seen[1].0).hypot(seen[0].1 - seen[1].1) > 3.);
    }
    #[test]
    fn smoke_in_front_absorbs_emission_smoke_behind_does_not_and_order_is_deterministic() {
        let opts = default_opts(65, 65);
        let c = camera();
        let q = quad(-2., 2., -2., 2., -1.2);
        let a = kinds()[0];
        let smoke = |z| VfxPrimitive::Smoke {
            center: [0., 0., z],
            radii: [0.6, 0.6, 0.3],
            color: [0.; 3],
            density: 18.,
            phase: 0.25,
            seed: 42,
        };
        let front = smoke(0.8);
        let back = smoke(-0.8);
        let mid = (32 * 65 + 32) * 4;
        let f = fixture(&q, &c, &opts, &[a, front], true);
        let b = fixture(&q, &c, &opts, &[a, back], true);
        let just = fixture(&q, &c, &opts, &[a], true);
        assert!(i32::from(b.rgba[mid]) > i32::from(f.rgba[mid]) + 65);
        assert!(b.rgba[mid].abs_diff(just.rgba[mid]) < 8);
        assert_eq!(f.rgba, fixture(&q, &c, &opts, &[front, a], true).rgba);
        assert_eq!(f.rgba, fixture(&q, &c, &opts, &[a, front], true).rgba);
    }
    #[test]
    fn empty_zero_gain_offscreen_and_outside_camera_clips_are_bit_exact_noops() {
        let mut opts = default_opts(65, 65);
        opts.aa = 2;
        let c = camera();
        let q = quad(-2., 2., -2., 2., 0.);
        let normal = [[0., 0., 1.]; 4];
        let ind = [0, 1, 2, 2, 3, 0];
        let mesh = MeshIn {
            positions: &q,
            normals: &normal,
            uvs: None,
            colors: None,
            indices: &ind,
            material: 0,
        };
        let old = render(&[mesh], &[default_material()], &[], &c, &opts);
        let unchanged = |center: V, radius: f32, intensity: f32| VfxPrimitive::Glow {
            center,
            radius,
            color: [1., 1., 1.],
            intensity,
        };
        let inert = [
            unchanged([0., 0., 1.], 0.55, 0.),
            unchanged([50., 0., 1.], 0.4, 12.),
            unchanged([0., 0., 3.96], 0.01, 8.),
            unchanged([0., 0., -12.], 0.3, 8.),
        ];
        assert_eq!(old, fixture(&q, &c, &opts, &[], true));
        assert_eq!(old, fixture(&q, &c, &opts, &inert, true));
    }
    #[test]
    fn primitive_budget_projected_work_and_nonfinite_inputs_fail_before_raster() {
        let opts = default_opts(192, 192);
        let c = camera();
        let huge = VfxPrimitive::Smoke {
            center: [0.; 3],
            radii: [16.; 3],
            color: [0.22; 3],
            density: 2.,
            seed: 1,
            phase: 0.,
        };
        assert!(Pass::prepare(&c, &opts, &vec![huge; MAX_PRIMITIVES + 1])
            .err()
            .unwrap()
            .contains("E_VFX_BUDGET"));
        assert!(Pass::prepare(&c, &opts, &vec![huge; 200])
            .err()
            .unwrap()
            .contains("E_VFX_RASTER_BUDGET"));
        let bad = VfxPrimitive::Glow {
            center: [400., 0., 0.],
            radius: f32::NAN,
            color: [1.; 3],
            intensity: 3.,
        };
        assert!(Pass::prepare(&c, &opts, &[bad])
            .err()
            .unwrap()
            .contains("E_VFX_PRIMITIVE"));
    }
    #[test]
    fn intervals_cover_degenerate_parallel_and_transverse_capsules_and_camera_inside() {
        let o = [0.; 3];
        let d = [0., 0., -1.];
        let a = [0., 0., -2.];
        let b = [0., 0., -4.];
        assert_eq!(capsule_at(o, d, a, a, 0.25), Some((1.75, 2.25)));
        assert_eq!(capsule_at(o, d, a, b, 0.25), Some((1.75, 4.25)));
        assert_eq!(
            capsule_at(o, d, [-1., 0., -3.], [1., 0., -3.], 0.25),
            Some((2.75, 3.25))
        );
        assert!(capsule_at(o, d, [1., 1., -2.], [1., 1., -4.], 0.25).is_none());
        let mut layers = Vec::new();
        sample(
            VfxPrimitive::Smoke {
                center: o,
                radii: [1.; 3],
                color: [1.; 3],
                density: 2.,
                seed: 1,
                phase: 0.,
            },
            o,
            d,
            0.1,
            0.4,
            &mut layers,
        );
        assert!(!layers.is_empty() && layers.iter().all(|x| x.t >= 0.1 && x.t <= 0.4));
    }
    #[test]
    fn film_transparency_has_local_coverage_never_a_full_frame_overlay() {
        for aa in [1, 2] {
            let mut opts = default_opts(48, 48);
            opts.aa = aa;
            opts.film_transparent = true;
            for fx in kinds() {
                let f = fixture(&quad(0., 1., 0., 1., 0.), &camera(), &opts, &[fx], false);
                let alphas: Vec<_> = f.rgba.chunks_exact(4).map(|p| p[3]).collect();
                assert_eq!(alphas[0], 0);
                assert!(alphas.iter().any(|&a| a > 20 && a < 255));
                assert!(alphas[24 * 48 + 24] > 20);
            }
        }
    }
}
