import os
import sys
import math
from pathlib import Path

import cv2
import numpy as np
from PIL import Image, ImageDraw, ImageFont

# Measured eye cores from the final frame of the preceding shot (1080x1920 ref)
EYE_L_CX = 436.2
EYE_L_CY = 520.7
EYE_L_W = 106.0
EYE_L_H = 19.0

EYE_R_CX = 642.5
EYE_R_CY = 520.7
EYE_R_W = 105.0
EYE_R_H = 20.0

REF_W = 1080.0
REF_H = 1920.0
LINE_Y = 860.0
LINE_X0 = 90.0
LINE_X1 = 990.0
LINE_TAPER = 120.0

# sRGB palette
COL_BG_SRGB = np.array([1.0, 2.0, 6.0], dtype=np.float32) / 255.0
COL_ICE_SRGB = np.array([150.0, 210.0, 255.0], dtype=np.float32) / 255.0
COL_DEEP_SRGB = np.array([40.0, 110.0, 220.0], dtype=np.float32) / 255.0
COL_HALO_SRGB = np.array([52.0, 140.0, 190.0], dtype=np.float32) / 255.0
COL_WHITE_SRGB = np.array([235.0, 246.0, 255.0], dtype=np.float32) / 255.0
COL_STONE_BOT_SRGB = np.array([26.0, 34.0, 52.0], dtype=np.float32) / 255.0
COL_STONE_TOP_SRGB = np.array([148.0, 192.0, 232.0], dtype=np.float32) / 255.0


def srgb_to_linear(c: np.ndarray) -> np.ndarray:
    c = np.clip(c, 0.0, 1.0).astype(np.float32)
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4).astype(np.float32)


def linear_to_srgb(c: np.ndarray) -> np.ndarray:
    c = np.maximum(c, 0.0).astype(np.float32)
    return np.where(c <= 0.0031308, c * 12.92, 1.055 * (np.power(np.clip(c, 0.0, 1.0), 1.0 / 2.4)) - 0.055)


def soft_rolloff(x: np.ndarray) -> np.ndarray:
    x = np.maximum(x, 0.0)
    # Filmic toe-preserving soft rolloff that keeps mid-values bright and compresses highlights smoothly
    return x / (1.0 + 0.35 * x)


def clamp01(x: float) -> float:
    return 0.0 if x < 0.0 else (1.0 if x > 1.0 else x)


def smoothstep(x: float) -> float:
    t = clamp01(x)
    return t * t * (3.0 - 2.0 * t)


def ease_in_out(x: float) -> float:
    t = clamp01(x)
    return t * t * (3.0 - 2.0 * t)


def ease_out_cubic(x: float) -> float:
    t = clamp01(x)
    u = 1.0 - t
    return 1.0 - u * u * u


COL_BG_LIN = srgb_to_linear(COL_BG_SRGB)
COL_ICE_LIN = srgb_to_linear(COL_ICE_SRGB)
COL_DEEP_LIN = srgb_to_linear(COL_DEEP_SRGB)
COL_HALO_LIN = srgb_to_linear(COL_HALO_SRGB)
COL_WHITE_LIN = srgb_to_linear(COL_WHITE_SRGB)
COL_STONE_BOT_LIN = srgb_to_linear(COL_STONE_BOT_SRGB)
COL_STONE_TOP_LIN = srgb_to_linear(COL_STONE_TOP_SRGB)


def find_font_path() -> str:
    env_dir = os.environ.get("OUTRO_FONTS", "")
    candidates = []
    if env_dir:
        candidates.append(Path(env_dir) / "NotoSerifDisplay-Bold.ttf")
        candidates.append(Path(env_dir))
    root = Path(__file__).resolve().parents[2]
    candidates.append(root / "render-farm" / "fonts" / "NotoSerifDisplay-Bold.ttf")
    candidates.append(Path("render-farm/fonts/NotoSerifDisplay-Bold.ttf"))
    for p in candidates:
        if p.is_file():
            return str(p)
    raise FileNotFoundError("NotoSerifDisplay-Bold.ttf not found in $OUTRO_FONTS or render-farm/fonts/")


