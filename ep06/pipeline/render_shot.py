#!/usr/bin/env python3
"""Render one or more frames of an Episode 3 shot to frame_%04d.png (absolute frame numbers).

Usage:
    python3 ep06/pipeline/render_shot.py SHOT START END_EXCLUSIVE W H OUTDIR
"""
from __future__ import annotations

import json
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
import numpy as np

PIPELINE_DIR = Path(__file__).resolve().parent
if str(PIPELINE_DIR) not in sys.path:
    sys.path.insert(0, str(PIPELINE_DIR))

from build_scene import write_frame_scene, write_matte_scene
from composite import composite_linear, finish_frame, load_png_lin
from fx import render_fx_frame, render_storm_frame
from shotlib import (
    ShotError,
    camera_at,
    dof_at,
    focus_at,
    frame_tag,
    ghost_alpha_at,
    load_shot,
    resolve_project_path,
    sample_times,
    shot_bounds,
    whole_frame,
)


def _run_sculta(
    scene_path: Path,
    out_png: Path,
    w: int,
    h: int,
    frame_offset: int,
    work_dir: Path,
    has_anim: bool = False,
    optics_path: Path | None = None,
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
    if optics_path is not None:
        cmd += ["--optics", optics_path.name]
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


MACRO = (542, 543)  # extreme close-ups: the lens blur of the engine leaves faint dark lines between its depth steps


def _no_blur_lines(rgb):
    """Fill thin, faint dark lines; real dark detail (lashes, iris, seams) is stronger and stays."""
    size = max(3, int(round(rgb.shape[1] / 540 * 5)) | 1)
    kernel = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (size, size))
    lum = np.maximum(rgb @ np.array([0.2126, 0.7152, 0.0722], dtype=np.float32), 1e-5)
    full = cv2.morphologyEx(lum, cv2.MORPH_CLOSE, kernel)
    gain = full / lum
    keep = np.clip((1.75 - gain) / 0.35, 0, 1)  # 1 for faint lines, 0 for strong detail
    return (rgb * (1 + (gain - 1) * keep)[..., None]).astype(np.float32)


def _close_gaps(rgb, alpha):
    """lens blur leaves hairline gaps in the alpha: close them, and only there also fill the dark line in the colour"""
    a = alpha[..., 0] if alpha.ndim == 3 else alpha
    k = max(5, int(round(rgb.shape[1] / 540 * 7)) | 1); kern = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (k, k))
    full = cv2.morphologyEx(a.astype(np.float32), cv2.MORPH_CLOSE, kern)
    gap = cv2.dilate(np.clip((full - a - 0.004) / 0.03, 0, 1), np.ones((3, 3), np.uint8))[..., None]
    rgb = rgb * (1 - gap) + cv2.morphologyEx(rgb.astype(np.float32), cv2.MORPH_CLOSE, kern) * gap
    return rgb.astype(np.float32), (full[..., None] if alpha.ndim == 3 else full).astype(np.float32)


def _ghost_rgb(rgb, alpha, color, t):
    # load_png_lin already supplies un-premultiplied, linear RGB.
    h, w = rgb.shape[:2]
    lum = rgb @ np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)
    a = alpha[..., 0]
    edge = np.clip(a - cv2.GaussianBlur(a, (0, 0), 3.0 * w / 540), 0, 1)
    y = np.arange(h, dtype=np.float32)[:, None]
    bands = 0.88 + 0.12 * np.sin(2 * np.pi * (y / h * 160 - t * 0.5))
    intensity = (0.18 + 1.6 * lum + 2.2 * edge) * bands
    return intensity[..., None] * np.asarray(color, dtype=np.float32)


