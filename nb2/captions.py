"""Burned-in captions for naale-baa-2 (1080x1920, 24 fps, 1296 frames)."""

from __future__ import annotations

import functools
import json
import math
import os
import re
import time
from dataclasses import dataclass

import cv2
import numpy as np
from PIL import Image, ImageDraw, ImageFont

W, H = 1080, 1920
FPS = 24
NUM_FRAMES = 1296

_LOCAL_FONTS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fonts")
FONT_DIR = _LOCAL_FONTS if os.path.isdir(_LOCAL_FONTS) else "/usr/share/fonts/truetype/noto"
FONT_DEFAULT = os.path.join(FONT_DIR, "NotoSansDisplay-Bold.ttf")
FONT_HER = os.path.join(FONT_DIR, "NotoSerif-Italic.ttf")
FONT_PHONE_PILL = os.path.join(FONT_DIR, "NotoSans-Bold.ttf")
FONT_DADA = os.path.join(FONT_DIR, "NotoSerifDisplay-Bold.ttf")

CENTER_X = 540
CENTER_Y_DEFAULT = 1290
CENTER_Y_DADA = 1270
MAX_LINE_WIDTH = 800
WORD_GAP_DEFAULT = 24
LINE_HEIGHT_MULT = 1.18

SIZE_NORMAL = 74
SIZE_EMPH = 98
SIZE_KNOCK = 120
SIZE_DADA = 128

COLOR_NORMAL = (242, 236, 224)
COLOR_EMPH = (255, 196, 92)
COLOR_HER_NORMAL = (178, 198, 204)
COLOR_HER_EMPH = (214, 232, 236)
COLOR_PHONE_NORMAL = (190, 214, 255)
COLOR_PHONE_EMPH = (255, 255, 255)
COLOR_PILL_BG = (190, 214, 255)
COLOR_PILL_FG = (20, 30, 46)
COLOR_DADA = (255, 196, 92)
COLOR_DADA_GLOW = (255, 120, 20)

PILL_TEXT = "MAA  \u2022  ON CALL"
PILL_SIZE = 26
PILL_PAD_X = 20
PILL_PAD_Y = 8
PILL_RADIUS = 22
PILL_OFFSET_Y = 40

ANIM_FRAMES = 4.0
FADE_OUT_FRAMES = 3.0
DROP_PX = 14.0
EMPH_START_SCALE = 1.18
KNOCK_START_SCALE = 1.35

_RAW_DATA = """\
0.08-2.45: Aaj@0.08 raat,@0.30 / *BHOOT*@1.33 khud@1.62 / *DARA@1.85 THA.*@2.12
2.65-4.80: Likha@2.65 tha:@2.95 / *NAALE@3.85 BAA*@4.15
4.85-5.70: *KAL@4.85 AAO.*@5.08
5.80-7.05: Kisi@5.80 ne@6.00 *KAL*@6.15 / mita@6.45 diya.@6.70
7.20-7.72: *THAK.@7.20 THAK.*@7.50   [KNOCK]
7.74-9.30: Beta,@7.74 / darwaza@8.30 khol.@8.85   [HER]
9.32-10.09: *JALDI.*@9.32   [HER]
12.20-14.60: Usne@12.20 *KUNDI*@12.55 lagayi,@12.90 / aur@13.80 *CHHUP@13.98 GAYI.*@14.20
15.00-16.25: *KISSE*@15.00 chhup@15.35 / rahi@15.65 ho?@15.90
16.612-17.80: *THAK.@16.612 THAK.*@17.045   [KNOCK]
19.15-20.60: *BETA...*@19.15   [DADA]
20.72-22.21: *DARWAZA@20.72 KHOL.*@21.55   [DADA]
22.35-23.70: *DADA*@22.35 roz@22.75 / mitate@22.98 hain.@23.30
23.80-25.25: Log@23.80 phir@24.02 / *BULATE*@24.28 hain:@24.65
25.35-26.10: *KAL@25.35 AAO.*@25.55
26.25-27.50: Kisi@26.25 ne@26.45 / nahi@26.60 khola.@26.85
27.60-29.55: Dada@27.60 ne@27.85 likha:@28.02 / *KHOL.*@29.02
29.95-31.10: Usne@29.95 *KAANPTE*@30.25 / haath@30.75 se@31.00
31.12-32.30: bachchi@31.12 ko@31.50 / *CHALK*@31.68 di.@31.98
37.30-38.90: Likhawat@37.30 / *ANDAR*@37.80 thi.@38.20
38.98-40.10: Angootha@38.98 / *BAHAR.*@39.42
40.44-42.30: *THEEK@40.44 HAI...*@40.95   [DADA]
42.50-43.60: *KAL.*@42.50   [DADA]
44.60-45.50: Likhi@44.60 baat@44.90 / *DADA*@45.22 bhi@45.42
45.55-46.75: nahi@45.55 / *TAALTE.*@45.95
47.90-48.90: Woh@47.90 *KAUN*@48.05 / hai?@48.35
49.95-51.30: *KAL...*@49.95   [HER]
51.45-53.05: usse@51.45 meri@51.75 / *SHAADI*@52.10 hai.@52.65   [HER]"""

