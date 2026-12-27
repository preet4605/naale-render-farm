#!/usr/bin/env python3
"""Build all 15 Episode 3 fight movement clips in ep03/clips/."""
from __future__ import annotations

import json
import sys
from pathlib import Path
from typing import Any

PROJECT_ROOT = Path(__file__).resolve().parents[2]
PIPELINE_DIR = PROJECT_ROOT / "ep03" / "pipeline"
CLIPS_DIR = PROJECT_ROOT / "ep03" / "clips"

if str(PIPELINE_DIR) not in sys.path:
    sys.path.insert(0, str(PIPELINE_DIR))

import motion  # noqa: E402

# Kang base hands-behind-back pose (from ep03/assets/kang/NOTES.md)
KANG_HANDS_BACK_L: dict[str, list[float]] = {
    "upperarm_l": [26.0, 0.0, 0.0],
    "forearm_l": [4.0, -77.0, 0.0],
    "hand_l": [0.0, -14.0, 0.0],
    "index_l": [0.0, -26.0, 0.0],
    "index2_l": [0.0, -48.0, 0.0],
    "middle_l": [0.0, -26.0, 0.0],
    "middle2_l": [0.0, -48.0, 0.0],
    "ring_l": [0.0, -26.0, 0.0],
    "ring2_l": [0.0, -48.0, 0.0],
    "little_l": [0.0, -26.0, 0.0],
    "little2_l": [0.0, -48.0, 0.0],
}

KANG_HANDS_BACK_R: dict[str, list[float]] = {
    "upperarm_r": [26.0, 0.0, 0.0],
    "forearm_r": [0.0, 64.0, 0.0],
    "hand_r": [0.0, 21.0, 0.0],
}

KANG_PALM_R: dict[str, list[float]] = {
    "upperarm_r": [-90.0, 12.0, 0.0],
    "forearm_r": [-7.0, -3.0, 0.0],
    "hand_r": [0.0, -90.0, -90.0],
    "index_r": [-9.0, -8.0, 0.0],
    "middle_r": [-3.0, -8.0, 0.0],
    "ring_r": [3.0, -8.0, 0.0],
    "little_r": [9.0, -8.0, 0.0],
}

KANG_RELAX_FINGERS_R: dict[str, list[float]] = {
    "index_r": [0.0, 0.0, 0.0],
    "middle_r": [0.0, 0.0, 0.0],
    "ring_r": [0.0, 0.0, 0.0],
    "little_r": [0.0, 0.0, 0.0],
}


def merge(*dicts: dict[str, Any]) -> dict[str, Any]:
    out: dict[str, Any] = {}
    for d in dicts:
        for k, v in d.items():
            out[k] = [float(x) for x in v] if isinstance(v, (list, tuple)) else v
    return out


def r3(v: list[float] | tuple[float, float, float]) -> list[float]:
    return [round(float(x), 4) for x in v]


def key(
    f: int,
    pelvis_pos: list[float],
    bones: dict[str, list[float]],
    ease: str = "smooth",
) -> dict[str, Any]:
    return {
        "f": int(f),
        "ease": ease,
        "pelvis_pos": r3(pelvis_pos),
        "bones": {b: r3(val) for b, val in bones.items()},
    }


def _snap_pelvis_to_ground(clip: dict[str, Any]) -> None:
    """Adjust each key's pelvis_pos[2] so active contact feet sit on rest_ankle_h (before IK)."""
    char_ref = clip["ref"]
    manifest = motion.load_manifest(char_ref)
    rest_z = float(manifest["bones"]["foot_l"]["at"][2])
    contacts = clip.get("contacts") or []
    if not contacts:
        return

    # Save into cache temporarily without contacts to evaluate raw FK
    name = clip["name"]
    for k in clip["keys"]:
        kf = int(k["f"])
        active_feet = []
        for c in contacts:
            if int(c["from"]) <= kf <= int(c["to"]):
                limb = c["limb"]
                if limb == "leg_l":
                    active_feet.append("foot_l")
                elif limb == "leg_r":
                    active_feet.append("foot_r")
        if not active_feet:
            continue

        # Compute FK at this exact key pose
        tmp_clip = {
            "name": name,
            "length": clip["length"],
            "loop": clip.get("loop", False),
            "ref": char_ref,
            "keys": [{
                "f": 0,
                "ease": "linear",
                "pelvis_pos": k["pelvis_pos"],
                "bones": k["bones"],
            }],
            "contacts": [],
            "lag": {"hand_l": 0, "hand_r": 0, "head": 0},
        }
        char = {
            "id": char_ref,
            "name": char_ref,
            "at": [0.0, 0.0, 0.0],
            "rot_z": 0.0,
            "clips": [{"clip": name, "start": 0, "end": 1, "speed": 1.0, "mirror": False, "blend_in": 0, "blend_out": 0}],
            "ik": [], "pose": [], "move": [], "freeze": [], "twos": [],
        }
        shot = {"shot": 0, "characters": [char]}
        motion._CLIP_CACHE[name] = tmp_clip
        try:
            st = motion.pose_at(shot, char, 0)
        finally:
            motion._CLIP_CACHE.pop(name, None)

        zs = [float(st["world"][fb]["at"][2]) for fb in active_feet]
        avg_z = sum(zs) / len(zs)
        dz = rest_z - avg_z
        k["pelvis_pos"][2] = round(float(k["pelvis_pos"][2]) + dz, 4)


def build_duel_elbow() -> dict[str, Any]:
    # Guard stance: left foot forward, right back, knees bent
    guard = {
        "pelvis": [4.0, 0.0, 6.0],
        "spine": [6.0, 0.0, 4.0],
        "chest": [6.0, 0.0, 8.0],
        "neck": [2.0, 0.0, -4.0],
        "head": [6.0, -2.0, -14.0],
        "thigh_l": [-24.0, 4.0, -4.0],
        "shin_l": [30.0, 0.0, 0.0],
        "foot_l": [-10.0, 0.0, 0.0],
        "thigh_r": [16.0, -4.0, 4.0],
        "shin_r": [22.0, 0.0, 0.0],
        "foot_r": [-28.0, 0.0, 0.0],
        "upperarm_l": [-46.0, 14.0, 0.0],
        "forearm_l": [-104.0, -18.0, 0.0],
        "hand_l": [-8.0, 0.0, 0.0],
        "upperarm_r": [-38.0, -16.0, 0.0],
        "forearm_r": [-108.0, 18.0, 0.0],
        "hand_r": [-6.0, 0.0, 0.0],
    }
    windup = {
        "pelvis": [5.0, -2.0, 25.0],
        "spine": [5.0, -2.0, 5.0],
        "chest": [4.0, -3.0, 5.0],
        "neck": [3.0, 0.0, -10.0],
        "head": [7.0, 2.0, -20.0],
        "thigh_l": [-28.0, 5.0, -6.0],
        "shin_l": [34.0, 0.0, 0.0],
        "foot_l": [-11.0, 0.0, 0.0],
        "thigh_r": [20.0, -5.0, 6.0],
        "shin_r": [28.0, 0.0, 0.0],
        "foot_r": [-20.0, 0.0, 0.0],
        "upperarm_l": [-56.0, 18.0, 0.0],
        "forearm_l": [-88.0, -14.0, 0.0],
        "hand_l": [-10.0, 0.0, 0.0],
        "upperarm_r": [16.0, -76.0, 0.0],
        "forearm_r": [-130.0, 14.0, 0.0],
        "hand_r": [-12.0, 0.0, 0.0],
    }
    # Hips lead: pelvis turns first at f8 while arm is still coiled
    hip_lead = merge(windup, {
        "pelvis": [6.0, 2.0, -8.0],
        "spine": [8.0, 0.0, 8.0],
        "chest": [8.0, 0.0, 14.0],
        "head": [8.0, 0.0, -14.0],
        "upperarm_r": [-28.0, -42.0, 0.0],
        "forearm_r": [-124.0, 18.0, 0.0],
        "thigh_l": [-26.0, 4.0, -4.0],
        "shin_l": [32.0, 0.0, 0.0],
        "thigh_r": [22.0, -4.0, 4.0],
        "shin_r": [24.0, 0.0, 0.0],
    })
    contact = {
        "pelvis": [8.0, 3.0, -30.0],
        "spine": [10.0, 2.0, -8.0],
        "chest": [10.0, 2.0, -7.0],
        "neck": [2.0, 0.0, 16.0],
        "head": [4.0, -3.0, 24.0],
        "thigh_l": [-24.0, 4.0, -2.0],
        "shin_l": [28.0, 0.0, 0.0],
        "foot_l": [-12.0, 0.0, 0.0],
        "thigh_r": [28.0, -4.0, 6.0],
        "shin_r": [20.0, 0.0, 0.0],
        "foot_r": [28.0, 0.0, 0.0],  # back heel lifted
        "upperarm_l": [-12.0, 28.0, 0.0],
        "forearm_l": [-112.0, -16.0, 0.0],
        "hand_l": [-10.0, 0.0, 0.0],
        "upperarm_r": [-94.0, 26.0, 0.0],
        "forearm_r": [-118.0, 44.0, -10.0],
        "hand_r": [-10.0, 0.0, 0.0],
    }
    recoil_over = merge(contact, {
        "pelvis": [6.0, 2.0, -20.0],
        "spine": [8.0, 1.0, -4.0],
        "chest": [8.0, 0.0, -4.0],
        "head": [5.0, -2.0, 22.0],
        "upperarm_r": [-72.0, 14.0, 0.0],
        "forearm_r": [-104.0, 30.0, -6.0],
        "upperarm_l": [-28.0, 22.0, 0.0],
        "forearm_l": [-108.0, -14.0, 0.0],
    })
    recoil = merge(recoil_over, {
        "pelvis": [6.0, 1.0, -16.0],
        "spine": [7.0, 0.0, -5.0],
        "chest": [7.0, 0.0, -4.0],
        "head": [5.0, -2.0, 20.0],
        "thigh_l": [-26.0, 4.0, -2.0],
        "shin_l": [30.0, 0.0, 0.0],
        "thigh_r": [22.0, -4.0, 4.0],
        "shin_r": [22.0, 0.0, 0.0],
        "foot_r": [16.0, 0.0, 0.0],
        "upperarm_r": [-68.0, 10.0, 0.0],
        "forearm_r": [-100.0, 26.0, -4.0],
    })
    clip = {
        "name": "duel_elbow",
        "length": 16,
        "loop": False,
        "ref": "scott",
        "keys": [
            key(0, [0.0, 0.0, -0.09], guard, "smooth"),
            key(6, [0.01, 0.04, -0.10], windup, "in"),
            key(8, [0.0, -0.02, -0.095], hip_lead, "smooth"),
            key(10, [-0.01, -0.10, -0.085], contact, "hold"),
            key(13, [-0.01, -0.10, -0.085], contact, "smooth"),
            key(14, [-0.005, -0.05, -0.09], recoil_over, "smooth"),
            key(16, [0.0, -0.04, -0.09], recoil, "smooth"),
        ],
        "contacts": [{"limb": "leg_l", "from": 0, "to": 16}],
        "lag": {"hand_l": 0, "hand_r": 0, "head": 0},
        "notes": "Scott right horizontal elbow strike. Hit f10, freeze f10-13. Left foot planted throughout.",
    }
    _snap_pelvis_to_ground(clip)
    return clip


