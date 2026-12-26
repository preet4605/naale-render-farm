#!/usr/bin/env python3
"""Deterministic generator for Ep02 Kang's Crater & Cathedral Hall (Sculta 0.4.8-dev).

Writes ONLY inside the directory containing this script:
  - cr_shaft_em.png        (radial soft-blue shaft emission texture: dark centre -> glowing edge)
  - crater.sculta          (names cr_*: polar displaced rock surface, 5 broken terraces, 52 boulders,
                            12 scorch grooves, 30 dim ember cracks, bronze ribs below z=-30 with 5 broken)
  - hall.sculta            (names ha_*: r=28 m, h=34 m cathedral, 12 ribbed columns + pointed arches + vault,
                            recessed gears with teeth/spokes/hubs, dark north alcove w/ stepped pointed arch,
                            balcony blue-grey slabs + broken 9-post balustrade, inlaid clock-dial floor)
  - crater_light.sculta
  - hall_light.sculta
  - hall_dark_light.sculta
  - preview_crater_rim.sculta
  - preview_crater_down.sculta
  - preview_hall_wide.sculta
"""

from __future__ import annotations

import math
import random
from pathlib import Path
from typing import List, Tuple

import numpy as np
from PIL import Image

OUT_DIR = Path(__file__).resolve().parent
PREVIEWS_DIR = OUT_DIR / "previews"


def clamp(x: float, lo: float, hi: float) -> float:
    return lo if x < lo else (hi if x > hi else x)


