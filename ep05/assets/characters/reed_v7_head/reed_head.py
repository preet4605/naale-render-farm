"""Standalone Reed V7 head generator.

Public API:
    make_head(out_dir, controls=None, pose=None) -> dict of written GLB paths and elapsed_ms

Writes for one frame (in < 0.3 s):
  rn_face.glb (clean-shaven, paler, tired ~50yo skin with hairline + brow shadow)
  rn_eye_l.glb, rn_eye_r.glb (blue-grey iris; glaze 0..1 -> dull milky green glow)
  rn_upper_teeth.glb, rn_lower_teeth.glb, rn_tongue.glb, rn_mouth_cavity.glb
  rn_brows.glb (bound to face triangles; thin dark brown with grey)
Hair (parts/hair_locks.glb) is static and reused. NO beard.

Controls (0..1, all optional):
  jaw_open, mouth_wide, mouth_round, lips_press, smile, sad,
  blink, blink_l, blink_r, squint, brow_worry, brow_angry, brow_up,
  glaze (0 = normal blue-grey eyes, 1 = dull milky green mind-control glow), glaze_crack (0..1)
"""
import json
import struct
import time
from pathlib import Path
import numpy as np

HERE = Path(__file__).resolve().parent
PARTS = HERE / "parts"

HUMAN_DIR = HERE.parents[1] / "human"
NECK_AT = (0.0, 0.0, 1.526381)
HEAD_AT = (0.0, 0.0, 1.667542)
HEAD_OFFSET = (0.0, -0.006, -0.040)

_CACHE = None


def _get_neck_weights(cache):
    w_path = PARTS / "neck_weights.npy"
    if w_path.is_file():
        return np.load(w_path).astype(np.float32)
    import sys
    if str(HUMAN_DIR) not in sys.path:
        sys.path.insert(0, str(HUMAN_DIR))
    import neck_bend
    jaw_i = cache["idx"]["jaw_open"]
    w = neck_bend.make_weights(
        cache["face_pos"],
        cache["face_idx"],
        offset=HEAD_OFFSET,
        z_chest=1.53,
        z_neck=1.575,
        z_head=1.625,
        jaw_delta=cache["face_deltas"][jaw_i],
        smooth_iters=3,
    )
    np.save(w_path, w)
    return w


def _load_cache():
    global _CACHE
    if _CACHE is not None:
        return _CACHE
    data = np.load(PARTS / "face_shapes.npz", allow_pickle=False)
    locks = np.load(PARTS / "locks_bind.npz", allow_pickle=False)
    eyes = np.load(PARTS / "reed_eyes.npz", allow_pickle=False)
    mouth = np.load(PARTS / "reed_mouth.npz", allow_pickle=False)
    face_pos = np.load(PARTS / "face_reed_pos.npy")
    face_col = np.load(PARTS / "face_reed_col.npy")
    names = [str(s) for s in data["shape_names"]]
    name_to_idx = {n: i for i, n in enumerate(names)}
    face_deltas = data["face_deltas"].astype(np.float32).copy()
    face_deltas[..., 0] *= 0.92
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


def transform_locks(face_pos, face_tris, tri_idx, bary, local_pos, local_nrm):
    tv = face_tris[tri_idx]
    v0 = face_pos[tv[:, 0]]
    v1 = face_pos[tv[:, 1]]
    v2 = face_pos[tv[:, 2]]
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


