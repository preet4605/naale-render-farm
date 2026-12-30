"""Wanda head for Episode 6: our film-tested talking face, a woman's sculpt, painted make-up, lashes, long wavy locks, the pack's crown.
Space: same as Steve V6 (Z up, front -Y); the pack's body uses z - OFF.  run: python -B build_wanda.py -> parts/base.npz, hair.glb, crown.glb, skin.png
Runtime: make_head(out_dir, controls) writes the moving pieces for one frame."""
import json, math, struct, sys, shutil, time
from pathlib import Path
import numpy as np
from scipy.interpolate import griddata
from scipy.ndimage import gaussian_filter
from scipy.spatial import cKDTree
from PIL import Image
sys.dont_write_bytecode = True
H = Path(__file__).resolve().parent; SRC, P = H/'src', H/'parts'; P.mkdir(exist_ok=True)
sys.path.insert(0, str(H))
from face_shapes import write_glb, recompute_normals, _controls_to_weights
OFF = .1846
sm = lambda a, b, x: (lambda t: t*t*(3-2*t))(np.clip((x-a)/(b-a), 0, 1))
ga = lambda x, c, w: np.exp(-((x-c)/w)**2)
rng = np.random.default_rng(11)
CEN = np.array([0, .012, 1.765]); EYE = (.029, 1.7440)
Z0, Z1 = 1.50, 1.86                       # height range of the painted skin


def read(p):
    b = Path(p).read_bytes(); n = struct.unpack_from('<I', b, 12)[0]; j = json.loads(b[20:20+n]); buf = b[28+n:]
    def acc(i):
        a = j['accessors'][i]; v = j['bufferViews'][a['bufferView']]; q = {'SCALAR': 1, 'VEC2': 2, 'VEC3': 3, 'VEC4': 4}[a['type']]
        return np.frombuffer(buf, {5126: '<f4', 5125: '<u4', 5123: '<u2', 5121: 'u1'}[a['componentType']], a['count']*q, v.get('byteOffset', 0)+a.get('byteOffset', 0)).reshape(-1, q).copy()
    r = j['meshes'][0]['primitives'][0]; t = r['attributes']
    return acc(t['POSITION']).astype(float), acc(r['indices']).reshape(-1, 3).astype(int), acc(t['COLOR_0']) if 'COLOR_0' in t else None


def sculpt(p):
    """a grown woman: slim jaw, small soft chin, fine nose, full closed lips, large eyes, smooth brow, slender neck"""
    q = p.copy(); x, y, z = p.T; ax, sx = abs(x), np.sign(x); fr = sm(-.02, -.07, y)
    q[:, 1] += .0036*ga(z, 1.7635, .009)*ga(ax, .026, .026)*fr                              # no heavy brow ridge
    q[:, 1] -= .0022*ga(z, 1.795, .016)*ga(ax, 0, .04)*fr                                   # round forehead
    head = sm(1.628, 1.650, z+.30*np.maximum(0, -y-.045))
    tap = (1-sm(1.655, 1.722, z))*head*(1-sm(.010, .050, y)); q[:, 0] *= 1-.150*tap         # slim jaw
    ch = (1-sm(1.640, 1.664, z))*head*sm(-.045, -.075, y); q[:, 0] *= 1-.10*ch; q[:, 1] -= .0020*ch
    q[:, 0] += sx*.0026*ga(z, 1.714, .012)*ga(ax, .054, .014)*sm(.0, -.04, y)               # high cheekbone
    q[:, 1] -= .0014*ga(z, 1.713, .012)*ga(ax, .042, .012)*fr
    nose = ga(ax, 0, .020)*sm(1.690, 1.697, z)*(1-sm(1.742, 1.760, z))*sm(-.080, -.094, y)
    q[:, 0] *= 1-.23*nose; q[:, 1] += .0042*nose*ga(z, 1.708, .014); q[:, 2] += .0018*ga(z, 1.702, .009)*ga(ax, 0, .014)*sm(-.098, -.106, y)
    q[:, 1] += .0012*ga(z, 1.722, .010)*ga(ax, 0, .008)*fr
    lip = ga(ax, 0, .034)*ga(z, 1.6735, .022)*sm(-.060, -.074, y); q[:, 0] *= 1-.130*lip
    up = ga(z, 1.6800, .0065)*sm(1.6733, 1.6745, z)*(1-sm(.016, .027, ax))*sm(-.070, -.085, y); lo = ga(z, 1.6670, .0065)*sm(1.6735, 1.6722, z)*(1-sm(.014, .026, ax))*sm(-.070, -.085, y)
    q[:, 2] += .0007*up - .0006*lo; q[:, 1] -= .0010*up + .0010*lo
    for s in (-1, 1):
        g = ga(x, s*EYE[0], .017)*ga(z, EYE[1], .0125)*sm(-.045, -.060, y); dx, dz = x-s*EYE[0], z-EYE[1]
        q[:, 0] += .07*dx*g; q[:, 2] += .24*dz*g + s*.085*dx*g                                # bigger eyes, outer corner a little higher
    q[:, 2] += .055*np.maximum(0, 1.700-z)*head+.055*.050*(1-head)                             # shorter lower face
    n = 1-head; q[:, 0] *= 1-.155*n; q[:, 1] = .016+(q[:, 1]-.016)*(1-.130*n)               # slender neck
    ear = (ax > .066) & (y > -.02) & (y < .05) & (z < 1.775); q[ear, 0] -= sx[ear]*.0045
    return q


