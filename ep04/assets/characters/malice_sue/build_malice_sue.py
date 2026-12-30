"""Deterministic generator for Malice-Sue v2 (Episode 4).

Run from project root:
    python -B ep04/assets/characters/malice_sue/build_malice_sue.py

Reuses ep03/assets/human/human_head.py, ep02/assets/human/human_body.py,
and ep02/assets/cassie/build_suit.py (join) without modifying any existing file.
"""
from __future__ import annotations

from math import atan2, cos, degrees, exp, hypot, pi, sin, sqrt
from pathlib import Path
import re
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]

_ORIG_PATH = sys.path[:]
sys.path[:0] = [
    str(ROOT / "ep03" / "assets" / "human"),
    str(ROOT / "ep02" / "assets" / "human"),
    str(ROOT / "ep02" / "assets" / "cassie"),
]
from human_head import CONTROLS, build_head, curve, g  # noqa: E402
from human_body import SIDES, build_body, tailoring  # noqa: E402
from build_suit import join  # noqa: E402

sys.path[:] = _ORIG_PATH

PREFIX = "ms"
HEIGHT = 1.72
HEAD_HEIGHT = 0.236
FACE_WIDTH = 0.135
NECK_HEIGHT = 1.364 * HEIGHT / 1.68  # 1.396476 m (matches ep03 Hope/Cassie rig scaling)

DIGITS = ("index", "middle", "ring", "little", "thumb")

# Named acting poses (local XYZ Euler degrees per bone, ZYX order in Sculta)
POSES = {
    "neutral": {
        "pelvis": [0, -4, -9],
        "spine": [1, 3, 7],
        "chest": [0, 3, 6],
        "neck": [0, -2, -3],
        "head": [0, 0, -4],
        "thigh_l": [-10, 3, 10],
        "shin_l": [18, 0, 0],
        "foot_l": [-8, 0, 0],
        "thigh_r": [2, -2, -4],
        "shin_r": [2, 0, 0],
        "foot_r": [-2, 0, 0],
        "upperarm_l": [6, 6, 11],
        "forearm_l": [-14, 0, 0],
        "hand_l": [0, -4, 0],
        "upperarm_r": [-4, -8, -11],
        "forearm_r": [-24, 4, 0],
        "hand_r": [0, -10, 0],
    },
    "floating_descent": {
        "pelvis": [8, 0, 0],
        "spine": [-6, 0, 0],
        "chest": [-6, 0, 0],
        "neck": [6, 0, 0],
        "head": [6, 0, 0],
        "cape": [36, 0, 0],
        "cape_l": [32, 34, -14],
        "cape_r": [32, -34, 14],
        "hair_back": [26, 0, 0],
        "hair_l": [16, 18, -12],
        "hair_r": [16, -18, 12],
        "thigh_l": [-44, 6, 8],
        "shin_l": [80, 0, 0],
        "foot_l": [46, 0, 0],
        "thigh_r": [-58, -6, -8],
        "shin_r": [94, 0, 0],
        "foot_r": [50, 0, 0],
        "upperarm_l": [14, 28, 38],
        "forearm_l": [-32, 14, 0],
        "hand_l": [-12, 22, -20],
        "upperarm_r": [14, -28, -38],
        "forearm_r": [-32, -14, 0],
        "hand_r": [-12, -22, 20],
    },
    "two_handed_slam": {
        "pelvis": [22, 0, 0],
        "spine": [18, 0, 0],
        "chest": [16, 0, 0],
        "neck": [-22, 0, 0],
        "head": [-20, 0, 0],
        "cape": [16, 0, 0],
        "cape_l": [14, 26, -10],
        "cape_r": [14, -26, 10],
        "hair_back": [46, 0, 0],
        "hair_l": [18, 28, -8],
        "hair_r": [18, -28, 8],
        "thigh_l": [-62, 6, 8],
        "shin_l": [78, 0, 0],
        "foot_l": [-14, 0, 0],
        "thigh_r": [12, -6, -8],
        "shin_r": [32, 0, 0],
        "foot_r": [-18, 0, 0],
        # Arms driven symmetrically forward & downward with open palms facing straight down
        "upperarm_l": [-84, -8, -16],
        "forearm_l": [-22, 0, 74],
        "hand_l": [0, 36, 12],
        "upperarm_r": [-84, 8, 16],
        "forearm_r": [-22, 0, -74],
        "hand_r": [0, -36, -12],
    },
    "still_trembling": {
        "pelvis": [0, 0, -4],
        "spine": [2, 0, 4],
        "chest": [2, 0, 6],
        "neck": [-2, 0, 6],
        "head": [2, -4, 10],
        "cape": [6, 0, 0],
        "cape_l": [4, 6, -2],
        "cape_r": [4, -6, 2],
        "hair_back": [4, 0, 0],
        "hair_l": [0, 0, 0],
        "hair_r": [0, 0, 0],
        "upperarm_l": [6, 4, 0],
        "forearm_l": [-12, 0, 0],
        "hand_l": [0, -6, 0],
        # Right hand raised beside cheek, open palm toward camera, fingers spread & bent unevenly
        "upperarm_r": [-82, 0, -24],
        "forearm_r": [-120, 0, 12],
        "hand_r": [0, 0, -70],
    },
}

# Finger presets (right-hand local XYZ degrees; mirror Y/Z for left)
FINGER_POSES = {}
for _name, _spread, _curl, _fold, _thumb in [
    ("open", (-8, -3, 3, 8), (6, 8, 10, 12), (8, 10, 12, 14), ((-10, 6, 0), (4, 8, 0))),
    ("relaxed", (-3, 0, 2, 4), (12, 16, 22, 28), (16, 22, 28, 34), ((8, 8, 0), (10, 8, 0))),
    ("splay", (-12, -4, 4, 12), (10, 8, 10, 14), (8, 6, 8, 12), ((-20, 12, 0), (6, 10, 0))),
    # Trembling reach: open palm, slightly spread & bent unevenly
    ("tremble", (-12, -3, 5, 13), (12, 20, 28, 18), (14, 24, 34, 22), ((-18, 10, 0), (6, 12, 0))),
]:
    _fp = FINGER_POSES[_name] = {}
    for _s, _h in SIDES:
        for _i, _f in enumerate(DIGITS):
            _a, _b = _thumb if _i == 4 else ((_spread[_i], _curl[_i], 0), (0, _fold[_i], 0))
            for _k, (_x, _y, _z) in zip((_f, _f + "2"), (_a, _b)):
                _fp[_k + "_" + _h] = [_x, _s * _y, _s * _z]

POSES["neutral"].update(FINGER_POSES["relaxed"])
POSES["floating_descent"].update(FINGER_POSES["open"])
POSES["two_handed_slam"].update(FINGER_POSES["splay"])
POSES["still_trembling"].update(
    {k: v for k, v in FINGER_POSES["relaxed"].items() if k.endswith("_l")}
)
POSES["still_trembling"].update(
    {k: v for k, v in FINGER_POSES["tremble"].items() if k.endswith("_r")}
)

# Facial expression presets (compatible with human_head.CONTROLS + pupils_return)
EXPRESSIONS = {
    "blank": {
        "pupils_return": 0.0,
        "blink_l": 0.14,
        "blink_r": 0.14,
        "squint_l": 0.18,
        "squint_r": 0.18,
        "brow_angry": 0.34,
        "lip_press": 0.28,
    },
    "cold": {
        "pupils_return": 0.0,
        "blink_l": 0.16,
        "blink_r": 0.16,
        "squint_l": 0.42,
        "squint_r": 0.42,
        "brow_angry": 0.68,
        "lip_press": 0.68,
        "sneer_r": 0.16,
    },
    "flicker_of_recognition": {
        "pupils_return": 1.0,
        "blink_l": 0.06,
        "blink_r": 0.06,
        "brow_worry": 0.54,
        "wide_eyes": 0.14,
        "sad": 0.26,
        "jaw_open": 0.0,
        "look_down": 0.12,
    },
    "pain": {
        "pupils_return": 1.0,
        "blink_l": 0.12,
        "blink_r": 0.12,
        "brow_worry": 0.90,
        "sad": 0.72,
        "squint_l": 0.42,
        "squint_r": 0.42,
        "jaw_open": 0.08,
        "mouth_wide": 0.12,
    },
}

# Materials calibrated for closed polished black-violet metal armour (ARMOUR.md)
MATERIALS = {
    "fabric": "color=(0.018,0.015,0.026),roughness=0.42,metallic=0.35",
    "armor": "color=(0.050,0.018,0.105),metallic=0.7,roughness=0.26",
    "obsidian": "color=(0.012,0.011,0.018),metallic=0.7,roughness=0.24",
    "dark_steel": "color=(0.24,0.18,0.34),metallic=0.78,roughness=0.26",
    "violet_steel": "color=(0.30,0.14,0.52),metallic=0.75,roughness=0.27",
    "gunmetal": "color=(0.14,0.11,0.20),metallic=0.76,roughness=0.28",
    "silver": "color=(0.64,0.66,0.74),roughness=0.26,metallic=0.88",
    "glove": "color=(0.012,0.011,0.018),metallic=0.7,roughness=0.24",
    "rubber": "color=(0.018,0.015,0.026),roughness=0.55,metallic=0.20",
    "cape_out": "color=(0.025,0.022,0.034),roughness=0.46,metallic=0.16",
    "cape_red": "color=(0.46,0.022,0.032),roughness=0.52,metallic=0.06",
    "crimson": "color=(0.56,0.036,0.048),roughness=0.28,metallic=0.30",
    "skin_hand": "color=(0.74,0.62,0.58),roughness=0.75",
    "bodysuit": "color=(0.018,0.015,0.026),metallic=0.38,roughness=0.40",
    "thigh_band": "color=(0.018,0.015,0.026),metallic=0.38,roughness=0.40",
    "glove_gloss": "color=(0.012,0.011,0.018),metallic=0.7,roughness=0.24",
}

PORTRAIT_BASE = dict(
    prefix=PREFIX,
    head_height=HEAD_HEIGHT,
    face_width=FACE_WIDTH,
    jaw_width=0.086,
    chin=1.04,
    cheek_fullness=0.70,
    nose_length=1.02,
    nose_width=0.84,
    lip_fullness=0.98,
    eye_size=1.03,
    eye_tilt=3.8,
    brow_thickness=0.82,
    age_lines=0.0,
    freckles=0.0,
    skin_colour=(0.74, 0.62, 0.58),
    iris_colour=(0.14, 0.40, 0.72),
    lip_colour=(0.36, 0.025, 0.045),
    smile_bias=0.0,
    beard=False,
)


