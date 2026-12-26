"""Burned-in captions for Episode 1 (1080x1920, 24 fps, 2280 frames)."""

from __future__ import annotations

import functools
import os
import re
import sys
import time
from dataclasses import dataclass

import cv2
import numpy as np
from PIL import Image, ImageDraw, ImageFont

W, H = 1080, 1920
FPS = 24
NUM_FRAMES = 2976

_LOCAL_FONTS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fonts")
FONT_DIR = _LOCAL_FONTS if os.path.isdir(_LOCAL_FONTS) else "/usr/share/fonts/truetype/noto"
FONT_SPEECH = os.path.join(FONT_DIR, "NotoSansDisplay-Bold.ttf")
FONT_SCOTT = os.path.join(FONT_DIR, "NotoSerif-Italic.ttf")

CENTER_X = 450
CENTER_Y = 1090
SAFE_X0, SAFE_X1 = 120, 780
SAFE_Y0, SAFE_Y1 = 288, 1248
CHECK_X0, CHECK_X1 = 114, 786
CHECK_Y0, CHECK_Y1 = 282, 1254

MAX_LINE_WIDTH = 640
MIN_FONT_SIZE = 52
SHRINK_STEP = 4
LINE_HEIGHT_MULT = 1.15
WORD_GAP_BASE = 22

SIZE_NARR_NORMAL = 74
SIZE_NARR_KEY = 98
SIZE_SCOTT_NORMAL = 70
SIZE_SCOTT_KEY = 88

COLOR_NARR = (242, 236, 224)
COLOR_SCOTT = (255, 226, 190)
COLOR_OUTLINE = (8, 8, 12)
OUTLINE_PX = 6
SHADOW_DX = 0
SHADOW_DY = 5
SHADOW_BLUR = 9.0
SHADOW_OPACITY = 0.60

KEY_COLORS: dict[str, tuple[int, int, int]] = {
    "CHAAR": (255, 72, 56),
    "VIALS": (255, 72, 56),
    "FOUR": (255, 72, 56),
    "EGGS": (255, 72, 56),
    "DOOM": (70, 230, 120),
    "NEELA": (90, 170, 255),
    "NEECHE": (90, 170, 255),
    "SE": (90, 170, 255),
    "KYUN": (255, 214, 90),
    "ZERO": (255, 214, 90),
    "BATTLEWORLD": (70, 230, 120),
    "CASSIE": (255, 214, 90),
}

CHUNK_PRE_SEC = 0.04
CHUNK_TAIL_SEC = 0.18
SILENCE_START = 55.6
SILENCE_END = 58.1

# Entry animation over 3 frames: 0.90 -> 1.03 -> 1.00, opacity 0.5 -> 1 -> 1
ENTRY_SCALES = (0.90, 1.03, 1.00)
ENTRY_OPACITIES = (0.50, 1.00, 1.00)
FUTURE_WORD_OPACITY = 0.55

# Extra text: FAN THEORY
FAN_TEXT = "FAN THEORY"
FAN_SIZE = 34
FAN_TRACKING = 4
FAN_COLOR = (242, 236, 224)
FAN_OPACITY = 0.80
FAN_CX, FAN_CY = 450, 320
FAN_START_F, FAN_END_F = 0, 71
FAN_FADE_FRAMES = 8

# Extra text: Title
TITLE_START_F, TITLE_END_F = 2938, 2975
TITLE_WIPE_END_F = 2950
TITLE_WIPE_H = 60.0
TITLE_COLOR = (120, 185, 255)
TITLE_LINES = (("BENEATH", 850), ("BATTLEWORLD", 960))
TITLE_SIZE = 92
SUB_TEXT = "EPISODE 2: FOUR EGGS"
SUB_SIZE = 36
SUB_CY = 1070
SUB_START_F = 2952
SUB_FADE_FRAMES = 6

