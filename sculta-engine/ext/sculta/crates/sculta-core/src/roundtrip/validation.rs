//! Structural and typed-reference validation for the bounded interchange profile.
//! Keep opaque glTF extras, but reject data whose meaning depends on an extension
//! or on inputs absent from the native graph/arena.

use super::{
    align4, arena_add, array, as_array, as_usize, field_error, field_path, object, optional_bool,
    optional_str, optional_usize, required_array, required_str, required_usize, Accessor,
    Component, Document, Result, Shape, MAX_LANES, MAX_OBJECTS,
};
use serde_json::{Map, Value};
use std::collections::HashSet;

const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;
const MAX_IMAGE_PIXELS: u64 = 8_388_608;
const MAX_TOTAL_IMAGE_PIXELS: u64 = 33_554_432;
const MAX_IMAGE_SIDE: u32 = 8192;
const MAX_ASSOCIATION_WORK: usize = 48_000_000;
const QUAT_EPSILON: f64 = 0.001;
// glTF base directions are unit vectors; allow ordinary FLOAT exporter roundoff.
const VERTEX_DIRECTION_EPSILON: f64 = 0.001;

pub(super) fn extensions_root(root: &Map<String, Value>) -> Result<()> {
    for field in ["extensionsRequired", "extensionsUsed"] {
        let list = array(root, field, "/")?;
        if let Some(first) = list.first() {
            let name = first
                .as_str()
                .ok_or_else(|| format!("/{field}/0: expected extension name"))?;
            return Err(format!(
                "/{field}/0: extension {name:?} is unsupported by the embedded-core profile"
            ));
        }
    }
    extensions(root, "/")
}

fn extensions(obj: &Map<String, Value>, path: &str) -> Result<()> {
    if let Some(v) = obj.get("extensions") {
        let ext_path = field_path(path, "extensions");
        if let Some(name) = object(v, &ext_path)?.keys().next() {
            return Err(format!("{ext_path}/{name}: unsupported extension {name:?}"));
        }
    }
    Ok(())
}

fn fields(obj: &Map<String, Value>, path: &str, supported: &[&str]) -> Result<()> {
    extensions(obj, path)?;
    optional_str(obj, "name", path)?;
    for key in obj.keys() {
        if !matches!(key.as_str(), "name" | "extras" | "extensions")
            && !supported.contains(&key.as_str())
        {
            return Err(field_error(path, key, "unknown or unsupported core field"));
        }
    }
    Ok(())
}

pub(super) fn source_vertex_alignment(
    root: &Map<String, Value>,
    ranges: &[(usize, usize)],
) -> Result<()> {
    let accessors = array(root, "accessors", "/")?;
    let check = |a: &Value, path: &str| -> Result<()> {
        let id = reference(a, path, accessors.len())?;
        let a_path = format!("/accessors/{id}");
        let meta = object(&accessors[id], &a_path)?;
        let view = ref_required(meta, "bufferView", &a_path, ranges.len())?;
        let offset = optional_usize(meta, "byteOffset", &a_path)?.unwrap_or(0);
        if ranges[view].0 % 4 != 0 || offset % 4 != 0 {
            return Err(format!(
                "{path}: vertex accessor byteOffset/source placement must be 4-byte aligned"
            ));
        }
        Ok(())
    };
    for (m, mesh) in array(root, "meshes", "/")?.iter().enumerate() {
        let m_path = format!("/meshes/{m}");
        for (p, primitive) in required_array(object(mesh, &m_path)?, "primitives", &m_path)?
            .iter()
            .enumerate()
        {
            let p_path = format!("{m_path}/primitives/{p}");
            let p = object(primitive, &p_path)?;
            if let Some(attrs) = p.get("attributes") {
                let path = field_path(&p_path, "attributes");
                for (name, a) in object(attrs, &path)? {
                    check(a, &field_path(&path, name))?;
                }
            }
            for (t, target) in array(p, "targets", &p_path)?.iter().enumerate() {
                let path = format!("{p_path}/targets/{t}");
                for (name, a) in object(target, &path)? {
                    check(a, &field_path(&path, name))?;
                }
            }
        }
    }
    Ok(())
}

