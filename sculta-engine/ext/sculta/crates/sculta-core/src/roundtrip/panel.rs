//! A bounded, primitive-local quad recess using native Sculta mesh topology.
//!
//! No welding or regeneration of imported channels: exported hard edges have
//! separate indexed corner records, while their boundary coordinates coincide.

use crate::math::Vec3;
use crate::mesh::{edge_key, PolyMesh};
use serde_json::{json, Value};
use smallvec::SmallVec;

const MIN_INSET_RATIO: f64 = 0.05;
const MAX_INSET_RATIO: f64 = 0.45;
const MIN_DEPTH_M: f64 = 0.001;
const MAX_DEPTH_M: f64 = 0.10;
const APPENDED_VERTICES: usize = 20;

#[derive(Debug)]
pub(super) struct PanelPatch {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub shell_indices: Vec<u32>,
    pub cap_indices: Vec<u32>,
    pub evidence: Value,
}

/// Triangle ordinals and metre depths are in the selected primitive's local
/// space. The caller checks eligibility (an unskinned, rigid opaque primitive
/// with only POSITION, NORMAL and TEXCOORD_0). This does not certify mesh
/// thickness or clearance from unrelated faces/objects behind the panel.
pub(super) fn recess(
    positions: &[[f32; 3]],
    normals: &[[f32; 3]],
    uvs: &[[f32; 2]],
    indices: &[u32],
    mut triangles: [usize; 2],
    inset_ratio: f64,
    depth_m: f64,
) -> Result<PanelPatch, String> {
    if !(MIN_INSET_RATIO..=MAX_INSET_RATIO).contains(&inset_ratio) {
        return Err("panel inset ratio must be between 0.05 and 0.45".into());
    }
    if !(MIN_DEPTH_M..=MAX_DEPTH_M).contains(&depth_m) {
        return Err("panel depth must be between 0.001 and 0.10 local metres".into());
    }
    let vertex_count = positions.len();
    if positions.len() != normals.len() || positions.len() != uvs.len() || vertex_count < 4 {
        return Err(
            "panel requires matching nonempty POSITION, NORMAL and TEXCOORD_0 streams".into(),
        );
    }
    if vertex_count > u32::MAX as usize - APPENDED_VERTICES {
        return Err("panel output vertex indices would exceed the GLB index range".into());
    }
    if positions.iter().any(|p| !vec(*p).is_finite())
        || normals
            .iter()
            .any(|n| !(0.999..=1.001).contains(&vec(*n).len_sq()))
        || uvs.iter().flatten().any(|x| !x.is_finite())
    {
        return Err("panel input requires finite positions/UVs and finite unit normals".into());
    }
    if indices.len() % 3 != 0 || indices.iter().any(|&i| i as usize >= vertex_count) {
        return Err("panel input requires in-bounds triangle indices".into());
    }
    triangles.sort_unstable();
    if triangles[0] == triangles[1] || triangles[1] >= indices.len() / 3 {
        return Err("panel requires two distinct in-bounds triangle ordinals".into());
    }

    let selected = triangles.map(|t| {
        let i = t * 3;
        [indices[i], indices[i + 1], indices[i + 2]]
    });
    let NativeQuad {
        mesh,
        source_ids,
        faces,
        cycle,
        diagonal,
    } = native_patch(positions, selected)?;
    // Keep the earliest original corner ID as the deterministic origin. All
    // geometry fitting uses position differences, not a world-origin plane.
    let rim = cycle.map(|i| source_ids[i]);
    let mut native_to_rim = [0; 4];
    for (at, &i) in cycle.iter().enumerate() {
        native_to_rim[i] = at;
    }
    let origin = mesh.verts[cycle[0]];
    let outer = cycle.map(|i| mesh.verts[i] - origin);
    let position_span = outer
        .iter()
        .flat_map(|&a| outer.iter().map(move |&b| (b - a).len()))
        .fold(0.0, f64::max);
    let area_floor = position_span * position_span * 1e-8;
    let plane_limit = (position_span * 2e-6).clamp(1e-8, depth_m * 0.01);

    let [n0, n1] = [mesh.face_normal(0), mesh.face_normal(1)];
    let [a0, a1] = [mesh.face_area(0), mesh.face_area(1)];
    if n0.dot(n1) < 0.9999 || a0 * 2.0 <= area_floor || a1 * 2.0 <= area_floor {
        return Err("panel faces must have matching winding and nondegenerate area".into());
    }
    let axis = (n0 * a0 + n1 * a1).normalized();
    if !axis.is_finite()
        || axis.len_sq() < 0.99
        || outer.iter().any(|&p| p.dot(axis).abs() > plane_limit)
    {
        return Err("panel's four corners are not coplanar".into());
    }
    if !strictly_convex(outer, axis, area_floor) {
        return Err("panel boundary must be a strictly convex ordered quad".into());
    }

    // A non-affine authored quad has two independent affine UV patches.
    // Insetting around the intersection of diagonals keeps the original
    // shared diagonal on its own line, so neither triangle borrows the
    // opposite one's interpolation.
    let diagonal = diagonal.map(|id| native_to_rim[id]);
    let [a, b] = diagonal;
    let c = (a + 1) % 4;
    let d = (a + 3) % 4;
    if (a + 2) % 4 != b {
        return Err("panel selected edge must be an interior quad diagonal".into());
    }
    let ab = outer[b] - outer[a];
    let cd = outer[d] - outer[c];
    let ac = outer[c] - outer[a];
    let divisor = ab.cross(cd).dot(axis);
    if divisor.abs() <= area_floor {
        return Err("panel diagonals do not cross robustly".into());
    }
    let t = ac.cross(cd).dot(axis) / divisor;
    let u = ac.cross(ab).dot(axis) / divisor;
    if !(1e-6..=1.0 - 1e-6).contains(&t) || !(1e-6..=1.0 - 1e-6).contains(&u) {
        return Err("panel diagonals must cross away from the boundary".into());
    }
    let center = outer[a].lerp(outer[b], t);
    let clearance = (0..4).fold(f64::INFINITY, |best, i| {
        let edge = outer[(i + 1) % 4] - outer[i];
        best.min(edge.cross(center - outer[i]).dot(axis) / edge.len())
    });
    if depth_m > clearance {
        return Err("panel recess is not shallow relative to the nearest rim edge".into());
    }

    let original_uvs = rim.map(|i| uvs[i as usize]);
    let center_uv = uv_lerp(
        original_uvs[a].map(f64::from),
        original_uvs[b].map(f64::from),
        t,
    );
    let cap_uvs =
        original_uvs.map(|p| uv_lerp(p.map(f64::from), center_uv, inset_ratio).map(|x| x as f32));
    let cap_positions = outer.map(|p| {
        let inset = p.lerp(center, inset_ratio);
        (origin + (inset - axis * (inset.dot(axis) + depth_m))).to_f32_array()
    });
    let rounded = cap_positions.map(|p| vec(p) - origin);
    let depths = rounded.map(|p| -p.dot(axis));
    let depth_tolerance = (depth_m * 0.01).max(1e-6);
    if rounded.iter().any(|p| !p.is_finite())
        || cap_uvs.iter().flatten().any(|x| !x.is_finite())
        || depths
            .iter()
            .any(|&z| z <= 0.0 || (z - depth_m).abs() > depth_tolerance)
    {
        return Err("panel requested depth does not survive f32 position encoding".into());
    }
    if !strictly_convex(rounded, axis, area_floor) {
        return Err("panel cap loses strict convexity after f32 position encoding".into());
    }

    let mut shell = Vec::with_capacity(indices.len() + 18);
    let mut rim_neighbors = [0; 4];
    let diagonal_ids = diagonal.map(|i| rim[i]);
    for (ordinal, face) in indices.chunks_exact(3).enumerate() {
        if triangles.contains(&ordinal) {
            continue;
        }
        for (&v, &w) in face.iter().zip(face.iter().cycle().skip(1)) {
            if [v, w] == diagonal_ids || [w, v] == diagonal_ids {
                return Err("panel diagonal is also used by an unselected triangle".into());
            }
            for i in 0..4 {
                let [x, y] = [rim[i], rim[(i + 1) % 4]];
                if [v, w] == [x, y] {
                    return Err("panel shares a rim edge with an equally wound triangle".into());
                }
                if [v, w] == [y, x] {
                    rim_neighbors[i] += 1;
                    if rim_neighbors[i] > 1 {
                        return Err("panel rim edge is nonmanifold".into());
                    }
                }
            }
        }
        shell.extend_from_slice(face);
    }

    let output_count = vertex_count + APPENDED_VERTICES;
    let mut patch = PanelPatch {
        positions: Vec::with_capacity(output_count),
        normals: Vec::with_capacity(output_count),
        uvs: Vec::with_capacity(output_count),
        shell_indices: shell,
        cap_indices: Vec::with_capacity(6),
        evidence: Value::Null,
    };
    patch.positions.extend_from_slice(positions);
    patch.normals.extend_from_slice(normals);
    patch.uvs.extend_from_slice(uvs);
    for i in 0..4 {
        let j = (i + 1) % 4;
        let edge = outer[j] - outer[i];
        if rounded
            .iter()
            .any(|&p| edge.cross(p - outer[i]).dot(axis) <= area_floor)
        {
            return Err("panel inset collapses or crosses the rim in f32".into());
        }
        let a = positive_cross(outer[i], outer[j], rounded[j], axis, area_floor)?;
        let b = positive_cross(outer[i], rounded[j], rounded[i], axis, area_floor)?;
        let normal = (a + b).normalized();
        if normal.dot(a.normalized()) < 0.9999 || normal.dot(b.normalized()) < 0.9999 {
            return Err("panel side normal becomes ambiguous after f32 rounding".into());
        }
        let n = normal.to_f32_array();
        let o0 = patch.append(positions[rim[i] as usize], n, original_uvs[i]);
        let o1 = patch.append(positions[rim[j] as usize], n, original_uvs[j]);
        let i1 = patch.append(cap_positions[j], n, cap_uvs[j]);
        let i0 = patch.append(cap_positions[i], n, cap_uvs[i]);
        patch
            .shell_indices
            .extend_from_slice(&[o0, o1, i1, o0, i1, i0]);
    }
    let cap_ids: [u32; 4] =
        std::array::from_fn(|i| patch.append(cap_positions[i], axis.to_f32_array(), cap_uvs[i]));
    for tri in faces {
        let cap = tri.map(|id| native_to_rim[id]);
        let n = positive_cross(
            rounded[cap[0]],
            rounded[cap[1]],
            rounded[cap[2]],
            axis,
            area_floor,
        )?;
        if n.normalized().dot(axis) < 0.9999 {
            return Err("panel cap does not retain its plane normal after f32 rounding".into());
        }
        patch.cap_indices.extend(cap.map(|i| cap_ids[i]));
    }

    patch.evidence = json!({
        "triangleOrdinals": triangles,
        "removedIndices": selected,
        "rimVertexIndices": rim,
        "diagonalVertexIndices": diagonal_ids,
        "capVertexIndices": cap_ids,
        "originalVertexCount": vertex_count,
        "addedVertexCount": APPENDED_VERTICES,
        "preservedTriangleCount": indices.len() / 3 - 2,
        "ringTriangleCount": 8,
        "capTriangleCount": 2,
        "insetRatio": inset_ratio,
        "requestedDepthM": depth_m,
        "measuredDepthM": depths.iter().sum::<f64>() / 4.0,
        "measuredCapDepthsM": depths,
        "rimPlaneOrigin": origin.to_array(),
        "normal": axis.to_array(),
        "depthSpace": "primitive-local",
        "clearanceCertified": false,
    });
    Ok(patch)
}

