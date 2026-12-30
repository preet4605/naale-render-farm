#!/usr/bin/env python3
"""Even load balancer for Episode 5 farm rendering.

Splits frames across COUNT machines using measured seconds per shot from
ep06/farm/seconds.json ({shot: seconds per frame at 1080x1920}).
Neighbouring frames of one shot stay together in runs of at least MIN_RUN (6)
where possible so per-shot model caches stay warm.

Usage:
    python -B ep06/pipeline/balance.py --plan --shots 501,502 --machines 20
    python -B ep06/pipeline/balance.py SHARD COUNT W H --shots 501,502 --outdir out/frames
"""
from __future__ import annotations

import argparse
import json
import sys
import time
from pathlib import Path
from typing import Any

PIPELINE_DIR = Path(__file__).resolve().parent
if str(PIPELINE_DIR) not in sys.path:
    sys.path.insert(0, str(PIPELINE_DIR))

DEFAULT_SECONDS_PATH = PIPELINE_DIR.parent / "farm" / "seconds.json"
DEFAULT_ESTIMATE_S = 35.0
MIN_RUN = 6


def load_seconds(path: Path | None = None) -> dict[int, float]:
    p = path or DEFAULT_SECONDS_PATH
    if not p.is_file():
        return {}
    raw = json.loads(p.read_text(encoding="utf-8"))
    out: dict[int, float] = {}
    for k, v in raw.items():
        try:
            out[int(k)] = max(0.1, float(v))
        except (TypeError, ValueError):
            continue
    return out


