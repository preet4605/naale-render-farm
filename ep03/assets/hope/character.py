from pathlib import Path
import sys
sys.path.insert(0, str(Path(__file__).resolve().parent))
from build_hope import PREFIX, build
sys.path.pop(0)
name = 'hope'
