#!/usr/bin/env python3
"""Build a self-contained single-frame Sculta scene (and optional matte scene)."""
from __future__ import annotations

import os
import re
import shutil
from pathlib import Path
from typing import Any

from shotlib import ShotError, resolve_project_path


def _zero_sculta_post(text: str) -> str:
    """Turn off bloom, grain, and vignette inside Sculta; keep tonemap and exposure."""
    def repl(m: re.Match[str]) -> str:
        s = m.group(0)
        for key in ("bloom", "grain", "vignette"):
            if re.search(rf"\b{key}\s*=", s):
                s = re.sub(rf"\b{key}\s*=\s*[0-9.eE+-]+", f"{key}=0", s)
            else:
                s = s[:-1] + f", {key}=0)"
        return s

    return re.sub(r"post\([^)]*\)", repl, text)


def _link_or_copy(src: Path, dst: Path) -> None:
    """Copy file into work_dir (Sculta rejects symlinks escaping allowed roots)."""
    if dst.is_symlink():
        dst.unlink()
    if dst.exists() and dst.stat().st_size == src.stat().st_size and dst.stat().st_mtime >= src.stat().st_mtime:
        return
    shutil.copy2(src, dst)


def _stage_textures_for_sculta(sculta_path: Path, work_dir: Path) -> dict[str, str]:
    """Copy sibling image textures and nested includes into work_dir; return include rename map."""
    parent = sculta_path.parent
    text = sculta_path.read_text(encoding="utf-8")
    inc_map: dict[str, str] = {}
    # Stage any referenced PNG/JPG files in the same folder
    for tex in re.findall(r'["\']([^"\']+\.(?:png|jpg|jpeg))["\']', text, flags=re.IGNORECASE):
        tp = Path(tex)
        if tp.is_absolute():
            continue
        src = parent / tp
        if src.is_file():
            dst = work_dir / tp.name
            dst.parent.mkdir(parents=True, exist_ok=True)
            _link_or_copy(src, dst)
    # Stage nested include "..." into work_dir flat (avoid '..' escaping allowed roots)
    for inc in re.findall(r'^\s*include\s+["\']([^"\']+)["\']', text, flags=re.MULTILINE):
        ip = Path(inc)
        src = ip if ip.is_absolute() else (parent / ip)
        if src.is_file():
            dst_name = ip.name
            dst = work_dir / dst_name
            nested_map = _stage_textures_for_sculta(src, work_dir)
            if nested_map:
                sub_txt = src.read_text(encoding="utf-8")
                for old, new in nested_map.items():
                    sub_txt = sub_txt.replace(f'"{old}"', f'"{new}"').replace(f"'{old}'", f"'{new}'")
                dst.write_text(sub_txt, encoding="utf-8")
            else:
                _link_or_copy(src, dst)
            inc_map[inc] = dst_name
    return inc_map


def _rewrite_includes(text: str, inc_map: dict[str, str]) -> str:
    for old, new in inc_map.items():
        text = text.replace(f'"{old}"', f'"{new}"').replace(f"'{old}'", f"'{new}'")
    return text


def stage_scene_assets(shot: dict[str, Any], work_dir: Path) -> tuple[list[str], list[str], str | None]:
    """Copy all sets, lights (post zeroed), extra, and their textures into work_dir."""
    work_dir.mkdir(parents=True, exist_ok=True)
    shot_dir = Path(shot["shot_dir"])

    set_names: list[str] = []
    for i, s in enumerate(shot["sets"]):
        src = resolve_project_path(s, shot_dir)
        inc_map = _stage_textures_for_sculta(src, work_dir)
        dst_name = f"set_{i}_{src.name}"
        dst = work_dir / dst_name
        if inc_map:
            dst.write_text(_rewrite_includes(src.read_text(encoding="utf-8"), inc_map), encoding="utf-8")
        else:
            _link_or_copy(src, dst)
        set_names.append(dst_name)

    light_names: list[str] = []
    for i, l in enumerate(shot["lights"]):
        src = resolve_project_path(l, shot_dir)
        inc_map = _stage_textures_for_sculta(src, work_dir)
        dst_name = f"light_{i}_{src.name}"
        dst = work_dir / dst_name
        txt = _rewrite_includes(src.read_text(encoding="utf-8"), inc_map)
        dst.write_text(_zero_sculta_post(txt), encoding="utf-8")
        light_names.append(dst_name)

    extra_name: str | None = None
    if shot.get("extra"):
        src = resolve_project_path(shot["extra"], shot_dir)
        inc_map = _stage_textures_for_sculta(src, work_dir)
        extra_name = f"extra_{src.name}"
        dst = work_dir / extra_name
        txt = _rewrite_includes(src.read_text(encoding="utf-8"), inc_map)
        dst.write_text(_zero_sculta_post(txt), encoding="utf-8")

    return set_names, light_names, extra_name


