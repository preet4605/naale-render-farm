//! Procedural terrain heightfields, closed watertight terrain meshes, splat colours,
//! and terrain-aware scatter helpers.

use std::collections::BTreeMap;

use smallvec::smallvec;

use crate::math::Vec3;
use crate::mesh::PolyMesh;

pub use sculta_env::building::{
    generate_building, generate_city, BoxKind, BoxOut, BuildingSpec, DetailedBuildingOpts,
    RoofStyle,
};
pub use sculta_env::scatter::{ScatterOpts, ScatterPoint};
pub use sculta_env::terrain::Heightfield;
pub use sculta_env::{botanical, flora, mesh_scatter, road, water};

/// Parameters describing a generated terrain heightfield solid.
#[derive(Debug, Clone, PartialEq)]
pub struct TerrainSpec {
    pub w: usize,
    pub h: usize,
    pub cell: f64,
    pub height: f64,
    pub scale: f64,
    pub seed: u32,
    pub octaves: u32,
    /// Number of hydraulic erosion droplets (0 disables erosion).
    pub erode: u32,
    /// Solid thickness below the lowest terrain sample (default 1.0).
    pub base: f64,
    pub origin: [f64; 3],
}

/// Exponential height fog settings (metres; density per metre; display sRGB colour).
#[derive(Debug, Clone, PartialEq)]
pub struct FogSpec {
    pub density: f64,
    pub height_falloff: f64,
    pub color: [f64; 3],
    pub start: f64,
}

/// 3D heterogeneous cloud/smoke volume specification bridged to `sculta_render::pt::NoiseVolume`.
#[derive(Debug, Clone, PartialEq)]
pub struct NoiseCloudSpec {
    pub name: String,
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub is_sphere: bool,
    pub density: f64,
    pub noise_scale: f64,
    pub octaves: u32,
    pub coverage: f64,
    pub height_falloff: f64,
    pub anisotropy: f64,
    pub albedo: [f64; 3],
    pub emission: [f64; 3],
    pub step_size: f64,
    pub max_steps: usize,
    pub seed: u32,
}

/// Advisory native plant-generation receipt; geometry itself remains editable.
#[derive(Debug, Clone, PartialEq)]
pub struct BotanicalRecord {
    pub species: String,
    pub lod: String,
    pub stems: usize,
    pub blades: usize,
    pub triangles: usize,
    pub max_socket_error_m: f32,
}
/// Scene-level environment metadata (terrains registered by `terrain(...)`, fog by `fog(...)`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SceneEnv {
    pub terrains: BTreeMap<String, TerrainSpec>,
    pub fog: Option<FogSpec>,
    pub clouds: Vec<NoiseCloudSpec>,
    /// CLI sets this before authoring, so a shot's complete geometry has one fixed tier.
    pub botanical_default_lod: Option<botanical::Lod>,
    pub botanical_plants: BTreeMap<String, BotanicalRecord>,
}

/// Append `asset.extras.sculta_fog` to an exported scene `.glb` when fog is set.
/// Returns the input unchanged byte-for-byte when `fog` is `None`.
pub fn add_glb_fog(glb: &[u8], fog: &Option<FogSpec>) -> Result<Vec<u8>, String> {
    let Some(f) = fog else {
        return Ok(glb.to_vec());
    };
    let color_lin = [
        crate::export::srgb_to_linear(f.color[0] as f32),
        crate::export::srgb_to_linear(f.color[1] as f32),
        crate::export::srgb_to_linear(f.color[2] as f32),
    ];
    crate::export_opts::patch_glb_json(glb, |root| {
        root["asset"]["extras"]["sculta_fog"] = serde_json::json!({
            "density": f.density,
            "height_falloff": f.height_falloff,
            "color": color_lin,
            "start": f.start,
        });
    })
}

const GRASS_COLOR: [f32; 3] = [0.25, 0.45, 0.18];
const ROCK_COLOR: [f32; 3] = [0.45, 0.42, 0.40];
const SNOW_COLOR: [f32; 3] = [0.95, 0.95, 0.97];