SPANS=[
('V01', 0.1, 0.77, 'Sabne dekha'),
('V01', 1.0, 2.26, 'Ant-Man cannon mein mar gaya,'),
('V01', 3.04, 4.49, 'par kisi ne notice nahi kiya'),
('V01', 4.63, 6.98, 'ki usne subah fridge se *CHAAR* cheezein *KYUN* uthayi thein.'),
('V02', 8.0, 9.17, 'Dhamake se ek minute pehle.'),
('V03', 9.9, 12.16, 'Victor von *DOOM* ne cannon mein jaal bichhaya tha.'),
('V03', 12.93, 13.68, 'Plug khinchte hi,'),
('V03', 13.95, 16.62, 'nabbe hazaar degree ka plasma seedha Scott par girta.'),
('V04', 17.1, 17.83, 'Bachne ka chance?'),
('V04', 18.33, 18.69, '*ZERO.*'),
('V05', 19.0, 21.35, 'Scott ne bhaagne ki jagah apni beti ko call kiya.'),
('S01', 23.3, 23.96, 'Peanut,'),
('S01', 24.16, 27.42, 'main yahan se nahi nikal sakta. Bas cake ki recipe yaad rakhna.'),
('S01', 27.56, 28.23, '*FOUR* *EGGS.*'),
('S01', 28.35, 29.76, '*FOUR* *EGGS* bilkul mat bhoolna!'),
('V06', 30.8, 31.48, 'Cassie chup ho gayi.'),
('V06', 32.32, 34.11, 'Kyunki uske dad ko cake banana aata hi nahi.'),
('V07', 35.4, 37.38, 'Fridge se uthayi woh *CHAAR* cheezein ande nahi thin.'),
('V07', 38.29, 39.05, 'Woh thin *CHAAR*'),
('V07', 39.18, 40.15, 'Pym Particle *VIALS.*'),
('V08', 41.2, 43.15, 'Ek vial insaan ko cheenti jitna bana deti hai.'),
('V08', 43.97, 44.57, '*CHAAR* ek saath?'),
('V08', 45.21, 46.13, 'Yeh kisi ne kabhi nahi kiya.'),
('V09', 47.4, 48.56, 'Scott ne plug ukhaad diya.'),
('V10', 50.0, 53.64, 'Aag visor se do inch door thi, jab usne chaaron *VIALS* ek saath phod diye.'),
('S02', 54.7, 55.41, 'Sorry, Hank!'),
('V11', 58.2, 59.12, 'Bahar cannon phat gayi.'),
('V11', 59.93, 60.6, 'Na laash mili,'),
('V11', 60.98, 61.37, 'na raakh.'),
('V12', 61.8, 62.89, 'Kyunki Scott mara nahi tha.'),
('V12', 63.64, 64.43, 'Woh gir raha tha.'),
('V12', 65.08, 65.84, 'Atoms ke neeche.'),
('V12', 66.4, 67.05, 'Quarks ke neeche.'),
('V12', 67.55, 68.64, 'Seedha Quantum Realm mein.'),
('S04', 69.40, 70.10, 'Main...'),
('S04', 71.10, 72.92, 'zinda hoon?'),
('V13', 73.30, 74.15, 'Zinda tha.'),
('V13', 74.40, 76.85, 'Par akela, toote suit ke saath,'),
('V13', 77.20, 78.34, 'waqt ke bhi neeche.'),
('S05', 78.70, 79.45, '*CASSIE?*'),
('S05', 79.95, 81.33, '*CASSIE,* sun rahi ho?'),
('V14', 82.20, 83.25, 'Jawab nahi aaya.'),
('V14', 83.55, 85.95, 'Upar do duniyaen takra kar khatam ho chuki thin.'),
('V15', 86.40, 88.35, '*DOOM* ne bache hue tukde jode,'),
('V15', 88.65, 90.20, 'aur khud ki duniya banayi.'),
('V15', 90.55, 91.44, '*BATTLEWORLD.*'),
('V16', 92.00, 93.35, 'Phir aasman band kiya,'),
('V16', 93.65, 95.60, 'aur sabki yaaddasht mita di.'),
('V16', 96.20, 98.41, 'Par woh Janet ka ek niyam bhool gaya.'),
('V17', 99.00, 101.05, 'Quantum Realm waqt ke bahar hai.'),
('V17', 101.40, 103.30, '*DOOM* ka jaadu wahan pahunchta hi nahi.'),
('V17', 103.85, 105.13, 'Scott ko sab yaad hai.'),
('S06', 105.90, 107.60, 'Sab bhool gaye...'),
('S06', 108.15, 110.11, 'toh kya *CASSIE* bhi?'),
('V18', 111.90, 112.82, 'Tabhi zameen hili.'),
('V18', 113.00, 114.82, 'Ek *NEELA* dhamaka upar gaya,'),
('V18', 115.20, 116.92, 'aur *BATTLEWORLD* ki chhat se takraya.'),
('V18', 117.17, 117.68, '*NEECHE* *SE.*'),
('S07', 117.90, 118.48, 'Ruko...'),
('S07', 118.73, 120.20, 'yeh *DOOM* nahi hai.'),
('S07', 120.40, 121.50, '*NEECHE* koi aur hai.')]

_OUTLINE_KERNEL = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (2 * OUTLINE_PX + 1, 2 * OUTLINE_PX + 1))
_THIN_OUTLINE_KERNEL = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (5, 5))
_PUNCT_RE = re.compile(r"[^A-Za-z0-9]")


@dataclass(frozen=True)
class Word:
    text: str
    start: float
    end: float
    is_key: bool
    key_name: str


@dataclass(frozen=True)
class Chunk:
    index: int
    line_id: str
    is_scott: bool
    words: tuple[Word, ...]
    start: float
    end: float

    @property
    def text(self) -> str:
        return " ".join(w.text for w in self.words)


@functools.lru_cache(maxsize=64)
def _load_font(path: str, size: int) -> ImageFont.FreeTypeFont:
    return ImageFont.truetype(path, size)


def _letter_count(text: str) -> int:
    return sum(1 for ch in text if ch.isalnum())


