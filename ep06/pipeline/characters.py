#!/usr/bin/env python3
"""Episode 3 acting character evaluation, placement, pose, face, blink, life, and lip sync."""
from __future__ import annotations

import hashlib
import importlib.util
import shutil
import sys
from functools import lru_cache
import json
import math
import re
from pathlib import Path
from typing import Any

from shotlib import ShotError, _interp_ease, as_time, find_character_module, frame_tag, whole_frame

LIPSYNC_PATH = Path(__file__).resolve().parent / "lipsync.json"

BLINK_OFFSETS: dict[int, float] = {
    -2: 0.0,
    -1: 0.6,
    0: 1.0,
    1: 0.7,
    2: 0.3,
    3: 0.0,
}

_CHAR_MODULES: dict[str, Any] = {}
# Controls run 0..1 unless listed here (Scott's armour locks on in seven stages).
CONTROL_MAX = {"armour": 7.0}
_LIPSYNC_CACHE: dict[str, dict[str, Any]] | None = None


def load_lipsync(path: Path = LIPSYNC_PATH) -> dict[str, dict[str, Any]]:
    global _LIPSYNC_CACHE
    if path == LIPSYNC_PATH and _LIPSYNC_CACHE is not None:
        return _LIPSYNC_CACHE
    if not path.is_file():
        raise ShotError(f"missing lipsync file: {path}")
    data = json.loads(path.read_text(encoding="utf-8"))
    if path == LIPSYNC_PATH:
        _LIPSYNC_CACHE = data
    return data


@lru_cache(maxsize=1)
def _load_episode_head() -> None:
    path = Path(__file__).resolve().parents[1] / "assets/human/human_head.py"
    if path.is_file():
        spec = importlib.util.spec_from_file_location("human_head", path)
        if spec is None or spec.loader is None:
            raise ShotError(f"failed to load portrait module: {path}")
        head = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(head)
        sys.modules["human_head"] = head


def _forget_shared() -> None:
    """Drop helper modules from asset folders: they share plain names (human_body, build, finish ...)."""
    for k, m in list(sys.modules.items()):
        f = str(getattr(m, "__file__", None) or "").replace("\\", "/")
        if "/assets/" in f and "fx6" not in f and "." not in k and not k.startswith("ep06_"):
            del sys.modules[k]
    _load_episode_head.cache_clear()
    _load_episode_head()


def load_character_module(name: str) -> Any:
    if name in _CHAR_MODULES:
        return _CHAR_MODULES[name]
    _load_episode_head()
    mod_path = find_character_module(name)
    spec = importlib.util.spec_from_file_location(f"ep06_char_{name}", str(mod_path))
    if spec is None or spec.loader is None:
        raise ShotError(f"failed to load character module spec: {mod_path}")
    mod = importlib.util.module_from_spec(spec)
    _forget_shared()  # each character finds its own human_head, build ... whoever came before
    if name == "franklin":
        sys.modules.pop("human_head", None)
    spec.loader.exec_module(mod)
    if not hasattr(mod, "PREFIX") or not hasattr(mod, "build"):
        raise ShotError(f"character '{name}' must define PREFIX and build(controls)")
    _CHAR_MODULES[name] = mod
    return mod


# --- 3x3 rotation math matching Sculta's verified ZYX Euler order ---
# Verified via sculta render test: p' = Rz(rz) @ Ry(ry) @ Rx(rx) @ (p - bone_at) + bone_at + pos

def _mat_mul(A: list[list[float]], B: list[list[float]]) -> list[list[float]]:
    return [
        [sum(A[i][k] * B[k][j] for k in range(3)) for j in range(3)]
        for i in range(3)
    ]


def _mat_vec(M: list[list[float]], v: list[float] | tuple[float, float, float]) -> list[float]:
    return [sum(M[i][j] * v[j] for j in range(3)) for i in range(3)]


