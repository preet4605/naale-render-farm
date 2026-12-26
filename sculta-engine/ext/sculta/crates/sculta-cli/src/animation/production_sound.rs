//! Offline sound for the production key-room pilot. Defaults use paired Flite PCM
//! and Segment data. Locally prepared original dialogue may replace either slot.
//! Runtime Foley and mixing are integer-only; no look-ahead, automatic take normalization,
//! master limiter, or cross-cue random stream can change unrelated samples.
use super::prepared_voice::{AlignedPhone, PreparedVoice};
use super::production_tracks::{Bus,Tracks};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{borrow::Cow, sync::OnceLock};

const RATE: u32 = 48_000;
const NATIVE_RATE: u32 = 16_000;
const HEADROOM: i32 = 31_000;
const KEY_RELEASE_MS: usize = 467;
const UNITY: i32 = 32_768;
const WAV_HEADER: usize = 44;
const VOICE_MANIFEST: &str =
    include_str!("../../../../examples/animation-production/voices/alignment.json");
const VOICE_WAVS: [&[u8]; 2] = [
    include_bytes!("../../../../examples/animation-production/voices/kept_it.wav"),
    include_bytes!("../../../../examples/animation-production/voices/lock_up.wav"),
];
const LINE_IDS: [&str; 2] = ["kept_it", "lock_up"];
const LINE_SPEAKERS: [&str; 2] = ["giver", "receiver"];
const VOICE_GAINS: [[i32; 2]; 2] = [[42_700, 37_900], [20_100, 22_860]];
// Prepared takes use the actor's slight stereo pan and no loudness manipulation.
// At 100%, the near channel is unity; the user can set the same 50–150% clip gain.
const PREPARED_GAINS: [[i32; 2]; 2] = [[32_768, 29_085], [28_815, 32_768]];

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Dialogue {
    pub id: String,
    pub at: u32,
    pub speaker: String,
    #[serde(default = "unity_percent")]
    pub gain_percent: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prepared: Option<PreparedVoice>,
}
const fn unity_percent() -> u16 {
    100
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mouth {
    /// Normalized motion controls; jaw=0 is a closed or sealed mouth.
    pub jaw: f64,
    pub width: f64,
    pub round: f64,
    pub phoneme: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Phone {
    phoneme: String,
    start_sample: usize,
    end_sample_exclusive: usize,
    source_end_seconds: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Voice {
    id: String,
    speaker: String,
    voice: String,
    text: String,
    wav: String,
    source_sample_rate: u32,
    source_sample_frames: usize,
    sample_frames: usize,
    peak_abs_pcm16: i32,
    phones: Vec<Phone>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VoiceManifest {
    schema: u32,
    generator: String,
    timing_source: String,
    sample_rate: u32,
    lines: [Voice; 2],
}

struct VoiceBank {
    source: VoiceManifest,
    pcm: [&'static [u8]; 2],
}

fn le16(buf: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([buf[at], buf[at + 1]])
}
fn le32(buf: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]])
}
fn source_pcm(wav: &[u8]) -> Result<&[u8], String> {
    // The authoring script always writes classic WAVE. Fail on drift in
    // channels, format, dimensions, or RIFF size instead of guessing chunks.
    if wav.len() < WAV_HEADER
        || &wav[..4] != b"RIFF"
        || &wav[8..16] != b"WAVEfmt "
        || &wav[36..40] != b"data"
        || le32(wav, 4) as usize != wav.len() - 8
        || le32(wav, 16) != 16
        || le16(wav, 20) != 1
        || le16(wav, 22) != 1
        || le32(wav, 24) != RATE
        || le32(wav, 28) != RATE * 2
        || le16(wav, 32) != 2
        || le16(wav, 34) != 16
        || le32(wav, 40) as usize != wav.len() - WAV_HEADER
        || (wav.len() - WAV_HEADER) % 2 != 0
    {
        return Err("E_PRODUCTION_VOICE_WAV: expected canonical 48 kHz mono PCM16".into());
    }
    Ok(&wav[WAV_HEADER..])
}

fn read_bank() -> Result<VoiceBank, String> {
    let source: VoiceManifest = serde_json::from_str(VOICE_MANIFEST)
        .map_err(|e| format!("E_PRODUCTION_VOICE_JSON: {e}"))?;
    if source.schema != 1 || source.sample_rate != RATE {
        return Err("E_PRODUCTION_VOICE_SCHEMA: unsupported alignment schema or clock".into());
    }
    let pcm = [source_pcm(VOICE_WAVS[0])?, source_pcm(VOICE_WAVS[1])?];
    for (i, line) in source.lines.iter().enumerate() {
        let actual_peak = pcm[i]
            .chunks_exact(2)
            .map(|b| i32::from(i16::from_le_bytes([b[0], b[1]])).abs())
            .max()
            .unwrap_or(0);
        if line.id != LINE_IDS[i]
            || line.speaker != LINE_SPEAKERS[i]
            || line.wav != format!("{}.wav", line.id)
            || line.source_sample_rate != NATIVE_RATE
            || line.source_sample_frames.checked_mul(3) != Some(line.sample_frames)
            || line.sample_frames != pcm[i].len() / 2
            || line.peak_abs_pcm16 != actual_peak
            || !(4_000..31_000).contains(&actual_peak)
            || line.phones.len() < 6
            || !line.phones.first().is_some_and(|p| p.phoneme == "pau")
            || !line.phones.last().is_some_and(|p| p.phoneme == "pau")
        {
            return Err(format!(
                "E_PRODUCTION_VOICE_ALIGNMENT {}: source and WAV do not agree",
                line.id
            ));
        }
        let mut start = 0;
        let mut seconds = 0.0;
        for (j, phone) in line.phones.iter().enumerate() {
            let native_end = (phone.source_end_seconds * f64::from(NATIVE_RATE)).round() as usize;
            let terminal = j + 1 == line.phones.len();
            let end = if terminal {
                line.sample_frames
            } else {
                native_end.saturating_mul(3)
            };
            if !phone.source_end_seconds.is_finite()
                || phone.source_end_seconds <= seconds
                || phone.start_sample != start
                || phone.end_sample_exclusive != end
                || !(start + 1..=line.sample_frames).contains(&end)
                || viseme(&phone.phoneme, 0.5).is_none()
                || (terminal && native_end.abs_diff(line.source_sample_frames) > 80)
            {
                return Err(format!(
                    "E_PRODUCTION_VOICE_ALIGNMENT {}: invalid source segment {j}",
                    line.id
                ));
            }
            start = end;
            seconds = phone.source_end_seconds;
        }
    }
    Ok(VoiceBank { source, pcm })
}
fn bank() -> Result<&'static VoiceBank, String> {
    static BANK: OnceLock<Result<VoiceBank, String>> = OnceLock::new();
    BANK.get_or_init(read_bank).as_ref().map_err(Clone::clone)
}
fn line_index(id: &str) -> Option<usize> {
    LINE_IDS.iter().position(|name| *name == id)
}

/// Exact embedded PCM span at 48 kHz, including leading/trailing pauses.
/// Validate original prepared bytes on the same path as the actual mix.
pub fn line_span(line: &Dialogue) -> Result<usize, String> {
    let i = valid_role_gain(line)?;
    match &line.prepared {
        Some(prepared) => Ok(prepared_pcm(prepared, stereo_gains(i, line))?.len() / 2),
        None => Ok(bank()?.source.lines[i].sample_frames),
    }
}

fn at_sample(frame: u32, fps: u32) -> usize {
    ((u64::from(frame) * u64::from(RATE) + u64::from(fps / 2)) / u64::from(fps)) as usize
}
fn center_sample(frame: u32, fps: u32) -> Option<usize> {
    let den = u64::from(fps) * 2;
    let numerator = (2 * u64::from(frame) + 1) * u64::from(RATE);
    usize::try_from(numerator.checked_add(den / 2)?.checked_div(den)?).ok()
}
fn ms(millis: usize) -> usize {
    millis * RATE as usize / 1000
}
fn gain(value: i32, q15: i32) -> i32 {
    (i64::from(value) * i64::from(q15) / i64::from(UNITY)) as i32
}
fn ramp(pos: usize, len: usize) -> i32 {
    (pos.min(len) * UNITY as usize / len) as i32
}

type Shape = [f64; 3];
const IDLE: Shape = [0., 0.45, 0.];
const SEALED: Shape = [0., 0.55, 0.];

fn joined(a: Shape, b: Shape, weight: f64) -> Shape {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * weight)
}
fn sealed(phone: &str) -> bool {
    matches!(phone, "pau" | "p" | "b" | "m")
}
fn viseme(phone: &str, pos: f64) -> Option<Shape> {
    // CMU-English phones → independently animated jaw, horizontal spread
    // and lip rounding. Diphthongs change shape inside, not just between phones.
    Some(match phone {
        "pau" => IDLE,
        "p" | "b" | "m" => SEALED,
        "f" | "v" => [0.15, 0.68, 0.04],
        "th" | "dh" => [0.20, 0.68, 0.02],
        "s" | "z" => [0.14, 0.90, 0.03],
        "ch" | "jh" | "sh" | "zh" => [0.20, 0.49, 0.48],
        "t" | "d" | "n" => [0.16, 0.66, 0.05],
        "k" | "g" | "ng" => [0.25, 0.57, 0.04],
        "l" => [0.36, 0.71, 0.06],
        "r" | "er" => [0.36, 0.53, 0.41],
        "hh" => [0.44, 0.63, 0.08],
        "w" => [0.18, 0.34, 0.92],
        "y" => [0.28, 0.81, 0.03],
        "ae" => [0.94, 0.92, 0.02],
        "aa" => [0.91, 0.66, 0.13],
        "ah" | "ax" => [0.75, 0.65, 0.12],
        "eh" => [0.67, 0.84, 0.06],
        "iy" | "ih" => [0.30, 0.89, 0.06],
        "uw" | "uh" => [0.30, 0.36, 0.92],
        "ao" => [0.62, 0.48, 0.75],
        "ay" => joined([0.91, 0.76, 0.06], [0.33, 0.89, 0.06], pos),
        "aw" => joined([0.93, 0.67, 0.09], [0.29, 0.35, 0.90], pos),
        "ey" => joined([0.57, 0.83, 0.05], [0.30, 0.92, 0.03], pos),
        "ow" => joined([0.63, 0.49, 0.66], [0.29, 0.36, 0.94], pos),
        "oy" => joined([0.65, 0.46, 0.69], [0.30, 0.90, 0.06], pos),
        _ => return None,
    })
}
/// Single authoritative acceptance test for both bundled and prepared phonemes.
pub(super) fn supports_phoneme(phone: &str) -> bool {
    viseme(phone, 0.5).is_some()
}
fn mouth_shape(shape: Shape, phoneme: &str) -> Mouth {
    Mouth {
        jaw: shape[0],
        width: shape[1],
        round: shape[2],
        phoneme: phoneme.into(),
    }
}
fn smooth(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}

