//! Revision-agnostic copy-on-write transactions. The CLI binds plans to a sealed revision.
use super::{document::Document, panel};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NodeId(pub usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PrimitiveId(pub usize);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Edit {
    RecessPanel {
        node: NodeId,
        primitive: PrimitiveId,
        triangles: [usize; 2],
        inset_ratio: f64,
        depth_m: f64,
    },
    TintPrimitive {
        node: NodeId,
        primitive: PrimitiveId,
        linear_rgb: [f64; 3],
        roughness: Option<f64>,
    },
}

impl Edit {
    fn target(&self) -> (NodeId, PrimitiveId) {
        match self {
            Self::RecessPanel {
                node, primitive, ..
            }
            | Self::TintPrimitive {
                node, primitive, ..
            } => (*node, *primitive),
        }
    }
}

fn id(j: &Value, message: &str) -> Result<usize, String> {
    j.as_u64()
        .and_then(|x| usize::try_from(x).ok())
        .ok_or_else(|| message.into())
}

fn primitive_mode(p: &Value) -> Result<usize, String> {
    // Missing mode defaults to TRIANGLES; an explicit non-integer is not missing.
    p.get("mode")
        .map(|v| id(v, "explicit primitive mode is not a supported integer"))
        .unwrap_or(Ok(4))
}

fn table<'a>(root: &'a Value, key: &str) -> Result<&'a [Value], String> {
    root.get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| format!("editable graph missing {key} table"))
}

fn append(root: &mut Value, key: &str, value: Value) -> Result<usize, String> {
    if root.get(key).is_none() {
        root[key] = json!([]);
    }
    let dst = root[key]
        .as_array_mut()
        .ok_or_else(|| format!("{key} is not an editable table"))?;
    let n = dst.len();
    dst.push(value);
    Ok(n)
}

struct Target {
    node: NodeId,
    primitive: PrimitiveId,
    old_mesh_id: usize,
    old_primitive: Value,
    mesh_copy: Value,
    original_users: Vec<usize>,
}

fn target(doc: &Document, node: NodeId, primitive: PrimitiveId) -> Result<Target, String> {
    let n = table(&doc.root, "nodes")?
        .get(node.0)
        .ok_or_else(|| format!("nodes[{}] not found", node.0))?;
    if n.get("skin").is_some() || n.get("weights").is_some() {
        return Err(
            "v1 edits require an unskinned static prop node; existing rig streams stay protected"
                .into(),
        );
    }
    let mi = id(&n["mesh"], "target node has no mesh")?;
    let m = table(&doc.root, "meshes")?
        .get(mi)
        .ok_or("target mesh missing")?;
    if m.get("weights").is_some() {
        return Err("v1 target mesh cannot carry morph weights".into());
    }
    let p = table(m, "primitives")?
        .get(primitive.0)
        .ok_or("target primitive missing")?;
    if p.get("targets").is_some() || primitive_mode(p)? != 4 {
        return Err(
            "v1 edits require an ordinary TRIANGLES primitive without morph targets".into(),
        );
    }
    if let Some(index) = p.get("material") {
        let material = table(&doc.root, "materials")?
            .get(id(index, "malformed target material ID")?)
            .ok_or("target material missing")?;
        if material
            .get("alphaMode")
            .and_then(Value::as_str)
            .is_some_and(|s| s != "OPAQUE")
        {
            return Err("v1 target primitive material must be opaque".into());
        }
    }
    let original_users = table(&doc.root, "nodes")?
        .iter()
        .enumerate()
        .filter_map(|(i, v)| {
            (v.get("mesh").and_then(Value::as_u64) == Some(mi as u64)).then_some(i)
        })
        .collect();
    Ok(Target {
        node,
        primitive,
        old_mesh_id: mi,
        old_primitive: p.clone(),
        mesh_copy: m.clone(),
        original_users,
    })
}

