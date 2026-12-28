"""Generate Hope's neutral, rigged Sculta model."""
from pathlib import Path
from math import pi, sin
import sys
from functools import lru_cache
from importlib.util import spec_from_file_location, module_from_spec

here = Path(__file__).resolve().parent
root = here.parents[2]
spec = spec_from_file_location('hope_head', here.parent/'human/human_head.py')
head = module_from_spec(spec)
spec.loader.exec_module(head)
paths = sys.path[:]
sys.path[:0] = [str(root/'ep02/assets/human'), str(root/'ep02/assets/cassie')]
from human_body import build_body, SIDES, tailoring
from build_suit import join, materials, params, light
from build_head import hairstyle
sys.path[:] = paths
PREFIX = 'hp'
neck = 1.364*1.70/1.68
palette = dict(materials,
    gold='color=(0.95,0.56,0.026),roughness=0.41,metallic=0.32,noise_scale=390,noise_color=0.09',
    blue='color=(0.048,0.26,0.57),metallic=0.42,roughness=0.33',
    blade='color=(0.23,0.32,0.37),roughness=0.29,metallic=0.65',
    led='color=(0.86,0.018,0.01),emissive=(1,0.01,0.005),emissive_strength=2')

def wings(b,s,h):
    b.ball('hinge_'+h,(s*54,100,1280),(32,20,34),'armor','chest')
    for k,(end,tip,width) in enumerate([(819,166,33),(933,53,24)]):
        name=f'blade_{h}{k}'
        rows=[]
        for t,w in [(0,.18),(.13,.67),(.51,1),(.84,.74),(.97,.35),(1,.09)]:
            x=54+(tip-54)*t
            z=1280+(end-1280)*t
            rows.append([(s*(x+u*width*w),119+25*t+12*k+3*w*(1-u*u),z+u*w*11)
                         for u in (-1,-.45,0,.45,1)])
        grid=','.join('['+','.join(map(b.point,row))+']' for row in rows)
        b.part(name,'sheet(['+grid+'],t=0.003)','blade','chest')
        for i in (0,2,4):
            b.line(name+'rail'+str(i),[row[i] for row in rows],3 if i==4 else 2,
                   'gold' if i==4 else 'silver','chest')

def suit(b):
    panel,strip,boss=tailoring(b)
    torso='torso'
    panel('collar',torso,[(1350,-3.13,3.13),(1395,-3.13,3.13)],'armor',6,4,48)
    boss('boss',0,-115,1253,22,'chest')
    b.ball('pin',(0,-123,1253),(8,3,8),'gold','chest')
    for s,h in SIDES:
        arm,leg,boot='arm_'+h,'leg_'+h,'boot_'+h
        def plate(name,base,rows,mat='gold',lift=4,ribs=False):
            panel(name+'_'+h,base,[(z,s*l,s*r) for z,l,r in rows],mat,lift,1 if name=='v' else 3,10 if name=='v' else 18,ribs)
        def trim(name,base,path,mat='blue',r=1.6,d=7):
            strip(name+'_'+h,base,[(s*a,z) for a,z in path],r,d,mat)
        wings(b,s,h)
        plate('chest',torso,[(1130,.39,.62),(1165,.16,1.08),(1235,.065,1.36),
              (1280,.34,1.42),(1324,1.04,1.3)],ribs=True)
        plate('v',torso,[(1228,.1,.19),(1258,.11,.56),(1318,.87,1.42),(1334,1.17,1.34)],'armor',8)
        trim('v_edge',torso,[(.14,1236),(.73,1281),(1.28,1321)],'blue',2,10)
        plate('flank',torso,[(942,1.24,1.64),(986,.65,1.89),(1055,.72,1.6),(1128,1.11,1.34)])
        trim('rail',torso,[(.69,950),(.59,1030),(.88,1110),(1.25,1169),(1.44,1248)])
        for j in range(3):
            z=978+52*j
            trim('chevron'+str(j),torso,[(.02,z),(.31,z+25),(.42,z+49)],'gold',5,4)
        plate('cap',arm,[(1246,.98,2.17),(1268,.05,3.1),(1310,-.52,3.61),(1346,.28,2.86)],ribs=True)
        trim('cuff',arm,[(-.4,1236),(1.6,1228),(3.45,1236)],'gold',3,2)
        trim('sleeve',arm,[(.27,1250),(.57,1185),(.82,1090),(.25,982)],'blue',1.8,2)
        plate('guard',arm,[(797,-.58,3.55),(925,-.69,3.72),(985,.41,2.52)],'silver',5,True)
        plate('inset',arm,[(837,.12,.78),(898,.01,.89),(922,.27,.56)],'armor',9)
        b.ball('signal_'+h,b.surfaces[arm][0](877,s*.43,13),(9,7,17),'led','forearm_'+h)
        plate('glove','palm_'+h,[(700,.35,2.64),(713,.35,2.64)],'gold')
        plate('thigh',leg,[(656,1.34,1.49),(773,.89,1.83),(850,.63,1.91),(880,1.2,1.6)])
        trim('hip',leg,[(.12,821),(.85,780),(1.73,732),(2.47,729)],'gold',3,6)
        trim('quad',leg,[(.45,500),(.73,615),(1.21,700),(.81,784)],'blue',1.7,2)
        plate('knee',leg,[(431,-.48,.48),(464,-1,1),(506,-.7,.7),(518,-.21,.21)],'armor')
        plate('shin',boot,[(105,-.18,.18),(356,-.8,.8),(420,-.39,.39)],'armor',4,True)
        trim('stripe',boot,[(-1.5,404),(0,366),(1.54,404)],'gold',5,6)
        trim('boot_edge',boot,[(.35,88),(.58,213),(.88,365)],'blue',1.6,4)

def bob(mat,loft,line,section,depth,rng,patch):
    def cut(name,rings,material):
        if name.startswith('wave_'):
            j=int(name[6:])
            hem=78+8*sin(j*.55)+rng.uniform(-3,3)
            rings=[(z,row) for z,row in rings if z>=hem]
            row=rings[0][1]
            rings.insert(0,(hem-5,[(x*.94,y+3) for x,y in row]))
        loft(name,rings,material)
    hairstyle(mat,cut,line,section,depth,rng,patch,full=True)
    for i in range(4):
        line('loose'+str(i),[(68+2*i+8*sin(pi*t/20),-54+i*3-12*sin(t*.22),227-t*(6+i*.37))
                             for t in range(21)],.62,'umber4')

@lru_cache(None)
def body():
    return build_body(dict(params,prefix=PREFIX,height=1.70,shoulder_width=.334,
                           waist=.25,hip=.332,materials=palette,suit=suit))

def build(controls):
    face={k:v for k,v in controls.items() if k in head.CONTROLS}
    for side in 'lr':
        key='blink_'+side
        face[key]=.12+.88*face.get(key,0)
    portrait=head.build_head(dict(prefix=PREFIX,head_height=.24,face_width=.145,
        jaw_width=.102,eye_tilt=.45,eye_size=1.03,iris_colour=(.12,.075,.038),
        nose_length=1.045,cheek_fullness=1.16,brow_thickness=.86,age_lines=.68,
        lip_colour=(.49,.22,.19),lip_fullness=.95,smile_bias=.14,hair_style=bob,controls=face))
    return join(body(),portrait,neck,PREFIX)

if __name__=='__main__':
    (here/'hope.sculta').write_text(build({}))
