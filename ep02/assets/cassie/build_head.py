"""Build from project root using python3 -B ep02/assets/cassie/build_head.py."""
import sys
from pathlib import Path
from math import pi, sin, cos, sqrt
here=Path(__file__).resolve().parent
sys.path.insert(0,str(here.parent/'human'))
from human_head import build_head, curve

def waves(mat,loft,line,section,depth,rng,patch):
    hairstyle(mat,loft,line,section,depth,rng,patch)

def hairstyle(mat,loft,line,section,depth,rng,patch,tied=False,full=False):
    # The hairline is the zero crossing of the scalp offset. The crown
    # blends into a raised copy of the skull and closes at a tiny pole.
    def hairline(t):
        return 244-34*abs(sin(t))**2.4-1.15*(1-cos(9*t+1.62))
    def scalp(t,z):
        co=cos(t)
        rise=max(0,min(1,(z-hairline(t))/12)) if co>0 else 1
        base=z-5*rise*rise*(3-2*rise)
        a,f,b=section(base)
        x=a*sin(t)
        d=depth(x,base) if co>0 else (f-b)/2+(f+b)*co/2
        offset=3.5*min(1,(298-z)/5)
        if co>0:
            offset=max(-6,min(offset,.85*(z-hairline(t))))
            offset+=(3.5-offset)*max(0,1-5*co)
        if .9<abs((t+pi)%(2*pi)-pi)<1.5 and z<hairline(t)+4: offset-=2
        return x+offset*sin(t),-d-offset*co
    rings=[]
    for z in [122,139,161,185,207]+list(range(212,264,2))+[266,270,274,278,282,286,289,292,294,296,297,298]:
        rings.append((z,[scalp(i*pi/56,z) for i in range(112)]))
    for i,factor in enumerate([.87,.95,1,1.09,1.16]):
        col=tuple(c*factor for c in ((.045,.030,.024) if tied else (.040,.026,.020) if full else (.10,.055,.03)))
        mat('umber'+str(i),col,.68,',ior=1.08,noise_scale=190,noise_color=0.16,emissive=(0.10,0.055,0.03),emissive_strength=0.10')
    loft('cap',rings,'umber2')
    for s,h in [(-1,'l'),(1,'r')]:
        for j in range(0 if tied else 22):
            # Sweep each section from an off-centre part to the nape.
            u=j/21
            a=-.51+u*2.06
            x=79*cos(a)
            y=97*sin(a)+8-(3 if j<2 else 0)
            root=-10+6*u
            front=1-u
            lift=rng.uniform(-2,4)
            tuck=1 if s<0 and j<7 else 0
            end=rng.uniform(-35,5) if full else rng.uniform(-20,23)
            sway=rng.uniform(-13,13)*(2 if full else 1)
            table=[(end,x*.94+sway,y+7+lift,.30),(end+22,x*.99+sway,y+4,.75),
                (64,x+6*sin(j)+3,y-4+18*tuck,.93),
                (112,x+4,y+32*tuck,1),(150,x+5,y+49*tuck,1),
                (183,x+5,y+24*tuck,1),(211,x+2,y-10*front,1),
                (239,x*.92,y-16*front,1),(258,x*.78,y*.94-18*front,1),
                (275,x*.58,y*.78-18*front,.94),(286,x*.37,y*.56-16*front,.8),
                (295+lift,s*root,y*.47-12*front,.12)]
            # Front locks begin lower on the frontal arc.
            for n in range(7,len(table)):
                z,xx,yy,r=table[n]
                table[n]=(z-(n-7)*6*front**5,xx,yy-(n-7)*3*front**5,r)
            rings=[]
            width=rng.uniform(8,12)*(1.25 if full else 1)
            for n in range(len(table)-1):
                for m in range(3):
                    z=table[n][0]+(table[n+1][0]-table[n][0])*m/3
                    xx,yy,r=curve(table,z)
                    row=[]
                    for l in range(10):
                        t=2*pi*l/10
                        row.append((s*xx+5*r*cos(t)*cos(a)-width*r*sin(t)*sin(a),
                            yy+5*r*cos(t)*sin(a)+width*r*sin(t)*cos(a)))
                    rings.append((z,row))
            z,xx,yy,r=table[-1]
            rings.append((z,[(s*xx+r*cos(t*pi/5),yy+r*sin(t*pi/5)) for t in range(10)]))
            loft('wave_'+h+str(j),rings,'umber'+str(rng.randrange(5)))
        # Part at -0.18 rad. Each fine lock grows out of the same
        # boundary as the cap and arcs back into the side waves.
        count=10 if s<0 else 14
        for j in range(count):
            u=(j+.5)/count
            part=.16 if full else -.18
            root=part+s*u*(1.26-part*s)
            rows=[]
            for i in range(25):
                v=i/24
                theta=root+s*(.22+.35*(1-u))*sin(v*pi/2)
                z0=hairline(root)
                z=z0+(292-45*u*u-z0)*v
                row=[]
                for l in range(-3,4):
                    q=l/3
                    angle=theta+q*(.013+.041*sin(pi*v))
                    height=z+(hairline(root+angle-theta)-z0)*(1-v)
                    x,y=scalp(angle,height)
                    lift=(1.25+1.6*(1-q*q))*sin(pi*v)**.8+.16-.7*v**5
                    row.append((x+lift*sin(angle),y-lift*cos(angle),height))
                rows.append(row)
            patch('sweep_'+h+str(j),rows,'umber'+str((j*3+1)%5),th=.24)
        for j in range(2):
            rows=[]
            for i in range(14):
                u=i/13
                z=hairline(1.04)+(118-hairline(1.04))*u
                a=1.04+.13*j+.17*u+.07*sin(2*pi*u)
                r=section(z)[0]
                row=[]
                for q in (-.5,0,.5):
                    t=a+q*(5-4.4*u)/r
                    x=r*sin(t)
                    d=1.5+2.5*u
                    row.append((s*(x+d*sin(t)),-depth(x,z)-d*cos(t),z))
                rows.append(row)
            patch('wisp_'+h+str(j),rows,'umber2',th=.35)