def build_duel_knee(elbow_end_bones: dict[str, list[float]]) -> dict[str, Any]:
    start = elbow_end_bones
    grab = {
        "pelvis": [10.0, 0.0, -6.0],
        "spine": [16.0, 0.0, 4.0],
        "chest": [14.0, 0.0, 4.0],
        "neck": [-4.0, 0.0, 0.0],
        "head": [-14.0, 0.0, -4.0],
        "thigh_l": [-28.0, 3.0, -2.0],
        "shin_l": [38.0, 0.0, 0.0],
        "foot_l": [-12.0, 0.0, 0.0],
        "thigh_r": [22.0, -4.0, 4.0],
        "shin_r": [42.0, 0.0, 0.0],
        "foot_r": [26.0, 0.0, 0.0],
        "upperarm_l": [-82.0, -10.0, 0.0],
        "forearm_l": [-42.0, 12.0, 0.0],
        "hand_l": [-12.0, 0.0, 0.0],
        "upperarm_r": [-86.0, 10.0, 0.0],
        "forearm_r": [-38.0, -12.0, 0.0],
        "hand_r": [-12.0, 0.0, 0.0],
    }
    # Mid-drive hip snap at f8
    hip_drive = merge(grab, {
        "pelvis": [-6.0, -2.0, -2.0],
        "spine": [-6.0, 0.0, 0.0],
        "chest": [-4.0, 0.0, 0.0],
        "head": [10.0, 0.0, 0.0],
        "thigh_l": [-14.0, 2.0, 0.0],
        "shin_l": [20.0, 0.0, 0.0],
        "foot_l": [12.0, 0.0, 0.0],
        "thigh_r": [-48.0, -4.0, 2.0],
        "shin_r": [95.0, 0.0, 0.0],
        "foot_r": [38.0, 0.0, 0.0],
        "upperarm_l": [-26.0, 10.0, 0.0],
        "forearm_l": [-76.0, 0.0, 0.0],
        "upperarm_r": [-22.0, -12.0, 0.0],
        "forearm_r": [-82.0, 0.0, 0.0],
    })
    contact = {
        "pelvis": [-14.0, -3.0, 4.0],
        "spine": [-18.0, 0.0, -4.0],
        "chest": [-10.0, 0.0, -6.0],
        "neck": [6.0, 0.0, 2.0],
        "head": [18.0, 0.0, 6.0],
        "thigh_l": [8.0, 2.0, 0.0],
        "shin_l": [8.0, 0.0, 0.0],
        "foot_l": [24.0, 0.0, 0.0],  # up on toes
        "thigh_r": [-105.0, -3.0, 2.0],
        "shin_r": [110.0, 0.0, 0.0],
        "foot_r": [46.0, 0.0, 0.0],
        "upperarm_l": [26.0, 14.0, 0.0],
        "forearm_l": [-96.0, -12.0, 0.0],
        "hand_l": [-10.0, 0.0, 0.0],
        "upperarm_r": [32.0, -16.0, 0.0],
        "forearm_r": [-92.0, 12.0, 0.0],
        "hand_r": [-10.0, 0.0, 0.0],
    }
    set_down = {
        "pelvis": [4.0, 0.0, -6.0],
        "spine": [6.0, 0.0, 2.0],
        "chest": [6.0, 0.0, 6.0],
        "neck": [2.0, 0.0, -2.0],
        "head": [6.0, 0.0, -6.0],
        "thigh_l": [18.0, 3.0, -2.0],
        "shin_l": [24.0, 0.0, 0.0],
        "foot_l": [-16.0, 0.0, 0.0],
        "thigh_r": [-28.0, -4.0, 4.0],
        "shin_r": [32.0, 0.0, 0.0],
        "foot_r": [-10.0, 0.0, 0.0],
        "upperarm_l": [-42.0, 14.0, 0.0],
        "forearm_l": [-98.0, -14.0, 0.0],
        "hand_l": [-8.0, 0.0, 0.0],
        "upperarm_r": [-32.0, -14.0, 0.0],
        "forearm_r": [-100.0, 14.0, 0.0],
        "hand_r": [-8.0, 0.0, 0.0],
    }
    clip = {
        "name": "duel_knee",
        "length": 16,
        "loop": False,
        "ref": "scott",
        "keys": [
            key(0, [0.0, -0.04, -0.09], start, "smooth"),
            key(5, [0.0, -0.02, -0.14], grab, "in"),
            key(8, [0.0, -0.11, -0.06], hip_drive, "in"),
            key(10, [0.0, -0.18, -0.02], contact, "hold"),
            key(13, [0.0, -0.18, -0.02], contact, "smooth"),
            key(14, [0.0, -0.10, -0.06], merge(contact, {"pelvis": [-4.0, -1.5, 2.0], "spine": [-6.0, 0.0, -2.0], "thigh_r": [-72.0, -3.5, 3.0], "shin_r": [82.0, 0.0, 0.0]}), "smooth"),
            key(16, [0.0, -0.05, -0.10], set_down, "smooth"),
        ],
        "contacts": [{"limb": "leg_l", "from": 0, "to": 13}],
        "lag": {"hand_l": 0, "hand_r": 0, "head": 0},
        "notes": "Scott flying-hip right knee strike from clinch grab. Hit f10, hold f10-13, sets right foot forward at f16.",
    }
    _snap_pelvis_to_ground(clip)
    return clip


