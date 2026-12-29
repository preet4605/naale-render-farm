"""Burned-in captions for naale-baa-3 short74 (1080x1920, 24 fps, 1812 frames)."""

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
NUM_FRAMES = 1812

_LOCAL_FONTS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fonts")
FONT_DIR = _LOCAL_FONTS if os.path.isdir(_LOCAL_FONTS) else "/usr/share/fonts/truetype/noto"
FONT_DEFAULT = os.path.join(FONT_DIR, "NotoSansDisplay-Bold.ttf")
FONT_HER = os.path.join(FONT_DIR, "NotoSerif-Italic.ttf")
FONT_PHONE_PILL = os.path.join(FONT_DIR, "NotoSans-Bold.ttf")
FONT_DADA = os.path.join(FONT_DIR, "NotoSerifDisplay-Bold.ttf")

CENTER_X = 540
CENTER_Y_DEFAULT = 1280
CENTER_Y_DADA = 1260
CENTER_Y_N3 = 370
MAX_LINE_WIDTH = 760  # well inside x in [120, 960]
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
COLOR_CHORUS_NORMAL = (232, 168, 172)
COLOR_CHORUS_EMPH = (255, 112, 118)
COLOR_CHORUS_GLOW = (142, 27, 36)  # #8E1B24
COLOR_PHONE_NORMAL = (190, 214, 255)
COLOR_PHONE_EMPH = (255, 255, 255)
COLOR_PILL_BG = (190, 214, 255)
COLOR_PILL_FG = (20, 30, 46)
COLOR_DADA = (255, 196, 92)
COLOR_DADA_GLOW = (255, 120, 20)

WAVE_CY = 1490
WAVE_BARS = 41
WAVE_RED_FILL = (200, 32, 42)
WAVE_RED_GLOW = (142, 27, 36)  # #8E1B24
WAVE_GOLD_FILL = (255, 194, 71)  # #FFC247
WAVE_GOLD_GLOW = (255, 130, 24)

PHONE_PILL_LABELS = {
    "PHONE_AARAV": "AARAV  \u2022  ON CALL",
    "PHONE_UNK": "UNKNOWN  \u2022  ON CALL",
}
PILL_SIZE = 26
PILL_PAD_X = 20
PILL_PAD_Y = 8
PILL_RADIUS = 22
PILL_OFFSET_Y = 40

END_TITLE_TEXT = "NAALE BAA III"
END_TITLE_IN = (73.50, 73.95)
END_TITLE_OUT = (75.40, 75.50)
END_TITLE_COLOR = (234, 226, 208)  # warm chalk ivory
END_TITLE_SIZE = 82
END_TITLE_Y = 260  # upper dawn water clear above Dada's head in v3 crane-up ending

ANIM_FRAMES = 4.0
FADE_OUT_FRAMES = 3.0
DROP_PX = 14.0
EMPH_START_SCALE = 1.18
KNOCK_START_SCALE = 1.35

