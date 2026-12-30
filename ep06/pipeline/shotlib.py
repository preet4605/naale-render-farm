#!/usr/bin/env python3
"""Episode 5 shot definition loader, validator, camera interpolation, and projection helpers."""
from __future__ import annotations

import json
import math
import os
from pathlib import Path
from typing import Any

PROJECT_ROOT = Path(__file__).resolve().parents[2]
SHOTLIST_PATH = PROJECT_ROOT / "ep06" / "shotlist.json"
SHOTS_DIR = PROJECT_ROOT / "ep06" / "shots"
# Episode 5 assets win (top + subdirs); approved Episode 3 and Episode 2 assets are reused read-only.
ASSET_ROOTS = (
    PROJECT_ROOT / "ep06" / "assets",
    PROJECT_ROOT / "ep06" / "assets" / "characters",
    PROJECT_ROOT / "ep06" / "assets" / "places",
    PROJECT_ROOT / "ep06" / "assets" / "props",
    PROJECT_ROOT / "ep05" / "assets" / "characters",
    PROJECT_ROOT / "ep04" / "assets" / "characters",
    PROJECT_ROOT / "ep03" / "assets",
    PROJECT_ROOT / "ep02" / "assets",
)

VALID_EASES = {"linear", "smooth", "hold", "in", "out"}
VALID_PLACES = {"back", "front"}
VALID_FX_EFFECTS = {
    "crimson_sky",
    "white_dissolve",
    "air_crack",
    "dome_glow",
    "forge_heat",
    "hologram",
    "kang_eyes",
    "atmos",
    "beam",
    "shock",
    "burst",
    "river",
    "lightfall",
    "ghostrush",
}
VALID_STORM_LAYERS = {"back", "fx"}
VALID_LIMBS = {"arm_l", "arm_r", "leg_l", "leg_r"}
_MANIFEST_BONE_CACHE: dict[str, set[str] | None] = {}


def _manifest_bones_for_char(name: str, check_files: bool) -> set[str] | None:
    if name in _MANIFEST_BONE_CACHE:
        return _MANIFEST_BONE_CACHE[name]
    mpath = PROJECT_ROOT / "ep06" / "pipeline" / "manifests" / f"{name}.json"
    if mpath.is_file():
        data = json.loads(mpath.read_text(encoding="utf-8"))
        bones = set((data.get("bones") or {}).keys())
        _MANIFEST_BONE_CACHE[name] = bones
        return bones
    if check_files:
        try:
            import sys
            here = str(Path(__file__).resolve().parent)
            if here not in sys.path:
                sys.path.insert(0, here)
            import make_manifests
            data = make_manifests.build_manifest(name)
            bones = set((data.get("bones") or {}).keys())
            _MANIFEST_BONE_CACHE[name] = bones
            return bones
        except Exception:
            pass
    _MANIFEST_BONE_CACHE[name] = None
    return None

DEFAULT_GRADE = {
    "exposure": 1.0,
    "lift": [0.0, 0.0, 0.0],
    "tint": [1.0, 1.0, 1.0],
    "bloom": 0.18,
    "vignette": 0.18,
    "light_wrap": 0.25,
    "ca": 0.6,
    "grain": 0.015,
}


class ShotError(Exception):
    """Clear, user-facing shot pipeline error (causes CLI exit code 2)."""


def as_time(frame: float) -> int | float:
    """Absolute film time in frames: int when whole (exact Episode 2 behaviour), else float."""
    t = float(frame)
    if not math.isfinite(t):
        raise ShotError(f"invalid frame time: {frame!r}")
    return int(t) if t.is_integer() else t


def whole_frame(frame: float) -> int:
    """Whole frame that owns this time: use for seeds, lip sync, event keys and captions."""
    return math.floor(frame)


def frame_tag(frame: float) -> str:
    """File-name tag: 12 -> '0012', 12.25 -> '0012p2500'."""
    t = as_time(frame)
    if isinstance(t, int):
        return f"{t:04d}"
    f = math.floor(t)
    return f"{f:04d}p{round((t - f) * 10000):04d}"


def find_character_module(name: str) -> Path:
    """character.py of an asset, Episode 3 folder first."""
    for root in ASSET_ROOTS:
        p = root / name / "character.py"
        if p.is_file():
            return p
    raise ShotError(f"missing character module for '{name}' in {[str(r) for r in ASSET_ROOTS]}")


def sample_times(shot: dict[str, Any], frame: int) -> list[int | float]:
    """Render times for one film frame. One whole time, or N times across the open shutter.

    The first sample is always the whole frame and all samples stay in [frame, frame + shutter).
    """
    f = whole_frame(frame)
    for mb in shot.get("motion_blur") or []:
        if mb["from"] <= f < mb["to"]:
            n = mb["samples"]
            return [as_time(f + mb["shutter"] * i / n) for i in range(n)]
    return [f]


def dof_at(shot: dict[str, Any], frame: float) -> dict[str, float] | None:
    """Focus settings at a time, or None when the shot has no 'dof'."""
    keys = shot.get("dof") or []
    if not keys:
        return None
    f = as_time(frame)
    names = ("focus_m", "fstop", "max_radius_px")
    if f <= keys[0]["f"]:
        return {n: keys[0][n] for n in names}
    for k0, k1 in zip(keys, keys[1:]):
        if k0["f"] <= f < k1["f"]:
            u = _interp_ease(k0["ease"], (f - k0["f"]) / float(k1["f"] - k0["f"]))
            return {n: k0[n] + (k1[n] - k0[n]) * u for n in names}
    return {n: keys[-1][n] for n in names}


def _validate_motion_blur(raw: Any) -> list[dict[str, Any]]:
    out: list[dict[str, Any]] = []
    for i, m in enumerate(raw or []):
        e = {"from": int(m["from"]), "to": int(m["to"]),
             "samples": int(m.get("samples", 4)), "shutter": float(m.get("shutter", 0.5))}
        if e["to"] <= e["from"]:
            raise ShotError(f"motion_blur[{i}]: 'to' must be > 'from'")
        if not 2 <= e["samples"] <= 16:
            raise ShotError(f"motion_blur[{i}]: samples must be 2..16")
        if not 0.0 < e["shutter"] <= 1.0:
            raise ShotError(f"motion_blur[{i}]: shutter must be above 0 and at most 1")
        out.append(e)
    return sorted(out, key=lambda e: e["from"])


def _validate_dof(raw: Any) -> list[dict[str, Any]]:
    out: list[dict[str, Any]] = []
    for i, k in enumerate(raw or []):
        # max_radius_px is given for a 540 px wide picture
        e = {"f": int(k["f"]), "focus_m": float(k["focus_m"]), "fstop": float(k.get("fstop", 2.8)),
             "max_radius_px": float(k.get("max_radius_px", 8.0)), "ease": k.get("ease", "smooth")}
        if e["focus_m"] <= 0 or e["fstop"] <= 0 or not 0 < e["max_radius_px"] <= 24:
            raise ShotError(f"dof[{i}]: focus_m, fstop or max_radius_px out of range")
        if e["ease"] not in VALID_EASES:
            raise ShotError(f"dof[{i}]: unknown ease {e['ease']!r}")
        if out and e["f"] <= out[-1]["f"]:
            raise ShotError("dof keys must have strictly increasing 'f'")
        out.append(e)
    return out


def fov_from_lens(mm: float) -> float:
    """Vertical FOV (degrees) for a 9:16 frame with a 24 mm wide sensor side, clamped 12..84."""
    if mm <= 0:
        raise ShotError(f"lens focal length must be > 0, got {mm}")
    sensor_h = 24.0 * 16.0 / 9.0
    fov = math.degrees(2.0 * math.atan((sensor_h * 0.5) / float(mm)))
    return max(12.0, min(84.0, fov))


def resolve_project_path(rel_or_abs: str | Path, base_dir: Path | None = None) -> Path:
    p = Path(rel_or_abs)
    if p.is_absolute():
        return p
    if base_dir is not None:
        cand = base_dir / p
        if cand.exists():
            return cand
    return PROJECT_ROOT / p