def build_duel_haymaker(knee_end_bones: dict[str, list[float]]) -> dict[str, Any]:
    start = knee_end_bones
    windup = {
        "pelvis": [6.0, -3.0, 40.0],
        "spine": [-4.0, -4.0, 10.0],
        "chest": [-6.0, -5.0, 10.0],
        "neck": [4.0, 0.0, -20.0],
        "head": [8.0, 4.0, -36.0],
        "thigh_l": [-28.0, 5.0, -4.0],
        "shin_l": [30.0, 0.0, 0.0],
        "foot_l": [-6.0, 0.0, 0.0],
        "thigh_r": [24.0, -6.0, 6.0],
        "shin_r": [36.0, 0.0, 0.0],
        "foot_r": [-26.0, 0.0, 0.0],
        "upperarm_l": [-74.0, 12.0, 0.0],
        "forearm_l": [-52.0, -10.0, 0.0],
        "hand_l": [-8.0, 0.0, 0.0],
        "upperarm_r": [50.0, -60.0, 0.0],
        "forearm_r": [-70.0, 10.0, 0.0],
        "hand_r": [-10.0, 0.0, 0.0],
    }
    # f11: hips have turned hard, right arm still dragging behind!
    hip_snap = merge(windup, {
        "pelvis": [8.0, 2.0, -10.0],
        "spine": [4.0, 0.0, 12.0],
        "chest": [6.0, 2.0, 24.0],
        "neck": [2.0, 0.0, -10.0],
        "head": [6.0, 0.0, -12.0],
        "thigh_l": [-32.0, 4.0, -2.0],
        "shin_l": [38.0, 0.0, 0.0],
        "foot_l": [-10.0, 0.0, 0.0],
        "thigh_r": [26.0, -5.0, 4.0],
        "shin_r": [24.0, 0.0, 0.0],
        "foot_r": [14.0, 0.0, 0.0],
        "upperarm_l": [-20.0, 28.0, 0.0],
        "forearm_l": [-96.0, -12.0, 0.0],
        "upperarm_r": [-8.0, -56.0, 0.0],
        "forearm_r": [-52.0, 8.0, 0.0],
    })
    # f13: contact — arm nearly straight at head height, full hip/chest commitment
    contact = {
        "pelvis": [10.0, 4.0, -34.0],
        "spine": [10.0, 3.0, -11.0],
        "chest": [10.0, 4.0, -10.0],
        "neck": [2.0, 0.0, 18.0],
        "head": [4.0, -4.0, 32.0],
        "thigh_l": [-30.0, 4.0, 0.0],
        "shin_l": [36.0, 0.0, 0.0],
        "foot_l": [-12.0, 0.0, 0.0],
        "thigh_r": [32.0, -4.0, 6.0],
        "shin_r": [14.0, 0.0, 0.0],
        "foot_r": [32.0, 0.0, 0.0],
        "upperarm_l": [22.0, 22.0, 0.0],
        "forearm_l": [-112.0, -10.0, 0.0],
        "hand_l": [-10.0, 0.0, 0.0],
        "upperarm_r": [-112.0, 12.0, 0.0],
        "forearm_r": [-6.0, 0.0, 0.0],
        "hand_r": [-6.0, 0.0, 0.0],
    }
    tremble = merge(contact, {
        "chest": [11.0, 4.0, -9.0],
        "upperarm_r": [-113.0, 12.0, 0.0],
        "forearm_r": [-5.0, 0.0, 0.0],
        "head": [5.0, -4.0, 31.0],
    })
    push_end = merge(contact, {
        "pelvis": [11.0, 4.0, -30.0],
        "spine": [12.0, 3.0, -10.0],
        "chest": [12.0, 3.0, -8.0],
        "head": [6.0, -3.0, 28.0],
        "thigh_l": [-32.0, 4.0, 0.0],
        "shin_l": [40.0, 0.0, 0.0],
        "thigh_r": [34.0, -4.0, 6.0],
        "shin_r": [16.0, 0.0, 0.0],
        "upperarm_r": [-96.0, 16.0, 0.0],
        "forearm_r": [-24.0, 8.0, 0.0],
    })
    clip = {
        "name": "duel_haymaker",
        "length": 22,
        "loop": False,
        "ref": "scott",
        "keys": [
            key(0, [0.0, -0.05, -0.10], start, "smooth"),
            key(1, [0.0, -0.035, -0.101], merge(start, {"pelvis": [4.2, -0.4, 4.0], "chest": [4.5, -0.6, 6.5], "thigh_l": [0.0, 3.5, -2.5], "shin_l": [28.0, 0.0, 0.0], "upperarm_r": [-21.0, -20.0, 0.0], "forearm_r": [-95.0, 13.0, 0.0]}), "smooth"),
            key(2, [0.005, -0.02, -0.102], merge(start, {"pelvis": [4.5, -0.8, 6.0], "chest": [3.0, -1.2, 7.0], "thigh_l": [-14.0, 4.0, -3.5], "shin_l": [30.0, 0.0, 0.0], "upperarm_r": [-10.0, -26.0, 0.0], "forearm_r": [-90.0, 12.0, 0.0]}), "smooth"),
            key(4, [0.01, 0.0, -0.105], merge(start, {"pelvis": [5.0, -1.5, 16.0], "chest": [0.0, -2.5, 8.0], "thigh_l": [-28.0, 4.0, -3.0], "shin_l": [31.0, 0.0, 0.0], "upperarm_r": [12.0, -38.0, 0.0], "forearm_r": [-80.0, 10.0, 0.0]}), "smooth"),
            key(8, [0.02, 0.06, -0.11], windup, "in"),
            key(11, [0.0, -0.04, -0.10], hip_snap, "smooth"),
            key(13, [-0.02, -0.14, -0.095], contact, "linear"),
            key(14, [-0.02, -0.14, -0.095], tremble, "linear"),
            key(15, [-0.02, -0.14, -0.095], contact, "linear"),
            key(16, [-0.02, -0.14, -0.095], tremble, "linear"),
            key(17, [-0.02, -0.14, -0.095], contact, "smooth"),
            key(22, [-0.02, -0.10, -0.10], push_end, "smooth"),
        ],
        "contacts": [{"limb": "leg_l", "from": 0, "to": 22}],
        "lag": {"hand_l": 0, "hand_r": 0, "head": 0},
        "notes": "Scott huge right haymaker. Huge wind-up f8, hips lead f11, hit f13, trembling hold f13-17, pressing finish f22.",
    }
    _snap_pelvis_to_ground(clip)
    return clip


def build_hit_skid() -> dict[str, Any]:
    impact0 = {
        "pelvis": [8.0, 0.0, 8.0],
        "spine": [35.0, 0.0, 6.0],
        "chest": [22.0, 0.0, 8.0],
        "neck": [8.0, 0.0, -4.0],
        "head": [20.0, 0.0, -8.0],
        "thigh_l": [-28.0, 4.0, -4.0],
        "shin_l": [38.0, 0.0, 0.0],
        "foot_l": [-10.0, 0.0, 0.0],
        "thigh_r": [14.0, -4.0, 4.0],
        "shin_r": [30.0, 0.0, 0.0],
        "foot_r": [-14.0, 0.0, 0.0],
        "upperarm_l": [-64.0, 22.0, 0.0],
        "forearm_l": [-42.0, 0.0, 0.0],
        "hand_l": [-12.0, 0.0, 0.0],
        "upperarm_r": [-70.0, -24.0, 0.0],
        "forearm_r": [-38.0, 0.0, 0.0],
        "hand_r": [-12.0, 0.0, 0.0],
    }
    impact_fold = merge(impact0, {
        "spine": [38.0, 0.0, 10.0],
        "chest": [26.0, 0.0, 14.0],
        "head": [22.0, 0.0, -14.0],
        "upperarm_l": [-78.0, 18.0, 0.0],
        "upperarm_r": [-82.0, -20.0, 0.0],
        "thigh_l": [-32.0, 4.0, -4.0],
        "shin_l": [44.0, 0.0, 0.0],
    })
    skid = {
        "pelvis": [14.0, 4.0, 22.0],
        "spine": [26.0, 6.0, 18.0],
        "chest": [14.0, 4.0, 16.0],
        "neck": [-6.0, 0.0, -14.0],
        "head": [-14.0, -4.0, -26.0],
        "thigh_l": [-52.0, 10.0, -6.0],
        "shin_l": [68.0, 0.0, 0.0],
        "foot_l": [-16.0, 0.0, 0.0],
        "thigh_r": [36.0, -12.0, 8.0],
        "shin_r": [22.0, 0.0, 0.0],
        "foot_r": [-34.0, 0.0, 0.0],
        "upperarm_l": [-28.0, 32.0, 0.0],
        "forearm_l": [-20.0, 0.0, 0.0],
        "hand_l": [-8.0, 0.0, 0.0],
        "upperarm_r": [-18.0, -68.0, 0.0],
        "forearm_r": [-36.0, 0.0, 0.0],
        "hand_r": [-10.0, 0.0, 0.0],
    }
    skid_hold = merge(skid, {
        "spine": [24.0, 5.0, 16.0],
        "chest": [12.0, 4.0, 14.0],
        "thigh_l": [-48.0, 9.0, -6.0],
        "shin_l": [64.0, 0.0, 0.0],
        "upperarm_r": [-22.0, -64.0, 0.0],
        "head": [-12.0, -3.0, -24.0],
    })
    settle = {
        "pelvis": [8.0, 2.0, 12.0],
        "spine": [12.0, 2.0, 8.0],
        "chest": [8.0, 0.0, 6.0],
        "neck": [-2.0, 0.0, -8.0],
        "head": [-4.0, 0.0, -12.0],
        "thigh_l": [-34.0, 6.0, -4.0],
        "shin_l": [42.0, 0.0, 0.0],
        "foot_l": [-10.0, 0.0, 0.0],
        "thigh_r": [20.0, -8.0, 6.0],
        "shin_r": [24.0, 0.0, 0.0],
        "foot_r": [-24.0, 0.0, 0.0],
        "upperarm_l": [-30.0, 18.0, 0.0],
        "forearm_l": [-58.0, 0.0, 0.0],
        "hand_l": [-8.0, 0.0, 0.0],
        "upperarm_r": [-26.0, -28.0, 0.0],
        "forearm_r": [-64.0, 0.0, 0.0],
        "hand_r": [-8.0, 0.0, 0.0],
    }
    rest = merge(settle, {
        "pelvis": [6.0, 1.0, 10.0],
        "spine": [10.0, 0.0, 4.0],
        "chest": [6.0, 0.0, 4.0],
        "neck": [0.0, 0.0, -6.0],
        "head": [2.0, 0.0, -10.0],
        "upperarm_l": [-36.0, 16.0, 0.0],
        "forearm_l": [-74.0, 0.0, 0.0],
        "upperarm_r": [-32.0, -20.0, 0.0],
        "forearm_r": [-82.0, 0.0, 0.0],
    })
    return {
        "name": "hit_skid",
        "length": 34,
        "loop": False,
        "ref": "scott",
        "keys": [
            key(0, [0.0, 0.10, -0.11], impact0, "out"),
            key(2, [0.0, 0.14, -0.13], impact_fold, "out"),
            key(7, [0.02, 0.08, -0.26], skid, "smooth"),
            key(14, [0.02, 0.06, -0.25], skid_hold, "smooth"),
            key(20, [0.01, 0.04, -0.23], skid, "smooth"),
            key(28, [0.0, 0.02, -0.13], settle, "smooth"),
            key(34, [0.0, 0.0, -0.12], rest, "smooth"),
        ],
        "contacts": [],
        "lag": {"hand_l": 0, "hand_r": 0, "head": 1},
        "notes": "Scott knocked back and skidding on both boots. NO IK lock on contacts because root slides in shot: leg_l ground contact f3-34, leg_r ground contact f3-34. Left fingers graze ground f7-20, head lifts last f28-34.",
    }


