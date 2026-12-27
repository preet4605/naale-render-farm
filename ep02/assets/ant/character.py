import sys
from pathlib import Path
from functools import lru_cache
sys.path.insert(0,str(Path(__file__).resolve().parent))
from colony import insect,save
PREFIX='an'
@lru_cache(None)
def rest(): return insect(PREFIX,1,0,1)
def build(controls: dict) -> str: return rest()
if __name__=='__main__':
    save(__file__,build({}),((10,-15,6),(0,0,1.55),5))
