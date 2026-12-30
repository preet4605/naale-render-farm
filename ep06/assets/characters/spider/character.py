"""spider: rigged GLB from the user's character pack"""
from pathlib import Path
H = Path(__file__).resolve().parent; PREFIX = 'sp'; TEXTURES = []; STAGE_FILES = [H/'spider.glb']; GLB = H/'spider.glb'
def build(controls=None): return 'load_scene(path="spider.glb",yup=true,rig=true)\n'
