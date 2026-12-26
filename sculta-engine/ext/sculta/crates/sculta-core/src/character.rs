//! Parametric anatomical humanoid builder, realistic dual-shell eyes, FACS facial blendshapes,
//! and contoured garment draping.

use crate::character_head::{generate_sculpted_head, HeadSpec};
use crate::deform::solidify_mesh;
use crate::math::Vec3;
use crate::mesh::PolyMesh;
use crate::organic::{shrinkwrap, ShrinkwrapOpts};
use crate::primitives::make_sphere;
use crate::rig::BoneSpec;
use crate::sdf::{make_sdf, SdfMeshOpts, SdfNode};
use crate::uvproj::{uv_project, UvProjectOpts, UvProjection};
use sculta_tex::png_encode::encode_png_rgba8;
use smallvec::smallvec;
use std::f64::consts::PI;

/// Parameters for [`generate_humanoid`].
#[derive(Debug, Clone)]
pub struct HumanoidSpec {
    /// Total standing height in metres (Z-up, feet at `z = 0`). Default `1.75`.
    pub height: f64,
    /// Body build from `-1.0` (slim) to `+1.0` (muscular). Default `0.0`.
    pub build: f64,
    /// Shoulder width multiplier around `1.0` (clamped `0.7..=1.4`).
    pub shoulder_ratio: f64,
    /// Hip width multiplier around `1.0` (clamped `0.7..=1.4`).
    pub hip_ratio: f64,
    /// Head scale multiplier around `1.0` (clamped `0.7..=1.4`).
    pub head_scale: f64,
    /// SDF voxel size in metres (clamped `0.008..=0.08`). Default `0.022`.
    pub voxel: f64,
    /// Base skin RGB in 0..=1 baked into the sculpted head albedo map. Default `[0.78, 0.56, 0.44]`.
    pub skin_color: [f32; 3],
    /// Base brow/lash/hair RGB in 0..=1. Default `[0.14, 0.09, 0.06]`.
    pub hair_color: [f32; 3],
    /// Lip vermilion rose tint strength in 0..=1. Default `0.45`.
    pub lip_tint: f32,
}

impl Default for HumanoidSpec {
    fn default() -> Self {
        Self {
            height: 1.75,
            build: 0.0,
            shoulder_ratio: 1.0,
            hip_ratio: 1.0,
            head_scale: 1.0,
            voxel: 0.022,
            skin_color: [0.78, 0.56, 0.44],
            hair_color: [0.14, 0.09, 0.06],
            lip_tint: 0.45,
        }
    }
}

/// Rigged humanoid output returned by [`generate_humanoid`].
#[derive(Debug, Clone)]
pub struct HumanoidRigged {
    pub body: PolyMesh,
    pub bones: Vec<BoneSpec>,
    pub head_center: [f64; 3],
    pub head_radius: f64,
    pub left_eye_pos: [f64; 3],
    pub right_eye_pos: [f64; 3],
    pub eye_radius: f64,
    pub head_albedo_png: Vec<u8>,
    pub head_orm_png: Vec<u8>,
    pub brows: PolyMesh,
    pub lashes: PolyMesh,
}

/// Parameters for [`generate_eye`].
#[derive(Debug, Clone)]
pub struct EyeSpec {
    /// Eyeball radius in metres. Default `0.0125`.
    pub radius: f64,
    /// RGB iris tint in linear/sRGB `0..=1`. Default `[0.22, 0.44, 0.62]`.
    pub iris_color: [f32; 3],
    /// Pupil radius as a fraction of iris radius. Default `0.34`.
    pub pupil_ratio: f64,
    /// Seed controlling radial fiber variation and scleral capillaries.
    pub seed: u32,
}

impl Default for EyeSpec {
    fn default() -> Self {
        Self {
            radius: 0.0125,
            iris_color: [0.22, 0.44, 0.62],
            pupil_ratio: 0.30,
            seed: 42,
        }
    }
}

/// Dual-shell eye geometry and procedural iris texture returned by [`generate_eye`].
#[derive(Debug, Clone)]
pub struct EyeMeshes {
    /// Sclera + concave iris dish with frontal planar UVs.
    pub eyeball: PolyMesh,
    /// Slightly larger wet transparent corneal bulge.
    pub cornea: PolyMesh,
    /// 128x128 RGBA8 procedural radial iris + sclera PNG.
    pub iris_png: Vec<u8>,
}

#[inline]
fn sph(c: [f64; 3], r: f64) -> SdfNode {
    SdfNode::Sphere { c, r }
}

#[inline]
fn ell(c: [f64; 3], radii: [f64; 3]) -> SdfNode {
    SdfNode::Ellipsoid { c, radii }
}

#[inline]
fn cap(a: [f64; 3], b: [f64; 3], r: f64) -> SdfNode {
    SdfNode::Capsule { a, b, r }
}

#[inline]
fn rbox(c: [f64; 3], half: [f64; 3], r: f64) -> SdfNode {
    SdfNode::RoundBox { c, half, r }
}

#[inline]
fn su(a: SdfNode, b: SdfNode, k: f64) -> SdfNode {
    SdfNode::SmoothUnion(Box::new(a), Box::new(b), k)
}

/// Balanced smooth-union fold to keep SDF recursion depth shallow.
fn smooth_union_all(mut nodes: Vec<SdfNode>, k: f64) -> SdfNode {
    assert!(!nodes.is_empty());
    while nodes.len() > 1 {
        let mut next = Vec::with_capacity(nodes.len().div_ceil(2));
        let mut it = nodes.into_iter();
        while let Some(a) = it.next() {
            if let Some(b) = it.next() {
                next.push(su(a, b, k));
            } else {
                next.push(a);
            }
        }
        nodes = next;
    }
    nodes.pop().unwrap()
}