fn logical_root_control(
    before: &Document,
    after: &Document,
    selected: NodeId,
) -> Result<(), String> {
    // Accidental rewrites are never accepted. Lower-level graph packing may assign
    // fresh offsets; logical original streams, nodes and metadata are immutable here.
    if !after.views.starts_with(&before.views) {
        return Err("transaction attempted to edit a protected imported view".into());
    }
    let a = before
        .root
        .as_object()
        .ok_or("original graph is not an object")?;
    let b = after
        .root
        .as_object()
        .ok_or("candidate graph is not an object")?;
    for key in a.keys().chain(b.keys()) {
        let old = a.get(key);
        let new = b.get(key);
        match key.as_str() {
            "accessors" | "bufferViews" | "materials" | "meshes" => {
                let prefix = old
                    .and_then(Value::as_array)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                if !new
                    .and_then(Value::as_array)
                    .is_some_and(|slots| slots.starts_with(prefix))
                {
                    return Err(format!("transaction rewrote protected {key} records"));
                }
            }
            "nodes" => {
                let before = old
                    .and_then(Value::as_array)
                    .ok_or("original nodes missing")?;
                let after = new
                    .and_then(Value::as_array)
                    .ok_or("candidate nodes missing")?;
                if before.len() != after.len() {
                    return Err("transaction changed node count".into());
                }
                for (index, (x, y)) in before.iter().zip(after).enumerate() {
                    let mut proposed = y.clone();
                    if index == selected.0 {
                        proposed["mesh"] = x["mesh"].clone();
                    }
                    if &proposed != x {
                        return Err(format!("transaction rewrote protected node {index}"));
                    }
                }
            }
            "buffers" => {
                // This core profile requires a single embedded buffer; only its
                // packed length may be changed by adding model-owned lanes.
                if old != new {
                    let mut normalized = new.cloned().ok_or("candidate buffers missing")?;
                    let n = normalized
                        .as_array_mut()
                        .filter(|v| v.len() == 1)
                        .ok_or("unexpected buffer change")?;
                    let len = old
                        .and_then(Value::as_array)
                        .and_then(|v| v.first())
                        .and_then(|o| o.get("byteLength"))
                        .cloned()
                        .ok_or("old buffer length missing")?;
                    n[0]["byteLength"] = len;
                    if Some(&normalized) != old {
                        return Err("transaction rewrote protected buffer metadata".into());
                    }
                }
            }
            _ if old != new => {
                return Err(format!("transaction rewrote protected graph table {key}"))
            }
            _ => {}
        }
    }
    Ok(())
}

fn panel_edit(
    doc: &mut Document,
    target: &mut Target,
    triangles: [usize; 2],
    inset_ratio: f64,
    depth_m: f64,
) -> Result<Value, String> {
    let a = target
        .old_primitive
        .get("attributes")
        .and_then(Value::as_object)
        .ok_or("panel primitive has no attributes")?;
    if a.len() != 3
        || ["POSITION", "NORMAL", "TEXCOORD_0"]
            .iter()
            .any(|k| !a.contains_key(*k))
    {
        return Err("static panel retake supports exactly FLOAT POSITION, NORMAL and TEXCOORD_0; refuse loss of any other lane".into());
    }
    let positions = doc.read_f32::<3>(id(&a["POSITION"], "invalid POSITION ID")?)?;
    let normals = doc.read_f32::<3>(id(&a["NORMAL"], "invalid NORMAL ID")?)?;
    let uvs = doc.read_f32::<2>(id(&a["TEXCOORD_0"], "invalid TEXCOORD_0 ID")?)?;
    let ordered = doc.read_indices(id(
        &target.old_primitive["indices"],
        "panel retake requires an indexed primitive",
    )?)?;
    let p = panel::recess(
        &positions,
        &normals,
        &uvs,
        &ordered,
        triangles,
        inset_ratio,
        depth_m,
    )?;
    let new_pos = doc.append_f32(&p.positions, true)?;
    let new_nrm = doc.append_f32(&p.normals, false)?;
    let new_uv = doc.append_f32(&p.uvs, false)?;
    let shell = doc.append_indices(&p.shell_indices)?;
    let cap = doc.append_indices(&p.cap_indices)?;
    let attrs = json!({"POSITION":new_pos,"NORMAL":new_nrm,"TEXCOORD_0":new_uv});
    let mut shell_prim = target.old_primitive.clone();
    shell_prim["attributes"] = attrs.clone();
    shell_prim["indices"] = json!(shell);
    let mut cap_prim = json!({"mode":4,"indices":cap,"attributes":attrs});
    if let Some(mat) = target.old_primitive.get("material") {
        cap_prim["material"] = mat.clone();
    }
    let prims = target.mesh_copy["primitives"]
        .as_array_mut()
        .ok_or("target primitive table missing")?;
    prims[target.primitive.0] = shell_prim;
    let cap_primitive = prims.len();
    prims.push(cap_prim);
    Ok(
        json!({"kind":"recess_panel","cap_primitive":cap_primitive,"panel":p.evidence,
        "local_space_unit":"glTF meter","requested_depth_m":depth_m,"inset_ratio":inset_ratio,
        "removed_source_triangles":triangles,
        "preserved_original_ordered_triangles":(ordered.len()/3)-2,
        "old_vertex_records_preserved":positions.len(),
        "appended_vertex_records":p.positions.len()-positions.len(),
        "created_shell_index_accessor":shell,"created_cap_index_accessor":cap,
        "created_vertex_accessors":[new_pos,new_nrm,new_uv]}),
    )
}

