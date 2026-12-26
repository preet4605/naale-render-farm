//! Three real, indexed solids in native millimetres. A ribbon's control cage interpolates
//! through every guide. After authoring, a named edit is an absolute displacement of an
//! immutable, explicit footprint: it does not resample a guide, loft or neighbouring part.
use sculta_core::boolean::{check_self_intersections, OverlapCheck, SELF_INTERSECTION_BUDGET};
use sculta_core::math::{Aabb, Vec3};
use sculta_core::primitives::{make_loft_ext, make_torus, validate_torus_radii};
use sculta_core::{MeshInvariants, PolyMesh};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;

const MAX_COORD_MM: f64 = 100_000.0;
const MIN_RADIUS_MM: f64 = 1.0e-5;
const MAX_VERTICES: usize = 65_536;
const MAX_TRIANGLES: usize = 2 * MAX_VERTICES;
const MAX_WRITABLE: usize = 10_000;
const MAX_FEATURES: usize = 32;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct PartSpec {
    pub id: String,
    pub shape: Shape,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Shape {
    Loft {
        u: [f64; 3],
        v: [f64; 3],
        segments: usize,
        sections: Vec<LoftSection>,
    },
    Ribbon {
        width_axis: [f64; 3],
        samples: usize,
        segments: usize,
        sections: Vec<RibbonSection>,
        /// Trim the exterior crown by the plane n·(p−center) = thickness·cos(angle).
        /// Set at least radius_cols·360/segments to seat both fixed shoulders of
        /// a groove centered at col=0. Zero retains the round profile byte-for-byte.
        #[serde(default, skip_serializing_if = "is_zero")]
        crown_flat_deg: f64,
        #[serde(default)]
        grooves: Vec<Groove>,
    },
    Ring {
        center_mm: [f64; 3],
        u: [f64; 3],
        v: [f64; 3],
        radius_mm: f64,
        tube_mm: f64,
        segments: usize,
        sides: usize,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct LoftSection {
    pub center_mm: [f64; 3],
    pub radii_mm: [f64; 2],
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct RibbonSection {
    pub center_mm: [f64; 3],
    pub width_mm: f64,
    pub thickness_mm: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Groove {
    pub id: String,
    pub start_row: usize,
    pub end_row: usize,
    pub center_col: usize,
    pub radius_cols: usize,
    pub depth_mm: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct MeshPart {
    pub id: String,
    pub vertices_mm: Vec<[f64; 3]>,
    pub triangles: Vec<[u32; 3]>,
    pub features: Vec<FeatureStencil>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct FeatureStencil {
    pub id: String,
    pub depth_mm: f64,
    pub max_depth_mm: f64,
    pub weights: Vec<StencilVertex>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct StencilVertex {
    pub vertex: u32,
    pub rest_mm: [f64; 3],
    pub normal: [f64; 3],
    pub weight: f64,
}

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}

fn check_point(p: [f64; 3]) -> Result<Vec3, String> {
    if p.iter().all(|v| v.is_finite() && v.abs() <= MAX_COORD_MM) {
        Ok(Vec3::from_array(p))
    } else {
        Err("non-finite or out-of-range millimetre coordinate".into())
    }
}

fn radius(r: f64) -> Result<(), String> {
    if r.is_finite() && (MIN_RADIUS_MM..=MAX_COORD_MM).contains(&r) {
        Ok(())
    } else {
        Err("radius must be positive, finite and within model bounds".into())
    }
}

fn unit(p: Vec3, what: &str) -> Result<Vec3, String> {
    let len = p.len();
    if len.is_finite() && len > 1e-7 {
        Ok(p / len)
    } else {
        Err(format!("degenerate {what}"))
    }
}

#[derive(Clone, Copy)]
struct Basis {
    u: Vec3,
    v: Vec3,
    n: Vec3,
}

fn basis(u: [f64; 3], v: [f64; 3]) -> Result<Basis, String> {
    let u = unit(Vec3::from_array(u), "plane u")?;
    let v = unit(Vec3::from_array(v), "plane v")?;
    let v = unit(v - u * v.dot(u), "plane: parallel axes")?;
    Ok(Basis {
        u,
        v,
        n: u.cross(v),
    })
}

fn empty_part(id: &str) -> MeshPart {
    MeshPart {
        id: id.to_owned(),
        vertices_mm: vec![],
        triangles: vec![],
        features: vec![],
    }
}

fn world_part(id: &str, mesh: &PolyMesh, origin: Vec3, b: Basis) -> Result<MeshPart, String> {
    if mesh.verts.len() < 4 || mesh.verts.len() > MAX_VERTICES {
        return Err("empty or oversized native solid".into());
    }
    let mut part = empty_part(id);
    part.vertices_mm = mesh
        .verts
        .iter()
        .map(|p| (origin + b.u * p.x + b.v * p.y + b.n * p.z).to_array())
        .collect();
    for (i, face) in mesh.faces.iter().enumerate() {
        let tris = mesh.triangulate_face(i);
        if tris.len() + 2 != face.verts.len() {
            return Err("native face did not triangulate completely".into());
        }
        for t in tris {
            part.triangles.push(t.map(|idx| idx as u32));
        }
    }
    Ok(part)
}

fn loft(
    id: &str,
    u: [f64; 3],
    v: [f64; 3],
    segments: usize,
    sections: &[LoftSection],
) -> Result<MeshPart, String> {
    if !(3..=128).contains(&segments) || !(2..=256).contains(&sections.len()) {
        return Err("loft needs 2..256 sections and 3..128 angular segments".into());
    }
    let b = basis(u, v)?;
    let origin = check_point(sections[0].center_mm)?;
    let mut profiles = Vec::with_capacity(sections.len());
    let mut previous = None;
    let mut direction = 0.0;
    let mut plain = true;
    for (i, s) in sections.iter().enumerate() {
        let [ru, rv] = s.radii_mm;
        let c = check_point(s.center_mm)? - origin;
        let h = c.dot(b.n);
        if let Some(prev) = previous {
            let step: f64 = h - prev;
            if step.abs() <= 1e-6 || direction * step < 0.0 {
                plain = false;
            }
            direction = step.signum();
        }
        previous = Some(h);
        if ru == 0.0 && rv == 0.0 && (i == 0 || i + 1 == sections.len()) {
            // A real welded pole, not a zero-radius ring of coincident vertices.
            plain = false;
            profiles.push((h, Vec::new()));
        } else {
            radius(ru)?;
            radius(rv)?;
            let (cu, cv) = (c.dot(b.u), c.dot(b.v));
            let ring = (0..segments)
                .map(|j| {
                    let (sin, cos) = (TAU * j as f64 / segments as f64).sin_cos();
                    (cu + ru * cos, cv + rv * sin)
                })
                .collect();
            profiles.push((h, ring));
        }
    }
    if plain {
        // Native exact loft is appropriate only if its height sort preserves adjacency.
        let mesh = make_loft_ext(&profiles, 0, 0.0, false, 0)?;
        return world_part(id, &mesh, origin, b);
    }
    // Sculpted concave lips and eye wells may return towards their backing plane.
    // Keep the authored section ORDER, even on a coplanar inset/shoulder.
    let mut m = empty_part(id);
    let mut offsets = Vec::with_capacity(sections.len());
    for ((h, ring), section) in profiles.iter().zip(sections) {
        let offset = m.vertices_mm.len() as u32;
        offsets.push(offset);
        if ring.is_empty() {
            m.vertices_mm.push(section.center_mm);
        } else {
            for &(x, y) in ring {
                m.vertices_mm
                    .push((origin + b.u * x + b.v * y + b.n * (*h)).to_array());
            }
        }
    }
    for i in 0..(sections.len() - 1) {
        let (a, b) = (offsets[i], offsets[i + 1]);
        let (pole_a, pole_b) = (profiles[i].1.is_empty(), profiles[i + 1].1.is_empty());
        if pole_a && pole_b {
            return Err("loft requires at least one positive ring between end poles".into());
        }
        for j in 0..segments {
            let (x, y) = (j as u32, ((j + 1) % segments) as u32);
            if pole_a {
                m.triangles.push([a, b + y, b + x]);
            } else if pole_b {
                m.triangles.push([a + x, a + y, b]);
            } else {
                m.triangles
                    .extend([[a + x, a + y, b + y], [a + x, b + y, b + x]]);
            }
        }
    }
    for i in [0, sections.len() - 1] {
        if profiles[i].1.is_empty() {
            continue;
        }
        let c = m.vertices_mm.len() as u32;
        m.vertices_mm.push(sections[i].center_mm);
        for j in 0..segments {
            let (x, y) = (
                offsets[i] + j as u32,
                offsets[i] + ((j + 1) % segments) as u32,
            );
            m.triangles.push(if i == 0 { [c, y, x] } else { [c, x, y] });
        }
    }
    let vol_six: f64 = m
        .triangles
        .iter()
        .map(|t| {
            let [p, q, r] = t.map(|i| Vec3::from_array(m.vertices_mm[i as usize]) - origin);
            p.dot(q.cross(r))
        })
        .sum();
    if vol_six < 0.0 {
        for triangle in &mut m.triangles {
            triangle.swap(1, 2);
        }
    }
    Ok(m)
}

#[derive(Clone, Copy)]
struct Row {
    c: Vec3,
    w: Vec3,
    n: Vec3,
    width: f64,
    thickness: f64,
}

fn ribbon_rows(
    axis: [f64; 3],
    samples: usize,
    sections: &[RibbonSection],
) -> Result<Vec<Row>, String> {
    if !(2..=256).contains(&sections.len()) || !(sections.len()..=4096).contains(&samples) {
        return Err(
            "ribbon needs 2..256 guides and at least one row per guide (at most 4096)".into(),
        );
    }
    let axis = unit(Vec3::from_array(axis), "ribbon width axis")?;
    let mut points = Vec::with_capacity(sections.len());
    for s in sections {
        radius(s.width_mm)?;
        radius(s.thickness_mm)?;
        points.push(check_point(s.center_mm)?);
    }
    let mut lengths = vec![];
    let mut directions = vec![];
    for pair in points.windows(2) {
        let delta = pair[1] - pair[0];
        directions.push(unit(delta, "ribbon with coincident successive guides")?);
        lengths.push(delta.len());
    }
    let mut slopes = Vec::with_capacity(points.len());
    slopes.push(directions[0]);
    for pair in directions.windows(2) {
        // Chord-length Hermite: this half sum makes speed continuous at a guide,
        // controls overshoot at short segments, and refuses a true cusp.
        let d = (pair[0] + pair[1]) * 0.5;
        unit(
            d,
            "180-degree guide cusp: describe the turn with intermediate guides",
        )?;
        slopes.push(d);
    }
    slopes.push(directions[directions.len() - 1]);

    // One interval per guide pair, then apportion the remainder by chord length
    // (largest fractional remainder, ties go to the earlier pair). No tip is skipped.
    let extra = samples - points.len();
    let total: f64 = lengths.iter().sum();
    let quotas: Vec<_> = lengths.iter().map(|l| extra as f64 * l / total).collect();
    let mut counts: Vec<usize> = quotas.iter().map(|q| 1 + q.floor() as usize).collect();
    let mut order: Vec<usize> = (0..counts.len()).collect();
    order.sort_by(|&a, &b| {
        quotas[b]
            .fract()
            .total_cmp(&quotas[a].fract())
            .then(a.cmp(&b))
    });
    let missing = (samples - 1)
        .checked_sub(counts.iter().sum())
        .ok_or("invalid sample allocation")?;
    if missing > order.len() {
        return Err("invalid sample residual".into());
    }
    for &i in &order[..missing] {
        counts[i] += 1;
    }

    let mut rows = Vec::with_capacity(samples);
    for (i, &count) in counts.iter().enumerate() {
        let delta = points[i + 1] - points[i];
        let (d0, d1) = (slopes[i] * lengths[i], slopes[i + 1] * lengths[i]);
        for j in (if i == 0 { 0 } else { 1 })..=count {
            let t = j as f64 / count as f64;
            let t2 = t * t;
            let (c, derivative) = if j == 0 {
                (points[i], d0)
            } else if j == count {
                (points[i + 1], d1)
            } else {
                (
                    points[i]
                        + delta * ((3.0 - 2.0 * t) * t2)
                        + d0 * (t * (1.0 - t).powi(2))
                        + d1 * (t2 * (t - 1.0)),
                    delta * (6.0 * t * (1.0 - t))
                        + d0 * (1.0 - 4.0 * t + 3.0 * t2)
                        + d1 * (3.0 * t2 - 2.0 * t),
                )
            };
            let tangent = unit(derivative, "guide tangent")?;
            let width = unit(
                axis - tangent * axis.dot(tangent),
                "ribbon width parallel to guide tangent",
            )?;
            rows.push(Row {
                c,
                w: width,
                n: unit(tangent.cross(width), "ribbon normal")?,
                width: sections[i].width_mm * (1.0 - t) + sections[i + 1].width_mm * t,
                thickness: sections[i].thickness_mm * (1.0 - t) + sections[i + 1].thickness_mm * t,
            });
        }
    }
    Ok(rows)
}

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn at_depth(v: &StencilVertex, depth: f64) -> [f64; 3] {
    if depth == 0.0 {
        return v.rest_mm;
    } // Preserve signed zero as well as every coordinate.
    (Vec3::from_array(v.rest_mm) - Vec3::from_array(v.normal) * (v.weight * depth)).to_array()
}

#[derive(Clone, Copy)]
struct RingSample {
    sin: f64,
    cos: f64,
    flat_height: Option<f64>,
}

fn stencil(
    g: &Groove,
    rows: &[Row],
    segments: usize,
    ring: &[RingSample],
    verts: &[[f64; 3]],
    claimed: &mut [bool],
) -> Result<FeatureStencil, String> {
    if !valid_id(&g.id)
        || g.end_row >= rows.len()
        || g.start_row >= g.end_row
        || g.end_row - g.start_row < 2
        || g.center_col >= segments
        || g.radius_cols == 0
        || g.radius_cols > (segments - 1) / 2
    {
        return Err(format!("invalid ribbon footprint '{}'", g.id));
    }
    let span = g.end_row - g.start_row;
    let width = 2 * g.radius_cols - 1;
    if (span - 1) * width > MAX_WRITABLE {
        return Err(format!(
            "'{}' exceeds the {MAX_WRITABLE}-vertex edit budget",
            g.id
        ));
    }
    let taper = (span as f64 / 4.0).max(1.0);
    let mut weights = Vec::with_capacity((span - 1) * width);
    let mut max_depth = MAX_COORD_MM;
    for (r, row) in rows
        .iter()
        .enumerate()
        .take(g.end_row)
        .skip(g.start_row + 1)
    {
        let fade = smooth((r - g.start_row).min(g.end_row - r) as f64 / taper);
        for (
            col,
            &RingSample {
                sin,
                cos,
                flat_height,
            },
        ) in ring.iter().enumerate()
        {
            let d = g.center_col.abs_diff(col);
            let d = d.min(segments - d); // The exterior face may straddle the angular seam.
            if d >= g.radius_cols {
                continue;
            }
            let weight = fade * smooth(1.0 - d as f64 / g.radius_cols as f64);
            let vi = r * segments + col;
            if claimed[vi] {
                return Err(format!(
                    "'{}' overlaps an existing feature or its fixed collar at vertex {vi}",
                    g.id
                ));
            }
            // Unit cross-sectional surface normal. Until a normal reaches the medial
            // axis, its inward ray has a unique nearest original ellipse point. Reserving
            // 10% of that local reach protects the back/return even on a thin oval.
            let gradient = row.n * (cos / row.thickness) + row.w * (sin / row.width);
            let grad_len = gradient.len();
            let ellipse_reach = row.width.min(row.thickness).powi(2) * grad_len;
            let (normal, reach) = if let Some(height_cos) = flat_height {
                // A planar face cuts perpendicular to the new face. Never reach
                // the section midplane, now closer to the constant crown height.
                (row.n, ellipse_reach.min(row.thickness * height_cos))
            } else {
                (gradient / grad_len, ellipse_reach)
            };
            max_depth = max_depth.min(0.90 * reach / weight);
            weights.push(StencilVertex {
                vertex: vi as u32,
                rest_mm: verts[vi],
                normal: normal.to_array(),
                weight,
            });
        }
    }
    if !g.depth_mm.is_finite() || !(0.0..=max_depth).contains(&g.depth_mm) {
        return Err(format!(
            "'{}': depth {} mm outside 0..={max_depth} mm",
            g.id, g.depth_mm
        ));
    }
    // Reserve the complete one-ring around this footprint, including both angular
    // sides of the seam. Collars may meet, but two grooves may not alter the same face.
    for v in &weights {
        let index = v.vertex as usize;
        let (r, c) = (index / segments, index % segments);
        // Writable rows are strictly interior by definition; these neighbours exist.
        for rr in r - 1..=r + 1 {
            for cc in [(c + segments - 1) % segments, c, (c + 1) % segments] {
                claimed[rr * segments + cc] = true;
            }
        }
    }
    Ok(FeatureStencil {
        id: g.id.clone(),
        depth_mm: g.depth_mm,
        max_depth_mm: max_depth,
        weights,
    })
}

fn ribbon(
    id: &str,
    axis: [f64; 3],
    samples: usize,
    segments: usize,
    sections: &[RibbonSection],
    crown_flat_deg: f64,
    grooves: &[Groove],
) -> Result<MeshPart, String> {
    if !(4..=128).contains(&segments)
        || grooves.len() > MAX_FEATURES
        || samples > (MAX_VERTICES - 2) / segments
    {
        return Err("ribbon resolution or number of grooves exceeds supported limits".into());
    }
    if !(0.0..=35.0).contains(&crown_flat_deg) {
        return Err("ribbon crown_flat_deg must be finite and within 0..=35 degrees".into());
    }
    let rows = ribbon_rows(axis, samples, sections)?;
    let flat_cos = (crown_flat_deg != 0.0).then(|| crown_flat_deg.to_radians().cos());
    let ring: Vec<_> = (0..segments)
        .map(|j| {
            let (sin, cos) = (TAU * j as f64 / segments as f64).sin_cos();
            RingSample {
                sin,
                cos,
                flat_height: flat_cos.filter(|&cap| cos >= cap),
            }
        })
        .collect();
    let mut part = empty_part(id);
    part.vertices_mm.reserve(samples * segments + 2);
    part.triangles.reserve(2 * samples * segments);
    for row in &rows {
        for &RingSample {
            sin,
            cos,
            flat_height,
        } in &ring
        {
            let height = flat_height.unwrap_or(cos);
            part.vertices_mm.push(
                (row.c + row.n * (row.thickness * height) + row.w * (row.width * sin)).to_array(),
            );
        }
    }
    for r in 0..samples - 1 {
        for c in 0..segments {
            let d = (c + 1) % segments;
            let [a, b, e, f] = [
                r * segments + c,
                (r + 1) * segments + c,
                (r + 1) * segments + d,
                r * segments + d,
            ]
            .map(|i| i as u32);
            // row first: n=tangent x width, increasing column points toward width.
            part.triangles.extend([[a, b, e], [a, e, f]]);
        }
    }
    let base = (samples * segments) as u32;
    let tip = base + 1;
    part.vertices_mm
        .extend([rows[0].c.to_array(), rows[samples - 1].c.to_array()]);
    let last = ((samples - 1) * segments) as u32;
    for c in 0..segments {
        let (a, b) = (c as u32, ((c + 1) % segments) as u32);
        part.triangles
            .extend([[base, a, b], [tip, last + b, last + a]]);
    }
    let mut names = BTreeSet::new();
    let mut claimed = vec![false; samples * segments];
    for g in grooves {
        if !names.insert(&g.id) {
            return Err(format!("duplicate groove '{}'", g.id));
        }
        part.features.push(stencil(
            g,
            &rows,
            segments,
            &ring,
            &part.vertices_mm,
            &mut claimed,
        )?);
    }
    for feature in &part.features {
        for entry in &feature.weights {
            part.vertices_mm[entry.vertex as usize] = at_depth(entry, feature.depth_mm);
        }
    }
    Ok(part)
}

fn clear_intersections(poly: &PolyMesh, which: &str) -> Result<(), String> {
    match check_self_intersections(poly, SELF_INTERSECTION_BUDGET) {
        OverlapCheck::Clear => Ok(()),
        OverlapCheck::Overlap => Err(format!("{which}: self-intersecting triangles")),
        OverlapCheck::Unverified => Err(format!(
            "{which}: intersection check exceeded its work budget"
        )),
    }
}

fn validate_solid(m: &MeshPart, genus: i64) -> Result<(), String> {
    if !(4..=MAX_VERTICES).contains(&m.vertices_mm.len())
        || !(4..=MAX_TRIANGLES).contains(&m.triangles.len())
    {
        return Err("solid mesh outside work budget".into());
    }
    let mut poly = PolyMesh::new();
    for &p in &m.vertices_mm {
        poly.add_vert(check_point(p)?);
    }
    for &t in &m.triangles {
        let t = t.map(|x| x as usize);
        if t.iter().any(|&i| i >= m.vertices_mm.len()) {
            return Err("triangle references missing vertex".into());
        }
        poly.add_face(t.to_vec(), 0, None);
    }
    let inv = MeshInvariants::compute(&poly);
    if !inv.watertight
        || !inv.consistent_winding
        || inv.components != 1
        || inv.non_manifold_verts != 0
        || inv.degenerate_faces != 0
        || inv.genus != genus
        || !inv.signed_volume.is_finite()
        || inv.signed_volume <= 0.0
    {
        return Err(format!("{}: invalid oriented solid (genus {}, volume {}, degenerate {}, boundary {}, components {})",
            m.id, inv.genus, inv.signed_volume, inv.degenerate_faces, inv.boundary_edges, inv.components));
    }
    clear_intersections(&poly, &m.id)
}

pub(crate) fn build_part(spec: &PartSpec) -> Result<MeshPart, String> {
    if !valid_id(&spec.id) {
        return Err("invalid part identifier".into());
    }
    let (part, genus) = match &spec.shape {
        Shape::Loft {
            u,
            v,
            segments,
            sections,
        } => (loft(&spec.id, *u, *v, *segments, sections)?, 0),
        Shape::Ribbon {
            width_axis,
            samples,
            segments,
            sections,
            crown_flat_deg,
            grooves,
        } => (
            ribbon(
                &spec.id,
                *width_axis,
                *samples,
                *segments,
                sections,
                *crown_flat_deg,
                grooves,
            )?,
            0,
        ),
        Shape::Ring {
            center_mm,
            u,
            v,
            radius_mm,
            tube_mm,
            segments,
            sides,
        } => {
            if !(3..=96).contains(segments) || !(3..=48).contains(sides) {
                return Err(
                    "ring tessellation must be 3..96 by 3..48 (no silent native clamping)".into(),
                );
            }
            radius(*radius_mm)?;
            radius(*tube_mm)?;
            validate_torus_radii(*radius_mm, *tube_mm)?;
            let b = basis(*u, *v)?;
            let c = check_point(*center_mm)?;
            let torus = make_torus(*radius_mm, *tube_mm, *segments, *sides, 0);
            (world_part(&spec.id, &torus, c, b)?, 1)
        }
    };
    validate_solid(&part, genus)?;
    Ok(part)
}

fn same_bits(a: [f64; 3], b: [f64; 3]) -> bool {
    a.map(f64::to_bits) == b.map(f64::to_bits)
}

// Candidate is a sparse overlay, not a replacement mesh. Only target-incident triangles
// can become degenerate or create NEW intersections. Test those against every triangle
// overlapping their conservative bounding box; include old/proposed endpoints. No protected
// record or point is ever written. An invalid candidate leaves the caller's mesh intact.
fn check_edit(
    part: &MeshPart,
    overlay: &BTreeMap<u32, Vec3>,
    owned: &BTreeSet<u32>,
) -> Result<(), String> {
    let mut box_changed = Aabb::empty();
    let mut incident = 0usize;
    let point = |i: u32| {
        overlay
            .get(&i)
            .copied()
            .unwrap_or_else(|| Vec3::from_array(part.vertices_mm[i as usize]))
    };
    for &t in &part.triangles {
        if t.iter().any(|&i| i as usize >= part.vertices_mm.len()) {
            return Err("damaged mesh: triangle index outside vertex buffer".into());
        }
        if !t.iter().any(|i| overlay.contains_key(i)) {
            continue;
        }
        if t.iter()
            .any(|i| owned.contains(i) && !overlay.contains_key(i))
        {
            return Err(
                "target incident face would touch another feature's reserved collar".into(),
            );
        }
        incident += 1;
        let [p, q, r] = t.map(|i| Vec3::from_array(part.vertices_mm[i as usize]));
        let [a, b, c] = t.map(point);
        let old = (q - p).cross(r - p);
        let new = (b - a).cross(c - a);
        if !new.is_finite() || new.len() <= 2.0e-12 || old.dot(new) <= 0.0 {
            return Err("retake would collapse or reverse an incident face".into());
        }
        for p in [p, q, r, a, b, c] {
            box_changed.include(p);
        }
    }
    if incident == 0 {
        return Err("edit stencil does not reach a triangle".into());
    }
    let mut local = PolyMesh::new();
    let mut indices = BTreeMap::<u32, usize>::new();
    for &t in &part.triangles {
        let p = t.map(point);
        let bounds = Aabb {
            min: p[0].min(p[1]).min(p[2]),
            max: p[0].max(p[1]).max(p[2]),
        };
        if bounds.overlaps(&box_changed, 1e-7) {
            let ix = t.map(|i| *indices.entry(i).or_insert_with(|| local.add_vert(point(i))));
            local.add_face(ix.to_vec(), 0, None);
        }
    }
    clear_intersections(&local, "retake")
}

/// Reapply to immutable rest positions, validate atomically, publish only the named vertices.
pub(crate) fn set_depth(part: &mut MeshPart, feature: &str, depth_mm: f64) -> Result<(), String> {
    if !valid_id(feature)
        || part.features.len() > MAX_FEATURES
        || part.vertices_mm.len() > MAX_VERTICES
        || part.triangles.len() > MAX_TRIANGLES
    {
        return Err("invalid edit request or mesh budget".into());
    }
    let mut names = BTreeSet::new();
    let mut owned = BTreeSet::new();
    let mut target = None;
    for (index, f) in part.features.iter().enumerate() {
        if !valid_id(&f.id)
            || !names.insert(&f.id)
            || f.weights.is_empty()
            || f.weights.len() > MAX_WRITABLE
            || !f.max_depth_mm.is_finite()
            || f.max_depth_mm <= 0.0
            || f.max_depth_mm > MAX_COORD_MM
            || !f.depth_mm.is_finite()
            || !(0.0..=f.max_depth_mm).contains(&f.depth_mm)
        {
            return Err("malformed feature record".into());
        }
        if f.id == feature {
            target = Some(index);
        }
        for v in &f.weights {
            if v.vertex as usize >= part.vertices_mm.len() || !owned.insert(v.vertex) {
                return Err("out-of-range, duplicate or overlapping stencil vertex".into());
            }
        }
    }
    let target = target.ok_or_else(|| format!("unknown sculpt feature '{feature}'"))?;
    let f = &part.features[target];
    if !depth_mm.is_finite() || !(0.0..=f.max_depth_mm).contains(&depth_mm) {
        return Err(format!(
            "'{}': depth {} mm outside 0..={} mm",
            feature, depth_mm, f.max_depth_mm
        ));
    }
    let mut overlay = BTreeMap::new();
    for v in &f.weights {
        check_point(v.rest_mm)?;
        let n = Vec3::from_array(v.normal);
        if !n.is_finite()
            || (n.len_sq() - 1.0).abs() > 1e-9
            || !v.weight.is_finite()
            || !(v.weight > 0.0 && v.weight <= 1.0)
            || !same_bits(part.vertices_mm[v.vertex as usize], at_depth(v, f.depth_mm))
        {
            return Err("invalid or stale retained sculpt stencil".into());
        }
        overlay.insert(v.vertex, check_point(at_depth(v, depth_mm))?);
    }
    check_edit(part, &overlay, &owned)?;
    for (i, p) in overlay {
        part.vertices_mm[i as usize] = p.to_array();
    }
    part.features[target].depth_mm = depth_mm;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guide(y: f64, z: f64, width: f64, thickness: f64) -> RibbonSection {
        RibbonSection {
            center_mm: [0.0, y, z],
            width_mm: width,
            thickness_mm: thickness,
        }
    }

    fn cut() -> Groove {
        Groove {
            id: "keel".into(),
            start_row: 2,
            end_row: 30,
            center_col: 0,
            radius_cols: 3,
            depth_mm: 0.8,
        }
    }

    fn coupon(grooves: Vec<Groove>) -> PartSpec {
        PartSpec {
            id: "coupon".into(),
            shape: Shape::Ribbon {
                width_axis: [1.0, 0.0, 0.0],
                crown_flat_deg: 0.0,
                samples: 33,
                segments: 24,
                sections: vec![guide(0.0, 0.0, 6.0, 3.2), guide(0.0, 32.0, 6.0, 3.2)],
                grooves,
            },
        }
    }

    // A separate physical measurement: intersect triangles along an axis and coalesce
    // coincident hits on triangulation diagonals. Neither guide nor feature data is consulted.
    fn ray_hits(m: &MeshPart, origin: Vec3, direction: Vec3) -> Vec<f64> {
        let mut hits = vec![];
        for &t in &m.triangles {
            let [a, b, c] = t.map(|i| Vec3::from_array(m.vertices_mm[i as usize]));
            let (ba, ca) = (b - a, c - a);
            let detv = direction.cross(ca);
            let det = ba.dot(detv);
            if det.abs() < 1e-10 {
                continue;
            }
            let oa = origin - a;
            let u = oa.dot(detv) / det;
            let q = oa.cross(ba);
            let v = direction.dot(q) / det;
            let dist = ca.dot(q) / det;
            if u >= -1e-9 && v >= -1e-9 && u + v <= 1.0 + 1e-9 && dist > 0.0 {
                hits.push(dist);
            }
        }
        hits.sort_by(f64::total_cmp);
        hits.dedup_by(|a, b| (*a - *b).abs() < 1e-7);
        hits
    }

    // Count each indexed edge and its opposite direction independently of Sculta's checker.
    fn euler(m: &MeshPart) -> i64 {
        let mut edges = BTreeMap::<(u32, u32), (u32, i32)>::new();
        for &[a, b, c] in &m.triangles {
            for (i, j) in [(a, b), (b, c), (c, a)] {
                let x = edges.entry((i.min(j), i.max(j))).or_default();
                x.0 += 1;
                x.1 += if i < j { 1 } else { -1 };
            }
        }
        assert!(edges.values().all(|v| *v == (2, 0)));
        m.vertices_mm.len() as i64 - edges.len() as i64 + m.triangles.len() as i64
    }

    #[test]
    fn native_torus_is_a_through_hole_in_an_oriented_plane() -> Result<(), String> {
        let spec = PartSpec {
            id: "eyelet".into(),
            shape: Shape::Ring {
                center_mm: [2.0, 3.0, 4.0],
                u: [1.0, 0.0, 0.0],
                v: [0.0, 0.0, 1.0],
                radius_mm: 9.0,
                tube_mm: 2.0,
                segments: 36,
                sides: 16,
            },
        };
        let m = build_part(&spec)?;
        assert_eq!(m.vertices_mm.len(), 36 * 16);
        assert_eq!(euler(&m), 0);
        assert!(ray_hits(&m, Vec3::new(2.0, -30.0, 4.0), Vec3::Y).is_empty());
        assert_eq!(ray_hits(&m, Vec3::new(11.0, -30.0, 4.0), Vec3::Y).len(), 2);
        Ok(())
    }

    #[test]
    fn native_loft_preserves_translated_ellipses_and_closed_caps() -> Result<(), String> {
        let sections = [
            ([2.0, -3.0, 4.0], [2.0, 3.0]),
            ([4.0, -8.0, 6.0], [4.0, 5.0]),
            ([6.0, -12.0, 8.0], [1.0, 1.6]),
        ]
        .into_iter()
        .rev()
        .map(|(center_mm, radii_mm)| LoftSection {
            center_mm,
            radii_mm,
        })
        .collect();
        let spec = PartSpec {
            id: "blank".into(),
            shape: Shape::Loft {
                u: [1.0, 0.0, 0.0],
                v: [0.0, 0.0, 1.0],
                segments: 24,
                sections,
            },
        };
        let m = build_part(&spec)?;
        assert_eq!(euler(&m), 2);
        assert_eq!(m.vertices_mm.len(), 72);
        assert_eq!(m.triangles.len(), 2 * 72 - 4);
        assert!(m.vertices_mm.iter().any(|p| p == &[8.0, -8.0, 6.0]));
        Ok(())
    }

    #[test]
    fn reentrant_loft_keeps_welded_poles_and_the_dished_well() -> Result<(), String> {
        let sections = [
            (0.0, 0.0),
            (0.8, 5.2),
            (2.0, 7.5),
            (7.0, 7.5),
            (7.0, 6.8),
            (3.7, 4.4),
            (2.8, 0.0),
        ]
        .into_iter()
        .map(|(z, r)| LoftSection {
            center_mm: [0.0, 0.0, z],
            radii_mm: [r, r],
        })
        .collect();
        let spec = PartSpec {
            id: "cup".into(),
            shape: Shape::Loft {
                u: [1.0, 0.0, 0.0],
                v: [0.0, 1.0, 0.0],
                segments: 32,
                sections,
            },
        };
        let m = build_part(&spec)?;
        assert_eq!(euler(&m), 2);
        assert_eq!(m.vertices_mm.len(), 32 * 5 + 2);
        let center = ray_hits(&m, Vec3::new(0.05, 0.06, 10.0), -Vec3::Z);
        let lip = ray_hits(&m, Vec3::new(7.12, 0.05, 10.0), -Vec3::Z);
        assert_eq!((center.len(), lip.len()), (2, 2));
        assert!(
            center[0] - lip[0] > 4.0,
            "front well must actually sit below lip"
        );
        Ok(())
    }

    #[test]
    fn ribbon_really_turns_back_with_an_open_undercut() -> Result<(), String> {
        let sections = vec![
            guide(0.0, 24.0, 5.0, 0.85),
            guide(0.0, 14.0, 5.0, 0.85),
            guide(0.0, 5.0, 4.2, 0.75),
            guide(1.0, 2.0, 3.8, 0.70),
            guide(4.7, 0.6, 3.3, 0.62),
            guide(8.0, 2.1, 3.0, 0.58),
            guide(9.0, 5.0, 2.8, 0.52),
            guide(8.9, 10.0, 1.0, 0.40),
        ];
        let spec = PartSpec {
            id: "lip".into(),
            shape: Shape::Ribbon {
                width_axis: [1.0, 0.0, 0.0],
                crown_flat_deg: 0.0,
                samples: 57,
                segments: 24,
                sections,
                grooves: vec![],
            },
        };
        let m = build_part(&spec)?;
        assert_eq!(euler(&m), 2);
        for z in [6.3, 7.2, 8.1] {
            let h = ray_hits(&m, Vec3::new(0.2, -16.0, z), Vec3::Y);
            assert_eq!(h.len(), 4, "physical cross-section at z={z}: {h:?}");
            assert!(
                h[2] - h[1] > 5.0,
                "the curled lip must leave genuine open space"
            );
        }
        Ok(())
    }

    #[test]
    fn depth_is_physical_local_and_bit_exactly_reversible() -> Result<(), String> {
        let initial = build_part(&coupon(vec![cut()]))?;
        assert_eq!(euler(&initial), 2);
        let mut m: MeshPart =
            serde_json::from_slice(&serde_json::to_vec(&initial).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        set_depth(&mut m, "keel", 1.8)?;
        let writable: BTreeSet<_> = initial.features[0]
            .weights
            .iter()
            .map(|v| v.vertex as usize)
            .collect();
        assert_eq!(writable.len(), 27 * 5);
        assert_eq!(m.triangles, initial.triangles);
        assert_eq!(m.features[0].weights, initial.features[0].weights);
        for (i, (a, b)) in initial.vertices_mm.iter().zip(&m.vertices_mm).enumerate() {
            assert_eq!(!same_bits(*a, *b), writable.contains(&i), "local ID {i}");
        }
        for row in [10, 16, 22] {
            assert!(m.features[0]
                .weights
                .iter()
                .any(|v| v.vertex == row * 24 && v.weight == 1.0));
            let origin = Vec3::new(0.0, 15.0, row as f64 + 0.23);
            let a = ray_hits(&initial, origin, -Vec3::Y);
            let b = ray_hits(&m, origin, -Vec3::Y);
            assert_eq!((a.len(), b.len()), (2, 2));
            assert!((a[0] - (15.0 - 3.2) - 0.8).abs() < 1e-9);
            assert!((b[0] - (15.0 - 3.2) - 1.8).abs() < 1e-9);
            assert_eq!(a[1].to_bits(), b[1].to_bits(), "hidden return moved");
        }
        set_depth(&mut m, "keel", 0.0)?;
        for v in &m.features[0].weights {
            assert!(same_bits(m.vertices_mm[v.vertex as usize], v.rest_mm));
        }
        set_depth(&mut m, "keel", 0.8)?;
        assert_eq!(
            serde_json::to_vec(&m).ok(),
            serde_json::to_vec(&initial).ok()
        );
        Ok(())
    }

    #[test]
    fn clipped_crown_gauges_true_depth_from_both_fixed_shoulders() -> Result<(), String> {
        let mut spec = coupon(vec![cut()]);
        if let Shape::Ribbon {
            segments,
            crown_flat_deg,
            ..
        } = &mut spec.shape
        {
            *segments = 64;
            *crown_flat_deg = 17.0; // Explicit shoulders are at ±3*360/64 = ±16.875°.
        }
        let mut before = build_part(&spec)?;
        let mut flat = before.clone();
        set_depth(&mut flat, "keel", 0.0)?;
        let mut after = before.clone();
        set_depth(&mut after, "keel", 1.8)?;
        assert_eq!(before.triangles, after.triangles);
        let writable: BTreeSet<_> = before.features[0]
            .weights
            .iter()
            .map(|v| v.vertex as usize)
            .collect();
        for (i, (a, b)) in before
            .vertices_mm
            .iter()
            .zip(&after.vertices_mm)
            .enumerate()
        {
            assert_eq!(!same_bits(*a, *b), writable.contains(&i), "local ID {i}");
        }
        assert_eq!(euler(&before), 2);
        for row in [10, 16, 22] {
            let center = row * 64;
            let (left, right) = (center + 61, center + 3);
            let a = Vec3::from_array(flat.vertices_mm[left]);
            let b = Vec3::from_array(flat.vertices_mm[right]);
            let chord = b - a;
            assert!(chord.len() > 3.4);
            assert!(chord.dot(Vec3::Y).abs() < 1e-12);
            for (m, expected_depth) in [(&flat, 0.0), (&before, 0.8), (&after, 1.8)] {
                assert!(same_bits(m.vertices_mm[left], a.to_array()));
                assert!(same_bits(m.vertices_mm[right], b.to_array()));
                // Measure the actual unchanged shoulders' straight chord against a ray
                // hit on triangles, in a section strictly BETWEEN two sampled rows.
                // No stencil rest points, feature normals, or nominal angle are used.
                let ray_origin = (a + b) * 0.5 + Vec3::Y * 10.0 + Vec3::Z * 0.23;
                let hits = ray_hits(m, ray_origin, -Vec3::Y);
                assert_eq!(hits.len(), 2);
                assert!((hits[0] - 10.0 - expected_depth).abs() < 1e-10);
                assert!(
                    (hits[1] - 10.0 - 3.2 - a.y).abs() < 1e-10,
                    "back surface changed"
                );
            }
        }
        let baseline = serde_json::to_vec(&before).map_err(|e| e.to_string())?;
        set_depth(&mut before, "keel", 1.8)?;
        set_depth(&mut before, "keel", 0.8)?;
        assert_eq!(
            serde_json::to_vec(&before).map_err(|e| e.to_string())?,
            baseline
        );
        Ok(())
    }

    #[test]
    fn crown_default_stays_byte_exact_and_trim_preserves_every_outside_vertex() -> Result<(), String>
    {
        let old = serde_json::to_value(coupon(vec![cut()])).map_err(|e| e.to_string())?;
        assert!(old["shape"].get("crown_flat_deg").is_none());
        let mut supplied = old.clone();
        supplied["shape"]["crown_flat_deg"] = serde_json::json!(0.0);
        let round = build_part(&serde_json::from_value(old).map_err(|e| e.to_string())?)?;
        let explicit = build_part(&serde_json::from_value(supplied).map_err(|e| e.to_string())?)?;
        assert_eq!(
            serde_json::to_vec(&round).ok(),
            serde_json::to_vec(&explicit).ok()
        );

        let mut spec = coupon(vec![]);
        if let Shape::Ribbon { segments, .. } = &mut spec.shape {
            *segments = 64;
        }
        let round = build_part(&spec)?;
        if let Shape::Ribbon { crown_flat_deg, .. } = &mut spec.shape {
            *crown_flat_deg = 17.0;
        }
        let flat = build_part(&spec)?;
        assert_eq!(flat.triangles, round.triangles);
        for (i, (&a, &b)) in round.vertices_mm.iter().zip(&flat.vertices_mm).enumerate() {
            let col = i % 64;
            let trimmed = i < 33 * 64 && col.min(64 - col) <= 3;
            assert_eq!(
                !same_bits(a, b),
                trimmed,
                "crown control altered unrelated vertex {i}"
            );
            if trimmed {
                assert!(
                    b[1] < a[1]
                        && b[0].to_bits() == a[0].to_bits()
                        && b[2].to_bits() == a[2].to_bits()
                );
            }
        }
        for bad in [-0.001, 35.00001, f64::INFINITY, f64::NAN] {
            if let Shape::Ribbon { crown_flat_deg, .. } = &mut spec.shape {
                *crown_flat_deg = bad;
            }
            assert!(build_part(&spec).is_err());
        }
        if let Shape::Ribbon { crown_flat_deg, .. } = &mut spec.shape {
            *crown_flat_deg = 35.0;
        }
        assert!(build_part(&spec).is_ok());
        Ok(())
    }

    #[test]
    fn bad_retake_never_publishes_a_partial_change() -> Result<(), String> {
        let base = build_part(&coupon(vec![cut()]))?;
        for depth in [
            f64::NAN,
            f64::INFINITY,
            -0.2,
            base.features[0].max_depth_mm + 0.001,
        ] {
            let mut m = base.clone();
            assert!(set_depth(&mut m, "keel", depth).is_err());
            assert_eq!(m, base);
        }
        let mut m = base.clone();
        assert!(set_depth(&mut m, "missing", 1.0).is_err());
        assert_eq!(m, base);
        let victim = m.features[0]
            .weights
            .last()
            .ok_or("empty test stencil")?
            .vertex as usize;
        m.vertices_mm[victim][1] += 0.01;
        let damaged = m.clone();
        assert!(set_depth(&mut m, "keel", 1.8).is_err());
        assert_eq!(m, damaged);
        Ok(())
    }

    #[test]
    fn overlapping_cuts_rejected_even_across_the_angular_seam() -> Result<(), String> {
        let a = cut();
        let mut b = a.clone();
        b.id = "score".into();
        b.center_col = 23;
        assert!(build_part(&coupon(vec![a.clone(), b.clone()])).is_err());
        b.center_col = 5;
        assert!(
            build_part(&coupon(vec![a.clone(), b.clone()])).is_err(),
            "adjacent but disjoint masks need a fixed collar"
        );
        b.center_col = 12;
        let mut m = build_part(&coupon(vec![a, b]))?;
        let other = m.features[1].clone();
        let before: Vec<_> = other
            .weights
            .iter()
            .map(|v| m.vertices_mm[v.vertex as usize])
            .collect();
        set_depth(&mut m, "keel", 1.8)?;
        assert_eq!(other, m.features[1]);
        for (v, old) in other.weights.iter().zip(before) {
            assert!(same_bits(m.vertices_mm[v.vertex as usize], old));
        }
        let aliased = m.features[0].weights[0].vertex;
        m.features[1].weights[0].vertex = aliased;
        let damaged = m.clone();
        assert!(set_depth(&mut m, "keel", 1.0).is_err());
        assert_eq!(m, damaged);
        Ok(())
    }

    #[test]
    fn degenerate_dimensions_caps_and_self_crossings_fail_closed() {
        let mut spec = coupon(vec![]);
        if let Shape::Ribbon { width_axis, .. } = &mut spec.shape {
            *width_axis = [0.0, 0.0, 1.0];
        }
        assert!(build_part(&spec).is_err());
        if let Shape::Ribbon { samples, .. } = &mut spec.shape {
            *samples = usize::MAX;
        }
        assert!(build_part(&spec).is_err());
        let ring = PartSpec {
            id: "pinch".into(),
            shape: Shape::Ring {
                center_mm: [0.0; 3],
                u: [1.0, 0.0, 0.0],
                v: [0.0, 1.0, 0.0],
                radius_mm: 4.0,
                tube_mm: 4.0,
                segments: 24,
                sides: 12,
            },
        };
        assert!(build_part(&ring).is_err());
        let mut spec = coupon(vec![]);
        if let Shape::Ribbon {
            samples, sections, ..
        } = &mut spec.shape
        {
            *samples = 55;
            *sections = vec![
                guide(-8.0, -8.0, 2.0, 0.5),
                guide(8.0, 8.0, 2.0, 0.5),
                guide(-8.0, 8.0, 2.0, 0.5),
                guide(8.0, -8.0, 2.0, 0.5),
            ];
        }
        assert!(
            build_part(&spec).is_err(),
            "bow-tie ribbon should fail native geometric intersection check"
        );
    }

    #[test]
    fn only_complete_endpoint_poles_are_allowed() {
        let section = |z, radii_mm| LoftSection {
            center_mm: [0.0, 0.0, z],
            radii_mm,
        };
        for sections in [
            vec![section(0.0, [0., 0.]), section(1.0, [0., 0.])],
            vec![
                section(0.0, [2., 2.]),
                section(1., [0., 0.]),
                section(3., [2., 2.]),
            ],
            vec![section(0.0, [0., 2.]), section(1.0, [2., 2.])],
            vec![section(0.0, [f64::NAN, 2.]), section(1.0, [2., 2.])],
        ] {
            let spec = PartSpec {
                id: "invalid".into(),
                shape: Shape::Loft {
                    u: [1., 0., 0.],
                    v: [0., 1., 0.],
                    segments: 12,
                    sections,
                },
            };
            assert!(build_part(&spec).is_err());
        }
    }

    #[test]
    fn unknown_operations_and_fields_are_not_ignored() {
        let shape = r#"{"kind":"ring","center_mm":[0,0,0],"u":[1,0,0],"v":[0,1,0],"radius_mm":8.0,
            "tube_mm":2.0,"segments":24,"sides":12,"also_translate":[1,0,0]}"#;
        assert!(serde_json::from_str::<Shape>(shape).is_err());
    }
}
