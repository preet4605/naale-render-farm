//! Proof renderer. All structural meshes below are generated from the certified
//! collider geometry and solver samples; dressing is never fed back into physics.
use super::model::*;
use sculta_core::lighting::{LightKind, PostSettings, SceneCamera, SceneLight, SkySettings};
use sculta_core::lit_render::{
    render_lit_png_bytes_ctx, render_lit_vfx_png_bytes_ctx, LitRenderContext, LitRenderOptions,
    VfxPrimitive,
};
use sculta_core::math::Vec3;
use sculta_core::mesh::{Material, PolyMesh};
use sculta_core::primitives::{make_box, make_sphere};
use sculta_core::scene::Scene;

fn xyz(p: V) -> Vec3 {
    Vec3::new(f64::from(p[0]), -f64::from(p[2]), f64::from(p[1]))
}
fn srgb(c: V) -> [f32; 4] {
    [c[0], c[1], c[2], 1.]
}
fn mat(name: &str, c: V, metallic: f32, roughness: f32) -> Material {
    Material {
        name: name.into(),
        color: srgb(c),
        metallic,
        roughness,
        ..Material::default()
    }
}
fn put(
    s: &mut Scene,
    name: &str,
    shape: Shape,
    base: &Sample,
    col: &Collider,
    material: Material,
) -> Result<(), String> {
    // Primitive constructors are Z-up; inverse-convert local vertices, then
    // apply collider and body transform before exporting scene-space Z-up.
    let mut m: PolyMesh = match shape {
        Shape::Box { half_m: h } => make_box(
            (2. * h[0]).into(),
            (2. * h[2]).into(),
            (2. * h[1]).into(),
            0,
        ),
        Shape::Ball { radius_m: r } => make_sphere(r.into(), 36, 20, 0),
    };
    for v in &mut m.verts {
        let local = [v.x as f32, v.z as f32, -v.y as f32];
        let shape = plus(col.offset_m, rotate(col.rotation_xyzw, local));
        *v = xyz(plus(base.position_m, rotate(base.rotation_xyzw, shape)));
    }
    // Analytic descriptors would otherwise still point at untransformed generators.
    m.surfaces.clear();
    for f in &mut m.faces {
        f.surface = None;
    }
    if matches!(shape, Shape::Ball { .. }) {
        m.smooth_angle_deg = Some(65.);
    }
    m.assign_material(material, None);
    s.set_part(name, m)
        .map_err(|e| format!("E_PHYSICS_RENDER: {name}: {e}"))?;
    Ok(())
}
fn decor(s: &mut Scene, id: &str, p: V, h: V, c: V, metal: f32) -> Result<(), String> {
    let base = Sample {
        id: id.into(),
        enabled: true,
        position_m: p,
        rotation_xyzw: IDENTITY,
        velocity_mps: ZERO,
        angular_velocity_radps: ZERO,
    };
    let shape = Shape::Box { half_m: h };
    let local = Collider {
        id: "decor".into(),
        offset_m: ZERO,
        rotation_xyzw: IDENTITY,
        shape,
    };
    put(s, id, shape, &base, &local, mat(id, c, metal, 0.53))
}
fn light(s: &mut Scene, id: &str, p: V, c: [f64; 3], i: f64) {
    s.lighting.set_light(SceneLight {
        name: id.into(),
        kind: LightKind::Point,
        at: xyz(p),
        dir: Vec3::ZERO,
        color: c,
        intensity: i,
        range: None,
    });
}

