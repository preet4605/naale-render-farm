//! Artist-selected *static* GLB high→low tangent-space normal bake.
//! Noncorresponding triangle soups, one independent atlas tile. No correspondence or grid
//! assumed. UV0 is glTF top-left; +Y follows the handed bitangent (not a fixed channel flip).
use super::Document;
use crate::math::Vec3 as V;
use serde_json::{json, Value};
mod atlas;
mod bvh;
mod occlusion;
pub use occlusion::OcclusionSettings;
pub type R<T> = Result<T, String>;
const HIGH_CAP: usize = 160_000;
const LOW_CAP: usize = 32_000;
const VERT_CAP: usize = 240_000;
const TANGENT_MATCH: f64 = 0.99996; // < 0.52 degrees between portable and raster basis
#[derive(Debug, Copy, Clone)]
pub struct Selection {
    pub mesh: usize,
    pub primitive: usize,
}
#[derive(Debug, Copy, Clone)]
pub struct BakeSettings {
    pub side: usize,
    pub envelope: f64,
    pub padding: usize,
}
pub struct BakeResult {
    pub glb: Vec<u8>,
    pub png: Vec<u8>,
    pub ao_png: Option<Vec<u8>>,
    pub report: Value,
}
type UV = [f64; 2];
#[derive(Default)]
pub(super) struct Mesh {
    p: Vec<V>,
    n: Vec<V>,
    uv: Vec<UV>,
    t: Vec<[f32; 4]>,
    tri: Vec<[u32; 3]>,
}
fn attr(p: &Value, k: &str) -> R<usize> {
    p["attributes"][k]
        .as_u64()
        .map(|n| n as usize)
        .ok_or_else(|| format!("selected primitive requires {k}"))
}
fn xyz(v: [f32; 3]) -> V {
    V::from_array(v.map(f64::from))
}
fn unit(v: V) -> R<V> {
    let d = v.len();
    if !(d.is_finite() && d > 1e-12) {
        return Err("degenerate tangent, normal, or surface".into());
    }
    Ok(v / d)
}
fn proj(t: V, n: V) -> R<V> {
    unit(t - n * n.dot(t))
}
fn axis(v: V, i: usize) -> f64 {
    [v.x, v.y, v.z][i]
}
fn det(a: UV, b: UV, c: UV) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
fn mix(v: [V; 3], w: [f64; 3]) -> V {
    v[0] * w[0] + v[1] * w[1] + v[2] * w[2]
}
fn rot(w: V, v: V) -> f64 {
    w.dot(v).clamp(-1., 1.).acos().to_degrees()
}
fn selected<'a>(d: &'a Document, s: Selection) -> R<&'a Value> {
    d.root
        .get("meshes")
        .and_then(|v| v.get(s.mesh))
        .and_then(|v| v.get("primitives"))
        .and_then(|v| v.get(s.primitive))
        .ok_or_else(|| format!("missing selected mesh {} primitive {}", s.mesh, s.primitive))
}
fn guard_static(d: &Document, s: Selection) -> R<()> {
    let nodes = d.root["nodes"].as_array().ok_or("no scene nodes")?;
    if d.root["animations"]
        .as_array()
        .is_some_and(|a| !a.is_empty())
    {
        return Err("bake needs static source documents; export / freeze the chosen meshes".into());
    }
    let mut parent = vec![None; nodes.len()];
    for (id, node) in nodes.iter().enumerate() {
        if let Some(children) = node["children"].as_array() {
            for child in children {
                let ix = child.as_u64().ok_or("invalid child")? as usize;
                let dst = parent.get_mut(ix).ok_or("invalid child")?;
                if dst.replace(id).is_some() {
                    return Err("multiply parented node unsupported".into());
                }
            }
        }
    }
    let selected: Vec<_> = nodes
        .iter()
        .enumerate()
        .filter(|(_, v)| v["mesh"].as_u64() == Some(s.mesh as u64))
        .collect();
    if selected.len() != 1 {
        return Err("mesh must have one unambiguous node instance".into());
    }
    let mut cursor = Some(selected[0].0);
    for _ in 0..=nodes.len() {
        let Some(i) = cursor else { return Ok(()) };
        let node = &nodes[i];
        if node.get("skin").is_some() || node.get("weights").is_some() {
            return Err("skinned or morphed node: freeze before baking".into());
        }
        for (key, identity) in [
            ("translation", &[0., 0., 0.][..]),
            ("scale", &[1., 1., 1.][..]),
            ("rotation", &[0., 0., 0., 1.][..]),
            (
                "matrix",
                &[
                    1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
                ][..],
            ),
        ] {
            if let Some(a) = node.get(key) {
                if !a.as_array().is_some_and(|v| {
                    v.len() == identity.len()
                        && v.iter().zip(identity).all(|(x, &y)| x.as_f64() == Some(y))
                }) {
                    return Err(format!(
                        "nonidentity {key}: apply transforms in both inputs first (shared metres)"
                    ));
                }
            }
        }
        cursor = parent[i]
    }
    Err("cyclic node hierarchy".into())
}
fn read_mesh(d: &Document, s: Selection, low: bool) -> R<Mesh> {
    let p = selected(d, s)?;
    guard_static(d, s)?;
    if p["mode"].as_u64().unwrap_or(4) != 4
        || p.get("targets").is_some()
        || p["attributes"].as_object().is_some_and(|o| {
            o.keys()
                .any(|k| k.starts_with("JOINTS_") || k.starts_with("WEIGHTS_"))
        })
    {
        return Err("only static TRIANGLES without skin or morph are supported".into());
    }
    let pos = attr(p, "POSITION")?;
    let count = d.accessor(pos)?.count;
    if count > VERT_CAP {
        return Err("selected primitive exceeds vertex budget".into());
    }
    let ix = p["indices"].as_u64().map(|x| x as usize);
    let corners = if let Some(a) = ix {
        d.accessor(a)?.count
    } else {
        count
    };
    if corners % 3 != 0 || corners == 0 || corners / 3 > if low { LOW_CAP } else { HIGH_CAP } {
        return Err("triangle count is invalid or exceeds bake budget".into());
    }
    let indices = if let Some(a) = ix {
        d.read_indices(a)?
    } else {
        (0..count as u32).collect()
    };
    let mut m = Mesh {
        p: d.read_f32::<3>(pos)?.into_iter().map(xyz).collect(),
        n: d.read_f32::<3>(attr(p, "NORMAL")?)?
            .into_iter()
            .map(xyz)
            .map(unit)
            .collect::<R<_>>()?,
        tri: indices
            .chunks_exact(3)
            .map(|t| [t[0], t[1], t[2]])
            .collect(),
        ..Default::default()
    };
    if !low
        && p["material"].as_u64().is_some_and(|i| {
            d.root["materials"][i as usize]
                .get("normalTexture")
                .is_some()
        })
    {
        return Err(
            "source has an authored normal map; geometry-only projection would omit it".into(),
        );
    }
    if low {
        let id = attr(p, "TEXCOORD_0")?;
        let a = d.accessor(id)?;
        if a.shape.lanes() != 2 {
            return Err("need VEC2 TEXCOORD_0".into());
        }
        m.uv = (0..a.count)
            .map(|i| {
                std::array::from_fn(|j| {
                    let x = a.raw(i, j);
                    if a.normalized {
                        a.component.normalized(x)
                    } else {
                        x
                    }
                })
            })
            .collect();
        if m.uv
            .iter()
            .flatten()
            .any(|x| !x.is_finite() || !(0.0..=1.0).contains(x))
        {
            return Err("UV0 outside a single [0,1] atlas tile".into());
        }
        if let Some(t) = p["attributes"]["TANGENT"].as_u64() {
            m.t = d.read_f32::<4>(t as usize)?
        }
        if let Some(mat) = p["material"].as_u64() {
            if d.root["materials"][mat as usize]
                .get("normalTexture")
                .is_some()
            {
                return Err(
                    "target already has a normalTexture; refusing to replace authored detail"
                        .into(),
                );
            }
        }
    }
    for (i, tri) in m.tri.iter().enumerate() {
        let [a, b, c] = tri.map(|i| m.p[i as usize]);
        let g = (b - a).cross(c - a);
        if !g.is_finite() || g.len() <= (b - a).len() * (c - a).len() * 1e-10 || g.len() < 1e-16 {
            return Err(format!("degenerate 3D triangle {i}"));
        }
        if tri
            .iter()
            .any(|&ix| g.dot(m.n[ix as usize]) <= g.len() * 1e-5)
        {
            return Err(format!("back-facing/grazing vertex normal on triangle {i}"));
        }
    }
    Ok(m)
}
/// A reversible operation on owned document values, never on input files. Original low
/// graph, materials, vertices, UVs and index payloads stay unchanged except for the selected
/// primitive's new material reference and its tangent stream reference if it had none.
pub fn bake_normal(
    high: &Document,
    low: Document,
    src: Selection,
    dst: Selection,
    opt: BakeSettings,
) -> R<BakeResult> {
    bake_surface(high, low, src, dst, opt, None, None)
}
/// Add finite-radius AO to the normal projection. No AO flags yields the R9 byte stream.
pub fn bake_surface(
    high: &Document,
    mut low: Document,
    src: Selection,
    dst: Selection,
    opt: BakeSettings,
    ao: Option<OcclusionSettings>,
    blocker: Option<Selection>,
) -> R<BakeResult> {
    if !(16..=1024).contains(&opt.side)
        || !(1..=12).contains(&opt.padding)
        || !opt.envelope.is_finite()
        || opt.envelope <= 1e-7
        || opt.envelope > 100.
    {
        return Err("need atlas side 16..1024, padding 1..12 and finite ray half-envelope (1e-7,100] metres".into());
    }
    if let Some(b) = blocker {
        if ao.is_none() {
            return Err("explicit AO blocker requires AO".into());
        }
        if b.mesh == src.mesh && b.primitive == src.primitive {
            return Err("AO donor already occludes itself; choose a different blocker".into());
        }
    }
    if let Some(a) = ao {
        a.validate(opt.side)?;
        for (d, s, source) in [(high, src, true), (&low, dst, false)]
            .into_iter()
            .chain(blocker.map(|b| (high, b, true)))
        {
            if let Some(i) = selected(d, s)?["material"].as_u64() {
                let m = &d.root["materials"][i as usize];
                if source
                    && (m["alphaMode"].as_str().unwrap_or("OPAQUE") != "OPAQUE"
                        || m["extensions"].get("KHR_materials_transmission").is_some()
                        || m["extensions"].get("KHR_materials_volume").is_some()
                        || m["extensions"]
                            .get("KHR_materials_diffuse_transmission")
                            .is_some())
                {
                    return Err("AO donor must be opaque non-transmissive geometry; freeze or split materials first".into());
                }
                if !source && m["extensions"].get("KHR_materials_unlit").is_some() {
                    return Err("unlit target has no ambient material response; use a PBR receiver".into());
                }
                if !source && m.get("occlusionTexture").is_some() {
                    return Err("refusing to replace existing target occlusionTexture".into());
                }
            }
        }
    }
    let h = read_mesh(high, src, false)?;
    let other = blocker.map(|b| read_mesh(high, b, false)).transpose()?;
    if other
        .as_ref()
        .is_some_and(|b| b.tri.len() + h.tri.len() > HIGH_CAP)
    {
        return Err("combined AO donor and blocker exceed triangle budget".into());
    }
    let mut l = read_mesh(&low, dst, true)?;
    let lacked_tangents = l.t.is_empty();
    let (rgba, occ, mut report) = atlas::project_all(&h, other.as_ref(), &mut l, opt, ao)?;
    let ao_png = occ
        .map(|v| sculta_tex::png_encode::encode_png_rgba8(opt.side, opt.side, &v))
        .transpose()?;
    let png = sculta_tex::png_encode::encode_png_rgba8(opt.side, opt.side, &rgba)?;
    let prim = selected(&low, dst)?;
    let mut material = prim["material"]
        .as_u64()
        .and_then(|i| low.root["materials"].get(i as usize).cloned())
        .unwrap_or(json!({}));
    if lacked_tangents {
        let accessor = low.append_f32(&l.t, false)?;
        low.root["meshes"][dst.mesh]["primitives"][dst.primitive]["attributes"]["TANGENT"] =
            json!(accessor);
    }
    fn push(root: &mut Value, key: &str, value: Value) -> R<usize> {
        let o = root.as_object_mut().ok_or("invalid graph")?;
        let a = o
            .entry(key)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or("invalid graph table")?;
        if a.len() >= super::document::MAX_OBJECTS {
            return Err(format!("{key} slot limit"));
        }
        let id = a.len();
        a.push(value);
        Ok(id)
    }
    fn append_image(low: &mut Document, png: &[u8]) -> R<usize> {
        let view = push(
            &mut low.root,
            "bufferViews",
            json!({"buffer":0,"byteLength":png.len()}),
        )?;
        if view != low.views.len() {
            return Err("buffer-view count mismatch".into());
        }
        let length = low.root["buffers"][0]["byteLength"]
            .as_u64()
            .ok_or("invalid buffer length")? as usize;
        low.root["buffers"][0]["byteLength"] =
            json!(super::document::arena_add(length, png.len())?);
        low.views.push(png.to_vec());
        let img = push(
            &mut low.root,
            "images",
            json!({"bufferView":view,"mimeType":"image/png"}),
        )?;
        let samp = push(
            &mut low.root,
            "samplers",
            json!({"magFilter":9729,"minFilter":9729,"wrapS":33071,"wrapT":33071}),
        )?;
        let tex = push(
            &mut low.root,
            "textures",
            json!({"sampler":samp,"source":img}),
        )?;
        Ok(tex)
    }
    let tex = append_image(&mut low, &png)?;
    if let Some(ref bytes) = ao_png {
        let occ = append_image(&mut low, bytes)?;
        material["occlusionTexture"] = json!({"index":occ,"strength":1,"texCoord":0});
    }
    material["normalTexture"] = json!({"index":tex,"scale":1,"texCoord":0});
    let mat = push(&mut low.root, "materials", material)?;
    low.root["meshes"][dst.mesh]["primitives"][dst.primitive]["material"] = json!(mat);
    let glb = low.export()?;
    report["target_new_material"] = json!(mat);
    if let Some(b) = blocker {
        report["occlusion"]["extra_blocker"] = json!([b.mesh, b.primitive]);
        report["occlusion"]["blocker_triangles"] = json!(other.as_ref().unwrap().tri.len());
    }
    report["added_tangents"] = json!(lacked_tangents);
    report["high_selection"] = json!([src.mesh, src.primitive]);
    report["low_selection"] = json!([dst.mesh, dst.primitive]);
    Ok(BakeResult {
        glb,
        png,
        ao_png,
        report,
    })
}

#[cfg(test)]
mod tests;
mod relief; pub use relief::{bake_relief,apply_relief,ReliefOutput};

mod transfer;
pub use transfer::{transfer_normals, BrushMask, NormalTransfer, TransferSettings};
