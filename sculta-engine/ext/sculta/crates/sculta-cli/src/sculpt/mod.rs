//! Native, editable blank-to-mesh sculpt documents and exact scoped retakes.
//! Topology is authored at build time; a retake changes only one named groove's samples.
mod geometry;
mod native;
mod review;
mod storage;

use geometry::{build_part, set_depth, MeshPart, PartSpec, Shape};
use native::{CameraSpec, RenderMode};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub(crate) const USAGE: &str = "sculpt build RECIPE.json NEW_DIR\n  sculta sculpt inspect DIR\n  sculta sculpt section DIR PART FEATURE\n  sculta sculpt pick DIR OX OY OZ DX DY DZ\n  sculta sculpt plan-retake DIR INTENT.json REQUEST.json\n  sculta sculpt revise DIR REQUEST.json NEW_DIR\n  sculta sculpt undo DIR NEW_DIR\n  sculta sculpt compare BEFORE AFTER PART FEATURE\n  sculta sculpt verify DIR\n  sculta sculpt export DIR NEW.glb\n  sculta sculpt render DIR NEW_DIR [SIZE] [clay|depth|normals] [CAMERA.json]";
const FILES: &[&str] = &["project.json", "mesh.json", "sculpt.glb", "change.json"];
const SCHEMA: u32 = 1;
const MAX_PARTS: usize = 96;
const MAX_TRIANGLES: usize = 250_000;
const MAX_HISTORY: usize = 64;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Recipe {
    schema: u32,
    label: String,
    parts: Vec<PartSpec>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    part: String,
    feature: String,
    old_depth_mm: f64,
    new_depth_mm: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Project {
    schema: u32,
    revision: u64,
    recipe: Recipe,
    cameras: Vec<CameraSpec>,
    history: Vec<Edit>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Intent {
    schema: u32,
    expected_revision: u64,
    part: String,
    feature: String,
    depth_mm: f64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    schema: u32,
    expected_revision: u64,
    expected_checkpoint: String,
    part: String,
    feature: String,
    depth_mm: f64,
}

struct Package {
    doc: Project,
    parts: Vec<MeshPart>,
    glb: Vec<u8>,
    change: Value,
    checkpoint: String,
}

fn safe_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}

fn check_recipe(r: &Recipe) -> Result<(), String> {
    if r.schema != SCHEMA
        || r.label.is_empty()
        || r.label.len() > 256
        || r.label.chars().any(char::is_control)
    {
        return Err("invalid sculpt recipe schema or label".into());
    }
    if r.parts.is_empty() || r.parts.len() > MAX_PARTS {
        return Err(format!("sculpt requires 1..={MAX_PARTS} authored parts"));
    }
    let mut part_ids = BTreeSet::new();
    for part in &r.parts {
        if !safe_id(&part.id) || !part_ids.insert(&part.id) {
            return Err(format!("invalid or duplicate part ID '{}'", part.id));
        }
        if let Shape::Ribbon { grooves, .. } = &part.shape {
            let mut ids = BTreeSet::new();
            for f in grooves {
                if !safe_id(&f.id) || !ids.insert(&f.id) {
                    return Err(format!(
                        "invalid or duplicate feature ID '{}.{}'",
                        part.id, f.id
                    ));
                }
            }
        }
    }
    Ok(())
}

fn evaluate(r: &Recipe) -> Result<Vec<MeshPart>, String> {
    check_recipe(r)?;
    let mut out = Vec::with_capacity(r.parts.len());
    let mut count = 0usize;
    for s in &r.parts {
        let p = build_part(s).map_err(|e| format!("authoring part {}: {e}", s.id))?;
        count = count
            .checked_add(p.triangles.len())
            .ok_or("triangle count overflow")?;
        if count > MAX_TRIANGLES {
            return Err(format!("triangle cap {MAX_TRIANGLES} exceeded"));
        }
        review::shell(&p)?;
        for f in &p.features {
            review::measure(&p, &f.id)?;
        }
        out.push(p);
    }
    review::bounds(&out)?;
    Ok(out)
}

fn part<'a>(parts: &'a [MeshPart], id: &str) -> Result<&'a MeshPart, String> {
    parts
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(|| format!("unknown part '{id}'"))
}

