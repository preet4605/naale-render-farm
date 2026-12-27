#!/usr/bin/env python3
"""Deterministic generator for Episode 3 Kang's Cellar (Sculta 0.4.8-dev).

Generates ONLY inside ep03/assets/cellar/:
  - cellar.sculta      (cl_*: r=9m clock-dial fight disc at z=0.000, r=9..14 broken ring w/ gaps,
                        +X pipe mouth w/ dark tunnel & weak red glow, pit wall up to z=40 w/ clockwork)
  - cellar_far.sculta  (cl_*: 3 enormous gears behind +Y/+X, hanging chains, z=60 opening)
  - light_cold.sculta  (cl_*: calm confrontation lighting + depth haze)
  - light_fight.sculta (cl_*: stronger contrast fight lighting + cyan rims + warm ember)
  - dome.sculta        (dm_*: Kamala's 3.0m hard-light dome, z>=0, 60..90 curved crystal facets)

Reuses utilities and basalt material/textures from ep02/assets/crater/build_crater.py.
"""

from __future__ import annotations

import math
import random
import sys
from pathlib import Path
from typing import Dict, List, Tuple

OUT_DIR = Path(__file__).resolve().parent
ROOT_DIR = OUT_DIR.parents[2]
CRATER_DIR = ROOT_DIR / "ep02" / "assets" / "crater"

if str(CRATER_DIR) not in sys.path:
    sys.path.insert(0, str(CRATER_DIR))

# Reuse pure helper functions from ep02/assets/crater/build_crater.py (no import side effects).
from build_crater import clamp, fmt_pts2, fmt_pts3, smoothstep  # noqa: E402

# --- Deterministic seeds & shared spatial constants (metres, Z-up) ---
SEED_CELLAR = 20260311
SEED_FAR = 20260312
FIGHT_RADIUS = 9.0
FLOOR_Z = 0.0
FLOOR_TOL = 0.002  # 2 mm max deviation inside r <= 9.0 m

# Gaps in the r=9..14 m broken perimeter ring
CABLE_GAP_ANGLE_DEG = 90.0       # +Y (Kang's side, >= 5 m wide)
CABLE_GAP_HALF_WIDTH = 2.75      # clear width 5.5 m
SLOPE_GAP_ANGLE_DEG = 225.0      # -X, -Y (team slide slope, >= 4 m wide)
SLOPE_GAP_HALF_WIDTH = 2.25      # clear width 4.5 m
SLOPE_ANGLE_DEG = 30.0           # rises 30 deg from r=9.0, z=0 to r=24.6, z=9.0

# Pipe mouth on +X wall
PIPE_CENTER = (15.0, 0.0, 2.2)   # 3.2 m diameter -> lower edge at z = 0.6 m
PIPE_RADIUS = 1.6
PIPE_LENGTH = 10.0

# Far opening above Kang's pit
FAR_OPENING_CENTER = (0.0, 4.0, 60.0)
FAR_OPENING_RADIUS = 7.5

# Kamala's hard-light dome
DOME_RADIUS = 3.000
DOME_MAX_DEV = 0.030  # 30 mm max deviation from 3.000 m sphere


def slope_z(r: float) -> float:
    """Height of the 30-degree slide slope at radial distance r."""
    if r <= FIGHT_RADIUS:
        return 0.0
    return (r - FIGHT_RADIUS) * math.tan(math.radians(SLOPE_ANGLE_DEG))


def _angle_diff_deg(a: float, b: float) -> float:
    return abs((a - b + 180.0) % 360.0 - 180.0)


def in_cable_gap(x: float, y: float, margin: float = 0.0) -> bool:
    return y > 7.0 and abs(x) < (CABLE_GAP_HALF_WIDTH + margin)


def in_slope_gap(x: float, y: float, margin: float = 0.0) -> bool:
    # Local frame rotated 225 deg (unit vector along slope: (-s, -s))
    s = math.sqrt(0.5)
    along = -s * x - s * y
    perp = abs(s * x - s * y)
    return along > 7.0 and perp < (SLOPE_GAP_HALF_WIDTH + margin)


def in_pipe_approach(x: float, y: float, margin: float = 0.0) -> bool:
    return x > 7.5 and abs(y) < (PIPE_RADIUS + 0.8 + margin)


def in_any_opening(x: float, y: float, margin: float = 0.0) -> bool:
    return in_cable_gap(x, y, margin) or in_slope_gap(x, y, margin) or in_pipe_approach(x, y, margin)


def pit_wall_radius(theta: float, t_height: float) -> float:
    """Polar radius of the layered pit wall narrowing from ~24.8 m at bottom to ~18.2 m at z=40 m."""
    # Taper upwards with slight concave cavern curve
    base_r = 24.8 - 6.6 * (t_height ** 0.86)
    # Multi-octave rock lobes (adapted from crater_noise_r in build_crater.py)
    large = 1.65 * (
        0.58 * math.sin(6.0 * theta + 0.5 + 1.1 * t_height)
        + 0.42 * math.cos(5.0 * theta - 0.9 - 0.7 * t_height)
    )
    med = 0.65 * (
        0.55 * math.sin(17.0 * theta + 1.2 + 2.8 * t_height)
        + 0.45 * math.cos(13.0 * theta - 0.4 + 1.9 * t_height)
    )
    # Horizontal geological strata ledges
    strata = 0.52 * math.sin(t_height * math.pi * 8.0 + 0.7 * math.sin(3.0 * theta))
    r = base_r + large + med + strata

    # Keep the wall pushed back into a deep cavern behind +Y/+X so the enormous far gears read clearly
    ang_deg = math.degrees(theta) % 360.0
    pipe_w = smoothstep(26.0, 8.0, _angle_diff_deg(ang_deg, 0.0)) * smoothstep(0.28, 0.06, t_height)
    r += 3.8 * pipe_w

    # Keep the wall pushed back behind the slide slope (-X, -Y, z < 11 m)
    slope_w = smoothstep(24.0, 7.0, _angle_diff_deg(ang_deg, SLOPE_GAP_ANGLE_DEG)) * smoothstep(0.38, 0.14, t_height)
    r += 2.8 * slope_w

    # Keep cable gap (+Y) deep and push the upper +Y cavern back so far gears sit dramatically in front of rock
    cable_w = smoothstep(22.0, 6.0, _angle_diff_deg(ang_deg, CABLE_GAP_ANGLE_DEG)) * smoothstep(0.26, 0.08, t_height)
    r += 2.2 * cable_w
    far_recess = smoothstep(72.0, 22.0, _angle_diff_deg(ang_deg, 78.0)) * smoothstep(0.10, 0.45, t_height)
    r += 9.5 * far_recess

    return max(r, 16.5)