def build_breath_fist() -> dict[str, Any]:
    base = {
        "pelvis": [2.0, 0.0, 18.0],
        "spine": [6.0, 0.0, 8.0],
        "chest": [8.0, 0.0, 10.0],
        "neck": [4.0, 0.0, -6.0],
        "head": [16.0, 0.0, -10.0],
        "thigh_l": [-12.0, 3.0, -2.0],
        "shin_l": [16.0, 0.0, 0.0],
        "foot_l": [-6.0, 0.0, 0.0],
        "thigh_r": [8.0, -3.0, 2.0],
        "shin_r": [14.0, 0.0, 0.0],
        "foot_r": [-14.0, 0.0, 0.0],
        "upperarm_l": [-8.0, 10.0, 0.0],
        "forearm_l": [-24.0, 0.0, 0.0],
        "hand_l": [-6.0, 0.0, 0.0],
        "upperarm_r": [-12.0, -10.0, 0.0],
        "forearm_r": [-28.0, 0.0, 0.0],
        "hand_r": [-6.0, 0.0, 0.0],
    }
    inhale = merge(base, {
        "spine": [2.0, 0.0, 8.0],
        "chest": [0.0, 0.0, 10.0],
        "head": [14.0, 0.0, -8.0],
        "upperarm_l": [-10.0, 12.0, 0.0],
        "upperarm_r": [-14.0, -12.0, 0.0],
    })
    look_daughter = merge(inhale, {
        "spine": [4.0, 0.0, 10.0],
        "chest": [4.0, 0.0, 12.0],
        "neck": [0.0, 0.0, 8.0],
        "head": [-8.0, 3.0, 27.0],  # net right ~35, up 8
    })
    exhale = merge(look_daughter, {
        "spine": [8.0, 0.0, 8.0],
        "chest": [10.0, 0.0, 10.0],
        "upperarm_r": [-24.0, -12.0, 0.0],
        "forearm_r": [-42.0, 0.0, 0.0],
    })
    fist_front = merge(base, {
        "spine": [7.0, 0.0, 4.0],
        "chest": [8.0, 0.0, 4.0],
        "neck": [4.0, 0.0, -2.0],
        "head": [14.0, 0.0, -6.0],
        "upperarm_r": [-38.0, -8.0, 0.0],
        "forearm_r": [-85.0, 16.0, 22.0],
        "hand_r": [-12.0, 0.0, 48.0],
        "upperarm_l": [-12.0, 12.0, 0.0],
        "forearm_l": [-34.0, 0.0, 0.0],
    })
    fist_settle = merge(fist_front, {
        "chest": [6.0, 0.0, 4.0],
        "head": [12.0, 0.0, -4.0],
        "forearm_r": [-88.0, 14.0, 26.0],
        "hand_r": [-14.0, 0.0, 56.0],
    })
    clip = {
        "name": "breath_fist",
        "length": 30,
        "loop": False,
        "ref": "scott",
        "keys": [
            key(0, [0.0, 0.0, -0.05], base, "smooth"),
            key(10, [0.0, -0.005, -0.04], inhale, "smooth"),
            key(16, [0.0, -0.005, -0.045], look_daughter, "smooth"),
            key(18, [0.0, 0.0, -0.052], exhale, "smooth"),
            key(20, [0.0, 0.0, -0.052], merge(exhale, {"neck": [2.0, 0.0, -2.0], "head": [14.0, 0.0, -6.0]}), "smooth"),
            key(24, [0.0, 0.0, -0.05], fist_front, "smooth"),
            key(30, [0.0, 0.0, -0.048], fist_settle, "smooth"),
        ],
        "contacts": [
            {"limb": "leg_l", "from": 0, "to": 30},
            {"limb": "leg_r", "from": 0, "to": 30},
        ],
        "lag": {"hand_l": 1, "hand_r": 1, "head": 0},
        "notes": "Close-up breathing beat. Chest rises f0-10, sinks f10-18. Sees daughter f12-16 (head right 35, up 8). Head returns f20, right forearm rises to elbow 85 and wrist turns f18-24. Fingers closed (no finger bones on scott).",
    }
    _snap_pelvis_to_ground(clip)
    return clip


def build_run() -> dict[str, Any]:
    # 16f looping heroic run. Left contact f0-2, air f3-5, right contact f8-10, air f11-13
    # (Using 4f contact windows centered on down poses: leg_l f14..16/0..2, leg_r f6..10)
    def mirror_bones(b: dict[str, list[float]]) -> dict[str, list[float]]:
        out = {}
        for k, v in b.items():
            nk = k[:-2] + "_r" if k.endswith("_l") else k[:-2] + "_l" if k.endswith("_r") else k
            out[nk] = [v[0], -v[1], -v[2]]
        return out

    # f0: left foot contact down
    p0 = {
        "pelvis": [10.0, 0.0, -8.0],
        "spine": [10.0, -2.0, 8.0],
        "chest": [8.0, 0.0, 14.0],
        "neck": [-6.0, 0.0, -6.0],
        "head": [-8.0, 0.0, -12.0],
        "thigh_l": [-28.0, 2.0, 0.0],
        "shin_l": [22.0, 0.0, 0.0],
        "foot_l": [0.0, 0.0, 0.0],
        "thigh_r": [34.0, -2.0, 0.0],
        "shin_r": [68.0, 0.0, 0.0],
        "foot_r": [32.0, 0.0, 0.0],
        "upperarm_l": [42.0, 6.0, 0.0],
        "forearm_l": [-95.0, 0.0, 0.0],
        "hand_l": [-6.0, 0.0, 0.0],
        "upperarm_r": [-52.0, -6.0, 0.0],
        "forearm_r": [-95.0, 0.0, 0.0],
        "hand_r": [-6.0, 0.0, 0.0],
    }
    # f2: push-off left leg
    p2 = {
        "pelvis": [11.0, 2.0, -4.0],
        "spine": [10.0, -2.0, 4.0],
        "chest": [8.0, 0.0, 8.0],
        "neck": [-6.0, 0.0, -4.0],
        "head": [-8.0, 0.0, -8.0],
        "thigh_l": [12.0, 2.0, 0.0],
        "shin_l": [20.0, 0.0, 0.0],
        "foot_l": [12.0, 0.0, 0.0],
        "thigh_r": [-38.0, -2.0, 0.0],
        "shin_r": [74.0, 0.0, 0.0],
        "foot_r": [22.0, 0.0, 0.0],
        "upperarm_l": [18.0, 6.0, 0.0],
        "forearm_l": [-95.0, 0.0, 0.0],
        "upperarm_r": [-24.0, -6.0, 0.0],
        "forearm_r": [-95.0, 0.0, 0.0],
    }
    # f4: mid-air flight (both feet off ground f3-5)
    p4 = {
        "pelvis": [12.0, 2.0, 4.0],
        "spine": [10.0, -2.0, -4.0],
        "chest": [8.0, 0.0, -8.0],
        "neck": [-6.0, 0.0, 4.0],
        "head": [-8.0, 0.0, 8.0],
        "thigh_l": [38.0, 2.0, 0.0],
        "shin_l": [56.0, 0.0, 0.0],
        "foot_l": [40.0, 0.0, 0.0],
        "thigh_r": [-52.0, -2.0, 0.0],
        "shin_r": [46.0, 0.0, 0.0],
        "foot_r": [14.0, 0.0, 0.0],
        "upperarm_l": [-34.0, 6.0, 0.0],
        "forearm_l": [-95.0, 0.0, 0.0],
        "upperarm_r": [30.0, -6.0, 0.0],
        "forearm_r": [-95.0, 0.0, 0.0],
    }
    # f6: right foot about to strike / down
    p6 = {
        "pelvis": [10.0, 2.0, 7.0],
        "spine": [10.0, 0.0, -7.0],
        "chest": [8.0, 0.0, -12.0],
        "neck": [-6.0, 0.0, 6.0],
        "head": [-8.0, 0.0, 10.0],
        "thigh_l": [44.0, 2.0, 0.0],
        "shin_l": [68.0, 0.0, 0.0],
        "foot_l": [34.0, 0.0, 0.0],
        "thigh_r": [-42.0, -2.0, 0.0],
        "shin_r": [28.0, 0.0, 0.0],
        "foot_r": [0.0, 0.0, 0.0],
        "upperarm_l": [-50.0, 6.0, 0.0],
        "forearm_l": [-95.0, 0.0, 0.0],
        "upperarm_r": [44.0, -6.0, 0.0],
        "forearm_r": [-95.0, 0.0, 0.0],
    }

    p8 = mirror_bones(p0)
    p10 = mirror_bones(p2)
    p12 = mirror_bones(p4)
    p14 = mirror_bones(p6)

    p1 = {
        "pelvis": [10.5, 1.0, -6.0],
        "spine": [10.0, -2.0, 6.0],
        "chest": [8.0, 0.0, 11.0],
        "neck": [-6.0, 0.0, -5.0],
        "head": [-8.0, 0.0, -10.0],
        "thigh_l": [-8.0, 2.0, 0.0],
        "shin_l": [21.0, 0.0, 0.0],
        "foot_l": [6.0, 0.0, 0.0],
        "thigh_r": [-2.0, -2.0, 0.0],
        "shin_r": [71.0, 0.0, 0.0],
        "foot_r": [27.0, 0.0, 0.0],
        "upperarm_l": [30.0, 6.0, 0.0],
        "forearm_l": [-95.0, 0.0, 0.0],
        "hand_l": [-6.0, 0.0, 0.0],
        "upperarm_r": [-38.0, -6.0, 0.0],
        "forearm_r": [-95.0, 0.0, 0.0],
        "hand_r": [-6.0, 0.0, 0.0],
    }
    p9 = mirror_bones(p1)

    clip = {
        "name": "run",
        "length": 16,
        "loop": True,
        "ref": "scott",
        "keys": [
            key(0, [0.0, 0.0, -0.06], p0, "smooth"),
            key(1, [0.0, 0.0, -0.04], p1, "smooth"),
            key(2, [0.0, 0.0, -0.03], p2, "smooth"),
            key(4, [0.0, 0.0, 0.07], p4, "smooth"),
            key(6, [0.0, 0.0, 0.0], p6, "smooth"),
            key(8, [0.0, 0.0, -0.06], p8, "smooth"),
            key(9, [0.0, 0.0, -0.04], p9, "smooth"),
            key(10, [0.0, 0.0, -0.03], p10, "smooth"),
            key(12, [0.0, 0.0, 0.07], p12, "smooth"),
            key(14, [0.0, 0.0, 0.0], p14, "smooth"),
        ],
        "contacts": [
            {"limb": "leg_l", "from": 0, "to": 2},
            {"limb": "leg_r", "from": 8, "to": 10},
        ],
        "lag": {"hand_l": 0, "hand_r": 0, "head": 0},
        "notes": "16f looping heroic run. Forward lean 18 deg, opposite arm swing at 95 deg elbows, air frames f3-5 and f11-13.",
    }
    _snap_pelvis_to_ground(clip)
    return clip