fn load(path: &Path) -> Result<Package, String> {
    let (mut files, checkpoint) = storage::verified(path, FILES)?;
    let doc: Project = storage::decode(
        &files.remove("project.json").ok_or("missing project")?,
        "project.json",
    )?;
    let parts: Vec<MeshPart> = storage::decode(
        &files.remove("mesh.json").ok_or("missing mesh")?,
        "mesh.json",
    )?;
    let glb = files.remove("sculpt.glb").ok_or("missing GLB")?;
    let change = storage::decode(
        &files.remove("change.json").ok_or("missing change")?,
        "change.json",
    )?;
    if doc.schema != SCHEMA
        || doc.history.len() > MAX_HISTORY
        || doc.revision < doc.history.len() as u64
        || (doc.revision - doc.history.len() as u64) % 2 != 0
        || doc.cameras.len() != 8
        || !glb.starts_with(b"glTF")
    {
        return Err("invalid sculpt checkpoint version, history, cameras or GLB".into());
    }
    check_recipe(&doc.recipe)?;
    // Local sealing is not authorization for untrusted packages. Block unsafe geometry before use.
    if parts.len() != doc.recipe.parts.len()
        || parts
            .iter()
            .zip(&doc.recipe.parts)
            .any(|(a, b)| a.id != b.id)
        || parts.iter().map(|p| p.triangles.len()).sum::<usize>() > MAX_TRIANGLES
        || parts.iter().any(|p| {
            p.triangles
                .iter()
                .flatten()
                .any(|&i| i as usize >= p.vertices_mm.len())
        })
    {
        return Err("invalid checkpoint part identity or triangle indexing".into());
    }
    review::bounds(&parts)?;
    Ok(Package {
        doc,
        parts,
        glb,
        change,
        checkpoint,
    })
}

fn coordinates(parts: &[MeshPart]) -> Result<Value, String> {
    let (lo, hi) = review::bounds(parts)?;
    Ok(
        json!({"units":"mm","min_mm":lo,"max_mm":hi,"span_mm":[hi[0]-lo[0],hi[1]-lo[1],hi[2]-lo[2]]}),
    )
}

fn persist(doc: &Project, parts: &[MeshPart], change: &Value, out: &Path) -> Result<Value, String> {
    let glb = native::glb(parts)?;
    if glb.len() as u64 > storage::LARGE || !glb.starts_with(b"glTF") {
        return Err("invalid native GLB".into());
    }
    let mesh = storage::json(parts)?;
    if mesh.len() as u64 > storage::LARGE {
        return Err("sculpt exceeds editable package budget".into());
    }
    storage::publish(
        out,
        BTreeMap::from([
            ("project.json".into(), storage::json(doc)?),
            ("mesh.json".into(), mesh),
            ("sculpt.glb".into(), glb),
            ("change.json".into(), storage::json(change)?),
        ]),
    )?;
    Ok(
        json!({"ok":true,"schema":SCHEMA,"dir":out,"label":doc.recipe.label,
        "revision":doc.revision,"part_count":parts.len(),"bounds":coordinates(parts)?,
        "triangle_count":parts.iter().map(|p|p.triangles.len()).sum::<usize>(),"change":change}),
    )
}

fn build(recipe: &Path, out: &Path) -> Result<Value, String> {
    let r: Recipe = storage::decode(&storage::read(recipe, storage::SMALL)?, "recipe")?;
    let parts = evaluate(&r)?;
    let cameras = native::default_views(&parts)?;
    if cameras.len() != 8 {
        return Err("expected eight registered cameras".into());
    }
    let doc = Project {
        schema: SCHEMA,
        revision: 0,
        recipe: r,
        cameras,
        history: Vec::new(),
    };
    persist(
        &doc,
        &parts,
        &json!({"operation":"build","input":"authored recipe from empty document"}),
        out,
    )
}

