#!/usr/bin/env python3
"""Deterministic generator for the Episode 2 Prop Pack (Sculta Pro).

Writes all textures (pr_*.png), prop files (*.sculta), and preview scenes
(preview_1..5.sculta) into the directory containing this script
(ep02/assets/props/).
"""

from __future__ import annotations

import math
import os
import random
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

OUT = Path(__file__).resolve().parent

FONT_BOLD = "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf"
FONT_REG = "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf"
FONT_HAND = "/usr/share/fonts/truetype/noto/NotoSans-Italic.ttf"
FONT_HAND_BOLD = "/usr/share/fonts/truetype/noto/NotoSans-BoldItalic.ttf"


def f(v: float) -> str:
    s = f"{v:.5f}".rstrip("0").rstrip(".")
    return "0" if s == "-0" or s == "" else s


def pt2(p: tuple[float, float]) -> str:
    return f"({f(p[0])},{f(p[1])})"


def pt3(p: tuple[float, float, float]) -> str:
    return f"({f(p[0])},{f(p[1])},{f(p[2])})"


def rounded_rect_pts(w: float, h: float, r: float, corner_segs: int = 4) -> list[tuple[float, float]]:
    hw, hh = w * 0.5, h * 0.5
    r = min(r, hw * 0.99, hh * 0.99)
    corners = [
        (hw - r, hh - r, 0.0, math.pi * 0.5),
        (-hw + r, hh - r, math.pi * 0.5, math.pi),
        (-hw + r, -hh + r, math.pi, math.pi * 1.5),
        (hw - r, -hh + r, math.pi * 1.5, math.pi * 2.0),
    ]
    pts: list[tuple[float, float]] = []
    for cx, cy, a0, a1 in corners:
        for i in range(corner_segs + 1):
            a = a0 + (a1 - a0) * (i / corner_segs)
            pts.append((cx + r * math.cos(a), cy + r * math.sin(a)))
    return pts


def write_file(name: str, text: str) -> None:
    (OUT / name).write_text(text.rstrip() + "\n", encoding="utf-8")


# ---------------------------------------------------------------------------
# Textures (Pillow / NumPy, deterministic, <= 1024 px)
# ---------------------------------------------------------------------------

