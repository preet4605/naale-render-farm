//! Bounded core glTF 2.0 interchange document. The native checkpoint stores a
//! validated graph and logical buffer-view payloads, never the source container.
//! Export rebuilds both GLB chunks independently of the source's layout.

#[path = "validation.rs"]
mod validation;

use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{json, Map, Value};
use std::fmt;

type Result<T> = std::result::Result<T, String>;
pub(super) const MAX_JSON: usize = 16 * 1024 * 1024;
pub(super) const MAX_ARENA: usize = 128 * 1024 * 1024;
pub(super) const MAX_OBJECTS: usize = 65_536;
pub(super) const MAX_RECORDS: usize = 8_000_000;
pub(super) const MAX_LANES: usize = 48_000_000;
const NATIVE_SCHEMA: &str = "sculta.roundtrip.document/1";
const JSON_CHUNK: u32 = 0x4e4f_534a;
const BIN_CHUNK: u32 = 0x004e_4942;

#[derive(Clone, Debug)]
pub struct Document {
    // IDs are the slot indices in this validated scene/resource graph; they
    // survive edits/undo/repacking. Physical byte offsets are not in the graph.
    pub(super) root: Value,
    // One independent byte-exact payload per bufferView, including valid strides.
    pub(super) views: Vec<Vec<u8>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Component {
    I8,
    U8,
    I16,
    U16,
    U32,
    F32,
}

impl Component {
    fn read(id: usize, path: &str) -> Result<Self> {
        match id {
            5120 => Ok(Self::I8),
            5121 => Ok(Self::U8),
            5122 => Ok(Self::I16),
            5123 => Ok(Self::U16),
            5125 => Ok(Self::U32),
            5126 => Ok(Self::F32),
            _ => Err(format!(
                "{path}/componentType: unsupported component type {id}"
            )),
        }
    }

    pub(super) fn size(self) -> usize {
        match self {
            Self::I8 | Self::U8 => 1,
            Self::I16 | Self::U16 => 2,
            Self::U32 | Self::F32 => 4,
        }
    }

    pub(super) fn unsigned_max(self) -> Option<u32> {
        match self {
            Self::U8 => Some(u8::MAX.into()),
            Self::U16 => Some(u16::MAX.into()),
            Self::U32 => Some(u32::MAX),
            _ => None,
        }
    }

    fn can_normalize(self) -> bool {
        matches!(self, Self::I8 | Self::U8 | Self::I16 | Self::U16)
    }

