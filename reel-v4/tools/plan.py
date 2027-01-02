#!/usr/bin/env python3
"""The script plan: every line of the script, what must be seen while it is said, and when it must hit.

  python3 tools/plan.py new   FILMDIR SCRIPT [--voice v.wav] [--music m.wav]   writes FILMDIR/plan.txt (SCRIPT: .txt or .srt)
  python3 tools/plan.py check FILMDIR/plan.txt [film.json]   what the film leaves out, shows too small, or times wrongly
  python3 tools/plan.py sheet FILMDIR/plan.txt [film.json]   one picture for each line: open it and read it
  python3 tools/plan.py fit   FILMDIR/plan.txt [film.json]   sets shot lengths so cuts fall where the lines start

A block of plan.txt:
    line: Riya darwaze ke paas jaati hai.
    time: 2.40 - 5.10
    show: riya, door              what must be SEEN: people, "riya face", things, held items, effects
    does: riya walk_in            what must HAPPEN
    hit: 4.20                     the second something must land (a cut, a move, an effect, a sound)
    shot: s2                      only needed by "fit\""""
import json, os, re, subprocess, sys, tempfile, unicodedata, wave
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import numpy as np

KEYS = ("line", "time", "show", "does", "hit", "shot")
TOP = ("script", "voice", "music", "cuts")


def die(msg):
    print(msg)
    sys.exit(2)


# ------------------------------------------------------------------ the script and its clock
def seconds(text):
    """"1:02.5", "62.5" or an srt time -> seconds."""
    p = text.strip().replace(",", ".").split(":")
    try:
        t = 0.0
        for x in p: t = t * 60 + float(x)
        return t
    except ValueError: die(f'"{text}" is not a time')


def read_script(path):
    """[(text, start or None, end or None)] from .srt, or one line of text each from anything else."""
    if not os.path.exists(path): die(f"no script file {path}")
    raw = open(path, encoding="utf-8-sig").read()
    out = []
    if path.lower().endswith(".srt"):
        for block in re.split(r"\n\s*\n", raw.strip()):
            rows = [r.strip() for r in block.splitlines() if r.strip()]
            at = next((i for i, r in enumerate(rows) if "-->" in r), None)
            if at is None or at + 1 >= len(rows): continue
            a, b = rows[at].split("-->")
            out.append((re.sub(r"<[^>]+>", "", " ".join(rows[at + 1:])), seconds(a), seconds(b.split()[0])))
        return out
    stamp = r"[\[\(]?\s*(\d+(?::\d+)?(?::\d+)?(?:\.\d+)?)\s*s?\s*(?:(?:-|–|to)\s*(\d+(?::\d+)?(?::\d+)?(?:\.\d+)?)\s*s?\s*)?[\]\)]\s*"
    for row in raw.splitlines():
        s = row.strip()
        if not s or s.startswith("#") or set(s) <= set("-=*_"): continue
        m = re.match(stamp, s) or re.match(r"(\d+:\d+(?:\.\d+)?)\s*(?:(?:-|–|to)\s*(\d+:\d+(?:\.\d+)?))?\s+", s)
        a = b = None
        if m:
            a, b, s = seconds(m.group(1)), seconds(m.group(2)) if m.group(2) else None, s[m.end():].strip()
        if s: out.append((s, a, b))
    return out


def samples(path, rate=16000):
    """Any sound file as mono numbers."""
    if not os.path.exists(path): die(f"no sound file {path}")
    with tempfile.TemporaryDirectory() as d:
        out = os.path.join(d, "a.wav")
        if subprocess.run(["ffmpeg", "-v", "error", "-y", "-i", path, "-ac", "1", "-ar", str(rate), "-f", "wav", out]).returncode: die(f"could not read the sound in {path} (ffmpeg is needed)")
        with wave.open(out) as w: return np.frombuffer(w.readframes(w.getnframes()), np.int16).astype(np.float32) / 32768, rate


