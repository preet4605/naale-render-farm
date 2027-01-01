#!/usr/bin/env python3
"""A film from a plain list of shots. Every look, position, camera and movement is ready-made: you only choose words.

  python3 tools/story.py list                 every word you may use
  python3 tools/story.py new   myfilm         makes myfilm/story.txt to fill in
  python3 tools/story.py build myfilm/story.txt
        writes myfilm/film.json, checks it, repairs what it can, and draws myfilm/out/sheet.jpg
  Then: python3 tools/film.py draft myfilm/film.json   and   python3 tools/film.py render myfilm/film.json

A word that is not on the list stops the build and says what to write instead."""
import difflib, json, os, re, shutil, subprocess, sys

TOOLS = os.path.dirname(os.path.abspath(__file__))
FILM = os.path.join(TOOLS, "film.py")

SHAPES = {"reel": ([1080, 1920], [544, 960], 0.76), "wide": ([1920, 1080], [960, 544], 0.86), "square": ([1080, 1080], [720, 720], 0.83)}

# ------------------------------------------------------------------ people and animals
def _p(age, sex, hair, top, bottom, shoes, **k): return dict(age=age, sex=sex, skin="wheat", hair=hair, top=top, bottom=bottom, shoes=shoes, **k)

PEOPLE = {
    "girl": _p(8, "f", "plaits black", "frock {c}", "tight cream", "sandals brown"),
    "boy": _p(9, "m", "short black", "tee {c}", "trousers charcoal", "shoes white"),
    "young_woman": _p(23, "f", "long black", "kurta {c}", "loose cream", "sandals brown"),
    "woman": _p(34, "f", "bun black", "sari {c} gold", "loose cream", "sandals brown"),
    "young_man": _p(23, "m", "messy black", "hoodie {c}", "tight denim", "shoes white"),
    "man": _p(40, "m", "neat black", "shirt {c}", "trousers charcoal", "shoes brown", moustache=1),
    "old_woman": _p(70, "f", "bun", "sari {c} maroon", "loose cream", "sandals brown", glasses=True),
    "old_man": _p(72, "m", "short", "kurta {c}", "loose white", "sandals brown", beard=1, moustache=1),
    "ghost_woman": dict(age=45, sex="f", skin="grey", rot=1, hair="long", top="rags {c}", gaunt=1, glow_eyes="#ff3a22", shoes="bare", arms=1.2, fingers=1.4),
    "ghost_child": dict(age=9, sex="f", skin="white", rot=0.6, hair="long black", top="frock {c}", gaunt=0.5, glow_eyes="#bfe8ff", shoes="bare"),
    "demon": dict(age=40, sex="m", height=2.3, build=0.9, skin="red", hair="bald", top="vest {c}", bottom="wrap #3a2320", shoes="bare", wear=["horns charcoal"], fangs=1, claws=True, glow_eyes="#ffb020"),
    # toy figures with an animal head; they stand, talk and act like any person
    "hen": dict(age=9, sex="m", animal="hen", top="sweater {c}", bottom="tight #e8b64a", shoes="bare", wear=["scarf red"]),
    "teddy": dict(age=8, sex="m", animal="teddy", top="sweater {c}", bottom="trousers charcoal", shoes="bare"),
    "bunny": dict(age=8, sex="f", animal="bunny", top="frock {c}", bottom="tight cream", shoes="bare"),
    "king": _p(50, "m", "short black", "armor {c} #454c59 #63d8ff", "loose #20242c", "boots #16181d", moustache=1.8, height=2.1, wear=["crown #3a3f4a", "pauldrons #3b424e"]),
}
COLOUR = {"hen": "yellow", "teddy": "blue", "bunny": "pink", "king": "#232833", "girl": "pink", "boy": "red", "young_woman": "teal", "woman": "maroon", "young_man": "#2c5a46", "man": "blue", "old_woman": "#2f8f7c", "old_man": "ivory", "ghost_woman": "#2a2024", "ghost_child": "#c9ccd2", "demon": "#2a1c22"}
# small bodies: slower walk, lower seat, can be patted on the head
SMALL = ("girl", "boy", "ghost_child", "hen", "teddy", "bunny")
# these keep their own face when the film is in toy style
NOT_TOY = ("ghost_woman", "ghost_child", "demon")
BITES = ["none", "spoon", "lollipop", "straw", "flower"]
HOLDS = ["bowl", "cup", "phone", "books", "gift", "candle", "diya", "lantern", "flashlight", "sword", "staff", "umbrella"]
STYLE = ["normal", "toy"]
ANIMALS = {"dog": "brown", "cat": "grey", "cow": "white brown", "goat": "white", "horse": "brown"}
# metres to leave between an animal and whoever stands beside it
ROOM_FOR = {"dog": 1.0, "cat": 0.8, "goat": 1.2, "cow": 2.0, "horse": 2.0}
COLOURS = ["black", "white", "grey", "red", "maroon", "orange", "saffron", "yellow", "mustard", "green", "olive", "teal", "blue", "navy", "sky", "purple", "pink", "magenta", "brown", "cream", "khaki", "peach", "rust", "beige", "mint", "lavender", "ivory", "denim"]

# ------------------------------------------------------------------ new characters: parts to choose from
HAIRS = ["bald", "buzz", "short", "neat", "curly", "bob", "long", "bun", "ponytail", "plaits", "spiky", "messy", "covered"]
SKINS = ["fair", "light", "wheat", "brown", "dark", "deep", "grey", "green", "blue", "white", "red"]
TOPS = ["tee", "shirt", "kurta", "sweater", "hoodie", "jacket", "suit", "coat", "frock", "sari", "robe", "vest", "armor", "rags", "pinafore"]
BOTTOMS = ["trousers", "loose", "shorts", "skirt", "wrap", "tight"]
SHOES = ["bare", "shoes", "boots", "sandals"]
BUILDS = {"slim": -0.5, "normal": 0.0, "heavy": 0.6}
HEIGHTS = {"short": 0.92, "normal": 1.0, "tall": 1.07}
HEADWEAR = ["cap", "turban", "hood", "helmet", "ribbon", "horns"]
WEAR = ["glasses", "beard", "moustache", "shawl", "scarf", "cape", "backpack", "belt", "tie"] + HEADWEAR
TRAITS = ["hair", "skin", "top", "bottom", "shoes", "build", "height", "wear", "bite", "style"]


def usual_height(d):
    """The height the engine gives this age and sex."""
    if "height" in d: return d["height"]
    age, man = d["age"], d["sex"] == "m"
    grown = 1.74 if man else 1.60
    if age >= 18: return grown - 0.10 * min(1, max(0, (age - 60) / 25.0)) ** 2 * (3 - 2 * min(1, max(0, (age - 60) / 25.0)))
    u = min(1, max(0, (age - 1.5) / 16.0))
    return min(grown, 0.80 + (grown - 0.80) * (u * u * (3 - 2 * u)) ** 0.85)


def trait(line, d, text):
    """One part such as "hair short brown" or "wear turban orange", written into the character."""
    w = text.split()
    key = pick(line, "part of a character", w[0], TRAITS)
    if len(w) < 2: bad(line, f'"{key}" needs a choice after it')
    colour = pick(line, "colour", w[2], COLOURS) if len(w) > 2 else None
    if len(w) > 3: bad(line, f'too many words in "{text}". Write "{key} word colour" and separate parts with commas')
    if key == "hair": d["hair"] = pick(line, "hair style", w[1], HAIRS) + (f" {colour}" if colour else "")
    elif key == "skin": d["skin"] = pick(line, "skin", w[1], SKINS)
    elif key in ("top", "bottom", "shoes"):
        v = pick(line, key, w[1], {"top": TOPS, "bottom": BOTTOMS, "shoes": SHOES}[key])
        old = d.get(key, "").split()
        d[key] = f"{v} {colour or (old[1] if len(old) > 1 else 'brown' if key == 'shoes' else 'charcoal' if key == 'bottom' else 'blue')}"
        if key == "shoes" and v == "bare": d[key] = "bare"
    elif key == "bite": d["bite"] = pick(line, "thing in the mouth", w[1], BITES)
    elif key == "style": d["style"] = pick(line, "style", w[1], STYLE)
    elif key == "build": d["build"] = BUILDS[pick(line, "build", w[1], BUILDS)]
    elif key == "height": d["height"] = round(usual_height(d) * HEIGHTS[pick(line, "height", w[1], HEIGHTS)], 3)
    else:
        v = pick(line, "thing to wear", w[1], WEAR)
        if v in ("beard", "moustache"):
            if d["sex"] != "m" or d["age"] < 16: bad(line, f"a {v} is for a grown man or a monster of that kind")
            d[v] = 1
        elif v == "glasses": d["glasses"] = True
        else:
            worn = list(d.get("wear", []))
            if v in HEADWEAR:
                if any(x.split()[0] in HEADWEAR for x in worn if x.split()[0] != "horns") and v != "horns": bad(line, "one thing on the head at a time")
                if v in ("turban", "cap", "helmet", "hood"): d["hair"] = "short " + (d.get("hair", "").split() + ["black", "black"])[1]
            worn.append(f"{v} {colour}" if colour else v)
            d["wear"] = worn


