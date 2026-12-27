import sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parent))
from coats import figure
PREFIX='rb'
def build(controls: dict) -> str: return figure(PREFIX,controls)