def _strip_r24_unsupported(src: str) -> str:
    """Remove material modifiers rejected by Sculta R24 GPU (noise_*, skin_pores, sss*, etc.)."""
    bad_keys = (
        "noise_scale",
        "noise_color",
        "noise_seed",
        "noise_octaves",
        "noise_repeat",
        "noise_roughness",
        "skin_pores",
        "pore_scale",
        "skin_warmth",
        "skin_oil",
        "sss",
        "sss_color",
        "weathering",
        "weather_color",
        "weather_roughness",
        "weather_scale",
    )
    pattern = re.compile(
        r",\s*(?:" + "|".join(bad_keys) + r")\s*=\s*(?:\([^)]*\)|[^,)]+)"
    )
    lines = []
    for line in src.splitlines():
        if line.startswith("mat_def("):
            line = pattern.sub("", line)
            line = re.sub(r",\s*\)", ")", line)
        lines.append(line)
    return "\n".join(lines) + "\n"


def _adult_face_delta(x_mm: float, y_mm: float, z_mm: float) -> tuple[float, float]:
    """Return subtle anatomical (dx, dy) sculpting in head-mm for an adult cold silhouette.

    Applied cleanly to both portrait skin mesh and mask anchor sampling so mask never clips.
    Zeroed over eye openings, nostrils, and lips so lids and lips keep exact fit.
    """
    if y_mm >= -5.0 or z_mm < 72.0 or z_mm > 265.0:
        return 0.0, 0.0
    ax = abs(x_mm)
    sgn = 1.0 if x_mm > 0 else (-1.0 if x_mm < 0 else 0.0)

    # Protect eye sockets, lips, and nostrils from displacement
    eye_guard = 1.0 - exp(-((ax - 31.0) / 17.0) ** 2 - ((z_mm - 176.0) / 9.5) ** 2)
    mouth_guard = 1.0 - exp(-(ax / 27.0) ** 2 - ((z_mm - 111.0) / 9.5) ** 2)
    nose_guard = 1.0 - exp(-(ax / 14.0) ** 2 - ((z_mm - 139.0) / 8.0) ** 2)
    guard = eye_guard * mouth_guard * nose_guard

    dx = 0.0
    dy = 0.0

    # 1. High sculpted zygomatic cheekbone ridge (catches cool key/rim highlight cleanly)
    mal = exp(-((ax - 44.0) / 15.0) ** 2 - ((z_mm - 159.0) / 8.5) ** 2)
    dx += sgn * 1.6 * mal
    dy -= 1.6 * mal

    # 2. Soft sub-malar contour (smooth glamorous adult cheeks)
    hollow = exp(-((ax - 37.0) / 15.0) ** 2 - ((z_mm - 134.0) / 13.0) ** 2)
    dx -= sgn * 0.45 * hollow
    dy += 0.55 * hollow

    # 3. Softer mandibular jaw corner + delicate tapered chin
    jaw_ang = exp(-((ax - 48.0) / 10.0) ** 2 - ((z_mm - 110.0) / 12.0) ** 2)
    dx += sgn * 0.55 * jaw_ang
    dy -= 0.25 * jaw_ang
    mid_jaw = exp(-((ax - 29.0) / 12.0) ** 2 - ((z_mm - 98.0) / 10.0) ** 2)
    dx -= sgn * 0.4 * mid_jaw
    dy += 0.4 * mid_jaw
    chin_pt = exp(-(ax / 13.0) ** 2 - ((z_mm - 86.0) / 7.5) ** 2)
    dy -= 0.7 * chin_pt

    # 4. Subtle adult nasolabial plane + sharper aristocratic nasal bridge
    if 114.0 <= z_mm <= 136.0:
        u_nl = (z_mm - 112.0) / 26.0
        x_nl = 25.0 - 10.5 * u_nl
        nl = exp(-((ax - x_nl) / 3.8) ** 2) * sin(u_nl * pi)
        dy += 0.55 * nl
    bridge = exp(-(ax / 4.2) ** 2 - ((z_mm - 160.0) / 16.0) ** 2)
    dy -= 1.2 * bridge

    return dx * guard, dy * guard


def _sculpt_portrait_line(line: str) -> str:
    """Apply adult cheekbone/hollow/jaw sculpting directly to ms_m_portrait loft rings."""
    w_sc = FACE_WIDTH / 0.139 * 0.001
    k_sc = HEAD_HEIGHT / 0.224 * 0.001
    m = re.match(r"^(ms_m_portrait = loft\(\[)(.*)(\]\).*)$", line)
    if not m:
        return line
    prefix_s, body_s, suffix_s = m.groups()
    ring_pat = re.compile(r"\(([-\d.]+),\[([^\]]+)\]\)")
    pt_pat = re.compile(r"\(([-\d.]+),([-\d.]+)\)")
    new_rings = []
    for rm in ring_pat.finditer(body_s):
        z_m = float(rm.group(1))
        z_mm = z_m / k_sc
        pts = []
        for pm in pt_pat.finditer(rm.group(2)):
            x_m, y_m = float(pm.group(1)), float(pm.group(2))
            x_mm, y_mm = x_m / w_sc, y_m / k_sc
            ddx, ddy = _adult_face_delta(x_mm, y_mm, z_mm)
            pts.append(f"({(x_mm + ddx) * w_sc:.6f},{(y_mm + ddy) * k_sc:.6f})")
        new_rings.append(f"({rm.group(1)},[" + ",".join(pts) + "])")
    return prefix_s + ",".join(new_rings) + suffix_s


def _spike(b, name: str, base_xyz, tip_xyz, r_base: float, mat: str, bone: str) -> None:
    """Build a crisp tapered conical spike from base_xyz to tip_xyz."""
    bx, by, bz = base_xyz
    tx, ty, tz = tip_xyz
    dx, dy, dz = tx - bx, ty - by, tz - bz
    L = max(1e-6, sqrt(dx * dx + dy * dy + dz * dz))
    az = degrees(atan2(dy, dx))
    tilt = degrees(atan2(hypot(dx, dy), dz))
    mx, my, mz = (bx + tx) * 0.5, (by + ty) * 0.5, (bz + tz) * 0.5
    s = b.scale
    expr = (
        f"frustum({r_base * s:.6f},{r_base * 0.08 * s:.6f},{L * s:.6f},segs=8)"
        f" | rot(0,{tilt:.3f},0) | rot(0,0,{az:.3f})"
        f" | move({mx * s:.6f},{my * s:.6f},{mz * s:.6f}) | smooth(angle=45)"
    )
    b.part(name, expr, mat, bone)


