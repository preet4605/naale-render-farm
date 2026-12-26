from functools import lru_cache
import sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parent))
from build_quaz import body_text,head_text,join

PREFIX="qz"
_body=lru_cache(maxsize=1)(body_text)

def build(controls: dict) -> str:
    return join(_body(),head_text(controls),1.364*1.80/1.68,PREFIX)