# ------------------------------------------------------------------ places (all furniture stands behind the actors)
def _room(wall, floor, things): return [{"kind": "room", "at": [0, 0, 1.2], "size": [6.4, 3.0, 10.0], "wall": wall, "floor": floor}] + things
_HOUSE = [{"kind": "window", "at": [-1.7, 1.0, -3.72]}, {"kind": "door", "at": [1.9, 0, -3.72]}, {"kind": "shelf", "at": [0.2, 0, -3.5]}, {"kind": "picture", "at": [-0.6, 1.6, -3.74]}, {"kind": "table", "at": [-2.4, 0, -2.6]}, {"kind": "pot", "at": [2.6, 0, -2.8]}]

PLACES = {
    "room_day": dict(sky="studio", inside=True, night=False, place={"sky": "studio", "inside": True, "exposure": 0.85, "things": _room("plaster cream", "planks", _HOUSE), "lights": [{"at": [-1.6, 2.2, -2.6], "color": "#ffe9c4", "power": 2.0}]}),
    "room_night": dict(night=True, place={"sky": "black", "inside": True, "exposure": 1.0, "things": _room("plaster #6a6f86", "planks", _HOUSE + [{"kind": "bulb", "at": [0.6, 2.6, -1.8], "flicker": 0.2}]), "lights": [{"at": [-1.7, 1.6, -3.2], "color": "#7d9cff", "power": 1.4}]}),
    "corridor_night": dict(night=True, horror=True, place={"sky": "black", "inside": True, "fog": 0.04, "fog_color": "#0b1512", "ground": "tiles #5c6a63 #2b332f", "things": [
        {"kind": "box", "at": [-2.0, 0, -5], "size": [0.2, 2.8, 14], "mat": "plaster #5d6b60 #3b463e"}, {"kind": "box", "at": [2.0, 0, -5], "size": [0.2, 2.8, 14], "mat": "plaster #5d6b60 #3b463e"},
        {"kind": "box", "at": [0, 0, -11.9], "size": [4.2, 2.8, 0.2], "mat": "plaster #5d6b60"}, {"kind": "box", "at": [0, 0, -11.7], "size": [1.2, 2.1, 0.1], "mat": "metal"},
        {"kind": "door", "at": [-1.87, 0, -2.6], "turn": 90}, {"kind": "door", "at": [-1.87, 0, -6.4], "turn": 90}, {"kind": "door", "at": [1.87, 0, -4.6], "turn": -90},
        {"kind": "tube", "at": [0, 2.7, -1.5], "wide": 1.0, "flicker": 0.5}, {"kind": "tube", "at": [0, 2.7, -8.5], "wide": 1.0, "light": "#9fe0c8", "flicker": 0.8}]}),
    "village_day": dict(night=False, place={"sky": "morning", "fog": 0.006, "ground": {"mat": "mud #b08a5e", "hills": 1.2, "hill_size": 18, "flat": 9}, "things": [
        {"kind": "hut", "at": [-3.2, 0, -4.2], "turn": 18, "size": [1.8, 2.0, 1.8]}, {"kind": "tree", "at": [3.6, 0, -5.0], "scale": 1.15}, {"kind": "charpai", "at": [2.2, 0, -2.6], "turn": -12},
        {"kind": "pot", "at": [-2.0, 0, -2.2], "scale": 0.9}, {"kind": "fence", "at": [0.6, 0, -6.8], "size": [9, 0.9, 0.06]}, {"kind": "palm", "at": [-6.5, 0, -10]}, {"kind": "palm", "at": [5.8, 0, -12], "scale": 1.2},
        {"kind": "bush", "scatter": {"count": 16, "area": [26, 0, 26], "clear": 8, "seed": 4}}, {"kind": "mountain", "at": [-16, 0, -46], "mat": "grass"}]}),
    "village_night": dict(night=True, horror=True, place={"sky": "moon", "fog": 0.025, "fog_color": "#1b2440", "ground": {"mat": "mud #6a5a48", "hills": 1.0, "hill_size": 16, "flat": 9}, "things": [
        {"kind": "hut", "at": [-3.2, 0, -4.2], "turn": 18, "size": [1.8, 2.0, 1.8]}, {"kind": "dead_tree", "at": [3.4, 0, -4.6], "scale": 1.2}, {"kind": "well", "at": [2.4, 0, -3.0]},
        {"kind": "fence", "at": [0.6, 0, -6.8], "size": [9, 0.9, 0.06]}, {"kind": "palm", "at": [-6.5, 0, -10]}, {"kind": "lantern", "at": [-2.0, 0, -2.4]},
        {"kind": "bush", "scatter": {"count": 14, "area": [26, 0, 26], "clear": 8, "seed": 7}}]}),
    "street_day": dict(night=False, place={"sky": "day", "ground": "asphalt", "far": 70, "things": [
        {"kind": "building", "at": [-9, 0, -12], "size": [8, 10, 7], "mat": "plaster #c9a27a"}, {"kind": "building", "at": [0.5, 0, -15], "size": [9, 13, 7], "mat": "plaster #9fb0b8"}, {"kind": "building", "at": [10, 0, -12], "size": [8, 9, 7], "mat": "brick"},
        {"kind": "box", "at": [0, 0, -5.4], "size": [60, 0.14, 3.0], "mat": "concrete"}, {"kind": "tree", "at": [-4.2, 0.14, -5.2]}, {"kind": "lamp_post", "at": [3.4, 0.14, -4.4], "turn": 180, "on": False}, {"kind": "cart", "at": [5.4, 0, -4.8]}, {"kind": "bench", "at": [1.6, 0.14, -5.0]}]}),
    "street_night": dict(night=True, fx="rain", place={"sky": "night", "wet": 1, "fog": 0.02, "fog_color": "#1a2440", "ground": "asphalt", "far": 70, "things": [
        {"kind": "building", "at": [-8, 0, -11], "size": [9, 15, 8], "mat": {"color": "#4a4f60", "color2": "#ffb765", "glow": 0.8, "scale": 0.62}}, {"kind": "building", "at": [3, 0, -15], "size": [10, 21, 8], "mat": {"color": "#4a4f60", "color2": "#ffb765", "glow": 0.8, "scale": 0.62}},
        {"kind": "building", "at": [13, 0, -10], "size": [8, 13, 8], "mat": {"color": "#4a4f60", "color2": "#ffb765", "glow": 0.8, "scale": 0.62}}, {"kind": "box", "at": [0, 0, -5.2], "size": [60, 0.14, 3.2], "mat": "concrete"},
        {"kind": "lamp_post", "at": [2.6, 0, -4.2], "turn": 180}, {"kind": "lamp_post", "at": [-6, 0, -4.2], "turn": 180}],
        "lights": [{"at": [-4.6, 3.4, -4.0], "color": "#ff2f7d", "power": 5, "fog": 0.012}, {"at": [5.0, 2.5, -3.6], "color": "#35f0c8", "power": 4, "fog": 0.012}]}),
    "forest": dict(night=False, place={"sky": "overcast", "fog": 0.035, "fog_color": "#8fa89a", "ground": {"mat": "grass", "hills": 1.2, "hill_size": 14, "flat": 7}, "things": [
        {"kind": "tree", "at": [-3.0, 0, -3.6], "scale": 1.3}, {"kind": "pine", "at": [3.2, 0, -4.2], "scale": 1.3}, {"kind": "tree", "scatter": {"count": 34, "area": [34, 0, 34], "clear": 8, "seed": 5, "vary": 0.4}},
        {"kind": "bush", "scatter": {"count": 30, "area": [22, 0, 22], "clear": 5, "seed": 9}}, {"kind": "rock", "at": [2.0, 0, -2.6]}]}),
    "mountain_sunset": dict(night=False, fx="leaves", place={"sky": "sunset", "fog": 0.008, "ground": {"mat": "stone #6b5a52", "hills": 0.9, "hill_size": 7, "flat": 6}, "wind": [1.2, 0, 0.2], "things": [
        {"kind": "mountain", "at": [-26, -4, -62], "scale": 1.5}, {"kind": "mountain", "at": [24, -4, -74], "scale": 1.9}, {"kind": "mountain", "at": [2, -6, -90], "scale": 2.2},
        {"kind": "rock", "scatter": {"count": 20, "area": [26, 0, 20], "clear": 6, "vary": 0.6, "seed": 3}}, {"kind": "dead_tree", "at": [-5.2, 0, -5], "scale": 1.2}, {"kind": "pillar", "at": [4.8, 0, -4.2]}]}),
    "studio": dict(night=False, place={"sky": "studio", "things": []}),
    "old_village": dict(night=False, light="cozy", place={"sky": "overcast", "fog": 0.028, "fog_color": "#93a1ad", "ground": {"mat": {"kind": "stone", "color": "#7d7a70", "color2": "#565650", "scale": 0.8}}, "things": [
        {"kind": "timber_house", "at": [-4.6, 0, -9.5], "turn": 24, "size": [4.2, 2.6, 3.0]}, {"kind": "timber_house", "at": [0.8, 0, -13], "turn": -6, "size": [3.6, 3.4, 3.0], "roof": "tiles #394048"}, {"kind": "timber_house", "at": [5.4, 0, -10], "turn": -28, "size": [4.4, 2.8, 3.0]},
        {"kind": "dead_tree", "at": [-2.8, 0, -7.0], "scale": 0.9}, {"kind": "dead_tree", "at": [3.4, 0, -8.0], "seed": 3}, {"kind": "fence", "at": [2.8, 0, -5.4], "size": [3.0, 0.7, 0.06]}, {"kind": "lantern", "at": [-2.2, 0, -3.2]}, {"kind": "rock", "at": [1.9, 0, -2.6], "scale": 0.5},
        {"kind": "bush", "scatter": {"count": 14, "area": [22, 0, 18], "clear": 6.5, "seed": 11, "vary": 0.6}}, {"kind": "tower", "at": [-7, 0, -20]}, {"kind": "mountain", "at": [14, -6, -60], "mat": "stone #66707a"},
        # a second row of roofs and two church spires in the mist, and clutter by the doors
        {"kind": "timber_house", "at": [-10.5, 0, -18], "turn": 14, "size": [4.6, 3.6, 3.0], "roof": "thatch"}, {"kind": "timber_house", "at": [-3.6, 0, -22], "turn": 4, "size": [4.0, 4.2, 3.0], "roof": "tiles #2f3640"}, {"kind": "timber_house", "at": [9.6, 0, -19], "turn": -16, "size": [4.8, 3.2, 3.0], "roof": "thatch"},
        {"kind": "tower", "at": [6.5, 0, -30], "scale": 1.3}, {"kind": "roof", "at": [6.5, 18.2, -30], "size": [5.4, 6.0, 5.4], "mat": "tiles #2b3340"}, {"kind": "tower", "at": [-16, 0, -36], "scale": 1.1}, {"kind": "roof", "at": [-16, 15.4, -36], "size": [4.6, 5.0, 4.6], "mat": "tiles #2b3340"},
        {"kind": "barrel", "at": [-3.1, 0, -5.6]}, {"kind": "barrel", "at": [-3.7, 0, -5.9], "scale": 0.85}, {"kind": "crate", "at": [4.1, 0, -6.2], "turn": 20}, {"kind": "crate", "at": [-4.6, 0, -6.4], "turn": -15}]}),
    # the earth from above; a shot here needs no person
    "space": dict(night=False, empty=True, place={"sky": "space", "things": [{"kind": "planet", "at": [0, -0.6, 0], "size": 4.6}]}),
}
FX = ["rain", "snow", "dust", "leaves", "fireflies", "embers", "none"]
# ready-made custom effects; they may be joined to the weather: "effect: rain, lightning_strike"
MAGIC = ["magic", "sparkle", "spirit", "ashes", "petals", "blast", "impact", "lightning_strike", "flash", "shake", "halo", "pillar", "debris", "robots", "clay"]
LIGHTS = ["moon_shaft", "sun_shaft", "god_rays", "spotlight", "eerie", "golden", "teal_orange", "neon", "showdown", "cozy", "none"]
TEXTS = ["normal", "gold", "big", "loud", "comic", "ghost", "dark", "phone"]
# comments stack down from the top of the picture, left and right
BUBBLES = [(0.30, 0.07, "#e8962e"), (0.70, 0.135, "#3a8ee8"), (0.32, 0.20, "#d8407a")]
ENDS = {"cut": None, "black": ["fade", 0.5], "snap_black": ["fade", 0.12], "white": ["white", 0.3], "red": ["red", 0.4]}
TIMES = ["normal", "slow", "freeze"]
# things one does to another or in answer to it: they face each other, and the answer comes a moment after
ATTACKS = {"attack", "punch", "grab", "stomp", "shockwave"}
ANSWERS = {"recoil", "stumble", "flinch", "startle", "step_back", "cower", "cry"}

