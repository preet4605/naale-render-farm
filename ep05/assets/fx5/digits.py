"""Hand-drawn strokes in a vertical writing plane."""
from . import *

PATH = {
 '4': [[(.21,.52),(-.31,-.14),(.33,-.1)],[(.16,.53),(.13,-.51)]],
 '2': [[(-.28,.31),(-.19,.46),(-.04,.51),(.14,.48),(.24,.39),(.26,.26),(.19,.11),(-.29,-.48),(.28,-.44)]],
 '0': [[(.04+.27*sin(a)+.045*cos(a),.49*cos(a)) for a in np.linspace(0,tau,25)]],
 '.': [[(0,-.445),(.01,-.46)]],
 '-': [[(-.24,0),(.23,.02)]],
 '5': [[(.26,.48),(-.2,.46),(-.25,.02),(-.07,.11),(.12,.09),(.25,-.02),(.26,-.23),(.16,-.42),(-.04,-.5),(-.21,-.46),(-.29,-.36)]],
 '3': [[(-.27,.39),(-.14,.49),(.02,.5),(.18,.46),(.24,.34),(.22,.21),(.1,.09),(-.09,.025)],
       [(-.09,.025),(.11,.01),(.23,-.06),(.27,-.21),(.2,-.37),(.04,-.49),(-.15,-.47),(-.28,-.38)]]
}

def stroke(s,ch,o,h,yaw,m,c,progress=1,tilt=0,solid=True,wipe=-1):
    right = V(cos(yaw),sin(yaw),0)
    up = V(0,0,1)
    x = h*(cos(tilt)*right+sin(tilt)*up)
    z = h*(cos(tilt)*up-sin(tilt)*right)
    normal = np.cross(right,up)
    if ch=='.':
        dot = o-.439*z
        if solid:
            s.obj(f'sphere({h*.069:.7f},segs=12) | move{vec(dot)}',m)
        s.mote(dot,h*.041,c*1.85)
        s.mote(dot,h*.099,c*.1)
        return dot
    rng = Random(ord(ch))
    tip = o
    for k,path in enumerate(PATH[ch]):
        samples = [np.array(path[0])]
        for a,b in zip(path,path[1:]):
            samples.extend(np.linspace(a,b,max(2,int(np.linalg.norm(np.subtract(a,b))*20)+1))[1:])
        end = sat(progress*len(PATH[ch])-k)*(len(samples)-1)
        if end<.001:
            continue
        visible = samples[:int(end)+1]
        if end-int(end)>.001:
            visible.append(mix(samples[int(end)],samples[int(end)+1],end-int(end)))
        pts = []
        for u,v in visible:
            tip = o+x*(u+rng.uniform(-.005,.005))+z*(v+rng.uniform(-.004,.004))
            if u<wipe:
                continue
            pts.append(tip)
            if solid:
                s.mote(tip+x*rng.uniform(-.048,.048)+z*rng.uniform(-.032,.032),h*.006,c*rng.uniform(.05,.8))
        if len(pts)>1:
            if solid:
                s.tube(pts,h*(.052 if ch=='.' else .033),m)
                s.tube([p+normal*h*.029+x*rng.uniform(-.013,.013) for p in pts],h*.008,m)
            s.line(pts,h*(.013 if solid else .024),c)
            for p in pts[::3]:
                s.mote(p,h*.06,c*.026)
    return tip

def build(frame,params):
    p,t = params,frame
    s = Effect(p,[1.15,9.35,1.68])
    mode = p.get('mode','field')
    o,h = s.at,p.get('height',.55)
    a = s.yaw(o)
    right = V(cos(a),sin(a),0)
    red = s.mat('ruby',R,2.3)
    cyan = s.mat('ice',C,1.65)
    if mode=='field':
        board = np.array(p.get('board',[0,11.48,1.65]))
        for row in range(p.get('rows',7)):
            u = ease((t-row*4)/31)
            angle = row*2.4+t*.005
            goal = V(1.38*sin(angle),9.46+1.08*cos(angle),.62+row*.34+.08*sin(angle*3))
            center = mix(board+V(0,0,(row-3)*.19),goal,u)
            yaw = u*s.yaw(center)
            for i,ch in enumerate('2.0024'):
                pos = center+V(cos(yaw),sin(yaw),0)*(i-2.5)*(.118+.077*u)
                stroke(s,ch,pos,.145+.09*u,yaw,cyan,C*(.35+.36*u),solid=False)
        for side in (-1,1):
            s.light(mix(board,V(.9*side,9.32,1.84),ease(t/46)),C,3+9*ease(t/46))
    elif mode=='equation':
        u = ease((t-p.get('red',24))/6)
        for i,ch in enumerate('2.0024'):
            pos = o+right*h*(i-5)*.77
            turn = (1 if i==5 else 0)*u
            c = mix(C,R,turn)
            m = s.mat('n'+str(i),c,1.8)
            stroke(s,ch,pos,h,a+(0 if i==5 else u*1.19),m,c*.65)
        s.light(o,mix(C,R,u),8)
    elif mode=='stamp':
        k = ease(t/4)+.14*sin(t*.85)*exp(-max(0,t-4)*.38)
        if k>.01:
            for i,ch in enumerate('-5'):
                stroke(s,ch,o+right*(i-.5)*.77*h,h*k,a,cyan,C,wipe=(ease((t-p.get('wipe',52))/9)*2-i-.5)*.78)
            s.light(o,C,6*(1-ease((t-p.get('wipe',52))/9)))
    elif mode=='write':
        tip = stroke(s,'3',o,h,a,s.mat('white',W,2),W,ease(t/p.get('duration',48)))
        if t>0:
            s.light(tip,W,3)
    elif mode in ('fly','four'):
        u = ease(t/p.get('duration',18)) if mode=='fly' else 0
        def arc(q):
            return mix(o,np.array(p.get('end',[2.56,9.68,1.68])),q)+V(0,0,.19*sin(pi*q))
        pos = arc(u)
        for j in range(1,25):
            q = ease((t-j*.25)/p.get('duration',18))
            if mode=='fly' and q<u:
                s.mote(arc(q)+V(0,0,.022*sin(j)),.016,R*(1-j/25)*.5)
        stroke(s,'4',pos,h,s.yaw(pos),red,R*.9,tilt=.32*sin(tau*u))
        s.light(pos,R,p.get('power',8))
    else:
        raise ValueError(mode)
    return s
