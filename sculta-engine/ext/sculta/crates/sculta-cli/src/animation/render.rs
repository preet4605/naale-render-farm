use super::{
    motion,
    project::{Project, Shot},
    scene, sound, store,
};
use sculta_core::lit_render::{render_lit_png_bytes_ctx, LitRenderContext, LitRenderOptions};
use sculta_core::Scene;
use sculta_lang::{eval_script_typed, Dialect};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

pub struct Settings {
    pub width: u32,
    pub height: u32,
    pub jobs: u32,
    /// Inclusive temporary stop; not part of cache identity.
    pub through: u32,
}
const RASTER_ID: &str = "sculta-raster-1x-zup-v1";
pub(super) const MAX_FRAME_BYTES: usize = 8 * 1024 * 1024;

fn pipeline_id() -> String {
    let versioned_sources = [
        env!("CARGO_PKG_VERSION"),
        RASTER_ID,
        include_str!("scene.rs"),
        include_str!("motion.rs"),
        include_str!("sound.rs"),
        include_str!("render.rs"),
        include_str!("project.rs"),
        include_str!("../../../sculta-core/src/lit_render.rs"),
    ];
    store::checksum(versioned_sources.join("\0").as_bytes())
}

fn request(p: &Project, width: u32, height: u32) -> Value {
    json!({"schema":1,"engine":RASTER_ID,"pipeline_id":pipeline_id(),
        "width":width,"height":height,"project":p})
}

fn at(p: &Project, n: u32) -> motion::Frame {
    motion::sample(
        n,
        p.beats.offer,
        p.beats.contact,
        p.beats.release,
        p.beats.rejoin,
    )
}

fn shot_at(p: &Project, n: u32) -> Result<&Shot, String> {
    p.shots
        .iter()
        .find(|s| s.start <= n && n < s.end)
        .ok_or_else(|| format!("E_FRAME_RANGE: no shot at frame {n}"))
}

pub(super) fn native(stage: &str, frame: u32) -> Result<Scene, String> {
    let mut native_scene = Scene::new();
    native_scene.allow_fs_import = false;
    native_scene.strict_manifold = true;
    eval_script_typed(&mut native_scene, Dialect::Pipe, stage)
        .map_err(|e| format!("E_STAGE_EVAL frame {frame}: {e}"))?;
    if native_scene.part_names().is_empty() {
        return Err(format!("E_STAGE_EMPTY: frame {frame}"));
    }
    Ok(native_scene)
}

pub(super) fn view_of(stage: &Scene) -> Result<Value, String> {
    let pos = |v: sculta_core::math::Vec3| [v.x, v.y, v.z];
    if let Some(c) = stage.lighting.active_camera_at(0.) {
        let mut proof=json!({"eye":pos(c.eye),"target":pos(c.target),"fov":c.fov_deg,
            "near":c.near,"far":c.far,"lens":format!("{:?}",c.lens),
            "focus":c.focus_dist,"fstop":c.fstop,"shutter":c.shutter});
        if let Some(roll)=stage.anim.eval_scalar(&c.name,"roll",0.).filter(|r|*r!=0.) {
            proof["roll_deg"]=json!(roll);
        }
        return Ok(proof);
    }
    let c = stage
        .lighting
        .camera
        .as_ref()
        .ok_or_else(|| "E_STAGE_CAMERA: no authored camera".to_string())?;
    Ok(
        json!({"eye":pos(c.eye),"target":pos(c.target),"fov":c.fov_deg,"near":c.near,
        "far":c.far,"aspect":c.aspect,"lens":"Perspective"}),
    )
}

fn proof(n: u32, shot: &Shot, pose: &motion::Frame, c: Value) -> Value {
    json!({"frame":n,"shot":shot.id,"camera":c,"phase":pose.owner,"key_bow_m":pose.key,
        "key_heading_xy_rad":pose.key_heading,
        "donor_grip_m":pose.donor_grip,"receiver_grip_m":pose.receiver_grip,
        "donor_dominant_wrist_m":pose.donor.wrist_r,
        "receiver_dominant_wrist_m":pose.receiver.wrist_l,
        "donor_gaze":pose.donor.gaze,"receiver_gaze":pose.receiver.gaze})
}

