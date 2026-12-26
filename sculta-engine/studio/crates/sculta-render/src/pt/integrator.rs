//! 8-core tiled Monte-Carlo path tracer integrator with adaptive sampling & compositor (Step 111).

use std::sync::atomic::{AtomicUsize, Ordering};

use crate::color::{linear3_to_srgb, luminance, Tonemap};
use crate::material::orm_from_texel;
use crate::post::{
    bloom, color_grade, dither_to_u8, film_grain, glare_streaks, lens_distortion, mist_haze,
    vignette,
};
use crate::proc_surface::{
    apply_surface_mods_with_view, SurfaceEvalIn, SurfaceEvalOut, SurfaceMod,
};
use crate::pt::accel::{Hit, Ray, Tlas};
use crate::pt::bsdf::{eval_bsdf_sided, power_heuristic, sample_bsdf, PtMat, Rng};
use crate::pt::camera::{CamRay, PtCamera};
use crate::pt::denoise::{clamp_fireflies, denoise_atrous_var};
use crate::pt::lights::{HdriEnv, LightSampler};
use crate::pt::normalmap::perturb_normal_tangent_space;
use crate::pt::volume::{integrate_noise_volume_ray, integrate_volume_ray, NoiseVolume, VolumeBox};
use crate::raster::{CinemaOpts, Frame, FrameWithMaterialData, TexIn};
use crate::texture::{Footprint, MaterialTextureOptions, PreparedMaterial, LEVEL_ZERO};
use crate::sky::{sky_radiance, SkyParams};

const TILE_SIZE: usize = 16;

/// Path-tracer surface material combining BSDF parameters, optional textures, and procedural modifiers.
#[derive(Debug, Clone, PartialEq)]
pub struct PtSurfaceMat {
    pub bsdf: PtMat,
    pub base_color_tex: Option<TexIn>,
    pub emissive_tex: Option<TexIn>,
    pub orm_tex: Option<TexIn>,
    pub normal_tex: Option<TexIn>,
    pub normal_scale: f32,
    pub alpha_cutoff: Option<f32>,
    pub surface_mods: Vec<SurfaceMod>,
}

impl Default for PtSurfaceMat {
    fn default() -> Self {
        Self {
            bsdf: PtMat::default(),
            base_color_tex: None,
            emissive_tex: None,
            orm_tex: None,
            normal_tex: None,
            normal_scale: 1.0,
            alpha_cutoff: None,
            surface_mods: Vec::new(),
        }
    }
}

/// Complete path-tracer scene: acceleration structure, materials, lights, and environment.
#[derive(Debug, Clone)]
pub struct PtScene {
    pub tlas: Tlas,
    pub mats: Vec<PtSurfaceMat>,
    pub lights: LightSampler,
    pub hdri: Option<HdriEnv>,
    pub sky: Option<SkyParams>,
}

/// Path-tracer rendering and cinema compositor options.
#[derive(Debug, Clone, PartialEq)]
pub struct PtRenderOpts {
    pub samples: u32,
    pub max_bounces: u32,
    pub denoise: bool,
    pub adaptive_threshold: f32,
    pub firefly_clamp: f32,
    pub clay_override: bool,
    pub film_transparent: bool,
    pub exposure: f32,
    pub tonemap: Tonemap,
    pub bloom: f32,
    pub vignette: f32,
    pub grain: f32,
    pub grain_seed: u32,
    pub dither: bool,
    pub cinema: CinemaOpts,
    pub volume: Option<VolumeBox>,
    pub noise_volumes: Vec<NoiseVolume>,
    pub outline: Option<crate::post::OutlineOpts>,
    pub stylize: crate::post::StylizeOpts,
}

impl Default for PtRenderOpts {
    fn default() -> Self {
        Self {
            samples: 32,
            max_bounces: 6,
            denoise: true,
            adaptive_threshold: 0.02,
            firefly_clamp: 10.0,
            clay_override: false,
            film_transparent: false,
            exposure: 1.0,
            tonemap: Tonemap::Agx,
            bloom: 0.0,
            vignette: 0.0,
            grain: 0.0,
            grain_seed: 0,
            dither: true,
            cinema: CinemaOpts::default(),
            volume: None,
            noise_volumes: Vec::new(),
            outline: None,
            stylize: crate::post::StylizeOpts::default(),
        }
    }
}

struct TileOut {
    x0: usize,
    y0: usize,
    tw: usize,
    th: usize,
    beauty: Vec<[f32; 3]>,
    albedo: Vec<[f32; 3]>,
    normal: Vec<[f32; 3]>,
    depth: Vec<f32>,
    alpha: Vec<f32>,
    object_id: Vec<u32>,
    variance: Vec<f32>,
    authored_occlusion: Vec<f32>,
}

#[inline]
fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
fn mul3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
}

#[inline]
fn scale3(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

#[inline]
fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let len2 = dot3(v, v);
    if len2.is_finite() && len2 > 1e-20 {
        let inv = len2.sqrt().recip();
        [v[0] * inv, v[1] * inv, v[2] * inv]
    } else {
        [0.0, 1.0, 0.0]
    }
}

#[inline]
fn add_scaled3(acc: &mut [f32; 3], a: [f32; 3], b: [f32; 3]) {
    acc[0] += a[0] * b[0];
    acc[1] += a[1] * b[1];
    acc[2] += a[2] * b[2];
}

#[inline]
fn sanitize_rgb(rgb: [f32; 3]) -> [f32; 3] {
    [
        if rgb[0].is_finite() { rgb[0].max(0.0) } else { 0.0 },
        if rgb[1].is_finite() { rgb[1].max(0.0) } else { 0.0 },
        if rgb[2].is_finite() { rgb[2].max(0.0) } else { 0.0 },
    ]
}

