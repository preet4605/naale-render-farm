#!/usr/bin/env python3
"""Prepare work/ folder and layer_a/b/c .sculta files for any shot01*.sculta scene."""
import re
import shutil
import sys
from pathlib import Path


def strip_storm_dome(axia_text: str) -> str:
    out = []
    for line in axia_text.splitlines():
        if line.strip().startswith("ax_storm_dome"):
            continue
        out.append(line)
    return "\n".join(out) + "\n"


def zero_bloom(text: str) -> str:
    def repl(m):
        s = m.group(0)
        return re.sub(r"bloom\s*=\s*[0-9.eE+-]+", "bloom=0", s)
    return re.sub(r"post\([^)]*\)", repl, text)


def strip_lights(text: str) -> str:
    out = []
    for line in text.splitlines():
        ls = line.strip()
        if ls.startswith("spot(") or ls.startswith("light(") or ls.startswith("sun("):
            continue
        out.append(line)
    return "\n".join(out) + "\n"


def make_scott_matte(scott_text: str) -> str:
    """Replace all materials in scott_v2.sculta with pure unlit white emissive for clean matte."""
    out = []
    for line in scott_text.splitlines():
        ls = line.strip()
        if ls.startswith("mat_def("):
            m = re.search(r'mat_def\(\s*("[^"]+"|\'[^\']+\')', ls)
            if m:
                out.append(
                    f"mat_def({m.group(1)}, color=(1,1,1), metallic=0, roughness=1, "
                    f"emissive=(1,1,1), emissive_strength=8)"
                )
                continue
        out.append(line)
    return "\n".join(out) + "\n"


