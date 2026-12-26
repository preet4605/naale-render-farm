/*! Native key-room sound and local, opt-in sequence review.
 * All random state, resonators and reflections belong to individual cues. Moving
 * the key release cannot reseed, phase-shift or re-normalize the room or ending.
 * All synthesis and timing arithmetic is integer-only, including quantization.
 */
use super::project::Project;
use serde_json::{json, Value};

const RATE: u32 = 48_000;
const Q: i32 = 32_768;
const PCM_CEILING: i32 = 30_000;
// Start at the nearest stereo sample frame. Half-sample ties go forward. Converting
// absolute frame numbers, rather than accumulating per-frame duration, avoids drift.
fn sample_at(frame: u32, fps: u32) -> usize {
    ((u64::from(frame) * u64::from(RATE) + u64::from(fps / 2)) / u64::from(fps)) as usize
}
fn ms(millis: usize) -> usize {
    millis * RATE as usize / 1000
}
fn gain(x: i32, g: i32) -> i32 {
    (i64::from(x) * i64::from(g) / i64::from(Q)) as i32
}
fn ramp(distance: usize, length: usize) -> i32 {
    (distance.min(length) * Q as usize / length) as i32
}

struct Noise(u32);
impl Noise {
    fn sample(&mut self) -> i32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 16) as i32 - Q
    }
}
struct Osc {
    phase: u32,
    step: u32,
}
impl Osc {
    fn new(millihz: u32, phase: u32) -> Self {
        let den = u64::from(RATE) * 1000;
        Self {
            phase,
            step: (((u64::from(millihz) << 32) + den / 2) / den) as u32,
        }
    }
    // Correct a piecewise-parabolic sine approximation; absolute amplitude <= Q.
    fn sample(&mut self) -> i32 {
        let x = ((self.phase >> 16) & 32_767) as i32;
        let y = (x * (Q - x)) >> 13;
        let wave = y - (((y * (Q - y)) >> 15) * 23 / 100);
        let value = if self.phase < 0x8000_0000 {
            wave
        } else {
            -wave
        };
        self.phase = self.phase.wrapping_add(self.step);
        value
    }
}
#[derive(Default)]
struct Air {
    low: i32,
    slow: i32,
}
impl Air {
    fn sample(&mut self, noise: i32, divisor: i32) -> i32 {
        self.low += (noise - self.low) / divisor;
        self.slow += (self.low - self.slow) / 210;
        self.low - self.slow
    }
}
// A distant air duct: a shared filtered component and two quieter nonidentical
// wall returns. No project metadata, global random stream or retake state.
fn room(dst: &mut [[i32; 2]]) {
    let (mut x, mut y, mut z) = (Noise(0x2cb1_1aff), Noise(0x21ad_c004), Noise(0x16b3_0071));
    let (mut middle, mut left, mut right) = (Air::default(), Air::default(), Air::default());
    let (mut fan, mut motor, mut drift) = (
        Osc::new(118_100, 0),
        Osc::new(236_470, 0x4400_0000),
        Osc::new(163, 0x2000_0000),
    );
    let len = dst.len();
    for (i, s) in dst.iter_mut().enumerate() {
        let air = middle.sample(x.sample(), 26);
        let bed = gain(air, 5_900 + drift.sample() / 40)
            + gain(fan.sample(), 208)
            + gain(motor.sample(), 75);
        let fade = ramp(i, ms(64)).min(ramp(len - 1 - i, ms(110)));
        s[0] += gain(bed + gain(left.sample(y.sample(), 17), 3_100), fade);
        s[1] += gain(bed + gain(right.sample(z.sample(), 21), 3_450), fade);
    }
}