def clock_gear_expr(
    r_outer: float,
    thick: float,
    teeth: int,
    spokes: int = 6,
    rx: float = 0.0,
    ry: float = 0.0,
    rz: float = 0.0,
    cx: float = 0.0,
    cy: float = 0.0,
    cz: float = 0.0,
) -> str:
    """Bronze clock gear with real teeth, open ring rim, spokes and hub (from build_crater.py)."""
    r_rim_in = r_outer * 0.72
    r_rim_out = r_outer * 0.88
    r_hub = r_outer * 0.20
    parts: List[str] = []
    ro = [(r_rim_out * math.cos(2.0 * math.pi * k / teeth), r_rim_out * math.sin(2.0 * math.pi * k / teeth)) for k in range(teeth)]
    ri = [(r_rim_in * math.cos(2.0 * math.pi * k / teeth), r_rim_in * math.sin(2.0 * math.pi * k / teeth)) for k in range(teeth)]
    parts.append(f'extrude2d({fmt_pts2(ro)}, {-thick*0.5:.3f}, {thick*0.5:.3f}, holes=[{fmt_pts2(ri)}])')
    parts.append(f'cyl({r_hub:.3f}, {thick*1.32:.3f}, segs=12)')
    for sp in range(spokes):
        sa = sp * (180.0 / (spokes * 0.5))
        if sp < spokes // 2:
            parts.append(f'box({r_outer*1.48:.3f}, {r_outer*0.095:.3f}, {thick*0.68:.3f}) | rot(0,0,{sa:.1f})')
    if spokes % 2 == 1:
        for sp in range(spokes):
            sa = sp * (360.0 / spokes)
            rad = math.radians(sa)
            parts.append(f'box({r_outer*0.72:.3f}, {r_outer*0.09:.3f}, {thick*0.68:.3f}) | rot(0,0,{sa:.1f}) | move({r_outer*0.42*math.cos(rad):.3f},{r_outer*0.42*math.sin(rad):.3f},0)')
    for k in range(teeth):
        a = k * 360.0 / teeth
        ar = math.radians(a)
        tx = r_outer * 0.94 * math.cos(ar)
        ty = r_outer * 0.94 * math.sin(ar)
        parts.append(f'box({r_outer*0.16:.3f}, {r_outer*0.11:.3f}, {thick*0.86:.3f}) | rot(0,0,{a:.1f}) | move({tx:.3f},{ty:.3f},0.0)')
    return f'add([{",".join(parts)}]) | rot({rx:.1f},{ry:.1f},{rz:.1f}) | move({cx:.2f},{cy:.2f},{cz:.2f})'


def floor_height_at(x: float, y: float) -> float:
    """Analytical walking surface height for the 9 m fight disc (ring grooves at -0.010 m)."""
    r = math.hypot(x, y)
    if r > FIGHT_RADIUS:
        return -0.02
    # 2.5 cm wide, 1.0 cm deep recessed circular clock-dial grooves
    for r_g in (1.9625, 4.1125, 6.4625, 8.8125):
        if abs(r - r_g) < 0.0125:
            return -0.010
    return 0.000


