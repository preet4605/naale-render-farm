use sculta_core::mesh::MaterialMod;
use sculta_core::Scene;
use sculta_lang::{eval_script, Dialect};

#[test]
fn humanoid_eye_garment_skin_pores_and_hair_cards() {
    let mut scene = Scene::new();
    let script = r#"
humanoid("hero", height=1.75, voxel=0.045, eyes=true, auto_rig=true, face_shapes=true, skin_pores=0.25, at=(0, 0, 0))
eye("solo_eye", radius=0.02, iris_color=(0.15, 0.55, 0.35), pupil=0.32, seed=7, at=(1, 0, 1.5))
garment("hero_tunic", target="hero", kind="tunic", offset=0.012, thickness=0.006, subdiv=12)
garment("hero_cloak", target="hero", kind="cloak", offset=0.015, subdiv=10)
skin_ball = sphere(0.12, segs=12, rings=8) | mat("skin", color=(0.8, 0.6, 0.5), skin_pores=0.3, pore_scale=120.0, skin_warmth=0.14, skin_oil=0.18)
wigs = hair_cards(curves=[[(0.0, -0.02, 1.6), (0.0, -0.04, 1.55), (0.0, -0.06, 1.48)]], width=0.04, strand_tex=true, push_radius=0.08, push_center=(0.0, 0.0, 1.58), seed=5)
"#;
    let _obs = eval_script(&mut scene, Dialect::Pipe, script).expect("character_v3 script should succeed");

    // Humanoid body + skin material with SkinPores
    let hero = scene.get_part("hero").expect("hero part should exist");
    let hero_inv = sculta_core::MeshInvariants::compute(hero);
    assert!(hero_inv.watertight && hero_inv.non_manifold_edges == 0, "{hero_inv:?}");
    assert!(hero.verts.len() > 100 && hero.faces.len() > 100);
    let hero_mat = hero.materials.first().expect("hero skin material");
    assert!(
        hero_mat
            .surface_mods
            .iter()
            .any(|m| matches!(m, MaterialMod::SkinPores { .. })),
        "hero should have SkinPores surface mod"
    );

    // Dual-shell eyes on humanoid
    assert!(scene.get_part("hero_eye_l").is_ok());
    assert!(scene.get_part("hero_cornea_l").is_ok());
    assert!(scene.get_part("hero_eye_r").is_ok());
    assert!(scene.get_part("hero_cornea_r").is_ok());

    // 17-bone auto-rig + skin binding
    assert_eq!(scene.rig.bones.len(), 17, "expected 17 anatomical bones");
    assert!(
        scene.rig.skins.iter().any(|s| s.part == "hero"),
        "hero should be skin-bound to rig"
    );

    // 6 FACS face blendshapes
    let hero_shapes: Vec<&str> = scene
        .shapes
        .keys
        .iter()
        .filter(|k| k.part == "hero")
        .map(|k| k.name.as_str())
        .collect();
    assert_eq!(hero_shapes.len(), 6, "expected 6 FACS face shapes, got {:?}", hero_shapes);
    for expected in ["smile", "brow_furrow", "blink_l", "blink_r", "jaw_open", "sneer"] {
        assert!(hero_shapes.contains(&expected), "missing shape {expected}");
    }

    // Standalone eye
    let solo_eye = scene.get_part("solo_eye").expect("solo_eye should exist");
    assert!(solo_eye.materials.first().and_then(|m| m.base_color_tex.as_ref()).is_some());
    let solo_cornea = scene.get_part("solo_eye_cornea").expect("solo_eye_cornea should exist");
    assert!((solo_cornea.materials.first().unwrap().transmission - 1.0).abs() < 1e-4);

    // Garments
    let tunic = scene.get_part("hero_tunic").expect("hero_tunic should exist");
    assert!(tunic.verts.len() > 20 && tunic.faces.len() > 20);
    let cloak = scene.get_part("hero_cloak").expect("hero_cloak should exist");
    assert!(cloak.verts.len() > 20 && cloak.faces.len() > 20);
    assert!(cloak.materials.first().unwrap().double_sided);

    // mat(skin_pores=...)
    let ball = scene.get_part("skin_ball").expect("skin_ball should exist");
    let ball_mat = ball.materials.first().expect("skin_ball material");
    assert!(
        ball_mat.surface_mods.iter().any(|m| matches!(
            m,
            MaterialMod::SkinPores {
                pore_scale,
                pore_strength,
                warmth_variation,
                oiliness
            } if (*pore_scale - 120.0).abs() < 1e-3
                && (*pore_strength - 0.3).abs() < 1e-3
                && (*warmth_variation - 0.14).abs() < 1e-3
                && (*oiliness - 0.18).abs() < 1e-3
        )),
        "skin_ball should carry custom SkinPores params"
    );

    // hair_cards(strand_tex=true, push_radius=..., push_center=...)
    let wigs = scene.get_part("wigs").expect("wigs should exist");
    let wig_mat = wigs.materials.first().expect("wigs material");
    assert_eq!(wig_mat.alpha_cutoff, Some(0.35));
    assert!(wig_mat.double_sided);
    assert!(wig_mat.base_color_tex.is_some());
}