pub fn scene_sample(p: &Project, n: u32) -> Result<(String, Value), String> {
    let shot = shot_at(p, n)?;
    let pose = at(p, n);
    let code = scene::script(p, &pose, shot, n);
    let native_scene = native(&code, n)?;
    Ok((code, proof(n, shot, &pose, view_of(&native_scene)?)))
}

fn frame_path(out: &Path, n: u32) -> PathBuf {
    out.join("frames").join(format!("f{n:05}.png"))
}
fn sidecar(out: &Path, n: u32) -> PathBuf {
    out.join("frames").join(format!("f{n:05}.json"))
}

pub(super) fn dims(bytes: &[u8]) -> Result<(u32, u32), String> {
    if bytes.get(..16) != Some(&b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR"[..]) || bytes.len() < 33 {
        return Err("E_CACHE_PNG: invalid PNG header".into());
    }
    let mut w = [0; 4];
    let mut h = [0; 4];
    w.copy_from_slice(&bytes[16..20]);
    h.copy_from_slice(&bytes[20..24]);
    Ok((u32::from_be_bytes(w), u32::from_be_bytes(h)))
}

fn expected(p: &Project, n: u32, request_key: &str) -> Result<(Scene, Value), String> {
    let shot = shot_at(p, n)?;
    let pose = at(p, n);
    let text = scene::script(p, &pose, shot, n);
    let stage = native(&text, n)?;
    let mut record = proof(n, shot, &pose, view_of(&stage)?);
    record["request_cache_key"] = json!(request_key);
    record["source_cache_key"] = json!(store::checksum(text.as_bytes()));
    Ok((stage, record))
}

fn cached(out: &Path, n: u32, w: u32, h: u32, expected: &Value) -> Result<Option<Value>, String> {
    let Some(meta) = store::get_file(&sidecar(out, n), 16 * 1024)? else {
        return Ok(None);
    };
    let record: Value =
        serde_json::from_slice(&meta).map_err(|e| format!("E_FRAME_META {n}: {e}"))?;
    let mut metadata = record.clone();
    let fields = metadata
        .as_object_mut()
        .ok_or_else(|| format!("E_FRAME_META {n}"))?;
    fields.remove("png_bytes");
    fields.remove("cache_checksum");
    if &metadata != expected {
        return Err(format!("E_CACHE_CHANGED frame {n}: provenance, camera or pose differs from the current request"));
    }
    let Some(png) = store::get_file(&frame_path(out, n), MAX_FRAME_BYTES)? else {
        return Ok(None);
    };
    if record.get("png_bytes").and_then(Value::as_u64) != Some(png.len() as u64)
        || record.get("cache_checksum").and_then(Value::as_str)
            != Some(store::checksum(&png).as_str())
        || dims(&png)? != (w, h)
    {
        return Err(format!(
            "E_CACHE_CHANGED frame {n}: preserve this output and start a new directory"
        ));
    }
    Ok(Some(record))
}

fn render_frame(
    ctx: &mut LitRenderContext,
    p: &Project,
    out: &Path,
    n: u32,
    w: u32,
    h: u32,
    key: &str,
) -> Result<bool, String> {
    let (stage, mut record) = expected(p, n, key)?;
    if cached(out, n, w, h, &record)?.is_some() {
        return Ok(false);
    }
    let opts = LitRenderOptions {
        samples: 1,
        denoise: false,
        ..LitRenderOptions::default()
    };
    let png = render_lit_png_bytes_ctx(ctx, &stage, w as usize, h as usize, 1, true, 0.0, opts)
        .map_err(|e| format!("E_RENDER frame {n}: {e}"))?;
    if dims(&png)? != (w, h) || png.len() > MAX_FRAME_BYTES {
        return Err(format!("E_RENDER_DIMENSIONS: frame {n}"));
    }
    record["png_bytes"] = json!(png.len());
    record["cache_checksum"] = json!(store::checksum(&png));
    store::publish(&frame_path(out, n), &png, true)?;
    store::publish(&sidecar(out, n), &store::json_bytes(&record)?, true)?;
    Ok(true)
}

