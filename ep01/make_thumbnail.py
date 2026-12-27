"""Render a 1080x1920 theatrical movie-poster cover from the existing ep01 Rust renderer.

Upper half: Doom's emerald Battleworld sphere (frame 2190, Shot 44).
Mid-lower hero: Scott's cracked Ant-Man visor (frame 1700, Shot 40).
All typography stays inside the 4:5 profile-grid safe zone (x=80..1000, y=325..1585).
"""
import math
import subprocess
from pathlib import Path

import cv2
import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parent.parent
EP = ROOT / "ep01"
BIN = EP / "film" / "target" / "release" / "ep01"
FONT_DIR = ROOT / "render-farm" / "ep01" / "fonts"
SANS = FONT_DIR / "NotoSansDisplay-Bold.ttf"
FALLBACK = Path("/usr/share/fonts/truetype/noto/NotoSansDisplay-Bold.ttf")

W, H = 1080, 1920
RW, RH = 720, 1280
CANVAS = np.array([3.0, 6.0, 8.0], dtype=np.float32) / 255.0  # #030608


def font_path():
    if SANS.exists():
        return SANS
    if FALLBACK.exists():
        return FALLBACK
    raise FileNotFoundError(f"missing font {SANS} / {FALLBACK}")


def render_upscaled(frame):
    """Render one caption-free RGB24 frame at 720x1280, upscale + unsharp to float32 RGB 0..1."""
    p = subprocess.run(
        [str(BIN), str(frame), str(frame + 1), str(RW), str(RH)],
        capture_output=True,
        check=True,
    )
    expected = RW * RH * 3
    if len(p.stdout) != expected:
        raise RuntimeError(f"frame {frame}: got {len(p.stdout)} bytes, expected {expected}")
    rgb = np.frombuffer(p.stdout, dtype=np.uint8).reshape(RH, RW, 3)
    up = cv2.resize(rgb, (W, H), interpolation=cv2.INTER_LANCZOS4)
    sharp = cv2.addWeighted(up, 1.35, cv2.GaussianBlur(up, (0, 0), 1.6), -0.35, 0)
    return sharp.astype(np.float32) / 255.0


