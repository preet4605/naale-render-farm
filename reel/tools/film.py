#!/usr/bin/env python3
"""Turns a film.json into pictures, drafts and the finished MP4. Needs Python 3.8+, numpy, Pillow and ffmpeg.

  python3 tools/film.py doctor                 is everything here? builds the engine and draws a test picture
  python3 tools/film.py check  FILM            mistakes, and things that will look wrong
  python3 tools/film.py sheet  FILM            start, middle and end of every shot, on one sheet (look at this first)
  python3 tools/film.py still  FILM 1.5 4.2    full-size pictures at these seconds
  python3 tools/film.py strip  FILM SHOT [SEC] 12 pictures across one shot (id or number); with a second: 12 pictures in a row from there
  python3 tools/film.py draft  FILM            quick small MP4 at full frame rate, with sound and captions
  python3 tools/film.py render FILM            finished MP4; stops and resumes, redoes only the shots that changed
  python3 tools/film.py look   VIDEO.mp4 FILM  flicker, jumps, black and burnt-out frames in a finished video
  python3 tools/film.py cues   SOUND.wav FPS OUT.json   loudness per frame, for talking mouths

FILM is the path of a film.json. Pictures and videos go to `out/` beside it. Options: --out PATH, --part 1/3 (share a render between machines: run every part, then one last plain `render`),
--only ID|NUM|START-END[,...], --dry, --plan N:OUT.json."""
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

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BIN = os.environ.get("REEL") or os.path.join(ROOT, "target", "release", "reel" + (".exe" if os.name == "nt" else ""))
FONTS = os.path.join(ROOT, "fonts")
FACE = {"bold": "NotoSansDisplay-Bold.ttf", "plain": "NotoSans-Bold.ttf", "italic": "NotoSerif-Italic.ttf", "serif": "NotoSerifDisplay-Bold.ttf", "hindi": "NotoSansDevanagari-Bold.ttf"}
STYLES = {  # face, size, colour, colour of *marked* words, size of marked words, glow
    "normal": ("bold", 74, "#f2ece0", "#ffc45c", 98, None), "ghost": ("italic", 74, "#b2c6cc", "#d6e8ec", 98, None), "phone": ("plain", 66, "#bed6ff", "#ffffff", 80, None),
    "big": ("serif", 118, "#ffc45c", "#ffffff", 136, "#ff7814"), "loud": ("bold", 104, "#ffffff", "#ff4b3a", 132, None), "dark": ("bold", 74, "#20242c", "#d2322a", 92, "#ffffff"), "comic": ("bold", 84, "#ffe14a", "#ffffff", 104, "#000000"),
}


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
            if key == "overlay" and c.get("kind") not in ("box", "circle", "line", "arrow", "bar", "text", "count", "picture"): die(f"{at}: kind is one of box, circle, line, arrow, bar, text, count, picture")
            if key != "overlay" and "text" not in c: die(f"{at}: needs \"text\"")


@lru_cache(512)
def layout(raw, W, H):
    """Places every word of a caption. Returns [(word, start second, x, y, face, size, colour, glow)], last second."""
    c = json.loads(raw)
    k = min(W, H) / 1080
    st = STYLES[c.get("style", "normal")]
    base = c.get("size", st[1]) * k
    room = W * (0.80 if W <= H else 0.72)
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
    size = lambda on, z: z * (st[4] / st[1] if on else 1)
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
        rgb, al, adv, pad, bl = word_picture(s, face, size, col, glow, k)
        z = 1 + 0.16 * (1 - a)
        rgb, al = zoom(rgb, al, z)
        paste(img, rgb, al, x + adv / 2 - (pad + adv / 2) * z, y - bl * z + 12 * k * (1 - a), min(1., a * 1.4) * out)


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
def frames(q, a, b, step=1, size=None):
    """Yields finished frames as bytes."""
    w, h = size or q["size"]
    p = subprocess.Popen([BIN, q["path"], "frames", str(a), str(b), str(step)] + ([f"{w}x{h}"] if size else []), stdout=subprocess.PIPE)
    for fr in range(a, b, step):
        raw = p.stdout.read(w * h * 3)
        if len(raw) < w * h * 3: p.wait(); die(f"the engine stopped at frame {fr}")
        yield fr, dress(raw, w, h, fr / q["fps"], q["film"], q["dir"])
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