trait TimelinePhone {
    fn name(&self) -> &str;
    fn start(&self) -> usize;
    fn end(&self) -> usize;
}
impl TimelinePhone for Phone {
    fn name(&self) -> &str {
        &self.phoneme
    }
    fn start(&self) -> usize {
        self.start_sample
    }
    fn end(&self) -> usize {
        self.end_sample_exclusive
    }
}
impl TimelinePhone for AlignedPhone {
    fn name(&self) -> &str {
        &self.phoneme
    }
    fn start(&self) -> usize {
        self.start_sample
    }
    fn end(&self) -> usize {
        self.end_sample_exclusive
    }
}

fn mouth_at(phones: &[impl TimelinePhone], sample: usize) -> Mouth {
    let i = phones.partition_point(|p| p.end() <= sample);
    let Some(p) = phones
        .get(i)
        .filter(|p| (p.start()..p.end()).contains(&sample))
    else {
        return mouth_shape(IDLE, "pau");
    };
    let current = p.name();
    let span = p.end() - p.start();
    let local = sample - p.start();
    let Some(mut shape) = viseme(current, local as f64 / span as f64) else {
        return mouth_shape(IDLE, "pau");
    };
    if !sealed(current) {
        let window = ms(13).min(span / 2);
        let remaining = span - local;
        // Seals stay visibly closed. Other neighbours meet at a blended
        // half-way state; transitions are bounded within the actual segment.
        let adjacent = if local < window {
            i.checked_sub(1)
                .and_then(|j| phones.get(j))
                .map(|q| (q, 1.0, local))
        } else if remaining < window {
            phones.get(i + 1).map(|q| (q, 0.0, remaining))
        } else {
            None
        };
        if let Some((q, phase, distance)) = adjacent {
            let intensity = if sealed(q.name()) { 1.0 } else { 0.5 };
            let w = intensity * (1.0 - smooth(distance as f64 / window as f64));
            shape = joined(shape, viseme(q.name(), phase).unwrap_or(IDLE), w);
        }
    }
    mouth_shape(shape, current)
}