def _chunk_char_len(words: list[Word]) -> int:
    return len(" ".join(w.text for w in words))


def _ends_break_punct(text: str) -> bool:
    return bool(text) and text[-1] in ".?!,"


def _split_words_into_chunks(words: list[Word]) -> list[list[Word]]:
    """Split a span's words into chunks following the spec rules."""
    # First split into sub-phrases ending at . ? ! ,
    phrases: list[list[Word]] = []
    cur: list[Word] = []
    for w in words:
        cur.append(w)
        if _ends_break_punct(w.text):
            phrases.append(cur)
            cur = []
    if cur:
        phrases.append(cur)

    all_chunks: list[list[Word]] = []
    for phrase in phrases:
        p_chunks: list[list[Word]] = []
        buf: list[Word] = []
        for w in phrase:
            candidate = buf + [w]
            if buf and (len(candidate) > 4 or _chunk_char_len(candidate) > 20):
                p_chunks.append(buf)
                buf = [w]
            else:
                buf = candidate
        if buf:
            p_chunks.append(buf)

        # Never leave a one-word final chunk if it can join the chunk before it within limits.
        if len(p_chunks) >= 2 and len(p_chunks[-1]) == 1:
            merged = p_chunks[-2] + p_chunks[-1]
            if len(merged) <= 4 and _chunk_char_len(merged) <= 20:
                p_chunks[-2] = merged
                p_chunks.pop()

        all_chunks.extend(p_chunks)
    return all_chunks


def _build_chunks() -> tuple[Chunk, ...]:
    raw_chunks: list[tuple[str, bool, list[Word]]] = []
    for line_id, t0, t1, text in SPANS:
        is_scott = line_id.startswith("S")
        tokens = text.split()
        parsed_words: list[tuple[str, bool, str]] = []
        weights: list[int] = []
        for tok in tokens:
            is_key = "*" in tok
            clean = tok.replace("*", "")
            key_name = _PUNCT_RE.sub("", clean).upper()
            parsed_words.append((clean, is_key, key_name))
            weights.append(_letter_count(clean) + 2)

        total_w = sum(weights)
        dur = max(0.0, t1 - t0)
        timed_words: list[Word] = []
        acc = 0.0
        for (clean, is_key, key_name), wt in zip(parsed_words, weights):
            ws = t0 + dur * (acc / total_w)
            acc += wt
            we = t0 + dur * (acc / total_w)
            timed_words.append(Word(text=clean, start=ws, end=we, is_key=is_key, key_name=key_name))

        for ch_words in _split_words_into_chunks(timed_words):
            raw_chunks.append((line_id, is_scott, ch_words))

    chunks: list[Chunk] = []
    n = len(raw_chunks)
    for i, (line_id, is_scott, ch_words) in enumerate(raw_chunks):
        start = max(0.0, ch_words[0].start - CHUNK_PRE_SEC)
        tail_end = ch_words[-1].end + CHUNK_TAIL_SEC
        if i + 1 < n:
            next_start = max(0.0, raw_chunks[i + 1][2][0].start - CHUNK_PRE_SEC)
            end = min(next_start, tail_end)
        else:
            end = tail_end
        if end < start:
            end = start
        chunks.append(
            Chunk(
                index=i,
                line_id=line_id,
                is_scott=is_scott,
                words=tuple(ch_words),
                start=start,
                end=end,
            )
        )
    return tuple(chunks)


CHUNKS: tuple[Chunk, ...] = _build_chunks()


def _word_style(chunk: Chunk, word: Word, shrink_px: int) -> tuple[str, int, tuple[int, int, int]]:
    font_path = FONT_SCOTT if chunk.is_scott else FONT_SPEECH
    if word.is_key:
        base_size = SIZE_SCOTT_KEY if chunk.is_scott else SIZE_NARR_KEY
        color = KEY_COLORS.get(word.key_name, COLOR_SCOTT if chunk.is_scott else COLOR_NARR)
    else:
        base_size = SIZE_SCOTT_NORMAL if chunk.is_scott else SIZE_NARR_NORMAL
        color = COLOR_SCOTT if chunk.is_scott else COLOR_NARR
    size = max(MIN_FONT_SIZE, base_size - shrink_px)
    return font_path, size, color


def _measure_word_line(
    chunk: Chunk,
    words: tuple[Word, ...],
    shrink_px: int,
) -> tuple[float, int, list[tuple[str, int, tuple[int, int, int], float, int, int]]]:
    base_norm = SIZE_SCOTT_NORMAL if chunk.is_scott else SIZE_NARR_NORMAL
    cur_norm = max(MIN_FONT_SIZE, base_norm - shrink_px)
    gap = WORD_GAP_BASE * (cur_norm / base_norm)

    items = []
    total_w = 0.0
    max_sz = 0
    for i, w in enumerate(words):
        fp, sz, col = _word_style(chunk, w, shrink_px)
        font = _load_font(fp, sz)
        adv = float(font.getlength(w.text))
        bbox = font.getbbox(w.text, anchor="ls")
        items.append((fp, sz, col, adv, bbox[1], bbox[3]))
        total_w += adv
        if i > 0:
            total_w += gap
        if sz > max_sz:
            max_sz = sz
    return total_w, max_sz, items


