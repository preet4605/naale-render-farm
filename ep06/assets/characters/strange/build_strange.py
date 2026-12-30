"""Doctor Strange head for Episode 6 on the same talking face as Wanda; suit, cloak and collar come from the pack.
run: python -B build_strange.py ; runtime: make_head(out, controls), make(out, controls) = whole figure (bones ds_b_*)"""
import math, re, shutil, sys, time
from pathlib import Path
import numpy as np
from scipy.interpolate import griddata
from scipy.ndimage import gaussian_filter
from scipy.spatial import cKDTree
from PIL import Image
sys.dont_write_bytecode = True
H = Path(__file__).resolve().parent; WX = H.parent/'wanda'; sys.path.insert(0, str(WX))
import build_wanda as W
from build_wanda import sm, ga, read, write_glb, recompute_normals, _controls_to_weights, CEN, EYE, Z0, Z1
P = H/'parts'; PK = H/'src/pack'; rng = np.random.default_rng(23); W.rng = rng
OFF = (0, .0072, -.0673)                 # set by eye height of the pack head (see build)


def sculpt(p):
    """lean, long and sharp: high cheekbones, hollow cheeks, narrow strong nose, thin lips, firm chin"""
    q = p.copy(); x, y, z = p.T; ax, sx = abs(x), np.sign(x); fr = sm(-.02, -.07, y); head = sm(1.628, 1.650, z+.30*np.maximum(0, -y-.045))
    q[:, 1] -= .0040*ga(z, 1.7640, .0075)*ga(ax, .027, .024)*fr                              # brow bone
    q[:, 0] *= 1-.045*sm(1.750, 1.775, z); q[:, 1] += .0045*sm(1.775, 1.812, z)*fr           # narrow temples, forehead leans back
    q[:, 0] += sx*.0042*ga(z, 1.7185, .009)*ga(ax, .057, .013)*sm(.0, -.03, y); q[:, 1] -= .0018*ga(z, 1.717, .009)*ga(ax, .045, .012)*fr
    hol = ga(z, 1.690, .015)*ga(ax, .050, .013)*sm(.0, -.04, y); q[:, 0] -= sx*.0062*hol; q[:, 1] += .0026*hol
    jaw = sm(1.626, 1.642, z)*(1-sm(1.670, 1.702, z))*sm(.026, .050, ax)*(1-sm(.018, .040, y)); q[:, 0] += sx*.0030*jaw
    chin = ga(z, 1.640, .014)*(1-sm(.018, .036, ax))*sm(-.05, -.08, y); q[:, 1] -= .0050*chin; q[:, 0] += sx*.0022*chin*sm(.003, .016, ax)
    q[:, 2] -= .075*np.maximum(0, 1.700-z)*head+.075*.050*(1-head)                             # longer lower face
    nose = ga(ax, 0, .020)*sm(1.690, 1.697, z)*(1-sm(1.742, 1.760, z))*sm(-.080, -.094, y); q[:, 0] *= 1-.17*nose; q[:, 1] -= .0016*nose*ga(z, 1.728, .012)
    lip = ga(x, 0, .030)*ga(z, 1.6735, .010)*sm(-.075, -.090, y); q[:, 2] -= (z-1.6735)*.30*lip; q[:, 1] += .0018*lip
    for s in (-1, 1): g = ga(x, s*EYE[0], .017)*ga(z, EYE[1], .0125)*sm(-.045, -.060, y); q[:, 2] += .10*(z-EYE[1])*g+s*.05*(x-s*EYE[0])*g
    q[:, 0] *= 1-.03*(1-head); return q


def hairline(d):
    a = np.abs(np.arctan2(d[:, 0], -d[:, 1])); z = np.interp(a, [0, .25, .50, .72, .95, 1.15, 1.35, 1.55, 1.75, 2.1, 2.5, 3.15], [1.799, 1.803, 1.812, 1.802, 1.776, 1.750, 1.728, 1.722, 1.748, 1.718, 1.696, 1.690])
    return z+.0014*np.sin(np.arctan2(d[:, 0], -d[:, 1])*17)


