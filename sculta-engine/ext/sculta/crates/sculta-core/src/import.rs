//! Pure-Rust, zero-external-crate 3D asset importers (`.glb`, `.obj`, `.stl`).
//! Designed for fast, deterministic headless server item processing & CAD round-tripping.

use crate::math::{Aabb, Vec3};
use crate::mesh::{Material, PolyMesh, Texture};
use serde_json::Value;
use smallvec::SmallVec;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

const MAX_IMPORT_BYTES: usize = 32 * 1024 * 1024;
const MAX_IMPORT_FACES: usize = 200_000;

fn ensure_outward_winding_if_closed(mesh: &mut PolyMesh) {
    let inv = crate::invariants::MeshInvariants::compute(mesh);
    if inv.boundary_edges == 0 && inv.signed_volume < 0.0 {
        mesh.flip_winding();
    }
}

/// Compute a scale-adaptive quantization multiplier from mesh bounds so micro-scale (`um`) imports
/// never collapse vertices while normal/large meshes keep the `1e5` quantization grid.
fn weld_quant_from_aabb(bb: &Aabb) -> f64 {
    if !bb.is_valid() {
        return 1e5;
    }
    let extent = bb.size().len();
    if !extent.is_finite() || extent <= 0.0 {
        return 1e5;
    }
    let scale = extent.clamp(1e-12, 1.0);
    (1e5 / scale).min(1e12)
}

fn weld_key_q(v: Vec3, quant: f64) -> (i64, i64, i64) {
    (
        (v.x * quant).round() as i64,
        (v.y * quant).round() as i64,
        (v.z * quant).round() as i64,
    )
}

// OBJ and STL contain explicit coordinates. Weld coincident positions without
// snapping distinct vertices to the GLB import grid.
fn exact_position_key(v: Vec3) -> (u64, u64, u64) {
    let bits = |x: f64| if x == 0.0 { 0 } else { x.to_bits() };
    (bits(v.x), bits(v.y), bits(v.z))
}

/// Import a Wavefront `.obj` mesh from bytes (supports `v`, `f`, `v/vt/vn`, negative indices, n-gons).
pub fn read_obj_bytes(bytes: &[u8]) -> Result<PolyMesh, String> {
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err(format!("OBJ exceeds max size ({MAX_IMPORT_BYTES} bytes)"));
    }
    let text = std::str::from_utf8(bytes).map_err(|e| format!("OBJ invalid UTF-8: {e}"))?;
    let mut raw_verts: Vec<Vec3> = Vec::new();
    let mut mesh = PolyMesh::new();
    let mut weld: HashMap<(u64, u64, u64), usize> = HashMap::new();

    let mut face_count = 0;
    let mut lines = text.lines();
    let mut continued = String::new();
    while let Some(line) = lines.next() {
        // OBJ records can span physical lines. Only copy records that actually wrap.
        let mut l = obj_line(line);
        continued.clear();
        while let Some(prefix) = l.strip_suffix('\\') {
            continued.push_str(prefix);
            continued.push(' ');
            l = obj_line(lines.next().ok_or("OBJ unfinished line continuation")?);
        }
        if !continued.is_empty() {
            continued.push_str(l);
            l = &continued;
        }
        let mut parts = l.split_whitespace();
        let Some(tag) = parts.next() else { continue };
        if tag == "v" {
            let x: f64 = parts.next().ok_or("OBJ v missing x")?.parse().map_err(|e| format!("OBJ v x: {e}"))?;
            let y: f64 = parts.next().ok_or("OBJ v missing y")?.parse().map_err(|e| format!("OBJ v y: {e}"))?;
            let z: f64 = parts.next().ok_or("OBJ v missing z")?.parse().map_err(|e| format!("OBJ v z: {e}"))?;
            if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                return Err("OBJ contains non-finite vertex coordinate".into());
            }
            raw_verts.push(Vec3::new(x, y, z));
        } else if tag == "f" {
            if face_count >= MAX_IMPORT_FACES {
                return Err(format!("OBJ exceeds max face budget ({MAX_IMPORT_FACES})"));
            }
            let mut raw_face: SmallVec<[usize; 4]> = SmallVec::new();
            for tok in parts {
                let idx_str = tok.split('/').next().unwrap_or("");
                if idx_str.is_empty() {
                    continue;
                }
                let raw_idx: isize = idx_str.parse().map_err(|e| format!("OBJ face index '{tok}': {e}"))?;
                let vi = if raw_idx > 0 {
                    (raw_idx - 1) as usize
                } else if raw_idx < 0 {
                    let abs = raw_idx.unsigned_abs();
                    if abs > raw_verts.len() {
                        return Err(format!("OBJ negative vertex index {raw_idx} out of range"));
                    }
                    raw_verts.len() - abs
                } else {
                    return Err("OBJ vertex index 0 is invalid".into());
                };
                if vi >= raw_verts.len() {
                    return Err(format!("OBJ vertex index {raw_idx} out of range"));
                }
                raw_face.push(vi);
            }
            if raw_face.len() < 3 {
                continue;
            }
            face_count += 1;
            let mut face_verts: SmallVec<[usize; 4]> = SmallVec::with_capacity(raw_face.len());
            for vi in raw_face {
                let p = raw_verts[vi];
                let mapped = *weld.entry(exact_position_key(p)).or_insert_with(|| mesh.add_vert(p));
                if face_verts.last().copied() != Some(mapped) {
                    face_verts.push(mapped);
                }
            }
            if face_verts.len() >= 3 && face_verts.first() == face_verts.last() {
                face_verts.pop();
            }
            if face_verts.len() >= 3 {
                mesh.add_face(face_verts, 0, Some("imported"));
            }
        }
    }
    if mesh.faces.is_empty() {
        return Err("OBJ contained no valid faces".into());
    }
    ensure_outward_winding_if_closed(&mut mesh);
    Ok(mesh)
}

fn obj_line(line: &str) -> &str {
    line.split('#').next().unwrap_or("").trim_end()
}

/// Import a binary or ASCII `.stl` mesh from bytes with automatic vertex welding.
pub fn read_stl_bytes(bytes: &[u8]) -> Result<PolyMesh, String> {
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err(format!("STL exceeds max size ({MAX_IMPORT_BYTES} bytes)"));
    }
    // Check binary STL exact length match
    if bytes.len() >= 84 {
        let n_tris = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
        // A header count can overflow a 32-bit byte length. Verify the exact
        // binary layout before reporting the face limit or allocating a mesh.
        if n_tris > 0 && 84 + (n_tris as u64) * 50 == bytes.len() as u64 {
            if n_tris > MAX_IMPORT_FACES {
                return Err(format!(
                    "STL exceeds max face budget ({MAX_IMPORT_FACES}). Got {n_tris} triangles"
                ));
            }
            let mut mesh = PolyMesh::new();
            let mut weld: HashMap<(u64, u64, u64), usize> = HashMap::with_capacity(n_tris);
            for i in 0..n_tris {
                let base = 84 + i * 50 + 12; // skip normal (12 bytes)
                let mut tri = [0usize; 3];
                for (k, slot) in tri.iter_mut().enumerate() {
                    let off = base + k * 12;
                    let x = f32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]]) as f64;
                    let y = f32::from_le_bytes([bytes[off + 4], bytes[off + 5], bytes[off + 6], bytes[off + 7]]) as f64;
                    let z = f32::from_le_bytes([bytes[off + 8], bytes[off + 9], bytes[off + 10], bytes[off + 11]]) as f64;
                    if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                        return Err("STL contains non-finite vertex".into());
                    }
                    let p = Vec3::new(x, y, z);
                    *slot = *weld.entry(exact_position_key(p)).or_insert_with(|| mesh.add_vert(p));
                }
                if tri[0] != tri[1] && tri[1] != tri[2] && tri[2] != tri[0] {
                    mesh.add_face(SmallVec::from_slice(&tri), 0, Some("imported"));
                }
            }
            if mesh.faces.is_empty() {
                return Err("binary STL contained no valid triangles".into());
            }
            ensure_outward_winding_if_closed(&mut mesh);
            return Ok(mesh);
        }
    }

    // Fallback: ASCII STL
    let text = std::str::from_utf8(bytes).map_err(|_| "STL is neither valid binary nor UTF-8 ASCII".to_string())?;
    let mut mesh = PolyMesh::new();
    let mut weld: HashMap<(u64, u64, u64), usize> = HashMap::new();
    // Defer welding until a complete facet closes. Never borrow vertices
    // from the next facet to complete a truncated triangle.
    let mut facet: Option<SmallVec<[Vec3; 3]>> = None;
    let mut face_count = 0;
    for line in text.lines() {
        let mut nums = line.split_whitespace();
        let Some(keyword) = nums.next() else { continue };
        if keyword.eq_ignore_ascii_case("facet") {
            if facet.is_some() {
                return Err("ASCII STL facet is missing endfacet".into());
            }
            facet = Some(SmallVec::new());
        } else if keyword.eq_ignore_ascii_case("vertex") {
            let vertices = facet.as_mut().ok_or("ASCII STL vertex outside facet")?;
            if vertices.len() == 3 {
                return Err("ASCII STL facet must contain three vertices".into());
            }
            let x: f64 = nums.next().ok_or("ASCII STL vertex x")?.parse().map_err(|e| format!("STL x: {e}"))?;
            let y: f64 = nums.next().ok_or("ASCII STL vertex y")?.parse().map_err(|e| format!("STL y: {e}"))?;
            let z: f64 = nums.next().ok_or("ASCII STL vertex z")?.parse().map_err(|e| format!("STL z: {e}"))?;
            if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                return Err("ASCII STL contains non-finite vertex".into());
            }
            vertices.push(Vec3::new(x, y, z));
        } else if keyword.eq_ignore_ascii_case("endfacet") {
            let vertices = facet.take().ok_or("ASCII STL endfacet without facet")?;
            if vertices.len() != 3 {
                return Err("ASCII STL facet must contain three vertices".into());
            }
            if face_count >= MAX_IMPORT_FACES {
                return Err(format!("STL exceeds max face budget ({MAX_IMPORT_FACES})"));
            }
            face_count += 1;
            let mut tri = [0usize; 3];
            for (slot, &p) in tri.iter_mut().zip(&vertices) {
                *slot = *weld.entry(exact_position_key(p)).or_insert_with(|| mesh.add_vert(p));
            }
            if tri[0] != tri[1] && tri[1] != tri[2] && tri[2] != tri[0] {
                mesh.add_face(SmallVec::from_slice(&tri), 0, Some("imported"));
            }
        } else if facet.is_some()
            && (keyword.eq_ignore_ascii_case("solid") || keyword.eq_ignore_ascii_case("endsolid"))
        {
            return Err("ASCII STL facet is missing endfacet".into());
        }
    }
    if facet.is_some() {
        return Err("ASCII STL facet is missing endfacet".into());
    }
    if mesh.faces.is_empty() {
        return Err("STL contained no valid triangles".into());
    }
    ensure_outward_winding_if_closed(&mut mesh);
    Ok(mesh)
}

fn mat4_identity() -> [[f64; 4]; 4] {
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

fn mat4_mul(a: &[[f64; 4]; 4], b: &[[f64; 4]; 4]) -> [[f64; 4]; 4] {
    let mut out = [[0.0; 4]; 4];
    for r in 0..4 {
        for c in 0..4 {
            out[r][c] = a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c] + a[r][3] * b[3][c];
        }
    }
    out
}

fn mat4_transform_pt(m: &[[f64; 4]; 4], p: Vec3) -> Vec3 {
    Vec3::new(
        m[0][0] * p.x + m[0][1] * p.y + m[0][2] * p.z + m[0][3],
        m[1][0] * p.x + m[1][1] * p.y + m[1][2] * p.z + m[1][3],
        m[2][0] * p.x + m[2][1] * p.y + m[2][2] * p.z + m[2][3],
    )
}

fn mat4_transform_dir(m: &[[f64; 4]; 4], d: Vec3) -> Vec3 {
    Vec3::new(
        m[0][0] * d.x + m[0][1] * d.y + m[0][2] * d.z,
        m[1][0] * d.x + m[1][1] * d.y + m[1][2] * d.z,
        m[2][0] * d.x + m[2][1] * d.y + m[2][2] * d.z,
    )
}

fn mat4_det3(m: &[[f64; 4]; 4]) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

fn node_local_matrix(node: &Value) -> [[f64; 4]; 4] {
    if let Some(arr) = node.get("matrix").and_then(|v| v.as_array()) {
        if arr.len() == 16 {
            // glTF column-major matrix
            let mut m = mat4_identity();
            for c in 0..4 {
                for r in 0..4 {
                    m[r][c] = arr[c * 4 + r].as_f64().unwrap_or(if r == c { 1.0 } else { 0.0 });
                }
            }
            return m;
        }
    }
    let t = node
        .get("translation")
        .and_then(|v| v.as_array())
        .filter(|a| a.len() == 3)
        .map(|a| [a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(0.0), a[2].as_f64().unwrap_or(0.0)])
        .unwrap_or([0.0, 0.0, 0.0]);
    let s = node
        .get("scale")
        .and_then(|v| v.as_array())
        .filter(|a| a.len() == 3)
        .map(|a| [a[0].as_f64().unwrap_or(1.0), a[1].as_f64().unwrap_or(1.0), a[2].as_f64().unwrap_or(1.0)])
        .unwrap_or([1.0, 1.0, 1.0]);
    let q = node
        .get("rotation")
        .and_then(|v| v.as_array())
        .filter(|a| a.len() == 4)
        .map(|a| [a[0].as_f64().unwrap_or(0.0), a[1].as_f64().unwrap_or(0.0), a[2].as_f64().unwrap_or(0.0), a[3].as_f64().unwrap_or(1.0)])
        .unwrap_or([0.0, 0.0, 0.0, 1.0]);
    trs_matrix(t, q, s)
}