def _gauntlet_hand(b, s: int, h: str) -> None:
    """Replace stock proxy palm/digits with a continuous gloved hand and tapered articulated fingers."""
    suffix = "_" + h
    proxies = {"palm" + suffix} | {
        f + j + suffix for f in DIGITS for j in ("", "0joint", "1joint", "2joint")
    }
    b.lines[:] = [
        line
        for line in b.lines
        if not any(
            f"{PREFIX}_m_{n} " in line or f'part="{PREFIX}_m_{n}"' in line
            for n in proxies
        )
    ]
    b.names.difference_update(f"{PREFIX}_m_{n}" for n in proxies)

    hand = "hand" + suffix
    arm = "forearm" + suffix
    unit = 1000.0 * b.scale

    # Read exact wrist, palm-knuckle, and finger chain coordinates directly from b.lines
    hx_w = hy_w = hz_w = mx_w = my_w = mz_w = 0.0
    for ln in b.lines:
        if f'bone(name="{PREFIX}_b_{hand}"' in ln:
            hx_w, hy_w, hz_w = [float(v) for v in ln.split("at=(")[1].split(")")[0].split(",")]
        if f'bone(name="{PREFIX}_b_middle{suffix}"' in ln:
            mx_w, my_w, mz_w = [float(v) for v in ln.split("at=(")[1].split(")")[0].split(",")]

    px_abs = abs(mx_w) * 1000.0
    wx_abs = abs(hx_w) * 1000.0
    wy_mm = hy_w * 1000.0
    wz_mm = hz_w * 1000.0
    my_mm = my_w * 1000.0
    mz_mm = mz_w * 1000.0

    def point_m(x, y, z):
        return (s * x / unit, y / unit, z / unit)

    def shell(key, rows, m="glove", bone=hand, p=0.52, n=26):
        def power(v):
            return (1 if v >= 0 else -1) * abs(v) ** p

        rings = []
        for z, x, y, d, w in sorted(rows):
            ring = []
            for i in range(n):
                a = 2 * pi * i / n
                u, v = power(cos(a)), power(sin(a))
                ring.append(f"({s * (x + d * u) / 1000.0:.5f},{(y + w * v) / 1000.0:.5f})")
            if s < 0:
                ring.reverse()
            rings.append(f"({z / 1000.0:.5f},[" + ",".join(ring) + "])")
        b.part(key + suffix, "loft([" + ",".join(rings) + "]) | smooth(angle=72)", m, bone)

    # Continuous gloved palm from wrist socket well into knuckle bridge (no finger-root gap)
    palm_rows = []
    for f, d_r, w_r, x_sh in [
        (-0.10, 7.2, 32.0, 0.0),
        (0.00, 12.2, 37.5, 0.0),
        (0.18, 14.2, 39.5, 0.0),
        (0.45, 15.2, 38.5, -1.0),
        (0.75, 16.5, 34.0, -2.5),
        (1.00, 19.5, 27.5, -4.0),
        (1.16, 21.5, 25.0, -5.0),
    ]:
        z_r = mz_mm + f * (wz_mm - mz_mm)
        x_r = px_abs + f * (wx_abs - px_abs) + x_sh
        y_r = my_mm + f * (wy_mm - my_mm) - 4.5
        palm_rows.append((z_r, x_r, y_r, d_r, w_r))
    shell("palm", palm_rows, "glove", hand, p=0.52, n=28)

    # Sculpted thenar pad (bridges thumb seamlessly into palm), palm heel & recessed finger webs
    b.ball("thenar" + suffix, point_m(px_abs - 10.0, my_mm - 26.0, mz_mm + 44.0), tuple(v / unit for v in (11.5, 16.0, 25.0)), "glove", hand)
    b.ball("heel" + suffix, point_m(px_abs - 5.0, my_mm + 21.0, mz_mm + 40.0), tuple(v / unit for v in (8.0, 12.5, 25.0)), "glove", hand)
    for i in range(3):
        b.ball(
            f"web{i}{suffix}",
            point_m(px_abs - 1.5, my_mm - 22.0 + 19.5 * i, mz_mm - 3.0),
            tuple(v / unit for v in (4.8, 7.2, 10.0)),
            "glove",
            hand,
        )

    # Sleek dorsal glove armor plate & flush dark-steel border trim (no protruding knuckle dots)
    plate_rows = []
    for f, d_r, w_r in [(0.02, 3.2, 33.0), (0.28, 4.4, 35.0), (0.68, 4.2, 30.5), (0.95, 3.0, 22.0)]:
        z_r = mz_mm + f * (wz_mm - mz_mm)
        x_r = px_abs + f * (wx_abs - px_abs) + 11.4
        y_r = my_mm + f * (wy_mm - my_mm) - 4.5
        plate_rows.append((z_r, x_r, y_r, d_r, w_r))
    shell("hand_plate", plate_rows, "obsidian", hand, p=0.42, n=22)
    b.line(
        "hand_plate_rim" + suffix,
        [point_m(px_abs + 14.4, my_mm - 27.0 + 13.5 * k, mz_mm + 5.0) for k in range(5)],
        1.8 / unit,
        "dark_steel",
        hand,
    )

    # Spiked forearm wrist cuff + 3 silver Malice wrist spikes
    scale = HEIGHT / 1.68
    shoulder_mm = 0.338 * 500.0 / scale
    dx = shoulder_mm - 160.0
    px_d = 272.0 + dx
    py_d = -45.0
    cuff_rings = []
    for z, x, y, d, w in [
        (778, px_d - 5, py_d + 11, 24, 26),
        (796, px_d - 6, py_d + 12, 26.5, 28.5),
        (816, px_d - 8, py_d + 14, 25.5, 27.5),
    ]:
        ring = []
        for i in range(24):
            a = 2 * pi * i / 24
            ring.append(f"({s * (x + d * cos(a)) * b.scale:.5f},{(y + w * sin(a)) * b.scale:.5f})")
        if s < 0:
            ring.reverse()
        cuff_rings.append(f"({z * b.scale:.5f},[" + ",".join(ring) + "])")
    b.part("wrist_cuff" + suffix, "loft([" + ",".join(cuff_rings) + "]) | smooth(angle=70)", "obsidian", arm)
    b.line(
        "wrist_cuff_trim" + suffix,
        [(s * (px_d - 6 + 27.2 * cos(i * pi / 12)), py_d + 12 + 29.2 * sin(i * pi / 12), 812) for i in range(25)],
        2.6,
        "dark_steel",
        arm,
    )
    for k, ay in enumerate((-18, 12, 36)):
        _spike(
            b,
            f"wrist_spike{k}_{h}",
            (s * (px_d + 18), py_d + ay * 0.7, 796),
            (s * (px_d + 48), py_d + ay * 1.15, 816),
            4.5,
            "silver",
            arm,
        )

    # Continuous tapered anatomical gloved fingers (overlapping socket lofts, zero rod/ball gaps!)
    for i, f in enumerate(DIGITS):
        thumb = i == 4
        b_x = b_y = b_z = t_x = t_y = t_z = e_x = e_y = e_z = 0.0
        for ln in b.lines:
            if f'bone(name="{PREFIX}_b_{f}{suffix}"' in ln:
                bx, by, bz = [float(v) for v in ln.split("at=(")[1].split(")")[0].split(",")]
                tx, ty, tz = [float(v) for v in ln.split("to=(")[1].split(")")[0].split(",")]
                b_x, b_y, b_z = abs(bx) * 1000.0, by * 1000.0, bz * 1000.0
                t_x, t_y, t_z = abs(tx) * 1000.0, ty * 1000.0, tz * 1000.0
            if f'bone(name="{PREFIX}_b_{f}2{suffix}"' in ln:
                tx2, ty2, tz2 = [float(v) for v in ln.split("to=(")[1].split(")")[0].split(",")]
                e_x, e_y, e_z = abs(tx2) * 1000.0, ty2 * 1000.0, tz2 * 1000.0

        mid = hypot(t_x - b_x, t_y - b_y, t_z - b_z)
        dist_len = hypot(e_x - t_x, e_y - t_y, e_z - t_z)
        length = mid + dist_len

        def at(t):
            if t <= mid:
                u = t / max(1e-5, mid)
                return b_x + (t_x - b_x) * u, b_y + (t_y - b_y) * u, b_z + (t_z - b_z) * u
            u = (t - mid) / max(1e-5, dist_len)
            return t_x + (e_x - t_x) * u, t_y + (e_y - t_y) * u, t_z + (e_z - t_z) * u

        for j, bone in enumerate((f + suffix, f + "2" + suffix)):
            start, end = (mid, length) if j else (0.0, mid)
            w = (10.4 if thumb else 8.8 - i * 0.35) if not j else (8.8 if thumb else 7.4 - i * 0.30)
            v = (6.6 if thumb else 5.4 - i * 0.25) if j else w - 1.1
            # Seamless socket into palm (-12 mm) and matched PIP overlap so bent joints never pinch/bulb
            if not j:
                profile = [
                    (start - 12.0, w * 0.68),
                    (start - 5.0, w * 0.96),
                    (start, w * 1.02),
                    (start + 8.0, w * 0.94),
                    (end - 5.0, v + 0.35),
                    (end, v * 0.98),
                    (end + 2.6, v * 0.78),
                    (end + 4.2, v * 0.44),
                ]
            else:
                profile = [
                    (start - 4.2, w * 0.50),
                    (start - 2.0, w * 0.86),
                    (start, w * 0.96),
                    (start + 5.0, w * 0.91),
                    (end - 5.0, v + 0.35),
                    (end, v * 0.86),
                    (end + 2.0, v * 0.58),
                    (end + 3.2, v * 0.22),
                ]
            rings = []
            for t, rad in profile:
                cx, cy, cz = at(t)
                ring = []
                for k in range(14):
                    ang = 2 * pi * k / 14
                    rx = rad * 0.78
                    ry = rad * 1.02
                    if thumb:
                        rx, ry = rad * 0.92, rad * 0.92
                    ring.append(f"({s * (cx + rx * cos(ang)) / 1000.0:.5f},{(cy + ry * sin(ang)) / 1000.0:.5f})")
                if s < 0:
                    ring.reverse()
                rings.append(f"({cz / 1000.0:.5f},[" + ",".join(ring) + "])")
            b.part(f"{f}{j}_pad{suffix}", "loft([" + ",".join(rings) + "]) | smooth(angle=76)", "glove", bone)


