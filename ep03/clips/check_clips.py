#!/usr/bin/env python3
"""Validate all Episode 3 movement clips in ep03/clips/."""
from __future__ import annotations

import json
import math
import sys
from pathlib import Path
from typing import Any

PROJECT_ROOT = Path(__file__).resolve().parents[2]
PIPELINE_DIR = PROJECT_ROOT / "ep03" / "pipeline"
CLIPS_DIR = PROJECT_ROOT / "ep03" / "clips"

if str(PIPELINE_DIR) not in sys.path:
    sys.path.insert(0, str(PIPELINE_DIR))

import characters  # noqa: E402
import motion  # noqa: E402

# Metadata for the 15 Episode 3 fight-test clips:
# (char_ref, hit_frame_or_None, leading_bone_or_None, is_loop)
CLIP_SPECS: dict[str, tuple[str, int | None, str | None, bool]] = {
    "duel_elbow": ("scott", 10, "forearm_r", False),      # elbow tip = forearm_r pivot (or upperarm_r end)
    "duel_knee": ("scott", 10, "shin_r", False),          # knee = shin_r pivot
    "duel_haymaker": ("scott", 13, "hand_r", False),
    "hit_skid": ("scott", 0, None, False),
    "breath_fist": ("scott", None, None, False),
    "run": ("scott", None, None, True),
    "launch_leap": ("scott", None, None, False),
    "fly_punch": ("scott", 7, "hand_r", False),
    "split_reach": ("scott", None, None, False),
    "point_double": ("scott", None, None, False),
    "kang_hover": ("kang", None, None, True),
    "kang_block": ("kang", None, None, False),
    "kang_palm": ("kang", 8, "hand_r", False),
    "kang_hit_face": ("kang", 7, None, False),
    "kang_land": ("kang", None, None, False),
}

MAIN_BONES = (
    "pelvis", "spine", "chest", "neck", "head",
    "upperarm_l", "forearm_l", "hand_l",
    "upperarm_r", "forearm_r", "hand_r",
    "thigh_l", "shin_l", "foot_l",
    "thigh_r", "shin_r", "foot_r",
)

FINGER_PREFIXES = ("index", "middle", "ring", "little", "thumb")


def _rot_angle_deg(R0: list[list[float]], R1: list[list[float]]) -> float:
    tr = (
        R0[0][0] * R1[0][0] + R0[1][0] * R1[1][0] + R0[2][0] * R1[2][0]
        + R0[0][1] * R1[0][1] + R0[1][1] * R1[1][1] + R0[2][1] * R1[2][1]
        + R0[0][2] * R1[0][2] + R0[1][2] * R1[1][2] + R0[2][2] * R1[2][2]
    )
    c = max(-1.0, min(1.0, (tr - 1.0) * 0.5))
    return math.degrees(math.acos(c))


