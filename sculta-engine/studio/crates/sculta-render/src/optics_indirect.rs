//! Opt-in near-field, one-bounce diffuse reflector cache for raster beauty.
//!
//! A few world-space surface patches are stratified by real triangle area on
//! explicitly selected donor materials. Each patch caches incident direct light
//! once per frame, with an actual geometry ray to each punctual light. A receiver
//! integrates the visible diffuse patch radiances using geometric cosines and
//! approximate finite-disk form factors. This deterministic approximation is
//! not screen-space GI, a light tint, a baked lightmap, or the PT's full transport.
//! It models exactly one selected diffuse bounce of point/sun/spot direct light;
//! direct donor lighting uses the central source direction; no HDRI bounce or
//! indirect specular/further bounces. Geometry casters are opaque as in raster.

use super::{add, cross, dot, light_dir_rad, normalize, scale, sub, LightIn, MatIn, MeshIn};
use crate::material::orm_from_texel;
use crate::proc_surface::{apply_surface_mods, SurfaceEvalIn, SurfaceEvalOut};
use crate::pt::accel::{Blas, PtTri, Ray};
use crate::texture::{MaterialTextureOptions, PreparedMaterial, LEVEL_ZERO};
use std::f32::consts::{FRAC_1_PI, PI};

type V3 = [f32; 3];

/// Editable one-bounce raster cache. Source selection is in rendered material
/// indices, resolved from unambiguous part/material labels at the CLI bridge.
#[derive(Debug, Clone, PartialEq)]
pub struct IndirectOpts {
    pub source_material_ids: Vec<usize>,
    /// 0 disables; 1 is unit-gain diffuse approximation; >1 is art direction.
    pub strength: f32,
    /// Total area-stratified patches, split across selected source materials.
    pub samples: u32,
    /// Near-field world distance cutoff in scene units (metres at CLI bridge).
    pub distance: f32,
}

impl IndirectOpts {
    pub fn validate(&self) -> Result<(), String> {
        if self.source_material_ids.is_empty() || self.source_material_ids.len() > 4 {
            return Err("E_OPTICS_INDIRECT: select 1..=4 diffuse source materials".into());
        }
        for (i, id) in self.source_material_ids.iter().enumerate() {
            if self.source_material_ids[..i].contains(id) {
                return Err("E_OPTICS_INDIRECT: duplicate source material".into());
            }
        }
        if !self.strength.is_finite()
            || !(0.0..=2.0).contains(&self.strength)
            || !matches!(self.samples, 4 | 8 | 16)
            || !self.distance.is_finite()
            || !(0.02..=100.0).contains(&self.distance)
        {
            return Err(
                "E_OPTICS_INDIRECT: strength 0..2, samples 4/8/16, distance .02..100".into(),
            );
        }
        Ok(())
    }

    /// Upper bound on per-sample patch visibility, including supersampling.
    /// Mobile 4 taps at 1080x1920 fits comfortably; 16 at AA4 need not fit.
    pub fn check_work(&self, covered_upper: usize, light_count: usize) -> Result<(), String> {
        self.validate()?;
        if self.strength > 0.0
            && (light_count > 32
                || covered_upper.saturating_mul(self.samples as usize)
                    > if self.samples <= 4 {
                        32_000_000
                    } else {
                        40_000_000
                    })
        {
            return Err("E_OPTICS_CAPACITY: diffuse bounce supports <=32 lights and bounded 32M/40M patch queries; lower AA, size or samples".into());
        }
        Ok(())
    }
}

const MAX_TRIANGLES: usize = 500_000;
const MAX_MESHES: usize = 65_535;

#[derive(Clone, Copy)]
struct Patch {
    position: V3,
    normal: V3,
    area: f32,
    radiance: V3,
}
struct Donor {
    mesh: usize,
    index: [usize; 3],
    normal: V3,
    cumulative_area: f64,
}

/// Frame-local deterministic immutable cache, shared by raster workers.
pub(super) struct IndirectPass {
    strength: f32,
    distance: f32,
    geom: Option<Blas>,
    patches: Vec<Patch>,
}

fn bias(p: V3) -> f32 {
    (p.iter().fold(0.0_f32, |a, x| a.max(x.abs())) * (8.0 * f32::EPSILON)).max(2.0e-5)
}