// start, four inharmonic body modes and a tiny damped slip. The second strike is
// a lighter ring bounce, not a repeat of the entire sound or an imported sample.
fn strike(stem: &mut [i32], release: bool, rebound: bool) {
    let specs = if release {
        [
            (1_087_200, 3_650, 130),
            (2_316_700, 3_220, 93),
            (3_768_700, 1_920, 61),
            (5_946_200, 740, 29),
        ]
    } else {
        [
            (586_800, 2_760, 54),
            (1_532_100, 1_600, 41),
            (2_488_300, 1_220, 25),
            (4_103_400, 470, 14),
        ]
    };
    let phases = [0x1400_0000_u32, 0x2900_0000, 0x4100_0000, 0x0700_0000];
    let mut oscillators = std::array::from_fn::<_, 4, _>(|k| {
        let f = if rebound {
            specs[k].0 + specs[k].0 / 165
        } else {
            specs[k].0
        };
        Osc::new(f, phases[k])
    });
    let mut env = [1_i64 << 26; 4];
    let mut noise_env = 1_i64 << 26;
    let mut noise = Noise(if rebound {
        0x6183_2571
    } else if release {
        0x5a0e_cf15
    } else {
        0x880b_ffee
    });
    let mut contact = Air::default();
    let level = match (release, rebound) {
        (true, true) => 8_500,
        (false, true) => 4_500,
        _ => Q,
    };
    for s in stem {
        let mut value = 0;
        for k in 0..4 {
            let (_, amp, decay) = specs[k];
            let amp = (i64::from(amp) * env[k] >> 26) as i32;
            value += gain(oscillators[k].sample(), amp);
            let tau = ms(decay) as i64;
            env[k] -= (env[k] + tau - 1) / tau;
        }
        let rasp = contact.sample(noise.sample(), if release { 2 } else { 6 });
        let raspgain = ((if release { 3_650 } else { 4_900 }) * noise_env >> 26) as i32;
        value += gain(rasp, raspgain);
        let tau = if release { 200 } else { 460 };
        noise_env -= (noise_env + tau - 1) / tau;
        *s += gain(value, level);
    }
}
fn metal(dst: &mut [[i32; 2]], release: bool) {
    let n = dst.len();
    let mut stem = vec![0; n];
    strike(&mut stem, release, false);
    let rebound = if release { ms(24) } else { ms(11) };
    if rebound < n {
        strike(&mut stem[rebound..], release, true);
    }
    let (lg, rg) = if release {
        (22_500, 28_400)
    } else {
        (27_800, 22_800)
    };
    for (i, s) in dst.iter_mut().enumerate() {
        let tap = |n: usize| if i >= n { stem[i - n] } else { 0 };
        let tail = ramp(n - 1 - i, ms(6));
        s[0] += gain(
            gain(stem[i], lg) + gain(tap(ms(12)), 3_000) + gain(tap(ms(38)), 1_300),
            tail,
        );
        s[1] += gain(
            gain(stem[i], rg) + gain(tap(ms(17)), 3_400) + gain(tap(ms(31)), 1_100),
            tail,
        );
    }
}
// Sleeve settling beside the received key; quiet broadband texture, not a sting.
fn settling(dst: &mut [[i32; 2]]) {
    let (mut noise, mut air) = (Noise(0xc121_6789), Air::default());
    let n = dst.len();
    for (i, s) in dst.iter_mut().enumerate() {
        let pulse = |start: usize, up: usize, down: usize| -> i32 {
            if i < start || i - start >= up + down {
                0
            } else if i - start < up {
                ramp(i - start + 1, up)
            } else {
                ramp(up + down - 1 - (i - start), down)
            }
        };
        let texture = air.sample(noise.sample(), 8);
        let env = pulse(0, ms(32), ms(150)) + pulse(ms(163), ms(13), ms(126)) / 3;
        let foley = gain(gain(texture, env), ramp(n - 1 - i, ms(9)));
        s[0] += gain(foley, 5_400);
        s[1] += gain(foley, 7_700);
    }
}

