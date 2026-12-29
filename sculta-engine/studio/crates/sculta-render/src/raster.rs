//! CPU Z-buffer triangle rasterizer with Principled-style PBR shading, sun shadows, sky SH9 IBL, and supersampling.

#[path = "vfx.rs"]
pub mod vfx;
#[path = "optics_indirect.rs"] mod optics_indirect;
#[path = "botanical_light.rs"] mod botanical_light;
#[path = "optics_light.rs"] mod optics_light;
#[path = "optics_water.rs"] mod optics_water;
#[path = "optics_air.rs"] mod optics_air;
#[path = "optics_lens.rs"] mod optics_lens;
#[path = "optics.rs"] pub mod optics;

use crate::brdf::{ibl_ambient, PreparedDirect, Surface};
use crate::color::{linear3_to_srgb, Tonemap};
use crate::material::{
    clearcoat_attenuation, clearcoat_specular, orm_from_texel, perturb_normal, sheen_charlie,
    tangent_from_uv,
};
use crate::post::bloom;
use crate::shadow::{
    build_cube_shadow, build_dir_shadow, build_persp_shadow, CubeShadowMap, PerspShadowMap,
    ShadowMap,
};
use crate::sky::{eval_irradiance_sh9, sky_radiance, sky_sh9, SkyParams};
use crate::texture::{
    Footprint, MaterialTextureOptions, PreparedMaterial, PreparedTexture, LEVEL_ZERO,
};

/// Triangle mesh geometry input for [`render`].
#[derive(Debug, Clone, Copy)]
pub struct MeshIn<'a> {
    /// Vertex positions in world space.
    pub positions: &'a [[f32; 3]],
    /// Vertex normals in world space (same length as `positions`).
    pub normals: &'a [[f32; 3]],
    /// Optional texture coordinates.
    pub uvs: Option<&'a [[f32; 2]]>,
    /// Optional per-vertex linear RGB color multiplier.
    pub colors: Option<&'a [[f32; 3]]>,
    /// Triangle index triplets into `positions` and `normals`.
    pub indices: &'a [u32],
    /// Index into the `mats` slice passed to [`render`].
    pub material: usize,
}

/// RGBA8 input for [`MatIn`]. Transfer depends on the material slot, not the image metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TexIn {
    /// Texture width in texels.
    pub width: usize,
    /// Texture height in texels.
    pub height: usize,
    /// Row-major RGBA8 bytes (`4 * width * height`): RGB sRGB for color, linear for data; alpha linear.
    pub rgba: Vec<u8>,
}

/// PBR material parameters in linear color space.
#[derive(Debug, Clone, PartialEq)]
pub struct MatIn {
    /// Linear-light base color (`[r, g, b, a]`).
    pub base_color: [f32; 4],
    /// Optional sRGB 8-bit RGBA texture modulating `base_color`.
    pub base_color_tex: Option<TexIn>,
    /// Metalness factor in `[0, 1]`.
    pub metallic: f32,
    /// Perceptual roughness in `[0, 1]`.
    pub roughness: f32,
    /// Linear-light emissive radiance.
    pub emissive: [f32; 3],
    /// Optional sRGB 8-bit RGBA texture modulating `emissive`.
    pub emissive_tex: Option<TexIn>,
    /// Optional tangent-space normal map (linear RGB in `[0, 255]`).
    pub normal_tex: Option<TexIn>,
    /// Normal map perturbation strength (default `1.0`).
    pub normal_scale: f32,
    /// Optional glTF ORM texture (`R` occlusion, `G` roughness, `B` metallic; linear).
    pub orm_tex: Option<TexIn>,
    /// Clearcoat layer intensity in `[0, 1]` (default `0.0`).
    pub clearcoat: f32,
    /// Clearcoat perceptual roughness in `[0, 1]` (default `0.0`).
    pub clearcoat_roughness: f32,
    /// Linear-light sheen color (default `[0.0, 0.0, 0.0]`).
    pub sheen_color: [f32; 3],
    /// Sheen roughness in `[0, 1]` (default `0.5`).
    pub sheen_roughness: f32,
    /// Optional alpha-test cutoff; pixels with base alpha `< cutoff` are discarded.
    pub alpha_cutoff: Option<f32>,
    /// Ordered procedural 3D surface modifiers evaluated in world space.
    pub surface_mods: Vec<crate::proc_surface::SurfaceMod>,
}

/// Optional ambient-occlusion settings for a raster material.
#[derive(Debug, Clone, PartialEq)]
pub struct MaterialOcclusionIn {
    /// Separate linear occlusion map (R channel), overriding packed ORM occlusion.
    pub texture: Option<TexIn>,
    /// Blend from unoccluded (`0`) to fully applying the sampled visibility (`1`).
    pub strength: f32,
}

/// Scene light source.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LightIn {
    /// Omnidirectional point light with inverse-square falloff.
    Point {
        pos: [f32; 3],
        color: [f32; 3],
        intensity: f32,
    },
    /// Directional sun light (`dir` points toward the sun).
    Sun {
        dir: [f32; 3],
        color: [f32; 3],
        intensity: f32,
    },
    /// Spotlight with inverse-square falloff and smooth angular cone.
    Spot {
        pos: [f32; 3],
        /// Unit direction the light points along.
        dir: [f32; 3],
        color: [f32; 3],
        intensity: f32,
        inner_deg: f32,
        outer_deg: f32,
    },
}

/// Perspective pinhole camera parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraIn {
    /// Camera world-space position.
    pub eye: [f32; 3],
    /// World-space point the camera looks toward.
    pub target: [f32; 3],
    /// World-space up hint vector.
    pub up: [f32; 3],
    /// Vertical field of view in degrees.
    pub fov_y_deg: f32,
    /// Near clip distance (`> 0`).
    pub near: f32,
    /// Far clip distance (`> near`).
    pub far: f32,
}

/// Exponential height fog parameters applied to covered geometry in linear HDR space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FogIn {
    /// Fog density (`<= 0.0` disables fog).
    pub density: f32,
    /// Exponential height falloff coefficient (`k`).
    pub height_falloff: f32,
    /// Linear RGB fog color.
    pub color: [f32; 3],
    /// Distance from the camera before fog begins.
    pub start: f32,
}

/// Cinematic compositor post-processing options for [`RenderOpts`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CinemaOpts {
    /// Anamorphic glare streak strength (`0.0` disables).
    pub glare_streaks: f32,
    /// Luminance threshold above which glare streaks are extracted.
    pub glare_threshold: f32,
    /// Glare streak decay length in pixels.
    pub glare_length: usize,
    /// Radial lens distortion coefficient (`0.0` disables).
    pub lens_distortion: f32,
    /// Chromatic dispersion coefficient (`0.0` disables).
    pub dispersion: f32,
    /// Scales distorted image to fit within frame bounds when `true`.
    pub lens_fit: bool,
    /// Lift (shadow offset) per RGB channel.
    pub lift: [f32; 3],
    /// Gamma (midtone power) per RGB channel.
    pub gamma: [f32; 3],
    /// Gain (highlight multiplier) per RGB channel.
    pub gain: [f32; 3],
    /// Rec.709 luminance saturation multiplier.
    pub saturation: f32,
    /// Distance in metres where mist haze begins.
    pub mist_start: f32,
    /// Mist depth range in metres (`0.0` disables mist haze).
    pub mist_depth: f32,
    /// Linear RGB mist haze color.
    pub mist_color: [f32; 3],
    /// Uses quadratic falloff when `true`, linear when `false`.
    pub mist_quadratic: bool,
}

impl Default for CinemaOpts {
    fn default() -> Self {
        Self {
            glare_streaks: 0.0,
            glare_threshold: 1.2,
            glare_length: 32,
            lens_distortion: 0.0,
            dispersion: 0.0,
            lens_fit: true,
            lift: [0.0; 3],
            gamma: [1.0; 3],
            gain: [1.0; 3],
            saturation: 1.0,
            mist_start: 0.0,
            mist_depth: 0.0,
            mist_color: [0.6, 0.7, 0.8],
            mist_quadratic: true,
        }
    }
}

/// Toon (cel) shading parameters for `RenderOpts`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToonOpts {
    /// Number of quantized diffuse lighting bands (clamped to `2..=8`).
    pub bands: u32,
    /// Smoothstep transition width between bands.
    pub softness: f32,
    /// RGB tint multiplier for ambient shadow fill.
    pub shadow: [f32; 3],
    /// Rim highlight strength and coverage (`0.0` disables rim).
    pub rim: f32,
    /// Specular band threshold (`>= 1.0` disables specular).
    pub spec: f32,
}

/// Rendering configuration options.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderOpts {
    /// Output image width in pixels.
    pub width: usize,
    /// Output image height in pixels.
    pub height: usize,
    /// Supersampling factor per axis (`1`, `2`, or `4`).
    pub aa: u32,
    /// Enables shadow maps for sun, spot and point lights.
    pub shadows: bool,
    /// Optional analytic sky for background radiance and SH9 IBL ambient.
    pub sky: Option<SkyParams>,
    /// Display tonemapping operator.
    pub tonemap: Tonemap,
    /// Linear exposure multiplier applied before bloom and tonemapping.
    pub exposure: f32,
    /// When `true`, background pixels have alpha `0`.
    pub film_transparent: bool,
    /// Bloom strength (`0.0` disables bloom).
    pub bloom: f32,
    /// Optional exponential height fog applied to covered pixels before exposure and tonemapping.
    pub fog: Option<FogIn>,
    /// Radial corner darkening strength (`0.0` disables vignette).
    pub vignette: f32,
    /// Film grain strength (`0.0` disables grain).
    pub grain: f32,
    /// Deterministic seed for film grain.
    pub grain_seed: u32,
    /// Screen-space ambient occlusion strength (`0.0` disables SSAO).
    pub ao: f32,
    /// Screen-space ambient occlusion radius in metres.
    pub ao_radius: f32,
    /// Enables ±1 LSB triangular-PDF dithering on 8-bit sRGB output.
    pub dither: bool,
    /// Overrides all materials with matte off-white clay while keeping geometry normals, shadows, SSAO, and sky IBL.
    pub clay_override: bool,
    /// Cinematic compositor post-processing options.
    pub cinema: CinemaOpts,
    /// Optional toon (cel) shading configuration.
    pub toon: Option<ToonOpts>,
    /// Optional screen-space AOV outline pass.
    pub outline: Option<crate::post::OutlineOpts>,
    /// Optional stylization post-processing passes.
    pub stylize: crate::post::StylizeOpts,
}

/// Rendered image buffers returned by [`render`].
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// Output width in pixels.
    pub width: usize,
    /// Output height in pixels.
    pub height: usize,
    /// Row-major sRGB 8-bit RGBA pixels (`4 * width * height` bytes).
    pub rgba: Vec<u8>,
    /// Row-major normalized depth buffer in `[0, 1]` (`1.0` for background).
    pub depth: Vec<f32>,
    /// Row-major object IDs (`0` = background, else `mesh_index + 1`).
    pub object_id: Vec<u32>,
    /// Row-major world-space unit normals of the nearest surface (`[0,0,0]` for background).
    pub normal: Vec<[f32; 3]>,
    /// Row-major linear base colour (albedo) of the nearest surface before lighting (`[0,0,0]` for background).
    pub albedo: Vec<[f32; 3]>,
}

/// A conventional image frame and an optional additional material-data diagnostic.
pub struct FrameWithMaterialData {
    pub frame: Frame,
    /// Linear authored AO after strength, before lighting/SSAO; empty when not requested.
    pub authored_occlusion: Vec<f32>,
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len.is_finite() && len > 1e-6 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0, 0.0, 1.0]
    }
}

