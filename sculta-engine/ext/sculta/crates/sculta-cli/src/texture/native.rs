//! Bounded mm-scale native mesh fixtures and the real Sculta renderer/exporter.
//! The retake stores and reuses this geometry separately from PBR image bytes.
use super::Shape;
use sculta_core::lighting::{LightKind, PostSettings, SceneCamera, SceneLight};
use sculta_core::lit_render::{
    render_lit_rgba_ctx, LitRenderContext, LitRenderOptions, RenderEngine, RenderView,
};
use sculta_core::math::Vec3;
use sculta_core::{Material, Pivot, PolyMesh, Scene, Texture, Unit};
use sculta_tex::surface::{SurfaceChart, SurfaceLayer, SurfaceRecipe};
use std::f64::consts::TAU;
use std::sync::Arc;

const SEGMENTS: usize = 192;
const SAMPLER: [u16; 4] = [9729, 9987, 33071, 33071]; // linear, linear-mipmap-linear, clamp S/T

fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

fn chart(right: bool) -> SurfaceChart {
    if right {
        SurfaceChart::Right
    } else {
        SurfaceChart::Left
    }
}

/// Surface recipes use top-left glTF/image rows. Internal Face::uvs are V-up;
/// both existing native rendering and GLB export convert those back to V-down.
fn internal_uv(r: &SurfaceRecipe, x_mm: f64, y_mm: f64, right: bool) -> Result<[f32; 2], String> {
    let [u, v] = r
        .atlas_uv(x_mm, y_mm, chart(right))
        .map_err(|e| e.to_string())?;
    Ok([u as f32, (1.0 - v) as f32])
}

pub(super) fn geometry(shape: Shape, r: &SurfaceRecipe) -> Result<PolyMesh, String> {
    let mut m = match shape {
        Shape::WovenSleeve => sleeve(r)?,
        Shape::GlazedTile => tile(r)?,
    };
    m.pivot = Some(Pivot::Origin);
    Ok(m)
}

fn sleeve(r: &SurfaceRecipe) -> Result<PolyMesh, String> {
    let mut m = PolyMesh::new();
    let radius = r.width_mm / TAU;
    let half_h = r.height_mm * 0.5;
    let inner = radius - 0.86;
    if inner <= 0.0 {
        return Err("woven sleeve radius smaller than its fixed 0.86 mm shell".into());
    }
    let angle = |i: usize| TAU * (i as f64 / SEGMENTS as f64 - 0.5);
    for (rad, z) in [
        (radius, half_h),
        (radius, -half_h),
        (inner, half_h),
        (inner, -half_h),
    ] {
        for i in 0..SEGMENTS {
            let (s, c) = angle(i).sin_cos();
            m.add_vert(v(rad * s, -rad * c, z));
        }
    }
    let to_mm = |i: usize| (i as f64 / SEGMENTS as f64) * r.width_mm;
    for i in 0..SEGMENTS {
        let j = (i + 1) % SEGMENTS;
        let right = i >= SEGMENTS / 2;
        let id = m.add_face(
            [i, j, j + SEGMENTS, i + SEGMENTS],
            0,
            Some("surface_texture"),
        );
        let f = &mut m.faces[id];
        for (p, ym) in [
            (i, 0.0),
            (i + 1, 0.0),
            (i + 1, r.height_mm),
            (i, r.height_mm),
        ] {
            // At the x=width seam the corner stays on its own chart, but shares the x=0 position.
            let (s, c) = angle(p % SEGMENTS).sin_cos();
            f.uvs.push(internal_uv(r, to_mm(p), ym, right)?);
            f.normals.push([s as f32, -c as f32, 0.0]);
            // N×T points up; physical y is down. Mirror V on the right half.
            f.tangents
                .push([c as f32, s as f32, 0.0, if right { 1.0 } else { -1.0 }]);
        }
        for indices in [
            [
                i + 2 * SEGMENTS,
                i + 3 * SEGMENTS,
                j + 3 * SEGMENTS,
                j + 2 * SEGMENTS,
            ],
            [j, i, i + 2 * SEGMENTS, j + 2 * SEGMENTS],
            [
                i + SEGMENTS,
                j + SEGMENTS,
                j + 3 * SEGMENTS,
                i + 3 * SEGMENTS,
            ],
        ] {
            let f = m.add_face(indices, 0, Some("substrate"));
            m.faces[f].mat_id = 1;
        }
    }
    Ok(m)
}

