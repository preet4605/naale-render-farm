"""The man with the ten rings: only ever a dark robed silhouette (Wong's robe, no colour, no face); the rings are an effect"""
import re
from pathlib import Path
import packchar
H = Path(__file__).resolve().parents[1]/'wong'; PREFIX = 'wg'; TEXTURES = []; STAGE_FILES = []; _g = packchar.text_hero(H, {'': 'wong.sculta'}, PREFIX, 'wg')
def build(controls=None):
    t, STAGE_FILES[:] = _g(''); t = re.sub(r',\s*(?:base_color|orm|emissive|normal)_tex="[^"]*"', '', t); t = re.sub(r'roughness=[\d.]+', 'roughness=.97', re.sub(r'metallic=[\d.]+', 'metallic=0', re.sub(r'(clearcoat|sheen)=[\d.]+', r'\1=0', t))); return re.sub(r'(mat_def\([^\n]*?color=)\([^)]*\)', r'\1(.004,.0045,.006)', t)+'\n'
