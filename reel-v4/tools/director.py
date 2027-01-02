#!/usr/bin/env python3
"""Director mode: from an idea or a script to a finished film with sound, reviewing your own work on the way.

  python3 tools/director.py new    myfilm     makes myfilm/director.txt: the director's plan and the shots, to fill in
  python3 tools/director.py new    myfilm paper [script.txt]   the same for a paper-cut reel (one spoken line, one picture)
  python3 tools/director.py plan   myfilm     checks the plan: story, tension, rhythm. Fix it until nothing is left
  python3 tools/director.py build  myfilm     writes story.txt from it and builds the film (story.py; paper.txt and paper.py for paper-cut)
  python3 tools/director.py review myfilm     draws out/review.jpg, measures every shot, makes out/score.txt to fill in
  python3 tools/director.py judge  myfilm     reads your scores: what to fix, or that it is good enough (3 rounds at most)
  python3 tools/director.py deliver myfilm    renders the final MP4 with sound and writes out/DELIVERY.txt

Nobody is asked to approve anything between these steps. Posting or sending the film still needs the person's yes.
The checks catch what can be counted. They do not know whether the film is good: that is what your scores are for.
"""
import hashlib, json, os, re, shutil, subprocess, sys, unicodedata

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

FILM_KEYS = ["logline", "hero", "goal", "obstacle", "at_stake", "tactic", "reversal", "before", "after", "hook", "ending", "cut", "length"]
SHOT_KEYS = ["beat", "tension", "wants", "tries", "why"]
BEATS = ["hook", "setup", "build", "turn", "payoff", "aftermath"]
ROUNDS = 3
CRITERIA = [
    ("hook", "would a stranger stop scrolling in the first 2 seconds?"),
    ("clarity", "with the sound off, is it clear who wants what and what happens?"),
    ("acting", "does each body show what that person wants and feels, with a reaction after each event?"),
    ("blocking", "do where they stand, which way they face and who is nearer show who has the power?"),
    ("rhythm", "do shot lengths change with the tension; is any shot longer than it earns?"),
    ("silence", "is there a held breath before the turn, and does the sound drop there?"),
    ("camera", "does each size, angle and move serve its beat; no two neighbours alike?"),
    ("turn", "does the reversal make the audience think differently about someone?"),
    ("payoff", "is the biggest moment the biggest picture, and on screen long enough to read?"),
    ("ending", "is the last picture one they would remember, and does it answer the hook?"),
]

TEMPLATE = """# DIRECTOR MODE. Fill every line. Delete nothing above the first shot except the comments.
# The film's own words (title, shape, place, person ...) are the story.py words: `python3 tools/story.py list`.
title:
shape: reel
place: room_night
mood: horror
genre: horror
music: tension
motion: lively      # wind-up before a move, a little squash and stretch, follow-through after it. plain = without
person: meera = girl, mustard

# ---- the director's plan. The engine never draws these lines; they are what you judge the film against.
logline:            # one sentence: who, what they want, what stands in the way
hero:               # a person's name from above
goal:               # the one thing they are after, from first shot to last
obstacle:           # what threatens it
at_stake:           # what is lost if they fail
tactic:             # what they try, as a sensible guess on what they know then
reversal:           # the turn against what they (and we) expected
before:             # what the audience thinks of the hero before the turn
after:              # what they think after it. If it is the same as before, the turn is dead: write another
hook:               # what is on screen in the first 2 seconds that makes someone stay
ending:             # the last picture
cut:                # a beat you removed, and why the film is better without it
length: 22          # seconds you are aiming for

# ---- the shots. beat: hook setup build turn payoff aftermath. tension: 1 (calm) to 5 (the peak).
shot:
beat: hook
tension: 2
why:                # what the film loses without this shot
wants meera:        # what this person wants right now (it decides their action, look and feeling)
who: meera
does: stand
seconds: 2.4
"""

