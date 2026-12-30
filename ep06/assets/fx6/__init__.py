"""Episode 6 effects: real geometry in the scene where depth matters, soft additive light on top. Metres, film frames.
Every value 'k' may be a number or keys [[frame, value], ...]. A place is [x,y,z], keys [[frame,[x,y,z]],...] or {"c": character id, "b": bone, "o": [x,y,z]}."""
import math
from random import Random
import cv2
import numpy as np
RED = (1, .045, .03); GOLD = (1, .62, .16); GREEN = (.05, 1, .30); AMBER = (1, .42, .08); PORTAL = (1, .40, .07); WHITE = (.85, .93, 1)
sat = lambda x: max(0., min(1., x)); ease = lambda x: sat(x)**2*(3-2*sat(x)); V = lambda q: '('+','.join(f'{x:.5f}' for x in q)+')'
def key(k, f):
    if not (isinstance(k, list) and k and isinstance(k[0], (list, tuple))): return k
    if f <= k[0][0]: return k[0][1]
    for a, b in zip(k, k[1:]):
        if f < b[0]: u = ease((f-a[0])/(b[0]-a[0])); return (np.array(a[1], float)*(1-u)+np.array(b[1], float)*u) if isinstance(a[1], (list, tuple)) else a[1]*(1-u)+b[1]*u
    return k[-1][1]
class E:
    def __init__(s, p, i, shot, cam): s.p, s.cam, s.shot, s.f = p, cam, shot, float(cam['frame']); s.t = s.f-p.get('start', p.get('from', 0)); s.id = f'e{i}_'; s.r = Random(p.get('seed', 7+i)); s.lines, s.paint = [], []; s.n = 0
    def k(s, n, d=1.): return key(s.p.get(n, d), s.f)
    def at(s, n='at', d=(0, 0, 0)):
        q = s.p.get(n, d)
        if isinstance(q, dict):
            import motion
            ch = next(c for c in s.shot['characters'] if c.get('id', c['name']) == q['c']); st = motion.pose_at(s.shot, ch, s.f); return np.array(motion.bone_point(st, motion.load_manifest(ch['name'], st['size']), q['b'], tuple(q.get('o', (0, 0, 0)))), float)
        return np.array(key(q, s.f), float)
    def mat(s, n, c, e=0., rough=.4, metal=0., alpha=1., base=None):
        b = base or [x*.3 for x in c]; s.lines.append(f'mat_def("{s.id}{n}",color={V(b)},roughness={rough},metallic={metal},alpha={alpha:.3f},emissive={V(c)},emissive_strength={max(e, 0):.4f})')
    def put(s, shape, m): s.n += 1; s.lines.append(f'{s.id}p{s.n} = {shape} | mat("{s.id}{m}")')
    def tube(s, P, r, m, segs=6): s.put('tube(['+','.join(V(q) for q in P)+f'],r={r:.5f},segs={segs})', m)
    def light(s, at, c, w):
        if w > 0: s.n += 1; s.lines.append(f'light(name="{s.id}l{s.n}",at={V(at)},color={V(c)},intensity={w:.4f})')
    def proj(s, q, w, h):
        e = np.array(s.cam['eye'], float); d = np.array(s.cam['target'], float)-e; d /= np.linalg.norm(d); r = np.cross(d, [0, 0, 1]); r /= max(1e-6, np.linalg.norm(r)); u = np.cross(r, d); v = np.array(q, float)-e; z = v@d; k = .5*h/math.tan(math.radians(s.cam['fov'])/2); return w/2+v@r/max(z, .02)*k, h/2-v@u/max(z, .02)*k, z, k/max(z, .02)
    def layers(s, w, h, matte=None):
        for fn in s.paint:
            o = fn(w, h)
            if o is not None: yield (*o, True, matte(s.p['matte']) if s.p.get('matte') and matte else None)

