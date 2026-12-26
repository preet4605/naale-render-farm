#!/usr/bin/env python3
"""Divide Episode 2 frames evenly across COUNT machines (shards).

Usage:
    python3 ep02/pipeline/shard.py SHARD COUNT W H [--shots a,b,c] [--outdir DIR]
"""
from __future__ import annotations

import argparse
import sys
from pathlib import Path

PIPELINE_DIR = Path(__file__).resolve().parent
if str(PIPELINE_DIR) not in sys.path:
    sys.path.insert(0, str(PIPELINE_DIR))

from render_shot import render_frame
from shotlib import ShotError, load_shot, load_shotlist


def assign_shard(items: list[tuple[int, int]], shard: int, count: int) -> list[tuple[int, int]]:
    if count <= 0:
        raise ShotError(f"COUNT must be > 0, got {count}")
    if not (0 <= shard < count):
        raise ShotError(f"SHARD ({shard}) must be in 0..{count - 1}")
    return [item for idx, item in enumerate(items) if idx % count == shard]


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Render one shard of Episode 2 frames.")
    parser.add_argument("shard", type=int)
    parser.add_argument("count", type=int)
    parser.add_argument("w", type=int)
    parser.add_argument("h", type=int)
    parser.add_argument("--shots", type=str, default=None, help="comma-separated shot numbers")
    parser.add_argument("--outdir", type=str, default="ep02/renders")
    args = parser.parse_args(argv)

    try:
        sl = load_shotlist()
        wanted = None
        if args.shots:
            wanted = {int(x.strip()) for x in args.shots.split(",") if x.strip()}

        all_items: list[tuple[int, int]] = []
        starts: dict[int, int] = {}
        for entry in sl:
            sn = int(entry["shot"])
            if wanted is not None and sn not in wanted:
                continue
            s, e = int(entry["start"]), int(entry["end"])
            starts[sn] = s
            for f in range(s, e):
                all_items.append((sn, f))

        mine = assign_shard(all_items, args.shard, args.count)
        outdir = Path(args.outdir)
        outdir.mkdir(parents=True, exist_ok=True)
        loaded: dict[int, dict] = {}
        failed: list[tuple[int, int]] = []
        for sn, f in mine:
            if sn not in loaded:
                loaded[sn] = load_shot(sn)
            out_path = outdir / f"frame_{f:04d}.png"
            try:
                dt = render_frame(loaded[sn], f, args.w, args.h, out_path, shot_start=starts[sn])
            except ShotError as exc:
                # Keep the other shots; the run still ends as failed.
                failed.append((sn, f))
                print(f"error: shot {sn} frame {f:04d}: {exc}", file=sys.stderr)
                continue
            print(f"shard {args.shard}/{args.count}: shot {sn} frame {f:04d} -> {out_path} ({dt:.2f}s)")
        if failed:
            print(f"error: {len(failed)} frame(s) failed: {failed}", file=sys.stderr)
            return 2
        return 0
    except ShotError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