def _best_two_line_split(chunk: Chunk, words: tuple[Word, ...], shrink_px: int) -> tuple[tuple[Word, ...], tuple[Word, ...]]:
    best_split = 1
    best_score = float("inf")
    for k in range(1, len(words)):
        w1, _, _ = _measure_word_line(chunk, words[:k], shrink_px)
        w2, _, _ = _measure_word_line(chunk, words[k:], shrink_px)
        score = max(w1, w2)
        if score < best_score:
            best_score = score
            best_split = k
    return words[:best_split], words[best_split:]


_LOWER_CAPTION_WINDOWS: tuple[tuple[float, float], ...] = (
    (27.3, 30.0),  # "FOUR EGGS" below recipe card underline
    (35.2, 37.6),  # "CHAAR cheezein" below palm vials
    (39.0, 40.4),  # "Pym Particle VIALS" below regulator
    (41.0, 43.4),  # "Ek vial insaan ko cheenti..." below ant
)


def _chunk_center_y(chunk: Chunk, num_lines: int = 1) -> float:
    for w0, w1 in _LOWER_CAPTION_WINDOWS:
        if chunk.start < w1 and chunk.end > w0:
            return 1160.0 if num_lines >= 2 else 1168.0
    return float(CENTER_Y)


def _layout_chunk(chunk: Chunk) -> tuple[list[tuple[Word, str, int, tuple[int, int, int], float, float]], float, float, float, float]:
    """Return (placed_words, vis_x0, vis_y0, vis_x1, vis_y1) in canvas coordinates."""
    words = chunk.words
    w_single, _, _ = _measure_word_line(chunk, words, 0)
    if w_single <= MAX_LINE_WIDTH or len(words) == 1:
        lines = (words,)
    else:
        lines = _best_two_line_split(chunk, words, 0)

    # Shrink in 4 px steps until widest line <= MAX_LINE_WIDTH or size hits 52 px.
    base_norm = SIZE_SCOTT_NORMAL if chunk.is_scott else SIZE_NARR_NORMAL
    shrink_px = 0
    while True:
        max_lw = max(_measure_word_line(chunk, ln, shrink_px)[0] for ln in lines)
        if max_lw <= MAX_LINE_WIDTH:
            break
        if base_norm - shrink_px <= MIN_FONT_SIZE:
            break
        shrink_px += SHRINK_STEP

    line_infos = []
    for ln in lines:
        lw, max_sz, items = _measure_word_line(chunk, ln, shrink_px)
        line_h = LINE_HEIGHT_MULT * max_sz
        line_top = min(it[4] for it in items)
        line_bot = max(it[5] for it in items)
        line_infos.append((ln, lw, line_h, line_top, line_bot, items))

    baselines = [0.0]
    for i in range(1, len(line_infos)):
        baselines.append(baselines[-1] + 0.5 * (line_infos[i - 1][2] + line_infos[i][2]))

    raw_top = baselines[0] + line_infos[0][3]
    raw_bot = baselines[-1] + line_infos[-1][4]
    center_y = _chunk_center_y(chunk, len(lines))
    shift_y = center_y - 0.5 * (raw_top + raw_bot)
    max_bot = CHECK_Y1 - (OUTLINE_PX + SHADOW_DY + 8)
    if raw_bot + shift_y > max_bot:
        shift_y = max_bot - raw_bot

    cur_norm = max(MIN_FONT_SIZE, base_norm - shrink_px)
    gap = WORD_GAP_BASE * (cur_norm / base_norm)

    placed = []
    vis_x0, vis_y0 = float("inf"), float("inf")
    vis_x1, vis_y1 = float("-inf"), float("-inf")
    for (ln, lw, _lh, _lt, _lb, items), by in zip(line_infos, baselines):
        x = CENTER_X - 0.5 * lw
        base_y = by + shift_y
        for w, (fp, sz, col, adv, top, bot) in zip(ln, items):
            font = _load_font(fp, sz)
            l, t, r, b = font.getbbox(w.text, anchor="ls")
            vis_x0 = min(vis_x0, x + l)
            vis_x1 = max(vis_x1, x + r)
            vis_y0 = min(vis_y0, base_y + t)
            vis_y1 = max(vis_y1, base_y + b)
            placed.append((w, fp, sz, col, x, base_y))
            x += adv + gap

    return placed, vis_x0, vis_y0, vis_x1, vis_y1


def _composite_layer(
    dst_rgb: np.ndarray,
    dst_a: np.ndarray,
    src_color: tuple[int, int, int],
    src_a: np.ndarray,
) -> tuple[np.ndarray, np.ndarray]:
    inv = 1.0 - src_a
    col = np.array(src_color, dtype=np.float32)
    out_rgb = col * src_a[..., None] + dst_rgb * inv[..., None]
    out_a = src_a + dst_a * inv
    return out_rgb, out_a


