#!/usr/bin/env python3
"""Per-frame linear-light compositor for hybrid Episode 2 Shot 01."""
import json
import sys
from pathlib import Path

import cv2
import numpy as np


def srgb_to_lin(x: np.ndarray) -> np.ndarray:
    x = np.clip(x, 0.0, 1.0)
    return np.where(x <= 0.04045, x / 12.92, np.power((x + 0.055) / 1.055, 2.4))


def lin_to_srgb(x: np.ndarray) -> np.ndarray:
    x = np.clip(x, 0.0, 1.0)
    return np.where(x <= 0.0031308, x * 12.92, 1.055 * np.power(x, 1.0 / 2.4) - 0.055)


def smoothstep(a: float, b: float, x: np.ndarray) -> np.ndarray:
    t = np.clip((x - a) / max(b - a, 1e-6), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def load_bgra_lin(path: Path, w: int, h: int):
    """Read RGBA PNG (BGR order from cv2), return straight-alpha linear RGB (H,W,3) and alpha (H,W,1)."""
    bgra = cv2.imread(str(path), cv2.IMREAD_UNCHANGED)
    if bgra is None:
        raise FileNotFoundError(path)
    if bgra.shape[0] != h or bgra.shape[1] != w:
        raise ValueError(f"{path}: expected {w}x{h}, got {bgra.shape[1]}x{bgra.shape[0]}")
    if bgra.ndim == 2 or bgra.shape[2] == 3:
        rgb_s = cv2.cvtColor(bgra, cv2.COLOR_BGR2RGB).astype(np.float32) / 255.0
        a = np.ones((h, w, 1), dtype=np.float32)
    else:
        rgb_s = cv2.cvtColor(bgra[:, :, :3], cv2.COLOR_BGR2RGB).astype(np.float32) / 255.0
        a = (bgra[:, :, 3:4].astype(np.float32)) / 255.0
    rgb_lin = srgb_to_lin(rgb_s)
    return rgb_lin, a


def build_uv_grids(w: int, h: int, k: float):
    ys, xs = np.mgrid[0:h, 0:w].astype(np.float32)
    nx = (xs - w * 0.5) / (w * 0.5)
    ny = (ys - h * 0.5) / (h * 0.5)
    r2 = nx * nx + ny * ny
    # Radial corner CA maps (0.6*k px shift at corners)
    max_r = np.sqrt(2.0)
    shift = (0.6 * k) / max_r
    map_rx = (xs + nx * shift).astype(np.float32)
    map_ry = (ys + ny * shift).astype(np.float32)
    map_bx = (xs - nx * shift).astype(np.float32)
    map_by = (ys - ny * shift).astype(np.float32)
    vig = 1.0 - 0.18 * np.clip(r2 * 0.55, 0.0, 1.0)
    return map_rx, map_ry, map_bx, map_by, vig[..., None].astype(np.float32)


def _read_raw(src, expected_bytes: int, shape: tuple[int, int, int]) -> np.ndarray:
    if isinstance(src, (str, Path)):
        data = Path(src).read_bytes()
    elif isinstance(src, (bytes, bytearray, memoryview)):
        data = bytes(src)
    else:
        arr = np.asarray(src, dtype=np.uint8)
        if arr.size != expected_bytes:
            raise ValueError(f"Expected {expected_bytes} bytes, got {arr.size}")
        return arr.reshape(shape)
    if len(data) != expected_bytes:
        raise ValueError(f"Expected {expected_bytes} bytes, got {len(data)}")
    return np.frombuffer(data, dtype=np.uint8).reshape(shape)


def composite(f, W, H, back_raw, fx_raw, a_png, b_png, c_png, flash_vals, out_png):
    f = int(f)
    W = int(W)
    H = int(H)
    k = W / 540.0

    map_rx, map_ry, map_bx, map_by, vig = build_uv_grids(W, H, k)
    rng = np.random.default_rng(12401 + f)

    # 1. Storm background (sRGB RGB24 -> linear)
    raw_back = _read_raw(back_raw, W * H * 3, (H, W, 3))
    back = srgb_to_lin(raw_back.astype(np.float32) / 255.0)

    # 2. FX layer (sRGB premultiplied RGBA -> linear premultiplied)
    raw_fx = _read_raw(fx_raw, W * H * 4, (H, W, 4))
    fx_rgb = srgb_to_lin(raw_fx[:, :, :3].astype(np.float32) / 255.0)
    fx_a = (raw_fx[:, :, 3:4].astype(np.float32)) / 255.0

    # Separate bright embers from low smoke (embers sit on top of everything)
    fx_lum = 0.2126 * fx_rgb[:, :, 0] + 0.7152 * fx_rgb[:, :, 1] + 0.0722 * fx_rgb[:, :, 2]
    fx_warm = fx_rgb[:, :, 0] - fx_rgb[:, :, 2]
    ember_w = smoothstep(0.10, 0.30, fx_warm) * smoothstep(0.08, 0.22, fx_lum)
    ember_w = ember_w[:, :, None]
    embers_rgb = fx_rgb * ember_w
    smoke_rgb = fx_rgb * (1.0 - ember_w)
    smoke_a = fx_a * (1.0 - ember_w)

    # 3. Sculta Layer A (no dome, approved light_v3)
    a_rgb, a_alpha = load_bgra_lin(Path(a_png), W, H)
    # 4. Sculta Layer B (flash spot only)
    b_rgb, _ = load_bgra_lin(Path(b_png), W, H)
    # 5. Sculta Layer C (Scott matte)
    _, c_alpha = load_bgra_lin(Path(c_png), W, H)

    # Composite A over back cleanly in linear space
    col = back * (1.0 - a_alpha) + a_rgb * a_alpha

    # Add lightning flash pass (Layer B) scaled by flash strength with highlight headroom
    fl = float(flash_vals[f]) if f < len(flash_vals) else 0.0
    if fl > 0.001:
        add = b_rgb * (fl * 0.75) * a_alpha
        room = np.clip(1.0 - 0.75 * col, 0.15, 1.0)
        col = col + add * room

    # Smoke depth mask from Scott matte C:
    # In front of the ant and behind Scott's upper body; in front of Scott only below knee height.
    c_mask = c_alpha[:, :, 0] > 0.5
    ys = np.where(c_mask)[0]
    smoke_vis = np.ones((H, W, 1), dtype=np.float32)
    if len(ys) > 0:
        y_top, y_bot = float(ys.min()), float(ys.max())
        y_knee = y_top + 0.72 * (y_bot - y_top)
        y_grid = np.arange(H, dtype=np.float32)[:, None]
        soft = 14.0 * k
        below_knee = smoothstep(y_knee - soft, y_knee + soft, y_grid)[:, :, None]
        smoke_vis = 1.0 - c_alpha * (1.0 - below_knee)

    sa = smoke_a * smoke_vis
    sr = smoke_rgb * smoke_vis
    col = col * (1.0 - sa) + sr

    # Embers on top of everything (additive)
    col = col + embers_rgb

    # --- ONE shared finish over everything ---
    # Light wrap of the sky colour 3*k px into character edges (strength 0.25)
    a_blur = cv2.GaussianBlur(a_alpha[:, :, 0], (0, 0), sigmaX=3.0 * k, sigmaY=3.0 * k)[:, :, None]
    edge_in = np.clip((a_alpha - a_blur) * 2.0, 0.0, 1.0) * a_alpha
    sky_blur = cv2.GaussianBlur(back, (0, 0), sigmaX=9.0 * k, sigmaY=9.0 * k)
    col = col + sky_blur * edge_in * 0.25

    # Bloom (threshold 0.8, sigma 6*k and 24*k px, strength 0.18)
    lum = 0.2126 * col[:, :, 0] + 0.7152 * col[:, :, 1] + 0.0722 * col[:, :, 2]
    bright_mask = smoothstep(0.8, 1.35, lum)[:, :, None]
    bright = col * bright_mask
    bl_tight = cv2.GaussianBlur(bright, (0, 0), sigmaX=6.0 * k, sigmaY=6.0 * k)
    bl_wide = cv2.GaussianBlur(bright, (0, 0), sigmaX=24.0 * k, sigmaY=24.0 * k)
    col = col + (bl_tight * 0.55 + bl_wide * 0.45) * 0.18

    # Slight chromatic aberration (0.6*k px at corners)
    r_ch = cv2.remap(col[:, :, 0], map_rx, map_ry, cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE)
    g_ch = col[:, :, 1]
    b_ch = cv2.remap(col[:, :, 2], map_bx, map_by, cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE)
    col = np.stack([r_ch, g_ch, b_ch], axis=-1)

    # Gentle colour grade
    lum2 = (0.2126 * col[:, :, 0] + 0.7152 * col[:, :, 1] + 0.0722 * col[:, :, 2])[:, :, None]
    deep_sh = 1.0 - smoothstep(0.0, 0.14, lum2)
    hi = smoothstep(0.55, 1.0, lum2)
    col = col + deep_sh * np.array([-0.004, -0.001, 0.012], dtype=np.float32)
    col = col + hi * np.array([0.014, 0.006, -0.006], dtype=np.float32)

    # Vignette 0.18
    col = col * vig

    # Linear -> sRGB
    out = lin_to_srgb(col)

    # Film grain 1.5%, deterministic per absolute frame
    grain = rng.standard_normal((H, W, 1)).astype(np.float32) * 0.015
    out = np.clip(out + grain, 0.0, 1.0)

    out_u8 = (out * 255.0 + 0.5).astype(np.uint8)
    out_path = Path(out_png)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    ok = cv2.imwrite(str(out_path), cv2.cvtColor(out_u8, cv2.COLOR_RGB2BGR))
    if not ok:
        raise RuntimeError(f"cv2.imwrite failed for {out_path}")


def main(argv: list[str]) -> int:
    if len(argv) != 11:
        print(
            "usage: comp_frame.py FRAME W H BACK_RAW FX_RAW A_PNG B_PNG C_PNG FLASH_JSON OUT_PNG",
            file=sys.stderr,
        )
        return 2
    f = int(argv[1])
    w = int(argv[2])
    h = int(argv[3])
    back_raw = Path(argv[4])
    fx_raw = Path(argv[5])
    a_png = Path(argv[6])
    b_png = Path(argv[7])
    c_png = Path(argv[8])
    flash_vals = json.loads(Path(argv[9]).read_text())
    out_png = Path(argv[10])
    composite(f, w, h, back_raw, fx_raw, a_png, b_png, c_png, flash_vals, out_png)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
