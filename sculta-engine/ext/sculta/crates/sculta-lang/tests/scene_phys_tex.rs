use sculta_core::anim::AnimProp;
use sculta_core::Scene;
use sculta_lang::{eval_script, Dialect};

const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

fn parse_glb_json(glb: &[u8]) -> serde_json::Value {
    assert!(glb.len() >= 20 && &glb[0..4] == b"glTF" && &glb[16..20] == b"JSON");
    let jlen = u32::from_le_bytes([glb[12], glb[13], glb[14], glb[15]]) as usize;
    serde_json::from_slice(&glb[20..20 + jlen]).expect("valid glb json")
}

#[test]
fn bake_physics_single_ball_drops_to_ground_and_exports_glb_animation() {
    let mut s = Scene::new();
    let src = r#"
ball = sphere(1) | move(0, 0, 10)
bake_physics(nodes=["ball"], seconds=2, fps=24, ground=0, restitution=0.1)
"#;
    eval_script(&mut s, Dialect::Pipe, src).expect("bake_physics should succeed");

    let track = s
        .anim
        .tracks
        .iter()
        .find(|t| t.node == "ball" && t.prop == AnimProp::Pos)
        .expect("Pos track for ball");
    assert!(track.keys.len() >= 2);
    let first = &track.keys[0];
    assert_eq!(first.t, 0.0);
    assert!(first.v[0].abs() < 1e-6 && first.v[1].abs() < 1e-6 && first.v[2].abs() < 1e-6);

    let last = track.keys.last().expect("last key");
    assert!(
        (last.v[2] - (-9.0)).abs() < 0.2,
        "expected final displacement z near -9.0, got {}",
        last.v[2]
    );

    let glb = s.export_scene_glb_bytes(true).expect("glb export");
    let j = parse_glb_json(&glb);
    let nodes = j["nodes"].as_array().expect("nodes");
    let ball_idx = nodes
        .iter()
        .position(|n| n["name"] == "ball" && n.get("mesh").is_some())
        .expect("ball node");

    let anims = j["animations"].as_array().expect("animations");
    assert!(!anims.is_empty());
    let channels = anims[0]["channels"].as_array().expect("channels");
    assert!(
        channels.iter().any(|c| {
            c["target"]["node"].as_u64() == Some(ball_idx as u64)
                && c["target"]["path"] == "translation"
        }),
        "expected translation channel targeting ball"
    );
}

#[test]
fn bake_physics_two_balls_collide_and_separate() {
    let mut s = Scene::new();
    // Two overlapping/adjacent spheres of radius 1 falling together
    let src = r#"
a = sphere(1) | move(-0.2, 0, 5)
b = sphere(1) | move(0.2, 0, 5)
bake_physics(nodes=["a", "b"], seconds=1.5, fps=24, ground=0, restitution=0.3)
"#;
    eval_script(&mut s, Dialect::Pipe, src).expect("two-ball bake_physics should succeed");

    let ta = s
        .anim
        .tracks
        .iter()
        .find(|t| t.node == "a" && t.prop == AnimProp::Pos)
        .expect("track a");
    let tb = s
        .anim
        .tracks
        .iter()
        .find(|t| t.node == "b" && t.prop == AnimProp::Pos)
        .expect("track b");

    let da = ta.keys.last().expect("last a").v;
    let db = tb.keys.last().expect("last b").v;
    let pa = [-0.2 + da[0], da[1], 5.0 + da[2]];
    let pb = [0.2 + db[0], db[1], 5.0 + db[2]];
    let dist = ((pb[0] - pa[0]).powi(2) + (pb[1] - pa[1]).powi(2) + (pb[2] - pa[2]).powi(2)).sqrt();
    let radius = 1.0;
    assert!(
        dist >= 2.0 * radius * 0.95,
        "expected separated balls dist >= {}, got {dist}",
        2.0 * radius * 0.95
    );
}

