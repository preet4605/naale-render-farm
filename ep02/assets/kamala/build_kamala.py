"""Build the Episode 2 Kamala cast asset and still scenes."""
import sys
from pathlib import Path
from math import sin,cos,pi
here=Path(__file__).resolve().parent
sys.path.insert(0,str(here.parent/'cassie'))
from build_suit import join,light,keys
from build_head import hairstyle,light as closeup
from human_body import build_body,tailoring,SIDES
from human_head import build_head
from human_head import curve,num
from math import asin

def waves(*args):
    hairstyle(*args,full=True)

portrait=dict(prefix='km',hair_style=waves,face_width=.137,jaw_width=.092,chin=.95,
    cheek_fullness=1.55,nose_length=.98,nose_width=1.05,lip_fullness=.85,eye_size=1.16,
    eye_tilt=1.,brow_thickness=1.25,skin_colour=(.60,.40,.29),iris_colour=(.115,.060,.028),freckles=0)
cloth=',roughness=0.75,noise_scale=460,noise_color=0.14'
dust=',weathering=0.18,weather_color=(0.42,0.36,0.30),weather_roughness=0.92,weather_scale=33'
blue='color=(0.035,0.095,0.27)'+cloth
red='color=(0.50,0.035,0.045)'+cloth
tunic='color=(0.05,0.14,0.36)'+cloth
materials=dict(fabric=blue,armor='color=(0.60,0.40,0.29),roughness=0.58',rubber=red+dust,
    red=red,boot=red+dust,tunic=tunic,hem=tunic+dust,knee=blue+dust,
    gold='color=(0.75,0.50,0.14),metallic=0.75,roughness=0.35',
    bronze='color=(0.58,0.33,0.10),metallic=0.85,roughness=0.32',
    glow='color=(0.55,0.25,1),emissive=(0.55,0.25,1),emissive_strength=1.5')