fn reflect(incident: [f32; 3], normal: [f32; 3]) -> [f32; 3] {
    let k = 2.0 * dot(incident, normal);
    sub(incident, scale(normal, k))
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn apply_height_fog(rgb: [f32; 3], eye: [f32; 3], pos: [f32; 3], fog: &FogIn) -> [f32; 3] {
    let diff = sub(pos, eye);
    let d = dot(diff, diff).sqrt();
    let dd = (d - fog.start).max(0.0);
    let h0 = eye[1];
    let h1 = pos[1];
    let k = fog.height_falloff;
    let dh = h1 - h0;
    let k_dh = k * dh;
    let tau = if (k.abs() * dh.abs()) < 1e-4 {
        fog.density * (-k * (h0 + h1) * 0.5).exp() * dd
    } else {
        fog.density * (-k * h0).exp() * dd * (1.0 - (-k_dh).exp()) / k_dh
    };
    let tau = tau.clamp(0.0, 50.0);
    let factor = 1.0 - (-tau).exp();
    let inv = 1.0 - factor;
    [
        rgb[0] * inv + fog.color[0] * factor,
        rgb[1] * inv + fog.color[1] * factor,
        rgb[2] * inv + fog.color[2] * factor,
    ]
}

struct CamBasis {
    eye: [f32; 3],
    right: [f32; 3],
    up: [f32; 3],
    forward: [f32; 3],
    tan_half_fov: f32,
    aspect: f32,
    near: f32,
    far: f32,
}

impl CamBasis {
    fn from_camera(cam: &CameraIn, width: usize, height: usize) -> Self {
        let forward = normalize(sub(cam.target, cam.eye));
        let up_hint = if dot(forward, normalize(cam.up)).abs() < 0.999 {
            cam.up
        } else if forward[1].abs() < 0.99 {
            [0.0, 1.0, 0.0]
        } else {
            [0.0, 0.0, 1.0]
        };
        let right = normalize(cross(forward, up_hint));
        let up = cross(right, forward);
        let fov = cam.fov_y_deg.clamp(1.0, 179.0).to_radians();
        let tan_half_fov = (fov * 0.5).tan();
        let aspect = width.max(1) as f32 / height.max(1) as f32;
        let near = cam.near.max(1e-4);
        let far = cam.far.max(near + 1e-3);
        Self {
            eye: cam.eye,
            right,
            up,
            forward,
            tan_half_fov,
            aspect,
            near,
            far,
        }
    }

    fn to_cam_space(&self, p: [f32; 3]) -> [f32; 3] {
        let d = sub(p, self.eye);
        [dot(d, self.right), dot(d, self.up), dot(d, self.forward)]
    }

    fn ray_dir(&self, px_norm_x: f32, px_norm_y: f32) -> [f32; 3] {
        let ndc_x = px_norm_x * 2.0 - 1.0;
        let ndc_y = 1.0 - px_norm_y * 2.0;
        normalize(add(
            self.forward,
            add(
                scale(self.right, ndc_x * self.tan_half_fov * self.aspect),
                scale(self.up, ndc_y * self.tan_half_fov),
            ),
        ))
    }
}

#[derive(Clone, Copy)]
struct ClipVert {
    world_pos: [f32; 3],
    world_norm: [f32; 3],
    cam_pos: [f32; 3],
    uv: [f32; 2],
    color: [f32; 3],
}

fn lerp_vert(a: ClipVert, b: ClipVert, t: f32) -> ClipVert {
    ClipVert {
        world_pos: lerp3(a.world_pos, b.world_pos, t),
        world_norm: normalize(lerp3(a.world_norm, b.world_norm, t)),
        cam_pos: lerp3(a.cam_pos, b.cam_pos, t),
        uv: [
            a.uv[0] + (b.uv[0] - a.uv[0]) * t,
            a.uv[1] + (b.uv[1] - a.uv[1]) * t,
        ],
        color: lerp3(a.color, b.color, t),
    }
}

fn clip_near_plane(tri: [ClipVert; 3], near: f32) -> ([ClipVert; 4], usize) {
    let mut out = [tri[0]; 4];
    let mut count = 0_usize;

    for i in 0..3 {
        let a = tri[i];
        let b = tri[(i + 1) % 3];
        let a_in = a.cam_pos[2] >= near;
        let b_in = b.cam_pos[2] >= near;

        if a_in && b_in {
            if count < 4 {
                out[count] = b;
                count += 1;
            }
        } else if a_in && !b_in {
            let denom = b.cam_pos[2] - a.cam_pos[2];
            let t = if denom.abs() > 1e-8 {
                ((near - a.cam_pos[2]) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            if count < 4 {
                out[count] = lerp_vert(a, b, t);
                count += 1;
            }
        } else if !a_in && b_in {
            let denom = b.cam_pos[2] - a.cam_pos[2];
            let t = if denom.abs() > 1e-8 {
                ((near - a.cam_pos[2]) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            if count < 4 {
                out[count] = lerp_vert(a, b, t);
                count += 1;
            }
            if count < 4 {
                out[count] = b;
                count += 1;
            }
        }
    }

    (out, count)
}

struct ProjVert {
    sx: f32,
    sy: f32,
    z_ndc: f32,
    inv_w: f32,
    pos_over_w: [f32; 3],
    norm_over_w: [f32; 3],
    uv_over_w: [f32; 2],
    color_over_w: [f32; 3],
}

fn project_vert(v: ClipVert, basis: &CamBasis, sw: usize, sh: usize) -> ProjVert {
    let cz = v.cam_pos[2].max(basis.near);
    let inv_w = 1.0 / cz;
    let ndc_x = v.cam_pos[0] / (cz * basis.tan_half_fov * basis.aspect);
    let ndc_y = v.cam_pos[1] / (cz * basis.tan_half_fov);
    let z_ndc = (basis.far * (cz - basis.near)) / (cz * (basis.far - basis.near));
    ProjVert {
        sx: (ndc_x * 0.5 + 0.5) * sw as f32,
        sy: (0.5 - ndc_y * 0.5) * sh as f32,
        z_ndc,
        inv_w,
        pos_over_w: scale(v.world_pos, inv_w),
        norm_over_w: scale(v.world_norm, inv_w),
        uv_over_w: [v.uv[0] * inv_w, v.uv[1] * inv_w],
        color_over_w: scale(v.color, inv_w),
    }
}

struct TriAttr<'a> {
    /// Actual triangle plane, only evaluated for tagged leaf materials.
    leaf_face_norm: [f32;3],
    object_id: u32,
    material_id: usize,
    mat: &'a MatIn,
    base_tex: Option<&'a PreparedTexture<'a>>,
    needs_uv_footprint: bool,
    has_uv: bool,
    has_color: bool,
    tangent: [f32; 3],
    tangent_sign: f32,
}

struct GBuffer {
    w: usize,
    h: usize,
    depth: Vec<f32>,
    object_id: Vec<u32>,
    material_id: Vec<usize>,
    world_pos: Vec<[f32; 3]>,
    world_norm: Vec<[f32; 3]>,
    leaf_face_norm: Vec<[f32;3]>,
    tangent: Vec<[f32; 3]>,
    tangent_sign: Vec<f32>,
    uv: Vec<[f32; 2]>,
    uv_footprint: Vec<Footprint>,
    has_uv: Vec<bool>,
    color: Vec<[f32; 3]>,
}

impl GBuffer {
    fn new(w: usize, h: usize, with_footprint: bool) -> Self {
        let n = w * h;
        Self {
            w,
            h,
            depth: vec![1.0_f32; n],
            object_id: vec![0_u32; n],
            material_id: vec![0_usize; n],
            world_pos: vec![[0.0_f32; 3]; n],
            world_norm: vec![[0.0, 1.0, 0.0]; n],
            leaf_face_norm: Vec::new(),
            tangent: vec![[1.0, 0.0, 0.0]; n],
            tangent_sign: vec![1.0_f32; n],
            uv: vec![[0.0_f32; 2]; n],
            uv_footprint: if with_footprint { vec![LEVEL_ZERO; n] } else { Vec::new() },
            has_uv: vec![false; n],
            color: vec![[1.0_f32; 3]; n],
        }
    }

    fn footprint_at(&self, idx: usize) -> Footprint {
        self.uv_footprint.get(idx).copied().unwrap_or(LEVEL_ZERO)
    }

    fn rasterize_triangle(&mut self, p: &[ProjVert; 3], attr: &TriAttr<'_>) {
        let area = (p[1].sx - p[0].sx) * (p[2].sy - p[0].sy)
            - (p[1].sy - p[0].sy) * (p[2].sx - p[0].sx);
        if !area.is_finite() || area.abs() < 1e-10 {
            return;
        }
        let inv_area = 1.0 / area;
        // Differentiate the perspective-correct quotient, not UVs across different triangles.
        let grad = (attr.has_uv && attr.needs_uv_footprint).then(|| {
            let dx = [p[1].sy - p[2].sy, p[2].sy - p[0].sy, p[0].sy - p[1].sy];
            let dy = [p[2].sx - p[1].sx, p[0].sx - p[2].sx, p[1].sx - p[0].sx];
            [dx, dy].map(|g| {
                let d = |f: fn(&ProjVert) -> f32| {
                    (g[0] * f(&p[0]) + g[1] * f(&p[1]) + g[2] * f(&p[2])) * inv_area
                };
                [d(|v| v.uv_over_w[0]), d(|v| v.uv_over_w[1]), d(|v| v.inv_w)]
            })
        });

        let max_x = (self.w - 1) as isize;
        let max_y = (self.h - 1) as isize;
        let min_px = (p[0].sx.min(p[1].sx).min(p[2].sx).floor() as isize).clamp(0, max_x);
        let max_px = (p[0].sx.max(p[1].sx).max(p[2].sx).floor() as isize).clamp(0, max_x);
        let min_py = (p[0].sy.min(p[1].sy).min(p[2].sy).floor() as isize).clamp(0, max_y);
        let max_py = (p[0].sy.max(p[1].sy).max(p[2].sy).floor() as isize).clamp(0, max_y);

        for py in min_py..=max_py {
            let cy = py as f32 + 0.5;
            let row = py as usize * self.w;
            for px in min_px..=max_px {
                let cx = px as f32 + 0.5;
                let b0 =
                    ((p[2].sx - p[1].sx) * (cy - p[1].sy) - (p[2].sy - p[1].sy) * (cx - p[1].sx))
                        * inv_area;
                let b1 =
                    ((p[0].sx - p[2].sx) * (cy - p[2].sy) - (p[0].sy - p[2].sy) * (cx - p[2].sx))
                        * inv_area;
                let b2 = 1.0 - b0 - b1;
                if b0 >= 0.0 && b1 >= 0.0 && b2 >= 0.0 {
                    let z = b0 * p[0].z_ndc + b1 * p[1].z_ndc + b2 * p[2].z_ndc;
                    let idx = row + px as usize;
                    if z >= 0.0 && z < self.depth[idx] {
                        let inv_w = b0 * p[0].inv_w + b1 * p[1].inv_w + b2 * p[2].inv_w;
                        if inv_w > 1e-12 {
                            let w = 1.0 / inv_w;
                            let uv = if attr.has_uv {
                                [
                                    (b0 * p[0].uv_over_w[0]
                                        + b1 * p[1].uv_over_w[0]
                                        + b2 * p[2].uv_over_w[0])
                                        * w,
                                    (b0 * p[0].uv_over_w[1]
                                        + b1 * p[1].uv_over_w[1]
                                        + b2 * p[2].uv_over_w[1])
                                        * w,
                                ]
                            } else {
                                [0.0, 0.0]
                            };
                            let footprint = grad.map_or(LEVEL_ZERO, |g| {
                                g.map(|[du, dv, diw]| [(du - uv[0] * diw) * w, (dv - uv[1] * diw) * w])
                            });
                            if let Some(cutoff) = attr.mat.alpha_cutoff {
                                let mut base_alpha = attr.mat.base_color[3];
                                if attr.has_uv {
                                    if let Some(tex) = attr.base_tex {
                                        base_alpha *= tex.sample(uv, footprint).1;
                                    }
                                }
                                if base_alpha < cutoff {
                                    continue;
                                }
                            }
                            if let Some(slot) = self.uv_footprint.get_mut(idx) {
                                *slot = footprint;
                            }
                            self.depth[idx] = z;
                            self.object_id[idx] = attr.object_id;
                            self.material_id[idx] = attr.material_id;
                            self.world_pos[idx] = [
                                (b0 * p[0].pos_over_w[0]
                                    + b1 * p[1].pos_over_w[0]
                                    + b2 * p[2].pos_over_w[0])
                                    * w,
                                (b0 * p[0].pos_over_w[1]
                                    + b1 * p[1].pos_over_w[1]
                                    + b2 * p[2].pos_over_w[1])
                                    * w,
                                (b0 * p[0].pos_over_w[2]
                                    + b1 * p[1].pos_over_w[2]
                                    + b2 * p[2].pos_over_w[2])
                                    * w,
                            ];
                            if let Some(ng) = self.leaf_face_norm.get_mut(idx) {
                                *ng=attr.leaf_face_norm;
                            }
                            self.world_norm[idx] = normalize([
                                (b0 * p[0].norm_over_w[0]
                                    + b1 * p[1].norm_over_w[0]
                                    + b2 * p[2].norm_over_w[0])
                                    * w,
                                (b0 * p[0].norm_over_w[1]
                                    + b1 * p[1].norm_over_w[1]
                                    + b2 * p[2].norm_over_w[1])
                                    * w,
                                (b0 * p[0].norm_over_w[2]
                                    + b1 * p[1].norm_over_w[2]
                                    + b2 * p[2].norm_over_w[2])
                                    * w,
                            ]);
                            self.tangent[idx] = attr.tangent;
                            self.tangent_sign[idx] = attr.tangent_sign;
                            self.has_uv[idx] = attr.has_uv;
                            if attr.has_uv {
                                self.uv[idx] = uv;
                            }
                            self.color[idx] = if attr.has_color {
                                [
                                    (b0 * p[0].color_over_w[0]
                                        + b1 * p[1].color_over_w[0]
                                        + b2 * p[2].color_over_w[0])
                                        * w,
                                    (b0 * p[0].color_over_w[1]
                                        + b1 * p[1].color_over_w[1]
                                        + b2 * p[2].color_over_w[1])
                                        * w,
                                    (b0 * p[0].color_over_w[2]
                                        + b1 * p[1].color_over_w[2]
                                        + b2 * p[2].color_over_w[2])
                                        * w,
                                ]
                            } else {
                                [1.0, 1.0, 1.0]
                            };
                        }
                    }
                }
            }
        }
    }
}

const SUN_SHADOW_SIZE: usize = 8192;
const SPOT_SHADOW_SIZE: usize = 1024;
const POINT_SHADOW_SIZE: usize = 512;

enum LightShadow {
    None,
    Dir(ShadowMap),
    Persp(PerspShadowMap),
    Cube(CubeShadowMap),
}

impl LightShadow {
    fn visibility(&self, p: [f32; 3], n: [f32; 3]) -> f32 {
        match self {
            Self::None => 1.0,
            Self::Dir(sm) => sm.visibility(p, n),
            Self::Persp(sm) => sm.visibility(p, n),
            Self::Cube(sm) => sm.visibility(p, n),
        }
    }
}

fn build_light_shadows(meshes: &[MeshIn], lights: &[LightIn],edge: Option<usize>) -> Vec<LightShadow> {
    if lights.is_empty() {
        return Vec::new();
    }

    let mut all_pos = Vec::new();
    let mut all_idx = Vec::new();
    for mesh in meshes {
        let base = all_pos.len() as u32;
        all_pos.extend_from_slice(mesh.positions);
        for tri in mesh.indices.chunks_exact(3) {
            let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if i0 < mesh.positions.len() && i1 < mesh.positions.len() && i2 < mesh.positions.len() {
                all_idx.push(base + tri[0]);
                all_idx.push(base + tri[1]);
                all_idx.push(base + tri[2]);
            }
        }
    }

    lights
        .iter()
        .map(|light| match light {
            LightIn::Sun { dir, .. } => {
                LightShadow::Dir(build_dir_shadow(&all_pos, &all_idx, *dir, edge.unwrap_or(SUN_SHADOW_SIZE)))
            }
            LightIn::Spot {
                pos,
                dir,
                outer_deg,
                ..
            } => {
                let fov = (2.0 * *outer_deg + 4.0).clamp(10.0, 170.0);
                LightShadow::Persp(build_persp_shadow(
                    &all_pos,
                    &all_idx,
                    *pos,
                    *dir,
                    fov,
                    edge.unwrap_or(SPOT_SHADOW_SIZE),
                ))
            }
            LightIn::Point { pos, .. } => LightShadow::Cube(build_cube_shadow(
                &all_pos,
                &all_idx,
                *pos,
                edge.map_or(POINT_SHADOW_SIZE,|n|n/2),
            )),
        })
        .collect()
}

fn default_material() -> MatIn {
    MatIn {
        base_color: [0.8, 0.8, 0.8, 1.0],
        base_color_tex: None,
        metallic: 0.0,
        roughness: 0.5,
        emissive: [0.0, 0.0, 0.0],
        emissive_tex: None,
        normal_tex: None,
        normal_scale: 1.0,
        orm_tex: None,
        clearcoat: 0.0,
        clearcoat_roughness: 0.0,
        sheen_color: [0.0, 0.0, 0.0],
        sheen_roughness: 0.5,
        alpha_cutoff: None,
        surface_mods: Vec::new(),
    }
}

fn local_light_dir_rad(
    pos: [f32; 3],
    lpos: [f32; 3],
    color: [f32; 3],
    intensity: f32,
    cone_factor: f32,
) -> ([f32; 3], [f32; 3]) {
    let delta = sub(lpos, pos);
    let dist2 = dot(delta, delta).max(1e-6);
    let l = normalize(delta);
    let atten = (intensity.max(0.0) / dist2) * cone_factor;
    let rad = [
        color[0].max(0.0) * atten,
        color[1].max(0.0) * atten,
        color[2].max(0.0) * atten,
    ];
    (l, rad)
}

fn light_dir_rad(light: &LightIn, pos: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    match light {
        LightIn::Sun {
            dir,
            color,
            intensity,
        } => {
            let l = normalize(*dir);
            let s = intensity.max(0.0);
            (
                l,
                [
                    color[0].max(0.0) * s,
                    color[1].max(0.0) * s,
                    color[2].max(0.0) * s,
                ],
            )
        }
        LightIn::Point {
            pos: lpos,
            color,
            intensity,
        } => local_light_dir_rad(pos, *lpos, *color, *intensity, 1.0),
        LightIn::Spot {
            pos: lpos,
            dir,
            color,
            intensity,
            inner_deg,
            outer_deg,
        } => {
            let inner = if *inner_deg >= *outer_deg {
                *outer_deg * 0.9
            } else {
                *inner_deg
            };
            let cos_outer = outer_deg.to_radians().cos();
            let cos_inner = inner.to_radians().cos();
            let cos_angle = dot(normalize(sub(pos, *lpos)), normalize(*dir));
            let denom = (cos_inner - cos_outer).max(1e-6);
            let t = ((cos_angle - cos_outer) / denom).clamp(0.0, 1.0);
            let factor = t * t * (3.0 - 2.0 * t);
            local_light_dir_rad(pos, *lpos, *color, *intensity, factor)
        }
    }
}

/// Frame-local direct-light invariants. This does not retain a shadow map,
/// change its projection, or bypass any material or optical contribution.
#[derive(Clone, Copy)]
enum PreparedLight {
    // Rust min/max permits either signed zero on a tie. Preserve the old
    // implementation for authored -0 radiance instead of silently changing it.
    Legacy(LightIn),
    Sun { l: [f32;3], rad: [f32;3] },
    Point { pos:[f32;3], color:[f32;3], intensity:f32 },
    Spot { pos:[f32;3], dir:[f32;3], outer:f32, denom:f32,
           color:[f32;3], intensity:f32 },
}
impl PreparedLight {
    fn new(light:&LightIn) -> Self {
        let (rgb, energy) = match *light {
            LightIn::Sun {color,intensity,..} | LightIn::Point {color,intensity,..}
            | LightIn::Spot {color,intensity,..} => (color,intensity),
        };
        if rgb.into_iter().chain([energy]).any(|x| x.to_bits() == (-0.0f32).to_bits() || !x.is_finite()) {
            return Self::Legacy(*light);
        }
        match *light {
            LightIn::Sun{dir,color,intensity} => Self::Sun {
                l:normalize(dir), rad:color.map(|v|v.max(0.0)*intensity.max(0.0))
            },
            LightIn::Point{pos,color,intensity} => Self::Point {
                pos,color:color.map(|v|v.max(0.0)),intensity:intensity.max(0.0)
            },
            LightIn::Spot{pos,dir,color,intensity,inner_deg,outer_deg} => {
                let inner=if inner_deg>=outer_deg {outer_deg*0.9}else{inner_deg};
                let outer=outer_deg.to_radians().cos();
                Self::Spot { pos,dir:normalize(dir),outer,
                    denom:(inner.to_radians().cos()-outer).max(1e-6),
                    color:color.map(|v|v.max(0.0)),intensity:intensity.max(0.0) }
            }
        }
    }
    #[inline]
    fn sample(&self,p:[f32;3])->([f32;3],[f32;3]){
        let (lp,col,e,cone)=match *self {
            Self::Legacy(light)=>return light_dir_rad(&light,p),
            Self::Sun{l,rad}=>return(l,rad),
            Self::Point{pos,color,intensity}=>(pos,color,intensity,1.0),
            Self::Spot{pos,dir,outer,denom,color,intensity}=>{
                let angle=dot(normalize(sub(p,pos)),dir);
                let t=((angle-outer)/denom).clamp(0.0,1.0);
                (pos,color,intensity,t*t*(3.0-2.0*t))
            }
        };
        let delta=sub(lp,p);
        let d2=dot(delta,delta).max(1e-6);
        let l=normalize(delta);
        let atten=(e/d2)*cone;
        (l,col.map(|v|v*atten))
    }
}

fn toon_step(x: f32, bands: u32, softness: f32) -> f32 {
    let b = bands.clamp(2, 8);
    (1..b)
        .map(|k| {
            let edge = k as f32 / b as f32;
            crate::proc_surface::smoothstep(edge - softness, edge + softness, x)
        })
        .sum::<f32>()
        / (b - 1) as f32
}

#[allow(clippy::too_many_arguments)]
fn shade_toon(
    t: ToonOpts,
    base_rgb: [f32; 3],
    base_alpha: f32,
    metallic: f32,
    roughness: f32,
    occlusion: f32,
    n: [f32; 3],
    emissive: [f32; 3],
    a: f32,
    pos: [f32; 3],
    v: [f32; 3],
    lights: &[PreparedLight],
    shadows: &[LightShadow],
    cam: &CameraIn,
    sky_sh: &Option<[[f32; 3]; 9]>,
    opts: &RenderOpts,
) -> ([f32; 3], f32, [f32; 3]) {
    let b = t.bands.clamp(2, 8);
    let s = t.softness.max(0.0);

    let diff_irr_up = sky_sh
        .as_ref()
        .map_or([0.03, 0.03, 0.03], |sh| eval_irradiance_sh9(sh, [0.0, 0.0, 1.0]));
    let amb = ibl_ambient(
        &Surface {
            base_color: base_rgb,
            metallic: 0.0,
            roughness: 1.0,
        },
        [0.0, 0.0, 1.0],
        [0.0, 0.0, 1.0],
        diff_irr_up,
        [0.0; 3],
        occlusion,
    );
    let mut acc = [
        amb[0] * t.shadow[0] * 2.0,
        amb[1] * t.shadow[1] * 2.0,
        amb[2] * t.shadow[2] * 2.0,
    ];

    let mut best_rim_luma = 0.0_f32;
    let mut best_rim_rad = [0.0_f32; 3];

    for (light_idx, light) in lights.iter().enumerate() {
        let (l, mut rad) = light.sample(pos);
        if rad[0] == 0.0 && rad[1] == 0.0 && rad[2] == 0.0 {
            continue;
        }
        let vis = shadows
            .get(light_idx)
            .map_or(1.0, |sm| sm.visibility(pos, n));
        rad[0] *= vis;
        rad[1] *= vis;
        rad[2] *= vis;
        if rad[0] == 0.0 && rad[1] == 0.0 && rad[2] == 0.0 {
            continue;
        }

        let ndl = dot(n, l).max(0.0);
        let diff_band = toon_step(ndl, b, s);
        let diff_scale = (1.0 - metallic) * std::f32::consts::FRAC_1_PI * diff_band;
        for i in 0..3 {
            acc[i] += base_rgb[i] * diff_scale * rad[i];
        }

        if t.spec < 1.0 {
            let h_raw = add(l, v);
            let h_len_sq = dot(h_raw, h_raw);
            if h_len_sq > 1e-12 {
                let h = scale(h_raw, h_len_sq.sqrt().recip());
                let ndh = dot(n, h).max(0.0);
                let r = roughness.clamp(0.04, 1.0);
                let shin = (2.0 / (r * r * r * r) - 2.0).clamp(1.0, 256.0);
                let spec_band = crate::proc_surface::smoothstep(t.spec - s, t.spec + s, ndh.powf(shin));
                for i in 0..3 {
                    let f0 = 0.04 + (base_rgb[i] - 0.04) * metallic;
                    acc[i] += f0 * 2.0 * spec_band * rad[i];
                }
            }
        }

        let luma = 0.2126 * rad[0] + 0.7152 * rad[1] + 0.0722 * rad[2];
        if luma > best_rim_luma {
            best_rim_luma = luma;
            best_rim_rad = rad;
        }
    }

    if t.rim > 0.0 && best_rim_luma > 0.0 {
        let rim_v = 1.0 - dot(n, v).clamp(0.0, 1.0);
        let rim_band = crate::proc_surface::smoothstep(1.0 - t.rim - s, 1.0 - t.rim + s, rim_v);
        for i in 0..3 {
            acc[i] += rim_band * t.rim * 0.5 * best_rim_rad[i];
        }
    }

    let ao_direct = 0.4 + 0.6 * a;
    acc[0] *= ao_direct;
    acc[1] *= ao_direct;
    acc[2] *= ao_direct;

    acc[0] += emissive[0];
    acc[1] += emissive[1];
    acc[2] += emissive[2];

    if let Some(ref fog) = opts.fog {
        if fog.density > 0.0 {
            acc = apply_height_fog(acc, cam.eye, pos, fog);
        }
    }

    (acc, base_alpha.clamp(0.0, 1.0), base_rgb)
}

struct RasterSurface {
    base_rgb: [f32; 3],
    base_alpha: f32,
    metallic: f32,
    roughness: f32,
    authored_occlusion: f32,
    normal: [f32; 3],
    emissive: [f32; 3],
}

fn eval_raster_surface(
    gbuf: &GBuffer,
    idx: usize,
    mat: &MatIn,
    maps: &PreparedMaterial<'_>,
    view_from: [f32; 3],
) -> RasterSurface {
    let vcolor = gbuf.color[idx];
    let mut out = RasterSurface {
        base_rgb: std::array::from_fn(|i| mat.base_color[i].max(0.0) * vcolor[i].max(0.0)),
        base_alpha: mat.base_color[3],
        metallic: mat.metallic,
        roughness: mat.roughness,
        authored_occlusion: 1.0,
        normal: gbuf.world_norm[idx],
        emissive: mat.emissive.map(|c| c.max(0.0)),
    };
    if gbuf.has_uv[idx] {
        let uv = gbuf.uv[idx];
        let footprint = gbuf.footprint_at(idx);
        if let Some(tex) = &maps.base_color {
            let (rgb, a) = tex.sample(uv, footprint);
            for (c, tex_c) in out.base_rgb.iter_mut().zip(rgb) {
                *c *= tex_c;
            }
            out.base_alpha *= a;
        }
        let packed = maps.orm.as_ref().map(|tex| {
            let orm = orm_from_texel(tex.sample(uv, footprint).0, mat.roughness, mat.metallic);
            out.metallic = orm.metallic;
            out.roughness = orm.roughness;
            orm.occlusion
        });
        out.authored_occlusion = maps.authored_occlusion(uv, footprint, packed);
        if let Some(tex) = &maps.normal {
            out.normal = perturb_normal(
                out.normal,
                gbuf.tangent[idx],
                gbuf.tangent_sign[idx],
                tex.sample(uv, footprint).0,
                mat.normal_scale,
            );
        }
        if let Some(tex) = &maps.emissive {
            let rgb = tex.sample(uv, footprint).0;
            for (c, tex_c) in out.emissive.iter_mut().zip(rgb) {
                *c *= tex_c;
            }
        }
    }
    if !mat.surface_mods.is_empty() {
        let world_pos = gbuf.world_pos[idx];
        let v_dir = normalize(sub(view_from, world_pos));
        let mut eval_out = crate::proc_surface::SurfaceEvalOut {
            base_rgb: out.base_rgb,
            roughness: out.roughness,
            metallic: out.metallic,
            normal: out.normal,
            emissive: out.emissive,
        };
        crate::proc_surface::apply_surface_mods_with_view(
            &mat.surface_mods,
            &crate::proc_surface::SurfaceEvalIn {
                world_pos,
                object_pos: world_pos,
                normal: out.normal,
            },
            v_dir,
            &mut eval_out,
        );
        out.base_rgb = eval_out.base_rgb;
        out.roughness = eval_out.roughness;
        out.metallic = eval_out.metallic;
        out.normal = normalize(eval_out.normal);
        out.emissive = eval_out.emissive;
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn shade_pixel(
    sx: usize,
    sy: usize,
    sw: usize,
    sh: usize,
    gbuf: &GBuffer,
    mats: &[MatIn],
    prepared: &[PreparedMaterial<'_>],
    lights: &[LightIn],
    direct_lights: &[PreparedLight],
    shadows: &[LightShadow],
    cam: &CameraIn,
    basis: &CamBasis,
    sky_sh: &Option<[[f32; 3]; 9]>,
    ao_vis: Option<&[f32]>,
    opts: &RenderOpts,
    fallback_mat: &MatIn,
    optical_light: Option<&optics_light::LightPass>,
    optical_indirect: Option<&optics_indirect::IndirectPass>,
) -> ([f32; 3], f32, [f32; 3]) {
    let idx = sy * sw + sx;
    if gbuf.object_id[idx] == 0 {
        if opts.film_transparent {
            return ([0.0, 0.0, 0.0], 0.0, [0.0, 0.0, 0.0]);
        } else if let Some(ref sky) = opts.sky {
            let ray = basis.ray_dir((sx as f32 + 0.5) / sw as f32, (sy as f32 + 0.5) / sh as f32);
            return (sky_radiance(sky, ray), 1.0, [0.0, 0.0, 0.0]);
        } else {
            return ([0.05, 0.05, 0.05], 1.0, [0.0, 0.0, 0.0]);
        }
    }

    let material_id = gbuf.material_id[idx];
    let mat = mats.get(material_id).unwrap_or(fallback_mat);
    let no_maps = PreparedMaterial::default();
    let maps = prepared.get(material_id).unwrap_or(&no_maps);
    let a = ao_vis.map_or(1.0, |v| v[idx]);

    let (base_rgb, base_alpha, metallic, roughness, occlusion, n, clearcoat, sheen_color, emissive) =
        if opts.clay_override {
            (
                [0.8, 0.8, 0.8],
                1.0,
                0.0,
                0.55,
                a,
                gbuf.world_norm[idx],
                0.0,
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
            )
        } else {
            let surface = eval_raster_surface(gbuf, idx, mat, maps, cam.eye);
            (
                surface.base_rgb,
                surface.base_alpha,
                surface.metallic,
                surface.roughness,
                surface.authored_occlusion * a,
                surface.normal,
                mat.clearcoat,
                mat.sheen_color,
                surface.emissive,
            )
        };

    let surf = Surface {
        base_color: base_rgb,
        metallic,
        roughness,
    };
    let pos = gbuf.world_pos[idx];
    let v = normalize(sub(cam.eye, pos));
    if let Some(t) = opts.toon {
        return shade_toon(
            t,
            base_rgb,
            base_alpha,
            metallic,
            roughness,
            occlusion,
            n,
            emissive,
            a,
            pos,
            v,
            direct_lights,
            shadows,
            cam,
            sky_sh,
            opts,
        );
    }

    let leaf=if opts.clay_override {None} else {botanical_light::LeafLight::for_material(mat)};
    let (leaf_ng,n,leaf_t)=if let Some(leaf)=leaf {
        let geom=gbuf.leaf_face_norm.get(idx).copied().unwrap_or(gbuf.world_norm[idx]);
        let (ng,n)=botanical_light::facing(geom,n,v);
        (ng,n,leaf.at(gbuf.has_uv[idx].then_some(gbuf.uv[idx]),gbuf.footprint_at(idx)))
    }else{(n,n,[0.0;3])};
    let direct = PreparedDirect::new(&surf, n, v);
    let mut acc = if let Some(ref sh) = sky_sh {
        let diff_irr = eval_irradiance_sh9(sh, n);
        let refl = reflect(scale(v, -1.0), n);
        let spec_irr = eval_irradiance_sh9(sh, refl);
        direct.ambient(surf.roughness, diff_irr, spec_irr, occlusion)
    } else {
        direct.ambient(
            surf.roughness,
            [0.03, 0.03, 0.03],
            [0.03, 0.03, 0.03],
            occlusion,
        )
    };

    let has_coat = clearcoat > 0.0;
    let has_sheen = sheen_color[0] > 0.0 || sheen_color[1] > 0.0 || sheen_color[2] > 0.0;
    let mut coat_acc = [0.0_f32; 3];
    let mut sheen_acc = [0.0_f32; 3];

    for (light_idx, light) in direct_lights.iter().enumerate() {
        let (l, mut rad) = light.sample(pos);
        if rad[0] == 0.0 && rad[1] == 0.0 && rad[2] == 0.0 {
            continue;
        }
        // A real leaf's opposite side is illuminated through the same
        // visibility query. Bias on the actual light-facing side, never skip
        // the entire plant or material; every other blade/branch still casts.
        let light_side_n=if leaf.is_some() {
            if dot(leaf_ng,l)>=0.0 {leaf_ng}else{scale(leaf_ng,-1.0)}
        }else{n};
        // The opaque base BRDF returns exactly zero for the rejected light
        // hemisphere. Skip the local visibility lookup only when no
        // leaf transmission, clearcoat or sheen can receive that light.
        // Optical rim/scatter and indirect passes remain independent below.
        let (unit_l, n_dot_l) = direct.light(l);
        if leaf.is_none() && !has_coat && !has_sheen && n_dot_l <= 0.0
        {
            for c in &mut acc { *c += 0.0; }
            continue;
        }
        // The soft-sun cap is a replacement for the stock map lookup, not a
        // blend. Compute the unchanged fallback only when actually needed;
        // maps themselves remain present for fog/rim/other optical passes.
        let legacy_visibility = || shadows
            .get(light_idx)
            .map_or(1.0, |sm| sm.visibility(pos, light_side_n));
        let vis = if opts.shadows {
            match optical_light {
                Some(p) => p.visibility(light_idx, pos, light_side_n, legacy_visibility),
                None => legacy_visibility(),
            }
        } else { legacy_visibility() };
        rad[0] *= vis;
        rad[1] *= vis;
        rad[2] *= vis;
        let d = if leaf.is_some() {
            botanical_light::direct(&surf,leaf_ng,n,v,l,rad,leaf_t)
        }else{direct.eval(unit_l, n_dot_l, rad)};
        acc[0] += d[0];
        acc[1] += d[1];
        acc[2] += d[2];
        if has_coat && (leaf.is_none() || dot(leaf_ng,l)>0.0) {
            let cc = clearcoat_specular(n, v, l, clearcoat, mat.clearcoat_roughness);
            coat_acc[0] += cc * rad[0];
            coat_acc[1] += cc * rad[1];
            coat_acc[2] += cc * rad[2];
        }
        if has_sheen && (leaf.is_none() || dot(leaf_ng,l)>0.0) {
            let sh_brdf = sheen_charlie(n, v, l, sheen_color, mat.sheen_roughness);
            sheen_acc[0] += sh_brdf[0] * rad[0];
            sheen_acc[1] += sh_brdf[1] * rad[1];
            sheen_acc[2] += sh_brdf[2] * rad[2];
        }
    }

    if has_coat {
        let atten = clearcoat_attenuation(dot(n, v), clearcoat);
        acc[0] *= atten;
        acc[1] *= atten;
        acc[2] *= atten;
        acc[0] += coat_acc[0];
        acc[1] += coat_acc[1];
        acc[2] += coat_acc[2];
    }
    if has_sheen {
        acc[0] += sheen_acc[0];
        acc[1] += sheen_acc[1];
        acc[2] += sheen_acc[2];
    }

    if let Some(pass)=optical_light {
        pass.add_surface(material_id,gbuf.object_id[idx],pos,n,v,lights,shadows,&mut acc);
    }
    if let Some(pass) = optical_indirect {
        pass.add(pos, if leaf.is_some(){leaf_ng}else{gbuf.world_norm[idx]}, n, base_rgb, metallic, &mut acc);
    }
    let ao_direct = 0.4 + 0.6 * a;
    acc[0] *= ao_direct;
    acc[1] *= ao_direct;
    acc[2] *= ao_direct;

    acc[0] += emissive[0];
    acc[1] += emissive[1];
    acc[2] += emissive[2];

    if let Some(ref fog) = opts.fog {
        if fog.density > 0.0 {
            acc = apply_height_fog(acc, cam.eye, pos, fog);
        }
    }

    (acc, base_alpha.clamp(0.0, 1.0), base_rgb)
}

/// Renders `meshes` with PBR shading, optional sun shadows, sky IBL, bloom, and tonemapping.
///
/// No culling. Normals are used as given; a triangle seen from behind is shaded with its
/// interpolated normal, so closed meshes must have outward normals.
pub fn render(
    meshes: &[MeshIn],
    mats: &[MatIn],
    lights: &[LightIn],
    cam: &CameraIn,
    opts: &RenderOpts,
) -> Frame {
    render_with_material_occlusion(meshes, mats, &[], lights, cam, opts)
}

/// Like [`render`], with optional glTF-style occlusion settings indexed by material.
/// Missing entries use packed ORM occlusion at full strength. Occlusion only affects ambient light.
pub fn render_with_material_occlusion(
    meshes: &[MeshIn],
    mats: &[MatIn],
    material_occlusion: &[Option<MaterialOcclusionIn>],
    lights: &[LightIn],
    cam: &CameraIn,
    opts: &RenderOpts,
) -> Frame {
    render_with_material_textures(
        meshes, mats, lights, cam, opts,
        MaterialTextureOptions { occlusion: material_occlusion, ..MaterialTextureOptions::default() },
    ).frame
}

/// Like [`render`], with explicit per-slot samplers and optional material data diagnostics.
pub fn render_with_material_textures(
    meshes: &[MeshIn],
    mats: &[MatIn],
    lights: &[LightIn],
    cam: &CameraIn,
    opts: &RenderOpts,
    tex_opts: MaterialTextureOptions<'_>,
) -> FrameWithMaterialData {
    render_material_pass(meshes, mats, lights, cam, opts, tex_opts, None, None, None, None,None)
}

/// Raster beauty pass with analytically sampled world-space effects. Volumes are
/// clipped against the same per-sample geometry as the PBR beauty. No PNG/depth
/// re-decode, second scene pass or 2D overlay is involved.
pub fn render_with_material_textures_and_vfx(
    meshes: &[MeshIn], mats: &[MatIn], lights: &[LightIn], cam: &CameraIn,
    opts: &RenderOpts, tex_opts: MaterialTextureOptions<'_>, fx: &[vfx::VfxPrimitive],
) -> Result<FrameWithMaterialData, String> {
    if fx.is_empty() {
        return Ok(render_with_material_textures(meshes, mats, lights, cam, opts, tex_opts));
    }
    let plan = vfx::Pass::prepare(cam, opts, fx)?;
    Ok(render_material_pass(meshes, mats, lights, cam, opts, tex_opts, Some(&plan), None, None, None,None))
}

/// Material-aware native raster optical passes in scene-linear light. Existing callers
/// go through the original no-optics path; no ray trees or fog buffers allocated then.
pub fn render_with_optics(
    meshes: &[MeshIn], mats: &[MatIn], lights: &[LightIn], cam: &CameraIn,
    opts: &RenderOpts, tex_opts: MaterialTextureOptions<'_>, fx: &[vfx::VfxPrimitive],
    optics: &optics::OpticsOptions,
) -> Result<FrameWithMaterialData, String> {
    if optics.shadow_edge.is_some_and(|n|!matches!(n,256|512|1024)) {
        return Err("E_QUALITY_SHADOW: edge must be 256, 512 or 1024".into());
    }
    if optics.is_empty() { return render_with_material_textures_and_vfx(meshes,mats,lights,cam,opts,tex_opts,fx); }
    let aa=usize::try_from(opts.aa).unwrap_or(0);
    if !matches!(aa,1|2|4) || opts.width==0 || opts.height==0 ||
        opts.width.checked_mul(opts.height).and_then(|a|a.checked_mul(aa*aa)).is_none_or(|n|n>4_194_304) {
        return Err("E_OPTICS_CAPACITY: at most 4,194,304 supersamples, AA 1, 2 or 4".into());
    }
    if opts.clay_override || opts.toon.is_some() { return Err("E_OPTICS_MODE: optics requires native raster PBR beauty".into()); }
    if optics.light.as_ref().is_some_and(|l|l.sun_radius_deg>0.) && !opts.shadows{
        return Err("E_OPTICS_MODE: a soft sun requires shadows".into());
    }
    if opts.film_transparent && optics.emissive_bloom.is_some_and(|v|v.0>0.) {
        return Err("E_OPTICS_MODE: selective bloom on transparent film needs a separate glow matte; render on opaque film".into());
    }
    if optics.fog.as_ref().is_some_and(|v|v.density>0.) && !fx.is_empty() {
        return Err("E_OPTICS_MODE: intersecting local-fog and VFX volumes do not share a volume integrator".into());
    }
    if let Some(dof)=&optics.dof {
        dof.validate().map_err(str::to_owned)?;
        dof.validate_budget(opts.width,opts.height).map_err(str::to_owned)?;
        // A solid Z-buffer cannot locate simultaneous volumetric layers.
        if dof.active() && (!fx.is_empty() || optics.fog.as_ref().is_some_and(|f|f.density>0.)) {
            return Err("E_OPTICS_MODE: depth-of-field with local fog/VFX needs a shared aperture volume integrator".into());
        }
    }
    let sub_count=opts.width*opts.height*aa*aa;
    if optics.shadow_edge.is_some() {
        if let Some(w)=&optics.water {
            w.check_quality_work(sub_count,mats,lights)?;
        }
    }
    if let Some(indirect)=&optics.indirect {
        indirect.check_work(sub_count,lights.len())?;
        if indirect.strength>0.0 && !opts.shadows {
            return Err("E_OPTICS_MODE: indirect bounce requires shadows for real geometric visibility".into());
        }
    }
    if let Some(l)=&optics.light {
        if l.scatter.is_some_and(|x|x.strength>0.0 && mats.get(x.material_id)
            .is_some_and(|m|botanical_light::LeafLight::for_material(m).is_some())) {
            return Err("E_OPTICS_MODE: botanical leaf direct transmission and generic scatter cannot target the same material".into());
        }
        let nsun=lights.iter().filter(|x|matches!(x,LightIn::Sun{..})).count();
        let disk=if l.sun_radius_deg>0.0 {nsun.saturating_mul(l.sun_samples as usize)}else{0};
        let directional=if disk>0 {disk}else{nsun};
        let local=lights.len().saturating_sub(nsun);
        let mut work=disk;
        if l.scatter.is_some_and(|s|s.strength>0.0) {
            // Worst case: all samples on the tagged surface; three segment queries
            // per transmission-light sample, plus receiver shell probes.
            work=work.saturating_add(4).saturating_add(3usize.saturating_mul(directional.saturating_add(local)));
        }
        if l.rim.is_some_and(|s|s.strength>0.0) {work=work.saturating_add(disk);}
        if sub_count.saturating_mul(work)>192_000_000 {
            return Err("E_OPTICS_CAPACITY: surface-light query budget exceeded; lower AA, lights, size or samples".into());
        }
    }
    if let Some(f)=&optics.fog {
        if f.density>0. && (lights.len()>32 || sub_count.saturating_mul(f.steps as usize).saturating_mul(lights.len().max(1))>192_000_000) {
            return Err("E_OPTICS_CAPACITY: local volume supports <=32 lights and <=192M primary samples x lights x steps; lower AA, steps or size".into());
        }
        if !(1..=128).contains(&f.steps) || !f.density.is_finite() || !(0.0..=128.0).contains(&f.density)
            || !(-0.95..=0.95).contains(&f.g) || !(0..3).all(|i|f.min[i].is_finite()&&f.max[i].is_finite()&&f.max[i]>f.min[i]&&(0.0..=1.0).contains(&f.albedo[i])) {
            return Err("E_OPTICS_FOG: invalid finite fog volume, density, albedo, phase or sample count".into());
        }
    }
    if let Some((s,t))=optics.emissive_bloom { if !(0.0..=8.0).contains(&s)||!(0.0..=10000.0).contains(&t) {
        return Err("E_OPTICS_BLOOM: invalid emission gain/threshold".into());
    } }
    let indirect=optics.indirect.as_ref().filter(|l|l.strength>0.0)
        .map(|l|optics_indirect::IndirectPass::prepare(l,meshes,mats,lights,tex_opts)).transpose()?;
    let light=optics.light.as_ref().map(|l|optics_light::LightPass::prepare(l,meshes,lights)).transpose()?;
    let water=optics.water.as_ref().map(|w|optics_water::WaterPass::prepare(w,meshes,mats,lights)).transpose()?;
    let effect=if fx.is_empty(){None}else{Some(vfx::Pass::prepare(cam,opts,fx)?)};
    Ok(render_material_pass(meshes,mats,lights,cam,opts,tex_opts,effect.as_ref(),Some(optics),light.as_ref(),water.as_ref(),indirect.as_ref()))
}
fn render_material_pass(
    meshes: &[MeshIn], mats: &[MatIn], lights: &[LightIn], cam: &CameraIn,
    opts: &RenderOpts, tex_opts: MaterialTextureOptions<'_>, vfx: Option<&vfx::Pass<'_>>,
    optics: Option<&optics::OpticsOptions>, optical_light: Option<&optics_light::LightPass>,
    optical_water: Option<&optics_water::WaterPass<'_>>,
    optical_indirect: Option<&optics_indirect::IndirectPass>,
) -> FrameWithMaterialData {
    let width = opts.width;
    let height = opts.height;
    if width == 0 || height == 0 {
        return FrameWithMaterialData {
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
    }

    let prepared: Vec<_> = mats.iter().enumerate().map(|(id, mat)| {
        PreparedMaterial::new(
            mat.base_color_tex.as_ref(),
            mat.emissive_tex.as_ref(),
            mat.orm_tex.as_ref(),
            mat.normal_tex.as_ref(),
            id,
            tex_opts,
        )
    }).collect();
    let no_maps = PreparedMaterial::default();

    let aa = match opts.aa {
        2 => 2_usize,
        4 => 4_usize,
        _ => 1_usize,
    };
    let sw = width * aa;
    let sh = height * aa;

    let basis = CamBasis::from_camera(cam, width, height);
    let has_leaf=!opts.clay_override && opts.toon.is_none() && mats.iter()
        .any(|m|botanical_light::LeafLight::for_material(m).is_some());
    let mut gbuf = GBuffer::new(sw, sh, has_leaf || prepared.iter().any(PreparedMaterial::uses_footprint));
    if has_leaf {gbuf.leaf_face_norm.resize(sw*sh,[0.0;3]);}
    let fallback_mat = default_material();

    for (mesh_idx, mesh) in meshes.iter().enumerate() {
        let object_id = (mesh_idx + 1) as u32;
        let vert_len = mesh.positions.len().min(mesh.normals.len());
        if vert_len == 0 {
            continue;
        }
        let mat = mats.get(mesh.material).unwrap_or(&fallback_mat);
        let maps = prepared.get(mesh.material).unwrap_or(&no_maps);
        let base_tex = maps.base_color.as_ref();
        let is_leaf=has_leaf && botanical_light::LeafLight::for_material(mat).is_some();
        let needs_uv_footprint = is_leaf || maps.uses_footprint();
        let has_color = mesh
            .colors
            .is_some_and(|colors| colors.len() == mesh.positions.len());
        for tri in mesh.indices.chunks_exact(3) {
            let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if i0 >= vert_len || i1 >= vert_len || i2 >= vert_len {
                continue;
            }
            let has_uv = mesh
                .uvs
                .is_some_and(|uvs| i0 < uvs.len() && i1 < uvs.len() && i2 < uvs.len());
            let (uv0, uv1, uv2) = match mesh.uvs {
                Some(uvs) if has_uv => (uvs[i0], uvs[i1], uvs[i2]),
                _ => ([0.0, 0.0], [0.0, 0.0], [0.0, 0.0]),
            };
            let (tangent, tangent_sign) = if has_uv {
                tangent_from_uv(
                    mesh.positions[i0],
                    mesh.positions[i1],
                    mesh.positions[i2],
                    uv0,
                    uv1,
                    uv2,
                )
            } else {
                ([1.0, 0.0, 0.0], 1.0)
            };
            let (c0, c1, c2) = match mesh.colors {
                Some(colors) if has_color => (colors[i0], colors[i1], colors[i2]),
                _ => ([1.0, 1.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, 1.0]),
            };
            let raw = [
                ClipVert {
                    world_pos: mesh.positions[i0],
                    world_norm: normalize(mesh.normals[i0]),
                    cam_pos: basis.to_cam_space(mesh.positions[i0]),
                    uv: uv0,
                    color: c0,
                },
                ClipVert {
                    world_pos: mesh.positions[i1],
                    world_norm: normalize(mesh.normals[i1]),
                    cam_pos: basis.to_cam_space(mesh.positions[i1]),
                    uv: uv1,
                    color: c1,
                },
                ClipVert {
                    world_pos: mesh.positions[i2],
                    world_norm: normalize(mesh.normals[i2]),
                    cam_pos: basis.to_cam_space(mesh.positions[i2]),
                    uv: uv2,
                    color: c2,
                },
            ];
            let (clipped, count) = clip_near_plane(raw, basis.near);
            if count < 3 {
                continue;
            }
            let attr = TriAttr {
                leaf_face_norm: if is_leaf {
                    normalize(cross(sub(mesh.positions[i1],mesh.positions[i0]),
                                    sub(mesh.positions[i2],mesh.positions[i0])))
                }else{[0.0;3]},
                object_id,
                material_id: mesh.material,
                mat,
                base_tex,
                needs_uv_footprint,
                has_uv,
                has_color,
                tangent,
                tangent_sign,
            };
            let p0 = project_vert(clipped[0], &basis, sw, sh);
            let p1 = project_vert(clipped[1], &basis, sw, sh);
            let p2 = project_vert(clipped[2], &basis, sw, sh);
            gbuf.rasterize_triangle(&[p0, p1, p2], &attr);
            if count == 4 {
                let p0b = project_vert(clipped[0], &basis, sw, sh);
                let p2b = project_vert(clipped[2], &basis, sw, sh);
                let p3b = project_vert(clipped[3], &basis, sw, sh);
                gbuf.rasterize_triangle(&[p0b, p2b, p3b], &attr);
            }
        }
    }

    let ao_vis: Option<Vec<f32>> = (opts.ao.is_finite()
        && opts.ao > 0.0
        && opts.ao_radius.is_finite()
        && opts.ao_radius > 0.0)
        .then(|| {
            let covered: Vec<bool> = gbuf.object_id.iter().map(|&id| id != 0).collect();
            crate::ao::ssao(
                &gbuf.world_pos,
                &gbuf.world_norm,
                &covered,
                sw,
                sh,
                cam.eye,
                cam.fov_y_deg,
                opts.ao_radius,
                opts.ao.min(1.0),
                12,
            )
        });

    let sky_sh = opts.sky.as_ref().map(sky_sh9);
    let shadows = if opts.shadows {
        build_light_shadows(meshes, lights,optics.and_then(|o|o.shadow_edge))
    } else {
        (0..lights.len()).map(|_| LightShadow::None).collect()
    };

    let prepared_lights: Vec<_> = lights.iter().map(PreparedLight::new).collect();
    let direct_lights = prepared_lights.as_slice();
    let total_sub = sw * sh;
    let mut sub_rgb = vec![[0.0_f32; 3]; total_sub];
    let mut sub_alpha = vec![1.0_f32; total_sub];
    let mut sub_albedo = vec![[0.0_f32; 3]; total_sub];

    let n_threads = std::thread::available_parallelism().map_or(1, |n| n.get().clamp(1, 8));
    if n_threads > 1 && sh >= 32 {
        let band_rows = sh.div_ceil(n_threads);
        let band_len = band_rows * sw;
        let gbuf_ref = &gbuf;
        let shadows_ref = &shadows;
        let basis_ref = &basis;
        let sky_sh_ref = &sky_sh;
        let ao_vis_ref = ao_vis.as_deref();
        let fallback_ref = &fallback_mat;
        let prepared_ref = &prepared;
        std::thread::scope(|s| {
            for (band_idx, ((rgb_band, alpha_band), albedo_band)) in sub_rgb
                .chunks_mut(band_len)
                .zip(sub_alpha.chunks_mut(band_len))
                .zip(sub_albedo.chunks_mut(band_len))
                .enumerate()
            {
                let sy_start = band_idx * band_rows;
                let band_h = rgb_band.len() / sw;
                s.spawn(move || {
                    for local_y in 0..band_h {
                        let sy = sy_start + local_y;
                        let local_row = local_y * sw;
                        for sx in 0..sw {
                            let (rgb, alpha, albedo) = shade_pixel(
                                sx,
                                sy,
                                sw,
                                sh,
                                gbuf_ref,
                                mats,
                                prepared_ref,
                                lights,
                                direct_lights,
                                shadows_ref,
                                cam,
                                basis_ref,
                                sky_sh_ref,
                                ao_vis_ref,
                                opts,
                                fallback_ref,
                                optical_light,
                                optical_indirect,
                            );
                            rgb_band[local_row + sx] = rgb;
                            alpha_band[local_row + sx] = alpha;
                            albedo_band[local_row + sx] = albedo;
                        }
                    }
                });
            }
        });
    } else {
        for sy in 0..sh {
            let row = sy * sw;
            for sx in 0..sw {
                let (rgb, alpha, albedo) = shade_pixel(
                    sx,
                    sy,
                    sw,
                    sh,
                    &gbuf,
                    mats,
                    &prepared,
                    lights,
                    direct_lights,
                    &shadows,
                    cam,
                    &basis,
                    &sky_sh,
                    ao_vis.as_deref(),
                    opts,
                    &fallback_mat,
                    optical_light,
                    optical_indirect,
                );
                sub_rgb[row + sx] = rgb;
                sub_alpha[row + sx] = alpha;
                sub_albedo[row + sx] = albedo;
            }
        }
    }

    if let Some(w)=optical_water {w.apply(cam,&gbuf,&mut sub_rgb);}
    if let Some(f)=optics.and_then(|o|o.fog.as_ref()).filter(|f|f.density>0.) {
        optics_air::apply_fog_aa(f,cam,&basis,&gbuf,sw,sh,lights,&shadows,&mut sub_rgb,&mut sub_alpha,opts.film_transparent,aa);
    }
    if let Some(fx) = vfx {
        fx.apply(&basis, &gbuf, &mut sub_rgb, &mut sub_alpha, aa, opts.film_transparent);
    }

    if let Some((gain,threshold))=optics.and_then(|o|o.emissive_bloom).filter(|b|b.0>0.) {
        optics_air::apply_emissive_bloom_aa(gain,threshold,&gbuf,mats,&prepared,cam,sw,sh,&mut sub_rgb,aa,optics.and_then(|o|o.fog.as_ref()));
    }
    // Box downsample from supersampled buffer to output resolution.
    let out_len = width * height;
    let mut hdr_rgb = vec![[0.0_f32; 3]; out_len];
    let mut alpha_out = vec![1.0_f32; out_len];
    let mut depth_out = vec![1.0_f32; out_len];
    let mut obj_out = vec![0_u32; out_len];
    let mut normal_out = vec![[0.0_f32; 3]; out_len];
    let mut albedo_out = vec![[0.0_f32; 3]; out_len];
    let mut authored_occlusion = if tex_opts.authored_occlusion_aov {
        vec![1.0; out_len]
    } else {
        Vec::new()
    };
    let write_surface_data = |idx, normal: &mut [f32; 3], occ: Option<&mut f32>| {
        let id = gbuf.material_id[idx];
        let maps = prepared.get(id).unwrap_or(&no_maps);
        *normal = if tex_opts.shading_normal_aov && !opts.clay_override {
            let mat = mats.get(id).unwrap_or(&fallback_mat);
            eval_raster_surface(&gbuf, idx, mat, maps, cam.eye).normal
        } else {
            normalize(gbuf.world_norm[idx])
        };
        if let Some(occ) = occ {
            if !opts.clay_override && gbuf.has_uv[idx] {
                *occ = maps.authored_occlusion(gbuf.uv[idx], gbuf.footprint_at(idx), None);
            }
        }
    };
    let want_mist = opts.cinema.mist_depth.is_finite() && opts.cinema.mist_depth > 0.0;
    let mut mist_dist = if want_mist {
        vec![f32::INFINITY; out_len]
    } else {
        Vec::new()
    };

    let exposure = if opts.exposure.is_finite() {
        opts.exposure.max(0.0)
    } else {
        1.0
    };
    let inv_aa2 = 1.0 / (aa * aa) as f32;

    for y in 0..height {
        for x in 0..width {
            let out_idx = y * width + x;
            if aa == 1 {
                let c = sub_rgb[out_idx];
                hdr_rgb[out_idx] = c;
                alpha_out[out_idx] = sub_alpha[out_idx];
                depth_out[out_idx] = gbuf.depth[out_idx];
                obj_out[out_idx] = gbuf.object_id[out_idx];
                if gbuf.object_id[out_idx] != 0 {
                    write_surface_data(out_idx, &mut normal_out[out_idx], authored_occlusion.get_mut(out_idx));
                    albedo_out[out_idx] = sub_albedo[out_idx];
                }
                if want_mist && gbuf.object_id[out_idx] != 0 {
                    let d = sub(gbuf.world_pos[out_idx], cam.eye);
                    mist_dist[out_idx] = dot(d, d).sqrt();
                }
            } else {
                let mut sum_c = [0.0_f32; 3];
                let mut sum_a = 0.0_f32;
                let mut best_depth = 1.0_f32;
                let mut best_obj = 0_u32;
                let mut best_sidx = 0_usize;

                for oy in 0..aa {
                    let sy = y * aa + oy;
                    for ox in 0..aa {
                        let sx = x * aa + ox;
                        let sidx = sy * sw + sx;
                        let c = sub_rgb[sidx];
                        let a = sub_alpha[sidx];
                        sum_c[0] += c[0];
                        sum_c[1] += c[1];
                        sum_c[2] += c[2];
                        sum_a += a;
                        if gbuf.depth[sidx] < best_depth {
                            best_depth = gbuf.depth[sidx];
                            best_obj = gbuf.object_id[sidx];
                            best_sidx = sidx;
                        }
                    }
                }

                let avg_a = sum_a * inv_aa2;
                let mut avg_c = [
                    sum_c[0] * inv_aa2,
                    sum_c[1] * inv_aa2,
                    sum_c[2] * inv_aa2,
                ];
                if opts.film_transparent && avg_a > 1e-4 && avg_a < 1.0 {
                    let unpremul = 1.0 / avg_a;
                    avg_c[0] *= unpremul;
                    avg_c[1] *= unpremul;
                    avg_c[2] *= unpremul;
                }
                hdr_rgb[out_idx] = avg_c;
                alpha_out[out_idx] = avg_a;
                depth_out[out_idx] = best_depth;
                obj_out[out_idx] = best_obj;
                if best_obj != 0 {
                    write_surface_data(best_sidx, &mut normal_out[out_idx], authored_occlusion.get_mut(out_idx));
                    albedo_out[out_idx] = sub_albedo[best_sidx];
                }
                if want_mist && best_obj != 0 {
                    let d = sub(gbuf.world_pos[best_sidx], cam.eye);
                    mist_dist[out_idx] = dot(d, d).sqrt();
                }
            }
        }
    }

    if want_mist {
        crate::post::mist_haze(
            &mut hdr_rgb,
            &mist_dist,
            width,
            height,
            opts.cinema.mist_start,
            opts.cinema.mist_depth,
            opts.cinema.mist_color,
            opts.cinema.mist_quadratic,
        );
    }

    if let Some(ref ol) = opts.outline {
        crate::post::apply_outline(
            &mut hdr_rgb,
            &depth_out,
            &normal_out,
            &obj_out,
            &albedo_out,
            width,
            height,
            ol,
        );
    }

    if let Some(lens)=optics.and_then(|o|o.dof.as_ref()) {
        optics_lens::apply_dof(lens,&basis,width,height,&depth_out,&mut hdr_rgb,&mut alpha_out,opts.film_transparent);
    }
    for px in &mut hdr_rgb {
        px[0] *= exposure;
        px[1] *= exposure;
        px[2] *= exposure;
    }

    if opts.bloom.is_finite() && opts.bloom > 0.0 {
        bloom(&mut hdr_rgb, width, height, 1.0, opts.bloom);
        if opts.film_transparent {
            for i in 0..out_len {
                if alpha_out[i] == 0.0 {
                    hdr_rgb[i] = [0.0, 0.0, 0.0];
                }
            }
        }
    }

    if opts.cinema.glare_streaks.is_finite() && opts.cinema.glare_streaks > 0.0 {
        crate::post::glare_streaks(
            &mut hdr_rgb,
            width,
            height,
            opts.cinema.glare_threshold,
            opts.cinema.glare_streaks,
            opts.cinema.glare_length,
        );
    }

    if opts.vignette.is_finite() && opts.vignette > 0.0 {
        crate::post::vignette(&mut hdr_rgb, width, height, opts.vignette);
    }

    if opts.cinema.lift != [0.0; 3]
        || opts.cinema.gamma != [1.0; 3]
        || opts.cinema.gain != [1.0; 3]
        || (opts.cinema.saturation - 1.0).abs() > 1e-6
    {
        crate::post::color_grade(
            &mut hdr_rgb,
            opts.cinema.lift,
            opts.cinema.gamma,
            opts.cinema.gain,
            opts.cinema.saturation,
        );
    }

    if !opts.stylize.is_empty() {
        crate::post::apply_stylize_pre_tonemap(&mut hdr_rgb, width, height, &opts.stylize);
    }

    let mut disp: Vec<[f32; 3]> = hdr_rgb
        .iter()
        .map(|&c| linear3_to_srgb(opts.tonemap.apply(c)))
        .collect();

    if (opts.cinema.lens_distortion.is_finite() && opts.cinema.lens_distortion != 0.0)
        || (opts.cinema.dispersion.is_finite() && opts.cinema.dispersion != 0.0)
    {
        crate::post::lens_distortion(
            &mut disp,
            width,
            height,
            opts.cinema.lens_distortion,
            opts.cinema.dispersion,
            opts.cinema.lens_fit,
        );
    }

    if opts.grain.is_finite() && opts.grain > 0.0 {
        crate::post::film_grain(&mut disp, width, height, opts.grain, opts.grain_seed);
    }

    if !opts.stylize.is_empty() {
        crate::post::apply_stylize_post_tonemap(&mut disp, width, height, &opts.stylize);
    }

    let mut rgba = Vec::with_capacity(out_len * 4);
    for i in 0..out_len {
        let srgb = disp[i];
        if opts.dither {
            let x = i % width;
            let y = i / width;
            rgba.push(crate::post::dither_to_u8(srgb[0], x, y));
            rgba.push(crate::post::dither_to_u8(srgb[1], x, y));
            rgba.push(crate::post::dither_to_u8(srgb[2], x, y));
        } else {
            rgba.push((srgb[0].clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            rgba.push((srgb[1].clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            rgba.push((srgb[2].clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
        }
        rgba.push((alpha_out[i].clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
    }

    FrameWithMaterialData {
        frame: Frame {
            width,
            height,
            rgba,
            depth: depth_out,
            object_id: obj_out,
            normal: normal_out,
            albedo: albedo_out,
        },
        authored_occlusion,
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use crate::color::{luminance, srgb3_to_linear, Tonemap};
    use crate::sky::SkyParams;

    use super::{
        default_material, render, CameraIn, CinemaOpts, FogIn, Frame, LightIn, MatIn, MeshIn,
        RenderOpts, TexIn, ToonOpts,
    };

    struct OwnedMesh {
        positions: Vec<[f32; 3]>,
        normals: Vec<[f32; 3]>,
        indices: Vec<u32>,
    }

    impl OwnedMesh {
        fn as_in(&self, material: usize) -> MeshIn<'_> {
            MeshIn {
                positions: &self.positions,
                normals: &self.normals,
                uvs: None,
                colors: None,
                indices: &self.indices,
                material,
            }
        }
    }

    fn uv_sphere(radius: f32, stacks: usize, slices: usize) -> OwnedMesh {
        let mut positions = Vec::new();
        let mut normals = Vec::new();
        let mut indices = Vec::new();

        for i in 0..=stacks {
            let v = i as f32 / stacks as f32;
            let phi = v * PI;
            let (sin_p, cos_p) = phi.sin_cos();
            for j in 0..=slices {
                let u = j as f32 / slices as f32;
                let theta = u * 2.0 * PI;
                let (sin_t, cos_t) = theta.sin_cos();
                let n = [sin_p * cos_t, cos_p, sin_p * sin_t];
                normals.push(n);
                positions.push([n[0] * radius, n[1] * radius, n[2] * radius]);
            }
        }

        let stride = slices + 1;
        for i in 0..stacks {
            for j in 0..slices {
                let a = (i * stride + j) as u32;
                let b = ((i + 1) * stride + j) as u32;
                let c = ((i + 1) * stride + j + 1) as u32;
                let d = (i * stride + j + 1) as u32;
                indices.extend_from_slice(&[a, b, d, b, c, d]);
            }
        }

        OwnedMesh {
            positions,
            normals,
            indices,
        }
    }

    fn ground_plane(half_size: f32, y: f32) -> OwnedMesh {
        let positions = vec![
            [-half_size, y, -half_size],
            [half_size, y, -half_size],
            [half_size, y, half_size],
            [-half_size, y, half_size],
        ];
        let normals = vec![[0.0, 1.0, 0.0]; 4];
        let indices = vec![0, 2, 1, 0, 3, 2];
        OwnedMesh {
            positions,
            normals,
            indices,
        }
    }

    fn box_mesh(min: [f32; 3], max: [f32; 3]) -> OwnedMesh {
        let mut positions = Vec::with_capacity(24);
        let mut normals = Vec::with_capacity(24);
        let mut indices = Vec::with_capacity(36);

        let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
            (
                [0.0, 0.0, -1.0],
                [
                    [min[0], min[1], min[2]],
                    [max[0], min[1], min[2]],
                    [max[0], max[1], min[2]],
                    [min[0], max[1], min[2]],
                ],
            ),
            (
                [0.0, 0.0, 1.0],
                [
                    [min[0], min[1], max[2]],
                    [max[0], min[1], max[2]],
                    [max[0], max[1], max[2]],
                    [min[0], max[1], max[2]],
                ],
            ),
            (
                [-1.0, 0.0, 0.0],
                [
                    [min[0], min[1], min[2]],
                    [min[0], min[1], max[2]],
                    [min[0], max[1], max[2]],
                    [min[0], max[1], min[2]],
                ],
            ),
            (
                [1.0, 0.0, 0.0],
                [
                    [max[0], min[1], min[2]],
                    [max[0], max[1], min[2]],
                    [max[0], max[1], max[2]],
                    [max[0], min[1], max[2]],
                ],
            ),
            (
                [0.0, 1.0, 0.0],
                [
                    [min[0], max[1], min[2]],
                    [min[0], max[1], max[2]],
                    [max[0], max[1], max[2]],
                    [max[0], max[1], min[2]],
                ],
            ),
            (
                [0.0, -1.0, 0.0],
                [
                    [min[0], min[1], min[2]],
                    [max[0], min[1], min[2]],
                    [max[0], min[1], max[2]],
                    [min[0], min[1], max[2]],
                ],
            ),
        ];

        for (n, verts) in faces {
            let base = positions.len() as u32;
            positions.extend_from_slice(&verts);
            normals.extend_from_slice(&[n; 4]);
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }

        OwnedMesh {
            positions,
            normals,
            indices,
        }
    }

    fn pixel_lum(rgba: &[u8], w: usize, x: usize, y: usize) -> f32 {
        let i = (y * w + x) * 4;
        let srgb = [
            rgba[i] as f32 / 255.0,
            rgba[i + 1] as f32 / 255.0,
            rgba[i + 2] as f32 / 255.0,
        ];
        luminance(srgb3_to_linear(srgb))
    }

    pub(super) fn default_opts(w: usize, h: usize) -> RenderOpts {
        RenderOpts {
            width: w,
            height: h,
            aa: 1,
            shadows: false,
            sky: None,
            tonemap: Tonemap::Reinhard,
            exposure: 1.0,
            film_transparent: false,
            bloom: 0.0,
            fog: None,
            vignette: 0.0,
            grain: 0.0,
            grain_seed: 0,
            ao: 0.0,
            ao_radius: 0.3,
            dither: false,
            clay_override: false,
            cinema: CinemaOpts::default(),
            toon: None,
            outline: None,
            stylize: crate::post::StylizeOpts::default(),
        }
    }

    #[test]
    fn lit_sphere_center_brighter_than_rim_and_object_id() {
        let sphere = uv_sphere(1.0, 24, 32);
        let mats = [MatIn {
            base_color: [0.8, 0.8, 0.8, 1.0],
            base_color_tex: None,
            metallic: 0.0,
            roughness: 0.8,
            emissive: [0.0, 0.0, 0.0],
            ..default_material()
        }];
        let lights = [LightIn::Sun {
            dir: [0.0, 0.1, 1.0],
            color: [1.0, 1.0, 1.0],
            intensity: 3.0,
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 3.5],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 50.0,
        };
        let opts = default_opts(64, 64);
        let frame = render(&[sphere.as_in(0)], &mats, &lights, &cam, &opts);

        let cx = 32;
        let cy = 32;
        assert_eq!(frame.object_id[cy * 64 + cx], 1);
        assert_eq!(frame.object_id[0], 0);

        // Find rightmost covered pixel on the equator as rim sample.
        let mut rim_x = cx;
        for x in cx..64 {
            if frame.object_id[cy * 64 + x] == 1 {
                rim_x = x;
            } else {
                break;
            }
        }
        assert!(rim_x > cx + 4, "sphere too small: rim_x={rim_x}");

        let center_lum = pixel_lum(&frame.rgba, 64, cx, cy);
        let rim_lum = pixel_lum(&frame.rgba, 64, rim_x, cy);
        assert!(
            center_lum > rim_lum,
            "expected center ({center_lum}) > rim ({rim_lum})"
        );
    }

    #[test]
    fn sphere_normal_and_albedo_aovs() {
        let sphere = uv_sphere(1.0, 24, 32);
        let base_col = [0.85, 0.12, 0.08];
        let mats = [MatIn {
            base_color: [base_col[0], base_col[1], base_col[2], 1.0],
            base_color_tex: None,
            metallic: 0.0,
            roughness: 0.8,
            emissive: [0.0, 0.0, 0.0],
            ..default_material()
        }];
        let lights = [LightIn::Sun {
            dir: [0.0, 0.1, 1.0],
            color: [1.0, 1.0, 1.0],
            intensity: 3.0,
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 3.5],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 50.0,
        };
        let (w, h) = (64, 64);
        let opts = default_opts(w, h);
        let frame = render(&[sphere.as_in(0)], &mats, &lights, &cam, &opts);

        assert_eq!(frame.normal.len(), w * h);
        assert_eq!(frame.albedo.len(), w * h);

        let center_idx = 32 * w + 32;
        assert_eq!(frame.object_id[center_idx], 1);
        assert_eq!(frame.object_id[0], 0);

        let cn = frame.normal[center_idx];
        let cn_len = (cn[0] * cn[0] + cn[1] * cn[1] + cn[2] * cn[2]).sqrt();
        assert!(
            (0.99..=1.01).contains(&cn_len),
            "expected unit center normal, got len={cn_len} ({cn:?})"
        );
        // Camera-to-sphere direction is (0, 0, -1), so dot with normal should be < -0.8.
        let cam_to_sphere = [0.0_f32, 0.0, -1.0];
        let d = cn[0] * cam_to_sphere[0] + cn[1] * cam_to_sphere[1] + cn[2] * cam_to_sphere[2];
        assert!(d < -0.8, "expected normal pointing toward camera, dot={d}");

        assert_eq!(frame.normal[0], [0.0, 0.0, 0.0]);
        assert_eq!(frame.albedo[0], [0.0, 0.0, 0.0]);

        let ca = frame.albedo[center_idx];
        for c in 0..3 {
            assert!(
                (ca[c] - base_col[c]).abs() <= 0.02,
                "albedo channel {c}: got {}, expected {}",
                ca[c],
                base_col[c]
            );
        }
    }

    #[test]
    fn sun_shadow_from_box_falls_on_ground_plane() {
        let plane = ground_plane(5.0, 0.0);
        let cube = box_mesh([-0.6, 0.6, -0.6], [0.6, 1.6, 0.6]);
        let mats = [MatIn {
            base_color: [0.8, 0.8, 0.8, 1.0],
            base_color_tex: None,
            metallic: 0.0,
            roughness: 0.8,
            emissive: [0.0, 0.0, 0.0],
            ..default_material()
        }];
        // Sun tilted toward +X/+Z casts box shadow onto ground near -X/-Z.
        let lights = [LightIn::Sun {
            dir: [0.5, 1.0, 0.2],
            color: [1.0, 1.0, 1.0],
            intensity: 4.0,
        }];
        let cam = CameraIn {
            eye: [0.0, 4.0, 4.5],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 50.0,
            near: 0.1,
            far: 50.0,
        };
        let mut opts = default_opts(96, 96);
        opts.shadows = true;
        let with_shadow = render(&[plane.as_in(0), cube.as_in(0)], &mats, &lights, &cam, &opts);

        opts.shadows = false;
        let no_shadow = render(&[plane.as_in(0), cube.as_in(0)], &mats, &lights, &cam, &opts);

        // Locate a ground pixel (object_id == 1) darkened by shadow.
        let mut found_shadowed = false;
        let mut min_shadowed_lum = f32::INFINITY;
        let mut max_lit_lum = 0.0_f32;
        for y in 0..96 {
            for x in 0..96 {
                let idx = y * 96 + x;
                if with_shadow.object_id[idx] == 1 {
                    let l_sh = pixel_lum(&with_shadow.rgba, 96, x, y);
                    let l_no = pixel_lum(&no_shadow.rgba, 96, x, y);
                    min_shadowed_lum = min_shadowed_lum.min(l_sh);
                    max_lit_lum = max_lit_lum.max(l_sh);
                    if l_sh < l_no * 0.5 {
                        found_shadowed = true;
                    }
                }
            }
        }
        assert!(
            found_shadowed,
            "expected shadowed ground pixel significantly darker than unshadowed"
        );
        assert!(
            min_shadowed_lum < max_lit_lum * 0.5,
            "shadowed={min_shadowed_lum}, lit={max_lit_lum}"
        );
    }

    #[test]
    fn spot_shadow_from_box_falls_on_ground_plane() {
        let plane = ground_plane(5.0, 0.0);
        let cube = box_mesh([-0.6, 0.6, -0.6], [0.6, 1.6, 0.6]);
        let mats = [MatIn {
            base_color: [0.8, 0.8, 0.8, 1.0],
            base_color_tex: None,
            metallic: 0.0,
            roughness: 0.8,
            emissive: [0.0, 0.0, 0.0],
            ..default_material()
        }];
        let lights = [LightIn::Spot {
            pos: [2.0, 4.0, 1.0],
            dir: [-2.0, -4.0, -1.0],
            color: [1.0, 1.0, 1.0],
            intensity: 60.0,
            inner_deg: 25.0,
            outer_deg: 45.0,
        }];
        let cam = CameraIn {
            eye: [0.0, 4.0, 4.5],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 50.0,
            near: 0.1,
            far: 50.0,
        };
        let mut opts = default_opts(96, 96);
        opts.shadows = true;
        let with_shadow = render(&[plane.as_in(0), cube.as_in(0)], &mats, &lights, &cam, &opts);

        opts.shadows = false;
        let no_shadow = render(&[plane.as_in(0), cube.as_in(0)], &mats, &lights, &cam, &opts);

        let mut found_shadowed = false;
        let mut min_shadowed_lum = f32::INFINITY;
        let mut max_lit_lum = 0.0_f32;
        for y in 0..96 {
            for x in 0..96 {
                let idx = y * 96 + x;
                if with_shadow.object_id[idx] == 1 {
                    let l_sh = pixel_lum(&with_shadow.rgba, 96, x, y);
                    let l_no = pixel_lum(&no_shadow.rgba, 96, x, y);
                    min_shadowed_lum = min_shadowed_lum.min(l_sh);
                    max_lit_lum = max_lit_lum.max(l_sh);
                    if l_sh < l_no * 0.5 {
                        found_shadowed = true;
                    }
                }
            }
        }
        assert!(
            found_shadowed,
            "expected spot-shadowed ground pixel significantly darker than unshadowed"
        );
        assert!(
            min_shadowed_lum < max_lit_lum * 0.5,
            "shadowed={min_shadowed_lum}, lit={max_lit_lum}"
        );
    }

    #[test]
    fn point_shadow_from_box_falls_on_ground_plane() {
        let plane = ground_plane(5.0, 0.0);
        let cube = box_mesh([-0.6, 0.6, -0.6], [0.6, 1.6, 0.6]);
        let mats = [MatIn {
            base_color: [0.8, 0.8, 0.8, 1.0],
            base_color_tex: None,
            metallic: 0.0,
            roughness: 0.8,
            emissive: [0.0, 0.0, 0.0],
            ..default_material()
        }];
        let lights = [LightIn::Point {
            pos: [2.0, 4.0, 1.0],
            color: [1.0, 1.0, 1.0],
            intensity: 60.0,
        }];
        let cam = CameraIn {
            eye: [0.0, 4.0, 4.5],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 50.0,
            near: 0.1,
            far: 50.0,
        };
        let mut opts = default_opts(96, 96);
        opts.shadows = true;
        let with_shadow = render(&[plane.as_in(0), cube.as_in(0)], &mats, &lights, &cam, &opts);

        opts.shadows = false;
        let no_shadow = render(&[plane.as_in(0), cube.as_in(0)], &mats, &lights, &cam, &opts);

        let mut found_shadowed = false;
        let mut min_shadowed_lum = f32::INFINITY;
        let mut max_lit_lum = 0.0_f32;
        for y in 0..96 {
            for x in 0..96 {
                let idx = y * 96 + x;
                if with_shadow.object_id[idx] == 1 {
                    let l_sh = pixel_lum(&with_shadow.rgba, 96, x, y);
                    let l_no = pixel_lum(&no_shadow.rgba, 96, x, y);
                    min_shadowed_lum = min_shadowed_lum.min(l_sh);
                    max_lit_lum = max_lit_lum.max(l_sh);
                    if l_sh < l_no * 0.5 {
                        found_shadowed = true;
                    }
                }
            }
        }
        assert!(
            found_shadowed,
            "expected point-shadowed ground pixel significantly darker than unshadowed"
        );
        assert!(
            min_shadowed_lum < max_lit_lum * 0.5,
            "shadowed={min_shadowed_lum}, lit={max_lit_lum}"
        );
    }

    #[test]
    fn render_determinism_transparent_and_aa() {
        let sphere = uv_sphere(0.8, 20, 28);
        let mats = [MatIn {
            base_color: [0.2, 0.6, 0.9, 1.0],
            base_color_tex: None,
            metallic: 0.1,
            roughness: 0.4,
            emissive: [0.0, 0.0, 0.0],
            ..default_material()
        }];
        let lights = [LightIn::Point {
            pos: [1.5, 2.0, 3.0],
            color: [1.0, 1.0, 1.0],
            intensity: 12.0,
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 4.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 50.0,
        };

        let mut opts1 = default_opts(64, 64);
        opts1.film_transparent = true;

        let f1 = render(&[sphere.as_in(0)], &mats, &lights, &cam, &opts1);
        let f2 = render(&[sphere.as_in(0)], &mats, &lights, &cam, &opts1);
        assert_eq!(f1.rgba, f2.rgba);
        assert_eq!(f1.object_id, f2.object_id);
        assert_eq!(f1.rgba[3], 0, "expected corner alpha == 0");

        let mut opts_aa1 = default_opts(64, 64);
        opts_aa1.aa = 1;
        let mut opts_aa2 = default_opts(64, 64);
        opts_aa2.aa = 2;
        let r1 = render(&[sphere.as_in(0)], &mats, &lights, &cam, &opts_aa1);
        let r2 = render(&[sphere.as_in(0)], &mats, &lights, &cam, &opts_aa2);

        let total = 64 * 64;
        let equal = (0..total)
            .filter(|&i| r1.rgba[i * 4..i * 4 + 4] == r2.rgba[i * 4..i * 4 + 4])
            .count();
        assert!(
            equal * 100 > total * 80,
            "expected >80% equal pixels between aa=1 and aa=2, got {equal}/{total}"
        );
        assert!(
            equal < total,
            "expected aa=2 to differ from aa=1 on edges, got {equal}/{total}"
        );
    }

    #[test]
    fn sky_and_bloom_integration() {
        let sphere = uv_sphere(0.6, 12, 16);
        let mats = [MatIn {
            base_color: [0.1, 0.1, 0.1, 1.0],
            base_color_tex: None,
            metallic: 0.0,
            roughness: 0.5,
            emissive: [12.0, 12.0, 12.0],
            ..default_material()
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 4.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 50.0,
        };
        let mut opts_no_bloom = default_opts(32, 32);
        opts_no_bloom.sky = Some(SkyParams::default());
        let no_bloom = render(&[sphere.as_in(0)], &mats, &[], &cam, &opts_no_bloom);

        let mut opts_bloom = opts_no_bloom;
        opts_bloom.bloom = 0.6;
        let with_bloom = render(&[sphere.as_in(0)], &mats, &[], &cam, &opts_bloom);

        // Find a background pixel adjacent to the emissive sphere; bloom must brighten it.
        let mut brightened = false;
        for y in 0..32 {
            for x in 0..32 {
                let idx = y * 32 + x;
                if with_bloom.object_id[idx] == 0
                    && pixel_lum(&with_bloom.rgba, 32, x, y)
                        > pixel_lum(&no_bloom.rgba, 32, x, y) + 0.01
                {
                    brightened = true;
                }
            }
        }
        assert!(brightened, "expected bloom to brighten pixels near emissive sphere");
    }

    #[test]
    fn texture_modulates_base_color() {
        let positions = [
            [-0.5, -0.5, 0.0],
            [0.5, -0.5, 0.0],
            [0.5, 0.5, 0.0],
            [-0.5, 0.5, 0.0],
        ];
        let normals = [[0.0, 0.0, 1.0]; 4];
        let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
        let indices = [0_u32, 1, 2, 0, 2, 3];
        let mesh = MeshIn {
            positions: &positions,
            normals: &normals,
            uvs: Some(&uvs),
            colors: None,
            indices: &indices,
            material: 0,
        };
        let tex = TexIn {
            width: 2,
            height: 1,
            rgba: vec![255, 0, 0, 255, 0, 0, 255, 255],
        };
        let mats = [MatIn {
            base_color: [1.0, 1.0, 1.0, 1.0],
            base_color_tex: Some(tex),
            metallic: 0.0,
            roughness: 0.8,
            emissive: [0.0, 0.0, 0.0],
            ..default_material()
        }];
        let lights = [LightIn::Sun {
            dir: [0.0, 0.0, 1.0],
            color: [1.0, 1.0, 1.0],
            intensity: 3.0,
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 2.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 50.0,
        };
        let opts = default_opts(32, 32);
        let frame = render(&[mesh], &mats, &lights, &cam, &opts);

        let mut left_count = 0_usize;
        let mut right_count = 0_usize;
        for y in 0..32 {
            for x in 0..32 {
                let idx = y * 32 + x;
                if frame.object_id[idx] == 1 {
                    let r = frame.rgba[idx * 4];
                    let b = frame.rgba[idx * 4 + 2];
                    if x < 16 {
                        left_count += 1;
                        assert!(r > b, "left pixel ({x},{y}) expected r > b, got r={r}, b={b}");
                    } else {
                        right_count += 1;
                        assert!(b > r, "right pixel ({x},{y}) expected b > r, got r={r}, b={b}");
                    }
                }
            }
        }
        assert!(left_count > 0 && right_count > 0);
    }

    #[test]
    fn bloom_keeps_transparent_background_black() {
        let sphere = uv_sphere(0.6, 12, 16);
        let mats = [MatIn {
            base_color: [0.1, 0.1, 0.1, 1.0],
            base_color_tex: None,
            metallic: 0.0,
            roughness: 0.5,
            emissive: [20.0, 20.0, 20.0],
            ..default_material()
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 4.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 50.0,
        };
        let mut opts = default_opts(32, 32);
        opts.film_transparent = true;
        opts.bloom = 0.6;
        let frame = render(&[sphere.as_in(0)], &mats, &[], &cam, &opts);

        assert_eq!(frame.object_id[16 * 32 + 16], 1);
        assert_eq!(&frame.rgba[0..4], &[0, 0, 0, 0]);
        for i in 0..(32 * 32) {
            if frame.rgba[i * 4 + 3] == 0 {
                assert_eq!(&frame.rgba[i * 4..i * 4 + 3], &[0, 0, 0]);
            }
        }
    }

    #[test]
    fn near_plane_clipping_does_not_panic() {
        let positions = [
            // Triangle 1: one vertex behind the eye (eye is at z = 2.0)
            [-2.0, -1.0, 0.0],
            [2.0, -1.0, 0.0],
            [0.0, 1.0, 3.0],
            // Triangle 2: two vertices behind the eye
            [-2.0, -1.0, 3.0],
            [2.0, -1.0, 3.0],
            [0.0, 1.0, 0.0],
        ];
        let normals = [[0.0, 0.0, 1.0]; 6];
        let indices = [0_u32, 1, 2, 3, 4, 5];
        let mesh = MeshIn {
            positions: &positions,
            normals: &normals,
            uvs: None,
            colors: None,
            indices: &indices,
            material: 0,
        };
        let mats = [MatIn {
            base_color: [0.8, 0.5, 0.3, 1.0],
            base_color_tex: None,
            metallic: 0.0,
            roughness: 0.6,
            emissive: [0.0, 0.0, 0.0],
            ..default_material()
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 2.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 60.0,
            near: 0.5,
            far: 50.0,
        };
        let opts = default_opts(32, 32);
        let frame = render(&[mesh], &mats, &[], &cam, &opts);

        assert_eq!(frame.rgba.len(), 32 * 32 * 4);
        assert!(frame.depth.iter().all(|d| d.is_finite()));
        assert!(frame.object_id.contains(&1));
    }

    #[test]
    fn shared_edge_quad_has_no_gap() {
        let positions = [
            [-0.5, -0.5, 0.0],
            [0.5, -0.5, 0.0],
            [0.5, 0.5, 0.0],
            [-0.5, 0.5, 0.0],
        ];
        let normals = [[0.0, 0.0, 1.0]; 4];
        let indices = [0_u32, 1, 2, 0, 2, 3];
        let mesh = MeshIn {
            positions: &positions,
            normals: &normals,
            uvs: None,
            colors: None,
            indices: &indices,
            material: 0,
        };
        let mats = [MatIn {
            base_color: [0.7, 0.7, 0.7, 1.0],
            base_color_tex: None,
            metallic: 0.0,
            roughness: 0.5,
            emissive: [0.0, 0.0, 0.0],
            ..default_material()
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 2.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 50.0,
        };
        let opts = default_opts(32, 32);
        let frame = render(&[mesh], &mats, &[], &cam, &opts);

        let mut diag_count = 0_usize;
        for x in 0..32 {
            let y = 31 - x;
            let row_has_quad = (0..32).any(|rx| frame.object_id[y * 32 + rx] == 1);
            let col_has_quad = (0..32).any(|cy| frame.object_id[cy * 32 + x] == 1);
            if row_has_quad && col_has_quad {
                diag_count += 1;
                assert_ne!(
                    frame.object_id[y * 32 + x],
                    0,
                    "gap along shared diagonal at ({x},{y})"
                );
            }
        }
        assert!(diag_count > 8, "expected quad to span diagonal, got {diag_count}");
    }

    #[test]
    fn spot_cone_lights_inside_not_outside() {
        let plane = ground_plane(5.0, 0.0);
        let mats = [MatIn {
            base_color: [0.8, 0.8, 0.8, 1.0],
            base_color_tex: None,
            metallic: 0.0,
            roughness: 0.8,
            emissive: [0.0, 0.0, 0.0],
            ..default_material()
        }];
        let lights = [LightIn::Spot {
            pos: [0.0, 2.0, 0.0],
            dir: [0.0, -1.0, 0.0],
            color: [1.0, 1.0, 1.0],
            intensity: 20.0,
            inner_deg: 10.0,
            outer_deg: 20.0,
        }];
        let cam = CameraIn {
            eye: [0.0, 4.0, 4.5],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 50.0,
            near: 0.1,
            far: 50.0,
        };
        let opts = default_opts(64, 64);
        let lit = render(&[plane.as_in(0)], &mats, &lights, &cam, &opts);

        let cx = 32;
        let cy = 32;
        assert_eq!(lit.object_id[cy * 64 + cx], 1);
        let inside_lum = pixel_lum(&lit.rgba, 64, cx, cy);

        // Find leftmost covered ground pixel on the center row (far outside the 20-deg cone).
        let mut outside_x = None;
        for x in 0..cx {
            if lit.object_id[cy * 64 + x] == 1 {
                outside_x = Some(x);
                break;
            }
        }
        let ox = outside_x.expect("expected ground pixel outside cone");
        assert!(ox + 10 < cx, "outside pixel too close to center: ox={ox}");
        let outside_lum = pixel_lum(&lit.rgba, 64, ox, cy);
        assert!(
            inside_lum > outside_lum * 3.0,
            "expected inside ({inside_lum}) > 3x outside ({outside_lum})"
        );

        let zero_spot = [LightIn::Spot {
            pos: [0.0, 2.0, 0.0],
            dir: [0.0, -1.0, 0.0],
            color: [0.0, 0.0, 0.0],
            intensity: 20.0,
            inner_deg: 10.0,
            outer_deg: 20.0,
        }];
        let f_zero = render(&[plane.as_in(0)], &mats, &zero_spot, &cam, &opts);
        let f_none = render(&[plane.as_in(0)], &mats, &[], &cam, &opts);
        assert_eq!(f_zero.rgba, f_none.rgba);
    }

    #[test]
    fn vertex_colors_modulate() {
        let positions = [
            [-0.5, -0.5, 0.0],
            [0.5, -0.5, 0.0],
            [0.5, 0.5, 0.0],
            [-0.5, 0.5, 0.0],
        ];
        let normals = [[0.0, 0.0, 1.0]; 4];
        let colors = [[1.0, 0.0, 0.0]; 4];
        let indices = [0_u32, 1, 2, 0, 2, 3];
        let mesh = MeshIn {
            positions: &positions,
            normals: &normals,
            uvs: None,
            colors: Some(&colors),
            indices: &indices,
            material: 0,
        };
        let mats = [MatIn {
            base_color: [1.0, 1.0, 1.0, 1.0],
            base_color_tex: None,
            metallic: 0.0,
            roughness: 0.8,
            emissive: [0.0, 0.0, 0.0],
            ..default_material()
        }];
        let lights = [LightIn::Sun {
            dir: [0.0, 0.0, 1.0],
            color: [1.0, 1.0, 1.0],
            intensity: 3.0,
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 2.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 50.0,
        };
        let opts = default_opts(32, 32);
        let frame = render(&[mesh], &mats, &lights, &cam, &opts);

        let idx = 16 * 32 + 16;
        assert_eq!(frame.object_id[idx], 1);
        let r = frame.rgba[idx * 4];
        let g = frame.rgba[idx * 4 + 1];
        let b = frame.rgba[idx * 4 + 2];
        assert!(r > g && r > b, "expected red dominant at center, got ({r}, {g}, {b})");
    }

    #[test]
    fn colors_none_unchanged() {
        let positions = [
            [-0.5, -0.5, 0.0],
            [0.5, -0.5, 0.0],
            [0.5, 0.5, 0.0],
            [-0.5, 0.5, 0.0],
        ];
        let normals = [[0.0, 0.0, 1.0]; 4];
        let ones = [[1.0, 1.0, 1.0]; 4];
        let indices = [0_u32, 1, 2, 0, 2, 3];
        let mesh_none = MeshIn {
            positions: &positions,
            normals: &normals,
            uvs: None,
            colors: None,
            indices: &indices,
            material: 0,
        };
        let mesh_ones = MeshIn {
            positions: &positions,
            normals: &normals,
            uvs: None,
            colors: Some(&ones),
            indices: &indices,
            material: 0,
        };
        let mats = [MatIn {
            base_color: [0.8, 0.6, 0.4, 1.0],
            base_color_tex: None,
            metallic: 0.0,
            roughness: 0.6,
            emissive: [0.0, 0.0, 0.0],
            ..default_material()
        }];
        let lights = [LightIn::Sun {
            dir: [0.2, 0.4, 1.0],
            color: [1.0, 1.0, 1.0],
            intensity: 3.0,
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 2.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 50.0,
        };
        let opts = default_opts(32, 32);
        let f_none = render(&[mesh_none], &mats, &lights, &cam, &opts);
        let f_ones = render(&[mesh_ones], &mats, &lights, &cam, &opts);
        assert_eq!(f_none.rgba, f_ones.rgba);
    }

    #[test]
    fn defaults_unchanged() {
        let sphere = uv_sphere(1.0, 20, 28);
        let mat_default = default_material();
        let mat_explicit = MatIn {
            base_color: [0.8, 0.8, 0.8, 1.0],
            base_color_tex: None,
            metallic: 0.0,
            roughness: 0.5,
            emissive: [0.0, 0.0, 0.0],
            emissive_tex: None,
            normal_tex: None,
            normal_scale: 1.0,
            orm_tex: None,
            clearcoat: 0.0,
            clearcoat_roughness: 0.0,
            sheen_color: [0.0, 0.0, 0.0],
            sheen_roughness: 0.5,
            alpha_cutoff: None,
            surface_mods: Vec::new(),
        };
        let lights = [LightIn::Sun {
            dir: [0.3, 0.4, 1.0],
            color: [1.0, 1.0, 1.0],
            intensity: 3.0,
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 3.5],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 50.0,
        };
        let opts = default_opts(48, 48);

        let f_def1 = render(
            &[sphere.as_in(0)],
            std::slice::from_ref(&mat_default),
            &lights,
            &cam,
            &opts,
        );
        let f_def2 = render(&[sphere.as_in(0)], &[mat_default], &lights, &cam, &opts);
        let f_exp = render(&[sphere.as_in(0)], &[mat_explicit], &lights, &cam, &opts);

        assert_eq!(f_def1.rgba, f_def2.rgba);
        assert_eq!(f_def1.rgba, f_exp.rgba);
        assert_eq!(f_def1.depth, f_exp.depth);
        assert_eq!(f_def1.object_id, f_exp.object_id);
    }

    #[test]
    fn normal_map_changes_shading() {
        let positions = [
            [-0.5, -0.5, 0.0],
            [0.5, -0.5, 0.0],
            [0.5, 0.5, 0.0],
            [-0.5, 0.5, 0.0],
        ];
        let normals = [[0.0, 0.0, 1.0]; 4];
        let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
        let indices = [0_u32, 1, 2, 0, 2, 3];
        let mesh = MeshIn {
            positions: &positions,
            normals: &normals,
            uvs: Some(&uvs),
            colors: None,
            indices: &indices,
            material: 0,
        };
        let lights = [LightIn::Sun {
            dir: [0.7, 0.0, 0.7],
            color: [1.0, 1.0, 1.0],
            intensity: 3.0,
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 2.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 50.0,
        };
        let opts = default_opts(32, 32);

        let tex_tilt = TexIn {
            width: 1,
            height: 1,
            rgba: vec![255, 128, 128, 255],
        };
        let tex_flat = TexIn {
            width: 1,
            height: 1,
            rgba: vec![128, 128, 255, 255],
        };
        let mat_tilt = MatIn {
            normal_tex: Some(tex_tilt),
            ..default_material()
        };
        let mat_flat = MatIn {
            normal_tex: Some(tex_flat),
            ..default_material()
        };
        let mat_none = default_material();

        let f_tilt = render(&[mesh], &[mat_tilt], &lights, &cam, &opts);
        let f_flat = render(&[mesh], &[mat_flat], &lights, &cam, &opts);
        let f_none = render(&[mesh], &[mat_none], &lights, &cam, &opts);

        let idx = (16 * 32 + 16) * 4;
        assert_eq!(f_tilt.object_id[16 * 32 + 16], 1);
        assert_ne!(
            &f_tilt.rgba[idx..idx + 3],
            &f_flat.rgba[idx..idx + 3],
            "tilted normal map should change center pixel color"
        );
        for c in 0..3 {
            let diff = (f_flat.rgba[idx + c] as i16 - f_none.rgba[idx + c] as i16).abs();
            assert!(
                diff <= 1,
                "flat normal map channel {c} differed by {diff}: flat={}, none={}",
                f_flat.rgba[idx + c],
                f_none.rgba[idx + c]
            );
        }
    }

    #[test]
    fn orm_roughness_changes_specular_highlight() {
        let stacks = 24_usize;
        let slices = 32_usize;
        let sphere = uv_sphere(1.0, stacks, slices);
        let mut uvs = Vec::with_capacity(sphere.positions.len());
        for i in 0..=stacks {
            let v = i as f32 / stacks as f32;
            for j in 0..=slices {
                let u = j as f32 / slices as f32;
                uvs.push([u, v]);
            }
        }
        let mesh = MeshIn {
            positions: &sphere.positions,
            normals: &sphere.normals,
            uvs: Some(&uvs),
            colors: None,
            indices: &sphere.indices,
            material: 0,
        };
        let lights = [LightIn::Sun {
            dir: [0.0, 0.0, 1.0],
            color: [1.0, 1.0, 1.0],
            intensity: 3.0,
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 3.5],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 50.0,
        };
        let opts = default_opts(65, 65);

        let mat_smooth = MatIn {
            base_color: [0.4, 0.4, 0.4, 1.0],
            metallic: 0.0,
            roughness: 1.0,
            orm_tex: Some(TexIn {
                width: 1,
                height: 1,
                rgba: vec![255, 0, 0, 255],
            }),
            ..default_material()
        };
        let mat_rough = MatIn {
            base_color: [0.4, 0.4, 0.4, 1.0],
            metallic: 0.0,
            roughness: 1.0,
            orm_tex: Some(TexIn {
                width: 1,
                height: 1,
                rgba: vec![255, 255, 0, 255],
            }),
            ..default_material()
        };

        let f_smooth = render(&[mesh], &[mat_smooth], &lights, &cam, &opts);
        let f_rough = render(&[mesh], &[mat_rough], &lights, &cam, &opts);

        let lum_smooth = pixel_lum(&f_smooth.rgba, 65, 32, 32);
        let lum_rough = pixel_lum(&f_rough.rgba, 65, 32, 32);
        assert!(
            lum_smooth > lum_rough + 0.05,
            "expected smooth ORM (G=0) center lum ({lum_smooth}) > rough ORM (G=255) ({lum_rough})"
        );
    }

    #[test]
    fn clearcoat_adds_highlight() {
        let sphere = uv_sphere(1.0, 24, 32);
        let lights = [LightIn::Sun {
            dir: [0.2, 0.2, 1.0],
            color: [1.0, 1.0, 1.0],
            intensity: 5.0,
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 3.5],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 50.0,
        };
        let opts = default_opts(64, 64);

        let mat_no_coat = MatIn {
            base_color: [0.3, 0.3, 0.3, 1.0],
            metallic: 0.0,
            roughness: 1.0,
            clearcoat: 0.0,
            clearcoat_roughness: 0.05,
            ..default_material()
        };
        let mat_coat = MatIn {
            clearcoat: 1.0,
            ..mat_no_coat.clone()
        };

        let f_no = render(&[sphere.as_in(0)], &[mat_no_coat], &lights, &cam, &opts);
        let f_coat = render(&[sphere.as_in(0)], &[mat_coat], &lights, &cam, &opts);

        let max_lum = |frame: &super::Frame| -> f32 {
            let mut m = 0.0_f32;
            for y in 0..64 {
                for x in 0..64 {
                    if frame.object_id[y * 64 + x] == 1 {
                        m = m.max(pixel_lum(&frame.rgba, 64, x, y));
                    }
                }
            }
            m
        };
        let m_no = max_lum(&f_no);
        let m_coat = max_lum(&f_coat);
        assert!(
            m_coat > m_no,
            "expected clearcoat max lum ({m_coat}) > no-clearcoat max lum ({m_no})"
        );
    }

    #[test]
    fn sheen_adds_light_at_grazing() {
        let sphere = uv_sphere(1.0, 24, 32);
        let lights = [LightIn::Sun {
            dir: [0.0, 0.1, 1.0],
            color: [1.0, 1.0, 1.0],
            intensity: 3.0,
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 3.5],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 50.0,
        };
        let opts = default_opts(64, 64);

        let mat_no_sheen = MatIn {
            base_color: [0.2, 0.2, 0.2, 1.0],
            metallic: 0.0,
            roughness: 0.8,
            sheen_color: [0.0, 0.0, 0.0],
            sheen_roughness: 0.5,
            ..default_material()
        };
        let mat_sheen = MatIn {
            sheen_color: [1.0, 1.0, 1.0],
            ..mat_no_sheen.clone()
        };

        let f_no = render(&[sphere.as_in(0)], &[mat_no_sheen], &lights, &cam, &opts);
        let f_sheen = render(&[sphere.as_in(0)], &[mat_sheen], &lights, &cam, &opts);

        let cx = 32;
        let cy = 32;
        let mut rim_x = cx;
        for x in cx..64 {
            if f_no.object_id[cy * 64 + x] == 1 {
                rim_x = x;
            } else {
                break;
            }
        }
        assert!(rim_x > cx + 4);
        let rim_no = pixel_lum(&f_no.rgba, 64, rim_x, cy);
        let rim_sheen = pixel_lum(&f_sheen.rgba, 64, rim_x, cy);
        assert!(
            rim_sheen > rim_no,
            "expected sheen rim lum ({rim_sheen}) > no-sheen rim lum ({rim_no})"
        );
    }

    #[test]
    fn alpha_cutoff_discards() {
        let positions = [
            [-0.5, -0.5, 0.0],
            [0.5, -0.5, 0.0],
            [0.5, 0.5, 0.0],
            [-0.5, 0.5, 0.0],
        ];
        let normals = [[0.0, 0.0, 1.0]; 4];
        let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
        let indices = [0_u32, 1, 2, 0, 2, 3];
        let mesh = MeshIn {
            positions: &positions,
            normals: &normals,
            uvs: Some(&uvs),
            colors: None,
            indices: &indices,
            material: 0,
        };
        let tex = TexIn {
            width: 2,
            height: 1,
            rgba: vec![255, 255, 255, 0, 255, 255, 255, 255],
        };
        let mats = [MatIn {
            base_color: [1.0, 1.0, 1.0, 1.0],
            base_color_tex: Some(tex),
            alpha_cutoff: Some(0.5),
            ..default_material()
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 2.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 50.0,
        };
        let opts = default_opts(32, 32);
        let frame = render(&[mesh], &mats, &[], &cam, &opts);

        for y in 0..32 {
            for x in 0..15 {
                assert_eq!(
                    frame.object_id[y * 32 + x],
                    0,
                    "expected left-half pixel ({x},{y}) discarded"
                );
            }
        }
        assert_eq!(
            frame.object_id[16 * 32 + 20],
            1,
            "expected right-half pixel to be drawn"
        );
    }

    #[test]
    fn fog_none_unchanged() {
        let sphere = uv_sphere(1.0, 16, 24);
        let mats = [MatIn {
            base_color: [0.6, 0.3, 0.2, 1.0],
            ..default_material()
        }];
        let lights = [LightIn::Sun {
            dir: [0.3, 0.7, 0.5],
            color: [1.0, 0.95, 0.9],
            intensity: 2.0,
        }];
        let cam = CameraIn {
            eye: [0.0, 0.5, 4.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 50.0,
        };
        let opts_none = default_opts(32, 32);
        let mut opts_zero = opts_none.clone();
        opts_zero.fog = Some(FogIn {
            density: 0.0,
            height_falloff: 0.5,
            color: [1.0, 1.0, 1.0],
            start: 0.0,
        });
        let a = render(&[sphere.as_in(0)], &mats, &lights, &cam, &opts_none);
        let b = render(&[sphere.as_in(0)], &mats, &lights, &cam, &opts_zero);
        assert_eq!(a.rgba, b.rgba);
        assert_eq!(a.depth, b.depth);
        assert_eq!(a.object_id, b.object_id);
    }

    #[test]
    fn fog_increases_with_distance() {
        let positions = [
            [-10.0_f32, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 0.0, -25.0],
            [-10.0, 0.0, -25.0],
        ];
        let normals = [[0.0_f32, 1.0, 0.0]; 4];
        let indices = [0_u32, 1, 2, 0, 2, 3];
        let plane = MeshIn {
            positions: &positions,
            normals: &normals,
            uvs: None,
            colors: None,
            indices: &indices,
            material: 0,
        };
        let mats = [MatIn {
            base_color: [0.05, 0.05, 0.05, 1.0],
            ..default_material()
        }];
        let cam = CameraIn {
            eye: [0.0, 2.0, 2.0],
            target: [0.0, 0.0, -8.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 100.0,
        };
        let mut opts = default_opts(32, 32);
        opts.fog = Some(FogIn {
            density: 0.2,
            height_falloff: 0.0,
            color: [1.0, 1.0, 1.0],
            start: 0.0,
        });
        let frame = render(&[plane], &mats, &[], &cam, &opts);

        let row_mean_lum = |y: usize| -> (f32, usize) {
            let mut sum = 0.0_f32;
            let mut count = 0usize;
            for x in 0..32 {
                if frame.object_id[y * 32 + x] != 0 {
                    sum += pixel_lum(&frame.rgba, 32, x, y);
                    count += 1;
                }
            }
            (sum / count.max(1) as f32, count)
        };

        let (far_lum, far_count) = row_mean_lum(16);
        let (near_lum, near_count) = row_mean_lum(30);
        assert!(far_count > 0 && near_count > 0, "expected both rows covered");
        assert!(
            far_lum > near_lum + 0.05,
            "expected far row ({far_lum}) brighter than near row ({near_lum})"
        );
    }

    #[test]
    fn fog_height_falloff_thins_high_points() {
        let low_pos = [
            [-4.0_f32, -2.0, -30.0],
            [4.0, -2.0, -30.0],
            [4.0, 2.0, -30.0],
            [-4.0, 2.0, -30.0],
        ];
        let z_high = -(30.0_f32 * 30.0 - 20.0 * 20.0).sqrt();
        let high_pos = [
            [-4.0_f32, 18.0, z_high],
            [4.0, 18.0, z_high],
            [4.0, 22.0, z_high],
            [-4.0, 22.0, z_high],
        ];
        let normals = [[0.0_f32, 0.0, 1.0]; 4];
        let indices = [0_u32, 1, 2, 0, 2, 3];
        let low_mesh = MeshIn {
            positions: &low_pos,
            normals: &normals,
            uvs: None,
            colors: None,
            indices: &indices,
            material: 0,
        };
        let high_mesh = MeshIn {
            positions: &high_pos,
            normals: &normals,
            uvs: None,
            colors: None,
            indices: &indices,
            material: 0,
        };
        let mats = [MatIn {
            base_color: [0.02, 0.02, 0.02, 1.0],
            ..default_material()
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 0.0],
            target: [0.0, 10.0, -26.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 60.0,
            near: 0.1,
            far: 100.0,
        };
        let mut opts = default_opts(64, 64);
        opts.fog = Some(FogIn {
            density: 0.1,
            height_falloff: 0.2,
            color: [1.0, 1.0, 1.0],
            start: 0.0,
        });
        let frame = render(&[low_mesh, high_mesh], &mats, &[], &cam, &opts);

        let mean_lum_for_obj = |obj: u32| -> (f32, usize) {
            let mut sum = 0.0_f32;
            let mut count = 0usize;
            for y in 0..64 {
                for x in 0..64 {
                    if frame.object_id[y * 64 + x] == obj {
                        sum += pixel_lum(&frame.rgba, 64, x, y);
                        count += 1;
                    }
                }
            }
            (sum / count.max(1) as f32, count)
        };

        let (low_lum, low_count) = mean_lum_for_obj(1);
        let (high_lum, high_count) = mean_lum_for_obj(2);
        assert!(low_count > 0 && high_count > 0, "expected both quads covered");
        assert!(
            low_lum > high_lum + 0.05,
            "expected low quad ({low_lum}) foggier/brighter than high quad ({high_lum})"
        );
    }

    #[test]
    fn fog_does_not_touch_background() {
        let sphere = uv_sphere(0.5, 12, 16);
        let mats = [MatIn {
            base_color: [0.1, 0.1, 0.1, 1.0],
            ..default_material()
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 4.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 50.0,
        };
        let mut opts = default_opts(32, 32);
        opts.film_transparent = true;
        opts.fog = Some(FogIn {
            density: 0.5,
            height_falloff: 0.1,
            color: [1.0, 1.0, 1.0],
            start: 0.0,
        });
        let frame1 = render(&[sphere.as_in(0)], &mats, &[], &cam, &opts);
        let frame2 = render(&[sphere.as_in(0)], &mats, &[], &cam, &opts);
        assert_eq!(frame1.rgba, frame2.rgba);

        let mut bg_count = 0usize;
        for i in 0..(32 * 32) {
            if frame1.object_id[i] == 0 {
                bg_count += 1;
                assert_eq!(
                    &frame1.rgba[i * 4..i * 4 + 4],
                    &[0, 0, 0, 0],
                    "expected transparent background pixel {i} to remain [0, 0, 0, 0]"
                );
            }
        }
        assert!(bg_count > 0, "expected background pixels in frame");
    }

    #[test]
    fn ssao_darkens_floor_next_to_box() {
        let floor = OwnedMesh {
            positions: vec![
                [-4.0, 0.0, -4.0],
                [4.0, 0.0, -4.0],
                [4.0, 0.0, 4.0],
                [-4.0, 0.0, 4.0],
            ],
            normals: vec![[0.0, 1.0, 0.0]; 4],
            indices: vec![0, 2, 1, 0, 3, 2],
        };
        let cube = OwnedMesh {
            positions: vec![
                [-0.5, 0.0, -0.5],
                [0.5, 0.0, -0.5],
                [0.5, 1.0, -0.5],
                [-0.5, 1.0, -0.5],
                [-0.5, 0.0, 0.5],
                [0.5, 0.0, 0.5],
                [0.5, 1.0, 0.5],
                [-0.5, 1.0, 0.5],
            ],
            normals: vec![
                [-1.0, -1.0, -1.0],
                [1.0, -1.0, -1.0],
                [1.0, 1.0, -1.0],
                [-1.0, 1.0, -1.0],
                [-1.0, -1.0, 1.0],
                [1.0, -1.0, 1.0],
                [1.0, 1.0, 1.0],
                [-1.0, 1.0, 1.0],
            ],
            indices: vec![
                0, 2, 1, 0, 3, 2, // back
                4, 5, 6, 4, 6, 7, // front
                0, 4, 7, 0, 7, 3, // left
                1, 2, 6, 1, 6, 5, // right
                3, 7, 6, 3, 6, 2, // top
                0, 1, 5, 0, 5, 4, // bottom
            ],
        };
        let mats = [MatIn {
            base_color: [0.8, 0.8, 0.8, 1.0],
            roughness: 0.9,
            ..default_material()
        }];
        let lights = [LightIn::Point {
            pos: [0.0, 3.0, 2.5],
            color: [1.0, 1.0, 1.0],
            intensity: 20.0,
        }];
        let cam = CameraIn {
            eye: [0.0, 2.2, 3.6],
            target: [0.0, 0.3, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 50.0,
        };
        let mut opts_no_ao = default_opts(64, 64);
        opts_no_ao.ao = 0.0;
        opts_no_ao.ao_radius = 0.6;
        let no_ao = render(&[floor.as_in(0), cube.as_in(0)], &mats, &lights, &cam, &opts_no_ao);

        let mut opts_ao = opts_no_ao;
        opts_ao.ao = 1.0;
        let with_ao = render(&[floor.as_in(0), cube.as_in(0)], &mats, &lights, &cam, &opts_ao);

        // Find floor pixel (object_id == 1) adjacent to cube (object_id == 2) that is darkened by SSAO.
        let mut found_darker = false;
        for y in 1..63 {
            for x in 1..63 {
                let idx = y * 64 + x;
                if with_ao.object_id[idx] != 1 {
                    continue;
                }
                let touches_cube = [
                    with_ao.object_id[idx - 1],
                    with_ao.object_id[idx + 1],
                    with_ao.object_id[idx - 64],
                    with_ao.object_id[idx + 64],
                ]
                .contains(&2);
                if touches_cube {
                    let l_no = pixel_lum(&no_ao.rgba, 64, x, y);
                    let l_ao = pixel_lum(&with_ao.rgba, 64, x, y);
                    if l_ao + 0.005 < l_no {
                        found_darker = true;
                        break;
                    }
                }
            }
            if found_darker {
                break;
            }
        }
        assert!(
            found_darker,
            "expected a floor pixel touching the cube base to be darker with SSAO"
        );
    }

    #[test]
    fn vignette_darkens_corners() {
        let plane = OwnedMesh {
            positions: vec![
                [-5.0, -5.0, 0.0],
                [5.0, -5.0, 0.0],
                [5.0, 5.0, 0.0],
                [-5.0, 5.0, 0.0],
            ],
            normals: vec![[0.0, 0.0, 1.0]; 4],
            indices: vec![0, 1, 2, 0, 2, 3],
        };
        let mats = [MatIn {
            base_color: [0.0, 0.0, 0.0, 1.0],
            emissive: [1.0, 1.0, 1.0],
            ..default_material()
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 2.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 20.0,
        };
        let mut opts = default_opts(32, 32);
        opts.vignette = 0.6;
        let frame = render(&[plane.as_in(0)], &mats, &[], &cam, &opts);
        let corner = pixel_lum(&frame.rgba, 32, 0, 0);
        let center = pixel_lum(&frame.rgba, 32, 16, 16);
        assert!(
            corner < center,
            "expected corner lum ({corner}) < center lum ({center})"
        );
    }

    #[test]
    fn terminator_no_acne() {
        let sphere = uv_sphere(1.0, 24, 32);
        let mats = [MatIn {
            base_color: [0.8, 0.8, 0.8, 1.0],
            roughness: 0.8,
            ..default_material()
        }];
        let light_dir = [0.6_f32, 0.5, 0.6];
        let l_len = (light_dir[0] * light_dir[0]
            + light_dir[1] * light_dir[1]
            + light_dir[2] * light_dir[2])
            .sqrt();
        let l_unit = [
            light_dir[0] / l_len,
            light_dir[1] / l_len,
            light_dir[2] / l_len,
        ];
        let lights = [LightIn::Sun {
            dir: light_dir,
            color: [1.0, 1.0, 1.0],
            intensity: 3.0,
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 3.2],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 20.0,
        };
        let mut opts_off = default_opts(64, 64);
        opts_off.shadows = false;
        let off = render(&[sphere.as_in(0)], &mats, &lights, &cam, &opts_off);

        let mut opts_on = opts_off;
        opts_on.shadows = true;
        let on = render(&[sphere.as_in(0)], &mats, &lights, &cam, &opts_on);

        // Ray-sphere intersection per pixel to identify lit-side pixels (N·L > 0.2).
        let half_h = (0.5 * cam.fov_y_deg.to_radians()).tan();
        let half_w = half_h;
        for y in 0..64 {
            for x in 0..64 {
                let idx = y * 64 + x;
                if on.object_id[idx] == 0 {
                    continue;
                }
                let ndc_x = ((x as f32 + 0.5) / 64.0) * 2.0 - 1.0;
                let ndc_y = 1.0 - ((y as f32 + 0.5) / 64.0) * 2.0;
                let dx = ndc_x * half_w;
                let dy = ndc_y * half_h;
                let dz = -1.0_f32;
                let r_len = (dx * dx + dy * dy + dz * dz).sqrt();
                let rd = [dx / r_len, dy / r_len, dz / r_len];
                // Sphere at origin radius 1, ray origin (0, 0, 3.2)
                let b = cam.eye[2] * rd[2];
                let c = cam.eye[2] * cam.eye[2] - 1.0;
                let disc = b * b - c;
                if disc <= 0.0 {
                    continue;
                }
                let t = -b - disc.sqrt();
                let p = [rd[0] * t, rd[1] * t, cam.eye[2] + rd[2] * t];
                let ndotl = p[0] * l_unit[0] + p[1] * l_unit[1] + p[2] * l_unit[2];
                if ndotl > 0.2 {
                    let l_off = pixel_lum(&off.rgba, 64, x, y);
                    let l_on = pixel_lum(&on.rgba, 64, x, y);
                    assert!(
                        l_on >= l_off * 0.7,
                        "acne at ({x},{y}) N·L={ndotl:.3}: shadows_on={l_on:.4} < 0.7 * shadows_off={l_off:.4}"
                    );
                }
            }
        }
    }

    #[test]
    fn emissive_tex_modulates_emission() {
        let positions = [
            [-1.0, -1.0, 0.0],
            [1.0, -1.0, 0.0],
            [1.0, 1.0, 0.0],
            [-1.0, 1.0, 0.0],
        ];
        let normals = [[0.0, 0.0, 1.0]; 4];
        let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let indices = [0_u32, 1, 2, 0, 2, 3];
        let mesh = MeshIn {
            positions: &positions,
            normals: &normals,
            uvs: Some(&uvs),
            colors: None,
            indices: &indices,
            material: 0,
        };
        let em_tex = TexIn {
            width: 2,
            height: 1,
            rgba: vec![255, 255, 255, 255, 0, 0, 0, 255],
        };
        let mats = [MatIn {
            base_color: [0.0, 0.0, 0.0, 1.0],
            emissive: [1.0, 1.0, 1.0],
            emissive_tex: Some(em_tex),
            ..default_material()
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 2.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 10.0,
        };
        let opts = default_opts(32, 32);
        let frame = render(&[mesh], &mats, &[], &cam, &opts);
        // Sample near the two texel centres to make the original contrast test independent
        // of the width of the (now linear-light) transition.
        let left_lum = pixel_lum(&frame.rgba, 32, 6, 16);
        let right_lum = pixel_lum(&frame.rgba, 32, 25, 16);
        assert!(left_lum > 0.25, "expected bright left half, got {left_lum}");
        assert!(right_lum < 0.05, "expected dark right half, got {right_lum}");
        // Orthogonal quad at z=0: use an analytic pixel-centre ray to check an actual blend.
        let x = 23;
        let world_x = ((x as f32 + 0.5) / 16.0 - 1.0) * (22.5_f32.to_radians()).tan() * 2.0;
        let uv = (world_x + 1.0) * 0.5;
        let linear_emission = 1.5 - 2.0 * uv;
        let expected = opts.tonemap.apply([linear_emission; 3])[0];
        assert!((pixel_lum(&frame.rgba, 32, x, 16) - expected).abs() < 0.003);

    }

    #[test]
    fn clay_override_produces_neutral_matte() {
        let sphere = uv_sphere(1.0, 24, 32);
        let mats = [MatIn {
            base_color: [1.0, 0.0, 0.0, 1.0],
            metallic: 1.0,
            roughness: 0.1,
            emissive: [2.0, 0.0, 0.0],
            ..default_material()
        }];
        let lights = [LightIn::Sun {
            dir: [0.2, 0.3, 1.0],
            color: [1.0, 1.0, 1.0],
            intensity: 3.0,
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 3.2],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 20.0,
        };
        let mut opts = default_opts(32, 32);
        opts.clay_override = true;
        let frame = render(&[sphere.as_in(0)], &mats, &lights, &cam, &opts);
        let idx = (16 * 32 + 16) * 4;
        let r = frame.rgba[idx] as i32;
        let g = frame.rgba[idx + 1] as i32;
        let b = frame.rgba[idx + 2] as i32;
        assert!(
            (r - g).abs() <= 4 && (g - b).abs() <= 4,
            "expected neutral gray, got ({r}, {g}, {b})"
        );
        assert!(r > 50, "expected lit clay pixel, got ({r}, {g}, {b})");
    }

    #[test]
    fn parallel_shading_valid_on_tall_frame() {
        let sphere = uv_sphere(1.0, 24, 32);
        let mats = [default_material()];
        let lights = [LightIn::Sun {
            dir: [0.3, 0.5, 1.0],
            color: [1.0, 1.0, 1.0],
            intensity: 3.0,
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 3.5],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 50.0,
        };
        let opts = default_opts(64, 64);
        let frame = render(&[sphere.as_in(0)], &mats, &lights, &cam, &opts);
        assert_eq!(frame.rgba.len(), 64 * 64 * 4);
        assert!(frame.depth.iter().all(|d| d.is_finite()));
        let bg_lum = pixel_lum(&frame.rgba, 64, 0, 0);
        let center_lum = pixel_lum(&frame.rgba, 64, 32, 32);
        assert!(
            center_lum > bg_lum,
            "expected lit center {center_lum} > background {bg_lum}"
        );
    }

    #[test]
    fn cinema_compositor_glare_grade_and_dispersion_render_cleanly() {
        let sphere = uv_sphere(0.4, 16, 24);
        let mats = [MatIn {
            base_color: [0.0, 0.0, 0.0, 1.0],
            emissive: [6.0, 6.0, 6.0],
            ..default_material()
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 3.5],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 50.0,
        };

        let mut base_opts = default_opts(64, 64);
        base_opts.tonemap = Tonemap::AgxHighContrast;
        let base_frame = render(&[sphere.as_in(0)], &mats, &[], &cam, &base_opts);

        let mut cinema_opts = default_opts(64, 64);
        cinema_opts.tonemap = Tonemap::FilmicHighContrast;
        cinema_opts.cinema.glare_streaks = 0.5;
        cinema_opts.cinema.glare_threshold = 1.0;
        cinema_opts.cinema.glare_length = 24;
        cinema_opts.cinema.gain = [1.15, 1.0, 0.9];
        cinema_opts.cinema.saturation = 1.1;
        cinema_opts.cinema.dispersion = 0.06;
        cinema_opts.cinema.lens_distortion = 0.02;
        let cinema_frame = render(&[sphere.as_in(0)], &mats, &[], &cam, &cinema_opts);

        assert_eq!(base_frame.rgba.len(), 64 * 64 * 4);
        assert_eq!(cinema_frame.rgba.len(), 64 * 64 * 4);
        assert!(cinema_frame.depth.iter().all(|d| d.is_finite()));

        // Horizontal glare streaks should brighten pixels along the center row outside the sphere.
        let base_streak_lum = pixel_lum(&base_frame.rgba, 64, 8, 32);
        let cinema_streak_lum = pixel_lum(&cinema_frame.rgba, 64, 8, 32);
        assert!(
            cinema_streak_lum > base_streak_lum + 0.01,
            "expected glare streaks to brighten horizontal neighbor ({cinema_streak_lum} vs {base_streak_lum})"
        );

        // Dispersion + warm gain should produce channel separation on off-center pixels.
        let mut max_rb_diff = 0_i32;
        for px in cinema_frame.rgba.chunks_exact(4) {
            let diff = (px[0] as i32 - px[2] as i32).abs();
            if diff > max_rb_diff {
                max_rb_diff = diff;
            }
        }
        assert!(
            max_rb_diff > 10,
            "expected visible R/B separation from grade + dispersion, got {max_rb_diff}"
        );
    }

    #[test]
    fn surface_mod_lit_windows_illuminates_dark_scene() {
        let sphere = uv_sphere(1.5, 24, 32);
        let dark_mats = [MatIn {
            base_color: [0.02, 0.02, 0.02, 1.0],
            roughness: 0.1,
            ..default_material()
        }];
        let lit_mats = [MatIn {
            base_color: [0.02, 0.02, 0.02, 1.0],
            roughness: 0.1,
            surface_mods: vec![crate::proc_surface::SurfaceMod::LitWindows {
                cell_scale: [3.0, 3.0, 3.0],
                rough_max: 0.5,
                on_threshold: 0.0,
                warm_rgb: [1.0, 0.75, 0.35],
                cool_rgb: [0.6, 0.8, 1.0],
                min_strength: 2.0,
                max_strength: 4.0,
            }],
            ..default_material()
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 4.0],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 50.0,
        };
        let opts = default_opts(48, 48);

        let dark_frame = render(&[sphere.as_in(0)], &dark_mats, &[], &cam, &opts);
        let lit_frame = render(&[sphere.as_in(0)], &lit_mats, &[], &cam, &opts);

        let max_lum = |rgba: &[u8]| -> f32 {
            rgba.chunks_exact(4)
                .map(|c| {
                    let srgb = [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0];
                    luminance(srgb3_to_linear(srgb))
                })
                .fold(0.0_f32, f32::max)
        };
        let dark_max = max_lum(&dark_frame.rgba);
        let lit_max = max_lum(&lit_frame.rgba);
        assert!(
            lit_max > dark_max + 0.2,
            "expected LitWindows surface_mod to illuminate dark scene ({lit_max} vs {dark_max})"
        );
    }

    #[test]
    fn toon_shading_quantizes_bands_and_matches_pbr_brightness() {
        let sphere = uv_sphere(1.0, 24, 32);
        let mats = [MatIn {
            base_color: [0.8, 0.4, 0.2, 1.0],
            roughness: 0.4,
            ..default_material()
        }];
        let lights = [LightIn::Sun {
            dir: [0.4, 0.6, 0.8],
            color: [1.0, 0.95, 0.9],
            intensity: 3.0,
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 3.5],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 50.0,
        };

        let pbr_opts = default_opts(128, 128);
        let hard_toon_opts = RenderOpts {
            toon: Some(ToonOpts {
                bands: 3,
                softness: 0.0,
                shadow: [0.42, 0.45, 0.62],
                rim: 0.0,
                spec: 1.0,
            }),
            ..pbr_opts.clone()
        };
        let soft_toon_opts = RenderOpts {
            toon: Some(ToonOpts {
                bands: 3,
                softness: 0.06,
                shadow: [0.42, 0.45, 0.62],
                rim: 0.3,
                spec: 0.6,
            }),
            ..pbr_opts.clone()
        };

        let pbr_frame = render(&[sphere.as_in(0)], &mats, &lights, &cam, &pbr_opts);
        let hard_frame = render(&[sphere.as_in(0)], &mats, &lights, &cam, &hard_toon_opts);
        let soft_frame = render(&[sphere.as_in(0)], &mats, &lights, &cam, &soft_toon_opts);

        let distinct_obj_colors = |frame: &Frame| -> usize {
            let mut colors = std::collections::HashSet::new();
            for (i, &oid) in frame.object_id.iter().enumerate() {
                if oid != 0 {
                    let base = i * 4;
                    colors.insert([frame.rgba[base], frame.rgba[base + 1], frame.rgba[base + 2]]);
                }
            }
            colors.len()
        };

        let hard_distinct = distinct_obj_colors(&hard_frame);
        let pbr_distinct = distinct_obj_colors(&pbr_frame);
        assert!(
            (2..=4).contains(&hard_distinct),
            "expected 2..=4 distinct colors in hard 3-band toon, got {hard_distinct}"
        );
        assert!(
            pbr_distinct > 40,
            "expected > 40 distinct colors in PBR, got {pbr_distinct}"
        );

        let mean_obj_lum = |frame: &Frame| -> f32 {
            let mut sum = 0.0_f32;
            let mut count = 0_usize;
            for (i, &oid) in frame.object_id.iter().enumerate() {
                if oid != 0 {
                    let base = i * 4;
                    let srgb = [
                        frame.rgba[base] as f32 / 255.0,
                        frame.rgba[base + 1] as f32 / 255.0,
                        frame.rgba[base + 2] as f32 / 255.0,
                    ];
                    let lum = luminance(srgb3_to_linear(srgb));
                    assert!(lum.is_finite(), "non-finite luminance at pixel {i}");
                    sum += lum;
                    count += 1;
                }
            }
            sum / count as f32
        };

        let pbr_lum = mean_obj_lum(&pbr_frame);
        let soft_lum = mean_obj_lum(&soft_frame);
        let ratio = soft_lum / pbr_lum;
        assert!(
            (0.35..=2.5).contains(&ratio),
            "expected soft toon luminance ratio in 0.35..=2.5, got {ratio} (soft={soft_lum}, pbr={pbr_lum})"
        );
    }

    #[test]
    fn outline_darkens_sphere_silhouette_in_raster() {
        let sphere = uv_sphere(1.0, 24, 32);
        let mats = [MatIn {
            base_color: [0.8, 0.8, 0.8, 1.0],
            base_color_tex: None,
            metallic: 0.0,
            roughness: 0.8,
            emissive: [0.0, 0.0, 0.0],
            ..default_material()
        }];
        let lights = [LightIn::Sun {
            dir: [0.0, 0.1, 1.0],
            color: [1.0, 1.0, 1.0],
            intensity: 3.0,
        }];
        let cam = CameraIn {
            eye: [0.0, 0.0, 3.5],
            target: [0.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            fov_y_deg: 45.0,
            near: 0.1,
            far: 50.0,
        };

        let w = 64;
        let h = 64;
        let base_opts = default_opts(w, h);
        let outline_opts = RenderOpts {
            outline: Some(crate::post::OutlineOpts::default()),
            ..base_opts.clone()
        };

        let base_frame = render(&[sphere.as_in(0)], &mats, &lights, &cam, &base_opts);
        let out_frame = render(&[sphere.as_in(0)], &mats, &lights, &cam, &outline_opts);

        // Center pixel on the sphere should be untouched by the outline pass.
        let center_idx = (h / 2) * w + (w / 2);
        assert_ne!(base_frame.object_id[center_idx], 0);
        assert_eq!(
            &out_frame.rgba[center_idx * 4..center_idx * 4 + 4],
            &base_frame.rgba[center_idx * 4..center_idx * 4 + 4]
        );

        // Foreground silhouette pixels adjacent to background must be darkened.
        let mut darkened_silhouette = 0usize;
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let i = y * w + x;
                if base_frame.object_id[i] != 0
                    && (base_frame.object_id[i - 1] == 0
                        || base_frame.object_id[i + 1] == 0
                        || base_frame.object_id[i - w] == 0
                        || base_frame.object_id[i + w] == 0)
                {
                    let base_lum = pixel_lum(&base_frame.rgba, w, x, y);
                    let out_lum = pixel_lum(&out_frame.rgba, w, x, y);
                    if out_lum < base_lum {
                        darkened_silhouette += 1;
                    }
                }
            }
        }
        assert!(
            darkened_silhouette > 10,
            "expected silhouette pixels to be darkened by outline, got {darkened_silhouette}"
        );
    }
}

#[cfg(test)]
mod prepared_direct_verification {
    use super::*;
    fn bits(v: [f32;3]) -> [u32;3] { v.map(f32::to_bits) }
    #[test]
    fn prepared_lights_match_native_reference() {
        let mut state=123456789u32;
        let mut rnd=|| { state=state.wrapping_mul(1664525).wrapping_add(1013904223); (state >> 8) as f32 / 1048576.0 - 8.0 };
        for i in 0..1300 {
            let near=match i%11{0=>0.,1=>-0.,2=>1e-15,3=>1e29,_=>rnd()};
            let dir=match i%5 {0=>[0.;3],1=>[near,0.,0.],_=>[rnd(),rnd(),rnd()]};
            let lp=[rnd(),near,rnd()]; let col=[rnd(),near,rnd()]; let e=rnd();
            let inner=if i%7==0{90.}else{rnd()*30.}; let outer=if i%8==0{inner}else{rnd()*30.};
            for light in [LightIn::Spot{pos:lp,dir,color:col,intensity:e,inner_deg:inner,outer_deg:outer},
                LightIn::Sun{dir,color:col,intensity:e},LightIn::Point{pos:lp,color:col,intensity:e}] {
                let baked=PreparedLight::new(&light);
                for p in [lp,[0.,0.,-0.],dir,[rnd(),rnd(),rnd()]] {
                    let (la,ra)=light_dir_rad(&light,p); let (lb,rb)=baked.sample(p);
                    assert_eq!(bits(la),bits(lb),"direction i={i}, p={p:?}, light={light:?}"); assert_eq!(bits(ra),bits(rb),"radiance i={i}, p={p:?}, light={light:?}");
                }
            }
        }
    }
    #[test]
    fn nonfinite_preparation_preserves_legacy_fallbacks() {
        for x in [f32::INFINITY, f32::NEG_INFINITY,f32::NAN] {
            let light=LightIn::Spot{pos:[1.,0.,0.],dir:[x,0.,1.],color:[x,1.,0.],intensity:-1.,inner_deg:x,outer_deg:60.};
            for p in [[0.;3], [x,0.,0.]] {
                let (a,b)=light_dir_rad(&light,p); let(c,d)=PreparedLight::new(&light).sample(p);
                for (aa,bb) in a.into_iter().chain(b).zip(c.into_iter().chain(d)) {
                    assert!(aa.to_bits()==bb.to_bits() || (aa.is_nan() && bb.is_nan()));
                }
            }
        }
    }
    #[test]
    fn prepared_brdf_matches_all_legacy_lobes_and_ambient() {
        let mut state=12347u32;
        let mut rnd=|| {state=state.wrapping_mul(1664525).wrapping_add(1013904223); (state >> 8) as f32 / 4194304. - 2.};
        for i in 0..5000 {
            let s=Surface{base_color:[rnd(),rnd(),rnd()],metallic:rnd(),roughness:rnd()};
            let n=if i%29==0{[0.;3]}else{[rnd(),rnd(),rnd()]};
            let v=if i%13==0{[0.;3]}else{[rnd(),rnd(),rnd()]};
            let l=if i%7==0{[0.;3]}else{[rnd(),rnd(),rnd()]};
            let rad=[rnd(),rnd(),rnd()]; let amb=[rnd(),rnd(),rnd()]; let ao=rnd();
            let p=PreparedDirect::new(&s,n,v); let (lu,nl)=p.light(l);
            assert_eq!(bits(p.eval(lu,nl,rad)), bits(crate::brdf::eval_direct(&s,n,v,l,rad)));
            assert_eq!(nl<=0.,crate::brdf::rejects_direct_light(n,l));
            assert_eq!(bits(p.ambient(s.roughness,rad,amb,ao)),bits(ibl_ambient(&s,n,v,rad,amb,ao)));
        }
    }
}