def loudness(path):
    x, rate = samples(path)
    hop = rate // 100
    n = len(x) // hop
    return np.sqrt((x[:n * hop].reshape(n, hop) ** 2).mean(axis=1) + 1e-12), 0.01


def speech(path):
    """Stretches of talking in a voice file: [(start, end)]."""
    rms, dt = loudness(path)
    if not len(rms) or rms.max() < 1e-4: return []
    on = rms > max(np.percentile(rms, 15) * 3, rms.max() * 0.05)
    spans = []
    for i, v in enumerate(on):
        if not v: continue
        t = i * dt
        if spans and t - spans[-1][1] <= 0.25: spans[-1][1] = t + dt
        else: spans.append([t, t + dt])
    return [(round(a, 2), round(b, 2)) for a, b in spans if b - a >= 0.12]


def beats(path):
    """The seconds where something starts loudly: drum hits, stings, claps."""
    rms, dt = loudness(path)
    rise = np.maximum(0, np.diff(np.log(rms + 1e-3), prepend=np.log(rms[0] + 1e-3)))
    if not len(rise): return []
    floor = rise.mean() + 2.2 * rise.std()
    out = []
    for i in np.argsort(-rise):
        if rise[i] < floor: break
        t = round(float(i * dt), 2)
        if all(abs(t - u) >= 0.18 for u in out): out.append(t)
    return sorted(out)


def weigh(text): return max(1, len(text.split())) + 0.5 * len(re.findall(r"[,.;!?…।]", text))


def time_lines(lines, voice=None):
    """Gives every line a start and end: its own times, else the voice file's pauses, else the number of words."""
    if all(a is not None for _, a, _ in lines):
        return [(t, a, b if b is not None else (lines[i + 1][1] if i + 1 < len(lines) else a + weigh(t) / 2.5 + 0.4)) for i, (t, a, b) in enumerate(lines)], "the script's own times"
    spans = speech(voice) if voice else []
    n = len(lines)
    if spans and len(spans) >= n:
        spans = [list(s) for s in spans]
        while len(spans) > n:
            k = min(range(len(spans) - 1), key=lambda i: spans[i + 1][0] - spans[i][1])
            spans[k][1] = spans.pop(k + 1)[1]
        return [(t, a, b) for (t, _, _), (a, b) in zip(lines, spans)], "the pauses in the voice"
    if spans:
        # fewer pauses than lines: share the talking time by words, snapping to a pause where one is near
        a0, b1 = spans[0][0], spans[-1][1]
        total, t, out = sum(weigh(x) for x, _, _ in lines), a0, []
        edges = [e for s in spans for e in s]
        for i, (text, _, _) in enumerate(lines):
            end = b1 if i == n - 1 else t + (b1 - a0) * weigh(text) / total
            near = min(edges, key=lambda e: abs(e - end))
            if i < n - 1 and abs(near - end) < 0.4 and near > t + 0.4: end = near
            out.append((text, round(t, 2), round(end, 2)))
            t = end
        return out, "the voice, shared out by words (check each time by ear)"
    t, out = 0.0, []
    for text, _, _ in lines:
        d = round(max(1.4, weigh(text) / 2.5 + 0.4), 2)
        out.append((text, round(t, 2), round(t + d, 2)))
        t += d
    return out, "a guess from the number of words (give a voice file or an .srt for the real times)"


# ------------------------------------------------------------------ reading and writing the plan
def read_plan(path):
    if not os.path.exists(path): die(f"no plan {path}: make one with \"plan.py new\"")
    top, blocks = {}, []
    for n, row in enumerate(open(path, encoding="utf-8-sig"), 1):
        s = row.strip()
        if not s or s.startswith("#"): continue
        if ":" not in s: die(f"plan line {n}: write it as \"word: value\", not \"{s}\"")
        key, val = s.split(":", 1)
        key, val = key.strip().lower(), val.strip()
        if key == "line": blocks.append({"at": n, "line": val})
        elif key in TOP and not blocks: top[key] = val
        elif key in KEYS and blocks: blocks[-1][key] = val
        else: die(f"plan line {n}: \"{key}\" is not known here. Top of the file: {', '.join(TOP)}. In a block: {', '.join(KEYS)}")
    return top, blocks


