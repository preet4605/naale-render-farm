//! Pure-Rust Mesh Modifiers:
//! - True normal-offset `solidify_mesh` (angle-weighted vertex pseudonormals + miter clamping)
//! - Non-linear deformers: `deform_simple` (bend, twist, taper), `deform_curve`, `deform_lattice`
//!   with automatic edge pre-subdivision so coarse primitives deform smoothly!

use crate::analytic::SurfaceRef;
use crate::math::Vec3;
use crate::mesh::{edge_key, PolyMesh};
use smallvec::{smallvec, SmallVec};
use std::collections::HashMap;

fn triangulate_for_deform(mesh: &PolyMesh, op_id: u32) -> PolyMesh {
    let mut cur = PolyMesh::new();
    cur.verts = mesh.verts.clone();
    cur.materials = mesh.materials.clone();
    cur.smooth_angle_deg = mesh.smooth_angle_deg;
    cur.weighted_normals = mesh.weighted_normals;
    cur.pivot = mesh.pivot;
    for (fi, f) in mesh.faces.iter().enumerate() {
        for tri in mesh.triangulate_face(fi) {
            let nf = cur.add_face(SmallVec::from_slice(&tri), op_id, None);
            cur.faces[nf].mat_id = f.mat_id;
            cur.faces[nf].tags = f.tags.clone();
        }
    }
    cur
}

/// Subdivide edges longer than `max_edge_len` via midpoint triangle splitting (preserving watertightness).
pub fn subdivide_for_deform(mesh: &PolyMesh, axis: char, steps: usize, op_id: u32) -> PolyMesh {
    let steps = steps.clamp(1, 24);
    let bb = mesh.aabb();
    let sz = bb.size();
    let axis_len = match axis {
        'x' | 'X' => sz.x,
        'y' | 'Y' => sz.y,
        _ => sz.z,
    };
    let target_len = (axis_len / (steps as f64)).max(1e-4);

    // Triangulate first so midpoint splits never create T-junctions across shared edges
    let mut cur = triangulate_for_deform(mesh, op_id);

    // Up to 4 uniform midpoint-refinement passes until longest edge <= target_len (capped at 40k tris)
    for _pass in 0..4 {
        let mut max_e = 0.0f64;
        for f in &cur.faces {
            if f.verts.len() != 3 { continue; }
            for &(a, b) in &[(f.verts[0], f.verts[1]), (f.verts[1], f.verts[2]), (f.verts[2], f.verts[0])] {
                max_e = max_e.max((cur.verts[a] - cur.verts[b]).len());
            }
        }
        if max_e <= target_len * 1.15 || cur.faces.len() * 4 > 40_000 {
            break;
        }
        let mut next = PolyMesh::new();
        next.verts = cur.verts.clone();
        next.materials = cur.materials.clone();
        next.smooth_angle_deg = cur.smooth_angle_deg;
        next.weighted_normals = cur.weighted_normals;
        next.pivot = cur.pivot;
        let mut mid_cache: HashMap<(usize, usize), usize> = HashMap::with_capacity(cur.faces.len() * 2);
        let mut get_mid = |a: usize, b: usize, verts: &mut Vec<Vec3>| -> usize {
            let k = edge_key(a, b);
            *mid_cache.entry(k).or_insert_with(|| {
                let p = (verts[a] + verts[b]) * 0.5;
                let id = verts.len();
                verts.push(p);
                id
            })
        };
        for f in &cur.faces {
            if f.verts.len() != 3 { continue; }
            let (a, b, c) = (f.verts[0], f.verts[1], f.verts[2]);
            let ab = get_mid(a, b, &mut next.verts);
            let bc = get_mid(b, c, &mut next.verts);
            let ca = get_mid(c, a, &mut next.verts);
            for t in [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]] {
                let nf = next.add_face(SmallVec::from_slice(&t), op_id, None);
                next.faces[nf].mat_id = f.mat_id;
                next.faces[nf].tags = f.tags.clone();
            }
        }
        cur = next;
    }
    cur
}

/// Refinement for deforms that move each slice across `axis` as one affine piece (twist, bend,
/// taper, curve): a straight edge inside one slice stays straight, so the part only needs cuts at
/// `steps - 1` evenly spaced planes across `axis`. A triangle that crosses planes is cut into
/// convex pieces there, and a shared edge gets the same cut points from both sides, so the mesh
/// stays watertight. A face inside one slab (a gear's end face) is left as it is. Fewer planes are
/// used when the cuts would pass 40,000 triangles.
fn subdivide_across_axis(mesh: &PolyMesh, axis: char, steps: usize, op_id: u32) -> PolyMesh {
    let ax = match axis {
        'x' | 'X' => 0,
        'y' | 'Y' => 1,
        _ => 2,
    };
    let coord = |v: Vec3| [v.x, v.y, v.z][ax];
    let bb = mesh.aabb();
    let (lo, len) = (coord(bb.min), coord(bb.size()));
    let eps = 1e-9 * len.abs().max(1e-9);

    let cur = triangulate_for_deform(mesh, op_id);

    // The planes strictly between two axis coordinates, as a range of `planes`.
    let between = |planes: &[f64], ta: f64, tb: f64| {
        let start = planes.partition_point(|&q| q <= ta.min(tb) + eps);
        let end = planes.partition_point(|&q| q < ta.max(tb) - eps);
        start..end.max(start)
    };
    let span = |m: &PolyMesh, f: &[usize]| {
        let t = [coord(m.verts[f[0]]), coord(m.verts[f[1]]), coord(m.verts[f[2]])];
        (t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2]))
    };
    // Each crossed plane adds at most two triangles. A cut through an existing vertex adds one.
    let mut planes: Vec<f64> = Vec::new();
    for slabs in (1..=steps.clamp(1, 24)).rev() {
        planes = (1..slabs).map(|k| lo + len * k as f64 / slabs as f64).collect();
        let tris: usize = cur
            .faces
            .iter()
            .map(|f| {
                let (t0, t1) = span(&cur, &f.verts);
                2 * between(&planes, t0, t1).len() + 1
            })
            .sum();
        if tris <= 40_000 {
            break;
        }
    }
    if planes.is_empty() {
        return cur;
    }

    let mut out = PolyMesh::new();
    out.verts = cur.verts.clone();
    out.materials = cur.materials.clone();
    out.smooth_angle_deg = cur.smooth_angle_deg;
    out.weighted_normals = cur.weighted_normals;
    out.pivot = cur.pivot;
    // The cut points of an edge are consecutive vertices, in rising axis coordinate; keep the first.
    let mut first_cut: HashMap<(usize, usize), usize> = HashMap::new();
    let mut ring: Vec<(usize, f64)> = Vec::new();
    let mut bounds: Vec<f64> = Vec::new();
    let mut piece: Vec<usize> = Vec::new();
    let mut tris: Vec<[usize; 3]> = Vec::new();
    for f in &cur.faces {
        let v = [f.verts[0], f.verts[1], f.verts[2]];
        let (t0, t1) = span(&cur, &f.verts);
        let crossed = between(&planes, t0, t1);
        tris.clear();
        if crossed.is_empty() {
            tris.push(v);
        } else {
            // The triangle's boundary with its cut points, each with its axis coordinate.
            ring.clear();
            for k in 0..3 {
                let (a, b) = (v[k], v[(k + 1) % 3]);
                let (ta, tb) = (coord(cur.verts[a]), coord(cur.verts[b]));
                ring.push((a, ta));
                let cut = between(&planes, ta, tb);
                if cut.is_empty() {
                    continue;
                }
                let first = *first_cut.entry(edge_key(a, b)).or_insert_with(|| {
                    let (lo_p, hi_p, lo_t, hi_t) = if ta <= tb {
                        (cur.verts[a], cur.verts[b], ta, tb)
                    } else {
                        (cur.verts[b], cur.verts[a], tb, ta)
                    };
                    let first = out.verts.len();
                    for &q in &planes[cut.clone()] {
                        out.verts.push(lo_p + (hi_p - lo_p) * ((q - lo_t) / (hi_t - lo_t)));
                    }
                    first
                });
                let ids = (first..first + cut.len()).zip(planes[cut].iter().copied());
                if ta <= tb {
                    ring.extend(ids);
                } else {
                    ring.extend(ids.rev());
                }
            }
            // Each slab holds the ring points within it, in ring order: a convex polygon to fan.
            bounds.clear();
            bounds.push(t0);
            bounds.extend_from_slice(&planes[crossed]);
            bounds.push(t1);
            for w in bounds.windows(2) {
                piece.clear();
                piece.extend(ring.iter().filter(|&&(_, t)| t >= w[0] - eps && t <= w[1] + eps).map(|&(id, _)| id));
                if piece.len() == 4 {
                    let p0 = out.verts[piece[0]];
                    let p1 = out.verts[piece[1]];
                    let p2 = out.verts[piece[2]];
                    let p3 = out.verts[piece[3]];
                    if (p0 - p2).len_sq() <= (p1 - p3).len_sq() {
                        tris.push([piece[0], piece[1], piece[2]]);
                        tris.push([piece[0], piece[2], piece[3]]);
                    } else {
                        tris.push([piece[1], piece[2], piece[3]]);
                        tris.push([piece[1], piece[3], piece[0]]);
                    }
                } else {
                    for i in 1..piece.len().saturating_sub(1) {
                        tris.push([piece[0], piece[i], piece[i + 1]]);
                    }
                }
            }
        }
        for t in &tris {
            let nf = out.add_face(SmallVec::from_slice(t), op_id, None);
            out.faces[nf].mat_id = f.mat_id;
            out.faces[nf].tags = f.tags.clone();
        }
    }
    out
}

