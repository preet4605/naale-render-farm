#!/usr/bin/env python3
"""The paper stage: one line of the script, one picture.

  python3 tools/paper.py list                   the pictures there are
  python3 tools/paper.py build FOLDER           FOLDER/paper.txt -> FOLDER/film.json, checked, with a sheet to look at
  python3 tools/film.py render FOLDER/film.json the finished video with sound

paper.txt:
  title: teen baje
  music: tension                  (tension, drip, battle, victory or none)
  mascot: yes                     (no leaves the mascot out of every picture)

  line: Raat ke theek / *teen baje*        what is said; " / " starts the big line, *stars* mark the key words
  picture: clock from=1.5 to=3             the idea on screen for these words
  seconds: 1.8                             left out: worked out from the words
  sound: heartbeat                         optional, any sound name of the engine
  arrive: tear                             optional: cut, fade, whip, tear, punch or rise
  hush: yes                                optional: the music drops for this picture
"""
import json, os, re, shlex, subprocess, sys

TOOLS = os.path.dirname(os.path.abspath(__file__))


def stop(msg): sys.exit("STOPPED: " + msg)


def P(kind, at=(0, 0, 0), **k): return dict(kind=kind, at=list(at), **k)


def batti(at=(0, 0, 0), **k): return P("batti", at, **k)


def cam(frm, look, to=None, look_to=None, fov=34, **k):
    d = {"from": list(frm), "look": list(look), "fov": fov}
    if to: d["to"] = list(to)
    if look_to: d["look_to"] = list(look_to)
    d.update(k)
    return d


def dust(n=60, what="dust"): return P("particles", what=what, count=n)


# ------------------------------------------------------------------ what frames a picture
# Every picture has three depths: something dark and close at the edges (soft in the lens), the idea itself,
# and a worked back wall. These are the close things and the wall things, reused by the pictures below.
def post(x, z=1.7, size=1.0): return P("post", (x, 0, z), size=size)


def bough(x, y, z=1.6, size=0.7, flip=False): return P("bough", (x, y, z), size=size, turn=180 if flip else 0)


def hanging(x, y, z=-0.6, **k): return P("lantern", (x, y, z), hang=True, **k)


def charm(x, y, z=-0.9, count=3, size=1.0): return P("talisman", (x, y, z), count=count, size=size)


def drum(x, z, tall=0.5, size=1.0): return P("pedestal", (x, 0, z), tall=tall, size=size)


def motes(n=34): return P("particles", what="embers", count=n, wide=2.4, tall=2.6, size=0.55)


# ------------------------------------------------------------------ the pictures
# Each takes the words given after its name (text=..., from=...) and returns one shot. `m` is False when the film wants no mascot.
def clock(a, m, d):
    s = {"set": "hall", "tint": "teal", "cam": cam((0.35, 0.95, 5.5), (0, 1.14, 0), (-0.05, 0.85, 4.1), (0.0, 1.22, -0.2)),
         "props": [P("clock", (0.14, 1.62, -0.95), size=1.25, **{"from": float(a.get("from", 1)), "to": float(a.get("to", 3)), "over": [0.1, max(0.6, d * 0.72)]}),
                   hanging(-0.74, 1.90, -0.35), hanging(0.82, 2.16, -0.8), charm(0.62, 1.62, -0.55), drum(0.55, -0.15, 0.62), drum(0.80, 0.25, 0.36, 0.8),
                   P("candle", (0.40, 0, 0.55), size=1.5), P("scroll", (-0.58, 0, 0.72), turn=24), P("coil", (0.70, 0, 0.75), size=0.55, turn=-35), P("scroll", (0.22, 0, 1.0), turn=-12),
                   bough(-0.95, 2.05, 1.5, 0.75), post(0.72, 2.2), motes(), dust()]}
    if m: s["props"].append(batti((-0.16, 0, 0.25), look=10, eyes="wide"))
    return s


def well(a, m, d):
    s = {"set": "snow", "rim": "#5fe8d8", "cam": cam((-0.9, 3.5, 4.7), (0.05, 0.62, 0), (-0.2, 2.7, 3.7), (0.08, 0.68, 0), roll=5),
         "props": [P("moon", (0.75, 2.55, -4.5), size=1.7), P("well", (0.26, 0, 0.1), size=1.1), P("rings", (0.26, 0.58, 0.15), every=0.26, size=1.25),
                   hanging(-0.86, 1.86, -0.3), P("post", (-0.98, 0, -0.5), tall=2.4), P("scroll", (0.62, 0, 0.75), turn=40), P("coil", (-0.18, 0, 0.9), size=0.42, turn=25),
                   bough(-0.86, 2.15, 1.3, 0.85), dust(240, "snow")]}
    if m: s["props"].append(batti((-0.27, 0, 0.35), pose="stand", look=34, eyes="wide", size=0.82))
    return s


