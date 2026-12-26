use super::{
    bvh::Tree, det, mix, proj, rot, unit, xyz, BakeSettings, Mesh, R, TANGENT_MATCH, UV, V,
};
use serde_json::{json, Value};
use std::collections::HashMap;
#[derive(Clone, Copy)]
struct Face {
    uv: [UV; 3],
    t: V,
    sign: f64,
    chart: usize,
}
struct Groups(Vec<usize>);
impl Groups {
    fn root(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i]
        }
        i
    }
    fn join(&mut self, i: usize, j: usize) {
        let (a, b) = (self.root(i), self.root(j));
        self.0[a.max(b)] = a.min(b)
    }
}
fn range(uv: [UV; 3], n: usize) -> (usize, usize, usize, usize) {
    let cell = |f: f64| ((f * n as f64).floor() as usize).min(n - 1);
    let [a, b, c] = uv;
    (
        cell(a[0].min(b[0]).min(c[0])),
        cell(a[0].max(b[0]).max(c[0])),
        cell(a[1].min(b[1]).min(c[1])),
        cell(a[1].max(b[1]).max(c[1])),
    )
}
// Convex SAT interior overlap: exact edge/vertex touches are allowed. Differences at the
// numerical round-off scale of binary32 input are treated as coincident, not a hidden texel gate.
fn overlap(a: [UV; 3], b: [UV; 3]) -> bool {
    for u in [a, b] {
        for k in 0..3 {
            let p = u[k];
            let q = u[(k + 1) % 3];
            let get = |r: UV| det(p, q, r);
            let pa = a.map(get);
            let pb = b.map(get);
            let (al, ah) = mn_mx(pa);
            let (bl, bh) = mn_mx(pb);
            let e = 32. * f64::EPSILON * (q[0] - p[0]).abs().max((q[1] - p[1]).abs());
            if ah <= bl + e || bh <= al + e {
                return false;
            }
        }
    }
    true
}
fn mn_mx(p: [f64; 3]) -> (f64, f64) {
    (p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2]))
}
fn faces(l: &mut Mesh) -> R<Vec<Face>> {
    let provided = !l.t.is_empty();
    let mut generated = vec![V::ZERO; l.p.len()];
    let mut sign = vec![0i8; l.p.len()];
    let mut faces = Vec::with_capacity(l.tri.len());
    let mut edges: HashMap<_, (usize, u32, u32, bool)> = HashMap::new();
    let mut groups = Groups((0..l.tri.len()).collect());
    let mut grid = vec![Vec::<usize>::new(); 32 * 32];
    let mut seen = vec![usize::MAX; l.tri.len()];
    let mut pairs = 0u64;
    let mut inserts = 0usize;
    for (fi, tri) in l.tri.iter().enumerate() {
        let uv = tri.map(|v| l.uv[v as usize]);
        let [a, b, c] = tri.map(|v| l.p[v as usize]);
        let d = det(uv[0], uv[1], uv[2]);
        if d.abs() <= 1e-12 {
            return Err(format!("degenerate UV triangle {fi}"));
        }
        let t = unit(((b - a) * (uv[2][1] - uv[0][1]) - (c - a) * (uv[1][1] - uv[0][1])) / d)?;
        let hand = d.signum();
        let (x0, x1, y0, y1) = range(uv, 32);
        inserts += (x1 - x0 + 1) * (y1 - y0 + 1);
        if inserts > 1_000_000 {
            return Err("atlas spatial-index work exceeds budget".into());
        }
        for y in y0..=y1 {
            for x in x0..=x1 {
                let bucket = &mut grid[y * 32 + x];
                for &j in bucket.iter() {
                    if seen[j] == fi {
                        continue;
                    }
                    seen[j] = fi;
                    pairs += 1;
                    if pairs > 8_000_000 {
                        return Err("UV overlap validation exceeds work budget".into());
                    }
                    let old: &Face = &faces[j];
                    if overlap(uv, old.uv) {
                        return Err(format!(
                            "overlapping UV interiors on low triangles {j} and {fi}"
                        ));
                    }
                }
                bucket.push(fi)
            }
        }
        for k in 0..3 {
            let v = tri[k] as usize;
            let n = l.n[v];
            let tv = proj(t, n)?;
            if provided {
                let authored = l.t[v];
                let at = xyz([authored[0], authored[1], authored[2]]);
                if f64::from(authored[3]) != hand
                    || at.dot(n).abs() > 0.002
                    || proj(at, n)?.dot(tv) < TANGENT_MATCH
                {
                    return Err(format!("low tangent disagrees with native UV basis/handedness on face {fi}; split/reorient the tangent seam"));
                }
            } else {
                if sign[v] != 0 && sign[v] != hand as i8 {
                    return Err("mirrored UV chart must split vertices at handedness seam".into());
                }
                sign[v] = hand as i8;
                generated[v] = generated[v] + tv;
            }
            // Match coincident position+UV edges across separately indexed normal/uv splits.
            let key = |i: u32| {
                let i = i as usize;
                let p = l.p[i];
                let uv = l.uv[i];
                [p.x, p.y, p.z, uv[0], uv[1]].map(|x| if x == 0. { 0 } else { x.to_bits() })
            };
            let p = key(tri[k]);
            let q = key(tri[(k + 1) % 3]);
            let (e, f) = if p < q { (p, q) } else { (q, p) };
            let (i0, i1) = if p < q {
                (tri[k], tri[(k + 1) % 3])
            } else {
                (tri[(k + 1) % 3], tri[k])
            };
            if let Some((other, j0, j1, already)) = edges.get_mut(&(e, f)) {
                if *already {
                    return Err("nonmanifold low chart edge".into());
                }
                *already = true;
                let prev: &Face = &faces[*other];
                for (ia, ib) in [(i0, *j0), (i1, *j1)] {
                    let (na, nb) = (l.n[ia as usize], l.n[ib as usize]);
                    if hand != prev.sign
                        || na.dot(nb) < 0.999999
                        || proj(t, na)?.dot(proj(prev.t, nb)?) < TANGENT_MATCH
                    {
                        return Err("hard normal/tangent break shares a UV edge; split and repack with a gutter".into());
                    }
                }
                groups.join(fi, *other);
            } else {
                edges.insert((e, f), (fi, i0, i1, false));
            }
        }
        faces.push(Face {
            uv,
            t,
            sign: hand,
            chart: fi,
        })
    }
    if !provided {
        l.t = generated
            .iter()
            .zip(&sign)
            .map(|(&v, &s)| {
                if s == 0 {
                    return Ok([1., 0., 0., 1.]);
                }
                let n = unit(v)?;
                Ok([n.x as f32, n.y as f32, n.z as f32, s as f32])
            })
            .collect::<R<_>>()?;
        for (f, tri) in faces.iter().zip(&l.tri) {
            for &i in tri {
                let i = i as usize;
                let a = l.t[i];
                if proj(f.t, l.n[i])?.dot(xyz([a[0], a[1], a[2]])) < TANGENT_MATCH {
                    return Err("generated tangent incompatible across shared low vertex; split tangent seam first".into());
                }
            }
        }
    }
    for (i, f) in faces.iter_mut().enumerate() {
        f.chart = groups.root(i)
    }
    Ok(faces)
}
fn weights(a: [UV; 3], p: UV) -> Option<[f64; 3]> {
    let d = det(a[0], a[1], a[2]);
    let mut ws = [0.; 3];
    for i in 0..3 {
        let u = a[(i + 1) % 3];
        let v = a[(i + 2) % 3];
        let e = det(u, v, p) * d.signum();
        // Top-left rule: an exact shared edge has one and only one owner irrespective of winding.
        let (u, v) = if d > 0. { (u, v) } else { (v, u) };
        // A reversed shared edge must have *exactly* opposite ownership tests. Floating
        // point det(u,v,p) and -det(v,u,p) can straddle zero at odd atlas sizes because
        // their arithmetic origins differ. Canonicalize edge order only at round-off;
        // keep R9 interpolation on the ordinary path.
        let coverage = if e.abs() <= 8. * f64::EPSILON {
            if u[0] < v[0] || (u[0] == v[0] && u[1] <= v[1]) {
                det(u, v, p)
            } else {
                -det(v, u, p)
            }
        } else {
            e
        };
        if coverage < 0. || (coverage == 0. && !(v[1] > u[1] || (v[1] == u[1] && v[0] < u[0]))) {
            return None;
        }
        ws[i] = e.max(0.) / d.abs();
    }
    Some(ws)
}
#[cfg(test)]
pub(super) fn project(h: &Mesh, l: &mut Mesh, opt: BakeSettings) -> R<(Vec<u8>, Value)> {
    let (rgba, _, r) = project_channels(h, l, opt, None)?;
    Ok((rgba, r))
}
#[cfg(test)]
pub(super) fn project_channels(
    h: &Mesh,
    l: &mut Mesh,
    opt: BakeSettings,
    occ: Option<super::OcclusionSettings>,
) -> R<(Vec<u8>, Option<Vec<u8>>, Value)> {
    project_all(h, None, l, opt, occ)
}
pub(super) fn project_all(
    h: &Mesh,
    blocker: Option<&Mesh>,
    l: &mut Mesh,
    opt: BakeSettings,
    occ: Option<super::OcclusionSettings>,
) -> R<(Vec<u8>, Option<Vec<u8>>, Value)> {
    if let Some(a) = occ {
        a.validate(opt.side)?;
    }
    let blocker_tree = blocker.map(Tree::new);
    let mut ao = occ.map(|opts| super::occlusion::Ao::new(opts, opt.side));
    let n = opt.side;
    let f = faces(l)?;
    let tree = Tree::new(h);
    let mut owner = vec![u32::MAX; n * n];
    let mut rgba = [128u8, 128, 255, 0].repeat(n * n);
    let mut energy = 0.;
    let mut flat_sum = 0.;
    let mut mx = 0f64;
    let mut quant_max = 0f64;
    let mut depth_max = 0f64;
    let mut min_depth = f64::INFINITY;
    let mut max_depth = f64::NEG_INFINITY;
    let mut interior = 0u64;
    let mut tilted = 0u64;
    let mut mirrored = 0;
    let mut visits = 0u64;
    let mut attempts = 0usize;
    for (i, fc) in f.iter().enumerate() {
        let ids = l.tri[i].map(|q| q as usize);
        let pp = ids.map(|v| l.p[v]);
        let nn = ids.map(|v| l.n[v]);
        let tt = ids.map(|v| {
            let a = l.t[v];
            xyz([a[0], a[1], a[2]])
        });
        let (x0, x1, y0, y1) = range(fc.uv, n);
        attempts += (x1 - x0 + 1) * (y1 - y0 + 1);
        if attempts > 48_000_000 {
            return Err("atlas raster work exceeds budget".into());
        }
        let mut covered = 0;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let uv = [(x as f64 + 0.5) / n as f64, (y as f64 + 0.5) / n as f64];
                let Some(w) = weights(fc.uv, uv) else {
                    continue;
                };
                let pix = y * n + x;
                if owner[pix] != u32::MAX {
                    return Err(format!("ambiguous low UV ownership at ({x},{y})"));
                }
                let p = mix(pp, w);
                let normal = unit(mix(nn, w))?;
                let tangent = proj(mix(tt, w), normal)?;
                let bitangent = normal.cross(tangent) * fc.sign;
                let (target, depth, hit_tri) = tree
                    .sample(p, normal, opt.envelope, &mut visits)
                    .map_err(|e| format!("face {i} texel ({x},{y}): {e}"))?;
                if let Some(ref mut map) = ao {
                    map.texel(
                        &tree,
                        blocker_tree.as_ref(),
                        p + normal * depth,
                        hit_tri,
                        target,
                        pix,
                    )
                    .map_err(|e| format!("face {i} texel ({x},{y}): {e}"))?;
                }
                let local = V::new(
                    target.dot(tangent),
                    target.dot(bitangent),
                    target.dot(normal),
                );
                let code = local
                    .to_array()
                    .map(|q| ((q.clamp(-1., 1.) * 0.5 + 0.5) * 255.).round() as u8);
                let decoded = unit(V::from_array(code.map(|c| f64::from(c) / 127.5 - 1.)))?;
                quant_max = quant_max.max(rot(decoded, local));
                // Raster uses dP/dUV per triangle, re-orthogonalized per fragment. Verify independently
                // from the authored/interpolated tangent used for the encoded portable GLB normalTexture.
                let rt = proj(fc.t, normal)?;
                let rb = normal.cross(rt) * fc.sign;
                let actual = unit(rt * decoded.x + rb * decoded.y + normal * decoded.z)?;
                let err = rot(actual, target);
                if err > 0.98 {
                    return Err(format!(
                        "native/portable TBN mismatch {err:.3}° at ({x},{y})"
                    ));
                }
                let flat = rot(target, normal);
                flat_sum += flat;
                energy += err;
                mx = mx.max(err);
                depth_max = depth_max.max(depth.abs());
                min_depth = min_depth.min(depth);
                max_depth = max_depth.max(depth);
                tilted += u64::from(flat > 1.);
                mirrored += usize::from(fc.sign < 0.);
                rgba[4 * pix..4 * pix + 4].copy_from_slice(&[code[0], code[1], code[2], 255]);
                owner[pix] = fc.chart as u32;
                covered += 1;
                interior += 1;
            }
        }
        if covered == 0 {
            return Err(format!(
                "low triangle {i} has no interior texel at this resolution; enlarge UV or atlas"
            ));
        }
    }
    // Bounded wavefront propagation from valid edge samples. No in-place scan-order bleed.
    // Distinct chart fronts may not share a gutter. Clamp-to-edge handles charts at tile edge.
    let mut padded = 0usize;
    let mut pad_depth = vec![0u8; n * n];
    for step in 1..=opt.padding {
        for i in 0..n * n {
            if owner[i] != u32::MAX {
                continue;
            }
            let y = i / n;
            let x = i % n;
            let mut from = None;
            for yy in y.saturating_sub(1)..=(y + 1).min(n - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(n - 1) {
                    let j = yy * n + xx;
                    let c = owner[j];
                    if c == u32::MAX || pad_depth[j] as usize >= step {
                        continue;
                    }
                    if let Some(k) = from {
                        if owner[k] != c {
                            return Err(
                                "distinct UV islands collide within requested gutter; repack atlas"
                                    .into(),
                            );
                        }
                    } else {
                        from = Some(j)
                    }
                }
            }
            if let Some(j) = from {
                owner[i] = owner[j];
                pad_depth[i] = step as u8;
                rgba.copy_within(j * 4..j * 4 + 4, i * 4);
                if let Some(ref mut map) = ao {
                    map.pixels.copy_within(j * 4..j * 4 + 4, i * 4);
                }
                padded += 1
            }
        }
    }
    // Also catch adjacent islands/fronts in pairs of pixels: no unowned gap at all.
    for y in 0..n {
        for x in 0..n {
            let i = y * n + x;
            if owner[i] == u32::MAX {
                continue;
            }
            for yy in y..=(y + 1).min(n - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(n - 1) {
                    let j = yy * n + xx;
                    if owner[j] != u32::MAX && owner[j] != owner[i] {
                        return Err(
                            "separate UV islands touch padded footprints; enlarge gutter".into(),
                        );
                    }
                }
            }
        }
    }
    let mut receipt = json!({"schema":"sculta.projection.normal/1","selected_high_triangles":h.tri.len(),"selected_low_triangles":l.tri.len(),
        "atlas_side":n,"interior_texels":interior,"hit_texels":interior,"hit_coverage":1.0,"distinct_charts":f.iter().filter(|x|x.chart<l.tri.len()).map(|x|x.chart).collect::<std::collections::BTreeSet<_>>().len(),
        "padding_texels":padded,"gutter_radius_px":opt.padding,"mirrored_interior_texels":mirrored,"nonflat_over_1deg":tilted,
        "max_envelope_metres":opt.envelope,"hit_offset_min_metres":min_depth,"hit_offset_max_metres":max_depth,"max_abs_offset_metres":depth_max,
        "mean_flat_to_high_deg":flat_sum/interior as f64,"mean_raster_decoded_to_high_deg":energy/interior as f64,
        "max_raster_decoded_to_high_deg":mx,"max_portable_rgb8_quant_deg":quant_max,"bvh_storage_bytes":tree.bytes(),
        "raster_candidates_visited":attempts,"ray_bvh_nodes_examined_inside":visits,
        "encoding":"linear RGB8 tangent XYZ, +Y = handed N cross T, alpha 255 interior/gutter, 0 unused; linear non-mip clamp sampler",
        "basis":"authored compatible glTF tangents, or generated from UV0 dP/du. Not MikkTSpace certification."
    });
    if let Some(ref map) = ao {
        receipt["occlusion"] = map.receipt();
    }
    Ok((rgba, ao.map(|m| m.pixels), receipt))
}