    fn raw(self, bytes: &[u8]) -> f64 {
        // Accessor construction verifies all record and lane bounds once.
        match self {
            Self::I8 => f64::from(i8::from_le_bytes([bytes[0]])),
            Self::U8 => f64::from(bytes[0]),
            Self::I16 => f64::from(i16::from_le_bytes([bytes[0], bytes[1]])),
            Self::U16 => f64::from(u16::from_le_bytes([bytes[0], bytes[1]])),
            Self::U32 => f64::from(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
            Self::F32 => f64::from(f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
        }
    }

    pub(super) fn normalized(self, raw: f64) -> f64 {
        match self {
            Self::I8 => (raw / 127.0).max(-1.0),
            Self::U8 => raw / 255.0,
            Self::I16 => (raw / 32767.0).max(-1.0),
            Self::U16 => raw / 65535.0,
            _ => raw,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Shape {
    Scalar,
    Vec2,
    Vec3,
    Vec4,
    Mat2,
    Mat3,
    Mat4,
}

impl Shape {
    fn read(id: &str, path: &str) -> Result<Self> {
        match id {
            "SCALAR" => Ok(Self::Scalar),
            "VEC2" => Ok(Self::Vec2),
            "VEC3" => Ok(Self::Vec3),
            "VEC4" => Ok(Self::Vec4),
            "MAT2" => Ok(Self::Mat2),
            "MAT3" => Ok(Self::Mat3),
            "MAT4" => Ok(Self::Mat4),
            _ => Err(format!("{path}/type: unsupported accessor shape {id}")),
        }
    }

    fn dimensions(self) -> (usize, usize) {
        match self {
            Self::Scalar => (1, 1),
            Self::Vec2 => (1, 2),
            Self::Vec3 => (1, 3),
            Self::Vec4 => (1, 4),
            Self::Mat2 => (2, 2),
            Self::Mat3 => (3, 3),
            Self::Mat4 => (4, 4),
        }
    }

    pub(super) fn lanes(self) -> usize {
        let (cols, rows) = self.dimensions();
        cols * rows
    }

    fn layout(self, component: Component) -> (usize, usize) {
        let (cols, rows) = self.dimensions();
        let width = rows * component.size();
        // glTF requires the start of every matrix column to be 4-byte aligned.
        (cols, if cols == 1 { width } else { align4(width) })
    }
}

#[derive(Clone, Copy)]
pub(super) struct Accessor<'a> {
    pub(super) id: usize,
    pub(super) view: usize,
    bytes: &'a [u8],
    pub(super) offset: usize,
    pub(super) stride: usize,
    pub(super) count: usize,
    pub(super) component: Component,
    pub(super) shape: Shape,
    pub(super) normalized: bool,
    pub(super) metadata: &'a Map<String, Value>,
}

impl Accessor<'_> {
    pub(super) fn raw(self, record: usize, lane: usize) -> f64 {
        let (_, rows) = self.shape.dimensions();
        let (_, spacing) = self.shape.layout(self.component);
        let idx = self.offset
            + self.stride * record
            + spacing * (lane / rows)
            + self.component.size() * (lane % rows);
        self.component.raw(&self.bytes[idx..])
    }

    pub(super) fn path(self) -> String {
        format!("/accessors/{}", self.id)
    }
}

impl Document {
    /// Load the self-contained, embedded, uncompressed GLB 2.0 profile.
    /// No fetch, decompression extension, repair, weld, resampling, or triangulation is implicit.
    pub fn import(bytes: &[u8]) -> Result<Self> {
        let (json_bytes, bin) = chunks(bytes)?;
        let mut root = parse_json(json_bytes, "GLB JSON")?;
        let graph = object(&root, "/")?;
        validation::extensions_root(graph)?;
        let buffers = required_array(graph, "buffers", "/")?;
        if buffers.len() != 1 {
            return Err("/buffers: expected exactly one embedded GLB BIN buffer".into());
        }
        let buffer = object(&buffers[0], "/buffers/0")?;
        if buffer.contains_key("uri") {
            return Err("/buffers/0/uri: URI resources are unsupported; embed one GLB BIN buffer (including data URIs)".into());
        }
        let length = required_usize(buffer, "byteLength", "/buffers/0")?;
        if length == 0 || length > MAX_ARENA || bin.len() != align4(length) {
            return Err("/buffers/0/byteLength: inconsistent or oversized BIN chunk".into());
        }
        if bin[length..].iter().any(|&b| b != 0) {
            return Err("GLB BIN: nonzero final padding".into());
        }

        let all_views = required_array(graph, "bufferViews", "/")?;
        let mut ranges = Vec::with_capacity(all_views.len());
        let mut total: usize = 0;
        for (id, value) in all_views.iter().enumerate() {
            let path = format!("/bufferViews/{id}");
            let view = object(value, &path)?;
            if required_usize(view, "buffer", &path)? != 0 {
                return Err(format!(
                    "{path}/buffer: must reference the embedded buffer 0"
                ));
            }
            let start = optional_usize(view, "byteOffset", &path)?.unwrap_or(0);
            let size = required_usize(view, "byteLength", &path)?;
            let end = start
                .checked_add(size)
                .filter(|&n| size != 0 && n <= length)
                .ok_or_else(|| format!("{path}: buffer view range exceeds embedded BIN buffer"))?;
            total = arena_add(total, size)?;
            ranges.push((start, end));
        }

        // A repack may happen to align a malformed source. Verify source
        // alignment before discarding its placement information.
        for (id, value) in array(graph, "accessors", "/")?.iter().enumerate() {
            let path = format!("/accessors/{id}");
            let item = object(value, &path)?;
            if item.contains_key("sparse") {
                return Err(format!("{path}/sparse: sparse accessors are unsupported"));
            }
            if !item.contains_key("bufferView") {
                return Err(format!("{path}/bufferView: implicit-zero accessors are unsupported; a dense embedded view is required"));
            }
            let view = required_usize(item, "bufferView", &path)?;
            let offset = optional_usize(item, "byteOffset", &path)?.unwrap_or(0);
            let component = Component::read(required_usize(item, "componentType", &path)?, &path)?;
            let shape = Shape::read(required_str(item, "type", &path)?, &path)?;
            let (base, _) = ranges
                .get(view)
                .ok_or_else(|| format!("{path}/bufferView: dangling reference {view}"))?;
            let start = base
                .checked_add(offset)
                .ok_or_else(|| format!("{path}/byteOffset: offset overflow"))?;
            if start % component.size() != 0 || (shape.dimensions().0 > 1 && start % 4 != 0) {
                return Err(format!(
                    "{path}/byteOffset: source accessor alignment is invalid"
                ));
            }
        }
        validation::source_vertex_alignment(graph, &ranges)?;

        let root_map = root
            .as_object_mut()
            .ok_or_else(|| "GLB JSON: root is not an object".to_owned())?;
        for value in array_mut(root_map, "bufferViews")? {
            value
                .as_object_mut()
                .ok_or_else(|| "/bufferViews: expected object".to_owned())?
                .remove("byteOffset");
        }
        set_buffer_length(root_map, total)?;
        let views = ranges
            .into_iter()
            .map(|(a, b)| bin[a..b].to_vec())
            .collect();
        let doc = Self { root, views };
        doc.validate()?;
        Ok(doc)
    }

    /// Serialize the detached native document as a versioned graph and raw logical-view arena.
    pub fn snapshot(&self) -> Result<(Vec<u8>, Vec<u8>)> {
        self.validate()?;
        let encoded = serde_json::to_vec(&json!({"schema": NATIVE_SCHEMA, "graph": &self.root}))
            .map_err(|e| format!("native graph serialization: {e}"))?;
        if encoded.len() > MAX_JSON {
            return Err("native graph exceeds the JSON size budget".into());
        }
        let total = self.arena_length()?;
        let mut packed = Vec::with_capacity(total);
        for view in &self.views {
            packed.extend_from_slice(view);
        }
        Ok((encoded, packed))
    }

    /// Reopen the native graph/arena pair without accessing an original GLB.
    pub fn reopen(graph_bytes: &[u8], arena: &[u8]) -> Result<Self> {
        if arena.len() > MAX_ARENA {
            return Err("native arena exceeds size budget".into());
        }
        let mut checkpoint = parse_json(graph_bytes, "native graph")?;
        let obj = checkpoint
            .as_object_mut()
            .ok_or_else(|| "native graph: expected object".to_owned())?;
        if obj.len() != 2 || obj.get("schema").and_then(Value::as_str) != Some(NATIVE_SCHEMA) {
            return Err("native graph: invalid or unsupported checkpoint schema".into());
        }
        let root = obj
            .remove("graph")
            .ok_or_else(|| "native graph: missing graph".to_owned())?;
        let mut cursor: usize = 0;
        let all_views = required_array(object(&root, "/")?, "bufferViews", "/")?;
        let mut views = Vec::with_capacity(all_views.len());
        for (id, value) in all_views.iter().enumerate() {
            let path = format!("/bufferViews/{id}");
            let len = required_usize(object(value, &path)?, "byteLength", &path)?;
            let end = arena_add(cursor, len)?;
            let data = arena
                .get(cursor..end)
                .ok_or_else(|| format!("{path}: truncated native arena payload"))?;
            views.push(data.to_vec());
            cursor = end;
        }
        if cursor != arena.len() {
            return Err("native arena: trailing bytes do not belong to a logical view".into());
        }
        let doc = Self { root, views };
        doc.validate()?;
        Ok(doc)
    }

    /// Rebuild both GLB chunks from the validated graph and native arena alone.
    pub fn export(&self) -> Result<Vec<u8>> {
        self.validate()?;
        let mut root = self.root.clone();
        let graph = root
            .as_object_mut()
            .ok_or_else(|| "export graph root is not an object".to_owned())?;
        let mut bin = Vec::new();
        // Repack in reverse physical order to deliberately decouple logical IDs
        // from placement. Interleaved accessor lanes inside a view stay intact.
        for (id, view) in array_mut(graph, "bufferViews")?
            .iter_mut()
            .enumerate()
            .rev()
        {
            let bytes = self
                .views
                .get(id)
                .ok_or_else(|| format!("/bufferViews/{id}: payload missing"))?;
            let start = align4(bin.len());
            arena_add(start, bytes.len())?;
            bin.resize(start, 0);
            view.as_object_mut()
                .ok_or_else(|| format!("/bufferViews/{id}: expected object"))?
                .insert("byteOffset".into(), json!(start));
            bin.extend_from_slice(bytes);
        }
        set_buffer_length(graph, bin.len())?;
        bin.resize(align4(bin.len()), 0);
        let mut encoded = serde_json::to_vec(&root).map_err(|e| format!("GLB export JSON: {e}"))?;
        if align4(encoded.len()) > MAX_JSON {
            return Err("GLB export JSON exceeds size budget".into());
        }
        encoded.resize(align4(encoded.len()), b' ');
        let length = 28 + encoded.len() + bin.len();
        let as_u32 = |n: usize| u32::try_from(n).map_err(|_| "GLB output exceeds u32".to_owned());
        let mut glb = Vec::with_capacity(length);
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&as_u32(length)?.to_le_bytes());
        glb.extend_from_slice(&as_u32(encoded.len())?.to_le_bytes());
        glb.extend_from_slice(&JSON_CHUNK.to_le_bytes());
        glb.extend_from_slice(&encoded);
        glb.extend_from_slice(&as_u32(bin.len())?.to_le_bytes());
        glb.extend_from_slice(&BIN_CHUNK.to_le_bytes());
        glb.extend_from_slice(&bin);
        Ok(glb)
    }

    pub fn validate(&self) -> Result<()> {
        validation::graph(self)
    }

    pub fn inventory(&self) -> Value {
        let list = |key: &str| self.root[key].as_array().map_or(&[][..], Vec::as_slice);
        let named_id = |id: usize, v: &Value| json!({"id": id, "name": v["name"]});
        let scenes: Vec<_> = list("scenes")
            .iter()
            .enumerate()
            .map(|(id, s)| json!({"id": id, "name": s["name"], "nodes": s["nodes"]}))
            .collect();
        let nodes: Vec<_> = list("nodes")
            .iter()
            .enumerate()
            .map(|(id, n)| {
                let mut observation = json!({
                    "id": id, "name": n["name"], "mesh": n["mesh"],
                    "skin": n["skin"], "children": n["children"],
                });
                for key in [
                    "camera",
                    "matrix",
                    "translation",
                    "rotation",
                    "scale",
                    "weights",
                ] {
                    if let Some(v) = n.get(key) {
                        observation[key] = v.clone();
                    }
                }
                observation
            })
            .collect();
        let meshes: Vec<_> = list("meshes")
            .iter()
            .enumerate()
            .map(|(id, m)| {
                let primitives: Vec<_> = m["primitives"]
                    .as_array()
                    .map_or(&[][..], Vec::as_slice)
                    .iter()
                    .enumerate()
                    .map(|(pid, p)| {
                        let pos = p["attributes"]["POSITION"]
                            .as_u64()
                            .and_then(|i| list("accessors").get(i as usize));
                        json!({
                            "id": pid, "mode": p["mode"].as_u64().unwrap_or(4),
                            "material": p["material"], "indices": p["indices"],
                            "attributes": p["attributes"], "vertexCount": pos.map(|a| &a["count"]),
                            "positionMin": pos.map(|a| &a["min"]), "positionMax": pos.map(|a| &a["max"]),
                        })
                    })
                    .collect();
                json!({"id": id, "name": m["name"], "primitives": primitives})
            })
            .collect();
        let skins: Vec<_> = list("skins")
            .iter()
            .enumerate()
            .map(|(id, s)| json!({"id": id, "name": s["name"], "joints": s["joints"], "skeleton": s["skeleton"], "inverseBindMatrices": s["inverseBindMatrices"]}))
            .collect();
        let animations: Vec<_> = list("animations")
            .iter()
            .enumerate()
            .map(|(id, a)| {
                json!({
                    "id": id, "name": a["name"],
                    "channels": a["channels"].as_array().map_or(0, Vec::len),
                    "samplers": a["samplers"].as_array().map_or(0, Vec::len),
                })
            })
            .collect();
        let materials: Vec<_> = list("materials")
            .iter()
            .enumerate()
            .map(|(id, mat)| named_id(id, mat))
            .collect();
        json!({
            "profile": "sculta-roundtrip/core-embedded-glb2",
            "defaultScene": self.root["scene"],
            "scenes": scenes, "nodes": nodes, "meshes": meshes, "materials": materials,
            "skins": skins, "animations": animations,
            "counts": {
                "scenes": scenes.len(), "nodes": nodes.len(), "meshes": meshes.len(),
                "materials": materials.len(), "skins": skins.len(), "animations": animations.len(),
                "accessors": list("accessors").len(), "bufferViews": self.views.len(),
                "textures": list("textures").len(), "images": list("images").len(),
            },
        })
    }

    pub(super) fn accessor(&self, id: usize) -> Result<Accessor<'_>> {
        let path = format!("/accessors/{id}");
        let root = object(&self.root, "/")?;
        let all = array(root, "accessors", "/")?;
        let item = all
            .get(id)
            .ok_or_else(|| format!("{path}: dangling accessor reference"))?;
        let obj = object(item, &path)?;
        if obj.contains_key("sparse") {
            return Err(format!("{path}/sparse: sparse accessors are unsupported"));
        }
        if !obj.contains_key("bufferView") {
            return Err(format!("{path}/bufferView: implicit-zero accessors are unsupported; a dense embedded view is required"));
        }
        let view = required_usize(obj, "bufferView", &path)?;
        let view_path = format!("/bufferViews/{view}");
        let view_obj = object(
            array(root, "bufferViews", "/")?
                .get(view)
                .ok_or_else(|| format!("{path}/bufferView: dangling reference {view}"))?,
            &view_path,
        )?;
        let data = self
            .views
            .get(view)
            .ok_or_else(|| format!("{view_path}: missing arena payload"))?;
        let component = Component::read(required_usize(obj, "componentType", &path)?, &path)?;
        let shape = Shape::read(required_str(obj, "type", &path)?, &path)?;
        let count = required_usize(obj, "count", &path)?;
        if !(1..=MAX_RECORDS).contains(&count) {
            return Err(format!("{path}/count: empty or exceeds record budget"));
        }
        let normalized = optional_bool(obj, "normalized", &path)?.unwrap_or(false);
        if normalized && !component.can_normalize() {
            return Err(format!(
                "{path}/normalized: component type is not normalizable"
            ));
        }
        let offset = optional_usize(obj, "byteOffset", &path)?.unwrap_or(0);
        let (cols, col_stride) = shape.layout(component);
        let stride =
            optional_usize(view_obj, "byteStride", &view_path)?.unwrap_or(cols * col_stride);
        if stride < cols * col_stride
            || stride % component.size() != 0
            || offset % component.size() != 0
            || (cols > 1 && (offset % 4 != 0 || stride % 4 != 0))
        {
            return Err(format!(
                "{path}: byteOffset/stride is not aligned to the accessor layout"
            ));
        }
        // Matrix padding is implicit after each column, but may be omitted at
        // the end of the final element if no following data needs it.
        let last_len = (cols - 1) * col_stride + shape.dimensions().1 * component.size();
        let end = (count - 1)
            .checked_mul(stride)
            .and_then(|n| n.checked_add(offset))
            .and_then(|n| n.checked_add(last_len))
            .filter(|&n| n <= data.len());
        if end.is_none() {
            return Err(format!(
                "{path}: accessor data exceeds logical buffer view bounds"
            ));
        }
        Ok(Accessor {
            id,
            view,
            bytes: data,
            offset,
            stride,
            count,
            component,
            shape,
            normalized,
            metadata: obj,
        })
    }

    pub(super) fn read_f32<const N: usize>(&self, id: usize) -> Result<Vec<[f32; N]>> {
        let a = self.accessor(id)?;
        if a.component != Component::F32 || a.shape.lanes() != N || a.normalized {
            return Err(format!(
                "/accessors/{id}: not a {N}-lane unnormalized FLOAT accessor"
            ));
        }
        Ok((0..a.count)
            .map(|i| std::array::from_fn(|j| a.raw(i, j) as f32))
            .collect())
    }

    pub(super) fn read_indices(&self, id: usize) -> Result<Vec<u32>> {
        let a = self.accessor(id)?;
        if a.shape != Shape::Scalar || a.normalized || a.component.unsigned_max().is_none() {
            return Err(format!(
                "/accessors/{id}: expected unsigned unnormalized SCALAR indices"
            ));
        }
        Ok((0..a.count).map(|i| a.raw(i, 0) as u32).collect())
    }

    pub(super) fn append_f32<const N: usize>(
        &mut self,
        records: &[[f32; N]],
        is_position: bool,
    ) -> Result<usize> {
        let shape = match N {
            1 => "SCALAR",
            2 => "VEC2",
            3 => "VEC3",
            4 => "VEC4",
            _ => return Err("new FLOAT vertex accessor: unsupported lane count".into()),
        };
        if is_position && N != 3 {
            return Err("new POSITION accessor must have three FLOAT lanes".into());
        }
        let len = new_payload_length(records.len(), N * 4)?;
        self.check_new_payload(len)?;
        let mut bytes = Vec::with_capacity(len);
        let mut min = [f32::INFINITY; N];
        let mut max = [f32::NEG_INFINITY; N];
        for record in records {
            for (lane, &v) in record.iter().enumerate() {
                if !v.is_finite() {
                    return Err("new FLOAT vertex accessor contains a non-finite component".into());
                }
                min[lane] = min[lane].min(v);
                max[lane] = max[lane].max(v);
                bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        let mut a = json!({"componentType": 5126, "type": shape, "count": records.len()});
        if is_position {
            // Serialize f64 versions, representing each authored f32 bit-exactly.
            a["min"] = json!(min.map(f64::from).as_slice());
            a["max"] = json!(max.map(f64::from).as_slice());
        }
        self.append(a, bytes, 34962)
    }

    pub(super) fn append_indices(&mut self, records: &[u32]) -> Result<usize> {
        let max = records
            .iter()
            .copied()
            .max()
            .ok_or_else(|| "new index accessor is empty".to_owned())?;
        if max == u32::MAX {
            return Err("new index accessor contains the reserved u32 restart index".into());
        }
        let narrow = max < u16::MAX.into();
        let len = new_payload_length(records.len(), if narrow { 2 } else { 4 })?;
        self.check_new_payload(len)?;
        let mut bytes = Vec::with_capacity(len);
        for &i in records {
            if narrow {
                bytes.extend_from_slice(&(i as u16).to_le_bytes());
            } else {
                bytes.extend_from_slice(&i.to_le_bytes());
            }
        }
        let component = if narrow { 5123 } else { 5125 };
        self.append(
            json!({"componentType": component, "type": "SCALAR", "count": records.len()}),
            bytes,
            34963,
        )
    }

    fn append(&mut self, mut accessor: Value, data: Vec<u8>, target: u32) -> Result<usize> {
        let len = self.check_new_payload(data.len())?;
        let view_id = self.views.len();
        let root = self
            .root
            .as_object_mut()
            .ok_or_else(|| "append: graph root is not an object".to_owned())?;
        let accessor_id = array(root, "accessors", "/")?.len();
        if accessor_id >= MAX_OBJECTS || view_id >= MAX_OBJECTS {
            return Err("append: accessor/view slot budget exceeded".into());
        }
        accessor["bufferView"] = json!(view_id);
        // Caller edits a private clone; the immutable previous revision is never touched.
        set_buffer_length(root, len)?;
        array_mut(root, "bufferViews")?.push(json!({
            "buffer": 0, "byteLength": data.len(), "target": target,
        }));
        array_mut(root, "accessors")?.push(accessor);
        self.views.push(data);
        Ok(accessor_id)
    }

    fn check_new_payload(&self, len: usize) -> Result<usize> {
        arena_add(self.arena_length()?, len)
    }

    fn arena_length(&self) -> Result<usize> {
        self.views
            .iter()
            .try_fold(0, |total, v| arena_add(total, v.len()))
    }
}

fn new_payload_length(count: usize, bytes_per_record: usize) -> Result<usize> {
    if count == 0 || count > MAX_RECORDS {
        return Err("new accessor is empty or exceeds the record budget".into());
    }
    count
        .checked_mul(bytes_per_record)
        .filter(|&len| len <= MAX_ARENA)
        .ok_or_else(|| "new accessor exceeds the native arena budget".to_owned())
}

pub(super) fn arena_add(total: usize, additional: usize) -> Result<usize> {
    total
        .checked_add(additional)
        .filter(|&v| v <= MAX_ARENA)
        .ok_or_else(|| "logical buffer-view arena exceeds size budget".to_owned())
}

fn chunks(bytes: &[u8]) -> Result<(&[u8], &[u8])> {
    if bytes.len() < 28 || bytes.len() > 28 + MAX_JSON + MAX_ARENA {
        return Err("GLB: missing container/chunks or exceeds profile byte budget".into());
    }
    if bytes.get(..4) != Some(b"glTF") {
        return Err(
            "GLB: expected glTF magic; JSON .gltf and other formats are unsupported".into(),
        );
    }
    if le_u32(bytes, 4)? != 2 {
        return Err("GLB: only binary glTF container version 2 is supported".into());
    }
    if le_u32(bytes, 8)? as usize != bytes.len() {
        return Err("GLB: container length does not match input size".into());
    }
    let json_len = le_u32(bytes, 12)? as usize;
    if le_u32(bytes, 16)? != JSON_CHUNK || json_len == 0 || json_len > MAX_JSON || json_len % 4 != 0
    {
        return Err("GLB: required first JSON chunk is invalid or oversized".into());
    }
    let json_end = 20 + json_len;
    let json = bytes
        .get(20..json_end)
        .ok_or_else(|| "GLB: JSON chunk is truncated".to_owned())?;
    let bin_len = le_u32(bytes, json_end)? as usize;
    if le_u32(bytes, json_end + 4)? != BIN_CHUNK
        || bin_len == 0
        || bin_len > MAX_ARENA
        || bin_len % 4 != 0
    {
        return Err("GLB: expected exactly one aligned embedded BIN chunk".into());
    }
    let bin_offset = json_end + 8;
    if bin_offset.checked_add(bin_len) != Some(bytes.len()) {
        return Err("GLB: BIN length mismatch or unsupported extra chunks".into());
    }
    Ok((json, &bytes[bin_offset..]))
}

fn le_u32(bytes: &[u8], offset: usize) -> Result<u32> {
    let lane = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| "GLB: truncated chunk header".to_owned())?;
    Ok(u32::from_le_bytes([lane[0], lane[1], lane[2], lane[3]]))
}

fn align4(n: usize) -> usize {
    (n + 3) & !3
}

fn parse_json(bytes: &[u8], purpose: &str) -> Result<Value> {
    if bytes.is_empty() || bytes.len() > MAX_JSON {
        return Err(format!("{purpose}: empty or exceeds JSON byte budget"));
    }
    let mut de = serde_json::Deserializer::from_slice(bytes);
    let StrictValue(value) =
        StrictValue::deserialize(&mut de).map_err(|e| format!("{purpose}: {e}"))?;
    de.end().map_err(|e| format!("{purpose}: {e}"))?;
    Ok(value)
}

/// Similar to serde_json's Value visitor, but rejects duplicate object keys.
struct StrictValue(Value);

impl<'de> Deserialize<'de> for StrictValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct StrictVisitor;

        impl<'de> Visitor<'de> for StrictVisitor {
            type Value = StrictValue;

            fn expecting(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt.write_str("unambiguous JSON")
            }

            fn visit_bool<E: de::Error>(self, v: bool) -> std::result::Result<Self::Value, E> {
                Ok(StrictValue(Value::Bool(v)))
            }

            fn visit_i64<E: de::Error>(self, v: i64) -> std::result::Result<Self::Value, E> {
                Ok(StrictValue(Value::from(v)))
            }

            fn visit_u64<E: de::Error>(self, v: u64) -> std::result::Result<Self::Value, E> {
                Ok(StrictValue(Value::from(v)))
            }

            fn visit_f64<E: de::Error>(self, v: f64) -> std::result::Result<Self::Value, E> {
                serde_json::Number::from_f64(v)
                    .map(Value::Number)
                    .map(StrictValue)
                    .ok_or_else(|| de::Error::custom("non-finite JSON value"))
            }

            fn visit_str<E: de::Error>(self, v: &str) -> std::result::Result<Self::Value, E> {
                self.visit_string(v.to_owned())
            }

            fn visit_string<E: de::Error>(self, v: String) -> std::result::Result<Self::Value, E> {
                Ok(StrictValue(Value::String(v)))
            }

            fn visit_unit<E: de::Error>(self) -> std::result::Result<Self::Value, E> {
                Ok(StrictValue(Value::Null))
            }

            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                let mut values = Vec::new();
                while let Some(StrictValue(next)) = seq.next_element()? {
                    if values.len() == MAX_OBJECTS {
                        return Err(de::Error::custom("JSON array exceeds element budget"));
                    }
                    values.push(next);
                }
                Ok(StrictValue(Value::Array(values)))
            }

            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                let mut values = Map::new();
                while let Some((key, StrictValue(next))) =
                    map.next_entry::<String, StrictValue>()?
                {
                    if values.len() == MAX_OBJECTS {
                        return Err(de::Error::custom("JSON object exceeds field budget"));
                    }
                    if values.contains_key(&key) {
                        return Err(de::Error::custom(format!("duplicate JSON field {key:?}")));
                    }
                    values.insert(key, next);
                }
                Ok(StrictValue(Value::Object(values)))
            }
        }