def g_raw(e): e.lines += e.p['lines']
def g_light(e): e.light(e.at(), e.p.get('color', WHITE), e.k('w', 20)*(1+e.p.get('flick', 0)*math.sin(e.f*1.9)*math.sin(e.f*.7+1)))
def g_spot(e): e.lines.append(f'spot(name="{e.id}s",at={V(e.at())},target={V(e.at("to"))},angle={e.p.get("angle", 26)},inner={e.p.get("inner", 14)},color={V(e.p.get("color", WHITE))},intensity={e.k("w", 200):.3f})')
def g_sparks(e):
    c = e.p.get('color', RED); at = e.at(); L = e.p.get('life', 24); cyc = e.p.get('loop', 0); d = np.array(e.p.get('dir', (0, 0, 1)), float); sp = e.p.get('spread', 1.); v0 = e.p.get('speed', 2.); g = e.p.get('grav', 3.); sz = e.p.get('size', .006); e.mat('s', c, e.p.get('e', 7)*e.k('gain'))
    for i in range(e.p.get('n', 40)):
        q = np.array([e.r.gauss(0, 1) for _ in range(3)]); q /= np.linalg.norm(q)+1e-6; v = (d+q*sp); v = v/(np.linalg.norm(v)+1e-6)*v0*e.r.uniform(.35, 1.1); ph = e.r.random(); l = L*e.r.uniform(.5, 1); o = np.array([e.r.uniform(-1, 1)*a for a in e.p.get('box', (0, 0, 0))]); a = e.t-ph*(l if cyc else e.p.get('stagger', 0))
        if cyc: a %= l
        if not 0 <= a < l: continue
        T = a/24; P = at+o+v*T+np.array([0, 0, -g*T*T/2]); W = v+np.array([0, 0, -g*T]); u = 1-a/l; r = sz*(.35+.65*u); tail = W/ max(1e-6, np.linalg.norm(W))*min(.012+np.linalg.norm(W)*.012, r*9); e.put(f'tube([{V(P-tail)},{V(P)}],r={r:.5f},segs=5)' if np.linalg.norm(tail) > r else f'sphere({r:.5f},at={V(P)},segs=6,rings=4)', 's')
def g_motes(e):
    c = e.p.get('color', AMBER); at = e.at(); B = e.p.get('box', (3, 3, 2)); e.mat('m', c, e.p.get('e', 3)*e.k('gain'))
    for i in range(e.p.get('n', 50)):
        o = np.array([e.r.uniform(-1, 1)*b for b in B]); ph = e.r.uniform(0, 6.28); v = e.p.get('rise', .25); z = (o[2]+B[2]+e.f/24*v*e.r.uniform(.5, 1.5)) % (2*B[2])-B[2]; P = at+np.array([o[0]+.08*math.sin(e.f*.05+ph), o[1]+.08*math.cos(e.f*.04+ph), z]); e.put(f'sphere({e.p.get("size", .006)*e.r.uniform(.4, 1.3):.5f},at={V(P)},segs=6,rings=4)', 'm')
def shard(e, P, s, rot, m):
    n = e.r.choice((3, 4, 5)); a0 = e.r.uniform(0, 6.28); pts = [(s*e.r.uniform(.45, 1)*math.cos(a0+i*6.283/n), s*1.5*e.r.uniform(.45, 1)*math.sin(a0+i*6.283/n)) for i in range(n)]; e.put('extrude2d(['+','.join(f'({x:.5f},{y:.5f})' for x, y in pts)+f'],0,{s*.16:.5f}) | rot({rot[0]:.2f},{rot[1]:.2f},{rot[2]:.2f}) | move({P[0]:.5f},{P[1]:.5f},{P[2]:.5f})', m)
