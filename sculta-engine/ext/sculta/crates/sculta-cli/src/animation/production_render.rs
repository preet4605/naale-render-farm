//! Strict native rendering, per-frame checkpoints and verified reuse of locked pictures.
use super::{
    motion, production_acting, production_motion, production_project as project, production_sound, render as shared,
    scene, store,
};
use project::{Production, View, MAX_PROJECT_BYTES};
use sculta_core::lit_render::{
    render_lit_png_bytes_ctx, LitRenderContext, LitRenderOptions, RenderEngine,
};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
};

#[derive(Clone, Copy)]
pub struct Settings {
    pub width: u32,
    pub height: u32,
    pub jobs: u32,
    pub through: u32,
    pub path_trace_samples: u32,
}
struct Planned {
    code: String,
    proof: Value,
    world: View,
}
const ENGINE_ID: &str = "sculta-production-native-v1";

fn pipeline_id() -> String {
    let text = [
        env!("CARGO_PKG_VERSION"),
        ENGINE_ID,
        include_str!("production_motion.rs"),
        include_str!("production_acting.rs"),
        include_str!("production_design.rs"),
        include_str!("motion.rs"),
        include_str!("render.rs"),
        include_str!("store.rs"),
        include_str!("../../../sculta-lang/src/pipeline.rs"),
        include_str!("../../../../Cargo.lock"),
        include_str!("production_sound.rs"),
        include_str!("prepared_voice.rs"),
        include_str!("production_tracks.rs"),
        include_str!("production_project.rs"),
        include_str!("production_render.rs"),
        include_str!("scene.rs"),
        include_str!("../../../sculta-core/src/lit_render.rs"),
        include_str!("../../../../examples/animation-production/voices/alignment.json"),
    ]
    .join("\0");
    let assets = [
        include_bytes!("../../../../examples/animation-production/voices/kept_it.wav").as_slice(),
        include_bytes!("../../../../examples/animation-production/voices/lock_up.wav").as_slice(),
    ];
    let mut bytes = text.into_bytes();
    for asset in assets {
        bytes.extend(asset);
    }
    store::checksum(&bytes)
}

fn request(p: &Production, s: Settings) -> Value {
    json!({"schema":2,"engine":ENGINE_ID,"pipeline":pipeline_id(),"width":s.width,"height":s.height,
        "path_trace_samples":s.path_trace_samples,"project":p})
}

pub(super) fn pose(p: &Production, n: u32) -> production_motion::Performance {
    production_acting::apply(production_motion::sample(n, p.action_cuts(), p.frame_count, p.release_frame, p.travel_m),&p.acting,n)
}

fn mouth_json(m: &production_sound::Mouth) -> Value {
    json!({"jaw":m.jaw,"width":m.width,"round":m.round,"phoneme":m.phoneme})
}

fn planned(p: &Production, n: u32) -> Result<Planned, String> {
    let shot = p.shot(n)?;
    let motion = pose(p, n);
    let key = &motion.frame;
    let ports = production_sound::mouth(&p.dialogue, n, p.fps);
    let view = shot.view(n);
    let code = scene::production_script(p, &motion, shot, n, &ports)?;
    let mut proof = json!({
        "frame":n,"shot":shot.id,"camera_world_y_up":view,"camera_family":shot.path.family,
        "key_owner":key.owner,"key_bow_world_m":key.key,"donor_grip_world_m":key.donor_grip,
        "receiver_grip_world_m":key.receiver_grip,"key_heading_rad":key.key_heading,
        "courier_pelvis_world_m":key.receiver.hip,"courier_head_world_m":key.receiver.head,
        "courier_ankles_world_m":[key.receiver.ankle_l,key.receiver.ankle_r],
        "courier_foot_heading":motion.courier_foot_forward,"courier_heading":motion.courier_forward,
        "courier_travel_m":motion.courier_progress,"planted":motion.courier_planted,"touchdown":motion.courier_touchdown,
        "donor_viseme":mouth_json(&ports[0]),"receiver_viseme":mouth_json(&ports[1]),
        "source_key":store::checksum(code.as_bytes())});
    if !p.acting.is_empty() {proof["editable_acting"]=production_acting::proof(&motion,&p.acting,n);}
    if !p.design.is_empty() {proof["editable_design"]=p.design.proof(n)?;}
    Ok(Planned {
        code,
        proof,
        world: view,
    })
}