/// Classic little-endian PCM WAV and its integer, zero-based cue sheet. There is
/// no per-take normalization or limiting that could change otherwise locked PCM.
pub fn mix(p: &Project) -> Result<(Vec<u8>, Value), String> {
    p.validate()?;
    let total = sample_at(p.frame_count, p.fps);
    let mut stereo = vec![[0, 0]; total];
    let mut sheet = Vec::with_capacity(p.audio.len());
    let mut cues: Vec<_> = p.audio.iter().collect();
    cues.sort_by_key(|c| c.frame);
    for cue in cues {
        let start = sample_at(cue.frame, p.fps);
        let end = match cue.kind.as_str() {
            "room" => total,
            "contact" => total.min(start + ms(340)),
            "release" => sample_at(p.beats.rejoin, p.fps).min(start + ms(660)),
            "ending" => total.min(start + ms(330)),
            _ => return Err(format!("E_CUE_KIND: unsupported sound cue {}", cue.kind)),
        };
        let dst = &mut stereo[start..end];
        match cue.kind.as_str() {
            "room" => room(dst),
            "contact" | "release" => metal(dst, cue.kind == "release"),
            "ending" => settling(dst),
            _ => unreachable!(),
        }
        sheet.push(json!({"id":cue.id,"kind":cue.kind,"frame":cue.frame,
            "follows_release":cue.follows_release,"onset_sample":start,"end_sample_exclusive":end}));
    }
    let bytes =
        u32::try_from(total.checked_mul(4).ok_or("E_AUDIO_SIZE")?).map_err(|_| "E_AUDIO_SIZE")?;
    let mut wav = Vec::with_capacity(44 + bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(bytes + 36).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    for v in [1_u16, 2] {
        wav.extend_from_slice(&v.to_le_bytes());
    } // PCM, stereo
    for v in [RATE, RATE * 4] {
        wav.extend_from_slice(&v.to_le_bytes());
    }
    for v in [4_u16, 16] {
        wav.extend_from_slice(&v.to_le_bytes());
    } // block align, bits
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&bytes.to_le_bytes());
    let mut peak = [0, 0];
    for frame in stereo {
        for (ch, v) in frame.into_iter().enumerate() {
            peak[ch] = peak[ch].max(v.abs());
            if peak[ch] > PCM_CEILING {
                return Err("E_AUDIO_HEADROOM: mix exceeds its fixed PCM ceiling".into());
            }
            wav.extend_from_slice(&(v as i16).to_le_bytes());
        }
    }
    Ok((
        wav,
        json!({"schema":1,"sample_rate":RATE,"channels":2,"bits_per_sample":16,
        "encoding":"pcm_s16le","sample_frames":total,"peak_abs_pcm16":peak[0].max(peak[1]),
        "peak_per_channel_pcm16":peak,"clipped_samples":0,"cues":sheet,
        "timebase":"zero-based stereo sample frames; nearest sample, half up; ends exclusive"}),
    ))
}

// This is a review of a local still sequence against its actual PCM clock. No
// project strings become HTML, DOM content, URLs or JavaScript. Only two already
// validated decimal integers are substituted. Nothing autoplays.
pub fn playback(p: &Project) -> Option<String> {
    p.validate().ok()?;
    Some(
        REVIEW
            .replace("__FPS__", &p.fps.to_string())
            .replace("__COUNT__", &p.frame_count.to_string()),
    )
}