def surf(p, n, f, dens, N, flow, L, Wd, lift, base, S=5, K=4):
    A = p[f]; ar = np.linalg.norm(np.cross(A[:, 1]-A[:, 0], A[:, 2]-A[:, 0]), axis=1)*dens[f].mean(1); i = rng.choice(len(f), N, p=ar/ar.sum()); u, v = rng.random(N), rng.random(N); k = u+v > 1; u[k], v[k] = 1-u[k], 1-v[k]
    bc = np.stack([1-u-v, u, v], 1); x = (A[i]*bc[:, :, None]).sum(1); T = cKDTree(p); t = np.linspace(0, 1, S); path = np.zeros((N, S, 3)); up = path.copy(); l, w, h = L(x), Wd(x), lift(x); jit = rng.normal(0, 1, N)
    for j in range(S):
        e, k = T.query(x, k=5); q = 1/(e+1e-4); m = (n[k]*q[..., None]).sum(1); m /= np.linalg.norm(m, axis=1, keepdims=True)
        if j: x = x-((((x[:, None]-p[k])*m[:, None]).sum(2)*q).sum(1)/q.sum(1))[:, None]*m
        path[:, j] = x+m*(-.0006 if j == 0 else .0004)+m*(h*math.sin(math.pi*min(1, t[j]*.9+.05)))[:, None]*(j > 0); up[:, j] = m
        g = flow(x); g = g+np.cross(m, g)*(jit*.2)[:, None]; g -= (g*m).sum(1, keepdims=True)*m; g /= np.linalg.norm(g, axis=1, keepdims=True); x = x+g*(l/(S-1))[:, None]
    prof = (.40+.60*sm(0, .28, t))*(1-sm(.40, 1., t))**.75+.03; r = W.tubes(path, up, w, prof, t, base(x, N), K, .5); return r, np.repeat(f[i], S*(K+1), 0), np.repeat(bc, S*(K+1), 0)


