"""Tony's head for one frame: skin, strand hair, brows, goatee, lashes, eyes, teeth.

Static parts come from tony/parts/ (built by prepare_head.py). Per-frame GLBs are
cached by content in tony/.heads.
"""
import hashlib
import json
import sys
from pathlib import Path
import numpy as np

HERE = Path(__file__).resolve().parent
LOCAL_PARTS = HERE / "parts"
SRC_HEAD = HERE.parent / "tony_head_v1"
SRC_PARTS = SRC_HEAD / "parts"

sys.path.insert(0, str(HERE.parents[1] / "human"))
import neck_bend
sys.path.pop(0)

sys.path.insert(0, str(SRC_HEAD))
import tony_head as _base_th
sys.path.pop(0)

sys.path.insert(0, str(HERE))
import prepare_head as ph
sys.path.pop(0)
ph.ensure()

TEXTURES = [LOCAL_PARTS / f"tony_skin_{k}.png" for k in ("col", "nrm", "orm")]
VERSION = "v19"

FACE_CONTROLS = (
    "jaw_open", "mouth_wide", "mouth_round", "lips_press",
    "smile", "smile_l", "smile_r", "sad",
    "blink", "blink_l", "blink_r", "squint",
    "brow_worry", "brow_angry", "brow_up", "brow_up_l", "brow_up_r",
)

CACHE_DIR = HERE / ".heads"
_CACHE = None

# model space -> character space
H_SCALE = .92
T_OFF = np.array([0, .014, 1.718 - 1.746 * H_SCALE])
# helmet shell units (see character.py)
MM = 1.88 / 1680.0
HZ0 = 1352.0


def _load():
    global _CACHE
    if _CACHE is not None:
        return _CACHE
    shapes = np.load(SRC_PARTS / "face_shapes.npz", allow_pickle=False)
    deltas = shapes["face_deltas"].astype(np.float32).copy()
    deltas[..., 0] *= 0.96
    mouth = np.load(SRC_PARTS / "tony_mouth.npz", allow_pickle=False)
    c = {
        "idx": {str(n): i for i, n in enumerate(shapes["shape_names"])},
        "face_idx": shapes["face_idx"].astype(np.int32).reshape(-1, 3),
        "deltas": deltas,
    }
    for name, path in (("base", "tony_base.npz"), ("hair", "tony_hair.npz"),
                       ("bound", "tony_bound.npz"), ("iris", "tony_iris.npz")):
        with np.load(LOCAL_PARTS / path, allow_pickle=False) as d:
            c[name] = {k: d[k] for k in d.files}
    c["mouth"] = {k: mouth[k] for k in mouth.files}
    _CACHE = c
    return c


def xform(pos, plate=0.0):
    out = (pos * H_SCALE + T_OFF).astype(np.float32)
    if plate:
        # Retract only surfaces behind the descending leading edge.
        hidden = np.clip((out[:, 2] - (1.607 + .18 * (1 - plate))) / .028, 0, 1)
        out[:, 1] += hidden * .019 * plate
        out[:, 0] *= 1 - hidden * .17 * plate
    return out


def _smooth(t):
    t = np.clip(t, 0.0, 1.0)
    return t * t * (3 - 2 * t)


def inside_helmet(pos, helmet_open):
    """Press hair under whichever plates are over it at this point of the fold
    (same timing and shapes as the lamellae in character.py)."""
    p = 1.0 - helmet_open
    if p <= 0:
        return pos
    deploy = lambda start, dur: _smooth((p - start) / dur)
    crown, ears, seal = deploy(.36, .22), deploy(.44, .20), deploy(.78, .18)
    rise = deploy(0.0, .43)
    zl = pos[:, 2] / MM - HZ0
    t = np.clip((zl - 82.0) / 200.0, 0.0, 0.93)
    brow = np.clip((t - .52) / .26, 0, 1)
    arc = 1.38 - .32 * rise * (1 - ears) + .86 * ears + .89 * crown * brow * brow * (3 - 2 * brow)
    rim = np.maximum(.008, .92 * (1 - np.minimum(1, t / .52)))
    arc = arc + seal * (np.pi - rim - arc)
    yc = 14.0 * MM
    from_back = np.pi - np.abs(np.arctan2(pos[:, 0], -(pos[:, 1] - yc)))
    top = (30 + 252 * rise + HZ0) * MM                     # highest point reached
    under = _smooth((arc + .30 - from_back) / .30) * _smooth((top + .02 - pos[:, 2]) / .02)
    under = np.maximum(under * _smooth(p / .25), seal)
    dome = np.maximum(.06, np.cos((t - .36) * np.pi * .78)) ** .65
    w = ((82 * dome + 4) * (1 - seal) + 74 * dome * (1 - .08 * np.sin(np.pi * t)) * seal) * MM - .0042
    front = pos[:, 1] < yc
    depth = ((109 * dome + 4) * (1 - seal) + np.where(front, 90.0, 104.0) * dome * seal) * MM - .0042
    r = np.hypot(pos[:, 0] / w, (pos[:, 1] - yc) / depth)
    k = 1 - under * (1 - np.minimum(1.0, 1.0 / np.maximum(r, 1e-9)))
    out = pos.copy()
    out[:, 0] *= k
    out[:, 1] = yc + (pos[:, 1] - yc) * k
    high = (82.0 + 200.0 * .93 + HZ0) * MM - .004
    out[:, 2] -= under * np.maximum(0, pos[:, 2] - high)
    return out.astype(np.float32)


