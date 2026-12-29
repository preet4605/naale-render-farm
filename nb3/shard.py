#!/usr/bin/env python3
"""Deterministic cost-weighted surgical shard runner & planner for Naale Baa 3.

Supports:
- 23 exact half-open shots matching naale-baa-3/film/src/shots.rs ([0, 1812))
- Mandatory explicit surgical `ranges` (sorted, disjoint half-open spans like
  "0-163,206-637,685-800") for workflow_dispatch / render mode (fail closed)
- Intersection with shot windows and exact clipping of chunk boundaries to the
  selected spans BEFORE costing and whole-shot A/B assignment
- Two-account whole-shot split (A=20, B=6) by greedy estimated makespan on
  the clipped surgical manifest with deterministic chunk IDs and digest
- Globally stable chunk boundaries (3f hero B18_19, 4f B17 recovery split,
  6f/12f/24f elsewhere)
- Least-loaded worker assignment (largest estimated cost first); each worker
  runs its assigned chunks in descending cost order with deterministic tie order
- Surgical recovery via exact comma-separated `only` segment starts
- Zero-render --plan dry run, --validate preflight, and --has-work worker gate

Note: Frame costs below are relative ESTIMATES ONLY from v1 run timings
(52330965284 / 52346498973) and known complex spans; replace after measured
per-chunk timing logs are collected. Never assume expected speedup before a
measured run.
"""
from __future__ import annotations

import argparse
import hashlib
import os
import re
import subprocess
import sys
import time
from dataclasses import dataclass
from pathlib import Path

W, H_PX, FPS = 1080, 1920, 24
TOTAL_FRAMES = 1812
SEG = 24  # Legacy constant retained for compatibility.
FRAME_BYTES = W * H_PX * 3

CAP_A = 20
CAP_B = 6
SPLIT_CHOICES = ("all", "A", "B")
_RANGE_TOKEN_RE = re.compile(r"^\d+-\d+$")


@dataclass(frozen=True)
class Shot:
    name: str
    start: int
    end: int
    est_cost_per_frame: float
    seg_size: int


@dataclass(frozen=True)
class Chunk:
    shot: str
    start: int
    end: int
    cost: float

    @property
    def frames(self) -> int:
        return self.end - self.start

    @property
    def chunk_id(self) -> str:
        return f"{self.start:04d}"


# Exact 23 half-open shots matching naale-baa-3/film/src/shots.rs (0..1812).
SHOTS: tuple[Shot, ...] = (
    Shot("N1", 0, 169, 10.0, 24),       # Sill card + hand (v1 shard 0: ~9.3s/f)
    Shot("B03", 169, 204, 15.0, 12),    # Two knocks + stitched bride recoil
    Shot("B04", 204, 240, 14.5, 12),    # Girl points at glass
    Shot("N_P8", 240, 300, 14.0, 12),   # Red-gold strip taut + midnight clock
    Shot("B05_HIT", 300, 336, 24.0, 12),  # Porch + lane ignite reveal
    Shot("B06", 336, 390, 62.0, 6),     # Sub-spans in SHOT_SUBSPANS (336..364, 364..390)
    Shot("N2", 390, 528, 10.0, 12),     # Sill lantern + young Dada flashback
    Shot("N_P4", 528, 636, 8.5, 12),    # RUK erase + remorseful Dada
    Shot("B10", 636, 684, 12.0, 12),    # Girl palms on glass sill
    Shot("B11", 684, 720, 14.0, 12),    # CU Dada ("Apna naam.")
    Shot("B12", 720, 792, 16.0, 12),    # Sill smear/redraw proof
    Shot("B13", 792, 852, 12.0, 12),    # Girl steps back
    Shot("B14", 852, 906, 11.0, 12),    # Kindergarten photo insert + pocket phone
    Shot("B15", 906, 984, 10.5, 12),    # Door crack + Dada startled/resolute
    Shot("B16", 984, 1014, 55.0, 6),    # Sub-span in SHOT_SUBSPANS (984..1014)
    Shot("B17", 1014, 1116, 49.0, 6),   # Sub-spans in SHOT_SUBSPANS (1014..1116)
    Shot("B18_19", 1116, 1260, 68.0, 3),  # Sub-spans in SHOT_SUBSPANS (1116..1260)
    Shot("N3", 1260, 1368, 3.5, 24),    # Call screen morph (v1 shard 14: ~2.9s/f)
    Shot("B20", 1368, 1410, 42.0, 4),   # 5400K sunlit Dada + 16-baraati dawn crowd
    Shot("B24", 1410, 1452, 42.0, 4),   # Hurt smile + ripple + lift lantern + dawn crowd
    Shot("B25", 1452, 1512, 44.0, 4),   # Unknown caller + dawn crowd
    Shot("B26", 1512, 1572, 44.0, 4),   # "Don't let them dap." + dawn crowd
    Shot("B27", 1572, 1812, 46.0, 4),   # Amber eyes, RUK, freeze, walk-off + dawn crowd
)