pub(super) fn graph(doc: &Document) -> Result<()> {
    let root = object(&doc.root, "/")?;
    extensions_root(root)?;
    fields(
        root,
        "/",
        &[
            "asset",
            "scene",
            "scenes",
            "nodes",
            "cameras",
            "meshes",
            "materials",
            "accessors",
            "bufferViews",
            "buffers",
            "images",
            "samplers",
            "textures",
            "skins",
            "animations",
            "extensionsUsed",
            "extensionsRequired",
        ],
    )?;
    let asset = required_object(root, "asset", "/")?;
    fields(
        asset,
        "/asset",
        &["version", "minVersion", "generator", "copyright"],
    )?;
    if required_str(asset, "version", "/asset")? != "2.0" {
        return Err("/asset/version: only glTF 2.0 is supported".into());
    }
    if let Some(v) = optional_str(asset, "minVersion", "/asset")? {
        if v != "2.0" {
            return Err("/asset/minVersion: only glTF 2.0 is supported".into());
        }
    }
    optional_str(asset, "generator", "/asset")?;
    optional_str(asset, "copyright", "/asset")?;

    let buffers = required_array(root, "buffers", "/")?;
    if buffers.len() != 1 {
        return Err("/buffers: expected exactly one native embedded buffer".into());
    }
    let buffer = object(&buffers[0], "/buffers/0")?;
    if buffer.contains_key("uri") {
        return Err("/buffers/0/uri: external/data URI buffer resources are unsupported".into());
    }
    fields(buffer, "/buffers/0", &["byteLength"])?;

    let views = required_array(root, "bufferViews", "/")?;
    if views.len() != doc.views.len() || views.is_empty() {
        return Err("/bufferViews: graph/arena count mismatch or no embedded buffers".into());
    }
    let mut total = 0;
    let mut repacked = 0;
    let mut slots = Vec::with_capacity(views.len());
    for (id, value) in views.iter().enumerate() {
        let path = format!("/bufferViews/{id}");
        let view = object(value, &path)?;
        fields(
            view,
            &path,
            &["buffer", "byteLength", "byteStride", "target"],
        )?;
        if required_usize(view, "buffer", &path)? != 0 {
            return Err(format!("{path}/buffer: must reference buffer 0"));
        }
        let n = required_usize(view, "byteLength", &path)?;
        if n == 0 || n != doc.views[id].len() {
            return Err(format!(
                "{path}/byteLength: does not match nonempty logical payload"
            ));
        }
        total = arena_add(total, n)?;
        repacked = arena_add(repacked, align4(n))?;
        let stride = optional_usize(view, "byteStride", &path)?;
        if stride.is_some_and(|s| !(4..=252).contains(&s) || s % 4 != 0) {
            return Err(format!(
                "{path}/byteStride: expected a multiple of four in 4..=252"
            ));
        }
        let target = optional_usize(view, "target", &path)?;
        if target.is_some_and(|t| !matches!(t, 34962 | 34963)) {
            return Err(format!("{path}/target: unsupported buffer target"));
        }
        if target == Some(34963) && stride.is_some() {
            return Err(format!(
                "{path}/byteStride: index buffer cannot have vertex byteStride"
            ));
        }
        slots.push(Slot {
            stride,
            target,
            role: None,
            vertex_accessor: None,
        });
    }
    if required_usize(buffer, "byteLength", "/buffers/0")? != total {
        return Err("/buffers/0/byteLength: does not match logical view arena".into());
    }

    let accessors = array(root, "accessors", "/")?;
    let mut typed = Vec::with_capacity(accessors.len());
    let mut actual = Vec::with_capacity(accessors.len());
    let mut work: usize = 0;
    for id in 0..accessors.len() {
        let a = doc.accessor(id)?;
        fields(
            a.metadata,
            &a.path(),
            &[
                "bufferView",
                "byteOffset",
                "componentType",
                "normalized",
                "count",
                "type",
                "min",
                "max",
            ],
        )?;
        work = work
            .checked_add(a.count * a.shape.lanes())
            .filter(|&n| n <= MAX_LANES)
            .ok_or_else(|| "/accessors: aggregate decoded lane budget exceeded".to_owned())?;
        actual.push(accessor_bounds(a)?);
        typed.push(a);
    }

    let mut v = Validation {
        slots,
        typed,
        actual,
        work: 0,
        directions: HashSet::new(),
    };
    let materials = v.images_and_materials(doc, root)?;
    let meshes = v.meshes(root, &materials)?;
    let camera_count = cameras(root)?;
    let forest = graph_nodes(root, &meshes, camera_count)?;
    v.skins(root, &forest, &meshes)?;
    v.animations(root, &forest, &meshes)
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum Role {
    Vertex,
    Index,
    Image,
    BindMatrix,
    Animation,
}

struct Slot {
    stride: Option<usize>,
    target: Option<usize>,
    role: Option<Role>,
    vertex_accessor: Option<usize>,
}

struct Bounds {
    min: [f64; 16],
    max: [f64; 16],
}

fn accessor_bounds(a: Accessor<'_>) -> Result<Bounds> {
    let lanes = a.shape.lanes();
    let mut min = [f64::INFINITY; 16];
    let mut max = [f64::NEG_INFINITY; 16];
    for i in 0..a.count {
        for k in 0..lanes {
            let v = a.raw(i, k);
            if !v.is_finite() {
                return Err(format!(
                    "{}: nonfinite FLOAT at record {i}, component {k}",
                    a.path()
                ));
            }
            min[k] = min[k].min(v);
            max[k] = max[k].max(v);
        }
    }
    for (field, result) in [("min", &min[..lanes]), ("max", &max[..lanes])] {
        if let Some(raw) = a.metadata.get(field) {
            let base = field_path(&a.path(), field);
            let provided = as_array(raw, &base)?;
            if provided.len() != lanes {
                return Err(format!("{base}: expected {lanes} components"));
            }
            for (k, (provided, &expected)) in provided.iter().zip(result).enumerate() {
                let path = format!("{base}/{k}");
                let stored = number(provided, &path)?;
                // A supplied FLOAT bound is interpreted in the accessor's type,
                // not compared as an unrelated, higher-precision JSON number.
                let stored = if a.component == Component::F32 {
                    f64::from(stored as f32)
                } else {
                    stored
                };
                if stored != expected {
                    return Err(format!("{path}: bound {stored} does not match decoded component extrema ({expected})"));
                }
            }
        }
    }
    Ok(Bounds { min, max })
}

struct Validation<'a> {
    slots: Vec<Slot>,
    typed: Vec<Accessor<'a>>,
    actual: Vec<Bounds>,
    work: usize,
    directions: HashSet<(usize, bool)>,
}

impl<'a> Validation<'a> {
    fn note(&mut self, view: usize, role: Role, path: &str) -> Result<()> {
        let slot = self
            .slots
            .get_mut(view)
            .ok_or_else(|| format!("{path}: missing logical view {view}"))?;
        if slot.role.is_some_and(|existing| existing != role) {
            return Err(format!(
                "{path}: buffer view {view} has conflicting data roles"
            ));
        }
        let expected_target = match role {
            Role::Vertex => Some(34962),
            Role::Index => Some(34963),
            _ => None,
        };
        if slot.target.is_some() && slot.target != expected_target {
            return Err(format!(
                "{path}: buffer view {view} target does not match its data role"
            ));
        }
        if slot.stride.is_some() && role != Role::Vertex {
            return Err(format!(
                "{path}: non-vertex buffer view {view} has a byteStride"
            ));
        }
        slot.role = Some(role);
        Ok(())
    }