fn change_profile(
    doc: &mut Project,
    parts: &mut [MeshPart],
    part_id: &str,
    feature: &str,
    depth: f64,
) -> Result<f64, String> {
    let spec = doc
        .recipe
        .parts
        .iter_mut()
        .find(|p| p.id == part_id)
        .ok_or_else(|| format!("unknown part '{part_id}'"))?;
    let Shape::Ribbon { grooves, .. } = &mut spec.shape else {
        return Err(format!(
            "part '{part_id}' does not have an editable ribbon profile"
        ));
    };
    let g = grooves
        .iter_mut()
        .find(|g| g.id == feature)
        .ok_or_else(|| format!("unknown feature '{part_id}.{feature}'"))?;
    let mesh = parts
        .iter_mut()
        .find(|p| p.id == part_id)
        .ok_or("missing evaluated part")?;
    let old = review::get_feature(mesh, feature)?.depth_mm;
    if old.to_bits() != g.depth_mm.to_bits() {
        return Err("editable profile and evaluated feature disagree".into());
    }
    if old.to_bits() == depth.to_bits() {
        return Err("retake makes no change".into());
    }
    set_depth(mesh, feature, depth).map_err(|e| format!("retaking {part_id}.{feature}: {e}"))?;
    // All validation happens before this in-memory candidate can be published.
    review::shell(mesh)?;
    review::measure(mesh, feature)?;
    g.depth_mm = depth;
    Ok(old)
}

fn plan_retake(path: &Path, input: &Path, request: &Path) -> Result<Value, String> {
    storage::separate_output(path, request)?;
    let intent: Intent = storage::decode(&storage::read(input, 64 * 1024)?, "retake intent")?;
    let pkg = load(path)?;
    if intent.schema != SCHEMA {
        return Err("unsupported retake intent schema".into());
    }
    if intent.expected_revision != pkg.doc.revision {
        return Err(format!(
            "stale retake: expected revision {}, current revision is {}",
            intent.expected_revision, pkg.doc.revision
        ));
    }
    let f = review::get_feature(part(&pkg.parts, &intent.part)?, &intent.feature)?;
    if !intent.depth_mm.is_finite() || intent.depth_mm < 0.0 || intent.depth_mm > f.max_depth_mm {
        return Err(format!("requested depth outside 0..={} mm", f.max_depth_mm));
    }
    if f.depth_mm.to_bits() == intent.depth_mm.to_bits() {
        return Err("retake makes no change".into());
    }
    let planned = Request {
        schema: SCHEMA,
        expected_revision: pkg.doc.revision,
        expected_checkpoint: pkg.checkpoint,
        part: intent.part,
        feature: intent.feature,
        depth_mm: intent.depth_mm,
    };
    storage::fresh_file(request, &storage::json(&planned)?)?;
    Ok(serde_json::to_value(&planned).map_err(|e| e.to_string())?)
}

fn revise(path: &Path, request: &Path, out: &Path) -> Result<Value, String> {
    storage::separate_output(path, out)?;
    let req: Request = storage::decode(&storage::read(request, 64 * 1024)?, "retake request")?;
    let pkg = load(path)?;
    if req.schema != SCHEMA {
        return Err("unsupported retake request schema".into());
    }
    if req.expected_revision != pkg.doc.revision {
        return Err(format!(
            "stale retake: expected revision {}, current revision is {}",
            req.expected_revision, pkg.doc.revision
        ));
    }
    if req.expected_checkpoint != pkg.checkpoint {
        return Err("retake was planned against a different checkpoint at this revision".into());
    }
    if pkg.doc.history.len() >= MAX_HISTORY {
        return Err(
            "sculpt history budget reached; keep this checkpoint and build a new approved baseline"
                .into(),
        );
    }
    let mut doc = pkg.doc;
    let mut parts = pkg.parts.clone();
    let old = change_profile(&mut doc, &mut parts, &req.part, &req.feature, req.depth_mm)?;
    let proof = review::diff(&pkg.parts, &parts, &req.part, &req.feature)?;
    let changed = part(&parts, &req.part)?;
    let measurement = review::measure(changed, &req.feature)?;
    doc.revision = doc
        .revision
        .checked_add(1)
        .ok_or("revision counter overflow")?;
    doc.history.push(Edit {
        part: req.part,
        feature: req.feature,
        old_depth_mm: old,
        new_depth_mm: req.depth_mm,
    });
    persist(
        &doc,
        &parts,
        &json!({"operation":"retake","from_revision":req.expected_revision,
        "checkpoint_before":req.expected_checkpoint,"depth_before_mm":old,"depth_after_mm":req.depth_mm,"location_proof":proof,
        "section":measurement,"camera_rig_locked":true}),
        out,
    )
}

