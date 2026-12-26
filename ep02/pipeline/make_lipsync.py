#!/usr/bin/env python3
"""Extract public-safe per-frame lip sync curves from ep02/voice/vo.wav and timing.json.

Output: ep02/pipeline/lipsync.json
Contains ONLY cue IDs, start frame, and per-frame float arrays (jaw, wide, round).
NO text, NO speaker names, NO audio.
"""
from __future__ import annotations

import json
import math
import wave
from pathlib import Path

import numpy as np

PROJECT_ROOT = Path(__file__).resolve().parents[2]
VO_WAV = PROJECT_ROOT / "ep02" / "voice" / "vo.wav"
TIMING_JSON = PROJECT_ROOT / "ep02" / "voice" / "timing.json"
OUT_JSON = PROJECT_ROOT / "ep02" / "pipeline" / "lipsync.json"

FPS = 24
SUB_RATE = 4  # 96 values per second (4 per film frame)
WINDOW_SAMPLES = 768
CONTRAST_WIN_SEC = 0.14
ALLOWED_INNER_KEYS = {"start", "jaw", "wide", "round"}


def _read_wav_mono(path: Path) -> tuple[np.ndarray, int]:
    with wave.open(str(path), "rb") as w:
        nch = w.getnchannels()
        sampwidth = w.getsampwidth()
        sr = w.getframerate()
        nframes = w.getnframes()
        raw = w.readframes(nframes)

    if sampwidth == 2:
        data = np.frombuffer(raw, dtype="<i2").astype(np.float64) / 32768.0
    elif sampwidth == 1:
        data = (np.frombuffer(raw, dtype=np.uint8).astype(np.float64) - 128.0) / 128.0
    elif sampwidth == 4:
        data = np.frombuffer(raw, dtype="<i4").astype(np.float64) / 2147483648.0
    else:
        raise ValueError(f"unsupported WAV sample width: {sampwidth}")

    if nch > 1:
        data = data.reshape(-1, nch).mean(axis=1)
    return data, sr


def _clamp01(x: float) -> float:
    if x <= 0.0:
        return 0.0
    if x >= 1.0:
        return 1.0
    return x


def _smooth_ar(values: list[float], attack_frames: float = 1.0, release_frames: float = 2.0) -> list[float]:
    if not values:
        return []
    out = [0.0] * len(values)
    # 1-frame attack, 2-frame release exponential smoothing
    a_att = 1.0 - math.exp(-1.0 / max(attack_frames, 1e-6)) if attack_frames > 0 else 1.0
    a_rel = 1.0 - math.exp(-1.0 / max(release_frames, 1e-6)) if release_frames > 0 else 1.0
    cur = values[0]
    out[0] = cur
    for i in range(1, len(values)):
        tgt = values[i]
        alpha = a_att if tgt > cur else a_rel
        cur = cur + alpha * (tgt - cur)
        out[i] = cur
    return out


def _assert_no_forbidden_strings(obj: dict, valid_cue_ids: set[str]) -> None:
    """Assert lipsync JSON contains NO strings other than cue ids and schema keys."""
    if not isinstance(obj, dict):
        raise AssertionError("lipsync root must be a dict")
    for k, v in obj.items():
        if not isinstance(k, str) or k not in valid_cue_ids:
            raise AssertionError(f"unexpected top-level key: {k!r}")
        if not isinstance(v, dict):
            raise AssertionError(f"cue {k!r} value must be a dict")
        for ik, iv in v.items():
            if not isinstance(ik, str) or ik not in ALLOWED_INNER_KEYS:
                raise AssertionError(f"unexpected inner key {ik!r} in cue {k!r}")
            if ik == "start":
                if not isinstance(iv, int) or isinstance(iv, bool):
                    raise AssertionError(f"cue {k!r} start must be int, got {iv!r}")
            else:
                if not isinstance(iv, list):
                    raise AssertionError(f"cue {k!r}.{ik} must be a list")
                for elem in iv:
                    if isinstance(elem, bool) or not isinstance(elem, (int, float)):
                        raise AssertionError(f"non-numeric value in {k!r}.{ik}: {elem!r}")
                    if not (0.0 <= float(elem) <= 1.0):
                        raise AssertionError(f"out-of-range value in {k!r}.{ik}: {elem!r}")


