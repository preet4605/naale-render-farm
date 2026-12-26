"""Episode 2 character adapter for Cassie Lang.

Interface:
    PREFIX: str
    build(controls: dict) -> str
"""
from __future__ import annotations

import sys
from pathlib import Path
from typing import Any

_HERE = Path(__file__).resolve().parent
_HUMAN_DIR = _HERE.parent / "human"

for _p in (str(_HERE), str(_HUMAN_DIR)):
    if _p not in sys.path:
        sys.path.insert(0, _p)

import build_head as _bh
import build_suit as _bs
from human_body import build_body
from human_head import build_head

PREFIX = str(_bs.params.get("prefix", "cs"))

_BODY_CACHE: str | None = None


def _get_body() -> str:
    global _BODY_CACHE
    if _BODY_CACHE is None:
        _BODY_CACHE = build_body(_bs.params)
    return _BODY_CACHE


def build(controls: dict[str, Any] | None = None) -> str:
    """Return complete Sculta source (body + head) with face controls baked in."""
    body = _get_body()
    head_params = dict(_bh.portrait) if hasattr(_bh, "portrait") else dict(_bh.params)
    head_params["controls"] = dict(controls or {})
    head = build_head(head_params)
    return _bs.join(body, head)