# Single deterministic sub-span table shared by frame_cost() and
# build_global_chunks(). Values are provisional v2 composition estimates only.
# B17 uses two 4f chunks on [1084, 1092) so 6f chunks resume cleanly at the
# recovery split points f1092 and f1098.
SHOT_SUBSPANS: dict[str, tuple[tuple[int, int, float, int], ...]] = {
    "B06": (
        (336, 364, 62.0, 6),
        (364, 390, 20.0, 12),
    ),
    "B16": (
        (984, 1014, 55.0, 6),
    ),
    "B17": (
        (1014, 1046, 49.0, 6),
        (1046, 1084, 25.0, 6),
        (1084, 1092, 43.0, 4),
        (1092, 1116, 43.0, 6),
    ),
    "B18_19": (
        (1116, 1176, 68.0, 3),
        (1176, 1218, 42.0, 6),
        (1218, 1260, 12.5, 12),
    ),
}


def _shot_spans(shot: Shot) -> tuple[tuple[int, int, float, int], ...]:
    return SHOT_SUBSPANS.get(
        shot.name,
        ((shot.start, shot.end, shot.est_cost_per_frame, shot.seg_size),),
    )


def validate_range(start: int, end: int) -> None:
    if isinstance(start, bool) or isinstance(end, bool):
        raise ValueError("start and end must be integers")
    if start < 0 or end > TOTAL_FRAMES or start >= end:
        raise ValueError(
            f"invalid frame range [{start}, {end}); expected 0 <= start < end <= {TOTAL_FRAMES}"
        )


def validate_split(split: str) -> str:
    if split not in SPLIT_CHOICES:
        raise ValueError(f"invalid split {split!r}; expected one of {SPLIT_CHOICES}")
    return split


def parse_only(only_raw: str) -> frozenset[int] | None:
    raw = only_raw.strip()
    if not raw:
        return None
    out: set[int] = set()
    for token in raw.split(","):
        tok = token.strip()
        if not tok or not tok.isdigit():
            raise ValueError(f"invalid `only` segment start {token!r} in {only_raw!r}")
        out.add(int(tok))
    return frozenset(out)


def parse_ranges(ranges_raw: str | None) -> tuple[tuple[int, int], ...]:
    """Parse mandatory sorted, disjoint half-open spans like '0-163,206-637,685-800'."""
    if ranges_raw is None or not isinstance(ranges_raw, str):
        raise ValueError("missing required `ranges` input (expected e.g. '0-163,206-637,685-800')")
    raw = ranges_raw.strip()
    if not raw:
        raise ValueError("empty `ranges` input (expected sorted disjoint half-open spans)")
    spans: list[tuple[int, int]] = []
    prev_end = -1
    for token in raw.split(","):
        tok = token.strip()
        if not tok or not _RANGE_TOKEN_RE.match(tok):
            raise ValueError(f"invalid range token {token!r} in {ranges_raw!r}; expected 'start-end'")
        s_str, e_str = tok.split("-", 1)
        s, e = int(s_str), int(e_str)
        validate_range(s, e)
        if s < prev_end:
            raise ValueError(
                f"ranges must be sorted and disjoint half-open spans: "
                f"[{s}, {e}) starts before previous end {prev_end}"
            )
        spans.append((s, e))
        prev_end = e
    return tuple(spans)


