from . import *
from .digits import PATH

def build(frame,params):
    s = Effect(params,[1.15,9.35,1.68])
    mode = params.get('mode','burst')
    t = frame/24
    o = s.at
    rng = s.rng
    if mode=='sliver':
        size = params.get('size',.014)
        s.obj(f'extrude2d({[(-.45*size,0),(.49*size,-.14*size),(.35*size,.12*size)]},0,{size*.09:.7f}) | rot{vec(params.get("rot",[74,10,18]))} | move{vec(o)}',s.mat('sliver',R,2.8,.1,.68))
        s.light(o,R,.014)
        s.mote(o,size*.4,R*.18)
        return s
    if mode=='sparks':
        for i in range(104):
            x,y,u,v = rng.uniform(-.49,.49),rng.uniform(-.39,.39),rng.random(),rng.uniform(.18,.48)
            z = .72-((u*1.6+t*v)%1.6)
            pos = o+V(x+.028*sin(i+t*4),y,z)
            fade = (1-ease((frame-43)/43))*ease((.72-z)/.12)*ease((z+.88)/.15)
            s.mote(pos,rng.uniform(.0008,.004),R*fade*(1+.46*sin(i+t*9)))
            s.line([pos,pos+V(.001,0,v*.026)],.00062,R*fade)
        s.light(o+V(.1,-.22,0),R,1.7*(1-ease(frame/72)))
        return s
    yaw = s.yaw(o)
    right = V(cos(yaw),sin(yaw),0)
    for i in range(6):
        s.mat('facet'+str(i),mix(R,V(1,.27,.08),i/18),(.25+i*.48)*exp(-max(0,t)*3.5),.13,.68)
    fist = np.array(params.get('fist',o))
    for i in range(params.get('count',96)):
        a,b = rng.choice([(a,b) for path in PATH['4'] for a,b in zip(path,path[1:])])
        x,z = mix(np.array(a),np.array(b),rng.random())
        start = o+params.get('height',.55)*(x*right+V(0,0,z))
        vel = V(rng.gauss(0,1.05),rng.gauss(-.24,.84),rng.uniform(-.9,2.5))
        age = max(0,t-rng.uniform(0,.042))
        size = rng.uniform(.008,.041)
        rot = V(*(rng.random()*360 for _ in range(3)))+age*V(*(rng.uniform(-940,940) for _ in range(3)))
        pos = mix(start,fist,ease((frame+5)/5))+vel*age+V(0,0,-4.905*age**2)
        if pos[2]<0:
            continue
        hot = exp(-age*3.7)
        if size>.025 or vel[1]<-.64:
            verts = [(-.63*size,0),(.27*size,-.24*size),(.48*size,.085*size),(.19*size,.2*size)]
            s.obj('extrude2d(['+','.join(map(vec,verts))+f'],0,{size*.085:.7f}) | rot{vec(rot)} | move{vec(pos)}','facet'+str(i%6))
        else:
            s.line([pos,pos+V(cos(rot[0]*pi/180),0,sin(rot[0]*pi/180))*size],size*.09,R*hot*1.9)
        s.mote(pos,size*.32,R*hot*.19)
    s.light(fist,R,4+17*exp(-abs(frame)*.64) if frame<0 else 21*exp(-t*6))
    s.mote(fist,.058,R*exp(-abs(frame)*.55))
    return s
