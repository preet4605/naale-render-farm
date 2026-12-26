//! Analytic UV projections for `PolyMesh`.
//!
//! Assigns per-corner UVs (`Face::uvs`) using planar, box, triplanar, cylindrical,
//! or spherical projection. Every call overwrites `Face::uvs` for all faces.

use crate::math::Vec3;
use crate::mesh::PolyMesh;
use std::f64::consts::PI;

/// Projection mapping mode for [`uv_project`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UvProjection {
    Planar,
    Box,
    /// Per-face dominant-axis projection with `u` flipped on negative-facing normals.
    /// True multi-axis triplanar blending happens in a shader.
    Triplanar,
    Cylindrical,
    Spherical,
}

/// Parameters controlling [`uv_project`].
#[derive(Debug, Clone, PartialEq)]
pub struct UvProjectOpts {
    pub mode: UvProjection,
    /// Projection axis (`'x'`, `'y'`, or `'z'`). Used by `Planar` and `Cylindrical`.
    pub axis: char,
    /// Tiles per metre (`> 0`, finite) for `(u, v)`.
    pub scale: [f64; 2],
    /// UV offset added after scaling.
    pub offset: [f64; 2],
    /// Optional projection centre. `None` uses the mesh AABB centre.
    pub center: Option<[f64; 3]>,
}

/// Wrap seam-crossing `u` coordinates (in turn units, period `1.0`) for a single face.
#[inline]
fn fix_u_seam(us: &mut [f64]) {
    if us.len() < 2 {
        return;
    }
    let mut u_min = f64::INFINITY;
    let mut u_max = f64::NEG_INFINITY;
    for &u in us.iter() {
        u_min = u_min.min(u);
        u_max = u_max.max(u);
    }
    if u_max - u_min > 0.5 {
        let thresh = u_max - 0.5;
        for u in us.iter_mut() {
            if *u < thresh {
                *u += 1.0;
            }
        }
    }
}

/// Project `(x, y, z)` onto a planar axis pair `(u, v)` in Z-up coordinates.
#[inline]
fn planar_uv(p: Vec3, axis: char) -> (f64, f64) {
    match axis {
        'x' => (p.y, p.z),
        'y' => (-p.x, p.z),
        _ => (p.x, p.y),
    }
}

/// Pick the dominant axis of a Newell face normal and its sign (`true` if negative).
#[inline]
fn dominant_axis(n: Vec3) -> (char, bool) {
    let ax = n.x.abs();
    let ay = n.y.abs();
    let az = n.z.abs();
    if ax >= ay && ax >= az {
        ('x', n.x < 0.0)
    } else if ay >= az {
        ('y', n.y < 0.0)
    } else {
        ('z', n.z < 0.0)
    }
}