fn visible(geom: &Blas, p: V3, n: V3, dir: V3, distance: f32) -> bool {
    let eps = bias(p);
    let ray = Ray {
        origin: add(
            add(p, scale(n, if dot(n, dir) >= 0.0 { eps } else { -eps })),
            scale(dir, eps),
        ),
        dir,
    };
    let far = distance - 4.0 * eps;
    far <= eps || !geom.occluded(&ray, eps, far)
}

fn source_irradiance(geom: &Blas, lights: &[LightIn], p: V3, n: V3) -> V3 {
    let mut e = [0.0; 3];
    for l in lights {
        let (dir, rad) = light_dir_rad(l, p);
        let cosine = dot(n, dir).max(0.0);
        if cosine <= 0.0 || !rad.iter().any(|&v| v > 0.0) {
            continue;
        }
        let d = match *l {
            LightIn::Sun { .. } => f32::INFINITY,
            LightIn::Point { pos, .. } | LightIn::Spot { pos, .. } => {
                let d = sub(pos, p);
                dot(d, d).sqrt()
            }
        };
        if visible(geom, p, n, dir, d) {
            for c in 0..3 {
                if rad[c].is_finite() {
                    e[c] += rad[c].max(0.0) * cosine;
                }
            }
        }
    }
    e
}

fn blend3(values: &[V3], ix: [usize; 3], w: V3) -> V3 {
    std::array::from_fn(|k| {
        values[ix[0]][k] * w[0] + values[ix[1]][k] * w[1] + values[ix[2]][k] * w[2]
    })
}

/// Donor diffuse albedo is a material sample, not a colour picked from the
/// rendered frame. Normal, specular, emissive maps and view-dependent sheen
/// are intentionally not interpreted as diffuse reflected source energy.
fn albedo(
    mesh: &MeshIn<'_>,
    mat: &MatIn,
    maps: &PreparedMaterial<'_>,
    ix: [usize; 3],
    w: V3,
    p: V3,
    n: V3,
) -> V3 {
    let mut base = mat.base_color;
    let mut metal = mat.metallic;
    let mut rough = mat.roughness;
    if let Some(v) = mesh.colors.filter(|v| ix.iter().all(|&i| i < v.len())) {
        let c = blend3(v, ix, w);
        for k in 0..3 {
            base[k] *= c[k];
        }
    }
    if let Some(uvs) = mesh.uvs.filter(|v| ix.iter().all(|&i| i < v.len())) {
        let uv = std::array::from_fn(|k| {
            uvs[ix[0]][k] * w[0] + uvs[ix[1]][k] * w[1] + uvs[ix[2]][k] * w[2]
        });
        if let Some(t) = &maps.base_color {
            let (rgb, a) = t.sample(uv, LEVEL_ZERO);
            for k in 0..3 {
                base[k] *= rgb[k];
            }
            base[3] *= a;
        }
        if let Some(t) = &maps.orm {
            let orm = orm_from_texel(t.sample(uv, LEVEL_ZERO).0, rough, metal);
            metal = orm.metallic;
            rough = orm.roughness;
        }
    }
    if base[3] <= 0.0 || mat.alpha_cutoff.is_some_and(|cut| base[3] < cut) {
        return [0.0; 3];
    }
    let mut out = SurfaceEvalOut {
        base_rgb: [base[0], base[1], base[2]],
        roughness: rough,
        metallic: metal,
        normal: n,
        emissive: [0.0; 3],
    };
    apply_surface_mods(
        &mat.surface_mods,
        &SurfaceEvalIn {
            world_pos: p,
            object_pos: p,
            normal: n,
        },
        &mut out,
    );
    let diffuse = (1.0 - out.metallic.clamp(0.0, 1.0)) * base[3].clamp(0.0, 1.0);
    out.base_rgb.map(|v| {
        if v.is_finite() {
            v.clamp(0.0, 1.0) * diffuse
        } else {
            0.0
        }
    })
}