params=dict(prefix='cs',hair_style=waves,freckles=.68,eye_size=1.10,lip_fullness=.85)
talk=dict(jaw_open=.34,mouth_wide=.35,brow_worry=.9,sad=.35,tear=1)
light="""post(exposure=1,tonemap="aces",bloom=0,vignette=0,grain=0,ao=0.22,ao_radius=0.012)
cs_m_backdrop = box(3,0.01,3,at=(0,0.42,0.16)) | mat("grey",color=(0.08,0.08,0.08),emissive=(0.16,0.16,0.16),emissive_strength=1)
area_light("key",at=(-0.43,-0.58,0.57),target=(0,0,0.16),color=(1,0.89,0.8),intensity=2.4,radius=0.28,spread=105)
area_light("fill",at=(0.4,-0.48,0.25),target=(0,0,0.16),color=(0.76,0.85,1),intensity=1.3,radius=0.3,spread=110)
area_light("rim",at=(0.29,0.23,0.45),target=(0,0,0.16),color=(0.55,0.76,1),intensity=0.22,radius=0.17,spread=100)
"""
if __name__=='__main__':
    (here/'cassie_head.sculta').write_text(build_head(params))
    (here/'preview_head.sculta').write_text('include "cassie_head.sculta"\n'+light+
        'camera(eye=(-0.23,-0.85,0.18),target=(0,0,0.148),fov=27)\n')
    (here/'preview_talk.sculta').write_text(build_head(dict(params,controls=talk))+light+
        'key(node="cs_b_head",t=0,rot=(0,8,20))\ncamera(eye=(0,-0.77,0.17),target=(0.015,0,0.165),fov=26)\n')
