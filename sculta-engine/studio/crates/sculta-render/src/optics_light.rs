//! Opt-in linear-HDR lighting for the standard raster material pass.
//!
//! A finite sun samples the visible solid angle of a spherical cap, using actual
//! geometry (including offscreen blockers). A thin-sheet lobe attenuates by *authored*
//! thickness with a geometric chord minimum on a closed mesh, not lateral diffusion,
//! tissue transport or a BSSRDF. Low sun sample counts can show discrete penumbra levels.
//! The rim is lit, directional and view dependent, unlike emissive AtmoRim.
//! All shadow casters here are opaque triangles, as in the legacy shadow maps.

use super::{add, cross, dot, light_dir_rad, normalize, scale, sub, LightIn, LightShadow, MeshIn};
use crate::pt::accel::{Blas, Instance, PtTri, Ray, Tlas};
use std::{
    collections::HashMap,
    f32::consts::{FRAC_1_PI, PI},
};

type V3 = [f32; 3];

/// Controls for the optional native raster light pass. A zero solar radius uses
/// the original directional PCF; it does not mean a one-ray replacement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LightOpts {
    /// Angular *radius*, not diameter, in degrees. Zero keeps the existing shadow map.
    pub sun_radius_deg: f32,
    /// Deterministic samples per finite sun, 4 through 64 inclusive.
    pub sun_samples: u32,
    pub scatter: Option<ScatterOpts>,
    pub rim: Option<RimOpts>,
}

impl Default for LightOpts {
    fn default() -> Self {
        Self {
            sun_radius_deg: 0.0,
            sun_samples: 16,
            scatter: None,
            rim: None,
        }
    }
}

/// Approximate back-illuminated thin material, selected by raster material index.
/// Thickness is in scene units, also the mean-free-path units of the approximate
/// exponential attenuation. It does not control which blockers rays are allowed
/// to traverse. A geometrically thick object cannot act like a zero-thickness film.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScatterOpts {
    pub material_id: usize,
    pub strength: f32,
    pub thickness: f32,
    /// Linear RGB scattering tint, not sRGB bytes.
    pub color: V3,
}

/// An artistic direct-light silhouette lobe (not self-emission).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RimOpts {
    pub material_id: usize,
    pub strength: f32,
    pub power: f32,
    pub color: V3,
}

const MAX_TRIS: usize = 500_000;
const MAX_MESHES: usize = 65_535;
const MAX_LIGHTS: usize = 128;
const MAX_SCATTER_COMPONENTS: usize = 4096;

impl LightOpts {
    /// Check numeric controls without building an acceleration structure.
    pub fn validate(&self) -> Result<(), String> {
        fn bounded(x: f32, a: f32, b: f32) -> bool {
            x.is_finite() && (a..=b).contains(&x)
        }
        fn tint(c: V3) -> bool {
            c.iter().all(|&v| bounded(v, 0.0, 1.0))
        }
        if !bounded(self.sun_radius_deg, 0.0, 30.0) {
            return Err("sun radius must be finite and in 0..=30 degrees".into());
        }
        if !(4..=64).contains(&self.sun_samples) {
            return Err("sun samples must be in 4..=64".into());
        }
        if let Some(s) = self.scatter {
            if !bounded(s.strength, 0.0, 4.0)
                || !bounded(s.thickness, 0.0, 100.0)
                || s.thickness == 0.0
                || !tint(s.color)
            {
                return Err(
                    "scatter requires strength 0..=4, thickness >0 through 100, linear RGB 0..=1"
                        .into(),
                );
            }
        }
        if let Some(r) = self.rim {
            if !bounded(r.strength, 0.0, 4.0) || !bounded(r.power, 0.25, 16.0) || !tint(r.color) {
                return Err(
                    "rim requires strength 0..=4, power 0.25..=16, linear RGB 0..=1".into(),
                );
            }
        }
        Ok(())
    }

    pub fn enabled(&self) -> bool {
        self.sun_radius_deg > 0.0
            || self.scatter.is_some_and(|s| s.strength > 0.0)
            || self.rim.is_some_and(|r| r.strength > 0.0)
    }
}

/// One frame-local world-space cache, immutable during all raster worker threads.
pub(super) struct LightPass {
    opts: LightOpts,
    /// Per-light directions covering a uniform-solid-angle cap; empty = no soft sun.
    caps: Vec<Vec<V3>>,
    scene: Option<Tlas>,
    /// Raster object ID to (first private component tag, count).
    groups: Vec<(u32, u32)>,
}