def _suit(b) -> None:
    panel, strip, _ = tailoring(b, "dark_steel")
    torso = "torso"

    # Dedicated cape bones (center + left/right wing flare) parented to chest
    b.bone("cape", (0, 86, 1345), (0, 175, 920), "chest")
    b.bone("cape_l", (-130, 35, 1340), (-260, 105, 840), "chest")
    b.bone("cape_r", (130, 35, 1340), (260, 105, 840), "chest")

    # One smooth glossy bodysuit surface with exact hourglass half-widths (m):
    # shoulders 0.175, bust 0.150, waist 0.100, hips 0.160.
    # Bare skin above the sweetheart neckline (shoulders and collarbones).
    suit_profile = [
        # (z_mm, half_w_x_mm, half_d_y_mm, y_shift_mm)
        (835, 148, 92, 6),
        (885, 160, 102, 8),
        (935, 152, 98, 6),
        (985, 118, 84, 2),
        (1025, 100, 76, 0),
        (1070, 108, 80, -2),
        (1125, 128, 92, -6),
        (1185, 146, 108, -12),
        (1225, 150, 112, -14),
        (1265, 144, 100, -8),
        (1310, 158, 86, 0),
        (1345, 175, 78, 4),
    ]

    def _suit_ring_pt(z_mm, hw, hd, yc, ang):
        # Smooth anatomical front/back shaping with subtle bust & hip curve
        x = hw * sin(ang)
        y_base = -hd * cos(ang) + yc
        if cos(ang) > 0:
            # Front side: subtle sternum valley around bust height
            bust_w = exp(-((z_mm - 1218.0) / 52.0) ** 2)
            valley = 10.0 * exp(-(sin(ang) / 0.22) ** 2) * bust_w
            y_base += valley
        return b.point((x, y_base, z_mm))

    def _sweetheart_z(ang):
        # Modest curved sweetheart edge: two shallow arches meeting at a centre dip (ang=0)
        ca = cos(ang)
        if ca > 0:
            # sin(ang) ~ 0 at centre dip, ~1 at outer chest/shoulder
            s2 = abs(sin(ang))
            dip = 32.0 * (ca ** 3.2)
            arch = 16.0 * exp(-((s2 - 0.58) / 0.30) ** 2)
            return 1296.0 - dip + arch + 18.0 * (1.0 - ca)
        return 1314.0 + 22.0 * (-ca)

    def _interp_prof(z_val):
        for p0, p1 in zip(suit_profile, suit_profile[1:]):
            if z_val <= p1[0]:
                u = (z_val - p0[0]) / max(1e-5, p1[0] - p0[0])
                return (
                    p0[1] + (p1[1] - p0[1]) * u,
                    p0[2] + (p1[2] - p0[2]) * u,
                    p0[3] + (p1[3] - p0[3]) * u,
                )
        return suit_profile[-1][1], suit_profile[-1][2], suit_profile[-1][3]

    n_circ = 48
    bodysuit_rows = []
    skin_rows = []
    for iz in range(15):
        z_t = iz / 14.0
        b_row = []
        s_row = []
        for ic in range(n_circ):
            # Tiny hidden slit at exact center-back (ang=+-pi) prevents sheet()+solidify seam self-intersection
            ang = -pi + 0.04 + (2.0 * pi - 0.08) * ic / (n_circ - 1)
            z_neck = _sweetheart_z(ang)
            zb = 835.0 + (z_neck - 835.0) * z_t
            hw, hd, yc = _interp_prof(zb)
            b_row.append(_suit_ring_pt(zb, hw + 4.5, hd + 4.5, yc, ang))

            # Smoothly tapered upper chest / collarbone / trapezius skin up to neck base
            zs = z_neck + (1392.0 - z_neck) * z_t
            hws, hds, ycs = _interp_prof(min(zs, 1345.0))
            if zs > 1345.0:
                t_up = (zs - 1345.0) / (1392.0 - 1345.0)
                hws = hws * (1.0 - 0.56 * (t_up ** 0.82))
                hds = hds * (1.0 - 0.24 * (t_up ** 0.85))
                ycs = ycs - 4.0 * t_up
            s_row.append(_suit_ring_pt(zs, hws + 1.5, hds + 1.5, ycs, ang))
        bodysuit_rows.append("[" + ",".join(b_row) + "]")
        skin_rows.append("[" + ",".join(s_row) + "]")

    b.part("bodysuit_torso", "sheet([" + ",".join(bodysuit_rows) + "],t=0.002) | smooth(angle=72)", "bodysuit", "pelvis spine chest")
    b.part("neckline_skin", "sheet([" + ",".join(skin_rows) + "],t=0.0018) | smooth(angle=72)", "skin_hand", "chest")

    # Thin violet-steel metal trim lying EXACTLY ON the curved sweetheart neckline from shoulder to shoulder
    trim_pts = []
    for ic in range(65):
        ang = -1.78 + 3.56 * ic / 64.0
        z_neck = _sweetheart_z(ang)
        hw, hd, yc = _interp_prof(z_neck)
        x = (hw + 4.8) * sin(ang)
        y = -(hd + 4.8) * cos(ang) + yc
        if cos(ang) > 0:
            bust_w = exp(-((z_neck - 1218.0) / 52.0) ** 2)
            y += 10.0 * exp(-(sin(ang) / 0.22) ** 2) * bust_w
        trim_pts.append((x, y, z_neck))
    b.line("neckline_trim", trim_pts, 2.8, "violet_steel", "chest")

    # Shaped closed black-violet metal breastplate with collar edge and red diamond
    bp_rows = []
    for iz in range(9):
        zt = iz / 8.0
        row = []
        for ic in range(26):
            ang = -pi + 0.05 + (2.0 * pi - 0.10) * ic / 25.0
            z_neck = _sweetheart_z(ang)
            zb = 1138.0 + (z_neck - 1138.0) * zt
            hw, hd, yc = _interp_prof(zb)
            # Thick rounded proud curve (+10 mm off body)
            row.append(_suit_ring_pt(zb, hw + 10.5, hd + 10.5, yc, ang))
        bp_rows.append("[" + ",".join(row) + "]")
    b.part("breastplate", "sheet([" + ",".join(bp_rows) + "],t=0.008) | smooth(angle=65)", "armor", "chest")

    # Crisp crimson sternum diamond emblem centered on the breastplate
    b.part("sternum_gem", f"box{b.point((38, 14, 38))} | rot(0,45,0) | move{b.point((0, -130, 1218))}", "crimson", "chest")
    b.line(
        "sternum_gem_rim",
        [(0.0, -136.0, 1244.0), (26.0, -132.0, 1218.0), (0.0, -136.0, 1192.0), (-26.0, -132.0, 1218.0), (0.0, -136.0, 1244.0)],
        2.0,
        "violet_steel",
        "chest",
    )

    # Five overlapping curved waist bands wrapping cleanly around the torso (no flat boxes)
    for idx in range(5):
        z_bot = 972.0 + idx * 32.0
        z_top = z_bot + 40.0
        wb_rows = []
        for zz in (z_bot, (z_bot + z_top) * 0.5, z_top):
            hw_w, hd_w, yc_w = _interp_prof(zz)
            off = 9.0 + (idx % 2) * 2.2
            row = []
            for ic in range(32):
                ang = -pi + 0.05 + (2.0 * pi - 0.10) * ic / 31.0
                row.append(_suit_ring_pt(zz, hw_w + off, hd_w + off, yc_w, ang))
            wb_rows.append("[" + ",".join(row) + "]")
        b_mat = "armor" if idx % 2 == 0 else "obsidian"
        b_bone = "chest" if idx >= 3 else "spine"
        b.part(
            f"waist_band_{idx}",
            "sheet([" + ",".join(wb_rows) + "],t=0.0065) | smooth(angle=65)",
            b_mat,
            b_bone,
        )
        # Thin bright violet trim along the front-curving lower edge of each band
        rim_pts = []
        hw_r, hd_r, yc_r = _interp_prof(z_bot)
        off_r = 12.2 + (idx % 2) * 2.2
        for ic in range(25):
            ang = -1.6 + 3.2 * ic / 24.0
            rim_pts.append(((hw_r + off_r) * sin(ang), -(hd_r + off_r) * cos(ang) + yc_r, z_bot))
        b.line(f"waist_band_rim_{idx}", rim_pts, 1.9, "violet_steel", b_bone)

    # Hip belt & diamond buckle (cleanly offset to cover waist/thigh join)
    panel("belt", torso, [(930, -3.13, 3.13), (978, -3.13, 3.13)], "obsidian", 10, 4.5, 56)
    strip("belt_top", torso, [(a, 976) for a in (-3, -2, -1, 0, 1, 2, 3)], 2.6, 13, "violet_steel")
    strip("belt_bot", torso, [(a, 932) for a in (-3, -2, -1, 0, 1, 2, 3)], 2.4, 13, "violet_steel")
    b.part("buckle", f"box{b.point((64, 16, 48))} | rot(0,45,0) | move{b.point((0, -108, 954))}", "dark_steel", "pelvis")
    b.part("buckle_core", f"box{b.point((34, 18, 24))} | rot(0,45,0) | move{b.point((0, -110, 954))}", "crimson", "pelvis")

    # Signature long pointed armored front tabard with bold dark-steel rails
    tab_rows = [
        (410, -0.11, 0.11),
        (480, -0.16, 0.16),
        (600, -0.21, 0.21),
        (740, -0.26, 0.26),
        (860, -0.30, 0.30),
        (945, -0.34, 0.34),
    ]

    def tab_pt(z, u, d=0):
        l, r = curve([(row[0], row[1], row[2]) for row in tab_rows], z)
        a = l + (r - l) * u
        w = 142.0 * (1.0 - 0.18 * (945 - z) / 535.0)
        y = -100.0 - 24.0 * max(0.0, (945 - z) / 535.0) - d
        return w * sin(a), y, z

    tab_grid = []
    for z in range(410, 946, 25):
        row = [b.point(tab_pt(z, i / 8.0)) for i in range(9)]
        tab_grid.append("[" + ",".join(row) + "]")
    b.part("tabard", "sheet([" + ",".join(tab_grid) + "],t=0.005) | smooth(angle=60)", "obsidian", "pelvis")
    b.line("tabard_edge_l", [tab_pt(z, 0.02, 2.5) for z in range(410, 946, 32)], 3.4, "dark_steel", "pelvis")
    b.line("tabard_edge_r", [tab_pt(z, 0.98, 2.5) for z in range(410, 946, 32)], 3.4, "dark_steel", "pelvis")
    b.line("tabard_spine", [tab_pt(z, 0.50, 2.8) for z in range(410, 946, 32)], 2.2, "crimson", "pelvis")

    # High pointed Malice collar (swept cleanly behind shoulders & hair so zero hair-collar intersection!)
    def collar_pt(z, a, d=0.0):
        t = max(0.0, min(1.0, (z - 1352.0) / 215.0))
        rx = 114.0 + 100.0 * (t ** 1.12) + d
        ry = 78.0 + 38.0 * (t ** 1.08) + d
        cy = 72.0 + 30.0 * t
        return rx * sin(a), cy - ry * cos(a), z

    collar_grid_out = []
    collar_grid_in = []
    z_steps = [1352, 1384, 1418, 1456, 1495, 1532, 1567]
    for z in z_steps:
        row_out = []
        row_in = []
        for j in range(29):
            u = j / 28.0
            a = 1.02 + (2 * pi - 2.04) * u
            # Deep center-back V-dip at a=pi so broad back hair drapes cleanly over cape without clipping
            back_dip = 0.90 * exp(-((a - pi) / 0.62) ** 2)
            front_taper = 0.36 * exp(-((abs(a - pi) - 1.98) / 0.34) ** 2)
            wing = max(0.08, 1.0 - back_dip - front_taper)
            zz = 1352.0 + (z - 1352.0) * wing
            row_out.append(b.point(collar_pt(zz, a, 2.8)))
            row_in.append(b.point(collar_pt(zz, a, -2.2)))
        collar_grid_out.append("[" + ",".join(row_out) + "]")
        collar_grid_in.append("[" + ",".join(row_in) + "]")

    b.part("collar_outer", "sheet([" + ",".join(collar_grid_out) + "],t=0.0042) | smooth(angle=55)", "obsidian", "chest")
    b.part("collar_lining", "sheet([" + ",".join(collar_grid_in) + "],t=0.0032) | smooth(angle=55)", "cape_red", "chest")

    rim_pts = []
    for j in range(29):
        u = j / 28.0
        a = 1.02 + (2 * pi - 2.04) * u
        back_dip = 0.90 * exp(-((a - pi) / 0.62) ** 2)
        front_taper = 0.36 * exp(-((abs(a - pi) - 1.98) / 0.34) ** 2)
        wing = max(0.08, 1.0 - back_dip - front_taper)
        zz = 1352.0 + 215.0 * wing
        rim_pts.append(collar_pt(zz, a, 0.5))
    b.line("collar_rim", rim_pts, 3.2, "dark_steel", "chest")

    # Sweeping ragged torn cape: 6-7 deep real folds, deep red lining visible from front/float,
    # near-black back with fold highlights, continuous genuinely ragged torn lower edge (no clipped side flaps)
    _hem_anchors = [
        (0.00, 520.0), (0.04, 340.0), (0.08, 465.0), (0.13, 235.0), (0.18, 410.0),
        (0.24, 210.0), (0.30, 375.0), (0.37, 175.0), (0.43, 345.0), (0.50, 155.0),
        (0.57, 355.0), (0.63, 185.0), (0.70, 385.0), (0.76, 220.0), (0.82, 420.0),
        (0.87, 250.0), (0.92, 475.0), (0.96, 350.0), (1.00, 530.0),
    ]

    def cape_hem_z(u: float) -> float:
        for (u0, z0), (u1, z1) in zip(_hem_anchors, _hem_anchors[1:]):
            if u <= u1:
                t = (u - u0) / max(1e-6, u1 - u0)
                return z0 + (z1 - z0) * t
        return _hem_anchors[-1][1]

    def cape_pt(t_z: float, u: float, d: float = 0.0):
        c = 2.0 * u - 1.0  # -1..+1
        edge_drop = 28.0 * (c * c)
        z_top = 1364.0 - edge_drop
        z_hem = cape_hem_z(u)
        z = z_top - (z_top - z_hem) * t_z

        # Wide flared cape sweeping forward around sides so red lining frames front cleanly
        half_w = 160.0 + 380.0 * (t_z ** 0.74)
        # 6-7 deep sculptural folds across the cape back & lining
        phase = u * pi * 6.5 - 0.16 * sin(u * pi * 2.0)
        fold_depth = (3.5 + 36.0 * (t_z ** 0.74)) * sin(phase)
        x = c * half_w

        # Clear shoulder/back plates cleanly while keeping center back low enough for back hair drape
        y_top = 112.0 - 118.0 * (c * c)
        wing_wrap = -46.0 * (c * c) * t_z
        arch = 28.0 * (1.0 - c * c)
        sh_clear = 12.0 * sin(min(1.0, t_z / 0.35) * pi) * (c * c)
        y = y_top + 132.0 * (t_z ** 0.96) + arch * (0.38 + 0.62 * t_z) + wing_wrap + sh_clear + fold_depth + d
        return x, y, z

    cape_out_grid = []
    cape_in_grid = []
    nz, nu = 15, 61
    for iz in range(nz):
        tz = iz / (nz - 1)
        row_o, row_i = [], []
        for iu in range(nu):
            u = iu / (nu - 1)
            row_o.append(b.point(cape_pt(tz, u, 2.2)))
            row_i.append(b.point(cape_pt(tz, u, -2.2)))
        cape_out_grid.append("[" + ",".join(row_o) + "]")
        cape_in_grid.append("[" + ",".join(row_i) + "]")

    cape_bones = "cape_l cape cape_r"
    b.part("cape_outer", "sheet([" + ",".join(cape_out_grid) + "],t=0.0012) | smooth(angle=65)", "cape_out", cape_bones)
    b.part("cape_lining", "sheet([" + ",".join(cape_in_grid) + "],t=0.0012) | smooth(angle=65)", "cape_red", cape_bones)

    # Sides: bold dark-steel trimmed chest, pauldrons, hips, thighs, greaves & continuous gloved hands
    for s, h in SIDES:
        arm, leg, boot = "arm_" + h, "leg_" + h, "boot_" + h

        def plate(name, base, rows, mat="armor", lift=5, th=4, n=16, ribs=False):
            panel(name + "_" + h, base, [(z, s * l, s * r) for z, l, r in rows], mat, lift, th, n, ribs)

        def trim(name, base, path, mat="dark_steel", r=3.2, d=9):
            strip(name + "_" + h, base, [(s * a, z) for a, z in path], r, d, mat)

        # Spiked pauldrons: cap + two overlapping lames
        at_arm = b.surfaces[arm][0]
        plate("sh_cap", arm, [(1310, -0.85, 2.85), (1345, -0.95, 2.95), (1368, -0.55, 2.55)], "armor", 13, 6.5, 20)
        plate("sh_lame1", arm, [(1278, -0.95, 2.95), (1314, -1.00, 3.00), (1332, -0.75, 2.75)], "obsidian", 10, 6.0, 20)
        plate("sh_lame2", arm, [(1246, -0.90, 2.90), (1280, -0.95, 2.95), (1296, -0.70, 2.70)], "armor", 8, 5.5, 20)
        trim("sh_cap_rim", arm, [(a, 1312) for a in (-0.8, 0.0, 0.8, 1.6, 2.4)], "violet_steel", 2.2, 16)
        trim("sh_lame1_rim", arm, [(a, 1280) for a in (-0.9, 0.0, 0.9, 1.8, 2.7)], "violet_steel", 2.0, 13)
        trim("sh_lame2_rim", arm, [(a, 1248) for a in (-0.85, 0.0, 0.85, 1.7, 2.5)], "violet_steel", 2.0, 11)
        for k, (zp, ang, out_x, up_z) in enumerate(
            [(1332, 1.56, 32, 34), (1322, 1.36, 38, 18), (1322, 1.78, 36, 18)]
        ):
            bx, by, bz = at_arm(zp, s * ang, 14)
            _spike(
                b,
                f"sh_spike{k}_{h}",
                (bx, by, bz),
                (bx + s * out_x, by, bz + up_z),
                4.2,
                "silver",
                "upperarm_" + h,
            )

        # Full closed upper-arm and forearm gauntlets (black-violet & black metal)
        panel("upperarm_gauntlet_" + h, arm, [(1080, -3.12, 3.12), (1260, -3.12, 3.12)], "armor", 7.0, 6.0, 32)
        trim("upperarm_edge_top_" + h, arm, [(a, 1256) for a in (-3.0, -2.0, -1.0, 0.0, 1.0, 2.0, 3.0)], "violet_steel", 2.2, 10.5)
        plate("elbow_cap", arm, [(1058, -1.25, 1.25), (1088, -1.35, 1.35), (1108, -1.05, 1.05)], "obsidian", 10.0, 6.0, 20)
        trim("elbow_cap_rim", arm, [(a, 1060) for a in (-1.2, -0.6, 0.0, 0.6, 1.2)], "violet_steel", 2.0, 13)
        panel("forearm_gauntlet_" + h, arm, [(804, -3.12, 3.12), (1076, -3.12, 3.12)], "obsidian", 8.0, 6.5, 32)
        plate("forearm_plate", arm, [(842, -0.75, 0.75), (936, -0.88, 0.88), (1032, -0.72, 0.72)], "armor", 12.0, 6.0, 18)
        trim("glove_top_edge", arm, [(a, 1072) for a in (-3.0, -2.0, -1.0, 0.0, 1.0, 2.0, 3.0)], "violet_steel", 2.4, 11.5)
        trim("forearm_plate_rim", arm, [(-0.72, 844), (0.0, 838), (0.72, 844), (0.85, 936), (0.70, 1030), (-0.70, 1030), (-0.85, 936), (-0.72, 844)], "violet_steel", 2.0, 15.5)

        # Continuous gloved hand & tapered fingers
        _gauntlet_hand(b, s, h)

        # Closed dark flexible under-layer + thick black-violet hip plates, thigh plates, knee caps and greaves
        panel("thigh_band_" + h, leg, [(420, -3.12, 3.12), (862, -3.12, 3.12)], "thigh_band", 2.0, 2.5, 40)
        plate("hip_plate", torso, [(842, 0.95, 2.25), (904, 0.90, 2.30), (940, 1.05, 2.15)], "armor", 10.5, 6.5, 20)
        trim("hip_plate_rim", torso, [(0.98, 846), (1.60, 842), (2.22, 846), (2.26, 904), (2.12, 936), (1.08, 936), (0.94, 904), (0.98, 846)], "violet_steel", 2.1, 14.5)

        # Full closed thigh plates wrapping cleanly around the thigh
        plate("thigh_plate", leg, [(492, -0.78, 0.78), (595, -0.92, 0.92), (710, -0.82, 0.82), (748, -0.68, 0.68)], "armor", 10.0, 6.5, 20)
        trim("thigh_plate_rim", leg, [(-0.74, 496), (0.0, 488), (0.74, 496), (0.88, 595), (0.78, 708), (0.0, 748), (-0.78, 708), (-0.88, 595), (-0.74, 496)], "violet_steel", 2.1, 14.0)

        # Knee cap (closed curved plate overlapping thigh and greave)
        plate("knee_cap", leg, [(406, -0.95, 0.95), (446, -1.12, 1.12), (488, -0.86, 0.86)], "obsidian", 12.0, 6.5, 20)
        trim("knee_cap_rim", leg, [(-0.92, 410), (0.0, 404), (0.92, 410), (1.08, 446), (0.0, 490), (-1.08, 446), (-0.92, 410)], "violet_steel", 2.0, 16.0)

        # Closed greave wrapping shin & calf + sculpted front shield
        plate("greave", boot, [(106, -1.45, 1.45), (288, -1.55, 1.55), (400, -1.42, 1.42), (424, -1.10, 1.10)], "obsidian", 8.5, 6.0, 22)
        plate("greave_shield", boot, [(124, -0.52, 0.52), (260, -0.80, 0.80), (370, -0.74, 0.74), (396, -0.45, 0.45)], "armor", 12.0, 6.0, 16)
        trim("shin_plate_rim", boot, [(-0.50, 128), (0.50, 128), (0.78, 260), (0.72, 370), (0.0, 396), (-0.72, 370), (-0.78, 260), (-0.50, 128)], "violet_steel", 2.0, 15.5)
        trim("greave_spine", boot, [(0.0, 118), (0.0, 400)], "violet_steel", 2.4, 16.0)
        trim("ankle_strap", boot, [(-1.3, 120), (0.0, 112), (1.3, 120)], "violet_steel", 2.6, 13.0)
        plate("foot_cap", boot, [(30, -1.18, 1.18), (56, -1.00, 1.00), (78, -0.72, 0.72)], "armor", 6.5, 4.5, 14)
        # Slim stiletto heel
        b.part(
            "heel_block_" + h,
            f"frustum({11.0 * b.scale:.6f},{6.0 * b.scale:.6f},{68.0 * b.scale:.6f},segs=8)"
            f" | move({s * 88.0 * b.scale:.6f},{45.0 * b.scale:.6f},{34.0 * b.scale:.6f}) | smooth(angle=45)",
            "obsidian",
            "foot_" + h,
        )