def format_ranges(ranges: tuple[tuple[int, int], ...]) -> str:
    return ",".join(f"{s}-{e}" for s, e in ranges)


def shard_range(i: int, n: int, s: int, e: int) -> tuple[int, int]:
    """Legacy equal-count [start, end) for worker i of n covering [s, e)."""
    if n <= 0:
        raise ValueError(f"total shards must be > 0, got {n}")
    if not (0 <= i < n):
        raise ValueError(f"shard index {i} out of range 0..{n - 1}")
    total = max(0, e - s)
    base, rem = divmod(total, n)
    start = s + i * base + min(i, rem)
    end = start + base + (1 if i < rem else 0)
    return start, end


def frame_cost(fr: int) -> float:
    """Return estimated relative cost for a single frame index in [0, 1812)."""
    if fr < 0 or fr >= TOTAL_FRAMES:
        raise ValueError(f"frame {fr} out of range 0..{TOTAL_FRAMES - 1}")
    for shot in SHOTS:
        if shot.start <= fr < shot.end:
            for s0, s1, cpf, _seg in _shot_spans(shot):
                if s0 <= fr < s1:
                    return cpf
            raise ValueError(f"frame {fr} not covered by subspans of {shot.name}")
    raise ValueError(f"frame {fr} not covered by SHOTS")


def range_cost(start: int, end: int) -> float:
    return sum(frame_cost(f) for f in range(start, end))


def build_global_chunks() -> tuple[Chunk, ...]:
    """Build globally stable, disjoint chunks covering [0, TOTAL_FRAMES)."""
    chunks: list[Chunk] = []
    for shot in SHOTS:
        for s0, s1, cpf, seg in _shot_spans(shot):
            for c0 in range(s0, s1, seg):
                c1 = min(c0 + seg, s1)
                chunks.append(Chunk(shot.name, c0, c1, cpf * (c1 - c0)))
    return tuple(chunks)


def clip_chunks_to_ranges(ranges: tuple[tuple[int, int], ...]) -> list[Chunk]:
    """Intersect global shot chunks with sorted disjoint spans and clip exactly."""
    if not ranges:
        raise ValueError("ranges must be non-empty")
    prev_end = -1
    for s, e in ranges:
        validate_range(s, e)
        if s < prev_end:
            raise ValueError(f"ranges must be sorted and disjoint: [{s}, {e}) < {prev_end}")
        prev_end = e

    clipped: list[Chunk] = []
    for ch in build_global_chunks():
        for r0, r1 in ranges:
            if r1 <= ch.start:
                continue
            if r0 >= ch.end:
                break
            c0 = max(ch.start, r0)
            c1 = min(ch.end, r1)
            if c0 < c1:
                clipped.append(Chunk(ch.shot, c0, c1, range_cost(c0, c1)))
    return clipped


def manifest_digest(chunks: list[Chunk]) -> str:
    """Deterministic short SHA-256 digest of a manifest's chunk boundaries."""
    payload = "\n".join(f"{c.shot}:{c.start}:{c.end}" for c in chunks).encode("utf-8")
    return hashlib.sha256(payload).hexdigest()[:12]


def assign_shots_ab_for_chunks(
    chunks: list[Chunk], cap_a: int = CAP_A, cap_b: int = CAP_B
) -> dict[str, str]:
    """Assign each whole shot present in `chunks` to A or B using clipped costs."""
    if cap_a <= 0 or cap_b <= 0:
        raise ValueError(f"farm capabilities must be > 0, got A={cap_a}, B={cap_b}")
    cost_by_shot: dict[str, float] = {}
    start_by_shot: dict[str, int] = {}
    for ch in chunks:
        cost_by_shot[ch.shot] = cost_by_shot.get(ch.shot, 0.0) + ch.cost
        if ch.shot not in start_by_shot or ch.start < start_by_shot[ch.shot]:
            start_by_shot[ch.shot] = ch.start

    acc_a = 0.0
    acc_b = 0.0
    owners: dict[str, str] = {}
    ranked = sorted(
        cost_by_shot.keys(),
        key=lambda name: (-cost_by_shot[name], start_by_shot[name], name),
    )
    for name in ranked:
        cost = cost_by_shot[name]
        proj_a = (acc_a + cost) / cap_a
        proj_b = (acc_b + cost) / cap_b
        if proj_a <= proj_b:
            owners[name] = "A"
            acc_a += cost
        else:
            owners[name] = "B"
            acc_b += cost
    return owners


