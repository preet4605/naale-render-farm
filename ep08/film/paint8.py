"""One finished picture from ready scene texts: fast raster passes, then light in the air, wet floor, dust and film colour. Needs only numpy, OpenCV and the renderer.
python paint8.py WORK_DIR OUT_DIR SHARD SHARDS WIDTH [ranges a-b,c-d] [at once]"""
import json, os, re, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
from functools import lru_cache
from pathlib import Path
import cv2
import numpy as np
V = lambda *a: np.array(a, float)
unit = lambda v: np.asarray(v, float)/max(np.linalg.norm(v), 1e-9)
fv = lambda v: '('+','.join(f'{x:.5f}' for x in v)+')'
s2l = lambda x: np.where(x <= .04045, x/12.92, ((x+.055)/1.055)**2.4).astype('f4')
l2s = lambda x: (lambda x: np.where(x <= .0031308, x*12.92, 1.055*x**(1/2.4)-.055))(np.clip(x, 0, 1))
OFF = 'post(exposure=1, tonemap="none", bloom=0, vignette=0, grain=0, ao=0)'


def axes(eye, tgt): f = unit(V(*tgt)-eye); r = unit(np.cross(f, (0, 0, 1))); return f, r, np.cross(r, f)
def rays(w, h, eye, tgt, fov):
    f, r, u = axes(eye, tgt); th = np.tan(np.radians(fov)/2); y, x = np.mgrid[0:h, 0:w]; d = f+r*(((x+.5)/w*2-1)*th*w/h)[..., None]+u*((1-(y+.5)/h*2)*th)[..., None]; return d/np.linalg.norm(d, axis=2, keepdims=True)
def project(p, w, h, eye, tgt, fov):
    f, r, u = axes(eye, tgt); th = np.tan(np.radians(fov)/2); q = np.atleast_2d(np.array(p, float))-V(*eye); z = q@f; z = np.where(abs(z) < 1e-6, 1e-6, z); return np.stack([(q@r/z/th/(w/h)+1)*w/2, (1-q@u/z/th)*h/2, z], 1)
def nudge(eye, tgt, fov, h, dx, dy):
    """the same camera, moved by a part of one pixel, for smooth edges"""
    f, r, u = axes(eye, tgt); k = np.linalg.norm(V(*tgt)-eye)*2*np.tan(np.radians(fov)/2)/h; return V(*tgt)+r*dx*k+u*dy*k