def name(a, m, d):
    text = a.get("text", "beta...")
    path = [[0.45, 0.45, -0.35], [0.70, 1.15, -0.4], [0.36, 1.86, -0.3], [-0.45, 1.86, -0.1], [-0.70, 1.48, 0.1], [-0.15, 1.24, 0.28], [0.72, 1.30, 0.3]]
    s = {"set": "void", "tint": "red", "cam": cam((-0.3, 0.75, 4.9), (0.0, 1.06, 0), (0.18, 1.0, 3.9), (0.02, 1.12, 0), roll=2),
         "props": [P("moon", (-0.35, 2.0, -4.0), size=2.4, color="#c2341c", glow=0.45), P("well", (0.46, 0, -0.35), size=1.05), P("rings", (0.46, 0.55, -0.3), every=0.35),
                   P("ribbon", path=path, text=text, wide=0.33, unroll=[0.04, d * 0.66]), P("coil", (-0.68, 0, 0.45), size=0.6, turn=35), P("scroll", (0.5, 0, 0.75), turn=-28),
                   P("scroll", (0.28, 0, 0.95), turn=55), charm(-0.9, 1.9, -1.0), bough(0.95, 2.35, 0.8, 0.8, True), post(-0.80, 2.0), motes(46), P("particles", what="paper", count=22, wide=2.2, size=0.7)]}
    if m: s["props"].append(batti((-0.17, 0, 0.3), pose="cower", look=35, eyes="wide", size=0.80))
    return s


def shadow(a, m, d):
    s = {"set": "wood", "cam": cam((0.45, 0.62, 4.9), (0.02, 1.14, -0.5), (-0.08, 0.52, 3.9), (0.08, 1.30, -0.7), roll=-2),
         "props": [P("paint", (0.10, 0, -1.12), count=3, wide=0.62, tall=2.35, color="#c9761c", glow=0.5, trees=False), P("shadow", (0.14, 0.0, -0.88), size=1.30, reach=[d * 0.12, d * 0.95], eyes=False),
                   hanging(-0.80, 1.98, -0.3), hanging(0.90, 1.75, -0.45), P("candle", (0.62, 0, 0.35), size=1.9), drum(0.72, 0.55, 0.4, 0.9), P("scroll", (0.25, 0, 0.9), turn=25),
                   P("pile", (-0.75, 0, -0.35), count=14, spread=0.28, tall=0.28), bough(-0.98, 2.1, 1.0, 0.75), P("cloth", (0.93, 2.5, 0.9), wide=0.28, tall=1.2), motes(30), dust(40)]}
    if m: s["props"].append(batti((-0.27, 0, 0.75), pose="cower", look=50, eyes="wide", size=0.64))
    return s


def tag(a, m, d):
    text = a.get("text", "haan?")
    s = {"set": "hall", "tint": a.get("tint", "amber"), "cam": cam((-0.62, 0.62, 3.2), (0.02, 1.38, 0), (-0.22, 0.80, 2.35), (0.05, 1.46, 0), roll=-6),
         "props": [P("tag", (0.0, 0.92, 0.70), text=text, size=0.9, fit=0.40, strings=False, t=round(d * 0.2, 2)), hanging(-0.68, 1.95, -0.5), hanging(0.78, 1.72, -0.8), hanging(0.52, 2.25, -1.2),
                   charm(-0.86, 1.55, -0.7), drum(-0.70, -0.2, 0.75), drum(0.68, 0.0, 0.52), P("scroll", (0.35, 0, 0.75), turn=-20), P("candle", (-0.42, 0, 0.7), size=1.3),
                   bough(0.96, 0.55, 1.5, 0.7, True), post(-0.82, 1.7), motes(), dust(40)]}
    if m: s["props"].append(batti((0.08, 0, 0.1), pose="stand", eyes="wide", look=-8, size=1.05))
    return s


