//! Signed vertex-domain relief transfer. Unlike a normal/height texture, apply_relief
//! produces ordinary portable positions, normals, UVs and triangles. No renderer extension.
use super::{bvh::Tree, read_mesh, selected, unit, Document, Mesh, Selection, R, V};
use serde_json::{json, Value};
mod topology;
const MAGIC: &[u8; 8] = b"SCREL11\0";
const HEADER: usize = 36;
pub struct ReliefOutput {
    pub glb: Vec<u8>,
    pub report: Value,
}
fn put32(out: &mut Vec<u8>, v: usize) {
    out.extend_from_slice(&(v as u32).to_le_bytes());
}
fn u32at(b: &[u8], p: usize) -> R<usize> {
    Ok(u32::from_le_bytes(
        b.get(p..p + 4)
            .ok_or("truncated relief field")?
            .try_into()
            .unwrap(),
    ) as usize)
}
fn checklow(d: &Document, s: Selection) -> R<Mesh> {
    let p = selected(d, s)?;
    let attrs = p["attributes"]
        .as_object()
        .ok_or("primitive needs attributes")?;
    if attrs
        .keys()
        .any(|k| !matches!(k.as_str(), "POSITION" | "NORMAL" | "TEXCOORD_0" | "TANGENT"))
        || p.get("extensions").is_some()
    {
        return Err("receiver contains attributes or extensions that cannot be resampled; refusing to drop them".into());
    }
    if let Some(i) = p["material"].as_u64() {
        if d.root["materials"][i as usize]
            .get("occlusionTexture")
            .is_some()
        {
            return Err(
                "receiver already has baked occlusion; displace the unbaked base first".into(),
            );
        }
    }
    let l = read_mesh(d, s, true)?;
    topology::check(&l, true)?;
    Ok(l)
}
fn binding(l: &Mesh) -> Vec<u8> {
    // Compare the entire ordered base, not counts or a collision-prone fingerprint. Exact
    // f64 UV values retain all legal normalized integer inputs; material edits are allowed.
    let mut o = Vec::new();
    put32(&mut o, l.p.len());
    put32(&mut o, l.tri.len());
    for ((p, n), uv) in l.p.iter().zip(&l.n).zip(&l.uv) {
        for val in p.to_array().into_iter().chain(n.to_array()).chain(*uv) {
            o.extend_from_slice(&val.to_le_bytes())
        }
    }
    for f in &l.tri {
        for i in f {
            o.extend_from_slice(&i.to_le_bytes())
        }
    }
    o
}
fn envelope(v: f64) -> R<()> {
    if !(v.is_finite() && v > 1e-7 && v <= 100.) {
        return Err("ray half-envelope must be finite and in (1e-7,100] metres".into());
    }
    Ok(())
}
pub fn bake_relief(
    h: &Document,
    lo: &Document,
    src: Selection,
    dst: Selection,
    levels: usize,
    half: f64,
) -> R<(Vec<u8>, Value)> {
    envelope(half)?;
    let mut l = checklow(lo, dst)?;
    let h = read_mesh(h, src, false)?;
    topology::check(&h, false)?;
    let bind = binding(&l);
    topology::subdivide(&mut l, levels)?;
    let topo = topology::check(&l, true)?;
    let tree = Tree::new(&h);
    let mut work = 0;
    let mut data = Vec::with_capacity(HEADER + bind.len() + topo.reps.len() * 4);
    data.extend_from_slice(MAGIC);
    for v in [dst.mesh, dst.primitive, levels, bind.len(), topo.reps.len()] {
        put32(&mut data, v)
    }
    data.extend_from_slice(&half.to_le_bytes());
    data.extend_from_slice(&bind);
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    let (mut pos, mut neg) = (0usize, 0usize);
    for (k, &i) in topo.reps.iter().enumerate() {
        let (_, t, _) = tree
            .sample(l.p[i], l.n[i], half, &mut work)
            .map_err(|e| format!("relief sample {k}: {e}"))?;
        let t = t.clamp(-half, half) as f32;
        min = min.min(t as f64);
        max = max.max(t as f64);
        pos += usize::from(t > 0.);
        neg += usize::from(t < 0.);
        data.extend_from_slice(&t.to_le_bytes());
    }
    Ok((
        data,
        json!({"domain":"refined geometric vertices, not a UV image","direction":"signed metres along normalized interpolated target NORMAL","donor_triangles":h.tri.len(),"high_selection":[src.mesh,src.primitive],"signed_min_m":min,"signed_max_m":max,"positive_samples":pos,"negative_samples":neg,"projection_queries":topo.reps.len(),"visited_bvh_nodes":work,"field_format":"SCREL11 LE"}),
    ))
}
pub fn apply_relief(mut lo: Document, data: &[u8], strength: f64, pin: bool) -> R<ReliefOutput> {
    if !strength.is_finite() || !(0.0..=1.).contains(&strength) {
        return Err("strength must be finite in [0,1]".into());
    }
    if data.len() < HEADER || data.get(..8) != Some(MAGIC) {
        return Err("invalid relief field magic or header".into());
    }
    let dst = Selection {
        mesh: u32at(data, 8)?,
        primitive: u32at(data, 12)?,
    };
    let lv = u32at(data, 16)?;
    let bl = u32at(data, 20)?;
    let count = u32at(data, 24)?;
    let half = f64::from_le_bytes(data[28..36].try_into().unwrap());
    envelope(half)?;
    let mut l = checklow(&lo, dst)?;
    let bind = binding(&l);
    let end = HEADER + bind.len();
    if bl != bind.len()
        || data.get(HEADER..end) != Some(&bind)
        || count > 160000
        || data.len() != end + count * 4
    {
        return Err("field does not match exact receiver binding or has invalid length".into());
    }
    let original = l.tri.len();
    let has_t = !l.t.is_empty();
    topology::subdivide(&mut l, lv)?;
    let top = topology::check(&l, true)?;
    if top.reps.len() != count {
        return Err("relief sample count does not match the refined shape".into());
    }
    let mut dep = Vec::with_capacity(count);
    let mut pinned = 0usize;
    let mut max: f64 = 0.;
    for (k, s) in data[end..].chunks_exact(4).enumerate() {
        let h = f32::from_le_bytes(s.try_into().unwrap()) as f64;
        if !h.is_finite() || h.abs() > f64::from(half as f32) {
            return Err("nonfinite or out-of-envelope height in relief field".into());
        }
        let a = if pin && top.edge[k] {
            pinned += 1;
            0.
        } else {
            h * strength
        };
        dep.push(a);
        max = max.max(a.abs());
    }
    let pts = top
        .ids
        .iter()
        .map(|&id| {
            let i = top.reps[id];
            let p = l.p[i] + l.n[i] * dep[id];
            V::from_array(p.to_f32_array().map(f64::from))
        })
        .collect::<Vec<_>>();
    // Measure the actual portable binary32 positions, not a double before quantization.
    let mut moved = 0usize;
    let mut actual_max = 0f64;
    for &i in &top.reps {
        let base = V::from_array(l.p[i].to_f32_array().map(f64::from));
        let dist = (pts[i] - base).len();
        moved += usize::from(dist > 0.);
        actual_max = actual_max.max(dist);
    }
    let noop = lv == 0 && moved == 0;
    if !noop {
        let normals = topology::normals(&l, &pts, &top)?;
        let out_uv = l.uv.iter().map(|v| v.map(|x| x as f32)).collect::<Vec<_>>();
        let pa = lo.append_f32(
            &pts.iter().map(|p| p.to_f32_array()).collect::<Vec<_>>(),
            true,
        )?;
        let na = lo.append_f32(
            &normals.iter().map(|p| p.to_f32_array()).collect::<Vec<_>>(),
            false,
        )?;
        let ua = lo.append_f32(&out_uv, false)?;
        let ia = lo.append_indices(&l.tri.iter().flatten().copied().collect::<Vec<_>>())?;
        let mut attrs = json!({"POSITION":pa,"NORMAL":na,"TEXCOORD_0":ua});
        if has_t {
            attrs["TANGENT"] =
                json!(lo.append_f32(&topology::authored_tangents(&l, &pts, &normals)?, false)?);
        }
        let prim = &mut lo.root["meshes"][dst.mesh]["primitives"][dst.primitive];
        prim["attributes"] = attrs;
        prim["indices"] = json!(ia);
    }
    let glb = lo.export()?;
    let report = json!({"receiver":[dst.mesh,dst.primitive],"units":"metres","levels":lv,"strength":strength,"boundary":if pin{"pin"}else{"free"},"input_triangles":original,"output_triangles":l.tri.len(),"output_vertex_records":pts.len(),"physical_vertices":count,"duplicate_seam_records":pts.len()-count,"pinned_boundary_vertices":pinned,"moved_physical_vertices":moved,"max_requested_m":max,"max_applied_m":actual_max,"other_primitives":"untouched","tangent_stream_rebuilt":has_t&&!noop,"level_zero_attribute_streams_unchanged":noop});
    Ok(ReliefOutput { glb, report })
}
