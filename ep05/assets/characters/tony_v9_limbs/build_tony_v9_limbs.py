"""Tony Stark Silver Centurion armour — Lower half & forearms (tony_v9_limbs).

Keeps the exact head, neck, chest, shoulders, upper arms, bones, materials,
textures, scale (1.88m), and lighting from tony_v9/build_tony_v9.py (our copy),
and builds the limbs using Kang's surface/panel/strip/gauntlet method from
ep03/assets/kang/build_kang.py (read-only).
"""
from pathlib import Path
import sys
from math import cos, sin, pi
import numpy as np
from PIL import Image, ImageDraw

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]  # beneath-battleworld-archive/beneath-battleworld

sys.path.insert(0, str(ROOT / 'ep02/assets/human'))
from human_body import Body, tailoring, SIDES
from rebels import light as BASE_LIGHT
sys.path.pop(0)

DIGITS = ('index', 'middle', 'ring', 'little', 'thumb')

MATERIALS = dict(
    silver=(
        'color=(.72,.75,.80),roughness=.34,metallic=.90,'
        'normal_tex="silver_nrm.png",normal_scale=.55,'
        'roughness_tex="silver_rgh.png"'
    ),
    steel='color=(.32,.35,.40),roughness=.40,metallic=.85',
    gunmetal='color=(.042,.046,.054),roughness=.50,metallic=.72',
    hex_etch='color=(.018,.020,.026),roughness=.60,metallic=.45',
    hex_line='color=(.095,.105,.125),roughness=.44,metallic=.78',
    red='color=(.42,.038,.038),roughness=.28,metallic=.78',
    reactor='color=(.85,.97,1.0),emissive=(.45,.90,1.0),emissive_strength=4.2',
    reactor_rim='color=(.40,.78,.96),emissive=(.20,.72,1.0),emissive_strength=1.9',
)


def hex_weave(b, base, levels, columns, step, bone, z_min=935, z_max=1340, lift=1.8):
    """Kang-style hexagon weave on exposed dark gunmetal under-layer."""
    at = b.surfaces[base][0]
    pts_hex = [(2, 0), (1, 1), (-1, 1), (-2, 0), (-1, -1), (1, -1), (2, 0)]
    for i in columns:
        for j, z in enumerate(levels):
            if z + (i % 2) * 20 > z_max:
                continue
            for k, (f, r, m) in enumerate(((.95, .9, 'hex_etch'), (.72, .55, 'hex_line'))):
                path = []
                for (x, y), (u, v) in zip(pts_hex, pts_hex[1:]):
                    for l in range(3):
                        a = (i + f * (x + (u - x) * l / 3) / 3) * step
                        h = z + (i % 2) * 20 + f * (y + (v - y) * l / 3) * 20
                        path.append(at(min(max(h, z_min), z_max), a, lift))
                b.line(f'hex_{base}_{i + 6}_{j}_{k}', path + [path[0]], r, m, bone)