# ------------------------------------------------------------------ views and camera
# view -> engine frame, default camera move
VIEWS = {"wide": ("wide", ("dolly_in", 0.35)), "full": ("full", ("creep_in", 0.5)), "medium": ("waist", ("creep_in", 0.6)), "close": ("close", ("creep_in", 0.5)), "face": ("face", ("creep_in", 0.3)), "over": ("over", ("truck_right", 0.12))}
CAMERA = {"still": None, "push_in": ("dolly_in", 0.55), "pull_out": ("dolly_out", 0.5), "slide_left": ("truck_left", 0.3), "slide_right": ("truck_right", 0.3), "circle_left": ("orbit_left", 0.4), "circle_right": ("orbit_right", 0.4), "rise": ("crane_up", 0.35), "come_down": ("crane_down", 0.35), "handheld": ("handheld", 0.6), "sudden_zoom": ("snap_zoom", 0.45), "hit": ("impact", 1.0), "tilted": ("dutch", 0.6), "low_angle": ("creep_in", 0.4), "high_angle": ("creep_in", 0.4)}
MOOD_LOOK = {"normal": None, "horror": "horror", "happy": "bright", "cartoon": "anime", "dream": "dream", "old": "sepia", "film": "film"}

# ------------------------------------------------------------------ what people do
# one person: word -> (actions in the engine's `do`, pose, arm, shortest shot in seconds)
def _a(do=None, pose=None, arm=None, least=2.0): return (do, pose, arm, least)

ACTIONS = {
    "stand": _a(["breathe"]), "nod": _a(["nod"]), "shake_head": _a(["shake_head"]), "tilt_head": _a(["tilt_head"]), "laugh": _a(["laugh"], least=2.2), "cry": _a(["sob", "wipe_eyes"], least=3.2), "shiver": _a(["shiver"]),
    "flinch": _a(["flinch"]), "startle": _a(["startle"]), "step_back": _a(["step_back"]), "step_forward": _a(["step_forward"]), "look_back": _a(["look_back"], least=2.4), "jump": _a(["jump"]), "clap": _a(["clap"], least=2.2),
    "dance": _a(["dance"], least=3.0), "stomp": _a(["stomp"]), "attack": _a(["lunge"]), "wave": _a(arm="wave"), "point": _a(["nod"], arm="point"), "thumbs_up": _a(["nod"], arm="thumbs_up"), "shush": _a(["tilt_head"], arm="shush"),
    "namaste": _a(pose="namaste"), "think": _a(["tilt_head"], pose="think", least=2.4), "arms_crossed": _a(["shake_head"], pose="cross"), "hands_on_hips": _a(["nod"], pose="hips"), "cheer": _a(["jump"], pose="cheer"),
    "scared_pose": _a(["shiver"], pose="scared"), "cower": _a(["shiver"], pose="cower", least=2.2), "bow": _a(pose="bow", least=2.2), "shrug": _a(["tilt_head"], pose="shrug"), "kneel": _a(["breathe"], pose="kneel", least=2.4),
    "sit": _a(["breathe"], pose="sit"), "sit_down": _a(pose="sit", least=2.8), "stand_up": _a(pose="stand", least=2.8), "read": _a(["nod"], pose="read"), "phone": _a(["nod"], pose="phone"),
    "recoil": _a(["recoil"]), "stumble": _a(["stumble"]), "punch": _a(["swipe"]), "grab": _a(["grab"]), "peek": _a(["peek"], least=2.4), "twitch": _a(["twitch"]),
    "walk_in": _a(least=2.6), "walk_out": _a(least=2.8), "come_closer": _a(least=2.6), "run_in": _a(least=2.0), "run_away": _a(least=2.2),
}
WALKS = {"walk_in", "walk_out", "come_closer", "run_in", "run_away"}
ANIMAL_ACTIONS = ["stand", "nod", "shake_head", "tilt_head", "sniff", "startle", "jump", "attack", "walk_in", "walk_out", "come_closer", "run_in", "run_away"]
# two people together: word -> (distance apart, turned toward each other in degrees, arms of the first, arms of the second)
TOGETHER = {
    # a side hug: shoulder to shoulder, an arm round each other's back (two faces never meet nose to nose)
    "hug": (0.40, 14, (None, "back"), ("back", None)),
    "hold_hands": (0.66, 8, (None, "hand"), ("hand", None)),
    "hand_on_shoulder": (0.50, 25, (None, "shoulder"), (None, None)),
    "pat_back": (0.48, 15, (None, "back"), (None, None)),
    "pat_head": (0.46, 30, (None, "head"), (None, None)),
}
FEELS = ["calm", "happy", "laugh", "sad", "cry", "angry", "scared", "shock", "smirk", "tired", "sleep", "focus", "evil", "disgust", "grin"]

KEYS = ["view", "who", "does", "feels", "says", "caption", "camera", "seconds", "effect", "light", "time", "end", "place", "change", "holds", "comment", "prompt", "sound"]
HEAD_KEYS = ["title", "shape", "place", "mood", "person", "sound", "light", "style", "text", "music"]
MUSIC = ["auto", "drip", "battle", "tension", "victory", "none"]
# extra sounds one shot may ask for (tools/sound.py knows how each is made)
SOUNDS = ["punch", "slash", "explosion", "power_up", "beam", "sparkle", "magic", "thunder", "door", "creak", "glass", "roar", "heartbeat", "coin", "whoosh", "rumble", "gunshot", "alarm", "boom", "teleport"]


class Stop(Exception): pass


def bad(line, msg): raise Stop(f"story line {line}: {msg}")


def pick(line, what, word, allowed):
    w = word.strip().lower().replace(" ", "_")
    if w in allowed: return w
    near = difflib.get_close_matches(w, list(allowed), 1, 0.75)
    bad(line, f'"{word}" is not a {what}.' + (f' Did you mean "{near[0]}"?' if near else "") + f" Choose one of: {', '.join(allowed)}")