/// Deterministically generate the heightfield for `spec`.
///
/// Uses `sculta_tex::noise::fbm` (whose output is in `[-1, 1]`), remapped to `[0, 1]`
/// and scaled by `spec.height`, followed by hydraulic erosion when `spec.erode > 0`.
pub fn heightfield(spec: &TerrainSpec) -> Heightfield {
    let scale = spec.scale as f32;
    let height = spec.height as f32;
    let seed = spec.seed;
    let octaves = spec.octaves;
    let mut hf = Heightfield::from_fn(spec.w, spec.h, spec.cell as f32, |x, y| {
        let raw = sculta_tex::noise::fbm(seed, [x * scale, y * scale, 0.0], octaves, 2.0, 0.5);
        let norm = (raw * 0.5 + 0.5).clamp(0.0, 1.0);
        height * norm
    });
    if spec.erode > 0 {
        hf.erode(spec.seed, spec.erode, 64);
    }
    hf
}

/// Scatter points onto the terrain described by `spec`.
pub fn scatter_terrain(spec: &TerrainSpec, opts: &ScatterOpts) -> Vec<ScatterPoint> {
    let hf = heightfield(spec);
    sculta_env::scatter::scatter_on_terrain(&hf, opts)
}

fn validate_spec(spec: &TerrainSpec) -> Result<(), String> {
    if !(2..=256).contains(&spec.w) || !(2..=256).contains(&spec.h) {
        return Err(format!(
            "terrain dimensions w, h must be in 2..=256 (got w={}, h={})",
            spec.w, spec.h
        ));
    }
    if !spec.cell.is_finite() || spec.cell <= 0.0 {
        return Err(format!("terrain cell must be finite and > 0 (got {})", spec.cell));
    }
    if !spec.height.is_finite() || spec.height < 0.0 {
        return Err(format!(
            "terrain height must be finite and >= 0 (got {})",
            spec.height
        ));
    }
    if !spec.scale.is_finite() || spec.scale <= 0.0 {
        return Err(format!("terrain scale must be finite and > 0 (got {})", spec.scale));
    }
    if !(1..=8).contains(&spec.octaves) {
        return Err(format!("terrain octaves must be in 1..=8 (got {})", spec.octaves));
    }
    if !spec.base.is_finite() || spec.base <= 0.0 {
        return Err(format!("terrain base must be finite and > 0 (got {})", spec.base));
    }
    if spec.origin.iter().any(|c| !c.is_finite()) {
        return Err("terrain origin must be finite".to_string());
    }
    Ok(())
}

/// Build a closed, watertight solid `PolyMesh` from `spec` with per-face splat colours.
pub fn terrain_mesh(spec: &TerrainSpec) -> Result<PolyMesh, String> {
    terrain_mesh_with_paint(spec, true)
}