    fn accessor(&mut self, id: usize, role: Role, path: &str) -> Result<Accessor<'a>> {
        let a = self
            .typed
            .get(id)
            .copied()
            .ok_or_else(|| format!("{path}: accessor {id} is out of bounds"))?;
        self.note(a.view, role, path)?;
        if role == Role::Vertex {
            if a.offset % 4 != 0 || a.stride % 4 != 0 {
                return Err(format!(
                    "{path}: vertex accessor offset/stride is not four-byte aligned"
                ));
            }
            let slot = &mut self.slots[a.view];
            if slot.stride.is_none()
                && slot
                    .vertex_accessor
                    .replace(id)
                    .is_some_and(|prior| prior != id)
            {
                return Err(format!(
                    "{path}: distinct vertex accessors sharing bufferView {} need byteStride",
                    a.view
                ));
            }
        }
        Ok(a)
    }

    fn work(&mut self, n: usize, path: &str) -> Result<()> {
        self.work = self
            .work
            .checked_add(n)
            .filter(|&w| w <= MAX_ASSOCIATION_WORK)
            .ok_or_else(|| format!("{path}: association validation exceeds work budget"))?;
        Ok(())
    }

    fn base_vertex_direction(&mut self, a: Accessor<'a>, tangent: bool, path: &str) -> Result<()> {
        let shape = if tangent { Shape::Vec4 } else { Shape::Vec3 };
        require_type(a, shape, &[Component::F32], false, path)?;
        // An original stream may be shared by many primitives and instances.
        if !self.directions.insert((a.id, tangent)) {
            return Ok(());
        }
        self.work(a.count * shape.lanes(), path)?;
        for i in 0..a.count {
            let len = (0..3)
                .map(|k| {
                    let v = a.raw(i, k);
                    v * v
                })
                .sum::<f64>()
                .sqrt();
            if (len - 1.0).abs() > VERTEX_DIRECTION_EPSILON {
                return Err(format!(
                    "{path}: nonunit XYZ direction at vertex {i} (length {len:.8})"
                ));
            }
            if tangent && !matches!(a.raw(i, 3), -1.0 | 1.0) {
                return Err(format!(
                    "{path}: invalid tangent handedness at vertex {i}; W must be -1 or +1"
                ));
            }
        }
        Ok(())
    }

    fn images_and_materials(
        &mut self,
        doc: &Document,
        root: &Map<String, Value>,
    ) -> Result<Vec<Vec<usize>>> {
        let images = array(root, "images", "/")?;
        let mut decoded = HashSet::new();
        let mut pixels = 0;
        for (id, value) in images.iter().enumerate() {
            let path = format!("/images/{id}");
            let image = object(value, &path)?;
            if image.contains_key("uri") {
                return Err(format!("{path}/uri: file, network and data URI images are unsupported; embed an image bufferView"));
            }
            fields(image, &path, &["bufferView", "mimeType"])?;
            let view = ref_required(image, "bufferView", &path, self.slots.len())?;
            let mime = required_str(image, "mimeType", &path)?;
            if !matches!(mime, "image/png" | "image/jpeg") {
                return Err(format!(
                    "{path}/mimeType: {mime:?} is unsupported; use embedded PNG or JPEG"
                ));
            }
            self.note(view, Role::Image, &path)?;
            if decoded.insert((view, mime)) {
                let data = &doc.views[view];
                let area = image_dimensions(data, mime, &path)?;
                pixels += area;
                if pixels > MAX_TOTAL_IMAGE_PIXELS {
                    return Err("/images: combined embedded image pixel budget exceeded".into());
                }
                let max = area.min(MAX_IMAGE_PIXELS);
                match mime {
                    "image/png" => {
                        sculta_tex::png::decode_png(data, max)
                            .map_err(|e| format!("{path}: invalid or unsupported PNG: {e}"))?;
                    }
                    "image/jpeg" => {
                        sculta_tex::jpeg::decode_jpeg(data, max)
                            .map_err(|e| format!("{path}: invalid or unsupported JPEG: {e}"))?;
                    }
                    _ => return Err(format!("{path}/mimeType: unsupported image format")),
                }
            }
        }
        let samplers = array(root, "samplers", "/")?;
        for (id, value) in samplers.iter().enumerate() {
            let path = format!("/samplers/{id}");
            let s = object(value, &path)?;
            fields(s, &path, &["magFilter", "minFilter", "wrapS", "wrapT"])?;
            for (field, legal) in [
                ("magFilter", &[9728, 9729][..]),
                ("minFilter", &[9728, 9729, 9984, 9985, 9986, 9987][..]),
                ("wrapS", &[33071, 33648, 10497][..]),
                ("wrapT", &[33071, 33648, 10497][..]),
            ] {
                if optional_usize(s, field, &path)?.is_some_and(|v| !legal.contains(&v)) {
                    return Err(field_error(
                        &path,
                        field,
                        "unsupported texture sampler constant",
                    ));
                }
            }
        }
        let textures = array(root, "textures", "/")?;
        for (id, value) in textures.iter().enumerate() {
            let path = format!("/textures/{id}");
            let t = object(value, &path)?;
            fields(t, &path, &["sampler", "source"])?;
            ref_required(t, "source", &path, images.len())?;
            ref_optional(t, "sampler", &path, samplers.len())?;
        }
        let materials = array(root, "materials", "/")?;
        let mut used_uvs = Vec::with_capacity(materials.len());
        for (id, value) in materials.iter().enumerate() {
            let path = format!("/materials/{id}");
            let m = object(value, &path)?;
            fields(
                m,
                &path,
                &[
                    "pbrMetallicRoughness",
                    "normalTexture",
                    "occlusionTexture",
                    "emissiveTexture",
                    "emissiveFactor",
                    "alphaMode",
                    "alphaCutoff",
                    "doubleSided",
                ],
            )?;
            let mut uvs = Vec::new();
            if let Some(v) = m.get("pbrMetallicRoughness") {
                let path = field_path(&path, "pbrMetallicRoughness");
                let p = object(v, &path)?;
                fields(
                    p,
                    &path,
                    &[
                        "baseColorFactor",
                        "baseColorTexture",
                        "metallicFactor",
                        "roughnessFactor",
                        "metallicRoughnessTexture",
                    ],
                )?;
                unit_vector(p, "baseColorFactor", &path, 4)?;
                unit_scalar(p, "metallicFactor", &path)?;
                unit_scalar(p, "roughnessFactor", &path)?;
                for key in ["baseColorTexture", "metallicRoughnessTexture"] {
                    if let Some(v) = p.get(key) {
                        uvs.push(texture_info(
                            v,
                            &field_path(&path, key),
                            textures.len(),
                            None,
                        )?);
                    }
                }
            }
            for (key, field) in [
                ("normalTexture", Some("scale")),
                ("occlusionTexture", Some("strength")),
                ("emissiveTexture", None),
            ] {
                if let Some(v) = m.get(key) {
                    uvs.push(texture_info(
                        v,
                        &field_path(&path, key),
                        textures.len(),
                        field,
                    )?);
                }
            }
            unit_vector(m, "emissiveFactor", &path, 3)?;
            if optional_str(m, "alphaMode", &path)?
                .is_some_and(|v| !matches!(v, "OPAQUE" | "MASK" | "BLEND"))
            {
                return Err(field_error(&path, "alphaMode", "unknown alpha mode"));
            }
            if optional_number(m, "alphaCutoff", &path)?.is_some_and(|v| v < 0.0) {
                return Err(field_error(
                    &path,
                    "alphaCutoff",
                    "expected nonnegative value",
                ));
            }
            optional_bool(m, "doubleSided", &path)?;
            used_uvs.push(uvs);
        }
        Ok(used_uvs)
    }

    fn meshes(
        &mut self,
        root: &Map<String, Value>,
        material_uvs: &[Vec<usize>],
    ) -> Result<Vec<MeshInfo>> {
        let meshes = array(root, "meshes", "/")?;
        let mut mesh_info = Vec::with_capacity(meshes.len());
        for (id, value) in meshes.iter().enumerate() {
            let path = format!("/meshes/{id}");
            let mesh = object(value, &path)?;
            fields(mesh, &path, &["primitives", "weights"])?;
            let primitives = nonempty(mesh, "primitives", &path)?;
            let mut bind_pairs = Vec::with_capacity(primitives.len());
            let mut target_count = None;
            for (pid, value) in primitives.iter().enumerate() {
                let path = format!("{path}/primitives/{pid}");
                let prim = object(value, &path)?;
                fields(
                    prim,
                    &path,
                    &["attributes", "indices", "material", "mode", "targets"],
                )?;
                let attrs = required_object(prim, "attributes", &path)?;
                let id = ref_required(
                    attrs,
                    "POSITION",
                    &field_path(&path, "attributes"),
                    self.typed.len(),
                )?;
                let pos =
                    self.accessor(id, Role::Vertex, &format!("{path}/attributes/POSITION"))?;
                require_type(pos, Shape::Vec3, &[Component::F32], false, &path)?;
                require_bounds(pos)?;
                let vertices = pos.count;
                let mut joints = Vec::new();
                let mut weights = Vec::new();
                let mut uv_sets = HashSet::new();
                let mut color_sets = HashSet::new();
                for (semantic, access_id) in attrs {
                    let path = format!("{path}/attributes/{semantic}");
                    let id = reference(access_id, &path, self.typed.len())?;
                    let a = self.accessor(id, Role::Vertex, &path)?;
                    if a.count != vertices {
                        return Err(format!("{path}: accessor count does not match POSITION"));
                    }
                    match semantic.as_str() {
                        "POSITION" => {
                            require_type(a, Shape::Vec3, &[Component::F32], false, &path)?
                        }
                        "NORMAL" | "TANGENT" => {
                            self.base_vertex_direction(a, semantic == "TANGENT", &path)?
                        }
                        key if key.starts_with("TEXCOORD_") => {
                            let slot = semantic_index(key, "TEXCOORD_", &path)?;
                            float_or_unsigned_normalized(a, Shape::Vec2, &path)?;
                            uv_sets.insert(slot);
                        }
                        key if key.starts_with("COLOR_") => {
                            color_sets.insert(semantic_index(key, "COLOR_", &path)?);
                            if !matches!(a.shape, Shape::Vec3 | Shape::Vec4) {
                                return Err(format!("{path}: vertex color must be VEC3 or VEC4"));
                            }
                            float_or_unsigned_normalized(a, a.shape, &path)?;
                        }
                        key if key.starts_with("JOINTS_") => {
                            let slot = semantic_index(key, "JOINTS_", &path)?;
                            require_type(
                                a,
                                Shape::Vec4,
                                &[Component::U8, Component::U16],
                                false,
                                &path,
                            )?;
                            joints.push((slot, id));
                        }
                        key if key.starts_with("WEIGHTS_") => {
                            let slot = semantic_index(key, "WEIGHTS_", &path)?;
                            float_or_unsigned_normalized(a, Shape::Vec4, &path)?;
                            if self.actual[id].min[..4].iter().any(|&n| n < 0.0) {
                                return Err(format!("{path}: skin weights may not be negative"));
                            }
                            weights.push((slot, id));
                        }
                        key if key.starts_with('_')
                            && key.len() > 1
                            && a.component != Component::U32 => {}
                        _ => {
                            return Err(format!(
                                "{path}: unsupported vertex attribute or component type"
                            ))
                        }
                    }
                }
                for (key, sets) in [("TEXCOORD_n", &uv_sets), ("COLOR_n", &color_sets)] {
                    if (0..sets.len()).any(|n| !sets.contains(&n)) {
                        return Err(format!(
                            "{path}/attributes: {key} sets must be consecutive from index 0"
                        ));
                    }
                }
                if let Some(m) = ref_optional(prim, "material", &path, material_uvs.len())? {
                    for &uv in &material_uvs[m] {
                        if !uv_sets.contains(&uv) {
                            return Err(format!(
                                "{path}/material: texture requires absent TEXCOORD_{uv}"
                            ));
                        }
                    }
                }
                if joints.len() != weights.len() {
                    return Err(format!(
                        "{path}: JOINTS_n/WEIGHTS_n attributes must have complete pairs"
                    ));
                }
                joints.sort_unstable();
                weights.sort_unstable();
                let mut pair = Vec::with_capacity(joints.len());
                for (slot, ((j_set, j), (w_set, w))) in joints.into_iter().zip(weights).enumerate()
                {
                    if j_set != slot || w_set != slot {
                        return Err(format!("{path}: JOINTS_n/WEIGHTS_n must be paired and consecutive from index 0"));
                    }
                    pair.push((j, w));
                }
                bind_pairs.push(pair);
                let draw_count =
                    if let Some(id) = ref_optional(prim, "indices", &path, self.typed.len())? {
                        let path = field_path(&path, "indices");
                        let a = self.accessor(id, Role::Index, &path)?;
                        require_type(
                            a,
                            Shape::Scalar,
                            &[Component::U8, Component::U16, Component::U32],
                            false,
                            &path,
                        )?;
                        let max = self.actual[id].max[0] as u32;
                        if a.component.unsigned_max() == Some(max) || max as usize >= vertices {
                            return Err(format!(
                                "{path}: index {max} is reserved or outside {vertices} vertices"
                            ));
                        }
                        a.count
                    } else {
                        vertices
                    };
                let mode = optional_usize(prim, "mode", &path)?.unwrap_or(4);
                let compatible = match mode {
                    0 => draw_count >= 1,
                    1 => draw_count >= 2 && draw_count % 2 == 0,
                    2 | 3 => draw_count >= 2,
                    4 => draw_count >= 3 && draw_count % 3 == 0,
                    5 | 6 => draw_count >= 3,
                    _ => false,
                };
                if !compatible {
                    return Err(format!(
                        "{path}/mode: mode {mode} is invalid for {draw_count} indices or vertices"
                    ));
                }

                let targets = array(prim, "targets", &path)?;
                if target_count.is_some_and(|n| n != targets.len()) {
                    return Err(format!("{path}/targets: all primitives in the mesh must have the same number of morph targets"));
                }
                target_count = Some(targets.len());
                for (t, value) in targets.iter().enumerate() {
                    let path = format!("{path}/targets/{t}");
                    let target = object(value, &path)?;
                    if target.is_empty() {
                        return Err(format!("{path}: dense morph target is empty"));
                    }
                    for (key, value) in target {
                        let path = field_path(&path, key);
                        if !matches!(key.as_str(), "POSITION" | "NORMAL" | "TANGENT")
                            || !attrs.contains_key(key)
                        {
                            return Err(format!("{path}: unknown morph attribute or missing corresponding base attribute"));
                        }
                        let id = reference(value, &path, self.typed.len())?;
                        let a = self.accessor(id, Role::Vertex, &path)?;
                        require_type(a, Shape::Vec3, &[Component::F32], false, &path)?;
                        if key == "POSITION" {
                            require_bounds(a)?;
                        }
                        if a.count != vertices {
                            return Err(format!(
                                "{path}: morph count does not match base POSITION"
                            ));
                        }
                    }
                }
            }
            let targets = target_count.unwrap_or(0);
            if mesh.contains_key("weights") && targets == 0 {
                return Err(format!("{path}/weights: no morph target is available"));
            }
            number_vector(mesh, "weights", &path, targets)?;
            mesh_info.push(MeshInfo {
                targets,
                bind_pairs,
            });
        }
        Ok(mesh_info)
    }
}

