import sys
from pathlib import Path
from functools import lru_cache
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'veb'))
from forms import Model,sides,save,sin,cos,pi

@lru_cache(None)
def shell(p,k):
    a=Model(p,k)
    forge=p=='fg'
    a.mat('shell',(.56,.143,.037) if forge else (.128,.061,.039),.39,',clearcoat=0.34,noise_scale=38,noise_color=0.19,noise_roughness=0.13')
    a.mat('ridge',(.93,.346,.062) if forge else (.285,.142,.069),.36,',clearcoat=0.22')
    a.mat('joint',(.16,.055,.023) if forge else (.065,.032,.029),.51)
    a.mat('amber',(.37,.164,.049),.24)
    a.mat('glass',(.033,.015,.021),.12,',clearcoat=1')
    a.mat('spark',(.96,.82,.61),.23,',emissive=(1,0.8,0.6),emissive_strength=0.45')
    a.bone('pelvis',(0,0,1.42),(0,0,2.16))
    a.bone('abdomen',(0,.82,1.74),(0,3.37,1.86))
    a.ball('thorax',(0,0,1.78),(.83,1.26,.79),'shell','pelvis',q=48)
    a.ball('waist',(0,1.11,1.73),(.43,.68,.42),'joint','abdomen')
    a.ball('petiole',(0,1.25,1.84),(.45,.36,.44),'ridge','abdomen')
    a.ball('gaster',(0,2.46,1.83),(.984,1.34,.804),'shell','abdomen',q=56)
    a.part('seat','box'+a.vec((.66,.59,.085))+' | move'+a.vec((0,-.355,2.5575)),'joint','pelvis')
    for s,h in sides:
        a.line('welt'+h,[(s*.331,-.65,2.57),(s*.331,-.06,2.57)],.026,'ridge','pelvis')
        for j in range(3):
            n='leg'+str(j+1)+'_'+h
            hip=(s*.54,(j-1)*.64,1.53)
            bend=(s*(1.61+.21*(j==1)),(j-1)*1.42,1.98-.12*(j==0))
            toe=(s*(2.02+.37*(j==1)),(j-1)*2.05,.1)
            a.bone(n,hip,bend)
            a.bone(n+'2',bend,toe,n)
            for u,v,b,r in [(hip,bend,n,.14),(bend,toe,n+'2',.097)]:
                def lerp(t): return tuple(x+(y-x)*t for x,y in zip(u,v))
                a.line('shaft'+b,[u,v],r,'shell',b)
                a.line('plate'+b,[lerp(.13),lerp(.66)],r*1.23,'shell',b)
                for i,t in enumerate((.12,.65,.89)):
                    a.line('band'+b+str(i),[lerp(t),lerp(t+.024)],r*1.26,'ridge',b)
                a.ball('joint'+b,u,(r*1.46,)*3,'joint',b)
            x,y,z=toe
            a.ball('foot'+n,(x,y-.072,.1),(.136,.225,.1),'shell',n+'2')
            for i in (-1,1):
                a.line('claw'+n+str(i+1),[(x+i*.05,y-.17,.09),(x+i*.085,y-.31,.036)],.031,'ridge',n+'2')
    return 'units("m")\n'+a.text()

def insect(p,k,heat,awake):
    a=Model(p,k)
    forge=p=='fg'
    a.mat('fire',(.78,.235,.026) if forge else (.24,.12,.067),.35,f',emissive=(1,0.29,0.025),emissive_strength={heat*3}')
    for j,t in enumerate((-.54,-.19,.17,.49,.75)):
        w=(1-t*t)**.5
        a.line('seam'+str(j),[(.984*w*sin(i*pi/36),2.46+1.34*t,1.83+.804*w*cos(i*pi/36)) for i in range(73)],.031 if forge else .019,'fire','abdomen')
    z=1.1+.79*awake
    a.bone('neck',(0,-.86,1.86),(0,-1.49,z))
    a.bone('head',(0,-1.49,z),(0,-2.56,z),'neck')
    a.line('neck',[(0,-.86,1.86),(0,-1.65,z)],.493,'joint','neck')
    a.ball('head',(0,-1.99,z),(.933,.89,.81),'shell','head',q=52)
    a.ball('clypeus',(0,-2.79,z-.187),(.417,.174,.178),'ridge','head',(24,0,0))
    a.ball('lip',(0,-2.85,z-.315),(.273,.098,.074),'joint','head')
    for s,h in sides:
        m='mandible_'+h
        base=(s*.48,-2.54,z-.31)
        a.bone(m,base,(s*.15,-3.13,z-.53),'head')
        r=.196 if forge else .126
        a.ball('hinge'+h,base,(r*1.5,)*3,'joint',m)
        a.line('jaw'+h,[base,(s*.51,-2.84,z-.46),(s*.39,-3.04,z-.52)],r,'shell',m)
        a.line('fang'+h,[(s*.44,-2.98,z-.51),(s*.31,-3.1,z-.53),(s*.12,-3.15,z-.455)],r*.61,'fire',m)
        for name,x,y,dims,mat in [('socket',.653,-2.51,(.294,.207,.362),'ridge'),('iris',.694,-2.581,(.267,.208,.337),'amber'),('eye',.71,-2.618,(.25,.21,.311),'glass')]:
            a.ball(name+h,(s*x,y,z+.135),dims,mat,'head',(0,s*12,s*33),40)
        for i,(x,y,d,r) in enumerate([(.745,-2.814,.239,.046),(.823,-2.786,.156,.018)]):
            a.ball('glint'+h+str(i),(s*x,y,z+d),(r,)*3,'spark','head')
        b='antenna_'+h
        root=(s*.315,-2.487,z+.539)
        elbow=(s*.576,-2.16-.59*awake,z+.73+.476*awake)
        tip=(s*(.92+.44*awake),-1.31-1.59*awake,z+.47+1.06*awake)
        a.bone(b,root,elbow,'head')
        a.ball('socketA'+h,root,(.116,)*3,'ridge',b)
        a.line('stalk'+h,[root,elbow],.053,'shell',b)
        a.ball('elbow'+h,elbow,(.071,)*3,'ridge',b)
        a.line('whisker'+h,[elbow,tip],.042,'ridge',b)
        for i in range(1,9):
            pt=tuple(x+(y-x)*i/8 for x,y in zip(elbow,tip))
            a.ball('node'+h+str(i),pt,(.054,)*3,'shell',b,q=12)
    return shell(p,k)+a.text()