/// Mouth shapes in [giver, receiver] order, sampled at the picture frame's
/// center on the exact same 48 kHz clock as the dialogue mix.
pub fn mouth(lines: &[Dialogue], frame: u32, fps: u32) -> [Mouth; 2] {
    let idle = || mouth_shape(IDLE, "pau");
    let mut poses = [idle(), idle()];
    if !(1..=120).contains(&fps) {
        return poses;
    }
    let (Ok(bank), Some(now)) = (bank(), center_sample(frame, fps)) else {
        return poses;
    };
    for line in lines {
        let Some(i) = line_index(&line.id) else {
            continue;
        };
        if line.speaker != LINE_SPEAKERS[i] || line.at > frame {
            continue;
        }
        if let Some(local) = now.checked_sub(at_sample(line.at, fps)) {
            poses[i] = if let Some(prepared) = &line.prepared {
                // Full validation belongs at project/audio entry points. The
                // frame sampler consumes only bounded metadata, not decoded PCM.
                if local < prepared.sample_frames() {
                    mouth_at(&prepared.alignment().phonemes, local)
                } else {
                    idle()
                }
            } else {
                mouth_at(&bank.source.lines[i].phones, local)
            };
        }
    }
    poses
}

struct Noise(u32);
impl Noise {
    fn next(&mut self) -> i32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 16) as i32 - UNITY
    }
}

#[derive(Default)]
struct Band {
    low: i32,
    slow: i32,
}
impl Band {
    fn next(&mut self, x: i32, attack: i32, drift: i32) -> i32 {
        self.low += (x - self.low) / attack;
        self.slow += (self.low - self.slow) / drift;
        self.low - self.slow
    }
}

struct Osc {
    phase: u32,
    delta: u32,
}
impl Osc {
    fn new(millihz: u32, phase: u32) -> Self {
        let den = u64::from(RATE) * 1000;
        let delta = (((u64::from(millihz) << 32) + den / 2) / den) as u32;
        Self { phase, delta }
    }
    fn next(&mut self) -> i32 {
        // Corrected parabolic oscillator, bounded and reproducible on any CPU.
        let x = ((self.phase >> 16) & 0x7fff) as i32;
        let y = (x * (UNITY - x)) >> 13;
        let v = y - (((y * (UNITY - y)) >> 15) * 23 / 100);
        let sign = if self.phase >> 31 == 0 { 1 } else { -1 };
        self.phase = self.phase.wrapping_add(self.delta);
        sign * v
    }
}

struct Decay {
    level: i64,
    tau: i64,
}
impl Decay {
    fn new(ms_tau: usize) -> Self {
        Self {
            level: 1 << 27,
            tau: ms(ms_tau) as i64,
        }
    }
    fn next(&mut self) -> i32 {
        let v = (self.level >> 12) as i32;
        self.level -= (self.level + self.tau - 1) / self.tau;
        v
    }
}
struct Mode(Osc, Decay, i32);
impl Mode {
    fn new(f: u32, ms_tau: usize, peak: i32, phase: u32) -> Self {
        Self(Osc::new(f, phase), Decay::new(ms_tau), peak)
    }
    fn next(&mut self) -> i32 {
        gain(self.0.next(), gain(self.2, self.1.next()))
    }
}

fn room(dst: &mut [[i32; 2]]) {
    let mut hum = Osc::new(104_400, 0x0800_0000);
    let mut motor = Osc::new(210_300, 0xaa14_0000);
    let mut slow = Osc::new(233, 0x1900_0000);
    let (mut x, mut y, mut z) = (Noise(0x26f8_8cc1), Noise(0x75c9_1877), Noise(0xbe77_5a31));
    let (mut center, mut left, mut right) = (Band::default(), Band::default(), Band::default());
    let n = dst.len();
    for (i, s) in dst.iter_mut().enumerate() {
        let bed = gain(center.next(x.next(), 24, 160), 4_300 + slow.next() / 70)
            + gain(hum.next(), 136)
            + gain(motor.next(), 58);
        let fade = ramp(i, ms(76)).min(ramp(n - 1 - i, ms(190)));
        s[0] += gain(bed + gain(left.next(y.next(), 14, 116), 1_800), fade);
        s[1] += gain(bed + gain(right.next(z.next(), 18, 135), 2_150), fade);
    }
}

fn footfall(dst: &mut [[i32; 2]], frame: u32, index: usize) {
    let mut noise = Noise((frame.wrapping_mul(0x0ee9_af5b) ^ 0x5332_57e3) | 1);
    let mut heel = Mode::new(113_000 + (frame % 17) * 1_100, 36, 2_670, 0x1800_0000);
    let mut floor = Mode::new(289_000 + (frame % 9) * 4_500, 18, 1_360, 0x0a00_0000);
    let (mut strike, mut tread) = (Decay::new(10), Decay::new(15));
    let (mut shoe, mut scuff) = (Band::default(), Band::default());
    let toe_at = ms(23 + frame as usize % 13);
    let level = 28_500 + (frame % 5) as i32 * 720;
    let pan = if index % 2 == 0 {
        [28_900, 23_900]
    } else {
        [24_300, 28_400]
    };
    let n = dst.len();
    for (i, s) in dst.iter_mut().enumerate() {
        let x = noise.next();
        let heel_snap = gain(shoe.next(x, 3, 45), gain(5_500, strike.next()));
        let toe = if i >= toe_at {
            gain(scuff.next(x, 6, 75), gain(2_850, tread.next()))
        } else {
            0
        };
        let dry = heel.next() + floor.next() + heel_snap + toe;
        let mono = gain(gain(dry, level), ramp(n - 1 - i, ms(10)));
        for ch in 0..2 {
            s[ch] += gain(mono, pan[ch]);
        }
    }
}