#[test]
fn pendulum_produces_finite_pos_and_rot_keys_within_swing_bounds() {
    let mut s = Scene::new();
    let src = r#"
bob = box(0.4, 0.4, 1.0) | move(0, 0, 3)
pendulum(node="bob", pivot=(0, 0, 5), seconds=2, fps=24, swing=30)
"#;
    eval_script(&mut s, Dialect::Pipe, src).expect("pendulum should succeed");

    let pos_track = s
        .anim
        .tracks
        .iter()
        .find(|t| t.node == "bob" && t.prop == AnimProp::Pos)
        .expect("Pos track");
    let rot_track = s
        .anim
        .tracks
        .iter()
        .find(|t| t.node == "bob" && t.prop == AnimProp::Rot)
        .expect("Rot track");

    let expected_frames = 48usize;
    assert_eq!(pos_track.keys.len(), expected_frames);
    assert_eq!(rot_track.keys.len(), expected_frames);

    for k in &pos_track.keys {
        assert!(k.v.iter().all(|c| c.is_finite()), "non-finite pos key");
    }
    for k in &rot_track.keys {
        assert!(k.v.iter().all(|c| c.is_finite()), "non-finite rot key");
        assert!(
            k.v[1].abs() <= 31.0,
            "swing amplitude {} exceeded swing_deg + 1",
            k.v[1]
        );
    }
}

#[test]
fn proc_tex_fbm_generates_deterministic_pngs_and_exports_material_textures() {
    let script = r#"
proc_tex(name="rock.png", kind="fbm", scale=4, seed=1, size=64, color_a=(0.2,0.2,0.2), color_b=(0.7,0.65,0.6), normal="rock_n.png", normal_strength=2, orm="rock_orm.png", roughness_lo=0.4, roughness_hi=0.9)
b = box(2, 2, 2) | unwrap() | mat(name="rock_mat", base_color_tex="rock.png", normal_tex="rock_n.png", orm_tex="rock_orm.png")
"#;

    let mut s1 = Scene::new();
    eval_script(&mut s1, Dialect::Pipe, script).expect("proc_tex script 1");

    let mut s2 = Scene::new();
    eval_script(&mut s2, Dialect::Pipe, script).expect("proc_tex script 2");

    for asset in ["rock.png", "rock_n.png", "rock_orm.png"] {
        let b1 = s1.assets.get(asset).expect("asset 1 present");
        let b2 = s2.assets.get(asset).expect("asset 2 present");
        assert!(b1.starts_with(PNG_SIG), "{asset} missing PNG signature");
        assert_eq!(b1, b2, "{asset} must be deterministic");
    }

    let glb = s1.export_scene_glb_bytes(true).expect("glb export");
    let j = parse_glb_json(&glb);
    let mat = &j["materials"][0];
    assert!(
        mat["normalTexture"]["index"].as_u64().is_some(),
        "expected normalTexture in GLB material: {mat}"
    );
    assert!(
        !j["images"].as_array().expect("images").is_empty(),
        "expected images in GLB"
    );
}

#[test]
fn phys_and_proc_tex_errors_are_single_line() {
    let cases = [
        r#"bake_physics(nodes=["missing"], seconds=1)"#,
        r#"bake_physics(nodes=[], seconds=1)"#,
        r#"a = sphere(1)
bake_physics(nodes=["a"], seconds=0)"#,
        r#"proc_tex(name="bad.png", kind="foo", size=64)"#,
        r#"proc_tex(name="bad.jpg", kind="fbm", size=64)"#,
        r#"proc_tex(name="bad.png", kind="fbm", size=8)"#,
    ];

    for src in cases {
        let mut s = Scene::new();
        let err = eval_script(&mut s, Dialect::Pipe, src)
            .expect_err(&format!("expected error for:\n{src}"));
        assert_eq!(
            err.lines().count(),
            1,
            "expected single-line error for `{src}`, got: {err}"
        );
    }
}