def _as_vec3(val: Any, label: str) -> list[float]:
    if not isinstance(val, (list, tuple)) or len(val) != 3:
        raise ShotError(f"{label} must be a 3-element list [x,y,z], got {val!r}")
    try:
        out = [float(val[0]), float(val[1]), float(val[2])]
    except (TypeError, ValueError) as exc:
        raise ShotError(f"{label} contains non-numeric value: {val!r}") from exc
    if not all(math.isfinite(x) for x in out):
        raise ShotError(f"{label} contains non-finite value: {out!r}")
    return out


def _ghost_layer(ly, label):
    cid = ly["ghost"]
    place = ly.get("place", "front")
    if not isinstance(cid, str) or not cid or place not in ("front", "back"):
        raise ShotError(f"{label}: invalid ghost id or place")
    color = _as_vec3(ly.get("color", [0.25, 0.55, 1.0]), f"{label}.color")
    if any(not 0 <= c <= 1 for c in color):
        raise ShotError(f"{label}: ghost color must be in 0..1")
    alpha = ly.get("alpha")
    keys = alpha if isinstance(alpha, list) else [{"f": 0, "v": alpha}]
    if not keys:
        raise ShotError(f"{label}: empty ghost alpha keys")
    normalized = []
    for key in keys:
        if not isinstance(key, dict) or type(key.get("f")) is not int:
            raise ShotError(f"{label}: ghost alpha key needs integer f")
        v, ease = key.get("v"), key.get("ease", "linear")
        if type(v) not in (int, float) or not 0 <= v <= 1:
            raise ShotError(f"{label}: ghost alpha must be in 0..1")
        if not isinstance(ease, str) or ease not in VALID_EASES:
            raise ShotError(f"{label}: invalid ghost alpha ease")
        if normalized and key["f"] <= normalized[-1]["f"]:
            raise ShotError(f"{label}: ghost alpha frames must increase")
        normalized.append({"f": key["f"], "v": v, "ease": ease})
    entry = {"ghost": cid, "place": place, "color": color, "alpha": normalized}
    if ly.get("mirror"):
        entry["mirror"] = True  # a reflection in glass: real colours, no hologram lines
    if "matte" in ly:
        if not isinstance(ly["matte"], str) or not ly["matte"]:
            raise ShotError(f"{label}: matte must be a nonempty prefix")
        entry["matte"] = ly["matte"]
    return entry


