#![cfg(feature = "lit-render")]

use sculta_core::lighting::{LightKind, PostSettings, PostTonemap, SceneCamera, SceneLight};
use sculta_core::lit_render::{render_lit_rgba_ctx, LitRenderContext, LitRenderOptions};
use sculta_core::math::Vec3;
use sculta_core::mesh::{Material, Texture};
use sculta_core::primitives::make_box;
use sculta_core::Scene;

fn texel(name: &str, rgba: [u8; 4]) -> Texture {
    Texture {
        name: name.into(),
        mime: "image/png",
        data: sculta_tex::png_encode::encode_png_rgba8(1, 1, &rgba)
            .expect("fixture texture encodes")
            .into(),
        sampler: [0; 4],
    }
}

fn packed(occlusion: u8) -> Material {
    Material {
        color: [0.85, 0.7, 0.52, 1.0],
        metallic: 0.7,
        roughness: 0.8,
        orm_tex: Some(texel("orm", [occlusion, 139, 93, 255])),
        ..Material::default()
    }
}

fn sample(material: Material, sun_intensity: f64) -> [f64; 3] {
    const SIDE: usize = 33;
    let mut panel = make_box(2.0, 0.25, 2.0, 0);
    // Use a nonzero material index to exercise the material binding as well as shading.
    panel.materials = vec![Material::default(), material];
    for face in &mut panel.faces {
        face.mat_id = 1;
        face.uvs = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    }
    let mut scene = Scene::new();
    scene.set_part("panel", panel).expect("valid panel");
    scene.lighting.camera = Some(SceneCamera {
        eye: Vec3::new(0.0, -3.0, 0.0),
        target: Vec3::ZERO,
        fov_deg: 45.0,
        aspect: None,
        near: 0.1,
        far: Some(20.0),
    });
    scene.lighting.set_light(SceneLight {
        name: "sun".into(),
        kind: LightKind::Sun,
        at: Vec3::ZERO,
        dir: Vec3::new(-0.46, 0.87, -0.18),
        color: [1.0; 3],
        // Keep a zero-intensity light for the ambient-only runs to suppress the default sun.
        intensity: sun_intensity,
        range: None,
    });
    scene.lighting.post = Some(PostSettings {
        tonemap: PostTonemap::None,
        ..PostSettings::default()
    });

    let (rgba, w, h) = render_lit_rgba_ctx(
        &mut LitRenderContext::default(),
        &scene,
        SIDE,
        SIDE,
        1,
        false,
        0.0,
        LitRenderOptions {
            film_transparent: true,
            ..LitRenderOptions::default()
        },
    )
    .expect("render native raster panel");
    assert_eq!((w, h), (SIDE, SIDE));
    // Average an interior patch to damp 8-bit dithering, after recovering linear RGB.
    let mut rgb = [0.0; 3];
    for y in (h / 2 - 2)..=(h / 2 + 2) {
        for x in (w / 2 - 2)..=(w / 2 + 2) {
            let i = (y * w + x) * 4;
            assert_eq!(rgba[i + 3], 255, "fixture must cover the sample patch");
            for ch in 0..3 {
                let srgb = f64::from(rgba[i + ch]) / 255.0;
                rgb[ch] += if srgb <= 0.04045 {
                    srgb / 12.92
                } else {
                    ((srgb + 0.055) / 1.055).powf(2.4)
                };
            }
        }
    }
    rgb.map(|channel| channel / 25.0)
}

fn assert_rgb_close(actual: [f64; 3], expected: [f64; 3], tol: f64, context: &str) {
    assert!(
        (0..3).all(|ch| (actual[ch] - expected[ch]).abs() < tol),
        "{context}: got {actual:?}, expected {expected:?}"
    );
}

#[test]
fn packed_ao_strength_blends_with_neutral_visibility_in_linear_light() {
    let dark = sample(packed(0), 0.0);
    let bright = sample(packed(255), 0.0);
    assert!(bright[0] > dark[0] + 0.01, "ambient probe has no contrast");

    let mut disabled = packed(0);
    disabled.occlusion_strength = 0.0;
    assert_rgb_close(sample(disabled, 0.0), bright, 0.001, "zero strength");

    let mut half = packed(0);
    half.occlusion_strength = 0.5;
    assert_rgb_close(
        sample(half, 0.0),
        std::array::from_fn(|ch| (dark[ch] + bright[ch]) * 0.5),
        0.001,
        "half strength",
    );
}

#[test]
fn separate_ao_overrides_orm_red_without_darkening_direct_sun() {
    let dark = sample(packed(0), 0.0);
    let bright = sample(packed(255), 0.0);
    let mut separate_white = packed(0);
    // Different G/B detect accidental reuse of this texture for roughness or metallic.
    separate_white.occlusion_tex = Some(texel("separate_white", [255, 19, 227, 255]));
    assert_rgb_close(
        sample(separate_white.clone(), 0.0),
        bright,
        0.001,
        "separate AO overrides packed red",
    );

    let mut standalone_black = packed(0);
    standalone_black.orm_tex = None;
    standalone_black.occlusion_tex = Some(texel("standalone_black", [0, 221, 29, 255]));
    assert_rgb_close(
        sample(standalone_black, 0.0),
        dark,
        0.001,
        "separate AO works without ORM",
    );

    let direct_dark = sample(packed(0), 1.0);
    let direct_bright = sample(separate_white, 1.0);
    assert!(direct_dark[0] > dark[0] + 0.06, "sun probe has no contrast");
    assert_rgb_close(
        std::array::from_fn(|ch| direct_bright[ch] - direct_dark[ch]),
        std::array::from_fn(|ch| bright[ch] - dark[ch]),
        0.004,
        "material occlusion must not attenuate direct sun",
    );
}