fn metadata_chain(frames: &[Value]) -> Result<String, String> {
    let mut bytes = Vec::new();
    for record in frames {
        bytes.extend_from_slice(&store::json_bytes(record)?);
    }
    Ok(store::checksum(&bytes))
}

fn packet_frames(p: &Project, out: &Path, w: u32, h: u32, key: &str) -> Result<Vec<Value>, String> {
    (0..p.frame_count)
        .map(|n| {
            let (_, proof) = expected(p, n, key)?;
            cached(out, n, w, h, &proof)?.ok_or_else(|| format!("E_INCOMPLETE frame {n}"))
        })
        .collect()
}

fn packet_summary(p: &Project, out: &Path, w: u32, h: u32, key: &str) -> Result<Value, String> {
    let frames = packet_frames(p, out, w, h, key)?;
    let (audio, cues) = sound::mix(p)?;
    store::publish(&out.join("audio.wav"), &audio, true)?;
    store::publish(&out.join("cues.json"), &store::json_bytes(&cues)?, true)?;
    let summary = json!({"status":"rendered_unreviewed","schema":1,"engine":RASTER_ID,
        "request_cache_key":key,
        "id":p.id,"revision":p.revision,"fps":p.fps,"frame_count":p.frame_count,
        "width":w,"height":h,"frames_cache_key":metadata_chain(&frames)?,
        "audio_cache_key":store::checksum(&audio),"audio_bytes":audio.len(),
        "files":{"frames":"frames/f%05d.png","audio":"audio.wav","cues":"cues.json"},
        "independent_playback_required":true});
    if let Some(player) = sound::playback(p) {
        store::publish(&out.join("review.html"), player.as_bytes(), true)?;
    }
    store::publish(
        &out.join("render.json"),
        &store::json_bytes(&summary)?,
        true,
    )?;
    Ok(summary)
}

pub fn sequence(p: &Project, out: &Path, s: Settings) -> Result<Value, String> {
    p.validate()?;
    if !(64..=960).contains(&s.width)
        || !(64..=960).contains(&s.height)
        || s.through >= p.frame_count
        || !(1..=8).contains(&s.jobs)
    {
        return Err(
            "E_RENDER_SETTINGS: dimensions 64..960, jobs 1..8, stop inside timeline".into(),
        );
    }
    fs::create_dir_all(out).map_err(|e| format!("E_OUTPUT {}: {e}", out.display()))?;
    let request_bytes = store::json_bytes(&request(p, s.width, s.height))?;
    let key = store::checksum(&request_bytes);
    store::publish(&out.join("request.json"), &request_bytes, true)?;
    fs::create_dir_all(out.join("frames")).map_err(|e| format!("E_OUTPUT frames: {e}"))?;
    let next = AtomicU32::new(0);
    let completed = AtomicU32::new(0);
    let reused = AtomicU32::new(0);
    let stop = AtomicBool::new(false);
    let jobs = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(s.jobs as usize);
    std::thread::scope(|threads| {
        let handles: Vec<_> = (0..jobs)
            .map(|_| {
                threads.spawn(|| {
                    let mut ctx = LitRenderContext::default();
                    while !stop.load(Ordering::Relaxed) {
                        let n = next.fetch_add(1, Ordering::Relaxed);
                        if n > s.through {
                            break;
                        }
                        match render_frame(&mut ctx, p, out, n, s.width, s.height, &key) {
                            Ok(new) => {
                                if !new {
                                    reused.fetch_add(1, Ordering::Relaxed);
                                }
                                let count = completed.fetch_add(1, Ordering::Relaxed) + 1;
                                if count % 48 == 0 || count == s.through + 1 {
                                    eprintln!(
                                        "animation: {count}/{} checked frames",
                                        s.through + 1
                                    );
                                }
                            }
                            Err(e) => {
                                stop.store(true, Ordering::Relaxed);
                                return Err(e);
                            }
                        }
                    }
                    Ok(())
                })
            })
            .collect();
        let mut failure = None;
        for worker in handles {
            let result = worker
                .join()
                .unwrap_or_else(|_| Err("E_RENDER_THREAD: worker panicked".into()));
            if let Err(e) = result {
                failure = Some(e);
            }
        }
        failure.map_or(Ok(()), Err)
    })?;
    if s.through + 1 < p.frame_count {
        return Ok(json!({"status":"partial_not_approved","through":s.through,
            "verified_frames":completed.load(Ordering::Relaxed),"reused":reused.load(Ordering::Relaxed),
            "audio_finalized":false,"output":out}));
    }
    Ok(
        json!({"status":"rendered_not_approved","reused":reused.load(Ordering::Relaxed),
        "output":out,"packet":packet_summary(p,out,s.width,s.height,&key)?}),
    )
}