PAPER_CRITERIA = [
    ("hook", CRITERIA[0][1]),
    ("clarity", "with the sound off, can a stranger follow the story from the pictures and words?"),
    ("match", "does each picture show what its words say, not just decorate them?"),
    ("variety", "do picture, distance and camera height change from shot to shot; no two neighbours alike?"),
    ("frame", "is every frame full (near, subject, far), with nothing cut off or hidden under a caption or board?"),
    ("rhythm", CRITERIA[4][1]),
    ("silence", CRITERIA[5][1]),
    ("turn", CRITERIA[7][1]),
    ("payoff", CRITERIA[8][1]),
    ("ending", CRITERIA[9][1]),
]

PAPER_TEMPLATE = """# DIRECTOR MODE, PAPER-CUT. One spoken line, one picture. Fill every line.
# The pictures you can choose: python3 tools/paper.py list
style: paper
title:
music: tension      # tension, drip, battle, victory or none
mascot: yes         # no leaves the keeper out
%s
# ---- the director's plan. The engine never draws these lines; they are what you judge the film against.
logline:            # one sentence: who, what they want, what stands in the way
hero:               # who the story is about
goal:               # the one thing they are after, from first line to last
obstacle:           # what threatens it
at_stake:           # what is lost if they fail
tactic:             # what they try, as a sensible guess on what they know then
reversal:           # the turn against what they (and we) expected
before:             # what the audience thinks of the hero before the turn
after:              # what they think after it. If it is the same as before, the turn is dead: write another
hook:               # what is on screen in the first 2 seconds that makes someone stay
ending:             # the last picture
cut:                # a line you removed, and why the film is better without it
length: %s          # seconds you are aiming for

# ---- the shots. beat: hook setup build turn payoff aftermath. tension: 1 (calm) to 5 (the peak).
# line: 3 to 7 words, " / " starts the big line, *stars* mark the key word.
# picture: one name and its words, such as  tag text="khol do"   seconds: 1.4 to 2.6
# may add: hush: yes (the sound drops: the shot before or at the turn), sound: knock, arrive: tear
"""

PAPER_SHOT = """
shot:
beat: %s
tension:
why:
line: %s
picture:
seconds: %s
"""


def die(msg):
    print("STOPPED: " + msg)
    sys.exit(1)


def read(folder):
    """director.txt -> (film plan, story lines, shots)."""
    path = os.path.join(folder, "director.txt")
    if not os.path.exists(path): die(f"no {path}. Start with: python3 tools/director.py new {folder}")
    plan, story, shots, shot = {}, [], [], None
    for n, raw in enumerate(open(path, encoding="utf-8"), 1):
        line = re.sub(r"(^|\s)#(?![0-9a-fA-F]{6}\b).*$", "", raw.rstrip("\n")).rstrip()
        s = line.strip()
        if not s: continue
        if ":" not in s: die(f'director.txt line {n}: write it as "word: value", not "{s}"')
        key, val = (x.strip() for x in s.split(":", 1))
        words = key.lower().split()
        head = words[0] if words else ""
        if head == "shot":
            shot = {"line": n, "who": [], "wants": {}, "does": [], "id": f"s{len(shots) + 1}", "shot": val.lower()}
            shots.append(shot)
            story.append(s)
        elif shot is None and head in FILM_KEYS: plan[head] = val
        elif shot is not None and head in SHOT_KEYS:
            if head == "wants": shot["wants"][words[1] if len(words) > 1 else ""] = val
            else: shot[head] = val
        else:
            story.append(s)
            if shot is not None:
                if head == "who": shot["who"] = [x.strip().lower() for x in val.split(",") if x.strip()]
                elif head == "does": shot["does"].append(val)
                else: shot[head] = val
    return plan, story, shots


def number(x):
    try: return float(x)
    except (TypeError, ValueError): return None


def paper_style(story):
    return any(l.lower().replace(" ", "") == "style:paper" for l in story)


def said(text):
    """The words of a line or a script, as compared: no marks, no capitals."""
    text = text.replace(" / ", " ").replace("*", "")
    return "".join(c for c in text.lower() if unicodedata.category(c)[0] not in "PS").split()