// A pair of adjacent primary rays share the exact lens and shutter samples. Project
// onto the hit triangle's plane, so the computation never reads the UVs of its neighbour.
fn primary_footprint(hit: &Hit, adjacent: [Option<CamRay>; 2]) -> Footprint {
    let Some([du, dv]) = hit.dp_duv else { return LEVEL_ZERO; };
    let uu = dot3(du, du);
    let uv = dot3(du, dv);
    let vv = dot3(dv, dv);
    let det = uu * vv - uv * uv;
    if !det.is_finite() || det <= (uu * vv * 1e-7).max(f32::MIN_POSITIVE) {
        return LEVEL_ZERO;
    }
    adjacent.map(|ray| {
        let Some(ray) = ray else { return [0.0; 2]; };
        let denom = dot3(hit.geom_normal, ray.dir);
        if denom.abs() < 1e-7 {
            return [0.0; 2];
        }
        let origin_to_hit = std::array::from_fn(|i| hit.world_pos[i] - ray.origin[i]);
        let t = dot3(hit.geom_normal, origin_to_hit) / denom;
        if !t.is_finite() || t <= 0.0 {
            return [0.0; 2];
        }
        let delta = std::array::from_fn(|i| ray.dir[i] * t - origin_to_hit[i]);
        let rhs = [dot3(du, delta), dot3(dv, delta)];
        [(rhs[0] * vv - rhs[1] * uv) / det, (rhs[1] * uu - rhs[0] * uv) / det]
    })
}

