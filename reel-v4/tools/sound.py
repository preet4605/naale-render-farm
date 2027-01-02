#!/usr/bin/env python3
"""Sound for a film, worked out from what happens in it, made with the anime SFX engine in ../sfx.

  python3 tools/sound.py FILM        writes out/soundtrack.wav and out/sound_cues.txt and prints the levels

film.py adds the same track by itself when the film has a "sound" entry:
  "sound": {"music": "drip|battle|tension|victory|none|auto", "effects": true, "seed": 42,
            "cues": [{"at": 3.2, "name": "explosion"}]}
Needs numpy and scipy. Nothing here can be heard by the program: it can only measure levels and times."""
import hashlib, json, os, sys

TOOLS = os.path.dirname(os.path.abspath(__file__))
ENGINE = os.path.dirname(TOOLS)
SFX = os.path.join(ENGINE, "sfx")

MUSIC = ["auto", "drip", "battle", "tension", "victory", "none"]
# extra sounds a film may ask for by name: word -> what the SFX engine is asked to make
NAMED = {"punch": "heavy punch", "slash": "iaido slash", "explosion": "explosion", "power_up": "power up", "beam": "energy beam",
         "sparkle": "sparkle", "magic": "crystal magic", "thunder": "lightning strike", "door": "wooden door creak then slam",
         "creak": "creak", "glass": "glass shatter", "roar": "monster roar", "heartbeat": "heartbeat", "coin": "coin pickup",
         "whoosh": "whoosh", "rumble": "rumble", "gunshot": "gunshot", "alarm": "alarm", "boom": "final blast", "teleport": "flash step", "knock": "knock on a wooden door", "ring": "phone ringing"}
FOOT = (("grass", "grass"), ("snow", "snow"), ("gravel", "gravel"), ("wood", "wood"), ("planks", "wood"), ("metal", "metal"), ("water", "water"), ("sand", "gravel"), ("mud", "gravel"))


def library():
    """The SFX engine, or a message that says what is missing."""
    if not os.path.isdir(SFX): raise RuntimeError("the folder engine/sfx is missing")
    if SFX not in sys.path: sys.path.insert(0, SFX)
    try:
        import numpy, scipy  # noqa: F401
    except ImportError:
        raise RuntimeError("sound needs numpy and scipy: python3 -m pip install numpy scipy")
    import sfx
    from engine.studio import Studio
    from engine.drip import from_prompt
    return sfx, Studio, from_prompt


def shot_times(q):
    return [(a / q["fps"], b / q["fps"]) for a, b, _ in q["shots"]]


def surface(f, shot):
    places = f.get("places", {})
    place = places.get(shot.get("place")) or next(iter(places.values()), {})
    ground = json.dumps(place.get("ground", ""))
    return next((s for word, s in FOOT if word in ground), "concrete")