def assign_shots_ab(cap_a: int = CAP_A, cap_b: int = CAP_B) -> dict[str, str]:
    """Assign each whole shot to account A or B over the full timeline."""
    return assign_shots_ab_for_chunks(list(build_global_chunks()), cap_a, cap_b)


def select_chunks_for_ranges(
    ranges: tuple[tuple[int, int], ...],
    *,
    split: str = "all",
    only_set: frozenset[int] | None = None,
) -> tuple[list[Chunk], dict[str, str], list[Chunk]]:
    """Clip chunks to `ranges` BEFORE costing and whole-shot A/B assignment.

    Returns (selected_chunks, shot_owners, full_clipped_manifest).
    """
    validate_split(split)
    manifest = clip_chunks_to_ranges(ranges)
    owners = assign_shots_ab_for_chunks(manifest)

    selected = [
        ch for ch in manifest if split == "all" or owners[ch.shot] == split
    ]

    if only_set is not None:
        valid_starts = {ch.start for ch in selected}
        missing = sorted(only_set - valid_starts)
        if missing:
            raise ValueError(
                f"`only` contains segment start(s) not present in ranges={format_ranges(ranges)} "
                f"for split={split}: {missing}"
            )
        selected = [ch for ch in selected if ch.start in only_set]

    return selected, owners, manifest


def select_chunks(
    start: int,
    end: int,
    *,
    split: str = "all",
    only_set: frozenset[int] | None = None,
) -> list[Chunk]:
    """Return clipped chunks for a single [start, end) range and `split`."""
    validate_range(start, end)
    selected, _owners, _manifest = select_chunks_for_ranges(
        ((start, end),), split=split, only_set=only_set
    )
    return selected


def schedule_workers(chunks: list[Chunk], total_workers: int) -> list[list[Chunk]]:
    """Greedy least-loaded worker packing (largest estimated cost first).

    Keeps assigned chunks in descending cost order with deterministic tie order
    so each worker runs its most expensive chunks first.
    """
    if total_workers <= 0:
        raise ValueError(f"total workers must be > 0, got {total_workers}")
    loads = [0.0] * total_workers
    buckets: list[list[Chunk]] = [[] for _ in range(total_workers)]
    for ch in sorted(chunks, key=lambda c: (-c.cost, c.start, c.end, c.shot)):
        best = min(range(total_workers), key=lambda i: (loads[i], i))
        buckets[best].append(ch)
        loads[best] += ch.cost
    return buckets


def old_equal_estimates(start: int, end: int, total_workers: int) -> list[float]:
    """Estimated per-worker loads under legacy v1 equal-count sharding."""
    validate_range(start, end)
    if total_workers <= 0:
        raise ValueError(f"total workers must be > 0, got {total_workers}")
    loads: list[float] = []
    for i in range(total_workers):
        a, z = shard_range(i, total_workers, start, end)
        loads.append(range_cost(a, z) if a < z else 0.0)
    return loads


