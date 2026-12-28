"""Right hand, adapted from Episode 2 hope_hand. Model space in millimetres, output in metres."""
import sys
from math import sin,cos,pi,radians
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[3]/'ep02/assets/veb'))
from forms import Model
sys.path.pop(0)
name="wanda_hand"
PREFIX="wh"

def build(controls):
    a=Model(PREFIX,.001)
    def control(k): return max(0,min(1,controls.get(k,0)))
    p=control('press')
    c=control('curl')*(1-p)
    a.bone('pelvis',(0,0,0),(0,0,-280))
    a.bone('hand',(0,0,0),(0,0,91))
    glow=control('glow')
    a.mat('skin',(.49,.246,.158),.57)
    a.mat('soil',(.173,.079,.053),.76)
    a.mat('nail',(.009,.004,.008),.22,',clearcoat=0.38')
    a.mat('weave',(.22,.015,.02),.69)
    a.mat('binding',(.068,.005,.009),.51)
    a.mat('thread',(.58,.128,.067),.62)
    a.mat('crease',(.18,.026,.018),.52,f',emissive=(1,.002,.022),emissive_strength={1.7*glow}')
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
    for i,z in enumerate((-74,-62,-34,-28,-12)):
        w,d=27-z*.055,19-z*.09
        shell('fold'+str(i),[(z+t,0,2,w+k,d+k) for t,k in [(-4,-1),(0,1),(3,-1)]],
              'binding' if i%2 else 'weave','pelvis')
    for side in (-1,1):
        for k in (-1,1):
            a.line(f'welt{side+1}{k+1}',[(x*side,2+k*d,z) for z,x,d in
                   [(-278,30,19),(-208,28,23),(-163,25,22),(-110,21,21),(-65,17,19),(-24,14,16),(0,12,15)]],
                   1.7,'binding','pelvis')
    # Flatten the palm heel and metacarpal pads to the glass at y=-18.
    palm=[(-6,0,0,25,16),(5,0,0,27,17),(18,1,-1,31,18),(35,2,-2,36,19),
          (52,1,-1,39,17),(71,0,0,42.24,15),(80,0,0,41,14),(85,2,0,38,12),(89,5,0,32,9),(92,7,0,23,6),(94,8,0,13,2)]
    shell('palm',[(z,x,y*(1-p)+(d-18)*p,w,d) for z,x,y,w,d in palm],'skin','hand')
    a.ball('thenar',(19,-8+3*p,37),(20,12,33),'skin','hand',(0,19,0))
    a.ball('heel',(-15,-7+1*p,39),(15,10,30),'skin','hand',(0,-15,0))
    # Pointed gauntlet follows the dorsal curve, with two rows of saddle stitching.
    flap=[(-5,23,14),(8,24,15),(21,22,15+p),(36,17,15+2*p),(54,10,14+p),(69,2,14-3*p)]
    shell('point',[(z,0,y,w,4) for z,w,y in flap],'weave','hand')
    for i,side in enumerate((-1,1)):
        edge=[(side*w*.88,y+2,z) for z,w,y in flap]
        a.line('border'+str(i),edge,1.65,'binding','hand')
        for j,(u,v) in enumerate(zip(edge,edge[1:])):
            for k in range(3):
                a.line(f'stitch{i}{j}{k}',[(x+(X-x)*t,y+(Y-y)*t+1.8,z+(Z-z)*t)
                      for x,y,z in [u] for X,Y,Z in [v] for t in (k/3,k/3+.19)],.76,'thread','hand')
    a.line('lifeline',[(25,-18,67),(13,-20,61),(6,-21,48),(3,-20,32)],.57,'crease','hand')
    # Adapted from scott/build_scott.py hand(): two links, 54% proximal
    # split, original pitch, lengths and radius progression in wrist axes.
    for i,(n,length) in enumerate(zip(('index','middle','ring','little','thumb'),(74,82,76,60,57))):
        thumb=i==4
        r=(12 if thumb else 9.7-.4*i)*.78
        x=(31.5-21*i)*.88
        z=(88,91,88,81,39)[i]
        start=(32 if thumb else x,(-9 if thumb else -2)*(1-p)+(r-18)*p,z)
        prev='hand'
        for j,f in enumerate((.54,.46)):
            bone=n+('2' if j else '')
            spread=radians((47-19*j-18*c) if thumb else (1.5-i)*(5+2*j+control("spread")*9)*(1-.67*c))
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
                  'skin',bone,transform,24)
            # Short flexion folds cross only the palm side.
            for fold,h in enumerate((.74*L,.79*L)):
                arc=[(rad*sin(t),-rad*.96*cos(t)*(1-.05*p),h+1.4*t*t)
                     for t in (-1,-.7,-.35,0,.35,.7,1)]
                a.part(bone+'fold'+str(fold),'tube(['+','.join(map(a.vec,arc))+
                       '],r=0.00046,segs=8)'+transform+' | smooth(75)','crease',bone)
            if j:
                shell(bone+'dirt',[(h,0,0,rad*k*1.012,rad*k*(1-.05*p)*1.012)
                      for h,k in profile[6:]],'soil',bone,transform,24)
                for suffix,mat,extra in [('bed','crease',.7),('polish','nail',0)]:
                    shell(bone+suffix,[(L+rad*h,0,rad*y+(.55 if not extra else 0),rad*w+extra,1.15)
                          for h,y,w in [(-1.29,.86,.22),(-1.13,.9,.57),(-.7,.925,.65),
                                        (0,.9,.62),(.49,.74,.56),(.62,.68,.42)]],mat,bone,transform,16)

            start,prev=end,bone
    return 'units("m")\n'+a.text()