EYEC = np.array([.0290, -.0709, 1.7456]); EYEK = 1.13
def beauty(p):
    """second sculpt (user, 2026-12-31: nose and face looked bad). Runs last on finished points, so every expression goes through it:
    larger eyes, slim short nose, shorter middle face, softer cheeks and chin"""
    q = np.array(p, float); y0 = q[:, 1].copy(); fr = sm(-.02, -.06, y0)
    for s in (-1, 1):
        c = EYEC*[s, 1, 1]; d = q-c; w = (1-sm(.0165, .034, np.hypot(d[:, 0], d[:, 2]*1.15)))*fr; q += d*((EYEK-1)*w)[:, None]*[1, .6, 1]
    x, y, z = q.T.copy(); ax = abs(x)
    band = sm(1.684, 1.694, z)*(1-sm(1.722, 1.752, z))*sm(-.060, -.092, y); q[:, 0] -= x*band*(.26*np.exp(-(ax/.017)**4))
    tip = ga(z, 1.7035, .011)*ga(ax, 0, .014)*sm(-.088, -.100, y); q[:, 1] += .0032*tip; q[:, 2] += .0024*tip
    q[:, 1] += .0010*ga(z, 1.728, .012)*ga(ax, 0, .010)*fr
    q[:, 0] += np.sign(x)*(.0036*ga(z, 1.676, .020)*sm(.026, .050, ax)*sm(.03, -.01, y)+.0016*ga(z, 1.702, .012)*sm(.036, .052, ax)*sm(.0, -.03, y))
    q[:, 1] -= .0026*ga(z, 1.690, .012)*ga(ax, .040, .013)*fr
    lip = ga(z, 1.6735, .011)*(1-sm(.018, .030, ax))*sm(-.070, -.082, y); q[:, 1] -= .0012*lip
    q[:, 2] += .135*np.clip(1.738-z, 0, .100)*sm(1.560, 1.625, z)
    return q


def relax(p, f, w, n=12):
    """smooths the skin where w > 0"""
    e = np.concatenate([f[:, [0, 1]], f[:, [1, 2]], f[:, [2, 0]]]); e = np.concatenate([e, e[:, ::-1]]); e = e[w[e[:, 0]] > 0]; cnt = np.bincount(e[:, 0], minlength=len(p)); q = p.copy()
    for _ in range(n):
        a = np.stack([np.bincount(e[:, 0], q[e[:, 1], i], len(p)) for i in range(3)], 1)/np.maximum(cnt, 1)[:, None]; q += (a-q)*(w*.6*(cnt > 0))[:, None]
    return q