fn material_edit(
    doc: &mut Document,
    target: &mut Target,
    color: [f64; 3],
    roughness: Option<f64>,
) -> Result<Value, String> {
    if !color
        .iter()
        .all(|x| x.is_finite() && (0.0..=1.0).contains(x))
        || roughness.is_some_and(|x| !x.is_finite() || !(0.0..=1.0).contains(&x))
    {
        return Err(
            "pbr base-color RGB and roughness must be finite linear values in [0,1]".into(),
        );
    }
    let original = target
        .old_primitive
        .get("material")
        .map(|v| id(v, "invalid material ID"))
        .transpose()?;
    let mut mat = match original {
        Some(i) => table(&doc.root, "materials")?
            .get(i)
            .cloned()
            .ok_or("original material missing")?,
        None => json!({}),
    };
    if mat.get("pbrMetallicRoughness").is_none() {
        mat["pbrMetallicRoughness"] = json!({});
    }
    let pbr = mat["pbrMetallicRoughness"]
        .as_object_mut()
        .ok_or("invalid core PBR factors")?;
    let old_c = pbr
        .get("baseColorFactor")
        .cloned()
        .unwrap_or_else(|| json!([1.0, 1.0, 1.0, 1.0]));
    let old_r = pbr
        .get("roughnessFactor")
        .and_then(Value::as_f64)
        .unwrap_or(1.0);
    let alpha = old_c
        .get(3)
        .and_then(Value::as_f64)
        .ok_or("invalid baseColorFactor alpha")?;
    let new_c = json!([color[0], color[1], color[2], alpha]);
    let same_rgb = old_c.as_array().is_some_and(|a| {
        a.iter()
            .take(3)
            .zip(color)
            .all(|(x, y)| x.as_f64() == Some(y))
    });
    if same_rgb && roughness.is_none_or(|x| x == old_r) {
        return Err("PBR retake would change no material factor".into());
    }
    pbr.insert("baseColorFactor".into(), new_c.clone());
    if let Some(x) = roughness {
        pbr.insert("roughnessFactor".into(), json!(x));
    }
    let new_mat = append(&mut doc.root, "materials", mat)?;
    let dest = target.mesh_copy["primitives"]
        .as_array_mut()
        .ok_or("target primitive list missing")?;
    dest[target.primitive.0]["material"] = json!(new_mat);
    Ok(
        json!({"kind":"tint_primitive","old_material":original,"new_material":new_mat,
        "old_base_color":old_c,"new_base_color":new_c,"old_roughness":old_r,
        "new_roughness":roughness.unwrap_or(old_r),"atlas_bytes_unchanged":true,"geometry_untouched":true}),
    )
}

