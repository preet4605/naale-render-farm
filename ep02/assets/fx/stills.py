#!/usr/bin/env python3
"""Render single preview stills (540x960) and contact sheet, or time 1080x1920 single frames."""
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent
BIN = Path(os.environ.get("EP02FX_BIN", "/tmp/ep02fx-target/release/ep02fx"))
PARAMS = ROOT / "params"
PREVIEWS = ROOT / "previews"

SHOTS = [
    ("1_sky", "crimson_sky", "0 0 1.9 1.8 0 60 14 45 0", False, 12),
    ("2_dissolve", "white_dissolve", "0 0 1.9 1.8 -4 60 -10 38 0", True, 12),
    ("3a_crack", "air_crack", "0 0 -6 1.5 0 0 1.3 33 0", True, 12),
    ("3b_shatter", "air_crack", "0 0 -6 1.5 0 0 1.3 33 0", True, 12),
    ("4_dome", "dome_glow", "0 0 -6 1.6 0 0 0.7 33 0", True, 12),
    ("5_forge", "forge_heat", "0 0 -3 1.2 0 0 0.9 33 0", True, 12),
    ("6_hologram", "hologram", "0 0 -34 6 0 0 4 40 0", True, 12),
    ("7_eyes", "kang_eyes", "0 0 -6 1.6 0 0 2.0 33 0", True, 12),
]


def srgb_to_lin(x: np.ndarray) -> np.ndarray:
    x = np.clip(x, 0.0, 1.0)
    return np.where(x <= 0.04045, x / 12.92, np.power((x + 0.055) / 1.055, 2.4))


def lin_to_srgb(x: np.ndarray) -> np.ndarray:
    x = np.clip(x, 0.0, 1.0)
    return np.where(x <= 0.0031308, x * 12.92, 1.055 * np.power(x, 1.0 / 2.4) - 0.055)


def render_one(name, effect, cam_line, over_grey, frame, w, h):
    with tempfile.NamedTemporaryFile("w", suffix=".txt", delete=False) as tf:
        tf.write(cam_line + "\n")
        cam_path = tf.name
    try:
        param_path = PARAMS / f"{name}.txt"
        cmd = [str(BIN), effect, str(frame), str(frame), str(w), str(h), cam_path, str(param_path)]
        t0 = time.perf_counter()
        res = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=False)
        dt = time.perf_counter() - t0
        if res.returncode != 0:
            raise RuntimeError(f"{name} failed ({res.returncode}): {res.stderr.decode(errors='replace')}")
        expected = w * h * 4
        if len(res.stdout) != expected:
            raise RuntimeError(f"{name} byte len {len(res.stdout)} != {expected}")
        rgba = np.frombuffer(res.stdout, dtype=np.uint8).reshape((h, w, 4))
    finally:
        os.unlink(cam_path)

    if over_grey:
        # Linear-light composite using STRAIGHT alpha:
        # dark shots (forge, hologram, eyes) over near-black (0.006, 0.007, 0.010); others over mid-grey
        fg = srgb_to_lin(rgba[:, :, :3].astype(np.float32) / 255.0)
        a = rgba[:, :, 3:4].astype(np.float32) / 255.0
        if name in ("5_forge", "6_hologram", "7_eyes"):
            bg = np.broadcast_to(np.array([0.006, 0.007, 0.010], dtype=np.float32), fg.shape)
        else:
            bg = np.full_like(fg, 0.214041)
        comp = bg * (1.0 - a) + fg * a
        rgb_u8 = np.clip(lin_to_srgb(comp) * 255.0 + 0.5, 0, 255).astype(np.uint8)
        return rgb_u8, rgba, dt
    return rgba[:, :, :3].copy(), rgba, dt


def make_sheet(tiles, out_path: Path):
    tw, th = 270, 480
    cols, rows = 4, 2
    sheet = Image.new("RGB", (cols * tw, rows * th), (24, 24, 28))
    draw = ImageDraw.Draw(sheet)
    for idx, (label, img_rgb) in enumerate(tiles):
        cx = (idx % cols) * tw
        cy = (idx // cols) * th
        pil = Image.fromarray(img_rgb).resize((tw, th), Image.Resampling.LANCZOS)
        sheet.paste(pil, (cx, cy))
        draw.rectangle([cx + 4, cy + 4, cx + 160, cy + 26], fill=(10, 10, 14))
        draw.text((cx + 10, cy + 8), label, fill=(240, 240, 245))
    sheet.save(out_path)


def main():
    mode = sys.argv[1] if len(sys.argv) > 1 else "previews"
    PREVIEWS.mkdir(parents=True, exist_ok=True)
    if mode == "bench":
        seen = set()
        for name, effect, cam_line, over_grey, frame in SHOTS:
            if effect in seen:
                continue
            seen.add(effect)
            _, _, dt = render_one(name, effect, cam_line, over_grey, frame, 1080, 1920)
            print(f"BENCH 1080x1920 {effect:16s} ({name:10s}): {dt:.2f} s")
        return

    only = set(sys.argv[1:]) if len(sys.argv) > 1 and mode != "previews" else None
    tiles = []
    for name, effect, cam_line, over_grey, frame in SHOTS:
        out_png = PREVIEWS / f"{name}.png"
        if only is None or name in only or not out_png.exists():
            rgb, rgba, dt = render_one(name, effect, cam_line, over_grey, frame, 540, 960)
            Image.fromarray(rgb).save(out_png)
            a_min, a_max, a_mean = int(rgba[:, :, 3].min()), int(rgba[:, :, 3].max()), float(rgba[:, :, 3].mean())
            print(f"{name:12s} {effect:15s} 540x960  {dt:.2f}s  alpha min={a_min} max={a_max} mean={a_mean:.1f}")
        else:
            rgb = np.array(Image.open(out_png).convert("RGB"))
        tiles.append((name, rgb))
    make_sheet(tiles, PREVIEWS / "sheet.png")
    print(f"Wrote {PREVIEWS / 'sheet.png'}")


if __name__ == "__main__":
    main()
