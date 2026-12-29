#!/usr/bin/env python3
"""Render one interleaved shard of frames for a Sculta shot (stdlib only)."""

import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

SHOT_RE = re.compile(r"^[a-z0-9_-]+$")
MIN_PNG_BYTES = 1024


def die(msg: str) -> None:
    print(f"ERROR: {msg}", file=sys.stderr, flush=True)
    sys.exit(1)


def parse_int(name: str, raw: str) -> int:
    try:
        return int(raw)
    except ValueError:
        die(f"{name} must be an integer, got {raw!r}")
        raise AssertionError


def tail_lines(text: str, count: int = 30) -> str:
    lines = text.splitlines()
    return "\n".join(lines[-count:])


def resolve_sculta_bin() -> str:
    raw = os.environ.get("SCULTA", "sculta")
    if os.sep in raw or (os.altsep and os.altsep in raw):
        return str(Path(raw).resolve())
    return raw


def build_command(
    sculta_bin: str,
    width: int,
    height: int,
    engine: str,
    samples: int,
    frame: int,
    out_prefix: Path,
) -> list[str]:
    cmd = [
        sculta_bin,
        "render",
        "--scene",
        "--lit",
        "--no-strict",
        "--width",
        str(width),
        "--height",
        str(height),
    ]
    if engine == "pt":
        cmd.extend(["--engine", "pt", "--samples", str(samples), "--denoise"])
    else:
        cmd.extend(["--engine", "raster", "--aa", "2"])
    cmd.extend(
        [
            "--frames",
            f"{frame}..{frame}",
            "--fps",
            "24",
            "--out",
            str(out_prefix),
            "scene.sculta",
        ]
    )
    return cmd


def render_frame(
    sculta_bin: str,
    scene_dir: Path,
    tmp_dir: Path,
    frames_dir: Path,
    frame: int,
    width: int,
    height: int,
    engine: str,
    samples: int,
) -> float:
    out_prefix = tmp_dir / f"tmp_f{frame:04d}.png"
    expected_png = tmp_dir / f"tmp_f{frame:04d}_{frame:04d}.png"
    dest_png = frames_dir / f"frame_{frame:04d}.png"
    cmd = build_command(sculta_bin, width, height, engine, samples, frame, out_prefix)

    last_output = ""
    for attempt in range(1, 3):
        for candidate in (expected_png, out_prefix):
            if candidate.exists():
                candidate.unlink()

        t0 = time.monotonic()
        proc = subprocess.run(
            cmd,
            cwd=str(scene_dir),
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
        )
        elapsed = time.monotonic() - t0
        last_output = proc.stdout or ""

        if proc.returncode == 0 and expected_png.is_file():
            size = expected_png.stat().st_size
            if size > MIN_PNG_BYTES:
                shutil.move(str(expected_png), str(dest_png))
                return elapsed
            last_output += f"\nERROR: output PNG too small ({size} bytes): {expected_png}"
        else:
            last_output += (
                f"\nERROR: attempt {attempt} failed (exit={proc.returncode}, "
                f"exists={expected_png.is_file()})"
            )

        if attempt == 1:
            print(
                f"frame {frame} attempt 1 failed, retrying...",
                file=sys.stderr,
                flush=True,
            )

    print(
        f"frame {frame} failed after 2 attempts. Last 30 lines of sculta output:\n"
        f"{tail_lines(last_output, 30)}",
        file=sys.stderr,
        flush=True,
    )
    sys.exit(1)


def main(argv: list[str]) -> int:
    if len(argv) != 10:
        die(
            "usage: sculta_shard.py SHARD TOTAL SHOT START END WIDTH HEIGHT ENGINE SAMPLES"
        )

    shard = parse_int("SHARD", argv[1])
    total = parse_int("TOTAL", argv[2])
    shot = argv[3]
    start = parse_int("START", argv[4])
    end = parse_int("END", argv[5])
    width = parse_int("WIDTH", argv[6])
    height = parse_int("HEIGHT", argv[7])
    engine = argv[8]
    samples = parse_int("SAMPLES", argv[9])

    if not SHOT_RE.fullmatch(shot):
        die(f"SHOT must match ^[a-z0-9_-]+$, got {shot!r}")
    if total <= 0:
        die(f"TOTAL must be > 0, got {total}")
    if shard < 0 or shard >= total:
        die(f"SHARD must satisfy 0 <= SHARD < TOTAL, got shard={shard}, total={total}")
    if width <= 0 or height <= 0:
        die(f"WIDTH and HEIGHT must be > 0, got {width}x{height}")
    if engine not in ("pt", "raster"):
        die(f"ENGINE must be 'pt' or 'raster', got {engine!r}")
    if samples <= 0:
        die(f"SAMPLES must be > 0, got {samples}")

    # A shot folder with shots.json holds a whole film: ep04_shard.py renders its film frames start..end.
    if SHOT_RE.fullmatch(shot) and (Path("shots") / shot / "shots.json").is_file():
        return subprocess.run([sys.executable, "ep04_shard.py", str(shard), str(total), str(width), str(height), str(start), str(end)]).returncode

    frames = [f for f in range(start, end) if (f - start) % total == shard]
    if not frames:
        return 0

    root = Path.cwd()
    scene_dir = root / "shots" / shot
    scene_file = scene_dir / "scene.sculta"
    if not scene_file.is_file():
        die(f"scene file not found: {scene_file}")

    frames_dir = (root / "out" / "frames").resolve()
    tmp_dir = (root / "out" / f"_tmp_shard_{shard}").resolve()
    frames_dir.mkdir(parents=True, exist_ok=True)
    tmp_dir.mkdir(parents=True, exist_ok=True)

    sculta_bin = resolve_sculta_bin()
    try:
        for frame in frames:
            elapsed = render_frame(
                sculta_bin=sculta_bin,
                scene_dir=scene_dir,
                tmp_dir=tmp_dir,
                frames_dir=frames_dir,
                frame=frame,
                width=width,
                height=height,
                engine=engine,
                samples=samples,
            )
            print(f"frame {frame} seconds {elapsed:.2f}", flush=True)
    finally:
        shutil.rmtree(tmp_dir, ignore_errors=True)

    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