impl Document {
    /// Read oriented triangle ordinals and coordinates before forming a plan.
    /// Page size is intentionally bounded; node/primitive IDs never rely on labels.
    pub fn inspect_triangles(
        &self,
        node: NodeId,
        primitive: PrimitiveId,
        first: usize,
        count: usize,
    ) -> Result<Value, String> {
        if !(1..=128).contains(&count) {
            return Err("triangle probe page must request 1..=128 triangles".into());
        }
        let n = table(&self.root, "nodes")?
            .get(node.0)
            .ok_or("triangle probe node missing")?;
        let mesh_id = id(&n["mesh"], "triangle probe needs a mesh node")?;
        let m = table(&self.root, "meshes")?
            .get(mesh_id)
            .ok_or("triangle probe mesh missing")?;
        let p = table(m, "primitives")?
            .get(primitive.0)
            .ok_or("triangle probe primitive missing")?;
        if primitive_mode(p)? != 4 {
            return Err("triangle probe requires TRIANGLES mode".into());
        }
        let pos = self.read_f32::<3>(id(
            &p["attributes"]["POSITION"],
            "invalid POSITION reference",
        )?)?;
        let index = p
            .get("indices")
            .map(|j| id(j, "invalid index accessor reference"))
            .transpose()?;
        let explicit = if let Some(i) = index {
            Some(self.read_indices(i)?)
        } else {
            None
        };
        let num = explicit.as_ref().map(Vec::len).unwrap_or(pos.len()) / 3;
        if first >= num {
            return Err(format!("triangle start {first} is outside 0..{num}"));
        }
        let end = first.saturating_add(count).min(num);
        let mut out = Vec::with_capacity(end - first);
        for i in first..end {
            let f = [3 * i, 3 * i + 1, 3 * i + 2]
                .map(|i| explicit.as_ref().map(|v| v[i] as usize).unwrap_or(i));
            let address = |v: usize| {
                pos.get(v)
                    .copied()
                    .ok_or("triangle probe index outside POSITION")
            };
            out.push(json!({"ordinal":i,"corner_ids":f,"position_m":[address(f[0])?,address(f[1])?,address(f[2])?]}));
        }
        Ok(
            json!({"node":node,"mesh":mesh_id,"primitive":primitive,"mode":"TRIANGLES","triangle_count":num,
            "local_space_unit":"glTF meter","material":p.get("material"),"page":out,
            "next_triangle":(end<num).then_some(end)}),
        )
    }

    /// Computes an allowed local candidate without mutation. Both import and edit
    /// domains remain checked; stale checkpoint guards are applied by CLI.
    pub fn edited(&self, edit: &Edit) -> Result<(Self, Value), String> {
        self.validate()?;
        let mut changed = self.clone();
        let (node, primitive) = edit.target();
        let mut t = target(self, node, primitive)?;
        let stage = match edit {
            Edit::RecessPanel {
                triangles,
                inset_ratio,
                depth_m,
                ..
            } => panel_edit(&mut changed, &mut t, *triangles, *inset_ratio, *depth_m)?,
            Edit::TintPrimitive {
                linear_rgb,
                roughness,
                ..
            } => material_edit(&mut changed, &mut t, *linear_rgb, *roughness)?,
        };
        let new_mesh = append(&mut changed.root, "meshes", t.mesh_copy)?;
        changed.root["nodes"][t.node.0]["mesh"] = json!(new_mesh);
        logical_root_control(self, &changed, node)?;
        changed.validate()?;
        Ok((
            changed,
            json!({"node":node,"primitive":primitive,"old_mesh":t.old_mesh_id,
            "new_mesh":new_mesh,"original_mesh_node_users":t.original_users,
            "protected_old_view_count":self.views.len(),"protected_graph_prefixes_exact":true,
            "mutation":stage}),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_nontriangles_or_fractional_spelling_never_defaults() {
        assert_eq!(primitive_mode(&json!({})).expect("default mode"), 4);
        assert_eq!(
            primitive_mode(&json!({"mode":5})).expect("explicit strip"),
            5
        );
        assert!(primitive_mode(&json!({"mode":5.0})).is_err());
        assert!(primitive_mode(&json!({"mode":null})).is_err());
    }
}