/// True normal-offset Solidify modifier (angle-weighted vertex pseudonormals + miter clamping).
/// Works cleanly on concave L-shapes, curved vaults, and open shells without AABB distortion!
/// When `open_top == true` on a closed solid, removes top faces (`normal.z > 0.85` at `z_max`) first,
/// then offsets the remaining shell along exact vertex pseudonormals and bridges the rim cleanly.
pub fn solidify_mesh(
    mesh: &PolyMesh,
    thickness: f64,
    offset: f64,
    open_top: bool,
    op_id: u32,
) -> Result<PolyMesh, String> {
    if thickness.abs() < 1e-9 {
        return Err("solidify thickness must be non-zero".into());
    }
    if mesh.faces.is_empty() || mesh.verts.is_empty() {
        return Err("solidify: empty mesh".into());
    }

    let bb = mesh.aabb();
    let z_tol = (1e-4 * bb.size().z).max(1e-9);
    let mut keep_faces: Vec<usize> = Vec::with_capacity(mesh.faces.len());
    let mut skipped_top = 0usize;
    for (fi, f) in mesh.faces.iter().enumerate() {
        if open_top {
            let n = mesh.face_normal(fi);
            let z_avg = f.verts.iter().map(|&vi| mesh.verts[vi].z).sum::<f64>() / (f.verts.len().max(1) as f64);
            let all_at_top = f.verts.iter().all(|&vi| (mesh.verts[vi].z - bb.max.z).abs() < z_tol);
            if (n.z > 0.85 && (z_avg - bb.max.z).abs() < z_tol) || (n.len_sq() < 1e-12 && all_at_top) {
                skipped_top += 1;
                continue;
            }
        }
        keep_faces.push(fi);
    }
    if open_top && skipped_top == 0 {
        return Err("open_top=true found no flat top face to open (cut a flat top first or pass open_top=false)".into());
    }
    if keep_faces.is_empty() {
        return Err("solidify: no faces left after removing top".into());
    }

    // Compute angle-weighted vertex pseudonormals & even-thickness miter scale factor
    let nv = mesh.verts.len();
    let mut v_norm = vec![Vec3::ZERO; nv];
    let mut v_face_normals: Vec<Vec<Vec3>> = vec![Vec::new(); nv];

    for &fi in &keep_faces {
        let f = &mesh.faces[fi];
        let fnrm = mesh.face_normal(fi);
        if fnrm.len_sq() < 1e-12 { continue; }
        let k = f.verts.len();
        for ci in 0..k {
            let vi = f.verts[ci];
            let p = mesh.verts[vi];
            let prev = mesh.verts[f.verts[(ci + k - 1) % k]];
            let next = mesh.verts[f.verts[(ci + 1) % k]];
            let e1 = (prev - p).normalized();
            let e2 = (next - p).normalized();
            let ang = e1.dot(e2).clamp(-1.0, 1.0).acos().max(1e-4);
            v_norm[vi] += fnrm * ang;
            v_face_normals[vi].push(fnrm);
        }
    }

    // Even-thickness offset: d_v = thickness / mean(dot(n_v, n_f)), miter-clamped to [1.0, 2.2]
    let mut v_disp = vec![Vec3::ZERO; nv];
    for vi in 0..nv {
        let n = v_norm[vi].normalized();
        if n.len_sq() < 1e-12 {
            continue;
        }
        let mut min_dot = 1.0f64;
        for &fnrm in &v_face_normals[vi] {
            let d = n.dot(fnrm);
            if d > 0.1 {
                min_dot = min_dot.min(d);
            }
        }
        let miter = (1.0 / min_dot.max(0.45)).clamp(1.0, 2.2);
        v_disp[vi] = n * (thickness * miter);
    }

    // offset in [-1.0, +1.0]: -1.0 = inward only, 0.0 = centered, +1.0 = outward only
    let off = offset.clamp(-1.0, 1.0);
    let outer_fac = (off + 1.0) * 0.5;
    let inner_fac = (off - 1.0) * 0.5;

    let mut out = PolyMesh::new();
    out.materials = mesh.materials.clone();
    out.smooth_angle_deg = mesh.smooth_angle_deg;
    out.weighted_normals = mesh.weighted_normals;
    out.pivot = mesh.pivot;

    // Precompute exact offset analytic surfaces for outer (`outer_fac`) and inner (`inner_fac`) shells.
    let mut outer_surf_map: Vec<Option<u32>> = vec![None; mesh.surfaces.len()];
    let mut inner_surf_map: Vec<Option<u32>> = vec![None; mesh.surfaces.len()];
    let mut outer_surf_neg_map: Vec<Option<u32>> = vec![None; mesh.surfaces.len()];
    let mut inner_surf_neg_map: Vec<Option<u32>> = vec![None; mesh.surfaces.len()];
    if !mesh.surfaces.is_empty() {
        for (idx, s) in mesh.surfaces.iter().enumerate() {
            if let Some(os) = s.offset(thickness * outer_fac) {
                outer_surf_map[idx] = Some(out.add_surface(os));
            }
            if let Some(is) = s.offset(thickness * inner_fac) {
                inner_surf_map[idx] = Some(out.add_surface(is));
            }
            if let Some(os_n) = s.offset(-thickness * outer_fac) {
                outer_surf_neg_map[idx] = Some(out.add_surface(os_n));
            }
            if let Some(is_n) = s.offset(-thickness * inner_fac) {
                inner_surf_neg_map[idx] = Some(out.add_surface(is_n));
            }
        }
    }

    let mut outer_map: Vec<Option<usize>> = vec![None; nv];
    let mut inner_map: Vec<Option<usize>> = vec![None; nv];

    for &fi in &keep_faces {
        for &vi in &mesh.faces[fi].verts {
            if outer_map[vi].is_none() {
                let p_out = mesh.verts[vi] + v_disp[vi] * outer_fac;
                let p_in = mesh.verts[vi] + v_disp[vi] * inner_fac;
                outer_map[vi] = Some(out.add_vert(p_out));
                inner_map[vi] = Some(out.add_vert(p_in));
            }
        }
    }

    // Track directed boundary edges of the kept face set so we bridge the rim deterministically
    let mut dir_count: std::collections::BTreeMap<(usize, usize), usize> =
        std::collections::BTreeMap::new();
    let mut has_pinched_face = false;
    let mut turned_inside_out = false;
    for &fi in &keep_faces {
        let f = &mesh.faces[fi];
        let k = f.verts.len();
        // Outer shell face (original winding)
        let mut ov: SmallVec<[usize; 4]> = SmallVec::with_capacity(k);
        let mut iv: SmallVec<[usize; 4]> = SmallVec::with_capacity(k);
        for &vi in &f.verts {
            ov.push(outer_map[vi].expect("kept-face vertex mapped to outer shell"));
            iv.push(inner_map[vi].expect("kept-face vertex mapped to inner shell"));
        }
        let ofi = out.add_face(ov, op_id, Some("outer"));
        out.faces[ofi].mat_id = f.mat_id;
        for t in &f.tags { out.faces[ofi].add_tag(t.clone()); }
        if let Some(sr) = f.surface {
            let oid = if sr.same_sense {
                outer_surf_map.get(sr.id as usize).copied().flatten()
            } else {
                outer_surf_neg_map.get(sr.id as usize).copied().flatten()
            };
            if let Some(id) = oid {
                out.faces[ofi].surface = Some(SurfaceRef::new(id, sr.same_sense));
            }
        }

        // Inner shell face (reversed winding)
        iv.reverse();
        let ifi = out.add_face(iv, op_id, Some("cavity"));
        out.faces[ifi].mat_id = f.mat_id;
        if let Some(sr) = f.surface {
            let iid = if sr.same_sense {
                inner_surf_map.get(sr.id as usize).copied().flatten()
            } else {
                inner_surf_neg_map.get(sr.id as usize).copied().flatten()
            };
            if let Some(id) = iid {
                out.faces[ifi].surface = Some(SurfaceRef::new(id, !sr.same_sense));
            }
        }

        // Guard against excessive thickness folding/inverting outer or inner offset faces
        let orig_n = mesh.face_normal(fi);
        if orig_n.len_sq() > 1e-12 {
            let out_n = out.face_normal(ofi);
            let in_n = out.face_normal(ifi);
            if out_n.dot(orig_n) <= 1e-4 {
                return Err(format!(
                    "solidify thickness ({thickness}) inverts outer offset faces / self-intersects; reduce thickness"
                ));
            }
            if in_n.len_sq() < 1e-12 {
                has_pinched_face = true;
            } else if (-in_n).dot(orig_n) <= 1e-4 {
                // On densely sampled solids with flat Z caps (e.g. smooth lofts/revolves where
                // vertical ring spacing <= wall thickness), 1-to-1 vertex-miter offset pushes the
                // bottom/top cap rim past the adjacent side ring even though the surface curvature
                // easily accommodates `thickness`. Fall back to offsetting the side walls with
                // side-only normals and trimming/capping the inner cavity at the exact offset Z plane(s).
                if thickness > 0.0 && inner_fac < -1e-9 {
                    if let Some(trimmed) = solidify_trimmed_z_caps(
                        mesh,
                        &keep_faces,
                        &v_disp,
                        thickness,
                        outer_fac,
                        inner_fac,
                        open_top,
                        op_id,
                    ) {
                        return Ok(trimmed);
                    }
                }
                return Err(format!(
                    "solidify thickness ({thickness}) inverts offset faces / self-intersects; reduce thickness"
                ));
            }
        }

        for ci in 0..k {
            let a = f.verts[ci];
            let b = f.verts[(ci + 1) % k];
            *dir_count.entry((a, b)).or_insert(0) += 1;

            // A rim can fold past the axis without flipping a face normal or
            // producing a detectable intersection. Check before welding changes
            // vertex IDs, but preserve the existing intersection error below.
            if !turned_inside_out && inner_fac != 0.0 {
                let orig = mesh.verts[b] - mesh.verts[a];
                let len_sq = orig.len_sq();
                let ia = inner_map[a].expect("kept-face vertex mapped to inner shell");
                let ib = inner_map[b].expect("kept-face vertex mapped to inner shell");
                turned_inside_out = len_sq >= 1e-18
                    && (out.verts[ib] - out.verts[ia]).dot(orig) < -1e-9 * len_sq;
            }
        }
    }

    // Bridge every naked boundary half-edge (a -> b where (b -> a) is absent) with a rim quad
    for (&(a, b), &cnt) in &dir_count {
        if cnt == 1 && !dir_count.contains_key(&(b, a)) {
            let oa = outer_map[a].expect("boundary vertex mapped to outer shell");
            let ob = outer_map[b].expect("boundary vertex mapped to outer shell");
            let ib = inner_map[b].expect("boundary vertex mapped to inner shell");
            let ia = inner_map[a].expect("boundary vertex mapped to inner shell");
            // Outer face uses (oa -> ob), inner reversed face uses (ib -> ia), so rim uses (ob -> oa -> ia -> ib)
            out.add_face(smallvec![ob, oa, ia, ib], op_id, Some("rim"));
        }
    }

    if has_pinched_face {
        let tol = (bb.size().len() * 1e-7).clamp(1e-9, 1e-6);
        out.weld_and_clean(tol);
    }

    out.ensure_outward_winding();
    if out.faces.len() <= 8_000 && crate::boolean::has_self_intersections(&out) {
        return Err(format!(
            "solidify thickness ({thickness}) produces a self-intersecting shell; reduce thickness"
        ));
    }
    if turned_inside_out {
        return Err(format!(
            "solidify thickness ({thickness}) turns the inner wall inside out. Reduce the thickness"
        ));
    }
    Ok(out)
}

