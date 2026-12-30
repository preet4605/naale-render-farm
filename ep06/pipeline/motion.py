#!/usr/bin/env python3
"""Episode 3 movement engine: reusable clips, blending, natural follow-through, FK, and two-bone IK."""
from __future__ import annotations

import json
import math
import sys
from pathlib import Path
from typing import Any

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

from characters import (  # noqa: E402
    _interp_scalar_track,
    _interp_vec3_track,
    _mat_mul,
    _mat_vec,
    _rot_z,
    _seed_phases,
    alive_at,
    compose_pelvis_placement,
    euler_zyx_to_mat,
    mat_to_euler_zyx,
    size_at,
)
from shotlib import ShotError, _interp_ease, as_time, whole_frame  # noqa: E402

PROJECT_ROOT = Path(__file__).resolve().parents[2]
CLIPS_DIR = PROJECT_ROOT / "ep06" / "clips"
MANIFESTS_DIR = HERE / "manifests"

LIMB_BONES: dict[str, tuple[str, str, str]] = {
    "arm_l": ("upperarm_l", "forearm_l", "hand_l"),
    "arm_r": ("upperarm_r", "forearm_r", "hand_r"),
    "leg_l": ("thigh_l", "shin_l", "foot_l"),
    "leg_r": ("thigh_r", "shin_r", "foot_r"),
}

# Default pole directions in character space (Z up, facing -Y, _r on +X, _l on -X).
DEFAULT_POLES: dict[str, tuple[float, float, float]] = {
    "leg_l": (0.0, -1.0, 0.0),   # knee forward
    "leg_r": (0.0, -1.0, 0.0),   # knee forward
    "arm_l": (-0.35, 0.85, -0.4),  # elbow back, slightly down and out
    "arm_r": (0.35, 0.85, -0.4),   # elbow back, slightly down and out
}

DEFAULT_LAG: dict[str, float] = {
    "hand_l": 2.0,
    "hand_r": 2.0,
    "head": 1.0,
}

_CLIP_CACHE: dict[str, dict[str, Any]] = {}
_MANIFEST_CACHE: dict[str, dict[str, Any]] = {}
_SCALED_MANIFEST_CACHE: dict[tuple[str, float], dict[str, Any]] = {}
_LOCK_CACHE: dict[tuple[Any, ...], list[float]] = {}
_BONE_ORDER_CACHE: dict[str, list[str]] = {}
_REST_FRAME_CACHE: dict[tuple[str, float, str, tuple[float, float, float]], dict[str, Any]] = {}

_I3 = ((1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0))
_QID = (1.0, 0.0, 0.0, 0.0)


def clear_cache() -> None:
    """Clear clip, manifest, lock, and precomputed helper caches."""
    _CLIP_CACHE.clear()
    _MANIFEST_CACHE.clear()
    _SCALED_MANIFEST_CACHE.clear()
    _LOCK_CACHE.clear()
    _BONE_ORDER_CACHE.clear()
    _REST_FRAME_CACHE.clear()


def load_clip(name: str) -> dict[str, Any]:
    """Load and cache ep06/clips/<name>.json."""
    if name in _CLIP_CACHE:
        return _CLIP_CACHE[name]
    path = CLIPS_DIR / f"{name}.json"
    if not path.is_file():
        raise ShotError(f"missing clip file: {path}")
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        raise ShotError(f"invalid JSON in clip '{name}': {exc}") from exc
    if "length" not in data or "keys" not in data:
        raise ShotError(f"clip '{name}' must define 'length' and 'keys'")
    _CLIP_CACHE[name] = data
    return data


def load_manifest(name: str, scale: float = 1.0) -> dict[str, Any]:
    """Load character rest manifest; optionally scaled uniformly by scale (cached per name and scale rounded to 1e-6)."""
    if name in _MANIFEST_CACHE:
        base = _MANIFEST_CACHE[name]
    else:
        path = MANIFESTS_DIR / f"{name}.json"
        if path.is_file():
            base = json.loads(path.read_text(encoding="utf-8"))
        else:
            import make_manifests

            base = make_manifests.build_manifest(name)
        _MANIFEST_CACHE[name] = base

    s = round(float(scale), 6)
    if s == 1.0:
        return base
    ckey = (name, s)
    if ckey in _SCALED_MANIFEST_CACHE:
        return _SCALED_MANIFEST_CACHE[ckey]
    scaled_bones: dict[str, dict[str, Any]] = {}
    for bname, binfo in (base.get("bones") or {}).items():
        nb = dict(binfo)
        nb["at"] = [float(binfo["at"][i]) * s for i in range(3)]
        if "to" in binfo:
            nb["to"] = [float(binfo["to"][i]) * s for i in range(3)]
        if "length" in binfo:
            nb["length"] = float(binfo["length"]) * s
        scaled_bones[bname] = nb
    scaled_limbs: dict[str, dict[str, Any]] = {}
    for lname, linfo in (base.get("limbs") or {}).items():
        scaled_limbs[lname] = {
            k: (float(v) * s if isinstance(v, (int, float)) else v)
            for k, v in linfo.items()
        }
    out = dict(base)
    out["scale"] = s
    out["bones"] = scaled_bones
    out["limbs"] = scaled_limbs
    if "height" in base:
        out["height"] = float(base["height"]) * s
    _SCALED_MANIFEST_CACHE[ckey] = out
    return out


def _bone_order(manifest: dict[str, Any]) -> list[str]:
    name = manifest["name"]
    if name in _BONE_ORDER_CACHE:
        return _BONE_ORDER_CACHE[name]
    bones = manifest["bones"]
    order: list[str] = []
    seen: set[str] = set()

    def _visit(b: str) -> None:
        if b in seen:
            return
        p = bones[b].get("parent")
        if p is not None and p in bones:
            _visit(p)
        seen.add(b)
        order.append(b)

    for b in bones:
        _visit(b)
    _BONE_ORDER_CACHE[name] = order
    return order


def _leg_length(manifest: dict[str, Any]) -> float:
    leg = manifest["limbs"]["leg_l"]
    return float(leg["upper"]) + float(leg["lower"])


# --- Small vector & quaternion helpers ---

def _dot3(a: list[float] | tuple[float, float, float], b: list[float] | tuple[float, float, float]) -> float:
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def _cross3(a: list[float] | tuple[float, float, float], b: list[float] | tuple[float, float, float]) -> list[float]:
    return [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]


