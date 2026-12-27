"""Quaz's fitted coat and parametric portrait."""
import sys
from pathlib import Path
here=Path(__file__).resolve().parent
sys.path.insert(0,str(here.parent/'human'))
from rebels import *
from human_head import g

portrait=dict(prefix='qz',head_height=.230,face_width=.143,jaw_width=.110,chin=1.12,
    cheek_fullness=.9,nose_length=1.04,nose_width=1.16,lip_fullness=.95,eye_size=.97,
    eye_tilt=.6,brow_thickness=1.5,skin_colour=(.33,.205,.14),iris_colour=(.085,.045,.02),
    freckles=0,age_lines=.5)

def head_text(controls):
    c=dict(controls)
    mind,blood=c.pop('mind',0),c.pop('nose_blood',0)
    if not (0<=mind<=1 and 0<=blood<=1):
        raise ValueError('mind and nose_blood must be in [0,1]')
    drop=17*c.get('jaw_open',0)*(1-c.get('lips_closed',0))
    def details(mat,loft,line,section,depth,rng,patch):
        mat('crop',(.022,.016,.014),.85,',noise_scale=890,noise_color=0.68')
        mat('beard',(.046,.029,.022),.86,',noise_scale=760,noise_color=0.52')
        def scalp(t,z):
            co=cos(t)
            start=242-41*sin(t)**2-87*max(0,-co)**.8
            amount=max(-2.5,min(2.5,z-start))
            base=z-max(0,amount)*min(1,max(0,(z-255)/30))
            a,f,b=section(base)
            x=a*sin(t)
            d=depth(x,base) if co>0 else (f-b)/2+(f+b)*co/2
            amount*=min(1,(295.5-z)/8)
            return x+amount*sin(t),-d-amount*co
        loft('cap',[(z,[scalp(i*pi/72,z) for i in range(144)]) for z in
            [145,*range(151,253,3),258,264,270,275,280,285,289,292,294,295.5]],'crop')
        # Re-sample along the displaced chin. Undo the jaw key in local space.
        def beard(t,u):
            high=98+30*(1-g(t,.55)**3)*min(1,(abs(t)/.65)**4)+31*(abs(t)/1.48)**5
            low=68+28*(abs(t)/1.48)**2
            z=low+(high-low)*u
            a,f,b=section(z)
            x=a*sin(t)
            d=depth(x,z)-drop*.10*g(z-87,16)*g(x,29)
            if z<110: d-=(f-40)*.10*(1-g(x,25))*g(z-73,14)*cos(t)
            r=1.8*min(1,u*7)
            return x+r*sin(t),-d-r*cos(t),z+drop*(1-.65*g(z-78,18))
        patch('beard',[[beard(i*1.48/58,j/32) for i in range(-58,59)] for j in range(33)],'beard','jaw',.36)
        def moustache(x,u):
            z=118+9*u-10*(abs(x)/29)**3-2*g(x,3)
            return x,-depth(x,z)-1.8,z
        patch('moustache',[[moustache(x,j/8) for x in range(-30,31)] for j in range(9)],'beard',th=.45)
        for i,(diam,power) in enumerate(zip((9,14,20,27,34),(1.6,.9,.45,.2,.07))):
            name=f'mind{i}'
            colour=tuple(a+(b-a)*i/4 for a,b in zip((1,.8,.5),portrait['skin_colour']))
            mat(name,tuple(a+(b-a)*mind for a,b in zip(portrait['skin_colour'],colour)),.68,
                f',emissive={colour},emissive_strength={power*mind}')
            def mark(u,v):
                x=diam*.5*u*(1-v*v)**.5
                z=218+diam*.5*v
                return x,-depth(x,z)-.42+.05*i,z
            patch('mind_glow'+str(i),[[mark(j/16,k/24.01) for j in range(-16,17)] for k in range(-24,25)],name,th=.035)
        if blood >= .0001:
            mat('blood',(.18,.009,.012),.56)
            steps=max(1,round(30*blood))
            def drip(i):
                u=i*blood/steps
                x=-9+.44*sin(u*5)
                z=134.3-17*u
                return x,-depth(x,z)-.43-2.1*min(1,max(0,(128-z)/2)),z
            line('nose_blood',[drip(i) for i in range(steps+1)],.584,'blood')
    return build_head(dict(portrait,hair_style=details,controls=c))

