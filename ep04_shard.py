#!/usr/bin/env python3
"""Render film frames of Episode 4. usage: ep04_shard.py SHARD TOTAL WIDTH HEIGHT START END [WORKERS]

shots/ep04/shots.json: [name, start, end) rows. shots/ep04/farm.json: {"shots": [...] or "all", "check": bool}
(check = 3 frames per shot). Frames are named by film frame. Finished frames are skipped.
"""
import json, os, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

shard, total, w, h, start, end = map(int, sys.argv[1:7])
workers = int(sys.argv[7]) if len(sys.argv) > 7 else 2
root = Path(__file__).resolve().parent
scenes = root / "shots" / "ep04"
out = Path(os.environ.get("OUT", root / "out" / "frames")).resolve()
out.mkdir(parents=True, exist_ok=True)
sculta = str(Path(os.environ.get("SCULTA", "bin/sculta")).resolve())
plan = json.loads(Path(os.environ.get("PLAN", scenes / "farm.json")).read_text())
CHUNK = 1 if plan["check"] else 8
jobs = []
for s, a, b in json.loads((scenes / "shots.json").read_text()):
    if plan["shots"] == "all" or s in plan["shots"]:
        picks = [a + (b - a) * k // 20 for k in (3, 10, 18)] if plan["check"] else range(a, b)
        picks = [f for f in picks if start <= f < end]
        jobs += [(s, a, picks[i:i + CHUNK]) for i in range(0, len(picks), CHUNK)]
jobs = jobs[shard::total]


def one(job):
    """Render a run of neighbouring frames in one process, then retry whatever is missing."""
    shot, a, films = job
    dest = lambda f: out / f"frame_{f:04d}.png"
    p = None
    for _ in range(3):
        todo = [f for f in films if not (dest(f).is_file() and dest(f).stat().st_size > 1024)]
        if not todo:
            return True
        lo, hi = todo[0] - a, todo[-1] - a
        cmd = [sculta, "render", "--scene", "--lit", "--no-strict", "--engine", "raster"]
        if os.name == "nt":
            cmd += ["--renderer", "cpu"]
        cmd += ["--aa", "2", "--width", str(w), "--height", str(h), "--frames", f"{lo}..{hi}",
                "--fps", "24", "--out", str(out / f"tmp_{shot}.png"), f"{shot}.sculta"]
        t = time.time()
        p = subprocess.run(cmd, cwd=scenes, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace")
        for f in range(todo[0], todo[-1] + 1):
            made = out / f"tmp_{shot}_{f - a:04d}.png"
            if made.is_file() and made.stat().st_size > 1024:
                made.replace(dest(f))
        print(f"{shot} frames {todo[0]}..{todo[-1]} {time.time() - t:.1f}s", flush=True)
    missing = [f for f in films if not dest(f).is_file()]
    if missing:
        print(f"FAILED {shot} {missing}\n{p.stdout[-1500:]}", flush=True)
    return not missing


with ThreadPoolExecutor(workers) as ex:
    ok = list(ex.map(one, jobs))
sys.exit(0 if all(ok) else 1)
