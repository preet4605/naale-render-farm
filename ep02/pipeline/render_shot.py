#!/usr/bin/env python3
"""Render one or more frames of an Episode 2 shot to frame_%04d.png (absolute frame numbers).

Usage:
    python3 ep02/pipeline/render_shot.py SHOT START END_EXCLUSIVE W H OUTDIR
"""
from __future__ import annotations

import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any

import cv2

PIPELINE_DIR = Path(__file__).resolve().parent
if str(PIPELINE_DIR) not in sys.path:
    sys.path.insert(0, str(PIPELINE_DIR))

from build_scene import write_frame_scene, write_matte_scene
from composite import composite_frame, load_png_lin
from fx import render_fx_frame, render_storm_frame
from shotlib import (
    ShotError,
    camera_at,
    focus_at,
    load_shot,
    resolve_project_path,
    shot_bounds,
)


def _run_sculta(
    scene_path: Path,
    out_png: Path,
    w: int,
    h: int,
    frame_offset: int,
    work_dir: Path,
    has_anim: bool = False,
) -> None:
    sculta_bin = os.environ.get("SCULTA", "sculta")
    cmd = [
        sculta_bin,
        "render",
        "--scene",
        "--lit",
        "--no-strict",
        "--engine",
        "raster",
        "--aa",
        "2",
        "--transparent",
        "--width",
        str(w),
        "--height",
        str(h),
    ]
    if has_anim and frame_offset > 0:
        cmd += ["--frames", f"{frame_offset}..{frame_offset}", "--fps", "24"]
    cmd += [
        str(scene_path.name),
        "-o",
        str(out_png.resolve()),
    ]
    res = subprocess.run(cmd, cwd=str(work_dir), capture_output=True, text=True)
    if res.returncode != 0:
        msg = (res.stderr or res.stdout)
        if re.search(r"bone.*(?:limit|max|exceed|too many)|(?:limit|max|exceed|too many).*bone", msg, re.IGNORECASE):
            try:
                bone_count = sum(
                    1
                    for line in scene_path.read_text(encoding="utf-8").splitlines()
                    if line.strip().startswith("bone(")
                )
            except OSError:
                bone_count = -1
            raise ShotError(
                f"sculta bone limit exceeded on {scene_path.name} ({bone_count} bones in scene); "
                f"set SCULTA env var to an engine built with a higher bone limit:\n{msg[-1200:]}"
            )
        raise ShotError(
            f"sculta failed on {scene_path.name} (rc={res.returncode}):\n"
            f"{msg[-1200:]}"
        )
    if not out_png.is_file():
        # When --frames is used, sculta may append _000N before .png
        cands = sorted(out_png.parent.glob(f"{out_png.stem}_*{out_png.suffix}"))
        if cands:
            cands[-1].replace(out_png)
        else:
            raise ShotError(f"sculta did not write expected output: {out_png}")