def cues(q):
    """[(second, what, settings, dB, space)] for everything in the film that should be heard."""
    f = q["film"]
    out = []

    def add(t, what, gain, verb=0.15, **k): out.append((round(max(0.0, t), 3), what, k, gain, verb))

    horror = f.get("look") == "horror"
    for i, (shot, (t0, t1)) in enumerate(zip(f["shots"], shot_times(q))):
        length = t1 - t0
        hits = shot.get("impact") or []
        # a hit on the "impact" key brings its own sound, placed on the exact picture of contact
        for h in hits:
            tc = (q["shots"][i][0] + int(h["t"] * q["fps"] + 0.5)) / q["fps"]
            pw = float(h.get("power", 0.8))
            add(tc - 0.30, "whoosh", -15 + 4 * pw, dur=0.19, lo=400, hi=5000)
            if pw < 0.45:
                add(tc, "body", -8, 0.2)
                add(tc, "strike", -12, 0.2, material="wood")
            else:
                add(tc, "cue", -3 + 3 * pw, 0.25, name="heavy_punch")
                add(tc + 0.012, "boom", -12 + 7 * pw, 0.25, dur=0.6 + 0.6 * pw)
                add(tc + 0.20, "rumble", -19 + 6 * pw, 0.3, dur=0.5 + 0.7 * pw)
        # power moves: a rising charge, the ground breaking, the wave
        for p in shot.get("power") or []:
            do, at, pw = p.get("do"), t0 + float(p.get("t", 0.8)), float(p.get("k", 1.0))
            if do == "charge":
                till = min(t0 + float(p.get("till", length)), t1)
                add(at - 0.10, "cue", -8, 0.35, name="power_up")
                add(at, "rumble", -17, 0.3, dur=max(1.0, till - at))
            elif do == "slam":
                add(at - 0.30, "whoosh", -10, dur=0.19, lo=400, hi=5000)
                add(at, "cue", -2, 0.3, name="heavy_punch")
                add(at + 0.012, "boom", -8 + 3 * pw, 0.3, dur=1.4)
                add(at + 0.05, "cue", -9 + 3 * pw, 0.3, name="final_blast")
                add(at + 0.18, "rumble", -13, 0.35, dur=1.6)
            elif do == "blast":
                add(at - 0.22, "whoosh", -9, dur=0.5, lo=200, hi=6000)
                add(at, "cue", -6 + 3 * pw, 0.35, name="final_blast")
                add(at + 0.012, "boom", -11 + 3 * pw, 0.3, dur=1.0)
            elif do == "glow": add(at, "sparkle", -15, 0.5, dur=1.0)
        # moves bring their own sounds: a blow that lands, one stopped on a guard, one that meets only air, bodies coming down
        moves = shot.get("moves") or []
        def move_file(m):
            try:
                with open(os.path.join(ENGINE, "library", "moves", m.get("do", "") + ".json"), encoding="utf-8") as o: return json.load(o)
            except (OSError, ValueError): return {}
        for m in moves:
            d = move_file(m)
            tc = (q["shots"][i][0] + int(m.get("t", 0) * q["fps"] + 0.5)) / q["fps"]
            kind, pw = d.get("kind"), float(m.get("power", d.get("power", 0.6)))
            answer = {move_file(x).get("kind") for x in moves if x.get("who") == m.get("to") and abs(x.get("t", 0) - m.get("t", 0)) < 0.35}
            if kind in ("strike", "swing"): add(tc - 0.24, "whoosh", -14 + 4 * pw, dur=0.18, lo=400, hi=5000)
            if kind == "strike" and "to" in m and "dodge" not in answer:
                if "guard" in answer: add(tc, "strike", -9, 0.2, material="wood"); add(tc, "body", -11, 0.2)
                elif pw < 0.45: add(tc, "body", -6, 0.2); add(tc, "strike", -11, 0.2, material="wood")
                else:
                    add(tc, "cue", -3 + 3 * pw, 0.25, name="heavy_punch")
                    add(tc + 0.012, "boom", -13 + 7 * pw, 0.25, dur=0.5 + 0.6 * pw)
                    if pw >= 0.9 or m.get("react") == "knockdown": add(tc + 0.62, "body", -6, 0.3); add(tc + 0.62, "boom", -13, 0.3, dur=0.6)
            elif kind == "throw":
                add(tc - 0.45, "body", -14, 0.2); add(tc - 0.05, "whoosh", -10, dur=0.4, lo=200, hi=3000)
                add(tc + 0.50, "body", -4, 0.3); add(tc + 0.50, "boom", -10, 0.3, dur=0.8)
            elif "land" in d: add(tc + d["land"], "body", -6, 0.3); add(tc + d["land"], "boom", -11, 0.3, dur=0.7)
        punched = bool(hits) or bool(moves) or bool(shot.get("power")) or any(len(m) > 1 and m[1] == "jab" for a in shot.get("cast", []) for side in ("left", "right") for m in (a.get(side) if isinstance(a.get(side), list) else []))
        # (a paper film names how every picture arrives, and each arrival but a fade is heard)
        if i and ("in" not in shot or (f.get("stage") == "paper" and shot["in"] != "fade")) and not shot.get("hush"): add(t0 - 0.10, "whoosh", -22, dur=0.24, lo=400, hi=3000)
        for v in shot.get("vfx", []):
            kind, at = v.get("kind"), t0 + v.get("t", 0.0)
            if kind == "halo":
                add(at, "sparkle", -9, 0.4, dur=1.1)
                add(at, "whoosh", -12, dur=0.4)
            elif kind == "pillar":
                add(at, "sample", -9, 0.4, file="braam/unfa_braam_01")
                add(at, "sparkle", -15, 0.5, dur=min(2.0, length))
                add(at, "rumble", -14, dur=max(1.0, length))
            elif kind == "bolt": add(at, "sample", -6, 0.4, file="thunder/thunder_crack_01")
            elif kind in ("burst", "ring") and not punched: add(at, "boom", -8, 0.3)
            elif kind in ("swirl", "rise"): add(at, "sparkle", -16, 0.5, dur=min(1.8, length))
        for e in shot.get("fx", []):
            kind, at = e.get("kind"), t0 + e.get("t", 0.0)
            if kind == "lightning": add(at, "sample", -6, 0.4, file="thunder/thunder_crack_02")
            elif kind == "shake" and not punched: add(at, "boom", -10, 0.25)
            elif kind == "flash": add(at, "whoosh", -15, dur=0.3)
            elif kind == "rain": add(t0, "rain", -20, 0.05, dur=length)
            elif kind == "embers": add(t0, "fire", -22, 0.05, dur=length)
            elif kind == "leaves": add(t0, "wind", -23, 0.05, dur=length)
        if shot.get("hush"):
            # the air goes still too: rain, wind and fire drop far down for this shot
            out = [(a, w, k, g - 16 if w in ("rain", "wind", "fire") and abs(a - t0) < 0.01 else g, v) for a, w, k, g, v in out]
        for e in shot.get("ext", []):
            if e.get("kind") == "debris": add(t0 + 0.05, "rumble", -13, dur=max(1.0, length))
            elif e.get("kind") == "swarm":
                for k in range(int(length / 0.7) + 1): add(t0 + 0.15 + 0.7 * k, "motor", -19, 0.3, dur=0.5, f0=220 + 60 * (k % 3), f1=620)
        if len(shot.get("clay", [])) > 2:
            a, b = shot["clay"][1][0], shot["clay"][-1][0]
            add(t0 + a, "whoosh", -10, 0.3, dur=max(0.3, b - a), lo=200, hi=6000, p0=0.0, p1=0.0)
            add(t0 + b, "bell", -17, 0.4, f=2090, dur=0.7)
        move = shot.get("cam", {}).get("move") or {}
        if move.get("kind") in ("snap_zoom", "impact") and not punched:
            add(t0 + move.get("t", 0.1), "whoosh" if move["kind"] == "snap_zoom" else "boom", -11, 0.2)
        for a in shot.get("cast", []):
            for side in ("left", "right"):
                for m in a.get(side) if isinstance(a.get(side), list) else []:
                    if len(m) > 1 and m[1] == "jab" and not hits:
                        hit = t0 + m[0] + (m[3] if len(m) > 3 else 0.5)
                        add(hit - 0.16, "whoosh", -12, dur=0.2, lo=500, hi=5000)
                        add(hit, "cue", 0, 0.25, name="heavy_punch")
            for m in a.get("do", []):
                at, word = t0 + m[0], m[1]
                if word in ("lunge", "swipe", "grab") and not punched: add(at + 0.25, "whoosh", -13, dur=0.3)
                elif word in ("recoil", "stumble") and not punched: add(at + 0.05, "body", -11, 0.2)
                elif word == "stumble": add(at + 0.5, "step", -13, surface=surface(f, shot))
                elif word == "jump":
                    add(at + 0.25, "whoosh", -17, dur=0.35)
                    add(at + 0.75, "step", -13, surface=surface(f, shot))
                elif word == "stomp": add(at + 0.34, "boom", -10, 0.2, dur=0.7)
                elif word == "clap":
                    for k in range(3): add(at + 0.35 + 0.3 * k, "snap", -14, 0.3)
                elif word == "bang":
                    for k in range(3): add(at + 0.3 + 0.35 * k, "strike", -10, 0.3, material="wood")
            walk = a.get("walk")
            if walk and len(walk) > 1:
                (s0, x0, z0), (s1, x1, z1) = walk[0][:3], walk[-1][:3]
                fast = ((x1 - x0) ** 2 + (z1 - z0) ** 2) ** 0.5 / max(0.1, s1 - s0) > 1.7
                t, gap = s0 + 0.2, 0.30 if fast else 0.52
                while t < min(s1, length):
                    add(t0 + t, "step", -17 if not horror else -14, 0.25, surface=surface(f, shot))
                    t += gap
            if horror and a.get("feel") in ("scared", "shock") and shot.get("cam", {}).get("frame") in ("close", "face", "eyes"):
                add(t0 + 0.2, "heartbeat", -13, 0.1)
                add(t0 + 1.15, "heartbeat", -12, 0.1)
    for o in f.get("overlay", []):
        t0, t1 = o["t"]
        if o.get("kind") == "bubble": add(t0, "tone", -13, 0.1, f0=520, f1=980, dur=0.08)
        elif o.get("kind") == "prompt":
            n = len(o.get("text", ""))
            for k, ch in enumerate(o.get("text", "")):
                at = t0 + 0.15 + 0.07 * k
                if ch != " " and at < t1: add(at, "tone", -23 + (k % 3), 0.0, f0=1700 + 130 * (k % 4), f1=900, dur=0.025)
            add(min(t1 - 0.2, t0 + 0.2 + 0.07 * n), "bell", -14, 0.3, f=1760, dur=0.6)
    end = q["frames"] / q["fps"]
    for c in (f.get("sound") or {}).get("cues", []):
        if c.get("name") not in NAMED: raise RuntimeError(f"sound cue \"{c.get('name')}\" is not known. Choose one of: {', '.join(NAMED)}")
        # in a "hush" shot a small sound stays small; a ring or a knock is there to break the silence
        if c.get("name") not in ("ring", "knock") and any(s.get("hush") and a <= c["at"] < b for s, (a, b) in zip(f["shots"], shot_times(q))): c = dict(c, gain=float(c.get("gain", -6)) - 12)
        if c["name"] == "knock" and c["at"] < end:
            for k in range(3):
                out.append((round(float(c["at"]) + 0.34 * k, 3), "strike", {"material": "wood"}, float(c.get("gain", -6)), 0.25))
                out.append((round(float(c["at"]) + 0.34 * k, 3), "body", {}, float(c.get("gain", -6)) - 5, 0.2))
        elif c["name"] == "ring" and c["at"] < end:
            for burst in (0.0, 0.9):
                for k in range(8): out.append((round(float(c["at"]) + burst + 0.055 * k, 3), "tone", {"f0": 1250 if k % 2 else 950, "f1": 1250 if k % 2 else 950, "dur": 0.05}, float(c.get("gain", -6)) - 6, 0.15))
        elif c["at"] < end: out.append((round(float(c["at"]), 3), "prompt", {"text": NAMED[c["name"]]}, float(c.get("gain", -6)), 0.2))
    return sorted((c for c in out if c[0] < end), key=lambda c: c[0])