        deserializer.deserialize_any(StrictVisitor)
    }
}

pub(super) fn object<'a>(value: &'a Value, path: &str) -> Result<&'a Map<String, Value>> {
    value
        .as_object()
        .ok_or_else(|| format!("{path}: expected object"))
}

pub(super) fn as_usize(value: &Value, path: &str) -> Result<usize> {
    value
        .as_u64()
        .and_then(|v| usize::try_from(v).ok())
        .ok_or_else(|| {
            format!("{path}: expected a nonnegative integer token in the native profile")
        })
}

pub(super) fn required_usize(obj: &Map<String, Value>, key: &str, path: &str) -> Result<usize> {
    optional_usize(obj, key, path)?
        .ok_or_else(|| field_error(path, key, "missing required integer"))
}

pub(super) fn optional_usize(
    obj: &Map<String, Value>,
    key: &str,
    path: &str,
) -> Result<Option<usize>> {
    obj.get(key)
        .map(|v| as_usize(v, &field_path(path, key)))
        .transpose()
}

pub(super) fn required_str<'a>(
    obj: &'a Map<String, Value>,
    key: &str,
    path: &str,
) -> Result<&'a str> {
    optional_str(obj, key, path)?.ok_or_else(|| field_error(path, key, "missing required string"))
}