fn metallic_strike(stem: &mut [i32], opened: bool, echo: bool) {
    let shift = if echo { 12_400 } else { 0 };
    let mut modes = if opened {
        [
            Mode::new(1_078_800 + shift, 99, 2_510, 0x2000_0000),
            Mode::new(2_298_200 + shift, 64, 2_080, 0x3300_0000),
            Mode::new(3_726_500 + shift, 41, 1_120, 0x1100_0000),
            Mode::new(5_354_800 + shift, 20, 510, 0x0900_0000),
        ]
    } else {
        [
            Mode::new(628_900 + shift, 47, 1_410, 0x1800_0000),
            Mode::new(1_476_500 + shift, 28, 1_180, 0x2100_0000),
            Mode::new(2_729_300 + shift, 16, 630, 0x0a00_0000),
            Mode::new(4_416_000 + shift, 9, 230, 0x0400_0000),
        ]
    };
    let (mut dust, mut rasp) = (
        Noise(if echo { 0x3cd4_c0b1 } else { 0x5ce2_498b }),
        Band::default(),
    );
    let mut transient = Decay::new(if opened { 4 } else { 7 });
    let strike_q15 = if echo {
        if opened {
            8_500
        } else {
            6_400
        }
    } else {
        UNITY
    };
    for s in stem {
        let mut dry: i32 = modes.iter_mut().map(Mode::next).sum();
        dry += gain(rasp.next(dust.next(), 3, 49), gain(2_400, transient.next()));
        *s += gain(dry, strike_q15);
    }
}
fn key_metal(dst: &mut [[i32; 2]], opened: bool) {
    let n = dst.len();
    let mut stem = vec![0; n];
    metallic_strike(&mut stem, opened, false);
    let second = ms(if opened { 29 } else { 16 });
    if let Some(tail) = stem.get_mut(second..) {
        metallic_strike(tail, opened, true);
    }
    let pan = if opened {
        [24_300, 29_000]
    } else {
        [27_000, 24_900]
    };
    for (i, s) in dst.iter_mut().enumerate() {
        let tap = |k| i.checked_sub(ms(k)).map_or(0, |j| stem[j]);
        let tail = ramp(n - 1 - i, ms(9));
        s[0] += gain(
            gain(stem[i], pan[0]) + gain(tap(15), 3_100) + gain(tap(37), 740),
            tail,
        );
        s[1] += gain(
            gain(stem[i], pan[1]) + gain(tap(21), 2_900) + gain(tap(42), 670),
            tail,
        );
    }
}

fn foley_cue(id: &str, kind: &str, frame: u32, start: usize, end: usize) -> Value {
    json!({"id":id,"kind":kind,"frame":frame,"onset_sample":start,
        "end_sample_exclusive":end,"follows_release":id=="release"})
}

fn valid_role_gain(line: &Dialogue) -> Result<usize, String> {
    let i = line_index(&line.id)
        .ok_or_else(|| format!("E_PRODUCTION_DIALOGUE_ID: unknown {:?}", line.id))?;
    if line.speaker != LINE_SPEAKERS[i] {
        return Err(format!(
            "E_PRODUCTION_DIALOGUE_ROLE: invalid speaker for {}",
            line.id
        ));
    }
    if !(50..=150).contains(&line.gain_percent) {
        return Err(format!(
            "E_PRODUCTION_DIALOGUE_GAIN: {} must use 50..=150 percent",
            line.id
        ));
    }
    Ok(i)
}

fn stereo_gains(i: usize, line: &Dialogue) -> [i32; 2] {
    let pan = if line.prepared.is_some() {
        PREPARED_GAINS[i]
    } else {
        VOICE_GAINS[i]
    };
    pan.map(|amp| amp * i32::from(line.gain_percent) / 100)
}
fn prepared_pcm(prepared: &PreparedVoice, pan: [i32; 2]) -> Result<Vec<u8>, String> {
    let pcm = prepared.pcm()?;
    if pan
        .into_iter()
        .any(|a| gain(prepared.peak_abs_pcm16(), a) > HEADROOM)
    {
        return Err(
            "E_PREPARED_VOICE_GAIN: clip exceeds fixed headroom before Foley; lower gain".into(),
        );
    }
    Ok(pcm)
}

struct Placement<'a> {
    index: usize,
    arm: &'a Dialogue,
    start: usize,
    end: usize,
    pcm: Cow<'static, [u8]>,
    pan: [i32; 2],
}
fn placements<'a>(
    lines: &'a [Dialogue],
    bank: &VoiceBank,
    fps: u32,
    count: u32,
    total: usize,
) -> Result<Vec<Placement<'a>>, String> {
    let mut result = Vec::with_capacity(lines.len().min(2));
    let mut seen = [false; 2];
    for line in lines {
        let index = valid_role_gain(line)?;
        if line.at >= count || seen[index] {
            return Err(format!(
                "E_PRODUCTION_DIALOGUE_ROLE: invalid placement for {}",
                line.id
            ));
        }
        seen[index] = true;
        let start = at_sample(line.at, fps);
        let pan = stereo_gains(index, line);
        let pcm = if let Some(prepared) = &line.prepared {
            Cow::Owned(prepared_pcm(prepared, pan)?)
        } else {
            Cow::Borrowed(bank.pcm[index])
        };
        let end = start + pcm.len() / 2;
        if end > total {
            return Err(format!(
                "E_PRODUCTION_DIALOGUE_LENGTH: {} ends beyond the take",
                line.id
            ));
        }
        result.push(Placement {
            index,
            arm: line,
            start,
            end,
            pcm,
            pan,
        });
    }
    result.sort_by_key(|p| p.start);
    if result
        .windows(2)
        .any(|window| window[0].end > window[1].start)
    {
        return Err("E_PRODUCTION_DIALOGUE_OVERLAP: pilot lines must not overlap".into());
    }
    Ok(result)
}

fn mix_line(dst: &mut [[i32; 2]], pcm: &[u8], pan: [i32; 2]) {
    for (dst, b) in dst.iter_mut().zip(pcm.chunks_exact(2)) {
        let v = i32::from(i16::from_le_bytes([b[0], b[1]]));
        dst[0] += gain(v, pan[0]);
        dst[1] += gain(v, pan[1]);
    }
}

fn speech_cue(p: &Placement<'_>, voice: &str, text: &str, phones: &[impl TimelinePhone]) -> Value {
    let phonemes: Vec<_> = phones
        .iter()
        .map(|s| {
            json!({"phoneme":s.name(),"start_sample":p.start+s.start(),
                "end_sample_exclusive":p.start+s.end()})
        })
        .collect();
    let span = |head: bool| {
        let mut active = phones.iter().filter(|s| s.name() != "pau");
        if head {
            active.next().map_or(p.start, |s| p.start + s.start())
        } else {
            active.next_back().map_or(p.end, |s| p.start + s.end())
        }
    };
    json!({"id":p.arm.id,"kind":"dialogue","frame":p.arm.at,"speaker":p.arm.speaker,
        "voice":voice,"text":text,"gain_percent":p.arm.gain_percent,"onset_sample":p.start,"end_sample_exclusive":p.end,
        "spoken_onset_sample":span(true),"spoken_end_sample_exclusive":span(false),
        "follows_release":false,"phonemes":phonemes})
}