/// Build a closed, watertight solid `PolyMesh` from `spec`, optionally painting splat colours.
pub fn terrain_mesh_with_paint(spec: &TerrainSpec, paint: bool) -> Result<PolyMesh, String> {
    validate_spec(spec)?;
    let hf = heightfield(spec);
    let w = spec.w;
    let h = spec.h;
    let cell = spec.cell;
    let [ox, oy, oz] = spec.origin;

    let min_z = hf
        .z
        .iter()
        .copied()
        .fold(f32::INFINITY, f32::min) as f64;
    let min_z = if min_z.is_finite() { min_z } else { 0.0 };
    let bot_z = oz + min_z - spec.base;

    let op_id: u32 = 1;
    let mut m = PolyMesh::new();

    // Top surface vertices: row-major (j * w + i).
    let mut top = Vec::with_capacity(w * h);
    for j in 0..h {
        let y = oy + j as f64 * cell;
        for i in 0..w {
            let x = ox + i as f64 * cell;
            let z = oz + f64::from(hf.z[j * w + i]);
            top.push(m.add_vert(Vec3::new(x, y, z)));
        }
    }

    // Splat layers for top surface colouring.
    let h_f32 = spec.height as f32;
    let layers = [
        sculta_env::splat::Layer {
            min_height: -1e9,
            max_height: 0.55 * h_f32,
            min_slope_deg: 0.0,
            max_slope_deg: 28.0,
            blend: 0.1 * h_f32,
        },
        sculta_env::splat::Layer {
            min_height: 0.0,
            max_height: 1e9,
            min_slope_deg: 25.0,
            max_slope_deg: 90.0,
            blend: 0.1,
        },
        sculta_env::splat::Layer {
            min_height: 0.8 * h_f32,
            max_height: 1e9,
            min_slope_deg: 0.0,
            max_slope_deg: 50.0,
            blend: 0.1 * h_f32,
        },
    ];

    let splat_rgba = |cx: f32, cy: f32| -> [f32; 4] {
        let wts = sculta_env::splat::splat_weights(&hf, cx, cy, &layers);
        let w0 = wts.first().copied().unwrap_or(0.0);
        let w1 = wts.get(1).copied().unwrap_or(0.0);
        let w2 = wts.get(2).copied().unwrap_or(0.0);
        let r = (w0 * GRASS_COLOR[0] + w1 * ROCK_COLOR[0] + w2 * SNOW_COLOR[0]).clamp(0.0, 1.0);
        let g = (w0 * GRASS_COLOR[1] + w1 * ROCK_COLOR[1] + w2 * SNOW_COLOR[1]).clamp(0.0, 1.0);
        let b = (w0 * GRASS_COLOR[2] + w1 * ROCK_COLOR[2] + w2 * SNOW_COLOR[2]).clamp(0.0, 1.0);
        [r, g, b, 1.0]
    };

    // Top surface triangles (two CCW triangles per grid cell).
    let cell_f32 = cell as f32;
    for j in 0..h - 1 {
        for i in 0..w - 1 {
            let v00 = top[j * w + i];
            let v10 = top[j * w + (i + 1)];
            let v01 = top[(j + 1) * w + i];
            let v11 = top[(j + 1) * w + (i + 1)];

            let x0 = i as f32 * cell_f32;
            let x1 = (i + 1) as f32 * cell_f32;
            let y0 = j as f32 * cell_f32;
            let y1 = (j + 1) as f32 * cell_f32;

            let f1 = m.add_face(smallvec![v00, v10, v11], op_id, Some("top"));
            if paint {
                let c = splat_rgba((x0 + x1 + x1) / 3.0, (y0 + y0 + y1) / 3.0);
                m.faces[f1].colors = vec![c; 3];
            }

            let f2 = m.add_face(smallvec![v00, v11, v01], op_id, Some("top"));
            if paint {
                let c = splat_rgba((x0 + x1 + x0) / 3.0, (y0 + y1 + y1) / 3.0);
                m.faces[f2].colors = vec![c; 3];
            }
        }
    }

    // Perimeter loop in CCW order when viewed from +Z:
    // South (j=0, i=0..w-1), East (i=w-1, j=0..h-1), North (j=h-1, i=w-1..1), West (i=0, j=h-1..1).
    let perim_len = 2 * (w - 1) + 2 * (h - 1);
    let mut perim_top = Vec::with_capacity(perim_len);
    let mut perim_bot = Vec::with_capacity(perim_len);

    let mut push_perim = |i: usize, j: usize| {
        let tv = top[j * w + i];
        let x = ox + i as f64 * cell;
        let y = oy + j as f64 * cell;
        let bv = m.add_vert(Vec3::new(x, y, bot_z));
        perim_top.push(tv);
        perim_bot.push(bv);
    };

    for i in 0..w - 1 {
        push_perim(i, 0);
    }
    for j in 0..h - 1 {
        push_perim(w - 1, j);
    }
    for i in (1..w).rev() {
        push_perim(i, h - 1);
    }
    for j in (1..h).rev() {
        push_perim(0, j);
    }

    let rock_rgba = [ROCK_COLOR[0], ROCK_COLOR[1], ROCK_COLOR[2], 1.0];

    // Four side walls down to bot_z.
    for k in 0..perim_len {
        let kn = (k + 1) % perim_len;
        let fi = m.add_face(
            smallvec![perim_bot[k], perim_bot[kn], perim_top[kn], perim_top[k]],
            op_id,
            Some("side"),
        );
        if paint {
            m.faces[fi].colors = vec![rock_rgba; 4];
        }
    }

    // Bottom cap: fan from center vertex to perimeter in CW order (normal = -Z).
    let cx = ox + 0.5 * (w - 1) as f64 * cell;
    let cy = oy + 0.5 * (h - 1) as f64 * cell;
    let bot_center = m.add_vert(Vec3::new(cx, cy, bot_z));
    for k in 0..perim_len {
        let kn = (k + 1) % perim_len;
        let fi = m.add_face(
            smallvec![bot_center, perim_bot[kn], perim_bot[k]],
            op_id,
            Some("bottom"),
        );
        if paint {
            m.faces[fi].colors = vec![rock_rgba; 3];
        }
    }

    m.ensure_outward_winding();
    Ok(m)
}

