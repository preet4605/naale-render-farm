from . import *

def build(frame,params):
    s = Effect(params,[0,10.1,1.65])
    t = frame
    hit = t-params.get('hit',1e5)
    amp = .002+(.012*(1-hit/3) if 0<=hit<3 else 0)
    o = s.at+amp*V(sin(t*1.3),0,cos(t*1.3))
    floor = params.get('floor',.012)
    if 'fade' in params:
        s.gain *= 1-ease((t-params['fade'])/24)
        if not s.gain:
            return s
    mask = params.get('mask')
    if mask:
        center = mix(np.array(mask[:3]),np.array(params.get('exit',mask[:3])),ease((t-params.get('enter',0))/params.get('duration',36)))
    def trace(pts,r,c,core=False):
        segments = [[]]
        for q in pts:
            if mask and np.linalg.norm(q-center)<mask[3]:
                if segments[-1]:
                    s.mote(segments[-1][-1],.009,B*.7)
                    segments.append([])
            else:
                segments[-1].append(q)
        for seg in segments:
            if len(seg)>1:
                if core:
                    s.tube(seg,r,'core')
                s.line(seg,r,c)
    s.mat('core',B,2.4,.17,.42)
    foot = V(o[0],o[1],floor)
    for j in range(-9,10):
        d = j*.17
        l = sqrt(2.55-d*d)
        for axis in [0,1]:
            trace([foot+(V(d,x,0) if axis else V(x,d,0)) for x in np.linspace(-l,l,30)],.0017,B*.22)
    for i in range(9):
        rad = [.75,.72,.68,.61,.59,.44,.33,.26,.16][i]
        az = .017*t*(-1)**i+i*1.06
        tilt = [0,0,.14,.93,.93,-.86,1.35,.29,1.52][i]
        u = V(cos(az),sin(az),0)
        v = V(-sin(az)*cos(tilt),cos(az)*cos(tilt),sin(tilt))
        hub = o+V(0,0,[-.14,-.14,-.08,0,0,0,0,.23,0][i])
        def pt(a,r=rad):
            return hub+r*(u*cos(a)+v*sin(a))
        if i in (3,5,8):
            trace([pt(a) for a in np.linspace(0,tau,81)],.004,C*.48,True)
        for j in range(12):
            a = j*tau/12
            trace([pt(a+b) for b in np.linspace(.012,.49,10)],.0025,(B if i%2 else C)*(.35 if j%3 else 1))
            if i in (0,3,6):
                trace([pt(a),pt(a,rad-.055)],.003,C*.85)
                for k in range(1,8):
                    b = a+k*tau/96
                    trace([pt(b),pt(b,rad-.014)],.0016,B*.65)
            if i==1 and j%2==0:
                trace([pt(a),pt(a,.51),pt(a,.39)+V(0,0,.18)],.003,B*.6)
                s.mote(pt(a),.011,C*.84)
    for j in range(8):
        a = tau*j/8+t*.024
        trace([o+V(.15*cos(a),.15*sin(a),-.065),o+V(0,0,-.64)],.0025,B*.65)
    trace([o+V(0,0,-.64),o+V(0,0,.34)],.005,C*.9,True)
    s.mote(o,.04,C*1.6)
    if hit>-16:
        trace([foot,mix(foot,o+V(0,0,-.64),ease((hit+16)/16))],.0028,V(.56,.84,1)*3)
        if 0<=hit<16:
            trace([o+V(cos(a)*hit*.095,sin(a)*hit*.095,-.64) for a in np.linspace(0,tau,100)],.005,C*(1-hit/16))
    s.light(o,B,17+24*exp(-abs(hit)))
    s.light(foot+V(0,0,.22),B,1.8)
    return s
