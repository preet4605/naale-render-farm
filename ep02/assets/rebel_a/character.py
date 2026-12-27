"""Pipeline adapter: exposes ep02/assets/rebels/character_a.py as character 'rebel_a'."""
import sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "rebels"))
from character_a import PREFIX, build  # noqa: E402,F401