def _weights(c, idx):
    w = _base_th._controls_to_weights(c, idx)
    for side in ("blink_l", "blink_r"):         # relaxed lids rest on the iris
        i = idx[side]
        w[i] = .10 + .90 * min(1.0, float(w[i]))
    return w


def _teeth(upper, drop, mouth_round):
    """Separate rounded crowns along the dental arch (model space)."""
    widths = [.0076, .0060, .0062, .0056, .0052] if upper else [.0050, .0053, .0058, .0056, .0052]
    lat, lon = 7, 12
    P, F, C = [], [], []
    base = 0
    rng = np.random.default_rng(3 if upper else 4)
    for s in (-1.0, 1.0):
        x = 0.0
        for k, wd in enumerate(widths):
            cx = s * (x + wd / 2)
            x += wd
            lateral = abs(cx) / .027
            cy = -.0806 + .0125 * lateral ** 2 + (.0 if upper else .0026)
            height = (.0105 if upper else .0095) * (1.0 - .10 * (k == 1) - .12 * (k >= 3)) * rng.uniform(.95, 1.03)
            edge = (1.6704 + .0005 * (k == 1) + .0011 * lateral ** 2) if upper else (1.6716 - drop)
            cz = edge + height / 2 if upper else edge - height / 2
            v = np.linspace(-np.pi / 2, np.pi / 2, lat)
            u = np.linspace(-np.pi, np.pi, lon, endpoint=False)
            V, U = np.meshgrid(v, u, indexing="ij")
            sq = lambda a, e: np.sign(a) * np.abs(a) ** e
            px = sq(np.cos(V), .45) * sq(np.cos(U), .45) * (wd / 2 - .00022)
            py = sq(np.cos(V), .45) * sq(np.sin(U), .7) * .0017
            pz = sq(np.sin(V), .45) * height / 2
            turn = s * .55 * lateral ** 1.5 * (1 if k < 3 else 1.4)
            qx = px * np.cos(turn) - py * np.sin(turn)
            qy = px * np.sin(turn) + py * np.cos(turn)
            P.append(np.stack([cx + qx, cy + qy, cz + pz], -1).reshape(-1, 3))
            ids = np.arange(lat * lon).reshape(lat, lon) + base
            a, b = ids[:-1], np.roll(ids, -1, 1)[:-1]
            c, d = ids[1:], np.roll(ids, -1, 1)[1:]
            F.append(np.concatenate([np.stack([a, b, d], -1).reshape(-1, 3), np.stack([a, d, c], -1).reshape(-1, 3)]))
            tone = (.92 - .42 * lateral ** 2) * rng.uniform(.93, 1.05)
            gum = np.clip(pz / height + .5, 0, 1)
            if not upper:
                gum = 1 - gum
                tone *= .78
            col = np.array([.50, .44, .32]) * tone
            col = col * (1 - .30 * gum.reshape(-1, 1)) * (1 - .35 * np.abs(np.cos(U)).reshape(-1, 1) ** 6)
            C.append(col)
            base += lat * lon
    P, F, C = np.concatenate(P), np.concatenate(F), np.concatenate(C)
    if mouth_round > .4:                        # lips close round the teeth
        P[:, 1] += .004 * min(1, (mouth_round - .4) / .5)
    return P.astype(np.float32), F.astype(np.int32), C.astype(np.float32)