/// Check whether two 2D segments `(a, b)` and `(c, d)` properly cross.
#[inline]
fn segs_intersect_2d(a: (f64, f64), b: (f64, f64), c: (f64, f64), d: (f64, f64)) -> bool {
    let orient = |p: (f64, f64), q: (f64, f64), r: (f64, f64)| -> f64 {
        (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0)
    };
    let o1 = orient(a, b, c);
    let o2 = orient(a, b, d);
    let o3 = orient(c, d, a);
    let o4 = orient(c, d, b);
    (o1 * o2 < 0.0) && (o3 * o4 < 0.0)
}

/// Returns `true` if a closed 2D polygon loop has any non-adjacent self-intersecting edges.
fn loop_self_intersects_2d(pts: &[(f64, f64)]) -> bool {
    let n = pts.len();
    if n < 4 {
        return false;
    }
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        for j in (i + 2)..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let c = pts[j];
            let d = pts[(j + 1) % n];
            if segs_intersect_2d(a, b, c, d) {
                return true;
            }
        }
    }
    false
}

/// Clip an open triangle mesh (with original face normals) against half-space `dir · p <= d_plane`
/// (with `dir = ±Z`), cap the resulting open loop(s) on `z = z_plane` with outward normal `+dir`,
/// and preserve the vertex-index map for untouched vertices (e.g. open-top rim vertices).
fn clip_and_cap_wall_z(
    wall: &PolyMesh,
    orig_normals: &[Vec3],
    orig_to_wall: &mut [Option<usize>],
    z_plane: f64,
    keep_above: bool,
    cap_mat_id: u16,
    op_id: u32,
) -> Option<(PolyMesh, Vec<Vec3>)> {
    let bb = wall.aabb();
    if !bb.is_valid() {
        return None;
    }
    let eps = (1e-6 * bb.size().len()).max(1e-10);
    let dir = if keep_above { -Vec3::Z } else { Vec3::Z };
    let sd: Vec<f64> = wall
        .verts
        .iter()
        .map(|v| if keep_above { z_plane - v.z } else { v.z - z_plane })
        .collect();

    let mut out = PolyMesh::new();
    out.materials = wall.materials.clone();
    let mut out_normals: Vec<Vec3> = Vec::with_capacity(wall.faces.len());
    let mut vert_map: Vec<Option<usize>> = vec![None; wall.verts.len()];
    let mut edge_cut: std::collections::BTreeMap<(usize, usize), usize> = std::collections::BTreeMap::new();

    let get_kept_v = |vi: usize, vert_map: &mut [Option<usize>], out: &mut PolyMesh| -> usize {
        if let Some(id) = vert_map[vi] {
            return id;
        }
        let mut p = wall.verts[vi];
        if sd[vi].abs() <= eps {
            p.z = z_plane;
        }
        let id = out.add_vert(p);
        vert_map[vi] = Some(id);
        id
    };
    let get_cut_v = |u: usize,
                     v: usize,
                     edge_cut: &mut std::collections::BTreeMap<(usize, usize), usize>,
                     vert_map: &mut [Option<usize>],
                     out: &mut PolyMesh| -> usize {
        if sd[u].abs() <= eps {
            return get_kept_v(u, vert_map, out);
        }
        if sd[v].abs() <= eps {
            return get_kept_v(v, vert_map, out);
        }
        let key = edge_key(u, v);
        if let Some(&id) = edge_cut.get(&key) {
            return id;
        }
        let (a, b) = if u < v { (u, v) } else { (v, u) };
        let t = (sd[a] / (sd[a] - sd[b])).clamp(0.0, 1.0);
        let mut p = wall.verts[a].lerp(wall.verts[b], t);
        p.z = z_plane;
        let id = out.add_vert(p);
        edge_cut.insert(key, id);
        id
    };

    for (fi, f) in wall.faces.iter().enumerate() {
        if f.verts.len() != 3 {
            continue;
        }
        let tri = [f.verts[0], f.verts[1], f.verts[2]];
        let orig_n = orig_normals[fi];
        let mat_id = f.mat_id;
        let emit = |out: &mut PolyMesh, out_normals: &mut Vec<Vec3>, a: usize, b: usize, c: usize| -> bool {
            if a == b || b == c || c == a {
                return true;
            }
            let n = (out.verts[b] - out.verts[a]).cross(out.verts[c] - out.verts[a]);
            let nl = n.len();
            if nl > 1e-14 && orig_n.len_sq() > 1e-12 && (n / nl).dot(orig_n) <= 1e-4 {
                return false;
            }
            let id = out.add_face(smallvec![a, b, c], op_id, None);
            out.faces[id].mat_id = mat_id;
            out_normals.push(orig_n);
            true
        };

        let kept = [sd[tri[0]] <= eps, sd[tri[1]] <= eps, sd[tri[2]] <= eps];
        let n_kept = kept.iter().filter(|&&k| k).count();
        match n_kept {
            0 => {}
            3 => {
                if sd[tri[0]] < -eps || sd[tri[1]] < -eps || sd[tri[2]] < -eps {
                    let a = get_kept_v(tri[0], &mut vert_map, &mut out);
                    let b = get_kept_v(tri[1], &mut vert_map, &mut out);
                    let c = get_kept_v(tri[2], &mut vert_map, &mut out);
                    if !emit(&mut out, &mut out_normals, a, b, c) {
                        return None;
                    }
                }
            }
            1 => {
                let k = if kept[0] { 0 } else if kept[1] { 1 } else { 2 };
                let a_orig = tri[k];
                let b_orig = tri[(k + 1) % 3];
                let c_orig = tri[(k + 2) % 3];
                if sd[a_orig] < -eps {
                    let a = get_kept_v(a_orig, &mut vert_map, &mut out);
                    let p_ab = get_cut_v(a_orig, b_orig, &mut edge_cut, &mut vert_map, &mut out);
                    let p_ac = get_cut_v(a_orig, c_orig, &mut edge_cut, &mut vert_map, &mut out);
                    if !emit(&mut out, &mut out_normals, a, p_ab, p_ac) {
                        return None;
                    }
                }
            }
            2 => {
                let c_pos = if !kept[0] { 0 } else if !kept[1] { 1 } else { 2 };
                let a_orig = tri[(c_pos + 1) % 3];
                let b_orig = tri[(c_pos + 2) % 3];
                let c_orig = tri[c_pos];
                if sd[a_orig].abs() <= eps && sd[b_orig].abs() <= eps {
                    continue;
                }
                let a = get_kept_v(a_orig, &mut vert_map, &mut out);
                let b = get_kept_v(b_orig, &mut vert_map, &mut out);
                let p_bc = get_cut_v(b_orig, c_orig, &mut edge_cut, &mut vert_map, &mut out);
                let p_ac = get_cut_v(a_orig, c_orig, &mut edge_cut, &mut vert_map, &mut out);
                if !emit(&mut out, &mut out_normals, a, b, p_bc) {
                    return None;
                }
                if !emit(&mut out, &mut out_normals, a, p_bc, p_ac) {
                    return None;
                }
            }
            _ => unreachable!(),
        }
    }

    if out.faces.is_empty() {
        return None;
    }

    for slot in orig_to_wall.iter_mut() {
        *slot = slot.and_then(|old_vi| vert_map[old_vi]);
    }

    let plane_tol = (2.0 * eps).max(1e-9);
    let mut directed: std::collections::BTreeMap<(usize, usize), usize> = std::collections::BTreeMap::new();
    for f in &out.faces {
        let n = f.verts.len();
        for i in 0..n {
            let u = f.verts[i];
            let v = f.verts[(i + 1) % n];
            *directed.entry((u, v)).or_insert(0) += 1;
        }
    }
    let mut next_map: std::collections::BTreeMap<usize, Vec<usize>> = std::collections::BTreeMap::new();
    let mut boundary_count = 0usize;
    for (&(u, v), &cnt) in &directed {
        let rev_cnt = directed.get(&(v, u)).copied().unwrap_or(0);
        if cnt > rev_cnt
            && (out.verts[u].z - z_plane).abs() <= plane_tol
            && (out.verts[v].z - z_plane).abs() <= plane_tol
        {
            if cnt - rev_cnt != 1 {
                return None;
            }
            next_map.entry(v).or_default().push(u);
            boundary_count += 1;
        }
    }
    if boundary_count < 3 {
        return None;
    }

    let bu = Vec3::X;
    let bv = dir.cross(bu);
    let proj2d = |vi: usize| -> (f64, f64) { (out.verts[vi].dot(bu), out.verts[vi].dot(bv)) };

    let mut loops: Vec<Vec<usize>> = Vec::new();
    while let Some((&start, nexts)) = next_map.iter().find(|(_, vs)| !vs.is_empty()) {
        let first_next = nexts[0];
        let mut loop_v = vec![start];
        if let Some(vs) = next_map.get_mut(&start) {
            vs.remove(0);
        }
        let mut prev = start;
        let mut cur = first_next;
        let mut guard = boundary_count + 2;
        while cur != start && guard > 0 {
            guard -= 1;
            loop_v.push(cur);
            let cands = next_map.get_mut(&cur)?;
            if cands.is_empty() {
                return None;
            }
            let pick = if cands.len() == 1 {
                0
            } else {
                let p_prev = proj2d(prev);
                let p_cur = proj2d(cur);
                let in_ang = (p_prev.1 - p_cur.1).atan2(p_prev.0 - p_cur.0);
                let mut best_i = 0usize;
                let mut best_ang = f64::INFINITY;
                for (ci, &nv) in cands.iter().enumerate() {
                    let pn = proj2d(nv);
                    let ang = (pn.1 - p_cur.1).atan2(pn.0 - p_cur.0);
                    let mut diff = ang - in_ang;
                    while diff <= 0.0 {
                        diff += std::f64::consts::TAU;
                    }
                    if diff < best_ang {
                        best_ang = diff;
                        best_i = ci;
                    }
                }
                best_i
            };
            let nxt = cands.remove(pick);
            prev = cur;
            cur = nxt;
        }
        if cur != start || loop_v.len() < 3 {
            return None;
        }
        loops.push(loop_v);
    }

    type OuterLoop2d = (Vec<(f64, f64)>, Vec<usize>, f64);
    let mut outers: Vec<OuterLoop2d> = Vec::new();
    let mut holes: Vec<crate::curves::HoleLoop2d> = Vec::new();
    for lv in loops {
        let pts: Vec<(f64, f64)> = lv.iter().map(|&vi| proj2d(vi)).collect();
        if loop_self_intersects_2d(&pts) {
            return None;
        }
        let area = crate::curves::poly_area_2d(&pts);
        if area > 1e-12 {
            outers.push((pts, lv, area));
        } else if area < -1e-12 {
            holes.push((pts, lv));
        }
    }
    if outers.is_empty() {
        return None;
    }

    let mut assigned_holes: Vec<Vec<crate::curves::HoleLoop2d>> = vec![Vec::new(); outers.len()];
    for (h_pts, h_idx) in holes {
        let probe = h_pts[0];
        let mut best_outer: Option<(usize, f64)> = None;
        for (oi, (o_pts, _, o_area)) in outers.iter().enumerate() {
            if crate::curves::pt_in_poly_2d(probe, o_pts)
                && best_outer.is_none_or(|(_, ba)| *o_area < ba)
            {
                best_outer = Some((oi, *o_area));
            }
        }
        let oi = best_outer?.0;
        assigned_holes[oi].push((h_pts, h_idx));
    }

    for ((o_pts, o_idx, _), o_holes) in outers.into_iter().zip(assigned_holes) {
        let cap_tris = crate::curves::triangulate_polygon_with_holes_2d(&o_pts, &o_idx, &o_holes);
        if cap_tris.is_empty() {
            return None;
        }
        for [a, b, c] in cap_tris {
            let fi = out.add_face(smallvec![a, b, c], op_id, None);
            out.faces[fi].mat_id = cap_mat_id;
            out_normals.push(dir);
        }
    }

    Some((out, out_normals))
}

