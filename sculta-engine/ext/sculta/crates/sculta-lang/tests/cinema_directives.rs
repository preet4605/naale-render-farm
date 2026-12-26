use sculta_core::anim::CameraShakeSpec;
use sculta_core::lighting::{
    CameraCut, CameraLens, CinemaLook, CinemaPost, HdriSettings, OutlineSpec, StylizeSpec,
    ToonSpec,
};
use sculta_core::math::Vec3;
use sculta_core::Scene;
use sculta_lang::{eval_script, Dialect};

#[test]
fn anim_import_from_memory_asset() {
    let mut s = Scene::new();
    s.allow_fs_import = false;
    let json = r#"{
        "fps": 30,
        "parents": { "Wheel": "Car" },
        "tracks": [
            { "node": "Car", "prop": "pos", "keys": [[0.0, 0.0, 0.0, 0.0], [1.0, 10.0, 0.0, 0.0]] }
        ]
    }"#;
    s.insert_asset("drive.json", json.as_bytes().to_vec());

    let obs = eval_script(&mut s, Dialect::Pipe, "anim_import(\"drive.json\")\n")
        .expect("anim_import from asset should succeed");
    assert!(obs.ok, "observation should be ok: {}", obs.text);
    assert_eq!(s.anim.fps, 30.0);
    assert_eq!(s.anim.parents.get("Wheel").map(String::as_str), Some("Car"));
    assert_eq!(s.anim.tracks.len(), 1);
    assert_eq!(s.anim.tracks[0].keys.len(), 2);
}

#[test]
fn anim_import_respects_fs_import_guard() {
    let mut s = Scene::new();
    s.allow_fs_import = false;
    let err = eval_script(&mut s, Dialect::Pipe, "anim_import(\"missing.json\")\n")
        .expect_err("anim_import without asset must fail when allow_fs_import=false");
    assert!(err.contains("sandboxed") || err.contains("filesystem"), "unexpected error: {err}");
}

#[test]
fn parent_sets_hierarchy() {
    let mut s = Scene::new();
    let obs = eval_script(&mut s, Dialect::Pipe, "parent(\"WheelFL\", \"Body\")\n")
        .expect("parent should succeed");
    assert!(obs.ok, "observation should be ok: {}", obs.text);
    assert_eq!(s.anim.parents.get("WheelFL").map(String::as_str), Some("Body"));
}