def _hair_and_mask():
    """Return head hair_style callback building broad smooth layered blonde hair + Malice spiked crown half-mask."""

    def style(mat, loft, line, section, depth, rng, patch):
        # 1. Matte honey-blonde locks (3 close tones for strand separation)
        shades = [
            (0.58, 0.46, 0.27),  # matte warm honey blonde
            (0.49, 0.38, 0.22),  # mid honey blonde
            (0.41, 0.32, 0.18),  # darker undertone honey blonde
        ]
        for idx, col in enumerate(shades):
            mat(f"blonde{idx}", col, 0.72)

        # Fitted black helmet dome (replaces bare tan hair_cap) with lower edge behind ears and at nape
        cap_rings = []
        for z in (122, 136, 150, 165, 180, 194, 206, 218, 228, 238, 248, 256, 264, 272, 279, 285, 290, 294, 298, 300):
            a, f, b_d = section(min(293, z))
            ring = []
            for j in range(64):
                ang = 2 * pi * j / 64
                co = cos(ang)
                x = a * sin(ang)
                d = depth(x, min(293, z)) if co > 0 else (f - b_d) / 2 + (f + b_d) * co / 2
                if z < 195:
                    back_only = max(0.0, min(1.0, (-co - 0.02) / 0.32))
                    off = back_only * 7.2 - (1.0 - back_only) * 4.5
                else:
                    crown_fade = max(0.0, min(1.0, (252.0 - z) / 24.0))
                    front_tuck = max(0.0, min(1.0, (co + 0.05) / 0.35)) * crown_fade
                    off = (1.0 - front_tuck) * 7.4 * min(1.0, (303.0 - z) / 9.0) - front_tuck * 4.0
                ring.append((x + off * sin(ang), -d - off * co))
            cap_rings.append((z, ring))
        mat("mask_blk", (0.012, 0.011, 0.018), 0.24, ",metallic=0.7")
        mat("helmet_violet_steel", (0.30, 0.14, 0.52), 0.27, ",metallic=0.75")
        loft("hair_cap", cap_rings, "mask_blk")

        # Clean violet-steel lower edge trim at nape (stray violet pegs removed)
        nape_pts = []
        for j in range(33):
            ang = 1.65 + (2.0 * pi - 3.30) * (j / 32.0)
            z_n = 152.0 - 22.0 * exp(-((ang - pi) / 0.85) ** 2)
            a_n, f_n, b_n = section(min(293.0, z_n))
            co = cos(ang)
            d_n = (f_n - b_n) / 2.0 + (f_n + b_n) * co / 2.0
            nape_pts.append(((a_n + 7.8) * sin(ang), -d_n - 7.8 * co, z_n))
        line("helmet_lower_trim", nape_pts, 2.4, "helmet_violet_steel", "head")

        # Helper to emit thin flattened tapered locks (no round rods) with visible S-waves (20-40 mm offset, 2 bends)
        def tube_lock(name: str, spine_pts, half_widths, half_thicks, material: str, bone: str,
                      normal_bias=(0.0, 1.0, 0.0), wave_amp: float = 0.0, wave_phase: float = 0.0,
                      n_u: int = 5) -> None:
            rows = []
            nbx, nby, nbz = normal_bias
            n_t = len(spine_pts)
            waved_pts = []
            for it, (cx, cy, cz) in enumerate(spine_pts):
                t = it / max(1, n_t - 1)
                sw = wave_amp * sin(3.0 * pi * t + wave_phase) * (0.12 + 0.88 * t)
                waved_pts.append((cx + sw, cy, cz))
            for it, ((cx, cy, cz), hw, ht) in enumerate(zip(waved_pts, half_widths, half_thicks)):
                hw = max(hw, 1.2)
                ht = max(ht, hw * 0.24)
                p_prev = waved_pts[max(0, it - 1)]
                p_next = waved_pts[min(n_t - 1, it + 1)]
                tx, ty, tz = p_next[0] - p_prev[0], p_next[1] - p_prev[1], p_next[2] - p_prev[2]
                t_len = max(1e-5, sqrt(tx * tx + ty * ty + tz * tz))
                tx, ty, tz = tx / t_len, ty / t_len, tz / t_len
                wx = ty * nbz - tz * nby
                wy = tz * nbx - tx * nbz
                wz = tx * nby - ty * nbx
                w_len = max(1e-5, sqrt(wx * wx + wy * wy + wz * wz))
                wx, wy, wz = wx / w_len, wy / w_len, wz / w_len
                nx = wy * tz - wz * ty
                ny = wz * tx - wx * tz
                nz = wx * ty - wy * tx
                row = []
                for iu in range(n_u):
                    # Flattened tapered ribbon arc (not a round rod)
                    u_f = -1.0 + 2.0 * iu / max(1, n_u - 1)
                    arch = 1.0 - u_f * u_f
                    row.append((
                        cx + wx * hw * u_f + nx * ht * arch,
                        cy + wy * hw * u_f + ny * ht * arch,
                        cz + wz * hw * u_f + nz * ht * arch,
                    ))
                rows.append(row)
            patch(name, rows, material, bone, th=0.18)

        # Crown locks deleted: fitted black helmet now covers the entire top and back of the head.

        # 32 overlapping long hair locks with visible S-waves (20-40 mm, two bends) and pointed ends.
        # Back & side locks kept clear of torso front so no tips poke through the belly!
        back_specs = [
            ("hair_back_c",   0.0,  -22.0, -4.0, 272.0, -278.0, 22.0, 5.8, "blonde0", 26.0, 0.0, (0.0, 1.0, 0.25)),
            ("hair_back_l", -14.0,  -56.0, -8.0, 270.0, -258.0, 18.0, 4.8, "blonde1",-24.0, 0.7, (-0.18, 0.96, 0.26)),
            ("hair_back_r",  14.0,   12.0, -8.0, 270.0, -262.0, 20.0, 5.2, "blonde2", 25.0, 1.1, (0.18, 0.96, 0.26)),
            ("hair_back_l2",-28.0,  -82.0,-12.0, 268.0, -242.0, 16.0, 4.4, "blonde0", 28.0, 1.4, (-0.34, 0.92, 0.22)),
            ("hair_back_r2", 28.0,   38.0,-10.0, 268.0, -244.0, 17.0, 4.6, "blonde1",-23.0, 1.8, (0.34, 0.92, 0.22)),
            ("hair_back_l3",-44.0,  -98.0,-20.0, 262.0, -222.0, 14.0, 3.8, "blonde2",-22.0, 2.1, (-0.48, 0.85, 0.18)),
            ("hair_back_r3", 44.0,   64.0,-16.0, 262.0, -218.0, 15.0, 4.0, "blonde0", 22.0, 2.4, (0.48, 0.85, 0.18)),
        ]
        # Add 15 extra overlapping back locks across the full width
        for bi in range(15):
            u_b = (bi / 14.0) * 2.0 - 1.0  # -1..+1
            x0 = u_b * 52.0
            x1 = u_b * 108.0 + (8.0 if bi % 2 == 0 else -8.0)
            z_bot = -215.0 - 52.0 * (1.0 - abs(u_b)) - (bi % 3) * 10.0
            wamp = (22.0 + (bi % 4) * 5.0) * (1.0 if bi % 2 == 0 else -1.0)
            back_specs.append((
                f"hair_long_b{bi:02d}",
                x0,
                x1,
                -8.0 - (bi % 3) * 4.0,
                266.0,
                z_bot,
                14.5,
                3.8,
                f"blonde{bi % 3}",
                wamp,
                bi * 0.45,
                (u_b * 0.42, 0.90, 0.20),
            ))
        for lname, x0, x1, dy, z_top, z_bot, bw, bt, bmat, wamp, wph, nbias in back_specs:
            n_seg = 9
            pts, ws, ts = [], [], []
            for i in range(n_seg):
                t = i / (n_seg - 1)
                z = z_top + (z_bot - z_top) * t
                x = x0 + (x1 - x0) * (t ** 0.75)
                if t < 0.18:
                    u = t / 0.18
                    y = 20.0 + (78.0 + dy) * (u ** 0.85)
                else:
                    tt = (t - 0.18) / 0.82
                    y = 98.0 + dy + 42.0 * (tt ** 0.6) + 22.0 * (tt ** 1.5)
                if i == 0:
                    scale = 0.25
                elif t < 0.68:
                    scale = 1.0 - 0.12 * t
                else:
                    scale = max(0.06, (1.0 - t) / 0.32)
                pts.append((x, y, z))
                ws.append(bw * scale)
                ts.append(bt * scale)
            tube_lock(lname, pts, ws, ts, bmat, "hair_back", nbias, wamp, wph, n_u=4)

        # Side locks (5 per side = 10 total): kept beside shoulders/chest (never poking through belly)
        for s, h in SIDES:
            fwd_shift = -46.0 if s < 0 else -42.0
            side_specs = [
                (f"hair_mid_{h}",   46.0, 92.0, -6.0, fwd_shift,       258.0, -220.0, 19.0, 4.8, "blonde0", s * 24.0, 0.4, (s * 0.86, 0.48, 0.10)),
                (f"hair_mid_{h}2",  50.0, 96.0,  6.0, fwd_shift + 16.0, 254.0, -206.0, 15.5, 4.0, "blonde1",-s * 22.0, 1.2, (s * 0.78, 0.62, 0.10)),
                (f"hair_mid_{h}3",  42.0, 88.0,-14.0, fwd_shift - 4.0,  252.0, -228.0, 14.5, 3.8, "blonde2", s * 26.0, 1.9, (s * 0.90, 0.36, 0.08)),
                (f"hair_long_{h}4", 48.0,104.0,  0.0, fwd_shift + 8.0,  256.0, -214.0, 14.0, 3.6, "blonde1", s * 28.0, 2.5, (s * 0.84, 0.52, 0.10)),
            ]
            for lname, x0, x1, y0, y1, z_top, z_bot, bw, bt, bmat, wamp, wph, nbias in side_specs:
                n_seg = 9
                pts, ws, ts = [], [], []
                for i in range(n_seg):
                    t = i / (n_seg - 1)
                    z = z_top + (z_bot - z_top) * t
                    x = s * (x0 + (x1 - x0) * sin(pi * 0.52 * (t ** 0.55)))
                    y = y0 + (y1 - y0) * (t ** 1.05)
                    if i == 0:
                        scale = 0.25
                    elif t < 0.68:
                        scale = 1.0 - 0.12 * t
                    else:
                        scale = max(0.06, (1.0 - t) / 0.32)
                    pts.append((x, y, z))
                    ws.append(bw * scale)
                    ts.append(bt * scale)
                tube_lock(lname, pts, ws, ts, bmat, "hair_" + h, nbias, wamp, wph, n_u=4)

            # Face-framing lock per side with pointed S-wave tip, routed OUTSIDE shoulders & away from belly
            n_seg = 9
            pts, ws, ts = [], [], []
            for i in range(n_seg):
                t = i / (n_seg - 1)
                z = 238.0 + (-176.0 - 238.0) * t
                x = s * (42.0 + 56.0 * sin(pi * 0.58 * t))
                y = -20.0 + (-44.0 if s < 0 else -42.0) * (t ** 1.1)
                if i == 0:
                    scale = 0.25
                elif t < 0.68:
                    scale = 1.0 - 0.10 * t
                else:
                    scale = max(0.06, (1.0 - t) / 0.32)
                pts.append((x, y, z))
                ws.append(15.0 * scale)
                ts.append(3.8 * scale)
            tube_lock(f"hair_front_{h}", pts, ws, ts, "blonde0", "hair_" + h, (s * 0.78, -0.60, 0.08), s * 22.0, 0.5, n_u=4)

        # 2. Sharp angular Malice half-mask & 7-spike crown (clean brow cover, zero yellow brow leak!)
        mat("mask_steel", (0.28, 0.31, 0.37), 0.24, ",metallic=0.88")
        mat("mask_slv", (0.58, 0.62, 0.70), 0.20, ",metallic=0.90")

        def surf_pt(x: float, z: float, lift: float = 2.0):
            a, _, _ = section(z)
            x = max(-a * 0.93, min(a * 0.93, x))
            d = depth(x, z)
            ddx, ddy = _adult_face_delta(x, -d, z)
            return x + ddx, -d + ddy - lift, z

        def brow_z_bounds(u: float) -> tuple[float, float]:
            # Clean fierce orbital arch covering eyebrows completely while framing slanted eyes crisply
            eye_arch = 12.8 * exp(-((abs(u) - 0.50) / 0.23) ** 2)
            nose_dip = 16.0 * exp(-(u / 0.14) ** 2)
            temple_flare = 8.0 * max(0.0, (abs(u) - 0.72) / 0.28) ** 1.3
            z_lo = 175.0 + eye_arch - nose_dip - temple_flare * 0.4
            z_hi = 272.0 - 30.0 * (u * u) + 10.0 * temple_flare * 0.15
            return z_lo, z_hi

        brow_rows = []
        for iz in range(15):
            v = iz / 14.0
            row = []
            for ix in range(-22, 23):
                u = ix / 22.0
                z_lo, z_hi = brow_z_bounds(u)
                z = z_lo + (z_hi - z_lo) * v
                a_z, _, _ = section(z)
                x = u * min(67.5, a_z * 0.945)
                lift = 2.5 + 1.5 * sin(v * pi)
                row.append(surf_pt(x, z, lift))
            brow_rows.append(row)
        patch("mask_brow", brow_rows, "mask_blk", th=1.6)

        brow_edge = []
        for ix in range(-19, 20):
            u = ix / 22.0
            z_lo, _ = brow_z_bounds(u)
            a_z, _, _ = section(z_lo)
            brow_edge.append(surf_pt(u * min(67.5, a_z * 0.945), z_lo, 3.8))
        line("mask_brow_rim", brow_edge, 1.4, "mask_steel")
        line("mask_nose_spine", [surf_pt(0.0, z, 4.0) for z in (152, 166, 182, 200, 224)], 1.25, "mask_slv")

        # Sleek diagonal cheek-wing straps meeting seamlessly at nose bridge (x=0) & sweeping up to temples
        for s, h in SIDES:
            wing_rows = []
            for iv in range(6):
                v = iv / 5.0
                row = []
                for iu in range(13):
                    u = iu / 12.0
                    x = s * (63.5 * u)
                    z_bot = 148.0 + 27.0 * (u ** 1.08) - 4.0 * sin(u * pi)
                    width = 8.0 + 4.8 * (u ** 1.4) - 2.6 * exp(-((u - 0.45) / 0.22) ** 2)
                    z = z_bot + width * v
                    row.append(surf_pt(x, z, 2.5))
                wing_rows.append(row)
            patch(f"mask_wing_{h}", wing_rows, "mask_blk", th=2.0)
            line(
                f"mask_wing_rim_{h}",
                [
                    surf_pt(
                        s * (63.5 * (iu / 12.0)),
                        148.0 + 27.0 * ((iu / 12.0) ** 1.08) - 4.0 * sin((iu / 12.0) * pi),
                        3.5,
                    )
                    for iu in range(13)
                ],
                1.25,
                "mask_steel",
            )

        # Crown headband + 7 sharp radiating metallic spikes
        band_pts = [
            surf_pt(66.0 * sin(a), 226.0 - 12.0 * abs(sin(a)), 3.9)
            for a in (-1.35 + 2.7 * i / 20 for i in range(21))
        ]
        line("mask_crown_band", band_pts, 3.3, "mask_steel")

        spike_specs = [
            (0.0, 232.0, 0.0, -58.0, 304.0, 6.2),
            (-0.42, 228.0, -37.0, -50.0, 286.0, 5.2),
            (0.42, 228.0, 37.0, -50.0, 286.0, 5.2),
            (-0.84, 222.0, -67.0, -38.0, 265.0, 4.7),
            (0.84, 222.0, 67.0, -38.0, 265.0, 4.7),
            (-1.22, 212.0, -88.0, -20.0, 240.0, 4.3),
            (1.22, 212.0, 88.0, -20.0, 240.0, 4.3),
        ]
        choker_specs = [
            (53 * sin(ang), 2 - 51 * cos(ang), 42.0, 74 * sin(ang), 2 - 72 * cos(ang), 44.0, 3.4)
            for ang in (-0.85, -0.42, 0.0, 0.42, 0.85)
        ]

        line(
            "choker",
            [(52 * sin(i * pi / 16), 2 - 50 * cos(i * pi / 16), 42) for i in range(33)],
            4.2,
            "mask_blk",
            "neck",
        )
        style._spikes = []
        k_scale = PORTRAIT_BASE["head_height"] / 0.224
        for idx, (ang, z0, tx, ty, tz, r_b) in enumerate(spike_specs):
            bx, by, bz = surf_pt(63.0 * sin(ang), z0, 3.0)
            style._spikes.append((f"mask_spike_{idx}", (bx, by, bz), (tx, ty, tz), r_b, "mask_slv", "head", k_scale))
        for idx, (bx, by, bz, tx, ty, tz, r_b) in enumerate(choker_specs):
            style._spikes.append((f"choker_spike_{idx}", (bx, by, bz), (tx, ty, tz), r_b, "mask_slv", "neck", k_scale))

    style._spikes = []
    return style


