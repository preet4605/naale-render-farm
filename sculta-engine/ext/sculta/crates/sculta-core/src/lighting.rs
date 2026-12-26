//! Scene lights, camera and sky set by script statements and exported to glTF as
//! `KHR_lights_punctual` lights, a perspective camera node and `asset.extras.sculta_sky`.

use crate::math::Vec3;
use serde_json::json;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LightKind {
    Point,
    /// Cone half-angles in degrees, 0 <= inner < outer <= 90.
    Spot { inner_deg: f64, outer_deg: f64 },
    Sun,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SceneLight {
    pub name: String,
    pub kind: LightKind,
    /// Model-space position of the light node.
    pub at: Vec3,
    /// Direction the light shines toward (spot and sun), not normalised.
    pub dir: Vec3,
    /// Linear RGB.
    pub color: [f64; 3],
    /// glTF units: candela for point/spot, lux for sun.
    pub intensity: f64,
    /// Range in model units; `None` is infinite.
    pub range: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SceneCamera {
    pub eye: Vec3,
    pub target: Vec3,
    /// Vertical field of view in degrees.
    pub fov_deg: f64,
    pub aspect: Option<f64>,
    /// Clip distances in model units.
    pub near: f64,
    pub far: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkySettings {
    /// Sun elevation above the horizon, degrees.
    pub elevation_deg: f64,
    /// Sun azimuth in degrees, counter-clockwise from +X around the model up axis (+Z).
    pub azimuth_deg: f64,
    pub turbidity: f64,
    pub strength: f64,
}

/// Display tonemapping operator selected by `post(tonemap=...)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PostTonemap {
    #[default]
    Agx,
    Aces,
    Reinhard,
    None,
}

/// Post-processing settings set by `post(...)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PostSettings {
    pub exposure: f64,      // linear multiplier, 0.01..=16, default 1.0
    pub tonemap: PostTonemap,
    pub bloom: f64,         // 0..=2, default 0.0
    pub vignette: f64,      // 0..=1, default 0.0
    pub grain: f64,         // 0..=0.2, default 0.0
    pub ao: f64,            // ambient-occlusion strength 0..=1, default 0.0
    pub ao_radius: f64,     // metres, 0.01..=5, default 0.3
}

impl Default for PostSettings {
    fn default() -> Self {
        Self {
            exposure: 1.0,
            tonemap: PostTonemap::Agx,
            bloom: 0.0,
            vignette: 0.0,
            grain: 0.0,
            ao: 0.0,
            ao_radius: 0.3,
        }
    }
}

/// Camera projection lens model for named cinematic cameras.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CameraLens {
    #[default]
    Perspective,
    FisheyeEquisolid,
}

/// Named camera with optional depth-of-field and shutter metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct NamedCamera {
    pub name: String,
    pub eye: Vec3,
    pub target: Vec3,
    pub fov_deg: f64,
    pub near: f64,
    pub far: Option<f64>,
    pub lens: CameraLens,
    pub fstop: Option<f64>,
    pub focus_dist: Option<f64>,
    pub shutter: f64,
}

/// Timeline cut switching the active camera at time `t` (seconds).
#[derive(Debug, Clone, PartialEq)]
pub struct CameraCut {
    pub t: f64,
    pub camera: String,
}

/// Area disk light (soft box / disk) with camera visibility flag.
#[derive(Debug, Clone, PartialEq)]
pub struct AreaLight {
    pub name: String,
    pub at: Vec3,
    pub dir: Vec3,
    pub color: [f64; 3],
    pub intensity: f64,
    pub radius: f64,
    pub spread_deg: f64,
    pub visible_camera: bool,
}

/// Environment HDRI lighting settings.
#[derive(Debug, Clone, PartialEq)]
pub struct HdriSettings {
    pub path: String,
    pub light_strength: f64,
    pub camera_strength: f64,
    pub rotation_deg: f64,
}

/// Look preset for cinematic post-processing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CinemaLook {
    #[default]
    Default,
    FilmicHighContrast,
    AgxHighContrast,
}