fn frame_directions(axis: V3, radius_deg: f32, samples: u32) -> Vec<V3> {
    let tangent = normalize(cross(
        axis,
        if axis[1].abs() < 0.85 {
            [0.0, 1.0, 0.0]
        } else {
            [1.0, 0.0, 0.0]
        },
    ));
    let bitangent = cross(axis, tangent);
    let half_sin = (0.5 * radius_deg.to_radians()).sin();
    let pairs = samples / 2;
    let mut dirs = Vec::with_capacity(samples as usize);
    if samples % 2 == 1 {
        dirs.push(axis);
    }
    // Antipodal pairs cancel first-order directional bias; fixed world basis
    // and no pixel/frame random numbers mean no screen-door grain or seed flicker.
    for i in 0..pairs {
        let u = ((samples % 2) as f32 + 2.0 * i as f32 + 1.0) / samples as f32;
        let s = half_sin * u.sqrt();
        let cos_theta = 1.0 - 2.0 * s * s;
        let sin_theta = 2.0 * s * (1.0 - s * s).sqrt();
        let phi = (i as f32 + 0.37) * PI * 0.618_034;
        let (sn, cs) = phi.sin_cos();
        let side = scale(add(scale(tangent, cs), scale(bitangent, sn)), sin_theta);
        let center = scale(axis, cos_theta);
        dirs.push(add(center, side));
        dirs.push(sub(center, side));
    }
    dirs
}

/// The native scene bridge deliberately duplicates vertices per face. Weld shared
/// geometric edges exactly (except signed zero) for this topology index; a lone
/// touching vertex, a flipped edge, or a nonmanifold/ambiguous edge is not a join.
/// This is built ONLY for the selected scattering material, not every soft shadow.
fn connected_shells(tris: Vec<PtTri>, remaining: usize) -> Result<Vec<Vec<PtTri>>, String> {
    let mut vertices: HashMap<[u32; 3], u32> = HashMap::new();
    let mut edges: Vec<(u64, u32)> = Vec::with_capacity(3 * tris.len());
    for (i, tri) in tris.iter().enumerate() {
        let mut ids = [0u32; 3];
        for (j, p) in tri.p.iter().enumerate() {
            let key = p.map(|v| if v == 0.0 { 0 } else { v.to_bits() });
            let next = vertices.len() as u32;
            ids[j] = *vertices.entry(key).or_insert(next);
        }
        for k in 0..3 {
            let (a, b) = (ids[k], ids[(k + 1) % 3]);
            if a == b {
                continue;
            }
            let key = ((a.min(b) as u64) << 32) | a.max(b) as u64;
            edges.push((key, (i as u32) * 2 + u32::from(a > b)));
        }
    }
    drop(vertices);
    edges.sort_unstable();
    let mut parent: Vec<u32> = (0..tris.len() as u32).collect();
    fn root(tree: &mut [u32], mut x: u32) -> u32 {
        while tree[x as usize] != x {
            let pp = tree[tree[x as usize] as usize];
            tree[x as usize] = pp;
            x = pp;
        }
        x
    }
    let mut i = 0;
    while i < edges.len() {
        let mut end = i + 1;
        while end < edges.len() && edges[end].0 == edges[i].0 {
            end += 1;
        }
        if end - i == 2 && ((edges[i].1 ^ edges[i + 1].1) & 1) == 1 {
            let a = root(&mut parent, edges[i].1 / 2);
            let b = root(&mut parent, edges[i + 1].1 / 2);
            if a != b {
                parent[a as usize] = b;
            }
        }
        i = end;
    }
    drop(edges);
    let mut root_group = vec![u32::MAX; tris.len()];
    let mut group_ids = Vec::with_capacity(tris.len());
    let mut counts: Vec<usize> = Vec::new();
    for i in 0..tris.len() {
        let r = root(&mut parent, i as u32) as usize;
        if root_group[r] == u32::MAX {
            if counts.len() >= remaining {
                return Err(format!(
                    "at most {MAX_SCATTER_COMPONENTS} connected shells in the scattering material"
                ));
            }
            root_group[r] = counts.len() as u32;
            counts.push(0);
        }
        group_ids.push(root_group[r]);
        counts[root_group[r] as usize] += 1;
    }
    if counts.len() == 1 {
        return Ok(vec![tris]);
    }
    let mut groups: Vec<Vec<PtTri>> = counts.into_iter().map(Vec::with_capacity).collect();
    for (group, tri) in group_ids.into_iter().zip(tris) {
        groups[group as usize].push(tri);
    }
    Ok(groups)
}