const REVIEW: &str = r###"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src 'self' file:; media-src 'self' file:; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'none'; base-uri 'none'; form-action 'none'">
<title>Key room | Local take review</title>
<style>
:root{color-scheme:dark;font:16px system-ui,sans-serif;background:#121516;color:#eee8dc}
body{max-width:60rem;margin:auto;padding:clamp(12px,4vw,48px)}h1{font:500 clamp(1.5rem,5vw,2.8rem) Georgia,serif;margin:.4rem 0 1rem}
.kicker{font-size:.75rem;letter-spacing:.13em;color:#dbc18f;text-transform:uppercase}
#view{background:#060708;display:grid;place-items:center;aspect-ratio:16/9;border:1px solid #33393a;border-radius:5px;overflow:hidden}
#view img{display:block;max-width:100%;max-height:100%;object-fit:contain}
.controls{display:flex;align-items:center;gap:.55rem;flex-wrap:wrap;margin:1rem 0 .55rem}
button{font:inherit;padding:.45rem .72rem;border-radius:4px;background:#262c2c;border:1px solid #505858;color:inherit;cursor:pointer}
button:focus-visible,input:focus-visible{outline:2px solid #e9c98c;outline-offset:3px}button:disabled{opacity:.5}
#play{background:#e9c98c;border-color:#e9c98c;color:#191b19;min-width:5.3em}
input{width:100%;accent-color:#dec28b;margin:.45rem 0}output{margin-left:auto;font: .9rem ui-monospace,monospace}
p,small,label{color:#c6c8c1}.warn{color:#f3ba87}
</style></head><body>
<span class="kicker">Sculta / sequence review</span><h1>The key room</h1>
<div id="view"><img id="first" src="frames/f00000.png" alt="Rendered frame 0"></div>
<div class="controls"><button id="play" type="button">Play</button><button id="back" type="button" aria-label="Previous frame">−1 frame</button><button id="next" type="button" aria-label="Next frame">+1 frame</button><output id="stamp" aria-live="off">Frame 0</output></div>
<label for="scrub">Scrub by frame</label><input id="scrub" type="range" min="0" step="1" value="0">
<p id="status" role="status">Ready. Press Play for the synchronized picture and stereo Foley.</p>
<small>Local frame sequence, not an encoded movie. Keep this page next to the frames folder and audio.wav.</small>
<audio id="audio" preload="metadata" src="audio.wav"></audio><noscript><p>JavaScript is needed for frame playback. You can open individual PNGs and the WAV separately.</p></noscript>
<script>
'use strict';
const fps=__FPS__,count=__COUNT__,last=count-1;
const $=id=>document.getElementById(id),audio=$('audio'),scrub=$('scrub'),play=$('play'),view=$('view'),status=$('status');
const cache=new Map(),look=Math.min(12,Math.max(4,Math.ceil(fps/3)));
let wanted=0,shown=0,raf=0,failure=false,pendingSeek=null;
scrub.max=String(last);
function say(s){status.textContent=s}
function path(n){return 'frames/f'+String(n).padStart(5,'0')+'.png'}
function cancel(){if(raf)cancelAnimationFrame(raf);raf=0}
function fail(message){failure=true;audio.pause();cancel();play.disabled=true;status.classList.add('warn');say(message)}
function loaded(n,im){
  if(n===wanted&&im.complete&&im.naturalWidth&&shown!==n){view.replaceChildren(im);shown=n}
}
function request(n){
  if(cache.has(n))return cache.get(n);
  const im=new Image();im.alt='Rendered frame '+n;im.decoding='async';
  im.onload=()=>loaded(n,im);im.onerror=()=>{if(n===wanted)fail('Missing or unreadable '+path(n)+'. Check the local frame sequence.')};
  cache.set(n,im);im.src=path(n);return im;
}
const initial=$('first');cache.set(0,initial);
initial.onerror=()=>{if(wanted===0)fail('Missing frames/f00000.png. Keep the complete frames folder next to this page.')};
if(initial.complete&&!initial.naturalWidth)initial.onerror();
function draw(n){
  n=Math.min(last,Math.max(0,n));wanted=n;scrub.value=String(n);
  $('stamp').textContent='Frame '+n+' / '+last+' · '+(n/fps).toFixed(2)+' s';
  const active=request(n);loaded(n,active);
  if(active.complete&&!active.naturalWidth){fail('Missing or unreadable '+path(n)+'.');return}
  const ahead=audio.paused?0:look;
  for(const k of cache.keys())if(k<n-1||k>n+ahead+1)cache.delete(k);
  for(let k=n+1;k<=Math.min(last,n+ahead);k++)request(k);
}
function clockFrame(){return audio.ended?last:Math.max(0,Math.min(last,Math.floor(audio.currentTime*fps+1e-7)))}
function tick(){raf=0;const n=clockFrame();if(n!==wanted)draw(n);if(!audio.paused&&!audio.ended&&!failure)raf=requestAnimationFrame(tick)}
function seek(n){
  if(failure)return;
  audio.pause();n=Math.min(last,Math.max(0,n));draw(n);
  if(audio.readyState){audio.currentTime=n/fps;pendingSeek=null}else{pendingSeek=n}
}
audio.addEventListener('loadedmetadata',()=>{if(pendingSeek!==null){audio.currentTime=pendingSeek/fps;pendingSeek=null}});
audio.addEventListener('playing',()=>{cancel();play.textContent='Pause';say('Playing. Audio is the timing reference.');draw(clockFrame());tick()});
audio.addEventListener('pause',()=>{cancel();play.textContent='Play';if(!failure)say('Paused.')});
audio.addEventListener('ended',()=>{cancel();draw(last);play.textContent='Replay';if(!failure)say('End of take.')});
audio.addEventListener('error',()=>fail('Unable to read audio.wav. Keep the original local WAV next to this page.'));
if(audio.error)fail('Unable to read the local audio.wav.');
play.onclick=async()=>{
  if(failure)return;
  if(!audio.paused){audio.pause();return}
  if(audio.ended){seek(0)}
  try{await audio.play()}catch(e){if(!failure)say('Playback did not start. Check the local WAV and press Play to retry.')}
};
scrub.oninput=()=>seek(Number(scrub.value));
$('back').onclick=()=>seek(wanted-1);$('next').onclick=()=>seek(wanted+1);
document.addEventListener('visibilitychange',()=>{if(document.hidden)audio.pause()});
draw(0);
</script></body></html>
"###;

#[cfg(test)]
mod tests {
    use super::*;
    fn baseline() -> Project {
        Project::fixture("A05 mix test")
    }
    fn pcm(wav: &[u8], n: usize, ch: usize) -> i32 {
        let i = 44 + n * 4 + ch * 2;
        i16::from_le_bytes([wav[i], wav[i + 1]]) as i32
    }
    fn cue<'a>(sheet: &'a Value, id: &str) -> &'a Value {
        sheet["cues"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["id"] == id)
            .unwrap()
    }
    #[test]
    fn wav_is_exact_stereo_pcm_and_peak_is_measured_without_clipping() {
        let p = baseline();
        let (w, s) = mix(&p).unwrap();
        assert_eq!(
            (&w[..4], &w[8..16], &w[36..40]),
            (&b"RIFF"[..], &b"WAVEfmt "[..], &b"data"[..])
        );
        let u32at = |i: usize| u32::from_le_bytes(w[i..i + 4].try_into().unwrap());
        let u16at = |i: usize| u16::from_le_bytes(w[i..i + 2].try_into().unwrap());
        assert_eq!(
            (u32at(4), u32at(16), u16at(20), u16at(22)),
            ((w.len() - 8) as u32, 16, 1, 2)
        );
        assert_eq!(
            (u32at(24), u32at(28), u16at(32), u16at(34)),
            (48_000, 192_000, 4, 16)
        );
        assert_eq!((u32at(40), w.len()), (384_000 * 4, 44 + 384_000 * 4));
        let mut peak = [0, 0];
        let mut different = 0;
        for n in 0..384_000 {
            for (ch, pk) in peak.iter_mut().enumerate() {
                *pk = (*pk).max(pcm(&w, n, ch).abs());
            }
            different += usize::from(pcm(&w, n, 0) != pcm(&w, n, 1));
        }
        assert!(different > 350_000);
        assert!(
            peak.iter().all(|v| (3_000..=PCM_CEILING).contains(v)),
            "{peak:?}"
        );
        assert_eq!(s["peak_per_channel_pcm16"], json!(peak));
        assert_eq!(s["clipped_samples"], 0);
        assert_eq!(&w[w.len() - 4..], &[0; 4]);
        let mut reordered = p;
        reordered.audio.reverse();
        assert_eq!(
            mix(&reordered).unwrap(),
            (w, s),
            "no shared cue-order-dependent state"
        );
    }
    #[test]
    fn exact_sample_onsets_and_identical_shifted_release_stem_under_the_locked_room() {
        let p = baseline();
        let q = p.retake(1, 8).unwrap();
        let (a, sa) = mix(&p).unwrap();
        let (b, sb) = mix(&q).unwrap();
        for (id, frame, n) in [
            ("room", 0, 0),
            ("contact", 75, 150_000),
            ("release", 106, 212_000),
            ("ending", 156, 312_000),
        ] {
            assert_eq!(cue(&sa, id)["frame"], frame);
            assert_eq!(cue(&sa, id)["onset_sample"], n);
            if id != "release" {
                assert_eq!(cue(&sa, id), cue(&sb, id));
            }
        }
        assert_eq!(cue(&sb, "release")["onset_sample"], 228_000);
        assert_eq!(&a[..44 + 212_000 * 4], &b[..44 + 212_000 * 4]);
        assert_ne!(
            &a[44 + 212_000 * 4..48 + 212_000 * 4],
            &b[44 + 212_000 * 4..48 + 212_000 * 4]
        );
        assert_eq!(
            &a[44 + (228_000 + ms(660)) * 4..],
            &b[44 + (228_000 + ms(660)) * 4..]
        );
        let mut bed = vec![[0, 0]; 384_000];
        room(&mut bed);
        let mut energy = 0_i64;
        for i in 0..ms(660) {
            for ch in 0..2 {
                let x = pcm(&a, 212_000 + i, ch) - bed[212_000 + i][ch];
                let y = pcm(&b, 228_000 + i, ch) - bed[228_000 + i][ch];
                assert_eq!(x, y);
                energy += i64::from(x) * i64::from(x);
            }
        }
        assert!(energy > 1_000_000_000);
    }
    #[test]
    fn extreme_retake_does_not_spill_reverb_into_rejoin_and_odd_fps_does_not_drift() {
        let mut p = baseline();
        p.fps = 29;
        // Deliberately hand-authored extreme cue, not an allowed pause-only
        // retake: the mixer must still stop it at the requested rejoin.
        let mut q = p.clone();
        q.beats.release = q.beats.rejoin - 1;
        q.audio
            .iter_mut()
            .find(|cue| cue.follows_release)
            .unwrap()
            .frame = q.beats.release;
        let (a, s) = mix(&p).unwrap();
        let (b, t) = mix(&q).unwrap();
        let at = sample_at(p.beats.rejoin, p.fps);
        assert_eq!(cue(&t, "release")["end_sample_exclusive"], at);
        assert_eq!(&a[44 + 4 * at..], &b[44 + 4 * at..]);
        assert_eq!(s["sample_frames"], 317_793);
        assert_eq!(cue(&s, "contact")["onset_sample"], 124_138);
        p.fps = 0;
        assert!(mix(&p).is_err());
    }
    #[test]
    fn review_is_opt_in_local_and_no_user_string_enters_html() {
        let mut p = baseline();
        p.builder = "</script><iframe>builder-marker".into();
        let html = playback(&p).unwrap();
        for s in [
            "const fps=24,count=192",
            "frames/f00000.png",
            "audio.wav",
            "audio.currentTime",
            "requestAnimationFrame",
            "connect-src 'none'",
        ] {
            assert!(html.contains(s), "{s}");
        }
        for s in [
            "builder-marker",
            "__FPS__",
            "__COUNT__",
            "https://",
            "http://",
            "fetch(",
            "autoplay",
        ] {
            assert!(!html.contains(s), "{s}");
        }
        p.frame_count = 0;
        assert!(playback(&p).is_none());
    }
}
