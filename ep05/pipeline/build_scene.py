#!/usr/bin/env python3
"""Build a self-contained single-frame Sculta scene (and optional matte scene)."""
from __future__ import annotations

import math
import os
import re
from collections import Counter
import shutil
from pathlib import Path
from typing import Any

from characters import character_prefix, euler_zyx_to_mat, stage_characters
from shotlib import (
    ShotError,
    as_time,
    frame_tag,
    prop_rot_at,
    prop_transform_at,
    prop_visible_at,
    resolve_project_path,
    whole_frame,
)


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
    for tex in re.findall(r'["\']([^"\']+\.(?:png|jpg|jpeg|obj))["\']', text, flags=re.IGNORECASE):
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


def _transform_point_z(pt: tuple[float, float, float], at: list[float], rot_z: float, scale: float) -> tuple[float, float, float]:
    px, py, pz = pt[0] * scale, pt[1] * scale, pt[2] * scale
    ang = math.radians(rot_z)
    cs, sn = math.cos(ang), math.sin(ang)
    rx = px * cs - py * sn
    ry = px * sn + py * cs
    return rx + at[0], ry + at[1], pz + at[2]


_SKIP_PREFIXES = (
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


def _transform_point_3d(
    pt: tuple[float, float, float],
    at: list[float] | tuple[float, float, float],
    rot: list[float] | tuple[float, float, float],
    scale: float,
) -> tuple[float, float, float]:
    px, py, pz = pt[0] * scale, pt[1] * scale, pt[2] * scale
    M = euler_zyx_to_mat(float(rot[0]), float(rot[1]), float(rot[2]))
    rx = M[0][0] * px + M[0][1] * py + M[0][2] * pz
    ry = M[1][0] * px + M[1][1] * py + M[1][2] * pz
    rz = M[2][0] * px + M[2][1] * py + M[2][2] * pz
    return rx + at[0], ry + at[1], rz + at[2]


def _read_bone_head(char_text: str, bone_short: str) -> tuple[str, tuple[float, float, float]]:
    """Read full bone name and rest-pose head (at) from a character's bone() line."""
    pat = re.compile(
        rf'bone\(\s*name\s*=\s*["\']([A-Za-z0-9_]*?_b_{re.escape(bone_short)})["\']'
        rf'[^)]*\bat\s*=\s*\(\s*([0-9.eE+-]+)\s*,\s*([0-9.eE+-]+)\s*,\s*([0-9.eE+-]+)\s*\)'
    )
    m = pat.search(char_text)
    if not m:
        raise ShotError(f"bone '{bone_short}' not found in character bone() lines")
    return m.group(1), (float(m.group(2)), float(m.group(3)), float(m.group(4)))


def _transform_prop_sculta(
    text: str,
    at: list[float] | tuple[float, float, float],
    rot_z: float,
    scale: float,
    mat_prefix: str = "",
    part_prefix: str = "",
    rot_xyz: list[float] | tuple[float, float, float] | None = None,
    skin_bone: str | None = None,
) -> str:
    """Apply scale -> rot(rx,ry,rz) -> move(at) to every part line and pivot in a prop file."""
    mat_map: dict[str, str] = {}
    if mat_prefix:
        for m in re.finditer(r'mat_def\(\s*["\']([^"\']+)["\']', text):
            name = m.group(1)
            mat_map[name] = f"{mat_prefix}{name}"

    rot = tuple(float(x) for x in rot_xyz) if rot_xyz is not None else (0.0, 0.0, float(rot_z))

    tf_parts: list[str] = []
    if abs(scale - 1.0) > 1e-6:
        tf_parts.append(f"scale({scale:.6f})")
    if any(abs(r) > 1e-6 for r in rot):
        tf_parts.append(f"rot({rot[0]:.6f},{rot[1]:.6f},{rot[2]:.6f})")
    if any(abs(v) > 1e-6 for v in at):
        tf_parts.append(f"move({at[0]:.6f},{at[1]:.6f},{at[2]:.6f})")
    tf_chain = (" | " + " | ".join(tf_parts)) if tf_parts else ""

    def _xform_pivot(m: re.Match[str]) -> str:
        px, py, pz = float(m.group(1)), float(m.group(2)), float(m.group(3))
        nx, ny, nz = _transform_point_3d((px, py, pz), at, rot, scale)
        return f"pivot(({nx:.6f},{ny:.6f},{nz:.6f}))"

    part_map: dict[str, str] = {}
    part_names: list[str] = []
    if part_prefix:
        for raw in text.splitlines():
            ls = raw.strip()
            if not ls or ls.startswith("#") or ls.startswith(_SKIP_PREFIXES):
                continue
            m_assign = re.match(r'^([A-Za-z_][A-Za-z0-9_]*)\s*=\s*(.+)$', ls)
            if m_assign:
                old_p = m_assign.group(1)
                part_map[old_p] = f"{part_prefix}{old_p}"

    def _rename_refs(rhs: str) -> str:
        # A part may use earlier parts of the same file: rename those too, never text in quotes.
        def one(m: re.Match[str]) -> str:
            return m.group(0) if m.group(1) is None else part_map.get(m.group(1), m.group(1))
        return re.sub(r'"[^"]*"|\'[^\']*\'|(?<![\w.])([A-Za-z_]\w*)(?!\w|\s*[(=])', one, rhs)

    out_lines: list[str] = []
    for raw in text.splitlines():
        ls = raw.strip()
        if not ls or ls.startswith("#"):
            out_lines.append(raw)
            continue
        m_inst = re.match(r'^inst\(\s*([A-Za-z_]\w*)\s*,\s*name\s*=\s*"([^"]+)"\s*,\s*at\s*=\s*\[(.*)\]\s*\)$', ls)
        if m_inst:  # copies of a part: same new name, offsets turned and scaled with the prop
            offs = re.findall(r'\(([^()]*)\)', m_inst.group(3))
            moved = [_transform_point_3d(tuple(float(v) for v in o.split(",")), (0.0, 0.0, 0.0), rot, scale) for o in offs]
            pts = ",".join("(%.6f,%.6f,%.6f)" % tuple(v) for v in moved)
            old_p = m_inst.group(1)
            out_lines.append(f'inst({part_map.get(old_p, old_p)},name="{part_prefix}{m_inst.group(2)}",at=[{pts}])')
            continue
        if ls.startswith(_SKIP_PREFIXES):
            line = raw
            if mat_map and ls.startswith("mat_def("):
                for old, new in mat_map.items():
                    line = re.sub(rf'mat_def\(\s*["\']{re.escape(old)}["\']', f'mat_def("{new}"', line)
            out_lines.append(line)
            continue
        m_assign = re.match(r'^(\s*)([A-Za-z_][A-Za-z0-9_]*)(\s*=\s*)(.+)$', raw)
        if not m_assign:
            out_lines.append(raw)
            continue
        indent, pname, eq, rhs = m_assign.group(1), m_assign.group(2), m_assign.group(3), m_assign.group(4)
        new_pname = part_map.get(pname, pname)
        part_names.append(new_pname)
        if part_map:
            rhs = _rename_refs(rhs)
        if mat_map:
            for old, new in mat_map.items():
                rhs = re.sub(rf'\bmat\(\s*["\']{re.escape(old)}["\']\s*\)', f'mat("{new}")', rhs)
        if tf_chain:
            # Insert transform chain before | mat(, | pivot(, or | smooth( (first matching metadata stage)
            m_ins = re.search(r'\s*\|\s*(?:mat|pivot|smooth)\(', rhs)
            if m_ins:
                rhs = rhs[: m_ins.start()] + tf_chain + rhs[m_ins.start() :]
            else:
                rhs = rhs + tf_chain
            # Also transform pivot((x,y,z)) coordinates
            rhs = re.sub(
                r'pivot\(\(\s*([0-9.eE+-]+)\s*,\s*([0-9.eE+-]+)\s*,\s*([0-9.eE+-]+)\s*\)\)',
                _xform_pivot,
                rhs,
            )
        out_lines.append(indent + new_pname + eq + rhs)
    if skin_bone:
        for pn in part_names:
            out_lines.append(
                f'skin(part="{pn}",bones=["{skin_bone}"],max_influences=1,skinning="dqs")'
            )
    return "\n".join(out_lines) + "\n"


def stage_props(
    shot: dict[str, Any],
    frame: float,
    work_dir: Path,
    char_names: list[str] | None = None,
) -> list[str]:
    """Copy and transform all visible shot props for the given frame into work_dir."""
    props = shot.get("props") or []
    if not props:
        return []
    work_dir.mkdir(parents=True, exist_ok=True)
    shot_dir = Path(shot["shot_dir"])
    chars = shot.get("characters") or []
    prop_names: list[str] = []
    tag = frame_tag(frame)
    for i, prop in enumerate(props):
        if not prop_visible_at(prop, frame):
            continue
        src = resolve_project_path(prop["file"], shot_dir)
        inc_map = _stage_textures_for_sculta(src, work_dir)
        txt = _rewrite_includes(src.read_text(encoding="utf-8"), inc_map)
        txt = _zero_sculta_post(txt)
        attach = prop.get("attach")
        if attach is not None:
            cname = attach["character"]
            cidx = next(
                (idx for idx, c in enumerate(chars) if c.get("id", c["name"]) == cname),
                None,
            )
            if cidx is None:
                raise ShotError(f"props[{i}]['attach']: character '{cname}' not found in shot")
            if char_names is None:
                char_names = stage_characters(shot, frame, work_dir)
            char_txt = (work_dir / char_names[cidx]).read_text(encoding="utf-8")
            bone_full, bone_head = _read_bone_head(char_txt, attach["bone"])
            off = attach.get("at", [0.0, 0.0, 0.0])
            rot = attach.get("rot", [0.0, 0.0, 0.0])
            scale = float(prop.get("scale", 1.0))
            at_world = [
                bone_head[0] + float(off[0]),
                bone_head[1] + float(off[1]),
                bone_head[2] + float(off[2]),
            ]
            txt = _transform_prop_sculta(
                txt,
                at_world,
                0.0,
                scale,
                mat_prefix=f"p{i}_",
                part_prefix=f"p{i}_",
                rot_xyz=rot,
                skin_bone=bone_full,
            )
        else:
            at, rot_z, scale = prop_transform_at(prop, frame)
            txt = _transform_prop_sculta(
                txt,
                at,
                rot_z,
                scale,
                mat_prefix=f"p{i}_",
                part_prefix=f"p{i}_",
                rot_xyz=prop_rot_at(prop, frame),
            )
        dst_name = f"prop_{i}_{src.stem}_f{tag}.sculta"
        (work_dir / dst_name).write_text(txt, encoding="utf-8")
        prop_names.append(dst_name)
    return prop_names


def _expand_includes_text(
    src_path: Path,
    base_dir: Path,
    seen: set[Path] | None = None,
) -> list[str]:
    """Recursively expand include "..." lines into raw text lines, stripping units()."""
    if seen is None:
        seen = set()
    rs = src_path.resolve()
    if rs in seen:
        return []
    seen.add(rs)
    if not src_path.is_file():
        return []
    out: list[str] = []
    for raw in src_path.read_text(encoding="utf-8").splitlines():
        ls = raw.strip()
        # Drop comments: the word "include" inside one would trigger Sculta's 2 MiB include limit
        if ls.startswith("units(") or ls.startswith("#"):
            continue
        m = re.match(r'^include\s+["\']([^"\']+)["\']', ls)
        if m:
            ip = Path(m.group(1))
            sub = ip if ip.is_absolute() else (src_path.parent / ip)
            if not sub.is_file() and not ip.is_absolute():
                sub = base_dir / ip.name
            if sub.is_file():
                out.extend(_expand_includes_text(sub, base_dir, seen))
            continue
        out.append(raw)
    return out


def _keep_last_directives(lines: list[str], prefixes: tuple[str, ...]) -> list[str]:
    """Keep only the last occurrence of each directive prefix (e.g. post(, sky())."""
    last_idx: dict[str, int] = {}
    for idx, line in enumerate(lines):
        ls = line.strip()
        for p in prefixes:
            if ls.startswith(p):
                last_idx[p] = idx
    out: list[str] = []
    for idx, line in enumerate(lines):
        ls = line.strip()
        drop = False
        for p in prefixes:
            if ls.startswith(p) and last_idx.get(p) != idx:
                drop = True
                break
        if not drop:
            out.append(line)
    return out


def _character_match(chars, cid):
    return next(((i, ch) for i, ch in enumerate(chars) if ch.get("id", ch["name"]) == cid), None)


def write_frame_scene(
    shot: dict[str, Any],
    cam: dict[str, Any],
    work_dir: Path,
    marker_world: tuple[float, float, float] | None = None,
    marker_radius: float = 0.08,
    *, ghost_id: str | None = None,
    fx_passes: list | None = None,
) -> Path:
    """Write a self-contained single-frame Sculta scene with no include lines."""
    assets = shot if ghost_id is None else dict(shot, sets=[], extra=None)
    set_names, light_names, extra_name = stage_scene_assets(assets, work_dir)
    frame = cam["frame"]
    tag = frame_tag(frame)
    char_names = stage_characters(shot, frame, work_dir)
    chars = shot.get("characters") or []
    if ghost_id is None:
        # Attachments and IK still need the original character indices.
        prop_names = stage_props(shot, frame, work_dir, char_names=char_names)
        char_names = [name for name, ch in zip(char_names, chars) if not ch.get("ghost")]
    else:
        match = _character_match(chars, ghost_id)
        if match is None or not match[1].get("ghost"):
            raise ShotError(f"unknown ghost '{ghost_id}'")
        char_names = [char_names[match[0]]]
        prop_names = []
    eye = cam["eye"]
    tgt = cam["target"]
    fov = float(cam["fov"])

    body_lines: list[str] = []
    seen_inc: set[Path] = set()
    ordered_names = [*set_names, *char_names, *prop_names, *light_names]
    if extra_name:
        ordered_names.append(extra_name)
    for name in ordered_names:
        body_lines.extend(_expand_includes_text(work_dir / name, work_dir, seen_inc))

    body_lines = _keep_last_directives(body_lines, ("post(", "sky("))

    lines: list[str] = [
        'units("m")',
        f"# Auto-generated by ep05/pipeline/build_scene.py for shot {shot['shot']} frame {frame}",
        *body_lines,
    ]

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

    if ghost_id is None and shot.get("fx5"):
        import sys
        root = str(Path(__file__).resolve().parents[1] / "assets")
        if root not in sys.path:
            sys.path.append(root)
        from fx5 import generate
        for effect in generate(shot["fx5"], cam):
            lines.extend(effect.lines)
            if fx_passes is not None:
                fx_passes.append(effect)
    lines.append("anim(fps=24)")
    lines.append(
        f"camera(eye=({eye[0]:.7f},{eye[1]:.7f},{eye[2]:.7f}), "
        f"target=({tgt[0]:.7f},{tgt[1]:.7f},{tgt[2]:.7f}), fov={fov:.6f})"
    )
    stem = "scene" if ghost_id is None else f"ghost_{ghost_id}"
    scene_path = work_dir / f"{stem}_f{tag}.sculta"
    scene_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return scene_path


def _whole_statements(lines: list[str]) -> list[str]:
    """Join statements written over several lines, so an inner "color=(...)," is not read as a part."""
    out, buf, depth = [], "", 0
    for line in lines:
        ls = line.strip()
        if not ls or ls.startswith("#"):
            continue
        buf = f"{buf} {ls}" if buf else ls
        code = re.sub(r'"[^"]*"', "", ls).split("#")[0]
        depth += sum(code.count(c) for c in "([{") - sum(code.count(c) for c in ")]}")
        if depth <= 0:
            out.append(buf)
            buf, depth = "", 0
    return out + ([buf] if buf else [])


def write_matte_scene(
    shot: dict[str, Any],
    cam: dict[str, Any],
    prefix: str,
    work_dir: Path,
) -> Path:
    """Write a self-contained white-emissive matte scene containing only geometry parts matching prefix."""
    frame = cam["frame"]
    tag = frame_tag(frame)
    char_names = stage_characters(shot, frame, work_dir)
    chars = shot.get("characters") or []
    char_match = _character_match(chars, prefix)

    matched_lines: list[str] = []
    if char_match is not None:
        # Exact character-id matte: expand only that character's staged file so 'sc_' never catches 'sc_scott_b_'.
        cidx, ch = char_match
        cprefix = character_prefix(ch)
        all_lines = _whole_statements(_expand_includes_text(work_dir / char_names[cidx], work_dir, set()))
        names = Counter(w for l in all_lines for w in re.findall(r"[A-Za-z_]\w*", re.sub(r'"[^"]*"', "", l)))
        for line in all_lines:
            ls = line.strip()
            if not ls or ls.startswith("#"):
                continue
            if re.match(r"[A-Za-z_]\w*\s*=", ls):  # every part of this file, also a held shield with its own prefix
                cleaned = re.sub(r'\|\s*mat\((?:[^()]|\([^()]*\))*\)', '| mat("pipmatte")', ls)
                if '| mat("pipmatte")' not in cleaned and names[ls.split("=")[0].strip()] < 2:
                    cleaned += ' | mat("pipmatte")'  # a name used again is a helper (curve, outline), not a part
                matched_lines.append(cleaned)
            elif ls.startswith("bone(") and f"{cprefix}_" in ls:
                matched_lines.append(ls)
            elif ls.startswith("skin(") and f"{cprefix}_" in ls:
                matched_lines.append(ls)
            elif ls.startswith("key(") and f'node="{cprefix}_b_' in ls:
                matched_lines.append(ls)
    else:
        shot_dir = Path(shot["shot_dir"])
        sources: list[Path] = [resolve_project_path(s, shot_dir) for s in shot["sets"]]
        for prop in shot.get("props") or []:
            if not prop_visible_at(prop, frame):
                continue
            sources.append(resolve_project_path(prop["file"], shot_dir))
        for l in shot.get("lights") or []:
            sources.append(resolve_project_path(l, shot_dir))
        if shot.get("extra"):
            sources.append(resolve_project_path(shot["extra"], shot_dir))

        all_lines: list[str] = []
        seen: set[Path] = set()
        for src in sources:
            all_lines.extend(_expand_includes_text(src, work_dir, seen))
        for cname in char_names:
            all_lines.extend(_expand_includes_text(work_dir / cname, work_dir, seen))

        for line in all_lines:
            ls = line.strip()
            if not ls or ls.startswith("#"):
                continue
            if ls.startswith(prefix) and "=" in ls:
                # Replace material assignment with unlit white matte
                cleaned = re.sub(r'\|\s*mat\((?:[^()]|\([^()]*\))*\)', '| mat("pipmatte")', ls)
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

    lines = [
        'units("m")',
        'mat_def("pipmatte", color=(1,1,1), metallic=0, roughness=1, emissive=(1,1,1), emissive_strength=8)',
        'sky(elevation=0, azimuth=0, turbidity=1, strength=0)',
        'post(exposure=1.0, tonemap="none", bloom=0, vignette=0, grain=0, ao=0)',
        *matched_lines,
        "anim(fps=24)",
        f"camera(eye=({eye[0]:.7f},{eye[1]:.7f},{eye[2]:.7f}), "
        f"target=({tgt[0]:.7f},{tgt[1]:.7f},{tgt[2]:.7f}), fov={fov:.6f})",
    ]
    safe_prefix = re.sub(r"[^a-zA-Z0-9_]+", "_", prefix)
    out = work_dir / f"matte_{safe_prefix}_f{tag}.sculta"
    out.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return out
