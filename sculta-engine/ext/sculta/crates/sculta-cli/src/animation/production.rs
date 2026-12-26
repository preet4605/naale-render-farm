//! Additive native production entry point. Drafts never promote their own visual approval.
use super::{
    count, get_count, pos, production_project as project,
    production_render as render, read_flags, require, store,
};
use project::{Production, MAX_PROJECT_BYTES};
use super::prepared_voice::{self, PreparedAlignment};
use super::production_author::{self, AuthorRequest};
use super::production_tracks;
use serde::Deserialize;
use serde_json::{json, Value};
use std::{fs, path::Path};

const HELP: &str = "sculta animation production";
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RetakeRequest {
    scope: String,
    expected_revision: u32,
    delay_frames: u32,
}

fn load(p: &str) -> Result<Production, String> {
    let b =
        store::get_file(Path::new(p), MAX_PROJECT_BYTES)?.ok_or_else(|| format!("E_NO_PROJECT {p}"))?;
    let project: Production =
        serde_json::from_slice(&b).map_err(|e| format!("E_PROJECT_JSON {e}"))?;
    project.validate()?;
    Ok(project)
}
fn write(p: &str, obj: &impl serde::Serialize) -> Result<bool, String> {
    store::publish(Path::new(p), &store::json_bytes(obj)?, true)
}
fn proof(a: &Production, b: &Production, d: u32) -> Result<Value, String> {
    let mut result = a.scoped_diff(b, d)?;
    let (mut pinned, mut affected) = (0, 0);
    for n in 0..a.frame_count {
        let now = |p: &Production| {
            render::pose(p,n)
        };
        if n < a.release_frame || n >= a.rejoin_frame() {
            if now(a) != now(b) {
                return Err(format!("E_POSE_LOCK {n}"));
            }
            pinned += 1;
        } else if now(a) != now(b) {
            affected += 1;
        }
    }
    if affected == 0 {
        return Err("E_RETAKE_INVISIBLE".into());
    }
    result["unchanged_pose_frames"] = json!(pinned);
    result["affected_pose_frames"] = json!(affected);
    Ok(result)
}
fn change(a: &Production, rev: u32, delay: u32, out: &str) -> Result<Value, String> {
    let b = a.retake(rev, delay)?;
    let result = proof(a, &b, delay)?;
    let is_new = write(out, &b)?;
    Ok(json!({"status":"retake_draft_not_approved","output":out,"new_file":is_new,"retake":result}))
}
pub fn run(args: &[String]) -> Result<Value, String> {
    match args.first().map(String::as_str).unwrap_or("schema") {
        "schema" if args.len() <= 1 => Ok(json!({
            "scope":"closing_key profile","timing":"24 fps; 360..840 zero-based frames, 516 in the fixture, with separate editorial and performance cuts; range ends excluded",
            "operators":[
                format!("{HELP} init --author ID --out PROJECT.json"),
                format!("{HELP} inspect PROJECT.json"),
                format!("{HELP} retake PROJECT.json --expect REV --delay-release FRAMES --out DRAFT.json"),
                format!("{HELP} apply PROJECT.json REQUEST.json --out DRAFT.json"),
                format!("{HELP} author PROJECT.json EDITS.json --out AUTHORING_DRAFT.json"),
                format!("{HELP} compare BASE.json DRAFT.json --delay-release FRAMES"),
                format!("{HELP} scene PROJECT.json --frame N --out FRAME.sculta"),
                format!("{HELP} audio PROJECT.json --out DIRECTORY"),
                format!("{HELP} prepare-voice SPEECH.wav ALIGNMENT.json --out BUNDLE.json"),
                format!("{HELP} prepare-sound EFFECT.wav --label LABEL --rights-confirmed yes --out BUNDLE.json"),
                format!("{HELP} render PROJECT.json --out DIRECTORY [--width W] [--height H] [--jobs N] [--through F] [--path-trace-samples N] [--reuse BASE_MEDIA_DIRECTORY]"),
                format!("{HELP} audit BASE.json DRAFT.json --delay-release FRAMES --base-media DIRECTORY --draft-media DIRECTORY")
            ],
            "retake_request":{"scope":"handoff.release","expected_revision":1,"delay_frames":8},
            "checked_camera_families":["locked","dolly","truck","follow","crane","orbit","dolly_zoom","rack_focus","pan","tilt","whip_pan","roll","keyframed"],
            "limitations":"Editable multi-shot staging for the scripted key-room performance; arbitrary generated acting or film approval not supplied.",
            "fixture":Production::fixture("director")
        })),
        "init" => {
            let f = read_flags(&args[1..], &["--author", "--out"])?;
            let p = Production::fixture(require(&f, "--author")?);
            let out = require(&f, "--out")?;
            p.validate()?;
            write(out, &p)?;
            Ok(
                json!({"status":"production_draft_not_approved","title":project::TITLE,"out":out,"revision":p.revision}),
            )
        }
        "inspect" if args.len() == 2 => {
            let p = load(pos(args, 1, "project")?)?;
            let cameras = p.shots.iter().map(|s| s.report()).collect::<Vec<_>>();
            Ok(
                json!({"status":"valid_not_approved","title":project::TITLE,"project":p,"world_camera_report":cameras}),
            )
        }
        "retake" => {
            let p = load(pos(args, 1, "project")?)?;
            let f = read_flags(&args[2..], &["--expect", "--delay-release", "--out"])?;
            change(
                &p,
                count(require(&f, "--expect")?, "--expect")?,
                count(require(&f, "--delay-release")?, "--delay-release")?,
                require(&f, "--out")?,
            )
        }
        "apply" => {
            let p = load(pos(args, 1, "project")?)?;
            let patch = pos(args, 2, "retake request")?;
            let bytes = store::get_file(Path::new(patch), 16 * 1024)?.ok_or("E_MISSING_REQUEST")?;
            let patch: RetakeRequest =
                serde_json::from_slice(&bytes).map_err(|e| format!("E_REQUEST_JSON {e}"))?;
            if patch.scope != "handoff.release" {
                return Err("E_SCOPE_LOCK: only handoff.release is supported".into());
            }
            let f = read_flags(&args[3..], &["--out"])?;
            change(
                &p,
                patch.expected_revision,
                patch.delay_frames,
                require(&f, "--out")?,
            )
        }
        "compare" | "audit" => {
            let a = load(pos(args, 1, "base")?)?;
            let b = load(pos(args, 2, "draft")?)?;
            let compare_only = args[0] == "compare";
            let f = read_flags(
                &args[3..],
                if compare_only {
                    &["--delay-release"]
                } else {
                    &["--base-media", "--draft-media", "--delay-release"]
                },
            )?;
            let d = count(require(&f, "--delay-release")?, "--delay-release")?;
            if compare_only {
                proof(&a, &b, d)
            } else {
                render::audit(
                    &a,
                    &b,
                    Path::new(require(&f, "--base-media")?),
                    Path::new(require(&f, "--draft-media")?),
                    d,
                )
            }
        }
        "scene" => {
            let p = load(pos(args, 1, "project")?)?;
            let f = read_flags(&args[2..], &["--frame", "--out"])?;
            let (code, proof) = render::frame(&p, count(require(&f, "--frame")?, "--frame")?)?;
            let out = require(&f, "--out")?;
            store::publish(Path::new(out), code.as_bytes(), true)?;
            Ok(json!({"status":"native_frame_sample","output":out,"frame":proof}))
        }
        "author" => {
            let base=load(pos(args,1,"base production plan")?)?;
            let edits=pos(args,2,"versioned authoring action list")?;
            let f=read_flags(&args[3..],&["--out"])?;
            let out=require(&f,"--out")?;
            let b=store::get_file(Path::new(edits),MAX_PROJECT_BYTES)?.ok_or("E_MISSING_AUTHOR_REQUEST")?;
            let req:AuthorRequest=serde_json::from_slice(&b).map_err(|e|format!("E_AUTHOR_JSON: {e}"))?;
            let (next,receipt)=production_author::change(&base,req)?;
            write(out,&next)?;
            Ok(json!({"output":out,"result":receipt}))
        }
        "prepare-sound" => {
            let src=pos(args,1,"48 kHz mono PCM16 WAV")?;
            let f=read_flags(&args[2..],&["--label","--rights-confirmed","--out"])?;
            let out=require(&f,"--out")?;
            let raw=store::get_file(Path::new(src),prepared_voice::MAX_WAV_BYTES)?.ok_or("E_TRACK_INPUT: WAV missing")?;
            let asset=production_tracks::prepare(&raw,require(&f,"--label")?,require(&f,"--rights-confirmed")?=="yes")?;
            write(out,&asset)?;
            Ok(json!({"status":"prepared_sound_not_approved","output":out,"use":"Put this original PCM bundle under audio_tracks.inserts[].source."}))
        }
        "prepare-voice" => {
            let wf=pos(args,1,"48 kHz mono signed PCM16 WAV")?;
            let af=pos(args,2,"consented alignment JSON")?;
            let f=read_flags(&args[3..],&["--out"])?;
            let out=require(&f,"--out")?;
            let wav=store::get_file(Path::new(wf),prepared_voice::MAX_WAV_BYTES)?.ok_or("E_VOICE_INPUT: missing WAV")?;
            let ab=store::get_file(Path::new(af),prepared_voice::MAX_ALIGNMENT_BYTES)?.ok_or("E_VOICE_INPUT: missing alignment")?;
            let a:PreparedAlignment=serde_json::from_slice(&ab).map_err(|e|format!("E_VOICE_ALIGNMENT_JSON: {e}"))?;
            let ready=prepared_voice::prepare(&wav,&a)?;write(out,&ready)?;
            Ok(json!({"status":"prepared_not_approved","output":out,"use":"Set the selected dialogue slot's prepared field to this bundle; Sculta does not guess alignment."}))
        }
        "audio" => {
            let p = load(pos(args, 1, "project")?)?;
            let f = read_flags(&args[2..], &["--out"])?;
            let dir = Path::new(require(&f, "--out")?);
            let (wave, cues) = render::audio(&p)?;
            fs::create_dir_all(dir).map_err(|e| format!("E_OUTPUT {e}"))?;
            store::publish(&dir.join("audio.wav"), &wave, true)?;
            store::publish(&dir.join("cues.json"), &store::json_bytes(&cues)?, true)?;
            Ok(json!({"status":"mixed_not_auditioned","sample_rate":48000,"out":dir,"cues":cues}))
        }
        "render" => {
            let p = load(pos(args, 1, "project")?)?;
            let f = read_flags(
                &args[2..],
                &[
                    "--out",
                    "--width",
                    "--height",
                    "--jobs",
                    "--through",
                    "--reuse",
                    "--path-trace-samples",
                ],
            )?;
            let s = render::Settings {
                width: get_count(&f, "--width", 640)?,
                height: get_count(&f, "--height", 360)?,
                jobs: get_count(&f, "--jobs", 3)?,
                through: get_count(&f, "--through", p.frame_count - 1)?,
                path_trace_samples: get_count(&f, "--path-trace-samples", 0)?,
            };
            render::sequence(
                &p,
                s,
                Path::new(require(&f, "--out")?),
                f.get("--reuse").map(Path::new),
            )
        }
        _ => Err(format!("E_USAGE: see '{HELP} schema'")),
    }
}