def skin(p):
    N = 2048; r = np.hypot(p[:, 0], p[:, 1]-.012); th = np.arctan2(p[:, 0], -(p[:, 1]-.012)); cell = {}
    for i in np.argsort(-r): cell.setdefault((round(th[i]/.02), round(p[i, 2]/.0016)), i)
    i = np.array(list(cell.values())); g = 256; T, Z = np.meshgrid((np.arange(g)+.5)/g*2*math.pi-math.pi, Z1-(np.arange(g)+.5)/g*(Z1-Z0)); R = griddata((th[i]*.08, p[i, 2]), r[i], (T*.08, Z), 'linear'); R = np.where(np.isfinite(R), R, griddata((th[i]*.08, p[i, 2]), r[i], (T*.08, Z), 'nearest'))
    R = np.asarray(Image.fromarray(gaussian_filter(R, .8).astype('f4')).resize((N, N), Image.BICUBIC)); T, Z = np.meshgrid((np.arange(N)+.5)/N*2*math.pi-math.pi, Z1-(np.arange(N)+.5)/N*(Z1-Z0)); x, y = R*np.sin(T), .012-R*np.cos(T); ax = abs(x); fr = sm(-.03, -.06, y)
    tile = np.asarray(Image.open(WX/'src/sn_skin_v5_col.png').convert('RGB').resize((1024, 1024)))/255.; tile = np.tile(tile, (2, 2, 1)); c = np.ones((N, N, 3))*np.array([.735, .535, .435])*(1+.9*(tile/tile.mean((0, 1))-1))
    nz = lambda a, b: (lambda q: q/q.std())(gaussian_filter(rng.normal(0, 1, (N, N)), (a, b)))
    def mix(m, col, k=1.): nonlocal c; m = np.clip(m*k, 0, 1)[..., None]; c = c*(1-m)+np.array(col)*m
    def mul(m, col): nonlocal c; c = c*(1-np.clip(m, 0, 1)[..., None]*(1-np.array(col)))
    mul(ga(Z, 1.706, .013)*ga(ax, .046, .016)*fr*.35, (.95, .74, .70)); mul(ga(Z, 1.688, .015)*ga(ax, .053, .012)*fr*.55, (.74, .64, .58)); mul(ga(Z, 1.733, .0045)*ga(ax, .029, .013)*fr*.5, (.78, .64, .62))
    for k, h in enumerate((1.779, 1.787, 1.795)): mul(ga(Z, h+.0014*np.sin(x*70+k), .0005)*(1-sm(.018, .032, ax))*fr*.30, (.66, .52, .46))
    for s in (-1, 1): mul(ga(x-s*(.0225+(1.700-Z)*.42), 0, .0010)*sm(1.678, 1.684, Z)*(1-sm(1.696, 1.703, Z))*fr*.42, (.66, .50, .45)); mul(ga(x, s*.0042, .0006)*ga(Z, 1.765, .006)*fr*.35, (.62, .48, .43))
    ex = (ax-EYE[0])/.0142; top = EYE[1]+.0042*np.sqrt(np.clip(1-ex**2, 0, 1))+.0006*ex; mix(np.exp(-((Z-top)/.0010)**2)*(1-sm(.95, 1.1, abs(ex)))*fr, (.20, .115, .09), .75)
    bu = np.clip((ax-.0120)/.0380, 0, 1); bz = 1.7592+.0072*np.sin(math.pi*np.clip(bu*.80, 0, 1))-.0052*bu**2; bh = .0034*(1-.60*bu)*sm(0, .10, bu); inb = (ax > .011)*(1-sm(.049, .051, ax))*fr; mix(np.exp(-((Z-bz)/np.maximum(bh, 4e-4))**2)*inb, (.13, .085, .065), .72)
    lu = np.clip(ax/.0245, 0, 1.2); line = 1.6733-.0750*.0267; hi = .0062*(1-lu**2.1); lo = .0072*np.sqrt(np.clip(1-lu**2, 0, 1)); tl = np.where(Z > line, (Z-line)/np.maximum(hi, 1e-4), (line-Z)/np.maximum(lo, 1e-4)); lm = (1-sm(.75, 1.15, tl))*(1-sm(.94, 1.02, lu))*fr; mix(lm, (.56, .33, .28), .80); mix(ga(Z, line, .0006)*(1-sm(.93, 1., lu))*fr, (.17, .06, .05), .75)
    g = goatee(x, y, Z); mix(np.clip(g, 0, 1)*(.75+.25*nz(3, .8).clip(-1, 1)), (.13, .088, .066), .82); sh = sm(1.705, 1.690, Z+.25*np.maximum(0, y+.02))*sm(1.615, 1.632, Z)*sm(.045, -.0, y)*(1-lm); mix(sh, (.42, .32, .28), .26)
    d = np.stack([x, y, Z], -1).reshape(-1, 3)-CEN; ht = nz(8, .8); m = sm(-.003, .006, Z-hairline(d).reshape(N, N)-.001*ht)*~((ax > .064) & (y > -.022) & (y < .05) & (Z < 1.775)); mix(m, (.075, .055, .045), .93)
    Image.fromarray((np.clip(c, 0, 1)*255).astype('uint8')).save(P/'ds_skin.png'); return np.stack([th/(2*math.pi)+.5, (Z1-p[:, 2])/(Z1-Z0)], 1)


def goatee(x, y, z):
    """moustache, corner bridges and pointed chin beard; the lips stay free"""
    ax = abs(x); f = sm(-.055, -.070, y); mo = np.exp(-((z-(1.6850-.10*np.maximum(0, ax-.010)-7*np.maximum(0, ax-.014)**2))/.0038)**4)*(1-sm(.024, .0295, ax))*sm(.0003, .0016, ax)
    br = np.exp(-((ax-.0275)/.0032)**4)*sm(1.640, 1.648, z)*(1-sm(1.674, 1.683, z+.35*np.maximum(0, ax-.0265))); ch = (1-sm(.0235, .0290, ax))*(1-sm(1.6535, 1.6575, z+.10*ax))*sm(1.612, 1.619, z); so = (1-sm(.0030, .0055, ax))*(z < 1.6625)*(z > 1.645)
    return np.maximum.reduce([mo, br, ch, so*.9])*f