def build_cellar_sculta() -> Tuple[str, Dict[str, object]]:
    rng = random.Random(SEED_CELLAR)
    lines: List[str] = []
    meta: Dict[str, object] = {
        "fight_radius": FIGHT_RADIUS,
        "floor_z": FLOOR_Z,
        "pipe_center": PIPE_CENTER,
        "pipe_radius": PIPE_RADIUS,
        "cable_gap_width": CABLE_GAP_HALF_WIDTH * 2.0,
        "slope_gap_width": SLOPE_GAP_HALF_WIDTH * 2.0,
        "floor_inlays_max_z": 0.001,
        "ring_objects": [],
    }

    def emit(s: str = "") -> None:
        lines.append(s)

    emit("# KANG'S CELLAR - Episode 3 (generated by build_cellar.py)")
    emit("# Fight disc: r=9.0 m around (0,0,0), exact walking surface z=0.000 (tol 2 mm).")
    emit("# Gaps: +Y cable gap (~5.5 m wide), -X/-Y 30-deg slide slope (~4.5 m wide).")
    emit("# Pipe mouth: +X at (15.0,0.0,2.2), diam 3.2 m (lower edge z=0.6 m), dark interior + weak red glow.")
    emit("# All parts and materials prefixed cl_*")
    emit('units("m")')
    emit("")
    emit("# --- Materials (cl_*, reusing ep02 cr_basalt_*.png textures) ---")
    emit('mat_def("cl_mat_basalt_floor", color=(0.12,0.135,0.165), metallic=0.05, roughness=0.72, base_color_tex="cr_basalt_col.png", normal_tex="cr_basalt_nrm.png", normal_scale=0.80, orm_tex="cr_basalt_orm.png")')
    emit('mat_def("cl_mat_basalt_rock", color=(0.095,0.105,0.14), metallic=0.04, roughness=0.86, base_color_tex="cr_basalt_col.png", normal_tex="cr_basalt_nrm.png", normal_scale=0.92, orm_tex="cr_basalt_orm.png")')
    emit('mat_def("cl_mat_basalt_dark", color=(0.065,0.075,0.105), metallic=0.04, roughness=0.88, normal_tex="cr_basalt_nrm.png", normal_scale=0.78)')
    emit('mat_def("cl_mat_groove", color=(0.022,0.026,0.036), metallic=0.0, roughness=0.95)')
    emit('mat_def("cl_mat_bronze", color=(0.38,0.29,0.17), metallic=0.72, roughness=0.44, noise_scale=0.42, noise_seed=41, noise_color=0.14)')
    emit('mat_def("cl_mat_bronze_inlay", color=(0.44,0.34,0.20), metallic=0.68, roughness=0.42)')
    emit('mat_def("cl_mat_bronze_dark", color=(0.24,0.19,0.12), metallic=0.65, roughness=0.54)')
    emit('mat_def("cl_mat_pipe_dark", color=(0.015,0.012,0.016), metallic=0.08, roughness=0.92)')
    emit('mat_def("cl_mat_pipe_red", color=(0.55,0.07,0.04), metallic=0.0, roughness=0.50, emissive=(0.95,0.12,0.05), emissive_strength=1.15)')
    emit("")

    # 1. Fight disc floor (r <= 9.0 m): recessed groove bed + concentric basalt plates at exact z=0.000
    emit("# --- 1. Fight Disc Floor (r <= 9.0 m, exact z=0.000, recessed 2.5 cm x 1 cm grooves) ---")
    emit('cl_floor_groove_bed = cyl(9.06, 0.59, segs=64) | move(0.0, 0.0, -0.305) | mat("cl_mat_groove") | group("cl_floor")')
    emit('cl_floor_subbase = cyl(28.5, 1.0, segs=64) | move(0.0, 0.0, -0.58) | uv_project(mode="planar", axis=z, scale=0.08) | mat("cl_mat_basalt_dark") | group("cl_floor")')

    n_dial = 64
    dial_rings = [
        ("cl_floor_hub", 0.0, 1.950),
        ("cl_floor_ring_1", 1.975, 4.100),
        ("cl_floor_ring_2", 4.125, 6.450),
        ("cl_floor_ring_3", 6.475, 8.800),
        ("cl_floor_rim", 8.825, 9.020),
    ]
    for rname, r_in, r_out in dial_rings:
        if r_in <= 0.0:
            emit(f'{rname} = cyl({r_out:.3f}, 0.040, segs={n_dial}) | move(0.0, 0.0, -0.020) | uv_project(mode="planar", axis=z, scale=0.14) | mat("cl_mat_basalt_floor") | group("cl_floor")')
        else:
            po = [(r_out * math.cos(2.0 * math.pi * i / n_dial), r_out * math.sin(2.0 * math.pi * i / n_dial)) for i in range(n_dial)]
            pi = [(r_in * math.cos(2.0 * math.pi * i / n_dial), r_in * math.sin(2.0 * math.pi * i / n_dial)) for i in range(n_dial)]
            emit(f'{rname} = extrude2d({fmt_pts2(po)}, -0.040, 0.000, holes=[{fmt_pts2(pi)}]) | uv_project(mode="planar", axis=z, scale=0.14) | mat("cl_mat_basalt_floor") | group("cl_floor")')

    # 12 dull bronze hour marks inlaid level with floor (top at 0.001 m = 1 mm, zero z-fighting, < 2 mm tol)
    hour_parts = []
    for hi in range(12):
        ang = hi * 30.0
        rad = math.radians(ang)
        is_card = (hi % 3 == 0)
        ln = 1.65 if is_card else 1.15
        wd = 0.28 if is_card else 0.16
        rr = 7.62
        if hi in (2, 7):
            hour_parts.append(f'box({ln*0.44:.3f},{wd:.3f},0.012) | rot(0,0,{ang:.1f}) | move({(rr-0.38)*math.cos(rad):.3f},{(rr-0.38)*math.sin(rad):.3f},-0.005)')
            hour_parts.append(f'box({ln*0.36:.3f},{wd:.3f},0.012) | rot(0,0,{ang:.1f}) | move({(rr+0.42)*math.cos(rad):.3f},{(rr+0.42)*math.sin(rad):.3f},-0.005)')
        else:
            hour_parts.append(f'box({ln:.3f},{wd:.3f},0.012) | rot(0,0,{ang:.1f}) | move({rr*math.cos(rad):.3f},{rr*math.sin(rad):.3f},-0.005)')
    emit(f'cl_floor_hours = add([{",".join(hour_parts)}]) | mat("cl_mat_bronze_inlay") | group("cl_floor")')

    # Fine cracks across the dial floor (thin recessed dark lines, top <= 0.0005 m)
    crack_parts = []
    for ci in range(12):
        base_ang = math.radians(ci * 30.0 + rng.uniform(4.0, 22.0))
        r0 = rng.uniform(1.8, 5.4)
        pts = []
        for s in range(4):
            rr = r0 + s * rng.uniform(0.75, 1.10)
            if rr > 8.70:
                rr = 8.70
            aa = base_ang + rng.uniform(-0.10, 0.10) * s
            pts.append((rr * math.cos(aa), rr * math.sin(aa), -0.006))
        crack_parts.append(f'tube({fmt_pts3(pts)}, r=0.011) | scale(1.0,1.0,0.45) | move(0,0,0.000)')
    emit(f'cl_floor_cracks = add([{",".join(crack_parts)}]) | mat("cl_mat_groove") | group("cl_floor")')

    # 2. Broken perimeter ring (r = 9..14 m): tilted plates, 3 rubble sizes, half-buried gears, pendulum, bent ribs
    emit("# --- 2. Broken Perimeter Ring (r=9..14 m, leaving +Y cable gap & -X/-Y slope gap & +X pipe) ---")
    plates = []
    for i in range(26):
        ang_deg = i * (360.0 / 26.0) + rng.uniform(-4.0, 4.0)
        ang = math.radians(ang_deg)
        rr = rng.uniform(10.6, 13.4)
        pw = rng.uniform(2.1, 3.6)
        pd = rng.uniform(1.7, 2.8)
        px, py = rr * math.cos(ang), rr * math.sin(ang)
        if in_any_opening(px, py, margin=0.8):
            continue
        # Ensure nearest corner stays strictly outside r = 9.05 m
        if rr - 0.5 * math.hypot(pw, pd) < 9.08:
            rr = 9.15 + 0.5 * math.hypot(pw, pd)
            px, py = rr * math.cos(ang), rr * math.sin(ang)
        tilt_x = rng.uniform(5.0, 25.0) * (1.0 if i % 2 == 0 else -1.0)
        tilt_y = rng.uniform(-12.0, 12.0)
        pz = rng.uniform(0.05, 0.42)
        plates.append(f'box({pw:.2f},{pd:.2f},0.26) | rot({tilt_x:.1f},{tilt_y:.1f},{ang_deg+90.0:.1f}) | move({px:.2f},{py:.2f},{pz:.2f})')
        meta["ring_objects"].append(("plate", px, py, 0.5 * max(pw, pd)))
    emit(f'cl_broken_plates = add([{",".join(plates)}]) | uv_project(mode="planar", axis=z, scale=0.14) | mat("cl_mat_basalt_rock") | group("cl_ring")')

    # Rubble in three distinct sizes (large, medium, small)
    for rlabel, count, lo, hi in [
        ("cl_rubble_large", 16, 0.85, 1.75),
        ("cl_rubble_med", 24, 0.38, 0.72),
        ("cl_rubble_small", 30, 0.16, 0.32),
    ]:
        blobs = []
        tries = 0
        while len(blobs) < count and tries < count * 8:
            tries += 1
            ang_deg = rng.uniform(0.0, 360.0)
            ang = math.radians(ang_deg)
            rr = rng.uniform(9.8 + hi * 0.55, 16.4)
            bx, by = rr * math.cos(ang), rr * math.sin(ang)
            if in_any_opening(bx, by, margin=hi * 0.4):
                continue
            rad_b = rng.uniform(lo, hi) * 0.5
            sx, sy, sz = rng.uniform(0.8, 1.35), rng.uniform(0.7, 1.25), rng.uniform(0.42, 0.85)
            bz = rad_b * sz * 0.32 - 0.04
            blobs.append(
                f'icosphere({rad_b:.2f}, subdiv=1) | scale({sx:.2f},{sy:.2f},{sz:.2f}) '
                f'| rot({rng.uniform(-45,45):.1f},{rng.uniform(-45,45):.1f},{rng.uniform(0,360):.1f}) '
                f'| move({bx:.2f},{by:.2f},{bz:.2f})'
            )
            meta["ring_objects"].append((rlabel, bx, by, rad_b * max(sx, sy)))
        emit(f'{rlabel} = add([{",".join(blobs)}]) | flat() | mat("cl_mat_basalt_dark") | group("cl_ring")')

    # 5 Half-buried bronze clock gears (1.0 to 4.0 m radius) in the broken ring
    ring_gears = [
        ("cl_ring_gear_1", 122.0, 12.6, 0.75, 2.8, 0.42, 16, 58.0, 14.0, 32.0),
        ("cl_ring_gear_2",  52.0, 13.0, 0.55, 3.4, 0.48, 18, 66.0, -18.0, -38.0),
        ("cl_ring_gear_3", 172.0, 12.9, 0.45, 2.2, 0.36, 14, 48.0, 22.0, 82.0),
        ("cl_ring_gear_4", 295.0, 12.8, 0.60, 2.5, 0.40, 16, 54.0, -12.0, -65.0),
        ("cl_ring_gear_5", 332.0, 13.4, 0.35, 1.6, 0.30, 12, 36.0, 16.0, 24.0),
    ]
    for gname, ang_deg, rr, cz, rad_g, thick, teeth, rx, ry, rz in ring_gears:
        ar = math.radians(ang_deg)
        gx, gy = rr * math.cos(ar), rr * math.sin(ar)
        emit(f'{gname} = {clock_gear_expr(rad_g, thick, teeth, spokes=6, rx=rx, ry=ry, rz=rz, cx=gx, cy=gy, cz=cz)} | mat("cl_mat_bronze") | group("cl_ring")')
        meta["ring_objects"].append((gname, gx, gy, rad_g * 0.5))

    # Fallen pendulum resting across the NW rubble ring (clear of +Y cable gap and 225-deg slope)
    p_ang = math.radians(142.0)
    p_bob_x, p_bob_y = 11.4 * math.cos(p_ang), 11.4 * math.sin(p_ang)
    p_top_x, p_top_y = 15.6 * math.cos(p_ang + 0.28), 15.6 * math.sin(p_ang + 0.28)
    pend_parts = [
        f'cyl(1.12, 0.28, segs=24) | rot(18.0,-12.0,32.0) | move({p_bob_x:.2f},{p_bob_y:.2f},0.46)',
        f'cyl(0.42, 0.38, segs=16) | rot(18.0,-12.0,32.0) | move({p_bob_x:.2f},{p_bob_y:.2f},0.50)',
        f'tube([({p_bob_x:.2f},{p_bob_y:.2f},0.52),({0.5*(p_bob_x+p_top_x):.2f},{0.5*(p_bob_y+p_top_y):.2f},0.92),({p_top_x:.2f},{p_top_y:.2f},1.65)], r=0.14)',
    ]
    emit(f'cl_pendulum = add([{",".join(pend_parts)}]) | mat("cl_mat_bronze") | group("cl_ring")')

    # Bent bronze ribs arching out of the rubble ring (clear of gaps & pipe mouth)
    bent_ribs = []
    for ang_deg in [28, 62, 118, 152, 188, 258, 286, 322]:
        ar = math.radians(ang_deg)
        r0 = rng.uniform(12.2, 13.8)
        h = rng.uniform(5.2, 8.6)
        bend = rng.uniform(-0.18, 0.18)
        pts = [
            (r0 * math.cos(ar), r0 * math.sin(ar), -0.3),
            ((r0 + 0.4) * math.cos(ar + bend * 0.3), (r0 + 0.4) * math.sin(ar + bend * 0.3), h * 0.42),
            ((r0 - 0.5) * math.cos(ar + bend), (r0 - 0.5) * math.sin(ar + bend), h * 0.78),
            ((r0 - 1.5) * math.cos(ar + bend * 1.4), (r0 - 1.5) * math.sin(ar + bend * 1.4), h),
        ]
        bent_ribs.append(f'tube({fmt_pts3(pts)}, r={rng.uniform(0.24,0.38):.2f})')
    emit(f'cl_bent_ribs = add([{",".join(bent_ribs)}]) | mat("cl_mat_bronze_dark") | group("cl_ring")')

    # 3. Slide slope towards -Y and -X (225 deg), 4.4 m wide, 30 deg slope reaching z=9 at r=24.6 m
    emit("# --- 3. Slide Slope (-X, -Y at 225 deg, 30 deg, 4.4 m wide, z=0 -> 9 at r=24.6 m) ---")
    s_len = 16.0
    s_mid_r = 9.05 + 0.5 * s_len * math.cos(math.radians(SLOPE_ANGLE_DEG))
    s_mid_z = 0.5 * s_len * math.sin(math.radians(SLOPE_ANGLE_DEG)) - 0.24
    s_ang_rad = math.radians(SLOPE_GAP_ANGLE_DEG)
    sx_c = s_mid_r * math.cos(s_ang_rad)
    sy_c = s_mid_r * math.sin(s_ang_rad)
    # Build ramp slab oriented along 225 deg
    emit(f'cl_slide_ramp = box({s_len:.2f}, 4.50, 0.48) | rot(0.0, {-SLOPE_ANGLE_DEG:.1f}, {SLOPE_GAP_ANGLE_DEG:.1f}) | move({sx_c:.2f}, {sy_c:.2f}, {s_mid_z:.2f}) | uv_project(mode="planar", axis=z, scale=0.10) | mat("cl_mat_basalt_floor") | group("cl_slope")')
    # Side rocky banks framing the slide gully
    banks = []
    for side in (-1.0, 1.0):
        px_off = -math.sin(s_ang_rad) * (side * 2.55)
        py_off = math.cos(s_ang_rad) * (side * 2.55)
        banks.append(f'box({s_len+0.6:.2f}, 1.35, 1.25) | rot({side*14.0:.1f}, {-SLOPE_ANGLE_DEG:.1f}, {SLOPE_GAP_ANGLE_DEG:.1f}) | move({sx_c+px_off:.2f}, {sy_c+py_off:.2f}, {s_mid_z+0.55:.2f})')
    emit(f'cl_slide_banks = add([{",".join(banks)}]) | uv_project(mode="planar", axis=z, scale=0.10) | mat("cl_mat_basalt_rock") | group("cl_slope")')

    # 4. Pipe mouth towards +X at x=15.0, y=0.0, diameter 3.2 m (r=1.6), lower edge z=0.6 (center z=2.2)
    emit("# --- 4. Pipe Mouth (+X at x=15.0, y=0.0, z=2.2, diam=3.2 m, lower edge z=0.6) ---")
    px0, py0, pz0 = PIPE_CENTER
    # Wall face buttress in local (y, z) extruded along X from 0..9.5 (rotated so extrusion goes along +X)
    butt_outer = [(-4.8, -0.4), (4.8, -0.4), (4.5, 6.2), (2.2, 7.6), (-2.2, 7.6), (-4.5, 6.2)]
    n_p = 32
    butt_hole = [(PIPE_RADIUS * math.cos(2.0 * math.pi * k / n_p), pz0 + PIPE_RADIUS * math.sin(2.0 * math.pi * k / n_p)) for k in range(n_p)]
    emit(f'cl_pipe_buttress = extrude2d({fmt_pts2(butt_outer)}, 0.0, {PIPE_LENGTH-0.2:.2f}, holes=[{fmt_pts2(butt_hole)}]) | rot(90.0, 0.0, 90.0) | move({px0:.2f}, {py0:.2f}, 0.0) | mat("cl_mat_basalt_rock") | group("cl_pipe")')
    # Heavy bronze collar around the mouth
    col_out = [(2.18 * math.cos(2.0 * math.pi * k / n_p), pz0 + 2.18 * math.sin(2.0 * math.pi * k / n_p)) for k in range(n_p)]
    col_in = [(PIPE_RADIUS * math.cos(2.0 * math.pi * k / n_p), pz0 + PIPE_RADIUS * math.sin(2.0 * math.pi * k / n_p)) for k in range(n_p)]
    emit(f'cl_pipe_collar = extrude2d({fmt_pts2(col_out)}, -0.55, 0.45, holes=[{fmt_pts2(col_in)}]) | rot(90.0, 0.0, 90.0) | move({px0:.2f}, {py0:.2f}, 0.0) | mat("cl_mat_bronze") | group("cl_pipe")')
    # Collar bolts / lugs
    bolts = []
    for k in range(12):
        ba = 2.0 * math.pi * k / 12.0
        by = 1.92 * math.cos(ba)
        bz = pz0 + 1.92 * math.sin(ba)
        bolts.append(f'box(0.26, 0.22, 0.22) | rot({math.degrees(ba):.1f},0,0) | move({px0-0.58:.2f}, {by:.2f}, {bz:.2f})')
    emit(f'cl_pipe_bolts = add([{",".join(bolts)}]) | mat("cl_mat_bronze_dark") | group("cl_pipe")')
    # Dark interior tunnel liner + weak red glow deep inside
    lin_out = [(1.82 * math.cos(2.0 * math.pi * k / n_p), pz0 + 1.82 * math.sin(2.0 * math.pi * k / n_p)) for k in range(n_p)]
    lin_in = [(1.58 * math.cos(2.0 * math.pi * k / n_p), pz0 + 1.58 * math.sin(2.0 * math.pi * k / n_p)) for k in range(n_p)]
    emit(f'cl_pipe_tunnel = extrude2d({fmt_pts2(lin_out)}, 0.1, {PIPE_LENGTH-0.3:.2f}, holes=[{fmt_pts2(lin_in)}]) | rot(90.0, 0.0, 90.0) | move({px0:.2f}, {py0:.2f}, 0.0) | mat("cl_mat_pipe_dark") | group("cl_pipe")')
    emit(f'cl_pipe_backcap = cyl(1.75, 0.30, segs=24) | rot(0.0, 90.0, 0.0) | move({px0+PIPE_LENGTH-0.5:.2f}, {py0:.2f}, {pz0:.2f}) | mat("cl_mat_pipe_red") | group("cl_pipe")')
    emit(f'cl_pipe_glow_ring = extrude2d({fmt_pts2([(1.57*math.cos(2*math.pi*k/24), pz0+1.57*math.sin(2*math.pi*k/24)) for k in range(24)])}, 0.0, 0.35, holes=[{fmt_pts2([(1.32*math.cos(2*math.pi*k/24), pz0+1.32*math.sin(2*math.pi*k/24)) for k in range(24)])}]) | rot(90.0, 0.0, 90.0) | move({px0+7.2:.2f}, {py0:.2f}, 0.0) | mat("cl_mat_pipe_red") | group("cl_pipe")')

    # 5. Pit wall from r=18..26 m up to z=40 m, narrowing upwards, with ledges & embedded clockwork
    emit("# --- 5. Pit Wall (r=18..26 m, z=-1..40 m, displaced rock sheet narrowing upwards) ---")
    n_ang = 72
    n_h = 24
    rows = []
    for j in range(n_h):
        th = j / float(n_h - 1)
        z = -1.0 + 41.0 * th
        row = []
        for i in range(n_ang + 1):
            theta = 2.0 * math.pi * (i % n_ang) / float(n_ang)
            r = pit_wall_radius(theta, th)
            row.append(f"({r*math.cos(theta):.2f},{r*math.sin(theta):.2f},{z:.2f})")
        rows.append("[" + ",".join(row) + "]")
    emit(f'cl_pit_wall = sheet([{",".join(rows)}], t=0.95, closed=false) | smooth(angle=44) | uv_project(mode="triplanar", scale=0.055) | mat("cl_mat_basalt_rock") | group("cl_wall")')

    # 4 broken irregular rock ledges along the wall at different heights (avoid flat beam look)
    ledge_specs = [
        (115.0, 215.0, 10.5, 3.0, 1.4),
        (225.0, 340.0, 16.5, 3.2, 1.5),
        (15.0, 118.0, 24.5, 2.8, 1.3),
        (145.0, 310.0, 31.5, 2.8, 1.3),
    ]
    for li, (a0, a1, lz, lw, lt) in enumerate(ledge_specs):
        l_rows = []
        th = (lz + 1.0) / 41.0
        for ri in range(3):
            rr_row = []
            for k in range(17):
                u = k / 16.0
                ang = math.radians(a0 + (a1 - a0) * u)
                rw = pit_wall_radius(ang, th) + 0.55
                taper = smoothstep(0.0, 0.18, u) * smoothstep(1.0, 0.82, u)
                jag = 0.65 * math.sin(ang * 13.0 + li * 2.1) + 0.35 * math.cos(ang * 23.0 - ri)
                r_pt = rw - (ri * 0.5) * max(0.8, (lw + jag) * (0.35 + 0.65 * taper))
                z_pt = lz + 0.55 * math.sin(ang * 6.0 + li) + (0.35 if ri == 0 else (-0.28 if ri == 2 else 0.0))
                rr_row.append(f"({r_pt*math.cos(ang):.2f},{r_pt*math.sin(ang):.2f},{z_pt:.2f})")
            l_rows.append("[" + ",".join(rr_row) + "]")
        emit(f'cl_wall_ledge_{li+1} = sheet([{",".join(l_rows)}], t={lt:.2f}, closed=false) | flat() | uv_project(mode="triplanar", scale=0.07) | mat("cl_mat_basalt_dark") | group("cl_wall")')

    # Embedded clockwork in pit walls (gears + vertical bronze ribs)
    wall_gears = [
        ("cl_wall_gear_ne",  56.0, 22.4, 11.2, 4.6, 0.68, 16, 86.0, 0.0, -34.0),
        ("cl_wall_gear_nw", 128.0, 22.8, 13.5, 4.8, 0.72, 18, 84.0, 8.0, 38.0),
        ("cl_wall_gear_e",   18.0, 21.8, 19.0, 3.8, 0.60, 14, 88.0, -10.0, -72.0),
        ("cl_wall_gear_w",  174.0, 21.4, 21.5, 4.2, 0.65, 16, 82.0, 12.0, 84.0),
    ]
    for gname, ang_deg, rr, cz, rad_g, thick, teeth, rx, ry, rz in wall_gears:
        ar = math.radians(ang_deg)
        emit(f'{gname} = {clock_gear_expr(rad_g, thick, teeth, spokes=6, rx=rx, ry=ry, rz=rz, cx=rr*math.cos(ar), cy=rr*math.sin(ar), cz=cz)} | mat("cl_mat_bronze_dark") | group("cl_wall")')

    wall_ribs = []
    for ang_deg in [20, 56, 124, 152, 184, 262, 300, 338]:
        ar = math.radians(ang_deg)
        pts = []
        for s in range(6):
            th = s / 5.0
            rr = pit_wall_radius(ar, th) - 1.08
            zz = -0.2 + 38.4 * th
            pts.append((rr * math.cos(ar), rr * math.sin(ar), zz))
        wall_ribs.append(f'tube({fmt_pts3(pts)}, r=0.40)')
    emit(f'cl_wall_ribs = add([{",".join(wall_ribs)}]) | mat("cl_mat_bronze_dark") | group("cl_wall")')

    return "\n".join(lines) + "\n", meta