def music_for(f):
    """The word for the music when the film leaves it to us."""
    if any("jab" in json.dumps(s.get("cast", [])) or s.get("impact") or s.get("power") for s in f["shots"]): return "battle"
    if f.get("look") == "horror": return "tension"
    return "drip"


def make(q, out=None):
    """Writes the track and returns (path, facts). Made again only when something it depends on changed."""
    sfx, Studio, drip = library()
    import numpy as np
    f = q["film"]
    spec = f.get("sound") or {}
    if set(spec) - {"music", "effects", "seed", "cues"}: raise RuntimeError("\"sound\" takes music, effects, seed and cues")
    music = spec.get("music", "auto")
    if music not in MUSIC: raise RuntimeError(f"music is one of: {', '.join(MUSIC)}")
    if music == "auto": music = music_for(f)
    seed = int(spec.get("seed", 42))
    length = q["frames"] / q["fps"]
    voice = bool(f.get("audio"))
    events = cues(q) if spec.get("effects", True) else []
    od = os.path.join(q["dir"], "out")
    os.makedirs(od, exist_ok=True)
    quiet = [(t0, t1) for shot, (t0, t1) in zip(f["shots"], shot_times(q)) if shot.get("hush")]
    key = hashlib.sha256(json.dumps([events, music, seed, length, voice, quiet, open(__file__, "rb").read().decode()]).encode()).hexdigest()[:16]
    path = out or os.path.join(od, f"sound_{key}.wav")
    if not os.path.exists(path):
        s = Studio(seed=seed, base=SFX)
        if music != "none":
            if music == "drip": bed = drip("chill aura farming drip flute", seed, length)[0]
            else: bed = sfx.fit(sfx.music({"battle": "battle_theme", "tension": "tension_theme", "victory": "victory_sting"}[music], 42), length)
            # the music steps back for a moment whenever something loud happens, so that the hit is heard
            duck = np.ones(len(bed))
            for at, _, _, gain, _ in events:
                if gain < -10: continue
                a, b, c = (int(max(0.0, x) * 48000) for x in (at - 0.08, at + 0.30, at + 0.75))
                duck[a:b] = np.minimum(duck[a:b], 0.30)
                duck[b:c] = np.minimum(duck[b:c], np.linspace(0.30, 1.0, len(duck[b:c])))
            # a held breath: "hush" shots drop the music almost to nothing
            for t0, t1 in quiet:
                a, b, c = (int(max(0.0, x) * 48000) for x in (t0 - 0.12, t0 + 0.05, t1))
                duck[a:b] = np.minimum(duck[a:b], np.linspace(1.0, 0.04, len(duck[a:b])))
                duck[b:c] = np.minimum(duck[b:c], 0.04)
            bed = bed * duck[:, None]
            # under the effects, and well under a speaking voice
            s.add(bed, at=0.0, gain=-21 if voice else -13, verb=0.0, fade_out=min(1.0, length / 6))
        from engine.cues import render_cue
        for at, what, args, gain, verb in events:
            level = gain - (4 if voice else 0)
            if what in ("cue", "prompt", "sample"):
                # these have a wind-up before the sound itself: start early so that the loud part falls on the moment.
                # (The "cue" layer is rendered here because its "name" setting clashes inside Studio.add.)
                x = render_cue(args["name"], 42) if what == "cue" else s.sound(what, **args)
                loud = np.abs(x).max(axis=1)
                lead = int(np.argmax(loud > 0.3 * loud.max())) / 48000
                if lead > at: x = x[int((lead - at) * 48000):]
                s.add(x, at=max(0.0, at - lead), gain=level, verb=verb)
            else: s.add(what, at=at, gain=level, verb=verb, **args)
        if not s.layers: return None, {}
        s.save(path, length=length, loudness=-19.0 if voice else -14.0, reverb_time=1.1)
        gaps = sorted({at for at, what, _, _, _ in events if what == "cue" and any(sh.get("impact") for sh in f["shots"])})
        if gaps: hush(path, gaps)
    return path, {"music": music, "effects": len(events), "events": events, "length": length, "voice": voice}


