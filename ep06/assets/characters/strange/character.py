"""Doctor Strange as a film character. Controls: face set, look_x, look_y (.5 = straight)"""
import importlib.util, sys
from pathlib import Path
import packchar
H = Path(__file__).resolve().parent
def _load(n, p): s = importlib.util.spec_from_file_location(n, p); m = importlib.util.module_from_spec(s); s.loader.exec_module(m); return m
sys.path.insert(0, str(H)); S = _load('ds_build', H/'build_strange.py'); WC = _load('wa_char', H.parent/'wanda/character.py')
PREFIX = 'ds'; TEXTURES = []; STAGE_FILES = []; D = packchar.TMP/'strange'
def build(controls=None):
    c = controls or {}; S.make(D, WC.face(c)); t = (D/'strange.sculta').read_text(encoding='utf-8'); t = WC.eyes(t, 'dx', 0, 2*float(c.get('look_x', .5))-1, 2*float(c.get('look_y', .5))-1); t, STAGE_FILES[:] = WC.stage(D, t, 'ds', {'ds_hair.glb', 'ds_skin.png', 'ds_nrm.png', 'lock_col.png', 'lock_nrm.png', 'sn_eye_l.glb', 'sn_eye_r.glb'}); return t