def build_gauntlet(b, s, h):
    """Kang's gauntlet() adapted to Iron Man Silver Centurion.
    Dark flexible under-glove, silver finger tiles, knuckle caps,
    layered armoured back plate, and glowing white-cyan palm repulsor.
    """
    hand = f'hand_{h}'
    arm = f'forearm_{h}'
    # Anchor centered around wrist of tony_v9 arm (s*246, 0, 1060) -> (s*282, -16, 845)
    wx, wy, wz = 282.0, -16.0, 845.0
    unit = 1000.0 * b.scale

    def pt(x, y, z):
        return (s * x, y, z)

    def oval(key, p, r, m='gunmetal', bone=hand):
        b.ball(f'{key}_{h}', pt(*p), tuple(r), m, bone)

    def line(key, path, r, m='steel', bone=hand):
        b.line(f'{key}_{h}', [pt(*p) for p in path], r, m, bone)

    def shell(key, rows, m='gunmetal', bone=hand, p=0.72, n=20, ridge=0.0):
        def power(v):
            return (1.0 if v >= 0 else -1.0) * abs(v) ** p
        rings = []
        for z, x, y, d, w in sorted(rows):
            ring = []
            for i in range(n):
                a = 2 * pi * i / n
                u, v = power(cos(a)), power(sin(a))
                X = x + d * u + ridge * max(0.0, u) * (1.0 - abs(v)) ** 3
                ring.append(f'({s * X * b.scale:.5f},{(y + w * v) * b.scale:.5f})')
            if s < 0:
                ring.reverse()
            rings.append(f'({z * b.scale:.5f},[' + ','.join(ring) + '])')
        b.part(f'{key}_{h}', 'loft([' + ','.join(rings) + ']) | smooth(angle=72)', m, bone)

    def wrist_at(z, r):
        return (z, wx - 0.14 * (z - wz), wy + 0.10 * (z - wz), r, r)

    # Ribbed flexible wrist bellows
    shell('wrist_bellows', [wrist_at(z, r) for z, r in [
        (wz - 34, 21), (wz - 28, 29), (wz - 20, 34), (wz - 10, 36), (wz + 4, 36), (wz + 18, 35)
    ]], 'gunmetal', arm, 1.0, 28)
    for i, z in enumerate((wz - 22, wz - 14, wz - 6)):
        _, x, y, r, _ = wrist_at(z, 35.0)
        line(f'wrist_rib{i}', [(x + r * cos(j * pi / 16), y + r * sin(j * pi / 16), z)
                               for j in range(33)], 1.6, 'steel', arm)

    # Layered cuff ring at the wrist
    shell('wrist_cuff', [wrist_at(z, r) for z, r in [
        (wz - 6, 37), (wz - 4, 41), (wz + 2, 42.5), (wz + 18, 43.5), (wz + 22, 42), (wz + 24, 39)
    ]], 'silver', arm, 1.0, 32)
    shell('wrist_lip', [wrist_at(z, r) for z, r in [
        (wz - 4, 41.5), (wz - 2, 43.5), (wz + 1, 43.6), (wz + 3, 42.0)
    ]], 'steel', arm, 1.0, 32)

    # Dark flexible palm under-glove (shift relative to Kang's palm at 332.5, -36.9, 872.8)
    ox = wx - 332.5
    oy = wy + 36.9
    oz = wz - 872.8

    def kp(z, x, y, d, w):
        return (z + oz, x + ox, y + oy, d, w)

    shell('palm', [
        kp(771, 340, -49.75, 8, 38),
        kp(773, 340, -49.75, 12, 42),
        kp(780, 340, -49.75, 14, 44),
        kp(795, 340, -49.75, 15, 44),
        kp(820, 339, -48, 15, 42),
        kp(839, 336, -43, 17, 36),
        kp(854, 333, -39, 22, 29),
        kp(873, 332.5, -37, 23, 26),
    ], 'gunmetal', hand, p=0.51, n=28)

    oval('thenar', (326 + ox, -73 + oy, 826 + oz), (12, 17, 26), 'gunmetal')
    oval('heel', (329 + ox, -23 + oy, 812 + oz), (6, 13, 30), 'gunmetal')
    for i in range(3):
        oval(f'web{i}', (339 + ox, -71 + 21.25 * i + oy, 775 + oz), (8, 7, 10), 'gunmetal')

    # Round glowing repulsor in the palm (3 concentric layers)
    rx, ry, rz = 324.5 + ox, -49.75 + oy, 804 + oz
    oval('repulsor_cup', (rx + 1.5, ry, rz), (3.0, 15.5, 15.5), 'gunmetal')
    oval('repulsor_ring', (rx - 0.5, ry, rz), (2.4, 13.5, 13.5), 'steel')
    oval('repulsor_rim', (rx - 1.8, ry, rz), (2.0, 11.2, 11.2), 'reactor_rim')
    oval('repulsor_core', (rx - 2.6, ry, rz), (1.8, 9.2, 9.2), 'reactor')

    # Silver back-of-hand armoured plate
    rows = [
        kp(778, 350, -49.75, 3.5, 32),
        kp(780, 351, -49.75, 5.5, 39),
        kp(784, 351, -49.75, 6.5, 41),
        kp(808, 351, -49, 7.5, 40),
        kp(836, 350, -44, 6.5, 32),
        kp(842, 350, -42, 5.5, 27),
        kp(844, 350, -42, 3.5, 24),
    ]
    shell('gauntlet_back', rows, 'silver', hand, p=0.38, n=28, ridge=5.5)
    for k in (-1, 1):
        line(f'gauntlet_edge{k + 1}',
             [(x + d + 0.5, y + k * w * 0.84, z) for z, x, y, d, w in rows],
             1.3, 'steel')
        line(f'gauntlet_flute{k + 1}',
             [(x + d + 5.5 * (1 - t) ** 3 + 0.3, y + k * w * t, z)
              for (z, x, y, d, w), t in zip(rows, [0.68, 0.65, 0.59, 0.29, 0.13, 0.10, 0.09])],
             1.0, 'gunmetal')

    # Articulated fingers: dark pad + silver finger tiles + leading-edge bevel + knuckle cap
    for i, f in enumerate(DIGITS):
        thumb = (i == 4)
        y = (-81.6, -60.4, -39.1, -17.9, -69.3)[i] + oy
        z = (834.8 if thumb else 772.1) + oz
        length = (76, 84, 78, 62, 72.8)[i]
        mid = (44.7, 49.6, 45.9, 36.3, 34.7)[i]

        def at(t):
            if thumb:
                return (329.1 + ox - 16.8 * t / mid, y - 25.8 * t / mid) if t <= mid else (
                    312.3 + ox - 11.2 * (t - mid) / 38.1, y - 25.8 - 10.0 * (t - mid) / 38.1)
            return 340.3 + ox - 2.3 * min(1.0, t / mid), y

        for j, bone in enumerate((f'{f}_{h}', f'{f}2_{h}')):
            start, end = (mid, length) if j else (0, mid)
            w = (13.0 if thumb else 10.4) if not j else (11.0 if thumb else 9.8)
            v = (9.0 if thumb else 7.9) if j else w - 0.6
            key = f'{f}{j}'
            profile = [
                (start - 8, w * 0.53), (start - 6, w * 0.84), (start - 3, w * 0.98),
                (start, w), (start + 6, w), (end - 8, v + 0.65), (end - 4, v + 0.3),
            ]
            profile += (
                [(end - 2, v), (end - 0.6, v * 0.76), (end, v * 0.48)] if j else
                [(end, v), (end + 4, v * 0.83), (end + 7, v * 0.46)]
            )
            shell(f'{key}pad', [(z - t, *at(t), r * 0.83, r) for t, r in profile], 'gunmetal', bone, n=14)

            # Silver finger tile
            a_t = start - 3 if j else start + 5
            c_t = end - 2 if j else end + 3

            def tile_ring(t, r):
                x, q = at(t)
                size = w + (v - w) * (t - start) / (end - start)
                return (z - t, x + size * 0.69, q, 4.6 * r, size * r * 0.95)

            shell(f'{key}shield', [
                tile_ring(t, r) for t, r in [
                    (a_t, 0.58), (a_t + 1.5, 0.93), (a_t + 4, 1.0),
                    (c_t - 4, 1.0), (c_t - 1.5, 0.94), (c_t, 0.64)
                ]
            ], 'silver', bone, p=0.55, n=14, ridge=1.4)

            # Steel bevel at leading edge of each tile
            x, q = at(c_t - 2)
            line(f'{key}rim',
                 [(x + 0.69 * v + 4.5 + 1.3 * (1 - abs(u)) ** 3 - 0.7 * abs(u) ** 3,
                   q + v * u, z - c_t + 2 + abs(u)) for u in (-0.75, -0.45, 0.0, 0.45, 0.75)],
                 0.8, 'steel', bone)

            # Knuckle cap
            if not j and not thumb:
                shell(f'{key}cap', [(z - t, 351 + ox, y, d, w_c) for t, d, w_c in [
                    (-11, 3.5, 6.2), (-9, 6.2, 9.2), (-4, 7.2, 10.2),
                    (3, 6.2, 10.2), (8, 5.2, 9.2), (10, 3.5, 6.2)
                ]], 'steel', bone, p=0.66, n=12, ridge=1.0)


