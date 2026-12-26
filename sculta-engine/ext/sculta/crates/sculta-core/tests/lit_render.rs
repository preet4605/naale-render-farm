use sculta_core::primitives::make_box;
use sculta_core::render::render_view_png_bytes;

#[cfg(feature = "lit-render")]
mod lit {
    use sculta_core::anim::{AnimConstraint, AnimProp};
    use sculta_core::lighting::{LightKind, SceneCamera, SceneLight};
    use sculta_core::lit_render::{
        render_lit_png_bytes, render_lit_png_bytes_at, render_lit_png_bytes_with_opts,
        LitRenderOptions,
    };
    use sculta_core::math::Vec3;
    use sculta_core::primitives::make_box;
    use sculta_core::Scene;

    const PNG_SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

    fn box_scene_with_sun() -> Scene {
        let mut scene = Scene::new();
        scene.set_part("box", make_box(1.0, 1.0, 1.0, 0)).expect("set_part");
        scene.lighting.set_light(SceneLight {
            name: "sun1".to_string(),
            kind: LightKind::Sun,
            at: Vec3::ZERO,
            dir: Vec3::new(-0.4, -0.6, -0.7),
            color: [1.0, 0.98, 0.92],
            intensity: 3.0,
            range: None,
        });
        scene
    }

    #[test]
    fn box_with_sun_renders_valid_png_with_requested_dimensions() {
        let scene = box_scene_with_sun();
        let png = render_lit_png_bytes(&scene, 96, 64, 2, true).expect("render_lit_png_bytes");
        assert_eq!(&png[..8], &PNG_SIG);
        assert!(png.len() > 32);
        assert_eq!(&png[12..16], b"IHDR");
        let w = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
        let h = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
        assert_eq!((w, h), (96, 64));
    }

    #[test]
    fn lit_render_is_deterministic() {
        let scene = box_scene_with_sun();
        let a = render_lit_png_bytes(&scene, 64, 64, 2, true).expect("render a");
        let b = render_lit_png_bytes(&scene, 64, 64, 2, true).expect("render b");
        assert_eq!(a, b);
    }

    #[test]
    fn box_with_sky_renders_valid_identical_png() {
        let mut scene = Scene::new();
        scene.set_part("box", make_box(1.0, 1.0, 1.0, 0)).expect("set_part");
        scene.lighting.sky = Some(sculta_core::lighting::SkySettings {
            elevation_deg: 60.0,
            azimuth_deg: 45.0,
            turbidity: 2.5,
            strength: 1.0,
        });
        let a = render_lit_png_bytes(&scene, 64, 64, 1, true).expect("render sky a");
        let b = render_lit_png_bytes(&scene, 64, 64, 1, true).expect("render sky b");
        assert_eq!(&a[..8], &PNG_SIG);
        assert!(a.len() > 32);
        assert_eq!(&a[12..16], b"IHDR");
        let w = u32::from_be_bytes([a[16], a[17], a[18], a[19]]);
        let h = u32::from_be_bytes([a[20], a[21], a[22], a[23]]);
        assert_eq!((w, h), (64, 64));
        assert_eq!(a, b);
    }

    #[test]
    fn empty_scene_returns_err() {
        let scene = Scene::new();
        let err = render_lit_png_bytes(&scene, 64, 64, 2, true).expect_err("empty scene error");
        assert_eq!(err, "lit render needs at least one part");
    }

    #[test]
    fn zero_dimensions_return_err() {
        let scene = box_scene_with_sun();
        assert!(render_lit_png_bytes(&scene, 0, 64, 2, true).is_err());
        assert!(render_lit_png_bytes(&scene, 64, 0, 2, true).is_err());
    }

    fn png_1x1_rgba(rgba: [u8; 4]) -> Vec<u8> {
        fn push_chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            out.extend_from_slice(tag);
            out.extend_from_slice(data);
            let mut crc_buf = Vec::with_capacity(4 + data.len());
            crc_buf.extend_from_slice(tag);
            crc_buf.extend_from_slice(data);
            out.extend_from_slice(&super::crc32(&crc_buf).to_be_bytes());
        }

        let mut png = PNG_SIG.to_vec();
        // IHDR: 1x1, 8-bit RGBA (color_type = 6)
        let ihdr = [0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0];
        push_chunk(&mut png, b"IHDR", &ihdr);