#[test]
fn camera_named_and_cut_timeline() {
    let mut s = Scene::new();
    let src = "\
camera_named(\"wide\", eye=(0, -10, 3), target=(0, 0, 1), fov=35, near=0.1, far=250, lens=\"perspective\", fstop=2.8, focus=8.5, shutter=0.5)
camera_named(\"fisheye\", eye=(1, -2, 1.5), target=(0, 0, 1), fov=180, lens=\"fisheye_equisolid\")
cut(0.0, \"wide\")
cut(2.5, \"fisheye\")
";
    let obs = eval_script(&mut s, Dialect::Pipe, src).expect("camera_named and cut should succeed");
    assert!(obs.ok, "observation should be ok: {}", obs.text);
    assert_eq!(s.lighting.cameras.len(), 2);

    let wide = &s.lighting.cameras[0];
    assert_eq!(wide.name, "wide");
    assert_eq!(wide.eye, Vec3::new(0.0, -10.0, 3.0));
    assert_eq!(wide.target, Vec3::new(0.0, 0.0, 1.0));
    assert_eq!(wide.fov_deg, 35.0);
    assert_eq!(wide.near, 0.1);
    assert_eq!(wide.far, Some(250.0));
    assert_eq!(wide.lens, CameraLens::Perspective);
    assert_eq!(wide.fstop, Some(2.8));
    assert_eq!(wide.focus_dist, Some(8.5));
    assert_eq!(wide.shutter, 0.5);

    let fisheye = &s.lighting.cameras[1];
    assert_eq!(fisheye.name, "fisheye");
    assert_eq!(fisheye.lens, CameraLens::FisheyeEquisolid);
    assert_eq!(fisheye.fov_deg, 180.0);
    assert_eq!(fisheye.fstop, None);
    assert_eq!(fisheye.focus_dist, None);

    assert_eq!(
        s.lighting.camera_cuts,
        vec![
            CameraCut { t: 0.0, camera: "wide".into() },
            CameraCut { t: 2.5, camera: "fisheye".into() },
        ]
    );
    assert_eq!(
        s.lighting.active_camera_at(1.0).map(|c| c.name.as_str()),
        Some("wide")
    );
    assert_eq!(
        s.lighting.active_camera_at(2.5).map(|c| c.name.as_str()),
        Some("fisheye")
    );
}

#[test]
fn shake_adds_camera_shake_spec() {
    let mut s = Scene::new();
    let src = "shake(\"wide\", preset=\"investigation\", influence=0.75, speed=1.4)\n";
    let obs = eval_script(&mut s, Dialect::Pipe, src).expect("shake should succeed");
    assert!(obs.ok, "observation should be ok: {}", obs.text);
    assert_eq!(
        s.anim.camera_shakes,
        vec![CameraShakeSpec {
            camera: "wide".into(),
            preset: "investigation".into(),
            influence: 0.75,
            speed: 1.4,
        }]
    );
}

#[test]
fn area_light_with_kelvin() {
    let mut s = Scene::new();
    let src = "area_light(\"key_soft\", at=(2, -3, 4), dir=(0, 1, -1), kelvin=3300, intensity=250, radius=1.5, spread=90, visible=true)\n";
    let obs = eval_script(&mut s, Dialect::Pipe, src).expect("area_light should succeed");
    assert!(obs.ok, "observation should be ok: {}", obs.text);
    assert_eq!(s.lighting.area_lights.len(), 1);

    let l = &s.lighting.area_lights[0];
    assert_eq!(l.name, "key_soft");
    assert_eq!(l.at, Vec3::new(2.0, -3.0, 4.0));
    assert_eq!(l.dir, Vec3::new(0.0, 1.0, -1.0));
    assert_eq!(l.intensity, 250.0);
    assert_eq!(l.radius, 1.5);
    assert_eq!(l.spread_deg, 90.0);
    assert!(l.visible_camera);
    // 3300K is warm tungsten: red > green > blue, all within [0, 1].
    assert!(l.color[0] > l.color[1] && l.color[1] > l.color[2], "color={:?}", l.color);
    assert!(l.color.iter().all(|&c| (0.0..=1.0).contains(&c)));
}

#[test]
fn hdri_sets_environment() {
    let mut s = Scene::new();
    let src = "hdri(\"studio.hdr\", light=1.25, camera=0.4, rot=45.0)\n";
    let obs = eval_script(&mut s, Dialect::Pipe, src).expect("hdri should succeed");
    assert!(obs.ok, "observation should be ok: {}", obs.text);
    assert_eq!(
        s.lighting.hdri,
        Some(HdriSettings {
            path: "studio.hdr".into(),
            light_strength: 1.25,
            camera_strength: 0.4,
            rotation_deg: 45.0,
        })
    );
}

#[test]
fn cinema_post_sets_and_merges_settings() {
    let mut s = Scene::new();
    let src = "\
cinema_post(glare=0.6, glare_threshold=1.5, glare_length=48, distortion=-0.02, dispersion=0.01, fit=false, lift=(0.01, 0.0, -0.01), gamma=(1.0, 1.05, 1.1), gain=(1.1, 1.0, 0.95), sat=1.15, mist_start=5.0, mist_depth=40.0, mist_color=(0.6, 0.7, 0.85), mist_quadratic=false, look=\"filmic_hc\")
";
    let obs = eval_script(&mut s, Dialect::Pipe, src).expect("cinema_post should succeed");
    assert!(obs.ok, "observation should be ok: {}", obs.text);
    assert_eq!(
        s.lighting.cinema_post,
        Some(CinemaPost {
            glare_streaks: 0.6,
            glare_threshold: 1.5,
            glare_length: 48,
            lens_distortion: -0.02,
            dispersion: 0.01,
            lens_fit: false,
            lift: [0.01, 0.0, -0.01],
            gamma: [1.0, 1.05, 1.1],
            gain: [1.1, 1.0, 0.95],
            saturation: 1.15,
            mist_start: 5.0,
            mist_depth: 40.0,
            mist_color: [0.6, 0.7, 0.85],
            mist_quadratic: false,
            look: CinemaLook::FilmicHighContrast,
        })
    );

    eval_script(&mut s, Dialect::Pipe, "cinema_post(look=\"agx_hc\")\n")
        .expect("second cinema_post should merge");
    assert_eq!(
        s.lighting.cinema_post.map(|c| c.look),
        Some(CinemaLook::AgxHighContrast)
    );
    assert_eq!(
        s.lighting.cinema_post.map(|c| c.glare_length),
        Some(48)
    );
}

#[test]
fn cinema_directives_rollback_on_error() {
    let mut s = Scene::new();
    eval_script(&mut s, Dialect::Pipe, "cinema_post(look=\"filmic_hc\")\n")
        .expect("initial cinema_post");
    let expected = s.lighting.cinema_post;
    let err = eval_script(
        &mut s,
        Dialect::Pipe,
        "cinema_post(glare=1.0)\ncinema_post(look=\"unknown_look\")\n",
    )
    .expect_err("invalid look should fail and roll back");
    assert!(err.contains("look"), "unexpected error: {err}");
    assert_eq!(s.lighting.cinema_post, expected);
}

#[test]
fn camera_named_numeric_lens_and_projection() {
    let mut s = Scene::new();
    let src = "\
camera_named(\"C\", eye=(0, -5, 1), target=(0, 0, 1), lens=50)
camera_named(\"F\", eye=(0, -5, 1), target=(0, 0, 1), lens=\"fisheye_equisolid\", fov=180)
camera_named(\"FP\", eye=(0, -5, 1), target=(0, 0, 1), lens=50, projection=\"fisheye_equisolid\")
";
    eval_script(&mut s, Dialect::Pipe, src).expect("numeric lens and fisheye should succeed");
    assert_eq!(s.lighting.cameras.len(), 3);

    let c = &s.lighting.cameras[0];
    assert_eq!(c.lens, CameraLens::Perspective);
    assert!((c.fov_deg - 26.99).abs() < 0.01, "expected ~26.99, got {}", c.fov_deg);

    let f = &s.lighting.cameras[1];
    assert_eq!(f.lens, CameraLens::FisheyeEquisolid);
    assert_eq!(f.fov_deg, 180.0);

    let fp = &s.lighting.cameras[2];
    assert_eq!(fp.lens, CameraLens::FisheyeEquisolid);
    assert!((fp.fov_deg - 26.99).abs() < 0.01, "expected ~26.99, got {}", fp.fov_deg);

    let err_both = eval_script(
        &mut s,
        Dialect::Pipe,
        "camera_named(\"E1\", eye=(0,-5,1), target=(0,0,1), lens=50, fov=40)\n",
    )
    .expect_err("lens + fov should fail");
    assert!(err_both.contains("give fov or lens, not both"), "{err_both}");

    let err_neg = eval_script(
        &mut s,
        Dialect::Pipe,
        "camera_named(\"E2\", eye=(0,-5,1), target=(0,0,1), lens=-1)\n",
    )
    .expect_err("negative lens should fail");
    assert!(err_neg.contains("must be > 0"), "{err_neg}");

    let err_proj = eval_script(
        &mut s,
        Dialect::Pipe,
        "camera_named(\"E3\", eye=(0,-5,1), target=(0,0,1), lens=\"perspective\", projection=\"fisheye_equisolid\")\n",
    )
    .expect_err("string lens + projection should fail");
    assert!(err_proj.contains("not both"), "{err_proj}");
}

#[test]
fn toon_defaults_and_overrides() {
    let mut s = Scene::new();
    let obs = eval_script(&mut s, Dialect::Pipe, "toon()\n").expect("toon() should succeed");
    assert!(obs.ok, "observation should be ok: {}", obs.text);
    assert_eq!(s.lighting.toon, Some(ToonSpec::default()));

    let src = "toon(bands=4, softness=0.02, shadow=(0.2,0.3,0.5), rim=0.4, spec_thresh=0.7)\n";
    let obs2 = eval_script(&mut s, Dialect::Pipe, src).expect("toon overrides should succeed");
    assert!(obs2.ok, "observation should be ok: {}", obs2.text);
    assert_eq!(
        s.lighting.toon,
        Some(ToonSpec {
            bands: 4,
            softness: 0.02,
            shadow: [0.2, 0.3, 0.5],
            rim: 0.4,
            spec: 0.7,
        })
    );
}

#[test]
fn toon_rejects_invalid_args() {
    let cases = [
        "toon(bands=1)\n",
        "toon(bands=9)\n",
        "toon(softness=0.8)\n",
        "toon(shadow=(1.5,0,0))\n",
        "toon(rim=-0.1)\n",
        "toon(spec=0.5, spec_thresh=0.6)\n",
    ];
    for src in cases {
        let mut s = Scene::new();
        eval_script(&mut s, Dialect::Pipe, src)
            .expect_err(&format!("expected failure for: {src}"));
        assert_eq!(s.lighting.toon, None, "failed call should not mutate scene: {src}");
    }
}

#[test]
fn outline_defaults_overrides_and_validation() {
    let mut s = Scene::new();
    let obs = eval_script(&mut s, Dialect::Pipe, "outline()\n").expect("outline() should succeed");
    assert!(obs.ok, "observation should be ok: {}", obs.text);
    assert_eq!(s.lighting.outline, Some(OutlineSpec::default()));

    let src = "outline(width_px=3.0, depth_thresh=0.1, normal_thresh=0.5, id_edges=false, color=(0.1,0.1,0.1), darken_albedo=0.4)\n";
    eval_script(&mut s, Dialect::Pipe, src).expect("outline overrides should succeed");
    assert_eq!(
        s.lighting.outline,
        Some(OutlineSpec {
            width_px: 3.0,
            depth_thresh: 0.1,
            normal_thresh: 0.5,
            id_edges: false,
            color: Some([0.1, 0.1, 0.1]),
            darken_albedo: 0.4,
        })
    );

    eval_script(&mut s, Dialect::Pipe, "outline(color=\"auto\", width=1.5)\n")
        .expect("outline color=\"auto\" and width= alias should succeed");
    let got = s.lighting.outline.expect("outline should be set");
    assert_eq!(got.color, None);
    assert_eq!(got.width_px, 1.5);

    let prev = s.lighting.outline;
    for bad in ["outline(width_px=-1)\n", "outline(darken_albedo=2)\n"] {
        eval_script(&mut s, Dialect::Pipe, bad).expect_err(&format!("expected failure for: {bad}"));
        assert_eq!(s.lighting.outline, prev, "failed call should not mutate scene: {bad}");
    }
}

#[test]
fn stylize_directives_set_merge_and_validate() {
    let mut s = Scene::new();
    let src = "\
pixelate(scale=4, dither=0.08)
palette(colors=[(0.1, 0.2, 0.3), (0.8, 0.7, 0.6)])
posterize(levels=6)
halftone(freq=6, cmyk=true)
kuwahara(radius=3)
lut(path=\"warm.cube\")
tilt_shift(band=0.15, blur_px=6, sat=1.15)
step_anim(fps=12)
";
    let obs = eval_script(&mut s, Dialect::Pipe, src).expect("stylize directives should succeed");
    assert!(obs.ok, "observation should be ok: {}", obs.text);
    assert_eq!(
        s.lighting.stylize,
        Some(StylizeSpec {
            kuwahara_radius: 3,
            tilt_shift: Some((0.15, 6.0, 1.15)),
            pixelate: Some((4, 0.08)),
            posterize_levels: 6,
            palette: vec![[0.1, 0.2, 0.3], [0.8, 0.7, 0.6]],
            halftone: Some((6.0, true)),
            lut_path: Some("warm.cube".into()),
            step_anim_fps: Some(12.0),
        })
    );

    // Partial update merges with existing StylizeSpec without clobbering other fields.
    eval_script(&mut s, Dialect::Pipe, "posterize(8)\nkuwahara(2)\nstep_anim(24)\n")
        .expect("positional stylize overrides should succeed");
    let got = s.lighting.stylize.as_ref().expect("stylize should remain set");
    assert_eq!(got.posterize_levels, 8);
    assert_eq!(got.kuwahara_radius, 2);
    assert_eq!(got.step_anim_fps, Some(24.0));
    assert_eq!(got.pixelate, Some((4, 0.08)));
    assert_eq!(got.lut_path.as_deref(), Some("warm.cube"));

    let prev = s.lighting.stylize.clone();
    let bad_cases = [
        "pixelate(scale=1)\n",
        "pixelate(dither=0.9)\n",
        "palette(colors=[(1.5, 0.0, 0.0)])\n",
        "posterize(levels=1)\n",
        "posterize(levels=40)\n",
        "halftone(freq=1.0)\n",
        "kuwahara(radius=7)\n",
        "lut(path=\"\")\n",
        "tilt_shift(band=0.8)\n",
        "step_anim(fps=0)\n",
    ];
    for bad in bad_cases {
        eval_script(&mut s, Dialect::Pipe, bad)
            .expect_err(&format!("expected validation failure for: {bad}"));
        assert_eq!(
            s.lighting.stylize, prev,
            "failed stylize call should not mutate scene: {bad}"
        );
    }
}