impl IndirectPass {
    pub(super) fn prepare(
        opts: &IndirectOpts,
        meshes: &[MeshIn<'_>],
        mats: &[MatIn],
        lights: &[LightIn],
        tex_opts: MaterialTextureOptions<'_>,
    ) -> Result<Self, String> {
        opts.check_work(0, lights.len())?;
        let disabled = Self {
            strength: opts.strength,
            distance: opts.distance,
            geom: None,
            patches: Vec::new(),
        };
        if opts.strength == 0.0 {
            return Ok(disabled);
        }
        if meshes.len() > MAX_MESHES {
            return Err("E_OPTICS_CAPACITY: indirect bounce >65,535 meshes".into());
        }
        if opts.source_material_ids.iter().any(|&id| id >= mats.len()) {
            return Err("E_OPTICS_INDIRECT: unresolved source material".into());
        }
        let mut triangle_count = 0usize;
        for mesh in meshes {
            if mesh.indices.len() % 3 != 0 {
                return Err("E_OPTICS_INDIRECT: incomplete geometry triangle".into());
            }
            triangle_count = triangle_count.saturating_add(mesh.indices.len() / 3);
            if triangle_count > MAX_TRIANGLES {
                return Err("E_OPTICS_CAPACITY: indirect bounce >500,000 triangles".into());
            }
        }
        let mut all = Vec::with_capacity(triangle_count);
        let mut donors: Vec<Vec<Donor>> = (0..opts.source_material_ids.len())
            .map(|_| Vec::new())
            .collect();
        let mut totals = vec![0.0_f64; donors.len()];
        for (midx, m) in meshes.iter().enumerate() {
            let source = opts
                .source_material_ids
                .iter()
                .position(|&id| id == m.material);
            for tri in m.indices.chunks_exact(3) {
                let ix = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
                let mut p = [[0.0; 3]; 3];
                for k in 0..3 {
                    p[k] = *m
                        .positions
                        .get(ix[k])
                        .ok_or("E_OPTICS_INDIRECT: invalid geometry index")?;
                    if !p[k].iter().all(|v| v.is_finite()) {
                        return Err("E_OPTICS_INDIRECT: nonfinite geometry".into());
                    }
                }
                let nn = cross(sub(p[1], p[0]), sub(p[2], p[0]));
                let len = dot(nn, nn).sqrt();
                if !len.is_finite() {
                    return Err("E_OPTICS_INDIRECT: geometry area overflow".into());
                }
                if len <= 1.0e-10 {
                    continue;
                }
                let n = scale(nn, 1.0 / len);
                all.push(PtTri {
                    p,
                    n: [n; 3],
                    uv: [[0.0; 2]; 3],
                    has_uv: false,
                });
                if let Some(g) = source {
                    totals[g] += 0.5 * f64::from(len);
                    donors[g].push(Donor {
                        mesh: midx,
                        index: ix,
                        normal: n,
                        cumulative_area: totals[g],
                    });
                }
            }
        }
        for (g, &total) in totals.iter().enumerate() {
            if total <= 0.0 || !total.is_finite() || total > 1.0e12 {
                return Err(format!(
                    "E_OPTICS_INDIRECT: source material {} has no finite nondegenerate area",
                    opts.source_material_ids[g]
                ));
            }
        }
        if lights.is_empty() {
            return Ok(disabled);
        }
        let geom = Blas::build(all);
        let mut patches = Vec::with_capacity(opts.samples as usize);
        for (g, faces) in donors.iter().enumerate() {
            let id = opts.source_material_ids[g];
            let m = &mats[id];
            let maps = PreparedMaterial::new(
                m.base_color_tex.as_ref(),
                None,
                m.orm_tex.as_ref(),
                None,
                id,
                tex_opts,
            );
            let count = (opts.samples as usize / donors.len())
                + usize::from(g < opts.samples as usize % donors.len());
            let a = (totals[g] / count as f64) as f32;
            for i in 0..count {
                let target = totals[g] * (i as f64 + 0.5) / count as f64;
                let k = faces
                    .partition_point(|f| f.cumulative_area < target)
                    .min(faces.len() - 1);
                let f = &faces[k];
                let mesh = &meshes[f.mesh];
                // Uniform barycentric stratification, deterministic in world
                // geometry order; no screen coordinates/time/random seed.
                let u = ((i as f32 + 0.5) * 0.618_034)
                    .fract()
                    .clamp(0.02, 0.98)
                    .sqrt();
                let v = ((i as f32 + 0.5) * 0.754_878).fract().clamp(0.02, 0.98);
                let w = [1.0 - u, u * (1.0 - v), u * v];
                let p = blend3(mesh.positions, f.index, w);
                let pigment = albedo(mesh, m, &maps, f.index, w, p, f.normal);
                if !pigment.iter().any(|&v| v > 0.0) {
                    continue;
                }
                let e = source_irradiance(&geom, lights, p, f.normal);
                let radiance = std::array::from_fn(|c| pigment[c] * e[c] * FRAC_1_PI);
                if radiance.iter().any(|&v| v > 0.0) {
                    patches.push(Patch {
                        position: p,
                        normal: f.normal,
                        area: a,
                        radiance,
                    });
                }
            }
        }
        if patches.is_empty() {
            return Ok(disabled);
        }
        Ok(Self {
            strength: opts.strength,
            distance: opts.distance,
            geom: Some(geom),
            patches,
        })
    }

    /// Evaluate a real first-bounce diffuse contribution. The denominator is
    /// finite-disk regularized to avoid the far-field 1/r² point approximation
    /// exploding on contact; source-facing/receiver-facing cosine and real
    /// segment visibility still govern the sample. Overlapping disk form factors
    /// are normalized to at most one (heuristic energy bound).
    pub(super) fn add(&self, p: V3, geom_n: V3, n: V3, base: V3, metallic: f32, rgb: &mut V3) {
        let Some(geom) = &self.geom else {
            return;
        };
        let diffuse = (1.0 - metallic.clamp(0.0, 1.0)) * self.strength;
        if diffuse <= 0.0 {
            return;
        }
        let mut sum = [0.0; 3];
        let mut solid = 0.0;
        for patch in &self.patches {
            let d = sub(patch.position, p);
            let d2 = dot(d, d);
            let dist = d2.sqrt();
            if !dist.is_finite() || dist <= 8.0 * bias(p) || dist >= self.distance {
                continue;
            }
            let dir = scale(d, 1.0 / dist);
            let cos_in = dot(n, dir).max(0.0);
            let cos_out = (-dot(patch.normal, dir)).max(0.0);
            if cos_in <= 0.0 || dot(geom_n, dir) <= 0.0 || cos_out <= 0.0 {
                continue;
            }
            // Offset both ends away from their respective triangles. This
            // avoids self-hit on the source without skipping an entire owner.
            let end = add(
                patch.position,
                scale(patch.normal, 4.0 * bias(patch.position)),
            );
            let segment = sub(end, p);
            let far = dot(segment, segment).sqrt();
            if !visible(geom, p, geom_n, normalize(segment), far) {
                continue;
            }
            let fade = ((self.distance - dist) / (0.2 * self.distance)).clamp(0.0, 1.0);
            let f = cos_in * cos_out * patch.area / (PI * d2 + patch.area)
                * fade
                * fade
                * (3.0 - 2.0 * fade);
            solid += f;
            for i in 0..3 {
                sum[i] += patch.radiance[i] * f;
            }
        }
        let factor = diffuse / solid.max(1.0);
        for i in 0..3 {
            rgb[i] += base[i].clamp(0.0, 1.0) * sum[i] * factor;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::default_material;
    use super::*;
    const IX: [u32; 6] = [0, 1, 2, 0, 2, 3];
    fn mesh<'a>(p: &'a [V3], ix: &'a [u32], material: usize) -> MeshIn<'a> {
        MeshIn {
            positions: p,
            normals: &[],
            indices: ix,
            material,
            colors: None,
            uvs: None,
        }
    }
    fn plane(z: f32, half: f32) -> [V3; 4] {
        [
            [-half, -half, z],
            [half, -half, z],
            [half, half, z],
            [-half, half, z],
        ]
    }
    fn opts() -> IndirectOpts {
        IndirectOpts {
            source_material_ids: vec![0],
            strength: 1.0,
            samples: 8,
            distance: 5.0,
        }
    }
    fn sun(dir: V3) -> LightIn {
        LightIn::Sun {
            dir,
            intensity: 4.0,
            color: [1.0; 3],
        }
    }
    fn mats(red: V3) -> [MatIn; 2] {
        let mut a = default_material();
        a.base_color = [red[0], red[1], red[2], 1.0];
        [a, default_material()]
    }
    fn prepare(meshes: &[MeshIn<'_>], mats: &[MatIn], lights: &[LightIn]) -> IndirectPass {
        IndirectPass::prepare(
            &opts(),
            meshes,
            mats,
            lights,
            MaterialTextureOptions::default(),
        )
        .unwrap()
    }
    fn receiver(pass: &IndirectPass, p: V3, n: V3, m: f32) -> V3 {
        let mut c = [0.0; 3];
        pass.add(p, n, n, [1.0; 3], m, &mut c);
        c
    }
    #[test]
    fn geometry_linked_red_bounce_not_white_ambient_or_emission() {
        let p = plane(0.0, 0.7);
        let m = mesh(&p, &IX, 0);
        let lights = [sun([0.0, 0.0, 1.0])];
        let red = prepare(&[m], &mats([0.9, 0.1, 0.0]), &lights);
        let green = prepare(&[m], &mats([0.1, 0.9, 0.0]), &lights);
        let n = [0.0, 0.0, -1.0];
        let point = [0.0, 0.0, 1.0];
        let a = receiver(&red, point, n, 0.0);
        let b = receiver(&green, point, n, 0.0);
        assert!(a[0] > 0.12 && a[0] > 8.9 * a[1], "{a:?}");
        assert!((a[0] - b[1]).abs() < 1e-6 && a[2] == 0.0);
        assert_eq!(receiver(&red, point, [0.0, 0.0, 1.0], 0.0), [0.0; 3]);
        assert_eq!(receiver(&red, point, n, 1.0), [0.0; 3]);
        assert_eq!(receiver(&red, [0.0, 0.0, 5.1], n, 0.0), [0.0; 3]);
        assert!(receiver(&red, [0.0, 0.0, 2.5], n, 0.0)[0] < a[0] * 0.35);
        assert_eq!(receiver(&red, point, n, 0.0), a);
        let dark = prepare(&[m], &mats([0.9, 0.1, 0.0]), &[sun(n)]);
        let no_light = prepare(&[m], &mats([0.9, 0.1, 0.0]), &[]);
        assert_eq!(receiver(&dark, point, n, 0.0), [0.0; 3]);
        assert_eq!(receiver(&no_light, point, n, 0.0), [0.0; 3]);
    }
    #[test]
    fn independent_blockers_on_receiver_and_donor_segments() {
        let donor = plane(0.0, 0.5);
        let blocked = plane(0.5, 2.5);
        let m = mesh(&donor, &IX, 0);
        let block = mesh(&blocked, &IX, 1);
        // Lamp is between receiver-leg blocker and donor; donor remains lit.
        let l = LightIn::Point {
            pos: [0.0, 0.0, 0.3],
            color: [1.0; 3],
            intensity: 1.0,
        };
        let mat = mats([1.0, 0.2, 0.0]);
        let n = [0.0, 0.0, -1.0];
        let dest = [0.0, 0.0, 1.0];
        let clear = prepare(&[m], &mat, &[l]);
        let separated = prepare(&[m, block], &mat, &[l]);
        assert!(!separated.patches.is_empty());
        assert!(receiver(&clear, dest, n, 0.0)[0] > 0.1);
        assert_eq!(receiver(&separated, dest, n, 0.0), [0.0; 3]);
        let distant = prepare(&[m, block], &mat, &[sun([0.0, 0.0, 1.0])]);
        assert!(distant.patches.is_empty(), "actual donor shadow");
    }

    #[test]
    fn real_beauty_adds_bounce_to_neutral_floor_without_changing_albedo_or_geometry() {
        use super::super::{
            optics::OpticsOptions, render_with_optics, tests::default_opts, CameraIn,
        };
        let floor = [[-2., 0., -2.], [-2., 0., 2.], [2., 0., 2.], [2., 0., -2.]];
        let wall = [
            [-1., 0., -1.3],
            [-1., 2., -1.3],
            [-1., 2., 1.3],
            [-1., 0., 1.3],
        ];
        let gn = [[0., 1., 0.]; 4];
        let wn = [[1., 0., 0.]; 4];
        let meshes = [
            MeshIn {
                normals: &gn,
                ..mesh(&floor, &IX, 1)
            },
            MeshIn {
                normals: &wn,
                ..mesh(&wall, &IX, 0)
            },
        ];
        let mats = mats([0.93, 0.08, 0.02]);
        let camera = CameraIn {
            eye: [3.2, 3.0, 4.2],
            target: [0., 0.5, 0.],
            up: [0., 1., 0.],
            fov_y_deg: 48.,
            near: 0.02,
            far: 50.,
        };
        let mut settings = default_opts(96, 96);
        settings.shadows = true;
        let lights = [sun(normalize([1., 0.1, 0.]))];
        let frame = |q: Option<IndirectOpts>| {
            render_with_optics(
                &meshes,
                &mats,
                &lights,
                &camera,
                &settings,
                MaterialTextureOptions::default(),
                &[],
                &OpticsOptions {
                    indirect: q,
                    ..Default::default()
                },
            )
            .unwrap()
            .frame
        };
        let off = frame(None);
        let enabled = frame(Some(opts()));
        assert_eq!(off.object_id, enabled.object_id);
        assert_eq!(off.depth, enabled.depth);
        assert_eq!(off.albedo, enabled.albedo);
        let no_gain = frame(Some(IndirectOpts {
            strength: 0.,
            ..opts()
        }));
        assert_eq!(off.rgba, no_gain.rgba);
        let mut gains = [0i64; 3];
        let mut changed = 0;
        for (i, &id) in off.object_id.iter().enumerate() {
            let a = &off.rgba[4 * i..4 * i + 4];
            let b = &enabled.rgba[4 * i..4 * i + 4];
            if id != 1 {
                assert_eq!(a, b, "nonreceiving object {id} changed");
                continue;
            }
            if a != b {
                changed += 1;
            }
            for c in 0..3 {
                gains[c] += i64::from(b[c]) - i64::from(a[c]);
            }
        }
        eprintln!("native floor: changed={changed} RGB-code gains={gains:?}");
        assert!(
            changed > 500 && gains[0] > 2 * gains[1] && gains[0] > 5 * gains[2] && gains[0] > 0
        );
        assert_eq!(enabled.rgba, frame(Some(opts())).rgba);
    }
    #[test]
    fn selected_material_on_real_geometry_opaque_raster_and_budgets() {
        let p = plane(0.0, 1.0);
        let m = mesh(&p, &IX, 0);
        let opts = opts();
        let mut metal = mats([1.0, 0.2, 0.0]);
        metal[0].metallic = 1.0;
        metal[0].emissive = [999.0; 3];
        let pass = prepare(&[m], &metal, &[sun([0.0, 0.0, 1.0])]);
        assert!(pass.patches.is_empty());
        assert!(opts.check_work(1080 * 1920, 1).is_ok());
        assert!(opts.check_work(6_000_000, 1).is_err());
        assert!(opts.check_work(1, 33).is_err());
        let invalid = IndirectOpts {
            samples: 7,
            ..opts.clone()
        };
        assert!(invalid.validate().is_err());
        let repeated = IndirectOpts {
            source_material_ids: vec![0, 0],
            ..opts.clone()
        };
        assert!(repeated.validate().is_err());
        let wrong = IndirectOpts {
            source_material_ids: vec![1],
            ..opts.clone()
        };
        assert!(IndirectPass::prepare(
            &wrong,
            &[m],
            &metal,
            &[],
            MaterialTextureOptions::default()
        )
        .is_err());
        let off = IndirectOpts {
            strength: 0.0,
            ..opts.clone()
        };
        let zero = IndirectPass::prepare(
            &off,
            &[m],
            &metal,
            &[sun([0.0, 0.0, 1.0])],
            MaterialTextureOptions::default(),
        )
        .unwrap();
        assert!(zero.geom.is_none());
        assert_eq!(
            receiver(&zero, [0.0, 0.0, 1.0], [0.0, 0.0, -1.0], 0.0),
            [0.0; 3]
        );
    }
}
