#!/usr/bin/env python3
"""Surgical frame-repair planner, worker wrapper, archive fetcher, and encoder.

Manifest schema (checked-in JSON, strictly validated):
{
  "ranges": [
    {"shot": 336, "global_start": 2400, "global_end": 2448}
  ]
}

Intervals are half-open [global_start, global_end), must be strictly sorted in
ascending order, non-overlapping, non-empty, contained within their shot's
shotlist bounds, and must not cover the entire episode.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import zipfile
from dataclasses import dataclass
from pathlib import Path, PurePosixPath
from typing import Any, Callable

from PIL import Image, ImageStat

PROJECT_ROOT = Path(__file__).resolve().parents[2]
DEFAULT_SHOTLIST = PROJECT_ROOT / "ep03" / "shotlist.json"
DEFAULT_ARCHIVE_RUN_ID = "52225387919"
DEFAULT_REPO = "preet4605/naale-render-farm"
WIDTH = 1080
HEIGHT = 1920
MAX_WORKERS = 20
FPS = 24
FLAT_ALLOWED_SHOTS = {357}
PNG_IEND_TRAILER = bytes.fromhex("00000000 49454e44 ae426082")

FRAME_FILE_RE = re.compile(r"^frame_([0-9]{4,})\.png$")
SHA256_RE = re.compile(r"^[0-9a-f]{64}$")
TAG_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$")


class RepairError(ValueError):
    """Raised when a repair manifest, artifact, or frame fails validation."""


@dataclass(frozen=True)
class RepairRange:
    shot: int
    global_start: int
    global_end: int

    @property
    def count(self) -> int:
        return self.global_end - self.global_start


EP03_DISPATCH_ALLOWED_RANGES: tuple[RepairRange, ...] = (
    RepairRange(shot=314, global_start=916, global_end=942),
    RepairRange(shot=316, global_start=967, global_end=977),
    RepairRange(shot=317, global_start=1028, global_end=1040),
    RepairRange(shot=317, global_start=1052, global_end=1078),
    RepairRange(shot=322, global_start=1632, global_end=1706),
    RepairRange(shot=336, global_start=2371, global_end=2393),
    RepairRange(shot=336, global_start=2408, global_end=2432),
    RepairRange(shot=337, global_start=2450, global_end=2494),
)
EP03_DISPATCH_ALLOWED_FRAMES: frozenset[tuple[int, int]] = frozenset(
    (rr.shot, f)
    for rr in EP03_DISPATCH_ALLOWED_RANGES
    for f in range(rr.global_start, rr.global_end)
)


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def _is_strict_int(value: Any) -> bool:
    return type(value) is int


def validate_manifest_path(manifest_path: str | Path, *, repo_root: Path | None = None) -> Path:
    raw = str(manifest_path).strip()
    if not raw:
        raise RepairError("manifest path is empty")
    if repo_root is not None:
        p = Path(raw)
        if p.is_absolute():
            raise RepairError(f"manifest path must be relative to repo root: {raw!r}")
        if ".." in PurePosixPath(raw.replace("\\", "/")).parts:
            raise RepairError(f"manifest path must not contain '..': {raw!r}")
        resolved = (repo_root / p).resolve()
        root_resolved = repo_root.resolve()
        try:
            resolved.relative_to(root_resolved)
        except ValueError as exc:
            raise RepairError(f"manifest path escapes repo root: {raw!r}") from exc
        if (repo_root / p).is_symlink():
            raise RepairError(f"manifest path must not be a symlink: {raw!r}")
    else:
        p = Path(raw)
        if p.is_symlink():
            raise RepairError(f"manifest path must not be a symlink: {raw!r}")
        resolved = p.resolve()
    if not resolved.is_file():
        raise RepairError(f"manifest file not found: {raw!r}")
    return resolved


def load_shotlist_map(shotlist_path: Path = DEFAULT_SHOTLIST) -> dict[int, tuple[int, int]]:
    raw = json.loads(shotlist_path.read_text(encoding="utf-8"))
    if not isinstance(raw, list) or not raw:
        raise RepairError(f"shotlist {shotlist_path} must be a non-empty list")
    out: dict[int, tuple[int, int]] = {}
    for idx, entry in enumerate(raw):
        if not isinstance(entry, dict):
            raise RepairError(f"shotlist entry #{idx} is not an object")
        shot = entry.get("shot")
        start = entry.get("start")
        end = entry.get("end")
        if not (_is_strict_int(shot) and _is_strict_int(start) and _is_strict_int(end)):
            raise RepairError(f"shotlist entry #{idx} must have integer shot/start/end")
        if shot in out:
            raise RepairError(f"duplicate shot {shot} in shotlist")
        if end <= start:
            raise RepairError(f"shot {shot} has invalid bounds [{start}, {end})")
        out[shot] = (start, end)
    # Verify shotlist itself has no overlaps
    ordered = sorted(out.items(), key=lambda kv: (kv[1][0], kv[0]))
    for i in range(len(ordered) - 1):
        s_cur, (_, e_cur) = ordered[i]
        s_nxt, (st_nxt, _) = ordered[i + 1]
        if e_cur > st_nxt:
            raise RepairError(f"overlapping shots in shotlist: {s_cur} and {s_nxt}")
    return out


def validate_manifest(
    manifest_path: str | Path,
    expected_sha256: str,
    shotlist_path: Path = DEFAULT_SHOTLIST,
    *,
    repo_root: Path | None = None,
    allowed_frames: frozenset[tuple[int, int]] | None = None,
) -> tuple[list[RepairRange], str, dict[int, tuple[int, int]]]:
    """Validate manifest path, SHA256 confirmation, and all frame range rules."""
    expected = expected_sha256.strip().lower()
    if not SHA256_RE.match(expected):
        raise RepairError(f"invalid manifest_sha256 (expected 64 lowercase hex chars): {expected_sha256!r}")

    path = validate_manifest_path(manifest_path, repo_root=repo_root)
    raw_bytes = path.read_bytes()
    actual_sha = sha256_bytes(raw_bytes)
    if actual_sha != expected:
        raise RepairError(f"manifest SHA256 mismatch: expected {expected}, got {actual_sha}")

    try:
        data = json.loads(raw_bytes.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError) as exc:
        raise RepairError(f"invalid manifest JSON: {exc}") from exc

    if not isinstance(data, dict) or "ranges" not in data:
        raise RepairError("manifest must be a JSON object with a 'ranges' array")
    extra_top = set(data.keys()) - {"ranges"}
    if extra_top:
        raise RepairError(f"unexpected top-level manifest key(s): {sorted(extra_top)}")

    raw_ranges = data["ranges"]
    if not isinstance(raw_ranges, list) or not raw_ranges:
        raise RepairError("manifest 'ranges' must be a non-empty array")

    shotlist = load_shotlist_map(shotlist_path)
    total_episode_frames = sum(e - s for s, e in shotlist.values())

    ranges: list[RepairRange] = []
    seen_ranges: set[tuple[int, int, int]] = set()
    prev: RepairRange | None = None
    total_repair_frames = 0
    covered_shots: set[int] = set()

    for idx, item in enumerate(raw_ranges):
        if not isinstance(item, dict):
            raise RepairError(f"range #{idx} must be an object")
        if set(item.keys()) != {"shot", "global_start", "global_end"}:
            raise RepairError(
                f"range #{idx} must have exact keys ['global_end', 'global_start', 'shot'], got {sorted(item.keys())}"
            )
        shot = item["shot"]
        gs = item["global_start"]
        ge = item["global_end"]
        if not (_is_strict_int(shot) and _is_strict_int(gs) and _is_strict_int(ge)):
            raise RepairError(f"range #{idx} fields must be integers (not bool/str/float)")
        if ge <= gs:
            raise RepairError(f"range #{idx} (shot {shot}) has empty/negative interval [{gs}, {ge})")
        if shot not in shotlist:
            raise RepairError(f"range #{idx}: shot {shot} not found in shotlist")
        s_start, s_end = shotlist[shot]
        if gs < s_start or ge > s_end:
            raise RepairError(
                f"range #{idx}: shot {shot} [{gs}, {ge}) is out of shot bounds [{s_start}, {s_end})"
            )

        key = (shot, gs, ge)
        if key in seen_ranges:
            raise RepairError(f"range #{idx}: duplicate range ({shot}, {gs}, {ge})")
        seen_ranges.add(key)

        if prev is not None:
            if gs < prev.global_start or (gs == prev.global_start and ge <= prev.global_end):
                raise RepairError(
                    f"range #{idx}: ranges are not strictly sorted: "
                    f"({prev.shot}, {prev.global_start}, {prev.global_end}) before ({shot}, {gs}, {ge})"
                )
            if gs < prev.global_end:
                raise RepairError(
                    f"range #{idx}: overlapping ranges: "
                    f"({prev.shot}, {prev.global_start}, {prev.global_end}) and ({shot}, {gs}, {ge})"
                )

        rr = RepairRange(shot=shot, global_start=gs, global_end=ge)
        ranges.append(rr)
        prev = rr
        total_repair_frames += rr.count
        covered_shots.add(shot)

    if total_repair_frames >= total_episode_frames:
        raise RepairError(
            f"episode-wide repair rejected: {total_repair_frames} frames >= episode total {total_episode_frames}"
        )
    if len(covered_shots) == len(shotlist):
        raise RepairError(
            f"episode-wide repair rejected: manifest covers all {len(shotlist)} shots"
        )

    if allowed_frames is not None:
        enforce_allowed_frame_set(ranges, allowed_frames)

    return ranges, actual_sha, shotlist


def expand_whitelisted_frames(ranges: list[RepairRange]) -> list[tuple[int, int]]:
    """Expand validated ranges into a sorted list of unique (shot, global_frame) pairs."""
    items: list[tuple[int, int]] = []
    for rr in ranges:
        for f in range(rr.global_start, rr.global_end):
            items.append((rr.shot, f))
    return items


def enforce_allowed_frame_set(
    ranges: list[RepairRange],
    allowed_frames: frozenset[tuple[int, int]] = EP03_DISPATCH_ALLOWED_FRAMES,
) -> None:
    """Enforce that expanded manifest frames equal the exact allowed (shot, frame) set."""
    actual_list = expand_whitelisted_frames(ranges)
    actual_set = set(actual_list)
    if len(actual_list) != len(actual_set):
        raise RepairError(
            f"duplicate frames in manifest: {len(actual_list)} total vs {len(actual_set)} unique"
        )
    unexpected = sorted(actual_set - allowed_frames, key=lambda x: (x[1], x[0]))
    missing = sorted(allowed_frames - actual_set, key=lambda x: (x[1], x[0]))
    if unexpected or missing:
        parts = [
            f"manifest frame set does not match exact Episode 3 dispatch allowlist "
            f"(got {len(actual_set)} unique, expected {len(allowed_frames)})"
        ]
        if unexpected:
            sample = [f"{sn}:{f}" for sn, f in unexpected[:8]]
            parts.append(f"disallowed {len(unexpected)} frame(s) e.g. {sample}")
        if missing:
            sample = [f"{sn}:{f}" for sn, f in missing[:8]]
            parts.append(f"missing {len(missing)} frame(s) e.g. {sample}")
        raise RepairError("; ".join(parts))


def partition_whitelisted_frames(
    items: list[tuple[int, int]],
    max_workers: int = MAX_WORKERS,
) -> list[list[tuple[int, int]]]:
    """Deterministically partition ONLY whitelisted (shot, frame) pairs across <= max_workers.

    Uses contiguous balanced slices so each worker receives compact intervals for
    render_shot.py calls. Workers beyond len(items) are not returned.
    """
    if max_workers < 1 or max_workers > MAX_WORKERS:
        raise RepairError(f"max_workers must be in 1..{MAX_WORKERS}, got {max_workers}")
    if not items:
        return []
    k = min(max_workers, len(items))
    n = len(items)
    base, rem = divmod(n, k)
    partitions: list[list[tuple[int, int]]] = []
    pos = 0
    for i in range(k):
        size = base + (1 if i < rem else 0)
        partitions.append(list(items[pos : pos + size]))
        pos += size
    return partitions


def contiguous_intervals(items: list[tuple[int, int]]) -> list[RepairRange]:
    """Coalesce sorted (shot, frame) items into maximal contiguous same-shot [start, end) intervals."""
    if not items:
        return []
    ordered = sorted(items, key=lambda x: (x[1], x[0]))
    intervals: list[RepairRange] = []
    cur_shot, cur_start = ordered[0]
    cur_end = cur_start + 1
    for shot, frame in ordered[1:]:
        if shot == cur_shot and frame == cur_end:
            cur_end += 1
        else:
            intervals.append(RepairRange(shot=cur_shot, global_start=cur_start, global_end=cur_end))
            cur_shot, cur_start, cur_end = shot, frame, frame + 1
    intervals.append(RepairRange(shot=cur_shot, global_start=cur_start, global_end=cur_end))
    return intervals


def classify_affected_shots(
    ranges: list[RepairRange],
    shotlist: dict[int, tuple[int, int]],
) -> dict[int, dict[str, Any]]:
    """Classify each affected shot as full replacement or partial (needing archive originals)."""
    repaired_by_shot: dict[int, set[int]] = {}
    for rr in ranges:
        repaired_by_shot.setdefault(rr.shot, set()).update(range(rr.global_start, rr.global_end))

    result: dict[int, dict[str, Any]] = {}
    ordered_shots = sorted(repaired_by_shot.keys(), key=lambda sn: shotlist[sn][0])
    for sn in ordered_shots:
        s_start, s_end = shotlist[sn]
        all_frames = set(range(s_start, s_end))
        rep = sorted(repaired_by_shot[sn])
        unchanged = sorted(all_frames - repaired_by_shot[sn])
        mode = "full" if not unchanged else "partial"
        result[sn] = {
            "shot": sn,
            "start": s_start,
            "end": s_end,
            "frame_count": s_end - s_start,
            "mode": mode,
            "repaired_frames": rep,
            "unchanged_frames": unchanged,
        }
    return result


def validate_png(
    path: Path,
    *,
    expected_size: tuple[int, int] = (WIDTH, HEIGHT),
    allow_flat: bool = False,
) -> str:
    """Validate a PNG file (non-symlink, IEND trailer, size, readable, non-flat) and return SHA256."""
    if path.is_symlink():
        raise RepairError(f"frame is a symlink: {path}")
    if not path.is_file():
        raise RepairError(f"frame missing: {path}")
    size = path.stat().st_size
    if size < 12:
        raise RepairError(f"frame too small ({size} bytes): {path}")
    with path.open("rb") as stream:
        stream.seek(-12, 2)
        if stream.read() != PNG_IEND_TRAILER:
            raise RepairError(f"frame missing valid PNG IEND trailer: {path}")
    try:
        with Image.open(path, formats=["PNG"]) as im:
            if im.size != expected_size:
                raise RepairError(f"frame size {im.size}, expected {expected_size}: {path}")
            if getattr(im, "is_animated", False):
                raise RepairError(f"frame must not be animated: {path}")
            im.verify()
        with Image.open(path, formats=["PNG"]) as im:
            im.load()
            if not allow_flat:
                std = max(ImageStat.Stat(im.convert("RGB")).stddev)
                if std < 0.5:
                    raise RepairError(f"frame is flat/black (stddev={std:.3f}): {path}")
    except RepairError:
        raise
    except Exception as exc:
        raise RepairError(f"frame unreadable ({exc}): {path}") from exc
    return sha256_file(path)


def verify_frame_set(
    frames_dir: Path,
    expected_items: list[tuple[int, int]],
    *,
    expected_size: tuple[int, int] = (WIDTH, HEIGHT),
    ignore_timing_files: bool = False,
) -> dict[int, str]:
    """Verify frames_dir contains EXACTLY expected frame_%04d.png files, all valid.

    Returns mapping {global_frame: sha256}.
    """
    if not frames_dir.is_dir():
        raise RepairError(f"frames directory does not exist: {frames_dir}")

    expected_map: dict[int, int] = {}
    for sn, f in expected_items:
        if f in expected_map:
            raise RepairError(f"duplicate expected frame {f:04d} (shots {expected_map[f]} and {sn})")
        expected_map[f] = sn

    found_files: dict[int, Path] = {}
    extras: list[str] = []
    for entry in sorted(frames_dir.iterdir()):
        if ignore_timing_files and entry.is_file() and re.match(r"^timing_[0-9]+\.txt$", entry.name):
            continue
        if entry.is_symlink() or not entry.is_file():
            extras.append(entry.name)
            continue
        m = FRAME_FILE_RE.match(entry.name)
        if not m:
            extras.append(entry.name)
            continue
        fnum = int(m.group(1))
        if fnum in found_files:
            raise RepairError(f"duplicate frame file for frame {fnum:04d}: {entry.name}")
        found_files[fnum] = entry

    expected_set = set(expected_map.keys())
    found_set = set(found_files.keys())
    missing = sorted(expected_set - found_set)
    unexpected_frames = sorted(found_set - expected_set)

    errors: list[str] = []
    if missing:
        errors.append(f"missing {len(missing)} frame(s): {[f'{f:04d}' for f in missing[:10]]}")
    if unexpected_frames:
        errors.append(f"extra {len(unexpected_frames)} frame(s): {[f'{f:04d}' for f in unexpected_frames[:10]]}")
    if extras:
        errors.append(f"unexpected file(s): {extras[:10]}")
    if errors:
        raise RepairError("frame set verification failed: " + "; ".join(errors))

    hashes: dict[int, str] = {}
    for fnum in sorted(expected_set):
        sn = expected_map[fnum]
        hashes[fnum] = validate_png(
            found_files[fnum],
            expected_size=expected_size,
            allow_flat=(sn in FLAT_ALLOWED_SHOTS),
        )
    return hashes


def x264_cmd(frames_dir: Path, start: int, count: int, mp4_path: Path) -> list[str]:
    """Exact x264 command from ep03/farm/ep03.yml (24fps, bt709, global numbering)."""
    return [
        "ffmpeg", "-y",
        "-framerate", str(FPS),
        "-start_number", str(start),
        "-i", str(frames_dir / "frame_%04d.png"),
        "-frames:v", str(count),
        "-c:v", "libx264",
        "-preset", "slow",
        "-crf", "18", "-maxrate", "14M", "-bufsize", "28M",
        "-pix_fmt", "yuv420p",
        "-color_primaries", "bt709",
        "-color_trc", "bt709",
        "-colorspace", "bt709",
        "-movflags", "+faststart",
        str(mp4_path),
    ]


def build_original_shard_map(
    shotlist_path: Path = DEFAULT_SHOTLIST,
    *,
    shard_count: int = MAX_WORKERS,
    original_plan_path: Path | None = None,
) -> dict[tuple[int, int], int]:
    """Map every (shot, global_frame) to its original frames-<shard> index.

    If original_plan_path is given, load {"<shot>:<frame>": shard} or
    {"shards": {"0": [[shot, frame], ...], ...}}. Otherwise recompute via the
    existing ep03.pipeline.shard.plan_shards and frame_weight.
    """
    if original_plan_path is not None:
        raw = json.loads(original_plan_path.read_text(encoding="utf-8"))
        mapping: dict[tuple[int, int], int] = {}
        if isinstance(raw, dict) and "shards" in raw:
            for shard_str, pairs in raw["shards"].items():
                sh = int(shard_str)
                for sn, f in pairs:
                    mapping[(int(sn), int(f))] = sh
            return mapping
        if isinstance(raw, dict):
            for k, sh in raw.items():
                sn_s, f_s = k.split(":")
                mapping[(int(sn_s), int(f_s))] = int(sh)
            return mapping
        raise RepairError(f"unsupported original plan format in {original_plan_path}")

    pipeline_dir = PROJECT_ROOT / "ep03" / "pipeline"
    if str(pipeline_dir) not in sys.path:
        sys.path.insert(0, str(pipeline_dir))
    import shard as ep03_shard  # noqa: E402
    import shotlib  # noqa: E402

    sl = sorted(json.loads(shotlist_path.read_text(encoding="utf-8")), key=lambda e: int(e["start"]))
    all_items: list[tuple[int, int]] = []
    weights: dict[tuple[int, int], float] = {}
    for entry in sl:
        sn = int(entry["shot"])
        s, e = int(entry["start"]), int(entry["end"])
        shot_data = shotlib.load_shot(sn)
        for f in range(s, e):
            all_items.append((sn, f))
            weights[(sn, f)] = ep03_shard.frame_weight(shot_data, f)

    buckets, _ = ep03_shard.plan_shards(all_items, shard_count, weights=weights)
    mapping = {}
    for sh_idx, bucket in enumerate(buckets):
        for sn, f in bucket:
            mapping[(sn, f)] = sh_idx
    return mapping


def plan_archive_fetch(
    ranges: list[RepairRange],
    shotlist: dict[int, tuple[int, int]],
    shard_map: dict[tuple[int, int], int],
) -> dict[str, Any]:
    """Return minimal shard fetch plan for partial shots only (skip full replacements)."""
    shots_info = classify_affected_shots(ranges, shotlist)
    skipped_full: list[int] = []
    shards_needed: dict[int, list[dict[str, int]]] = {}
    for sn, info in shots_info.items():
        if info["mode"] == "full":
            skipped_full.append(sn)
            continue
        for f in info["unchanged_frames"]:
            key = (sn, f)
            if key not in shard_map:
                raise RepairError(f"unchanged frame shot {sn} frame {f:04d} missing from original shard map")
            sh = shard_map[key]
            shards_needed.setdefault(sh, []).append({"shot": sn, "frame": f})

    return {
        "skipped_full_shots": skipped_full,
        "shards": {str(sh): sorted(items, key=lambda x: (x["frame"], x["shot"])) for sh, items in sorted(shards_needed.items())},
        "total_archive_frames": sum(len(v) for v in shards_needed.values()),
    }


def extract_needed_from_zip(
    zip_path: Path,
    needed: list[tuple[int, int]],
    outdir: Path,
    *,
    expected_size: tuple[int, int] = (WIDTH, HEIGHT),
) -> dict[int, str]:
    """Extract ONLY needed frame_%04d.png files from one shard zip and validate them."""
    outdir.mkdir(parents=True, exist_ok=True)
    needed_by_name = {f"frame_{f:04d}.png": (sn, f) for sn, f in needed}
    hashes: dict[int, str] = {}

    with zipfile.ZipFile(zip_path, "r") as zf:
        member_map: dict[str, zipfile.ZipInfo] = {}
        for info in zf.infolist():
            if info.is_dir():
                continue
            name = PurePosixPath(info.filename).name
            if name in needed_by_name:
                if name in member_map:
                    raise RepairError(f"duplicate archive entry {name} in {zip_path}")
                member_map[name] = info

        missing = sorted(set(needed_by_name.keys()) - set(member_map.keys()))
        if missing:
            raise RepairError(f"archive {zip_path.name} missing required frame(s): {missing[:10]}")

        for name in sorted(needed_by_name.keys()):
            sn, f = needed_by_name[name]
            dest = outdir / name
            with zf.open(member_map[name], "r") as src, dest.open("wb") as dst:
                shutil.copyfileobj(src, dst)
            hashes[f] = validate_png(
                dest,
                expected_size=expected_size,
                allow_flat=(sn in FLAT_ALLOWED_SHOTS),
            )
    return hashes


def run_worker(
    ranges: list[RepairRange],
    shard: int,
    max_workers: int,
    outdir: Path,
    *,
    timing_out: Path | None = None,
    runner: Callable[[list[str]], None] | None = None,
    expected_size: tuple[int, int] = (WIDTH, HEIGHT),
) -> dict[str, Any]:
    """Render ONLY this worker's whitelisted contiguous intervals via render_shot.py."""
    items = expand_whitelisted_frames(ranges)
    partitions = partition_whitelisted_frames(items, max_workers=max_workers)
    if shard < 0 or shard >= max_workers:
        raise RepairError(f"shard {shard} out of range 0..{max_workers - 1}")

    mine = partitions[shard] if shard < len(partitions) else []
    outdir.mkdir(parents=True, exist_ok=True)
    if not mine:
        if timing_out is not None:
            timing_out.parent.mkdir(parents=True, exist_ok=True)
            timing_out.write_text("0\n", encoding="utf-8")
        return {"shard": shard, "assigned": 0, "intervals": [], "hashes": {}}

    intervals = contiguous_intervals(mine)
    exec_fn = runner or (lambda cmd: subprocess.run(cmd, check=True))
    t0 = time.monotonic()
    for iv in intervals:
        cmd = [
            sys.executable,
            "ep03/pipeline/render_shot.py",
            str(iv.shot),
            str(iv.global_start),
            str(iv.global_end),
            str(expected_size[0]),
            str(expected_size[1]),
            str(outdir),
        ]
        exec_fn(cmd)
    elapsed = int(round(time.monotonic() - t0))

    hashes = verify_frame_set(outdir, mine, expected_size=expected_size)
    if timing_out is not None:
        timing_out.parent.mkdir(parents=True, exist_ok=True)
        timing_out.write_text(f"{elapsed}\n", encoding="utf-8")

    return {
        "shard": shard,
        "assigned": len(mine),
        "intervals": [
            {"shot": iv.shot, "global_start": iv.global_start, "global_end": iv.global_end}
            for iv in intervals
        ],
        "elapsed_s": elapsed,
        "hashes": {str(f): h for f, h in sorted(hashes.items())},
    }