def blur_gauss(arr: np.ndarray, sigma: float) -> np.ndarray:
    if sigma <= 0.1:
        return arr
    return cv2.GaussianBlur(arr, (0, 0), sigmaX=sigma, sigmaY=sigma, borderType=cv2.BORDER_CONSTANT)


def render_word_glyphs(text: str, font: ImageFont.FreeTypeFont, spacing: float,
                       W: int, H: int, cap_top_y: float):
    """Pre-render individual glyph masks and positions so each letter slides independently."""
    # Measure exact cap height and baseline using 'H'
    probe = Image.new("L", (16, 16), 0)
    dprobe = ImageDraw.Draw(probe)
    h_bbox = dprobe.textbbox((0, 0), "H", font=font)
    h_top = h_bbox[1]
    h_bot = h_bbox[3]
    cap_h = float(h_bot - h_top)

    advances = []
    bboxes = []
    for ch in text:
        bb = dprobe.textbbox((0, 0), ch, font=font)
        w = bb[2] - bb[0]
        advances.append(w)
        bboxes.append(bb)

    total_w = sum(advances) + spacing * (len(text) - 1)
    x_cur = (W - total_w) * 0.5
    draw_y = cap_top_y - h_top

    glyphs = []
    for i, ch in enumerate(text):
        bb = bboxes[i]
        pad = 12
        gw = (bb[2] - bb[0]) + pad * 2
        gh = (bb[3] - bb[1]) + pad * 2
        im = Image.new("L", (max(1, gw), max(1, gh)), 0)
        dr = ImageDraw.Draw(im)
        dr.text((pad - bb[0], pad - bb[1]), ch, fill=255, font=font)
        mask = np.asarray(im, dtype=np.float32) / 255.0
        gx = int(round(x_cur)) - pad
        gy = int(round(draw_y + bb[1])) - pad
        glyphs.append({
            "ch": ch,
            "idx": i,
            "x": gx,
            "y": gy,
            "mask": mask,
            "y_in_cap": (draw_y + bb[1] - pad) - cap_top_y,
            "cap_h": cap_h,
            "cx": x_cur + advances[i] * 0.5,
        })
        x_cur += advances[i] + spacing
    return glyphs, cap_h, total_w


def fit_font_cap_height(font_path: str, target_cap_h: float) -> ImageFont.FreeTypeFont:
    probe = Image.new("L", (16, 16), 0)
    dp = ImageDraw.Draw(probe)
    size = max(10, int(round(target_cap_h * 1.35)))
    for _ in range(12):
        f = ImageFont.truetype(font_path, size)
        bb = dp.textbbox((0, 0), "H", font=f)
        h = bb[3] - bb[1]
        if h <= 0:
            break
        if abs(h - target_cap_h) <= 1.0:
            return f
        size = max(10, int(round(size * target_cap_h / h)))
    return ImageFont.truetype(font_path, size)


def fit_font_width(font_path: str, text: str, target_w: float, spacing: float) -> ImageFont.FreeTypeFont:
    probe = Image.new("L", (16, 16), 0)
    dp = ImageDraw.Draw(probe)
    size = max(10, int(round(target_w / max(len(text) * 0.65, 1.0))))
    for _ in range(14):
        f = ImageFont.truetype(font_path, size)
        ws = [dp.textbbox((0, 0), ch, font=f)[2] - dp.textbbox((0, 0), ch, font=f)[0] for ch in text]
        tw = sum(ws) + spacing * (len(text) - 1)
        if tw <= 0:
            break
        if abs(tw - target_w) <= 2.0:
            return f
        size = max(10, int(round(size * target_w / tw)))
    return ImageFont.truetype(font_path, size)


def build_crack_points(scale: float, seed: int = 1337):
    rng = np.random.default_rng(seed)
    n_seg = 7
    y0 = LINE_Y * scale
    y1 = 1235.0 * scale
    ys = np.linspace(y0, y1, n_seg + 1)
    xs = [540.0 * scale]
    for i in range(1, n_seg + 1):
        jitter = rng.uniform(-16.0, 16.0) * scale
        if i == n_seg:
            jitter *= 0.5
        xs.append(xs[-1] + jitter)
    return list(zip(xs, ys))