impl PanelPatch {
    fn append(&mut self, p: [f32; 3], n: [f32; 3], uv: [f32; 2]) -> u32 {
        // recess checks the entire operation's index range before appending.
        let index = self.positions.len() as u32;
        self.positions.push(p);
        self.normals.push(n);
        self.uvs.push(uv);
        index
    }
}

fn vec(p: [f32; 3]) -> Vec3 {
    Vec3::from_array(p.map(f64::from))
}

fn uv_lerp(a: [f64; 2], b: [f64; 2], t: f64) -> [f64; 2] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn positive_cross(a: Vec3, b: Vec3, c: Vec3, axis: Vec3, floor: f64) -> Result<Vec3, String> {
    let cross = (b - a).cross(c - a);
    if !cross.is_finite() || cross.dot(axis) <= floor {
        return Err("panel output has a degenerate or flipped f32 triangle".into());
    }
    Ok(cross)
}

fn strictly_convex(quad: [Vec3; 4], axis: Vec3, floor: f64) -> bool {
    (0..4).all(|i| {
        let [p, q, r] = [quad[i], quad[(i + 1) % 4], quad[(i + 2) % 4]];
        (q - p).cross(r - q).dot(axis) > floor
    })
}

struct NativeQuad {
    mesh: PolyMesh,
    source_ids: [u32; 4],
    /// Faces, directed boundary cycle and diagonal in native vertex numbering.
    faces: [[usize; 3]; 2],
    cycle: [usize; 4],
    diagonal: [usize; 2],
}