fn quat_normalize(q: [f64; 4]) -> [f64; 4] {
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if len > 1e-12 {
        [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

fn quat_conj(q: [f64; 4]) -> [f64; 4] {
    [-q[0], -q[1], -q[2], q[3]]
}

fn quat_mul(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

fn quat_rotate_vec(q: [f64; 4], v: [f64; 3]) -> [f64; 3] {
    let tx = 2.0 * (q[1] * v[2] - q[2] * v[1]);
    let ty = 2.0 * (q[2] * v[0] - q[0] * v[2]);
    let tz = 2.0 * (q[0] * v[1] - q[1] * v[0]);
    [
        v[0] + q[3] * tx + (q[1] * tz - q[2] * ty),
        v[1] + q[3] * ty + (q[2] * tx - q[0] * tz),
        v[2] + q[3] * tz + (q[0] * ty - q[1] * tx),
    ]
}

fn mat4_rot_quat(m: &[[f64; 4]; 4]) -> [f64; 4] {
    let col = |c: usize| -> [f64; 3] {
        let v = [m[0][c], m[1][c], m[2][c]];
        let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        if len > 1e-12 {
            [v[0] / len, v[1] / len, v[2] / len]
        } else {
            match c {
                0 => [1.0, 0.0, 0.0],
                1 => [0.0, 1.0, 0.0],
                _ => [0.0, 0.0, 1.0],
            }
        }
    };
    let c0 = col(0);
    let c1 = col(1);
    let c2 = col(2);
    let linear = [
        [c0[0], c1[0], c2[0]],
        [c0[1], c1[1], c2[1]],
        [c0[2], c1[2], c2[2]],
    ];
    crate::instancing::Trs::from_mat3_translation(linear, Vec3::ZERO)
        .map_or([0.0, 0.0, 0.0, 1.0], |trs| trs.rotation)
}

fn node_rest_trs(node: &Value) -> ([f64; 3], [f64; 4], [f64; 3]) {
    if let Some(arr) = node.get("matrix").and_then(Value::as_array) {
        if arr.len() == 16 {
            let m = node_local_matrix(node);
            let t = [m[0][3], m[1][3], m[2][3]];
            let col_len = |c: usize| {
                (m[0][c] * m[0][c] + m[1][c] * m[1][c] + m[2][c] * m[2][c]).sqrt()
            };
            let s = [col_len(0), col_len(1), col_len(2)];
            let q = mat4_rot_quat(&m);
            return (t, q, s);
        }
    }
    let t = node
        .get("translation")
        .and_then(Value::as_array)
        .filter(|a| a.len() == 3)
        .map(|a| {
            [
                a[0].as_f64().unwrap_or(0.0),
                a[1].as_f64().unwrap_or(0.0),
                a[2].as_f64().unwrap_or(0.0),
            ]
        })
        .unwrap_or([0.0, 0.0, 0.0]);
    let q = node
        .get("rotation")
        .and_then(Value::as_array)
        .filter(|a| a.len() == 4)
        .map(|a| {
            quat_normalize([
                a[0].as_f64().unwrap_or(0.0),
                a[1].as_f64().unwrap_or(0.0),
                a[2].as_f64().unwrap_or(0.0),
                a[3].as_f64().unwrap_or(1.0),
            ])
        })
        .unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let s = node
        .get("scale")
        .and_then(Value::as_array)
        .filter(|a| a.len() == 3)
        .map(|a| {
            [
                a[0].as_f64().unwrap_or(1.0),
                a[1].as_f64().unwrap_or(1.0),
                a[2].as_f64().unwrap_or(1.0),
            ]
        })
        .unwrap_or([1.0, 1.0, 1.0]);
    (t, q, s)
}

fn trs_matrix(t: [f64; 3], q: [f64; 4], s: [f64; 3]) -> [[f64; 4]; 4] {
    let qlen = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    let (qx, qy, qz, qw) = if qlen > 1e-12 {
        (q[0] / qlen, q[1] / qlen, q[2] / qlen, q[3] / qlen)
    } else {
        (0.0, 0.0, 0.0, 1.0)
    };
    let r00 = 1.0 - 2.0 * (qy * qy + qz * qz);
    let r01 = 2.0 * (qx * qy - qz * qw);
    let r02 = 2.0 * (qx * qz + qy * qw);
    let r10 = 2.0 * (qx * qy + qz * qw);
    let r11 = 1.0 - 2.0 * (qx * qx + qz * qz);
    let r12 = 2.0 * (qy * qz - qx * qw);
    let r20 = 2.0 * (qx * qz - qy * qw);
    let r21 = 2.0 * (qy * qz + qx * qw);
    let r22 = 1.0 - 2.0 * (qx * qx + qy * qy);
    [
        [r00 * s[0], r01 * s[1], r02 * s[2], t[0]],
        [r10 * s[0], r11 * s[1], r12 * s[2], t[1]],
        [r20 * s[0], r21 * s[1], r22 * s[2], t[2]],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// Expand a GPU batch before the ordinary world-space mesh import and welding steps.
fn gpu_instance_matrices(
    extension: &Value,
    accessors: &[Value],
    views: &[Value],
    bin: &[u8],
    remaining: usize,
) -> Result<Vec<[[f64; 4]; 4]>, String> {
    let attrs = extension["attributes"]
        .as_object()
        .ok_or("missing GPU instance attributes")?;
    let mut transforms = Vec::new();
    for (semantic, index) in attrs {
        let index = index
            .as_u64()
            .and_then(|v| usize::try_from(v).ok())
            .ok_or("invalid instance accessor")?;
        let acc = accessors.get(index).ok_or("missing instance accessor")?;
        let count = acc["count"]
            .as_u64()
            .and_then(|v| usize::try_from(v).ok())
            .ok_or("invalid instance count")?;
        if count == 0 || count > remaining {
            return Err("GLB instance count outside import budget".into());
        }
        if transforms.is_empty() {
            transforms.resize(count, ([0.0; 3], [0.0, 0.0, 0.0, 1.0], [1.0; 3]));
        } else if transforms.len() != count {
            return Err("inconsistent GPU instance counts".into());
        }
        let rotation = semantic == "ROTATION";
        if !rotation && semantic != "TRANSLATION" && semantic != "SCALE" {
            continue; // Custom attributes still determine the batch count.
        }
        let component = acc["componentType"].as_u64().ok_or("missing instance component type")?;
        let width = match component {
            5126 => 4,
            5120 if rotation && acc["normalized"] == true => 1,
            5122 if rotation && acc["normalized"] == true => 2,
            _ => return Err(format!("unsupported {semantic} component type")),
        };
        let lanes = if rotation { 4 } else { 3 };
        if acc["type"] != (if rotation { "VEC4" } else { "VEC3" }) || acc.get("sparse").is_some() {
            return Err(format!("unsupported {semantic} accessor layout"));
        }
        let number = |v: &Value| {
            v.as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or("invalid instance accessor offset")
        };
        let view = views
            .get(number(&acc["bufferView"])?)
            .ok_or("missing instance buffer view")?;
        if view["buffer"] != 0 {
            return Err("external instance buffer is unsupported".into());
        }
        let start = view.get("byteOffset").map(number).transpose()?.unwrap_or(0);
        let length = number(&view["byteLength"])?;
        let bytes = start
            .checked_add(length)
            .and_then(|end| bin.get(start..end))
            .ok_or("instance buffer view out of bounds")?;
        let stride = view.get("byteStride").map(number).transpose()?.unwrap_or(lanes * width);
        let offset = acc.get("byteOffset").map(number).transpose()?.unwrap_or(0);
        let span = (count - 1)
            .checked_mul(stride)
            .and_then(|n| n.checked_add(lanes * width));
        if stride < lanes * width
            || span
                .and_then(|n| n.checked_add(offset))
                .is_none_or(|end| end > bytes.len())
        {
            return Err("instance accessor out of bounds".into());
        }
        for (i, (translation, quaternion, scale)) in transforms.iter_mut().enumerate() {
            let values: &mut [f64] = match semantic.as_str() {
                "TRANSLATION" => translation,
                "ROTATION" => quaternion,
                _ => scale,
            };
            let row = &bytes[offset + i * stride..];
            for (value, raw) in values.iter_mut().zip(row.chunks_exact(width)) {
                *value = match component {
                    5120 => (f64::from(raw[0] as i8) / 127.0).max(-1.0),
                    5122 => (f64::from(i16::from_le_bytes([raw[0], raw[1]])) / 32767.0).max(-1.0),
                    _ => f64::from(f32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]])),
                };
                if !value.is_finite() {
                    return Err("non-finite GPU instance transform".into());
                }
            }
        }
    }
    if transforms.is_empty() {
        return Err("empty GPU instance attributes".into());
    }
    Ok(transforms.into_iter().map(|(t, q, s)| trs_matrix(t, q, s)).collect())
}

/// Import a glTF 2.0 binary `.glb` mesh from bytes (positions, triangle indices, node transforms, PBR materials).
/// By default (`yup_override = None`), converts glTF 2.0 Y-up coordinates into Sculta's Z-up convention
/// `(x, y, z) -> (x, -z, y)`, while auto-detecting legacy `sculta-core 0.2`/`0.4` Z-up exports.
pub fn read_glb_bytes(bytes: &[u8]) -> Result<PolyMesh, String> {
    read_glb_bytes_with_opts(bytes, None)
}

/// Import a glTF 2.0 binary `.glb` mesh from bytes with an optional explicit `yup` axis override.
pub fn read_glb_bytes_with_opts(bytes: &[u8], yup_override: Option<bool>) -> Result<PolyMesh, String> {
    read_glb_with_warnings(bytes, yup_override, &mut GlbImportWarnings::default())
}

pub(crate) fn read_glb_with_warnings(
    bytes: &[u8],
    yup_override: Option<bool>,
    warnings: &mut GlbImportWarnings,
) -> Result<PolyMesh, String> {
    read_glb_geometry(bytes, yup_override, false, None, warnings, None)?
        .pop()
        .map(|(_, _, mesh)| mesh)
        .ok_or_else(|| "GLB contained no triangle meshes".into())
}

/// Read the active glTF scene as named static geometry in world coordinates.
/// Collision and lower-detail nodes are excluded from the CAD view.
pub fn read_glb_parts(bytes: &[u8], yup_override: Option<bool>) -> Result<Vec<(String, PolyMesh)>, String> {
    Ok(read_glb_parts_with_groups(bytes, yup_override)?.into_iter().map(|(name, _, mesh)| (name, mesh)).collect())
}

/// Like [`read_glb_parts`], plus each part's group path: the names of its ancestor nodes joined
/// with `/` (empty at the scene root; unnamed ancestors are skipped), as `Scene::set_part_group` takes it.
pub fn read_glb_parts_with_groups(
    bytes: &[u8],
    yup_override: Option<bool>,
) -> Result<Vec<(String, String, PolyMesh)>, String> {
    read_glb_geometry(bytes, yup_override, true, None, &mut GlbImportWarnings::default(), None)
}

fn is_helper_node(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    name.starts_with("UCX_") || name.rsplit('_').next().is_some_and(|suffix| {
        suffix.strip_prefix("LOD").and_then(|level| level.parse::<u32>().ok()).is_some_and(|level| level > 0)
    })
}

/// Rows of a 2D affine UV transform: `u' = r[0]*u + r[1]*v + r[2]` for each row `r`.
type UvTransform = [[f64; 3]; 2];

/// `KHR_texture_transform` on a glTF `textureInfo` as `offset * rotation * scale` in the file's
/// UV space (V down); the identity without the extension.
fn texture_transform(info: Option<&Value>) -> UvTransform {
    let ext = info.map_or(&Value::Null, |i| &i["extensions"]["KHR_texture_transform"]);
    let pair = |key: &str, default: f64| [0usize, 1].map(|i| ext[key][i].as_f64().unwrap_or(default));
    let (offset, scale) = (pair("offset", 0.0), pair("scale", 1.0));
    let (sin, cos) = ext["rotation"].as_f64().unwrap_or(0.0).sin_cos();
    [
        [cos * scale[0], sin * scale[1], offset[0]],
        [-sin * scale[0], cos * scale[1], offset[1]],
    ]
}

/// Optional per-vertex `TEXCOORD_0` (glTF 2.0 "Vertex Attributes": VEC2 as float32, unorm8 or unorm16),
/// moved by `xf` (the `KHR_texture_transform` the material's images sample it through) and
/// flipped to Sculta's V-up convention so the GLB writer's `1 - v` gives back the transformed values.
fn read_normals(
    prim: &Value,
    accessors: &[Value],
    buffer_views: &[Value],
    bin: &[u8],
    pos_count: usize,
    world_m: &[[f64; 4]; 4],
    convert_yup: bool,
) -> Result<Option<Vec<[f32; 3]>>, String> {
    let Some(acc_i) = prim
        .get("attributes")
        .and_then(|a| a.get("NORMAL"))
        .and_then(|v| v.as_u64())
    else {
        return Ok(None);
    };
    let acc = accessors.get(acc_i as usize).ok_or("GLB NORMAL accessor OOB")?;
    if acc.get("sparse").is_some() {
        return Ok(None);
    }
    let Some(bv_i) = acc.get("bufferView").and_then(|v| v.as_u64()) else {
        return Ok(None);
    };
    let bv = buffer_views
        .get(bv_i as usize)
        .ok_or("GLB NORMAL bufferView OOB")?;
    let count = usize::try_from(acc.get("count").and_then(|v| v.as_u64()).unwrap_or(0))
        .map_err(|_| "GLB NORMAL count overflow")?;
    if count != pos_count
        || acc.get("type").and_then(|v| v.as_str()) != Some("VEC3")
        || acc.get("componentType").and_then(|v| v.as_u64()) != Some(5126)
    {
        return Ok(None);
    }
    let elem_sz = 12usize;
    let bv_off = usize::try_from(bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0))
        .map_err(|_| "GLB NORMAL bufferView offset overflow")?;
    let acc_off = usize::try_from(acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0))
        .map_err(|_| "GLB NORMAL accessor offset overflow")?;
    let off = bv_off
        .checked_add(acc_off)
        .ok_or("GLB NORMAL offset overflow")?;
    let stride = usize::try_from(
        bv.get("byteStride")
            .and_then(|v| v.as_u64())
            .unwrap_or(elem_sz as u64),
    )
    .map_err(|_| "GLB NORMAL stride overflow")?;
    let end = count
        .checked_sub(1)
        .and_then(|last| last.checked_mul(stride))
        .and_then(|span| off.checked_add(span))
        .and_then(|e| e.checked_add(elem_sz));
    if stride < elem_sz || end.is_none_or(|e| e > bin.len()) {
        return Ok(None);
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = off + i * stride;
        let x = f64::from(f32::from_le_bytes([bin[base], bin[base + 1], bin[base + 2], bin[base + 3]]));
        let y = f64::from(f32::from_le_bytes([bin[base + 4], bin[base + 5], bin[base + 6], bin[base + 7]]));
        let z = f64::from(f32::from_le_bytes([bin[base + 8], bin[base + 9], bin[base + 10], bin[base + 11]]));
        let v = if x.is_finite() && y.is_finite() && z.is_finite() {
            let d = mat4_transform_dir(world_m, Vec3::new(x, y, z));
            if convert_yup {
                Vec3::new(d.x, -d.z, d.y)
            } else {
                d
            }
        } else {
            Vec3::Z
        };
        let len_sq = v.len_sq();
        if len_sq.is_finite() && len_sq > 1e-18 {
            let inv = 1.0 / len_sq.sqrt();
            out.push([(v.x * inv) as f32, (v.y * inv) as f32, (v.z * inv) as f32]);
        } else {
            out.push([0.0, 0.0, 1.0]);
        }
    }
    Ok(Some(out))
}

fn read_tangents(
    prim: &Value,
    accessors: &[Value],
    buffer_views: &[Value],
    bin: &[u8],
    pos_count: usize,
    world_m: &[[f64; 4]; 4],
    convert_yup: bool,
) -> Result<Option<Vec<[f32; 4]>>, String> {
    let Some(acc_i) = prim
        .get("attributes")
        .and_then(|a| a.get("TANGENT"))
        .and_then(|v| v.as_u64())
    else {
        return Ok(None);
    };
    let acc = accessors.get(acc_i as usize).ok_or("GLB TANGENT accessor OOB")?;
    if acc.get("sparse").is_some() {
        return Ok(None);
    }
    let Some(bv_i) = acc.get("bufferView").and_then(|v| v.as_u64()) else {
        return Ok(None);
    };
    let bv = buffer_views
        .get(bv_i as usize)
        .ok_or("GLB TANGENT bufferView OOB")?;
    let count = usize::try_from(acc.get("count").and_then(|v| v.as_u64()).unwrap_or(0))
        .map_err(|_| "GLB TANGENT count overflow")?;
    if count != pos_count
        || acc.get("type").and_then(|v| v.as_str()) != Some("VEC4")
        || acc.get("componentType").and_then(|v| v.as_u64()) != Some(5126)
    {
        return Ok(None);
    }
    let elem_sz = 16usize;
    let bv_off = usize::try_from(bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0))
        .map_err(|_| "GLB TANGENT bufferView offset overflow")?;
    let acc_off = usize::try_from(acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0))
        .map_err(|_| "GLB TANGENT accessor offset overflow")?;
    let off = bv_off
        .checked_add(acc_off)
        .ok_or("GLB TANGENT offset overflow")?;
    let stride = usize::try_from(
        bv.get("byteStride")
            .and_then(|v| v.as_u64())
            .unwrap_or(elem_sz as u64),
    )
    .map_err(|_| "GLB TANGENT stride overflow")?;
    let end = count
        .checked_sub(1)
        .and_then(|last| last.checked_mul(stride))
        .and_then(|span| off.checked_add(span))
        .and_then(|e| e.checked_add(elem_sz));
    if stride < elem_sz || end.is_none_or(|e| e > bin.len()) {
        return Ok(None);
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = off + i * stride;
        let x = f64::from(f32::from_le_bytes([bin[base], bin[base + 1], bin[base + 2], bin[base + 3]]));
        let y = f64::from(f32::from_le_bytes([bin[base + 4], bin[base + 5], bin[base + 6], bin[base + 7]]));
        let z = f64::from(f32::from_le_bytes([bin[base + 8], bin[base + 9], bin[base + 10], bin[base + 11]]));
        let w = f32::from_le_bytes([bin[base + 12], bin[base + 13], bin[base + 14], bin[base + 15]]);
        // Y-up (x,y,z) -> Z-up (x,-z,y) is a proper rotation (det +1), so handedness w is unchanged.
        let hw = if w.is_finite() && w < 0.0 { -1.0 } else { 1.0 };
        let v = if x.is_finite() && y.is_finite() && z.is_finite() {
            let d = mat4_transform_dir(world_m, Vec3::new(x, y, z));
            if convert_yup {
                Vec3::new(d.x, -d.z, d.y)
            } else {
                d
            }
        } else {
            Vec3::X
        };
        let len_sq = v.len_sq();
        if len_sq.is_finite() && len_sq > 1e-18 {
            let inv = 1.0 / len_sq.sqrt();
            out.push([(v.x * inv) as f32, (v.y * inv) as f32, (v.z * inv) as f32, hw]);
        } else {
            out.push([1.0, 0.0, 0.0, hw]);
        }
    }
    Ok(Some(out))
}