def _norm3(v: list[float] | tuple[float, float, float], fallback: tuple[float, float, float] = (0.0, 0.0, -1.0)) -> list[float]:
    l = math.sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2])
    if l < 1e-12:
        return list(fallback)
    return [v[0] / l, v[1] / l, v[2] / l]


def _mat_T(M: list[list[float]]) -> list[list[float]]:
    return [
        [M[0][0], M[1][0], M[2][0]],
        [M[0][1], M[1][1], M[2][1]],
        [M[0][2], M[1][2], M[2][2]],
    ]


def _mat_to_quat(M: list[list[float]] | tuple[tuple[float, ...], ...]) -> tuple[float, float, float, float]:
    """Convert a 3x3 rotation matrix to unit quaternion (w, x, y, z)."""
    m00, m01, m02 = M[0][0], M[0][1], M[0][2]
    m10, m11, m12 = M[1][0], M[1][1], M[1][2]
    m20, m21, m22 = M[2][0], M[2][1], M[2][2]
    tr = m00 + m11 + m22
    if tr > 0.0:
        s = math.sqrt(tr + 1.0) * 2.0
        w = 0.25 * s
        x = (m21 - m12) / s
        y = (m02 - m20) / s
        z = (m10 - m01) / s
    elif m00 > m11 and m00 > m22:
        s = math.sqrt(1.0 + m00 - m11 - m22) * 2.0
        w = (m21 - m12) / s
        x = 0.25 * s
        y = (m01 + m10) / s
        z = (m02 + m20) / s
    elif m11 > m22:
        s = math.sqrt(1.0 + m11 - m00 - m22) * 2.0
        w = (m02 - m20) / s
        x = (m01 + m10) / s
        y = 0.25 * s
        z = (m12 + m21) / s
    else:
        s = math.sqrt(1.0 + m22 - m00 - m11) * 2.0
        w = (m10 - m01) / s
        x = (m02 + m20) / s
        y = (m12 + m21) / s
        z = 0.25 * s
    n = math.sqrt(w * w + x * x + y * y + z * z)
    if n < 1e-12:
        return _QID
    return (w / n, x / n, y / n, z / n)


def _quat_to_mat(q: tuple[float, float, float, float]) -> list[list[float]]:
    w, x, y, z = q
    xx, yy, zz = x * x, y * y, z * z
    xy, xz, yz = x * y, x * z, y * z
    wx, wy, wz = w * x, w * y, w * z
    return [
        [1.0 - 2.0 * (yy + zz), 2.0 * (xy - wz), 2.0 * (xz + wy)],
        [2.0 * (xy + wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz - wx)],
        [2.0 * (xz - wy), 2.0 * (yz + wx), 1.0 - 2.0 * (xx + yy)],
    ]


def _quat_slerp(
    q0: tuple[float, float, float, float],
    q1: tuple[float, float, float, float],
    t: float,
) -> tuple[float, float, float, float]:
    if t <= 0.0:
        return q0
    if t >= 1.0:
        return q1
    dot = q0[0] * q1[0] + q0[1] * q1[1] + q0[2] * q1[2] + q0[3] * q1[3]
    if dot < 0.0:
        dot = -dot
        q1 = (-q1[0], -q1[1], -q1[2], -q1[3])
    if dot > 0.9995:
        w = q0[0] + t * (q1[0] - q0[0])
        x = q0[1] + t * (q1[1] - q0[1])
        y = q0[2] + t * (q1[2] - q0[2])
        z = q0[3] + t * (q1[3] - q0[3])
        n = math.sqrt(w * w + x * x + y * y + z * z)
        return (w / n, x / n, y / n, z / n) if n > 1e-12 else _QID
    theta0 = math.acos(max(-1.0, min(1.0, dot)))
    sin_t0 = math.sin(theta0)
    theta = theta0 * t
    s0 = math.cos(theta) - dot * math.sin(theta) / sin_t0
    s1 = math.sin(theta) / sin_t0
    return (
        s0 * q0[0] + s1 * q1[0],
        s0 * q0[1] + s1 * q1[1],
        s0 * q0[2] + s1 * q1[2],
        s0 * q0[3] + s1 * q1[3],
    )


def _euler_to_quat(rot: list[float] | tuple[float, float, float]) -> tuple[float, float, float, float]:
    if rot[0] == 0.0 and rot[1] == 0.0 and rot[2] == 0.0:
        return _QID
    return _mat_to_quat(euler_zyx_to_mat(rot[0], rot[1], rot[2]))


def _quat_to_euler(q: tuple[float, float, float, float]) -> list[float]:
    rx, ry, rz = mat_to_euler_zyx(_quat_to_mat(q))
    return [rx, ry, rz]


def _smoothstep(u: float) -> float:
    u = max(0.0, min(1.0, u))
    return u * u * (3.0 - 2.0 * u)


def _swapped(manifest: dict[str, Any]) -> bool:
    """Episode 6 heroes with '_r' at x < 0 (the film's older heroes have it at x > 0): clips change sides by name."""
    b = manifest.get("bones") or {}
    return "upperarm_r" in b and b["upperarm_r"]["at"][0] < 0


def _default_pole(manifest: dict[str, Any], limb: str) -> tuple[float, float, float]:
    return DEFAULT_POLES[_mirror_bone_name(limb) if _swapped(manifest) else limb]


def _mirror_bone_name(bname: str) -> str:
    if bname.endswith("_l"):
        return bname[:-2] + "_r"
    if bname.endswith("_r"):
        return bname[:-2] + "_l"
    return bname


# --- Clip track interpolation (monotone cubic Hermite for 'smooth') ---

def _prepare_clip_tracks(clip: dict[str, Any]) -> tuple[dict[str, list[tuple[float, list[float], str]]], list[tuple[float, list[float], str]]]:
    cached = clip.get("_compiled_tracks")
    if cached is not None:
        return cached
    bone_tracks: dict[str, list[tuple[float, list[float], str]]] = {}
    pelvis_track: list[tuple[float, list[float], str]] = []
    for k in clip.get("keys") or []:
        kf = float(k["f"])
        ease = str(k.get("ease", "smooth"))
        for bname, bval in (k.get("bones") or {}).items():
            bone_tracks.setdefault(bname, []).append((kf, [float(bval[0]), float(bval[1]), float(bval[2])], ease))
        if "pelvis_pos" in k and k["pelvis_pos"] is not None:
            pv = k["pelvis_pos"]
            pelvis_track.append((kf, [float(pv[0]), float(pv[1]), float(pv[2])], ease))
    for tr in bone_tracks.values():
        tr.sort(key=lambda x: x[0])
    pelvis_track.sort(key=lambda x: x[0])
    result = (bone_tracks, pelvis_track)
    clip["_compiled_tracks"] = result
    return result