def write_glb(path, pos, norm, indices, uv=None, color=None, roughness=0.75, base_color=(1.0, 1.0, 1.0), emissive=(0.0, 0.0, 0.0)):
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
    if max(emissive) > 1e-5:
        mat["emissiveFactor"] = [float(emissive[0]), float(emissive[1]), float(emissive[2])]

    gltf = {
        "asset": {"version": "2.0", "generator": "reed_v7_head/reed_head.py"},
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
    "squint_l": 0.14,
    "squint_r": 0.14,
    "brow_down_l": 0.16,
    "brow_down_r": 0.16,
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
    jaw = _clamp01(c.get("jaw_open", 0.0)) * 0.40
    add("jaw_open", jaw)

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

    add("lips_press", .76 * max(0, 1 - jaw * 11 - rnd * 2 - wide))
    return w


def _dentition(upper, jaw, rnd):
    """Contoured crowns with rounded incisal edges and shaded contacts."""
    # Central incisors, lateral incisors, canines and first premolars.
    boundaries=np.array([0,8.25,14.9,20.8,25.4]) if upper else np.array([0,5.8,11.6,17.5,23.6])
    columns=18
    grid=np.arange(8*columns+1)/columns-4
    x=np.sign(grid)*np.interp(abs(grid),np.arange(5),boundaries)
    X,V=np.meshgrid(x,np.linspace(0,1,13))
    T=np.broadcast_to(abs(grid-np.rint(grid))*2,X.shape)
    contact=np.exp(-(T/.16)**2)
    corner=np.exp(-(T/.30)**2)
    lateral=np.abs(X)/25
    arch=-94.7+14*lateral**2+11*lateral**4
    Y=arch+.19*contact+.14*corner+1.2*(V-.4)**2
    Z=1663.65+V*16+.46*corner+.35*(abs(X)>8.25)-.9*np.exp(-((abs(X)-18)/2)**2)
    if not upper:
        Z=1666.4-V*12-.42*corner-22*jaw
        Y+=2.4+4*jaw
    tone=(.86-.34*lateral**2)*(.99-.21*contact-.045*corner)*(.98-.15*V)
    col=tone[...,None]*np.array([.73,.67,.57])*(1 if upper else .58)
    if upper:
        mix=np.clip((rnd-.4)/.5,0,1)
        Y=Y*(1-mix)+(-94+.023*X**2)*mix
        Z=Z*(1-mix)+(1654+24*V)*mix
        col=col*(1-mix)+np.array([.028,.007,.006])*(1.2-.55*V[...,None])*mix
    else:
        col*=1-.96*rnd
    p=np.stack([X,Y,Z],-1).reshape(-1,3)*.001
    ids=np.arange(X.size).reshape(X.shape)
    a=ids[:-1,:-1].ravel()
    b=a+X.shape[1]
    idx=np.vstack([np.c_[a,a+1,b+1],np.c_[a,b+1,b]])
    if not upper:idx=idx[:,::-1]
    return p,idx,col.reshape(-1,3)


def make_head(out_dir, controls=None, pose=None):
    t0 = time.perf_counter()
    out_dir = Path(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    cache = _load_cache()
    c = controls or {}
    glaze = _clamp01(c.get("glaze", 0.0))
    w = _controls_to_weights(c, cache["idx"])
    active = np.nonzero(w > 1e-6)[0]

    # Face (clean-shaven, paler, tired ~50yo)
    f_pos = cache["face_pos"].copy()
    if len(active):
        f_pos += np.tensordot(w[active], cache["face_deltas"][active], axes=(0, 0))
    # Press only the central gap. Preserve a relaxed commissure.
    press_i=cache["idx"]["lips_press"]
    mask=np.exp(-(cache["face_pos"][:,0]/.013)**4)
    f_pos-=w[press_i]*(1-mask[:,None])*cache["face_deltas"][press_i]
    if pose:
        nr = pose.get("neck", (0.0, 0.0, 0.0))
        hr = pose.get("head", (0.0, 0.0, 0.0))
        if any(abs(float(x)) > 1e-9 for x in nr) or any(abs(float(x)) > 1e-9 for x in hr):
            import sys
            if str(HUMAN_DIR) not in sys.path:
                sys.path.insert(0, str(HUMAN_DIR))
            import neck_bend
            nw = _get_neck_weights(cache)
            f_pos = neck_bend.bend(f_pos, nr, hr, NECK_AT, HEAD_AT, HEAD_OFFSET, nw)
    f_nrm = recompute_normals(f_pos, cache["face_idx"])
    # Ease the steep normal at the central bridge between the nostrils.
    x,y,z=cache["face_pos"].T
    w_nose=np.exp(-(x/.004)**2-((y+.108)/.006)**2-((z-1.692)/.004)**2)
    f_nrm[:,1]-=.72*w_nose
    f_nrm/=np.maximum(1.e-9,np.linalg.norm(f_nrm,axis=1,keepdims=True))
    face_path = out_dir / "rn_face.glb"
    write_glb(face_path, f_pos, f_nrm, cache["face_idx"], uv=cache["face_uv"], color=cache["face_col"], roughness=0.77)

    # Brows follow bound face triangles
    br_pos, br_nrm = transform_locks(
        f_pos, cache["face_idx"], cache["brow_tri"], cache["brow_bary"],
        cache["brow_local_pos"], cache["brow_local_nrm"],
    )
    brows_path = out_dir / "rn_brows.glb"
    write_glb(brows_path, br_pos, br_nrm, cache["brow_idx"], uv=cache["brow_uv"], color=cache["brow_col"], roughness=0.68)

    # Individual teeth and jaw-driven tongue.
    jaw_i = cache["idx"]["jaw_open"]
    paths = {
        "face": str(face_path),
        "brows": str(brows_path),
        "hair": str(PARTS / "hair_locks.glb"),
    }
    for name in ("upper_teeth", "lower_teeth", "tongue"):
        if "teeth" in name:
            p,idx,col=_dentition(name=="upper_teeth",float(w[jaw_i]),_clamp01(c.get("mouth_round",0)))
        else:
            p=cache["tongue_pos"]+w[jaw_i]*cache["tongue_deltas"][jaw_i]
            p=p-np.array([0,.003,.004])
            idx=cache["tongue_idx"]
            col=cache["tongue_col"]
        nrm=recompute_normals(p,idx)
        out_p = out_dir / f"rn_{name}.glb"
        write_glb(out_p, p, nrm, idx, color=col, roughness=0.89 if "teeth" in name else 0.55)
        paths[name] = str(out_p)

    # Mouth cavity
    cav_p = cache["cavity_pos"].copy()
    cav_p[:, 2] -= .004
    cav_idx = cache["cavity_idx"]
    cav_nrm = recompute_normals(cav_p, cav_idx)
    cav_path = out_dir / "rn_mouth_cavity.glb"
    write_glb(cav_path, cav_p, cav_nrm, cav_idx, color=cache["cavity_col"], roughness=0.95, base_color=(0.04, 0.012, 0.012))
    paths["cavity"] = str(cav_path)

    crack = _clamp01(c.get("glaze_crack", 0))
    for eye in ("eye_l","eye_r"):
        p = cache[eye+"_pos"]
        u,v = (p[:,0]-np.sign(p[:,0].mean())*.02667)*1000,(p[:,2]-1.74465)*1000
        radius, angle = np.hypot(u,v),np.arctan2(v,u)
        inside = (p[:,1]<-.074) & (radius<5.8)
        color = cache[eye+"_col"].copy()
        if glaze and crack<1:
            # Jagged radial fractures with shorter, offset forks.
            a = angle*11 + .8*np.sin(5*angle)+.45*np.sin(6*radius+3*angle)+.18*np.sin(17*radius-angle)
            seam = np.abs(np.sin(.5*a))
            fork = np.abs(np.sin(.5*a + .85*(radius-3.4)))
            dist = np.minimum(seam, np.where(radius>3.4,fork+.075,1))
            reach = radius/5.8 + .09*np.sin(7*angle+radius) + .055*np.sin(17*angle)
            reveal = np.clip((crack-reach)*25+.5,0,1) if crack else np.zeros_like(u)
            fracture = (dist<.16) & (reach<crack*1.7) & (crack>0)
            milk = np.tile([.33,.56,.395],(len(p),1))
            milk *= (.84+.13*np.cos(radius*1.1)+.04*np.sin(angle*23))[:,None]
            milk[fracture] = [.065,.14,.115]
            milk[fracture & (dist<.065)] = [.78,.97,.85]
            amount = (glaze*inside*(1-reveal)*np.clip((5.8-radius)/.42,0,1))[:,None]
            color = color*(1-amount)+milk*amount
        glint=np.exp(-((u+1.65)**2+(v-.72)**2)/.145)*inside
        color+=glint[:,None]*(1-color)
        out_e = out_dir / f"rn_{eye}.glb"
        write_glb(out_e,p,cache[eye+"_nrm"],cache[eye+"_idx"],color=color,roughness=.24)
        paths[eye]=str(out_e)

    elapsed_ms = (time.perf_counter() - t0) * 1000.0
    paths["elapsed_ms"] = elapsed_ms
    return paths