def body_text() -> str:
    raw = build_body(
        dict(
            prefix=PREFIX,
            height=HEIGHT,
            shoulder_width=0.350,
            waist=0.200,
            hip=0.320,
            limb_thickness=0.88,
            materials=MATERIALS,
            suit=_suit,
        )
    )
    lines = []
    for line in raw.splitlines():
        if line.startswith(f"{PREFIX}_m_boot_"):
            line = line.replace(f"{PREFIX}_a_armor", f"{PREFIX}_a_obsidian")
        lines.append(line)
    return re.sub(r"(-?\d+\.\d{4})\d+", r"\1", "\n".join(lines) + "\n")


def portrait_head(face_controls: dict, pupils_return: float) -> str:
    style_cb = _hair_and_mask()
    raw = build_head(
        dict(
            PORTRAIT_BASE,
            controls=face_controls,
            hair_style=style_cb,
        )
    )
    w_scale = PORTRAIT_BASE["face_width"] / 0.139
    k_scale = PORTRAIT_BASE["head_height"] / 0.224

    # Add dedicated hair lift bones parented to head (for slam & floating lift)
    def hpt(x_mm, y_mm, z_mm):
        return f"({x_mm * w_scale * 0.001:.6f},{y_mm * k_scale * 0.001:.6f},{z_mm * k_scale * 0.001:.6f})"

    extra_bones = [
        f'bone(name="{PREFIX}_b_hair_back",at={hpt(0.0, 90.0, 125.0)},to={hpt(0.0, 130.0, -195.0)},parent="{PREFIX}_b_head")',
        f'bone(name="{PREFIX}_b_hair_l",at={hpt(-68.0, 0.0, 155.0)},to={hpt(-110.0, -20.0, -180.0)},parent="{PREFIX}_b_head")',
        f'bone(name="{PREFIX}_b_hair_r",at={hpt(68.0, 0.0, 155.0)},to={hpt(110.0, -20.0, -180.0)},parent="{PREFIX}_b_head")',
    ]

    spike_lines = []
    for name, b_xyz, t_xyz, r_b, mat_name, bone, k_sc in getattr(style_cb, "_spikes", []):
        bx, by, bz = b_xyz[0] * w_scale * 0.001, b_xyz[1] * k_sc * 0.001, b_xyz[2] * k_sc * 0.001
        tx, ty, tz = t_xyz[0] * w_scale * 0.001, t_xyz[1] * k_sc * 0.001, t_xyz[2] * k_sc * 0.001
        dx, dy, dz = tx - bx, ty - by, tz - bz
        L = max(1e-6, sqrt(dx * dx + dy * dy + dz * dz))
        az = degrees(atan2(dy, dx))
        tilt = degrees(atan2(hypot(dx, dy), dz))
        mx, my, mz = (bx + tx) * 0.5, (by + ty) * 0.5, (bz + tz) * 0.5
        r_m = r_b * k_sc * 0.001
        spike_lines.append(
            f'{PREFIX}_m_{name} = frustum({r_m:.6f},{r_m * 0.08:.6f},{L:.6f},segs=8)'
            f' | rot(0,{tilt:.3f},0) | rot(0,0,{az:.3f})'
            f' | move({mx:.6f},{my:.6f},{mz:.6f}) | smooth(angle=45) | mat("{PREFIX}_a_{mat_name}")'
        )
        spike_lines.append(
            f'skin(part="{PREFIX}_m_{name}",bones=["{PREFIX}_b_{bone}"],max_influences=1,skinning="dqs")'
        )

    # Inject extra hair bones right after head bone
    lines_raw = raw.splitlines()
    injected = []
    for row in lines_raw:
        injected.append(row)
        if row.startswith(f'bone(name="{PREFIX}_b_head"'):
            injected.extend(extra_bones)
    raw = "\n".join(injected) + "\n" + "\n".join(spike_lines) + "\n"

    out = []
    p = max(0.0, min(1.0, pupils_return))
    empty_eye = (0.76, 0.83, 0.90)
    for row in raw.splitlines():
        if p < 0.5 and re.search(rf"{PREFIX}_m_(iris_|gold_|black_|rim_|catch)", row):
            continue
        # Sculpt ms_m_portrait adult facial geometry
        if row.startswith(f"{PREFIX}_m_portrait = loft("):
            row = _sculpt_portrait_line(row)
        # Make upper lash line crisper/more adult
        if row.startswith(f"{PREFIX}_m_lash_"):
            row = row.replace("r=0.00056", "r=0.00076").replace("r=0.00054", "r=0.00076")
        # Blend hair lock skinning smoothly between head (roots) and hair_* lift bones (tips)
        if row.startswith('skin(part="ms_m_hair_') and not row.startswith('skin(part="ms_m_hair_cap"'):
            m_bone = re.search(r'bones=\["(ms_b_hair_[^"]+)"\]', row)
            if m_bone:
                hb = m_bone.group(1)
                row = f'skin(part="{row.split(chr(34))[1]}",bones=["{PREFIX}_b_head","{hb}"],max_influences=2,method="distance",skinning="dqs")'
        if row.startswith("mat_def("):
            mat_name = row.split('"')[1]
            short = mat_name.removeprefix(f"{PREFIX}_a_")
            if short == "brow":
                row = f'mat_def("{mat_name}",color=(0.14,0.11,0.09),roughness=0.52)'
            elif short == "hair":
                row = f'mat_def("{mat_name}",color=(0.04,0.035,0.038),roughness=0.45)'
            elif short == "sclera":
                if p < 0.5:
                    row = (
                        f'mat_def("{mat_name}",color={empty_eye},roughness=0.14,'
                        f"emissive={empty_eye},emissive_strength={0.28 * (1.0 - p):.3f})"
                    )
                else:
                    row = f'mat_def("{mat_name}",color=(0.76,0.73,0.71),roughness=0.08)'
            elif short == "iris":
                col = tuple(round(a * (1.0 - p) + b * p, 4) for a, b in zip(empty_eye, (0.14, 0.36, 0.66)))
                row = f'mat_def("{mat_name}",color={col},roughness=0.08)'
            elif short == "gold":
                col = tuple(round(a * (1.0 - p) + b * p, 4) for a, b in zip(empty_eye, (0.26, 0.48, 0.70)))
                row = f'mat_def("{mat_name}",color={col},roughness=0.08)'
            elif short == "rim":
                col = tuple(round(a * (1.0 - p) + b * p, 4) for a, b in zip(empty_eye, (0.04, 0.12, 0.24)))
                row = f'mat_def("{mat_name}",color={col},roughness=0.08)'
        out.append(row)
    return _strip_r24_unsupported("\n".join(out))