def _hermite_eval(v0: float, v1: float, m0: float, m1: float, h: float, t: float) -> float:
    t2 = t * t
    t3 = t2 * t
    h00 = 2.0 * t3 - 3.0 * t2 + 1.0
    h10 = t3 - 2.0 * t2 + t
    h01 = -2.0 * t3 + 3.0 * t2
    h11 = t3 - t2
    return h00 * v0 + h10 * h * m0 + h01 * v1 + h11 * h * m1


def _mono_tangent(v_prev: float, v_curr: float, v_next: float, f_prev: float, f_curr: float, f_next: float) -> float:
    dt_l = f_curr - f_prev
    dt_r = f_next - f_curr
    if dt_l <= 1e-12 or dt_r <= 1e-12:
        return 0.0
    d_l = (v_curr - v_prev) / dt_l
    d_r = (v_next - v_curr) / dt_r
    if d_l * d_r <= 0.0:
        return 0.0
    m = (v_next - v_prev) / (f_next - f_prev)
    max_m = 3.0 * min(abs(d_l), abs(d_r))
    if abs(m) > max_m:
        m = math.copysign(max_m, m)
    return m


def _eval_clip_vec3_track(
    track: list[tuple[float, list[float], str]],
    ct: float,
    length: float,
    loop: bool,
) -> list[float]:
    n = len(track)
    if n == 0:
        return [0.0, 0.0, 0.0]
    if n == 1:
        return list(track[0][1])

    if loop and length > 0.0:
        t_mod = ct % length
        # Deduplicate trailing key if it coincides with key 0 mod length
        pts = list(track)
        if len(pts) >= 2 and abs((pts[-1][0] - pts[0][0]) - length) < 1e-6:
            pts = pts[:-1]
        m = len(pts)
        if m == 1:
            return list(pts[0][1])

        # Find wrapping segment i -> i+1
        seg_i = m - 1
        for i in range(m):
            f0 = pts[i][0]
            f1 = pts[(i + 1) % m][0] + (length if i + 1 == m else 0.0)
            if f0 <= t_mod <= f1:
                seg_i = i
                break
            if i == 0 and t_mod < f0:
                seg_i = m - 1
                t_mod += length
                break
        i0 = seg_i
        i1 = (seg_i + 1) % m
        i_prev = (seg_i - 1) % m
        i_next = (seg_i + 2) % m

        f0 = pts[i0][0]
        f1 = pts[i1][0] + (length if i1 == 0 else 0.0)
        f_prev = pts[i_prev][0] - (length if i_prev >= i0 else 0.0)
        f_next = pts[i_next][0] + (length if i_next <= i1 else 0.0)
        # Keep strictly ordered for wrap-around edge cases
        if f1 <= f0:
            f1 += length
        if f_prev >= f0:
            f_prev -= length
        if f_next <= f1:
            f_next += length

        ease0 = pts[i0][2]
        v0 = pts[i0][1]
        v1 = pts[i1][1]
        h = f1 - f0
        if h <= 1e-12:
            return list(v0)
        u = (t_mod - f0) / h
        if ease0 != "smooth":
            w = _interp_ease(ease0, u)
            return [v0[c] + (v1[c] - v0[c]) * w for c in range(3)]
        v_prev = pts[i_prev][1]
        v_next = pts[i_next][1]
        out = [0.0, 0.0, 0.0]
        for c in range(3):
            m0 = _mono_tangent(v_prev[c], v0[c], v1[c], f_prev, f0, f1)
            m1 = _mono_tangent(v0[c], v1[c], v_next[c], f0, f1, f_next)
            out[c] = _hermite_eval(v0[c], v1[c], m0, m1, h, u)
        return out

    # Non-looping
    if ct <= track[0][0]:
        return list(track[0][1])
    if ct >= track[-1][0]:
        return list(track[-1][1])
    for i in range(n - 1):
        f0, v0, ease0 = track[i]
        f1, v1, _ = track[i + 1]
        if f0 <= ct <= f1:
            if ct == f0:
                return list(v0)
            if ct == f1:
                return list(v1)
            h = f1 - f0
            u = (ct - f0) / h
            if ease0 != "smooth":
                w = _interp_ease(ease0, u)
                return [v0[c] + (v1[c] - v0[c]) * w for c in range(3)]
            out = [0.0, 0.0, 0.0]
            for c in range(3):
                m0 = 0.0 if i == 0 else _mono_tangent(track[i - 1][1][c], v0[c], v1[c], track[i - 1][0], f0, f1)
                m1 = 0.0 if i + 1 == n - 1 else _mono_tangent(v0[c], v1[c], track[i + 2][1][c], f0, f1, track[i + 2][0])
                out[c] = _hermite_eval(v0[c], v1[c], m0, m1, h, u)
            return out
    return list(track[-1][1])


# --- Layer evaluation ---

def _layer_weight_and_time(layer: dict[str, Any], clip: dict[str, Any], pf: float) -> tuple[float, float] | None:
    length = float(clip["length"])
    if length <= 0.0:
        return None
    at = float(layer.get("at", 0.0))
    speed = float(layer.get("speed", 1.0))
    clip_from = float(layer.get("from", 0.0))
    loop = bool(clip.get("loop", False))
    loops = float(layer.get("loops", 1))
    rel = pf - at
    if loop:
        total = (length * loops) / speed
    else:
        total = (length - clip_from) / speed
    if rel < 0.0 or rel > total:
        return None
    bi = float(layer.get("blend_in", 4))
    bo = float(layer.get("blend_out", 4))
    w_in = _smoothstep(rel / bi) if bi > 0.0 else 1.0
    w_out = _smoothstep((total - rel) / bo) if bo > 0.0 else 1.0
    w = float(layer.get("weight", 1.0)) * w_in * w_out
    if w <= 0.0:
        return None
    ct = clip_from + rel * speed
    if loop:
        ct = ct % length
    else:
        ct = max(0.0, min(length, ct))
    return w, ct


