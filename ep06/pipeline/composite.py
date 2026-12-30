#!/usr/bin/env python3
"""Linear-light compositor matching sculta-ep02/hybrid/comp.py with shot.json grade."""
from __future__ import annotations

import math
from pathlib import Path
from typing import Any

import cv2
import numpy as np

from shotlib import DEFAULT_GRADE, ShotError, whole_frame


def srgb_to_lin(x: np.ndarray) -> np.ndarray:
    x = np.clip(x, 0.0, 1.0)
    return np.where(x <= 0.04045, x / 12.92, np.power((x + 0.055) / 1.055, 2.4))


def lin_to_srgb(x: np.ndarray) -> np.ndarray:
    x = np.clip(x, 0.0, 1.0)
    return np.where(x <= 0.0031308, x * 12.92, 1.055 * np.power(x, 1.0 / 2.4) - 0.055)


def smoothstep(a: float, b: float, x: np.ndarray) -> np.ndarray:
    t = np.clip((x - a) / max(b - a, 1e-6), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def premul_to_straight(pm_rgb: np.ndarray, alpha: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """Convert linear premultiplied RGB + alpha to straight RGB + alpha while preserving glow hue."""
    peak = np.max(pm_rgb, axis=-1, keepdims=True)
    a_out = np.clip(np.maximum(alpha, peak), 0.0, 1.0)
    safe_a = np.where(a_out > 1e-5, a_out, 1.0)
    straight = np.where(a_out > 1e-5, pm_rgb / safe_a, 0.0)
    return np.clip(straight, 0.0, None), a_out


def straight_to_premul(rgb: np.ndarray, alpha: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """Convert linear straight RGB + alpha to premultiplied RGB + alpha."""
    a = np.clip(alpha, 0.0, 1.0)
    return rgb * a, a


def load_png_lin(path: Path) -> tuple[np.ndarray, np.ndarray]:
    """Load RGB/RGBA PNG into straight linear float32 RGB (H,W,3) and alpha (H,W,1)."""
    if not path.is_file():
        raise ShotError(f"missing rendered PNG: {path}")
    bgra = cv2.imread(str(path), cv2.IMREAD_UNCHANGED)
    if bgra is None:
        raise ShotError(f"failed to decode PNG: {path}")
    if bgra.ndim == 2:
        rgb_s = np.stack([bgra, bgra, bgra], axis=-1).astype(np.float32) / 255.0
        a = np.ones((bgra.shape[0], bgra.shape[1], 1), dtype=np.float32)
    elif bgra.shape[2] == 3:
        rgb_s = cv2.cvtColor(bgra, cv2.COLOR_BGR2RGB).astype(np.float32) / 255.0
        a = np.ones((bgra.shape[0], bgra.shape[1], 1), dtype=np.float32)
    else:
        rgb_s = cv2.cvtColor(bgra[:, :, :3], cv2.COLOR_BGR2RGB).astype(np.float32) / 255.0
        a = bgra[:, :, 3:4].astype(np.float32) / 255.0
    return srgb_to_lin(rgb_s), a


def build_uv_grids(w: int, h: int, ca_px: float = 0.6, vignette: float = 0.18):
    ys, xs = np.mgrid[0:h, 0:w].astype(np.float32)
    nx = (xs - w * 0.5) / (w * 0.5)
    ny = (ys - h * 0.5) / (h * 0.5)
    r2 = nx * nx + ny * ny
    max_r = np.sqrt(2.0)
    shift = (ca_px * (w / 540.0)) / max_r
    map_rx = (xs + nx * shift).astype(np.float32)
    map_ry = (ys + ny * shift).astype(np.float32)
    map_bx = (xs - nx * shift).astype(np.float32)
    map_by = (ys - ny * shift).astype(np.float32)
    vig = 1.0 - float(vignette) * np.clip(r2 * 0.55, 0.0, 1.0)
    return map_rx, map_ry, map_bx, map_by, vig[..., None].astype(np.float32)


def _over(dst: np.ndarray, rgb_lin: np.ndarray, alpha: np.ndarray, is_premul: bool) -> np.ndarray:
    a = np.clip(alpha, 0.0, 1.0)
    if is_premul:
        return dst * (1.0 - a) + rgb_lin
    return dst * (1.0 - a) + rgb_lin * a


def composite_linear(
    w: int,
    h: int,
    back_layers: list[tuple[np.ndarray, np.ndarray, bool, np.ndarray | None]],
    sculta_rgb: np.ndarray,
    sculta_alpha: np.ndarray,
    front_layers: list[tuple[np.ndarray, np.ndarray, bool, np.ndarray | None]],
    grade: dict[str, Any] | None = None,
    bg_blur_px: float = 0.0,
    roll: float = 0.0,
) -> np.ndarray:
    """Composite one moment in linear light and return float32 linear RGB array (H,W,3).

    Order (steps 1-9):
      1. back layers in list order (optional bg gaussian blur from focus)
      2. Sculta main render over back
      3. front layers (each optionally masked by a matte alpha where matte hides the layer)
      4. light wrap of the back into Sculta edges
      5. bloom
      6. subtle chromatic aberration
      7. grade (exposure, lift, tint + gentle shadow/highlight balance)
      8. camera roll rotation in linear light (if roll != 0)
      9. vignette
    """
    g = dict(DEFAULT_GRADE)
    if grade:
        g.update(grade)
    scale = w / 540.0

    # 1. Back layers
    back = np.zeros((h, w, 3), dtype=np.float32)
    for rgb_lin, alpha, is_premul, matte_a in back_layers:
        if matte_a is not None:
            vis = 1.0 - np.clip(matte_a, 0.0, 1.0)
            alpha = alpha * vis
            if is_premul:
                rgb_lin = rgb_lin * vis
        back = _over(back, rgb_lin, alpha, is_premul)

    if bg_blur_px > 0.01:
        sig = float(bg_blur_px) * scale
        back = cv2.GaussianBlur(back, (0, 0), sigmaX=sig, sigmaY=sig)

    # 2. Sculta main over back
    col = back * (1.0 - sculta_alpha) + sculta_rgb * sculta_alpha

    # 3. Front layers
    for rgb_lin, alpha, is_premul, matte_a in front_layers:
        if matte_a is not None:
            vis = 1.0 - np.clip(matte_a, 0.0, 1.0)
            alpha = alpha * vis
            if is_premul:
                rgb_lin = rgb_lin * vis
        col = _over(col, rgb_lin, alpha, is_premul)

    # 4. Light wrap of the back into Sculta edges (strength 0.25)
    lw = float(g.get("light_wrap", 0.25))
    if lw > 0.0:
        a_blur = cv2.GaussianBlur(sculta_alpha[:, :, 0], (0, 0), sigmaX=3.0 * scale, sigmaY=3.0 * scale)[:, :, None]
        edge_in = np.clip((sculta_alpha - a_blur) * 2.0, 0.0, 1.0) * sculta_alpha
        sky_blur = cv2.GaussianBlur(back, (0, 0), sigmaX=9.0 * scale, sigmaY=9.0 * scale)
        col = col + sky_blur * edge_in * lw

    # 5. Bloom (threshold 0.8, sigma 6 and 24 px scaled)
    bloom = float(g.get("bloom", 0.18))
    if bloom > 0.0:
        lum = 0.2126 * col[:, :, 0] + 0.7152 * col[:, :, 1] + 0.0722 * col[:, :, 2]
        bright_mask = smoothstep(0.8, 1.35, lum)[:, :, None]
        bright = col * bright_mask
        bl_tight = cv2.GaussianBlur(bright, (0, 0), sigmaX=6.0 * scale, sigmaY=6.0 * scale)
        bl_wide = cv2.GaussianBlur(bright, (0, 0), sigmaX=24.0 * scale, sigmaY=24.0 * scale)
        col = col + (bl_tight * 0.55 + bl_wide * 0.45) * bloom

    # 6. Small chromatic shift
    ca_px = float(g.get("ca", 0.6))
    vig_amt = float(g.get("vignette", 0.18))
    map_rx, map_ry, map_bx, map_by, vig = build_uv_grids(w, h, ca_px=ca_px, vignette=vig_amt)
    if ca_px > 0.0:
        r_ch = cv2.remap(col[:, :, 0], map_rx, map_ry, cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE)
        g_ch = col[:, :, 1]
        b_ch = cv2.remap(col[:, :, 2], map_bx, map_by, cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE)
        col = np.stack([r_ch, g_ch, b_ch], axis=-1)

    # 7. Grade (exposure, lift, tint + gentle deep-shadow indigo / warm highlight push)
    exposure = float(g.get("exposure", 1.0))
    lift = np.array(g.get("lift", [0.0, 0.0, 0.0]), dtype=np.float32).reshape((1, 1, 3))
    tint = np.array(g.get("tint", [1.0, 1.0, 1.0]), dtype=np.float32).reshape((1, 1, 3))
    col = (col * exposure) * tint + lift
    lum2 = (0.2126 * col[:, :, 0] + 0.7152 * col[:, :, 1] + 0.0722 * col[:, :, 2])[:, :, None]
    deep_sh = 1.0 - smoothstep(0.0, 0.14, lum2)
    hi = smoothstep(0.55, 1.0, lum2)
    col = col + deep_sh * np.array([-0.004, -0.001, 0.012], dtype=np.float32)
    col = col + hi * np.array([0.014, 0.006, -0.006], dtype=np.float32)

    # 8. Camera roll in linear light (matches shotlib.cam_basis sign: +roll = CCW image rotation)
    roll_deg = float(roll)
    if roll_deg != 0.0:
        r = math.radians(abs(roll_deg))
        zoom = math.cos(r) + (max(w, h) / float(min(w, h))) * math.sin(r)
        M = cv2.getRotationMatrix2D(((w - 1) * 0.5, (h - 1) * 0.5), roll_deg, zoom)
        col = cv2.warpAffine(
            col,
            M,
            (w, h),
            flags=cv2.INTER_CUBIC,
            borderMode=cv2.BORDER_REFLECT_101,
        )

    # 9. Vignette
    col = col * vig
    return col


def finish_frame(
    lin: np.ndarray,
    frame: int | float,
    grade: dict[str, Any] | None = None,
) -> np.ndarray:
    """Apply sRGB conversion and whole-frame-seeded grain (steps 10-11), returning uint8 RGB."""
    g = dict(DEFAULT_GRADE)
    if grade:
        g.update(grade)
    h, w = lin.shape[:2]

    # 10. Linear -> sRGB
    out = lin_to_srgb(lin)

    # 11. Film grain seeded by ABSOLUTE whole frame number
    grain_amp = float(g.get("grain", 0.015))
    if grain_amp > 0.0:
        rng = np.random.default_rng(12401 + whole_frame(frame))
        grain = rng.standard_normal((h, w, 1)).astype(np.float32) * grain_amp
        out = out + grain

    return (np.clip(out, 0.0, 1.0) * 255.0 + 0.5).astype(np.uint8)


def composite_frame(
    w: int,
    h: int,
    frame: int,
    back_layers: list[tuple[np.ndarray, np.ndarray, bool, np.ndarray | None]],
    sculta_rgb: np.ndarray,
    sculta_alpha: np.ndarray,
    front_layers: list[tuple[np.ndarray, np.ndarray, bool, np.ndarray | None]],
    grade: dict[str, Any] | None = None,
    bg_blur_px: float = 0.0,
    roll: float = 0.0,
) -> np.ndarray:
    """Composite one frame in linear light and return sRGB uint8 RGB array (H,W,3)."""
    lin = composite_linear(
        w=w,
        h=h,
        back_layers=back_layers,
        sculta_rgb=sculta_rgb,
        sculta_alpha=sculta_alpha,
        front_layers=front_layers,
        grade=grade,
        bg_blur_px=bg_blur_px,
        roll=roll,
    )
    return finish_frame(lin, frame, grade=grade)