def tubes(path, up, W, prof, t, base, K=5, thick=.5):
    M, S = path.shape[:2]; tan = np.gradient(path, axis=1); tan /= np.maximum(np.linalg.norm(tan, axis=2, keepdims=True), 1e-9)
    up = up-(up*tan).sum(2, keepdims=True)*tan; up /= np.maximum(np.linalg.norm(up, axis=2, keepdims=True), 1e-9); side = np.cross(tan, up)
    a = np.arange(K+1)*2*math.pi/K; ca, sa = np.cos(a), np.sin(a); w = (W[:, None]*prof*.5)[:, :, None, None]
    pos = path[:, :, None]+side[:, :, None]*w*ca[None, None, :, None]+up[:, :, None]*w*thick*sa[None, None, :, None]
    nr = side[:, :, None]*ca[None, None, :, None]*thick+up[:, :, None]*sa[None, None, :, None]; nr /= np.maximum(np.linalg.norm(nr, axis=3, keepdims=True), 1e-9)
    L = np.linalg.norm(np.diff(path, axis=1), axis=2).sum(1)
    UV = np.stack([np.broadcast_to((a/(2*math.pi))[None, None]*.30, (M, S, K+1))+rng.random(M)[:, None, None], (t[None, :]*L[:, None]*11)[:, :, None]+rng.random(M)[:, None, None]+np.zeros(K+1)], -1)
    cc = base*(.74+.26*np.maximum(0, sa))[None, None, :, None] if base.ndim == 4 else np.broadcast_to((base[:, None]*(.62+.42*sm(0, .5, t))[None, :, None])[:, :, None], pos.shape)*(.74+.26*np.maximum(0, sa))[None, None, :, None]
    v = np.arange(M*S*(K+1)).reshape(M, S, K+1); A, B, E, G = v[:, :-1, :-1], v[:, :-1, 1:], v[:, 1:, :-1], v[:, 1:, 1:]
    F = np.concatenate([np.stack([A, B, G], -1).reshape(-1, 3), np.stack([A, G, E], -1).reshape(-1, 3)]); pos, nr = pos.reshape(-1, 3), nr.reshape(-1, 3)
    fn = np.cross(pos[F[:, 1]]-pos[F[:, 0]], pos[F[:, 2]]-pos[F[:, 0]]); F = F if np.sign((fn*nr[F[:, 0]]).sum(1)).mean() > 0 else F[:, ::-1]
    return pos, nr, F, UV.reshape(-1, 2), np.clip(cc, 0, 1).reshape(-1, 3)


def hairline(a):
    return np.interp(abs(a), [0, .3, .6, .85, 1.05, 1.25, 1.5, 1.8, 2.2, 2.6, 3.15], [1.789, 1.791, 1.791, 1.785, 1.768, 1.750, 1.748, 1.752, 1.700, 1.685, 1.680])