def sleeper(a, m, d):
    s = {"set": "wood", "cam": cam((-0.25, 2.0, 4.8), (-0.05, 0.72, 0), (0.22, 1.35, 3.8), (-0.18, 0.72, 0)),
         "props": [P("bed", (0.06, 0, -0.35), size=1.0), P("candle", (-0.60, 0, 0.55), size=1.3), P("word", (-0.52, 0.86, -0.2), text="z", float=1.0, size=0.9, t=0.1),
                   P("word", (-0.36, 1.06, -0.2), text="z", float=1.0, size=1.2, t=0.4), P("word", (-0.20, 1.28, -0.2), text="z", float=1.0, size=1.5, t=0.7),
                   P("paint", (0.70, 0.55, -1.6), count=2, wide=0.48, tall=1.45, color="#24346e", glow=0.35), P("moon", (0.62, 1.70, -1.52), size=0.34),
                   P("shelf", (-0.72, 0.95, -1.5), wide=1.0, count=2), P("cloth", (-0.95, 2.35, -0.4), wide=0.3, tall=1.3), drum(0.72, 0.15, 0.34, 0.8),
                   P("scroll", (0.05, 0, 0.65), turn=12), hanging(0.86, 2.05, -0.2, light=0.8), bough(-0.86, 0.34, 2.0, 0.6), motes(22), dust(30)]}
    if m: s["props"].append(batti((0.30, 0, 0.75), turn=200, look=20, size=0.64))
    return s


def mumble(a, m, d):
    s = {"set": "wood", "cam": cam((-0.18, 1.35, 3.0), (-0.42, 0.74, -0.35), (-0.52, 0.80, 2.05), (-0.50, 0.76, -0.35), roll=3),
         "props": [P("bed", (0.06, 0, -0.35)), P("tag", (-0.52, 1.14, -0.1), text=a.get("text", "haan?"), size=0.85, fit=0.54, strings=False, t=round(d * 0.3, 2)),
                   P("word", (-0.72, 0.9, -0.2), text="z", float=1.0, size=0.8), P("candle", (-0.92, 0, 0.2), size=1.9), P("shelf", (-0.5, 0.62, -1.5), wide=1.6, count=3),
                   P("cloth", (0.03, 2.05, -0.9), wide=0.24, tall=1.1), bough(-1.05, 1.28, 0.5, 0.5), motes(20), dust(30)]}
    return s


def hush(a, m, d):
    s = {"set": "hall", "tint": "red", "cam": cam((0.30, 0.80, 3.8), (0.02, 1.16, 0), (-0.05, 1.05, 2.55), (0.0, 1.20, 0), fov=32, roll=4),
         "props": [hanging(-0.60, 1.72, -0.5, light=0.75), hanging(0.64, 1.90, -0.7, light=0.75), charm(0.52, 1.45, -0.6), charm(-0.80, 1.50, -0.9), P("candle", (0.52, 0, 0.45), size=1.6),
                   drum(-0.62, 0.0, 0.7), bough(-0.70, 1.86, 1.0, 0.55), post(0.66, 1.4, 0.8), motes(40), dust(50)]}
    s["props"].append(batti((0, 0, 0), pose="hush", eyes="narrow") if m else P("candle", (0, 0.5, 0), size=2))
    return s


def door(a, m, d):
    s = {"set": "wood", "rim": "#48e0c8", "cam": cam((-0.65, 1.0, 5.0), (0.08, 0.95, -0.6), (-0.12, 0.34, 3.4), (0.14, 0.86, -0.7)),
         "props": [P("door", (0.18, 0, -1.15), under=1.0, open=0, feet=[d * 0.18, d * 0.6]), P("particles", (0.2, 0, -0.6), what="embers", count=34, wide=0.9, tall=0.7),
                   P("talisman", (-0.62, 1.75, -1.05), count=2, size=1.1), P("talisman", (0.86, 1.75, -1.05), count=2, size=1.1), hanging(-0.78, 1.90, -0.6, light=0.55),
                   P("pile", (0.86, 0, -0.5), count=16, spread=0.26, tall=0.32), drum(-0.82, -0.6, 0.55), bough(0.92, 2.1, 0.9, 0.75, True), post(-0.75, 1.75), dust(60)]}
    if "text" in a: s["props"].append(P("tag", (0.30, 0.30, 0.55), text=a["text"], size=0.8, strings=False, fit=0.5, t=round(d * 0.4, 2)))  # a note lands by the door
    if m: s["props"].append(batti((-0.36, 0, 0.75), pose="cower", turn=160, look=25, size=0.72))
    return s


