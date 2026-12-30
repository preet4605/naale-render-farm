"""Standalone Tony V1 head generator.

Public API:
    make_head(out_dir, controls=None) -> dict of written GLB paths and elapsed_ms

Writes for one frame (in < 0.3 s):
  tn_face.glb
  tn_eye_l.glb, tn_eye_r.glb (dark brown iris)
  tn_upper_teeth.glb, tn_lower_teeth.glb, tn_tongue.glb, tn_mouth_cavity.glb
  tn_brows.glb (bound to face triangles; Steve's scaled 0.8, denser, almost black)
  tn_beard.glb (bound to face triangles; moustache 0.45 len + goatee + soul patch)
Hair (parts/hair_locks.glb) is static and reused.

Controls (0..1, all optional):
  jaw_open, mouth_wide, mouth_round, lips_press, smile, smile_l, smile_r, sad,
  blink, blink_l, blink_r, squint, brow_worry, brow_angry, brow_up, brow_up_l, brow_up_r
"""
import json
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
    locks = np.load(PARTS / "locks_bind.npz", allow_pickle=False)
    eyes = np.load(PARTS / "tony_eyes.npz", allow_pickle=False)
    mouth = np.load(PARTS / "tony_mouth.npz", allow_pickle=False)
    face_pos = np.load(PARTS / "face_tony_pos.npy")
    face_col = np.load(PARTS / "face_tony_col.npy")
    names = [str(s) for s in data["shape_names"]]
    name_to_idx = {n: i for i, n in enumerate(names)}
    face_deltas = data["face_deltas"].astype(np.float32).copy()
    face_deltas[..., 0] *= 0.96
    _CACHE = {
        "names": names,
        "idx": name_to_idx,
        "face_pos": face_pos.astype(np.float32),
        "face_uv": data["face_uv"].astype(np.float32),
        "face_col": face_col.astype(np.float32),
        "face_idx": data["face_idx"].astype(np.int32),
        "face_deltas": face_deltas,
        "lower_teeth_pos": mouth["lower_teeth_pos"].astype(np.float32),
        "lower_teeth_col": mouth["lower_teeth_col"].astype(np.float32),
        "lower_teeth_idx": mouth["lower_teeth_idx"].astype(np.int32),
        "lower_teeth_deltas": mouth["lower_teeth_deltas"].astype(np.float32),
        "tongue_pos": mouth["tongue_pos"].astype(np.float32),
        "tongue_col": mouth["tongue_col"].astype(np.float32),
        "tongue_idx": mouth["tongue_idx"].astype(np.int32),
        "tongue_deltas": mouth["tongue_deltas"].astype(np.float32),
        "upper_teeth_pos": mouth["upper_teeth_pos"].astype(np.float32),
        "upper_teeth_col": mouth["upper_teeth_col"].astype(np.float32),
        "upper_teeth_idx": mouth["upper_teeth_idx"].astype(np.int32),
        "upper_teeth_deltas": mouth["upper_teeth_deltas"].astype(np.float32),
        "cavity_pos": mouth["cavity_pos"].astype(np.float32),
        "cavity_col": mouth["cavity_col"].astype(np.float32),
        "cavity_idx": mouth["cavity_idx"].astype(np.int32),
        "eye_l_pos": eyes["eye_l_pos"].astype(np.float32),
        "eye_l_nrm": eyes["eye_l_nrm"].astype(np.float32),
        "eye_l_col": eyes["eye_l_col"].astype(np.float32),
        "eye_l_idx": eyes["eye_l_idx"].astype(np.int32),
        "eye_r_pos": eyes["eye_r_pos"].astype(np.float32),
        "eye_r_nrm": eyes["eye_r_nrm"].astype(np.float32),
        "eye_r_col": eyes["eye_r_col"].astype(np.float32),
        "eye_r_idx": eyes["eye_r_idx"].astype(np.int32),
        "brow_tri": locks["brow_tri"].astype(np.int32),
        "brow_bary": locks["brow_bary"].astype(np.float32),
        "brow_local_pos": locks["brow_local_pos"].astype(np.float32),
        "brow_local_nrm": locks["brow_local_nrm"].astype(np.float32),
        "brow_uv": locks["brow_uv"].astype(np.float32),
        "brow_col": locks["brow_col"].astype(np.float32),
        "brow_idx": locks["brow_idx"].astype(np.int32),
        "beard_tri": locks["beard_tri"].astype(np.int32),
        "beard_bary": locks["beard_bary"].astype(np.float32),
        "beard_local_pos": locks["beard_local_pos"].astype(np.float32),
        "beard_local_nrm": locks["beard_local_nrm"].astype(np.float32),
        "beard_uv": locks["beard_uv"].astype(np.float32),
        "beard_col": locks["beard_col"].astype(np.float32),
        "beard_idx": locks["beard_idx"].astype(np.int32),
    }
    return _CACHE


