//! Agent authoring entry point for editable PBR recipe checkpoints and scoped retakes.
mod native;
#[path = "../sculpt/storage.rs"]
mod storage;

use native::{Control, PngMaps, Preview, View};
use sculta_core::lit_render::{RenderEngine, RenderView};
use sculta_core::PolyMesh;
use sculta_tex::png::{decode_png, Rgba8};
use sculta_tex::surface::{SurfaceBake, SurfaceEdit, SurfaceLayer, SurfaceRecipe, SurfaceSupport};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

pub(crate) const USAGE: &str = "texture example cloth|ink NEW-SPEC.json\n  sculta texture build SPEC.json NEW-DIR\n  sculta texture inspect DIR\n  sculta texture plan-retake DIR EDIT.json NEW-PLAN.json\n  sculta texture revise DIR PLAN.json NEW-DIR\n  sculta texture undo DIR CHECKPOINT NEW-DIR\n  sculta texture verify DIR\n  sculta texture render DIR hero|macro|counter|oblique|far raster|pt beauty|normals|albedo|authored-ao NEW.png [SIZE] [SAMPLES] [full|gray|flat]";
const SCHEMA: u32 = 1;
const MAX_HISTORY: usize = 16;
const NATIVE: [&str; 5] = [
    "mesh.json",
    "base-srgb.png",
    "normal-linear.png",
    "orm-linear.png",
    "surface.glb",
];
const FILES: &[&str] = &[
    "project.json",
    "result.json",
    NATIVE[0],
    NATIVE[1],
    NATIVE[2],
    NATIVE[3],
    NATIVE[4],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Shape {
    WovenSleeve,
    GlazedTile,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Spec {
    schema: u32,
    label: String,
    brief: String,
    shape: Shape,
    surface: SurfaceRecipe,
}

impl Spec {
    fn validate(&self) -> Result<(), String> {
        let plain = |s: &str, limit| {
            !s.trim().is_empty() && s.len() <= limit && !s.chars().any(char::is_control)
        };
        if self.schema != SCHEMA || !plain(&self.label, 96) || !plain(&self.brief, 768) {
            return Err("invalid v1 surface spec version, label or art brief".into());
        }
        // These two fixture adapters intentionally bound precision and viewing scale.
        if !(16.0..=384.0).contains(&self.surface.width_mm)
            || !(12.0..=192.0).contains(&self.surface.height_mm)
        {
            return Err("native fixture requires a 16..384 × 12..192 mm surface".into());
        }
        self.validate_surface(&self.surface)
    }

    fn validate_surface(&self, surface: &SurfaceRecipe) -> Result<(), String> {
        surface.validate().map_err(|e| e.to_string())?;
        let matched_topology = matches!(
            (self.shape, surface.layers.first()),
            (Shape::WovenSleeve, Some(SurfaceLayer::Weave { .. }))
                | (Shape::GlazedTile, Some(SurfaceLayer::GlazeGround { .. }))
        );
        if !matched_topology {
            return Err("v1 shape must match its material topology: weave → sleeve, glaze ground → flat tile".into());
        }
        if self.shape != Shape::GlazedTile {
            return Ok(());
        }
        // The low-level field has periodic X, including its true closure.
        // A flat tile has no such physical attachment; do not permit a named
        // local overlay to affect the unrelated, opposite end of its geometry.
        let [dx, _] = surface.texel_pitch_mm().map_err(|e| e.to_string())?;
        for layer in &surface.layers {
            let (x, radius) = match layer {
                SurfaceLayer::InkDeposit {
                    center_x_mm,
                    width_mm,
                    feather_mm,
                    ..
                } => (*center_x_mm, 0.5 * width_mm + feather_mm),
                SurfaceLayer::GlazeRun {
                    center_x_mm,
                    width_mm,
                    sway_mm,
                    ..
                } => (*center_x_mm, 0.5 * width_mm + sway_mm.abs()),
                _ => continue,
            };
            let support = radius + 2.0 * dx; // material derivative/filter guard
            if x - support <= 0.0 || x + support >= surface.width_mm {
                return Err(format!("flat-tile overlay {:?} and its filter guard must stay inside the physical x edges",layer.id()));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LocalBytes {
    len: usize,
    checksum: String,
}

fn local_stamp(bytes: &[u8]) -> LocalBytes {
    LocalBytes {
        len: bytes.len(),
        checksum: format!("{:016x}", crate::fnv1a64(bytes)),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct History {
    from_checkpoint: String,
    old_surface: SurfaceRecipe,
    old_native: [LocalBytes; 5],
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Project {
    schema: u32,
    revision: u64,
    spec: Spec,
    history: Vec<History>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Intent {
    schema: u32,
    expected_revision: u64,
    edit: SurfaceEdit,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    schema: u32,
    expected_revision: u64,
    expected_checkpoint: String,
    edit: SurfaceEdit,
    declared_support: Value,
}

struct Package {
    doc: Project,
    mesh: PolyMesh,
    mesh_json: Vec<u8>,
    png: PngMaps,
    glb: Vec<u8>,
    report: Value,
    checkpoint: String,
}

fn take(files: &mut BTreeMap<String, Vec<u8>>, key: &str) -> Result<Vec<u8>, String> {
    files
        .remove(key)
        .ok_or_else(|| format!("missing {key} from sealed texture version"))
}
fn snapshot_id(s: &str) -> Option<String> {
    s.strip_prefix("sculpt-")
        .map(|raw| format!("texture-{raw}"))
}
fn load(dir: &Path) -> Result<Package, String> {
    let (mut fields, seq) =
        storage::verified(dir, FILES).map_err(|e| format!("texture checkpoint: {e}"))?;
    let checkpoint = snapshot_id(&seq).ok_or("invalid local checkpoint token")?;
    let doc: Project = storage::decode(&take(&mut fields, "project.json")?, "texture project")?;
    if doc.schema != SCHEMA
        || doc.history.len() > MAX_HISTORY
        || doc.revision < doc.history.len() as u64
        || (doc.revision - doc.history.len() as u64) % 2 != 0
    {
        return Err("invalid texture project schema, revision or history".into());
    }
    doc.spec.validate()?;
    for h in &doc.history {
        if !h.from_checkpoint.starts_with("texture-")
            || h.old_surface.width_mm.to_bits() != doc.spec.surface.width_mm.to_bits()
            || h.old_surface.height_mm.to_bits() != doc.spec.surface.height_mm.to_bits()
            || [h.old_surface.atlas_width, h.old_surface.atlas_height]
                != [doc.spec.surface.atlas_width, doc.spec.surface.atlas_height]
        {
            return Err("unexpected geometry/atlas unlock in texture history".into());
        }
        doc.spec.validate_surface(&h.old_surface)?;
    }
    let mesh_json = take(&mut fields, NATIVE[0])?;
    let mesh = native::geometry(doc.spec.shape, &doc.spec.surface)?;
    if storage::json(&mesh)? != mesh_json {
        return Err(
            "frozen mesh/UV/tangent records do not match their bound native fixture".into(),
        );
    }
    let png = [
        take(&mut fields, NATIVE[1])?,
        take(&mut fields, NATIVE[2])?,
        take(&mut fields, NATIVE[3])?,
    ];
    let glb = take(&mut fields, NATIVE[4])?;
    if !glb.starts_with(b"glTF") {
        return Err("texture checkpoint has no valid GLB header".into());
    }
    let report = storage::decode(&take(&mut fields, "result.json")?, "texture evidence")?;
    Ok(Package {
        doc,
        mesh,
        mesh_json,
        png,
        glb,
        report,
        checkpoint,
    })
}

fn signatures(mesh: &[u8], pbr: &PngMaps, glb: &[u8]) -> [LocalBytes; 5] {
    [
        local_stamp(mesh),
        local_stamp(&pbr[0]),
        local_stamp(&pbr[1]),
        local_stamp(&pbr[2]),
        local_stamp(glb),
    ]
}
fn publish(
    dir: &Path,
    doc: &Project,
    mesh: PolyMesh,
    mesh_json: Vec<u8>,
    png: PngMaps,
    report: Value,
    undo_target: Option<&[LocalBytes; 5]>,
) -> Result<Value, String> {
    let glb = native::export(mesh, doc.spec.shape, &png)?;
    if let Some(want) = undo_target {
        if signatures(&mesh_json, &png, &glb) != *want {
            return Err("undo did not reproduce sealed previous native artifacts".into());
        }
    }
    let [base, normal, orm] = png;
    storage::publish(
        dir,
        BTreeMap::from([
            ("project.json".into(), storage::json(doc)?),
            ("result.json".into(), storage::json(&report)?),
            (NATIVE[0].into(), mesh_json),
            (NATIVE[1].into(), base),
            (NATIVE[2].into(), normal),
            (NATIVE[3].into(), orm),
            (NATIVE[4].into(), glb),
        ]),
    )?;
    let marker = storage::read(&dir.join("checkpoint.json"), storage::SMALL)?;
    Ok(
        json!({"ok":true,"revision":doc.revision,"checkpoint":format!("texture-{:016x}",crate::fnv1a64(&marker)),
        "path":dir,"label":doc.spec.label,"report":report}),
    )
}

fn example(family: &str, out: &Path) -> Result<Value, String> {
    let (label,brief,shape,surface) = match family {
        "cloth" => ("Field Loom No. 7","Original woven sleeve with indigo resist bands. A named seam-aligned repair floats over eight picks. Keep dye and neighbors when binding two middle picks.",Shape::WovenSleeve,SurfaceRecipe::cloth_example()),
        "ink" => ("Kiln Index No. 4","Hand-finished ceramic register tile: shallow glaze grain, distinct printed registration ink and optically raised glaze. Narrow only the named rim stamp.",Shape::GlazedTile,SurfaceRecipe::ink_glaze_example()),
        _ => return Err("example family must be cloth or ink".into())
    };
    let spec = Spec {
        schema: SCHEMA,
        label: label.into(),
        brief: brief.into(),
        shape,
        surface,
    };
    spec.validate()?;
    storage::fresh_file(out, &storage::json(&spec)?)?;
    Ok(json!({"ok":true,"label":spec.label,"created":out}))
}

fn build(spec: &Path, out: &Path) -> Result<Value, String> {
    let spec: Spec = storage::decode(&storage::read(spec, storage::SMALL)?, "surface spec")?;
    spec.validate()?;
    let mesh = native::geometry(spec.shape, &spec.surface)?;
    let mesh_json = storage::json(&mesh)?;
    let baked = spec.surface.bake().map_err(|e| e.to_string())?;
    let png = native::png_maps(&baked)?;
    let report = json!({"operation":"build","candidate":"sealed","atlas":[baked.width,baked.height],
        "units":"mm","file_material_channels":{"base-srgb.png":"base color, sRGB RGB; no lighting",
        "normal-linear.png":"positive Z tangent normal, linear RGB",
        "orm-linear.png":"authored occlusion R / perceptual roughness G / metalness B, linear"},
        "mesh":{"vertices":mesh.verts.len(),"faces":mesh.faces.len()}});
    publish(
        out,
        &Project {
            schema: SCHEMA,
            revision: 0,
            spec,
            history: vec![],
        },
        mesh,
        mesh_json,
        png,
        report,
        None,
    )
}

fn prepare(dir: &Path, input: &Path, output: &Path) -> Result<Value, String> {
    storage::separate_output(dir, output)?;
    let package = load(dir)?;
    let i: Intent = storage::decode(&storage::read(input, storage::SMALL)?, "texture intent")?;
    if i.schema != SCHEMA || i.expected_revision != package.doc.revision {
        return Err("texture intent revision is stale".into());
    }
    let (candidate, support) = package
        .doc
        .spec
        .surface
        .change(i.edit.clone())
        .map_err(|e| e.to_string())?;
    package.doc.spec.validate_surface(&candidate)?;
    let planned = Plan {
        schema: SCHEMA,
        expected_revision: i.expected_revision,
        expected_checkpoint: package.checkpoint,
        edit: i.edit,
        declared_support: serde_json::to_value(support).map_err(|e| e.to_string())?,
    };
    storage::fresh_file(output, &storage::json(&planned)?)?;
    serde_json::to_value(planned).map_err(|e| e.to_string())
}

fn decode_atlas(png: &PngMaps, w: u32, h: u32) -> Result<[Rgba8; 3], String> {
    let decode = |bytes: &[u8]| -> Result<Rgba8, String> {
        let out = decode_png(bytes, u64::from(w) * u64::from(h)).map_err(|e| e.to_string())?;
        if [out.width, out.height] != [w, h] {
            return Err("decoded material map dimensions changed".into());
        }
        Ok(out)
    };
    Ok([decode(&png[0])?, decode(&png[1])?, decode(&png[2])?])
}

#[derive(Default)]
struct Delta {
    per_map: [usize; 3],
    per_channel: [[usize; 4]; 3],
    allowed: usize,
    changed: usize,
    mask: Vec<bool>,
    mask_charts: [usize; 2],
    changed_charts: [usize; 2],
}
fn review(
    original: &PngMaps,
    new: &SurfaceBake,
    r: &SurfaceRecipe,
    scope: &SurfaceSupport,
    cloth: bool,
) -> Result<Value, String> {
    let [w, h] = [new.width, new.height];
    let old = decode_atlas(original, w, h)?;
    let after = [&new.base_rgba, &new.normal_rgba, &new.orm_rgba];
    let mut d = Delta {
        mask: Vec::with_capacity((w * h) as usize),
        ..Delta::default()
    };
    for y in 0..h {
        for x in 0..w {
            let permitted = scope.contains_texel_for(r, x, y);
            d.mask.push(permitted);
            d.allowed += usize::from(permitted);
            let chart = usize::from(x >= w / 2);
            d.mask_charts[chart] += usize::from(permitted);
            let at = ((y * w + x) * 4) as usize;
            let mut any = false;
            for map in 0..3 {
                if old[map].data[at..at + 4] != after[map][at..at + 4] {
                    if !permitted {
                        return Err(format!(
                            "retake changed protected texel {x},{y} in {}",
                            NATIVE[map + 1]
                        ));
                    }
                    any = true;
                    d.per_map[map] += 1;
                    for ch in 0..4 {
                        d.per_channel[map][ch] +=
                            usize::from(old[map].data[at + ch] != after[map][at + ch]);
                    }
                }
            }
            d.changed += usize::from(any);
            d.changed_charts[chart] += usize::from(any);
        }
    }
    // The benchmark separately proves roughness changed. A user may intentionally
    // author identical yarn finishes; that legitimate normal-only retake is allowed.
    if d.changed == 0
        || (cloth && (d.per_map[1] == 0 || d.per_map[0] != 0 || d.per_channel[2][0] != 0))
        || d.per_channel.iter().any(|row| row[3] != 0)
        || d.per_channel[2][2] != 0
    {
        return Err("retake produced no visible material data or violated normal, same-dye/AO, opacity, or dielectric locks".into());
    }
    Ok(
        json!({"protected_texels":(w*h)as usize-d.allowed,"protected_changed":0,"allowed_texels":d.allowed,
        "changed_texels_union":d.changed,"per_map_changed_texels":d.per_map,"per_map_changed_rgba_channels":d.per_channel,
        "allowed_left_right":d.mask_charts,"changed_left_right":d.changed_charts,
        "mip_ancestor_support_counts":mip_ancestor_counts(d.mask,w as usize,h as usize),
        "mip_scope":"conservative 2x2 input ancestry after level zero, not measured GPU footprint or byte parity"}),
    )
}

fn mip_ancestor_counts(mut mask: Vec<bool>, mut w: usize, mut h: usize) -> Vec<usize> {
    let mut out = vec![];
    while w > 1 || h > 1 {
        let nw = w.div_ceil(2);
        let nh = h.div_ceil(2);
        let mut parent = vec![false; nw * nh];
        for y in 0..h {
            for x in 0..w {
                if mask[y * w + x] {
                    parent[(y / 2) * nw + x / 2] = true;
                }
            }
        }
        out.push(parent.iter().filter(|&&v| v).count());
        mask = parent;
        w = nw;
        h = nh;
    }
    out
}

fn advance(dir: &Path, plan: &Path, out: &Path) -> Result<Value, String> {
    storage::separate_output(dir, out)?;
    let package = load(dir)?;
    let p: Plan = storage::decode(&storage::read(plan, storage::SMALL)?, "sealed retake plan")?;
    if p.schema != SCHEMA
        || p.expected_revision != package.doc.revision
        || p.expected_checkpoint != package.checkpoint
    {
        return Err(
            "retake plan is for a stale checkpoint; plan from the exact working version".into(),
        );
    }
    let mut doc = package.doc;
    if doc.history.len() == MAX_HISTORY {
        return Err(format!(
            "v1 edit budget is {MAX_HISTORY}; export a new baseline before another retake"
        ));
    }
    let cloth = matches!(&p.edit, SurfaceEdit::SetWarpFloat { .. });
    let (changed, support) = doc.spec.surface.change(p.edit).map_err(|e| e.to_string())?;
    doc.spec.validate_surface(&changed)?;
    if serde_json::to_value(&support).map_err(|e| e.to_string())? != p.declared_support {
        return Err("retake plan's declared support is not exact".into());
    }
    // No unbounded or topology edits are accepted even if the lower-level editor grows more operations.
    if [
        doc.spec.surface.width_mm.to_bits(),
        doc.spec.surface.height_mm.to_bits(),
    ] != [changed.width_mm.to_bits(), changed.height_mm.to_bits()]
        || [doc.spec.surface.atlas_width, doc.spec.surface.atlas_height]
            != [changed.atlas_width, changed.atlas_height]
        || package.mesh_json != storage::json(&native::geometry(doc.spec.shape, &changed)?)?
    {
        return Err("candidate would change mesh, UV, tangent or atlas layout".into());
    }
    let next = changed.bake().map_err(|e| e.to_string())?;
    let deltas = review(&package.png, &next, &doc.spec.surface, &support, cloth)?;
    let pbr = native::png_maps(&next)?;
    doc.history.push(History {
        from_checkpoint: package.checkpoint.clone(),
        old_surface: doc.spec.surface,
        old_native: signatures(&package.mesh_json, &package.png, &package.glb),
    });
    doc.spec.surface = changed;
    doc.revision = doc.revision.checked_add(1).ok_or("revision overflow")?;
    publish(
        out,
        &doc,
        package.mesh,
        package.mesh_json,
        pbr,
        json!({"operation":"revise","source":package.checkpoint,
        "scope":support,"geometry_uv_tangent_bytes_unchanged":true,"restore":"prior authored recipe and native bytes",
        "execution":"full deterministic CPU rebake with masked acceptance; not a cached tile retake","decoded_diff":deltas}),
        None,
    )
}

fn undo(dir: &Path, expected: &str, out: &Path) -> Result<Value, String> {
    storage::separate_output(dir, out)?;
    let p = load(dir)?;
    if p.checkpoint != expected {
        return Err("undo requires the exact current checkpoint".into());
    }
    let mut doc = p.doc;
    let last = doc.history.pop().ok_or("no prior retake to undo")?;
    doc.spec.surface = last.old_surface;
    doc.revision = doc.revision.checked_add(1).ok_or("revision overflow")?;
    let bake = doc.spec.surface.bake().map_err(|e| e.to_string())?;
    let png = native::png_maps(&bake)?;
    publish(
        out,
        &doc,
        p.mesh,
        p.mesh_json,
        png,
        json!({"operation":"undo","previous_checkpoint":last.from_checkpoint,"local_native_stamps_match":true}),
        Some(&last.old_native),
    )
}

fn verify(dir: &Path) -> Result<Value, String> {
    let p = load(dir)?;
    let baked = p.doc.spec.surface.bake().map_err(|e| e.to_string())?;
    let png = native::png_maps(&baked)?;
    if png != p.png {
        return Err("locked material maps differ from exact recipe replay".into());
    }
    if native::export(p.mesh, p.doc.spec.shape, &p.png)? != p.glb {
        return Err("GLB differs from exact native replay".into());
    }
    Ok(
        json!({"ok":true,"revision":p.doc.revision,"checkpoint":p.checkpoint,
        "replayed_native_exact":[NATIVE[0],NATIVE[1],NATIVE[2],NATIVE[3],NATIVE[4]]}),
    )
}

fn inspect(dir: &Path) -> Result<Value, String> {
    let p = load(dir)?;
    let s = &p.doc.spec.surface;
    Ok(
        json!({"ok":true,"checkpoint":p.checkpoint,"revision":p.doc.revision,"label":p.doc.spec.label,
        "mesh":{"positions":p.mesh.verts.len(),"faces":p.mesh.faces.len(),"locked":true},
        "physical_mm":[s.width_mm,s.height_mm],"atlas":[s.atlas_width,s.atlas_height],
        "layers":s.layers,"report":p.report,"undo_steps":p.doc.history.len()}),
    )
}

fn preview(dir: &Path, args: &[String]) -> Result<Value, String> {
    let p = load(dir)?;
    let view = View::parse(&args[0])?;
    let engine = match args[1].as_str() {
        "raster" => RenderEngine::Raster,
        "pt" => RenderEngine::PathTrace,
        _ => return Err("engine must be raster or pt".into()),
    };
    let pass = match args[2].as_str() {
        "beauty" => RenderView::Beauty,
        "normals" => RenderView::Normals,
        "albedo" => RenderView::Albedo,
        "authored-ao" => RenderView::AuthoredOcclusion,
        _ => return Err("invalid surface render pass".into()),
    };
    let out = Path::new(&args[3]);
    storage::separate_output(dir, out)?;
    let limited = |i: usize, default: u32, lo, hi| -> Result<u32, String> {
        let v = args
            .get(i)
            .map(|s| s.parse::<u32>())
            .transpose()
            .map_err(|_| "invalid preview numeric option")?
            .unwrap_or(default);
        if (lo..=hi).contains(&v) {
            Ok(v)
        } else {
            Err(format!("preview option must be {lo}..={hi}"))
        }
    };
    let size = limited(4, 512, 32, 1536)? as usize;
    let samples = limited(5, 12, 1, 128)?;
    let control = args
        .get(6)
        .map(|s| Control::parse(s))
        .transpose()?
        .unwrap_or(Control::Full);
    let bytes = native::render(
        p.mesh,
        p.doc.spec.shape,
        &p.png,
        &p.doc.spec.surface,
        Preview {
            view,
            engine,
            pass,
            size,
            samples,
            control,
        },
    )?;
    storage::fresh_file(out, &bytes)?;
    Ok(
        json!({"ok":true,"engine":args[1],"view":args[0],"pass":args[2],"output":out,
        "size":[size,size],"checkpoint":p.checkpoint,"samples":samples,"control":format!("{control:?}")}),
    )
}

pub(crate) fn run(input: &[String]) -> Result<Value, String> {
    let a = input.iter().map(|s| s.as_str()).collect::<Vec<_>>();
    let path = Path::new;
    match a.as_slice() {
        ["example", family, out] => example(family, path(out)),
        ["build", spec, out] => build(path(spec), path(out)),
        ["inspect", dir] => inspect(path(dir)),
        ["plan-retake", dir, edit, plan] => prepare(path(dir), path(edit), path(plan)),
        ["revise", dir, plan, out] => advance(path(dir), path(plan), path(out)),
        ["undo", dir, id, out] => undo(path(dir), id, path(out)),
        ["verify", dir] => verify(path(dir)),
        ["render", dir, ..] if (6..=9).contains(&a.len()) => preview(path(dir), &input[2..]),
        _ => Err(format!("usage: sculta {USAGE}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn equal_yarn_finishes_allow_an_exact_normal_only_retake() {
        use sculta_tex::surface::{SurfaceLayer, WarpFloatPattern};
        let mut r = SurfaceRecipe::cloth_example();
        if let SurfaceLayer::Weave {
            roughness,
            weft_roughness,
            ..
        } = &mut r.layers[0]
        {
            *weft_roughness = *roughness;
        } else {
            panic!("example must start with an authored weave");
        }
        let a = native::png_maps(&r.bake().expect("weave")).expect("maps");
        let (b, support) = r
            .change(SurfaceEdit::SetWarpFloat {
                layer_id: "repair-r3".into(),
                pattern: WarpFloatPattern::SplitThreeTwoThree,
            })
            .expect("edit");
        let result =
            review(&a, &b.bake().expect("retake"), &r, &support, true).expect("normal-only retake");
        assert!(
            result["per_map_changed_texels"][1]
                .as_u64()
                .expect("normal count")
                > 0
        );
        assert_eq!(result["per_map_changed_texels"][2], 0);
    }

    #[test]
    fn independent_tile_ends_block_wrapping_overlays() {
        let mut r = SurfaceRecipe::ink_glaze_example();
        if let SurfaceLayer::InkDeposit { center_x_mm, .. } = &mut r.layers[1] {
            *center_x_mm = 1.0;
        } else {
            panic!("fixture must have an ink layer");
        }
        r.validate()
            .expect("periodic low-level field is structurally meaningful");
        let spec = Spec {
            schema: SCHEMA,
            label: "test".into(),
            brief: "local edge".into(),
            shape: Shape::GlazedTile,
            surface: r,
        };
        assert!(spec
            .validate()
            .expect_err("not allowed on a disconnected tile")
            .contains("physical x edges"));
    }

    #[test]
    fn ancestors_cover_both_sides_and_single_axis() {
        let mut v = vec![false; 8 * 4];
        v[3] = true;
        v[4] = true;
        assert_eq!(mip_ancestor_counts(v, 8, 4), [2, 2, 1]);
        assert_eq!(
            mip_ancestor_counts(vec![false, true, false, false], 1, 4),
            [1, 1]
        );
    }
}