/// Build a parametric anatomical humanoid (Z-up, facing `-Y`, feet at `z = 0`),
/// complete with sculpted eye sockets, cylindrical UVs, and a matching 17-bone rig.
pub fn generate_humanoid(spec: &HumanoidSpec, op_id: u32) -> Result<HumanoidRigged, String> {
    if !spec.height.is_finite() || !(0.3..=10.0).contains(&spec.height) {
        return Err(format!(
            "generate_humanoid: height must be finite and in 0.3..=10.0 (got {})",
            spec.height
        ));
    }
    if !spec.build.is_finite()
        || !spec.shoulder_ratio.is_finite()
        || !spec.hip_ratio.is_finite()
        || !spec.head_scale.is_finite()
        || !spec.voxel.is_finite()
    {
        return Err("generate_humanoid: all parameters must be finite".into());
    }

    let s = spec.height / 1.75;
    let build = spec.build.clamp(-1.0, 1.0);
    let sr = spec.shoulder_ratio.clamp(0.7, 1.4);
    let hr = spec.hip_ratio.clamp(0.7, 1.4);
    let hs = spec.head_scale.clamp(0.7, 1.4);
    let voxel = spec.voxel.clamp(0.008, 0.08) * s;

    // Build multipliers (slim = 0.85, neutral = 1.0, muscular = 1.18)
    let bm = 1.0 + 0.16 * build;
    let bm_limb = 1.0 + 0.18 * build;
    let bm_waist = 1.0 + 0.10 * build;

    // Anatomical landmarks (Z-up, facing -Y)
    let foot_r = 0.032 * s;
    let ankle_z = 0.085 * s;
    let knee_z = 0.49 * s;
    let hip_z = 0.90 * s;
    let pelvis_z = 0.95 * s;
    let waist_z = 1.10 * s;
    let chest_z = 1.29 * s;
    let shoulder_z = 1.385 * s;
    let neck_z = 1.49 * s;
    let head_z = 1.595 * s;

    let hip_x = 0.095 * s * hr;
    let knee_x = 0.092 * s;
    let ankle_x = 0.088 * s;

    let shoulder_x = 0.180 * s * sr;
    // Relaxed A-pose (~22 deg outward, elbows slightly bent forward)
    let elbow_x = shoulder_x + 0.125 * s;
    let elbow_y = 0.015 * s;
    let elbow_z = shoulder_z - 0.275 * s;
    let wrist_x = elbow_x + 0.108 * s;
    let wrist_y = -0.048 * s;
    let wrist_z = elbow_z - 0.245 * s;

    // --- Neck, torso, arms, hands, legs & feet half-tree (x >= 0) ---
    let shoulder_p = [shoulder_x, 0.006 * s, shoulder_z];
    let elbow_p = [elbow_x, elbow_y, elbow_z];
    let wrist_p = [wrist_x, wrist_y, wrist_z];
    let palm_c = [wrist_x + 0.024 * s, wrist_y - 0.016 * s, wrist_z - 0.048 * s];

    let hip_p = [hip_x, 0.0, hip_z];
    let knee_p = [knee_x, -0.008 * s, knee_z];
    let ankle_p = [ankle_x, 0.012 * s, ankle_z];
    let heel_p = [ankle_x, 0.042 * s, foot_r];
    let toe_p = [ankle_x + 0.008 * s, -0.145 * s, foot_r * 0.92];

    let body_parts = vec![
        // Small recessed inner anchor tucked inside the sculpted neck cylinder
        sph([0.0, 0.010 * s, 1.415 * s], 0.036 * s),
        // Trapezius / sternocleidomastoid slope
        cap(
            [0.040 * s, 0.014 * s, 1.438 * s],
            [0.155 * s * sr, 0.008 * s, shoulder_z + 0.004 * s],
            0.024 * s * bm,
        ),
        // Clavicle
        cap(
            [0.016 * s, -0.046 * s, 1.398 * s],
            [0.145 * s * sr, -0.014 * s, shoulder_z + 0.006 * s],
            0.011 * s,
        ),
        // Upper ribcage
        ell(
            [0.0, 0.008 * s, chest_z],
            [0.140 * s * sr * bm, 0.100 * s * bm, 0.140 * s],
        ),
        // Pectoral pad
        ell(
            [0.060 * s * sr, -0.060 * s * bm, chest_z + 0.022 * s],
            [0.056 * s * bm, 0.034 * s * bm, 0.048 * s],
        ),
        // Abdomen / waist
        ell(
            [0.0, 0.006 * s, waist_z],
            [0.118 * s * bm_waist, 0.092 * s * bm_waist, 0.115 * s],
        ),
        // Pelvis / hip
        ell(
            [0.0, 0.008 * s, pelvis_z],
            [0.142 * s * hr * bm_waist, 0.106 * s * bm_waist, 0.105 * s],
        ),
        // Glute pad
        ell(
            [0.068 * s * hr, 0.076 * s * bm_waist, pelvis_z - 0.028 * s],
            [0.066 * s * hr, 0.056 * s * bm_waist, 0.068 * s],
        ),
        // Deltoid shoulder sphere
        sph(shoulder_p, 0.043 * s * bm_limb),
        // Bicep / upper arm
        cap(shoulder_p, elbow_p, 0.039 * s * bm_limb),
        // Forearm
        cap(elbow_p, wrist_p, 0.031 * s * bm_limb),
        // Flattened palm
        rbox(palm_c, [0.020 * s, 0.034 * s, 0.044 * s], 0.014 * s),
        // Thumb
        cap(
            [wrist_x - 0.004 * s, wrist_y - 0.034 * s, wrist_z - 0.028 * s],
            [wrist_x - 0.016 * s, wrist_y - 0.062 * s, wrist_z - 0.072 * s],
            0.011 * s,
        ),
        // Finger cluster
        cap(
            [palm_c[0] + 0.004 * s, palm_c[1] - 0.004 * s, palm_c[2] - 0.038 * s],
            [palm_c[0] + 0.010 * s, palm_c[1] - 0.018 * s, palm_c[2] - 0.095 * s],
            0.022 * s,
        ),
        // Thigh / quad
        cap(hip_p, knee_p, 0.078 * s * bm_limb),
        // Knee cap
        sph([knee_x, -0.028 * s, knee_z + 0.006 * s], 0.044 * s),
        // Shin / lower leg
        cap(knee_p, ankle_p, 0.046 * s * bm_limb),
        // Sculpted calf muscle bulge
        sph(
            [knee_x, 0.036 * s * bm_limb, knee_z - 0.135 * s],
            0.056 * s * bm_limb,
        ),
        // Heel
        sph(heel_p, foot_r),
        // Arched foot / forefoot resting flat at z = 0
        cap(heel_p, toe_p, foot_r * 0.92),
    ];

    let half_body = smooth_union_all(body_parts, 0.030 * s);
    let root = SdfNode::MirrorX(Box::new(half_body));

    let pad = 0.12 * s;
    let half_x = (wrist_x + 0.08 * s).max(0.50 * s * sr) + pad;
    let opts = SdfMeshOpts {
        voxel,
        min: [-half_x, -0.24 * s * bm - 0.10 * s * hs, -0.06 * s],
        max: [half_x, 0.22 * s * bm + 0.08 * s, 1.50 * s],
        sharp_deg: 0.0,
        decimate_ratio: 0.0,
        op_id,
    };

    let mut body = make_sdf(&root, &opts)?;
    if body.verts.is_empty() || body.faces.is_empty() {
        return Err("generate_humanoid: SDF meshing produced an empty mesh".into());
    }

    // Shift Z so feet rest exactly at z = 0.0
    let bb = body.aabb();
    let dz = -bb.min.z;
    if dz.abs() > 1e-12 {
        for v in &mut body.verts {
            v.z += dz;
        }
    }

    // Clean cylindrical UVs around the body Z axis
    let body_h = (body.aabb().max.z - body.aabb().min.z).max(1e-6);
    let _ = uv_project(
        &mut body,
        &UvProjectOpts {
            mode: UvProjection::Cylindrical,
            axis: 'z',
            scale: [1.0, 1.0 / body_h],
            offset: [0.0, 0.0],
            center: Some([0.0, 0.0, 0.5 * body_h]),
        },
    );
    for f in &mut body.faces {
        f.mat_id = 0;
    }

    // High-resolution analytic sculpted head + 512x512 face maps + 3D brows & lashes
    let sculpted = generate_sculpted_head(
        &HeadSpec {
            scale: s * hs,
            head_z: head_z + dz,
            skin_color: spec.skin_color,
            hair_color: spec.hair_color,
            lip_tint: spec.lip_tint,
            detail: if spec.voxel >= 0.035 { 0 } else { 1 },
            seed: 1,
        },
        op_id,
    )?;

    // Merge sculpted.head into body with mat_id = 1, preserving watertightness, winding, UVs, and tags
    let v_offset = body.verts.len();
    body.verts.extend_from_slice(&sculpted.head.verts);
    for f in &sculpted.head.faces {
        let mut nf = f.clone();
        for vi in &mut nf.verts {
            *vi += v_offset;
        }
        nf.mat_id = 1;
        body.faces.push(nf);
    }
    body.smooth_angle_deg = Some(70.0);

    let bone = |name: &str, parent: Option<&str>, head: [f64; 3], tail: [f64; 3]| BoneSpec {
        name: name.to_string(),
        parent: parent.map(|p| p.to_string()),
        head: [head[0], head[1], head[2] + dz],
        tail: Some([tail[0], tail[1], tail[2] + dz]),
    };

    // 17-bone anatomical skeleton aligned to exact scaled joint positions
    let bones = vec![
        bone("pelvis", None, [0.0, 0.0, pelvis_z], [0.0, 0.0, waist_z]),
        bone("spine", Some("pelvis"), [0.0, 0.0, waist_z], [0.0, 0.0, chest_z]),
        bone("chest", Some("spine"), [0.0, 0.0, chest_z], [0.0, 0.0, neck_z]),
        bone("neck", Some("chest"), [0.0, 0.0, neck_z], [0.0, 0.0, head_z - 0.04 * s]),
        bone(
            "head",
            Some("neck"),
            [0.0, 0.008 * s, head_z - 0.045 * s],
            [0.0, 0.008 * s, head_z + 0.114 * s * hs],
        ),
        bone(
            "shoulder_l",
            Some("chest"),
            [-0.04 * s, 0.0, shoulder_z],
            [-shoulder_x, shoulder_p[1], shoulder_z],
        ),
        bone(
            "shoulder_r",
            Some("chest"),
            [0.04 * s, 0.0, shoulder_z],
            [shoulder_x, shoulder_p[1], shoulder_z],
        ),
        bone(
            "upper_arm_l",
            Some("shoulder_l"),
            [-shoulder_x, shoulder_p[1], shoulder_z],
            [-elbow_x, elbow_y, elbow_z],
        ),
        bone(
            "upper_arm_r",
            Some("shoulder_r"),
            [shoulder_x, shoulder_p[1], shoulder_z],
            [elbow_x, elbow_y, elbow_z],
        ),
        bone(
            "forearm_l",
            Some("upper_arm_l"),
            [-elbow_x, elbow_y, elbow_z],
            [-wrist_x, wrist_y, wrist_z],
        ),
        bone(
            "forearm_r",
            Some("upper_arm_r"),
            [elbow_x, elbow_y, elbow_z],
            [wrist_x, wrist_y, wrist_z],
        ),
        bone("thigh_l", Some("pelvis"), [-hip_x, 0.0, hip_z], [-knee_x, knee_p[1], knee_z]),
        bone("thigh_r", Some("pelvis"), [hip_x, 0.0, hip_z], [knee_x, knee_p[1], knee_z]),
        bone("shin_l", Some("thigh_l"), [-knee_x, knee_p[1], knee_z], [-ankle_x, ankle_p[1], ankle_z]),
        bone("shin_r", Some("thigh_r"), [knee_x, knee_p[1], knee_z], [ankle_x, ankle_p[1], ankle_z]),
        bone("foot_l", Some("shin_l"), [-ankle_x, ankle_p[1], ankle_z], [-toe_p[0], toe_p[1], toe_p[2]]),
        bone("foot_r", Some("shin_r"), [ankle_x, ankle_p[1], ankle_z], [toe_p[0], toe_p[1], toe_p[2]]),
    ];

    Ok(HumanoidRigged {
        body,
        bones,
        head_center: sculpted.head_center,
        head_radius: sculpted.head_radius,
        left_eye_pos: sculpted.left_eye_pos,
        right_eye_pos: sculpted.right_eye_pos,
        eye_radius: sculpted.eye_radius,
        head_albedo_png: sculpted.head_albedo_png,
        head_orm_png: sculpted.head_orm_png,
        brows: sculpted.brows,
        lashes: sculpted.lashes,
    })
}