def build_launch_leap() -> dict[str, Any]:
    step = {
        "pelvis": [10.0, 0.0, -6.0],
        "spine": [10.0, 0.0, 6.0],
        "chest": [8.0, 0.0, 10.0],
        "head": [-8.0, 0.0, -10.0],
        "thigh_l": [-28.0, 2.0, 0.0],
        "shin_l": [24.0, 0.0, 0.0],
        "foot_l": [0.0, 0.0, 0.0],
        "thigh_r": [32.0, -2.0, 0.0],
        "shin_r": [68.0, 0.0, 0.0],
        "foot_r": [30.0, 0.0, 0.0],
        "upperarm_l": [38.0, 8.0, 0.0],
        "forearm_l": [-92.0, 0.0, 0.0],
        "upperarm_r": [-48.0, -8.0, 0.0],
        "forearm_r": [-92.0, 0.0, 0.0],
    }
    load = {
        "pelvis": [18.0, -2.0, 10.0],
        "spine": [20.0, 0.0, 10.0],
        "chest": [16.0, 0.0, 16.0],
        "neck": [-8.0, 0.0, -8.0],
        "head": [-20.0, 0.0, -14.0],
        "thigh_l": [-58.0, 4.0, -4.0],
        "shin_l": [84.0, 0.0, 0.0],
        "foot_l": [-24.0, 0.0, 0.0],
        "thigh_r": [18.0, -4.0, 4.0],
        "shin_r": [74.0, 0.0, 0.0],
        "foot_r": [24.0, 0.0, 0.0],
        "upperarm_l": [42.0, 18.0, 0.0],
        "forearm_l": [-48.0, 0.0, 0.0],
        "upperarm_r": [52.0, -22.0, 0.0],
        "forearm_r": [-42.0, 0.0, 0.0],
    }
    push = {
        "pelvis": [-6.0, 2.0, -8.0],
        "spine": [-6.0, 0.0, -6.0],
        "chest": [-4.0, 0.0, -8.0],
        "head": [6.0, 0.0, 6.0],
        "thigh_l": [12.0, 2.0, 0.0],
        "shin_l": [8.0, 0.0, 0.0],
        "foot_l": [42.0, 0.0, 0.0],
        "thigh_r": [-82.0, -4.0, 4.0],
        "shin_r": [96.0, 0.0, 0.0],
        "foot_r": [36.0, 0.0, 0.0],
        "upperarm_l": [-82.0, 18.0, 0.0],
        "forearm_l": [-54.0, 0.0, 0.0],
        "upperarm_r": [-96.0, -18.0, 0.0],
        "forearm_r": [-62.0, 0.0, 0.0],
    }
    air_mid = {
        "pelvis": [-4.0, 8.0, 16.0],
        "spine": [-12.0, 4.0, 12.0],
        "chest": [-10.0, 4.0, 22.0],
        "head": [12.0, -4.0, -24.0],
        "thigh_l": [28.0, 6.0, -4.0],
        "shin_l": [32.0, 0.0, 0.0],
        "foot_l": [38.0, 0.0, 0.0],
        "thigh_r": [-62.0, -8.0, 6.0],
        "shin_r": [86.0, 0.0, 0.0],
        "foot_r": [42.0, 0.0, 0.0],
        "upperarm_l": [-86.0, 16.0, 0.0],
        "forearm_l": [-34.0, 0.0, 0.0],
        "upperarm_r": [28.0, -56.0, 0.0],
        "forearm_r": [-108.0, 12.0, 0.0],
    }
    air_coil = {
        "pelvis": [0.0, 15.0, 26.0],
        "spine": [-20.0, 6.0, 16.0],
        "chest": [-12.0, 6.0, 28.0],
        "neck": [8.0, -4.0, -16.0],
        "head": [18.0, -6.0, -34.0],
        "thigh_l": [36.0, 6.0, -4.0],
        "shin_l": [35.0, 0.0, 0.0],
        "foot_l": [44.0, 0.0, 0.0],
        "thigh_r": [-74.0, -8.0, 6.0],
        "shin_r": [90.0, 0.0, 0.0],
        "foot_r": [48.0, 0.0, 0.0],
        "upperarm_l": [-90.0, 10.0, 0.0],
        "forearm_l": [-24.0, -12.0, 0.0],
        "upperarm_r": [42.0, -58.0, 0.0],
        "forearm_r": [-118.0, 14.0, 0.0],
        "hand_r": [-10.0, 0.0, 0.0],
    }
    clip = {
        "name": "launch_leap",
        "length": 26,
        "loop": False,
        "ref": "scott",
        "keys": [
            key(0, [0.0, 0.0, -0.06], step, "smooth"),
            key(2, [0.0, 0.02, -0.14], merge(step, {"pelvis": [14.0, -1.0, 8.0], "spine": [15.0, 0.0, 8.0], "thigh_l": [-43.0, 3.0, -2.0], "shin_l": [54.0, 0.0, 0.0], "foot_l": [-12.0, 0.0, 0.0], "upperarm_l": [40.0, 12.0, 0.0], "upperarm_r": [2.0, -14.0, 0.0]}), "smooth"),
            key(4, [0.0, 0.04, -0.22], merge(load, {"upperarm_l": [30.0, 18.0, 0.0], "upperarm_r": [36.0, -22.0, 0.0]}), "linear"),
            key(6, [0.0, -0.02, -0.08], merge(load, {"pelvis": [2.0, 0.0, -2.0], "spine": [2.0, 0.0, -2.0], "chest": [2.0, 0.0, -2.0], "thigh_l": [-12.0, 2.0, 0.0], "shin_l": [34.0, 0.0, 0.0], "foot_l": [20.0, 0.0, 0.0], "thigh_r": [-48.0, -4.0, 4.0], "shin_r": [88.0, 0.0, 0.0], "upperarm_l": [-26.0, 18.0, 0.0], "upperarm_r": [-30.0, -20.0, 0.0]}), "linear"),
            key(8, [0.0, -0.06, 0.02], push, "smooth"),
            key(13, [0.0, 0.0, 0.14], air_mid, "smooth"),
            key(20, [0.0, 0.0, 0.18], merge(air_coil, {"chest": [-10.0, 6.0, 24.0]}), "smooth"),
            key(26, [0.0, 0.0, 0.16], air_coil, "smooth"),
        ],
        "contacts": [{"limb": "leg_l", "from": 0, "to": 7}],
        "lag": {"hand_l": 0, "hand_r": 0, "head": 0},
        "notes": "Scott launch off Kamala's shoulder. Left foot load f0-7, full push f7, slow-mo airborne coil f12-26.",
    }
    _snap_pelvis_to_ground(clip)
    return clip


def build_fly_punch(launch_end_bones: dict[str, list[float]]) -> dict[str, Any]:
    start = launch_end_bones
    coil_max = merge(start, {
        "pelvis": [-2.0, 14.0, 30.0],
        "spine": [-20.0, 6.0, 8.0],
        "chest": [-12.0, 6.0, 10.0],
        "head": [20.0, -6.0, -34.0],
        "upperarm_r": [36.0, -48.0, 0.0],
        "forearm_r": [-116.0, 12.0, 0.0],
        "upperarm_l": [-96.0, 14.0, 0.0],
        "forearm_l": [-20.0, -10.0, 0.0],
    })
    # f7: SPEAR — diagonal forward, right fist straight at shoulder height, chest total -50, pelvis -30
    spear = {
        "pelvis": [22.0, 4.0, -30.0],
        "spine": [16.0, 2.0, -10.0],
        "chest": [10.0, 2.0, -10.0],
        "neck": [-10.0, 0.0, 18.0],
        "head": [-18.0, -4.0, 32.0],
        "thigh_l": [24.0, 4.0, -4.0],
        "shin_l": [38.0, 0.0, 0.0],
        "foot_l": [42.0, 0.0, 0.0],
        "thigh_r": [38.0, -6.0, 6.0],
        "shin_r": [10.0, 0.0, 0.0],
        "foot_r": [46.0, 0.0, 0.0],
        "upperarm_l": [42.0, 18.0, 0.0],
        "forearm_l": [-102.0, -10.0, 0.0],
        "hand_l": [-8.0, 0.0, 0.0],
        "upperarm_r": [-134.0, 10.0, 0.0],
        "forearm_r": [-4.0, 0.0, 0.0],
        "hand_r": [-4.0, 0.0, 0.0],
    }
    # f15-30: rebound ~25 deg back, legs swing forward, surprise float
    rebound = merge(spear, {
        "pelvis": [10.0, 0.0, -18.0],
        "spine": [4.0, 0.0, -6.0],
        "chest": [4.0, 0.0, -6.0],
        "neck": [0.0, 0.0, 12.0],
        "head": [2.0, 0.0, 18.0],
        "thigh_l": [-34.0, 4.0, -4.0],
        "shin_l": [46.0, 0.0, 0.0],
        "foot_l": [28.0, 0.0, 0.0],
        "thigh_r": [-18.0, -6.0, 4.0],
        "shin_r": [32.0, 0.0, 0.0],
        "foot_r": [34.0, 0.0, 0.0],
        "upperarm_r": [-94.0, 16.0, 0.0],
        "forearm_r": [-24.0, 6.0, 0.0],
        "upperarm_l": [12.0, 24.0, 0.0],
        "forearm_l": [-78.0, -8.0, 0.0],
    })
    float_end = merge(rebound, {
        "pelvis": [6.0, -2.0, -14.0],
        "spine": [2.0, 0.0, -8.0],
        "chest": [2.0, 0.0, -24.0],
        "head": [4.0, 2.0, 22.0],
        "thigh_l": [-42.0, 4.0, -4.0],
        "shin_l": [56.0, 0.0, 0.0],
        "thigh_r": [-26.0, -5.0, 4.0],
        "shin_r": [40.0, 0.0, 0.0],
        "upperarm_r": [-90.0, 18.0, 0.0],
        "forearm_r": [-18.0, 6.0, 0.0],
    })
    return {
        "name": "fly_punch",
        "length": 30,
        "loop": False,
        "ref": "scott",
        "keys": [
            key(0, [0.0, 0.0, 0.16], start, "smooth"),
            key(3, [0.0, 0.05, 0.18], coil_max, "smooth"),
            key(7, [0.0, -0.14, 0.10], spear, "hold"),
            key(12, [0.0, -0.14, 0.10], spear, "smooth"),
            key(20, [0.0, 0.06, 0.08], rebound, "smooth"),
            key(30, [0.0, 0.10, 0.04], float_end, "smooth"),
        ],
        "contacts": [],
        "lag": {"hand_l": 0, "hand_r": 0, "head": 0},
        "notes": "Scott airborne visor punch. Last coil f0-3, 3f spear strike f4-7, total freeze f7-12, recoil float f13-30.",
    }