def validate_shot(data: dict[str, Any], shot_dir: Path, check_files: bool = True) -> dict[str, Any]:
    if not isinstance(data, dict):
        raise ShotError("shot.json root must be a JSON object")

    for req in ("shot", "sets", "lights", "camera", "layers"):
        if req not in data:
            raise ShotError(f"shot.json missing required field '{req}'")

    try:
        shot_num = int(data["shot"])
    except (TypeError, ValueError) as exc:
        raise ShotError(f"invalid 'shot' number: {data['shot']!r}") from exc

    sets = data["sets"]
    if not isinstance(sets, list) or len(sets) == 0:
        raise ShotError("'sets' must be a non-empty list of project-relative .sculta paths")
    for s in sets:
        if not isinstance(s, str):
            raise ShotError(f"set entry must be a string, got {s!r}")
        sp = resolve_project_path(s, shot_dir)
        if check_files and not sp.is_file():
            raise ShotError(f"missing set file: {s} (resolved: {sp})")

    lights = data["lights"]
    if not isinstance(lights, list):
        raise ShotError("'lights' must be a list of project-relative .sculta paths")
    for l in lights:
        if not isinstance(l, str):
            raise ShotError(f"light entry must be a string, got {l!r}")
        lp = resolve_project_path(l, shot_dir)
        if check_files and not lp.is_file():
            raise ShotError(f"missing light file: {l} (resolved: {lp})")

    extra = data.get("extra")
    if extra is not None:
        if not isinstance(extra, str):
            raise ShotError(f"'extra' must be a string path or null, got {extra!r}")
        ep = resolve_project_path(extra, shot_dir)
        if check_files and not ep.is_file():
            raise ShotError(f"missing extra scene file: {extra} (resolved: {ep})")

    props_raw = data.get("props", [])
    if props_raw is None:
        props_raw = []
    if not isinstance(props_raw, list):
        raise ShotError("'props' must be a list of prop placement objects")
    norm_props: list[dict[str, Any]] = []
    for idx, pr in enumerate(props_raw):
        if not isinstance(pr, dict):
            raise ShotError(f"props[{idx}] must be an object")
        pf = pr.get("file")
        if not isinstance(pf, str) or not pf:
            raise ShotError(f"props[{idx}] missing required string 'file'")
        pp = resolve_project_path(pf, shot_dir)
        if check_files and not pp.is_file():
            raise ShotError(f"props[{idx}]: missing prop file: {pf} (resolved: {pp})")
        at = _as_vec3(pr.get("at", [0.0, 0.0, 0.0]), f"props[{idx}]['at']")
        try:
            rot_z = float(pr.get("rot_z", 0.0))
            scale = float(pr.get("scale", 1.0))
        except (TypeError, ValueError) as exc:
            raise ShotError(f"props[{idx}] invalid rot_z/scale") from exc
        if not math.isfinite(rot_z) or not math.isfinite(scale) or scale <= 0.0:
            raise ShotError(f"props[{idx}] rot_z/scale out of range: rot_z={rot_z}, scale={scale}")
        prop_from: int | None = None
        prop_to: int | None = None
        if pr.get("from") is not None:
            try:
                prop_from = int(pr["from"])
            except (TypeError, ValueError) as exc:
                raise ShotError(f"props[{idx}]['from'] must be an integer") from exc
        if pr.get("to") is not None:
            try:
                prop_to = int(pr["to"])
            except (TypeError, ValueError) as exc:
                raise ShotError(f"props[{idx}]['to'] must be an integer") from exc
        if prop_from is not None and prop_to is not None and prop_to <= prop_from:
            raise ShotError(f"props[{idx}]: 'to' ({prop_to}) must be > 'from' ({prop_from})")
        attach_raw = pr.get("attach")
        norm_attach: dict[str, Any] | None = None
        if attach_raw is not None:
            if not isinstance(attach_raw, dict):
                raise ShotError(f"props[{idx}]['attach'] must be an object")
            achar = attach_raw.get("character")
            abone = attach_raw.get("bone")
            if not isinstance(achar, str) or not achar:
                raise ShotError(f"props[{idx}]['attach'] missing required string 'character'")
            if not isinstance(abone, str) or not abone:
                raise ShotError(f"props[{idx}]['attach'] missing required string 'bone'")
            aat = _as_vec3(attach_raw.get("at", [0.0, 0.0, 0.0]), f"props[{idx}]['attach']['at']")
            arot = _as_vec3(attach_raw.get("rot", [0.0, 0.0, 0.0]), f"props[{idx}]['attach']['rot']")
            norm_attach = {"character": achar, "bone": abone, "at": aat, "rot": arot}
        keys_raw = pr.get("keys", [])
        if keys_raw is None:
            keys_raw = []
        if not isinstance(keys_raw, list):
            raise ShotError(f"props[{idx}]['keys'] must be a list")
        entries = [pr] + [k for k in keys_raw if isinstance(k, dict)]
        xyz = any("rot" in k for k in entries)
        if xyz and any("rot_z" in k for k in entries):
            raise ShotError(f"props[{idx}]: cannot combine rot and rot_z")
        if norm_attach is not None and (xyz or "spin" in pr or "spin_from" in pr):
            raise ShotError(f"props[{idx}]: cannot combine attach with rot or spin")
        if type(pr.get("spin_from", 0)) is not int or ("spin_from" in pr and "spin" not in pr):
            raise ShotError(f"props[{idx}]: spin_from requires spin and an integer frame")
        base_rot = last_rot = _as_vec3(pr.get("rot", [0, 0, 0]), f"props[{idx}].rot")
        norm_pkeys: list[dict[str, Any]] = []
        prev_pf: int | None = None
        last_at, last_rz, last_sc = list(at), rot_z, scale
        for kidx, pk in enumerate(keys_raw):
            if not isinstance(pk, dict) or "f" not in pk:
                raise ShotError(f"props[{idx}]['keys'][{kidx}] must be an object with 'f'")
            try:
                kf = int(pk["f"])
            except (TypeError, ValueError) as exc:
                raise ShotError(f"props[{idx}]['keys'][{kidx}]['f'] must be an integer") from exc
            if prev_pf is not None and kf <= prev_pf:
                raise ShotError(
                    f"props[{idx}]['keys'] must have strictly increasing 'f': {kf} <= {prev_pf}"
                )
            prev_pf = kf
            kat = _as_vec3(pk.get("at", last_at), f"props[{idx}]['keys'][{kidx}]['at']")
            krz = float(pk.get("rot_z", last_rz))
            ksc = float(pk.get("scale", last_sc))
            if not math.isfinite(krz) or not math.isfinite(ksc) or ksc <= 0.0:
                raise ShotError(f"props[{idx}]['keys'][{kidx}] invalid rot_z/scale")
            kease = pk.get("ease", "linear")
            if kease not in VALID_EASES:
                raise ShotError(
                    f"props[{idx}]['keys'][{kidx}]['ease']={kease!r} invalid; expected one of {sorted(VALID_EASES)}"
                )
            last_at, last_rz, last_sc = list(kat), krz, ksc
            norm_pkeys.append({"f": kf, "at": kat, "rot_z": krz, "scale": ksc, "ease": kease})
            if xyz:
                last_rot = _as_vec3(pk.get("rot", last_rot), f"props[{idx}].keys[{kidx}].rot")
                norm_pkeys[-1]["rot"] = last_rot
                del norm_pkeys[-1]["rot_z"]
        entry_p: dict[str, Any] = {
            "file": pf,
            "at": at,
            "rot_z": rot_z,
            "scale": scale,
            "keys": norm_pkeys,
        }
        if xyz:
            entry_p["rot"] = base_rot
            del entry_p["rot_z"]
        if "spin" in pr:
            entry_p["spin"] = _as_vec3(pr["spin"], f"props[{idx}].spin")
            entry_p["spin_from"] = pr.get("spin_from", 0)
        if norm_attach is not None:
            entry_p["attach"] = norm_attach
        if prop_from is not None:
            entry_p["from"] = prop_from
        if prop_to is not None:
            entry_p["to"] = prop_to
        norm_props.append(entry_p)

    cam_keys = data["camera"]
    if not isinstance(cam_keys, list) or len(cam_keys) == 0:
        raise ShotError("'camera' must be a non-empty list of camera keys")
    norm_keys: list[dict[str, Any]] = []
    prev_f: int | None = None
    for idx, k in enumerate(cam_keys):
        if not isinstance(k, dict):
            raise ShotError(f"camera[{idx}] must be an object")
        if "f" not in k:
            raise ShotError(f"camera[{idx}] missing required key 'f'")
        if "eye" not in k:
            raise ShotError(f"camera[{idx}] missing required key 'eye'")
        if "target" not in k:
            raise ShotError(f"camera[{idx}] missing required key 'target'")
        if "fov" not in k:
            raise ShotError(f"camera[{idx}] missing required key 'fov'")
        try:
            f = int(k["f"])
        except (TypeError, ValueError) as exc:
            raise ShotError(f"camera[{idx}]['f'] must be an integer, got {k['f']!r}") from exc
        if prev_f is not None and f <= prev_f:
            raise ShotError(
                f"camera keys must have strictly increasing 'f': camera[{idx}]['f']={f} <= {prev_f}"
            )
        prev_f = f
        eye = _as_vec3(k["eye"], f"camera[{idx}]['eye']")
        target = _as_vec3(k["target"], f"camera[{idx}]['target']")
        try:
            fov = float(k["fov"])
            roll = float(k.get("roll", 0.0))
        except (TypeError, ValueError) as exc:
            raise ShotError(f"camera[{idx}] invalid fov/roll") from exc
        if not (1.0 <= fov <= 170.0):
            raise ShotError(f"camera[{idx}]['fov']={fov} out of range 1..170")
        ease = k.get("ease", "smooth")
        if ease not in VALID_EASES:
            raise ShotError(
                f"camera[{idx}]['ease']={ease!r} invalid; expected one of {sorted(VALID_EASES)}"
            )
        norm_keys.append(
            {"f": f, "eye": eye, "target": target, "fov": fov, "roll": roll, "ease": ease}
        )

    shake = data.get("shake", {})
    if shake is None:
        shake = {}
    if not isinstance(shake, dict):
        raise ShotError("'shake' must be an object with optional 'amp' and 'freq'")
    shake_norm = {
        "amp": float(shake.get("amp", 0.0)),
        "freq": float(shake.get("freq", 7.0)),
        # Optional amplitude envelope: [{"f": frame, "v": 0..1}, ...], linear between keys
        "env": sorted(
            ((int(k["f"]), float(k["v"])) for k in (shake.get("env") or [])), key=lambda kv: kv[0]
        ),
    }

    kicks_raw = data.get("kicks", []) or []
    if not isinstance(kicks_raw, list):
        raise ShotError("'kicks' must be a list")
    norm_kicks: list[dict[str, Any]] = []
    for kidx, kk in enumerate(kicks_raw):
        if not isinstance(kk, dict) or "f" not in kk or "amp" not in kk:
            raise ShotError(f"kicks[{kidx}] must be an object with 'f' and 'amp'")
        try:
            kf = int(kk["f"])
            kamp = float(kk["amp"])
            kframes = float(kk.get("frames", 10))
            kroll = float(kk.get("roll", 0.0))
            kpush = float(kk.get("push", 0.0))
        except (TypeError, ValueError) as exc:
            raise ShotError(f"kicks[{kidx}] invalid numeric field") from exc
        if not all(math.isfinite(x) for x in (kamp, kframes, kroll, kpush)):
            raise ShotError(f"kicks[{kidx}] contains non-finite value")
        if kframes <= 0.0:
            raise ShotError(f"kicks[{kidx}]['frames'] must be > 0")
        kdir_raw = kk.get("dir", [0.0, 1.0])
        if not isinstance(kdir_raw, (list, tuple)) or len(kdir_raw) != 2:
            raise ShotError(f"kicks[{kidx}]['dir'] must be a 2-element list [x, y]")
        try:
            kdir = [float(kdir_raw[0]), float(kdir_raw[1])]
        except (TypeError, ValueError) as exc:
            raise ShotError(f"kicks[{kidx}]['dir'] contains non-numeric value") from exc
        if not all(math.isfinite(x) for x in kdir):
            raise ShotError(f"kicks[{kidx}]['dir'] contains non-finite value")
        norm_kicks.append({
            "f": kf,
            "amp": kamp,
            "frames": int(kframes) if kframes.is_integer() else kframes,
            "dir": kdir,
            "roll": kroll,
            "push": kpush,
        })

    focus_raw = data.get("focus", [])
    if focus_raw is None:
        focus_raw = []
    if not isinstance(focus_raw, list):
        raise ShotError("'focus' must be a list of {f, dist, blur}")
    focus_norm: list[dict[str, float | int]] = []
    for idx, fk in enumerate(focus_raw):
        if not isinstance(fk, dict) or "f" not in fk:
            raise ShotError(f"focus[{idx}] must be an object with 'f'")
        focus_norm.append(
            {
                "f": int(fk["f"]),
                "dist": float(fk.get("dist", 3.0)),
                "blur": float(fk.get("blur", 0.0)),
            }
        )
    focus_norm.sort(key=lambda x: x["f"])

    layers = data["layers"]
    if not isinstance(layers, list) or len(layers) == 0:
        raise ShotError("'layers' must be a non-empty list")
    norm_layers: list[dict[str, Any]] = []
    has_sculta = False
    for idx, ly in enumerate(layers):
        if not isinstance(ly, dict):
            raise ShotError(f"layers[{idx}] must be an object")
        kinds = [k for k in ("sculta", "fx", "storm", "ghost") if k in ly]
        if len(kinds) != 1:
            raise ShotError(
                f"layers[{idx}] must specify exactly one of 'sculta', 'fx', 'ghost', or 'storm', got {ly!r}"
            )
        kind = kinds[0]
        if kind == "sculta":
            name = ly["sculta"]
            if name != "main":
                raise ShotError(f"layers[{idx}]: unknown sculta layer '{name}' (expected 'main')")
            has_sculta = True
            norm_layers.append({"sculta": "main"})
        elif kind == "ghost":
            norm_layers.append(_ghost_layer(ly, f"layers[{idx}]"))
        elif kind == "fx":
            eff = ly["fx"]
            if eff not in VALID_FX_EFFECTS:
                raise ShotError(
                    f"layers[{idx}]: unknown fx layer '{eff}'. Expected one of {sorted(VALID_FX_EFFECTS)}"
                )
            place = ly.get("place", "front")
            if place not in VALID_PLACES:
                raise ShotError(
                    f"layers[{idx}]: invalid place '{place}' (expected 'back' or 'front')"
                )
            params = ly.get("params")
            if not isinstance(params, str) or not params:
                raise ShotError(f"layers[{idx}]: fx layer '{eff}' missing 'params' file")
            pp = resolve_project_path(params, shot_dir)
            if check_files and not pp.is_file():
                raise ShotError(
                    f"layers[{idx}]: missing fx params file '{params}' (resolved: {pp})"
                )
            entry: dict[str, Any] = {"fx": eff, "params": str(params), "place": place}
            if ly.get("matte"):
                if not isinstance(ly["matte"], str):
                    raise ShotError(f"layers[{idx}]: 'matte' must be a string prefix")
                entry["matte"] = ly["matte"]
            for bound in ("from", "to"):
                if bound in ly and ly[bound] is not None:
                    val = ly[bound]
                    if isinstance(val, bool) or not isinstance(val, (int, float)) or not math.isfinite(val):
                        raise ShotError(f"layers[{idx}]: '{bound}' must be a finite number, got {val!r}")
                    entry[bound] = val
            if "from" in entry and "to" in entry and entry["to"] <= entry["from"]:
                raise ShotError(
                    f"layers[{idx}]: 'to' ({entry['to']}) must be > 'from' ({entry['from']})"
                )
            norm_layers.append(entry)
        else:  # storm
            sl = ly["storm"]
            if sl is True:
                sl = "back"
            if sl not in VALID_STORM_LAYERS:
                raise ShotError(
                    f"layers[{idx}]: unknown storm layer '{sl}'. Expected one of {sorted(VALID_STORM_LAYERS)}"
                )
            default_place = "back" if sl == "back" else "front"
            place = ly.get("place", default_place)
            if place not in VALID_PLACES:
                raise ShotError(
                    f"layers[{idx}]: invalid place '{place}' (expected 'back' or 'front')"
                )
            entry = {"storm": sl, "place": place}
            if ly.get("matte"):
                if not isinstance(ly["matte"], str):
                    raise ShotError(f"layers[{idx}]: 'matte' must be a string prefix")
                entry["matte"] = ly["matte"]
            norm_layers.append(entry)

    if not has_sculta:
        raise ShotError("layers must include {'sculta': 'main'}")

    grade_raw = data.get("grade", {})
    if grade_raw is None:
        grade_raw = {}
    if not isinstance(grade_raw, dict):
        raise ShotError("'grade' must be an object")
    grade = dict(DEFAULT_GRADE)
    grade["exposure"] = float(grade_raw.get("exposure", DEFAULT_GRADE["exposure"]))
    grade["lift"] = _as_vec3(grade_raw.get("lift", DEFAULT_GRADE["lift"]), "grade.lift")
    grade["tint"] = _as_vec3(grade_raw.get("tint", DEFAULT_GRADE["tint"]), "grade.tint")
    grade["bloom"] = float(grade_raw.get("bloom", DEFAULT_GRADE["bloom"]))
    grade["vignette"] = float(grade_raw.get("vignette", DEFAULT_GRADE["vignette"]))
    grade["light_wrap"] = float(grade_raw.get("light_wrap", DEFAULT_GRADE["light_wrap"]))
    grade["ca"] = float(grade_raw.get("ca", DEFAULT_GRADE["ca"]))
    grade["grain"] = float(grade_raw.get("grain", DEFAULT_GRADE["grain"]))

    chars_raw = data.get("characters", [])
    if chars_raw is None:
        chars_raw = []
    if not isinstance(chars_raw, list):
        raise ShotError("'characters' must be a list of character objects")
    norm_chars: list[dict[str, Any]] = []
    for idx, ch in enumerate(chars_raw):
        if not isinstance(ch, dict):
            raise ShotError(f"characters[{idx}] must be an object")
        cname = ch.get("name")
        if not isinstance(cname, str) or not cname:
            raise ShotError(f"characters[{idx}] missing required string 'name'")
        if check_files:
            find_character_module(cname)
        cat = _as_vec3(ch.get("at", [0.0, 0.0, 0.0]), f"characters[{idx}]['at']")
        try:
            crot_z = float(ch.get("rot_z", 0.0))
        except (TypeError, ValueError) as exc:
            raise ShotError(f"characters[{idx}] invalid rot_z") from exc
        if not math.isfinite(crot_z):
            raise ShotError(f"characters[{idx}] non-finite rot_z: {crot_z}")

        move_raw = ch.get("move", []) or []
        if not isinstance(move_raw, list):
            raise ShotError(f"characters[{idx}]['move'] must be a list")
        norm_move: list[dict[str, Any]] = []
        last_at, last_rz = list(cat), crot_z
        prev_mf: int | None = None
        for kidx, mk in enumerate(move_raw):
            if not isinstance(mk, dict) or "f" not in mk:
                raise ShotError(f"characters[{idx}]['move'][{kidx}] must be an object with 'f'")
            mf = int(mk["f"])
            if prev_mf is not None and mf <= prev_mf:
                raise ShotError(f"characters[{idx}]['move'] must have strictly increasing 'f': {mf} <= {prev_mf}")
            prev_mf = mf
            mat = _as_vec3(mk.get("at", last_at), f"characters[{idx}]['move'][{kidx}]['at']")
            mrz = float(mk.get("rot_z", last_rz))
            mease = mk.get("ease", "smooth")
            if mease not in VALID_EASES:
                raise ShotError(f"characters[{idx}]['move'][{kidx}]['ease']={mease!r} invalid")
            last_at, last_rz = list(mat), mrz
            norm_move.append({"f": mf, "at": mat, "rot_z": mrz, "ease": mease})

        pose_raw = ch.get("pose", []) or []
        if not isinstance(pose_raw, list):
            raise ShotError(f"characters[{idx}]['pose'] must be a list")
        norm_pose: list[dict[str, Any]] = []
        prev_pf_c: int | None = None
        for kidx, pk in enumerate(pose_raw):
            if not isinstance(pk, dict) or "f" not in pk:
                raise ShotError(f"characters[{idx}]['pose'][{kidx}] must be an object with 'f'")
            pf_c = int(pk["f"])
            if prev_pf_c is not None and pf_c <= prev_pf_c:
                raise ShotError(f"characters[{idx}]['pose'] must have strictly increasing 'f': {pf_c} <= {prev_pf_c}")
            prev_pf_c = pf_c
            pease = pk.get("ease", "smooth")
            if pease not in VALID_EASES:
                raise ShotError(f"characters[{idx}]['pose'][{kidx}]['ease']={pease!r} invalid")
            bones_raw = pk.get("bones", {}) or {}
            if not isinstance(bones_raw, dict):
                raise ShotError(f"characters[{idx}]['pose'][{kidx}]['bones'] must be an object")
            norm_bones = {
                str(bn): _as_vec3(bv, f"characters[{idx}]['pose'][{kidx}]['bones']['{bn}']")
                for bn, bv in bones_raw.items()
            }
            norm_pose.append({"f": pf_c, "ease": pease, "bones": norm_bones})

        face_raw = ch.get("face", []) or []
        if not isinstance(face_raw, list):
            raise ShotError(f"characters[{idx}]['face'] must be a list")
        norm_face: list[dict[str, Any]] = []
        prev_ff: int | None = None
        for kidx, fk in enumerate(face_raw):
            if not isinstance(fk, dict) or "f" not in fk:
                raise ShotError(f"characters[{idx}]['face'][{kidx}] must be an object with 'f'")
            ff = int(fk["f"])
            if prev_ff is not None and ff <= prev_ff:
                raise ShotError(f"characters[{idx}]['face'] must have strictly increasing 'f': {ff} <= {prev_ff}")
            prev_ff = ff
            fease = fk.get("ease", "smooth")
            if fease not in VALID_EASES:
                raise ShotError(f"characters[{idx}]['face'][{kidx}]['ease']={fease!r} invalid")
            entry_f: dict[str, Any] = {"f": ff, "ease": fease}
            for fn, fv in fk.items():
                if fn in ("f", "ease"):
                    continue
                fval = float(fv)
                if not math.isfinite(fval):
                    raise ShotError(f"characters[{idx}]['face'][{kidx}]['{fn}'] non-finite")
                entry_f[str(fn)] = fval
            norm_face.append(entry_f)

        blinks_raw = ch.get("blinks", []) or []
        if not isinstance(blinks_raw, list):
            raise ShotError(f"characters[{idx}]['blinks'] must be a list of frame numbers")
        norm_blinks = [int(b) for b in blinks_raw]

        speech_raw = ch.get("speech", []) or []
        if not isinstance(speech_raw, list):
            raise ShotError(f"characters[{idx}]['speech'] must be a list of cue ids")
        norm_speech = [str(cid) for cid in speech_raw]
        if norm_speech and check_files:
            ls_path = PROJECT_ROOT / "ep06" / "pipeline" / "lipsync.json"
            if ls_path.is_file():
                ls_data = json.loads(ls_path.read_text(encoding="utf-8"))
                for cid in norm_speech:
                    if cid not in ls_data:
                        raise ShotError(f"characters[{idx}]: unknown speech cue id '{cid}'")

        alive_raw = ch.get("alive", 1)
        if isinstance(alive_raw, list):
            norm_alive: Any = []
            for kidx, ak in enumerate(alive_raw):
                if not isinstance(ak, dict) or "f" not in ak or "v" not in ak:
                    raise ShotError(f"characters[{idx}]['alive'][{kidx}] must have 'f' and 'v'")
                norm_alive.append({"f": int(ak["f"]), "v": float(ak["v"]), "ease": str(ak.get("ease", "hold"))})
        else:
            norm_alive = float(alive_raw)

        cid_raw = ch.get("id", cname)
        if not isinstance(cid_raw, str) or not cid_raw.replace("_", "").isalnum():
            raise ShotError(f"characters[{idx}]['id'] must use letters, digits and _ only")
        if cid_raw in {c["id"] for c in norm_chars}:
            raise ShotError(f"characters[{idx}]: id '{cid_raw}' is used twice; give each copy its own 'id'")
        # Pose held for two frames inside these [from, to) ranges; placement and camera stay on ones
        norm_twos = [[int(a), int(b)] for a, b in (ch.get("twos") or [])]
        if os.environ.get("EP05_VARIANT") == "ones":
            norm_twos = []  # farm comparison run: every pose on ones
        if any(b <= a for a, b in norm_twos):
            raise ShotError(f"characters[{idx}]['twos'] ranges must be [from, to) with to > from")

        # Clips (layer order = list order)
        clips_raw = ch.get("clips", []) or []
        if not isinstance(clips_raw, list):
            raise ShotError(f"characters[{idx}]['clips'] must be a list")
        norm_clips: list[dict[str, Any]] = []
        for cidx, cl in enumerate(clips_raw):
            if not isinstance(cl, dict):
                raise ShotError(f"characters[{idx}]['clips'][{cidx}] must be an object")
            clip_name = cl.get("clip")
            if not isinstance(clip_name, str) or not clip_name:
                raise ShotError(f"characters[{idx}]['clips'][{cidx}] missing required string 'clip'")
            if check_files:
                cpath = PROJECT_ROOT / "ep06" / "clips" / f"{clip_name}.json"
                if not cpath.is_file():
                    raise ShotError(
                        f"characters[{idx}]['clips'][{cidx}]: missing clip file '{clip_name}' ({cpath})"
                    )
            try:
                c_at = float(cl.get("at", 0))
                c_speed = float(cl.get("speed", 1.0))
                c_from = float(cl.get("from", 0.0))
                c_loops_raw = cl.get("loops", 1)
                c_loops = float(c_loops_raw)
                c_weight = float(cl.get("weight", 1.0))
                c_bi = float(cl.get("blend_in", 4))
                c_bo = float(cl.get("blend_out", 4))
            except (TypeError, ValueError) as exc:
                raise ShotError(f"characters[{idx}]['clips'][{cidx}] invalid numeric field") from exc
            if not all(math.isfinite(x) for x in (c_at, c_speed, c_from, c_loops, c_weight, c_bi, c_bo)):
                raise ShotError(f"characters[{idx}]['clips'][{cidx}] contains non-finite value")
            if c_speed <= 0.0:
                raise ShotError(f"characters[{idx}]['clips'][{cidx}]: 'speed' must be > 0")
            if c_from < 0.0:
                raise ShotError(f"characters[{idx}]['clips'][{cidx}]: 'from' must be >= 0")
            if c_loops <= 0.0:
                raise ShotError(f"characters[{idx}]['clips'][{cidx}]: 'loops' must be > 0")
            if not (0.0 <= c_weight <= 1.0):
                raise ShotError(f"characters[{idx}]['clips'][{cidx}]: 'weight' must be in 0..1")
            if c_bi < 0.0 or c_bo < 0.0:
                raise ShotError(f"characters[{idx}]['clips'][{cidx}]: blend_in/blend_out must be >= 0")
            c_mirror = cl.get("mirror", False)
            if not isinstance(c_mirror, bool):
                raise ShotError(f"characters[{idx}]['clips'][{cidx}]: 'mirror' must be a boolean")
            c_bones = cl.get("bones", None)
            if c_bones is not None:
                if not isinstance(c_bones, list) or not all(isinstance(b, str) and b for b in c_bones):
                    raise ShotError(f"characters[{idx}]['clips'][{cidx}]: 'bones' must be null or a list of bone names")
                c_bones = list(c_bones)
            norm_clips.append({
                "clip": clip_name,
                "at": int(c_at) if c_at.is_integer() else c_at,
                "speed": c_speed,
                "from": c_from,
                "loops": int(c_loops) if c_loops.is_integer() else c_loops,
                "mirror": c_mirror,
                "weight": c_weight,
                "blend_in": int(c_bi) if c_bi.is_integer() else c_bi,
                "blend_out": int(c_bo) if c_bo.is_integer() else c_bo,
                "bones": c_bones,
            })

        # IK entries
        ik_raw = ch.get("ik", []) or []
        if not isinstance(ik_raw, list):
            raise ShotError(f"characters[{idx}]['ik'] must be a list")
        norm_ik: list[dict[str, Any]] = []
        for kidx, ik in enumerate(ik_raw):
            if not isinstance(ik, dict):
                raise ShotError(f"characters[{idx}]['ik'][{kidx}] must be an object")
            limb = ik.get("limb")
            if limb not in VALID_LIMBS:
                raise ShotError(
                    f"characters[{idx}]['ik'][{kidx}]: unknown limb '{limb}' (expected one of {sorted(VALID_LIMBS)})"
                )
            if "from" not in ik or "to" not in ik:
                raise ShotError(f"characters[{idx}]['ik'][{kidx}] requires 'from' and 'to'")
            try:
                ik_from = float(ik["from"])
                ik_to = float(ik["to"])
                ik_bi = float(ik.get("blend_in", 3))
                ik_bo = float(ik.get("blend_out", 3))
            except (TypeError, ValueError) as exc:
                raise ShotError(f"characters[{idx}]['ik'][{kidx}] invalid numeric field") from exc
            if not all(math.isfinite(x) for x in (ik_from, ik_to, ik_bi, ik_bo)):
                raise ShotError(f"characters[{idx}]['ik'][{kidx}] contains non-finite value")
            if ik_to <= ik_from:
                raise ShotError(f"characters[{idx}]['ik'][{kidx}]: 'to' must be > 'from'")
            if ik_bi < 0.0 or ik_bo < 0.0:
                raise ShotError(f"characters[{idx}]['ik'][{kidx}]: blend_in/blend_out must be >= 0")
            if "target" not in ik:
                raise ShotError(f"characters[{idx}]['ik'][{kidx}] missing required 'target'")
            tgt_raw = ik["target"]
            if tgt_raw == "lock":
                norm_tgt: Any = "lock"
            elif isinstance(tgt_raw, (list, tuple)):
                norm_tgt = _as_vec3(tgt_raw, f"characters[{idx}]['ik'][{kidx}]['target']")
            elif isinstance(tgt_raw, dict) and "keys" in tgt_raw:
                norm_tgt = {"keys": [[int(q[0]), float(q[1]), float(q[2]), float(q[3]), str(q[4]) if len(q) > 4 else "smooth"] for q in tgt_raw["keys"]], "local": bool(tgt_raw.get("local", True))}
            elif isinstance(tgt_raw, dict):
                tchar = tgt_raw.get("character")
                tbone = tgt_raw.get("bone")
                if not isinstance(tchar, str) or not tchar:
                    raise ShotError(f"characters[{idx}]['ik'][{kidx}]['target'] missing string 'character'")
                if not isinstance(tbone, str) or not tbone:
                    raise ShotError(f"characters[{idx}]['ik'][{kidx}]['target'] missing string 'bone'")
                toff = _as_vec3(
                    tgt_raw.get("offset", [0.0, 0.0, 0.0]),
                    f"characters[{idx}]['ik'][{kidx}]['target']['offset']",
                )
                norm_tgt = {"character": tchar, "bone": tbone, "offset": toff}
            else:
                raise ShotError(
                    f"characters[{idx}]['ik'][{kidx}]['target'] must be [x,y,z], 'lock', or {{character, bone, offset}}"
                )
            pole_raw = ik.get("pole", None)
            norm_pole = None if pole_raw is None else _as_vec3(pole_raw, f"characters[{idx}]['ik'][{kidx}]['pole']")
            default_flat = limb.startswith("leg_")
            ik_flat = ik.get("flat", default_flat)
            if not isinstance(ik_flat, bool):
                raise ShotError(f"characters[{idx}]['ik'][{kidx}]: 'flat' must be a boolean")
            norm_ik.append({
                "limb": limb,
                "from": int(ik_from) if ik_from.is_integer() else ik_from,
                "to": int(ik_to) if ik_to.is_integer() else ik_to,
                "target": norm_tgt,
                "blend_in": int(ik_bi) if ik_bi.is_integer() else ik_bi,
                "blend_out": int(ik_bo) if ik_bo.is_integer() else ik_bo,
                "pole": norm_pole,
                "flat": ik_flat,
            })

        try:
            c_ground = float(ch.get("ground", 0.0))
        except (TypeError, ValueError) as exc:
            raise ShotError(f"characters[{idx}]['ground'] must be numeric") from exc
        if not math.isfinite(c_ground):
            raise ShotError(f"characters[{idx}]['ground'] must be finite")

        freeze_raw = ch.get("freeze", []) or []
        if not isinstance(freeze_raw, list):
            raise ShotError(f"characters[{idx}]['freeze'] must be a list of [from, to) ranges")
        norm_freeze: list[list[int]] = []
        for fidx, rng in enumerate(freeze_raw):
            if not isinstance(rng, (list, tuple)) or len(rng) != 2:
                raise ShotError(f"characters[{idx}]['freeze'][{fidx}] must be [from, to)")
            fa, fb = int(rng[0]), int(rng[1])
            if fb <= fa:
                raise ShotError(f"characters[{idx}]['freeze'][{fidx}] ranges must be [from, to) with to > from")
            norm_freeze.append([fa, fb])

        c_natural = ch.get("natural", True)
        if not isinstance(c_natural, bool):
            raise ShotError(f"characters[{idx}]['natural'] must be a boolean")

        size_raw = ch.get("size", []) or []
        if not isinstance(size_raw, list):
            raise ShotError(f"characters[{idx}]['size'] must be a list")
        norm_size: list[dict[str, Any]] = []
        prev_sf: int | None = None
        for kidx, sk in enumerate(size_raw):
            if not isinstance(sk, dict) or "f" not in sk or "v" not in sk:
                raise ShotError(f"characters[{idx}]['size'][{kidx}] must be an object with 'f' and 'v'")
            try:
                sf = int(sk["f"])
                sv = float(sk["v"])
            except (TypeError, ValueError) as exc:
                raise ShotError(f"characters[{idx}]['size'][{kidx}] invalid 'f' or 'v'") from exc
            if prev_sf is not None and sf <= prev_sf:
                raise ShotError(f"characters[{idx}]['size'] must have strictly increasing 'f': {sf} <= {prev_sf}")
            prev_sf = sf
            if not math.isfinite(sv) or not (0.002 <= sv <= 40.0):
                raise ShotError(f"characters[{idx}]['size'][{kidx}]['v']={sv} out of range 0.002..40")
            sease = sk.get("ease", "smooth")
            if sease not in VALID_EASES:
                raise ShotError(f"characters[{idx}]['size'][{kidx}]['ease']={sease!r} invalid")
            norm_size.append({"f": sf, "v": sv, "ease": sease})

        if not isinstance(ch.get("ghost", False), bool):
            raise ShotError(f"characters[{idx}].ghost must be boolean")
        norm_chars.append({
            "ghost": ch.get("ghost", False),
            "name": cname,
            "id": cid_raw,
            "twos": norm_twos,
            "at": cat,
            "rot_z": crot_z,
            "move": norm_move,
            "pose": norm_pose,
            "face": norm_face,
            "blinks": norm_blinks,
            "speech": norm_speech,
            "alive": norm_alive,
            "clips": norm_clips,
            "ik": norm_ik,
            "ground": c_ground,
            "freeze": norm_freeze,
            "natural": c_natural,
            "size": norm_size,
        })

    char_by_id = {c["id"]: c for c in norm_chars}
    for ly in norm_layers:
        if "ghost" in ly:
            cid = ly["ghost"]
            if cid not in char_by_id:
                raise ShotError(f"unknown ghost character '{cid}'")
            if not char_by_id[cid]["ghost"]:
                raise ShotError(f"character '{cid}' is not a ghost")
    char_names_set = set(char_by_id.keys())
    for idx, ch in enumerate(norm_chars):
        for kidx, ik in enumerate(ch["ik"]):
            tgt = ik["target"]
            if isinstance(tgt, dict) and "keys" not in tgt:
                tcid = tgt["character"]
                if tcid not in char_by_id:
                    raise ShotError(
                        f"characters[{idx}]['ik'][{kidx}]['target']: unknown character '{tcid}'"
                    )
                tbone = tgt["bone"]
                valid_bones = _manifest_bones_for_char(char_by_id[tcid]["name"], check_files)
                if valid_bones is not None and tbone not in valid_bones:
                    raise ShotError(
                        f"characters[{idx}]['ik'][{kidx}]['target']: unknown bone '{tbone}' on character '{tcid}'"
                    )

    for idx, pr in enumerate(norm_props):
        att = pr.get("attach")
        if att is not None and att["character"] not in char_names_set:
            raise ShotError(
                f"props[{idx}]['attach']: character '{att['character']}' is not in shot 'characters'"
            )

    technique = data.get("technique", "")
    if technique is None:
        technique = ""
    if not isinstance(technique, str):
        raise ShotError("'technique' must be a string")
    why = data.get("why", "")
    if why is None:
        why = ""
    if not isinstance(why, str):
        raise ShotError("'why' must be a string")

    contacts_raw = data.get("contacts", []) or []
    if not isinstance(contacts_raw, list):
        raise ShotError("'contacts' must be a list")
    norm_contacts: list[dict[str, Any]] = []
    for cidx, ct in enumerate(contacts_raw):
        if not isinstance(ct, dict) or "f" not in ct or "a" not in ct or "b" not in ct:
            raise ShotError(f"contacts[{cidx}] must be an object with 'f', 'a', and 'b'")
        try:
            cf = float(ct["f"])
            cmax = float(ct.get("max", 0.03))
        except (TypeError, ValueError) as exc:
            raise ShotError(f"contacts[{cidx}] invalid numeric 'f' or 'max'") from exc
        if not math.isfinite(cf) or not math.isfinite(cmax) or cmax < 0.0:
            raise ShotError(f"contacts[{cidx}] 'f' or 'max' out of range")

        def _val_contact_ref(ref: Any, label: str, allow_point: bool) -> dict[str, Any]:
            if not isinstance(ref, dict):
                raise ShotError(f"{label} must be an object")
            if allow_point and "point" in ref:
                pt = _as_vec3(ref["point"], f"{label}['point']")
                return {"point": pt}
            rcid = ref.get("character")
            rbone = ref.get("bone")
            if not isinstance(rcid, str) or not rcid:
                raise ShotError(f"{label} missing string 'character'")
            if rcid not in char_by_id:
                raise ShotError(f"{label}: unknown character '{rcid}'")
            if not isinstance(rbone, str) or not rbone:
                raise ShotError(f"{label} missing string 'bone'")
            valid_bones = _manifest_bones_for_char(char_by_id[rcid]["name"], check_files)
            if valid_bones is not None and rbone not in valid_bones:
                raise ShotError(f"{label}: unknown bone '{rbone}' on character '{rcid}'")
            roff = _as_vec3(ref.get("offset", [0.0, 0.0, 0.0]), f"{label}['offset']")
            return {"character": rcid, "bone": rbone, "offset": roff}

        norm_a = _val_contact_ref(ct["a"], f"contacts[{cidx}]['a']", allow_point=False)
        norm_b = _val_contact_ref(ct["b"], f"contacts[{cidx}]['b']", allow_point=True)
        norm_contacts.append({
            "f": int(cf) if cf.is_integer() else cf,
            "a": norm_a,
            "b": norm_b,
            "max": cmax,
        })

    return {
        "shot": shot_num,
        "shot_dir": str(shot_dir),
        "sets": list(sets),
        "lights": list(lights),
        "extra": extra,
        "props": norm_props,
        **({"fx6": data["fx6"]} if data.get("fx6") else {}),
        "characters": norm_chars,
        "camera": norm_keys,
        "shake": shake_norm,
        "kicks": norm_kicks,
        "focus": focus_norm,
        "motion_blur": _validate_motion_blur(data.get("motion_blur")),
        "overlays": list(data.get("overlays") or []),  # checked by overlays.validate
        "dof": _validate_dof(data.get("dof")),
        "layers": norm_layers,
        "grade": grade,
        "technique": technique,
        "why": why,
        "contacts": norm_contacts,
    }