def recompute_normals(pos, faces):
    nrm = np.zeros_like(pos, dtype=np.float32)
    v0, v1, v2 = pos[faces[:, 0]], pos[faces[:, 1]], pos[faces[:, 2]]
    fn = np.cross(v1 - v0, v2 - v0)
    np.add.at(nrm, faces[:, 0], fn)
    np.add.at(nrm, faces[:, 1], fn)
    np.add.at(nrm, faces[:, 2], fn)
    return nrm / np.maximum(np.linalg.norm(nrm, axis=1, keepdims=True), 1e-12)


def transform_locks(face_pos, face_tris, tri_idx, bary, local_pos, local_nrm):
    tv = face_tris[tri_idx]
    v0, v1, v2 = face_pos[tv[:, 0]], face_pos[tv[:, 1]], face_pos[tv[:, 2]]
    origin = v0 * bary[:, 0:1] + v1 * bary[:, 1:2] + v2 * bary[:, 2:3]
    e1 = v1 - v0
    e1 /= np.maximum(np.linalg.norm(e1, axis=1, keepdims=True), 1e-12)
    n = np.cross(v1 - v0, v2 - v0)
    n /= np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)
    e2 = np.cross(n, e1)
    w_pos = (
        origin[:, None, :]
        + local_pos[:, :, 0:1] * e1[:, None, :]
        + local_pos[:, :, 1:2] * e2[:, None, :]
        + local_pos[:, :, 2:3] * n[:, None, :]
    )
    w_nrm = (
        local_nrm[:, :, 0:1] * e1[:, None, :]
        + local_nrm[:, :, 1:2] * e2[:, None, :]
        + local_nrm[:, :, 2:3] * n[:, None, :]
    )
    w_nrm /= np.maximum(np.linalg.norm(w_nrm, axis=2, keepdims=True), 1e-12)
    return w_pos.reshape(-1, 3), w_nrm.reshape(-1, 3)


def write_glb(path, pos, norm, indices, uv=None, color=None, roughness=0.75, base_color=(1.0, 1.0, 1.0)):
    pos = np.asarray(pos, dtype="<f4")
    norm = np.asarray(norm, dtype="<f4")
    indices = np.asarray(indices, dtype="<u4").ravel()

    chunks, bvs, accs = [], [], []
    offset = 0

    def add_buf(arr, comp_type, acc_type, target=None, min_max=False):
        nonlocal offset
        raw = arr.tobytes()
        pad = (4 - (len(raw) % 4)) % 4
        bv = {"buffer": 0, "byteOffset": offset, "byteLength": len(raw)}
        if target is not None:
            bv["target"] = target
        bvs.append(bv)
        acc = {"bufferView": len(bvs) - 1, "byteOffset": 0, "componentType": comp_type, "count": int(arr.shape[0]), "type": acc_type}
        if min_max:
            acc["min"] = [float(x) for x in arr.min(axis=0)]
            acc["max"] = [float(x) for x in arr.max(axis=0)]
        accs.append(acc)
        chunks.append(raw + b"\x00" * pad)
        offset += len(raw) + pad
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

    mat = {
        "name": path.stem,
        "pbrMetallicRoughness": {
            "baseColorFactor": [float(base_color[0]), float(base_color[1]), float(base_color[2]), 1.0],
            "metallicFactor": 0.0,
            "roughnessFactor": float(roughness),
        },
    }
    gltf = {
        "asset": {"version": "2.0", "generator": "tony_head_v1/tony_head.py"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"name": path.stem, "mesh": 0}],
        "meshes": [{"name": path.stem, "primitives": [{"attributes": attrs, "indices": idx_acc, "material": 0}]}],
        "materials": [mat],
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


REST_WEIGHTS = {
    "squint_l": 0.24,
    "squint_r": 0.24,
    "brow_down_l": 0.12,
    "brow_down_r": 0.12,
}


def _controls_to_weights(controls, name_to_idx):
    n = len(name_to_idx)
    w = np.zeros(n, dtype=np.float32)

    def add(shape_name, val):
        if shape_name in name_to_idx and val > 0.0:
            i = name_to_idx[shape_name]
            base = REST_WEIGHTS.get(shape_name, 0.0)
            w[i] = min(max(0.0, 1.0 - base), w[i] + float(val))

    c = controls or {}
    add("jaw_open", _clamp01(c.get("jaw_open", 0.0)) * 0.40)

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
    add("blink_l", max(blink, _clamp01(c.get("blink_l", 0.0))))
    add("blink_r", max(blink, _clamp01(c.get("blink_r", 0.0))))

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
    add("brow_up_l", max(bu, _clamp01(c.get("brow_up_l", 0.0))))
    add("brow_up_r", max(bu, _clamp01(c.get("brow_up_r", 0.0))))

    return w