#[inline]
fn hash_u32(mut x: u32) -> f32 {
    x = x.wrapping_mul(0x9E37_79B9);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x as f32) * (1.0 / (u32::MAX as f32))
}

#[inline]
fn smoothstep_f64(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Synthesize a 128x128 RGBA8 procedural radial iris + sclera PNG texture centered at `(0.5, 0.5)`.
pub fn generate_iris_texture_png(
    iris_color: [f32; 3],
    pupil_ratio: f64,
    seed: u32,
) -> Result<Vec<u8>, String> {
    if !pupil_ratio.is_finite() {
        return Err("generate_iris_texture_png: pupil_ratio must be finite".into());
    }
    let size: u32 = 128;
    let iris_r = 0.27f32;
    let pr = (pupil_ratio.clamp(0.15, 0.65) as f32) * iris_r;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);

    for py in 0..size {
        let v = (py as f32 + 0.5) / size as f32;
        let dy = v - 0.5;
        for px in 0..size {
            let u = (px as f32 + 0.5) / size as f32;
            let dx = u - 0.5;
            let r = (dx * dx + dy * dy).sqrt();
            let theta = dy.atan2(dx);

            let (cr, cg, cb) = if r < pr {
                // Deep jet-black pupil
                (8.0 / 255.0, 8.0 / 255.0, 10.0 / 255.0)
            } else if r <= iris_r {
                let rn = ((r - pr) / (iris_r - pr).max(1e-5)).clamp(0.0, 1.0);
                let sector = ((theta + std::f32::consts::PI) * 18.0).floor() as u32;
                let fiber_noise = hash_u32(seed ^ sector.wrapping_mul(7919));
                let fibers = (theta * 36.0 + fiber_noise * 6.283_185).sin() * 0.5 + 0.5;
                let fine = (theta * 84.0 - r * 40.0 + fiber_noise * 12.0).sin() * 0.5 + 0.5;
                let shade = 0.80 + 0.32 * fibers + 0.14 * fine;

                let mut c = [
                    iris_color[0].clamp(0.0, 1.0) * shade,
                    iris_color[1].clamp(0.0, 1.0) * shade,
                    iris_color[2].clamp(0.0, 1.0) * shade,
                ];

                // Golden-amber collarette inner ring around rn ~= 0.18..0.42
                let collarette = (-((rn - 0.24) / 0.14).powi(2)).exp() * 0.38;
                c[0] = c[0] * (1.0 - collarette) + 0.80 * collarette;
                c[1] = c[1] * (1.0 - collarette) + 0.56 * collarette;
                c[2] = c[2] * (1.0 - collarette) + 0.22 * collarette;

                // Crisp dark limbal ring at outer edge (0.86..1.0)
                if rn > 0.86 {
                    let lt = ((rn - 0.86) / 0.14).clamp(0.0, 1.0);
                    let darken = 1.0 - 0.72 * lt * lt;
                    c[0] *= darken;
                    c[1] *= darken;
                    c[2] *= darken;
                }

                // Soft anti-aliased edge at pupil boundary
                let pupil_blend = ((r - pr) / 0.008).clamp(0.0, 1.0);
                (
                    (8.0 / 255.0) * (1.0 - pupil_blend) + c[0] * pupil_blend,
                    (8.0 / 255.0) * (1.0 - pupil_blend) + c[1] * pupil_blend,
                    (10.0 / 255.0) * (1.0 - pupil_blend) + c[2] * pupil_blend,
                )
            } else {
                // Warm realistic off-white sclera with faint pinkish capillaries toward edges
                let outer = ((r - iris_r) / 0.26).clamp(0.0, 1.0);
                let cap_hash = hash_u32(seed ^ (px.wrapping_mul(37) ^ py.wrapping_mul(91)));
                let vein = ((theta * 14.0 + r * 26.0 + cap_hash * 0.5).sin().abs().powi(10))
                    * outer
                    * 0.16;
                let sr = 236.0 / 255.0;
                let sg = (230.0 / 255.0) * (1.0 - 0.12 * outer - vein);
                let sb = (224.0 / 255.0) * (1.0 - 0.18 * outer - vein * 1.1);
                (sr, sg, sb)
            };

            rgba.push(to_u8(cr));
            rgba.push(to_u8(cg));
            rgba.push(to_u8(cb));
            rgba.push(255);
        }
    }

    encode_png_rgba8(size as usize, size as usize, &rgba)
}