def span_of(block):
    m = re.match(r"\s*([\d:.]+)\s*(?:-|–|to)\s*([\d:.]+)\s*$", block.get("time", ""))
    return (seconds(m.group(1)), seconds(m.group(2))) if m else None


def new(argv, opt):
    folder, script = argv[0], argv[1]
    lines = read_script(script)
    if not lines: die("the script has no lines")
    voice, music = opt.get("--voice"), opt.get("--music")
    timed, how = time_lines(lines, voice)
    os.makedirs(folder, exist_ok=True)
    rel = lambda p: os.path.relpath(os.path.abspath(p), os.path.abspath(folder))
    marks = beats(music) if music else []
    out = ["# Script plan. For every line write what must be SEEN (show:), what must HAPPEN (does:) and,",
           "# where something lands, the second it lands (hit:). Then build the shots to these times.", f"# Times come from {how}.",
           f"script: {rel(script)}"]
    if voice: out.append(f"voice: {rel(voice)}")
    if music: out.append(f"music: {rel(music)}")
    for text, a, b in timed:
        out += ["", f"line: {text}", f"time: {a:.2f} - {b:.2f}", "show: ", "does: ", "hit: "]
        inside = [m for m in marks if a <= m < b]
        if inside: out.append("# strong beats here: " + ", ".join(f"{m:.2f}" for m in inside[:8]))
    path = os.path.join(folder, "plan.txt")
    if os.path.exists(path): die(f"{path} is already there; it is not overwritten")
    open(path, "w", encoding="utf-8").write("\n".join(out) + "\n")
    print(f"{path}: {len(timed)} lines, {timed[-1][2]:.1f} s, times from {how}.")


# ------------------------------------------------------------------ checking the film against the plan
SAME = {"cry": ["sob", "wipe_eyes", "cry"], "attack": ["lunge", "swipe", "punch"], "punch": ["swipe", "punch", "jab"], "walk": ["walk"], "walk_in": ["walk"], "walk_out": ["walk"], "come_closer": ["walk"], "run_in": ["walk", "run"], "run_away": ["walk", "run"], "run": ["run", "walk"],
        "fall": ["fall", "down", "knock", "lie"], "sit_down": ["sit"], "stand_up": ["stand"], "hug": ["embrace", "back"], "scream": ["shout", "scream", "talk"], "speak": ["talk"], "talk": ["talk"], "look": ["look"], "turn": ["turn", "look_back"], "open": ["open"],
        "scared_pose": ["scared", "shiver"], "arms_crossed": ["cross"], "hands_on_hips": ["hips"], "power_up": ["power"], "ground_slam": ["power", "slam"], "power_blast": ["power"]}


def plain(text):
    """Words without punctuation or stress marks; Devanagari is left whole."""
    text = text.replace(" / ", " ").replace("*", " ").lower()
    return "".join(c if unicodedata.category(c)[0] in "LNM" else " " for c in text).split()


def keyed_times(v):
    """Every second written in a list of [second, ...] keys."""
    return [x[0] for x in v if isinstance(x, list) and x and isinstance(x[0], (int, float))] if isinstance(v, list) else []