def build_cellar_far_sculta() -> str:
    rng = random.Random(SEED_FAR)
    lines: List[str] = []

    def emit(s: str = "") -> None:
        lines.append(s)

    emit("# KANG'S CELLAR FAR LAYER - Episode 3 (generated by build_cellar.py)")
    emit("# Three enormous gears (12..20 m) behind +Y/+X, hanging chains, far opening at z=60 m.")
    emit("# Kept separate so shots can omit it. All parts and materials prefixed cl_*")
    emit('units("m")')
    emit("")
    emit('mat_def("cl_mat_far_bronze", color=(0.30,0.23,0.14), metallic=0.70, roughness=0.48)')
    emit('mat_def("cl_mat_far_chain", color=(0.18,0.16,0.14), metallic=0.75, roughness=0.52)')
    emit('mat_def("cl_mat_far_void", color=(0.015,0.022,0.038), metallic=0.0, roughness=0.96)')
    emit('mat_def("cl_mat_far_sky", color=(0.24,0.46,0.88), metallic=0.0, roughness=0.60, emissive=(0.28,0.52,0.96), emissive_strength=0.95)')
    emit("")

    # 3 enormous gears behind +Y and +X at different depth and tilt (visible through upper +Y cavern recess)
    far_gears = [
        ("cl_far_gear_1",   3.0, 26.5, 16.5, 15.5, 1.35, 22, 84.0,  10.0, -14.0),
        ("cl_far_gear_2",  21.0, 18.5, 22.0, 13.5, 1.20, 20, 78.0, -16.0, -44.0),
        ("cl_far_gear_3", -14.5, 28.0, 24.5, 12.2, 1.15, 18, 86.0,  12.0,  18.0),
    ]
    for gname, cx, cy, cz, rad_g, thick, teeth, rx, ry, rz in far_gears:
        emit(f'{gname} = {clock_gear_expr(rad_g, thick, teeth, spokes=6, rx=rx, ry=ry, rz=rz, cx=cx, cy=cy, cz=cz)} | mat("cl_mat_far_bronze") | group("cl_far")')

    # Thin hanging chains around the perimeter (well outside r=9 m)
    chains = []
    chain_specs = [
        (-8.5, 16.5, 11.5), (-3.5, 18.2, 14.0), (5.2, 17.8, 10.5),
        (10.8, 14.2, 15.0), (14.5, 9.8, 12.5), (-13.2, 11.4, 13.0),
        (12.2, -10.5, 16.0), (-11.8, -9.2, 14.5), (1.5, 20.5, 18.0),
    ]
    for cx, cy, z_bot in chain_specs:
        z_top = 52.0 + rng.uniform(-3.0, 4.0)
        mid_x = cx + rng.uniform(-0.35, 0.35)
        mid_y = cy + rng.uniform(-0.35, 0.35)
        chains.append(f'tube([({cx:.2f},{cy:.2f},{z_top:.2f}),({mid_x:.2f},{mid_y:.2f},{0.5*(z_top+z_bot):.2f}),({cx:.2f},{cy:.2f},{z_bot:.2f})], r=0.065)')
        # Small link beads every ~3.5 m for chain silhouette without bloating geometry
        z_cur = z_bot + 1.2
        while z_cur < z_top - 4.0:
            chains.append(f'box(0.18, 0.12, 0.55) | rot(0,0,{rng.uniform(0,180):.1f}) | move({cx:.2f},{cy:.2f},{z_cur:.2f})')
            z_cur += 3.8
    emit(f'cl_far_chains = add([{",".join(chains)}]) | mat("cl_mat_far_chain") | group("cl_far")')

    # Far opening at z=60 m (faint cold light hole through which Kang fell)
    ox, oy, oz = FAR_OPENING_CENTER
    n_o = 32
    ring_out = [(24.0 * math.cos(2.0 * math.pi * i / n_o), 24.0 * math.sin(2.0 * math.pi * i / n_o)) for i in range(n_o)]
    ring_in = [(FAR_OPENING_RADIUS * math.cos(2.0 * math.pi * i / n_o), FAR_OPENING_RADIUS * math.sin(2.0 * math.pi * i / n_o)) for i in range(n_o)]
    emit(f'cl_far_ceiling = extrude2d({fmt_pts2(ring_out)}, -0.8, 0.8, holes=[{fmt_pts2(ring_in)}]) | move({ox:.2f},{oy:.2f},{oz:.2f}) | mat("cl_mat_far_void") | group("cl_far")')
    emit(f'cl_far_opening_glow = cyl({FAR_OPENING_RADIUS+0.2:.2f}, 0.25, segs=32) | move({ox:.2f},{oy:.2f},{oz+1.15:.2f}) | mat("cl_mat_far_sky") | group("cl_far")')

    return "\n".join(lines) + "\n"