struct MeshInfo {
    targets: usize,
    bind_pairs: Vec<Vec<(usize, usize)>>,
}

struct NodeInfo {
    mesh: Option<usize>,
    skin: Option<usize>,
    matrix: bool,
}

struct Forest {
    nodes: Vec<NodeInfo>,
    // Preorder intervals give O(1) ancestor checks without recursing.
    range: Vec<(usize, usize)>,
    root_of: Vec<usize>,
    scene_roots: Vec<HashSet<usize>>,
}

impl Forest {
    fn contains(&self, parent: usize, child: usize) -> bool {
        let (start, end) = self.range[parent];
        let position = self.range[child].0;
        start <= position && position < end
    }
}

fn graph_nodes(
    root: &Map<String, Value>,
    meshes: &[MeshInfo],
    camera_count: usize,
) -> Result<Forest> {
    let nodes = array(root, "nodes", "/")?;
    let skins = array(root, "skins", "/")?;
    let mut info = Vec::with_capacity(nodes.len());
    let mut children = Vec::with_capacity(nodes.len());
    let mut parents = vec![None; nodes.len()];
    for (id, value) in nodes.iter().enumerate() {
        let path = format!("/nodes/{id}");
        let n = object(value, &path)?;
        fields(
            n,
            &path,
            &[
                "camera",
                "children",
                "skin",
                "matrix",
                "mesh",
                "rotation",
                "scale",
                "translation",
                "weights",
            ],
        )?;
        let mesh = ref_optional(n, "mesh", &path, meshes.len())?;
        ref_optional(n, "camera", &path, camera_count)?;
        let skin = ref_optional(n, "skin", &path, skins.len())?;
        if skin.is_some() && mesh.is_none() {
            return Err(format!("{path}/skin: a skin requires a mesh on the node"));
        }
        let matrix = number_vector(n, "matrix", &path, 16)?;
        let rotation = number_vector(n, "rotation", &path, 4)?;
        number_vector(n, "translation", &path, 3)?;
        number_vector(n, "scale", &path, 3)?;
        if let Some(q) = rotation {
            if !unit_quat(q.into_iter(), QUAT_EPSILON) {
                return Err(format!("{path}/rotation: expected a unit quaternion"));
            }
        }
        if let Some(m) = &matrix {
            if ["translation", "rotation", "scale"]
                .iter()
                .any(|&k| n.contains_key(k))
            {
                return Err(format!(
                    "{path}/matrix: matrix may not be combined with TRS"
                ));
            }
            if [m[3], m[7], m[11], m[15]] != [0.0, 0.0, 0.0, 1.0] {
                return Err(format!("{path}/matrix: expected an affine transform"));
            }
            for (a, b) in [(0, 4), (0, 8), (4, 8)] {
                let dot: f64 = (0..3).map(|c| m[a + c] * m[b + c]).sum();
                let mag = |from| (0..3).map(|c| m[from + c] * m[from + c]).sum::<f64>();
                if dot.abs() > 0.0001 * (mag(a) * mag(b)).sqrt() {
                    return Err(format!(
                        "{path}/matrix: shear is unsupported in node transforms"
                    ));
                }
            }
        }
        if n.contains_key("weights") {
            let targets = mesh.map_or(0, |i| meshes[i].targets);
            if targets == 0 {
                return Err(format!("{path}/weights: no morph target is available"));
            }
            number_vector(n, "weights", &path, targets)?;
        }
        let mut kids = Vec::new();
        for (j, value) in array(n, "children", &path)?.iter().enumerate() {
            let p = format!("{path}/children/{j}");
            let child = reference(value, &p, nodes.len())?;
            if child == id || parents[child].replace(id).is_some() {
                return Err(format!(
                    "{p}: duplicate parent, child, or self-reference in node graph"
                ));
            }
            kids.push(child);
        }
        children.push(kids);
        info.push(NodeInfo {
            mesh,
            skin,
            matrix: matrix.is_some(),
        });
    }
    let mut tick = 0;
    let mut range = vec![(0, 0); nodes.len()];
    let mut root_of = vec![usize::MAX; nodes.len()];
    for (root, parent) in parents.iter().enumerate() {
        if parent.is_some() {
            continue;
        }
        let mut stack = vec![(root, false)];
        while let Some((node, close)) = stack.pop() {
            if close {
                range[node].1 = tick;
            } else {
                range[node].0 = tick;
                root_of[node] = root;
                tick += 1;
                stack.push((node, true));
                stack.extend(children[node].iter().rev().map(|&child| (child, false)));
            }
        }
    }
    if tick != nodes.len() {
        return Err("/nodes: cyclic hierarchy is unsupported".into());
    }
    let scenes = array(root, "scenes", "/")?;
    ref_optional(root, "scene", "/", scenes.len())?;
    let mut scene_roots_by_scene = Vec::with_capacity(scenes.len());
    for (id, value) in scenes.iter().enumerate() {
        let path = format!("/scenes/{id}");
        let s = object(value, &path)?;
        fields(s, &path, &["nodes"])?;
        let mut scene_roots = HashSet::new();
        for (j, n) in array(s, "nodes", &path)?.iter().enumerate() {
            let p = format!("{path}/nodes/{j}");
            let id = reference(n, &p, nodes.len())?;
            if parents[id].is_some() || !scene_roots.insert(id) {
                return Err(format!(
                    "{p}: scene must list unique root nodes, not children"
                ));
            }
        }
        scene_roots_by_scene.push(scene_roots);
    }
    Ok(Forest {
        nodes: info,
        range,
        root_of,
        scene_roots: scene_roots_by_scene,
    })
}