def build_lipsync(
    wav_path: Path = VO_WAV,
    timing_path: Path = TIMING_JSON,
    out_path: Path = OUT_JSON,
    contrast_win_sec: float = CONTRAST_WIN_SEC,
) -> dict[str, dict]:
    samples, sr = _read_wav_mono(wav_path)
    timing = json.loads(timing_path.read_text(encoding="utf-8"))
    cues = timing["cues"]
    fps = int(timing.get("fps", FPS))

    half_win = WINDOW_SAMPLES // 2
    hann = np.hanning(WINDOW_SAMPLES)
    freqs = np.fft.rfftfreq(WINDOW_SAMPLES, d=1.0 / sr)
    band_mask = (freqs >= 200.0) & (freqs <= 4000.0)
    band_freqs = freqs[band_mask]
    half_sub = int(round(contrast_win_sec * fps * SUB_RATE))

    def _window_buf(center: int) -> np.ndarray:
        lo = center - half_win
        hi = lo + WINDOW_SAMPLES
        buf = np.zeros(WINDOW_SAMPLES, dtype=np.float64)
        src_lo = max(0, lo)
        src_hi = min(len(samples), hi)
        if src_hi > src_lo:
            dst_lo = src_lo - lo
            dst_hi = dst_lo + (src_hi - src_lo)
            buf[dst_lo:dst_hi] = samples[src_lo:src_hi]
        return buf

    result: dict[str, dict] = {}
    valid_cue_ids: set[str] = set()

    for cue in cues:
        cid = str(cue["id"])
        valid_cue_ids.add(cid)
        start_f = int(cue["start_frame"])
        end_f = int(cue["end_frame"])
        if end_f <= start_f:
            result[cid] = {"start": start_f, "jaw": [], "wide": [], "round": []}
            continue

        n = end_f - start_f
        n_sub = n * SUB_RATE
        rms_sub = np.zeros(n_sub, dtype=np.float64)

        for s in range(n_sub):
            f_pos = start_f + s / float(SUB_RATE)
            center = int(round((f_pos / float(fps)) * sr))
            buf = _window_buf(center)
            rms_sub[s] = float(np.sqrt(np.mean(buf * buf)))

        cent_vals = np.zeros(n, dtype=np.float64)
        for i in range(n):
            f = start_f + i
            center = int(round((f / float(fps)) * sr))
            buf = _window_buf(center)
            spec = np.abs(np.fft.rfft(buf * hann))
            band = spec[band_mask]
            denom = float(np.sum(band))
            if denom > 1e-12:
                cent_vals[i] = float(np.sum(band_freqs * band) / denom)
            else:
                cent_vals[i] = 1250.0

        p95 = float(np.percentile(rms_sub, 95))
        if p95 < 1e-9:
            result[cid] = {
                "start": start_f,
                "jaw": [0.0] * n,
                "wide": [0.0] * n,
                "round": [0.0] * n,
            }
            continue

        # Level L = clamp((dB + 24) / 22, 0, 1), dB relative to cue's 95th percentile
        db_sub = 20.0 * np.log10(np.maximum(rms_sub, 1e-12) / p95)
        level = np.clip((db_sub + 24.0) / 22.0, 0.0, 1.0)

        # Local contrast within +-contrast_win_sec
        jaw_sub = np.zeros(n_sub, dtype=np.float64)
        for s in range(n_sub):
            w_lo = max(0, s - half_sub)
            w_hi = min(n_sub, s + half_sub + 1)
            lo_v = float(np.min(level[w_lo:w_hi]))
            hi_v = float(np.max(level[w_lo:w_hi]))
            c = _clamp01((float(level[s]) - lo_v) / max(hi_v - lo_v, 0.18))
            jaw_sub[s] = float(level[s]) * (0.22 + 0.78 * c)

        # Film frame value = mean of its 4 samples
        raw_jaw: list[float] = [
            float(np.mean(jaw_sub[i * SUB_RATE : (i + 1) * SUB_RATE])) for i in range(n)
        ]
        raw_wide: list[float] = []
        raw_round: list[float] = []
        for i in range(n):
            j = raw_jaw[i]
            if j > 0.1:
                t = _clamp01((cent_vals[i] - 800.0) / (1700.0 - 800.0))
                raw_wide.append(t * j)
                raw_round.append((1.0 - t) * j)
            else:
                raw_wide.append(0.0)
                raw_round.append(0.0)

        # Jaw: attack off, release 0.6 frame
        sm_jaw = _smooth_ar(raw_jaw, attack_frames=0.0, release_frames=0.6)
        # Remove single-frame spikes: > 0.45 above both neighbours -> max(neighbours) + 0.45
        for i in range(1, n - 1):
            nb_max = max(sm_jaw[i - 1], sm_jaw[i + 1])
            if sm_jaw[i] > nb_max + 0.45:
                sm_jaw[i] = nb_max + 0.45

        # Wide and round: attack off, release 1 frame
        sm_wide = _smooth_ar(raw_wide, attack_frames=0.0, release_frames=1.0)
        sm_round = _smooth_ar(raw_round, attack_frames=0.0, release_frames=1.0)

        # Ensure jaw < 0.05 in pauses of 4 frames or more
        i = 0
        while i < n:
            if raw_jaw[i] < 0.05:
                j_end = i
                while j_end < n and raw_jaw[j_end] < 0.05:
                    j_end += 1
                if j_end - i >= 4:
                    for k in range(i, j_end):
                        if sm_jaw[k] >= 0.05:
                            sm_jaw[k] = 0.0
                        sm_wide[k] = 0.0
                        sm_round[k] = 0.0
                i = j_end
            else:
                i += 1

        # Shift curves 1 frame earlier (lips lead sound)
        def _shift_earlier(arr: list[float]) -> list[float]:
            if len(arr) <= 1:
                return arr
            return arr[1:] + [0.0]

        sh_jaw = _shift_earlier(sm_jaw)
        sh_wide = _shift_earlier(sm_wide)
        sh_round = _shift_earlier(sm_round)

        result[cid] = {
            "start": start_f,
            "jaw": [round(_clamp01(x), 3) for x in sh_jaw],
            "wide": [round(_clamp01(x), 3) for x in sh_wide],
            "round": [round(_clamp01(x), 3) for x in sh_round],
        }

    _assert_no_forbidden_strings(result, valid_cue_ids)

    # Double-check serialized JSON contains no extra strings
    raw_text = json.dumps(result, separators=(",", ":"))
    parsed = json.loads(raw_text)
    _assert_no_forbidden_strings(parsed, valid_cue_ids)

    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(raw_text + "\n", encoding="utf-8")
    return result


if __name__ == "__main__":
    data = build_lipsync()
    print(f"wrote {OUT_JSON} ({len(data)} cues)")
    for cid in ("C01", "C02", "C06"):
        if cid in data:
            c = data[cid]
            print(
                f"  {cid}: start={c['start']} len={len(c['jaw'])} "
                f"jaw[max]={max(c['jaw']):.3f} wide[max]={max(c['wide']):.3f} round[max]={max(c['round']):.3f}"
            )