        // Uncompressed zlib stream for 1 scanline: filter(0) + 4 RGBA bytes
        let raw = [0u8, rgba[0], rgba[1], rgba[2], rgba[3]];
        let mut s1: u32 = 1;
        let mut s2: u32 = 0;
        for &b in &raw {
            s1 = (s1 + u32::from(b)) % 65521;
            s2 = (s2 + s1) % 65521;
        }
        let adler = (s2 << 16) | s1;
        let mut idat = vec![0x78, 0x01, 0x01, 0x05, 0x00, 0xFA, 0xFF];
        idat.extend_from_slice(&raw);
        idat.extend_from_slice(&adler.to_be_bytes());
        push_chunk(&mut png, b"IDAT", &idat);
        push_chunk(&mut png, b"IEND", &[]);
        png
    }

    #[test]
    fn normal_and_orm_textures_render() {
        use sculta_core::mesh::{Material, Texture};
        use std::sync::Arc;

        let mut mesh = make_box(1.0, 1.0, 1.0, 0);
        for f in &mut mesh.faces {
            f.uvs = match f.verts.len() {
                4 => vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                n => vec![[0.0, 0.0]; n],
            };
        }
        if mesh.materials.is_empty() {
            mesh.materials.push(Material::default());
        }
        mesh.materials[0].normal_tex = Some(Texture {
            name: "normal".to_string(),
            mime: "image/png",
            data: Arc::from(png_1x1_rgba([128, 128, 255, 255])),
            sampler: [0; 4],
        });
        mesh.materials[0].orm_tex = Some(Texture {
            name: "orm".to_string(),
            mime: "image/png",
            data: Arc::from(png_1x1_rgba([255, 128, 0, 255])),
            sampler: [0; 4],
        });

        let mut scene = Scene::new();
        scene.set_part("box", mesh).expect("set_part");
        scene.lighting.set_light(SceneLight {
            name: "sun1".to_string(),
            kind: LightKind::Sun,
            at: Vec3::ZERO,
            dir: Vec3::new(-0.4, -0.6, -0.7),
            color: [1.0, 0.98, 0.92],
            intensity: 3.0,
            range: None,
        });

        let a = render_lit_png_bytes(&scene, 64, 64, 1, true).expect("render a");
        let b = render_lit_png_bytes(&scene, 64, 64, 1, true).expect("render b");
        assert_eq!(&a[..8], &PNG_SIG);
        assert!(a.len() > 32);
        assert_eq!(&a[12..16], b"IHDR");
        assert_eq!(a, b);
    }

    #[test]
    fn spot_light_renders() {
        let mut scene = Scene::new();
        scene.set_part("box", make_box(1.0, 1.0, 1.0, 0)).expect("set_part");
        scene.lighting.set_light(SceneLight {
            name: "spot1".to_string(),
            kind: LightKind::Spot {
                inner_deg: 15.0,
                outer_deg: 30.0,
            },
            at: Vec3::new(0.0, 0.0, 5.0),
            dir: Vec3::new(0.0, 0.0, -1.0),
            color: [1.0, 1.0, 1.0],
            intensity: 50.0,
            range: None,
        });
        let png = render_lit_png_bytes(&scene, 64, 64, 1, true).expect("spot render");
        assert_eq!(&png[..8], &PNG_SIG);
        assert!(png.len() > 32);
    }

    #[test]
    fn unit_mm_light_is_scaled() {
        use sculta_core::units::Unit;

        let mut scene = Scene::new();
        scene.unit = Unit::Millimeter;
        scene
            .set_part("box", make_box(100.0, 100.0, 100.0, 0))
            .expect("set_part");
        scene.lighting.set_light(SceneLight {
            name: "pt1".to_string(),
            kind: LightKind::Point,
            at: Vec3::new(500.0, 500.0, 500.0),
            dir: Vec3::ZERO,
            color: [1.0, 1.0, 1.0],
            intensity: 100.0,
            range: None,
        });
        let lit = render_lit_png_bytes(&scene, 64, 64, 1, false).expect("lit mm render");
        assert_eq!(&lit[..8], &PNG_SIG);

        // Compare against a zero-intensity light so the default sun is not injected.
        let mut unlit_scene = scene.clone();
        unlit_scene.lighting.lights[0].intensity = 0.0;
        let unlit = render_lit_png_bytes(&unlit_scene, 64, 64, 1, false).expect("unlit mm render");
        assert_ne!(lit, unlit, "mm-scaled point light must illuminate the box");
    }

    #[test]
    fn fog_changes_lit_render_output() {
        use sculta_core::env::FogSpec;

        let base = box_scene_with_sun();
        let png_no_fog = render_lit_png_bytes(&base, 64, 64, 1, true).expect("render without fog");

        let mut foggy = box_scene_with_sun();
        foggy.env.fog = Some(FogSpec {
            density: 0.2,
            height_falloff: 0.1,
            color: [0.7, 0.8, 0.9],
            start: 0.0,
        });
        let png_fog = render_lit_png_bytes(&foggy, 64, 64, 1, true).expect("render with fog");
        assert_eq!(&png_fog[..8], &PNG_SIG);
        assert_ne!(png_no_fog, png_fog, "fog density 0.2 must change lit render output");
    }

    #[test]
    fn anim_moving_box_changes_frames() {
        let mut scene = box_scene_with_sun();
        scene.lighting.camera = Some(SceneCamera {
            eye: Vec3::new(0.0, -8.0, 2.0),
            target: Vec3::ZERO,
            fov_deg: 45.0,
            aspect: None,
            near: 0.1,
            far: Some(100.0),
        });
        scene
            .anim
            .set_key("box", AnimProp::Pos, 0.0, [0.0, 0.0, 0.0], "linear");
        scene
            .anim
            .set_key("box", AnimProp::Pos, 2.0, [6.0, 0.0, 0.0], "linear");

        let f0 = render_lit_png_bytes_at(&scene, 64, 64, 1, true, 0.0).expect("t=0");
        let f1 = render_lit_png_bytes_at(&scene, 64, 64, 1, true, 1.0).expect("t=1");
        let f2 = render_lit_png_bytes_at(&scene, 64, 64, 1, true, 2.0).expect("t=2");
        assert_ne!(f0, f2, "t=0 and t=2 must differ");
        assert_ne!(f1, f0, "t=1 must differ from t=0");
        assert_ne!(f1, f2, "t=1 must differ from t=2");
    }

    #[test]
    fn anim_camera_track_to_moving_box_is_distinct_and_deterministic() {
        let mut scene = box_scene_with_sun();
        scene.lighting.camera = Some(SceneCamera {
            eye: Vec3::new(0.0, -6.0, 2.0),
            target: Vec3::ZERO,
            fov_deg: 45.0,
            aspect: None,
            near: 0.1,
            far: Some(100.0),
        });
        scene
            .anim
            .set_key("box", AnimProp::Pos, 0.0, [-3.0, 0.0, 0.0], "linear");
        scene
            .anim
            .set_key("box", AnimProp::Pos, 2.0, [3.0, 0.0, 0.0], "linear");
        scene.anim.set_constraint(AnimConstraint::TrackTo {
            node: "camera".to_string(),
            target: "box".to_string(),
        });

        let a0 = render_lit_png_bytes_at(&scene, 64, 64, 1, true, 0.0).expect("t=0 a");
        let b0 = render_lit_png_bytes_at(&scene, 64, 64, 1, true, 0.0).expect("t=0 b");
        let a2 = render_lit_png_bytes_at(&scene, 64, 64, 1, true, 2.0).expect("t=2 a");
        let b2 = render_lit_png_bytes_at(&scene, 64, 64, 1, true, 2.0).expect("t=2 b");
        assert_eq!(a0, b0, "t=0 must be deterministic");
        assert_eq!(a2, b2, "t=2 must be deterministic");
        assert_ne!(a0, a2, "camera TrackTo moving box must change frame");
    }

    #[test]
    fn no_anim_equivalence_between_render_lit_and_render_lit_at() {
        let scene = box_scene_with_sun();
        assert!(scene.anim.is_empty());
        let a = render_lit_png_bytes(&scene, 64, 64, 1, true).expect("render_lit_png_bytes");
        let b = render_lit_png_bytes_at(&scene, 64, 64, 1, true, 0.0)
            .expect("render_lit_png_bytes_at");
        assert_eq!(a, b);
    }

    #[test]
    fn negative_or_nan_time_returns_err() {
        let scene = box_scene_with_sun();
        for bad_t in [-0.1, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let err = render_lit_png_bytes_at(&scene, 64, 64, 1, true, bad_t)
                .expect_err("expected invalid time error");
            assert_eq!(err, "lit render time must be finite and >= 0");
            assert!(!err.contains('\n'));
        }
    }

    #[test]
    fn shape_key_weight_animation_changes_lit_render() {
        use sculta_core::shape::{ShapeKind, ShapeSpec, WeightKey};

        let mut scene = box_scene_with_sun();
        scene.lighting.camera = Some(SceneCamera {
            eye: Vec3::new(0.0, -5.0, 2.0),
            target: Vec3::ZERO,
            fov_deg: 45.0,
            aspect: None,
            near: 0.1,
            far: Some(100.0),
        });
        scene
            .shapes
            .add_shape(ShapeSpec {
                part: "box".to_string(),
                name: "shift".to_string(),
                kind: ShapeKind::Offset([1.0, 0.0, 0.0]),
                amount: 1.0,
            })
            .expect("add_shape");
        scene
            .shapes
            .add_weight(WeightKey {
                part: "box".to_string(),
                shape: "shift".to_string(),
                t: 0.0,
                value: 0.0,
            })
            .expect("add_weight t=0");
        scene
            .shapes
            .add_weight(WeightKey {
                part: "box".to_string(),
                shape: "shift".to_string(),
                t: 1.0,
                value: 1.0,
            })
            .expect("add_weight t=1");

        let f0 = render_lit_png_bytes_at(&scene, 64, 64, 1, true, 0.0).expect("t=0");
        let f1 = render_lit_png_bytes_at(&scene, 64, 64, 1, true, 1.0).expect("t=1");
        assert_eq!(&f0[..8], &PNG_SIG);
        assert_eq!(&f1[..8], &PNG_SIG);
        assert_ne!(f0, f1, "shape offset weight 0->1 must change lit render");
    }

    #[test]
    fn smooth_normals_change_sphere_shading() {
        use sculta_core::primitives::make_sphere;

        let render_sphere = |smooth_angle_deg: Option<f64>| {
            let mut mesh = make_sphere(1.0, 16, 12, 0);
            mesh.smooth_angle_deg = smooth_angle_deg;
            let mut scene = Scene::new();
            scene.set_part("sphere", mesh).expect("set_part");
            scene.lighting.set_light(SceneLight {
                name: "sun1".to_string(),
                kind: LightKind::Sun,
                at: Vec3::ZERO,
                dir: Vec3::new(-0.4, -0.6, -0.7),
                color: [1.0, 0.98, 0.92],
                intensity: 3.0,
                range: None,
            });
            render_lit_png_bytes(&scene, 64, 64, 1, true).expect("render sphere")
        };

        let smooth_png = render_sphere(Some(35.0));
        let flat_png = render_sphere(None);
        assert_eq!(&smooth_png[..8], &PNG_SIG);
        assert_eq!(&flat_png[..8], &PNG_SIG);
        assert_ne!(
            smooth_png, flat_png,
            "smooth corner normals should produce different sphere shading than flat normals"
        );
    }

    #[test]
    fn post_settings_change_output() {
        use sculta_core::lighting::PostSettings;

        let mut scene = box_scene_with_sun();
        let default_png = render_lit_png_bytes(&scene, 64, 64, 1, true).expect("default render");

        scene.lighting.post = Some(PostSettings {
            exposure: 0.5,
            ao: 0.8,
            vignette: 0.5,
            ..Default::default()
        });
        let post_png = render_lit_png_bytes(&scene, 64, 64, 1, true).expect("post render");

        assert_ne!(
            default_png, post_png,
            "post settings should change the rendered PNG output"
        );
    }

    #[test]
    fn clay_override_and_film_transparent_work() {
        use sculta_core::mesh::Material;

        let mut mesh = make_box(1.0, 1.0, 1.0, 0);
        mesh.materials = vec![Material {
            color: [1.0, 0.0, 0.0, 1.0],
            metallic: 1.0,
            roughness: 0.1,
            ..Default::default()
        }];

        let mut scene = Scene::new();
        scene.set_part("box", mesh).expect("set_part");
        scene.lighting.set_light(SceneLight {
            name: "sun1".to_string(),
            kind: LightKind::Sun,
            at: Vec3::ZERO,
            dir: Vec3::new(-0.4, -0.6, -0.7),
            color: [1.0, 1.0, 1.0],
            intensity: 3.0,
            range: None,
        });

        let png = render_lit_png_bytes_with_opts(
            &scene,
            64,
            64,
            1,
            true,
            0.0,
            LitRenderOptions {
                clay_override: true,
                film_transparent: true,
                ..LitRenderOptions::default()
            },
        )
        .expect("clay + transparent render");

        let rgba = sculta_tex::png::decode_png(&png, 16_777_216).expect("decode_png");
        assert_eq!((rgba.width, rgba.height), (64, 64));

        // Top-left background pixel must be transparent.
        assert_eq!(rgba.data[3], 0, "top-left background pixel must have alpha == 0");

        // Center pixel hits the box: neutral gray clay with opaque alpha.
        let center_idx = (32 * 64 + 32) * 4;
        let r = i32::from(rgba.data[center_idx]);
        let g = i32::from(rgba.data[center_idx + 1]);
        let b = i32::from(rgba.data[center_idx + 2]);
        let a = rgba.data[center_idx + 3];
        assert_eq!(a, 255, "center box pixel must have alpha == 255");
        assert!(
            (r - g).abs() <= 6 && (g - b).abs() <= 6,
            "center clay pixel should be neutral gray, got ({r}, {g}, {b})"
        );
    }

    #[test]
    fn non_square_16_9_render_matches_dimensions() {
        let scene = box_scene_with_sun();
        let png = render_lit_png_bytes(&scene, 160, 90, 1, true).expect("160x90 render");
        let rgba = sculta_tex::png::decode_png(&png, 16_777_216).expect("decode_png");
        assert_eq!((rgba.width, rgba.height), (160, 90));
    }

    #[test]
    fn camera_cuts_and_shake_switch_view_at_time() {
        use sculta_core::anim::CameraShakeSpec;
        use sculta_core::lighting::{CameraLens, NamedCamera};

        let mut scene = box_scene_with_sun();
        scene.lighting.set_named_camera(NamedCamera {
            name: "wide".to_string(),
            eye: Vec3::new(0.0, -8.0, 2.0),
            target: Vec3::ZERO,
            fov_deg: 55.0,
            near: 0.1,
            far: Some(100.0),
            lens: CameraLens::Perspective,
            fstop: None,
            focus_dist: None,
            shutter: 0.5,
        });
        scene.lighting.set_named_camera(NamedCamera {
            name: "close".to_string(),
            eye: Vec3::new(2.0, -3.5, 1.5),
            target: Vec3::ZERO,
            fov_deg: 35.0,
            near: 0.1,
            far: Some(100.0),
            lens: CameraLens::Perspective,
            fstop: None,
            focus_dist: None,
            shutter: 0.5,
        });
        scene.lighting.add_camera_cut(0.0, "wide");
        scene.lighting.add_camera_cut(1.0, "close");

        let f_wide = render_lit_png_bytes_at(&scene, 64, 64, 1, true, 0.5).expect("wide cut");
        let f_close = render_lit_png_bytes_at(&scene, 64, 64, 1, true, 1.5).expect("close cut");
        assert_eq!(&f_wide[..8], &PNG_SIG);
        assert_eq!(&f_close[..8], &PNG_SIG);
        assert_ne!(f_wide, f_close, "camera cut must switch active camera view");

        scene.anim.camera_shakes.push(CameraShakeSpec {
            camera: "close".to_string(),
            preset: "handheld".to_string(),
            influence: 1.0,
            speed: 1.0,
        });
        let f_close_shaken =
            render_lit_png_bytes_at(&scene, 64, 64, 1, true, 1.5).expect("shaken close cut");
        assert_eq!(&f_close_shaken[..8], &PNG_SIG);
        assert_ne!(
            f_close, f_close_shaken,
            "camera shake must perturb the active camera view"
        );
    }

    #[test]
    fn cinema_post_filmic_hc_glare_and_dispersion_render() {
        use sculta_core::lighting::{CinemaLook, CinemaPost};

        let mut scene = box_scene_with_sun();
        scene.lighting.lights[0].intensity = 8.0;
        let default_png =
            render_lit_png_bytes(&scene, 64, 64, 1, true).expect("default render");

        scene.lighting.cinema_post = Some(CinemaPost {
            glare_streaks: 0.8,
            glare_threshold: 0.5,
            glare_length: 16,
            dispersion: 0.02,
            look: CinemaLook::FilmicHighContrast,
            ..Default::default()
        });
        let cinema_png =
            render_lit_png_bytes(&scene, 64, 64, 1, true).expect("cinema post render");
        assert_eq!(&cinema_png[..8], &PNG_SIG);
        assert_ne!(
            default_png, cinema_png,
            "CinemaPost FilmicHighContrast + glare + dispersion must change output"
        );
    }

    #[test]
    fn path_tracer_engine_renders_valid_lit_frame() {
        use sculta_core::lighting::{AreaLight, SceneCamera};
        use sculta_core::lit_render::RenderEngine;
        use sculta_core::primitives::make_sphere;

        let mut scene = Scene::new();
        scene
            .set_part("sphere", make_sphere(1.0, 16, 12, 0))
            .expect("set sphere");
        let mut floor = make_box(6.0, 6.0, 0.2, 0);
        floor.translate(Vec3::new(0.0, 0.0, -1.05));
        scene.set_part("floor", floor).expect("set floor");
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

        let png = render_lit_png_bytes_with_opts(
            &scene,
            64,
            64,
            1,
            true,
            0.0,
            LitRenderOptions {
                engine: RenderEngine::PathTrace,
                samples: 16,
                denoise: true,
                ..LitRenderOptions::default()
            },
        )
        .expect("path tracer render");
        assert_eq!(&png[..8], &PNG_SIG);
        assert!(png.len() > 32);

        let rgba = sculta_tex::png::decode_png(&png, 16_777_216).expect("decode_png");
        assert_eq!((rgba.width, rgba.height), (64, 64));
        let bg_sum: u32 = rgba.data[..3].iter().map(|&c| u32::from(c)).sum();
        let lit_pixels = rgba
            .data
            .chunks_exact(4)
            .filter(|px| {
                let sum: u32 = u32::from(px[0]) + u32::from(px[1]) + u32::from(px[2]);
                sum > bg_sum + 60
            })
            .count();
        assert!(
            lit_pixels > 50,
            "expected non-black lit pixels from path tracer, got {lit_pixels} (bg sum {bg_sum})"
        );
    }

    #[test]
    fn quat_track_and_parent_hierarchy_move_child() {
        let mut scene = Scene::new();
        scene
            .set_part("parent", make_box(0.5, 0.5, 0.5, 0))
            .expect("set parent");
        scene
            .set_part("child", make_box(0.5, 0.5, 0.5, 0))
            .expect("set child");
        scene.lighting.set_light(SceneLight {
            name: "sun1".to_string(),
            kind: LightKind::Sun,
            at: Vec3::ZERO,
            dir: Vec3::new(-0.4, -0.6, -0.7),
            color: [1.0, 0.98, 0.92],
            intensity: 3.0,
            range: None,
        });
        scene.lighting.camera = Some(SceneCamera {
            eye: Vec3::new(0.0, -6.0, 2.0),
            target: Vec3::ZERO,
            fov_deg: 45.0,
            aspect: None,
            near: 0.1,
            far: Some(100.0),
        });

        scene
            .anim
            .parents
            .insert("child".to_string(), "parent".to_string());
        scene
            .anim
            .set_key("parent", AnimProp::Pos, 0.0, [0.0, 0.0, 0.0], "linear");
        scene
            .anim
            .set_key("parent", AnimProp::Pos, 1.0, [1.5, 0.0, 0.5], "linear");
        let s = std::f64::consts::FRAC_1_SQRT_2;
        scene
            .anim
            .set_quat_key("parent", 0.0, [0.0, 0.0, 0.0, 1.0]);
        scene.anim.set_quat_key("parent", 1.0, [0.0, 0.0, s, s]);
        scene
            .anim
            .set_quat_key("child", 0.0, [0.0, 0.0, 0.0, 1.0]);
        scene.anim.set_quat_key("child", 1.0, [s, 0.0, 0.0, s]);

        let f0 = render_lit_png_bytes_at(&scene, 64, 64, 1, true, 0.0).expect("t=0");
        let f1 = render_lit_png_bytes_at(&scene, 64, 64, 1, true, 1.0).expect("t=1");
        assert_eq!(&f0[..8], &PNG_SIG);
        assert_eq!(&f1[..8], &PNG_SIG);
        assert_ne!(
            f0, f1,
            "parent hierarchy and quat tracks must move/rotate child at t=1"
        );
    }
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

#[test]
fn existing_render_view_png_bytes_is_unchanged() {
    let mesh = make_box(1.0, 1.0, 1.0, 0);
    let a = render_view_png_bytes(&mesh, 64, "iso").expect("render a");
    let b = render_view_png_bytes(&mesh, 64, "iso").expect("render b");
    assert_eq!(a, b);
    // Recorded by running `render_view_png_bytes(&make_box(1.0, 1.0, 1.0, 0), 64, "iso")`
    // on the unmodified renderer and computing IEEE 802.3 CRC32 over the resulting PNG bytes.
    assert_eq!(crc32(&a), 354_249_799);
}