def _fetch_artifact_ids(repo: str, run_id: str) -> dict[str, int]:
    res = subprocess.run(
        [
            "gh", "api",
            f"repos/{repo}/actions/runs/{run_id}/artifacts",
            "--paginate",
            "--jq", '.artifacts[] | select(.expired == false) | "\\(.name) \\(.id)"',
        ],
        capture_output=True,
        text=True,
        check=True,
    )
    out: dict[str, int] = {}
    for line in res.stdout.splitlines():
        line = line.strip()
        if not line:
            continue
        name, aid = line.split()
        out[name] = int(aid)
    return out


def fetch_originals_for_manifest(
    ranges: list[RepairRange],
    shotlist: dict[int, tuple[int, int]],
    shard_map: dict[tuple[int, int], int],
    outdir: Path,
    *,
    repo: str = DEFAULT_REPO,
    archive_run_id: str = DEFAULT_ARCHIVE_RUN_ID,
    zip_fetcher: Callable[[str, Path], None] | None = None,
    expected_size: tuple[int, int] = (WIDTH, HEIGHT),
) -> dict[str, Any]:
    """Stream one shard zip at a time for partial shots only, skipping full replacements."""
    plan = plan_archive_fetch(ranges, shotlist, shard_map)
    outdir.mkdir(parents=True, exist_ok=True)
    report: dict[str, Any] = {
        "archive_run_id": archive_run_id,
        "skipped_full_shots": plan["skipped_full_shots"],
        "shards_fetched": [],
        "frames": {},
    }
    if not plan["shards"]:
        return report

    artifact_ids: dict[str, int] = {}
    if zip_fetcher is None:
        artifact_ids = _fetch_artifact_ids(repo, archive_run_id)

    for shard_str, entries in plan["shards"].items():
        artifact_name = f"frames-{shard_str}"
        needed = [(int(e["shot"]), int(e["frame"])) for e in entries]
        with tempfile.TemporaryDirectory(prefix=f"repair_zip_{shard_str}_") as td:
            zip_path = Path(td) / f"{artifact_name}.zip"
            if zip_fetcher is not None:
                zip_fetcher(artifact_name, zip_path)
            else:
                if artifact_name not in artifact_ids:
                    raise RepairError(
                        f"required archive artifact {artifact_name} not available in run {archive_run_id}"
                    )
                aid = artifact_ids[artifact_name]
                with zip_path.open("wb") as out_fh:
                    subprocess.run(
                        ["gh", "api", f"repos/{repo}/actions/artifacts/{aid}/zip"],
                        stdout=out_fh,
                        check=True,
                    )
            hashes = extract_needed_from_zip(
                zip_path, needed, outdir, expected_size=expected_size
            )
        report["shards_fetched"].append(artifact_name)
        for sn, f in needed:
            report["frames"][str(f)] = {
                "shot": sn,
                "frame": f,
                "source": f"archive:{archive_run_id}:{artifact_name}",
                "sha256": hashes[f],
            }
    return report