fn tile(r: &SurfaceRecipe) -> Result<PolyMesh, String> {
    let mut m = PolyMesh::new();
    let w = r.width_mm * 0.5;
    let h = r.height_mm * 0.5;
    let outline = [(-w, -h), (0.0, -h), (w, -h), (w, h), (0.0, h), (-w, h)];
    for (z, expansion) in [(0.0, 0.0), (-0.75, 0.75), (-3.5, 0.75), (-4.1, 0.20)] {
        for (x, y) in outline {
            let dx = if x == 0.0 {
                0.0
            } else {
                x.signum() * expansion
            };
            m.add_vert(v(x + dx, y + y.signum() * expansion, z));
        }
    }
    for (right, corners) in [(false, [0, 1, 4, 5]), (true, [1, 2, 3, 4])] {
        let face = m.add_face(corners, 0, Some("surface_texture"));
        for &i in &corners {
            let (x, y) = outline[i];
            m.faces[face].uvs.push(internal_uv(r, x + w, y + h, right)?);
            m.faces[face].normals.push([0.0, 0.0, 1.0]);
            m.faces[face]
                .tangents
                .push([1.0, 0.0, 0.0, if right { -1.0 } else { 1.0 }]);
        }
    }
    for band in 0..3 {
        for i in 0..6 {
            let j = (i + 1) % 6;
            let k = band * 6;
            let f = m.add_face([k + j, k + i, k + i + 6, k + j + 6], 0, Some("fired_edge"));
            m.faces[f].mat_id = 1;
        }
    }
    for indices in [[23, 22, 19, 18], [22, 21, 20, 19]] {
        let f = m.add_face(indices, 0, Some("fired_back"));
        m.faces[f].mat_id = 1;
    }
    Ok(m)
}

pub(super) type PngMaps = [Vec<u8>; 3];
pub(super) fn png_maps(b: &sculta_tex::surface::SurfaceBake) -> Result<PngMaps, String> {
    let encode = |rgba: &[u8]| {
        sculta_tex::png_encode::encode_png_rgba8(b.width as usize, b.height as usize, rgba)
    };
    Ok([
        encode(&b.base_rgba)?,
        encode(&b.normal_rgba)?,
        encode(&b.orm_rgba)?,
    ])
}