fn undo(path: &Path, out: &Path) -> Result<Value, String> {
    storage::separate_output(path, out)?;
    let pkg = load(path)?;
    let mut doc = pkg.doc;
    let step = doc.history.pop().ok_or("no retake to undo")?;
    let mut parts = pkg.parts.clone();
    let old = change_profile(
        &mut doc,
        &mut parts,
        &step.part,
        &step.feature,
        step.old_depth_mm,
    )?;
    if old.to_bits() != step.new_depth_mm.to_bits() {
        return Err("undo history does not match current depth".into());
    }
    let proof = review::diff(&pkg.parts, &parts, &step.part, &step.feature)?;
    let prev = doc.revision;
    doc.revision = prev.checked_add(1).ok_or("revision counter overflow")?;
    persist(
        &doc,
        &parts,
        &json!({"operation":"undo","from_revision":prev,"location_proof":proof,"camera_rig_locked":true}),
        out,
    )
}

fn inspect(pkg: &Package) -> Result<Value, String> {
    let mut report = Vec::new();
    for p in &pkg.parts {
        report.push(json!({"geometry":review::shell(p)?,
            "features":p.features.iter().map(|f|review::measure(p,&f.id)).collect::<Result<Vec<_>,_>>()?}));
    }
    Ok(
        json!({"schema":SCHEMA,"label":pkg.doc.recipe.label,"revision":pkg.doc.revision,"checkpoint":pkg.checkpoint,
        "bounds":coordinates(&pkg.parts)?,"parts":report,"cameras":pkg.doc.cameras,
        "retakes_available_to_undo":pkg.doc.history.len(),"change":pkg.change}),
    )
}

fn verify(pkg: &Package) -> Result<Value, String> {
    let rebuilt = evaluate(&pkg.doc.recipe)?;
    if storage::json(&rebuilt)? != storage::json(&pkg.parts)? {
        return Err("saved geometry does not reproduce from the editable recipe".into());
    }
    if native::glb(&rebuilt)? != pkg.glb {
        return Err("reconstructed native GLB is not byte-identical".into());
    }
    let mut recipe = pkg.doc.recipe.clone();
    for step in pkg.doc.history.iter().rev() {
        let previous = recipe
            .parts
            .iter_mut()
            .find(|p| p.id == step.part)
            .ok_or("undo history refers to unknown part")?;
        let Shape::Ribbon { grooves, .. } = &mut previous.shape else {
            return Err("undo history refers to a non-ribbon".into());
        };
        let g = grooves
            .iter_mut()
            .find(|g| g.id == step.feature)
            .ok_or("undo history refers to unknown feature")?;
        if g.depth_mm.to_bits() != step.new_depth_mm.to_bits()
            || !step.old_depth_mm.is_finite()
            || step.old_depth_mm < 0.0
            || step.old_depth_mm.to_bits() == step.new_depth_mm.to_bits()
        {
            return Err("undo history depth chain is inconsistent".into());
        }
        g.depth_mm = step.old_depth_mm;
    }
    let base = if pkg.doc.history.is_empty() {
        rebuilt
    } else {
        evaluate(&recipe)?
    };
    if native::default_views(&base)? != pkg.doc.cameras {
        return Err("registered camera rig did not reproduce from the initial sculpture".into());
    }
    let mut replay = base;
    let mut replay_doc = Project {
        schema: SCHEMA,
        revision: 0,
        recipe,
        cameras: pkg.doc.cameras.clone(),
        history: Vec::new(),
    };
    for step in &pkg.doc.history {
        let old = change_profile(
            &mut replay_doc,
            &mut replay,
            &step.part,
            &step.feature,
            step.new_depth_mm,
        )?;
        if old.to_bits() != step.old_depth_mm.to_bits() {
            return Err("edit history did not replay the previous depth".into());
        }
    }
    if storage::json(&replay)? != storage::json(&pkg.parts)? {
        return Err("retake history did not replay exact native geometry".into());
    }
    Ok(
        json!({"ok":true,"verification":"editable recipe, exact native GLB, retake history, registered camera rig","inspection":inspect(pkg)?}),
    )
}

