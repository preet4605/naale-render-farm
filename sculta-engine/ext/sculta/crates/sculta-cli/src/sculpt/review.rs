//! Geometry witnesses and exact native coordinate/topology comparison.
use super::geometry::{FeatureStencil, MeshPart};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

type P = [f64; 3];

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: P, b: P) -> P {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub(super) fn same_point(a: P, b: P) -> bool {
    a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
}

pub(super) fn bounds(parts: &[MeshPart]) -> Result<([f64; 3], [f64; 3]), String> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for v in parts.iter().flat_map(|p| &p.vertices_mm) {
        for d in 0..3 {
            if !v[d].is_finite() || v[d].abs() > 100_000.0 {
                return Err("out-of-range vertex".into());
            }
            lo[d] = lo[d].min(v[d]);
            hi[d] = hi[d].max(v[d]);
        }
    }
    if (0..3).any(|d| lo[d] >= hi[d]) {
        return Err("empty or zero-dimensional sculpture".into());
    }
    Ok((lo, hi))
}

pub(super) fn shell(part: &MeshPart) -> Result<Value, String> {
    let n = part.vertices_mm.len();
    if n < 4 || part.triangles.len() < 4 {
        return Err(format!("{}: empty shell", part.id));
    }
    let mut edges = BTreeMap::<(u32, u32), (u8, i8)>::new();
    let mut links = vec![Vec::<(u32, u32)>::new(); n];
    let o = part.vertices_mm[0];
    let mut volume = 0.0f64;
    for &[a, b, c] in &part.triangles {
        let (i, j, k) = (a as usize, b as usize, c as usize);
        if i >= n || j >= n || k >= n || i == j || j == k || k == i {
            return Err(format!("{}: invalid triangle indices", part.id));
        }
        let (p, q, r) = (
            part.vertices_mm[i],
            part.vertices_mm[j],
            part.vertices_mm[k],
        );
        let normal = cross(sub(q, p), sub(r, p));
        let area2 = dot(normal, normal);
        if !area2.is_finite() || area2 <= 1.0e-14 {
            return Err(format!("{}: non-finite or degenerate face", part.id));
        }
        volume += dot(sub(p, o), cross(sub(q, o), sub(r, o))) / 6.0;
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let e = edges.entry((u.min(v), u.max(v))).or_default();
            if e.0 >= 2 {
                return Err(format!("{}: non-manifold edge", part.id));
            }
            e.0 += 1;
            e.1 += if u < v { 1 } else { -1 };
        }
        links[i].push((b, c));
        links[j].push((c, a));
        links[k].push((a, b));
    }
    if edges.values().any(|&(n, d)| n != 2 || d != 0) {
        return Err(format!("{}: open edge or inconsistent winding", part.id));
    }
    for pairs in &links {
        if pairs.len() < 3 {
            return Err(format!("{}: loose or non-manifold vertex", part.id));
        }
        let cycle: BTreeMap<u32, u32> = pairs.iter().copied().collect();
        if cycle.len() != pairs.len() {
            return Err(format!("{}: vertex fan branches", part.id));
        }
        let start = pairs[0].0;
        let mut cur = start;
        for i in 0..pairs.len() {
            cur = *cycle
                .get(&cur)
                .ok_or_else(|| format!("{}: open vertex fan", part.id))?;
            if cur == start && i + 1 != pairs.len() {
                return Err(format!("{}: pinched vertex fan", part.id));
            }
        }
        if cur != start {
            return Err(format!("{}: inconsistent vertex fan", part.id));
        }
    }
    if !volume.is_finite() || volume <= 1.0e-5 {
        return Err(format!("{}: non-positive signed volume", part.id));
    }
    Ok(
        json!({"part":part.id,"vertices":n,"triangles":part.triangles.len(),"closed_oriented_shell":true,
        "signed_volume_mm3":volume,"euler": (n as i64)-(edges.len() as i64)+(part.triangles.len() as i64)}),
    )
}

pub(super) fn get_feature<'a>(
    part: &'a MeshPart,
    feature: &str,
) -> Result<&'a FeatureStencil, String> {
    part.features
        .iter()
        .find(|f| f.id == feature)
        .ok_or_else(|| format!("unrecognized feature '{}.{}'", part.id, feature))
}