pub(super) fn png(
    p: &Plan,
    f: &Frame,
    w: u32,
    h: u32,
    proxy: bool,
    no_fx: bool,
) -> Result<Vec<u8>, String> {
    let mut scene = Scene::new();
    scene.lighting.camera = Some(SceneCamera {
        eye: xyz(p.look.eye_m),
        target: xyz(p.look.target_m),
        fov_deg: p.look.fov_deg.into(),
        aspect: None,
        near: 0.015,
        far: Some(65.),
    });
    scene.lighting.post = Some(PostSettings {
        exposure: 1.18,
        ao: 0.16,
        ao_radius: 0.26,
        ..PostSettings::default()
    });
    scene.lighting.sky = Some(SkySettings {
        elevation_deg: 48.,
        azimuth_deg: 36.,
        turbidity: 2.7,
        strength: 0.18,
    });
    light(
        &mut scene,
        "soft-key",
        [-2.7, 4.1, 3.2],
        [1.0, 0.74, 0.49],
        290.,
    );
    light(
        &mut scene,
        "glass-fill",
        [3.4, 2.3, 2.05],
        [0.47, 0.79, 1.0],
        182.,
    );
    light(
        &mut scene,
        "back-practical",
        [0.4, 3.0, -2.25],
        [1.0, 0.56, 0.31],
        123.,
    );
    if p.look.workshop && !proxy {
        decor(
            &mut scene,
            "workshop-back",
            [0., 1.33, -2.42],
            [4.8, 1.42, 0.065],
            [0.12, 0.20, 0.27],
            0.,
        )?;
        decor(
            &mut scene,
            "low-plinth",
            [0., 0.36, -2.32],
            [4.65, 0.30, 0.055],
            [0.17, 0.27, 0.30],
            0.07,
        )?;
        for i in 0..21 {
            let x = (i as f32 - 10.) * 0.42;
            decor(
                &mut scene,
                &format!("back-seam-{i}"),
                [x, 1.64, -2.344],
                [0.009, 1.08, 0.012],
                [0.19, 0.28, 0.31],
                0.10,
            )?;
        }
        decor(
            &mut scene,
            "brass-rule",
            [0., 1.025, -2.335],
            [4.65, 0.015, 0.018],
            [0.63, 0.43, 0.21],
            0.32,
        )?;
        decor(
            &mut scene,
            "upper-rule",
            [0., 2.62, -2.34],
            [4.65, 0.033, 0.024],
            [0.31, 0.37, 0.38],
            0.12,
        )?;
        decor(
            &mut scene,
            "front-shadow-band",
            [0., 0.009, 1.5],
            [1.65, 0.008, 0.012],
            [0.29, 0.44, 0.47],
            0.18,
        )?;
    }
    for (i, (b, s)) in p.world.bodies.iter().zip(&f.bodies).enumerate() {
        if b.id != s.id {
            return Err("E_PHYSICS_RENDER: witness body map mismatch".into());
        }
        if !s.enabled {
            continue;
        }
        let base_color = p
            .look
            .colors
            .get(&b.id)
            .copied()
            .unwrap_or([0.61, 0.65, 0.72]);
        let color = if proxy {
            match b.mode {
                Mode::Fixed => {
                    if b.id == "ground" {
                        [0.23, 0.26, 0.31]
                    } else {
                        [0.37, 0.57, 0.80]
                    }
                }
                Mode::Dynamic => [0.94, 0.56, 0.22],
                Mode::Kinematic => [0.73, 0.38, 0.81],
            }
        } else {
            base_color
        };
        for (j, c) in b.colliders.iter().enumerate() {
            let met = if proxy {
                0.0
            } else if b.id == "frame" || b.id == "landing-marker" {
                0.28
            } else {
                0.05
            };
            put(
                &mut scene,
                &format!("p_{i}_{j}"),
                c.shape,
                s,
                c,
                mat(&b.id, color, met, 0.49),
            )?;
        }
    }
    let mut accents = Vec::new();
    if p.look.fx && !no_fx && !proxy {
        for c in f.contacts.iter().filter(|c| c.impulse_ns >= 0.21).take(3) {
            accents.push(VfxPrimitive::Glow {
                center: c.point_m,
                radius: 0.11,
                color: [0.92, 0.45, 0.12],
                intensity: (c.impulse_ns * 0.65).min(1.8),
            });
        }
    }
    let options = LitRenderOptions::default();
    let ctx = &mut LitRenderContext::default();
    if accents.is_empty() {
        render_lit_png_bytes_ctx(ctx, &scene, w as usize, h as usize, 1, true, 0., options)
    } else {
        render_lit_vfx_png_bytes_ctx(
            ctx, &scene, w as usize, h as usize, 1, true, 0., options, &accents,
        )
    }
    .map_err(|e| format!("E_PHYSICS_RENDER: {e}"))
}
