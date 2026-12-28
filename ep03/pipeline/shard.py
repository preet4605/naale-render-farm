#!/usr/bin/env python3
"""Divide Episode 3 frames evenly by weight across COUNT machines (shards).

Usage:
    python3 ep03/pipeline/shard.py SHARD COUNT W H [--shots a,b,c] [--outdir DIR] [--reuse-dir DIR]
"""
from __future__ import annotations

import argparse
import shutil
import sys
from pathlib import Path
from typing import Any

PIPELINE_DIR = Path(__file__).resolve().parent
if str(PIPELINE_DIR) not in sys.path:
    sys.path.insert(0, str(PIPELINE_DIR))

from render_shot import render_frame
from shotlib import ShotError, load_shot, load_shotlist, sample_times


def frame_weight(shot: dict[str, Any], frame: int) -> float:
    """Estimated cost of rendering (shot, frame): sample count + 0.3 * character count."""
    n_samples = len(sample_times(shot, frame))
    n_chars = len(shot.get("characters") or [])
    return float(n_samples) + 0.3 * float(n_chars)


def plan_shards(
    items: list[tuple[int, int]],
    count: int,
    weights: dict[tuple[int, int], float] | list[float] | None = None,
) -> tuple[list[list[tuple[int, int]]], list[float]]:
    """Assign each (shot, frame) to a shard greedily (LPT) so loads stay balanced.

    Sorts by weight descending with (shot, frame) ascending as the tie-breaker,
    gives each item to the machine with the smallest sum so far (lowest index on
    a tie), and returns each machine's list sorted in film order (frame, shot).
    """
    if count <= 0:
        raise ShotError(f"COUNT must be > 0, got {count}")

    weighted: list[tuple[float, int, int]] = []
    if weights is None:
        for sn, f in items:
            weighted.append((1.0, sn, f))
    elif isinstance(weights, dict):
        for sn, f in items:
            weighted.append((float(weights.get((sn, f), 1.0)), sn, f))
    else:
        if len(weights) != len(items):
            raise ShotError(f"weights length ({len(weights)}) != items length ({len(items)})")
        for (sn, f), w in zip(items, weights):
            weighted.append((float(w), sn, f))

    weighted.sort(key=lambda x: (-x[0], x[1], x[2]))

    loads = [0.0] * count
    buckets: list[list[tuple[int, int]]] = [[] for _ in range(count)]
    for w, sn, f in weighted:
        best = min(range(count), key=lambda i: (loads[i], i))
        loads[best] += w
        buckets[best].append((sn, f))

    for bucket in buckets:
        bucket.sort(key=lambda x: (x[1], x[0]))

    return buckets, loads


def assign_shard(
    items: list[tuple[int, int]],
    shard: int,
    count: int,
    weights: dict[tuple[int, int], float] | list[float] | None = None,
) -> list[tuple[int, int]]:
    if count <= 0:
        raise ShotError(f"COUNT must be > 0, got {count}")
    if not (0 <= shard < count):
        raise ShotError(f"SHARD ({shard}) must be in 0..{count - 1}")
    buckets, _ = plan_shards(items, count, weights=weights)
    return buckets[shard]


FULL_SIZE = (1080, 1920)


def valid_full_frame(path: Path) -> bool:
    from PIL import Image, ImageStat

    try:
        if path.is_symlink() or not path.is_file():
            return False
        # Pillow verify() stops before checking the final IEND checksum.
        with path.open("rb") as stream:
            stream.seek(-12, 2)
            if stream.read() != bytes.fromhex("00000000 49454e44 ae426082"):
                return False
        with Image.open(path, formats=["PNG"]) as image:
            if image.size != FULL_SIZE or image.is_animated:
                return False
            image.verify()
        with Image.open(path) as image:
            image.load()
            return max(ImageStat.Stat(image.convert("RGB")).stddev) >= 0.5
    except Exception:
        # A damaged artifact is a cache miss. Output and renderer errors still fail.
        return False


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Render one shard of Episode 3 frames.")
    parser.add_argument("shard", type=int)
    parser.add_argument("count", type=int)
    parser.add_argument("w", type=int)
    parser.add_argument("h", type=int)
    parser.add_argument("--shots", type=str, default=None, help="comma-separated shot numbers")
    parser.add_argument("--outdir", type=str, default="ep03/renders/frames")
    parser.add_argument("--reuse-dir", type=Path, help="prior shard artifact root")
    args = parser.parse_args(argv)

    try:
        if args.count <= 0:
            raise ShotError(f"COUNT must be > 0, got {args.count}")
        if not (0 <= args.shard < args.count):
            raise ShotError(f"SHARD ({args.shard}) must be in 0..{args.count - 1}")

        sl = sorted(load_shotlist(), key=lambda e: int(e["start"]))
        wanted = None
        if args.shots:
            wanted = {int(x.strip()) for x in args.shots.split(",") if x.strip()}

        all_items: list[tuple[int, int]] = []
        starts: dict[int, int] = {}
        loaded: dict[int, dict[str, Any]] = {}
        weights: dict[tuple[int, int], float] = {}

        for entry in sl:
            sn = int(entry["shot"])
            if wanted is not None and sn not in wanted:
                continue
            s, e = int(entry["start"]), int(entry["end"])
            starts[sn] = s
            shot_data = load_shot(sn)
            loaded[sn] = shot_data
            for f in range(s, e):
                all_items.append((sn, f))
                weights[(sn, f)] = frame_weight(shot_data, f)

        buckets, loads = plan_shards(all_items, args.count, weights=weights)
        if loads:
            print(
                f"shard plan: count={args.count} items={len(all_items)} "
                f"min_sum={min(loads):.2f} max_sum={max(loads):.2f}"
            )
        mine = buckets[args.shard]

        outdir = Path(args.outdir)
        outdir.mkdir(parents=True, exist_ok=True)
        failed: list[tuple[int, int]] = []
        reused = 0
        for sn, f in mine:
            out_path = outdir / f"frame_{f:04d}.png"
            if (args.reuse_dir is not None and (args.w, args.h) == FULL_SIZE
                    and sn != 330 and not loaded[sn].get("dof")):
                candidates = (args.reuse_dir / "frames" / out_path.name, args.reuse_dir / out_path.name)
                prior = next((path for path in candidates if valid_full_frame(path)), None)
                if prior is not None:
                    shutil.copyfile(prior, out_path)
                    reused += 1
                    continue
            try:
                dt = render_frame(loaded[sn], f, args.w, args.h, out_path, shot_start=starts[sn])
            except (ShotError, ValueError) as exc:
                # Keep the other frames; the run still ends as failed.
                failed.append((sn, f))
                print(f"error: shot {sn} frame {f:04d}: {exc}", file=sys.stderr)
                continue
            print(f"shard {args.shard}/{args.count}: shot {sn} frame {f:04d} -> {out_path} ({dt:.2f}s)")
        if args.reuse_dir is not None:
            print(f"shard {args.shard}: reused {reused}/{len(mine)}, render attempts {len(mine) - reused}")
        if failed:
            print(f"error: {len(failed)} frame(s) failed: {failed}", file=sys.stderr)
            return 2
        return 0
    except ShotError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
