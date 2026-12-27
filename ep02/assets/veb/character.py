import sys
from math import sqrt, exp
from pathlib import Path
from functools import lru_cache
sys.path.insert(0,str(Path(__file__).resolve().parent))
from forms import Model,sides,save,pi,sin,cos
PREFIX='vb'

@lru_cache(None)
def body():
    a=Model(PREFIX)
    for n,h,t,p in [('pelvis',.15,.44,None),('spine',.44,.76,'pelvis'),('chest',.76,1,'spine'),('head',1,1.48,'chest')]:
        a.bone(n,(0,0,h),(0,0,t),p)
    a.bone('jaw',(0,-.19,1.075),(0,-.28,.96),'head')
    a.mat('gel',(.86,.10,.20),.23,',clearcoat=0.48,translucency=0.52,transmission=0.16')
    a.mat('rose',(1,.18,.23),.26,',clearcoat=0.4')
    a.mat('lip',(.51,.032,.083),.26)
    a.mat('inside',(.082,.008,.032))
    a.mat('white',(1,.88,.69),.2)
    a.mat('iris',(.14,.042,.065),.12,',clearcoat=1')
    a.mat('spark',(1,.95,.84),.1,',emissive=(1,0.9,0.8),emissive_strength=0.8')
    rings=[]
    profile=[(0,.28),(.04,.39),(.15,.46),(.29,.48),(.49,.45),(.71,.37),(.89,.315),(1,.316),(1.16,.346),(1.3,.33),(1.4,.29),(1.49,.21),(1.535,.12),(1.55,.025)]
    # Cubic midpoints preserve the original profile and round the crown.
    profile.insert(-1,(1.547,.065))
    for k in (*range(27),28):
        i=k//2
        z,r=profile[i]
        if k%2:
            z,r=[(9*(a+b)-u-v)/16 for u,a,b,v in zip(
                profile[max(i-1,0)],profile[i],profile[i+1],profile[min(i+2,14)])]
        ring=[]
        for j in range(128):
            t=j*pi/64
            dr=sum(h*exp(-((z-height)/.083)**2+19*(cos(t-angle)-1))
                   for angle,height,h in [(-1.57,1.34,.014),(1.57,1.435,.018),(-1.73,1.485,.016)])
            ring.append((round((r+dr)*sin(t),6),round(-.88*(r+dr)*cos(t),6)))
        rings.append((round(z,7),ring))
    a.part('mantle',f'loft({rings}) | smooth(80)','gel','pelvis')
    a.lines[-1]='skin(part="vb_m_mantle",bones=["vb_b_pelvis","vb_b_spine","vb_b_chest","vb_b_head"],max_influences=2,skinning="dqs")'
    for i in range(9):
        t=i*pi*2/9
        a.ball('toe'+str(i),(.36*sin(t),-.32*cos(t),.115),(.144,.129,.115),'gel','pelvis')
    for s,h in sides:
        u,f='upperarm_'+h,'forearm_'+h
        a.bone(u,(s*.27,0,.83),(s*.465,-.055,.65),'chest')
        a.bone(f,(s*.465,-.055,.65),(s*.55,-.147,.52),u)
        a.ball(u,(s*.39,-.027,.736),(.106,.107,.202),'gel',u,(-12,-s*49,0))
        a.ball(f,(s*.514,-.109,.573),(.097,.11,.16),'gel',f,(-31,-s*26,0))
        a.bone('eye_'+h,(s*.131,-.25,1.244),(s*.131,-.37,1.244),'head')
        a.ball('orbit'+h,(s*.131,-.24,1.244),(.137,.098,.142),'rose','head')
        for i in range(4):
            a.ball('pearl'+h+str(i),(s*(.218+.016*i),-.216+.016*i,1.12-.025*(i%2)),(.012,.008,.009),'rose','head')
    return 'units("m")\n'+a.text()

def build(controls: dict) -> str:
    def c(n,d=0): return min(1,max(0,controls.get(n,d)))
    a=Model(PREFIX)
    glow=c('core',.6)
    a.mat('heart',(1,.56,.085),.32,f',emissive=(1,0.58,0.085),emissive_strength={glow*3.5}')
    a.mat('ember',(.74,.105,.018),.4,f',emissive=(1,0.155,0.018),emissive_strength={glow*1.15}')
    a.ball('halo',(0,-.325,.77),(.151,.026,.176),'ember','chest',(18,0,0),q=56)
    a.ball('core',(0,-.336,.77),(.122,.035,.143),'heart','chest',(18,0,0),q=56)
    for s,h in sides:
        x=s*.131
        k=1-c('blink_'+h)
        a.ball('eye'+h,(x,-.29,1.244),(.115,.08,.005+.111*k),'white','head',q=48)
        if k>.04:
            x+=.039*(c('look_right')-c('look_left'))-.012*s
            b='eye_'+h
            a.ball('iris'+h,(x,-.358,1.244),(.065,.024,.076*k),'iris',b,q=40)
            a.ball('pupil'+h,(x,-.373,1.244),(.044,.012,.056*k),'inside',b)
            for i,r in enumerate((.017,.007)):
                a.ball('glint'+h+str(i),(x-.018+.036*i,-.385,1.244+(.026-.047*i)*k),(r,.004,r*k),'spark',b)
        a.line('brow'+h,[(s*(.055+.016*i),-.241+.004*i,1.39+.046*c('brow_up')+.021*sin(i*pi/10)-.024*i/10) for i in range(11)],.013,'lip','head')
    w=.177+.056*c('mouth_wide')-.09*c('mouth_round')
    r=.016+.075*c('jaw_open')+.025*c('mouth_round')
    z=1.047-r*.64
    # Curved cross sections follow the cheeks and lift the corners.
    def point(t,v):
        return (w*t,-.31+.088*(t*w/.23)**2,z+.048*c('smile')*t*t+v*r)
    sections=[]
    for i in range(49):
        t=-cos(i*pi/48)
        x,y,h=point(t,0)
        sections.append((round(x,6),[(round(-h+r*max(.02,sin(i*pi/48))*cos(j*pi/10),6),round(y+.012+.018*sin(j*pi/10),6)) for j in range(20)]))
    a.part('oral',f'loft({sections}) | rot(0,90,0) | smooth(80)','inside','head')
    # Even lateral spacing keeps the lip miters apart at the corners.
    for s,h in sides:
        lip=[]
        for i in range(33):
            t=1-i/16
            v=(sqrt(1-t*t+.04)-.2)/(sqrt(1.04)-.2)
            lip.append(point(t,s*v))
        a.line('lip'+h,lip,.015,'lip','jaw' if s<0 else 'head')
    if r>.04:
        a.ball('tongue',(0,-.321,z-.57*r),(.54*w,.009,.24*r),'rose','jaw')
    return body()+a.text()

if __name__=='__main__':
    save(__file__,build({}),((.11,-1.94,1.22),(0,-.22,1.16),1),build(dict(jaw_open=.8,smile=.8,brow_up=.5)))