fn map(bytes: &[u8], name: &str) -> Texture {
    Texture {
        name: name.into(),
        mime: "image/png",
        data: Arc::from(bytes),
        sampler: SAMPLER,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Control {
    Full,
    Gray,
    Flat,
}
impl Control {
    pub(super) fn parse(s: &str) -> Result<Self, String> {
        match s {
            "full" => Ok(Self::Full),
            "gray" => Ok(Self::Gray),
            "flat" => Ok(Self::Flat),
            _ => Err("control must be full, gray, or flat".into()),
        }
    }
}

pub(super) fn scene(
    mut mesh: PolyMesh,
    shape: Shape,
    pbr: &PngMaps,
    control: Control,
) -> Result<Scene, String> {
    if !mesh.materials.is_empty() {
        return Err("frozen geometry must not include material data".into());
    }
    let mut active = Material {
        name: "sculta_authored_surface".into(),
        color: [1.0, 1.0, 1.0, 1.0],
        metallic: 1.0,
        roughness: 1.0,
        base_color_tex: Some(map(&pbr[0], "base_color_srgb")),
        normal_tex: Some(map(&pbr[1], "tangent_normal_linear")),
        orm_tex: Some(map(&pbr[2], "ao_roughness_metalness_linear")),
        ..Material::default()
    };
    if control != Control::Full {
        active.color = [0.55, 0.55, 0.55, 1.0];
        active.base_color_tex = None;
    }
    if control == Control::Flat {
        active.normal_tex = None;
        active.orm_tex = None;
        active.roughness = 0.58;
        active.metallic = 0.0;
    }
    let substrate = Material {
        name: "untextured_edge_substrate".into(),
        color: match shape {
            Shape::WovenSleeve => [0.24, 0.20, 0.15, 1.0],
            Shape::GlazedTile => [0.43, 0.26, 0.16, 1.0],
        },
        roughness: 0.73,
        ..Material::default()
    };
    mesh.materials.push(active);
    mesh.materials.push(substrate);
    let mut sc = Scene::new();
    sc.set_unit(Unit::Millimeter);
    let metrics = sc
        .set_part("agent_surface", mesh)
        .map_err(|e| e.to_string())?;
    if !metrics.watertight
        || !metrics.consistent_winding
        || metrics.degenerate_faces != 0
        || metrics.non_manifold_edges != 0
        || metrics.signed_volume <= 0.0
    {
        return Err(format!(
            "neutral mesh must be a consistently wound closed shell: {metrics:?}"
        ));
    }
    Ok(sc)
}

pub(super) fn export(mesh: PolyMesh, shape: Shape, pbr: &PngMaps) -> Result<Vec<u8>, String> {
    let s = scene(mesh, shape, pbr, Control::Full)?;
    s.export_scene_glb_bytes(true).map_err(|e| e.to_string())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum View {
    Hero,
    Macro,
    Counter,
    Oblique,
    Far,
}
impl View {
    pub(super) fn parse(s: &str) -> Result<Self, String> {
        match s {
            "hero" => Ok(Self::Hero),
            "macro" => Ok(Self::Macro),
            "counter" => Ok(Self::Counter),
            "oblique" => Ok(Self::Oblique),
            "far" => Ok(Self::Far),
            _ => Err("view must be hero, macro, counter, oblique, or far".into()),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Preview {
    pub view: View,
    pub engine: RenderEngine,
    pub pass: RenderView,
    pub size: usize,
    pub samples: u32,
    pub control: Control,
}

fn sun(name: &str, toward: Vec3, intensity: f64, color: [f64; 3]) -> SceneLight {
    SceneLight {
        name: name.into(),
        kind: LightKind::Sun,
        at: Vec3::ZERO,
        dir: -toward.normalized(),
        color,
        intensity,
        range: None,
    }
}

pub(super) fn render(
    frozen: PolyMesh,
    shape: Shape,
    pbr: &PngMaps,
    recipe: &SurfaceRecipe,
    p: Preview,
) -> Result<Vec<u8>, String> {
    let mut sc = scene(frozen, shape, pbr, p.control)?;
    let r = recipe.width_mm / TAU;
    let (eye, target, fov, key, fill) = match shape {
        Shape::WovenSleeve => {
            let pitch = match recipe.layers.first() {
                Some(SurfaceLayer::Weave { pitch_mm, .. }) => *pitch_mm,
                _ => 0.75,
            };
            let [x, y] = recipe
                .layers
                .iter()
                .find_map(|layer| match layer {
                    SurfaceLayer::WarpFloat {
                        warp_x_mm,
                        first_pick_y_mm,
                        ..
                    } => Some([*warp_x_mm, *first_pick_y_mm + 3.5 * pitch]),
                    _ => None,
                })
                .unwrap_or([recipe.width_mm * 0.5, recipe.height_mm * 0.5]);
            let (sine, cosine) = (TAU * (x / recipe.width_mm - 0.5)).sin_cos();
            let n = v(sine, -cosine, 0.0);
            let tangent = v(cosine, sine, 0.0);
            let anchor = n * r + v(0.0, 0.0, recipe.height_mm * 0.5 - y);
            let macro_depth = (23.0 * pitch / 0.75).clamp(7.0, 40.0);
            let fit = (recipe.width_mm / 96.0).max(recipe.height_mm / 48.0);
            let (e, t, f) = match p.view {
                View::Hero => (v(29.0 * fit, -r - 67.0 * fit, 42.0 * fit), Vec3::ZERO, 45.0),
                View::Far => (
                    v(18.0 * fit, -r - 137.0 * fit, 17.0 * fit),
                    Vec3::ZERO,
                    47.0,
                ),
                View::Macro | View::Counter => {
                    (anchor + n * macro_depth + v(0.0, 0.0, 0.6), anchor, 27.0)
                }
                View::Oblique => (
                    anchor + n * macro_depth + tangent * 12.0 + v(0.0, 0.0, 5.5),
                    anchor,
                    28.0,
                ),
            };
            let (light_n, light_t) = if matches!(p.view, View::Hero | View::Far) {
                (v(0.0, -1.0, 0.0), v(1.0, 0.0, 0.0))
            } else {
                (n, tangent)
            };
            let dir = if p.view == View::Counter {
                light_t * 0.89 + light_n * 0.37 + v(0.0, 0.0, -0.24)
            } else {
                light_t * (-0.80) + light_n * 0.42 + v(0.0, 0.0, 0.36)
            };
            (
                e,
                t,
                f,
                dir,
                light_t * 0.20 + light_n * 0.98 + v(0.0, 0.0, 0.08),
            )
        }
        Shape::GlazedTile => {
            let stamp = recipe
                .layers
                .iter()
                .find(|l| l.id() == "rim-stamp")
                .or_else(|| {
                    recipe
                        .layers
                        .iter()
                        .find(|l| matches!(l, SurfaceLayer::InkDeposit { .. }))
                });
            let t = if let Some(SurfaceLayer::InkDeposit {
                center_x_mm,
                center_y_mm,
                ..
            }) = stamp
            {
                v(
                    center_x_mm - recipe.width_mm * 0.5,
                    center_y_mm - recipe.height_mm * 0.5,
                    0.0,
                )
            } else {
                Vec3::ZERO
            };
            let fit = (recipe.width_mm / 96.0).max(recipe.height_mm / 48.0);
            let (e, t, f) = match p.view {
                View::Hero => (v(31.0, -57.0, 102.0) * fit, Vec3::ZERO, 44.0),
                View::Far => (v(49.0, -94.0, 160.0) * fit, Vec3::ZERO, 46.0),
                View::Macro | View::Counter => (t + v(-3.0, -16.0, 52.0), t, 30.0),
                View::Oblique => (t + v(31.0, -36.0, 49.0), t, 31.0),
            };
            let dir = match p.view {
                View::Counter => v(0.93, 0.17, 0.34),
                // Place the goniometric key near (not exactly on) the reflected hero direction
                // so the transparent lower-roughness glaze reads without altering its dye.
                View::Hero => v(-0.19, 0.46, 0.91),
                _ => v(-0.82, -0.33, 0.41),
            };
            (e, t, f, dir, v(0.27, -0.37, 0.89))
        }
    };
    sc.lighting.camera = Some(SceneCamera {
        eye,
        target,
        fov_deg: fov,
        aspect: None,
        near: 0.5,
        far: Some((eye - target).len() + 4.0 * recipe.width_mm.max(recipe.height_mm)),
    });
    sc.lighting
        .set_light(sun("registered_key", key, 3.7, [1.0, 1.0, 1.0]));
    sc.lighting
        .set_light(sun("neutral_fill", fill, 0.52, [1.0, 1.0, 1.0]));
    sc.lighting.post = Some(PostSettings {
        exposure: 0.92,
        ..PostSettings::default()
    });
    let (rgba, width, height) = render_lit_rgba_ctx(
        &mut LitRenderContext::default(),
        &sc,
        p.size,
        p.size,
        1,
        true,
        0.0,
        LitRenderOptions {
            engine: p.engine,
            samples: p.samples,
            denoise: false,
            clay_override: false,
            film_transparent: true,
            view: p.pass,
        },
    )?;
    if !rgba.chunks_exact(4).any(|px| px[3] != 0) {
        return Err("registered preview did not see any visible mesh signal".into());
    }
    sculta_tex::png_encode::encode_png_rgba8(width, height, &rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macro_camera_can_see_a_short_sleeve_without_a_named_repair() {
        let mut r = SurfaceRecipe::cloth_example();
        r.width_mm = 24.0;
        r.height_mm = 12.0;
        r.atlas_width = 256;
        r.atlas_height = 128;
        r.layers.truncate(1);
        let bake = r.bake().expect("small material recipe");
        let maps = png_maps(&bake).expect("maps");
        let m = geometry(Shape::WovenSleeve, &r).expect("small sleeve");
        let frame = render(
            m,
            Shape::WovenSleeve,
            &maps,
            &r,
            Preview {
                view: View::Macro,
                engine: RenderEngine::Raster,
                pass: RenderView::Normals,
                size: 64,
                samples: 1,
                control: Control::Full,
            },
        )
        .expect("layout-relative image");
        let out = sculta_tex::png::decode_png(&frame, 4096).expect("decoded non-empty image");
        assert!(out.data.chunks_exact(4).filter(|v| v[3] != 0).count() > 200);
    }

    #[test]
    fn physical_row_import_and_mirrored_tangents_match_export_convention() {
        let r = SurfaceRecipe::cloth_example();
        let sleeve = geometry(Shape::WovenSleeve, &r).expect("sleeve fixture");
        let faces = [(SEGMENTS / 2 - 1) * 4, (SEGMENTS / 2) * 4];
        let native_v = |i: usize| -> f32 { 1.0 - sleeve.faces[i].uvs[0][1] };
        assert_eq!(native_v(faces[0]), 8.0 / 512.0);
        assert_eq!(native_v(faces[1]), 1.0 - 8.0 / 512.0);
        let tile = geometry(Shape::GlazedTile, &SurfaceRecipe::ink_glaze_example()).expect("tile");
        for (m, ids) in [(&sleeve, faces), (&tile, [0, 1])] {
            for id in ids {
                let f = &m.faces[id];
                let [a, b, c] = [f.verts[0], f.verts[1], f.verts[2]].map(|i| m.verts[i]);
                let u0 = f.uvs[0];
                let u1 = f.uvs[1];
                let u2 = f.uvs[2];
                let du1 = f64::from(u1[0] - u0[0]);
                let dv1 = f64::from(u0[1] - u1[1]); // OpenGL model UV -> glTF image V
                let du2 = f64::from(u2[0] - u0[0]);
                let dv2 = f64::from(u0[1] - u2[1]);
                let det = du1 * dv2 - du2 * dv1;
                let actual_dp_dv = ((c - a) * du1 - (b - a) * du2) * (1.0 / det);
                let n = Vec3::from_array(f.normals[0].map(f64::from));
                let [tx, ty, tz, sign] = f.tangents[0].map(f64::from);
                let exported_bitangent = n.cross(v(tx, ty, tz)) * sign;
                assert!(actual_dp_dv.normalized().dot(exported_bitangent) > 0.995);
            }
        }
    }
}
