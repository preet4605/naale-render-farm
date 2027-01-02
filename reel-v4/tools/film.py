#!/usr/bin/env python3
"""Turns a film.json into pictures, drafts and the finished MP4. Needs Python 3.8+, numpy, Pillow and ffmpeg.

  python3 tools/film.py doctor                 is everything here? builds the engine and draws a test picture
  python3 tools/film.py check  FILM            mistakes, and things that will look wrong
  python3 tools/film.py build  CHARACTER       one sheet of a character (front, side, back, face, three hard poses) and what is wrong with it
  python3 tools/film.py sheet  FILM            start, middle and end of every shot, on one sheet (look at this first)
  python3 tools/film.py still  FILM 1.5 4.2    full-size pictures at these seconds
  python3 tools/film.py strip  FILM SHOT [SEC] 12 pictures across one shot (id or number); with a second: 12 pictures in a row from there
  python3 tools/film.py impact FILM SHOT       every picture of a hit: 4 before contact to 12 after, numbered
  python3 tools/film.py draft  FILM            quick small MP4 at full frame rate, with sound and captions
  python3 tools/film.py render FILM            finished MP4; stops and resumes, redoes only the shots that changed
  python3 tools/film.py look   VIDEO.mp4 FILM  flicker, jumps, black and burnt-out frames in a finished video
  python3 tools/film.py cues   SOUND.wav FPS OUT.json   loudness per frame, for talking mouths

FILM is the path of a film.json. Pictures and videos go to `out/` beside it. Options: --out PATH, --part 1/3 (share a render
between machines: run every part, then one last plain `render`),
--only ID|NUM|START-END[,...], --dry, --plan N:OUT.json,
--speed turbo|fast|faster (for draft and render; default full). turbo: nearly the full picture on 12 drawings a
second, like stop motion, about three times quicker. fast and faster: rougher pictures for slow PCs."""
import hashlib, json, math, os, subprocess, sys, time, wave
from functools import lru_cache

np = None
Image = ImageDraw = ImageFont = None


def need_image():
    global np, Image, ImageDraw, ImageFont
    if np is not None: return
    import numpy as _np
    from PIL import Image as _Image, ImageDraw as _ImageDraw, ImageFont as _ImageFont
    np, Image, ImageDraw, ImageFont = _np, _Image, _ImageDraw, _ImageFont

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import camera

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
os.environ.setdefault("REEL_LIBRARY", os.path.join(ROOT, "library"))  # the program cannot find its own folder on the phone
BIN = os.environ.get("REEL") or os.path.join(ROOT, "target", "release", "reel" + (".exe" if os.name == "nt" else ""))
FONTS = os.path.join(ROOT, "fonts")
FACE = {"bold": "NotoSansDisplay-Bold.ttf", "plain": "NotoSans-Bold.ttf", "italic": "NotoSerif-Italic.ttf", "serif": "NotoSerifDisplay-Bold.ttf", "hindi": "NotoSansDevanagari-Bold.ttf"}
STYLES = {  # face, size, colour, colour of *marked* words, size of marked words, glow
    "normal": ("bold", 74, "#f2ece0", "#ffc45c", 98, None), "ghost": ("italic", 74, "#b2c6cc", "#d6e8ec", 98, None), "phone": ("plain", 66, "#bed6ff", "#ffffff", 80, None),
    "big": ("serif", 118, "#ffc45c", "#ffffff", 136, "#ff7814"), "loud": ("bold", 104, "#ffffff", "#ff4b3a", 132, None), "dark": ("bold", 74, "#20242c", "#d2322a", 92, "#ffffff"), "comic": ("bold", 84, "#ffe14a", "#ffffff", 104, "#000000"),
    "gold": ("serif", 82, "#fbf6ea", "#ffdc8e", 100, None),
    # two tiers near the top, word by word: a small first line, big ones after, a painted bar behind the *key* words
    "build": ("bold", 76, "#f3ecdd", "#ffffff", 124, None),
}
BAR = "#c22f1c"


def die(m): sys.exit("ERROR: " + m)


def reel(*a, **k):
    if not os.path.exists(BIN): die(f"{BIN} is missing: run ./build.sh first")
    return subprocess.run([BIN, *map(str, a)], **k)


def load(path, make_pictures=True):
    if not os.path.exists(path): die(f"no such film: {path}")
    if make_pictures: pictures(path)
    r = reel(path, "info", stdout=subprocess.PIPE)
    if r.returncode: sys.exit(r.returncode)
    q = json.loads(r.stdout)
    q["path"], q["dir"] = path, os.path.dirname(os.path.abspath(path))
    f = q["film"]
    words(f, q)
    return q


# ---------------------------------------------------------------- text
def ink(c):
    c = c.lstrip("#")
    return tuple(int(c[i:i + 2], 16) for i in (0, 2, 4))


@lru_cache(None)
def font(face, size, text_is_hindi=False):
    need_image()
    return ImageFont.truetype(os.path.join(FONTS, FACE["hindi" if text_is_hindi else face]), max(6, int(size)))


def hindi(s): return any("\u0900" <= ch <= "\u097f" for ch in s)