def skin(p, f):
    """2048 painted skin; u = angle round the head, v = height"""
    N = 2048; r = np.hypot(p[:, 0], p[:, 1]-.012); th = np.arctan2(p[:, 0], -(p[:, 1]-.012)); k = np.lexsort((-r,)); cell = {}
    for i in k:
        c = (round(th[i]/.02), round(p[i, 2]/.0016)); cell.setdefault(c, i)
    i = np.array(list(cell.values())); g = 256; T, Z = np.meshgrid((np.arange(g)+.5)/g*2*math.pi-math.pi, Z1-(np.arange(g)+.5)/g*(Z1-Z0))
    R = griddata((th[i]*.08, p[i, 2]), r[i], (T*.08, Z), 'linear'); R = np.where(np.isfinite(R), R, griddata((th[i]*.08, p[i, 2]), r[i], (T*.08, Z), 'nearest')); R = gaussian_filter(R, .8)
    R = np.asarray(Image.fromarray(R.astype('f4')).resize((N, N), Image.BICUBIC)); T, Z = np.meshgrid((np.arange(N)+.5)/N*2*math.pi-math.pi, Z1-(np.arange(N)+.5)/N*(Z1-Z0))
    x, y = R*np.sin(T), .012-R*np.cos(T); ax = abs(x); front = sm(-.03, -.06, y)
    tile = np.asarray(Image.open(SRC/'sn_skin_v5_col.png').convert('RGB').resize((1024, 1024)))/255.; tile = np.tile(tile, (2, 2, 1)); tile = 1+.55*(tile/tile.mean((0, 1))-1)
    c = np.ones((N, N, 3))*np.array([.80, .605, .515])*tile
    def mix(m, col, k=1.): nonlocal c; m = np.clip(m*k, 0, 1)[..., None]; c = c*(1-m)+np.array(col)*m
    def mul(m, col): nonlocal c; c = c*(1-np.clip(m, 0, 1)[..., None]*(1-np.array(col)))
    mul(ga(Z, 1.706, .013)*ga(ax, .047, .017)*front*.32, (.93, .74, .72)); mul(ga(Z, 1.706, .007)*ga(ax, 0, .012)*front*.35, (.95, .78, .76))
    mul(ga(Z, 1.690, .012)*ga(ax, .056, .010)*front*.10, (.86, .74, .70))                    # soft hollow under the cheekbone
    # eyes: smoky brown-red shadow, dark lash line, thin lower line
    ex = (ax-EYE[0])/.0148; top = EYE[1]+.0047*np.sqrt(np.clip(1-ex**2, 0, 1))+.0008*ex; bot = EYE[1]-.0046*np.sqrt(np.clip(1-ex**2, 0, 1))+.0008*ex
    mul(np.exp(-np.maximum(0, abs(ex)-.8)**2/.10)*np.where(Z > EYE[1], np.exp(-(np.maximum(0, Z-top)/.0072)**2), np.exp(-(np.maximum(0, bot-Z)/.0035)**2)*.45)*front*.55, (.80, .60, .56))
    mix(np.exp(-((Z-top)/.0007)**2)*(1-sm(.98, 1.15, abs(ex)))*front, (.30, .15, .13), .7); mix(np.exp(-((Z-bot)/.0009)**2)*(1-sm(.9, 1.1, abs(ex)))*front, (.22, .11, .10), .55)
    # brows: soft base plus single hairs
    bu = np.clip((ax-.0125)/.0350, 0, 1); bz = 1.7598+.0062*np.sin(math.pi*np.clip(bu*.86, 0, 1))-.0040*bu**2; bh = .0034*(1-.60*bu)*sm(0, .10, bu)
    inb = (ax > .0115)*(1-sm(.0465, .0485, ax))*front; mix(np.exp(-((Z-bz)/np.maximum(bh, 4e-4))**2)*inb, (.20, .105, .07), .85)
    hz = gaussian_filter(rng.random((N, N)), (1.0, 2.6)); hz = (hz-hz.mean())/hz.std(); mix(np.exp(-((Z-bz)/np.maximum(bh*1.1, 4e-4))**4)*inb*sm(.2, 1.2, hz), (.16, .08, .055), .7)
    # lips: deep rose, cupid's bow, darker seam, soft light on the lower lip
    lu = np.clip(ax/.0228, 0, 1.2); line = 1.6747-.0003*np.cos(lu*3); hi = .0098*(1-lu**2.1)+.0016*ga(ax, .0052, .0030)-.0012*ga(ax, 0, .0026); lo = .0104*np.sqrt(np.clip(1-lu**2.0, 0, 1))*.98
    tl = np.where(Z > line, (Z-line)/np.maximum(hi, 1e-4), (line-Z)/np.maximum(lo, 1e-4)); lm = (1-sm(.86, 1.06, tl))*(1-sm(.96, 1.02, lu))*front
    lipc = np.array([.60, .30, .28])*(1-.13*(Z > line)[..., None])*(1+.16*ga(Z, 1.6675, .0033)*ga(ax, 0, .010))[..., None]*(1+.05*gaussian_filter(rng.normal(0, 1, (N, N)), (6, .8))/.12)[..., None]; c = c*(1-.90*lm[..., None])+lipc*.90*lm[..., None]
    mix(ga(Z, line, .0007)*(1-sm(.93, 1.0, lu))*front, (.20, .05, .05), .75)
    # nostrils: a dark soft-edged hollow, tilted (outer end lower)
    u = (ax-.0070)/.0029; v = (Z-1.7004+.16*(ax-.0070))/.0014; d = np.sqrt(u**2+v**2); mix((1-sm(.62, 1.12, d))*front, (.11, .030, .024), .95); mul(np.exp(-(np.maximum(0, d-1)/.55)**2)*front*.45, (.80, .55, .50))
    # skin below the hair
    ht = gaussian_filter(rng.normal(0, 1, (N, N)), (9, .8)); ht /= ht.std(); a = T; m = sm(-.002, .009, Z-hairline(a)-.0016*np.sin(a*40)-.0012*ht)*~((ax > .066) & (y > -.022) & (y < .05) & (Z < 1.775))
    hs = gaussian_filter(rng.normal(0, 1, (N, N)), (26, .9)); hs = np.clip(hs/hs.std()*.5+.5, 0, 1)[..., None]   # dark roots, strand by strand
    mix(m, np.array([.150, .046, .022])+hs*np.array([.190, .070, .036]), .98)
    Image.fromarray((np.clip(c, 0, 1)*255).astype('uint8')).save(P/'skin.png'); shutil.copy2(SRC/'sn_skin_v5_nrm.png', P/'skin_nrm.png')
    return np.stack([th/(2*math.pi)+.5, (Z1-p[:, 2])/(Z1-Z0)], 1)