fn native_patch(positions: &[[f32; 3]], selected: [[u32; 3]; 2]) -> Result<NativeQuad, String> {
    let mut ids = Vec::with_capacity(6);
    for [a, b, c] in selected {
        if a == b || b == c || c == a {
            return Err("panel selected triangle repeats a vertex".into());
        }
        ids.extend([a, b, c]);
    }
    ids.sort_unstable();
    ids.dedup();
    let ids: [u32; 4] = ids
        .try_into()
        .map_err(|_| "panel triangles must share an indexed edge, with four distinct corner IDs")?;
    let mut mesh = PolyMesh::new();
    for i in ids {
        mesh.add_vert(vec(positions[i as usize]));
    }
    let faces = selected.map(|tri| {
        tri.map(|id| {
            ids.binary_search(&id)
                .expect("IDs came from these triangles")
        })
    });
    for face in faces {
        mesh.add_face(SmallVec::from_slice(&face), 0, None);
    }
    let adjacency = mesh.build_adjacency();
    let mut next = [None; 4];
    let mut incoming = [0; 4];
    let mut diagonal = None;
    for [a, b, c] in faces {
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let edge = edge_key(u, v);
            if adjacency.edge_faces[&edge].len() == 2 {
                if adjacency.directed_counts.get(&(u, v)) != Some(&1)
                    || adjacency.directed_counts.get(&(v, u)) != Some(&1)
                {
                    return Err("panel shared diagonal has inconsistent triangle winding".into());
                }
                diagonal = Some([edge.0, edge.1]);
            } else {
                if next[u].replace(v).is_some() {
                    return Err("panel boundary branches at a corner".into());
                }
                incoming[v] += 1;
            }
        }
    }
    if incoming != [1; 4] {
        return Err("panel boundary does not close".into());
    }
    let mut cycle = [0; 4];
    let mut current = 0;
    for (i, x) in cycle.iter_mut().enumerate() {
        if i > 0 && current == 0 {
            return Err("panel boundary closes before reaching all four corners".into());
        }
        *x = current;
        current = next[current].ok_or("panel boundary does not close")?;
    }
    if current != 0 {
        return Err("panel boundary does not return to its anchor".into());
    }
    Ok(NativeQuad {
        mesh,
        source_ids: ids,
        faces,
        cycle,
        diagonal: diagonal.ok_or("panel has no shared indexed diagonal")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const POSITIONS: [[f32; 3]; 5] = [
        [0.0, 0.0, -0.0],
        [0.50, 0.0, 0.0],
        [0.50, 0.50, 0.0],
        [0.0, 0.50, 0.0],
        [0.50, -0.30, 0.0],
    ];
    const NORMALS: [[f32; 3]; 5] = [[-0.0, 0.0, 1.0]; 5];
    const UVS: [[f32; 2]; 5] = [
        [-0.0, -0.0],
        [1.0, 0.0],
        [0.8, 1.0],
        [0.0, 1.0],
        [0.0, 0.25],
    ];
    const INDICES: [u32; 9] = [1, 0, 4, 0, 1, 2, 0, 2, 3];

    #[test]
    fn native_panel_moves_geometry_preserves_all_original_records_and_splits_cap() {
        let p = recess(&POSITIONS, &NORMALS, &UVS, &INDICES, [2, 1], 0.2, 0.02)
            .expect("convex source panel");
        let bits = |a: &[[f32; 3]]| a.iter().map(|p| p.map(f32::to_bits)).collect::<Vec<_>>();
        assert_eq!(bits(&p.positions[..5]), bits(&POSITIONS));
        assert_eq!(bits(&p.normals[..5]), bits(&NORMALS));
        assert_eq!(
            p.uvs[..5]
                .iter()
                .map(|x| x.map(f32::to_bits))
                .collect::<Vec<_>>(),
            UVS.map(|x| x.map(f32::to_bits))
        );
        assert_eq!(p.positions.len(), 25);
        assert_eq!(&p.shell_indices[..3], &INDICES[..3]);
        assert_eq!(p.shell_indices.len(), 3 + 8 * 3);
        assert_eq!(&p.cap_indices, &[21, 22, 23, 21, 23, 24]);
        assert_eq!(p.positions[21], [0.05, 0.05, -0.02]);
        assert_eq!(p.uvs[21], [0.08, 0.10]);
        assert_eq!(p.uvs[24], [0.08, 0.90]);
        for i in 0..4 {
            let base = 5 + 4 * i;
            let j = (i + 1) % 4;
            assert_eq!(
                p.positions[base].map(f32::to_bits),
                POSITIONS[i].map(f32::to_bits)
            );
            assert_eq!(
                p.positions[base + 1].map(f32::to_bits),
                POSITIONS[j].map(f32::to_bits)
            );
            assert_eq!(p.uvs[base].map(f32::to_bits), UVS[i].map(f32::to_bits));
            assert_eq!(p.positions[base + 2], p.positions[21 + j]);
            assert_eq!(p.positions[base + 3], p.positions[21 + i]);
            assert!(p.normals[base].map(f32::to_bits) != p.normals[21].map(f32::to_bits));
            assert!((vec(p.normals[base]).len() - 1.0).abs() < 1e-6);
        }
        let mut covered_projected_area = 0.0;
        for face in p.shell_indices[3..]
            .chunks_exact(3)
            .chain(p.cap_indices.chunks_exact(3))
        {
            let a = vec(p.positions[face[0] as usize]);
            let b = vec(p.positions[face[1] as usize]);
            let c = vec(p.positions[face[2] as usize]);
            let cross = (b - a).cross(c - a);
            assert!(cross.z > 0.0, "new triangles retain outward winding");
            covered_projected_area += cross.z * 0.5;
            for id in face {
                let stored = vec(p.normals[*id as usize]);
                assert!(cross.normalized().dot(stored) > 0.999_999);
            }
        }
        assert!((covered_projected_area - 0.25).abs() < 1e-12);
        let measured = p.evidence["measuredDepthM"]
            .as_f64()
            .expect("depth evidence");
        assert!((measured - 0.020).abs() < 1e-8);
        let ordered = recess(&POSITIONS, &NORMALS, &UVS, &INDICES, [1, 2], 0.2, 0.02)
            .expect("the selection order is immaterial");
        assert_eq!(p.shell_indices, ordered.shell_indices);
        assert_eq!(p.cap_indices, ordered.cap_indices);
        assert_eq!(p.evidence, ordered.evidence);
    }

    #[test]
    fn supports_rotated_trapezoid_with_second_diagonal_and_opposite_side() {
        let points = [
            [0.0, 0.0, 0.0],
            [0.50, 0.0, 0.25],
            [0.375, 0.50, 0.0625],
            [0.0, 0.50, -0.125],
        ];
        let p = recess(
            &points,
            &NORMALS[..4],
            &UVS[..4],
            &[0, 3, 1, 1, 3, 2],
            [0, 1],
            0.2,
            0.04,
        )
        .expect("the opposite face and unbalanced diagonals are supported");
        assert!(p.normals[20][2] < -0.8);
        let cap_normal = vec(p.normals[20]);
        for &i in &p.cap_indices {
            let depth = -(vec(p.positions[i as usize]) - vec(points[0])).dot(cap_normal);
            assert!((depth - 0.04).abs() < 3e-8);
        }
        // Diagonal 1->3 has the intersection at 4/7 of its length.
        // The UV at source corner 0 therefore insets toward (3/7, 4/7).
        let uv = p.uvs[20];
        assert!((uv[0] - 0.2 * 3.0 / 7.0).abs() < 1e-7);
        assert!((uv[1] - 0.2 * 4.0 / 7.0).abs() < 1e-7);
    }

    #[test]
    fn refuses_unshared_seam_wrong_winding_and_nonmanifold_diagonal() {
        let dup = [
            POSITIONS[0],
            POSITIONS[1],
            POSITIONS[2],
            POSITIONS[3],
            POSITIONS[0],
        ];
        assert!(
            recess(&dup, &NORMALS, &UVS, &[0, 1, 2, 4, 2, 3], [0, 1], 0.2, 0.02)
                .expect_err("coincident seam IDs are not shared")
                .contains("indexed edge")
        );
        assert!(recess(
            &POSITIONS,
            &NORMALS,
            &UVS,
            &[0, 1, 2, 0, 3, 2],
            [0, 1],
            0.2,
            0.02
        )
        .expect_err("same diagonal winding")
        .contains("winding"));
        assert!(recess(
            &POSITIONS,
            &NORMALS,
            &UVS,
            &[0, 1, 2, 0, 2, 3, 2, 0, 4],
            [0, 1],
            0.2,
            0.02
        )
        .expect_err("a third face cannot use the selected diagonal")
        .contains("unselected triangle"));
    }

    #[test]
    fn refuses_concave_warped_deep_and_unrepresentable_recesses() {
        let mut p = POSITIONS;
        p[2] = [0.17, 0.17, 0.0];
        assert!(recess(&p, &NORMALS, &UVS, &INDICES, [1, 2], 0.2, 0.02)
            .expect_err("a concave quad is not editable")
            .contains("convex"));
        p = POSITIONS;
        p[3][2] = 0.001;
        assert!(recess(&p, &NORMALS, &UVS, &INDICES, [1, 2], 0.2, 0.02)
            .expect_err("a twisted quad is not editable")
            .contains("coplanar"));
        p = POSITIONS.map(|p| p.map(|x| x * 0.1));
        assert!(recess(&p, &NORMALS, &UVS, &INDICES, [1, 2], 0.2, 0.04)
            .expect_err("not shallow relative to the nearest edge")
            .contains("nearest rim"));
        p = POSITIONS.map(|[x, y, _]| [x, y, 1.0e7]);
        assert!(recess(&p, &NORMALS, &UVS, &INDICES, [1, 2], 0.2, 0.02)
            .expect_err("a bulge that rounds away is not an edit")
            .contains("f32"));
    }

    #[test]
    fn malformed_input_does_not_panic_or_get_repaired_silently() {
        assert!(recess(&POSITIONS, &NORMALS[..4], &UVS, &INDICES, [1, 2], 0.2, 0.02).is_err());
        assert!(recess(
            &POSITIONS,
            &NORMALS,
            &UVS,
            &[0, 1, u32::MAX],
            [1, 2],
            0.2,
            0.02
        )
        .is_err());
        assert!(recess(
            &POSITIONS,
            &NORMALS,
            &UVS,
            &INDICES,
            [0, usize::MAX],
            0.2,
            0.02
        )
        .is_err());
        assert!(recess(&POSITIONS, &NORMALS, &UVS, &INDICES, [1, 2], f64::NAN, 0.02).is_err());
        assert!(recess(
            &POSITIONS,
            &NORMALS,
            &UVS,
            &INDICES,
            [1, 2],
            0.2,
            f64::INFINITY
        )
        .is_err());
    }
}