def assemble_and_encode(
    ranges: list[RepairRange],
    manifest_path: str,
    manifest_sha256: str,
    shotlist: dict[int, tuple[int, int]],
    repaired_dir: Path,
    originals_dir: Path,
    outdir: Path,
    *,
    archive_run_id: str = DEFAULT_ARCHIVE_RUN_ID,
    archive_source_map: dict[int, str] | None = None,
    expected_size: tuple[int, int] = (WIDTH, HEIGHT),
    runner: Callable[[list[str]], None] | None = None,
    dry_run: bool = False,
) -> dict[str, Any]:
    """Verify exact repaired + archived frame sets, encode affected shots only, emit provenance."""
    repaired_items = expand_whitelisted_frames(ranges)
    repaired_hashes = verify_frame_set(
        repaired_dir, repaired_items, expected_size=expected_size, ignore_timing_files=True
    )

    shots_info = classify_affected_shots(ranges, shotlist)
    unchanged_items: list[tuple[int, int]] = []
    for sn, info in shots_info.items():
        if info["mode"] == "partial":
            for f in info["unchanged_frames"]:
                unchanged_items.append((sn, f))

    original_hashes: dict[int, str] = {}
    if unchanged_items:
        original_hashes = verify_frame_set(
            originals_dir, unchanged_items, expected_size=expected_size
        )
    elif originals_dir.exists():
        # Full replacements must not smuggle unexpected archived frames.
        extra = [p.name for p in sorted(originals_dir.iterdir())]
        if extra:
            raise RepairError(f"unexpected archived files for full-only repair: {extra[:10]}")

    outdir.mkdir(parents=True, exist_ok=True)
    exec_fn = runner or (lambda cmd: subprocess.run(cmd, check=True))
    provenance_shots: list[dict[str, Any]] = []
    provenance_frames: list[dict[str, Any]] = []
    skipped_full_shots: list[int] = []

    with tempfile.TemporaryDirectory(prefix="ep03_repair_stage_") as td:
        stage_root = Path(td)
        for sn, info in shots_info.items():
            if info["mode"] == "full":
                skipped_full_shots.append(sn)
            shot_stage = stage_root / f"shot_{sn:03d}"
            shot_stage.mkdir(parents=True, exist_ok=True)
            repaired_set = set(info["repaired_frames"])
            for f in range(info["start"], info["end"]):
                fname = f"frame_{f:04d}.png"
                dst = shot_stage / fname
                if f in repaired_set:
                    src = repaired_dir / fname
                    src_label = "repaired"
                    fhash = repaired_hashes[f]
                else:
                    src = originals_dir / fname
                    src_label = (
                        archive_source_map.get(f, f"archive:{archive_run_id}")
                        if archive_source_map
                        else f"archive:{archive_run_id}"
                    )
                    fhash = original_hashes[f]
                shutil.copyfile(src, dst)
                provenance_frames.append(
                    {"shot": sn, "frame": f, "source": src_label, "sha256": fhash}
                )

            mp4_path = outdir / f"shot_{sn:03d}.mp4"
            cmd = x264_cmd(shot_stage, info["start"], info["frame_count"], mp4_path)
            if not dry_run:
                exec_fn(cmd)
            mp4_sha = sha256_file(mp4_path) if mp4_path.is_file() else None
            provenance_shots.append(
                {
                    "shot": sn,
                    "start": info["start"],
                    "end": info["end"],
                    "frame_count": info["frame_count"],
                    "mode": info["mode"],
                    "repaired_count": len(info["repaired_frames"]),
                    "archive_count": len(info["unchanged_frames"]),
                    "mp4": mp4_path.name,
                    "mp4_sha256": mp4_sha,
                    "x264_cmd": cmd,
                }
            )

    provenance = {
        "schema_version": 1,
        "manifest": str(manifest_path),
        "manifest_sha256": manifest_sha256,
        "archive_run_id": archive_run_id,
        "width": expected_size[0],
        "height": expected_size[1],
        "fps": FPS,
        "dry_run": dry_run,
        "skipped_full_shots": skipped_full_shots,
        "shots": provenance_shots,
        "frames": provenance_frames,
    }
    prov_path = outdir / "provenance.json"
    prov_path.write_text(json.dumps(provenance, indent=2) + "\n", encoding="utf-8")
    return provenance