fn length(a: motion::V, b: motion::V) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1]).hypot(a[2] - b[2])
}

fn measured(p: &Project) -> Result<Value, String> {
    let first = at(p, 0);
    let mut previous = first;
    let mut drift = Vec::new();
    let mut max_step: f64 = 0.;
    let mut shared = 0;
    for n in 0..p.frame_count {
        let f = at(p, n);
        let phase = match (f.donor_grip, f.receiver_grip) {
            (Some(a), None) => {
                drift.push(length(a, f.key));
                "donor"
            }
            (Some(a), Some(b)) => {
                shared += 1;
                drift.extend([length(a, f.key), length(b, f.key)]);
                "both"
            }
            (None, Some(b)) => {
                drift.push(length(b, f.key));
                "receiver"
            }
            (None, None) => return Err(format!("E_CONTACT: missing owner frame {n}")),
        };
        let narrative_phase = if n < p.beats.contact {
            "donor"
        } else if n < p.beats.release {
            "both"
        } else {
            "receiver"
        };
        if phase != f.owner || phase != narrative_phase {
            return Err(format!(
                "E_OWNERSHIP: frame {n}, expected {narrative_phase}"
            ));
        }
        if f.donor.ankle_l != first.donor.ankle_l
            || f.donor.ankle_r != first.donor.ankle_r
            || f.receiver.ankle_l != first.receiver.ankle_l
            || f.receiver.ankle_r != first.receiver.ankle_r
        {
            return Err(format!("E_FEET: foot lock breaks at frame {n}"));
        }
        let step = length(f.key, previous.key);
        if !step.is_finite() {
            return Err(format!("E_KEY_NONFINITE: frame {n}"));
        }
        max_step = max_step.max(step);
        previous = f;
    }
    drift.sort_by(f64::total_cmp);
    let index = (drift.len() * 95).div_ceil(100).saturating_sub(1);
    let p95 = drift.get(index).copied().unwrap_or(f64::INFINITY);
    if !p95.is_finite() || p95 > 0.01 || !max_step.is_finite() || max_step > 0.11 {
        return Err(format!(
            "E_CONTACT: held drift p95={p95:.5}m max one-frame key step={max_step:.5}m"
        ));
    }
    Ok(json!({"shared_grip_frames":shared,"held_contact_p95_m":p95,
        "max_key_step_m":max_step,"release":p.beats.release,"feet_stationary":true}))
}