@lru_cache(4096)
def word_picture(s, face, size, color, glow, k):
    """One word with outline and shadow, as (premultiplied colour, coverage), plus its advance and the offset of its baseline."""
    need_image()
    f = font(face, size, hindi(s))
    solid = glow in ("#000000", "#ffffff")
    edge = max(1, round((9 if solid else 5) * k * size / (74 * k)))
    pad = edge * 3 + 6
    asc, desc = f.getmetrics()
    w = int(f.getlength(s)) + 2 * pad
    h = asc + desc + 2 * pad
    sh = Image.new("L", (w, h), 0)
    ImageDraw.Draw(sh).text((pad, pad + edge * 0.6), s, font=f, fill=255, stroke_width=edge, stroke_fill=255)
    small = sh.resize((max(1, w // 4), max(1, h // 4)), Image.BOX).resize((w, h), Image.BICUBIC)
    a = np.asarray(sh, np.float32) / 255 * 0.86
    a = 1 - (1 - a) * (1 - np.asarray(small, np.float32) / 255 * 0.55)
    top = Image.new("L", (w, h), 0)
    ImageDraw.Draw(top).text((pad, pad), s, font=f, fill=255)
    t = np.asarray(top, np.float32)[..., None] / 255
    back = np.array(ink(glow) if glow else (0, 0, 0), np.float32)
    g = 0.55 if glow and not solid else 1.
    al = (a * g)[..., None]
    rgb = back * al * (1 - t) + np.array(ink(color), np.float32) * t
    return rgb, al * (1 - t) + t, int(f.getlength(s)), pad, asc + pad


def paste(img, rgb, al, x, y, op=1.0):
    need_image()
    """Blend a premultiplied picture into a float image in place."""
    H, W = img.shape[:2]
    h, w = al.shape[:2]
    x, y = int(round(x)), int(round(y))
    x0, y0, x1, y1 = max(0, x), max(0, y), min(W, x + w), min(H, y + h)
    if x1 <= x0 or y1 <= y0 or op <= 0: return
    s = np.s_[y0 - y:y1 - y, x0 - x:x1 - x]
    d = img[y0:y1, x0:x1]
    d *= 1 - al[s] * op
    d += rgb[s] * op


def zoom(rgb, al, s):
    if abs(s - 1) < 0.004: return rgb, al
    need_image()
    h, w = al.shape[:2]
    n = (max(1, int(w * s)), max(1, int(h * s)))
    q = np.concatenate([rgb, al * 255], 2).clip(0, 255).astype(np.uint8)
    q = np.asarray(Image.fromarray(q, "RGBA").resize(n, Image.BILINEAR), np.float32)
    return q[..., :3], q[..., 3:] / 255


CAP_KEYS = {"t", "text", "style", "y", "x", "size", "color", "times", "anim"}
OVER_KEYS = {"kind", "t", "at", "to", "size", "color", "width", "text", "value", "picture", "grow", "round", "opacity", "text_color", "style"}


OVER_KINDS = ("box", "circle", "line", "arrow", "bar", "text", "count", "picture", "bubble", "prompt")


def plain(s):
    """The fonts hold no emoji: leave them out rather than draw empty boxes."""
    return "".join(ch for ch in s if ord(ch) < 0x2600 or 0x2C00 <= ord(ch) < 0xD800).strip()


@lru_cache(128)
def comment(text, colour, W, size):
    need_image()
    """A comment as it looks on a phone: a white pill, a round face, the words."""
    k = 2
    f = font("plain", size * k, hindi(text))
    av = int(size * 1.35 * k)
    pad = int(size * 0.42 * k)
    w, h = int(f.getlength(text)) + av + pad * 3, av + pad * 2 - int(size * 0.2 * k)
    m = int(14 * k * W / 1080) + 2
    im = Image.new("RGBA", (w + 2 * m, h + 2 * m), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle([m, m + m // 2, m + w, m + h + m // 2], h // 2, fill=(0, 0, 0, 70))
    d.rounded_rectangle([m, m, m + w, m + h], h // 2, fill=(255, 255, 255, 248))
    x, y = m + pad // 2 + 2, m + (h - av) // 2
    d.ellipse([x, y, x + av, y + av], fill=ink(colour) + (255,))
    d.ellipse([x + av * 0.34, y + av * 0.18, x + av * 0.66, y + av * 0.50], fill=(255, 255, 255, 255))
    d.chord([x + av * 0.22, y + av * 0.54, x + av * 0.78, y + av * 1.00], 180, 360, fill=(255, 255, 255, 255))
    d.text((x + av + pad, m + h / 2), text, font=f, fill=(24, 24, 28, 255), anchor="lm")
    im = im.resize((im.width // k, im.height // k), Image.LANCZOS)
    q = np.asarray(im, np.float32)
    al = q[..., 3:] / 255
    return q[..., :3] * al, al


@lru_cache(128)
def typed(shown, full, W):
    need_image()
    """A message box with the words typed so far and the send button."""
    k = 2
    u = W / 1080 * k
    f = font("bold", 62 * u, hindi(full))
    w, h = int(max(560 * u, f.getlength(full) + 250 * u)), int(128 * u)
    w = min(w, int(W * 0.92) * k)
    m = int(16 * u) + 2
    im = Image.new("RGBA", (w + 2 * m, h + 2 * m), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle([m, m + m // 2, m + w, m + h + m // 2], h // 2, fill=(0, 0, 0, 80))
    d.rounded_rectangle([m, m, m + w, m + h], h // 2, fill=(255, 255, 255, 255), outline=(240, 170, 40, 255), width=int(5 * u))
    d.text((m + 52 * u, m + h / 2), shown, font=f, fill=(16, 16, 20, 255), anchor="lm")
    r = h * 0.36
    cx, cy = m + w - h / 2, m + h / 2
    d.ellipse([cx - r, cy - r, cx + r, cy + r], fill=(52, 120, 246, 255))
    t = max(3, int(9 * u))
    d.line([(cx, cy + r * 0.52), (cx, cy - r * 0.46)], fill=(255, 255, 255, 255), width=t)
    d.line([(cx - r * 0.42, cy - r * 0.06), (cx, cy - r * 0.50), (cx + r * 0.42, cy - r * 0.06)], fill=(255, 255, 255, 255), width=t, joint="curve")
    im = im.resize((im.width // k, im.height // k), Image.LANCZOS)
    q = np.asarray(im, np.float32)
    al = q[..., 3:] / 255
    return q[..., :3] * al, al


def words(f, q):
    """Checks captions, titles and overlays so that a typing mistake shows before the render, not after it."""
    end = q["frames"] / q["fps"]
    for key, allowed in (("captions", CAP_KEYS), ("titles", CAP_KEYS), ("overlay", OVER_KEYS)):
        for i, c in enumerate(f.get(key, [])):
            at = f"{key}[{i}]"
            bad = set(c) - allowed
            if bad: die(f"{at}: unknown {', '.join(sorted(bad))}. Allowed: {', '.join(sorted(allowed))}")
            t = c.get("t")
            if not (isinstance(t, list) and len(t) == 2 and t[0] < t[1]): die(f"{at}: \"t\" is [from, till] in seconds")
            if t[0] > end: die(f"{at}: starts at {t[0]} s, after the film ends ({end:.2f} s)")
            if c.get("style", "normal") not in STYLES: die(f"{at}: style is one of {', '.join(STYLES)}")
            if key == "overlay" and c.get("kind") not in OVER_KINDS: die(f"{at}: kind is one of {', '.join(OVER_KINDS)}")
            if key == "overlay" and c.get("kind") in ("bubble", "prompt") and not c.get("text"): die(f"{at}: a {c['kind']} needs \"text\"")
            if key != "overlay" and "text" not in c: die(f"{at}: needs \"text\"")


@lru_cache(512)
def layout(raw, W, H):
    """Places every word of a caption. Returns [(word, start second, x, y, face, size, colour, glow)], last second."""
    c = json.loads(raw)
    k = min(W, H) / 1080
    st = STYLES[c.get("style", "normal")]
    base = c.get("size", st[1]) * k
    room = W * (0.86 if c.get("style") == "build" else 0.80 if W <= H else 0.72)
    t0, t1 = c["t"]
    lines, mark, n = [], False, 0
    for part in c["text"].split(" / "):
        ln = []
        for w in part.split():
            a, b = w.startswith("*"), w.rstrip(".,!?…।").endswith("*") and len(w.strip("*.,!?…।")) > 0 and "*" in w[1:]
            on = mark or a
            if a: mark = True
            s = w.replace("*", "")
            if s: ln.append((s, on)); n += 1
            if b: mark = False
        if ln: lines.append(ln)
    build = c.get("style") == "build"
    size = lambda on, z: z * (st[4] / st[1] if on else 1)
    if build:
        # the first " / " part is the small line; the rest are big, and marked words keep the size of their line
        small = {id(w) for w in lines[0]} if len(lines) > 1 else set()
        big = st[4] / st[1]
        out, cur = [], []
        for i, ln in enumerate(lines):
            cur = []
            z1 = base * (1 if i == 0 and small else big)
            for w in ln:
                if cur and sum(font(st[0], z1, hindi(s)).getlength(s) for s, _ in cur + [w]) + len(cur) * z1 * 0.30 > room * 1.22: out.append((cur, z1)); cur = []
                cur.append(w)
            if cur: out.append((cur, z1))
        times, n_ = c.get("times"), sum(len(l) for l, _ in out)
        if times and len(times) != n_: die(f"caption \"{c['text']}\": {len(times)} times for {n_} words")
        res, i, done = [], 0, 0
        chars = sum(len(s) + 1 for l, _ in out for s, _ in l)
        y = c.get("y", 0.085) * H
        for l, z1 in out:
            wide = sum(font(st[0], z1, hindi(s)).getlength(s) for s, _ in l) + (len(l) - 1) * z1 * 0.30
            fit = min(1., room / wide)
            z1, wide = z1 * fit, wide * fit
            x = c.get("x", 0.5) * W - wide / 2
            y += z1 * (1.30 if any(hindi(s) for s, _ in l) else 1.18)
            for s, on in l:
                t = times[i] if times else t0 + min(t1 - t0, 0.060 * chars + 0.25) * done / chars
                res.append((s, t, x, y - z1 * 0.26, st[0], z1, st[3] if on else c.get("color", st[2]), "box:" + c.get("bar", BAR) if on else None))
                x += font(st[0], z1, hindi(s)).getlength(s) + z1 * 0.30
                i += 1
                done += len(s) + 1
        return res, t1
    width = lambda ln, z: sum(font(st[0], size(on, z), hindi(s)).getlength(s) for s, on in ln) + (len(ln) - 1) * z * 0.30
    # break lines that are too long, shrink a single word that still doesn't fit
    out = []
    for ln in lines:
        cur = []
        for w in ln:
            if cur and width(cur + [w], base) > room: out.append(cur); cur = []
            cur.append(w)
        if cur: out.append(cur)
    z = base * min([1.] + [room / width(l, base) for l in out])
    lh = [max(size(on, z) for _, on in l) * (1.30 if any(hindi(s) for s, _ in l) else 1.16) for l in out]
    cx, y = c.get("x", 0.5) * W, c.get("y", 0.67 if H > W else 0.84 if H < W else 0.80) * H - sum(lh) / 2
    times = c.get("times")
    if times and len(times) != n: die(f"caption \"{c['text']}\": {len(times)} times for {n} words")
    res, i = [], 0
    chars = sum(len(s) + 1 for l in out for s, _ in l)
    done = 0
    for l, h in zip(out, lh):
        x = cx - width(l, z) / 2
        y += h
        for s, on in l:
            fz = size(on, z)
            t = times[i] if times else t0 + (min(t1 - t0, 0.075 * chars + 0.2) * done / chars if c.get("anim", "words") == "words" else 0)
            res.append((s, t, x, y - h * 0.22, st[0], fz, c.get("color", st[2]) if not on else st[3], st[5]))
            x += font(st[0], fz, hindi(s)).getlength(s) + z * 0.30
            i += 1
            done += len(s) + 1
    return res, t1


def ease(x): x = min(1., max(0., x)); return 1 - (1 - x) ** 3


def draw_text(img, raw, t):
    H, W = img.shape[:2]
    k = min(W, H) / 1080
    ws, end = layout(raw, W, H)
    out = min(1., max(0., (end - t) / 0.12))
    for s, t0, x, y, face, size, col, glow in ws:
        if t < t0 - 1e-6: continue
        a = ease((t - t0) / 0.16)
        if glow and glow.startswith("box:"):
            rgb, al, wide = brush(s, face, size, glow[4:])
            shown = max(2, int(al.shape[1] * ease((t - t0) / 0.2)))
            paste(img, rgb[:, :shown], al[:, :shown], x - size * 0.14, y - size * 0.86, out)
            glow = None
        rgb, al, adv, pad, bl = word_picture(s, face, size, col, glow, k)
        z = 1 + 0.16 * (1 - a)
        rgb, al = zoom(rgb, al, z)
        paste(img, rgb, al, x + adv / 2 - (pad + adv / 2) * z, y - bl * z + 12 * k * (1 - a), min(1., a * 1.4) * out)


@lru_cache(256)
def brush(s, face, size, color):
    need_image()
    """The painted bar behind a key word: a rough-edged stroke, the same every time for the same word."""
    wide = int(font(face, size, hindi(s)).getlength(s) + size * 0.28)
    high = int(size * 1.12)
    rnd = [((ord(ch) * 7919 + i * 104729) % 997) / 997 for i, ch in enumerate((s * 12)[:40])]
    m = Image.new("L", (wide * 2, high * 2), 0)
    pts = [(2 * wide * i / 9, 2 * high * (0.06 + 0.10 * rnd[i])) for i in range(10)]
    pts += [(2 * wide * i / 9, 2 * high * (0.86 + 0.12 * rnd[i + 10])) for i in range(9, -1, -1)]
    ImageDraw.Draw(m).polygon(pts, fill=255)
    al = np.asarray(m.resize((wide, high), Image.LANCZOS), np.float32)[..., None] / 255 * 0.94
    return np.array(ink(color), np.float32) * al, al, wide


def paper_pictures(f, dr):
    need_image()
    """The words printed on things in a paper film, as pictures the engine can lay on a surface."""
    texts = {p["text"] for s in f.get("shots", []) for p in s.get("props", []) if isinstance(p, dict) and p.get("text")}
    for text in texts:
        h = 0xcbf29ce484222325
        for b in str(text).encode("utf-8"): h = ((h ^ b) * 0x100000001b3) & 0xffffffffffffffff
        dst = os.path.join(dr, "out", "paper", f"{h:016x}.pgm")
        if os.path.exists(dst): continue
        os.makedirs(os.path.dirname(dst), exist_ok=True)
        fnt = font("bold", 96, hindi(str(text)))
        a, b_, c, d = fnt.getbbox(str(text))
        w, ht = max(8, c - a + 28), 140
        im = Image.new("L", (w, ht), 0)
        ImageDraw.Draw(im).text((w / 2, ht / 2), str(text), font=fnt, fill=255, anchor="mm")
        with open(dst, "wb") as o: o.write(b"P5\n%d %d\n255\n" % (w, ht)); o.write(im.tobytes())


@lru_cache(64)
def picture_file(p, w):
    need_image()
    im = Image.open(p).convert("RGBA")
    im = im.resize((max(1, w), max(1, round(im.height * w / im.width))), Image.LANCZOS)
    q = np.asarray(im, np.float32)
    al = q[..., 3:] / 255
    return q[..., :3] * al, al


def draw_over(img, o, t, dr):
    """Flat graphics for explainers. Positions 0..1 of the picture, sizes in parts of its shorter side."""
    need_image()
    H, W = img.shape[:2]
    m = min(W, H)
    t0, t1 = o["t"]
    g = ease((t - t0) / max(1e-3, o.get("grow", 0.35)))
    op = min(1., (t1 - t) / 0.15) * o.get("opacity", 1.)
    kind = o["kind"]
    P = lambda q: (q[0] * W, q[1] * H)
    x, y = P(o.get("at", [0.5, 0.5]))
    col = ink(o.get("color", "#ffc45c"))
    if kind == "bubble":
        rgb, al = comment(plain(o["text"]), o.get("color", "#e8962e"), W, int(o.get("size", 44) * m / 1080))
        pop = 0.55 + 0.45 * g + 0.10 * math.sin(math.pi * g)
        rgb, al = zoom(rgb, al, pop)
        # keep the whole pill inside the picture
        px = min(max(x - al.shape[1] / 2, 4), W - al.shape[1] - 4)
        return paste(img, rgb, al, px, y - al.shape[0] / 2 + 8 * (1 - g), op * min(1., g * 2))
    if kind == "prompt":
        full = plain(o["text"])
        n = int(len(full) * min(1., max(0., (t - t0 - 0.15) / max(0.3, 0.07 * len(full)))) + 0.999)
        rgb, al = typed(full[:n], full, W)
        rgb, al = zoom(rgb, al, 0.8 + 0.2 * g)
        return paste(img, rgb, al, x - al.shape[1] / 2, y - al.shape[0] / 2, op * min(1., g * 2))
    if kind in ("text", "count"):
        s = o.get("text", "")
        if kind == "count": v = o.get("value", [0, 100]); n = v[0] + (v[1] - v[0]) * g; s = (s or "{}").replace("{}", f"{n:,.0f}" if float(v[1]).is_integer() else f"{n:,.1f}")
        draw_text(img, json.dumps({"t": [t0, t1], "text": s, "x": o.get("at", [0.5, 0.5])[0], "y": o.get("at", [0.5, 0.5])[1], "size": (o.get("size", 0.07) if not isinstance(o.get("size"), list) else 0.07) * 1080, "style": o.get("style", "normal"), "anim": "all", **({"color": o["color"]} if "color" in o else {})}), t if kind == "text" else max(t, t0 + 0.2))
        return
    if kind == "picture":
        rgb, al = picture_file(os.path.join(dr, o["picture"]), int(o.get("size", 0.4) * m))
        rgb, al = zoom(rgb, al, 0.85 + 0.15 * g)
        return paste(img, rgb, al, x - al.shape[1] / 2, y - al.shape[0] / 2, op * g)
    wd = o.get("width", 0.008) * m
    ax, ay = P(o["to"]) if "to" in o else (x, y)
    sz = o.get("size", 0.2)
    sx, sy = (sz if isinstance(sz, list) else [sz, sz])
    sx, sy = sx * m, sy * m
    if kind in ("line", "arrow"): x1, y1 = x + (ax - x) * g, y + (ay - y) * g; box = [min(x, x1), min(y, y1), max(x, x1), max(y, y1)]; pad = wd * 5 + 4
    elif kind == "bar": v = o.get("value", 1.) * g; box = [x - sx / 2, y - sy / 2, x + sx / 2, y + sy / 2]; pad = 4
    else: s = 0.6 + 0.4 * g; box = [x - sx * s / 2, y - sy * s / 2, x + sx * s / 2, y + sy * s / 2]; pad = 4
    x0, y0 = int(max(0, box[0] - pad)), int(max(0, box[1] - pad))
    X, Y = int(min(W, box[2] + pad)), int(min(H, box[3] + pad))
    if X <= x0 or Y <= y0: return
    S = 3
    mk = Image.new("L", ((X - x0) * S, (Y - y0) * S), 0)
    d = ImageDraw.Draw(mk)
    q = lambda a, b: ((a - x0) * S, (b - y0) * S)
    if kind in ("line", "arrow"):
        d.line([q(x, y), q(x1, y1)], fill=255, width=max(1, int(wd * S)))
        for a, b in ((x, y), (x1, y1)): u, v = q(a, b); r = wd * S / 2; d.ellipse([u - r, v - r, u + r, v + r], fill=255)
        if kind == "arrow":
            an = math.atan2(ay - y, ax - x)
            for s in (-0.55, 0.55): d.line([q(x1, y1), q(x1 - math.cos(an + s) * wd * 4.2, y1 - math.sin(an + s) * wd * 4.2)], fill=255, width=max(1, int(wd * S)))
    elif kind == "circle": d.ellipse([*q(box[0], box[1]), *q(box[2], box[3])], fill=255)
    else:
        r = o.get("round", 0.02) * m * S
        if kind == "bar":
            d.rounded_rectangle([*q(box[0], box[1]), *q(box[2], box[3])], r, fill=70)
            if sx >= sy: box[2] = box[0] + sx * v
            else: box[1] = box[3] - sy * v
        if box[2] - box[0] > 1 and box[3] - box[1] > 1: d.rounded_rectangle([*q(box[0], box[1]), *q(box[2], box[3])], min(r, (box[2] - box[0]) * S / 2, (box[3] - box[1]) * S / 2), fill=255)
    al = np.asarray(mk.resize((X - x0, Y - y0), Image.BOX), np.float32)[..., None] / 255
    paste(img, np.array(col, np.float32) * al, al, x0, y0, op * min(1., g * 2))
    if o.get("text"): draw_text(img, json.dumps({"t": [t0, t1], "text": o["text"], "x": o["at"][0], "y": o["at"][1], "size": 46, "style": o.get("style", "normal"), "anim": "all", **({"color": o["text_color"]} if "text_color" in o else {})}), t)


def active(f, a, b): return {k: [c for c in f.get(k, []) if c["t"][0] < b and c["t"][1] > a] for k in ("overlay", "titles", "captions")}


def dress(raw, w, h, t, f, dr):
    """Adds overlays, titles and captions to one frame of bytes."""
    on = active(f, t, t + 1e-6)
    if not any(on.values()): return raw
    need_image()
    img = np.frombuffer(raw, np.uint8).reshape(h, w, 3).astype(np.float32)
    for o in on["overlay"]: draw_over(img, o, t, dr)
    for c in on["titles"]: draw_text(img, json.dumps({"y": 0.24, "style": "big", "anim": "all", **c}), t)
    for c in on["captions"]: draw_text(img, json.dumps({**f.get("caption_style", {}), **c}), t)
    return (img + 0.5).clip(0, 255).astype(np.uint8).tobytes()


# ---------------------------------------------------------------- pictures used by the 3D scene
def pictures(path):
    """Makes the PGM files that `picture` surfaces read: from a PNG/JPG, or from text (signs, screens, book covers)."""
    dr = os.path.dirname(os.path.abspath(path))
    try: f = json.loads(strip_comments(open(path, encoding="utf-8").read()))
    except (ValueError, OSError): return  # the engine explains what is wrong with the file
    if f.get("stage") == "paper": return paper_pictures(f, dr)
    for name, d in (f.get("images") or {}).items():
        dst = os.path.join(dr, name)
        tag = dst + ".from"
        src = d.get("from")
        sig = json.dumps(d, sort_keys=True) + (str(os.path.getmtime(os.path.join(dr, src))) if src else "")
        if os.path.exists(dst) and os.path.exists(tag) and open(tag, encoding="utf-8").read() == sig: continue
        need_image()
        w, h = d.get("size", [512, 256])
        if src: im = Image.open(os.path.join(dr, src)).convert("L").resize((w, h), Image.LANCZOS)
        else:
            im = Image.new("L", (w, h), 0)
            dw = ImageDraw.Draw(im)
            ls = str(d["text"]).split("/")
            z = h / len(ls) * 0.80
            fnt = lambda z, s: font(d.get("font", "bold"), z, hindi(s))
            z *= min(1., min(w * 0.90 / max(1, fnt(z, s.strip()).getlength(s.strip())) for s in ls))
            for i, s in enumerate(ls): dw.text((w / 2, h * (i + 0.5) / len(ls)), s.strip(), font=fnt(z, s), fill=255, anchor="mm")
        with open(dst, "wb") as o: o.write(b"P5\n%d %d\n255\n" % (w, h)); o.write(im.tobytes())
        open(tag, "w", encoding="utf-8").write(sig)


def strip_comments(s):
    out, i, q = [], 0, False
    while i < len(s):
        c = s[i]
        if q:
            out.append(c)
            if c == "\\": i += 1; out.append(s[i])
            elif c == '"': q = False
        elif c == '"': q = True; out.append(c)
        elif s.startswith("//", i):
            while i < len(s) and s[i] != "\n": i += 1
            continue
        elif c in "]}":
            j = len(out) - 1
            while j >= 0 and out[j].isspace(): j -= 1
            if j >= 0 and out[j] == ",": out.pop(j)
            out.append(c)
        else: out.append(c)
        i += 1
    return "".join(out)


# ---------------------------------------------------------------- frames
def frames(q, a, b, step=1, size=None, hold=1):
    need_image()
    """Yields finished frames as bytes. `hold` 2 draws every second picture and shows it twice; text still moves on every frame."""
    w, h = size or q["size"]
    p = subprocess.Popen([BIN, q["path"], "frames", str(a), str(b), str(step * hold)] + ([f"{w}x{h}"] if size else []), stdout=subprocess.PIPE)
    for fr in range(a, b, step * hold):
        raw = p.stdout.read(w * h * 3)
        if len(raw) < w * h * 3: p.wait(); die(f"the engine stopped at frame {fr}")
        for g in range(fr, min(b, fr + step * hold), step):
            yield g, dress(raw, w, h, g / q["fps"], q["film"], q["dir"])
    p.wait()


def even(x): return max(16, int(round(x / 2)) * 2)


def small(q, short):
    w, h = q["size"]
    k = short / min(w, h)
    return even(w * k), even(h * k)


def grid(pics, labels, cols, path):
    need_image()
    w, h = pics[0].size
    rows = (len(pics) + cols - 1) // cols
    W = Image.new("RGB", (cols * (w + 6) + 6, rows * (h + 28) + 6), (18, 18, 20))
    d = ImageDraw.Draw(W)
    f = font("plain", 17)
    for i, (p, l) in enumerate(zip(pics, labels)):
        x, y = 6 + (i % cols) * (w + 6), 6 + (i // cols) * (h + 28)
        W.paste(p, (x, y))
        d.text((x + 3, y + h + 2), l, font=f, fill=(220, 220, 220))
    W.save(path, quality=88)
    print(path)


def one(q, fr, size=None):
    need_image()
    w, h = size or q["size"]
    return Image.frombytes("RGB", (w, h), next(iter(frames(q, fr, fr + 1, 1, size)))[1])


X264 = ["-c:v", "libx264", "-pix_fmt", "yuv420p", "-vf", "scale=in_range=pc:out_range=tv:out_color_matrix=bt709", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv"]


def parse_only(spec, q):
    """Parses comma-separated shot ids, 1-based shot indices, or start-end frame ranges (exclusive end)."""
    out = []
    shots = q["shots"]
    by_id = {s[2]: (s[0], min(s[1], q["frames"])) for s in shots}
    for raw in spec.split(","):
        tok = raw.strip()
        if not tok: die(f"--only: empty token in {spec!r}")
        if tok in by_id:
            out.append(by_id[tok])
        elif tok.isdigit():
            idx = int(tok)
            if not (1 <= idx <= len(shots)): die(f"--only: shot number out of range: {tok} (1..{len(shots)})")
            s = shots[idx - 1]
            out.append((s[0], min(s[1], q["frames"])))
        elif "-" in tok:
            parts = tok.split("-")
            if len(parts) != 2 or not (parts[0].isdigit() and parts[1].isdigit()):
                die(f"--only: invalid frame range: {tok}")
            a, b = int(parts[0]), int(parts[1])
            if a >= b or a >= q["frames"]: die(f"--only: frame range out of bounds: {tok} (0..{q['frames']})")
            out.append((a, min(b, q["frames"])))
        else:
            die(f"--only: unknown shot or invalid range: {tok}")
    return out


def film(q, out, size=None, step=1, quality=("-crf", "17", "-preset", "medium"), part=None, only=None, dry=False, list_parts=None):
    speed = os.environ.get("REEL_SPEED", "0")
    hold = 2 if speed in ("2", "3") else 1
    """Renders pieces of at most two seconds, cut at the shots, keyed by all that shapes them. Only what changed is drawn again."""
    f = q["film"]
    w, h = size or q["size"]
    fps = q["fps"] / step
    work = os.path.join(q["dir"], "out", "pieces")
    if not dry and not list_parts: os.makedirs(work, exist_ok=True)
    common = {k: v for k, v in f.items() if k in ("stage", "lively", "poses", "people", "size", "render", "fps", "look", "materials", "models", "sharp", "fast", "images", "caption_style")}
    eng = hashlib.sha256(open(BIN, "rb").read()).hexdigest()
    cue = {k: hashlib.sha256(open(os.path.join(q["dir"], v), "rb").read()).hexdigest() for k, v in f.get("cues", {}).items()}
    todo = []
    n = max(step, int(q["fps"] * 2) // step * step)
    for i, (a, b, _) in enumerate(q["shots"]):
        b = min(b, q["frames"])
        shot = f["shots"][i]
        who = {c["who"]: f["cast"][c["who"]] for c in shot.get("cast", []) if isinstance(c, dict) and "who" in c}
        pl = f.get("places", {})
        pl = pl.get(shot["place"]) if "place" in shot else next(iter(pl.values()), None)
        a0 = -(-a // step) * step
        for s in range(a0, b, n):
            e = min(b, s + n)
            key = hashlib.sha256(json.dumps([eng, speed, common, shot, a, who, pl, cue, w, h, step, quality, s, e, active(f, s / q["fps"], e / q["fps"])], sort_keys=True).encode()).hexdigest()[:20]
            todo.append((s, e, os.path.join(work, key + ".mp4"), shot.get("id", str(i + 1))))
    last = f["shots"] and q["shots"][-1][1]
    if q["frames"] > last: todo.append((last, q["frames"], os.path.join(work, hashlib.sha256(json.dumps([eng, speed, f, w, h, step, quality], sort_keys=True).encode()).hexdigest()[:20] + ".mp4"), "tail"))
    miss_all = [(j, t) for j, t in enumerate(todo) if not os.path.exists(t[2])]
    if only:
        ranges = parse_only(only, q)
        miss_all = [(j, t) for j, t in miss_all if any(t[0] < ob and t[1] > oa for oa, ob in ranges)]
    if list_parts:
        if ":" not in list_parts: die("--plan expects N:OUT.json")
        m_str, out_path = list_parts.split(":", 1)
        try: m = int(m_str)
        except ValueError: die(f"--plan: invalid shard count {m_str!r}")
        if m < 1: die(f"--plan: shard count must be >= 1, got {m}")
        parts = sorted({(j % m) + 1 for j, _ in miss_all})
        parent = os.path.dirname(os.path.abspath(out_path))
        if parent: os.makedirs(parent, exist_ok=True)
        with open(out_path, "w", encoding="utf-8") as o:
            json.dump({"total": len(todo), "miss": len(miss_all), "parts": parts}, o)
        print(f"{len(todo)} pieces, {len(miss_all)} to draw across {len(parts)} parts -> {out_path}", flush=True)
        return False
    if part:
        i, m = map(int, part.split("/"))
        miss = [t for j, t in miss_all if j % m == i - 1]
    else:
        miss = [t for _, t in miss_all]
    total = sum(len(range(s, e, step)) for s, e, _, _ in miss)
    print(f"{len(todo)} pieces, {len(miss)} to draw ({total} frames at {w}x{h})", flush=True)
    if dry:
        for s, e, p, sid in miss:
            print(f"  piece {s:04d}-{e:04d}  shot={sid}  file={os.path.basename(p)}")
        return False
    t0, done = time.time(), 0
    for s, e, p, _ in miss:
        tmp = p + f".{os.getpid()}.tmp.mp4"
        ff = subprocess.Popen(["ffmpeg", "-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{w}x{h}", "-r", f"{fps:g}", "-i", "-", *X264, *quality, "-video_track_timescale", "90000", tmp], stdin=subprocess.PIPE)
        for _, raw in frames(q, s, e, step, size, hold): ff.stdin.write(raw); done += 1
        ff.stdin.close()
        if ff.wait(): die("ffmpeg could not write " + tmp)
        os.replace(tmp, p)
        d = (time.time() - t0) / max(1, done)
        print(f"  frame {e}/{q['frames']}  {d:.2f} s a frame, about {d * (total - done) / 60:.1f} min left", flush=True)
    if part:
        print("part done; run every part, then `render` once more without --part")
        return False
    if only:
        rem = sum(1 for _, _, p, _ in todo if not os.path.exists(p))
        if rem:
            print(f"only done; {rem} pieces still missing (skipping concat)", flush=True)
            return False
    lst = os.path.join(work, f"list{os.getpid()}.txt")
    with open(lst, "w") as o: o.writelines(f"file '{os.path.basename(p)}'\n" for _, _, p, _ in todo)
    length = q["frames"] / q["fps"]
    au = f.get("audio") or []
    au = [{"file": au}] if isinstance(au, str) else au
    if f.get("sound"):
        import sound
        try:
            track, facts = sound.make(q)
            if track:
                au = au + [{"file": os.path.abspath(track)}]
                l = sound.levels(track)
                print(f"sound: music {facts['music']}, {facts['effects']} effects, peak {l['peak_db']:.1f} dB, average {l['average_db']:.1f} dB, {l['clipped']} clipped samples")
        except RuntimeError as e: print(f"NOTE: no sound was added. {e}")
    cmd = ["ffmpeg", "-v", "error", "-y", "-f", "concat", "-safe", "0", "-i", lst]
    for a in au: cmd += ["-i", os.path.join(q["dir"], a["file"])]
    if au:
        g = "".join(f"[{i + 1}:a]aresample=48000,volume={a.get('gain', 1)},adelay={int(a.get('at', 0) * 1000)}:all=1[a{i}];" for i, a in enumerate(au))
        g += "".join(f"[a{i}]" for i in range(len(au))) + f"amix=inputs={len(au)}:normalize=0,apad,atrim=0:{length:.4f}[a]"
        cmd += ["-filter_complex", g, "-map", "0:v", "-map", "[a]", "-c:a", "aac", "-b:a", "192k"]
    subprocess.run(cmd + ["-c:v", "copy", "-movflags", "+faststart", out], check=True)
    os.remove(lst)
    print(out)
    return True


def look(video, q=None):
    """Jumps, flicker, black and burnt-out frames. Compares every frame with its neighbours inside a shot."""
    need_image()
    pr = subprocess.run(["ffprobe", "-v", "error", "-select_streams", "v", "-count_packets", "-show_entries", "stream=width,height,nb_read_packets,r_frame_rate", "-of", "json", video], stdout=subprocess.PIPE, check=True)
    s = json.loads(pr.stdout)["streams"][0]
    a, b = s["r_frame_rate"].split("/")
    fps = float(a) / float(b)
    w = 160
    h = even(160 * s["height"] / s["width"])
    raw = subprocess.run(["ffmpeg", "-v", "error", "-i", video, "-vf", f"scale={w}:{h}:flags=area", "-f", "rawvideo", "-pix_fmt", "gray", "-"], stdout=subprocess.PIPE, check=True).stdout
    F = np.frombuffer(raw, np.uint8).reshape(-1, h, w).astype(np.float32)
    k = q["fps"] / fps if q else 1
    cuts = {round(x[0] / k) for x in q["shots"]} if q else set()
    d = np.r_[0, np.abs(np.diff(F, axis=0)).mean((1, 2))]
    m = F.mean((1, 2))
    bad = []
    # a hit jumps on purpose: the flicker test would only report the hit itself (black and white frames are still reported)
    hits = set()
    if q:
        for (start, _, _), shot in zip(q["shots"], q["film"]["shots"]):
            for h in shot.get("impact", []):
                c = start + int(h["t"] * q["fps"] + 0.5)
                hits |= {round(f / k) for f in range(c - 4, c + 19)}
    for i in range(1, len(F)):
        if i in cuts or i in hits: continue
        near = [d[j] for j in range(max(1, i - 4), min(len(F), i + 5)) if j != i and j not in cuts]
        md = float(np.median(near)) if near else 0
        if d[i] > 1.5 and d[i] > 3.2 * md + 0.6: bad.append((i, f"the picture jumps ({d[i]:.1f} against {md:.1f} around it)"))
        if 1 < i < len(F) - 1 and i + 1 not in cuts and (m[i] - m[i - 1]) * (m[i] - m[i + 1]) > 1.6 ** 2: bad.append((i, "the light flickers for one frame"))
    for i in range(len(F)):
        if m[i] < 3: bad.append((i, "nearly black"))
        if (F[i] > 250).mean() > 0.45: bad.append((i, "nearly half of it is pure white"))
    shown = []
    for i, t in sorted(bad):
        if shown and shown[-1][1] == t and i - shown[-1][2] <= 2: shown[-1][2] = i; continue
        shown.append([i, t, i])
    for i, t, j in shown: print(f"LOOK: frame {i}{'' if i == j else f' to {j}'} ({i / fps:.2f} s): {t}")
    print(f"{len(F)} frames at {fps:g} a second, {s['width']}x{s['height']}. {'Nothing suspicious.' if not shown else f'{len(shown)} places to look at.'}")


def covered(q):
    need_image()
    """Captions and titles that lie over a face or a sign. Needs the engine's idea of where those are."""
    f, fps, (W, H) = q["film"], q["fps"], q["size"]
    if not (f.get("captions") or f.get("titles")): return []
    r = reel(q["path"], "boxes", stdout=subprocess.PIPE)
    if r.returncode: return []
    found = {}
    for fr, shot, kind, x, y, hw, hh in json.loads(r.stdout):
        t = fr / fps
        on = active(f, t, t + 1e-6)
        texts = [{"y": 0.24, "style": "big", "anim": "all", **c} for c in on["titles"]] + [{**f.get("caption_style", {}), **c} for c in on["captions"]]
        for c in texts:
            k = min(W, H) / 1080
            for s, t0, wx, wy, face, size, col, glow in layout(json.dumps(c), W, H)[0]:
                if t < t0: continue
                wid = font(face, size, hindi(s)).getlength(s)
                # the word's box against the middle of the face: a brush at the chin or hair is fine
                ox = min(wx + wid, (x + hw * 0.8) * W) - max(wx, (x - hw * 0.8) * W)
                oy = min(wy + size * 0.2, (y + hh * 0.8) * H) - max(wy - size * 0.8, (y - hh * 0.8) * H)
                if ox > max(6, hw * W * 0.25) and oy > max(6, hh * H * 0.25):
                    key = (shot, c["text"], kind)
                    found.setdefault(key, [t, t])[1] = t
    out = []
    for (shot, text, kind), (a, b) in found.items():
        n = q["shots"][shot][2]
        what = "a face" if kind == "face" else "a sign with writing"
        out.append(f"LOOK: shot {shot + 1}{' \"' + n + '\"' if n else ''}: the text \"{text}\" covers {what} at {a:.1f} s. Move it with \"y\" (0 top, 1 bottom), or if meant, give the shot \"ok\": [\"caption\"]")
    return out


def faces_lit(q):
    need_image()
    """Faces too dark to read or burnt out white, judged on a small picture from the middle of each shot."""
    r = reel(q["path"], "boxes", stdout=subprocess.PIPE)
    if r.returncode: return []
    found = {}
    for fr, shot, kind, x, y, hw, hh in json.loads(r.stdout):
        if kind == "face": found.setdefault(shot, {}).setdefault(fr, []).append((x, y, hw, hh))
    out, sz = [], small(q, 270)
    for shot, frames_ in sorted(found.items()):
        s = q["film"]["shots"][shot]
        if "dark" in s.get("ok", []) or "noface" in s.get("ok", []): continue
        a, b, n = q["shots"][shot]
        fr = min(frames_, key=lambda f: abs(f - (a + b) // 2))
        im = one(q, fr, sz).convert("L")
        for x, y, hw, hh in frames_[fr]:
            if 2 * hh * min(1.0, sz[1] / sz[0]) < 0.045: continue  # a far figure may well be a silhouette
            box = (int((x - hw * 0.6) * sz[0]), int((y - hh * 0.6) * sz[1]), int((x + hw * 0.6) * sz[0]), int((y + hh * 0.6) * sz[1]))
            box = (max(0, box[0]), max(0, box[1]), min(sz[0], box[2]), min(sz[1], box[3]))
            if box[2] - box[0] < 4 or box[3] - box[1] < 4: continue
            hist = im.crop(box).histogram()
            total = sum(hist)
            mean = sum(i * c for i, c in enumerate(hist)) / total
            name = f"shot {shot + 1}{' \"' + n + '\"' if n else ''}"
            if mean < 28: out.append(f"LOOK: {name}: a face is too dark to read at {fr / q['fps']:.1f} s. Raise \"exposure\", add a rig or light on it, or if meant give the shot \"ok\": [\"dark\"]")
            elif sum(hist[235:]) / total > 0.5: out.append(f"LOOK: {name}: a face is blown out white at {fr / q['fps']:.1f} s. Lower \"exposure\" or the light's power")
    return sorted(set(out))


def hits_look(q):
    need_image()
    """For films with "impact": draws the pictures round every hit (and other flashes) small and looks at them:
    flat grey, nearly white, a screen full of strong red, and more than 3 bright flashes within a second."""
    fps, shots = q["fps"], q["film"]["shots"]
    if not any(x.get("impact") for x in shots): return []
    marks = []
    for (s, e, n), shot in zip(q["shots"], shots):
        at = [h["t"] for h in shot.get("impact", [])]
        for x in shot.get("fx", []):
            if x.get("kind") in ("flash", "lightning"): at += x["t"] if isinstance(x["t"], list) else [x["t"]]
        marks += [(s + int(t * fps + 0.5), s, e) for t in at]
    need = sorted({f for c, s, e in marks for f in range(c - 4, c + 14) if s <= f < e})
    sz, light, out, told = small(q, 180), {}, [], set()
    runs = []
    for f in need:
        if runs and f == runs[-1][1]: runs[-1][1] = f + 1
        else: runs.append([f, f + 1])
    for a, b in runs:
        for f, raw in frames(q, a, b, 1, sz):
            im = np.frombuffer(raw, np.uint8).reshape(sz[1], sz[0], 3).astype(np.float32) / 255
            y = im @ np.array([0.3, 0.59, 0.11], np.float32)
            light[f] = float(y.mean())
            red = float(((im[..., 0] > 0.7) & (im[..., 1] < 0.25) & (im[..., 2] < 0.25)).mean())
            for bad, why in ((y.std() < 0.07, "is nearly one flat tone"), (y.mean() > 0.80, "is nearly all white"), (red > 0.30, "is mostly strong red")):
                shot = next(i for i, (s, e, n) in enumerate(q["shots"]) if s <= f < e)
                if bad and (shot, why) not in told:
                    told.add((shot, why))
                    out.append(f"shot {shot + 1}: the picture at {f / fps:.2f} s {why}. Fighters must stay readable: change the style, colours or light")
    # a flash = the picture jumps brighter by a clear step; it must fall again before it can count twice
    flashes, low, high, up = [], None, None, False
    for f in sorted(light):
        v = light[f]
        if low is None or (f - 1) not in light: low, high, up = v, v, False; continue
        if not up:
            low = min(low, v)
            if v - low > 0.12: flashes.append(f); up, high = True, v
        else:
            high = max(high, v)
            if high - v > 0.12: up, low = False, v
    for i, f in enumerate(flashes):
        n = sum(1 for g in flashes[i:] if g - f < fps)
        if n > 3:
            out.append(f"film: {n} bright flashes within one second from {f / fps:.2f} s. No more than 3: space the hits out, or use styles that do not jump between dark and light")
            break
    return out


def pace(q):
    need_image()
    """Shots and text that go by too fast or drag."""
    out = []
    for i, (a, b, n) in enumerate(q["shots"]):
        sec = (b - a) / q["fps"]
        if sec < 0.7: out.append(f"LOOK: shot {i + 1}: {sec:.1f} s is too short to see. Give it 1 s or more")
        if sec > 14: out.append(f"LOOK: shot {i + 1}: {sec:.1f} s is too long for one shot. Cut it into two or three")
    for c in q["film"].get("captions", []):
        words_ = len(c["text"].replace(" / ", " ").split())
        sec = c["t"][1] - c["t"][0]
        if words_ > 2 and words_ / sec > 5: out.append(f"LOOK: the caption \"{c['text']}\" is on for {sec:.1f} s, too short to read {words_} words. Keep it up {words_ / 3.5:.1f} s or more, or cut words")
    return out


def check_video(out, q):
    # held pictures look like jumps to the flicker test
    if os.environ.get("REEL_SPEED") in ("2", "3"): print("Pictures are held for two frames (--speed faster or turbo), so the flicker check is skipped.")
    else: look(out, q)


def cues(src, fps, out):
    need_image()
    wv = wave.open(src)
    if wv.getsampwidth() != 2: die("needs a 16-bit WAV")
    x = np.frombuffer(wv.readframes(wv.getnframes()), np.int16).astype(np.float32).reshape(-1, wv.getnchannels()).mean(1)
    n = wv.getframerate() / fps
    r = np.array([np.sqrt((x[int(i * n):int((i + 1) * n)] ** 2).mean() + 1e-6) for i in range(int(len(x) / n))])
    top = np.percentile(r, 97) + 1e-6
    v = np.clip((r / top - 0.08) / 0.92, 0, 1) ** 0.7
    json.dump([round(float(z), 3) for z in v], open(out, "w"))
    print(out, len(v), "frames")


def cpu_flags():
    """AVX2 build only where this processor has it (the same test as build.sh)."""
    try: cfg = subprocess.run(["rustc", "--print", "cfg", "-C", "target-cpu=native"], capture_output=True, text=True).stdout
    except OSError: return ""
    return "-C target-cpu=x86-64-v3" if all(f'target_feature="{x}"' in cfg for x in ("avx2", "fma", "bmi2")) else ""


def doctor():
    import shutil
    bad = []
    def say(ok, what, fix=""):
        print(("ok    " if ok else "WRONG ") + what + ("" if ok else ". " + fix))
        if not ok: bad.append(what)
    say(sys.version_info >= (3, 8), f"Python {sys.version.split()[0]}", "Needs 3.8 or newer")
    say(shutil.which("cargo"), "Rust", "Install it from rustup.rs")
    say(shutil.which("ffmpeg"), "ffmpeg", "Install ffmpeg and put it on the PATH")
    say(os.path.exists(os.path.join(FONTS, FACE["hindi"])), "fonts", "The fonts folder is missing: unpack the zip again")
    try:
        import scipy  # noqa: F401
        print("ok    scipy (for sound)")
    except ImportError: print("note  no scipy, so films are silent unless you give a sound file. For sound: python3 -m pip install scipy")
    if not os.path.exists(BIN) and shutil.which("cargo"):
        print("      building the engine, about half a minute ...")
        env = dict(os.environ)
        if "RUSTFLAGS" not in env: env["RUSTFLAGS"] = cpu_flags()
        r = subprocess.run(["cargo", "build", "--release", "--offline", "-p", "reel"], cwd=ROOT, env=env, capture_output=True, text=True)
        if r.returncode: print(r.stderr[-1500:])
    say(os.path.exists(BIN), "engine built", "See the message above")
    if os.path.exists(BIN):
        p = os.path.join(ROOT, "examples", "gaon_subah", "film.json")
        t = time.time(); r = reel(p, "frames", 30, 31, 1, "180x320", capture_output=True); d = time.time() - t
        say(r.returncode == 0 and len(r.stdout) == 180 * 320 * 3, f"test picture in {d:.1f} s", "Built on another computer? Delete target/ and build again. " + r.stderr.decode()[-300:])
    print("Ready." if not bad else f"{len(bad)} to fix.")
    sys.exit(1 if bad else 0)


# ---------------------------------------------------------------- build: one sheet of one character, and what is wrong with it
def character_file(name):
    """(short name, path) of a character or creature file, by name or by path."""
    if name.endswith(".json"):
        if not os.path.exists(name): die(f"no such file: {name}")
        return os.path.basename(name)[:-5], os.path.abspath(name)
    roots = [os.path.abspath("library")] + ([os.environ["REEL_LIBRARY"]] if os.environ.get("REEL_LIBRARY") else []) + [os.path.join(ROOT, "library")]
    found = {}
    for r in roots:
        for kind in ("characters", "creatures"):
            d = os.path.join(r, kind)
            if os.path.isdir(d):
                for f in sorted(os.listdir(d)):
                    if f.endswith(".json"): found.setdefault(f[:-5], os.path.join(d, f))
    if name not in found:
        import difflib
        near = difflib.get_close_matches(name, list(found), 1)
        die(f'there is no character file "{name}".' + (f' Did you mean "{near[0]}"?' if near else "") + " Known: " + ", ".join(sorted(found)))
    return name, found[name]


def build(name, out=None):
    need_image()
    import shutil
    t0 = time.time()
    name, path = character_file(name)
    work = os.path.join(os.path.abspath("build"), name)
    kind = "creatures" if os.path.basename(os.path.dirname(path)) == "creatures" else "characters"
    os.makedirs(os.path.join(work, "library", kind), exist_ok=True)
    shutil.copy(path, os.path.join(work, "library", kind, name + ".json"))
    meta = {}
    if kind == "creatures":
        import re
        m = re.search(r'"size"\s*:\s*([0-9.]+)', open(path).read())
        if m: meta["size"] = m.group(1)
    front = {"frame": "full", "on": "c", "side": 0, "push": 0, "shake": 0, "blur": 0}
    views = [("front", 0, "stand", front), ("side", 0, "stand", dict(front, side=90)), ("back", 0, "stand", dict(front, side=180)), ("face", 0, "stand", dict(front, frame="face"))]
    # three hard poses, seen from a little to the side so what is in front can be told from what is behind
    hard = [("punch", "punch", 50), ("squat", "squat", 35), ("cheer", "cheer", 20)]
    views += [(n, 0, p, dict(front, side=s, dist=1.15 if n in ("cheer", "punch") else 1.0)) for n, p, s in hard]
    if kind == "creatures":
        # an animal is turned itself, so the camera stays put
        ahead = {"from": [0, 0.75, 3.4], "at": [0, 0.5, 0], "fov": 36, "shake": 0, "blur": 0}
        big = float(meta.get("size", 1))
        ahead = dict(ahead, **{"from": [0, 0.75 * big, 5.4 * big], "at": [0, 0.5 * big, 0]})
        views = [(n, f, "stand", ahead) for n, f in (("front", 0), ("side", 90), ("back", 180))] + [("face", 25, "stand", dict(front, frame="close"))] + [(p, f, p, ahead) for p, f in (("sit", 45), ("howl", 90), ("lie", 60))]
    shots = []
    for n, face, pose, cam in views:
        actor = {"who": "c", "at": [0, 0], "face": face}
        actor["pose"] = pose
        if kind == "characters": actor["feel"] = "calm"
        shots.append({"id": n, "len": 1, "place": "studio", "cam": cam, "cast": [actor]})
    film = {"title": name, "size": [544, 960], "render": [544, 960], "fps": 24, "cast": {"c": {"use": name}},
            "places": {"studio": {"sky": "studio", "ground": "plain #8d8a85", "exposure": 0.72, "lights": [{"at": [-2.2, 2.8, 2.4], "color": "#fff1de", "power": 14}, {"at": [2.6, 2.0, -1.6], "color": "#a9c8ff", "power": 12}, {"at": [0.3, 1.4, 3.0], "color": "#ffffff", "power": 4}]}},
            "shots": shots}
    fp = os.path.join(work, "film.json")
    with open(fp, "w") as f: json.dump(film, f, indent=1)
    if subprocess.run([BIN, fp, "info"], stdout=subprocess.DEVNULL).returncode: sys.exit(2)
    size = (272, 480)
    draw = subprocess.Popen([BIN, fp, "frames", "12", str(24 * len(views)), "24", f"{size[0]}x{size[1]}"], stdout=subprocess.PIPE)
    look_ = subprocess.Popen([BIN, fp, "build", "c"], stdout=subprocess.PIPE)
    raws = [draw.stdout.read(size[0] * size[1] * 3) for _ in views]
    rep = look_.communicate()[0]
    if draw.wait() or look_.returncode or len(raws[-1]) < size[0] * size[1] * 3: die("the engine stopped while looking at this character (see above)")
    rep = json.loads(rep)
    pics = [Image.frombytes("RGB", size, r) for r in raws]
    warn = list(rep["warnings"])
    # too dark or burnt out, from the dots of each part that can be seen
    lum = [np.asarray(p.convert("L")) for p in pics]
    for part in rep["parts"]:
        got = [lum[v][int(y * size[1]), int(x * size[0])] for v, pts in enumerate(part["seen"]) for x, y in pts]
        if len(got) < 25: continue
        if os.environ.get("BUILD_DEBUG"): print(part["name"], len(got), np.median(got), np.percentile(got, 90))
        got = np.array(got)
        what = "the face" if part["name"] == "face" else f'part "{part["name"]}"'
        if (got >= 250).mean() > 0.30: warn.append(f'{what} is burnt out: {100 * (got >= 250).mean():.0f}% of it is pure white. Use a darker colour, or turn down its "light" or "glow"')
        elif np.median(got) < 16: warn.append(f'{what} is too dark to read: it is almost black even in studio light. Use a lighter colour in ' + ('"skin"' if part["name"] == "face" else '"mat"'))
    # the sheet
    W, pad = 4 * (size[0] + 6) + 6, 6
    f, fb = font("plain", 17), font("bold", 24)
    import textwrap
    lines = []
    for i, w in enumerate(warn):
        t = textwrap.wrap(f"{i + 1}. {w}", 118)
        lines += t[:1] + ["    " + x for x in t[1:]]
    if not warn: lines = ["Nothing wrong found."]
    top = 40
    H = top + 2 * (size[1] + 28) + 24 * len(lines) + 20
    sheet = Image.new("RGB", (W, H), (18, 18, 20))
    d = ImageDraw.Draw(sheet)
    d.text((pad + 2, 8), name + (f"   {rep.get('count', 0)} parts, {rep.get('shapes', 0)} shapes" if rep["kind"] == "person" else "   creature"), font=fb, fill=(240, 240, 240))
    for i, (p, v) in enumerate(zip(pics, views)):
        x, y = pad + (i % 4) * (size[0] + 6), top + (i // 4) * (size[1] + 28)
        sheet.paste(p, (x, y))
        d.text((x + 3, y + size[1] + 2), v[0].replace("_", " "), font=f, fill=(220, 220, 220))
    y = top + 2 * (size[1] + 28) + 8
    for l in lines:
        d.text((pad + 4, y), l, font=f, fill=(255, 196, 92) if warn else (160, 220, 160))
        y += 24
    out = out or os.path.join(work, name + "_sheet.jpg")
    sheet.save(out, quality=90)
    for w in warn: print("LOOK:", w)
    print(f"{len(warn)} to look at. Sheet: {out}  ({time.time() - t0:.1f} s)")
    return 3 if warn else 0


def main():
    raw_a = sys.argv[1:]
    if raw_a[:1] == ["doctor"]: return doctor()
    a, opt, dry, i = [], {}, False, 0
    while i < len(raw_a):
        tok = raw_a[i]
        if tok in ("--out", "--part", "--only", "--plan", "--speed"):
            if i + 1 >= len(raw_a): die(f"{tok} needs a value")
            opt[tok] = raw_a[i + 1]
            i += 2
        elif tok == "--dry":
            dry = True
            i += 1
        else:
            a.append(tok)
            i += 1
    if "--speed" in opt:
        v = {"full": "0", "fast": "1", "faster": "2", "turbo": "3"}.get(opt["--speed"])
        if v is None: die("--speed is full, turbo, fast or faster")
        os.environ["REEL_SPEED"] = v
    if len(a) < 2: sys.exit(__doc__)
    cmd, path = a[0], a[1]
    if cmd == "cues": return cues(path, float(a[2]), a[3])
    if cmd == "look": return look(path, load(a[2]) if len(a) > 2 else None)
    if cmd == "build": sys.exit(build(path, opt.get("--out")))
    q = load(path, make_pictures=not (dry or "--plan" in opt))
    od = os.path.join(q["dir"], "out")
    if not dry and "--plan" not in opt: os.makedirs(od, exist_ok=True)
    name = os.path.basename(q["dir"])
    out = opt.get("--out")
    if cmd == "check":
        code = reel(path, "check").returncode
        if code not in (0, 3): sys.exit(code)
        # a paper film has no faces or hits to measure: only the pace of shots and captions
        more = pace(q) if q["film"].get("stage") == "paper" else covered(q) + pace(q) + faces_lit(q) + hits_look(q) + camera.flat_work(q["film"]["shots"])
        for m in more: print(m)
        if more: print(f"{len(more)} things to look at in text and timing.")
        sys.exit(code or (3 if more else 0))
    elif cmd == "sheet":
        sz = small(q, 360)
        # start, middle and end of every shot: movement must show here already
        fr = [(s + round((e - 1 - s) * u), i, n) for i, (s, e, n) in enumerate(q["shots"]) for u in (0.12, 0.5, 0.9)]
        cols = 3 if sz[0] >= sz[1] else 6 if len(fr) > 3 else 3
        grid([one(q, x, sz) for x, _, _ in fr], [f"{i + 1} {n}  {x / q['fps']:.1f} s" for x, i, n in fr], cols, out or os.path.join(od, "sheet.jpg"))
    elif cmd == "still":
        for t in a[2:]:
            fr = min(q["frames"] - 1, int(float(t) * q["fps"]))
            p = out or os.path.join(od, f"still_{fr:05d}.png")
            one(q, fr).save(p); print(p)
    elif cmd == "strip":
        i = next((i for i, s in enumerate(q["shots"]) if s[2] == a[2] or str(i + 1) == a[2]), None)
        if i is None: die(f"no shot {a[2]}")
        s, e, _ = q["shots"][i]
        fr = [s + round((e - 1 - s) * j / 11) for j in range(12)]
        if len(a) > 3: x = min(e - 12, s + int(float(a[3]) * q["fps"])); fr = [max(s, x) + j for j in range(min(12, e - s))]
        sz = small(q, 360)
        grid([one(q, x, sz) for x in fr], [f"{x / q['fps']:.2f} s" for x in fr], 6 if sz[0] < sz[1] else 4, out or os.path.join(od, f"strip_{i + 1}" + (f"_{a[3]}" if len(a) > 3 else "") + ".jpg"))
    elif cmd == "impact":
        # every picture from 4 before contact to 12 after it, for each hit of one shot
        if len(a) < 3: die("which shot? film.py impact FILM SHOT (name or number)")
        i = next((i for i, x in enumerate(q["shots"]) if x[2] == a[2] or str(i + 1) == a[2]), None)
        if i is None: die(f"no shot {a[2]}")
        s, e, n = q["shots"][i]
        hits = q["film"]["shots"][i].get("impact") or die(f"shot {a[2]} has no \"impact\"")
        sz = small(q, 360)
        for k, h in enumerate(sorted(hits, key=lambda h: h["t"])):
            c = s + int(h["t"] * q["fps"] + 0.5)
            fr = [x for x in range(c - 4, c + 13) if s <= x < e]
            need_image()
            pics = [Image.frombytes("RGB", sz, raw) for _, raw in frames(q, fr[0], fr[-1] + 1, 1, sz)]
            lab = [("contact" if x == c else f"{x - c:+d}") + f"   {x / q['fps']:.2f} s" for x in fr]
            grid(pics, lab, 6, out or os.path.join(od, f"impact_{i + 1}" + (f"_{k + 1}" if len(hits) > 1 else "") + ".jpg"))
    elif cmd == "draft":
        out = out or os.path.join(od, name + "_draft.mp4")
        film(q, out, small(q, 360), 1, ("-crf", "20", "-preset", "veryfast"))
        check_video(out, q)
    elif cmd == "render":
        out = out or os.path.join(od, name + ".mp4")
        wrote = film(q, out, part=opt.get("--part"), only=opt.get("--only"), dry=dry, list_parts=opt.get("--plan"))
        if wrote and not dry and not any(k in opt for k in ("--part", "--only", "--plan")): check_video(out, q)
    else: sys.exit(__doc__)


if __name__ == "__main__": main()
