"""wolverine: rigged GLB from the user's character pack"""
from pathlib import Path
H = Path(__file__).resolve().parent; PREFIX = 'wl'; TEXTURES = []; STAGE_FILES = [H/'wolverine.glb']; GLB = H/'wolverine.glb'
def build(controls=None): return 'load_scene(path="wolverine.glb",yup=true,rig=true)\n'