/// Planar-trimmed cavity fallback for `solidify_mesh` on solids with flat Z bottom/top caps
/// meeting densely spaced side rings (where 1-to-1 vertex-miter offset folds the cap rim past
/// the adjacent side ring). Offsets side faces along side-only pseudonormals and trims/caps the
/// inner cavity at exact offset Z planes (`z_min + inward` / `z_max - inward`).
#[expect(
    clippy::too_many_arguments,
    reason = "internal solidify cap-trimming helper taking precomputed shell offsets"
)]
fn solidify_trimmed_z_caps(
    mesh: &PolyMesh,
    keep_faces: &[usize],
    outer_v_disp: &[Vec3],
    thickness: f64,
    outer_fac: f64,
    inner_fac: f64,
    open_top: bool,
    op_id: u32,
) -> Option<PolyMesh> {
    let bb = mesh.aabb();
    let z_tol = (1e-4 * bb.size().z).max(1e-9);
    let inward = thickness * (-inner_fac);
    if inward <= 1e-12 || inward >= bb.size().z - 2.0 * z_tol {
        return None;
    }

    let mut bot_faces: Vec<usize> = Vec::new();
    let mut top_faces: Vec<usize> = Vec::new();
    let mut side_faces: Vec<usize> = Vec::with_capacity(keep_faces.len());
    for &fi in keep_faces {
        let f = &mesh.faces[fi];
        let n = mesh.face_normal(fi);
        let z_avg = f.verts.iter().map(|&vi| mesh.verts[vi].z).sum::<f64>() / (f.verts.len().max(1) as f64);
        let all_bot = f.verts.iter().all(|&vi| (mesh.verts[vi].z - bb.min.z).abs() < z_tol);
        let all_top = f.verts.iter().all(|&vi| (mesh.verts[vi].z - bb.max.z).abs() < z_tol);
        if (n.z < -0.85 && (z_avg - bb.min.z).abs() < z_tol) || (n.len_sq() < 1e-12 && all_bot) {
            bot_faces.push(fi);
        } else if !open_top
            && ((n.z > 0.85 && (z_avg - bb.max.z).abs() < z_tol) || (n.len_sq() < 1e-12 && all_top))
        {
            top_faces.push(fi);
        } else {
            side_faces.push(fi);
        }
    }
    if side_faces.is_empty() || (bot_faces.is_empty() && top_faces.is_empty()) {
        return None;
    }

    let z_floor = if !bot_faces.is_empty() { Some(bb.min.z + inward) } else { None };
    let z_ceil = if !top_faces.is_empty() { Some(bb.max.z - inward) } else { None };
    if let (Some(zf), Some(zc)) = (z_floor, z_ceil) {
        if zf >= zc - 2.0 * z_tol {
            return None;
        }
    }

    let nv = mesh.verts.len();
    let mut v_norm = vec![Vec3::ZERO; nv];
    let mut v_face_normals: Vec<Vec<Vec3>> = vec![Vec::new(); nv];
    for &fi in &side_faces {
        let f = &mesh.faces[fi];
        let fnrm = mesh.face_normal(fi);
        if fnrm.len_sq() < 1e-12 {
            continue;
        }
        let k = f.verts.len();
        for ci in 0..k {
            let vi = f.verts[ci];
            let p = mesh.verts[vi];
            let prev = mesh.verts[f.verts[(ci + k - 1) % k]];
            let next = mesh.verts[f.verts[(ci + 1) % k]];
            let e1 = (prev - p).normalized();
            let e2 = (next - p).normalized();
            let ang = e1.dot(e2).clamp(-1.0, 1.0).acos().max(1e-4);
            v_norm[vi] += fnrm * ang;
            v_face_normals[vi].push(fnrm);
        }
    }
    let mut v_disp_side = vec![Vec3::ZERO; nv];
    for vi in 0..nv {
        let n = v_norm[vi].normalized();
        if n.len_sq() < 1e-12 {
            continue;
        }
        let mut min_dot = 1.0f64;
        for &fnrm in &v_face_normals[vi] {
            let d = n.dot(fnrm);
            if d > 0.1 {
                min_dot = min_dot.min(d);
            }
        }
        let miter = (1.0 / min_dot.max(0.45)).clamp(1.0, 2.2);
        v_disp_side[vi] = n * (thickness * miter);
    }

    let mut wall = PolyMesh::new();
    wall.materials = mesh.materials.clone();
    let mut orig_to_wall: Vec<Option<usize>> = vec![None; nv];
    let mut wall_orig_normals: Vec<Vec3> = Vec::with_capacity(side_faces.len() * 2);
    for &fi in &side_faces {
        let f = &mesh.faces[fi];
        let mat_id = f.mat_id;
        for [a, b, c] in mesh.triangulate_face(fi) {
            let orig_n = (mesh.verts[b] - mesh.verts[a])
                .cross(mesh.verts[c] - mesh.verts[a])
                .normalized();
            let mut tv = [0usize; 3];
            for (slot, &vi) in [a, b, c].iter().enumerate() {
                tv[slot] = match orig_to_wall[vi] {
                    Some(id) => id,
                    None => {
                        let p_in = mesh.verts[vi] + v_disp_side[vi] * inner_fac;
                        let id = wall.add_vert(p_in);
                        orig_to_wall[vi] = Some(id);
                        id
                    }
                };
            }
            let nfi = wall.add_face(smallvec![tv[0], tv[1], tv[2]], op_id, None);
            wall.faces[nfi].mat_id = mat_id;
            wall_orig_normals.push(orig_n);
        }
    }

    if let Some(zf) = z_floor {
        let bot_mat = mesh.faces[bot_faces[0]].mat_id;
        let (clipped, normals) =
            clip_and_cap_wall_z(&wall, &wall_orig_normals, &mut orig_to_wall, zf, true, bot_mat, op_id)?;
        wall = clipped;
        wall_orig_normals = normals;
    }
    if let Some(zc) = z_ceil {
        let top_mat = mesh.faces[top_faces[0]].mat_id;
        let (clipped, normals) =
            clip_and_cap_wall_z(&wall, &wall_orig_normals, &mut orig_to_wall, zc, false, top_mat, op_id)?;
        wall = clipped;
        let _ = normals;
    }

    let mut out = PolyMesh::new();
    out.materials = mesh.materials.clone();
    out.smooth_angle_deg = mesh.smooth_angle_deg;
    out.weighted_normals = mesh.weighted_normals;

    let mut outer_map: Vec<Option<usize>> = vec![None; nv];
    let mut dir_count: std::collections::BTreeMap<(usize, usize), usize> = std::collections::BTreeMap::new();
    for &fi in keep_faces {
        let f = &mesh.faces[fi];
        let k = f.verts.len();
        let mut ov: SmallVec<[usize; 4]> = SmallVec::with_capacity(k);
        for &vi in &f.verts {
            let oid = match outer_map[vi] {
                Some(id) => id,
                None => {
                    let p_out = mesh.verts[vi] + outer_v_disp[vi] * outer_fac;
                    let id = out.add_vert(p_out);
                    outer_map[vi] = Some(id);
                    id
                }
            };
            ov.push(oid);
        }
        let ofi = out.add_face(ov, op_id, Some("outer"));
        out.faces[ofi].mat_id = f.mat_id;
        for t in &f.tags {
            out.faces[ofi].add_tag(t.clone());
        }
        let orig_n = mesh.face_normal(fi);
        if orig_n.len_sq() > 1e-12 && out.face_normal(ofi).dot(orig_n) <= 1e-4 {
            return None;
        }
        for ci in 0..k {
            let a = f.verts[ci];
            let b = f.verts[(ci + 1) % k];
            *dir_count.entry((a, b)).or_insert(0) += 1;
        }
    }

    let inner_base = out.verts.len();
    for &v in &wall.verts {
        out.add_vert(v);
    }
    for f in &wall.faces {
        let mut iv: SmallVec<[usize; 4]> = f.verts.iter().map(|&vi| inner_base + vi).collect();
        iv.reverse();
        let ifi = out.add_face(iv, op_id, Some("cavity"));
        out.faces[ifi].mat_id = f.mat_id;
    }

    for (&(a, b), &cnt) in &dir_count {
        if cnt == 1 && !dir_count.contains_key(&(b, a)) {
            let oa = outer_map[a]?;
            let ob = outer_map[b]?;
            let ia = inner_base + orig_to_wall[a]?;
            let ib = inner_base + orig_to_wall[b]?;
            out.add_face(smallvec![ob, oa, ia, ib], op_id, Some("rim"));
        }
    }

    out.ensure_outward_winding();
    let inv = crate::MeshInvariants::compute(&out);
    if !inv.watertight
        || !inv.consistent_winding
        || inv.non_manifold_edges != 0
        || inv.boundary_edges != 0
        || inv.signed_volume <= 0.0
    {
        return None;
    }
    if crate::boolean::check_self_intersections(&out, 4_000_000) == crate::boolean::OverlapCheck::Overlap {
        return None;
    }
    Some(out)
}

