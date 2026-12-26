from functools import lru_cache
import sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parent))
from build_jentorra import body_text,build_head,portrait,join

PREFIX="jt"
_body=lru_cache(maxsize=1)(body_text)

def build(controls: dict) -> str:
    return join(_body(),build_head(dict(portrait,controls=controls)),1.364*1.74/1.68,PREFIX)