def _shift_mask(mask: np.ndarray, dx: int, dy: int) -> np.ndarray:
    if dx == 0 and dy == 0:
        return mask
    h, w = mask.shape
    out = np.zeros_like(mask)
    x0 = max(0, dx)
    y0 = max(0, dy)
    x1 = min(w, w + dx)
    y1 = min(h, h + dy)
    if x1 > x0 and y1 > y0:
        out[y0:y1, x0:x1] = mask[y0 - dy : y1 - dy, x0 - dx : x1 - dx]
    return out


@functools.lru_cache(maxsize=512)
def _render_chunk_sprite(chunk_idx: int, spoken_count: int) -> tuple[np.ndarray, np.ndarray, int, int]:
    """Render a full chunk sprite with words[0:spoken_count] at 100% and remaining at 55% opacity.

    Returns (premul_rgb float32, alpha float32, canvas_x0, canvas_y0).
    """
    chunk = CHUNKS[chunk_idx]
    placed, vx0, vy0, vx1, vy1 = _layout_chunk(chunk)

    pad = OUTLINE_PX + int(np.ceil(SHADOW_BLUR * 2.5)) + abs(SHADOW_DY) + 4
    x0 = max(0, int(np.floor(vx0)) - pad)
    y0 = max(0, int(np.floor(vy0)) - pad)
    x1 = min(W, int(np.ceil(vx1)) + pad)
    y1 = min(H, int(np.ceil(vy1)) + pad)
    cw, ch = max(1, x1 - x0), max(1, y1 - y0)

    out_rgb = np.zeros((ch, cw, 3), dtype=np.float32)
    out_a = np.zeros((ch, cw), dtype=np.float32)

    # Render each word separately into the chunk buffer with its opacity (100% vs 55%).
    # Composite all shadows first, then outlines, then fills so words never clip each other's fill.
    word_layers: list[tuple[np.ndarray, np.ndarray, tuple[int, int, int], float]] = []
    for idx, (w, fp, sz, col, wx, wy) in enumerate(placed):
        font = _load_font(fp, sz)
        mask_img = Image.new("L", (cw, ch), 0)
        mdraw = ImageDraw.Draw(mask_img)
        mdraw.text((wx - x0, wy - y0), w.text, font=font, fill=255, anchor="ls")
        glyph = np.asarray(mask_img, dtype=np.uint8)
        dilated = cv2.dilate(glyph, _OUTLINE_KERNEL)
        op = 1.0 if idx < spoken_count else FUTURE_WORD_OPACITY
        word_layers.append((glyph, dilated, col, op))

    # Shadow pass
    for _glyph, dilated, _col, op in word_layers:
        shifted = _shift_mask(dilated, SHADOW_DX, SHADOW_DY)
        sh_a = cv2.GaussianBlur(shifted, (0, 0), SHADOW_BLUR / 2.0).astype(np.float32) * (
            SHADOW_OPACITY * op / 255.0
        )
        out_rgb, out_a = _composite_layer(out_rgb, out_a, (0, 0, 0), sh_a)

    # Outline pass
    for _glyph, dilated, _col, op in word_layers:
        ol_a = dilated.astype(np.float32) * (op / 255.0)
        out_rgb, out_a = _composite_layer(out_rgb, out_a, COLOR_OUTLINE, ol_a)

    # Fill pass
    for glyph, _dilated, col, op in word_layers:
        fl_a = glyph.astype(np.float32) * (op / 255.0)
        out_rgb, out_a = _composite_layer(out_rgb, out_a, col, fl_a)

    nz = np.where(out_a > 0.002)
    if nz[0].size > 0:
        ry0, ry1 = int(nz[0].min()), int(nz[0].max()) + 1
        rx0, rx1 = int(nz[1].min()), int(nz[1].max()) + 1
        out_rgb = out_rgb[ry0:ry1, rx0:rx1]
        out_a = out_a[ry0:ry1, rx0:rx1]
        x0 += rx0
        y0 += ry0

    return (
        np.ascontiguousarray(np.clip(out_rgb, 0.0, 255.0)),
        np.ascontiguousarray(np.clip(out_a, 0.0, 1.0)),
        x0,
        y0,
    )