pub(super) fn optional_str<'a>(
    obj: &'a Map<String, Value>,
    key: &str,
    path: &str,
) -> Result<Option<&'a str>> {
    obj.get(key)
        .map(|v| {
            v.as_str()
                .ok_or_else(|| field_error(path, key, "expected string"))
        })
        .transpose()
}

pub(super) fn optional_bool(
    obj: &Map<String, Value>,
    key: &str,
    path: &str,
) -> Result<Option<bool>> {
    obj.get(key)
        .map(|v| {
            v.as_bool()
                .ok_or_else(|| field_error(path, key, "expected boolean"))
        })
        .transpose()
}

pub(super) fn array<'a>(obj: &'a Map<String, Value>, key: &str, path: &str) -> Result<&'a [Value]> {
    match obj.get(key) {
        None => Ok(&[]),
        Some(v) => as_array(v, &field_path(path, key)),
    }
}

pub(super) fn required_array<'a>(
    obj: &'a Map<String, Value>,
    key: &str,
    path: &str,
) -> Result<&'a [Value]> {
    let v = obj
        .get(key)
        .ok_or_else(|| field_error(path, key, "missing required array"))?;
    as_array(v, &field_path(path, key))
}

pub(super) fn as_array<'a>(value: &'a Value, path: &str) -> Result<&'a [Value]> {
    let a = value
        .as_array()
        .ok_or_else(|| format!("{path}: expected array"))?;
    if a.len() > MAX_OBJECTS {
        return Err(format!("{path}: array exceeds the slot budget"));
    }
    Ok(a)
}

