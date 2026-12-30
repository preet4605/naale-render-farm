from . import *

def build(frame,params):
    s = Effect(params,[0,0,0])
    o,rng = s.at,s.rng
    if params.get('mode')=='ash':
        s.light(o+V(0,-.85,-.45),W,30)  # behind and below him: the face stays readable
        for i in range(245):
            x,y,z = rng.uniform(-1,1),rng.uniform(-.7,.65),rng.uniform(-1,1)
            pos = o+V(x+.06*sin(i+frame*.06),y,(z+frame*rng.uniform(.007,.021))%2-1)
            s.line([pos,pos+V(.006*cos(frame*.1+i),0,.012)],rng.uniform(.0006,.003),W*rng.random())
        return s
    s.flash = ease((frame-89)/11)
    if frame>=100:
        return s
    rad = .28+36*(frame/100)**1.7
    s.face([o+rad*V(cos(a),sin(a),0) for a in np.linspace(0,tau,144)],W*2.4)
    s.mote(o,rad*.74,W*.64)
    debris = []
    # Build from the outskirts inwards so near roof edges hide distant walls.
    for j in sorted(range(-19,20),key=abs,reverse=True):
        for k in sorted(range(-12,13),key=abs,reverse=True):
            pos = o+V(k*1.81+.54*(k//4),j*1.81+.6*(j//3),0)
            d = np.linalg.norm(pos-o)
            width,length,height = rng.uniform(.29,.81),rng.uniform(.29,.8),rng.uniform(.68,6)
            tint = V(.26,.35,.49)*rng.uniform(.03,.27)
            spin = rng.uniform(-1,1)
            # Wide diagonal boulevard and narrow warm window strips.
            if abs(k+.47*j-3.5)<.56:
                continue
            u = ease((rad-d+2)/6)
            if u>=1:
                continue
            x = V(cos(u*spin),sin(u*spin),0)*width*(1-u)
            y = V(-sin(u*spin),cos(u*spin),0)*length*(1-u)
            base = pos+V(0,0,u*8)
            roof = base+V(u*spin*3,0,height*(1-u))
            for side in (1,-1):
                s.face([base+side*x-y,base+side*x+y,roof+side*x+y,roof+side*x-y],tint*.46+W*.55*u)
                s.face([base+side*y-x,base+side*y+x,roof+side*y+x,roof+side*y-x],tint*.65+W*.27*u)
            s.face([roof-x-y,roof+x-y,roof+x+y,roof-x+y],tint+W*u*.65)
            if spin>-.36:
                s.face([roof+x*a+y*b for a,b in [(-.7,-.6),(.1,-.6),(.1,.2),(-.7,.2)]],tint*.55+W*u*.6)
            if spin>.38:
                for n in range(4):
                    s.line([roof+x*.32+y*(n*.25-.4),roof+x*.74+y*(n*.25-.4)],.031,tint*1.8)
            if spin<-.58:
                for n in range(1,8):
                    corner=mix(roof,base,n/9)+x*(1 if k<0 else -1)
                    s.line([corner-y*.8,corner+y*.8],.024,V(.74,.36,.12)*.28)
            s.line([roof-x-y,roof+x-y,roof+x+y],.029,tint*2+W*u)
            if u>0:
                for a in range(6):
                    debris.append(roof+u*V(sin(a+k),cos(j-a),a*.55))
    for pos in debris:
        s.mote(pos,.052,W*.84)
    return s
