//! Bridge from the editable sculpt records to Sculta's own Z-up scene, renderer
//! and glTF exporter. One model unit is one millimetre, including camera poses.
//! The bridge does not recenter or displace authored vertices. The native glTF
//! packer may weld/split render-attribute tuples; vertex IDs live in the master.

use super::geometry::MeshPart;
use sculta_core::lighting::{LightKind, PostSettings, SceneCamera, SceneLight};
use sculta_core::lit_render::{
    render_lit_png_bytes_with_opts, LitRenderOptions, RenderEngine, RenderView,
};
use sculta_core::math::Vec3;
use sculta_core::{Material, Pivot, PolyMesh, Scene, Unit};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A registered, square, perspective analysis camera; world axes +X right,
/// +Y back, +Z up. No focus/fit is run when this record is rendered.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CameraSpec {
    pub id: String,
    pub eye_mm: [f64; 3],
    pub target_mm: [f64; 3],
    pub fov_deg: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RenderMode {
    Clay,
    /// Native display depth: near = white; min/max normalized EACH frame, not mm.
    Depth,
    /// Native raster's mesh-derived world shading normals (glTF Y-up RGB).
    Normals,
}

// All use the same registered target, distance, vertical FOV, sensor and light
// rig. The perfectly level profile/rear views preserve straight sightlines.
const DIRECTIONS: [(&str, [f64; 3]); 8] = [
    ("front", [0.0, -1.0, 0.0]),
    ("front_left", [-0.84, -1.0, 0.20]),
    ("front_right", [0.84, -1.0, 0.20]),
    ("right", [1.0, 0.0, 0.0]),
    ("rear_left", [-0.84, 1.0, 0.20]),
    ("rear", [0.0, 1.0, 0.0]),
    ("top", [0.0, 0.0, 1.0]),
    ("counter", [-0.66, -0.85, -0.38]),
];

fn renderable_mm(p: Vec3) -> bool {
    p.is_finite()
        && p.to_array()
            .iter()
            .all(|&v| ((v * 0.001) as f32).is_finite())
}

fn clay() -> Material {
    // Native RenderView::Clay uses linear RGB 0.8, zero metallic, roughness
    // 0.55. Material::color is display sRGB; export converts it back to linear.
    let gray = 1.055_f32 * 0.8_f32.powf(1.0 / 2.4) - 0.055;
    Material {
        name: "sculpt_analysis_clay".into(),
        color: [gray, gray, gray, 1.0],
        metallic: 0.0,
        roughness: 0.55,
        ..Material::default()
    }
}

fn scene_from_parts(parts: &[MeshPart]) -> Result<Scene, String> {
    if parts.is_empty() {
        return Err("sculpt needs at least one mesh part".into());
    }
    let mut names = BTreeSet::new();
    let mut scene = Scene::new();
    scene.set_unit(Unit::Millimeter);
    for part in parts {
        if part.id.trim().is_empty() || !names.insert(part.id.as_str()) {
            return Err(format!("empty or duplicate sculpt part ID {:?}", part.id));
        }
        if part.vertices_mm.is_empty() || part.triangles.is_empty() {
            return Err(format!("empty sculpt part {:?}", part.id));
        }
        let mut mesh = PolyMesh::new();
        mesh.verts.reserve(part.vertices_mm.len());
        mesh.faces.reserve(part.triangles.len());
        for &xyz in &part.vertices_mm {
            let p = Vec3::from_array(xyz);
            if !renderable_mm(p) {
                return Err(format!("non-renderable position in {:?}", part.id));
            }
            mesh.add_vert(p);
        }
        for (i, &idx) in part.triangles.iter().enumerate() {
            let [a, b, c] = idx.map(|j| j as usize);
            if [a, b, c].iter().any(|&j| j >= mesh.verts.len()) {
                return Err(format!(
                    "triangle {i} outside vertex array of {:?}",
                    part.id
                ));
            }
            let n = (mesh.verts[b] - mesh.verts[a]).cross(mesh.verts[c] - mesh.verts[a]);
            if !n.is_finite() || n.len_sq() == 0.0 {
                return Err(format!("degenerate triangle {i} in {:?}", part.id));
            }
            // No authored vertex/corner normals, texture coordinates, normal
            // maps, per-face colour or decoration. Both native consumers compute
            // their normals from the same connected triangles and crease rule.
            mesh.add_face(vec![a, b, c], 0, None);
        }
        mesh.pivot = Some(Pivot::Origin); // independent nodes, explicit world-space origin
        mesh.assign_material(clay(), None);
        scene
            .set_part(part.id.as_str(), mesh)
            .map_err(|e| e.to_string())?;
        // Scene::set_part normally fixes a globally reversed closed shell.
        // In an audit/export bridge that would conceal invalid authored geometry.
        let first = part.triangles[0].map(|v| v as usize);
        if scene.get_part(&part.id).map_err(|e| e.to_string())?.faces[0]
            .verts
            .as_slice()
            != first
        {
            return Err(format!(
                "native scene would reverse inward winding of {:?}",
                part.id
            ));
        }
    }
    Ok(scene)
}