fn array_mut<'a>(obj: &'a mut Map<String, Value>, key: &str) -> Result<&'a mut Vec<Value>> {
    obj.get_mut(key)
        .and_then(Value::as_array_mut)
        .ok_or_else(|| format!("/{key}: expected array"))
}

fn set_buffer_length(graph: &mut Map<String, Value>, len: usize) -> Result<()> {
    let buffer = array_mut(graph, "buffers")?
        .first_mut()
        .and_then(Value::as_object_mut)
        .ok_or_else(|| "/buffers/0: missing embedded buffer declaration".to_owned())?;
    buffer.insert("byteLength".into(), json!(len));
    Ok(())
}

pub(super) fn field_path(path: &str, key: &str) -> String {
    format!("{}/{key}", path.trim_end_matches('/'))
}

pub(super) fn field_error(path: &str, key: &str, why: &str) -> String {
    format!("{}: {why}", field_path(path, key))
}

#[cfg(test)]
mod tests {
    use super::{align4, chunks, parse_json, Document, BIN_CHUNK, JSON_CHUNK};
    use serde_json::{json, Value};

    fn emit(value: &Value, bin: &[u8]) -> Vec<u8> {
        let mut js = serde_json::to_vec(value).expect("encode test JSON");
        js.resize(align4(js.len()), b' ');
        let length = 28 + js.len() + align4(bin.len());
        let mut out = Vec::from(b"glTF".as_slice());
        for field in [2, length as u32, js.len() as u32, JSON_CHUNK] {
            out.extend_from_slice(&field.to_le_bytes());
        }
        out.extend_from_slice(&js);
        out.extend_from_slice(&(align4(bin.len()) as u32).to_le_bytes());
        out.extend_from_slice(&BIN_CHUNK.to_le_bytes());
        out.extend_from_slice(bin);
        out.resize(length, 0);
        out
    }