def build_dust_motes(scale: float, seed: int = 2026):
    rng = np.random.default_rng(seed)
    count = 70
    x0 = rng.uniform(LINE_X0 + 30.0, LINE_X1 - 30.0, count) * scale
    y0 = (LINE_Y + rng.uniform(-4.0, 4.0, count)) * scale
    vx = rng.uniform(-4.5, 4.5, count) * scale
    vy = rng.uniform(3.2, 11.0, count) * scale
    burst_y = rng.uniform(12.0, 42.0, count) * scale
    radius = rng.uniform(1.0, 2.5, count) * scale
    bright = rng.uniform(0.15, 0.45, count)
    phase = rng.uniform(0.0, 2.0 * math.pi, count)
    return x0, y0, vx, vy, burst_y, radius, bright, phase


def draw_eyes(img: np.ndarray, W: int, H: int, scale: float, height_frac: float, intensity: float = 1.0,
              core: float = 1.0):
    yy, xx = np.mgrid[0:H, 0:W].astype(np.float32)
    core_mask = np.zeros((H, W), dtype=np.float32)
    inner_glow = np.zeros((H, W), dtype=np.float32)
    outer_glow = np.zeros((H, W), dtype=np.float32)

    for cx, cy, w, h in [
        (EYE_L_CX * scale, EYE_L_CY * scale, EYE_L_W * scale, EYE_L_H * scale),
        (EYE_R_CX * scale, EYE_R_CY * scale, EYE_R_W * scale, EYE_R_H * scale),
    ]:
        rx = max(1.0, w * 0.5)
        ry = max(0.8 * scale, h * 0.5 * height_frac)
        dx = (xx - cx) / rx
        dy = (yy - cy) / ry
        r2 = dx * dx + dy * dy
        # Crisp almond/oval core matching shot 315
        c = np.clip((1.05 - r2) * 3.8, 0.0, 1.0)
        c = c * c * (3.0 - 2.0 * c)
        core_mask = np.maximum(core_mask, c)

        # Soft local halos scaled with eye dimensions (matched to shot 315 optical bloom)
        g_in = np.exp(-0.5 * (((xx - cx) / (rx * 1.45)) ** 2 + ((yy - cy) / (max(ry, 6.0 * scale) * 2.8)) ** 2))
        g_out = np.exp(-0.5 * (((xx - cx) / (rx * 2.35)) ** 2 + ((yy - cy) / (max(ry, 14.0 * scale) * 6.2)) ** 2))
        inner_glow = 1.0 - (1.0 - inner_glow) * (1.0 - g_in)  # smooth union, no seam
        outer_glow = 1.0 - (1.0 - outer_glow) * (1.0 - g_out)

    # Extra blurred bloom from core for smooth optical transition
    core_blur_s = blur_gauss(core_mask, 16.0 * scale)
    core_blur_l = blur_gauss(core_mask, 64.0 * scale)

    img += (outer_glow[..., None] * 0.24 + core_blur_l[..., None] * 0.45) * COL_HALO_LIN * intensity
    img += (inner_glow[..., None] * 0.52 + core_blur_s[..., None] * 0.85) * COL_ICE_LIN * intensity
    img += core_mask[..., None] * 2.15 * COL_WHITE_LIN * intensity * core


def build_line_mask(W: int, H: int, x0: float, x1: float, yc: float, half_t: float, taper: float) -> np.ndarray:
    yy, xx = np.mgrid[0:H, 0:W].astype(np.float32)
    dist_y = np.abs(yy - yc)
    vert = np.clip((half_t + 0.85 - dist_y) / 1.4, 0.0, 1.0)
    vert = vert * vert * (3.0 - 2.0 * vert)

    in_x = np.clip((xx - x0) / 1.5, 0.0, 1.0) * np.clip((x1 - xx) / 1.5, 0.0, 1.0)
    t = max(taper, 1.0)
    taper_l = np.clip((xx - x0) / t, 0.0, 1.0)
    taper_r = np.clip((x1 - xx) / t, 0.0, 1.0)
    # Bright-to-dim smooth taper at both ends
    horiz = in_x * (taper_l ** 0.75) * (taper_r ** 0.75)
    return vert * horiz