def load_shot(shot_or_path: int | str | Path, check_files: bool = True) -> dict[str, Any]:
    s = str(shot_or_path)
    if s.isdigit():
        path = SHOTS_DIR / f"{int(s):03d}" / "shot.json"
        if not path.exists():
            path = SHOTS_DIR / s / "shot.json"
    else:
        path = Path(shot_or_path)
        if not path.is_absolute():
            path = PROJECT_ROOT / path
    if not path.is_file():
        raise ShotError(f"missing shot file: {path}")
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        raise ShotError(f"invalid JSON in {path}: {exc}") from exc
    return validate_shot(data, path.parent, check_files=check_files)


def _hash1(n: int, seed: int) -> float:
    x = (n * 374761393 + seed * 668265263) & 0xFFFFFFFF
    x = ((x ^ (x >> 13)) * 1274126177) & 0xFFFFFFFF
    x = (x ^ (x >> 16)) & 0xFFFFFFFF
    return (x / 2147483647.5) - 1.0


def _smooth_noise1(t: float, seed: int) -> float:
    i = math.floor(t)
    f = t - i
    u = f * f * (3.0 - 2.0 * f)
    return _hash1(i, seed) * (1.0 - u) + _hash1(i + 1, seed) * u


def _interp_ease(ease: str, t: float) -> float:
    t = max(0.0, min(1.0, t))
    if ease == "linear":
        return t
    if ease == "smooth":
        return t * t * (3.0 - 2.0 * t)
    if ease == "hold":
        return 0.0
    if ease == "out":
        return 1.0 - (1.0 - t) ** 3
    if ease == "in":
        return t ** 3
    raise ShotError(f"unknown ease '{ease}'")


