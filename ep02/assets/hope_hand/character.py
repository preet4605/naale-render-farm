"""Right glove. Model space in millimetres, output in metres."""
import sys
from math import sin,cos,pi,radians
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'veb'))
from forms import Model,save,studio
PREFIX="hh"

def build(controls):
    a=Model(PREFIX,.001)
    def control(k): return max(0,min(1,controls.get(k,0)))
    p=control('press')
    c=control('curl')*(1-p)
    a.bone('pelvis',(0,0,0),(0,0,-280))
    a.bone('hand',(0,0,0),(0,0,91))
    a.mat('weave',(.016,.033,.062),.5)
    a.mat('rib',(.008,.014,.024),.62)
    a.mat('leather',(.032,.059,.098),.34,',clearcoat=0.15')
    a.mat('gold',(.98,.56,.067),.29,',metallic=0.45')
    a.mat('signal',(.69,.018,.026),.29)
    def shell(name,sections,mat,bone,transform='',count=40):
        rings=[]
        for z,x,y,w,d in sections:
            pts=[(round((x+w*sin(2*pi*j/count))*.001,7),
                  round((y-d*cos(2*pi*j/count))*.001,7)) for j in range(count)]
            rings.append((round(z*.001,7),pts))
        a.part(name,f'loft({rings}){transform} | smooth(80)',mat,bone)
    shell('sleeve',[(z,x,2,w,d) for z,x,w,d in [
        (-280,-6,41,39),(-249,-6,43,40),(-208,-5,42,38),(-163,-4,39,34),
        (-110,-2,34,28),(-65,-1,30,23),(-27,0,27,19),(4,0,26,17)]],'weave','pelvis')
    for name,z,h,w,d,m in [('cuff',-24,26,30,23,'leather'),('welt',-8,2,30.5,23.5,'gold'),
                          ('binding',-26,4,30.4,23.4,'rib')]:
        shell(name,[(z+h*t,0,1,w-k,d-k) for t,k in [(0,2),(.14,0),(.86,0),(1,2)]],m,'pelvis')
    a.ball('panel',(14,-19,-15),(7,2.1,4),'signal','pelvis',(0,0,23))
    # Flatten the palm heel and metacarpal pads to the glass at y=-18.
    palm=[(-6,0,0,25,16),(5,0,0,27,17),(18,1,-1,31,18),(35,2,-2,36,19),
          (52,1,-1,39,17),(71,0,0,42.24,15),(80,0,0,41,14),(85,2,0,38,12),(89,5,0,32,9),(92,7,0,23,6),(94,8,0,13,2)]
    shell('palm',[(z,x,y*(1-p)+(d-18)*p,w,d) for z,x,y,w,d in palm],'weave','hand')
    a.ball('thenar',(21,-10+3*p,37),(19,11,31),'weave','hand',(0,19,0))
    a.ball('heel',(-17,-10+1*p,39),(15,9,30),'weave','hand',(0,-15,0))
    a.line('piping',[(7,23,-6),(7,18,3),(7,17,16),(8,17+2*p,31),(10,15+p,49),
                     (14,14-2*p,65),(19,12-3*p,78),(23,9-6*p,86)],1.1,'gold','hand')
    # Adapted from scott/build_scott.py hand(): two links, 54% proximal
    # split, original pitch, lengths and radius progression in wrist axes.
    for i,(n,length) in enumerate(zip(('index','middle','ring','little','thumb'),(74,82,76,60,57))):
        thumb=i==4
        r=(12 if thumb else 9.7-.4*i)*.88
        x=(31.5-21*i)*.88
        z=(88,91,88,81,39)[i]
        start=(32 if thumb else x,(-9 if thumb else -2)*(1-p)+(r-18)*p,z)
        prev='hand'
        for j,f in enumerate((.54,.46)):
            bone=n+('2' if j else '')
            spread=radians((47-19*j-18*c) if thumb else (1.5-i)*(5+2*j)*(1-.67*c))
            bend=radians((1-p)*(4+10*j+i*1.6)+c*(32+51*j+i*3))
            L=length*1.09*f
            rad=r*(1-.075*j)
            end=(start[0]+L*cos(bend)*sin(spread),start[1]-L*sin(bend)-p*r*.075,
                 start[2]+L*cos(bend)*cos(spread))
            a.bone(bone,start,end,prev)
            # Taper with a raised knuckle, a narrow flex crease and a rounded tip.
            profile=[(-.89*rad,.24),(-.65*rad,.7),(-.3*rad,.95),(0,1),
                     (.19*L,1.02),(.49*L,.93),(.7*L,.95),(.77*L,.91),(.81*L,.96),(L,.925)]
            if j:
                profile.extend([(L+.32*rad,.86),(L+.62*rad,.67),(L+.82*rad,.4),(L+.9*rad,.13)])
            else:
                profile.extend([(L+.45*rad,.78),(L+.76*rad,.46),(L+.86*rad,.16)])
            transform=f' | rot({bend*180/pi},0,0) | rot(0,{spread*180/pi},0) | move{a.vec(start)}'
            shell(bone,[(h,0,0,rad*k,rad*k*(1-.05*p)) for h,k in profile],
                  'weave',bone,transform,24)
            shell(bone+'seam',[(L*t,0,0,rad*k,rad*k*(1-.05*p)) for t,k in
                  [(.735,.932),(.75,.956),(.784,.958),(.797,.938)]],'rib',bone,transform,24)
            start,prev=end,bone
    return 'units("m")\n'+a.text()

if __name__=='__main__':
    save(__file__,build({}),((0,-.52,.076),(.009,0,.059),.22),build({'press':1}))
    Path(__file__).with_name('preview_curl.sculta').write_text(
        build({'curl':.6})+studio((.31,.46,.13),(.006,0,.051),.24))
