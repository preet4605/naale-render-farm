//! Use the existing Sculta GLB scene exporter (unchanged). Charts are welded
//! in the native shell topology; UV seams and their corner frames are retained
//! when Sculta packs the exported vertex streams.
use super::{bake, Stone};
use sculta_core::export::write_scene_glb_bytes_with_options;
use sculta_core::instancing::{GlbSceneOptions, SceneExportNode, Trs};
use sculta_core::math::Vec3;
use sculta_core::{Material, PolyMesh, Texture, Unit};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

pub(super) struct Written {
    pub bytes: Vec<u8>,
    pub triangles: usize,
}

fn exported_count(glb: &[u8]) -> Result<usize, String> {
    if glb.len() < 20 || &glb[..4] != b"glTF" {
        return Err("Sculta exporter did not produce a binary glTF file".into());
    }
    let n = u32::from_le_bytes(
        glb[12..16]
            .try_into()
            .map_err(|_| "invalid GLB chunk header")?,
    ) as usize;
    let header: serde_json::Value =
        serde_json::from_slice(glb.get(20..20 + n).ok_or("short GLB JSON")?)
            .map_err(|err| format!("read back written GLB JSON: {err}"))?;
    let accessor = header["accessors"].as_array().ok_or("no GLB accessors")?;
    let meshes = header["meshes"].as_array().ok_or("no GLB meshes")?;
    let mut sum = 0usize;
    for mesh in meshes {
        for prim in mesh["primitives"]
            .as_array()
            .ok_or("no GLB mesh primitives")?
        {
            let index = prim["indices"]
                .as_u64()
                .ok_or("expected indexed triangles")? as usize;
            let count = accessor
                .get(index)
                .and_then(|a| a["count"].as_u64())
                .ok_or("bad GLB index count")? as usize;
            if count % 3 != 0 || !(prim["mode"].is_null() || prim["mode"].as_u64() == Some(4)) {
                return Err("export did not emit indexed triangle lists".into());
            }
            sum = sum
                .checked_add(count / 3)
                .ok_or("GLB triangle count overflow")?;
        }
    }
    Ok(sum)
}

pub(super) fn glb(
    stones: &[Stone],
    rects: &[bake::Rect],
    map: Option<&[u8]>,
) -> Result<Written, String> {
    if stones.is_empty() || rects.len() != stones.len() * 6 {
        return Err("chart layout does not cover all six charts of each stone".into());
    }
    let tex = map.map(|png| Texture {
        name: "sculta_charted_arch_linear_tangent_normals".into(),
        mime: "image/png",
        data: Arc::from(png),
        sampler: [9729, 9729, 33071, 33071],
    });
    let mut meshes = Vec::with_capacity(stones.len());
    let mut count = 0usize;
    for (s, stone) in stones.iter().enumerate() {
        if stone.charts.len() != 6 {
            return Err(format!("{} is not a six-chart shell", stone.id));
        }
        let mut mesh = PolyMesh::new();
        mesh.materials.push(Material {
            name: format!("sandstone_{}", stone.id),
            color: [
                stone.color_srgb[0],
                stone.color_srgb[1],
                stone.color_srgb[2],
                1.0,
            ],
            metallic: 0.0,
            roughness: 0.90,
            normal_tex: tex.clone(),
            ..Material::default()
        });
        let mut welded = HashMap::new();
        let mut edges: BTreeMap<(usize, usize), (u32, i32)> = BTreeMap::new();
        let mut signed_volume6 = 0.0_f64;
        for (c, chart) in stone.charts.iter().enumerate() {
            let n = chart.n;
            let stride = n + 1;
            let rect = &rects[s * 6 + c];
            if n == 0
                || chart.positions.len() != stride * stride
                || chart.normals.len() != chart.positions.len()
            {
                return Err(format!("bad native chart layout {}:{c}", stone.id));
            }
            let mut vertices = Vec::with_capacity(chart.positions.len());
            for p in &chart.positions {
                if p.iter().any(|q| !q.is_finite() || q.abs() >= 12.0) {
                    return Err("charted vertex exceeds bounded native profile".into());
                }
                // 10 nm roundoff welding joins matching generated chart edges. Attribute
                // discontinuities deliberately stay per corner. Independent GLB checks
                // measure the coarser f32 geometry, not this in-memory weld identity.
                let key = p.map(|q| (q * 1e8).round() as i64);
                let i = *welded
                    .entry(key)
                    .or_insert_with(|| mesh.add_vert(Vec3::new(p[0], p[1], p[2])));
                vertices.push(i);
            }
            let mut frame = Vec::with_capacity(vertices.len());
            for j in 0..=n {
                for i in 0..=n {
                    let [u, v] = rect.uv(i as f64 / n as f64, j as f64 / n as f64);
                    let normal = chart.normals[j * stride + i].map(|x| x as f32);
                    // Internal Face UV uses V-up and baseline GLB export flips it to
                    // V-down for image addressing. Keep the authored normal basis sign:
                    // glTF normal-map +Y is image-up, independent of PNG row direction.
                    let tangent = bake::tangent(chart, i, j)?.map(|x| x as f32);
                    frame.push(([u as f32, (1.0 - v) as f32], normal, tangent));
                }
            }
            for j in 0..n {
                for i in 0..n {
                    let a = j * stride + i;
                    let b = a + 1;
                    let c = b + stride;
                    let d = a + stride;
                    for corners in [[a, b, c], [a, c, d]] {
                        let face_vertices = corners.map(|k| vertices[k]);
                        let [va, vb, vc] = face_vertices.map(|k| mesh.verts[k]);
                        if (vb - va).cross(vc - va).len_sq() <= 1e-24 {
                            return Err(format!("collapsed face in {}", stone.id));
                        }
                        signed_volume6 += va.dot(vb.cross(vc));
                        for (v, w) in [
                            (face_vertices[0], face_vertices[1]),
                            (face_vertices[1], face_vertices[2]),
                            (face_vertices[2], face_vertices[0]),
                        ] {
                            let (key, sign) = if v < w { ((v, w), 1) } else { ((w, v), -1) };
                            let acc = edges.entry(key).or_insert((0, 0));
                            acc.0 += 1;
                            acc.1 += sign;
                        }
                        let idx =
                            mesh.add_face(face_vertices.as_slice(), 0, Some("game_export_stone"));
                        let face = &mut mesh.faces[idx];
                        for (uv, normal, tangent) in corners.map(|k| frame[k]) {
                            face.uvs.push(uv);
                            face.normals.push(normal);
                            face.tangents.push(tangent);
                        }
                        count += 1;
                    }
                }
            }
        }
        if edges.values().any(|&entry| entry != (2, 0)) || signed_volume6 <= 1e-9 {
            return Err(format!(
                "{} is not a consistently outward closed shell after chart welding",
                stone.id
            ));
        }
        meshes.push(Arc::new(mesh));
    }
    let nodes: Vec<_> = stones
        .iter()
        .zip(&meshes)
        .map(|(stone, mesh)| SceneExportNode {
            name: &stone.id,
            group: None,
            mesh,
            trs: Trs::IDENTITY,
        })
        .collect();
    let options = GlbSceneOptions {
        yup: false,
        deduplicate: false,
        gpu_instancing: false,
        preserve_node_names: true,
    };
    let bytes = write_scene_glb_bytes_with_options(&nodes, Unit::Meter, options)
        .map_err(|err| format!("native Sculta GLB export failed: {err}"))?;
    if exported_count(&bytes)? != count {
        return Err("Sculta writer dropped or added triangles".into());
    }
    Ok(Written {
        bytes,
        triangles: count,
    })
}