def hands(a, m, d):
    s = {"set": "wood", "rim": "#48e0c8", "cam": cam((-0.28, 0.72, 5.2), (0.06, 1.0, -0.4), (0.08, 0.95, 3.75), (0.16, 1.05, -0.6), shake=0.16, roll=-3),
         "props": [P("door", (0.22, 0, -1.2), open=112, over=[0.0, 0.4], under=0.8),
                   P("hands", (0.22, 1.42, -0.75), **{"from": [0.42, 0.05, 0], "far": 1.45, "reach": [0.1, d * 0.75], "count": 1}),
                   P("hands", (0.22, 0.80, -0.65), **{"from": [0.44, 0.0, 0.1], "far": 1.85, "reach": [0.25, d * 0.9], "count": 1}),
                   P("hands", (0.22, 1.90, -0.9), **{"from": [-0.40, 0.0, 0.0], "far": 0.9, "reach": [0.45, d], "count": 1}),
                   P("talisman", (-0.75, 1.8, -1.05), count=2), hanging(0.90, 1.95, -0.5, light=0.6), drum(0.80, -0.2, 0.5), P("scroll", (0.45, 0, 0.6), turn=70),
                   post(0.86, 1.7), bough(-0.95, 2.15, 1.1, 0.75), P("particles", (0.2, 0, 0), what="paper", count=60, wide=2.2), motes(30)]}
    if m: s["props"].append(batti((-0.26, 0, 0.55), pose="cower", look=45, eyes="wide", size=0.70))
    return s


def eyes(a, m, d):
    s = {"set": "void", "tint": "night", "rim": "#ff2a14", "cam": cam((0.0, 0.85, 4.6), (0, 1.22, 0), (0.0, 1.0, 3.25), (0, 1.45, 0)),
         "props": [P("moon", (0.0, 2.15, -5.0), size=2.7, color="#5a0a08", glow=0.5), P("eyes", (0.02, 1.98, -0.9), size=2.7, open=[d * 0.24, d * 0.46]),
                   P("hands", (0.0, 1.22, -0.55), **{"from": [-1.1, 0.05, 0], "far": 0.62, "reach": [d * 0.5, d], "count": 1, "color": "#1c0508"}),
                   P("hands", (0.0, 1.05, -0.55), **{"from": [1.1, 0.0, 0], "far": 0.62, "reach": [d * 0.55, d], "count": 1, "color": "#1c0508"}),
                   P("candle", (0.48, 0, 0.5), size=1.5, out=[d * 0.12, d * 0.22]), P("scroll", (-0.5, 0, 0.7), turn=30), bough(-0.95, 2.3, 1.2, 0.7), dust(90, "ash")]}
    if m: s["props"].append(batti((0, 0, 0.1), light=0.0, eyes="wide", look=0))
    s["out"] = "black"
    return s


def pile(a, m, d):
    s = {"set": "void", "tint": "red", "cam": cam((0.25, 1.7, 5.0), (0, 0.92, 0), (-0.08, 0.95, 3.8), (0, 1.12, 0)),
         "props": [P("moon", (0.9, 2.5, -4.0), size=1.2, color="#c2341c", glow=0.4), P("fire", (-0.55, 0.05, -0.75), size=2.0), P("fire", (0.6, 0.05, -0.8), size=2.4),
                   P("fire", (0.0, 0.05, -1.1), size=2.8), P("pile", (0, 0, 0), count=80, spread=0.9, tall=0.75), P("particles", what="embers", count=130),
                   P("particles", what="paper", count=16, wide=2.0), post(-0.85, 2.0), bough(0.95, 2.4, 1.0, 0.7, True)]}
    if "text" in a: s["props"].append(P("tag", (0, 0.52, 0.98), text=a["text"], size=0.95, strings=False, fit=0.7, t=0.35))
    if m: s["props"].append(batti((0, 0.52, -0.1), eyes="narrow", size=0.78))
    return s