/// x, y or z in either case, as mirror and align take it. Any other letter used to mean z.
fn check_axis(axis: char) -> Result<(), String> {
    match axis.to_ascii_lowercase() {
        'x' | 'y' | 'z' => Ok(()),
        _ => Err(format!("invalid deform axis '{axis}' (use x, y, z)")),
    }
}

/// Non-linear Simple Deform modifiers (`bend`, `twist`, `taper`) matching Blender's SimpleDeform math.
pub fn deform_simple(
    mesh: &PolyMesh,
    mode: &str,
    axis: char,
    angle_deg: f64,
    factor: f64,
    subdivs: usize,
    op_id: u32,
) -> Result<PolyMesh, String> {
    check_axis(axis)?;
    if mesh.faces.is_empty() {
        return Err("deform: empty mesh".into());
    }
    let m_low = mode.to_lowercase();
    let auto_steps = if subdivs > 0 {
        subdivs.clamp(2, 24)
    } else if m_low == "taper" {
        8
    } else {
        ((angle_deg.abs() / 12.0).ceil() as usize).clamp(8, 24)
    };

    // Subdivide along longitudinal axis for smooth curvature
    let mut out = subdivide_across_axis(mesh, axis, auto_steps, op_id);
    let bb = out.aabb();
    let c = bb.center();
    let sz = bb.size();

    let (min_t, span_t) = match axis {
        'x' | 'X' => (bb.min.x, sz.x.max(1e-6)),
        'y' | 'Y' => (bb.min.y, sz.y.max(1e-6)),
        _ => (bb.min.z, sz.z.max(1e-6)),
    };

    match m_low.as_str() {
        "twist" => {
            let total_rad = angle_deg.to_radians();
            for v in &mut out.verts {
                let rel = *v - c;
                let u = match axis {
                    'x' | 'X' => (v.x - min_t) / span_t - 0.5,
                    'y' | 'Y' => (v.y - min_t) / span_t - 0.5,
                    _ => (v.z - min_t) / span_t - 0.5,
                };
                let (s, cs) = (u * total_rad).sin_cos();
                *v = match axis {
                    'x' | 'X' => Vec3::new(v.x, c.y + rel.y * cs - rel.z * s, c.z + rel.y * s + rel.z * cs),
                    'y' | 'Y' => Vec3::new(c.x + rel.x * cs + rel.z * s, v.y, c.z - rel.x * s + rel.z * cs),
                    _ => Vec3::new(c.x + rel.x * cs - rel.y * s, c.y + rel.x * s + rel.y * cs, v.z),
                };
            }
        }
        "taper" => {
            let k = factor.clamp(-0.95, 4.0);
            for v in &mut out.verts {
                let rel = *v - c;
                let u = match axis {
                    'x' | 'X' => (v.x - min_t) / span_t,
                    'y' | 'Y' => (v.y - min_t) / span_t,
                    _ => (v.z - min_t) / span_t,
                };
                let sc = (1.0 + k * u).max(0.05);
                *v = match axis {
                    'x' | 'X' => Vec3::new(v.x, c.y + rel.y * sc, c.z + rel.z * sc),
                    'y' | 'Y' => Vec3::new(c.x + rel.x * sc, v.y, c.z + rel.z * sc),
                    _ => Vec3::new(c.x + rel.x * sc, c.y + rel.y * sc, v.z),
                };
            }
        }
        "bend" => {
            let total_rad = angle_deg.to_radians();
            if total_rad.abs() > 1e-5 {
                // Arc radius R = L / theta so arc length along neutral center axis is preserved!
                let radius = span_t / total_rad;
                for v in &mut out.verts {
                    let rel = *v - c;
                    match axis {
                        // Bend along X (curving toward +Z)
                        'x' | 'X' => {
                            let theta = rel.x / radius;
                            let r = radius - rel.z;
                            let (s, cs) = theta.sin_cos();
                            *v = Vec3::new(c.x + r * s, v.y, c.z + radius - r * cs);
                        }
                        // Bend along Y (curving toward +Z)
                        'y' | 'Y' => {
                            let theta = rel.y / radius;
                            let r = radius - rel.z;
                            let (s, cs) = theta.sin_cos();
                            *v = Vec3::new(v.x, c.y + r * s, c.z + radius - r * cs);
                        }
                        // Bend along Z (curving toward +X)
                        _ => {
                            let theta = rel.z / radius;
                            let r = radius - rel.x;
                            let (s, cs) = theta.sin_cos();
                            *v = Vec3::new(c.x + radius - r * cs, v.y, c.z + r * s);
                        }
                    }
                }
            }
        }
        other => return Err(format!("deform: unknown mode '{other}' (expected bend|twist|taper|curve|lattice)")),
    }

    out.ensure_outward_winding();
    Ok(out)
}