def _rot_x(deg: float) -> list[list[float]]:
    a = math.radians(deg)
    c, s = math.cos(a), math.sin(a)
    return [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]


def _rot_y(deg: float) -> list[list[float]]:
    a = math.radians(deg)
    c, s = math.cos(a), math.sin(a)
    return [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]]


def _rot_z(deg: float) -> list[list[float]]:
    a = math.radians(deg)
    c, s = math.cos(a), math.sin(a)
    return [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]


def euler_zyx_to_mat(rx: float, ry: float, rz: float) -> list[list[float]]:
    return _mat_mul(_rot_z(rz), _mat_mul(_rot_y(ry), _rot_x(rx)))


def mat_to_euler_zyx(M: list[list[float]]) -> tuple[float, float, float]:
    """Extract (rx, ry, rz) degrees such that Rz(rz) @ Ry(ry) @ Rx(rx) == M."""
    sy = max(-1.0, min(1.0, -M[2][0]))
    ry = math.asin(sy)
    cy = math.cos(ry)
    if abs(cy) > 1e-6:
        rx = math.atan2(M[2][1], M[2][2])
        rz = math.atan2(M[1][0], M[0][0])
    else:
        rx = math.atan2(-M[1][2], M[1][1])
        rz = 0.0
    return (math.degrees(rx), math.degrees(ry), math.degrees(rz))


def compose_pelvis_placement(
    at: list[float],
    rot_z: float,
    pelvis_pos: list[float] | tuple[float, float, float] = (0.0, 0.0, 0.0),
    pelvis_rot: list[float] | tuple[float, float, float] = (0.0, 0.0, 0.0),
) -> tuple[tuple[float, float, float], tuple[float, float, float]]:
    """Combine character feet placement (at, rot_z) with local pelvis offset & rotation."""
    Rz = _rot_z(rot_z)
    p_rot = _mat_vec(Rz, pelvis_pos)
    pos_out = (at[0] + p_rot[0], at[1] + p_rot[1], at[2] + p_rot[2])
    M = _mat_mul(Rz, euler_zyx_to_mat(pelvis_rot[0], pelvis_rot[1], pelvis_rot[2]))
    rot_out = mat_to_euler_zyx(M)
    return pos_out, rot_out


def _interp_scalar_track(keys: list[tuple[int, float, str]], frame: float) -> float:
    if not keys:
        return 0.0
    if frame <= keys[0][0]:
        return keys[0][1]
    if frame >= keys[-1][0]:
        return keys[-1][1]
    for i in range(len(keys) - 1):
        f0, v0, ease0 = keys[i]
        f1, v1, _ = keys[i + 1]
        if f0 <= frame <= f1:
            if frame == f0:
                return v0
            if frame == f1:
                return v1
            t = (frame - f0) / float(f1 - f0)
            u = _interp_ease(ease0, t)
            return v0 + (v1 - v0) * u
    return keys[-1][1]


def _interp_vec3_track(
    keys: list[tuple[int, list[float], str]], frame: float
) -> list[float]:
    if not keys:
        return [0.0, 0.0, 0.0]
    if frame <= keys[0][0]:
        return list(keys[0][1])
    if frame >= keys[-1][0]:
        return list(keys[-1][1])
    for i in range(len(keys) - 1):
        f0, v0, ease0 = keys[i]
        f1, v1, _ = keys[i + 1]
        if f0 <= frame <= f1:
            if frame == f0:
                return list(v0)
            if frame == f1:
                return list(v1)
            t = (frame - f0) / float(f1 - f0)
            u = _interp_ease(ease0, t)
            return [v0[j] + (v1[j] - v0[j]) * u for j in range(3)]
    return list(keys[-1][1])


def _seed_phases(name: str) -> tuple[float, float, float, float]:
    h = hashlib.sha256(name.encode("utf-8")).digest()
    return tuple((h[i] / 255.0) * 2.0 * math.pi for i in range(4))