class Painter:
    def __init__(s, work, tmp=None): s.d = Path(work); s.sc = os.environ.get('SCULTA'); s.env = dict(os.environ, SCULTA_LIMIT_PROFILE='production', SCULTA_CPU_TILELOCAL='1'); s.bit = lru_cache(400)(lambda k: (s.d/'bits'/k).read_text(encoding='utf-8'))
    def text(s, t): return '\n'.join(s.bit(x[1:]) if x.startswith('#') else x for x in t)
    def run(s, name, txt, w, h, eye, tgt, fov, optics=None, post=None, eng=()):
        if post: txt = re.sub(r'(?m)^post\(.*\)$', '', txt)+'\n'+post
        q, o = s.d/f'{name}.sculta', s.d/f'{name}.png'; q.write_text('units("m")\n'+txt+f'\ncamera(eye={fv(eye)}, target={fv(tgt)}, fov={fov})\n', encoding='utf-8'); o.unlink(missing_ok=True)
        a = [s.sc, 'render', '--scene', '--lit', '--no-strict', '--engine', 'raster', '--renderer', 'cpu', '--aa', '1', '--transparent', '--width', str(w), '--height', str(h), *eng]
        if optics: (s.d/f'{name}.json').write_text(json.dumps(optics)); a += ['--optics', f'{name}.json']
        for _ in range(2):
            r = subprocess.run(a+[q.name, '-o', o.name], cwd=s.d, capture_output=True, text=True, encoding='utf-8', errors='replace', env=s.env)
            if o.exists(): break
        if not o.exists(): e = r.stdout+r.stderr; i = max(0, e.find('ERR')); raise RuntimeError(f'{name}: '+e[i:i+900])
        im = cv2.cvtColor(cv2.imread(str(o), cv2.IMREAD_UNCHANGED), cv2.COLOR_BGRA2RGBA).astype('f4')/255; [p.unlink(missing_ok=True) for p in (q, o, s.d/f'{name}.json')]; return im
    def paint(s, J, out, w, subs=None, quick=False):
        h = w*16//9; t0 = time.time(); f = J['f']; n = f'f{f}_{os.getpid()}'; eye, tgt, fov = V(*J['eye']), V(*J['tgt']), J['fov']; B = J['base'][:subs] if subs else J['base']; acc = 0
        opt = dict(version=1, dof=dict(focus_m=J['focus'], fstop=J['fstop'], max_radius_px=min(J['blur']*w/540, 22), blades=6)) if J.get('focus') else None; jit = ((-.125, -.375), (.375, -.125), (-.375, .125), (.125, .375))
        for i, b in enumerate(B):
            e, g = V(*b['eye']), V(*b['tgt']); g = nudge(e, g, fov, h, *(jit[i % 4] if len(B) > 1 else (0, 0))); im = s.run(f'{n}b{i}', s.text(b['text']), w, h, e, g, fov, opt); a = im[..., 3:]
            if opt: k = int(J['blur']*w/540)*2+5; a = cv2.morphologyEx(cv2.copyMakeBorder(a, k, k, k, k, cv2.BORDER_REPLICATE), cv2.MORPH_CLOSE, np.ones((k, k), 'u1'))[k:-k, k:-k, None]; a[:k] = np.maximum(a[:k], a[k]); a[-k:] = np.maximum(a[-k:], a[-k-1]); a[:, :k] = np.maximum(a[:, :k], a[:, k:k+1]); a[:, -k:] = np.maximum(a[:, -k:], a[:, -k-1:-k])
            c = s2l(im[..., :3])*a; acc = acc+(c if not J.get('sky') else c+sky(tuple(J['sky'][0]), J['sky'][1])(w, h, e, g, fov)*(1-a))
        rgb = acc/len(B); t1 = time.time()-t0; m = J.get('mirror')
        if m and not quick:
            z = m.get('z', 0); fl = lambda p: V(p[0], p[1], 2*z-p[2]); mw, mh = w//2, h//2; q = s.run(n+'m', s.text(J['m']), mw, mh, fl(eye), fl(tgt), fov, post='post(exposure=1, tonemap="agx", bloom=0, vignette=0, grain=0, ao=0)', eng=('--no-shadows',))[::-1]; q = s2l(q[..., :3])*q[..., 3:]
            mk = s.run(n+'k', s.text(J['k']), mw, mh, eye, tgt, fov, post=OFF, eng=('--no-shadows',))[..., :1]; F, _, u = axes(eye, tgt); th = np.tan(np.radians(fov)/2); yy = (1-(np.arange(h)+.5)/h*2)*th; fr = np.clip(1-abs((F[2]+u[2]*yy)/np.sqrt(1+yy*yy)), 0, 1)**m.get('power', 2.2)
            b = m.get('blur', 2.5)*w/540; q = cv2.GaussianBlur(q.astype('f4'), (0, 0), sigmaX=b*.6, sigmaY=b*1.8); R = lambda x: cv2.resize(x.astype('f4'), (w, h), interpolation=cv2.INTER_LINEAR).reshape(h, w, -1); rgb = rgb+R(q)*R(mk)*fr[:, None, None]*m.get('gain', .5)
        a = J.get('air')
        if a and not quick:
            q = s.run(n+'a', s.text(J['a']), w//3, h//3, eye, tgt, fov, dict(version=1, fog=dict(min=[-13, -27, 0], max=[13, 21, 27], density=a['density'], albedo=a['color'], g=.3, steps=32)), post=OFF); q = s2l(q[..., :3])*q[..., 3:]; q = cv2.GaussianBlur(q, (0, 0), .8*w/540); rgb = rgb+np.clip(cv2.resize(q, (w, h), interpolation=cv2.INTER_CUBIC), 0, None)*a.get('gain', 1.)
        for o in J.get('over', ()): rgb = dict(motes=motes, burst=burst, trail=trail, glow=glow, flat=flat, mono=mono, wave=wave, conquest=conquest)[o[0]](*o[1:])(rgb, w, h, eye, tgt, fov)
        cv2.imwrite(str(out), film(rgb, seed=f, **J.get('grade', {}))[..., ::-1]); print(f'{f} {t1:.0f}+{time.time()-t0-t1:.0f}s', flush=True)


# ------------------------------------------------------------------ soft things laid over a picture
@lru_cache(8)
def sky(tint, gain=1., seed=3):
    def f(w, h, eye, tgt, fov):
        d = rays(w//4, h//4, eye, tgt, fov); g = np.random.default_rng(seed); a = np.zeros(d.shape[:2]); z = np.clip(d[..., 2], .05, 1)+.35
        for k in range(5): t = g.random((64, 64)).astype('f4'); m = 2.**k*2.2; a += .5**k*cv2.remap(t, ((d[..., 0]/z*m+40) % 62).astype('f4'), ((d[..., 1]/z*m*1.6+40) % 62).astype('f4'), cv2.INTER_CUBIC)
        a = np.clip((a/1.94-.30)*2.2, 0, 1)**1.5; return cv2.resize((a[..., None]*np.array(tint)*gain).astype('f4'), (w, h), interpolation=cv2.INTER_CUBIC)
    return f
def motes(n, box, col, size=.006, seed=1, gain=1., near=.5, t=0., drift=(.05, .02, -.03)):
    """dust in the light; t in seconds: it floats slowly"""
    def f(rgb, w, h, eye, tgt, fov):
        g = np.random.default_rng(seed); lo, hi = V(*box[0]), V(*box[1]); P = g.uniform(lo, hi, (n, 3)); v = V(*drift)*g.uniform(.3, 1.5, (n, 1))+g.normal(0, .02, (n, 3)); P = lo+(P-lo+v*t) % (hi-lo); Q = project(P, w, h, eye, tgt, fov); add = np.zeros_like(rgb)
        for (x, y, z), b in zip(Q, g.pareto(2.2, n)*.5+.25):
            if z < near or not (-20 < x < w+20 and -20 < y < h+20): continue
            r = max(.55*w/540, size*h/(2*np.tan(np.radians(fov)/2))/z*(1+1.6/z)); k = min(b, 1.6)*gain*min(1, (1.3*w/540/r)**1.2); cv2.circle(add, (int(x*8), int(y*8)), max(4, int(r*8)), tuple(float(c*k) for c in col), -1, cv2.LINE_AA, 3)
        return rgb+cv2.GaussianBlur(add, (0, 0), .7*w/540)
    return f
def burst(at, t=0., n=90, size=1.1, seed=3, hot=(1, .72, .34), cold=(.35, .66, 1), gain=1., flash=1., pull=1.):
    """sparks that fly and fall, and a short flash, where a blow lands; t in seconds since it landed"""
    def f(rgb, w, h, eye, tgt, fov):
        g = np.random.default_rng(seed); c = project([at], w, h, eye, tgt, fov)[0]; y, x = np.mgrid[0:h, 0:w].astype('f4'); r = np.hypot(x-c[0], y-c[1])/h; rgb = rgb.astype('f4'); p = pull*max(0, 1-t/.13)
        if p > .02:
            acc = rgb.copy(); k = np.clip((r-.24)/.35, 0, 1)*p
            for i in range(1, 9): q = 1-.0042*i*k; acc += cv2.remap(rgb, (c[0]+(x-c[0])*q).astype('f4'), (c[1]+(y-c[1])*q).astype('f4'), cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE)
            rgb = acc/9
        add = np.zeros_like(rgb); D = g.normal(0, 1, (n, 3)); D /= np.linalg.norm(D, axis=1)[:, None]; sp = size*(.5+9*g.random(n)**1.8); lf = .10+.42*g.random(n); tt = t+.035
        pos = lambda q: V(*at)+D*(sp*(1-np.exp(-5*q))/5)[:, None]+np.array((0, 0, -4.9))*q*q
        a, b = project(pos(max(tt-.022, 0)), w, h, eye, tgt, fov), project(pos(tt), w, h, eye, tgt, fov)
        for i, u in enumerate(g.random(n)):
            e = gain*np.clip(1-tt/lf[i], 0, 1)*1.9
            if e > .02 and a[i, 2] > .2 and b[i, 2] > .2: cv2.line(add, tuple(int(v) for v in a[i, :2]*8), tuple(int(v) for v in b[i, :2]*8), tuple(float(v*e) for v in (hot if u < .6 else cold)), max(1, int(w/540*1.6)), cv2.LINE_AA, 3)
        k = flash*np.exp(-t/.045); e = (np.exp(-(r/.014)**2)[..., None]*np.array((1.3, 1.1, .8))+np.exp(-(r/.09)**2)[..., None]*np.array((.10, .12, .16)))*k; return (rgb+add+cv2.GaussianBlur(add, (0, 0), 4*w/540)*1.2+e).astype('f4')
    return f
def trail(P, col, width=.05, gain=1.):
    """soft streak in the air along a path, for very fast hands"""
    def f(rgb, w, h, eye, tgt, fov):
        Q = project(P, w, h, eye, tgt, fov); add = np.zeros_like(rgb); k = h/(2*np.tan(np.radians(fov)/2)); n = len(Q)
        for i in range(n-1): cv2.line(add, tuple(int(v*8) for v in Q[i, :2]), tuple(int(v*8) for v in Q[i+1, :2]), tuple(float(c*gain*((i+1)/n)**2) for c in col), max(1, int(width*k/Q[i, 2]*(i+1)/n)), cv2.LINE_AA, 3)
        return rgb+cv2.GaussianBlur(add, (0, 0), 3*w/540)
    return f
def glow(at, size, col, gain=1.):
    def f(rgb, w, h, eye, tgt, fov): c = project([at], w, h, eye, tgt, fov)[0]; k = size/(2*np.tan(np.radians(fov)/2))/c[2]; y, x = np.mgrid[0:h, 0:w].astype('f4'); r = np.hypot(x-c[0], y-c[1])/h; return rgb+np.exp(-(r/k)**2)[..., None]*np.array(col, 'f4')*gain
    return f
def conquest(radius, sky):
    """Ground intersection in metres. Cap grazing rays at the distant skyline."""
    def apply(rgb,w,h,eye,tgt,fov):
        ray = rays(w,h,eye,tgt,fov)
        distance = (eye[2]-5)/np.maximum(-ray[...,2],1e-5)
        x = eye[0]+distance*ray[...,0]
        y = eye[1]+distance*ray[...,1]
        r = np.hypot(x,y-288)
        edge = np.minimum(r,470)+np.clip((ray[...,2]+.115)*180,0,120)
        delta = radius-edge
        amount = np.maximum(sky,np.clip(.5+delta/18,0,1))[...,None]
        red,green,blue = rgb.transpose(2,0,1)
        cold = np.stack((red*.63,green*.65+blue*.15,blue*.52+green*1.21),2)
        rim = np.exp(-(delta/6)**2)[...,None]
        return (rgb*(1-amount)+cold*amount+rim*np.array([.12,.57,1.])).astype('f4')
    return apply
def flat(col, k=1.):
    def f(rgb, *a): return (rgb*(1-k)+np.array(col, 'f4')*k).astype('f4')
    return f
def mono(k=1., keep=1.45):
    """colour drains out of everything that is not gold or skin"""
    def f(rgb, *a):
        l = (rgb@np.array([.2126, .7152, .0722], 'f4'))[..., None]; warm = np.clip((rgb[..., :1]/np.maximum(rgb[..., 2:], 1e-4)-keep)/.5, 0, 1)*np.clip(rgb.max(2, keepdims=True)*12, 0, 1); g = l*np.array([.86, .97, 1.16], 'f4'); q = k*(1-warm); return (rgb*(1-q)+g*q).astype('f4')
    return f
def wave(at, r, amp=.03, width=.25, col=(.5, .7, 1), lit=.25):
    """a ring of bent air on the floor round a place, r metres wide"""
    def f(rgb, w, h, eye, tgt, fov):
        F, R, U = axes(eye, tgt); y, x = np.mgrid[0:h, 0:w].astype('f4'); th = np.tan(np.radians(fov)/2); c = project([at], w, h, eye, tgt, fov)[0]; e = V(*eye)-V(*at); el = max(.22, abs(e[2])/np.linalg.norm(e)); q = r/th/c[2]; u, v = (x-c[0])/h*2, (y-c[1])/h*2/el; d = np.hypot(u, v*np.where(v < 0, .55, 1))+1e-5; k = np.exp(-((d-q)/(width/th/c[2]))**2); s = (amp*h*k/d).astype('f4'); o = cv2.remap(rgb.astype('f4'), (x-u*s).astype('f4'), (y-v*el*s).astype('f4'), cv2.INTER_LINEAR, borderMode=cv2.BORDER_REFLECT); return (o*(1+k[..., None]*.5)+k[..., None]*np.array(col, 'f4')*lit).astype('f4')
    return f
def film(c, exposure=1., contrast=1.12, pivot=.18, sat=1.06, shadow=(-.004, .001, .010), high=(.018, .006, -.012), bloom=.20, thr=.55, halo=.05, vignette=.30, grain=.012, seed=0, fringe=.0012):
    h, w = c.shape[:2]; s = w/540; c = np.clip(c*exposure, 0, None).astype('f4'); lw = np.array([.2126, .7152, .0722], 'f4'); G = lambda x, k: cv2.resize(cv2.GaussianBlur(cv2.resize(x, (w//2, h//2), interpolation=cv2.INTER_AREA), (0, 0), max(k*s/2, .6)), (w, h), interpolation=cv2.INTER_LINEAR)
    br = c*np.clip((c.max(2, keepdims=True)-thr)/.45, 0, 1); c = c+bloom*(G(br, 4)*.7+G(br, 16)*.6+G(br, 52)*.5)+halo*G(br, 9).max(2, keepdims=True)*np.array([1, .28, .10], 'f4')
    l = (c@lw)[..., None]; c = np.clip(l+(c-l)*sat, 1e-5, None); c = pivot*(c/pivot)**contrast; c = np.where(c > .7, .7+.3*np.tanh((c-.7)/.3*.8), c); l = np.clip((c@lw)[..., None], 0, 1)
    c = c+np.array(shadow, 'f4')*(1-l)**6+np.array(high, 'f4')*l; y, x = np.mgrid[-1:1:h*1j, -1:1:w*1j]; r = np.hypot(x*.85, y*.95); c = c*(1-vignette*np.clip(r-.35, 0, 1)**1.5)[..., None]
    if fringe: c = np.stack([cv2.warpAffine(c[..., i].astype('f4'), np.array([[k, 0, w/2*(1-k)], [0, k, h/2*(1-k)]], 'f4'), (w, h), borderMode=cv2.BORDER_REPLICATE) for i, k in enumerate((1+fringe, 1, 1-fringe))], 2)
    o = l2s(c); n = cv2.GaussianBlur(np.random.default_rng(seed).standard_normal((h, w, 1)).astype('f4'), (0, 0), .6)[..., None]; return (np.clip(o+n*grain*1.6*(1-o.mean(2, keepdims=True)*.6), 0, 1)*255+.5).astype('uint8')


if __name__ == '__main__':
    work, out, n, c, w = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve(), int(sys.argv[3]), int(sys.argv[4]), int(sys.argv[5]); R = sys.argv[6] if len(sys.argv) > 6 else ''; N = int(sys.argv[7]) if len(sys.argv) > 7 else 2; out.mkdir(parents=True, exist_ok=True)
    F = sorted(int(p.stem[1:]) for p in (work/'frames').glob('f*.json')); F = [f for f in F if not R or any(int(a) <= f <= int(b or a) for r in R.split(',') for a, _, b in [r.partition('-')])][n::c]; P = Painter(work)
    def one(f):
        try: P.paint(json.loads((work/f'frames/f{f:04d}.json').read_text()), out/f'frame_{f:04d}.png', w); return True
        except Exception as e: print(f, 'FAILED', str(e)[:900], flush=True); return False
    with ThreadPoolExecutor(N) as X: ok = list(X.map(one, F))
    print(sum(ok), 'of', len(F)); sys.exit(0 if all(ok) else 1)
