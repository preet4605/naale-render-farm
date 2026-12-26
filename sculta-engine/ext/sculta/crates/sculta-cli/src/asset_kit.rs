//! Narrow validated scene kit. The fork's existing interpreter and native exporters remain the only render/mesh backend.

mod collision;
mod persist;
mod profiles;
mod scene;
mod spec;
mod surface;

use sculta_core::Scene;
use sculta_lang::{eval_script_typed, Dialect};
use serde_json::{json, Value};
use spec::Spec;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

pub(crate) const USAGE: &str = "kit build RECIPE.json OUTPUT_DIR\n  sculta kit revise PREVIOUS_DIR RECIPE.json OUTPUT_DIR\n  sculta kit verify OUTPUT_DIR\n  sculta kit compare PREVIOUS_DIR REVISED_DIR";
const ACCEPTED_NEIGHBORS: &[&str] = &["plaza_floor", "approach", "neighbor_left", "neighbor_right"];
const MANIFEST_LIMIT: u64 = 64 * 1024;

type Files = BTreeMap<&'static str, Vec<u8>>;

fn json_bytes(value: &Value) -> Vec<u8> {
    let mut bytes = serde_json::to_vec_pretty(value).expect("validated JSON only");
    bytes.push(b'\n');
    bytes
}

// Used for human-readable local diagnostics only. Verification always compares exact bytes.
fn id(bytes: &[u8]) -> String {
    format!("{:016x}", crate::fnv1a64(bytes))
}

fn native_export(program: &str) -> Result<Vec<u8>, String> {
    let mut scene = Scene::new();
    scene.strict_manifold = true;
    scene.allow_fs_import = false;
    let read = eval_script_typed(&mut scene, Dialect::Pipe, program)
        .map_err(|e| format!("native kit evaluation: {e}"))?;
    if !read.ok {
        return Err(format!("native kit geometry didn't pass: {}", read.text));
    }
    scene.export_scene_glb_bytes(true).map_err(|e| format!("native kit GLB export: {e}"))
}

fn read_bounded(dir: &Path, filename: &str, limit: u64) -> Result<Vec<u8>, String> {
    let path = dir.join(filename);
    let meta = fs::symlink_metadata(&path).map_err(|e| format!("open {}: {e}", path.display()))?;
    if !meta.file_type().is_file() || meta.len() > limit {
        return Err(format!("expected a regular bounded kit file: {}", path.display()));
    }
    let mut out = Vec::new();
    File::open(&path)
        .and_then(|f| f.take(limit + 1).read_to_end(&mut out))
        .map_err(|e| format!("read {}: {e}", path.display()))?;
    if out.len() as u64 > limit {
        return Err(format!("kit file exceeded {limit} bytes: {}", path.display()));
    }
    Ok(out)
}

fn changes(before: Spec, after: Spec) -> Result<Value, String> {
    after.check_revision_from(before)?;
    let before_scene = scene::compile(before, &profiles::opening(&before.gate))?;
    let after_scene = scene::compile(after, &profiles::opening(&after.gate))?;
    for &part in ACCEPTED_NEIGHBORS {
        if before_scene.parts[part] != after_scene.parts[part] {
            return Err(format!("unexpected change to protected kit part {part}"));
        }
    }
    if before_scene.attachments["local_design"] != after_scene.attachments["local_design"] {
        return Err("authored crest profile/material/UV changed during a scoped opening revision".into());
    }
    if before_scene.attachments["socket"] != after_scene.attachments["socket"] {
        return Err("authored crest socket changed while revising the gate".into());
    }
    let edited: Vec<&str> = before_scene.parts.iter().filter_map(|(&part, code)| {
        (after_scene.parts[part] != *code).then_some(part)
    }).collect();
    Ok(json!({
        "previous_kit_id": id(&before.canonical()),
        "opening_width_before_m": before.gate.opening_width,
        "opening_width_after_m": after.gate.opening_width,
        "protected_parts_unchanged": ACCEPTED_NEIGHBORS,
        "modified_parts": edited,
        "crest_local_design_preserved": true,
        "crest_position_before_m": before_scene.attachments["position_m"],
        "crest_position_after_m": after_scene.attachments["position_m"]
    }))
}