_LINE_RE = re.compile(r"^([0-9.]+)-([0-9.]+):\s*(.*?)(?:\s+\[([A-Z]+)\])?$")
_DILATE_3 = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (7, 7))


@dataclass(frozen=True)
class Word:
    text: str
    t: float
    emph: bool


@dataclass(frozen=True)
class Caption:
    start: float
    end: float
    lines: tuple[tuple[Word, ...], ...]
    style: str


@dataclass(frozen=True)
class PlacedWord:
    word: Word
    font_path: str
    font_size: int
    color: tuple[int, int, int]
    glow: bool
    baseline_x: float
    baseline_y: float
    advance: float
    center_x: float
    center_y: float


@dataclass(frozen=True)
class CaptionLayout:
    caption: Caption
    placed: tuple[PlacedWord, ...]
    block_top: float


def _parse_captions(raw: str) -> list[Caption]:
    captions: list[Caption] = []
    for line in raw.strip().splitlines():
        m = _LINE_RE.match(line.strip())
        if not m:
            raise ValueError(f"Unparseable caption line: {line!r}")
        start, end = float(m.group(1)), float(m.group(2))
        body = m.group(3)
        style = m.group(4) or "DEFAULT"

        lines: list[tuple[Word, ...]] = []
        for raw_line in body.split(" / "):
            words: list[Word] = []
            in_emph = False
            for tok in raw_line.strip().split():
                raw_text, raw_t = tok.rsplit("@", 1)
                t = float(raw_t)
                starts_emph = raw_text.startswith("*")
                # Detect closing '*' either at end or immediately before trailing punctuation (e.g. *PADHTI*,)
                has_close = "*" in raw_text[1:] if starts_emph else "*" in raw_text
                is_emph = in_emph or starts_emph
                clean = raw_text.replace("*", "")
                words.append(Word(text=clean, t=t, emph=is_emph))
                if starts_emph and not has_close:
                    in_emph = True
                elif has_close:
                    in_emph = False
            lines.append(tuple(words))
        captions.append(Caption(start=start, end=end, lines=tuple(lines), style=style))
    return captions


CAPTIONS: list[Caption] = _parse_captions(_RAW_DATA)


def _ease_out_cubic(u: float) -> float:
    u = max(0.0, min(1.0, u))
    inv = 1.0 - u
    return 1.0 - inv * inv * inv


@functools.lru_cache(maxsize=64)
def _load_font(path: str, size: int) -> ImageFont.FreeTypeFont:
    return ImageFont.truetype(path, size)