def g_shards(e):
    """amber glass flying from 'at' (box) along dir; 'slow' keys give film seconds, so a held value freezes everything in the air"""
    at = e.at(); T = e.k('time', None) if 'time' in e.p else e.t/24; d = np.array(e.p.get('dir', (0, -1, .2)), float); B = e.p.get('box', (.8, .1, 1.5)); sp = e.p.get('spread', .6); v0 = e.p.get('speed', 5.); s0 = e.p.get('size', .05); g = e.p.get('grav', 4.); hot = e.k('hot', .5); c = e.p.get('color', AMBER); k = c != AMBER; q = c if k else (1, .24, .03); e.mat('a', q, (.02 if k else .22)+1.1*hot, .12, 0, .72, c if k else (.70, .20, .03)); e.mat('b', RED if e.p.get('red') else q, (.02 if k else .4)+2.6*hot, .15, 0, .9, [x*.7 for x in c] if k else (.55, .13, .02))
    for i in range(e.p.get('n', 60)):
        o = np.array([e.r.uniform(-1, 1)*b for b in B]); q = np.array([e.r.gauss(0, 1) for _ in range(3)])*sp; v = (d+q)*v0*e.r.uniform(.4, 1.15); w = [e.r.uniform(-420, 420) for _ in range(3)]; r0 = [e.r.uniform(0, 360) for _ in range(3)]; s = s0*e.r.uniform(.3, 1.25)**1.5; P = at+o+v*max(T, 0)+np.array([0, 0, -g*max(T, 0)**2/2])
        if e.p.get('floor') is not None and P[2] < e.p['floor']: P[2] = e.p['floor']+.01; w = [0, 0, 0]
        shard(e, P, s, [a+b*max(T, 0) for a, b in zip(r0, w)], 'a' if i % 3 else 'b')
def g_ring(e):
    """the scarlet wave: a wall of light circles standing round the centre"""
    c = e.at(); R = e.k('r', 3.); n = 72; gain = e.k('gain'); H = e.p.get('h', 7.); e.mat('r', e.p.get('color', RED), 9*gain); e.mat('q', e.p.get('color', RED), 3.2*gain, .4, 0, .55)
    if R < .05 or gain <= 0: return
    small = min(1., R/1.5)  # a young ring is thin and calm, or its line folds onto itself
    for j, z in enumerate(np.linspace(.12, H, e.p.get('bands', 7))):
        lean = math.sin(math.pi*z/H)*R*.10+R*(1-.06*j*(j > 3)); P = [c+np.array([lean*math.cos(a), lean*math.sin(a), z-c[2]+small*(.10*math.sin(a*9+e.f*.5+j)+.05*math.sin(a*23-e.f*.8))]) for a in np.linspace(0, 2*math.pi, n+1)]; e.tube(P, small*e.p.get('w', .05)*(1 if j == 0 else .35+.25*(j % 2)), 'r' if j % 2 == 0 else 'q', 5)
def g_strands(e):
    """living threads of light from 'at' to 'to'"""
    a, b = e.at(), e.at('to'); c = e.p.get('color', RED); g = e.k('gain'); w = e.p.get('w', .012); A = e.p.get('amp', .12); e.mat('t', c, 6*g); L = np.linalg.norm(b-a)
    if L < .01 or g <= 0: return
    d = (b-a)/L; s = np.cross(d, [0, 0, 1]) if abs(d[2]) < .9 else np.cross(d, [1, 0, 0]); s /= np.linalg.norm(s); u = np.cross(s, d); q = e.k('grow', 1.)
    for i in range(e.p.get('n', 6)):
        p1, p2, k1, k2 = [e.r.uniform(0, 6.28) for _ in range(2)]+[e.r.uniform(3, 7) for _ in range(2)]; am = A*e.r.uniform(.4, 1); N = 26
        P = [a+d*L*x*q+(s*math.sin(p1+k1*x*2-e.f*.35)+u*math.sin(p2+k2*x*2-e.f*.27))*am*math.sin(math.pi*min(1, x*.98+.01))**.7 for x in np.linspace(0, 1, N)]; e.tube(P, w*e.r.uniform(.4, 1.1), 't', 5)
