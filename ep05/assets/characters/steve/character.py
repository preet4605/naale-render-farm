"""Episode 5 film character module for Steve (approved V6 body + head).

API expected by ep05/pipeline/characters.py:
  PREFIX: "sn"
  TEXTURES: list of static texture/mesh Paths staged into work_dir
  STAGE_FILES: list of per-call cached GLB Paths staged into work_dir
  build(controls: dict) -> str  (complete Sculta scene text with bones)
"""
from __future__ import annotations

import hashlib
import json
import os
import shutil
import sys
import tempfile
import time
import uuid
from functools import lru_cache
from pathlib import Path

HERE = Path(__file__).resolve().parent
BODY_SCULTA = HERE / "body" / "steve_body.sculta"
BODY_PARTS = HERE / "body" / "parts"

if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))
from steve_head import make_head  # noqa: E402

PREFIX = "sn"
WANTS_POSE = True

FACE_CONTROLS = (
    "jaw_open",
    "mouth_wide",
    "mouth_round",
    "lips_press",
    "smile",
    "sad",
    "blink",
    "blink_l",
    "blink_r",
    "squint",
    "brow_worry",
    "brow_angry",
    "brow_up",
)

# Static textures and hair GLB used by steve_body.sculta
TEXTURES = [
    BODY_PARTS / name
    for name in (
        "hair_locks.glb",
        "lock_col.png",
        "lock_nrm.png",
        "p4_iron_col.png",
        "p4_iron_nrm.png",
        "p4_iron_orm.png",
        "sn_fabric_v4_col.png",
        "sn_fabric_v4_nrm.png",
        "sn_fabric_v4_rough.png",
        "sn_hide_v4_col.png",
        "sn_hide_v4_nrm.png",
        "sn_hide_v4_rough.png",
        "sn_skin_v5_col.png",
        "sn_skin_v5_nrm.png",
        "sn_skin_v5_rough.png",
    )
]

# Dynamic per-frame head GLBs written to the system temp cache on each build()
DYNAMIC_HEAD_PARTS = (
    "sn_face",
    "sn_beard",
    "sn_brows",
    "sn_eye_l",
    "sn_eye_r",
    "sn_upper_teeth",
    "sn_lower_teeth",
    "sn_tongue",
    "sn_mouth_cavity",
)

CACHE_ROOT = Path(tempfile.gettempdir()) / "bb_steve_head_cache"
STAGE_FILES: list[Path] = []


def _clamp01(val: object, default: float = 0.0) -> float:
    try:
        x = float(val)  # type: ignore[arg-type]
    except (TypeError, ValueError):
        x = default
    return max(0.0, min(1.0, x))


@lru_cache(maxsize=2)
def _base_body_lines(shield: bool) -> str:
    """Read steve_body.sculta once, flatten 'parts/' to flat names, optionally drop shield."""
    raw = BODY_SCULTA.read_text(encoding="utf-8")
    out: list[str] = []
    for line in raw.splitlines():
        s = line.strip()
        if not shield and (s.startswith("p4_") or 'part="p4_' in s):
            continue
        # Dynamic v6_* lines will be emitted per-call with hashed GLB filenames
        if s.startswith("v6_") or 'part="v6_' in s:
            continue
        # Flatten parts/ references so flat staging in work_dir works
        out.append(line.replace('"parts/', '"'))
    return "\n".join(out) + "\n"


def _head_cache_key(face_ctrl: dict[str, float], pose: dict[str, list[float]]) -> str:
    payload = json.dumps(
        {
            "face": {k: round(face_ctrl[k], 4) for k in sorted(face_ctrl)},
            "pose": {
                "neck": [round(float(x), 2) for x in pose.get("neck", (0.0, 0.0, 0.0))],
                "head": [round(float(x), 2) for x in pose.get("head", (0.0, 0.0, 0.0))],
            },
        },
        separators=(",", ":"),
        sort_keys=True,
    )
    return hashlib.sha1(payload.encode("utf-8")).hexdigest()[:12]