def _style_params(style: str, emph: bool) -> tuple[str, int, tuple[int, int, int], bool]:
    if style == "HER":
        return FONT_HER, (SIZE_EMPH if emph else SIZE_NORMAL), (COLOR_HER_EMPH if emph else COLOR_HER_NORMAL), False
    if style == "PHONE":
        return FONT_DEFAULT, (SIZE_EMPH if emph else SIZE_NORMAL), (COLOR_PHONE_EMPH if emph else COLOR_PHONE_NORMAL), False
    if style == "KNOCK":
        return FONT_DEFAULT, SIZE_KNOCK, COLOR_NORMAL, False
    if style == "DADA":
        return FONT_DADA, SIZE_DADA, COLOR_DADA, True
    return FONT_DEFAULT, (SIZE_EMPH if emph else SIZE_NORMAL), (COLOR_EMPH if emph else COLOR_NORMAL), False


def _measure_line(words: tuple[Word, ...], style: str, scale: float) -> tuple[float, int, list[tuple[str, int, tuple[int, int, int], bool, float, int, int]]]:
    gap = (44 if style in ("DADA", "KNOCK") else WORD_GAP_DEFAULT) * scale
    items = []
    total_w = 0.0
    max_size = 0
    for i, w in enumerate(words):
        font_path, base_size, color, glow = _style_params(style, w.emph)
        size = max(12, round(base_size * scale))
        font = _load_font(font_path, size)
        adv = float(font.getlength(w.text))
        bbox = font.getbbox(w.text, anchor="ls")
        top, bottom = bbox[1], bbox[3]
        items.append((font_path, size, color, glow, adv, top, bottom))
        total_w += adv
        if i > 0:
            total_w += gap
        if size > max_size:
            max_size = size
    return total_w, max_size, items


def _build_layout(caption: Caption) -> CaptionLayout:
    style = caption.style
    # Fit widest line to MAX_LINE_WIDTH
    widest = 0.0
    for line in caption.lines:
        lw, _, _ = _measure_line(line, style, 1.0)
        if lw > widest:
            widest = lw
    scale = min(1.0, MAX_LINE_WIDTH / widest) if widest > 0 else 1.0

    # Refine once in case rounding made a line slightly exceed MAX_LINE_WIDTH
    while scale > 0.2:
        max_lw = max(_measure_line(line, style, scale)[0] for line in caption.lines)
        if max_lw <= MAX_LINE_WIDTH:
            break
        scale *= 0.98

    gap = (44 if style in ("DADA", "KNOCK") else WORD_GAP_DEFAULT) * scale
    line_infos = []
    for line in caption.lines:
        lw, max_sz, items = _measure_line(line, style, scale)
        line_h = LINE_HEIGHT_MULT * max_sz
        line_top = min(it[5] for it in items)
        line_bot = max(it[6] for it in items)
        line_infos.append((line, lw, max_sz, line_h, line_top, line_bot, items))

    # Stack baselines: first line baseline at 0, subsequent lines step by line_h
    baselines = [0.0]
    for i in range(1, len(line_infos)):
        prev_h = line_infos[i - 1][3]
        cur_h = line_infos[i][3]
        baselines.append(baselines[-1] + 0.5 * (prev_h + cur_h))

    vis_top = baselines[0] + line_infos[0][4]
    vis_bot = baselines[-1] + line_infos[-1][5]
    target_cy = CENTER_Y_DADA if style == "DADA" else CENTER_Y_DEFAULT
    shift_y = target_cy - 0.5 * (vis_top + vis_bot)
    block_top = vis_top + shift_y

    placed: list[PlacedWord] = []
    for (line, lw, _max_sz, _lh, _lt, _lb, items), base_y in zip(line_infos, baselines):
        x = CENTER_X - 0.5 * lw
        by = base_y + shift_y
        for w, (font_path, size, color, glow, adv, top, bottom) in zip(line, items):
            cx = x + 0.5 * adv
            cy = by + 0.5 * (top + bottom)
            placed.append(
                PlacedWord(
                    word=w,
                    font_path=font_path,
                    font_size=size,
                    color=color,
                    glow=glow,
                    baseline_x=x,
                    baseline_y=by,
                    advance=adv,
                    center_x=cx,
                    center_y=cy,
                )
            )
            x += adv + gap

    return CaptionLayout(caption=caption, placed=tuple(placed), block_top=block_top)


LAYOUTS: tuple[CaptionLayout, ...] = tuple(_build_layout(c) for c in CAPTIONS)