/// Evaluates surface material at `hit`, returning `(bsdf_mat, shading_normal, alpha_passed)`.
fn eval_hit_material(
    scene: &PtScene,
    maps: &[PreparedMaterial<'_>],
    hit: &Hit,
    footprint: Footprint,
    view_dir: [f32; 3],
    clay_override: bool,
) -> (PtMat, [f32; 3], bool) {
    if clay_override {
        let clay = PtMat {
            base_color: [0.8, 0.8, 0.8],
            roughness: 0.55,
            metallic: 0.0,
            ..PtMat::default()
        };
        return (clay, hit.shading_normal, true);
    }

    let Some(surf_mat) = scene.mats.get(hit.mat_id) else {
        return (PtMat::default(), hit.shading_normal, true);
    };

    let mut mat = surf_mat.bsdf;
    let mut shading_normal = hit.shading_normal;

    if let (true, Some(maps)) = (hit.has_uv, maps.get(hit.mat_id)) {
        if let Some(tex) = &maps.base_color {
            let (rgb, a) = tex.sample(hit.uv, footprint);
            if surf_mat.alpha_cutoff.is_some_and(|cutoff| a < cutoff) {
                return (mat, shading_normal, false);
            }
            mat.base_color = mul3(mat.base_color, rgb);
        }
        if let Some(tex) = &maps.emissive {
            mat.emissive = mul3(mat.emissive, tex.sample(hit.uv, footprint).0);
        }
        if let Some(tex) = &maps.orm {
            let orm = orm_from_texel(tex.sample(hit.uv, footprint).0, mat.roughness, mat.metallic);
            mat.roughness = orm.roughness;
            mat.metallic = orm.metallic;
            // The physical integrator does not use baked occlusion for light transport.
        }
        if hit.has_tangent {
            if let Some(tex) = &maps.normal {
                shading_normal = perturb_normal_tangent_space(
                    shading_normal, hit.tangent, hit.bitangent,
                    tex.sample(hit.uv, footprint).0, surf_mat.normal_scale,
                );
            }
        }
    }

    if !surf_mat.surface_mods.is_empty() {
        let inp = SurfaceEvalIn {
            world_pos: hit.world_pos,
            object_pos: hit.world_pos,
            normal: shading_normal,
        };
        let mut out = SurfaceEvalOut {
            base_rgb: mat.base_color,
            roughness: mat.roughness,
            metallic: mat.metallic,
            normal: shading_normal,
            emissive: mat.emissive,
        };
        apply_surface_mods_with_view(&surf_mat.surface_mods, &inp, view_dir, &mut out);
        mat.base_color = out.base_rgb;
        mat.roughness = out.roughness;
        mat.metallic = out.metallic;
        shading_normal = normalize3(out.normal);
        mat.emissive = out.emissive;
    }

    (mat, shading_normal, true)
}

#[allow(clippy::too_many_arguments)]
fn trace_pixel(
    scene: &PtScene,
    cam: &PtCamera,
    opts: &PtRenderOpts,
    maps: &[PreparedMaterial<'_>],
    want_authored_occlusion: bool,
    px: usize,
    py: usize,
    w: usize,
) -> ([f32; 3], [f32; 3], [f32; 3], f32, f32, u32, f32, f32) {
    let pixel_idx = (py * w + px) as u32;
    let max_samples = opts.samples.max(1);
    let max_bounces = opts.max_bounces.max(1);

    let mut mean_rgb = [0.0_f32; 3];
    let mut luma_mean = 0.0_f32;
    let mut luma_m2 = 0.0_f32;
    let mut n_samples = 0_u32;

    let mut albedo_sum = [0.0_f32; 3];
    let mut normal_sum = [0.0_f32; 3];
    let mut depth_sum = 0.0_f32;
    let mut authored_occlusion_sum = 0.0_f32;
    let mut alpha_sum = 0.0_f32;
    let mut hit_count = 0_u32;
    let mut obj_id = 0_u32;

    for s in 0..max_samples {
        let mut rng = Rng::seed_qmc(pixel_idx, s, opts.grain_seed);
        let u_pix = crate::pt::qmc::sobol_owen_2d(
            s,
            crate::pt::qmc::hash_u32(pixel_idx ^ opts.grain_seed.wrapping_mul(0x85EBCA6B)),
        );
        let u_lens = rng.next_2d();
        let u_time = rng.next_f32();

        let Some(cam_ray) = cam.generate_ray(px, py, u_pix, u_lens, u_time) else {
            n_samples += 1;
            let nf = n_samples as f32;
            for c in 0..3 {
                mean_rgb[c] += (0.0 - mean_rgb[c]) / nf;
            }
            let delta = 0.0 - luma_mean;
            luma_mean += delta / nf;
            luma_m2 += delta * (0.0 - luma_mean);
            alpha_sum += 1.0;
            continue;
        };

        let mut ray = Ray {
            origin: cam_ray.origin,
            dir: normalize3(cam_ray.dir),
        };
        let t_ray = cam_ray.time;
        let mut throughput = [1.0_f32; 3];
        let mut sample_rad = [0.0_f32; 3];
        let mut sample_alpha = 1.0_f32;
        let mut prev_bsdf_pdf: Option<f32> = None;
        let mut medium_sigma_a = [0.0_f32; 3];

        let shadow_filter = |mat_id: u32, uv: Option<[f32; 2]>| -> bool {
            if opts.clay_override {
                return true;
            }
            let Some(surf_mat) = scene.mats.get(mat_id as usize) else {
                return true;
            };
            // Transparent refractive shells (e.g. eye cornea, glass windows) pass direct
            // shadow rays so interior irises and rooms receive direct NEE illumination.
            if surf_mat.bsdf.transmission >= 0.85 {
                return false;
            }
            let Some(cutoff) = surf_mat.alpha_cutoff else { return true; };
            let tex = maps.get(mat_id as usize).and_then(|m| m.base_color.as_ref());
            match (tex, uv) {
                (Some(tex), Some(uv)) => tex.sample(uv, LEVEL_ZERO).1 >= cutoff,
                _ => true,
            }
        };

        for bounce in 0..max_bounces {
            let vol_ray = ray;
            let mut hit_opt = scene.tlas.intersect(&ray, 1e-4, 1e9, t_ray);

            // Handle alpha-cutout pass-through before volume/medium integration so
            // transparent pixels on foliage/hair cards integrate the full fog and
            // absorption distance to the true solid hit (or sky).
            let mut cutout_steps = 0_u32;
            let mut skipped_t = 0.0_f32;
            let mat_eval = loop {
                let Some(hit) = hit_opt else {
                    break None;
                };
                let view_dir = [-ray.dir[0], -ray.dir[1], -ray.dir[2]];
                let footprint = if bounce == 0 && hit.dp_duv.is_some() && !opts.clay_override
                    && maps.get(hit.mat_id).is_some_and(PreparedMaterial::uses_footprint)
                {
                    primary_footprint(&hit, [
                        cam.generate_ray(px + 1, py, u_pix, u_lens, u_time),
                        cam.generate_ray(px, py + 1, u_pix, u_lens, u_time),
                    ])
                } else {
                    // No differential is tracked through indirect or shadow rays yet.
                    LEVEL_ZERO
                };
                let (mat, shading_normal, passed) =
                    eval_hit_material(scene, maps, &hit, footprint, view_dir, opts.clay_override);
                if passed || cutout_steps >= 8 {
                    break Some((hit, mat, shading_normal, footprint));
                }
                cutout_steps += 1;
                skipped_t += hit.t + 1e-4;
                ray.origin = add3(hit.world_pos, scale3(ray.dir, 1e-4));
                hit_opt = scene.tlas.intersect(&ray, 1e-4, 1e9, t_ray);
            };
            let t_hit = mat_eval.as_ref().map_or(1e9, |(h, _, _, _)| skipped_t + h.t);

            if mat_eval.is_some()
                && (medium_sigma_a[0] > 0.0 || medium_sigma_a[1] > 0.0 || medium_sigma_a[2] > 0.0)
            {
                let atten = beer_lambert(medium_sigma_a, t_hit);
                throughput[0] *= atten[0];
                throughput[1] *= atten[1];
                throughput[2] *= atten[2];
            }

            if let Some(vol) = &opts.volume {
                if bounce <= 1 && vol.density > 0.0 {
                    let (inscatter, transmittance) = integrate_volume_ray(
                        vol,
                        &vol_ray,
                        t_hit,
                        &scene.lights,
                        &scene.tlas,
                        t_ray,
                        &mut rng,
                    );
                    add_scaled3(&mut sample_rad, throughput, inscatter);
                    throughput = scale3(throughput, transmittance);
                }
            }

            if bounce <= 1 && !opts.noise_volumes.is_empty() {
                for nv in &opts.noise_volumes {
                    if nv.density > 0.0 {
                        let (inscatter, tr) = integrate_noise_volume_ray(
                            nv, &vol_ray, t_hit, &scene.lights, &scene.tlas, t_ray, &mut rng,
                        );
                        add_scaled3(&mut sample_rad, throughput, inscatter);
                        throughput = scale3(throughput, tr);
                    }
                }
            }

            let Some((hit, mat, shading_normal, footprint)) = mat_eval else {
                if bounce == 0 && opts.film_transparent {
                    sample_alpha = 0.0;
                    break;
                }
                let env = if let Some(hdri) = &scene.hdri {
                    let rad = hdri.eval(ray.dir, bounce == 0);
                    if bounce > 0 && hdri.light_strength > 0.0 {
                        if let Some(bsdf_pdf) = prev_bsdf_pdf {
                            let env_pdf = hdri.pdf(ray.dir);
                            let w_mis = if env_pdf > 0.0 {
                                power_heuristic(bsdf_pdf, env_pdf)
                            } else {
                                1.0
                            };
                            scale3(rad, w_mis)
                        } else {
                            rad
                        }
                    } else {
                        rad
                    }
                } else if let Some(sky) = &scene.sky {
                    sky_radiance(sky, ray.dir)
                } else {
                    [0.04, 0.04, 0.04]
                };
                add_scaled3(&mut sample_rad, throughput, env);
                break;
            };

            if bounce == 0 {
                albedo_sum = add3(albedo_sum, mat.base_color);
                normal_sum = add3(normal_sum, shading_normal);
                depth_sum += hit.t;
                if want_authored_occlusion {
                    authored_occlusion_sum += if hit.has_uv && !opts.clay_override {
                        maps.get(hit.mat_id).map_or(1.0, |m| m.authored_occlusion(hit.uv, footprint, None))
                    } else {
                        1.0
                    };
                }
                hit_count += 1;
                if obj_id == 0 {
                    obj_id = hit.instance_id.saturating_add(1);
                }
            }

            add_scaled3(&mut sample_rad, throughput, mat.emissive);

            let wo = scale3(ray.dir, -1.0);

            // Next Event Estimation: direct light sources
            if !scene.lights.is_empty() {
                let u_pick = rng.next_f32();
                let u_pos = rng.next_2d();
                if let Some(ls) = scene.lights.sample(hit.world_pos, u_pick, u_pos) {
                    let n_dot_wi = dot3(shading_normal, ls.wi);
                    if n_dot_wi > 0.0 && ls.pdf > 0.0 {
                        let shadow_origin = add3(hit.world_pos, scale3(hit.geom_normal, 1e-4));
                        let shadow_ray = Ray {
                            origin: shadow_origin,
                            dir: ls.wi,
                        };
                        let t_max_shadow = (ls.dist - 2e-4).max(1e-4);
                        if !scene
                            .tlas
                            .occluded_filtered(&shadow_ray, 1e-4, t_max_shadow, t_ray, &shadow_filter)
                        {
                            let (f, bsdf_pdf) =
                                eval_bsdf_sided(&mat, shading_normal, wo, ls.wi, hit.front_face);
                            let w_mis = if ls.is_delta {
                                1.0
                            } else {
                                power_heuristic(ls.pdf, bsdf_pdf)
                            };
                            let contrib =
                                scale3(mul3(f, ls.radiance), n_dot_wi * w_mis / ls.pdf);
                            add_scaled3(&mut sample_rad, throughput, contrib);
                        }
                    }
                }
            }

            // Next Event Estimation: HDRI environment
            if let Some(hdri) = &scene.hdri {
                if hdri.light_strength > 0.0 {
                    let (wi, rad, env_pdf) = hdri.sample(rng.next_2d());
                    let n_dot_wi = dot3(shading_normal, wi);
                    if n_dot_wi > 0.0 && env_pdf > 0.0 {
                        let shadow_origin = add3(hit.world_pos, scale3(hit.geom_normal, 1e-4));
                        let shadow_ray = Ray {
                            origin: shadow_origin,
                            dir: wi,
                        };
                        if !scene
                            .tlas
                            .occluded_filtered(&shadow_ray, 1e-4, 1e9, t_ray, &shadow_filter)
                        {
                            let (f, bsdf_pdf) =
                                eval_bsdf_sided(&mat, shading_normal, wo, wi, hit.front_face);
                            let w_mis = power_heuristic(env_pdf, bsdf_pdf);
                            let contrib = scale3(mul3(f, rad), n_dot_wi * w_mis / env_pdf);
                            add_scaled3(&mut sample_rad, throughput, contrib);
                        }
                    }
                }
            }

            // BSDF indirect bounce
            let u_lobe = rng.next_f32();
            let u_bsdf = rng.next_2d();
            let Some(bs) = sample_bsdf(
                &mat,
                shading_normal,
                wo,
                hit.front_face,
                u_lobe,
                u_bsdf,
            ) else {
                break;
            };
            if bs.pdf <= 0.0 || !bs.pdf.is_finite() {
                break;
            }
            let cos_i = dot3(shading_normal, bs.wi).abs();
            let factor = scale3(bs.f, cos_i / bs.pdf);
            throughput = mul3(throughput, factor);
            prev_bsdf_pdf = if bs.is_delta { None } else { Some(bs.pdf) };

            let sign = if dot3(bs.wi, hit.geom_normal) >= 0.0 {
                1.0
            } else {
                -1.0
            };
            if sign < 0.0 && mat.transmission > 0.0 {
                if hit.front_face {
                    medium_sigma_a = mat.absorption;
                } else {
                    medium_sigma_a = [0.0; 3];
                }
            }
            ray = Ray {
                origin: add3(hit.world_pos, scale3(hit.geom_normal, sign * 1e-4)),
                dir: bs.wi,
            };

            if bounce >= 2 {
                let p = throughput[0]
                    .max(throughput[1])
                    .max(throughput[2])
                    .clamp(0.05, 0.95);
                if rng.next_f32() >= p {
                    break;
                }
                throughput = scale3(throughput, 1.0 / p);
            }
        }

        let clamped = clamp_fireflies(sanitize_rgb(sample_rad), opts.firefly_clamp);
        n_samples += 1;
        let nf = n_samples as f32;
        for c in 0..3 {
            mean_rgb[c] += (clamped[c] - mean_rgb[c]) / nf;
        }
        let luma = luminance(clamped);
        let delta = luma - luma_mean;
        luma_mean += delta / nf;
        let delta2 = luma - luma_mean;
        luma_m2 += delta * delta2;
        alpha_sum += sample_alpha;

        if (s + 1) % 8 == 0 && s >= 15 && opts.adaptive_threshold > 0.0 {
            let std_dev = (luma_m2 / nf).sqrt();
            if std_dev / (luma_mean + 0.05) < opts.adaptive_threshold {
                break;
            }
        }
    }

    let nf = (n_samples.max(1)) as f32;
    let albedo = if hit_count > 0 {
        scale3(albedo_sum, 1.0 / hit_count as f32)
    } else {
        [0.0; 3]
    };
    let normal = if hit_count > 0 {
        normalize3(normal_sum)
    } else {
        [0.0; 3]
    };
    let depth = if hit_count > 0 {
        depth_sum / hit_count as f32
    } else {
        f32::INFINITY
    };
    let alpha = (alpha_sum / nf).clamp(0.0, 1.0);
    let variance = if n_samples >= 2 {
        luma_m2 / ((n_samples as f32) * ((n_samples - 1) as f32))
    } else {
        0.0
    };

    let authored_occlusion = if want_authored_occlusion && hit_count > 0 {
        authored_occlusion_sum / hit_count as f32
    } else {
        1.0
    };
    (mean_rgb, albedo, normal, depth, alpha, obj_id, variance, authored_occlusion)
}

#[allow(clippy::too_many_arguments)]
fn render_tile(
    scene: &PtScene,
    cam: &PtCamera,
    opts: &PtRenderOpts,
    maps: &[PreparedMaterial<'_>],
    want_authored_occlusion: bool,
    tx: usize,
    ty: usize,
    w: usize,
    h: usize,
) -> TileOut {
    let x0 = tx * TILE_SIZE;
    let y0 = ty * TILE_SIZE;
    let tw = (w - x0).min(TILE_SIZE);
    let th = (h - y0).min(TILE_SIZE);
    let len = tw * th;

    let mut beauty = Vec::with_capacity(len);
    let mut albedo = Vec::with_capacity(len);
    let mut normal = Vec::with_capacity(len);
    let mut depth = Vec::with_capacity(len);
    let mut alpha = Vec::with_capacity(len);
    let mut object_id = Vec::with_capacity(len);
    let mut variance = Vec::with_capacity(len);
    let mut authored_occlusion = if want_authored_occlusion {
        Vec::with_capacity(len)
    } else {
        Vec::new()
    };

    for dy in 0..th {
        let py = y0 + dy;
        for dx in 0..tw {
            let px = x0 + dx;
            let (b, a, n, d, al, oid, var, occ) =
                trace_pixel(scene, cam, opts, maps, want_authored_occlusion, px, py, w);
            if want_authored_occlusion {
                authored_occlusion.push(occ);
            }
            beauty.push(b);
            albedo.push(a);
            normal.push(n);
            depth.push(d);
            alpha.push(al);
            object_id.push(oid);
            variance.push(var);
        }
    }

    TileOut {
        x0,
        y0,
        tw,
        th,
        beauty,
        albedo,
        normal,
        depth,
        alpha,
        object_id,
        variance,
        authored_occlusion,
    }
}

/// Renders `scene` from `cam` using the 8-core tiled Monte-Carlo path tracer and Cinema Compositor.
pub fn render_pt(scene: &PtScene, cam: &PtCamera, opts: &PtRenderOpts) -> Frame {
    render_pt_with_material_textures(scene, cam, opts, MaterialTextureOptions::default()).frame
}

/// Path traces with explicit material samplers. Requested authored AO is an independent
/// first-hit data buffer and is never injected into physical beauty or denoising.
pub fn render_pt_with_material_textures(
    scene: &PtScene,
    cam: &PtCamera,
    opts: &PtRenderOpts,
    mut tex_opts: MaterialTextureOptions<'_>,
) -> FrameWithMaterialData {
    let make_empty = |width, height| FrameWithMaterialData {
        frame: Frame {
            width,
            height,
            rgba: Vec::new(),
            depth: Vec::new(),
            object_id: Vec::new(),
            normal: Vec::new(),
            albedo: Vec::new(),
        },
        authored_occlusion: Vec::new(),
    };
    let w = cam.width;
    let h = cam.height;
    let Some(total) = w.checked_mul(h) else { return make_empty(0, 0); };
    if total == 0 {
        return make_empty(w, h);
    }

    let want_authored_occlusion = tex_opts.authored_occlusion_aov;
    if !want_authored_occlusion {
        tex_opts.occlusion = &[];
    }
    let maps: Vec<_> = scene.mats.iter().enumerate().map(|(id, mat)| {
        PreparedMaterial::new(
            mat.base_color_tex.as_ref(), mat.emissive_tex.as_ref(), mat.orm_tex.as_ref(),
            mat.normal_tex.as_ref(), id, tex_opts,
        )
    }).collect();
    let mut authored_occlusion = if want_authored_occlusion { vec![1.0; total] } else { Vec::new() };
    let mut beauty = vec![[0.0_f32; 3]; total];
    let mut albedo_aov = vec![[0.0_f32; 3]; total];
    let mut normal_aov = vec![[0.0_f32; 3]; total];
    let mut depth = vec![0.0_f32; total];
    let mut alpha = vec![1.0_f32; total];
    let mut object_id = vec![0_u32; total];
    let mut variance = vec![0.0_f32; total];

    let tiles_x = (w + TILE_SIZE - 1) / TILE_SIZE;
    let tiles_y = (h + TILE_SIZE - 1) / TILE_SIZE;
    let total_tiles = tiles_x * tiles_y;
    let n_threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get().clamp(1, 8))
        .min(total_tiles.max(1));
    let next_tile = AtomicUsize::new(0);

    let tile_batches: Vec<Vec<TileOut>> = std::thread::scope(|s| {
        let mut handles = Vec::with_capacity(n_threads);
        for _ in 0..n_threads {
            handles.push(s.spawn(|| {
                let mut out = Vec::new();
                loop {
                    let idx = next_tile.fetch_add(1, Ordering::Relaxed);
                    if idx >= total_tiles {
                        break;
                    }
                    let ty = idx / tiles_x;
                    let tx = idx % tiles_x;
                    out.push(render_tile(scene, cam, opts, &maps, want_authored_occlusion, tx, ty, w, h));
                }
                out
            }));
        }
        handles
            .into_iter()
            .filter_map(|handle| handle.join().ok())
            .collect()
    });

    for batch in tile_batches {
        for tile in batch {
            for dy in 0..tile.th {
                let dst_row = (tile.y0 + dy) * w + tile.x0;
                let src_row = dy * tile.tw;
                for dx in 0..tile.tw {
                    let dst = dst_row + dx;
                    let src = src_row + dx;
                    beauty[dst] = tile.beauty[src];
                    albedo_aov[dst] = tile.albedo[src];
                    normal_aov[dst] = tile.normal[src];
                    depth[dst] = tile.depth[src];
                    alpha[dst] = tile.alpha[src];
                    object_id[dst] = tile.object_id[src];
                    variance[dst] = tile.variance[src];
                    if want_authored_occlusion {
                        authored_occlusion[dst] = tile.authored_occlusion[src];
                    }
                }
            }
        }
    }

    if opts.denoise && opts.samples >= 4 {
        denoise_atrous_var(&mut beauty, &albedo_aov, &normal_aov, &depth, &variance, w, h, 5);
    }

    // Phase 1 Cinema Compositor
    if opts.cinema.mist_depth.is_finite() && opts.cinema.mist_depth > 0.0 {
        mist_haze(
            &mut beauty,
            &depth,
            w,
            h,
            opts.cinema.mist_start,
            opts.cinema.mist_depth,
            opts.cinema.mist_color,
            opts.cinema.mist_quadratic,
        );
    }

    if let Some(ref ol) = opts.outline {
        crate::post::apply_outline(
            &mut beauty,
            &depth,
            &normal_aov,
            &object_id,
            &albedo_aov,
            w,
            h,
            ol,
        );
    }

    let exposure = if opts.exposure.is_finite() && opts.exposure > 0.0 {
        opts.exposure
    } else {
        1.0
    };
    for px in &mut beauty {
        px[0] *= exposure;
        px[1] *= exposure;
        px[2] *= exposure;
    }

    if opts.bloom.is_finite() && opts.bloom > 0.0 {
        bloom(&mut beauty, w, h, 1.0, opts.bloom);
        if opts.film_transparent {
            for i in 0..total {
                if alpha[i] == 0.0 {
                    beauty[i] = [0.0, 0.0, 0.0];
                }
            }
        }
    }

    if opts.cinema.glare_streaks.is_finite() && opts.cinema.glare_streaks > 0.0 {
        glare_streaks(
            &mut beauty,
            w,
            h,
            opts.cinema.glare_threshold,
            opts.cinema.glare_streaks,
            opts.cinema.glare_length,
        );
    }

    if opts.vignette.is_finite() && opts.vignette > 0.0 {
        vignette(&mut beauty, w, h, opts.vignette);
    }

    if opts.cinema.lift != [0.0; 3]
        || opts.cinema.gamma != [1.0; 3]
        || opts.cinema.gain != [1.0; 3]
        || (opts.cinema.saturation - 1.0).abs() > 1e-6
    {
        color_grade(
            &mut beauty,
            opts.cinema.lift,
            opts.cinema.gamma,
            opts.cinema.gain,
            opts.cinema.saturation,
        );
    }

    if !opts.stylize.is_empty() {
        crate::post::apply_stylize_pre_tonemap(&mut beauty, w, h, &opts.stylize);
    }

    let mut disp: Vec<[f32; 3]> = beauty
        .iter()
        .map(|&c| linear3_to_srgb(opts.tonemap.apply(c)))
        .collect();

    if (opts.cinema.lens_distortion.is_finite() && opts.cinema.lens_distortion != 0.0)
        || (opts.cinema.dispersion.is_finite() && opts.cinema.dispersion != 0.0)
    {
        lens_distortion(
            &mut disp,
            w,
            h,
            opts.cinema.lens_distortion,
            opts.cinema.dispersion,
            opts.cinema.lens_fit,
        );
    }

    if opts.grain.is_finite() && opts.grain > 0.0 {
        film_grain(&mut disp, w, h, opts.grain, opts.grain_seed);
    }

    if !opts.stylize.is_empty() {
        crate::post::apply_stylize_post_tonemap(&mut disp, w, h, &opts.stylize);
    }

    let mut rgba = Vec::with_capacity(total * 4);
    for i in 0..total {
        let srgb = disp[i];
        if opts.dither {
            let x = i % w;
            let y = i / w;
            rgba.push(dither_to_u8(srgb[0], x, y));
            rgba.push(dither_to_u8(srgb[1], x, y));
            rgba.push(dither_to_u8(srgb[2], x, y));
        } else {
            rgba.push((srgb[0].clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            rgba.push((srgb[1].clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            rgba.push((srgb[2].clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
        }
        rgba.push((alpha[i].clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
    }

    FrameWithMaterialData {
        frame: Frame {
            width: w,
            height: h,
            rgba,
            depth,
            object_id,
            normal: normal_aov,
            albedo: albedo_aov,
        },
        authored_occlusion,
    }
}

#[inline]
fn beer_lambert(sigma: [f32; 3], t: f32) -> [f32; 3] {
    [
        (-sigma[0].max(0.0) * t).exp(),
        (-sigma[1].max(0.0) * t).exp(),
        (-sigma[2].max(0.0) * t).exp(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pt::accel::{Blas, Instance, PtTri};
    use crate::pt::lights::PtLight;

    fn make_quad(p0: [f32; 3], p1: [f32; 3], p2: [f32; 3], p3: [f32; 3], n: [f32; 3]) -> Vec<PtTri> {
        vec![
            PtTri {
                p: [p0, p1, p2],
                n: [n, n, n],
                uv: [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
                has_uv: true,
            },
            PtTri {
                p: [p0, p2, p3],
                n: [n, n, n],
                uv: [[0.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                has_uv: true,
            },
        ]
    }

    fn build_cornell_box_scene() -> PtScene {
        // Box from [-1, 1] in x, y, z; open front at z = +1.
        let floor = make_quad(
            [-1.0, -1.0, -1.0],
            [1.0, -1.0, -1.0],
            [1.0, -1.0, 1.0],
            [-1.0, -1.0, 1.0],
            [0.0, 1.0, 0.0],
        );
        let ceiling = make_quad(
            [-1.0, 1.0, 1.0],
            [1.0, 1.0, 1.0],
            [1.0, 1.0, -1.0],
            [-1.0, 1.0, -1.0],
            [0.0, -1.0, 0.0],
        );
        let back_wall = make_quad(
            [-1.0, -1.0, -1.0],
            [-1.0, 1.0, -1.0],
            [1.0, 1.0, -1.0],
            [1.0, -1.0, -1.0],
            [0.0, 0.0, 1.0],
        );
        let left_red = make_quad(
            [-1.0, -1.0, 1.0],
            [-1.0, 1.0, 1.0],
            [-1.0, 1.0, -1.0],
            [-1.0, -1.0, -1.0],
            [1.0, 0.0, 0.0],
        );
        let right_white = make_quad(
            [1.0, -1.0, -1.0],
            [1.0, 1.0, -1.0],
            [1.0, 1.0, 1.0],
            [1.0, -1.0, 1.0],
            [-1.0, 0.0, 0.0],
        );

        let mut white_tris = Vec::new();
        white_tris.extend(floor);
        white_tris.extend(ceiling);
        white_tris.extend(back_wall);
        white_tris.extend(right_white);

        let blas_white = Blas::build(white_tris);
        let blas_red = Blas::build(left_red);

        let instances = vec![
            Instance::identity(0, 0, 1),
            Instance::identity(1, 1, 2),
        ];
        let tlas = Tlas::build(vec![blas_white, blas_red], instances);

        let white_mat = PtSurfaceMat {
            bsdf: PtMat {
                base_color: [0.8, 0.8, 0.8],
                roughness: 0.9,
                ..PtMat::default()
            },
            ..PtSurfaceMat::default()
        };
        let red_mat = PtSurfaceMat {
            bsdf: PtMat {
                base_color: [0.85, 0.05, 0.05],
                roughness: 0.9,
                ..PtMat::default()
            },
            ..PtSurfaceMat::default()
        };

        let lights = LightSampler::build(vec![PtLight::AreaDisk {
            pos: [0.0, 0.95, 0.0],
            dir: [0.0, -1.0, 0.0],
            color: [1.0, 0.95, 0.9],
            intensity: 18.0,
            radius: 0.35,
            spread_cos: 0.0,
            visible_camera: false,
        }]);

        PtScene {
            tlas,
            mats: vec![white_mat, red_mat],
            lights,
            hdri: None,
            sky: None,
        }
    }

    #[test]
    fn pt_cornell_like_box_renders_lit_and_bounced_gi() {
        let scene = build_cornell_box_scene();
        let w = 48;
        let h = 48;
        let cam = PtCamera::pinhole([0.0, 0.0, 2.4], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0], 50.0, w, h);
        let opts = PtRenderOpts {
            samples: 64,
            max_bounces: 4,
            denoise: false,
            adaptive_threshold: 0.0,
            dither: false,
            tonemap: Tonemap::None,
            ..PtRenderOpts::default()
        };

        let frame = render_pt(&scene, &cam, &opts);
        assert_eq!(frame.width, w);
        assert_eq!(frame.height, h);
        assert_eq!(frame.rgba.len(), w * h * 4);
        assert_eq!(frame.depth.len(), w * h);
        assert_eq!(frame.object_id.len(), w * h);
        assert_eq!(frame.normal.len(), w * h);
        assert_eq!(frame.albedo.len(), w * h);

        let non_black = frame
            .rgba
            .chunks_exact(4)
            .filter(|px| px[0] > 10 || px[1] > 10 || px[2] > 10)
            .count();
        assert!(non_black > (w * h) / 2, "expected lit scene, got {non_black} non-black pixels");

        // Check floor near the left red wall has red color bleed (R > B) and unit normal.
        let floor_left_y = 43;
        let floor_left_x = 10;
        let hit_px = floor_left_y * w + floor_left_x;
        assert_ne!(frame.object_id[hit_px], 0);
        let n = frame.normal[hit_px];
        let n_len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        assert!(
            (0.99..=1.01).contains(&n_len),
            "expected unit normal on hit pixel, got len={n_len} ({n:?})"
        );
        let idx = hit_px * 4;
        let r = frame.rgba[idx];
        let b = frame.rgba[idx + 2];
        assert!(
            r > b,
            "expected red GI bleed on floor near red wall, got R={r}, B={b}"
        );
    }

    #[test]
    fn pt_clay_override_and_transparent_background() {
        let floor = make_quad(
            [-0.5, -0.5, 0.0],
            [0.5, -0.5, 0.0],
            [0.5, 0.5, 0.0],
            [-0.5, 0.5, 0.0],
            [0.0, 0.0, 1.0],
        );
        let blas = Blas::build(floor);
        let tlas = Tlas::build(vec![blas], vec![Instance::identity(0, 0, 1)]);
        let red_mat = PtSurfaceMat {
            bsdf: PtMat {
                base_color: [0.95, 0.02, 0.02],
                roughness: 0.8,
                ..PtMat::default()
            },
            ..PtSurfaceMat::default()
        };
        let lights = LightSampler::build(vec![PtLight::Sun {
            dir: [0.0, 0.0, 1.0],
            color: [1.0, 1.0, 1.0],
            intensity: 3.0,
            angular_radius_rad: 0.01,
        }]);
        let scene = PtScene {
            tlas,
            mats: vec![red_mat],
            lights,
            hdri: None,
            sky: None,
        };

        let w = 32;
        let h = 32;
        let cam = PtCamera::pinhole([0.0, 0.0, 3.0], [0.0, 0.0, 0.0], [0.0, 1.0, 0.0], 50.0, w, h);
        let opts = PtRenderOpts {
            samples: 8,
            max_bounces: 2,
            denoise: false,
            clay_override: true,
            film_transparent: true,
            dither: false,
            ..PtRenderOpts::default()
        };

        let frame = render_pt(&scene, &cam, &opts);
        // Corner pixel misses geometry -> alpha == 0
        assert_eq!(frame.rgba[3], 0, "expected transparent background at corner");
        assert_eq!(frame.object_id[0], 0);

        // Center pixel hits geometry -> clay neutral (R ~= G ~= B) and opaque
        let center = (16 * w + 16) * 4;
        let r = frame.rgba[center] as i32;
        let g = frame.rgba[center + 1] as i32;
        let b = frame.rgba[center + 2] as i32;
        let a = frame.rgba[center + 3];
        assert_eq!(a, 255);
        assert!(r > 50, "expected lit clay center, got R={r}");
        assert!((r - g).abs() <= 2 && (g - b).abs() <= 2, "expected neutral clay, got ({r}, {g}, {b})");
    }

    #[test]
    fn alpha_cutout_shadow_passes_light() {
        // Floor at y = 0, cutout blocker at y = 1 (alpha = 0 everywhere), sun straight overhead.
        let floor = make_quad(
            [-2.0, 0.0, -2.0],
            [-2.0, 0.0, 2.0],
            [2.0, 0.0, 2.0],
            [2.0, 0.0, -2.0],
            [0.0, 1.0, 0.0],
        );
        let blocker = make_quad(
            [-2.0, 1.0, -2.0],
            [-2.0, 1.0, 2.0],
            [2.0, 1.0, 2.0],
            [2.0, 1.0, -2.0],
            [0.0, 1.0, 0.0],
        );
        let tlas = Tlas::build(
            vec![Blas::build(floor), Blas::build(blocker)],
            vec![Instance::identity(0, 0, 1), Instance::identity(1, 1, 2)],
        );

        let floor_mat = PtSurfaceMat {
            bsdf: PtMat {
                base_color: [0.8, 0.8, 0.8],
                roughness: 0.9,
                ..PtMat::default()
            },
            ..PtSurfaceMat::default()
        };
        let cutout_tex = TexIn {
            width: 2,
            height: 2,
            rgba: vec![255, 255, 255, 0, 255, 255, 255, 0, 255, 255, 255, 0, 255, 255, 255, 0],
        };
        let blocker_mat = PtSurfaceMat {
            bsdf: PtMat {
                base_color: [0.1, 0.1, 0.1],
                roughness: 0.9,
                ..PtMat::default()
            },
            base_color_tex: Some(cutout_tex),
            alpha_cutoff: Some(0.5),
            ..PtSurfaceMat::default()
        };

        let lights = LightSampler::build(vec![PtLight::Sun {
            dir: [0.0, 1.0, 0.0],
            color: [1.0, 1.0, 1.0],
            intensity: 4.0,
            angular_radius_rad: 0.0,
        }]);
        let scene = PtScene {
            tlas,
            mats: vec![floor_mat, blocker_mat],
            lights,
            hdri: None,
            sky: None,
        };

        let w = 16;
        let h = 16;
        let cam = PtCamera::pinhole([0.0, 4.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, -1.0], 50.0, w, h);
        let opts = PtRenderOpts {
            samples: 8,
            max_bounces: 2,
            denoise: false,
            adaptive_threshold: 0.0,
            dither: false,
            tonemap: Tonemap::None,
            ..PtRenderOpts::default()
        };
        let frame = render_pt(&scene, &cam, &opts);
        let center = (8 * w + 8) * 4;
        assert!(
            frame.rgba[center] > 100,
            "expected sun light to pass through alpha_cutoff=0.5 quad, got R={}",
            frame.rgba[center]
        );
    }

    #[test]
    fn transmissive_shell_passes_direct_light() {
        // Floor at y = 0, transmissive dielectric quad at y = 1 (cornea/glass), sun overhead.
        let floor = make_quad(
            [-2.0, 0.0, -2.0],
            [-2.0, 0.0, 2.0],
            [2.0, 0.0, 2.0],
            [2.0, 0.0, -2.0],
            [0.0, 1.0, 0.0],
        );
        let blocker = make_quad(
            [-2.0, 1.0, -2.0],
            [-2.0, 1.0, 2.0],
            [2.0, 1.0, 2.0],
            [2.0, 1.0, -2.0],
            [0.0, 1.0, 0.0],
        );
        let tlas = Tlas::build(
            vec![Blas::build(floor), Blas::build(blocker)],
            vec![Instance::identity(0, 0, 1), Instance::identity(1, 1, 2)],
        );

        let floor_mat = PtSurfaceMat {
            bsdf: PtMat {
                base_color: [0.8, 0.8, 0.8],
                roughness: 0.9,
                ..PtMat::default()
            },
            ..PtSurfaceMat::default()
        };
        let glass_mat = PtSurfaceMat {
            bsdf: PtMat {
                base_color: [1.0, 1.0, 1.0],
                transmission: 1.0,
                ior: 1.376,
                roughness: 0.01,
                ..PtMat::default()
            },
            ..PtSurfaceMat::default()
        };

        let lights = LightSampler::build(vec![PtLight::Sun {
            dir: [0.0, 1.0, 0.0],
            color: [1.0, 1.0, 1.0],
            intensity: 4.0,
            angular_radius_rad: 0.0,
        }]);
        let scene = PtScene {
            tlas,
            mats: vec![floor_mat, glass_mat],
            lights,
            hdri: None,
            sky: None,
        };

        let w = 16;
        let h = 16;
        let cam = PtCamera::pinhole([0.0, 4.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, -1.0], 50.0, w, h);
        let opts = PtRenderOpts {
            samples: 8,
            max_bounces: 4,
            denoise: false,
            adaptive_threshold: 0.0,
            dither: false,
            tonemap: Tonemap::None,
            ..PtRenderOpts::default()
        };
        let frame = render_pt(&scene, &cam, &opts);
        let center = (8 * w + 8) * 4;
        assert!(
            frame.rgba[center] > 100,
            "expected sun light to pass through transmissive dielectric shell, got R={}",
            frame.rgba[center]
        );
    }

    #[test]
    fn absorbing_glass_attenuates_through_cutout_card() {
        let atten = beer_lambert([2.0, 0.0, 0.0], 0.5);
        let expected_r = (-1.0_f32).exp();
        assert!(
            (atten[0] - expected_r).abs() < 1e-5,
            "expected R={expected_r}, got {}",
            atten[0]
        );
        assert!((atten[1] - 1.0).abs() < 1e-6);
        assert!((atten[2] - 1.0).abs() < 1e-6);
    }
}