def unroll(a, m, d):
    s = {"set": "hall", "tint": "teal", "cam": cam((0.5, 1.8, 4.4), (0, 0.7, 0), (-0.1, 1.15, 3.35), (0, 0.82, 0)),
         "props": [P("roll", (0.0, 0, 0.1), loop=0.78, unroll=[0.0, d * 0.8]), hanging(-0.80, 1.72, -0.5), hanging(0.85, 1.95, -0.8), P("shelf", (0, 0.35, -1.5), wide=2.6, count=3),
                   P("candle", (0.62, 0, 0.6), size=1.4), drum(-0.78, -0.3, 0.6), charm(0.7, 1.4, -0.7), post(0.82, 1.9), bough(-0.9, 1.75, 1.3, 0.65), motes(), dust()]}
    if "text" in a: s["props"].append(P("tag", (0.06, 0.46, 0.98), text=a["text"], size=0.9, strings=False, fit=0.66, t=round(d * 0.4, 2)))
    if m: s["props"].append(batti((0.0, 0, -0.15), pose="point", look=20, size=0.8))
    return s


def lens(a, m, d):
    s = {"set": "wood", "cam": cam((-0.25, 0.95, 4.2), (0, 1.14, 0), (0.18, 1.15, 3.15), (0.1, 1.24, 0), roll=3),
         "props": [P("lens", (0.10, 1.52, 0.4), text=a.get("text", "?"), size=1.15), P("shelf", (0, 0.2, -1.5), wide=3.0, count=5), P("coil", (-0.68, 0, -0.4), size=0.8, turn=20),
                   P("scroll", (0.6, 0, 0.5), turn=-30), P("pile", (0.75, 0, -0.5), count=18, spread=0.3, tall=0.35), P("candle", (0.45, 0, 0.7), size=1.5), hanging(-0.8, 2.0, -0.4),
                   bough(0.95, 0.5, 1.5, 0.65, True), post(-0.82, 1.6), motes(24), dust()]}
    if m: s["props"].append(batti((-0.22, 0, 0.0), pose="point", look=25, eyes="narrow", size=0.80))
    return s


def bar(a, m, d):
    s = {"set": "void", "tint": "teal", "cam": cam((0.25, 0.85, 4.6), (0, 1.36, 0), (-0.12, 1.05, 3.75), (0, 1.46, 0)),
         "props": [P("bar", (0.0, 1.66, 0.3), text=a.get("text", ""), size=1.0, **{"from": float(a.get("from", 0)), "to": float(a.get("to", 1)), "over": [0.15, d * 0.8]}),
                   P("coil", (-0.58, 0, 0.1), turn=25), P("coil", (0.64, 0, -0.3), turn=-30, size=0.75), P("moon", (0.5, 2.2, -4.0), size=1.6), charm(-0.85, 1.6, -0.8),
                   hanging(0.85, 1.9, -0.6), P("pile", (0.3, 0, 0.6), count=14, spread=0.3, tall=0.2), post(-0.85, 1.9), motes(), dust()]}
    if m: s["props"].append(batti((0.05, 0, -0.3), pose="up", eyes="wide", size=0.82))
    return s


def count(a, m, d):
    s = {"set": "wood", "cam": cam((0.6, 1.25, 4.8), (0.0, 0.92, 0), (0.05, 1.35, 3.8), (0.02, 1.08, 0)),
         "props": [P("stack", (0.28, 0, 0.25), count=int(a.get("n", 16)), over=[0.1, d * 0.8]), P("stack", (0.70, 0, -0.5), count=int(a.get("n", 16)), over=[0.3, d], color="#a88a58"),
                   P("shelf", (0, 0.2, -1.5), wide=3.0, count=5), hanging(-0.72, 1.95, -0.4), drum(-0.75, -0.4, 0.5), P("candle", (-0.3, 0, 0.75), size=1.4),
                   bough(-0.95, 2.2, 1.0, 0.7), post(0.85, 1.8), motes(24), dust(40)]}
    if "text" in a: s["props"].append(P("tag", (0.22, 0.52, 0.95), text=a["text"], size=0.9, strings=False, fit=0.62, t=round(d * 0.5, 2)))
    if m: s["props"].append(batti((-0.28, 0, 0.1), look=35, eyes="wide", size=0.85))
    return s


def walk(a, m, d):
    s = {"set": "snow", "rim": "#5fe8d8", "cam": cam((-0.5, 0.75, 5.4), (0, 1.0, 0), (0.3, 1.1, 3.9), (0, 1.02, 0)),
         "props": [P("moon", (-0.9, 2.6, -5.0), size=1.7), hanging(0.92, 1.85, -0.4), P("post", (0.95, 0, -0.5), tall=2.3), P("post", (-1.05, 0, -1.4), tall=1.9),
                   P("talisman", (-1.05, 1.9, -1.35), count=2), bough(-0.9, 2.2, 1.2, 0.85), bough(0.9, 0.35, 2.0, 0.7, True), P("coil", (0.55, 0, 0.5), size=0.4, turn=-20), dust(280, "snow")]}
    if m: s["props"].append(batti((0, 0, 0), pose="hold", look=-10))
    return s


