#![cfg(feature = "lit-render")]

use sculta_core::lighting::{AreaLight, SceneCamera};
use sculta_core::lit_render::{render_lit_png_bytes_with_opts, LitRenderOptions, RenderEngine};
use sculta_core::math::Vec3;
use sculta_core::mesh::Material;
use sculta_core::primitives::{make_box, make_sphere};
use sculta_core::Scene;

fn png_mean_red_center(png: &[u8]) -> f64 {
    let rgba = sculta_tex::png::decode_png(png, 16_777_216).expect("decode_png");
    assert_eq!((rgba.width, rgba.height), (64, 64));
    let (mut sum, mut count) = (0u64, 0u64);
    for y in 16usize..48 {
        for x in 16usize..48 {
            let i = (y * rgba.width as usize + x) * 4;
            sum += u64::from(rgba.data[i]);
            count += 1;
        }
    }
    sum as f64 / count as f64
}

fn glass_scene(transmission: f32) -> Scene {
    let mut scene = Scene::new();
    let mut floor = make_box(6.0, 6.0, 0.2, 0);
    floor.translate(Vec3::new(0.0, 0.0, -1.05));
    floor.materials = vec![Material {
        name: "red_floor".into(),
        color: [1.0, 0.0, 0.0, 1.0],
        metallic: 0.0,
        roughness: 0.6,
        ..Default::default()
    }];
    scene.set_part("floor", floor).expect("set floor");

    let mut sphere = make_sphere(1.0, 16, 12, 0);
    sphere.materials = vec![Material {
        name: "glass".into(),
        color: [0.85, 0.9, 0.95, 1.0],
        metallic: 0.0,
        roughness: 0.1,
        transmission,
        ior: 1.5,
        ..Default::default()
    }];
    scene.set_part("sphere", sphere).expect("set sphere");
    scene.lighting.camera = Some(SceneCamera {
        eye: Vec3::new(0.0, -6.0, 2.5),
        target: Vec3::new(0.0, 0.0, 0.0),
        fov_deg: 45.0,
        aspect: None,
        near: 0.1,
        far: Some(100.0),
    });
    scene.lighting.set_area_light(AreaLight {
        name: "key".to_string(),
        at: Vec3::new(2.5, -3.0, 4.0),
        dir: Vec3::new(-2.5, 3.0, -4.0),
        color: [1.0, 0.95, 0.9],
        intensity: 80.0,
        radius: 0.8,
        spread_deg: 140.0,
        visible_camera: true,
    });
    scene
}

#[test]
fn pt_glass_material_transmits() {
    let opts = LitRenderOptions {
        engine: RenderEngine::PathTrace,
        samples: 8,
        denoise: false,
        ..LitRenderOptions::default()
    };
    let glass_png = render_lit_png_bytes_with_opts(&glass_scene(0.9), 64, 64, 1, true, 0.0, opts)
        .expect("path tracer glass render");
    let opaque_png = render_lit_png_bytes_with_opts(&glass_scene(0.0), 64, 64, 1, true, 0.0, opts)
        .expect("path tracer opaque render");
    assert_ne!(glass_png, opaque_png, "glass and opaque PNG bytes must differ");
    let glass_red = png_mean_red_center(&glass_png);
    let opaque_red = png_mean_red_center(&opaque_png);
    let rel = (glass_red - opaque_red).abs() / opaque_red.max(1.0);
    assert!(
        rel > 0.02,
        "mean center red must differ by > 2%: glass={glass_red}, opaque={opaque_red}"
    );
}
