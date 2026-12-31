"""One share of the pictures: python shard.py SHARD COUNT W H (each picture is the mean of a few moments, in linear light)"""
import json, os, subprocess, sys, time
from pathlib import Path
import cv2, numpy as np
n, c, w, h = map(int, sys.argv[1:5]); D = Path('work').resolve(); O = Path('out').resolve(); O.mkdir(exist_ok=True); J = json.loads((D/'film.json').read_text()); lin = np.where(np.arange(256)/255 <= .04045, np.arange(256)/255/12.92, ((np.arange(256)/255+.055)/1.055)**2.4).astype(np.float32)
for f in range(n, J['frames'], c):
    t = time.time(); acc = 0
    for j in range(J['sub']):
        q = O/f'tmp_{n}_{j}.png'
        for a in range(2):
            r = subprocess.run([os.environ['SCULTA'], 'render', '--scene', '--lit', '--no-strict', '--engine', 'raster', '--aa', '2', '--width', str(w), '--height', str(h), f'f_{f:04d}_{j}.sculta', '-o', str(q)], cwd=D, capture_output=True, text=True)
            if r.returncode == 0: break
        if r.returncode: sys.exit(f'{f} {j}: '+(r.stderr or r.stdout)[-900:])
        acc = acc+lin[cv2.imread(str(q))]; q.unlink()
    m = acc/J['sub']; cv2.imwrite(str(O/f'frame_{f:04d}.png'), (np.where(m <= .0031308, m*12.92, 1.055*m**(1/2.4)-.055)*255+.5).clip(0, 255).astype('uint8')); print(f, round(time.time()-t, 1), 's', flush=True)