def alive_at(char: dict[str, Any], frame: float) -> float:
    val = char.get("alive", 1.0)
    if isinstance(val, (int, float)):
        return max(0.0, min(1.0, float(val)))
    if isinstance(val, list) and val:
        track = [(int(k["f"]), float(k["v"]), str(k.get("ease", "hold"))) for k in val]
        track.sort(key=lambda x: x[0])
        return max(0.0, min(1.0, _interp_scalar_track(track, as_time(frame))))
    return 1.0


def size_at(char: dict[str, Any], frame: float) -> float:
    """Evaluate character scale track in log space at pose-independent time t."""
    keys = char.get("size") or []
    if not keys:
        return 1.0
    f = as_time(frame)
    track = [
        (int(k["f"]), max(0.002, min(40.0, float(k["v"]))), str(k.get("ease", "smooth")))
        for k in keys
    ]
    track.sort(key=lambda x: x[0])
    if f <= track[0][0]:
        return track[0][1]
    if f >= track[-1][0]:
        return track[-1][1]
    for i in range(len(track) - 1):
        f0, v0, ease0 = track[i]
        f1, v1, _ = track[i + 1]
        if f0 <= f <= f1:
            if f == f0:
                return v0
            if f == f1:
                return v1
            t = (f - f0) / float(f1 - f0)
            u = _interp_ease(ease0, t)
            return math.exp(math.log(v0) + (math.log(v1) - math.log(v0)) * u)
    return track[-1][1]


def character_prefix(char: dict[str, Any]) -> str:
    """Sculta prefix: module PREFIX when id == name, else f'{PREFIX}_{id}' lowercased."""
    mod = load_character_module(char["name"])
    cid = char.get("id", char["name"])
    base = str(mod.PREFIX)
    return base if cid == char["name"] else f"{base}_{str(cid).lower()}"


def rename_prefix(src: str, old: str, new: str) -> str:
    return re.sub(rf"(?<![A-Za-z0-9_]){re.escape(old)}_", f"{new}_", src)


