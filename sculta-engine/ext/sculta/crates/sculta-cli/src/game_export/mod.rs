//! Bounded game-export recipe: real geometry, chart-backed normal baking, LODs,
//! and compound collision. This is an additive static masonry profile, not a
//! generic remesher or an implicit glTF physics/LOD extension.
mod bake;
mod collision;
pub(crate) mod factory;
mod geometry;
mod native;
#[path = "../sculpt/storage.rs"]
mod storage;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

pub(crate) const USAGE: &str = "game-export example NEW-RECIPE.json\n  sculta game-export build RECIPE.json NEW-DIR\n  sculta game-export inspect DIR\n  sculta game-export verify DIR";

const SCHEMA: u32 = 1;
const SOURCE_N: usize = 28;
const LEVELS: [(&str, &str, usize, u32, Option<f64>); 3] = [
    ("lod0.glb", "lod0-normal.png", 4, 2048, Some(8.0)),
    ("lod1.glb", "lod1-normal.png", 2, 1024, Some(20.0)),
    ("lod2.glb", "lod2-normal.png", 1, 512, None),
];
const FILES: &[&str] = &[
    "recipe.json",
    "manifest.json",
    "bake-layout.json",
    "report.json",
    "high.glb",
    "flat-lod0.glb",
    "lod0.glb",
    "lod1.glb",
    "lod2.glb",
    "lod0-normal.png",
    "lod1-normal.png",
    "lod2-normal.png",
];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Recipe {
    schema: u32,
    profile: String,
    label: String,
    pub clear_width_m: f64,
    pub spring_y_m: f64,
    pub ring_m: f64,
    pub depth_m: f64,
    pub voussoirs: u32,
    pub courses: u32,
    pub joint_m: f64,
    pub worn_m: f64,
    pub chisel_m: f64,
    pub seed: u32,
}

impl Default for Recipe {
    fn default() -> Self {
        Self {
            schema: SCHEMA,
            profile: "charted_stone_arch".into(),
            label: "Sable Gate".into(),
            clear_width_m: 1.8,
            spring_y_m: 1.8,
            ring_m: 0.36,
            depth_m: 0.60,
            voussoirs: 9,
            courses: 4,
            joint_m: 0.014,
            worn_m: 0.005,
            chisel_m: 0.008,
            seed: 13,
        }
    }
}

impl Recipe {
    fn validate(&self) -> Result<(), String> {
        if self.schema != SCHEMA || self.profile != "charted_stone_arch" {
            return Err("expected schema 1 and profile charted_stone_arch".into());
        }
        if self.label.trim().is_empty()
            || self.label.len() > 80
            || self.label.chars().any(char::is_control)
        {
            return Err("label must contain 1..80 ordinary UTF-8 bytes".into());
        }
        for (name, value, lo, hi) in [
            ("clear_width_m", self.clear_width_m, 1.58, 2.80),
            ("spring_y_m", self.spring_y_m, 1.45, 2.70),
            ("ring_m", self.ring_m, 0.24, 0.60),
            ("depth_m", self.depth_m, 0.38, 1.0),
            ("joint_m", self.joint_m, 0.004, 0.025),
            ("worn_m", self.worn_m, 0.0, 0.006),
            ("chisel_m", self.chisel_m, 0.0, 0.008),
        ] {
            if !(lo..=hi).contains(&value) {
                return Err(format!("{name} must be finite and in {lo}..={hi} metres"));
            }
        }
        if !matches!(self.voussoirs, 7 | 9 | 11) || !(3..=5).contains(&self.courses) {
            return Err(
                "charted masonry requires 7, 9 or 11 voussoirs, and 3..=5 courses per pier".into(),
            );
        }
        Ok(())
    }
}

/// A regular chart with n intervals (row stride n+1). s=i/n, t=j/n.
/// Outward triangles are [00,10,11] and [00,11,01]. UV coordinates for
/// these charts use direct glTF image rows, not native Face's V-up storage.
#[derive(Debug)]
pub(super) struct Chart {
    pub n: usize,
    pub positions: Vec<[f64; 3]>,
    pub normals: Vec<[f64; 3]>,
}