def format_plan(
    *,
    ranges: tuple[tuple[int, int], ...] | None = None,
    start: int = 0,
    end: int = TOTAL_FRAMES,
    split: str,
    total_workers: int,
    only_set: frozenset[int] | None,
) -> str:
    if ranges is None:
        validate_range(start, end)
        resolved_ranges: tuple[tuple[int, int], ...] = ((start, end),)
    else:
        resolved_ranges = ranges

    chunks, owners, manifest = select_chunks_for_ranges(
        resolved_ranges, split=split, only_set=only_set
    )
    digest = manifest_digest(manifest)
    buckets = schedule_workers(chunks, total_workers)
    new_loads = [sum(c.cost for c in b) for b in buckets]
    total_cost = sum(new_loads)
    new_max = max(new_loads) if new_loads else 0.0
    new_min = min(new_loads) if new_loads else 0.0
    avg_load = (total_cost / total_workers) if total_workers else 0.0
    active_workers = sum(1 for b in buckets if b)

    lines: list[str] = [
        f"PLAN (ESTIMATES ONLY) ranges={format_ranges(resolved_ranges)} "
        f"manifest={digest} split={split} workers={total_workers} "
        f"(active={active_workers}, empty={total_workers - active_workers})"
        + (f" only={sorted(only_set)}" if only_set is not None else ""),
        f"Manifest chunks={len(manifest)} frames={sum(c.frames for c in manifest)} | "
        f"Selected chunks={len(chunks)} frames={sum(c.frames for c in chunks)} "
        f"est_cost={total_cost:.1f}",
        f"New schedule est_load: min={new_min:.1f} avg={avg_load:.1f} max={new_max:.1f} "
        f"ratio={((new_max / avg_load) if avg_load else 0.0):.2f}x",
    ]
    if (
        resolved_ranges == ((0, TOTAL_FRAMES),)
        and split == "all"
        and only_set is None
    ):
        old_loads = old_equal_estimates(0, TOTAL_FRAMES, total_workers)
        old_max = max(old_loads) if old_loads else 0.0
        old_min = min(old_loads) if old_loads else 0.0
        old_avg = (sum(old_loads) / total_workers) if total_workers else 0.0
        ratio_cmp = (old_max / new_max) if new_max else 0.0
        lines.append(
            f"Old v1 equal-count est_load: min={old_min:.1f} avg={old_avg:.1f} max={old_max:.1f} "
            f"ratio={((old_max / old_avg) if old_avg else 0.0):.2f}x "
            f"(est max-load ratio: {ratio_cmp:.2f}x, NOT a guaranteed speedup)"
        )

    lines.append("")
    lines.append("Shot owners (A=20, B=6, clipped costs):")
    shot_chunks: dict[str, list[Chunk]] = {}
    for ch in manifest:
        shot_chunks.setdefault(ch.shot, []).append(ch)
    for sh in SHOTS:
        sc = shot_chunks.get(sh.name)
        if not sc:
            continue
        owner = owners[sh.name] if split != "all" else "ALL"
        s_frames = sum(c.frames for c in sc)
        s_cost = sum(c.cost for c in sc)
        s_spans = ",".join(f"{c.start}:{c.end}" for c in sc)
        lines.append(
            f"  {sh.name:8s} ({s_frames:3d}f) owner={owner:3s} est_cost={s_cost:6.1f}  "
            f"[{s_spans}]"
        )

    lines.append("")
    lines.append("Worker assignments:")
    for i, bucket in enumerate(buckets):
        w_cost = sum(c.cost for c in bucket)
        w_frames = sum(c.frames for c in bucket)
        spans = ", ".join(f"{c.chunk_id}:{c.start}-{c.end}({c.shot})" for c in bucket)
        lines.append(f"  w{i:02d}: {w_frames:3d}f est={w_cost:6.1f}  [{spans}]")
    return "\n".join(lines)


def _read_exact(stream, size: int) -> bytes:
    chunks: list[bytes] = []
    remaining = size
    while remaining > 0:
        chunk = stream.read(remaining)
        if not chunk:
            break
        chunks.append(chunk)
        remaining -= len(chunk)
    return b"".join(chunks)