fn read_morph_deltas(
    target_val: &Value,
    accessors: &[Value],
    buffer_views: &[Value],
    bin: &[u8],
    pos_count: usize,
    world_m: &[[f64; 4]; 4],
    convert_yup: bool,
) -> Result<Option<Vec<[f32; 3]>>, String> {
    let Some(acc_i) = target_val.get("POSITION").and_then(|v| v.as_u64()) else {
        return Ok(None);
    };
    let acc = accessors
        .get(acc_i as usize)
        .ok_or("GLB morph target POSITION accessor OOB")?;
    if acc.get("sparse").is_some() {
        return Ok(None);
    }
    let Some(bv_i) = acc.get("bufferView").and_then(|v| v.as_u64()) else {
        return Ok(None);
    };
    let bv = buffer_views
        .get(bv_i as usize)
        .ok_or("GLB morph target POSITION bufferView OOB")?;
    let count = usize::try_from(acc.get("count").and_then(|v| v.as_u64()).unwrap_or(0))
        .map_err(|_| "GLB morph target POSITION count overflow")?;
    if count != pos_count
        || acc.get("type").and_then(|v| v.as_str()) != Some("VEC3")
        || acc.get("componentType").and_then(|v| v.as_u64()) != Some(5126)
    {
        return Ok(None);
    }
    let elem_sz = 12usize;
    let bv_off = usize::try_from(bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0))
        .map_err(|_| "GLB morph target bufferView offset overflow")?;
    let acc_off = usize::try_from(acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0))
        .map_err(|_| "GLB morph target accessor offset overflow")?;
    let off = bv_off
        .checked_add(acc_off)
        .ok_or("GLB morph target offset overflow")?;
    let stride = usize::try_from(
        bv.get("byteStride")
            .and_then(|v| v.as_u64())
            .unwrap_or(elem_sz as u64),
    )
    .map_err(|_| "GLB morph target stride overflow")?;
    let end = count
        .checked_sub(1)
        .and_then(|last| last.checked_mul(stride))
        .and_then(|span| off.checked_add(span))
        .and_then(|e| e.checked_add(elem_sz));
    if stride < elem_sz || end.is_none_or(|e| e > bin.len()) {
        return Ok(None);
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = off + i * stride;
        let x = f64::from(f32::from_le_bytes([bin[base], bin[base + 1], bin[base + 2], bin[base + 3]]));
        let y = f64::from(f32::from_le_bytes([bin[base + 4], bin[base + 5], bin[base + 6], bin[base + 7]]));
        let z = f64::from(f32::from_le_bytes([bin[base + 8], bin[base + 9], bin[base + 10], bin[base + 11]]));
        if !x.is_finite() || !y.is_finite() || !z.is_finite() {
            return Err("GLB morph target contains non-finite delta".into());
        }
        let d = mat4_transform_dir(world_m, Vec3::new(x, y, z));
        let sc = if convert_yup {
            Vec3::new(d.x, -d.z, d.y)
        } else {
            d
        };
        out.push([sc.x as f32, sc.y as f32, sc.z as f32]);
    }
    Ok(Some(out))
}

/// A layout this reader does not handle (another type, a count that is not POSITION's, no bufferView) drops the UVs.
fn read_texcoord0(
    prim: &Value,
    accessors: &[Value],
    buffer_views: &[Value],
    bin: &[u8],
    pos_count: usize,
    xf: &UvTransform,
) -> Result<Option<Vec<[f32; 2]>>, String> {
    let Some(acc_i) = prim.get("attributes").and_then(|a| a.get("TEXCOORD_0")).and_then(|v| v.as_u64()) else {
        return Ok(None);
    };
    let acc = accessors.get(acc_i as usize).ok_or("GLB TEXCOORD_0 accessor OOB")?;
    // No bufferView means zeros or sparse data (glTF 2.0 "Accessors"): nothing worth keeping.
    let Some(bv_i) = acc.get("bufferView").and_then(|v| v.as_u64()) else {
        return Ok(None);
    };
    let bv = buffer_views.get(bv_i as usize).ok_or("GLB TEXCOORD_0 bufferView OOB")?;
    let count = usize::try_from(acc.get("count").and_then(|v| v.as_u64()).unwrap_or(0))
        .map_err(|_| "GLB TEXCOORD_0 count overflow")?;
    let normalized = acc.get("normalized").and_then(|v| v.as_bool()).unwrap_or(false);
    let comp_sz: usize = match (acc.get("componentType").and_then(|v| v.as_u64()), normalized) {
        (Some(5126), _) => 4,
        (Some(5121), true) => 1,
        (Some(5123), true) => 2,
        _ => return Ok(None),
    };
    if count != pos_count || acc.get("type").and_then(|v| v.as_str()) != Some("VEC2") {
        return Ok(None);
    }
    let elem_sz = 2 * comp_sz;
    let bv_off = usize::try_from(bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0))
        .map_err(|_| "GLB TEXCOORD_0 bufferView offset overflow")?;
    let acc_off = usize::try_from(acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0))
        .map_err(|_| "GLB TEXCOORD_0 accessor offset overflow")?;
    let off = bv_off.checked_add(acc_off).ok_or("GLB TEXCOORD_0 offset overflow")?;
    let stride = usize::try_from(bv.get("byteStride").and_then(|v| v.as_u64()).unwrap_or(elem_sz as u64))
        .map_err(|_| "GLB TEXCOORD_0 stride overflow")?;
    let end = count
        .checked_sub(1)
        .and_then(|last| last.checked_mul(stride))
        .and_then(|span| off.checked_add(span))
        .and_then(|e| e.checked_add(elem_sz));
    if stride < elem_sz || end.is_none_or(|e| e > bin.len()) {
        return Ok(None);
    }
    let comp = |o: usize| -> f32 {
        match comp_sz {
            1 => bin[o] as f32 / 255.0,
            2 => u16::from_le_bytes([bin[o], bin[o + 1]]) as f32 / 65535.0,
            _ => {
                let v = f32::from_le_bytes([bin[o], bin[o + 1], bin[o + 2], bin[o + 3]]);
                if v.is_finite() { v } else { 0.0 }
            }
        }
    };
    Ok(Some(
        (0..count)
            .map(|i| {
                let base = off + i * stride;
                let (u, v) = (f64::from(comp(base)), f64::from(comp(base + comp_sz)));
                let [u, v] = xf.map(|r| {
                    let t = (r[0] * u + r[1] * v + r[2]) as f32;
                    if t.is_finite() { t } else { 0.0 }
                });
                [u, 1.0 - v]
            })
            .collect(),
    ))
}

/// An image's media type and encoded bytes.
type ImageBytes = (&'static str, Arc<[u8]>);

/// The glTF images read so far (media type and bytes, or None when one cannot be kept), and
/// how many more image bytes may be copied: never more than the binary chunk holds, however
/// many images point at the same bytes.
struct ImageCache {
    images: HashMap<usize, Option<ImageBytes>>,
    budget: usize,
}

// An extension can override the UV set on the textureInfo.
fn texture_uv_set(info: &Value) -> u64 {
    info["extensions"]["KHR_texture_transform"].get("texCoord")
        .or_else(|| info.get("texCoord"))
        .and_then(Value::as_u64)
        .unwrap_or(0)
}

/// The image a glTF `textureInfo` points at, kept as its PNG or JPEG bytes with its sampler.
/// Dropped (None) when it samples another UV set than `TEXCOORD_0`, lives outside the GLB
/// binary chunk, or is not PNG or JPEG. `images` keeps one shared copy per glTF image.
fn read_texture(
    info: Option<&Value>,
    gltf: &Value,
    buffer_views: &[Value],
    bin: &[u8],
    cache: &mut ImageCache,
) -> Option<Texture> {
    let info = info?;
    if texture_uv_set(info) != 0 {
        return None;
    }
    let tex = gltf.get("textures")?.get(usize::try_from(info.get("index")?.as_u64()?).ok()?)?;
    let src = usize::try_from(tex.get("source")?.as_u64()?).ok()?;
    let img = gltf.get("images")?.get(src)?;
    let budget = &mut cache.budget;
    let (mime, data) = cache
        .images
        .entry(src)
        .or_insert_with(|| {
            let bv = buffer_views.get(usize::try_from(img.get("bufferView")?.as_u64()?).ok()?)?;
            let off = usize::try_from(bv.get("byteOffset").and_then(Value::as_u64).unwrap_or(0)).ok()?;
            let len = usize::try_from(bv.get("byteLength")?.as_u64()?).ok()?;
            let bytes = bin.get(off..off.checked_add(len)?)?;
            // glTF 2.0 "Images": the first bytes identify the format.
            let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                "image/png"
            } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
                "image/jpeg"
            } else {
                return None;
            };
            *budget = budget.checked_sub(bytes.len())?;
            Some((mime, Arc::from(bytes)))
        })
        .clone()?;
    let mut sampler = [0; 4];
    if let Some(index) = tex.get("sampler") {
        let s = gltf.get("samplers")?.get(usize::try_from(index.as_u64()?).ok()?)?;
        if !s.is_object() {
            return None;
        }
        for (dst, key) in sampler.iter_mut().zip(["magFilter", "minFilter", "wrapS", "wrapT"]) {
            if let Some(value) = s.get(key) {
                *dst = u16::try_from(value.as_u64()?).ok()?;
                if *dst == 0 {
                    return None;
                }
            }
        }
    }
    let name = img.get("name").and_then(Value::as_str).unwrap_or("").to_string();
    Some(Texture { name, mime, data, sampler })
}

fn read_compatible_texture(
    info: Option<&Value>,
    kind: &'static str,
    chosen_xf: &mut Option<UvTransform>,
    (gltf, buffer_views, bin): (&Value, &[Value], &[u8]),
    cache: &mut ImageCache,
    warnings: &mut GlbImportWarnings,
) -> Option<Texture> {
    let info = info?;
    let xf = texture_transform(Some(info));
    if chosen_xf.is_none_or(|c| c == xf) {
        if let Some(tex) = read_texture(Some(info), gltf, buffer_views, bin, cache) {
            *chosen_xf.get_or_insert(xf) = xf;
            return Some(tex);
        }
    }
    warnings.dropped_image(info, kind);
    None
}

pub(crate) type GroupFrames = std::collections::BTreeMap<String, crate::instancing::Trs>;

fn rigid_frame(m: [[f64; 4]; 4], yup: bool) -> Option<crate::instancing::Trs> {
    if m[3] != [0., 0., 0., 1.] {
        return None;
    }
    let linear = std::array::from_fn(|i| [m[i][0], m[i][1], m[i][2]]);
    let t = Vec3::new(m[0][3], m[1][3], m[2][3]);
    let mut frame = crate::instancing::Trs::from_mat3_translation(linear, t)?;
    // Check the original columns before accepting the orthonormalized rotation.
    if linear.iter().flatten().zip(frame.rotation_mat3().iter().flatten())
        .any(|(a, b)| (a - b).abs() > 1e-6) {
        return None;
    }
    frame.scale = [1.; 3];
    if yup {
        // Inverse of Trs::to_gltf_space, including the quaternion vector part.
        let [x, y, z, w] = frame.rotation;
        frame.rotation = [x, -z, y, w];
        frame.translation = [t.x, -t.z, t.y];
    }
    Some(frame)
}

/// Distinct texture losses from the primitives actually loaded, in encounter order.
#[derive(Default)]
pub struct GlbImportWarnings(Vec<&'static str>);

impl GlbImportWarnings {
    fn record(&mut self, kind: &'static str) {
        if !self.0.contains(&kind) {
            self.0.push(kind);
        }
    }

    fn dropped_image(&mut self, info: &Value, kind: &'static str) {
        if texture_uv_set(info) != 0 {
            self.record("textures sampled from TEXCOORD_1+");
        } else {
            self.record(kind);
        }
    }

    /// Format one diagnostic after a successful import.
    pub fn message(&self) -> Option<String> {
        (!self.0.is_empty()).then(|| format!("GLB features not kept on import: {}", self.0.join(", ")))
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct GlbBone {
    pub name: String,
    pub parent: Option<usize>,
    pub head: [f64; 3],
    pub rest_world_rot: [f64; 4], // xyzw, Sculta Z-up
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlbAnimPath {
    Translation,
    Rotation,
    Scale,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GlbAnimChannel {
    pub bone_index: usize,
    pub path: GlbAnimPath,
    pub step: bool,
    pub times: Vec<f32>,
    pub values: Vec<[f64; 4]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GlbMorphTarget {
    pub driver_eligible: bool,
    pub name: String,
    pub deltas: Vec<[f32; 3]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GlbWeightChannel {
    pub node_name: String,
    pub times: Vec<f32>,
    pub weights: Vec<f32>,
    pub target_count: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GlbAnimClip {
    pub name: String,
    pub channels: Vec<GlbAnimChannel>,
    pub weight_channels: Vec<GlbWeightChannel>,
}

#[derive(Debug, Clone, Default)]
pub struct GlbSkinData {
    pub bones: Vec<GlbBone>,
    pub part_weights: Vec<(String, Vec<([u16; 4], [f32; 4])>)>,
    pub anim_clips: Vec<GlbAnimClip>,
    pub morph_targets: Vec<(String, Vec<GlbMorphTarget>)>,
}

fn anim_accessor_layout<'a>(
    acc_idx: usize,
    accessors: &'a [Value],
    buffer_views: &'a [Value],
    bin: &'a [u8],
    elem_size: usize,
) -> Result<(&'a Value, usize, usize, usize), String> {
    let acc = accessors
        .get(acc_idx)
        .ok_or_else(|| format!("GLB animation accessor {acc_idx} out of bounds"))?;
    if acc.get("sparse").is_some() {
        return Err("GLB sparse animation accessors are unsupported".into());
    }
    let count = acc
        .get("count")
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok())
        .ok_or("GLB animation accessor missing count")?;
    if count == 0 {
        return Ok((acc, 0, 0, 0));
    }
    let bv_idx = acc
        .get("bufferView")
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok())
        .ok_or("GLB animation accessor missing bufferView")?;
    let bv = buffer_views
        .get(bv_idx)
        .ok_or("GLB animation bufferView out of bounds")?;
    if bv.get("buffer").and_then(Value::as_u64).unwrap_or(0) != 0 {
        return Err("GLB external animation buffer is unsupported".into());
    }
    let bv_off = usize::try_from(bv.get("byteOffset").and_then(Value::as_u64).unwrap_or(0))
        .map_err(|_| "GLB animation bufferView byteOffset overflow")?;
    let bv_len = usize::try_from(
        bv.get("byteLength")
            .and_then(Value::as_u64)
            .ok_or("GLB animation bufferView missing byteLength")?,
    )
    .map_err(|_| "GLB animation bufferView byteLength overflow")?;
    let bv_end = bv_off
        .checked_add(bv_len)
        .filter(|&e| e <= bin.len())
        .ok_or("GLB animation bufferView out of bounds")?;
    let acc_off = usize::try_from(acc.get("byteOffset").and_then(Value::as_u64).unwrap_or(0))
        .map_err(|_| "GLB animation accessor byteOffset overflow")?;
    let off = bv_off
        .checked_add(acc_off)
        .ok_or("GLB animation accessor offset overflow")?;
    let stride = usize::try_from(
        bv.get("byteStride")
            .and_then(Value::as_u64)
            .unwrap_or(elem_size as u64),
    )
    .map_err(|_| "GLB animation byteStride overflow")?;
    let end = (count - 1)
        .checked_mul(stride)
        .and_then(|span| off.checked_add(span))
        .and_then(|e| e.checked_add(elem_size));
    if stride < elem_size || end.is_none_or(|e| e > bv_end) {
        return Err("GLB animation accessor buffer slice out of bounds".into());
    }
    Ok((acc, count, off, stride))
}

fn read_anim_times(
    acc_idx: usize,
    accessors: &[Value],
    buffer_views: &[Value],
    bin: &[u8],
) -> Result<Vec<f32>, String> {
    let acc = accessors
        .get(acc_idx)
        .ok_or_else(|| format!("GLB animation input accessor {acc_idx} out of bounds"))?;
    if acc.get("type").and_then(Value::as_str) != Some("SCALAR")
        || acc.get("componentType").and_then(Value::as_u64) != Some(5126)
    {
        return Err("GLB animation input accessor must be SCALAR f32".into());
    }
    let (_, count, off, stride) = anim_accessor_layout(acc_idx, accessors, buffer_views, bin, 4)?;
    let mut times = Vec::with_capacity(count);
    for i in 0..count {
        let p = off + i * stride;
        let t = f32::from_le_bytes([bin[p], bin[p + 1], bin[p + 2], bin[p + 3]]);
        if !t.is_finite() {
            return Err("GLB animation contains non-finite timestamp".into());
        }
        times.push(t);
    }
    Ok(times)
}

fn read_anim_values(
    acc_idx: usize,
    path: GlbAnimPath,
    accessors: &[Value],
    buffer_views: &[Value],
    bin: &[u8],
) -> Result<Vec<[f64; 4]>, String> {
    let acc = accessors
        .get(acc_idx)
        .ok_or_else(|| format!("GLB animation output accessor {acc_idx} out of bounds"))?;
    let expected_type = match path {
        GlbAnimPath::Translation | GlbAnimPath::Scale => "VEC3",
        GlbAnimPath::Rotation => "VEC4",
    };
    if acc.get("type").and_then(Value::as_str) != Some(expected_type) {
        return Err(format!("GLB animation output accessor must be {expected_type}"));
    }
    let ctype = acc.get("componentType").and_then(Value::as_u64).unwrap_or(0);
    let comp_size = match (path, ctype) {
        (_, 5126) => 4usize,
        (GlbAnimPath::Rotation, 5120 | 5121) => 1usize,
        (GlbAnimPath::Rotation, 5122 | 5123) => 2usize,
        _ => {
            return Err(format!(
                "unsupported GLB animation output componentType {ctype}"
            ))
        }
    };
    if ctype != 5126 && acc.get("normalized").and_then(Value::as_bool) == Some(false) {
        return Err("GLB integer rotation accessor must be normalized".into());
    }
    let lanes = if path == GlbAnimPath::Rotation { 4 } else { 3 };
    let (_, count, off, stride) =
        anim_accessor_layout(acc_idx, accessors, buffer_views, bin, lanes * comp_size)?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = off + i * stride;
        let mut vals = [0.0f64; 4];
        for lane in 0..lanes {
            let raw = &bin[base + lane * comp_size..];
            let v = match ctype {
                5120 => (f64::from(raw[0] as i8) / 127.0).max(-1.0),
                5121 => f64::from(raw[0]) / 255.0,
                5122 => (f64::from(i16::from_le_bytes([raw[0], raw[1]])) / 32767.0).max(-1.0),
                5123 => f64::from(u16::from_le_bytes([raw[0], raw[1]])) / 65535.0,
                _ => f64::from(f32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]])),
            };
            if !v.is_finite() {
                return Err("GLB animation contains non-finite value".into());
            }
            vals[lane] = v;
        }
        out.push(vals);
    }
    Ok(out)
}

fn read_anim_weights(
    acc_idx: usize,
    accessors: &[Value],
    buffer_views: &[Value],
    bin: &[u8],
) -> Result<Vec<f32>, String> {
    let acc = accessors
        .get(acc_idx)
        .ok_or_else(|| format!("GLB animation weight output accessor {acc_idx} out of bounds"))?;
    if acc.get("type").and_then(Value::as_str) != Some("SCALAR")
        || acc.get("componentType").and_then(Value::as_u64) != Some(5126)
    {
        return Err("GLB animation weight output accessor must be SCALAR f32".into());
    }
    let (_, count, off, stride) = anim_accessor_layout(acc_idx, accessors, buffer_views, bin, 4)?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let p = off + i * stride;
        let v = f32::from_le_bytes([bin[p], bin[p + 1], bin[p + 2], bin[p + 3]]);
        if !v.is_finite() {
            return Err("GLB animation contains non-finite morph weight".into());
        }
        out.push(v);
    }
    Ok(out)
}

