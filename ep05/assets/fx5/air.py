from . import *

PALETTE = {'altar':V(1,.52,.17),'torch':V(1,.39,.13),'warm':V(1,.57,.17),'gold':V(1,.57,.074),
           'dock':V(.28,.52,.83),'reactor':C,'trophy':V(.65,.73,1),'white fire':W,'memory':W,
           'door':G,'doom':G,'lightning':G,'hologram':B,'scan':C,'numbers':C,'map':C,'red digit':R}

def build(frame,params):
    s = Effect(params,[0,10.1,1.45])
    rng,o = s.rng,s.at
    t = frame/24
    mood = params.get('mood','altar')
    c = PALETTE[mood]
    for _ in range(params.get('count',205)):
        a,b,h = rng.uniform(-1,1),rng.uniform(-.81,.81),rng.uniform(-1.4,1.4)
        z = (h+t*rng.uniform(.03,.12))%2.8-1.4
        pos = o+V(a+.043*sin(2*t+h*6),b+.04*cos(t+a),z)
        beam = exp(-((a-.23*z+.12)/.39)**2)
        intensity = (.045+beam*.62)*ease((1.4-abs(z))/.3)*rng.uniform(.2,1.5)
        s.mote(pos,rng.uniform(.0008,.0036),c*intensity)
    if params.get('mist',mood in ('door','doom','lightning')):
        for i in range(28):
            pos = V(o[0]+rng.uniform(-1.6,1.6)+.17*sin(t+i),o[1]+rng.uniform(-1,1),params.get('floor',0)+rng.random()*.06)
            for j in range(7):
                s.mote(pos+V(j*.044,0,.012*sin(i+j+t)),.053,c*.0012)
    if 'torch' in params:
        for j in range(52):
            u = (j/52+t*.29)%1
            pos = np.array(params['torch'])+V(.064*sin(8*u-t)+u*.085,.044*cos(14*u+t),u*.74)
            s.mote(pos,.019+.048*u,mix(c,V(.32,.38,.48),u)*.007*sin(pi*u))
    return s