fn native_view_within(v: &Value, w: View) -> bool {
    let check = |key: &str, world: [f64; 3]| {
        let actual = [world[0], -world[2], world[1]];
        v[key].as_array().is_some_and(|points| {
            points.len() == 3
                && points
                    .iter()
                    .zip(actual)
                    .all(|(x, y)| x.as_f64().is_some_and(|x| (x - y).abs() < 2e-5))
        })
    };
    check("eye", w.eye)
        && check("target", w.target)
        && v["fov"].as_f64().is_some_and(|x| (x - w.fov).abs() < 2e-5)
        && v["focus"]
            .as_f64()
            .is_some_and(|x| (x - w.focus_m).abs() < 2e-5)
        && v["fstop"]
            .as_f64()
            .is_some_and(|x| (x - w.fstop).abs() < 2e-5)
        && (v["roll_deg"].as_f64().unwrap_or(0.)-w.roll_deg).abs()<2e-5
}

pub fn frame(p: &Production, n: u32) -> Result<(String, Value), String> {
    let Planned {
        code,
        mut proof,
        world,
    } = planned(p, n)?;
    let s = shared::native(&code, n)?;
    let native = shared::view_of(&s)?;
    if !native_view_within(&native, world) {
        return Err(format!(
            "E_MOTIVATED_CAMERA frame {n}: staged camera does not match the measured view"
        ));
    }
    proof["native_camera_z_up"] = native;
    Ok((code, proof))
}

fn frames(dir: &Path) -> PathBuf {
    dir.join("frames")
}
fn image(dir: &Path, n: u32) -> PathBuf {
    frames(dir).join(format!("f{n:05}.png"))
}
fn meta(dir: &Path, n: u32) -> PathBuf {
    frames(dir).join(format!("f{n:05}.json"))
}
fn safe_read(path: &Path, max: usize) -> Result<Vec<u8>, String> {
    store::get_file(path, max)?.ok_or_else(|| format!("E_MISSING {}", path.display()))
}
fn read_json(path: &Path, max: usize) -> Result<Value, String> {
    serde_json::from_slice(&safe_read(path, max)?)
        .map_err(|e| format!("E_METADATA {}: {e}", path.display()))
}
fn key(r: &Value) -> Result<String, String> {
    Ok(store::checksum(&store::json_bytes(r)?))
}

fn check_record(
    dir: &Path,
    n: u32,
    s: Settings,
    request_key: &str,
    plan: &Planned,
) -> Result<Option<(Value, Vec<u8>)>, String> {
    let Some(data) = store::get_file(&meta(dir, n), 32 * 1024)? else {
        return Ok(None);
    };
    let r: Value =
        serde_json::from_slice(&data).map_err(|e| format!("E_CACHE_JSON frame {n}: {e}"))?;
    if r["schema"] != 2 || r["render_key"] != request_key
        || r["plan"] != plan.proof
        || !native_view_within(&r["native_camera_z_up"], plan.world)
    {
        return Err(format!(
            "E_CACHE_CHANGED frame {n}: request, pose or evaluated camera mismatch"
        ));
    }
    let Some(png) = store::get_file(&image(dir, n), shared::MAX_FRAME_BYTES)? else {
        return Ok(None);
    };
    if r["png_bytes"] != json!(png.len())
        || r["png_key"] != store::checksum(&png)
        || shared::dims(&png)? != (s.width, s.height)
    {
        return Err(format!("E_CACHE_CHANGED frame {n}: picture mismatch"));
    }
    Ok(Some((r, png)))
}