def choices(a, m, d):
    words = [w.strip() for w in a.get("text", "1|2|3").split("|")][:3]
    s = {"set": "hall", "tint": "night", "cam": cam((0.35, 0.75, 4.9), (0, 1.14, 0), (-0.15, 1.05, 3.8), (0, 1.22, 0)),
         "props": [P("tag", ((i - (len(words) - 1) / 2) * 0.43, 1.64 - 0.14 * (i % 2), 0.2), text=w, size=0.9, fit=0.34, t=round(0.1 + i * d * 0.22, 2)) for i, w in enumerate(words)]
                  + [drum(-0.62, -0.2, 0.6), drum(0.62, -0.2, 0.6), hanging(-0.85, 2.0, -0.6), hanging(0.85, 2.1, -0.8), post(-0.85, 1.9), bough(0.95, 0.5, 1.6, 0.65, True), motes(), dust()]}
    if m: s["props"].append(batti((0, 0, -0.2), eyes="wide", size=0.85))
    return s


# how each picture arrives, when the story does not say: a new idea should be felt, not just appear
ARRIVE = {"well": "whip", "name": "tear", "shadow": "punch", "tag": "tear", "sleeper": "whip", "mumble": "whip", "hush": "punch",
          "hands": "punch", "pile": "punch", "unroll": "rise", "lens": "punch", "bar": "rise", "count": "whip", "walk": "tear", "choices": "rise"}


PICTURES = {
    "clock": (clock, "time: a big clock whose hands run (from= to=, hours)"),
    "well": (well, "a call or sound from somewhere: a well in the snow, rings rising"),
    "name": (name, "words that come to you: a paper strip unrolls out of the well (text=)"),
    "shadow": (shadow, "who or what is there: a tall cut-out woman on a lit screen, arms growing"),
    "tag": (tag, "a word someone says or thinks: a board drops on strings (text= tint=)"),
    "sleeper": (sleeper, "safety, night, someone asleep: a cot, a candle, floating z"),
    "mumble": (mumble, "a sleeper says something: close on the cot, a word board (text=)"),
    "hush": (hush, "secret, rule, warning: close on the keeper with a finger to the lips"),
    "door": (door, "something outside: a low door with cold light under it (text= a note lands by it)"),
    "hands": (hands, "the thing gets in: the door swings, long paper hands reach"),
    "eyes": (eyes, "the ending: the keeper's lamp dies and two eyes open behind"),
    "pile": (pile, "too much, waste, anger: a burning heap of scrolls (text=)"),
    "unroll": (unroll, "a long story, a list, everything again: a roll of paper running out (text=)"),
    "lens": (lens, "look closely, the real reason: a big magnifier (text=)"),
    "bar": (bar, "how full, how far, progress: a meter fills (text= from= to=)"),
    "count": (count, "piling up, how many: sheets stack one by one (n= text=)"),
    "choices": (choices, "options, mistakes, steps: up to three boards (text=\"a|b|c\")"),
    "walk": (walk, "travel, alone, later: the keeper with a lamp in the snow"),
}
SOUNDS_OF = {"clock": "heartbeat", "shadow": "rumble", "tag": "sparkle", "hands": "door", "door": "creak", "eyes": "boom", "pile": "rumble"}


def read(path):
    film = {"title": "paper", "music": "tension", "mascot": True, "shots": []}
    shot = None
    for n, raw in enumerate(open(path, encoding="utf-8"), 1):
        s = raw.strip()
        if not s or s.startswith("#"): continue
        if ":" not in s: stop(f"paper.txt line {n}: write it as \"word: value\"")
        key, val = (x.strip() for x in s.split(":", 1))
        key = key.lower()
        if key == "line":
            shot = {"n": n, "line": val}
            film["shots"].append(shot)
        elif shot is None:
            if key == "title": film["title"] = val
            elif key == "music":
                if val not in ("tension", "drip", "battle", "victory", "none"): stop(f"paper.txt line {n}: music is tension, drip, battle, victory or none")
                film["music"] = val
            elif key == "mascot": film["mascot"] = val.lower() not in ("no", "off", "false")
            else: stop(f"paper.txt line {n}: \"{key}\" is not known before the first line:. Use title, music or mascot")
        elif key in ("picture", "seconds", "sound", "arrive", "hush"): shot[key] = val
        else: stop(f"paper.txt line {n}: \"{key}\" is not known in a shot. Use picture, seconds, sound, arrive or hush")
    if not film["shots"]: stop("paper.txt has no \"line:\"")
    return film