def render_frame(k: int, W: int, H: int, ctx: dict) -> np.ndarray:
    scale = ctx["scale"]
    if k == 50:
        return np.zeros((H, W, 3), dtype=np.uint8)

    img = np.broadcast_to(COL_BG_LIN, (H, W, 3)).copy()

    # k 0..5: eyes narrow from 100% height to 25% (smoothstep)
    if k < 5:
        u = smoothstep(k / 5.0)
        h_frac = 1.0 - 0.75 * u
        draw_eyes(img, W, H, scale, h_frac, intensity=1.0)
    # k 5..12: slits stretch sideways and join into one thin horizontal line, moving down to y=860
    elif k < 12:
        u = ease_in_out((k - 5) / 7.0)
        yc = (EYE_L_CY + (LINE_Y - EYE_L_CY) * u) * scale
        half_t = (EYE_L_H * 0.25 * 0.5 * (1.0 - u) + 1.5 * u) * scale

        # The eye halo fades out over the join instead of vanishing at k 5
        if u < 0.7:
            draw_eyes(img, W, H, scale, 0.25, intensity=(1.0 - u / 0.7) ** 1.5, core=0.0)

        # Individual eye slits stretching toward center and outer edges
        l_x0 = (EYE_L_CX - EYE_L_W * 0.5) * (1.0 - u) + LINE_X0 * u
        l_x1 = (EYE_L_CX + EYE_L_W * 0.5) * (1.0 - u) + 540.0 * u
        r_x0 = (EYE_R_CX - EYE_R_W * 0.5) * (1.0 - u) + 540.0 * u
        r_x1 = (EYE_R_CX + EYE_R_W * 0.5) * (1.0 - u) + LINE_X1 * u

        taper_l = (26.0 * (1.0 - u) + LINE_TAPER * u) * scale
        mask_l = build_line_mask(W, H, l_x0 * scale, l_x1 * scale, yc, half_t, taper_l)
        mask_r = build_line_mask(W, H, r_x0 * scale, r_x1 * scale, yc, half_t, taper_l)
        mask = np.maximum(mask_l, mask_r)

        g14 = blur_gauss(mask, 14.0 * scale)
        g60 = blur_gauss(mask, 60.0 * scale)
        img += g60[..., None] * 0.65 * COL_DEEP_LIN
        img += g14[..., None] * 0.95 * COL_ICE_LIN
        img += mask[..., None] * 2.0 * COL_WHITE_LIN

    # k 12..49: line + impact + title + fan + dust + crack + final eyes snap
    else:
        # Global fade for line and title starting at k 47 (dark within 2 frames)
        if k < 47:
            lt_fade = 1.0
        elif k == 47:
            lt_fade = 0.55
        elif k == 48:
            lt_fade = 0.08
        else:
            lt_fade = 0.0

        # Line glow multiplier: impact x3 at k 12, exponential decay over 6 frames
        if k >= 12:
            impact = math.exp(-(k - 12) / 1.8) if k < 24 else 0.0
            glow_mult = 1.0 + 2.0 * impact
            core_boost = 2.0 + 1.8 * impact
        else:
            glow_mult = 1.0
            core_boost = 2.0

        if lt_fade > 0.0:
            line_y = LINE_Y * scale
            # Soft vertical fan of light from the line over the letters (k 16..24, max 0.18, then stays at 0.08)
            if k >= 16:
                if k <= 20:
                    fan_strength = 0.18 * smoothstep((k - 16) / 4.0)
                elif k <= 24:
                    fan_strength = 0.18 - 0.10 * smoothstep((k - 20) / 4.0)
                else:
                    fan_strength = 0.08
                yy, xx = np.mgrid[0:H, 0:W].astype(np.float32)
                dy = yy - line_y
                max_fan_dy = 560.0 * scale
                in_fan = (dy >= 0.0) & (dy < max_fan_dy)
                fan = np.zeros((H, W), dtype=np.float32)
                if np.any(in_fan):
                    d_norm = dy[in_fan] / max_fan_dy
                    v_tail = np.clip(1.0 - d_norm, 0.0, 1.0)
                    v_tail = v_tail * v_tail * (3.0 - 2.0 * v_tail)
                    v_fall = np.exp(-dy[in_fan] / (190.0 * scale)) * np.clip(dy[in_fan] / (18.0 * scale), 0.0, 1.0) * v_tail
                    half_w = (360.0 + 0.30 * (dy[in_fan] / scale)) * scale
                    h_fall = np.exp(-0.5 * ((xx[in_fan] - 540.0 * scale) / (half_w * 0.68)) ** 2)
                    # Smooth edge taper so fan never hits screen edges
                    edge_taper = np.clip((xx[in_fan] - 40.0 * scale) / (140.0 * scale), 0.0, 1.0) * np.clip(((W - 40.0 * scale) - xx[in_fan]) / (140.0 * scale), 0.0, 1.0)
                    fan[in_fan] = v_fall * h_fall * edge_taper
                img += fan[..., None] * (fan_strength * lt_fade) * COL_DEEP_LIN * 1.45

            # Render title beneath hard mask at line_y
            title_layer = np.zeros((H, W, 3), dtype=np.float32)
            title_alpha = np.zeros((H, W), dtype=np.float32)
            crack_shift_px = 0.0
            if k >= 42:
                crack_shift_px = 3.0 * scale * clamp01((k - 42) / 5.0)

            sweep_x = None
            if 24 <= k <= 36:
                su = (k - 24) / 12.0
                sweep_x = (80.0 + 920.0 * su) * scale

            noise_map = ctx["noise"]
            center_x = W * 0.5

            for word_key, start_k in [("top", 12), ("bot", 14)]:
                glyphs = ctx[word_key]
                n_ch = len(glyphs)
                mid = (n_ch - 1) * 0.5
                for g in glyphs:
                    dist_mid = abs(g["idx"] - mid)
                    g_start = start_k + dist_mid * 0.5
                    g_end = g_start + 8.0
                    if k < g_start:
                        continue
                    prog = ease_out_cubic((k - g_start) / (g_end - g_start))
                    slide_y = (1.0 - prog) * 120.0 * scale

                    # Split letters left/right when crack opens (k 42..47)
                    dx_split = 0.0
                    if crack_shift_px > 0.0:
                        dx_split = -crack_shift_px if g["cx"] < center_x else crack_shift_px

                    gx = int(round(g["x"] + dx_split))
                    gy = int(round(g["y"] + slide_y))
                    mask = g["mask"]
                    mh, mw = mask.shape

                    # Clip to image bounds and hard mask at line_y
                    y0 = max(gy, int(math.ceil(line_y)))
                    y1 = min(gy + mh, H)
                    x0 = max(gx, 0)
                    x1 = min(gx + mw, W)
                    if y1 <= y0 or x1 <= x0:
                        continue

                    m_sub = mask[y0 - gy:y1 - gy, x0 - gx:x1 - gx]
                    if not np.any(m_sub > 0.01):
                        continue

                    # Vertical gradient inside cap height: brighter top (lit by line above), dark stone bottom
                    ys_local = (np.arange(y0, y1, dtype=np.float32) - (gy - g["y_in_cap"])) / max(g["cap_h"], 1.0)
                    ys_local = np.clip(ys_local, 0.0, 1.0)[:, None]
                    grad_col = (
                        COL_STONE_TOP_LIN[None, None, :] * (1.0 - ys_local[..., None])
                        + COL_STONE_BOT_LIN[None, None, :] * ys_local[..., None]
                    )

                    # Subtle 6% fine stone noise texture
                    n_sub = noise_map[y0:y1, x0:x1][..., None]
                    face = grad_col * (1.0 + 0.06 * n_sub)

                    # 2 px ice-blue rim on upper edges fading down each letter
                    shift_y = max(1, int(round(2.0 * scale)))
                    upper_edge = np.zeros_like(m_sub)
                    if y0 - gy >= shift_y:
                        above = mask[y0 - gy - shift_y:y1 - gy - shift_y, x0 - gx:x1 - gx]
                        upper_edge = np.clip(m_sub - above, 0.0, 1.0)
                    else:
                        padded = np.zeros_like(m_sub)
                        padded[shift_y:] = m_sub[:-shift_y]
                        upper_edge = np.clip(m_sub - padded, 0.0, 1.0)
                    rim_fade = np.clip(1.0 - ys_local * 1.15, 0.15, 1.0)
                    face = face + upper_edge[..., None] * rim_fade[..., None] * COL_ICE_LIN * 1.35

                    # Left-to-right specular highlight sweep (k 24..36)
                    if sweep_x is not None:
                        xs_abs = np.arange(x0, x1, dtype=np.float32)[None, :]
                        band = np.exp(-0.5 * ((xs_abs - sweep_x) / (46.0 * scale)) ** 2)
                        face = face + band[..., None] * COL_WHITE_LIN * 0.42

                    # Soft alpha fade during first 2 frames of rise so center letter doesn't pop abruptly at impact k=12
                    rise_alpha = smoothstep((k - g_start) / 1.5)
                    # Composite into title layer
                    a_sub = m_sub * rise_alpha
                    inv = 1.0 - a_sub
                    title_layer[y0:y1, x0:x1] = title_layer[y0:y1, x0:x1] * inv[..., None] + face * a_sub[..., None]
                    title_alpha[y0:y1, x0:x1] = np.maximum(title_alpha[y0:y1, x0:x1], a_sub)

            # Subtle lift/shadow under the line so letters feel lit right underneath
            img = img * (1.0 - title_alpha[..., None] * lt_fade) + title_layer * lt_fade

            # Horizontal energy line (drawn on top of the hard mask edge)
            l_mask = ctx["line_mask"]
            l_g14 = ctx["line_g14"]
            l_g60 = ctx["line_g60"]
            img += l_g60[..., None] * (0.62 * glow_mult * lt_fade) * COL_DEEP_LIN
            img += l_g14[..., None] * (0.95 * glow_mult * lt_fade) * COL_ICE_LIN
            img += l_mask[..., None] * (core_boost * lt_fade) * COL_WHITE_LIN

            # 70 dust motes bursting from the line at k 12, then drifting down slowly
            m_x0, m_y0, m_vx, m_vy, m_by, m_r, m_br, m_ph = ctx["motes"]
            dt = float(k - 12)
            # Burst ease + steady slow drift
            burst_f = 1.0 - math.exp(-dt / 4.0)
            mx = m_x0 + m_vx * dt
            my = m_y0 + m_by * burst_f + m_vy * dt * 0.55
            mote_mask = np.zeros((H, W), dtype=np.float32)
            for i in range(len(m_x0)):
                px = float(mx[i])
                py = float(my[i])
                if 0 <= px < W and 0 <= py < H:
                    rr = max(1, int(round(m_r[i])))
                    twinkle = 0.8 + 0.2 * math.sin(dt * 0.45 + float(m_ph[i]))
                    cv2.circle(mote_mask, (int(round(px)), int(round(py))), rr, float(m_br[i]) * twinkle, -1, cv2.LINE_AA)
            if np.any(mote_mask > 0):
                m_glow = blur_gauss(mote_mask, 3.0 * scale)
                img += (mote_mask[..., None] + m_glow[..., None] * 0.7) * lt_fade * COL_ICE_LIN * 1.15

            # Jagged glowing crack running down through both words (k 42..47)
            if k >= 42:
                pts = ctx["crack_pts"]
                # Grow ~90 px per frame down from line
                max_len = (k - 41) * 90.0 * scale
                crack_layer = np.zeros((H, W), dtype=np.float32)
                acc = 0.0
                thick = max(1, int(round(3.0 * scale)))
                for i in range(len(pts) - 1):
                    p0 = pts[i]
                    p1 = pts[i + 1]
                    seg_len = math.hypot(p1[0] - p0[0], p1[1] - p0[1])
                    if acc >= max_len:
                        break
                    if acc + seg_len <= max_len:
                        cv2.line(crack_layer, (int(round(p0[0])), int(round(p0[1]))),
                                 (int(round(p1[0])), int(round(p1[1]))), 1.0, thick, cv2.LINE_AA)
                    else:
                        frac = (max_len - acc) / max(seg_len, 1e-6)
                        pe = (p0[0] + (p1[0] - p0[0]) * frac, p0[1] + (p1[1] - p0[1]) * frac)
                        cv2.line(crack_layer, (int(round(p0[0])), int(round(p0[1]))),
                                 (int(round(pe[0])), int(round(pe[1]))), 1.0, thick, cv2.LINE_AA)
                    acc += seg_len
                c_g10 = blur_gauss(crack_layer, 10.0 * scale)
                c_g28 = blur_gauss(crack_layer, 28.0 * scale)
                img += c_g28[..., None] * (0.65 * lt_fade) * COL_DEEP_LIN
                img += c_g10[..., None] * (1.10 * lt_fade) * COL_ICE_LIN
                img += crack_layer[..., None] * (2.6 * lt_fade) * COL_WHITE_LIN

        # k 22..41: slow push-in, scale 1.00 to 1.03 about (540, 1000)
        if k >= 22:
            push_u = clamp01((k - 22) / 19.0)
            zoom = 1.0 + 0.03 * push_u
            if zoom > 1.0001:
                cx = 540.0 * scale
                cy = 1000.0 * scale
                M = np.array([
                    [zoom, 0.0, cx * (1.0 - zoom)],
                    [0.0, zoom, cy * (1.0 - zoom)],
                ], dtype=np.float32)
                img = cv2.warpAffine(img, M, (W, H), flags=cv2.INTER_LINEAR,
                                     borderMode=cv2.BORDER_CONSTANT, borderValue=tuple(float(v) for v in COL_BG_LIN))

        # k 47..49: TWO EYES snap open once at full size at their first position, bright
        if 47 <= k <= 49:
            eye_int = 1.15 if k in (47, 48) else 0.45
            draw_eyes(img, W, H, scale, height_frac=1.0, intensity=eye_int)

        # k 12..15: whole-picture camera shake (9, 6, 4, 2 px)
        shake_map = {
            12: (9.0, -4.0),
            13: (-6.0, 5.0),
            14: (4.0, -3.0),
            15: (-2.0, 1.5),
        }
        if k in shake_map:
            sx, sy = shake_map[k]
            M = np.array([[1.0, 0.0, sx * scale], [0.0, 1.0, sy * scale]], dtype=np.float32)
            img = cv2.warpAffine(img, M, (W, H), flags=cv2.INTER_LINEAR,
                                 borderMode=cv2.BORDER_CONSTANT, borderValue=tuple(float(v) for v in COL_BG_LIN))

    # Soft rolloff -> sRGB -> uint8
    out_lin = soft_rolloff(img)
    out_srgb = linear_to_srgb(out_lin)
    return np.clip(np.rint(out_srgb * 255.0), 0, 255).astype(np.uint8)


