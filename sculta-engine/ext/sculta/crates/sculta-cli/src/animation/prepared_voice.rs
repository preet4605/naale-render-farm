//! Local import for a prepared voice performance, not a speech generator or aligner.
//! Keep only bounded canonical PCM and explicit operator-supplied provenance/timing.
//! Never persist source paths, ancillary WAV chunks, URLs, or library selections.
use super::production_sound::supports_phoneme;
use serde::{Deserialize, Serialize};

const SAMPLE_RATE: u32 = 48_000;
const MIN_SAMPLES: usize = 2_400; // 50 ms
pub const MAX_LINE_SAMPLES: usize = 216_000; // 4.5 seconds
const MAX_PCM_BYTES: usize = MAX_LINE_SAMPLES * 2;
const MAX_AUX_BYTES: usize = 16_384;
pub const MAX_WAV_BYTES: usize = MAX_PCM_BYTES + MAX_AUX_BYTES + 44;
pub const MAX_ALIGNMENT_BYTES: usize = 64 * 1024;
const MAX_PHONEMES: usize = 256;
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceSource {
    OwnRecording,
    ConsentedRecording,
    OriginalSynthesis,
}

/// The author attests to provenance and permission; the engine cannot verify identity or rights.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoiceProvenance {
    pub source: VoiceSource,
    pub label: String,
    pub rights_confirmed: bool,
    pub alignment_source: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AlignedPhone {
    pub phoneme: String,
    pub start_sample: usize,
    pub end_sample_exclusive: usize,
}

/// Source-derived or manually prepared half-open sample spans on the input WAV's 48 kHz clock.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedAlignment {
    pub schema: u32,
    pub text: String,
    pub provenance: VoiceProvenance,
    pub phonemes: Vec<AlignedPhone>,
}

/// Opaque, pathless project data. Even hand-edited JSON must pass full validation.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedVoice {
    schema: u32,
    sample_rate: u32,
    sample_frames: usize,
    peak_abs_pcm16: i32,
    pcm_base64: String,
    alignment: PreparedAlignment,
}
impl std::fmt::Debug for PreparedVoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreparedVoice")
            .field("sample_frames", &self.sample_frames)
            .field("peak_abs_pcm16", &self.peak_abs_pcm16)
            .field("phoneme_count", &self.alignment.phonemes.len())
            .finish_non_exhaustive()
    }
}
impl PreparedVoice {
    pub fn alignment(&self) -> &PreparedAlignment {
        &self.alignment
    }
    pub fn sample_frames(&self) -> usize {
        self.sample_frames
    }
    pub fn peak_abs_pcm16(&self) -> i32 {
        self.peak_abs_pcm16
    }
    pub(super) fn pcm(&self) -> Result<Vec<u8>, String> {
        if self.schema != 1 || self.sample_rate != SAMPLE_RATE {
            return Err("E_PREPARED_VOICE_CLOCK: expected schema 1 and 48000 Hz".into());
        }
        validate_alignment(&self.alignment, self.sample_frames)?;
        let decoded = decode(&self.pcm_base64, self.sample_frames * 2)?;
        let actual_peak = check_pcm(&decoded, &self.alignment)?;
        if actual_peak != self.peak_abs_pcm16 {
            return Err("E_PREPARED_VOICE_PCM: measured peak no longer matches the record".into());
        }
        Ok(decoded)
    }
}