def lashes(p):
    rows = []
    for s in (-1, 1):
        for e in np.linspace(-.90, 1.02, 46):
            X = s*(EYE[0]+.0142*e); m = (abs(p[:, 0]-X) < .0022) & (p[:, 1] < -.068) & (p[:, 2] > EYE[1]+.0006*e+.0012) & (p[:, 2] < EYE[1]+.012); q = p[m]
            if not len(q): continue
            k = q[np.argmin(q[:, 2]+.55*(q[:, 1]+.09))]; rows.append((X, k[1]-.0003, k[2], e, s))
    r = np.array(rows)
    for s in (-1, 1):
        m = r[:, 4] == s
        for c in (1, 2): r[m, c] = np.polyval(np.polyfit(r[m, 3], r[m, c], 4), r[m, 3])
    n = len(r); S = 6; t = np.linspace(0, 1, S); L = (.0052+.0030*sm(-.2, .9, r[:, 3]))*rng.uniform(.85, 1.1, n); out = r[:, 4]*(.10+.55*np.clip(r[:, 3], -.3, 1))
    d = np.stack([out, -np.ones(n), .10*np.ones(n)], 1); d /= np.linalg.norm(d, axis=1)[:, None]
    path = r[:, None, :3]+d[:, None]*(L[:, None]*t)[:, :, None]+np.array([0, 0, 1.])*(L[:, None]*.62*t**2)[:, :, None]
    up = np.broadcast_to([0, .3, 1.], path.shape).copy()
    a = tubes(path, up, np.full(n, .00050), 1-.85*t, t, np.tile([.035, .018, .015], (n, 1)), 3, 1.)
    return a, np.repeat(np.arange(n), S*4), r


def spline(W, S):
    """smooth path through way-points W (M, k, 3) -> (M, S, 3)"""
    k = W.shape[1]; X = np.concatenate([2*W[:, :1]-W[:, 1:2], W, 2*W[:, -1:]-W[:, -2:-1]], 1); u = np.linspace(0, k-1-1e-6, S); i = u.astype(int); t = (u-i)[None, :, None]
    a, b, c, d = (X[:, i+j] for j in range(4)); return .5*(2*b+(c-a)*t+(2*a-5*b+4*c-d)*t**2+(3*b-a-3*c+d)*t**3)


def hair_paths(p, n_locks=1050, S=36):
    ear = (abs(p[:, 0]) > .060) & (p[:, 1] > -.03) & (p[:, 1] < .05) & (p[:, 2] < 1.775); q = p[(p[:, 2] > 1.66) & ~ear]; d = q-CEN; r = np.linalg.norm(d, axis=1); T = cKDTree(d/r[:, None])
    def rad(v): e, i = T.query(v, k=8); w = 1/(e+.02)**3; return (r[i]*w).sum(-1)/w.sum(-1)
    N = 6000; k = np.arange(N)+.5; ph = np.arccos(1-2*k/N); th = math.pi*(1+5**.5)*k; D = np.stack([np.cos(th)*np.sin(ph), np.sin(th)*np.sin(ph), np.cos(ph)], 1); D += rng.normal(0, .012, D.shape); D /= np.linalg.norm(D, axis=1)[:, None]
    X = CEN+D*rad(D)[:, None]; a = np.arctan2(X[:, 0], -X[:, 1]+.012); k = X[:, 2] > hairline(a)-.001; X, D, a = X[k], D[k], a[k]
    pr = np.where(X[:, 2] > 1.80, .9, .5)+.8*(X[:, 2]-hairline(a) < .010)+2.2*(abs(X[:, 0]) < .016)*(X[:, 1] < .03); i = np.sort(rng.choice(len(X), min(n_locks, len(X)), False, pr/pr.sum())); X, D, a = X[i], D[i], a[i]; M = len(X)
    s = np.where(X[:, 0] >= 0, 1., -1.); aa = abs(a); h = X[:, 2]-hairline(a); layer = np.clip(h/.055, 0, 1)            # hair from the top lies outside
    e = 1.22+(aa/math.pi)**.85*1.80+rng.normal(0, .05, M); e = np.clip(e, 1.16, 3.12); th = .004+.013*layer+rng.uniform(0, .004, M)
    R1 = np.stack([s*np.sin(e)*(.0800+th), .014-np.cos(e)*(.0960+th), 1.738+rng.normal(0, .003, M)], 1); d1 = R1-CEN; l1 = np.linalg.norm(d1, axis=1); d1 /= l1[:, None]
    W = [X-D*.0015]
    ang = np.arccos(np.clip((D*d1).sum(1), -1, 1)); so = np.maximum(np.sin(ang), 1e-3)
    for t in (.12, .32, .55, .78):
        v = (np.sin((1-t)*ang)/so)[:, None]*D+(np.sin(t*ang)/so)[:, None]*d1; v /= np.linalg.norm(v, axis=1)[:, None]
        W.append(CEN+v*(np.maximum(rad(v), (0 if t < .5 else (t-.5)*1.6)*l1)+(.0018+th*.62*min(1, t*2.2)))[:, None])
    W.append(R1); fwd = (e < 1.95)*1.; fwd = 1-sm(1.75, 2.15, e+rng.normal(0, .06, M)); u = rng.random(M); fan = np.sin(np.clip(e, 1.57, 3.14))
    sh = np.stack([s*((.083+.016*u+th*.5)*fwd+(1-fwd)*(.018+.082*fan+.004*u)), (-.030-.022*u)*fwd+(1-fwd)*(.090+.020*u+th*.5), 1.630+0*u], 1); W.append(sh)
    s2 = np.stack([s*((.082+.034*u)*fwd+(1-fwd)*(.014+.100*fan)), (-.078-.020*u)*fwd+(1-fwd)*(.108+.022*u), 1.530+0*u], 1); W.append(s2)
    end = 1.425+.055*rng.random(M)+.02*(1-layer); W.append(np.stack([s*((.066+.052*u)*fwd+(1-fwd)*(.012+.104*fan)), (-.124-.018*u)*fwd+(1-fwd)*(.120+.022*u), end], 1))
    path = spline(np.stack(W, 1), S); t = np.linspace(0, 1, S)
    ck = np.round(e*5.5)+np.where(s > 0, 0, 40)+np.where(layer > .5, 100, 0); pa = (np.sin(ck*12.9898)*43758.5453) % 1*2*math.pi+rng.normal(0, .35, M); amp = sm(.42, .85, t)[None]*(.0075+.004*u)[:, None]
    ph = (path[:, :, 2]-1.74)*2*math.pi/.135+pa[:, None]; ra = np.stack([path[:, :, 0], path[:, :, 1]-.012, 0*path[:, :, 0]], -1); ra /= np.linalg.norm(ra, axis=2, keepdims=True); ta = np.stack([-ra[..., 1], ra[..., 0], 0*ra[..., 0]], -1)
    path += ta*(amp*np.sin(ph))[..., None]+ra*(amp*.55*(1+np.cos(ph)))[..., None]
    up = path-CEN; lowz = sm(1.76, 1.70, path[:, :, 2])[..., None]; up = up/np.linalg.norm(up, axis=2, keepdims=True)*(1-lowz)+ra*lowz
    return path, up, t, layer, u