fn dialogue_cue(p: &Placement<'_>, bundled: &Voice) -> Value {
    let Some(voice) = &p.arm.prepared else {
        return speech_cue(p, &bundled.voice, &bundled.text, &bundled.phones);
    };
    let a = voice.alignment();
    let mut cue = speech_cue(p, "prepared", &a.text, &a.phonemes);
    cue["prepared"] = json!(true);
    cue["provenance"] = json!(a.provenance);
    cue["source_peak_abs_pcm16"] = json!(voice.peak_abs_pcm16());
    cue["alignment_verification"] = json!(
        "supplied source timing; sample bounds and labels checked; not automatically aligned"
    );
    cue
}

fn stereo_pcm(dst: Vec<[i32; 2]>) -> Result<(Vec<u8>, [i32; 2]), String> {
    let bytes = (dst.len() * 4) as u32; // callers' duration is capped at 60 seconds
    let mut wav = Vec::with_capacity(WAV_HEADER + bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(bytes + 36).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    for v in [1_u16, 2] {
        wav.extend_from_slice(&v.to_le_bytes());
    }
    for v in [RATE, RATE * 4] {
        wav.extend_from_slice(&v.to_le_bytes());
    }
    for v in [4_u16, 16] {
        wav.extend_from_slice(&v.to_le_bytes());
    }
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&bytes.to_le_bytes());
    let mut peak = [0, 0];
    for (i, s) in dst.into_iter().enumerate() {
        for ch in 0..2 {
            let v = s[ch];
            peak[ch] = peak[ch].max(v.abs());
            if peak[ch] > HEADROOM {
                return Err(format!(
                    "E_PRODUCTION_AUDIO_HEADROOM: fixed mix exceeded PCM budget at sample {i}"
                ));
            }
            wav.extend_from_slice(&(v as i16).to_le_bytes());
        }
    }
    Ok((wav, peak))
}