def _render_tracked_text(
    text: str,
    font_path: str,
    size: int,
    color: tuple[int, int, int],
    tracking: int = 0,
    outline_px: int = 0,
) -> tuple[np.ndarray, np.ndarray]:
    """Render a single centered line of text with optional letter tracking and outline."""
    font = _load_font(font_path, size)
    if tracking == 0:
        l, t, r, b = font.getbbox(text, anchor="ls")
        tw = r - l
        th = b - t
    else:
        advs = [float(font.getlength(ch)) for ch in text]
        tw = int(np.ceil(sum(advs) + tracking * max(0, len(text) - 1)))
        l, t, r, b = font.getbbox(text, anchor="ls")
        th = b - t

    pad = outline_px + 6
    cw = max(1, int(tw) + 2 * pad)
    ch = max(1, int(th) + 2 * pad)

    mask_img = Image.new("L", (cw, ch), 0)
    mdraw = ImageDraw.Draw(mask_img)
    base_y = pad - t
    if tracking == 0:
        mdraw.text((pad - l, base_y), text, font=font, fill=255, anchor="ls")
    else:
        cx = float(pad)
        for ch_s in text:
            mdraw.text((cx, base_y), ch_s, font=font, fill=255, anchor="ls")
            cx += float(font.getlength(ch_s)) + tracking

    glyph = np.asarray(mask_img, dtype=np.uint8)
    out_rgb = np.zeros((ch, cw, 3), dtype=np.float32)
    out_a = np.zeros((ch, cw), dtype=np.float32)

    if outline_px > 0:
        k = _THIN_OUTLINE_KERNEL if outline_px == 2 else cv2.getStructuringElement(
            cv2.MORPH_ELLIPSE, (2 * outline_px + 1, 2 * outline_px + 1)
        )
        dil = cv2.dilate(glyph, k)
        sh_a = cv2.GaussianBlur(_shift_mask(dil, 0, 2), (0, 0), 3.0).astype(np.float32) * (0.45 / 255.0)
        out_rgb, out_a = _composite_layer(out_rgb, out_a, (0, 0, 0), sh_a)
        ol_a = dil.astype(np.float32) * (0.90 / 255.0)
        out_rgb, out_a = _composite_layer(out_rgb, out_a, COLOR_OUTLINE, ol_a)

    fl_a = glyph.astype(np.float32) / 255.0
    out_rgb, out_a = _composite_layer(out_rgb, out_a, color, fl_a)

    nz = np.where(out_a > 0.002)
    if nz[0].size > 0:
        ry0, ry1 = int(nz[0].min()), int(nz[0].max()) + 1
        rx0, rx1 = int(nz[1].min()), int(nz[1].max()) + 1
        out_rgb = out_rgb[ry0:ry1, rx0:rx1]
        out_a = out_a[ry0:ry1, rx0:rx1]

    return (
        np.ascontiguousarray(np.clip(out_rgb, 0.0, 255.0)),
        np.ascontiguousarray(np.clip(out_a, 0.0, 1.0)),
    )


@functools.lru_cache(maxsize=1)
def _render_fan_theory() -> tuple[np.ndarray, np.ndarray]:
    return _render_tracked_text(
        FAN_TEXT,
        FONT_SPEECH,
        FAN_SIZE,
        FAN_COLOR,
        tracking=FAN_TRACKING,
        outline_px=2,
    )


def _fit_size(text: str, font_path: str, start_size: int, max_w: int) -> int:
    sz = start_size
    while sz > 16:
        if _load_font(font_path, sz).getlength(text) <= max_w:
            return sz
        sz -= 2
    return sz


@functools.lru_cache(maxsize=1)
def _render_title_block() -> tuple[np.ndarray, np.ndarray, int, int]:
    """Render BENEATH / BATTLEWORLD stacked at y=850, 960 centred at x=450."""
    sprites = []
    min_x, min_y = W, H
    max_x, max_y = 0, 0
    for text, cy in TITLE_LINES:
        sz = _fit_size(text, FONT_SPEECH, TITLE_SIZE, MAX_LINE_WIDTH)
        p, a = _render_tracked_text(text, FONT_SPEECH, sz, TITLE_COLOR, tracking=0, outline_px=5)
        sh, sw = a.shape
        x0 = int(round(CENTER_X - sw * 0.5))
        y0 = int(round(cy - sh * 0.5))
        sprites.append((p, a, x0, y0))
        min_x = min(min_x, x0)
        min_y = min(min_y, y0)
        max_x = max(max_x, x0 + sw)
        max_y = max(max_y, y0 + sh)

    cw, ch = max_x - min_x, max_y - min_y
    out_rgb = np.zeros((ch, cw, 3), dtype=np.float32)
    out_a = np.zeros((ch, cw), dtype=np.float32)
    for p, a, x0, y0 in sprites:
        lx, ly = x0 - min_x, y0 - min_y
        sh, sw = a.shape
        inv = 1.0 - a
        out_rgb[ly : ly + sh, lx : lx + sw] = p + out_rgb[ly : ly + sh, lx : lx + sw] * inv[..., None]
        out_a[ly : ly + sh, lx : lx + sw] = a + out_a[ly : ly + sh, lx : lx + sw] * inv
    return out_rgb, out_a, min_x, min_y


@functools.lru_cache(maxsize=1)
def _render_subtitle() -> tuple[np.ndarray, np.ndarray]:
    sz = _fit_size(SUB_TEXT, FONT_SPEECH, SUB_SIZE, MAX_LINE_WIDTH)
    return _render_tracked_text(SUB_TEXT, FONT_SPEECH, sz, COLOR_NARR, tracking=2, outline_px=3)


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


