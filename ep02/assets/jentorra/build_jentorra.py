"""Jentorra's crown, markings and leather armour."""
import sys
from pathlib import Path
here=Path(__file__).resolve().parent
sys.path.insert(0,str(here.parent/'human'))
from rebels import *

def crown(mat,loft,line,section,depth,rng,patch):
    hairstyle(mat,loft,line,section,depth,rng,patch,tied=True)
    mat('paint',(.72,.50,.16),.71,',metallic=0.6')
    mat('crown',(.44,.25,.105),.73,',metallic=0.55')
    mat('blade',(.082,.047,.029),.82)
    def mark(name,rows,parent='head'):
        patch(name,[[(x,-depth(x,z)-.34,z) for x in xs] for z,xs in rows],'paint',parent,.3)
    mark('chinstripe',[(z,[-1.5,0,1.5]) for z in range(83,106)],'jaw')
    mark('diamond',[(204+v,[-r,0,r]) for v,r in [(-6,.12),(0,4),(6,.12)]])
    for s,h in SIDES:
        for j in range(3):
            mark('cheek'+h+str(j),
                 [(151-j*4+t,[s*(34+i+j) for i in range(16)]) for t in (0,2)])
    for i in range(5):
        line('coil'+str(i),[(30*cos(t*pi/24),92+i*6,222+32*sin(t*pi/24)) for t in range(49)],11,'umber'+str(i))
    def band(t,z):
        a,f,b=section(z)
        x=a*sin(t)
        return x+7*sin(t),-depth(x,z)-7*cos(t),z
    ts=[i*.025 for i in range(-62,63)]
    patch('diadem',[[band(t,z) for t in ts] for z in (230,236,242)],'crown',th=3)
    for j in range(7):
        t=(j-3)*.305
        x,y,z=band(t,238)
        length=85-40*abs(j-3)/3
        rows=[]
        for u,r in [(0,5),(.25,8),(.72,7),(.93,4),(1,1.9)]:
            rows.append([(x+q*r*cos(t)+u*14*sin(t),y+q*r*sin(t)+u*length*.466,z+u*length) for q in (-1,0,1)])
        patch('plume'+str(j),rows,'blade',th=2.2)
        line('border'+str(j),[row[0] for row in rows]+[row[-1] for row in reversed(rows)],1.25,'crown')

portrait=dict(prefix='jt',hair_style=crown,face_width=.137,jaw_width=.101,chin=1.08,
    cheek_fullness=.95,nose_length=1.05,nose_width=1.04,lip_fullness=.9,eye_size=1.,
    eye_tilt=2.6,brow_thickness=1.1,skin_colour=(.50,.33,.235),iris_colour=(.14,.085,.035),
    freckles=0,age_lines=.7,lip_colour=(.20,.055,.075),smile_bias=1)
materials=wardrobe(dict(fabric=((.12,.075,.05),.83),armor=(portrait['skin_colour'],.7),
    hide=((.20,.115,.065),.79),copper=((.33,.19,.10),.75),edge=((.43,.28,.138),.72),
    teal=((.05,.20,.21),.8),trousers=((.058,.045,.04),.85),rubber=((.066,.036,.022),.84)),.3)

def suit(b):
    panel,strip,roundel=tailoring(b,'edge')
    skirt(b,True)
    panel('wrap','torso',[(987,-1,.1),(1200,-.08,.8),(1360,.4,1.28)],'fabric',3)
    for j in range(5):
        z=982+j*65
        panel('lamella'+str(j),'torso',[(z,-3.13,3.13),(z+80,-3.13,3.13)],'hide',6+j*2,4,64)
        strip('scuff'+str(j),'torso',[(a,z+3) for a in range(-3,4)],1.7,8+j*2)
    panel('bib','torso',[(1150,-.42,.42),(1296,-.72,.72)],'copper',18)
    for s,h in SIDES:
        for j in range(13):
            z=1152+8*j
            strip('weave'+h+str(j),'torso',[(s*(-.4-.016*j),z),(0,z+39)],1.55,20)
        arm='arm_'+h
        panel('guard'+h,arm,[(785,-3.13,3.13),(978,-3.13,3.13)],'hide',5,4,36)
        for j,z in enumerate((790,969)):
            strip('cuff'+h+str(j),arm,[(a,z) for a in range(-3,4)],4,8)
        for j,z in enumerate((116,308,397)):
            panel('strap'+h+str(j),'boot_'+h,[(z,-3.13,3.13),(z+21,-3.13,3.13)],'rubber',4,4,36)
        b.surface('pouch'+h,[(z,s*116,-91,w,d) for z,w,d in [(888,29,15),(900,40,25),(974,40,25),(983,36,23)]],'hide','pelvis')
        b.line('flap_seam'+h,[(s*149,-109,958),(s*116,-118,940),(s*83,-109,958)],2,'edge','pelvis')
        b.ball('snap'+h,(s*116,-118,940),(5,3,5),'edge','pelvis')
    for j in range(3):
        z=1195+43*j
        panel('pauldron'+str(j),'arm_l',[(z,-3.12,3.12),(z+64,-3.12,3.12)],'hide',7+5*j,5,36)
        strip('rim'+str(j),'arm_l',[(a,z+4) for a in range(-3,4)],2,10+5*j)
    panel('sash','torso',[(958,-1.18,-.7),(1160,-.18,.22),(1310,.49,.96),(1345,.84,1.48)],'teal',25,1.5)
    panel('belt','skirt',[(926,-3.13,3.13),(986,-3.13,3.13)],'rubber',13,5,64)
    roundel('buckle',0,-122,958,28,'pelvis')

def body_text():
    return clothed(dict(prefix='jt',height=1.74,shoulder_width=.345,waist=.262,hip=.335,
                        limb_thickness=1.08,materials=materials,suit=suit))

if __name__=='__main__':
    previews(here,'jentorra','jt',join(body_text(),build_head(portrait),1.364*1.74/1.68,'jt'),
             build_head(dict(portrait,controls=dict(smile=.25,brow_worry=.15))),.205,28)