/// Convert an indexed triangle mesh with optional per-vertex UVs into a [`PolyMesh`].
pub fn indexed_uv_to_polymesh(
    positions: &[[f32; 3]],
    uvs: &[[f32; 2]],
    indices: &[u32],
    tag: Option<&str>,
    op_id: u32,
) -> PolyMesh {
    let mut mesh = PolyMesh::new();
    let mut verts = Vec::with_capacity(positions.len());
    for p in positions {
        verts.push(mesh.add_vert(Vec3::new(p[0] as f64, p[1] as f64, p[2] as f64)));
    }
    let has_uvs = uvs.len() == positions.len();
    for tri in indices.chunks_exact(3) {
        let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if a >= positions.len() || b >= positions.len() || c >= positions.len() {
            continue;
        }
        if a == b || b == c || a == c {
            continue;
        }
        let fi = mesh.add_face(smallvec![verts[a], verts[b], verts[c]], op_id, tag);
        if has_uvs {
            mesh.faces[fi].uvs = vec![uvs[a], uvs[b], uvs[c]];
        }
    }
    mesh
}

/// Generate detailed UV-mapped building meshes as `(tag, PolyMesh)` buckets.
pub fn building_detailed_meshes(
    spec: &sculta_env::building::BuildingSpec,
    op_id: u32,
) -> Vec<(&'static str, PolyMesh)> {
    sculta_env::building::generate_building_detailed(spec)
        .into_iter()
        .map(|m| {
            (
                m.tag,
                indexed_uv_to_polymesh(&m.positions, &m.uvs, &m.indices, Some(m.tag), op_id),
            )
        })
        .collect()
}

/// Generate architecturally rich UV-mapped building meshes as `(tag, PolyMesh)` buckets.
pub fn building_rich_meshes(
    spec: &sculta_env::building::BuildingSpec,
    opts: &DetailedBuildingOpts,
    op_id: u32,
) -> Vec<(&'static str, PolyMesh)> {
    sculta_env::building::generate_building_rich(spec, opts)
        .into_iter()
        .map(|m| {
            (
                m.tag,
                indexed_uv_to_polymesh(&m.positions, &m.uvs, &m.indices, Some(m.tag), op_id),
            )
        })
        .collect()
}

/// Generate road meshes (`"asphalt"`, optional `"curb"`, optional `"sidewalk"`) along a 3D polyline.
pub fn road_meshes(
    path: &[[f64; 3]],
    spec: &road::RoadSpec,
    op_id: u32,
) -> Result<Vec<(&'static str, PolyMesh)>, String> {
    let pts_f32: Vec<[f32; 3]> = path
        .iter()
        .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
        .collect();
    let buckets = road::generate_road_mesh(&pts_f32, spec)?;
    Ok(buckets
        .into_iter()
        .map(|m| {
            (
                m.tag,
                indexed_uv_to_polymesh(&m.positions, &m.uvs, &m.indices, Some(m.tag), op_id),
            )
        })
        .collect())
}

/// Scatter instance transforms deterministically across an arbitrary [`PolyMesh`].
pub fn scatter_mesh_transforms(
    mesh: &PolyMesh,
    cfg: &mesh_scatter::MeshScatterCfg,
) -> Result<Vec<crate::instancing::Trs>, String> {
    if mesh.verts.is_empty() || mesh.faces.is_empty() {
        return Err("scatter mesh must have at least one vertex and one face".to_string());
    }
    let positions: Vec<[f32; 3]> = mesh
        .verts
        .iter()
        .map(|v| [v.x as f32, v.y as f32, v.z as f32])
        .collect();
    let mut indices: Vec<u32> = Vec::with_capacity(mesh.faces.len() * 3);
    for f in &mesh.faces {
        let fv = &f.verts;
        if fv.len() < 3 {
            continue;
        }
        for i in 1..fv.len() - 1 {
            indices.extend_from_slice(&[fv[0] as u32, fv[i] as u32, fv[i + 1] as u32]);
        }
    }
    let instances = mesh_scatter::scatter_on_mesh(&positions, &indices, cfg);
    let transforms = instances
        .into_iter()
        .map(|inst| crate::instancing::Trs {
            translation: [inst.pos[0] as f64, inst.pos[1] as f64, inst.pos[2] as f64],
            rotation: [
                inst.rot_quat[0] as f64,
                inst.rot_quat[1] as f64,
                inst.rot_quat[2] as f64,
                inst.rot_quat[3] as f64,
            ],
            scale: [
                inst.scale[0] as f64,
                inst.scale[1] as f64,
                inst.scale[2] as f64,
            ],
        })
        .collect();
    Ok(transforms)
}