/// Generate a realistic dual-shell eye (concave-iris eyeball + slightly bulged cornea)
/// facing `-Y` along with its matching 128x128 procedural iris PNG texture.
pub fn generate_eye(spec: &EyeSpec, op_id: u32) -> Result<EyeMeshes, String> {
    if !spec.radius.is_finite() || spec.radius <= 0.0 {
        return Err(format!(
            "generate_eye: radius must be finite and > 0 (got {})",
            spec.radius
        ));
    }
    let r = spec.radius;
    let iris_png = generate_iris_texture_png(spec.iris_color, spec.pupil_ratio, spec.seed)?;

    // Inner eyeball: flatten/concave the front iris dish (ny < -0.78)
    let mut eyeball = make_sphere(r, 28, 18, op_id);
    for v in &mut eyeball.verts {
        let ny = v.y / r;
        if ny < -0.78 {
            let t = smoothstep_f64(-0.78, -1.0, ny);
            v.y += 0.06 * r * t;
        }
    }
    // Frontal planar UVs centered on the -Y pole
    let inv_span = 1.0 / (2.1 * r);
    for face in &mut eyeball.faces {
        face.uvs = face
            .verts
            .iter()
            .map(|&vi| {
                let p = eyeball.verts[vi];
                let u = (0.5 + p.x * inv_span) as f32;
                let v = (0.5 - p.z * inv_span) as f32;
                [u.clamp(0.0, 1.0), v.clamp(0.0, 1.0)]
            })
            .collect();
    }
    eyeball.smooth_angle_deg = Some(75.0);

    // Outer cornea: slightly larger shell with a crisp forward bulge facing -Y
    let rc = r * 1.035;
    let mut cornea = make_sphere(rc, 24, 16, op_id);
    for v in &mut cornea.verts {
        let ny = v.y / rc;
        if ny < -0.75 {
            let t = smoothstep_f64(-0.75, -1.0, ny);
            v.y -= 0.08 * r * t;
        }
    }
    cornea.smooth_angle_deg = Some(75.0);

    Ok(EyeMeshes {
        eyeball,
        cornea,
        iris_png,
    })
}