def build_tony():
    b = Body(dict(prefix='tv', height=1.88, materials=MATERIALS))

    # ---------------- SKELETON (same upper body as tony_v9 + full limb chains) ----------------
    b.bone('pelvis', (0, 0, 910), (0, 0, 990))
    b.bone('spine', (0, 0, 990), (0, 0, 1140), 'pelvis')
    b.bone('chest', (0, 0, 1140), (0, 0, 1345), 'spine')
    b.bone('neck', (0, 0, 1345), (0, 0, 1425), 'chest')
    b.bone('head', (0, 0, 1425), (0, 0, 1650), 'neck')
    for s, h in SIDES:
        b.bone(f'upperarm_{h}', (s * 198, 0, 1295), (s * 246, 0, 1060), 'chest')
        b.bone(f'forearm_{h}', (s * 246, 0, 1060), (s * 282, -16, 845), f'upperarm_{h}')
        b.bone(f'hand_{h}', (s * 282, -16, 845), (s * 290, -28, 755), f'forearm_{h}')
        for i, f in enumerate(DIGITS):
            y_d = -66 + 21 * i if i < 4 else -55
            z_d = 755 if i < 4 else 815
            b.bone(f'{f}_{h}', (s * 290, y_d, z_d), (s * 290, y_d, z_d - 42), f'hand_{h}')
            b.bone(f'{f}2_{h}', (s * 290, y_d, z_d - 42), (s * 290, y_d, z_d - 78), f'{f}_{h}')
        b.bone(f'thigh_{h}', (s * 96, 0, 910), (s * 100, 0, 495), 'pelvis')
        b.bone(f'shin_{h}', (s * 100, 0, 495), (s * 100, 8, 92), f'thigh_{h}')
        b.bone(f'foot_{h}', (s * 100, 8, 92), (s * 100, -135, 22), f'shin_{h}')

    panel, strip, _ = tailoring(b, 'steel')

    # ---------------- TORSO & UPPER BODY (exact copy of tony_v9) ----------------
    torso_rows = [
        (920, 0, 0, 138, 92),
        (960, 0, 0, 133, 89),
        (1015, 0, 0, 131, 86),
        (1075, 0, 0, 144, 94),
        (1135, 0, 0, 162, 104),
        (1195, 0, 0, 180, 114),
        (1245, 0, 0, 186, 117),
        (1300, 0, 0, 198, 109),
        (1345, 0, 0, 168, 92),
        (1378, 0, 0, 108, 76),
        (1398, 0, 0, 72, 66),
    ]
    b.surface('torso', torso_rows, 'gunmetal', 'chest', count=48)
    at_torso = b.surfaces['torso'][0]
    hex_weave(b, 'torso', range(965, 1165, 40), range(-6, 7), 0.30, 'chest')

    for s, h in SIDES:
        arm_rows = [
            (1055, s * 248, 0, 44, 46),
            (1110, s * 238, 0, 48, 50),
            (1180, s * 224, 0, 52, 54),
            (1245, s * 210, 0, 56, 58),
            (1295, s * 198, 0, 55, 56),
            (1335, s * 184, 0, 46, 48),
        ]
        b.surface(f'arm_{h}', arm_rows, 'gunmetal', f'upperarm_{h}', count=32)

    def bolt(name, pos, r=3.0, mat='steel', bone='chest'):
        b.ball(name, pos, (r, r, r), mat, bone)

    # CHEST
    for s, h in SIDES:
        def pec_sheet(name, u0, u1, f0, f1, base_lift, mat, th=0.005, bulge=18.0):
            grid = []
            for fi in range(7):
                f = f0 + (f1 - f0) * (fi / 6.0)
                row = []
                for ui in range(9):
                    u = u0 + (u1 - u0) * (ui / 8.0)
                    a_in = 0.14 + 0.12 * (1.0 - f)
                    a_out = 0.96 + 0.28 * f
                    a = s * (a_in + (a_out - a_in) * u)
                    z_top = 1308.0 - 24.0 * u
                    z_bot = 1152.0 + 42.0 * u
                    z = z_bot + (z_top - z_bot) * f
                    edge_bevel = -1.8 if fi in (0, 6) or ui in (0, 8) else 0.0
                    swell = bulge * sin(pi * u) * sin(pi * f)
                    lift = base_lift + swell + edge_bevel
                    row.append(b.point(at_torso(z, a, lift)))
                grid.append('[' + ','.join(row) + ']')
            b.part(f'{name}_{h}', 'sheet([' + ','.join(grid) + f'],t={th:.5f}) | smooth(angle=55)',
                   mat, 'chest')

        pec_sheet('pec_low', 0.02, 0.98, 0.00, 0.34, 6.0, 'steel', 0.005, bulge=13.0)
        pec_sheet('pec_mid', 0.00, 0.96, 0.36, 0.72, 9.0, 'silver', 0.005, bulge=18.0)
        pec_sheet('pec_up', 0.04, 0.94, 0.74, 1.00, 7.5, 'silver', 0.004, bulge=14.0)
        strip(f'pec_red_{h}', 'torso',
              [(s * 0.94, 1188), (s * 0.56, 1172), (s * 0.26, 1160)],
              1.9, 17, 'red')
        for vi, (zv, av0, av1) in enumerate(((1242, 0.94, 1.12), (1262, 0.96, 1.14))):
            b.line(f'pec_vent{vi}_{h}',
                   [at_torso(zv, s * av0, 14.5), at_torso(zv + 6, s * av1, 14.5)],
                   2.6, 'gunmetal', 'chest')
        for i, (z, a) in enumerate(((1294, 0.28), (1284, 0.88), (1186, 0.84))):
            bolt(f'pec_bolt{i}_{h}', at_torso(z, s * a, 16), 2.8, 'steel', 'chest')

    # ARC REACTOR
    rx, ry, rz = 0.0, -124.0, 1242.0

    def reactor_ring(name, r_mid, y_off, thick, mat, segs=36):
        pts = [
            (rx + r_mid * cos(2 * pi * i / segs), ry + y_off, rz + r_mid * sin(2 * pi * i / segs))
            for i in range(segs + 1)
        ]
        b.line(name, pts, thick, mat, 'chest')

    b.ball('reactor_cup', (rx, ry + 6, rz), (39, 11, 39), 'gunmetal', 'chest')
    reactor_ring('reactor_r1', 35.5, -1.5, 4.4, 'steel')
    reactor_ring('reactor_r2', 28.5, -4.2, 3.6, 'silver')
    reactor_ring('reactor_r3', 23.0, -6.2, 2.4, 'gunmetal')
    b.line('reactor_glow_ring',
           [(rx + 21.0 * cos(i * pi / 18), ry - 7.5, rz + 21.0 * sin(i * pi / 18)) for i in range(37)],
           2.6, 'reactor_rim', 'chest')
    b.ball('reactor_core', (rx, ry - 4.5, rz), (18.5, 6.0, 18.5), 'reactor', 'chest')
    for i in range(6):
        a = i * pi / 3 + pi / 6
        bolt(f'reactor_bolt{i}', (rx + 35.5 * cos(a), ry - 3.5, rz + 35.5 * sin(a)), 2.4, 'silver', 'chest')

    # COLLAR YOKE
    def yoke_face(t, a, d=0):
        c = cos(a)
        x = (88 + 132 * t) * sin(a)
        y = -(76 + 52 * t + 14 * sin(pi * t)) * c
        z = 1398 - 28 * t - (22 + 120 * t) * abs(c) ** 1.65 + 18 * sin(pi * t)
        return x + d * sin(a) * 0.6, y - d * c, z + d * (1 - 0.52 * abs(c))

    def yoke_band(name, lo, hi, d, mat, th, a=-pi + 0.015, end=pi - 0.015, n=68):
        grid = []
        for f in (0, 0.1, 0.35, 0.65, 0.9, 1):
            row = [b.point(yoke_face(lo + (hi - lo) * f, a + (end - a) * j / n,
                                     d - (1.2 if f in (0, 1) else 0)))
                   for j in range(n + 1)]
            grid.append('[' + ','.join(row) + ']')
        b.part(name, 'sheet([' + ','.join(grid) + f'],t={th / 1000:.5f}) | smooth(angle=55)', mat, 'chest')

    yoke_band('yoke_base', 0.0, 0.78, -1, 'gunmetal', 5)
    yoke_band('yoke_mid', 0.12, 0.68, 4, 'steel', 5)
    yoke_band('yoke_top', 0.02, 0.24, 9, 'silver', 4)
    b.line('yoke_red', [yoke_face(0.26, -0.95 + 1.90 * i / 24, 11.5) for i in range(25)], 2.2, 'red', 'chest')
    for s, h in SIDES:
        for j, t in enumerate((0.36, 0.54)):
            b.line(f'yoke_eng{j}_{h}', [yoke_face(t, s * (0.28 + i * 0.06), 10) for i in range(20)],
                   1.0, 'gunmetal', 'chest')
        for j, a in enumerate((0.32, 0.95, 1.65, 2.40)):
            b.line(f'yoke_seam{j}_{h}', [yoke_face(t, s * (a + 0.06 * t), 10) for t in (0.14, 0.34, 0.54, 0.70)],
                   1.2, 'gunmetal', 'chest')
            bolt(f'yoke_bolt{j}_{h}', yoke_face(0.45, s * (a + 0.10), 12), 2.8, 'silver', 'chest')
    yoke_band('sternum_outer', 0.18, 0.64, 11, 'steel', 5, -0.20, 0.20, 10)
    yoke_band('sternum_inner', 0.22, 0.60, 14, 'silver', 4, -0.13, 0.13, 8)

    # BELLY
    ab_specs = [
        (1168, 1130, 0.62, 'silver'),
        (1124, 1086, 0.56, 'steel'),
        (1080, 1044, 0.50, 'silver'),
        (1038, 1004, 0.44, 'steel'),
        (998, 962, 0.38, 'silver'),
    ]
    for i, (zt, zb, hw, mat) in enumerate(ab_specs):
        grid = []
        us = [j / 12.0 for j in range(13)]
        for f in (0.0, 0.18, 0.5, 0.82, 1.0):
            row = []
            for u in us:
                a = -hw + 2 * hw * u
                dip = 22.0 * (1.0 - abs(2 * u - 1.0))
                z = zb + (zt - zb) * f - dip
                bevel = -1.6 if f in (0.0, 1.0) or u in (0.0, 1.0) else 0.0
                lift = 8.5 + (4 - i) * 0.4 + bevel
                row.append(b.point(at_torso(z, a, lift)))
            grid.append('[' + ','.join(row) + ']')
        b.part(f'ab_{i}', 'sheet([' + ','.join(grid) + '],t=0.005) | smooth(angle=60)', mat, 'chest')
        b.line(f'ab_mid_{i}', [at_torso(zb - 22, 0, 13), at_torso(zt - 20, 0, 13)], 1.2, 'gunmetal', 'chest')

    # SIDE PLATES
    for s, h in SIDES:
        for i in range(5):
            zt = 1168 - i * 40
            zb = zt - 36
            a0 = s * (0.58 - i * 0.03)
            a1 = s * (2.56 + i * 0.02)
            lo, hi = sorted((a0, a1))
            panel(f'side_pl{i}_{h}', 'torso',
                  [(zb, lo, hi), (zt, lo, hi)],
                  'gunmetal', lift=5.0 + (4 - i) * 0.6, th=4, n=14)
            strip(f'side_edge{i}_{h}', 'torso',
                  [(lo, zb + 2), (hi, zb + 2)], 1.0, 9.5, 'steel')

    # WAIST
    panel('waist_ring', 'torso', [(928, -3.10, 3.10), (958, -3.10, 3.10)], 'steel', 8, 5, 36)
    buckle_grid = []
    for f in (0.0, 0.5, 1.0):
        row = []
        for u in (0.0, 0.25, 0.5, 0.75, 1.0):
            a = -0.34 + 0.68 * u
            dip = 24.0 * (1.0 - abs(2 * u - 1.0))
            z = 924.0 + 44.0 * f - dip * 0.5
            row.append(b.point(at_torso(z, a, 12.5)))
        buckle_grid.append('[' + ','.join(row) + ']')
    b.part('waist_buckle', 'sheet([' + ','.join(buckle_grid) + '],t=0.005) | smooth(angle=50)', 'silver', 'chest')

    # BACK PLATES
    for s, h in SIDES:
        srows = [(z, *sorted((s * a, s * c))) for z, a, c in
                 [(1160, 2.25, 2.95), (1220, 2.08, 2.98), (1290, 2.15, 2.92), (1325, 2.35, 2.82)]]
        panel(f'back_lat_{h}', 'torso', srows, 'silver', lift=7, th=5, n=12)
        strip(f'back_line_{h}', 'torso', [(s * 2.32, 1175), (s * 2.72, 1245), (s * 2.82, 1310)], 1.5, 15, 'gunmetal')
    for i in range(5):
        zt = 1285 - i * 62
        zb = zt - 48
        w = 0.24 - i * 0.015
        panel(f'spine_{i}', 'torso', [(zb, pi - w, pi + w), (zt, pi - w * 1.1, pi + w * 1.1)],
              'steel' if i % 2 else 'silver', lift=10, th=6, n=8)
    strip('spine_red', 'torso', [(pi, 1190), (pi, 1270)], r=2.0, d=16, mat='red')

    # SHOULDERS
    for s, h in SIDES:
        cx, cy, cz = s * 176.0, 0.0, 1290.0

        def cap_shell(name, r_w, r_d, r_h, th0, th1, phi_lim, point_ext, mat, th_mm=5, n_t=11, n_p=18):
            grid = []
            for ti in range(n_t):
                ft = ti / float(n_t - 1)
                t = th0 + (th1 - th0) * ft
                row = []
                for pi_i in range(n_p):
                    u = -1.0 + 2.0 * (pi_i / float(n_p - 1))
                    phi = u * phi_lim
                    ext = point_ext * (ft ** 1.35) * max(0.0, 1.0 - abs(u) * 1.15)
                    x = cx + s * (r_w * sin(t) + ext - 8.0 * (1.0 - ft))
                    y = cy + r_d * sin(phi) * (0.48 + 0.52 * sin(t))
                    z = cz + r_h * cos(t) - 10.0 * (ft ** 1.4)
                    row.append(b.point((x, y, z)))
                grid.append('[' + ','.join(row) + ']')
            b.part(f'{name}_{h}', 'sheet([' + ','.join(grid) + f'],t={th_mm / 1000:.5f}) | smooth(angle=65)',
                   mat, 'chest')

        cap_shell('sh_wrap', 74, 80, 76, 0.22, 1.82, 1.50, 6.0, 'steel', 4, n_t=12, n_p=20)
        cap_shell('sh_l1', 79, 82, 80, 0.24, 1.48, 1.45, 16.0, 'steel', 4, n_t=9, n_p=16)
        cap_shell('sh_l2', 85, 85, 85, 0.22, 1.18, 1.45, 28.0, 'silver', 4, n_t=9, n_p=16)
        cap_shell('sh_l3', 91, 82, 90, 0.20, 0.84, 1.25, 18.0, 'silver', 4, n_t=8, n_p=14)
        b.line(f'sh_red_{h}',
               [(cx + s * (88 * sin(0.56) + 14 * (1 - abs(u))),
                 cy + 58 * u,
                 cz + 84 * cos(0.56) - 4) for u in (-0.7, -0.35, 0.0, 0.35, 0.7)],
               2.0, 'red', 'chest')
        bolt(f'sh_bolt0_{h}', (cx + s * 72, -34, cz + 44), 2.8, 'steel', 'chest')
        bolt(f'sh_bolt1_{h}', (cx + s * 72, 34, cz + 44), 2.8, 'steel', 'chest')

    # UPPER ARMS
    for s, h in SIDES:
        base = f'arm_{h}'
        panel(f'bicep_f_{h}', base,
              [(1090, -0.98, 0.98), (1160, -1.06, 1.06), (1220, -0.94, 0.94)],
              'silver', lift=6, th=5, n=14)
        panel(f'bicep_b_{h}', base,
              [(1090, pi - 0.98, pi + 0.98), (1160, pi - 1.06, pi + 1.06), (1220, pi - 0.94, pi + 0.94)],
              'steel', lift=6, th=5, n=14)
        for j, z in enumerate((1070, 1218)):
            panel(f'armband{j}_{h}', base, [(z, -pi + 0.04, pi - 0.04), (z + 18, -pi + 0.04, pi - 0.04)],
                  'steel' if j == 0 else 'silver', lift=8, th=5, n=28)
            strip(f'armband_trim{j}_{h}', base, [(u, z + 9) for u in (-3.06, -1.5, 0, 1.5, 3.06)],
                  1.2, 12, 'gunmetal')

    # NECK
    neck_rows = [
        (1372, 0, 2, 82, 86),
        (1396, 0, 4, 72, 76),
        (1422, 0, 6, 66, 70),
        (1446, 0, 7, 63, 67),
    ]
    b.surface('neck_cowl', neck_rows, 'gunmetal', 'neck', count=36)
    for i in range(4):
        z = 1384 + i * 15
        w, d = 72 - i * 2.0, 76 - i * 2.0
        b.line(f'neck_rib{i}',
               [(w * sin(j * pi / 18), 4 - d * cos(j * pi / 18), z) for j in range(37)],
               4.2, 'gunmetal', 'neck')
        b.line(f'neck_hi{i}',
               [(w * sin(j * pi / 18), 4 - (d + 1.5) * cos(j * pi / 18), z + 1) for j in range(37)],
               0.9, 'steel', 'neck')

    # HELMET
    hz0 = 1352.0

    def hpt(x, y, z):
        return b.point((x, y, z + hz0))

    s_grid = []
    n_lat, n_lon = 40, 72
    for li in range(n_lat):
        t = li / float(n_lat - 1)
        z = 82.0 + 200.0 * t
        dome = max(0.08, cos((t - 0.36) * pi * 0.78)) ** 0.72
        w = 74.0 * dome * (1.0 - 0.08 * max(0.0, sin(pi * t)))
        d_back = 104.0 * dome
        d_front = 90.0 * dome
        a0 = max(0.008, 0.92 * (1.0 - min(1.0, t / 0.52)))
        row = []
        for j in range(n_lon + 1):
            ang = a0 + (2 * pi - 2 * a0) * (j / float(n_lon))
            d = d_front if cos(ang) >= 0 else d_back
            x = w * sin(ang) * (0.94 + 0.06 * abs(cos(ang)))
            y = 14.0 - d * cos(ang)
            row.append(hpt(x, y, z))
        s_grid.append('[' + ','.join(row) + ']')
    b.part('helm_skull', 'sheet([' + ','.join(s_grid) + '],t=0.003) | smooth(angle=72)', 'silver', 'head')
    b.ball('helm_core', (0, 10, 174 + hz0), (66, 84, 78), 'gunmetal', 'head')
    ridge_grid = []
    for i in range(17):
        t = i / 16.0
        ang = 0.25 + 2.45 * t
        z = 192.0 + 96.0 * sin(ang)
        y = 14.0 - 94.0 * cos(ang)
        ridge_grid.append('[' + ','.join([hpt(-11, y + 3, z), hpt(0, y - 3, z + 3), hpt(11, y + 3, z)]) + ']')
    b.part('helm_ridge', 'sheet([' + ','.join(ridge_grid) + '],t=0.004) | smooth(angle=45)', 'steel', 'head')
    for s, h in SIDES:
        b.line(f'crown_line_{h}',
               [(s * 24 * sin(t), 14 - 92 * cos(t), 198 + 86 * sin(t) + hz0)
                for t in [0.10 + i * 0.14 for i in range(16)]],
               1.5, 'gunmetal', 'head')
        b.line(f'crown_red_{h}',
               [(s * 28 * sin(t), 14 - 93 * cos(t), 198 + 86 * sin(t) + hz0)
                for t in [0.22 + i * 0.14 for i in range(7)]],
               1.4, 'red', 'head')
    fp_specs = [
        (82, 26, -74, 0, 0), (98, 38, -80, 0, 0), (118, 46, -84, 0, 0),
        (140, 56, -82, 0, 5), (162, 60, -80, 0, 6), (178, 60, -76, 0, 0),
        (190, 61, -90, -10, 0), (214, 55, -86, -4, 0), (238, 46, -78, 0, 0), (254, 32, -66, 0, 0),
    ]
    fp_grid = []
    for z, hw, cy, bdrop, cin in fp_specs:
        row = []
        for i in range(15):
            u = -1.0 + 2.0 * (i / 14.0)
            x = hw * u
            y = cy + 28.0 * (u * u) - cin * max(0.0, 1.0 - abs(u) * 1.6)
            zd = z + bdrop * (1.0 - abs(u))
            row.append(hpt(x, y, zd))
        fp_grid.append('[' + ','.join(row) + ']')
    b.part('helm_faceplate', 'sheet([' + ','.join(fp_grid) + '],t=0.005) | smooth(angle=38)', 'silver', 'head')
    for s, h in SIDES:
        border = [(s * hw, cy + 28, z) for z, hw, cy, _, _ in fp_specs]
        b.line(f'fp_gap_{h}', [(x, y, z + hz0) for x, y, z in border], 2.0, 'gunmetal', 'head')
    b.line('fp_gap_top', [(-32, -66, 254 + hz0), (0, -68, 256 + hz0), (32, -66, 254 + hz0)], 2.0, 'gunmetal', 'head')
    for s, h in SIDES:
        ck_grid = [
            [hpt(s * 24, -84, 108), hpt(s * 46, -72, 114)],
            [hpt(s * 30, -83, 134), hpt(s * 54, -68, 140)],
            [hpt(s * 36, -80, 158), hpt(s * 58, -64, 162)],
        ]
        b.part(f'helm_cheek_{h}', 'sheet([' + ','.join('[' + ','.join(r) + ']' for r in ck_grid) + '],t=0.004) | smooth(angle=28)',
               'steel', 'head')
    cg_grid = []
    for z, hw, cy in ((82, 24, -77), (96, 30, -83), (108, 28, -86)):
        row = [hpt(hw * u, cy + 12 * (u * u), z) for u in (-1, -0.5, 0, 0.5, 1)]
        cg_grid.append('[' + ','.join(row) + ']')
    b.part('helm_chin', 'sheet([' + ','.join(cg_grid) + '],t=0.004) | smooth(angle=32)', 'steel', 'head')
    b.line('mouth_slot',
           [(-22, -85.5, 114 + hz0), (-17, -87.2, 118 + hz0), (0, -87.6, 118 + hz0),
            (17, -87.2, 118 + hz0), (22, -85.5, 114 + hz0)],
           1.5, 'gunmetal', 'head')
    for s, h in SIDES:
        eye_socket = [
            [hpt(s * 11, -81, 174), hpt(s * 28, -77, 176), hpt(s * 46, -69, 180)],
            [hpt(s * 11, -81, 180), hpt(s * 28, -77, 182), hpt(s * 46, -69, 183)],
        ]
        b.part(f'eye_sock_{h}', 'sheet([' + ','.join('[' + ','.join(r) + ']' for r in eye_socket) + '],t=0.003)',
               'gunmetal', 'head')
        eye_pts = [
            [hpt(s * 13, -84.2, 174.8), hpt(s * 29, -80.2, 177.2), hpt(s * 44, -72.8, 180.6)],
            [hpt(s * 13, -84.2, 179.0), hpt(s * 29, -80.2, 180.4), hpt(s * 44, -72.8, 181.6)],
        ]
        b.part(f'eye_glow_{h}', 'sheet([' + ','.join('[' + ','.join(r) + ']' for r in eye_pts) + '],t=0.002)',
               'reactor', 'head')
    for s, h in SIDES:
        ex, ey, ez = s * 74.0, 6.0, 166.0 + hz0
        b.ball(f'ear_mount_{h}', (ex, ey, ez), (10, 22, 22), 'gunmetal', 'head')
        b.ball(f'ear_disc_{h}', (ex + s * 6, ey, ez), (7, 17, 17), 'steel', 'head')
        b.line(f'ear_rim_{h}',
               [(ex + s * 11, ey + 15 * cos(i * pi / 12), ez + 15 * sin(i * pi / 12)) for i in range(25)],
               2.2, 'silver', 'head')
        b.line(f'ear_red_{h}',
               [(ex + s * 12, ey + 8 * cos(i * pi / 8), ez + 8 * sin(i * pi / 8)) for i in range(17)],
               1.2, 'red', 'head')

    # =========================================================================
    # NEW LIMBS & LOWER HALF (tony_v9_limbs)
    # =========================================================================

    # ---------------- 1. ELBOW + 2. FOREARM + 3. HANDS ----------------
    for s, h in SIDES:
        joint = f'forearm_{h}'
        ex = s * 248.0
        # Ribbed gunmetal elbow sleeve (covers the joint completely, no bare ball)
        elbow_rows = [
            (1008, ex + s * 7, -3, 41, 43),
            (1024, ex + s * 5, -2, 45, 47),
            (1042, ex + s * 2, -1, 47, 49),
            (1060, ex,          0, 48, 50),
            (1078, ex - s * 2,  0, 44, 46),
            (1092, ex - s * 4,  0, 38, 40),
        ]
        b.surface(f'elbow_sleeve_{h}', elbow_rows, 'gunmetal', joint, count=28)
        at_elb = b.surfaces[f'elbow_sleeve_{h}'][0]
        for j, z in enumerate((1018, 1030, 1042, 1054, 1066)):
            b.line(f'elbow_rib{j}_{h}',
                   [at_elb(z, i * pi / 14, 1.5) for i in range(29)],
                   2.2, 'steel', joint)

        # Rounded silver elbow cap + steel rim on the outside/back
        b.ball(f'elbow_rim_{h}', (ex + s * 36, 12, 1048), (12, 30, 31), 'steel', joint)
        b.ball(f'elbow_cap_{h}', (ex + s * 41, 14, 1048), (10, 26, 27), 'silver', joint)

        # Tapered forearm gunmetal under-layer (widest below elbow, tapers to wrist)
        fa_rows = [
            (850, s * 281, -15, 34, 35),
            (890, s * 275, -12, 40, 41),
            (945, s * 266,  -8, 47, 48),
            (995, s * 258,  -4, 52, 53),
            (1024, s * 253, -2, 48, 49),
        ]
        b.surface(f'forearm_base_{h}', fa_rows, 'gunmetal', joint, count=32)

        def fplate(name, rows, lift=6, mat='silver', th=6, n=18):
            panel(f'{name}_{h}', f'forearm_base_{h}',
                  [(z, *sorted((s * a, s * c))) for z, a, c in rows],
                  mat, lift=lift, th=th, n=n)

        def fseam(name, path, lift=11, r=1.5, mat='gunmetal'):
            strip(f'{name}_{h}', f'forearm_base_{h}',
                  [(s * a, z) for a, z in path], r, lift, mat)

        # 3 layered vambrace plates at distinct heights with dark seams
        fplate('vambrace_low', [(866, -1.42, 4.72), (912, -1.42, 4.72)], lift=6, mat='steel', th=5, n=22)
        fplate('vambrace_mid', [(918, -1.42, 4.72), (972, -1.42, 4.72)], lift=8, mat='silver', th=6, n=22)
        fplate('vambrace_up',  [(978, -0.40, 3.54), (1016, -0.25, 3.38)], lift=10, mat='silver', th=6, n=20)
        # Raised outer keel plate along the forearm
        fplate('vambrace_keel', [(874, 0.92, 2.08), (945, 0.84, 2.16), (1010, 1.00, 2.00)],
               lift=12, mat='silver', th=6, n=10)
        # Dark seams between tiers
        fseam('vambrace_seam0', [(-1.42, 915), (0.0, 915), (1.57, 915), (3.14, 915), (4.70, 915)], 10.5, 1.8, 'gunmetal')
        fseam('vambrace_seam1', [(-0.40, 975), (0.5, 975), (1.57, 975), (3.14, 975), (3.54, 975)], 11.5, 1.8, 'gunmetal')
        # Thin dark red accent on upper outer vambrace
        fseam('vambrace_red', [(1.05, 986), (1.57, 992), (2.05, 986)], 16.5, 1.8, 'red')

        # Story detail: TWO short white-cyan charge bars on the outside of the RIGHT forearm
        if h == 'r':
            for ci, (z0, z1) in enumerate(((924, 944), (950, 968))):
                fplate(f'charge_frame{ci}', [(z0 - 2, 1.38, 1.76), (z1 + 2, 1.38, 1.76)],
                       lift=16, mat='gunmetal', th=5, n=6)
                fplate(f'charge_bar{ci}', [(z0, 1.46, 1.68), (z1, 1.46, 1.68)],
                       lift=19.5, mat='reactor', th=3, n=6)

        # Full articulated gauntlet + palm repulsor
        build_gauntlet(b, s, h)

    # ---------------- 4. HIPS / PELVIS ----------------
    pelvis_rows = [
        (795, 0, 2, 134, 86),
        (845, 0, 2, 152, 96),
        (890, 0, 1, 158, 98),
        (928, 0, 0, 146, 94),
        (945, 0, 0, 138, 92),
    ]
    b.surface('pelvis_under', pelvis_rows, 'gunmetal', 'pelvis', count=40)
    at_pelvis = b.surfaces['pelvis_under'][0]
    hex_weave(b, 'pelvis_under', range(815, 920, 38), range(-5, 6), 0.36, 'pelvis',
              z_min=805, z_max=925, lift=1.5)

    # V-shaped front codpiece / groin plate continuing the belt
    vp_grid = []
    for fi in range(6):
        f = fi / 5.0
        row = []
        for ui in range(9):
            u = -1.0 + 2.0 * (ui / 8.0)
            hw = 0.24 + 0.34 * f
            a = u * hw
            z_bot = 794.0 + 36.0 * abs(u)
            z_top = 928.0 - 12.0 * abs(u)
            z = z_bot + (z_top - z_bot) * f
            bevel = -1.8 if fi in (0, 5) or ui in (0, 8) else 0.0
            lift = 10.0 + 6.0 * (1.0 - abs(u)) + bevel
            row.append(b.point(at_pelvis(z, a, lift)))
        vp_grid.append('[' + ','.join(row) + ']')
    b.part('hip_front_plate', 'sheet([' + ','.join(vp_grid) + '],t=0.006) | smooth(angle=52)', 'silver', 'pelvis')
    b.line('hip_front_ridge',
           [at_pelvis(798, 0, 16), at_pelvis(860, 0, 18), at_pelvis(918, 0, 16)],
           2.6, 'steel', 'pelvis')

    # Angled side hip plates + back hip plates
    for s, h in SIDES:
        def hplate(name, rows, lift=9, mat='silver', th=6, n=10):
            panel(f'{name}_{h}', 'pelvis_under',
                  [(z, *sorted((s * a, s * c))) for z, a, c in rows],
                  mat, lift=lift, th=th, n=n)

        hplate('hip_side', [(832, 0.88, 2.22), (878, 0.72, 2.38), (924, 0.62, 2.48)],
               lift=9, mat='silver', th=6, n=12)
        hplate('hip_side_trim', [(852, 1.15, 1.98), (898, 1.05, 2.08)],
               lift=13, mat='steel', th=5, n=8)
        strip(f'hip_red_{h}', 'pelvis_under',
              [(s * 0.78, 902), (s * 1.48, 892), (s * 2.18, 876)],
              1.9, 15.5, 'red')
        hplate('hip_back', [(835, 2.42, 3.06), (895, 2.35, 3.06), (926, 2.28, 3.06)],
               lift=8, mat='steel', th=6, n=10)

    # ---------------- 5. THIGHS + 6. KNEES + 7. SHINS + 8. BOOTS ----------------
    for s, h in SIDES:
        tx = s * 100.0
        # Dark gunmetal thigh under-layer (heroic taper into narrow knee)
        thigh_rows = [
            (500, tx,  2, 54, 58),
            (565, tx,  2, 64, 68),
            (650, tx,  0, 74, 78),
            (745, tx,  0, 81, 84),
            (830, tx,  0, 82, 85),
            (885, tx,  0, 76, 80),
        ]
        b.surface(f'leg_{h}', thigh_rows, 'gunmetal', f'thigh_{h}', count=32)
        hex_weave(b, f'leg_{h}', range(555, 830, 44), range(-2, 3), 0.45, f'thigh_{h}',
                  z_min=525, z_max=840, lift=1.6)

        def tplate(name, rows, lift=8, mat='silver', th=6, n=12):
            panel(f'{name}_{h}', f'leg_{h}',
                  [(z, *sorted((s * a, s * c))) for z, a, c in rows],
                  mat, lift=lift, th=th, n=n)

        # Large curved front thigh plate with raised centre strip
        tplate('thigh_front', [(558, -0.78, 0.88), (645, -0.96, 1.04), (755, -1.04, 1.12), (858, -0.82, 1.02)],
               lift=8, mat='silver', th=7, n=14)
        tplate('thigh_ridge', [(566, -0.22, 0.22), (690, -0.28, 0.28), (848, -0.24, 0.24)],
               lift=14.5, mat='steel', th=6, n=6)
        strip(f'thigh_line_{h}', f'leg_{h}',
              [(0.0, 568), (0.0, 700), (0.0, 844)], 1.4, 19.5, 'gunmetal')

        # Side thigh plate with 2 dark vents
        tplate('thigh_side', [(564, 1.02, 2.18), (650, 0.96, 2.28), (760, 0.92, 2.34), (848, 1.06, 2.16)],
               lift=9, mat='silver', th=7, n=12)
        at_leg = b.surfaces[f'leg_{h}'][0]
        for vi, zv in enumerate((715, 745)):
            b.line(f'thigh_vent{vi}_{h}',
                   [at_leg(zv, s * 1.32, 12.5), at_leg(zv + 8, s * 1.82, 12.5)],
                   3.2, 'gunmetal', f'thigh_{h}')

        # Inner thigh guard (leaves dark weave visible)
        tplate('thigh_in', [(588, -1.96, -1.16), (695, -2.06, -1.12), (805, -1.92, -1.18)],
               lift=6, mat='steel', th=5, n=8)
        # Back thigh plate
        tplate('thigh_back', [(568, 2.32, 3.86), (680, 2.26, 3.92), (828, 2.34, 3.84)],
               lift=8, mat='steel', th=6, n=10)

        # ---------------- 6. KNEES (3 overlapping plates + side discs) ----------------
        knee_rows = [
            (422, tx, 2, 50, 52),
            (462, tx, 0, 54, 56),
            (500, tx, 0, 53, 55),
            (532, tx, 1, 52, 54),
        ]
        b.surface(f'knee_base_{h}', knee_rows, 'gunmetal', f'shin_{h}', count=28)

        def kplate(name, rows, lift=9, mat='silver', th=7, n=10):
            panel(f'{name}_{h}', f'knee_base_{h}',
                  [(z, *sorted((s * a, s * c))) for z, a, c in rows],
                  mat, lift=lift, th=th, n=n)

        # 3 overlapping plates, middle one pointed
        kplate('knee_low', [(416, -0.78, 0.78), (446, -0.96, 0.96)], lift=9, mat='steel', th=6, n=12)
        kplate('knee_mid', [(428, -0.22, 0.22), (466, -1.04, 1.04), (512, -0.76, 0.76)], lift=14, mat='silver', th=7, n=12)
        kplate('knee_up',  [(504, -0.74, 0.74), (536, -0.62, 0.62)], lift=11, mat='steel', th=6, n=10)
        strip(f'knee_red_{h}', f'knee_base_{h}',
              [(s * -0.72, 474), (0.0, 444), (s * 0.72, 474)], 1.6, 20.5, 'red')

        # Rounded side knee discs
        for side_lbl, sx in (('out', s), ('in', -s)):
            dx = tx + sx * 54.0
            b.ball(f'knee_disc_rim_{side_lbl}_{h}', (dx, 0, 474), (9, 23, 23), 'gunmetal', f'shin_{h}')
            b.ball(f'knee_disc_{side_lbl}_{h}', (dx + sx * 5, 0, 474), (7, 17, 17), 'silver', f'shin_{h}')

        # ---------------- 7. SHINS (strong calf, ridge, 2 side plates, back fin) ----------------
        shin_rows = [
            (92,  tx,  8, 42, 46),
            (150, tx, 10, 48, 52),
            (225, tx, 12, 58, 64),
            (305, tx, 14, 68, 76),
            (365, tx, 10, 66, 72),
            (422, tx,  4, 54, 58),
        ]
        b.surface(f'boot_{h}', shin_rows, 'gunmetal', f'shin_{h}', count=32)

        def splate(name, rows, lift=7, mat='silver', th=6, n=12):
            panel(f'{name}_{h}', f'boot_{h}',
                  [(z, *sorted((s * a, s * c))) for z, a, c in rows],
                  mat, lift=lift, th=th, n=n)

        # Front shin plate + strong central ridge
        splate('greave_front', [(118, -0.72, 0.72), (240, -0.88, 0.88), (360, -0.96, 0.96), (416, -0.82, 0.82)],
               lift=7, mat='silver', th=7, n=14)
        splate('shin_ridge', [(124, -0.18, 0.18), (290, -0.22, 0.22), (412, -0.16, 0.16)],
               lift=13.5, mat='steel', th=6, n=6)
        strip(f'shin_seam_{h}', f'boot_{h}',
              [(0.0, 128), (0.0, 270), (0.0, 408)], 1.3, 18.5, 'gunmetal')

        # Two side plates (outer & inner)
        splate('greave_out', [(122, 0.82, 2.08), (295, 0.92, 2.24), (408, 0.86, 2.04)],
               lift=8, mat='silver', th=7, n=12)
        splate('greave_in',  [(122, -2.08, -0.82), (295, -2.24, -0.92), (408, -2.04, -0.86)],
               lift=6, mat='steel', th=6, n=10)
        # Back calf plate
        splate('calf_back', [(130, 2.26, 4.02), (295, 2.30, 3.98), (388, 2.22, 4.06)],
               lift=7, mat='silver', th=6, n=12)
        # Sculpted fin at the back of the calf
        fin_grid = [
            [b.point((tx - 6, 68, 240)), b.point((tx, 96, 258)), b.point((tx + 6, 68, 240))],
            [b.point((tx - 7, 82, 312)), b.point((tx, 114, 330)), b.point((tx + 7, 82, 312))],
            [b.point((tx - 5, 76, 378)), b.point((tx, 98, 388)), b.point((tx + 5, 76, 378))],
        ]
        b.part(f'calf_fin_{h}',
               'sheet([' + ','.join('[' + ','.join(r) + ']' for r in fin_grid) + '],t=0.006) | smooth(angle=40)',
               'steel', f'shin_{h}')

        # ---------------- 8. BOOTS (ankle ring, heel plate, 3-segment toe, flat sole) ----------------
        # Ankle ring
        panel(f'ankle_ring_{h}', f'boot_{h}',
              [(96, -3.08, 3.08), (118, -3.08, 3.08)], 'steel', lift=9, th=6, n=28)
        strip(f'ankle_trim_{h}', f'boot_{h}',
              [(-3.0, 107), (-1.5, 107), (0.0, 107), (1.5, 107), (3.0, 107)], 1.3, 14, 'gunmetal')

        # Visible flat sole resting on ground z = 0..18
        def box_ring(z, x0, x1, y0, y1):
            pts = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
            if s < 0:
                pts = [(x1, y0), (x0, y0), (x0, y1), (x1, y1)]
            return f'({z * b.scale:.5f},[' + ','.join(
                f'({x * b.scale:.5f},{y * b.scale:.5f})' for x, y in pts
            ) + '])'

        b.part(f'sole_{h}',
               'loft([' + ','.join([
                   box_ring(0, tx - 52, tx + 52, -162, 58),
                   box_ring(16, tx - 50, tx + 50, -158, 56),
               ]) + ']) | smooth(angle=25)',
               'gunmetal', f'foot_{h}')

        # Heel plate
        b.part(f'heel_plate_{h}',
               'loft([' + ','.join([
                   box_ring(14, tx - 46, tx + 46, 12, 58),
                   box_ring(74, tx - 42, tx + 42, 18, 54),
               ]) + ']) | smooth(angle=35)',
               'steel', f'foot_{h}')

        # Solid dark gunmetal foot under-shell so toe segments are never hollow
        b.part(f'foot_core_{h}',
               'loft([' + ','.join([
                   box_ring(14, tx - 46, tx + 46, -152, 48),
                   box_ring(46, tx - 44, tx + 44, -142, 44),
                   box_ring(72, tx - 38, tx + 38, -76, 38),
               ]) + ']) | smooth(angle=35)',
               'gunmetal', f'foot_{h}')

        # Armoured toe in 3 overlapping segments
        def toe_seg(name, y0, y1, z0, z1, hw, mat):
            grid = []
            for fi in range(4):
                f = fi / 3.0
                y = y0 + (y1 - y0) * f
                z_top = z1 - (z1 - z0) * f * 0.65
                row = [
                    b.point((tx - hw * (1.0 - 0.14 * f), y, 14)),
                    b.point((tx - hw * 0.65 * (1.0 - 0.12 * f), y, z_top * 0.86)),
                    b.point((tx, y, z_top)),
                    b.point((tx + hw * 0.65 * (1.0 - 0.12 * f), y, z_top * 0.86)),
                    b.point((tx + hw * 0.65 * 0.0 + hw * (1.0 - 0.14 * f), y, 14)),
                ]
                grid.append('[' + ','.join(row) + ']')
            b.part(f'{name}_{h}', 'sheet([' + ','.join(grid) + '],t=0.006) | smooth(angle=45)',
                   mat, f'foot_{h}')

        toe_seg('toe_seg0', -48,  20, 72, 96, 48, 'silver')   # instep
        toe_seg('toe_seg1', -108, -42, 50, 78, 50, 'steel')   # mid bridge
        toe_seg('toe_seg2', -160, -100, 22, 56, 47, 'silver') # toe cap

    return '\n'.join(b.lines) + '\n'