    fn triangle() -> (Value, Vec<u8>) {
        let mut bytes = Vec::new();
        for (i, p) in [[0.0f32, -0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]
            .iter()
            .enumerate()
        {
            for c in p {
                bytes.extend_from_slice(&c.to_le_bytes());
            }
            bytes.extend_from_slice(&(i as u16 * 30000).to_le_bytes());
            bytes.extend_from_slice(&65535u16.to_le_bytes());
            bytes.extend_from_slice(&[7, 11, 19, i as u8]); // exact interleave padding
        }
        bytes.extend_from_slice(&[0, 0, 1, 0, 2, 0]);
        (
            json!({
                "asset": {"version": "2.0", "extras": {"extensions": {"OPAQUE": true}}},
                "scene": 0,
                "scenes": [{"nodes": [0]}],
                "nodes": [{"mesh": 0, "rotation": [0.0, 0.7071067811865475, 0.0, 0.7071067811865476]}],
                "meshes": [{"primitives": [{"attributes": {"POSITION": 0, "TEXCOORD_0": 1}, "indices": 2}]}],
                "buffers": [{"byteLength": bytes.len()}],
                "bufferViews": [
                    {"buffer": 0, "byteOffset": 0, "byteLength": 60, "byteStride": 20, "target": 34962},
                    {"buffer": 0, "byteOffset": 60, "byteLength": 6, "target": 34963}
                ],
                "accessors": [
                    {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0,0,0], "max": [1,1,0]},
                    {"bufferView": 0, "byteOffset": 12, "componentType": 5123, "normalized": true, "count": 3, "type": "VEC2"},
                    {"bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR"}
                ]
            }),
            bytes,
        )
    }

    fn attach(root: &mut Value, bin: &mut Vec<u8>, bytes: &[u8], mut view: Value) -> usize {
        let offset = align4(bin.len());
        bin.resize(offset, 0);
        bin.extend_from_slice(bytes);
        root["buffers"][0]["byteLength"] = json!(bin.len());
        view["buffer"] = json!(0);
        view["byteLength"] = json!(bytes.len());
        view["byteOffset"] = json!(offset);
        let list = root["bufferViews"].as_array_mut().expect("test views");
        let id = list.len();
        list.push(view);
        id
    }

    fn choose_accessor(root: &mut Value, a: Value) -> usize {
        let list = root["accessors"].as_array_mut().expect("test accessors");
        let id = list.len();
        list.push(a);
        id
    }