/// Generate 6 anatomical FACS facial morph target delta arrays (length `mesh.verts.len()`):
/// `"smile"`, `"brow_furrow"`, `"blink_l"`, `"blink_r"`, `"jaw_open"`, `"sneer"`.
pub fn generate_face_blendshapes(
    mesh: &PolyMesh,
    head_center: [f64; 3],
    head_radius: f64,
) -> Vec<(String, Vec<[f32; 3]>)> {
    let n = mesh.verts.len();
    let hr = head_radius.max(1e-4);
    let inv_hr = 1.0 / hr;
    let hc = Vec3::from_array(head_center);

    let mut smile = vec![[0.0f32; 3]; n];
    let mut brow_furrow = vec![[0.0f32; 3]; n];
    let mut blink_l = vec![[0.0f32; 3]; n];
    let mut blink_r = vec![[0.0f32; 3]; n];
    let mut jaw_open = vec![[0.0f32; 3]; n];
    let mut sneer = vec![[0.0f32; 3]; n];

    let gauss = |dx: f64, dy: f64, dz: f64, sigma: f64| -> f64 {
        let d2 = dx * dx + dy * dy + dz * dz;
        (-d2 / (2.0 * sigma * sigma)).exp()
    };

    for (i, &p) in mesh.verts.iter().enumerate() {
        let rel = (p - hc) * inv_hr;
        // Face looks toward -Y
        if rel.y > 0.15 {
            continue;
        }

        // Mouth corners: smile pulls outward, up, and slightly back, with gentle cheek lift
        let wl = gauss(rel.x + 0.27, rel.y + 0.84, rel.z + 0.53, 0.24);
        let wr = gauss(rel.x - 0.27, rel.y + 0.84, rel.z + 0.53, 0.24);
        let w_smile = wl.max(wr);
        let w_cl = gauss(rel.x + 0.42, rel.y + 0.84, rel.z + 0.18, 0.24);
        let w_cr = gauss(rel.x - 0.42, rel.y + 0.84, rel.z + 0.18, 0.24);
        let w_cheek = w_cl.max(w_cr) * 0.35;
        if w_smile > 1e-4 || w_cheek > 1e-4 {
            let sx = if rel.x < 0.0 { -1.0 } else { 1.0 };
            smile[i] = [
                (0.048 * hr * sx * w_smile) as f32,
                (0.022 * hr * w_smile) as f32,
                (0.068 * hr * w_smile + 0.028 * hr * w_cheek) as f32,
            ];
        }

        // Brow furrow: pulls inner brows inward, down, and forward
        let w_bl = gauss(rel.x + 0.19, rel.y + 0.84, rel.z - 0.26, 0.22);
        let w_br = gauss(rel.x - 0.19, rel.y + 0.84, rel.z - 0.26, 0.22);
        let w_brow = w_bl.max(w_br);
        if w_brow > 1e-4 {
            let sx = if rel.x < 0.0 { 1.0 } else { -1.0 };
            brow_furrow[i] = [
                (0.032 * hr * sx * w_brow) as f32,
                (-0.028 * hr * w_brow) as f32,
                (-0.052 * hr * w_brow) as f32,
            ];
        }

        // Left / right eye blink: lowers upper lid region around each eye socket
        let w_el = gauss(rel.x + 0.32, rel.y + 0.84, rel.z - 0.12, 0.16);
        if w_el > 1e-4 {
            blink_l[i] = [
                0.0,
                (-0.010 * hr * w_el) as f32,
                (-0.082 * hr * w_el) as f32,
            ];
        }
        let w_er = gauss(rel.x - 0.32, rel.y + 0.84, rel.z - 0.12, 0.16);
        if w_er > 1e-4 {
            blink_r[i] = [
                0.0,
                (-0.010 * hr * w_er) as f32,
                (-0.082 * hr * w_er) as f32,
            ];
        }

        // Jaw open: drops lower jaw & chin down and slightly back
        let w_jaw = if rel.z < -0.53 {
            gauss(rel.x * 0.8, rel.y + 0.72, rel.z + 0.78, 0.38)
        } else {
            0.0
        };
        if w_jaw > 1e-4 {
            jaw_open[i] = [
                0.0,
                (0.032 * hr * w_jaw) as f32,
                (-0.13 * hr * w_jaw) as f32,
            ];
        }

        // Sneer: raises upper lip sides & nostrils
        let w_sn = gauss(rel.x.abs() - 0.18, rel.y + 0.90, rel.z + 0.34, 0.20);
        if w_sn > 1e-4 {
            sneer[i] = [
                0.0,
                (-0.022 * hr * w_sn) as f32,
                (0.055 * hr * w_sn) as f32,
            ];
        }
    }

    vec![
        ("smile".into(), smile),
        ("brow_furrow".into(), brow_furrow),
        ("blink_l".into(), blink_l),
        ("blink_r".into(), blink_r),
        ("jaw_open".into(), jaw_open),
        ("sneer".into(), sneer),
    ]
}