fn parse_glb_animations(
    gltf: &Value,
    nodes_arr: &[Value],
    accessors: &[Value],
    buffer_views: &[Value],
    bin: &[u8],
    node_to_bone: &HashMap<usize, usize>,
    parent_of: &[Option<usize>],
    node_world: &[Option<[[f64; 4]; 4]>],
    convert_yup: bool,
) -> Result<Vec<GlbAnimClip>, String> {
    let Some(anims) = gltf.get("animations").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut clips = Vec::with_capacity(anims.len());
    for (idx, anim_val) in anims.iter().enumerate() {
        let name = anim_val
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map_or_else(|| format!("clip_{idx}"), str::to_owned);
        let samplers = anim_val
            .get("samplers")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        let channels_arr = anim_val
            .get("channels")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        let mut channels = Vec::new();
        let mut weight_channels = Vec::new();
        for ch_val in channels_arr {
            let Some(target) = ch_val.get("target") else {
                continue;
            };
            let Some(ni) = target
                .get("node")
                .and_then(Value::as_u64)
                .and_then(|v| usize::try_from(v).ok())
            else {
                continue;
            };
            let path_str = target.get("path").and_then(Value::as_str);
            if path_str == Some("weights") {
                let sampler_idx = ch_val
                    .get("sampler")
                    .and_then(Value::as_u64)
                    .and_then(|v| usize::try_from(v).ok())
                    .ok_or("GLB animation channel missing sampler")?;
                let sampler = samplers
                    .get(sampler_idx)
                    .ok_or("GLB animation sampler index out of bounds")?;
                let input_idx = sampler
                    .get("input")
                    .and_then(Value::as_u64)
                    .and_then(|v| usize::try_from(v).ok())
                    .ok_or("GLB animation sampler missing input")?;
                let output_idx = sampler
                    .get("output")
                    .and_then(Value::as_u64)
                    .and_then(|v| usize::try_from(v).ok())
                    .ok_or("GLB animation sampler missing output")?;
                let interp = sampler
                    .get("interpolation")
                    .and_then(Value::as_str)
                    .unwrap_or("LINEAR");
                let cubic = match interp {
                    "STEP" | "LINEAR" => false,
                    "CUBICSPLINE" => true,
                    other => return Err(format!("unsupported GLB animation interpolation '{other}'")),
                };
                let times = read_anim_times(input_idx, accessors, buffer_views, bin)?;
                if times.is_empty() {
                    continue;
                }
                let raw_weights = read_anim_weights(output_idx, accessors, buffer_views, bin)?;
                let (target_count, weights) = if cubic {
                    let denom = times.len().saturating_mul(3);
                    if denom == 0 || !raw_weights.len().is_multiple_of(denom) {
                        continue;
                    }
                    let tc = raw_weights.len() / denom;
                    if tc == 0 {
                        continue;
                    }
                    let mut vals = Vec::with_capacity(times.len() * tc);
                    for k in 0..times.len() {
                        let start = (3 * k + 1) * tc;
                        vals.extend_from_slice(&raw_weights[start..start + tc]);
                    }
                    (tc, vals)
                } else {
                    if !raw_weights.len().is_multiple_of(times.len()) {
                        continue;
                    }
                    let tc = raw_weights.len() / times.len();
                    if tc == 0 {
                        continue;
                    }
                    (tc, raw_weights)
                };
                let node_name = nodes_arr
                    .get(ni)
                    .and_then(|n| n.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                weight_channels.push(GlbWeightChannel {
                    node_name,
                    times,
                    weights,
                    target_count,
                });
                continue;
            }
            let Some(&bone_index) = node_to_bone.get(&ni) else {
                continue;
            };
            let path = match path_str {
                Some("translation") => GlbAnimPath::Translation,
                Some("rotation") => GlbAnimPath::Rotation,
                Some("scale") => GlbAnimPath::Scale,
                _ => continue,
            };
            let sampler_idx = ch_val
                .get("sampler")
                .and_then(Value::as_u64)
                .and_then(|v| usize::try_from(v).ok())
                .ok_or("GLB animation channel missing sampler")?;
            let sampler = samplers
                .get(sampler_idx)
                .ok_or("GLB animation sampler index out of bounds")?;
            let input_idx = sampler
                .get("input")
                .and_then(Value::as_u64)
                .and_then(|v| usize::try_from(v).ok())
                .ok_or("GLB animation sampler missing input")?;
            let output_idx = sampler
                .get("output")
                .and_then(Value::as_u64)
                .and_then(|v| usize::try_from(v).ok())
                .ok_or("GLB animation sampler missing output")?;
            let interp = sampler
                .get("interpolation")
                .and_then(Value::as_str)
                .unwrap_or("LINEAR");
            let (step, cubic) = match interp {
                "STEP" => (true, false),
                "LINEAR" => (false, false),
                "CUBICSPLINE" => (false, true),
                other => return Err(format!("unsupported GLB animation interpolation '{other}'")),
            };
            let times = read_anim_times(input_idx, accessors, buffer_views, bin)?;
            if times.is_empty() {
                continue;
            }
            let raw_values = read_anim_values(output_idx, path, accessors, buffer_views, bin)?;
            let required = if cubic {
                times.len().checked_mul(3).ok_or("GLB animation keyframe count overflow")?
            } else {
                times.len()
            };
            if raw_values.len() < required {
                return Err("GLB animation output accessor shorter than input timestamps".into());
            }
            let (t_raw, q_raw, s_raw) = node_rest_trs(&nodes_arr[ni]);
            let t_rest = if convert_yup {
                [t_raw[0], -t_raw[2], t_raw[1]]
            } else {
                t_raw
            };
            let q_rest_local = quat_normalize(if convert_yup {
                [q_raw[0], -q_raw[2], q_raw[1], q_raw[3]]
            } else {
                q_raw
            });
            let s_rest = if convert_yup {
                [s_raw[0], s_raw[2], s_raw[1]]
            } else {
                s_raw
            };
            let q_parent_rest = parent_of
                .get(ni)
                .copied()
                .flatten()
                .and_then(|p_ni| node_world.get(p_ni).and_then(|w| *w))
                .map(|pm| {
                    let q = mat4_rot_quat(&pm);
                    quat_normalize(if convert_yup {
                        [q[0], -q[2], q[1], q[3]]
                    } else {
                        q
                    })
                })
                .unwrap_or([0.0, 0.0, 0.0, 1.0]);

            let mut values = Vec::with_capacity(times.len());
            for k in 0..times.len() {
                let v = raw_values[if cubic { 3 * k + 1 } else { k }];
                let converted = match path {
                    GlbAnimPath::Translation => {
                        let t_anim = if convert_yup {
                            [v[0], -v[2], v[1]]
                        } else {
                            [v[0], v[1], v[2]]
                        };
                        let dt = [
                            t_anim[0] - t_rest[0],
                            t_anim[1] - t_rest[1],
                            t_anim[2] - t_rest[2],
                        ];
                        let dt_sculta = quat_rotate_vec(q_parent_rest, dt);
                        [dt_sculta[0], dt_sculta[1], dt_sculta[2], 0.0]
                    }
                    GlbAnimPath::Rotation => {
                        let q_anim = quat_normalize(if convert_yup {
                            [v[0], -v[2], v[1], v[3]]
                        } else {
                            v
                        });
                        let q_delta = quat_mul(q_anim, quat_conj(q_rest_local));
                        quat_normalize(quat_mul(
                            quat_mul(q_parent_rest, q_delta),
                            quat_conj(q_parent_rest),
                        ))
                    }
                    GlbAnimPath::Scale => {
                        let s_anim = if convert_yup {
                            [v[0], v[2], v[1]]
                        } else {
                            [v[0], v[1], v[2]]
                        };
                        let ds = [0, 1, 2].map(|axis| {
                            if s_rest[axis].abs() < 1e-9 {
                                1.0
                            } else {
                                s_anim[axis] / s_rest[axis]
                            }
                        });
                        [ds[0], ds[1], ds[2], 0.0]
                    }
                };
                values.push(converted);
            }
            channels.push(GlbAnimChannel {
                bone_index,
                path,
                step,
                times,
                values,
            });
        }
        clips.push(GlbAnimClip {
            name,
            channels,
            weight_channels,
        });
    }
    Ok(clips)
}

/// Read the active scene as named CAD parts plus skinning data (bones and per-vertex weights).
pub fn read_glb_rigged(
    bytes: &[u8],
    yup_override: Option<bool>,
) -> Result<(Vec<(String, String, PolyMesh)>, GlbSkinData), String> {
    let mut skin = GlbSkinData::default();
    let mut warnings = GlbImportWarnings::default();
    let parts = read_glb_geometry(bytes, yup_override, true, None, &mut warnings, Some(&mut skin))?;
    Ok((parts, skin))
}

pub(crate) fn read_glb_geometry(
    bytes: &[u8],
    yup_override: Option<bool>,
    separate_parts: bool,
    mut frames: Option<&mut GroupFrames>,
    warnings: &mut GlbImportWarnings,
    mut skin_out: Option<&mut GlbSkinData>,
) -> Result<Vec<(String, String, PolyMesh)>, String> {
    if bytes.len() < 20 {
        return Err("GLB too short".into());
    }
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err(format!("GLB exceeds max size ({MAX_IMPORT_BYTES} bytes)"));
    }
    let magic = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    if magic != 0x4654_6C67 {
        return Err("GLB invalid magic header (expected 'glTF')".into());
    }
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    if version != 2 {
        return Err(format!("unsupported GLB version {version} (expected 2)"));
    }
    let mut off = 12usize;
    let mut json_slice: Option<&[u8]> = None;
    let mut bin_slice: Option<&[u8]> = None;
    while bytes.len().saturating_sub(off) >= 8 {
        let clen = u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]]) as usize;
        let ctype = u32::from_le_bytes([bytes[off + 4], bytes[off + 5], bytes[off + 6], bytes[off + 7]]);
        off += 8;
        let end = off.checked_add(clen).ok_or("GLB chunk length overflow")?;
        if end > bytes.len() {
            return Err("GLB chunk length out of bounds".into());
        }
        let chunk = &bytes[off..end];
        if ctype == 0x4E4F_534A {
            json_slice = Some(chunk);
        } else if ctype == 0x004E_4942 {
            bin_slice = Some(chunk);
        }
        off = end;
    }
    let json_bytes = json_slice.ok_or("GLB missing JSON chunk")?;
    let bin = bin_slice.ok_or("GLB missing BIN chunk")?;
    let gltf: Value = serde_json::from_slice(json_bytes).map_err(|e| format!("GLB JSON parse: {e}"))?;
    // Optional compression can coexist with uncompressed fallback data.
    if let Some(required) = gltf.get("extensionsRequired").and_then(Value::as_array) {
        for name in required.iter().filter_map(Value::as_str) {
            let hint = match name {
                "KHR_draco_mesh_compression" | "EXT_meshopt_compression" => {
                    "Write an uncompressed copy first with `gltf-transform copy in.glb out.glb`."
                }
                "KHR_meshopt_compression" => {
                    "Write an uncompressed, optimized copy with `gltfpack -i in.glb -o out.glb -noq`."
                }
                _ => continue,
            };
            return Err(format!(
                "GLB requires glTF extension '{name}', which this importer cannot decode. {hint}"
            ));
        }
    }

    // Determine whether to convert glTF Y-up -> Sculta Z-up: (x, y, z) -> (x, -z, y).
    // Standard glTF 2.0 is strictly Y-up; legacy sculta-core 0.2/0.4 GLBs without `asset.extras.sculta_yup`
    // were emitted Z-up and are preserved transparently for backwards compatibility.
    let convert_yup = if let Some(explicit) = yup_override {
        explicit
    } else if let Some(flag) = gltf
        .get("asset")
        .and_then(|a| a.get("extras"))
        .and_then(|e| e.get("sculta_yup"))
        .and_then(|v| v.as_bool())
    {
        flag
    } else {
        let gen = gltf
            .get("asset")
            .and_then(|a| a.get("generator"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        !(gen.starts_with("sculta-core 0.2") || gen.starts_with("sculta-core 0.4"))
    };

    let accessors = gltf.get("accessors").and_then(|v| v.as_array()).ok_or("GLB missing accessors")?;
    let buffer_views = gltf.get("bufferViews").and_then(|v| v.as_array()).ok_or("GLB missing bufferViews")?;
    let meshes_arr = gltf.get("meshes").and_then(|v| v.as_array()).ok_or("GLB missing meshes")?;
    let mats_arr = gltf.get("materials").and_then(|v| v.as_array());

    // Build node world transforms -> (mesh_idx, world_matrix, name, group, skin_idx) starting from active scene roots
    let mut mesh_instances = Vec::new();
    // Share parent links across siblings and GPU instances. Only build a path
    // string when we actually return a named part.
    let mut ancestors: Vec<(&str, Option<usize>)> = Vec::new();
    // Indexed by the same parent links as ancestors, allocated only on opt-in.
    let mut frame_paths: Vec<String> = Vec::new();
    let mut path_budget = MAX_IMPORT_BYTES;
    let active_scene_idx = gltf.get("scene").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let active_scene = gltf
        .get("scenes")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.get(active_scene_idx).or_else(|| arr.first()));
    let mut node_world: Vec<Option<[[f64; 4]; 4]>> = Vec::new();
    let mut parent_of: Vec<Option<usize>> = Vec::new();
    if let Some(nodes) = gltf.get("nodes").and_then(|v| v.as_array()) {
        node_world = vec![None; nodes.len()];
        parent_of = vec![None; nodes.len()];
        // (node, parent world matrix, depth, nearest named ancestor)
        let mut stack = Vec::new();
        if let Some(root_nodes) = active_scene
            .and_then(|sc| sc.get("nodes"))
            .and_then(|v| v.as_array())
        {
            for rn in root_nodes.iter().rev() {
                if let Some(ri) = rn.as_u64().map(|x| x as usize) {
                    if ri < nodes.len() {
                        stack.push((ri, mat4_identity(), 0, None));
                    }
                }
            }
        }
        if active_scene.is_none() {
            let mut has_parent = vec![false; nodes.len()];
            for n in nodes {
                if let Some(ch) = n.get("children").and_then(|v| v.as_array()) {
                    for c in ch {
                        if let Some(ci) = c.as_u64().map(|x| x as usize) {
                            if ci < has_parent.len() {
                                has_parent[ci] = true;
                            }
                        }
                    }
                }
            }
            for (i, &hp) in has_parent.iter().enumerate() {
                if !hp {
                    stack.push((i, mat4_identity(), 0, None));
                }
            }
        }
        const MAX_GLB_NODE_VISITS: usize = 16_384;
        const MAX_GLB_MESH_INSTANCES: usize = 4_096;
        let mut visits = 0usize;
        while let Some((ni, parent_m, depth, group)) = stack.pop() {
            if frames.is_some() && depth > 64 {
                return Err("group frame nesting exceeds 64".into());
            }
            if depth > 64 || ni >= nodes.len() {
                continue;
            }
            visits += 1;
            if visits > MAX_GLB_NODE_VISITS {
                return Err(format!(
                    "GLB node hierarchy exceeds max traversal budget ({MAX_GLB_NODE_VISITS}; possible cycle or DAG blowup)"
                ));
            }
            if frames.is_some() && nodes[ni]["extensions"].get("EXT_mesh_gpu_instancing").is_some() {
                return Err("frames=true does not support GPU instancing".into());
            }
            let local = node_local_matrix(&nodes[ni]);
            let world = mat4_mul(&parent_m, &local);
            node_world[ni] = Some(world);
            if let Some(mi) = nodes[ni].get("mesh").and_then(|v| v.as_u64()) {
                if mesh_instances.len() >= MAX_GLB_MESH_INSTANCES {
                    return Err(format!(
                        "GLB exceeds max mesh instance budget ({MAX_GLB_MESH_INSTANCES})"
                    ));
                }
                let mesh_idx = mi as usize;
                let skin_idx = nodes[ni].get("skin").and_then(Value::as_u64).map(|s| s as usize);
                let name = nodes[ni].get("name").and_then(Value::as_str)
                    .or_else(|| meshes_arr.get(mesh_idx)?.get("name")?.as_str());
                if let Some(ext) = nodes[ni]["extensions"].get("EXT_mesh_gpu_instancing") {
                    let remaining = MAX_GLB_MESH_INSTANCES - mesh_instances.len();
                    for transform in gpu_instance_matrices(ext, accessors, buffer_views, bin, remaining)? {
                        mesh_instances.push((mesh_idx, mat4_mul(&world, &transform), name, group, skin_idx));
                    }
                } else {
                    mesh_instances.push((mesh_idx, world, name, group, skin_idx));
                }
            }
            if let Some(ch) = nodes[ni].get("children").and_then(|v| v.as_array()) {
                if ch.is_empty() {
                    continue;
                }
                if let Some(map) = frames.as_deref_mut() {
                    let segment = nodes[ni]["name"].as_str().map(str::trim)
                        .filter(|n| !n.is_empty() && !n.contains('/'))
                        .ok_or("frames=true needs named parents without '/'")?;
                    if nodes[ni].get("mesh").is_some() {
                        return Err("frames=true needs mesh-free parents".into());
                    }
                    let prefix = group.map_or("", |i: usize| frame_paths[i].as_str());
                    path_budget = path_budget.checked_sub(prefix.len() + 1 + segment.len())
                        .ok_or("GLB group frames exceed the import size budget")?;
                    let path = if prefix.is_empty() { segment.to_owned() } else { format!("{prefix}/{segment}") };
                    let frame = rigid_frame(world, convert_yup)
                        .ok_or_else(|| format!("frames=true requires a rigid transform on '{path}'"))?;
                    if map.insert(path.clone(), frame).is_some() {
                        return Err(format!("ambiguous group frame '{path}'"));
                    }
                    frame_paths.push(path);
                }
                let child_group = match nodes[ni].get("name").and_then(Value::as_str).map(str::trim) {
                    Some(own) if separate_parts && !own.is_empty() => {
                        ancestors.push((own, group));
                        Some(ancestors.len() - 1)
                    }
                    _ => group,
                };
                for c in ch {
                    if let Some(ci) = c.as_u64() {
                        if let Ok(ci_usize) = usize::try_from(ci) {
                            if ci_usize < parent_of.len() {
                                parent_of[ci_usize] = Some(ni);
                            }
                            stack.push((ci_usize, world, depth + 1, child_group));
                        }
                    }
                }
            }
        }
    }
    if mesh_instances.is_empty() {
        if active_scene.is_some() {
            return Err("selected GLB scene contains no triangle meshes".into());
        }
        for (i, mesh) in meshes_arr.iter().enumerate() {
            mesh_instances.push((i, mat4_identity(), mesh.get("name").and_then(Value::as_str), None, None));
        }
    }

    let mut skin_joint_to_bone: Vec<Vec<usize>> = Vec::new();
    if let Some(skin_data) = skin_out.as_deref_mut() {
        let mut raw_skin_joints: Vec<Vec<usize>> = Vec::new();
        let mut raw_joint_nodes: Vec<usize> = Vec::new();
        let mut seen_joints: HashSet<usize> = HashSet::new();
        if let Some(skins_arr) = gltf.get("skins").and_then(Value::as_array) {
            for skin_val in skins_arr {
                let mut raw_map = Vec::new();
                if let Some(joints_arr) = skin_val.get("joints").and_then(Value::as_array) {
                    for j_val in joints_arr {
                        let ni = j_val
                            .as_u64()
                            .and_then(|v| usize::try_from(v).ok())
                            .ok_or("GLB skin joint index invalid")?;
                        if node_world.get(ni).and_then(|w| *w).is_none() {
                            return Err(format!("GLB skin joint {ni} is not in the active scene"));
                        }
                        if seen_joints.insert(ni) {
                            raw_joint_nodes.push(ni);
                        }
                        raw_map.push(ni);
                    }
                }
                raw_skin_joints.push(raw_map);
            }
        }
        fn visit(
            ni: usize,
            parent_of: &[Option<usize>],
            joint_set: &HashSet<usize>,
            visiting: &mut HashSet<usize>,
            visited: &mut HashSet<usize>,
            joint_nodes: &mut Vec<usize>,
        ) {
            if visited.contains(&ni) || !visiting.insert(ni) {
                return;
            }
            let mut cur = parent_of.get(ni).copied().flatten();
            let mut steps = 0usize;
            while let Some(p_ni) = cur {
                if joint_set.contains(&p_ni) {
                    visit(p_ni, parent_of, joint_set, visiting, visited, joint_nodes);
                    break;
                }
                cur = parent_of.get(p_ni).copied().flatten();
                steps += 1;
                if steps >= parent_of.len() {
                    break;
                }
            }
            visiting.remove(&ni);
            visited.insert(ni);
            joint_nodes.push(ni);
        }
        let mut joint_nodes: Vec<usize> = Vec::with_capacity(raw_joint_nodes.len());
        let mut visiting: HashSet<usize> = HashSet::new();
        let mut visited: HashSet<usize> = HashSet::new();
        for &ni in &raw_joint_nodes {
            visit(
                ni,
                &parent_of,
                &seen_joints,
                &mut visiting,
                &mut visited,
                &mut joint_nodes,
            );
        }
        let node_to_bone: HashMap<usize, usize> = joint_nodes
            .iter()
            .enumerate()
            .map(|(idx, &ni)| (ni, idx))
            .collect();
        for raw_map in raw_skin_joints {
            skin_joint_to_bone.push(raw_map.into_iter().map(|ni| node_to_bone[&ni]).collect());
        }
        let nodes_arr = gltf.get("nodes").and_then(Value::as_array);
        let mut bone_names: HashSet<String> = HashSet::new();
        for &ni in &joint_nodes {
            let m = node_world[ni].unwrap();
            let raw_name = nodes_arr
                .and_then(|arr| arr.get(ni))
                .and_then(|n| n.get("name"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let base = raw_name.map_or_else(|| format!("joint_{ni}"), str::to_owned);
            let mut bname = base.clone();
            let mut suffix = 2usize;
            while !bone_names.insert(bname.clone()) {
                bname = format!("{base}_{suffix}");
                suffix += 1;
            }
            let raw_t = [m[0][3], m[1][3], m[2][3]];
            let head = if convert_yup { [raw_t[0], -raw_t[2], raw_t[1]] } else { raw_t };
            let mut parent = None;
            let mut cur = parent_of.get(ni).copied().flatten();
            let mut steps = 0usize;
            while let Some(p_ni) = cur {
                if let Some(&p_bone) = node_to_bone.get(&p_ni) {
                    parent = Some(p_bone);
                    break;
                }
                cur = parent_of.get(p_ni).copied().flatten();
                steps += 1;
                if steps > node_world.len() {
                    break;
                }
            }
            let mut rest_world_rot = mat4_rot_quat(&m);
            if convert_yup {
                rest_world_rot = [
                    rest_world_rot[0],
                    -rest_world_rot[2],
                    rest_world_rot[1],
                    rest_world_rot[3],
                ];
            }
            skin_data.bones.push(GlbBone {
                name: bname,
                parent,
                head,
                rest_world_rot,
            });
        }
        if let Some(nodes) = nodes_arr {
            skin_data.anim_clips = parse_glb_animations(
                &gltf,
                nodes,
                accessors,
                buffer_views,
                bin,
                &node_to_bone,
                &parent_of,
                &node_world,
                convert_yup,
            )?;
        }
    }

    let mut out = PolyMesh::new();
    let mut weld: HashMap<(i64, i64, i64), usize> = HashMap::new();
    let mut weld_quant: Option<f64> = None;
    let mut mat_map: HashMap<usize, (u16, UvTransform)> = HashMap::new();
    let mut images = ImageCache { images: HashMap::new(), budget: bin.len() };

    let mut parts = Vec::new();
    let mut names = HashSet::new();
    let mut face_count = 0;
    let mut vertex_count = 0;
    let mut part_skin_weights: Vec<([u16; 4], [f32; 4])> = Vec::new();
    let mut part_skin_written: Vec<bool> = Vec::new();
    let mut any_part_weights = false;
    let mut part_morph_targets: Vec<GlbMorphTarget> = Vec::new();
    let mut morph_seen: Vec<Vec<bool>> = Vec::new();
    // Assumption: the skinned mesh node transform is applied like any mesh
    // (Blender/Quaternius/KayKit keep skinned mesh nodes at identity).
    for (mesh_idx, world_m, name, group, skin_idx) in mesh_instances {
        if separate_parts && name.is_some_and(is_helper_node) {
            continue;
        }
        let Some(mobj) = meshes_arr.get(mesh_idx) else { continue };
        let Some(prims) = mobj.get("primitives").and_then(|v| v.as_array()) else { continue };
        let flip_winding = mat4_det3(&world_m) < 0.0;
        for prim in prims {
            // TRIANGLES (default) or TRIANGLE_STRIP.
            let mode = prim.get("mode").and_then(|v| v.as_u64()).unwrap_or(4);
            if !matches!(mode, 4 | 5) {
                continue;
            }
            let Some(pos_acc_i) = prim.get("attributes").and_then(|a| a.get("POSITION")).and_then(|v| v.as_u64()) else {
                continue;
            };
            let pos_acc = accessors.get(pos_acc_i as usize).ok_or("GLB POSITION accessor OOB")?;
            let pos_bv_i = pos_acc.get("bufferView").and_then(|v| v.as_u64()).ok_or("GLB POSITION missing bufferView")? as usize;
            let pos_bv = buffer_views.get(pos_bv_i).ok_or("GLB POSITION bufferView OOB")?;
            let pos_count = usize::try_from(pos_acc.get("count").and_then(|v| v.as_u64()).unwrap_or(0))
                .map_err(|_| "GLB POSITION count overflow")?;
            let pos_bv_off = usize::try_from(pos_bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0))
                .map_err(|_| "GLB POSITION bufferView offset overflow")?;
            let pos_acc_off = usize::try_from(pos_acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0))
                .map_err(|_| "GLB POSITION accessor offset overflow")?;
            let pos_off = pos_bv_off.checked_add(pos_acc_off).ok_or("GLB POSITION offset overflow")?;
            // KHR_mesh_quantization stores positions as (normalized) 8- or 16-bit integers.
            let pos_ctype = pos_acc.get("componentType").and_then(|v| v.as_u64()).unwrap_or(5126);
            let pos_normalized = pos_acc.get("normalized").and_then(|v| v.as_bool()).unwrap_or(false);
            let pos_comp = match pos_ctype {
                5126 => 4usize,
                5122 | 5123 => 2,
                5120 | 5121 => 1,
                other => return Err(format!("GLB unsupported POSITION componentType {other}")),
            };
            let pos_elem = 3 * pos_comp;
            let pos_stride = usize::try_from(pos_bv.get("byteStride").and_then(|v| v.as_u64()).unwrap_or(pos_elem as u64))
                .map_err(|_| "GLB POSITION stride overflow")?;
            let pos_end = pos_count
                .checked_sub(1)
                .and_then(|last| last.checked_mul(pos_stride))
                .and_then(|span| pos_off.checked_add(span))
                .and_then(|end| end.checked_add(pos_elem));
            if pos_stride < pos_elem || pos_count == 0 || pos_end.is_none_or(|end| end > bin.len()) {
                return Err("GLB POSITION buffer slice out of bounds".into());
            }
            if pos_count > MAX_IMPORT_FACES * 3 {
                return Err(format!("GLB POSITION vertex count ({pos_count}) exceeds budget"));
            }

            if separate_parts {
                vertex_count += pos_count;
                if vertex_count > MAX_IMPORT_FACES * 3 {
                    return Err("GLB scene exceeds total position budget".into());
                }
            }

            let mut world_pts: Vec<Vec3> = Vec::with_capacity(pos_count);
            let mut prim_bb = Aabb::empty();
            for i in 0..pos_count {
                let p_off = pos_off + i * pos_stride;
                let [x, y, z] = [0, 1, 2].map(|k| {
                    let raw = &bin[p_off + k * pos_comp..];
                    // Normalized integers decode per the glTF 2.0 accessor rules.
                    let (value, max) = match pos_ctype {
                        5120 => (f64::from(raw[0] as i8), 127.0),
                        5121 => (f64::from(raw[0]), 255.0),
                        5122 => (f64::from(i16::from_le_bytes([raw[0], raw[1]])), 32767.0),
                        5123 => (f64::from(u16::from_le_bytes([raw[0], raw[1]])), 65535.0),
                        _ => return f64::from(f32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]])),
                    };
                    if pos_normalized { (value / max).max(-1.0) } else { value }
                });
                if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                    return Err("GLB contains non-finite vertex".into());
                }
                let wp_raw = mat4_transform_pt(&world_m, Vec3::new(x, y, z));
                let wp = if convert_yup {
                    Vec3::new(wp_raw.x, -wp_raw.z, wp_raw.y)
                } else {
                    wp_raw
                };
                prim_bb.include(wp);
                world_pts.push(wp);
            }
            let prim_skin: Option<Vec<([u16; 4], [f32; 4])>> = if skin_out.is_some() {
                if let (Some(s_idx), Some(j_acc_i), Some(w_acc_i)) = (
                    skin_idx,
                    prim.get("attributes").and_then(|a| a.get("JOINTS_0")).and_then(Value::as_u64),
                    prim.get("attributes").and_then(|a| a.get("WEIGHTS_0")).and_then(Value::as_u64),
                ) {
                    let joint_map = skin_joint_to_bone
                        .get(s_idx)
                        .ok_or_else(|| format!("GLB skin index {s_idx} out of bounds"))?;
                    let j_acc = accessors.get(j_acc_i as usize).ok_or("GLB JOINTS_0 accessor OOB")?;
                    let j_bv_i = j_acc.get("bufferView").and_then(Value::as_u64).ok_or("GLB JOINTS_0 missing bufferView")? as usize;
                    let j_bv = buffer_views.get(j_bv_i).ok_or("GLB JOINTS_0 bufferView OOB")?;
                    let j_count = usize::try_from(j_acc.get("count").and_then(Value::as_u64).unwrap_or(0))
                        .map_err(|_| "GLB JOINTS_0 count overflow")?;
                    let j_bv_off = usize::try_from(j_bv.get("byteOffset").and_then(Value::as_u64).unwrap_or(0))
                        .map_err(|_| "GLB JOINTS_0 bufferView offset overflow")?;
                    let j_acc_off = usize::try_from(j_acc.get("byteOffset").and_then(Value::as_u64).unwrap_or(0))
                        .map_err(|_| "GLB JOINTS_0 accessor offset overflow")?;
                    let j_off = j_bv_off.checked_add(j_acc_off).ok_or("GLB JOINTS_0 offset overflow")?;
                    let j_ctype = j_acc.get("componentType").and_then(Value::as_u64).unwrap_or(0);
                    let j_comp = match j_ctype {
                        5121 => 1usize,
                        5123 => 2,
                        other => return Err(format!("GLB unsupported JOINTS_0 componentType {other}")),
                    };
                    if j_acc.get("type").and_then(Value::as_str) != Some("VEC4") {
                        return Err("GLB JOINTS_0 must be VEC4".into());
                    }
                    let j_elem = 4 * j_comp;
                    let j_stride = usize::try_from(j_bv.get("byteStride").and_then(Value::as_u64).unwrap_or(j_elem as u64))
                        .map_err(|_| "GLB JOINTS_0 stride overflow")?;
                    let j_end = j_count
                        .checked_sub(1)
                        .and_then(|last| last.checked_mul(j_stride))
                        .and_then(|span| j_off.checked_add(span))
                        .and_then(|end| end.checked_add(j_elem));
                    if j_stride < j_elem || j_count < pos_count || j_end.is_none_or(|end| end > bin.len()) {
                        return Err("GLB JOINTS_0 buffer slice out of bounds".into());
                    }

                    let w_acc = accessors.get(w_acc_i as usize).ok_or("GLB WEIGHTS_0 accessor OOB")?;
                    let w_bv_i = w_acc.get("bufferView").and_then(Value::as_u64).ok_or("GLB WEIGHTS_0 missing bufferView")? as usize;
                    let w_bv = buffer_views.get(w_bv_i).ok_or("GLB WEIGHTS_0 bufferView OOB")?;
                    let w_count = usize::try_from(w_acc.get("count").and_then(Value::as_u64).unwrap_or(0))
                        .map_err(|_| "GLB WEIGHTS_0 count overflow")?;
                    let w_bv_off = usize::try_from(w_bv.get("byteOffset").and_then(Value::as_u64).unwrap_or(0))
                        .map_err(|_| "GLB WEIGHTS_0 bufferView offset overflow")?;
                    let w_acc_off = usize::try_from(w_acc.get("byteOffset").and_then(Value::as_u64).unwrap_or(0))
                        .map_err(|_| "GLB WEIGHTS_0 accessor offset overflow")?;
                    let w_off = w_bv_off.checked_add(w_acc_off).ok_or("GLB WEIGHTS_0 offset overflow")?;
                    let w_ctype = w_acc.get("componentType").and_then(Value::as_u64).unwrap_or(0);
                    let w_comp = match w_ctype {
                        5126 => 4usize,
                        5121 => 1,
                        5123 => 2,
                        other => return Err(format!("GLB unsupported WEIGHTS_0 componentType {other}")),
                    };
                    if w_acc.get("type").and_then(Value::as_str) != Some("VEC4") {
                        return Err("GLB WEIGHTS_0 must be VEC4".into());
                    }
                    let w_elem = 4 * w_comp;
                    let w_stride = usize::try_from(w_bv.get("byteStride").and_then(Value::as_u64).unwrap_or(w_elem as u64))
                        .map_err(|_| "GLB WEIGHTS_0 stride overflow")?;
                    let w_end = w_count
                        .checked_sub(1)
                        .and_then(|last| last.checked_mul(w_stride))
                        .and_then(|span| w_off.checked_add(span))
                        .and_then(|end| end.checked_add(w_elem));
                    if w_stride < w_elem || w_count < pos_count || w_end.is_none_or(|end| end > bin.len()) {
                        return Err("GLB WEIGHTS_0 buffer slice out of bounds".into());
                    }

                    let first_bone = joint_map.first().copied().unwrap_or(0) as u16;
                    let mut out_sw = Vec::with_capacity(pos_count);
                    for i in 0..pos_count {
                        let jo = j_off + i * j_stride;
                        let wo = w_off + i * w_stride;
                        let mut joints = [0u16; 4];
                        let mut weights = [0.0f32; 4];
                        for k in 0..4 {
                            let jr = &bin[jo + k * j_comp..];
                            let local_j = match j_ctype {
                                5121 => jr[0] as usize,
                                _ => u16::from_le_bytes([jr[0], jr[1]]) as usize,
                            };
                            let wr = &bin[wo + k * w_comp..];
                            let w_val = match w_ctype {
                                5126 => f32::from_le_bytes([wr[0], wr[1], wr[2], wr[3]]),
                                5121 => f32::from(wr[0]) / 255.0,
                                _ => f32::from(u16::from_le_bytes([wr[0], wr[1]])) / 65535.0,
                            };
                            weights[k] = if w_val.is_finite() && w_val > 0.0 { w_val } else { 0.0 };
                            if weights[k] > 0.0 {
                                let &global_b = joint_map.get(local_j).ok_or_else(|| {
                                    format!("GLB JOINTS_0 joint {local_j} out of bounds for skin {s_idx}")
                                })?;
                                joints[k] = u16::try_from(global_b).map_err(|_| "GLB bone index overflow")?;
                            }
                        }
                        let sum: f32 = weights.iter().sum();
                        if sum > 0.0 && sum.is_finite() {
                            for wk in &mut weights {
                                *wk /= sum;
                            }
                        } else {
                            joints = [first_bone, 0, 0, 0];
                            weights = [1.0, 0.0, 0.0, 0.0];
                        }
                        out_sw.push((joints, weights));
                    }
                    Some(out_sw)
                } else {
                    None
                }
            } else {
                None
            };

            let quant = *weld_quant.get_or_insert_with(|| weld_quant_from_aabb(&prim_bb));
            let mut local_v: Vec<usize> = Vec::with_capacity(pos_count);
            for (i, wp) in world_pts.into_iter().enumerate() {
                let vi = *weld.entry(weld_key_q(wp, quant)).or_insert_with(|| out.add_vert(wp));
                if let Some(ref sw) = prim_skin {
                    if part_skin_weights.len() < out.verts.len() {
                        part_skin_weights.resize(out.verts.len(), ([0; 4], [0.0; 4]));
                        part_skin_written.resize(out.verts.len(), false);
                    }
                    if !part_skin_written[vi] {
                        part_skin_weights[vi] = sw[i];
                        part_skin_written[vi] = true;
                        any_part_weights = true;
                    } else {
                        let as_skin=|(joints,weights)|sculta_anim::rig::VertexSkin{joints,weights};
                        if !crate::rig::same_skin_influences(&as_skin(part_skin_weights[vi]),&as_skin(sw[i])) {
                            return Err("GLB skin has conflicting influences on vertices merged by import weld".into());
                        }
                    }
                }
                local_v.push(vi);
            }

            if skin_out.is_some() {
                if let Some(targets) = prim.get("targets").and_then(Value::as_array) {
                    let target_names = mobj
                        .get("extras")
                        .and_then(|e| e.get("targetNames"))
                        .and_then(Value::as_array);
                    if part_morph_targets.len() < targets.len() {
                        for ti in part_morph_targets.len()..targets.len() {
                            let tname = target_names
                                .and_then(|arr| arr.get(ti))
                                .and_then(Value::as_str)
                                .map(str::to_owned)
                                .unwrap_or_else(|| format!("target_{ti}"));
                            part_morph_targets.push(GlbMorphTarget {
                                driver_eligible: true,
                                name: tname,
                                deltas: vec![[0.0; 3]; out.verts.len()],
                            });
                        }
                    }
                    morph_seen.resize_with(targets.len(),Vec::new);
                    for (ti, target_val) in targets.iter().enumerate() {
                        if let Some(deltas) = read_morph_deltas(
                            target_val,
                            accessors,
                            buffer_views,
                            bin,
                            pos_count,
                            &world_m,
                            convert_yup,
                        )? {
                            let mt = &mut part_morph_targets[ti];
                            if mt.deltas.len() < out.verts.len() {
                                mt.deltas.resize(out.verts.len(), [0.0; 3]);
                            }
                            let seen = &mut morph_seen[ti];
                            seen.resize(out.verts.len(),false);
                            let dense_range_ok = target_val.get("POSITION").and_then(Value::as_u64)
                              .and_then(|i|accessors.get(i as usize)).is_some_and(|a| {
                                let Some(v)=a.get("bufferView").and_then(Value::as_u64).and_then(|i|buffer_views.get(i as usize)) else{return false;};
                                let off=a.get("byteOffset").and_then(Value::as_u64).unwrap_or(0);
                                let voff=v.get("byteOffset").and_then(Value::as_u64).unwrap_or(0);
                                let stride=v.get("byteStride").and_then(Value::as_u64).unwrap_or(12);
                                let len=v.get("byteLength").and_then(Value::as_u64).unwrap_or(0);
                                v.get("buffer").and_then(Value::as_u64)==Some(0) &&
                                  off%4==0 && voff%4==0 && (12..=252).contains(&stride) && stride%4==0
                                  && voff.checked_add(len).is_some_and(|last|last<=bin.len() as u64)
                                  && ((pos_count-1) as u64).checked_mul(stride).and_then(|n|n.checked_add(12)).and_then(|n|n.checked_add(off)).is_some_and(|e|e<=len)
                                  && !a.get("normalized").and_then(Value::as_bool).unwrap_or(false)
                              });
                            if !dense_range_ok || target_val.as_object().is_none_or(|v|v.len()!=1) { mt.driver_eligible=false; }
                            for (i, &vi) in local_v.iter().enumerate() {
                                if seen[vi] && mt.deltas[vi] != deltas[i] { mt.driver_eligible=false; }
                                seen[vi]=true;
                                mt.deltas[vi] = deltas[i];
                            }
                        } else {
                            part_morph_targets[ti].driver_eligible=false;
                        }
                    }
                }
            }

            // Optional per-vertex COLOR_0 (glTF 2.0 linear VEC3/VEC4 in FLOAT/UNSIGNED_SHORT/UNSIGNED_BYTE)
            let local_colors: Option<Vec<[f32; 4]>> = if let Some(col_acc_i) =
                prim.get("attributes").and_then(|a| a.get("COLOR_0")).and_then(|v| v.as_u64())
            {
                let col_acc = accessors.get(col_acc_i as usize).ok_or("GLB COLOR_0 accessor OOB")?;
                let col_bv_i = col_acc
                    .get("bufferView")
                    .and_then(|v| v.as_u64())
                    .ok_or("GLB COLOR_0 missing bufferView")? as usize;
                let col_bv = buffer_views.get(col_bv_i).ok_or("GLB COLOR_0 bufferView OOB")?;
                let col_count = usize::try_from(col_acc.get("count").and_then(|v| v.as_u64()).unwrap_or(0))
                    .map_err(|_| "GLB COLOR_0 count overflow")?;
                let ctype = col_acc.get("componentType").and_then(|v| v.as_u64()).unwrap_or(5126);
                let num_comps: usize = match col_acc.get("type").and_then(|v| v.as_str()) {
                    Some("VEC3") => 3,
                    Some("VEC4") => 4,
                    _ => 0,
                };
                let comp_sz: usize = match ctype {
                    5121 => 1,
                    5123 => 2,
                    5126 => 4,
                    _ => 0,
                };
                if col_count == pos_count && num_comps >= 3 && comp_sz > 0 {
                    let elem_sz = num_comps * comp_sz;
                    let bv_off = usize::try_from(col_bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0))
                        .map_err(|_| "GLB COLOR_0 bufferView offset overflow")?;
                    let acc_off = usize::try_from(col_acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0))
                        .map_err(|_| "GLB COLOR_0 accessor offset overflow")?;
                    let off = bv_off.checked_add(acc_off).ok_or("GLB COLOR_0 offset overflow")?;
                    let stride = usize::try_from(col_bv.get("byteStride").and_then(|v| v.as_u64()).unwrap_or(elem_sz as u64))
                        .map_err(|_| "GLB COLOR_0 stride overflow")?;
                    let end_opt = col_count
                        .checked_sub(1)
                        .and_then(|last| last.checked_mul(stride))
                        .and_then(|span| off.checked_add(span))
                        .and_then(|e| e.checked_add(elem_sz));
                    if stride >= elem_sz && end_opt.is_some_and(|e| e <= bin.len()) {
                        let mut cols = Vec::with_capacity(col_count);
                        for i in 0..col_count {
                            let base = off + i * stride;
                            let mut lin = [1.0f32; 4];
                            for (k, ch) in lin.iter_mut().enumerate().take(num_comps) {
                                let o = base + k * comp_sz;
                                *ch = match ctype {
                                    5121 => bin[o] as f32 / 255.0,
                                    5123 => u16::from_le_bytes([bin[o], bin[o + 1]]) as f32 / 65535.0,
                                    5126 => {
                                        let v = f32::from_le_bytes([bin[o], bin[o + 1], bin[o + 2], bin[o + 3]]);
                                        if v.is_finite() { v.clamp(0.0, 1.0) } else { 1.0 }
                                    }
                                    _ => 1.0,
                                };
                            }
                            cols.push(crate::export::linear_rgba_to_srgb(lin));
                        }
                        Some(cols)
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            };

            // Optional PBR material, with the UV transform its images sample TEXCOORD_0 through
            let mat: Option<(u16, UvTransform)> = prim
                .get("material")
                .and_then(|v| v.as_u64())
                .map(|mi| mi as usize)
                .and_then(|mi| {
                    if let Some(&cached) = mat_map.get(&mi) {
                        return Some(cached);
                    }
                    let mval = mats_arr?.get(mi)?;
                    let pbr = mval.get("pbrMetallicRoughness");
                    // glTF 2.0: alpha is ignored unless alphaMode is BLEND or MASK (default OPAQUE).
                    let alpha_mode = mval.get("alphaMode").and_then(|v| v.as_str());
                    let uses_alpha = matches!(alpha_mode, Some("BLEND" | "MASK"));
                    let alpha_cutoff = (alpha_mode == Some("MASK")).then(|| {
                        mval.get("alphaCutoff")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.5) as f32
                    });
                    let col = pbr
                        .and_then(|p| p.get("baseColorFactor"))
                        .and_then(|v| v.as_array())
                        .filter(|a| a.len() >= 3)
                        .map(|a| {
                            crate::export::linear_rgba_to_srgb([
                                a[0].as_f64().unwrap_or(0.7) as f32,
                                a[1].as_f64().unwrap_or(0.7) as f32,
                                a[2].as_f64().unwrap_or(0.7) as f32,
                                a.get(3).and_then(|x| x.as_f64()).filter(|_| uses_alpha).unwrap_or(1.0) as f32,
                            ])
                        })
                        .unwrap_or([1.0; 4]);
                    let metallic = pbr.and_then(|p| p.get("metallicFactor")).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
                    let roughness = pbr.and_then(|p| p.get("roughnessFactor")).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
                    let emissive = mval
                        .get("emissiveFactor")
                        .and_then(|v| v.as_array())
                        .filter(|a| a.len() >= 3)
                        .map(|a| [
                            crate::export::linear_to_srgb(a[0].as_f64().unwrap_or(0.0) as f32),
                            crate::export::linear_to_srgb(a[1].as_f64().unwrap_or(0.0) as f32),
                            crate::export::linear_to_srgb(a[2].as_f64().unwrap_or(0.0) as f32),
                        ])
                        .unwrap_or([0.0, 0.0, 0.0]);
                    let exts = mval.get("extensions");
                    let emissive_strength = exts
                        .and_then(|e| e.get("KHR_materials_emissive_strength"))
                        .and_then(|e| e.get("emissiveStrength"))
                        .and_then(|v| v.as_f64())
                        .unwrap_or(1.0) as f32;
                    let transmission = exts
                        .and_then(|e| e.get("KHR_materials_transmission"))
                        .and_then(|e| e.get("transmissionFactor"))
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0) as f32;
                    let ior = exts
                        .and_then(|e| e.get("KHR_materials_ior"))
                        .and_then(|e| e.get("ior"))
                        .and_then(|v| v.as_f64())
                        .unwrap_or(1.5) as f32;
                    let double_sided = mval
                        .get("doubleSided")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    let clearcoat_ext = exts.and_then(|e| e.get("KHR_materials_clearcoat"));
                    let clearcoat = clearcoat_ext
                        .and_then(|e| e.get("clearcoatFactor"))
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0) as f32;
                    let clearcoat_roughness = clearcoat_ext
                        .and_then(|e| e.get("clearcoatRoughnessFactor"))
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0) as f32;
                    let sheen_ext = exts.and_then(|e| e.get("KHR_materials_sheen"));
                    let sheen_color = sheen_ext
                        .and_then(|e| e.get("sheenColorFactor"))
                        .and_then(|v| v.as_array())
                        .filter(|a| a.len() >= 3)
                        .map(|a| [
                            crate::export::linear_to_srgb(a[0].as_f64().unwrap_or(0.0) as f32),
                            crate::export::linear_to_srgb(a[1].as_f64().unwrap_or(0.0) as f32),
                            crate::export::linear_to_srgb(a[2].as_f64().unwrap_or(0.0) as f32),
                        ])
                        .unwrap_or([0.0, 0.0, 0.0]);
                    let sheen_roughness = sheen_ext
                        .map(|e| {
                            e.get("sheenRoughnessFactor")
                                .and_then(|v| v.as_f64())
                                .unwrap_or(0.0) as f32
                        })
                        .unwrap_or(0.5);
                    let name = mval.get("name").and_then(|v| v.as_str()).unwrap_or("imported_mat").to_string();
                    // Slot 0 stays the default material so primitives without one keep it (#187).
                    if out.materials.is_empty() {
                        out.materials.push(Material::default());
                    }
                    let base_info = pbr.and_then(|p| p.get("baseColorTexture"));
                    let emissive_info = mval.get("emissiveTexture");
                    let normal_info = mval.get("normalTexture");
                    let mr_info = pbr.and_then(|p| p.get("metallicRoughnessTexture"));
                    let occ_info = mval.get("occlusionTexture");
                    let mut chosen_xf: Option<UvTransform> = None;
                    let gltf_ctx = (&gltf, buffer_views.as_slice(), bin);
                    let base_color_tex = read_compatible_texture(
                        base_info,
                        "base-color images",
                        &mut chosen_xf,
                        gltf_ctx,
                        &mut images,
                        warnings,
                    );
                    let emissive_tex = read_compatible_texture(
                        emissive_info,
                        "emissive images",
                        &mut chosen_xf,
                        gltf_ctx,
                        &mut images,
                        warnings,
                    );
                    let normal_tex = read_compatible_texture(
                        normal_info,
                        "normal maps",
                        &mut chosen_xf,
                        gltf_ctx,
                        &mut images,
                        warnings,
                    );
                    let normal_scale = normal_info
                        .and_then(|v| v.get("scale"))
                        .and_then(Value::as_f64)
                        .unwrap_or(1.0) as f32;
                    let orm_tex = read_compatible_texture(
                        mr_info,
                        "metallic-roughness maps",
                        &mut chosen_xf,
                        gltf_ctx,
                        &mut images,
                        warnings,
                    );
                    let mut occlusion_strength = occ_info
                        .and_then(|v| v.get("strength"))
                        .and_then(Value::as_f64)
                        .unwrap_or(1.0) as f32;
                    let mut occlusion_tex = read_compatible_texture(
                        occ_info,
                        "occlusion maps",
                        &mut chosen_xf,
                        gltf_ctx,
                        &mut images,
                        warnings,
                    );
                    if let Some(occ) = &occlusion_tex {
                        // Compare the sampler too: one glTF image can be sampled in distinct ways.
                        if orm_tex.as_ref().is_some_and(|mr| {
                            occ.mime == mr.mime && occ.data == mr.data && occ.sampler == mr.sampler
                        }) {
                            occlusion_tex = None;
                        }
                    } else if orm_tex.is_some() {
                        // In glTF the metallic-roughness texture's red channel means nothing
                        // unless an occlusionTexture actually and compatibly references it.
                        occlusion_strength = 0.0;
                    }
                    let uv_xf = chosen_xf.unwrap_or_else(|| texture_transform(None));
                    let slot = out.materials.len() as u16;
                    out.materials.push(Material {
                        name,
                        color: col,
                        metallic,
                        roughness,
                        emissive,
                        emissive_strength,
                        transmission,
                        ior,
                        double_sided,
                        clearcoat,
                        clearcoat_roughness,
                        sheen_color,
                        sheen_roughness,
                        alpha_cutoff,
                        base_color_tex,
                        emissive_tex,
                        normal_tex,
                        normal_scale,
                        orm_tex,
                        occlusion_tex,
                        occlusion_strength,
                        translucency: 0.0,
                        sss: 0.0,
                        anisotropy: 0.0,
                        absorption: [0.0; 3],
                        sss_color: [1.0, 0.38, 0.22],
                        surface_mods: Vec::new(),
                    });
                    mat_map.insert(mi, (slot, uv_xf));
                    Some((slot, uv_xf))
                });
            let mat_slot = mat.map(|(slot, _)| slot);
            let uv_xf = mat.map_or(texture_transform(None), |(_, xf)| xf);
            if prim["attributes"].as_object().is_some_and(|attrs| {
                attrs.keys().any(|key| key.starts_with("TEXCOORD_") && key != "TEXCOORD_0")
            }) {
                warnings.record("extra UV sets TEXCOORD_1+");
            }
            let local_uvs = read_texcoord0(prim, accessors, buffer_views, bin, pos_count, &uv_xf)?;
            let local_normals = read_normals(prim, accessors, buffer_views, bin, pos_count, &world_m, convert_yup)?;
            let local_tangents = read_tangents(prim, accessors, buffer_views, bin, pos_count, &world_m, convert_yup)?;

            // Read triangle local indices (0..pos_count) so both vertices and COLOR_0 align.
            let local_indices: Vec<usize> = if let Some(idx_acc_i) = prim.get("indices").and_then(|v| v.as_u64()) {
                let idx_acc = accessors.get(idx_acc_i as usize).ok_or("GLB indices accessor OOB")?;
                let idx_bv_i = idx_acc.get("bufferView").and_then(|v| v.as_u64()).ok_or("GLB indices missing bufferView")? as usize;
                let idx_bv = buffer_views.get(idx_bv_i).ok_or("GLB indices bufferView OOB")?;
                let count = usize::try_from(idx_acc.get("count").and_then(|v| v.as_u64()).unwrap_or(0))
                    .map_err(|_| "GLB indices count overflow")?;
                let ctype = idx_acc.get("componentType").and_then(|v| v.as_u64()).unwrap_or(5123);
                let idx_bv_off = usize::try_from(idx_bv.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0))
                    .map_err(|_| "GLB indices bufferView offset overflow")?;
                let idx_acc_off = usize::try_from(idx_acc.get("byteOffset").and_then(|v| v.as_u64()).unwrap_or(0))
                    .map_err(|_| "GLB indices accessor offset overflow")?;
                let ioff = idx_bv_off.checked_add(idx_acc_off).ok_or("GLB indices offset overflow")?;
                let elem_sz = match ctype {
                    5121 => 1usize,
                    5123 => 2usize,
                    5125 => 4usize,
                    other => return Err(format!("GLB unsupported index componentType {other}")),
                };
                let iend = count.checked_mul(elem_sz).and_then(|n| ioff.checked_add(n));
                if iend.is_none_or(|end| end > bin.len()) {
                    return Err("GLB indices buffer out of bounds".into());
                }
                if count > MAX_IMPORT_FACES * 3 + 3 {
                    return Err(format!("GLB exceeds max face budget ({MAX_IMPORT_FACES})"));
                }
                let mut v = Vec::with_capacity(count);
                for i in 0..count {
                    let o = ioff + i * elem_sz;
                    let ix = match ctype {
                        5121 => bin[o] as usize,
                        5123 => u16::from_le_bytes([bin[o], bin[o + 1]]) as usize,
                        5125 => u32::from_le_bytes([bin[o], bin[o + 1], bin[o + 2], bin[o + 3]]) as usize,
                        _ => 0,
                    };
                    if ix >= local_v.len() {
                        return Err("GLB index exceeds POSITION count".into());
                    }
                    v.push(ix);
                }
                v
            } else {
                (0..local_v.len()).collect()
            };

            // Strip parity advances even across degenerate connector triangles.
            let stride = if mode == 5 { 1 } else { 3 };
            for (i, tri_local) in local_indices.windows(3).step_by(stride).enumerate() {
                if face_count >= MAX_IMPORT_FACES {
                    return Err(format!("GLB exceeds max face budget ({MAX_IMPORT_FACES})"));
                }
                let tri = [local_v[tri_local[0]], local_v[tri_local[1]], local_v[tri_local[2]]];
                if tri[0] != tri[1] && tri[1] != tri[2] && tri[2] != tri[0] {
                    let (ordered, col_ord) = if flip_winding ^ (mode == 5 && i % 2 != 0) {
                        ([tri[0], tri[2], tri[1]], [tri_local[0], tri_local[2], tri_local[1]])
                    } else {
                        ([tri[0], tri[1], tri[2]], [tri_local[0], tri_local[1], tri_local[2]])
                    };
                    face_count += 1;
                    let fi = out.add_face(SmallVec::from_slice(&ordered), 0, Some("imported"));
                    if let Some(slot) = mat_slot {
                        out.faces[fi].mat_id = slot;
                    }
                    if let Some(ref cols) = local_colors {
                        out.faces[fi].colors = vec![cols[col_ord[0]], cols[col_ord[1]], cols[col_ord[2]]];
                    }
                    if let Some(ref uvs) = local_uvs {
                        out.faces[fi].uvs = vec![uvs[col_ord[0]], uvs[col_ord[1]], uvs[col_ord[2]]];
                    }
                    if let Some(ref nrms) = local_normals {
                        out.faces[fi].normals = vec![nrms[col_ord[0]], nrms[col_ord[1]], nrms[col_ord[2]]];
                    }
                    if let Some(ref tans) = local_tangents {
                        out.faces[fi].tangents = vec![tans[col_ord[0]], tans[col_ord[1]], tans[col_ord[2]]];
                    }
                }
            }
        }
        if separate_parts {
            if !out.faces.is_empty() {
                let fallback = format!("part_{}", parts.len() + 1);
                let base = name.filter(|name| !name.is_empty()).unwrap_or(&fallback);
                let mut unique = base.to_owned();
                let mut suffix = 2;
                while !names.insert(unique.clone()) {
                    unique = format!("{base}_{suffix}");
                    suffix += 1;
                }
                drop_unused_default_slot(&mut out);
                ensure_outward_winding_if_closed(&mut out);
                let mut segments = Vec::new();
                let mut parent = group;
                while let Some(i) = parent {
                    let (segment, next) = ancestors[i];
                    path_budget = path_budget.checked_sub(segment.len() + 1)
                        .ok_or("GLB group paths exceed the import size budget")?;
                    segments.push(segment);
                    parent = next;
                }
                segments.reverse();
                if any_part_weights {
                    if let Some(skin_data) = skin_out.as_deref_mut() {
                        part_skin_weights.resize(out.verts.len(), ([0; 4], [0.0; 4]));
                        skin_data.part_weights.push((unique.clone(), std::mem::take(&mut part_skin_weights)));
                    }
                }
                if !part_morph_targets.is_empty() {
                    if let Some(skin_data) = skin_out.as_deref_mut() {
                        let nv = out.verts.len();
                        for (i,mt) in part_morph_targets.iter_mut().enumerate() {
                            if morph_seen.get(i).is_none_or(|v|v.len()!=nv || v.iter().any(|w| !w)) || prims.len()!=1 { mt.driver_eligible=false; }
                            mt.deltas.resize(nv, [0.0; 3]);
                        }
                        skin_data.morph_targets.push((unique.clone(), std::mem::take(&mut part_morph_targets)));
                    }
                }
                parts.push((unique, segments.join("/"), std::mem::take(&mut out)));
            } else {
                out = PolyMesh::new();
            }
            weld.clear();
            weld_quant = None;
            mat_map.clear();
            part_skin_weights.clear();
            part_skin_written.clear();
            any_part_weights = false;
            part_morph_targets.clear();
            morph_seen.clear();
        }
    }
    if !separate_parts && !out.faces.is_empty() {
        drop_unused_default_slot(&mut out);
        ensure_outward_winding_if_closed(&mut out);
        parts.push((String::new(), String::new(), out));
    }
    if parts.is_empty() {
        return Err(if separate_parts { "GLB contained no visual triangle meshes" } else { "GLB contained no triangle meshes" }.into());
    }
    Ok(parts)
}