pub fn check_motion(a: &Project, b: &Project) -> Result<Value, String> {
    let mut changed = 0;
    let mut locked = 0;
    for n in 0..a.frame_count {
        if n < a.beats.release || n >= a.beats.rejoin {
            if at(a, n) != at(b, n) {
                return Err(format!("E_POSE_LOCK: frame {n} changed"));
            }
            locked += 1;
        } else if at(a, n) != at(b, n) {
            changed += 1;
        }
    }
    if changed == 0 {
        return Err("E_RETAKE_INVISIBLE: no changed motion sample".into());
    }
    for offset in 0..=motion::RECOVERY_FRAMES {
        if at(a, a.beats.release + offset) != at(b, b.beats.release + offset) {
            return Err(format!(
                "E_RECOVERY_STRETCH: recovery offset {offset} changed in the pause-only take"
            ));
        }
    }
    Ok(
        json!({"changed_pose_samples":changed,"locked_pose_samples":locked,
            "unchanged_recovery_samples_relative_to_release":motion::RECOVERY_FRAMES + 1,
        "ending_interval":[a.ending_start,a.frame_count],
        "base":measured(a)?,"draft":measured(b)?}),
    )
}

fn read_json(path: &Path, max: usize) -> Result<Value, String> {
    let data =
        store::get_file(path, max)?.ok_or_else(|| format!("E_INCOMPLETE {}", path.display()))?;
    serde_json::from_slice(&data).map_err(|e| format!("E_MEDIA_JSON {}: {e}", path.display()))
}

fn validate_packet(p: &Project, out: &Path) -> Result<(u32, u32, Vec<Value>), String> {
    let r = read_json(&out.join("request.json"), 256 * 1024)?;
    let m = read_json(&out.join("render.json"), 32 * 1024)?;
    let size = |key: &str| {
        r[key]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| (64..=960).contains(n))
            .ok_or_else(|| format!("E_MEDIA_CONFIG: {key}"))
    };
    let (w, h) = (size("width")?, size("height")?);
    let key = store::checksum(&store::json_bytes(&r)?);
    if r != request(p, w, h)
        || m["request_cache_key"] != json!(key)
        || m["frame_count"] != json!(p.frame_count)
        || m["status"] != "rendered_unreviewed"
    {
        return Err(format!("E_STALE_MEDIA {}", out.display()));
    }
    let (audio, cues) = sound::mix(p)?;
    if store::get_file(&out.join("audio.wav"), audio.len())?.as_deref() != Some(audio.as_slice())
        || read_json(&out.join("cues.json"), 128 * 1024)? != cues
        || m["audio_cache_key"] != json!(store::checksum(&audio))
    {
        return Err(format!("E_AUDIO_CHANGED {}", out.display()));
    }
    let frames = packet_frames(p, out, w, h, &key)?;
    if m["frames_cache_key"] != json!(metadata_chain(&frames)?) {
        return Err(format!("E_FRAME_SET_CHANGED {}", out.display()));
    }
    Ok((w, h, frames))
}

fn image_bytes(path: &Path) -> Result<Vec<u8>, String> {
    store::get_file(path, MAX_FRAME_BYTES)?
        .ok_or_else(|| format!("E_INCOMPLETE {}", path.display()))
}

