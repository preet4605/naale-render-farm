//! Lit PBR software renderer bridge backed by `sculta-render`.

use std::collections::HashMap;
use std::sync::Arc;

use crate::anim::{AnimConstraint, CameraShakeSpec, Pose, mat3_mul_vec3, apply_pose_to_point, eval_node_pose};
use crate::export::{srgb_rgba_to_linear, srgb_to_linear};
use crate::instancing::quat_to_mat3;
use crate::lighting::{CameraLens, CinemaLook, CinemaPost, LightKind, PostTonemap};
use crate::math::Vec3;
use crate::mesh::{Material, MaterialMod, Pivot, Texture};
use crate::scene::Scene;
use sculta_anim::shake::{eval_camera_shake, ShakePreset};
use sculta_render::color::{linear3_to_srgb, Tonemap};
use sculta_render::pt::accel::{Blas, Instance, PtTri, Tlas};
use sculta_render::pt::bsdf::PtMat;
use sculta_render::pt::camera::{PtCamera, PtLens};
use sculta_render::pt::integrator::{
    render_pt_with_material_textures, PtRenderOpts, PtScene, PtSurfaceMat,
};
use sculta_render::pt::lights::{HdriEnv, LightSampler, PtLight};
use sculta_render::pt::volume::{NoiseVolume, VolumeBox};
use sculta_render::proc_surface::SurfaceMod;
use sculta_render::raster::{
    render_with_material_textures_and_vfx, CameraIn, CinemaOpts, FrameWithMaterialData, LightIn, MatIn,
    MaterialOcclusionIn, MeshIn, RenderOpts, TexIn, ToonOpts,
};
pub use sculta_render::raster::vfx::VfxPrimitive;
use sculta_render::sky::SkyParams;
use sculta_render::texture::{MaterialSamplers, MaterialTextureOptions, TextureSampler};

const MAX_TEX_PIXELS: u64 = 16_777_216;
const MAX_DECODE_CACHE_BYTES: usize = 48 * 1024 * 1024;
const MAX_DECODE_CACHE_ENTRIES: usize = 128;

type DecodeKey = (&'static str, Arc<[u8]>);

#[derive(Default, Clone)]
struct MeshBucket {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 3]>,
    indices: Vec<u32>,
}

struct OwnedMesh {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    colors: Vec<[f32; 3]>,
    indices: Vec<u32>,
    material: usize,
    is_static: bool,
}

fn zup_to_yup(v: [f32; 3]) -> [f32; 3] {
    [v[0], v[2], -v[1]]
}

fn mesh_bbox_centre(verts: &[Vec3]) -> Option<[f64; 3]> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut any = false;
    for v in verts {
        if v.x.is_finite() && v.y.is_finite() && v.z.is_finite() {
            lo[0] = lo[0].min(v.x);
            lo[1] = lo[1].min(v.y);
            lo[2] = lo[2].min(v.z);
            hi[0] = hi[0].max(v.x);
            hi[1] = hi[1].max(v.y);
            hi[2] = hi[2].max(v.z);
            any = true;
        }
    }
    any.then(|| [0.5 * (lo[0] + hi[0]), 0.5 * (lo[1] + hi[1]), 0.5 * (lo[2] + hi[2])])
}

fn build_rest_positions(scene: &Scene) -> HashMap<String, [f64; 3]> {
    let mut rest = HashMap::new();
    let part_count = scene.part_names().len();
    for (idx, node) in scene.placed_nodes().enumerate() {
        if idx < part_count {
            if let Some(c) = mesh_bbox_centre(&node.mesh.verts) {
                rest.insert(node.name.to_string(), c);
            }
        } else {
            rest.entry(node.name.to_string())
                .or_insert(node.trs.translation);
        }
    }
    for l in &scene.lighting.lights {
        rest.entry(l.name.clone())
            .or_insert([l.at.x, l.at.y, l.at.z]);
    }
    if let Some(c) = &scene.lighting.camera {
        rest.entry("camera".to_string())
            .or_insert([c.eye.x, c.eye.y, c.eye.z]);
    }
    for nc in &scene.lighting.cameras {
        rest.entry(nc.name.clone())
            .or_insert([nc.eye.x, nc.eye.y, nc.eye.z]);
    }
    rest
}

fn apply_pose_to_normal(n: Vec3, pose: &Pose, rot_mat: Option<[[f64; 3]; 3]>) -> Vec3 {
    let sn = if pose.has_scale {
        Vec3::new(
            if pose.scale[0].abs() > 1e-12 {
                n.x / pose.scale[0]
            } else {
                0.0
            },
            if pose.scale[1].abs() > 1e-12 {
                n.y / pose.scale[1]
            } else {
                0.0
            },
            if pose.scale[2].abs() > 1e-12 {
                n.z / pose.scale[2]
            } else {
                0.0
            },
        )
    } else {
        n
    };
    let rn = if let Some(r) = rot_mat {
        mat3_mul_vec3(r, sn)
    } else {
        sn
    };
    if rn.len_sq() > 1e-18 {
        rn.normalized()
    } else {
        n
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// Decode a present image or report the slot and cause. Texture colour space is determined
/// later by the material slot, so a shared source image is only decoded once per context.
fn decode_tex(
    ctx: &mut LitRenderContext,
    mat: &Material,
    slot: &'static str,
    tex: Option<&Texture>,
) -> Result<(Option<TexIn>, TextureSampler), String> {
    let Some(t) = tex else { return Ok((None, TextureSampler::default())); };
    let error = |cause: &str| {
        format!("material '{}' {slot} texture '{}' ({}): {cause}", mat.name, t.name, t.mime)
    };
    let sampler = TextureSampler::from_gltf(t.sampler).map_err(|e| error(&e))?;
    let key = (t.mime, Arc::clone(&t.data));
    if let Some(cached) = ctx.decoded_textures.get(&key) {
        return Ok((Some(cached.clone()), sampler));
    }

    let decoded = match t.mime {
        "image/png" => sculta_tex::png::decode_png(&t.data, MAX_TEX_PIXELS)
            .map_err(|e| error(&format!("PNG decode failed: {e}")))?,
        "image/jpeg" | "image/jpg" => sculta_tex::jpeg::decode_jpeg(&t.data, MAX_TEX_PIXELS)
            .map_err(|e| error(&format!("JPEG decode failed: {e}")))?,
        _ => return Err(error("unsupported image MIME type (expected PNG or JPEG)")),
    };
    let tex = TexIn {
        width: decoded.width as usize,
        height: decoded.height as usize,
        rgba: decoded.data,
    };

    let cost = tex.rgba.len().saturating_add(t.data.len());
    if cost <= MAX_DECODE_CACHE_BYTES {
        if ctx.decoded_textures.len() >= MAX_DECODE_CACHE_ENTRIES
            || ctx.decoded_texture_bytes.saturating_add(cost) > MAX_DECODE_CACHE_BYTES
        {
            ctx.decoded_textures.clear();
            ctx.decoded_texture_bytes = 0;
        }
        ctx.decoded_texture_bytes += cost;
        ctx.decoded_textures.insert(key, tex.clone());
    }
    Ok((Some(tex), sampler))
}

/// Map a Sculta material. Keep sampler selection independent of shared image bytes.
fn map_material(
    ctx: &mut LitRenderContext,
    mat: &Material,
) -> Result<(MatIn, MaterialSamplers, Option<MaterialOcclusionIn>), String> {
    let (base_color_tex, base_color) = decode_tex(ctx, mat, "base-color", mat.base_color_tex.as_ref())?;
    let (emissive_tex, emissive) = decode_tex(ctx, mat, "emissive", mat.emissive_tex.as_ref())?;
    let (normal_tex, normal) = decode_tex(ctx, mat, "normal", mat.normal_tex.as_ref())?;
    let (orm_tex, orm) = decode_tex(ctx, mat, "ORM", mat.orm_tex.as_ref())?;
    let (occlusion_tex, occlusion) = decode_tex(ctx, mat, "occlusion", mat.occlusion_tex.as_ref())?;
    let separate_ao = (occlusion_tex.is_some() || mat.occlusion_strength != 1.0)
        .then_some(MaterialOcclusionIn { texture: occlusion_tex, strength: mat.occlusion_strength });
    let samplers = MaterialSamplers { base_color, emissive, orm, normal, occlusion };
    let em_s = mat.emissive_strength.max(0.0);
    let mapped = MatIn {
        base_color: srgb_rgba_to_linear(mat.color),
        base_color_tex,
        metallic: mat.metallic.clamp(0.0, 1.0),
        roughness: mat.roughness.clamp(0.0, 1.0),
        emissive: [
            srgb_to_linear(mat.emissive[0]) * em_s,
            srgb_to_linear(mat.emissive[1]) * em_s,
            srgb_to_linear(mat.emissive[2]) * em_s,
        ],
        emissive_tex,
        normal_tex,
        normal_scale: if mat.normal_scale.is_finite() {
            mat.normal_scale
        } else {
            1.0
        },
        orm_tex,
        clearcoat: mat.clearcoat.clamp(0.0, 1.0),
        clearcoat_roughness: mat.clearcoat_roughness.clamp(0.0, 1.0),
        sheen_color: [
            srgb_to_linear(mat.sheen_color[0]),
            srgb_to_linear(mat.sheen_color[1]),
            srgb_to_linear(mat.sheen_color[2]),
        ],
        sheen_roughness: mat.sheen_roughness.clamp(0.0, 1.0),
        alpha_cutoff: mat.alpha_cutoff.map(|c| c.clamp(0.0, 1.0)),
        surface_mods: mat
            .surface_mods
            .iter()
            .map(|sm| match *sm {
                MaterialMod::BotanicalLeaf { strength, tint, vein_attenuation } =>
                    SurfaceMod::BotanicalLeaf { strength, tint, vein_attenuation },
                MaterialMod::Weathering {
                    strength, color, roughness, scale, seed, ground, height, upward, runoff, coverage,
                } => SurfaceMod::Weathering {
                    strength,
                    color: color.map(srgb_to_linear),
                    roughness, scale, seed, ground, height, upward, runoff, coverage,
                },
                MaterialMod::WorldNoise {
                    scale, seed, octaves, repeat, color_amount, roughness_amount,
                } => SurfaceMod::WorldNoise {
                    scale, seed, octaves, repeat, color_amount, roughness_amount,
                },
                MaterialMod::SlopeTriplanar {
                    top_color,
                    side_color,
                    top_roughness,
                    side_roughness,
                    slope_start,
                    slope_end,
                    height_start,
                    height_end,
                    noise_scale,
                    noise_amp,
                } => SurfaceMod::SlopeTriplanar {
                    top_color,
                    side_color,
                    top_roughness,
                    side_roughness,
                    slope_start,
                    slope_end,
                    height_start,
                    height_end,
                    noise_scale,
                    noise_amp,
                },
                MaterialMod::AtmoRim {
                    color,
                    strength,
                    power,
                } => SurfaceMod::AtmoRim {
                    color,
                    strength,
                    power,
                },
                MaterialMod::SkinPores {
                    pore_scale,
                    pore_strength,
                    warmth_variation,
                    oiliness,
                } => SurfaceMod::SkinPores {
                    pore_scale,
                    pore_strength,
                    warmth_variation,
                    oiliness,
                },
            })
            .collect(),
    };
    Ok((mapped, samplers, separate_ao))
}

/// Path-tracer-only material parameters not carried by the raster [`MatIn`].
#[derive(Clone, Copy)]
struct PtMatExtra {
    transmission: f32,
    ior: f32,
    translucency: f32,
    sss: f32,
    sss_color: [f32; 3],
    sheen: f32,
    sheen_roughness: f32,
    anisotropy: f32,
    absorption: [f32; 3],
}

/// Map a Sculta [`Material`] to its path-tracer-only [`PtMatExtra`].
fn map_pt_extra(mat: &Material) -> PtMatExtra {
    let sheen = mat
        .sheen_color
        .iter()
        .map(|&c| srgb_to_linear(c))
        .fold(0.0f32, f32::max)
        .clamp(0.0, 1.0);
    PtMatExtra {
        transmission: mat.transmission.clamp(0.0, 1.0),
        ior: mat.ior.clamp(1.0, 3.0),
        translucency: mat.translucency.clamp(0.0, 1.0),
        sss: mat.sss.clamp(0.0, 1.0),
        sss_color: mat.sss_color,
        sheen,
        sheen_roughness: mat.sheen_roughness.clamp(0.0, 1.0),
        anisotropy: mat.anisotropy.clamp(-1.0, 1.0),
        absorption: mat.absorption,
    }
}

fn rotate_around_axis(v: Vec3, axis: Vec3, rad: f64) -> Vec3 {
    let (s, c) = rad.sin_cos();
    let dot = axis.dot(v);
    v * c + axis.cross(v) * s + axis * (dot * (1.0 - c))
}

fn apply_camera_shake(
    shakes: &[CameraShakeSpec],
    cam_name: &str,
    t: f64,
    mpu: f64,
    mut eye: Vec3,
    mut target: Vec3,
) -> (Vec3, Vec3, f64) {
    let scale = if mpu.is_finite() && mpu > 0.0 { mpu } else { 1.0 };
    let mut roll_deg = 0.0;
    for s in shakes {
        if s.camera != cam_name && s.camera != "*" && s.camera != "camera" {
            continue;
        }
        let Some(preset) = ShakePreset::parse(&s.preset) else {
            continue;
        };
        let (loc_m, rot_deg) = eval_camera_shake(preset, t, s.influence, s.speed);
        let loc = Vec3::new(loc_m[0] / scale, loc_m[1] / scale, loc_m[2] / scale);
        eye = eye + loc;
        target = target + loc;
        roll_deg += rot_deg[1];

        let view = target - eye;
        let dist = view.len();
        if dist > 1e-12 {
            let fwd = view * (1.0 / dist);
            let right_raw = fwd.cross(Vec3::new(0.0, 0.0, 1.0));
            let right = if right_raw.len_sq() > 1e-12 {
                right_raw.normalized()
            } else {
                Vec3::new(1.0, 0.0, 0.0)
            };
            let up = right.cross(fwd).normalized();
            let pitched = rotate_around_axis(fwd, right, rot_deg[0].to_radians());
            let yawed = rotate_around_axis(pitched, up, rot_deg[2].to_radians()).normalized();
            target = eye + yawed * dist;
        }
    }
    (eye, target, roll_deg)
}

fn apply_roll_yup(eye: [f32; 3], target: [f32; 3], roll_deg: f64) -> [f32; 3] {
    if !roll_deg.is_finite() || roll_deg.abs() <= 1e-12 {
        return [0.0, 1.0, 0.0];
    }
    let view = Vec3::new(
        f64::from(target[0] - eye[0]),
        f64::from(target[1] - eye[1]),
        f64::from(target[2] - eye[2]),
    );
    let dist = view.len();
    if dist <= 1e-12 {
        return [0.0, 1.0, 0.0];
    }
    let fwd = view * (1.0 / dist);
    let up = rotate_around_axis(Vec3::new(0.0, 1.0, 0.0), fwd, roll_deg.to_radians());
    let u = up.normalized();
    [u.x as f32, u.y as f32, u.z as f32]
}

fn eval_explicit_camera_state(
    scene: &Scene,
    has_anim: bool,
    cam_name: &str,
    c_eye: Vec3,
    c_target: Vec3,
    tt: f64,
    mpu: f64,
    rest_pos_of: &impl Fn(&str) -> Option<[f64; 3]>,
) -> (Vec3, Vec3, f64) {
    let (eye_sc, target_sc) = if has_anim {
        let mut cam_pose = scene.anim.pose_at(cam_name, tt, rest_pos_of);
        if let Some(q) = scene.anim.eval_quat(cam_name, tt) {
            cam_pose.rot = q;
            cam_pose.has_rot = true;
        }
        let eye_sc = if cam_pose.has_pos {
            Vec3::new(
                c_eye.x + cam_pose.pos[0],
                c_eye.y + cam_pose.pos[1],
                c_eye.z + cam_pose.pos[2],
            )
        } else {
            c_eye
        };
        let target_sc = if let Some(AnimConstraint::TrackTo { target, .. }) = scene
            .anim
            .constraints
            .iter()
            .find(|con| matches!(con, AnimConstraint::TrackTo { node, .. } if node == cam_name))
        {
            let tp = if scene.rig.has_bone(target) {
                crate::rig::bone_world_head_at(&scene.rig, &scene.anim, target, tt)
            } else {
                None
            }
            .unwrap_or_else(|| {
                let target_rest = rest_pos_of(target).unwrap_or([0.0, 0.0, 0.0]);
                scene.anim.world_position_at(target, tt, target_rest)
            });
            Vec3::new(tp[0], tp[1], tp[2])
        } else if cam_pose.has_rot {
            let diff = c_target - c_eye;
            let dist = diff.len();
            if dist > 1e-12 {
                let rest_fwd = diff * (1.0 / dist);
                let r = quat_to_mat3(cam_pose.rot);
                let fwd = mat3_mul_vec3(r, rest_fwd);
                eye_sc + fwd * dist
            } else {
                c_target
            }
        } else {
            c_target
        };
        (eye_sc, target_sc)
    } else {
        (c_eye, c_target)
    };
    apply_camera_shake(
        &scene.anim.camera_shakes,
        cam_name,
        tt,
        mpu,
        eye_sc,
        target_sc,
    )
}

fn map_cinema_post(cp: CinemaPost) -> CinemaOpts {
    CinemaOpts {
        glare_streaks: cp.glare_streaks as f32,
        glare_threshold: cp.glare_threshold as f32,
        glare_length: cp.glare_length,
        lens_distortion: cp.lens_distortion as f32,
        dispersion: cp.dispersion as f32,
        lens_fit: cp.lens_fit,
        lift: [cp.lift[0] as f32, cp.lift[1] as f32, cp.lift[2] as f32],
        gamma: [cp.gamma[0] as f32, cp.gamma[1] as f32, cp.gamma[2] as f32],
        gain: [cp.gain[0] as f32, cp.gain[1] as f32, cp.gain[2] as f32],
        saturation: cp.saturation as f32,
        mist_start: cp.mist_start as f32,
        mist_depth: cp.mist_depth as f32,
        mist_color: [
            srgb_to_linear(cp.mist_color[0] as f32),
            srgb_to_linear(cp.mist_color[1] as f32),
            srgb_to_linear(cp.mist_color[2] as f32),
        ],
        mist_quadratic: cp.mist_quadratic,
    }
}

/// Rendering backend used for lit frames.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RenderEngine {
    #[default]
    Raster,
    PathTrace,
}

/// Debug / AOV view mode for lit rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RenderView {
    #[default]
    Beauty,
    Clay,
    Normals,
    Albedo,
    /// The sampled linear material AO after strength, independent of light transport or SSAO.
    AuthoredOcclusion,
    Depth,
    Wireframe,
}