# ------------------------------------------------------------------ reading the story
def read(path):
    story = {"title": "", "shape": "reel", "place": None, "mood": "normal", "people": {}, "looks": {}, "sound": None, "shots": [], "light": None, "style": "normal", "text": "normal", "music": "auto", "quiet": False}
    shot = None
    for n, raw in enumerate(open(path, encoding="utf-8"), 1):
        s = raw.strip()
        if not s or s.startswith("#"): continue
        if ":" not in s: bad(n, f'write it as "word: value", not "{s}"')
        key, val = s.split(":", 1)
        key, val = key.strip().lower(), val.split(" #")[0].strip()
        if key == "shot":
            shot = {"line": n, "who": [], "does": [], "feels": [], "says": [], "change": [], "holds": []}
            if val: shot["view"] = (pick(n, "view", val, VIEWS), n)
            story["shots"].append(shot)
            continue
        if shot is None:
            key = pick(n, "setting", key, HEAD_KEYS)
            if not val: bad(n, f'"{key}" needs a value')
            if key == "person":
                if "=" not in val: bad(n, 'write "person: riya = girl" or "person: riya = girl, pink"')
                name, rest = (x.strip() for x in val.split("=", 1))
                name = name.lower()
                if not re.fullmatch(r"[^\s,:=]{1,20}", name) or name in ("cam", "none"): bad(n, "a name is one short word, like riya or dada")
                if name in story["people"]: bad(n, f'"{name}" is already a person')
                parts = [x.strip().lower() for x in rest.split(",")]
                kind = pick(n, "kind of person", parts[0], list(PEOPLE) + list(ANIMALS))
                rest = [x for x in parts[1:] if x]
                colour = pick(n, "colour", rest.pop(0), COLOURS) if rest and rest[0].split()[0] not in TRAITS else None
                if rest and kind in ANIMALS: bad(n, "an animal takes a colour and nothing else")
                story["people"][name] = (kind, colour)
                if kind not in ANIMALS:
                    d = cast_entry(kind, colour)
                    # height before hair, so a turban can set the hair
                    for x in sorted(rest, key=lambda x: x.startswith("wear")): trait(n, d, x)
                    story["looks"][name] = d
            elif key == "shape": story["shape"] = pick(n, "shape", val, SHAPES)
            elif key == "place": story["place"] = pick(n, "place", val, PLACES)
            elif key == "mood": story["mood"] = pick(n, "mood", val, MOOD_LOOK)
            elif key == "light": story["light"] = pick(n, "light", val, LIGHTS)
            elif key == "style": story["style"] = pick(n, "style", val, STYLE)
            elif key == "text": story["text"] = pick(n, "kind of text", val, TEXTS)
            elif key == "music": story["music"] = pick(n, "music", val, MUSIC)
            elif key == "sound" and val.lower() in ("off", "none"): story["quiet"] = True
            elif key == "sound":
                if not os.path.exists(os.path.join(os.path.dirname(os.path.abspath(path)), val)): bad(n, f'no sound file "{val}" beside the story. Put it there or remove this line.')
                story["sound"] = val
            else: story[key] = val
            continue
        # inside a shot: "does riya: nod" or "does: nod"
        words = key.split()
        if words and words[0] in story["people"]: bad(n, f'start the line with what it is: "does {words[0]}: ..." or "says {words[0]}: ..."')
        key = pick(n, "line inside a shot", words[0] if words else "", KEYS)
        who = words[1] if len(words) > 1 else None
        if who and who not in story["people"]: bad(n, f'"{who}" is not a person. People: {", ".join(story["people"]) or "none yet"}')
        if not val: bad(n, f'"{key}" needs a value, or remove the line')
        if key in ("does", "feels") and len(val.split()) == 2 and val.split()[1].lower() in story["people"]:
            word, name = val.split()
            bad(n, f'put the name before the colon: "{key} {name.lower()}: {word}" (the one who does it). For a thing done together, name the doer there.')
        if key in ("does", "feels", "says", "change", "holds"): shot[key].append((who, val, n))
        elif key == "who": shot["who"] = [(x.strip().lower(), n) for x in val.split(",") if x.strip()]
        elif key == "view": shot["view"] = (pick(n, "view", val, VIEWS), n)
        else:
            if key in shot: bad(n, f'this shot already has "{key}"')
            shot[key] = (val, n)
    if not story["place"]: bad(1, f"say where it happens, for example \"place: village_day\". Places: {', '.join(PLACES)}")
    if not story["shots"]: bad(1, 'there is no shot yet. Add "shot: medium" and under it "who: name"')
    if len(story["people"]) > 6: bad(1, "six people at most in one film")
    return story


# ------------------------------------------------------------------ building the film
def changed(line, look, value):
    """"change: top sweater blue, bite lollipop" or "change: bunny, pink": what someone turns into."""
    parts = [x.strip().lower() for x in value.split(",") if x.strip()]
    if not parts: bad(line, "say what changes, like \"change: top sweater blue\" or \"change: bunny\"")
    first = parts[0].replace(" ", "_")
    if first in PEOPLE:
        rest = parts[1:]
        colour = pick(line, "colour", rest.pop(0), COLOURS) if rest and rest[0].split()[0] not in TRAITS else None
        d, parts = cast_entry(first, colour), rest
        if look.get("style") == "toy" and first not in NOT_TOY: d["style"] = "toy"
    else:
        if parts[0].split()[0] not in TRAITS: bad(line, f'"{parts[0]}" is not something to turn into. Write a kind of person ({", ".join(PEOPLE)}) or a part ({", ".join(TRAITS)}) with its choice')
        d = dict(look)
        if "wear" in d: d["wear"] = list(d["wear"])
    for x in parts:
        # a new thing on the head takes the place of the old one
        if x.startswith("wear") and x.split()[1:] and x.split()[1] in HEADWEAR: d["wear"] = [w for w in d.get("wear", []) if w.split()[0] not in HEADWEAR or w.split()[0] == "horns"]
        trait(line, d, x)
    return d


def cast_entry(kind, colour):
    if kind in ANIMALS: return {"kind": kind, "fur": colour or ANIMALS[kind]}
    d = dict(PEOPLE[kind])
    if "wear" in d: d["wear"] = list(d["wear"])
    d["top"] = d["top"].format(c=colour or COLOUR[kind])
    return d


def seconds_for(text): return 0.9 + 0.36 * len(text.split())


def lines_of(text):
    """Breaks a long caption into two lines."""
    w = text.split()
    if len(text) <= 22 or len(w) < 2 or " / " in text: return text
    i = min(range(1, len(w)), key=lambda i: abs(len(" ".join(w[:i])) - len(" ".join(w[i:]))))
    return " ".join(w[:i]) + " / " + " ".join(w[i:])


# how long each small action keeps a body visibly moving (a tilted head is held, so it counts only for the way there)
TAKES = {"nod": 0.8, "shake_head": 1.0, "tilt_head": 0.5, "breathe": 0.3}


def fill(a, length, is_animal, i):
    """No stretch of more than a second and a half in which someone does nothing at all."""
    busy = [(m[0], m[0] + TAKES.get(m[1], 1.5)) for m in a.get("do", [])]  # talking moves only the mouth
    if "walk" in a: busy.append((a["walk"][0][0], a["walk"][-1][0]))
    k, at = 0, 0.0
    while at < length - 1.1:
        ahead = [b for b in busy if b[1] > at]
        start = min((b[0] for b in ahead), default=length)
        if start - at > 1.1:
            last = max(a.get("do", [[-1, ""]]))[1]
            word = "nod" if last == "tilt_head" and not is_animal else "tilt_head"
            t = round(at + 0.4, 2)
            a.setdefault("do", []).append([t, word])
            busy.append((t, t + TAKES[word]))
            k += 1
            continue
        at = max([b[1] for b in ahead if b[0] <= at + 1.1], default=at + 1.1)
    if "do" in a: a["do"].sort(key=lambda m: m[0])