def _validate_cli_manifest(
    args: argparse.Namespace,
) -> tuple[list[RepairRange], str, dict[int, tuple[int, int]]]:
    return validate_manifest(
        args.manifest,
        args.manifest_sha256,
        args.shotlist,
        repo_root=args.repo_root,
        allowed_frames=EP03_DISPATCH_ALLOWED_FRAMES,
    )


def _cmd_validate(args: argparse.Namespace) -> int:
    if args.tag and not TAG_RE.match(args.tag):
        raise RepairError(f"invalid tag: {args.tag!r}")
    ranges, actual_sha, shotlist = _validate_cli_manifest(args)
    items = expand_whitelisted_frames(ranges)
    parts = partition_whitelisted_frames(items, max_workers=args.max_workers)
    shots = classify_affected_shots(ranges, shotlist)
    summary = {
        "manifest": str(args.manifest),
        "manifest_sha256": actual_sha,
        "ranges": len(ranges),
        "total_repair_frames": len(items),
        "active_workers": len(parts),
        "affected_shots": [
            {"shot": sn, "mode": info["mode"], "repaired": len(info["repaired_frames"]), "unchanged": len(info["unchanged_frames"])}
            for sn, info in shots.items()
        ],
    }
    print(json.dumps(summary, indent=2))
    return 0