def prepare(scene_path: Path, work_dir: Path):
    shot_dir = scene_path.parent
    work_dir.mkdir(parents=True, exist_ok=True)

    # Copy textures and base includes needed in work_dir
    for pat in ("ax2_*.png", "scott_v2.sculta", "ant_v2.sculta", "axia_v2.sculta",
                "axia_light_v2.sculta", "light_v3.sculta"):
        for src in shot_dir.glob(pat):
            dst = work_dir / src.name
            if not dst.exists() or src.stat().st_mtime > dst.stat().st_mtime:
                shutil.copy2(src, dst)

    # Also handle optional v1 names if referenced
    for name in ("scott.sculta", "ant.sculta", "axia.sculta", "axia_light.sculta"):
        src = shot_dir / name
        if src.exists():
            dst = work_dir / src.name
            if not dst.exists() or src.stat().st_mtime > dst.stat().st_mtime:
                shutil.copy2(src, dst)

    # Create nodome version of axia_v2.sculta
    axia_v2 = (work_dir / "axia_v2.sculta").read_text()
    (work_dir / "axia_v2_nodome.sculta").write_text(strip_storm_dome(axia_v2))

    # Create bloom=0 version of axia_light_v2.sculta and light_v3.sculta
    axia_light_v2 = (work_dir / "axia_light_v2.sculta").read_text()
    (work_dir / "axia_light_v2_nobloom.sculta").write_text(zero_bloom(axia_light_v2))

    light_v3 = (work_dir / "light_v3.sculta").read_text()
    (work_dir / "light_v3_nobloom.sculta").write_text(zero_bloom(light_v3))

    # Create white-matte version of scott_v2.sculta
    scott_v2 = (work_dir / "scott_v2.sculta").read_text()
    (work_dir / "scott_v2_matte.sculta").write_text(make_scott_matte(scott_v2))

    # Parse scene file
    scene_lines = scene_path.read_text().splitlines()

    # Build Layer A: no storm dome, include light_v3.sculta LAST after axia_light_v2, bloom=0
    a_lines = []
    inserted_light_v3 = False
    for line in scene_lines:
        ls = line.strip()
        if ls.startswith('include "axia_v2.sculta"'):
            a_lines.append('include "axia_v2_nodome.sculta"')
            continue
        if ls.startswith('include "axia_light_v2.sculta"'):
            a_lines.append('include "axia_light_v2_nobloom.sculta"')
            continue
        if ls.startswith('include "light_v3.sculta"'):
            a_lines.append('include "light_v3_nobloom.sculta"')
            inserted_light_v3 = True
            continue
        # Remove old inline fill_front override if we're appending light_v3.sculta
        if ls.startswith('spot(name="fill_front"'):
            continue
        if ls.startswith("post("):
            a_lines.append(zero_bloom(ls))
            continue
        a_lines.append(line)
        # Insert light_v3 right after axia_light_v2 include
        if ls.startswith('include "axia_light_v2.sculta"') and not inserted_light_v3:
            pass
    if not inserted_light_v3:
        # Place light_v3 right after the last include line so it overrides axia_light_v2
        idx = 0
        for i, l in enumerate(a_lines):
            if l.strip().startswith("include "):
                idx = i + 1
        a_lines.insert(idx, 'include "light_v3_nobloom.sculta"')
    (work_dir / "layer_a.sculta").write_text("\n".join(a_lines) + "\n")

    # Build Layer B: no storm dome, ONLY ONE light: white-violet spot `flash` at (2,14,9) aimed at (0,0,1.5)
    # Also drop key() lines that reference lights removed from Layer B (e.g. fill_front, warm_side).
    removed_lights = set()
    for txt in (axia_light_v2, light_v3, "\n".join(scene_lines)):
        for l in txt.splitlines():
            ls = l.strip()
            if ls.startswith("spot(") or ls.startswith("light(") or ls.startswith("sun("):
                m = re.search(r'name\s*=\s*["\']([^"\']+)["\']', ls)
                if m:
                    removed_lights.add(m.group(1))
    b_lines = []
    added_flash = False
    for line in scene_lines:
        ls = line.strip()
        if ls.startswith('include "axia_v2.sculta"'):
            b_lines.append('include "axia_v2_nodome.sculta"')
            continue
        if ls.startswith('include "axia_light_v2.sculta"') or ls.startswith('include "light_v3.sculta"'):
            if not added_flash:
                b_lines.append('sky(elevation=28, azimuth=10, turbidity=3.5, strength=0.0)')
                b_lines.append(
                    'spot(name="flash", at=(2,14,9), target=(0,0,1.5), '
                    'angle=60, inner=28, color=(0.86,0.78,1.0), intensity=6500)'
                )
                b_lines.append(
                    'post(exposure=1.3, tonemap="none", bloom=0, vignette=0, grain=0, ao=0)'
                )
                added_flash = True
            continue
        if ls.startswith("spot(") or ls.startswith("light(") or ls.startswith("sun("):
            continue
        if ls.startswith("sky(") or ls.startswith("post("):
            continue
        if ls.startswith("key("):
            m = re.search(r'node\s*=\s*["\']([^"\']+)["\']', ls)
            if m and m.group(1) in removed_lights:
                continue
        b_lines.append(line)
    if not added_flash:
        b_lines.insert(
            0,
            'spot(name="flash", at=(2,14,9), target=(0,0,1.5), '
            'angle=60, inner=28, color=(0.86,0.78,1.0), intensity=6500)'
        )
    (work_dir / "layer_b.sculta").write_text("\n".join(b_lines) + "\n")

    # Build Layer C: matte of Scott alone
    c_lines = [
        'include "scott_v2_matte.sculta"',
        'sky(elevation=0, azimuth=0, turbidity=1, strength=0)',
        'post(exposure=1.0, tonemap="none", bloom=0, vignette=0, grain=0, ao=0)',
    ]
    for line in scene_lines:
        ls = line.strip()
        if ls.startswith("camera(") or ls.startswith("anim("):
            c_lines.append(ls)
        elif ls.startswith("key(") and ('node="camera"' in ls or 'node="sc_' in ls):
            c_lines.append(ls)
        elif ls.startswith("foot_lock(") and "sc_" in ls:
            c_lines.append(ls)
    (work_dir / "layer_c.sculta").write_text("\n".join(c_lines) + "\n")

    print(f"Prepared layer_a.sculta, layer_b.sculta, layer_c.sculta in {work_dir}")


if __name__ == "__main__":
    scene = Path(sys.argv[1]) if len(sys.argv) > 1 else Path("sculta-ep02/shot01/shot01.sculta")
    work = Path(sys.argv[2]) if len(sys.argv) > 2 else Path("sculta-ep02/hybrid/work")
    prepare(scene, work)
