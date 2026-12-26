"""Run python3 -B ep02/assets/cassie/build_suit.py from the project root."""
import re
from math import sin,cos,pi
from build_head import params as portrait, here
from human_head import build_head,num,curve
from human_body import build_body,SIDES,tailoring

wear=',weathering=0.14,weather_color=(0.22,0.18,0.15),weather_roughness=0.92,weather_scale=33'
materials={
    'fabric':'color=(0.022,0.022,0.028),roughness=0.72,noise_scale=460,noise_color=0.14',
    'purple':'color=(0.20,0.06,0.32),roughness=0.48,noise_scale=300,noise_color=0.045',
    'silver':'color=(0.62,0.64,0.68),roughness=0.34,metallic=0.85,noise_scale=175,noise_roughness=0.14'+wear,
    'wine':'color=(0.33,0.025,0.035),roughness=0.45',
    'armor':'color=(0.036,0.037,0.049),roughness=0.46'+wear,
    'rubber':'color=(0.012,0.013,0.018),roughness=0.77'}

def suit(b):
    panel,strip,roundel=tailoring(b)
    torso='torso'
    bind=b.surfaces[torso][1]
    roundel('reactor',0,-114,1245,31,bind)
    panel('collar',torso,[(1363,.25,2*pi-.25),(1385,.34,2*pi-.34),(1395,.38,2*pi-.38)],'armor',5,4,44)
    panel('belt',torso,[(942,-3.13,3.13),(964,-3.13,3.13),(987,-3.13,3.13)],'armor',6,5,56)
    b.part('buckle','box(0.062,0.012,0.036) | move(0,-0.107,0.965)','silver',bind)
    for s,h in SIDES:
        arm,leg='arm_'+h,'leg_'+h
        def plate(name,base,rows,*args,**kw):
            panel(name+'_'+h,base,[(z,s*l,s*r) for z,l,r in rows],*args,**kw)
        def trim(name,base,keys,*args):
            strip(name+'_'+h,base,[(s*a,z) for a,z in keys],*args)
        plate('breast',torso,[(1120,.81,1.05),(1188,.27,1.31),(1245,.20,1.45),
            (1297,.014,1.43),(1334,.25,1.37),(1360,.69,1.12)],ribs=True)
        plate('back',torso,[(1060,2.18,2.32),(1190,1.78,3.03),(1300,1.72,3.12),(1350,2.03,2.72)],ribs=True)
        plate('flank',torso,[(992,.74,1.09),(1094,.58,1.35),(1156,1.19,1.4)],'armor')
        trim('yoke',torso,[(.17,1262),(.61,1305),(1.07,1325),(1.44,1328)])
        trim('rail',torso,[(.14,1223),(.32,1182),(.78,1121),(.61,1067),(.71,987)])
        plate('cap',arm,[(1238,1.23,1.96),(1260,.08,2.98),(1305,-.56,3.55),(1345,.24,2.86)],ribs=True)
        plate('wedge',arm,[(1253,.03,.53),(1293,-.36,.12),(1312,-.39,-.15)],'wine',9)
        plate('sleeve',arm,[(1061,1.36,1.87),(1120,.26,2.64),(1215,.09,2.94),(1232,.67,2.34)],ribs=True)
        plate('elbow',arm,[(1003,2.37,3.92),(1030,1.96,4.32),(1057,2.4,3.89)],'armor')
        trim('elbow_edge',arm,[(2,1034),(2.36,1056),(3.91,1056),(4.28,1034)])
        plate('guard',arm,[(816,-.52,3.48),(895,-.61,3.72),(926,.64,2.34)],'silver',4,4,22)
        trim('guard_rib',arm,[(1.38,821),(1.38,920)],2.3,6)
        plate('mitt','palm_'+h,[(691,.81,2.35),(728,.46,2.64),(762,.76,2.38)],'purple',3)
        plate('thigh',leg,[(525,1.09,1.53),(609,.36,2.12),(757,.19,2.35),(817,.71,2.12)],ribs=True)
        plate('knee',leg,[(431,-.48,.48),(464,-1,1),(506,-.7,.7),(518,-.21,.21)],'armor',5,4)
        trim('knee_edge',leg,[(-.96,470),(-.68,506),(-.21,518),(.21,518),(.68,506),(.96,470)])
        boot='boot_'+h
        at,bones=b.surfaces[leg]
        path=[]
        for i in range(31):
            u=i/30
            x,y,z=at(905-83*u,s*(1.45-2.55*u),.6)
            tx,ty,_=b.surfaces[torso][0](z,pi/2)
            depth=-b.surfaces[torso][0](z,0)[1]
            path.append((x,min(y,-depth*max(0,1-(x/tx)**2)**.5-.4),z))
        b.line('seam_'+h,path,.8,'armor',bones)
        for z in (150,215):
            plate('strap'+str(z),boot,[(z-6,-3.10,3.10),(z+6,-3.10,3.10)],'armor',5,3,36)
            pos=b.surfaces[boot][0](z,s*pi/2,7)
            b.part('clasp'+str(z)+h,f'box{b.point((5,20,13))} | move{b.point(pos)}','silver','shin_'+h)
        plate('greave',boot,[(118,-.32,.32),(304,-.88,.88),(403,-.85,.85),(423,-.33,.33)],'armor')
        trim('toe',boot,[(-1.25,31),(0,36),(1.25,31)],2.5,2)
        plate('insert',torso,[(951,.255,.36),(979,.255,.36)],'wine',11)
        for j,a in enumerate((.55,.86,1.19)):
            x,y,z=b.surfaces[torso][0](964,s*a,12)
            roundel('disc'+str(j)+h,x,y,z,17,bind)