def render_moment(
    shot: dict[str, Any],
    t: int | float,
    w: int,
    h: int,
    work_dir: Path,
    shot_start: int,
) -> np.ndarray:
    """Render one moment t (may be fractional) and return float32 linear RGB array (H,W,3)."""
    tag = frame_tag(t)
    wf = whole_frame(t)
    cam = camera_at(shot, t)
    roll_deg = float(cam["roll"])
    cam_unrolled = dict(cam, roll=0.0)
    _, bg_blur = focus_at(shot, t)
    shot_dir = Path(shot["shot_dir"])
    frame_offset = max(0, wf - shot_start)
    has_anim = False
    if shot.get("extra"):
        ex_txt = resolve_project_path(shot["extra"], shot_dir).read_text(encoding="utf-8")
        has_anim = ("key(" in ex_txt) and ("t=0)" not in ex_txt or ex_txt.count("key(") > 1)

    optics_path: Path | None = None
    dof = dof_at(shot, t)
    if dof is not None:
        optics_path = work_dir / f"optics_f{tag}.json"
        optics_cfg = {
            "version": 1,
            "dof": {
                "focus_m": float(dof["focus_m"]),
                "fstop": float(dof["fstop"]),
                "max_radius_px": float(dof["max_radius_px"]) * w / 540.0,
                "blades": 6,
            },
        }
        optics_path.write_text(json.dumps(optics_cfg), encoding="utf-8")

    # Render Sculta main pass (always roll 0; roll is applied in compositor)
    fx_passes = []
    scene_path = write_frame_scene(shot, cam_unrolled, work_dir, fx_passes=fx_passes)
    main_png = work_dir / f"main_f{tag}.png"
    _run_sculta(
        scene_path,
        main_png,
        w,
        h,
        frame_offset,
        work_dir,
        has_anim=has_anim,
        optics_path=optics_path,
    )
    sculta_rgb, sculta_alpha = load_png_lin(main_png)
    if optics_path is not None:
        sculta_rgb, sculta_alpha = _close_gaps(sculta_rgb, sculta_alpha)

    # Matte cache per sample so each fractional moment gets matching matte edges
    matte_cache: dict[str, Any] = {}

    def get_matte(prefix: str):
        if prefix not in matte_cache:
            m_scene = write_matte_scene(shot, cam_unrolled, prefix, work_dir)
            m_png = work_dir / f"matte_{prefix}_f{tag}.png"
            _run_sculta(
                m_scene,
                m_png,
                w,
                h,
                frame_offset,
                work_dir,
                has_anim=has_anim,
                optics_path=optics_path,
            )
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
        if "ghost" in ly:
            opacity = ghost_alpha_at(ly, t)
            if opacity == 0:
                continue
            scene = write_frame_scene(shot, cam_unrolled, work_dir, ghost_id=ly["ghost"])
            png = scene.with_suffix(".png")
            _run_sculta(scene, png, w, h, frame_offset, work_dir, optics_path=optics_path)
            rgb, a = load_png_lin(png)
            tinted = rgb * np.asarray(ly["color"], dtype=np.float32) if ly.get("mirror") else _ghost_rgb(rgb, a, ly["color"], t)
            rgb_lin, alpha, is_premul = tinted, a * opacity, False
        elif "fx" in ly:
            if ("from" in ly and t < ly["from"]) or ("to" in ly and t >= ly["to"]):
                continue
            p_path = resolve_project_path(ly["params"], shot_dir)
            rgb_lin, alpha, is_premul = render_fx_frame(
                ly["fx"], t, w, h, cam_unrolled, p_path, work_dir
            )
        elif "storm" in ly:
            rgb_lin, alpha, is_premul = render_storm_frame(
                ly["storm"], t, w, h, cam_unrolled, work_dir
            )
        else:
            raise ShotError(f"unknown layer entry: {ly!r}")

        matte_a = get_matte(ly["matte"]) if ly.get("matte") else None
        if place == "back":
            back_layers.append((rgb_lin, alpha, is_premul, matte_a))
        else:
            front_layers.append((rgb_lin, alpha, is_premul, matte_a))

    for effect in fx_passes:
        front_layers.extend(effect.layers(w, h, get_matte))
    lin = composite_linear(
        w=w,
        h=h,
        back_layers=back_layers,
        sculta_rgb=sculta_rgb,
        sculta_alpha=sculta_alpha,
        front_layers=front_layers,
        grade=shot.get("grade"),
        bg_blur_px=bg_blur,
        roll=roll_deg,
    )
    if shot.get("overlays"):
        import overlays
        lin = overlays.apply(shot, t, lin, w, h)
    return lin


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
        work_dir = Path(tempfile.mkdtemp(prefix=f"ep06_s{shot['shot']}_f{frame}_"))
    assert work_dir is not None
    work_dir.mkdir(parents=True, exist_ok=True)

    try:
        if shot_start is None:
            try:
                shot_start, _ = shot_bounds(shot["shot"])
            except ShotError:
                shot_start = shot["camera"][0]["f"]

        times = sample_times(shot, frame)
        if len(times) == 1:
            lin = render_moment(shot, times[0], w, h, work_dir, shot_start)
        else:
            acc = np.zeros((h, w, 3), dtype=np.float32)
            for t in times:
                acc += render_moment(shot, t, w, h, work_dir, shot_start)
            lin = acc * np.float32(1.0 / len(times))

        if shot.get("overlays"):
            import overlays
            lin = overlays.finish(shot, frame, lin)
        out_rgb_u8 = finish_frame(lin, frame, grade=shot.get("grade"))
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
