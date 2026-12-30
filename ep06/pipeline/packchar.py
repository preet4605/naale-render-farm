"""Shared adapters for Episode 6's character pack: rigged GLB heroes and native text heroes."""
import json, math, re, struct, tempfile
from pathlib import Path
import numpy as np
TMP = Path(tempfile.mkdtemp(prefix='ep06_ch_'))

def glb_json(p):
    b = Path(p).read_bytes(); n = struct.unpack_from('<I', b, 12)[0]; return b, json.loads(b[20:20+n]), b[20+n:]

def retint(src, dst, fn):
    """copy of a GLB with changed material numbers (geometry untouched)"""
    b, j, rest = glb_json(src)
    for m in j.get('materials', []): fn(m)
    s = json.dumps(j, separators=(',', ':')).encode(); s += b' '*(-len(s) % 4); body = struct.pack('<II', len(s), 0x4E4F534A)+s+rest; Path(dst).write_bytes(struct.pack('<4sII', b'glTF', 2, 12+len(body))+body)

def glb_manifest(p, name, prefix):
    """rest skeleton of a rigged GLB in the film's space (Z up, front -Y): head of every joint; a joint's end is its first film child"""
    b, j, rest = glb_json(p); bin_ = rest[8:]; sk = j['skins'][0]; a = j['accessors'][sk['inverseBindMatrices']]; v = j['bufferViews'][a['bufferView']]
    M = np.frombuffer(bin_, '<f4', a['count']*16, v.get('byteOffset', 0)+a.get('byteOffset', 0)).reshape(-1, 4, 4).transpose(0, 2, 1); H = {}; par = {c: i for i, n in enumerate(j['nodes']) for c in n.get('children', [])}
    for k, n in enumerate(sk['joints']): x, y, z = np.linalg.inv(M[k])[:3, 3]; H[n] = [float(x), float(-z), float(y)]
    N = lambda i: j['nodes'][i].get('name', ''); tag = prefix+'_b_'; bones = {}
    for n in sk['joints']:
        if not N(n).startswith(tag): continue
        q = par.get(n)
        chain = []
        while q is not None and not N(q).startswith(tag): chain.append(q); q = par.get(q)
        bones[N(n)[len(tag):]] = dict(at=H[n], to=[H[n][0], H[n][1], H[n][2]+.05], parent=N(q)[len(tag):] if q is not None else None, length=.05)
    for k, c in bones.items():
        kids = [x for x in bones.values() if x['parent'] == k]
        if kids: c['to'] = kids[0]['at']; c['length'] = math.dist(c['at'], c['to'])
    # arms: the film's rest pose hangs down; 'align' turns the pack's A-pose into it, clips and hand targets then fit everyone
    al = {}
    for s, sx in (('l', 1), ('r', -1)):
        P = [np.array(bones[f'{q}_{s}']['at']) for q in ('upperarm', 'forearm', 'hand')]; U = np.array([.217*sx, 0, -.976]); F = np.array([.170*sx, -.130, -.977]); U /= np.linalg.norm(U); F /= np.linalg.norm(F); u, f = P[1]-P[0], P[2]-P[1]; lu, lf = np.linalg.norm(u), np.linalg.norm(f)
        A, Bm = turn(u/lu, U), turn(f/lf, F); e = P[0]+U*lu; w = e+F*lf; al[s] = [A.tolist(), Bm.tolist()]
        for k, c in bones.items():
            if k.endswith('_'+s) and k[:-2] not in ('upperarm', 'forearm', 'thigh', 'shin', 'foot', 'eye') : c['at'] = (w+Bm@(np.array(c['at'])-P[2])).tolist()
        bones[f'forearm_{s}']['at'] = e.tolist(); bones[f'upperarm_{s}']['to'] = e.tolist(); bones[f'forearm_{s}']['to'] = w.tolist()
    d = lambda a, b: math.dist(bones[a]['at'], bones[b]['at']); L = {f'{l}_{s}': dict(upper=d(f'{u}_{s}', f'{w}_{s}'), lower=d(f'{w}_{s}', f'{e}_{s}')) for l, u, w, e in (('arm', 'upperarm', 'forearm', 'hand'), ('leg', 'thigh', 'shin', 'foot')) for s in 'lr'}
    return dict(name=name, prefix=prefix, align=al, bones=bones, missing_fingers=not any(k.startswith('index') for k in bones), height=max(c['at'][2] for c in bones.values())+.2, limbs=L)

def turn(a, b):
    v = np.cross(a, b); c = float(a@b); K = np.array([[0, -v[2], v[1]], [v[2], 0, -v[0]], [-v[1], v[0], 0]]); return np.eye(3)+K+K@K/(1+c)

def align_bones(al, bones, to_mat, to_euler):
    out = dict(bones); M = lambda k: np.array(to_mat(*bones.get(k, (0, 0, 0))))
    for s, (A, B) in al.items():
        A, B = np.array(A), np.array(B); out[f'upperarm_{s}'] = to_euler((M(f'upperarm_{s}')@A).tolist()); out[f'forearm_{s}'] = to_euler((A.T@M(f'forearm_{s}')@B).tolist()); out[f'hand_{s}'] = to_euler((B.T@M(f'hand_{s}')@B).tolist())
    return out

def text_hero(folder, files, prefix, tag):
    """native .sculta hero: every material, part and file name gets this hero's tag so that two heroes never collide"""
    cache = {}
    def get(k):
        if k in cache: return cache[k]
        t = (folder/files[k]).read_text(encoding='utf-8'); st = []
        for r in set(re.findall(r'"([^"\n]+\.(?:glb|png|jpg|obj))"', t)):
            n = f'{tag}_{Path(r).name}'; q = TMP/n
            if not q.exists(): q.write_bytes((folder/r).read_bytes())
            st.append(q); t = t.replace(f'"{r}"', f'"{n}"')
        t = '\n'.join(l for l in t.splitlines() if not re.match(r'\s*(?:camera|post|sky|light|area_light|spot|floor|anim)\s*[(=]', l)); cache[k] = (t, st); return cache[k]
    return get