def suit(b):
    def sheet(name,rows,mat,bones,th=2):
        data=','.join('['+','.join(map(b.point,row))+']' for row in rows)
        b.part(name,'sheet(['+data+'],t='+num(th*b.scale)+') | smooth(angle=65)',mat,bones)
    def band(name,at,zs,left,right,mat,bones,d=0,n=32,edges=False,th=2):
        rows=[]
        for z in zs:
            l,r=left(z),right(z)
            rows.append([at(z,l+(r-l)*i/n,d) for i in range(n+1)])
        sheet(name,rows,mat,bones,th)
        if mat=='red':
            paths=[row if edges else row[:-1]+[row[0]] for row in (rows[0],rows[-1])]
            if edges: paths.extend([[row[i] for row in rows] for i in (0,-1)])
            for i,path in enumerate(paths):
                b.line(name+'_trim'+str(i),path,1.8,'gold',bones)
    def ring(name,base,z,end,mat,d,th=2):
        at,bones=b.surfaces[base]
        band(name,at,[z,(z+end)/2,end],lambda z:-3.138,lambda z:3.138,mat,bones,d,40,th=th)
    torso,bones=b.surfaces['torso']
    ring('collar','torso',1345,1395,'fabric',3)
    def outer(z,a,d=0):
        if z>=980: return torso(z,a,d+7)
        w,h=curve([(640,200,110),(800,175,108),(905,165,104),(980,148,99)],z)
        flat=max(0,min(1,(980-z)/100))
        return (w+d)*sin(a),-(h+d)*cos(a)*(1+flat*sin(a)**2*.57),z
    skirt='pelvis thigh_l thigh_r'
    def gap(z): return max(0,800-z)*.0006
    for j in range(2):
        for lo,hi,mat in [(640,690,'hem'),(690,980,'tunic'),(980,1345,'tunic')]:
            band(f'layer{j}_{lo}',outer,[*range(lo,hi,16),hi],lambda z:j*pi-pi/2+gap(z),
                lambda z:j*pi+pi/2-gap(z),mat,skirt if hi<=980 else bones,n=24)
    band('yoke',outer,[*range(1260,1345,10),1345],lambda z:-3.139,lambda z:3.139,'red',bones,2,64)
    for s,h in SIDES:
        arm='arm_'+h
        leg='leg_'+h
        band('flank_'+h,outer,list(range(800,1261,10)),lambda z:s*pi/2-.38,
            lambda z:s*pi/2+.38,'red',bones,2,12,True)
        ring('cuff_'+h,arm,786,862,'red',2)
        ring('shoulder_'+h,arm,1260,1330,'red',2)
        ring('dust_'+h,leg,417,520,'knee',1)
        at,bind=b.surfaces[leg]
        band('stripe_'+h,at,list(range(173,874,10)),lambda z:s*pi/2-.19,
            lambda z:s*pi/2+.19,'red',bind,2,8,True)
        # Reuse the shared boot profile only through its ankle.
        name='boot_'+h
        key=b.prefix+'m_'+name
        i=next(i for i,v in enumerate(b.lines) if v.startswith(key+' = '))
        del b.lines[i:i+2]
        b.names.remove(key)
        offset=.305*500*1.68/1.62-162
        b.surface(name,[(z,s*(x+offset),y,w*.97,d*.97) for z,x,y,w,d in
            [(17,104,-53,44,112),(37,104,-53,45,113),(52,104,-51,44,107),
             (66,104,-32,41,86),(88,104,-7,41,59),(113,103,3,38,43),(173,101,5,39,44)]],
             'boot','shin_'+h+' foot_'+h,[84])
        ring('bootedge_'+h,name,169,173,'gold',1)
    # Five corners tracing the folded flash across the chest.
    rows=[]
    for z in range(1070,1261,5):
        l,r=((-42+36*(z-1070)/85,-41+62*(z-1070)/85) if z<=1155 else (-37+45*(z-1155)/105,21+22*(z-1155)/105))
        w=outer(z,pi/2)[0]
        rows.append([outer(z,asin((l+(r-l)*i/8)/w),3) for i in range(9)])
    sheet('flash',rows,'gold','chest spine')
    for j,r in enumerate((26,20)):
        path=[(89*sin(t),-79*cos(t),1362+j*31+9*sin(t+j)-12*cos(t)) for t in (i*pi/32 for i in range(65))]
        b.line('scarf'+str(j),path,r,'red','chest')
        b.line('scarf_edge'+str(j),[(x,y,z+(1 if j else -1)*(r-1)) for x,y,z in path],1.8,'gold','chest')
    tail=[[(32+32*sin(i/7)+q*34,90+36*min(1,i/6)+8*sin(i/3)+4*q*q,1370-i*10) for q in (-1,0,1)] for i in range(39)]
    sheet('scarf_end',tail,'red','chest',6)
    for j in (0,2): b.line('border'+str(j),[row[j] for row in tail],1.8,'gold','chest')
    b.line('fringe',tail[-1],1.8,'gold','chest')
    at,_=b.surfaces['arm_l']
    def bracelet(name,z,end,d,th,mat):
        band(name,at,[z,end],lambda z:-3.11,lambda z:3.11,mat,'forearm_l',d,48,th=th)
    bracelet('bangle',798,834,6.5,5,'bronze')
    for i in range(8):
        z=799+i*4.5
        bracelet('groove'+str(i),z,z+3.4,9.4,1.2,'bronze')
    bracelet('bangle_glow',815,817,10.6,1,'glow')

def body_text():
    return build_body(dict(prefix='km',height=1.62,shoulder_width=.305,waist=.250,hip=.305,
        limb_thickness=.97,materials=materials,suit=suit))

palms=dict(upperarm_l=(-48,-10,0),forearm_l=(-52,0,0),upperarm_r=(-48,10,0),
    forearm_r=(-52,0,0),head=(6,0,0))
for s,h in SIDES:
    palms['hand_'+h]=(0,s*35,s*90)
    for i,n in enumerate(('index','middle','ring','little')):
        palms[n+'_'+h]=((i-1.5)*4,0,0)
fear=dict(jaw_open=.28,mouth_round=.15,brow_worry=.75,brow_up=.4,sad=.3)
if __name__=='__main__':
    (here/'kamala.sculta').write_text(join(body_text(),build_head(portrait),1.364*1.62/1.68,'km'))
    for name,pose in [('body',{}),('palms',palms)]:
        (here/f'preview_{name}.sculta').write_text('include "kamala.sculta"\n'+
            (light+keys(pose)).replace('cs_','km_')+'camera(eye=(0,-3.8,1.03),target=(0,0,0.82),fov=27)\n')
    (here/'preview_face.sculta').write_text(build_head(dict(portrait,controls=fear))+closeup.replace('cs_','km_')+
        'key(node="km_b_head",t=0,rot=(0,8,20))\ncamera(eye=(0,-0.77,0.17),target=(0.015,0,0.165),fov=26)\n')
