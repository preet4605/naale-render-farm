"""Pipeline adapter: exposes ep02/assets/rebels/character_b.py as character 'rebel_b'."""
import sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "rebels"))
from character_b import PREFIX, build  # noqa: E402,F401
