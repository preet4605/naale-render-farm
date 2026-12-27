"""Moving series poster, 480 frames at 24 fps. The song drop lands on frame 192.
Usage: poster.py START END OUTDIR   (END exclusive)"""
import os, sys
from pathlib import Path
import cv2, numpy as np
from PIL import Image
D = Path(__file__).resolve().parent; R = D.parents[1]
sys.path[:0] = [str(R / 'ep01'), str(R / 'ep02/outro')]
import make_thumbnail as mt
from outro import srgb_to_linear as lin, linear_to_srgb as srgb
if os.environ.get('OUTRO_FONTS'): mt.SANS = Path(os.environ['OUTRO_FONTS']) / 'NotoSansDisplay-Bold.ttf'
ss = mt.smoothstep
W, H, N, DROP, BEAT = 1080, 1920, 480, 192, 11.52
EY = 452.0; EYES = ((322.0, 1), (758.0, -1)); LENS = (795, 910)
yy, xx = np.mgrid[0:H, 0:W].astype(np.float32); rng = np.random.default_rng(23)
C = lambda *c: lin(np.array(c, np.float32) / 255)
WHITE, ICE, HALO, DEEP, FIRE = C(238, 248, 255), C(120, 205, 255), C(52, 140, 190), C(30, 95, 215), C(255, 120, 30)
S = lambda a, b, x: float(np.clip((x - a) / (b - a), 0, 1) ** 2 * (3 - 2 * np.clip((x - a) / (b - a), 0, 1)))
def blur(a, s, sy=None):
    k = 4 if min(s, sy or s) >= 12 else 1
    b = cv2.resize(a, (W // k, H // k), interpolation=cv2.INTER_AREA) if k > 1 else a
    b = cv2.GaussianBlur(b, (0, 0), sigmaX=s / k, sigmaY=(sy or s) / k)
    return cv2.resize(b, (W, H), interpolation=cv2.INTER_LINEAR) if k > 1 else b
def fog(n, amp, w=W):
    out = 0
    for k, a in ((n, 1), (n * 2, .5), (n * 4, .25), (n * 8, .12)):
        out = out + a * cv2.resize(rng.random((k * 16 // 9 + 2, k + 2)).astype(np.float32), (w, H), interpolation=cv2.INTER_CUBIC)
    return np.clip((out / 1.87 - .5) * amp + .5, 0, 1)
smokeA, smokeB, mist = fog(4, 2.6, W + 200), fog(5, 2.6, W + 200), fog(5, 3.0, W + 200)
def zoom(a, z, cy=900.0, dy=0.0):
    M = np.float32([[z, 0, 540 * (1 - z)], [0, z, cy * (1 - z) + dy]])
    return cv2.warpAffine(a, M, (W, H), flags=cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE)
# Scott, graded once
p = cv2.imread(str(R / 'ep02/thumb/hero/scott.png'), -1).astype(np.float32) / 255
al = p[..., 3:]; A = cv2.resize(al, (W, H), interpolation=cv2.INTER_AREA)
P = cv2.resize(lin(cv2.cvtColor(p[..., :3], cv2.COLOR_BGR2RGB)) * al, (W, H), interpolation=cv2.INTER_AREA) / np.maximum(A, 1e-4)[..., None]
del p, al
l = P @ np.array([.2126, .7152, .0722], np.float32)
P = P * (.80 + .5 * ss(.02, .35, l) - .30 * ss(.55, 1.0, l))[..., None]
P *= ((1 - .985 * ss(1225, 1470, yy)) * (1 - .45 * ss(330, 560, np.abs(xx - 540))))[..., None]
HOT = np.clip((P[..., 0] - 2.2 * P[..., 2]) * 3, 0, 1) * ss(.12, .3, P[..., 0]) * (xx > 610) * (yy > 760) * (yy < 1080) * A
inner = np.clip(1 - blur(A, 16), 0, 1) * A * (1 - ss(1200, 1400, yy))             # edge light for the silhouette
RIM = (inner * 1.5)[..., None] * ICE + P * (.05 * ss(.25, .8, l) * (1 - np.clip(HOT * 3, 0, 1)))[..., None] * ICE
def text_layer(rows):
    cv = Image.new('RGBA', (W, H), (0, 0, 0, 0))
    for s, z, y, tr, col, k in rows: mt.draw_tracked_text(cv, s, z, 540, y, tracking=tr, colors=col, **k)
    a = np.asarray(cv, np.float32) / 255
    return a[..., :3] * a[..., 3:], a[..., 3:]
SH = dict(shadow_blur=16, shadow_alpha=.95)
TITLE = text_layer([('BENEATH', 58, 1340, 24, ((255, 255, 255), (170, 198, 220)), SH),
    ('BATTLEWORLD', 122, 1457, 3, ((240, 250, 255), (110, 200, 255), (24, 100, 215)), dict(shadow_blur=20, shadow_alpha=.95, glow_color=(50, 140, 255), glow_blur=24, glow_alpha=.5, brushed=True))])
SOON = text_layer([('PART 2 COMING SOON', 44, 1548, 9, ((255, 240, 205), (255, 176, 70)), dict(shadow_blur=16, shadow_alpha=.95, glow_color=(255, 120, 30), glow_blur=22, glow_alpha=.5))])
FAN = text_layer([('A FAN FILM SERIES', 23, 1602, 9, ((200, 216, 228),) * 2, SH)])
TOP = text_layer([('HE WAS ALWAYS HERE', 31, 326, 12, ((226, 238, 246),) * 2, SH)])
EMB = [(rng.uniform(0, W), rng.uniform(0, 1500), rng.uniform(1, 2.9), rng.uniform(.3, .95), rng.uniform(1.2, 4.2), rng.uniform(0, 6.28), i % 4 != 0) for i in range(90)]
def eyes(op):
    core = np.zeros((H, W), np.float32)
    if op <= 0: return core
    for cx, s in EYES:
        a = np.deg2rad(7 * s); u = ((xx - cx) * np.cos(a) + (yy - EY) * np.sin(a)) / 128; v = -(xx - cx) * np.sin(a) + (yy - EY) * np.cos(a)
        t = np.clip(1 - np.abs(u) ** 1.9, 0, 1) * op
        core = np.maximum(core, ss(-1.5, 3.5, np.minimum(v + 15 * t, 23 * t - v)) * (np.abs(u) < 1))
    return core * min(1, op * 3)
def frame(i):
    after = i >= DROP; d = i - DROP
    hold = 1 - S(178, 186, i) if not after else 1.0                                 # everything but the eyes goes dark in the song's gap
    hit = np.exp(-d / 7.0) if after else 0.0
    beat = np.exp(-(d % BEAT) / 3.5) * .16 if after else 0.0
    op = S(2, 16, i) * (1 - (S(100, 103, i) - S(103, 108, i)))                      # open, then one blink
    pw = (op * (.5 + .3 * S(50, 170, i)) * (.35 + .65 * hold)) if not after else 1 + .9 * hit + beat
    z = 1.10 - .05 * S(40, 186, i) if not after else 1.0 + .045 * d / (N - DROP) + .05 * hit
    zb = 1 + (z - 1) * .4
    core = zoom(eyes(op), zb, EY)
    dx = int(200 * i / N)
    sm = .6 * smokeA[:, dx:dx + W] + .4 * smokeB[:, 200 - dx:200 - dx + W]
    g = lambda s, m: blur(core, s)[..., None] * m
    img = C(3, 5, 14) * .8 + ((g(60, 1.9) * HALO + g(150, 3.4) * HALO + g(260, 2.6) * DEEP) * (.35 + 1.1 * sm[..., None]) + g(7, .9) * ICE + g(24, 1.5) * ICE + core[..., None] * 1.6 * WHITE) * pw
    a = zoom(A, z)[..., None]; hot = zoom(HOT, z)
    if after:
        body = zoom(P, z) * (1 + .7 * hit) * (1 + (.9 + .5 * beat) * hot)[..., None]; lamp = 1 + 1.6 * hit + 1.5 * beat
    else:
        sweep = np.exp(-((xx + .35 * yy - (-200 + 1900 * S(70, 176, i))) / 260) ** 2)
        body = zoom(RIM, z) * ((.25 + 1.0 * sweep) * S(55, 110, i) * hold)[..., None]
        flick = S(140, 172, i) * (1 if (i // 2) % 5 else .45) * hold
        body = body + zoom(P, z) * (hot * 1.1 * flick)[..., None]; lamp = .7 * flick
    img = img * (1 - a) + body * a
    if lamp > .01:
        ln = hot * np.exp(-((yy - (900 + (LENS[1] - 900) * z)) / 5) ** 2)
        img += ((blur(hot, 14) * .55 + blur(hot, 55) * .75 + blur(ln, 150, 3) * 1.5 + blur(ln, 90, 16) * 1.2) * lamp)[..., None] * FIRE
    img += (g(60, .16) + g(150, .30)) * HALO * pw
    img += (mist[:, 200 - dx:200 - dx + W] * ss(1080, 1500, yy))[..., None] * .035 * ICE * (1 if after else .5 * hold)
    ea = S(0, 6, d) if after else .30 * S(60, 120, i) * hold
    if ea > .01:
        for x, y, r, b, v, ph, warm in EMB:
            burst = 60 * (1 - np.exp(-d / 10)) if after else 0
            px = (x + 14 * np.sin(i * .05 + ph)) % W; py = (y - v * i - burst * v / 2) % 1500 + 20
            if 385 < px < 800 and 790 < py < 1060: continue
            x0, x1, y0, y1 = int(max(px - 12, 0)), int(min(px + 13, W)), int(max(py - 12, 0)), int(min(py + 13, H))
            if x1 <= x0: continue
            k = np.exp(-((xx[y0:y1, x0:x1] - px) ** 2 + (yy[y0:y1, x0:x1] - py) ** 2) / (2 * r * r)) * b * ea * (.7 + .3 * np.sin(i * .3 + ph))
            img[y0:y1, x0:x1] += k[..., None] * (C(255, 150, 60) if warm else ICE)
    if after:
        r = 90 + d * 95; ring = np.exp(-((np.hypot(xx - 540, yy - 800) - r) / (40 + d * 5)) ** 2)
        img += (ring * .5 * np.exp(-d / 5))[..., None] * ICE + .55 * np.exp(-d / 1.8) * WHITE
    img *= ((1 - .55 * ss(1500, 1900, yy)) * (1 - .3 * np.clip(((xx - 540) / 700) ** 2 + ((yy - 900) / 1250) ** 2, 0, 1)))[..., None]
    img *= S(-3, 4, i) * (1 - S(462, 479, i))
    out = srgb(np.where(img > .8, .8 + .2 * np.tanh((img - .8) / .2), img))
    end = 1 - S(462, 479, i)
    for (c, m), t, grow in ((TITLE, S(0, 5, d), .16), (TOP, S(46, 66, d), 0), (SOON, S(92, 97, d), .10), (FAN, S(110, 130, d), 0)):
        t *= end
        if not after or t <= 0: continue
        h = np.exp(-(d - 92) / 6.0) if c is SOON[0] else hit                          # second stamp, two bars after the drop
        if grow and h > .004: q = 1 + grow * h; c, m = zoom(c, q, 1420), zoom(m, q, 1420)[..., None]
        out = out * (1 - m * t) + c * t * (1 + (.6 * h if grow else 0))
    out = out + np.random.default_rng(1000 + i).normal(0, .010, (H, W, 1)).astype(np.float32)
    return (np.clip(out, 0, 1) * 255 + .5).astype(np.uint8)
if __name__ == '__main__':
    o = Path(sys.argv[3]); o.mkdir(parents=True, exist_ok=True)
    for i in range(int(sys.argv[1]), int(sys.argv[2])): Image.fromarray(frame(i)).save(o / f'frame_{i:04d}.png', compress_level=2)
