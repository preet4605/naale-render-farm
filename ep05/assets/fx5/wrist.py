from . import *

def build(frame,params):
    s = Effect(params,[.28,8,1.35])
    o = s.at
    yaw = s.yaw(o)
    tilt = radians(params.get('tilt',27))
    x = V(cos(yaw),sin(yaw),0)
    z = V(-sin(tilt)*sin(yaw),sin(tilt)*cos(yaw),cos(tilt))
    r = params.get('radius',.088)
    def pt(a,k):
        return o+r*k*(x*cos(a)+z*sin(a))
    for j in range(4):
        for k in range(8):
            s.line([pt(a,.25*(j+1)) for a in np.linspace(k*pi/4,k*pi/4+.738,20)],.00054,C*(.78 if j==3 else .15))
    for j in range(48):
        a = tau*j/48
        s.line([pt(a,.99),pt(a,.88 if j%4==0 else .95)],.00042,C*.62)
    for i in range(36):
        pos = pt(s.rng.random()*tau,sqrt(s.rng.random())*.85)
        s.mote(pos,.00072,C*s.rng.uniform(.24,1.4))
    s.line([o,pt(frame*.047,1)],.0006,C*.7)
    s.mote(o,.0024,W)
    dot = pt(.57,1.31)
    s.mote(dot,.003,R*1.4)
    for cue in params.get('pings',[45,61]):
        u = (frame-cue)/13
        if 0<=u<1:
            s.line([dot+u*(pt(a,.34)-o) for a in np.linspace(0,tau,37)],.00074,R*(1-u)*2)
            s.mote(dot,.006,R*(1-u))
    cursor = -16
    for i,d in enumerate([1,1,1,3,3,3,1,1,1]):
        a = o+r*(cursor*.043*x-1.21*z)
        lit = (frame/2)%34
        s.line([a,a+r*x*d*.046],.0011,C*(1.7 if cursor+16<=lit<cursor+16+d else .31))
        cursor += d+(3 if i in (2,5) else 1)
    s.light(o+z*.022,C,.46)
    return s
