"""Malice-Sue exactly as in Episode 4, with her skin pictures staged for this episode's renderer"""
import importlib.util
from pathlib import Path
F = Path(__file__).resolve().parents[4]/'ep04/assets/characters/malice_sue'; _s = importlib.util.spec_from_file_location('ms_ep04', F/'build_malice_sue.py'); _m = importlib.util.module_from_spec(_s); _s.loader.exec_module(_m)
PREFIX = _m.PREFIX; TEXTURES = [F/'female_pale_col.png', F/'female_pale_nrm.png', F/'female_pale_orm.png']; build = _m.build