type PackedPosition = [u32; 3];

fn position_bits(v: f32) -> u32 {
    if v == 0.0 {
        0
    } else {
        v.to_bits()
    }
}

/// Match pack_glb_primitives exactly: Z-up mm is scaled in f64, then axes
/// change and glTF POSITION is stored in f32. Never shift the world anchor.
fn glb_preflight(part: &MeshPart) -> Result<Vec<PackedPosition>, String> {
    let scale = Unit::Millimeter.meters_per_unit();
    let mut seen = HashMap::with_capacity(part.vertices_mm.len());
    let mut positions = Vec::with_capacity(part.vertices_mm.len());
    for (i, &[x, y, z]) in part.vertices_mm.iter().enumerate() {
        let p = [
            (x * scale) as f32,
            (z * scale) as f32,
            (-(y * scale)) as f32,
        ];
        if !p.iter().all(|v| v.is_finite()) {
            return Err(format!(
                "glTF f32 precision: part {:?} has non-finite vertex {i}",
                part.id
            ));
        }
        let bits = p.map(position_bits);
        if let Some(prev) = seen.insert(bits, i) {
            return Err(format!(
                "glTF f32 precision: vertices {prev} and {i} of {:?} collapse to the same metre position",
                part.id
            ));
        }
        positions.push(bits);
    }
    let point = |i: u32| {
        positions
            .get(i as usize)
            .map(|p| Vec3::from_array(p.map(|v| f64::from(f32::from_bits(v)))))
    };
    for (i, &[a, b, c]) in part.triangles.iter().enumerate() {
        let (Some(a), Some(b), Some(c)) = (point(a), point(b), point(c)) else {
            return Err(format!(
                "triangle {i} outside vertex array of {:?}",
                part.id
            ));
        };
        // Evaluate the predicate on the rounded coordinates in f64 so the test
        // is about the exported geometry, not f32 area arithmetic underflow.
        if (b - a).cross(c - a).len_sq() == 0.0 {
            return Err(format!(
                "glTF f32 precision: triangle {i} of {:?} is degenerate after metre conversion",
                part.id
            ));
        }
    }
    Ok(positions)
}

fn read_glb_word(bytes: &[u8], start: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(start..)?.get(..4)?.try_into().ok()?,
    ))
}

fn native_glb_chunks(bytes: &[u8]) -> Option<(Value, &[u8])> {
    const MAX_METADATA: usize = 2 * 1024 * 1024;
    if bytes.get(..4)? != b"glTF"
        || read_glb_word(bytes, 4)? != 2
        || read_glb_word(bytes, 8)? as usize != bytes.len()
        || bytes.get(16..20)? != b"JSON"
    {
        return None;
    }
    let len = read_glb_word(bytes, 12)? as usize;
    if len > MAX_METADATA {
        return None;
    }
    let payload = bytes.get(20..)?;
    let json = payload.get(..len)?;
    let bin_chunk = payload.get(len..)?;
    if bin_chunk.get(4..8)? != b"BIN\0" {
        return None;
    }
    let bin = bin_chunk.get(8..)?;
    if read_glb_word(bin_chunk, 0)? as usize != bin.len() {
        return None;
    }
    Some((serde_json::from_slice(json).ok()?, bin))
}