def hair(p):
    ear = (abs(p[:, 0]) > .062) & (p[:, 1] > -.03) & (p[:, 1] < .045) & (p[:, 2] < 1.775); q = p[(p[:, 2] > 1.66) & ~ear]; d = q-CEN; r = np.linalg.norm(d, axis=1); T = cKDTree(d/r[:, None])
    def proj(x, off): v = x-CEN; v = v/np.linalg.norm(v, axis=-1, keepdims=True); e, i = T.query(v, k=8); w = 1/(e+.02)**3; return CEN+v*((r[i]*w).sum(-1)/w.sum(-1)+off)[..., None], v
    N = 4800; k = np.arange(N)+.5; ph = np.arccos(1-2*k/N); th = math.pi*(1+5**.5)*k; D = np.stack([np.cos(th)*np.sin(ph), np.sin(th)*np.sin(ph), np.cos(ph)], 1)+rng.normal(0, .014, (N, 3)); D /= np.linalg.norm(D, axis=1)[:, None]
    X, V = proj(CEN+D, np.zeros(N)); edge = X[:, 2]-hairline(V); top = np.maximum(sm(1.785, 1.820, X[:, 2]), .75*sm(-.035, -.06, X[:, 1])*(1-sm(.045, .060, abs(X[:, 0])))); k = (edge > 0) & (rng.random(N) < .98-.55*top+.45*(edge < .014)*(X[:, 1] < -.04)); X, V, edge, top = X[k], V[k], edge[k], top[k]
    o = np.argsort(-X[:, 1]); X, V, edge, top = X[o], V[o], edge[o], top[o]; M = len(X); fr = sm(-.02, -.075, X[:, 1])*top; S = 11; t = np.linspace(0, 1, S)
    L = (.026+.044*top+.018*fr)*rng.uniform(.85, 1.15, M); Wd = (.0046+.0050*top)*rng.uniform(.7, 1.25, M); lift = (.0013+.0062*top+.0110*fr)*rng.uniform(.7, 1.3, M); L *= .55+.45*sm(0, .012, edge); lift *= .40+.60*sm(0, .012, edge)
    part = np.where(X[:, 0] > .024, .55, -.30); clump = np.sin(X[:, 0]*80+X[:, 1]*30)*.13+rng.normal(0, .08, M); path = np.zeros((M, S, 3)); x = X.copy(); path[:, 0] = X-V*.0012
    for j in range(1, S):
        v = (x-CEN)/np.linalg.norm(x-CEN, axis=1, keepdims=True); tp = np.maximum(sm(1.780, 1.812, x[:, 2]), sm(-.025, -.055, x[:, 1])*(1-sm(.050, .064, abs(x[:, 0]))))[:, None]; bk = sm(.03, .085, x[:, 1])[:, None]
        g = tp*np.stack([part+clump, np.ones(M), .1*np.ones(M)], 1)+(1-tp)*((1-bk)*np.stack([clump*.3, np.ones(M), -.55+clump], 1)+bk*np.stack([clump, .1*np.ones(M), -np.ones(M)], 1)); g -= (g*v).sum(1, keepdims=True)*v; g /= np.linalg.norm(g, axis=1, keepdims=True)
        x = x+g*(L/(S-1))[:, None]; path[:, j], _ = proj(x, .0012+lift*np.sin(np.pi*min(1, t[j]*.93+.04))**.8+.0010*t[j]); x = path[:, j]
    up = path-CEN; b = np.array([.070, .050, .040])*(1+.22*rng.normal(0, 1, M))[:, None]; az = np.abs(np.arctan2(X[:, 0], -X[:, 1])); gr = np.clip(sm(.80, 1.05, az)*(1-sm(1.75, 2.15, az))*(1-sm(1.785, 1.805, X[:, 2]))*(.55+.6*rng.random(M)), 0, .92)[:, None]; b = b*(1-gr)+np.array([.36, .345, .33])*gr
    return W.tubes(path, up, Wd, (.34+.66*sm(0, .28, t))*(1-sm(.45, 1., t))**.75+.02, t, b, 4, .52)