def _eval_clip_layers(
    clips: list[dict[str, Any]],
    target_manifest: dict[str, Any],
    pf: float,
    only_bones: set[str] | None = None,
) -> tuple[dict[str, tuple[float, float, float, float]], list[float], set[str], list[dict[str, Any]]]:
    """Evaluate stacked clip layers at pose time pf."""
    target_leg = _leg_length(target_manifest)
    bones_q: dict[str, tuple[float, float, float, float]] = {}
    pelvis_pos = [0.0, 0.0, 0.0]
    keyed_bones: set[str] = set()
    active_info: list[dict[str, Any]] = []
    swapped = _swapped(target_manifest)

    for layer in clips:
        clip = load_clip(layer["clip"])
        wt = _layer_weight_and_time(layer, clip, pf)
        if wt is None:
            continue
        w, ct = wt
        length = float(clip["length"])
        loop = bool(clip.get("loop", False))
        mirror = bool(layer.get("mirror", False))
        bone_filter = set(layer["bones"]) if layer.get("bones") is not None else None
        bone_tracks, pelvis_track = _prepare_clip_tracks(clip)

        active_info.append({"layer": layer, "clip": clip, "weight": w, "ct": ct})

        for bname, tr in bone_tracks.items():
            out_name = _mirror_bone_name(bname) if mirror != swapped else bname
            if bone_filter is not None and out_name not in bone_filter:
                continue
            if only_bones is not None and out_name not in only_bones:
                continue
            val = _eval_clip_vec3_track(tr, ct, length, loop)
            if mirror:
                val = [val[0], -val[1], -val[2]]
            q_layer = _euler_to_quat(val)
            q_prev = bones_q.get(out_name, _QID)
            bones_q[out_name] = _quat_slerp(q_prev, q_layer, w)
            keyed_bones.add(out_name)

        if pelvis_track and only_bones is None:
            if bone_filter is None or "pelvis_pos" in bone_filter or "pelvis" in bone_filter:
                ref_name = str(clip.get("ref", "scott"))
                ref_leg = _leg_length(load_manifest(ref_name))
                scale = (target_leg / ref_leg) if ref_leg > 1e-6 else 1.0
                pv = _eval_clip_vec3_track(pelvis_track, ct, length, loop)
                if mirror:
                    pv = [-pv[0], pv[1], pv[2]]
                pv = [pv[0] * scale, pv[1] * scale, pv[2] * scale]
                pelvis_pos[0] = pelvis_pos[0] * (1.0 - w) + pv[0] * w
                pelvis_pos[1] = pelvis_pos[1] * (1.0 - w) + pv[1] * w
                pelvis_pos[2] = pelvis_pos[2] * (1.0 - w) + pv[2] * w

    return bones_q, pelvis_pos, keyed_bones, active_info


# --- Forward Kinematics ---

def _compute_fk(
    manifest: dict[str, Any],
    pelvis_world_pos: list[float] | tuple[float, float, float],
    pelvis_world_rot: list[float] | tuple[float, float, float],
    bones: dict[str, list[float]],
) -> tuple[dict[str, dict[str, Any]], dict[str, list[float]]]:
    """Return (world, world_t) where world[b] = {'at': [x,y,z], 'rot': 3x3}."""
    mbones = manifest["bones"]
    order = _bone_order(manifest)
    world: dict[str, dict[str, Any]] = {}
    world_t: dict[str, list[float]] = {}

    for b in order:
        info = mbones[b]
        at_rest = info["at"]
        parent = info.get("parent")
        if parent is None:
            R_w = euler_zyx_to_mat(pelvis_world_rot[0], pelvis_world_rot[1], pelvis_world_rot[2])
            p_w = [
                at_rest[0] + pelvis_world_pos[0],
                at_rest[1] + pelvis_world_pos[1],
                at_rest[2] + pelvis_world_pos[2],
            ]
            r_at = _mat_vec(R_w, at_rest)
            t_w = [p_w[0] - r_at[0], p_w[1] - r_at[1], p_w[2] - r_at[2]]
        else:
            p_info = world[parent]
            p_R = p_info["rot"]
            p_t = world_t[parent]
            b_rot = bones.get(b)
            if b_rot is not None and (b_rot[0] != 0.0 or b_rot[1] != 0.0 or b_rot[2] != 0.0):
                R_loc = euler_zyx_to_mat(b_rot[0], b_rot[1], b_rot[2])
                r_at = _mat_vec(R_loc, at_rest)
                u_loc = [at_rest[0] - r_at[0], at_rest[1] - r_at[1], at_rest[2] - r_at[2]]
                R_w = _mat_mul(p_R, R_loc)
            else:
                u_loc = [0.0, 0.0, 0.0]
                R_w = p_R
            pu = _mat_vec(p_R, u_loc)
            t_w = [pu[0] + p_t[0], pu[1] + p_t[1], pu[2] + p_t[2]]
            ra = _mat_vec(R_w, at_rest)
            p_w = [ra[0] + t_w[0], ra[1] + t_w[1], ra[2] + t_w[2]]
        world[b] = {"at": p_w, "rot": R_w}
        world_t[b] = t_w
    return world, world_t


def bone_point(
    state: dict[str, Any],
    manifest: dict[str, Any],
    bone: str,
    offset: list[float] | tuple[float, float, float] = (0.0, 0.0, 0.0),
) -> list[float]:
    """Return world-space position of offset (in bone's rest space relative to its pivot) on bone."""
    w = state["world"]
    if bone not in w:
        raise ShotError(f"bone '{bone}' not found in character '{state.get('id')}' world state")
    info = w[bone]
    at = info["at"]
    rot = info["rot"]
    if offset[0] == 0.0 and offset[1] == 0.0 and offset[2] == 0.0:
        return [at[0], at[1], at[2]]
    d = _mat_vec(rot, offset)
    return [at[0] + d[0], at[1] + d[1], at[2] + d[2]]


# --- Two-bone IK (orthonormal frame, stable twist) ---

def _cols_to_mat(c0: list[float], c1: list[float], c2: list[float]) -> list[list[float]]:
    return [
        [c0[0], c1[0], c2[0]],
        [c0[1], c1[1], c2[1]],
        [c0[2], c1[2], c2[2]],
    ]