def paper_problems(folder, story, shots):
    import paper
    out = []
    say = out.append
    top = dict((x.strip().lower(), y.strip()) for x, y in (l.split(":", 1) for l in story if ":" in l))
    if not top.get("title"): say('fill "title:"')
    if top.get("music", "tension") not in ("tension", "drip", "battle", "victory", "none"): say('"music:" is tension, drip, battle, victory or none')
    kinds = []
    for s in shots:
        i, line = s["id"], s.get("line", "")
        words = said(line)
        parts = s.get("picture", "").split()
        kind = parts[0] if parts else ""
        kinds.append(kind)
        if not words: say(f'{i}: "line:" the words said over this picture')
        elif len(words) > 8: say(f'{i}: {len(words)} words on one picture: cut the line into two shots')
        elif "*" not in line: say(f'{i}: put *stars* round the key word of "line:"')
        if kind not in paper.PICTURES: say(f'{i}: "picture:" is one of {", ".join(paper.PICTURES)}')
        d = number(s.get("seconds"))
        if d is not None and not 0.8 <= d <= 3.0: say(f'{i}: a paper picture holds 0.8 to 3 seconds')
        elif d and len(words) / d > 4.5: say(f'{i}: {len(words)} words in {d} s is too fast to read')
    for j in range(1, len(kinds)):
        if kinds[j] and kinds[j] == kinds[j - 1]: say(f'{shots[j]["id"]}: "{kinds[j]}" twice running: choose another picture for one of them')
    for k in sorted(set(kinds) - {""}):
        if kinds.count(k) > 2: say(f'"{k}" is used {kinds.count(k)} times: a picture may come back once')
    beats = [s.get("beat", "").lower() for s in shots]
    if "turn" in beats:
        at = beats.index("turn")
        if kinds[at] and kinds[at] in kinds[:at]: say(f'{shots[at]["id"]}: the turn needs a picture not seen before it')
    script = top.get("script")
    if script:
        path = os.path.join(folder, script)
        if not os.path.exists(path): say(f"there is no {path}")
        else:
            want, got = said(open(path, encoding="utf-8").read()), [w for s in shots for w in said(s.get("line", ""))]
            if want != got:
                k = next((k for k, (a, b) in enumerate(zip(want, got)) if a != b), min(len(want), len(got)))
                say(f'the lines are not the script\'s words, from word {k + 1}: script has "{" ".join(want[k:k + 4])}", shots have "{" ".join(got[k:k + 4])}"')
    return out