def build_lights() -> Tuple[str, str]:
    light_cold = """# KANG'S CELLAR - Cold Confrontation Lighting (light_cold.sculta)
# Key: large soft cold blue from high +Y slightly right (behind Kang, rim lighting figures).
# Fill: low neutral from -Y so faces facing the camera stay clearly readable.
# Weak warm orange bounce from left (-X). Dark blue ambient, not black.
# Base exposure/tonemap started from ep02/assets/crater/hall_light.sculta.

# Key: soft cold blue behind Kang (+Y, slightly +X)
spot(name="cl_cold_key", at=(4.8, 13.5, 13.0), target=(0.0, 1.2, 1.3), angle=78, inner=42, color=(0.46, 0.72, 1.0), intensity=1350)
# Front fill: low neutral from -Y for readable faces
spot(name="cl_cold_fill", at=(-1.6, -10.5, 2.8), target=(0.0, 1.5, 1.35), angle=82, inner=46, color=(0.86, 0.90, 0.98), intensity=640)
# Weak warm orange bounce from left (-X)
light(name="cl_cold_bounce_warm", at=(-8.5, 1.2, 2.2), color=(0.95, 0.44, 0.16), intensity=260)
# Dark blue ambient lift so shadows are deep blue, never flat black
light(name="cl_cold_ambient_blue", at=(0.0, -1.5, 9.5), color=(0.18, 0.30, 0.62), intensity=340)
# Background grazing light on pit walls & enormous far gears
spot(name="cl_cold_bg_gears", at=(-4.0, 6.0, 16.0), target=(6.0, 28.0, 19.0), angle=86, inner=54, color=(0.30, 0.56, 1.0), intensity=2400)
# Faint cold light from far opening 60 m above
spot(name="cl_cold_top_hole", at=(0.0, 4.0, 56.0), target=(0.0, 2.0, 0.0), angle=54, inner=22, color=(0.36, 0.62, 1.0), intensity=1800)
# Weak red glow deep inside the +X pipe mouth
light(name="cl_cold_pipe_red", at=(21.2, 0.0, 2.2), color=(0.95, 0.14, 0.06), intensity=220)

fog(density=0.011, height_falloff=0.024, color=(0.04, 0.075, 0.15), start=5.5)
post(exposure=0.90, tonemap="aces", bloom=0, vignette=0.12, grain=0, ao=0.38, ao_radius=0.65)
"""

    light_fight = """# KANG'S CELLAR - Fight Lighting (light_fight.sculta)
# Same directions as light_cold, stronger contrast: key 1.5x, strong cyan rims both sides behind,
# warm ember from lower left, readable fill on faces & armour colours.

# Key: 1.5x cold blue from high +Y slightly right
spot(name="cl_fight_key", at=(4.8, 13.5, 13.0), target=(0.0, 0.6, 1.3), angle=76, inner=40, color=(0.44, 0.72, 1.0), intensity=2025)
# Strong cyan rim from both sides behind (aimed high so floor stays dark & moody, not cyan mirror)
spot(name="cl_fight_rim_l", at=(-7.2, 7.8, 4.4), target=(0.0, 0.4, 1.65), angle=54, inner=26, color=(0.26, 0.52, 1.0), intensity=190)
spot(name="cl_fight_rim_r", at=(7.2, 7.8, 4.4), target=(0.0, 0.4, 1.65), angle=54, inner=26, color=(0.28, 0.54, 1.0), intensity=190)
# Warm ember light from lower left
light(name="cl_fight_ember_l", at=(-6.5, -2.5, 1.25), color=(1.0, 0.36, 0.10), intensity=460)
# Fill still readable so Scott & Kang faces and armour stay legible on a phone at half brightness
spot(name="cl_fight_fill", at=(-1.2, -8.8, 2.6), target=(0.0, 0.5, 1.35), angle=78, inner=44, color=(0.90, 0.92, 0.98), intensity=820)
# Dark blue ambient + pit depth lift
light(name="cl_fight_ambient_blue", at=(0.0, -1.5, 9.0), color=(0.16, 0.28, 0.60), intensity=280)
spot(name="cl_fight_bg_gears", at=(-4.0, 6.0, 16.0), target=(6.0, 28.0, 19.0), angle=86, inner=54, color=(0.28, 0.54, 1.0), intensity=2200)
# Weak red glow deep inside the +X pipe mouth
light(name="cl_fight_pipe_red", at=(21.2, 0.0, 2.2), color=(0.95, 0.14, 0.06), intensity=260)

fog(density=0.013, height_falloff=0.025, color=(0.035, 0.065, 0.135), start=6.0)
post(exposure=0.88, tonemap="aces", bloom=0, vignette=0.14, grain=0, ao=0.40, ao_radius=0.65)
"""
    return light_cold, light_fight