fn pcm_locks(a: &Project, b: &Project, aa: &Path, bb: &Path) -> Result<Value, String> {
    let sheet_a = read_json(&aa.join("cues.json"), 128 * 1024)?;
    let sheet_b = read_json(&bb.join("cues.json"), 128 * 1024)?;
    let onset = |sheet: &Value, id: &str| -> Result<usize, String> {
        sheet["cues"]
            .as_array()
            .and_then(|items| items.iter().find(|c| c["id"] == id))
            .and_then(|c| c["onset_sample"].as_u64())
            .and_then(|s| usize::try_from(s).ok())
            .ok_or_else(|| format!("E_AUDIO_TIMING: missing cue {id}"))
    };
    let rate = sheet_a["sample_rate"]
        .as_u64()
        .ok_or("E_AUDIO_TIMING: no rate")?;
    let frame_to_sample =
        |frame: u32| ((u64::from(frame) * rate + u64::from(a.fps) / 2) / u64::from(a.fps)) as usize;
    let release_a = onset(&sheet_a, "release")?;
    let release_b = onset(&sheet_b, "release")?;
    if release_a != frame_to_sample(a.beats.release)
        || release_b != frame_to_sample(b.beats.release)
        || ["room", "contact", "ending"]
            .iter()
            .any(|id| onset(&sheet_a, id) != onset(&sheet_b, id))
    {
        return Err("E_AUDIO_TIMING: a cue moved outside its allowed sample lock".into());
    }
    let upto = 44 + 4 * release_a;
    let from = 44 + 4 * frame_to_sample(a.beats.rejoin);
    let max_len = 44 + 4 * frame_to_sample(a.frame_count);
    let x = store::get_file(&aa.join("audio.wav"), max_len)?.ok_or("E_AUDIO_MISSING base")?;
    let y = store::get_file(&bb.join("audio.wav"), max_len)?.ok_or("E_AUDIO_MISSING draft")?;
    if x.len() != max_len
        || y.len() != max_len
        || x[..upto] != y[..upto]
        || x[from..] != y[from..]
        || x[upto..from] == y[upto..from]
    {
        return Err("E_AUDIO_LOCK: PCM lock differs or no actual changed audio".into());
    }
    Ok(json!({"onset_before":release_a,"onset_after":release_b,
        "delta_samples":release_b-release_a,"byte_identical_locked_pcm":true}))
}

pub fn compare_media(a: &Project, b: &Project, aa: &Path, bb: &Path) -> Result<Value, String> {
    let (aw, ah, ap) = validate_packet(a, aa)?;
    let (bw, bh, bp) = validate_packet(b, bb)?;
    if (aw, ah) != (bw, bh) {
        return Err("E_MEDIA_DIMENSIONS: A/B media settings differ".into());
    }
    let mut changed = 0;
    let mut locked = 0;
    let mut ending = 0;
    for n in 0..a.frame_count {
        let (x, y) = (&ap[n as usize], &bp[n as usize]);
        if x["camera"] != y["camera"] || x["shot"] != y["shot"] {
            return Err(format!("E_MEDIA_CAMERA: evaluated camera changed at {n}"));
        }
        let identical = x["cache_checksum"] == y["cache_checksum"];
        if n < a.beats.release || n >= a.beats.rejoin {
            // Exact byte comparison for locked output, not just the cache checksum.
            if !identical
                || store::get_file(&frame_path(aa, n), MAX_FRAME_BYTES)?
                    != store::get_file(&frame_path(bb, n), MAX_FRAME_BYTES)?
            {
                return Err(format!("E_MEDIA_PIXELS_LOCK: frame {n}"));
            }
            locked += 1;
            if n >= a.ending_start {
                ending += 1;
            }
        } else if !identical {
            let pixels = |path: &Path| -> Result<_, String> {
                let bytes = image_bytes(path)?;
                sculta_tex::png::decode_png(&bytes, u64::from(aw) * u64::from(ah))
                    .map_err(|e| format!("E_MEDIA_DECODE {}: {e}", path.display()))
            };
            if pixels(&frame_path(aa, n))? != pixels(&frame_path(bb, n))? {
                changed += 1;
            }
        }
    }
    if changed == 0 {
        return Err("E_RETAKE_INVISIBLE: no native rendered picture changed".into());
    }
    Ok(
        json!({"frame_count":a.frame_count,"unchanged_camera_frames":a.frame_count,
        "changed_picture_frames":changed,"byte_identical_locked_png":locked,
        "byte_identical_ending_png":ending,"dimensions":[aw,ah],
        "exact_regenerated_pcm_matches_both_exports":true,
        "pcm_retake":pcm_locks(a,b,aa,bb)?,
        "approval":"UNREVIEWED: inspect decoded phone video independently"}),
    )
}