def g_orb(e):
    """a knot of threads round a hand"""
    c = e.at(); R = e.k('r', .12); g = e.k('gain'); e.mat('o', e.p.get('color', RED), 6*g)
    if g <= .01: return
    for i in range(e.p.get('n', 7)):
        a, b, p = e.r.uniform(0, 3.14), e.r.uniform(0, 6.28), e.r.uniform(0, 6.28); X = np.array([math.cos(b), math.sin(b), 0]); Y = np.array([-math.sin(b)*math.cos(a), math.cos(b)*math.cos(a), math.sin(a)]); S = p+e.f*e.r.choice((-1, 1))*e.r.uniform(.10, .24); ln = e.r.uniform(1.6, 3.6); P = [c+(X*math.cos(S+x*ln)+Y*math.sin(S+x*ln))*R*(1+.18*math.sin(x*9+e.f*.3+i)) for x in np.linspace(0, 1, 18)]; e.tube(P, e.p.get('w', .0035)*e.r.uniform(.6, 1.3), 'o', 5)
def g_portal(e):
    c = e.at(); R = e.k('r', 1.); g = e.k('gain'); y = math.radians(e.p.get('yaw', 0)); tilt = math.radians(e.p.get('tilt', 0)); X = np.array([math.cos(y), math.sin(y), 0]); Y = np.array([-math.sin(y)*math.sin(tilt), math.cos(y)*math.sin(tilt), math.cos(tilt)]); c0 = e.p.get('color', PORTAL); e.mat('p', c0, 8*g)
    if R < .02 or g <= .01: return
    for j in range(4): e.tube([c+(X*math.cos(a)+Y*math.sin(a))*R*(1+.012*j+.02*math.sin(a*(7+j*4)+e.f*(.6+j*.2))) for a in np.linspace(0, 2*math.pi, 61)], .012-.002*j, 'p', 5)
    for i in range(e.p.get('n', 90)): a = e.r.uniform(0, 6.28); l = e.r.uniform(3, 10); u = ((e.f+e.r.uniform(0, 10)) % l)/l; q = c+(X*math.cos(a)+Y*math.sin(a))*R; T = (-X*math.sin(a)+Y*math.cos(a))*R*.5+(X*math.cos(a)+Y*math.sin(a))*R*.35; P = q+T*u+np.array([0, 0, -.35*u*u*R]); e.tube([P-T*.05, P], .006*(1-u)+.0015, 'p', 4)
def curve(P, n=7):
    """smooth line through the points"""
    P = [np.array(q, float) for q in P]
    if len(P) < 3 or len(P) > 12: return P
    Q = [2*P[0]-P[1]]+P+[2*P[-1]-P[-2]]; return [.5*(2*b+(c-a)*t+(2*a-5*b+4*c-d)*t*t+(3*b-a-3*c+d)*t**3) for a, b, c, d in zip(Q, Q[1:], Q[2:], Q[3:]) for t in np.linspace(0, 1, n, endpoint=False)]+[P[-1]]
def g_tube(e):
    P = curve(e.p['pts']); e.mat('c', e.p.get('color', (.05, .38, 1)), e.p.get('e', 3)*e.k('gain')); q = sat(e.k('grow', 1.)); n = max(2, int(1+q*(len(P)-1))); e.tube(P[:n], e.p.get('w', .02), 'c', 8)
def g_glow(e):
    c = np.array(e.p.get('color', RED), np.float32); g = e.k('gain')*(1+e.p.get('flick', .06)*math.sin(e.f*2.3)); at = e.at(); R = e.k('r', .3)
    def fn(w, h):
        x, y, z, k = e.proj(at, w, h)
        if z < .05 or g <= 0: return None
        yy, xx = np.mgrid[0:h, 0:w].astype(np.float32); d2 = ((xx-x)**2+(yy-y)**2)/max(R*k, 1)**2; m = (np.exp(-d2*2.2)*.75+.25/(1+d2*6)*np.exp(-d2*.25))*g; return m[..., None]*c, np.zeros((h, w, 1), np.float32)
    e.paint.append(fn)
