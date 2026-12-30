from . import *

def build(frame,params):
    s = Effect(params,[4.1,13.3,.028])
    t = frame
    if t<0 or t>=params.get('stop',209):
        return s
    def branch(a,b,level,strength,cut):
        q = [a,b]
        for k in range(level):
            pts = [a]
            for l,r in zip(q,q[1:]):
                amp = np.linalg.norm(r-l)*.23
                pts.extend([(l+r)/2+V(rng.uniform(-amp,amp),rng.uniform(-amp*.55,amp*.55),rng.random()*amp*.08),r])
            q = pts
        n = sat(cut)*(len(q)-1)
        path = q[:int(n)+1]
        if int(n)<len(q)-1:
            path.append(mix(q[int(n)],q[int(n)+1],n-int(n)))
        if n>0:
            s.line(path,.006*strength,G*strength*1.65)
            s.line(path,.002*strength,V(.55,1,.67)*strength*1.9)
            for pos in path[::3]:
                s.mote(pos,.033*strength,G*.11*strength)
            s.mote(path[-1],.023,G*strength)
        return q,path[-1]
    for j in range(5):
        rng = Random(params.get('seed',546)+j)
        u = sat((t-2*j)/params.get('duration',26))
        a = s.at+V((j-2)*.38,0,0)
        b = a+V(.57*(j-2),-params.get('length',4.4)*rng.uniform(.62,1),0)
        flicker = .68+.23*sin(2.1*t+j)+.09*cos(4.2*t+j)
        q,tip = branch(a,b,6,flicker,u)
        for k in range(6,60,7):
            end = q[k]+V(rng.choice([-1,1])*rng.uniform(.23,.72),rng.uniform(-.66,-.07),.014)
            sub,_ = branch(q[k],end,4,flicker*.58,(u-k/64)*8)
            branch(sub[7],sub[7]+V(.17,-.21,.01),3,flicker*.34,(u-k/64-.054)*14)
        if j%2==0 and u>0:
            s.light(tip+V(0,0,.16),G,3.7*flicker)
    s.light(s.at+V(0,-.19,.4),G,12*ease(t/7))
    return s