fn make_open_elliptical_cylinder(
    cx: f64,
    cy: f64,
    rx: f64,
    ry: f64,
    z0: f64,
    z1: f64,
    u_segs: usize,
    v_segs: usize,
    op_id: u32,
) -> PolyMesh {
    let mut m = PolyMesh::new();
    let mut rings = Vec::with_capacity(v_segs + 1);
    for iv in 0..=v_segs {
        let t = iv as f64 / v_segs as f64;
        let z = z0 + (z1 - z0) * t;
        let mut ring = Vec::with_capacity(u_segs);
        for iu in 0..u_segs {
            let a = 2.0 * PI * iu as f64 / u_segs as f64;
            let (sa, ca) = a.sin_cos();
            ring.push(m.add_vert(Vec3::new(cx + rx * ca, cy + ry * sa, z)));
        }
        rings.push(ring);
    }
    for iv in 0..v_segs {
        for iu in 0..u_segs {
            let j = (iu + 1) % u_segs;
            m.add_face(
                smallvec![rings[iv][iu], rings[iv][j], rings[iv + 1][j], rings[iv + 1][iu]],
                op_id,
                Some("garment"),
            );
        }
    }
    m
}

#[allow(clippy::too_many_arguments)]
fn make_collared_torso_shell(
    cx: f64,
    cy: f64,
    rx: f64,
    ry: f64,
    z0: f64,
    z_chest: f64,
    z_shoulder: f64,
    neck_rx: f64,
    neck_ry: f64,
    u_segs: usize,
    v_body: usize,
    v_yoke: usize,
    op_id: u32,
) -> PolyMesh {
    let mut m = PolyMesh::new();
    let total_v = v_body + v_yoke;
    let mut rings = Vec::with_capacity(total_v + 1);
    let approx_h = (z_shoulder - z0).max(1e-6) / 0.395;
    let cy_collar = cy + 0.005 * approx_h;

    for iv in 0..=v_body {
        let t = iv as f64 / v_body as f64;
        let z = z0 + (z_chest - z0) * t;
        let mut ring = Vec::with_capacity(u_segs);
        for iu in 0..u_segs {
            let a = 2.0 * PI * iu as f64 / u_segs as f64;
            let (sa, ca) = a.sin_cos();
            ring.push(m.add_vert(Vec3::new(cx + rx * ca, cy + ry * sa, z)));
        }
        rings.push(ring);
    }

    for iv in 1..=v_yoke {
        let ty = iv as f64 / v_yoke as f64;
        let r_x = rx + (neck_rx - rx) * ty;
        let r_y = ry + (neck_ry - ry) * ty;
        let ring_cy = cy + (cy_collar - cy) * ty;
        let z_base = z_chest + (z_shoulder - z_chest) * (ty * PI * 0.5).sin();
        let mut ring = Vec::with_capacity(u_segs);
        for iu in 0..u_segs {
            let a = 2.0 * PI * iu as f64 / u_segs as f64;
            let (sa, ca) = a.sin_cos();
            let scoop =
                -0.014 * approx_h * ty * (-sa).max(0.0) + 0.008 * approx_h * ty * sa.max(0.0);
            ring.push(m.add_vert(Vec3::new(cx + r_x * ca, ring_cy + r_y * sa, z_base + scoop)));
        }
        rings.push(ring);
    }

    for iv in 0..total_v {
        for iu in 0..u_segs {
            let j = (iu + 1) % u_segs;
            m.add_face(
                smallvec![rings[iv][iu], rings[iv][j], rings[iv + 1][j], rings[iv + 1][iu]],
                op_id,
                Some("garment"),
            );
        }
    }
    m
}

fn filter_faces_by_x(target: &PolyMesh, cx: f64, max_abs_x: f64) -> PolyMesh {
    let mut remap = vec![usize::MAX; target.verts.len()];
    let mut m = PolyMesh::new();
    for face in &target.faces {
        if face.verts.is_empty() {
            continue;
        }
        let mut avg_x = 0.0;
        for &vi in &face.verts {
            avg_x += target.verts[vi].x;
        }
        avg_x /= face.verts.len() as f64;
        if (avg_x - cx).abs() > max_abs_x {
            continue;
        }
        let mut new_verts = smallvec::SmallVec::with_capacity(face.verts.len());
        for &vi in &face.verts {
            let nv = if remap[vi] == usize::MAX {
                let idx = m.add_vert(target.verts[vi]);
                remap[vi] = idx;
                idx
            } else {
                remap[vi]
            };
            new_verts.push(nv);
        }
        m.add_face(new_verts, face.op_id, None);
    }
    if m.faces.len() < 16 {
        return target.clone();
    }
    m
}