def make_runs(
    items: list[tuple[int, int]],
    seconds_by_shot: dict[int, float],
    default_s: float = DEFAULT_ESTIMATE_S,
    min_run: int = MIN_RUN,
    max_run: int | None = None,
) -> list[tuple[float, int, list[tuple[int, int]]]]:
    """Group neighbouring frames of one shot into runs of >= min_run where possible."""
    if not items:
        return []
    # Group contiguous frames per shot
    grouped: list[list[tuple[int, int]]] = []
    cur: list[tuple[int, int]] = [items[0]]
    for sn, f in items[1:]:
        prev_sn, prev_f = cur[-1]
        if sn == prev_sn and f == prev_f + 1:
            cur.append((sn, f))
        else:
            grouped.append(cur)
            cur = [(sn, f)]
    grouped.append(cur)

    # Split very long runs into chunks so slow shots spread across machines
    runs: list[tuple[float, int, list[tuple[int, int]]]] = []
    for grp in grouped:
        sn = grp[0][0]
        spf = float(seconds_by_shot.get(sn, default_s))
        chunk_sz = max_run if (max_run is not None and max_run >= min_run) else len(grp)
        idx = 0
        while idx < len(grp):
            rem = len(grp) - idx
            if rem <= chunk_sz:
                chunk = grp[idx:]
                idx = len(grp)
            elif rem - chunk_sz < min_run:
                # Avoid leaving a tiny tail smaller than min_run
                half = max(min_run, rem // 2)
                chunk = grp[idx : idx + half]
                idx += half
            else:
                chunk = grp[idx : idx + chunk_sz]
                idx += chunk_sz
            runs.append((spf * len(chunk), sn, chunk))
    return runs


def plan_balanced_shards(
    items: list[tuple[int, int]],
    count: int,
    seconds_by_shot: dict[int, float] | None = None,
    default_s: float = DEFAULT_ESTIMATE_S,
    min_run: int = MIN_RUN,
) -> tuple[list[list[tuple[int, int]]], list[float]]:
    """Assign frame runs to COUNT machines so slowest <= 1.10 * average where possible."""
    if count <= 0:
        raise ValueError(f"count must be > 0, got {count}")
    if not items:
        return [[] for _ in range(count)], [0.0] * count

    sec = seconds_by_shot or {}
    total_s = sum(float(sec.get(sn, default_s)) for sn, _ in items)
    avg_s = total_s / count

    # Choose a max_run so chunks are small enough for tight load balance, while staying >= min_run
    best_buckets: list[list[tuple[int, int]]] = [[] for _ in range(count)]
    best_loads: list[float] = [0.0] * count

    # Try progressively smaller chunk sizes (never splitting below min_run if possible)
    max_len = max(1, len(items))
    candidates = [None, max(min_run, 24), max(min_run, 12), max(min_run, 6), min_run]
    for mrun in candidates:
        runs = make_runs(items, sec, default_s=default_s, min_run=min_run, max_run=mrun)
        runs.sort(key=lambda r: (-r[0], r[1], r[2][0][1]))
        loads = [0.0] * count
        buckets: list[list[tuple[int, int]]] = [[] for _ in range(count)]
        for cost, _sn, chunk in runs:
            best = min(range(count), key=lambda i: (loads[i], i))
            loads[best] += cost
            buckets[best].extend(chunk)
        for b in buckets:
            b.sort(key=lambda x: (x[1], x[0]))
        best_buckets, best_loads = buckets, loads
        if avg_s > 0 and max(loads) <= avg_s * 1.10:
            break

    # Final fallback: if a slow shot still pushes max > 1.10 * avg, allow single-frame splitting
    if avg_s > 0 and max(best_loads) > avg_s * 1.10 and max_len >= count:
        runs = make_runs(items, sec, default_s=default_s, min_run=1, max_run=1)
        runs.sort(key=lambda r: (-r[0], r[1], r[2][0][1]))
        loads = [0.0] * count
        buckets = [[] for _ in range(count)]
        for cost, _sn, chunk in runs:
            best = min(range(count), key=lambda i: (loads[i], i))
            loads[best] += cost
            buckets[best].extend(chunk)
        for b in buckets:
            b.sort(key=lambda x: (x[1], x[0]))
        if max(loads) < max(best_loads):
            best_buckets, best_loads = buckets, loads

    return best_buckets, best_loads


def format_plan_table(
    buckets: list[list[tuple[int, int]]],
    loads: list[float],
) -> str:
    lines = [f"{'Machine':>7}  {'Frames':>6}  {'Est (s)':>8}  Shots"]
    lines.append("-" * 60)
    for idx, (b, ld) in enumerate(zip(buckets, loads)):
        shots = sorted({sn for sn, _ in b})
        s_txt = ",".join(str(s) for s in shots)
        lines.append(f"{idx:>7}  {len(b):>6}  {ld:>8.1f}  {s_txt}")
    if loads:
        avg = sum(loads) / len(loads)
        ratio = (max(loads) / avg) if avg > 0 else 1.0
        lines.append("-" * 60)
        lines.append(f"Total frames: {sum(len(b) for b in buckets)} | avg={avg:.1f}s | max={max(loads):.1f}s | max/avg={ratio:.3f}")
    return "\n".join(lines)


def _load_shotlist_items(shots_arg: str | None) -> tuple[list[tuple[int, int]], dict[int, int]]:
    from shotlib import load_shotlist

    sl = sorted(load_shotlist(), key=lambda e: int(e["start"]))
    wanted = {int(x.strip()) for x in shots_arg.split(",") if x.strip()} if shots_arg else None
    todo_path = Path(__file__).resolve().parents[1] / "farm/todo.json"  # only these frames, when the file is there
    todo = set(json.loads(todo_path.read_text())) if todo_path.is_file() else None
    items: list[tuple[int, int]] = []
    starts: dict[int, int] = {}
    for entry in sl:
        sn = int(entry["shot"])
        if wanted is not None and sn not in wanted:
            continue
        s, e = int(entry["start"]), int(entry["end"])
        starts[sn] = s
        for f in range(s, e):
            if todo is None or f in todo:
                items.append((sn, f))
    return items, starts


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Balance Episode 5 frames across farm machines.")
    ap.add_argument("shard", nargs="?", type=int, default=0)
    ap.add_argument("count", nargs="?", type=int, default=20)
    ap.add_argument("w", nargs="?", type=int, default=1080)
    ap.add_argument("h", nargs="?", type=int, default=1920)
    ap.add_argument("--shots", default=None, help="comma-separated shot numbers")
    ap.add_argument("--seconds", type=Path, default=DEFAULT_SECONDS_PATH, help="path to seconds.json")
    ap.add_argument("--outdir", type=Path, default=Path("out/frames"))
    ap.add_argument("--timing-out", type=Path, default=None, help="write measured seconds per shot JSON")
    ap.add_argument("--plan", action="store_true", help="only print the plan table")
    args = ap.parse_args(argv)

    sec = load_seconds(args.seconds)
    items, starts = _load_shotlist_items(args.shots)
    buckets, loads = plan_balanced_shards(items, args.count, seconds_by_shot=sec)
    print(format_plan_table(buckets, loads))
    if args.plan:
        return 0

    from render_shot import render_frame
    from shotlib import ShotError, load_shot

    mine = buckets[args.shard]
    args.outdir.mkdir(parents=True, exist_ok=True)
    loaded: dict[int, dict[str, Any]] = {}
    shot_times: dict[int, list[float]] = {}
    failed: list[tuple[int, int]] = []
    t_all = time.time()
    for sn, f in mine:
        if sn not in loaded:
            loaded[sn] = load_shot(sn)
        out_path = args.outdir / f"frame_{f:04d}.png"
        if out_path.is_file():
            continue  # second attempt keeps finished frames
        try:
            dt = render_frame(loaded[sn], f, args.w, args.h, out_path, shot_start=starts[sn])
            shot_times.setdefault(sn, []).append(dt)
            print(f"shard {args.shard}/{args.count}: shot {sn} frame {f:04d} -> {out_path} ({dt:.2f}s)")
        except Exception as exc:  # one broken shot must not stop the others
            failed.append((sn, f))
            print(f"error: shot {sn} frame {f:04d}: {exc}", file=sys.stderr)

    if args.timing_out is not None:
        args.timing_out.parent.mkdir(parents=True, exist_ok=True)
        report = {
            "shard": args.shard,
            "frames": len(mine),
            "wall_s": round(time.time() - t_all, 3),
            "seconds_per_frame_by_shot": {
                str(sn): round(sum(ts) / len(ts), 3) for sn, ts in sorted(shot_times.items())
            },
        }
        args.timing_out.write_text(json.dumps(report, indent=2), encoding="utf-8")

    if failed:
        print(f"error: {len(failed)} frame(s) failed: {failed}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