fn render(
    pkg: &Package,
    out: &Path,
    size: usize,
    mode: RenderMode,
    single: Option<&Path>,
) -> Result<Value, String> {
    if !(128..=1536).contains(&size) {
        return Err("sculpt render size must be 128..=1536".into());
    }
    let cams = if let Some(path) = single {
        vec![storage::decode(&storage::read(path, 64 * 1024)?, "camera")?]
    } else {
        pkg.doc.cameras.clone()
    };
    let mode_name = match mode {
        RenderMode::Clay => "clay",
        RenderMode::Depth => "normalized_depth",
        RenderMode::Normals => "geometry_normals",
    };
    let mut seen = BTreeSet::new();
    for cam in &cams {
        if !safe_id(&cam.id) || !seen.insert(&cam.id) {
            return Err("invalid or duplicate camera ID".into());
        }
    }
    let mut files = BTreeMap::new();
    let frames = if cams.len() == 1 {
        vec![native::render(&pkg.parts, &cams[0], size, mode)?]
    } else {
        native::render_many(&pkg.parts, &cams, size, mode)?
    };
    if frames.len() != cams.len() {
        return Err("native gallery returned an invalid frame count".into());
    }
    for (cam, png) in cams.iter().zip(frames) {
        if !png.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err("native sculpt renderer did not produce PNG".into());
        }
        files.insert(format!("{}.png", cam.id), png);
    }
    let report = json!({"schema":SCHEMA,"revision":pkg.doc.revision,"mode":mode_name,"size":size,"cameras":cams});
    files.insert("views.json".into(), storage::json(&report)?);
    storage::publish(out, files)?;
    Ok(report)
}

fn vector(xs: &[String]) -> Result<[f64; 3], String> {
    let read = |i: usize| {
        xs[i]
            .parse::<f64>()
            .map_err(|_| format!("invalid ray value '{}'", xs[i]))
    };
    Ok([read(0)?, read(1)?, read(2)?])
}

pub(crate) fn run(args: &[String]) -> Result<Value, String> {
    let paths = Path::new;
    match args.first().map(String::as_str) {
        Some("build") if args.len() == 3 => build(paths(&args[1]), paths(&args[2])),
        Some("inspect") if args.len() == 2 => inspect(&load(paths(&args[1]))?),
        Some("verify") if args.len() == 2 => verify(&load(paths(&args[1]))?),
        Some("section") if args.len() == 4 => {
            let p = load(paths(&args[1]))?;
            review::measure(part(&p.parts, &args[2])?, &args[3])
        }
        Some("pick") if args.len() == 8 => {
            let p = load(paths(&args[1]))?;
            review::pick(&p.parts, vector(&args[2..5])?, vector(&args[5..8])?)
        }
        Some("plan-retake") if args.len() == 4 => {
            plan_retake(paths(&args[1]), paths(&args[2]), paths(&args[3]))
        }
        Some("revise") if args.len() == 4 => {
            revise(paths(&args[1]), paths(&args[2]), paths(&args[3]))
        }
        Some("undo") if args.len() == 3 => undo(paths(&args[1]), paths(&args[2])),
        Some("compare") if args.len() == 5 => {
            let a = load(paths(&args[1]))?;
            let b = load(paths(&args[2]))?;
            if a.doc.cameras != b.doc.cameras {
                return Err("the registered camera rig changed".into());
            }
            review::diff(&a.parts, &b.parts, &args[3], &args[4])
        }
        Some("export") if args.len() == 3 => {
            let p = load(paths(&args[1]))?;
            let out = paths(&args[2]);
            storage::separate_output(paths(&args[1]), out)?;
            if out.extension().and_then(|s| s.to_str()) != Some("glb") {
                return Err("native output extension must be .glb".into());
            }
            storage::fresh_file(out, &p.glb)?;
            Ok(json!({"ok":true,"path":out,"bytes":p.glb.len()}))
        }
        Some("render") if (3..=6).contains(&args.len()) => {
            storage::separate_output(paths(&args[1]), paths(&args[2]))?;
            let size = args
                .get(3)
                .map_or(Ok(768), |n| n.parse::<usize>())
                .map_err(|_| "sculpt render expects a numeric size")?;
            let mode = match args.get(4).map(String::as_str).unwrap_or("clay") {
                "clay" => RenderMode::Clay,
                "depth" => RenderMode::Depth,
                "normals" => RenderMode::Normals,
                _ => return Err("unsupported clay/depth/normals mode".into()),
            };
            render(
                &load(paths(&args[1]))?,
                paths(&args[2]),
                size,
                mode,
                args.get(5).map(paths),
            )
        }
        _ => Err(format!("invalid sculpt command\n  sculta {USAGE}")),
    }
}