def _norm3(v: list[float]) -> list[float]:
    l = math.sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2])
    if l < 1e-12:
        return [0.0, 1.0, 0.0]
    return [v[0] / l, v[1] / l, v[2] / l]


def _cross3(a: list[float], b: list[float]) -> list[float]:
    return [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]


def cam_basis(cam: dict[str, Any]) -> tuple[list[float], list[float], list[float], float]:
    """Camera basis matching storm/src/main.rs and ep02fx/src/effects.rs exactly."""
    eye = cam["eye"]
    tgt = cam["target"]
    fwd = _norm3([tgt[0] - eye[0], tgt[1] - eye[1], tgt[2] - eye[2]])
    r0 = _norm3(_cross3(fwd, [0.0, 0.0, 1.0]))
    u0 = _cross3(r0, fwd)
    ang = math.radians(-float(cam["roll"]))
    sn, cs = math.sin(ang), math.cos(ang)
    right = [r0[i] * cs + u0[i] * sn for i in range(3)]
    up = [u0[i] * cs - r0[i] * sn for i in range(3)]
    th = math.tan(math.radians(float(cam["fov"])) * 0.5)
    return fwd, right, up, th


def project_point(
    cam: dict[str, Any], world_pt: tuple[float, float, float] | list[float], w: int, h: int
) -> tuple[float, float, float]:
    """Project a world-space point to pixel (sx, sy, depth_z) at w x h."""
    fwd, right, up, th = cam_basis(cam)
    eye = cam["eye"]
    d = [world_pt[0] - eye[0], world_pt[1] - eye[1], world_pt[2] - eye[2]]
    z = d[0] * fwd[0] + d[1] * fwd[1] + d[2] * fwd[2]
    asp = float(w) / float(h)
    dx = d[0] * right[0] + d[1] * right[1] + d[2] * right[2]
    dy = d[0] * up[0] + d[1] * up[1] + d[2] * up[2]
    sx = (dx / (z * th * asp) * 0.5 + 0.5) * float(w)
    sy = (0.5 - dy / (z * th) * 0.5) * float(h)
    return sx, sy, z