fn printable(s: &str, byte_limit: usize) -> bool {
    !s.trim().is_empty()
        && s.len() <= byte_limit
        && !s.chars().any(|c| {
            c.is_control()
                || matches!(c, '\u{2028}' | '\u{2029}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

fn validate_alignment(a: &PreparedAlignment, n: usize) -> Result<(), String> {
    if !(MIN_SAMPLES..=MAX_LINE_SAMPLES).contains(&n) {
        return Err(
            "E_PREPARED_VOICE_DURATION: supported length is 2400..=216000 samples (50 ms–4.5 s)"
                .into(),
        );
    }
    if a.schema != 1 || !printable(&a.text, 256) {
        return Err("E_PREPARED_VOICE_ALIGNMENT: use schema 1 and printable nonblank text (up to 256 bytes)".into());
    }
    if !a.provenance.rights_confirmed
        || !printable(&a.provenance.label, 192)
        || !printable(&a.provenance.alignment_source, 192)
    {
        return Err("E_PREPARED_VOICE_PROVENANCE: explicit source, rights confirmation, source label, and timing provenance required".into());
    }
    if a.phonemes.is_empty() || a.phonemes.len() > MAX_PHONEMES {
        return Err("E_PREPARED_VOICE_ALIGNMENT: expected 1..=256 source phoneme spans".into());
    }
    let mut start = 0;
    let mut active = false;
    for (i, p) in a.phonemes.iter().enumerate() {
        if p.start_sample != start || p.end_sample_exclusive <= start || p.end_sample_exclusive > n
        {
            return Err(format!(
                "E_PREPARED_VOICE_ALIGNMENT: phoneme {i} must be positive, contiguous, and inside the exact PCM span"
            ));
        }
        if !supports_phoneme(&p.phoneme) {
            return Err(format!(
                "E_PREPARED_VOICE_PHONEME: phoneme {i} is not in the supported lowercase CMU English set"
            ));
        }
        active |= p.phoneme != "pau";
        start = p.end_sample_exclusive;
    }
    if !active || start != n {
        return Err("E_PREPARED_VOICE_ALIGNMENT: include speech and cover the exact sample duration, including pauses".into());
    }
    Ok(())
}

fn le_u16(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn le_u32(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

pub(super) fn wav_pcm(wav: &[u8]) -> Result<&[u8], String> {
    if wav.len() > MAX_WAV_BYTES {
        return Err("E_PREPARED_VOICE_WAV_SIZE: input exceeds the bounded WAV import size".into());
    }
    if wav.len() < 44
        || &wav[..4] != b"RIFF"
        || &wav[8..12] != b"WAVE"
        || le_u32(wav, 4) as usize != wav.len() - 8
    {
        return Err("E_PREPARED_VOICE_WAV: expected a complete little-endian RIFF/WAVE".into());
    }
    let mut pos = 12;
    let mut fmt = false;
    let mut pcm = None;
    let mut chunks = 0;
    let mut aux = 0;
    while pos < wav.len() {
        chunks += 1;
        if chunks > 64 {
            return Err("E_PREPARED_VOICE_WAV: too many WAV chunks".into());
        }
        let header = wav
            .get(pos..pos + 8)
            .ok_or("E_PREPARED_VOICE_WAV: truncated chunk header")?;
        let len = le_u32(header, 4) as usize;
        let start = pos + 8;
        let end = start
            .checked_add(len)
            .filter(|end| *end <= wav.len())
            .ok_or("E_PREPARED_VOICE_WAV: truncated or oversized chunk")?;
        // RIFF chunk sizes exclude their word-alignment pad.
        let after = end + len % 2;
        if after > wav.len() {
            return Err("E_PREPARED_VOICE_WAV: missing chunk padding".into());
        }
        let body = &wav[start..end];
        match &header[..4] {
            b"fmt " => {
                if fmt || pcm.is_some() {
                    return Err(
                        "E_PREPARED_VOICE_WAV: duplicate or out-of-order format chunk".into(),
                    );
                }
                if !(len == 16 || len == 18 && le_u16(body, 16) == 0)
                    || le_u16(body, 0) != 1
                    || le_u16(body, 2) != 1
                    || le_u32(body, 4) != SAMPLE_RATE
                    || le_u32(body, 8) != SAMPLE_RATE * 2
                    || le_u16(body, 12) != 2
                    || le_u16(body, 14) != 16
                {
                    return Err("E_PREPARED_VOICE_WAV_FORMAT: expected mono PCM16 at 48000 Hz, without compression or resampling".into());
                }
                fmt = true;
            }
            b"data" => {
                if !fmt || pcm.is_some() {
                    return Err(
                        "E_PREPARED_VOICE_WAV: expected exactly one data chunk after format".into(),
                    );
                }
                if len % 2 != 0 || !(MIN_SAMPLES * 2..=MAX_PCM_BYTES).contains(&len) {
                    return Err(
                        "E_PREPARED_VOICE_DURATION: incomplete sample or PCM outside 50 ms–4.5 s"
                            .into(),
                    );
                }
                pcm = Some(body);
            }
            _ => {
                // Do not interpret or retain tags, embedded metadata or paths.
                aux += after - pos;
                if aux > MAX_AUX_BYTES {
                    return Err("E_PREPARED_VOICE_WAV_SIZE: ancillary chunks exceed 16 KiB".into());
                }
            }
        }
        pos = after;
    }
    pcm.ok_or("E_PREPARED_VOICE_WAV: missing PCM data".into())
}

pub(super) fn encode(pcm: &[u8]) -> String {
    let mut out = String::with_capacity(pcm.len().div_ceil(3) * 4);
    for chunk in pcm.chunks(3) {
        let a = chunk[0];
        let b = chunk.get(1).copied().unwrap_or(0);
        let c = chunk.get(2).copied().unwrap_or(0);
        out.push(char::from(ALPHABET[usize::from(a >> 2)]));
        out.push(char::from(ALPHABET[usize::from((a & 3) << 4 | b >> 4)]));
        out.push(if chunk.len() > 1 {
            char::from(ALPHABET[usize::from((b & 15) << 2 | c >> 6)])
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            char::from(ALPHABET[usize::from(c & 63)])
        } else {
            '='
        });
    }
    out
}

fn sextet(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}
pub(super) fn decode(encoded: &str, len: usize) -> Result<Vec<u8>, String> {
    const BAD: &str =
        "E_PREPARED_VOICE_PCM: PCM must be canonical base64 with the exact sample length";
    if len > MAX_PCM_BYTES || encoded.len() != len.div_ceil(3) * 4 {
        return Err(BAD.into());
    }
    let mut out = Vec::with_capacity(len);
    for c in encoded.as_bytes().chunks_exact(4) {
        let a = sextet(c[0]).ok_or(BAD)?;
        let b = sextet(c[1]).ok_or(BAD)?;
        let remaining = len - out.len();
        out.push(a << 2 | b >> 4);
        if remaining == 1 {
            if c[2] != b'=' || c[3] != b'=' || b & 15 != 0 {
                return Err(BAD.into());
            }
        } else {
            let x = sextet(c[2]).ok_or(BAD)?;
            out.push(b << 4 | x >> 2);
            if remaining == 2 {
                if c[3] != b'=' || x & 3 != 0 {
                    return Err(BAD.into());
                }
            } else {
                let y = sextet(c[3]).ok_or(BAD)?;
                out.push(x << 6 | y);
            }
        }
    }
    Ok(out)
}

fn check_pcm(pcm: &[u8], alignment: &PreparedAlignment) -> Result<i32, String> {
    let mut peak = 0;
    for sample in pcm.chunks_exact(2) {
        let v = i16::from_le_bytes([sample[0], sample[1]]);
        if v == i16::MIN || v == i16::MAX {
            return Err("E_PREPARED_VOICE_SOURCE_CLIP: input has a full-scale sample; use a clean source recording".into());
        }
        peak = peak.max(i32::from(v).abs());
    }
    let voiced_pcm = alignment
        .phonemes
        .iter()
        .filter(|p| p.phoneme != "pau")
        .flat_map(|p| pcm[p.start_sample * 2..p.end_sample_exclusive * 2].chunks_exact(2));
    if !voiced_pcm
        .into_iter()
        .any(|s| i32::from(i16::from_le_bytes([s[0], s[1]])).abs() >= 64)
    {
        return Err(
            "E_PREPARED_VOICE_SILENCE: no discernible PCM in the supplied non-pause ranges".into(),
        );
    }
    Ok(peak)
}

/// Prepare already-recorded/generated original speech and its explicit alignment.
/// Timing bounds and supported phonemes are checked, not the transcript, identity,
/// recording rights, or linguistic accuracy of the provided phoneme sequence.
pub fn prepare(wav: &[u8], alignment: &PreparedAlignment) -> Result<PreparedVoice, String> {
    let pcm = wav_pcm(wav)?;
    let sample_frames = pcm.len() / 2;
    validate_alignment(alignment, sample_frames)?;
    let peak_abs_pcm16 = check_pcm(pcm, alignment)?;
    Ok(PreparedVoice {
        schema: 1,
        sample_rate: SAMPLE_RATE,
        sample_frames,
        peak_abs_pcm16,
        pcm_base64: encode(pcm),
        alignment: alignment.clone(),
    })
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in super::super) const TEST_VOICE: &[u8] =
        include_bytes!("../../../../examples/animation-production/voices/fixtures/spare_key.wav");
    pub(super) const TEST_ALIGNMENT: &str = include_str!(
        "../../../../examples/animation-production/voices/fixtures/spare_key.alignment.json"
    );

    fn actual_alignment() -> PreparedAlignment {
        serde_json::from_str(TEST_ALIGNMENT).expect("source-derived fixture")
    }

    #[test]
    fn original_pcm_and_alignment_roundtrip_without_external_paths() {
        let a = actual_alignment();
        let original = wav_pcm(TEST_VOICE).expect("original test PCM");
        let made = prepare(TEST_VOICE, &a).expect("validated source");
        assert_eq!(made.sample_frames(), original.len() / 2);
        assert!(made.peak_abs_pcm16() > 1_000);
        let serialized = serde_json::to_string(&made).expect("project JSON");
        assert!(!serialized.contains(".wav"));
        let reopened: PreparedVoice = serde_json::from_str(&serialized).expect("record");
        assert_eq!(made, reopened);
        assert_eq!(reopened.pcm().expect("decoded preserved bytes"), original);
        assert_eq!(reopened.alignment(), &a);
        for bytes in [b"".as_slice(), b"x", b"xy", b"xyz", b"\xfa\xfb\xff\x00"] {
            assert_eq!(
                decode(&encode(bytes), bytes.len()).expect("base64 roundtrip"),
                bytes
            );
        }
        for (bad, len) in [
            ("eB==", 1),
            ("eHl=", 2),
            ("eA=A", 1),
            ("eA==AA==", 4),
            ("é==", 1),
        ] {
            assert!(decode(bad, len).is_err(), "{bad}");
        }
    }

    fn repair_riff_size(wav: &mut [u8]) {
        let size = (wav.len() - 8) as u32;
        wav[4..8].copy_from_slice(&size.to_le_bytes());
    }

    #[test]
    fn bounded_wav_rejects_truncation_clock_format_and_duplicate_chunks() {
        let a = actual_alignment();
        for n in [0, 11, 20, 43, TEST_VOICE.len() - 1] {
            assert!(prepare(&TEST_VOICE[..n], &a).is_err());
        }
        assert!(prepare(&vec![0; MAX_WAV_BYTES + 1], &a)
            .expect_err("cap")
            .contains("WAV_SIZE"));
        let mut other = TEST_VOICE.to_vec();
        other[24..28].copy_from_slice(&44_100_u32.to_le_bytes());
        assert!(prepare(&other, &a)
            .expect_err("clock")
            .contains("WAV_FORMAT"));
        let mut channels = TEST_VOICE.to_vec();
        channels[22..24].copy_from_slice(&2_u16.to_le_bytes());
        assert!(prepare(&channels, &a)
            .expect_err("channels")
            .contains("WAV_FORMAT"));
        let mut duplicate = TEST_VOICE.to_vec();
        duplicate.extend_from_slice(b"data\0\0\0\0");
        repair_riff_size(&mut duplicate);
        assert!(prepare(&duplicate, &a)
            .expect_err("collision")
            .contains("one data chunk"));
        let mut huge = TEST_VOICE.to_vec();
        huge[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(prepare(&huge, &a)
            .expect_err("chunk cap")
            .contains("oversized chunk"));
        let mut ancillary = TEST_VOICE.to_vec();
        ancillary.extend_from_slice(b"JUNK\x03\0\0\0abc\0");
        repair_riff_size(&mut ancillary);
        assert_eq!(
            prepare(&ancillary, &a).expect("bounded padding/ancillary"),
            prepare(TEST_VOICE, &a).expect("original")
        );
        ancillary.pop();
        repair_riff_size(&mut ancillary);
        assert!(prepare(&ancillary, &a)
            .expect_err("bad padding")
            .contains("padding"));
    }

    #[test]
    fn invalid_provenance_ranges_labels_and_saturated_source_are_rejected() {
        let a = actual_alignment();
        let mut no_rights = a.clone();
        no_rights.provenance.rights_confirmed = false;
        assert!(prepare(TEST_VOICE, &no_rights)
            .expect_err("rights")
            .contains("PROVENANCE"));
        let mut gap = a.clone();
        gap.phonemes[1].start_sample += 1;
        assert!(prepare(TEST_VOICE, &gap)
            .expect_err("gap")
            .contains("ALIGNMENT"));
        let mut overlap = a.clone();
        overlap.phonemes[1].start_sample -= 1;
        assert!(prepare(TEST_VOICE, &overlap)
            .expect_err("overlap")
            .contains("ALIGNMENT"));
        let mut unknown = a.clone();
        unknown.phonemes[1].phoneme = "no_such_phone".into();
        assert!(prepare(TEST_VOICE, &unknown)
            .expect_err("label")
            .contains("PHONEME"));
        let mut oob = a.clone();
        oob.phonemes.last_mut().expect("tail").end_sample_exclusive += 1;
        assert!(prepare(TEST_VOICE, &oob)
            .expect_err("range")
            .contains("ALIGNMENT"));
        let mut clipped = TEST_VOICE.to_vec();
        clipped[44..46].copy_from_slice(&i16::MIN.to_le_bytes());
        assert!(prepare(&clipped, &a)
            .expect_err("full scale")
            .contains("SOURCE_CLIP"));
        let mut silent = TEST_VOICE.to_vec();
        silent[44..].fill(0);
        assert!(prepare(&silent, &a)
            .expect_err("inert clip")
            .contains("SILENCE"));
        let mut changed = prepare(TEST_VOICE, &a).expect("valid source");
        changed.sample_frames = usize::MAX;
        assert!(changed
            .pcm()
            .expect_err("forged record cap")
            .contains("DURATION"));
        let mut changed = prepare(TEST_VOICE, &a).expect("valid source");
        changed.peak_abs_pcm16 += 1;
        assert!(changed
            .pcm()
            .expect_err("forged decoded summary")
            .contains("PCM"));
    }
}