/// Native biological plan and true-silhouette foliage converted to editable Polymeshes.
pub fn botanical_meshes(spec:&botanical::PlantSpec,op_id:u32)->Result<(PolyMesh,PolyMesh,BotanicalRecord),String>{
    let g=botanical::build(spec)?;
    let stems=indexed_uv_to_polymesh(&g.stem.positions,&g.stem.uvs,&g.stem.indices,Some("botanical_stem"),op_id);
    let mut leaves=indexed_uv_to_polymesh(&g.leaves.positions,&g.leaves.uvs,&g.leaves.indices,Some("botanical_leaf"),op_id);
    // The lamina ridge and silhouette are actual geometry, smooth small angles for natural facets.
    leaves.smooth_angle_deg=Some(35.);
    let record=BotanicalRecord{species:spec.species.name().to_string(),lod:spec.lod.name().to_string(),
        stems:g.plan.stems.len(),blades:g.plan.blades.len(),triangles:g.stem.triangles()+g.leaves.triangles(),
        max_socket_error_m:g.max_attachment_error};
    Ok((stems,leaves,record))
}
/// Generate a procedural tree as separate `(bark, leaves)` [`PolyMesh`]es with UVs.
pub fn tree_meshes(spec: &flora::TreeSpec, op_id: u32) -> Result<(PolyMesh, PolyMesh), String> {
    let tm = flora::generate_tree(spec)?;
    let bark = indexed_uv_to_polymesh(&tm.bark_pos, &tm.bark_uv, &tm.bark_idx, Some("bark"), op_id);
    let leaves =
        indexed_uv_to_polymesh(&tm.leaf_pos, &tm.leaf_uv, &tm.leaf_idx, Some("leaf"), op_id);
    Ok((bark, leaves))
}

/// Generate a closed watertight Gerstner-wave water volume [`PolyMesh`] with UVs.
pub fn water_mesh(spec: &water::WaterSpec, op_id: u32) -> PolyMesh {
    let (pos, uvs, idx) = water::generate_water_mesh(spec);
    indexed_uv_to_polymesh(&pos, &uvs, &idx, Some("water"), op_id)
}