fn compile(s: Spec, previous: Option<Spec>) -> Result<Files, String> {
    let arc = profiles::opening(&s.gate);
    let collider = collision::witness(&s.gate, &arc)?;
    let authored = scene::compile(s, &arc)?;
    let dsl = authored.program();
    let glb = native_export(&dsl)?;
    let canonical_recipe = s.canonical();
    let kit_id = id(&canonical_recipe);
    let mut files: Files = BTreeMap::from([
        ("recipe.json", canonical_recipe),
        ("scene.sculta", dsl.into_bytes()),
        ("scene.glb", glb),
        ("collision.json", json_bytes(&collider)),
    ]);
    let artifacts: BTreeMap<&str, Value> = files.iter().map(|(&k, v)|
        (k, json!({"bytes": v.len(), "fnv1a64_diagnostic": id(v)}))
    ).collect();
    let part_digests: BTreeMap<&str, String> =
        authored.parts.iter().map(|(&k, v)| (k, id(v.as_bytes()))).collect();
    let previous_recipe = previous.map(|p| serde_json::from_slice::<Value>(&p.canonical())
        .expect("previous validated recipe is JSON"));
    let revision = previous.map(|p| changes(p, s)).transpose()?;
    let manifest = json!({
        "schema_version": 1,
        "kind": "sculta.neutral_plaza_kit",
        "kit_id": kit_id,
        "unit": "m",
        "scene_basis": "z_up",
        "artifacts": artifacts,
        "part_source_digests_fnv1a64": part_digests,
        "attachment": authored.attachments,
        "predecessor_recipe": previous_recipe,
        "revision": revision
    });
    let manifest_bytes = json_bytes(&manifest);
    let checkpoint = json!({
        "schema_version": 1,
        "state": "complete",
        "kit_id": kit_id,
        "manifest_fnv1a64_diagnostic": id(&manifest_bytes)
    });
    files.insert("manifest.json", manifest_bytes);
    files.insert("checkpoint.json", json_bytes(&checkpoint));
    Ok(files)
}

fn reopen(dir: &Path) -> Result<(Spec, Value), String> {
    let resolved = persist::verify_dir(dir)?;
    let dir = resolved.as_path();
    let raw = read_bounded(dir, "recipe.json", spec::RECIPE_LIMIT as u64)?;
    let spec = Spec::parse(&raw)?;
    let manifest_raw = read_bounded(dir, "manifest.json", MANIFEST_LIMIT)?;
    let manifest: Value = serde_json::from_slice(&manifest_raw).map_err(|e| format!("invalid manifest: {e}"))?;
    let previous = match manifest.get("predecessor_recipe") {
        Some(Value::Null) => None,
        Some(p) => Some(Spec::parse(&serde_json::to_vec(p).map_err(|e| e.to_string())?)?),
        None => return Err("manifest is missing its predecessor field".into()),
    };
    let expected = compile(spec, previous)?;
    persist::verify_files(dir, &expected)?;
    Ok((spec, manifest))
}

pub(crate) fn run(args: &[String]) -> Result<Value, String> {
    let flag = args.first().map(String::as_str);
    match (flag, args) {
        (Some("build"), [_, path, dir]) => {
            let spec = Spec::read(Path::new(path))?;
            let files = compile(spec, None)?;
            let status = persist::publish(Path::new(dir), &files)?;
            Ok(json!({"ok": true, "status": status, "kit_id": id(&spec.canonical()), "directory": dir}))
        }
        (Some("revise"), [_, old, path, dir]) => {
            let (previous, _) = reopen(Path::new(old))?;
            let spec = Spec::read(Path::new(path))?;
            let check = changes(previous, spec)?;
            let files = compile(spec, Some(previous))?;
            let status = persist::publish(Path::new(dir), &files)?;
            Ok(json!({
                "ok": true, "status": status, "kit_id": id(&spec.canonical()),
                "directory": dir, "revision": check
            }))
        }
        (Some("verify"), [_, dir]) => {
            let (spec, manifest) = reopen(Path::new(dir))?;
            Ok(json!({
                "ok": true, "status": "verified", "kit_id": id(&spec.canonical()),
                "directory": dir, "revision": manifest["revision"]
            }))
        }
        (Some("compare"), [_, old, new]) => {
            let (previous, _) = reopen(Path::new(old))?;
            let (spec, manifest) = reopen(Path::new(new))?;
            let previous_recipe = serde_json::from_slice::<Value>(&previous.canonical())
                .expect("validated recipe is JSON");
            if manifest["predecessor_recipe"] != previous_recipe {
                return Err("revised kit was not built from the given predecessor recipe".into());
            }
            let check = changes(previous, spec)?;
            Ok(json!({"ok": true, "status": "verified_revision", "revision": check}))
        }
        _ => Err(format!("expected sculta {USAGE}")),
    }
}