def plan_problems(plan, shots, voiced=False, paper=False):
    """`voiced`: a script times the shots, so their lengths are not the director's to set."""
    out = []
    say = out.append
    for k in FILM_KEYS:
        if not plan.get(k): say(f'fill "{k}:"')
        elif k not in ("hero", "length") and len(plan[k].split()) < 3: say(f'"{k}:" says too little to judge against. Write it as a sentence')
    if plan.get("before") and plan.get("before", "").lower() == plan.get("after", "").lower(): say("the turn changes nothing: \"before\" and \"after\" are the same")
    if len(shots) < 4: say(f"{len(shots)} shots is too few to build anything up: 5 to 10")
    if len(shots) > 14: say(f"{len(shots)} shots is a lot for a short: cut to the ones the story needs")
    beats, tens, secs = [], [], []
    for s in shots:
        i = s["id"]
        b = s.get("beat", "").lower()
        if b not in BEATS: say(f'{i}: "beat:" is one of {", ".join(BEATS)}')
        beats.append(b)
        t = number(s.get("tension"))
        if t is None or not 1 <= t <= 5: say(f'{i}: "tension:" is 1 to 5')
        tens.append(t or 1)
        d = number(s.get("seconds"))
        if d is None and not voiced: say(f'{i}: give "seconds:". How long a shot lasts is your decision, not a default')
        secs.append(d or 2.5)
        if len(s.get("why", "").split()) < 4: say(f'{i}: "why:" what would the film lose without this shot?')
        if s["who"] and not any(s["wants"].values()): say(f'{i}: "wants NAME:" for the one this shot is about')
    if not shots: return out
    n = len(shots)
    for a, b in zip(shots, shots[1:]):
        if a.get("why") and a.get("why", "").lower() == b.get("why", "").lower(): say(f'{b["id"]}: same "why" as {a["id"]}: one of the two can go')
        va, vb = a.get("shot", ""), b.get("shot", "")
        if a["who"] == b["who"] and a["does"] == b["does"] and a.get("view", va) == b.get("view", vb) and a.get("camera") == b.get("camera") and a["who"]:
            say(f'{b["id"]}: looks like {a["id"]} again (same people, action and view). Change one or cut it')
    # the opening
    first = shots[0]
    if beats[0] != "hook": say('s1: the first shot is the "hook"')
    if not paper and not (any(w.strip().lower().split(",")[0].split("@")[0].strip() not in ("", "stand") for w in first["does"]) or any(k in first for k in ("says", "caption", "sound", "effect"))):
        say("s1: nothing happens in the first shot. Open on an action, a sound or a line that raises a question")
    if secs[0] > 3.5: say(f"s1: {secs[0]:.1f} s is a long opening. Say it in under 3.5 s")
    # the turn and the peak
    if "turn" not in beats: say('no shot has "beat: turn": the reversal needs its own shot')
    else:
        at = beats.index("turn")
        if at < n * 0.35: say(f"the turn comes in {shots[at]['id']}, before anything is built. Move it later")
        breath = [shots[j] for j in (at - 1, at) if j >= 0]
        if not any(s.get("hush", "").lower() == "yes" or s.get("time", "").lower() == "freeze" for s in breath):
            say(f'{shots[at]["id"]}: no held breath at the turn. Add "hush: yes" (or "time: freeze") to it or the shot before')
    peak = max(tens)
    if peak < 4: say("nothing reaches tension 4 or 5: there is no peak")
    if tens.index(peak) < (n - 1) * 0.55: say(f"the peak is in {shots[tens.index(peak)]['id']}, too early. Everything after it will feel flat")
    if tens[0] >= peak: say("s1 already sits at the peak: nothing can rise")
    if all(b >= a for a, b in zip(tens[:tens.index(peak)], tens[1:tens.index(peak) + 1])) and n >= 6 and "hush" not in " ".join(k for s in shots for k in s):
        say("the tension only ever climbs. Give one shot before the peak a lower number: a breath makes the peak land")
    for j in range(n - 3):
        if len(set(tens[j:j + 4])) == 1: say(f"{shots[j]['id']} to {shots[j + 3]['id']}: four shots at the same tension")
    # rhythm
    if not voiced and max(secs) / max(min(secs), 0.1) < 1.6: say(f"every shot lasts about the same ({min(secs):.1f} to {max(secs):.1f} s). Quick for impact, long for dread")
    for j in range(0 if voiced else n - 2):
        if max(secs[j:j + 3]) - min(secs[j:j + 3]) < 0.25: say(f"{shots[j]['id']} to {shots[j + 2]['id']}: three shots of the same length in a row")
    want = number(plan.get("length"))
    if want and not voiced and abs(sum(secs) - want) > want * 0.25: say(f"the shots add up to {sum(secs):.0f} s and you aimed for {want:.0f} s")
    hero = plan.get("hero", "").lower()
    if hero and "turn" in beats and not paper:
        near = [s for s, b in zip(shots, beats) if b in ("turn", "payoff") and s["who"][:1] == [hero] and s.get("shot", s.get("view", "")).lower() in ("close", "face", "eyes")]
        if not near: say(f'no close picture of {hero} at the turn or after it: we have to see it reach them ("shot: close" or "face")')
    return out


def cmd_plan(folder, quiet=False):
    plan, story, shots = read(folder)
    if paper_style(story): probs = plan_problems(plan, shots, paper=True) + paper_problems(folder, story, shots)
    else: probs = plan_problems(plan, shots, any(l.lower().startswith("script:") for l in story))
    for p in probs: print("PLAN: " + p)
    if probs:
        print(f"{len(probs)} things to fix in director.txt.")
        sys.exit(1)
    if not quiet: print(f"Plan passes the counted checks: {len(shots)} shots. Now: director.py build {folder}")
    return plan, story, shots