@functools.lru_cache(maxsize=512)
def _render_word(
    text: str,
    font_path: str,
    size: int,
    color: tuple[int, int, int],
    glow: bool,
) -> tuple[np.ndarray, np.ndarray, int, int]:
    """Return (premultiplied_rgb uint8, alpha float32 [0..1], anchor_x, anchor_y).

    (anchor_x, anchor_y) is the pixel position of the glyph baseline origin inside the sprite.
    """
    font = _load_font(font_path, size)
    l, t, r, b = font.getbbox(text, anchor="ls")
    # Extra padding for outline (3px) + shadow (dilate 3, blur sigma 7) or glow (sigma 18)
    pad = 58 if glow else 28
    gw = max(1, r - l)
    gh = max(1, b - t)
    cw = gw + 2 * pad
    ch = gh + 2 * pad
    anchor_x = pad - l
    anchor_y = pad - t

    mask_img = Image.new("L", (cw, ch), 0)
    mdraw = ImageDraw.Draw(mask_img)
    mdraw.text((anchor_x, anchor_y), text, font=font, fill=255, anchor="ls")
    glyph = np.asarray(mask_img, dtype=np.uint8)

    dilated = cv2.dilate(glyph, _DILATE_3)
    shadow_a = cv2.GaussianBlur(dilated, (0, 0), 7.0).astype(np.float32) * (0.85 / 255.0)
    outline_a = dilated.astype(np.float32) * (0.90 / 255.0)
    fill_a = glyph.astype(np.float32) * (1.0 / 255.0)

    # Porter-Duff "over" compositing in premultiplied RGB
    out_a = shadow_a
    out_rgb = np.zeros((ch, cw, 3), dtype=np.float32)  # shadow is black

    if glow:
        glow_a = cv2.GaussianBlur(glyph, (0, 0), 18.0).astype(np.float32) * (0.55 / 255.0)
        inv = 1.0 - glow_a
        g_col = np.array(COLOR_DADA_GLOW, dtype=np.float32)
        out_rgb = g_col * glow_a[..., None] + out_rgb * inv[..., None]
        out_a = glow_a + out_a * inv

    # Crisp black outline over shadow/glow
    inv = 1.0 - outline_a
    out_rgb = out_rgb * inv[..., None]
    out_a = outline_a + out_a * inv

    # Fill over outline
    inv = 1.0 - fill_a
    f_col = np.array(color, dtype=np.float32)
    out_rgb = f_col * fill_a[..., None] + out_rgb * inv[..., None]
    out_a = fill_a + out_a * inv

    # Trim fully empty outer rows/cols so blending touches minimal pixels
    nz = np.where(out_a > 0.002)
    if nz[0].size > 0:
        y0, y1 = int(nz[0].min()), int(nz[0].max()) + 1
        x0, x1 = int(nz[1].min()), int(nz[1].max()) + 1
        out_rgb = out_rgb[y0:y1, x0:x1]
        out_a = out_a[y0:y1, x0:x1]
        anchor_x -= x0
        anchor_y -= y0

    premul = np.ascontiguousarray(np.clip(out_rgb, 0.0, 255.0).astype(np.float32))
    alpha = np.ascontiguousarray(np.clip(out_a, 0.0, 1.0).astype(np.float32))
    return premul, alpha, anchor_x, anchor_y