def effects(shot, words, actors, who, length, notes):
    """The weather and the made-up effects of one shot."""
    fx, vfx, ext = [], [], []
    spot = {a["who"]: a.get("at") or a["walk"][-1][1:] for a in actors}
    ax, az = spot[who[0]] if who else (0.0, 0.0)
    bx, bz = spot[who[-1]] if who else (0.0, 0.0)  # whoever is acted on is named last
    t = round(min(length * 0.4, max(0.15, length - 0.6)), 2)
    for word, line in words:
        kind = pick(line, "effect", word, FX + MAGIC)
        if kind == "none": continue
        if not who and kind in ("magic", "halo"): bad(line, f'"{kind}" needs someone in "who"')
        if kind in FX: fx.append({"kind": kind, "k": 1 if kind in ("rain", "snow") else 0.6})
        elif kind == "magic": vfx += [{"kind": "swirl", "at": who[0], "color": "#c58cff", "count": 110}, {"kind": "rise", "at": [ax, 0, az], "color": "#8fd8ff", "count": 60}]
        elif kind == "sparkle": vfx.append({"kind": "rise", "at": [ax, 0, az], "color": "#ffd76a", "count": 90, "radius": 0.9})
        elif kind == "spirit": vfx.append({"kind": "rise", "at": [ax, 0, az - 0.4], "color": "#bfe8ff", "count": 60, "radius": 1.3, "size": 0.008, "speed": 0.18})
        elif kind == "ashes": vfx.append({"kind": "fall", "at": [0, 0, -0.5], "color": "#9a9a9a", "count": 160, "speed": 0.3})
        elif kind == "petals": vfx.append({"kind": "fall", "at": [0, 0, -0.3], "color": "#ff9ab8", "count": 130, "size": 0.014})
        elif kind == "blast":
            vfx += [{"kind": "ring", "at": [bx, 0.05, bz], "t": t, "radius": 2.2, "color": "#ffb24a"}, {"kind": "burst", "at": [bx, 1.0, bz], "t": t, "color": "#ffb24a", "count": 220, "speed": 4}]
            fx += [{"kind": "flash", "t": t}, {"kind": "shake", "t": t, "k": 1.2}]
        elif kind == "impact":
            vfx.append({"kind": "burst", "at": [round((ax + bx) / 2, 2), 1.15, round((az + bz) / 2 + 0.15, 2)], "t": 0.6 if length > 1.2 else t, "color": "#ffe6b0", "count": 70, "speed": 2.2, "dur": 0.45, "size": 0.007})
            fx.append({"kind": "shake", "t": 0.6 if length > 1.2 else t, "k": 1.0})
        elif kind == "lightning_strike":
            vfx.append({"kind": "bolt", "at": [ax + 0.55, 3.2, az - 1.6], "to": [ax + 0.45, 0, az - 0.9], "t": t, "color": "#a9c8ff"})
            fx.append({"kind": "lightning", "t": t})
        elif kind == "halo": vfx.append({"kind": "halo", "at": who[0], "t": 0.3, "radius": 1.0, "color": "#ffd46a"})
        elif kind == "pillar":
            vfx.append({"kind": "pillar", "at": [ax, 0, round(az - 0.8, 2)], "radius": 0.5, "color": "#ffc060"})
            ext.append({"kind": "debris", "at": [ax, 0, round(az - 0.4, 2)]})
        elif kind == "debris": ext.append({"kind": "debris", "at": [ax, 0, round(az - 0.4, 2)]})
        elif kind == "robots": ext.append({"kind": "swarm", "at": [ax, 2.5, round(az - 3.5, 2)], "count": 40, "spread": [4.6, 2.6, 3]})
        elif kind == "clay": shot["clay"] = [[0, 0], [round(length * 0.35, 2), 0], [round(length * 0.8, 2), 1]]
        elif kind == "flash": fx.append({"kind": "flash", "t": t})
        elif kind == "shake": fx.append({"kind": "shake", "t": t, "k": 1.0})
    if fx: shot["fx"] = fx
    if vfx: shot["vfx"] = vfx
    if ext:
        if len(ext) > 4: notes.append("only four add-ons fit in one shot; the rest were left out")
        shot["ext"] = ext[:4]