def smoothstep(edge0, edge1, x):
    t = np.clip((x - edge0) / (edge1 - edge0), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def shift_vertical(im, dy):
    m = np.float32([[1, 0, 0], [0, 1, dy]])
    return cv2.warpAffine(
        im, m, (W, H), flags=cv2.INTER_LINEAR, borderMode=cv2.BORDER_CONSTANT
    )


def luma(rgb):
    return rgb[..., 0] * 0.2126 + rgb[..., 1] * 0.7152 + rgb[..., 2] * 0.0722


def grade_battleworld(raw):
    """Filmic roll-off + deeper teal-emerald grade, 0.86x scale, radial alpha fade."""
    # Soft highlight roll-off; rescale so full-scale input peaks at 0.88, never white.
    rolled = (raw / (1.0 + 0.55 * raw)) * 1.364
    rolled = np.clip(rolled, 0.0, 0.90)
    rolled[..., 0] *= 0.65
    rolled[..., 1] *= 1.05
    rolled[..., 2] *= 0.92
    rolled = np.clip(rolled, 0.0, 0.90)

    sw, sh = int(round(W * 0.86)), int(round(H * 0.86))
    small = cv2.resize(rolled, (sw, sh), interpolation=cv2.INTER_AREA)
    layer = np.empty((H, W, 3), dtype=np.float32)
    layer[:] = CANVAS
    x0, y0 = (W - sw) // 2, 145
    patch = layer[y0:y0 + sh, x0:x0 + sw]
    patch[:] = small

    yy, xx = np.mgrid[0:H, 0:W].astype(np.float32)
    d = np.sqrt(((xx - W / 2.0) / 560.0) ** 2 + ((yy - 560.0) / 430.0) ** 2)
    # Feather the scaled patch borders so no rectangular edge appears in dark space.
    edge = (
        smoothstep(0.0, 70.0, xx - x0)
        * smoothstep(0.0, 70.0, x0 + sw - xx)
        * smoothstep(0.0, 36.0, yy - y0)
    )
    alpha = ((1.0 - smoothstep(0.60, 1.05, d)) * edge)[..., None]
    return CANVAS + (layer - CANVAS) * alpha


def grade_antman(raw):
    """Chiaroscuro crushed helmet + crimson-hot cracked visor, bloom, anamorphic flare, emerald rim."""
    am = shift_vertical(raw, 190.0)
    # Crush flat purple/grey fill into deep cinema blacks.
    am = np.power(np.clip(am, 0.0, 1.0), 1.65)
    lum = luma(am)
    red_dom = np.clip((am[..., 0] - np.maximum(am[..., 1], am[..., 2])) * 2.5, 0.0, 1.0)
    shadow = 1.0 - smoothstep(0.18, 0.72, lum)
    # Desaturate purple/magenta shadow tint.
    purple = np.clip((am[..., 2] - am[..., 1]) * 3.0, 0.0, 1.0) * (1.0 - red_dom) * shadow
    grey = lum[..., None]
    am = am * (1.0 - 0.65 * purple[..., None]) + grey * (0.65 * purple[..., None])
    # Darken non-red shadows to 0.55x.
    am *= (1.0 - 0.45 * (1.0 - red_dom) * shadow)[..., None]

    # Glowing cracked red visor stays intensely crimson-hot.
    mask_red = np.clip((am[..., 0] - np.maximum(am[..., 1], am[..., 2]) * 1.15) * 3.5, 0.0, 1.0)
    am[..., 0] = np.clip(am[..., 0] + 0.22 * mask_red, 0.0, 1.0)
    am[..., 1] *= 1.0 - 0.35 * mask_red
    am[..., 2] *= 1.0 - 0.35 * mask_red

    # Soft red emissive bloom + horizontal anamorphic crimson lens flare streak.
    emissive = mask_red[..., None] * np.array([1.0, 0.06, 0.08], dtype=np.float32) * am
    bloom = (
        0.45 * cv2.GaussianBlur(emissive, (0, 0), 24.0)
        + 0.35 * cv2.GaussianBlur(emissive, (0, 0), 8.0)
    )
    streak = cv2.GaussianBlur(emissive, (0, 0), sigmaX=95.0, sigmaY=2.5)
    am = np.clip(am + bloom + 0.42 * streak, 0.0, 1.0)

    yy, xx = np.mgrid[0:H, 0:W].astype(np.float32)
    # Soft emerald top-rim wash (y=660..840) from Battleworld above; avoid silver stripe.
    wash_y = smoothstep(640.0, 710.0, yy) * (1.0 - smoothstep(780.0, 860.0, yy))
    wash_x = 1.0 - 0.35 * smoothstep(0.45, 1.0, np.abs(xx - W / 2.0) / (W / 2.0))
    avoid_bright = 1.0 - smoothstep(0.52, 0.78, luma(am))
    wash = (wash_y * wash_x * avoid_bright)[..., None]
    am += wash * np.array([0.02, 0.20, 0.11], dtype=np.float32)

    # Cap luminance in the seam zone so the center silver stripe never blows out.
    seam = smoothstep(600.0, 660.0, yy) * (1.0 - smoothstep(880.0, 960.0, yy))
    lum2 = luma(am)
    over = np.maximum(lum2 - 0.88, 0.0) / np.maximum(lum2, 1e-5)
    am = np.clip(am * (1.0 - (over * seam)[..., None]), 0.0, 0.90)
    return am


def add_embers(canvas):
    """45 deterministic floating emerald & warm-gold bokeh particles."""
    rng = np.random.default_rng(42)
    for i in range(45):
        x = float(rng.uniform(70.0, W - 70.0))
        y = float(rng.uniform(320.0, 1480.0))
        r = float(rng.uniform(1.5, 4.5))
        color = (
            np.array([0.25, 0.95, 0.55], dtype=np.float32)
            if i % 3 != 0
            else np.array([1.0, 0.75, 0.35], dtype=np.float32)
        )
        strength = float(rng.uniform(0.20, 0.52)) * (1.0 - 0.4 * abs(y - 900.0) / 600.0)
        x0, x1 = max(0, int(x - 4 * r) - 4), min(W, int(x + 4 * r) + 5)
        y0, y1 = max(0, int(y - 4 * r) - 4), min(H, int(y + 4 * r) + 5)
        if x1 <= x0 or y1 <= y0:
            continue
        gy, gx = np.mgrid[y0:y1, x0:x1].astype(np.float32)
        blob = np.exp(-((gx - x) ** 2 + (gy - y) ** 2) / (2.0 * r * r))
        canvas[y0:y1, x0:x1] += (blob * strength)[..., None] * color
    return np.clip(canvas, 0.0, 1.0)


def composite(battleworld, antman):
    # Smooth curved dome-shaped blend into the helmet (no horizontal seam).
    yy, xx = np.mgrid[0:H, 0:W].astype(np.float32)
    curve = 125.0 * ((xx - W / 2.0) / (W / 2.0)) ** 2
    w_am = smoothstep(680.0, 980.0, yy + curve)
    ell = np.sqrt(((xx - W / 2.0) / 760.0) ** 2 + ((yy - 1240.0) / 1050.0) ** 2)
    w_am *= 1.0 - 0.25 * smoothstep(0.85, 1.35, ell)
    canvas = CANVAS + (battleworld - CANVAS) * (1.0 - w_am[..., None]) + (antman - CANVAS) * w_am[..., None]

    canvas = add_embers(canvas)

    # Deep theatrical radial vignette + smooth dark bottom gradient for the title block.
    rad = np.clip(((xx - W / 2.0) / (W / 2.0)) ** 2 + ((yy - 920.0) / 1100.0) ** 2, 0.0, 1.0)
    vignette = 1.0 - 0.42 * rad
    bottom = 1.0 - 0.82 * smoothstep(1180.0, 1620.0, yy)
    top = 0.55 + 0.45 * smoothstep(120.0, 460.0, yy)
    canvas *= (vignette * bottom * top)[..., None]

    # Subtle deterministic 35mm film grain.
    grain = np.random.default_rng(42).normal(0.0, 0.018, size=(H, W, 1)).astype(np.float32)
    canvas = np.clip(canvas + grain, 0.0, 1.0)
    # Final hard luminance cap in the seam zone: no blown-out white hotspot.
    seam = (smoothstep(580.0, 640.0, yy) * (1.0 - smoothstep(920.0, 970.0, yy)))[..., None]
    l2 = luma(canvas)[..., None]
    cap = np.where(l2 > 0.86, 0.86 / np.maximum(l2, 1e-5), 1.0)
    canvas = canvas * (1.0 - seam) + canvas * np.minimum(cap, 1.0) * seam
    return Image.fromarray(
        np.clip(canvas * 255.0, 0, 255).astype(np.uint8), "RGB"
    ).convert("RGBA")


def tracked_layout(text, font, tracking):
    """Return glyph x positions and total width for wide-tracked centered text."""
    glyphs = []
    cursor = 0.0
    for ch in text:
        bb = font.getbbox(ch)
        glyphs.append((ch, cursor, bb))
        cursor += font.getlength(ch) + tracking
    return glyphs, cursor - tracking


def draw_tracked_text(
    canvas,
    text,
    size,
    cx,
    cy,
    tracking=0.0,
    colors=((255, 255, 255),),
    shadow_blur=14,
    shadow_offset=(0, 8),
    shadow_alpha=0.85,
    glow_color=None,
    glow_blur=22,
    glow_alpha=0.55,
    brushed=False,
):
    """Draw theatrical wide-tracked text with vertical brushed gradient, feathered shadow and glow."""
    font = ImageFont.truetype(str(font_path()), size)
    glyphs, total = tracked_layout(text, font, tracking)
    y0 = min(bb[1] for _, _, bb in glyphs)
    y1 = max(bb[3] for _, _, bb in glyphs)
    top = cy - (y0 + y1) / 2.0
    left = cx - total / 2.0

    mask = Image.new("L", (W, H), 0)
    md = ImageDraw.Draw(mask)
    for ch, dx, _ in glyphs:
        md.text((left + dx, top), ch, font=font, fill=255)

    def tinted_layer(rgb, blur, opacity, offset=(0, 0)):
        m = mask if offset == (0, 0) else Image.fromarray(
            np.roll(np.asarray(mask), (offset[1], offset[0]), axis=(0, 1))
        )
        if blur:
            m = m.filter(ImageFilter.GaussianBlur(blur))
        a = np.asarray(m, dtype=np.float32) * opacity
        arr = np.zeros((H, W, 4), dtype=np.uint8)
        arr[..., :3] = np.array(rgb, dtype=np.uint8)
        arr[..., 3] = np.clip(a, 0, 255).astype(np.uint8)
        return Image.fromarray(arr, "RGBA")

    if glow_color is not None:
        canvas.alpha_composite(tinted_layer(glow_color, glow_blur, glow_alpha))
        canvas.alpha_composite(tinted_layer(glow_color, max(4, glow_blur // 3), glow_alpha * 0.5))
    if shadow_blur:
        canvas.alpha_composite(tinted_layer((0, 0, 0), shadow_blur, shadow_alpha, shadow_offset))

    # Vertical gradient across the ink band, with optional brushed-metal micro texture.
    stops = np.array(colors, dtype=np.float32)
    ink_top = max(0, int(cy - (y1 - y0) / 2.0))
    ink_bot = min(H, int(cy + (y1 - y0) / 2.0) + 1)
    t = np.linspace(0.0, 1.0, ink_bot - ink_top, dtype=np.float32)
    pos = np.linspace(0.0, 1.0, len(stops), dtype=np.float32)
    grad = np.stack([np.interp(t, pos, stops[:, c]) for c in range(3)], axis=-1)
    if brushed:
        rng = np.random.default_rng(42)
        rows = rng.normal(0.0, 0.032, size=ink_bot - ink_top).astype(np.float32)
        rows = np.convolve(rows, np.array([0.2, 0.6, 0.2], dtype=np.float32), mode="same")
        grad += rows[:, None]
    grad = np.clip(grad, 0.0, 255.0)

    rgb_panel = np.zeros((H, W, 3), dtype=np.uint8)
    rgb_panel[ink_top:ink_bot] = grad[:, None, :].astype(np.uint8)
    alpha_panel = np.asarray(mask, dtype=np.uint8)
    glyph_layer = np.dstack([rgb_panel, alpha_panel])
    canvas.alpha_composite(Image.fromarray(glyph_layer, "RGBA"))


def add_typography(canvas):
    cx = W / 2.0
    # Top eyebrow: no pill, no box, no "FAN THEORY".
    draw_tracked_text(
        canvas, "EPISODE 01", 30, cx, 340, tracking=16,
        colors=((216, 228, 232), (216, 228, 232)),
        shadow_blur=10, shadow_offset=(0, 5), shadow_alpha=0.75,
    )
    draw_tracked_text(
        canvas, "BENEATH", 48, cx, 1285, tracking=22,
        colors=((255, 255, 255), (158, 180, 190)),
        shadow_blur=14, shadow_offset=(0, 7), shadow_alpha=0.90,
    )
    draw_tracked_text(
        canvas, "BATTLEWORLD", 112, cx, 1395, tracking=3,
        colors=((232, 255, 240), (70, 230, 120), (21, 153, 71)),
        shadow_blur=18, shadow_offset=(0, 6), shadow_alpha=0.90,
        glow_color=(40, 216, 104), glow_blur=22, glow_alpha=0.55,
        brushed=True,
    )
    # Hairline divider: 420 px, fading at both ends.
    yy, xx = np.mgrid[0:H, 0:W].astype(np.float32)
    dx = np.abs(xx - cx) / 210.0
    line = (1.0 - smoothstep(0.15, 1.0, dx)) * (1.0 - smoothstep(0.0, 1.6, np.abs(yy - 1482.0)))
    line = np.clip(line, 0.0, 1.0) * 0.65
    line_rgb = np.array([104, 216, 150], dtype=np.float32)
    overlay = np.zeros((H, W, 4), dtype=np.uint8)
    overlay[..., :3] = line_rgb.astype(np.uint8)
    overlay[..., 3] = (line * 255.0).astype(np.uint8)
    canvas.alpha_composite(Image.fromarray(overlay, "RGBA"))

    draw_tracked_text(
        canvas, "HE STILL REMEMBERS", 28, cx, 1525, tracking=12,
        colors=((242, 201, 107), (242, 201, 107)),
        shadow_blur=12, shadow_offset=(0, 6), shadow_alpha=0.85,
    )


def main():
    battleworld = grade_battleworld(render_upscaled(2190))
    antman = grade_antman(render_upscaled(1700))
    cover = composite(battleworld, antman)
    add_typography(cover)
    rgb = cover.convert("RGB")
    cover_path = EP / "ep01-cover.jpg"
    rgb.save(cover_path, "JPEG", quality=92, optimize=True)

    # 4:5 Instagram profile-grid crop (center 1080x1350: y=285..1635)
    grid = rgb.crop((0, 285, W, 1635))
    grid_path = EP / "ep01-cover-grid-check.jpg"
    grid.save(grid_path, "JPEG", quality=92, optimize=True)
    print(f"wrote {cover_path} {rgb.size} {cover_path.stat().st_size} bytes")
    print(f"wrote {grid_path} {grid.size} {grid_path.stat().st_size} bytes")


if __name__ == "__main__":
    main()