/// Additional options for lit rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LitRenderOptions {
    pub engine: RenderEngine,
    pub samples: u32,
    pub denoise: bool,
    pub clay_override: bool,
    pub film_transparent: bool,
    pub view: RenderView,
}

impl Default for LitRenderOptions {
    fn default() -> Self {
        Self {
            engine: RenderEngine::Raster,
            samples: 32,
            denoise: true,
            clay_override: false,
            film_transparent: false,
            view: RenderView::Beauty,
        }
    }
}

/// Render all scene parts and instances at `t = 0.0` using `sculta-render` PBR shading,
/// shadows, optional sky IBL, and AgX tonemapping, returning PNG-encoded RGBA8 bytes.
pub fn render_lit_png_bytes(
    scene: &Scene,
    width: usize,
    height: usize,
    aa: u32,
    shadows: bool,
) -> Result<Vec<u8>, String> {
    render_lit_png_bytes_at(scene, width, height, aa, shadows, 0.0)
}

/// Render all scene parts and instances evaluated at animation time `t` (seconds) using
/// `sculta-render` PBR shading, shadows, optional sky IBL, and AgX tonemapping.
///
/// `Rot` and `Scale` keys transform about the part's resolved `Pivot` (`c`) when set
/// (`p' = R * (S * (p - c)) + c + disp`), or the world origin when `Pivot::Origin` or unset.
/// Skinned parts (`skin()`) are deformed with linear blend skinning at time `t`.
pub fn render_lit_png_bytes_at(
    scene: &Scene,
    width: usize,
    height: usize,
    aa: u32,
    shadows: bool,
    t: f64,
) -> Result<Vec<u8>, String> {
    render_lit_png_bytes_with_opts(scene, width, height, aa, shadows, t, LitRenderOptions::default())
}

const MAX_BLAS_CACHE_ENTRIES: usize = 4096;

/// Reusable cross-frame cache for lit rendering (decoded textures, parsed LUTs,
/// decoded HDRI environments, and static bottom-level acceleration structures).
#[derive(Default)]
pub struct LitRenderContext {
    /// Optional, validated, scene-bound native raster optics look. Names resolve every frame
    /// so animation/topology changes cannot silently send light to the wrong part.
    pub optics: Option<crate::cinematic_optics::CinematicOptics>,
    lut_cache: HashMap<String, Arc<sculta_render::post::CubeLut>>,
    hdri_cache: HashMap<String, Arc<HdriEnv>>,
    blas_cache: HashMap<u64, Arc<Blas>>,
    decoded_textures: HashMap<DecodeKey, TexIn>,
    decoded_texture_bytes: usize,
}

impl LitRenderContext {
    /// Returns the number of cached static BLAS entries.
    pub fn blas_cache_len(&self) -> usize {
        self.blas_cache.len()
    }
}

fn hash_pt_tris(tris: &[PtTri]) -> u64 {
    let mut bytes = Vec::with_capacity(tris.len() * (9 * 4 + 9 * 4 + 6 * 4));
    for tri in tris {
        for p in &tri.p {
            for &c in p {
                bytes.extend_from_slice(&c.to_le_bytes());
            }
        }
        for n in &tri.n {
            for &c in n {
                bytes.extend_from_slice(&c.to_le_bytes());
            }
        }
        bytes.push(u8::from(tri.has_uv));
        for uv in &tri.uv {
            for &c in uv {
                bytes.extend_from_slice(&c.to_le_bytes());
            }
        }
    }
    fnv1a_64(&bytes)
}

/// Render all scene parts and instances evaluated at animation time `t` (seconds) with
/// extra [`LitRenderOptions`].
pub fn render_lit_png_bytes_with_opts(
    scene: &Scene,
    width: usize,
    height: usize,
    aa: u32,
    shadows: bool,
    t: f64,
    extra: LitRenderOptions,
) -> Result<Vec<u8>, String> {
    let mut ctx = LitRenderContext::default();
    render_lit_png_bytes_ctx(&mut ctx, scene, width, height, aa, shadows, t, extra)
}

/// Render a lit frame as PNG-encoded RGBA8 bytes, reusing caches inside `ctx` across frames.
pub fn render_lit_png_bytes_ctx(
    ctx: &mut LitRenderContext,
    scene: &Scene,
    width: usize,
    height: usize,
    aa: u32,
    shadows: bool,
    t: f64,
    extra: LitRenderOptions,
) -> Result<Vec<u8>, String> {
    let (rgba, w, h) = render_lit_rgba_ctx(ctx, scene, width, height, aa, shadows, t, extra)?;
    crate::render::encode_rgba8_png(w, h, &rgba)
}

/// Like [`render_lit_png_bytes_ctx`], but with finite effect volumes in renderer
/// world **Y-up metres**, not modeling-space Z-up units. A nonempty effect list
/// currently supports raster beauty only. No hidden fallback to a screen pass.
pub fn render_lit_vfx_png_bytes_ctx(
    ctx: &mut LitRenderContext, scene: &Scene, width: usize, height: usize,
    aa: u32, shadows: bool, t: f64, extra: LitRenderOptions, fx: &[VfxPrimitive],
) -> Result<Vec<u8>, String> {
    let (rgba, w, h) = render_lit_rgba_vfx_ctx(ctx, scene, width, height, aa, shadows, t, extra, fx)?;
    crate::render::encode_rgba8_png(w, h, &rgba)
}