#[derive(Clone)]
struct Borrow {
    dir: PathBuf,
    p: Production,
    req_key: String,
}
fn old_packet(base: &Path, p: &Production, s: Settings) -> Result<Borrow, String> {
    let r = read_json(&base.join("request.json"), MAX_PROJECT_BYTES + 32*1024)?;
    let old: Production = serde_json::from_value(r["project"].clone())
        .map_err(|e| format!("E_BORROW_PROJECT: {e}"))?;
    let original_key = key(&r)?;
    let sealed = check_summary(base, &old, s, &original_key)?;
    let mut chain = Vec::new();
    for n in 0..old.frame_count {
        let record = read_json(&meta(base, n), 32 * 1024)?;
        chain.extend_from_slice(&store::json_bytes(&record)?);
    }
    if sealed["frame_chain"] != store::checksum(&chain) {
        return Err("E_BORROW_CHAIN: original packet is not the sealed frame metadata".into());
    }
    let delay = p
        .release_frame
        .checked_sub(old.release_frame)
        .ok_or("E_BORROW_RETAKE: delta must be positive")?;
    old.scoped_diff(p, delay)?;
    Ok(Borrow {
        dir: base.to_path_buf(),
        p: old,
        req_key: original_key,
    })
}

fn check_summary(dir: &Path, p: &Production, s: Settings, rkey: &str) -> Result<Value, String> {
    let r = read_json(&dir.join("request.json"), MAX_PROJECT_BYTES + 32*1024)?;
    let m = read_json(&dir.join("render.json"), 128 * 1024)?;
    if r != request(p, s)
        || key(&r)? != rkey
        || m["request_key"] != rkey
        || m["status"] != "rendered_unreviewed"
        || m["frame_count"] != p.frame_count
        || m["revision"] != p.revision
        || m["engine"] != ENGINE_ID
        || m["width"] != s.width
        || m["height"] != s.height
        || m["schema"] != 2
        || m["fps"] != p.fps
        || m["path_trace_samples"] != s.path_trace_samples
        || m["files"]
            != json!({"picture":"frames/f%05d.png","foley_and_dialogue":"audio.wav","cues":"cues.json","local_review":"review.html"})
    {
        return Err(format!("E_STALE_PACKET {}", dir.display()));
    }
    Ok(m)
}

fn record(
    dir: &Path,
    n: u32,
    req: &str,
    plan: &Planned,
    camera: Value,
    png: &[u8],
) -> Result<(), String> {
    let r = json!({"schema":2,"render_key":req,"plan":plan.proof,"native_camera_z_up":camera,
        "png_bytes":png.len(),"png_key":store::checksum(png)});
    store::publish(&image(dir, n), png, true)?;
    store::publish(&meta(dir, n), &store::json_bytes(&r)?, true)?;
    Ok(())
}
#[derive(Clone, Copy)]
enum Worked {
    Native,
    Resumed,
    Borrowed,
}
fn one(
    ctx: &mut LitRenderContext,
    p: &Production,
    n: u32,
    s: Settings,
    dir: &Path,
    req: &str,
    borrow: Option<&Borrow>,
) -> Result<Worked, String> {
    let plan = planned(p, n)?;
    if check_record(dir, n, s, req, &plan)?.is_some() {
        return Ok(Worked::Resumed);
    }
    if let Some(base) = borrow {
        let original = planned(&base.p, n)?;
        if original.code == plan.code && original.proof == plan.proof {
            let (r, png) = check_record(&base.dir, n, s, &base.req_key, &original)?
                .ok_or_else(|| format!("E_SOURCE_FRAME {n}: locked frame is unavailable"))?;
            record(dir, n, req, &plan, r["native_camera_z_up"].clone(), &png)?;
            return Ok(Worked::Borrowed);
        }
    }
    let stage = shared::native(&plan.code, n)?;
    let camera = shared::view_of(&stage)?;
    if !native_view_within(&camera, plan.world) {
        return Err(format!("E_MOTIVATED_CAMERA frame {n}"));
    }
    let engine = if s.path_trace_samples > 0 {
        RenderEngine::PathTrace
    } else {
        RenderEngine::Raster
    };
    let extra = LitRenderOptions {
        engine,
        samples: s.path_trace_samples.max(1),
        denoise: false,
        ..LitRenderOptions::default()
    };
    let png = render_lit_png_bytes_ctx(
        ctx,
        &stage,
        s.width as usize,
        s.height as usize,
        1,
        true,
        0.,
        extra,
    )
    .map_err(|e| format!("E_RENDER frame {n}: {e}"))?;
    if shared::dims(&png)? != (s.width, s.height) || png.len() > shared::MAX_FRAME_BYTES {
        return Err(format!("E_PICTURE frame {n}"));
    }
    record(dir, n, req, &plan, camera, &png)?;
    Ok(Worked::Native)
}