fn uint(value: &Value) -> Option<usize> {
    usize::try_from(value.as_u64()?).ok()
}

/// Only the tightly packed accessors produced by the native writer are
/// expected. Require view/accessor spans to lie inside the actual BIN chunk.
fn binslice<'a>(root: &Value, bin: &'a [u8], acc: &Value, width: usize) -> Option<&'a [u8]> {
    let view = root["bufferViews"].get(uint(&acc["bufferView"])?)?;
    if uint(&view["buffer"])? != 0 || !view["byteStride"].is_null() || !acc["sparse"].is_null() {
        return None;
    }
    let view_len = uint(&view["byteLength"])?;
    let view_off = if view["byteOffset"].is_null() {
        0
    } else {
        uint(&view["byteOffset"])?
    };
    let acc_off = if acc["byteOffset"].is_null() {
        0
    } else {
        uint(&acc["byteOffset"])?
    };
    let n = uint(&acc["count"])?.checked_mul(width)?;
    let view_bytes = bin.get(view_off..)?.get(..view_len)?;
    view_bytes.get(acc_off..)?.get(..n)
}

/// The native writer also welds a grid over the f32 positions and can drop a
/// triangle even when f32 coordinates are distinct. Reconcile the output with
/// every named authored part, not only the GLB payload's header or total count.
fn verify_packed_glb(
    bytes: &[u8],
    parts: &[MeshPart],
    positions: &[Vec<PackedPosition>],
) -> Result<(), String> {
    let bad = || "native sculpt GLB failed indexed geometry verification".to_owned();
    let (root, bin) = native_glb_chunks(bytes).ok_or_else(bad)?;
    let nodes = root["nodes"].as_array().ok_or_else(bad)?;
    if nodes.len() != parts.len() || root["meshes"].as_array().ok_or_else(bad)?.len() != parts.len()
    {
        return Err("native sculpt GLB changed the number of authored mesh parts".into());
    }
    let mut expected: BTreeMap<_, _> = parts
        .iter()
        .zip(positions)
        .map(|(part, pos)| (part.id.as_str(), (part, pos)))
        .collect();
    for node in nodes {
        let (part, pos) = expected
            .remove(node["name"].as_str().ok_or_else(bad)?)
            .ok_or_else(bad)?;
        // These ungrouped, origin-pivot nodes must be exported in world space.
        if ["translation", "rotation", "scale", "matrix"]
            .iter()
            .any(|k| !node[*k].is_null())
        {
            return Err(format!(
                "native sculpt GLB moved the origin of {:?}",
                part.id
            ));
        }
        let mesh = root["meshes"]
            .get(uint(&node["mesh"]).ok_or_else(bad)?)
            .ok_or_else(bad)?;
        let [primitive] = mesh["primitives"].as_array().ok_or_else(bad)?.as_slice() else {
            return Err(bad()); // One controlled clay material per part.
        };
        if primitive["mode"].as_u64() != Some(4) {
            return Err(bad());
        }
        let acc = |i: &Value| root["accessors"].get(uint(i)?);
        let elements = acc(&primitive["indices"]).ok_or_else(bad)?;
        let xyz = acc(&primitive["attributes"]["POSITION"]).ok_or_else(bad)?;
        let count = uint(&elements["count"]).ok_or_else(bad)?;
        if count % 3 != 0 || count / 3 != part.triangles.len() {
            return Err(format!("native sculpt GLB changed the triangle count of {:?}: expected {}, exported {count} indices", part.id, part.triangles.len()));
        }
        let width = match elements["componentType"].as_u64() {
            Some(5123) => 2,
            Some(5125) => 4,
            _ => return Err(bad()),
        };
        if elements["type"] != "SCALAR"
            || xyz["componentType"].as_u64() != Some(5126)
            || xyz["type"] != "VEC3"
        {
            return Err(bad());
        }
        let elements = binslice(&root, bin, elements, width).ok_or_else(bad)?;
        let xyz = binslice(&root, bin, xyz, 12).ok_or_else(bad)?;
        // Single-material triangular parts emit corners in authored order.
        // Compare dereferenced coordinates, never the writer's welded indices.
        for (corner, (&source, packed)) in part
            .triangles
            .iter()
            .flatten()
            .zip(elements.chunks_exact(width))
            .enumerate()
        {
            let mut index = [0u8; 4];
            index[..width].copy_from_slice(packed);
            let off = (u32::from_le_bytes(index) as usize)
                .checked_mul(12)
                .ok_or_else(bad)?;
            let xyz = xyz.get(off..).and_then(|s| s.get(..12)).ok_or_else(bad)?;
            let read =
                |offset| read_glb_word(xyz, offset).map(|v| position_bits(f32::from_bits(v)));
            let actual = [
                read(0).ok_or_else(bad)?,
                read(4).ok_or_else(bad)?,
                read(8).ok_or_else(bad)?,
            ];
            if Some(&actual) != pos.get(source as usize) {
                return Err(format!(
                    "native sculpt GLB changed triangle {} of {:?} during position packing",
                    corner / 3,
                    part.id
                ));
            }
        }
    }
    Ok(())
}