def build(story, fix):
    """`fix`: per shot, changes made after the checker complained."""
    size, render, cap_y = SHAPES[story["shape"]]
    main = PLACES[story["place"]]
    horror = story["mood"] == "horror" or main.get("horror") and story["mood"] == "normal"
    cast = {n: story["looks"].get(n) or cast_entry(*v) for n, v in story["people"].items()}
    notes = []
    if story["style"] == "toy":
        for n, (kind, _) in story["people"].items():
            if kind in NOT_TOY: notes.append(f"{n} is a {kind} and keeps the normal look")
            elif kind not in ANIMALS and "style" not in cast[n] and "animal" not in cast[n]: cast[n] = dict(cast[n], style="toy")
    # what each person looks like now: "change:" moves them on to a new entry of the cast
    now = {n: n for n in cast}
    film = {"size": size, "render": render, "fps": 24, "lean": True, "people": "natural", "look": MOOD_LOOK[story["mood"]] or ("horror" if horror else "film"),
            "caption_style": {"y": cap_y, "style": story["text"]} if story["text"] != "normal" else {"y": cap_y}, "cast": cast, "places": {story["place"]: main["place"]}, "shots": [], "captions": [], "titles": [], "overlay": []}
    t0 = 0.0
    added, last_view, last_move = [], None, None
    n_shots = len(story["shots"])
    for i, sh in enumerate(story["shots"]):
        line = sh["line"]
        view = sh["view"][0] if "view" in sh else None
        pname = pick(sh["place"][1], "place", sh["place"][0], PLACES) if "place" in sh else story["place"]
        pl = PLACES[pname]
        film["places"][pname] = pl["place"]
        who = []
        for name, n in sh["who"]:
            if name not in cast: bad(n, f'"{name}" is not a person. Add "person: {name} = ..." at the top. People: {", ".join(cast) or "none"}')
            if name in who: bad(n, f'"{name}" is named twice')
            who.append(name)
        if not who and not pl.get("empty"): bad(line, 'this shot needs "who: name"')
        if len(who) > 3: bad(line, "three people at most in one shot. Show the others in another shot.")
        animal = {w: story["people"][w][0] in ANIMALS for w in who}

        def of(name, n):
            if not who: bad(n, 'this shot has nobody in it: add "who: name"')
            name = name or who[0]
            if name not in who: bad(n, f'"{name}" is not in this shot (who: {", ".join(who)})')
            return name

        # what each one does
        does, together = {}, None
        for name, val, n in sh["does"]:
            word = val.strip().lower().replace(" ", "_")
            if word in TOGETHER:
                if len(who) < 2: bad(n, f'"{word}" needs two people in "who", the one who does it first')
                if any(animal[w] for w in who[:2]) and word != "pat_head": bad(n, f'"{word}" is for two people, not animals')
                if together: bad(n, "one thing done together per shot")
                if name and name != who[0]: who.remove(of(name, n)); who.insert(0, name)
                together = word
                continue
            a = of(name, n)
            if a in does: bad(n, f'"{a}" already does something here. One action each per shot.')
            does[a] = pick(n, "thing to do", val, ANIMAL_ACTIONS if animal[a] else list(ACTIONS) + list(TOGETHER))
        if together:
            if len(who) != 2: bad(line, f'"{together}" works with exactly two in "who"')
            if any(w in WALKS or w in ("sit", "sit_down", "stand_up", "kneel", "cower", "bow") for w in does.values()): bad(line, f'"{together}" needs both standing still: drop the walk, sit or bend')
            if together == "pat_head" and story["people"][who[1]][0] in ("cow", "horse", "cat"): bad(line, "pat_head works on a dog or a goat (or a child). A cat is too low and a cow or horse too big: use another action.")
            if together == "pat_head" and story["people"][who[0]][0] in ("girl", "boy", "ghost_child") and story["people"][who[1]][0] not in ("girl", "boy", "ghost_child") + tuple(ANIMALS): bad(line, "pat_head: name the taller one first in \"who\"")
            if view in ("over", "face"): view = "medium"; notes.append(f"shot {i + 1}: {together} is shown as a medium view")
        walking = [w for w in who if does.get(w) in WALKS]
        if walking and view in ("close", "face", "over", "medium"):
            notes.append(f"shot {i + 1}: a walk needs room, so the view is full instead of {view}")
            view = "full"
        if view == "over" and len(who) != 2: bad(line, '"view: over" needs two people: the face we see first, then the shoulder')
        if view in ("close", "face") and len(who) > 1:
            notes.append(f"shot {i + 1}: a {view} view holds one face, so it is on {who[0]} only")
            who = who[:1]
        feels = {}
        for name, val, n in sh["feels"]: feels[of(name, n)] = pick(n, "feeling", val, FEELS)
        says = [(of(name, n), val, n) for name, val, n in sh["says"]]

        # direction: what the writer left out is chosen from what happens in the shot
        if view is None: view = direct_view(i, n_shots, who, does, feels, says, together, bool(walking), last_view)
        last_view = view
        # one person hitting another: the fist lands, and everything else is timed to that moment
        hitter = next((w for w in who if does.get(w) == "punch"), None)
        foes = hitter is not None and len(who) == 2 and not together and not walking and not any(animal[w] for w in who)
        victim = next((w for w in who if w != hitter), None) if foes else None
        contact = 0.92

        # how long
        spoken = sum(seconds_for(t) for _, t, _ in says)
        cap = sh.get("caption", (None, 0))[0]
        least = max([ACTIONS[d][3] for d in does.values() if d in ACTIONS] + [2.0])
        length = max(least, spoken, seconds_for(cap) if cap and cap.lower() != "none" else 0, 2.6 if together else 0)
        if "seconds" in sh:
            v, n = sh["seconds"]
            try: length = float(v)
            except ValueError: bad(n, f'seconds is a number like 3 or 2.5, not "{v}"')
            if not 1 <= length <= 8: bad(n, "a shot lasts 1 to 8 seconds. For longer, write two shots")
            if spoken > length + 0.4: bad(n, f"the words need about {spoken:.1f} seconds; make the shot longer or the line shorter")
        if length > 8.0: bad(says[0][2] if says else sh["line"], f"this shot would run {length:.0f} seconds, too long to watch. Split the words into two shots")
        length = round(length, 1)

        # who turns into what, and when
        turns = {}
        for name, val, n in sh["change"]:
            w = of(name, n)
            if animal[w]: bad(n, f"{w} is an animal and can't change")
            if w in turns: bad(n, f'"{w}" already changes in this shot')
            d = changed(n, cast[now[w]], val)
            key = f"{w}~{len([k for k in cast if k.startswith(w + '~')]) + 1}"
            cast[key] = d
            turns[w] = (round(max(0.5, min(1.0, length * 0.4)), 2), key)

        # where they stand: nobody straight on to the camera, nobody in front of another
        spots = {}
        if together:
            gap, turn, _, _ = TOGETHER[together]
            gap *= fix.get(i, {}).get("gap", 1.0)
            spots = {who[0]: (-gap / 2, 0.0, turn), who[1]: (gap / 2, 0.0, -turn)}
        elif not who: pass
        elif len(who) == 1: spots = {who[0]: (0.0, 0.0, 20 if i % 2 == 0 else -20)}
        elif len(who) == 2:
            g = 1.0 if view == "over" else 0.82 if story["shape"] == "reel" else 1.1
            g = max([g] + [ROOM_FOR[story["people"][w][0]] for w in who if animal[w]])
            turn = 80 if view == "over" else 45
            if any(d in ATTACKS for d in does.values()): turn, g = 72, max(g, 1.3 if story["shape"] == "reel" else 1.5)
            # near enough for the fist to arrive, going by the hitter's size
            if foes: turn, g = 72, 0.50 + 0.42 * sum(usual_height(cast[now[w]]) for w in who) / 2 - (0.42 if all("animal" in cast[now[w]] for w in who) else 0.0)  # two big heads punch upright, so they stand nearer
            g *= fix.get(i, {}).get("gap", 1.0)
            spots = {who[0]: (-g / 2, 0.0, turn), who[1]: (g / 2, 0.0, -turn)}
        else:
            g = 0.68 if story["shape"] == "reel" else 0.9
            spots = {who[0]: (-g, 0.0, 30), who[1]: (0.0, -0.3, 5), who[2]: (g, 0.0, -30)}

        actors, things = [], []
        for k, w in enumerate(who):
            kind = story["people"][w][0]
            x, z, face = spots[w]
            act = {"who": w}
            d = does.get(w)
            feel = feels.get(w)
            if feel: act["feel"] = feel
            side = -1 if x < 0 else 1
            if d in WALKS:
                old = kind in ("old_man", "old_woman")
                run = d.startswith("run") and not old
                speed = 2.4 if run else 0.7 if old else 1.0
                if kind in SMALL or kind == "cat": speed *= 0.8
                far = (side * 1.0, -1.9)
                path = {"walk_in": (far, (0, 0)), "run_in": (far, (0, 0)), "come_closer": ((0, -2.4), (0, 0)), "walk_out": ((0, 0), far), "run_away": ((0, 0), far)}[d]
                (ax, az), (bx, bz) = path
                dist = ((bx - ax) ** 2 + (bz - az) ** 2) ** 0.5
                t = min(length - 0.2, max(0.6, dist / speed))
                start = 0.0 if d in ("walk_in", "run_in", "come_closer") else 0.4
                act["walk"] = [[start, round(x + ax, 2), round(z + az, 2)], [round(min(length, start + t), 2), round(x + bx, 2), round(z + bz, 2)]]
                if not animal[w]: act["gait"] = {"scared": "sneak", "angry": "stomp", "sad": "shuffle", "tired": "shuffle", "happy": "bouncy" if kind in ("girl", "boy") else "auto"}.get(feel, "shuffle" if old else "auto")
            else:
                act["at"] = [round(x, 2), round(z, 2)]
                act["face"] = face
            if len(who) > 1 and not d in WALKS:
                other = who[1] if k == 0 else who[0]
                act["look"] = "cam" if together == "hug" else other
            moves = []
            if d and d in ACTIONS and not animal[w]:
                do, pose, arm, _ = ACTIONS[d]
                if do:
                    at = 0.45
                    if d in ANSWERS and any(x in ATTACKS for n_, x in does.items() if n_ != w): at = contact if foes else 0.75
                    for a in do:
                        moves.append([round(at, 2), a])
                        at += 1.5
                if d == "sit_down": act["pose"] = [[0, "stand"], [0.7, "sit"]]
                elif d == "stand_up": act["pose"] = [[0, "sit"], [1.1, "stand"]]
                elif pose: act["pose"] = pose
                if pose == "sit" or d == "stand_up":
                    seat = 0.32 if kind in SMALL else 0.45
                    if cast[now[w]].get("style") == "toy" or "animal" in cast[now[w]]: seat -= 0.07
                    act["seat"] = round(seat, 2)
                    # the seat stands under the hips
                    if pname == "old_village": things.append({"kind": "plinth", "at": [round(x, 2), 0, round(z - 0.22, 2)], "size": [0.72, round(seat, 2), 0.72]})
                    else: things.append({"kind": "stool", "at": [round(x, 2), 0, round(z, 2)], "size": [0.4, round(seat, 2), 0.4]})
                if arm:
                    target = who[1] if k == 0 and len(who) > 1 else who[0] if len(who) > 1 else None
                    if arm == "point":
                        # pointing is at a thing, not into someone's face: off to the side away from the other one
                        aim = 1 if (spots[target][0] < x if target else True) else -1
                        side_key = "left" if aim > 0 else "right"
                        act[side_key] = [[0, "rest"], [0.4, "point", [round(x + 2.0 * aim, 2), 1.3, 0.6]]]
                    else:
                        tx = spots[target][0] if target else x + 2.0
                        act["left" if target and tx > x else "right"] = [[0, "rest"], [0.3, arm]]
            elif d and animal[w] and d not in WALKS and d != "stand":
                moves.append([0.5, {"attack": "lunge"}.get(d, d)])
            if together:
                _, _, first, second = TOGETHER[together]
                arms = (None, None) if w in fix.get(i, {}).get("drop", []) else first if k == 0 else second
                if w in fix.get(i, {}).get("drop", []):
                    note = f"shot {i + 1}: {together} does not fit these two bodies, so {w} stands close without using the arms"
                    if note not in notes: notes.append(note)
                other = who[1 - k]
                for key, arm in zip(("right", "left"), arms):
                    if arm: act[key] = [[0, "rest"], [0.35, arm, other, 0.8]]
            if foes and w == hitter:
                # a big head that lunges runs into another big head, so two of those punch upright
                moves = [] if all("animal" in cast[now[x_]] for x_ in who) else [[round(contact - 0.42, 2), "lunge"]]
                act["right" if x < 0 else "left"] = [[0, "rest"], [round(contact - 0.18, 2), "jab", victim, 0.18], [round(contact + 0.06, 2), "rest"]]
                act.pop("pose", None)
            elif foes and w == victim and d is None: moves = [[contact, "recoil"]]
            # everyone has something to do, so nobody stands frozen
            if not d and d not in WALKS and not (foes and w == victim):
                speaking = any(s[0] == w for s in says)
                if not speaking:
                    moves.append([round(0.3 + 0.2 * k, 2), ("tilt_head", "nod", "breathe")[(i + k) % 3] if not animal[w] else "tilt_head"])
            if moves: act["do"] = moves
            actors.append(act)
        for name, val, n in sh["holds"]:
            w = of(name, n)
            if animal[w]: bad(n, f"{w} is an animal and can't hold things")
            a = next(x for x in actors if x["who"] == w)
            item = pick(n, "thing to hold", val, HOLDS)
            if "left" in a and together: bad(n, f'"{together}" already uses that hand. Drop one of the two')
            a["hold"] = {"left": item}
            if "left" not in a and item in ("bowl", "cup", "gift", "books", "diya", "candle", "phone", "lantern"):
                tall = usual_height(cast[now[w]])
                a["left"] = [[0, "reach", [0.05, round(tall * (0.36 if "seat" in a else 0.52), 2), 0.30]]]
        # speech: one after another
        at = 0.2
        total = sum(seconds_for(t) for _, t, _ in says) or 1
        for w, text, n in says:
            if animal[w]: bad(n, f"{w} is an animal and can't talk. Use \"caption:\" for its thoughts.")
            span = max(0.6, (length - 0.4) * seconds_for(text) / total)
            a = next(x for x in actors if x["who"] == w)
            a.setdefault("talk", []).append([round(at, 2), round(min(length - 0.1, at + span - 0.1), 2), text])
            if cap is None: film["captions"].append({"t": [round(t0 + at, 2), round(t0 + min(length - 0.05, at + span), 2)], "text": lines_of(text)})
            at += span
        for a in actors: fill(a, length, animal[a["who"]], i)
        for name, at_ in fix.get(i, {}).get("stir", []):
            a = next((x for x in actors if x["who"] == name), None)
            if a: a["do"] = sorted(a.get("do", []) + [[at_, "nod"]], key=lambda m: m[0])
        if cap and cap.lower() != "none": film["captions"].append({"t": [round(t0 + 0.2, 2), round(t0 + length - 0.1, 2)], "text": lines_of(cap)})

        for w, (at_, key) in turns.items():
            next(x for x in actors if x["who"] == w)["become"] = [[at_, key]]

        frame, move = VIEWS[view]
        if "camera" in sh:
            v, n = sh["camera"]
            move = CAMERA[pick(n, "camera word", v, CAMERA)]
        else: move = direct_camera(i, n_shots, view, feels, foes, horror, last_move)
        last_move = move[0] if move else None
        cam = {"frame": frame, "on": who if view not in ("close", "face") or not who else who[0], "push": 0.0}
        if view == "over": cam.update(on=[who[0], who[1]], side=20)
        elif view not in ("close", "face") and len(who) == 1: cam["side"] = 8 if i % 2 == 0 else -8
        elif view in ("close", "face"): cam["side"] = 14 if i % 2 == 0 else -14
        else: cam["side"] = 0
        if move:
            name, k = move
            if len(who) > 1 and name in ("truck_left", "truck_right", "orbit_left", "orbit_right"): k *= 0.5
            cam["move"] = {"kind": name, "k": round(k, 2)}
            if name in ("snap_zoom", "impact"): cam["move"]["t"] = contact if foes and name == "impact" else 0.1 if length <= 1.4 else round(length * 0.5, 2)
            if "camera" in sh and sh["camera"][0].strip().lower() in ("low_angle", "high_angle"): cam["height"] = -0.55 if "low" in sh["camera"][0] else 0.75
        f = fix.get(i, {})
        if any(cast[now[w]].get("style") == "toy" or "animal" in cast.get(now[w], {}) for w in who if not animal[w]): cam["blur"] = 1.6 if view in ("medium", "close", "face") else 1.0
        if "dist" in f: cam["dist"] = f["dist"]
        if "side" in f: cam["side"] = f["side"]
        if any("walk" in a for a in actors):
            # someone crossing the floor: one fixed place for the camera, in front, so they are never filmed from behind a wall
            far = 5.2 * f.get("dist", 1.0)
            cam = {"from": [0, 1.35, round(far, 2)], "at": [0, 0.95, -0.6], "fov": 42, **({"move": cam["move"]} if "move" in cam else {})}
        if f.get("still"): cam.pop("move", None)
        if not who:
            move = cam.get("move")
            cam = {"from": [0, 0.2, 13], "at": [0, 0.2, 0], "fov": 40, **({"move": move} if move else {})}

        shot = {"id": f"s{i + 1}", "len": length, "place": pname, "cam": cam, "cast": actors}
        if things: shot["things"] = things
        shot["rig"] = [{"name": "side", "color": "#cfe0ff" if horror else "#ffe2b0", "power": 0.8}, {"name": "soft", "power": 0.6}] if pl["night"] else "soft"
        light = story["light"] or pl.get("light") or ("cozy" if story["style"] == "toy" and not pl.get("empty") else "none")
        if "light" in sh: light = pick(sh["light"][1], "light", sh["light"][0], LIGHTS)
        if light != "none":
            shot["cine"] = light
            shot["rig"] = [{"name": "soft", "power": 0.12 if light in ("spotlight", "eerie") else 0.2 if light == "cozy" else 0.35}]
        if pl.get("empty"):
            shot["godrays"] = [{"at": [-2.2, 2.6, -3.2], "color": "#ffc060", "k": 1.8, "size": 1.2}]
            shot["lights"] = [{"at": [-8, 5, 8], "color": "#fff2e0", "power": 80}]
            shot.pop("cine", None)
        words = [(x.strip(), sh["effect"][1]) for x in sh["effect"][0].split(",") if x.strip()] if "effect" in sh else [(pl["fx"], 0)] if pl.get("fx") else []
        effects(shot, words, actors, who, length, notes)
        if foes and not any(v["kind"] == "burst" for v in shot.get("vfx", [])):
            # the face, or as high as the hitter's fist gets
            def at_(w, toy, other): look = cast[now[w]]; return usual_height(look) * (toy if look.get("style") == "toy" or "animal" in look else other)
            high = min(at_(victim, 0.74, 0.89), at_(hitter, 0.64, 0.90))
            vx = spots[victim][0]
            shot.setdefault("vfx", []).append({"kind": "burst", "at": [round(vx - (0.22 if vx > 0 else -0.22), 2), round(high - 0.04, 2), 0.3], "t": contact, "color": "#ffc878", "k": 0.12, "count": 44, "speed": 2.0, "dur": 0.35, "size": 0.009})
            shot.setdefault("fx", []).append({"kind": "shake", "t": contact, "k": 0.9})
        for w, (at_, _) in turns.items(): shot.setdefault("vfx", []).append({"kind": "halo", "at": w, "t": round(max(0.0, at_ - 0.3), 2), "radius": 1.0, "color": "#ffd46a"})
        # from the second change on, the person is known by the look they changed into last
        rename(shot, {w: now[w] for w in who if now[w] != w})
        for w, (_, key) in turns.items(): now[w] = key
        if "sound" in sh:
            for one in [x.strip().lower() for x in sh["sound"][0].split(",") if x.strip()]:
                w_ = one.split()
                name = pick(sh["sound"][1], "sound", w_[0], SOUNDS)
                try: after = float(w_[1]) if len(w_) > 1 else 0.3
                except ValueError: bad(sh["sound"][1], f'write "sound: {name}" or "sound: {name} 1.5" (seconds into the shot)')
                added.append({"at": round(t0 + min(after, length - 0.1), 2), "name": name})
        if "comment" in sh:
            said = [x.strip() for x in sh["comment"][0].split("|") if x.strip()]
            if not 1 <= len(said) <= len(BUBBLES): bad(sh["comment"][1], 'one to three comments, parted by |, like "comment: wow | how? | fake"')
            for k, (text, (bx, by, col)) in enumerate(zip(said, BUBBLES)):
                film["overlay"].append({"kind": "bubble", "t": [round(t0 + 0.2 + 0.3 * k, 2), round(t0 + length, 2)], "at": [bx, by], "text": text, "color": col})
        if "prompt" in sh:
            film["overlay"].append({"kind": "prompt", "t": [round(t0 + 0.3, 2), round(t0 + length, 2)], "at": [0.5, round(cap_y - 0.11, 2)], "text": sh["prompt"][0]})
        if "time" in sh:
            v = pick(sh["time"][1], "time", sh["time"][0], TIMES)
            if v == "slow": shot["speed"] = 0.5
            elif v == "freeze":
                shot["freeze"] = round(length * 0.55, 2)
                for a_ in actors: a_["blink"] = False  # a held frame must not catch closed eyes
        if "exposure" in f: shot["exposure"] = f["exposure"]
        if i == 0: shot["in"] = ["fade", 0.4]
        if i == n_shots - 1: shot["out"] = ["fade", 0.5]
        if "end" in sh:
            v = ENDS[pick(sh["end"][1], "ending", sh["end"][0], ENDS)]
            if v: shot["out"] = v
            else: shot.pop("out", None)
        film["shots"].append(shot)
        t0 += length
    for c in film["captions"]:
        i = shot_of(film, c["t"][0])
        if "cap_y" in fix.get(i, {}): c["y"] = fix[i]["cap_y"]
    if story["title"]:
        end = min(2.2, film["shots"][0]["len"])
        film["titles"].append({"t": [0.2, round(end, 2)], "text": lines_of(story["title"]), "y": fix.get(0, {}).get("title_y", 0.14)})
    if story["sound"]: film["audio"] = story["sound"]
    if not story["quiet"]: film["sound"] = {"music": story["music"], "effects": True, **({"cues": added} if added else {})}
    return film, notes, t0