@functools.lru_cache(maxsize=4)
def _render_phone_pill() -> tuple[np.ndarray, np.ndarray]:
    font = _load_font(FONT_PHONE_PILL, PILL_SIZE)
    l, t, r, b = font.getbbox(PILL_TEXT, anchor="ls")
    tw = r - l
    th = b - t
    pw = int(tw + 2 * PILL_PAD_X)
    ph = int(th + 2 * PILL_PAD_Y)
    pad = 12
    cw = pw + 2 * pad
    ch = ph + 2 * pad

    # Pill background RGBA
    img = Image.new("RGBA", (cw, ch), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle(
        (pad, pad, pad + pw - 1, pad + ph - 1),
        radius=min(PILL_RADIUS, ph // 2),
        fill=(*COLOR_PILL_BG, 255),
    )
    tx = pad + (pw - tw) / 2.0 - l
    ty = pad + (ph - th) / 2.0 - t
    d.text((tx, ty), PILL_TEXT, font=font, fill=(*COLOR_PILL_FG, 255), anchor="ls")

    arr = np.asarray(img, dtype=np.float32)
    alpha = arr[..., 3] / 255.0
    premul = arr[..., :3] * alpha[..., None]
    return np.ascontiguousarray(premul), np.ascontiguousarray(alpha)


def _blend_premul(
    rgb: np.ndarray,
    premul: np.ndarray,
    alpha: np.ndarray,
    dst_x: int,
    dst_y: int,
    opacity: float,
) -> None:
    if opacity <= 0.002:
        return
    sh, sw = alpha.shape
    x0 = max(0, dst_x)
    y0 = max(0, dst_y)
    x1 = min(W, dst_x + sw)
    y1 = min(H, dst_y + sh)
    if x1 <= x0 or y1 <= y0:
        return

    sx0 = x0 - dst_x
    sy0 = y0 - dst_y
    sx1 = sx0 + (x1 - x0)
    sy1 = sy0 + (y1 - y0)

    p = premul[sy0:sy1, sx0:sx1]
    a = alpha[sy0:sy1, sx0:sx1]
    if opacity < 0.999:
        p = p * opacity
        a = a * opacity

    roi = rgb[y0:y1, x0:x1]
    out = p + roi.astype(np.float32) * (1.0 - a[..., None])
    np.clip(out, 0.0, 255.0, out=out)
    roi[:] = out.astype(np.uint8)


def _find_layout(t: float) -> CaptionLayout | None:
    for layout in LAYOUTS:
        c = layout.caption
        if c.start <= t < c.end:
            return layout
    return None


_WAVE_PATH = os.path.join(os.path.dirname(os.path.abspath(__file__)), "wave.json")
if os.path.isfile(_WAVE_PATH):
    with open(_WAVE_PATH, encoding="utf-8") as _fh:
        _WAVE = json.load(_fh)
else:
    _WAVE = {"fps": FPS, "lines": []}
WAVE_BARS = 41
WAVE_RED_FILL = np.array([232, 44, 36], np.float32)
WAVE_RED_GLOW = np.array([190, 16, 12], np.float32)
WAVE_GOLD_FILL = np.array([255, 194, 71], np.float32)   # #FFC247
WAVE_GOLD_GLOW = np.array([255, 148, 28], np.float32)


def _draw_wave(rgb: np.ndarray, f: int) -> None:
    """Voice sound wave (red or gold per line), driven by the real voice, only while speaking."""
    t = f / FPS
    for ln in _WAVE["lines"]:
        a, b = ln["t0"] - 0.10, ln["t1"] + 0.15
        if not a <= t < b:
            continue
        v = ln["v"]
        is_gold = str(ln.get("color", ln.get("wave", "red"))).lower() == "gold"
        fill_col = WAVE_GOLD_FILL if is_gold else WAVE_RED_FILL
        glow_col = WAVE_GOLD_GLOW if is_gold else WAVE_RED_GLOW
        cy, k = 1490, 1.0
        op = max(0.0, min(1.0, (t - a) / 0.12, (b - t) / 0.15))
        pad = 90
        half = int(100 * k) + pad
        y0 = cy - half
        mask = np.zeros((2 * half, rgb.shape[1]), np.uint8)
        mid = WAVE_BARS // 2
        for j in range(WAVE_BARS):
            d = abs(j - mid)
            i = int((t - ln["t0"] - d * 0.012) * _WAVE["fps"])
            val = v[i] if 0 <= i < len(v) else 0.0
            r = math.sin(j * 12.9898 + f * 78.233) * 43758.5453
            h = (6 + 78 * val * (1 - 0.6 * (d / mid) ** 1.5) * (0.8 + 0.4 * (r - math.floor(r)))) * k
            x = int(round(540 + (j - mid) * 14 * k))
            cv2.line(mask, (x, int(half - h)), (x, int(half + h)), 255, max(1, int(round(8 * k))), cv2.LINE_AA)
        fill = mask.astype(np.float32)[..., None] / 255 * op
        dark = cv2.GaussianBlur(cv2.dilate(mask, _DILATE_3), (0, 0), 6).astype(np.float32)[..., None] / 255 * op * 0.75
        glow = cv2.GaussianBlur(mask, (0, 0), 16 * k).astype(np.float32)[..., None] / 255 * op
        roi = rgb[y0 : y0 + 2 * half].astype(np.float32)
        roi = roi * (1 - dark) + glow_col * glow * 0.9
        roi = roi * (1 - fill) + fill_col * fill
        rgb[y0 : y0 + 2 * half] = np.clip(roi, 0, 255).astype(np.uint8)


END_TITLE_TEXT = "NAALE BAA 2"
END_TITLE_SIZE = 64
END_TITLE_COLOR = (255, 196, 92)
END_TITLE_Y = 420
END_TITLE_IN = (52.58, 52.75)
END_TITLE_OUT = (53.35, 53.50)


def _draw_end_title(rgb: np.ndarray, t: float) -> None:
    if not END_TITLE_IN[0] <= t < END_TITLE_OUT[1]:
        return
    if t < END_TITLE_IN[1]:
        op = (t - END_TITLE_IN[0]) / (END_TITLE_IN[1] - END_TITLE_IN[0])
    elif t >= END_TITLE_OUT[0]:
        op = (END_TITLE_OUT[1] - t) / (END_TITLE_OUT[1] - END_TITLE_OUT[0])
    else:
        op = 1.0
    op = max(0.0, min(1.0, op))
    premul, alpha, _ax, _ay = _render_word(
        END_TITLE_TEXT, FONT_DADA, END_TITLE_SIZE, END_TITLE_COLOR, True
    )
    dx = int(round(CENTER_X - alpha.shape[1] * 0.5))
    dy = int(round(END_TITLE_Y - alpha.shape[0] * 0.5))
    _blend_premul(rgb, premul, alpha, dx, dy, op)


def draw(rgb: np.ndarray, f: int) -> np.ndarray:
    """Composite frame f's caption in place onto rgb (1920,1080,3 uint8 RGB) and return rgb."""
    _draw_wave(rgb, f)
    t = f / FPS
    _draw_end_title(rgb, t)
    layout = _find_layout(t)
    if layout is None:
        return rgb

    c = layout.caption
    style = c.style

    # Block fade-out over the last 3 frames
    fade_window = FADE_OUT_FRAMES / FPS
    rem = c.end - t
    if rem < fade_window:
        block_fade = max(0.0, rem / fade_window)
    else:
        block_fade = 1.0
    if block_fade <= 0.002:
        return rgb

    # HER whole-block shiver
    if style == "HER":
        shiver_x = round(1.5 * math.sin(f * 2.1))
        shiver_y = round(1.5 * math.sin(f * 3.3 + 1.0))
    else:
        shiver_x = 0
        shiver_y = 0

    # PHONE pill above the block
    if style == "PHONE":
        p_premul, p_alpha = _render_phone_pill()
        u_pill = ((t - c.start) * FPS + 1.0) / ANIM_FRAMES
        pill_op = _ease_out_cubic(u_pill) * block_fade
        px = int(round(CENTER_X - p_alpha.shape[1] * 0.5))
        py = int(round((layout.block_top - PILL_OFFSET_Y) - p_alpha.shape[0] * 0.5))
        _blend_premul(rgb, p_premul, p_alpha, px, py, pill_op)

    for pw in layout.placed:
        w = pw.word
        if t < w.t:
            continue

        premul, alpha, ax, ay = _render_word(w.text, pw.font_path, pw.font_size, pw.color, pw.glow)

        u = ((t - w.t) * FPS + 1.0) / ANIM_FRAMES
        if u >= 1.0:
            opacity = block_fade
            dx = int(round(pw.baseline_x - ax)) + shiver_x
            dy = int(round(pw.baseline_y - ay)) + shiver_y
            _blend_premul(rgb, premul, alpha, dx, dy, opacity)
        else:
            e = _ease_out_cubic(u)
            if style == "KNOCK":
                scale = KNOCK_START_SCALE + (1.0 - KNOCK_START_SCALE) * e
                y_off = 0.0
                opacity = (0.35 + 0.65 * e) * block_fade
            else:
                start_scale = EMPH_START_SCALE if w.emph else 1.0
                scale = start_scale + (1.0 - start_scale) * e
                y_off = DROP_PX * (1.0 - e)
                opacity = e * block_fade

            if abs(scale - 1.0) > 0.005:
                sh, sw = alpha.shape
                nw = max(1, int(round(sw * scale)))
                nh = max(1, int(round(sh * scale)))
                interp = cv2.INTER_LINEAR if scale > 1.0 else cv2.INTER_AREA
                premul_s = cv2.resize(premul, (nw, nh), interpolation=interp)
                alpha_s = cv2.resize(alpha, (nw, nh), interpolation=interp)
                # Anchor around the sprite's visual center so word stays in place
                ox = (pw.baseline_x - ax) + sw * 0.5
                oy = (pw.baseline_y - ay) + sh * 0.5
                dx = int(round(ox - nw * 0.5)) + shiver_x
                dy = int(round(oy - nh * 0.5 + y_off)) + shiver_y
                _blend_premul(rgb, premul_s, alpha_s, dx, dy, opacity)
            else:
                dx = int(round(pw.baseline_x - ax)) + shiver_x
                dy = int(round(pw.baseline_y - ay + y_off)) + shiver_y
                _blend_premul(rgb, premul, alpha, dx, dy, opacity)

    return rgb


def _main() -> None:
    frames = [40, 160, 176, 280, 340, 455, 525, 700, 800, 1100, 1185, 1250, 1460, 1625]
    cols, rows = 7, 2
    cw, ch = 270, 480
    sheet = Image.new("RGB", (cols * cw, rows * ch), (30, 28, 30))

    base = np.empty((H, W, 3), dtype=np.uint8)
    for idx, f in enumerate(frames):
        base[:] = (30, 28, 30)
        draw(base, f)
        cell = Image.fromarray(base).resize((cw, ch), Image.Resampling.LANCZOS)
        cd = ImageDraw.Draw(cell)
        cd.text((8, 6), f"f={f} t={f/FPS:.2f}s", fill=(200, 200, 200))
        r, c = divmod(idx, cols)
        sheet.paste(cell, (c * cw, r * ch))

    out_path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "_captions_sheet.png")
    sheet.save(out_path)
    print(f"Saved {out_path}")

    # Warm-up pass over all frames in the test set
    for f in frames:
        base[:] = (30, 28, 30)
        draw(base, f)

    # Benchmark 200 mixed frames (spread across active & empty frames)
    sample_frames = [int(i * NUM_FRAMES / 200) for i in range(200)]
    t0 = time.perf_counter()
    for f in sample_frames:
        base[:] = (30, 28, 30)
        draw(base, f)
    dt_ms = (time.perf_counter() - t0) * 1000.0 / len(sample_frames)
    print(f"Average draw() time over 200 mixed frames (after warm-up): {dt_ms:.2f} ms/call")

    # Sanity check x bounds (100..980) across all caption frames
    buf = np.zeros((H, W, 3), dtype=np.uint8)
    max_left = 0
    max_right = 0
    worst_left_f = -1
    worst_right_f = -1
    for f in range(0, NUM_FRAMES, 3):
        buf.fill(0)
        draw(buf, f)
        lm = int(buf[:, :100].max())
        rm = int(buf[:, 980:].max())
        if lm > max_left:
            max_left = lm
            worst_left_f = f
        if rm > max_right:
            max_right = rm
            worst_right_f = f
    print(f"Max alpha/pixel outside x 100-980: left={max_left} (f={worst_left_f}), right={max_right} (f={worst_right_f})")


if __name__ == "__main__":
    _main()
