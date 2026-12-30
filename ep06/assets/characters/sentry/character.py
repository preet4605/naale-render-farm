"""sentry: native text hero from the user's character pack. Control: void (Sentry's black veins)"""
from pathlib import Path
import packchar
H = Path(__file__).resolve().parent; PREFIX = 'se'; TEXTURES = []; STAGE_FILES = []; _g = packchar.text_hero(H, {'': 'sentry.sculta', 'void': 'sentry_void.sculta'}, PREFIX, 'se')
def build(controls=None):
    t, STAGE_FILES[:] = _g('void' if (controls or {}).get('void', 0) >= .5 else ''); return t+'\n'