def rename(shot, new):
    """Points everything in one shot at the look each person has changed into."""
    if not new: return
    to = lambda x: new.get(x, x) if isinstance(x, str) else x
    for a in shot["cast"]:
        a["who"] = to(a["who"])
        if "look" in a: a["look"] = to(a["look"])
        for key in ("left", "right"):
            for move in a.get(key, []) if isinstance(a.get(key), list) else []:
                if len(move) > 2: move[2] = to(move[2])
    on = shot["cam"].get("on")
    if on is not None: shot["cam"]["on"] = [to(x) for x in on] if isinstance(on, list) else to(on)
    for v in shot.get("vfx", []): v["at"] = to(v["at"])


def direct_view(i, n, who, does, feels, says, together, walking, prev):
    """The picture size for a shot that named none: show the whole body for big actions, the face for feelings, and change it from shot to shot."""
    if not who: return "wide"
    if walking or len(who) == 3 or any(d in ("punch", "attack", "jump", "dance", "stomp") for d in does.values()): return "full"
    if together: return "medium"
    if len(who) == 2: return "over" if says and prev == "medium" else "medium"
    if any(d in ("sit", "sit_down", "stand_up", "kneel", "bow") for d in does.values()): return "medium"
    if i == 0 and n > 2: return "full"
    if set(feels.values()) & {"scared", "shock", "cry", "sad", "evil", "angry"}: return "close" if prev != "close" else "medium"
    return "medium" if prev != "medium" else "close"


def direct_camera(i, n, view, feels, foes, horror, prev):
    """The camera move for a shot that named none."""
    if foes: return ("impact", 1.0)
    if "shock" in feels.values() and view in ("close", "face", "medium"): return ("snap_zoom", 0.4)
    if horror and "scared" in feels.values(): return ("dolly_in", 0.8)
    if view == "over": return ("truck_right", 0.12)
    if i == 0: return ("dolly_in", 0.45)
    if i == n - 1: return ("dolly_out", 0.35)
    turn = [("creep_in", 0.6), ("truck_right", 0.14), ("creep_in", 0.35), ("truck_left", 0.14)]
    return next(m for m in turn[i % 4:] + turn[:i % 4] if m[0] != prev)


def shot_of(film, t):
    a = 0.0
    for i, s in enumerate(film["shots"]):
        a += s["len"]
        if t < a: return i
    return len(film["shots"]) - 1


def run(*a):
    return subprocess.run([sys.executable, *a], capture_output=True, text=True)


