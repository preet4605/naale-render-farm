//! Optional native masonry finish. Each bake adds only in-memory PNG assets.

/// Ashlar blocks are 0.5 m wide and 0.25 m tall on the kit's metre-scale UVs.
/// The brick mask yields 0 for mortar, so its first roughness endpoint is higher.
/// The packed maps contain neutral occlusion (R), roughness (G), and zero metal (B).
pub(super) const MASONRY_BAKES: &str = r#"proc_tex(name="asset_kit_ashlar_base.png", kind="brick", scale=2, size=256, color_a=(0.62,0.60,0.56), color_b=(0.73,0.71,0.67), normal="asset_kit_ashlar_normal.png", normal_strength=0.26, orm="asset_kit_ashlar_orm.png", roughness_lo=0.94, roughness_hi=0.81)
proc_tex(name="asset_kit_dressed_base.png", kind="fbm", scale=16, seed=23717, size=128, color_a=(0.53,0.51,0.47), color_b=(0.61,0.58,0.53), normal="asset_kit_dressed_normal.png", normal_strength=0.68, orm="asset_kit_dressed_orm.png", roughness_lo=0.81, roughness_hi=0.93)
"#;

pub(super) const MASONRY_STONE: &str = r#"mat("stone", color=(1,1,1), metallic=0, roughness=1, base_color_tex="asset_kit_ashlar_base.png", normal_tex="asset_kit_ashlar_normal.png", orm_tex="asset_kit_ashlar_orm.png")"#;

// The trim and approach share the grain; small factors distinguish cut from worn stone.
pub(super) const MASONRY_TRIM: &str = r#"mat("dressed_stone", color=(1,1,1), metallic=0, roughness=0.79, normal_scale=0.65, base_color_tex="asset_kit_dressed_base.png", normal_tex="asset_kit_dressed_normal.png", orm_tex="asset_kit_dressed_orm.png")"#;
pub(super) const MASONRY_APPROACH: &str = r#"mat("approach_stone", color=(0.96,0.95,0.93), metallic=0, roughness=1, base_color_tex="asset_kit_dressed_base.png", normal_tex="asset_kit_dressed_normal.png", orm_tex="asset_kit_dressed_orm.png")"#;
