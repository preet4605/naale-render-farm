"""Fast shape-key face generator for Steve V6 (no jaw bone, no skin weights).

Public API:
    make_face(out_dir, controls) -> dict of written GLB paths and elapsed ms

Controls (0..1, all optional):
    jaw_open   (clamped and mapped to max 0.40 of donor jaw_open)
    mouth_wide
    mouth_round
    lips_press
    smile
    sad
    blink
    blink_l
    blink_r
    squint
    brow_worry
    brow_angry
    brow_up
"""
import json
import shutil
import struct
import time
from pathlib import Path
import numpy as np

HERE = Path(__file__).resolve().parent
PARTS = HERE / "parts"

_CACHE = None


def _load_cache():
    global _CACHE
    if _CACHE is not None:
        return _CACHE
    data = np.load(PARTS / "face_shapes.npz", allow_pickle=False)
    names = [str(s) for s in data["shape_names"]]
    name_to_idx = {n: i for i, n in enumerate(names)}
    _CACHE = {
        "names": names,
        "idx": name_to_idx,
        "face_pos": data["face_pos"],
        "face_uv": data["face_uv"],
        "face_col": data["face_col"],
        "face_idx": data["face_idx"],
        "face_deltas": data["face_deltas"],
        "lower_teeth_pos": data["lower_teeth_pos"],
        "lower_teeth_col": data["lower_teeth_col"],
        "lower_teeth_idx": data["lower_teeth_idx"],
        "lower_teeth_deltas": data["lower_teeth_deltas"],
        "tongue_pos": data["tongue_pos"],
        "tongue_col": data["tongue_col"],
        "tongue_idx": data["tongue_idx"],
        "tongue_deltas": data["tongue_deltas"],
        "upper_teeth_pos": data["upper_teeth_pos"],
        "upper_teeth_col": data["upper_teeth_col"],
        "upper_teeth_idx": data["upper_teeth_idx"],
        "upper_teeth_deltas": data["upper_teeth_deltas"],
        "cavity_pos": data["cavity_pos"],
        "cavity_col": data["cavity_col"],
        "cavity_idx": data["cavity_idx"],
    }
    return _CACHE


def recompute_normals(pos, faces):
    nrm = np.zeros_like(pos, dtype=np.float32)
    v0 = pos[faces[:, 0]]
    v1 = pos[faces[:, 1]]
    v2 = pos[faces[:, 2]]
    fn = np.cross(v1 - v0, v2 - v0)
    np.add.at(nrm, faces[:, 0], fn)
    np.add.at(nrm, faces[:, 1], fn)
    np.add.at(nrm, faces[:, 2], fn)
    lens = np.linalg.norm(nrm, axis=1, keepdims=True)
    return nrm / np.maximum(lens, 1e-12)


def write_glb(path, pos, norm, indices, uv=None, color=None, roughness=0.75, base_color=(1.0, 1.0, 1.0)):
    pos = np.asarray(pos, dtype="<f4")
    norm = np.asarray(norm, dtype="<f4")
    indices = np.asarray(indices, dtype="<u4").ravel()

    chunks = []
    bvs = []
    accs = []
    offset = 0

    def add_buf(arr, comp_type, acc_type, target=None, min_max=False):
        nonlocal offset
        raw = arr.tobytes()
        pad = (4 - (len(raw) % 4)) % 4
        padded = raw + b"\x00" * pad
        bv = {"buffer": 0, "byteOffset": offset, "byteLength": len(raw)}
        if target is not None:
            bv["target"] = target
        bvs.append(bv)
        acc = {
            "bufferView": len(bvs) - 1,
            "byteOffset": 0,
            "componentType": comp_type,
            "count": int(arr.shape[0]),
            "type": acc_type,
        }
        if min_max:
            acc["min"] = [float(x) for x in arr.min(axis=0)]
            acc["max"] = [float(x) for x in arr.max(axis=0)]
        accs.append(acc)
        chunks.append(padded)
        offset += len(padded)
        return len(accs) - 1

    attrs = {
        "POSITION": add_buf(pos, 5126, "VEC3", target=34962, min_max=True),
        "NORMAL": add_buf(norm, 5126, "VEC3", target=34962),
    }
    if uv is not None:
        attrs["TEXCOORD_0"] = add_buf(np.asarray(uv, dtype="<f4"), 5126, "VEC2", target=34962)
    if color is not None:
        c = np.asarray(color, dtype="<f4")
        if c.ndim == 2 and c.shape[1] == 3:
            c = np.hstack([c, np.ones((len(c), 1), dtype="<f4")])
        attrs["COLOR_0"] = add_buf(c, 5126, "VEC4", target=34962)
    idx_acc = add_buf(indices, 5125, "SCALAR", target=34963)

    gltf = {
        "asset": {"version": "2.0", "generator": "steve_v6_face/face_shapes.py"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"name": path.stem, "mesh": 0}],
        "meshes": [{"name": path.stem, "primitives": [{"attributes": attrs, "indices": idx_acc, "material": 0}]}],
        "materials": [
            {
                "name": path.stem,
                "pbrMetallicRoughness": {
                    "baseColorFactor": [float(base_color[0]), float(base_color[1]), float(base_color[2]), 1.0],
                    "metallicFactor": 0.0,
                    "roughnessFactor": float(roughness),
                },
            }
        ],
        "buffers": [{"byteLength": offset}],
        "bufferViews": bvs,
        "accessors": accs,
    }
    jbytes = json.dumps(gltf, separators=(",", ":")).encode("utf-8")
    jbytes += b" " * ((4 - (len(jbytes) % 4)) % 4)
    bb = b"".join(chunks)
    total = 12 + 8 + len(jbytes) + 8 + len(bb)
    path.write_bytes(
        struct.pack("<4sII", b"glTF", 2, total)
        + struct.pack("<I4s", len(jbytes), b"JSON")
        + jbytes
        + struct.pack("<I4s", len(bb), b"BIN\x00")
        + bb
    )