/// Drop the reserved default material slot (#187) when every face has a real material.
fn drop_unused_default_slot(out: &mut PolyMesh) {
    if !out.materials.is_empty() && out.faces.iter().all(|f| f.mat_id != 0) {
        out.materials.remove(0);
        for f in &mut out.faces {
            f.mat_id -= 1;
        }
    }
}

/// Load the active scene as named CAD parts from a binary glTF file.
pub fn read_glb_parts_file(path: &Path, yup: Option<bool>) -> Result<Vec<(String, PolyMesh)>, String> {
    Ok(read_glb_parts_with_groups_file(path, yup)?.into_iter().map(|(name, _, mesh)| (name, mesh)).collect())
}

/// File form of [`read_glb_parts_with_groups`], with the same bounded read as single-part imports.
pub fn read_glb_parts_with_groups_file(
    path: &Path,
    yup: Option<bool>,
) -> Result<Vec<(String, String, PolyMesh)>, String> {
    read_glb_parts_with_groups(&read_glb_file(path)?, yup)
}

pub(crate) fn read_glb_file(path: &Path) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(MAX_IMPORT_BYTES as u64 + 1).read_to_end(&mut bytes)
        .map_err(|e| format!("read {}: {e}", path.display()))?;
    Ok(bytes)
}