def events(film, starts):
    """Every moment at which something lands: a cut, a move, an effect, a sound."""
    out = []
    for (a, shot) in zip(starts, film["shots"]):
        out.append((a, "a cut"))
        for x in shot.get("cast", []):
            for key in ("do", "moves", "pose", "feel", "look", "right", "left"): out += [(a + t, f"{x['who']} {key}") for t in keyed_times(x.get(key))]
            out += [(a + t[0], f"{x['who']} speaks") for t in x.get("talk", []) if isinstance(t, list)]
        for key in ("fx", "vfx"):
            for x in shot.get(key, []):
                t = x.get("t")
                out += [(a + u, x.get("kind", key)) for u in (t if isinstance(t, list) else [t]) if isinstance(u, (int, float))]
        moves = shot.get("cam", {}).get("move") or []
        out += [(a + m["t"], "a camera move") for m in (moves if isinstance(moves, list) else [moves]) if isinstance(m, dict) and isinstance(m.get("t"), (int, float))]
        out += [(a + x["t"], "a hit") for x in shot.get("impact", []) if "t" in x]
        out += [(a + x.get("t", 0.8), "a power move") for x in shot.get("power", []) if x.get("do") != "crater"]
        if "shock" in shot: out.append((a + shot["shock"].get("t", 0), "a shock"))
        if "jolt" in shot: out.append((a + shot["jolt"][0], "a jolt"))
        out += [(a + t, "a flash") for t in keyed_times(shot.get("flash"))]
    sound = film.get("sound")
    if isinstance(sound, dict): out += [(c["at"], f"the sound \"{c.get('name')}\"") for c in sound.get("cues", []) if "at" in c]
    return sorted(out)