def _lashes(f_pos, base):
    """Dark lash line and lashes on the moving lid edges."""
    rng = np.random.default_rng(9)
    paths, ups, widths, cols = [], [], [], []
    black = np.array([.010, .006, .004])
    for side, s in (("l", 1.0), ("r", -1.0)):
        for half in ("up", "low"):
            ids = base[f"lid_{half}_{side}"]
            line = f_pos[ids].astype(np.float64)
            line = line[np.argsort(line[:, 0])]
            x = np.linspace(line[0, 0], line[-1, 0], 46)
            pts = np.stack([x, np.interp(x, line[:, 0], line[:, 1]) - .00045, np.interp(x, line[:, 0], line[:, 2])], 1)
            u = np.linspace(0, 1, len(x))
            outer = u if s > 0 else 1 - u
            upper = half == "up"
            # the line itself, as short overlapping dabs
            seg = np.stack([pts[:-1], (pts[:-1] + pts[1:]) / 2, pts[1:]], 1)
            paths.append(seg)
            ups.append(np.broadcast_to([0, -1.0, 0], seg.shape))
            wd = (.0006 + .0006 * np.sin(np.pi * u[:-1]) * (.5 + outer[:-1])) if upper else np.full(len(x) - 1, .00033)
            widths.append(np.repeat(wd[:, None], 3, 1))
            cols.append(np.broadcast_to(black if upper else black * 4, seg.shape))
            # lashes
            n = 62 if upper else 24
            q = rng.uniform(.04, .97, n)
            root = np.stack([np.interp(q, u, pts[:, k]) for k in range(3)], 1)
            o = q if s > 0 else 1 - q
            length = (rng.uniform(.0028, .0046, n) * (.6 + .55 * o)) if upper else rng.uniform(.0010, .0019, n)
            t = np.linspace(0, 1, 3)[None, :, None]
            d = np.stack([s * (o - .45) * .8, np.full(n, -.85), np.full(n, .12 if upper else -.45)], 1)
            d /= np.linalg.norm(d, axis=1, keepdims=True)
            strand = root[:, None] + d[:, None] * length[:, None, None] * t
            strand[:, :, 2] += (.0016 if upper else -.0003) * (t[:, :, 0] ** 2)
            paths.append(strand)
            ups.append(np.broadcast_to([0, -.4, 1.0], strand.shape))
            widths.append(np.array([.00028, .00018, .00004])[None] * np.ones((n, 1)))
            cols.append(np.broadcast_to(black, strand.shape))
    return ph.ribbons(np.concatenate(paths), np.concatenate(ups).astype(float),
                      np.concatenate(widths), np.concatenate(cols).astype(float))


def _glints(iris):
    """One small wet highlight on each eye."""
    P, F = [], []
    octa = np.array([[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]], float)
    faces = np.array([[0, 2, 4], [2, 1, 4], [1, 3, 4], [3, 0, 4], [2, 0, 5], [1, 2, 5], [3, 1, 5], [0, 3, 5]])
    for k, side in enumerate(("eye_l", "eye_r")):
        c = iris[f"{side}_front"] + np.array([-.0021, -.00035, .0010])
        P.append(c + octa * np.array([.00058, .00020, .00048]))
        F.append(faces + 6 * k)
    return np.concatenate(P).astype(np.float32), np.concatenate(F).astype(np.int32)


def _controls_hash(controls: dict) -> str:
    clean = {k: round(float(controls.get(k, 0.0)), 4) for k in FACE_CONTROLS if float(controls.get(k, 0.0)) > 0.0}
    raw = json.dumps(clean, sort_keys=True, separators=(",", ":")).encode("utf-8")
    return hashlib.sha1(raw).hexdigest()[:10]


def _write(path, pos, nrm, idx, uv=None, color=None, roughness=.7):
    tmp = path.with_suffix(".tmp")
    _base_th.write_glb(tmp, pos, nrm, idx, uv=uv, color=color, roughness=roughness)
    tmp.replace(path)