def _find_chunk(t: float) -> Chunk | None:
    for c in CHUNKS:
        if c.start <= t < c.end:
            return c
    return None


def draw(img: np.ndarray, f: int) -> np.ndarray:
    """Composite frame f's captions and overlays onto RGB uint8 img (1920x1080x3) and return img."""
    t = f / FPS

    # FAN THEORY (frames 0-71, fades over last 8 frames)
    if FAN_START_F <= f <= FAN_END_F:
        op = FAN_OPACITY
        if f > FAN_END_F - FAN_FADE_FRAMES:
            op *= max(0.0, (FAN_END_F + 1 - f) / FAN_FADE_FRAMES)
        p, a = _render_fan_theory()
        dx = int(round(FAN_CX - a.shape[1] * 0.5))
        dy = int(round(FAN_CY - a.shape[0] * 0.5))
        _blend_premul(img, p, a, dx, dy, op)

    # Title card (frames 2242-2279)
    if TITLE_START_F <= f <= TITLE_END_F:
        p, a, tx0, ty0 = _render_title_block()
        if f < TITLE_WIPE_END_F:
            h = a.shape[0]
            u = (f - TITLE_START_F) / max(1, TITLE_WIPE_END_F - TITLE_START_F)
            # Bottom-up soft wipe of height TITLE_WIPE_H
            front = (h + TITLE_WIPE_H * 0.5) - u * (h + TITLE_WIPE_H)
            ys = np.arange(h, dtype=np.float32)[:, None]
            wipe = np.clip((ys - (front - TITLE_WIPE_H * 0.5)) / TITLE_WIPE_H, 0.0, 1.0)
            _blend_premul(img, p * wipe[..., None], a * wipe, tx0, ty0, 1.0)
        else:
            _blend_premul(img, p, a, tx0, ty0, 1.0)

        if f >= SUB_START_F:
            sp, sa = _render_subtitle()
            sub_op = min(1.0, (f - SUB_START_F + 1) / SUB_FADE_FRAMES)
            sdx = int(round(CENTER_X - sa.shape[1] * 0.5))
            sdy = int(round(SUB_CY - sa.shape[0] * 0.5))
            _blend_premul(img, sp, sa, sdx, sdy, sub_op)
        return img

    # Rule 4: No speech text at all in 55.6-58.1 s
    if SILENCE_START <= t <= SILENCE_END:
        return img

    chunk = _find_chunk(t)
    if chunk is None:
        return img

    spoken_count = sum(1 for w in chunk.words if t >= w.start)
    if spoken_count < 1:
        spoken_count = 1
    premul, alpha, cx0, cy0 = _render_chunk_sprite(chunk.index, spoken_count)

    start_f = int(np.ceil(chunk.start * FPS - 1e-9))
    age = f - start_f
    if 0 <= age < 3:
        scale = ENTRY_SCALES[age]
        opacity = ENTRY_OPACITIES[age]
    else:
        scale = 1.0
        opacity = 1.0

    if abs(scale - 1.0) > 0.001:
        sh, sw = alpha.shape
        nw = max(1, int(round(sw * scale)))
        nh = max(1, int(round(sh * scale)))
        interp = cv2.INTER_LINEAR if scale > 1.0 else cv2.INTER_AREA
        ps = cv2.resize(premul, (nw, nh), interpolation=interp)
        as_ = cv2.resize(alpha, (nw, nh), interpolation=interp)
        ox = cx0 + sw * 0.5
        oy = cy0 + sh * 0.5
        dx = int(round(ox - nw * 0.5))
        dy = int(round(oy - nh * 0.5))
        _blend_premul(img, ps, as_, dx, dy, opacity)
    else:
        _blend_premul(img, premul, alpha, cx0, cy0, opacity)

    return img


def _make_bg_gradient() -> np.ndarray:
    y = np.linspace(0.0, 1.0, H, dtype=np.float32)[:, None]
    top = np.array([18, 28, 46], dtype=np.float32)
    bot = np.array([38, 46, 62], dtype=np.float32)
    grad = top * (1.0 - y) + bot * y
    return np.repeat(grad[:, None, :], W, axis=1).astype(np.uint8)