def _clamp01(x):
    return float(max(0.0, min(1.0, x)))


def _controls_to_weights(controls, name_to_idx):
    n = len(name_to_idx)
    w = np.zeros(n, dtype=np.float32)

    def add(shape_name, val):
        if shape_name in name_to_idx and val > 0.0:
            i = name_to_idx[shape_name]
            w[i] = min(1.6, w[i] + float(val))

    c = controls or {}

    # jaw_open maps 0..1 -> max 0.40 (prevents long pointed chin)
    jaw = _clamp01(c.get("jaw_open", 0.0)) * 0.40
    add("jaw_open", jaw)

    # mouth_wide / mouth_round (matching ep03/pipeline/characters.py names)
    wide = _clamp01(c.get("mouth_wide", 0.0))
    if wide > 0.0:
        add("mouth_retract", wide * 0.9)
        add("lip_retract_up", wide * 0.35)

    rnd = _clamp01(c.get("mouth_round", 0.0))
    if rnd > 0.0:
        add("lip_purse", rnd * 0.55)
        add("mouth_protusion", rnd * 0.40)
        add("jaw_open", rnd * 0.14)

    press = _clamp01(c.get("lips_press", 0.0))
    if press > 0.0:
        add("lips_press", press * 0.45)

    smile = _clamp01(c.get("smile", 0.0))
    if smile > 0.0:
        add("smile", smile)

    sad = _clamp01(c.get("sad", 0.0))
    if sad > 0.0:
        add("mouth_down", sad * 0.85)
        add("brow_inner_up_l", sad * 0.5)
        add("brow_inner_up_r", sad * 0.5)

    blink = _clamp01(c.get("blink", 0.0))
    blink_l = max(blink, _clamp01(c.get("blink_l", 0.0)))
    blink_r = max(blink, _clamp01(c.get("blink_r", 0.0)))
    add("blink_l", blink_l)
    add("blink_r", blink_r)

    squint = _clamp01(c.get("squint", 0.0))
    if squint > 0.0:
        add("squint_l", squint)
        add("squint_r", squint)

    bw = _clamp01(c.get("brow_worry", 0.0))
    if bw > 0.0:
        add("brow_inner_up_l", bw * 1.6)
        add("brow_inner_up_r", bw * 1.6)
        add("brow_down_l", bw * 0.25)
        add("brow_down_r", bw * 0.25)

    ba = _clamp01(c.get("brow_angry", 0.0))
    if ba > 0.0:
        add("brow_down_l", ba)
        add("brow_down_r", ba)

    bu = _clamp01(c.get("brow_up", 0.0))
    if bu > 0.0:
        add("brow_up_l", bu)
        add("brow_up_r", bu)

    return w


def make_face(out_dir, controls=None):
    t0 = time.perf_counter()
    out_dir = Path(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    cache = _load_cache()
    w = _controls_to_weights(controls, cache["idx"])

    # Apply weighted sum of shape deltas
    active = np.nonzero(w > 1e-6)[0]

    # Face
    f_pos = cache["face_pos"].copy()
    if len(active):
        f_pos += np.tensordot(w[active], cache["face_deltas"][active], axes=(0, 0))
    f_nrm = recompute_normals(f_pos, cache["face_idx"])
    face_path = out_dir / "sn_face.glb"
    write_glb(face_path, f_pos, f_nrm, cache["face_idx"], uv=cache["face_uv"], color=cache["face_col"], roughness=0.77)

    # Teeth & tongue: only the jaw moves them (lip shapes stretched the teeth)
    jaw_i = cache["idx"]["jaw_open"]
    paths = {"face": str(face_path)}
    for name in ("upper_teeth", "lower_teeth", "tongue"):
        p = cache[f"{name}_pos"].copy()
        if w[jaw_i] > 0:
            p += w[jaw_i] * cache[f"{name}_deltas"][jaw_i]
        idx = cache[f"{name}_idx"]
        nrm = recompute_normals(p, idx)
        out_p = out_dir / f"sn_{name}.glb"
        write_glb(out_p, p, nrm, idx, color=cache[f"{name}_col"], roughness=0.53)
        paths[name] = str(out_p)

    # Dark inside-of-mouth cavity
    cav_p = cache["cavity_pos"]
    cav_idx = cache["cavity_idx"]
    cav_nrm = recompute_normals(cav_p, cav_idx)
    cav_path = out_dir / "sn_mouth_cavity.glb"
    write_glb(cav_path, cav_p, cav_nrm, cav_idx, color=cache["cavity_col"], roughness=0.95, base_color=(0.04, 0.012, 0.012))
    paths["cavity"] = str(cav_path)

    # Eyes stay fixed in sockets (copy from parts/)
    for eye in ("eye_l", "eye_r"):
        dst = out_dir / f"sn_{eye}.glb"
        shutil.copy2(PARTS / f"sn_{eye}.glb", dst)
        paths[eye] = str(dst)

    elapsed_ms = (time.perf_counter() - t0) * 1000.0
    paths["elapsed_ms"] = elapsed_ms
    return paths
