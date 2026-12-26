"""Generate Kate's rig and three preview scenes."""
import sys
from pathlib import Path
from math import sin,cos,pi
here=Path(__file__).resolve().parent
sys.path.insert(0,str(here.parent/'cassie'))
from build_suit import join,light,keys
from build_head import hairstyle,light as closeup
from human_body import build_body,tailoring,SIDES
from human_head import build_head

def ponytail(mat,loft,line,section,depth,rng,patch):
    hairstyle(mat,loft,line,section,depth,rng,patch,True)
    for s,h in SIDES:
        for i in range(12):
            u=i/11
            path=[
                (74-34*u,-19,207+65*u),(76-32*u,12,201+81*u),
                (69-27*u,49,204+72*u),(48-17*u,77,218+40*u),
                (12,95,232+8*u)]
            x,y,z=path[0]
            path[0]=(section(z)[0]-6,y,z)
            length=sum((b-a)**2 for a,b in zip(path[0],path[1]))**.5
            path.insert(1,tuple(a+(b-a)*15/length for a,b in zip(path[0],path[1])))
            rows=[]
            for j,(x,y,z) in enumerate(path):
                r=4 if j else 1
                rows.append([(s*(x+r*cos(t*pi/6)),y,z+r*sin(t*pi/6)) for t in range(-3,4)])
            patch('pull'+h+str(i),rows,'umber'+str(i%5),th=.35)
    mat('tie',(.018,.014,.019),.78)
    line('tie',[(0,86,235),(0,106,235)],22,'tie')
    for j in range(14):
        t=j*pi/7
        rows=[]
        for z,y,spread,r in [(60+j%5*4,123,24,.65),(91,131,22,6),(143,139,19,9),
                             (192,137,16,9),(220,124,14,8),(235,102,10,6)]:
            rows.append((z,[(spread*cos(t)+r*cos(i*pi/5),y+spread*sin(t)+r*sin(i*pi/5)) for i in range(10)]))
        loft('tail'+str(j),rows,'umber'+str(j%5))

portrait=dict(prefix='kt',hair_style=ponytail,face_width=.136,jaw_width=.098,chin=1.06,
    cheek_fullness=1.15,nose_length=1.03,nose_width=.96,lip_fullness=.92*.85,eye_size=1.06,
    eye_tilt=2.2,brow_thickness=1.05,skin_colour=(.78,.565,.45),iris_colour=(.10,.17,.26),freckles=.15)
black='color=(0.03,0.03,0.035),roughness=0.75,noise_scale=460,noise_color=0.14'
dust=',weathering=0.22,weather_color=(0.42,0.36,0.30),weather_roughness=0.92,weather_scale=33'
materials=dict(fabric=black,armor=black,rubber=black,worn=black+dust,
    purple='color=(0.34,0.17,0.50),roughness=0.66',
    violet='color=(0.52,0.36,0.68),roughness=0.64',
    dark='color=(0.17,0.08,0.27),roughness=0.66',
    quilt='color=(0.60,0.52,0.68),roughness=0.73'+dust,
    bronze='color=(0.30,0.22,0.13),roughness=0.63,metallic=0.58')