class Seen:
    """The film as it will look: what can be seen, six times a second."""
    def __init__(self, path):
        import film as F
        self.F, self.q = F, F.load(path)
        r = F.reel(path, "seen", stdout=subprocess.PIPE)
        if r.returncode: die("the engine could not look at the film: run film.py check on it first")
        self.fps = self.q["fps"]
        self.step = max(1, round(self.fps / 6))
        self.at = {}
        for fr, shot, name, x, y, hw, hh in json.loads(r.stdout): self.at.setdefault(fr, {}).setdefault(name, []).append((x, y, hw, hh))
        f = self.q["film"]
        self.film = f
        self.starts = [s / self.fps for s, e, n in self.q["shots"]]
        self.length = self.q["shots"][-1][1] / self.fps
        self.names = {k.lower(): k for fr in self.at.values() for k in fr}
        # what is in the film at all, seen or not
        things = [t for p in f.get("places", {}).values() for t in p.get("things", [])] + [t for x in f["shots"] for t in x.get("things", [])]
        self.exists = {str(t.get(k)).lower() for t in things for k in ("name", "kind", "use") if t.get(k)}
        for x in f["shots"]:
            for a in x.get("cast", []):
                for h in a.get("hold", {}).values(): self.exists.add(str(h if isinstance(h, str) else h.get("kind")).lower())

    def shots(self, a, b):
        return [i for i, (s, e, n) in enumerate(self.q["shots"]) if s / self.fps < b - 0.05 and e / self.fps > a + 0.05]

    def time_seen(self, key, a, b, tall):
        """(seconds seen at any size, seconds seen big enough) between a and b."""
        any_, big = 0, 0
        for fr, here in self.at.items():
            if a - 0.15 <= fr / self.fps <= b + 0.15 and key in here:
                any_ += 1
                if max(h[3] for h in here[key]) * 2 >= tall: big += 1
        return any_ * self.step / self.fps, big * self.step / self.fps

    def effects(self, i):
        shot = self.film["shots"][i]
        place = self.film.get("places", {}).get(shot.get("place") or next(iter(self.film.get("places", {})), ""), {})
        out = {x.get("kind", "") for key in ("fx", "vfx") for x in shot.get(key, []) + (place.get(key, []) if isinstance(place, dict) else [])}
        if shot.get("impact"): out.add("impact")
        if any(x.get("do") in ("slam", "blast") for x in shot.get("power", [])): out |= {"impact", "shockwave", "blast", "debris"}
        if "flash" in shot: out.add("flash")
        return out

    def want(self, item, a, b):
        """None if `item` can be seen between a and b, else what is wrong."""
        words = item.split()
        face = len(words) > 1 and words[-1] == "face"
        name = " ".join(words[:-1]) if face else item
        cast = {k.lower(): k for k in self.film.get("cast", {})}
        need = min(0.5, 0.6 * (b - a))
        if name in ("caption", "subtitle", "text"):
            on = any(c["t"][0] < b and c["t"][1] > a for c in self.film.get("captions", []) + self.film.get("titles", []))
            return None if on else "no writing is on screen"
        if name in cast:
            who = cast[name]
            key, tall = (f"face:{who}", 0.07) if face else (who, 0.12)
        elif name in self.names or name.rstrip("s") in self.names: key, tall = self.names.get(name) or self.names[name.rstrip("s")], 0.025
        elif any(name.replace(" ", "_") in self.effects(i) for i in self.shots(a, b)): return None
        elif name.replace(" ", "_") in self.exists or name in self.exists: return f"{name} is in the film but cannot be seen then: out of the picture, behind something, or in another shot"
        elif any(name.replace(" ", "_") in self.effects(i) for i in range(len(self.film["shots"]))): return f"the \"{name}\" effect is not in the shot at that time"
        else: return f"nothing in the film is called \"{name}\": add it (a thing, with \"name\": \"{name}\", a held item or an effect)"
        any_, big = self.time_seen(key, a, b, tall)
        if big >= need: return None
        what = f"{name}'s face" if face else name
        if any_ >= need: return f"{what} is there but too small to read: use a closer shot"
        if any_ > 0: return f"{what} is seen for only {any_:.1f} s: hold on it longer"
        return f"{what} cannot be seen: out of the picture, turned away or behind something"

    def happens(self, who_what, a, b):
        words = who_what.split()
        who, what = (words[0], "_".join(words[1:])) if len(words) > 1 else (None, who_what)
        cast = {k.lower(): k for k in self.film.get("cast", {})}
        if who and who not in cast: who, what = None, who_what.replace(" ", "_")
        keys = SAME.get(what, [what])
        for i in self.shots(a, b):
            shot = self.film["shots"][i]
            for x in shot.get("cast", []):
                if who and x["who"] != cast[who]: continue
                text = json.dumps({k: v for k, v in x.items() if k in ("do", "pose", "feel", "moves", "walk", "right", "left", "gait", "talk")}, ensure_ascii=False).lower()
                if any(k in text or (k in ("walk", "talk") and k in x) for k in keys): return True
            if not who and any(k in self.effects(i) for k in keys): return True
        return False