def _bone_local_rot(state: dict[str, Any], bname: str) -> list[list[float]]:
    e = state["bones"].get(bname)
    if e is None or (e[0] == 0.0 and e[1] == 0.0 and e[2] == 0.0):
        return [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
    return characters.euler_zyx_to_mat(e[0], e[1], e[2])


def _mat_mul(A: list[list[float]], B: list[list[float]]) -> list[list[float]]:
    return [
        [sum(A[i][k] * B[k][j] for k in range(3)) for j in range(3)]
        for i in range(3)
    ]


def _eval_clip_fk(clip_name: str, char_name: str, length: int) -> list[dict[str, Any]]:
    """Evaluate clip at every whole frame 0..length using FK only (no IK)."""
    char = {
        "id": char_name,
        "name": char_name,
        "at": [0.0, 0.0, 0.0],
        "rot_z": 0.0,
        "clips": [{
            "clip": clip_name,
            "start": 0,
            "end": length,
            "speed": 1.0,
            "mirror": False,
            "blend_in": 0,
            "blend_out": 0,
        }],
        "ik": [],
        "pose": [],
        "move": [],
        "freeze": [],
        "twos": [],
    }
    shot = {"shot": 0, "characters": [char]}
    return [motion.pose_at(shot, char, f) for f in range(length + 1)]


def _in_strike_window(f: int, hit_f: int | None) -> bool:
    if hit_f is None or hit_f <= 0:
        return False
    # Transition (f-1 -> f) is a strike frame if f in [hit_f - 3, hit_f] (4 frames before hit)
    return (hit_f - 4) < f <= hit_f


def check_clip(clip_name: str) -> tuple[list[str], dict[str, Any]]:
    errors: list[str] = []
    char_ref, hit_f, lead_bone, is_loop = CLIP_SPECS[clip_name]
    path = CLIPS_DIR / f"{clip_name}.json"
    if not path.is_file():
        return [f"missing file: {path.name}"], {}

    try:
        clip = motion.load_clip(clip_name)
    except Exception as exc:
        return [f"load_clip failed: {exc}"], {}

    manifest = motion.load_manifest(char_ref)
    valid_bones = set(manifest["bones"].keys())
    if char_ref == "scott":
        valid_bones = {b for b in valid_bones if not b.startswith(FINGER_PREFIXES)}

    # Basic metadata checks
    if clip.get("name") != clip_name:
        errors.append(f"name mismatch: {clip.get('name')} != {clip_name}")
    if clip.get("ref") != char_ref:
        errors.append(f"ref mismatch: {clip.get('ref')} != {char_ref}")
    length = clip.get("length")
    if not isinstance(length, int) or length <= 0:
        errors.append(f"invalid length: {length}")
        return errors, {}
    if bool(clip.get("loop", False)) != is_loop:
        errors.append(f"loop mismatch: {clip.get('loop')} != {is_loop}")

    keys = clip.get("keys") or []
    if not keys:
        errors.append("no keyframes")
        return errors, {}

    prev_f = -1
    for i, k in enumerate(keys):
        kf = k.get("f")
        if not isinstance(kf, (int, float)):
            errors.append(f"key {i}: non-numeric frame {kf}")
            continue
        if kf <= prev_f:
            errors.append(f"key {i}: frame {kf} out of order (prev {prev_f})")
        prev_f = kf
        if kf < 0 or kf > length:
            errors.append(f"key {i}: frame {kf} outside [0, {length}]")
        if "pelvis_pos" not in k:
            errors.append(f"key {i} (f={kf}): missing pelvis_pos")
        for bname in (k.get("bones") or {}).keys():
            if bname not in valid_bones:
                errors.append(f"key {i} (f={kf}): invalid bone '{bname}' for {char_ref}")
            if char_ref == "scott" and bname.startswith(FINGER_PREFIXES):
                errors.append(f"key {i} (f={kf}): finger bone '{bname}' not allowed on scott")

    for bname in (clip.get("lag") or {}).keys():
        if bname not in valid_bones:
            errors.append(f"lag: invalid bone '{bname}' for {char_ref}")

    # Evaluate FK poses (disable clip-generated IK by clearing contacts temporarily?
    # Note: motion.pose_at applies contacts automatically as IK locks unless we strip them.)
    # To check BEFORE IK strictly, temporarily pass a copy without contacts into _CLIP_CACHE.
    orig_contacts = list(clip.get("contacts") or [])
    clip_no_ik = dict(clip)
    clip_no_ik["contacts"] = []
    saved = motion._CLIP_CACHE.get(clip_name)
    motion._CLIP_CACHE[clip_name] = clip_no_ik
    try:
        states = _eval_clip_fk(clip_name, char_ref, length)
    finally:
        if saved is not None:
            motion._CLIP_CACHE[clip_name] = saved
        else:
            motion._CLIP_CACHE.pop(clip_name, None)

    # Speed checks
    peak_speed = 0.0
    peak_info = ("", 0)
    peak_non_strike = 0.0
    peak_non_strike_info = ("", 0)

    for f in range(1, length + 1):
        s0, s1 = states[f - 1], states[f]
        in_strike = _in_strike_window(f, hit_f)
        for b in MAIN_BONES:
            if b not in valid_bones:
                continue
            ang = _rot_angle_deg(_bone_local_rot(s0, b), _bone_local_rot(s1, b))
            if ang > peak_speed:
                peak_speed = ang
                peak_info = (b, f)
            if ang > 95.0:
                errors.append(f"speed > 95 deg/f: {b} at f{f-1}->{f} = {ang:.1f} deg/f")
            if not in_strike:
                if ang > peak_non_strike:
                    peak_non_strike = ang
                    peak_non_strike_info = (b, f)
                if ang > 40.0:
                    errors.append(f"non-strike speed > 40 deg/f: {b} at f{f-1}->{f} = {ang:.1f} deg/f")

    # Angle limit checks
    for f in range(length + 1):
        st = states[f]
        bones = st["bones"]
        for side in ("l", "r"):
            shin = bones.get(f"shin_{side}", [0.0, 0.0, 0.0])
            if shin[0] < -2.0 or shin[0] > 150.0:
                errors.append(f"f{f}: shin_{side} rx={shin[0]:.1f} outside [-2, 150]")
            fore = bones.get(f"forearm_{side}", [0.0, 0.0, 0.0])
            if fore[0] < -150.0 or fore[0] > 5.0:
                errors.append(f"f{f}: forearm_{side} rx={fore[0]:.1f} outside [-150, 5]")
        # Head relative to chest (neck * head)
        R_neck = _bone_local_rot(st, "neck")
        R_head = _bone_local_rot(st, "head")
        rx_h, _ry_h, rz_h = characters.mat_to_euler_zyx(_mat_mul(R_neck, R_head))
        if rx_h < -35.0 or rx_h > 40.0:
            errors.append(f"f{f}: head-rel-chest rx={rx_h:.1f} outside [-35, 40]")
        if rz_h < -75.0 or rz_h > 75.0:
            errors.append(f"f{f}: head-rel-chest rz={rz_h:.1f} outside [-75, 75]")

    # Hit frame leading point forward distance (-Y) check
    if hit_f is not None and lead_bone is not None:
        fwd_dists = [-states[f]["world"][lead_bone]["at"][1] for f in range(length + 1)]
        max_d = max(fwd_dists)
        # During a freeze hold, multiple frames share the exact max distance.
        # Pass if any frame within 1 frame of hit_f is within 2 mm of the peak.
        near_max = [idx for idx in range(length + 1) if max_d - fwd_dists[idx] <= 0.002]
        if not any(abs(idx - hit_f) <= 1 for idx in near_max):
            best_f = near_max[0]
            errors.append(
                f"hit peak mismatch: {lead_bone} max forward (-Y) at f{best_f} "
                f"({fwd_dists[best_f]:.3f}m), expected within 1f of hit f{hit_f} ({fwd_dists[hit_f]:.3f}m)"
            )

    # Foot contact height check BEFORE IK
    rest_ankle_h = float(manifest["bones"]["foot_l"]["at"][2])
    max_foot_err_mm = 0.0
    for c in orig_contacts:
        limb = c.get("limb")
        c_from = int(c.get("from", 0))
        c_to = int(c.get("to", 0))
        foot_bone = "foot_l" if limb == "leg_l" else "foot_r" if limb == "leg_r" else None
        if foot_bone is None:
            errors.append(f"invalid contact limb: {limb}")
            continue
        for f in range(max(0, c_from), min(length, c_to) + 1):
            az = float(states[f]["world"][foot_bone]["at"][2])
            err_mm = abs(az - rest_ankle_h) * 1000.0
            if err_mm > max_foot_err_mm:
                max_foot_err_mm = err_mm
            if err_mm > 25.0:
                errors.append(
                    f"contact {limb} f{f}: ankle z={az:.4f}m (err {err_mm:.1f}mm > 25mm vs rest {rest_ankle_h:.4f}m)"
                )

    # Loop seam check for looping clips
    loop_seam_max = 0.0
    if is_loop:
        for b in MAIN_BONES:
            if b not in valid_bones:
                continue
            seam_diff = _rot_angle_deg(_bone_local_rot(states[0], b), _bone_local_rot(states[length], b))
            normal_step = max(
                _rot_angle_deg(_bone_local_rot(states[0], b), _bone_local_rot(states[1], b)),
                _rot_angle_deg(_bone_local_rot(states[length - 1], b), _bone_local_rot(states[length], b)),
            )
            excess = seam_diff - normal_step
            if seam_diff > loop_seam_max:
                loop_seam_max = seam_diff
            if excess > 1.5:
                errors.append(
                    f"loop seam {b}: f0 vs f{length} diff={seam_diff:.2f} deg (normal={normal_step:.2f}, excess={excess:.2f} > 1.5)"
                )

    stats = {
        "length": length,
        "hit": hit_f,
        "peak_speed": peak_speed,
        "peak_bone": peak_info[0],
        "peak_frame": peak_info[1],
        "peak_non_strike": peak_non_strike,
        "max_foot_err_mm": max_foot_err_mm,
        "loop_seam_max": loop_seam_max,
    }
    return errors, stats


def main() -> int:
    motion.clear_cache()
    all_ok = True
    print(f"{'CLIP':<16} {'LEN':>3} {'HIT':>4} {'PEAK':>18} {'NON-STR':>8} {'FT_ERR':>7} {'STATUS'}")
    print("-" * 78)
    for clip_name in CLIP_SPECS:
        errs, st = check_clip(clip_name)
        if errs:
            all_ok = False
            status = f"FAIL ({len(errs)})"
        else:
            status = "PASS"
        hit_s = f"f{st['hit']}" if st.get("hit") is not None else "-"
        peak_s = f"{st.get('peak_speed', 0):.1f} {st.get('peak_bone', '')}@f{st.get('peak_frame', 0)}" if st else "-"
        nstr_s = f"{st.get('peak_non_strike', 0):.1f}" if st else "-"
        ft_s = f"{st.get('max_foot_err_mm', 0):.1f}mm" if st else "-"
        print(f"{clip_name:<16} {st.get('length', 0):>3} {hit_s:>4} {peak_s:>18} {nstr_s:>8} {ft_s:>7} {status}")
        for e in errs:
            print(f"    ! {e}")
    return 0 if all_ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