def _norm3(v: Tuple[float, float, float]) -> Tuple[float, float, float]:
    l = math.sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2])
    return (v[0] / l, v[1] / l, v[2] / l)


def _geodesic_hemisphere_facets() -> List[Tuple[Tuple[float, float, float], Tuple[float, float, float], Tuple[float, float, float]]]:
    """Generate 80 triangular crystal facets covering z >= 0 with a flush sealed z=0 equator."""
    # 5 latitude bands from pole (phi=pi/2) down to equator (phi=0):
    # Band counts around circumference: 5, 10, 10, 10, 10 -> 5 + 15 + 20 + 20 + 20 = 80 facets!
    rings_spec = [
        (math.radians(90.0), 1),
        (math.radians(70.0), 5),
        (math.radians(51.0), 10),
        (math.radians(33.0), 10),
        (math.radians(16.0), 10),
        (math.radians(0.0), 10),
    ]
    rings: List[List[Tuple[float, float, float]]] = []
    for ri, (lat, count) in enumerate(rings_spec):
        cl, sl = math.cos(lat), math.sin(lat)
        # Half-step phase stagger on alternating bands for clean diamond/hex crystal lattice
        phase = (math.pi / count) if (ri % 2 == 1 and count >= 10) else 0.0
        pts = []
        for k in range(count):
            lon = phase + 2.0 * math.pi * k / count
            pts.append((cl * math.cos(lon), cl * math.sin(lon), max(0.0, sl)))
        rings.append(pts)

    hemi: List[Tuple[Tuple[float, float, float], Tuple[float, float, float], Tuple[float, float, float]]] = []
    # Cap ring (5 facets)
    apex = rings[0][0]
    r1 = rings[1]
    for k in range(5):
        hemi.append((apex, r1[k], r1[(k + 1) % 5]))
    # Transition ring 5 -> 10 (15 facets)
    r2 = rings[2]
    for k in range(5):
        a0, a1 = r1[k], r1[(k + 1) % 5]
        b0, b1, b2 = r2[(2 * k) % 10], r2[(2 * k + 1) % 10], r2[(2 * k + 2) % 10]
        hemi.append((a0, b0, b1))
        hemi.append((a0, b1, a1))
        hemi.append((a1, b1, b2))
    # Lower 3 staggered rings 10 -> 10 (20 facets each = 60 facets, flush at z=0 equator)
    for ri in (2, 3, 4):
        top, bot = rings[ri], rings[ri + 1]
        n = len(top)
        for k in range(n):
            a0, a1 = top[k], top[(k + 1) % n]
            b0, b1 = bot[k], bot[(k + 1) % n]
            if ri % 2 == 0:
                hemi.append((a0, b0, a1))
                hemi.append((a1, b0, b1))
            else:
                hemi.append((a0, b0, b1))
                hemi.append((a0, b1, a1))
    return hemi


