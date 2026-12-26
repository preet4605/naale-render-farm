//! Editable *vertex/corner normal* transfer. Never bakes to an image, samples UVs,
//! moves positions or replaces an artist's material with a generated surrogate.
use super::{
    attr, bvh::Tree, read_mesh, rot, selected, unit, xyz, Document, Selection, LOW_CAP, R, V,
};
use serde_json::{json, Value};
#[derive(Clone, Copy, Debug)]
pub struct BrushMask {
    pub center: [f64; 3],
    pub radius: f64,
}
#[derive(Clone, Copy, Debug)]
pub struct TransferSettings {
    pub max_distance: f64,
    pub max_turn: f64,
    pub strength: f64,
    pub brush: Option<BrushMask>,
}
pub struct NormalTransfer {
    pub glb: Vec<u8>,
    pub report: Value,
}
impl TransferSettings {
    fn validate(self) -> R<()> {
        if !(self.max_distance.is_finite() && self.max_distance > 0. && self.max_distance <= 100.) {
            return Err("max-distance must be finite in (0,100] metres".into());
        }
        if !(self.max_turn.is_finite() && self.max_turn > 0. && self.max_turn <= 90.) {
            return Err("max-turn must be finite in (0,90] degrees".into());
        }
        if !(0. ..=1.).contains(&self.strength) {
            return Err("strength must be finite in [0,1]".into());
        }
        if self.brush.is_some_and(|m| {
            !V::from_array(m.center).is_finite()
                || !m.radius.is_finite()
                || m.radius <= 0.
                || m.radius > 1e5
        }) {
            return Err("brush needs a finite center and radius in (0,100000] metres".into());
        }
        Ok(())
    }
}
fn weight(m: Option<BrushMask>, p: V) -> f64 {
    let Some(m) = m else { return 1. };
    let x = (1. - (p - V::from_array(m.center)).len() / m.radius).clamp(0., 1.);
    x * x * (3. - 2. * x)
}
fn transport(t: [f32; 4], a: V, b: V) -> R<[f32; 4]> {
    let v = V::new(t[0] as f64, t[1] as f64, t[2] as f64);
    if a.dot(v).abs() > 0.001 || (v.len() - 1.).abs() > 0.001 || t[3].abs() != 1. {
        return Err("existing tangent is not a unit tangent orthogonal to the target NORMAL".into());
    }
    // Rodrigues' shortest rotation using two source/destination unit vectors.
    // The angular acceptance gate excludes the antiparallel singularity.
    let c = a.cross(b);
    let turned = v + c.cross(v) + c.cross(c.cross(v)) / (1. + a.dot(b));
    let tt = unit(turned - b * b.dot(turned))?.to_f32_array();
    Ok([tt[0], tt[1], tt[2], t[3]])
}
pub fn transfer_normals(
    src_doc: &Document,
    mut target: Document,
    src: Selection,
    dst: Selection,
    o: TransferSettings,
) -> R<NormalTransfer> {
    o.validate()?;
    // 'false' requests only geometric positions/normals. Existing color, AO, UV, etc.
    // stay opaque and unchanged; no single-tile UV constraint for a vertex operation.
    let proxy = read_mesh(src_doc, src, false)?;
    let m = read_mesh(&target, dst, false)?;
    if m.tri.len() > LOW_CAP {
        return Err("receiver exceeds 32000 triangles".into());
    }
    let prim = selected(&target, dst)?;
    let mut normals = target.read_f32::<3>(attr(prim, "NORMAL")?)?;
    let mut tangents = prim["attributes"]["TANGENT"]
        .as_u64()
        .map(|i| target.read_f32::<4>(i as usize))
        .transpose()?;
    let mut used = vec![false; m.p.len()];
    for t in &m.tri {
        for &i in t {
            used[i as usize] = true
        }
    }
    let tree = Tree::new(&proxy);
    let (mut work, mut count, mut changed, mut changed_t, mut max_d, mut max_turn, mut total_turn) =
        (0u64, 0usize, 0usize, 0usize, 0f64, 0f64, 0f64);
    for (i, (&p, &old)) in m.p.iter().zip(&m.n).enumerate() {
        let w = weight(o.brush, p);
        if !used[i] || w == 0. {
            continue;
        }
        count += 1;
        let (n, d, _) = tree
            .closest_normal(p, old, o.max_distance, &mut work)
            .map_err(|e| format!("target vertex {i}: {e}"))?;
        let angle = rot(n, old);
        if angle > o.max_turn + 1e-8 {
            return Err(format!(
                "target vertex {i}: proxy turn {angle:.4} exceeds max-turn {:.4} degrees",
                o.max_turn
            ));
        }
        max_d = max_d.max(d);
        max_turn = max_turn.max(angle);
        total_turn += angle;
        let blend = w * o.strength;
        if blend == 0. || (n - old).len() < 1e-12 {
            continue;
        }
        let after = unit(old.lerp(n, blend))?.to_f32_array();
        if normals[i].map(f32::to_bits) != after.map(f32::to_bits) {
            if let Some(ts) = tangents.as_mut() {
                let t = transport(ts[i], old, unit(xyz(after))?)?;
                if ts[i].map(f32::to_bits) != t.map(f32::to_bits) {
                    ts[i] = t;
                    changed_t += 1;
                }
            }
            normals[i] = after;
            changed += 1;
        }
    }
    if count == 0 {
        return Err("brush did not affect any referenced vertex".into());
    }
    if changed > 0 {
        for (i, t) in m.tri.iter().enumerate() {
            let [a, b, c] = t.map(|j| m.p[j as usize]);
            let g = (b - a).cross(c - a);
            if t.iter()
                .any(|&j| g.dot(xyz(normals[j as usize])) <= g.len() * 1e-5)
            {
                return Err(format!("transferred normal faces away from receiver triangle {i}; isolate that face or lower the blend"));
            }
        }
        let na = target.append_f32(&normals, false)?;
        target.root["meshes"][dst.mesh]["primitives"][dst.primitive]["attributes"]["NORMAL"] =
            json!(na);
        if changed_t > 0 {
            let ta = target.append_f32(tangents.as_deref().expect("changed tangent"), false)?;
            target.root["meshes"][dst.mesh]["primitives"][dst.primitive]["attributes"]["TANGENT"] =
                json!(ta);
        }
    }
    Ok(NormalTransfer {
        glb: target.export()?,
        report: json!({"operation":"transfer-normals","proxy":[src.mesh,src.primitive],"target":[dst.mesh,dst.primitive],"space":"shared glTF metres; identity placement","method":"nearest filled triangle point; interpolated proxy vertex normals","proxy_triangles":proxy.tri.len(),"target_triangles":m.tri.len(),"target_vertices":m.p.len(),"unused_vertices":used.iter().filter(|u|!**u).count(),"matched_vertices":count,"changed_normals":changed,"changed_tangents":changed_t,"strength":o.strength,"max_distance_m":o.max_distance,"furthest_match_m":max_d,"max_turn_degrees":o.max_turn,"largest_proxy_turn_degrees":max_turn,"mean_proxy_turn_degrees":total_turn/count as f64,"brush":o.brush.map(|b|json!({"center":b.center,"radius_m":b.radius,"falloff":"cubic smoothstep in radius"})),"tree_bytes":tree.bytes(),"nodes_and_leaf_tests":work,"topology_positions_materials_untouched":true}),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn feather_and_closed_boundary_are_exact() {
        let b = Some(BrushMask {
            center: [2., 0., 0.],
            radius: 1.,
        });
        assert_eq!(weight(b, V::new(2., 0., 0.)), 1.);
        assert_eq!(weight(b, V::new(2.5, 0., 0.)), 0.5);
        assert_eq!(weight(b, V::new(3., 0., 0.)), 0.);
    }
    #[test]
    fn shortest_rotation_preserves_twist_and_handedness() {
        let t = [0.5, 0.8660254, 0., -1.];
        let b = V::new(0.8, 0., 0.6);
        let got = transport(t, V::Z, b).unwrap();
        let v = V::new(got[0] as f64, got[1] as f64, got[2] as f64);
        assert!((v - V::new(0.3, 0.8660254, -0.4)).len() < 1e-6);
        assert!(v.dot(b).abs() < 1e-6);
        assert_eq!(got[3], -1.);
    }
}