materials=wardrobe(dict(fabric=((.05,.10,.21),.81),tan=((.42,.31,.19),.8),
    edge=((.56,.41,.25),.78),red=((.42,.05,.045),.85),trousers=((.033,.042,.059),.9),
    hide=((.17,.09,.055),.86),armor=((.077,.052,.039),.85),rubber=((.04,.03,.024),.87),
    belt=((.085,.13,.185),.83),fingers=(portrait['skin_colour'],.75)),.25)

def suit(b):
    panel,strip,_=tailoring(b,'edge')
    skirt(b,False)
    for s,h in SIDES:
        arm='arm_'+h
        panel('sleeve'+h,arm,[(841,-1.1,1.1),(972,-.83,.83),(1148,-.4,.4),(1260,-1.35,1.35),(1313,-1.5,1.5)],'tan',4,2)
        panel('cuff'+h,arm,[(772,-3.13,3.13),(845,-3.13,3.13)],'belt',6,3,32)
        panel('yoke'+h,'torso',[(1140,s*.55,s*1.13),(1260,s*.31,s*1.32),(1330,s*.5,s*1.24)],'tan',5)
        strip('seam'+h,'torso',[(s*1.1,1146),(s*1.29,1260),(s*1.21,1326)],1.45,7)
        for j in range(7):
            b.line('stitch'+h+str(j),[b.surfaces[arm][0](z,.65*s,6) for z in (858+j*14,866+j*14)],1.25,'edge', 'forearm_'+h)
        # Leave the ends of the fingers exposed.
        for n in ('index','middle','ring','little','thumb'):
            key=b.prefix+'m_'+n+'2joint_'+h
            for i,l in enumerate(b.lines):
                if l.startswith((key+' = ',key.replace('2joint','1joint')+' = ')) or l.startswith(b.prefix+'m_'+n+'_'+h+' = '):
                    b.lines[i]=l.replace('_a_armor','_a_fingers')
            points=[(272, -73+19*['index','middle','ring','little','thumb'].index(n),690),
                    (270,-73+19*['index','middle','ring','little','thumb'].index(n),690-20)]
            if n=='thumb': points=[(262,-62,746),(251,-79,723)]
            b.line('glove_'+n+h,[(s*(x+19.6667),y,z) for x,y,z in points],12 if n=='thumb' else 9.6,'armor','hand_'+h)
    panel('lapel','torso',[(955,.05,.69),(1110,-.13,.45),(1290,-.75,.05),(1352,-1.06,-.35)],'fabric',10,3)
    strip('lapel_seam','torso',[(.67,956),(.43,1110),(.03,1290),(-.37,1350)],1.9,12)
    panel('belt','skirt',[(926,-3.13,3.13),(984,-3.13,3.13)],'belt',12,5,64)
    b.surfaces['neckline']=(lambda z,a,d=0: ((99+d)*sin(a),-(81+d)*cos(a),z),'chest')
    panel('collar','neckline',[(1332,.32,5.96),(1418,.68,5.60)],'fabric',4,5,54)
    strip('binding','neckline',[(a,1416) for a in (.7,1,2,3,4,5,5.58)],2,7)
    for j in range(3):
        b.line('scarf'+str(j),[(77*sin(t*pi/36),-(85+4*j)*cos(t*pi/36),1380+14*j-37*cos(t*pi/36)+10*sin(t*pi/36)) for t in range(73)],17,'red','chest')

def body_text():
    return clothed(dict(prefix='qz',height=1.80,shoulder_width=.385,waist=.300,hip=.330,
                        limb_thickness=1.12,materials=materials,suit=suit))

if __name__=='__main__':
    pain=dict(brow_worry=.8,sad=.4,jaw_open=.2,blink_l=.35,blink_r=.35,mind=.8,nose_blood=1)
    previews(here,'quaz','qz',join(body_text(),head_text({}),1.364*1.80/1.68,'qz'),head_text(pain),.169,26)