def dome_facet_samples() -> Tuple[int, float]:
    """Return (facet_count, max_radial_deviation_m) for Kamala's dome."""
    hemi = _geodesic_hemisphere_facets()
    max_dev = 0.0
    r_outer = DOME_RADIUS + 0.008  # 3.008 m
    for p0, p1, p2 in hemi:
        # Each facet is rendered as a curved 2x2 patch (sub-edges on sphere r_outer).
        # Check sub-triangle vertices, edge midpoints, and centroids.
        for (a, b, c) in [
            (p0, _norm3(((p0[0]+p1[0])*0.5, (p0[1]+p1[1])*0.5, max(0.0, (p0[2]+p1[2])*0.5))), _norm3(((p0[0]+p2[0])*0.5, (p0[1]+p2[1])*0.5, max(0.0, (p0[2]+p2[2])*0.5)))),
            (p1, _norm3(((p1[0]+p2[0])*0.5, (p1[1]+p2[1])*0.5, max(0.0, (p1[2]+p2[2])*0.5))), _norm3(((p0[0]+p1[0])*0.5, (p0[1]+p1[1])*0.5, max(0.0, (p0[2]+p1[2])*0.5)))),
            (p2, _norm3(((p0[0]+p2[0])*0.5, (p0[1]+p2[1])*0.5, max(0.0, (p0[2]+p2[2])*0.5))), _norm3(((p1[0]+p2[0])*0.5, (p1[1]+p2[1])*0.5, max(0.0, (p1[2]+p2[2])*0.5)))),
            (_norm3(((p0[0]+p1[0])*0.5, (p0[1]+p1[1])*0.5, max(0.0, (p0[2]+p1[2])*0.5))),
             _norm3(((p1[0]+p2[0])*0.5, (p1[1]+p2[1])*0.5, max(0.0, (p1[2]+p2[2])*0.5))),
             _norm3(((p0[0]+p2[0])*0.5, (p0[1]+p2[1])*0.5, max(0.0, (p0[2]+p2[2])*0.5)))),
        ]:
            # Centroid of flat sub-triangle on r_outer
            cx = r_outer * (a[0] + b[0] + c[0]) / 3.0
            cy = r_outer * (a[1] + b[1] + c[1]) / 3.0
            cz = r_outer * (a[2] + b[2] + c[2]) / 3.0
            dev = abs(math.sqrt(cx * cx + cy * cy + cz * cz) - DOME_RADIUS)
            if dev > max_dev:
                max_dev = dev
            for pt in (a, b, c):
                rad = r_outer
                dev_v = abs(rad - DOME_RADIUS)
                if dev_v > max_dev:
                    max_dev = dev_v
    return len(hemi), max_dev


