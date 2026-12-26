//! Procedural texture baking to in-memory PNG scene assets (`sculta-tex`).

use sculta_tex::graph::{bake_basecolor, bake_normal, bake_orm, Graph, Node};
use sculta_tex::patterns::ColorRamp;
use sculta_tex::png_encode::encode_png_rgba8;

use crate::scene::Scene;

const VALID_KINDS: &str = "noise, fbm, voronoi, checker, brick, wave, gradient";

/// Parameters for procedural texture generation (`proc_tex`).
pub struct ProcTexSpec<'a> {
    pub name: &'a str,
    pub kind: &'a str,
    pub scale: f64,
    pub seed: u32,
    pub size: usize,
    pub color_a: [f32; 4],
    pub color_b: [f32; 4],
    pub normal: &'a str,
    pub normal_strength: f64,
    pub orm: &'a str,
    pub roughness_lo: f64,
    pub roughness_hi: f64,
}

fn validate_png_name(label: &str, name: &str) -> Result<(), String> {
    if !name.ends_with(".png") {
        return Err(format!("{label} '{name}' must end with '.png'"));
    }
    Ok(())
}

/// Bake procedural base color (and optional normal and ORM) PNGs into `scene.assets`.
pub fn bake_proc_tex(scene: &mut Scene, spec: &ProcTexSpec<'_>) -> Result<(), String> {
    if spec.name.is_empty() {
        return Err("name must not be empty".to_owned());
    }
    validate_png_name("name", spec.name)?;
    if !spec.normal.is_empty() {
        validate_png_name("normal", spec.normal)?;
        if spec.normal == spec.name {
            return Err("normal asset name must differ from name".to_owned());
        }
    }
    if !spec.orm.is_empty() {
        validate_png_name("orm", spec.orm)?;
        if spec.orm == spec.name || (!spec.normal.is_empty() && spec.orm == spec.normal) {
            return Err("orm asset name must differ from name and normal".to_owned());
        }
    }

    if !(16..=2048).contains(&spec.size) {
        return Err("size must be an integer in 16..=2048".to_owned());
    }
    if !spec.scale.is_finite() || !(0.1..=256.0).contains(&spec.scale) {
        return Err("scale must be a finite number in 0.1..=256".to_owned());
    }
    if !spec.normal_strength.is_finite() {
        return Err("normal_strength must be finite".to_owned());
    }
    if !spec.roughness_lo.is_finite() || !(0.0..=1.0).contains(&spec.roughness_lo) {
        return Err("roughness_lo must be a finite number in 0..=1".to_owned());
    }
    if !spec.roughness_hi.is_finite() || !(0.0..=1.0).contains(&spec.roughness_hi) {
        return Err("roughness_hi must be a finite number in 0..=1".to_owned());
    }

    let scale_f32 = spec.scale as f32;
    let node0 = match spec.kind {
        "noise" => Node::Noise {
            scale: scale_f32,
            seed: spec.seed,
        },
        "fbm" => Node::Fbm {
            scale: scale_f32,
            seed: spec.seed,
            octaves: 4,
        },
        "voronoi" => Node::Voronoi {
            scale: scale_f32,
            seed: spec.seed,
        },
        "checker" => Node::Checker { scale: scale_f32 },
        "brick" => Node::Brick {
            brick_w: 1.0 / scale_f32,
            brick_h: 0.5 / scale_f32,
            mortar: 0.05 / scale_f32,
            row_offset: 0.5,
        },
        "wave" => Node::Wave {
            scale: scale_f32,
            phase: 0.0,
        },
        "gradient" => Node::Gradient,
        other => {
            return Err(format!(
                "unknown kind '{other}' (valid: {VALID_KINDS})"
            ));
        }
    };

    let ramp = ColorRamp::new(vec![(0.0, spec.color_a), (1.0, spec.color_b)]);
    let g_base = Graph {
        nodes: vec![
            node0.clone(),
            Node::Ramp {
                input: 0,
                ramp,
            },
        ],
        output: 1,
    };
    let base_rgba = bake_basecolor(&g_base, spec.size, spec.size);
    let base_png = encode_png_rgba8(spec.size, spec.size, &base_rgba)?;
    scene.insert_asset(spec.name, base_png);

    if !spec.normal.is_empty() {
        let g_norm = Graph {
            nodes: vec![node0.clone()],
            output: 0,
        };
        let norm_rgba = bake_normal(&g_norm, spec.size, spec.size, spec.normal_strength as f32);
        let norm_png = encode_png_rgba8(spec.size, spec.size, &norm_rgba)?;
        scene.insert_asset(spec.normal, norm_png);
    }

    if !spec.orm.is_empty() {
        let g_occ = Graph {
            nodes: vec![Node::Const(1.0)],
            output: 0,
        };
        let g_rough = Graph {
            nodes: vec![
                node0,
                Node::Const(spec.roughness_lo as f32),
                Node::Const(spec.roughness_hi as f32),
                Node::Mix { a: 1, b: 2, t: 0 },
            ],
            output: 3,
        };
        let g_met = Graph {
            nodes: vec![Node::Const(0.0)],
            output: 0,
        };
        let orm_rgba = bake_orm(&g_occ, &g_rough, &g_met, spec.size, spec.size);
        let orm_png = encode_png_rgba8(spec.size, spec.size, &orm_rgba)?;
        scene.insert_asset(spec.orm, orm_png);
    }

    Ok(())
}
