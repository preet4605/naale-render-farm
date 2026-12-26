#!/usr/bin/env python3
"""Export camera.json and camera.txt from any .sculta scene's camera + key lines."""
import json
import math
import re
import sys
from pathlib import Path


def parse_tuple(s: str):
    return [float(x.strip()) for x in s.split(",")]


def rot_x(v, deg):
    a = math.radians(deg)
    c, s = math.cos(a), math.sin(a)
    return [v[0], v[1] * c - v[2] * s, v[1] * s + v[2] * c]


def rot_y(v, deg):
    a = math.radians(deg)
    c, s = math.cos(a), math.sin(a)
    return [v[0] * c + v[2] * s, v[1], -v[0] * s + v[2] * c]


def rot_z(v, deg):
    a = math.radians(deg)
    c, s = math.cos(a), math.sin(a)
    return [v[0] * c - v[1] * s, v[0] * s + v[1] * c, v[2]]


def apply_euler_xyz(v, rx, ry, rz):
    v = rot_x(v, rx)
    v = rot_y(v, ry)
    v = rot_z(v, rz)
    return v


def normalize(v):
    l = math.sqrt(sum(x * x for x in v))
    return [x / l for x in v] if l > 1e-12 else [0.0, 1.0, 0.0]


def export_camera(scene_path: Path, out_dir: Path, num_frames: int = 120):
    text = scene_path.read_text()
    base_eye = [0.0, -3.0, 1.0]
    base_tgt = [0.0, 0.0, 1.0]
    base_fov = 40.0
    fps = 24.0

    m = re.search(
        r"camera\(\s*eye=\(([^)]+)\)\s*,\s*target=\(([^)]+)\)\s*,\s*fov=([0-9.eE+-]+)",
        text,
    )
    if m:
        base_eye = parse_tuple(m.group(1))
        base_tgt = parse_tuple(m.group(2))
        base_fov = float(m.group(3))

    mf = re.search(r"anim\(\s*fps=([0-9.eE+-]+)", text)
    if mf:
        fps = float(mf.group(1))

    # Parse key(node="camera", ...) lines
    keys = {}
    for line in text.splitlines():
        ls = line.strip()
        if not ls.startswith("key(") or 'node="camera"' not in ls and "node='camera'" not in ls:
            continue
        mt = re.search(r"t=([0-9.eE+-]+)", ls)
        if not mt:
            continue
        frame = int(round(float(mt.group(1)) * fps))
        dpos = [0.0, 0.0, 0.0]
        drot = [0.0, 0.0, 0.0]
        fov = base_fov
        roll = 0.0
        mp = re.search(r"pos=\(([^)]+)\)", ls)
        if mp:
            dpos = parse_tuple(mp.group(1))
        mr = re.search(r"rot=\(([^)]+)\)", ls)
        if mr:
            drot = parse_tuple(mr.group(1))
        mfov = re.search(r"fov=([0-9.eE+-]+)", ls)
        if mfov:
            fov = float(mfov.group(1))
        mroll = re.search(r"roll=([0-9.eE+-]+)", ls)
        if mroll:
            roll = float(mroll.group(1))
        keys[frame] = (dpos, drot, fov, roll)

    if keys:
        max_f = max(keys.keys())
        num_frames = max(num_frames, max_f + 1)

    base_fwd = [base_tgt[i] - base_eye[i] for i in range(3)]
    base_dist = math.sqrt(sum(x * x for x in base_fwd))
    base_fwd_n = [x / base_dist for x in base_fwd]

    cam_list = []
    txt_lines = []
    last_val = ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0], base_fov, 0.0)
    for f in range(num_frames):
        if f in keys:
            last_val = keys[f]
        dpos, drot, fov, roll = last_val
        eye = [base_eye[i] + dpos[i] for i in range(3)]
        # Rotate forward vector by camera key rot (pitch around X, roll/yaw around Y/Z).
        # Initial hypothesis: Sculta applies rot=(rx,ry,rz) to forward vector in world XYZ.
        # We will verify/refine this against actual Sculta 5-sphere renders.
        fwd = apply_euler_xyz(base_fwd_n, drot[0], drot[1], drot[2])
        fwd = normalize(fwd)
        tgt = [eye[i] + fwd[i] * base_dist for i in range(3)]
        entry = {
            "frame": f,
            "eye": [round(x, 7) for x in eye],
            "target": [round(x, 7) for x in tgt],
            "fov": round(fov, 6),
            "roll": round(roll, 6),
        }
        cam_list.append(entry)
        txt_lines.append(
            f"{f} {eye[0]:.7f} {eye[1]:.7f} {eye[2]:.7f} "
            f"{tgt[0]:.7f} {tgt[1]:.7f} {tgt[2]:.7f} {fov:.6f} {roll:.6f}"
        )

    out_dir.mkdir(parents=True, exist_ok=True)
    (out_dir / "camera.json").write_text(json.dumps(cam_list, indent=2))
    (out_dir / "camera.txt").write_text("\n".join(txt_lines) + "\n")
    print(f"Exported {len(cam_list)} camera frames from {scene_path} -> {out_dir / 'camera.json'}")


if __name__ == "__main__":
    scene = Path(sys.argv[1]) if len(sys.argv) > 1 else Path("sculta-ep02/shot01/shot01.sculta")
    out = Path(sys.argv[2]) if len(sys.argv) > 2 else Path("sculta-ep02/hybrid")
    export_camera(scene, out)
