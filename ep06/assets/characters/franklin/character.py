"""Franklin (Episode 5's approved child, read only)"""
import importlib.util, sys
from pathlib import Path
P = Path(__file__).resolve().parents[4]/'ep05/assets/characters/ben_sue/family_v2/franklin_child/character.py'; s = importlib.util.spec_from_file_location('fr_src', P); M = importlib.util.module_from_spec(s); s.loader.exec_module(M)
PREFIX = M.PREFIX; TEXTURES = []; STAGE_FILES = []
def build(controls=None): return M.build({'compact': True})