/// Render a lit frame as packed RGB24 bytes (`width * height * 3`), reusing caches inside `ctx`.
///
/// Mirrors `write_png_as_rgb24` in `sculta-cli`: drops the alpha channel without premultiplying.
pub fn render_lit_rgb24_ctx(
    ctx: &mut LitRenderContext,
    scene: &Scene,
    width: usize,
    height: usize,
    aa: u32,
    shadows: bool,
    t: f64,
    extra: LitRenderOptions,
) -> Result<Vec<u8>, String> {
    let (rgba, w, h) = render_lit_rgba_ctx(ctx, scene, width, height, aa, shadows, t, extra)?;
    let mut rgb = Vec::with_capacity(w * h * 3);
    for px in rgba.chunks_exact(4) {
        rgb.extend_from_slice(&px[..3]);
    }
    Ok(rgb)
}

/// Render a lit frame as JPEG-encoded bytes, reusing caches inside `ctx` across frames.
pub fn render_lit_jpeg_bytes_ctx(
    ctx: &mut LitRenderContext,
    scene: &Scene,
    width: usize,
    height: usize,
    aa: u32,
    shadows: bool,
    t: f64,
    extra: LitRenderOptions,
    quality: u8,
) -> Result<Vec<u8>, String> {
    let (rgba, w, h) = render_lit_rgba_ctx(ctx, scene, width, height, aa, shadows, t, extra)?;
    sculta_tex::jpeg_encode::encode_jpeg_rgba8(w, h, &rgba, quality)
}