def smoothstep(e0: float, e1: float, x: float) -> float:
    if e1 == e0:
        return 0.0
    t = clamp((x - e0) / (e1 - e0), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def fmt_pts2(pts: List[Tuple[float, float]]) -> str:
    return "[" + ",".join(f"({x:.3f},{y:.3f})" for x, y in pts) + "]"


def fmt_pts3(pts: List[Tuple[float, float, float]]) -> str:
    return "[" + ",".join(f"({x:.3f},{y:.3f},{z:.3f})" for x, y, z in pts) + "]"


def generate_shaft_texture() -> None:
    """512x512 dark shaft emission texture: dark in the centre, soft blue near the wall edges."""
    S = 512
    yy, xx = np.mgrid[0:S, 0:S].astype(np.float32)
    nx = (xx / (S - 1)) * 2.0 - 1.0
    ny = (yy / (S - 1)) * 2.0 - 1.0
    r = np.sqrt(nx * nx + ny * ny)
    ang = np.arctan2(ny, nx)

    # Smooth edge glow peaking around r=0.80..0.92, fading cleanly to 0 in centre (r<0.42)
    inner_rise = np.clip((r - 0.32) / 0.56, 0.0, 1.0)
    inner_rise = inner_rise * inner_rise * (3.0 - 2.0 * inner_rise)
    outer_fade = 1.0 - np.clip((r - 0.92) / 0.14, 0.0, 1.0)
    # Subtle organic angular modulation so it feels deep & atmospheric
    mod = 0.86 + 0.14 * (0.6 * np.sin(ang * 5.0 + 0.7) + 0.4 * np.cos(ang * 11.0 - 0.4))
    glow = np.clip(inner_rise * outer_fade * mod, 0.0, 1.0)

    # Deep dark indigo-black centre -> soft cold blue near walls
    rgb = np.zeros((S, S, 3), dtype=np.float32)
    rgb[:, :, 0] = 0.008 + 0.10 * (glow ** 1.35)
    rgb[:, :, 1] = 0.014 + 0.36 * (glow ** 1.15)
    rgb[:, :, 2] = 0.028 + 0.78 * glow
    Image.fromarray(np.clip(rgb * 255.0, 0, 255).astype(np.uint8), mode="RGB").save(OUT_DIR / "cr_shaft_em.png")


def crater_noise_r(theta: float, t_depth: float) -> float:
    """Three-octave polar radius noise: ~7 lobes (2.6m), ~24 lobes (0.9m), small (0.25m)."""
    large = 2.6 * (
        0.58 * math.sin(7.0 * theta + 0.4 + 0.9 * t_depth)
        + 0.42 * math.cos(6.0 * theta - 1.1 - 0.6 * t_depth)
    )
    med = 0.9 * (
        0.55 * math.sin(24.0 * theta + 1.3 + 2.4 * t_depth)
        + 0.45 * math.cos(19.0 * theta - 0.7 + 1.7 * t_depth)
    )
    small = 0.25 * (
        0.60 * math.sin(47.0 * theta + 5.2 * t_depth + 0.5)
        + 0.40 * math.cos(61.0 * theta - 4.1 * t_depth)
    )
    return large + med + small


def crater_rim_height(theta: float) -> float:
    """Torn rim crest height varying between -0.6 and +2.2 m."""
    h = (
        0.80
        + 0.78 * math.sin(7.0 * theta + 0.8)
        + 0.34 * math.cos(17.0 * theta - 0.5)
        + 0.22 * math.sin(31.0 * theta + 1.4)
        + 0.14 * math.cos(49.0 * theta - 0.9)
    )
    return clamp(h, -0.6, 2.2)


def south_pad_blend(x: float, y: float) -> float:
    """Returns 1.0 on the flat actor pad (x -3.6..3.6, y -34.0..-30.8), fading smoothly to 0 over 1.5 m."""
    dx = max(0.0, abs(x) - 3.6)
    dy = max(0.0, max(-34.0 - y, y - (-30.8)))
    d = math.hypot(dx, dy)
    return 1.0 - smoothstep(0.0, 1.5, d)


def crater_radius_at(theta: float, t_depth: float) -> float:
    """Radius of the displaced crater rock surface at depth fraction t_depth in [0, 1].
    t=0..0.16: outer ground apron r=34 -> torn rim crest (~30.8, leaning outward).
    t=0.16..1.0: torn inner wall dropping from rim crest down to z=-30 (r ~24.4).
    """
    n = crater_noise_r(theta, t_depth)
    # Taper noise slightly down to zero at exact outer edge t=0 so ground joins smoothly
    outer_env = smoothstep(0.0, 0.10, t_depth)
    # Slightly reduce huge lobes near the bottom shaft edge so it fits around the buried ribs
    inner_env = 1.0 - 0.35 * smoothstep(0.65, 1.0, t_depth)
    if t_depth <= 0.16:
        u = t_depth / 0.16
        # Base moves from 34.0 inward to 30.8 (leaning outward crest)
        base_r = 34.0 + (30.8 - 34.0) * smoothstep(0.0, 1.0, u)
        return base_r + n * outer_env * 0.65
    else:
        u = (t_depth - 0.16) / 0.84
        # Base leans slightly inward under the torn lip then tapers to r=24.6 at z=-30
        lean_under = -1.6 * smoothstep(0.0, 0.16, u)
        taper = 30.8 + lean_under + (24.6 - (30.8 - 1.6)) * (u ** 0.88)
        # Subtle rocky crag steps along depth
        crag = 0.75 * math.sin(u * math.pi * 6.0 + 1.1 * theta) * math.sin(u * math.pi)
        return taper + n * inner_env + crag * 0.55


def crater_z_at(theta: float, t_depth: float) -> float:
    z_rim = crater_rim_height(theta)
    if t_depth <= 0.16:
        u = t_depth / 0.16
        return z_rim * smoothstep(0.0, 1.0, u)
    else:
        u = (t_depth - 0.16) / 0.84
        return z_rim + (-30.0 - z_rim) * u


def crater_point(theta: float, t_depth: float) -> Tuple[float, float, float]:
    r = crater_radius_at(theta, t_depth)
    z = crater_z_at(theta, t_depth)
    x = r * math.cos(theta)
    y = r * math.sin(theta)
    # Keep the south actor pad strictly flat at z=0.000, blended over 1.5 m
    pad_w = south_pad_blend(x, y)
    if pad_w > 0.0:
        z = z * (1.0 - pad_w) + 0.0 * pad_w
    return x, y, z


def build_crater_sculta() -> str:
    rng = random.Random(20260301)
    lines: List[str] = []

    def emit(s: str = "") -> None:
        lines.append(s)

    emit("# KANG'S CRATER - Episode 2 (generated by build_crater.py)")
    emit("# Displaced polar rock surface (160 x 60), r=34 down to z=-30, 5 broken terraces,")
    emit("# 52 angular boulders, 12 scorch grooves, 30 dim ember cracks, bronze ribs below z=-30.")
    emit("# Flat standing pad on south lip for 7 actors (x=-2.4..2.4 step 0.8, y=-32.2, z=0.000). Names cr_*")
    emit('units("m")')
    emit("")
    emit("# --- Materials (cr_*) ---")
    emit('mat_def("cr_mat_basalt", color=(0.14,0.14,0.18), metallic=0.04, roughness=0.92, base_color_tex="cr_basalt_col.png", normal_tex="cr_basalt_nrm.png", normal_scale=0.75, orm_tex="cr_basalt_orm.png")')
    emit('mat_def("cr_mat_basalt_rock", color=(0.11,0.115,0.15), metallic=0.04, roughness=0.96, base_color_tex="cr_basalt_col.png", normal_tex="cr_basalt_nrm.png", normal_scale=0.88, orm_tex="cr_basalt_orm.png")')
    emit('mat_def("cr_mat_basalt_dark", color=(0.07,0.08,0.11), metallic=0.04, roughness=0.88, normal_tex="cr_basalt_nrm.png", normal_scale=0.75)')
    emit('mat_def("cr_mat_scorch", color=(0.025,0.022,0.028), metallic=0.02, roughness=0.94)')
    emit('mat_def("cr_mat_bronze", color=(0.36,0.28,0.18), metallic=0.68, roughness=0.52, noise_scale=0.4, noise_seed=21, noise_color=0.14)')
    emit('mat_def("cr_mat_ember", color=(0.95,0.30,0.06), metallic=0.0, roughness=0.50, emissive=(0.95,0.28,0.05), emissive_strength=1.45)')
    emit('mat_def("cr_mat_shaft_dark", color=(0.015,0.02,0.03), metallic=0.0, roughness=0.96, emissive=(0.24,0.58,1.0), emissive_strength=1.15, emissive_tex="cr_shaft_em.png")')
    emit("")

    # 1. Outer basalt ground ring (r=33.8..70 m) at exact z=0.000 — same material as the south pad!
    emit("# --- Outer Cracked Basalt Ground (r=33.8..70 m, flat z=0.000, blended with actor pad) ---")
    n_seg = 96
    outer_pts = [(70.0 * math.cos(2 * math.pi * i / n_seg), 70.0 * math.sin(2 * math.pi * i / n_seg)) for i in range(n_seg)]
    inner_pts = [(33.8 * math.cos(2 * math.pi * i / n_seg), 33.8 * math.sin(2 * math.pi * i / n_seg)) for i in range(n_seg)]
    emit(f'cr_ground_outer = extrude2d({fmt_pts2(outer_pts)}, -2.4, 0.0, holes=[{fmt_pts2(inner_pts)}]) | uv_project(mode="planar", axis=z, scale=0.08) | mat("cr_mat_basalt") | group("cr_ground")')

    # Seamless south flat pad (same cr_mat_basalt + same planar UV scale=0.08 so NO visible grey rectangle)
    emit('cr_south_pad = box(7.8, 3.8, 0.50) | move(0.0, -32.4, -0.25) | uv_project(mode="planar", axis=z, scale=0.08) | mat("cr_mat_basalt") | group("cr_ground")')

    # 2. Single displaced polar rock surface: 160 angular x 60 depth steps from r=34 down to z=-30
    emit("# --- Torn Crater Rock Surface (160 angular x 60 depth steps, r=34 -> z=-30) ---")
    n_ang = 160
    n_dep = 60
    rows = []
    for j in range(n_dep):
        t = j / float(n_dep - 1)
        row = []
        for i in range(n_ang + 1):
            theta = 2.0 * math.pi * (i % n_ang) / float(n_ang)
            x, y, z = crater_point(theta, t)
            row.append(f"({x:.2f},{y:.2f},{z:.2f})")
        rows.append("[" + ",".join(row) + "]")
    emit(f'cr_rock_surface = sheet([{",".join(rows)}], t=0.85, closed=false) | flat() | uv_project(mode="planar", axis=z, scale=0.08) | mat("cr_mat_basalt_rock") | group("cr_wall")')

    # 3. Five broken irregular terraces (60..200 deg each, never a full ring)
    emit("# --- 5 Broken Irregular Terraces (60 to 200 deg arcs) ---")
    terrace_specs = [
        ( 12.0, 148.0, 0.28, 3.6, 1.4),   # 136 deg
        (162.0, 246.0, 0.42, 3.9, 1.6),   # 84 deg
        (294.0, 444.0, 0.56, 3.5, 1.5),   # 150 deg (skips south pad)
        ( 48.0, 232.0, 0.72, 4.0, 1.8),   # 184 deg
        (210.0, 326.0, 0.86, 3.8, 1.7),   # 116 deg
    ]
    for ti, (a0, a1, t_mid, width_r, thick_z) in enumerate(terrace_specs):
        segs_t = 22
        t_rows = []
        z_base = crater_z_at(math.radians(0.5 * (a0 + a1)), t_mid)
        for r_idx in range(3):
            rr_row = []
            for k in range(segs_t + 1):
                u = k / float(segs_t)
                ang = math.radians(a0 + (a1 - a0) * u)
                # Taper width at ends so terrace breaks off organically
                end_taper = smoothstep(0.0, 0.14, u) * smoothstep(1.0, 0.86, u)
                r_wall = crater_radius_at(ang, t_mid) + 0.9
                w = width_r * (0.45 + 0.55 * end_taper) + 0.55 * math.sin(ang * 9.0 + ti * 1.7)
                r_pt = r_wall - (r_idx * 0.5) * w
                z_pt = (
                    z_base
                    + 0.45 * math.sin(ang * 5.0 + ti)
                    + (0.28 if r_idx == 0 else (-0.25 if r_idx == 2 else 0.0))
                    + 0.22 * math.cos(ang * 13.0 + r_idx)
                )
                rr_row.append(f"({r_pt*math.cos(ang):.2f},{r_pt*math.sin(ang):.2f},{z_pt:.2f})")
            t_rows.append("[" + ",".join(rr_row) + "]")
        emit(f'cr_terrace_{ti+1} = sheet([{",".join(t_rows)}], t={thick_z:.2f}, closed=false) | flat() | uv_project(mode="planar", axis=z, scale=0.09) | mat("cr_mat_basalt_dark") | group("cr_terraces")')

    # 4. 52 fallen angular boulders (0.3 to 3.0 m) on terraces and rim, no cubes
    emit("# --- 52 Fallen Angular Boulders (0.3 to 3.0 m, irregular convex shapes) ---")
    boulders = []
    # 30 on outer rim & crest
    placed = 0
    attempts = 0
    while placed < 32 and attempts < 200:
        attempts += 1
        ang_deg = rng.uniform(0.0, 360.0)
        if 252.0 <= ang_deg <= 288.0:
            continue  # Keep south actor pad completely clear
        ang = math.radians(ang_deg)
        t_pos = rng.uniform(0.02, 0.22)
        bx, by, bz = crater_point(ang, t_pos)
        # Push a few further out onto the apron
        if placed % 3 == 0:
            r_extra = rng.uniform(1.0, 6.5)
            bx += r_extra * math.cos(ang)
            by += r_extra * math.sin(ang)
            bz = 0.0
        if abs(bx) < 5.0 and -35.8 < by < -29.5:
            continue
        sz = rng.uniform(0.45, 2.95)
        sx = rng.uniform(0.75, 1.35)
        sy = rng.uniform(0.65, 1.25)
        scz = rng.uniform(0.45, 0.90)
        boulders.append(
            f'icosphere({sz*0.5:.2f}, subdiv=1) | scale({sx:.2f},{sy:.2f},{scz:.2f}) '
            f'| rot({rng.uniform(-35,35):.1f},{rng.uniform(-35,35):.1f},{rng.uniform(0,360):.1f}) '
            f'| move({bx:.2f},{by:.2f},{bz + sz*scz*0.18:.2f})'
        )
        placed += 1
    # 20 on the 5 broken terraces
    for k in range(20):
        a0, a1, t_mid, width_r, _ = terrace_specs[k % len(terrace_specs)]
        ang_deg = rng.uniform(a0 + 8.0, a1 - 8.0)
        ang = math.radians(ang_deg)
        r_wall = crater_radius_at(ang, t_mid)
        r_b = r_wall - rng.uniform(0.6, max(0.8, width_r * 0.72))
        z_b = crater_z_at(ang, t_mid)
        sz = rng.uniform(0.38, 2.35)
        sx = rng.uniform(0.80, 1.35)
        sy = rng.uniform(0.68, 1.22)
        scz = rng.uniform(0.48, 0.92)
        boulders.append(
            f'icosphere({sz*0.5:.2f}, subdiv=1) | scale({sx:.2f},{sy:.2f},{scz:.2f}) '
            f'| rot({rng.uniform(-40,40):.1f},{rng.uniform(-40,40):.1f},{rng.uniform(0,360):.1f}) '
            f'| move({r_b*math.cos(ang):.2f},{r_b*math.sin(ang):.2f},{z_b + sz*scz*0.14:.2f})'
        )
    emit(f'cr_boulders = add([{" , ".join(boulders)}]) | flat() | mat("cr_mat_basalt_dark") | group("cr_boulders")')

    # 5. 12 long radial scorch grooves running outward 6 to 14 m from the rim
    emit("# --- 12 Long Radial Scorch Grooves (6 to 14 m outward from rim) ---")
    scorch_angles = [8, 34, 62, 88, 118, 145, 174, 202, 228, 304, 326, 346]
    scorch_parts = []
    for si, ang_deg in enumerate(scorch_angles):
        ang = math.radians(ang_deg + rng.uniform(-3.0, 3.0))
        r_start = crater_radius_at(ang, 0.06) + 0.5
        length = rng.uniform(6.5, 13.8)
        r_end = r_start + length
        pts = []
        for s_step in range(5):
            u = s_step / 4.0
            rr = r_start + (r_end - r_start) * u
            aa = ang + math.sin(u * math.pi * 2.0 + si) * 0.025
            zz = 0.03 * (1.0 - u) + 0.005
            pts.append((rr * math.cos(aa), rr * math.sin(aa), zz))
        rad_g = rng.uniform(0.24, 0.52)
        scorch_parts.append(f'tube({fmt_pts3(pts)}, r={rad_g:.2f}) | scale(1.0,1.0,0.22)')
    emit(f'cr_scorch_grooves = add([{" , ".join(scorch_parts)}]) | mat("cr_mat_scorch") | group("cr_scorch")')

    # 6. 30 thin glowing ember cracks (orange, dim) near the lip
    emit("# --- 30 Thin Glowing Ember Cracks (orange, dim) near lip ---")
    embers = []
    for ei in range(30):
        ang_deg = rng.uniform(0.0, 360.0)
        if 252.0 <= ang_deg <= 288.0:
            ang_deg = (ang_deg + 42.0) % 360.0
        ang = math.radians(ang_deg)
        t_pos = rng.uniform(0.08, 0.28)
        pts = []
        segs_e = 3
        d_ang = rng.uniform(0.055, 0.11) * (1.0 if ei % 2 == 0 else -1.0)
        d_t = rng.uniform(0.03, 0.08)
        for k in range(segs_e):
            u = k / float(segs_e - 1)
            th_k = ang + u * d_ang + (0.008 if k == 1 else 0.0)
            t_k = clamp(t_pos + u * d_t, 0.05, 0.42)
            ex, ey, ez = crater_point(th_k, t_k)
            # Nudge slightly inward toward crater centre so ember sits cleanly on top of rock face
            ex -= 0.46 * math.cos(th_k)
            ey -= 0.46 * math.sin(th_k)
            ez += 0.20
            pts.append((ex, ey, ez))
        embers.append(f'tube({fmt_pts3(pts)}, r={rng.uniform(0.038,0.068):.3f})')
    emit(f'cr_embers = add([{" , ".join(embers)}]) | mat("cr_mat_ember") | group("cr_embers")')

    # 7. Man-made part ONLY below z=-30: 12 bronze ribs, 5 broken & tilted, upper edge covered with rock
    emit("# --- Lower Shaft Below z=-30: Buried Man-Made Bronze Ribs (5 of 12 broken) ---")
    op_l = [(26.2 * math.cos(2 * math.pi * i / 48), 26.2 * math.sin(2 * math.pi * i / 48)) for i in range(48)]
    ip_l = [(24.6 * math.cos(2 * math.pi * i / 48), 24.6 * math.sin(2 * math.pi * i / 48)) for i in range(48)]
    emit(f'cr_lower_shell = extrude2d({fmt_pts2(op_l)}, -45.5, -30.0, holes=[{fmt_pts2(ip_l)}]) | mat("cr_mat_basalt_dark") | group("cr_basement_hint")')

    broken_idx = {1, 3, 6, 8, 10}
    ribs = []
    rock_caps = []
    for i in range(12):
        ang = i * 30.0
        rad = math.radians(ang)
        if i in broken_idx:
            # Snapped shorter rib with tilted upper end
            h_rib = rng.uniform(7.5, 11.8)
            z_mid = -45.0 + h_rib * 0.5
            tilt_r = rng.uniform(-14.0, 14.0)
            tilt_t = rng.uniform(-9.0, 9.0)
            rx, ry = 23.8 * math.cos(rad), 23.8 * math.sin(rad)
            ribs.append(f'box(1.55, 2.0, {h_rib:.2f}) | rot({tilt_t:.1f},{tilt_r:.1f},{ang:.1f}) | move({rx:.2f},{ry:.2f},{z_mid:.2f})')
        else:
            rx, ry = 23.8 * math.cos(rad), 23.8 * math.sin(rad)
            ribs.append(f'box(1.55, 2.0, 15.0) | rot(0,0,{ang:.1f}) | move({rx:.2f},{ry:.2f},-37.50)')
        # Overhanging rock slab covering the upper edge of every rib at z=-30..-28.5
        cx, cy = 24.2 * math.cos(rad), 24.2 * math.sin(rad)
        rock_caps.append(
            f'icosphere({rng.uniform(2.0,3.1):.2f}, subdiv=1) | scale(1.15,1.65,0.55) '
            f'| rot({rng.uniform(-18,18):.1f},{rng.uniform(-18,18):.1f},{ang:.1f}) '
            f'| move({cx:.2f},{cy:.2f},{rng.uniform(-30.3,-29.1):.2f})'
        )
    emit(f'cr_lower_ribs = add([{" , ".join(ribs)}]) | mat("cr_mat_bronze") | group("cr_basement_hint")')
    emit(f'cr_rib_rock_caps = add([{" , ".join(rock_caps)}]) | flat() | mat("cr_mat_basalt_rock") | group("cr_basement_hint")')

    # 2 partial bronze collar rings below z=-32
    for ri, rz in enumerate([-33.0, -39.5]):
        ro_r = [(24.8 * math.cos(2 * math.pi * i / 48), 24.8 * math.sin(2 * math.pi * i / 48)) for i in range(48)]
        ri_r = [(23.0 * math.cos(2 * math.pi * i / 48), 23.0 * math.sin(2 * math.pi * i / 48)) for i in range(48)]
        emit(f'cr_lower_ring_{ri+1} = extrude2d({fmt_pts2(ro_r)}, {rz-0.65:.2f}, {rz+0.65:.2f}, holes=[{fmt_pts2(ri_r)}]) | mat("cr_mat_bronze") | group("cr_basement_hint")')

    # Dark shaft bottom with smooth radial blue emission strongest at wall edges, dark in centre
    emit("# --- Dark Shaft Floor (soft blue edge glow fading smoothly to dark centre) ---")
    emit('cr_abyss_floor = cyl(25.2, 1.2, segs=48) | move(0.0, 0.0, -45.6) | uv_project(mode="planar", axis=z, scale=0.020, offset=(0.5,0.5)) | mat("cr_mat_shaft_dark") | group("cr_basement_hint")')

    return "\n".join(lines) + "\n"


def build_hall_sculta() -> str:
    rng = random.Random(20260302)
    lines: List[str] = []

    def emit(s: str = "") -> None:
        lines.append(s)

    emit("# KANG'S CATHEDRAL HALL - Episode 2 (generated by build_crater.py)")
    emit("# Radius 28 m, height 34 m. Clear hologram sphere at (0,0,12) r=10 m.")
    emit("# Four table floor zones near (0,-13,0) each clear 3.4 x 1.3 m. Dark tall alcove at (0,25,9) 8 m wide.")
    emit("# Balcony top exact z=10.560. All names ha_*")
    emit('units("m")')
    emit("")
    emit("# --- Materials (ha_*) ---")
    emit('mat_def("ha_mat_basalt", color=(0.09,0.105,0.14), metallic=0.04, roughness=0.78, base_color_tex="cr_basalt_col.png", normal_tex="cr_basalt_nrm.png", normal_scale=0.65, orm_tex="cr_basalt_orm.png")')
    emit('mat_def("ha_mat_basalt_dark", color=(0.05,0.06,0.09), metallic=0.05, roughness=0.80)')
    emit('mat_def("ha_mat_balc_slab", color=(0.10,0.115,0.14), metallic=0.03, roughness=0.70, normal_tex="cr_basalt_nrm.png", normal_scale=0.55)')
    emit('mat_def("ha_mat_balc_joint", color=(0.035,0.04,0.055), metallic=0.0, roughness=0.92)')
    emit('mat_def("ha_mat_dust", color=(0.14,0.15,0.18), metallic=0.0, roughness=0.96)')
    emit('mat_def("ha_mat_column", color=(0.11,0.13,0.175), metallic=0.08, roughness=0.68)')
    emit('mat_def("ha_mat_bronze", color=(0.30,0.23,0.15), metallic=0.68, roughness=0.48, noise_scale=0.35, noise_seed=31, noise_color=0.14)')
    emit('mat_def("ha_mat_alcove_void", color=(0.004,0.005,0.008), metallic=0.0, roughness=1.0)')
    emit('mat_def("ha_mat_alcove_frame", color=(0.075,0.085,0.11), metallic=0.12, roughness=0.72)')
    emit('mat_def("ha_mat_holo_ring", color=(0.34,0.27,0.18), metallic=0.62, roughness=0.46, emissive=(0.14,0.34,0.58), emissive_strength=0.42)')
    emit("")

    # 1. Outer cylindrical shell (r=28..30.2 m, h=34 m) + vaulted roof ring
    emit("# --- Outer Cathedral Shell (r=28 m, h=34 m) ---")
    n_seg = 48
    out_w = [(30.2 * math.cos(2 * math.pi * i / n_seg), 30.2 * math.sin(2 * math.pi * i / n_seg)) for i in range(n_seg)]
    in_w = [(28.0 * math.cos(2 * math.pi * i / n_seg), 28.0 * math.sin(2 * math.pi * i / n_seg)) for i in range(n_seg)]
    emit(f'ha_shell = extrude2d({fmt_pts2(out_w)}, -1.0, 34.5, holes=[{fmt_pts2(in_w)}]) | mat("ha_mat_basalt") | group("ha_shell")')
    in_oc = [(11.5 * math.cos(2 * math.pi * i / n_seg), 11.5 * math.sin(2 * math.pi * i / n_seg)) for i in range(n_seg)]
    emit(f'ha_ceiling_ring = extrude2d({fmt_pts2(out_w)}, 32.8, 35.0, holes=[{fmt_pts2(in_oc)}]) | mat("ha_mat_basalt_dark") | group("ha_shell")')

    # 2. Stepped floor rings & worn inlaid clock-dial around hologram zone
    emit("# --- Stepped Floor Rings & Worn Inlaid Clock-Dial ---")
    emit('ha_floor_main = cyl(28.5, 1.0, segs=48) | move(0.0, 0.0, -0.50) | uv_project(mode="planar", axis=z, scale=0.09) | mat("ha_mat_basalt") | group("ha_floor")')
    ro_s1 = [(28.2 * math.cos(2 * math.pi * i / n_seg), 28.2 * math.sin(2 * math.pi * i / n_seg)) for i in range(n_seg)]
    ri_s1 = [(21.5 * math.cos(2 * math.pi * i / n_seg), 21.5 * math.sin(2 * math.pi * i / n_seg)) for i in range(n_seg)]
    emit(f'ha_step_ring_1 = extrude2d({fmt_pts2(ro_s1)}, 0.0, 0.55, holes=[{fmt_pts2(ri_s1)}]) | mat("ha_mat_basalt_dark") | group("ha_floor")')
    emit(f'ha_step_dust_1 = extrude2d({fmt_pts2(ro_s1)}, 0.55, 0.62, holes=[{fmt_pts2(ri_s1)}]) | mat("ha_mat_dust") | group("ha_floor")')

    # Worn inlaid clock-dial rings (r=10.0..10.35 & r=12.6..12.88) + 12 hour marks + cracks
    ro_h = [(10.35 * math.cos(2 * math.pi * i / n_seg), 10.35 * math.sin(2 * math.pi * i / n_seg)) for i in range(n_seg)]
    ri_h = [(9.95 * math.cos(2 * math.pi * i / n_seg), 9.95 * math.sin(2 * math.pi * i / n_seg)) for i in range(n_seg)]
    emit(f'ha_holo_inlay = extrude2d({fmt_pts2(ro_h)}, 0.0, 0.055, holes=[{fmt_pts2(ri_h)}]) | mat("ha_mat_holo_ring") | group("ha_floor")')

    ro_d2 = [(12.88 * math.cos(2 * math.pi * i / n_seg), 12.88 * math.sin(2 * math.pi * i / n_seg)) for i in range(n_seg)]
    ri_d2 = [(12.56 * math.cos(2 * math.pi * i / n_seg), 12.56 * math.sin(2 * math.pi * i / n_seg)) for i in range(n_seg)]
    emit(f'ha_dial_outer = extrude2d({fmt_pts2(ro_d2)}, 0.0, 0.045, holes=[{fmt_pts2(ri_d2)}]) | mat("ha_mat_bronze") | group("ha_floor")')

    # 12 hour marks (3/6/9/12 wider & longer; worn slightly with small height/gap variation)
    hour_marks = []
    for hi in range(12):
        ang = hi * 30.0
        rad = math.radians(ang)
        is_card = (hi % 3 == 0)
        ln = 2.05 if is_card else 1.45
        wd = 0.42 if is_card else 0.24
        rr = 11.42
        hx, hy = rr * math.cos(rad), rr * math.sin(rad)
        # Small break in hour 4 and hour 10 so dial feels old and cracked
        if hi in (4, 10):
            hour_marks.append(f'box({ln*0.42:.2f},{wd:.2f},0.042) | rot(0,0,{ang:.1f}) | move({(rr-0.45)*math.cos(rad):.2f},{(rr-0.45)*math.sin(rad):.2f},0.021)')
            hour_marks.append(f'box({ln*0.38:.2f},{wd:.2f},0.042) | rot(0,0,{ang:.1f}) | move({(rr+0.55)*math.cos(rad):.2f},{(rr+0.55)*math.sin(rad):.2f},0.021)')
        else:
            hour_marks.append(f'box({ln:.2f},{wd:.2f},0.045) | rot(0,0,{ang:.1f}) | move({hx:.2f},{hy:.2f},0.022)')
    emit(f'ha_dial_hours = add([{" , ".join(hour_marks)}]) | mat("ha_mat_bronze") | group("ha_floor")')

    # Dusty drifts & floor cracks around dial perimeter (outside clear table zones)
    drifts = []
    for di in range(14):
        ang = di * (360.0 / 14.0) + rng.uniform(-8, 8)
        rad = math.radians(ang)
        rr = rng.uniform(13.8, 20.4)
        dx, dy = rr * math.cos(rad), rr * math.sin(rad)
        if abs(dx) < 6.5 and -17.0 < dy < -11.0:
            continue
        drifts.append(f'icosphere({rng.uniform(1.4,2.8):.2f}, subdiv=1) | scale(1.4,0.9,0.09) | rot(0,0,{rng.uniform(0,360):.1f}) | move({dx:.2f},{dy:.2f},0.02)')
    emit(f'ha_floor_dust_drifts = add([{" , ".join(drifts)}]) | mat("ha_mat_dust") | group("ha_floor")')

    # Four thin floor markers for the clear 3.4 x 1.3 m table positions near (0,-13,0)
    emit("# --- Four Table Floor Positions near (0,-13,0) (each clear 3.4 x 1.3 m) ---")
    table_pos = [(-4.2, -13.0), (4.2, -13.0), (-4.2, -15.4), (4.2, -15.4)]
    for ti, (tx, ty) in enumerate(table_pos):
        emit(f'ha_table_pad_{ti+1} = box(3.40, 1.30, 0.03) | move({tx:.2f}, {ty:.2f}, 0.015) | mat("ha_mat_bronze") | group("ha_tables")')

    # 3. 12 tall ribbed columns (1.4 m wide), pointed arches at z=26, vault ribs overhead
    emit("# --- 12 Tall Ribbed Columns (1.4 m wide) + Pointed Arches (z=26) + Vault Ribs ---")
    cols = []
    arches = []
    vault_ribs = []
    col_angles = [i * 30.0 + 15.0 for i in range(12)]
    for i, ang in enumerate(col_angles):
        rad = math.radians(ang)
        rc = 26.8
        cx, cy = rc * math.cos(rad), rc * math.sin(rad)
        # Main column shaft (1.4 m wide tangential) + 2 flanking attached shafts + plinth + capital
        cols.append(f'box(1.65, 1.40, 19.6) | rot(0,0,{ang:.1f}) | move({cx:.2f},{cy:.2f},9.80)')
        cols.append(f'cyl(0.32, 19.6, segs=10) | move({(rc-0.82)*math.cos(rad):.2f},{(rc-0.82)*math.sin(rad):.2f},9.80)')
        tx_off, ty_off = -math.sin(rad) * 0.62, math.cos(rad) * 0.62
        cols.append(f'cyl(0.22, 19.6, segs=8) | move({(rc-0.72)*math.cos(rad)+tx_off:.2f},{(rc-0.72)*math.sin(rad)+ty_off:.2f},9.80)')
        cols.append(f'cyl(0.22, 19.6, segs=8) | move({(rc-0.72)*math.cos(rad)-tx_off:.2f},{(rc-0.72)*math.sin(rad)-ty_off:.2f},9.80)')
        cols.append(f'box(2.1, 1.95, 1.25) | rot(0,0,{ang:.1f}) | move({cx:.2f},{cy:.2f},0.62)')
        cols.append(f'box(2.0, 1.85, 1.05) | rot(0,0,{ang:.1f}) | move({cx:.2f},{cy:.2f},19.7)')

        # Vault rib springing from column capital (r=26.2, z=19.8) curving up into roof oculus (r=11.6, z=33.2)
        v_pts = []
        for s in range(7):
            u = s / 6.0
            rr = 26.2 + (11.6 - 26.2) * (u ** 1.05)
            zz = 19.8 + (33.2 - 19.8) * math.sin(u * math.pi * 0.5)
            v_pts.append((rr * math.cos(rad), rr * math.sin(rad), zz))
        vault_ribs.append(f'tube({fmt_pts3(v_pts)}, r=0.58)')

        # Pointed Gothic wall arch connecting column i to column i+1, apex meeting at z=26.0
        ang_next = col_angles[(i + 1) % 12]
        rad_n = math.radians(ang_next)
        ang_mid = math.radians(ang + 15.0)
        p_a = (26.3 * math.cos(rad), 26.3 * math.sin(rad), 19.8)
        p_b = (26.3 * math.cos(rad_n), 26.3 * math.sin(rad_n), 19.8)
        p_top = (26.5 * math.cos(ang_mid), 26.5 * math.sin(ang_mid), 26.2)
        # Left curve to apex, right curve to apex
        left_pts = []
        right_pts = []
        for s in range(5):
            u = s / 4.0
            # Pointed profile: quick rise near base, straighter angle into apex
            lift = math.sin(u * math.pi * 0.5)
            lx = p_a[0] + (p_top[0] - p_a[0]) * u
            ly = p_a[1] + (p_top[1] - p_a[1]) * u
            lz = 19.8 + (26.2 - 19.8) * (0.72 * lift + 0.28 * u)
            left_pts.append((lx, ly, lz))
            rx_p = p_b[0] + (p_top[0] - p_b[0]) * u
            ry_p = p_b[1] + (p_top[1] - p_b[1]) * u
            right_pts.append((rx_p, ry_p, lz))
        arches.append(f'tube({fmt_pts3(left_pts)}, r=0.52)')
        arches.append(f'tube({fmt_pts3(right_pts)}, r=0.52)')

    emit(f'ha_columns = add([{" , ".join(cols)}]) | mat("ha_mat_column") | group("ha_ribs")')
    emit(f'ha_pointed_arches = add([{" , ".join(arches)}]) | mat("ha_mat_column") | group("ha_ribs")')
    emit(f'ha_vault_ribs = add([{" , ".join(vault_ribs)}]) | mat("ha_mat_column") | group("ha_ribs")')

    # 4. Huge half-buried bronze clock gears (3 to 6 m radius) with real teeth, spokes and hubs in bays
    emit("# --- Huge Half-Buried Clock Gears (3-6 m, real teeth, spokes, hubs in wall bays) ---")
    def emit_clock_gear(name: str, cx: float, cy: float, cz: float, r_outer: float, thick: float, teeth: int, rx: float, ry: float, rz: float) -> None:
        r_rim_in = r_outer * 0.72
        r_rim_out = r_outer * 0.88
        r_hub = r_outer * 0.20
        parts = []
        # Outer open rim built from polygonal ring (so spokes & background show cleanly!)
        ro = [(r_rim_out * math.cos(2 * math.pi * k / teeth), r_rim_out * math.sin(2 * math.pi * k / teeth)) for k in range(teeth)]
        ri = [(r_rim_in * math.cos(2 * math.pi * k / teeth), r_rim_in * math.sin(2 * math.pi * k / teeth)) for k in range(teeth)]
        parts.append(f'extrude2d({fmt_pts2(ro)}, {-thick*0.5:.2f}, {thick*0.5:.2f}, holes=[{fmt_pts2(ri)}])')
        # Central hub
        parts.append(f'cyl({r_hub:.2f}, {thick*1.35:.2f}, segs=12)')
        # 6 real spokes
        for sp in range(6):
            sa = sp * 60.0
            parts.append(f'box({r_outer*1.48:.2f}, {r_outer*0.095:.2f}, {thick*0.68:.2f}) | rot(0,0,{sa:.1f})')
        # Real gear teeth
        for k in range(teeth):
            a = k * 360.0 / teeth
            ar = math.radians(a)
            tx = r_outer * 0.94 * math.cos(ar)
            ty = r_outer * 0.94 * math.sin(ar)
            parts.append(f'box({r_outer*0.16:.2f}, {r_outer*0.11:.2f}, {thick*0.86:.2f}) | rot(0,0,{a:.1f}) | move({tx:.2f},{ty:.2f},0.0)')
        emit(f'{name} = add([{" , ".join(parts)}]) | rot({rx:.1f},{ry:.1f},{rz:.1f}) | move({cx:.2f},{cy:.2f},{cz:.2f}) | mat("ha_mat_bronze") | group("ha_gears")')

    # Place in recessed bays at different angles and depths (clear of north alcove at ang=90 deg!)
    bay_gears = [
        ("ha_gear_bay_nw1", 120.0, 26.8,  5.2, 5.4, 0.85, 16, 90.0, 0.0, 120.0),
        ("ha_gear_bay_nw2", 150.0, 25.9, 10.5, 3.8, 0.72, 14, 86.0, 8.0, 150.0),
        ("ha_gear_bay_w",   180.0, 26.2,  3.5, 5.8, 0.92, 18, 90.0, -6.0, 180.0),
        ("ha_gear_bay_ne1",  60.0, 26.8,  6.2, 5.0, 0.82, 16, 90.0, 0.0,  60.0),
        ("ha_gear_bay_ne2",  30.0, 25.8, 12.2, 3.6, 0.70, 12, 85.0, -9.0,  30.0),
        ("ha_gear_bay_e",     0.0, 26.2,  4.0, 5.6, 0.90, 16, 90.0, 7.0,   0.0),
    ]
    for name, ang_deg, rr, cz, rad_g, thick, teeth, rx, ry, rz in bay_gears:
        ar = math.radians(ang_deg)
        emit_clock_gear(name, rr * math.cos(ar), rr * math.sin(ar), cz, rad_g, thick, teeth, rx, ry, rz - 90.0)

    # 5. South Balcony Ledge Entrance (top EXACT z=10.560): dark blue-grey stone slabs, joints, dust drifts, broken 9-post balustrade
    emit("# --- South Balcony Ledge Entrance (x -7..7, y -26.1..-19.9, top EXACT z=10.560) ---")
    emit('ha_ledge_slab = box(14.0, 6.2, 0.90) | move(0.0, -23.0, 10.05) | mat("ha_mat_balc_slab") | group("ha_ledge")')
    # Dark recessed joint bed under the slabs
    emit('ha_ledge_joint_bed = box(13.9, 6.1, 0.04) | move(0.0, -23.0, 10.51) | mat("ha_mat_balc_joint") | group("ha_ledge")')
    # Individual dark blue-grey stone slabs with 0.04 m joints, exact top z=10.560
    slabs = []
    n_sx, n_sy = 7, 4
    sw = 13.8 / n_sx
    sd = 6.0 / n_sy
    for ix in range(n_sx):
        for iy in range(n_sy):
            sx = -6.9 + (ix + 0.5) * sw
            sy = -26.0 + (iy + 0.5) * sd
            slabs.append(f'box({sw-0.05:.3f}, {sd-0.05:.3f}, 0.060) | move({sx:.3f}, {sy:.3f}, 10.530)')
    emit(f'ha_ledge_slabs = add([{" , ".join(slabs)}]) | mat("ha_mat_balc_slab") | group("ha_ledge")')

    # Thick footprint-free dust drifts tucked near the balcony sides & rear edge
    b_drifts = [
        'icosphere(1.6, subdiv=1) | scale(1.4,0.85,0.08) | move(-5.4,-24.6,10.57)',
        'icosphere(1.4, subdiv=1) | scale(1.3,0.80,0.07) | move( 5.5,-24.4,10.57)',
        'icosphere(1.1, subdiv=1) | scale(1.5,0.70,0.06) | move(-5.8,-21.4,10.57)',
        'icosphere(1.2, subdiv=1) | scale(1.4,0.75,0.06) | move( 5.6,-21.2,10.57)',
    ]
    emit(f'ha_ledge_dust_drifts = add([{" , ".join(b_drifts)}]) | mat("ha_mat_dust") | group("ha_ledge")')

    # Support struts below balcony
    emit('ha_ledge_strut_l = box(1.2, 4.8, 10.2) | move(-5.2, -24.0, 5.1) | mat("ha_mat_basalt_dark") | group("ha_ledge")')
    emit('ha_ledge_strut_r = box(1.2, 4.8, 10.2) | move( 5.2, -24.0, 5.1) | mat("ha_mat_basalt_dark") | group("ha_ledge")')

    # Broken stone balustrade: 9 post slots across x=-6.0..+6.0, 3 missing (stubs left), 6 standing
    emit("# --- Broken Stone Balustrade (9 post slots, 3 missing) ---")
    missing_posts = {3, 4, 6}  # leaves a broken gap near center & off-center right
    bal_parts = []
    post_xs = [-6.0 + i * 1.5 for i in range(9)]
    for i, px in enumerate(post_xs):
        if i in missing_posts:
            # Broken jagged stub left at base
            sh = rng.uniform(0.16, 0.34)
            bal_parts.append(f'box(0.32, 0.32, {sh:.2f}) | rot(0,{rng.uniform(-8,8):.1f},0) | move({px:.2f}, -20.12, {10.56 + sh*0.5:.2f})')
        else:
            bal_parts.append(f'box(0.34, 0.34, 0.14) | move({px:.2f}, -20.12, 10.63)')
            bal_parts.append(f'box(0.24, 0.24, 0.78) | move({px:.2f}, -20.12, 11.06)')
            bal_parts.append(f'box(0.34, 0.34, 0.10) | move({px:.2f}, -20.12, 11.50)')
    # Coping rail segments ONLY between adjacent standing posts
    for i in range(8):
        if (i not in missing_posts) and ((i + 1) not in missing_posts):
            mx = 0.5 * (post_xs[i] + post_xs[i + 1])
            bal_parts.append(f'box(1.24, 0.22, 0.12) | move({mx:.2f}, -20.12, 11.49)')
            bal_parts.append(f'box(1.24, 0.18, 0.10) | move({mx:.2f}, -20.12, 10.62)')
    emit(f'ha_balustrade = add([{" , ".join(bal_parts)}]) | mat("ha_mat_balc_slab") | group("ha_ledge")')

    # 6. North Wall Dark Tall Alcove at (0, 25, 9), 8.0 m clear width, stepped pointed arch frame (NO flat box lintel!)
    emit("# --- North Wall Dark Tall Alcove at (0, 25, 9), 8.0 m clear, stepped pointed arch frame ---")
    # Near-black deep recessed interior
    emit('ha_alcove_void_back = box(9.2, 1.4, 23.0) | move(0.0, 29.2, 11.5) | mat("ha_mat_alcove_void") | group("ha_alcove")')
    emit('ha_alcove_void_l = box(0.8, 5.2, 23.0) | move(-4.4, 26.8, 11.5) | mat("ha_mat_alcove_void") | group("ha_alcove")')
    emit('ha_alcove_void_r = box(0.8, 5.2, 23.0) | move( 4.4, 26.8, 11.5) | mat("ha_mat_alcove_void") | group("ha_alcove")')
    emit('ha_alcove_void_floor = box(9.0, 5.2, 0.65) | move(0.0, 26.8, 0.30) | mat("ha_mat_alcove_void") | group("ha_alcove")')

    # 3 stepped pointed arch frame orders (inner clear half-width = 4.0 m -> EXACT 8.0 m clear!)
    arch_orders = []
    for ord_i, (hw, depth_y, z_spring, z_apex, r_arch) in enumerate([
        (4.35, 25.0, 14.5, 22.8, 0.42),
        (5.05, 24.4, 14.8, 24.2, 0.48),
        (5.85, 23.8, 15.1, 25.7, 0.56),
    ]):
        # Jamb piers left & right
        pw = 0.72 + ord_i * 0.12
        arch_orders.append(f'box({pw:.2f}, 1.45, {z_spring:.2f}) | move({-hw:.2f}, {depth_y:.2f}, {z_spring*0.5:.2f})')
        arch_orders.append(f'box({pw:.2f}, 1.45, {z_spring:.2f}) | move({ hw:.2f}, {depth_y:.2f}, {z_spring*0.5:.2f})')
        # Pointed Gothic arch left & right curves
        pts_l = []
        pts_r = []
        for s in range(6):
            u = s / 5.0
            lift = math.sin(u * math.pi * 0.5)
            zz = z_spring + (z_apex - z_spring) * (0.72 * lift + 0.28 * u)
            xx_l = -hw * (1.0 - u)
            xx_r =  hw * (1.0 - u)
            pts_l.append((xx_l, depth_y, zz))
            pts_r.append((xx_r, depth_y, zz))
        arch_orders.append(f'tube({fmt_pts3(pts_l)}, r={r_arch:.2f})')
        arch_orders.append(f'tube({fmt_pts3(pts_r)}, r={r_arch:.2f})')
    emit(f'ha_alcove_arch = add([{" , ".join(arch_orders)}]) | mat("ha_mat_alcove_frame") | group("ha_alcove")')

    return "\n".join(lines) + "\n"


def build_lights() -> Tuple[str, str, str]:
    crater_light = """# KANG'S CRATER - Lighting & Post (crater_light.sculta)
# Cold blue breathing from deep below, storm rim, readable south lip, dim warm embers.

light(name="cr_abyss_glow_lo", at=(0.0, 0.0, -35.0), color=(0.20, 0.56, 1.0), intensity=1800)
light(name="cr_abyss_glow_mid", at=(0.0, 0.0, -14.0), color=(0.26, 0.60, 1.0), intensity=850)

# Cool storm rim light across the crater & upper broken lip
sun(name="cr_key_storm", dir=(0.30, -0.52, -0.80), color=(0.68, 0.78, 1.0), intensity=2.6)

# Soft front fill so the 7 actors on the south lip & basalt rim read clearly
spot(name="cr_fill_lip", at=(0.0, -58.0, 22.0), target=(0.0, -24.0, 0.0), angle=82, inner=50, color=(0.74, 0.82, 1.0), intensity=2400)

# Warm dim ember bounce accents near lip
light(name="cr_ember_l", at=(-28.5, 6.0, -1.5), color=(0.95, 0.30, 0.08), intensity=95)
light(name="cr_ember_r", at=(28.5, 8.0, -3.5), color=(0.95, 0.28, 0.07), intensity=95)

post(exposure=0.96, tonemap="aces", bloom=0, vignette=0.10, grain=0, ao=0.38, ao_radius=0.65)
"""

    hall_light = """# KANG'S CATHEDRAL HALL - Lighting & Post (hall_light.sculta)
# Controlled exposure so NO surface exceeds 80% white. Column edges readable in blue, north alcove darkest.

# Main hologram-centre cold blue light
light(name="ha_holo_main", at=(0.0, 0.0, 12.0), color=(0.30, 0.62, 1.0), intensity=1450)
spot(name="ha_holo_down", at=(0.0, 0.0, 18.0), target=(0.0, -12.0, 0.5), angle=82, inner=48, color=(0.38, 0.66, 1.0), intensity=720)

# Gentle blue fill aimed forward/up at columns and vault ribs (keeps balcony floor well below 80% white)
spot(name="ha_fill_vault", at=(0.0, -16.0, 11.5), target=(0.0, 10.0, 21.0), angle=88, inner=54, color=(0.48, 0.66, 1.0), intensity=1050)
# Subtle fill on balcony stone slabs from behind-left
spot(name="ha_fill_balc", at=(-8.0, -28.0, 16.0), target=(0.0, -22.5, 10.56), angle=72, inner=42, color=(0.56, 0.66, 0.84), intensity=340)

post(exposure=0.86, tonemap="aces", bloom=0, vignette=0.12, grain=0, ao=0.40, ao_radius=0.65)
"""

    hall_dark_light = """# KANG'S CATHEDRAL HALL - Lights-Off Variant (hall_dark_light.sculta)
# Only soft blue light from (0,24,11) (the north alcove / Kang's eyes) lights the actors.

spot(name="ha_dark_eyes", at=(0.0, 24.0, 11.0), target=(0.0, -12.0, 2.0), angle=62, inner=26, color=(0.24, 0.62, 1.0), intensity=1900)
light(name="ha_dark_eyes_glow", at=(0.0, 24.0, 11.0), color=(0.20, 0.56, 1.0), intensity=180)

post(exposure=0.90, tonemap="aces", bloom=0, vignette=0.18, grain=0, ao=0.40, ao_radius=0.55)
"""
    return crater_light, hall_light, hall_dark_light


def build_previews() -> None:
    seven_caps = []
    for i in range(7):
        cx = -2.4 + i * 0.8
        seven_caps.append(f'_cr_c{i}_b = cyl(0.18, 1.26, segs=12) | move({cx:.2f}, -32.20, 0.84)')
        seven_caps.append(f'_cr_c{i}_t = sphere(0.18, segs=12, rings=6) | move({cx:.2f}, -32.20, 1.47)')
        seven_caps.append(f'_cr_c{i}_k = sphere(0.18, segs=12, rings=6) | move({cx:.2f}, -32.20, 0.18)')
    cap_refs = ",".join(f"_cr_c{i}_b,_cr_c{i}_t,_cr_c{i}_k" for i in range(7))

    files = {
        "preview_crater_rim.sculta": f"""# Preview 1: crater_rim (eye 0,-52,14 to 0,0,-2 with 7 small capsules on south lip)
include "crater.sculta"
include "crater_light.sculta"

mat_def("cr_mat_standin", color=(0.56, 0.60, 0.68), metallic=0.0, roughness=0.65)
{chr(10).join(seven_caps)}
cr_standin_seven = add([{cap_refs}]) | mat("cr_mat_standin")

camera(eye=(0.0, -52.0, 14.0), target=(0.0, 0.0, -2.0), fov=56, near=0.2, far=260)
""",
        "preview_crater_down.sculta": """# Preview 2: crater_down (top view straight into the 45 m hole showing buried ribs & dark shaft)
include "crater.sculta"
include "crater_light.sculta"

camera(eye=(0.0, -4.0, 62.0), target=(0.0, 0.0, -25.0), fov=66, near=0.2, far=260)
""",
        "preview_hall_wide.sculta": """# Preview 3: hall_wide (from balcony showing stone slabs, balustrade, columns, pointed arches, vault & alcove)
include "hall.sculta"
include "hall_light.sculta"

mat_def("ha_mat_standin", color=(0.52, 0.56, 0.64), metallic=0.0, roughness=0.68)
_ha_cap_b = cyl(0.22, 1.36, segs=16) | move(-1.8, -20.6, 10.56 + 0.90) | smooth(angle=65)
_ha_cap_k = sphere(0.22, segs=16, rings=8) | move(-1.8, -20.6, 10.56 + 0.22) | smooth(angle=180)
_ha_cap_t = sphere(0.22, segs=16, rings=8) | move(-1.8, -20.6, 10.56 + 1.58) | smooth(angle=180)
ha_standin_actor = add([_ha_cap_b, _ha_cap_k, _ha_cap_t]) | mat("ha_mat_standin")

camera(eye=(0.0, -25.6, 12.6), target=(0.0, 10.0, 13.8), fov=82, near=0.1, far=260)
""",
    }
    for name, content in files.items():
        (OUT_DIR / name).write_text(content, encoding="utf-8")


def main() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    PREVIEWS_DIR.mkdir(parents=True, exist_ok=True)
    generate_shaft_texture()
    (OUT_DIR / "crater.sculta").write_text(build_crater_sculta(), encoding="utf-8")
    (OUT_DIR / "hall.sculta").write_text(build_hall_sculta(), encoding="utf-8")
    cl, hl, hdl = build_lights()
    (OUT_DIR / "crater_light.sculta").write_text(cl, encoding="utf-8")
    (OUT_DIR / "hall_light.sculta").write_text(hl, encoding="utf-8")
    (OUT_DIR / "hall_dark_light.sculta").write_text(hdl, encoding="utf-8")
    build_previews()
    print(f"Generated crater.sculta, hall.sculta, cr_shaft_em.png, 3 light files & 3 previews in {OUT_DIR}")


if __name__ == "__main__":
    main()
