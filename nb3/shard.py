#!/usr/bin/env python3
"""Shard runner for Naale Baa 3 (exact equal 20-worker partition)."""
from __future__ import annotations

import os
import subprocess
import sys
import time
from pathlib import Path

W, H_PX, FPS = 1080, 1920, 24
SEG = 24
FRAME_BYTES = W * H_PX * 3


def shard_range(i: int, n: int, s: int, e: int) -> tuple[int, int]:
    """Return [start, end) for worker i of n covering [s, e) with spread <= 1."""
    if n <= 0:
        raise ValueError(f"total shards must be > 0, got {n}")
    if not (0 <= i < n):
        raise ValueError(f"shard index {i} out of range 0..{n - 1}")
    total = max(0, e - s)
    base, rem = divmod(total, n)
    start = s + i * base + min(i, rem)
    end = start + base + (1 if i < rem else 0)
    return start, end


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


def main(argv: list[str]) -> int:
    if len(argv) < 5:
        print(
            "usage: shard.py <index> <total> <start> <end> [only_csv]",
            file=sys.stderr,
        )
        return 2

    idx = int(argv[1])
    total = int(argv[2])
    start = int(argv[3])
    end = int(argv[4])
    only_raw = argv[5].strip() if len(argv) > 5 else ""
    only_set = {int(x.strip()) for x in only_raw.split(",") if x.strip()} if only_raw else None

    a, z = shard_range(idx, total, start, end)
    print(f"[shard {idx}/{total}] assigned [{a}, {z}) ({z - a} frames)", flush=True)
    if a >= z:
        return 0

    root = Path(__file__).resolve().parent
    out_dir = root / "out"
    out_dir.mkdir(parents=True, exist_ok=True)

    ffmpeg = os.environ.get("FFMPEG", "ffmpeg")
    env = os.environ.copy()
    env["NAALE_ASSETS"] = str(root / "assets")
    photo = root / "assets" / "private" / "kindergarten.ppm"
    if photo.is_file():
        env["NAALE_PHOTO_PPM"] = str(photo)

    for c0 in range(a, z, SEG):
        c1 = min(c0 + SEG, z)
        if only_set is not None and c0 not in only_set:
            continue
        render_chunk(c0, c1, root=root, out_dir=out_dir, ffmpeg=ffmpeg, env=env)

    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
