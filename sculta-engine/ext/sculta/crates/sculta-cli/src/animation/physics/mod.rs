//! Agent-directed, opt-in native cinematic rigid-body physics.
mod fixtures;
mod model;
mod render;
mod solver;
use super::{count, get_count, pos, production_vfx_publish::VfxOutput, read_flags, require, store};
use model::*;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};

const BAKE_MAX: usize = 48 * 1024 * 1024;
const PLAN_MAX: usize = 256 * 1024;
const BACKEND:&str="rapier3d 0.26.1 / pure-Rust 3D f32 / enhanced-determinism / native CPU / no parallel solver flag";

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bake {
    version: u32,
    build_key: String,
    physics_input: World,
    tick_hz: u32,
    frames: Vec<Frame>,
}

fn bytes(v: &impl Serialize) -> Result<Vec<u8>, String> {
    serde_json::to_vec(v).map_err(|e| format!("E_PHYSICS_JSON: {e}"))
}
fn read<T: DeserializeOwned>(p: &Path, limit: usize) -> Result<T, String> {
    let f = File::open(p).map_err(|e| format!("E_PHYSICS_READ {}: {e}", p.display()))?;
    let meta = f
        .metadata()
        .map_err(|e| format!("E_PHYSICS_READ {}: {e}", p.display()))?;
    if !meta.is_file() || meta.len() > limit as u64 {
        return Err("E_PHYSICS_READ: expected bounded regular file".into());
    }
    let mut b = Vec::new();
    f.take((limit + 1) as u64)
        .read_to_end(&mut b)
        .map_err(|e| format!("E_PHYSICS_READ: {e}"))?;
    if b.len() > limit {
        return Err("E_PHYSICS_READ: size bound exceeded".into());
    }
    serde_json::from_slice(&b).map_err(|e| format!("E_PHYSICS_JSON: {e}"))
}
fn plan(p: &str) -> Result<Plan, String> {
    let a = read(Path::new(p), PLAN_MAX)?;
    validate(&a)?;
    Ok(a)
}
fn key() -> String {
    let src = [
        include_str!("model.rs"),
        include_str!("solver.rs"),
        include_str!("mod.rs"),
        include_str!("../../../../../Cargo.lock"),
    ]
    .join("\0");
    store::checksum(
        format!(
            "{BACKEND}\0{}\0{}\0{}\0{src}",
            std::env::consts::ARCH,
            std::env::consts::OS,
            cfg!(debug_assertions)
        )
        .as_bytes(),
    )
}
fn launch(p: &Plan) -> Result<Bake, String> {
    Ok(Bake {
        version: 1,
        build_key: key(),
        physics_input: p.world.clone(),
        tick_hz: TICK_HZ,
        frames: solver::simulate(&p.world)?,
    })
}
fn certified(p: &Plan, input: &str) -> Result<Bake, String> {
    let b: Bake = read(Path::new(input), BAKE_MAX)?;
    if b.version != 1
        || b.tick_hz != TICK_HZ
        || b.build_key != key()
        || bytes(&b.physics_input)? != bytes(&p.world)?
    {
        return Err("E_PHYSICS_STALE: physical scene/driver or build differs; solve this take again from tick zero".into());
    }
    let fresh = launch(p)?;
    // Scene files and saved samples are data, not authority. Always compare
    // against an independently recomputed run of the pinned backend.
    if bytes(&fresh.frames)? != bytes(&b.frames)? {
        return Err("E_PHYSICS_UNCERTIFIED: replay differs from supplied playback; refusing stale, incomplete or edited state".into());
    }
    Ok(fresh)
}
fn clip_frame(b: &Bake, t: u32) -> Result<&Frame, String> {
    b.frames
        .get(t as usize)
        .filter(|f| f.tick == t)
        .ok_or_else(|| "E_PHYSICS_TICK: requested tick is outside approved playback".into())
}
fn image_flags(f: &super::Flags<'_>) -> Result<(u32, u32, bool, bool), String> {
    let w = get_count(f, "--width", 640)?;
    let h = get_count(f, "--height", 420)?;
    if !(160..=1280).contains(&w) || !(120..=900).contains(&h) || w * h > 921_600 {
        return Err("E_PHYSICS_RENDER: width 160..1280, height 120..900, <=921600 pixels".into());
    }
    let proxy = match f.get("--view").copied().unwrap_or("beauty") {
        "beauty" => false,
        "proxy" => true,
        _ => return Err("E_PHYSICS_RENDER: --view beauty or proxy".into()),
    };
    let silent = match f.get("--effects").copied().unwrap_or("on") {
        "on" => false,
        "off" => true,
        _ => return Err("E_PHYSICS_RENDER: --effects on or off".into()),
    };
    Ok((w, h, proxy, silent))
}
fn fresh_file(out: &str, data: &[u8]) -> Result<(), String> {
    store::publish(Path::new(out), data, true).map(|_| ())
}
fn distinct_out(original: &str, out: &str) -> Result<(), String> {
    let op = Path::new(out);
    let ip = Path::new(original);
    if op == ip || op.exists() {
        return Err(
            "E_PHYSICS_OUTPUT: choose a new path; inputs and existing takes will not change".into(),
        );
    }
    Ok(())
}
fn compact_file(name: &str, value: &impl Serialize, limit: usize) -> Result<usize, String> {
    let data = bytes(value)?;
    if data.len() > limit {
        return Err("E_PHYSICS_OUTPUT: playback file exceeds certified budget".into());
    }
    fresh_file(name, &data)?;
    Ok(data.len())
}
pub(super) fn run(args: &[String]) -> Result<Value, String> {
    let op = pos(args, 0, "physics operation, try schema")?;
    match op {
        "schema" if args.len() == 1 => Ok(json!({
         "schema":1,"backend":BACKEND,"units":"right-handed Y-up metre, kilogram, second, Newton and N s","tick_hz":TICK_HZ,"media_fps":FPS,
         "playback":"frozen samples; no restart checkpoint in V1; acceptance replays from tick zero on current pinned build",
         "contact_witness":"positive solver impulses still present at tick end; not every transient CCD substep",
         "examples":fixtures::FIXTURES,
         "scope":"opaque analytic box/ball proxies and compounds, static/fixed, dynamic finite centre force, prescribed kinematic linear translation, reversible fixed support removal by retake; no general mesh collision/cloth/fluid/fracture",
         "commands":["example NAME --out PLAN","inspect PLAN","solve PLAN --out BAKE","verify PLAN BAKE","sample PLAN BAKE --tick N",
           "compare PLAN_A BAKE_A PLAN_B BAKE_B","retime-removal PLAN --expect REV --action ID --tick N --out NEW",
           "render PLAN BAKE --tick N --out PNG [--view beauty|proxy] [--effects on|off]",
           "sequence PLAN BAKE --out DIR [--first F --end EXCLUSIVE] [--jobs N] [--view beauty|proxy] [--effects on|off]"]
        })),
        "example" => {
            let p = fixtures::fixture(pos(args, 1, "fixture name")?)?;
            let f = read_flags(&args[2..], &["--out"])?;
            let dst = require(&f, "--out")?;
            fresh_file(dst, &store::json_bytes(&p)?)?;
            Ok(json!({"status":"editable_physics_take","path":dst,"id":p.id}))
        }
        "inspect" if args.len() == 2 => {
            let p = plan(pos(args, 1, "take")?)?;
            Ok(
                json!({"status":"valid_input_not_solved","body_proxy_and_ownership":p.world.bodies,
     "action_schedule":p.world.actions,"tick_hz":TICK_HZ,"ticks":p.world.ticks,
     "physics_key_nonsecurity":store::checksum(&bytes(&p.world)?),"look_does_not_drive_physics":true}),
            )
        }
        "solve" => {
            let src = pos(args, 1, "editable take")?;
            let p = plan(src)?;
            let f = read_flags(&args[2..], &["--out"])?;
            let dst = require(&f, "--out")?;
            distinct_out(src, dst)?;
            let b = launch(&p)?;
            let n = compact_file(dst, &b, BAKE_MAX)?;
            Ok(
                json!({"status":"simulated_not_independently_approved","path":dst,"frames_at_120hz":b.frames.len(),
     "bytes":n,"contact_samples":b.frames.iter().map(|frame|frame.contacts.len()).sum::<usize>(),
     "build_key":b.build_key,"state":"full replay, no resumable checkpoint"}),
            )
        }
        "verify" if args.len() == 3 => {
            let p = plan(pos(args, 1, "take")?)?;
            let b = certified(&p, pos(args, 2, "playback")?)?;
            Ok(
                json!({"status":"exact_roundtrip_same_running_build","tick_records":b.frames.len(),"backend":BACKEND,"not_art_approval":true}),
            )
        }
        "sample" => {
            let p = plan(pos(args, 1, "take")?)?;
            let b = certified(&p, pos(args, 2, "playback")?)?;
            let f = read_flags(&args[3..], &["--tick"])?;
            let tick = count(require(&f, "--tick")?, "tick")?;
            Ok(json!({"sample":clip_frame(&b,tick)?,"tick_hz":TICK_HZ}))
        }
        "compare" if args.len() == 5 => {
            let a = plan(pos(args, 1, "base take")?)?;
            let ab = certified(&a, pos(args, 2, "base playback")?)?;
            let p = plan(pos(args, 3, "other take")?)?;
            let b = certified(&p, pos(args, 4, "other playback")?)?;
            if b.frames.len() != ab.frames.len() {
                return Err("E_PHYSICS_COMPARE: clocks differ".into());
            }
            let first = ab.frames.iter().zip(&b.frames).position(|(a, b)| a != b);
            Ok(
                json!({"status":"comparison_not_art_approval","identical_sample_prefix":first.unwrap_or(b.frames.len()),
     "first_changed_tick":first,"all_simulated_data_identical":bytes(&ab.frames)?==bytes(&b.frames)?,
     "known_ordered_actions_identical":a.world.actions==p.world.actions}),
            )
        }
        "retime-removal" => {
            let src = pos(args, 1, "prior editable take")?;
            let mut p = plan(src)?;
            let f = read_flags(&args[2..], &["--expect", "--action", "--tick", "--out"])?;
            let dst = require(&f, "--out")?;
            distinct_out(src, dst)?;
            if p.revision != count(require(&f, "--expect")?, "expected revision")? {
                return Err("E_PHYSICS_REVISION: prior revision changed".into());
            }
            let action = require(&f, "--action")?;
            let new = count(require(&f, "--tick")?, "new tick")?;
            let Some(Action::Remove { tick, .. }) =
                p.world.actions.iter_mut().find(|a| a.id() == action)
            else {
                return Err("E_PHYSICS_RETAKE: select a named fixed-support removal action".into());
            };
            let old = *tick;
            if old == new {
                return Err("E_PHYSICS_RETAKE: unchanged action".into());
            }
            *tick = new;
            p.revision = p
                .revision
                .checked_add(1)
                .ok_or("E_PHYSICS_REVISION: overflow")?;
            validate(&p)?;
            fresh_file(dst, &store::json_bytes(&p)?)?;
            Ok(
                json!({"status":"editable_physics_retake_draft","new":dst,"first_input_delta_tick":old.min(new),
     "requires_resolve":true,"old_tick":old,"new_tick":new,"unchanged_original":true,"revision":p.revision}),
            )
        }
        "render" => {
            let p = plan(pos(args, 1, "take")?)?;
            let b = certified(&p, pos(args, 2, "playback")?)?;
            let f = read_flags(
                &args[3..],
                &[
                    "--tick",
                    "--out",
                    "--width",
                    "--height",
                    "--view",
                    "--effects",
                ],
            )?;
            let t = count(require(&f, "--tick")?, "tick")?;
            let dst = require(&f, "--out")?;
            let (w, h, proxy, no_fx) = image_flags(&f)?;
            let pic = render::png(&p, clip_frame(&b, t)?, w, h, proxy, no_fx)?;
            fresh_file(dst, &pic)?;
            Ok(
                json!({"status":"native_raster_physics_frame","tick":t,"out":dst,"proxy":proxy,"render_effects_disabled":no_fx}),
            )
        }
        "sequence" => {
            let p = plan(pos(args, 1, "take")?)?;
            let b = certified(&p, pos(args, 2, "playback")?)?;
            let f = read_flags(
                &args[3..],
                &[
                    "--first",
                    "--end",
                    "--out",
                    "--jobs",
                    "--width",
                    "--height",
                    "--view",
                    "--effects",
                ],
            )?;
            let end_limit = p.world.ticks / (TICK_HZ / FPS);
            let first = get_count(&f, "--first", 0)?;
            let end = get_count(&f, "--end", end_limit)?;
            let jobs = get_count(&f, "--jobs", 3)?;
            if first >= end || end > end_limit || !(1..=6).contains(&jobs) {
                return Err("E_PHYSICS_SEQUENCE: finite frame range or 1..6 jobs required".into());
            }
            let (w, h, proxy, nofx) = image_flags(&f)?;
            let dst = require(&f, "--out")?;
            let manifest = json!({"operation":"sculta_physics_proof_v1","scene":p,"first":first,"end_exclusive":end,
                     "fps":FPS,"width":w,"height":h,"proxy":proxy,"fx_mute":nofx,"build_stamp":b.build_key});
            let request = store::json_bytes(&manifest)?;
            let mut dir = VfxOutput::open(Path::new(dst), &request)?;
            if dir.read_only() {
                return Err(
                    "E_PHYSICS_SEQUENCE: destination already exists; choose a new directory".into(),
                );
            }
            let path = dir.path();
            std::thread::scope(|scope| {
                let mut workers = Vec::new();
                for j in 0..jobs {
                    let p = &p;
                    let b = &b;
                    workers.push(scope.spawn(move || -> Result<(), String> {
                        for n in (first + j..end).step_by(jobs as usize) {
                            let out = path.join(format!("f{n:05}.png"));
                            let tick = n * (TICK_HZ / FPS);
                            let pic = render::png(p, clip_frame(b, tick)?, w, h, proxy, nofx)?;
                            store::publish(&out, &pic, true)?;
                        }
                        Ok(())
                    }));
                }
                for h in workers {
                    h.join()
                        .map_err(|_| "E_PHYSICS_SEQUENCE: render worker failed".to_string())??;
                }
                Ok::<(), String>(())
            })?;
            for n in first..end {
                if !fs::metadata(path.join(format!("f{n:05}.png")))
                    .is_ok_and(|m| m.is_file() && m.len() > 60)
                {
                    return Err("E_PHYSICS_SEQUENCE: incomplete image set".into());
                }
            }
            let report = json!({"status":"native_raster_sequence","from":first,"to_exclusive":end,"fps":FPS,"frames":end-first,"out":dst,"silent":true});
            store::publish(
                &path.join("render.json"),
                &store::json_bytes(&report)?,
                true,
            )?;
            dir.commit()?;
            Ok(report)
        }
        _ => Err("E_PHYSICS_USAGE: see sculta animation physics schema".into()),
    }
}