pub(super) fn measure(part: &MeshPart, feature: &str) -> Result<Value, String> {
    let f = get_feature(part, feature)?;
    let mut gauges = Vec::new();
    let mut worst = 0.0_f64;
    let mut peak = 0.0_f64;
    let mut center_rows = 0usize;
    for w in &f.weights {
        let v = *part
            .vertices_mm
            .get(w.vertex as usize)
            .ok_or("feature stencil has an invalid vertex")?;
        let mm = dot(sub(w.rest_mm, v), w.normal);
        worst = worst.max((mm - w.weight * f.depth_mm).abs());
        peak = peak.max(mm);
        if w.weight == 1.0 {
            gauges.push(json!({"vertex":w.vertex,"position_mm":v,"rest_mm":w.rest_mm,"depth_mm":mm,"normal":w.normal}));
            center_rows += 1;
        }
    }
    if worst > 1.0e-7 || gauges.is_empty() {
        return Err(format!(
            "invalid evaluated geometry for '{}.{}'",
            part.id, feature
        ));
    }
    Ok(
        json!({"part":part.id,"feature":feature,"depth_mm":f.depth_mm,"maximum_inward_mm":peak,
        "max_supported_mm":f.max_depth_mm,"vertex_scope":f.weights.len(),
        "full_weight_samples":center_rows,"gauges":gauges,"max_measurement_error_mm":worst}),
    )
}

pub(super) fn diff(
    before: &[MeshPart],
    after: &[MeshPart],
    part: &str,
    feature: &str,
) -> Result<Value, String> {
    if before.len() != after.len() {
        return Err("part set changed across scoped edit".into());
    }
    let base = before
        .iter()
        .find(|p| p.id == part)
        .ok_or_else(|| format!("unknown part '{part}'"))?;
    let old = get_feature(base, feature)?;
    let scope: BTreeSet<u32> = old.weights.iter().map(|w| w.vertex).collect();
    if scope.len() != old.weights.len() || scope.is_empty() {
        return Err("invalid writable scope".into());
    }
    let mut changed_part_vertices = 0usize;
    let mut protected = 0usize;
    let mut idx_triangles = 0usize;
    let mut max_delta = 0.0_f64;
    let mut adjacent_faces = 0usize;
    for (p, q) in before.iter().zip(after) {
        if p.id != q.id || p.triangles != q.triangles || p.vertices_mm.len() != q.vertices_mm.len()
        {
            return Err(format!(
                "part identity or protected topology changed in {}",
                p.id
            ));
        }
        idx_triangles += p.triangles.len();
        if p.id == part {
            for tri in &p.triangles {
                if tri.iter().any(|i| scope.contains(i)) {
                    adjacent_faces += 1;
                }
            }
            if p.features.len() != q.features.len() {
                return Err("feature set changed".into());
            }
            for (pf, qf) in p.features.iter().zip(&q.features) {
                if pf.id == feature {
                    if qf.id != pf.id
                        || pf.weights != qf.weights
                        || pf.max_depth_mm.to_bits() != qf.max_depth_mm.to_bits()
                    {
                        return Err("feature mask or immutable anchors changed".into());
                    }
                } else if pf != qf {
                    return Err(format!("protected feature '{}' changed", pf.id));
                }
            }
        } else if p.features != q.features {
            return Err(format!("protected feature set changed in {}", p.id));
        }
        for (i, (&a, &b)) in p.vertices_mm.iter().zip(&q.vertices_mm).enumerate() {
            let changed = !same_point(a, b);
            if p.id == part && scope.contains(&(i as u32)) {
                if changed {
                    changed_part_vertices += 1;
                    let d = sub(b, a);
                    max_delta = max_delta.max(dot(d, d).sqrt());
                }
            } else {
                protected += 1;
                if changed {
                    return Err(format!("protected vertex changed: {}#{i}", p.id));
                }
            }
        }
    }
    if changed_part_vertices == 0 {
        return Err("candidate did not change actual geometry".into());
    }
    Ok(
        json!({"target_part":part,"target_feature":feature,"changed_vertices":changed_part_vertices,
        "protected_vertices_bit_exact":protected,"native_triangles_all_indices_exact":idx_triangles,
        "writable_stencil_vertices":scope.len(),"faces_incident_to_writable_vertices":adjacent_faces,
        "max_vertex_change_mm":max_delta,"outside_geometry_changes":0}),
    )
}