/// Deform a mesh smoothly along a 3D polyline/curve using twist-free parallel transport frames.
pub fn deform_curve(
    mesh: &PolyMesh,
    path: &[Vec3],
    axis: char,
    op_id: u32,
) -> Result<PolyMesh, String> {
    check_axis(axis)?;
    if path.len() < 2 {
        return Err("deform_curve requires at least 2 path points".into());
    }
    if path.len() > 256 {
        return Err("deform_curve exceeds 256 path points".into());
    }
    let mut out = subdivide_across_axis(mesh, axis, path.len().clamp(8, 24), op_id);
    let bb = out.aabb();
    let c = bb.center();
    let sz = bb.size();

    // Arc-length parameterization of path
    let mut cum = vec![0.0f64; path.len()];
    for i in 1..path.len() {
        cum[i] = cum[i - 1] + (path[i] - path[i - 1]).len();
    }
    let total_len = *cum.last().unwrap_or(&0.0);
    if total_len < 1e-6 {
        return Err("deform_curve path has zero length".into());
    }

    // Build parallel-transport frames (T, N, B) along path
    let n = path.len();
    let mut tangents = Vec::with_capacity(n);
    for i in 0..n {
        let t = if i == 0 {
            path[1] - path[0]
        } else if i == n - 1 {
            path[n - 1] - path[n - 2]
        } else {
            path[i + 1] - path[i - 1]
        };
        tangents.push(t.normalized());
    }
    let mut normals = Vec::with_capacity(n);
    let mut binormals = Vec::with_capacity(n);
    let mut cur_n = if tangents[0].z.abs() < 0.9 {
        tangents[0].cross(Vec3::Z).normalized()
    } else {
        tangents[0].cross(Vec3::Y).normalized()
    };
    let mut cur_b = tangents[0].cross(cur_n).normalized();
    normals.push(cur_n);
    binormals.push(cur_b);
    for i in 1..n {
        let ax = tangents[i - 1].cross(tangents[i]);
        let sa = ax.len();
        if sa > 1e-9 {
            let k = ax / sa;
            let ang = sa.atan2(tangents[i - 1].dot(tangents[i]).clamp(-1.0, 1.0));
            let (s, cs) = ang.sin_cos();
            cur_n = (cur_n * cs + k.cross(cur_n) * s + k * (k.dot(cur_n) * (1.0 - cs))).normalized();
            cur_b = tangents[i].cross(cur_n).normalized();
        }
        normals.push(cur_n);
        binormals.push(cur_b);
    }

    let (min_t, span_t) = match axis {
        'x' | 'X' => (bb.min.x, sz.x.max(1e-6)),
        'y' | 'Y' => (bb.min.y, sz.y.max(1e-6)),
        _ => (bb.min.z, sz.z.max(1e-6)),
    };

    for v in &mut out.verts {
        let (u, lx, ly) = match axis {
            'x' | 'X' => ((v.x - min_t) / span_t, v.y - c.y, v.z - c.z),
            'y' | 'Y' => ((v.y - min_t) / span_t, v.x - c.x, v.z - c.z),
            _ => ((v.z - min_t) / span_t, v.x - c.x, v.y - c.y),
        };
        let target_s = u.clamp(0.0, 1.0) * total_len;
        let idx = cum.partition_point(|&s| s < target_s).saturating_sub(1).min(n - 2);
        let seg_l = (cum[idx + 1] - cum[idx]).max(1e-9);
        let frac = ((target_s - cum[idx]) / seg_l).clamp(0.0, 1.0);
        let p = path[idx] * (1.0 - frac) + path[idx + 1] * frac;
        let nn = (normals[idx] * (1.0 - frac) + normals[idx + 1] * frac).normalized();
        let nb = (binormals[idx] * (1.0 - frac) + binormals[idx + 1] * frac).normalized();
        *v = p + nn * lx + nb * ly;
    }

    out.ensure_outward_winding();
    Ok(out)
}

