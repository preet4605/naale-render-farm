"""Episode 5 film character module for Doombot (from native_candidate doombots.py).

API expected by ep05/pipeline/characters.py:
  PREFIX: "db"
  TEXTURES: []  (shared procedural materials, no external textures)
  STAGE_FILES: []
  build(controls: dict) -> str  (complete Sculta scene text with 15 bones)

Controls:
  power: 1.0..0.0  (eyes and chest light go out; at 0.0 head and arms hang)
  weapon: 0.0..1.0 (raises right arm/weapon; 0.5 = half up)
  variant: "watch" | "bulwark" | "warden" | "scout" (default "watch")
  lod: 0 | 1       (0 = hero 15-bone rig, 1 = light bone-free far version)
"""
from __future__ import annotations

import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

from doombots_base import Bot, VARIANTS, num, vec  # noqa: E402

PREFIX = "db"
TEXTURES: list[Path] = []
STAGE_FILES: list[Path] = []


def _clamp01(val: object, default: float = 0.0) -> float:
    try:
        x = float(val)  # type: ignore[arg-type]
    except (TypeError, ValueError):
        x = default
    return max(0.0, min(1.0, x))


def build(controls: dict | None = None) -> str:
    ctrl = controls or {}
    power = _clamp01(ctrl.get("power", 1.0), 1.0)
    weapon = _clamp01(ctrl.get("weapon", 0.0), 0.0)
    variant = str(ctrl.get("variant", "watch"))
    if variant not in VARIANTS:
        variant = "watch"
    lod = int(ctrl.get("lod", 0))

    rig = (lod == 0)
    bot = Bot(PREFIX, variant, lod, (0, 0, 0), rig)
    src = bot.build()

    # Scale red eye emissive by power; at power=0 eyes go completely dark
    eye_str = round(2.5 * power, 3)
    eye_col = (
        round(0.03 + 0.32 * power, 3),
        round(0.02 + 0.005 * power, 3),
        round(0.02 + 0.008 * power, 3),
    )
    eye_em = (round(1.0 * power, 3), round(0.045 * power, 3), round(0.04 * power, 3))
    lines = []
    for line in src.splitlines():
        if line.startswith(f'mat_def("{PREFIX}_a_red",'):
            lines.append(
                f'mat_def("{PREFIX}_a_red",color={vec(eye_col)},emissive={vec(eye_em)},'
                f'emissive_strength={num(eye_str)},roughness=.47)'
            )
        else:
            lines.append(line)

    # Add chest power indicator core (goes dark when power=0)
    chest_str = round(2.2 * power, 3)
    chest_col = (
        round(0.04 + 0.16 * power, 3),
        round(0.05 + 0.78 * power, 3),
        round(0.04 + 0.28 * power, 3),
    )
    chest_em = (round(0.18 * power, 3), round(0.95 * power, 3), round(0.32 * power, 3))
    lines.append(
        f'mat_def("{PREFIX}_a_chest_glow",color={vec(chest_col)},emissive={vec(chest_em)},'
        f'emissive_strength={num(chest_str)},roughness=.35)'
    )
    f = bot.f
    lines.append(
        f'{PREFIX}_m_chest_core = sphere(1,segs={8 if lod else 14},rings={6 if lod else 10}) '
        f'| scale({num(0.036 * bot.w * f)},{num(0.018 * f)},{num(0.036 * f)}) '
        f'| move(0,{num(-0.164 * f)},{num(1.37 * f)}) | smooth(angle=60) | mat("{PREFIX}_a_chest_glow")'
    )
    if rig:
        lines.append(
            f'skin(part="{PREFIX}_m_chest_core",bones=["{PREFIX}_b_chest"],max_influences=1,skinning="dqs")'
        )

    # Pose keys: weapon raises right arm; power=0 hangs head and arms
    if rig:
        if power <= 0.05:
            # Powered down: head and arms hang
            lines.append(f'key(node="{PREFIX}_b_head",t=0,rot=(28,0,6))')
            lines.append(f'key(node="{PREFIX}_b_upperarm_l",t=0,rot=(8,0,-6))')
            lines.append(f'key(node="{PREFIX}_b_forearm_l",t=0,rot=(-4,0,0))')
            lines.append(f'key(node="{PREFIX}_b_upperarm_r",t=0,rot=(10,0,6))')
            lines.append(f'key(node="{PREFIX}_b_forearm_r",t=0,rot=(-5,0,0))')
        elif weapon > 0.01:
            # Weapon raised (weapon=0.5 -> half up, weapon=1.0 -> aim forward)
            ua_x = round(-68.0 * weapon, 2)
            fa_x = round(-22.0 * weapon, 2)
            lines.append(f'key(node="{PREFIX}_b_upperarm_r",t=0,rot=({num(ua_x)},0,0))')
            lines.append(f'key(node="{PREFIX}_b_forearm_r",t=0,rot=({num(fa_x)},0,0))')

    return "\n".join(lines) + "\n"
