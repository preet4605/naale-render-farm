"""Shares of the pictures, 4 at once: python shard.py MACHINE MACHINES W H [a-b,c-d]. A picture is the mean of a few moments in linear light, then the soft layers of post.py."""
import json, os, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import cv2, numpy as np
sys.path.insert(0, str(Path(__file__).resolve().parent)); import post
n, c, w, h = map(int, sys.argv[1:5]); D = Path('work').resolve(); O = Path('out').resolve(); O.mkdir(exist_ok=True); J = json.loads((D/'film.json').read_text()); R = sys.argv[5] if len(sys.argv) > 5 and sys.argv[5] else f'0-{J["frames"]-1}'
F = [f for r in R.split(',') for a, _, b in [r.partition('-')] for f in range(int(a), int(b or a)+1)][n::c]
def one(f):
    t = time.time(); acc = 0; s = J['sub'][str(f)]
    for j in range(s):
        S = D/f'f_{f:04d}_{j}.sculta'; S.write_text(S.read_text(encoding='utf-8').replace('sphere(0.0000,', 'sphere(0.0010,'), encoding='utf-8')
        q = O/f'tmp_{f}_{j}.png'
        for a in range(2):
            r = subprocess.run([os.environ['SCULTA'], 'render', '--scene', '--lit', '--no-strict', '--engine', 'raster', '--aa', '2', '--width', str(w), '--height', str(h), f'f_{f:04d}_{j}.sculta', '-o', str(q)], cwd=D, capture_output=True, text=True)
            if r.returncode == 0: break
        if r.returncode: print(f, j, 'FAILED', (r.stderr or r.stdout)[-900:], flush=True); return False
        acc = acc+post.LIN[cv2.imread(str(q))]; q.unlink()
    cv2.imwrite(str(O/f'frame_{f:04d}.png'), post.to8(post.apply(acc/s, J['fx'][str(f)], f))); print(f, round(time.time()-t, 1), 's', flush=True); return True
with ThreadPoolExecutor(4) as X: ok = list(X.map(one, F))
print(sum(ok), 'of', len(F)); sys.exit(0 if all(ok) else 1)