/// 48 kHz signed interleaved stereo PCM16 and an absolute sample cue sheet.
/// The release stem cannot spill across rejoin; authored gains stay locked by a retake, so
/// a release retake cannot modify otherwise-locked PCM even when cues overlap.
#[cfg(test)]
pub fn mix(fps:u32,count:u32,contact:u32,release:u32,rejoin:u32,footfalls:&[u32],lines:&[Dialogue])->Result<(Vec<u8>,Value),String>{
    mix_tracks(fps,count,contact,release,rejoin,footfalls,lines,&Tracks::default())
}
fn keyed_foley<F:FnOnce(&mut [[i32;2]])>(tracks:&Tracks,bus:Bus,at:usize,fps:u32,dst:&mut [[i32;2]],write:F){
    if !tracks.changes(bus){write(dst);return;}
    let mut stem=vec![[0,0];dst.len()];write(&mut stem);tracks.apply_to(bus,at,fps,&mut stem);
    for (a,b) in dst.iter_mut().zip(stem){a[0]+=b[0];a[1]+=b[1];}
}
pub fn mix_tracks(
    fps: u32,
    count: u32,
    contact: u32,
    release: u32,
    rejoin: u32,
    footfalls: &[u32],
    lines: &[Dialogue],
    tracks: &Tracks,
) -> Result<(Vec<u8>, Value), String> {
    if !(1..=120).contains(&fps) || count == 0 || count > 60 * fps {
        return Err("E_PRODUCTION_AUDIO_CLOCK: take must fit 60 seconds at 1..=120 fps".into());
    }
    if !(contact < release && release < rejoin && rejoin <= count) {
        return Err(
            "E_PRODUCTION_AUDIO_ANCHORS: contact < release < rejoin <= count required".into(),
        );
    }
    if footfalls.len() > 128 || footfalls.iter().any(|f| *f >= count) {
        return Err("E_PRODUCTION_FOOTFALL: at most 128 ground contacts inside the take".into());
    }
    let mut steps = footfalls.to_vec();
    steps.sort_unstable();
    if steps.windows(2).any(|step| step[0] == step[1]) {
        return Err("E_PRODUCTION_FOOTFALL: duplicate ground contact frame".into());
    }
    tracks.validate(count,fps)?;
    let total = at_sample(count, fps);
    let source = bank()?;
    let dialogue = placements(lines, source, fps, count, total)?;
    let mut stereo = vec![[0, 0]; total];
    let mut cues = Vec::with_capacity(3 + steps.len() + dialogue.len());
    room(&mut stereo);
    tracks.apply_to(Bus::Room,0,fps,&mut stereo);
    cues.push(foley_cue("room", "room", 0, 0, total));

    for (i, frame) in steps.into_iter().enumerate() {
        let start = at_sample(frame, fps);
        let end = total.min(start + ms(188));
        keyed_foley(tracks,Bus::Steps,start,fps,&mut stereo[start..end],|x|footfall(x,frame,i));
        cues.push(foley_cue(
            &format!("footfall_{frame:05}"),
            "footfall",
            frame,
            start,
            end,
        ));
    }
    let at_contact = at_sample(contact, fps);
    let contact_end = total.min(at_contact + ms(238));
    keyed_foley(tracks,Bus::KeyContact,at_contact,fps,&mut stereo[at_contact..contact_end],|x|key_metal(x,false));
    cues.push(foley_cue(
        "contact",
        "key_seat",
        contact,
        at_contact,
        contact_end,
    ));

    let at_release = at_sample(release, fps);
    let release_end = at_sample(rejoin, fps).min(at_release + ms(KEY_RELEASE_MS));
    keyed_foley(tracks,Bus::KeyRelease,at_release,fps,&mut stereo[at_release..release_end],|x|key_metal(x,true));
    cues.push(foley_cue(
        "release",
        "key_release",
        release,
        at_release,
        release_end,
    ));
    for p in &dialogue {
        mix_line(&mut stereo[p.start..p.end], &p.pcm, p.pan);
        cues.push(dialogue_cue(p, &source.source.lines[p.index]));
    }
    tracks.inserts_into(&mut stereo,fps,&mut cues)?;
    cues.sort_by(|a, b| {
        a["onset_sample"]
            .as_u64()
            .cmp(&b["onset_sample"].as_u64())
            .then_with(|| a["id"].as_str().cmp(&b["id"].as_str()))
    });
    let (wav, peaks) = stereo_pcm(stereo)?;
    let prepared = dialogue.iter().any(|p| p.arm.prepared.is_some());
    let (generator, alignment) = if prepared {
        (
            "prepared original dialogue; any unchanged bundled lines are stock Flite",
            "supplied source timing and bundled Segment timing; no automatic alignment",
        )
    } else {
        (
            source.source.generator.as_str(),
            source.source.timing_source.as_str(),
        )
    };
    let mut sheet=json!({
            "schema":1,"sample_rate":RATE,"channels":2,"bits_per_sample":16,"encoding":"pcm_s16le",
            "sample_frames":total,"peak_abs_pcm16":peaks[0].max(peaks[1]),
            "peak_per_channel_pcm16":peaks,"clipped_samples":0,
            "timebase":"integer zero-based stereo sample frames, exclusive ends; nearest sample, half up",
            "mouth_clock":"picture frame center",
            "voice_generator":generator,"voice_alignment":alignment,
            "cues":cues
        });
    if !tracks.is_empty(){ sheet["authored_gain_envelopes"]=json!(tracks.faders); }
    Ok((wav,sheet))
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEPS: [u32; 16] = [
        26, 40, 54, 68, 82, 96, 110, 124, 398, 414, 430, 444, 458, 472, 486, 500,
    ];

    fn authored() -> [Dialogue; 2] {
        std::array::from_fn(|i| Dialogue {
            id: LINE_IDS[i].into(),
            at: [176, 347][i],
            speaker: LINE_SPEAKERS[i].into(),
            gain_percent: 100,
            prepared: None,
        })
    }
    fn cue<'a>(sheet: &'a Value, id: &str) -> &'a Value {
        sheet["cues"]
            .as_array()
            .expect("cue array")
            .iter()
            .find(|c| c["id"] == id)
            .expect("requested cue exists")
    }
    fn sample(wav: &[u8], n: usize, ch: usize) -> i32 {
        i32::from(le16(wav, WAV_HEADER + n * 4 + ch * 2) as i16)
    }
    fn index(wav_sample: usize) -> usize {
        WAV_HEADER + wav_sample * 4
    }

    #[test]
    fn validates_both_real_voice_wavs_and_full_source_segment_alignments() {
        let source = bank().expect("same-source WAV/phone metadata");
        let lengths = [82_800, 96_480];
        let peaks = [17_328, 21_974];
        for (i, line) in source.source.lines.iter().enumerate() {
            assert_eq!(line_span(&authored()[i]).expect("default slot"), lengths[i]);
            assert_eq!(line.sample_frames, lengths[i]);
            assert_eq!(line.peak_abs_pcm16, peaks[i]);
            assert_eq!(line.phones.len(), [14, 16][i]);
            assert_eq!(line.phones[0].start_sample, 0);
            assert_eq!(
                line.phones.last().expect("pause").end_sample_exclusive,
                lengths[i]
            );
            for p in &line.phones {
                let middle = (p.start_sample + p.end_sample_exclusive) / 2;
                assert_eq!(mouth_at(&line.phones, middle).phoneme, p.phoneme);
            }
        }
        let mut unknown = authored()[0].clone();
        unknown.id = "invented".to_owned();
        assert!(line_span(&unknown).is_err());
        assert!(source_pcm(&VOICE_WAVS[0][..42]).is_err());
        let mut wrong_format = VOICE_WAVS[1].to_vec();
        wrong_format[24] = 0;
        assert!(source_pcm(&wrong_format).is_err());
    }

    #[test]
    fn dialogue_cues_match_the_pcm_and_have_comparable_audible_levels() {
        let l = authored();
        let (wav, sheet) = mix(24, 516, 219, 250, 287, &STEPS, &l).expect("authored mix");
        let (foley, _) = mix(24, 516, 219, 250, 287, &STEPS, &[]).expect("Foley only");
        let source = bank().expect("voice assets");
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(
            (le16(&wav, 20), le16(&wav, 22), le32(&wav, 24)),
            (1, 2, RATE)
        );
        assert_eq!(
            (le32(&wav, 28), le16(&wav, 32), le16(&wav, 34)),
            (192_000, 4, 16)
        );
        assert_eq!(wav.len(), index(1_032_000));
        assert_eq!(sheet["clipped_samples"], 0);
        let mut peak = [0, 0];
        for n in 0..1_032_000 {
            for (ch, pk) in peak.iter_mut().enumerate() {
                *pk = (*pk).max(sample(&wav, n, ch).abs());
            }
        }
        assert_eq!(sheet["peak_per_channel_pcm16"], json!(peak));
        assert!(peak.into_iter().all(|v| (12_000..HEADROOM).contains(&v)));

        let mut line_rms = [0., 0.];
        for (i, arm) in l.iter().enumerate() {
            let v = cue(&sheet, &arm.id);
            let first = arm.at as usize * 2000;
            let n = source.source.lines[i].sample_frames;
            assert_eq!(v["onset_sample"], first);
            assert_eq!(v["end_sample_exclusive"], first + n);
            assert_eq!(v["spoken_onset_sample"], first + [8487, 9354][i]);
            assert_eq!(v["speaker"], arm.speaker);
            let phones = v["phonemes"].as_array().expect("phone array");
            assert_eq!(phones[0]["start_sample"], first);
            assert_eq!(phones[phones.len() - 1]["end_sample_exclusive"], first + n);
            let mut sum = 0_i64;
            for (j, bytes) in source.pcm[i].chunks_exact(2).enumerate() {
                let orig = i32::from(i16::from_le_bytes([bytes[0], bytes[1]]));
                for ch in 0..2 {
                    let audible = sample(&wav, first + j, ch) - sample(&foley, first + j, ch);
                    assert_eq!(audible, gain(orig, VOICE_GAINS[i][ch]));
                    sum += i64::from(audible) * i64::from(audible);
                }
            }
            line_rms[i] = (sum as f64 / (2 * n) as f64).sqrt();
        }
        assert!(
            line_rms.iter().all(|rms| (2400.0..3500.0).contains(rms)),
            "{line_rms:?}"
        );
        assert!((line_rms[0] - line_rms[1]).abs() < 800.);
    }

    #[test]
    fn lips_have_sealed_thin_wide_open_and_rounded_shapes_in_correct_spoken_order() {
        let l = authored();
        let mut seen = [false; 5];
        for (i, arm) in l.iter().enumerate() {
            let frames = (arm.at..arm.at + 49).map(|f| mouth(&l, f, 24));
            let mut changed = 0;
            for [giver, receiver] in frames {
                let (active, inactive) = if i == 0 {
                    (giver, receiver)
                } else {
                    (receiver, giver)
                };
                assert_eq!(inactive, mouth_shape(IDLE, "pau"));
                assert!([active.jaw, active.width, active.round]
                    .into_iter()
                    .all(|v| (0.0..=1.0).contains(&v)));
                changed += usize::from(active.jaw > 0.0);
                seen[0] |= active.jaw == 0.0 && active.phoneme == "p";
                seen[1] |= (0.05..0.24).contains(&active.jaw) && active.phoneme == "t";
                seen[2] |= active.width > 0.83;
                seen[3] |= active.jaw > 0.86;
                seen[4] |= active.round > 0.80 && active.phoneme == "uw";
            }
            assert!(changed >= 24, "too few moving speech frames for {}", arm.id);
        }
        assert!(seen.into_iter().all(|x| x), "{seen:?}");
        assert_eq!(
            mouth(&l, 176, 24),
            [mouth_shape(IDLE, "pau"), mouth_shape(IDLE, "pau")]
        );
        assert_eq!(
            mouth(&l, 408, 24),
            [mouth_shape(IDLE, "pau"), mouth_shape(IDLE, "pau")]
        );
    }

    #[test]
    fn physical_steps_are_audible_at_their_exact_supplied_samples() {
        let l = authored();
        let (with, sheet) = mix(24, 516, 219, 250, 287, &STEPS, &l).expect("with ground events");
        let (without, _) = mix(24, 516, 219, 250, 287, &[], &l).expect("control mix");
        let cues = sheet["cues"].as_array().expect("cue array");
        assert_eq!(
            cues.iter().filter(|c| c["kind"] == "footfall").count(),
            STEPS.len()
        );
        for frame in STEPS {
            let at = 2000 * frame as usize;
            let c = cue(&sheet, &format!("footfall_{frame:05}"));
            assert_eq!(c["frame"], frame);
            assert_eq!(c["onset_sample"], at);
            assert_eq!(
                &with[index(at - 1)..index(at)],
                &without[index(at - 1)..index(at)]
            );
            assert_ne!(
                &with[index(at)..index(at + 1)],
                &without[index(at)..index(at + 1)]
            );
            let first_ms = (at..at + 48)
                .map(|n| (sample(&with, n, 0) - sample(&without, n, 0)).abs())
                .max()
                .expect("impact window");
            assert!(first_ms > 1_000);
        }
    }

    #[test]
    fn eight_frames_shift_only_the_release_stem_with_exact_audio_lock() {
        let l = authored();
        let (a, sa) = mix(24, 516, 219, 250, 287, &STEPS, &l).expect("baseline");
        let (b, sb) = mix(24, 516, 219, 258, 287, &STEPS, &l).expect("scoped retake");
        let start = 500_000;
        let shift = 16_000;
        let tail = ms(KEY_RELEASE_MS);
        assert_eq!(cue(&sa, "release")["onset_sample"], start);
        assert_eq!(cue(&sb, "release")["onset_sample"], start + shift);
        assert_eq!(&a[..index(start)], &b[..index(start)]);
        assert_eq!(
            &a[index(start + shift + tail)..],
            &b[index(start + shift + tail)..]
        );
        assert_eq!(&a[index(287 * 2000)..], &b[index(287 * 2000)..]);
        for v in sa["cues"].as_array().expect("cue array") {
            let id = v["id"].as_str().expect("cue id");
            if id != "release" {
                assert_eq!(v, cue(&sb, id));
            }
        }
        let mut release = vec![[0, 0]; tail];
        key_metal(&mut release, true);
        let mut audible_samples = 0;
        for n in start..start + shift + tail {
            for ch in 0..2 {
                let before = release.get(n - start).map_or(0, |s| s[ch]);
                let after = n
                    .checked_sub(start + shift)
                    .and_then(|j| release.get(j))
                    .map_or(0, |s| s[ch]);
                let observed = sample(&a, n, ch) - sample(&b, n, ch);
                assert_eq!(observed, before - after);
                audible_samples += usize::from(observed.abs() > 700);
            }
        }
        assert!(audible_samples > 1_000);
    }

    #[test]
    fn validations_and_near_rejoin_retake_preserve_locked_tail() {
        let l = authored();
        let (a, _) = mix(24, 516, 219, 250, 287, &[], &l).expect("valid base");
        let (b, sb) = mix(24, 516, 219, 286, 287, &[], &l).expect("one-frame tail");
        assert_eq!(cue(&sb, "release")["end_sample_exclusive"], 574_000);
        assert_eq!(&a[index(574_000)..], &b[index(574_000)..]);
        // Explicit gain is part of an authoring draft, never an automatic take renormalization.
        let mut lowered = l.clone();
        lowered[0].gain_percent = 50;
        let (quiet, cues) = mix(24, 516, 219, 250, 287, &[], &lowered).unwrap();
        let from = WAV_HEADER + 176 * 2000 * 4;
        let to = from + 82_800 * 4;
        assert_eq!(&quiet[..from], &a[..from]);
        assert_ne!(&quiet[from..to], &a[from..to]);
        assert_eq!(&quiet[to..], &a[to..]);
        assert_eq!(
            cues["cues"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["id"] == "kept_it")
                .unwrap()["gain_percent"],
            50
        );
        lowered[0].gain_percent = 151;
        assert!(mix(24, 516, 219, 250, 287, &[], &lowered).is_err());
        assert!(mix(0, 516, 219, 250, 287, &[], &l).is_err());
        assert!(mix(24, 516, 250, 219, 287, &[], &l).is_err());
        assert!(mix(24, 516, 219, 250, 287, &[398, 398], &l).is_err());
        assert!(mix(24, 516, 219, 250, 287, &[516], &l).is_err());
        let mut wrong = l.clone();
        wrong[1].speaker = "giver".into();
        assert!(mix(24, 516, 219, 250, 287, &[], &wrong).is_err());
        wrong[1].speaker = "receiver".into();
        wrong[1].at = 177;
        assert!(mix(24, 516, 219, 250, 287, &[], &wrong).is_err());
        wrong[1].at = 480;
        assert!(mix(24, 516, 219, 250, 287, &[], &wrong).is_err());
    }
    const ALTERNATE_PCM: &[u8] =
        include_bytes!("../../../../examples/animation-production/voices/fixtures/spare_key.wav");
    const ALTERNATE_ALIGNMENT: &str = include_str!(
        "../../../../examples/animation-production/voices/fixtures/spare_key.alignment.json"
    );

    fn alternate(wav: &[u8]) -> PreparedVoice {
        let timing = serde_json::from_str(ALTERNATE_ALIGNMENT).expect("alternate source timing");
        super::super::prepared_voice::prepare(wav, &timing).expect("prepared original voice")
    }

    #[test]
    fn prepared_voice_changes_only_its_slot_audio_and_controls_the_same_mouth() {
        let original = authored();
        let (old, old_cues) = mix(24, 516, 219, 250, 287, &STEPS, &original).expect("baseline");
        let foley = mix(24, 516, 219, 250, 287, &STEPS, &[]).expect("Foley");
        let mut edited = original.clone();
        let record = alternate(ALTERNATE_PCM);
        let clean = record.pcm().expect("imported PCM");
        edited[0].prepared = Some(record);
        assert_eq!(line_span(&edited[0]).expect("new"), 67_920);
        assert_eq!(line_span(&edited[1]).expect("unchanged"), 96_480);
        let (new, new_cues) = mix(24, 516, 219, 250, 287, &STEPS, &edited).expect("prepared mix");
        assert_eq!(new.len(), old.len());
        let start = 352_000;
        let last_old_sample = start + 82_800;
        assert_eq!(&new[..index(start)], &old[..index(start)]);
        assert_eq!(
            &new[index(last_old_sample)..],
            &old[index(last_old_sample)..]
        );
        assert_ne!(
            &new[index(start)..index(last_old_sample)],
            &old[index(start)..index(last_old_sample)]
        );
        assert_eq!(
            &new[index(start + 67_920)..index(last_old_sample)],
            &foley.0[index(start + 67_920)..index(last_old_sample)]
        );
        for (n, s) in clean.chunks_exact(2).enumerate() {
            let input = i32::from(i16::from_le_bytes([s[0], s[1]]));
            for ch in 0..2 {
                assert_eq!(
                    sample(&new, start + n, ch) - sample(&foley.0, start + n, ch),
                    gain(input, PREPARED_GAINS[0][ch])
                );
            }
        }
        let c = cue(&new_cues, "kept_it");
        assert_eq!(c["text"], "Take the spare key.");
        assert_eq!(c["voice"], "prepared");
        assert_eq!(c["provenance"]["source"], "original_synthesis");
        assert_eq!(c["onset_sample"], start);
        assert_eq!(c["end_sample_exclusive"], start + 67_920);
        assert_eq!(c["spoken_onset_sample"], start + 10_689);
        assert_eq!(c["phonemes"].as_array().expect("phone list").len(), 13);
        for before in old_cues["cues"].as_array().expect("cue list") {
            let id = before["id"].as_str().expect("cue id");
            if id != "kept_it" {
                assert_eq!(before, cue(&new_cues, id));
            }
        }
        assert_eq!(mouth(&original, 182, 24)[0].phoneme, "ay");
        assert_eq!(mouth(&edited, 182, 24)[0].phoneme, "t");
        assert_eq!(mouth(&edited, 194, 24)[0].phoneme, "p");
        assert_eq!(mouth(&edited, 194, 24)[0].jaw, 0.0);
        for n in 0..516 {
            assert_eq!(mouth(&original, n, 24)[1], mouth(&edited, n, 24)[1]);
        }
        let (retake, retake_cues) =
            mix(24, 516, 219, 258, 287, &STEPS, &edited).expect("prepared retake");
        assert_eq!(cue(&retake_cues, "kept_it"), c);
        assert_eq!(&retake[..index(500_000)], &new[..index(500_000)]);
        assert_eq!(&retake[index(574_000)..], &new[index(574_000)..]);
        assert_ne!(cue(&retake_cues, "release"), cue(&new_cues, "release"));
    }

    #[test]
    fn omitted_prepared_data_retains_the_sealed_default_document_shape() {
        let l = authored();
        let old = r#"[{"id":"kept_it","at":176,"speaker":"giver","gain_percent":100},{"id":"lock_up","at":347,"speaker":"receiver","gain_percent":100}]"#;
        assert_eq!(serde_json::to_string(&l).expect("default"), old);
        let reads: [Dialogue; 2] = serde_json::from_str(old).expect("sealed defaults");
        assert_eq!(reads, l);
    }

    #[test]
    fn prepared_dialogue_rejects_overlap_and_over_budget_samples_without_a_limiter() {
        let mut lines = authored();
        lines[0].prepared = Some(alternate(ALTERNATE_PCM));
        lines[1].at = 180;
        assert!(mix(24, 516, 219, 250, 287, &[], &lines)
            .expect_err("overlap fails")
            .contains("DIALOGUE_OVERLAP"));

        let mut louder = ALTERNATE_PCM.to_vec();
        louder[44..46].copy_from_slice(&28_000_i16.to_le_bytes());
        lines[0].prepared = Some(alternate(&louder));
        lines[0].gain_percent = 150;
        assert!(line_span(&lines[0])
            .expect_err("prepared gain ceiling")
            .contains("VOICE_GAIN"));

        lines[0].gain_percent = 100;
        lines[0].at = 219;
        let (foley, _) = mix(24, 516, 219, 250, 287, &[], &[]).expect("control");
        let at = 438_000;
        let local = (0..1000)
            .max_by_key(|i| sample(&foley, at + i, 0).abs())
            .expect("metal impact window");
        let sign = sample(&foley, at + local, 0).signum() as i16;
        let offset = 44 + local * 2;
        louder[offset..offset + 2].copy_from_slice(&(sign * 30_980).to_le_bytes());
        lines[0].prepared = Some(alternate(&louder));
        assert!(
            line_span(&lines[0]).is_ok(),
            "standalone clip is within budget"
        );
        assert!(mix(24, 516, 219, 250, 287, &[], &lines[..1])
            .expect_err("sum would exceed the cap")
            .contains("AUDIO_HEADROOM"));
    }
}