/// Generate a contoured garment mesh fitted to `target`:
/// - `"tunic"` / `"armor"`: torso shell (`z` in `0.44..0.822` of height), shrinkwrapped + cylindrical UVs
/// - `"cloak"`: open cape sheet behind shoulders (`z` in `0.15..0.828`), planar UVs
/// - `"trousers"`: lower-body shell (`z` in `0.06..0.54`), shrinkwrapped + cylindrical UVs
pub fn generate_garment(
    target: &PolyMesh,
    kind: &str,
    offset: f64,
    thickness: f64,
    subdiv: usize,
    op_id: u32,
) -> Result<PolyMesh, String> {
    if target.verts.is_empty() || target.faces.is_empty() {
        return Err("generate_garment: target mesh is empty".into());
    }
    if !offset.is_finite() || !thickness.is_finite() || thickness < 0.0 {
        return Err("generate_garment: offset/thickness must be finite and thickness >= 0".into());
    }

    let bb = target.aabb();
    let sz = bb.size();
    let height = sz.z.max(1e-3);
    let center = bb.center();
    let sub = subdiv.clamp(8, 64);
    let kind_lc = kind.trim().to_ascii_lowercase();

    let mut mesh = match kind_lc.as_str() {
        "tunic" | "armor" => {
            let z0 = bb.min.z + 0.44 * height;
            let z_chest = bb.min.z + 0.785 * height;
            let z_shoulder = bb.min.z + 0.822 * height;
            let mut max_rx = 0.0f64;
            let mut max_ry = 0.0f64;
            let mut matched = false;
            for v in &target.verts {
                if v.z >= z0 && v.z <= z_chest {
                    let dx = (v.x - center.x).abs();
                    if dx <= 0.145 * height {
                        matched = true;
                        max_rx = max_rx.max(dx);
                        max_ry = max_ry.max((v.y - center.y).abs());
                    }
                }
            }
            let (torso_rx, torso_ry) = if matched {
                (
                    max_rx.clamp(0.06 * height, 0.16 * height),
                    max_ry.clamp(0.05 * height, 0.13 * height),
                )
            } else {
                (0.115 * height, 0.085 * height)
            };
            let torso_target = filter_faces_by_x(target, center.x, torso_rx + 0.042 * height);
            let pad = 0.022 + offset.max(0.0);
            let mut m = make_collared_torso_shell(
                center.x,
                center.y,
                torso_rx + pad,
                torso_ry + pad,
                z0,
                z_chest,
                z_shoulder,
                0.035 * height + offset.max(0.0),
                0.035 * height + offset.max(0.0),
                sub,
                (sub / 2 + 5).max(8),
                5,
                op_id,
            );
            let _ = shrinkwrap(
                &mut m,
                &torso_target,
                &ShrinkwrapOpts {
                    offset,
                    max_dist: 0.12 * height,
                    keep_above: true,
                    smooth_iters: 4,
                },
            )?;
            let _ = uv_project(
                &mut m,
                &UvProjectOpts {
                    mode: UvProjection::Cylindrical,
                    axis: 'z',
                    scale: [1.0, 1.0 / (z_shoulder - z0).max(1e-4)],
                    offset: [0.0, 0.0],
                    center: Some([center.x, center.y, 0.5 * (z0 + z_shoulder)]),
                },
            );
            m
        }
        "trousers" => {
            let z0 = bb.min.z + 0.06 * height;
            let z1 = bb.min.z + 0.54 * height;
            let mut max_rx = 0.0f64;
            let mut max_ry = 0.0f64;
            let mut matched = false;
            for v in &target.verts {
                if v.z >= z0 && v.z <= z1 {
                    let dx = (v.x - center.x).abs();
                    if dx <= 0.18 * height {
                        matched = true;
                        max_rx = max_rx.max(dx);
                        max_ry = max_ry.max((v.y - center.y).abs());
                    }
                }
            }
            let (leg_rx, leg_ry) = if matched {
                (max_rx, max_ry)
            } else {
                (0.115 * height, 0.085 * height)
            };
            let leg_target = filter_faces_by_x(target, center.x, leg_rx + 0.04 * height);
            let pad = 0.024 + offset.max(0.0);
            let mut m = make_open_elliptical_cylinder(
                center.x,
                center.y,
                leg_rx + pad,
                leg_ry + pad,
                z0,
                z1,
                sub,
                sub / 2 + 8,
                op_id,
            );
            let _ = shrinkwrap(
                &mut m,
                &leg_target,
                &ShrinkwrapOpts {
                    offset,
                    max_dist: 0.15 * height,
                    keep_above: true,
                    smooth_iters: 4,
                },
            )?;
            let _ = uv_project(
                &mut m,
                &UvProjectOpts {
                    mode: UvProjection::Cylindrical,
                    axis: 'z',
                    scale: [1.0, 1.0 / (z1 - z0).max(1e-4)],
                    offset: [0.0, 0.0],
                    center: Some([center.x, center.y, 0.5 * (z0 + z1)]),
                },
            );
            m
        }
        "cloak" => {
            let z0 = bb.min.z + 0.15 * height;
            let z1 = bb.min.z + 0.828 * height;
            let half_w = (0.128 * height).min(sz.x * 0.34).max(0.13);
            let z_shoulder = z0 + 0.55 * (z1 - z0);
            let mut torso_back_y = f64::NEG_INFINITY;
            for v in &target.verts {
                if v.z >= z_shoulder && (v.x - center.x).abs() <= 0.16 * height {
                    torso_back_y = torso_back_y.max(v.y);
                }
            }
            if !torso_back_y.is_finite() {
                torso_back_y = bb.max.y;
            }
            let back_y = torso_back_y + 0.022 + offset.max(0.0);
            let nx = sub.clamp(8, 40);
            let nz = (sub / 2 + 8).clamp(8, 40);
            let mut m = PolyMesh::new();
            let mut grid = Vec::with_capacity(nz + 1);
            for iz in 0..=nz {
                let tz = iz as f64 / nz as f64;
                let z = z0 + (z1 - z0) * tz;
                // Slightly flare the hem outward and wrap gently forward around shoulders at the top
                let width_mult = 1.0 + 0.55 * (1.0 - tz);
                let mut row = Vec::with_capacity(nx + 1);
                for ix in 0..=nx {
                    let tx = ix as f64 / nx as f64;
                    let u = tx * 2.0 - 1.0; // -1..1
                    let x = center.x + u * half_w * width_mult;
                    let curve = -0.055 * (u * u) * tz + 0.018 * (1.0 - tz);
                    let y = back_y + curve;
                    row.push(m.add_vert(Vec3::new(x, y, z)));
                }
                grid.push(row);
            }
            for iz in 0..nz {
                for ix in 0..nx {
                    m.add_face(
                        smallvec![
                            grid[iz][ix],
                            grid[iz][ix + 1],
                            grid[iz + 1][ix + 1],
                            grid[iz + 1][ix]
                        ],
                        op_id,
                        Some("cloak"),
                    );
                }
            }
            let _ = uv_project(
                &mut m,
                &UvProjectOpts {
                    mode: UvProjection::Planar,
                    axis: 'y',
                    scale: [1.0 / (2.0 * half_w).max(1e-4), 1.0 / (z1 - z0).max(1e-4)],
                    offset: [0.0, 0.0],
                    center: Some([center.x, back_y, 0.5 * (z0 + z1)]),
                },
            );
            m
        }
        other => {
            return Err(format!(
                "generate_garment: unknown garment kind '{other}' (expected tunic, armor, cloak, or trousers)"
            ));
        }
    };

    if thickness > 0.0 && kind_lc != "cloak" {
        mesh = solidify_mesh(&mesh, thickness, 1.0, false, op_id)?;
        let _ = uv_project(
            &mut mesh,
            &UvProjectOpts {
                mode: UvProjection::Cylindrical,
                axis: 'z',
                scale: [1.0, 1.0],
                offset: [0.0, 0.0],
                center: None,
            },
        );
    }
    mesh.smooth_angle_deg = Some(65.0);
    Ok(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MeshInvariants;

    #[test]
    fn humanoid_is_watertight_with_17_bones_and_sockets() {
        let mut spec = HumanoidSpec::default();
        spec.voxel = 0.045; // fast unit-test resolution
        let hum = generate_humanoid(&spec, 1).expect("humanoid should succeed");

        assert_eq!(hum.bones.len(), 17, "expected 17 anatomical bones");
        assert!(hum.body.verts.len() > 100);
        assert!(hum.body.faces.len() > 100);
        assert!(hum.left_eye_pos[0] < 0.0 && hum.right_eye_pos[0] > 0.0);
        assert!(hum.eye_radius > 0.0);

        let bb = hum.body.aabb();
        assert!(bb.min.z.abs() <= 1e-6, "feet should rest at z=0, got {}", bb.min.z);
        assert!(
            (bb.max.z - spec.height).abs() < 0.15,
            "height {} too far from {}",
            bb.max.z,
            spec.height
        );

        let inv = MeshInvariants::compute(&hum.body);
        assert!(inv.watertight, "humanoid SDF mesh should be watertight");
        assert!(inv.consistent_winding, "humanoid winding should be consistent");
        assert!(hum.brows.faces.len() >= 80, "expected >= 80 brow faces");
        assert!(hum.lashes.faces.len() >= 40, "expected >= 40 lash faces");
        assert!(hum.head_albedo_png.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));
        assert!(hum.head_orm_png.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));
    }

    #[test]
    fn eye_generates_dual_shell_and_valid_iris_png() {
        let eye = generate_eye(&EyeSpec::default(), 2).expect("eye should succeed");
        assert!(eye.eyeball.verts.len() > 50);
        assert!(eye.cornea.verts.len() > 50);
        assert!(eye.iris_png.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));
        assert!(eye.eyeball.faces.iter().all(|f| f.uvs.len() == f.verts.len()));
        let bb_in = eye.eyeball.aabb();
        let bb_out = eye.cornea.aabb();
        assert!(
            bb_out.min.y < bb_in.min.y,
            "cornea front ({}) should bulge ahead of eyeball ({})",
            bb_out.min.y,
            bb_in.min.y
        );
    }

    #[test]
    fn face_blendshapes_produce_6_nonzero_facs_targets() {
        let mut head = make_sphere(0.10, 24, 16, 3);
        let hc = [0.0, 0.0, 1.6];
        for v in &mut head.verts {
            v.z += hc[2];
        }
        let targets = generate_face_blendshapes(&head, hc, 0.10);
        assert_eq!(targets.len(), 6);
        let expected = ["smile", "brow_furrow", "blink_l", "blink_r", "jaw_open", "sneer"];
        for name in expected {
            let (_, deltas) = targets
                .iter()
                .find(|(n, _)| n == name)
                .unwrap_or_else(|| panic!("missing blendshape {name}"));
            assert_eq!(deltas.len(), head.verts.len());
            let mut nonzero = 0usize;
            for d in deltas {
                assert!(d[0].is_finite() && d[1].is_finite() && d[2].is_finite());
                if d[0] != 0.0 || d[1] != 0.0 || d[2] != 0.0 {
                    nonzero += 1;
                }
            }
            assert!(nonzero > 0, "blendshape {name} should have non-zero deltas");
        }
    }

    #[test]
    fn garment_tunic_and_cloak_valid() {
        let mut body = make_sphere(0.35, 16, 12, 4);
        for v in &mut body.verts {
            v.z = v.z * 2.5 + 0.875;
        }
        let tunic = generate_garment(&body, "tunic", 0.012, 0.006, 12, 5).expect("tunic ok");
        assert!(tunic.verts.len() > 20 && tunic.faces.len() > 20);
        assert!(tunic.faces.iter().all(|f| !f.uvs.is_empty()));

        let cloak = generate_garment(&body, "cloak", 0.01, 0.0, 10, 6).expect("cloak ok");
        assert!(cloak.verts.len() > 20 && cloak.faces.len() > 20);
        assert!(cloak.faces.iter().all(|f| f.uvs.len() == f.verts.len()));
    }

    #[test]
    fn garment_tunic_and_cloak_fit_target() {
        let mut spec = HumanoidSpec::default();
        spec.voxel = 0.045;
        let h = generate_humanoid(&spec, 7).expect("humanoid should succeed");

        let tunic = generate_garment(&h.body, "tunic", 0.012, 0.006, 16, 8).expect("tunic ok");
        assert!(tunic.verts.len() > 20 && tunic.faces.len() > 20);
        assert!(tunic.faces.iter().all(|f| !f.uvs.is_empty()));
        assert!(
            tunic.aabb().size().x < h.body.aabb().size().x * 0.65,
            "tunic width {} should be < 0.65 * body width {}",
            tunic.aabb().size().x,
            h.body.aabb().size().x
        );

        let cloak = generate_garment(&h.body, "cloak", 0.01, 0.0, 14, 9).expect("cloak ok");
        assert!(cloak.verts.len() > 20 && cloak.faces.len() > 20);
        assert!(cloak.faces.iter().all(|f| f.uvs.len() == f.verts.len()));
    }
}