pub fn audio(p: &Production) -> Result<(Vec<u8>, Value), String> {
    let footfalls = (0..p.frame_count)
        .filter(|n| pose(p, *n).courier_touchdown.into_iter().any(|x| x))
        .collect::<Vec<_>>();
    production_sound::mix_tracks(
        p.fps,
        p.frame_count,
        p.contact_frame(),
        p.release_frame,
        p.rejoin_frame(),
        &footfalls,
        &p.dialogue,
        &p.audio_tracks,
    )
}

fn manifest(p: &Production, s: Settings, dir: &Path, req: &str) -> Result<Value, String> {
    let mut all = Vec::new();
    for n in 0..p.frame_count {
        let r = check_record(dir, n, s, req, &planned(p, n)?)?
            .ok_or_else(|| format!("E_INCOMPLETE frame {n}"))?
            .0;
        all.extend_from_slice(&store::json_bytes(&r)?);
    }
    let (pcm, cues) = audio(p)?;
    store::publish(&dir.join("audio.wav"), &pcm, true)?;
    store::publish(&dir.join("cues.json"), &store::json_bytes(&cues)?, true)?;
    let ui = super::production_ui::page(p, &cues)?;
    store::publish(&dir.join("review.html"), ui.as_bytes(), true)?;
    let m = json!({"schema":2,"status":"rendered_unreviewed","engine":ENGINE_ID,
        "request_key":req,"frame_count":p.frame_count,"fps":p.fps,"revision":p.revision,
        "width":s.width,"height":s.height,"path_trace_samples":s.path_trace_samples,
        "frame_chain":store::checksum(&all),"audio_key":store::checksum(&pcm),
        "files":{"picture":"frames/f%05d.png","foley_and_dialogue":"audio.wav","cues":"cues.json","local_review":"review.html"}});
    store::publish(&dir.join("render.json"), &store::json_bytes(&m)?, true)?;
    Ok(m)
}