_N = {}
def noise(n, seed):
    if (n, seed) not in _N:
        r = np.random.default_rng(seed); o = np.zeros((n, n), np.float32)
        for k in range(2, 7): m = r.random((2**k, 2**k), np.float32); o += cv2.resize(np.tile(m, (3, 3)), (3*n, 3*n), interpolation=cv2.INTER_CUBIC)[n:2*n, n:2*n]*2.**-k*3
        _N[n, seed] = (o-o.min())/(o.max()-o.min())
    return _N[n, seed]
def g_smoke(e):
    """green hellfire / dust: a rising body of smoke anchored in the room"""
    c = np.array(e.p.get('color', GREEN), np.float32); at = e.at(); H, W = e.k('h', 3.), e.k('wid', 1.); g = e.k('gain'); dens = e.p.get('dens', .55); v = e.p.get('rise', .03)
    def fn(w, h):
        x, y, z, k = e.proj(at, w, h)
        if z < .05 or g <= .003: return None
        yy, xx = np.mgrid[0:h, 0:w].astype(np.float32); u = (xx-x)/(W*k); t = (y-yy)/(H*k); N1, N2 = noise(512, 3), noise(512, 5); s = lambda N, a, b, f, d: cv2.remap(N, ((a*f) % 1*512).astype(np.float32), ((b*f+d) % 1*512).astype(np.float32), cv2.INTER_LINEAR, borderMode=cv2.BORDER_WRAP)
        w1 = s(N1, u*.5+3, t+3, .37, e.f*v*.6); n = s(N2, u*.6+w1*.5+5, t*.8+w1*.4+5, .55, e.f*v)*.6+s(N1, u*.9+w1*.8+7, t*1.3+9, 1.3, e.f*v*1.7)*.4; env = np.exp(-(u/(.55+.35*np.clip(t, 0, 1)))**2*1.8)*np.clip(t*7+.5, 0, 1)*np.clip(1.15-t, 0, 1)**.8; m = np.clip((n-.40)*3.1, 0, 1)*env*g; core = np.clip((n-.60)*4.5, 0, 1)*env*g; a = np.clip(m*dens, 0, 1); return (m[..., None]*c*.34+core[..., None]*(c*.8+.25)).astype(np.float32), a[..., None].astype(np.float32)
    e.paint.append(fn)
def g_fade(e):
    c = np.array(e.p.get('color', (0, 0, 0)), np.float32); a = sat(e.k('a', 1.)); e.paint.append(lambda w, h: None if a <= 0 else (np.ones((h, w, 3), np.float32)*c*a, np.full((h, w, 1), a, np.float32)))
def g_glass(e):
    """looking through cracked amber from inside or close by: haze, veins of light, a crack web growing from (cx, cy)"""
    g = e.k('gain'); q = e.k('crack', 0.); cx, cy = e.p.get('c', (.5, .5)); r = np.random.default_rng(e.p.get('seed', 4)); L = []
    for i in range(17):
        a = i*6.283/17+r.uniform(-.15, .15); x, y = cx, cy*16/9; P = [(x, y)]
        for j in range(10): a += r.uniform(-.38, .38); d = r.uniform(.05, .13); x += math.cos(a)*d; y += math.sin(a)*d; P.append((x, y))
        L.append(P)
    def fn(w, h):
        n = noise(512, 11); N = cv2.resize(n, (w, w*2))[:h, :w]; col = np.zeros((h, w, 3), np.float32); col += (np.clip(N-.45, 0, 1)*.16*g)[..., None]*np.array(AMBER, np.float32); a = np.clip(.10+.30*np.clip(N-.4, 0, 1), 0, 1)*g; web = np.zeros((h, w), np.float32)
        if q > 0:
            for P in L:
                m = max(2, int(1+q*(len(P)-1))); cv2.polylines(web, [np.array([(x*w, y*w) for x, y in P[:m]], np.float32).round().astype(np.int32)], False, 1., max(1, round(w/300)), cv2.LINE_AA)
            for k in range(1, int(1+q*4)): cv2.polylines(web, [np.array([(P[min(k*2, len(P)-1)][0]*w, P[min(k*2, len(P)-1)][1]*w) for P in L], np.float32).round().astype(np.int32)], True, .6, 1, cv2.LINE_AA)
        col += (web*1.1+cv2.GaussianBlur(web, (0, 0), w/110)*1.6)[..., None]*np.array(e.p.get('hot', (1, .55, .2)), np.float32)*g; return col, (a[..., None]).astype(np.float32)
    e.paint.append(fn)