/// Convert named static geometry into the explicit boolean union of its solids.
/// Verified multi-shell parts (including cavities) can be used as a single operand.
pub fn union_glb_parts(parts: Vec<(String, PolyMesh)>) -> Result<PolyMesh, String> {
    use crate::boolean::{boolean_op, check_overlapping_components, BoolOp, OverlapCheck};
    use crate::invariants::MeshInvariants;

    const MAX_OPERANDS: usize = 128;
    let mut operands = Vec::new();
    for (name, mesh) in parts {
        match check_overlapping_components(&mesh) {
            OverlapCheck::Clear => operands.push(mesh),
            OverlapCheck::Unverified => return Err(format!("cannot verify shells in '{name}'")),
            OverlapCheck::Overlap => {
                let groups = crate::boolean::connected_face_groups(&mesh);
                if operands.len() + groups.len() > MAX_OPERANDS {
                    return Err(format!("solid conversion exceeds {MAX_OPERANDS} operands"));
                }
                for group in groups {
                    let mut shell = PolyMesh::new();
                    let mut indices = HashMap::new();
                    for fi in group {
                        let src = &mesh.faces[fi];
                        let ring = src.verts.iter().map(|&v| {
                            *indices.entry(v).or_insert_with(|| shell.add_vert(mesh.verts[v]))
                        }).collect::<SmallVec<[usize; 4]>>();
                        let fi = shell.add_face(ring, src.op_id, Some("imported"));
                        shell.faces[fi].mat_id = src.mat_id;
                    }
                    if shell.signed_volume() <= 0.0 {
                        return Err(format!("cannot union inward or volume-less shell in '{name}'"));
                    }
                    shell.materials.clone_from(&mesh.materials);
                    operands.push(shell);
                }
            }
        }
        if operands.len() > MAX_OPERANDS {
            return Err(format!("solid conversion exceeds {MAX_OPERANDS} operands"));
        }
    }
    for operand in &operands {
        let inv = MeshInvariants::compute(operand);
        if !inv.watertight || !inv.consistent_winding || inv.has_negligible_volume() {
            return Err("solid conversion requires closed, consistently wound operands".into());
        }
    }
    let mut operands = operands.into_iter();
    let first = operands.next().ok_or("no visual solids to union")?;
    operands.try_fold(first, |out, shell| boolean_op(&out, &shell, BoolOp::Union, None, 0))
}