impl LightPass {
    pub(super) fn prepare(
        opts: &LightOpts,
        meshes: &[MeshIn<'_>],
        lights: &[LightIn],
    ) -> Result<Self, String> {
        opts.validate()?;
        for id in [
            opts.scatter.map(|s| s.material_id),
            opts.rim.map(|r| r.material_id),
        ]
        .into_iter()
        .flatten()
        {
            if !meshes
                .iter()
                .any(|m| m.material == id && !m.indices.is_empty())
            {
                return Err(format!(
                    "optical light material {id} has no mesh in this frame"
                ));
            }
        }
        if !opts.enabled() {
            return Ok(Self {
                opts: *opts,
                caps: Vec::new(),
                scene: None,
                groups: Vec::new(),
            });
        }
        if lights.len() > MAX_LIGHTS {
            return Err(format!(
                "optical light pass supports at most {MAX_LIGHTS} lights"
            ));
        }
        let mut caps = Vec::with_capacity(lights.len());
        for &light in lights {
            match light {
                LightIn::Sun { dir, .. } if opts.sun_radius_deg > 0.0 => {
                    let l2 = dot(dir, dir);
                    if !l2.is_finite() || l2 < 1.0e-12 {
                        return Err("finite sun needs a non-zero, finite direction".into());
                    }
                    caps.push(frame_directions(
                        normalize(dir),
                        opts.sun_radius_deg,
                        opts.sun_samples,
                    ));
                }
                _ => caps.push(Vec::new()),
            }
        }
        let need_coverage = !lights.is_empty()
            && (caps.iter().any(|v| !v.is_empty())
                || opts.scatter.is_some_and(|s| s.strength > 0.0));
        let mut groups = Vec::new();
        let scene = if need_coverage {
            if meshes.len() > MAX_MESHES {
                return Err(format!(
                    "optical light pass supports at most {MAX_MESHES} meshes"
                ));
            }
            let mut total = 0_usize;
            for m in meshes {
                if m.indices.len() % 3 != 0 {
                    return Err("incomplete triangle in optical shadow mesh".into());
                }
                total = total
                    .checked_add(m.indices.len() / 3)
                    .ok_or("optical triangle count overflow")?;
                if total > MAX_TRIS {
                    return Err(format!(
                        "optical light pass supports at most {MAX_TRIS} triangles"
                    ));
                }
            }
            groups.resize(meshes.len() + 1, (0, 0));
            let mut scattered = 0usize;
            let mut blases = Vec::new();
            let mut instances = Vec::new();
            for (mesh_num, m) in meshes.iter().enumerate() {
                if m.indices.is_empty() {
                    continue;
                }
                let mut tris = Vec::with_capacity(m.indices.len() / 3);
                for ix in m.indices.chunks_exact(3) {
                    let mut p = [[0.0; 3]; 3];
                    for j in 0..3 {
                        p[j] = *m.positions.get(ix[j] as usize).ok_or_else(|| {
                            format!("out-of-range shadow vertex in mesh {mesh_num}")
                        })?;
                        if !p[j].iter().all(|v| v.is_finite()) {
                            return Err(format!("non-finite shadow vertex in mesh {mesh_num}"));
                        }
                    }
                    tris.push(PtTri {
                        p,
                        n: [[0.0, 0.0, 1.0]; 3],
                        uv: [[0.0; 2]; 3],
                        has_uv: false,
                    });
                }
                let components = if opts
                    .scatter
                    .is_some_and(|s| s.strength > 0.0 && s.material_id == m.material)
                {
                    let g = connected_shells(tris, MAX_SCATTER_COMPONENTS - scattered)?;
                    scattered += g.len();
                    g
                } else {
                    vec![tris]
                };
                let start = blases.len() as u32 + 1;
                groups[mesh_num + 1] = (start, components.len() as u32);
                for shell in components {
                    let blas_id = blases.len();
                    blases.push(Blas::build(shell));
                    // PT's any-hit filter receives a material tag. In this
                    // private acceleration structure it instead identifies an
                    // edge-connected receiver shell. Real materials are untouched.
                    instances.push(Instance::identity(blas_id, blas_id + 1, 0));
                }
            }
            Some(Tlas::build(blases, instances))
        } else {
            None
        };
        Ok(Self {
            opts: *opts,
            caps,
            scene,
            groups,
        })
    }

    /// Caller observes the renderer's shadows switch before replacing legacy.
    pub(super) fn has_soft_sun(&self, light_idx: usize) -> bool {
        self.scene.is_some() && self.caps.get(light_idx).is_some_and(|v| !v.is_empty())
    }

    pub(super) fn visibility(
        &self, light_idx: usize, pos: V3, n: V3, legacy: impl FnOnce() -> f32,
    ) -> f32 {
        let Some(dirs) = self.caps.get(light_idx).filter(|v| !v.is_empty()) else {
            return legacy();
        };
        let Some(scene) = &self.scene else {
            return legacy();
        };
        let mut open = 0u32;
        for &dir in dirs {
            let (ray, bias) = source_ray(pos, n, dir);
            open += u32::from(!scene.occluded(&ray, bias, f32::INFINITY, 0.0));
        }
        open as f32 / dirs.len() as f32
    }

    /// The common one-shell case is O(1). Only a disconnected receiver needs
    /// a tiny local surface query, amortized across all lights at that sample.
    /// In ambiguous coincident geometry fail closed instead of choosing a layer.
    fn receiver_tag(&self, owner: u32, pos: V3, n: V3, view: V3) -> Option<u32> {
        let &(start, count) = self.groups.get(owner as usize)?;
        if count == 0 {
            return None;
        }
        if count == 1 {
            return Some(start);
        }
        let scene = self.scene.as_ref()?;
        let eps = ray_bias(pos);
        for axis in [n, view] {
            let ray = Ray {
                origin: add(pos, scale(axis, 8.0 * eps)),
                dir: scale(axis, -1.0),
            };
            let (near, far) = (6.0 * eps, 10.0 * eps);
            let Some(hit) = scene.intersect(&ray, near, far, 0.0) else {
                continue;
            };
            let key = hit.mat_id as u32;
            if key >= start && key - start < count {
                if scene.occluded_filtered(&ray, near, far, 0.0, &|other, _| {
                    other >= start && other - start < count && other != key
                }) {
                    return None;
                }
                return Some(key);
            }
        }
        None
    }

    /// Exit the receiver exactly once, rather than using authored thickness as a
    /// ray skip distance. An outside object (even with the same real material)
    /// or a second layer of the receiver blocks the light. The first exiting
    /// back face supplies a minimum physical transmission path; an open sheet
    /// with no second intersection instead uses authored thickness alone.
    fn shell_chord(&self, owner: u32, ray: &Ray, bias: f32, distance: f32) -> Option<f32> {
        let Some(scene) = &self.scene else {
            return Some(0.0);
        };
        let far = distance - 3.0 * bias;
        if far <= bias {
            return Some(0.0);
        }
        let Some(first) = scene.intersect(ray, bias, far, 0.0) else {
            return Some(0.0);
        };
        if first.mat_id != owner as usize || first.front_face {
            return None;
        }
        let exit_eps = (4.0 * bias).max(4.0 * f32::EPSILON * first.t);
        let after_exit = first.t + exit_eps;
        // A foreign face touching the exit may share its nearest-hit depth.
        // Check this small tolerance band explicitly before skipping it.
        if scene.occluded_filtered(
            ray,
            (first.t - exit_eps).max(bias),
            far.min(after_exit),
            0.0,
            &|tag, _| tag != owner,
        ) {
            return None;
        }
        if after_exit < far && scene.occluded(ray, after_exit, far, 0.0) {
            return None;
        }
        Some(first.t)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn add_surface(
        &self,
        id: usize,
        object_id: u32,
        pos: V3,
        n: V3,
        view: V3,
        lights: &[LightIn],
        shadows: &[LightShadow],
        rgb: &mut V3,
    ) {
        let scatter = self
            .opts
            .scatter
            .filter(|s| s.material_id == id && s.strength > 0.0);
        let rim = self
            .opts
            .rim
            .filter(|r| r.material_id == id && r.strength > 0.0);
        if scatter.is_none() && rim.is_none() {
            return;
        }
        let mut receiver = None;
        let ndv = dot(n, view);
        let n = if ndv < 0.0 { scale(n, -1.0) } else { n };
        let edge = rim.map_or(0.0, |r| {
            r.strength * (1.0 - ndv.abs().clamp(0.0, 1.0)).powf(r.power)
        });
        for (li, source) in lights.iter().enumerate() {
            let (center, rad) = light_dir_rad(source, pos);
            if rad.iter().all(|&v| v == 0.0) {
                continue;
            }
            let distance = match *source {
                LightIn::Sun { .. } => f32::INFINITY,
                LightIn::Point { pos: lamp, .. } | LightIn::Spot { pos: lamp, .. } => {
                    let d = sub(lamp, pos);
                    dot(d, d).sqrt()
                }
            };
            let sh = shadows.get(li);
            let test_shadow = sh.is_some_and(|m| !matches!(m, LightShadow::None));
            let cap = self.caps.get(li).filter(|x| !x.is_empty());
            let dirs: &[V3] = cap.map_or_else(|| std::slice::from_ref(&center), |d| d.as_slice());
            let inv_samples = 1.0 / dirs.len() as f32;
            for &dir in dirs {
                let ndl = dot(n, dir).clamp(-1.0, 1.0);
                if ndl < 0.0 {
                    if let Some(s) = scatter {
                        let through = -ndl;
                        // Slant path through a plane-parallel authored sheet.
                        let authored = s.thickness / through;
                        // exp(-104) underflows to zero in f32. No ray could
                        // increase this term because geometry can only dim it.
                        if authored >= 104.0 {
                            continue;
                        }
                        let chord = if test_shadow {
                            let (ray, bias) = source_ray(pos, n, dir);
                            let Some(tag) = *receiver
                                .get_or_insert_with(|| self.receiver_tag(object_id, pos, n, view))
                            else {
                                continue;
                            };
                            let Some(chord) = self.shell_chord(tag, &ray, bias, distance) else {
                                continue;
                            };
                            chord
                        } else {
                            0.0
                        };
                        let trans = (-authored.max(chord)).exp();
                        let amp = s.strength * FRAC_1_PI * through * trans * inv_samples;
                        for c in 0..3 {
                            rgb[c] += s.color[c] * rad[c] * amp;
                        }
                    }
                } else if edge > 0.0 && ndl > 0.0 {
                    if let Some(r) = rim {
                        // A rim light must point at this side of the surface and
                        // be separated from the viewing direction. A camera flash
                        // or an unlit ambient pass cannot add this lobe.
                        let behind_view = 0.5 * (1.0 - dot(view, dir).clamp(-1.0, 1.0));
                        let visibility = if !test_shadow {
                            1.0
                        } else if cap.is_some() {
                            let (ray, bias) = source_ray(pos, n, dir);
                            if self
                                .scene
                                .as_ref()
                                .is_some_and(|s| s.occluded(&ray, bias, f32::INFINITY, 0.0))
                            {
                                0.0
                            } else {
                                1.0
                            }
                        } else {
                            sh.map_or(1.0, |s| s.visibility(pos, n))
                        };
                        let amp = edge * ndl * behind_view * visibility * inv_samples;
                        for c in 0..3 {
                            rgb[c] += r.color[c] * rad[c] * amp;
                        }
                    }
                }
            }
        }
    }
}

/// Normal plus ray offset, bounded by floating-point position precision; no
/// scene-wide bias derived from a distant object or background plane.
fn ray_bias(p: V3) -> f32 {
    let max_abs = p[0].abs().max(p[1].abs()).max(p[2].abs());
    (max_abs * (4.0 * f32::EPSILON)).max(2.0e-5)
}
fn source_ray(p: V3, n: V3, dir: V3) -> (Ray, f32) {
    let bias = ray_bias(p);
    let side = if dot(n, dir) < 0.0 { -bias } else { bias };
    (
        Ray {
            origin: add(add(p, scale(n, side)), scale(dir, bias)),
            dir,
        },
        bias,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shadow::build_dir_shadow;
    const IDX: [u32; 6] = [0, 1, 2, 0, 2, 3];
    const ID: usize = 7;
    const N: V3 = [0., 0., 1.];

    fn mesh<'a>(p: &'a [V3], ix: &'a [u32], material: usize) -> MeshIn<'a> {
        MeshIn {
            positions: p,
            normals: &[],
            uvs: None,
            colors: None,
            indices: ix,
            material,
        }
    }
    fn sun(dir: V3) -> LightIn {
        LightIn::Sun {
            dir,
            color: [1.; 3],
            intensity: 1.,
        }
    }
    fn rect_z(z: f32) -> [V3; 4] {
        [[-2., -2., z], [2., -2., z], [2., 2., z], [-2., 2., z]]
    }
    fn partials(height: f32, radius: f32) -> (usize, f32, f32, f32) {
        let q = [
            [-4., height, -4.],
            [0., height, -4.],
            [0., height, 4.],
            [-4., height, 4.],
        ];
        let opts = LightOpts {
            sun_radius_deg: radius,
            sun_samples: 32,
            ..Default::default()
        };
        let pass = LightPass::prepare(&opts, &[mesh(&q, &IDX, 0)], &[sun([0., 1., 0.])]).unwrap();
        let vis = |x| pass.visibility(0, [x, 0., 0.], [0., 1., 0.], || 0.123);
        let partial = (-160..=160)
            .map(|i| vis(i as f32 / 100.))
            .filter(|&v| v > 0.0 && v < 1.0)
            .count();
        (partial, vis(-1.25), vis(0.), vis(1.25))
    }
    #[test]
    fn true_penumbra_widens_with_receiver_gap_and_emitter_angle() {
        let contact = partials(0.18, 12.);
        let far = partials(2.5, 12.);
        let small_sun = partials(2.5, 2.);
        eprintln!(
            "partial visibility grid samples at 0.01 units: contact={}, distant={}, small sun={}",
            contact.0, far.0, small_sun.0
        );
        assert_eq!((far.1, far.2, far.3), (0., 0.5, 1.), "{far:?}");
        assert!(contact.0 > 0 && far.0 > 7*contact.0 && far.0 > 4*small_sun.0,
            "partly illuminated samples per distance sweep; contact={contact:?}, far={far:?}, small_sun={small_sun:?}");
        assert_eq!(partials(2.5, 12.), far);
    }

    #[test]
    fn inactive_and_unrelated_types_preserve_legacy_bits() {
        let p = rect_z(0.0);
        let m = mesh(&p, &IDX, 0);
        let lights = [
            sun(N),
            LightIn::Point {
                pos: [0., 0., 2.],
                color: [1.; 3],
                intensity: 1.,
            },
        ];
        let old = 0.324_570_95_f32;
        let off = LightPass::prepare(&LightOpts::default(), &[m], &lights).unwrap();
        assert!(off.scene.is_none());
        assert_eq!(off.visibility(0, [0.; 3], N, || old).to_bits(), old.to_bits());
        let on = LightPass::prepare(
            &LightOpts {
                sun_radius_deg: 2.,
                ..Default::default()
            },
            &[m],
            &lights,
        )
        .unwrap();
        assert_eq!(on.visibility(1, [0.; 3], N, || old).to_bits(), old.to_bits());
        assert_eq!(
            on.visibility(0, [0.; 3], N, || panic!("unused stock visibility called")),
            1.,
            "receiver does not shadow itself"
        );
    }
    #[test]
    fn spherical_cap_is_bounded_symmetric_and_deterministic_including_odd_counts() {
        let axis = normalize([0.3, 0.7, 0.6]);
        for count in [4, 5, 16, 39, 64] {
            let dirs = frame_directions(axis, 14., count);
            assert_eq!(dirs.len(), count as usize);
            assert_eq!(dirs, frame_directions(axis, 14., count));
            let mut sum = [0.; 3];
            for dir in dirs {
                assert!((dot(dir, dir) - 1.).abs() < 0.0001);
                assert!(dot(dir, axis) >= 14.0_f32.to_radians().cos());
                sum = add(sum, dir);
            }
            assert!(dot(normalize(sum), axis) > 0.99999);
        }
    }

    fn scatter_opts(thickness: f32) -> LightOpts {
        LightOpts {
            scatter: Some(ScatterOpts {
                material_id: ID,
                strength: 1.,
                thickness,
                color: [1., 0.25, 0.],
            }),
            ..Default::default()
        }
    }
    /// A directional map acts only as the render's "shadows on" flag for this
    /// lobe; actual transmission blockers below are traversed in the TLAS.
    fn on_shadow() -> LightShadow {
        LightShadow::Dir(build_dir_shadow(&rect_z(0.), &IDX, N, 8))
    }
    fn result(
        pass: &LightPass,
        id: usize,
        normal: V3,
        view: V3,
        lights: &[LightIn],
        shadows: &[LightShadow],
    ) -> V3 {
        let mut rgb = [0.; 3];
        pass.add_surface(id, 1, [0.; 3], normal, view, lights, shadows, &mut rgb);
        rgb
    }
    #[test]
    fn thin_scatter_is_tinted_backlit_and_thickness_sensitive_not_emissive() {
        let p = rect_z(0.);
        let m = mesh(&p, &IDX, ID);
        let back = [sun([0., 0., -1.])];
        let thin = LightPass::prepare(&scatter_opts(0.1), &[m], &back).unwrap();
        let thick = LightPass::prepare(&scatter_opts(1.2), &[m], &back).unwrap();
        let s = [on_shadow()];
        let a = result(&thin, ID, N, N, &back, &s);
        let b = result(&thick, ID, N, N, &back, &s);
        assert!(a[0] > b[0] * 2.9 && a[1] > 0.0);
        assert_eq!(a[1], a[0] * 0.25);
        assert_eq!(a[2], 0.);
        assert_eq!(
            result(&thin, ID, N, N, &[sun(N)], &s),
            [0.; 3],
            "front light is not transmission"
        );
        assert_eq!(result(&thin, ID, N, N, &[], &[]), [0.; 3]);
        assert_eq!(result(&thin, ID + 1, N, N, &back, &s), [0.; 3]);
    }
    #[test]
    fn thin_scatter_distinguishes_own_shell_and_same_material_foreign_blocker() {
        let mut skin = rect_z(0.).to_vec();
        skin.extend_from_slice(&rect_z(-0.09));
        // A physically connected closed shell, including all four side walls.
        let both_ix = [
            0, 1, 2, 0, 2, 3, 4, 6, 5, 4, 7, 6, 0, 4, 5, 0, 5, 1, 1, 5, 6, 1, 6, 2, 2, 6, 7, 2, 7,
            3, 3, 7, 4, 3, 4, 0,
        ];
        let carrier = mesh(&skin, &both_ix, ID);
        let back = [sun([0., 0., -1.])];
        let shadows = [on_shadow()];
        let thin = LightPass::prepare(&scatter_opts(0.1), &[carrier], &back).unwrap();
        let clear = result(&thin, ID, N, N, &back, &shadows);
        assert!(clear[0] > 0.25);
        // Reducing the authored thickness may not extinguish a closed shell:
        // the physical .09 chord sets an attenuation floor, not an occlusion cutoff.
        let thinner = LightPass::prepare(&scatter_opts(0.04), &[carrier], &back).unwrap();
        let thinnest = LightPass::prepare(&scatter_opts(0.02), &[carrier], &back).unwrap();
        let actual = result(&thinner, ID, N, N, &back, &shadows);
        assert!(actual[0] >= clear[0]);
        assert_eq!(actual, result(&thinnest, ID, N, N, &back, &shadows));
        let thicker = LightPass::prepare(&scatter_opts(1.6), &[carrier], &back).unwrap();
        assert!(result(&thicker, ID, N, N, &back, &shadows)[0] < clear[0] * 0.3);
        // A distinct layer of the receiver also blocks after the true egress:
        // no blanket skip of an entire selected material or object.
        let mut layers = skin.clone();
        layers.extend_from_slice(&rect_z(-0.3));
        let mut layer_ix = both_ix.to_vec();
        layer_ix.extend_from_slice(&[8, 9, 10, 8, 10, 11]);
        let layered =
            LightPass::prepare(&scatter_opts(1.6), &[mesh(&layers, &layer_ix, ID)], &back).unwrap();
        assert_eq!(result(&layered, ID, N, N, &back, &shadows), [0.; 3]);
        // A separate plate INSIDE the shell remains a blocker, even with the
        // same numeric material ID as the receiving object.
        let blocker = rect_z(-0.04);
        let blocked = LightPass::prepare(
            &scatter_opts(0.1),
            &[carrier, mesh(&blocker, &IDX, ID)],
            &back,
        )
        .unwrap();
        assert_eq!(result(&blocked, ID, N, N, &back, &shadows), [0.; 3]);
        let touching = rect_z(-0.09);
        let touch = LightPass::prepare(
            &scatter_opts(0.1),
            &[carrier, mesh(&touching, &IDX, ID)],
            &back,
        )
        .unwrap();
        assert_eq!(result(&touch, ID, N, N, &back, &shadows), [0.; 3]);
        assert_eq!(
            result(&blocked, ID, N, N, &back, &[LightShadow::None]),
            clear,
            "global no-shadows switch still works"
        );
    }
    #[test]
    fn distinct_backfacing_plate_in_same_mesh_is_not_mistaken_for_own_exit() {
        let mut faces = rect_z(0.).to_vec();
        faces.extend_from_slice(&rect_z(-0.04));
        // Back-facing disconnected polygon deliberately mimics an exit face.
        let ix = [0, 1, 2, 0, 2, 3, 4, 6, 5, 4, 7, 6];
        let lights = [sun([0., 0., -1.])];
        let s = [on_shadow()];
        let p = LightPass::prepare(&scatter_opts(1.), &[mesh(&faces, &ix, ID)], &lights).unwrap();
        assert_eq!(p.groups[1].1, 2);
        assert_eq!(result(&p, ID, N, N, &lights, &s), [0.; 3]);
        for v in &mut faces[4..] {
            v[0] += 5.;
        }
        let moved =
            LightPass::prepare(&scatter_opts(1.), &[mesh(&faces, &ix, ID)], &lights).unwrap();
        assert!(result(&moved, ID, N, N, &lights, &s)[0] > 0.);
    }

    #[test]
    fn point_lamp_ignores_geometry_past_emitter_but_not_before_it() {
        let p = rect_z(0.);
        let near = rect_z(-0.5);
        let beyond = rect_z(-2.5);
        let local = [LightIn::Point {
            pos: [0., 0., -1.],
            color: [1.; 3],
            intensity: 1.,
        }];
        let m = mesh(&p, &IDX, ID);
        let pass_far = LightPass::prepare(
            &scatter_opts(0.1),
            &[m, mesh(&beyond, &IDX, ID + 1)],
            &local,
        )
        .unwrap();
        let pass_near =
            LightPass::prepare(&scatter_opts(0.1), &[m, mesh(&near, &IDX, ID + 1)], &local)
                .unwrap();
        let s = [on_shadow()];
        assert!(result(&pass_far, ID, N, N, &local, &s)[0] > 0.25);
        assert_eq!(result(&pass_near, ID, N, N, &local, &s), [0.; 3]);
    }
    #[test]
    fn rim_needs_lit_grazing_side_and_correct_camera_not_just_fresnel_emission() {
        let p = rect_z(0.);
        let right = normalize([1., 0., -0.8]);
        let lit = [sun(right)];
        let opts = LightOpts {
            rim: Some(RimOpts {
                material_id: ID,
                strength: 1.,
                power: 3.,
                color: [0., 1., 0.1],
            }),
            ..Default::default()
        };
        let pass = LightPass::prepare(&opts, &[mesh(&p, &IDX, ID)], &lit).unwrap();
        let side = [1., 0., 0.];
        let edge = result(&pass, ID, side, N, &lit, &[]);
        assert!(edge[1] > 0.5 && edge[0] == 0. && edge[2] < 0.1);
        assert_eq!(
            result(&pass, ID, side, side, &lit, &[]),
            [0.; 3],
            "camera now faces normal"
        );
        assert_eq!(
            result(&pass, ID, side, N, &[sun([-1., 0., -0.8])], &[]),
            [0.; 3],
            "wrong side"
        );
        assert_eq!(
            result(&pass, ID, side, N, &[], &[]),
            [0.; 3],
            "not self-emission"
        );
        assert_eq!(result(&pass, ID + 1, side, N, &lit, &[]), [0.; 3]);
        let shadow_opts = LightOpts {
            sun_radius_deg: 3.,
            ..opts
        };
        let block = rect_z(-0.35);
        let blocked = LightPass::prepare(
            &shadow_opts,
            &[mesh(&p, &IDX, ID), mesh(&block, &IDX, ID + 1)],
            &lit,
        )
        .unwrap();
        assert_eq!(
            result(&blocked, ID, side, N, &lit, &[on_shadow()]),
            [0.; 3],
            "blocked light cannot produce a rim"
        );
    }
    #[test]
    fn invalid_controls_geometry_and_unknown_bindings_fail_closed() {
        let p = rect_z(0.);
        let m = mesh(&p, &IDX, ID);
        assert!(LightOpts {
            sun_radius_deg: f32::NAN,
            ..Default::default()
        }
        .validate()
        .is_err());
        assert!(LightOpts {
            sun_samples: 65,
            ..Default::default()
        }
        .validate()
        .is_err());
        assert!(scatter_opts(-0.1).validate().is_err());
        assert!(LightPass::prepare(&scatter_opts(0.1), &[mesh(&p, &IDX, ID + 1)], &[]).is_err());
        let soft = LightOpts {
            sun_radius_deg: 1.,
            ..Default::default()
        };
        assert!(LightPass::prepare(&soft, &[m], &[sun([0.; 3])]).is_err());
        assert!(LightPass::prepare(&soft, &[mesh(&p, &[0, 1, 99], ID)], &[sun(N)]).is_err());
        assert!(LightPass::prepare(&soft, &[mesh(&p, &[0, 1], ID)], &[sun(N)]).is_err());
        let mut bad = p;
        bad[2][0] = f32::NAN;
        assert!(LightPass::prepare(&soft, &[mesh(&bad, &IDX, ID)], &[sun(N)]).is_err());
    }
}