/// Native Sculta glTF 2.0 writer: Y-up, positions in metres. Reject lossy
/// packing before publishing; successful bytes come unchanged from Sculta.
pub(crate) fn glb(parts: &[MeshPart]) -> Result<Vec<u8>, String> {
    let scene = scene_from_parts(parts)?;
    let positions = parts
        .iter()
        .map(glb_preflight)
        .collect::<Result<Vec<_>, _>>()?;
    let bytes = scene
        .export_scene_glb_bytes(true)
        .map_err(|e| e.to_string())?;
    verify_packed_glb(&bytes, parts, &positions)?;
    Ok(bytes)
}

fn frame_basis(out: Vec3) -> (Vec3, Vec3) {
    let forward = -out;
    // Match sculta-render's Y-up pole fallback (glTF +Z = model -Y).
    let up_hint = if forward.z.abs() < 0.999 {
        Vec3::Z
    } else {
        -Vec3::Y
    };
    let right = forward.cross(up_hint).normalized();
    (right, right.cross(forward))
}

/// Register the analysis rig ONCE from the baseline. Persist these records in
/// the document and pass them unchanged to every retake; never call this to fit
/// the candidate of a comparison. A common distance also fixes scale between
/// the eight contacts. Exact perspective fit leaves a margin on every side.
pub(crate) fn default_views(parts: &[MeshPart]) -> Result<Vec<CameraSpec>, String> {
    let mut lo = Vec3::splat(f64::INFINITY);
    let mut hi = Vec3::splat(f64::NEG_INFINITY);
    for xyz in parts.iter().flat_map(|p| &p.vertices_mm) {
        let p = Vec3::from_array(*xyz);
        if !renderable_mm(p) {
            return Err("non-finite or out-of-range camera registration geometry".into());
        }
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let target = (lo + hi) * 0.5;
    if !renderable_mm(target) || (hi - lo).len() <= 1e-6 {
        return Err("cannot register cameras on an empty or collapsed sculpt".into());
    }
    let fov_deg = 32.0_f64;
    let limit = 0.86 * (0.5 * fov_deg.to_radians()).tan();
    let mut dist = 1.0_f64; // mm; also keeps submillimetre work away from the near plane
    for (_, xyz) in DIRECTIONS {
        let out = Vec3::from_array(xyz).normalized();
        let (right, up) = frame_basis(out);
        for xyz in parts.iter().flat_map(|p| &p.vertices_mm) {
            let v = Vec3::from_array(*xyz) - target;
            let span = v.dot(right).abs().max(v.dot(up).abs());
            dist = dist.max(v.dot(out) + span / limit + 0.1);
        }
    }
    DIRECTIONS
        .iter()
        .map(|&(id, xyz)| {
            let eye = target + Vec3::from_array(xyz).normalized() * dist;
            let view = CameraSpec {
                id: id.into(),
                eye_mm: eye.to_array(),
                target_mm: target.to_array(),
                fov_deg,
            };
            camera_setup(&view)?;
            Ok(view)
        })
        .collect()
}

fn camera_setup(spec: &CameraSpec) -> Result<(SceneCamera, Vec3), String> {
    let eye = Vec3::from_array(spec.eye_mm);
    let target = Vec3::from_array(spec.target_mm);
    let d = eye - target;
    if !renderable_mm(eye)
        || !renderable_mm(target)
        || !spec.fov_deg.is_finite()
        || !(1.0..=170.0).contains(&spec.fov_deg)
        || d.len() < 0.1
        || !d.len().is_finite()
        || (eye * 0.001).to_f32_array() == (target * 0.001).to_f32_array()
    {
        return Err(format!("invalid sculpt camera {:?}: need finite separated poses and vertical FOV 1..=170 degrees", spec.id));
    }
    // The native raster internally clamps near to 0.0001 m. These clip planes
    // are a function only of the registered camera, never of candidate bounds.
    let near = (d.len() / 100_000.0).max(0.1);
    let far = (d.len() * 100.0).max(1000.0);
    let camera = SceneCamera {
        eye,
        target,
        fov_deg: spec.fov_deg,
        aspect: Some(1.0),
        near,
        far: Some(far),
    };
    Ok((camera, d.normalized()))
}

/// Pure render for a supplied pose. No automatic camera, geometry-dependent
/// lighting, floor plane, texture, bump, displacement, SSAO or faked contact ink.
pub(crate) fn render(
    parts: &[MeshPart],
    camera: &CameraSpec,
    size: usize,
    mode: RenderMode,
) -> Result<Vec<u8>, String> {
    check_size(size)?;
    let pose = camera_setup(camera)?;
    let mut scene = scene_from_parts(parts)?;
    render_scene(&mut scene, pose, size, mode)
}

/// Render a registered contact sheet's constituent frames in the supplied order.
/// Build and validate Sculta mesh topology/invariants only once, rather than
/// once per camera. Each frame resets every piece of camera-dependent state.
pub(crate) fn render_many(
    parts: &[MeshPart],
    cameras: &[CameraSpec],
    size: usize,
    mode: RenderMode,
) -> Result<Vec<Vec<u8>>, String> {
    if cameras.is_empty() || cameras.len() > DIRECTIONS.len() {
        return Err("sculpt gallery requires 1..=8 registered cameras".into());
    }
    if let [camera] = cameras {
        return render(parts, camera, size, mode).map(|frame| vec![frame]);
    }
    check_size(size)?;
    let poses: Vec<_> = cameras.iter().map(camera_setup).collect::<Result<_, _>>()?;
    let mut scene = scene_from_parts(parts)?;
    poses
        .into_iter()
        .map(|pose| render_scene(&mut scene, pose, size, mode))
        .collect()
}

fn check_size(size: usize) -> Result<(), String> {
    // Fixed 1x sampling avoids excessive supersampled CPU buffers on light machines.
    if !(1..=1536).contains(&size) {
        return Err("sculpt render dimension must be in 1..=1536".into());
    }
    Ok(())
}

fn render_scene(
    scene: &mut Scene,
    (camera, out): (SceneCamera, Vec3),
    size: usize,
    mode: RenderMode,
) -> Result<Vec<u8>, String> {
    scene.lighting.camera = Some(camera);
    scene.lighting.post = Some(PostSettings {
        ao: 0.0,
        ..PostSettings::default()
    });
    let (right, up) = frame_basis(out);
    // Camera-relative directional key/fill. No adaptive exposure, sky, shadows
    // or post filters: differences seen outside an edit cannot be caused by an
    // auto-fit shadow atlas, percentile exposure or a changed light direction.
    for (id, to_light, intensity) in [
        ("sculpt_key", out * 0.64 - right * 0.78 + up * 0.88, 2.55),
        ("sculpt_fill", out * 0.65 + right * 0.90 + up * 0.12, 0.68),
    ] {
        scene.lighting.set_light(SceneLight {
            name: id.into(),
            kind: LightKind::Sun,
            at: Vec3::ZERO,
            dir: -to_light.normalized(),
            color: [1.0; 3],
            intensity,
            range: None,
        });
    }
    let view = match mode {
        RenderMode::Clay => RenderView::Clay,
        RenderMode::Depth => RenderView::Depth,
        RenderMode::Normals => RenderView::Normals,
    };
    let opts = LitRenderOptions {
        engine: RenderEngine::Raster,
        view,
        samples: 1,
        denoise: false,
        clay_override: mode == RenderMode::Clay,
        film_transparent: false,
    };
    render_lit_png_bytes_with_opts(scene, size, size, 1, false, 0.0, opts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sculta_tex::png::decode_png;

    fn tetra(name: &str, x: f64) -> MeshPart {
        MeshPart {
            id: name.into(),
            vertices_mm: vec![
                [x, -64., 86.],
                [x + 40., -64., 86.],
                [x, -14., 86.],
                [x, -64., 116.],
            ],
            triangles: vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]],
            features: Vec::new(),
        }
    }

    #[test]
    fn native_glb_is_metre_y_up_and_imports_back_to_world_mm() -> Result<(), String> {
        let parts = [tetra("left", 15.), tetra("right", 82.)];
        let bytes = glb(&parts)?;
        assert_eq!(&bytes[..4], b"glTF");
        let u32_at = |start| u32::from_le_bytes(bytes[start..start + 4].try_into().expect("u32"));
        assert_eq!(u32_at(4), 2);
        assert_eq!(u32_at(8) as usize, bytes.len());
        assert_eq!(&bytes[16..20], b"JSON");
        let json: serde_json::Value = serde_json::from_slice(&bytes[20..20 + u32_at(12) as usize])
            .map_err(|e| e.to_string())?;
        assert_eq!(json["nodes"].as_array().expect("nodes").len(), 2);
        assert_eq!(json["meshes"].as_array().expect("meshes").len(), 2);
        assert_eq!(json["materials"].as_array().expect("clay").len(), 1);
        for unused in ["images", "textures", "cameras", "animations", "skins"] {
            assert!(json[unused].is_null(), "unexpected {unused}");
        }
        for (i, part) in parts.iter().enumerate() {
            assert_eq!(json["nodes"][i]["name"].as_str(), Some(part.id.as_str()));
            let prim = &json["meshes"][i]["primitives"][0];
            let attrs = prim["attributes"].as_object().expect("attributes");
            assert!(attrs.contains_key("NORMAL") && attrs.contains_key("POSITION"));
            assert!(attrs.get("TEXCOORD_0").is_none() && attrs.get("COLOR_0").is_none());
            let ai = attrs["POSITION"].as_u64().expect("position accessor") as usize;
            let min = &json["accessors"][ai]["min"];
            let min_mm = [part.vertices_mm[0][0], 86.0, 14.0];
            for axis in 0..3 {
                assert!(
                    (1000. * min[axis].as_f64().expect("bound") - min_mm[axis]).abs() < 0.00005
                );
            }
        }

        let mut loaded = Scene::new();
        loaded.set_unit(Unit::Millimeter);
        loaded.insert_asset("verified.glb", bytes);
        let imported = loaded.load_glb_parts("verified.glb", Some(true))?;
        assert_eq!(imported.len(), 2);
        for part in &parts {
            let (_, m) = imported
                .iter()
                .find(|(n, _)| n == &part.id)
                .expect("native part preserved");
            assert_eq!(m.faces.len(), 4);
            for &p in &part.vertices_mm {
                let p = Vec3::from_array(p);
                assert!(
                    m.verts.iter().any(|v| (*v - p).len() < 0.00005),
                    "lost {p:?}"
                );
            }
            assert!((m.signed_volume() - 10_000.).abs() < 0.01);
        }
        Ok(())
    }

    #[test]
    fn eight_registered_poses_and_fov_are_roundtrip_safe() -> Result<(), String> {
        let views = default_views(&[tetra("base", 15.)])?;
        assert_eq!(views.len(), DIRECTIONS.len());
        let rt: Vec<CameraSpec> =
            serde_json::from_slice(&serde_json::to_vec(&views).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        assert_eq!(views, rt);
        let center = Vec3::new(35., -39., 101.);
        let d = (Vec3::from_array(views[0].eye_mm) - center).len();
        for (v, (id, dir)) in views.iter().zip(DIRECTIONS) {
            assert_eq!(v.id, id);
            assert_eq!(v.target_mm, center.to_array());
            let delta = Vec3::from_array(v.eye_mm) - center;
            assert!((delta.len() - d).abs() < 1e-8);
            assert!(delta.normalized().dot(Vec3::from_array(dir).normalized()) > 1.0 - 1e-10);
        }
        let mut inject = serde_json::to_value(&views[0]).map_err(|e| e.to_string())?;
        inject["autofit"] = serde_json::json!(true);
        assert!(serde_json::from_value::<CameraSpec>(inject).is_err());
        Ok(())
    }

    #[test]
    fn real_raster_aovs_share_coverage_and_locked_camera_does_not_follow_an_edit(
    ) -> Result<(), String> {
        let parts = [tetra("base", 15.)];
        let rig = default_views(&parts)?;
        let cam = &rig[0];
        let n = |p: &[MeshPart], mode| {
            let bytes = render(p, cam, 96, mode)?;
            decode_png(&bytes, 96 * 96).map_err(|e| e.to_string())
        };
        let normals = n(&parts, RenderMode::Normals)?;
        let depth = n(&parts, RenderMode::Depth)?;
        let clay_1 = render(&parts, cam, 96, RenderMode::Clay)?;
        let clay_2 = render(&parts, cam, 96, RenderMode::Clay)?;
        assert_eq!(
            clay_1, clay_2,
            "registered native render must be repeatable"
        );
        let clay = decode_png(&clay_1, 96 * 96).map_err(|e| e.to_string())?;
        assert_eq!((clay.width, clay.height), (96, 96));
        let mut xs = Vec::new();
        let mut front_normals = 0;
        let mut material = Vec::new();
        for (i, ((n, d), c)) in normals
            .data
            .chunks_exact(4)
            .zip(depth.data.chunks_exact(4))
            .zip(clay.data.chunks_exact(4))
            .enumerate()
        {
            let visible = n != [18, 20, 26, 255];
            assert_eq!(visible, d != [10, 12, 16, 255]);
            if visible {
                xs.push(i % 96);
                assert!(d[0] == d[1] && d[1] == d[2]);
                // Authored -Y front face maps to +Z in native raster's glTF Y-up world.
                if n[0].abs_diff(128) <= 1 && n[1].abs_diff(128) <= 1 && n[2] >= 254 {
                    front_normals += 1;
                }
                material.push(c[0]);
            }
        }
        assert!(xs.len() > 300 && xs.len() < 96 * 96 / 2);
        assert!(front_normals > 300);
        assert!(material.iter().copied().max().expect("foreground") > 90);
        // Translate geometry only: fixed-camera centroid moves right, not to frame centre.
        let moved = n(&[tetra("base", 24.)], RenderMode::Normals)?;
        let xs_after: Vec<_> = moved
            .data
            .chunks_exact(4)
            .enumerate()
            .filter_map(|(i, px)| (px != [18, 20, 26, 255]).then_some(i % 96))
            .collect();
        let mean = |s: &[usize]| s.iter().sum::<usize>() as f64 / s.len() as f64;
        assert!(mean(&xs_after) > mean(&xs) + 5.0);
        Ok(())
    }

    #[test]
    fn gallery_is_byte_identical_to_fresh_scene_renders_in_input_order() -> Result<(), String> {
        let parts = [tetra("base", 15.)];
        let rig = default_views(&parts)?;
        let repeat = [rig[4].clone(), rig[2].clone(), rig[4].clone()];
        for mode in [RenderMode::Clay, RenderMode::Depth, RenderMode::Normals] {
            let batch = render_many(&parts, &repeat, 64, mode)?;
            let individual: Vec<_> = repeat
                .iter()
                .map(|cam| render(&parts, cam, 64, mode))
                .collect::<Result<_, _>>()?;
            assert_eq!(batch, individual);
            assert_ne!(batch[0], batch[1], "camera did not move");
            assert_eq!(
                batch[0], batch[2],
                "revisiting the camera changed its light"
            );
        }
        Ok(())
    }

    #[test]
    fn metre_f32_precision_gate_rejects_offset_shim_and_preserves_exact_native_bytes(
    ) -> Result<(), String> {
        // Same core dimensions as the independently reproduced precision-boundary
        // fixture. Test the identical solid near the world origin and at +90 m.
        let mut shim = MeshPart {
            id: "shim".into(),
            vertices_mm: vec![
                [-10., -10., 0.],
                [10., -10., 0.],
                [10., 10., 0.],
                [-10., 10., 0.],
                [-10., -10., 0.001],
                [10., -10., 0.001],
                [10., 10., 0.001],
                [-10., 10., 0.001],
            ],
            triangles: vec![
                [0, 2, 1],
                [0, 3, 2],
                [4, 5, 6],
                [4, 6, 7],
                [0, 1, 5],
                [0, 5, 4],
                [1, 2, 6],
                [1, 6, 5],
                [2, 3, 7],
                [2, 7, 6],
                [3, 0, 4],
                [3, 4, 7],
            ],
            features: Vec::new(),
        };
        let original = |parts: &[MeshPart]| {
            scene_from_parts(parts)?
                .export_scene_glb_bytes(true)
                .map_err(|e| e.to_string())
        };
        let normal = std::slice::from_ref(&shim);
        assert_eq!(glb(normal)?, original(normal)?);
        for p in &mut shim.vertices_mm {
            p[2] += 90_000.;
        }
        let sr = std::slice::from_ref(&shim);
        let scene = scene_from_parts(sr)?;
        assert!(
            scene
                .get_invariants("shim")
                .map_err(|e| e.to_string())?
                .watertight
        );
        let err = glb(sr).expect_err("high-offset layers must not collapse");
        assert!(
            err.contains("glTF f32 precision") && err.contains("same metre position"),
            "{err}"
        );
        Ok(())
    }

    #[test]
    fn metre_f32_gate_checks_collinearity_and_native_weld_drops() -> Result<(), String> {
        let mut tiny = MeshPart {
            id: "tiny".into(),
            vertices_mm: vec![
                [0., 0., 0.],
                [0.000_000_001, 0., 0.],
                [0., 0.000_000_001, 0.],
                [10.0, 0., -1.],
                [0., 10., -1.],
            ],
            // One tiny upward triangle passes the f32 position test but all its
            // render vertex keys can weld at the native exporter's 1e-9 m grid.
            triangles: vec![[0, 1, 2], [0, 3, 4]],
            features: Vec::new(),
        };
        let sr = std::slice::from_ref(&tiny);
        assert!(glb_preflight(&tiny).is_ok());
        let err = glb(sr).expect_err("welded native triangles must be rejected");
        assert!(err.contains("triangle count"), "{err}");

        // Three surviving distinct vertices, but the third vertex's rounding
        // erases the only departure from the line joining the other two.
        tiny.vertices_mm = vec![[0., 90_000., 0.], [1., 90_000., 0.], [2., 90_000.001, 0.]];
        tiny.triangles = vec![[0, 1, 2]];
        let err =
            glb_preflight(&tiny).expect_err("a nonzero f64 face collapses in the stored geometry");
        assert!(err.contains("degenerate"), "{err}");

        tiny.vertices_mm.push([-0., 90_000., -0.]);
        let err =
            glb_preflight(&tiny).expect_err("signed zero must not evade coincident-position check");
        assert!(err.contains("same metre position"), "{err}");
        Ok(())
    }

    #[test]
    fn native_bridge_rejects_invalid_topology_and_cameras() {
        let mut bad = tetra("bad", 15.);
        bad.triangles[0][2] = 100;
        assert!(glb(&[bad]).is_err());
        let mut inward = tetra("bad", 15.);
        for tri in &mut inward.triangles {
            tri.swap(1, 2);
        }
        assert!(glb(&[inward]).is_err());
        assert!(glb(&[tetra("dup", 0.), tetra("dup", 2.)]).is_err());
        assert!(default_views(&[]).is_err());
        let mut bad_camera = CameraSpec {
            id: "bad".into(),
            eye_mm: [0.; 3],
            target_mm: [0.; 3],
            fov_deg: 32.,
        };
        assert!(camera_setup(&bad_camera).is_err());
        bad_camera.eye_mm[1] = -50.;
        bad_camera.fov_deg = f64::NAN;
        assert!(camera_setup(&bad_camera).is_err());
    }
}