#[derive(Debug)]
pub(super) struct Stone {
    pub id: String,
    pub color_srgb: [f32; 3],
    pub charts: Vec<Chart>,
}

fn compile(r: &Recipe) -> Result<BTreeMap<String, Vec<u8>>, String> {
    r.validate()?;
    let colliders = collision::make(r)?;
    let high = geometry::build(r, SOURCE_N, true)?;
    let mut files = BTreeMap::new();
    let mut levels = Vec::new();
    let mut layout = Vec::new();
    let mut normal_stats = Vec::new();
    let mut previous_count = usize::MAX;
    let mut source_triangles = 0;
    for (level, &(file, normal_file, n, size, boundary)) in LEVELS.iter().enumerate() {
        let low = geometry::build(r, n, false)?;
        let result = bake::bake(&high, &low, size)?;
        if level == 0 {
            let source = native::glb(&high, &result.rects, None)?;
            let flat = native::glb(&low, &result.rects, None)?;
            source_triangles = source.triangles;
            files.insert("high.glb".into(), source.bytes);
            files.insert("flat-lod0.glb".into(), flat.bytes);
        }
        let glb = native::glb(&low, &result.rects, Some(&result.png))?;
        if glb.triangles >= previous_count || glb.triangles >= source_triangles {
            return Err("actual GLB triangle counts did not strictly decrease".into());
        }
        previous_count = glb.triangles;
        let mut chart_layout = Vec::with_capacity(result.rects.len());
        for (s, rects) in low.iter().zip(result.rects.chunks_exact(6)) {
            for (c, rect) in rects.iter().enumerate() {
                chart_layout.push(json!({"stone": s.id,"chart": c,"uv_min": rect.uv(0.0,0.0),"uv_max":rect.uv(1.0,1.0)}));
            }
        }
        levels.push(json!({"file":file,"triangles":glb.triangles,"exit_distance_m":boundary}));
        layout.push(json!({"file":file,"normal_file":normal_file,"size":size,"grid_subdivisions":n,"charts":chart_layout}));
        normal_stats.push(json!({
            "file":file,"normal_png_bytes":result.png.len(),"glb_bytes":glb.bytes.len(),
            "covered_texels":result.interior_texels,"gutter_texels":result.pad_texels,
            "non_flat_texels":result.nonflat_texels,"max_codec_error_deg_at_texel_centers":result.max_transfer_deg
        }));
        files.insert(file.into(), glb.bytes);
        files.insert(normal_file.into(), result.png);
    }
    let manifest = json!({
        "schema": SCHEMA,
        "profile": r.profile,
        "label":r.label,
        "units":"m","up":"+Y","passage":"+Z","origin":"center of aperture at floor",
        "opening":{"width_m":r.clear_width_m,"spring_y_m":r.spring_y_m,"depth_m":r.depth_m,"ring_m":r.ring_m},
        "lods":levels,"hysteresis_m":0.5,
        "distance_reference_m":[0.0,0.0,0.0],
        "selection_rule":"distance(camera, origin); away: >= threshold + half-band; near: <= threshold - half-band; hysteresis_m is the half-band",
        "colliders":colliders,
    });
    let atlas = json!({
        "schema":SCHEMA,"glTF_uv_origin":"top_left","normal_texture":"linear RGB signed tangent +Y image-up with explicit tangent.w; PNG rows and glTF V increase down; linear sampler, clamp, no mip filtering",
        "high":{"file":"high.glb","grid_subdivisions":SOURCE_N,"uv_reference":"lod0.glb"},
        "levels":layout
    });
    let report = json!({
        "schema":SCHEMA,"profile":r.profile,"high_triangles":source_triangles,"stones":high.len(),
        "runtime_triangles":levels.iter().map(|x| &x["triangles"]).collect::<Vec<_>>(),
        "collider_count":colliders.len(),"normal_stats":normal_stats,
        "mode":"same-stone actual high-triangle shading normals in authored glTF tangent basis; no procedural-color substitution",
        "scope":"static charted stone arch, no generic auto-retopology, no engine-specific physics in GLB core",
    });
    for (name, bytes) in [
        ("recipe.json", storage::json(r)?),
        ("manifest.json", storage::json(&manifest)?),
        ("bake-layout.json", storage::json(&atlas)?),
        ("report.json", storage::json(&report)?),
    ] {
        files.insert(name.into(), bytes);
    }
    Ok(files)
}