/// Synthesize a deterministic RGBA8 leaf-cluster silhouette texture as PNG bytes.
///
/// Produces 3 overlapping pointed oval leaves with crisp binary alpha (`0` outside,
/// `255` inside) so `alpha_cutoff = 0.5` casts crisp leaf shadows.
pub fn default_leaf_texture_png(size: u32) -> Result<Vec<u8>, String> {
    let size = size.clamp(16, 256) as usize;
    let mut rgba = vec![0u8; size * size * 4];

    // (cx, cy, angle_rad, half_len, half_w, tint_shift)
    let leaves: [(f32, f32, f32, f32, f32, f32); 3] = [
        (0.33, 0.56, -0.58, 0.30, 0.14, -0.05),
        (0.67, 0.56, 0.58, 0.30, 0.14, 0.04),
        (0.50, 0.44, 0.0, 0.36, 0.16, 0.0),
    ];

    let inv_size = 1.0 / size as f32;
    for y in 0..size {
        let v = (y as f32 + 0.5) * inv_size;
        for x in 0..size {
            let u = (x as f32 + 0.5) * inv_size;
            let mut hit: Option<[u8; 4]> = None;

            for &(cx, cy, angle, half_len, half_w, tint) in &leaves {
                let dx = u - cx;
                let dy = v - cy;
                let (sa, ca) = angle.sin_cos();
                let lx = dx * ca + dy * sa;
                let ly = -dx * sa + dy * ca;
                let t = ly / half_len;
                if t.abs() > 1.0 {
                    continue;
                }
                let profile = (1.0 - t * t).max(0.0).powf(0.85) * half_w;
                if lx.abs() > profile {
                    continue;
                }

                let rel_x = (lx.abs() / profile.max(1e-4)).clamp(0.0, 1.0);
                let shade = 0.85 + 0.15 * (1.0 - t * 0.5) - 0.12 * rel_x * rel_x;
                let vein = if lx.abs() < half_w * 0.09 {
                    0.78
                } else if (t * 6.0 - lx.abs() / half_w * 2.5).fract().abs() < 0.08 && rel_x < 0.85 {
                    0.91
                } else {
                    1.0
                };
                let f = shade * vein;
                let r = ((0.18 + tint * 0.4) * f * 255.0).clamp(0.0, 255.0) as u8;
                let g = ((0.48 + tint) * f * 255.0).clamp(0.0, 255.0) as u8;
                let b = ((0.14 + tint * 0.2) * f * 255.0).clamp(0.0, 255.0) as u8;
                hit = Some([r, g, b, 255]);
            }

            if let Some(px) = hit {
                let idx = (y * size + x) * 4;
                rgba[idx..idx + 4].copy_from_slice(&px);
            }
        }
    }

    sculta_tex::png_encode::encode_png_rgba8(size, size, &rgba)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::invariants::MeshInvariants;
    use std::collections::HashMap;

    fn sample_spec() -> TerrainSpec {
        TerrainSpec {
            w: 16,
            h: 12,
            cell: 1.0,
            height: 6.0,
            scale: 0.1,
            seed: 42,
            octaves: 4,
            erode: 0,
            base: 1.0,
            origin: [0.0, 0.0, 0.0],
        }
    }

    #[test]
    fn heightfield_is_deterministic() {
        let spec = sample_spec();
        let a = heightfield(&spec);
        let b = heightfield(&spec);
        assert_eq!(a, b);
        assert_eq!(a.z.len(), spec.w * spec.h);
        assert!(a.z.iter().all(|v| v.is_finite() && *v >= 0.0 && *v <= spec.height as f32 + 1e-4));

        let mut eroded_spec = spec;
        eroded_spec.erode = 200;
        let ea = heightfield(&eroded_spec);
        let eb = heightfield(&eroded_spec);
        assert_eq!(ea, eb);
        assert_ne!(a.z, ea.z);
    }

    #[test]
    fn terrain_mesh_is_closed_watertight_manifold() {
        let spec = sample_spec();
        let mesh = terrain_mesh(&spec).expect("terrain_mesh should succeed");

        // Every undirected edge must be shared by exactly 2 faces.
        let mut edge_counts: HashMap<(usize, usize), usize> = HashMap::new();
        for f in &mesh.faces {
            let n = f.verts.len();
            assert!(n >= 3);
            assert_eq!(f.colors.len(), n);
            for i in 0..n {
                let a = f.verts[i];
                let b = f.verts[(i + 1) % n];
                let key = if a < b { (a, b) } else { (b, a) };
                *edge_counts.entry(key).or_insert(0) += 1;
            }
        }
        assert!(!edge_counts.is_empty());
        for ((a, b), count) in &edge_counts {
            assert_eq!(*count, 2, "edge ({a}, {b}) shared by {count} faces instead of 2");
        }

        let inv = MeshInvariants::compute(&mesh);
        assert_eq!(inv.boundary_edges, 0);
        assert_eq!(inv.non_manifold_edges, 0);
        assert!(inv.signed_volume > 0.0);
        assert!(inv.is_valid_solid());
    }

    #[test]
    fn tree_meshes_and_leaf_texture_valid() {
        let (bark, leaves) = tree_meshes(&flora::TreeSpec::default(), 7).expect("tree_meshes");
        assert!(!bark.faces.is_empty());
        assert!(!leaves.faces.is_empty());
        assert!(bark.faces.iter().all(|f| f.uvs.len() == 3));
        assert!(leaves.faces.iter().all(|f| f.uvs.len() == 3));

        let png = default_leaf_texture_png(64).expect("default_leaf_texture_png");
        assert!(png.starts_with(&[137, 80, 78, 71]));
        let decoded = sculta_tex::png::decode_png(&png, 1_000_000).expect("decode leaf png");
        assert_eq!((decoded.width, decoded.height), (64, 64));
        assert!(decoded.data.chunks_exact(4).any(|p| p[3] == 0));
        assert!(decoded.data.chunks_exact(4).any(|p| p[3] == 255));
    }

    #[test]
    fn water_mesh_is_watertight_polymesh() {
        let m = water_mesh(&water::WaterSpec { subdiv: 12, ..water::WaterSpec::default() }, 9);
        assert!(!m.faces.is_empty());
        assert!(m.faces.iter().all(|f| f.uvs.len() == 3));
        assert!(MeshInvariants::compute(&m).watertight);
    }

    #[test]
    fn building_detailed_meshes_have_uvs() {
        let spec = BuildingSpec {
            width: 10.0,
            depth: 8.0,
            floors: 2,
            floor_height: 3.0,
            window_cols: 3,
            window_w: 1.2,
            window_h: 1.5,
            wall_t: 0.2,
            door: true,
            seed: 1,
        };
        let buckets = building_detailed_meshes(&spec, 11);
        for required in ["wall", "trim", "window", "roof"] {
            let found = buckets
                .iter()
                .find(|(tag, _)| *tag == required)
                .unwrap_or_else(|| panic!("missing bucket {required}"));
            assert!(!found.1.faces.is_empty(), "bucket {required} should be non-empty");
            assert!(found.1.faces.iter().all(|f| f.uvs.len() == 3));
        }
    }

    #[test]
    fn building_rich_meshes_includes_lit_windows() {
        let spec = BuildingSpec {
            width: 12.0,
            depth: 10.0,
            floors: 3,
            floor_height: 3.0,
            window_cols: 4,
            window_w: 1.2,
            window_h: 1.5,
            wall_t: 0.2,
            door: true,
            seed: 42,
        };
        let opts = DetailedBuildingOpts {
            roof_style: RoofStyle::Parapet,
            balconies: true,
            rooftop_props: true,
            lit_window_ratio: 0.5,
            storefront: true,
        };
        let buckets = building_rich_meshes(&spec, &opts, 13);
        let lit = buckets
            .iter()
            .find(|(tag, _)| *tag == "window_lit")
            .expect("missing window_lit bucket");
        assert!(!lit.1.faces.is_empty(), "window_lit bucket should be non-empty");
        assert!(lit.1.faces.iter().all(|f| f.uvs.len() == 3));
    }

    #[test]
    fn road_meshes_produces_asphalt_and_sidewalk() {
        let path = [
            [0.0, 0.0, 0.0],
            [0.0, 12.0, 0.0],
            [6.0, 22.0, 0.5],
        ];
        let spec = road::RoadSpec::default();
        let buckets = road_meshes(&path, &spec, 15).expect("road_meshes should succeed");
        for required in ["asphalt", "sidewalk"] {
            let found = buckets
                .iter()
                .find(|(tag, _)| *tag == required)
                .unwrap_or_else(|| panic!("missing bucket {required}"));
            assert!(!found.1.faces.is_empty(), "bucket {required} should be non-empty");
            assert!(found.1.faces.iter().all(|f| f.uvs.len() == 3));
        }
    }

    #[test]
    fn scatter_mesh_transforms_aligns_to_sphere_normals() {
        let sphere = crate::primitives::make_sphere(2.0, 24, 16, 1);
        let cfg = mesh_scatter::MeshScatterCfg {
            density_per_m2: 2.0,
            normal_up_blend: 0.0,
            seed: 7,
            ..Default::default()
        };
        let transforms =
            scatter_mesh_transforms(&sphere, &cfg).expect("scatter_mesh_transforms should succeed");
        assert!(!transforms.is_empty());
        for t in &transforms {
            let [x, y, z] = t.translation;
            let r = (x * x + y * y + z * z).sqrt();
            assert!(r.is_finite() && (r - 2.0).abs() < 0.15, "unexpected radius {r}");
            let [qx, qy, qz, qw] = t.rotation;
            let qlen = (qx * qx + qy * qy + qz * qz + qw * qw).sqrt();
            assert!(qlen.is_finite() && (qlen - 1.0).abs() < 1e-4, "non-unit quat len {qlen}");
        }
    }
}
