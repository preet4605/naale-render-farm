import sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'ant'))
from colony import insect,save
PREFIX='fg'
def build(controls: dict) -> str:
    def c(n,d): return min(1,max(0,controls.get(n,d)))
    return insect(PREFIX,1.1/7.01,c('heat',.35),c('awake',1))
if __name__=='__main__':
    save(__file__,build({}),((-1.42,-2.17,1.28),(0,0,.25),.86),build({'heat':1}))