VIEWS = {
    'full_front':   ((0.0,  -4.20, 0.90), (0.0, 0.0, 0.90), 28),
    'full_quarter': ((2.30, -3.55, 0.92), (0.0, 0.0, 0.90), 28),
    'full_back':    ((0.0,   4.20, 0.90), (0.0, 0.0, 0.90), 28),
    'forearm_hand': ((0.64, -0.78, 1.04), (0.31, -0.02, 0.99), 26),
    'palm':         ((0.20, -0.62, 0.92), (0.32, -0.04, 0.91), 24),
    'legs_front':   ((0.0,  -2.40, 0.56), (0.0, 0.0, 0.54), 28),
    'knee_close':   ((0.36, -0.96, 0.56), (0.11, 0.0, 0.55), 26),
    'boots':        ((0.48, -1.05, 0.22), (0.0, -0.04, 0.14), 26),
}


def make_preview(name):
    eye, target, fov = VIEWS[name]
    lights = (
        BASE_LIGHT.replace('cs_', 'tv_')
        .replace('1,0.91,0.84', '0.78,0.88,1')
        .replace('0.76,0.85,1', '0.76,0.80,1')
        .replace('0.55,0.76,1', '1,0.47,0.22')
        .replace('intensity=6,', 'intensity=8.0,')
        .replace('0.16,0.16,0.16', '0.018,0.024,0.041')
        .replace('bloom=0,', 'bloom=.08,')
    )
    lights += (
        'area_light("strip_top",at=(-.8,-.4,2.8),target=(0,0,1.0),'
        'color=(.88,.90,1),intensity=3.6,radius=1.25,spread=125)\n'
        'area_light("soft_side",at=(2.1,-1.3,1.5),target=(0,0,1.0),'
        'color=(.92,.95,1),intensity=3.2,radius=1.45,spread=125)\n'
    )
    if name == 'full_back':
        lights = (
            lights.replace('0,2,1', '0,-2,1')
            .replace(',-2.1', ',2.1')
            .replace(',-1.8', ',1.8')
            .replace(',0.85,2', ',-0.85,2')
        )
    return (
        'include "tony_v9_limbs.sculta"\n'
        + lights
        + f'camera(eye={eye},target={target},fov={fov})\n'
    )


def main():
    src = build_tony()
    (HERE / 'tony_v9_limbs.sculta').write_text(src)
    for name in VIEWS:
        (HERE / f'preview_{name}.sculta').write_text(make_preview(name))
    print(f'Built tony_v9_limbs.sculta: {len(src)} chars, {len(src.splitlines())} lines, '
          f'{src.count("skin(")} skinned parts, {src.count("bone(")} bones')


if __name__ == '__main__':
    main()