def _get_rest_frames(manifest: dict[str, Any], limb: str, pole_char: tuple[float, float, float]) -> dict[str, Any]:
    s = round(float(manifest.get("scale", 1.0)), 6)
    key = (manifest["name"], s, limb, pole_char)
    if key in _REST_FRAME_CACHE:
        return _REST_FRAME_CACHE[key]
    upper, lower, end = LIMB_BONES[limb]
    mb = manifest["bones"]
    p0 = mb[upper]["at"]
    p1 = mb[lower]["at"]
    p2 = mb[end]["at"]
    v1 = [p1[i] - p0[i] for i in range(3)]
    v2 = [p2[i] - p1[i] for i in range(3)]
    L1 = math.sqrt(_dot3(v1, v1))
    L2 = math.sqrt(_dot3(v2, v2))
    v1d = _norm3(v1)
    v2d = _norm3(v2)
    u_rest = _norm3([p2[i] - p0[i] for i in range(3)])
    p_dot = _dot3(pole_char, u_rest)
    bp_rest = [pole_char[i] - p_dot * u_rest[i] for i in range(3)]
    if _dot3(bp_rest, bp_rest) < 1e-10:
        bp_rest = _cross3(u_rest, (1.0, 0.0, 0.0))
        if _dot3(bp_rest, bp_rest) < 1e-10:
            bp_rest = _cross3(u_rest, (0.0, 1.0, 0.0))
    bend_rest = _norm3(bp_rest)
    n_rest = _norm3(_cross3(u_rest, bend_rest))

    # Orthogonalize n_rest against each segment direction to keep rest frames strictly orthonormal
    d1 = _dot3(n_rest, v1d)
    n1 = _norm3([n_rest[i] - d1 * v1d[i] for i in range(3)])
    F1_rest_T = _mat_T(_cols_to_mat(v1d, n1, _cross3(v1d, n1)))

    d2 = _dot3(n_rest, v2d)
    n2 = _norm3([n_rest[i] - d2 * v2d[i] for i in range(3)])
    F2_rest_T = _mat_T(_cols_to_mat(v2d, n2, _cross3(v2d, n2)))

    res = {
        "L1": L1,
        "L2": L2,
        "F1_rest_T": F1_rest_T,
        "F2_rest_T": F2_rest_T,
    }
    _REST_FRAME_CACHE[key] = res
    return res


def _ik_entry_weight(entry: dict[str, Any], t: float) -> float:
    f0 = float(entry["from"])
    f1 = float(entry["to"])
    if t < f0 or t > f1:
        return 0.0
    bi = float(entry.get("blend_in", 3))
    bo = float(entry.get("blend_out", 3))
    w_in = _smoothstep((t - f0) / bi) if bi > 0.0 else 1.0
    w_out = _smoothstep((f1 - t) / bo) if bo > 0.0 else 1.0
    return w_in * w_out


def _solve_two_bone_ik(
    manifest: dict[str, Any],
    limb: str,
    root_world: list[float],
    parent_R: list[list[float]],
    target_world: list[float],
    pole_char: tuple[float, float, float],
    rot_z: float,
    flat: bool,
    weight: float,
    fk_bones: dict[str, list[float]],
    fk_end_world_R: list[list[float]],
) -> tuple[float, dict[str, list[float]]]:
    """Solve two-bone IK and return (miss_m, updated_local_eulers)."""
    upper, lower, end = LIMB_BONES[limb]
    rf = _get_rest_frames(manifest, limb, pole_char)
    L1, L2 = rf["L1"], rf["L2"]
    F1_rest_T, F2_rest_T = rf["F1_rest_T"], rf["F2_rest_T"]

    d_vec = [target_world[i] - root_world[i] for i in range(3)]
    d_raw = math.sqrt(_dot3(d_vec, d_vec))
    d_min = abs(L1 - L2) + 0.001
    d_max = 0.999 * (L1 + L2)
    d = max(d_min, min(d_max, d_raw))
    miss = max(0.0, d_raw - d_max) if d_raw >= d_max else max(0.0, d_min - d_raw)
    u_dir = _norm3(d_vec, (0.0, 0.0, -1.0)) if d_raw > 1e-9 else [0.0, 0.0, -1.0]

    # Transform pole from character space to world space using placement rot_z
    Rz = _rot_z(rot_z)
    pole_w = _mat_vec(Rz, pole_char)
    p_dot = _dot3(pole_w, u_dir)
    p_perp = [pole_w[i] - p_dot * u_dir[i] for i in range(3)]
    if _dot3(p_perp, p_perp) < 1e-8:
        fb = _mat_vec(Rz, (0.0, -1.0, 0.0) if limb.startswith("leg_") else (1.0, 0.0, 0.0))
        p_perp = _cross3(u_dir, fb)
        if _dot3(p_perp, p_perp) < 1e-8:
            p_perp = _cross3(u_dir, (0.0, 1.0, 0.0))
    bend_n = _norm3(p_perp)
    plane_n = _norm3(_cross3(u_dir, bend_n))

    cos_a = max(-1.0, min(1.0, (L1 * L1 + d * d - L2 * L2) / (2.0 * L1 * d)))
    sin_a = math.sqrt(max(0.0, 1.0 - cos_a * cos_a))

    mid_dir = [cos_a * u_dir[i] + sin_a * bend_n[i] for i in range(3)]
    v1_tgt = _norm3(mid_dir)
    mid_pt = [root_world[i] + L1 * v1_tgt[i] for i in range(3)]
    end_pt = [root_world[i] + d * u_dir[i] for i in range(3)]
    v2_tgt = _norm3([end_pt[i] - mid_pt[i] for i in range(3)])

    F1_tgt = _cols_to_mat(v1_tgt, plane_n, _cross3(v1_tgt, plane_n))
    F2_tgt = _cols_to_mat(v2_tgt, plane_n, _cross3(v2_tgt, plane_n))

    R1_w_ik = _mat_mul(F1_tgt, F1_rest_T)
    R2_w_ik = _mat_mul(F2_tgt, F2_rest_T)

    R1_loc_ik = _mat_mul(_mat_T(parent_R), R1_w_ik)
    R2_loc_ik = _mat_mul(_mat_T(R1_w_ik), R2_w_ik)

    updates: dict[str, list[float]] = {}
    if weight >= 1.0:
        updates[upper] = list(mat_to_euler_zyx(R1_loc_ik))
        updates[lower] = list(mat_to_euler_zyx(R2_loc_ik))
        R2_w_final = R2_w_ik
    else:
        q1_fk = _euler_to_quat(fk_bones.get(upper, (0.0, 0.0, 0.0)))
        q2_fk = _euler_to_quat(fk_bones.get(lower, (0.0, 0.0, 0.0)))
        q1 = _quat_slerp(q1_fk, _mat_to_quat(R1_loc_ik), weight)
        q2 = _quat_slerp(q2_fk, _mat_to_quat(R2_loc_ik), weight)
        updates[upper] = _quat_to_euler(q1)
        updates[lower] = _quat_to_euler(q2)
        R1_w_final = _mat_mul(parent_R, _quat_to_mat(q1))
        R2_w_final = _mat_mul(R1_w_final, _quat_to_mat(q2))

    if flat:
        R_end_loc_ik = _mat_mul(_mat_T(R2_w_final), Rz)
        if weight >= 1.0:
            updates[end] = list(mat_to_euler_zyx(R_end_loc_ik))
        else:
            qe_fk = _euler_to_quat(fk_bones.get(end, (0.0, 0.0, 0.0)))
            qe = _quat_slerp(qe_fk, _mat_to_quat(R_end_loc_ik), weight)
            updates[end] = _quat_to_euler(qe)

    return miss, updates