def evaluate_character(
    char: dict[str, Any],
    frame: float,
    lipsync: dict[str, dict[str, Any]] | None = None,
) -> dict[str, Any]:
    """Compute final placement, bone rotations, and face controls at an absolute frame."""
    f = as_time(frame)
    # Hold body pose and alive drift on twos inside [a, b); placement/face/blink/speech stay on ones.
    pf = f
    for a, b in char.get("twos") or []:
        if a <= f < b:
            pf = a + 2 * ((whole_frame(f) - a) // 2)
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

    # 2. Body pose (sparse per-bone interpolation)
    bone_tracks: dict[str, list[tuple[int, list[float], str]]] = {}
    for pk in char.get("pose") or []:
        kf = int(pk["f"])
        ease = str(pk.get("ease", "smooth"))
        for bname, bval in (pk.get("bones") or {}).items():
            bone_tracks.setdefault(bname, []).append((kf, [float(x) for x in bval], ease))

    bones: dict[str, list[float]] = {}
    for bname, track in bone_tracks.items():
        track.sort(key=lambda x: x[0])
        bones[bname] = _interp_vec3_track(track, pf)

    pelvis_pos = bones.pop("pelvis_pos", [0.0, 0.0, 0.0])
    pelvis_rot = bones.pop("pelvis", [0.0, 0.0, 0.0])

    # 3. Face controls (sparse per-control interpolation)
    face_tracks: dict[str, list[tuple[int, float, str]]] = {}
    for fk in char.get("face") or []:
        ff = int(fk["f"])
        ease = str(fk.get("ease", "smooth"))
        for cname, cval in fk.items():
            if cname in ("f", "ease"):
                continue
            face_tracks.setdefault(cname, []).append((ff, float(cval), ease))

    controls: dict[str, float] = {}
    for cname, track in face_tracks.items():
        track.sort(key=lambda x: x[0])
        controls[cname] = max(0.0, min(CONTROL_MAX.get(cname, 1.0), _interp_scalar_track(track, f)))

    # 4. Blinks (frames b-2 .. b+3: 0, 0.6, 1, 0.7, 0.3, 0; linearly interpolated)
    blinks = char.get("blinks") or []
    blink_val = 0.0
    for bf in blinks:
        d = f - int(bf)
        if -2 <= d <= 3:
            i = math.floor(d)
            a = BLINK_OFFSETS[i]
            b = BLINK_OFFSETS.get(i + 1, 0.0)
            blink_val = max(blink_val, a + (b - a) * (d - i))
    if blink_val > 0.0:
        controls["blink_l"] = max(controls.get("blink_l", 0.0), blink_val)
        controls["blink_r"] = max(controls.get("blink_r", 0.0), blink_val)

    # 5. Alive micro-motion (breathing chest x 0.6 deg @ 0.28 Hz, head 0.5 deg slow sum-of-sines)
    alive = alive_at(char, pf)
    if alive > 0.0:
        t_sec = pf / 24.0
        p0, p1, p2, p3 = _seed_phases(str(char.get("id", char["name"])))
        breath_x = alive * 0.6 * math.sin(2.0 * math.pi * 0.28 * t_sec + p0)
        chest = list(bones.get("chest", [0.0, 0.0, 0.0]))
        chest[0] += breath_x
        bones["chest"] = chest

        head_x = alive * 0.5 * (
            0.6 * math.sin(2.0 * math.pi * 0.17 * t_sec + p1)
            + 0.4 * math.sin(2.0 * math.pi * 0.31 * t_sec + p2)
        )
        head_y = alive * 0.35 * (
            0.65 * math.sin(2.0 * math.pi * 0.13 * t_sec + p2)
            + 0.35 * math.sin(2.0 * math.pi * 0.27 * t_sec + p3)
        )
        head_z = alive * 0.3 * math.sin(2.0 * math.pi * 0.11 * t_sec + p0 + p3)
        head = list(bones.get("head", [0.0, 0.0, 0.0]))
        head[0] += head_x
        head[1] += head_y
        head[2] += head_z
        bones["head"] = head

    if "chest" in bones and str(char["name"]) in ("ant", "doombot", "swordsman"):
        bones.pop("chest")

    # 6. Speech lip sync
    speech_cues = char.get("speech") or []
    if speech_cues:
        ls = lipsync if lipsync is not None else load_lipsync()
        for cid in speech_cues:
            if cid not in ls:
                raise ShotError(f"unknown speech cue id '{cid}' for character '{char['name']}'")
            cue = ls[cid]
            start = int(cue["start"])
            jaws = cue["jaw"]
            idx = whole_frame(f) - start
            if 0 <= idx < len(jaws):
                jw = float(jaws[idx])
                wd = float(cue["wide"][idx])
                rd = float(cue["round"][idx])
                controls["jaw_open"] = max(controls.get("jaw_open", 0.0), min(1.0, 0.62 * jw))
                controls["mouth_wide"] = max(controls.get("mouth_wide", 0.0), min(1.0, 0.5 * wd))
                controls["mouth_round"] = max(controls.get("mouth_round", 0.0), min(1.0, 0.7 * rd))

    # 7. Merge placement into pelvis key (scale local pelvis offset by size, not placement 'at')
    size = size_at(char, f)
    pelvis_pos_s = [pelvis_pos[0] * size, pelvis_pos[1] * size, pelvis_pos[2] * size]
    pelvis_world_pos, pelvis_world_rot = compose_pelvis_placement(at, rot_z, pelvis_pos_s, pelvis_rot)

    return {
        "name": char["name"],
        "id": char.get("id", char["name"]),
        "at": at,
        "rot_z": rot_z,
        "size": size,
        "alive": alive,
        "pelvis_pos": pelvis_world_pos,
        "pelvis_rot": pelvis_world_rot,
        "bones": bones,
        "controls": controls,
    }


_SCALE_SKIP_PREFIXES = (
    "mat_def(",
    "light(",
    "spot(",
    "anim(",
    "camera(",
    "key(",
    "include ",
    "units(",
    "sky(",
    "post(",
    "bone(",
    "skin(",
)


def _scale_character_sculta(src: str, scale: float) -> str:
    """Scale part geometry, pivot((x,y,z)), and bone at=/to= coordinates by scale."""
    scale_tok = f" | scale({scale:.6f})"

    def _scale_vec3(m: re.Match[str]) -> str:
        kw = m.group(1)
        x, y, z = float(m.group(2)), float(m.group(3)), float(m.group(4))
        return f"{kw}=({x * scale:.6f},{y * scale:.6f},{z * scale:.6f})"

    def _scale_pivot(m: re.Match[str]) -> str:
        x, y, z = float(m.group(1)), float(m.group(2)), float(m.group(3))
        return f"pivot(({x * scale:.6f},{y * scale:.6f},{z * scale:.6f}))"

    out_lines: list[str] = []
    for raw in src.splitlines():
        ls = raw.strip()
        if not ls or ls.startswith("#"):
            out_lines.append(raw)
            continue
        if ls.startswith("bone("):
            line = re.sub(
                r'\b(at|to)\s*=\s*\(\s*([0-9.eE+-]+)\s*,\s*([0-9.eE+-]+)\s*,\s*([0-9.eE+-]+)\s*\)',
                _scale_vec3,
                raw,
            )
            out_lines.append(line)
            continue
        if ls.startswith(_SCALE_SKIP_PREFIXES):
            out_lines.append(raw)
            continue
        m_assign = re.match(r'^(\s*)([A-Za-z_][A-Za-z0-9_]*)(\s*=\s*)(.+)$', raw)
        if not m_assign:
            out_lines.append(raw)
            continue
        indent, pname, eq, rhs = m_assign.group(1), m_assign.group(2), m_assign.group(3), m_assign.group(4)
        # Insert scale(S) after all local move/rot/scale stages (before | mat( or | pivot()
        m_ins = re.search(r'\s*\|\s*(?:mat|pivot)\(', rhs)
        if m_ins:
            rhs = rhs[: m_ins.start()] + scale_tok + rhs[m_ins.start() :]
        else:
            rhs = rhs + scale_tok
        rhs = re.sub(
            r'pivot\(\(\s*([0-9.eE+-]+)\s*,\s*([0-9.eE+-]+)\s*,\s*([0-9.eE+-]+)\s*\)\)',
            _scale_pivot,
            rhs,
        )
        out_lines.append(indent + pname + eq + rhs)
    return "\n".join(out_lines)


def _strip_units_lines(text: str) -> str:
    return "\n".join(
        line for line in text.splitlines() if not line.strip().startswith("units(")
    )


def _format_vec3(v: list[float] | tuple[float, float, float]) -> str:
    return f"({v[0]:.5f},{v[1]:.5f},{v[2]:.5f})"


def build_character_sculta(
    char: dict[str, Any],
    frame: float,
    lipsync: dict[str, dict[str, Any]] | None = None,
    shot: dict[str, Any] | None = None,
) -> tuple[str, str]:
    """Return (prefix, complete Sculta source with one key() per bone and no duplicate units())."""
    mod = load_character_module(char["name"])
    old_prefix = str(mod.PREFIX)
    prefix = character_prefix(char)
    state = evaluate_character(char, frame, lipsync=lipsync)
    valid_bones: set[str] | None = None
    if char.get("clips") or char.get("ik"):
        import motion

        mstate = motion.pose_at(shot or {"characters": [char]}, char, frame)
        state["bones"] = mstate["bones"]
        state["pelvis_pos"] = mstate["pelvis_pos"]
        state["pelvis_rot"] = mstate["pelvis_rot"]
        valid_bones = set(motion.load_manifest(char["name"])["bones"].keys())
    if hasattr(mod, "GLB"):
        import motion, packchar
        state["bones"] = packchar.align_bones(motion.load_manifest(char["name"])["align"], state["bones"], euler_zyx_to_mat, mat_to_euler_zyx)
    # Scott has two hand meshes. Interpolated shutter samples must select one.
    if char["name"] == "scott" and "hand_r" in state["controls"]:
        state["controls"] = {**state["controls"], "hand_r": int(state["controls"]["hand_r"] >= 0.5)}
    build_ctrl = state["controls"]
    if getattr(mod, "WANTS_POSE", False):
        bones_map = state.get("bones") or {}
        build_ctrl = {
            **build_ctrl,
            "_pose": {
                "neck": [float(x) for x in bones_map.get("neck", (0.0, 0.0, 0.0))],
                "head": [float(x) for x in bones_map.get("head", (0.0, 0.0, 0.0))],
                # Reed aims his stretched arms, so his solver needs the arm pose too.
                **{k: [float(x) for x in v] for k, v in bones_map.items()
                   if char["name"] == "reed" and k.startswith(("spine", "chest", "upperarm", "forearm"))},
            },
        }
    raw_src = mod.build(build_ctrl)
    if valid_bones is not None:
        # Open hands add finger bones that the closed-hand manifest does not list.
        valid_bones |= set(re.findall(rf"\b{re.escape(old_prefix)}_b_(\w+)", raw_src))
    src = _strip_units_lines(raw_src)
    if prefix != old_prefix:
        src = rename_prefix(src, old_prefix, prefix)
    if state["size"] != 1.0:
        src = _scale_character_sculta(src, state["size"])

    key_lines: list[str] = []
    # Merge placement into pelvis key (ONE key line per node)
    ppos = state["pelvis_pos"]
    prot = state["pelvis_rot"]
    key_lines.append(
        f'key(node="{prefix}_b_pelvis",t=0,pos={_format_vec3(ppos)},rot={_format_vec3(prot)})'
    )
    for bname in sorted(state["bones"].keys()):
        if bname == "pelvis":
            continue
        if valid_bones is not None and bname not in valid_bones:
            continue
        rot = state["bones"][bname]
        key_lines.append(
            f'key(node="{prefix}_b_{bname}",t=0,rot={_format_vec3(rot)})'
        )

    out = src.rstrip() + "\n" + "\n".join(key_lines) + "\n"
    return prefix, out


def stage_characters(shot: dict[str, Any], frame: float, work_dir: Path) -> list[str]:
    """Write each acting character's single-frame Sculta file into work_dir."""
    chars = shot.get("characters") or []
    if not chars:
        return []
    work_dir.mkdir(parents=True, exist_ok=True)
    ls = load_lipsync()
    seen_prefixes: set[str] = set()
    names: list[str] = []
    tag = frame_tag(frame)
    for i, ch in enumerate(chars):
        prefix, src = build_character_sculta(ch, frame, lipsync=ls, shot=shot)
        module = load_character_module(ch["name"])
        for texture in getattr(module, "TEXTURES", []):
            shutil.copy2(texture, work_dir / Path(texture).name)
        for extra in getattr(module, "STAGE_FILES", ()):
            ep = Path(extra)
            if ep.is_file():
                shutil.copy2(ep, work_dir / ep.name)
        if prefix in seen_prefixes:
            raise ShotError(
                f"duplicate character prefix '{prefix}' in shot {shot['shot']}"
            )
        seen_prefixes.add(prefix)
        dst_name = f"char_{i}_{ch.get('id', ch['name'])}_f{tag}.sculta"
        (work_dir / dst_name).write_text(src, encoding="utf-8")
        names.append(dst_name)
    return names