def phrases(text):
    """A script cut into phrases of 7 words or fewer, at its own marks where it can."""
    out = []
    for sentence in re.split(r"(?<=[.!?\u0964])\s+|\n", text):
        words = sentence.split()
        while len(words) > 7:
            marks = [k for k in range(3, min(8, len(words) - 2)) if words[k - 1][-1] in ",;:-"]
            k = marks[-1] if marks else min(6, (len(words) + 1) // 2)
            out.append(words[:k])
            words = words[k:]
        if words: out.append(words)
    return out


def cmd_new(folder, style=None, script=None):
    path = os.path.join(folder, "director.txt")
    if os.path.exists(path): die(f"{path} is there already")
    if style not in (None, "paper"): die('the third word is "paper" (or left out)')
    if script and not os.path.exists(script): die(f"no such script: {script}")
    os.makedirs(folder, exist_ok=True)
    if style == "paper":
        cut = phrases(open(script, encoding="utf-8").read()) if script else []
        body, total = "", 0.0
        for k, w in enumerate(cut):
            d = round(min(2.6, max(1.4, 0.34 * len(w) + 0.5)), 1)
            total += d
            half = len(w) // 2
            line = " ".join(w[:half]) + " / " + " ".join(w[half:]) if half else " ".join(w)
            body += PAPER_SHOT % ("hook" if k == 0 else "", line, d)
        if script:
            dst = os.path.join(folder, "script.txt")
            if os.path.abspath(script) != os.path.abspath(dst): shutil.copyfile(script, dst)
        head = PAPER_TEMPLATE % ("script: script.txt   # the plan fails if the lines stop saying its words\n" if script else "", round(total) if script else 20)
        open(path, "w", encoding="utf-8").write(head + (body or PAPER_SHOT % ("hook", "first words / *key* word", 1.8)))
        print(f"Write {path}. {len(cut)} lines cut from the script. Fill the plan, then each shot's beat, tension, why and picture." if script else f"Write {path}. Decide the story first (references/director.md), then one shot per spoken line.")
        return
    open(path, "w", encoding="utf-8").write(TEMPLATE)
    print(f"Write {path}. With a script: keep its words, one shot or more per line. With an idea: decide the story first (see references/director.md).")


def lit_beats(story, shots):
    """The turn and the payoff get a rim light, unless the story or the shot says otherwise."""
    top = story[:next((i for i, l in enumerate(story) if l.lower().startswith("shot")), len(story))]
    if any(l.lower().startswith("rim:") for l in top): return story  # the film's own choice holds everywhere
    out, k = [], 0
    for line in story:
        out.append(line)
        if line.lower().startswith("shot"):
            s = shots[k]; k += 1
            if s.get("beat", "").lower() in ("turn", "payoff") and "rim" not in s: out.append("rim: on")
    return out


def paper_text(story, shots):
    top = [l for l in story[:next((i for i, l in enumerate(story) if l.lower().startswith("shot")), len(story))] if l.split(":")[0].strip().lower() in ("title", "music", "mascot")]
    body = "".join("\n" + "".join(f"{k}: {s[k]}\n" for k in ("line", "picture", "seconds", "sound", "arrive", "hush") if s.get(k)) for s in shots)
    return "# written by director.py from director.txt: change that file, not this one\n" + "\n".join(top) + "\n" + body


def cmd_build(folder):
    plan, story, shots = cmd_plan(folder, quiet=True)
    if paper_style(story):
        open(os.path.join(folder, "paper.txt"), "w", encoding="utf-8").write(paper_text(story, shots))
        r = subprocess.run([sys.executable, os.path.join(HERE, "paper.py"), "build", folder])
        if r.returncode not in (0, 3): sys.exit(r.returncode)
        print(f"Fix any LOOK above in director.txt and build again. Then: director.py review {folder}")
        return
    # a director's film starts lit: a fade from black throws the first second away
    if not any(l.lower().startswith("open:") for l in story): story = ["open: cut"] + story
    story = lit_beats(story, shots)
    open(os.path.join(folder, "story.txt"), "w", encoding="utf-8").write("# written by director.py from director.txt: change that file, not this one\n" + "\n".join(("\n" + l if l.lower().startswith("shot") else l) for l in story) + "\n")
    r = subprocess.run([sys.executable, os.path.join(HERE, "story.py"), "build", os.path.join(folder, "story.txt")])
    if r.returncode: sys.exit(r.returncode)
    print(f"Fix any warning above in director.txt and build again. Then: director.py review {folder}")


def stamp(folder):
    return hashlib.sha256(b"".join(open(os.path.join(folder, f), "rb").read() for f in ("director.txt", "film.json"))).hexdigest()[:16]


def state_of(folder):
    p = os.path.join(folder, "out", "director_state.json")
    return json.load(open(p)) if os.path.exists(p) else {"round": 0, "reviewed": None, "judged": None, "verdict": None}


def keep(folder, st):
    json.dump(st, open(os.path.join(folder, "out", "director_state.json"), "w"), indent=1)


def loudness(path, spans):
    """Average level in dB of each span of a 24-bit WAV."""
    import wave
    import numpy as np
    with wave.open(path) as w:
        rate, ch = w.getframerate(), w.getnchannels()
        b = np.frombuffer(w.readframes(w.getnframes()), np.uint8).reshape(-1, 3)
    x = ((b[:, 0].astype(np.int32) | b[:, 1].astype(np.int32) << 8 | b[:, 2].astype(np.int32) << 16) << 8 >> 8).reshape(-1, ch).astype(np.float64) / (1 << 23)
    out = []
    for a, b_ in spans:
        part = x[int(a * rate):int(b_ * rate)]
        out.append(float(20 * np.log10(np.sqrt((part ** 2).mean()) + 1e-9)) if len(part) else -99.0)
    return out


def cmd_review(folder):
    import numpy as np
    from PIL import Image, ImageDraw
    import film as F
    plan, story, shots = read(folder)
    path = os.path.join(folder, "film.json")
    if not os.path.exists(path): die(f"build first: director.py build {folder}")
    if os.path.getmtime(path) < os.path.getmtime(os.path.join(folder, "director.txt")): die("director.txt changed after the build: build again")
    q = F.load(path)
    fps = q["fps"]
    spans = [(a / fps, b / fps) for a, b, _ in q["shots"]]
    W, H, N, head = 216, 384, 6, 44
    rows, flags, levels = [], [], None
    ends = []
    paper = paper_style(story)
    for k, (a, b, _) in enumerate(q["shots"]):
        first, last = a, b - 1
        if paper:  # a swipe or tear still holds the shot before, and the last shot fades to black: measure between
            if k: first = a + min(6, (b - a) // 4)
            if k == len(q["shots"]) - 1: last = max(first, b - 12)
        frames = [F.one(q, int(round(first + (last - first) * i / (N - 1))), (W, H)).convert("RGB") for i in range(N)]
        grey = [np.asarray(f.convert("L"), np.float32) for f in frames]
        s = shots[k] if k < len(shots) else {"id": f"s{k + 1}", "wants": {}}
        sid = s["id"]
        light = float(np.mean([g.mean() for g in grey]))
        motion = float(np.mean([np.abs(x - y).mean() for x, y in zip(grey, grey[1:])]))
        if light < 22: flags.append(f"{sid}: very dark (mean brightness {light:.0f} of 255). Can the face still be read?")
        if motion < 1.2 and (b - a) / fps > 1.4: flags.append(f"{sid}: almost nothing changes on screen for {(b - a) / fps:.1f} s. Meant as a hold? Then say so")
        if ends and np.abs(ends[-1] - grey[0]).mean() < 7: flags.append(f"{sid}: looks nearly the same as the end of the shot before: the cut reads as a glitch")
        ends.append(grey[-1])
        row = Image.new("RGB", (W * N, H + head), (18, 18, 20))
        for i, f in enumerate(frames): row.paste(f, (i * W, head))
        d = ImageDraw.Draw(row)
        wants = f"{s.get('line', '')}  |  {s.get('picture', '')}" if paper else "; ".join(f"{k2} wants {v}" for k2, v in s["wants"].items())
        d.text((8, 6), f"{sid}  {s.get('beat', '')}  tension {s.get('tension', '?')}  {(b - a) / fps:.1f} s  |  {s.get('why', '')}"[:200], fill=(255, 255, 255))
        d.text((8, 24), (wants + ("  |  words: " + s["caption"] if "caption" in s else ""))[:200], fill=(190, 200, 255))
        rows.append(row)
        print(f"drawn {sid}", flush=True)
    sheet = Image.new("RGB", (W * N, sum(r.height + 6 for r in rows)), (0, 0, 0))
    y = 0
    for r in rows:
        sheet.paste(r, (0, y))
        y += r.height + 6
    od = os.path.join(folder, "out")
    os.makedirs(od, exist_ok=True)
    sheet.save(os.path.join(od, "review.jpg"), quality=88)
    if q["film"].get("sound"):
        try:
            import sound
            wav, _ = sound.make(q)
            if wav: levels = loudness(wav, spans)
        except (RuntimeError, ImportError) as e:
            flags.append(f"sound could not be made here ({e}): the film will be silent unless this is fixed")
    if levels:
        for k, s in enumerate(shots[:len(levels)]):
            others = [l for j, l in enumerate(levels) if j != k]
            if s.get("hush", "").lower() == "yes" and levels[k] > sum(others) / len(others) - 4: flags.append(f"{s['id']}: marked hush but not quieter than the rest ({levels[k]:.0f} dB): a sound in it is filling the silence")
        print("loudness per shot, dB: " + "  ".join(f"{s['id']} {l:.0f}" for s, l in zip(shots, levels)))
    st = state_of(folder)
    st["reviewed"] = stamp(folder)
    st["flags"] = flags
    keep(folder, st)
    rnd = st["round"] + 1
    lines = [f"# Round {rnd} of {ROUNDS}. First OPEN out/review.jpg and out/sheet.jpg and look. Then score each line 1 to 5.",
             "# 5 = you would not change it. 3 = it works but is ordinary. 1 = it fails.",
             "# Write:   name: score | which shots (s1, s2 ...) and what you saw | fix: what you will change (needed under 4)",
             ""]
    for name, q_ in (PAPER_CRITERIA if paper else CRITERIA): lines += [f"# {q_}", f"{name}:"]
    if flags:
        lines += ["", "# Measured. Fix each one, or keep it on purpose:  accept s3: why it is meant"]
        lines += ["# " + f for f in flags]
    open(os.path.join(od, "score.txt"), "w", encoding="utf-8").write("\n".join(lines) + "\n")
    for f in flags: print("MEASURED: " + f)
    print(f"Now open {od}/review.jpg and {od}/sheet.jpg, fill {od}/score.txt honestly, then: director.py judge {folder}")


def cmd_judge(folder):
    st = state_of(folder)
    if not st["reviewed"] or st["reviewed"] != stamp(folder): die("the film changed since the last review (or was never reviewed): director.py review first")
    if st["judged"] == st["reviewed"]: die("this version is judged already. Change the film, build and review again, or deliver")
    path = os.path.join(folder, "out", "score.txt")
    scores, accepted = {}, {}
    names = [c[0] for c in (PAPER_CRITERIA if paper_style(read(folder)[1]) else CRITERIA)]
    for raw in open(path, encoding="utf-8"):
        s = raw.strip()
        if not s or s.startswith("#") or ":" not in s: continue
        key, val = (x.strip() for x in s.split(":", 1))
        if key.startswith("accept "): accepted[key.split()[1]] = val; continue
        if key not in names: die(f'score.txt: "{key}" is not one of: {", ".join(names)}')
        parts = [p.strip() for p in val.split("|")]
        if not parts[0].isdigit() or not 1 <= int(parts[0]) <= 5: die(f'score.txt: "{key}:" needs a score 1 to 5, then | what you saw')
        score = int(parts[0])
        note = parts[1] if len(parts) > 1 else ""
        if len(note.split()) < 4 or not re.search(r"\bs\d+\b", note): die(f'score.txt: "{key}": name the shot (s1, s2 ...) and say what you saw in it')
        fix = next((p[4:].strip() for p in parts[2:] if p.lower().startswith("fix:")), "")
        if score < 4 and len(fix.split()) < 3: die(f'score.txt: "{key}" scores {score}: add | fix: what you will change')
        scores[key] = (score, note, fix)
    missing = [n for n in names if n not in scores]
    if missing: die("score.txt: no score yet for " + ", ".join(missing))
    if all(v[0] == 5 for v in scores.values()): die("ten fives is not a review. Open the pictures again and find the weakest shot")
    low = {k: v for k, v in scores.items() if v[0] < 4}
    unanswered = [f for f in st.get("flags", []) if f.split(":")[0] not in accepted]
    st["round"] += 1
    st["judged"] = st["reviewed"]
    st["scores"] = scores
    st["open"] = unanswered
    st["accepted"] = accepted
    if not low and not unanswered: st["verdict"] = "PASS"
    elif st["round"] >= ROUNDS: st["verdict"] = "FINAL"
    else: st["verdict"] = "FIX"
    keep(folder, st)
    for k, (v, note, fix) in low.items(): print(f"FIX {k} ({v}/5): {fix}")
    for f in unanswered: print(f"FIX measured: {f}")
    if st["verdict"] == "PASS": print(f"Good enough (round {st['round']}). Now: director.py deliver {folder}")
    elif st["verdict"] == "FINAL": print(f"That was round {ROUNDS}: stop polishing. What is still weak goes into the delivery note. Now: director.py deliver {folder}")
    else: print(f"Round {st['round']} of {ROUNDS}. Change director.txt for the weakest first, then build, review, judge.")


def cmd_deliver(folder):
    plan, story, shots = read(folder)
    st = state_of(folder)
    if st["verdict"] not in ("PASS", "FINAL"): die("not ready: review and judge until it passes or the rounds run out")
    if st["judged"] != stamp(folder): die("the film changed after it was judged: build, review and judge it again")
    od = os.path.join(folder, "out")
    slug = re.sub(r"[^a-z0-9]+", "_", plan.get("logline", "film").lower())[:0] or "final"
    title = next((l.split(":", 1)[1].strip() for l in story if l.lower().startswith("title:")), "")
    slug = re.sub(r"[^a-z0-9]+", "_", title.lower()).strip("_") or slug
    mp4 = os.path.join(od, slug + ".mp4")
    r = subprocess.run([sys.executable, os.path.join(HERE, "film.py"), "render", os.path.join(folder, "film.json"), "--out", mp4])
    if r.returncode: die("the render stopped. Run deliver again: finished pieces are kept")
    weak = [f"{k} {v}/5: {note}" for k, (v, note, fix) in st.get("scores", {}).items() if v < 4] + st.get("open", [])
    lines = [f"{title or slug}: {mp4}", f"Review rounds used: {st['round']} of {ROUNDS} ({'passed its own review' if st['verdict'] == 'PASS' else 'stopped at the round limit'}).",
             "Scores (self-given): " + ", ".join(f"{k} {v[0]}" for k, v in st.get("scores", {}).items()),
             "Still weak:"] + ["- " + w for w in weak or ["nothing scored under 4; the lowest were " + ", ".join(k for k, v in st["scores"].items() if v[0] == min(x[0] for x in st["scores"].values()))]]
    if st.get("accepted"): lines += ["Kept on purpose:"] + [f"- {k}: {v}" for k, v in st["accepted"].items()]
    if paper_style(story): lines += ["This style: no voice is made, one keeper with still poses, and print on the paper rolls is only marks."]
    lines += ["Not checked: nobody has listened to the sound; the scores are the maker's own.", "Posting or sending it anywhere needs the person's yes."]
    open(os.path.join(od, "DELIVERY.txt"), "w", encoding="utf-8").write("\n".join(lines) + "\n")
    print("\n".join(lines))


def main():
    cmds = {"new": cmd_new, "plan": cmd_plan, "build": cmd_build, "review": cmd_review, "judge": cmd_judge, "deliver": cmd_deliver}
    if len(sys.argv) < 3 or sys.argv[1] not in cmds or (len(sys.argv) > 3 and (sys.argv[1] != "new" or len(sys.argv) > 5)): sys.exit(__doc__)
    cmds[sys.argv[1]](*sys.argv[2:])


if __name__ == "__main__":
    main()