/// Trilinear 3D Free-Form Deformation (FFD Lattice) mapping the mesh AABB into 8 deformed corner points:
/// order: `[000, 100, 010, 110, 001, 101, 011, 111]` in `(x, y, z)` bit order.
pub fn deform_lattice(mesh: &PolyMesh, corners: &[Vec3; 8], op_id: u32) -> Result<PolyMesh, String> {
    if mesh.faces.is_empty() {
        return Err("lattice: empty mesh".into());
    }
    let mut out = subdivide_for_deform(mesh, 'z', 6, op_id);
    let bb = out.aabb();
    let sz = bb.size();
    let sx = sz.x.max(1e-6);
    let sy = sz.y.max(1e-6);
    let sz_l = sz.z.max(1e-6);

    for v in &mut out.verts {
        let u = ((v.x - bb.min.x) / sx).clamp(0.0, 1.0);
        let w = ((v.y - bb.min.y) / sy).clamp(0.0, 1.0);
        let t = ((v.z - bb.min.z) / sz_l).clamp(0.0, 1.0);
        let c00 = corners[0] * (1.0 - u) + corners[1] * u;
        let c10 = corners[2] * (1.0 - u) + corners[3] * u;
        let c01 = corners[4] * (1.0 - u) + corners[5] * u;
        let c11 = corners[6] * (1.0 - u) + corners[7] * u;
        let c0 = c00 * (1.0 - w) + c10 * w;
        let c1 = c01 * (1.0 - w) + c11 * w;
        *v = c0 * (1.0 - t) + c1 * t;
    }
    out.ensure_outward_winding();
    Ok(out)
}

/// Displace mesh vertices using deterministic 3D fBM noise.
///
/// When `z_only` is `true`, vertices are offset along `+Z` (`Vec3::new(0.0, 0.0, 1.0)`).
/// Otherwise, each vertex is offset along its averaged unit vertex normal (falling back
/// to `(0, 0, 1)` when degenerate). Preserves all faces, UVs, materials, smooth angle,
/// and pivot.
pub fn displace_noise(
    mesh: &PolyMesh,
    scale: f64,
    strength: f64,
    octaves: u32,
    seed: u32,
    z_only: bool,
) -> PolyMesh {
    let mut out = mesh.clone();
    if strength == 0.0 || !strength.is_finite() || !scale.is_finite() {
        return out;
    }

    let dirs: Vec<Vec3> = if z_only {
        vec![Vec3::new(0.0, 0.0, 1.0); out.verts.len()]
    } else {
        let mut accum = vec![Vec3::ZERO; out.verts.len()];
        for (fi, f) in out.faces.iter().enumerate() {
            let fnrm = out.face_normal(fi);
            for &vi in &f.verts {
                if let Some(acc) = accum.get_mut(vi) {
                    *acc += fnrm;
                }
            }
        }
        accum
            .into_iter()
            .map(|n| {
                let unit = n.normalized();
                if unit.len_sq() > 0.5 {
                    unit
                } else {
                    Vec3::new(0.0, 0.0, 1.0)
                }
            })
            .collect()
    };

    let oct = octaves.clamp(1, 8);
    for (v, dir) in out.verts.iter_mut().zip(dirs.into_iter()) {
        let p = [(v.x * scale) as f32, (v.y * scale) as f32, (v.z * scale) as f32];
        let n = sculta_tex::noise::fbm(seed, p, oct, 2.0, 0.5) as f64;
        *v += dir * (n * strength);
    }

    out
}

/// Displace mesh vertices using an RGBA8 heightmap image (luminance `0.299 R + 0.587 G + 0.114 B`
/// normalized to `[0, 1]`).
///
/// - `use_spherical_uv`: if `true`, samples equirectangular spherical coordinates from each vertex
///   relative to the mesh AABB center (`u = 0.5 + atan2(dy, dx)/(2*PI)`, `v = 0.5 - asin(dz)/PI`);
///   if `false`, uses the vertex's incident face UV (falling back to normalized XY over AABB).
/// - `z_only`: if `true`, offsets along `+Z`; otherwise along smooth vertex normal.
/// - `weight_mask`: optional per-vertex `[0, 1]` multiplier (ignored for out-of-range indices).
#[allow(clippy::too_many_arguments)]
pub fn displace_heightmap(
    mesh: &PolyMesh,
    rgba: &[u8],
    width: usize,
    height: usize,
    strength: f64,
    mid_level: f64,
    use_spherical_uv: bool,
    z_only: bool,
    weight_mask: Option<&[f32]>,
    op_id: u32,
) -> Result<PolyMesh, String> {
    let _ = op_id;
    if width == 0 || height == 0 {
        return Err(format!(
            "heightmap dimensions must be > 0 (got {width}x{height})"
        ));
    }
    let expected_len = width.saturating_mul(height).saturating_mul(4);
    if rgba.len() != expected_len {
        return Err(format!(
            "heightmap RGBA buffer length mismatch: expected {expected_len}, got {}",
            rgba.len()
        ));
    }
    if !strength.is_finite() {
        return Err(format!("heightmap strength must be finite (got {strength})"));
    }
    if !mid_level.is_finite() {
        return Err(format!(
            "heightmap mid_level must be finite (got {mid_level})"
        ));
    }
    if mesh.verts.is_empty() {
        return Err("cannot displace empty mesh".to_string());
    }

    let mut out = mesh.clone();

    let v_normals: Vec<Vec3> = if z_only {
        Vec::new()
    } else {
        let (flat_normals, face_offsets) = out.compute_corner_normals_flat();
        let mut accum = vec![Vec3::ZERO; out.verts.len()];
        for (fi, f) in out.faces.iter().enumerate() {
            let base = face_offsets[fi];
            for (ci, &vi) in f.verts.iter().enumerate() {
                if let Some(acc) = accum.get_mut(vi) {
                    *acc += flat_normals[base + ci];
                }
            }
        }
        accum
            .into_iter()
            .map(|n| {
                if n.len_sq() > 1e-18 {
                    n.normalized()
                } else {
                    Vec3::Z
                }
            })
            .collect()
    };

    let mut vert_uv: Vec<Option<[f32; 2]>> = vec![None; out.verts.len()];
    if !use_spherical_uv {
        for f in &out.faces {
            if f.uvs.len() == f.verts.len() {
                for (&vi, &uv) in f.verts.iter().zip(f.uvs.iter()) {
                    if let Some(slot) = vert_uv.get_mut(vi) {
                        if slot.is_none() {
                            *slot = Some(uv);
                        }
                    }
                }
            }
        }
    }

    let bb = out.aabb();
    let center = bb.center();
    let size = bb.size();

    let sample_luma = |u: f64, v: f64| -> f64 {
        let u = if use_spherical_uv {
            u.rem_euclid(1.0)
        } else {
            u.clamp(0.0, 1.0)
        };
        let v = v.clamp(0.0, 1.0);
        let fx = u * (width as f64 - 1.0).max(0.0);
        let fy = v * (height as f64 - 1.0).max(0.0);
        let x0 = (fx.floor() as usize).min(width - 1);
        let x1 = if use_spherical_uv {
            (x0 + 1) % width
        } else {
            (x0 + 1).min(width - 1)
        };
        let y0 = (fy.floor() as usize).min(height - 1);
        let y1 = (y0 + 1).min(height - 1);
        let tx = fx - x0 as f64;
        let ty = fy - y0 as f64;
        let px = |x: usize, y: usize| -> f64 {
            let idx = (y * width + x) * 4;
            let r = rgba[idx] as f64;
            let g = rgba[idx + 1] as f64;
            let b = rgba[idx + 2] as f64;
            (0.299 * r + 0.587 * g + 0.114 * b) / 255.0
        };
        let c00 = px(x0, y0);
        let c10 = px(x1, y0);
        let c01 = px(x0, y1);
        let c11 = px(x1, y1);
        let c0 = c00 * (1.0 - tx) + c10 * tx;
        let c1 = c01 * (1.0 - tx) + c11 * tx;
        c0 * (1.0 - ty) + c1 * ty
    };

    for vi in 0..out.verts.len() {
        let p = out.verts[vi];
        let (u, v) = if use_spherical_uv {
            let rel = p - center;
            let len = rel.len();
            let (dx, dy, dz) = if len > 1e-12 {
                (rel.x / len, rel.y / len, rel.z / len)
            } else {
                (1.0, 0.0, 0.0)
            };
            let u = 0.5 + dy.atan2(dx) / (2.0 * std::f64::consts::PI);
            let v = 0.5 - dz.clamp(-1.0, 1.0).asin() / std::f64::consts::PI;
            (u, v)
        } else if let Some(uv) = vert_uv[vi] {
            (uv[0] as f64, uv[1] as f64)
        } else {
            let u = if size.x > 1e-12 {
                (p.x - bb.min.x) / size.x
            } else {
                0.5
            };
            let v = if size.y > 1e-12 {
                (p.y - bb.min.y) / size.y
            } else {
                0.5
            };
            (u, v)
        };

        let l = sample_luma(u, v);
        let w_mul = weight_mask
            .and_then(|m| m.get(vi))
            .map(|&val| {
                if val.is_finite() {
                    val.clamp(0.0, 1.0) as f64
                } else {
                    0.0
                }
            })
            .unwrap_or(1.0);
        let delta = (l - mid_level) * strength * w_mul;
        let dir = if z_only { Vec3::Z } else { v_normals[vi] };
        out.verts[vi] += dir * delta;
    }

    Ok(out)
}