def build_dome_sculta() -> Tuple[str, int, float]:
    hemi = _geodesic_hemisphere_facets()
    n_facets = len(hemi)
    max_dev = dome_facet_samples()[1]
    r_facet = DOME_RADIUS + 0.006   # 3.006 m (curved 2x2 patch stays within ~20 mm of 3.000 m)
    r_edge = DOME_RADIUS + 0.010    # glowing border ribs slightly raised, peak ~3.022 m (< 30 mm)

    lines: List[str] = []

    def emit(s: str = "") -> None:
        lines.append(s)

    emit("# KAMALA'S HARD-LIGHT DOME - Episode 3 (generated by build_cellar.py)")
    emit(f"# Radius {DOME_RADIUS:.3f} m, centre (0,0,0), z>=0 only, {n_facets} curved crystal facets.")
    emit(f"# Max deviation from 3.000 m sphere: {max_dev*1000:.1f} mm (budget <= 30 mm). Names dm_*")
    emit('units("m")')
    emit("")
    # Raster transmission often looks opaque; use deep dark-violet crystal facets with glossy specular + bright pink-violet emissive edges
    emit('mat_def("dm_mat_facet", color=(0.14,0.04,0.36), metallic=0.22, roughness=0.14, emissive=(0.40,0.14,0.94), emissive_strength=0.18)')
    emit('mat_def("dm_mat_edge", color=(0.82,0.24,0.98), metallic=0.10, roughness=0.22, emissive=(0.96,0.34,0.98), emissive_strength=1.24)')
    emit('mat_def("dm_mat_rim", color=(0.68,0.22,0.96), metallic=0.20, roughness=0.26, emissive=(0.88,0.30,0.96), emissive_strength=1.18)')
    emit("")

    def inset_pt(p, c, frac: float = 0.042):
        ix = p[0] + (c[0] - p[0]) * frac
        iy = p[1] + (c[1] - p[1]) * frac
        iz = p[2] + (c[2] - p[2]) * frac
        if p[2] <= 0.001:
            iz = 0.0
        n = _norm3((ix, iy, iz))
        return (n[0], n[1], max(0.0, n[2]))

    def sub_sheet(a, b, c, radius: float) -> str:
        # Degenerate 2x2 grid sheet represents a curved triangular patch cleanly in Sculta
        ab = _norm3((a[0] + b[0], a[1] + b[1], max(0.0, a[2] + b[2])))
        ac = _norm3((a[0] + c[0], a[1] + c[1], max(0.0, a[2] + c[2])))
        bc = _norm3((b[0] + c[0], b[1] + c[1], max(0.0, b[2] + c[2])))
        # 3x3 rows (row 2 collapses onto a so triangle is curved with zero overhang)
        def sp(p):
            return f"({radius*p[0]:.4f},{radius*p[1]:.4f},{max(0.0, radius*p[2]):.4f})"
        rows = f"[[{sp(b)},{sp(bc)},{sp(c)}],[{sp(ab)},{sp(_norm3((a[0]+b[0]+c[0],a[1]+b[1]+c[1],max(0.0,a[2]+b[2]+c[2]))))},{sp(ac)}],[{sp(a)},{sp(a)},{sp(a)}]]"
        return f"sheet({rows}, t=0.012, closed=false)"

    facets = []
    edges = []
    for p0, p1, p2 in hemi:
        c = _norm3(((p0[0] + p1[0] + p2[0]) / 3.0, (p0[1] + p1[1] + p2[1]) / 3.0, (p0[2] + p1[2] + p2[2]) / 3.0))
        q0, q1, q2 = inset_pt(p0, c), inset_pt(p1, c), inset_pt(p2, c)
        facets.append(sub_sheet(q0, q1, q2, r_facet))
        # Glowing thin raised border edges along the 3 sides (with curved midpoint on sphere)
        for ea, eb in ((q0, q1), (q1, q2), (q2, q0)):
            em = _norm3((ea[0] + eb[0], ea[1] + eb[1], max(0.0, ea[2] + eb[2])))
            pts = [
                (r_edge * ea[0], r_edge * ea[1], max(0.0, r_edge * ea[2])),
                (r_edge * em[0], r_edge * em[1], max(0.0, r_edge * em[2])),
                (r_edge * eb[0], r_edge * eb[1], max(0.0, r_edge * eb[2])),
            ]
            edges.append(f"tube({fmt_pts3(pts)}, r=0.011)")

    emit(f'dm_facets = add([{",".join(facets)}]) | flat() | mat("dm_mat_facet") | group("dm_dome")')
    emit(f'dm_edges = add([{",".join(edges)}]) | mat("dm_mat_edge") | group("dm_dome")')

    # Clean glowing base ring at z = 0.000..0.024
    n_r = 48
    ro = [((DOME_RADIUS + 0.016) * math.cos(2.0 * math.pi * i / n_r), (DOME_RADIUS + 0.016) * math.sin(2.0 * math.pi * i / n_r)) for i in range(n_r)]
    ri = [((DOME_RADIUS - 0.016) * math.cos(2.0 * math.pi * i / n_r), (DOME_RADIUS - 0.016) * math.sin(2.0 * math.pi * i / n_r)) for i in range(n_r)]
    emit(f'dm_base_ring = extrude2d({fmt_pts2(ro)}, 0.000, 0.024, holes=[{fmt_pts2(ri)}]) | mat("dm_mat_rim") | group("dm_dome")')

    return "\n".join(lines) + "\n", n_facets, max_dev


def main() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    (OUT_DIR / "previews").mkdir(parents=True, exist_ok=True)

    cellar_src, _ = build_cellar_sculta()
    far_src = build_cellar_far_sculta()
    light_cold, light_fight = build_lights()
    dome_src, n_facets, max_dev = build_dome_sculta()

    (OUT_DIR / "cellar.sculta").write_text(cellar_src, encoding="utf-8")
    (OUT_DIR / "cellar_far.sculta").write_text(far_src, encoding="utf-8")
    (OUT_DIR / "light_cold.sculta").write_text(light_cold, encoding="utf-8")
    (OUT_DIR / "light_fight.sculta").write_text(light_fight, encoding="utf-8")
    (OUT_DIR / "dome.sculta").write_text(dome_src, encoding="utf-8")

    for name in ("cellar.sculta", "cellar_far.sculta", "light_cold.sculta", "light_fight.sculta", "dome.sculta"):
        p = OUT_DIR / name
        data = p.read_text(encoding="utf-8")
        print(f"wrote {name}: {len(data.encode('utf-8')):,} bytes, {len(data.splitlines())} lines")
    print(f"dome facets={n_facets}, max_dev={max_dev*1000:.2f} mm")


if __name__ == "__main__":
    main()