def make_head(out_dir, controls=None):
    t0 = time.perf_counter()
    out_dir = Path(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    cache = _load_cache()
    c = controls or {}
    w = _controls_to_weights(c, cache["idx"])
    active = np.nonzero(w > 1e-6)[0]

    f_pos = cache["face_pos"].copy()
    if len(active):
        f_pos += np.tensordot(w[active], cache["face_deltas"][active], axes=(0, 0))

    # Support one-sided wry smile (smile_l / smile_r) using masked smile delta
    smile_l = _clamp01(c.get("smile_l", 0.0))
    smile_r = _clamp01(c.get("smile_r", 0.0))
    if (smile_l > 0.0 or smile_r > 0.0) and "smile" in cache["idx"]:
        sd = cache["face_deltas"][cache["idx"]["smile"]]
        x = cache["face_pos"][:, 0]
        if smile_l > 0.0:
            ml = np.clip((0.008 - x) / 0.016, 0.0, 1.0)
            f_pos += sd * (smile_l * ml)[:, None]
        if smile_r > 0.0:
            mr = np.clip((x + 0.008) / 0.016, 0.0, 1.0)
            f_pos += sd * (smile_r * mr)[:, None]

    f_nrm = recompute_normals(f_pos, cache["face_idx"])
    face_path = out_dir / "tn_face.glb"
    write_glb(face_path, f_pos, f_nrm, cache["face_idx"], uv=cache["face_uv"], color=cache["face_col"], roughness=0.76)

    br_pos, br_nrm = transform_locks(
        f_pos, cache["face_idx"], cache["brow_tri"], cache["brow_bary"],
        cache["brow_local_pos"], cache["brow_local_nrm"],
    )
    brows_path = out_dir / "tn_brows.glb"
    write_glb(brows_path, br_pos, br_nrm, cache["brow_idx"], uv=cache["brow_uv"], color=cache["brow_col"], roughness=0.66)

    bd_pos, bd_nrm = transform_locks(
        f_pos, cache["face_idx"], cache["beard_tri"], cache["beard_bary"],
        cache["beard_local_pos"], cache["beard_local_nrm"],
    )
    beard_path = out_dir / "tn_beard.glb"
    write_glb(beard_path, bd_pos, bd_nrm, cache["beard_idx"], uv=cache["beard_uv"], color=cache["beard_col"], roughness=0.66)

    jaw_i = cache["idx"]["jaw_open"]
    paths = {
        "face": str(face_path),
        "brows": str(brows_path),
        "beard": str(beard_path),
        "hair": str(PARTS / "hair_locks.glb"),
    }
    for name in ("upper_teeth", "lower_teeth", "tongue"):
        p = cache[f"{name}_pos"].copy()
        if w[jaw_i] > 0:
            p += w[jaw_i] * cache[f"{name}_deltas"][jaw_i]
        p[:, 1] += 0.0008 if "teeth" in name else -0.0028
        idx = cache[f"{name}_idx"]
        nrm = recompute_normals(p, idx)
        col = cache[f"{name}_col"]
        if "teeth" in name:
            col = np.tile(np.array([0.88, 0.85, 0.78], dtype=np.float32), (len(p), 1))
        out_p = out_dir / f"tn_{name}.glb"
        write_glb(out_p, p, nrm, idx, color=col, roughness=0.40 if "teeth" in name else 0.55)
        paths[name] = str(out_p)

    cav_p = cache["cavity_pos"].copy()
    cav_p[:, 1] += 0.0045
    cav_idx = cache["cavity_idx"]
    cav_nrm = recompute_normals(cav_p, cav_idx)
    cav_path = out_dir / "tn_mouth_cavity.glb"
    write_glb(cav_path, cav_p, cav_nrm, cav_idx, color=cache["cavity_col"], roughness=0.95, base_color=(0.04, 0.012, 0.012))
    paths["cavity"] = str(cav_path)

    for eye in ("eye_l", "eye_r"):
        out_e = out_dir / f"tn_{eye}.glb"
        write_glb(out_e, cache[f"{eye}_pos"], cache[f"{eye}_nrm"], cache[f"{eye}_idx"], color=cache[f"{eye}_col"], roughness=0.16)
        paths[eye] = str(out_e)

    paths["elapsed_ms"] = (time.perf_counter() - t0) * 1000.0
    return paths
