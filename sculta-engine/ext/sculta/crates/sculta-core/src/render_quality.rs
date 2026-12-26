//! Explicit native raster quality budgets. The scene remains editable and unmodified.
//! These are admission limits on render work, not a whole-process allocator or an OS RSS promise.
use crate::{Scene, Texture};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QualityTier {
    Mobile,
    Balanced,
    Cinematic,
}
impl QualityTier {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "mobile" => Ok(Self::Mobile),
            "balanced" => Ok(Self::Balanced),
            "cinematic" => Ok(Self::Cinematic),
            _ => Err("E_QUALITY: expected mobile|balanced|cinematic".into()),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Mobile => "mobile",
            Self::Balanced => "balanced",
            Self::Cinematic => "cinematic",
        }
    }
    pub fn limits(self) -> Limits {
        match self {
            Self::Mobile => Limits {
                edge: 640,
                pixels: 307_200,
                aa: 1,
                triangles: 120_000,
                nodes: 1000,
                material_slots: 1800,
                texture_edge: 1024,
                texture_bytes: 24 << 20,
                lights: 8,
                part_faces: 60_000,
                frames: 1200,
            },
            Self::Balanced => Limits {
                edge: 960,
                pixels: 691_200,
                aa: 1,
                triangles: 300_000,
                nodes: 2000,
                material_slots: 4000,
                texture_edge: 2048,
                texture_bytes: 64 << 20,
                lights: 16,
                part_faces: 120_000,
                frames: 2400,
            },
            Self::Cinematic => Limits {
                edge: 1920,
                pixels: 1_048_576,
                aa: 2,
                triangles: 600_000,
                nodes: 4000,
                material_slots: 7000,
                texture_edge: 4096,
                texture_bytes: 128 << 20,
                lights: 24,
                part_faces: 200_000,
                frames: 4800,
            },
        }
    }
    /// Aspect-preserving, never upscales. Bounded before any framebuffer allocation.
    pub fn plan(
        self,
        width: usize,
        height: usize,
        aa: u32,
        frame_count: u64,
    ) -> Result<Plan, String> {
        let l = self.limits();
        if width == 0 || height == 0 || width > 4096 || height > 4096 || ![1, 2, 4].contains(&aa) {
            return Err("E_QUALITY: nonzero dimensions <=4096 and AA1/2/4 required".into());
        }
        if frame_count == 0 || frame_count > l.frames {
            return Err(format!(
                "E_QUALITY_FRAMES: {} allows at most {} frames per invocation",
                self.name(),
                l.frames
            ));
        }
        let scale = (l.edge as f64 / width.max(height) as f64)
            .min((l.pixels as f64 / (width * height) as f64).sqrt())
            .min(1.);
        let w = ((width as f64 * scale).floor() as usize).max(1);
        let h = ((height as f64 * scale).floor() as usize).max(1);
        if w * h > l.pixels {
            return Err(
                "E_QUALITY: requested aspect ratio exceeds pixel budget after scaling".into(),
            );
        }
        let aa = aa.min(l.aa);
        Ok(Plan {
            tier: self,
            width: w,
            height: h,
            aa,
            subsamples: w * h * (aa as usize).pow(2),
        })
    }
    /// Account for every placed mesh and every cloned texture slot, not just unique prototypes.
    /// This matters because the legacy raster bridge expands instances before rasterization.
    pub fn inspect(self, scene: &Scene) -> Result<SceneCost, String> {
        let l = self.limits();
        let mut c = SceneCost::default();
        let mut unique = HashSet::new();
        let mut counted = HashSet::new();
        // A render of any frame may need every registered morph target on a
        // part, even when only one has a nonzero weight. Account for all
        // potential generated target deltas and explicitly stored morph data
        // alongside baked vertex caches. The check is weight-independent.
        let mut shapes: HashMap<&str, usize> = HashMap::new();
        let mut animation_vertices = scene.vertex_cache.tracks.values().fold(0usize, |a, t| {
            t.frames.iter().fold(a, |a, f| a.saturating_add(f.len()))
        });
        for shape in &scene.shapes.keys {
            let count = shapes.entry(shape.part.as_str()).or_default();
            *count = count.saturating_add(1);
            if let crate::shape::ShapeKind::Deltas(deltas) = &shape.kind {
                animation_vertices = animation_vertices.saturating_add(deltas.len());
            }
        }
        check(
            "animation cache and potential morph vertices",
            animation_vertices,
            l.texture_bytes / 12,
        )?;
        for node in scene.placed_nodes() {
            c.nodes += 1;
            check("placed nodes", c.nodes, l.nodes)?;
            let mesh = node.mesh.as_ref();
            let n = mesh.faces.iter().fold(0usize, |s, f| {
                s.saturating_add(f.verts.len().saturating_sub(2))
            });
            c.triangles = c.triangles.saturating_add(n);
            check("expanded triangle upper bound", c.triangles, l.triangles)?;
            // Geometry allocation also depends on loose vertices and material groups.
            c.vertices = c.vertices.saturating_add(mesh.verts.len());
            check(
                "expanded vertices",
                c.vertices,
                l.triangles.saturating_mul(4),
            )?;
            animation_vertices = animation_vertices.saturating_add(
                mesh.verts
                    .len()
                    .saturating_mul(shapes.get(node.name).copied().unwrap_or(0)),
            );
            check(
                "animation cache and potential morph vertices",
                animation_vertices,
                l.texture_bytes / 12,
            )?;
            let addr = mesh as *const _ as usize;
            if unique.insert(addr) {
                c.unique_prototypes += 1;
                c.unique_triangles = c.unique_triangles.saturating_add(n);
            }
            c.material_slots = c.material_slots.saturating_add(mesh.materials.len().max(1));
            check("material slots", c.material_slots, l.material_slots)?;
            for m in &mesh.materials {
                for t in [
                    &m.base_color_tex,
                    &m.emissive_tex,
                    &m.normal_tex,
                    &m.orm_tex,
                    &m.occlusion_tex,
                ]
                .into_iter()
                .flatten()
                {
                    let key = (t.data.as_ptr() as usize, t.data.len());
                    if counted.insert(key) {
                        c.encoded_texture_bytes =
                            c.encoded_texture_bytes.saturating_add(t.data.len());
                        check(
                            "unique encoded texture bytes",
                            c.encoded_texture_bytes,
                            l.texture_bytes,
                        )?;
                    }
                    let (w, h) = texture_dimensions(t).ok_or_else(|| {
                        format!(
                            "E_QUALITY_TEXTURE: invalid PNG/JPEG dimensions for '{}'",
                            t.name
                        )
                    })?;
                    check("texture longest edge", w.max(h), l.texture_edge)?;
                    let bytes = w.saturating_mul(h).saturating_mul(4);
                    // Includes one slot copy per material; separate render cache and shadow/depth
                    // buffers are not included in this count and have their own limits.
                    c.decoded_slot_bytes = c.decoded_slot_bytes.saturating_add(bytes);
                    check(
                        "decoded RGBA texture slots",
                        c.decoded_slot_bytes,
                        l.texture_bytes,
                    )?;
                }
            }
        }
        c.lights = scene
            .lighting
            .lights
            .len()
            .saturating_add(scene.lighting.area_lights.len());
        check("authored lights", c.lights, l.lights)?;
        Ok(c)
    }
}
fn check(label: &str, value: usize, max: usize) -> Result<(), String> {
    if value > max {
        Err(format!("E_QUALITY_BUDGET: {label} {value} exceeds {max}; simplify source, use smaller maps/LOD or a higher tier"))
    } else {
        Ok(())
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub edge: usize,
    pub pixels: usize,
    pub aa: u32,
    pub triangles: usize,
    pub nodes: usize,
    pub material_slots: usize,
    pub texture_edge: usize,
    pub texture_bytes: usize,
    pub lights: usize,
    pub part_faces: usize,
    pub frames: u64,
}
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    pub tier: QualityTier,
    pub width: usize,
    pub height: usize,
    pub aa: u32,
    pub subsamples: usize,
}
#[derive(Default, Clone, Debug)]
pub struct SceneCost {
    pub nodes: usize,
    pub unique_prototypes: usize,
    pub unique_triangles: usize,
    pub triangles: usize,
    pub vertices: usize,
    pub material_slots: usize,
    pub encoded_texture_bytes: usize,
    pub decoded_slot_bytes: usize,
    pub lights: usize,
}
/// Read dimensions without decoding pixel data. The existing decoder subsequently verifies the
/// complete source. Do not use compressed byte length as a proxy for decoded memory.
fn texture_dimensions(t: &Texture) -> Option<(usize, usize)> {
    let d = &t.data;
    let pair = match t.mime {
        "image/png" => {
            if d.get(..8) != Some(&b"\x89PNG\r\n\x1a\n"[..]) || d.get(12..16) != Some(&b"IHDR"[..])
            {
                return None;
            }
            (
                u32::from_be_bytes(d.get(16..20)?.try_into().ok()?) as usize,
                u32::from_be_bytes(d.get(20..24)?.try_into().ok()?) as usize,
            )
        }
        "image/jpeg" | "image/jpg" => {
            if d.get(..2) != Some(&[0xff, 0xd8][..]) {
                return None;
            }
            let mut i = 2usize;
            let mut frame = None;
            loop {
                if *d.get(i)? != 0xff {
                    return None;
                }
                while *d.get(i)? == 0xff {
                    i += 1
                }
                let marker = *d.get(i)?;
                i += 1;
                if matches!(marker, 0x00 | 0xd8 | 0xd9) {
                    return None;
                }
                if marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
                    continue;
                }
                let len = u16::from_be_bytes(d.get(i..i + 2)?.try_into().ok()?) as usize;
                if len < 2 || i.checked_add(len)? > d.len() {
                    return None;
                }
                if marker == 0xda {
                    // The decoder also rejects any second SOF after a scan so a later
                    // malformed frame cannot bypass this header-only memory estimate.
                    break frame?;
                }
                if matches!(
                    marker,
                    0xc0 | 0xc1
                        | 0xc2
                        | 0xc3
                        | 0xc5
                        | 0xc6
                        | 0xc7
                        | 0xc9
                        | 0xca
                        | 0xcb
                        | 0xcd
                        | 0xce
                        | 0xcf
                ) {
                    if frame.is_some() || !matches!(marker, 0xc0 | 0xc1) || len < 8 {
                        return None;
                    }
                    let c = *d.get(i + 7)? as usize;
                    if !matches!(c, 1 | 3) || len != 8 + 3 * c {
                        return None;
                    }
                    frame = Some((
                        u16::from_be_bytes(d.get(i + 5..i + 7)?.try_into().ok()?) as usize,
                        u16::from_be_bytes(d.get(i + 3..i + 5)?.try_into().ok()?) as usize,
                    ));
                }
                i += len;
            }
        }
        _ => return None,
    };
    (pair.0 > 0 && pair.1 > 0).then_some(pair)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tiers_scale_without_upscaling_and_bound_actual_subsamples() {
        let a = QualityTier::Mobile.plan(1920, 1080, 4, 1).unwrap();
        let b = QualityTier::Balanced.plan(1920, 1080, 4, 1).unwrap();
        let c = QualityTier::Cinematic.plan(1920, 1080, 4, 1).unwrap();
        assert_eq!((a.width, a.height, a.aa), (640, 360, 1));
        assert_eq!((b.width, b.height, b.aa), (960, 540, 1));
        assert!(a.subsamples < b.subsamples && b.subsamples < c.subsamples);
        assert!(c.subsamples <= 4_194_304);
        let p = QualityTier::Mobile.plan(200, 100, 1, 1).unwrap();
        assert_eq!((p.width, p.height), (200, 100));
        assert!(QualityTier::Mobile.plan(640, 480, 1, 1201).is_err());
    }
    #[test]
    fn header_is_memory_budget_not_compressed_length() {
        use std::sync::Arc;
        let mut data = vec![137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82];
        data.extend(4096u32.to_be_bytes());
        data.extend(2048u32.to_be_bytes());
        let png = Texture {
            name: "test".into(),
            mime: "image/png",
            data: Arc::from(data),
            sampler: [0; 4],
        };
        assert_eq!(texture_dimensions(&png), Some((4096, 2048)));
        let mut data = vec![0xff, 0xd8, 0xff, 0xc0, 0, 11, 8, 0, 8, 0, 16, 1, 1, 0x11, 0];
        let scan = [0xff, 0xda, 0, 8, 1, 1, 0, 0, 63, 0];
        data.extend_from_slice(&scan);
        let jpg = Texture {
            name: "jpeg".into(),
            mime: "image/jpeg",
            data: Arc::from(data.clone()),
            sampler: [0; 4],
        };
        assert_eq!(texture_dimensions(&jpg), Some((16, 8)));
        // A tiny header followed by a valid larger baseline frame used to fool
        // dimension accounting. The native decoder must reject as well.
        data.splice(2..2, [0xff, 0xc0, 0, 11, 8, 0, 1, 0, 1, 1, 1, 0x11, 0]);
        let duplicate = Texture {
            data: Arc::from(data),
            ..jpg
        };
        assert_eq!(texture_dimensions(&duplicate), None);
    }
    #[test]
    fn weight_independent_morph_storage_and_generated_targets_count() {
        use crate::shape::{ShapeKind, ShapeSpec};
        use std::sync::Arc;
        let mut scene = Scene::new();
        let m = crate::primitives::make_icosphere(1., 5, 1);
        let verts = m.verts.len();
        scene
            .add_instances_indexed("crowd", m, vec![crate::instancing::Trs::IDENTITY; 4], None)
            .unwrap();
        let max = QualityTier::Mobile.limits().texture_bytes / 12;
        let fit = max / (4 * verts);
        assert!(fit > 0 && fit < 64);
        for i in 0..4 {
            for j in 0..fit {
                scene
                    .shapes
                    .add_shape(ShapeSpec {
                        part: format!("crowd_{i}"),
                        name: format!("shape_{j}"),
                        kind: ShapeKind::Offset([0., 0., 0.01]),
                        amount: 1.,
                    })
                    .unwrap();
            }
        }
        assert!(QualityTier::Mobile.inspect(&scene).is_ok());
        // Each explicit target also has stored deltas; no weight keys are needed
        // to demonstrate the resource cap, and the fixture allocates only one Arc.
        let n = max / verts - fit * 4 + 1;
        let data = Arc::new(vec![[0., 0., 0.]; verts]);
        for shape in &mut scene.shapes.keys[..n] {
            shape.kind = ShapeKind::Deltas(Arc::clone(&data));
        }
        let err = QualityTier::Mobile.inspect(&scene).unwrap_err();
        assert!(err.contains("animation cache and potential morph vertices"));
        for shape in &mut scene.shapes.keys[..n] {
            shape.kind = ShapeKind::Offset([0., 0., 0.01]);
        }
        for i in 0..4 {
            scene
                .shapes
                .add_shape(ShapeSpec {
                    part: format!("crowd_{i}"),
                    name: "too_many".into(),
                    kind: ShapeKind::Twist,
                    amount: 0.01,
                })
                .unwrap();
        }
        assert!(QualityTier::Mobile
            .inspect(&scene)
            .unwrap_err()
            .contains("potential morph"));
    }
    #[test]
    fn shared_instances_are_counted_against_raster_budget() {
        let mut s = Scene::new();
        s.add_box("cube", 1., 1., 1., crate::math::Vec3::new(0., 0., 0.))
            .unwrap();
        let proto = s.get_part("cube").unwrap().as_ref().clone();
        s.add_instances(
            "copies",
            proto,
            vec![crate::instancing::Trs::IDENTITY; 10],
            None,
        )
        .unwrap();
        let cost = QualityTier::Mobile.inspect(&s).unwrap();
        assert_eq!(cost.nodes, 11);
        assert_eq!(cost.triangles, 132);
        assert_eq!(cost.unique_triangles, 24);
        for i in 0..9 {
            let name = format!("s{i}");
            s.lighting.set_light(crate::lighting::SceneLight {
                name,
                kind: crate::lighting::LightKind::Sun,
                at: crate::math::Vec3::new(0., 0., 0.),
                dir: crate::math::Vec3::new(0., 0., -1.),
                color: [1.; 3],
                intensity: 1.,
                range: None,
            });
        }
        assert!(QualityTier::Mobile.inspect(&s).is_err());
    }
}
