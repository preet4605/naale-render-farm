#!/usr/bin/env python3
"""Write rest-pose bone manifests (ep05/pipeline/manifests/<name>.json) for characters."""
from __future__ import annotations

import json
import math
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

from characters import build_character_sculta  # noqa: E402

DEFAULT_CHARACTERS = ("scott", "cassie", "kate", "kamala", "jentorra", "quaz")
OUT_DIR = HERE / "manifests"
LIMB_CHAINS = {
    f"{limb}_{side}": tuple(f"{b}_{side}" for b in chain)
    for limb, chain in (("arm", ("upperarm", "forearm", "hand")), ("leg", ("thigh", "shin", "foot")))
    for side in ("l", "r")
}

_BONE_RE = re.compile(
    r'bone\(\s*name="([^"]+)"\s*,'
    r'\s*at=\(([^,]+),([^,]+),([^)]+)\)\s*,'
    r'\s*to=\(([^,]+),([^,]+),([^)]+)\)'
    r'(?:\s*,\s*parent="([^"]+)")?'
)


def _dist(a: list[float], b: list[float]) -> float:
    return math.sqrt(sum((a[i] - b[i]) ** 2 for i in range(3)))


def _short_name(full: str, prefix: str) -> str:
    tag = f"{prefix}_b_"
    return full[len(tag):] if full.startswith(tag) else full


def build_manifest(name: str) -> dict:
    prefix, src = build_character_sculta({"name": name}, 0, lipsync={})
    bones: dict[str, dict] = {}
    for line in src.splitlines():
        ls = line.strip()
        if not ls.startswith("bone(") or "_b_bind_" in ls:
            continue
        m = _BONE_RE.match(ls)
        if not m:
            continue
        full = m.group(1)
        at = [float(m.group(2)), float(m.group(3)), float(m.group(4))]
        to = [float(m.group(5)), float(m.group(6)), float(m.group(7))]
        parent_full = m.group(8)
        short = _short_name(full, prefix)
        parent = _short_name(parent_full, prefix) if parent_full else None
        bones[short] = {
            "at": at,
            "to": to,
            "parent": parent,
            "length": round(_dist(at, to), 6),
        }

    def _limb(upper: str, lower: str, end: str) -> dict[str, float]:
        return {
            "upper": round(_dist(bones[upper]["at"], bones[lower]["at"]), 6),
            "lower": round(_dist(bones[lower]["at"], bones[end]["at"]), 6),
        }

    has_fingers = any(k.startswith(("index_", "thumb_")) for k in bones)
    height = round(max((b["to"][2] for b in bones.values()), default=0.0), 6)

    return {
        "name": name,
        "prefix": prefix,
        "bones": bones,
        "missing_fingers": not has_fingers,
        "height": height,
        # Veb and the ants lack some limbs: list only complete ones
        "limbs": {
            limb: _limb(*chain) for limb, chain in LIMB_CHAINS.items() if all(b in bones for b in chain)
        },
    }


def main(argv: list[str]) -> int:
    names = argv[1:] if len(argv) > 1 else list(DEFAULT_CHARACTERS)
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    for name in names:
        manifest = build_manifest(name)
        out = OUT_DIR / f"{name}.json"
        out.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
        print(
            f"{name}: prefix={manifest['prefix']} bones={len(manifest['bones'])} "
            f"height={manifest['height']:.3f}m missing_fingers={manifest['missing_fingers']}"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