def make_head_cached(controls, pose, cover, plate, helmet_open):
    c = dict(controls)
    c.setdefault("lips_press", .42)
    nr, hr = [pose.get(k, (0, 0, 0)) for k in ("neck", "head")]
    h = VERSION + _controls_hash(c) + hashlib.sha1(str((nr, hr, plate, VERSION)).encode()).hexdigest()[:10]

    CACHE_DIR.mkdir(parents=True, exist_ok=True)
    names = ["face", "brows", "beard", "lashes", "hair", "upper_teeth", "lower_teeth", "tongue", "cavity", "eye_l", "eye_r", "glint"]
    paths = {n: CACHE_DIR / f"tn_{n}_{h}.glb" for n in names}
    # hair does not depend on the face, only on the helmet
    paths["hair"] = CACHE_DIR / f"tn_hair_{VERSION}_{helmet_open:.4f}.glb"
    if cover >= 1:
        del paths["hair"]
    if c.get("jaw_open", 0) + .35 * c.get("mouth_round", 0) < .025:
        for name in ("upper_teeth", "lower_teeth", "tongue"):
            del paths[name]
    if plate > .65:
        for name in ("brows", "lashes", "eye_l", "eye_r", "glint"):
            del paths[name]
    out = {k: str(v) for k, v in paths.items()}
    if all(p.exists() for p in paths.values()):
        return out

    cache = _load()
    base = cache["base"]
    F = cache["face_idx"]
    w = _weights(c, cache["idx"])
    active = np.nonzero(w > 1e-6)[0]
    f_pos = base["pos"].copy()
    f_pos += np.tensordot(w[active], cache["deltas"][active], axes=(0, 0))

    smile_l = _base_th._clamp01(c.get("smile_l", 0.0))
    smile_r = _base_th._clamp01(c.get("smile_r", 0.0))
    if smile_l > 0.0 or smile_r > 0.0:
        sd = cache["deltas"][cache["idx"]["smile"]]
        x = base["pos"][:, 0]
        if smile_l > 0.0:
            f_pos += sd * (smile_l * np.clip((0.008 - x) / 0.016, 0.0, 1.0))[:, None]
        if smile_r > 0.0:
            f_pos += sd * (smile_r * np.clip((x + 0.008) / 0.016, 0.0, 1.0))[:, None]

    face = xform(f_pos, plate)
    weights = neck_bend.make_weights(xform(base["pos"], plate), F, offset=(0, 0, 0),
                                     z_chest=1.548, z_neck=1.601, z_head=1.664,
                                     jaw_delta=cache["deltas"][cache["idx"]["jaw_open"]])
    # Tuck the flared base of the scan inside the bellows.
    tuck = np.clip((1.625 - face[:, 2]) / .052, 0, 1)
    face[:, :2] *= (1 - .21 * tuck[:, None])
    face[:, 1] -= .013 * tuck
    face = neck_bend.bend(face, nr, hr, (0, 0, 1.505119), (0, 0, 1.594643), (0, 0, 0), weights)
    vmap = base["vmap"]
    _write(paths["face"], face[vmap], _base_th.recompute_normals(face, F)[vmap], base["idx"], uv=base["uv"])

    b = cache["bound"]
    for key, name, rough in (("brows", "brow", .8), ("beard", "beard", .8)):
        if key not in paths:
            continue
        pos, nrm = _base_th.transform_locks(f_pos, F, b[f"{name}_tri"], b[f"{name}_bary"],
                                            b[f"{name}_local_pos"], b[f"{name}_local_nrm"])
        _write(paths[key], xform(pos, plate), nrm, b[f"{name}_idx"], color=b[f"{name}_col"], roughness=rough)

    if "lashes" in paths:
        pos, nrm, idx, col = _lashes(f_pos, base)
        _write(paths["lashes"], xform(pos, plate), nrm, idx, color=col, roughness=.6)

    if "hair" in paths and not paths["hair"].exists():
        hair = cache["hair"]
        _write(paths["hair"], inside_helmet(xform(hair["pos"], plate), helmet_open), hair["nrm"], hair["idx"],
               color=hair["col"], roughness=.80)

    mouth = cache["mouth"]
    jaw_i = cache["idx"]["jaw_open"]
    low = mouth["lower_teeth_deltas"][jaw_i]
    drop = float(-low[:, 2].mean()) * float(w[jaw_i])
    rnd = _base_th._clamp01(c.get("mouth_round", 0))
    for name in ("upper_teeth", "lower_teeth"):
        if name not in paths:
            continue
        p, idx, col = _teeth(name == "upper_teeth", drop, rnd)
        _write(paths[name], xform(p, plate), _base_th.recompute_normals(p, idx), idx, color=col, roughness=.28)
    if "tongue" in paths:
        p = mouth["tongue_pos"] + w[jaw_i] * mouth["tongue_deltas"][jaw_i] + np.array([0, .0032, -.0045])
        idx = mouth["tongue_idx"].reshape(-1, 3)
        p = p.astype(np.float32)
        _write(paths["tongue"], xform(p, plate), _base_th.recompute_normals(p, idx), idx,
               color=np.tile([.16, .045, .040], (len(p), 1)), roughness=.45)

    cav = mouth["cavity_pos"].astype(np.float32).copy()
    cav[:, 1] += .006
    cidx = mouth["cavity_idx"].reshape(-1, 3)
    mid = cav.mean(0)
    cav[:, [0, 2]] = mid[[0, 2]] + (cav[:, [0, 2]] - mid[[0, 2]]) * 1.12
    _write(paths["cavity"], xform(cav, plate), _base_th.recompute_normals(cav, cidx), cidx,
           color=np.tile([.008, .002, .002], (len(cav), 1)), roughness=.95)

    iris = cache["iris"]
    for eye in ("eye_l", "eye_r"):
        if eye in paths:
            _write(paths[eye], xform(iris[f"{eye}_pos"], plate), iris[f"{eye}_nrm"], iris[f"{eye}_idx"],
                   color=iris[f"{eye}_col"], roughness=.08)
    if "glint" in paths:
        p, idx = _glints(iris)
        _write(paths["glint"], xform(p, plate), _base_th.recompute_normals(p, idx), idx, roughness=.1)
    return out
