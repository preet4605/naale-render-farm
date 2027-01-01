"""The camera language: words, ready-made shot recipes per genre and story beat, an auto camera that picks from them,
and a check for camera work that repeats itself. story.py uses the words; film.py check uses the last part.

A shot's camera is put together from at most one word of each group, or from one recipe plus words that change it:
    camera: watcher
    camera: low, wide_lens, push_in
    camera: dread, right_third, through_bars"""

# ------------------------------------------------------------------ words, by group
# move -> (engine move, strength)
MOVES = {"still": None, "creep": ("creep_in", 0.5), "push_in": ("dolly_in", 0.55), "pull_out": ("dolly_out", 0.5), "slide_left": ("truck_left", 0.3), "slide_right": ("truck_right", 0.3), "circle_left": ("orbit_left", 0.4), "circle_right": ("orbit_right", 0.4), "spin": ("orbit_right", 1.5),
         "rise": ("crane_up", 0.35), "come_down": ("crane_down", 0.4), "handheld": ("handheld", 0.6), "sudden_zoom": ("snap_zoom", 0.45), "hit": ("impact", 1.0), "tilted": ("dutch", 0.6), "slow_zoom": ("zoom_in", 0.5), "zoom_out": ("zoom_out", 0.5), "dolly_zoom": ("dolly_zoom", 0.5),
         "tilt_up": ("tilt_up", 0.7), "tilt_down": ("tilt_down", 0.7), "pan_left": ("pan_left", 0.6), "pan_right": ("pan_right", 0.6), "reveal_left": ("reveal_left", 0.8), "reveal_right": ("reveal_right", 0.8), "whip_pan": ("whip_pan", 1.0), "focus_shift": ("focus", 1.0)}
ANGLES = {"eye_level": 0.0, "low": -15.0, "worm": -34.0, "high": 25.0, "top_down": 62.0, "low_angle": -15.0, "high_angle": 25.0}
ROLLS = {"level": 0.0, "dutch_left": -11.0, "dutch_right": 11.0}
LENSES = {"normal_lens": None, "wide_lens": 48.0, "long_lens": 16.0}
SIDES = {"front": 0.0, "three_quarter": 36.0, "profile": 76.0, "back_view": 152.0}
FRAMING = {"centre": 0.0, "left_third": -1.0, "right_third": 1.0}
THROUGH = {"through_nothing": None, "through_door": "door", "through_window": "window", "through_bars": "bars", "through_leaves": "leaves", "through_curtain": "curtain"}
GROUPS = [("move", MOVES), ("angle", ANGLES), ("roll", ROLLS), ("lens", LENSES), ("side", SIDES), ("framing", FRAMING), ("through", THROUGH)]


def R(view, move="creep", angle="eye_level", lens="normal_lens", side="three_quarter", framing="centre", through="through_nothing", roll="level", why=""):
    return dict(view=view, move=move, angle=angle, lens=lens, side=side, framing=framing, through=through, roll=roll, why=why)