pub fn sequence(
    p: &Production,
    s: Settings,
    dir: &Path,
    reuse: Option<&Path>,
) -> Result<Value, String> {
    p.validate()?;
    if !(64..=960).contains(&s.width)
        || !(64..=960).contains(&s.height)
        || !(1..=8).contains(&s.jobs)
        || s.through >= p.frame_count
        || s.path_trace_samples > 64
    {
        return Err("E_RENDER_SETTINGS: bad sample count, dimensions, jobs or end frame".into());
    }
    let borrow = reuse.map(|base| old_packet(base, p, s)).transpose()?;
    for folder in [dir.to_path_buf(), frames(dir)] {
        if fs::symlink_metadata(&folder)
            .ok()
            .is_some_and(|m| m.file_type().is_symlink())
        {
            return Err(format!(
                "E_OUTPUT_TYPE {}: render workspace cannot be a symlink",
                folder.display()
            ));
        }
    }
    fs::create_dir_all(frames(dir)).map_err(|e| format!("E_OUTPUT {}: {e}", dir.display()))?;
    let r = request(p, s);
    let req = key(&r)?;
    store::publish(&dir.join("request.json"), &store::json_bytes(&r)?, true)?;
    let next = AtomicU32::new(0);
    let completed = AtomicU32::new(0);
    let native = AtomicU32::new(0);
    let resumed = AtomicU32::new(0);
    let borrowed = AtomicU32::new(0);
    let stop = AtomicBool::new(false);
    let workers = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(s.jobs as usize);
    std::thread::scope(|group| {
        let handles = (0..workers)
            .map(|_| {
                group.spawn(|| {
                    let mut ctx = LitRenderContext::default();
                    while !stop.load(Ordering::Relaxed) {
                        let n = next.fetch_add(1, Ordering::Relaxed);
                        if n > s.through {
                            break;
                        }
                        let result = one(&mut ctx, p, n, s, dir, &req, borrow.as_ref());
                        let tally = match result {
                            Ok(Worked::Native) => &native,
                            Ok(Worked::Resumed) => &resumed,
                            Ok(Worked::Borrowed) => &borrowed,
                            Err(e) => {
                                stop.store(true, Ordering::Relaxed);
                                return Err(e);
                            }
                        };
                        tally.fetch_add(1, Ordering::Relaxed);
                        let n = completed.fetch_add(1, Ordering::Relaxed) + 1;
                        if n % 48 == 0 || n == s.through + 1 {
                            eprintln!("animation production: {n}/{} checked frames", s.through + 1);
                        }
                    }
                    Ok(())
                })
            })
            .collect::<Vec<_>>();
        let mut failure = None;
        for w in handles {
            if let Err(e) = w
                .join()
                .unwrap_or_else(|_| Err("E_RENDER_PROCESS: worker panic".into()))
            {
                if failure.is_none() {
                    failure = Some(e);
                }
            }
        }
        failure.map_or(Ok(()), Err)
    })?;
    let whole = s.through + 1 == p.frame_count;
    let sealed = if whole {
        manifest(p, s, dir, &req)?
    } else {
        Value::Null
    };
    Ok(
        json!({"status":if whole{"rendered_not_approved"}else{"partial_not_approved"},
        "through":s.through,"output":dir,"rendered":native.load(Ordering::Relaxed),
        "resumed":resumed.load(Ordering::Relaxed),"borrowed_exact_frames":borrowed.load(Ordering::Relaxed),
        "verified_frames":completed.load(Ordering::Relaxed),"render":sealed}),
    )
}

fn decode(p: &[u8], s: Settings) -> Result<sculta_tex::png::Rgba8, String> {
    sculta_tex::png::decode_png(p, u64::from(s.width) * u64::from(s.height))
        .map_err(|e| format!("E_DECODE {e}"))
}

fn from_request(dir: &Path) -> Result<Settings, String> {
    let r = read_json(&dir.join("request.json"), MAX_PROJECT_BYTES + 32*1024)?;
    let at = |name: &str| {
        r[name]
            .as_u64()
            .and_then(|x| u32::try_from(x).ok())
            .ok_or_else(|| format!("E_SETTING {name}"))
    };
    let width = at("width")?;
    let height = at("height")?;
    let path_trace_samples = at("path_trace_samples")?;
    if !(64..=960).contains(&width) || !(64..=960).contains(&height) || path_trace_samples > 64 {
        return Err("E_SETTING dimensions/samples".into());
    }
    Ok(Settings {
        width,
        height,
        jobs: 1,
        through: 0,
        path_trace_samples,
    })
}