def check_film(plan_path, film_path):
    """The warnings, as a list of text."""
    top, blocks = read_plan(plan_path)
    here = os.path.dirname(os.path.abspath(plan_path))
    s = Seen(film_path)
    out = []
    say = lambda i, b, msg: out.append(f"PLAN: line {i + 1} \"{b['line'][:40]}{'…' if len(b['line']) > 40 else ''}\": {msg}")
    if not blocks: return ["PLAN: the plan has no \"line:\" blocks"]
    if "script" in top:
        have = " | ".join(" ".join(plain(b["line"])) for b in blocks)
        for n, (text, _, _) in enumerate(read_script(os.path.join(here, top["script"])), 1):
            if " ".join(plain(text)) not in have: out.append(f"PLAN: script line {n} \"{text[:60]}\" is in no block of the plan: give it a shot")
    cues = events(s.film, s.starts)
    captions = s.film.get("captions", [])
    for i, b in enumerate(blocks):
        span = span_of(b)
        if not span: say(i, b, "write \"time: 2.4 - 5.1\""); continue
        a, e = span
        if e <= a: say(i, b, "it ends before it starts"); continue
        if a >= s.length - 0.1 or e > s.length + 0.3: say(i, b, f"it is said at {a:.1f} to {e:.1f} s but the film ends at {s.length:.1f} s: this part of the script is missing")
        if a >= s.length: continue
        items = [x.strip().lower() for x in b.get("show", "").split(",") if x.strip()]
        acts = [x.strip().lower() for x in b.get("does", "").split(",") if x.strip()]
        if not items and not acts: say(i, b, "say what must be seen (show:) or what must happen (does:)")
        for item in items:
            wrong = s.want(item, a, e)
            if wrong: say(i, b, wrong)
        for act in acts:
            if not s.happens(act, a, e): say(i, b, f"\"{act}\" does not happen in the shot at that time")
        if captions:
            on = [c for c in captions if min(c["t"][1], e) - max(c["t"][0], a) >= min(0.25, (e - a) * 0.5)]
            if not on: say(i, b, "no subtitle is on screen while it is spoken")
            else:
                want, got = set(plain(b["line"])), set(w for c in on for w in plain(c["text"]))
                if want and len(want & got) / len(want) < 0.6: say(i, b, f"the subtitle on screen reads \"{' / '.join(c['text'] for c in on)[:60]}\", not this line")
        if b.get("hit"):
            for hit in [seconds(x) for x in b["hit"].split(",") if x.strip()]:
                near = min(cues, key=lambda c: abs(c[0] - hit)) if cues else None
                if not near or abs(near[0] - hit) > 0.125: say(i, b, f"nothing lands at {hit:.2f} s" + (f" (the nearest is {near[1]} at {near[0]:.2f} s)" if near else ""))
    if top.get("cuts") == "on_beat" and "music" in top:
        marks = beats(os.path.join(here, top["music"]))
        for i, t in enumerate(s.starts[1:], 2):
            near = min(marks, key=lambda m: abs(m - t)) if marks else None
            if near is None or abs(near - t) > 0.125: out.append(f"PLAN: shot {i} starts at {t:.2f} s, off the beat" + (f" (a beat is at {near:.2f} s)" if near is not None else ""))
    if "voice" in top:
        audio = s.film.get("audio")
        if not audio: out.append("PLAN: the film does not play the voice file: add \"audio\" to the film")
    return out