def camera_at(shot: dict[str, Any], frame: float, apply_shake: bool = True) -> dict[str, Any]:
    keys = shot["camera"]
    f = as_time(frame)
    if f <= keys[0]["f"]:
        k = keys[0]
        eye = list(k["eye"])
        tgt = list(k["target"])
        fov = float(k["fov"])
        roll = float(k["roll"])
    elif f >= keys[-1]["f"]:
        k = keys[-1]
        eye = list(k["eye"])
        tgt = list(k["target"])
        fov = float(k["fov"])
        roll = float(k["roll"])
    else:
        eye = tgt = None  # type: ignore[assignment]
        fov = roll = 0.0
        for i in range(len(keys) - 1):
            k0, k1 = keys[i], keys[i + 1]
            if k0["f"] <= f <= k1["f"]:
                if f == k0["f"]:
                    eye, tgt = list(k0["eye"]), list(k0["target"])
                    fov, roll = float(k0["fov"]), float(k0["roll"])
                elif f == k1["f"]:
                    eye, tgt = list(k1["eye"]), list(k1["target"])
                    fov, roll = float(k1["fov"]), float(k1["roll"])
                else:
                    t = (f - k0["f"]) / float(k1["f"] - k0["f"])
                    u = _interp_ease(k0["ease"], t)
                    eye = [k0["eye"][j] + (k1["eye"][j] - k0["eye"][j]) * u for j in range(3)]
                    tgt = [
                        k0["target"][j] + (k1["target"][j] - k0["target"][j]) * u
                        for j in range(3)
                    ]
                    fov = k0["fov"] + (k1["fov"] - k0["fov"]) * u
                    roll = k0["roll"] + (k1["roll"] - k0["roll"]) * u
                break
        assert eye is not None and tgt is not None

    cam = {"frame": f, "eye": eye, "target": tgt, "fov": fov, "roll": roll}
    if apply_shake:
        sh = shot.get("shake") or {}
        amp = float(sh.get("amp", 0.0))
        freq = float(sh.get("freq", 7.0))
        env = sh.get("env") or []
        if env:
            level = env[0][1] if f <= env[0][0] else env[-1][1]
            for (fa, va), (fb, vb) in zip(env, env[1:]):
                if fa <= f <= fb and fb > fa:
                    level = va + (vb - va) * (f - fa) / float(fb - fa)
                    break
            amp *= max(0.0, level)
        if amp > 0.0 and freq > 0.0:
            t_sec = f / 24.0
            nx = (
                0.65 * _smooth_noise1(t_sec * freq, 101)
                + 0.35 * _smooth_noise1(t_sec * freq * 2.13, 202)
            )
            ny = (
                0.65 * _smooth_noise1(t_sec * freq, 303)
                + 0.35 * _smooth_noise1(t_sec * freq * 2.07, 404)
            )
            _, right, up, _ = cam_basis(cam)
            cam["target"] = [
                tgt[j] + (right[j] * nx + up[j] * ny) * amp for j in range(3)
            ]
        kicks = shot.get("kicks") or []
        if kicks:
            fwd, right, up, _ = cam_basis(cam)
            eye_out = list(cam["eye"])
            tgt_out = list(cam["target"])
            roll_out = float(cam["roll"])
            for k in kicks:
                kf = float(k["f"])
                kframes = float(k["frames"])
                if kf <= f < kf + kframes:
                    u = (f - kf) / kframes
                    decay = (1.0 - u) ** 3
                    e = decay * math.cos(2.0 * math.pi * 2.2 * u)
                    dx, dy = float(k["dir"][0]), float(k["dir"][1])
                    dn = math.sqrt(dx * dx + dy * dy)
                    if dn > 1e-12:
                        dx, dy = dx / dn, dy / dn
                    else:
                        dx, dy = 0.0, 0.0
                    amp_k = float(k["amp"])
                    for j in range(3):
                        shift = (right[j] * dx + up[j] * dy) * amp_k * e
                        eye_out[j] += shift
                        tgt_out[j] += shift
                    roll_out += float(k["roll"]) * e
                    push = float(k["push"]) * decay
                    if push != 0.0:
                        for j in range(3):
                            eye_out[j] += fwd[j] * push
            cam["eye"] = eye_out
            cam["target"] = tgt_out
            cam["roll"] = roll_out
    return cam