def build(controls: dict | None = None) -> str:
    ctrls = dict(controls or {})
    expr_name = ctrls.pop("expression", None)
    merged = dict(EXPRESSIONS["blank"])
    if expr_name is not None:
        if expr_name not in EXPRESSIONS:
            raise ValueError(f"Unknown expression preset: {expr_name}")
        merged.update(EXPRESSIONS[expr_name])
    merged.update(ctrls)
    face = {k: v for k, v in merged.items() if k in CONTROLS}
    for h in "lr":
        key = "blink_" + h
        face[key] = 0.08 + 0.92 * face.get(key, 0.0)
    pupils = max(0.0, min(1.0, float(merged.get("pupils_return", 0.0))))
    joined = _strip_r24_unsupported(
        join(body_text(), portrait_head(face, pupils), NECK_HEIGHT, PREFIX)
    )
    # Apply female_pale skin textures only on portrait, ears, and 3 large skin parts (<=6 total)
    textured_parts = {
        f"{PREFIX}_m_portrait",
        f"{PREFIX}_m_ear_l",
        f"{PREFIX}_m_ear_r",
        f"{PREFIX}_m_neckline_skin",
        f"{PREFIX}_m_upperarm_skin_l",
        f"{PREFIX}_m_upperarm_skin_r",
    }
    skin_tex_def = (
        f'mat_def("{PREFIX}_a_skin",color=(1.0,1.0,1.0),metallic=0.0,roughness=0.75,'
        'base_color_tex="female_pale_col.png",'
        'normal_tex="female_pale_nrm.png",normal_scale=0.22,'
        'orm_tex="female_pale_orm.png")'
    )
    skin_flat_def = (
        f'mat_def("{PREFIX}_a_skin_flat",color=(0.74,0.62,0.58),roughness=0.75)'
    )
    out_lines = []
    # Hoist ms_a_skin and ms_a_skin_flat definitions to the very top so body parts
    # (neckline_skin, upperarm_skin_l/r) never fall back to a default white material.
    inserted_skin_defs = False
    for ln in joined.splitlines():
        if not inserted_skin_defs and ln.startswith("mat_def("):
            out_lines.append(skin_flat_def)
            out_lines.append(skin_tex_def)
            inserted_skin_defs = True
        if ln.startswith(f'mat_def("{PREFIX}_a_skin",'):
            continue
        elif f'mat("{PREFIX}_a_skin")' in ln or f'mat("{PREFIX}_a_skin_hand")' in ln:
            part_name = ln.split("=", 1)[0].strip()
            if part_name in textured_parts and "uv_project(" not in ln:
                ln = re.sub(
                    rf'\|\s*mat\("{PREFIX}_a_(?:skin|skin_hand)"\)',
                    f'| uv_project(mode="cylindrical",scale=5.0) | mat("{PREFIX}_a_skin")',
                    ln,
                )
            else:
                ln = ln.replace(f'mat("{PREFIX}_a_skin")', f'mat("{PREFIX}_a_skin_flat")')
            out_lines.append(ln)
        else:
            out_lines.append(ln)
    return "\n".join(out_lines) + "\n"


