//! Agent-operated shot/take workflow; see examples/animation-studio/README.md.
mod motion;
mod overlay_take;
#[cfg(feature="world-physics")]
mod physics;
mod prepared_voice;
mod production;
mod production_acting;
mod production_author;
mod production_design;
mod production_motion;
mod production_project;
mod production_rig;
mod production_set;
mod production_render;
mod production_sound;
mod production_tracks;
mod production_ui;
mod production_vfx;
mod production_vfx_host;
mod production_vfx_publish;
mod project;
mod render;
mod scene;
mod sound;
mod store;

use project::Project;
use serde_json::{json, Value};
use std::path::Path;

pub const USAGE: &str = concat!(
    "animation schema\n",
    "  sculta animation bake-overlay-take SCENE.sculta --fps N --out TAKE.glb\n",
    "  sculta animation init --builder ID --out PROJECT.json\n",
    "  sculta animation inspect PROJECT.json\n",
    "  sculta animation retake PROJECT.json --expect REV --delay-release N --out DRAFT.json\n",
    "  sculta animation compare BASE.json DRAFT.json --delay-release N\n",
    "  sculta animation scene PROJECT.json --frame N --out FRAME.sculta\n",
    "  sculta animation render PROJECT.json --out DIRECTORY [--width W] [--height H] [--jobs N] [--through N]\n",
    "  sculta animation audit BASE.json DRAFT.json --delay-release N --base-media DIRECTORY --draft-media DIRECTORY\n",
    "  sculta animation set [help|inspect|revise|scene|render|sequence|audio]\n",
    "  sculta animation rig [help|inspect|sample|retarget|render]\n",
    "  sculta animation vfx [schema|inspect|sample|render|sequence|retake]\n",
    "  sculta animation physics schema   (optional world-physics feature)\n",
    "  sculta animation production [schema|init|inspect|retake|apply|author|prepare-voice|prepare-sound|scene|audio|render|audit]"
);

fn pos<'a>(xs: &'a [String], idx: usize, label: &str) -> Result<&'a str, String> {
    xs.get(idx)
        .map(String::as_str)
        .filter(|s| !s.starts_with("--"))
        .ok_or_else(|| format!("E_USAGE: missing {label}"))
}

fn read_flags<'a>(
    args: &'a [String],
    allowed: &[&str],
) -> Result<std::collections::BTreeMap<&'a str, &'a str>, String> {
    let mut map = std::collections::BTreeMap::new();
    for tokens in args.chunks(2) {
        let key = tokens[0].as_str();
        if !allowed.contains(&key) {
            return Err(format!("E_USAGE: unrecognized flag {key}"));
        }
        let value = tokens
            .get(1)
            .map(String::as_str)
            .filter(|x| !x.starts_with("--"))
            .ok_or_else(|| format!("E_USAGE: {key} needs a value"))?;
        if map.insert(key, value).is_some() {
            return Err(format!("E_USAGE: repeated flag {key}"));
        }
    }
    Ok(map)
}

type Flags<'a> = std::collections::BTreeMap<&'a str, &'a str>;
fn require<'a>(flags: &Flags<'a>, key: &str) -> Result<&'a str, String> {
    flags
        .get(key)
        .copied()
        .ok_or_else(|| format!("E_USAGE: missing {key}"))
}
fn count(text: &str, what: &str) -> Result<u32, String> {
    text.parse::<u32>()
        .map_err(|_| format!("E_USAGE: {what} must be an unsigned integer"))
}
fn get_count(flags: &Flags<'_>, key: &str, default: u32) -> Result<u32, String> {
    flags
        .get(key)
        .map_or(Ok(default), |value| count(value, key))
}
fn result_payload(p: &Project, path: &str) -> Value {
    json!({"id":p.id, "revision":p.revision, "output":path, "status":"draft_not_approved"})
}