def prop_visible_at(prop: dict[str, Any], frame: float) -> bool:
    """Return True if a prop is active on the given frame ('from' inclusive, 'to' exclusive)."""
    f = as_time(frame)
    pf = prop.get("from")
    pt = prop.get("to")
    if pf is not None and f < int(pf):
        return False
    if pt is not None and f >= int(pt):
        return False
    return True


def _key_pair(keys, frame):
    """Clamp outside the track and use the outgoing key's easing."""
    if frame <= keys[0]["f"]:
        return keys[0], keys[0], 0.0
    for a, b in zip(keys, keys[1:]):
        if frame < b["f"]:
            return a, b, _interp_ease(a.get("ease", "linear"), (frame-a["f"]) / (b["f"]-a["f"]))
    return keys[-1], keys[-1], 0.0


def ghost_alpha_at(layer, frame):
    if not isinstance(layer["alpha"], list):
        return float(layer["alpha"])
    a, b, u = _key_pair(layer["alpha"], frame)
    return a["v"] + (b["v"] - a["v"]) * u


def prop_rot_at(prop: dict[str, Any], frame: float) -> list[float] | None:
    """Unwrapped Euler angles for a normalized prop, including continuous spin."""
    keys = prop.get("keys") or []
    if "rot" in prop or any("rot" in k for k in keys):
        rot = prop.get("rot", [0.0, 0.0, 0.0])
        if keys:
            a, b, u = _key_pair(keys, frame)
            # Normalized keys are complete. Also accept sparse authored tracks.
            start = a.get("rot")
            if start is None:
                start = next((k["rot"] for k in reversed(keys)
                              if k["f"] <= a["f"] and "rot" in k), rot)
            rot = [x + (y - x) * u for x, y in zip(start, b.get("rot", start))]
    elif "spin" in prop:
        rot = [0.0, 0.0, prop_transform_at(prop, frame)[1]]
    else:
        return None
    dt = frame - prop.get("spin_from", 0)
    return [x + speed * dt for x, speed in zip(rot, prop.get("spin", (0, 0, 0)))]