pub fn audit(
    a: &Production,
    b: &Production,
    aa: &Path,
    bb: &Path,
    delay: u32,
) -> Result<Value, String> {
    let scope = a.scoped_diff(b, delay)?;
    let s = from_request(aa)?;
    let old = key(&request(a, s))?;
    let new = key(&request(b, s))?;
    let manifest_a = check_summary(aa, a, s, &old)?;
    let manifest_b = check_summary(bb, b, s, &new)?;
    let mut chain_a = Vec::new();
    let mut chain_b = Vec::new();
    let mut locked = 0;
    let mut outside_shot = 0;
    let mut changed = 0;
    for n in 0..a.frame_count {
        let x = planned(a, n)?;
        let y = planned(b, n)?;
        let (mx, px) = check_record(aa, n, s, &old, &x)?
            .ok_or_else(|| format!("E_INCOMPLETE original frame {n}"))?;
        let (my, py) = check_record(bb, n, s, &new, &y)?
            .ok_or_else(|| format!("E_INCOMPLETE retake frame {n}"))?;
        chain_a.extend_from_slice(&store::json_bytes(&mx)?);
        chain_b.extend_from_slice(&store::json_bytes(&my)?);
        if x.world != y.world || mx["native_camera_z_up"] != my["native_camera_z_up"] {
            return Err(format!("E_CAMERA_LOCK {n}"));
        }
        if n < a.release_frame || n >= a.rejoin_frame() {
            if x.code != y.code || px != py {
                return Err(format!("E_PICTURE_LOCK {n}"));
            }
            locked += 1;
        } else if px != py && decode(&px, s)? != decode(&py, s)? {
            changed += 1;
        }
        if !(a.action_cuts()[0]..a.action_cuts()[1]).contains(&n) {
            outside_shot += 1;
        }
    }
    if changed == 0 {
        return Err("E_UNSEEN_RETAKE: render did not change".into());
    }
    if manifest_a["frame_chain"] != store::checksum(&chain_a)
        || manifest_b["frame_chain"] != store::checksum(&chain_b)
    {
        return Err("E_FRAME_CHAIN: full metadata does not match".into());
    }
    let samples = usize::try_from(a.frame_count).map_err(|e| e.to_string())? * 2000;
    let span = 44 + samples * 4;
    let pcm_a = safe_read(&aa.join("audio.wav"), span)?;
    let pcm_b = safe_read(&bb.join("audio.wav"), span)?;
    let (audio_a, cues_a) = audio(a)?;
    let (audio_b, cues_b) = audio(b)?;
    if pcm_a != audio_a
        || pcm_b != audio_b
        || manifest_a["audio_key"] != store::checksum(&pcm_a)
        || manifest_b["audio_key"] != store::checksum(&pcm_b)
        || read_json(&aa.join("cues.json"), 256 * 1024)? != cues_a
        || read_json(&bb.join("cues.json"), 256 * 1024)? != cues_b
    {
        return Err("E_AUDIO_CHANGED: encoded source or cue payload mismatch".into());
    }
    for (p, dir, cues) in [(a, aa, &cues_a), (b, bb, &cues_b)] {
        let expected = super::production_ui::page(p, cues)?;
        if safe_read(&dir.join("review.html"), MAX_PROJECT_BYTES + 128*1024)? != expected.as_bytes() {
            return Err(format!(
                "E_REVIEW_PAGE {}: player or editable request UI changed",
                dir.display()
            ));
        }
    }
    let start = 44 + a.release_frame as usize * 2000 * 4;
    let end = 44 + a.rejoin_frame() as usize * 2000 * 4;
    if pcm_a[..start] != pcm_b[..start]
        || pcm_a[end..] != pcm_b[end..]
        || pcm_a[start..end] == pcm_b[start..end]
    {
        return Err("E_PCM_LOCK: unrelated samples changed or the release cue did not".into());
    }
    for i in 0..=motion::RECOVERY_FRAMES {
        if pose(a, a.release_frame + i) != pose(b, b.release_frame + i) {
            return Err(format!("E_RECOVERY_RATE relative {i}"));
        }
    }
    Ok(
        json!({"status":"native_mechanics_checked_not_approved","scope":scope,
        "changed_decoded_native_frames":changed,"identical_native_frames_outside_edit":locked,
        "identical_native_frames_in_other_two_shots":outside_shot,"identical_native_frames_in_other_performance_phases":outside_shot,
        "all_camera_samples_locked":a.frame_count,
        "unchanged_recovery_samples_relative_to_release":motion::RECOVERY_FRAMES+1,
        "release_foley_sample_delta":delay*2000,"unrelated_pcm_identical":true,
        "independent_decoded_video_and_sound_review_required":true}),
    )
}