def render_chunk(
    c0: int,
    c1: int,
    *,
    root: Path,
    out_dir: Path,
    ffmpeg: str,
    env: dict[str, str],
) -> Path:
    import cv2
    import numpy as np

    if str(root) not in sys.path:
        sys.path.insert(0, str(root))
    import captions

    naale_bin = root / "target" / "release" / "naale"
    out_mp4 = out_dir / f"{c0:04d}.mp4"
    tmp_mp4 = out_dir / f".{c0:04d}.tmp.mp4"

    t0 = time.monotonic()
    print(f"[shard] rendering frames [{c0}, {c1}) ({c1 - c0} frames) -> {out_mp4.name}", flush=True)

    naale_cmd = [str(naale_bin), str(c0), str(c1), str(W), str(H_PX), "1"]
    ffmpeg_cmd = [
        ffmpeg,
        "-y",
        "-loglevel",
        "error",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgb24",
        "-s",
        f"{W}x{H_PX}",
        "-r",
        str(FPS),
        "-i",
        "-",
        "-vf",
        "scale=out_color_matrix=bt709:out_range=tv",
        "-c:v",
        "libx264",
        "-preset",
        "medium",
        "-crf",
        "18",
        "-maxrate",
        "14M",
        "-bufsize",
        "28M",
        "-pix_fmt",
        "yuv420p",
        "-colorspace",
        "bt709",
        "-color_primaries",
        "bt709",
        "-color_trc",
        "bt709",
        "-video_track_timescale",
        "12288",
        "-movflags",
        "+faststart",
        str(tmp_mp4),
    ]

    naale_proc = subprocess.Popen(naale_cmd, stdout=subprocess.PIPE, env=env, cwd=root)
    ff_proc = subprocess.Popen(ffmpeg_cmd, stdin=subprocess.PIPE)
    assert naale_proc.stdout is not None
    assert ff_proc.stdin is not None

    try:
        for f in range(c0, c1):
            raw = _read_exact(naale_proc.stdout, FRAME_BYTES)
            if len(raw) != FRAME_BYTES:
                raise RuntimeError(
                    f"naale ended early at frame {f}: got {len(raw)} bytes, expected {FRAME_BYTES}"
                )
            im = np.frombuffer(raw, dtype=np.uint8).reshape((H_PX, W, 3))
            im = cv2.addWeighted(im, 1.12, cv2.GaussianBlur(im, (0, 0), 1.6), -0.12, 0)
            im = captions.draw(im.copy(), f)
            ff_proc.stdin.write(im.tobytes())
    finally:
        naale_proc.stdout.close()
        ff_proc.stdin.close()

    naale_rc = naale_proc.wait()
    ff_rc = ff_proc.wait()
    if naale_rc != 0:
        tmp_mp4.unlink(missing_ok=True)
        raise RuntimeError(f"naale failed with exit code {naale_rc} on [{c0}, {c1})")
    if ff_rc != 0:
        tmp_mp4.unlink(missing_ok=True)
        raise RuntimeError(f"ffmpeg failed with exit code {ff_rc} on [{c0}, {c1})")

    tmp_mp4.replace(out_mp4)
    dt = time.monotonic() - t0
    print(f"[shard] done [{c0}, {c1}) in {dt:.1f}s -> {out_mp4.name}", flush=True)
    return out_mp4


def _build_plan_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(description="Naale Baa 3 cost-weighted shard planner")
    p.add_argument("--plan", action="store_true", help="Print schedule without rendering")
    p.add_argument("--ranges", default=None, help="Sorted disjoint half-open spans, e.g. 0-163,206-637")
    p.add_argument("--split", choices=SPLIT_CHOICES, default="all")
    p.add_argument("--workers", type=int, default=CAP_A)
    p.add_argument("--start", type=int, default=None, help="CLI dry-run only (default 0 when --ranges omitted)")
    p.add_argument("--end", type=int, default=None, help="CLI dry-run only (default 1812 when --ranges omitted)")
    p.add_argument("--only", default="", help="Comma-separated exact clipped segment starts")
    return p


def _build_validate_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(description="Validate mandatory surgical ranges (fail closed)")
    p.add_argument("--validate", action="store_true")
    p.add_argument("--ranges", default=None, help="Required sorted disjoint half-open spans")
    p.add_argument("--split", choices=SPLIT_CHOICES, default="all")
    p.add_argument("--only", default="", help="Comma-separated exact clipped segment starts")
    return p