def render_frame(
    shot: dict[str, Any],
    frame: int,
    w: int,
    h: int,
    out_path: Path,
    work_dir: Path | None = None,
    shot_start: int | None = None,
) -> float:
    """Render a single absolute film frame to out_path. Returns wall seconds."""
    t0 = time.time()
    own_work = work_dir is None
    if own_work:
        work_dir = Path(tempfile.mkdtemp(prefix=f"ep02_s{shot['shot']}_f{frame}_"))
    assert work_dir is not None
    work_dir.mkdir(parents=True, exist_ok=True)

    try:
        if shot_start is None:
            try:
                shot_start, _ = shot_bounds(shot["shot"])
            except ShotError:
                shot_start = shot["camera"][0]["f"]

        cam = camera_at(shot, frame)
        roll_deg = float(cam["roll"])
        cam_unrolled = dict(cam, roll=0.0)
        _, bg_blur = focus_at(shot, frame)
        shot_dir = Path(shot["shot_dir"])
        frame_offset = max(0, frame - shot_start)
        has_anim = False
        if shot.get("extra"):
            ex_txt = resolve_project_path(shot["extra"], shot_dir).read_text(encoding="utf-8")
            has_anim = ("key(" in ex_txt) and ("t=0)" not in ex_txt or ex_txt.count("key(") > 1)

        # Render Sculta main pass (always roll 0; roll is applied in compositor)
        scene_path = write_frame_scene(shot, cam_unrolled, work_dir)
        main_png = work_dir / f"main_f{frame:04d}.png"
        _run_sculta(scene_path, main_png, w, h, frame_offset, work_dir, has_anim=has_anim)
        sculta_rgb, sculta_alpha = load_png_lin(main_png)

        # Matte cache per prefix
        matte_cache: dict[str, Any] = {}

        def get_matte(prefix: str):
            if prefix not in matte_cache:
                m_scene = write_matte_scene(shot, cam_unrolled, prefix, work_dir)
                m_png = work_dir / f"matte_{prefix}_f{frame:04d}.png"
                _run_sculta(m_scene, m_png, w, h, frame_offset, work_dir, has_anim=has_anim)
                _, m_alpha = load_png_lin(m_png)
                matte_cache[prefix] = m_alpha
            return matte_cache[prefix]

        back_layers = []
        front_layers = []
        seen_sculta = False
        for ly in shot["layers"]:
            if "sculta" in ly:
                seen_sculta = True
                continue
            place = ly.get("place", "front" if seen_sculta else "back")
            matte_a = get_matte(ly["matte"]) if ly.get("matte") else None
            if "fx" in ly:
                p_path = resolve_project_path(ly["params"], shot_dir)
                rgb_lin, alpha, is_premul = render_fx_frame(
                    ly["fx"], frame, w, h, cam_unrolled, p_path, work_dir
                )
            elif "storm" in ly:
                rgb_lin, alpha, is_premul = render_storm_frame(
                    ly["storm"], frame, w, h, cam_unrolled, work_dir
                )
            else:
                raise ShotError(f"unknown layer entry: {ly!r}")

            if place == "back":
                back_layers.append((rgb_lin, alpha, is_premul, matte_a))
            else:
                front_layers.append((rgb_lin, alpha, is_premul, matte_a))

        out_rgb_u8 = composite_frame(
            w=w,
            h=h,
            frame=frame,
            back_layers=back_layers,
            sculta_rgb=sculta_rgb,
            sculta_alpha=sculta_alpha,
            front_layers=front_layers,
            grade=shot.get("grade"),
            bg_blur_px=bg_blur,
            roll=roll_deg,
        )
        out_path.parent.mkdir(parents=True, exist_ok=True)
        cv2.imwrite(str(out_path), cv2.cvtColor(out_rgb_u8, cv2.COLOR_RGB2BGR))
        return time.time() - t0
    finally:
        if own_work:
            shutil.rmtree(work_dir, ignore_errors=True)


def main(argv: list[str]) -> int:
    if len(argv) != 7:
        print(
            "usage: render_shot.py SHOT START END_EXCLUSIVE W H OUTDIR",
            file=sys.stderr,
        )
        return 2
    try:
        shot_arg = argv[1]
        start = int(argv[2])
        end = int(argv[3])
        w = int(argv[4])
        h = int(argv[5])
        outdir = Path(argv[6])
        if end <= start:
            raise ShotError(f"END ({end}) must be > START ({start})")
        if w <= 0 or h <= 0:
            raise ShotError(f"invalid resolution {w}x{h}")

        shot = load_shot(shot_arg)
        try:
            s_start, _ = shot_bounds(shot["shot"])
        except ShotError:
            s_start = shot["camera"][0]["f"]

        outdir.mkdir(parents=True, exist_ok=True)
        for f in range(start, end):
            out_path = outdir / f"frame_{f:04d}.png"
            dt = render_frame(shot, f, w, h, out_path, shot_start=s_start)
            print(f"shot {shot['shot']} frame {f:04d} -> {out_path} ({dt:.2f}s)")
        return 0
    except ShotError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2
    except ValueError as exc:
        print(f"error: invalid argument: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
