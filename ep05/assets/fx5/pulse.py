from . import *

def build(frame,params):
    s = Effect(params,[.6,-1,1.15])
    u = frame/params.get('duration',14)
    if not 0<=u<1:
        return s
    o = s.at+V((u-.5)*params.get('width',5),0,0)
    amp = ease(u*6)*ease((1-u)*5)
    for j in range(4):
        r = 1.24+j*.032
        for i in range(16):
            pts = [o+V(-.058*j+.018*sin(6*a+frame*.5),r*cos(a),r*sin(a)) for a in np.linspace(i*tau/16,(i+.92)*tau/16,9)]
            s.line(pts,.007/(1+.4*j),(C if j==0 else B)*amp/(1+j))
            if j==0:
                s.mote(pts[0],.054,B*.26*amp)
    for i in range(72):
        pos = o+V(s.rng.uniform(-.23,0),s.rng.uniform(-1,1),s.rng.uniform(-1.1,1.1))
        s.line([pos,pos+V(.07,0,0)],.0016,C*amp*.45)
    s.light(o+V(0,-.52,.31),B,26*amp)
    return s