def prop_transform_at(prop: dict[str, Any], frame: float) -> tuple[list[float], float, float]:
    """Return (at [x,y,z], rot_z deg, scale) for a prop entry at absolute frame."""
    base_at = list(prop.get("at", [0.0, 0.0, 0.0]))
    base_rz = float(prop.get("rot_z", 0.0))
    base_sc = float(prop.get("scale", 1.0))
    keys = prop.get("keys") or []
    if not keys:
        return base_at, base_rz, base_sc
    f = as_time(frame)
    if f <= keys[0]["f"]:
        k = keys[0]
        return list(k.get("at", base_at)), float(k.get("rot_z", base_rz)), float(k.get("scale", base_sc))
    if f >= keys[-1]["f"]:
        k = keys[-1]
        return list(k.get("at", base_at)), float(k.get("rot_z", base_rz)), float(k.get("scale", base_sc))
    for i in range(len(keys) - 1):
        k0, k1 = keys[i], keys[i + 1]
        if k0["f"] <= f <= k1["f"]:
            a0, a1 = k0.get("at", base_at), k1.get("at", base_at)
            r0, r1 = float(k0.get("rot_z", base_rz)), float(k1.get("rot_z", base_rz))
            s0, s1 = float(k0.get("scale", base_sc)), float(k1.get("scale", base_sc))
            if f == k0["f"]:
                return list(a0), r0, s0
            if f == k1["f"]:
                return list(a1), r1, s1
            t = (f - k0["f"]) / float(k1["f"] - k0["f"])
            u = _interp_ease(k0.get("ease", "linear"), t)
            at = [a0[j] + (a1[j] - a0[j]) * u for j in range(3)]
            rz = r0 + (r1 - r0) * u
            sc = s0 + (s1 - s0) * u
            return at, float(rz), float(sc)
    k = keys[-1]
    return list(k.get("at", base_at)), float(k.get("rot_z", base_rz)), float(k.get("scale", base_sc))


def focus_at(shot: dict[str, Any], frame: float) -> tuple[float, float]:
    fk = shot.get("focus") or []
    if not fk:
        return (3.0, 0.0)
    f = as_time(frame)
    if f <= fk[0]["f"]:
        return (float(fk[0]["dist"]), float(fk[0]["blur"]))
    if f >= fk[-1]["f"]:
        return (float(fk[-1]["dist"]), float(fk[-1]["blur"]))
    for i in range(len(fk) - 1):
        k0, k1 = fk[i], fk[i + 1]
        if k0["f"] <= f <= k1["f"]:
            t = (f - k0["f"]) / float(k1["f"] - k0["f"])
            u = t * t * (3.0 - 2.0 * t)
            dist = k0["dist"] + (k1["dist"] - k0["dist"]) * u
            blur = k0["blur"] + (k1["blur"] - k0["blur"]) * u
            return (float(dist), float(blur))
    return (float(fk[-1]["dist"]), float(fk[-1]["blur"]))


def load_shotlist(path: Path = SHOTLIST_PATH) -> list[dict[str, Any]]:
    if not path.is_file():
        raise ShotError(f"missing shotlist: {path}")
    return json.loads(path.read_text(encoding="utf-8"))


def shot_bounds(shot_num: int, path: Path = SHOTLIST_PATH) -> tuple[int, int]:
    for entry in load_shotlist(path):
        if int(entry["shot"]) == int(shot_num):
            return int(entry["start"]), int(entry["end"])
    raise ShotError(f"shot {shot_num} not found in {path}")