def _prune_cache(keep_heads: int = 300, max_age_s: float = 600.0) -> None:
    """Keep the newest `keep_heads` heads; delete only sn_*.glb older than `max_age_s`."""
    try:
        now = time.time()
        groups: dict[str, tuple[float, list[Path]]] = {}
        for p in CACHE_ROOT.glob("sn_*.glb"):
            if not p.is_file():
                continue
            parts = p.name.split("_", 2)
            if len(parts) < 3:
                continue
            key = parts[1]
            mt = p.stat().st_mtime
            if key in groups:
                old_mt, plist = groups[key]
                plist.append(p)
                groups[key] = (max(old_mt, mt), plist)
            else:
                groups[key] = (mt, [p])
        if len(groups) <= keep_heads:
            return
        ordered = sorted(groups.items(), key=lambda kv: kv[1][0], reverse=True)
        for _key, (mt, plist) in ordered[keep_heads:]:
            if (now - mt) > max_age_s:
                for p in plist:
                    try:
                        p.unlink(missing_ok=True)
                    except OSError:
                        pass
    except OSError:
        pass


def _ensure_head_glbs(face_ctrl: dict[str, float], pose: dict[str, list[float]]) -> tuple[str, list[Path]]:
    """Generate (or reuse) hashed head GLBs in system temp cache, process-safe."""
    key = _head_cache_key(face_ctrl, pose)
    CACHE_ROOT.mkdir(parents=True, exist_ok=True)
    target_names = [f"sn_{key}_{part}.glb" for part in DYNAMIC_HEAD_PARTS]
    target_paths = [CACHE_ROOT / name for name in target_names]

    if all(p.is_file() and p.stat().st_size > 0 for p in target_paths):
        return key, target_paths

    # Build into a unique per-process temp folder, then atomically replace each GLB
    tmp_dir = CACHE_ROOT / f"_tmp_{os.getpid()}_{uuid.uuid4().hex[:8]}"
    tmp_dir.mkdir(parents=True, exist_ok=True)
    try:
        make_head(tmp_dir, face_ctrl, pose=pose)
        for part in DYNAMIC_HEAD_PARTS:
            src = tmp_dir / f"{part}.glb"
            dst = CACHE_ROOT / f"sn_{key}_{part}.glb"
            if not dst.is_file() or dst.stat().st_size == 0:
                os.replace(src, dst)
    finally:
        shutil.rmtree(tmp_dir, ignore_errors=True)

    _prune_cache()
    return key, target_paths


def build(controls: dict) -> str:
    global STAGE_FILES
    ctrl = controls or {}
    shield = _clamp01(ctrl.get("shield", 1.0), 1.0) >= 0.5

    face_ctrl: dict[str, float] = {}
    for k in FACE_CONTROLS:
        if k in ctrl:
            face_ctrl[k] = _clamp01(ctrl[k])
    if "lips_press" not in face_ctrl:
        face_ctrl["lips_press"] = 0.15

    raw_pose = ctrl.get("_pose") or {}
    pose = {
        "neck": [round(float(x), 2) for x in raw_pose.get("neck", (0.0, 0.0, 0.0))],
        "head": [round(float(x), 2) for x in raw_pose.get("head", (0.0, 0.0, 0.0))],
    }

    key, stage_paths = _ensure_head_glbs(face_ctrl, pose)
    STAGE_FILES = stage_paths

    t = _base_body_lines(shield)
    parts_spec = [
        ("face", f"sn_{key}_sn_face.glb", ' | smooth(angle=76) | mat("v6skin")'),
        ("hair", "hair_locks.glb", ' | mat("v6lock")'),
        ("beard", f"sn_{key}_sn_beard.glb", ' | mat("v6lock")'),
        ("brows", f"sn_{key}_sn_brows.glb", ' | mat("v6lock")'),
    ] + [
        (x, f"sn_{key}_sn_{x}.glb", "")
        for x in ("eye_l", "eye_r", "upper_teeth", "lower_teeth", "tongue", "mouth_cavity")
    ]
    for name, fname, mat in parts_spec:
        t += (
            f'v6_{name} = load("{fname}",yup=false) | move(0,-.006,-.040){mat}\n'
            f'skin(part="v6_{name}",bones=["sn_b_head"],max_influences=1,skinning="dqs")\n'
        )
    return t