def repair(warnings, film, fix, indoors=False):
    """Changes what the checker complained about. True if something new was tried."""
    changed = False
    for w in warnings:
        m = re.match(r"LOOK: shot (\d+)", w)
        if not m: continue
        i = int(m.group(1)) - 1
        f = fix.setdefault(i, {})
        still = re.search(r'": (\S+) holds one pose for [0-9.]+ s from ([0-9.]+) s', w)
        if still:
            stir = [still.group(1), round(float(still.group(2)) + 0.4, 2)]
            if stir not in f.get("stir", []) and len(f.get("stir", [])) < 8: f.setdefault("stir", []).append(stir); changed = True
        elif "too dark" in w or "blown out" in w:
            e = round(f.get("exposure", 1.0) * (1.45 if "too dark" in w else 0.7), 2)
            if 0.3 <= e <= 4.5 and not f.get("exp_done"): f["exposure"], f["exp_done"], changed = e, True, True
        elif "the text" in w:
            if any(t["text"] in w for t in film["titles"]):
                choices, key = [0.14, 0.08, 0.90], "title_y"
            else: choices, key = [film["caption_style"]["y"], 0.86, 0.12, 0.92, 0.07], "cap_y"
            k = f.get(key + "_n", 0) + 1
            if k < len(choices): f[key], f[key + "_n"], changed = choices[k], k, True
        elif "inside each other" in w:
            if f.get("gap", 1.0) < 1.7 and not f.get("gap_done"): f["gap"], f["gap_done"], changed = f.get("gap", 1.0) * 1.2, True, True
        elif any(s in w for s in ("cannot reach", "goes through", "pass through", "arms are crossed")):
            who = re.search(r'": (\S+?)\'s ', w)
            if not who or w.split(":")[1] in f.get("seen", set()): continue
            f.setdefault("seen", set()).add(w.split(":")[1])
            k = f.get("arm_try", 0) + 1
            if k <= 2: f["gap"] = f.get("gap", 1.0) * (0.85 if "cannot reach" in w else 1.18)
            elif who.group(1) not in f.get("drop", []): f.setdefault("drop", []).append(who.group(1)); f["gap"] = 1.0
            else: f["gap"] = f.get("gap", 1.0) * 1.2
            f["arm_next"], changed = k, True
        elif "cut off" in w or "covers a face" in w or "inside or touching" in w:
            # two who face off: standing further apart is what clears a face (no effect on other shots)
            if "covers a face" in w and f.get("gap", 1.0) < 1.5 and not f.get("gap_done"): f["gap"], f["gap_done"], changed = f.get("gap", 1.0) * 1.15, True, True
            k = f.get("try", 0) + 1
            if k <= 5:
                f["try"], changed = k, True
                if "cut off" in w: f["dist"], side = [1.2, 1.4, 1.6, 1.4, 1.8][k - 1], [None, None, 0, 25, -25][k - 1]
                else: f["dist"], side = [1.0, 0.85, 1.15, 0.9, 1.3][k - 1], [0, 0, 20, -20, 0][k - 1]
                if side is not None: f["side"] = side
                if k >= 3: f["still"] = True
    for f in fix.values():
        if "arm_next" in f: f["arm_try"] = f.pop("arm_next"); f.pop("seen", None)
        f.pop("exp_done", None)
        f.pop("gap_done", None)
    return changed


def do_build(path, sheet=True):
    story = read(path)
    d = os.path.dirname(os.path.abspath(path))
    out = os.path.join(d, "film.json")
    fix = {}
    for round_ in range(9):
        film, notes, total = build(story, fix)
        with open(out, "w", encoding="utf-8") as o: json.dump(film, o, ensure_ascii=False, indent=1)
        r = run(FILM, "check", out)
        if r.returncode not in (0, 3): raise Stop("the engine stopped:\n" + (r.stdout + r.stderr)[-1500:])
        warnings = [l for l in r.stdout.splitlines() if l.startswith("LOOK:")]  # the engine's and film.py's own
        if not warnings or not repair(warnings, film, fix, bool(PLACES[story["place"]]["place"].get("inside"))): break
    for n in notes: print("NOTE:", n)
    for w in warnings: print(w)
    print(f"{out}: {len(film['shots'])} shots, {total:.1f} s. " + ("Check passed." if not warnings else f"{len(warnings)} warnings are left: change those shots in the story and build again."))
    if not sheet: return 0 if not warnings else 3
    r = run(FILM, "sheet", out)
    if r.returncode: raise Stop("could not draw the sheet:\n" + (r.stdout + r.stderr)[-1500:])
    print(f"""
NOW LOOK AT {os.path.join(d, 'out', 'sheet.jpg')} (open the picture; do not skip). Three pictures for each shot.
For every shot answer:
 1. Can you see the face, or is it meant to be hidden?
 2. Is it clear who does what?
 3. Do the three pictures differ?
 4. Is the text readable and off the faces?
If any answer is no, change that shot in story.txt (another view, fewer people, another action) and build again.
When all are yes: python3 tools/film.py draft {out}""")
    return 0 if not warnings else 3


STARTER = """# A film, one line at a time. Lines that start with # are ignored.
# `python3 tools/story.py list` shows every word you may use.

title: Raat ka raaz
shape: reel
place: village_night
person: riya = young_woman, teal
person: dadi = old_woman

shot: wide
who: riya
does: walk_in
feels: scared

shot: close
who: riya
does: look_back
feels: scared
says: kaun hai wahan?

shot: medium
who: dadi, riya
does: hand_on_shoulder
says dadi: beta, main hoon
feels riya: shock

shot: face
who: riya
feels: happy
says: dadi, aap!
"""


def listing():
    rows = [("shape", SHAPES), ("place", PLACES), ("mood", MOOD_LOOK), ("person kinds", PEOPLE), ("animals", ANIMALS), ("colours", COLOURS), ("view", VIEWS), ("does (one person)", ACTIONS), ("does (animals)", ANIMAL_ACTIONS),
            ("does (two people, first one does it)", TOGETHER), ("feels", FEELS), ("camera", CAMERA), ("effect", FX + MAGIC), ("light", LIGHTS), ("time", TIMES), ("end", ENDS),
            ("music (top of the story)", MUSIC), ("sound (one shot)", SOUNDS), ("style (top of the story)", STYLE), ("text (kind of captions)", TEXTS), ("holds", HOLDS), ("bite (part of a person)", BITES[1:])]
    for name, words in rows: print(f"{name}: {', '.join(words)}")
    print("change riya: <parts or a kind>   she turns into it mid shot with a sparkle ring, and stays so: change riya: top sweater blue, bite lollipop")
    print("comment: wow | how? | fake       up to three comment bubbles")
    print("prompt: MAKE A HEN               a message box that types the words")
    print("place: space                     inside one shot: that shot happens somewhere else")


# ------------------------------------------------------------------ turnaround sheet of the characters
TURNS = [("front", 0), ("three quarter", 45), ("side", 90), ("back", 180), ("face", 15)]


def character_film(look):
    h = usual_height(look) if "age" in look else 1.0
    shots = []
    for name, deg in TURNS:
        # toy figures are shorter with a much bigger head
        y, far = (0.76, 0.95) if look.get("style") == "toy" or "animal" in look else (0.89, 0.75)
        if name == "face": cam = {"from": [0, round(h * (y + 0.01), 3), round(h * far, 3)], "at": [0, round(h * y, 3), 0], "fov": 28}
        else: cam = {"from": [0, round(h * 0.60, 3), round(h * 2.35, 3)], "at": [0, round(h * 0.52, 3), 0], "fov": 30}
        shots.append({"id": name.replace(" ", "_"), "len": 1.0, "place": "studio", "cam": cam, "rig": "soft", "cast": [{"who": "a", "at": [0, 0], "face": deg, "pose": "stand", "still": True}]})
    return {"size": [540, 960], "render": [540, 960], "look": "documentary", "people": "natural", "cast": {"a": look}, "places": {"studio": PLACES["studio"]["place"]}, "shots": shots}


def characters(path, only=None):
    """One row per character: front, three quarter, side, back and the face."""
    sys.path.insert(0, TOOLS)
    import film as F
    from PIL import Image
    story = read(path)
    d = os.path.dirname(os.path.abspath(path))
    names = [n for n, v in story["people"].items() if v[0] not in ANIMALS and (only in (None, n))]
    if not names: raise Stop("no person to draw" + (f' called "{only}"' if only else ""))
    pics, labels = [], []
    for n in names:
        look = story["looks"].get(n) or cast_entry(*story["people"][n])
        if story["style"] == "toy" and story["people"][n][0] not in NOT_TOY and "style" not in look and "animal" not in look: look = dict(look, style="toy")
        p = os.path.join(d, f"character_{n}.json")
        with open(p, "w", encoding="utf-8") as o: json.dump(character_film(look), o, indent=1)
        q = F.load(p)
        for k, (view, _) in enumerate(TURNS):
            pics.append(F.one(q, int((k + 0.5) * q["fps"]), (360, 640)))
            labels.append(f"{n}: {view}")
    out = os.path.join(d, "characters.jpg")
    F.grid(pics, labels, len(TURNS), out)
    print(out)
    print("Look at it: right age and clothes? nothing poking through? different enough from each other? If not, change the person line and run this again.")
    return 0


def main():
    a = sys.argv[1:]
    if a[:1] == ["list"]: return listing()
    if len(a) == 2 and a[0] == "new":
        os.makedirs(a[1], exist_ok=True)
        p = os.path.join(a[1], "story.txt")
        if os.path.exists(p): sys.exit(f"{p} is already there; it was not changed")
        open(p, "w", encoding="utf-8").write(STARTER)
        return print(p)
    if len(a) in (2, 3) and a[0] == "characters":
        if not os.path.exists(a[1]): sys.exit(f"no such story: {a[1]}")
        try: sys.exit(characters(a[1], a[2].lower() if len(a) == 3 else None))
        except Stop as e: sys.exit("STOPPED: " + str(e))
    sheet = "--no-sheet" not in a
    a = [x for x in a if x != "--no-sheet"]
    if len(a) == 2 and a[0] == "build":
        if not os.path.exists(a[1]): sys.exit(f"no such story: {a[1]}")
        try: sys.exit(do_build(a[1], sheet))
        except Stop as e: sys.exit("STOPPED: " + str(e))
    sys.exit(__doc__)


if __name__ == "__main__": main()