fn aov_rgba_from_frame(data: &FrameWithMaterialData, view: RenderView) -> Vec<u8> {
    let frame = &data.frame;
    let w = frame.width;
    let h = frame.height;
    let n_px = w * h;
    let mut out = vec![0u8; n_px * 4];
    match view {
        RenderView::Normals => {
            for i in 0..n_px {
                let px = if frame.object_id[i] != 0
                    && frame.depth[i].is_finite()
                    && frame.depth[i] < 1e20
                {
                    let n = frame.normal[i];
                    [
                        ((n[0] * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8,
                        ((n[1] * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8,
                        ((n[2] * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8,
                        255,
                    ]
                } else {
                    [18, 20, 26, 255]
                };
                out[i * 4..i * 4 + 4].copy_from_slice(&px);
            }
        }
        RenderView::Albedo => {
            for i in 0..n_px {
                let px = if frame.object_id[i] != 0
                    && frame.depth[i].is_finite()
                    && frame.depth[i] < 1e20
                {
                    let a = linear3_to_srgb(frame.albedo[i].map(|c| c.clamp(0.0, 1.0)));
                    let a = a.map(|c| (c * 255.0).round() as u8);
                    [a[0], a[1], a[2], 255]
                } else {
                    [18, 20, 26, 255]
                };
                out[i * 4..i * 4 + 4].copy_from_slice(&px);
            }
        }
        RenderView::AuthoredOcclusion => {
            // This is a data view: no sRGB transfer, exposure, lighting, or denoising.
            for (i, px) in out.chunks_exact_mut(4).enumerate() {
                if frame.object_id[i] == 0 {
                    px.copy_from_slice(&[0, 0, 0, 0]);
                } else {
                    let a = (data.authored_occlusion[i].clamp(0.0, 1.0) * 255.0).round() as u8;
                    px.copy_from_slice(&[a, a, a, 255]);
                }
            }
        }
        RenderView::Depth => {
            let mut d_min = f32::INFINITY;
            let mut d_max = f32::NEG_INFINITY;
            for i in 0..n_px {
                let d = frame.depth[i];
                if frame.object_id[i] != 0 && d.is_finite() && d < 1e20 {
                    d_min = d_min.min(d);
                    d_max = d_max.max(d);
                }
            }
            let span = (d_max - d_min).max(1e-4);
            for i in 0..n_px {
                let d = frame.depth[i];
                let px = if frame.object_id[i] != 0 && d.is_finite() && d < 1e20 {
                    let g = ((1.0 - ((d - d_min) / span).clamp(0.0, 1.0)) * 255.0).round() as u8;
                    [g, g, g, 255]
                } else {
                    [10, 12, 16, 255]
                };
                out[i * 4..i * 4 + 4].copy_from_slice(&px);
            }
        }
        RenderView::Wireframe => {
            for y in 0..h {
                for x in 0..w {
                    let i = y * w + x;
                    let id_i = frame.object_id[i];
                    let n_i = frame.normal[i];
                    let d_i = frame.depth[i];
                    let mut is_edge = false;
                    let neighbors = [
                        (x > 0).then(|| i - 1),
                        (x + 1 < w).then(|| i + 1),
                        (y > 0).then(|| i - w),
                        (y + 1 < h).then(|| i + w),
                    ];
                    for nb in neighbors.into_iter().flatten() {
                        let id_nb = frame.object_id[nb];
                        let n_nb = frame.normal[nb];
                        let d_nb = frame.depth[nb];
                        let dot_n = n_i[0] * n_nb[0] + n_i[1] * n_nb[1] + n_i[2] * n_nb[2];
                        let rel_d = (d_i - d_nb).abs() / d_i.max(1e-3);
                        if id_nb != id_i || dot_n < 0.85 || rel_d > 0.035 {
                            is_edge = true;
                            break;
                        }
                    }
                    let px = if is_edge {
                        [110, 225, 255, 255]
                    } else {
                        let src = &frame.rgba[i * 4..i * 4 + 4];
                        let lum = (0.2126 * f32::from(src[0])
                            + 0.7152 * f32::from(src[1])
                            + 0.0722 * f32::from(src[2]))
                            * 0.45;
                        let g = lum.clamp(0.0, 255.0).round() as u8;
                        [g, g, g, 255]
                    };
                    out[i * 4..i * 4 + 4].copy_from_slice(&px);
                }
            }
        }
        RenderView::Beauty | RenderView::Clay => return frame.rgba.clone(),
    }
    out
}

/// Render a lit frame as raw sRGB RGBA8 bytes `(rgba, width, height)`, reusing caches inside `ctx`.
pub fn render_lit_rgba_ctx(
    ctx: &mut LitRenderContext,
    scene: &Scene,
    width: usize,
    height: usize,
    aa: u32,
    shadows: bool,
    t: f64,
    extra: LitRenderOptions,
) -> Result<(Vec<u8>, usize, usize), String> {
    render_lit_rgba_vfx_ctx(ctx, scene, width, height, aa, shadows, t, extra, &[])
}

fn render_lit_rgba_vfx_ctx(
    ctx: &mut LitRenderContext, scene: &Scene, width: usize, height: usize,
    aa: u32, shadows: bool, t: f64, extra: LitRenderOptions, fx: &[VfxPrimitive],
) -> Result<(Vec<u8>, usize, usize), String> {
    if ctx.optics.is_some() && (extra.engine != RenderEngine::Raster || extra.view != RenderView::Beauty || extra.clay_override || scene.lighting.toon.is_some()) {
        return Err("E_OPTICS_MODE: --optics requires raster lit PBR beauty; PT/clay/toon/AOV not supported".into());
    }
    if !fx.is_empty() && (extra.engine != RenderEngine::Raster || extra.view != RenderView::Beauty) {
        return Err("E_VFX_RENDER_MODE: a nonempty effect pass requires raster beauty".into());
    }
    if !t.is_finite() || t < 0.0 {
        return Err("lit render time must be finite and >= 0".to_string());
    }
    let t = if let Some(fps) = scene.lighting.stylize.as_ref().and_then(|s| s.step_anim_fps) {
        if fps.is_finite() && fps > 0.0 {
            (t * fps).floor() / fps
        } else {
            t
        }
    } else {
        t
    };
    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return Err(format!(
            "lit render dimensions must be in 1..=4096 (got {width}x{height})"
        ));
    }

    let mpu = scene.unit.meters_per_unit();
    let has_anim = !scene.anim.is_empty();
    let rest_map = if has_anim {
        build_rest_positions(scene)
    } else {
        HashMap::new()
    };
    let rest_pos_of = |name: &str| -> Option<[f64; 3]> { rest_map.get(name).copied() };

    crate::pose_shape::validate(scene)?;
    let diagnostic = !matches!(extra.view, RenderView::Beauty | RenderView::Clay);
    let force_raster = matches!(extra.view, RenderView::Depth | RenderView::Wireframe);
    let path_trace = !force_raster && extra.engine == RenderEngine::PathTrace
        && (diagnostic || scene.lighting.toon.is_none());
    let mut mats: Vec<MatIn> = Vec::new();
    let mut optical_material_names=ctx.optics.as_ref().map(|_|Vec::new());
    let mut material_samplers = Vec::new();
    let mut material_occlusion = Vec::new();
    let mut pt_extras: Vec<PtMatExtra> = Vec::new();
    let mut owned_meshes: Vec<OwnedMesh> = Vec::new();
    let mut bmin = [f32::INFINITY; 3];
    let mut bmax = [f32::NEG_INFINITY; 3];

    for node in scene.placed_nodes() {
        let mut mesh = node.world_mesh();
        if mesh.verts.is_empty() || mesh.faces.is_empty() {
            if let Some(wind) = crate::botanical_wind::attached(node.mesh) {
                wind.validate(node.mesh).map_err(|e| format!("part '{}': {e}", node.name))?;
            }
            continue;
        }
        let pivot_c = mesh
            .pivot
            .filter(|pv| !matches!(pv, Pivot::Origin))
            .map(|pv| pv.resolve(&mesh));
        let has_vcache = scene.vertex_cache.has_part(node.name);
        let wind = crate::botanical_wind::attached(node.mesh);
        let has_wind = wind.is_some();
        let wind_rest = if let Some(wind) = wind {
            if has_vcache || !scene.shapes.part_shapes(node.name).is_empty()
                || scene.rig.skins.iter().any(|s| s.part == node.name) {
                return Err(format!("E_BOTANICAL_WIND_CONFLICT: part '{}' has a vertex cache, morph or skin", node.name));
            }
            crate::botanical_wind::apply(wind,node.mesh,&node.trs,mesh.to_mut(),t)
                .map_err(|e| format!("part '{}': {e}",node.name))?
        } else { None };
        if let Some(cached) = scene.vertex_cache.sample_at(node.name, t) {
            if cached.len() == mesh.verts.len() {
                for (v, p) in mesh.to_mut().verts.iter_mut().zip(cached.iter()) {
                    *v = Vec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
                }
            }
        }
        let part_shapes = scene.shapes.part_shapes(node.name);
        let mut has_morph = false;
        if !part_shapes.is_empty() {
            if let Some(deformed) = crate::pose_shape::morphed_basis(scene,node.name,&mesh.verts,&part_shapes,t)? {
                has_morph = true;
                for (v,d) in mesh.to_mut().verts.iter_mut().zip(deformed.iter()) {
                    *v=Vec3::new(f64::from(d[0]),f64::from(d[1]),f64::from(d[2]));
                }
            }
        }
        let is_skinned = scene.rig.skins.iter().any(|s| s.part == node.name);
        if is_skinned {
            if !node.trs.is_identity() {
                return Err(format!(
                    "skin part '{}' has a node transform; skinning needs an untransformed part",
                    node.name
                ));
            }
            let rest: Vec<[f64; 3]> = mesh.verts.iter().map(|v| [v.x, v.y, v.z]).collect();
            let tris = crate::rig::skin_mesh_triangles(&mesh);
            if let Some(sk) =
                crate::rig::skin_part_positions(&scene.rig, &scene.anim, node.name, &rest, &tris, t)?
            {
                for (v, p) in mesh.to_mut().verts.iter_mut().zip(sk.iter()) {
                    *v = Vec3::new(p[0], p[1], p[2]);
                }
            }
        }
        let active_pose = has_anim
            .then(|| eval_node_pose(scene, node.name, t, &rest_pos_of))
            .flatten();
        let mut parent_chain: Vec<(Pose, Option<[[f64; 3]; 3]>, Option<Vec3>)> = Vec::new();
        if has_anim && !scene.anim.parents.is_empty() {
            let mut visited: Vec<&str> = vec![node.name];
            let mut curr = node.name;
            for _ in 0..16 {
                let Some(parent_name) = scene.anim.parents.get(curr) else {
                    break;
                };
                if visited.contains(&parent_name.as_str()) {
                    break;
                }
                visited.push(parent_name.as_str());
                if let Some((p_pose, p_rot)) =
                    eval_node_pose(scene, parent_name, t, &rest_pos_of)
                {
                    let p_piv =
                        rest_pos_of(parent_name).map(|r| Vec3::new(r[0], r[1], r[2]));
                    parent_chain.push((p_pose, p_rot, p_piv));
                }
                curr = parent_name.as_str();
            }
        }
        let has_xform = active_pose.is_some() || !parent_chain.is_empty();
        let xform_pt = |v: Vec3| {
            let mut pt = match &active_pose {
                Some((p, r)) => apply_pose_to_point(v, p, *r, pivot_c),
                None => v,
            };
            for (p_pose, p_rot, p_piv) in &parent_chain {
                pt = apply_pose_to_point(pt, p_pose, *p_rot, *p_piv);
            }
            pt
        };
        let xform_norm = |n: Vec3| {
            let mut nm = match &active_pose {
                Some((p, r)) => apply_pose_to_normal(n, p, *r),
                None => n,
            };
            for (p_pose, p_rot, _) in &parent_chain {
                nm = apply_pose_to_normal(nm, p_pose, *p_rot);
            }
            nm
        };
        let (corner_n, corner_off) = mesh.compute_corner_normals_flat();

        let mat_base = mats.len();
        let fallback = Material::default();
        let materials = if mesh.materials.is_empty() {
            std::slice::from_ref(&fallback)
        } else {
            mesh.materials.as_slice()
        };
        let num_groups = materials.len();
        for m in materials {
            if let Some(names)=&mut optical_material_names {names.push((node.name.to_owned(),m.name.clone()));}
            let (mapped, samplers, occlusion) = map_material(ctx, m)
                .map_err(|e| format!("part '{}': {e}", node.name))?;
            mats.push(mapped);
            material_samplers.push(samplers);
            material_occlusion.push(occlusion);
            if path_trace {
                pt_extras.push(map_pt_extra(m));
            }
        }

        let mut buckets = vec![MeshBucket::default(); num_groups];
        for (fi, face) in mesh.faces.iter().enumerate() {
            let gid = if mesh.materials.is_empty() {
                0
            } else {
                (face.mat_id as usize).min(num_groups - 1)
            };
            let face_n = mesh.face_normal(fi);
            let has_face_n = face_n.len_sq() > 1e-18;
            let xform_face_n = if has_xform && has_face_n {
                xform_norm(face_n)
            } else {
                face_n
            };
            let has_face_uvs = face.uvs.len() == face.verts.len();
            let has_face_colors = face.colors.len() == face.verts.len();
            let has_face_normals =
                !has_vcache && !has_morph && !is_skinned && wind_rest.is_none() && face.normals.len() == face.verts.len();

            for [ca, cb, cc] in mesh.triangulate_face_corners(fi) {
                let (ia, ib, ic) = (face.verts[ca], face.verts[cb], face.verts[cc]);
                if ia >= mesh.verts.len() || ib >= mesh.verts.len() || ic >= mesh.verts.len() {
                    continue;
                }
                let p0 = xform_pt(mesh.verts[ia]) * mpu;
                let p1 = xform_pt(mesh.verts[ib]) * mpu;
                let p2 = xform_pt(mesh.verts[ic]) * mpu;
                let n = if has_face_n {
                    [
                        xform_face_n.x as f32,
                        xform_face_n.y as f32,
                        xform_face_n.z as f32,
                    ]
                } else {
                    let e1 = p1 - p0;
                    let e2 = p2 - p0;
                    let c = e1.cross(e2);
                    if c.len_sq() > 1e-18 {
                        let cn = c.normalized();
                        [cn.x as f32, cn.y as f32, cn.z as f32]
                    } else {
                        [0.0, 0.0, 1.0]
                    }
                };

                let bucket = &mut buckets[gid];
                if has_face_uvs && bucket.uvs.is_empty() && !bucket.positions.is_empty() {
                    bucket.uvs.resize(bucket.positions.len(), [0.0, 0.0]);
                }
                if has_face_colors && bucket.colors.is_empty() && !bucket.positions.is_empty() {
                    bucket.colors.resize(bucket.positions.len(), [1.0, 1.0, 1.0]);
                }
                let emit_uvs = has_face_uvs || !bucket.uvs.is_empty();
                let emit_colors = has_face_colors || !bucket.colors.is_empty();

                let base_idx = bucket.positions.len() as u32;
                for ci in [ca, cb, cc] {
                    let p = xform_pt(mesh.verts[face.verts[ci]]) * mpu;
                    let pf = [p.x as f32, p.y as f32, p.z as f32];
                    // Use planted rest bounds for automatic preview framing so
                    // a moving canopy cannot silently change the camera.
                    let bounds = if let Some(rest) = &wind_rest {
                        (xform_pt(rest[face.verts[ci]]) * mpu).to_f32_array()
                    } else { pf };
                    if bounds.iter().all(|v| v.is_finite()) {
                        for k in 0..3 {
                            bmin[k] = bmin[k].min(bounds[k]);
                            bmax[k] = bmax[k].max(bounds[k]);
                        }
                    }
                    bucket.positions.push(zup_to_yup(pf));
                    let imported_normal = has_face_normals
                        .then(|| {
                            let fn_ = face.normals[ci];
                            Vec3::new(fn_[0] as f64, fn_[1] as f64, fn_[2] as f64)
                        })
                        .filter(|cn| {
                            cn.x.is_finite()
                                && cn.y.is_finite()
                                && cn.z.is_finite()
                                && cn.len_sq() > 1e-18
                        });
                    let corner_normal = imported_normal
                        .or_else(|| {
                            corner_off
                                .get(fi)
                                .and_then(|&off| corner_n.get(off + ci))
                                .copied()
                                .filter(|cn| {
                                    cn.x.is_finite()
                                        && cn.y.is_finite()
                                        && cn.z.is_finite()
                                        && cn.len_sq() > 1e-18
                                })
                        })
                        .map(|cn| {
                            let xn = if has_xform { xform_norm(cn) } else { cn };
                            let u = xn.normalized();
                            [u.x as f32, u.y as f32, u.z as f32]
                        })
                        .unwrap_or(n);
                    bucket.normals.push(zup_to_yup(corner_normal));
                    if emit_uvs {
                        let uv = if has_face_uvs {
                            let u = face.uvs[ci];
                            let ux = if u[0].is_finite() { u[0] } else { 0.0 };
                            let uy = if u[1].is_finite() { u[1] } else { 0.0 };
                            // Keep the same top-left UV convention as GLB export (`1.0 - v`).
                            [ux, 1.0 - uy]
                        } else {
                            [0.0, 0.0]
                        };
                        bucket.uvs.push(uv);
                    }
                    if emit_colors {
                        let col = if has_face_colors {
                            let c = face.colors[ci];
                            [
                                srgb_to_linear(if c[0].is_finite() { c[0] } else { 1.0 }),
                                srgb_to_linear(if c[1].is_finite() { c[1] } else { 1.0 }),
                                srgb_to_linear(if c[2].is_finite() { c[2] } else { 1.0 }),
                            ]
                        } else {
                            [1.0, 1.0, 1.0]
                        };
                        bucket.colors.push(col);
                    }
                }
                bucket.indices.extend_from_slice(&[base_idx, base_idx + 1, base_idx + 2]);
            }
        }

        let is_static = !has_vcache && !has_morph && !is_skinned && !has_xform && !has_wind;
        for (gid, bucket) in buckets.into_iter().enumerate() {
            if !bucket.indices.is_empty() {
                owned_meshes.push(OwnedMesh {
                    positions: bucket.positions,
                    normals: bucket.normals,
                    uvs: bucket.uvs,
                    colors: bucket.colors,
                    indices: bucket.indices,
                    material: mat_base + gid,
                    is_static,
                });
            }
        }
    }

    if owned_meshes.is_empty() {
        return Err("lit render needs at least one part".to_string());
    }

    let mut lights: Vec<LightIn> = scene
        .lighting
        .lights
        .iter()
        .map(|l| {
            let color = [l.color[0] as f32, l.color[1] as f32, l.color[2] as f32];
            let at = if has_anim {
                let pose = scene.anim.pose_at(&l.name, t, &rest_pos_of);
                if pose.has_pos {
                    Vec3::new(
                        l.at.x + pose.pos[0],
                        l.at.y + pose.pos[1],
                        l.at.z + pose.pos[2],
                    )
                } else {
                    l.at
                }
            } else {
                l.at
            };
            let intensity = scene
                .anim
                .eval_scalar(&l.name, "intensity", t)
                .map(|v| v.max(0.0))
                .unwrap_or(l.intensity) as f32;
            match l.kind {
                LightKind::Point => LightIn::Point {
                    pos: zup_to_yup([
                        (at.x * mpu) as f32,
                        (at.y * mpu) as f32,
                        (at.z * mpu) as f32,
                    ]),
                    color,
                    intensity,
                },
                LightKind::Spot {
                    inner_deg,
                    outer_deg,
                } => {
                    let d = if l.dir.len_sq() > 1e-18 {
                        let dn = l.dir.normalized();
                        [dn.x as f32, dn.y as f32, dn.z as f32]
                    } else {
                        [0.0, 0.0, -1.0]
                    };
                    LightIn::Spot {
                        pos: zup_to_yup([
                            (at.x * mpu) as f32,
                            (at.y * mpu) as f32,
                            (at.z * mpu) as f32,
                        ]),
                        dir: zup_to_yup(d),
                        color,
                        intensity,
                        inner_deg: inner_deg as f32,
                        outer_deg: outer_deg as f32,
                    }
                }
                LightKind::Sun => LightIn::Sun {
                    // `SceneLight::dir` is the ray travel direction; `LightIn::Sun::dir` points toward the sun.
                    dir: zup_to_yup([-l.dir.x as f32, -l.dir.y as f32, -l.dir.z as f32]),
                    color,
                    intensity,
                },
            }
        })
        .collect();

    for al in &scene.lighting.area_lights {
        let color = [al.color[0] as f32, al.color[1] as f32, al.color[2] as f32];
        let d = if al.dir.len_sq() > 1e-18 {
            let dn = al.dir.normalized();
            [dn.x as f32, dn.y as f32, dn.z as f32]
        } else {
            [0.0, 0.0, -1.0]
        };
        let intensity = scene
            .anim
            .eval_scalar(&al.name, "intensity", t)
            .map(|v| v.max(0.0))
            .unwrap_or(al.intensity) as f32;
        lights.push(LightIn::Spot {
            pos: zup_to_yup([
                (al.at.x * mpu) as f32,
                (al.at.y * mpu) as f32,
                (al.at.z * mpu) as f32,
            ]),
            dir: zup_to_yup(d),
            color,
            intensity,
            inner_deg: (al.spread_deg * 0.35).clamp(1.0, 85.0) as f32,
            outer_deg: (al.spread_deg * 0.5).clamp(2.0, 89.0) as f32,
        });
    }

    if lights.is_empty() {
        lights.push(LightIn::Sun {
            dir: zup_to_yup([-0.4, -0.6, 0.7]),
            color: [1.0, 1.0, 1.0],
            intensity: 3.0,
        });
    }

    let explicit_cam = if let Some(nc) = scene.lighting.active_camera_at(t) {
        Some((
            nc.name.as_str(),
            nc.eye,
            nc.target,
            nc.fov_deg,
            nc.near,
            nc.far,
        ))
    } else {
        scene
            .lighting
            .camera
            .as_ref()
            .map(|c| ("camera", c.eye, c.target, c.fov_deg, c.near, c.far))
    };

    let cam = if let Some((cam_name, c_eye, c_target, c_fov_deg, c_near, c_far)) = explicit_cam {
        let (eye_sc, target_sc, shake_roll_deg) = eval_explicit_camera_state(
            scene,
            has_anim,
            cam_name,
            c_eye,
            c_target,
            t,
            mpu,
            &rest_pos_of,
        );
        let fov_deg = scene
            .anim
            .eval_scalar(cam_name, "fov", t)
            .filter(|v| v.is_finite() && *v > 1.0 && *v < 170.0)
            .unwrap_or(c_fov_deg);
        let roll_deg = scene
            .anim
            .eval_scalar(cam_name, "roll", t)
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
            + shake_roll_deg;
        let near = if c_near.is_finite() && c_near > 0.0 {
            (c_near * mpu) as f32
        } else {
            0.1
        }
        .max(1e-4);
        let far = c_far
            .filter(|f| f.is_finite() && *f > 0.0)
            .map(|f| (f * mpu) as f32)
            .unwrap_or(1000.0)
            .max(near + 1.0);
        let eye = zup_to_yup([
            (eye_sc.x * mpu) as f32,
            (eye_sc.y * mpu) as f32,
            (eye_sc.z * mpu) as f32,
        ]);
        let target = zup_to_yup([
            (target_sc.x * mpu) as f32,
            (target_sc.y * mpu) as f32,
            (target_sc.z * mpu) as f32,
        ]);
        CameraIn {
            eye,
            target,
            up: apply_roll_yup(eye, target, roll_deg),
            fov_y_deg: fov_deg as f32,
            near,
            far,
        }
    } else {
        let centre = [
            0.5 * (bmin[0] + bmax[0]),
            0.5 * (bmin[1] + bmax[1]),
            0.5 * (bmin[2] + bmax[2]),
        ];
        let dx = bmax[0] - bmin[0];
        let dy = bmax[1] - bmin[1];
        let dz = bmax[2] - bmin[2];
        let radius = (0.5 * (dx * dx + dy * dy + dz * dz).sqrt()).max(1e-4);
        let fov_y_deg = 40.0_f32;
        let half_fov = (fov_y_deg * 0.5).to_radians();
        let aspect = width as f32 / height as f32;
        let sin_half = if aspect < 1.0 {
            (half_fov.tan() * aspect).atan().sin()
        } else {
            half_fov.sin()
        };
        let dist = (radius / sin_half.max(1e-4)) * 1.15;
        let dir_len = (1.0_f32 * 1.0 + (-1.0_f32) * (-1.0) + 0.8_f32 * 0.8).sqrt();
        let eye_dir = [1.0 / dir_len, -1.0 / dir_len, 0.8 / dir_len];
        let near = (dist * 0.01).max(1e-4);
        let far = (dist + radius * 4.0).max(1000.0);
        let (eye_shaken, target_shaken, shake_roll_deg) = apply_camera_shake(
            &scene.anim.camera_shakes,
            "camera",
            t,
            1.0,
            Vec3::new(
                f64::from(centre[0] + eye_dir[0] * dist),
                f64::from(centre[1] + eye_dir[1] * dist),
                f64::from(centre[2] + eye_dir[2] * dist),
            ),
            Vec3::new(f64::from(centre[0]), f64::from(centre[1]), f64::from(centre[2])),
        );
        let eye = zup_to_yup([
            eye_shaken.x as f32,
            eye_shaken.y as f32,
            eye_shaken.z as f32,
        ]);
        let target = zup_to_yup([
            target_shaken.x as f32,
            target_shaken.y as f32,
            target_shaken.z as f32,
        ]);
        CameraIn {
            eye,
            target,
            up: apply_roll_yup(eye, target, shake_roll_deg),
            fov_y_deg,
            near,
            far,
        }
    };

    let sky = scene.lighting.sky.map(|s| {
        let mut sp = SkyParams::with_sun_elevation_deg(s.elevation_deg as f32);
        let (sin_e, cos_e) = (s.elevation_deg as f32).to_radians().sin_cos();
        let (sin_a, cos_a) = (s.azimuth_deg as f32).to_radians().sin_cos();
        sp.sun_dir = zup_to_yup([cos_e * cos_a, cos_e * sin_a, sin_e]);
        sp.sun_intensity *= s.strength.max(0.0) as f32;
        sp.mie *= s.turbidity.max(1.0) as f32 / 2.5;
        sp
    });

    let mesh_ins: Vec<MeshIn<'_>> = owned_meshes
        .iter()
        .map(|m| MeshIn {
            positions: &m.positions,
            normals: &m.normals,
            uvs: (!m.uvs.is_empty()).then_some(m.uvs.as_slice()),
            colors: (!m.colors.is_empty()).then_some(m.colors.as_slice()),
            indices: &m.indices,
            material: m.material,
        })
        .collect();

    let fog = scene.env.fog.as_ref().map(|f| sculta_render::raster::FogIn {
        density: f.density as f32,
        height_falloff: f.height_falloff as f32,
        color: [
            srgb_to_linear(f.color[0] as f32),
            srgb_to_linear(f.color[1] as f32),
            srgb_to_linear(f.color[2] as f32),
        ],
        start: f.start as f32,
    });

    let post = scene.lighting.post.unwrap_or_default();
    let base_tonemap = match post.tonemap {
        PostTonemap::Agx => Tonemap::Agx,
        PostTonemap::Aces => Tonemap::Aces,
        PostTonemap::Reinhard => Tonemap::Reinhard,
        PostTonemap::None => Tonemap::None,
    };
    let tonemap = match scene.lighting.cinema_post.map(|cp| cp.look) {
        Some(CinemaLook::FilmicHighContrast) => Tonemap::FilmicHighContrast,
        Some(CinemaLook::AgxHighContrast) => Tonemap::AgxHighContrast,
        _ => base_tonemap,
    };
    let cinema = scene
        .lighting
        .cinema_post
        .map(map_cinema_post)
        .unwrap_or_default();

    let stylize = if let Some(spec) = &scene.lighting.stylize {
        spec.validate()?;
        let lut = if let Some(path) = &spec.lut_path {
            if let Some(cached) = ctx.lut_cache.get(path) {
                Some((**cached).clone())
            } else {
                let text = std::fs::read_to_string(path)
                    .map_err(|e| format!("failed to read stylize lut_path '{path}': {e}"))?;
                let parsed = sculta_render::post::parse_cube_lut(&text)
                    .map_err(|e| format!("invalid .cube LUT '{path}': {e}"))?;
                ctx.lut_cache.insert(path.clone(), Arc::new(parsed.clone()));
                Some(parsed)
            }
        } else {
            None
        };
        sculta_render::post::StylizeOpts {
            kuwahara_radius: spec.kuwahara_radius,
            tilt_shift: spec
                .tilt_shift
                .map(|(b, r, s)| (b as f32, r as f32, s as f32)),
            pixelate: spec.pixelate.map(|(s, d)| (s, d as f32)),
            posterize_levels: spec.posterize_levels,
            palette: spec
                .palette
                .iter()
                .map(|c| [c[0] as f32, c[1] as f32, c[2] as f32])
                .collect(),
            halftone: spec.halftone.map(|(f, cmyk)| (f as f32, cmyk)),
            lut,
        }
    } else {
        sculta_render::post::StylizeOpts::default()
    };

    let clay_override = extra.clay_override || extra.view == RenderView::Clay;
    let texture_options = MaterialTextureOptions {
        samplers: &material_samplers,
        occlusion: &material_occlusion,
        authored_occlusion_aov: extra.view == RenderView::AuthoredOcclusion,
        shading_normal_aov: extra.view == RenderView::Normals,
    };

    if path_trace {
        let mut blases: Vec<Arc<Blas>> = Vec::with_capacity(owned_meshes.len());
        let mut instances: Vec<Instance> = Vec::with_capacity(owned_meshes.len());
        for (blas_id, mesh) in owned_meshes.iter().enumerate() {
            let mut tris: Vec<PtTri> = Vec::with_capacity(mesh.indices.len() / 3);
            let has_uv = !mesh.uvs.is_empty();
            for tri in mesh.indices.chunks_exact(3) {
                let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
                if i0 >= mesh.positions.len()
                    || i1 >= mesh.positions.len()
                    || i2 >= mesh.positions.len()
                {
                    continue;
                }
                let normal_at = |i: usize| {
                    mesh.normals
                        .get(i)
                        .copied()
                        .unwrap_or([0.0, 1.0, 0.0])
                };
                let uv_at = |i: usize| mesh.uvs.get(i).copied().unwrap_or([0.0, 0.0]);
                tris.push(PtTri {
                    p: [
                        mesh.positions[i0],
                        mesh.positions[i1],
                        mesh.positions[i2],
                    ],
                    n: [normal_at(i0), normal_at(i1), normal_at(i2)],
                    uv: [uv_at(i0), uv_at(i1), uv_at(i2)],
                    has_uv,
                });
            }
            let blas = if mesh.is_static {
                let key = hash_pt_tris(&tris);
                if let Some(cached) = ctx.blas_cache.get(&key) {
                    Arc::clone(cached)
                } else {
                    let built = Arc::new(Blas::build(tris));
                    if ctx.blas_cache.len() >= MAX_BLAS_CACHE_ENTRIES {
                        ctx.blas_cache.clear();
                    }
                    ctx.blas_cache.insert(key, Arc::clone(&built));
                    built
                }
            } else {
                Arc::new(Blas::build(tris))
            };
            blases.push(blas);
            instances.push(Instance::identity(blas_id, mesh.material, blas_id as u32));
        }
        let tlas = Tlas::build_shared(blases, instances);

        let pt_mats: Vec<PtSurfaceMat> = mats
            .into_iter()
            .zip(pt_extras.iter())
            .map(|(m, e)| PtSurfaceMat {
                bsdf: PtMat {
                    base_color: [m.base_color[0], m.base_color[1], m.base_color[2]],
                    metallic: m.metallic,
                    roughness: m.roughness,
                    emissive: m.emissive,
                    clearcoat: m.clearcoat,
                    clearcoat_roughness: m.clearcoat_roughness,
                    transmission: e.transmission,
                    ior: e.ior,
                    translucency: e.translucency,
                    sss_weight: e.sss,
                    sss_color: e.sss_color,
                    sheen: e.sheen,
                    sheen_roughness: e.sheen_roughness,
                    anisotropy: e.anisotropy,
                    absorption: e.absorption,
                    ..PtMat::default()
                },
                base_color_tex: m.base_color_tex,
                emissive_tex: m.emissive_tex,
                orm_tex: m.orm_tex,
                normal_tex: m.normal_tex,
                normal_scale: m.normal_scale,
                alpha_cutoff: m.alpha_cutoff,
                surface_mods: m.surface_mods,
            })
            .collect();

        let mut pt_lights: Vec<PtLight> = Vec::new();
        for l in &scene.lighting.lights {
            let color = [l.color[0] as f32, l.color[1] as f32, l.color[2] as f32];
            let at = if has_anim {
                let pose = scene.anim.pose_at(&l.name, t, &rest_pos_of);
                if pose.has_pos {
                    Vec3::new(
                        l.at.x + pose.pos[0],
                        l.at.y + pose.pos[1],
                        l.at.z + pose.pos[2],
                    )
                } else {
                    l.at
                }
            } else {
                l.at
            };
            let pos = zup_to_yup([
                (at.x * mpu) as f32,
                (at.y * mpu) as f32,
                (at.z * mpu) as f32,
            ]);
            let intensity = scene
                .anim
                .eval_scalar(&l.name, "intensity", t)
                .map(|v| v.max(0.0))
                .unwrap_or(l.intensity) as f32;
            match l.kind {
                LightKind::Point => pt_lights.push(PtLight::Point {
                    pos,
                    color,
                    intensity,
                    radius: 0.0,
                }),
                LightKind::Spot {
                    inner_deg,
                    outer_deg,
                } => {
                    let d = if l.dir.len_sq() > 1e-18 {
                        let dn = l.dir.normalized();
                        [dn.x as f32, dn.y as f32, dn.z as f32]
                    } else {
                        [0.0, 0.0, -1.0]
                    };
                    let inner_cos =
                        (inner_deg.clamp(0.0, 90.0).to_radians().cos()) as f32;
                    let outer_cos = (outer_deg.clamp(0.0, 90.0).to_radians().cos()) as f32;
                    pt_lights.push(PtLight::Spot {
                        pos,
                        dir: zup_to_yup(d),
                        color,
                        intensity,
                        inner_cos: inner_cos.max(outer_cos),
                        outer_cos,
                        radius: 0.0,
                    });
                }
                LightKind::Sun => {
                    let d = if l.dir.len_sq() > 1e-18 {
                        let dn = l.dir.normalized();
                        [-dn.x as f32, -dn.y as f32, -dn.z as f32]
                    } else {
                        [0.0, 0.0, -1.0]
                    };
                    pt_lights.push(PtLight::Sun {
                        dir: zup_to_yup(d),
                        color,
                        intensity,
                        angular_radius_rad: 0.00465,
                    });
                }
            }
        }
        for al in &scene.lighting.area_lights {
            let color = [al.color[0] as f32, al.color[1] as f32, al.color[2] as f32];
            let d = if al.dir.len_sq() > 1e-18 {
                let dn = al.dir.normalized();
                [dn.x as f32, dn.y as f32, dn.z as f32]
            } else {
                [0.0, 0.0, -1.0]
            };
            let intensity = scene
                .anim
                .eval_scalar(&al.name, "intensity", t)
                .map(|v| v.max(0.0))
                .unwrap_or(al.intensity) as f32;
            pt_lights.push(PtLight::AreaDisk {
                pos: zup_to_yup([
                    (al.at.x * mpu) as f32,
                    (al.at.y * mpu) as f32,
                    (al.at.z * mpu) as f32,
                ]),
                dir: zup_to_yup(d),
                color,
                intensity,
                radius: (al.radius * mpu).max(0.0) as f32,
                spread_cos: (al.spread_deg * 0.5).to_radians().cos() as f32,
                visible_camera: al.visible_camera,
            });
        }
        for mesh in &owned_meshes {
            let emission = pt_mats
                .get(mesh.material)
                .map_or([0.0; 3], |m| m.bsdf.emissive);
            let lum =
                0.2126 * emission[0] + 0.7152 * emission[1] + 0.0722 * emission[2];
            if !(lum.is_finite() && lum > 0.05) {
                continue;
            }
            for tri in mesh.indices.chunks_exact(3) {
                let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
                if i0 >= mesh.positions.len()
                    || i1 >= mesh.positions.len()
                    || i2 >= mesh.positions.len()
                {
                    continue;
                }
                pt_lights.push(PtLight::EmissiveTri {
                    p0: mesh.positions[i0],
                    p1: mesh.positions[i1],
                    p2: mesh.positions[i2],
                    emission,
                });
            }
        }

        let hdri = if let Some(h) = scene.lighting.hdri.as_ref() {
            let light_strength = if h.light_strength.is_finite() {
                h.light_strength.max(0.0) as f32
            } else {
                1.0
            };
            let camera_strength = if h.camera_strength.is_finite() {
                h.camera_strength.max(0.0) as f32
            } else {
                1.0
            };
            let rotation_rad = if h.rotation_deg.is_finite() {
                h.rotation_deg.to_radians() as f32
            } else {
                0.0
            };
            let from_asset = scene.assets.get(&h.path);
            let allowed_fs_path = if from_asset.is_none() && scene.allow_fs_import {
                let p = std::path::Path::new(&h.path);
                let allowed = match std::fs::canonicalize(p) {
                    Ok(canon) => {
                        let roots = scene.fs_import_roots();
                        roots.is_empty()
                            || roots
                                .iter()
                                .filter_map(|r| std::fs::canonicalize(r).ok())
                                .any(|rc| canon.starts_with(&rc))
                    }
                    Err(_) => false,
                };
                allowed.then_some(p)
            } else {
                None
            };
            if from_asset.is_none() && allowed_fs_path.is_none() {
                None
            } else if let Some(cached) = ctx.hdri_cache.get(&h.path) {
                let mut env = (**cached).clone();
                env.light_strength = light_strength;
                env.camera_strength = camera_strength;
                env.rotation_rad = rotation_rad;
                Some(env)
            } else {
                use std::borrow::Cow;
                let bytes: Option<Cow<'_, [u8]>> = if let Some(b) = from_asset {
                    Some(Cow::Borrowed(b.as_slice()))
                } else {
                    allowed_fs_path.and_then(|p| std::fs::read(p).ok().map(Cow::Owned))
                };
                bytes.and_then(|bytes| {
                    let mut img = sculta_tex::hdr::decode_hdr(bytes.as_ref(), 64_000_000).ok()?;
                    while img.width > 2048 {
                        let next = img.downsample_half();
                        if next.width >= img.width {
                            break;
                        }
                        img = next;
                    }
                    if img.width == 0 || img.height == 0 {
                        return None;
                    }
                    let env = HdriEnv::build(
                        img.width as usize,
                        img.height as usize,
                        img.rgb,
                        light_strength,
                        camera_strength,
                        rotation_rad,
                    );
                    ctx.hdri_cache.insert(h.path.clone(), Arc::new(env.clone()));
                    Some(env)
                })
            }
        } else {
            None
        };

        let active_named = scene.lighting.active_camera_at(t);
        let (pt_lens, fstop, focus_dist, shutter) = match active_named {
            Some(nc) => {
                let cam_name = nc.name.as_str();
                let lens = match nc.lens {
                    CameraLens::FisheyeEquisolid => PtLens::FisheyeEquisolid {
                        max_fov_deg: cam.fov_y_deg,
                    },
                    CameraLens::Perspective => PtLens::Perspective,
                };
                let fstop = scene
                    .anim
                    .eval_scalar(cam_name, "fstop", t)
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .or_else(|| nc.fstop.filter(|v| v.is_finite() && *v > 0.0))
                    .map_or(0.0, |v| v as f32);
                let focus_dist = scene
                    .anim
                    .eval_scalar(cam_name, "focus_dist", t)
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .or_else(|| nc.focus_dist.filter(|v| v.is_finite() && *v > 0.0))
                    .map_or(0.0, |v| (v * mpu) as f32);
                let shutter = if nc.shutter.is_finite() {
                    (nc.shutter as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                (lens, fstop, focus_dist, shutter)
            }
            None => (PtLens::Perspective, 0.0, 0.0, 0.0),
        };
        let (eye_t1, target_t1) = if shutter > 0.0 {
            if let Some((cam_name, c_eye, c_target, _, _, _)) = explicit_cam {
                let fps = if scene.anim.fps.is_finite() && scene.anim.fps > 0.0 {
                    f64::from(scene.anim.fps)
                } else {
                    24.0
                };
                let t1 = t + f64::from(shutter) / fps;
                let (e1_sc, tg1_sc, _) = eval_explicit_camera_state(
                    scene,
                    has_anim,
                    cam_name,
                    c_eye,
                    c_target,
                    t1,
                    mpu,
                    &rest_pos_of,
                );
                let e1 = zup_to_yup([
                    (e1_sc.x * mpu) as f32,
                    (e1_sc.y * mpu) as f32,
                    (e1_sc.z * mpu) as f32,
                ]);
                let tg1 = zup_to_yup([
                    (tg1_sc.x * mpu) as f32,
                    (tg1_sc.y * mpu) as f32,
                    (tg1_sc.z * mpu) as f32,
                ]);
                let eye_delta = ((e1[0] - cam.eye[0]).powi(2)
                    + (e1[1] - cam.eye[1]).powi(2)
                    + (e1[2] - cam.eye[2]).powi(2))
                .sqrt();
                let tgt_delta = ((tg1[0] - cam.target[0]).powi(2)
                    + (tg1[1] - cam.target[1]).powi(2)
                    + (tg1[2] - cam.target[2]).powi(2))
                .sqrt();
                if eye_delta > 1e-6 || tgt_delta > 1e-6 {
                    (Some(e1), Some(tg1))
                } else {
                    (None, None)
                }
            } else {
                (None, None)
            }
        } else {
            (None, None)
        };
        let pt_cam = PtCamera {
            eye: cam.eye,
            target: cam.target,
            up: cam.up,
            fov_y_deg: cam.fov_y_deg,
            width,
            height,
            lens: pt_lens,
            fstop,
            focus_dist,
            shutter,
            eye_t1,
            target_t1,
        };

        let volume = scene.env.fog.as_ref().and_then(|f| {
            if f.density > 0.0 && f.density.is_finite() {
                Some(VolumeBox {
                    min: [-80.0; 3],
                    max: [80.0; 3],
                    density: f.density as f32,
                    anisotropy: 0.55,
                    albedo: [0.85, 0.88, 0.92],
                    emission: [0.0; 3],
                    step_size: 1.0,
                    max_steps: 48,
                })
            } else {
                None
            }
        });

        let noise_volumes: Vec<NoiseVolume> = scene
            .env
            .clouds
            .iter()
            .map(|c| {
                let a = zup_to_yup([c.min[0] as f32, c.min[1] as f32, c.min[2] as f32]);
                let b = zup_to_yup([c.max[0] as f32, c.max[1] as f32, c.max[2] as f32]);
                let ymin = [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])];
                let ymax = [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])];
                NoiseVolume {
                    min: ymin,
                    max: ymax,
                    is_sphere: c.is_sphere,
                    density: c.density as f32,
                    noise_scale: c.noise_scale as f32,
                    octaves: c.octaves,
                    coverage: c.coverage as f32,
                    height_falloff: c.height_falloff as f32,
                    anisotropy: c.anisotropy as f32,
                    albedo: [c.albedo[0] as f32, c.albedo[1] as f32, c.albedo[2] as f32],
                    emission: [
                        c.emission[0] as f32,
                        c.emission[1] as f32,
                        c.emission[2] as f32,
                    ],
                    step_size: c.step_size as f32,
                    max_steps: c.max_steps,
                    seed: c.seed,
                }
            })
            .collect();

        let outline = scene.lighting.outline.map(|ol| sculta_render::post::OutlineOpts {
            width_px: ol.width_px as f32,
            depth_thresh: ol.depth_thresh as f32,
            normal_thresh: ol.normal_thresh as f32,
            id_edges: ol.id_edges,
            color: ol.color.map(|c| {
                [
                    srgb_to_linear(c[0] as f32),
                    srgb_to_linear(c[1] as f32),
                    srgb_to_linear(c[2] as f32),
                ]
            }),
            darken_albedo: ol.darken_albedo as f32,
        });

        let pt_scene = PtScene {
            tlas,
            mats: pt_mats,
            lights: LightSampler::build(pt_lights),
            hdri,
            sky,
        };
        let mut pt_opts = PtRenderOpts {
            samples: extra.samples.max(1),
            denoise: extra.denoise,
            clay_override,
            film_transparent: extra.film_transparent,
            exposure: post.exposure as f32,
            tonemap,
            bloom: post.bloom as f32,
            vignette: post.vignette as f32,
            grain: post.grain as f32,
            grain_seed: (t * 24.0).round() as u32,
            dither: true,
            cinema,
            volume,
            noise_volumes,
            outline,
            stylize,
            ..PtRenderOpts::default()
        };
        if diagnostic {
            // First-hit data needs no indirect bounces or beauty-driven adaptive termination.
            pt_opts.max_bounces = 1;
            pt_opts.adaptive_threshold = 0.0;
            pt_opts.denoise = false;
        }
        let data = render_pt_with_material_textures(&pt_scene, &pt_cam, &pt_opts, texture_options);
        let rgba = if diagnostic { aov_rgba_from_frame(&data, extra.view) } else { data.frame.rgba };
        return Ok((rgba, data.frame.width, data.frame.height));
    }

    let outline = scene.lighting.outline.map(|ol| sculta_render::post::OutlineOpts {
        width_px: ol.width_px as f32,
        depth_thresh: ol.depth_thresh as f32,
        normal_thresh: ol.normal_thresh as f32,
        id_edges: ol.id_edges,
        color: ol.color.map(|c| {
            [
                srgb_to_linear(c[0] as f32),
                srgb_to_linear(c[1] as f32),
                srgb_to_linear(c[2] as f32),
            ]
        }),
        darken_albedo: ol.darken_albedo as f32,
    });

    let opts = RenderOpts {
        width,
        height,
        aa,
        shadows,
        sky,
        tonemap,
        exposure: post.exposure as f32,
        film_transparent: extra.film_transparent,
        bloom: post.bloom as f32,
        fog,
        vignette: post.vignette as f32,
        grain: post.grain as f32,
        grain_seed: (t * 24.0).round() as u32,
        ao: post.ao as f32,
        ao_radius: post.ao_radius as f32,
        dither: true,
        clay_override,
        cinema,
        toon: scene.lighting.toon.map(|t| ToonOpts {
            bands: t.bands,
            softness: t.softness as f32,
            shadow: [
                t.shadow[0] as f32,
                t.shadow[1] as f32,
                t.shadow[2] as f32,
            ],
            rim: t.rim as f32,
            spec: t.spec as f32,
        }),
        outline,
        stylize,
    };

    let data = if let (Some(look),Some(names))=(&ctx.optics,optical_material_names) {
        let mut used=vec![false;mats.len()];
        for m in &mesh_ins {if let Some(v)=used.get_mut(m.material){*v=true;}}
        let plan=look.resolve(&names,&used,t)?;
        sculta_render::raster::render_with_optics(&mesh_ins,&mats,&lights,&cam,&opts,texture_options,fx,&plan)?
    } else {render_with_material_textures_and_vfx(&mesh_ins,&mats,&lights,&cam,&opts,texture_options,fx)?};
    let rgba = if diagnostic { aov_rgba_from_frame(&data, extra.view) } else { data.frame.rgba };
    Ok((rgba, data.frame.width, data.frame.height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pivot_rotation_keeps_pivot_fixed() {
        // 90 degrees about +Z
        let s = std::f64::consts::FRAC_1_SQRT_2;
        let pose = Pose {
            pos: [0.0, 0.0, 0.0],
            rot: [0.0, 0.0, s, s],
            scale: [1.0, 1.0, 1.0],
            has_pos: false,
            has_rot: true,
            has_scale: false,
        };
        let rot_mat = Some(quat_to_mat3(pose.rot));
        let pivot = Vec3::new(1.0, 2.0, 3.0);

        let at_pivot = apply_pose_to_point(pivot, &pose, rot_mat, Some(pivot));
        assert!((at_pivot - pivot).len() < 1e-12);

        let offset = apply_pose_to_point(
            pivot + Vec3::new(1.0, 0.0, 0.0),
            &pose,
            rot_mat,
            Some(pivot),
        );
        let expected = pivot + Vec3::new(0.0, 1.0, 0.0);
        assert!((offset - expected).len() < 1e-12);
    }

    fn test_box_scene_with_sun() -> Scene {
        let mut scene = Scene::new();
        scene
            .set_part("static_box", crate::primitives::make_box(1.0, 1.0, 1.0, 0))
            .expect("set static_box");
        scene.lighting.set_light(crate::lighting::SceneLight {
            name: "sun1".to_string(),
            kind: LightKind::Sun,
            at: Vec3::ZERO,
            dir: Vec3::new(-0.4, -0.6, -0.7),
            color: [1.0, 0.98, 0.92],
            intensity: 3.0,
            range: None,
        });
        scene
    }

    #[test]
    fn vfx_native_png_y_up_metres_and_hidden_or_empty_legacy_bytes() {
        let mut scene = test_box_scene_with_sun();
        // Kernel Z-up camera at negative Y corresponds to raster eye [0, 0, +4].
        scene.lighting.camera = Some(crate::lighting::SceneCamera {
            eye: Vec3::new(0., -4., 0.), target: Vec3::ZERO, fov_deg: 45.,
            aspect: None, near: 0.1, far: Some(20.),
        });
        let mut ctx = LitRenderContext::default();
        let opts = LitRenderOptions::default();
        let glow = |z| VfxPrimitive::Glow {
            center: [0., 0., z], radius: 0.19, color: [1., 0.08, 0.02], intensity: 4.,
        };
        let original = render_lit_png_bytes_ctx(&mut ctx, &scene, 64, 64, 1, true, 0., opts).unwrap();
        let mut frame = |fx: &[VfxPrimitive]| render_lit_vfx_png_bytes_ctx(
            &mut ctx, &scene, 64, 64, 1, true, 0., opts, fx).unwrap();
        assert_eq!(original, frame(&[]));
        assert_eq!(original, frame(&[glow(-1.)]));
        assert_ne!(original, frame(&[glow(1.)]));
        assert_eq!(frame(&[glow(1.)]), frame(&[glow(1.)]));
    }

    #[test]
    fn vfx_only_accepts_raster_beauty_instead_of_silently_losing_the_effect() {
        let scene = test_box_scene_with_sun();
        let mut ctx = LitRenderContext::default();
        let active = [VfxPrimitive::Glow {center: [0., 0., 1.], radius: 0.2,
            color: [1., 0.3, 0.1], intensity: 4.}];
        for (engine,view) in [(RenderEngine::PathTrace,RenderView::Beauty),
            (RenderEngine::Raster,RenderView::Normals), (RenderEngine::Raster,RenderView::Depth),
            (RenderEngine::Raster,RenderView::Clay)] {
            let opts = LitRenderOptions {engine, view, samples: 1, denoise: false, ..LitRenderOptions::default()};
            assert!(render_lit_vfx_png_bytes_ctx(&mut ctx, &scene, 16, 16, 1, false, 0., opts, &active)
                .unwrap_err().contains("E_VFX_RENDER_MODE"));
            let original = render_lit_png_bytes_ctx(&mut ctx, &scene, 16, 16, 1, false, 0., opts).unwrap();
            assert_eq!(original, render_lit_vfx_png_bytes_ctx(&mut ctx, &scene, 16, 16, 1, false, 0., opts, &[]).unwrap());
        }
    }

    #[test]
    fn lit_ctx_matches_fresh_render() {
        let scene = test_box_scene_with_sun();
        let opts = LitRenderOptions {
            engine: RenderEngine::PathTrace,
            samples: 2,
            denoise: false,
            clay_override: false,
            film_transparent: false,
            view: RenderView::Beauty,
        };
        let fresh = render_lit_png_bytes_with_opts(&scene, 32, 24, 1, true, 0.0, opts)
            .expect("fresh render");
        let mut ctx = LitRenderContext::default();
        let first = render_lit_png_bytes_ctx(&mut ctx, &scene, 32, 24, 1, true, 0.0, opts)
            .expect("ctx first render");
        let second = render_lit_png_bytes_ctx(&mut ctx, &scene, 32, 24, 1, true, 0.0, opts)
            .expect("ctx second render");
        assert_eq!(fresh, first);
        assert_eq!(fresh, second);
    }

    #[test]
    fn lit_ctx_reuses_static_blas() {
        let mut scene = test_box_scene_with_sun();
        scene
            .set_part("moving_box", crate::primitives::make_box(0.5, 0.5, 0.5, 0))
            .expect("set moving_box");
        scene
            .anim
            .set_key("moving_box", crate::anim::AnimProp::Pos, 0.0, [0.0, 0.0, 0.0], "linear");
        scene
            .anim
            .set_key("moving_box", crate::anim::AnimProp::Pos, 1.0, [2.0, 0.0, 0.0], "linear");
        let opts = LitRenderOptions {
            engine: RenderEngine::PathTrace,
            samples: 1,
            denoise: false,
            clay_override: false,
            film_transparent: false,
            view: RenderView::Beauty,
        };
        let mut ctx = LitRenderContext::default();
        let _ = render_lit_png_bytes_ctx(&mut ctx, &scene, 16, 16, 1, true, 0.0, opts)
            .expect("frame 0");
        assert_eq!(ctx.blas_cache_len(), 1);
        let _ = render_lit_png_bytes_ctx(&mut ctx, &scene, 16, 16, 1, true, 0.5, opts)
            .expect("frame 1");
        assert_eq!(ctx.blas_cache_len(), 1);
    }

    #[test]
    fn lit_rgb24_len_and_alpha() {
        let scene = test_box_scene_with_sun();
        let (w, h) = (32, 24);
        let opts = LitRenderOptions {
            engine: RenderEngine::PathTrace,
            samples: 1,
            denoise: false,
            clay_override: false,
            film_transparent: false,
            view: RenderView::Beauty,
        };
        let mut ctx = LitRenderContext::default();
        let png = render_lit_png_bytes_ctx(&mut ctx, &scene, w, h, 1, true, 0.0, opts)
            .expect("png render");
        let rgb = render_lit_rgb24_ctx(&mut ctx, &scene, w, h, 1, true, 0.0, opts)
            .expect("rgb24 render");
        assert_eq!(rgb.len(), w * h * 3);
        let decoded =
            sculta_tex::png::decode_png(&png, (w * h) as u64).expect("decode png");
        let mut expected = Vec::with_capacity(w * h * 3);
        for px in decoded.data.chunks_exact(4) {
            expected.extend_from_slice(&px[..3]);
        }
        assert_eq!(rgb, expected);
    }

    fn test_cube_scene_with_named_cam() -> Scene {
        let mut scene = Scene::new();
        let mesh = crate::primitives::make_box(1.0, 1.0, 2.0, 0);
        scene.set_part("cube", mesh).unwrap();
        scene.lighting.set_light(crate::lighting::SceneLight {
            name: "sun1".to_string(),
            kind: LightKind::Sun,
            at: Vec3::ZERO,
            dir: Vec3::new(-0.4, -0.6, -0.7),
            color: [1.0, 0.98, 0.92],
            intensity: 3.0,
            range: None,
        });
        scene.lighting.cameras.push(crate::lighting::NamedCamera {
            name: "cam1".to_string(),
            eye: Vec3::new(0.0, -5.0, 1.0),
            target: Vec3::new(0.0, 0.0, 1.0),
            fov_deg: 45.0,
            near: 0.1,
            far: Some(100.0),
            lens: CameraLens::Perspective,
            fstop: None,
            focus_dist: None,
            shutter: 0.0,
        });
        scene
    }

    #[test]
    fn animated_fov_changes_render() {
        let mut scene = test_cube_scene_with_named_cam();
        scene.anim.set_scalar_key("cam1", "fov", 0.0, 25.0);
        scene.anim.set_scalar_key("cam1", "fov", 1.0, 90.0);
        let img0 = render_lit_png_bytes_at(&scene, 64, 48, 1, true, 0.0).expect("render t=0");
        let img1 = render_lit_png_bytes_at(&scene, 64, 48, 1, true, 1.0).expect("render t=1");
        assert_ne!(img0, img1);
    }

    #[test]
    fn roll_rotates_horizon() {
        let mut scene = test_cube_scene_with_named_cam();
        scene.anim.set_scalar_key("cam1", "roll", 0.0, 0.0);
        scene.anim.set_scalar_key("cam1", "roll", 1.0, 35.0);
        let img0 = render_lit_png_bytes_at(&scene, 64, 48, 1, true, 0.0).expect("render t=0");
        let img1 = render_lit_png_bytes_at(&scene, 64, 48, 1, true, 1.0).expect("render t=1");
        assert_ne!(img0, img1);
    }

    fn atlas_texture(name: &str, width: usize, height: usize, rgba: &[[u8; 4]]) -> Texture {
        assert_eq!(width * height, rgba.len());
        let bytes: Vec<_> = rgba.iter().flatten().copied().collect();
        Texture {
            name: name.into(),
            mime: "image/png",
            data: crate::render::encode_rgba8_png(width, height, &bytes).unwrap().into(),
            sampler: [9729, 9987, 33071, 33071],
        }
    }

    fn atlas_scene(mirror_maps: bool, occlusion: [u8; 2]) -> Scene {
        let mut mesh = crate::mesh::PolyMesh::new();
        for (chart, (x0, x1, u0, u1, low, high)) in [
            (-1.0, -0.02, -0.4, 0.1, 0.25, 0.75),
            (0.02, 1.0, 0.9, 1.4, 0.75, 0.25),
        ].into_iter().enumerate() {
            let a = mesh.add_vert(Vec3::new(x0, 0.0, -0.5));
            let b = mesh.add_vert(Vec3::new(x1, 0.0, -0.5));
            let c = mesh.add_vert(Vec3::new(x1, 0.0, 0.5));
            let d = mesh.add_vert(Vec3::new(x0, 0.0, 0.5));
            let fi = mesh.add_face(smallvec::smallvec![a, b, c, d], 0, Some(if chart == 0 {"left"} else {"right"}));
            mesh.faces[fi].uvs = vec![[u0, low], [u1, low], [u1, high], [u0, high]];
        }
        let left_n = [128, 204, 230, 255];
        let right_n = if mirror_maps { [128, 51, 230, 255] } else { left_n };
        mesh.materials.push(Material {
            name: "atlas_surface".into(),
            color: [0.75, 0.75, 0.75, 1.0],
            metallic: 0.0,
            roughness: 1.0,
            normal_tex: Some(atlas_texture("mirrored.png", 4, 1, &[left_n, left_n, right_n, right_n])),
            orm_tex: Some(atlas_texture("roughness.png", 2, 1, &[[13, 128, 0, 255], [30, 128, 0, 255]])),
            occlusion_tex: Some(atlas_texture("occlusion.png", 2, 1, &[
                [occlusion[0], 223, 37, 255], [occlusion[1], 223, 37, 255],
            ])),
            occlusion_strength: 0.5,
            ..Material::default()
        });
        let mut scene = Scene::new();
        scene.set_part("atlas", mesh).unwrap();
        scene.lighting.cameras.push(crate::lighting::NamedCamera {
            name: "atlas_camera".into(),
            eye: Vec3::new(0.0, -3.0, 0.0),
            target: Vec3::ZERO,
            fov_deg: 38.0,
            near: 0.01,
            far: Some(100.0),
            lens: CameraLens::Perspective,
            fstop: None,
            focus_dist: None,
            shutter: 0.0,
        });
        scene.lighting.set_light(crate::lighting::SceneLight {
            name: "atlas_sun".into(), kind: LightKind::Sun, at: Vec3::ZERO,
            dir: Vec3::new(0.2, 0.9, -0.4), color: [1.0; 3], intensity: 0.35, range: None,
        });
        scene
    }

    fn atlas_view(scene: &Scene, view: RenderView, engine: RenderEngine, samples: u32) -> Vec<u8> {
        let extra = LitRenderOptions { engine, samples, view, denoise: false, ..LitRenderOptions::default() };
        render_lit_rgba_ctx(&mut LitRenderContext::default(), scene, 80, 64, 1, false, 0.0, extra).unwrap().0
    }

    fn atlas_texel(image: &[u8], x: usize, y: usize) -> &[u8] {
        let i = (y * 80 + x) * 4;
        &image[i..i + 4]
    }

    #[test]
    fn glb_atlas_keeps_the_mirrored_world_normal_and_linear_authored_ao() {
        let scene = atlas_scene(true, [64, 192]);
        let glb = crate::export::write_glb_bytes(scene.get_part("atlas").unwrap(), true).unwrap();
        let mesh = crate::import::read_glb_bytes(&glb).unwrap();
        assert_eq!(mesh.materials[0].normal_tex.as_ref().unwrap().sampler, [9729, 9987, 33071, 33071]);
        let mut imported = scene.clone();
        imported.set_part("atlas", mesh).unwrap();
        for engine in [RenderEngine::Raster, RenderEngine::PathTrace] {
            let n_native = atlas_view(&scene, RenderView::Normals, engine, 3);
            let n_glb = atlas_view(&imported, RenderView::Normals, engine, 3);
            let l = atlas_texel(&n_glb, 23, 32);
            let r = atlas_texel(&n_glb, 56, 32);
            assert!(l[1] < 65 && l[2] > 220, "{engine:?}: {l:?}");
            assert_eq!(l, r, "{engine:?}: mirrored V was not corrected");
            assert_eq!(l, atlas_texel(&n_native, 23, 32));
            assert_eq!(r, atlas_texel(&n_native, 56, 32));
            let ao = atlas_view(&imported, RenderView::AuthoredOcclusion, engine, 3);
            // Separate R channel and 0.5 strength; neither sRGB decoding nor packed R applies.
            for (x, expected) in [(23, 160u8), (56, 224u8)] {
                let px = atlas_texel(&ao, x, 32);
                assert!(px[0].abs_diff(expected) <= 1 && px[0] == px[1] && px[1] == px[2] && px[3] == 255,
                    "{engine:?}: unexpected authored AO {px:?}");
            }
            assert_eq!(atlas_texel(&ao, 0, 0), [0, 0, 0, 0]);
        }

        let wrong = atlas_scene(false, [64, 192]);
        for engine in [RenderEngine::Raster, RenderEngine::PathTrace] {
            let n = atlas_view(&wrong, RenderView::Normals, engine, 3);
            assert!(atlas_texel(&n, 23, 32)[1] < 65);
            assert!(atlas_texel(&n, 56, 32)[1] > 190, "{engine:?}: control must show the wrong V sign");
        }
    }

    #[test]
    fn glb_ao_keeps_its_own_sampler_and_mr_alone_does_not_imply_occlusion() {
        let mut scene = atlas_scene(true, [64, 192]);
        let mut mesh = scene.get_part("atlas").unwrap().as_ref().clone();
        let mut ao = mesh.materials[0].orm_tex.as_ref().unwrap().clone();
        ao.sampler = [9729, 9987, 33648, 33071];
        mesh.materials[0].occlusion_tex = Some(ao);
        let glb = crate::export::write_glb_bytes(&mesh, true).unwrap();
        let imported = crate::import::read_glb_bytes(&glb).unwrap();
        let imported_mat = &imported.materials[0];
        let packed = imported_mat.orm_tex.as_ref().unwrap();
        let separate = imported_mat.occlusion_tex.as_ref().expect("the distinct sampler matters");
        assert_eq!(packed.data, separate.data);
        assert_eq!(packed.sampler[2], 33071);
        assert_eq!(separate.sampler[2], 33648);

        // Remove only the optional occlusionTexture from this otherwise identical GLB.
        let len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        let mut json: serde_json::Value = serde_json::from_slice(&glb[20..20 + len]).unwrap();
        for mat in json["materials"].as_array_mut().unwrap() {
            mat.as_object_mut().unwrap().remove("occlusionTexture");
        }
        let mut json = serde_json::to_vec(&json).unwrap();
        while json.len() % 4 != 0 { json.push(b' '); }
        let mut without_ao = glb[..12].to_vec();
        without_ao.extend_from_slice(&(json.len() as u32).to_le_bytes());
        without_ao.extend_from_slice(&glb[16..20]);
        without_ao.extend_from_slice(&json);
        without_ao.extend_from_slice(&glb[20 + len..]);
        let size = without_ao.len() as u32;
        without_ao[8..12].copy_from_slice(&size.to_le_bytes());
        let imported = crate::import::read_glb_bytes(&without_ao).unwrap();
        assert!(imported.materials[0].orm_tex.is_some());
        assert!(imported.materials[0].occlusion_tex.is_none());
        assert_eq!(imported.materials[0].occlusion_strength, 0.0);
        scene.set_part("atlas", imported).unwrap();
        for engine in [RenderEngine::Raster, RenderEngine::PathTrace] {
            let aov = atlas_view(&scene, RenderView::AuthoredOcclusion, engine, 1);
            assert_eq!(atlas_texel(&aov, 23, 32), [255; 4]);
            assert_eq!(atlas_texel(&aov, 56, 32), [255; 4]);
        }
    }

    #[test]
    fn authored_occlusion_changes_raster_ambient_but_not_physical_beauty() {
        let lit_ao = atlas_scene(true, [255, 255]);
        let dark_ao = atlas_scene(true, [0, 0]);
        let beauty = |scene, engine| atlas_view(scene, RenderView::Beauty, engine, 3);
        let lit_r = beauty(&lit_ao, RenderEngine::Raster);
        let dark_r = beauty(&dark_ao, RenderEngine::Raster);
        assert_ne!(atlas_texel(&lit_r, 23, 32), atlas_texel(&dark_r, 23, 32));
        assert_eq!(beauty(&lit_ao, RenderEngine::PathTrace), beauty(&dark_ao, RenderEngine::PathTrace));
        assert_ne!(
            atlas_view(&lit_ao, RenderView::AuthoredOcclusion, RenderEngine::PathTrace, 3),
            atlas_view(&dark_ao, RenderView::AuthoredOcclusion, RenderEngine::PathTrace, 3),
        );
    }

    #[test]
    fn minifying_color_uses_linear_light_mips_in_both_backends() {
        let mut scene = atlas_scene(true, [255, 255]);
        let mut mesh = scene.get_part("atlas").unwrap().as_ref().clone();
        let stride = 256;
        let alternating: Vec<_> = (0..stride).map(|i| {
            let c = if i % 2 == 0 { 0 } else { 255 };
            [c, c, c, 255]
        }).collect();
        mesh.materials[0].color = [1.0; 4];
        mesh.materials[0].base_color_tex = Some(atlas_texture("checker.png", stride, 1, &alternating));
        mesh.faces[0].uvs = vec![[0.0, 0.25], [1.0, 0.25], [1.0, 0.75], [0.0, 0.75]];
        scene.set_part("atlas", mesh).unwrap();
        for engine in [RenderEngine::Raster, RenderEngine::PathTrace] {
            let aov = atlas_view(&scene, RenderView::Albedo, engine, 1);
            for x in 17..29 {
                let value = atlas_texel(&aov, x, 32)[0];
                assert!(value.abs_diff(188) <= 1, "{engine:?}: mip expected 188, got {value} at {x}");
            }
        }
    }

    #[test]
    fn invalid_bound_texture_errors_instead_of_rendering_an_untextured_asset() {
        for (mime, payload, sampler, detail) in [
            ("image/png", &b"broken PNG"[..], [0; 4], "PNG decode failed"),
            ("image/jpeg", &b"broken JPEG"[..], [0; 4], "JPEG decode failed"),
            ("image/webp", &b"unsupported format"[..], [0; 4], "unsupported image MIME"),
            ("image/png", &b"irrelevant"[..], [0, 17, 0, 0], "unsupported glTF minFilter 17"),
        ] {
            let mut scene = atlas_scene(true, [255, 255]);
            let mut mesh = scene.get_part("atlas").unwrap().as_ref().clone();
            mesh.materials[0].normal_tex = Some(Texture {
                name: "failed_map".into(), mime, data: payload.into(), sampler,
            });
            scene.set_part("atlas", mesh).unwrap();
            for engine in [RenderEngine::Raster, RenderEngine::PathTrace] {
                let err = render_lit_png_bytes_with_opts(&scene, 24, 24, 1, false, 0.0, LitRenderOptions {
                    engine, samples: 1, ..LitRenderOptions::default()
                }).unwrap_err();
                for expected in ["atlas", "atlas_surface", "normal", "failed_map", detail] {
                    assert!(err.contains(expected), "{err}");
                }
            }
        }
    }

    #[test]
    fn aov_views_and_jpeg_bytes_valid() {
        let scene = test_box_scene_with_sun();
        let (w, h) = (32, 24);
        let mut ctx = LitRenderContext::default();
        for view in [
            RenderView::Normals,
            RenderView::Depth,
            RenderView::Wireframe,
        ] {
            let opts = LitRenderOptions {
                view,
                ..LitRenderOptions::default()
            };
            let (rgba, rw, rh) =
                render_lit_rgba_ctx(&mut ctx, &scene, w, h, 1, true, 0.0, opts)
                    .expect("aov render");
            assert_eq!((rw, rh), (w, h));
            assert_eq!(rgba.len(), w * h * 4);
        }
        let jpeg = render_lit_jpeg_bytes_ctx(
            &mut ctx,
            &scene,
            w,
            h,
            1,
            true,
            0.0,
            LitRenderOptions::default(),
            85,
        )
        .expect("jpeg render");
        assert!(jpeg.len() >= 2);
        assert_eq!(&jpeg[..2], &[0xFF, 0xD8]);
    }
}