def build_context(W: int, H: int) -> dict:
    scale = W / REF_W
    font_path = find_font_path()
    font_top = fit_font_cap_height(font_path, 92.0 * scale)
    font_bot = fit_font_width(font_path, "BATTLEWORLD", 880.0 * scale, 8.0 * scale)

    top_glyphs, _, _ = render_word_glyphs("BENEATH", font_top, 26.0 * scale, W, H, 915.0 * scale)
    bot_glyphs, _, _ = render_word_glyphs("BATTLEWORLD", font_bot, 8.0 * scale, W, H, 1050.0 * scale)

    line_mask = build_line_mask(W, H, LINE_X0 * scale, LINE_X1 * scale, LINE_Y * scale, 1.5 * scale, LINE_TAPER * scale)
    line_g14 = blur_gauss(line_mask, 14.0 * scale)
    line_g60 = blur_gauss(line_mask, 60.0 * scale)

    rng = np.random.default_rng(4242)
    noise = rng.normal(0.0, 1.0, (H, W)).astype(np.float32)
    noise = np.clip(noise, -2.5, 2.5) / 2.5

    return {
        "scale": scale,
        "top": top_glyphs,
        "bot": bot_glyphs,
        "line_mask": line_mask,
        "line_g14": line_g14,
        "line_g60": line_g60,
        "noise": noise,
        "crack_pts": build_crack_points(scale),
        "motes": build_dust_motes(scale),
    }


def main():
    if len(sys.argv) != 6:
        print("Usage: python3 outro.py START END_EXCLUSIVE W H OUTDIR", file=sys.stderr)
        sys.exit(2)
    start = int(sys.argv[1])
    end = int(sys.argv[2])
    W = int(sys.argv[3])
    H = int(sys.argv[4])
    outdir = Path(sys.argv[5])
    outdir.mkdir(parents=True, exist_ok=True)

    ctx = build_context(W, H)
    for k in range(start, end):
        rgb = render_frame(k, W, H, ctx)
        out_path = outdir / f"frame_{k:04d}.png"
        cv2.imwrite(str(out_path), cv2.cvtColor(rgb, cv2.COLOR_RGB2BGR))


if __name__ == "__main__":
    main()