def build():
    d = dict(np.load(SRC/'face_shapes.npz')); p0 = d['face_pos'].astype(float); f = d['face_idx'].astype(int); names = [str(x) for x in d['shape_names']]; D = d['face_deltas'].astype(float)
    p = sculpt(p0+.10*D[names.index('jaw_open')]*0); x, y, z = p0.T
    ex = ga(abs(x), EYE[0], .022)*ga(z, EYE[1], .016)*sm(-.045, -.06, y); D = D*np.stack([1-.13*ga(abs(x), 0, .034)*ga(z, 1.6735, .022), np.ones(len(x)), 1+.22*ex], 1)[None]
    ax = abs(p[:, 0]); pad = ga(ax, .0075, .0065)*ga(p[:, 2], 1.6950, .0042)*sm(-.074, -.082, p[:, 1]); p = relax(p, f, np.where(pad > .05, np.minimum(1, pad*1.5), 0), 40); p[:, 1] += .0013*ga(ax, .0075, .0050)*ga(p[:, 2], 1.6955, .0030)*sm(-.074, -.082, p[:, 1])     # the lumps under the nostrils
    uv = skin(p, f); inner = (abs(p0[:, 0]) < .0235) & (p0[:, 2] > 1.6625) & (p0[:, 2] < 1.694) & (p0[:, 1] > np.interp(abs(p0[:, 0]), [0, .01, .02, .0255], [-.0947, -.0935, -.0880, -.0797])+.0006) ; col = np.ones((len(p), 3)); col[inner] = [.30, .10, .10]
    la, lr, _ = lashes(p); d['face_pos'], d['face_deltas'], d['face_uv'], d['face_col'] = p.astype('f4'), D.astype('f4'), uv.astype('f4'), col.astype('f4')
    T = cKDTree(p); dd, k = T.query(_[:, :3], k=3); w = 1/(dd+1e-4); w /= w.sum(1, keepdims=True); keep = {k: v for k, v in d.items()}
    np.savez(P/'base.npz', **keep, lash_pos=la[0].astype('f4'), lash_nrm=la[1].astype('f4'), lash_idx=la[2], lash_col=la[4].astype('f4'), lash_root=lr, lash_k=k, lash_w=w.astype('f4'))
    for s, e in ((1, 'l'), (-1, 'r')):
        q, fi, c = read(SRC/f'sn_eye_{e}.glb'); cc = np.array([s*.0290, -.0709, 1.7456]); q = cc+(q-cc)*[1.05*EYEK, 1.02*1.04, 1.05*EYEK]+[0, -.0004, -.0012]; write_glb(P/f'sn_eye_{e}.glb', q, recompute_normals(q.astype('f4'), fi), fi, color=c, roughness=.18)
    path, up, t, layer, u = hair_paths(p); M, S = path.shape[:2]; tone = rng.normal(0, 1, M); b = np.array([.250, .082, .042])*(1+.17*tone)[:, None]+np.array([.075, .038, .016])*(rng.random(M) < .22)[:, None]
    b = b*(.62+.38*layer)[:, None]; W = (.0078+.0052*layer)*rng.uniform(.75, 1.25, M); prof = (.30+.70*sm(0, .16, t))*(1-.80*sm(.80, 1, t))
    h = tubes(path, up, W, prof, t, b, 4, .42); nv = S*5; half = (M//2)*nv; low = h[2][:, 0] < half; [write_glb(P/f'hair{i}.glb', h[0][s], h[1][s], h[2][m]-o, uv=h[3][s], color=h[4][s]) for i, s, m, o in ((0, slice(0, half), low, 0), (1, slice(half, None), ~low, half))]; print('locks', M, 'triangles', len(h[2]))
    V, F, n = [], [], 0; fr = p[(p[:, 1] < -.03)]; T2 = cKDTree(fr[:, [0, 2]])
    for g in sorted((SRC/'crown').glob('crown_*.glb')):
        q, fi, _c = read(g); q[:, 2] += OFF; o = q-CEN; q += o/np.linalg.norm(o, axis=1, keepdims=True)*(.0012+.0048*sm(.030, .058, abs(q[:, 0:1]))); V.append(q); F.append(fi+n); n += len(q)
    V = np.concatenate(V); F = np.concatenate(F); dd, i = T2.query(V[:, [0, 2]], k=4); gap = fr[i, 1].min(1)-V[:, 1]; print('crown clearance mm', (gap.min()*1000).round(1), (np.median(gap)*1000).round(1))
    write_glb(P/'crown.glb', V, recompute_normals(V.astype('f4'), F), F)
    for x in ('lock_col.png', 'lock_nrm.png'): shutil.copy2(SRC/x, P/x)


def grid(a, b):
    i = np.arange((a-1)*(b-1)); i = i//(b-1)*b+i % (b-1); return np.concatenate([np.stack([i, i+1, i+b+1], 1), np.stack([i, i+b+1, i+b], 1)])


def arch(upper, W=.0215, N=181):
    """one closed row of teeth: faint lines between teeth instead of gaps"""
    x = np.linspace(-W, W, N); e = np.array([0, .0043, .0077, .0112, .0146, .0180, .0230] if upper else [0, .0029, .0060, .0096, .0132, .0170, .0230]); ax = abs(x); n = np.clip(np.searchsorted(e, ax, side='right')-1, 0, 5); u = (ax-e[n])/(e[n+1]-e[n]); line_ = np.exp(-(np.minimum(u, 1-u)/.07)**2)
    y0 = (-.0885 if upper else -.0858)+36*x**2; s = 1 if upper else -1; tip = (1.6738 if upper else 1.6795)+s*(.0009*line_+.0016*(ax/W)**2+np.array([0, .0004, .0001, .0006, .0008, .0010])[n]); root = tip+s*.0125
    prof = [(1, .0012), (.6, .0002), (.25, 0), (.07, .0003), (0, .0011), (.05, .0021), (1, .0032)]
    P = np.stack([np.stack([x, y0+d+.0003*line_, tip+(root-tip)*h], 1) for h, d in prof]); C = np.stack([np.stack([np.array([.80, .74, .64])*(1-.30*l)*(1-.10*(h > .8)) for l in line_]) for h, _d in prof])
    P = P.reshape(-1, 3).astype('f4'); f = grid(len(prof), N); f = f if upper else f[:, ::-1]; nr = np.cross(P[f[:, 1]]-P[f[:, 0]], P[f[:, 2]]-P[f[:, 0]]); m = f[:, 0]//N < 2
    if nr[m][:, 1].mean() > 0: f = f[:, ::-1]
    return P, f.astype('u4'), np.concatenate([C.reshape(-1, 3), np.ones((len(P), 1))], 1).astype('f4')


_B = None
def make_head(out, controls=None):
    """controls 0..1: jaw_open mouth_wide mouth_round lips_press smile sad blink squint brow_worry brow_angry brow_up"""
    global _B
    if _B is None: _B = dict(np.load(P/'base.npz')); _B['ix'] = {str(n): i for i, n in enumerate(_B['shape_names'])}
    B = _B; out = Path(out); out.mkdir(parents=True, exist_ok=True); c = dict(controls or {}); c['lips_press'] = max(c.get('lips_press', 0), .45*max(0, 1-4*c.get('jaw_open', 0))*(1-c.get('smile', 0))*(1-c.get('mouth_wide', 0))); w = _controls_to_weights(c, B['ix']); a = np.nonzero(w > 1e-6)[0]
    p = B['face_pos']+np.tensordot(w[a], B['face_deltas'][a], 1); f = beauty(p).astype('f4'); write_glb(out/'sn_face.glb', f, recompute_normals(f, B['face_idx']), B['face_idx'], uv=B['face_uv'], color=B['face_col'])
    j = B['ix']['jaw_open']
    for n in ('upper_teeth', 'lower_teeth'):
        q, fi, col = arch(n == 'upper_teeth'); _d, k = cKDTree(B[n+'_pos']).query(q); q = beauty(q+w[j]*B[n+'_deltas'][j][k].mean(0)).astype('f4'); write_glb(out/f'sn_{n}.glb', q, recompute_normals(q, fi), fi, color=col, roughness=.34)
    n = 'tongue'; q = beauty(B[n+'_pos']+w[j]*B[n+'_deltas'][j]+np.array([0, .003, 0], 'f4')).astype('f4'); write_glb(out/f'sn_{n}.glb', q, recompute_normals(q, B[n+'_idx']), B[n+'_idx'], color=B[n+'_col'], roughness=.45)
    X, Z = np.meshgrid(np.linspace(-.0275, .0275, 17), np.linspace(-1, 1, 9)); Z = 1.673+Z*.030*np.sqrt(np.maximum(.06, 1-(X/.0285)**2)); q = beauty(np.stack([X, -.066+10*X**2, Z], -1).reshape(-1, 3)).astype('f4'); fi = grid(9, 17); fi = np.concatenate([fi, fi[:, ::-1]]).astype('u4'); write_glb(out/'sn_mouth_cavity.glb', q, np.tile(np.array([0, -1, 0], 'f4'), (len(q), 1)), fi, color=np.tile(np.array([1, 1, 1, 1], 'f4'), (len(q), 1)), roughness=1., base_color=(.035, .008, .008))
    mv = ((p-B['face_pos'])[B['lash_k']]*B['lash_w'][..., None]).sum(1)[B['lash_root']]; write_glb(out/'sn_lash.glb', beauty(B['lash_pos']+mv).astype('f4'), B['lash_nrm'], B['lash_idx'], color=B['lash_col'])


PARTS = [('face', 'sn_face', ' | smooth(angle=76) | mat("wx_skin")'), ('hair0', 'hair0', ' | mat("wx_lock")'), ('hair1', 'hair1', ' | mat("wx_lock")'), ('crown', 'crown', ' | smooth(angle=60) | mat("wx_crown")'), ('lash', 'sn_lash', ' | mat("wx_lash")')]+[(k, 'sn_'+k, '') for k in ('eye_l', 'eye_r', 'upper_teeth', 'lower_teeth', 'tongue', 'mouth_cavity')]
MATS = '''mat_def("wx_skin",color=(1,1,1),roughness=.60,sss=.14,sss_color=(.86,.42,.32),base_color_tex="skin.png",normal_tex="skin_nrm.png",normal_scale=.14)
mat_def("wx_lock",color=(1,1,1),roughness=.52,base_color_tex="lock_col.png",normal_tex="lock_nrm.png",normal_scale=.7)
mat_def("wx_lash",color=(1,1,1),roughness=.7)
mat_def("wx_crown",color=(.17,.012,.026),roughness=.34,metallic=.62)
'''
STATIC = ('hair0.glb', 'hair1.glb', 'crown.glb', 'skin.png', 'skin_nrm.png', 'lock_col.png', 'lock_nrm.png', 'sn_eye_l.glb', 'sn_eye_r.glb')
def head_dsl(move='', bone=None):
    return MATS+''.join(f'wx_{n} = load("{g}.glb",yup=false){move}{m}\n'+(f'skin(part="wx_{n}",bones=["{bone}"],max_influences=1,skinning="dqs")\n' if bone else '') for n, g, m in PARTS)

if __name__ == '__main__':
    t = time.time(); build(); print('built in', round(time.time()-t, 1), 's')