def _cmd_worker(args: argparse.Namespace) -> int:
    ranges, _, _ = _validate_cli_manifest(args)
    result = run_worker(
        ranges,
        args.shard,
        args.max_workers,
        args.outdir,
        timing_out=args.timing_out,
    )
    print(json.dumps({"shard": result["shard"], "assigned": result["assigned"], "intervals": result["intervals"]}))
    return 0


def _cmd_fetch_originals(args: argparse.Namespace) -> int:
    ranges, _, shotlist = _validate_cli_manifest(args)
    shard_map = build_original_shard_map(
        args.shotlist, shard_count=MAX_WORKERS, original_plan_path=args.original_plan
    )
    report = fetch_originals_for_manifest(
        ranges,
        shotlist,
        shard_map,
        args.outdir,
        repo=args.repo,
        archive_run_id=args.archive_run_id,
    )
    if args.report_out is not None:
        args.report_out.parent.mkdir(parents=True, exist_ok=True)
        args.report_out.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(
        json.dumps(
            {
                "skipped_full_shots": report["skipped_full_shots"],
                "shards_fetched": report["shards_fetched"],
                "archive_frames": len(report["frames"]),
            }
        )
    )
    return 0


def _cmd_assemble_encode(args: argparse.Namespace) -> int:
    ranges, actual_sha, shotlist = _validate_cli_manifest(args)
    archive_source_map: dict[int, str] | None = None
    if args.archive_report is not None and args.archive_report.is_file():
        rep = json.loads(args.archive_report.read_text(encoding="utf-8"))
        archive_source_map = {
            int(k): str(v["source"]) for k, v in rep.get("frames", {}).items()
        }
    prov = assemble_and_encode(
        ranges,
        str(args.manifest),
        actual_sha,
        shotlist,
        args.repaired_dir,
        args.originals_dir,
        args.outdir,
        archive_run_id=args.archive_run_id,
        archive_source_map=archive_source_map,
        dry_run=args.dry_run,
    )
    print(
        json.dumps(
            {
                "shots_encoded": [s["shot"] for s in prov["shots"]],
                "skipped_full_shots": prov["skipped_full_shots"],
                "provenance": str(args.outdir / "provenance.json"),
            }
        )
    )
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Episode 3 surgical frame repair pipeline.")
    sub = parser.add_subparsers(dest="cmd", required=True)

    def add_common(p: argparse.ArgumentParser) -> None:
        p.add_argument("--manifest", required=True, help="Relative path to checked-in manifest JSON")
        p.add_argument("--manifest-sha256", required=True, help="Expected SHA256 hex digest of manifest")
        p.add_argument("--shotlist", type=Path, default=DEFAULT_SHOTLIST)
        p.add_argument("--repo-root", type=Path, default=None)

    pv = sub.add_parser("validate", help="Validate manifest, SHA256, and shotlist bounds.")
    add_common(pv)
    pv.add_argument("--tag", default="")
    pv.add_argument("--max-workers", type=int, default=MAX_WORKERS)
    pv.set_defaults(func=_cmd_validate)

    pw = sub.add_parser("worker", help="Render one worker's whitelisted intervals at 1080x1920.")
    add_common(pw)
    pw.add_argument("--shard", type=int, required=True)
    pw.add_argument("--max-workers", type=int, default=MAX_WORKERS)
    pw.add_argument("--outdir", type=Path, required=True)
    pw.add_argument("--timing-out", type=Path, default=None)
    pw.set_defaults(func=_cmd_worker)

    pf = sub.add_parser("fetch-originals", help="Fetch needed unchanged frames for partial shots.")
    add_common(pf)
    pf.add_argument("--outdir", type=Path, required=True)
    pf.add_argument("--repo", default=DEFAULT_REPO)
    pf.add_argument("--archive-run-id", default=DEFAULT_ARCHIVE_RUN_ID)
    pf.add_argument("--original-plan", type=Path, default=None)
    pf.add_argument("--report-out", type=Path, default=None)
    pf.set_defaults(func=_cmd_fetch_originals)

    pa = sub.add_parser("assemble-encode", help="Verify, encode affected clips only, emit provenance.")
    add_common(pa)
    pa.add_argument("--repaired-dir", type=Path, required=True)
    pa.add_argument("--originals-dir", type=Path, required=True)
    pa.add_argument("--outdir", type=Path, required=True)
    pa.add_argument("--archive-run-id", default=DEFAULT_ARCHIVE_RUN_ID)
    pa.add_argument("--archive-report", type=Path, default=None)
    pa.add_argument("--dry-run", action="store_true")
    pa.set_defaults(func=_cmd_assemble_encode)

    args = parser.parse_args(argv)
    try:
        return args.func(args)
    except RepairError as exc:
        print(f"repair error: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