pub fn run(args: &[String]) -> Result<Value, String> {
    let command = pos(args, 0, "animation operation; see 'sculta help animation'")?;
    if command == "bake-overlay-take" { return overlay_take::run(&args[1..]); }
    if command == "production" {
        return production::run(&args[1..]);
    }
    if command == "rig" {
        return production_rig::run(&args[1..]);
    }
    if command == "set" {
        return production_set::run(&args[1..]);
    }
    if command == "physics" {
        #[cfg(feature = "world-physics")]
        { return physics::run(&args[1..]); }
        #[cfg(not(feature = "world-physics"))]
        { return Err("E_PHYSICS_FEATURE: build sculta-cli with --features world-physics".into()); }
    }
    if command == "vfx" {
        return production_set::run_vfx(&args[1..]);
    }
    match command {
        "schema" if args.len() == 1 => Ok(json!({
            "schema": 1, "purpose":"editable native Sculta handoff take and locked retake",
            "stage":"keyroom_v1", "time":"zero-based integer frames; shots half-open",
            "operations":["init", "inspect", "retake", "compare", "scene", "render", "audit"],
            "revision_fields":["/revision","/beats/release","/audio/<release cue>/frame"],
            "independence":"No builder-side approval or automated promotion. Audit checks mechanics only; require separate decoded-media reviewer.",
            "notes":"This is a constrained production slice, not a general-purpose rig editor.",
            "example":Project::fixture("director")
        })),
        "init" => {
            let f = read_flags(&args[1..], &["--builder", "--out"])?;
            let p = Project::fixture(require(&f, "--builder")?);
            let out = require(&f, "--out")?;
            p.validate()?;
            store::publish(Path::new(out), &store::json_bytes(&p)?, true)?;
            Ok(result_payload(&p, out))
        }
        "inspect" if args.len() == 2 => {
            let p = store::read_project(Path::new(pos(args, 1, "project")?))?;
            Ok(json!({"status":"valid_not_approved", "project":p}))
        }
        "retake" => {
            let src = Path::new(pos(args, 1, "source project")?);
            let f = read_flags(&args[2..], &["--expect", "--delay-release", "--out"])?;
            let base = store::read_project(src)?;
            let wait = count(require(&f, "--delay-release")?, "--delay-release")?;
            let draft = base.retake(count(require(&f, "--expect")?, "--expect")?, wait)?;
            let diff = base.checked_retake_diff(&draft, wait)?;
            let mechanism = render::check_motion(&base, &draft)?;
            let out = require(&f, "--out")?;
            store::publish(Path::new(out), &store::json_bytes(&draft)?, true)?;
            Ok(
                json!({"take":result_payload(&draft,out),"field_changes":diff,
                "parent_revision":base.revision,"motion_gate":mechanism,"first_affected_frame":base.beats.release,
                "rejoin_frame":base.beats.rejoin,"approved_state_changed":false}),
            )
        }
        "compare" | "audit" => {
            let base = store::read_project(Path::new(pos(args, 1, "base project")?))?;
            let draft = store::read_project(Path::new(pos(args, 2, "draft project")?))?;
            let f = read_flags(
                &args[3..],
                if command == "audit" {
                    &["--delay-release", "--base-media", "--draft-media"]
                } else {
                    &["--delay-release"]
                },
            )?;
            let delay = count(require(&f, "--delay-release")?, "--delay-release")?;
            let diff = base.checked_retake_diff(&draft, delay)?;
            let checks = render::check_motion(&base, &draft)?;
            let media = if command == "audit" {
                render::compare_media(
                    &base,
                    &draft,
                    Path::new(require(&f, "--base-media")?),
                    Path::new(require(&f, "--draft-media")?),
                )?
            } else {
                Value::Null
            };
            Ok(
                json!({"status":"mechanically_checked_not_approved","diff":diff,
                "motion":checks,"media":media,"independent_playback_required":true}),
            )
        }
        "scene" => {
            let p = store::read_project(Path::new(pos(args, 1, "project")?))?;
            let f = read_flags(&args[2..], &["--frame", "--out"])?;
            let n = count(require(&f, "--frame")?, "--frame")?;
            let (code, proof) = render::scene_sample(&p, n)?;
            let out = require(&f, "--out")?;
            store::publish(Path::new(out), code.as_bytes(), true)?;
            Ok(json!({"status":"native_stage_sample","output":out,"frame":proof}))
        }
        "render" => {
            let p = store::read_project(Path::new(pos(args, 1, "project")?))?;
            let f = read_flags(
                &args[2..],
                &["--out", "--width", "--height", "--jobs", "--through"],
            )?;
            render::sequence(
                &p,
                Path::new(require(&f, "--out")?),
                render::Settings {
                    width: get_count(&f, "--width", 480)?,
                    height: get_count(&f, "--height", 270)?,
                    jobs: get_count(&f, "--jobs", 2)?,
                    through: get_count(&f, "--through", p.frame_count - 1)?,
                },
            )
        }
        _ => Err(format!(
            "E_USAGE: unknown or malformed animation operation '{command}'"
        )),
    }
}