/// Decode PNG or JPEG bytes and apply [`displace_heightmap`].
#[allow(clippy::too_many_arguments)]
pub fn displace_heightmap_bytes(
    mesh: &PolyMesh,
    image_bytes: &[u8],
    strength: f64,
    mid_level: f64,
    use_spherical_uv: bool,
    z_only: bool,
    weight_mask: Option<&[f32]>,
    op_id: u32,
) -> Result<PolyMesh, String> {
    const MAX_PIXELS: u64 = 64_000_000;
    let img = if image_bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        sculta_tex::png::decode_png(image_bytes, MAX_PIXELS)
            .map_err(|e| format!("displace_heightmap: PNG decode failed: {e:?}"))?
    } else if image_bytes.starts_with(&[0xFF, 0xD8]) {
        sculta_tex::jpeg::decode_jpeg(image_bytes, MAX_PIXELS)
            .map_err(|e| format!("displace_heightmap: JPEG decode failed: {e:?}"))?
    } else {
        return Err("displace_heightmap: unsupported image format (expected PNG or JPEG)".into());
    };
    displace_heightmap(
        mesh,
        &img.data,
        img.width as usize,
        img.height as usize,
        strength,
        mid_level,
        use_spherical_uv,
        z_only,
        weight_mask,
        op_id,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primitives::make_cylinder;

    #[test]
    fn bent_cylinder_normals_have_no_stripes() {
        let segs = 32usize;
        let cyl = make_cylinder(0.3, 4.0, segs, 1);
        let bent = deform_simple(&cyl, "bend", 'z', 45.0, 0.0, 12, 2).unwrap();
        let corner_normals = bent.compute_corner_normals();
        // Accumulate smooth per-vertex normals for side faces (skip flat end caps).
        let mut vnorm = vec![Vec3::ZERO; bent.verts.len()];
        let mut vcount = vec![0usize; bent.verts.len()];
        for (fi, f) in bent.faces.iter().enumerate() {
            if bent.face_normal(fi).z.abs() > 0.85 {
                continue;
            }
            for (ci, &vi) in f.verts.iter().enumerate() {
                vnorm[vi] += corner_normals[fi][ci];
                vcount[vi] += 1;
            }
        }
        // Group side vertices by ring (rounded distance to original axis via closest height? Use
        // actual bent rings: check vertices with the same original ring count == segs).
        // `subdivide_across_axis` keeps each horizontal cut ring of `segs` vertices consecutive
        // in `bent.verts` or clustered by cross-section plane. Collect rings by binning side
        // vertices that share an edge forming a closed loop of length `segs` with near-uniform angles.
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); bent.verts.len()];
        for (fi, f) in bent.faces.iter().enumerate() {
            if bent.face_normal(fi).z.abs() > 0.85 {
                continue;
            }
            for i in 0..f.verts.len() {
                let a = f.verts[i];
                let b = f.verts[(i + 1) % f.verts.len()];
                if !adj[a].contains(&b) {
                    adj[a].push(b);
                }
                if !adj[b].contains(&a) {
                    adj[b].push(a);
                }
            }
        }
        let mut checked = 0usize;
        for (vi, &c) in vcount.iter().enumerate() {
            if c == 0 {
                continue;
            }
            let n = vnorm[vi].normalized();
            for &nb in &adj[vi] {
                if vcount[nb] == 0 {
                    continue;
                }
                let nn = vnorm[nb].normalized();
                // Side edge along the ring has length ~ 2*pi*0.3/32 ~ 0.059; longitudinal edges are longer (~0.33).
                let elen = (bent.verts[nb] - bent.verts[vi]).len();
                if elen > 0.12 {
                    continue;
                }
                let ang_deg = n.dot(nn).clamp(-1.0, 1.0).acos().to_degrees();
                // Expected angle between adjacent vertices on a 32-seg ring is 360/32 = 11.25 deg.
                assert!(
                    (ang_deg - 11.25).abs() <= 12.0,
                    "adjacent ring vertex angle {ang_deg:.2} deg differs by > 12 deg from 11.25 deg"
                );
                checked += 1;
            }
        }
        assert!(checked > 0, "expected to check adjacent ring vertex pairs");
    }

    #[test]
    fn displace_heightmap_uv_and_spherical() {
        use crate::primitives::{make_plane, make_sphere};

        // 4x2 synthetic heightmap: left half black (0), right half white (255).
        let w = 4usize;
        let h = 2usize;
        let mut rgba = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let c = if x >= w / 2 { 255u8 } else { 0u8 };
                let idx = (y * w + x) * 4;
                rgba[idx] = c;
                rgba[idx + 1] = c;
                rgba[idx + 2] = c;
                rgba[idx + 3] = 255;
            }
        }

        // Planar XY plane with z_only = true (falls back to normalized XY over AABB).
        let plane = make_plane(2.0, 2.0, 4, 4, 1).unwrap();
        let disp_plane =
            displace_heightmap(&plane, &rgba, w, h, 1.0, 0.5, false, true, None, 2).unwrap();
        let mut saw_bright = false;
        let mut saw_dark = false;
        for (orig, disp) in plane.verts.iter().zip(disp_plane.verts.iter()) {
            if orig.x > 0.5 {
                assert!(
                    disp.z > orig.z + 0.2,
                    "expected bright plane vert to move +Z: orig={orig:?}, disp={disp:?}"
                );
                saw_bright = true;
            } else if orig.x < -0.5 {
                assert!(
                    disp.z < orig.z - 0.2,
                    "expected dark plane vert to move -Z: orig={orig:?}, disp={disp:?}"
                );
                saw_dark = true;
            }
        }
        assert!(saw_bright && saw_dark);

        // Sphere with equirectangular spherical sampling along smooth normals.
        let sphere = make_sphere(1.0, 16, 12, 1);
        let disp_sphere =
            displace_heightmap(&sphere, &rgba, w, h, 0.5, 0.5, true, false, None, 2).unwrap();
        let mut saw_out = false;
        let mut saw_in = false;
        for (orig, disp) in sphere.verts.iter().zip(disp_sphere.verts.iter()) {
            if orig.y > 0.5 {
                assert!(
                    disp.len() > orig.len() + 0.05,
                    "expected bright sphere vert to move outward: orig={orig:?}, disp={disp:?}"
                );
                saw_out = true;
            } else if orig.y < -0.5 {
                assert!(
                    disp.len() < orig.len() - 0.05,
                    "expected dark sphere vert to move inward: orig={orig:?}, disp={disp:?}"
                );
                saw_in = true;
            }
        }
        assert!(saw_out && saw_in);
    }

    #[test]
    fn displace_heightmap_respects_weight_mask() {
        use crate::primitives::make_plane;

        let plane = make_plane(2.0, 2.0, 4, 4, 1).unwrap();
        let w = 2usize;
        let h = 2usize;
        let rgba = vec![255u8; w * h * 4];
        let half = plane.verts.len() / 2;
        let mask: Vec<f32> = (0..plane.verts.len())
            .map(|i| if i < half { 0.0 } else { 1.0 })
            .collect();

        let disp =
            displace_heightmap(&plane, &rgba, w, h, 1.0, 0.0, false, true, Some(&mask), 2).unwrap();
        for (i, (orig, moved)) in plane.verts.iter().zip(disp.verts.iter()).enumerate() {
            if i < half {
                assert!(
                    (*moved - *orig).len() < 1e-12,
                    "masked-0 vertex {i} moved: orig={orig:?}, moved={moved:?}"
                );
            } else {
                assert!(
                    ((moved.z - orig.z) - 1.0).abs() < 1e-9,
                    "masked-1 vertex {i} expected +1.0 Z delta: orig={orig:?}, moved={moved:?}"
                );
            }
        }
    }
}
