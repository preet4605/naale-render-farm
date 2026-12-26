//! Bounded, opt-in, one-bounce optics on finite, planar triangle meshes.
//!
//! A mirror ray is intersected with the whole scene, not the view buffer. A
//! directional light is refracted through an analytic two-wave normal field.
//! The local change of cross-sectional ray-bundle area supplies the caustic
//! gain; it is not a projected noise/texture. Both legs are checked for solid
//! blockers. Only the bright excess over a flat interface is added. A visible
//! receiver, or one actually reached by a camera ray refracted through water,
//! may receive it. Primary alpha, depth, normals and object ownership are not
//! changed. This is a single-interface approximation, not a volume/fluid or
//! multi-bounce spectral photon tracer.
//!
//! Secondary hits evaluate base colour, emissive, normal and ORM maps at level
//! zero with legacy sampling, plus authored procedural surfaces and direct
//! lights. There is no recursive reflection, secondary VFX, secondary vertex
//! paint, rough-mirror lobe, or camera-dependent screen-colour copy. Misses
//! leave the original raster shading untouched.

use super::{
    add, cross, dot, lerp3, light_dir_rad, normalize, reflect, scale, sub, CameraIn, GBuffer,
    LightIn, MatIn, MeshIn,
};
use crate::brdf::{eval_direct, ibl_ambient, Surface};
use crate::material::{orm_from_texel, perturb_normal};
use crate::pt::accel::{Blas, Hit, Instance, PtTri, Ray, Tlas};
use crate::texture::{MaterialTextureOptions, PreparedMaterial, LEVEL_ZERO};
use std::sync::Arc;

type V = [f32; 3];
type V2 = [f32; 2];

/// Artist controls. All lengths are in world units; phase is in radians.
/// Both gains default to zero, so legacy renders allocate no optical scene.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterOpts {
    /// Index of a material assigned to one or more finite planar surface meshes.
    pub material_id: usize,
    /// The one material allowed to receive underwater focused sunlight.
    pub receiver_material_id: Option<usize>,
    /// Artistic reflection mix (zero off; one a perfect polished mirror on hits).
    pub reflection: f32,
    /// Additive focused-light gain (0..8); zero disables both caustic paths.
    pub caustics: f32,
    /// Base wavelength of the deterministic two-wave normal field.
    pub wavelength: f32,
    /// Wave height amplitude; at most 0.22 times the wavelength.
    pub amplitude: f32,
    pub phase: f32,
    /// Index relative to air (1..2.5); 1 and a flat interface have no caustics.
    pub ior: f32,
}

impl Default for WaterOpts {
    fn default() -> Self {
        Self {
            material_id: 0,
            receiver_material_id: None,
            reflection: 0.0,
            caustics: 0.0,
            wavelength: 1.0,
            amplitude: 0.065,
            phase: 0.0,
            ior: 1.333,
        }
    }
}

const TRI_LIMIT: usize = 262_144;
const MESH_LIMIT: usize = 4096;
const PATCH_LIMIT: usize = 16;
const LIGHT_LIMIT: usize = 32;
const SUN_LIMIT: usize = 4;
const CUTOUT_LIMIT: usize = 32;

fn bias(p: V) -> f32 {
    // Several ulps of the world coordinate, plus a floor for near-origin geometry.
    0.00005 + 0.00000065 * p.into_iter().map(f32::abs).fold(0.0, f32::max)
}

fn unit(v: V) -> Option<V> {
    let d = dot(v, v);
    (d.is_finite() && d > 1e-16).then(|| scale(v, d.sqrt().recip()))
}