/// Nearest triangle, stable part-local index and barycentric point from a physical mm ray.
pub(super) fn pick(parts: &[MeshPart], origin: P, dir: P) -> Result<Value, String> {
    if origin
        .iter()
        .chain(&dir)
        .any(|v| !v.is_finite() || v.abs() > 1.0e9)
    {
        return Err("invalid ray".into());
    }
    let l = dot(dir, dir).sqrt();
    if l < 1.0e-12 {
        return Err("ray direction is zero".into());
    }
    let ray = dir.map(|v| v / l);
    let mut best_distance = f64::INFINITY;
    let mut best = Value::Null;
    for p in parts {
        for (id, [a, b, c]) in p.triangles.iter().copied().enumerate() {
            let [va, vb, vc] = [a, b, c].map(|i| p.vertices_mm[i as usize]);
            let (e1, e2) = (sub(vb, va), sub(vc, va));
            let h = cross(ray, e2);
            let det = dot(e1, h);
            if det.abs() < 1.0e-10 {
                continue;
            }
            let inv = 1.0 / det;
            let s = sub(origin, va);
            let u = inv * dot(s, h);
            let q = cross(s, e1);
            let v = inv * dot(ray, q);
            let w = 1.0 - u - v;
            // Adjacent triangles may both round a shared edge/vertex to slightly outside.
            // Accept a bounded barycentric slop, then snap to the actual triangle so the
            // returned hit still equals its reported barycentric interpolation.
            const BARY_SLOP: f64 = 1.0e-9;
            let bary = [w, u, v];
            if bary
                .iter()
                .any(|b| !(-BARY_SLOP..=1.0 + BARY_SLOP).contains(b))
            {
                continue;
            }
            let bary = bary.map(|b| b.clamp(0.0, 1.0));
            let total = bary.iter().sum::<f64>();
            let bary = bary.map(|b| b / total);
            let hit = [0, 1, 2].map(|k| va[k] * bary[0] + vb[k] * bary[1] + vc[k] * bary[2]);
            let t = dot(sub(hit, origin), ray);
            if t < 1.0e-7 || t >= best_distance {
                continue;
            }
            best_distance = t;
            best = json!({"part":p.id,"triangle":id,"vertices":[a,b,c],"distance_mm":t,
                "barycentric":bary,"hit_mm":hit,
                "candidate_features":p.features.iter().filter(|f|f.weights.iter()
                .any(|w|[a,b,c].contains(&w.vertex))).map(|f|f.id.as_str()).collect::<Vec<_>>()});
        }
    }
    Ok(json!({"units":"mm","hit":best}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_shared_front_vertex_and_edge_do_not_pick_through() {
        let p = MeshPart {
            id: "die-b".into(),
            vertices_mm: vec![
                [7.842651938487273, 2.083388373823507, 2.9999999999999996],
                [8.464466094067262, 2.6516504294495524, 2.9999999999999996],
                [7.842651938487273, 2.083388373823507, 4.000000000000001],
                [8.464466094067262, 2.6516504294495524, 4.000000000000001],
                [9.260017167651199, 3.042445759447877, 4.000000000000001],
                [8.464466094067262, 2.6516504294495524, 5.000000000000001],
                [9.293719983797995, 2.975192654296743, 5.000000000000001],
            ],
            triangles: vec![
                [0, 2, 3],
                [0, 3, 1],
                [1, 3, 4],
                [2, 5, 3],
                [3, 5, 6],
                [3, 6, 4],
            ],
            features: vec![],
        };
        let origin = [7.767766569416194, 3.825095380174838, 4.427243162576429];
        let ray = [
            0.4872024647909566,
            -0.8205908746330669,
            -0.29877144236113845,
        ];
        let q = pick(std::slice::from_ref(&p), origin, ray).unwrap();
        assert_eq!(q["hit"]["part"], "die-b");
        assert!((q["hit"]["distance_mm"].as_f64().unwrap() - 1.43).abs() < 1e-9);
        let midpoint = [0, 1, 2].map(|k| 0.5 * (p.vertices_mm[1][k] + p.vertices_mm[3][k]));
        let from = [0, 1, 2].map(|k| midpoint[k] - 1.43 * ray[k]);
        let q = pick(&[p], from, ray).unwrap();
        let hit = q["hit"]["hit_mm"].as_array().unwrap();
        for (a, b) in hit.iter().zip(midpoint) {
            assert!((a.as_f64().unwrap() - b).abs() < 1e-9);
        }
        let bary = q["hit"]["barycentric"].as_array().unwrap();
        assert!((bary.iter().map(|x| x.as_f64().unwrap()).sum::<f64>() - 1.0).abs() < 1e-14);
    }
}
