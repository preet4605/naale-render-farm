from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent.parent))
from memory_family import build_memory
from finish import compact,lightweight
PREFIX='fr'
TEXTURES=[]
def build(controls=None):
 controls=controls or {}
 s=build_memory('franklin_child',controls.get("state"))
 return compact(lightweight(s)) if controls.get("lightweight") else compact(s) if controls.get("compact") else s