G = {k[2:]: v for k, v in list(globals().items()) if k.startswith('g_')}
def generate(shot, cam):
    for i, p in enumerate(shot['fx6']):
        if p.get('from', -1e9) <= cam['frame'] < p.get('till', 1e9): e = E(p, i, shot, cam); G[p['g']](e); yield e

def g_beads(e):
    """light travelling along a cable"""
    P = curve(e.p['pts']); e.mat('b', e.p.get('color', RED), 9*e.k('gain')); D = [0]
    for a, b in zip(P, P[1:]): D.append(D[-1]+np.linalg.norm(b-a))
    n = e.p.get('n', 7); L = D[-1]
    for i in range(n):
        x = ((i/n+e.f/24*e.p.get('speed', .5)) % 1)*L; j = max(k for k in range(len(D)-1) if D[k] <= x); u = (x-D[j])/max(1e-6, D[j+1]-D[j]); q = P[j]+(P[j+1]-P[j])*u; e.put(f'sphere(1,segs=10,rings=7) | scale({e.p.get("w", .03):.4f},{e.p.get("w", .03):.4f},{e.p.get("w", .03)*1.7:.4f}) | move{V(q)}', 'b')
def g_rings(e):
    """ten arm rings; they light one after another (frames in 'lit')"""
    for i in range(10):
        s = 'rl'[i % 2]; j = i//2; e.p['x'] = {'c': e.p['c'], 'b': 'forearm_'+s}; a = e.at('x'); e.p['x'] = {'c': e.p['c'], 'b': 'hand_'+s}; b = e.at('x'); d = b-a; L = np.linalg.norm(d); d /= L; X = np.cross(d, [0, 1, 0]); X /= np.linalg.norm(X); Y = np.cross(d, X); c = a+d*L*(.16+.17*j); lit = e.p['lit'][i]; g = ease((e.f-lit)/3)*(1+2.2*math.exp(-max(0, e.f-lit)/4)); R = e.p.get('r', .072)*(1.12-.05*j)
        e.mat(f'g{i}', GREEN, .02+5*g, .3, .6, 1, (.10, .16, .11)); e.tube([c+(X*math.cos(t)+Y*math.sin(t))*R for t in np.linspace(.12, 6.16, 21)], .0068, f'g{i}', 8)
        if g > .02: e.light(c, GREEN, 2.2*g)
def g_marks(e):
    """ten round burnt marks on a cell floor"""
    c = e.at(); e.mat('k', (.05, .9, .3), .006*e.k('gain'), .9, 0, 1, (.006, .005, .004)); e.mat('h', e.p.get('color', (1, .30, .06)), .9*e.k('gain'), .8, 0, 1, (.05, .02, .01))
    for i in range(10): a = i*.6283+.3; q = c+np.array([.62*math.cos(a), .40*math.sin(a), 0]); e.put(f'cyl(.105,.012,segs=26) | move({q[0]:.4f},{q[1]:.4f},{q[2]:.4f})', 'k'); e.tube([q+np.array([.108*math.cos(t), .108*math.sin(t), .008]) for t in np.linspace(0, 6.2832, 25)], .006, 'h', 5)
