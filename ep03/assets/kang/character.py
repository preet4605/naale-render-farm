from functools import lru_cache
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from build_kang import body_text, portrait_head, join, CONTROLS

PREFIX = "kg"
TEXTURES = [Path(__file__).resolve().with_name(f"hexkang_{kind}.png") for kind in ("col", "nrm")]
_body = lru_cache(maxsize=4)(body_text)

def build(controls: dict) -> str:
    face={k:v for k,v in controls.items() if k in CONTROLS}
    def level(key,default=0):
        return max(0,min(1,controls.get(key,default)))
    for h in 'lr':
        key='blink_'+h
        face[key]=.21+.79*face.get(key,0)
    head=portrait_head(face,level('visor_crack'),level('visor_open'),level('face_glow',.5))
    return join(_body(level('core',.5)),head,1.364*1.88/1.68,PREFIX)