def write_frame_scene(
    shot: dict[str, Any],
    cam: dict[str, Any],
    work_dir: Path,
    marker_world: tuple[float, float, float] | None = None,
    marker_radius: float = 0.08,
) -> Path:
    """Write a single-frame Sculta scene with a direct static camera matching cam exactly."""
    set_names, light_names, extra_name = stage_scene_assets(shot, work_dir)
    eye = cam["eye"]
    tgt = cam["target"]
    fov = float(cam["fov"])
    roll = float(cam["roll"])

    lines: list[str] = [
        'units("m")',
        f"# Auto-generated by ep02/pipeline/build_scene.py for shot {shot['shot']} frame {cam['frame']}",
    ]
    for s in set_names:
        lines.append(f'include "{s}"')
    for l in light_names:
        lines.append(f'include "{l}"')
    if extra_name:
        lines.append(f'include "{extra_name}"')

    if marker_world is not None:
        mx, my, mz = marker_world
        lines.append(
            'mat_def("pipmarker_mat", color=(0,1,0), metallic=0, roughness=1, '
            'emissive=(0,1,0), emissive_strength=4)'
        )
        lines.append(
            f'pipmarker = sphere(r={marker_radius:.5f}, at=({mx:.6f},{my:.6f},{mz:.6f})) '
            '| mat("pipmarker_mat")'
        )

    lines.append("anim(fps=24)")
    roll_part = f", roll={roll:.6f}" if abs(roll) > 1e-6 else ""
    lines.append(
        f"camera(eye=({eye[0]:.7f},{eye[1]:.7f},{eye[2]:.7f}), "
        f"target=({tgt[0]:.7f},{tgt[1]:.7f},{tgt[2]:.7f}), fov={fov:.6f}{roll_part})"
    )
    scene_path = work_dir / f"scene_f{int(cam['frame']):04d}.sculta"
    scene_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return scene_path


def write_matte_scene(
    shot: dict[str, Any],
    cam: dict[str, Any],
    prefix: str,
    work_dir: Path,
) -> Path:
    """Write a white-emissive matte scene containing only geometry parts matching prefix."""
    shot_dir = Path(shot["shot_dir"])
    sources: list[Path] = [resolve_project_path(s, shot_dir) for s in shot["sets"]]
    if shot.get("extra"):
        sources.append(resolve_project_path(shot["extra"], shot_dir))

    # Expand one level of includes from extra/sets so prefixes inside included characters are found
    expanded: list[Path] = []
    seen: set[Path] = set()
    for src in sources:
        rs = src.resolve()
        if rs in seen:
            continue
        seen.add(rs)
        expanded.append(src)
        txt = src.read_text(encoding="utf-8")
        for inc in re.findall(r'^\s*include\s+["\']([^"\']+)["\']', txt, flags=re.MULTILINE):
            ip = Path(inc)
            sub = ip if ip.is_absolute() else (src.parent / ip)
            if sub.is_file() and sub.resolve() not in seen:
                seen.add(sub.resolve())
                expanded.append(sub)

    matched_lines: list[str] = []
    for src in expanded:
        for line in src.read_text(encoding="utf-8").splitlines():
            ls = line.strip()
            if not ls or ls.startswith("#"):
                continue
            if ls.startswith(prefix) and "=" in ls:
                # Replace material assignment with unlit white matte
                cleaned = re.sub(r'\|\s*mat\([^)]*\)', '| mat("pipmatte")', ls)
                if '| mat("pipmatte")' not in cleaned:
                    cleaned += ' | mat("pipmatte")'
                matched_lines.append(cleaned)
            elif ls.startswith("bone(") and prefix in ls:
                matched_lines.append(ls)
            elif ls.startswith("skin(") and prefix in ls:
                matched_lines.append(ls)
            elif ls.startswith("key(") and f'node="{prefix}' in ls:
                matched_lines.append(ls)

    if not matched_lines:
        raise ShotError(f"matte prefix '{prefix}' matched no parts in shot {shot['shot']}")

    eye = cam["eye"]
    tgt = cam["target"]
    fov = float(cam["fov"])
    roll = float(cam["roll"])
    roll_part = f", roll={roll:.6f}" if abs(roll) > 1e-6 else ""

    lines = [
        'units("m")',
        'mat_def("pipmatte", color=(1,1,1), metallic=0, roughness=1, emissive=(1,1,1), emissive_strength=8)',
        'sky(elevation=0, azimuth=0, turbidity=1, strength=0)',
        'post(exposure=1.0, tonemap="none", bloom=0, vignette=0, grain=0, ao=0)',
        *matched_lines,
        "anim(fps=24)",
        f"camera(eye=({eye[0]:.7f},{eye[1]:.7f},{eye[2]:.7f}), "
        f"target=({tgt[0]:.7f},{tgt[1]:.7f},{tgt[2]:.7f}), fov={fov:.6f}{roll_part})",
    ]
    safe_prefix = re.sub(r"[^a-zA-Z0-9_]+", "_", prefix)
    out = work_dir / f"matte_{safe_prefix}_f{int(cam['frame']):04d}.sculta"
    out.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return out
