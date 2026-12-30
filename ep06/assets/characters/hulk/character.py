"""hulk: rigged GLB from the user's character pack"""
from pathlib import Path
H = Path(__file__).resolve().parent; PREFIX = 'hk'; TEXTURES = []; STAGE_FILES = [H/'hulk.glb']; GLB = H/'hulk.glb'
def build(controls=None): return 'load_scene(path="hulk.glb",yup=true,rig=true)\n'
