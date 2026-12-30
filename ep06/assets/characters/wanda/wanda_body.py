"""Whole Wanda = the pack's suit and skeleton + our head. python -B wanda_body.py DIR  -> DIR/wanda.sculta + parts. Bones: wa_b_*"""
import re, shutil, sys
from pathlib import Path
sys.dont_write_bytecode = True
H = Path(__file__).resolve().parent; sys.path.insert(0, str(H)); import build_wanda as W
def make(out, controls=None):
    out = Path(out); W.make_head(out, controls); [shutil.copy2(W.P/x, out/x) for x in W.STATIC]; shutil.copy2(W.SRC/'weave.png', out/'weave.png'); L = []
    for l in (W.SRC/'pack_wanda.sculta').read_text(encoding='utf-8').splitlines():
        m = re.match(r'(?:skin\(part=")?wa_m_(\w+)', l)
        if m and re.match(r'real_|v9_|v15_|v16_|v2\d_|v20|root', m[1]): continue
        if re.match(r'mat_def\("wa_(portrait|scalp|v9|v15|v16)', l): continue
        L.append(l)
    (out/'wanda.sculta').write_text('\n'.join(L)+'\n'+W.head_dsl(f' | move(0,0,{-W.OFF})', 'wa_b_head'), encoding='utf-8')
if __name__ == '__main__': make(sys.argv[1])