def hush(path, hits):
    """A short silence just before each hard hit, cut into the finished track, so that the crack stands out."""
    import numpy as np
    import wave
    with wave.open(path) as w:
        rate, ch, frames = w.getframerate(), w.getnchannels(), w.getnframes()
        b = np.frombuffer(w.readframes(frames), np.uint8).reshape(-1, 3)
    x = ((b[:, 0].astype(np.int32) | b[:, 1].astype(np.int32) << 8 | b[:, 2].astype(np.int32) << 16) << 8 >> 8).reshape(-1, ch).astype(np.float64)
    env = np.ones(len(x))
    for t in hits:
        a, b0, c, d = (min(len(x), max(0, int(v * rate))) for v in (t - 0.11, t - 0.085, t - 0.006, t - 0.001))
        for i0, i1, v0, v1 in ((a, b0, 1.0, 0.06), (b0, c, 0.06, 0.06), (c, d, 0.06, 1.0)):
            env[i0:i1] = np.minimum(env[i0:i1], np.linspace(v0, v1, i1 - i0))
    y = np.round(x * env[:, None]).astype(np.int32).reshape(-1)
    out = np.stack([y & 255, (y >> 8) & 255, (y >> 16) & 255], 1).astype(np.uint8)
    with wave.open(path, "wb") as w:
        w.setnchannels(ch); w.setsampwidth(3); w.setframerate(rate); w.writeframes(out.tobytes())