fn item<'a>(files: &'a BTreeMap<String, Vec<u8>>, key: &str) -> Result<&'a [u8], String> {
    files
        .get(key)
        .map(Vec::as_slice)
        .ok_or_else(|| format!("missing game-export payload {key}"))
}

pub(crate) fn run(args: &[String]) -> Result<Value, String> {
    match args {
        [command, out] if command == "example" => {
            storage::fresh_file(Path::new(out), &storage::json(&Recipe::default())?)?;
            Ok(json!({"recipe":out,"profile":"charted_stone_arch","schema":SCHEMA}))
        }
        [command, input, out] if command == "build" => {
            match std::fs::symlink_metadata(out) {
                Ok(_) => return Err("game-export output directory must be new".into()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("open output path: {e}")),
            }
            let input_path = Path::new(input);
            let output_path = Path::new(out);
            storage::separate_output(input_path, output_path)?;
            let bytes = storage::read(input_path, storage::SMALL)?;
            let input_real = std::fs::canonicalize(input_path)
                .map_err(|e| format!("canonical game-export recipe: {e}"))?;
            // When building from an already sealed package's saved recipe,
            // choose a sibling or another directory, never add files to source.
            if input_real
                .file_name()
                .is_some_and(|name| name == "recipe.json")
            {
                if let Some(parent) = input_real.parent() {
                    if std::fs::symlink_metadata(parent.join("checkpoint.json"))
                        .is_ok_and(|meta| meta.is_file())
                    {
                        storage::separate_output(parent, output_path)?;
                    }
                }
            }
            let recipe: Recipe = storage::decode(&bytes, "game-export recipe")?;
            let files = compile(&recipe)?;
            let report: Value = storage::decode(item(&files, "report.json")?, "build report")?;
            storage::publish(Path::new(out), files)?;
            Ok(report)
        }
        [command, dir] if matches!(command.as_str(), "inspect" | "verify") => {
            let (saved, id) = storage::verified(Path::new(dir), FILES)
                .map_err(|e| format!("game-export checkpoint: {e}"))?;
            let recipe: Recipe =
                storage::decode(item(&saved, "recipe.json")?, "game-export recipe")?;
            recipe.validate()?;
            let exact_rebuild = command == "verify";
            if exact_rebuild {
                let rebuilt = compile(&recipe)?;
                for name in FILES {
                    if item(&rebuilt, name)? != item(&saved, name)? {
                        return Err(format!("deterministic rebuild mismatch in {name}"));
                    }
                }
            }
            let report: Value = storage::decode(item(&saved, "report.json")?, "build report")?;
            let manifest: Value =
                storage::decode(item(&saved, "manifest.json")?, "runtime manifest")?;
            Ok(
                json!({"checkpoint":id.replacen("sculpt-","game-export-",1),"exact_rebuild":exact_rebuild,"report":report,"manifest":manifest}),
            )
        }
        _ => Err(format!("usage: sculta {USAGE}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recipe_rejects_invalid_physical_or_unsupported_profile() {
        let default = Recipe::default();
        assert!(default.validate().is_ok());
        for bad in [
            Recipe {
                clear_width_m: 1.0,
                ..default.clone()
            },
            Recipe {
                chisel_m: f64::NAN,
                ..default.clone()
            },
            Recipe {
                voussoirs: 8,
                ..default.clone()
            },
            Recipe {
                joint_m: 0.12,
                ..default.clone()
            },
            Recipe {
                profile: "unlabelled_mesh".into(),
                ..default.clone()
            },
        ] {
            assert!(bad.validate().is_err());
        }
    }

    #[test]
    fn atlas_reports_direct_uv_and_lod_is_separate_runtime_contract() {
        assert!(LEVELS
            .windows(2)
            .all(|pair| pair[0].2 > pair[1].2 && pair[0].3 > pair[1].3));
        assert_eq!(
            LEVELS.iter().filter_map(|x| x.4).collect::<Vec<_>>(),
            [8.0, 20.0]
        );
    }
}