def preview_scene(
    name: str,
    pose_name: str = "neutral",
    expr_name: str = "blank",
    controls_override: dict | None = None,
    include_asset: str | None = None,
) -> str:
    """Build an R24 Vulkan-safe 540x960 preview scene."""
    views = {
        "front": ((0.0, -3.25, 0.96), (0.0, 0.0, 0.88), 32, (0.24, 0.88, -0.40), (1.0, 0.97, 0.95), 4.0),
        "side": ((3.15, -0.45, 0.96), (0.0, 0.0, 0.88), 32, (-0.82, 0.34, -0.46), (1.0, 0.97, 0.95), 3.7),
        "back": ((0.0, 3.25, 0.96), (0.0, 0.0, 0.88), 32, (-0.32, -0.82, -0.48), (1.0, 0.97, 0.95), 3.8),
        "face_close": ((0.0, -0.76, 1.59), (0.0, 0.0, 1.57), 24, (0.22, 0.90, -0.36), (0.96, 0.97, 1.0), 3.5),
        "hand_close": ((0.14, -1.55, 1.55), (0.09, -0.10, 1.52), 36, (-0.18, 0.94, -0.28), (1.0, 0.98, 0.96), 4.2),
        "float_pose": ((-1.18, -3.28, 1.00), (0.0, 0.02, 0.94), 35, (0.28, 0.90, -0.32), (0.94, 0.97, 1.0), 4.0),
        "slam_pose": ((-1.68, -3.12, 0.98), (0.04, -0.15, 0.88), 36, (0.28, 0.90, -0.34), (0.94, 0.97, 1.0), 4.0),
    }
    eye, target, fov, sun_dir, sun_col, sun_int = views[name]
    pose = dict(POSES[pose_name])
    expr = dict(EXPRESSIONS[expr_name])
    if controls_override:
        expr.update(controls_override)

    lines = []
    if include_asset and pose_name == "neutral" and expr_name == "blank" and not controls_override:
        lines.append(f'include "{include_asset}"')
    else:
        lines.append(build(expr))

    bg_pos = (0, -3.8, 1.0) if name == "back" else (-3.8, 0, 1.0) if name == "side" else (0, 2.8, 1.0)
    bg_size = (0.04, 10, 8) if name == "side" else (10, 0.04, 8)
    lines.extend(
        [
            'mat_def("ms_prev_bg", color=(0.17,0.19,0.24), roughness=0.95, emissive=(0.24,0.27,0.34), emissive_strength=1.0)',
            'mat_def("ms_prev_floor", color=(0.14,0.15,0.18), roughness=0.88, emissive=(0.11,0.12,0.14), emissive_strength=0.65)',
            f'ms_prev_backdrop = box{bg_size} | move{bg_pos} | flat() | mat("ms_prev_bg")',
            'ms_prev_ground = box(8.0,8.0,0.04) | move(0,0,-0.02) | flat() | mat("ms_prev_floor")',
        ]
    )
    for bname, rot in pose.items():
        lines.append(f'key(node="{PREFIX}_b_{bname}",t=0,rot={tuple(rot)})')
    lines.extend(
        [
            f"camera(eye={eye},target={target},fov={fov})",
            f'sun(name="ms_key",dir={sun_dir},color={sun_col},intensity={sun_int})',
            'post(exposure=1.24,tonemap="aces",bloom=0,vignette=0,grain=0,ao=0)',
        ]
    )
    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    asset = build({})
    (HERE / "malice_sue.sculta").write_text(asset, encoding="utf-8")
    (HERE / "preview_front.sculta").write_text(
        preview_scene("front", include_asset="malice_sue.sculta"), encoding="utf-8"
    )
    (HERE / "preview_side.sculta").write_text(
        preview_scene("side", include_asset="malice_sue.sculta"), encoding="utf-8"
    )
    (HERE / "preview_back.sculta").write_text(
        preview_scene("back", include_asset="malice_sue.sculta"), encoding="utf-8"
    )
    (HERE / "preview_face_blank.sculta").write_text(
        preview_scene("face_close", "neutral", "blank", include_asset="malice_sue.sculta"),
        encoding="utf-8",
    )
    (HERE / "preview_face_franklin.sculta").write_text(
        preview_scene("face_close", "neutral", "flicker_of_recognition"),
        encoding="utf-8",
    )
    (HERE / "preview_floating.sculta").write_text(
        preview_scene("float_pose", "floating_descent", "blank"),
        encoding="utf-8",
    )
    (HERE / "preview_slam.sculta").write_text(
        preview_scene("slam_pose", "two_handed_slam", "cold"),
        encoding="utf-8",
    )
    (HERE / "preview_tremble.sculta").write_text(
        preview_scene("hand_close", "still_trembling", "pain"),
        encoding="utf-8",
    )
    print(
        f"malice_sue.sculta: {len(asset)} chars, {len(asset.splitlines())} lines, "
        f"{asset.count('bone(')} bones, {asset.count('skin(')} parts"
    )