_RAW_DATA = """\
0.01-2.80: Dada@0.05 ki@0.35 dulhan@0.60 / *MAR*@1.25 chuki@1.60 thi.@2.00
2.80-4.90: Pachaas@2.95 saal@3.45 pehle.@3.95
4.90-6.95: Shaadi\u2026@5.10 *AAJ*@5.85 thi.@6.25
7.18-8.10: *THAK.@7.20 THAK.*@7.633   [KNOCK]
8.50-9.75: Kal@8.52 likha@8.82 tha@9.15 na?@9.40   [HER]
10.08-12.20: Likhi@10.10 baat@10.42 Dada@10.75 bhi@11.05 / nahi@11.28 *TAALTE.*@11.55
14.00-15.95: *DULHE*@14.02 ko@14.68 bulao.@14.95   [CHORUS]
16.34-19.45: Pehli@16.36 baar@16.70 '*KAL@17.05 AAO*'@17.45 / Dada@18.10 ne@18.42 likha@18.65 tha.@19.05
19.45-21.88: Apni@19.55 shaadi@19.95 ke@20.42 card@20.68 pe.@21.15
22.10-23.50: Dada@22.12 roz@22.52 mitaate@22.80 hain.@23.18
23.55-25.10: Log@23.60 phir@23.95 bulaate@24.25 hain.@24.70
25.15-26.30: *KAL@25.25 AAO.*@25.65
26.51-27.95: Ab@26.52 kya@26.78 *MITAAOGE?*@27.05   [HER]
28.54-29.85: *APNA@28.56 NAAM.*@29.05   [DADA]
33.02-35.05: Phir@33.04 aapko@33.35 *YAAD*@33.80 / kaun@34.25 rakhega?@34.55   [HER]
35.87-37.65: Dada,@35.88 ghar@36.32 kab@36.68 *AAOGE?*@37.02   [PHONE_AARAV]
37.75-40.75: Dada\u2026@37.78 *DARWAZA*@38.65 / kholo@39.55 na.@40.10   [CHORUS]
42.25-45.90: Baraat@42.28 *MERI*@42.95 hai.@43.55 / Mere@44.20 peechhe@44.58 *AAO.*@45.10   [DADA]
52.50-54.90: Udhar,@52.52 phone@53.02 pe@53.40 'Dada'@53.65 / ki@54.22 jagah\u2026@54.45   [N3]
54.90-56.88: bas@54.98 ek@55.32 number@55.65 bacha.@56.18   [N3]
57.01-58.68: Hello?@57.02 *KAUN*@57.58 / bol@57.98 raha@58.20 hai?@58.42   [PHONE_AARAV]
60.50-62.60: Renn@60.52 aur@60.88 Pip@61.12 haath@61.42 / milaane@61.72 wale@62.08 hain.@62.32   [PHONE_UNK]
63.00-65.12: Don't@63.04 let@63.52 them@63.92 dap.@64.45   [DADA]"""

_LINE_RE = re.compile(r"^([0-9.]+)-([0-9.]+):\s*(.*?)(?:\s+\[([A-Z0-9_]+)\])?$")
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
    glow_color: tuple[int, int, int] | None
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
                star_count = raw_text.count("*")
                if star_count >= 2:
                    is_emph = True
                    in_emph = False
                elif star_count == 1:
                    if not in_emph:
                        is_emph = True
                        in_emph = True
                    else:
                        is_emph = True
                        in_emph = False
                else:
                    is_emph = in_emph
                clean = raw_text.replace("*", "")
                words.append(Word(text=clean, t=t, emph=is_emph))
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


def _style_params(style: str, emph: bool) -> tuple[str, int, tuple[int, int, int], tuple[int, int, int] | None]:
    if style == "HER":
        return (
            FONT_HER,
            (SIZE_EMPH if emph else SIZE_NORMAL),
            (COLOR_HER_EMPH if emph else COLOR_HER_NORMAL),
            None,
        )
    if style == "CHORUS":
        return (
            FONT_HER,
            (SIZE_EMPH if emph else SIZE_NORMAL),
            (COLOR_CHORUS_EMPH if emph else COLOR_CHORUS_NORMAL),
            COLOR_CHORUS_GLOW,
        )
    if style in PHONE_PILL_LABELS:
        return (
            FONT_DEFAULT,
            (SIZE_EMPH if emph else SIZE_NORMAL),
            (COLOR_PHONE_EMPH if emph else COLOR_PHONE_NORMAL),
            None,
        )
    if style == "KNOCK":
        return FONT_DEFAULT, SIZE_KNOCK, COLOR_NORMAL, None
    if style == "DADA":
        return FONT_DADA, SIZE_DADA, COLOR_DADA, COLOR_DADA_GLOW
    if style == "N3":
        return FONT_DEFAULT, 64, COLOR_NORMAL, None
    return FONT_DEFAULT, (SIZE_EMPH if emph else SIZE_NORMAL), (COLOR_EMPH if emph else COLOR_NORMAL), None