def build_split_reach(fly_end_bones: dict[str, list[float]]) -> dict[str, Any]:
    start = fly_end_bones
    jerk_a = merge(start, {
        "pelvis": [2.0, 0.0, -10.0],
        "spine": [-20.0, 2.0, -6.0],
        "chest": [-10.0, 2.0, -14.0],
        "neck": [-8.0, 0.0, 4.0],
        "head": [-16.0, 0.0, 12.0],
        "upperarm_r": [-92.0, 18.0, 0.0],
        "forearm_r": [-14.0, 4.0, 0.0],
        "upperarm_l": [8.0, 28.0, 0.0],
        "forearm_l": [-64.0, 0.0, 0.0],
    })
    jerk_b = merge(jerk_a, {
        "spine": [-17.0, -2.0, -4.0],
        "upperarm_r": [-89.0, 21.0, 0.0],
        "forearm_r": [-17.0, 4.0, 0.0],
        "head": [-19.0, 0.0, 10.0],
    })
    tear = {
        "pelvis": [8.0, 10.0, -6.0],
        "spine": [-8.0, 22.0, 8.0],
        "chest": [-6.0, 14.0, 10.0],
        "neck": [2.0, -8.0, -8.0],
        "head": [4.0, -14.0, -12.0],
        "thigh_l": [-34.0, 14.0, -6.0],
        "shin_l": [42.0, 0.0, 0.0],
        "foot_l": [12.0, 0.0, 0.0],
        "thigh_r": [-12.0, -18.0, 8.0],
        "shin_r": [36.0, 0.0, 0.0],
        "foot_r": [16.0, 0.0, 0.0],
        "upperarm_l": [-28.0, 82.0, 0.0],
        "forearm_l": [-24.0, 0.0, 0.0],
        "hand_l": [-8.0, 0.0, 0.0],
        "upperarm_r": [-42.0, -80.0, 0.0],
        "forearm_r": [-22.0, 0.0, 0.0],
        "hand_r": [-8.0, 0.0, 0.0],
    }
    land_crouch = {
        "pelvis": [14.0, 0.0, 18.0],
        "spine": [18.0, 2.0, 10.0],
        "chest": [10.0, 0.0, 12.0],
        "neck": [-6.0, 0.0, -8.0],
        "head": [4.0, 0.0, -16.0],
        "thigh_l": [-44.0, 8.0, -4.0],
        "shin_l": [56.0, 0.0, 0.0],
        "foot_l": [-14.0, 0.0, 0.0],
        "thigh_r": [-32.0, -8.0, 4.0],
        "shin_r": [46.0, 0.0, 0.0],
        "foot_r": [-14.0, 0.0, 0.0],
        "upperarm_l": [-32.0, 22.0, 0.0],
        "forearm_l": [-74.0, 0.0, 0.0],
        "upperarm_r": [-24.0, -24.0, 0.0],
        "forearm_r": [-68.0, 0.0, 0.0],
    }
    breath_crouch = merge(land_crouch, {
        "spine": [14.0, 0.0, 8.0],
        "chest": [6.0, 0.0, 10.0],
        "head": [2.0, 0.0, -14.0],
        "thigh_l": [-40.0, 8.0, -4.0],
        "shin_l": [52.0, 0.0, 0.0],
        "thigh_r": [-28.0, -8.0, 4.0],
        "shin_r": [42.0, 0.0, 0.0],
    })
    clip = {
        "name": "split_reach",
        "length": 30,
        "loop": False,
        "ref": "scott",
        "keys": [
            key(0, [0.0, 0.10, 0.04], start, "smooth"),
            key(2, [0.0, 0.08, 0.06], jerk_a, "linear"),
            key(4, [0.0, 0.08, 0.06], jerk_b, "linear"),
            key(6, [0.0, 0.08, 0.06], jerk_a, "smooth"),
            key(11, [0.02, 0.04, 0.08], tear, "smooth"),
            key(16, [0.0, 0.0, -0.18], land_crouch, "smooth"),
            key(23, [0.0, 0.0, -0.15], breath_crouch, "smooth"),
            key(30, [0.0, 0.0, -0.17], land_crouch, "smooth"),
        ],
        "contacts": [
            {"limb": "leg_l", "from": 16, "to": 30},
            {"limb": "leg_r", "from": 16, "to": 30},
        ],
        "lag": {"hand_l": 0, "hand_r": 0, "head": 0},
        "notes": "Electric lightning jerk f0-6, sideways split tear f6-14, lands into half crouch f16-30 breathing.",
    }
    _snap_pelvis_to_ground(clip)
    return clip


def build_point_double(split_end_bones: dict[str, list[float]]) -> dict[str, Any]:
    crouch = split_end_bones
    stand_confused = {
        "pelvis": [4.0, 0.0, 12.0],
        "spine": [8.0, 0.0, 6.0],
        "chest": [6.0, 0.0, 6.0],
        "neck": [4.0, 0.0, -4.0],
        "head": [16.0, -4.0, -8.0],
        "thigh_l": [-14.0, 5.0, -3.0],
        "shin_l": [20.0, 0.0, 0.0],
        "foot_l": [-6.0, 0.0, 0.0],
        "thigh_r": [-6.0, -5.0, 3.0],
        "shin_r": [14.0, 0.0, 0.0],
        "foot_r": [-8.0, 0.0, 0.0],
        "upperarm_l": [-12.0, 14.0, 0.0],
        "forearm_l": [-34.0, 0.0, 0.0],
        "hand_l": [-6.0, 0.0, 0.0],
        "upperarm_r": [-10.0, -14.0, 0.0],
        "forearm_r": [-30.0, 0.0, 0.0],
        "hand_r": [-6.0, 0.0, 0.0],
    }
    head_snap = merge(stand_confused, {
        "spine": [-2.0, 0.0, 10.0],
        "chest": [-10.0, 0.0, 14.0],
        "neck": [0.0, 0.0, 18.0],
        "head": [2.0, 4.0, 42.0],  # net right ~60 deg
    })
    point_over = merge(head_snap, {
        "spine": [4.0, -2.0, 6.0],
        "chest": [4.0, -2.0, 8.0],
        "neck": [0.0, 0.0, 14.0],
        "head": [2.0, 3.0, 40.0],
        "upperarm_r": [-96.0, 26.0, 0.0],
        "forearm_r": [-4.0, 0.0, 0.0],
        "hand_r": [-4.0, 0.0, 0.0],
        "upperarm_l": [-48.0, -6.0, 0.0],
        "forearm_l": [-116.0, -18.0, 0.0],
        "hand_l": [-12.0, 0.0, 0.0],
    })
    point_settle = merge(point_over, {
        "upperarm_r": [-85.0, 22.0, 0.0],
        "forearm_r": [-6.0, 0.0, 0.0],
    })
    speak_1 = merge(point_settle, {
        "chest": [6.0, -2.0, 8.0],
        "head": [6.0, 4.0, 38.0],
        "upperarm_r": [-87.0, 22.0, 0.0],
    })
    speak_2 = merge(point_settle, {
        "chest": [4.0, -2.0, 8.0],
        "head": [2.0, 2.0, 41.0],
        "upperarm_r": [-84.0, 22.0, 0.0],
    })
    stare = merge(point_settle, {
        "spine": [6.0, 0.0, 6.0],
        "chest": [6.0, 0.0, 8.0],
        "head": [4.0, 9.0, 36.0],
        "upperarm_r": [-79.0, 20.0, 0.0],
        "forearm_r": [-10.0, 0.0, 0.0],
    })
    clip = {
        "name": "point_double",
        "length": 54,
        "loop": False,
        "ref": "scott",
        "keys": [
            key(0, [0.0, 0.0, -0.17], crouch, "smooth"),
            key(10, [0.0, 0.0, -0.06], stand_confused, "smooth"),
            key(14, [0.0, 0.02, -0.06], head_snap, "smooth"),
            key(18, [0.0, -0.02, -0.06], point_over, "smooth"),
            key(21, [0.0, -0.01, -0.06], point_settle, "smooth"),
            key(25, [0.0, -0.01, -0.06], speak_1, "smooth"),
            key(29, [0.0, -0.01, -0.06], speak_2, "smooth"),
            key(34, [0.0, -0.01, -0.06], speak_1, "smooth"),
            key(38, [0.0, -0.01, -0.06], point_settle, "smooth"),
            key(46, [0.0, -0.01, -0.062], merge(stare, {"head": [3.0, 6.0, 38.0]}), "smooth"),
            key(54, [0.0, -0.01, -0.064], stare, "smooth"),
        ],
        "contacts": [
            {"limb": "leg_l", "from": 10, "to": 54},
            {"limb": "leg_r", "from": 10, "to": 54},
        ],
        "lag": {"hand_l": 0, "hand_r": 0, "head": 0},
        "notes": "Scott stands confused f0-10, snaps head right 60 deg f10-14, shoots right arm to point with overshoot f17/settle f20, left hand on chest, speaks f22-38, stunned stare f39-54.",
    }
    _snap_pelvis_to_ground(clip)
    return clip


