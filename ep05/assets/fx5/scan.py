from . import *

# Engraved single-line alphabet, coordinates on a 4 by 6 cell.
LETTERS = {'E':'46060040 0323','M':'0006234640','P':'00063645433303','T':'0646 2620',
           'Y':'062346 2320','S':'453616050413334241301001','H':'0600 0343 4640','L':'060040'}

def build(frame,params):
    s = Effect(params,[4.9,1,1.55])
    o = s.at
    yaw = radians(params.get('yaw',-90))
    x,y,z = V(cos(yaw),sin(yaw),0),V(-sin(yaw),cos(yaw),0),V(0,0,1)
    rx,ry,rz = params.get('radii',[.145,.167,.184])
    count = 0
    for j in range(26):
        age = frame-6-j*1.24
        fade = ease(age/2)*(1-ease((frame-params.get('off',128)-j*.91)/2))
        if not fade:
            continue
        count += fade
        level = (j-12.5)/13
        r = sqrt(1-level*level)
        pts = [o+r*(x*rx*sin(a)-y*ry*cos(a))+z*rz*level for a in np.linspace(-1.41,1.41,42)]
        s.line(pts,.00082,C*fade*(.35+exp(-age*.21)))
        s.mote(pts[20],.004,C*fade*.24)
    if count:
        s.light(o-y*.26,C,2.4*count/26)
    u = ease((frame-36)/6)*(1-ease((frame-params.get('off',128))/16))
    if u:
        base = np.array(params.get('label',o-y*.164-z*.089))
        for row,word in enumerate(['EMPTY','SHELL']):
            for j,ch in enumerate(word):
                for path in LETTERS[ch].split():
                    pts = [base+x*((j-2)*6+int(a)-2)*.0028+z*(int(b)-row*8)*.0028 for a,b in zip(path[::2],path[1::2])]
                    s.line(pts,.00116,R*1.68*u)
        s.light(base-y*.012,R,.072*u)
    return s