def _measure_line(
    words: tuple[Word, ...],
    style: str,
    scale: float,
) -> tuple[float, int, list[tuple[str, int, tuple[int, int, int], tuple[int, int, int] | None, float, int, int]]]:
    gap = (44 if style in ("DADA", "KNOCK") else WORD_GAP_DEFAULT) * scale
    items = []
    total_w = 0.0
    max_size = 0
    for i, w in enumerate(words):
        font_path, base_size, color, glow_color = _style_params(style, w.emph)
        size = max(12, round(base_size * scale))
        font = _load_font(font_path, size)
        adv = float(font.getlength(w.text))
        bbox = font.getbbox(w.text, anchor="ls")
        top, bottom = bbox[1], bbox[3]
        items.append((font_path, size, color, glow_color, adv, top, bottom))
        total_w += adv
        if i > 0:
            total_w += gap
        if size > max_size:
            max_size = size
    return total_w, max_size, items


def _build_layout(caption: Caption) -> CaptionLayout:
    style = caption.style
    widest = 0.0
    for line in caption.lines:
        lw, _, _ = _measure_line(line, style, 1.0)
        if lw > widest:
            widest = lw
    scale = min(1.0, MAX_LINE_WIDTH / widest) if widest > 0 else 1.0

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

    baselines = [0.0]
    for i in range(1, len(line_infos)):
        prev_h = line_infos[i - 1][3]
        cur_h = line_infos[i][3]
        baselines.append(baselines[-1] + 0.5 * (prev_h + cur_h))

    vis_top = baselines[0] + line_infos[0][4]
    vis_bot = baselines[-1] + line_infos[-1][5]
    target_cy = CENTER_Y_DADA if style == "DADA" else (CENTER_Y_N3 if style == "N3" else CENTER_Y_DEFAULT)
    shift_y = target_cy - 0.5 * (vis_top + vis_bot)
    block_top = vis_top + shift_y

    placed: list[PlacedWord] = []
    for (line, lw, _max_sz, _lh, _lt, _lb, items), base_y in zip(line_infos, baselines):
        x = CENTER_X - 0.5 * lw
        by = base_y + shift_y
        for w, (font_path, size, color, glow_color, adv, top, bottom) in zip(line, items):
            cx = x + 0.5 * adv
            cy = by + 0.5 * (top + bottom)
            placed.append(
                PlacedWord(
                    word=w,
                    font_path=font_path,
                    font_size=size,
                    color=color,
                    glow_color=glow_color,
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
    glow_color: tuple[int, int, int] | None,
) -> tuple[np.ndarray, np.ndarray, int, int]:
    """Return (premultiplied_rgb float32, alpha float32 [0..1], anchor_x, anchor_y)."""
    font = _load_font(font_path, size)
    l, t, r, b = font.getbbox(text, anchor="ls")
    pad = 58 if glow_color is not None else 28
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

    out_a = shadow_a
    out_rgb = np.zeros((ch, cw, 3), dtype=np.float32)

    if glow_color is not None:
        glow_a = cv2.GaussianBlur(glyph, (0, 0), 18.0).astype(np.float32) * (0.55 / 255.0)
        inv = 1.0 - glow_a
        g_col = np.array(glow_color, dtype=np.float32)
        out_rgb = g_col * glow_a[..., None] + out_rgb * inv[..., None]
        out_a = glow_a + out_a * inv

    inv = 1.0 - outline_a
    out_rgb = out_rgb * inv[..., None]
    out_a = outline_a + out_a * inv

    inv = 1.0 - fill_a
    f_col = np.array(color, dtype=np.float32)
    out_rgb = f_col * fill_a[..., None] + out_rgb * inv[..., None]
    out_a = fill_a + out_a * inv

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


@functools.lru_cache(maxsize=8)
def _render_phone_pill(label: str) -> tuple[np.ndarray, np.ndarray]:
    font = _load_font(FONT_PHONE_PILL, PILL_SIZE)
    l, t, r, b = font.getbbox(label, anchor="ls")
    tw = r - l
    th = b - t
    pw = int(tw + 2 * PILL_PAD_X)
    ph = int(th + 2 * PILL_PAD_Y)
    pad = 12
    cw = pw + 2 * pad
    ch = ph + 2 * pad

    img = Image.new("RGBA", (cw, ch), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    d.rounded_rectangle(
        (pad, pad, pad + pw - 1, pad + ph - 1),
        radius=min(PILL_RADIUS, ph // 2),
        fill=(*COLOR_PILL_BG, 255),
    )
    tx = pad + (pw - tw) / 2.0 - l
    ty = pad + (ph - th) / 2.0 - t
    d.text((tx, ty), label, font=font, fill=(*COLOR_PILL_FG, 255), anchor="ls")

    arr = np.asarray(img, dtype=np.float32)
    alpha = arr[..., 3] / 255.0
    premul = arr[..., :3] * alpha[..., None]
    return np.ascontiguousarray(premul), np.ascontiguousarray(alpha)


@functools.lru_cache(maxsize=1)
def _render_end_title() -> tuple[np.ndarray, np.ndarray, int, int]:
    return _render_word(END_TITLE_TEXT, FONT_DADA, END_TITLE_SIZE, END_TITLE_COLOR, None)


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


with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "wave.json"), encoding="utf-8") as _fh:
    _WAVE = json.load(_fh)


def _b06_lane(f: int) -> bool:
    return 336 <= f < 364


def _draw_wave(rgb: np.ndarray, f: int) -> None:
    """Red (#8E1B24) ghost/stolen waves (B06, B15) and gold (#FFC247) Dada waves (B11, B17, B26)."""
    t = f / FPS
    for ln in _WAVE.get("lines", ()):
        a, b = ln["t0"] - 0.10, ln["t1"] + 0.15
        if not a <= t < b:
            continue
        v = ln["v"]
        op = max(0.0, min(1.0, (t - a) / 0.12, (b - t) / 0.15))
        pad = 90
        half = 100 + pad
        y0 = (535 if _b06_lane(f) else WAVE_CY) - half
        mask = np.zeros((2 * half, rgb.shape[1]), np.uint8)
        mid = WAVE_BARS // 2
        for j in range(WAVE_BARS):
            d = abs(j - mid)
            i = int((t - ln["t0"] - d * 0.012) * _WAVE["fps"])
            val = v[i] if 0 <= i < len(v) else 0.0
            r = math.sin(j * 12.9898 + f * 78.233) * 43758.5453
            h = 6 + 78 * val * (1 - 0.6 * (d / mid) ** 1.5) * (0.8 + 0.4 * (r - math.floor(r)))
            x = int(round(540 + (j - mid) * 14))
            cv2.line(mask, (x, int(half - h)), (x, int(half + h)), 255, 8, cv2.LINE_AA)

        is_gold = ln.get("color") == "gold"
        fill_col = np.array(WAVE_GOLD_FILL if is_gold else WAVE_RED_FILL, np.float32)
        glow_col = np.array(WAVE_GOLD_GLOW if is_gold else WAVE_RED_GLOW, np.float32)

        fill = mask.astype(np.float32)[..., None] / 255 * op
        dark = cv2.GaussianBlur(cv2.dilate(mask, _DILATE_3), (0, 0), 6).astype(np.float32)[..., None] / 255 * op * 0.75
        glow = cv2.GaussianBlur(mask, (0, 0), 16).astype(np.float32)[..., None] / 255 * op
        roi = rgb[y0 : y0 + 2 * half].astype(np.float32)
        roi = roi * (1 - dark) + glow_col * glow * 0.9
        roi = roi * (1 - fill) + fill_col * fill
        rgb[y0 : y0 + 2 * half] = np.clip(roi, 0, 255).astype(np.uint8)


def _draw_end_title(rgb: np.ndarray, t: float) -> None:
    if not (END_TITLE_IN[0] <= t < END_TITLE_OUT[1]):
        return
    if t < END_TITLE_IN[1]:
        op = _ease_out_cubic((t - END_TITLE_IN[0]) / (END_TITLE_IN[1] - END_TITLE_IN[0]))
    elif t > END_TITLE_OUT[0]:
        op = max(0.0, (END_TITLE_OUT[1] - t) / (END_TITLE_OUT[1] - END_TITLE_OUT[0]))
    else:
        op = 1.0
    if op <= 0.002:
        return
    premul, alpha, _ax, _ay = _render_end_title()
    sh, sw = alpha.shape
    dx = int(round(CENTER_X - sw * 0.5))
    dy = int(round(END_TITLE_Y - sh * 0.5))
    _blend_premul(rgb, premul, alpha, dx, dy, op)


def draw(rgb: np.ndarray, f: int) -> np.ndarray:
    """Composite frame f's caption, sound wave, or end title in place onto rgb (1920,1080,3 uint8 RGB)."""
    _draw_wave(rgb, f)
    t = f / FPS
    _draw_end_title(rgb, t)
    layout = _find_layout(t)
    if layout is None:
        return rgb

    c = layout.caption
    style = c.style

    fade_window = FADE_OUT_FRAMES / FPS
    rem = c.end - t
    block_fade = max(0.0, rem / fade_window) if rem < fade_window else 1.0
    if block_fade <= 0.002:
        return rgb

    if style == "HER":
        shiver_x = round(1.5 * math.sin(f * 2.1))
        shiver_y = round(1.5 * math.sin(f * 3.3 + 1.0))
    else:
        shiver_x = 0
        shiver_y = 0

    if _b06_lane(f) and style == "CHORUS":
        shiver_y += 360 - CENTER_Y_DEFAULT

    pill_label = PHONE_PILL_LABELS.get(style)
    if pill_label is not None:
        p_premul, p_alpha = _render_phone_pill(pill_label)
        u_pill = ((t - c.start) * FPS + 1.0) / ANIM_FRAMES
        pill_op = _ease_out_cubic(u_pill) * block_fade
        px = int(round(CENTER_X - p_alpha.shape[1] * 0.5))
        py = int(round((layout.block_top - PILL_OFFSET_Y) - p_alpha.shape[0] * 0.5))
        _blend_premul(rgb, p_premul, p_alpha, px, py, pill_op)

    for pw in layout.placed:
        w = pw.word
        if t < w.t:
            continue

        premul, alpha, ax, ay = _render_word(w.text, pw.font_path, pw.font_size, pw.color, pw.glow_color)

        u = ((t - w.t) * FPS + 1.0) / ANIM_FRAMES
        if u >= 1.0:
            dx = int(round(pw.baseline_x - ax)) + shiver_x
            dy = int(round(pw.baseline_y - ay)) + shiver_y
            _blend_premul(rgb, premul, alpha, dx, dy, block_fade)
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
    frames = [48, 176, 216, 270, 360, 440, 650, 696, 816, 864, 930, 1060, 1380, 1480, 1540, 1790]
    cols, rows = 4, 4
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

    for f in frames:
        base[:] = (30, 28, 30)
        draw(base, f)

    sample_frames = [int(i * NUM_FRAMES / 200) for i in range(200)]
    t0 = time.perf_counter()
    for f in sample_frames:
        base[:] = (30, 28, 30)
        draw(base, f)
    dt_ms = (time.perf_counter() - t0) * 1000.0 / len(sample_frames)
    print(f"Average draw() time over 200 mixed frames (after warm-up): {dt_ms:.2f} ms/call")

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