def generate_textures() -> None:
    # 1. Phone screen: DAD / Call ended (512 x 1024)
    W, H = 512, 1024
    img = Image.new("RGB", (W, H), (8, 9, 12))
    d = ImageDraw.Draw(img)
    # Subtle dark radial vignette for OLED feel
    yy, xx = np.mgrid[0:H, 0:W]
    nx = (xx - W * 0.5) / (W * 0.55)
    ny = (yy - H * 0.38) / (H * 0.55)
    vig = np.clip(1.0 - 0.55 * (nx * nx + ny * ny), 0.2, 1.0)
    arr = np.zeros((H, W, 3), dtype=np.float32)
    arr[:, :, 0] = 10 + 10 * vig
    arr[:, :, 1] = 11 + 11 * vig
    arr[:, :, 2] = 14 + 16 * vig
    img = Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8), "RGB")
    d = ImageDraw.Draw(img)

    f_big = ImageFont.truetype(FONT_BOLD, 122)
    f_sub = ImageFont.truetype(FONT_REG, 40)

    title = "DAD"
    tb = d.textbbox((0, 0), title, font=f_big)
    tw, th = tb[2] - tb[0], tb[3] - tb[1]
    d.text(((W - tw) * 0.5, 290), title, font=f_big, fill=(242, 245, 248))

    sub = "Call ended"
    sb = d.textbbox((0, 0), sub, font=f_sub)
    sw = sb[2] - sb[0]
    d.text(((W - sw) * 0.5, 445), sub, font=f_sub, fill=(190, 196, 206))

    # Subtle horizontal hairline divider
    d.line([(160, 520), (W - 160, 520)], fill=(70, 76, 88), width=2)

    # Small hairline corner crack overlay (top-right corner)
    crack_paths = [
        [(W - 1, 18), (W - 56, 78), (W - 92, 132), (W - 148, 172)],
        [(W - 56, 78), (W - 122, 92), (W - 178, 118)],
        [(W - 92, 132), (W - 104, 210), (W - 134, 256)],
        [(W - 18, 1), (W - 56, 78)],
        [(W - 122, 92), (W - 144, 48)],
    ]
    for path in crack_paths:
        d.line(path, fill=(175, 190, 205), width=2)

    img.save(OUT / "pr_phone_ended.png")

    # 2. Phone screen: HOPE / incoming call + green & red round buttons
    arr2 = np.zeros((H, W, 3), dtype=np.float32)
    arr2[:, :, 0] = 9 + 8 * vig
    arr2[:, :, 1] = 12 + 12 * vig
    arr2[:, :, 2] = 16 + 18 * vig
    img_h = Image.fromarray(np.clip(arr2, 0, 255).astype(np.uint8), "RGB")
    dh = ImageDraw.Draw(img_h)

    f_hope = ImageFont.truetype(FONT_BOLD, 108)
    title = "HOPE"
    tb = dh.textbbox((0, 0), title, font=f_hope)
    tw = tb[2] - tb[0]
    dh.text(((W - tw) * 0.5, 280), title, font=f_hope, fill=(244, 248, 250))

    sub = "incoming call"
    sb = dh.textbbox((0, 0), sub, font=f_sub)
    sw = sb[2] - sb[0]
    dh.text(((W - sw) * 0.5, 430), sub, font=f_sub, fill=(196, 208, 218))

    # Two round buttons: red (left) and green (right)
    br = 58
    by = 790
    lx, rx = 148, W - 148
    dh.ellipse([(lx - br, by - br), (lx + br, by + br)], fill=(208, 50, 48), outline=(235, 95, 90), width=3)
    dh.ellipse([(rx - br, by - br), (rx + br, by + br)], fill=(42, 184, 92), outline=(92, 224, 136), width=3)
    # Minimal white icons inside buttons (clean geometric, no brand)
    dh.rounded_rectangle([(lx - 24, by - 5), (lx + 24, by + 5)], radius=4, fill=(245, 245, 245))
    dh.polygon([(rx - 22, by + 10), (rx - 10, by - 14), (rx + 2, by - 4), (rx + 18, by - 18), (rx + 24, by - 10), (rx + 2, by + 16)], fill=(245, 245, 245))

    for path in crack_paths:
        dh.line(path, fill=(175, 190, 205), width=2)

    img_h.save(OUT / "pr_phone_hope.png")

    # 3. Phone screen: dark
    arr3 = np.zeros((H, W, 3), dtype=np.float32)
    arr3[:, :, 0] = 7 + 5 * vig
    arr3[:, :, 1] = 8 + 6 * vig
    arr3[:, :, 2] = 10 + 7 * vig
    img_d = Image.fromarray(np.clip(arr3, 0, 255).astype(np.uint8), "RGB")
    dd = ImageDraw.Draw(img_d)
    for path in crack_paths:
        dd.line(path, fill=(140, 155, 170), width=2)
    img_d.save(OUT / "pr_phone_dark.png")

    # 4. Kitchen clock face (512 x 512) - clean enamel, simple ticks, no brand
    S = 512
    cx = cy = S * 0.5
    ck = Image.new("RGB", (S, S), (236, 233, 224))
    dc = ImageDraw.Draw(ck)
    dc.ellipse([(14, 14), (S - 14, S - 14)], fill=(242, 239, 230), outline=(65, 62, 58), width=4)
    dc.ellipse([(32, 32), (S - 32, S - 32)], outline=(185, 180, 170), width=2)
    for i in range(60):
        ang = math.radians(i * 6.0 - 90.0)
        is_hr = (i % 5 == 0)
        is_qtr = (i % 15 == 0)
        r_out = 214
        r_in = 174 if is_qtr else (184 if is_hr else 200)
        w = 10 if is_qtr else (6 if is_hr else 2)
        col = (28, 28, 30) if is_hr else (90, 88, 84)
        x0, y0 = cx + r_in * math.cos(ang), cy + r_in * math.sin(ang)
        x1, y1 = cx + r_out * math.cos(ang), cy + r_out * math.sin(ang)
        dc.line([(x0, y0), (x1, y1)], fill=col, width=w)
    ck.save(OUT / "pr_clock_face.png")

    # 5. Old clock face (aged, stained, tarnished)
    rng = np.random.default_rng(133)
    base = np.array(ck, dtype=np.float32)
    yy, xx = np.mgrid[0:S, 0:S]
    rr = np.sqrt((xx - cx) ** 2 + (yy - cy) ** 2) / (S * 0.5)
    # Yellowed/browned patina + radial edge grime + deterministic blotches
    noise = rng.normal(0.0, 1.0, (S // 8, S // 8)).astype(np.float32)
    noise_img = Image.fromarray(np.clip((noise * 0.5 + 0.5) * 255, 0, 255).astype(np.uint8)).resize((S, S), Image.BICUBIC)
    n_arr = np.array(noise_img, dtype=np.float32) / 255.0
    stain = np.clip(0.28 * rr * rr + 0.22 * (n_arr - 0.35), 0.0, 0.58)
    tint = np.array([152.0, 128.0, 86.0], dtype=np.float32)
    aged = base * (1.0 - stain[:, :, None]) + tint[None, None, :] * stain[:, :, None]
    # Dark edge tarnish
    edge = np.clip((rr - 0.72) / 0.28, 0.0, 1.0)
    aged *= (1.0 - 0.42 * edge[:, :, None])
    old_ck = Image.fromarray(np.clip(aged, 0, 255).astype(np.uint8), "RGB")
    do = ImageDraw.Draw(old_ck)
    # Hairline age cracks
    do.line([(168, 92), (218, 184), (242, 236), (274, 308)], fill=(96, 82, 62), width=2)
    do.line([(218, 184), (186, 224)], fill=(108, 92, 70), width=1)
    old_ck.save(OUT / "pr_old_clock_face.png")

    # 6. Wood grain texture for broken beam (512 x 512)
    rng_w = np.random.default_rng(77)
    y_g, x_g = np.mgrid[0:S, 0:S].astype(np.float32)
    w_noise = rng_w.normal(0.0, 1.0, (S // 16, S // 4)).astype(np.float32)
    w_nimg = Image.fromarray(np.clip((w_noise * 0.5 + 0.5) * 255, 0, 255).astype(np.uint8)).resize((S, S), Image.BICUBIC)
    wn = np.array(w_nimg, dtype=np.float32) / 255.0
    rings = 0.5 + 0.5 * np.sin((y_g * 0.22 + wn * 14.0 + np.sin(x_g * 0.018) * 6.0))
    fibers = 0.5 + 0.5 * np.sin(y_g * 1.45 + wn * 5.0)
    grain = 0.58 * rings + 0.25 * fibers + 0.17 * wn
    wood = np.zeros((S, S, 3), dtype=np.float32)
    wood[:, :, 0] = 74 + 78 * grain
    wood[:, :, 1] = 52 + 58 * grain
    wood[:, :, 2] = 36 + 38 * grain
    Image.fromarray(np.clip(wood, 0, 255).astype(np.uint8), "RGB").save(OUT / "pr_wood_beam.png")

    # 7. Cake recipe card texture (1024 x 682, matching 150 x 100 mm aspect ratio)
    CW, CH = 1024, 682
    rng_c = np.random.default_rng(202)
    yy_c, xx_c = np.mgrid[0:CH, 0:CW].astype(np.float32)

    # Warm cream paper base with subtle fiber grain and soft aged edge vignette
    c_noise = rng_c.normal(0.0, 1.0, (CH // 4, CW // 4)).astype(np.float32)
    c_nimg = Image.fromarray(np.clip((c_noise * 0.5 + 0.5) * 255, 0, 255).astype(np.uint8)).resize((CW, CH), Image.BICUBIC)
    cn = (np.array(c_nimg, dtype=np.float32) / 255.0 - 0.5) * 14.0
    fine = rng_c.normal(0.0, 2.2, (CH, CW)).astype(np.float32)

    nx_c = (xx_c - CW * 0.5) / (CW * 0.5)
    ny_c = (yy_c - CH * 0.5) / (CH * 0.5)
    edge_c = np.clip((nx_c * nx_c + ny_c * ny_c - 0.65) * 0.55, 0.0, 0.35)

    paper = np.zeros((CH, CW, 3), dtype=np.float32)
    paper[:, :, 0] = 244.0 + cn + fine - 26.0 * edge_c
    paper[:, :, 1] = 236.0 + cn * 0.95 + fine - 30.0 * edge_c
    paper[:, :, 2] = 216.0 + cn * 0.85 + fine - 38.0 * edge_c

    # Small realistic butter stain (lower-right area + tiny speck)
    sx, sy = 805.0, 520.0
    dx_s = (xx_c - sx) / 86.0
    dy_s = (yy_c - sy) / 62.0
    ang_s = np.arctan2(dy_s, dx_s)
    wob_s = 1.0 + 0.14 * np.sin(ang_s * 3.0 + 0.8) + 0.08 * np.cos(ang_s * 5.0 - 0.5)
    dist_s = np.sqrt(dx_s * dx_s + dy_s * dy_s) / wob_s
    stain_fill = np.clip(1.0 - np.clip((dist_s - 0.55) / 0.45, 0.0, 1.0), 0.0, 1.0)
    stain_rim = np.exp(-((dist_s - 0.92) / 0.10) ** 2) * 0.45
    stain_a = np.clip(stain_fill * 0.24 + stain_rim * 0.18, 0.0, 0.34)
    butter_col = np.array([218.0, 178.0, 92.0], dtype=np.float32)
    paper = paper * (1.0 - stain_a[:, :, None]) + butter_col[None, None, :] * stain_a[:, :, None]

    # Tiny secondary butter droplet near bottom center-right
    dist_s2 = np.sqrt(((xx_c - 690.0) / 22.0) ** 2 + ((yy_c - 585.0) / 18.0) ** 2)
    sa2 = np.clip((1.0 - dist_s2) * 0.22, 0.0, 0.22)
    paper = paper * (1.0 - sa2[:, :, None]) + butter_col[None, None, :] * sa2[:, :, None]

    card = Image.fromarray(np.clip(paper, 0, 255).astype(np.uint8), "RGB")
    dc = ImageDraw.Draw(card)

    # Subtle outer card border shadow (helps macro silhouette)
    dc.rectangle([(0, 0), (CW - 1, CH - 1)], outline=(196, 184, 158), width=4)

    # Thin blue horizontal ruled lines + faded pink header line
    rule_ys = [196, 282, 368, 454, 540, 622]
    dc.line([(36, 196), (CW - 36, 196)], fill=(196, 128, 126), width=3)
    for ry in rule_ys[1:]:
        dc.line([(36, ry), (CW - 36, ry)], fill=(142, 176, 212), width=2)

    def draw_hand_line(text: str, cx: float, y: float, font_obj: ImageFont.FreeTypeFont,
                       color: tuple[int, int, int], jitter_y: float = 2.0,
                       jitter_deg: float = 1.6, seed_val: int = 1) -> tuple[int, int, int, int]:
        # Measure full line width first, then render slightly jittered words onto transparent layer
        r_loc = random.Random(seed_val)
        words = text.split(" ")
        space_w = dc.textbbox((0, 0), " ", font=font_obj)[2] + 6
        word_boxes = []
        total_w = 0
        for wi, w in enumerate(words):
            bb = dc.textbbox((0, 0), w, font=font_obj)
            ww = bb[2] - bb[0]
            wh = bb[3] - bb[1]
            word_boxes.append((w, ww, wh, bb))
            total_w += ww + (space_w if wi < len(words) - 1 else 0)

        x_cur = cx - total_w * 0.5
        min_x, max_x = int(x_cur), int(x_cur + total_w)
        min_y, max_y = int(y), int(y)
        for wi, (w, ww, wh, bb) in enumerate(word_boxes):
            pad = 24
            layer = Image.new("RGBA", (ww + pad * 2, wh + pad * 2 + 24), (0, 0, 0, 0))
            ld = ImageDraw.Draw(layer)
            # Crisp dark ballpoint ink (single solid draw + alpha-composited subtle offset stroke)
            ld.text((pad - bb[0] + 1, pad - bb[1] + 1), w, font=font_obj, fill=(*color, 130))
            layer_main = Image.new("RGBA", layer.size, (0, 0, 0, 0))
            ImageDraw.Draw(layer_main).text((pad - bb[0], pad - bb[1]), w, font=font_obj, fill=(*color, 245))
            layer = Image.alpha_composite(layer, layer_main)
            rot_deg = r_loc.uniform(-jitter_deg, jitter_deg)
            layer = layer.rotate(rot_deg, resample=Image.BICUBIC, expand=True)
            dy = r_loc.uniform(-jitter_y, jitter_y)
            px = int(x_cur - pad)
            py = int(y - pad + dy)
            card.paste(layer, (px, py), layer)
            min_y = min(min_y, int(y + dy))
            max_y = max(max_y, int(y + wh + dy))
            x_cur += ww + space_w
        return (min_x, min_y, max_x, max_y)

    ink_dark = (34, 40, 66)
    ink_eggs = (62, 32, 60)  # deeper plum-ink echoing Ep1 "4 EGGS" emphasis

    f_title = ImageFont.truetype(FONT_HAND_BOLD, 70)
    f_item = ImageFont.truetype(FONT_HAND, 54)
    f_eggs = ImageFont.truetype(FONT_HAND_BOLD, 88)
    f_bake = ImageFont.truetype(FONT_HAND, 52)

    # Title placed cleanly below red magnet position (magnet center sits at y~109 px from top)
    # Wait: magnet at z=+0.034 on card of height 0.100 -> (0.050 - 0.034)/0.100 = 16% from top (y~109 px)
    # Put CAKE just to the right or lower? Actually move CAKE slightly lower or shrink magnet/shift magnet to top-left/top-right?
    # Better: keep magnet at top center (z=+0.038, y~82 px from top) and put CAKE cleanly at y=126 right above the pink line!
    draw_hand_line("CAKE", CW * 0.5, 122, f_title, ink_dark, jitter_y=1.0, jitter_deg=1.4, seed_val=11)
    draw_hand_line("2 cups flour", CW * 0.5 - 22, 214, f_item, ink_dark, jitter_y=1.4, jitter_deg=1.1, seed_val=12)
    draw_hand_line("1 cup sugar", CW * 0.5 - 26, 300, f_item, ink_dark, jitter_y=1.4, jitter_deg=1.1, seed_val=13)
    ex0, ey0, ex1, ey1 = draw_hand_line("4 EGGS", CW * 0.5, 376, f_eggs, ink_eggs, jitter_y=1.2, jitter_deg=0.9, seed_val=14)

    # Slightly wobbly hand-drawn double underline beneath "4 EGGS"
    def draw_wobbly_line(x0: float, x1: float, y_base: float, width: int, seed_u: int) -> None:
        r_u = random.Random(seed_u)
        pts = []
        steps = 16
        for i in range(steps + 1):
            t = i / steps
            px = x0 + (x1 - x0) * t
            py = y_base + r_u.uniform(-2.0, 2.0) + math.sin(t * math.pi) * r_u.uniform(-2.0, 2.0)
            pts.append((px, py))
        dc.line(pts, fill=ink_eggs, width=width)

    draw_wobbly_line(ex0 - 18, ex1 + 20, ey1 + 14, 7, 21)
    draw_wobbly_line(ex0 - 10, ex1 + 12, ey1 + 29, 6, 22)

    draw_hand_line("bake 40 min", CW * 0.5 - 12, 558, f_bake, ink_dark, jitter_y=2.0, jitter_deg=1.4, seed_val=15)

    card.save(OUT / "pr_cake_card.png")


# ---------------------------------------------------------------------------
# Prop 1: Phone + 3 switchable screen files
# ---------------------------------------------------------------------------

def build_phone() -> None:
    # 72 x 150 x 8 mm, origin at centre, screen faces -Y
    # Dimensions in metres: W=0.072, H=0.150, D=0.008
    body_pts = rounded_rect_pts(0.072, 0.150, 0.009, 5)
    body_poly = "[" + ",".join(pt2(p) for p in body_pts) + "]"
    cam_pts = rounded_rect_pts(0.026, 0.032, 0.006, 4)
    cam_poly = "[" + ",".join(pt2(p) for p in cam_pts) + "]"
    # Subtle glass front lip
    glass_pts = rounded_rect_pts(0.068, 0.146, 0.0075, 4)
    glass_poly = "[" + ",".join(pt2(p) for p in glass_pts) + "]"

    sculta = f"""# Episode 2 Prop: Smartphone (72 x 150 x 8 mm), origin at center, screen faces -Y
# Include ONE screen variant alongside this file:
#   phone_screen_ended.sculta | phone_screen_hope.sculta | phone_screen_dark.sculta

mat_def("pr_phone_body",color=(0.11,0.115,0.13),metallic=0.78,roughness=0.34,clearcoat=0.18,clearcoat_roughness=0.25,noise_scale=95,noise_seed=11,noise_octaves=3,noise_color=0.04,noise_roughness=0.08,weathering=0.12,weather_color=(0.24,0.23,0.21),weather_roughness=0.78,weather_scale=60,weather_seed=12,weather_coverage=0.18)
mat_def("pr_phone_bezel",color=(0.03,0.032,0.038),metallic=0.08,roughness=0.16,clearcoat=0.9,clearcoat_roughness=0.06)
mat_def("pr_phone_lens_ring",color=(0.22,0.23,0.26),metallic=0.92,roughness=0.22)
mat_def("pr_phone_lens",color=(0.02,0.03,0.055),metallic=0.15,roughness=0.06,clearcoat=1.0,clearcoat_roughness=0.02)
mat_def("pr_phone_crack_mat",color=(0.82,0.88,0.95),metallic=0.0,roughness=0.15,emissive=(0.45,0.52,0.62),emissive_strength=0.18)
mat_def("pr_phone_flash",color=(0.95,0.90,0.72),metallic=0.1,roughness=0.25)

# Main dark graphite chassis (extruded along Z then rotated so thickness is along Y)
pr_phone_body = extrude2d({body_poly},-0.0036,0.0036) | bevel("top_rim",0.0010,2) | bevel("bottom_rim",0.0010,2) | rot(90,0,0) | mat("pr_phone_body") | smooth(38)

# Side buttons (+X power & -X volume)
pr_phone_btn_pwr = box(0.0022,0.0030,0.017) | bevel("all",0.0005,1) | move(0.0365,0,0.026) | mat("pr_phone_body")
pr_phone_btn_vol1 = box(0.0022,0.0030,0.014) | bevel("all",0.0005,1) | move(-0.0365,0,0.032) | mat("pr_phone_body")
pr_phone_btn_vol2 = box(0.0022,0.0030,0.014) | bevel("all",0.0005,1) | move(-0.0365,0,0.014) | mat("pr_phone_body")

# Front dark bezel perimeter frame (screen sits slightly proud inside at y=-0.00405)
pr_phone_front_bezel = extrude2d({glass_poly},-0.0004,0.0004) | bevel("top_rim",0.0003,1) | rot(90,0,0) | move(0,-0.00375,0) | mat("pr_phone_bezel") | smooth(35)

# Subtle 3D hairline crack lines at top-right corner of front glass (facing -Y)
pr_phone_crack_1 = tube([(0.032,-0.00438,0.068),(0.024,-0.00438,0.058),(0.018,-0.00438,0.049),(0.010,-0.00438,0.042)],0.00028) | mat("pr_phone_crack_mat")
pr_phone_crack_2 = tube([(0.024,-0.00438,0.058),(0.015,-0.00438,0.056),(0.007,-0.00438,0.051)],0.00022) | mat("pr_phone_crack_mat")
pr_phone_crack_3 = tube([(0.018,-0.00438,0.049),(0.017,-0.00438,0.036),(0.012,-0.00438,0.029)],0.00020) | mat("pr_phone_crack_mat")

# Speaker earpiece recess at top of front bezel
pr_phone_earpiece = box(0.014,0.0008,0.0016) | move(0,-0.0040,0.067) | mat("pr_phone_lens")

# Rear camera bump (+Y side)
pr_phone_cam_bump = extrude2d({cam_poly},0,0.0032) | bevel("top_rim",0.0008,2) | rot(-90,0,0) | move(-0.017,0.0035,0.052) | mat("pr_phone_body") | smooth(38)
pr_phone_lens_1 = cyl(0.0056,0.0016,segs=24,axis=y) | move(-0.022,0.0068,0.059) | mat("pr_phone_lens_ring") | smooth(40)
pr_phone_lens_1g = cyl(0.0038,0.0018,segs=20,axis=y) | move(-0.022,0.0070,0.059) | mat("pr_phone_lens") | smooth(40)
pr_phone_lens_2 = cyl(0.0056,0.0016,segs=24,axis=y) | move(-0.022,0.0068,0.044) | mat("pr_phone_lens_ring") | smooth(40)
pr_phone_lens_2g = cyl(0.0038,0.0018,segs=20,axis=y) | move(-0.022,0.0070,0.044) | mat("pr_phone_lens") | smooth(40)
pr_phone_flash = cyl(0.0024,0.0012,segs=16,axis=y) | move(-0.010,0.0066,0.059) | mat("pr_phone_flash")

# Bottom USB-C port collar
pr_phone_port = box(0.010,0.0032,0.0014) | move(0,0,-0.0748) | mat("pr_phone_lens")
"""
    write_file("phone.sculta", sculta)

    # Three switchable screen parts (only one included at a time)
    for suffix, tex, em_str in [
        ("ended", "pr_phone_ended.png", 1.15),
        ("hope", "pr_phone_hope.png", 1.25),
        ("dark", "pr_phone_dark.png", 0.08),
    ]:
        scr_text = f"""# Switchable phone screen part: {suffix} (include alongside phone.sculta)
mat_def("pr_phone_scr_{suffix}",color=(0.04,0.04,0.05),metallic=0.0,roughness=0.14,clearcoat=0.85,clearcoat_roughness=0.05,base_color_tex="{tex}",emissive=(1,1,1),emissive_tex="{tex}",emissive_strength={f(em_str)})
pr_phone_screen_{suffix} = box(0.136,0.0004,0.136) | uv_project(mode="planar",axis=y,scale=7.3529,offset=(0.5,0.5)) | rot(0,0,180) | scale(0.4706,1.0,1.0) | move(0,-0.00418,0) | mat("pr_phone_scr_{suffix}")
"""
        write_file(f"phone_screen_{suffix}.sculta", scr_text)


# ---------------------------------------------------------------------------
# Prop 2: Fridge (0.70 W x 0.70 D x 1.80 H), EP1 middle shelf at z=1.05
# ---------------------------------------------------------------------------

def build_fridge() -> None:
    # Base centre at origin: x in [-0.35, 0.35], y in [-0.35, 0.35], z in [0, 1.80]
    # Door faces -Y. Separate door pr_fridge_door pivoted on its left hinge at (-0.34, -0.345, 0.90)
    # Interior cavity liner inner faces: x in [-0.281, 0.281], y in [-0.275, 0.281], z in [0.126, 1.709]
    # Middle shelf top surface EXACTLY at z = 1.05 (z0 = 1.044, thickness = 0.006)
    # Egg tray: pale grey moulded pulp tray at RIGHT with white-cream eggs in every cup (2 x 5 = 10 eggs)
    # To the LEFT of it on frosted blue-white shelf surface: row of FOUR thin empty frosted halos,
    # each 28 mm outside diameter (r=0.014) + irregular 3..6 mm frost fringe with small crystals, 45 mm apart!

    rng = random.Random(202612)
    parts = []
    # Four frosted halos on left side of middle shelf (z=1.0500..1.0518)
    ring_xs = [-0.195, -0.150, -0.105, -0.060]  # 45 mm apart!
    for i, rx in enumerate(ring_xs, 1):
        # Core 28 mm OD ring
        parts.append(
            f'pr_fridge_ring_{i} = pipe(0.014,0.0104,0.0014,segs=28) | move({f(rx)},0.04,1.0507) | mat("pr_fridge_frost_ring") | smooth(40)'
        )
        # Irregular 3 to 6 mm outer frost fringe + small ice crystals around each halo
        # Flakes lie ALONG the rim (tangential) and overlap, so the mark reads as frost, not gear teeth.
        for j in range(30):
            ang = (j / 30.0) * math.tau + rng.uniform(-0.09, 0.09)
            fringe_r = rng.uniform(0.0126, 0.0152)
            cx = rx + fringe_r * math.cos(ang)
            cy = 0.04 + fringe_r * math.sin(ang)
            st = rng.uniform(0.0020, 0.0042)
            sr = rng.uniform(0.0007, 0.0019)
            sz = rng.uniform(0.0004, 0.0010)
            parts.append(
                f'pr_fridge_frost_halo_{i}_{j+1} = cyl({f(st)},{f(sz)},segs=9) | scale(1.0,{f(sr / st)},1.0) | rot(0,0,{f(math.degrees(ang) + 90 + rng.uniform(-14, 14))}) | move({f(cx)},{f(cy)},1.0504) | mat("pr_fridge_frost_crystal")'
            )

    # Egg tray (2 cols in X x 5 rows in Y) at right side of middle shelf (z=1.05)
    tray_cx, tray_cy = 0.165, 0.06
    egg_lines = []
    egg_idx = 1
    for ix in range(2):
        for iy in range(5):
            ex = tray_cx + (ix - 0.5) * 0.050
            ey = tray_cy + (iy - 2.0) * 0.050
            egg_lines.append(
                f'pr_fridge_egg_{egg_idx} = sphere(0.021,segs=16,rings=12) | scale(1.0,1.0,1.28) | move({f(ex)},{f(ey)},1.095) | mat("pr_fridge_egg") | smooth(50)'
            )
            egg_idx += 1

    tray_poly = "[" + ",".join(pt2(p) for p in rounded_rect_pts(0.118, 0.268, 0.014, 4)) + "]"
    parts.append(
        f'pr_fridge_egg_tray = extrude2d({tray_poly},1.050,1.084) | bevel("top_rim",0.006,2) | move({f(tray_cx)},{f(tray_cy)},0) | mat("pr_fridge_pulp") | smooth(35)'
    )
    parts.extend(egg_lines)

    cup_idx = 1
    for ix in range(2):
        for iy in range(5):
            ex = tray_cx + (ix - 0.5) * 0.050
            ey = tray_cy + (iy - 2.0) * 0.050
            parts.append(
                f'pr_fridge_cup_{cup_idx} = pipe(0.024,0.0205,0.006,segs=18) | move({f(ex)},{f(ey)},1.086) | mat("pr_fridge_pulp") | smooth(35)'
            )
            cup_idx += 1

    # Thin frost strips along the back wall edges (left, right, top, bottom)
    frost_edges = []
    for k in range(14):
        fz = 0.20 + k * 0.112 + rng.uniform(-0.02, 0.02)
        fw_l = rng.uniform(0.014, 0.028)
        fh_l = rng.uniform(0.055, 0.110)
        frost_edges.append(
            f'pr_fridge_frost_bl_{k+1} = box({f(fw_l)},0.006,{f(fh_l)}) | bevel("all",0.0018,1) | move({f(-0.278 + fw_l * 0.45)},0.279,{f(fz)}) | mat("pr_fridge_frost_crystal")'
        )
        fw_r = rng.uniform(0.014, 0.028)
        fh_r = rng.uniform(0.055, 0.110)
        frost_edges.append(
            f'pr_fridge_frost_br_{k+1} = box({f(fw_r)},0.006,{f(fh_r)}) | bevel("all",0.0018,1) | move({f(0.278 - fw_r * 0.45)},0.279,{f(fz)}) | mat("pr_fridge_frost_crystal")'
        )
    for k in range(8):
        fx = -0.22 + k * 0.062 + rng.uniform(-0.01, 0.01)
        frost_edges.append(
            f'pr_fridge_frost_bt_{k+1} = box({f(rng.uniform(0.045,0.075))},0.006,{f(rng.uniform(0.014,0.026))}) | bevel("all",0.0018,1) | move({f(fx)},0.279,1.696) | mat("pr_fridge_frost_crystal")'
        )
    parts.extend(frost_edges)

    # Leafy lettuce on lower shelf (z=0.446): overlapping curved sheets arranged in a rosette
    let_cx, let_cy, let_z = -0.15, 0.04, 0.446
    for i in range(9):
        ang = i * 40.0 + (15.0 if i % 2 else 0.0)
        tilt = 28.0 + (i % 3) * 14.0
        dist = 0.022 + (i % 3) * 0.016
        lx = let_cx + dist * math.cos(math.radians(ang))
        ly = let_cy + dist * math.sin(math.radians(ang))
        lz = let_z + 0.028 + (2 - (i % 3)) * 0.010
        mat_name = "pr_fridge_veg_green" if i % 2 == 0 else "pr_fridge_lettuce_light"
        parts.append(
            f'pr_fridge_lettuce_{i+1} = box(0.068,0.056,0.004) | bevel("all",0.0015,1) | rot({f(tilt)},{f(rng.uniform(-14,14))},{f(ang)}) | move({f(lx)},{f(ly)},{f(lz)}) | mat("{mat_name}") | smooth(45)'
        )
    parts.append(
        f'pr_fridge_lettuce_core = sphere(0.030,segs=14,rings=10) | scale(1.0,1.0,0.85) | move({f(let_cx)},{f(let_cy)},{f(let_z + 0.026)}) | mat("pr_fridge_lettuce_light") | smooth(45)'
    )

    rings_and_eggs = "\n".join(parts)

    # Shelf parameters: 4 complete flat rectangular shelves, full inner width 0.562 m, depth 0.54 m
    # 6 mm thick, pale blue-white frosted (opaque for clean raster), 14 mm white front trim
    # Middle shelf top surface EXACTLY at z = 1.050 -> z0 = 1.044
    sculta = f"""# Episode 2 Prop: Fridge (0.70 W x 0.70 D x 1.80 H), base center at origin, door faces -Y
# Separate hinged door pr_fridge_door pivoted on left hinge (-0.34, -0.345, 0.90)
# Middle shelf top surface at z=1.05 matches Episode 1: 2x5 eggs at right + 4 frosted halos at left.

mat_def("pr_fridge_enamel",color=(0.89,0.86,0.79),metallic=0.05,roughness=0.22,clearcoat=0.68,clearcoat_roughness=0.14,noise_scale=22,noise_seed=21,noise_octaves=2,noise_color=0.025,noise_roughness=0.04,weathering=0.14,weather_color=(0.66,0.62,0.54),weather_roughness=0.72,weather_scale=12,weather_seed=22,weather_ground=0.30,weather_height=0.35,weather_coverage=0.20)
mat_def("pr_fridge_liner",color=(0.80,0.88,0.95),metallic=0.0,roughness=0.42,emissive=(0.36,0.48,0.62),emissive_strength=0.26)
mat_def("pr_fridge_frost_shelf",color=(0.76,0.86,0.94),metallic=0.02,roughness=0.32,clearcoat=0.45,clearcoat_roughness=0.18)
mat_def("pr_fridge_trim",color=(0.93,0.95,0.97),metallic=0.04,roughness=0.24)
mat_def("pr_fridge_chrome",color=(0.88,0.90,0.92),metallic=0.95,roughness=0.14)
mat_def("pr_fridge_gasket",color=(0.70,0.71,0.72),metallic=0.0,roughness=0.78)
mat_def("pr_fridge_led",color=(0.90,0.96,1.0),metallic=0.0,roughness=0.18,emissive=(0.82,0.94,1.0),emissive_strength=1.6)
mat_def("pr_fridge_pulp",color=(0.56,0.57,0.58),metallic=0.0,roughness=0.92,noise_scale=110,noise_seed=23,noise_octaves=3,noise_color=0.05,noise_roughness=0.05)
mat_def("pr_fridge_egg",color=(0.93,0.90,0.85),metallic=0.0,roughness=0.48,sss=0.18,sss_color=(0.95,0.88,0.78))
mat_def("pr_fridge_frost_ring",color=(0.96,0.98,1.0),metallic=0.0,roughness=0.52,emissive=(0.84,0.93,1.0),emissive_strength=0.48)
mat_def("pr_fridge_frost_crystal",color=(0.92,0.96,1.0),metallic=0.02,roughness=0.62,emissive=(0.76,0.88,1.0),emissive_strength=0.28)
mat_def("pr_fridge_milk",color=(0.94,0.93,0.89),metallic=0.0,roughness=0.24,clearcoat=0.62,clearcoat_roughness=0.12)
mat_def("pr_fridge_cap_blue",color=(0.16,0.42,0.78),metallic=0.05,roughness=0.34)
mat_def("pr_fridge_cap_red",color=(0.76,0.16,0.14),metallic=0.05,roughness=0.32)
mat_def("pr_fridge_cap_gold",color=(0.82,0.68,0.28),metallic=0.72,roughness=0.26)
mat_def("pr_fridge_jar_jam_red",color=(0.54,0.08,0.10),metallic=0.04,roughness=0.18,clearcoat=0.80,clearcoat_roughness=0.08)
mat_def("pr_fridge_jar_jam_amber",color=(0.74,0.38,0.10),metallic=0.04,roughness=0.18,clearcoat=0.80,clearcoat_roughness=0.08)
mat_def("pr_fridge_label_cream",color=(0.93,0.90,0.80),metallic=0.0,roughness=0.68)
mat_def("pr_fridge_label_blue",color=(0.20,0.44,0.72),metallic=0.0,roughness=0.58)
mat_def("pr_fridge_label_green",color=(0.22,0.54,0.28),metallic=0.0,roughness=0.58)
mat_def("pr_fridge_label_orange",color=(0.88,0.50,0.12),metallic=0.0,roughness=0.55)
mat_def("pr_fridge_label_red",color=(0.76,0.18,0.14),metallic=0.0,roughness=0.55)
mat_def("pr_fridge_butter_dish",color=(0.90,0.92,0.90),metallic=0.04,roughness=0.24,clearcoat=0.55,clearcoat_roughness=0.14)
mat_def("pr_fridge_butter",color=(0.95,0.86,0.50),metallic=0.0,roughness=0.45)
mat_def("pr_fridge_bowl",color=(0.86,0.88,0.85),metallic=0.05,roughness=0.26,clearcoat=0.60,clearcoat_roughness=0.12)
mat_def("pr_fridge_bowl_lid",color=(0.26,0.54,0.72),metallic=0.02,roughness=0.36)
mat_def("pr_fridge_cheese",color=(0.92,0.76,0.26),metallic=0.0,roughness=0.54)
mat_def("pr_fridge_juice",color=(0.93,0.92,0.88),metallic=0.0,roughness=0.50)
mat_def("pr_fridge_sauce",color=(0.48,0.10,0.08),metallic=0.04,roughness=0.20,clearcoat=0.78,clearcoat_roughness=0.08)
mat_def("pr_fridge_veg_green",color=(0.22,0.52,0.18),metallic=0.0,roughness=0.64)
mat_def("pr_fridge_lettuce_light",color=(0.44,0.70,0.28),metallic=0.0,roughness=0.62)
mat_def("pr_fridge_veg_orange",color=(0.86,0.40,0.12),metallic=0.0,roughness=0.56)
mat_def("pr_fridge_veg_red",color=(0.78,0.14,0.12),metallic=0.0,roughness=0.30,clearcoat=0.42,clearcoat_roughness=0.16)

# Outer hollow cabinet shell (cream enamel) + base kickplate & feet
pr_fridge_foot_fl = cyl(0.025,0.03,segs=16) | move(-0.29,-0.29,0.015) | mat("pr_fridge_gasket")
pr_fridge_foot_fr = cyl(0.025,0.03,segs=16) | move(0.29,-0.29,0.015) | mat("pr_fridge_gasket")
pr_fridge_foot_bl = cyl(0.025,0.03,segs=16) | move(-0.29,0.29,0.015) | mat("pr_fridge_gasket")
pr_fridge_foot_br = cyl(0.025,0.03,segs=16) | move(0.29,0.29,0.015) | mat("pr_fridge_gasket")

pr_fridge_back = box(0.70,0.055,1.77,z0=0.03) | bevel("all",0.014,2) | move(0,0.3225,0) | mat("pr_fridge_enamel") | smooth(35)
pr_fridge_side_l = box(0.055,0.64,1.77,z0=0.03) | bevel("all",0.014,2) | move(-0.3225,0.0,0) | mat("pr_fridge_enamel") | smooth(35)
pr_fridge_side_r = box(0.055,0.64,1.77,z0=0.03) | bevel("all",0.014,2) | move(0.3225,0.0,0) | mat("pr_fridge_enamel") | smooth(35)
pr_fridge_top = box(0.70,0.67,0.065,z0=1.735) | bevel("all",0.018,2) | move(0,0.015,0) | mat("pr_fridge_enamel") | smooth(35)
pr_fridge_bottom = box(0.70,0.67,0.08,z0=0.03) | bevel("all",0.014,2) | move(0,0.015,0) | mat("pr_fridge_enamel") | smooth(35)

# Cool pale blue-white interior liner walls (inner faces: x in [-0.281,0.281], y <= 0.281)
pr_fridge_liner_back = box(0.59,0.018,1.62,z0=0.11) | move(0,0.290,0) | mat("pr_fridge_liner")
pr_fridge_liner_l = box(0.018,0.58,1.62,z0=0.11) | move(-0.290,0.0,0) | mat("pr_fridge_liner")
pr_fridge_liner_r = box(0.018,0.58,1.62,z0=0.11) | move(0.290,0.0,0) | mat("pr_fridge_liner")
pr_fridge_liner_top = box(0.59,0.58,0.018,z0=1.718) | move(0,0.0,0) | mat("pr_fridge_liner")
pr_fridge_liner_bot = box(0.59,0.58,0.018,z0=0.108) | move(0,0.0,0) | mat("pr_fridge_liner")

# Interior lamp housing at top ceiling (housing + diffuser lens + emissive core)
pr_fridge_lamp_housing = box(0.42,0.095,0.030,z0=1.688) | bevel("all",0.008,2) | move(0,-0.04,0) | mat("pr_fridge_trim") | smooth(35)
pr_fridge_light = box(0.37,0.058,0.014,z0=1.680) | bevel("all",0.004,1) | move(0,-0.04,0) | mat("pr_fridge_led")

# 4 complete flat rectangular shelves spanning full inner width (0.562 m) and depth (0.54 m)
# 6 mm thick, pale blue-white frosted, 14 mm white front trim. Middle shelf top EXACTLY at z=1.050
pr_fridge_shelf_1 = box(0.562,0.54,0.006,z0=0.440) | bevel("all",0.001,1) | move(0,0.010,0) | mat("pr_fridge_frost_shelf")
pr_fridge_shelf_1_trim = box(0.562,0.014,0.014,z0=0.436) | bevel("all",0.002,1) | move(0,-0.264,0) | mat("pr_fridge_trim")

pr_fridge_shelf_2 = box(0.562,0.54,0.006,z0=0.730) | bevel("all",0.001,1) | move(0,0.010,0) | mat("pr_fridge_frost_shelf")
pr_fridge_shelf_2_trim = box(0.562,0.014,0.014,z0=0.726) | bevel("all",0.002,1) | move(0,-0.264,0) | mat("pr_fridge_trim")

pr_fridge_shelf_3 = box(0.562,0.54,0.006,z0=1.044) | bevel("all",0.001,1) | move(0,0.010,0) | mat("pr_fridge_frost_shelf")
pr_fridge_shelf_3_trim = box(0.562,0.014,0.014,z0=1.040) | bevel("all",0.002,1) | move(0,-0.264,0) | mat("pr_fridge_trim")

pr_fridge_shelf_4 = box(0.562,0.54,0.006,z0=1.380) | bevel("all",0.001,1) | move(0,0.010,0) | mat("pr_fridge_frost_shelf")
pr_fridge_shelf_4_trim = box(0.562,0.014,0.014,z0=1.376) | bevel("all",0.002,1) | move(0,-0.264,0) | mat("pr_fridge_trim")

# EPISODE 1 CLUE on middle shelf (z=1.05): 4 frosted halos left + 2x5 egg tray right (clear space between!)
{rings_and_eggs}

# --- UPPER SHELF (top z=1.386): milk bottle, juice carton, 2 jam jars, sauce bottle ---
# Milk bottle + plain blue label band + screw cap
pr_fridge_milk = revolve([(0,0),(0.044,0),(0.046,0.008),(0.046,0.135),(0.022,0.195),(0.020,0.228),(0,0.228)],segs=22) | move(-0.18,0.06,1.386) | mat("pr_fridge_milk") | smooth(40)
pr_fridge_milk_lbl = cyl(0.0472,0.056,segs=22) | move(-0.18,0.06,1.462) | mat("pr_fridge_label_blue") | smooth(40)
pr_fridge_milk_cap = cyl(0.023,0.020,segs=18) | bevel("top_rim",0.003,1) | move(-0.18,0.06,1.622) | mat("pr_fridge_cap_blue") | smooth(35)

# Juice carton (gable-top + plain orange band + screw cap)
pr_fridge_juice = box(0.078,0.078,0.185,z0=1.386) | bevel("all",0.004,1) | move(-0.06,0.08,0) | mat("pr_fridge_juice")
pr_fridge_juice_lbl = box(0.080,0.080,0.068,z0=1.445) | bevel("all",0.003,1) | move(-0.06,0.08,0) | mat("pr_fridge_label_orange")
pr_fridge_juice_top = box(0.076,0.076,0.040,z0=1.568) | bevel("top_rim",0.012,2) | move(-0.06,0.08,0) | mat("pr_fridge_juice")
pr_fridge_juice_cap = cyl(0.012,0.012,segs=16) | move(-0.06,0.065,1.610) | mat("pr_fridge_cap_red")

# Jam jar 1 (berry red) + gold lid + cream band label
pr_fridge_jar_1 = cyl(0.036,0.108,segs=20) | bevel("top_rim",0.004,1) | bevel("bottom_rim",0.003,1) | move(0.05,0.08,1.440) | mat("pr_fridge_jar_jam_red") | smooth(40)
pr_fridge_jar_1_lbl = cyl(0.0372,0.046,segs=20) | move(0.05,0.08,1.438) | mat("pr_fridge_label_cream") | smooth(40)
pr_fridge_jar_1_lid = cyl(0.034,0.016,segs=20) | bevel("top_rim",0.002,1) | move(0.05,0.08,1.500) | mat("pr_fridge_cap_gold") | smooth(35)

# Jam jar 2 (amber marmalade) + gold lid + green band label
pr_fridge_jar_2 = cyl(0.038,0.118,segs=20) | bevel("top_rim",0.004,1) | bevel("bottom_rim",0.003,1) | move(0.15,0.04,1.445) | mat("pr_fridge_jar_jam_amber") | smooth(40)
pr_fridge_jar_2_lbl = cyl(0.0392,0.048,segs=20) | move(0.15,0.04,1.444) | mat("pr_fridge_label_green") | smooth(40)
pr_fridge_jar_2_lid = cyl(0.036,0.016,segs=20) | bevel("top_rim",0.002,1) | move(0.15,0.04,1.510) | mat("pr_fridge_cap_gold") | smooth(35)

# Sauce bottle + red label band + cap
pr_fridge_sauce = revolve([(0,0),(0.030,0),(0.031,0.008),(0.031,0.105),(0.016,0.155),(0.015,0.195),(0,0.195)],segs=20) | move(0.23,0.12,1.386) | mat("pr_fridge_sauce") | smooth(40)
pr_fridge_sauce_lbl = cyl(0.0322,0.048,segs=20) | move(0.23,0.12,1.448) | mat("pr_fridge_label_red") | smooth(40)
pr_fridge_sauce_cap = cyl(0.017,0.018,segs=18) | move(0.23,0.12,1.588) | mat("pr_fridge_cap_red") | smooth(35)

# --- SECOND SHELF (top z=0.736): butter dish, covered bowl, cheese wedge ---
# Butter dish (base tray + butter block + bevelled lid)
pr_fridge_butter_base = box(0.140,0.095,0.012,z0=0.736) | bevel("all",0.003,1) | move(-0.15,0.02,0) | mat("pr_fridge_butter_dish") | smooth(35)
pr_fridge_butter_block = box(0.104,0.064,0.038,z0=0.748) | bevel("all",0.003,1) | move(-0.15,0.02,0) | mat("pr_fridge_butter")
pr_fridge_butter_lid = box(0.122,0.078,0.046,z0=0.748) | bevel("top_rim",0.008,2) | move(-0.15,0.02,0) | mat("pr_fridge_butter_dish") | smooth(35)
pr_fridge_butter_knob = box(0.044,0.018,0.012,z0=0.793) | bevel("all",0.003,1) | move(-0.15,0.02,0) | mat("pr_fridge_butter_dish")

# Covered bowl (ceramic bowl + blue lid + rim)
pr_fridge_bowl = revolve([(0,0),(0.058,0),(0.072,0.020),(0.088,0.068),(0.092,0.084),(0.084,0.084),(0.068,0.030),(0,0.022)],segs=24) | move(0.06,0.06,0.736) | mat("pr_fridge_bowl") | smooth(40)
pr_fridge_bowl_lid = cyl(0.095,0.014,segs=24) | bevel("top_rim",0.004,1) | move(0.06,0.06,0.824) | mat("pr_fridge_bowl_lid") | smooth(40)
pr_fridge_bowl_knob = cyl(0.014,0.010,segs=16) | bevel("top_rim",0.002,1) | move(0.06,0.06,0.835) | mat("pr_fridge_bowl_lid")

# Cheese wedge (bevelled triangular prism)
pr_fridge_cheese = extrude2d([(-0.055,-0.042),(0.055,-0.042),(0.055,0.042)],0.736,0.792) | bevel("all",0.004,1) | rot(0,0,-22) | move(0.20,-0.04,0) | mat("pr_fridge_cheese") | smooth(30)

# --- LOWER SHELF (top z=0.446): leafy lettuce (above), 3 tomatoes, 2 carrots ---
pr_fridge_veg_tom1 = sphere(0.034,segs=16,rings=10) | scale(1.06,1.06,0.84) | move(0.03,-0.04,0.474) | mat("pr_fridge_veg_red") | smooth(45)
pr_fridge_veg_tom1_stem = cyl(0.006,0.008,segs=8) | move(0.03,-0.04,0.504) | mat("pr_fridge_veg_green")
pr_fridge_veg_tom2 = sphere(0.032,segs=16,rings=10) | scale(1.06,1.06,0.84) | move(0.11,0.02,0.473) | mat("pr_fridge_veg_red") | smooth(45)
pr_fridge_veg_tom2_stem = cyl(0.006,0.008,segs=8) | move(0.11,0.02,0.501) | mat("pr_fridge_veg_green")
pr_fridge_veg_tom3 = sphere(0.033,segs=16,rings=10) | scale(1.06,1.06,0.84) | move(0.04,0.05,0.474) | mat("pr_fridge_veg_red") | smooth(45)
pr_fridge_veg_tom3_stem = cyl(0.006,0.008,segs=8) | move(0.04,0.05,0.502) | mat("pr_fridge_veg_green")

pr_fridge_veg_car1 = cone(0.017,0.005,0.18,segs=14) | rot(0,82,18) | move(0.16,0.14,0.464) | mat("pr_fridge_veg_orange") | smooth(40)
pr_fridge_veg_car1_top = cone(0.012,0.003,0.032,segs=8) | rot(0,-98,18) | move(0.06,0.108,0.472) | mat("pr_fridge_veg_green")
pr_fridge_veg_car2 = cone(0.016,0.005,0.17,segs=14) | rot(0,84,-10) | move(0.17,0.08,0.463) | mat("pr_fridge_veg_orange") | smooth(40)
pr_fridge_veg_car2_top = cone(0.011,0.003,0.030,segs=8) | rot(0,-96,-10) | move(0.075,0.096,0.470) | mat("pr_fridge_veg_green")

# Separate hinged door on left hinge (-0.34, -0.345, 0.90), facing -Y
pr_fridge_door = box(0.696,0.062,1.768,z0=0.032) | bevel("all",0.022,3) | move(0,-0.351,0) | mat("pr_fridge_enamel") | smooth(38) | pivot((-0.34,-0.345,0.90))
pr_fridge_door_gasket = box(0.640,0.018,1.710,z0=0.060) | move(0,-0.312,0) | mat("pr_fridge_gasket") | group("pr_fridge_door",pivot=(-0.34,-0.345,0.90))
pr_fridge_door_handle = box(0.026,0.052,0.46,z0=0.92) | bevel("all",0.008,2) | move(0.285,-0.402,0) | mat("pr_fridge_chrome") | smooth(40) | group("pr_fridge_door",pivot=(-0.34,-0.345,0.90))
pr_fridge_door_rack1 = box(0.56,0.085,0.055,z0=0.46) | bevel("all",0.006,1) | move(0,-0.265,0) | mat("pr_fridge_trim") | group("pr_fridge_door",pivot=(-0.34,-0.345,0.90))
pr_fridge_door_rack2 = box(0.56,0.085,0.055,z0=0.84) | bevel("all",0.006,1) | move(0,-0.265,0) | mat("pr_fridge_trim") | group("pr_fridge_door",pivot=(-0.34,-0.345,0.90))
pr_fridge_door_rack3 = box(0.56,0.085,0.055,z0=1.24) | bevel("all",0.006,1) | move(0,-0.265,0) | mat("pr_fridge_trim") | group("pr_fridge_door",pivot=(-0.34,-0.345,0.90))
# Copy of cake recipe card pinned to the outside of the fridge door (grouped with pr_fridge_door)
mat_def("pr_fridge_card_mat",color=(0.94,0.91,0.83),metallic=0.0,roughness=0.82,base_color_tex="pr_cake_card.png")
mat_def("pr_fridge_magnet_mat",color=(0.78,0.12,0.10),metallic=0.08,roughness=0.28,clearcoat=0.65,clearcoat_roughness=0.12)
pr_fridge_card = box(0.150,0.0012,0.150) | uv_project(mode="planar",axis=y,scale=6.6667,offset=(0.5,0.5)) | rot(0,0,180) | scale(1.0,1.0,0.6667) | move(-0.04,-0.3835,1.40) | mat("pr_fridge_card_mat") | group("pr_fridge_door",pivot=(-0.34,-0.345,0.90))
pr_fridge_card_magnet = cyl(0.0085,0.0055,segs=24,axis=y) | bevel("all",0.0016,1) | move(-0.04,-0.3865,1.442) | mat("pr_fridge_magnet_mat") | smooth(40) | group("pr_fridge_door",pivot=(-0.34,-0.345,0.90))
"""
    write_file("fridge.sculta", sculta)


# ---------------------------------------------------------------------------
# Prop 3 & 4: Pym Vial (22mm dia x 70mm) + Titanium Vial Case (0.32x0.20x0.12)
# ---------------------------------------------------------------------------

def build_vial_and_case() -> None:
    # Single vial: 22 mm dia (r=0.011) x 70 mm tall (z=0..0.070), base centre at origin
    # Base steel cap 10 mm (0..0.010), steel collar 4 mm (0.010..0.014), glowing red liquid 40 mm (0.014..0.054),
    # steel collar 4 mm (0.054..0.058), top steel cap 12 mm (0.058..0.070) with knurled ring.
    # Two 1.2 mm steel guard bars on opposite sides + thin bright vertical highlight strip on the liquid.
    knurl_lines = []
    for k in range(16):
        ang = k * (360.0 / 16.0)
        rad = math.radians(ang)
        kx = 0.0111 * math.cos(rad)
        ky = 0.0111 * math.sin(rad)
        knurl_lines.append(
            f'pr_vial_knurl_{k+1} = box(0.0012,0.0012,0.0065) | rot(0,0,{f(ang)}) | move({f(kx)},{f(ky)},0.062) | mat("pr_vial_steel")'
        )

    vial_sculta = f"""# Episode 2 Prop: Pym Vial (22 mm dia x 70 mm tall), base centre at origin

mat_def("pr_vial_steel",color=(0.74,0.77,0.81),metallic=0.92,roughness=0.22,noise_scale=120,noise_seed=31,noise_octaves=2,noise_color=0.03,noise_roughness=0.06)
mat_def("pr_vial_liquid",color=(1.0,0.06,0.02),metallic=0.0,roughness=0.08,clearcoat=1.0,clearcoat_roughness=0.03,emissive=(1.0,0.08,0.02),emissive_strength=2.6)
mat_def("pr_vial_highlight",color=(1.0,0.86,0.82),metallic=0.0,roughness=0.04,emissive=(1.0,0.82,0.76),emissive_strength=3.4)

pr_vial_cap_bot = cyl(0.0110,0.010,segs=24) | bevel("bottom_rim",0.0012,2) | bevel("top_rim",0.0006,1) | move(0,0,0.005) | mat("pr_vial_steel") | smooth(40)
pr_vial_collar_bot = pipe(0.0110,0.0086,0.004,segs=24) | move(0,0,0.012) | mat("pr_vial_steel") | smooth(40)
pr_vial_core_red = cyl(0.0092,0.040,segs=24) | move(0,0,0.034) | mat("pr_vial_liquid") | smooth(40)
pr_vial_highlight = cyl(0.0009,0.038,segs=10) | move(-0.0032,-0.0085,0.034) | mat("pr_vial_highlight") | smooth(35)
pr_vial_guard_l = cyl(0.0006,0.048,segs=10) | move(-0.0102,0,0.034) | mat("pr_vial_steel") | smooth(35)
pr_vial_guard_r = cyl(0.0006,0.048,segs=10) | move(0.0102,0,0.034) | mat("pr_vial_steel") | smooth(35)
pr_vial_collar_top = pipe(0.0110,0.0086,0.004,segs=24) | move(0,0,0.056) | mat("pr_vial_steel") | smooth(40)
pr_vial_cap_top = cyl(0.0110,0.012,segs=24) | bevel("top_rim",0.0014,2) | bevel("bottom_rim",0.0006,1) | move(0,0,0.064) | mat("pr_vial_steel") | smooth(40)
{chr(10).join(knurl_lines)}
"""
    write_file("vial.sculta", vial_sculta)

    # Titanium Vial Case: 0.32 x 0.20 x 0.12 m, base centre at origin, front faces -Y
    # Lid pr_case_lid hinged at back (0, 0.10, 0.088)
    # Near-black foam inside with 4 clean angled slots holding 4 vials tilted at 35 deg (tops to the back +Y)
    # At least 65% of each red column visible from the front above!
    # Tilt math: vial axis rotated rot(-55, 0, 0) puts vial axis at 35 deg above horizontal, top pointing to +Y/+Z!
    # Let's check rot(-55, 0, 0) on (0,0,1):
    #   y' = -z*sin(-55) = +0.819, z' = z*cos(-55) = +0.574  -> 35 deg above horizontal toward +Y!
    tilt_deg = -55.0
    tilt_rad = math.radians(35.0)  # elevation above horizontal
    dy_dir = math.cos(tilt_rad)    # +0.819 along +Y
    dz_dir = math.sin(tilt_rad)    # +0.574 along +Z
    xs = [-0.096, -0.032, 0.032, 0.096]
    # Center of tilted vial in case (vial local z goes 0..0.070, center at 0.035)
    vc_y = -0.010
    vc_z = 0.066

    def vial_pt(x: float, local_z: float) -> tuple[float, float, float]:
        s = local_z - 0.035
        return (x, vc_y + s * dy_dir, vc_z + s * dz_dir)

    vial_entries = []
    slot_cuts = []
    for i, x in enumerate(xs, 1):
        # Clean angled rectangular slot carved into foam right beneath the vial
        slot_cuts.append(
            f"cut(box(0.028,0.082,0.044) | rot({f(tilt_deg)},0,0),at=({f(x)},{f(vc_y - 0.003)},{f(vc_z - 0.011)}))"
        )
        cb = vial_pt(x, 0.005)
        cob = vial_pt(x, 0.012)
        liq = vial_pt(x, 0.034)
        # Highlight sits on top-front surface of the red liquid column
        hl_n_y, hl_n_z = -dz_dir, dy_dir  # normal facing front-above (-Y, +Z)
        hl = (x - 0.003, liq[1] + 0.0088 * hl_n_y, liq[2] + 0.0088 * hl_n_z)
        gl = vial_pt(x - 0.0102, 0.034)
        gr = vial_pt(x + 0.0102, 0.034)
        cot = vial_pt(x, 0.056)
        ct = vial_pt(x, 0.064)
        kr = vial_pt(x, 0.062)
        vial_entries.append(
            f"""pr_case_vial_{i}_cb = cyl(0.0110,0.010,segs=20) | rot({f(tilt_deg)},0,0) | move{pt3(cb)} | mat("pr_vial_steel") | smooth(40)
pr_case_vial_{i}_cob = pipe(0.0110,0.0086,0.004,segs=20) | rot({f(tilt_deg)},0,0) | move{pt3(cob)} | mat("pr_vial_steel") | smooth(40)
pr_case_vial_{i}_liq = cyl(0.0092,0.040,segs=22) | rot({f(tilt_deg)},0,0) | move{pt3(liq)} | mat("pr_vial_liquid") | smooth(40)
pr_case_vial_{i}_hl = cyl(0.0010,0.038,segs=10) | rot({f(tilt_deg)},0,0) | move{pt3(hl)} | mat("pr_vial_highlight") | smooth(35)
pr_case_vial_{i}_gl = cyl(0.0007,0.048,segs=10) | rot({f(tilt_deg)},0,0) | move{pt3(gl)} | mat("pr_vial_steel") | smooth(35)
pr_case_vial_{i}_gr = cyl(0.0007,0.048,segs=10) | rot({f(tilt_deg)},0,0) | move{pt3(gr)} | mat("pr_vial_steel") | smooth(35)
pr_case_vial_{i}_cot = pipe(0.0110,0.0086,0.004,segs=20) | rot({f(tilt_deg)},0,0) | move{pt3(cot)} | mat("pr_vial_steel") | smooth(40)
pr_case_vial_{i}_ct = cyl(0.0110,0.012,segs=20) | rot({f(tilt_deg)},0,0) | move{pt3(ct)} | mat("pr_vial_steel") | smooth(40)
pr_case_vial_{i}_knurl = pipe(0.0116,0.0108,0.0055,segs=14) | rot({f(tilt_deg)},0,0) | move{pt3(kr)} | mat("pr_vial_steel")"""
        )

    case_vials_block = "\n".join(vial_entries)
    case_holes = " | ".join(slot_cuts)

    case_sculta = f"""# Episode 2 Prop: Titanium Vial Case (0.32 x 0.20 x 0.12 m), base centre at origin
# Separate lid pr_case_lid hinged at back (0, 0.10, 0.088). Holds 4 Pym vials at 35 deg in foam slots.

mat_def("pr_case_ti",color=(0.38,0.40,0.43),metallic=0.86,roughness=0.38,anisotropy=0.45,noise_scale=90,noise_seed=41,noise_octaves=3,noise_color=0.04,noise_roughness=0.06,weathering=0.12,weather_color=(0.24,0.22,0.20),weather_roughness=0.72,weather_scale=40,weather_seed=42,weather_coverage=0.16)
mat_def("pr_case_dark_metal",color=(0.14,0.15,0.17),metallic=0.86,roughness=0.32)
mat_def("pr_case_foam",color=(0.032,0.034,0.038),metallic=0.0,roughness=0.96,noise_scale=200,noise_seed=43,noise_octaves=3,noise_color=0.02,noise_roughness=0.03)
mat_def("pr_vial_steel",color=(0.74,0.77,0.81),metallic=0.92,roughness=0.22)
mat_def("pr_vial_liquid",color=(1.0,0.06,0.02),metallic=0.0,roughness=0.08,clearcoat=1.0,clearcoat_roughness=0.03,emissive=(1.0,0.08,0.02),emissive_strength=2.6)
mat_def("pr_vial_highlight",color=(1.0,0.86,0.82),metallic=0.0,roughness=0.04,emissive=(1.0,0.82,0.76),emissive_strength=3.4)

# Lower shell (hollow interior)
pr_case_base = box(0.32,0.20,0.088,z0=0) | bevel("all",0.008,2) | cut(box(0.288,0.168,0.078,z0=0.014)) | mat("pr_case_ti") | smooth(35)

# Near-black foam insert with 4 clean angled slots
pr_case_foam = box(0.286,0.166,0.056,z0=0.014) | bevel("top_rim",0.003,1) | {case_holes} | mat("pr_case_foam")

# Two front latches
pr_case_latch_l = box(0.032,0.016,0.038,z0=0.052) | bevel("all",0.0025,1) | move(-0.085,-0.104,0) | mat("pr_case_dark_metal")
pr_case_latch_r = box(0.032,0.016,0.038,z0=0.052) | bevel("all",0.0025,1) | move(0.085,-0.104,0) | mat("pr_case_dark_metal")

# Front handle bar
pr_case_handle = box(0.11,0.022,0.016,z0=0.038) | bevel("all",0.004,1) | move(0,-0.112,0) | mat("pr_case_dark_metal")

# Four Pym vials tilted at 35 deg (tops to back) inside the 4 clean foam slots
{case_vials_block}

# Separate hinged lid pivoted at back edge (0, 0.10, 0.088)
pr_case_lid = box(0.32,0.20,0.032,z0=0.088) | bevel("all",0.008,2) | mat("pr_case_ti") | smooth(35) | pivot((0,0.10,0.088))
pr_case_lid_rib1 = box(0.24,0.012,0.006,z0=0.118) | bevel("all",0.002,1) | move(0,-0.045,0) | mat("pr_case_dark_metal") | group("pr_case_lid",pivot=(0,0.10,0.088))
pr_case_lid_rib2 = box(0.24,0.012,0.006,z0=0.118) | bevel("all",0.002,1) | move(0,0.045,0) | mat("pr_case_dark_metal") | group("pr_case_lid",pivot=(0,0.10,0.088))
pr_case_hinge_l = cyl(0.007,0.040,segs=14,axis=x) | move(-0.09,0.101,0.088) | mat("pr_case_dark_metal") | group("pr_case_lid",pivot=(0,0.10,0.088))
pr_case_hinge_r = cyl(0.007,0.040,segs=14,axis=x) | move(0.09,0.101,0.088) | mat("pr_case_dark_metal") | group("pr_case_lid",pivot=(0,0.10,0.088))
"""
    write_file("vial_case.sculta", case_sculta)


# ---------------------------------------------------------------------------
# Prop 5: Jump Disc (90 mm dia x 18 mm) + jump_disc_loaded.sculta
# ---------------------------------------------------------------------------

def build_jump_disc() -> None:
    # 90 mm dia (r=0.045) x 18 mm (z=0..0.018), base centre at origin
    # 4 vial sockets around central ring, fine grooves, 4 ring lights pr_disc_light_1..4
    socket_angles = [0, 90, 180, 270]
    sockets = []
    lights = []
    loaded_vials = []
    for i, ang in enumerate(socket_angles, 1):
        rad = math.radians(ang)
        sx, sy = 0.031 * math.cos(rad), 0.031 * math.sin(rad)
        sockets.append(
            f'pr_disc_socket_{i} = box(0.022,0.018,0.011,z0=0.009) | bevel("all",0.002,1) | rot(0,0,{ang}) | move({f(sx)},{f(sy)},0) | mat("pr_disc_red") | smooth(30)'
        )
        # Ring light arc / segment around central core (4 independent parts)
        lx, ly = 0.0185 * math.cos(rad + math.radians(45)), 0.0185 * math.sin(rad + math.radians(45))
        lights.append(
            f'pr_disc_light_{i} = box(0.014,0.0045,0.003,z0=0.0165) | bevel("all",0.0008,1) | rot(0,0,{ang + 135}) | move({f(lx)},{f(ly)},0) | mat("pr_disc_light_mat_{i}")'
        )
        # Radially locked Pym vial (lying horizontally pointing outward, with highlight + guard bars + knurled cap)
        vx, vy = 0.042 * math.cos(rad), 0.042 * math.sin(rad)
        nx, ny = -math.sin(rad), math.cos(rad)
        loaded_vials.append(
            f"""pr_disc_vial_{i}_liq = cyl(0.0062,0.025,segs=18,axis=x) | rot(0,0,{ang}) | move({f(vx)},{f(vy)},0.0145) | mat("pr_vial_liquid") | smooth(35)
pr_disc_vial_{i}_hl = cyl(0.0008,0.023,segs=10,axis=x) | rot(0,0,{ang}) | move({f(vx)},{f(vy)},0.0205) | mat("pr_vial_highlight") | smooth(35)
pr_disc_vial_{i}_gl = cyl(0.0006,0.027,segs=10,axis=x) | rot(0,0,{ang}) | move({f(vx + 0.0068 * nx)},{f(vy + 0.0068 * ny)},0.0145) | mat("pr_vial_steel") | smooth(35)
pr_disc_vial_{i}_gr = cyl(0.0006,0.027,segs=10,axis=x) | rot(0,0,{ang}) | move({f(vx - 0.0068 * nx)},{f(vy - 0.0068 * ny)},0.0145) | mat("pr_vial_steel") | smooth(35)
pr_disc_vial_{i}_cap1 = cyl(0.0072,0.0075,segs=18,axis=x) | rot(0,0,{ang}) | move({f(0.029 * math.cos(rad))},{f(0.029 * math.sin(rad))},0.0145) | mat("pr_vial_steel") | smooth(35)
pr_disc_vial_{i}_cap2 = cyl(0.0072,0.0085,segs=18,axis=x) | rot(0,0,{ang}) | move({f(0.055 * math.cos(rad))},{f(0.055 * math.sin(rad))},0.0145) | mat("pr_vial_steel") | smooth(35)"""
        )

    light_mats = "\n".join(
        f'mat_def("pr_disc_light_mat_{i}",color=(0.95,0.22,0.16),metallic=0.0,roughness=0.22,emissive=(1.0,0.12,0.08),emissive_strength=1.15)'
        for i in range(1, 5)
    )

    base_sculta = f"""# Episode 2 Prop: Jump Disc (90 mm dia x 18 mm), base centre at origin
# Ring light parts pr_disc_light_1..4 can be brightened one by one.

mat_def("pr_disc_gunmetal",color=(0.21,0.22,0.25),metallic=0.90,roughness=0.30,noise_scale=110,noise_seed=51,noise_octaves=3,noise_color=0.05,noise_roughness=0.08,weathering=0.18,weather_color=(0.32,0.26,0.24),weather_roughness=0.68,weather_scale=50,weather_seed=52,weather_coverage=0.22)
mat_def("pr_disc_red",color=(0.56,0.12,0.10),metallic=0.45,roughness=0.38,weathering=0.20,weather_color=(0.26,0.24,0.24),weather_roughness=0.65,weather_scale=60,weather_seed=53,weather_coverage=0.25)
mat_def("pr_disc_core",color=(0.14,0.15,0.18),metallic=0.85,roughness=0.26)
{light_mats}

# Stepped gunmetal body with concentric grooves
pr_disc_body = revolve([(0,0),(0.043,0),(0.045,0.002),(0.045,0.011),(0.043,0.0135),(0.036,0.014),(0.034,0.017),(0.024,0.017),(0.022,0.018),(0.014,0.018),(0.012,0.015),(0,0.015)],segs=48) | mat("pr_disc_gunmetal") | smooth(35)
pr_disc_ring_red = pipe(0.037,0.0335,0.0026,segs=48) | move(0,0,0.0142) | mat("pr_disc_red") | smooth(38)
pr_disc_hub = cyl(0.0115,0.004,segs=24) | bevel("top_rim",0.0012,2) | move(0,0,0.0145) | mat("pr_disc_core") | smooth(35)
pr_disc_groove1 = pipe(0.0452,0.0435,0.0016,segs=48) | move(0,0,0.0065) | mat("pr_disc_core") | smooth(35)

# 4 vial sockets around central ring
{chr(10).join(sockets)}

# 4 independent ring lights
{chr(10).join(lights)}
"""
    write_file("jump_disc.sculta", base_sculta)

    loaded_sculta = base_sculta + f"""
# Loaded variant: 4 Pym vials locked radially in sockets
mat_def("pr_vial_steel",color=(0.74,0.77,0.81),metallic=0.92,roughness=0.22)
mat_def("pr_vial_liquid",color=(1.0,0.06,0.02),metallic=0.0,roughness=0.08,clearcoat=1.0,clearcoat_roughness=0.03,emissive=(1.0,0.08,0.02),emissive_strength=2.6)
mat_def("pr_vial_highlight",color=(1.0,0.86,0.82),metallic=0.0,roughness=0.04,emissive=(1.0,0.82,0.76),emissive_strength=3.4)
{chr(10).join(loaded_vials)}
"""
    write_file("jump_disc_loaded.sculta", loaded_sculta)


# ---------------------------------------------------------------------------
# Prop 6: Original Family Van (4.8 L x 1.9 W x 1.95 H m), wheels on z=0, front -Y
# ---------------------------------------------------------------------------

def build_van() -> None:
    # Original vintage family van: 1.90 W x 4.80 L x 1.95 H m, front -Y, wheels on z=0
    # Body side as curved extruded side profile:
    #   - sloping bonnet 0.75 m long: y=-2.28 (z=0.92) rising to y=-1.53 (z=1.08)
    #   - windscreen raked 35 deg from vertical: y=-1.53 (z=1.08) to y=-1.026 (z=1.80)
    #   - roof with 0.10 m edge radius & slight crown (peaking z=1.95)
    #   - upright rounded rear (y=+2.28)
    #   - lower body rounded inwards by 0.05 m at the sill (x = +-0.89 at sill vs +-0.94 beltline)
    #   - all body edge radii >= 0.03 m
    # Four real semicircular wheel arches (r=0.42 m) centred on axles (y=-1.48, +1.42; z=0.36)
    # Tyres r=0.36, width=0.21, recessed 0.03 m inside body side (outer face at +-0.91 -> center +-0.805)

    def side_poly(yz_pts: list[tuple[float, float]]) -> str:
        # extrude2d(pts, x0, x1) | rot(0,90,0) maps (px, py, z) -> (z, py, -px)
        # Passing (-z, y) yields world (x=extrude, y=y, z=z)
        return "[" + ",".join(pt2((-z, y)) for y, z in yz_pts) + "]"

    def arch_pts(ay: float, r: float = 0.42, segs: int = 12) -> list[tuple[float, float]]:
        # Semicircular cut-out tracing from front (-r) up over top (+r) to rear (+r)
        return [
            (ay - r * math.cos(math.pi * i / segs), 0.36 + r * math.sin(math.pi * i / segs))
            for i in range(segs + 1)
        ]

    # Lower blue body side profile (with real curved nose, 0.75 m sloping bonnet, and 2 semicircular wheel arches)
    lower_yz = [
        (-2.22, 0.42),
        (-2.28, 0.48),
        (-2.30, 0.62),
        (-2.29, 0.84),
        (-2.26, 0.92),  # start of 0.75 m sloping bonnet
        (-2.06, 0.975),
        (-1.82, 1.03),
        (-1.53, 1.08),  # end of bonnet / base of 35-deg windscreen
        (2.20, 1.08),
        (2.27, 1.02),
        (2.29, 0.86),
        (2.29, 0.50),
        (2.22, 0.42),
        (1.86, 0.42),
    ]
    # Rear arch reversed (from +r to -r) then front arch reversed
    lower_yz += list(reversed(arch_pts(1.42, 0.42, 12)))
    lower_yz += list(reversed(arch_pts(-1.48, 0.42, 12)))
    lower_yz.append((-1.92, 0.42))
    lower_poly = side_poly(lower_yz)

    # Tucked lower sill / rocker strip (0.05 m inward tuck at sill: x in [-0.89, +0.89])
    # Built as a smooth lower skirt between arches + front/rear lower valance
    # Roof curved side profile (0.10 m front & rear edge radius + slight crown peaking z=1.95)
    roof_yz = [
        (-1.04, 1.79),
        (-1.00, 1.85),
        (-0.92, 1.895),
        (-0.60, 1.925),
        (0.0, 1.945),
        (0.60, 1.95),
        (1.25, 1.945),
        (1.85, 1.93),
        (2.14, 1.90),
        (2.22, 1.84),
        (2.25, 1.76),
        (2.18, 1.76),
        (-0.96, 1.76),
    ]
    roof_poly = side_poly(roof_yz)

    # Wheel arches (raised 0.03 m lip + dark inner well liners + detailed wheels w/ 8 rim holes & hub cap)
    wheels = [
        ("fl", -0.805, -1.48, -1),
        ("fr", 0.805, -1.48, 1),
        ("rl", -0.805, 1.42, -1),
        ("rr", 0.805, 1.42, 1),
    ]
    wheel_lines = []
    arch_lines = []
    for tag, wx, wy, side in wheels:
        # Raised 0.03 m arch lip around upper semicircle (13 overlapping tangent segments)
        lip_r = 0.432
        for i in range(13):
            a = math.pi * (i + 0.5) / 13.0
            ly = wy - lip_r * math.cos(a)
            lz = 0.36 + lip_r * math.sin(a)
            ang_x = 90.0 - math.degrees(a)
            arch_lines.append(
                f'pr_van_arch_lip_{tag}_{i+1} = box(0.036,0.125,0.034) | bevel("all",0.008,1) | rot({f(ang_x)},0,0) | move({f(side * 0.938)},{f(ly)},{f(lz)}) | mat("pr_van_blue") | smooth(38)'
            )
        # Dark inner wheel well liner (behind wheel, never covering the tyre/rim face!)
        arch_lines.append(
            f'pr_van_well_{tag} = cyl(0.415,0.22,segs=22,axis=x) | move({f(side * 0.62)},{f(wy)},0.36) | mat("pr_van_well") | smooth(32)'
        )
        # Tyre r=0.36, width=0.21, rounded shoulders, recessed 0.03 m inside body side (outer face +-0.91)
        # Steel rim + 8 dark lug/vent holes + central hub cap (all grouped to wheel pivot)
        hole_lines = []
        for h in range(8):
            ha = h * (math.tau / 8.0)
            hy = wy + 0.145 * math.cos(ha)
            hz = 0.36 + 0.145 * math.sin(ha)
            hole_lines.append(
                f'pr_van_rim_hole_{tag}_{h+1} = cyl(0.026,0.018,segs=10,axis=x) | move({f(side * 0.902)},{f(hy)},{f(hz)}) | mat("pr_van_gap") | group("pr_van_wheel_{tag}",pivot=({f(wx)},{f(wy)},0.36))'
            )
        wheel_lines.append(
            f"""pr_van_wheel_{tag} = cyl(0.36,0.21,segs=28,axis=x) | bevel("top_rim",0.038,3) | bevel("bottom_rim",0.038,3) | move({f(wx)},{f(wy)},0.36) | mat("pr_van_tire") | smooth(40) | pivot(({f(wx)},{f(wy)},0.36))
pr_van_rim_{tag} = cyl(0.215,0.218,segs=24,axis=x) | bevel("all",0.014,2) | move({f(wx)},{f(wy)},0.36) | mat("pr_van_steel") | smooth(38) | group("pr_van_wheel_{tag}",pivot=({f(wx)},{f(wy)},0.36))
pr_van_hub_{tag} = sphere(0.088,segs=16,rings=10) | scale(0.45,1.0,1.0) | move({f(side * 0.916)},{f(wy)},0.36) | mat("pr_van_chrome") | smooth(45) | group("pr_van_wheel_{tag}",pivot=({f(wx)},{f(wy)},0.36))
{chr(10).join(hole_lines)}"""
        )

    # Slatted front grille (dark housing + 4 chrome horizontal slats)
    grille_slats = "\n".join(
        f'pr_van_grille_slat_{i+1} = box(0.92,0.024,0.016) | bevel("all",0.004,1) | move(0,-2.318,{f(0.65 + i * 0.046)}) | mat("pr_van_chrome")'
        for i in range(4)
    )

    sculta = f"""# Episode 2 Prop: Original Family Van (1.90 W x 4.80 L x 1.95 H m)
# No brand. Wheels on z=0, front faces -Y. Front passenger window (+X) stays OPEN.

mat_def("pr_van_blue",color=(0.31,0.46,0.58),metallic=0.26,roughness=0.38,clearcoat=0.52,clearcoat_roughness=0.22,noise_scale=28,noise_seed=61,noise_octaves=2,noise_color=0.022,noise_roughness=0.05,weathering=0.22,weather_color=(0.44,0.39,0.32),weather_roughness=0.82,weather_scale=18,weather_seed=62,weather_ground=0.50,weather_height=0.36,weather_coverage=0.28)
mat_def("pr_van_white",color=(0.88,0.85,0.78),metallic=0.08,roughness=0.36,clearcoat=0.48,clearcoat_roughness=0.22,noise_scale=30,noise_seed=64,noise_octaves=2,noise_color=0.018,noise_roughness=0.04,weathering=0.10,weather_color=(0.56,0.52,0.44),weather_roughness=0.78,weather_scale=16,weather_seed=63,weather_upward=0.4,weather_coverage=0.16)
mat_def("pr_van_chrome",color=(0.88,0.90,0.93),metallic=0.96,roughness=0.14)
mat_def("pr_van_rubber",color=(0.06,0.065,0.07),metallic=0.0,roughness=0.82)
mat_def("pr_van_gap",color=(0.02,0.022,0.026),metallic=0.0,roughness=0.92)
mat_def("pr_van_well",color=(0.03,0.032,0.036),metallic=0.0,roughness=0.95)
mat_def("pr_van_tire",color=(0.07,0.072,0.078),metallic=0.0,roughness=0.86)
mat_def("pr_van_steel",color=(0.74,0.76,0.79),metallic=0.90,roughness=0.24)
mat_def("pr_van_glass",color=(0.02,0.03,0.04),metallic=0.12,roughness=0.08,clearcoat=1.0,clearcoat_roughness=0.03)
mat_def("pr_van_lens",color=(0.86,0.90,0.94),metallic=0.05,roughness=0.10,clearcoat=1.0,clearcoat_roughness=0.02)
mat_def("pr_van_headlight",color=(1.0,0.96,0.86),metallic=0.0,roughness=0.14,emissive=(1.0,0.93,0.76),emissive_strength=1.25)
mat_def("pr_van_amber",color=(0.90,0.48,0.06),metallic=0.08,roughness=0.24,clearcoat=0.7)
mat_def("pr_van_taillight",color=(0.76,0.10,0.08),metallic=0.08,roughness=0.22,clearcoat=0.75)
mat_def("pr_van_plate",color=(0.90,0.88,0.82),metallic=0.04,roughness=0.46)
mat_def("pr_van_interior",color=(0.11,0.11,0.12),metallic=0.0,roughness=0.88)

# Underbody chassis floor (z=0.34..0.44)
pr_van_chassis = box(1.72,4.48,0.10,z0=0.34) | bevel("all",0.03,2) | mat("pr_van_well")

# Lower blue body shell from curved side profile (bonnet 0.75 m, arches cut cleanly)
pr_van_lower = extrude2d({lower_poly},-0.94,0.94) | bevel("all",0.009,1) | rot(0,90,0) | mat("pr_van_blue") | smooth(40)

# Tucked lower sill (0.05 m inward rounding at bottom edge between arches)
pr_van_sill_l = box(0.06,2.04,0.14,z0=0.36) | bevel("all",0.026,2) | move(-0.88,-0.03,0) | mat("pr_van_blue") | smooth(40)
pr_van_sill_r = box(0.06,2.04,0.14,z0=0.36) | bevel("all",0.026,2) | move(0.88,-0.03,0) | mat("pr_van_blue") | smooth(40)

# Chrome belt line around lower/upper transition at z=1.05
pr_van_belt_l = box(0.022,3.76,0.024,z0=1.04) | bevel("all",0.006,1) | move(-0.945,0.38,0) | mat("pr_van_chrome")
pr_van_belt_r = box(0.022,3.76,0.024,z0=1.04) | bevel("all",0.006,1) | move(0.945,0.38,0) | mat("pr_van_chrome")
pr_van_belt_b = box(1.86,0.022,0.024,z0=1.04) | bevel("all",0.006,1) | move(0,2.295,0) | mat("pr_van_chrome")

# Upper cream greenhouse: curved crowned roof (0.10 m edge radius) + raked A-pillars (35 deg backward!) + B/C/D pillars + rear panel
pr_van_roof = extrude2d({roof_poly},-0.92,0.92) | rot(0,90,0) | mat("pr_van_white") | smooth(45)
pr_van_pillar_a_l = box(0.09,0.10,0.88) | bevel("all",0.03,2) | rot(-35,0,0) | move(-0.865,-1.28,1.44) | mat("pr_van_white") | smooth(38)
pr_van_pillar_a_r = box(0.09,0.10,0.88) | bevel("all",0.03,2) | rot(-35,0,0) | move(0.865,-1.28,1.44) | mat("pr_van_white") | smooth(38)
pr_van_pillar_b_l = box(0.09,0.12,0.74,z0=1.06) | bevel("all",0.03,2) | move(-0.875,-0.16,0) | mat("pr_van_white") | smooth(38)
pr_van_pillar_b_r = box(0.09,0.12,0.74,z0=1.06) | bevel("all",0.03,2) | move(0.875,-0.16,0) | mat("pr_van_white") | smooth(38)
pr_van_pillar_c_l = box(0.09,0.15,0.74,z0=1.06) | bevel("all",0.03,2) | move(-0.875,1.02,0) | mat("pr_van_white") | smooth(38)
pr_van_pillar_c_r = box(0.09,0.15,0.74,z0=1.06) | bevel("all",0.03,2) | move(0.875,1.02,0) | mat("pr_van_white") | smooth(38)
pr_van_pillar_d_l = box(0.11,0.22,0.76,z0=1.06) | bevel("all",0.035,2) | move(-0.865,2.14,0) | mat("pr_van_white") | smooth(38)
pr_van_pillar_d_r = box(0.11,0.22,0.76,z0=1.06) | bevel("all",0.035,2) | move(0.865,2.14,0) | mat("pr_van_white") | smooth(38)
pr_van_header_f = box(1.76,0.11,0.08,z0=1.74) | bevel("all",0.03,2) | move(0,-1.03,0) | mat("pr_van_white") | smooth(38)
pr_van_upper_rear_frame = box(1.78,0.10,0.74,z0=1.06) | bevel("all",0.035,2) | move(0,2.21,0) | mat("pr_van_white") | smooth(38)

# Solid rear interior bulkhead behind front seats (dark, prevents seeing straight through open window)
pr_van_cab_bulkhead = box(1.68,0.06,1.32,z0=0.46) | move(0,-0.08,0) | mat("pr_van_interior")
pr_van_dash = box(1.64,0.36,0.24,z0=0.86) | bevel("all",0.03,2) | move(0,-1.28,0) | mat("pr_van_interior")
pr_van_wheel_steer = torus(0.17,0.020,segs=20,rings=10) | rot(58,0,0) | move(-0.46,-1.02,1.10) | mat("pr_van_rubber")

# Dark glossy recessed glass panels (0.012 m recessed) inside black rubber frames
# Windscreen (raked 35 deg backward)
pr_van_win_ws_frame = box(1.66,0.045,0.82) | bevel("all",0.012,1) | rot(-35,0,0) | move(0,-1.29,1.44) | mat("pr_van_rubber")
pr_van_win_ws_glass = box(1.58,0.022,0.74) | rot(-35,0,0) | move(0,-1.302,1.44) | mat("pr_van_glass")

# Driver front side window (-X, closed dark glossy glass recessed 0.012 m)
pr_van_win_fl_frame = box(0.038,1.02,0.68,z0=1.08) | bevel("all",0.008,1) | move(-0.88,-0.74,0) | mat("pr_van_rubber")
pr_van_win_fl_glass = box(0.020,0.94,0.60,z0=1.12) | move(-0.868,-0.74,0) | mat("pr_van_glass")

# ONLY front passenger window (+X) stays OPEN -> black rubber perimeter frame pr_van_window_open_frame
pr_van_window_open_frame = box(0.042,1.02,0.034,z0=1.07) | bevel("all",0.008,1) | move(0.88,-0.72,0) | mat("pr_van_rubber")
pr_van_win_open_top = box(0.042,0.86,0.034,z0=1.74) | bevel("all",0.008,1) | move(0.88,-0.64,0) | mat("pr_van_rubber")
pr_van_win_open_r = box(0.042,0.034,0.68,z0=1.09) | bevel("all",0.008,1) | move(0.88,-0.22,0) | mat("pr_van_rubber")

# Rear side windows (both -X and +X, recessed dark glossy glass)
pr_van_win_ml_frame = box(0.038,1.06,0.68,z0=1.08) | bevel("all",0.008,1) | move(-0.88,0.43,0) | mat("pr_van_rubber")
pr_van_win_ml_glass = box(0.020,0.98,0.60,z0=1.12) | move(-0.868,0.43,0) | mat("pr_van_glass")
pr_van_win_mr_frame = box(0.038,1.06,0.68,z0=1.08) | bevel("all",0.008,1) | move(0.88,0.43,0) | mat("pr_van_rubber")
pr_van_win_mr_glass = box(0.020,0.98,0.60,z0=1.12) | move(0.868,0.43,0) | mat("pr_van_glass")
pr_van_win_rl_frame = box(0.038,0.96,0.68,z0=1.08) | bevel("all",0.008,1) | move(-0.88,1.58,0) | mat("pr_van_rubber")
pr_van_win_rl_glass = box(0.020,0.88,0.60,z0=1.12) | move(-0.868,1.58,0) | mat("pr_van_glass")
pr_van_win_rr_frame = box(0.038,0.96,0.68,z0=1.08) | bevel("all",0.008,1) | move(0.88,1.58,0) | mat("pr_van_rubber")
pr_van_win_rr_glass = box(0.020,0.88,0.60,z0=1.12) | move(0.868,1.58,0) | mat("pr_van_glass")

# Rear window (dark glossy recessed glass)
pr_van_win_rear_frame = box(1.52,0.038,0.62,z0=1.14) | bevel("all",0.01,1) | move(0,2.255,0) | mat("pr_van_rubber")
pr_van_win_rear_glass = box(1.44,0.020,0.54,z0=1.18) | move(0,2.268,0) | mat("pr_van_glass")

# Door panel gaps (8 mm wide, 10 mm deep dark seams) + handles + slider rail (+X side)
# Front driver door (-X)
pr_van_gap_fl_f = box(0.010,0.008,0.62,z0=0.42) | move(-0.941,-1.35,0) | mat("pr_van_gap")
pr_van_gap_fl_r = box(0.010,0.008,0.62,z0=0.42) | move(-0.941,-0.16,0) | mat("pr_van_gap")
pr_van_gap_fl_b = box(0.010,1.19,0.008,z0=0.42) | move(-0.941,-0.755,0) | mat("pr_van_gap")
pr_van_handle_fl = box(0.026,0.13,0.026,z0=0.92) | bevel("all",0.006,1) | move(-0.952,-0.30,0) | mat("pr_van_chrome")

# Front passenger door (+X)
pr_van_gap_fr_f = box(0.010,0.008,0.62,z0=0.42) | move(0.941,-1.35,0) | mat("pr_van_gap")
pr_van_gap_fr_r = box(0.010,0.008,0.62,z0=0.42) | move(0.941,-0.16,0) | mat("pr_van_gap")
pr_van_gap_fr_b = box(0.010,1.19,0.008,z0=0.42) | move(0.941,-0.755,0) | mat("pr_van_gap")
pr_van_handle_fr = box(0.026,0.13,0.026,z0=0.92) | bevel("all",0.006,1) | move(0.952,-0.30,0) | mat("pr_van_chrome")

# Sliding side door (+X) + slider rail
pr_van_gap_sl_f = box(0.010,0.008,0.62,z0=0.42) | move(0.941,-0.12,0) | mat("pr_van_gap")
pr_van_gap_sl_r = box(0.010,0.008,0.62,z0=0.42) | move(0.941,0.98,0) | mat("pr_van_gap")
pr_van_gap_sl_b = box(0.010,1.10,0.008,z0=0.42) | move(0.941,0.43,0) | mat("pr_van_gap")
pr_van_handle_sl = box(0.026,0.13,0.026,z0=0.92) | bevel("all",0.006,1) | move(0.952,0.02,0) | mat("pr_van_chrome")
pr_van_slider_rail = box(0.014,1.18,0.028,z0=0.90) | bevel("all",0.004,1) | move(0.944,1.58,0) | mat("pr_van_gap")
pr_van_slider_track = box(0.016,1.14,0.012,z0=0.908) | move(0.946,1.58,0) | mat("pr_van_chrome")

# Chrome bumpers with rounded ends (front & rear) + blank number plates
pr_van_bumper_f = box(1.90,0.16,0.15,z0=0.39) | bevel("all",0.045,3) | move(0,-2.32,0) | mat("pr_van_chrome") | smooth(40)
pr_van_bumper_r = box(1.90,0.16,0.15,z0=0.39) | bevel("all",0.045,3) | move(0,2.32,0) | mat("pr_van_chrome") | smooth(40)
pr_van_plate_f = box(0.38,0.018,0.16,z0=0.40) | bevel("all",0.005,1) | move(0,-2.40,0) | mat("pr_van_plate")
pr_van_plate_r = box(0.38,0.018,0.16,z0=0.66) | bevel("all",0.005,1) | move(0,2.31,0) | mat("pr_van_plate")

# Slatted grille
pr_van_grille_bg = box(0.98,0.045,0.22,z0=0.62) | bevel("all",0.014,1) | move(0,-2.298,0) | mat("pr_van_gap")
{grille_slats}

# Round headlights 0.18 m diameter (r=0.09): chrome ring, lens rim, separate emissive core pr_van_headlight_l/r
pr_van_hl_ring_l = pipe(0.104,0.088,0.040,segs=28) | rot(90,0,0) | move(-0.69,-2.305,0.74) | mat("pr_van_chrome") | smooth(42)
pr_van_hl_lens_l = cyl(0.089,0.014,segs=26,axis=y) | move(-0.69,-2.316,0.74) | mat("pr_van_lens") | smooth(40)
pr_van_headlight_l = cyl(0.072,0.016,segs=24,axis=y) | move(-0.69,-2.321,0.74) | mat("pr_van_headlight") | smooth(40)

pr_van_hl_ring_r = pipe(0.104,0.088,0.040,segs=28) | rot(90,0,0) | move(0.69,-2.305,0.74) | mat("pr_van_chrome") | smooth(42)
pr_van_hl_lens_r = cyl(0.089,0.014,segs=26,axis=y) | move(0.69,-2.316,0.74) | mat("pr_van_lens") | smooth(40)
pr_van_headlight_r = cyl(0.072,0.016,segs=24,axis=y) | move(0.69,-2.321,0.74) | mat("pr_van_headlight") | smooth(40)

# Indicators (amber) + tail lamps
pr_van_ind_fl = box(0.12,0.04,0.055,z0=0.58) | bevel("all",0.012,1) | move(-0.72,-2.305,0) | mat("pr_van_amber")
pr_van_ind_fr = box(0.12,0.04,0.055,z0=0.58) | bevel("all",0.012,1) | move(0.72,-2.305,0) | mat("pr_van_amber")
pr_van_taillight_l = box(0.12,0.045,0.34,z0=0.66) | bevel("all",0.016,2) | move(-0.82,2.295,0) | mat("pr_van_taillight")
pr_van_taillight_r = box(0.12,0.045,0.34,z0=0.66) | bevel("all",0.016,2) | move(0.82,2.295,0) | mat("pr_van_taillight")

# Wipers on windscreen
pr_van_wiper_l = box(0.46,0.016,0.014) | rot(-35,0,-12) | move(-0.34,-1.48,1.18) | mat("pr_van_rubber")
pr_van_wiper_r = box(0.46,0.016,0.014) | rot(-35,0,-12) | move(0.28,-1.48,1.18) | mat("pr_van_rubber")

# Side mirrors on arms
pr_van_mirror_arm_l = cyl(0.010,0.16,segs=10,axis=x) | rot(0,0,18) | move(-0.96,-1.28,1.20) | mat("pr_van_chrome")
pr_van_mirror_l = box(0.10,0.048,0.16,z0=1.14) | bevel("all",0.016,2) | move(-1.05,-1.26,0) | mat("pr_van_rubber") | smooth(35)
pr_van_mirror_arm_r = cyl(0.010,0.16,segs=10,axis=x) | rot(0,0,-18) | move(0.96,-1.28,1.20) | mat("pr_van_chrome")
pr_van_mirror_r = box(0.10,0.048,0.16,z0=1.14) | bevel("all",0.016,2) | move(1.05,-1.26,0) | mat("pr_van_rubber") | smooth(35)

# Raised arch lips & dark inner wheel wells
{chr(10).join(arch_lines)}

# Separate wheels pivoted on axles (r=0.36, width=0.21, 8-hole steel rim, hub cap)
{chr(10).join(wheel_lines)}
"""
    write_file("van.sculta", sculta)


# ---------------------------------------------------------------------------
# Prop 7: Broken Ceiling Beam (2.6 x 0.18 x 0.22 m), origin at centre
# ---------------------------------------------------------------------------

def build_beam() -> None:
    # Along X axis: -1.30..+1.30, Y width 0.18, Z height 0.22
    sculta = """# Episode 2 Prop: Broken Ceiling Beam (2.6 x 0.18 x 0.22 m), origin at centre

mat_def("pr_beam_wood",color=(0.48,0.34,0.22),metallic=0.0,roughness=0.86,base_color_tex="pr_wood_beam.png",noise_scale=28,noise_seed=71,noise_octaves=3,noise_color=0.07,noise_roughness=0.06,weathering=0.28,weather_color=(0.68,0.65,0.60),weather_roughness=0.92,weather_scale=14,weather_seed=72,weather_coverage=0.24)
mat_def("pr_beam_plaster",color=(0.82,0.79,0.74),metallic=0.0,roughness=0.94,noise_scale=40,noise_seed=73,noise_octaves=3,noise_color=0.06,noise_roughness=0.04)
mat_def("pr_beam_nail",color=(0.24,0.18,0.15),metallic=0.78,roughness=0.58)

# Main timber body
pr_beam_main = box(2.24,0.18,0.22) | bevel("all",0.008,1) | uv_project(mode="box",scale=0.6) | mat("pr_beam_wood")

# Splintered shards at both ends (+X and -X)
pr_beam_sp_l1 = box(0.24,0.06,0.07) | rot(6,8,-4) | move(-1.18,-0.04,0.05) | mat("pr_beam_wood")
pr_beam_sp_l2 = box(0.20,0.05,0.06) | rot(-5,-10,6) | move(-1.16,0.05,-0.04) | mat("pr_beam_wood")
pr_beam_sp_l3 = box(0.16,0.045,0.05) | rot(4,12,8) | move(-1.14,0.01,0.01) | mat("pr_beam_wood")

pr_beam_sp_r1 = box(0.26,0.06,0.075) | rot(-4,-9,5) | move(1.19,0.04,0.04) | mat("pr_beam_wood")
pr_beam_sp_r2 = box(0.22,0.055,0.06) | rot(6,11,-5) | move(1.17,-0.05,-0.05) | mat("pr_beam_wood")
pr_beam_sp_r3 = box(0.15,0.04,0.05) | rot(-8,-6,-9) | move(1.15,0.0,-0.01) | mat("pr_beam_wood")

# Plaster chunks stuck onto the beam
pr_beam_plaster_1 = box(0.36,0.16,0.028) | bevel("all",0.008,1) | move(-0.42,0.01,0.118) | mat("pr_beam_plaster")
pr_beam_plaster_2 = box(0.28,0.14,0.024) | bevel("all",0.007,1) | rot(0,0,7) | move(0.38,-0.02,0.115) | mat("pr_beam_plaster")
pr_beam_plaster_3 = box(0.24,0.026,0.12) | bevel("all",0.007,1) | move(0.12,-0.095,0.03) | mat("pr_beam_plaster")

# Bent rusty nails protruding from wood
pr_beam_nail_1 = tube([(-0.88,-0.04,0.105),(-0.88,-0.04,0.155),(-0.85,-0.02,0.185)],0.0038) | mat("pr_beam_nail")
pr_beam_nail_2 = tube([(0.72,0.05,0.105),(0.72,0.05,0.150),(0.76,0.03,0.172)],0.0038) | mat("pr_beam_nail")
pr_beam_nail_3 = tube([(0.82,-0.05,-0.105),(0.82,-0.05,-0.148),(0.78,-0.02,-0.168)],0.0038) | mat("pr_beam_nail")
pr_beam_nail_4 = tube([(-0.74,0.088,0.02),(-0.74,0.132,0.02),(-0.71,0.152,0.04)],0.0038) | mat("pr_beam_nail")
"""
    write_file("beam.sculta", sculta)


# ---------------------------------------------------------------------------
# Prop 8: Kate's Recurve Bow (1.45 m tall) + string + arrow
# ---------------------------------------------------------------------------

def build_bow() -> None:
    # Tall along Z: -0.725 to +0.725, sculpted grip at origin, bow aims toward -Y
    # Upper & lower recurve limbs curve back toward +Y then tip slightly forward
    upper_pts = [
        (0.0, 0.0, 0.21),
        (0.0, 0.045, 0.36),
        (0.0, 0.115, 0.52),
        (0.0, 0.130, 0.65),
        (0.0, 0.105, 0.725),
    ]
    lower_pts = [(x, y, -z) for (x, y, z) in upper_pts]
    u_str = "[" + ",".join(pt3(p) for p in upper_pts) + "]"
    l_str = "[" + ",".join(pt3(p) for p in lower_pts) + "]"

    sculta = f"""# Episode 2 Prop: Kate's Modern Recurve Bow (1.45 m tall), grip at origin, aims -Y
# Separate string part pr_bow_string plus one arrow.

mat_def("pr_bow_black",color=(0.09,0.095,0.11),metallic=0.45,roughness=0.40,clearcoat=0.15,clearcoat_roughness=0.32)
mat_def("pr_bow_purple",color=(0.32,0.11,0.44),metallic=0.62,roughness=0.28,clearcoat=0.55,clearcoat_roughness=0.16)
mat_def("pr_bow_metal",color=(0.68,0.70,0.74),metallic=0.94,roughness=0.22)
mat_def("pr_bow_grip",color=(0.14,0.12,0.15),metallic=0.0,roughness=0.78)
mat_def("pr_bow_string_mat",color=(0.76,0.76,0.78),metallic=0.0,roughness=0.60)
mat_def("pr_arrow_fletch",color=(0.48,0.14,0.62),metallic=0.0,roughness=0.68)

# Sculpted riser centered at origin (grip at z=0)
pr_bow_riser = box(0.028,0.056,0.44) | bevel("all",0.008,2) | mat("pr_bow_black") | smooth(40)
pr_bow_grip = box(0.032,0.062,0.13) | bevel("all",0.011,2) | move(0,0.004,-0.01) | mat("pr_bow_grip") | smooth(45)
pr_bow_riser_accent_u = box(0.031,0.030,0.12) | bevel("all",0.006,1) | move(0,-0.012,0.13) | mat("pr_bow_purple") | smooth(35)
pr_bow_riser_accent_l = box(0.031,0.030,0.12) | bevel("all",0.006,1) | move(0,-0.012,-0.13) | mat("pr_bow_purple") | smooth(35)

# Metal limb pockets & hardware bolts
pr_bow_joint_u = box(0.036,0.050,0.048) | bevel("all",0.005,1) | move(0,0.008,0.22) | mat("pr_bow_metal") | smooth(35)
pr_bow_joint_l = box(0.036,0.050,0.048) | bevel("all",0.005,1) | move(0,0.008,-0.22) | mat("pr_bow_metal") | smooth(35)
pr_bow_bolt_u = cyl(0.006,0.042,segs=16,axis=x) | move(0,0.008,0.22) | mat("pr_bow_metal")
pr_bow_bolt_l = cyl(0.006,0.042,segs=16,axis=x) | move(0,0.008,-0.22) | mat("pr_bow_metal")

# Elegant tapered recurve limbs (matt black + deep purple inlay)
pr_bow_limb_u = sweep([(-0.014,-0.007),(0.014,-0.007),(0.014,0.007),(-0.014,0.007)],bezier({u_str},segs=18),scale_end=0.52) | mat("pr_bow_purple") | smooth(42)
pr_bow_limb_l = sweep([(-0.014,-0.007),(0.014,-0.007),(0.014,0.007),(-0.014,0.007)],bezier({l_str},segs=18),scale_end=0.52) | mat("pr_bow_purple") | smooth(42)

# Separate bowstring (pr_bow_string)
pr_bow_string = cyl(0.0022,1.45,segs=10) | move(0,0.105,0) | mat("pr_bow_string_mat") | smooth(35) | pivot((0,0.105,0))

# One arrow resting beside/across bow (nocked position offset slightly in +X so both clearly read)
pr_bow_arrow_shaft = cyl(0.004,0.74,segs=14,axis=y) | move(0.08,-0.28,0.06) | mat("pr_bow_black") | smooth(40)
pr_bow_arrow_tip = cone(0.009,0.0,0.036,segs=12) | rot(-90,0,0) | move(0.08,-0.65,0.06) | mat("pr_bow_metal")
pr_bow_arrow_fletch1 = box(0.0015,0.070,0.018) | move(0.08,0.05,0.072) | mat("pr_arrow_fletch")
pr_bow_arrow_fletch2 = box(0.0015,0.070,0.018) | rot(0,120,0) | move(0.090,0.05,0.054) | mat("pr_arrow_fletch")
pr_bow_arrow_fletch3 = box(0.0015,0.070,0.018) | rot(0,-120,0) | move(0.070,0.05,0.054) | mat("pr_arrow_fletch")
"""
    write_file("bow.sculta", sculta)


# ---------------------------------------------------------------------------
# Prop 9: Jentorra's Forge (1.1 m high) + separate pr_forge_cloth
# ---------------------------------------------------------------------------

def build_forge() -> None:
    # Base feet on z=0, crystal-and-black-iron furnace up to z=1.10 m
    # Open glowing mouth ~0.4 m wide facing -Y
    # Side anvil at +X (0.58, -0.04, 0), small tongs resting beside/on anvil
    # Separate draped cloth pr_forge_cloth with real folds over furnace

    # Build a deterministic draped cloth sheet over the furnace (single solid part)
    nx, ny = 18, 18
    rows = []
    for iy in range(ny):
        v = iy / (ny - 1)  # 0..1 front(-Y) to back(+Y)
        row = []
        for ix in range(nx):
            u = ix / (nx - 1)  # 0..1 left(-X) to right(+X)
            x = -0.46 + 0.92 * u
            y = -0.46 + 0.92 * v
            r = math.sqrt((x / 0.34) ** 2 + (y / 0.34) ** 2)
            # Dome over furnace top (z~1.05) then drape steeply down around r>0.9 with pronounced folds
            ang = math.atan2(y, x)
            fold = 0.042 * math.sin(ang * 10.0 + r * 2.5) * min(1.0, max(0.0, r - 0.50) * 1.5)
            if r < 0.78:
                z = 1.07 - 0.06 * (r * r) + fold * 0.25
            else:
                t = min(1.0, (r - 0.78) / 0.95)
                z = 1.03 - 0.92 * (t ** 0.85) + fold * 0.65
                # Stronger outward flare from vertical drape folds
                x += 0.038 * math.cos(ang) * fold * 14.0
                y += 0.038 * math.sin(ang) * fold * 14.0
            z = max(0.10, z)
            row.append(f"({f(x)},{f(y)},{f(z)})")
        rows.append("[" + ",".join(row) + "]")
    cloth_grid = "[" + ",".join(rows) + "]"

    # Three claw feet at 90 (back +Y), 210, 330 degrees
    feet = []
    for i, deg in enumerate([90, 210, 330], 1):
        rad = math.radians(deg)
        fx, fy = 0.32 * math.cos(rad), 0.32 * math.sin(rad)
        feet.append(
            f'pr_forge_foot_{i} = box(0.11,0.20,0.16,z0=0) | bevel("all",0.025,2) | rot(0,0,{deg + 90}) | move({f(fx)},{f(fy)},0) | mat("pr_forge_iron") | smooth(35)'
        )

    sculta = f"""# Episode 2 Prop: Jentorra's Quantum Realm Forge (1.1 m high), base on z=0
# Open glowing mouth ~0.4 m facing -Y. Separate draped cloth pr_forge_cloth.

mat_def("pr_forge_iron",color=(0.18,0.19,0.22),metallic=0.82,roughness=0.44,noise_scale=28,noise_seed=91,noise_octaves=3,noise_color=0.06,noise_roughness=0.10,weathering=0.22,weather_color=(0.34,0.26,0.20),weather_roughness=0.78,weather_scale=18,weather_seed=92,weather_coverage=0.28)
mat_def("pr_forge_crystal",color=(0.24,0.68,0.88),metallic=0.08,roughness=0.16,clearcoat=0.85,clearcoat_roughness=0.08,emissive=(0.16,0.52,0.78),emissive_strength=0.48)
mat_def("pr_forge_ember",color=(1.0,0.42,0.10),metallic=0.0,roughness=0.32,emissive=(1.0,0.36,0.06),emissive_strength=2.4)
mat_def("pr_forge_cloth_mat",color=(0.32,0.29,0.25),metallic=0.0,roughness=0.95,sheen=(0.45,0.41,0.35),sheen_roughness=0.80,noise_scale=22,noise_seed=93,noise_octaves=3,noise_color=0.08,noise_roughness=0.06)

# Three heavy claw feet
{chr(10).join(feet)}

# Main furnace iron drum with open 0.4 m glowing mouth facing -Y
pr_forge_body = cyl(0.36,0.68,segs=24) | bevel("top_rim",0.03,2) | bevel("bottom_rim",0.03,2) | cut(box(0.40,0.42,0.34,z0=-0.10),at=(0,-0.22,0)) | cut(cyl(0.24,0.48,segs=20),at=(0,0,0.12)) | move(0,0,0.48) | mat("pr_forge_iron") | smooth(32)

# Domed iron collar & crystal crown reaching 1.10 m
pr_forge_collar = pipe(0.32,0.21,0.12,segs=20) | bevel("top_rim",0.015,1) | move(0,0,0.88) | mat("pr_forge_iron") | smooth(35)
pr_forge_crystal_1 = cone(0.085,0.018,0.24,segs=6) | rot(12,8,0) | move(-0.14,0.10,0.86) | mat("pr_forge_crystal")
pr_forge_crystal_2 = cone(0.092,0.016,0.26,segs=6) | rot(-10,12,25) | move(0.15,0.08,0.85) | mat("pr_forge_crystal")
pr_forge_crystal_3 = cone(0.075,0.015,0.22,segs=6) | rot(-14,-8,40) | move(0.0,0.16,0.88) | mat("pr_forge_crystal")
pr_forge_crystal_4 = cone(0.068,0.014,0.18,segs=6) | rot(16,-14,-20) | move(-0.18,-0.04,0.85) | mat("pr_forge_crystal")
pr_forge_crystal_5 = cone(0.070,0.014,0.19,segs=6) | rot(14,16,15) | move(0.18,-0.04,0.85) | mat("pr_forge_crystal")

# Mouth frame arch & glowing ember bed
pr_forge_mouth_sill = box(0.46,0.16,0.06,z0=0.38) | bevel("all",0.012,1) | move(0,-0.36,0) | mat("pr_forge_iron")
pr_forge_ember = sphere(0.20,segs=16,rings=10) | scale(1.05,0.9,0.45) | move(0,-0.04,0.44) | mat("pr_forge_ember") | smooth(40)

# Side anvil at +X
pr_forge_anvil_base = box(0.24,0.22,0.28,z0=0) | bevel("all",0.02,1) | move(0.58,-0.02,0) | mat("pr_forge_iron")
pr_forge_anvil_top = box(0.44,0.16,0.14,z0=0.28) | bevel("all",0.015,1) | move(0.60,-0.02,0) | mat("pr_forge_iron")
pr_forge_anvil_horn = cone(0.065,0.012,0.18,segs=14) | rot(0,-90,0) | move(0.38,-0.02,0.35) | mat("pr_forge_iron") | smooth(35)

# Small tongs resting on the anvil
pr_forge_tongs_1 = box(0.26,0.016,0.012,z0=0.422) | rot(0,0,18) | move(0.60,-0.04,0) | mat("pr_forge_iron")
pr_forge_tongs_2 = box(0.26,0.016,0.012,z0=0.422) | rot(0,0,4) | move(0.60,-0.02,0) | mat("pr_forge_iron")

# Separate heavy dusty cloth draped over the furnace (able to lift off as one part)
pr_forge_cloth = sheet({cloth_grid},t=0.018,closed=false) | mat("pr_forge_cloth_mat") | smooth(48) | pivot((0,0,0.95))
"""
    write_file("forge.sculta", sculta)


# ---------------------------------------------------------------------------
# Prop 10: Kang's Hall Table (3.2 x 1.1 x 0.85 m) + dust w/ swept streak
# ---------------------------------------------------------------------------

def build_hall_table() -> None:
    # Base on z=0, top surface at z=0.85 m
    # Thick uneven layer of dust as real thin geometry with a hand-swept clean streak
    nx, ny = 22, 10
    rows = []
    for iy in range(ny):
        v = iy / (ny - 1)
        y = -0.49 + 0.98 * v
        row = []
        for ix in range(nx):
            u = ix / (nx - 1)
            x = -1.52 + 3.04 * u
            # Hand-swept clean diagonal streak across centre-front of table
            streak_d = abs((x - 0.15) * 0.42 + (y + 0.12))
            if streak_d < 0.16 and -0.95 < x < 0.95:
                z = 0.8505  # wiped clean below/flush
            else:
                uneven = 0.0045 * (0.5 + 0.5 * math.sin(x * 3.7 + y * 5.2)) + 0.0025 * math.cos(x * 8.1 - y * 6.4)
                z = 0.856 + uneven
            row.append(f"({f(x)},{f(y)},{f(z)})")
        rows.append("[" + ",".join(row) + "]")
    dust_grid = "[" + ",".join(rows) + "]"

    sculta = f"""# Episode 2 Prop: Kang's Planning Table (3.2 x 1.1 x 0.85 m), base on z=0

mat_def("pr_table_basalt",color=(0.13,0.14,0.16),metallic=0.06,roughness=0.62,noise_scale=9,noise_seed=101,noise_octaves=4,noise_color=0.05,noise_roughness=0.10,weathering=0.20,weather_color=(0.30,0.31,0.33),weather_roughness=0.88,weather_scale=6,weather_seed=102,weather_upward=0.6,weather_coverage=0.26)
mat_def("pr_table_bronze",color=(0.46,0.36,0.20),metallic=0.84,roughness=0.44,noise_scale=24,noise_seed=103,noise_octaves=3,noise_color=0.06,noise_roughness=0.08,weathering=0.24,weather_color=(0.24,0.30,0.26),weather_roughness=0.80,weather_scale=16,weather_seed=104,weather_coverage=0.30)
mat_def("pr_table_dust",color=(0.42,0.44,0.46),metallic=0.0,roughness=0.96,noise_scale=40,noise_seed=105,noise_octaves=3,noise_color=0.06,noise_roughness=0.04)
mat_def("pr_table_plan",color=(0.68,0.64,0.54),metallic=0.0,roughness=0.88)

# Thick basalt slab top (z=0.77..0.85) with tarnished bronze edge trim
pr_table_top = box(3.20,1.10,0.08,z0=0.77) | bevel("all",0.014,2) | mat("pr_table_basalt") | smooth(30)
pr_table_trim_f = box(3.22,0.035,0.042,z0=0.785) | bevel("all",0.005,1) | move(0,-0.545,0) | mat("pr_table_bronze")
pr_table_trim_b = box(3.22,0.035,0.042,z0=0.785) | bevel("all",0.005,1) | move(0,0.545,0) | mat("pr_table_bronze")
pr_table_trim_l = box(0.035,1.12,0.042,z0=0.785) | bevel("all",0.005,1) | move(-1.595,0,0) | mat("pr_table_bronze")
pr_table_trim_r = box(0.035,1.12,0.042,z0=0.785) | bevel("all",0.005,1) | move(1.595,0,0) | mat("pr_table_bronze")

# Two monumental basalt pedestal legs + bronze collars + lower stretcher beam
pr_table_leg_l = box(0.34,0.84,0.77,z0=0) | bevel("all",0.025,2) | move(-1.08,0,0) | mat("pr_table_basalt")
pr_table_leg_r = box(0.34,0.84,0.77,z0=0) | bevel("all",0.025,2) | move(1.08,0,0) | mat("pr_table_basalt")
pr_table_leg_band_l = box(0.38,0.88,0.06,z0=0.12) | bevel("all",0.01,1) | move(-1.08,0,0) | mat("pr_table_bronze")
pr_table_leg_band_r = box(0.38,0.88,0.06,z0=0.12) | bevel("all",0.01,1) | move(1.08,0,0) | mat("pr_table_bronze")
pr_table_stretcher = box(2.04,0.18,0.12,z0=0.16) | bevel("all",0.015,1) | mat("pr_table_basalt")

# Real thin uneven dust layer with hand-swept clean streak
pr_table_dust = sheet({dust_grid},t=0.004,closed=false) | mat("pr_table_dust") | smooth(40)

# Rolled blank plans (no readable text)
pr_table_roll_1 = pipe(0.036,0.028,0.62,segs=18) | rot(0,90,14) | move(-0.78,0.18,0.892) | mat("pr_table_plan") | smooth(38)
pr_table_roll_2 = pipe(0.032,0.025,0.54,segs=18) | rot(0,90,-8) | move(-0.62,-0.16,0.888) | mat("pr_table_plan") | smooth(38)

# Small tarnished bronze instruments (astrolabe ring, compass disc, caliper bar)
pr_table_astro = torus(0.11,0.009,segs=24,rings=10) | rot(62,18,0) | move(0.92,0.14,0.97) | mat("pr_table_bronze") | smooth(40)
pr_table_astro_base = cyl(0.065,0.024,segs=18) | bevel("top_rim",0.005,1) | move(0.92,0.14,0.870) | mat("pr_table_bronze") | smooth(35)
pr_table_compass = cyl(0.055,0.018,segs=20) | bevel("top_rim",0.004,1) | move(0.46,-0.22,0.867) | mat("pr_table_bronze") | smooth(35)
pr_table_caliper = box(0.28,0.026,0.008,z0=0.858) | rot(0,0,28) | move(0.68,0.04,0) | mat("pr_table_bronze")
"""
    write_file("hall_table.sculta", sculta)


# ---------------------------------------------------------------------------
# Prop 11: Kitchen Clock (0.28 m dia) + Old Clock (aged/tarnished)
# ---------------------------------------------------------------------------

def build_clocks() -> None:
    def clock_sculta(aged: bool) -> str:
        prefix = "old" if aged else "kitchen"
        face_tex = "pr_old_clock_face.png" if aged else "pr_clock_face.png"
        rim_col = "(0.36,0.30,0.22)" if aged else "(0.86,0.84,0.78)"
        rim_met = "0.78" if aged else "0.10"
        rim_rgh = "0.52" if aged else "0.24"
        hand_col = "(0.24,0.19,0.14)" if aged else "(0.08,0.08,0.09)"
        sec_col = "(0.52,0.20,0.14)" if aged else "(0.76,0.14,0.12)"
        hr_rot = -32 if aged else 308
        min_rot = 48 if aged else 60
        sec_rot = 142 if aged else 180

        return f"""# Episode 2 Prop: {'Old Tarnished' if aged else 'Kitchen'} Wall Clock (0.28 m dia), centre at origin, faces -Y
# Separate hands pr_clock_hour, pr_clock_minute, pr_clock_second pivoted at (0, -0.026, 0).

mat_def("pr_{prefix}_rim",color={rim_col},metallic={rim_met},roughness={rim_rgh},clearcoat=0.35,clearcoat_roughness=0.22,weathering={'0.42' if aged else '0.08'},weather_color=(0.24,0.20,0.14),weather_roughness=0.82,weather_scale=28,weather_seed=111,weather_coverage={'0.45' if aged else '0.12'})
mat_def("pr_{prefix}_face",color=(0.90,0.88,0.84),metallic=0.0,roughness={'0.62' if aged else '0.32'},base_color_tex="{face_tex}")
mat_def("pr_{prefix}_hand",color={hand_col},metallic=0.45,roughness=0.38)
mat_def("pr_{prefix}_sec",color={sec_col},metallic=0.30,roughness=0.36)

# Outer bevelled enamel/metal case (0.28 m OD, depth 0.044 m)
pr_clock_case = pipe(0.140,0.122,0.044,segs=40) | bevel("top_rim",0.006,2) | bevel("bottom_rim",0.006,2) | rot(90,0,0) | move(0,0.002,0) | mat("pr_{prefix}_rim") | smooth(40)
pr_clock_back = cyl(0.136,0.012,segs=40,axis=y) | move(0,0.018,0) | mat("pr_{prefix}_rim") | smooth(35)

# Dial face facing -Y with planar UV mapping
pr_clock_face = cyl(0.124,0.004,segs=40,axis=y) | uv_project(mode="planar",axis=y,scale=4.0,offset=(0.5,0.5)) | move(0,-0.012,0) | mat("pr_{prefix}_face") | smooth(35)

# Separate hands pivoted at centre (0, -0.026, 0)
pr_clock_hour = box(0.012,0.004,0.072,z0=-0.012) | bevel("all",0.001,1) | rot(0,{hr_rot},0) | move(0,-0.020,0) | mat("pr_{prefix}_hand") | pivot((0,-0.020,0))
pr_clock_minute = box(0.008,0.004,0.104,z0=-0.016) | bevel("all",0.001,1) | rot(0,{min_rot},0) | move(0,-0.025,0) | mat("pr_{prefix}_hand") | pivot((0,-0.025,0))
pr_clock_second = box(0.0035,0.003,0.116,z0=-0.022) | rot(0,{sec_rot},0) | move(0,-0.030,0) | mat("pr_{prefix}_sec") | pivot((0,-0.030,0))
pr_clock_cap = cyl(0.009,0.014,segs=16,axis=y) | move(0,-0.028,0) | mat("pr_{prefix}_hand") | smooth(35)
"""

    write_file("kitchen_clock.sculta", clock_sculta(aged=False))
    write_file("old_clock.sculta", clock_sculta(aged=True))


# ---------------------------------------------------------------------------
# Prop 12: Cake Recipe Card (150 x 100 mm), origin at centre, faces -Y
# ---------------------------------------------------------------------------

def build_cake_card() -> None:
    # Slightly curled cream paper sheet spanning a square [-0.075..0.075] x [-0.075..0.075]
    # before scaling Z by 0.6667 -> final world size 0.150 m wide x 0.100 m tall.
    # Because rot(0, 0, 180) flips X and Y, curl is authored in +Y so after rotation
    # the corners gently lift forward toward -Y (toward viewer), keeping the magnet spot flat.
    nx, nz = 12, 10
    rows = []
    for iz in range(nz):
        v = iz / (nz - 1)
        z = -0.075 + 0.150 * v
        row = []
        for ix in range(nx):
            u = ix / (nx - 1)
            x = -0.075 + 0.150 * u
            # Flat near top-center (magnet anchor around x=0, z=+0.051 in pre-scale coords)
            dist_mag = math.sqrt((x / 0.075) ** 2 + ((z - 0.048) / 0.12) ** 2)
            bot_curl = max(0.0, (0.04 - z) / 0.115) ** 2.0
            side_curl = (abs(x) / 0.075) ** 2.2
            y = 0.0048 * bot_curl * (0.45 + 0.75 * side_curl) + 0.0014 * max(0.0, dist_mag - 0.35)
            row.append(f"({f(x)},{f(y)},{f(z)})")
        rows.append("[" + ",".join(row) + "]")
    card_grid = "[" + ",".join(rows) + "]"

    sculta = f"""# Episode 2 Prop: Cake Recipe Card (150 x 100 mm), origin at centre, faces -Y
# Macro hero prop (1024 x 682 px handwritten texture), slightly curled paper, red round magnet.

mat_def("pr_cake_card_paper_mat",color=(0.94,0.91,0.83),metallic=0.0,roughness=0.84,base_color_tex="pr_cake_card.png",noise_scale=90,noise_seed=121,noise_octaves=2,noise_color=0.015,noise_roughness=0.04)
mat_def("pr_cake_card_magnet_mat",color=(0.80,0.12,0.10),metallic=0.06,roughness=0.26,clearcoat=0.70,clearcoat_roughness=0.10)

pr_cake_card_paper = sheet({card_grid},t=0.0009,closed=false) | uv_project(mode="planar",axis=y,scale=6.6667,offset=(0.5,0.5)) | rot(0,0,180) | scale(1.0,1.0,0.6667) | mat("pr_cake_card_paper_mat") | smooth(45)
pr_cake_card_magnet = cyl(0.0085,0.0055,segs=28,axis=y) | bevel("all",0.0016,2) | move(0,-0.0030,0.042) | mat("pr_cake_card_magnet_mat") | smooth(45)
"""
    write_file("cake_card.sculta", sculta)


# ---------------------------------------------------------------------------
# Studio preview scenes (preview_1..5.sculta)
# ---------------------------------------------------------------------------

def build_previews() -> None:
    studio_lights = """
# Clear studio lighting (dark grey-blue backdrop, aces, bloom 0, grain 0)
sky(elevation=28,azimuth=35,turbidity=2.5,strength=0.18)
post(exposure=1.12,tonemap="aces",bloom=0.0,vignette=0.0,grain=0.0)
spot(name="key_fl",at=(-2.6,-3.2,2.8),target=(0,0,0.4),color=(1.0,0.97,0.93),intensity=46,angle=58)
spot(name="fill_front",at=(2.2,-3.6,1.6),target=(0,0,0.4),color=(0.78,0.88,1.0),intensity=24,angle=72)
spot(name="rim_back",at=(0.8,2.8,2.4),target=(0,0,0.4),color=(0.70,0.84,1.0),intensity=30,angle=62)
"""

    # Preview 1: phone (DAD screen), loaded jump disc, open vial case
    p1 = f"""# Preview 1: Phone (DAD screen), loaded jump disc, open vial case
include "phone.sculta"
include "phone_screen_ended.sculta"
# Arrange phone standing upright at left-front facing -Y
"""
    # Because include puts parts at origin, we use a clean wrapper via group/move OR
    # better: for preview_1, include phone + phone_screen_ended + open vial_case + loaded disc
    # Wait: let's check whether group(..., pivot=...) or moving included parts is easier.
    # Sculta allows `key(node=..., t=0, pos=(...))` to offset any named part!
    # Using `key` works cleanly on all included props without touching their files.

    p1 = """# Preview 1: Phone DAD screen, loaded jump disc, open vial case
include "phone.sculta"
include "phone_screen_ended.sculta"
include "vial_case.sculta"
include "jump_disc_loaded.sculta"

_floor = box(2.4,2.4,0.02,z0=-0.02) | mat("_fl",color=(0.12,0.14,0.17),roughness=0.72)
_bg = box(3.0,0.05,2.4) | move(0,0.85,0.6) | mat("_bg",color=(0.10,0.12,0.16),roughness=0.95)

# Open vial case lid at 85 deg back
key(node="pr_case_lid",t=0,rot=(-88,0,0))

# Position phone standing left-front facing camera (-Y)
"""
    # Move phone parts with key offset
    phone_parts = [
        "pr_phone_body", "pr_phone_btn_pwr", "pr_phone_btn_vol1", "pr_phone_btn_vol2",
        "pr_phone_front_bezel", "pr_phone_crack_1", "pr_phone_crack_2", "pr_phone_crack_3",
        "pr_phone_earpiece", "pr_phone_cam_bump", "pr_phone_lens_1", "pr_phone_lens_1g",
        "pr_phone_lens_2", "pr_phone_lens_2g", "pr_phone_flash", "pr_phone_port",
        "pr_phone_screen_ended",
    ]
    disc_parts = [
        "pr_disc_body", "pr_disc_ring_red", "pr_disc_hub", "pr_disc_groove1",
        "pr_disc_socket_1", "pr_disc_socket_2", "pr_disc_socket_3", "pr_disc_socket_4",
        "pr_disc_light_1", "pr_disc_light_2", "pr_disc_light_3", "pr_disc_light_4",
        "pr_disc_vial_1_liq", "pr_disc_vial_1_hl", "pr_disc_vial_1_gl", "pr_disc_vial_1_gr", "pr_disc_vial_1_cap1", "pr_disc_vial_1_cap2",
        "pr_disc_vial_2_liq", "pr_disc_vial_2_hl", "pr_disc_vial_2_gl", "pr_disc_vial_2_gr", "pr_disc_vial_2_cap1", "pr_disc_vial_2_cap2",
        "pr_disc_vial_3_liq", "pr_disc_vial_3_hl", "pr_disc_vial_3_gl", "pr_disc_vial_3_gr", "pr_disc_vial_3_cap1", "pr_disc_vial_3_cap2",
        "pr_disc_vial_4_liq", "pr_disc_vial_4_hl", "pr_disc_vial_4_gl", "pr_disc_vial_4_gr", "pr_disc_vial_4_cap1", "pr_disc_vial_4_cap2",
    ]
    p1_keys = "\n".join(f'key(node="{n}",t=0,pos=(-0.115,-0.175,0.075))' for n in phone_parts)
    p1_dkeys = "\n".join(f'key(node="{n}",t=0,pos=(0.068,-0.175,0.0),rot=(0,0,18))' for n in disc_parts)
    p1 += p1_keys + "\n" + p1_dkeys + """
sky(elevation=28,azimuth=35,turbidity=2.5,strength=0.10)
post(exposure=1.08,tonemap="aces",bloom=0.0,vignette=0.0,grain=0.0)
spot(name="key_fl",at=(-0.9,-1.2,0.85),target=(0,0,0.07),color=(1.0,0.97,0.94),intensity=6.2,angle=56)
spot(name="fill_fr",at=(0.9,-1.0,0.55),target=(0,0,0.07),color=(0.76,0.86,1.0),intensity=3.4,angle=66)
spot(name="rim_b",at=(0.2,0.9,0.75),target=(0,0,0.07),color=(0.72,0.86,1.0),intensity=3.6,angle=60)
camera(eye=(-0.01,-0.68,0.42),target=(-0.01,-0.04,0.07),fov=48)
"""
    write_file("preview_1.sculta", p1)

    # Preview 2: Camera at the back of the middle shelf looking OUT through the open door
    # Rings and egg tray both fully in frame!
    p2 = """# Preview 2: Camera at back of middle shelf looking out through open door
include "fridge.sculta"

# Open fridge door & its attached parts wide outward (+145 deg around left hinge)
key(node="pr_fridge_door",t=0,rot=(0,0,145))
key(node="pr_fridge_door_gasket",t=0,rot=(0,0,145))
key(node="pr_fridge_door_handle",t=0,rot=(0,0,145))
key(node="pr_fridge_door_rack1",t=0,rot=(0,0,145))
key(node="pr_fridge_door_rack2",t=0,rot=(0,0,145))
key(node="pr_fridge_door_rack3",t=0,rot=(0,0,145))
key(node="pr_fridge_card",t=0,rot=(0,0,145))
key(node="pr_fridge_card_magnet",t=0,rot=(0,0,145))

sky(elevation=24,azimuth=30,turbidity=2.5,strength=0.22)
post(exposure=1.10,tonemap="aces",bloom=0.0,vignette=0.0,grain=0.0)
light(name="fridge_cool",at=(0.0,-0.04,1.52),color=(0.86,0.94,1.0),intensity=2.2)
spot(name="fridge_out",at=(0.05,-0.95,1.25),target=(0.0,0.06,1.05),color=(0.94,0.97,1.0),intensity=2.8,angle=88)
camera(eye=(-0.01,0.278,1.30),target=(0.01,-0.10,1.04),fov=114)
"""
    write_file("preview_2.sculta", p2)

    # Preview 3: Van front three-quarter, whole van in frame, soft bright light
    p3 = """# Preview 3: Family Van 3/4 front view (whole van in frame, soft bright light)
include "van.sculta"

_floor = box(28,28,0.05,z0=-0.05) | mat("_fl",color=(0.18,0.20,0.23),roughness=0.78)
_bg = box(36,0.1,18) | move(0,11.0,8.0) | mat("_bg",color=(0.14,0.17,0.21),roughness=0.95)
sky(elevation=32,azimuth=34,turbidity=2.2,strength=0.28)
post(exposure=1.12,tonemap="aces",bloom=0.0,vignette=0.0,grain=0.0)
spot(name="key_fl",at=(6.2,-7.6,5.0),target=(0,0,0.95),color=(1.0,0.98,0.94),intensity=230,angle=68)
spot(name="fill_fr",at=(-5.6,-6.5,3.2),target=(0,0,0.95),color=(0.82,0.90,1.0),intensity=145,angle=76)
spot(name="rim_b",at=(2.5,7.2,5.0),target=(0,0,1.0),color=(0.78,0.88,1.0),intensity=135,angle=66)
camera(eye=(6.8,-7.2,2.25),target=(0.0,-0.02,0.94),fov=52)
"""
    write_file("preview_3.sculta", p3)

    # Preview 4: Bow, broken beam, kitchen clock, old clock & cake card
    p4 = """# Preview 4: Bow, broken beam, kitchen clock, old clock and cake recipe card
include "bow.sculta"
include "beam.sculta"
include "kitchen_clock.sculta"
include "cake_card.sculta"
"""
    beam_parts = [
        "pr_beam_main", "pr_beam_sp_l1", "pr_beam_sp_l2", "pr_beam_sp_l3",
        "pr_beam_sp_r1", "pr_beam_sp_r2", "pr_beam_sp_r3",
        "pr_beam_plaster_1", "pr_beam_plaster_2", "pr_beam_plaster_3",
        "pr_beam_nail_1", "pr_beam_nail_2", "pr_beam_nail_3", "pr_beam_nail_4",
    ]
    clock_parts = [
        "pr_clock_case", "pr_clock_back", "pr_clock_face",
        "pr_clock_hour", "pr_clock_minute", "pr_clock_second", "pr_clock_cap",
    ]
    bow_parts = [
        "pr_bow_riser", "pr_bow_grip", "pr_bow_riser_accent_u", "pr_bow_riser_accent_l",
        "pr_bow_joint_u", "pr_bow_joint_l", "pr_bow_bolt_u", "pr_bow_bolt_l",
        "pr_bow_limb_u", "pr_bow_limb_l", "pr_bow_string",
        "pr_bow_arrow_shaft", "pr_bow_arrow_tip", "pr_bow_arrow_fletch1",
        "pr_bow_arrow_fletch2", "pr_bow_arrow_fletch3",
    ]
    p4 += """_floor = box(6,6,0.04,z0=-0.04) | mat("_fl",color=(0.13,0.15,0.18),roughness=0.82)
_bg = box(8,0.05,5) | move(0,1.4,2.0) | mat("_bg",color=(0.10,0.12,0.16),roughness=0.95)
"""
    p4 += "\n".join(f'key(node="{n}",t=0,pos=(0.0,0.45,0.12))' for n in beam_parts) + "\n"
    p4 += "\n".join(f'key(node="{n}",t=0,pos=(-0.48,-0.08,1.06),rot=(0,0,58))' for n in bow_parts) + "\n"
    p4 += "\n".join(f'key(node="{n}",t=0,pos=(0.42,-0.06,1.22))' for n in clock_parts) + "\n"
    p4 += 'key(node="pr_cake_card_paper",t=0,pos=(0.02,-0.06,1.00))\n'
    p4 += 'key(node="pr_cake_card_magnet",t=0,pos=(0.02,-0.06,1.00))\n'
    # Second old clock slightly right/lower with exported names
    p4 += """
mat_def("p4_old_rim",color=(0.36,0.30,0.22),metallic=0.78,roughness=0.52)
mat_def("p4_old_face",color=(0.90,0.88,0.84),metallic=0.0,roughness=0.62,base_color_tex="pr_old_clock_face.png")
p4_old_case = pipe(0.140,0.122,0.044,segs=36) | rot(90,0,0) | move(0.42,-0.050,0.78) | mat("p4_old_rim") | smooth(40)
p4_old_face_m = cyl(0.124,0.004,segs=36,axis=y) | uv_project(mode="planar",axis=y,scale=4.0,offset=(0.5,0.5)) | move(0.42,-0.064,0.78) | mat("p4_old_face") | smooth(35)
p4_old_hr = box(0.012,0.004,0.072,z0=-0.012) | rot(0,-32,0) | move(0.42,-0.070,0.78) | mat("p4_old_rim")
p4_old_min = box(0.008,0.004,0.104,z0=-0.016) | rot(0,48,0) | move(0.42,-0.075,0.78) | mat("p4_old_rim")
sky(elevation=28,azimuth=32,turbidity=2.5,strength=0.18)
post(exposure=1.10,tonemap="aces",bloom=0.0,vignette=0.0,grain=0.0)
spot(name="key_fl",at=(-2.5,-3.6,2.8),target=(0,0,0.8),color=(1.0,0.97,0.93),intensity=72,angle=60)
spot(name="fill_fr",at=(2.8,-3.2,1.9),target=(0,0,0.8),color=(0.76,0.86,1.0),intensity=40,angle=70)
spot(name="rim_b",at=(0.5,2.6,2.4),target=(0,0,0.8),color=(0.70,0.84,1.0),intensity=48,angle=62)
camera(eye=(0.0,-3.95,1.08),target=(0.0,0.08,0.76),fov=44)
"""
    write_file("preview_4.sculta", p4)

    # Preview 5: Forge uncovered beside lifted cloth copy, table behind
    p5 = """# Preview 5: Forge uncovered beside cloth-covered copy, hall table behind
include "forge.sculta"
include "hall_table.sculta"

_floor = box(10,10,0.04,z0=-0.04) | mat("_fl",color=(0.13,0.15,0.18),roughness=0.84)
_bg = box(12,0.05,6) | move(0,3.8,2.6) | mat("_bg",color=(0.10,0.12,0.16),roughness=0.95)
"""
    table_parts = [
        "pr_table_top", "pr_table_trim_f", "pr_table_trim_b", "pr_table_trim_l", "pr_table_trim_r",
        "pr_table_leg_l", "pr_table_leg_r", "pr_table_leg_band_l", "pr_table_leg_band_r",
        "pr_table_stretcher", "pr_table_dust", "pr_table_roll_1", "pr_table_roll_2",
        "pr_table_astro", "pr_table_astro_base", "pr_table_compass", "pr_table_caliper",
    ]
    forge_base_parts = [
        "pr_forge_foot_1", "pr_forge_foot_2", "pr_forge_foot_3",
        "pr_forge_body", "pr_forge_collar",
        "pr_forge_crystal_1", "pr_forge_crystal_2", "pr_forge_crystal_3",
        "pr_forge_crystal_4", "pr_forge_crystal_5",
        "pr_forge_mouth_sill", "pr_forge_ember",
        "pr_forge_anvil_base", "pr_forge_anvil_top", "pr_forge_anvil_horn",
        "pr_forge_tongs_1", "pr_forge_tongs_2",
    ]
    p5 += "\n".join(f'key(node="{n}",t=0,pos=(0.0,1.65,0.0))' for n in table_parts) + "\n"
    p5 += "\n".join(f'key(node="{n}",t=0,pos=(-0.72,-0.15,0.0))' for n in forge_base_parts) + "\n"
    # Lift cloth to the right side so it sits over a second forge silhouette
    p5 += 'key(node="pr_forge_cloth",t=0,pos=(0.78,-0.15,0.0))\n'
    p5 += """
# Second forge silhouette beneath the draped cloth for comparison
p5_cov_body = cyl(0.25,0.68,segs=20) | move(0.78,-0.15,0.48) | mat("pr_forge_iron") | smooth(32)
p5_cov_f1 = box(0.11,0.20,0.16,z0=0) | move(0.78,-0.45,0) | mat("pr_forge_iron")
sky(elevation=26,azimuth=30,turbidity=2.5,strength=0.16)
post(exposure=1.10,tonemap="aces",bloom=0.0,vignette=0.0,grain=0.0)
spot(name="key_fl",at=(-3.2,-4.6,3.4),target=(0,0.4,0.6),color=(1.0,0.97,0.93),intensity=125,angle=64)
spot(name="fill_fr",at=(3.6,-4.2,2.4),target=(0,0.4,0.6),color=(0.76,0.86,1.0),intensity=68,angle=70)
spot(name="rim_b",at=(0.5,4.2,3.4),target=(0,0.5,0.7),color=(0.70,0.84,1.0),intensity=78,angle=62)
camera(eye=(0.0,-4.95,1.88),target=(0.0,0.35,0.58),fov=46)
"""
    write_file("preview_5.sculta", p5)


def main() -> None:
    generate_textures()
    build_phone()
    build_fridge()
    build_vial_and_case()
    build_jump_disc()
    build_van()
    build_beam()
    build_bow()
    build_forge()
    build_hall_table()
    build_clocks()
    build_cake_card()
    build_previews()
    print("Generated textures, prop .sculta files, and preview scenes in", OUT)


if __name__ == "__main__":
    main()