pub(crate) fn step_import_hint(ext: &str) -> Option<String> {
    let ext = ext.to_ascii_lowercase();
    matches!(ext.as_str(), "step" | "stp").then(|| format!(
        "Convert STEP with the optional CLI `sculta-cad import-step part.{ext} --out part.glb`"
    ))
}

/// Import mesh bytes by format extension (`glb`, `obj`, `stl`) with optional `yup` override for `.glb`.
pub fn import_mesh_bytes_with_opts(bytes: &[u8], ext: &str, yup: Option<bool>) -> Result<PolyMesh, String> {
    match ext.trim_start_matches('.').to_lowercase().as_str() {
        "glb" => read_glb_bytes_with_opts(bytes, yup),
        "obj" => read_obj_bytes(bytes),
        "stl" => read_stl_bytes(bytes),
        other => {
            let mut error = format!("unsupported import extension '.{other}' (supported: .glb, .obj, .stl)");
            if other == "3mf" {
                error.push_str(". 3MF is export-only. To reload at the same scale, export .glb from the original model and use the same scene unit.");
            } else if let Some(hint) = step_import_hint(other) {
                error.push_str(&format!(". {hint}, then use load(\"part.glb\")"));
            }
            Err(error)
        }
    }
}

/// Import mesh bytes by format extension (`glb`, `obj`, `stl`).
pub fn import_mesh_bytes(bytes: &[u8], ext: &str) -> Result<PolyMesh, String> {
    import_mesh_bytes_with_opts(bytes, ext, None)
}

/// Import mesh file from disk by extension (`.glb`, `.obj`, `.stl`) with optional `yup` override for `.glb`.
pub fn import_mesh_with_opts(path: &Path, yup: Option<bool>) -> Result<PolyMesh, String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    import_mesh_bytes_with_opts(&bytes, ext, yup)
}

/// Import mesh file from disk by extension (`.glb`, `.obj`, `.stl`).
pub fn import_mesh(path: &Path) -> Result<PolyMesh, String> {
    import_mesh_with_opts(path, None)
}

/// High-level scene metadata summary extracted from a `.glb` JSON chunk.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GlbSummary {
    pub lights: usize,
    pub cameras: usize,
    pub has_sky: bool,
    pub animations: usize,
    pub skins: usize,
    pub morph_targets: usize,
    pub nodes: usize,
}