def build_kang_hover() -> dict[str, Any]:
    # 96f looping float: hands behind back, feet pointed down and slightly crossed at diff heights
    base_legs = {
        "thigh_l": [-6.0, -5.0, 0.0],
        "shin_l": [14.0, 0.0, 0.0],
        "foot_l": [38.0, 0.0, 4.0],
        "thigh_r": [10.0, 4.0, 0.0],
        "shin_r": [22.0, 0.0, 0.0],
        "foot_r": [46.0, 0.0, -4.0],
    }
    k0 = merge(KANG_HANDS_BACK_L, KANG_HANDS_BACK_R, base_legs, {
        "pelvis": [0.0, 0.0, 0.0],
        "spine": [0.0, 0.0, 0.0],
        "chest": [0.0, 0.0, 0.0],
        "head": [-5.0, -2.0, 0.0],
    })
    k24 = merge(KANG_HANDS_BACK_L, KANG_HANDS_BACK_R, base_legs, {
        "pelvis": [1.0, 1.0, 1.0],
        "spine": [-1.0, 0.0, 0.0],
        "chest": [-2.0, 0.0, 0.0],
        "head": [-4.0, 2.0, 2.0],
        "thigh_l": [-4.0, -5.0, 0.0],
        "shin_l": [16.0, 0.0, 0.0],
        "thigh_r": [12.0, 4.0, 0.0],
        "shin_r": [24.0, 0.0, 0.0],
    })
    k48 = merge(KANG_HANDS_BACK_L, KANG_HANDS_BACK_R, base_legs, {
        "pelvis": [0.0, 0.0, 0.0],
        "spine": [1.0, 0.0, 0.0],
        "chest": [2.0, 0.0, 0.0],
        "head": [-5.0, 4.0, 0.0],
    })
    k72 = merge(KANG_HANDS_BACK_L, KANG_HANDS_BACK_R, base_legs, {
        "pelvis": [-1.0, -1.0, -1.0],
        "spine": [0.0, 0.0, 0.0],
        "chest": [0.0, 0.0, 0.0],
        "head": [-6.0, 0.0, -2.0],
        "thigh_l": [-8.0, -5.0, 0.0],
        "shin_l": [12.0, 0.0, 0.0],
        "thigh_r": [8.0, 4.0, 0.0],
        "shin_r": [20.0, 0.0, 0.0],
    })
    return {
        "name": "kang_hover",
        "length": 96,
        "loop": True,
        "ref": "kang",
        "keys": [
            key(0, [0.0, 0.0, 0.08], k0, "smooth"),
            key(24, [0.0, 0.0, 0.11], k24, "smooth"),
            key(48, [0.0, 0.0, 0.08], k48, "smooth"),
            key(72, [0.0, 0.0, 0.05], k72, "smooth"),
        ],
        "contacts": [],
        "lag": {"hand_l": 0, "hand_r": 0, "head": 0},
        "notes": "96f looping regal Kang hover. Hands behind back, pointed slightly crossed feet, 3 cm rise/sink, 2 deg breath, 4 deg head tilt. No contacts.",
    }


def build_kang_block() -> dict[str, Any]:
    stance = merge(KANG_HANDS_BACK_L, {
        "pelvis": [0.0, 0.0, -4.0],
        "spine": [0.0, 0.0, 2.0],
        "chest": [0.0, 0.0, 2.0],
        "head": [-4.0, 2.0, 0.0],
        "thigh_l": [-8.0, 3.0, -2.0],
        "shin_l": [12.0, 0.0, 0.0],
        "foot_l": [-4.0, 0.0, 0.0],
        "thigh_r": [6.0, -3.0, 2.0],
        "shin_r": [10.0, 0.0, 0.0],
        "foot_r": [-12.0, 0.0, 0.0],
    })
    bored = merge(stance, KANG_HANDS_BACK_R, KANG_RELAX_FINGERS_R)
    block_elbow = merge(stance, {
        "chest": [0.0, 0.0, 6.0],
        "head": [-4.0, 2.0, -4.0],
        "upperarm_r": [-68.0, -14.0, 0.0],
        "forearm_r": [-96.0, 12.0, 0.0],
        "hand_r": [-8.0, 0.0, -10.0],
    })
    block_knee = merge(stance, {
        "chest": [2.0, 0.0, 4.0],
        "head": [-2.0, 2.0, -2.0],
        "upperarm_r": [-38.0, -8.0, 0.0],
        "forearm_r": [-26.0, 12.0, 0.0],
        "hand_r": [28.0, -32.0, 0.0],
    })
    catch_fist = merge(stance, {
        "chest": [0.0, 0.0, -4.0],
        "head": [-2.0, -2.0, 12.0],
        "upperarm_r": [-84.0, -24.0, 0.0],
        "forearm_r": [-64.0, 12.0, 0.0],
        "hand_r": [-10.0, -20.0, 0.0],
        "index_r": [-8.0, -22.0, 0.0],
        "middle_r": [-4.0, -22.0, 0.0],
        "ring_r": [2.0, -22.0, 0.0],
        "little_r": [6.0, -22.0, 0.0],
    })
    squeeze = merge(catch_fist, {
        "forearm_r": [-64.0, 12.0, 15.0],
        "hand_r": [-12.0, -24.0, 6.0],
        "index_r": [-8.0, -42.0, 0.0],
        "middle_r": [-4.0, -42.0, 0.0],
        "ring_r": [2.0, -42.0, 0.0],
        "little_r": [6.0, -42.0, 0.0],
    })
    clip = {
        "name": "kang_block",
        "length": 48,
        "loop": False,
        "ref": "kang",
        "keys": [
            key(0, [0.0, 0.0, -0.02], bored, "smooth"),
            key(6, [0.0, 0.0, -0.02], merge(bored, {"head": [-3.0, 1.0, -2.0]}), "smooth"),
            key(10, [0.0, 0.0, -0.02], block_elbow, "hold"),
            key(13, [0.0, 0.0, -0.02], block_elbow, "smooth"),
            key(20, [0.0, 0.0, -0.02], merge(stance, {"upperarm_r": [-18.0, -10.0, 0.0], "forearm_r": [-32.0, 8.0, 0.0], "hand_r": [8.0, -10.0, 0.0]}), "out"),
            key(25, [0.0, 0.0, -0.03], block_knee, "hold"),
            key(28, [0.0, 0.0, -0.03], block_knee, "smooth"),
            key(36, [0.0, 0.0, -0.02], merge(stance, {"upperarm_r": [-28.0, -18.0, 0.0], "forearm_r": [-48.0, 10.0, 0.0], "head": [-3.0, 0.0, 6.0]}), "out"),
            key(40, [0.0, 0.0, -0.02], catch_fist, "hold"),
            key(44, [0.0, 0.0, -0.02], catch_fist, "smooth"),
            key(48, [0.0, 0.0, -0.02], squeeze, "smooth"),
        ],
        "contacts": [
            {"limb": "leg_l", "from": 0, "to": 48},
            {"limb": "leg_r", "from": 0, "to": 48},
        ],
        "lag": {"hand_l": 0, "hand_r": 0, "head": 0},
        "notes": "Kang effortless triple block starting film f2770. Stops elbow f10, palm-stops knee f25, catches haymaker f40, slight squeeze f44-48. Left hand never leaves back.",
    }
    _snap_pelvis_to_ground(clip)
    return clip


def build_kang_palm() -> dict[str, Any]:
    start = merge(KANG_HANDS_BACK_L, {
        "pelvis": [0.0, 0.0, 0.0],
        "spine": [0.0, 0.0, 4.0],
        "chest": [0.0, 0.0, 4.0],
        "head": [-4.0, 2.0, -4.0],
        "thigh_l": [-10.0, 3.0, -2.0],
        "shin_l": [14.0, 0.0, 0.0],
        "foot_l": [-4.0, 0.0, 0.0],
        "thigh_r": [8.0, -3.0, 2.0],
        "shin_r": [10.0, 0.0, 0.0],
        "foot_r": [-14.0, 0.0, 0.0],
        "upperarm_r": [-32.0, -10.0, 0.0],
        "forearm_r": [-68.0, 4.0, 0.0],
        "hand_r": [0.0, -60.0, -60.0],
    })
    chamber = merge(start, {
        "pelvis": [0.0, 0.0, 6.0],
        "chest": [0.0, 0.0, 12.0],
        "head": [-4.0, 2.0, -10.0],
        "upperarm_r": [-18.0, -14.0, 0.0],
        "forearm_r": [-96.0, 2.0, 0.0],
        "hand_r": [0.0, -80.0, -80.0],
    })
    strike = merge(start, KANG_PALM_R, {
        "pelvis": [2.0, 0.0, -8.0],
        "spine": [4.0, 0.0, -6.0],
        "chest": [4.0, 0.0, -18.0],
        "head": [-3.0, 2.0, 16.0],
    })
    recover_mid = merge(start, {
        "chest": [0.0, 0.0, -2.0],
        "head": [-4.0, 5.0, 2.0],
        "upperarm_r": [-24.0, -10.0, 0.0],
        "forearm_r": [-36.0, 18.0, 0.0],
        "hand_r": [0.0, -20.0, -20.0],
    })
    end = merge(start, KANG_HANDS_BACK_R, KANG_RELAX_FINGERS_R, {
        "chest": [0.0, 0.0, 2.0],
        "head": [-5.0, 6.0, 0.0],
    })
    clip = {
        "name": "kang_palm",
        "length": 32,
        "loop": False,
        "ref": "kang",
        "keys": [
            key(0, [0.0, 0.0, -0.02], start, "smooth"),
            key(5, [0.0, 0.03, -0.02], chamber, "in"),
            key(8, [0.0, -0.04, -0.02], strike, "hold"),
            key(12, [0.0, -0.04, -0.02], strike, "smooth"),
            key(22, [0.0, 0.0, -0.02], recover_mid, "smooth"),
            key(32, [0.0, 0.0, -0.02], end, "smooth"),
        ],
        "contacts": [
            {"limb": "leg_l", "from": 0, "to": 32},
            {"limb": "leg_r", "from": 0, "to": 32},
        ],
        "lag": {"hand_l": 0, "hand_r": 0, "head": 0},
        "notes": "Kang calm open-palm strike (blue pulse). Hit f8 using POSES['palm'], hold f8-12, lowers arm behind back f12-32.",
    }
    _snap_pelvis_to_ground(clip)
    return clip