/// Cinematic post-processing settings (glare, lens effects, color grading, mist).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CinemaPost {
    pub glare_streaks: f64,
    pub glare_threshold: f64,
    pub glare_length: usize,
    pub lens_distortion: f64,
    pub dispersion: f64,
    pub lens_fit: bool,
    pub lift: [f64; 3],
    pub gamma: [f64; 3],
    pub gain: [f64; 3],
    pub saturation: f64,
    pub mist_start: f64,
    pub mist_depth: f64,
    pub mist_color: [f64; 3],
    pub mist_quadratic: bool,
    pub look: CinemaLook,
}

impl Default for CinemaPost {
    fn default() -> Self {
        Self {
            glare_streaks: 0.0,
            glare_threshold: 1.0,
            glare_length: 0,
            lens_distortion: 0.0,
            dispersion: 0.0,
            lens_fit: false,
            lift: [0.0, 0.0, 0.0],
            gamma: [1.0, 1.0, 1.0],
            gain: [1.0, 1.0, 1.0],
            saturation: 1.0,
            mist_start: 0.0,
            mist_depth: 0.0,
            mist_color: [1.0, 1.0, 1.0],
            mist_quadratic: false,
            look: CinemaLook::Default,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToonSpec {
    pub bands: u32,
    pub softness: f64,
    pub shadow: [f64; 3],
    pub rim: f64,
    pub spec: f64,
}

impl Default for ToonSpec {
    fn default() -> Self {
        Self {
            bands: 3,
            softness: 0.06,
            shadow: [0.42, 0.45, 0.62],
            rim: 0.3,
            spec: 0.6,
        }
    }
}

impl ToonSpec {
    pub fn validate(&self) -> Result<(), String> {
        if !(2..=8).contains(&self.bands) {
            return Err(format!("toon bands must be in 2..=8, got {}", self.bands));
        }
        if !self.softness.is_finite() || !(0.0..=0.5).contains(&self.softness) {
            return Err(format!(
                "toon softness must be finite and in 0.0..=0.5, got {}",
                self.softness
            ));
        }
        for (i, &c) in self.shadow.iter().enumerate() {
            if !c.is_finite() || !(0.0..=1.0).contains(&c) {
                return Err(format!(
                    "toon shadow[{i}] must be finite and in 0.0..=1.0, got {c}"
                ));
            }
        }
        if !self.rim.is_finite() || !(0.0..=1.0).contains(&self.rim) {
            return Err(format!(
                "toon rim must be finite and in 0.0..=1.0, got {}",
                self.rim
            ));
        }
        if !self.spec.is_finite() || !(0.0..=1.0).contains(&self.spec) {
            return Err(format!(
                "toon spec must be finite and in 0.0..=1.0, got {}",
                self.spec
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutlineSpec {
    pub width_px: f64,
    pub depth_thresh: f64,
    pub normal_thresh: f64,
    pub id_edges: bool,
    pub color: Option<[f64; 3]>,
    pub darken_albedo: f64,
}

impl Default for OutlineSpec {
    fn default() -> Self {
        Self {
            width_px: 2.0,
            depth_thresh: 0.05,
            normal_thresh: 0.35,
            id_edges: true,
            color: None,
            darken_albedo: 0.25,
        }
    }
}

impl OutlineSpec {
    pub fn validate(&self) -> Result<(), String> {
        if !self.width_px.is_finite() || !(0.0..=12.0).contains(&self.width_px) {
            return Err(format!(
                "outline width_px must be finite and in 0.0..=12.0, got {}",
                self.width_px
            ));
        }
        if !self.depth_thresh.is_finite() || self.depth_thresh < 0.0 {
            return Err(format!(
                "outline depth_thresh must be finite and >= 0.0, got {}",
                self.depth_thresh
            ));
        }
        if !self.normal_thresh.is_finite() || !(0.0..=2.0).contains(&self.normal_thresh) {
            return Err(format!(
                "outline normal_thresh must be finite and in 0.0..=2.0, got {}",
                self.normal_thresh
            ));
        }
        if let Some(color) = self.color {
            for (i, &c) in color.iter().enumerate() {
                if !c.is_finite() || !(0.0..=1.0).contains(&c) {
                    return Err(format!(
                        "outline color[{i}] must be finite and in 0.0..=1.0, got {c}"
                    ));
                }
            }
        }
        if !self.darken_albedo.is_finite() || !(0.0..=1.0).contains(&self.darken_albedo) {
            return Err(format!(
                "outline darken_albedo must be finite and in 0.0..=1.0, got {}",
                self.darken_albedo
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct StylizeSpec {
    pub kuwahara_radius: u32,
    pub tilt_shift: Option<(f64, f64, f64)>,
    pub pixelate: Option<(u32, f64)>,
    pub posterize_levels: u32,
    pub palette: Vec<[f64; 3]>,
    pub halftone: Option<(f64, bool)>,
    pub lut_path: Option<String>,
    pub step_anim_fps: Option<f64>,
}

impl StylizeSpec {
    pub fn is_empty(&self) -> bool {
        self.kuwahara_radius == 0
            && self.tilt_shift.is_none()
            && self.pixelate.is_none()
            && self.posterize_levels == 0
            && self.palette.is_empty()
            && self.halftone.is_none()
            && self.lut_path.is_none()
            && self.step_anim_fps.is_none()
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.kuwahara_radius > 6 {
            return Err(format!(
                "stylize kuwahara_radius must be in 0..=6, got {}",
                self.kuwahara_radius
            ));
        }
        if let Some((band, blur_px, sat)) = self.tilt_shift {
            if !band.is_finite() || !(0.0..=0.5).contains(&band) {
                return Err(format!(
                    "stylize tilt_shift band must be finite and in 0.0..=0.5, got {band}"
                ));
            }
            if !blur_px.is_finite() || !(0.0..=64.0).contains(&blur_px) {
                return Err(format!(
                    "stylize tilt_shift blur_px must be finite and in 0.0..=64.0, got {blur_px}"
                ));
            }
            if !sat.is_finite() || !(0.0..=4.0).contains(&sat) {
                return Err(format!(
                    "stylize tilt_shift sat must be finite and in 0.0..=4.0, got {sat}"
                ));
            }
        }
        if let Some((scale, dither)) = self.pixelate {
            if scale < 2 {
                return Err(format!(
                    "stylize pixelate scale must be >= 2, got {scale}"
                ));
            }
            if !dither.is_finite() || !(0.0..=0.5).contains(&dither) {
                return Err(format!(
                    "stylize pixelate dither must be finite and in 0.0..=0.5, got {dither}"
                ));
            }
        }
        if self.posterize_levels != 0 && !(2..=32).contains(&self.posterize_levels) {
            return Err(format!(
                "stylize posterize_levels must be 0 or in 2..=32, got {}",
                self.posterize_levels
            ));
        }
        for (idx, c) in self.palette.iter().enumerate() {
            for (ch, &v) in c.iter().enumerate() {
                if !v.is_finite() || !(0.0..=1.0).contains(&v) {
                    return Err(format!(
                        "stylize palette[{idx}][{ch}] must be finite and in 0.0..=1.0, got {v}"
                    ));
                }
            }
        }
        if let Some((freq_px, _)) = self.halftone {
            if !freq_px.is_finite() || freq_px < 2.0 {
                return Err(format!(
                    "stylize halftone freq_px must be finite and >= 2.0, got {freq_px}"
                ));
            }
        }
        if let Some(path) = &self.lut_path {
            if path.trim().is_empty() {
                return Err("stylize lut_path must not be empty".to_string());
            }
        }
        if let Some(fps) = self.step_anim_fps {
            if !fps.is_finite() || fps <= 0.0 {
                return Err(format!(
                    "stylize step_anim_fps must be finite and > 0.0, got {fps}"
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SceneLighting {
    pub lights: Vec<SceneLight>,
    pub camera: Option<SceneCamera>,
    pub sky: Option<SkySettings>,
    pub post: Option<PostSettings>,
    pub cameras: Vec<NamedCamera>,
    pub camera_cuts: Vec<CameraCut>,
    pub area_lights: Vec<AreaLight>,
    pub hdri: Option<HdriSettings>,
    pub cinema_post: Option<CinemaPost>,
    pub toon: Option<ToonSpec>,
    pub outline: Option<OutlineSpec>,
    pub stylize: Option<StylizeSpec>,
}

impl SceneLighting {
    pub fn is_empty(&self) -> bool {
        self.lights.is_empty()
            && self.camera.is_none()
            && self.sky.is_none()
            && self.post.is_none()
            && self.cameras.is_empty()
            && self.camera_cuts.is_empty()
            && self.area_lights.is_empty()
            && self.hdri.is_none()
            && self.cinema_post.is_none()
            && self.toon.is_none()
            && self.outline.is_none()
            && self.stylize.is_none()
    }

    /// Add a light, replacing an earlier one with the same name.
    pub fn set_light(&mut self, light: SceneLight) {
        if let Some(slot) = self.lights.iter_mut().find(|l| l.name == light.name) {
            *slot = light;
        } else {
            self.lights.push(light);
        }
    }

    /// Add or replace a named camera (matched by name).
    pub fn set_named_camera(&mut self, cam: NamedCamera) {
        if let Some(slot) = self.cameras.iter_mut().find(|c| c.name == cam.name) {
            *slot = cam;
        } else {
            self.cameras.push(cam);
        }
    }

    /// Add a camera cut at time `t`, keeping cuts sorted by `t`.
    pub fn add_camera_cut(&mut self, t: f64, camera: impl Into<String>) {
        let cut = CameraCut {
            t,
            camera: camera.into(),
        };
        let pos = self
            .camera_cuts
            .partition_point(|c| c.t.total_cmp(&t) == std::cmp::Ordering::Less);
        if pos < self.camera_cuts.len() && self.camera_cuts[pos].t == t {
            self.camera_cuts[pos] = cut;
        } else {
            self.camera_cuts.insert(pos, cut);
        }
    }

    /// Active named camera at time `t`: the latest cut with `cut.t <= t`,
    /// falling back to the first named camera when there is no applicable cut.
    pub fn active_camera_at(&self, t: f64) -> Option<&NamedCamera> {
        if let Some(cut) = self.camera_cuts.iter().rev().find(|c| c.t <= t) {
            if let Some(cam) = self.cameras.iter().find(|c| c.name == cut.camera) {
                return Some(cam);
            }
        }
        self.cameras.first()
    }

    /// Add or replace an area light (matched by name).
    pub fn set_area_light(&mut self, light: AreaLight) {
        if let Some(slot) = self.area_lights.iter_mut().find(|l| l.name == light.name) {
            *slot = light;
        } else {
            self.area_lights.push(light);
        }
    }
}

fn to_out(v: Vec3, yup: bool) -> [f64; 3] {
    if yup { [v.x, v.z, -v.y] } else { [v.x, v.y, v.z] }
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn normalize(v: [f64; 3]) -> Option<[f64; 3]> {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    (len.is_finite() && len > 1e-12).then(|| [v[0] / len, v[1] / len, v[2] / len])
}

/// Unit quaternion `[x, y, z, w]` turning local -Z onto `fwd`, local +Y as close to `up` as possible.
pub(crate) fn look_rotation(fwd: [f64; 3], up: [f64; 3]) -> Option<[f64; 4]> {
    let f = normalize(fwd)?;
    let r = normalize(cross(f, up)).or_else(|| {
        let alt = if f[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
        normalize(cross(f, alt))
    })?;
    let u = cross(r, f);
    // Rotation matrix columns: X = r, Y = u, Z = -f.
    let (m00, m01, m02) = (r[0], u[0], -f[0]);
    let (m10, m11, m12) = (r[1], u[1], -f[1]);
    let (m20, m21, m22) = (r[2], u[2], -f[2]);
    let tr = m00 + m11 + m22;
    let q = if tr > 0.0 {
        let s = (tr + 1.0).sqrt() * 2.0;
        [(m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, 0.25 * s]
    } else if m00 > m11 && m00 > m22 {
        let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
        [0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s]
    } else if m11 > m22 {
        let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
        [(m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s]
    } else {
        let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
        [(m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s]
    };
    Some(q)
}

/// Append lights (`KHR_lights_punctual`), the camera and the sky to an exported scene `.glb`.
/// Returns the input unchanged when the scene has no lighting.
pub fn add_glb_lighting(
    glb: &[u8],
    lighting: &SceneLighting,
    yup: bool,
    meters_per_unit: f64,
) -> Result<Vec<u8>, String> {
    if lighting.is_empty() {
        return Ok(glb.to_vec());
    }
    let up = if yup { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
    let k = meters_per_unit;
    crate::export_opts::patch_glb_json(glb, |root| {
        let light_base = root.pointer("/extensions/KHR_lights_punctual/lights").and_then(|v| v.as_array()).map_or(0, Vec::len);
        let mut new_nodes = Vec::new();
        let mut lights_json = Vec::new();
        for l in &lighting.lights {
            let kind = match l.kind {
                LightKind::Point => "point",
                LightKind::Spot { .. } => "spot",
                LightKind::Sun => "directional",
            };
            let mut lj = json!({"type": kind, "name": l.name, "color": l.color, "intensity": l.intensity});
            if let (Some(r), false) = (l.range, matches!(l.kind, LightKind::Sun)) {
                lj["range"] = json!(r * k);
            }
            if let LightKind::Spot { inner_deg, outer_deg } = l.kind {
                lj["spot"] = json!({"innerConeAngle": inner_deg.to_radians(), "outerConeAngle": outer_deg.to_radians()});
            }
            let p = to_out(l.at, yup);
            let mut node = json!({
                "name": l.name,
                "translation": [p[0] * k, p[1] * k, p[2] * k],
                "extensions": {"KHR_lights_punctual": {"light": light_base + lights_json.len()}}
            });
            if l.kind != LightKind::Point {
                if let Some(q) = look_rotation(to_out(l.dir, yup), up) {
                    node["rotation"] = json!(q);
                }
            }
            lights_json.push(lj);
            new_nodes.push(node);
        }
        if let Some(c) = &lighting.camera {
            let cam_idx = root.get("cameras").and_then(|v| v.as_array()).map_or(0, Vec::len);
            let mut persp = json!({"yfov": c.fov_deg.to_radians(), "znear": c.near * k});
            if let Some(a) = c.aspect {
                persp["aspectRatio"] = json!(a);
            }
            if let Some(f) = c.far {
                persp["zfar"] = json!(f * k);
            }
            if !root["cameras"].is_array() {
                root["cameras"] = json!([]);
            }
            if let Some(cams) = root["cameras"].as_array_mut() {
                cams.push(json!({"name": "camera", "type": "perspective", "perspective": persp}));
            }
            let eye = to_out(c.eye, yup);
            let target = to_out(c.target, yup);
            let mut node = json!({"name": "camera", "camera": cam_idx, "translation": [eye[0] * k, eye[1] * k, eye[2] * k]});
            let fwd = [target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]];
            if let Some(q) = look_rotation(fwd, up) {
                node["rotation"] = json!(q);
            }
            new_nodes.push(node);
        }
        if !root["nodes"].is_array() {
            root["nodes"] = json!([]);
        }
        let start = root["nodes"].as_array().map_or(0, Vec::len);
        let added = new_nodes.len();
        if let Some(nodes) = root["nodes"].as_array_mut() {
            nodes.extend(new_nodes);
        }
        if let Some(roots) = root
            .get_mut("scenes")
            .and_then(|s| s.get_mut(0))
            .and_then(|s| s.get_mut("nodes"))
            .and_then(|n| n.as_array_mut())
        {
            roots.extend((start..start + added).map(|i| json!(i)));
        }
        if !lights_json.is_empty() {
            if let Some(existing) = root["extensions"]["KHR_lights_punctual"]["lights"].as_array_mut() {
                existing.extend(lights_json);
            } else {
                root["extensions"]["KHR_lights_punctual"] = json!({"lights": lights_json});
            }
            if !root["extensionsUsed"].is_array() {
                root["extensionsUsed"] = json!([]);
            }
            if let Some(used) = root["extensionsUsed"].as_array_mut() {
                if !used.iter().any(|e| e == "KHR_lights_punctual") {
                    used.push(json!("KHR_lights_punctual"));
                }
            }
        }
        if let Some(sky) = lighting.sky {
            root["asset"]["extras"]["sculta_sky"] = json!({
                "elevation_deg": sky.elevation_deg,
                "azimuth_deg": sky.azimuth_deg,
                "turbidity": sky.turbidity,
                "strength": sky.strength
            });
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rotate(q: [f64; 4], v: [f64; 3]) -> [f64; 3] {
        let u = [q[0], q[1], q[2]];
        let t = cross(u, v);
        let t = [2.0 * t[0], 2.0 * t[1], 2.0 * t[2]];
        let c = cross(u, t);
        [v[0] + q[3] * t[0] + c[0], v[1] + q[3] * t[1] + c[1], v[2] + q[3] * t[2] + c[2]]
    }

    #[test]
    fn look_rotation_points_minus_z_along_forward() {
        for fwd in [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.3, -0.4, -1.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
            let q = look_rotation(fwd, [0.0, 1.0, 0.0]).unwrap();
            let n = q.iter().map(|c| c * c).sum::<f64>().sqrt();
            assert!((n - 1.0).abs() < 1e-9, "{fwd:?} norm {n}");
            let got = rotate(q, [0.0, 0.0, -1.0]);
            let f = normalize(fwd).unwrap();
            for i in 0..3 {
                assert!((got[i] - f[i]).abs() < 1e-9, "{fwd:?} -> {got:?}");
            }
        }
        assert!(look_rotation([0.0, 0.0, 0.0], [0.0, 1.0, 0.0]).is_none());
    }

    #[test]
    fn adding_lights_twice_keeps_earlier_lights() {
        let mesh = crate::primitives::make_box(1.0, 1.0, 1.0, 0);
        let glb = crate::export::write_glb_bytes(&mesh, true).expect("glb");
        let lighting = SceneLighting {
            lights: vec![SceneLight {
                name: "a".into(),
                kind: LightKind::Point,
                at: Vec3::new(0.0, 0.0, 1.0),
                dir: Vec3::new(0.0, 0.0, -1.0),
                color: [1.0, 1.0, 1.0],
                intensity: 1.0,
                range: None,
            }],
            camera: None,
            sky: None,
            post: None,
            ..SceneLighting::default()
        };
        let once = add_glb_lighting(&glb, &lighting, true, 1.0).expect("once");
        let twice = add_glb_lighting(&once, &lighting, true, 1.0).expect("twice");
        let len = u32::from_le_bytes([twice[12], twice[13], twice[14], twice[15]]) as usize;
        let j: serde_json::Value = serde_json::from_slice(&twice[20..20 + len]).expect("json");
        assert_eq!(j["extensions"]["KHR_lights_punctual"]["lights"].as_array().map(Vec::len), Some(2));
        let idx: Vec<u64> = j["nodes"].as_array().expect("nodes").iter()
            .filter_map(|n| n.pointer("/extensions/KHR_lights_punctual/light").and_then(|v| v.as_u64()))
            .collect();
        assert_eq!(idx, [0, 1]);
    }

    #[test]
    fn active_camera_at_switches_across_cuts() {
        let mut lighting = SceneLighting::default();
        let cam = |name: &str, x: f64| NamedCamera {
            name: name.into(),
            eye: Vec3::new(x, 0.0, 2.0),
            target: Vec3::new(0.0, 0.0, 0.0),
            fov_deg: 45.0,
            near: 0.05,
            far: Some(100.0),
            lens: CameraLens::Perspective,
            fstop: None,
            focus_dist: None,
            shutter: 0.5,
        };
        lighting.set_named_camera(cam("wide", -5.0));
        lighting.set_named_camera(cam("close", -1.0));
        // No cuts yet: first named camera.
        assert_eq!(lighting.active_camera_at(0.0).map(|c| c.name.as_str()), Some("wide"));

        lighting.add_camera_cut(2.0, "close");
        lighting.add_camera_cut(0.5, "wide");
        assert_eq!(
            lighting.camera_cuts.iter().map(|c| c.t).collect::<Vec<_>>(),
            vec![0.5, 2.0]
        );
        assert_eq!(lighting.active_camera_at(0.0).map(|c| c.name.as_str()), Some("wide"));
        assert_eq!(lighting.active_camera_at(1.9).map(|c| c.name.as_str()), Some("wide"));
        assert_eq!(lighting.active_camera_at(2.0).map(|c| c.name.as_str()), Some("close"));
        assert_eq!(lighting.active_camera_at(10.0).map(|c| c.name.as_str()), Some("close"));
    }
}