/// Summarize scene metadata from a `.glb` binary by parsing only its JSON chunk.
pub fn summarize_glb(bytes: &[u8]) -> Result<GlbSummary, String> {
    if bytes.len() < 20 {
        return Err("GLB too short".into());
    }
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err(format!("GLB exceeds max size ({MAX_IMPORT_BYTES} bytes)"));
    }
    let magic = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    if magic != 0x4654_6C67 {
        return Err("GLB invalid magic header (expected 'glTF')".into());
    }
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    if version != 2 {
        return Err(format!("unsupported GLB version {version} (expected 2)"));
    }
    let mut off = 12usize;
    let mut json_slice: Option<&[u8]> = None;
    while bytes.len().saturating_sub(off) >= 8 {
        let clen =
            u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
                as usize;
        let ctype =
            u32::from_le_bytes([bytes[off + 4], bytes[off + 5], bytes[off + 6], bytes[off + 7]]);
        off += 8;
        let end = off.checked_add(clen).ok_or("GLB chunk length overflow")?;
        if end > bytes.len() {
            return Err("GLB chunk length out of bounds".into());
        }
        if ctype == 0x4E4F_534A {
            json_slice = Some(&bytes[off..end]);
            break;
        }
        off = end;
    }
    let json_bytes = json_slice.ok_or("GLB missing JSON chunk")?;
    let gltf: Value =
        serde_json::from_slice(json_bytes).map_err(|e| format!("GLB JSON parse: {e}"))?;

    let lights = gltf
        .pointer("/extensions/KHR_lights_punctual/lights")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let cameras = gltf
        .get("cameras")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let has_sky = gltf
        .pointer("/asset/extras/sculta_sky")
        .is_some_and(|v| !v.is_null());
    let animations = gltf
        .get("animations")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let skins = gltf
        .get("skins")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let morph_targets = gltf
        .get("meshes")
        .and_then(Value::as_array)
        .map_or(0, |meshes| {
            meshes
                .iter()
                .filter_map(|m| m.get("primitives").and_then(Value::as_array)?.first())
                .filter_map(|p| p.get("targets").and_then(Value::as_array))
                .map(Vec::len)
                .sum()
        });
    let nodes = gltf
        .get("nodes")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);

    Ok(GlbSummary {
        lights,
        cameras,
        has_sky,
        animations,
        skins,
        morph_targets,
        nodes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrap_json_as_glb(json: &str) -> Vec<u8> {
        let mut json_bytes = json.as_bytes().to_vec();
        while !json_bytes.len().is_multiple_of(4) {
            json_bytes.push(b' ');
        }
        let total_len = 12 + 8 + json_bytes.len();
        let mut out = Vec::with_capacity(total_len);
        out.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&(total_len as u32).to_le_bytes());
        out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
        out.extend_from_slice(&json_bytes);
        out
    }

    #[test]
    fn summarize_glb_counts_metadata() {
        let json = r#"{
            "asset": {"version": "2.0", "extras": {"sculta_sky": {"zenith": [0.1, 0.2, 0.3]}}},
            "extensions": {"KHR_lights_punctual": {"lights": [{"type": "directional"}]}},
            "cameras": [{"type": "perspective"}],
            "animations": [{"channels": [], "samplers": []}],
            "nodes": [{"name": "a"}, {"name": "b"}]
        }"#;
        let glb = wrap_json_as_glb(json);
        let summary = summarize_glb(&glb).unwrap();
        assert_eq!(
            summary,
            GlbSummary {
                lights: 1,
                cameras: 1,
                has_sky: true,
                animations: 1,
                skins: 0,
                morph_targets: 0,
                nodes: 2,
            }
        );
    }

    #[test]
    fn read_glb_rigged_imports_linear_and_step_animation_clips() {
        let mut bin = Vec::new();
        let mut push_padded = |bytes: &[u8]| -> (usize, usize) {
            while !bin.len().is_multiple_of(4) {
                bin.push(0);
            }
            let off = bin.len();
            bin.extend_from_slice(bytes);
            (off, bytes.len())
        };

        // 0: positions (3 * VEC3 f32)
        let mut pos_bytes = Vec::new();
        for p in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for c in p {
                pos_bytes.extend_from_slice(&c.to_le_bytes());
            }
        }
        let (pos_off, pos_len) = push_padded(&pos_bytes);

        // 1: JOINTS_0 (3 * VEC4 u8)
        let joints_bytes = [0u8, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0];
        let (j_off, j_len) = push_padded(&joints_bytes);

        // 2: WEIGHTS_0 (3 * VEC4 f32)
        let mut weights_bytes = Vec::new();
        for _ in 0..3 {
            for w in [1.0f32, 0.0, 0.0, 0.0] {
                weights_bytes.extend_from_slice(&w.to_le_bytes());
            }
        }
        let (w_off, w_len) = push_padded(&weights_bytes);

        // 3: rot times (2 * f32)
        let mut rot_t_bytes = Vec::new();
        for t in [0.0f32, 1.0] {
            rot_t_bytes.extend_from_slice(&t.to_le_bytes());
        }
        let (rt_off, rt_len) = push_padded(&rot_t_bytes);

        // 4: rot values (2 * VEC4 f32)
        let s = std::f32::consts::FRAC_1_SQRT_2;
        let mut rot_v_bytes = Vec::new();
        for q in [[0.0f32, 0.0, 0.0, 1.0], [0.0, 0.0, s, s]] {
            for c in q {
                rot_v_bytes.extend_from_slice(&c.to_le_bytes());
            }
        }
        let (rv_off, rv_len) = push_padded(&rot_v_bytes);

        // 5: trans times (2 * f32)
        let mut tr_t_bytes = Vec::new();
        for t in [0.0f32, 0.5] {
            tr_t_bytes.extend_from_slice(&t.to_le_bytes());
        }
        let (tt_off, tt_len) = push_padded(&tr_t_bytes);

        // 6: trans values (2 * VEC3 f32)
        let mut tr_v_bytes = Vec::new();
        for p in [[0.0f32, 0.0, 0.0], [1.0, 2.0, 0.0]] {
            for c in p {
                tr_v_bytes.extend_from_slice(&c.to_le_bytes());
            }
        }
        let (tv_off, tv_len) = push_padded(&tr_v_bytes);

        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }

        let json = format!(
            r#"{{
                "asset": {{"version": "2.0"}},
                "scene": 0,
                "scenes": [{{"nodes": [0, 1]}}],
                "nodes": [
                    {{"name": "mesh_node", "mesh": 0, "skin": 0}},
                    {{"name": "root", "children": [2]}},
                    {{"name": "arm", "translation": [0.0, 1.0, 0.0]}}
                ],
                "meshes": [{{
                    "name": "body",
                    "primitives": [{{"attributes": {{"POSITION": 0, "JOINTS_0": 1, "WEIGHTS_0": 2}}}}]
                }}],
                "skins": [{{"joints": [1, 2]}}],
                "animations": [{{
                    "name": "Walk",
                    "samplers": [
                        {{"input": 3, "output": 4, "interpolation": "LINEAR"}},
                        {{"input": 5, "output": 6, "interpolation": "STEP"}}
                    ],
                    "channels": [
                        {{"sampler": 0, "target": {{"node": 2, "path": "rotation"}}}},
                        {{"sampler": 1, "target": {{"node": 1, "path": "translation"}}}}
                    ]
                }}],
                "buffers": [{{"byteLength": {}}}],
                "bufferViews": [
                    {{"buffer": 0, "byteOffset": {pos_off}, "byteLength": {pos_len}}},
                    {{"buffer": 0, "byteOffset": {j_off}, "byteLength": {j_len}}},
                    {{"buffer": 0, "byteOffset": {w_off}, "byteLength": {w_len}}},
                    {{"buffer": 0, "byteOffset": {rt_off}, "byteLength": {rt_len}}},
                    {{"buffer": 0, "byteOffset": {rv_off}, "byteLength": {rv_len}}},
                    {{"buffer": 0, "byteOffset": {tt_off}, "byteLength": {tt_len}}},
                    {{"buffer": 0, "byteOffset": {tv_off}, "byteLength": {tv_len}}}
                ],
                "accessors": [
                    {{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"}},
                    {{"bufferView": 1, "componentType": 5121, "count": 3, "type": "VEC4"}},
                    {{"bufferView": 2, "componentType": 5126, "count": 3, "type": "VEC4"}},
                    {{"bufferView": 3, "componentType": 5126, "count": 2, "type": "SCALAR"}},
                    {{"bufferView": 4, "componentType": 5126, "count": 2, "type": "VEC4"}},
                    {{"bufferView": 5, "componentType": 5126, "count": 2, "type": "SCALAR"}},
                    {{"bufferView": 6, "componentType": 5126, "count": 2, "type": "VEC3"}}
                ]
            }}"#,
            bin.len()
        );
        let mut json_bytes = json.into_bytes();
        while !json_bytes.len().is_multiple_of(4) {
            json_bytes.push(b' ');
        }
        let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total_len);
        glb.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&(total_len as u32).to_le_bytes());
        glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
        glb.extend_from_slice(&json_bytes);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x004E_4942u32.to_le_bytes());
        glb.extend_from_slice(&bin);

        let (_parts, skin) = read_glb_rigged(&glb, Some(true)).unwrap();
        assert_eq!(skin.bones.len(), 2);
        assert_eq!(skin.anim_clips.len(), 1);
        let clip = &skin.anim_clips[0];
        assert_eq!(clip.name, "Walk");
        assert_eq!(clip.channels.len(), 2);

        let rot_ch = &clip.channels[0];
        assert_eq!(rot_ch.bone_index, 1);
        assert_eq!(rot_ch.path, GlbAnimPath::Rotation);
        assert!(!rot_ch.step);
        assert_eq!(rot_ch.times, vec![0.0, 1.0]);
        assert!((rot_ch.values[0][3] - 1.0).abs() < 1e-6);
        assert!((rot_ch.values[1][1] + f64::from(s)).abs() < 1e-6);
        assert!((rot_ch.values[1][3] - f64::from(s)).abs() < 1e-6);

        let tr_ch = &clip.channels[1];
        assert_eq!(tr_ch.bone_index, 0);
        assert_eq!(tr_ch.path, GlbAnimPath::Translation);
        assert!(tr_ch.step);
        assert_eq!(tr_ch.times, vec![0.0, 0.5]);
        assert_eq!(tr_ch.values[0], [0.0, 0.0, 0.0, 0.0]);
        assert!((tr_ch.values[1][0] - 1.0).abs() < 1e-6);
        assert!(tr_ch.values[1][1].abs() < 1e-6);
        assert!((tr_ch.values[1][2] - 2.0).abs() < 1e-6);
    }

    #[test]
    fn glb_roundtrip_preserves_normals_tangents_and_occlusion_tex() {
        let mut mesh = PolyMesh::new();
        let v0 = mesh.add_vert(Vec3::new(0.0, 0.0, 0.0));
        let v1 = mesh.add_vert(Vec3::new(1.0, 0.0, 0.0));
        let v2 = mesh.add_vert(Vec3::new(0.0, 1.0, 0.0));
        let fi = mesh.add_face(SmallVec::from_slice(&[v0, v1, v2]), 0, Some("tri"));

        let custom_n = [0.0f32, 0.6, 0.8];
        let custom_t = [1.0f32, 0.0, 0.0, -1.0];
        mesh.faces[fi].normals = vec![custom_n; 3];
        mesh.faces[fi].tangents = vec![custom_t; 3];
        mesh.faces[fi].uvs = vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
        mesh.faces[fi].mat_id = 0;

        // Distinct 1x1 PNG bytes for orm_tex vs occlusion_tex.
        let orm_png = vec![
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00,
            0x00, 0x90, 0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08,
            0xD7, 0x63, 0xF8, 0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D,
            0xB0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        let occ_png = vec![
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00,
            0x00, 0x90, 0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, 0x49, 0x44, 0x41, 0x54, 0x08,
            0xD7, 0x63, 0x60, 0x60, 0x60, 0x00, 0x00, 0x00, 0x04, 0x00, 0x01, 0x27, 0x34, 0x27,
            0x0A, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        mesh.materials.push(Material {
            name: "mat_occ".into(),
            orm_tex: Some(Texture {
                name: "orm.png".into(),
                mime: "image/png",
                data: Arc::from(orm_png.as_slice()),
                sampler: [0; 4],
            }),
            occlusion_tex: Some(Texture {
                name: "occ.png".into(),
                mime: "image/png",
                data: Arc::from(occ_png.as_slice()),
                sampler: [0; 4],
            }),
            occlusion_strength: 0.5,
            ..Material::default()
        });

        let glb = crate::export::write_glb_bytes(&mesh, true).expect("export GLB");
        let mut warnings = GlbImportWarnings::default();
        let parts = read_glb_geometry(&glb, Some(true), true, None, &mut warnings, None)
            .expect("re-import GLB");
        assert_eq!(parts.len(), 1);
        let imported = &parts[0].2;
        assert_eq!(imported.faces.len(), 1);
        let f = &imported.faces[0];
        assert_eq!(f.normals.len(), 3);
        assert_eq!(f.tangents.len(), 3);
        for k in 0..3 {
            assert!((f.normals[k][0] - custom_n[0]).abs() < 1e-4);
            assert!((f.normals[k][1] - custom_n[1]).abs() < 1e-4);
            assert!((f.normals[k][2] - custom_n[2]).abs() < 1e-4);
            assert!((f.tangents[k][0] - custom_t[0]).abs() < 1e-4);
            assert!((f.tangents[k][1] - custom_t[1]).abs() < 1e-4);
            assert!((f.tangents[k][2] - custom_t[2]).abs() < 1e-4);
            assert!((f.tangents[k][3] - custom_t[3]).abs() < 1e-4);
        }
        assert_eq!(imported.materials.len(), 1);
        let occ = imported.materials[0]
            .occlusion_tex
            .as_ref()
            .expect("occlusion_tex preserved");
        assert_eq!(occ.mime, "image/png");
        assert_eq!(&*occ.data, occ_png.as_slice());
        assert!((imported.materials[0].occlusion_strength - 0.5).abs() < 1e-5);
        assert_eq!(warnings.message(), None);
    }

    #[test]
    fn glb_import_reads_morph_targets_and_weights() {
        let mut bin = Vec::<u8>::new();
        let pos_off = bin.len();
        for p in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for c in p {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let pos_len = bin.len() - pos_off;

        let delta_off = bin.len();
        for d in [[0.0f32, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.5, 0.0]] {
            for c in d {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let delta_len = bin.len() - delta_off;

        let wt_off = bin.len();
        for t in [0.0f32, 1.0] {
            bin.extend_from_slice(&t.to_le_bytes());
        }
        let wt_len = bin.len() - wt_off;

        let wv_off = bin.len();
        for w in [0.0f32, 0.75] {
            bin.extend_from_slice(&w.to_le_bytes());
        }
        let wv_len = bin.len() - wv_off;

        let json = format!(
            r#"{{
                "asset": {{"version": "2.0"}},
                "scene": 0,
                "scenes": [{{"nodes": [0]}}],
                "nodes": [{{"name": "face_mesh", "mesh": 0}}],
                "meshes": [{{
                    "name": "face_mesh",
                    "extras": {{"targetNames": ["smile"]}},
                    "primitives": [{{
                        "attributes": {{"POSITION": 0}},
                        "targets": [{{"POSITION": 1}}]
                    }}]
                }}],
                "animations": [{{
                    "name": "Talk",
                    "samplers": [{{"input": 2, "output": 3, "interpolation": "LINEAR"}}],
                    "channels": [{{"sampler": 0, "target": {{"node": 0, "path": "weights"}}}}]
                }}],
                "buffers": [{{"byteLength": {}}}],
                "bufferViews": [
                    {{"buffer": 0, "byteOffset": {pos_off}, "byteLength": {pos_len}}},
                    {{"buffer": 0, "byteOffset": {delta_off}, "byteLength": {delta_len}}},
                    {{"buffer": 0, "byteOffset": {wt_off}, "byteLength": {wt_len}}},
                    {{"buffer": 0, "byteOffset": {wv_off}, "byteLength": {wv_len}}}
                ],
                "accessors": [
                    {{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"}},
                    {{"bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC3"}},
                    {{"bufferView": 2, "componentType": 5126, "count": 2, "type": "SCALAR"}},
                    {{"bufferView": 3, "componentType": 5126, "count": 2, "type": "SCALAR"}}
                ]
            }}"#,
            bin.len()
        );
        let mut json_bytes = json.into_bytes();
        while !json_bytes.len().is_multiple_of(4) {
            json_bytes.push(b' ');
        }
        let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total_len);
        glb.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&(total_len as u32).to_le_bytes());
        glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
        glb.extend_from_slice(&json_bytes);
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x004E_4942u32.to_le_bytes());
        glb.extend_from_slice(&bin);

        let (_parts, skin) = read_glb_rigged(&glb, Some(true)).unwrap();
        assert_eq!(skin.morph_targets.len(), 1);
        let (part_name, targets) = &skin.morph_targets[0];
        assert_eq!(part_name, "face_mesh");
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].name, "smile");
        assert_eq!(targets[0].deltas.len(), 3);
        for d in &targets[0].deltas {
            assert!(d.iter().all(|c| c.is_finite()));
        }
        // Y-up (0, 1, 0) -> Z-up (0, 0, 1)
        assert!((targets[0].deltas[1][2] - 1.0).abs() < 1e-5);
        assert!((targets[0].deltas[2][2] - 0.5).abs() < 1e-5);

        assert_eq!(skin.anim_clips.len(), 1);
        let clip = &skin.anim_clips[0];
        assert_eq!(clip.weight_channels.len(), 1);
        let wch = &clip.weight_channels[0];
        assert_eq!(wch.node_name, "face_mesh");
        assert_eq!(wch.target_count, 1);
        assert_eq!(wch.times, vec![0.0, 1.0]);
        assert_eq!(wch.weights, vec![0.0, 0.75]);
    }
}