/// Project UVs onto every face of `mesh`, overwriting `Face::uvs`.
///
/// Returns the number of faces given UVs.
pub fn uv_project(mesh: &mut PolyMesh, opts: &UvProjectOpts) -> Result<usize, String> {
    if mesh.faces.is_empty() {
        return Err("uv_project: mesh has 0 faces".into());
    }
    if !matches!(opts.axis, 'x' | 'y' | 'z') {
        return Err(format!("uv_project: axis must be 'x', 'y', or 'z', got '{}'", opts.axis));
    }
    if !opts.scale[0].is_finite()
        || !opts.scale[1].is_finite()
        || opts.scale[0] <= 0.0
        || opts.scale[1] <= 0.0
    {
        return Err(format!(
            "uv_project: scale must be finite and > 0, got {:?}",
            opts.scale
        ));
    }
    if !opts.offset[0].is_finite() || !opts.offset[1].is_finite() {
        return Err(format!(
            "uv_project: offset must be finite, got {:?}",
            opts.offset
        ));
    }

    let center = opts
        .center
        .map(Vec3::from_array)
        .unwrap_or_else(|| mesh.aabb().center());
    let [sx, sy] = opts.scale;
    let [ox, oy] = opts.offset;
    let inv_two_pi = 1.0 / (2.0 * PI);
    let inv_pi = 1.0 / PI;

    let nfaces = mesh.faces.len();
    let mut face_normals: Vec<Vec3> = if matches!(opts.mode, UvProjection::Box | UvProjection::Triplanar)
    {
        (0..nfaces).map(|fi| mesh.face_normal(fi)).collect()
    } else {
        Vec::new()
    };
    let mut us_buf: Vec<f64> = Vec::new();
    let mut vs_buf: Vec<f64> = Vec::new();

    for fi in 0..nfaces {
        let f = &mesh.faces[fi];
        let k = f.verts.len();
        us_buf.clear();
        vs_buf.clear();
        us_buf.reserve(k);
        vs_buf.reserve(k);

        match opts.mode {
            UvProjection::Planar => {
                for &vi in &f.verts {
                    let (u, v) = planar_uv(mesh.verts[vi], opts.axis);
                    us_buf.push(u);
                    vs_buf.push(v);
                }
            }
            UvProjection::Box => {
                let (ax, _) = dominant_axis(face_normals[fi]);
                for &vi in &f.verts {
                    let (u, v) = planar_uv(mesh.verts[vi], ax);
                    us_buf.push(u);
                    vs_buf.push(v);
                }
            }
            UvProjection::Triplanar => {
                let (ax, neg) = dominant_axis(face_normals[fi]);
                for &vi in &f.verts {
                    let (u, v) = planar_uv(mesh.verts[vi], ax);
                    us_buf.push(if neg { -u } else { u });
                    vs_buf.push(v);
                }
            }
            UvProjection::Cylindrical => {
                for &vi in &f.verts {
                    let p = mesh.verts[vi] - center;
                    let (a, b, h) = match opts.axis {
                        'x' => (p.y, p.z, p.x),
                        'y' => (p.z, p.x, p.y),
                        _ => (p.x, p.y, p.z),
                    };
                    us_buf.push(b.atan2(a) * inv_two_pi);
                    vs_buf.push(h);
                }
                fix_u_seam(&mut us_buf);
            }
            UvProjection::Spherical => {
                for &vi in &f.verts {
                    let p = mesh.verts[vi] - center;
                    let r = p.len();
                    let u = p.y.atan2(p.x) * inv_two_pi;
                    let v = if r > 1e-18 {
                        (p.z / r).clamp(-1.0, 1.0).asin() * inv_pi + 0.5
                    } else {
                        0.5
                    };
                    us_buf.push(u);
                    vs_buf.push(v);
                }
                fix_u_seam(&mut us_buf);
            }
        }

        let uvs = (0..k)
            .map(|i| [(us_buf[i] * sx + ox) as f32, (vs_buf[i] * sy + oy) as f32])
            .collect();
        mesh.faces[fi].uvs = uvs;
    }

    // Silence unused-mut lint on release builds if compiler optimizes.
    face_normals.clear();
    Ok(nfaces)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primitives::{make_box, make_cylinder, make_plane, make_sphere};

    fn default_opts(mode: UvProjection) -> UvProjectOpts {
        UvProjectOpts {
            mode,
            axis: 'z',
            scale: [1.0, 1.0],
            offset: [0.0, 0.0],
            center: None,
        }
    }

    #[test]
    fn uv_planar_z_equals_xy() {
        let mut mesh = make_plane(4.0, 2.0, 2, 2, 1).unwrap();
        let n = uv_project(&mut mesh, &default_opts(UvProjection::Planar)).unwrap();
        assert_eq!(n, mesh.faces.len());
        for f in &mesh.faces {
            assert_eq!(f.uvs.len(), f.verts.len());
            for (ci, &vi) in f.verts.iter().enumerate() {
                let p = mesh.verts[vi];
                let [u, v] = f.uvs[ci];
                assert!((u - p.x as f32).abs() < 1e-5, "u={u} vs x={}", p.x);
                assert!((v - p.y as f32).abs() < 1e-5, "v={v} vs y={}", p.y);
            }
        }
    }

    #[test]
    fn uv_box_picks_dominant_axis() {
        let mut mesh = make_box(2.0, 3.0, 4.0, 1);
        uv_project(&mut mesh, &default_opts(UvProjection::Box)).unwrap();
        let mut found_plus_x = false;
        for fi in 0..mesh.faces.len() {
            let n = mesh.face_normal(fi);
            if n.x > 0.9 {
                found_plus_x = true;
                let f = &mesh.faces[fi];
                for (ci, &vi) in f.verts.iter().enumerate() {
                    let p = mesh.verts[vi];
                    let [u, v] = f.uvs[ci];
                    assert!((u - p.y as f32).abs() < 1e-5, "+X face u={u} vs y={}", p.y);
                    assert!((v - p.z as f32).abs() < 1e-5, "+X face v={v} vs z={}", p.z);
                }
            }
        }
        assert!(found_plus_x, "box should have a +X face");
    }

    #[test]
    fn uv_cylindrical_seam_continuous() {
        let mut mesh = make_cylinder(1.0, 2.0, 24, 1);
        uv_project(&mut mesh, &default_opts(UvProjection::Cylindrical)).unwrap();
        let mut checked = 0usize;
        for fi in 0..mesh.faces.len() {
            let n = mesh.face_normal(fi);
            // Side faces have normals perpendicular to Z.
            if n.z.abs() < 0.2 {
                checked += 1;
                let f = &mesh.faces[fi];
                let mut u_min = f32::INFINITY;
                let mut u_max = f32::NEG_INFINITY;
                for &[u, _] in &f.uvs {
                    u_min = u_min.min(u);
                    u_max = u_max.max(u);
                }
                assert!(
                    u_max - u_min <= 0.75,
                    "cylindrical side face {fi} u spread {} > 0.75",
                    u_max - u_min
                );
            }
        }
        assert!(checked > 0);
    }

    #[test]
    fn uv_spherical_range() {
        let mut mesh = make_sphere(1.5, 24, 12, 1);
        uv_project(&mut mesh, &default_opts(UvProjection::Spherical)).unwrap();
        for f in &mesh.faces {
            assert_eq!(f.uvs.len(), f.verts.len());
            for &[_, v] in &f.uvs {
                assert!(
                    (0.0..=1.0).contains(&v),
                    "spherical v={v} outside [0, 1]"
                );
            }
        }
    }

    #[test]
    fn uv_rejects_bad_scale() {
        let mut mesh = make_box(1.0, 1.0, 1.0, 1);
        for bad in [[0.0, 1.0], [1.0, -2.0], [f64::NAN, 1.0], [1.0, f64::INFINITY]] {
            let mut opts = default_opts(UvProjection::Planar);
            opts.scale = bad;
            assert!(
                uv_project(&mut mesh, &opts).is_err(),
                "expected Err for scale={bad:?}"
            );
        }
        let mut opts = default_opts(UvProjection::Planar);
        opts.axis = 'q';
        assert!(uv_project(&mut mesh, &opts).is_err());
        let mut empty = PolyMesh::new();
        assert!(uv_project(&mut empty, &default_opts(UvProjection::Planar)).is_err());
    }

    #[test]
    fn uv_planar_y_right_handed() {
        let mut mesh = make_box(2.0, 3.0, 4.0, 1);
        let mut opts = default_opts(UvProjection::Planar);
        opts.axis = 'y';
        let n = uv_project(&mut mesh, &opts).unwrap();
        assert_eq!(n, mesh.faces.len());
        for f in &mesh.faces {
            assert_eq!(f.uvs.len(), f.verts.len());
            for (ci, &vi) in f.verts.iter().enumerate() {
                let p = mesh.verts[vi];
                let [u, v] = f.uvs[ci];
                assert!((u - (-p.x) as f32).abs() < 1e-5, "u={u} vs -x={}", -p.x);
                assert!((v - p.z as f32).abs() < 1e-5, "v={v} vs z={}", p.z);
            }
        }
        opts.offset = [f64::NAN, 0.0];
        assert!(uv_project(&mut mesh, &opts).is_err());
    }
}