# ------------------------------------------------------------------ recipes: one word for a whole shot
RECIPES = {
    # horror
    "omen": R("wide", "come_down", "high", "wide_lens", "front", "right_third", why="where we are, and that it is wrong"),
    "watcher": R("full", "creep", "eye_level", "long_lens", "three_quarter", "left_third", "through_door", why="someone is watching from hiding"),
    "stalked": R("full", "slide_left", "low", "normal_lens", "three_quarter", "right_third", "through_leaves", why="followed, not knowing it"),
    "dread": R("close", "push_in", "eye_level", "long_lens", "three_quarter", "left_third", why="a thought lands and grows"),
    "looming": R("medium", "creep", "low", "wide_lens", "front", why="a thing too big and too near"),
    "trapped": R("full", "creep", "high", "wide_lens", "three_quarter", "left_third", "through_bars", why="small, with no way out"),
    "wrong": R("close", "dolly_zoom", "eye_level", "normal_lens", "front", roll="dutch_left", why="the world tips"),
    "jumpscare": R("face", "sudden_zoom", "eye_level", "normal_lens", "front", roll="dutch_right", why="the scare itself"),
    "eyes_only": R("eyes", "push_in", "eye_level", "long_lens", "front", why="terror, and nothing else in the picture"),
    "behind_you": R("medium", "creep", "eye_level", "normal_lens", "front", "right_third", "through_curtain", why="room is left for what comes"),
    # action
    "arrival": R("full", "push_in", "low", "wide_lens", "three_quarter", why="someone to be reckoned with walks in"),
    "hero": R("medium", "push_in", "low", "wide_lens", "three_quarter", "left_third", why="power"),
    "showdown": R("full", "slide_right", "low", "long_lens", "profile", why="two sides, measured"),
    "standoff": R("eyes", "still", "eye_level", "long_lens", "front", why="the moment before"),
    "blow": R("full", "hit", "low", "wide_lens", "three_quarter", roll="dutch_right", why="contact"),
    "chase": R("full", "handheld", "eye_level", "wide_lens", "three_quarter", "right_third", why="running with them"),
    "whirl": R("full", "spin", "low", "normal_lens", "three_quarter", why="a turning point in a fight"),
    "victory": R("full", "rise", "low", "wide_lens", "front", why="it is over and they stand"),
    # comedy
    "punchline": R("face", "sudden_zoom", "eye_level", "normal_lens", "front", why="the joke lands on a face"),
    "awkward": R("full", "still", "eye_level", "normal_lens", "front", why="dead centre, nothing moves, it hurts"),
    "surprise": R("medium", "sudden_zoom", "high", "wide_lens", "three_quarter", why="something unexpected"),
    "sneaky": R("full", "slide_right", "eye_level", "long_lens", "three_quarter", "left_third", "through_leaves", why="up to something"),
    "tiny": R("medium", "creep", "high", "wide_lens", "three_quarter", why="made to feel small"),
    "proud": R("medium", "slow_zoom", "low", "wide_lens", "three_quarter", "right_third", why="far too pleased with themselves"),
    # drama
    "memory": R("full", "creep", "eye_level", "long_lens", "three_quarter", "right_third", "through_window", why="looking back"),
    "confession": R("close", "creep", "eye_level", "long_lens", "three_quarter", "left_third", why="something true is said"),
    "lonely": R("wide", "pull_out", "high", "normal_lens", "three_quarter", "right_third", why="alone in a big place"),
    "reunion": R("medium", "circle_left", "eye_level", "normal_lens", "three_quarter", why="people come together"),
    "decision": R("close", "push_in", "low", "normal_lens", "profile", "right_third", why="a mind is made up"),
    "warmth": R("medium", "slide_left", "eye_level", "long_lens", "three_quarter", "left_third", why="a quiet good moment"),
    # any story
    "establish": R("wide", "push_in", "high", "wide_lens", "front", why="where we are"),
    "talk": R("over", "slide_right", why="one speaks, one listens"),
    "reaction": R("close", "creep", "eye_level", "long_lens", "three_quarter", "right_third", why="what it did to them"),
    "walk_up": R("medium", "slide_left", "low", "normal_lens", "three_quarter", "left_third", why="a plain beat, seen from a little below"),
    "gone": R("wide", "rise", "high", "normal_lens", "front", why="the last picture"),
    "last_look": R("face", "push_in", "eye_level", "long_lens", "front", why="they look at us as it ends"),
    "pov": R("pov", "handheld", side="front", why="we are them"),
}

# genre -> beat -> recipes, best first
BEATS = {
    "horror": {"first": ["omen", "watcher", "stalked"], "last": ["last_look", "gone", "jumpscare"], "blow": ["blow", "jumpscare"], "shock": ["jumpscare", "wrong", "eyes_only"], "fear": ["dread", "watcher", "trapped", "behind_you", "eyes_only", "stalked"], "talk": ["talk", "behind_you", "confession"], "sad": ["confession", "lonely"], "happy": ["behind_you", "warmth"], "plain": ["stalked", "looming", "behind_you", "watcher", "trapped"]},
    "action": {"first": ["arrival", "establish", "showdown"], "last": ["victory", "hero", "gone"], "blow": ["blow", "whirl", "showdown"], "shock": ["surprise", "wrong"], "fear": ["looming", "standoff", "reaction"], "talk": ["talk", "standoff", "showdown"], "sad": ["decision", "lonely"], "happy": ["hero", "proud"], "plain": ["hero", "showdown", "chase", "walk_up", "standoff"]},
    "comedy": {"first": ["establish", "awkward", "sneaky"], "last": ["punchline", "proud", "gone"], "blow": ["blow", "surprise"], "shock": ["surprise", "punchline"], "fear": ["tiny", "reaction"], "talk": ["talk", "awkward", "warmth"], "sad": ["tiny", "lonely"], "happy": ["punchline", "proud", "warmth"], "plain": ["sneaky", "awkward", "proud", "tiny", "walk_up"]},
    "drama": {"first": ["establish", "memory", "lonely"], "last": ["last_look", "gone", "lonely"], "blow": ["blow", "reaction"], "shock": ["reaction", "wrong"], "fear": ["reaction", "dread", "tiny"], "talk": ["talk", "confession", "warmth", "decision"], "sad": ["confession", "lonely", "decision", "memory"], "happy": ["reunion", "warmth"], "plain": ["walk_up", "memory", "warmth", "decision"]},
}


def genre(horror, action, comedy):
    return "horror" if horror else "action" if action else "comedy" if comedy else "drama"


def beat(i, n, feels, foes, says):
    f = set(feels)
    if foes: return "blow"
    if "shock" in f: return "shock"
    if i == 0: return "first"
    if i == n - 1: return "last"
    if says: return "talk"
    if f & {"scared", "evil"}: return "fear"
    if f & {"sad", "cry"}: return "sad"
    if f & {"happy", "laugh", "grin", "smirk"}: return "happy"
    return "plain"


