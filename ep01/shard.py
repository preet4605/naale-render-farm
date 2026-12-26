"""shard.py <index> <total> <start> <end> [only] : render this worker's weighted share of 24-frame Episode 1 segments into out/."""
import os
import pathlib
import subprocess
import sys
import time

H = pathlib.Path(__file__).resolve().parent
W, HH, SEG, N = 720, 1280, 24, 2976
OUT_W, OUT_H, FPS = 1080, 1920, 24
# Provisional uniform weights (124 segments of 24 frames = 2976 frames) until draft measurements are recorded.
COST = [1.0] * (N // SEG)


def _validate(i, n, s, e, only=()):
    if isinstance(n, bool) or not isinstance(n, int) or n < 1:
        raise ValueError(f"shard count must be an int >= 1, got {n!r}")
    if isinstance(i, bool) or not isinstance(i, int) or not (0 <= i < n):
        raise ValueError(f"shard index must be in [0, {n}), got {i!r}")
    if isinstance(s, bool) or not isinstance(s, int) or isinstance(e, bool) or not isinstance(e, int):
        raise ValueError(f"frame range must be ints, got ({s!r}, {e!r})")
    if s < 0 or e > N or s >= e:
        raise ValueError(f"frame range [{s}, {e}) must satisfy 0 <= start < end <= {N}")
    if s % SEG != 0 or e % SEG != 0:
        raise ValueError(f"frame range [{s}, {e}) must be aligned to {SEG}-frame segments")

    subset = []
    seen = set()
    for a in only:
        if isinstance(a, bool) or not isinstance(a, int):
            raise ValueError(f"segment start must be an int, got {a!r}")
        if a % SEG != 0:
            raise ValueError(f"segment start {a} is not aligned to {SEG}")
        if not (s <= a < e):
            raise ValueError(f"segment start {a} is outside range [{s}, {e})")
        if a not in seen:
            seen.add(a)
            subset.append(a)
    return tuple(subset)


def mine(i, n, s, e, only=()):
    """Return this worker's assigned segment start frames for aligned range [s, e)."""
    subset = _validate(i, n, s, e, only)
    segs = [a for a in range(s, e, SEG) if not subset or a in subset]
    load = [0.0] * n
    out = []
    for a in sorted(segs, key=lambda x: (-COST[x // SEG], x)):
        k = load.index(min(load))
        load[k] += COST[a // SEG]
        if k == i:
            out.append(a)
    return out


def _parse_only(raw):
    if not raw:
        return ()
    parts = [p.strip() for p in raw.split(",") if p.strip()]
    if not parts:
        return ()
    try:
        return tuple(int(p) for p in parts)
    except ValueError as exc:
        raise ValueError(f"invalid only segment list: {raw!r}") from exc


def render(i, n, s, e, only=()):
    assigned = mine(i, n, s, e, only)

    import cv2
    import numpy as np

    sys.path.insert(0, str(H))
    import captions

    ff = os.environ.get("FFMPEG", "ffmpeg")
    out_dir = H / "out"
    out_dir.mkdir(exist_ok=True)
    binary = H / "target/release/ep01"

    for a in assigned:
        z = min(a + SEG, N)
        t0 = time.time()
        part = out_dir / f"{a:04d}.part.mp4"
        p = subprocess.Popen(
            [str(binary), str(a), str(z), str(W), str(HH), "1"],
            stdout=subprocess.PIPE,
            cwd=H,
        )
        x = subprocess.Popen(
            [
                ff,
                "-y",
                "-v",
                "error",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgb24",
                "-s",
                f"{OUT_W}x{OUT_H}",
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
                "19",
                "-maxrate",
                "11M",
                "-bufsize",
                "11M",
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
                str(part),
            ],
            stdin=subprocess.PIPE,
        )
        for f in range(a, z):
            b = p.stdout.read(W * HH * 3)
            if len(b) != W * HH * 3:
                raise SystemExit(f"renderer stopped at frame {f}")
            im = cv2.resize(
                np.frombuffer(b, "u1").reshape(HH, W, 3),
                (OUT_W, OUT_H),
                interpolation=cv2.INTER_LANCZOS4,
            )
            im = cv2.addWeighted(im, 1.35, cv2.GaussianBlur(im, (0, 0), 1.6), -0.35, 0)
            x.stdin.write(captions.draw(im.copy(), f).tobytes())
        x.stdin.close()
        if x.wait() or p.wait():
            raise SystemExit(f"segment {a} failed")
        part.rename(out_dir / f"{a:04d}.mp4")
        print(f"segment {a}-{z - 1}: {(time.time() - t0) / (z - a):.2f} s/frame", flush=True)


if __name__ == "__main__":
    if len(sys.argv) < 5 or len(sys.argv) > 6:
        raise SystemExit("usage: shard.py <index> <total> <start> <end> [only]")
    try:
        idx, total, start, end = map(int, sys.argv[1:5])
        only_arg = _parse_only(sys.argv[5]) if len(sys.argv) > 5 else ()
        render(idx, total, start, end, only_arg)
    except ValueError as exc:
        raise SystemExit(f"error: {exc}")