def build_kang_hit_face() -> dict[str, Any]:
    calm = merge(KANG_HANDS_BACK_L, KANG_HANDS_BACK_R, {
        "pelvis": [0.0, 0.0, 0.0],
        "spine": [-2.0, 0.0, 0.0],
        "chest": [-4.0, 0.0, 0.0],
        "head": [-6.0, 0.0, 0.0],
        "thigh_l": [-6.0, 2.0, 0.0],
        "shin_l": [10.0, 0.0, 0.0],
        "foot_l": [-4.0, 0.0, 0.0],
        "thigh_r": [6.0, -2.0, 0.0],
        "shin_r": [10.0, 0.0, 0.0],
        "foot_r": [-12.0, 0.0, 0.0],
    })
    snap_head = merge(calm, {
        "head": [-24.0, -4.0, 30.0],
        "chest": [-8.0, 0.0, 6.0],
    })
    deepest = merge(calm, {
        "spine": [-8.0, 2.0, 8.0],
        "chest": [-14.0, 3.0, 16.0],
        "head": [-26.0, -5.0, 34.0],
        "upperarm_l": [14.0, 22.0, 0.0],
        "forearm_l": [-28.0, -22.0, 0.0],
        "hand_l": [0.0, -6.0, 0.0],
        "upperarm_r": [12.0, -26.0, 0.0],
        "forearm_r": [-30.0, 20.0, 0.0],
        "hand_r": [0.0, 6.0, 0.0],
        "thigh_l": [-8.0, 3.0, 0.0],
        "shin_l": [12.0, 0.0, 0.0],
        "thigh_r": [10.0, -3.0, 0.0],
        "shin_r": [14.0, 0.0, 0.0],
    })
    return_body = merge(calm, {
        "spine": [-2.0, 0.0, 2.0],
        "chest": [-3.0, 0.0, 4.0],
        "head": [-12.0, -2.0, 26.0],
        "upperarm_l": [10.0, 10.0, 0.0],
        "forearm_l": [-24.0, -10.0, 0.0],
        "upperarm_r": [-8.0, -14.0, 0.0],
        "forearm_r": [-38.0, 8.0, 0.0],
    })
    touch_face = merge(return_body, {
        "head": [-8.0, -2.0, 22.0],
        "upperarm_r": [-52.0, -18.0, 0.0],
        "forearm_r": [-88.0, 16.0, 0.0],
        "hand_r": [-10.0, -12.0, 0.0],
    })
    clip = {
        "name": "kang_hit_face",
        "length": 44,
        "loop": False,
        "ref": "kang",
        "keys": [
            key(0, [0.0, 0.0, -0.02], calm, "smooth"),
            key(6, [0.0, 0.0, -0.02], calm, "hold"),
            key(7, [0.0, 0.0, -0.02], calm, "hold"),
            key(12, [0.0, 0.0, -0.02], calm, "out"),
            key(16, [0.0, 0.02, -0.02], snap_head, "smooth"),
            key(20, [0.0, 0.04, -0.03], deepest, "smooth"),
            key(36, [0.0, 0.01, -0.02], return_body, "smooth"),
            key(44, [0.0, 0.0, -0.02], touch_face, "smooth"),
        ],
        "contacts": [
            {"limb": "leg_l", "from": 0, "to": 44},
            {"limb": "leg_r", "from": 0, "to": 44},
        ],
        "lag": {"hand_l": 0, "hand_r": 0, "head": 0},
        "notes": "Kang hit in visor (starts film f2947). Still f0-6, hit f7, freeze f7-12, head snaps back 24 & right 30 f13-16, chest follows f20, slow return f21-36, right hand rises to visor f36-44.",
    }
    _snap_pelvis_to_ground(clip)
    return clip


def build_kang_land() -> dict[str, Any]:
    hover = merge(KANG_HANDS_BACK_L, KANG_HANDS_BACK_R, {
        "pelvis": [0.0, 0.0, 0.0],
        "spine": [0.0, 0.0, 0.0],
        "chest": [0.0, 0.0, 0.0],
        "head": [-5.0, 0.0, 0.0],
        "thigh_l": [-6.0, -4.0, 0.0],
        "shin_l": [14.0, 0.0, 0.0],
        "foot_l": [38.0, 0.0, 2.0],
        "thigh_r": [8.0, 3.0, 0.0],
        "shin_r": [16.0, 0.0, 0.0],
        "foot_r": [42.0, 0.0, -2.0],
    })
    touch_r = merge(hover, {
        "thigh_l": [-10.0, 2.0, 0.0],
        "shin_l": [22.0, 0.0, 0.0],
        "foot_l": [32.0, 0.0, 0.0],
        "thigh_r": [-4.0, -2.0, 0.0],
        "shin_r": [12.0, 0.0, 0.0],
        "foot_r": [14.0, 0.0, 0.0],
    })
    give_both = merge(touch_r, {
        "thigh_l": [-10.0, 2.0, 0.0],
        "shin_l": [18.0, 0.0, 0.0],
        "foot_l": [-8.0, 0.0, 0.0],
        "thigh_r": [-10.0, -2.0, 0.0],
        "shin_r": [18.0, 0.0, 0.0],
        "foot_r": [-8.0, 0.0, 0.0],
    })
    stand = merge(KANG_HANDS_BACK_L, KANG_HANDS_BACK_R, {
        "pelvis": [0.0, 0.0, 0.0],
        "spine": [0.0, 0.0, 0.0],
        "chest": [0.0, 0.0, 0.0],
        "head": [-5.0, 0.0, 0.0],
        "thigh_l": [-4.0, 2.0, 0.0],
        "shin_l": [8.0, 0.0, 0.0],
        "foot_l": [-4.0, 0.0, 0.0],
        "thigh_r": [-4.0, -2.0, 0.0],
        "shin_r": [8.0, 0.0, 0.0],
        "foot_r": [-4.0, 0.0, 0.0],
    })
    clip = {
        "name": "kang_land",
        "length": 40,
        "loop": False,
        "ref": "kang",
        "keys": [
            key(0, [0.0, 0.0, 0.22], hover, "smooth"),
            key(14, [0.0, 0.0, 0.01], touch_r, "smooth"),
            key(20, [0.0, 0.0, -0.02], give_both, "smooth"),
            key(30, [0.0, 0.0, -0.01], stand, "smooth"),
            key(40, [0.0, 0.0, -0.01], merge(stand, {"chest": [1.0, 0.0, 0.0], "head": [-4.0, 0.0, 0.0]}), "smooth"),
        ],
        "contacts": [
            {"limb": "leg_r", "from": 14, "to": 40},
            {"limb": "leg_l", "from": 20, "to": 40},
        ],
        "lag": {"hand_l": 0, "hand_r": 0, "head": 0},
        "notes": "Regal hover landing. Right toes touch f14, left foot touches f20, knees give 10 deg, straightens f30, head stays level.",
    }
    _snap_pelvis_to_ground(clip)
    return clip


def write_clip(clip: dict[str, Any]) -> None:
    out_path = CLIPS_DIR / f"{clip['name']}.json"
    out_path.write_text(json.dumps(clip, indent=2) + "\n", encoding="utf-8")


def main() -> None:
    CLIPS_DIR.mkdir(parents=True, exist_ok=True)
    elbow = build_duel_elbow()
    knee = build_duel_knee(elbow["keys"][-1]["bones"])
    haymaker = build_duel_haymaker(knee["keys"][-1]["bones"])
    hit_skid = build_hit_skid()
    breath_fist = build_breath_fist()
    run = build_run()
    launch_leap = build_launch_leap()
    fly_punch = build_fly_punch(launch_leap["keys"][-1]["bones"])
    split_reach = build_split_reach(fly_punch["keys"][-1]["bones"])
    point_double = build_point_double(split_reach["keys"][-1]["bones"])
    kang_hover = build_kang_hover()
    kang_block = build_kang_block()
    kang_palm = build_kang_palm()
    kang_hit_face = build_kang_hit_face()
    kang_land = build_kang_land()

    all_clips = [
        elbow, knee, haymaker, hit_skid, breath_fist,
        run, launch_leap, fly_punch, split_reach, point_double,
        kang_hover, kang_block, kang_palm, kang_hit_face, kang_land,
    ]
    for c in all_clips:
        write_clip(c)
    print(f"Wrote {len(all_clips)} clips to {CLIPS_DIR}")


if __name__ == "__main__":
    main()