def g_claws(e):
    """three steel claws on each fist"""
    e.mat('c', (.7, .8, 1), .15, .16, 1., 1, (.75, .78, .82))
    for s in 'rl':
        e.p['x'] = {'c': e.p['c'], 'b': 'hand_'+s}; a = e.at('x'); e.p['x'] = {'c': e.p['c'], 'b': 'forearm_'+s}; b = e.at('x'); d = (a-b)/np.linalg.norm(a-b); X = np.cross(d, [0, 0, 1]); X /= np.linalg.norm(X)+1e-6
        for k in (-1, 0, 1): o = a+X*.026*k+d*.09; e.tube([o, o+d*.15, o+d*.29+np.array([0, 0, .014])], .0052, 'c', 6)
def g_crystals(e):
    """amber growing out of floor and walls"""
    at = e.at(); B = e.p.get('box', (2, 2, 0)); q = e.k('grow'); e.mat('y', AMBER, .16, .10, 0, .80, (.70, .24, .035)); e.mat('z', AMBER, .05, .16, 0, .9, (.34, .10, .02)); up = np.array(e.p.get('up', (0, 0, 1)), float)
    for i in range(e.p.get('n', 40)):
        o = at+np.array([e.r.uniform(-1, 1)*b for b in B]); h = e.p.get('h', .6)*e.r.uniform(.3, 1)*ease(q*1.6-e.r.random()*.6); r = h*.17
        if h < .01: continue
        tx, ty = e.r.uniform(-38, 38), e.r.uniform(-38, 38); e.put(f'revolve([(0,-.05),({r:.4f},0),({r*.82:.4f},{h*.72:.4f}),(0,{h:.4f})],segs=6) | rot({tx+(-90 if up[1] else 0):.1f},{ty+90*up[0]:.1f},{e.r.uniform(0, 60):.1f}) | move({o[0]:.4f},{o[1]:.4f},{o[2]:.4f})', 'yz'[i % 2])
G.update({k[2:]: v for k, v in list(globals().items()) if k.startswith('g_')})
def g_blade(e):
    """the one long shard that stops in front of a face"""
    t = e.at('tip'); d = e.at('to')-t; d /= np.linalg.norm(d); L = e.p.get('n', .3); X = np.cross(d, [0, 0, 1]); X /= np.linalg.norm(X); e.mat('a', (1, .24, .03), .35, .08, 0, .85, (.72, .20, .03)); e.mat('w', (1, .7, .4), 3., .1); s = t-d*L; m = t-d*L*.55; U = np.cross(X, d)
    for q, r in ((U, .008), (-U, .007)): e.put(f'tube([{V(t)},{V(m+q*r*.6)},{V(s+q*r*.5)}],r=.006,segs=5)', 'a')
    e.put(f'tube([{V(t)},{V(m)},{V(s)}],r=.009,segs=5)', 'a'); e.tube([t, m+U*.012, s+U*.008], .0014, 'w', 4)
def g_web(e):
    e.p['x'] = {'c': e.p['c'], 'b': e.p['b'], 'o': [0, 0, -.08]}; e.mat('w', (.8, .9, 1), .5, .5, 0, 1, (.8, .85, .9)); a, b = e.at('x'), e.at('to'); e.tube([a, (a+b)/2+np.array([0, 0, -.1]), b], .008, 'w', 5)
def g_tear(e):
    q = e.k('q', 0.)
    if q <= .02: return
    P = []
    for i in range(7): u = q*i/6; e.p['x'] = {'c': e.p['c'], 'b': e.p['b'], 'o': [e.p['x0']+.005*math.sin(u*3), e.p['y']+.012*u*u, e.p['z']-e.p['down']*u]}; P.append(e.at('x'))
    e.mat('t', (.8, .9, 1), .5, .05, 0, 1, (.85, .92, 1)); e.tube(P, .0010, 't', 6); e.put(f'sphere(.0026) | move{V(P[-1])}', 't')
G.update({k[2:]: v for k, v in list(globals().items()) if k.startswith('g_')})