impl WaterOpts {
    /// A worst-case upper bound of high-level optical intersection/footprint or Newton
    /// bundle iterations, used by explicit R2 tiers before constructing acceleration trees.
    /// BVH node traversals depend on the scene and are not a fixed time guarantee.
    pub(super) fn check_quality_work(&self, primary:usize, mats:&[MatIn], lights:&[LightIn])->Result<(),String> {
        self.validate()?;
        let cast=if mats.iter().any(|m|m.alpha_cutoff.is_some()){CUTOUT_LIMIT}else{1};
        let reflect=if self.reflection>0. {cast.saturating_add(lights.len())} else {0};
        let sun=lights.iter().filter(|l|matches!(l,LightIn::Sun{intensity,..} if *intensity>0.)).count();
        let caustic=if self.caustics>0. && self.amplitude>0. && self.ior>1. && sun>0 {
            // Direct receiver can inspect every finite patch; refracted receiver may trace
            // through cutouts. Each focus iteration performs a bounded eight-step solve
            // and up to three real footprint/visibility queries per sun.
            PATCH_LIMIT.max(cast).saturating_add(1).saturating_add(11usize.saturating_mul(sun))
        } else {0};
        if primary.saturating_mul(reflect.saturating_add(caustic))>192_000_000 {
            return Err("E_QUALITY_WATER: water optical work budget exceeded; lower resolution, AA, lights or water effects".into());
        }
        Ok(())
    }
    /// Validates numeric controls without building any geometry.
    pub fn validate(&self) -> Result<(), String> {
        if !(0.0..=1.0).contains(&self.reflection)
            || !(0.0..=8.0).contains(&self.caustics)
            || !(0.02..=512.0).contains(&self.wavelength)
            || !(0.0..=(0.22 * self.wavelength)).contains(&self.amplitude)
            || !(1.0..=2.5).contains(&self.ior)
            || !self.phase.is_finite()
            || self.phase.abs() > 32768.0
        {
            return Err("E_OPTICS_WATER: require reflection 0..1, caustics 0..8, wavelength 0.02..512, amplitude 0..0.22*wavelength, |phase| <= 32768 and IOR 1..2.5".into());
        }
        if self.caustics > 0.0
            && (self.receiver_material_id.is_none()
                || self.receiver_material_id == Some(self.material_id))
        {
            return Err(
                "E_OPTICS_WATER_RECEIVER: caustics need a receiver material distinct from water"
                    .into(),
            );
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct Plane {
    origin: V,
    normal: V,
    u: V,
    v: V,
}
impl Plane {
    fn new(t: &PtTri) -> Self {
        let mut n = normalize(cross(sub(t.p[1], t.p[0]), sub(t.p[2], t.p[0])));
        // Each patch has a stable exterior even for mixed-winding source faces.
        // Prefer world +Y on a pool, and retain winding on a vertical mirror.
        if n[1] < -0.0001 {
            n = scale(n, -1.0);
        }
        let reference = if n[0].abs() < 0.9 {
            [1., 0., 0.]
        } else {
            [0., 0., 1.]
        };
        let u = normalize(sub(reference, scale(n, dot(n, reference))));
        Self {
            origin: t.p[0],
            normal: n,
            u,
            v: cross(n, u),
        }
    }
    fn coordinates(self, p: V) -> V2 {
        let d = sub(p, self.origin);
        [dot(d, self.u), dot(d, self.v)]
    }
    fn point(self, q: V2) -> V {
        add(self.origin, add(scale(self.u, q[0]), scale(self.v, q[1])))
    }
    fn local_dir(self, d: V) -> V {
        [dot(d, self.u), dot(d, self.v), dot(d, self.normal)]
    }
    fn world_dir(self, d: V) -> V {
        add(
            scale(self.normal, d[2]),
            add(scale(self.u, d[0]), scale(self.v, d[1])),
        )
    }
    fn depth(self, p: V) -> f32 {
        dot(sub(self.origin, p), self.normal)
    }
}

struct Patch {
    plane: Plane,
    footprint: Arc<Blas>,
}
#[derive(Clone, Copy)]
struct Sun {
    to_light: V,
    radiance: V,
}

pub(super) struct WaterPass<'a> {
    opts: WaterOpts,
    mats: &'a [MatIn],
    lights: &'a [LightIn],
    maps: Vec<PreparedMaterial<'a>>,
    /// Includes offscreen casters and reflectees. Each sheet shares its footprint
    /// BVH with this tree: another sheet can block a ray, without tracing recursively.
    world: Tlas,
    /// Indexed by original raster object ID minus one.
    owner: Vec<Option<usize>>,
    patches: Vec<Patch>,
    suns: Vec<Sun>,
}

impl<'a> WaterPass<'a> {
    pub(super) fn prepare(
        opts: &WaterOpts,
        meshes: &[MeshIn<'_>],
        mats: &'a [MatIn],
        lights: &'a [LightIn],
    ) -> Result<Self, String> {
        opts.validate()?;
        let empty = || Self {
            opts: *opts,
            mats,
            lights,
            maps: Vec::new(),
            world: Tlas::build(Vec::new(), Vec::new()),
            owner: Vec::new(),
            patches: Vec::new(),
            suns: Vec::new(),
        };
        if opts.reflection == 0.0 && opts.caustics == 0.0 {
            return Ok(empty());
        }
        if opts.material_id >= mats.len()
            || opts.receiver_material_id.is_some_and(|id| id >= mats.len())
        {
            return Err("E_OPTICS_WATER_MATERIAL: unknown water or receiver material index".into());
        }
        // A removed or uninstantiated water surface is an exact no-op, never
        // permission to put a generic pattern on a receiver.
        if !meshes
            .iter()
            .any(|m| m.material == opts.material_id && m.indices.len() >= 3)
        {
            return Ok(empty());
        }
        if meshes.len() > MESH_LIMIT || mats.len() > MESH_LIMIT || lights.len() > LIGHT_LIMIT {
            return Err("E_OPTICS_WATER_BUDGET: up to 4096 meshes/materials and 32 lights".into());
        }
        let tri_count = meshes
            .iter()
            .try_fold(0usize, |a, m| a.checked_add(m.indices.len() / 3));
        if !tri_count.is_some_and(|x| x <= TRI_LIMIT) {
            return Err("E_OPTICS_WATER_BUDGET: more than 262144 submitted triangles".into());
        }

        let mut suns = Vec::new();
        if opts.caustics > 0. && opts.amplitude > 0. && opts.ior > 1. {
            for light in lights {
                if let LightIn::Sun {
                    dir,
                    color,
                    intensity,
                } = *light
                {
                    if intensity > 0. && intensity.is_finite() && color.iter().any(|c| *c > 0.) {
                        if let Some(to_light) = unit(dir) {
                            suns.push(Sun {
                                to_light,
                                radiance: color.map(|c| c.max(0.) * intensity),
                            });
                        }
                    }
                }
            }
            if suns.len() > SUN_LIMIT {
                return Err("E_OPTICS_WATER_BUDGET: at most four active caustic suns".into());
            }
        }
        if opts.reflection == 0. && suns.is_empty() {
            return Ok(empty());
        }

        let mut owner = vec![None; meshes.len()];
        let mut groups: Vec<(Plane, Vec<PtTri>)> = Vec::new();
        let mut blases = Vec::new();
        let mut instances = Vec::new();
        for (mesh_id, m) in meshes.iter().enumerate() {
            if m.material >= mats.len() {
                return Err("E_OPTICS_WATER_MATERIAL: mesh references missing material".into());
            }
            if m.indices.len() % 3 != 0 {
                return Err("E_OPTICS_WATER_GEOMETRY: partial indexed triangle".into());
            }
            let mut tris = Vec::with_capacity(m.indices.len() / 3);
            for ids in m.indices.chunks_exact(3) {
                let ids = [ids[0] as usize, ids[1] as usize, ids[2] as usize];
                if ids
                    .iter()
                    .any(|&i| i >= m.positions.len() || i >= m.normals.len())
                {
                    return Err(
                        "E_OPTICS_WATER_GEOMETRY: invalid indexed position or normal".into(),
                    );
                }
                let p = ids.map(|i| m.positions[i]);
                if p.iter()
                    .flatten()
                    .any(|v| !v.is_finite() || v.abs() > 32_768.)
                {
                    return Err("E_OPTICS_WATER_GEOMETRY: finite geometry within +/-32768 world units required".into());
                }
                let cr = cross(sub(p[1], p[0]), sub(p[2], p[0]));
                if dot(cr, cr) < 1e-16 {
                    continue;
                }
                let gn = normalize(cr);
                let n = ids.map(|i| unit(m.normals[i]).unwrap_or(gn));
                let (has_uv, uv) = match m.uvs {
                    Some(uv) if ids.iter().all(|&i| i < uv.len()) => (true, ids.map(|i| uv[i])),
                    _ => (false, [[0.; 2]; 3]),
                };
                if uv.iter().flatten().any(|x| !x.is_finite()) {
                    return Err("E_OPTICS_WATER_GEOMETRY: nonfinite UV".into());
                }
                tris.push(PtTri { p, n, uv, has_uv });
            }
            if tris.is_empty() {
                continue;
            }
            if m.material == opts.material_id {
                let plane = Plane::new(&tris[0]);
                let planar = |pl: Plane| {
                    tris.iter()
                        .all(|t| t.p.iter().all(|&p| pl.depth(p).abs() <= bias(p) * 2.))
                };
                if !planar(plane) {
                    return Err(format!("E_OPTICS_WATER_NONPLANAR: mesh {mesh_id} must be a single flat surface, not a closed solid"));
                }
                let group = groups.iter().position(|(pl, _)| {
                    dot(pl.normal, plane.normal).abs() > 0.99999 && planar(*pl)
                });
                let wi = group.unwrap_or(groups.len());
                if group.is_none() {
                    if wi >= PATCH_LIMIT {
                        return Err("E_OPTICS_WATER_BUDGET: at most 16 distinct planes".into());
                    }
                    groups.push((plane, Vec::new()));
                }
                groups[wi].1.append(&mut tris);
                owner[mesh_id] = Some(wi);
            } else {
                let id = blases.len();
                blases.push(Arc::new(Blas::build(tris)));
                instances.push(Instance::identity(id, m.material, mesh_id as u32));
            }
        }
        let patches = groups
            .into_iter()
            .enumerate()
            .map(|(group, (plane, tris))| {
                let footprint = Arc::new(Blas::build(tris));
                let id = blases.len();
                blases.push(Arc::clone(&footprint));
                instances.push(Instance::identity(id, opts.material_id, group as u32));
                Patch { plane, footprint }
            })
            .collect();
        let maps = mats
            .iter()
            .enumerate()
            .map(|(i, m)| {
                PreparedMaterial::new(
                    m.base_color_tex.as_ref(),
                    m.emissive_tex.as_ref(),
                    m.orm_tex.as_ref(),
                    m.normal_tex.as_ref(),
                    i,
                    MaterialTextureOptions::default(),
                )
            })
            .collect();
        Ok(Self {
            opts: *opts,
            mats,
            lights,
            maps,
            world: Tlas::build_shared(blases, instances),
            owner,
            patches,
            suns,
        })
    }

    fn is_opaque(&self, id: usize, uv: Option<V2>) -> bool {
        let m = &self.mats[id];
        m.alpha_cutoff.is_none_or(|cutoff| {
            let tex_a = uv
                .and_then(|uv| {
                    self.maps[id]
                        .base_color
                        .as_ref()
                        .map(|t| t.sample(uv, LEVEL_ZERO).1)
                })
                .unwrap_or(1.);
            m.base_color[3] * tex_a >= cutoff
        })
    }
    fn blocked(&self, at: V, dir: V, end: f32) -> bool {
        let tmin = bias(at);
        end > tmin
            && self
                .world
                .occluded_filtered(&Ray { origin: at, dir }, tmin, end, 0., &|id, uv| {
                    self.is_opaque(id as usize, uv)
                })
    }
    fn trace_solid(&self, at: V, dir: V) -> Option<Hit> {
        let mut tmin = bias(at);
        let ray = Ray { origin: at, dir };
        for _ in 0..CUTOUT_LIMIT {
            let h = self.world.intersect(&ray, tmin, f32::INFINITY, 0.)?;
            if self.is_opaque(h.mat_id, h.has_uv.then_some(h.uv)) {
                return Some(h);
            }
            // A bounded skip applies only to cut-out masks, not solid blockers.
            tmin = h.t + bias(h.world_pos).max(h.t.abs() * 0.0000003);
        }
        None
    }
    fn covers(&self, patch: &Patch, at: V) -> bool {
        let e = bias(at) * 4.;
        patch.footprint.occluded_filtered(
            &Ray {
                origin: add(at, scale(patch.plane.normal, e)),
                dir: scale(patch.plane.normal, -1.),
            },
            0.,
            2. * e,
            self.opts.material_id as u32,
            &|id, uv| self.is_opaque(id as usize, uv),
        )
    }

    fn hit_surface(&self, h: &Hit, towards_eye: V) -> (Surface, V, V) {
        let m = &self.mats[h.mat_id];
        let maps = &self.maps[h.mat_id];
        let mut base = [m.base_color[0], m.base_color[1], m.base_color[2]].map(|x| x.max(0.));
        let mut emission = m.emissive.map(|x| x.max(0.));
        let (mut metallic, mut roughness) = (m.metallic, m.roughness);
        let mut n = h.shading_normal;
        // Some authored two-sided planes store normals opposite their winding.
        if dot(n, towards_eye) < 0. {
            n = scale(n, -1.)
        }
        if h.has_uv {
            if let Some(tex) = &maps.base_color {
                let c = tex.sample(h.uv, LEVEL_ZERO).0;
                for i in 0..3 {
                    base[i] *= c[i]
                }
            }
            if let Some(tex) = &maps.emissive {
                let c = tex.sample(h.uv, LEVEL_ZERO).0;
                for i in 0..3 {
                    emission[i] *= c[i]
                }
            }
            if let Some(tex) = &maps.orm {
                let orm = orm_from_texel(tex.sample(h.uv, LEVEL_ZERO).0, m.roughness, m.metallic);
                metallic = orm.metallic;
                roughness = orm.roughness;
            }
            if h.has_tangent {
                if let Some(tex) = &maps.normal {
                    let sign = if dot(cross(n, h.tangent), h.bitangent) < 0. {
                        -1.
                    } else {
                        1.
                    };
                    n = perturb_normal(
                        n,
                        h.tangent,
                        sign,
                        tex.sample(h.uv, LEVEL_ZERO).0,
                        m.normal_scale,
                    );
                }
            }
        }
        if !m.surface_mods.is_empty() {
            let mut out = crate::proc_surface::SurfaceEvalOut {
                base_rgb: base,
                roughness,
                metallic,
                normal: n,
                emissive: emission,
            };
            crate::proc_surface::apply_surface_mods_with_view(
                &m.surface_mods,
                &crate::proc_surface::SurfaceEvalIn {
                    world_pos: h.world_pos,
                    object_pos: h.world_pos,
                    normal: n,
                },
                towards_eye,
                &mut out,
            );
            base = out.base_rgb;
            roughness = out.roughness;
            metallic = out.metallic;
            n = normalize(out.normal);
            emission = out.emissive;
        }
        (
            Surface {
                base_color: base,
                metallic,
                roughness,
            },
            n,
            emission,
        )
    }
    fn reflected_radiance(&self, h: &Hit, view: V) -> V {
        let (s, n, e) = self.hit_surface(h, view);
        let mut c = add(e, ibl_ambient(&s, n, view, [0.03; 3], [0.03; 3], 1.));
        for source in self.lights {
            let (l, rad) = light_dir_rad(source, h.world_pos);
            if dot(n, l) <= 0. || rad == [0.; 3] {
                continue;
            }
            let tmax = match *source {
                LightIn::Sun { .. } => f32::INFINITY,
                LightIn::Point { pos, .. } | LightIn::Spot { pos, .. } => {
                    let d = sub(pos, h.world_pos);
                    dot(d, d).sqrt() - bias(pos)
                }
            };
            if !self.blocked(h.world_pos, l, tmax) {
                c = add(c, eval_direct(&s, n, view, l, rad));
            }
        }
        c
    }

    /// Only the finite single sheet directly above the point may affect it.
    fn covering_patch(&self, p: V) -> Option<&Patch> {
        let mut nearest = f32::INFINITY;
        let mut result = None;
        for patch in &self.patches {
            let depth = patch.plane.depth(p);
            if depth > bias(p)
                && depth < nearest
                && self.covers(patch, add(p, scale(patch.plane.normal, depth)))
            {
                nearest = depth;
                result = Some(patch)
            }
        }
        result
    }

    fn focus(&self, patch: &Patch, p: V, n: V, diffuse: V) -> V {
        if self.suns.is_empty() {
            return [0.; 3];
        }
        let plane = patch.plane;
        let depth = plane.depth(p);
        if depth <= bias(p) {
            return [0.; 3];
        }
        // Constrain both the source footprint AND the receiving footprint.
        // In particular, a grazing input sun cannot paint a dry neighbouring tile.
        if !self.covers(patch, add(p, scale(plane.normal, depth))) {
            return [0.; 3];
        }
        let target = plane.coordinates(p);
        let mut result = [0.; 3];
        let eta = self.opts.ior.recip();
        for sun in &self.suns {
            let l = plane.local_dir(sun.to_light);
            if l[2] <= 0.0001 {
                continue;
            }
            let Some((q, ray, det, cos_incident)) =
                inverse_bundle(&self.opts, target, depth, scale(l, -1.))
            else {
                continue;
            };
            let gain = (det.abs().max(0.18).recip() - 1.).clamp(0., 4.5);
            if gain <= 1e-5 {
                continue;
            }
            let source = plane.point(q);
            if !self.covers(patch, source) {
                continue;
            }
            // Test the true reconstructed source->receiver segment, not the
            // unrefracted shadow direction or a camera-depth silhouette.
            let seg = sub(p, source);
            let distance = dot(seg, seg).sqrt();
            if distance <= bias(p)
                || self.blocked(source, sun.to_light, f32::INFINITY)
                || self.blocked(
                    source,
                    scale(seg, distance.recip()),
                    distance - bias(p) * 2.,
                )
            {
                continue;
            }
            let receiver_cos = dot(n, scale(plane.world_dir(ray), -1.)).max(0.);
            if receiver_cos == 0. {
                continue;
            }
            let transmission = 1. - fresnel(eta, cos_incident);
            let coeff = self.opts.caustics * gain * l[2] * receiver_cos / (-ray[2]).max(0.01)
                * transmission
                * std::f32::consts::FRAC_1_PI;
            for i in 0..3 {
                result[i] += coeff * sun.radiance[i] * diffuse[i].max(0.)
            }
        }
        result
    }

    pub(super) fn apply(&self, cam: &CameraIn, gbuf: &GBuffer, rgb: &mut [[f32; 3]]) {
        if self.patches.is_empty() {
            return;
        }
        debug_assert_eq!(rgb.len(), gbuf.object_id.len());
        for (idx, c) in rgb.iter_mut().enumerate() {
            let id = gbuf.object_id[idx];
            if id == 0 {
                continue;
            }
            let pos = gbuf.world_pos[idx];
            let mid = gbuf.material_id[idx];
            if mid == self.opts.material_id {
                let Some(wi) = self.owner.get(id as usize - 1).copied().flatten() else {
                    continue;
                };
                let patch = &self.patches[wi];
                let plane = patch.plane;
                let Some(i) = unit(sub(pos, cam.eye)) else {
                    continue;
                };
                if self.opts.reflection > 0. {
                    // Perfect planar reflection. The wave field belongs only
                    // to transmission; it cannot invalidate a mirror's geometry.
                    let d = reflect(i, plane.normal);
                    if let Some(h) = self.trace_solid(pos, d) {
                        *c = lerp3(
                            *c,
                            self.reflected_radiance(&h, scale(d, -1.)),
                            self.opts.reflection,
                        );
                    }
                }
                if !self.suns.is_empty() && self.opts.reflection < 1. && dot(i, plane.normal) < 0. {
                    let wn = wave(&self.opts, plane.coordinates(pos)).n;
                    let incoming = plane.local_dir(i);
                    let Some((d, cos_in)) = refract(incoming, wn, self.opts.ior.recip()) else {
                        continue;
                    };
                    if d[2] >= -0.0001 {
                        continue;
                    }
                    let world_d = plane.world_dir(d);
                    if let Some(h) = self.trace_solid(pos, world_d) {
                        if Some(h.mat_id) == self.opts.receiver_material_id {
                            let (s, n, _) = self.hit_surface(&h, scale(world_d, -1.));
                            let local = self.focus(patch, h.world_pos, n, s.diffuse_color());
                            let w = (1. - self.opts.reflection)
                                * (1. - fresnel(self.opts.ior.recip(), cos_in));
                            *c = add(*c, scale(local, w));
                        }
                    }
                }
            } else if !self.suns.is_empty() && Some(mid) == self.opts.receiver_material_id {
                if let Some(patch) = self.covering_patch(pos) {
                    let s = super::eval_raster_surface(
                        gbuf,
                        idx,
                        &self.mats[mid],
                        &self.maps[mid],
                        cam.eye,
                    );
                    let diffuse = scale(s.base_rgb, 1. - s.metallic.clamp(0., 1.));
                    *c = add(*c, self.focus(patch, pos, s.normal, diffuse));
                }
            }
        }
    }
}

fn fresnel(eta: f32, cos_i: f32) -> f32 {
    let f0 = ((1. - eta) / (1. + eta)).powi(2);
    f0 + (1. - f0) * (1. - cos_i.clamp(0., 1.)).powi(5)
}

/// Snell's law in local plane space, with both directions pointing along
/// propagation. The normal points into the incident medium.
fn refract(i: V, n: V, eta: f32) -> Option<(V, f32)> {
    let c = -dot(i, n);
    if c <= 0. {
        return None;
    }
    let k = 1. - eta * eta * (1. - c * c);
    if k <= 1e-8 {
        return None;
    }
    Some((add(scale(i, eta), scale(n, eta * c - k.sqrt())), c))
}

struct Wave {
    n: V,
    dn: [V; 2],
}
fn wave(o: &WaterOpts, q: V2) -> Wave {
    let k = std::f32::consts::TAU / o.wavelength;
    let mut grad = [0.; 2];
    let mut h = [[0.; 2]; 2];
    // Two independent, crossed gravity-wave components. Analytic derivatives
    // avoid image-grid / pixel-footprint dependence when the camera moves.
    for (axis, a, k, p) in [
        ([0.96, 0.28], o.amplitude * 0.64, k, o.phase),
        (
            [-0.28, 0.96],
            o.amplitude * 0.36,
            k * 1.31,
            0.83 - 1.17 * o.phase,
        ),
    ] {
        let (s, c) = (k * (q[0] * axis[0] + q[1] * axis[1]) + p).sin_cos();
        for j in 0..2 {
            grad[j] += a * k * c * axis[j];
            for k2 in 0..2 {
                h[j][k2] -= a * k * k * s * axis[j] * axis[k2]
            }
        }
    }
    let inv = (1. + grad[0] * grad[0] + grad[1] * grad[1]).sqrt().recip();
    let n = scale([-grad[0], -grad[1], 1.], inv);
    let dn = std::array::from_fn(|j| {
        let d = [-h[0][j], -h[1][j], 0.];
        scale(sub(d, scale(n, dot(n, d))), inv)
    });
    Wave { n, dn }
}

struct Bundle {
    mapped: V2,
    j: [[f32; 2]; 2],
    det: f32,
    dir: V,
    ci: f32,
}
fn bundle(o: &WaterOpts, q: V2, depth: f32, i: V) -> Option<Bundle> {
    let surf = wave(o, q);
    let eta = o.ior.recip();
    let (dir, ci) = refract(i, surf.n, eta)?;
    if dir[2] >= -1e-4 {
        return None;
    }
    let root = (1. - eta * eta * (1. - ci * ci)).max(1e-8).sqrt();
    let b = eta * ci - root;
    let db = eta - eta * eta * ci / root;
    let t = depth / -dir[2];
    let mapped = [q[0] + t * dir[0], q[1] + t * dir[1]];
    let mut j = [[0.; 2]; 2];
    for col in 0..2 {
        let dd = add(
            scale(surf.dn[col], b),
            scale(surf.n, db * -dot(i, surf.dn[col])),
        );
        for row in 0..2 {
            j[row][col] = if row == col { 1. } else { 0. };
            j[row][col] += t * (dd[row] - dir[row] * dd[2] / dir[2]);
        }
    }
    let det = j[0][0] * j[1][1] - j[0][1] * j[1][0];
    if !det.is_finite() {
        return None;
    }
    Some(Bundle {
        mapped,
        j,
        det,
        dir,
        ci,
    })
}

/// Invert the local refracted ray bundle to locate the supplying point on
/// water. Bounded single-branch Newton solve: folds/multiple images are not
/// integrated; non-convergence emits no light instead of an arbitrary pattern.
fn inverse_bundle(o: &WaterOpts, target: V2, depth: f32, i: V) -> Option<(V2, V, f32, f32)> {
    let (d0, _) = refract(i, [0., 0., 1.], o.ior.recip())?;
    let t = depth / (-d0[2]).max(0.0001);
    let mut q = [target[0] - t * d0[0], target[1] - t * d0[1]];
    let tol = (o.wavelength * 0.0007).max(1e-6);
    for iteration in 0..8 {
        let b = bundle(o, q, depth, i)?;
        let er = [b.mapped[0] - target[0], b.mapped[1] - target[1]];
        if er[0].abs().max(er[1].abs()) <= tol {
            return Some((q, b.dir, b.det, b.ci));
        }
        if iteration == 7 || b.det.abs() < 1e-5 {
            return None;
        }
        let dx = (b.j[1][1] * er[0] - b.j[0][1] * er[1]) / b.det;
        let dy = (-b.j[1][0] * er[0] + b.j[0][0] * er[1]) / b.det;
        let gain = (0.35 * o.wavelength / dx.abs().max(dy.abs()).max(1e-9)).min(1.);
        q[0] -= gain * dx;
        q[1] -= gain * dy;
    }
    None
}

#[cfg(test)]
mod optics_water_tests {
    use super::*;
    use crate::color::Tonemap;
    use crate::raster::{
        default_material, optics::OpticsOptions, render_with_optics, CinemaOpts, RenderOpts, TexIn,
    };

    #[test]
    fn quality_water_budget_bounds_cutout_mirror_and_focusing() {
        let mut material=default_material(); material.alpha_cutoff=Some(0.5);
        let lights=vec![LightIn::Sun{dir:[0.,-1.,0.],color:[1.;3],intensity:1.};4];
        let mirror=WaterOpts{material_id:0,reflection:1.,..Default::default()};
        assert!(mirror.check_quality_work(307_200,std::slice::from_ref(&material),&lights).is_ok());
        let q=WaterOpts{receiver_material_id:Some(1),caustics:1.,reflection:0.5,..mirror};
        assert!(q.check_quality_work(4_194_304,std::slice::from_ref(&material),&lights).is_err());
        assert!(q.check_quality_work(307_200,std::slice::from_ref(&material),&lights).is_ok());
    }
    struct Piece {
        p: Vec<V>,
        n: Vec<V>,
        ids: Vec<u32>,
        mat: usize,
        uv: Option<Vec<V2>>,
    }
    impl Piece {
        fn mesh(&self) -> MeshIn<'_> {
            MeshIn {
                positions: &self.p,
                normals: &self.n,
                indices: &self.ids,
                material: self.mat,
                uvs: self.uv.as_deref(),
                colors: None,
            }
        }
        fn floor(y: f32, s: f32, mat: usize) -> Self {
            Self {
                p: vec![[-s, y, -s], [s, y, -s], [s, y, s], [-s, y, s]],
                n: vec![[0., 1., 0.]; 4],
                ids: vec![0, 2, 1, 0, 3, 2],
                mat,
                uv: None,
            }
        }
        fn marker(z: f32, y: f32, mat: usize) -> Self {
            Self {
                p: vec![
                    [-0.36, y - 0.35, z],
                    [0.36, y - 0.35, z],
                    [0.36, y + 0.35, z],
                    [-0.36, y + 0.35, z],
                ],
                n: vec![[0., 0., 1.]; 4],
                ids: vec![0, 1, 2, 0, 2, 3],
                mat,
                uv: Some(vec![[0., 0.], [1., 0.], [1., 1.], [0., 1.]]),
            }
        }
    }
    fn settings() -> RenderOpts {
        RenderOpts {
            width: 64,
            height: 64,
            aa: 1,
            shadows: false,
            sky: None,
            tonemap: Tonemap::None,
            exposure: 1.,
            film_transparent: false,
            bloom: 0.,
            fog: None,
            vignette: 0.,
            grain: 0.,
            grain_seed: 0,
            ao: 0.,
            ao_radius: 0.2,
            dither: false,
            clay_override: false,
            cinema: CinemaOpts::default(),
            toon: None,
            outline: None,
            stylize: Default::default(),
        }
    }
    fn camera() -> CameraIn {
        CameraIn {
            eye: [0., 1., 1.],
            target: [0., 0., 0.],
            up: [0., 1., 0.],
            fov_y_deg: 22.,
            near: 0.01,
            far: 30.,
        }
    }
    fn mirror() -> WaterOpts {
        WaterOpts {
            material_id: 0,
            reflection: 1.,
            amplitude: 0.,
            ..Default::default()
        }
    }
    fn pool() -> WaterOpts {
        WaterOpts {
            material_id: 0,
            receiver_material_id: Some(1),
            reflection: 0.,
            caustics: 1.6,
            wavelength: 0.88,
            amplitude: 0.078,
            phase: 0.37,
            ior: 1.333,
        }
    }
    fn mat(rgb: V, e: V) -> MatIn {
        MatIn {
            base_color: [rgb[0], rgb[1], rgb[2], 1.],
            emissive: e,
            roughness: 0.78,
            ..default_material()
        }
    }
    fn scene(
        o: WaterOpts,
        m: &[MeshIn<'_>],
        mats: &[MatIn],
        l: &[LightIn],
        c: CameraIn,
    ) -> crate::raster::Frame {
        render_with_optics(
            m,
            mats,
            l,
            &c,
            &settings(),
            MaterialTextureOptions::default(),
            &[],
            &OpticsOptions {
                water: Some(o),
                ..Default::default()
            },
        )
        .expect("native optics render")
        .frame
    }
    #[test]
    fn optics_water_mirror_offscreen_nearest_blocker_cutout_and_camera() {
        let plane = Piece::floor(0., 3., 0);
        let far = Piece::marker(-2., 2., 1);
        let near = Piece::marker(-1., 1., 2);
        let mats = [
            mat([0.06, 0.08, 0.1], [0.; 3]),
            mat([0.; 3], [0.8, 0., 0.]),
            mat([0.; 3], [0., 0., 0.8]),
        ];
        let cam = camera();
        let m = [plane.mesh(), far.mesh()];
        let off = scene(
            WaterOpts {
                reflection: 0.,
                ..mirror()
            },
            &m,
            &mats,
            &[],
            cam,
        );
        let red = scene(mirror(), &m, &mats, &[], cam);
        // No primary raster sample contains the source, yet it is reflected
        // in the correct part of the actual mirror.
        assert!(off.object_id.iter().all(|&id| id == 1));
        assert_eq!(off.object_id, red.object_id);
        assert_eq!(off.depth, red.depth);
        assert_eq!(off.normal, red.normal);
        let center = 4 * (32 * 64 + 32);
        assert!(red.rgba[center] > 190 && red.rgba[center + 2] < 60);
        let count = red
            .rgba
            .chunks_exact(4)
            .zip(off.rgba.chunks_exact(4))
            .filter(|(a, b)| a != b)
            .count();
        assert!(
            count > 40 && count < 4000,
            "offscreen source changed {count}"
        );
        eprintln!("mirror: {count}/4096 pixels changed with 0 visible primary source pixels");
        let blue = scene(
            mirror(),
            &[plane.mesh(), near.mesh(), far.mesh()],
            &mats,
            &[],
            cam,
        );
        let blue_reordered = scene(
            mirror(),
            &[plane.mesh(), far.mesh(), near.mesh()],
            &mats,
            &[],
            cam,
        );
        assert_eq!(blue.rgba, blue_reordered.rgba);
        assert!(blue.rgba[center + 2] > 190 && blue.rgba[center] < 60);
        assert!(blue.object_id.iter().all(|&id| id == 1));
        let second_sheet = Piece::marker(-1., 1., 0);
        let occluded_by_another_sheet = scene(
            mirror(),
            &[plane.mesh(), second_sheet.mesh(), far.mesh()],
            &mats,
            &[],
            cam,
        );
        assert!(
            occluded_by_another_sheet.rgba[center] < 70,
            "a separately tagged foreground plane cannot leak the red source"
        );
        let mut cut = mats.clone();
        cut[2].alpha_cutoff = Some(0.5);
        cut[2].base_color_tex = Some(TexIn {
            width: 1,
            height: 1,
            rgba: vec![255, 255, 255, 0],
        });
        let through = scene(
            mirror(),
            &[plane.mesh(), near.mesh(), far.mesh()],
            &cut,
            &[],
            cam,
        );
        assert_eq!(
            red.rgba, through.rgba,
            "cutout surface must not reflect as solid"
        );
        let moved_cam = CameraIn {
            eye: [1.3, 1., 1.],
            ..cam
        };
        let displaced = scene(mirror(), &m, &mats, &[], moved_cam);
        let displaced_off = scene(
            WaterOpts {
                reflection: 0.,
                ..mirror()
            },
            &m,
            &mats,
            &[],
            moved_cam,
        );
        assert_eq!(
            displaced.rgba, displaced_off.rgba,
            "ray must reproject when the camera moves"
        );
        let legacy = crate::raster::render(&m, &mats, &[], &cam, &settings());
        assert_eq!(
            off, legacy,
            "zero optical strengths must replay the legacy raster exactly"
        );
    }

    fn sun() -> LightIn {
        LightIn::Sun {
            dir: [0.16, 1., 0.08],
            color: [1., 0.8, 0.5],
            intensity: 2.,
        }
    }
    fn receiver_grid(pass: &WaterPass<'_>, y: f32, mat_id: usize) -> Vec<V> {
        let size = 41;
        let mut g = GBuffer::new(size, size, false);
        for (i, p) in g.world_pos.iter_mut().enumerate() {
            let x = (i % size) as f32 * 0.06 - 1.2;
            let z = (i / size) as f32 * 0.06 - 1.2;
            *p = [x, y, z];
            g.object_id[i] = 2;
            g.material_id[i] = mat_id;
        }
        let mut rgb = vec![[0.; 3]; size * size];
        pass.apply(&camera(), &g, &mut rgb);
        rgb
    }
    #[test]
    fn optics_water_focus_contained_in_actual_triangle_and_occulted_on_both_legs() {
        let mut sheet = Piece::floor(0., 1., 0);
        // One half of the x/z bounding square is dry; AABB-only masks fail.
        sheet.ids = vec![0, 3, 1];
        let bottom = Piece::floor(-0.5, 2.5, 1);
        let overhead = Piece::floor(0.45, 2.5, 2);
        let underwater = Piece::floor(-0.22, 2.5, 2);
        let mats = [
            mat([0.06; 3], [0.; 3]),
            mat([0.62; 3], [0.; 3]),
            mat([0.1; 3], [0.; 3]),
        ];
        let lights = [sun()];
        let points =
            |meshes: &[MeshIn<'_>], opts: WaterOpts, lights: &[LightIn], y: f32, mid: usize| {
                let p = WaterPass::prepare(&opts, meshes, &mats, lights).expect("prepare water");
                receiver_grid(&p, y, mid)
            };
        let base = [sheet.mesh(), bottom.mesh()];
        let on = points(&base, pool(), &lights, -0.5, 1);
        let mut active = 0;
        for (i, v) in on.iter().enumerate() {
            let x = (i % 41) as f32 * 0.06 - 1.2;
            let z = (i / 41) as f32 * 0.06 - 1.2;
            if x.abs() > 1.001 || z.abs() > 1.001 || x + z > 0.001 {
                assert_eq!(*v, [0.; 3], "dry tile {x},{z}");
            }
            if v[0] > 0.003 {
                active += 1;
                assert!(v[0] > v[1] && v[1] > v[2]);
            }
        }
        assert!(active > 90 && active < 650, "focused sites: {active}");
        eprintln!("caustics: {active}/1681 probe sites above 0.003 linear red; zero spill on dry half-triangle and outside footprint");
        let zero = vec![[0.; 3]; on.len()];
        assert_eq!(
            points(
                &[sheet.mesh(), bottom.mesh(), overhead.mesh()],
                pool(),
                &lights,
                -0.5,
                1
            ),
            zero,
            "solid blocks before water"
        );
        assert_eq!(
            points(
                &[sheet.mesh(), bottom.mesh(), underwater.mesh()],
                pool(),
                &lights,
                -0.5,
                1
            ),
            zero,
            "solid blocks below water"
        );
        assert_eq!(
            points(&[bottom.mesh()], pool(), &lights, -0.5, 1),
            zero,
            "removed water"
        );
        assert_eq!(points(&base, pool(), &[], -0.5, 1), zero, "removed sun");
        assert_eq!(points(&base, pool(), &lights, 0.2, 1), zero, "above water");
        assert_eq!(
            points(&base, pool(), &lights, -0.5, 2),
            zero,
            "untagged receiver"
        );
        assert_eq!(
            points(
                &base,
                WaterOpts {
                    amplitude: 0.,
                    ..pool()
                },
                &lights,
                -0.5,
                1
            ),
            zero,
            "flat wave"
        );
        assert_eq!(
            points(&base, WaterOpts { ior: 1., ..pool() }, &lights, -0.5, 1),
            zero,
            "no refractive contrast"
        );
        assert_eq!(
            points(
                &base,
                WaterOpts {
                    caustics: 0.,
                    ..pool()
                },
                &lights,
                -0.5,
                1
            ),
            zero,
            "gain disabled"
        );
        let phase = points(
            &base,
            WaterOpts {
                phase: 2.13,
                ..pool()
            },
            &lights,
            -0.5,
            1,
        );
        assert!(
            on.iter()
                .zip(phase)
                .filter(|(a, b)| (a[0] - b[0]).abs() > 0.015)
                .count()
                > 130
        );
    }
    #[test]
    fn optics_water_refracted_camera_reaches_tagged_receiver_without_writing_ownership() {
        let sheet = Piece::floor(0., 0.98, 0);
        let bottom = Piece::floor(-0.5, 3., 1);
        let barrier = Piece::floor(-0.21, 3., 2);
        let mats = [
            mat([0.03, 0.065, 0.09], [0.; 3]),
            mat([0.68; 3], [0.; 3]),
            mat([0.2; 3], [0.; 3]),
        ];
        let lights = [sun()];
        let c = CameraIn {
            eye: [0.14, 2.8, 0.13],
            target: [0., 0., 0.],
            fov_y_deg: 58.,
            ..camera()
        };
        let base = [sheet.mesh(), bottom.mesh()];
        let o = pool();
        let off = WaterOpts { caustics: 0., ..o };
        let a = scene(off, &base, &mats, &lights, c);
        let b = scene(o, &base, &mats, &lights, c);
        assert_eq!(a.object_id, b.object_id);
        assert_eq!(a.depth, b.depth);
        let mut changed = 0;
        let mut unchanged_water = 0;
        for (i, &id) in a.object_id.iter().enumerate() {
            let delta = a.rgba[4 * i..4 * i + 4] != b.rgba[4 * i..4 * i + 4];
            if id == 1 && delta {
                changed += 1;
            }
            if id == 1 && !delta {
                unchanged_water += 1;
            }
        }
        assert!(
            changed > 120 && unchanged_water > 80,
            "bright/unchanged water samples: {changed}/{unchanged_water}"
        );
        eprintln!("through-water native render: {changed} visible water surface pixels changed, {unchanged_water} unchanged");
        let blocks = [sheet.mesh(), bottom.mesh(), barrier.mesh()];
        assert_eq!(
            scene(off, &blocks, &mats, &lights, c),
            scene(o, &blocks, &mats, &lights, c),
            "a nonreceiver between camera and tagged floor must suppress refracted caustics"
        );
    }

    #[test]
    fn optics_water_ray_bundle_area_matches_an_independent_finite_difference() {
        let o = pool();
        let i = normalize([-0.16, -0.06, -1.]);
        let delta = 0.0002;
        let depth = 0.48;
        for p in [[-0.33, 0.16], [0.26, 0.21], [0.71, -0.57]] {
            let b = bundle(&o, p, depth, i).expect("ray bundle");
            let land = |q: V2| {
                let n = wave(&o, q).n;
                let (d, _) = refract(i, n, o.ior.recip()).expect("Snell ray");
                [q[0] - depth * d[0] / d[2], q[1] - depth * d[1] / d[2]]
            };
            let a = land([p[0] - delta, p[1]]);
            let z = land([p[0] + delta, p[1]]);
            let c = land([p[0], p[1] - delta]);
            let f = land([p[0], p[1] + delta]);
            let real = ((z[0] - a[0]) * (f[1] - c[1]) - (z[1] - a[1]) * (f[0] - c[0]))
                / (4. * delta * delta);
            assert!((real - b.det).abs() < 0.0015, "area {real} vs {}", b.det);
            let (q, _, _, _) = inverse_bundle(&o, b.mapped, depth, i).expect("supply point");
            assert!((q[0] - p[0]).abs().max((q[1] - p[1]).abs()) < 0.002);
        }
    }

    #[test]
    fn optics_water_nonplanar_invalid_receiver_capacity_fail_closed_and_two_planes_bind() {
        let mats = [default_material(), default_material()];
        let mut bent = Piece::floor(0., 1., 0);
        bent.p[3][1] = 0.25;
        let e = WaterPass::prepare(&mirror(), &[bent.mesh()], &mats, &[])
            .err()
            .expect("nonplanar reject");
        assert!(e.contains("NONPLANAR"));
        assert!(WaterOpts {
            caustics: 1.,
            ..WaterOpts::default()
        }
        .validate()
        .is_err());
        assert!(WaterOpts {
            receiver_material_id: Some(0),
            ..pool()
        }
        .validate()
        .is_err());
        assert!(WaterOpts {
            wavelength: f32::NAN,
            ..pool()
        }
        .validate()
        .is_err());
        let a = Piece::floor(0., 1., 0);
        let top = Piece::floor(0.7, 1., 0);
        let p = WaterPass::prepare(&mirror(), &[a.mesh(), top.mesh()], &mats, &[])
            .expect("distinct mirror planes");
        assert_eq!(p.owner, [Some(0), Some(1)]);
        let co =
            WaterPass::prepare(&mirror(), &[a.mesh(), a.mesh()], &mats, &[]).expect("seamed tiles");
        assert_eq!(
            co.patches.len(),
            1,
            "coplanar tiles must not add optical gain twice"
        );
        let many = vec![a.mesh(); MESH_LIMIT + 1];
        assert!(WaterPass::prepare(&mirror(), &many, &mats, &[])
            .err()
            .expect("budget")
            .contains("BUDGET"));
    }
}