def suit(b):
    panel,strip,roundel=tailoring(b,'bronze')
    def wrap(name,base,z,w,mat,d=3):
        panel(name,base,[(z,-3.10,3.10),(z+w, -3.10,3.10)],mat,d,2,48)
    wrap('top','torso',970,418,'purple')
    wrap('belt','torso',942,42,'fabric',4)
    roundel('buckle',0,-105,964,19,'pelvis')
    for s,h in SIDES:
        arm,leg='arm_'+h,'leg_'+h
        def plate(name,base,rows,mat,d):
            panel(name+h,base,[(z,s*l,s*r) for z,l,r in rows],mat,d,n=9 if name in ('dark','violet') else 14)
        plate('flank','torso',[(980,.83,2.25),(1120,.7,2.38),(1280,1.16,2)],'dark',6)
        for z,m in [(1110,'dark'),(1180,'violet')]:
            plate(m,'torso',[(z,0,.12),(z+45,0,.48),(z+105,.54,1.02),(z+135,.87,1.17)],m,7)
        wrap('sleeve'+h,arm,1027,309,'purple')
        plate('cap',arm,[(1238,.95,2.19),(1275,-.29,3.43),(1320,-.54,3.68),(1344,.26,2.88)],'quilt',7)
        for j in range(3):
            z=1268+23*j
            strip('rib'+h+str(j),arm,[(s*.16,z),(s*1.57,z+10),(s*2.98,z)],3,9,'quilt')
        plate('knee',leg,[(431,-.48,.48),(464,-1,1),(506,-.7,.7),(518,-.21,.21)],'worn',5)
        strip('edge'+h,leg,[(-.96,470),(-.68,506),(-.21,518),(.21,518),(.68,506),(.96,470)],2,7,'violet')
    panel('guard','arm_l',[(810,-2.5,.15),(924,-2.94,.6),(965,-2,.21)],'dark',4)
    for z in (828,921):
        wrap('strap'+str(z),'arm_l',z,14,'fabric',8)
    at,bones=b.surfaces['torso']
    for side in ('front','back'):
        rows=[]
        for i in range(41):
            z=965+10*i
            a=-1.16+2.32*i/40
            if side=='back': a=pi-a
            speed=sum((x-y)**2 for x,y in zip(at(z,a,13),at(z,a+.01,13)))**.5*100
            rows.append((z,a-16/speed,a+16/speed))
        panel('sling_'+side,'torso',rows,'fabric',13,3,5)
    b.line('shoulder_join',[at(1365,1.16,13),(119,0,1377),at(1365,pi-1.16,13)],16,'fabric','chest')
    # Local frame along the tilted quiver.
    def q(t,x=0,y=0):
        a=pi/10
        return (-29+t*sin(a)+x*cos(a),154+y,947+t*cos(a)-x*sin(a))
    b.line('quiver',[q(0),q(460)],45,'fabric','chest')
    for j in range(8):
        x,y=28*cos(j*pi/4),28*sin(j*pi/4)
        b.line('shaft'+str(j),[q(455,x,y),q(570,x,y)],2.8,'fabric','chest')
        for s,h in SIDES:
            b.line('fin'+h+str(j),[q(518,x,y),q(535,x+s*5,y),q(564,x+s*6,y)],3.4,'purple','chest')

params=dict(prefix='kt',height=1.70,shoulder_width=.325,waist=.248,hip=.322,
            limb_thickness=1.03,materials=materials,suit=suit)
def body_text():
    body=build_body(params)
    lines=body.splitlines()
    for i,line in enumerate(lines):
        name=line.partition(' = ')[0]
        if name.startswith(('kt_m_boot_', 'kt_m_sole_')):
            lines[i]=line.replace('kt_a_armor','kt_a_worn').replace('kt_a_rubber','kt_a_worn')
        if name.startswith(('kt_m_index','kt_m_middle')) and name.endswith('_r'):
            lines[i]=line.replace('kt_a_armor','kt_a_dark')
    return '\n'.join(lines)+'\n'

brace=dict(spine=(6,0,0),thigh_l=(-28,0,0),shin_l=(38,0,0),thigh_r=(14,0,0),
    shin_r=(16,0,0),upperarm_l=(-150,-14,0),forearm_l=(-28,0,0),
    upperarm_r=(-150,14,0),forearm_r=(-28,0,0),head=(-10,0,0))
if __name__=='__main__':
    (here/'kate.sculta').write_text(join(body_text(),build_head(portrait),1.364*1.70/1.68,'kt'))
    for name,pose,eye,z in [('body',{},(-1.38,-3.55,1.03),.84),('brace',brace,(-1.48,-4.42,1.12),1.0)]:
        (here/f'preview_{name}.sculta').write_text('include "kate.sculta"\n'+
            (light+keys(pose)).replace('cs_','kt_')+f'camera(eye={eye},target=(0,0,{z}),fov=27)\n')
    controls=dict(jaw_open=.3,brow_worry=.5,mouth_wide=.6)
    (here/'preview_face.sculta').write_text(build_head(dict(portrait,controls=controls))+closeup.replace('cs_','kt_')+
        'key(node="kt_b_head",t=0,rot=(0,8,20))\ncamera(eye=(0,-0.77,0.17),target=(0.015,0,0.165),fov=26)\n')