def build():
    d = dict(np.load(WX/'src/face_shapes.npz')); p0 = d['face_pos'].astype(float); f = d['face_idx'].astype(int); D = d['face_deltas'].astype(float); p = sculpt(p0); uv = skin(p); n = recompute_normals(p.astype('f4'), f)
    inner = (abs(p0[:, 0]) < .0235) & (p0[:, 2] > 1.6625) & (p0[:, 2] < 1.694) & (p0[:, 1] > np.interp(abs(p0[:, 0]), [0, .01, .02, .0255], [-.0947, -.0935, -.0880, -.0797])+.0006); col = np.ones((len(p), 3)); col[inner] = [.30, .10, .10]
    d.update(face_pos=p.astype('f4'), face_uv=uv.astype('f4'), face_col=col.astype('f4')); x, y, z = p.T; ax = abs(x)
    dn = goatee(x, y, z); dn[dn < .15] = 0; mo = lambda q: (sm(1.6785, 1.681, q[:, 2])*(abs(q[:, 0]) < .028))[:, None]
    G = surf(p, n, f, dn, 2600, lambda q: (1-mo(q))*np.stack([-np.sign(q[:, 0])*.25, .05+0*q[:, 0], -1+0*q[:, 0]], 1)+mo(q)*np.stack([np.sign(q[:, 0]), .1+0*q[:, 0], -.42+0*q[:, 0]], 1), lambda q: (.0045+.0060*sm(1.650, 1.630, q[:, 2]))*rng.uniform(.75, 1.25, len(q)), lambda q: (.00075+.0007*sm(1.655, 1.635, q[:, 2]))*rng.uniform(.7, 1.3, len(q)), lambda q: (.0003+.0014*sm(1.655, 1.635, q[:, 2]))*rng.uniform(.6, 1.4, len(q)),
             lambda q, N: np.array([.085, .056, .042])*(1+.2*rng.normal(0, 1, N))[:, None]+np.array([.13, .125, .12])*(rng.random(N) < .10)[:, None])
    bu = np.clip((ax-.0120)/.0380, 0, 1); bd = np.exp(-((z-(1.7592+.0072*np.sin(math.pi*np.clip(bu*.80, 0, 1))-.0052*bu**2))/(.0030-.0017*bu))**2)*sm(.010, .014, ax)*(1-sm(.047, .052, ax))*(y < -.05); bd[bd < .15] = 0
    B = surf(p, n, f, bd, 620, lambda q: np.stack([np.sign(q[:, 0]), .25+0*q[:, 0], .42-16*(abs(q[:, 0])-.016)], 1), lambda q: rng.uniform(.005, .008, len(q)), lambda q: rng.uniform(.00035, .00062, len(q)), lambda q: rng.uniform(.0002, .0005, len(q)), lambda q, N: np.array([.080, .054, .042])*(1+.18*rng.normal(0, 1, N))[:, None])
    ex = {}
    for k, (r, vi, bc) in (('goatee', G), ('brow', B)): ex.update({k+'_pos': r[0].astype('f4'), k+'_nrm': r[1].astype('f4'), k+'_idx': r[2], k+'_uv': r[3], k+'_col': r[4], k+'_vi': vi, k+'_bc': bc.astype('f4')})
    np.savez(P/'base.npz', **d, **ex); h = hair(p); write_glb(P/'ds_hair.glb', h[0], h[1], h[2], uv=h[3], color=h[4]); print('hair triangles', len(h[2]), 'goatee', len(G[0][2]))
    for e in 'lr':
        q, fi, c = read(WX/f'src/sn_eye_{e}.glb'); s = c[:, :3]; lum = s.mean(1); sat = s.max(1)-s.min(1); m = (sat > .03) & (lum < .5) & (lum > .02); s[m] = np.clip(lum[m][:, None]*np.array([.85, 1.25, 1.55]), 0, 1); write_glb(P/f'sn_eye_{e}.glb', q, recompute_normals(q.astype('f4'), fi), fi, color=c, roughness=.18)
    for q, a in (('sn_skin_v5_nrm.png', 'ds_nrm.png'), ('lock_col.png', 'lock_col.png'), ('lock_nrm.png', 'lock_nrm.png')): shutil.copy2(WX/'src'/q, P/a)