def sheet(plan_path, film_path, out_path=None):
    from PIL import Image, ImageDraw
    top, blocks = read_plan(plan_path)
    s = Seen(film_path)
    F = s.F
    size = F.small(s.q, 360)
    tiles = []
    for i, b in enumerate(blocks):
        span = span_of(b)
        if not span: continue
        a, e = span
        when = [(a + e) / 2] + [seconds(x) for x in b.get("hit", "").split(",") if x.strip()]
        for k, t in enumerate(when):
            t = min(max(0, t), s.length - 1 / s.fps)
            rows = [(f"{i + 1}{' HIT' if k else ''}  {t:.2f} s", (255, 210, 120))]
            rows += [(b["line"], (240, 240, 240))]
            for item in [x.strip().lower() for x in b.get("show", "").split(",") if x.strip()]:
                ok = s.want(item, a, e) is None
                rows.append((("yes  " if ok else "NO   ") + item, (150, 230, 150) if ok else (255, 110, 100)))
            for act in [x.strip().lower() for x in b.get("does", "").split(",") if x.strip()]:
                ok = s.happens(act, a, e)
                rows.append((("yes  " if ok else "NO   ") + act, (150, 230, 150) if ok else (255, 110, 100)))
            tiles.append((F.one(s.q, int(t * s.fps), size), rows))
    if not tiles: die("the plan has no timed lines")
    w, h = size
    pad, lh = 8, 20
    def wrap(d, text, font):
        out, cur = [], ""
        for word in text.split():
            trial = (cur + " " + word).strip()
            if cur and d.textlength(trial, font=font) > w - 12: out.append(cur); cur = word
            else: cur = trial
        return out + [cur]
    probe = ImageDraw.Draw(Image.new("RGB", (4, 4)))
    laid = [[(piece, colour) for text, colour in rows for piece in wrap(probe, text, F.font("body" if "body" in F.FACE else next(iter(F.FACE)), 15, F.hindi(text)))] for _, rows in tiles]
    th = h + max(len(r) for r in laid) * lh + pad
    cols = min(4 if w < h else 3, len(tiles))
    img = Image.new("RGB", (cols * (w + pad) + pad, ((len(tiles) + cols - 1) // cols) * (th + pad) + pad), (18, 18, 20))
    d = ImageDraw.Draw(img)
    for n, ((pic, _), rows) in enumerate(zip(tiles, laid)):
        x, y = pad + (n % cols) * (w + pad), pad + (n // cols) * (th + pad)
        img.paste(pic, (x, y))
        for k, (text, colour) in enumerate(rows): d.text((x + 4, y + h + 4 + k * lh), text, font=F.font(next(iter(F.FACE)), 15, F.hindi(text)), fill=colour)
    out_path = out_path or os.path.join(os.path.dirname(os.path.abspath(film_path)), "out", "beats.jpg")
    os.makedirs(os.path.dirname(out_path), exist_ok=True)
    img.save(out_path, quality=90)
    print(f"{out_path}: {len(tiles)} pictures. Open it: for each one, does the picture show what the words say?")


def fit(plan_path, film_path):
    """Shot lengths from line times: a shot starts when its first line does."""
    top, blocks = read_plan(plan_path)
    film = json.loads(re.sub(r"^\s*//.*$", "", open(film_path, encoding="utf-8").read(), flags=re.M))
    shots = film["shots"]
    ids = [x.get("id") for x in shots]
    first, last = {}, 0.0
    for b in blocks:
        span = span_of(b)
        if not span: continue
        last = max(last, span[1])
        if b.get("shot"):
            if b["shot"] not in ids: die(f"plan line {b['at']}: no shot has the id \"{b['shot']}\"")
            first.setdefault(ids.index(b["shot"]), span[0])
    missing = [x or str(i + 1) for i, x in enumerate(ids) if i not in first]
    if missing: die(f"\"fit\" needs every shot named by a block (\"shot: {ids[0]}\"). Not named: {', '.join(missing)}")
    order = [first[i] for i in range(len(shots))]
    if order != sorted(order): die("the shots are not in the order of their lines")
    order[0] = 0.0
    for i, shot in enumerate(shots):
        length = round((order[i + 1] if i + 1 < len(shots) else last + 0.5) - order[i], 3)
        if length < 0.5: die(f"shot {ids[i]} would last {length:.2f} s: give two short lines one shot")
        print(f"shot {ids[i]}: {shot['len']} s -> {length} s")
        shot["len"] = length
    open(film_path, "w", encoding="utf-8").write(json.dumps(film, ensure_ascii=False, indent=1))
    print("Lengths set (comments in the file are not kept). Run film.py check: things timed inside a shot did not move.")


def main():
    a = sys.argv[1:]
    opt = {}
    for key in ("--voice", "--music", "--out"):
        if key in a: i = a.index(key); opt[key] = a[i + 1]; del a[i:i + 2]
    if len(a) >= 3 and a[0] == "new": return new(a[1:], opt)
    if len(a) >= 2 and a[0] in ("check", "sheet", "fit"):
        film = a[2] if len(a) > 2 else os.path.join(os.path.dirname(os.path.abspath(a[1])), "film.json")
        if not os.path.exists(film): die(f"no film {film}")
        if a[0] == "sheet": return sheet(a[1], film, opt.get("--out"))
        if a[0] == "fit": return fit(a[1], film)
        found = check_film(a[1], film)
        for w in found: print(w)
        print("The film matches the plan." if not found else f"{len(found)} places where the film and the script do not match.")
        sys.exit(3 if found else 0)
    print(__doc__)
    sys.exit(2)


if __name__ == "__main__": main()