def _parse_worker_args(
    argv: list[str], *, allow_has_work: bool = False
) -> tuple[int, int, tuple[tuple[int, int], ...], frozenset[int] | None, str]:
    p = argparse.ArgumentParser(
        usage="shard.py --ranges <csv> [--split {all,A,B}] [--only <csv>] <index> <total>"
    )
    if allow_has_work:
        p.add_argument("--has-work", action="store_true")
    p.add_argument("--ranges", default=None, help="Required sorted disjoint half-open spans")
    p.add_argument("--split", choices=SPLIT_CHOICES, default="all")
    p.add_argument("--only", default="", help="Comma-separated exact clipped segment starts")
    p.add_argument("index", type=int)
    p.add_argument("total", type=int)
    ns = p.parse_args(argv)
    if ns.total <= 0:
        raise ValueError(f"total shards must be > 0, got {ns.total}")
    if not (0 <= ns.index < ns.total):
        raise ValueError(f"shard index {ns.index} out of range 0..{ns.total - 1}")
    ranges = parse_ranges(ns.ranges)
    only_set = parse_only(ns.only)
    return ns.index, ns.total, ranges, only_set, ns.split


def main(argv: list[str]) -> int:
    args = argv[1:]
    try:
        if "--plan" in args:
            ns = _build_plan_parser().parse_args(args)
            if ns.ranges is not None and (ns.start is not None or ns.end is not None):
                raise ValueError("cannot combine --ranges with --start/--end")
            ranges = parse_ranges(ns.ranges) if ns.ranges is not None else None
            start = 0 if ns.start is None else ns.start
            end = TOTAL_FRAMES if ns.end is None else ns.end
            only_set = parse_only(ns.only)
            print(
                format_plan(
                    ranges=ranges,
                    start=start,
                    end=end,
                    split=ns.split,
                    total_workers=ns.workers,
                    only_set=only_set,
                )
            )
            return 0

        if "--validate" in args:
            ns = _build_validate_parser().parse_args(args)
            ranges = parse_ranges(ns.ranges)
            only_set = parse_only(ns.only)
            selected, _owners, manifest = select_chunks_for_ranges(
                ranges, split=ns.split, only_set=only_set
            )
            print(
                f"[shard] valid ranges={format_ranges(ranges)} manifest={manifest_digest(manifest)} "
                f"split={ns.split} manifest_chunks={len(manifest)} "
                f"selected_chunks={len(selected)} selected_frames={sum(c.frames for c in selected)}",
                flush=True,
            )
            return 0

        if "--has-work" in args:
            idx, total, ranges, only_set, split = _parse_worker_args(args, allow_has_work=True)
            selected, _owners, _manifest = select_chunks_for_ranges(
                ranges, split=split, only_set=only_set
            )
            assigned = schedule_workers(selected, total)[idx]
            has_work = "true" if assigned else "false"
            print(f"has_work={has_work}")
            print(f"assigned_chunks={len(assigned)}")
            print(f"assigned_frames={sum(c.frames for c in assigned)}")
            return 0

        idx, total, ranges, only_set, split = _parse_worker_args(args)
        selected, _owners, manifest = select_chunks_for_ranges(
            ranges, split=split, only_set=only_set
        )
        buckets = schedule_workers(selected, total)
    except SystemExit as exc:
        return int(exc.code or 0)
    except ValueError as exc:
        print(f"[shard] error: {exc}", file=sys.stderr)
        return 2

    assigned = buckets[idx]
    total_f = sum(c.frames for c in assigned)
    total_c = sum(c.cost for c in assigned)
    print(
        f"[shard {idx}/{total} split={split} manifest={manifest_digest(manifest)}] "
        f"ranges={format_ranges(ranges)} assigned {len(assigned)} chunks "
        f"({total_f} frames, est_cost={total_c:.1f})",
        flush=True,
    )
    if not assigned:
        return 0

    root = Path(__file__).resolve().parent
    out_dir = root / "out"
    out_dir.mkdir(parents=True, exist_ok=True)

    ffmpeg = os.environ.get("FFMPEG", "ffmpeg")
    env = os.environ.copy()
    env["NAALE_ASSETS"] = str(root / "assets")

    for ch in assigned:
        render_chunk(ch.start, ch.end, root=root, out_dir=out_dir, ffmpeg=ffmpeg, env=env)

    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