_B = None
def make_head(out, controls=None):
    global _B
    if _B is None: _B = dict(np.load(P/'base.npz')); _B['ix'] = {str(n): i for i, n in enumerate(_B['shape_names'])}
    B = _B; out = Path(out); out.mkdir(parents=True, exist_ok=True); w = _controls_to_weights({'lips_press': .15, **(controls or {})}, B['ix']); a = np.nonzero(w > 1e-6)[0]; dl = np.tensordot(w[a], B['face_deltas'][a], 1); p = B['face_pos']+dl
    write_glb(out/'sn_face.glb', p, recompute_normals(p, B['face_idx']), B['face_idx'], uv=B['face_uv'], color=B['face_col']); j = B['ix']['jaw_open']
    for n in ('upper_teeth', 'lower_teeth', 'tongue'): q = B[n+'_pos']+w[j]*B[n+'_deltas'][j]+np.array([0, .0022, -.0016], 'f4'); write_glb(out/f'sn_{n}.glb', q, recompute_normals(q, B[n+'_idx']), B[n+'_idx'], color=B[n+'_col'], roughness=.45)
    q = B['cavity_pos']*np.array([.85, 1, 1], 'f4'); write_glb(out/'sn_mouth_cavity.glb', q, recompute_normals(q, B['cavity_idx']), B['cavity_idx'], color=B['cavity_col'], roughness=.95, base_color=(.04, .012, .012))
    for k in ('goatee', 'brow'): write_glb(out/f'ds_{k}.glb', B[k+'_pos']+(dl[B[k+'_vi']]*B[k+'_bc'][..., None]).sum(1), B[k+'_nrm'], B[k+'_idx'], uv=B[k+'_uv'], color=B[k+'_col'])
    for x in ('ds_hair.glb', 'ds_skin.png', 'ds_nrm.png', 'lock_col.png', 'lock_nrm.png', 'sn_eye_l.glb', 'sn_eye_r.glb'): shutil.copy2(P/x, out/x)


MATS = '''mat_def("dx_skin",color=(1,1,1),roughness=.64,sss=.12,sss_color=(.84,.44,.32),base_color_tex="ds_skin.png",normal_tex="ds_nrm.png",normal_scale=.30)
mat_def("dx_lock",color=(1,1,1),roughness=.50,base_color_tex="lock_col.png",normal_tex="lock_nrm.png",normal_scale=.8)
'''
PARTS = [('face', 'sn_face', ' | smooth(angle=76) | mat("dx_skin")')]+[(k, 'ds_'+k, ' | mat("dx_lock")') for k in ('hair', 'goatee', 'brow')]+[(k, 'sn_'+k, '') for k in ('eye_l', 'eye_r', 'upper_teeth', 'lower_teeth', 'tongue', 'mouth_cavity')]
def head_dsl(move='', bone=None): return MATS+''.join(f'dx_{n} = load("{g}.glb",yup=false){move}{m}\n'+(f'skin(part="dx_{n}",bones=["{bone}"],max_influences=1,skinning="dqs")\n' if bone else '') for n, g, m in PARTS)

def make(out, controls=None):
    out = Path(out); make_head(out, controls); [shutil.copy2(x, out/x.name) for x in PK.glob('*.png')]; L = []
    for l in (PK/'strange_base.sculta').read_text(encoding='utf-8').splitlines():
        if re.match(r'(?:skin\(part=")?ds_m_(anatomical|sculpted_hair|v1\d_)', l) or re.match(r'mat_def\("ds_(new|v1\d)_', l): continue
        L.append(l)
    (out/'strange.sculta').write_text('\n'.join(L)+'\n'+head_dsl(f' | move{OFF}', 'ds_b_head'), encoding='utf-8')

if __name__ == '__main__':
    q = read(H.parents[2]/'incoming/chars/x/strange/Strange_V12c/source/portrait/strange_eye_l.glb')[0]; print('pack eye', q.mean(0).round(4), 'ours', read(WX/'src/sn_eye_l.glb')[0].mean(0).round(4)); t = time.time(); build(); print('built', round(time.time()-t, 1), 's')