def film(q, out, size=None, step=1, quality=("-crf", "18", "-preset", "medium", "-maxrate", "12M", "-bufsize", "24M"), part=None, only=None, dry=False, list_parts=None):
    """Renders pieces of at most two seconds, cut at the shots, keyed by all that shapes them. Only what changed is drawn again."""
    f = q["film"]
    w, h = size or q["size"]
    fps = q["fps"] / step
    work = os.path.join(q["dir"], "out", "pieces")
    if not dry and not list_parts: os.makedirs(work, exist_ok=True)
    common = {k: v for k, v in f.items() if k in ("size", "render", "fps", "look", "materials", "models", "sharp", "fast", "images", "caption_style")}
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
            key = hashlib.sha256(json.dumps([eng, common, shot, a, who, pl, cue, w, h, step, quality, s, e, active(f, s / q["fps"], e / q["fps"])], sort_keys=True).encode()).hexdigest()[:20]
            todo.append((s, e, os.path.join(work, key + ".mp4"), shot.get("id", str(i + 1))))
    last = f["shots"] and q["shots"][-1][1]
    if q["frames"] > last: todo.append((last, q["frames"], os.path.join(work, hashlib.sha256(json.dumps([eng, f, w, h, step, quality], sort_keys=True).encode()).hexdigest()[:20] + ".mp4"), "tail"))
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
        for _, raw in frames(q, s, e, step, size): ff.stdin.write(raw); done += 1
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
    for i in range(1, len(F)):
        if i in cuts: continue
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
    if not os.path.exists(BIN) and shutil.which("cargo"):
        print("      building the engine, about half a minute ...")
        env = dict(os.environ); env.setdefault("RUSTFLAGS", "-C target-cpu=x86-64-v3")
        r = subprocess.run(["cargo", "build", "--release", "--offline", "-p", "reel"], cwd=ROOT, env=env, capture_output=True, text=True)
        if r.returncode: print(r.stderr[-1500:])
    say(os.path.exists(BIN), "engine built", "See the message above")
    if os.path.exists(BIN):
        p = os.path.join(ROOT, "examples", "gaon_subah", "film.json")
        t = time.time(); r = reel(p, "frames", 30, 31, 1, "180x320", capture_output=True); d = time.time() - t
        say(r.returncode == 0 and len(r.stdout) == 180 * 320 * 3, f"test picture in {d:.1f} s", "The processor may lack AVX2: delete target/, then RUSTFLAGS=' ' ./build.sh. " + r.stderr.decode()[-300:])
    print("Ready." if not bad else f"{len(bad)} to fix.")
    sys.exit(1 if bad else 0)


def main():
    raw_a = sys.argv[1:]
    if raw_a[:1] == ["doctor"]: return doctor()
    a, opt, dry, i = [], {}, False, 0
    while i < len(raw_a):
        tok = raw_a[i]
        if tok in ("--out", "--part", "--only", "--plan"):
            if i + 1 >= len(raw_a): die(f"{tok} needs a value")
            opt[tok] = raw_a[i + 1]
            i += 2
        elif tok == "--dry":
            dry = True
            i += 1
        else:
            a.append(tok)
            i += 1
    if len(a) < 2: sys.exit(__doc__)
    cmd, path = a[0], a[1]
    if cmd == "cues": return cues(path, float(a[2]), a[3])
    if cmd == "look": return look(path, load(a[2]) if len(a) > 2 else None)
    q = load(path, make_pictures=not (dry or "--plan" in opt))
    od = os.path.join(q["dir"], "out")
    if not dry and "--plan" not in opt: os.makedirs(od, exist_ok=True)
    name = os.path.basename(q["dir"])
    out = opt.get("--out")
    if cmd == "check": sys.exit(reel(path, "check").returncode)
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
    elif cmd == "draft":
        out = out or os.path.join(od, name + "_draft.mp4")
        film(q, out, small(q, 360), 1, ("-crf", "20", "-preset", "veryfast"))
        look(out, q)
    elif cmd == "render":
        out = out or os.path.join(od, name + ".mp4")
        wrote = film(q, out, part=opt.get("--part"), only=opt.get("--only"), dry=dry, list_parts=opt.get("--plan"))
        if wrote: look(out, q)
    else: sys.exit(__doc__)


if __name__ == "__main__": main()
