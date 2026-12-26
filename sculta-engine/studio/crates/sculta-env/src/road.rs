//! Procedural road mesh generator with asphalt, curbs, sidewalks, and arc-length UVs.
//! Pure Rust, zero dependencies, deterministic.

use crate::building::EnvMesh;

const CURB_WIDTH: f32 = 0.18;
const DUP_EPS_SQ: f32 = 1e-8;

/// Parameters for generating a road mesh along a 3D polyline.
#[derive(Clone, Copy, Debug)]
pub struct RoadSpec {
    pub width: f32,
    pub sidewalk_width: f32,
    pub curb_height: f32,
    pub thickness: f32,
    pub z_offset: f32,
}

impl Default for RoadSpec {
    fn default() -> Self {
        Self {
            width: 7.0,
            sidewalk_width: 2.0,
            curb_height: 0.14,
            thickness: 0.15,
            z_offset: 0.0,
        }
    }
}

fn new_mesh(tag: &'static str) -> EnvMesh {
    EnvMesh {
        positions: Vec::new(),
        uvs: Vec::new(),
        indices: Vec::new(),
        tag,
    }
}

#[allow(clippy::too_many_arguments)]
fn push_quad(
    out: &mut EnvMesh,
    p0: [f32; 3],
    p1: [f32; 3],
    p2: [f32; 3],
    p3: [f32; 3],
    uv0: [f32; 2],
    uv1: [f32; 2],
    uv2: [f32; 2],
    uv3: [f32; 2],
) {
    let base = out.positions.len() as u32;
    out.positions.extend_from_slice(&[p0, p1, p2, p3]);
    out.uvs.extend_from_slice(&[uv0, uv1, uv2, uv3]);
    out.indices
        .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

/// Generate CCW-outward road meshes (`"asphalt"`, optional `"curb"`, optional `"sidewalk"`)
/// swept along `path` with continuous arc-length UVs.
pub fn generate_road_mesh(path: &[[f32; 3]], spec: &RoadSpec) -> Result<Vec<EnvMesh>, String> {
    if path.len() < 2 {
        return Err("road path must contain at least 2 points".to_string());
    }
    if !spec.width.is_finite() || spec.width <= 0.0 {
        return Err("road width must be finite and > 0".to_string());
    }
    if !spec.sidewalk_width.is_finite() || spec.sidewalk_width < 0.0 {
        return Err("sidewalk_width must be finite and >= 0".to_string());
    }
    if !spec.curb_height.is_finite() || spec.curb_height < 0.0 {
        return Err("curb_height must be finite and >= 0".to_string());
    }
    if !spec.thickness.is_finite() || spec.thickness <= 0.0 {
        return Err("road thickness must be finite and > 0".to_string());
    }
    if !spec.z_offset.is_finite() {
        return Err("road z_offset must be finite".to_string());
    }

    let mut stations: Vec<[f32; 3]> = Vec::with_capacity(path.len());
    for &p in path {
        if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
            return Err("road path contains non-finite coordinate".to_string());
        }
        if let Some(prev) = stations.last() {
            let dx = p[0] - prev[0];
            let dy = p[1] - prev[1];
            let dz = p[2] - prev[2];
            if dx * dx + dy * dy + dz * dz < DUP_EPS_SQ {
                continue;
            }
        }
        stations.push(p);
    }

    if stations.len() < 2 {
        return Err("road path must contain at least 2 distinct points".to_string());
    }

    let n = stations.len();
    let mut seg_dirs: Vec<[f32; 2]> = Vec::with_capacity(n - 1);
    for i in 0..(n - 1) {
        let dx = stations[i + 1][0] - stations[i][0];
        let dy = stations[i + 1][1] - stations[i][1];
        let len = (dx * dx + dy * dy).sqrt();
        if len > 1e-6 {
            seg_dirs.push([dx / len, dy / len]);
        } else if let Some(&last_dir) = seg_dirs.last() {
            seg_dirs.push(last_dir);
        } else {
            seg_dirs.push([0.0, 1.0]);
        }
    }

    // Mitered horizontal right vectors: r = (ty, -tx), miter scale clamped <= 2.2.
    let mut rights: Vec<[f32; 2]> = Vec::with_capacity(n);
    for i in 0..n {
        let t = if i == 0 {
            seg_dirs[0]
        } else if i == n - 1 {
            seg_dirs[n - 2]
        } else {
            let sx = seg_dirs[i - 1][0] + seg_dirs[i][0];
            let sy = seg_dirs[i - 1][1] + seg_dirs[i][1];
            let slen = (sx * sx + sy * sy).sqrt();
            if slen > 1e-5 {
                [sx / slen, sy / slen]
            } else {
                seg_dirs[i]
            }
        };
        let rx = t[1];
        let ry = -t[0];
        let ref_dir = if i < n - 1 { seg_dirs[i] } else { seg_dirs[n - 2] };
        let nx = ref_dir[1];
        let ny = -ref_dir[0];
        let dot = (rx * nx + ry * ny).abs();
        let scale = if dot > 1e-4 {
            (1.0 / dot).min(2.2)
        } else {
            1.0
        };
        rights.push([rx * scale, ry * scale]);
    }

    // Cumulative arc-length in metres.
    let mut arc: Vec<f32> = Vec::with_capacity(n);
    arc.push(0.0);
    for i in 1..n {
        let dx = stations[i][0] - stations[i - 1][0];
        let dy = stations[i][1] - stations[i - 1][1];
        let dz = stations[i][2] - stations[i - 1][2];
        let d = (dx * dx + dy * dy + dz * dz).sqrt();
        arc.push(arc[i - 1] + d);
    }

    let half_w = spec.width * 0.5;
    let has_sidewalk = spec.sidewalk_width > 0.0;
    let has_curb = has_sidewalk && spec.curb_height > 0.0;
    let curb_w = if has_curb {
        CURB_WIDTH.min(spec.sidewalk_width)
    } else {
        0.0
    };
    let outer_off = half_w + spec.sidewalk_width;
    let curb_outer_off = half_w + curb_w;

    let mut asphalt = new_mesh("asphalt");
    let mut curb = new_mesh("curb");
    let mut sidewalk = new_mesh("sidewalk");

    let pt = |i: usize, offset: f32, z: f32| -> [f32; 3] {
        [
            stations[i][0] + rights[i][0] * offset,
            stations[i][1] + rights[i][1] * offset,
            z,
        ]
    };

    for i in 0..(n - 1) {
        let j = i + 1;
        let v0 = arc[i] / spec.width;
        let v1 = arc[j] / spec.width;
        let z0 = stations[i][2] + spec.z_offset;
        let z1 = stations[j][2] + spec.z_offset;
        let zb0 = z0 - spec.thickness;
        let zb1 = z1 - spec.thickness;

        // Asphalt top (+Z), bottom (-Z), and side skirts.
        let al0 = pt(i, -half_w, z0);
        let ar0 = pt(i, half_w, z0);
        let al1 = pt(j, -half_w, z1);
        let ar1 = pt(j, half_w, z1);
        push_quad(
            &mut asphalt,
            al0,
            ar0,
            ar1,
            al1,
            [0.0, v0],
            [1.0, v0],
            [1.0, v1],
            [0.0, v1],
        );

        let alb0 = pt(i, -half_w, zb0);
        let arb0 = pt(i, half_w, zb0);
        let alb1 = pt(j, -half_w, zb1);
        let arb1 = pt(j, half_w, zb1);
        push_quad(
            &mut asphalt,
            arb0,
            alb0,
            alb1,
            arb1,
            [1.0, v0],
            [0.0, v0],
            [0.0, v1],
            [1.0, v1],
        );
        // Left side skirt (-right).
        push_quad(
            &mut asphalt,
            alb1,
            alb0,
            al0,
            al1,
            [0.0, v1],
            [0.0, v0],
            [spec.thickness / spec.width, v0],
            [spec.thickness / spec.width, v1],
        );
        // Right side skirt (+right).
        push_quad(
            &mut asphalt,
            arb0,
            arb1,
            ar1,
            ar0,
            [0.0, v0],
            [0.0, v1],
            [spec.thickness / spec.width, v1],
            [spec.thickness / spec.width, v0],
        );

        let zc0 = z0 + spec.curb_height;
        let zc1 = z1 + spec.curb_height;

        if has_curb {
            let curb_u_r = spec.curb_height / spec.width;
            let curb_u_t = curb_w / spec.width;

            // Left curb: inner riser facing +right (towards road) + top cap.
            let lc_in0 = pt(i, -half_w, zc0);
            let lc_in1 = pt(j, -half_w, zc1);
            let lc_out0 = pt(i, -curb_outer_off, zc0);
            let lc_out1 = pt(j, -curb_outer_off, zc1);
            push_quad(
                &mut curb,
                al0,
                al1,
                lc_in1,
                lc_in0,
                [0.0, v0],
                [0.0, v1],
                [curb_u_r, v1],
                [curb_u_r, v0],
            );
            push_quad(
                &mut curb,
                lc_out0,
                lc_in0,
                lc_in1,
                lc_out1,
                [0.0, v0],
                [curb_u_t, v0],
                [curb_u_t, v1],
                [0.0, v1],
            );

            // Right curb: inner riser facing -right (towards road) + top cap.
            let rc_in0 = pt(i, half_w, zc0);
            let rc_in1 = pt(j, half_w, zc1);
            let rc_out0 = pt(i, curb_outer_off, zc0);
            let rc_out1 = pt(j, curb_outer_off, zc1);
            push_quad(
                &mut curb,
                ar1,
                ar0,
                rc_in0,
                rc_in1,
                [0.0, v1],
                [0.0, v0],
                [curb_u_r, v0],
                [curb_u_r, v1],
            );
            push_quad(
                &mut curb,
                rc_in0,
                rc_out0,
                rc_out1,
                rc_in1,
                [0.0, v0],
                [curb_u_t, v0],
                [curb_u_t, v1],
                [0.0, v1],
            );
        }

        if has_sidewalk {
            let sw_span = spec.sidewalk_width - curb_w;
            let sw_u = (sw_span / spec.width).max(0.0);
            let drop_u = (spec.curb_height + spec.thickness) / spec.width;

            let lsw_in0 = pt(i, -curb_outer_off, zc0);
            let lsw_in1 = pt(j, -curb_outer_off, zc1);
            let lsw_out0 = pt(i, -outer_off, zc0);
            let lsw_out1 = pt(j, -outer_off, zc1);
            let lsw_b0 = pt(i, -outer_off, zb0);
            let lsw_b1 = pt(j, -outer_off, zb1);

            if sw_span > 1e-5 {
                push_quad(
                    &mut sidewalk,
                    lsw_out0,
                    lsw_in0,
                    lsw_in1,
                    lsw_out1,
                    [0.0, v0],
                    [sw_u, v0],
                    [sw_u, v1],
                    [0.0, v1],
                );
            }
            // Left outer drop skirt (-right).
            push_quad(
                &mut sidewalk,
                lsw_b1,
                lsw_b0,
                lsw_out0,
                lsw_out1,
                [0.0, v1],
                [0.0, v0],
                [drop_u, v0],
                [drop_u, v1],
            );

            let rsw_in0 = pt(i, curb_outer_off, zc0);
            let rsw_in1 = pt(j, curb_outer_off, zc1);
            let rsw_out0 = pt(i, outer_off, zc0);
            let rsw_out1 = pt(j, outer_off, zc1);
            let rsw_b0 = pt(i, outer_off, zb0);
            let rsw_b1 = pt(j, outer_off, zb1);

            if sw_span > 1e-5 {
                push_quad(
                    &mut sidewalk,
                    rsw_in0,
                    rsw_out0,
                    rsw_out1,
                    rsw_in1,
                    [0.0, v0],
                    [sw_u, v0],
                    [sw_u, v1],
                    [0.0, v1],
                );
            }
            // Right outer drop skirt (+right).
            push_quad(
                &mut sidewalk,
                rsw_b0,
                rsw_b1,
                rsw_out1,
                rsw_out0,
                [0.0, v0],
                [0.0, v1],
                [drop_u, v1],
                [drop_u, v0],
            );
        }
    }

    let mut out = Vec::with_capacity(3);
    for bucket in [asphalt, curb, sidewalk] {
        if !bucket.indices.is_empty() {
            out.push(bucket);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn road_curved_polyline_produces_asphalt_curb_sidewalk_with_uvs() {
        let path = [
            [0.0, 0.0, 0.0],
            [0.0, 10.0, 0.0],
            [5.0, 18.0, 0.5],
            [15.0, 22.0, 1.0],
            [25.0, 22.0, 1.0],
        ];
        let spec = RoadSpec::default();
        let meshes = generate_road_mesh(&path, &spec).unwrap();
        let tags: Vec<&str> = meshes.iter().map(|m| m.tag).collect();
        for required in ["asphalt", "curb", "sidewalk"] {
            assert!(
                tags.contains(&required),
                "missing bucket {required} in {tags:?}"
            );
        }
        for m in &meshes {
            assert_eq!(m.positions.len(), m.uvs.len(), "uv mismatch in {}", m.tag);
            assert!(
                !m.indices.is_empty() && m.indices.len() % 3 == 0,
                "invalid indices in {}",
                m.tag
            );
            for p in &m.positions {
                assert!(p.iter().all(|v| v.is_finite()));
            }
            for uv in &m.uvs {
                assert!(uv.iter().all(|v| v.is_finite()));
            }
            for &idx in &m.indices {
                assert!((idx as usize) < m.positions.len());
            }
        }
        let asphalt = meshes.iter().find(|m| m.tag == "asphalt").unwrap();
        let max_v = asphalt
            .uvs
            .iter()
            .map(|uv| uv[1])
            .fold(0.0_f32, f32::max);
        assert!(max_v > 1.0, "expected continuous arc-length v > 1, got {max_v}");
    }

    #[test]
    fn road_rejects_short_or_bad_input() {
        let spec = RoadSpec::default();
        assert!(generate_road_mesh(&[], &spec).is_err());
        assert!(generate_road_mesh(&[[0.0, 0.0, 0.0]], &spec).is_err());
        assert!(generate_road_mesh(&[[0.0, 0.0, 0.0], [0.0, 0.0, 0.0]], &spec).is_err());
        assert!(generate_road_mesh(&[[f32::NAN, 0.0, 0.0], [1.0, 0.0, 0.0]], &spec).is_err());

        let valid_path = [[0.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
        assert!(generate_road_mesh(
            &valid_path,
            &RoadSpec {
                width: 0.0,
                ..spec
            }
        )
        .is_err());
        assert!(generate_road_mesh(
            &valid_path,
            &RoadSpec {
                thickness: -1.0,
                ..spec
            }
        )
        .is_err());
        assert!(generate_road_mesh(
            &valid_path,
            &RoadSpec {
                sidewalk_width: -0.5,
                ..spec
            }
        )
        .is_err());
        assert!(generate_road_mesh(
            &valid_path,
            &RoadSpec {
                curb_height: -0.1,
                ..spec
            }
        )
        .is_err());
    }
}