    fn floats(values: &[f32]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    #[test]
    fn detached_noop_rebuilds_physical_layout_and_preserves_logical_lanes() {
        let (j, packed_source) = triangle();
        let source = emit(&j, &packed_source);
        let doc = Document::import(&source).expect("test triangle parses");
        assert_eq!(
            doc.read_f32::<3>(0).expect("positions")[0][1].to_bits(),
            (-0.0f32).to_bits()
        );
        let uv = doc.accessor(1).expect("typed UVs");
        assert!(uv.normalized);
        assert_eq!(uv.raw(2, 0), 60000.0);
        assert_eq!(uv.raw(2, 1), 65535.0);
        assert_eq!(doc.read_indices(2).expect("indices"), vec![0, 1, 2]);

        let (graph, arena) = doc.snapshot().expect("save native graph+arena");
        assert_eq!(arena, packed_source);
        let stored = parse_json(&graph, "native test").expect("graph JSON");
        assert!(stored["graph"]["bufferViews"][0]
            .get("byteOffset")
            .is_none());
        assert!(stored["graph"]["bufferViews"][1]
            .get("byteOffset")
            .is_none());
        let native = Document::reopen(&graph, &arena).expect("reopen with only project artifacts");
        assert_eq!(doc.root, native.root);
        assert_eq!(doc.snapshots_for_test(), native.snapshots_for_test());
        let exported = native.export().expect("new GLB");
        assert_ne!(source, exported);
        let (new_json, _) = chunks(&exported).expect("export chunks");
        let new_graph = parse_json(new_json, "test export").expect("export graph");
        assert_eq!(new_graph["bufferViews"][1]["byteOffset"], 0);
        assert_eq!(new_graph["bufferViews"][0]["byteOffset"], 8);
        let imported_again = Document::import(&exported).expect("another GLB reader");
        assert_eq!(imported_again.root, native.root);
        assert_eq!(imported_again.views, native.views);
        assert_eq!(
            native.export().expect("same source-detached export"),
            exported
        );
    }

    #[test]
    fn new_accessors_do_not_change_original_views_and_produce_valid_bounds() {
        let (j, bin) = triangle();
        let doc = Document::import(&emit(&j, &bin)).expect("import");
        let mut editable = doc.clone();
        let pos = editable
            .append_f32(&[[0.0, 0.0, -0.5], [1.0, 0.0, 0.0], [0.0, 1.0, 0.5]], true)
            .expect("geometry");
        let indices = editable.append_indices(&[2, 1, 0]).expect("indices");
        editable.root["meshes"][0]["primitives"][0]["attributes"]["POSITION"] = json!(pos);
        editable.root["meshes"][0]["primitives"][0]["indices"] = json!(indices);
        assert!(editable.views.starts_with(&doc.views));
        assert_eq!(
            editable.root["accessors"][pos]["min"],
            json!([0.0, 0.0, -0.5])
        );
        assert_eq!(
            editable.read_indices(indices).expect("editable indices"),
            vec![2, 1, 0]
        );
        assert_eq!(
            editable.read_f32::<3>(pos).expect("editable positions")[0][2],
            -0.5
        );
        Document::import(&editable.export().expect("edited export")).expect("edited reimport");
        let checkpoint = doc.snapshots_for_test();
        let restored = Document::reopen(&checkpoint.0, &checkpoint.1).expect("restored");
        assert_eq!(
            restored.export().expect("undo output"),
            doc.export().expect("original output")
        );
        assert_eq!(restored.snapshots_for_test(), checkpoint);
    }

    #[test]
    fn rejects_unsupported_and_malformed_without_repair_or_network_access() {
        let (j, bin) = triangle();
        for (mutated, expected) in [
            (
                {
                    let mut m = j.clone();
                    m["extensionsRequired"] = json!(["KHR_draco_mesh_compression"]);
                    m
                },
                "/extensionsRequired/0",
            ),
            (
                {
                    let mut m = j.clone();
                    m["meshes"][0]["primitives"][0]["extensions"] = json!({"VENDOR_geometry": {}});
                    m
                },
                "/meshes/0/primitives/0/extensions/VENDOR_geometry",
            ),
            (
                {
                    let mut m = j.clone();
                    m["accessors"][0]["sparse"] = json!({});
                    m
                },
                "/accessors/0/sparse",
            ),
            (
                {
                    let mut m = j.clone();
                    m["accessors"][0]
                        .as_object_mut()
                        .expect("test accessor")
                        .remove("bufferView");
                    m
                },
                "/accessors/0/bufferView",
            ),
            (
                {
                    let mut m = j.clone();
                    m["buffers"][0]["uri"] = json!("../never-read.bin");
                    m
                },
                "/buffers/0/uri",
            ),
            (
                {
                    let mut m = j.clone();
                    m["images"] = json!([{"uri": "https://example.invalid/image.png"}]);
                    m
                },
                "/images/0/uri",
            ),
            (
                {
                    let mut m = j.clone();
                    m["accessors"][0]["count"] = json!(300);
                    m
                },
                "/accessors/0",
            ),
            (
                {
                    let mut m = j.clone();
                    m["accessors"][0]["max"] = json!([2, 1, 0]);
                    m
                },
                "/accessors/0/max/0",
            ),
            (
                {
                    let mut m = j.clone();
                    m["meshes"][0]["primitives"][0]["mode"] = json!(4.0);
                    m
                },
                "/meshes/0/primitives/0/mode",
            ),
            (
                {
                    let mut m = j.clone();
                    m["accessors"][0]["type"] = json!("VEC2");
                    m
                },
                "/accessors/0",
            ),
            (
                {
                    let mut m = j.clone();
                    m["bufferViews"][0]["byteOffset"] = json!(2);
                    m
                },
                "/accessors/0/byteOffset",
            ),
            (
                {
                    let mut m = j.clone();
                    m["nodes"] = json!([{"children": [1]}, {"children": [0]}]);
                    m
                },
                "/nodes: cyclic",
            ),
        ] {
            let failure = Document::import(&emit(&mutated, &bin)).expect_err("must fail closed");
            assert!(
                failure.contains(expected),
                "{failure:?} does not cite {expected:?}"
            );
        }
        assert!(parse_json(br#"{"a":1,"b":{"inner":1,"inner":2}}"#, "test")
            .expect_err("duplicate keys rejected")
            .contains("duplicate JSON field"));
        let mut invalid_index = bin.clone();
        invalid_index[64] = 255;
        invalid_index[65] = 255;
        assert!(Document::import(&emit(&j, &invalid_index))
            .expect_err("reserved index")
            .contains("index 65535"));
        let valid = Document::import(&emit(&j, &bin)).expect("valid baseline");
        let (graph, mut arena) = valid.snapshot().expect("baseline checkpoint");
        arena.push(0);
        assert!(Document::reopen(&graph, &arena)
            .expect_err("trailing bytes")
            .contains("trailing bytes"));
        arena.truncate(arena.len() - 2);
        assert!(Document::reopen(&graph, &arena)
            .expect_err("truncated arena")
            .contains("truncated native arena"));
    }

    #[test]
    fn rejects_nonunit_base_normals_and_tangents_or_wrong_handedness() {
        let (mut j, mut bin) = triangle();
        let n = attach(
            &mut j,
            &mut bin,
            &floats(&[0.0, 0.6, 0.8, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0]),
            json!({"target": 34962}),
        );
        let t = attach(
            &mut j,
            &mut bin,
            &floats(&[1.0, 0.0, 0.0, -1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, -1.0]),
            json!({"target": 34962}),
        );
        let na = choose_accessor(
            &mut j,
            json!({"bufferView": n, "componentType": 5126, "count": 3, "type": "VEC3"}),
        );
        let ta = choose_accessor(
            &mut j,
            json!({"bufferView": t, "componentType": 5126, "count": 3, "type": "VEC4"}),
        );
        let attrs = &mut j["meshes"][0]["primitives"][0]["attributes"];
        attrs["NORMAL"] = json!(na);
        attrs["TANGENT"] = json!(ta);
        let offset = |v| {
            j["bufferViews"][v]["byteOffset"]
                .as_u64()
                .expect("test offset") as usize
        };
        let valid =
            Document::import(&emit(&j, &bin)).expect("unit FLOAT directions and signed handedness");
        assert!(Document::import(&valid.export().expect("valid export")).is_ok());
        for (at, value, expected) in [
            (
                offset(n) + 20,
                2.0f32,
                "/meshes/0/primitives/0/attributes/NORMAL: nonunit XYZ",
            ),
            (
                offset(t) + 16,
                2.0f32,
                "/meshes/0/primitives/0/attributes/TANGENT: nonunit XYZ",
            ),
            (
                offset(t) + 12,
                -0.5f32,
                "/meshes/0/primitives/0/attributes/TANGENT: invalid tangent handedness",
            ),
        ] {
            let mut malformed = bin.clone();
            malformed[at..at + 4].copy_from_slice(&value.to_le_bytes());
            let error = Document::import(&emit(&j, &malformed))
                .expect_err("bad direction must refuse import");
            assert!(
                error.contains(expected),
                "{error:?} is missing {expected:?}"
            );
        }
    }

    #[test]
    fn embedded_images_are_decoded_bounded_and_preserved_by_byte() {
        let (mut j, mut bin) = triangle();
        let png =
            sculta_tex::png_encode::encode_png_rgba8(1, 1, &[23, 41, 52, 255]).expect("test PNG");
        let view = attach(&mut j, &mut bin, &png, json!({}));
        j["images"] = json!([{"mimeType": "image/png", "bufferView": view}]);
        j["textures"] = json!([{"source": 0}]);
        j["materials"] =
            json!([{"pbrMetallicRoughness": {"baseColorTexture": {"index": 0, "texCoord": 0}}}]);
        j["meshes"][0]["primitives"][0]["material"] = json!(0);
        let doc = Document::import(&emit(&j, &bin)).expect("valid PNG");
        assert_eq!(doc.views[view], png);
        let exported =
            Document::import(&doc.export().expect("fresh GLB")).expect("import repacked PNG");
        assert_eq!(exported.views[view], png);
        let start = j["bufferViews"][view]["byteOffset"]
            .as_u64()
            .expect("test offset") as usize;
        let mut oversized = bin.clone();
        oversized[start + 16..start + 20].copy_from_slice(&100000u32.to_be_bytes());
        assert!(Document::import(&emit(&j, &oversized))
            .expect_err("oversize image")
            .contains("image dimensions"));
        let mut bad_crc = bin;
        bad_crc[start + 30] ^= 1;
        assert!(Document::import(&emit(&j, &bad_crc))
            .expect_err("bad image CRC")
            .contains("invalid or unsupported PNG"));
        j["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]["texCoord"] = json!(1);
        assert!(Document::import(&exported.export().expect("unmodified output")).is_ok());
        let mut invalid = doc;
        invalid.root["materials"] = j["materials"].clone();
        assert!(invalid
            .validate()
            .expect_err("texture UV absent")
            .contains("absent TEXCOORD_1"));
    }

    #[test]
    fn preserves_quantized_weights_palette_and_full_cubic_sampler() {
        let (mut j, mut bin) = triangle();
        j["scenes"][0]["nodes"] = json!([0, 1]);
        j["nodes"] =
            json!([{"mesh":0,"skin":0},{"name":"Root","children":[2]},{"name":"Animated child"}]);
        let joint_view = attach(
            &mut j,
            &mut bin,
            &[1, 0, 0, 0, 0, 1, 0, 0, 1, 0, 0, 0],
            json!({"target":34962}),
        );
        let weight_view = attach(
            &mut j,
            &mut bin,
            &[63, 192, 0, 0, 255, 0, 0, 0, 254, 1, 0, 0],
            json!({"target":34962}),
        );
        let j_access = choose_accessor(
            &mut j,
            json!({"bufferView":joint_view,"componentType":5121,"type":"VEC4","count":3}),
        );
        let w_access = choose_accessor(
            &mut j,
            json!({"bufferView":weight_view,"componentType":5121,"type":"VEC4","count":3,"normalized":true}),
        );
        j["meshes"][0]["primitives"][0]["attributes"]["JOINTS_0"] = json!(j_access);
        j["meshes"][0]["primitives"][0]["attributes"]["WEIGHTS_0"] = json!(w_access);
        j["skins"] = json!([{"joints":[2,1],"skeleton":1}]);

        let time_view = attach(&mut j, &mut bin, &floats(&[0.0, 1.0]), json!({}));
        let values = [
            0.0, 0.0, 0.0, 0.0, // input tangent
            0.0, 0.0, 0.0, 1.0, // value
            0.0, 1.0, 0.0, 5.0, // output tangent, not a quaternion
            0.0, 0.0, 3.0, 0.0, // input tangent, not a quaternion
            0.0, 1.0, 0.0, 0.0, // value
            0.0, 0.0, 0.0, 0.0, // output tangent
        ];
        let value_view = attach(&mut j, &mut bin, &floats(&values), json!({}));
        let time_access = choose_accessor(
            &mut j,
            json!({"bufferView":time_view,"componentType":5126,"type":"SCALAR","count":2,"min":[0.0],"max":[1.0]}),
        );
        let value_access = choose_accessor(
            &mut j,
            json!({"bufferView":value_view,"componentType":5126,"type":"VEC4","count":6}),
        );
        j["animations"] = json!([{
            "name": "Synthetic Contact",
            "samplers": [{"input":time_access,"output":value_access,"interpolation":"CUBICSPLINE"}],
            "channels": [{"sampler":0,"target":{"node":2,"path":"rotation"}}]
        }]);

        let imported = Document::import(&emit(&j, &bin)).expect("authored rig and cubic curve");
        let restored =
            Document::import(&imported.export().expect("export rig")).expect("roundtrip rig");
        assert_eq!(restored.root["skins"][0]["joints"], json!([2, 1]));
        assert_eq!(restored.root["animations"], j["animations"]);
        assert_eq!(
            restored.views[weight_view],
            vec![63, 192, 0, 0, 255, 0, 0, 0, 254, 1, 0, 0]
        );
        assert_eq!(restored.views[value_view], floats(&values));

        let mut bad_sampler = restored.clone();
        bad_sampler.root["animations"][0]["samplers"][0]["interpolation"] = json!("STEP");
        assert!(bad_sampler
            .validate()
            .expect_err("mismatched output")
            .contains("wrong sampler output count"));
        let mut bad_binding = restored;
        bad_binding.views[joint_view][0] = 4;
        assert!(bad_binding
            .validate()
            .expect_err("missing bone")
            .contains("joint index exceeds the skin palette"));
    }

    impl Document {
        fn snapshots_for_test(&self) -> (Vec<u8>, Vec<u8>) {
            self.snapshot().expect("test native snapshot")
        }
    }
}