params=dict(prefix='cs',height=1.68,shoulder_width=.32,waist=.242,hip=.324,
            limb_thickness=1,materials=materials,suit=suit)

def join(body,head,neck_height=1.364,prefix='cs'):
    # Translate model coordinates only. Sphere scale and material tuples stay local.
    def shift(m):
        return m[1]+num(float(m[2])+neck_height)+m[3]
    result=[body]
    for line in head.splitlines():
        if line.startswith('units'): continue
        if line.startswith('bone') or ' = ' in line:
            if ' = loft(' in line:
                line=re.sub(r'(\()([-\d.]+)(,\[)',shift,line)
            else:
                line=re.sub(r'((?:move|at=|to=)?\([-\d.]+,[-\d.]+,)([-\d.]+)(\))',lambda m:m[0] if line[max(0,m.start()-5):m.start()]=='scale' else shift(m),line)
            if line.startswith(f'bone(name="{prefix}_b_neck"'):
                line=line[:-1]+f',parent="{prefix}_b_chest")'
        result.append(line+'\n')
    return ''.join(result)

run=dict(spine=(-12,0,0),neck=(12,0,0),thigh_r=(-48,0,0),shin_r=(70,0,0),
    thigh_l=(22,0,0),shin_l=(28,0,0),upperarm_l=(-38,0,0),forearm_l=(-62,0,0),
    upperarm_r=(34,0,0),forearm_r=(-80,0,0))
kneel=dict(spine=(-8,0,0))
for s,h in SIDES:
    for n,rot in [('thigh',(-5,0,0)),('shin',(115,0,0)),('foot',(-20,0,0)),
                  ('upperarm',(-62,-12*s,0)),('forearm',(-24,40*s,0))]:
        kneel[n+'_'+h]=rot

def keys(pose):
    return ('key(node="cs_b_pelvis",t=0,pos=(0,0,-0.417))\n' if pose is kneel else '')+''.join(
        f'key(node="cs_b_{name}",t=0,rot={rot})\n' for name,rot in pose.items())

light="""post(exposure=1,tonemap="aces",bloom=0,vignette=0,grain=0,ao=0.25,ao_radius=0.025)
cs_m_bg = box(16,0.01,8,at=(0,2,1)) | mat("grey",color=(0.05,0.05,0.05),emissive=(0.16,0.16,0.16),emissive_strength=1)
area_light("key",at=(-1.4,-2.1,2.55),target=(0,0,1),color=(1,0.91,0.84),intensity=27,radius=1,spread=105)
area_light("fill",at=(1.5,-1.8,1.15),target=(0,0,0.9),color=(0.76,0.85,1),intensity=19,radius=1,spread=110)
area_light("rim",at=(0.8,0.85,2),target=(0,0,1),color=(0.55,0.76,1),intensity=6,radius=0.6,spread=100)
"""
if __name__=='__main__':
    body=build_body(params)
    (here/'cassie_body.sculta').write_text(body)
    asset=join(body,build_head(portrait))
    names=re.findall(r'^(?:bone\(name="|mat_def\(")?(cs_\w+)',asset,re.M)
    assert len(names)==len(set(names))
    (here/'cassie.sculta').write_text(asset)
    for n,pose,eye,target,fov in [('body',{},(-1.38,-3.55,1.03),(0,0,.84),27),
        ('run',run,(2.02,-3.36,1.08),(0,-.03,.91),27),
        ('kneel',kneel,(-1.57,-3.36,1.06),(0,-.12,.63),26)]:
        (here/f'preview_{n}.sculta').write_text('include "cassie.sculta"\n'+light+keys(pose)+
            f'camera(eye={eye},target={target},fov={fov})\n')