def words_of(line): return line.replace(" / ", " ").replace("*", "").split()


def build(folder):
    story = read(os.path.join(folder, "paper.txt"))
    shots, captions, cues, problems = [], [], [], []
    t, last = 0.0, None
    for i, sh in enumerate(story["shots"]):
        where = f"paper.txt line {sh['n']}"
        if "picture" not in sh: stop(f"{where}: this line has no \"picture:\". Every line needs its own idea. See: python3 tools/paper.py list")
        parts = shlex.split(sh["picture"])
        kind, args = parts[0], {}
        if kind not in PICTURES: stop(f"{where}: there is no picture \"{kind}\". Choose one of: {', '.join(PICTURES)}")
        for p in parts[1:]:
            if "=" not in p: stop(f"{where}: after the picture's name write things like text=\"haan?\"")
            k, v = p.split("=", 1)
            args[k] = v
        nw = len(words_of(sh["line"]))
        try: d = float(sh["seconds"]) if "seconds" in sh else round(min(2.6, max(1.4, 0.34 * nw + 0.5)), 2)
        except ValueError: stop(f"{where}: seconds is a number")
        if not 0.8 <= d <= 5: stop(f"{where}: a picture is on for 0.8 to 5 seconds")
        shot = PICTURES[kind][0](args, story["mascot"], d)
        shot.update(id=f"s{i + 1}_{kind}", len=d)
        how = sh.get("arrive", ARRIVE.get(kind, "cut"))
        if how not in ("cut", "fade", "whip", "tear", "punch", "rise"): stop(f"{where}: arrive is cut, fade, whip, tear, punch or rise")
        if i == 0: how = "punch"
        shot["in"] = how
        if i == len(story["shots"]) - 1: shot["out"] = "black"
        else: shot.pop("out", None)
        if sh.get("hush", "").lower() == "yes": shot["hush"] = True
        shots.append(shot)
        if kind == last: problems.append(f"{where}: \"{kind}\" is used twice running: give this line another picture")
        last = kind
        if d > 3.0: problems.append(f"{where}: {d} s on one picture is slow for this style: cut the line in two")
        if nw / d > 4.5: problems.append(f"{where}: {nw} words in {d} s is too fast to read")
        # words arrive one after another over the first two thirds of the shot
        spread = min(d * 0.62, 0.23 * nw)
        times = [round(t + 0.05 + spread * k / max(1, nw), 2) for k in range(nw)]
        captions.append({"t": [round(t + 0.02, 2), round(t + d, 2)], "text": sh["line"], "style": "build", "times": times})
        snd = sh.get("sound", SOUNDS_OF.get(kind))
        if snd and snd != "none": cues.append({"at": round(t + (d * 0.45 if kind in ("eyes", "hands", "tag") else 0.1), 2), "name": snd, "gain": -9})
        t += d
    film = {"stage": "paper", "title": story["title"], "size": [720, 1280], "fps": 24, "shots": shots, "captions": captions,
            "sound": {"music": story["music"], "cues": cues}}
    out = os.path.join(folder, "film.json")
    json.dump(film, open(out, "w", encoding="utf-8"), indent=1, ensure_ascii=False)
    for p in problems: print("LOOK: " + p)
    tool = os.path.join(TOOLS, "film.py")
    r = subprocess.run([sys.executable, tool, "check", out])
    if r.returncode not in (0, 3): sys.exit(r.returncode)
    subprocess.run([sys.executable, tool, "sheet", out], check=True)
    print(f"{out}: {len(shots)} lines, {len(shots)} pictures, {t:.1f} s. Open out/sheet.jpg and look at every picture before you render.")
    return 3 if problems else 0


def main():
    a = sys.argv[1:]
    if a[:1] == ["list"]:
        for k, (_, say) in PICTURES.items(): print(f"{k:8} {say}")
        return
    if len(a) != 2 or a[0] != "build": sys.exit(__doc__)
    sys.exit(build(a[1]))


if __name__ == "__main__": main()
