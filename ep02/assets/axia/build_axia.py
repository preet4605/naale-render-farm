#!/usr/bin/env python3
"""Deterministic generator for Ep02 Ruined Axia set + Forge Camp (Sculta 0.4.8-dev).

Writes ONLY inside the directory containing this script:
  - axia.sculta          (plateau, lane, rubble, crystals, veins, 3 broken bridges, 3-depth castle)
  - axia_forge.sculta    (forge camp centred at (0,-14,0) with clear 3 m+ circle)
  - axia_light.sculta    (violet storm key, cool-white fill, pale rim)
  - forge_light.sculta   (warm orange forge pool + violet rim)
  - preview_axia_wide.sculta
  - preview_axia_lane.sculta
  - preview_axia_forge.sculta
All names start with ax_. Reuses ax_basalt_* and ax_vein_em.png copied from axia_v2.
"""

from __future__ import annotations

import math
import random
from pathlib import Path
from typing import List, Sequence, Tuple

OUT_DIR = Path(__file__).resolve().parent
PREVIEWS_DIR = OUT_DIR / "previews"


def clamp(x: float, lo: float, hi: float) -> float:
    return lo if x < lo else (hi if x > hi else x)


def smoothstep(e0: float, e1: float, x: float) -> float:
    if e1 == e0:
        return 0.0
    t = clamp((x - e0) / (e1 - e0), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def ground_z(x: float, y: float) -> float:
    """Plateau height with real variation within ±0.24 m, EXACTLY 0.0 along lane x[-12.5..12.5], y[-1.5..1.5]
    and flat inside the forge camp circle r <= 5.5 around (0,-14)."""
    # Lane mask: flat 1.5 m either side of (-11,0) -> (11,0)
    lane_dx = max(0.0, abs(x) - 12.2)
    lane_dy = max(0.0, abs(y) - 1.55)
    lane_d = math.hypot(lane_dx, lane_dy)
    lane_mask = smoothstep(0.0, 2.2, lane_d)

    # Forge camp flat pad
    forge_d = math.hypot(x - 0.0, y - (-14.0))
    forge_mask = smoothstep(3.8, 6.2, forge_d)

    mask = lane_mask * forge_mask
    h = (
        0.13 * math.sin(x * 0.21 + 0.5) * math.cos(y * 0.19 - 0.3)
        + 0.07 * math.sin(x * 0.43 - y * 0.37 + 1.2)
        + 0.04 * math.cos(x * 0.11 + y * 0.13)
    )
    # Gently taper outer rim slightly downward beyond r=22
    r = math.hypot(x, y)
    rim = -0.18 * smoothstep(20.0, 26.5, r)
    return clamp(h * mask + rim * mask, -0.24, 0.24)


def fmt_pts2(pts: Sequence[Tuple[float, float]]) -> str:
    return "[" + ",".join(f"({x:.3f},{y:.3f})" for x, y in pts) + "]"


def fmt_pts3(pts: Sequence[Tuple[float, float, float]]) -> str:
    return "[" + ",".join(f"({x:.3f},{y:.3f},{z:.3f})" for x, y, z in pts) + "]"


def emit_materials(emit) -> None:
    emit("# --- Materials (approved Axia violet basalt & crystal identity, all ax_*) ---")
    emit('mat_def("ax_mat_basalt", color=(0.14,0.12,0.20), metallic=0.03, roughness=0.72, base_color_tex="ax_basalt_col.png", normal_tex="ax_basalt_nrm.png", normal_scale=0.65)')
    emit('mat_def("ax_mat_basalt_dark", color=(0.09,0.08,0.14), metallic=0.03, roughness=0.78, normal_tex="ax_basalt_nrm.png", normal_scale=0.60)')
    emit('mat_def("ax_mat_basalt_mid", color=(0.19,0.16,0.28), metallic=0.03, roughness=0.76, noise_scale=0.55, noise_seed=17, noise_octaves=3, noise_color=0.14)')
    emit('mat_def("ax_mat_vein", color=(0.12,0.06,0.26), metallic=0.0, roughness=0.45, emissive=(0.48,0.22,0.98), emissive_strength=2.2, emissive_tex="ax_vein_em.png")')
    emit('mat_def("ax_mat_vein_strip", color=(0.36,0.18,0.88), metallic=0.0, roughness=0.35, emissive=(0.50,0.24,1.0), emissive_strength=2.6)')
    emit('mat_def("ax_mat_crystal", color=(0.52,0.38,0.98), metallic=0.0, roughness=0.14, transmission=0.55, absorption=(0.42,0.18,0.92), emissive=(0.24,0.12,0.62), emissive_strength=0.85)')
    emit('mat_def("ax_mat_crystal_pale", color=(0.68,0.58,0.98), metallic=0.0, roughness=0.18, transmission=0.40, emissive=(0.42,0.26,0.88), emissive_strength=1.15)')
    emit('mat_def("ax_mat_dist_1", color=(0.20,0.17,0.30), metallic=0.04, roughness=0.82, emissive=(0.10,0.08,0.18), emissive_strength=0.65, noise_scale=0.35, noise_seed=11, noise_octaves=3, noise_color=0.14)')
    emit('mat_def("ax_mat_dist_2", color=(0.26,0.22,0.38), metallic=0.04, roughness=0.85, emissive=(0.14,0.11,0.25), emissive_strength=0.78, noise_scale=0.25, noise_seed=22, noise_octaves=3, noise_color=0.12)')
    emit('mat_def("ax_mat_dist_3", color=(0.32,0.28,0.48), metallic=0.04, roughness=0.88, emissive=(0.20,0.16,0.34), emissive_strength=0.90, noise_scale=0.18, noise_seed=33, noise_octaves=3, noise_color=0.10)')
    emit('mat_def("ax_mat_dome_core", color=(0.56,0.38,1.0), metallic=0.0, roughness=0.20, emissive=(0.62,0.34,1.0), emissive_strength=3.2)')
    emit('mat_def("ax_mat_spire_win", color=(0.76,0.58,1.0), metallic=0.0, roughness=0.25, emissive=(0.64,0.38,1.0), emissive_strength=2.2)')
    emit('mat_def("ax_mat_win_dark", color=(0.05,0.04,0.09), metallic=0.05, roughness=0.85)')
    # Forge camp materials
    emit('mat_def("ax_mat_cloth", color=(0.46,0.24,0.32), metallic=0.0, roughness=0.90, double_sided=true)')
    emit('mat_def("ax_mat_cloth_b", color=(0.28,0.26,0.40), metallic=0.0, roughness=0.90, double_sided=true)')
    emit('mat_def("ax_mat_crate", color=(0.30,0.21,0.15), metallic=0.0, roughness=0.84)')
    emit('mat_def("ax_mat_metal", color=(0.46,0.44,0.50), metallic=0.78, roughness=0.38)')
    emit('mat_def("ax_mat_lantern", color=(1.0,0.68,0.28), metallic=0.0, roughness=0.20, emissive=(1.0,0.56,0.18), emissive_strength=3.8)')
    emit('mat_def("ax_mat_lantern_v", color=(0.72,0.48,1.0), metallic=0.0, roughness=0.20, emissive=(0.62,0.34,1.0), emissive_strength=3.0)')
    emit("")


def build_axia_sculta() -> str:
    rng = random.Random(20260201)
    lines: List[str] = []

    def emit(s: str = "") -> None:
        lines.append(s)

    emit("# RUINED AXIA - Episode 2 Scene 2 (generated by build_axia.py)")
    emit("# Units: metres, Z-up. Clear flat lane x[-12.5..12.5], y[-1.5..1.5] at z=0. All names ax_*")
    emit("# NO sky mesh (transparent). Reuses ax_basalt_* and ax_vein_em.png from axia_v2.")
    emit('units("m")')
    emit("")
    emit_materials(emit)

    # 1. Broad cracked basalt plateau (48 x 48 m) + southern extension to y=-70 so no slab side is visible
    emit("# --- Basalt Plateau (48 x 48 m, flat lane (-11,0)->(11,0) ±1.5 m at z=0) ---")
    xs = [float(-24 + i * 2.4) for i in range(21)]
    ys = [float(-24 + j * 2.4) for j in range(21)]
    rows = []
    for y in ys:
        row = []
        for x in xs:
            z = ground_z(x, y)
            row.append(f"({x:.2f},{y:.2f},{z:.3f})")
        rows.append("[" + ",".join(row) + "]")
    rows.reverse()
    emit(f'ax_plateau = sheet([{",".join(rows)}], t=0.55, closed=false) | smooth(angle=40) | uv_project(mode="planar", axis=z, scale=0.14) | mat("ax_mat_basalt") | group("ax_ground")')
    # Deep basalt cliff skirt around plateau edge so no underside gaps show
    emit('ax_plateau_core = box(48.0, 48.0, 8.0) | move(0.0, 0.0, -4.35) | mat("ax_mat_basalt_dark") | group("ax_ground")')

    # Southern ground extension (x=-34..34, y=-70..-22) seamlessly continuing the plateau so no slab side shows
    emit("# --- Southern Ground Extension to y=-70 (same basalt, slightly uneven, with rubble) ---")
    s_xs = [float(-34 + i * 3.4) for i in range(21)]
    s_ys = [float(-70 + j * 3.0) for j in range(17)]
    s_rows = []
    for y in s_ys:
        s_row = []
        for x in s_xs:
            # Blend smoothly at y=-24 into ground_z(clamp(x,-24,24), -24)
            z_edge = ground_z(clamp(x, -24.0, 24.0), -24.0)
            t_s = smoothstep(-22.0, -34.0, y)
            und = (
                0.22 * math.sin(x * 0.14 + 0.3) * math.cos(y * 0.12 - 0.5)
                + 0.11 * math.sin(x * 0.31 - y * 0.27 + 0.9)
            )
            z = z_edge * (1.0 - t_s) + (und - 0.12 * smoothstep(-32.0, -70.0, y)) * t_s
            s_row.append(f"({x:.2f},{y:.2f},{z:.3f})")
        s_rows.append("[" + ",".join(s_row) + "]")
    s_rows.reverse()
    emit(f'ax_ground_south = sheet([{",".join(s_rows)}], t=0.55, closed=false) | smooth(angle=40) | uv_project(mode="planar", axis=z, scale=0.14) | mat("ax_mat_basalt") | group("ax_ground")')
    s_rubble = []
    for _ in range(38):
        rx = rng.uniform(-22.0, 22.0)
        ry = rng.uniform(-58.0, -24.2)
        if abs(rx) < 3.0 and -42.0 < ry < -36.0:
            continue
        t_s = smoothstep(-22.0, -34.0, ry)
        rz = (ground_z(clamp(rx, -24.0, 24.0), -24.0) * (1.0 - t_s) + (-0.12 * smoothstep(-32.0, -70.0, ry)) * t_s) + 0.275
        sz = rng.uniform(0.28, 1.15)
        s_rubble.append(
            f'icosphere({sz*0.5:.2f}, subdiv=1) | scale({rng.uniform(0.85,1.35):.2f},{rng.uniform(0.8,1.25):.2f},{rng.uniform(0.45,0.78):.2f}) '
            f'| rot({rng.uniform(-20,20):.1f},{rng.uniform(-20,20):.1f},{rng.uniform(0,360):.1f}) | move({rx:.2f},{ry:.2f},{rz + sz*0.14:.2f})'
        )
    emit(f'ax_south_rubble = add([{" , ".join(s_rubble)}]) | flat() | mat("ax_mat_basalt_dark") | group("ax_rubble")')
    # Glowing vein bed strip under the flat lane edges & cracks
    emit('ax_vein_lane_n = box(24.0, 0.09, 0.04) | move(0.0, 1.85, 0.01) | mat("ax_mat_vein_strip") | group("ax_veins")')
    emit('ax_vein_lane_s = box(24.0, 0.09, 0.04) | move(0.0, -1.85, 0.01) | mat("ax_mat_vein_strip") | group("ax_veins")')

    # Thin glowing violet veins radiating outward across the plateau (avoiding lane center)
    vein_paths = [
        [(-12.0, 2.0), (-15.5, 5.5), (-18.0, 10.5), (-22.0, 14.5)],
        [(-4.5, 2.1), (-6.2, 7.0), (-5.0, 13.5), (-8.5, 20.0)],
        [(5.2, 2.1), (7.8, 6.8), (11.5, 11.2), (14.0, 18.5)],
        [(13.5, 1.5), (17.5, 4.2), (21.5, 8.0)],
        [(-13.8, -1.8), (-17.2, -5.8), (-21.0, -11.5)],
        [(12.8, -2.0), (16.2, -6.5), (19.5, -13.0)],
        [(-7.5, -4.2), (-10.2, -9.8), (-14.5, -16.2)],
        [(6.8, -4.5), (9.8, -9.5), (13.5, -15.8)],
    ]
    for vi, vp in enumerate(vein_paths):
        pts3 = []
        for vx, vy in vp:
            vz = ground_z(vx, vy) + 0.285
            pts3.append((vx, vy, vz))
        emit(f'ax_vein_{vi+1:02d} = tube({fmt_pts3(pts3)}, r=0.055) | mat("ax_mat_vein_strip") | group("ax_veins")')
    emit("")

    # Subtle stepped basalt flagstones flanking the lane (so the lane visually reads as a ceremonial path)
    emit("# --- Ceremonial Flat Lane Slabs (z=0 top surface) ---")
    slabs = []
    for sx in range(-12, 13, 3):
        slabs.append(f'box(2.75, 2.90, 0.08) | move({sx:.1f}, 0.0, 0.24)')
    emit(f'ax_lane_slabs = add([{" , ".join(slabs)}]) | uv_project(mode="box", scale=0.4) | mat("ax_mat_basalt_mid") | group("ax_ground")')
    emit("")

    # 2. Rubble in 3 sizes (large, medium, small) — clear of lane and forge camp r<6
    emit("# --- Rubble in Three Sizes (clear of lane & forge camp) ---")
    rubble_l, rubble_m, rubble_s = [], [], []
    for _ in range(180):
        rx = rng.uniform(-22.0, 22.0)
        ry = rng.uniform(-22.0, 22.0)
        if abs(rx) < 13.5 and abs(ry) < 2.6:
            continue
        if math.hypot(rx, ry + 14.0) < 6.4:
            continue
        rz = ground_z(rx, ry) + 0.275
        roll = rng.random()
        rot_x, rot_y, rot_z = rng.uniform(-18, 18), rng.uniform(-18, 18), rng.uniform(0, 360)
        if roll < 0.16:
            sz = rng.uniform(0.75, 1.35)
            rubble_l.append(f'icosphere({sz*0.5:.2f}, subdiv=1) | scale({rng.uniform(0.85,1.35):.2f},{rng.uniform(0.8,1.25):.2f},{rng.uniform(0.55,0.85):.2f}) | rot({rot_x:.1f},{rot_y:.1f},{rot_z:.1f}) | move({rx:.2f},{ry:.2f},{rz + sz*0.18:.2f})')
        elif roll < 0.48:
            sz = rng.uniform(0.32, 0.58)
            rubble_m.append(f'box({sz:.2f},{sz*rng.uniform(0.7,1.2):.2f},{sz*rng.uniform(0.5,0.85):.2f}) | rot({rot_x:.1f},{rot_y:.1f},{rot_z:.1f}) | move({rx:.2f},{ry:.2f},{rz + sz*0.16:.2f})')
        else:
            sz = rng.uniform(0.14, 0.24)
            rubble_s.append(f'icosphere({sz*0.5:.2f}, subdiv=0) | scale(1.2,0.9,0.65) | rot(0,0,{rot_z:.1f}) | move({rx:.2f},{ry:.2f},{rz + sz*0.12:.2f})')
    if rubble_l:
        emit(f'ax_rubble_large = add([{" , ".join(rubble_l)}]) | flat() | mat("ax_mat_basalt_dark") | group("ax_rubble")')
    if rubble_m:
        emit(f'ax_rubble_med = add([{" , ".join(rubble_m)}]) | flat() | mat("ax_mat_basalt_mid") | group("ax_rubble")')
    if rubble_s:
        emit(f'ax_rubble_small = add([{" , ".join(rubble_s)}]) | flat() | mat("ax_mat_basalt_dark") | group("ax_rubble")')
    emit("")

    # 3. Crystal Shards (foreground & mid flanking plateau)
    emit("# --- Violet Crystal Shards ---")
    crystals_a, crystals_b = [], []
    crystal_clusters = [
        (-16.5, 4.5, 2.2), (-14.2, -3.5, 1.8), (15.8, 5.2, 2.6), (14.5, -4.0, 1.9),
        (-9.5, 12.5, 2.5), (10.5, 14.0, 2.9), (-20.0, 15.0, 3.4), (19.5, 16.0, 3.2),
        (-18.5, -14.0, 2.8), (17.5, -13.5, 2.6), (-3.5, 18.5, 2.1), (4.2, 20.0, 2.4),
        (-12.2, 8.2, 1.4), (12.0, 8.6, 1.5),
    ]
    for ci, (cx, cy, ch) in enumerate(crystal_clusters):
        cz = ground_z(cx, cy) + 0.27
        for k in range(3):
            ox = rng.uniform(-0.85, 0.85)
            oy = rng.uniform(-0.85, 0.85)
            h = ch * rng.uniform(0.55, 1.15)
            r = h * rng.uniform(0.16, 0.24)
            tx, ty = rng.uniform(-22, 22), rng.uniform(-22, 22)
            tz = rng.uniform(0, 360)
            expr = f'cone({r:.2f}, {r*0.18:.2f}, {h:.2f}, segs=6) | rot({tx:.1f},{ty:.1f},{tz:.1f}) | move({cx+ox:.2f},{cy+oy:.2f},{cz + h*0.36:.2f})'
            if (ci + k) % 2 == 0:
                crystals_a.append(expr)
            else:
                crystals_b.append(expr)
    emit(f'ax_crystals_a = add([{" , ".join(crystals_a)}]) | flat() | mat("ax_mat_crystal") | group("ax_crystals")')
    emit(f'ax_crystals_b = add([{" , ".join(crystals_b)}]) | flat() | mat("ax_mat_crystal_pale") | group("ax_crystals")')
    emit("")

    # 4. Middle Layer (25-60 m): Three Broken Crystal Bridges with snapped ends & hanging pieces
    emit("# --- Middle: Three Broken Crystal Bridges (25-60 m) ---")
    def emit_broken_bridge(name: str, cx: float, cy: float, cz: float, span: float, yaw: float, tilt: float) -> None:
        rad = math.radians(yaw)
        co, si = math.cos(rad), math.sin(rad)
        def loc(lx: float, ly: float, lz: float) -> Tuple[float, float, float]:
            return (cx + lx * co - ly * si, cy + lx * si + ly * co, cz + lz)
        # Left snapped half & right snapped half with dramatic gap in the middle
        hl = span * 0.38
        gx = span * 0.14
        # Decks
        p1 = loc(-gx - hl * 0.5, 0.0, 0.0)
        p2 = loc( gx + hl * 0.5, 0.0, -0.8)
        emit(f'{name}_deck_l = box({hl:.2f}, 4.8, 1.35) | rot(0,{tilt:.1f},{yaw:.1f}) | move({p1[0]:.2f},{p1[1]:.2f},{p1[2]:.2f}) | mat("ax_mat_basalt_mid") | group("ax_bridges")')
        emit(f'{name}_deck_r = box({hl:.2f}, 4.8, 1.35) | rot(0,{-tilt*1.3:.1f},{yaw:.1f}) | move({p2[0]:.2f},{p2[1]:.2f},{p2[2]:.2f}) | mat("ax_mat_basalt_mid") | group("ax_bridges")')
        # Crystal spine edge strips
        vp1 = loc(-gx - hl * 0.5, -2.35, 0.25)
        vp2 = loc( gx + hl * 0.5, -2.35, -0.55)
        emit(f'{name}_vein_l = box({hl*0.95:.2f}, 0.24, 0.36) | rot(0,{tilt:.1f},{yaw:.1f}) | move({vp1[0]:.2f},{vp1[1]:.2f},{vp1[2]:.2f}) | mat("ax_mat_vein_strip") | group("ax_bridges")')
        emit(f'{name}_vein_r = box({hl*0.95:.2f}, 0.24, 0.36) | rot(0,{-tilt*1.3:.1f},{yaw:.1f}) | move({vp2[0]:.2f},{vp2[1]:.2f},{vp2[2]:.2f}) | mat("ax_mat_vein_strip") | group("ax_bridges")')
        # Snapped piers plunging down into the mist
        pl1 = loc(-gx - hl * 0.65, 0.0, -10.5)
        pl2 = loc( gx + hl * 0.65, 0.0, -11.5)
        emit(f'{name}_pier_l = box(2.8, 4.4, 21.0) | rot(0,{tilt*0.2:.1f},{yaw:.1f}) | move({pl1[0]:.2f},{pl1[1]:.2f},{pl1[2]:.2f}) | mat("ax_mat_dist_1") | group("ax_bridges")')
        emit(f'{name}_pier_r = box(2.8, 4.4, 21.0) | rot(0,{-tilt*0.3:.1f},{yaw:.1f}) | move({pl2[0]:.2f},{pl2[1]:.2f},{pl2[2]:.2f}) | mat("ax_mat_dist_1") | group("ax_bridges")')
        # Hanging snapped pieces & crystal shards suspended in the break
        hang = []
        for hi in range(5):
            hx = -gx * 0.9 + hi * gx * 0.45 + rng.uniform(-0.8, 0.8)
            hy = rng.uniform(-1.8, 1.8)
            hz = -1.2 - rng.uniform(0.6, 3.8)
            hp = loc(hx, hy, hz)
            sz = rng.uniform(0.9, 2.2)
            hang.append(f'box({sz:.2f},{sz*0.75:.2f},{sz*0.55:.2f}) | rot({rng.uniform(-25,25):.1f},{rng.uniform(-35,35):.1f},{yaw+rng.uniform(-20,20):.1f}) | move({hp[0]:.2f},{hp[1]:.2f},{hp[2]:.2f})')
        emit(f'{name}_hang = add([{" , ".join(hang)}]) | flat() | mat("ax_mat_basalt_dark") | group("ax_bridges")')
        cryst = []
        for ci in range(4):
            cx_l = (-gx - 0.8) if ci < 2 else (gx + 0.8)
            cp = loc(cx_l + rng.uniform(-1.5, 1.5), rng.uniform(-2.0, 2.0), rng.uniform(-2.2, 1.8))
            cryst.append(f'cone(0.65, 0.12, {rng.uniform(3.2,5.6):.2f}, segs=6) | rot({rng.uniform(-30,30):.1f},{rng.uniform(-28,28):.1f},0) | move({cp[0]:.2f},{cp[1]:.2f},{cp[2]:.2f})')
        emit(f'{name}_crystals = add([{" , ".join(cryst)}]) | flat() | mat("ax_mat_crystal") | group("ax_bridges")')

    emit_broken_bridge("ax_bridge_1", -15.0, 32.0, 4.5, 22.0, 22.0, 6.0)
    emit_broken_bridge("ax_bridge_2",  16.5, 42.0, 7.5, 24.0, -18.0, -7.0)
    emit_broken_bridge("ax_bridge_3",  -1.5, 56.0, 12.0, 30.0, 5.0, 5.0)
    emit("")

    # 5. Far Layer (90-160 m): Axia's Castle in 3 Depths (leaning towers, broken arches, split great dome, lit windows)
    emit("# --- Far: Ruined Axia Castle (90-160 m, 3 depth layers) ---")

    # Depth 1 (95-110 m): Outer broken curtain wall, twin gatehouse arches, colonnade
    d1_parts = []
    for x_p in [-36, -24, -12, 12, 24, 36]:
        h_p = rng.uniform(16.0, 26.0)
        d1_parts.append(f'box(4.8, 4.2, {h_p:.1f}) | rot(0,{rng.uniform(-6,6):.1f},0) | move({x_p}, 98.0, {h_p*0.5 - 6.0:.1f})')
    # Broken connecting arches
    for ax in [-30, -18, 18, 30]:
        d1_parts.append(f'box(10.5, 3.2, 3.2) | rot(0,{rng.uniform(-8,8):.1f},0) | move({ax}, 98.0, {rng.uniform(10.0, 15.0):.1f})')
    # Central broken triumphal arch
    d1_parts.append('box(6.5, 5.5, 30.0) | rot(0, -4.0, 0) | move(-9.5, 102.0, 9.0)')
    d1_parts.append('box(6.5, 5.5, 27.0) | rot(0, 6.5, 0) | move(9.5, 102.0, 7.5)')
    d1_parts.append('box(15.0, 4.8, 4.2) | rot(0, -5.0, 0) | move(-2.0, 102.0, 22.5)')
    emit(f'ax_castle_d1 = add([{" , ".join(d1_parts)}]) | mat("ax_mat_dist_1") | group("ax_castle")')

    # Broken rock ridges in front of lower castle base (y=72..92) to hide flat bottom edges
    emit("# --- Broken Rock Ridges Hiding Lower Castle Base ---")
    ridge_parts = []
    for ri in range(18):
        rx = -58.0 + ri * 6.8 + rng.uniform(-1.8, 1.8)
        ry = rng.uniform(76.0, 92.0)
        rh = rng.uniform(10.0, 22.0)
        rw = rng.uniform(8.5, 15.0)
        rd = rng.uniform(5.5, 10.5)
        ridge_parts.append(
            f'icosphere({rw*0.5:.2f}, subdiv=1) | scale(1.25,{rd/rw:.2f},{rh/rw:.2f}) '
            f'| rot({rng.uniform(-10,10):.1f},{rng.uniform(-14,14):.1f},{rng.uniform(0,360):.1f}) '
            f'| move({rx:.1f},{ry:.1f},{rh*0.18 - 4.0:.1f})'
        )
    emit(f'ax_castle_ridges = add([{" , ".join(ridge_parts)}]) | flat() | mat("ax_mat_basalt_dark") | group("ax_castle")')

    # Depth 2 (116-136 m): Leaning fluted towers, buttresses, skywalks + 60 lit/dark windows + 34 cracks/missing bits
    towers = [
        (-40.0, 122.0, 56.0, 4.4, -7.5),
        (-21.0, 128.0, 68.0, 5.2, 5.5),
        (18.0, 125.0, 62.0, 4.8, -9.0),
        (38.0, 120.0, 50.0, 4.2, 6.0),
        (0.0, 134.0, 44.0, 6.0, 2.5),
    ]
    d2_parts = []
    wins_lit = []
    wins_dark = []
    cracks = []
    for ti, (tx, ty, th, tr, tlean) in enumerate(towers):
        # Tapered shaft + stepped crown collar + pinnacle spire + buttress ribs
        d2_parts.append(f'cone({tr:.2f}, {tr*0.58:.2f}, {th:.1f}, segs=8) | rot(0,{tlean:.1f},0) | move({tx:.1f},{ty:.1f},{th*0.5 - 8.0:.1f})')
        d2_parts.append(f'cyl({tr*0.88:.2f}, 4.5, segs=8) | rot(0,{tlean:.1f},0) | move({tx + math.sin(math.radians(tlean))*th*0.32:.1f},{ty:.1f},{th*0.76 - 8.0:.1f})')
        d2_parts.append(f'cone({tr*0.42:.2f}, 0.4, 16.0, segs=6) | rot(0,{tlean:.1f},0) | move({tx + math.sin(math.radians(tlean))*th*0.52:.1f},{ty:.1f},{th + 0.0 - 1.5:.1f})')
        # Broken jagged parapet blocks / missing wall bits around tower crowns
        for bi in range(4):
            ba = rng.uniform(-75.0, 75.0)
            bh = rng.uniform(2.2, 5.5)
            bx = tx + math.sin(math.radians(tlean)) * th * 0.30 + math.sin(math.radians(ba)) * tr * 0.72
            by = ty - math.cos(math.radians(ba)) * tr * 0.72
            d2_parts.append(f'box({rng.uniform(1.1,2.2):.2f},{rng.uniform(0.9,1.8):.2f},{bh:.2f}) | rot({rng.uniform(-12,12):.1f},{tlean+rng.uniform(-14,14):.1f},{ba:.1f}) | move({bx:.1f},{by:.1f},{th*0.76 - 6.0 + bh*0.4:.1f})')
        # 12 small lit or dark windows per tower (5 * 12 = 60 windows) in varied sizes
        for wi in range(12):
            wf = rng.uniform(0.20, 0.80)
            wz = th * wf
            wa = rng.uniform(-48.0, 48.0)
            r_here = tr * (1.0 - 0.42 * wf)
            wx = tx + math.sin(math.radians(tlean)) * (wz - th * 0.5) + math.sin(math.radians(wa)) * (r_here + 0.15)
            wy = ty - math.cos(math.radians(wa)) * (r_here + 0.15)
            ww = rng.uniform(0.55, 1.35)
            wh = rng.uniform(1.10, 3.10)
            w_expr = f'box({ww:.2f}, 0.55, {wh:.2f}) | rot(0,{tlean:.1f},{-wa:.1f}) | move({wx:.1f},{wy:.1f},{wz - 7.0:.1f})'
            if rng.random() < 0.42:
                wins_lit.append(w_expr)
            else:
                wins_dark.append(w_expr)
        # 5 diagonal cracks / chipped stone fissures per tower (25 on towers)
        for ci in range(5):
            wf = rng.uniform(0.18, 0.78)
            wz = th * wf - 7.0
            wa = rng.uniform(-55.0, 55.0)
            r_here = tr * (1.0 - 0.42 * wf)
            cx = tx + math.sin(math.radians(tlean)) * (th * wf - th * 0.5) + math.sin(math.radians(wa)) * (r_here + 0.08)
            cy = ty - math.cos(math.radians(wa)) * (r_here + 0.08)
            cracks.append(f'box({rng.uniform(0.35,0.85):.2f}, 0.65, {rng.uniform(2.8,7.2):.2f}) | rot({rng.uniform(-22,22):.1f},{tlean+rng.uniform(-28,28):.1f},{-wa:.1f}) | move({cx:.1f},{cy:.1f},{wz:.1f})')
    # 9 more cracks / broken chunks across outer curtain wall
    for _ in range(9):
        cx = rng.uniform(-37.0, 37.0)
        cz = rng.uniform(2.0, 20.0)
        cracks.append(f'box({rng.uniform(0.45,1.4):.2f}, 1.2, {rng.uniform(3.2,8.5):.2f}) | rot(0,{rng.uniform(-32,32):.1f},0) | move({cx:.1f}, 96.2, {cz:.1f})')
    # Skywalk bridge stub between towers
    d2_parts.append('box(20.0, 3.5, 2.8) | rot(0, -10.0, 0) | move(-30.0, 125.0, 26.0)')
    d2_parts.append('box(18.0, 3.5, 2.8) | rot(0, 12.0, 0) | move(28.0, 122.0, 22.0)')
    emit(f'ax_castle_d2 = add([{" , ".join(d2_parts)}]) | mat("ax_mat_dist_2") | group("ax_castle")')
    emit(f'ax_castle_cracks = add([{" , ".join(cracks)}]) | mat("ax_mat_basalt_dark") | group("ax_castle")')
    emit(f'ax_castle_wins = add([{" , ".join(wins_lit)}]) | mat("ax_mat_spire_win") | group("ax_castle")')
    emit(f'ax_castle_wins_dark = add([{" , ".join(wins_dark)}]) | mat("ax_mat_win_dark") | group("ax_castle")')

    # Depth 3 (142-158 m): SPLIT GREAT DOME (two parted hemisphere halves with glowing violet core)
    emit('ax_castle_dome_base = cyl(24.0, 28.0, segs=16) | move(0.0, 150.0, 6.0) | mat("ax_mat_dist_3") | group("ax_castle")')
    emit('ax_castle_dome_l = sphere(21.0, segs=18, rings=10) | scale(0.55, 0.95, 1.05) | rot(0, -11.0, 0) | move(-12.5, 150.0, 28.0) | mat("ax_mat_dist_3") | group("ax_castle")')
    emit('ax_castle_dome_r = sphere(21.0, segs=18, rings=10) | scale(0.52, 0.95, 1.02) | rot(0, 14.0, 0) | move(13.2, 150.0, 27.5) | mat("ax_mat_dist_3") | group("ax_castle")')
    emit('ax_castle_dome_core = cyl(4.2, 46.0, segs=12) | move(0.2, 148.0, 30.0) | mat("ax_mat_dome_core") | group("ax_castle")')
    emit('ax_castle_grand_spire = cone(5.2, 0.6, 52.0, segs=8) | rot(0, 3.0, 0) | move(0.5, 156.0, 62.0) | mat("ax_mat_dist_3") | group("ax_castle")')
    emit('ax_castle_flank_l = cone(4.5, 0.5, 74.0, segs=8) | rot(0, -5.0, 0) | move(-52.0, 146.0, 28.0) | mat("ax_mat_dist_3") | group("ax_castle")')
    emit('ax_castle_flank_r = cone(4.8, 0.5, 78.0, segs=8) | rot(0, 4.5, 0) | move(52.0, 146.0, 30.0) | mat("ax_mat_dist_3") | group("ax_castle")')

    return "\n".join(lines) + "\n"


def build_forge_sculta() -> str:
    lines: List[str] = []

    def emit(s: str = "") -> None:
        lines.append(s)

    # Camp centred at (0, -14, 0), ground top surface on plateau sheet is ~0.275
    fx, fy, fz = 0.0, -14.0, 0.275
    emit("# AXIA FORGE CAMP - Episode 2 (generated by build_axia.py)")
    emit("# Centred at (0,-14,0). Clear 3 m+ circle (r >= 2.0 m) in centre for the forge prop. All names ax_*")
    emit('units("m")')
    emit("")
    emit_materials(emit)

    # Half-circle broken wall along north/back arc (y > -14) wrapping behind forge when seen from south
    emit("# --- Half-Circle Broken Basalt Wall (r=4.9 m, leaves central 3 m+ circle open) ---")
    wall_blocks = []
    angles = [-155, -135, -115, -95, -75, -55, -35, -15, 5, 25]  # Wait: angle 0=+X, 90=+Y
    angles = [20, 40, 60, 80, 100, 120, 140, 160]
    heights = [1.45, 2.15, 2.55, 1.95, 2.65, 2.30, 1.80, 1.30]
    for ang, h in zip(angles, heights):
        rad = math.radians(ang)
        wx = fx + 4.9 * math.cos(rad)
        wy = fy + 4.9 * math.sin(rad)
        wall_blocks.append(f'box(1.75, 0.65, {h:.2f}) | rot(0,0,{ang-90:.1f}) | move({wx:.2f},{wy:.2f},{fz + h*0.5 - 0.05:.2f})')
    emit(f'ax_forge_wall = add([{" , ".join(wall_blocks)}]) | mat("ax_mat_basalt_mid") | group("ax_forge")')

    # Crystal lanterns on posts around perimeter (4 posts)
    emit("# --- Crystal Lanterns ---")
    lantern_spots = [(-3.8, -11.6), (3.8, -11.6), (-4.4, -15.8), (4.4, -15.8)]
    for i, (lx, ly) in enumerate(lantern_spots):
        emit(f'ax_lantern_post_{i+1} = cyl(0.06, 2.25, segs=8) | move({lx:.2f},{ly:.2f},{fz + 1.12:.2f}) | mat("ax_mat_metal") | group("ax_forge")')
        emit(f'ax_lantern_arm_{i+1} = box(0.45, 0.06, 0.06) | move({lx * 0.92:.2f},{ly:.2f},{fz + 2.20:.2f}) | mat("ax_mat_metal") | group("ax_forge")')
        lmat = "ax_mat_lantern" if i < 2 else "ax_mat_lantern_v"
        emit(f'ax_lantern_glow_{i+1} = cone(0.18, 0.04, 0.38, segs=6) | rot(180,0,0) | move({lx * 0.86:.2f},{ly:.2f},{fz + 2.02:.2f}) | mat("{lmat}") | group("ax_forge")')

    # Hanging cloths (draped banners clearly in front of the broken wall)
    emit("# --- Hanging Cloths ---")
    for i, (bx, by, rotz, cmat) in enumerate([
        (-2.6, -10.4, 24.0, "ax_mat_cloth"),
        (2.6, -10.4, -24.0, "ax_mat_cloth_b"),
        (0.0, -9.85, 0.0, "ax_mat_cloth"),
    ]):
        emit(f'ax_cloth_pole_{i+1} = cyl(0.045, 3.15, segs=8) | move({bx:.2f},{by:.2f},{fz + 1.57:.2f}) | mat("ax_mat_crate") | group("ax_forge")')
        emit(f'ax_cloth_bar_{i+1} = cyl(0.03, 1.35, segs=8, axis=x) | rot(0,0,{rotz:.1f}) | move({bx:.2f},{by:.2f},{fz + 2.95:.2f}) | mat("ax_mat_crate") | group("ax_forge")')
        emit(f'ax_cloth_{i+1} = box(1.12, 0.04, 1.90) | rot(6,0,{rotz:.1f}) | move({bx:.2f},{by - 0.10:.2f},{fz + 1.98:.2f}) | mat("{cmat}") | group("ax_forge")')

    # Supply crates stacked outside the clear circle
    emit("# --- Supply Crates ---")
    crates = [
        (-3.6, -13.8, 0.82, 0.72, 0.65, 14.0),
        (-3.5, -14.7, 0.68, 0.68, 0.60, -8.0),
        (-3.6, -13.9, 0.56, 0.54, 0.48, 28.0),  # stacked on first
        (3.5, -14.2, 0.85, 0.70, 0.68, -18.0),
        (3.7, -13.4, 0.62, 0.62, 0.52, 10.0),
    ]
    for i, (cx, cy, w, d, h, rz) in enumerate(crates):
        zc = fz + (0.65 + h * 0.5 if i == 2 else h * 0.5)
        emit(f'ax_crate_{i+1} = box({w:.2f},{d:.2f},{h:.2f}) | rot(0,0,{rz:.1f}) | move({cx:.2f},{cy:.2f},{zc:.2f}) | mat("ax_mat_crate") | group("ax_forge")')

    # Weapon rack (east-back of forge camp)
    emit("# --- Weapon Rack ---")
    rx, ry = 3.2, -11.4
    emit(f'ax_wrack_l = box(0.08, 0.55, 1.45) | rot(0,0,-32) | move({rx-0.55:.2f},{ry-0.32:.2f},{fz+0.72:.2f}) | mat("ax_mat_crate") | group("ax_forge")')
    emit(f'ax_wrack_r = box(0.08, 0.55, 1.45) | rot(0,0,-32) | move({rx+0.55:.2f},{ry+0.32:.2f},{fz+0.72:.2f}) | mat("ax_mat_crate") | group("ax_forge")')
    emit(f'ax_wrack_bar = box(1.55, 0.10, 0.08) | rot(0,0,-32) | move({rx:.2f},{ry:.2f},{fz+1.10:.2f}) | mat("ax_mat_crate") | group("ax_forge")')
    for wi in range(4):
        ox = -0.45 + wi * 0.30
        wx = rx + ox * math.cos(math.radians(-32))
        wy = ry + ox * math.sin(math.radians(-32))
        emit(f'ax_spear_{wi+1} = cyl(0.022, 1.95, segs=8) | rot(10,0,-32) | move({wx:.2f},{wy:.2f},{fz+0.98:.2f}) | mat("ax_mat_metal") | group("ax_forge")')

    # Low seats around the front/sides of the clear circle (r ~ 3.1 m)
    emit("# --- Low Seats ---")
    seats = [
        (-2.3, -16.1, 35.0),
        (2.3, -16.1, -35.0),
        (-2.9, -12.1, -48.0),
    ]
    for i, (sx, sy, srot) in enumerate(seats):
        emit(f'ax_seat_{i+1} = box(1.35, 0.46, 0.44) | rot(0,0,{srot:.1f}) | move({sx:.2f},{sy:.2f},{fz+0.22:.2f}) | mat("ax_mat_basalt_dark") | group("ax_forge")')

    return "\n".join(lines) + "\n"


def build_lights() -> Tuple[str, str]:
    axia_light = """# RUINED AXIA - Lighting & Post (axia_light.sculta)
# Violet storm key, cool-white soft fill so faces stay clearly readable, pale rim.

# Violet storm key sun from high side-front
sun(name="ax_key_storm", dir=(0.35, -0.58, -0.73), color=(0.76, 0.62, 1.0), intensity=3.4)

# Cool-white soft fill so actors & basalt textures read clearly (no black crush or hotspot)
spot(name="ax_fill_cool", at=(-14.0, -32.0, 22.0), target=(0.0, 2.0, 1.5), angle=88, inner=52, color=(0.78, 0.86, 1.0), intensity=2400)
spot(name="ax_fill_front", at=(12.0, -30.0, 16.0), target=(0.0, 0.0, 1.2), angle=86, inner=50, color=(0.82, 0.84, 0.98), intensity=1500)

# Pale violet-white rim behind the lane & bridges (softened to avoid white specular hotspot)
spot(name="ax_rim_pale", at=(0.0, 32.0, 18.0), target=(0.0, 0.0, 1.4), angle=82, inner=48, color=(0.80, 0.74, 1.0), intensity=1350)

# Gentle illumination on the far castle silhouette
spot(name="ax_castle_glow", at=(-18.0, 68.0, 56.0), target=(0.0, 134.0, 24.0), angle=84, inner=50, color=(0.72, 0.56, 1.0), intensity=24000)

post(exposure=1.02, tonemap="aces", bloom=0, vignette=0.10, grain=0, ao=0.35, ao_radius=0.55)
"""

    forge_light = """# AXIA FORGE CAMP - Lighting & Post (forge_light.sculta)
# Warm orange pool from the forge centre (0,-14) plus violet rim & subtle cool fill.

# Warm orange forge fire pool at camp centre
light(name="ax_forge_fire", at=(0.0, -14.0, 1.65), color=(1.0, 0.52, 0.16), intensity=65)
spot(name="ax_forge_pool", at=(0.0, -14.0, 5.4), target=(0.0, -14.0, 0.2), angle=80, inner=44, color=(1.0, 0.58, 0.22), intensity=95)

# Violet storm rim from behind the camp wall
spot(name="ax_forge_rim", at=(-6.0, -4.0, 8.5), target=(0.0, -14.0, 1.4), angle=74, inner=40, color=(0.68, 0.46, 1.0), intensity=520)

# Soft cool fill from camera side so faces & crates stay clearly readable
spot(name="ax_forge_fill", at=(7.0, -24.0, 5.2), target=(0.0, -14.0, 1.1), angle=82, inner=48, color=(0.76, 0.84, 1.0), intensity=420)

post(exposure=1.02, tonemap="aces", bloom=0, vignette=0.10, grain=0, ao=0.35, ao_radius=0.45)
"""
    return axia_light, forge_light


def build_previews() -> None:
    files = {
        "preview_axia_wide.sculta": """# Preview 1: axia_wide (eye 6,-20,7 to 0,10,3, fov 60)
include "axia.sculta"
include "axia_light.sculta"

camera(eye=(6.0, -20.0, 7.0), target=(0.0, 10.0, 3.0), fov=60, near=0.1, far=260)
""",
        "preview_axia_lane.sculta": """# Preview 2: axia_lane (side view of full lane with 1.80m father at -11 & 1.68m daughter at +11)
include "axia.sculta"
include "axia_light.sculta"

mat_def("ax_mat_standin_m", color=(0.66, 0.72, 0.82), metallic=0.0, roughness=0.58)
mat_def("ax_mat_standin_f", color=(0.86, 0.68, 0.74), metallic=0.0, roughness=0.58)
_ax_f_body = cyl(0.22, 1.36, segs=18) | move(-11.0, 0.0, 0.28 + 0.90) | smooth(angle=65)
_ax_f_bot  = sphere(0.22, segs=18, rings=9) | move(-11.0, 0.0, 0.28 + 0.22) | smooth(angle=180)
_ax_f_top  = sphere(0.22, segs=18, rings=9) | move(-11.0, 0.0, 0.28 + 1.58) | smooth(angle=180)
ax_standin_father = add([_ax_f_body, _ax_f_bot, _ax_f_top]) | mat("ax_mat_standin_m")

_ax_d_body = cyl(0.20, 1.28, segs=18) | move(11.0, 0.0, 0.28 + 0.84) | smooth(angle=65)
_ax_d_bot  = sphere(0.20, segs=18, rings=9) | move(11.0, 0.0, 0.28 + 0.20) | smooth(angle=180)
_ax_d_top  = sphere(0.20, segs=18, rings=9) | move(11.0, 0.0, 0.28 + 1.48) | smooth(angle=180)
ax_standin_daughter = add([_ax_d_body, _ax_d_bot, _ax_d_top]) | mat("ax_mat_standin_f")

camera(eye=(0.0, -39.0, 4.2), target=(0.0, 0.0, 1.2), fov=62, near=0.1, far=260)
""",
        "preview_axia_forge.sculta": """# Preview 3: axia_forge (forge camp with warm orange pool + violet rim)
include "axia.sculta"
include "axia_forge.sculta"
include "forge_light.sculta"

camera(eye=(0.0, -24.5, 4.2), target=(0.0, -13.5, 1.4), fov=58, near=0.1, far=260)
""",
    }
    for name, content in files.items():
        (OUT_DIR / name).write_text(content, encoding="utf-8")


def main() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    PREVIEWS_DIR.mkdir(parents=True, exist_ok=True)
    (OUT_DIR / "axia.sculta").write_text(build_axia_sculta(), encoding="utf-8")
    (OUT_DIR / "axia_forge.sculta").write_text(build_forge_sculta(), encoding="utf-8")
    ax_l, fg_l = build_lights()
    (OUT_DIR / "axia_light.sculta").write_text(ax_l, encoding="utf-8")
    (OUT_DIR / "forge_light.sculta").write_text(fg_l, encoding="utf-8")
    build_previews()
    print(f"Generated axia.sculta, axia_forge.sculta, lights & 3 previews in {OUT_DIR}")
    for px, py in [(-11.0, 0.0), (0.0, 0.0), (11.0, 0.0)]:
        print(f"GROUND ({px:.1f},{py:.1f}): terrain_z={ground_z(px, py):.3f}, slab_top=0.280")


if __name__ == "__main__":
    main()
