"""Wanda as a film character: pack suit + our talking head. Extra controls (0..1): crown, glow (crown and eyes burn scarlet), look_x, look_y (-1..1 as .5+.5v), tear (runs down the left cheek), blood (from the nose), bind (light on wrists)"""
import re, sys
from pathlib import Path
import numpy as np
import packchar
H = Path(__file__).resolve().parent; sys.path.insert(0, str(H))
import wanda_body as WB, build_wanda as W
PREFIX = 'wa'; TEXTURES = []; STAGE_FILES = []; D = packchar.TMP/'wanda'; NAMES = 'jaw_open mouth_wide mouth_round lips_press smile sad blink squint brow_worry brow_angry brow_up'.split()
def face(c): r = {k: float(c.get(k, 0)) for k in NAMES}; r['blink'] = max(r['blink'], float(c.get('blink_l', 0)), float(c.get('blink_r', 0))); return r
def on_face(p, x, z, out=.0012): i = np.argmin((p[:, 0]-x)**2+(p[:, 2]-z)**2+(p[:, 1] > -.03)*9); return p[i]+np.array([0, -out, 0])
def posed(M, r): B = M._B; w = M._controls_to_weights({'lips_press': .10, **r}, B['ix']); a = np.nonzero(w > 1e-6)[0]; return B['face_pos']+np.tensordot(w[a], B['face_deltas'][a], 1)
def line(P, gap=.0030):
    """tear path without folds: drop points inside the eye socket, too close together, or at a sharp corner"""
    while len(P) > 2 and P[0][1] > P[1][1]+.004: P = P[1:]
    Q = [P[0]]
    for q in P[1:]:
        if np.linalg.norm(q-Q[-1]) >= gap: Q.append(q)
    k = 1
    while k < len(Q)-1:
        a, b = Q[k]-Q[k-1], Q[k+1]-Q[k]
        if a@b < .5*np.linalg.norm(a)*np.linalg.norm(b): Q.pop(k); k = max(1, k-1)
        else: k += 1
    return Q
V = lambda q: '('+','.join(f'{x:.5f}' for x in q)+')'
def eyes(t, var, off, lx, ly):
    """turns each eyeball about its own centre"""
    for s, x in (('l', 1), ('r', -1)):
        c = np.array([x*W.EYE[0], -.062, W.EYE[1]]); t = re.sub(rf'^({var}_eye_{s} = load\("[^"]+",yup=false\))', lambda m: m[1]+f' | move({-c[0]:.5f},{-c[1]:.5f},{-c[2]:.5f}) | rot({-ly*20:.3f},0,{lx*26:.3f}) | move({c[0]:.5f},{c[1]:.5f},{c[2]:.5f})', t, flags=re.M)
    return t
def stage(D, text, tag, keep):
    out = []
    for r in sorted(set(re.findall(r'"([^"\n]+\.(?:glb|png|jpg|obj))"', text))):
        q = D/f'{tag}_{r}'
        if not (r in keep and q.exists()): q.write_bytes((D/r).read_bytes())
        out.append(q); text = text.replace(f'"{r}"', f'"{tag}_{r}"')
    return text, out
def build(controls=None):
    c = controls or {}; r = face(c); WB.make(D, r); t = (D/'wanda.sculta').read_text(encoding='utf-8'); g = float(c.get('glow', 0)); cr = float(c.get('crown', 1)); head = 'max_influences=1,skinning="dqs")\n'; mv = f' | move(0,0,{-W.OFF})'
    t = eyes(t, 'wx', W.OFF, 2*float(c.get('look_x', .5))-1, 2*float(c.get('look_y', .5))-1)
    if cr < .02: t = '\n'.join(l for l in t.splitlines() if 'wx_crown' not in l)+'\n'
    if g > .01:
        t = t.replace('mat_def("wx_crown",', f'mat_def("wx_crown",emissive=(1,.035,.03),emissive_strength={2.6*g:.3f},'); t += f'mat_def("wx_eyeglow",color=(.5,.02,.02),roughness=.3,emissive=(1,.05,.035),emissive_strength={3.2*g:.3f})\n'
        for s, x in (('l', 1), ('r', -1)): t += f'wx_iris{s} = sphere(1,segs=14,rings=9) | scale(.0062,.0022,.0062) | move{V((x*W.EYE[0]+.0040*(2*float(c.get("look_x", .5))-1), -.0772, W.EYE[1]))}{mv} | mat("wx_eyeglow")\nskin(part="wx_iris{s}",bones=["wa_b_head"],{head}' if r['blink'] < .5 and g > .35 else ''
    p = posed(W, r)
    if c.get('tear', 0) > .02:
        q = float(c['tear']); z = 1.7340-.052*q; t += 'mat_def("wx_tear",color=(1,.80,.70),roughness=.30,metallic=0)\n'
        P = [on_face(p, .031+.0012*np.sin(i*.45), 1.7345-(1.7345-z)*i/12, .0013) for i in range(13)]; P = line(P); P = line(list(W.beauty(np.array(P)))); P = [P[0]]+[(P[i-1]+2*P[i]+P[i+1])/4 for i in range(1, len(P)-1)]+P[-1:]*(len(P) > 1); run = len(P) > 1
        t += ('wx_tr = tube(['+','.join(map(V, P))+f'],r=.00042,segs=8){mv} | mat("wx_tear")\n' if run else '')+f'wx_td = sphere(1,segs=10,rings=7) | scale(.0014,.0011,.0020) | move{V(P[-1])}{mv} | mat("wx_tear")\n'+''.join(f'skin(part="wx_{n}",bones=["wa_b_head"],{head}' for n in (('tr', 'td') if run else ('td',)))
    if c.get('blood', 0) > .02:
        q = float(c['blood']); P = [on_face(p, -.0058-.0008*i/5, 1.6925-(.0026+.0052*q)*i/5, .0004) for i in range(6)]; P = line(list(W.beauty(np.array(P))), .0012); t += 'mat_def("wx_blood",color=(.50,.012,.010),roughness=.22,metallic=0)\nwx_bl = tube(['+','.join(map(V, P))+f'],r=.0013,segs=8){mv} | mat("wx_blood")\nskin(part="wx_bl",bones=["wa_b_head"],{head}'
    t, STAGE_FILES[:] = stage(D, t, 'wa', set(W.STATIC)|{'weave.png'}); return t
