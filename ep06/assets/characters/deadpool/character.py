"""deadpool: rigged GLB from the user's character pack"""
from pathlib import Path
H = Path(__file__).resolve().parent; PREFIX = 'dp'; TEXTURES = []; STAGE_FILES = [H/'deadpool.glb']; GLB = H/'deadpool.glb'
def build(controls=None): return 'load_scene(path="deadpool.glb",yup=true,rig=true)\n'