# --- Base (FK-only) pose evaluation ---

def _eval_base_pose(
    char: dict[str, Any],
    manifest: dict[str, Any],
    t: float,
) -> tuple[list[float], float, list[float], list[float], dict[str, list[float]], float, list[dict[str, Any]]]:
    """Steps 1-4: placement, clips, additive pose keys, natural layer."""
    f = as_time(t)
    pf = float(f)
    for a, b in char.get("twos") or []:
        if a <= f < b:
            pf = float(a + 2 * ((whole_frame(f) - a) // 2))
    for a, b in char.get("freeze") or []:
        if a <= pf < b:
            pf = float(a)

    base_at = list(char.get("at", [0.0, 0.0, 0.0]))
    base_rz = float(char.get("rot_z", 0.0))

    # 1. Placement (move keys)
    move_keys = char.get("move") or []
    if move_keys:
        at_track = [
            (int(k["f"]), list(k.get("at", base_at)), str(k.get("ease", "smooth")))
            for k in move_keys
        ]
        rz_track = [
            (int(k["f"]), float(k.get("rot_z", base_rz)), str(k.get("ease", "smooth")))
            for k in move_keys
        ]
        at_track.sort(key=lambda x: x[0])
        rz_track.sort(key=lambda x: x[0])
        at = _interp_vec3_track(at_track, f)
        rot_z = _interp_scalar_track(rz_track, f)
    else:
        at = base_at
        rot_z = base_rz

    alive = alive_at(char, pf)
    clips = char.get("clips") or []
    has_clips = len(clips) > 0

    # 2. Clip layers
    active_info: list[dict[str, Any]] = []
    clip_keyed_bones: set[str] = set()
    clip_pelvis_pos = [0.0, 0.0, 0.0]
    clip_bones_q: dict[str, tuple[float, float, float, float]] = {}

    if has_clips:
        clip_bones_q, clip_pelvis_pos, clip_keyed_bones, active_info = _eval_clip_layers(
            clips, manifest, pf
        )

    # 3. 'pose' keys ADDED after the clips
    pose_tracks: dict[str, list[tuple[int, list[float], str]]] = {}
    for pk in char.get("pose") or []:
        kf = int(pk["f"])
        ease = str(pk.get("ease", "smooth"))
        for bname, bval in (pk.get("bones") or {}).items():
            pose_tracks.setdefault(bname, []).append((kf, [float(x) for x in bval], ease))

    pose_bones: dict[str, list[float]] = {}
    for bname, track in pose_tracks.items():
        track.sort(key=lambda x: x[0])
        pose_bones[bname] = _interp_vec3_track(track, pf)

    size = size_at(char, f)
    pose_pelvis_pos = [p * size for p in pose_bones.pop("pelvis_pos", [0.0, 0.0, 0.0])]
    pose_pelvis_rot = pose_bones.pop("pelvis", [0.0, 0.0, 0.0])

    if not has_clips:
        bones: dict[str, list[float]] = pose_bones
        pelvis_pos = list(pose_pelvis_pos)
        pelvis_rot = list(pose_pelvis_rot)
    else:
        bones = {b: _quat_to_euler(q) for b, q in clip_bones_q.items()}
        pelvis_pos = [clip_pelvis_pos[i] + pose_pelvis_pos[i] for i in range(3)]
        if "pelvis" in clip_bones_q:
            M = _mat_mul(_quat_to_mat(clip_bones_q["pelvis"]), euler_zyx_to_mat(*pose_pelvis_rot))
            pelvis_rot = list(mat_to_euler_zyx(M))
        else:
            pelvis_rot = list(pose_pelvis_rot)
        for bname, off in pose_bones.items():
            if bname in clip_bones_q:
                M = _mat_mul(_quat_to_mat(clip_bones_q[bname]), euler_zyx_to_mat(*off))
                bones[bname] = list(mat_to_euler_zyx(M))
            else:
                bones[bname] = list(off)

    # 4. Natural layer (only when the character has clips and natural is True)
    if has_clips and bool(char.get("natural", True)):
        # (a) Lag: merge default lag with active clips' lag dicts
        lag_map = dict(DEFAULT_LAG)
        for info in active_info:
            clag = info["clip"].get("lag")
            if isinstance(clag, dict):
                for lb, lv in clag.items():
                    lag_map[str(lb)] = float(lv)
        for lb, lv in lag_map.items():
            if lv <= 0.0:
                continue
            lag_q, _, lag_keyed, _ = _eval_clip_layers(clips, manifest, pf - lv, only_bones={lb})
            if lb in lag_keyed:
                if lb in pose_bones:
                    M = _mat_mul(_quat_to_mat(lag_q[lb]), euler_zyx_to_mat(*pose_bones[lb]))
                    bones[lb] = list(mat_to_euler_zyx(M))
                else:
                    bones[lb] = _quat_to_euler(lag_q[lb])

        # (b) Bend spread: share spine > 12 deg 45/35/20 over spine, chest, neck when chest has no clip key
        if "spine" in bones and "chest" not in clip_keyed_bones:
            sp = list(bones["spine"])
            changed = False
            ch_b = list(bones.get("chest", [0.0, 0.0, 0.0]))
            nk_b = list(bones.get("neck", [0.0, 0.0, 0.0]))
            for ax in range(3):
                if abs(sp[ax]) > 12.0:
                    v = sp[ax]
                    sp[ax] = v * 0.45
                    ch_b[ax] += v * 0.35
                    nk_b[ax] += v * 0.20
                    changed = True
            if changed:
                bones["spine"] = sp
                bones["chest"] = ch_b
                bones["neck"] = nk_b

        # (c) Shoulder help: upperarm raised > 60 deg -> chest leans away up to 6 deg at 150 deg
        for side, sgn in (("upperarm_r", -1.0 if _swapped(manifest) else 1.0), ("upperarm_l", 1.0 if _swapped(manifest) else -1.0)):
            ua = bones.get(side)
            if ua is None:
                continue
            R_ua = euler_zyx_to_mat(ua[0], ua[1], ua[2])
            tr = R_ua[0][0] + R_ua[1][1] + R_ua[2][2]
            theta = math.degrees(math.acos(max(-1.0, min(1.0, (tr - 1.0) * 0.5))))
            if theta > 60.0:
                u = _smoothstep((theta - 60.0) / 90.0)
                ch_b = list(bones.get("chest", [0.0, 0.0, 0.0]))
                ch_b[1] -= sgn * 6.0 * u
                ch_b[2] += sgn * 6.0 * u
                bones["chest"] = ch_b

        # (d) Breathing and hip sway (replaces old 0.6 deg drift)
        if alive > 0.0:
            t_sec = pf / 24.0
            p0, p1, _, _ = _seed_phases(str(char.get("id", char["name"])))
            ch_b = list(bones.get("chest", [0.0, 0.0, 0.0]))
            ch_b[0] += alive * 1.8 * math.sin(2.0 * math.pi * 0.28 * t_sec + p0)
            bones["chest"] = ch_b
            pelvis_pos[0] += alive * 0.004 * size * math.sin(2.0 * math.pi * 0.11 * t_sec + p1)
    elif not has_clips and alive > 0.0:
        # Match Episode 2 / characters.py alive micro-motion exactly when no clips are present
        t_sec = pf / 24.0
        p0, p1, p2, p3 = _seed_phases(str(char.get("id", char["name"])))
        ch_b = list(bones.get("chest", [0.0, 0.0, 0.0]))
        ch_b[0] += alive * 0.6 * math.sin(2.0 * math.pi * 0.28 * t_sec + p0)
        bones["chest"] = ch_b
        hd_b = list(bones.get("head", [0.0, 0.0, 0.0]))
        hd_b[0] += alive * 0.5 * (
            0.6 * math.sin(2.0 * math.pi * 0.17 * t_sec + p1)
            + 0.4 * math.sin(2.0 * math.pi * 0.31 * t_sec + p2)
        )
        hd_b[1] += alive * 0.35 * (
            0.65 * math.sin(2.0 * math.pi * 0.13 * t_sec + p2)
            + 0.35 * math.sin(2.0 * math.pi * 0.27 * t_sec + p3)
        )
        hd_b[2] += alive * 0.3 * math.sin(2.0 * math.pi * 0.11 * t_sec + p0 + p3)
        bones["head"] = hd_b

    bones = {b: v for b, v in bones.items() if b in manifest["bones"]}
    return at, rot_z, pelvis_pos, pelvis_rot, bones, alive, active_info


def _collect_clip_lock_entries(char: dict[str, Any], f: float) -> list[dict[str, Any]]:
    entries: list[dict[str, Any]] = []
    for layer in char.get("clips") or []:
        clip = load_clip(layer["clip"])
        contacts = clip.get("contacts") or []
        if not contacts:
            continue
        length = float(clip["length"])
        at = float(layer.get("at", 0.0))
        speed = float(layer.get("speed", 1.0))
        clip_from = float(layer.get("from", 0.0))
        loop = bool(clip.get("loop", False))
        loops = float(layer.get("loops", 1))
        total = (length * loops) / speed if loop else (length - clip_from) / speed
        if f < at or f > at + total:
            continue
        n_loops = int(math.ceil(loops)) if loop else 1
        mirror = bool(layer.get("mirror", False))
        for k in range(n_loops):
            base_film = at + (k * length - clip_from) / speed
            for c in contacts:
                c_from = base_film + float(c["from"]) / speed
                c_to = base_film + float(c["to"]) / speed
                if c_to < at or c_from > at + total:
                    continue
                limb_name = _mirror_bone_name(str(c["limb"])) if mirror != _swapped(load_manifest(char["name"])) else str(c["limb"])
                pole = c.get("pole")
                if pole is not None and mirror:
                    pole = [-float(pole[0]), float(pole[1]), float(pole[2])]
                entries.append({
                    "limb": limb_name,
                    "from": max(at, c_from),
                    "to": min(at + total, c_to),
                    "target": "lock",
                    "blend_in": float(c.get("blend_in", 2.0)),
                    "blend_out": float(c.get("blend_out", 2.0)),
                    "pole": pole,
                    "flat": bool(c.get("flat", limb_name.startswith("leg_"))),
                })
    return entries


def _compute_lock_world(
    shot: dict[str, Any],
    char: dict[str, Any],
    manifest: dict[str, Any],
    entry: dict[str, Any],
) -> list[float]:
    cid = str(char.get("id", char["name"]))
    limb = entry["limb"]
    efrom = float(entry["from"])
    eto = float(entry["to"])
    flat = bool(entry.get("flat", limb.startswith("leg_")))
    ground = float(char.get("ground", 0.0))
    end_bone = LIMB_BONES[limb][2]
    # Cache horizontal lock point from contact start (using size at efrom)
    ckey = (shot.get("shot"), cid, char["name"], limb, round(efrom, 6), round(eto, 6), flat, round(ground, 6))
    if ckey in _LOCK_CACHE:
        pt = list(_LOCK_CACHE[ckey])
    else:
        s0 = size_at(char, efrom)
        manifest0 = load_manifest(char["name"], s0)
        at0, rz0, pp0, pr0, bones0, _, _ = _eval_base_pose(char, manifest0, efrom)
        pwp0, pwr0 = compose_pelvis_placement(at0, rz0, pp0, pr0)
        world0, _ = _compute_fk(manifest0, pwp0, pwr0, bones0)
        pt = list(world0[end_bone]["at"])
        _LOCK_CACHE[ckey] = list(pt)
    if flat:
        # Height tracks the current character size S so shrinking/growing stays on the floor
        pt[2] = ground + float(manifest["bones"][end_bone]["at"][2])
    return pt


def _find_char_in_shot(shot: dict[str, Any], cid: str) -> dict[str, Any]:
    for ch in shot.get("characters") or []:
        if ch.get("id", ch["name"]) == cid:
            return ch
    raise ShotError(f"IK target references unknown character '{cid}'")


def pose_at(
    shot: dict[str, Any],
    char: dict[str, Any],
    t: float,
    _allow_char_targets: bool = True,
) -> dict[str, Any]:
    """Compute final character pose, world bone transforms, and IK report at film time t."""
    f = float(as_time(t))
    size = size_at(char, f)
    manifest = load_manifest(char["name"], size)
    cid = str(char.get("id", char["name"]))

    at, rot_z, pelvis_pos, pelvis_rot, bones, _, _ = _eval_base_pose(char, manifest, f)
    pwp, pwr = compose_pelvis_placement(at, rot_z, pelvis_pos, pelvis_rot)
    world, _ = _compute_fk(manifest, pwp, pwr, bones)

    # 5. IK (automatic clip contact locks + explicit char['ik'])
    ik_entries = _collect_clip_lock_entries(char, f) + list(char.get("ik") or [])
    ik_report: list[dict[str, Any]] = []

    if ik_entries:
        resolved: list[tuple[dict[str, Any], float, list[float]]] = []
        for entry in ik_entries:
            w = _ik_entry_weight(entry, f)
            if w <= 0.0:
                continue
            tgt = entry["target"]
            if tgt == "lock":
                tgt_w = _compute_lock_world(shot, char, manifest, entry)
            elif isinstance(tgt, dict) and "keys" in tgt:
                q = _interp_vec3_track([(k[0], [k[1], k[2], k[3]], k[4]) for k in tgt["keys"]], f)
                if tgt["local"]:
                    v = _mat_vec(_rot_z(rot_z), [x * size for x in q])
                    tgt_w = [at[i] + v[i] for i in range(3)]
                else:
                    tgt_w = list(q)
            elif isinstance(tgt, dict):
                if not _allow_char_targets:
                    continue
                other_char = _find_char_in_shot(shot, tgt["character"])
                other_state = pose_at(shot, other_char, f, _allow_char_targets=False)
                other_manifest = load_manifest(other_char["name"], other_state["size"])
                tgt_w = bone_point(
                    other_state,
                    other_manifest,
                    tgt["bone"],
                    tgt.get("offset", (0.0, 0.0, 0.0)),
                )
            else:
                tgt_w = [float(tgt[0]), float(tgt[1]), float(tgt[2])]
            resolved.append((entry, w, tgt_w))

        # Lower pelvis up to 12 cm if an active leg target is out of reach
        max_drop = 0.0
        for entry, w, tgt_w in resolved:
            limb = entry["limb"]
            if not limb.startswith("leg_"):
                continue
            upper = LIMB_BONES[limb][0]
            hip = world[upper]["at"]
            L1 = float(manifest["limbs"][limb]["upper"])
            L2 = float(manifest["limbs"][limb]["lower"])
            R_max = 0.999 * (L1 + L2)
            dx = tgt_w[0] - hip[0]
            dy = tgt_w[1] - hip[1]
            dz = hip[2] - tgt_w[2]
            dist_sq = dx * dx + dy * dy + dz * dz
            if dist_sq > R_max * R_max:
                horiz_sq = dx * dx + dy * dy
                if horiz_sq < R_max * R_max:
                    need_dz = dz - math.sqrt(R_max * R_max - horiz_sq)
                else:
                    need_dz = dz
                drop = max(0.0, min(0.12 * size, need_dz)) * w
                if drop > max_drop:
                    max_drop = drop

        if max_drop > 1e-6:
            pelvis_pos[2] -= max_drop
            pwp, pwr = compose_pelvis_placement(at, rot_z, pelvis_pos, pelvis_rot)
            world, _ = _compute_fk(manifest, pwp, pwr, bones)

        # Solve leg IK first, then arm IK (so arm IK sees lowered pelvis)
        leg_items = [x for x in resolved if x[0]["limb"].startswith("leg_")]
        arm_items = [x for x in resolved if x[0]["limb"].startswith("arm_")]

        for entry, w, tgt_w in leg_items:
            limb = entry["limb"]
            upper, lower, end = LIMB_BONES[limb]
            parent_name = manifest["bones"][upper]["parent"]
            parent_R = world[parent_name]["rot"] if parent_name else _I3
            root_w = world[upper]["at"]
            pole = tuple(entry["pole"]) if entry.get("pole") is not None else _default_pole(manifest, limb)
            flat = bool(entry.get("flat", True))
            miss, updates = _solve_two_bone_ik(
                manifest, limb, root_w, parent_R, tgt_w, pole, rot_z, flat, w, bones, world[end]["rot"]
            )
            bones.update(updates)
            ik_report.append({"limb": limb, "weight": round(w, 6), "miss": round(miss, 6)})

        if leg_items:
            world, _ = _compute_fk(manifest, pwp, pwr, bones)

        for entry, w, tgt_w in arm_items:
            limb = entry["limb"]
            upper, lower, end = LIMB_BONES[limb]
            parent_name = manifest["bones"][upper]["parent"]
            parent_R = world[parent_name]["rot"] if parent_name else _I3
            root_w = world[upper]["at"]
            pole = tuple(entry["pole"]) if entry.get("pole") is not None else _default_pole(manifest, limb)
            flat = bool(entry.get("flat", False))
            miss, updates = _solve_two_bone_ik(
                manifest, limb, root_w, parent_R, tgt_w, pole, rot_z, flat, w, bones, world[end]["rot"]
            )
            bones.update(updates)
            ik_report.append({"limb": limb, "weight": round(w, 6), "miss": round(miss, 6)})

        if arm_items:
            world, _ = _compute_fk(manifest, pwp, pwr, bones)

    return {
        "id": cid,
        "at": at,
        "rot_z": rot_z,
        "size": size,
        "pelvis_pos": list(pwp),
        "pelvis_rot": list(pwr),
        "bones": bones,
        "controls": {},
        "world": world,
        "ik": ik_report,
    }
