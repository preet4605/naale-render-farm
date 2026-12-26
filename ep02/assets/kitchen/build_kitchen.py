#!/usr/bin/env python3
"""Deterministic generator for Ep02 Lang Kitchen & Hill Road set (Sculta 0.4.8-dev).

Writes ONLY inside the directory containing this script:
  - ki_*.png textures (<= 1024 px)
  - kitchen.sculta       (room only, all names ki_*)
  - hillroad.sculta      (outside only, all names hr_*)
  - kitchen_light.sculta (lights + post)
  - preview_*.sculta     (5 verification views)
"""

from __future__ import annotations

import math
import os
import random
from pathlib import Path
from typing import List, Sequence, Tuple

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

OUT_DIR = Path(__file__).resolve().parent
PREVIEWS_DIR = OUT_DIR / "previews"


# ---------------------------------------------------------------------------
# Helpers: math & geometry
# ---------------------------------------------------------------------------

def clamp(x: float, lo: float, hi: float) -> float:
    return lo if x < lo else (hi if x > hi else x)


def smoothstep(edge0: float, edge1: float, x: float) -> float:
    if edge1 == edge0:
        return 0.0
    t = clamp((x - edge0) / (edge1 - edge0), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def catmull_rom_chain(
    pts: Sequence[Tuple[float, float, float]], samples_per_seg: int = 12
) -> List[Tuple[float, float, float]]:
    if len(pts) < 2:
        return list(pts)
    ext = [pts[0]] + list(pts) + [pts[-1]]
    out: List[Tuple[float, float, float]] = []
    for i in range(len(pts) - 1):
        p0, p1, p2, p3 = ext[i], ext[i + 1], ext[i + 2], ext[i + 3]
        n = samples_per_seg
        for s in range(n):
            t = s / float(n)
            t2 = t * t
            t3 = t2 * t
            res = []
            for k in range(3):
                v = 0.5 * (
                    (2.0 * p1[k])
                    + (-p0[k] + p2[k]) * t
                    + (2.0 * p0[k] - 5.0 * p1[k] + 4.0 * p2[k] - p3[k]) * t2
                    + (-p0[k] + 3.0 * p1[k] - 3.0 * p2[k] + p3[k]) * t3
                )
                res.append(v)
            out.append((res[0], res[1], res[2]))
    out.append(pts[-1])
    return out


# S-curve road control points fitted inside portrait 9:16 fov=38 from (0.4,3.0,2.2) -> (-4,60,-10)
ROAD_CONTROL_PTS = [
    (5.5, 16.0, -3.2),
    (-6.0, 30.0, -6.0),
    (5.5, 45.0, -8.8),
    (-6.0, 62.0, -11.4),
    (6.5, 78.0, -13.4),
    (-4.5, 94.0, -14.8),
]
ROAD_SAMPLES = catmull_rom_chain(ROAD_CONTROL_PTS, samples_per_seg=12)


def nearest_road_info(x: float, y: float) -> Tuple[float, float]:
    """Returns (dist_xy, road_z) to the sampled road polyline."""
    best_d2 = 1e18
    best_z = -5.0
    for i in range(len(ROAD_SAMPLES) - 1):
        ax, ay, az = ROAD_SAMPLES[i]
        bx, by, bz = ROAD_SAMPLES[i + 1]
        dx = bx - ax
        dy = by - ay
        l2 = dx * dx + dy * dy
        if l2 < 1e-9:
            t = 0.0
        else:
            t = clamp(((x - ax) * dx + (y - ay) * dy) / l2, 0.0, 1.0)
        px = ax + t * dx
        py = ay + t * dy
        d2 = (x - px) ** 2 + (y - py) ** 2
        if d2 < best_d2:
            best_d2 = d2
            best_z = az + t * (bz - az)
    return math.sqrt(best_d2), best_z


def road_point_and_heading(target_x: float, target_y: float) -> Tuple[float, float, float, float]:
    """Returns (x, y, z, heading_deg) of the closest road sample to (target_x, target_y)."""
    best_i = 0
    best_d2 = 1e18
    for i, (x, y, z) in enumerate(ROAD_SAMPLES):
        d2 = (x - target_x) ** 2 + (y - target_y) ** 2
        if d2 < best_d2:
            best_d2 = d2
            best_i = i
    p0 = ROAD_SAMPLES[max(0, best_i - 1)]
    p1 = ROAD_SAMPLES[min(len(ROAD_SAMPLES) - 1, best_i + 1)]
    dx = p1[0] - p0[0]
    dy = p1[1] - p0[1]
    heading = math.degrees(math.atan2(dy, dx))
    x, y, _ = ROAD_SAMPLES[best_i]
    z = terrain_z(x, y) + 0.24
    return x, y, z, heading


def base_terrain_z(x: float, y: float) -> float:
    """Analytical hill + valley + distant layered hills height (steeper near slope)."""
    house_pad = 1.0 - smoothstep(2.8, 7.5, max(abs(x), max(0.0, y - 2.3)))
    if y <= 2.3:
        z_slope = -0.30
    elif y <= 22.0:
        # Steeper near slope so full S-curve is clearly visible from eye (0.4,3.0,2.2)
        t = (y - 2.3) / (22.0 - 2.3)
        s = t * t * (3.0 - 2.0 * t)
        z_slope = -0.30 + (-4.9 - (-0.30)) * (0.55 * t + 0.45 * s)
    elif y <= 78.0:
        t = (y - 22.0) / (78.0 - 22.0)
        z_slope = -4.9 + (-13.6 - (-4.9)) * t
    elif y <= 112.0:
        t = (y - 78.0) / (112.0 - 78.0)
        z_slope = -13.6 - 2.2 * math.sin(t * math.pi)
    else:
        t = clamp((y - 112.0) / 88.0, 0.0, 1.0)
        ridge1 = 10.0 * (t ** 1.35)
        ridge2 = 4.6 * smoothstep(0.12, 0.85, t) * (0.5 + 0.5 * math.sin(x * 0.045 + 0.6))
        ridge3 = 3.2 * smoothstep(0.40, 1.0, t) * (0.5 + 0.5 * math.cos(x * 0.032 - 0.9))
        z_slope = -13.6 + ridge1 + ridge2 + ridge3

    und = (
        0.55 * math.sin(x * 0.055 + 0.4) * math.cos(y * 0.042 - 0.2)
        + 0.28 * math.sin(x * 0.13 - y * 0.08 + 1.1)
    )
    yard_mask = smoothstep(3.0, 12.0, math.hypot(x, max(0.0, y - 2.0)))
    if y > 112.0:
        und *= 1.8
    z = z_slope + und * yard_mask
    if house_pad > 0.0:
        z = z * (1.0 - house_pad) + (-0.30) * house_pad
    return z


def terrain_z(x: float, y: float) -> float:
    """Terrain height blended smoothly with a flat bench cut for the 7.5 m road + shoulders."""
    z = base_terrain_z(x, y)
    d, rz = nearest_road_info(x, y)
    # Flat bench out to 5.4 m (3.75 m road half-width + 1.2 m shoulder), then blend to 10.5 m
    if d < 10.5 and 10.0 <= y <= 98.0:
        blend = 1.0 - smoothstep(5.4, 10.5, d)
        z = z * (1.0 - blend) + (rz - 0.04) * blend
    return z


# ---------------------------------------------------------------------------
# Procedural Texture Generation (deterministic seeds, <= 1024 px)
# ---------------------------------------------------------------------------

def _tileable_noise(size: int, octaves: int, seed: int) -> np.ndarray:
    rng = np.random.default_rng(seed)
    acc = np.zeros((size, size), dtype=np.float32)
    amp = 0.5
    norm = 0.0
    for o in range(octaves):
        freq = 2 ** (o + 2)
        grid = rng.random((freq, freq), dtype=np.float32)
        img = Image.fromarray((grid * 255).astype(np.uint8), mode="L")
        img = img.resize((size, size), resample=Image.BICUBIC)
        acc += (np.asarray(img, dtype=np.float32) / 255.0) * amp
        norm += amp
        amp *= 0.5
    return np.clip(acc / max(norm, 1e-6), 0.0, 1.0)


def _height_to_normal(height: np.ndarray, strength: float = 2.0) -> Image.Image:
    h = height.astype(np.float32)
    dx = (np.roll(h, -1, axis=1) - np.roll(h, 1, axis=1)) * strength
    dy = (np.roll(h, -1, axis=0) - np.roll(h, 1, axis=0)) * strength
    nx = -dx
    ny = dy
    nz = np.ones_like(h)
    ln = np.sqrt(nx * nx + ny * ny + nz * nz) + 1e-6
    rgb = np.stack([(nx / ln) * 0.5 + 0.5, (ny / ln) * 0.5 + 0.5, (nz / ln) * 0.5 + 0.5], axis=-1)
    return Image.fromarray(np.clip(rgb * 255.0, 0, 255).astype(np.uint8), mode="RGB")


def generate_textures() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)

    # 1. Terracotta Floor Tile (512x512 = 4x4 tiles of 0.30m -> uv scale 1/1.2)
    S = 512
    n_tiles = 4
    ts = S // n_tiles
    yy, xx = np.mgrid[0:S, 0:S]
    tx = xx % ts
    ty = yy % ts
    ix = xx // ts
    iy = yy // ts
    grout_w = 5
    is_grout = (tx < grout_w) | (ty < grout_w) | (tx >= ts - 2) | (ty >= ts - 2)
    noise_f = _tileable_noise(S, 4, seed=101)
    noise_g = _tileable_noise(S, 5, seed=102)

    rng = np.random.default_rng(103)
    tile_shift = rng.uniform(-0.08, 0.08, size=(n_tiles, n_tiles, 3))
    col = np.zeros((S, S, 3), dtype=np.float32)
    base_terracotta = np.array([0.46, 0.22, 0.14], dtype=np.float32)
    grout_col = np.array([0.19, 0.16, 0.13], dtype=np.float32)
    for j in range(n_tiles):
        for i in range(n_tiles):
            m = (ix == i) & (iy == j)
            c = np.clip(base_terracotta + tile_shift[j, i], 0.1, 0.95)
            col[m] = c
    # Mottling & subtle wear
    col *= (0.86 + 0.28 * noise_f[:, :, None])
    col = np.where(is_grout[:, :, None], grout_col * (0.85 + 0.3 * noise_g[:, :, None]), col)
    Image.fromarray(np.clip(col * 255, 0, 255).astype(np.uint8), "RGB").save(OUT_DIR / "ki_floor_col.png")

    h_floor = np.where(is_grout, 0.20, 0.78 + 0.12 * noise_f + 0.06 * noise_g)
    _height_to_normal(h_floor, strength=3.2).save(OUT_DIR / "ki_floor_nrm.png")

    ao_floor = np.where(is_grout, 0.58, 0.96 - 0.06 * noise_g)
    rough_floor = np.where(is_grout, 0.94, 0.54 + 0.20 * noise_f)
    metal_floor = np.zeros_like(ao_floor)
    orm = np.stack([ao_floor, rough_floor, metal_floor], axis=-1)
    Image.fromarray(np.clip(orm * 255, 0, 255).astype(np.uint8), "RGB").save(OUT_DIR / "ki_floor_orm.png")

    # 2. White Subway Tile Backsplash (512x512)
    S = 512
    yy, xx = np.mgrid[0:S, 0:S]
    row_h = 64
    col_w = 128
    row_idx = yy // row_h
    x_off = (row_idx % 2) * (col_w // 2)
    tx = (xx + x_off) % col_w
    ty = yy % row_h
    gw = 4
    grout = (tx < gw) | (ty < gw)
    nt = _tileable_noise(S, 3, seed=201)
    tcol = np.full((S, S, 3), [0.89, 0.87, 0.83], dtype=np.float32)
    tcol *= (0.94 + 0.08 * nt[:, :, None])
    gcol = np.array([0.56, 0.54, 0.50], dtype=np.float32)
    tcol = np.where(grout[:, :, None], gcol, tcol)
    Image.fromarray(np.clip(tcol * 255, 0, 255).astype(np.uint8), "RGB").save(OUT_DIR / "ki_tile_col.png")
    ht = np.where(grout, 0.25, 0.82 + 0.06 * nt)
    _height_to_normal(ht, strength=2.6).save(OUT_DIR / "ki_tile_nrm.png")
    orm_t = np.stack([np.where(grout, 0.65, 0.98), np.where(grout, 0.90, 0.22 + 0.08 * nt), np.zeros_like(ht)], axis=-1)
    Image.fromarray(np.clip(orm_t * 255, 0, 255).astype(np.uint8), "RGB").save(OUT_DIR / "ki_tile_orm.png")

    # 3. Warm Cream Plaster (512x512)
    np1 = _tileable_noise(512, 5, seed=301)
    np2 = _tileable_noise(512, 3, seed=302)
    pcol = np.zeros((512, 512, 3), dtype=np.float32)
    pcol[:, :, 0] = 0.86 * (0.93 + 0.10 * np1)
    pcol[:, :, 1] = 0.80 * (0.92 + 0.10 * np1)
    pcol[:, :, 2] = 0.69 * (0.90 + 0.12 * np2)
    Image.fromarray(np.clip(pcol * 255, 0, 255).astype(np.uint8), "RGB").save(OUT_DIR / "ki_plaster_col.png")
    _height_to_normal(0.5 * np1 + 0.5 * np2, strength=1.4).save(OUT_DIR / "ki_plaster_nrm.png")

    # 4. Worn Warm Wood Countertop / Table (512x512, subtle rich grain)
    S = 512
    yy, xx = np.mgrid[0:S, 0:S].astype(np.float32)
    nw = _tileable_noise(S, 4, seed=401)
    grain = 0.5 + 0.5 * np.sin((yy / S * 14.0 + nw * 1.4) * math.pi * 2.0)
    grain2 = _tileable_noise(S, 5, seed=402)
    w_val = 0.45 * grain + 0.55 * grain2
    wcol = np.zeros((S, S, 3), dtype=np.float32)
    wcol[:, :, 0] = 0.28 + 0.13 * w_val
    wcol[:, :, 1] = 0.17 + 0.09 * w_val
    wcol[:, :, 2] = 0.10 + 0.05 * w_val
    # Plank seams
    plank_seam = ((yy.astype(np.int32) % 64) < 2)
    wcol = np.where(plank_seam[:, :, None], wcol * 0.78, wcol)
    Image.fromarray(np.clip(wcol * 255, 0, 255).astype(np.uint8), "RGB").save(OUT_DIR / "ki_wood_col.png")
    _height_to_normal(w_val - 0.22 * plank_seam.astype(np.float32), strength=0.9).save(OUT_DIR / "ki_wood_nrm.png")

    # 5. Cork Notice Board (256x256)
    nc = _tileable_noise(256, 5, seed=501)
    nc2 = _tileable_noise(256, 6, seed=502)
    ccol = np.zeros((256, 256, 3), dtype=np.float32)
    ccol[:, :, 0] = 0.56 + 0.18 * nc - 0.10 * nc2
    ccol[:, :, 1] = 0.39 + 0.13 * nc - 0.08 * nc2
    ccol[:, :, 2] = 0.22 + 0.08 * nc - 0.05 * nc2
    Image.fromarray(np.clip(ccol * 255, 0, 255).astype(np.uint8), "RGB").save(OUT_DIR / "ki_cork_col.png")

    # 6. Child's Crayon Ant Drawing (512x512, simple black ant, NO text!)
    img = Image.new("RGB", (512, 512), (242, 236, 220))
    d = ImageDraw.Draw(img)
    # Soft paper tint
    d.rectangle([10, 10, 502, 502], outline=(218, 208, 188), width=4)
    # Simple crayon ground scribble at bottom
    for k in range(6):
        pts = [(40 + i * 35, 392 + k * 7 + (i % 2) * 5) for i in range(13)]
        d.line(pts, fill=(138, 118, 86), width=5)
    # Simple crayon sun-circle? No, keep it pure child's ant drawing
    ink = (28, 26, 24)
    # Abdomen (left), thorax (mid), head (right) - tilted slightly playful
    d.ellipse([95, 225, 215, 325], fill=ink, outline=ink, width=6)
    d.ellipse([212, 242, 292, 308], fill=ink, outline=ink, width=6)
    d.ellipse([288, 218, 378, 300], fill=ink, outline=ink, width=6)
    # Little white dot eye
    d.ellipse([338, 238, 355, 255], fill=(242, 236, 220))
    # 6 wobbly legs
    legs = [
        [(232, 296), (205, 350), (175, 392)],
        [(252, 302), (255, 354), (246, 398)],
        [(272, 298), (305, 348), (330, 392)],
        [(225, 248), (195, 205), (168, 190)],
        [(252, 242), (258, 196), (244, 178)],
        [(274, 246), (300, 204), (324, 188)],
    ]
    for lp in legs:
        d.line(lp, fill=ink, width=9, joint="curve")
    # 2 antennae
    d.line([(356, 226), (392, 176), (426, 166)], fill=ink, width=7, joint="curve")
    d.line([(336, 222), (358, 168), (388, 150)], fill=ink, width=7, joint="curve")
    # Slight blur so it feels waxy crayon
    img = img.filter(ImageFilter.GaussianBlur(radius=0.8))
    img.save(OUT_DIR / "ki_ant_drawing.png")


# ---------------------------------------------------------------------------
# Irregular peel-away panel generator
# ---------------------------------------------------------------------------

def build_irregular_grid(
    u0: float,
    u1: float,
    v0: float,
    v1: float,
    nu: int,
    nv: int,
    rng: random.Random,
    jitter_u: float = 0.055,
    jitter_v: float = 0.055,
) -> List[List[Tuple[float, float]]]:
    """Returns list of convex-ish quad polygons covering [u0,u1]x[v0,v1] with matching shared edges."""
    us = [u0 + (u1 - u0) * i / nu for i in range(nu + 1)]
    vs = [v0 + (v1 - v0) * j / nv for j in range(nv + 1)]
    grid: List[List[Tuple[float, float]]] = []
    for j in range(nv + 1):
        row: List[Tuple[float, float]] = []
        for i in range(nu + 1):
            u, v = us[i], vs[j]
            if 0 < i < nu:
                u += rng.uniform(-jitter_u, jitter_u)
            if 0 < j < nv:
                v += rng.uniform(-jitter_v, jitter_v)
            row.append((u, v))
        grid.append(row)
    polys: List[List[Tuple[float, float]]] = []
    for j in range(nv):
        for i in range(nu):
            p00 = grid[j][i]
            p10 = grid[j][i + 1]
            p11 = grid[j + 1][i + 1]
            p01 = grid[j + 1][i]
            polys.append([p00, p10, p11, p01])
    return polys


def fmt_pts2(pts: Sequence[Tuple[float, float]]) -> str:
    return "[" + ",".join(f"({x:.4f},{y:.4f})" for x, y in pts) + "]"


def fmt_pts3(pts: Sequence[Tuple[float, float, float]]) -> str:
    return "[" + ",".join(f"({x:.3f},{y:.3f},{z:.3f})" for x, y, z in pts) + "]"


def poly_centroid(pts: Sequence[Tuple[float, float]]) -> Tuple[float, float]:
    n = float(len(pts))
    return sum(p[0] for p in pts) / n, sum(p[1] for p in pts) / n


# ---------------------------------------------------------------------------
# Kitchen Builder -> kitchen.sculta
# ---------------------------------------------------------------------------

def build_kitchen_sculta() -> Tuple[str, List[str]]:
    lines: List[str] = []
    ceil_parts: List[str] = []
    rng = random.Random(20261226)

    def emit(s: str = "") -> None:
        lines.append(s)

    emit("# LANG KITCHEN - Episode 2 Scene 1 (generated by build_kitchen.py)")
    emit("# Units: metres, Z-up, floor z=0. All names ki_*")
    emit('units("m")')
    emit("")
    emit("# --- Materials ---")
    emit('mat_def("ki_mat_floor", color=(0.56,0.30,0.20), metallic=0.0, roughness=0.58, base_color_tex="ki_floor_col.png", normal_tex="ki_floor_nrm.png", normal_scale=0.75, orm_tex="ki_floor_orm.png")')
    emit('mat_def("ki_mat_tile", color=(0.76,0.74,0.70), metallic=0.0, roughness=0.30, base_color_tex="ki_tile_col.png", normal_tex="ki_tile_nrm.png", normal_scale=0.55, orm_tex="ki_tile_orm.png")')
    emit('mat_def("ki_mat_plaster", color=(0.68,0.62,0.52), metallic=0.0, roughness=0.86, base_color_tex="ki_plaster_col.png")')
    emit('mat_def("ki_mat_ceiling", color=(0.72,0.69,0.63), metallic=0.0, roughness=0.88, noise_scale=2.2, noise_seed=17, noise_octaves=3, noise_color=0.05)')
    emit('mat_def("ki_mat_wood_top", color=(0.38,0.24,0.14), metallic=0.0, roughness=0.52, base_color_tex="ki_wood_col.png", normal_tex="ki_wood_nrm.png", normal_scale=0.45)')
    emit('mat_def("ki_mat_wood_dark", color=(0.24,0.15,0.09), metallic=0.0, roughness=0.60, base_color_tex="ki_wood_col.png", normal_tex="ki_wood_nrm.png", normal_scale=0.40)')
    emit('mat_def("ki_mat_cabinet", color=(0.50,0.55,0.50), metallic=0.0, roughness=0.52, noise_scale=4.0, noise_seed=23, noise_octaves=3, noise_color=0.04)')
    emit('mat_def("ki_mat_cabinet_in", color=(0.40,0.42,0.38), metallic=0.0, roughness=0.74)')
    emit('mat_def("ki_mat_trim", color=(0.74,0.70,0.64), metallic=0.0, roughness=0.48)')
    emit('mat_def("ki_mat_toekick", color=(0.12,0.11,0.10), metallic=0.0, roughness=0.78)')
    emit('mat_def("ki_mat_steel", color=(0.68,0.70,0.72), metallic=0.88, roughness=0.26)')
    emit('mat_def("ki_mat_pipe", color=(0.22,0.22,0.25), metallic=0.14, roughness=0.52)')
    emit('mat_def("ki_mat_brass", color=(0.78,0.58,0.22), metallic=0.90, roughness=0.28)')
    emit('mat_def("ki_mat_curtain", color=(0.76,0.70,0.62), metallic=0.0, roughness=0.92, sheen=(0.90,0.82,0.74), sheen_roughness=0.6, translucency=0.28, double_sided=true)')
    emit('mat_def("ki_mat_towel", color=(0.64,0.26,0.20), metallic=0.0, roughness=0.92, double_sided=true)')
    emit('mat_def("ki_mat_mug_a", color=(0.86,0.82,0.74), metallic=0.0, roughness=0.24)')
    emit('mat_def("ki_mat_mug_b", color=(0.29,0.43,0.52), metallic=0.0, roughness=0.22)')
    emit('mat_def("ki_mat_bowl", color=(0.58,0.38,0.22), metallic=0.0, roughness=0.45)')
    emit('mat_def("ki_mat_apple", color=(0.72,0.18,0.14), metallic=0.0, roughness=0.34)')
    emit('mat_def("ki_mat_orange", color=(0.88,0.48,0.12), metallic=0.0, roughness=0.42)')
    emit('mat_def("ki_mat_lemon", color=(0.90,0.78,0.18), metallic=0.0, roughness=0.38)')
    emit('mat_def("ki_mat_glass_jar", color=(0.85,0.90,0.88), metallic=0.0, roughness=0.14, alpha=0.55)')
    emit('mat_def("ki_mat_spice_a", color=(0.68,0.26,0.14), metallic=0.0, roughness=0.80)')
    emit('mat_def("ki_mat_spice_b", color=(0.78,0.58,0.16), metallic=0.0, roughness=0.80)')
    emit('mat_def("ki_mat_spice_c", color=(0.30,0.42,0.20), metallic=0.0, roughness=0.82)')
    emit('mat_def("ki_mat_cork", color=(0.60,0.42,0.24), metallic=0.0, roughness=0.88, base_color_tex="ki_cork_col.png")')
    emit('mat_def("ki_mat_paper", color=(0.94,0.91,0.83), metallic=0.0, roughness=0.86)')
    emit('mat_def("ki_mat_ant_art", color=(0.96,0.94,0.88), metallic=0.0, roughness=0.82, base_color_tex="ki_ant_drawing.png")')
    emit('mat_def("ki_mat_pot", color=(0.66,0.33,0.21), metallic=0.0, roughness=0.78)')
    emit('mat_def("ki_mat_soil", color=(0.20,0.14,0.09), metallic=0.0, roughness=0.95)')
    emit('mat_def("ki_mat_leaf", color=(0.26,0.48,0.22), metallic=0.0, roughness=0.55, double_sided=true)')
    emit('mat_def("ki_mat_led_warm", color=(1.0,0.86,0.62), metallic=0.0, roughness=0.2, emissive=(1.0,0.78,0.45), emissive_strength=3.5)')
    emit("")

    # 1. Floor (0.30 m terracotta tiles -> uv_project scale 1/1.2 = 0.8333 for 4x4 tile tex)
    emit("# --- Floor (terracotta 0.30m tiles) ---")
    emit('ki_floor = box(4.64, 5.04, 0.06) | move(0.0, -0.20, -0.03) | uv_project(mode="planar", axis=z, scale=0.8333, offset=(0.0,0.0)) | mat("ki_mat_floor") | group("ki_floor")')
    emit("")

    # 2. Peel-away Back Wall (y=2.2..2.32), window opening x -0.8..0.8, z 1.05..2.30
    emit("# --- Back Wall Peel-Away Chunks (y=2.2..2.32, window opening x -0.8..0.8, z 1.05..2.30) ---")
    back_regions = [
        (-2.32, -0.80, 0.0, 2.70, 2, 4),   # Left of window
        (0.80, 2.32, 0.0, 2.70, 2, 4),     # Right of window
        (-0.80, 0.80, 0.0, 1.05, 2, 2),    # Below window
        (-0.80, 0.80, 2.30, 2.70, 2, 1),   # Above window
    ]
    idx = 1
    for u0, u1, v0, v1, nu, nv in back_regions:
        polys = build_irregular_grid(u0, u1, v0, v1, nu, nv, rng, 0.045, 0.045)
        for p in polys:
            cx, cz = poly_centroid(p)
            name = f"ki_wall_back_{idx:02d}"
            # extrude2d in XY (here X, Z) from z0=0..0.12 then rot(90,0,0) sends +Z -> -Y?
            # Let's verify: rot(-90, 0, 0) maps (x, y, z) -> (x, z, -y) -> nope, want (x, y_local, z_local) -> (x, 2.2+z_extrude, y_local).
            # Rx(+90): (x, y, z) -> (x, -z, y). Extruding from z0=-0.12 to 0 -> -z goes 0..+0.12 -> y goes 2.2..2.32!
            emit(
                f'{name} = extrude2d({fmt_pts2(p)}, -0.12, 0.0) | rot(90,0,0) | move(0.0, 2.20, 0.0) '
                f'| smooth(angle=20) | uv_project(mode="planar", axis=y, scale=0.45, offset=(0.0,0.0)) | mat("ki_mat_plaster") | group("ki_walls_back") '
                f'| pivot(({cx:.3f}, 2.260, {cz:.3f}))'
            )
            idx += 1
    emit("")

    # Lower wall white tile backsplash behind counter (x -1.35..2.2, z 0.90..1.50, y 2.188..2.20)
    emit("# --- White Tile Backsplash (z 0.90..1.50 behind counter, clear of window) ---")
    emit('ki_tile_l = box(0.55, 0.012, 0.60) | move(-1.075, 2.194, 1.20) | uv_project(mode="box", scale=1.65) | mat("ki_mat_tile") | group("ki_walls_back")')
    emit('ki_tile_mid = box(1.60, 0.012, 0.15) | move(0.0, 2.194, 0.975) | uv_project(mode="box", scale=1.65) | mat("ki_mat_tile") | group("ki_walls_back")')
    emit('ki_tile_r = box(1.40, 0.012, 0.60) | move(1.50, 2.194, 1.20) | uv_project(mode="box", scale=1.65) | mat("ki_mat_tile") | group("ki_walls_back")')
    emit("")

    # 3. Peel-away Right Wall (x=2.2..2.32), door opening y -1.45..-0.55, z 0..2.05
    emit("# --- Right Wall Peel-Away Chunks (x=2.2..2.32, door opening y -1.45..-0.55, z 0..2.05) ---")
    right_regions = [
        (-2.60, -1.45, 0.0, 2.70, 2, 4),   # South of door
        (-0.55, 2.20, 0.0, 2.70, 4, 4),    # North of door
        (-1.45, -0.55, 2.05, 2.70, 2, 1),  # Above door
    ]
    idx = 1
    for u0, u1, v0, v1, nu, nv in right_regions:
        polys = build_irregular_grid(u0, u1, v0, v1, nu, nv, rng, 0.045, 0.045)
        for p in polys:
            cy, cz = poly_centroid(p)
            name = f"ki_wall_right_{idx:02d}"
            # Map (u=y, v=z, w=depth 0..0.12): Rx(90): (u, v, w) -> (u, -w, v); then Rz(90): (u, -w, v) -> (w, u, v)
            emit(
                f'{name} = extrude2d({fmt_pts2(p)}, 0.0, 0.12) | rot(90,0,90) | move(2.20, 0.0, 0.0) '
                f'| smooth(angle=20) | uv_project(mode="planar", axis=x, scale=0.45, offset=(0.0,0.0)) | mat("ki_mat_plaster") | group("ki_walls_right") '
                f'| pivot((2.260, {cy:.3f}, {cz:.3f}))'
            )
            idx += 1
    emit("")

    # 4. Peel-away Left Wall (x=-2.32..-2.20)
    emit("# --- Left Wall Peel-Away Chunks (x=-2.32..-2.20) ---")
    idx = 1
    polys = build_irregular_grid(-2.60, 2.20, 0.0, 2.70, 6, 4, rng, 0.05, 0.05)
    for p in polys:
        cy, cz = poly_centroid(p)
        name = f"ki_wall_left_{idx:02d}"
        emit(
            f'{name} = extrude2d({fmt_pts2(p)}, -0.12, 0.0) | rot(90,0,90) | move(-2.20, 0.0, 0.0) '
            f'| smooth(angle=20) | uv_project(mode="planar", axis=x, scale=0.45, offset=(0.0,0.0)) | mat("ki_mat_plaster") | group("ki_walls_left") '
            f'| pivot((-2.260, {cy:.3f}, {cz:.3f}))'
        )
        idx += 1
    emit("")

    # Baseboards (skirting boards) on walls clear of cupboards/door
    emit("# --- Baseboards ---")
    emit('ki_skirting_l = box(0.018, 4.80, 0.10) | move(-2.191, -0.20, 0.05) | mat("ki_mat_trim") | group("ki_trim")')
    emit('ki_skirting_r1 = box(0.018, 1.15, 0.10) | move(2.191, -2.025, 0.05) | mat("ki_mat_trim") | group("ki_trim")')
    emit('ki_skirting_r2 = box(0.018, 2.15, 0.10) | move(2.191, 0.525, 0.05) | mat("ki_mat_trim") | group("ki_trim")')
    emit('ki_skirting_b = box(0.85, 0.018, 0.10) | move(-1.775, 2.191, 0.05) | mat("ki_mat_trim") | group("ki_trim")')
    emit("")

    # 5. Ceiling Peel-Away Chunks + 6 Breakable Ceiling Boards (x -0.9..0.9, y -0.9..-0.4)
    emit("# --- Ceiling Peel-Away Chunks (z=2.70..2.79) ---")
    ceil_regions = [
        (-2.32, 2.32, -0.40, 2.32, 6, 4),   # North of beam zone
        (-2.32, 2.32, -2.60, -0.90, 6, 3),  # South of beam zone
        (-2.32, -0.90, -0.90, -0.40, 2, 1), # West of beam zone
        (0.90, 2.32, -0.90, -0.40, 2, 1),   # East of beam zone
    ]
    idx = 1
    for u0, u1, v0, v1, nu, nv in ceil_regions:
        polys = build_irregular_grid(u0, u1, v0, v1, nu, nv, rng, 0.045, 0.045)
        for p in polys:
            cx, cy = poly_centroid(p)
            name = f"ki_ceil_{idx:02d}"
            ceil_parts.append(name)
            emit(
                f'{name} = extrude2d({fmt_pts2(p)}, 2.70, 2.79) | uv_project(mode="box", scale=0.5) '
                f'| mat("ki_mat_ceiling") | group("ki_ceiling") | pivot(({cx:.3f}, {cy:.3f}, 2.745))'
            )
            idx += 1

    emit("# --- Breakable Ceiling Beam Boards (x -0.9..0.9, y -0.9..-0.4) ---")
    for b in range(6):
        bx0 = -0.90 + b * 0.30
        bx1 = bx0 + 0.30
        bm = 0.5 * (bx0 + bx1)
        # Splintered inner edge around y=-0.65 (subtle zigzag along front/back inner break)
        pts = [
            (bx0, -0.90),
            (bx0 + 0.09, -0.885),
            (bx0 + 0.21, -0.90),
            (bx1, -0.90),
            (bx1, -0.40),
            (bx1 - 0.10, -0.42),
            (bx0 + 0.11, -0.40),
            (bx0, -0.40),
        ]
        # Make inner edges slightly staggered so they look splintered
        s1 = rng.uniform(-0.025, 0.025)
        s2 = rng.uniform(-0.025, 0.025)
        pts = [
            (bx0, -0.90), (bx0 + 0.09, -0.875 + s1), (bx0 + 0.21, -0.905 - s2), (bx1, -0.90),
            (bx1, -0.40), (bx0 + 0.20, -0.425 + s2), (bx0 + 0.08, -0.395 - s1), (bx0, -0.40),
        ]
        name = f"ki_ceil_break_{b + 1}"
        ceil_parts.append(name)
        emit(
            f'{name} = extrude2d({fmt_pts2(pts)}, 2.70, 2.785) | uv_project(mode="box", scale=0.8) '
            f'| mat("ki_mat_wood_dark") | group("ki_ceil_break") | pivot(({bm:.3f}, -0.650, 2.742))'
        )
    emit("")

    # 6. Window in Back Wall (x -0.8..0.8, z 1.05..2.30) — NO GLASS!
    emit("# --- Window Frame, Mullion, Transom, Sill, Rod & Curtains (OPEN panes, NO glass) ---")
    # Outer jambs/head/bottom (0.06 thick)
    emit('ki_win_frame_l = box(0.06, 0.14, 1.25) | move(-0.77, 2.26, 1.675) | mat("ki_mat_trim") | group("ki_window")')
    emit('ki_win_frame_r = box(0.06, 0.14, 1.25) | move(0.77, 2.26, 1.675) | mat("ki_mat_trim") | group("ki_window")')
    emit('ki_win_frame_t = box(1.60, 0.14, 0.06) | move(0.0, 2.26, 2.27) | mat("ki_mat_trim") | group("ki_window")')
    emit('ki_win_frame_b = box(1.60, 0.14, 0.06) | move(0.0, 2.26, 1.08) | mat("ki_mat_trim") | group("ki_window")')
    # Interior casing trim around window
    emit('ki_win_case_l = box(0.075, 0.018, 1.38) | move(-0.835, 2.191, 1.685) | mat("ki_mat_trim") | group("ki_window")')
    emit('ki_win_case_r = box(0.075, 0.018, 1.38) | move(0.835, 2.191, 1.685) | mat("ki_mat_trim") | group("ki_window")')
    emit('ki_win_case_t = box(1.745, 0.018, 0.075) | move(0.0, 2.191, 2.338) | mat("ki_mat_trim") | group("ki_window")')
    # Mullion (vertical at x=0) and Transom (horizontal at z=1.75), 0.035 thick
    emit('ki_win_mullion = box(0.035, 0.055, 1.19) | move(0.0, 2.26, 1.675) | mat("ki_mat_trim") | group("ki_window")')
    emit('ki_win_transom = box(1.48, 0.055, 0.035) | move(0.0, 2.26, 1.75) | mat("ki_mat_trim") | group("ki_window")')
    # Sill 0.18 deep with rounded nose overhang
    emit('ki_win_sill = box(1.78, 0.18, 0.034) | move(0.0, 2.22, 1.052) | bevel("top_rim", 0.008, segs=2) | mat("ki_mat_trim") | group("ki_window")')
    # Curtain rod + finials + brackets
    emit('ki_curtain_rod = cyl(0.013, 2.08, segs=16, axis=x) | move(0.0, 2.12, 2.41) | mat("ki_mat_brass") | group("ki_window")')
    emit('ki_curtain_fin_l = sphere(0.024, segs=12, rings=8) | move(-1.05, 2.12, 2.41) | mat("ki_mat_brass") | group("ki_window")')
    emit('ki_curtain_fin_r = sphere(0.024, segs=12, rings=8) | move(1.05, 2.12, 2.41) | mat("ki_mat_brass") | group("ki_window")')
    emit('ki_curtain_brk_l = box(0.022, 0.09, 0.035) | move(-0.92, 2.16, 2.41) | mat("ki_mat_brass") | group("ki_window")')
    emit('ki_curtain_brk_r = box(0.022, 0.09, 0.035) | move(0.92, 2.16, 2.41) | mat("ki_mat_brass") | group("ki_window")')

    # Two thin cotton curtains pushed to sides with real wave folds (sheet/extrude via loft)
    def emit_curtain(name: str, x_min: float, x_max: float) -> None:
        sections = []
        n_pts = 18
        for z_idx, z_val in enumerate([1.07, 1.42, 1.78, 2.12, 2.40]):
            t = z_idx / 4.0
            # Slight pinch around middle height for natural pushed-aside drape
            pinch = 1.0 - 0.16 * math.sin(t * math.pi)
            cx_side = x_min if x_min < 0 else x_max
            ring = []
            for k in range(n_pts):
                u = k / (n_pts - 1)
                x = cx_side + ((x_max if x_min < 0 else x_min) - cx_side) * u * pinch
                wave = 0.028 * math.sin(u * math.pi * 5.0 + 0.3) * (1.0 - 0.25 * t)
                y = 2.115 + wave - 0.012 * math.sin(t * math.pi)
                ring.append((x, y))
            # Close ribbon with small thickness (0.008 m)
            back = [(x, y + 0.009) for (x, y) in reversed(ring)]
            sections.append(f"({z_val:.3f},{fmt_pts2(ring + back)})")
        emit(f'{name} = loft([{",".join(sections)}]) | smooth(angle=65) | mat("ki_mat_curtain") | group("ki_window")')

    emit_curtain("ki_curtain_l", -0.96, -0.56)
    emit_curtain("ki_curtain_r", 0.56, 0.96)
    emit("")

    # 7. Countertop (x -1.35..2.20, y 1.60..2.20, top z=0.90, 0.04 thick) with sink cutout hole
    emit("# --- Countertop & Recessed Steel Sink ---")
    ct_outer = [(-1.35, 1.60), (2.20, 1.60), (2.20, 2.20), (-1.35, 2.20)]
    sink_hole = [(-0.275, 1.70), (0.275, 1.70), (0.275, 2.10), (-0.275, 2.10)]
    emit(
        f'ki_counter_top = extrude2d({fmt_pts2(ct_outer)}, 0.86, 0.90, holes=[{fmt_pts2(sink_hole)}]) '
        f'| uv_project(mode="box", scale=0.8) | mat("ki_mat_wood_top") | group("ki_counter")'
    )
    # Rounded bullnose edge along front y=1.60
    emit('ki_counter_nose = cyl(0.02, 3.55, segs=16, axis=x) | move(0.425, 1.60, 0.88) | smooth(angle=65) | mat("ki_mat_wood_top") | group("ki_counter")')
    # Steel sink recessed basin (centred x=0, y=1.90, 0.55 x 0.40, 0.18 deep -> floor z=0.72)
    emit('ki_sink_floor = box(0.57, 0.42, 0.015) | move(0.0, 1.90, 0.722) | mat("ki_mat_steel") | group("ki_sink")')
    emit('ki_sink_wall_f = box(0.57, 0.012, 0.18) | move(0.0, 1.706, 0.81) | mat("ki_mat_steel") | group("ki_sink")')
    emit('ki_sink_wall_b = box(0.57, 0.012, 0.18) | move(0.0, 2.094, 0.81) | mat("ki_mat_steel") | group("ki_sink")')
    emit('ki_sink_wall_l = box(0.012, 0.40, 0.18) | move(-0.269, 1.90, 0.81) | mat("ki_mat_steel") | group("ki_sink")')
    emit('ki_sink_wall_r = box(0.012, 0.40, 0.18) | move(0.269, 1.90, 0.81) | mat("ki_mat_steel") | group("ki_sink")')
    # Sink rim bezel sitting flush at z=0.903
    rim_out = [(-0.295, 1.68), (0.295, 1.68), (0.295, 2.12), (-0.295, 2.12)]
    emit(f'ki_sink_rim = extrude2d({fmt_pts2(rim_out)}, 0.899, 0.906, holes=[{fmt_pts2(sink_hole)}]) | mat("ki_mat_steel") | group("ki_sink")')
    emit('ki_sink_drain = cyl(0.036, 0.008, segs=20) | move(0.0, 1.90, 0.731) | mat("ki_mat_toekick") | group("ki_sink")')
    # Curved gooseneck tap
    emit('ki_tap_base = cyl(0.030, 0.025, segs=20) | move(0.0, 2.135, 0.912) | mat("ki_mat_steel") | group("ki_sink")')
    emit('ki_tap_neck = tube(bezier([(0.0,2.135,0.92),(0.0,2.135,1.18),(0.0,1.98,1.24),(0.0,1.93,1.08)], segs=20), r=0.012) | smooth(angle=65) | mat("ki_mat_steel") | group("ki_sink")')
    emit('ki_tap_handle = box(0.014, 0.08, 0.014) | rot(0,0,-25) | move(0.055, 2.125, 0.945) | mat("ki_mat_steel") | group("ki_sink")')
    emit('ki_tap_stem = cyl(0.012, 0.04, segs=12) | move(0.045, 2.135, 0.925) | mat("ki_mat_steel") | group("ki_sink")')
    emit("")

    # 8. Under-sink cupboard (opening x -0.40..0.40, z 0.10..0.82, hollow to y=2.15)
    # CLEAR BOX: x -0.22..0.22, y 1.70..1.95, z 0.10..0.40 -> pipe stays at y>=1.98 or z>=0.46!
    emit("# --- Under-Sink Cupboard Carcass, Pipe Trap & Two Pivoted Doors ---")
    emit('ki_cab_sink_floor = box(0.84, 0.56, 0.02) | move(0.0, 1.88, 0.09) | mat("ki_mat_cabinet_in") | group("ki_cupboards")')
    emit('ki_cab_sink_back = box(0.84, 0.02, 0.78) | move(0.0, 2.16, 0.48) | mat("ki_mat_cabinet_in") | group("ki_cupboards")')
    emit('ki_cab_sink_l = box(0.02, 0.56, 0.78) | move(-0.41, 1.88, 0.48) | mat("ki_mat_cabinet_in") | group("ki_cupboards")')
    emit('ki_cab_sink_r = box(0.02, 0.56, 0.78) | move(0.41, 1.88, 0.48) | mat("ki_mat_cabinet_in") | group("ki_cupboards")')
    emit('ki_cab_sink_rail = box(0.82, 0.03, 0.04) | move(0.0, 1.615, 0.84) | mat("ki_mat_cabinet") | group("ki_cupboards")')
    # Pipe trap (clear of vial case box x -0.22..0.22, y 1.70..1.95, z 0.10..0.40)
    emit('ki_sink_pipe = tube([(0.0,1.90,0.72),(0.0,1.90,0.56),(0.0,2.02,0.53),(0.0,2.03,0.45),(0.0,2.08,0.45),(0.0,2.10,0.52),(0.0,2.17,0.52)], r=0.024) | smooth(angle=65) | mat("ki_mat_pipe") | group("ki_sink")')

    # Helper for panelled shaker door
    def emit_shaker_door(
        name: str, x0: float, x1: float, z0: float, z1: float, y_front: float,
        knob_x: float, knob_z: float, pivot_pt: Tuple[float, float, float] | None = None,
        grp: str = "ki_cupboards",
    ) -> None:
        w = x1 - x0
        h = z1 - z0
        cx = 0.5 * (x0 + x1)
        cz = 0.5 * (z0 + z1)
        st = 0.048
        # Frame stiles/rails + recessed inner panel
        parts = [
            f'box({w:.4f}, 0.014, {h:.4f}) | move({cx:.4f}, {y_front + 0.013:.4f}, {cz:.4f})',
            f'box({st:.4f}, 0.008, {h:.4f}) | move({x0 + st/2:.4f}, {y_front + 0.004:.4f}, {cz:.4f})',
            f'box({st:.4f}, 0.008, {h:.4f}) | move({x1 - st/2:.4f}, {y_front + 0.004:.4f}, {cz:.4f})',
            f'box({w - 2*st:.4f}, 0.008, {st:.4f}) | move({cx:.4f}, {y_front + 0.004:.4f}, {z0 + st/2:.4f})',
            f'box({w - 2*st:.4f}, 0.008, {st:.4f}) | move({cx:.4f}, {y_front + 0.004:.4f}, {z1 - st/2:.4f})',
        ]
        body_expr = "add([" + ", ".join(parts) + "])"
        piv_s = f" | pivot(({pivot_pt[0]:.4f}, {pivot_pt[1]:.4f}, {pivot_pt[2]:.4f}))" if pivot_pt else ""
        emit(f'{name} = {body_expr} | mat("ki_mat_cabinet") | group("{grp}"){piv_s}')
        # Brass knob attached inside same movable part? For pivoted sink doors, let's union knob on separate part OR omit? Better separate? No, if knob stays behind when door rotates, that looks broken!
        # Let's include knob geometry directly on door as small sphere? Wait: Sculta mesh is single material per part, so either brass-colored? Using a separate knob child works with group pivot, OR just use one brass knob part for fixed doors and group sinkdoor with knob!

    # Actually let's check group pivot: if we put ki_sinkdoor_l_panel + ki_sinkdoor_l_knob in a group, or keep ki_sinkdoor_l as the door name!
    # The prompt specifically asks: "Two doors, separate parts ki_sinkdoor_l and ki_sinkdoor_r, pivots on their outer edges."
    # Keeping the panel + knob geometry as a single part ensures rotating ki_sinkdoor_l in animation rotates the knob too!
    # Wait: or slightly simpler, the knob moves with the door if it's unioned into ki_sinkdoor_l (cabinet color) OR a child group. Let's union a sculpted pull bar into ki_sinkdoor_l and keep it crisp!
    def emit_movable_door(
        name: str, x0: float, x1: float, z0: float, z1: float, y_front: float,
        knob_x: float, knob_z: float, pivot_pt: Tuple[float, float, float],
    ) -> None:
        w = x1 - x0
        h = z1 - z0
        cx = 0.5 * (x0 + x1)
        cz = 0.5 * (z0 + z1)
        st = 0.048
        parts = [
            f'box({w:.4f}, 0.014, {h:.4f}) | move({cx:.4f}, {y_front + 0.013:.4f}, {cz:.4f})',
            f'box({st:.4f}, 0.008, {h:.4f}) | move({x0 + st/2:.4f}, {y_front + 0.004:.4f}, {cz:.4f})',
            f'box({st:.4f}, 0.008, {h:.4f}) | move({x1 - st/2:.4f}, {y_front + 0.004:.4f}, {cz:.4f})',
            f'box({w - 2*st:.4f}, 0.008, {st:.4f}) | move({cx:.4f}, {y_front + 0.004:.4f}, {z0 + st/2:.4f})',
            f'box({w - 2*st:.4f}, 0.008, {st:.4f}) | move({cx:.4f}, {y_front + 0.004:.4f}, {z1 - st/2:.4f})',
        ]
        emit(
            f'{name} = add([{" , ".join(parts)}]) | mat("ki_mat_cabinet") | group("ki_cupboards") '
            f'| pivot(({pivot_pt[0]:.4f}, {pivot_pt[1]:.4f}, {pivot_pt[2]:.4f}))'
        )
        # Separate brass knob part with the exact same hinge pivot so it rotates cleanly with the door
        knob_parts = [
            f'cyl(0.010, 0.022, segs=12, axis=y) | move({knob_x:.4f}, {y_front - 0.010:.4f}, {knob_z:.4f})',
            f'sphere(0.016, segs=12, rings=8) | move({knob_x:.4f}, {y_front - 0.024:.4f}, {knob_z:.4f})',
        ]
        emit(
            f'{name}_knob = add([{" , ".join(knob_parts)}]) | mat("ki_mat_brass") | group("ki_cupboards") '
            f'| pivot(({pivot_pt[0]:.4f}, {pivot_pt[1]:.4f}, {pivot_pt[2]:.4f}))'
        )

    emit_movable_door("ki_sinkdoor_l", -0.398, -0.002, 0.102, 0.818, 1.600, -0.055, 0.720, (-0.398, 1.600, 0.460))
    emit_movable_door("ki_sinkdoor_r",  0.002,  0.398, 0.102, 0.818, 1.600,  0.055, 0.720, ( 0.398, 1.600, 0.460))
    emit("")

    # Other lower cupboards (carcass + toe-kick + panelled doors with 4 mm gaps + brass knobs)
    emit("# --- Other Lower Cupboards & Toe-Kick ---")
    emit('ki_toekick = box(3.55, 0.50, 0.10) | move(0.425, 1.94, 0.05) | mat("ki_mat_toekick") | group("ki_cupboards")')
    emit('ki_cab_left = box(0.95, 0.57, 0.76) | move(-0.875, 1.915, 0.48) | mat("ki_mat_cabinet") | group("ki_cupboards")')
    emit('ki_cab_right = box(1.80, 0.57, 0.76) | move(1.30, 1.915, 0.48) | mat("ki_mat_cabinet") | group("ki_cupboards")')

    gap = 0.004
    # Left 2 doors: x -1.35..-0.40
    lw = (0.95 - 3 * gap) / 2.0
    for i in range(2):
        dx0 = -1.35 + gap + i * (lw + gap)
        dx1 = dx0 + lw
        kx = dx1 - 0.055 if i == 0 else dx0 + 0.055
        emit_shaker_door(f"ki_ldoor_{i+1}", dx0, dx1, 0.102, 0.848, 1.600, kx, 0.720)
        emit(f'ki_lknob_{i+1} = sphere(0.015, segs=12, rings=8) | move({kx:.4f}, 1.584, 0.720) | mat("ki_mat_brass") | group("ki_cupboards")')

    # Right side: 3 drawers (x 0.40..1.00) + 2 doors (x 1.00..2.20)
    dr_heights = [(0.104, 0.340), (0.346, 0.590), (0.596, 0.846)]
    for i, (z0, z1) in enumerate(dr_heights):
        emit_shaker_door(f"ki_drawer_{i+1}", 0.404, 0.996, z0, z1, 1.600, 0.700, 0.5 * (z0 + z1))
        emit(f'ki_dknob_{i+1} = sphere(0.015, segs=12, rings=8) | move(0.700, 1.584, {0.5*(z0+z1):.4f}) | mat("ki_mat_brass") | group("ki_cupboards")')
    rw = (1.20 - 3 * gap) / 2.0
    for i in range(2):
        dx0 = 1.00 + gap + i * (rw + gap)
        dx1 = dx0 + rw
        kx = dx1 - 0.055 if i == 0 else dx0 + 0.055
        emit_shaker_door(f"ki_rdoor_{i+1}", dx0, dx1, 0.102, 0.848, 1.600, kx, 0.720)
        emit(f'ki_rknob_{i+1} = sphere(0.015, segs=12, rings=8) | move({kx:.4f}, 1.584, 0.720) | mat("ki_mat_brass") | group("ki_cupboards")')
    emit("")

    # 9. Wall cupboards each side of window (z 1.55..2.35), keeping clock (1.25, 2.13, 2.47, r=0.14) completely clear!
    emit("# --- Upper Wall Cupboards (z 1.55..2.35, clear of window & clock space) ---")
    # Left wall cupboard: x -1.35..-0.88 (1 door)
    emit('ki_wcab_l = box(0.47, 0.34, 0.80) | move(-1.115, 2.03, 1.95) | mat("ki_mat_cabinet") | group("ki_cupboards")')
    emit_shaker_door("ki_wcab_l_door", -1.346, -0.884, 1.554, 2.346, 1.842, -0.940, 1.660)
    emit('ki_wcab_l_knob = sphere(0.014, segs=12, rings=8) | move(-0.940, 1.826, 1.660) | mat("ki_mat_brass") | group("ki_cupboards")')
    # Right wall cupboard: x 1.44..2.18 (2 doors) — clear of clock (1.25, 2.13, 2.47, r=0.14)!
    emit('ki_wcab_r = box(0.74, 0.34, 0.80) | move(1.81, 2.03, 1.95) | mat("ki_mat_cabinet") | group("ki_cupboards")')
    uw = (0.74 - 3 * gap) / 2.0
    for i in range(2):
        dx0 = 1.44 + gap + i * (uw + gap)
        dx1 = dx0 + uw
        kx = dx1 - 0.045 if i == 0 else dx0 + 0.045
        emit_shaker_door(f"ki_wcab_r_door_{i+1}", dx0, dx1, 1.554, 2.346, 1.842, kx, 1.660)
        emit(f'ki_wcab_r_knob_{i+1} = sphere(0.014, segs=12, rings=8) | move({kx:.4f}, 1.826, 1.660) | mat("ki_mat_brass") | group("ki_cupboards")')
    # Small warm under-cupboard LED bar strip under left & right cupboards
    emit('ki_underlight_l = box(0.32, 0.035, 0.012) | move(-1.115, 1.98, 1.544) | mat("ki_mat_led_warm") | group("ki_cupboards")')
    emit('ki_underlight_r = box(0.48, 0.035, 0.012) | move(1.81, 1.98, 1.544) | mat("ki_mat_led_warm") | group("ki_cupboards")')
    emit("")

    # 10. Right Wall Door (opening y -1.45..-0.55, z 0..2.05) — hinged at y=-1.45
    emit("# --- Right Wall Doorway & Pivoted Door (ki_door, hinge at y=-1.45) ---")
    emit('ki_door_frame_s = box(0.15, 0.055, 2.08) | move(2.26, -1.477, 1.04) | mat("ki_mat_trim") | group("ki_door_frame")')
    emit('ki_door_frame_n = box(0.15, 0.055, 2.08) | move(2.26, -0.523, 1.04) | mat("ki_mat_trim") | group("ki_door_frame")')
    emit('ki_door_frame_t = box(0.15, 1.01, 0.055) | move(2.26, -1.00, 2.077) | mat("ki_mat_trim") | group("ki_door_frame")')
    emit('ki_door_case_s = box(0.018, 0.075, 2.13) | move(2.191, -1.505, 1.065) | mat("ki_mat_trim") | group("ki_door_frame")')
    emit('ki_door_case_n = box(0.018, 0.075, 2.13) | move(2.191, -0.495, 1.065) | mat("ki_mat_trim") | group("ki_door_frame")')
    emit('ki_door_case_t = box(0.018, 1.085, 0.075) | move(2.191, -1.00, 2.115) | mat("ki_mat_trim") | group("ki_door_frame")')
    # Panel door slab + mouldings + brass lever handle inside single movable part ki_door
    door_parts = [
        'box(0.032, 0.896, 2.046) | move(2.215, -1.000, 1.025)',
        'box(0.010, 0.11, 2.046) | move(2.196, -1.395, 1.025)',
        'box(0.010, 0.11, 2.046) | move(2.196, -0.605, 1.025)',
        'box(0.010, 0.08, 2.046) | move(2.196, -1.000, 1.025)',
        'box(0.010, 0.896, 0.14) | move(2.196, -1.000, 0.07)',
        'box(0.010, 0.896, 0.16) | move(2.196, -1.000, 0.96)',
        'box(0.010, 0.896, 0.14) | move(2.196, -1.000, 1.98)',
        # Handle escutcheon + lever
        'box(0.012, 0.048, 0.16) | move(2.190, -0.630, 0.96)',
        'cyl(0.010, 0.055, segs=12, axis=x) | move(2.162, -0.630, 0.98)',
        'box(0.018, 0.125, 0.022) | move(2.138, -0.680, 0.98)',
    ]
    emit(f'ki_door = add([{" , ".join(door_parts)}]) | mat("ki_mat_wood_dark") | group("ki_door_grp") | pivot((2.200, -1.450, 1.025))')
    emit("")

    # 11. Small Table (0.9 x 0.6, z=0.74 at (-1.0, -1.5)) & Two Chairs (one knocked over)
    emit("# --- Small Table & Two Chairs (one knocked over) ---")
    tx, ty = -1.0, -1.5
    emit(f'ki_table_top = box(0.90, 0.60, 0.032) | move({tx}, {ty}, 0.724) | bevel("top_rim", 0.008, segs=2) | uv_project(mode="box", scale=1.1) | mat("ki_mat_wood_top") | group("ki_table")')
    emit(f'ki_table_apron_f = box(0.76, 0.025, 0.07) | move({tx}, {ty - 0.22}, 0.673) | mat("ki_mat_wood_dark") | group("ki_table")')
    emit(f'ki_table_apron_b = box(0.76, 0.025, 0.07) | move({tx}, {ty + 0.22}, 0.673) | mat("ki_mat_wood_dark") | group("ki_table")')
    emit(f'ki_table_apron_l = box(0.025, 0.44, 0.07) | move({tx - 0.37}, {ty}, 0.673) | mat("ki_mat_wood_dark") | group("ki_table")')
    emit(f'ki_table_apron_r = box(0.025, 0.44, 0.07) | move({tx + 0.37}, {ty}, 0.673) | mat("ki_mat_wood_dark") | group("ki_table")')
    for i, (lx, ly) in enumerate([(-0.38, -0.23), (0.38, -0.23), (-0.38, 0.23), (0.38, 0.23)]):
        emit(f'ki_table_leg_{i+1} = box(0.044, 0.044, 0.708) | move({tx + lx:.3f}, {ty + ly:.3f}, 0.354) | mat("ki_mat_wood_dark") | group("ki_table")')

    def chair_expr() -> str:
        # Seat 0.40x0.38 at z=0.44, backrest to z=0.88 on +Y side
        ps = [
            'box(0.40, 0.38, 0.028) | move(0.0, 0.0, 0.44)',
            'box(0.036, 0.036, 0.43) | move(-0.17, -0.16, 0.215)',
            'box(0.036, 0.036, 0.43) | move( 0.17, -0.16, 0.215)',
            'box(0.036, 0.036, 0.88) | move(-0.17,  0.16, 0.44)',
            'box(0.036, 0.036, 0.88) | move( 0.17,  0.16, 0.44)',
            'box(0.35, 0.024, 0.07) | move(0.0, 0.165, 0.82)',
            'box(0.35, 0.020, 0.05) | move(0.0, 0.165, 0.66)',
            'box(0.022, 0.020, 0.26) | move(-0.08, 0.165, 0.56)',
            'box(0.022, 0.020, 0.26) | move( 0.08, 0.165, 0.56)',
        ]
        return f'add([{" , ".join(ps)}])'

    # Upright chair at north side of table facing -Y
    emit(f'ki_chair_1 = {chair_expr()} | rot(0,0,12) | move(-1.02, -0.96, 0.0) | mat("ki_mat_wood_dark") | group("ki_table")')
    # Knocked-over chair lying on its side near (-0.18, -1.62)
    emit(f'ki_chair_2 = {chair_expr()} | rot(0, 90, 28) | align_z0(0.0) | move(-0.16, -1.58, 0.0) | mat("ki_mat_wood_dark") | group("ki_table")')
    emit("")

    # 12. Life / Lived-in Props (no readable text, no brands)
    emit("# --- Lived-in Details ---")
    # Mugs on counter right of sink
    emit('ki_mug_1 = revolve([(0.0,0.0),(0.036,0.0),(0.039,0.088),(0.032,0.088),(0.030,0.010),(0.0,0.010)], segs=20) | move(0.58, 1.84, 0.90) | smooth(angle=55) | mat("ki_mat_mug_a") | group("ki_life")')
    emit('ki_mug_1_h = arc_tube(center=(0.618, 1.84, 0.946), rx=0.020, rz=0.024, start=-90, end=90, r=0.0055) | mat("ki_mat_mug_a") | group("ki_life")')
    emit('ki_mug_2 = revolve([(0.0,0.0),(0.035,0.0),(0.038,0.092),(0.031,0.092),(0.029,0.010),(0.0,0.010)], segs=20) | move(0.71, 1.92, 0.90) | smooth(angle=55) | mat("ki_mat_mug_b") | group("ki_life")')
    emit('ki_mug_2_h = arc_tube(center=(0.747, 1.92, 0.948), rx=0.020, rz=0.024, start=-90, end=90, r=0.0055) | mat("ki_mat_mug_b") | group("ki_life")')

    # Folded tea towel left of sink
    emit('ki_towel = box(0.24, 0.34, 0.016) | rot(0,0,8) | move(-0.62, 1.84, 0.908) | bevel("top_rim", 0.005, segs=2) | mat("ki_mat_towel") | group("ki_life")')

    # Fruit bowl on table with apples, orange, lemon
    emit('ki_fruit_bowl = revolve([(0.0,0.0),(0.068,0.0),(0.105,0.028),(0.128,0.072),(0.118,0.072),(0.095,0.032),(0.060,0.012),(0.0,0.012)], segs=24) | move(-1.02, -1.52, 0.74) | smooth(angle=60) | mat("ki_mat_bowl") | group("ki_life")')
    emit('ki_fruit_1 = sphere(0.036, segs=14, rings=10) | move(-1.055, -1.505, 0.785) | smooth(angle=180) | mat("ki_mat_apple") | group("ki_life")')
    emit('ki_fruit_2 = sphere(0.035, segs=14, rings=10) | move(-0.985, -1.515, 0.784) | smooth(angle=180) | mat("ki_mat_apple") | group("ki_life")')
    emit('ki_fruit_3 = sphere(0.037, segs=14, rings=10) | move(-1.025, -1.565, 0.786) | smooth(angle=180) | mat("ki_mat_orange") | group("ki_life")')
    emit('ki_fruit_4 = sphere(0.030, segs=14, rings=10) | scale(1.25, 0.95, 0.92) | rot(0,0,28) | move(-1.020, -1.520, 0.822) | smooth(angle=180) | mat("ki_mat_lemon") | group("ki_life")')

    # Spice jars on counter far right
    spices = [
        (1.62, 2.04, 0.11, "ki_mat_spice_a"),
        (1.71, 2.06, 0.125, "ki_mat_spice_b"),
        (1.80, 2.03, 0.10, "ki_mat_spice_c"),
        (1.89, 2.07, 0.118, "ki_mat_spice_a"),
        (1.98, 2.04, 0.105, "ki_mat_spice_b"),
    ]
    for i, (sx, sy, sh, smat) in enumerate(spices):
        emit(f'ki_spice_in_{i+1} = cyl(0.025, {sh*0.72:.3f}, segs=14) | move({sx}, {sy}, {0.90 + sh*0.36:.3f}) | mat("{smat}") | group("ki_life")')
        emit(f'ki_spice_gl_{i+1} = cyl(0.030, {sh:.3f}, segs=16) | move({sx}, {sy}, {0.90 + sh*0.5:.3f}) | mat("ki_mat_glass_jar") | group("ki_life")')
        emit(f'ki_spice_lid_{i+1} = cyl(0.031, 0.018, segs=16) | move({sx}, {sy}, {0.90 + sh + 0.009:.3f}) | mat("ki_mat_wood_dark") | group("ki_life")')

    # Potted plant on left window sill (clear of sightline through center)
    emit('ki_plant_pot = cone(0.052, 0.072, 0.135, segs=18) | move(-0.62, 2.18, 1.136) | smooth(angle=55) | mat("ki_mat_pot") | group("ki_life")')
    emit('ki_plant_soil = cyl(0.068, 0.012, segs=16) | move(-0.62, 2.18, 1.196) | mat("ki_mat_soil") | group("ki_life")')
    for i in range(9):
        ang = i * 40.0 + 12.0
        tilt = 28.0 + (i % 3) * 14.0
        lh = 0.085 + (i % 2) * 0.025
        emit(
            f'ki_plant_leaf_{i+1} = box(0.036, 0.006, {lh:.3f}) | rot({tilt:.1f}, 0, {ang:.1f}) '
            f'| move(-0.62, 2.18, 1.245) | mat("ki_mat_leaf") | group("ki_life")'
        )

    # Magnet-free Cork Notice Board on left wall (x=-2.185, y=-0.45, z=1.48) with blank cream notes
    emit('ki_notice_frame = box(0.026, 0.62, 0.44) | move(-2.187, -0.45, 1.48) | mat("ki_mat_wood_dark") | group("ki_life")')
    emit('ki_notice_cork = box(0.010, 0.56, 0.38) | move(-2.172, -0.45, 1.48) | uv_project(mode="box", scale=2.0) | mat("ki_mat_cork") | group("ki_life")')
    emit('ki_note_1 = box(0.004, 0.13, 0.16) | rot(-5,0,0) | move(-2.165, -0.58, 1.52) | mat("ki_mat_paper") | group("ki_life")')
    emit('ki_note_2 = box(0.004, 0.15, 0.12) | rot(4,0,0) | move(-2.164, -0.34, 1.44) | mat("ki_mat_paper") | group("ki_life")')
    emit('ki_note_pin_1 = sphere(0.008, segs=8, rings=6) | move(-2.160, -0.58, 1.58) | mat("ki_mat_brass") | group("ki_life")')
    emit('ki_note_pin_2 = sphere(0.008, segs=8, rings=6) | move(-2.160, -0.34, 1.485) | mat("ki_mat_brass") | group("ki_life")')

    # Child's crayon ant drawing in a wooden frame on back wall (x=1.10, y=2.19, z=1.82) — NO text!
    emit('ki_art_frame = box(0.38, 0.024, 0.44) | move(1.10, 2.188, 1.82) | mat("ki_mat_wood_dark") | group("ki_life")')
    emit('ki_art_canvas = box(0.32, 0.008, 0.38) | uv_project(mode="planar", axis=y, scale=2.63, offset=(0.5, 0.5)) | move(1.10, 2.174, 1.82) | mat("ki_mat_ant_art") | group("ki_life")')

    return "\n".join(lines) + "\n", ceil_parts


# ---------------------------------------------------------------------------
# Hill Road Exterior Builder -> hillroad.sculta
# ---------------------------------------------------------------------------

def _terrain_grid_mesh(
    name: str,
    xs: List[float],
    ys: List[float],
    z_base: float = -22.0,
) -> str:
    """Builds a closed watertight heightfield slab using Sculta sheet() (double-sided mat, upward normals)."""
    rows = []
    for y in ys:
        row = []
        for x in xs:
            z = terrain_z(x, y)
            row.append(f"({x:.2f},{y:.2f},{z:.2f})")
        rows.append("[" + ",".join(row) + "]")
    rows.reverse()
    return f'{name} = sheet([{",".join(rows)}], t=0.35, closed=false) | smooth(angle=55) | mat("hr_mat_ground")'


def _road_strip_expr(pts: Sequence[Tuple[float, float, float]], width: float, z_off: float, thick: float) -> str:
    half = 0.5 * width
    rows = []
    n = len(pts)
    for i, (x, y, rz) in enumerate(pts):
        p_prev = pts[max(0, i - 1)]
        p_next = pts[min(n - 1, i + 1)]
        tx = p_next[0] - p_prev[0]
        ty = p_next[1] - p_prev[1]
        tl = math.hypot(tx, ty) + 1e-6
        nx = -ty / tl
        ny = tx / tl
        xl, yl = x + nx * half, y + ny * half
        xr, yr = x - nx * half, y - ny * half
        # Use flat road centerline height rz so the road and shoulder never poke through each other
        z_surf = rz + z_off
        rows.append(f"[({xl:.2f},{yl:.2f},{z_surf:.2f}),({x:.2f},{y:.2f},{z_surf:.2f}),({xr:.2f},{yr:.2f},{z_surf:.2f})]")
    rows.reverse()
    return f'sheet([{",".join(rows)}], t={thick:.3f}, closed=false)'


def _road_line_expr(pts: Sequence[Tuple[float, float, float]], side: float, width: float, z_off: float) -> str:
    rows = []
    n = len(pts)
    for i, (x, y, rz) in enumerate(pts):
        p_prev = pts[max(0, i - 1)]
        p_next = pts[min(n - 1, i + 1)]
        tx = p_next[0] - p_prev[0]
        ty = p_next[1] - p_prev[1]
        tl = math.hypot(tx, ty) + 1e-6
        nx = -ty / tl
        ny = tx / tl
        c0 = side - 0.5 * width
        c1 = side + 0.5 * width
        x0, y0 = x + nx * c0, y + ny * c0
        x1, y1 = x + nx * c1, y + ny * c1
        z_surf = rz + z_off
        rows.append(f"[({x0:.2f},{y0:.2f},{z_surf:.2f}),({x1:.2f},{y1:.2f},{z_surf:.2f})]")
    rows.reverse()
    return f'sheet([{",".join(rows)}], t=0.025, closed=false)'


def build_hillroad_sculta() -> str:
    rng = random.Random(20261227)
    lines: List[str] = []

    def emit(s: str = "") -> None:
        lines.append(s)

    emit("# HILL ROAD EXTERIOR - Episode 2 Scene 1 (generated by build_kitchen.py)")
    emit("# NO sky geometry (transparent sky from storm engine). Names hr_* (hr_far_* for y > 40).")
    emit('units("m")')
    emit("")
    emit("# --- Exterior Materials (dry olive-green & straw grass, dark asphalt, pale gravel) ---")
    emit('mat_def("hr_mat_ground", color=(0.16,0.17,0.07), metallic=0.0, roughness=0.94, double_sided=true, noise_scale=0.14, noise_seed=41, noise_octaves=4, noise_color=0.18)')
    emit('mat_def("hr_mat_ground_far", color=(0.14,0.15,0.065), metallic=0.0, roughness=0.95, double_sided=true, noise_scale=0.09, noise_seed=42, noise_octaves=3, noise_color=0.16)')
    emit('mat_def("hr_mat_shoulder", color=(0.36,0.34,0.28), metallic=0.0, roughness=0.92, double_sided=true, noise_scale=0.65, noise_seed=45, noise_octaves=3, noise_color=0.10)')
    emit('mat_def("hr_mat_asphalt", color=(0.055,0.058,0.068), metallic=0.0, roughness=0.78, double_sided=true, noise_scale=0.85, noise_seed=51, noise_octaves=3, noise_color=0.06)')
    emit('mat_def("hr_mat_line", color=(0.86,0.85,0.78), metallic=0.0, roughness=0.62, double_sided=true)')
    emit('mat_def("hr_mat_rail", color=(0.56,0.58,0.60), metallic=0.62, roughness=0.44)')
    emit('mat_def("hr_mat_bark", color=(0.18,0.14,0.10), metallic=0.0, roughness=0.90)')
    emit('mat_def("hr_mat_foliage_a", color=(0.10,0.18,0.07), metallic=0.0, roughness=0.86, noise_scale=0.55, noise_seed=61, noise_color=0.16)')
    emit('mat_def("hr_mat_foliage_b", color=(0.14,0.21,0.08), metallic=0.0, roughness=0.88, noise_scale=0.55, noise_seed=62, noise_color=0.16)')
    emit('mat_def("hr_mat_grass", color=(0.24,0.23,0.10), metallic=0.0, roughness=0.90)')
    emit('mat_def("hr_mat_house_wall", color=(0.56,0.55,0.50), metallic=0.0, roughness=0.86)')
    emit('mat_def("hr_mat_house_roof", color=(0.18,0.17,0.19), metallic=0.0, roughness=0.82)')
    emit('mat_def("hr_mat_house_win", color=(1.0,0.82,0.44), metallic=0.0, roughness=0.22, emissive=(1.0,0.76,0.34), emissive_strength=2.8)')
    emit('mat_def("hr_mat_pole", color=(0.20,0.17,0.13), metallic=0.0, roughness=0.88)')
    emit('mat_def("hr_mat_wire", color=(0.08,0.08,0.09), metallic=0.35, roughness=0.55)')
    emit("")

    # 1. Terrain split at y=40 (exact shared seam vertices!)
    emit("# --- Terrain (split at y=40 into hr_terrain_near and hr_far_terrain) ---")
    xs_near = [float(-44 + i * 3.0) for i in range(30)]  # -44..43
    ys_near = [2.32, 4.0, 6.5, 9.5, 13.0, 16.5, 20.0, 24.0, 28.0, 32.0, 36.0, 40.0]
    emit(_terrain_grid_mesh("hr_terrain_near", xs_near, ys_near) + ' | group("hr_near")')

    xs_far = [float(-110 + i * 6.0) for i in range(38)]  # -110..112
    ys_far = [40.0, 45.0, 50.0, 56.0, 62.0, 68.0, 74.0, 80.0, 88.0, 96.0, 108.0, 122.0, 136.0, 152.0, 168.0, 184.0, 200.0]
    emit(_terrain_grid_mesh("hr_far_terrain", xs_far, ys_far).replace("hr_mat_ground", "hr_mat_ground_far") + ' | group("hr_far")')
    emit("")

    # 2. Road (7.5 m wide asphalt, pale gravel shoulder 1.1 m each side, edge lines, dashed centre line, guard rail)
    emit("# --- Two-Lane Road (7.5 m wide, S-curve, pale gravel shoulders, dashed centre line) ---")
    near_pts = [p for p in ROAD_SAMPLES if p[1] <= 41.0]
    far_pts = [p for p in ROAD_SAMPLES if p[1] >= 39.0]
    emit(f'hr_shoulder_near = {_road_strip_expr(near_pts, 9.8, 0.14, 0.22)} | smooth(angle=45) | mat("hr_mat_shoulder") | group("hr_near")')
    emit(f'hr_far_shoulder = {_road_strip_expr(far_pts, 9.8, 0.14, 0.22)} | smooth(angle=45) | mat("hr_mat_shoulder") | group("hr_far")')
    emit(f'hr_road_near = {_road_strip_expr(near_pts, 7.5, 0.28, 0.16)} | smooth(angle=45) | mat("hr_mat_asphalt") | group("hr_near")')
    emit(f'hr_far_road = {_road_strip_expr(far_pts, 7.5, 0.28, 0.16)} | smooth(angle=45) | mat("hr_mat_asphalt") | group("hr_far")')
    emit(f'hr_road_line_nl = {_road_line_expr(near_pts, -3.45, 0.18, 0.39)} | mat("hr_mat_line") | group("hr_near")')
    emit(f'hr_road_line_nr = {_road_line_expr(near_pts,  3.45, 0.18, 0.39)} | mat("hr_mat_line") | group("hr_near")')
    emit(f'hr_far_road_line_l = {_road_line_expr(far_pts, -3.45, 0.18, 0.39)} | mat("hr_mat_line") | group("hr_far")')
    emit(f'hr_far_road_line_r = {_road_line_expr(far_pts,  3.45, 0.18, 0.39)} | mat("hr_mat_line") | group("hr_far")')

    # Dashed centre line segments
    dash_near = []
    dash_far = []
    for i in range(0, len(ROAD_SAMPLES) - 2, 3):
        seg = [ROAD_SAMPLES[i], ROAD_SAMPLES[i + 1]]
        expr = _road_line_expr(seg, 0.0, 0.18, 0.40)
        if ROAD_SAMPLES[i][1] <= 40.0:
            dash_near.append(expr)
        else:
            dash_far.append(expr)
    if dash_near:
        emit(f'hr_road_dash_near = add([{" , ".join(dash_near)}]) | mat("hr_mat_line") | group("hr_near")')
    if dash_far:
        emit(f'hr_far_road_dash = add([{" , ".join(dash_far)}]) | mat("hr_mat_line") | group("hr_far")')

    # Low guard rail along the downhill outer side (+4.25 m offset)
    def emit_guardrail(prefix: str, pts: Sequence[Tuple[float, float, float]], grp: str) -> None:
        rail_pts = []
        posts = []
        n = len(pts)
        for i, (x, y, _) in enumerate(pts):
            if i % 2 != 0 and i != n - 1:
                continue
            p_prev = pts[max(0, i - 1)]
            p_next = pts[min(n - 1, i + 1)]
            tx = p_next[0] - p_prev[0]
            ty = p_next[1] - p_prev[1]
            tl = math.hypot(tx, ty) + 1e-6
            nx, ny = -ty / tl, tx / tl
            gx, gy = x + nx * 4.25, y + ny * 4.25
            gz = terrain_z(gx, gy)
            rail_pts.append((gx, gy, gz + 0.62))
            posts.append(f'box(0.14, 0.14, 0.78) | move({gx:.2f}, {gy:.2f}, {gz + 0.34:.2f})')
        if len(rail_pts) >= 2:
            emit(f'{prefix}_rail = tube({fmt_pts3(rail_pts)}, r=0.075) | mat("hr_mat_rail") | group("{grp}")')
            emit(f'{prefix}_posts = add([{" , ".join(posts)}]) | mat("hr_mat_rail") | group("{grp}")')

    emit_guardrail("hr_guardrail_near", near_pts, "hr_near")
    emit_guardrail("hr_far_guardrail", far_pts, "hr_far")
    emit("")

    # 3. Natural rounded-crown trees (48 trees, 5-9 m tall, framing the S-curve in portrait view)
    emit("# --- Trees (48 rounded-crown trees, 5-9 m tall, split at y=40) ---")
    tree_spots: List[Tuple[float, float, float]] = [
        # Hand-framed trees outside the S-curve corridor so hill_view reads lush & road stays wide open
        (-7.5, 16.5, 1.15), (12.8, 19.0, 1.25), (-13.5, 25.0, 1.30), (6.5, 27.5, 1.05),
        (-14.5, 34.5, 1.35), (11.2, 35.5, 1.20), (-15.5, 45.5, 1.35), (13.8, 49.0, 1.30),
        (-17.0, 58.0, 1.40), (8.2, 59.0, 1.15), (14.8, 66.0, 1.35), (-16.0, 72.0, 1.40),
        (16.0, 81.0, 1.35), (-18.0, 86.0, 1.40), (10.5, 92.0, 1.25), (-13.5, 98.0, 1.35),
    ]
    attempts = 0
    while len(tree_spots) < 48 and attempts < 1400:
        attempts += 1
        if len(tree_spots) < 28:
            x = rng.uniform(-24.0, 22.0)
            y = rng.uniform(12.0, 40.0)
        else:
            x = rng.uniform(-44.0, 44.0)
            y = rng.uniform(41.0, 122.0)
        if abs(x) < 5.0 and y < 13.0:
            continue
        d_road, _ = nearest_road_info(x, y)
        if d_road < 5.8:
            continue
        if any(math.hypot(x - tx, y - ty) < 5.0 for tx, ty, _ in tree_spots):
            continue
        s = rng.uniform(0.95, 1.55)
        tree_spots.append((x, y, s))

    near_t = 1
    far_t = 1
    for i, (tx, ty, ts) in enumerate(tree_spots):
        tz = terrain_z(tx, ty)
        fmat = "hr_mat_foliage_a" if (i % 2 == 0) else "hr_mat_foliage_b"
        if ty <= 40.0:
            tname = f"hr_tree_{near_t:02d}"
            near_t += 1
            grp = "hr_near"
        else:
            tname = f"hr_far_tree_{far_t:02d}"
            far_t += 1
            grp = "hr_far"
        h_tr = 2.6 * ts
        # Trunk + full rounded 4-lobe crown (total height ~5.2-8.8 m)
        c1 = f'icosphere({1.75*ts:.2f}, subdiv=2) | scale(1.12, 1.0, 0.92) | move({tx:.2f}, {ty:.2f}, {tz + h_tr + 1.1*ts:.2f})'
        c2 = f'icosphere({1.35*ts:.2f}, subdiv=2) | scale(1.05, 1.1, 0.90) | move({tx + 0.65*ts:.2f}, {ty - 0.35*ts:.2f}, {tz + h_tr + 1.55*ts:.2f})'
        c3 = f'icosphere({1.25*ts:.2f}, subdiv=2) | scale(1.0, 1.0, 0.92) | move({tx - 0.55*ts:.2f}, {ty + 0.30*ts:.2f}, {tz + h_tr + 1.95*ts:.2f})'
        c4 = f'icosphere({1.10*ts:.2f}, subdiv=2) | scale(1.05, 0.95, 0.85) | move({tx + 0.10*ts:.2f}, {ty + 0.50*ts:.2f}, {tz + h_tr + 2.35*ts:.2f})'
        emit(f'{tname}_trunk = cone({0.28*ts:.2f}, {0.13*ts:.2f}, {h_tr + 1.2*ts:.2f}, segs=7) | move({tx:.2f}, {ty:.2f}, {tz + 0.5*(h_tr + 1.2*ts) - 0.25:.2f}) | mat("hr_mat_bark") | group("{grp}")')
        emit(f'{tname}_canopy = add([{c1}, {c2}, {c3}, {c4}]) | smooth(angle=50) | mat("{fmat}") | group("{grp}")')
    emit("")

    # 4. Houses (7 pitched-roof homes 6-9 m wide with warm glowing windows)
    emit("# --- Houses (7 pitched-roof homes 6-9 m wide with warm windows) ---")
    houses = [
        (-13.5, 41.0, 16.0, 1.05),
        (11.8, 36.0, -22.0, 1.00),
        (3.8, 54.0, -14.0, 1.12),
        (-15.5, 67.0, 12.0, 1.18),
        (11.5, 72.0, -18.0, 1.15),
        (-10.5, 86.0, 20.0, 1.25),
        (5.5, 96.0, -10.0, 1.22),
    ]
    for i, (hx, hy, hrot, hs) in enumerate(houses):
        hz = terrain_z(hx, hy)
        w, d, h = 6.2 * hs, 5.0 * hs, 3.6 * hs
        grp = "hr_near" if hy <= 40.0 else "hr_far"
        pref = "hr_house" if hy <= 40.0 else "hr_far_house"
        emit(f'{pref}_{i+1}_body = box({w:.2f}, {d:.2f}, {h:.2f}) | rot(0,0,{hrot:.1f}) | move({hx:.2f}, {hy:.2f}, {hz + 0.5*h - 0.45:.2f}) | mat("hr_mat_house_wall") | group("{grp}")')
        roof_prof = [(-0.56 * d, 0.0), (0.56 * d, 0.0), (0.0, 2.25 * hs)]
        emit(f'{pref}_{i+1}_roof = extrude2d({fmt_pts2(roof_prof)}, {-0.54*w:.2f}, {0.54*w:.2f}) | rot(90,0,{90+hrot:.1f}) | move({hx:.2f}, {hy:.2f}, {hz + h - 0.48:.2f}) | mat("hr_mat_house_roof") | group("{grp}")')
        wx1 = hx - 1.55 * hs * math.cos(math.radians(hrot)) + 0.51 * d * math.sin(math.radians(hrot))
        wy1 = hy - 1.55 * hs * math.sin(math.radians(hrot)) - 0.51 * d * math.cos(math.radians(hrot))
        wx2 = hx + 1.55 * hs * math.cos(math.radians(hrot)) + 0.51 * d * math.sin(math.radians(hrot))
        wy2 = hy + 1.55 * hs * math.sin(math.radians(hrot)) - 0.51 * d * math.cos(math.radians(hrot))
        emit(f'{pref}_{i+1}_win_a = box({1.15*hs:.2f}, 0.16, {1.15*hs:.2f}) | rot(0,0,{hrot:.1f}) | move({wx1:.2f}, {wy1:.2f}, {hz + 1.85*hs:.2f}) | mat("hr_mat_house_win") | group("{grp}")')
        emit(f'{pref}_{i+1}_win_b = box({1.15*hs:.2f}, 0.16, {1.15*hs:.2f}) | rot(0,0,{hrot:.1f}) | move({wx2:.2f}, {wy2:.2f}, {hz + 1.85*hs:.2f}) | mat("hr_mat_house_win") | group("{grp}")')
    emit("")

    # 5. Power poles with sagging wires (placed cleanly OFF the road corridor!)
    emit("# --- Power Poles & Sagging Wires (off road edge) ---")
    poles = [
        (11.0, 18.0),
        (9.5, 33.0),
        (11.8, 47.0),
        (-12.5, 62.0),
        (13.2, 78.0),
    ]
    pole_tops_l = []
    pole_tops_r = []
    for i, (px, py) in enumerate(poles):
        pz = terrain_z(px, py)
        pref = "hr_pole" if py <= 40.0 else "hr_far_pole"
        grp = "hr_near" if py <= 40.0 else "hr_far"
        emit(f'{pref}_{i+1} = cyl(0.11, 7.6, segs=8) | move({px:.2f}, {py:.2f}, {pz + 3.6:.2f}) | mat("hr_mat_pole") | group("{grp}")')
        emit(f'{pref}_{i+1}_arm = box(2.1, 0.12, 0.14) | move({px:.2f}, {py:.2f}, {pz + 6.95:.2f}) | mat("hr_mat_pole") | group("{grp}")')
        pole_tops_l.append((px - 0.90, py, pz + 7.05))
        pole_tops_r.append((px + 0.90, py, pz + 7.05))
    for i in range(len(poles) - 1):
        a_l, b_l = pole_tops_l[i], pole_tops_l[i + 1]
        a_r, b_r = pole_tops_r[i], pole_tops_r[i + 1]
        grp = "hr_near" if poles[i + 1][1] <= 40.0 else "hr_far"
        pref = "hr_wire" if grp == "hr_near" else "hr_far_wire"
        mid_l = (0.5 * (a_l[0] + b_l[0]), 0.5 * (a_l[1] + b_l[1]), 0.5 * (a_l[2] + b_l[2]) - 1.15)
        mid_r = (0.5 * (a_r[0] + b_r[0]), 0.5 * (a_r[1] + b_r[1]), 0.5 * (a_r[2] + b_r[2]) - 1.15)
        emit(f'{pref}_{i+1}_l = tube(bezier([{a_l[0]:.2f},{a_l[1]:.2f},{a_l[2]:.2f}],[{mid_l[0]:.2f},{mid_l[1]:.2f},{mid_l[2]:.2f}],[{b_l[0]:.2f},{b_l[1]:.2f},{b_l[2]:.2f}]'.replace('[', '(').replace(']', ')') + ', segs=12), r=0.025)')
    # Replace the last buggy bracket emission cleanly below
    lines = [ln for ln in lines if not ln.startswith(("hr_wire_", "hr_far_wire_"))]
    for i in range(len(poles) - 1):
        a_l, b_l = pole_tops_l[i], pole_tops_l[i + 1]
        a_r, b_r = pole_tops_r[i], pole_tops_r[i + 1]
        grp = "hr_near" if poles[i + 1][1] <= 40.0 else "hr_far"
        pref = "hr_wire" if grp == "hr_near" else "hr_far_wire"
        mid_l = (0.5 * (a_l[0] + b_l[0]), 0.5 * (a_l[1] + b_l[1]), 0.5 * (a_l[2] + b_l[2]) - 1.15)
        mid_r = (0.5 * (a_r[0] + b_r[0]), 0.5 * (a_r[1] + b_r[1]), 0.5 * (a_r[2] + b_r[2]) - 1.15)
        emit(f'{pref}_{i+1}_l = tube(bezier({fmt_pts3([a_l, mid_l, b_l])}, segs=10), r=0.028) | mat("hr_mat_wire") | group("{grp}")')
        emit(f'{pref}_{i+1}_r = tube(bezier({fmt_pts3([a_r, mid_r, b_r])}, segs=10), r=0.028) | mat("hr_mat_wire") | group("{grp}")')
    emit("")

    # 6. Dry Grass Clumps (near + far)
    emit("# --- Dry Grass Clumps ---")
    near_g = []
    far_g = []
    for i in range(85):
        gx = rng.uniform(-26.0, 26.0)
        gy = rng.uniform(3.5, 68.0)
        d_road, _ = nearest_road_info(gx, gy)
        if d_road < 3.6:
            continue
        gz = terrain_z(gx, gy)
        gs = rng.uniform(0.65, 1.35)
        blade = f'cone({0.22*gs:.2f}, 0.02, {0.42*gs:.2f}, segs=5) | move({gx:.2f}, {gy:.2f}, {gz + 0.14*gs:.2f})'
        if gy <= 40.0:
            near_g.append(blade)
        else:
            far_g.append(blade)
    if near_g:
        emit(f'hr_grass_near = add([{" , ".join(near_g)}]) | flat() | mat("hr_mat_grass") | group("hr_near")')
    if far_g:
        emit(f'hr_far_grass = add([{" , ".join(far_g)}]) | flat() | mat("hr_mat_grass") | group("hr_far")')

    return "\n".join(lines) + "\n"


# ---------------------------------------------------------------------------
# Lighting & Post -> kitchen_light.sculta
# ---------------------------------------------------------------------------

def build_light_sculta() -> str:
    return """# LANG KITCHEN & HILL ROAD - Lighting & Post (kitchen_light.sculta)
# Crimson sky light through the window as main motivation, strong soft cool-white
# camera-side fill so a person at (0,0.6) is clearly readable, small warm under-cupboard
# practicals, and warm dusk exterior sun/fill.

# Main motivation: crimson sky light through back window (y=2.2) into kitchen
spot(name="ki_key_crimson", at=(0.0, 5.2, 2.75), target=(0.0, 0.35, 0.90), angle=58, inner=26, color=(1.0, 0.28, 0.18), intensity=165)

# Strong soft cool-white front fill from camera side so person at (0,0.6) & room are clearly readable
spot(name="ki_fill_front", at=(-0.9, -2.15, 2.15), target=(0.0, 0.85, 1.15), angle=82, inner=44, color=(0.86, 0.91, 1.0), intensity=30)
spot(name="ki_fill_bounce", at=(1.1, -1.9, 1.55), target=(-0.2, 0.95, 1.25), angle=84, inner=46, color=(0.82, 0.86, 0.96), intensity=19)

# Small warm practicals under wall cupboards
light(name="ki_prac_under_l", at=(-1.12, 1.98, 1.48), color=(1.0, 0.72, 0.38), intensity=5.5)
light(name="ki_prac_under_r", at=(1.81, 1.98, 1.48), color=(1.0, 0.72, 0.38), intensity=6.5)

# Gentle interior fill toward under-sink opening & right door so no black corners
light(name="ki_fill_sink", at=(0.25, 1.15, 0.52), color=(0.86, 0.90, 0.98), intensity=3.2)

# Exterior dusk sun (half as red) + cool soft fill so hillside shapes separate cleanly.
# Direction from +X/+Y/+Z toward -X/-Y/-Z prevents coarse sun shadows from cutting across ki_wall_right.
sun(name="hr_sun_crimson", dir=(-0.45, -0.55, -0.70), color=(0.95, 0.72, 0.60), intensity=3.2)
spot(name="hr_dusk_fill", at=(10.0, 26.0, 50.0), target=(0.0, 68.0, -8.0), angle=58, inner=36, color=(0.92, 0.68, 0.58), intensity=7500)
spot(name="hr_cool_fill", at=(-30.0, 30.0, 36.0), target=(0.0, 82.0, -10.0), angle=70, inner=44, color=(0.68, 0.80, 0.96), intensity=9000)

# Post: aces, bloom 0, grain 0, vignette 0.10
post(exposure=0.90, tonemap="aces", bloom=0, vignette=0.10, grain=0, ao=0.38, ao_radius=0.32)
"""


# ---------------------------------------------------------------------------
# Preview Scenes
# ---------------------------------------------------------------------------

def build_previews(ceil_parts: List[str]) -> None:
    del_ceil = "\n".join(f'del("{p}")' for p in ceil_parts)

    files = {
        "preview_window_wide.sculta": """# Preview 1: window_wide (with plain grey 1.68 m capsule at (0, 0.6) ONLY here)
include "kitchen.sculta"
include "hillroad.sculta"
include "kitchen_light.sculta"

mat_def("ki_mat_standin", color=(0.56, 0.56, 0.58), metallic=0.0, roughness=0.68)
_ki_cap_body = cyl(0.19, 1.30, segs=20) | move(0.0, 0.60, 0.84) | smooth(angle=65) | mat("ki_mat_standin")
_ki_cap_bot  = sphere(0.19, segs=20, rings=10) | move(0.0, 0.60, 0.19) | smooth(angle=180) | mat("ki_mat_standin")
_ki_cap_top  = sphere(0.19, segs=20, rings=10) | move(0.0, 0.60, 1.49) | smooth(angle=180) | mat("ki_mat_standin")
ki_standin_capsule = add([_ki_cap_body, _ki_cap_bot, _ki_cap_top]) | mat("ki_mat_standin")

camera(eye=(0.0, -2.20, 1.55), target=(0.0, 2.20, 1.50), fov=52, near=0.05, far=260)
""",
        "preview_hill_view.sculta": """# Preview 2: hill_view (outside window looking down full S-curve hill road, fov 38)
include "kitchen.sculta"
include "hillroad.sculta"
include "kitchen_light.sculta"

camera(eye=(0.40, 3.00, 2.20), target=(-4.0, 60.0, -10.0), fov=38, near=0.05, far=260)
""",
        "preview_sink_open.sculta": """# Preview 3: sink_open (cupboard doors open 100 degrees outward)
include "kitchen.sculta"
include "hillroad.sculta"
include "kitchen_light.sculta"

key(node="ki_sinkdoor_l", t=0, rot=(0, 0, -100))
key(node="ki_sinkdoor_r", t=0, rot=(0, 0, 100))
camera(eye=(0.50, 0.40, 0.60), target=(0.0, 1.95, 0.42), fov=50, near=0.05, far=260)
""",
        "preview_door_side.sculta": """# Preview 4: door_side (from left side looking toward right wall door)
include "kitchen.sculta"
include "hillroad.sculta"
include "kitchen_light.sculta"

camera(eye=(-1.60, 0.80, 1.50), target=(2.20, -1.00, 1.05), fov=52, near=0.05, far=260)
""",
        "preview_above.sculta": f"""# Preview 5: above (3/4 view with ceiling hidden)
include "kitchen.sculta"
include "hillroad.sculta"
include "kitchen_light.sculta"

{del_ceil}

camera(eye=(2.05, -3.95, 4.75), target=(0.0, 0.25, 0.75), fov=56, near=0.05, far=260)
""",
    }
    for fname, content in files.items():
        (OUT_DIR / fname).write_text(content, encoding="utf-8")


def main() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    PREVIEWS_DIR.mkdir(parents=True, exist_ok=True)
    generate_textures()
    kitchen_src, ceil_parts = build_kitchen_sculta()
    (OUT_DIR / "kitchen.sculta").write_text(kitchen_src, encoding="utf-8")
    (OUT_DIR / "hillroad.sculta").write_text(build_hillroad_sculta(), encoding="utf-8")
    (OUT_DIR / "kitchen_light.sculta").write_text(build_light_sculta(), encoding="utf-8")
    build_previews(ceil_parts)
    vx, vy, vz, vheading = road_point_and_heading(-6.0, 62.0)
    print(f"Generated textures, kitchen.sculta ({len(ceil_parts)} ceiling parts), hillroad.sculta, kitchen_light.sculta, and 5 preview_*.sculta in {OUT_DIR}")
    print(f"VAN_POINT nearest (-6,62): x={vx:.3f} y={vy:.3f} z={vz:.3f} heading_deg={vheading:.2f}")


if __name__ == "__main__":
    main()