def parse(value):
    """"watcher, low" -> the words as a spec. Returns (spec, named groups) or raises ValueError with what to write."""
    words = [w.strip().lower().replace(" ", "_") for w in value.split(",") if w.strip()]
    spec, named = {}, set()
    for w in words:
        if w in RECIPES and not any(w in table for _, table in GROUPS):
            if "recipe" in spec: raise ValueError(f'"{spec["recipe"]}" and "{w}" are both whole shots: use one')
            spec["recipe"] = w
            continue
        hit = [g for g, table in GROUPS if w in table]
        if not hit: raise ValueError(w)
        if hit[0] in named: raise ValueError(f'two words for the {hit[0]} in "{value}": use one')
        named.add(hit[0])
        spec[hit[0]] = w
    return spec, named


def choose(genre_, beat_, i, history, allowed):
    """A recipe for this beat that looks unlike the shots before it. `history`: the specs used so far; `allowed`: views."""
    pool = BEATS[genre_][beat_] + BEATS[genre_]["plain"] + ["walk_up", "reaction"]
    used = [h.get("recipe") for h in history]
    prev = history[-2:]
    def score(k, name):
        r = RECIPES[name]
        s = 40 - 3 * k if k < len(BEATS[genre_][beat_]) else -k
        s -= 25 * used.count(name)
        for d, p in enumerate(reversed(prev)):
            w = 2 if d == 0 else 1
            s -= w * (8 * (r["view"] == p["view"]) + 4 * (r["angle"] == p["angle"]) + 3 * (r["move"] == p["move"]) + 3 * (r["lens"] == p["lens"]) + 2 * (r["through"] == p["through"] != "through_nothing"))
        if r["view"] not in allowed: s -= 30
        return s - (i % 3) * 0.1 * k
    return max(enumerate(pool), key=lambda p: (score(*p), -p[0]))[1]


# ------------------------------------------------------------------ is the camera work flat?
def _first(x, point=False):
    """The value a setting starts with: it may be written plainly or as keys [[second, value], ...]."""
    if not isinstance(x, list) or not x or not isinstance(x[0], list): return x
    k = x[0]
    if point: return k[1] if len(k) > 1 and isinstance(k[1], list) else k[1:4]
    return k[1]


def _look_of(shot):
    """What a viewer sees of one shot's camera: size, height, side, lens and move."""
    c = shot.get("cam", {})
    moves = c.get("move") or []
    moves = [moves] if isinstance(moves, (str, dict)) else moves
    move = next((m if isinstance(m, str) else m.get("kind") for m in moves), None)
    fov = _first(c.get("fov", 0)) or 0
    lens = "wide" if fov >= 46 else "long" if 0 < fov <= 20 else "normal"
    if "from" in c:
        f, a = _first(c["from"], True), _first(c.get("at"), True) if isinstance(c.get("at"), list) else None
        if not (isinstance(a, list) and len(a) == 3): a = [0, 1, 0]
        flat = max(0.01, ((f[0] - a[0]) ** 2 + (f[2] - a[2]) ** 2) ** 0.5)
        t = (f[1] - a[1]) / flat
        up = "high" if t > 0.28 else "low" if t < -0.12 else "eye"
        return ("free:" + str(round(sum((x - y) ** 2 for x, y in zip(f, a)) ** 0.5)), up, "", lens, move)
    h = _first(c.get("height", 0))
    a = _first(c.get("angle", 0))
    up = "high" if a > 10 or h > 0.25 or c.get("frame") == "top" else "low" if a < -7 or h < -0.2 else "eye"
    side = _first(c.get("side", 25))
    return (c.get("frame", "medium"), up, "front" if abs(side) <= 25 else "turned" if abs(side) <= 60 else "side", lens, move)


def flat_work(shots):
    """Warnings for camera work that repeats itself. A shot with "ok": ["camera"] is meant as it is."""
    out, looks = [], [_look_of(s) for s in shots]
    meant = ["camera" in s.get("ok", []) for s in shots]
    n = len(shots)
    free = [i for i in range(n) if not meant[i]]
    if len(free) >= 4:
        if all(looks[i][1] == "eye" and looks[i][3] == "normal" and looks[i][2] != "side" and not shots[i].get("cam", {}).get("roll") for i in free):
            out.append("LOOK: camera: every shot is at eye level through the same lens. Give some a low or high angle, a wide or long lens, or a side view (\"Camera\" in FILM.md)")
        if len({looks[i][0] for i in free}) < 2:
            out.append("LOOK: camera: every shot is the same size. Mix wide, medium and close")
    if len(free) >= 5 and all(looks[i][4] is None for i in free):
        out.append("LOOK: camera: the camera never moves. Give the key shots a push, slide, reveal or rise")
    run = 1
    for i in range(1, n):
        same = looks[i][:4] == looks[i - 1][:4] and not meant[i]
        run = run + 1 if same else 1
        if run == 3: out.append(f"LOOK: camera: shots {i - 1} to {i + 1} are framed the same ({looks[i][0]}, {looks[i][1]} level). Change the size, angle or side of one")
    run = 1
    for i in range(1, n):
        same = looks[i][4] and looks[i][4] == looks[i - 1][4] and looks[i][4] != "impact" and not meant[i]
        run = run + 1 if same else 1
        if run == 4: out.append(f"LOOK: camera: shots {i - 2} to {i + 1} all move the same way ({looks[i][4]}). Vary the move, or hold one still")
    return out