def _cmd_check() -> int:
    failures: list[str] = []

    # 1. Chunks do not overlap, no VIAL before 39.0 s, no chunk in 55.6-58.1 s
    for i, c in enumerate(CHUNKS):
        if i > 0 and c.start < CHUNKS[i - 1].end - 1e-6:
            failures.append(f"Chunk overlap: {CHUNKS[i-1].index} ends {CHUNKS[i-1].end:.3f} > {c.index} starts {c.start:.3f}")
        if "VIAL" in c.text.upper() and c.start < 39.0:
            failures.append(f"VIAL shown before 39.0s: chunk {c.index} ({c.start:.3f}-{c.end:.3f}) {c.text!r}")
        if not (c.end <= SILENCE_START or c.start >= SILENCE_END):
            failures.append(f"Chunk intersects silence 55.6-58.1s: chunk {c.index} ({c.start:.3f}-{c.end:.3f}) {c.text!r}")

    # 2. Sample frames: every chunk first, middle, last + special frames + all silence frames
    test_frames: set[int] = {0, 71, TITLE_START_F, SUB_START_F, TITLE_END_F}
    for c in CHUNKS:
        f0 = max(0, int(np.ceil(c.start * FPS - 1e-9)))
        f1 = min(NUM_FRAMES - 1, int(np.ceil(c.end * FPS - 1e-9)) - 1)
        if f0 <= f1:
            test_frames.add(f0)
            test_frames.add((f0 + f1) // 2)
            test_frames.add(f1)
            # Also sample right when each word activates (checks steady state)
            for w in c.words:
                wf = max(f0, min(f1, int(np.ceil(w.start * FPS))))
                test_frames.add(wf)

    silence_frames = [f for f in range(NUM_FRAMES) if SILENCE_START <= (f / FPS) <= SILENCE_END]
    test_frames.update(silence_frames)

    bg_val = 90
    buf = np.empty((H, W, 3), dtype=np.uint8)
    for f in sorted(test_frames):
        buf.fill(bg_val)
        draw(buf, f)
        diff = np.max(np.abs(buf.astype(np.int16) - bg_val), axis=2)
        ys, xs = np.where(diff > 40)
        if SILENCE_START <= (f / FPS) <= SILENCE_END:
            if ys.size > 0:
                failures.append(f"Text visible in silence at f={f} t={f/FPS:.3f}s ({ys.size} px)")
            continue
        if ys.size > 0:
            xmin, xmax = int(xs.min()), int(xs.max())
            ymin, ymax = int(ys.min()), int(ys.max())
            if xmin < CHECK_X0 or xmax > CHECK_X1 or ymin < CHECK_Y0 or ymax > CHECK_Y1:
                failures.append(
                    f"Out of bounds at f={f} t={f/FPS:.2f}s: x=[{xmin},{xmax}] y=[{ymin},{ymax}] "
                    f"(allowed x=[{CHECK_X0},{CHECK_X1}] y=[{CHECK_Y0},{CHECK_Y1}])"
                )

    # Benchmark average ms/frame across all 2280 frames (after cache warmup from checks above)
    t0 = time.perf_counter()
    for f in range(NUM_FRAMES):
        buf.fill(bg_val)
        draw(buf, f)
    avg_ms = (time.perf_counter() - t0) * 1000.0 / NUM_FRAMES

    if avg_ms >= 12.0:
        failures.append(f"Too slow: {avg_ms:.2f} ms/frame (limit < 12 ms)")

    if failures:
        print(f"FAIL ({len(failures)} issues):")
        for msg in failures[:30]:
            print("  -", msg)
        print(f"avg_ms_per_frame={avg_ms:.2f}")
        return 1

    print(f"PASS ({len(CHUNKS)} chunks, {len(test_frames)} frames checked, avg={avg_ms:.2f} ms/frame)")
    return 0


def _cmd_sheet(out_path: str) -> int:
    frames = [12, 60, 140, 445, 690, 670, 945, 1270, 1500, 1890, 2140, 2275]
    cols, rows = 4, 3
    cw, ch = W // 4, H // 4
    sheet = Image.new("RGB", (cols * cw, rows * ch), (18, 24, 36))
    bg = _make_bg_gradient()
    buf = np.empty_like(bg)

    for idx, f in enumerate(frames):
        np.copyto(buf, bg)
        draw(buf, f)
        cell = Image.fromarray(buf).resize((cw, ch), Image.Resampling.LANCZOS)
        cd = ImageDraw.Draw(cell)
        cd.text((8, 6), f"f={f} t={f/FPS:.2f}s", fill=(215, 225, 240))
        r, c = divmod(idx, cols)
        sheet.paste(cell, (c * cw, r * ch))

    parent = os.path.dirname(os.path.abspath(out_path))
    if parent:
        os.makedirs(parent, exist_ok=True)
    sheet.save(out_path)
    print(f"Saved {out_path}")
    return 0


def _cmd_chunks() -> int:
    for c in CHUNKS:
        print(f"{c.index:02d} [{c.line_id}] {c.start:6.2f}-{c.end:6.2f}s  {c.text}")
    return 0


def main() -> int:
    if len(sys.argv) < 2:
        print("Usage: python3 ep01/captions.py [check | sheet out.png | chunks]")
        return 1
    cmd = sys.argv[1]
    if cmd == "check":
        return _cmd_check()
    if cmd == "sheet":
        out = sys.argv[2] if len(sys.argv) >= 3 else "/tmp/ep01_captions/sheet.png"
        return _cmd_sheet(out)
    if cmd == "chunks":
        return _cmd_chunks()
    print(f"Unknown command: {cmd}")
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