def levels(path):
    """Peak and average level in dB below full scale, and how many samples hit full scale."""
    import numpy as np
    import wave
    with wave.open(path) as w:
        b = np.frombuffer(w.readframes(w.getnframes()), np.uint8).reshape(-1, 3)
        rate, ch = w.getframerate(), w.getnchannels()
    x = ((b[:, 0].astype(np.int32) | b[:, 1].astype(np.int32) << 8 | b[:, 2].astype(np.int32) << 16) << 8 >> 8).reshape(-1, ch) / 2.0 ** 23
    db = lambda v: 20 * np.log10(max(v, 1e-9))
    return {"seconds": len(x) / rate, "peak_db": db(np.abs(x).max()), "average_db": db(np.sqrt((x ** 2).mean())), "clipped": int((np.abs(x) >= 0.9999).sum())}


def main():
    if len(sys.argv) != 2: sys.exit(__doc__)
    sys.path.insert(0, TOOLS)
    import film as F
    q = F.load(sys.argv[1])
    out = os.path.join(q["dir"], "out", "soundtrack.wav")
    if os.path.exists(out): os.replace(out, out[:-4] + "_before.wav")
    try: path, facts = make(q, out)
    except RuntimeError as e: sys.exit(str(e))
    if not path: sys.exit("nothing to hear: music is none and nothing in the film makes a sound")
    lines = [f"{t:7.2f} s  {what} {args.get('name') or args.get('file') or args.get('text') or ''}  {gain} dB" for t, what, args, gain, _ in facts["events"]]
    open(os.path.join(q["dir"], "out", "sound_cues.txt"), "w").write("\n".join(lines) + "\n")
    l = levels(path)
    print(f"{path}: {l['seconds']:.2f} s, music {facts['music']}, {facts['effects']} effects. Peak {l['peak_db']:.1f} dB, average {l['average_db']:.1f} dB, {l['clipped']} clipped samples.")


if __name__ == "__main__": main()