impl Validation<'_> {
    fn skins(
        &mut self,
        root: &Map<String, Value>,
        forest: &Forest,
        meshes: &[MeshInfo],
    ) -> Result<()> {
        let skins = array(root, "skins", "/")?;
        let mut size = Vec::with_capacity(skins.len());
        let mut skeleton_roots = Vec::with_capacity(skins.len());
        for (id, value) in skins.iter().enumerate() {
            let path = format!("/skins/{id}");
            let skin = object(value, &path)?;
            fields(skin, &path, &["inverseBindMatrices", "skeleton", "joints"])?;
            let skeleton = ref_optional(skin, "skeleton", &path, forest.nodes.len())?;
            let order = nonempty(skin, "joints", &path)?;
            let mut joints = HashSet::new();
            let mut tree = None;
            for (j, joint) in order.iter().enumerate() {
                let p = format!("{path}/joints/{j}");
                let joint = reference(joint, &p, forest.nodes.len())?;
                let top = forest.root_of[joint];
                if !joints.insert(joint)
                    || tree.replace(top).is_some_and(|old| old != top)
                    || skeleton.is_some_and(|s| !forest.contains(s, joint))
                {
                    return Err(format!(
                        "{p}: repeated joint, absent common root, or joint outside skeleton"
                    ));
                }
            }
            if let Some(id) = ref_optional(skin, "inverseBindMatrices", &path, self.typed.len())? {
                let path = field_path(&path, "inverseBindMatrices");
                let a = self.accessor(id, Role::BindMatrix, &path)?;
                require_type(a, Shape::Mat4, &[Component::F32], false, &path)?;
                if a.count < order.len() {
                    return Err(format!(
                        "{path}: matrix count is smaller than joint palette"
                    ));
                }
                self.work(a.count, &path)?;
                for i in 0..a.count {
                    if [a.raw(i, 3), a.raw(i, 7), a.raw(i, 11), a.raw(i, 15)]
                        != [0.0, 0.0, 0.0, 1.0]
                    {
                        return Err(format!(
                            "{path}: non-affine inverse bind matrix at record {i}"
                        ));
                    }
                }
            }
            size.push(order.len());
            skeleton_roots.push(tree.ok_or_else(|| format!("{path}/joints: missing joint root"))?);
        }

        let mut checked = HashSet::new();
        let mut dependencies = vec![HashSet::new(); forest.nodes.len()];
        for (node_id, node) in forest.nodes.iter().enumerate() {
            if let (Some(mesh), Some(skin)) = (node.mesh, node.skin) {
                let root = forest.root_of[node_id];
                if root != skeleton_roots[skin] {
                    dependencies[root].insert(skeleton_roots[skin]);
                }
                let sets = &meshes[mesh].bind_pairs;
                self.work(sets.len(), "/nodes")?;
                for (p, pairs) in sets.iter().enumerate() {
                    let path = format!("/nodes/{node_id}/skin (mesh {mesh}, primitive {p})");
                    if pairs.is_empty() {
                        return Err(format!(
                            "{path}: skinned primitive needs JOINTS_0 and WEIGHTS_0"
                        ));
                    }
                    self.work(pairs.len(), &path)?;
                    for &(j, _) in pairs {
                        if self.actual[j].max[..4]
                            .iter()
                            .any(|&q| q >= size[skin] as f64)
                        {
                            return Err(format!("{path}: joint index exceeds the skin palette"));
                        }
                    }
                    if checked.insert((mesh, p)) {
                        self.skin_weights(pairs, &path)?;
                    }
                }
            }
        }
        for (scene, roots) in forest.scene_roots.iter().enumerate() {
            for &root in roots {
                self.work(dependencies[root].len(), "/scenes")?;
                if let Some(&missing) = dependencies[root]
                    .iter()
                    .filter(|&r| !roots.contains(r))
                    .min()
                {
                    return Err(format!("/scenes/{scene}/nodes: skinned tree {root} requires joint tree {missing} in the same scene"));
                }
            }
        }
        Ok(())
    }

    fn skin_weights(&mut self, pairs: &[(usize, usize)], path: &str) -> Result<()> {
        let count = self.typed[pairs[0].0].count;
        let work = count
            .checked_mul(pairs.len())
            .and_then(|x| x.checked_mul(4))
            .ok_or_else(|| format!("{path}: skin workload overflow"))?;
        self.work(work, path)?;
        let uniform = self.typed[pairs[0].1].component;
        let exact = matches!(uniform, Component::U8 | Component::U16)
            && pairs
                .iter()
                .all(|&(_, a)| self.typed[a].component == uniform);
        let mut used = HashSet::new();
        for v in 0..count {
            used.clear();
            let mut sum = 0.0;
            for &(joint, weight) in pairs {
                let j = self.typed[joint];
                let w = self.typed[weight];
                for k in 0..4 {
                    let raw = w.raw(v, k);
                    if raw > 0.0 && !used.insert(j.raw(v, k) as u32) {
                        return Err(format!("{path}: repeated nonzero joint at vertex {v}"));
                    }
                    sum += if exact {
                        raw
                    } else {
                        w.component.normalized(raw)
                    };
                }
            }
            let valid_sum = if exact {
                uniform.unsigned_max().is_some_and(|n| f64::from(n) == sum)
            } else {
                (sum - 1.0).abs() <= 0.0001
            };
            if !valid_sum {
                return Err(format!(
                    "{path}: weights do not sum to one at vertex {v} (raw or normalized sum {sum})"
                ));
            }
        }
        Ok(())
    }

    fn animations(
        &mut self,
        root: &Map<String, Value>,
        forest: &Forest,
        meshes: &[MeshInfo],
    ) -> Result<()> {
        let mut timed = HashSet::new();
        let mut quaternions = HashSet::new();
        for (id, value) in array(root, "animations", "/")?.iter().enumerate() {
            let path = format!("/animations/{id}");
            let animation = object(value, &path)?;
            fields(animation, &path, &["samplers", "channels"])?;
            let samplers = nonempty(animation, "samplers", &path)?;
            let mut curves = Vec::with_capacity(samplers.len());
            for (s, value) in samplers.iter().enumerate() {
                let path = format!("{path}/samplers/{s}");
                let sampler = object(value, &path)?;
                fields(sampler, &path, &["input", "output", "interpolation"])?;
                let input = ref_required(sampler, "input", &path, self.typed.len())?;
                let output = ref_required(sampler, "output", &path, self.typed.len())?;
                let a = self.accessor(input, Role::Animation, &field_path(&path, "input"))?;
                let b = self.accessor(output, Role::Animation, &field_path(&path, "output"))?;
                require_type(a, Shape::Scalar, &[Component::F32], false, &path)?;
                require_bounds(a)?;
                let cubic = match optional_str(sampler, "interpolation", &path)?.unwrap_or("LINEAR")
                {
                    "LINEAR" | "STEP" => false,
                    "CUBICSPLINE" if a.count >= 2 => true,
                    "CUBICSPLINE" => {
                        return Err(format!("{path}: CUBICSPLINE needs at least two keyframes"))
                    }
                    other => {
                        return Err(format!("{path}/interpolation: unsupported mode {other:?}"))
                    }
                };
                if timed.insert(input) {
                    self.work(a.count, &path)?;
                    let mut previous = -1.0;
                    for i in 0..a.count {
                        let t = a.raw(i, 0);
                        if t < 0.0 || t <= previous {
                            return Err(format!("{path}/input: times must be nonnegative and strictly increasing (key {i})"));
                        }
                        previous = t;
                    }
                }
                curves.push((a.count, b, cubic));
            }
            let mut targets = HashSet::new();
            for (c, value) in nonempty(animation, "channels", &path)?.iter().enumerate() {
                let path = format!("{path}/channels/{c}");
                let channel = object(value, &path)?;
                fields(channel, &path, &["sampler", "target"])?;
                let curve = ref_required(channel, "sampler", &path, curves.len())?;
                let target = required_object(channel, "target", &path)?;
                let p = field_path(&path, "target");
                fields(target, &p, &["node", "path"])?;
                let node = ref_required(target, "node", &p, forest.nodes.len())?;
                let track = required_str(target, "path", &p)?;
                if !targets.insert((node, track)) {
                    return Err(format!(
                        "{p}: another channel already targets this node property"
                    ));
                }
                if forest.nodes[node].matrix {
                    return Err(format!(
                        "{p}: animation cannot target a matrix-authored node"
                    ));
                }
                let (keys, output, cubic) = curves[curve];
                let mul = match track {
                    "translation" | "scale" => {
                        require_type(output, Shape::Vec3, &[Component::F32], false, &p)?;
                        1
                    }
                    "rotation" => {
                        float_or_normalized(output, Shape::Vec4, &p)?;
                        1
                    }
                    "weights" => {
                        float_or_normalized(output, Shape::Scalar, &p)?;
                        let count = forest.nodes[node].mesh.map_or(0, |m| meshes[m].targets);
                        if count == 0 {
                            return Err(format!(
                                "{p}: weights animation targets a node without morph targets"
                            ));
                        }
                        count
                    }
                    _ => {
                        return Err(format!(
                            "{p}/path: unsupported animation property {track:?}"
                        ))
                    }
                };
                let expected = keys
                    .checked_mul(mul)
                    .and_then(|n| n.checked_mul(if cubic { 3 } else { 1 }));
                if expected != Some(output.count) {
                    return Err(format!(
                        "{p}: wrong sampler output count for {track} ({}, expected {expected:?})",
                        output.count
                    ));
                }
                if track == "rotation" && quaternions.insert((output.id, cubic)) {
                    self.work(keys * 4, &p)?;
                    let epsilon = match output.component {
                        Component::I8 => 4.0 / 127.0,
                        Component::U8 => 4.0 / 255.0,
                        Component::I16 => 4.0 / 32767.0,
                        Component::U16 => 4.0 / 65535.0,
                        _ => 0.0,
                    } + QUAT_EPSILON;
                    for k in 0..keys {
                        let sample = if cubic { k * 3 + 1 } else { k };
                        let v = (0..4).map(|i| output.component.normalized(output.raw(sample, i)));
                        if !unit_quat(v, epsilon) {
                            return Err(format!(
                                "{p}: invalid rotation quaternion at output key {k}"
                            ));
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

fn image_dimensions(bytes: &[u8], mime: &str, path: &str) -> Result<u64> {
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(format!("{path}: encoded image exceeds byte budget"));
    }
    let truncated = || format!("{path}: missing or truncated {mime} image payload");
    let (width, height) = if mime == "image/png" {
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n")
            || bytes.get(8..16) != Some(b"\x00\x00\x00\x0dIHDR")
            || bytes.len() < 33
        {
            return Err(truncated());
        }
        let mut pos = 8;
        loop {
            let header = bytes.get(pos..pos + 8).ok_or_else(truncated)?;
            let n = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
            let end = pos
                .checked_add(12)
                .and_then(|start| start.checked_add(n))
                .filter(|&end| end <= bytes.len())
                .ok_or_else(truncated)?;
            match &header[4..8] {
                b"IEND" => {
                    if n != 0 || end != bytes.len() {
                        return Err(format!("{path}: unexpected data after PNG IEND"));
                    }
                    break;
                }
                b"acTL" | b"fcTL" | b"fdAT" => {
                    return Err(format!("{path}: animated PNG is unsupported"))
                }
                _ => pos = end,
            }
        }
        (
            u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]),
            u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]),
        )
    } else {
        if !bytes.starts_with(&[0xff, 0xd8]) || !bytes.ends_with(&[0xff, 0xd9]) {
            return Err(truncated());
        }
        let mut pos = 2;
        loop {
            let marker = bytes.get(pos..pos + 2).ok_or_else(truncated)?;
            if marker[0] != 0xff {
                return Err(format!("{path}: invalid JPEG frame header"));
            }
            match marker[1] {
                0xff => {
                    pos += 1;
                    continue;
                }
                0xc0 | 0xc1 => {
                    let s = bytes.get(pos + 2..pos + 10).ok_or_else(truncated)?;
                    if u16::from_be_bytes([s[0], s[1]]) < 8 {
                        return Err(truncated());
                    }
                    break (
                        u32::from(u16::from_be_bytes([s[5], s[6]])),
                        u32::from(u16::from_be_bytes([s[3], s[4]])),
                    );
                }
                0xc2 | 0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => {
                    return Err(format!(
                        "{path}: only baseline/extended sequential JPEG is supported"
                    ));
                }
                0xda | 0xd9 => return Err(format!("{path}: JPEG is missing a frame header")),
                _ => {
                    let s = bytes.get(pos + 2..pos + 4).ok_or_else(truncated)?;
                    let n = u16::from_be_bytes([s[0], s[1]]) as usize;
                    if n < 2 {
                        return Err(truncated());
                    }
                    pos += n + 2;
                }
            }
        }
    };
    let area = u64::from(width) * u64::from(height);
    if width == 0
        || height == 0
        || width > MAX_IMAGE_SIDE
        || height > MAX_IMAGE_SIDE
        || area > MAX_IMAGE_PIXELS
    {
        return Err(format!(
            "{path}: image dimensions {width}x{height} exceed the embedded texture profile"
        ));
    }
    Ok(area)
}

fn cameras(root: &Map<String, Value>) -> Result<usize> {
    let cameras = array(root, "cameras", "/")?;
    for (id, value) in cameras.iter().enumerate() {
        let path = format!("/cameras/{id}");
        let camera = object(value, &path)?;
        fields(camera, &path, &["type", "perspective", "orthographic"])?;
        match required_str(camera, "type", &path)? {
            "perspective" if !camera.contains_key("orthographic") => {
                let p = required_object(camera, "perspective", &path)?;
                let path = field_path(&path, "perspective");
                fields(p, &path, &["aspectRatio", "yfov", "zfar", "znear"])?;
                let near = required_number(p, "znear", &path)?;
                if near <= 0.0
                    || required_number(p, "yfov", &path)? <= 0.0
                    || optional_number(p, "zfar", &path)?.is_some_and(|v| v <= near)
                    || optional_number(p, "aspectRatio", &path)?.is_some_and(|v| v <= 0.0)
                {
                    return Err(format!("{path}: invalid projection parameters"));
                }
            }
            "orthographic" if !camera.contains_key("perspective") => {
                let o = required_object(camera, "orthographic", &path)?;
                let path = field_path(&path, "orthographic");
                fields(o, &path, &["xmag", "ymag", "zfar", "znear"])?;
                let near = required_number(o, "znear", &path)?;
                if near < 0.0
                    || required_number(o, "zfar", &path)? <= near
                    || required_number(o, "xmag", &path)? == 0.0
                    || required_number(o, "ymag", &path)? == 0.0
                {
                    return Err(format!("{path}: invalid projection parameters"));
                }
            }
            _ => {
                return Err(format!(
                    "{path}: unknown or inconsistent camera projection type"
                ))
            }
        }
    }
    Ok(cameras.len())
}

fn texture_info(
    value: &Value,
    path: &str,
    textures: usize,
    additional: Option<&str>,
) -> Result<usize> {
    let obj = object(value, path)?;
    let mut keys = vec!["index", "texCoord"];
    keys.extend(additional);
    fields(obj, path, &keys)?;
    ref_required(obj, "index", path, textures)?;
    match additional {
        Some("strength") => unit_scalar(obj, "strength", path)?,
        Some("scale") => {
            optional_number(obj, "scale", path)?;
        }
        _ => {}
    }
    optional_usize(obj, "texCoord", path).map(|v| v.unwrap_or(0))
}

fn semantic_index(s: &str, prefix: &str, path: &str) -> Result<usize> {
    let index = s.strip_prefix(prefix).unwrap_or("");
    if index.starts_with('0') && index.len() > 1
        || index.is_empty()
        || !index.as_bytes().iter().all(u8::is_ascii_digit)
    {
        return Err(format!("{path}: invalid semantic set index"));
    }
    index
        .parse::<usize>()
        .ok()
        .filter(|&n| n < MAX_OBJECTS)
        .ok_or_else(|| format!("{path}: semantic set index is too large"))
}

fn require_type(
    a: Accessor<'_>,
    shape: Shape,
    formats: &[Component],
    normalized: bool,
    path: &str,
) -> Result<()> {
    if a.shape != shape || !formats.contains(&a.component) || a.normalized != normalized {
        return Err(format!(
            "{path}: {} has wrong shape, component type, or normalization",
            a.path()
        ));
    }
    Ok(())
}

fn require_bounds(a: Accessor<'_>) -> Result<()> {
    if !a.metadata.contains_key("min") || !a.metadata.contains_key("max") {
        return Err(format!(
            "{}: this accessor role requires min and max bounds",
            a.path()
        ));
    }
    Ok(())
}

fn float_or_unsigned_normalized(a: Accessor<'_>, shape: Shape, path: &str) -> Result<()> {
    if a.component == Component::F32 {
        require_type(a, shape, &[Component::F32], false, path)
    } else {
        require_type(a, shape, &[Component::U8, Component::U16], true, path)
    }
}

fn float_or_normalized(a: Accessor<'_>, shape: Shape, path: &str) -> Result<()> {
    if a.component == Component::F32 {
        require_type(a, shape, &[Component::F32], false, path)
    } else {
        require_type(
            a,
            shape,
            &[Component::I8, Component::U8, Component::I16, Component::U16],
            true,
            path,
        )
    }
}

fn unit_quat(q: impl Iterator<Item = f64>, epsilon: f64) -> bool {
    (q.map(|v| v * v).sum::<f64>() - 1.0).abs() <= epsilon
}

fn number(value: &Value, path: &str) -> Result<f64> {
    value
        .as_f64()
        .filter(|&v| (v as f32).is_finite())
        .ok_or_else(|| {
            format!("{path}: expected finite number representable in the glTF FLOAT domain")
        })
}

fn optional_number(obj: &Map<String, Value>, key: &str, path: &str) -> Result<Option<f64>> {
    obj.get(key)
        .map(|v| number(v, &field_path(path, key)))
        .transpose()
}

fn required_number(obj: &Map<String, Value>, key: &str, path: &str) -> Result<f64> {
    optional_number(obj, key, path)?
        .ok_or_else(|| field_error(path, key, "missing required number"))
}

fn number_vector(
    obj: &Map<String, Value>,
    key: &str,
    path: &str,
    size: usize,
) -> Result<Option<Vec<f64>>> {
    let Some(value) = obj.get(key) else {
        return Ok(None);
    };
    let path = field_path(path, key);
    let a = as_array(value, &path)?;
    if a.len() != size {
        return Err(format!("{path}: expected {size} components"));
    }
    a.iter()
        .enumerate()
        .map(|(i, v)| number(v, &format!("{path}/{i}")))
        .collect::<Result<Vec<f64>>>()
        .map(Some)
}

fn unit_scalar(obj: &Map<String, Value>, key: &str, path: &str) -> Result<()> {
    if optional_number(obj, key, path)?.is_some_and(|n| !(0.0..=1.0).contains(&n)) {
        return Err(field_error(path, key, "value must be in [0,1]"));
    }
    Ok(())
}

fn unit_vector(obj: &Map<String, Value>, key: &str, path: &str, size: usize) -> Result<()> {
    if number_vector(obj, key, path, size)?
        .is_some_and(|n| n.iter().any(|v| !(0.0..=1.0).contains(v)))
    {
        return Err(field_error(path, key, "components must be in [0,1]"));
    }
    Ok(())
}

fn required_object<'a>(
    obj: &'a Map<String, Value>,
    key: &str,
    path: &str,
) -> Result<&'a Map<String, Value>> {
    let v = obj
        .get(key)
        .ok_or_else(|| field_error(path, key, "missing required object"))?;
    object(v, &field_path(path, key))
}

fn nonempty<'a>(obj: &'a Map<String, Value>, key: &str, path: &str) -> Result<&'a [Value]> {
    let a = required_array(obj, key, path)?;
    if a.is_empty() {
        return Err(field_error(path, key, "required array cannot be empty"));
    }
    Ok(a)
}

fn reference(v: &Value, path: &str, len: usize) -> Result<usize> {
    let id = as_usize(v, path)?;
    if id >= len {
        return Err(format!(
            "{path}: dangling reference {id} (slot count {len})"
        ));
    }
    Ok(id)
}

fn ref_required(obj: &Map<String, Value>, key: &str, path: &str, len: usize) -> Result<usize> {
    ref_optional(obj, key, path, len)?
        .ok_or_else(|| field_error(path, key, "missing required reference"))
}

fn ref_optional(
    obj: &Map<String, Value>,
    key: &str,
    path: &str,
    len: usize,
) -> Result<Option<usize>> {
    obj.get(key)
        .map(|v| reference(v, &field_path(path, key), len))
        .transpose()
}
