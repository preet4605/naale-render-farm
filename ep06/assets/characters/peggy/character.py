"""peggy: rigged GLB from the user's character pack"""
from pathlib import Path
H = Path(__file__).resolve().parent; PREFIX = 'pg'; TEXTURES = []; STAGE_FILES = [H/'peggy.glb']; GLB = H/'peggy.glb'
def build(controls=None): return 'load_scene(path="peggy.glb",yup=true,rig=true)\n'
