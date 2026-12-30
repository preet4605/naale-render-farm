"""EP04 editable native source; derived from user supplied EP03 body and portrait
authoring modules and independently remodeled to reference-lock original faces.
Z-up, -Y forward, metres. No third-party model geometry.
"""
from pathlib import Path
from math import sin,cos,pi,sqrt,hypot
from random import Random
from functools import lru_cache
import re, json
from human_head import build_head,num,vec,g,CONTROLS
from human_body import build_body,tailoring,SIDES
HERE=Path(__file__).resolve().parent

def mat(col,rough=.7,metal=0,weather=0):
    result=f'color={col},roughness={rough},metallic={metal}'
    if weather: result+=f',noise_scale=275,noise_color=.12,weathering={weather},weather_color=(.16,.135,.11),weather_roughness=.82,weather_scale=32'
    return result
STEVE=dict(fabric=mat((.048,.075,.10),.78,weather=.15),armor=mat((.105,.055,.029),.76,weather=.34),rubber=mat((.029,.024,.019),.84,weather=.23),hide=mat((.13,.083,.045),.60,weather=.12),leather=mat((.16,.094,.049),.67,weather=.13),edge=mat((.08,.092,.105),.52,.38,.12),seam=mat((.43,.30,.165),.83),iron=mat((.21,.22,.21),.33,.79,.13),bronze=mat((.45,.292,.115),.47,.65,.22),cloth=mat((.135,.102,.075),.92,weather=.36),joint=mat((.050,.042,.037),.84),glove=mat((.11,.066,.034),.73,weather=.25))
KING=dict(fabric=mat((.195,.033,.026),.76,weather=.15),armor=mat((.4,.165,.030),.37,.76,.14),rubber=mat((.074,.022,.019),.76),hide=mat((.265,.076,.028),.67),leather=mat((.39,.09,.027),.61),edge=mat((.19,.075,.014),.58,.5),seam=mat((.66,.36,.074),.48,.68),iron=mat((.37,.21,.055),.38,.84,.15),bronze=mat((.82,.48,.13),.31,.78,.12),cloth=mat((.30,.033,.025),.86),joint=mat((.06,.022,.018),.76),glove=mat((.41,.066,.038),.59,weather=.12),gold=mat((.87,.48,.10),.3,.82),darkgold=mat((.35,.172,.028),.48,.73),lightgold=mat((.91,.68,.24),.27,.81),gem=mat((.39,.03,.016),.38,.4))
# Distinct adult identities, not actor sculpts. Optical controls are sparse geometry retakes.
PORTRAITS={
'steve_nomad':dict(prefix='sn',head_height=.238,face_width=.149,jaw_width=.132,eye_size=.79,eye_tilt=-.6,chin=1.9,age_lines=2.0,skin_colour=(.48,.306,.225),iris_colour=(.18,.26,.25),freckles=.30,brow_thickness=1.23,lip_colour=(.39,.185,.145),lip_fullness=.73,cheek_fullness=.64,nose_width=1.00,nose_length=1.07,square_jaw=1.35,submalar=2.0,brow_ridge=2.3,jaw_ridge=2.1,temple=1.45,scar_indent=1,beard=False),
'red_king':dict(prefix='rk',head_height=.248,face_width=.153,jaw_width=.125,eye_size=.83,eye_tilt=2,chin=1.8,age_lines=1.6,skin_colour=(.45,.095,.055),iris_colour=(.88,.39,.075),freckles=0,brow_thickness=1.25,lip_colour=(.28,.035,.026),lip_fullness=.77,cheek_fullness=.95,nose_width=1.19,nose_length=1.01,square_jaw=1.2,submalar=1.65,brow_ridge=1.7,jaw_ridge=1.65,temple=1.4)}
PARAMS={'steve_nomad':dict(prefix='sn',height=1.88,shoulder_width=.453,waist=.31,hip=.345,limb_thickness=1.12,materials=STEVE),
'red_king':dict(prefix='rk',height=1.97,shoulder_width=.49,waist=.318,hip=.36,limb_thickness=1.16,materials=KING)}
EXPRS={'tired':dict(squint_l=.36,squint_r=.32,brow_worry=.40,sad=.25,lip_press=.30,look_down=.15),
'determined':dict(brow_angry=.50,squint_l=.25,squint_r=.28,lip_press=.57),
'restrained_anger':dict(brow_angry=.89,sneer_l=.33,sneer_r=.20,squint_l=.48,squint_r=.41,lip_press=.51),
'shock_grief':dict(brow_worry=.89,brow_up=.30,wide_eyes=.65,jaw_open=.49,mouth_round=.40,sad=.37),
'wry_smile':dict(smirk_r=.68,brow_raise_l=.34,squint_r=.25,smile=.21),
'smile_fading':dict(sad=.43,smirk_r=.16,brow_worry=.32),
'honest_sad':dict(sad=.68,brow_worry=.76,squint_l=.16,squint_r=.25,look_down=.24),
'blank':dict(lip_press=.18),
'flicker_of_recognition':dict(wide_eyes=.30,brow_raise_l=.25,jaw_open=.12,brow_worry=.18),
'cruel_smirk':dict(smirk_r=.84,brow_raise_l=.40,brow_angry=.42,squint_r=.42,smile=.15),
'command':dict(brow_angry=.72,jaw_open=.30,mouth_wide=.25,squint_l=.27,squint_r=.28),
'neutral':{}}

def for_hands():
    poses={}
    digits=('index','middle','ring','little','thumb')
    for name,spread,curl,fold,thumb in [
        ('open',(-7,-2,2,7),(0,)*4,(0,)*4,((-8,0,0),(0,0,0))),
        ('relaxed',(-3,0,2,4),(12,16,20,26),(13,20,26,31),((6,7,0),(10,11,0))),
        ('fist',(0,)*4,(90,95,95,88),(105,110,108,104),((20,40,0),(35,-26,0))),
        ('grip',(0,)*4,(40,32,36,45),(38,45,48,42),((10,45,0),(10,-6,0))),
        ('thumb_down',(0,)*4,(86,88,87,80),(104,107,103,100),((-22,-24,0),(-12,-18,0)))]:
        pose={}
        for side,h in SIDES:
            for i,f in enumerate(digits):
                a,b=thumb if i==4 else ((spread[i],curl[i],0),(0,fold[i],0))
                for key,(x,y,z) in zip((f,f+'2'),(a,b)):
                    pose[key+'_'+h]=[x,side*y,side*z]
        poses[name]=pose
    return poses
POSES=for_hands()
POSES['empty_palm']=dict(POSES['open'],upperarm_r=[-66,5,0],forearm_r=[-31,-5,0],hand_r=[0,-80,-80],upperarm_l=[14,0,0],forearm_l=[-22,0,0],head=[-3,0,12])
POSES['sword_guard']=dict(POSES['grip'],upperarm_r=[-42,0,15],forearm_r=[-37,-10,0],hand_r=[0,-15,0],upperarm_l=[-10,0,-9],forearm_l=[-54,10,0],head=[-5,0,12])
POSES['royal_thumb_down']=dict(POSES['thumb_down'],upperarm_r=[-74,3,4],forearm_r=[-17,0,4],hand_r=[0,0,180],upperarm_l=[3,0,0],head=[-3,0,10])

def adult_head(controls,kind):
    p=PORTRAITS[kind]
    face=dict(controls)
    if kind=="red_king" and not face: face.update(brow_angry=.62,squint_r=.25,squint_l=.25,lip_press=.42)
    if kind=="steve_nomad" and not face: face.update(brow_worry=.18,brow_angry=.26,squint_r=.15,squint_l=.17,lip_press=.22)
    # Lower aperture from shared default and retain independent blinking.
    for h in 'lr':face['blink_'+h]=.12+.88*face.get('blink_'+h,0)
    def style(material,loft,line,section,depth,rng,patch):
        if kind=='steve_nomad': 
            # Scalp cap volume and tapered swept locks, not cylindrical tubes.
            for i,c in enumerate(((.065,.041,.025),(.093,.055,.030),(.12,.081,.043),(.15,.103,.055),(.196,.13,.074))):
                material(f'lock{i}',c,.64,',noise_scale=260,noise_color=.13')
            def hairline(t):
                sa=(t+pi)%(2*pi)-pi
                t=abs(sa)
                return 238-25*sin(t)**2-48*g(t-pi,1.05)+7*sin(sa*2.5)+3*sin(t*5)
            def scalp(t,z,d=0):
                base=min(292.8,z-5*max(0,min(1,(z-hairline(t))/20)))
                a,f,b=section(base)
                cc=cos(t);x=a*sin(t)
                de=depth(x,base) if cc>0 else (f-b)/2+(f+b)*cc/2
                off=max(-4,min(4.5,(z-hairline(t))*.85)) + d
                return x+off*sin(t),-de-off*cc,z
            rings=[]
            for z in [164,175,184,195,205,214,221,227,232,238,244,250,256,263,269,275,281,286,291,294,297,300,302]:
                ring=[]
                for i in range(80):
                    x,y,_=scalp(i*2*pi/80,z)
                    if z>=300:x*=max(.06,1-(z-299)*.28);y*=max(.06,1-(z-299)*.28)
                    ring.append((x,y))
                rings.append((z,ring))
            loft('scalp_cap',rings,'lock1')
            for j in range(46):
                a=(j+.5)*2*pi/46-pi
                z0=hairline(a)+rng.uniform(1,5)
                high=282-3*abs(sin(a))**2+rng.uniform(-2,2)
                sweep=.51+.27*cos(a)
                grid=[]
                for i in range(12):
                    u=i/11;z=z0+(high-z0)*u
                    t=a+sweep*sin(u*pi/2)
                    width=.045+.015*sin(pi*u)
                    grid.append([scalp(t+w*width,z,(1-w*w)*(.40+1.8*sin(pi*u))+.25) for w in (-1,-.63,0,.63,1)])
                patch(f'swept_lock_{j:02}',grid,f'lock{rng.randrange(5)}',th=.05)
            # Sculpt beard following the same face surface; thin lifted texture strips.
            for i,c in enumerate(((.107,.071,.043),(.126,.084,.051),(.15,.104,.067),(.19,.14,.096))):
                material(f'beard{i}',c,.83,',noise_scale=420,noise_color=.23')
            def beard_point(a,v,r=0):
                st=abs(sin(a));z0=77+18*st*st
                z1=102+51*st**2.1+2.3*sin(a*43)+1.3*sin(a*77)
                z=z0+(z1-z0)*v
                rad=section(z)[0]
                x=rad*sin(a)
                de=depth(x,z)
                return x,-de-(.08+1.18*sin(pi*v)**.65)*(1-.4*st)+r,z
            grid=[[beard_point(-1.35+2.7*j/64,i/18) for j in range(65)] for i in range(19)]
            patch('beard_volume',grid,'beard1',th=.12)
            for j in range(56):
                a=-1.10+2.20*j/55
                v0=rng.uniform(.07,.28);v1=rng.uniform(.67,.95)
                rows=[]
                for i in range(9):
                    f=i/8;v=v0+(v1-v0)*f
                    w=.026+.007*sin(pi*f)
                    rows.append([beard_point(a+.028*sin(pi*f)+t*w,v,-.28*(1-t*t)) for t in (-1,0,1)])
                patch(f'beard_ridge{j:02}',rows,f'beard{rng.randrange(4)}',th=.06)
            for s,h in SIDES:
                # Beard/moustache blend, with upper lip fully clear.
                grid=[]
                for i in range(12):
                    u=i/11;x=s*(1.7+23*u);z=127.5-8.3*u**.9
                    grid.append([(x,-depth(x,z+t*1.7*(sin(pi*u)**.5+.25))-.28-(1-t*t)*.40,z+t*1.7*(sin(pi*u)**.5+.25)) for t in (-1,-.5,0,.5,1)])
                patch('moustache_'+h,grid,'beard1',th=.38)
            material('scar',(.43,.245,.17),.78)
            patch('old_brow_scar',[[(x+t*.5,-depth(x+t*.5,z)-.14,z) for t in (-1,0,1)] for z in range(166,205,3) for x in [52+(z-165)*.14]],'scar',th=.12)
        else:
            material('helmet_gold',(.80,.43,.078),.30,',metallic=.83,noise_scale=180,noise_color=.08')
            material('helmet_dk',(.34,.142,.025),.46,',metallic=.72')
            material('helmet_hi',(.98,.69,.22),.25,',metallic=.84')
            material('plume',(.25,.037,.024),.63)
            material('plume_hi',(.44,.087,.035),.63)
            # Open-faced compact helm fitted to scalp from upper brow, extending
            # over sweeps around the ears without obscuring distinct mature face.
            def hp(t,z,off):
                a,f,b=section(min(z,290))
                cc=cos(t);x=a*sin(t);dd=depth(x,z) if cc>0 else (f-b)/2+(f+b)*cc/2
                return x+off*sin(t),-dd-off*cc,z
            shell=[]
            for z,arc in [(152,1.43),(165,1.35),(184,1.05),(205,.60),(218,.32),(228,.10),(245,.02),(260,.02),(276,.02),(288,.02),(296,.02)]:
                r=[]
                for j in range(35):
                    t=arc+(2*pi-2*arc)*j/34
                    if z>290:
                        x,y,_=hp(t,290,2)
                        r.append((x*.38,y*.38,z))
                    else:r.append(hp(t,z,4.2))
                shell.append(r)
            patch('imperial_helm',shell,'helmet_gold',th=3.4)
            for s,h in SIDES:
                # layered angular cheek flange
                grid=[]
                for z,w,t in [(141,2.6,1.28),(155,7.3,1.22),(176,9.2,1.04),(195,8.6,.7),(211,6.2,.51),(222,4.0,.40)]:
                    grid.append([hp(s*(t+j*w/80),z,8.4) for j in (0,.3,.7,1)])
                patch('cheek_flange_'+h,grid,'helmet_dk',th=3)
                line('flange_edge_'+h,[r[0] for r in grid],.95,'helmet_hi')
                # Swept dorsal cable-plumes as tapered sculpted sheets; not solid worms
                for j in range(5):
                    rows=[]
                    for i in range(15):
                        t=i/14;z=288-128*t-7*j;xx=s*(12+9*j+17*sin(t*pi*.6));y=39+73*sin(t*pi*.79)+j*4
                        ww=(5.5+1.2*j)*max(.12,sin(pi*(t+.06)/1.08)**.65)
                        rows.append([(xx+v*ww,y+2.4*(1-v*v),z) for v in (-1,-.65,0,.65,1)])
                    patch(f'dread_plume_{h}{j}',rows,'plume' if j%2 else 'plume_hi',th=.7)
            # Dorsal crest following curved helmet crown, gold raised spine, red inset.
            grid=[]
            for z,y,w in [(220,-76,4),(238,-68,6.5),(266,-43,10),(291,-13,13),(310,13,13.5),(329,43,10),(323,65,7),(303,89,3.7),(280,98,1.3)]:
                grid.append([(-w,y,z),(0,y-1,z+3),(w,y,z)])
            patch('dorsal_crest',grid,'helmet_gold',th=5)
            line('dorsal_crest_glint',[r[1] for r in grid],1.7,'helmet_hi')
    return build_head(dict(p,controls=face,hair_style=style))

def join(body,head,shift,prefix):
    def sub(m):return m[1]+num(float(m[2])+shift)+m[3]
    result=[body]
    for line in head.splitlines():
        if line.startswith('units'):continue
        if line.startswith('bone') or ' = ' in line:
            if ' = loft(' in line:line=re.sub(r'(\()([-\d.]+)(,\[)',sub,line)
            else:line=re.sub(r'((?:move|at=|to=)?\([-\d.]+,[-\d.]+,)([-\d.]+)(\))',lambda m:m[0] if line[max(0,m.start()-5):m.start()]=='scale' else sub(m),line)
            if line.startswith(f'bone(name="{prefix}_b_neck"'):
                line=line[:-1]+f',parent="{prefix}_b_chest")'
        result.append(line+'\n')
    return ''.join(result)

def realistic_gloves(b,s,h,kind,shoulder,limb):
    suffix='_'+h;prefix=b.prefix
    digits=('index','middle','ring','little','thumb')
    proxies={'palm'+suffix}|{f+j+suffix for f in digits for j in ('','0joint','1joint','2joint')}
    b.lines[:]=[l for l in b.lines if not any(prefix+'m_'+n+' ' in l or 'part="'+prefix+'m_'+n+'"' in l for n in proxies)]
    b.names.difference_update(prefix+'m_'+n for n in proxies)
    dx=shoulder-160
    at=lambda x,y,z:(s*(x+dx),y,z)
    def shell(name,rows,bone,mat='glove',power=.75,n=20):
        def p(v):return (-1 if v<0 else 1)*abs(v)**power
        rings=[]
        for z,x,y,a,w in sorted(rows):
            ring=[b.point(at(x+a*p(cos(2*pi*j/n)),y+w*p(sin(2*pi*j/n)),z)) for j in range(n)]
            ring=[r.rsplit(',',1)[0]+')' for r in ring]
            if s<0:ring.reverse()
            rings.append(f'({num(z*b.scale)},['+','.join(ring)+'])')
        b.part(name+suffix,'loft(['+','.join(rings)+']) | smooth(angle=72)',mat,bone)
    palm='hand'+suffix
    shell('palm',[(684,270,-45,10.5,34),(688,270,-45,16,38),(703,270,-44,17,41),(733,268,-40,19.5,40),(756,265.5,-36,22,31),(778,265,-33,25,25),(793,263,-31,24,25)],palm)
    for i in range(3):
        b.ball(f'web{i}'+suffix,at(270,-63.5+19*i,687),(9,9,8),'glove',palm)
    for i,(f,L) in enumerate(zip(digits,(74,82,76,60,57))):
        y=-73+i*19;z0=690;r=max(6.8,9.3-i*.34)
        if i==4:
            y=-62;z0=746;L=65;r=10.8
            def pos(t):
                if t<=31:return 262-15*t/31,-62-23*t/31
                return 247-10*(t-31)/34,-85-9*(t-31)/34
            mid=31
        else:
            mid=L*.54
            def pos(t):return 272-2*min(1,t/mid)-12*max(0,t-mid)/(L-mid),y
        for j,bone in enumerate((f+suffix,f+'2'+suffix)):
            start,end=(0,mid) if j==0 else (mid,L)
            rr=r*(1 if j==0 else .87)
            prof=[(start-5,rr*.55),(start-2,rr*.94),(start+3,rr),(end-5,rr*.94),(end-1,rr*.85),(end+3,rr*.52)] if j==0 else [(start-4,rr*.76),(start,rr),(end-8,rr*.95),(end-3,rr*.83),(end,rr*.48)]
            shell(f'{f}_segment{j}',[(z0-t,*pos(t),R*.85,R) for t,R in prof],bone)
            # Low-profile leather or gold dorsal guard integrated over finger pad.
            guard='iron' if kind=='steve_nomad' else 'gold'
            t0=start+4;t1=end-2
            shell(f'{f}_knuckle{j}',[(z0-t,*((pos(t)[0]+r*.63),pos(t)[1]),rr*.31,rr*.79*f0) for t,f0 in [(t0,.64),(t0+2,1),(t1-2,.95),(t1,.58)]],bone,guard,.75,16)
    # Wrist wrap with seams articulated on forearm, not crossing hand flex.
    shell('wrist_wrap',[(772,266,-35,26,28),(778,265,-33,30,31),(791,263,-31,31,32),(804,262,-30,29,30)],'forearm'+suffix,'hide')
    b.ball('hand_buckle'+suffix,at(293,-39,787),(3.8,12,10),'bronze',palm)

def suit(b,kind):
    panel,strip,roundel=tailoring(b,metal='seam')
    isking=kind=='red_king';p=PARAMS[kind]
    shoulder=p['shoulder_width']*500/(p['height']/1.68)
    # Off-body distinct woven fabric, leather or armor sections.
    for s,h in SIDES:
        def plate(name,base,rows,m='hide',d=4,t=3,n=12):
            panel(name+h,base,[(z,*sorted((s*l,s*r))) for z,l,r in rows],m,d,t,n)
        def seam(name,base,rows,r=1.0,lift=6,mat='seam'):
            strip(name+h,base,[(s*a,z) for a,z in rows],r,lift,mat)
        base='torso'
        # Cut breast/chest shaping and rib panels trace existing tailored anatomical torso.
        plate('breast',base,[(1127,.19,.42),(1175,.17,1.05),(1235,.19,1.17),(1280,.25,1.08),(1320,.34,.67)],'gold' if isking else 'edge',12,7,14)
        plate('breast_inset',base,[(1137,.23,.42),(1183,.23,.99),(1235,.25,1.08),(1279,.32,.97),(1312,.40,.64)],'darkgold' if isking else 'armor',21,5,14)
        if not isking:
            seam('pectoral_outer',base,[(.42,1134),(1.02,1176),(1.16,1233),(1.08,1278),(.67,1320)],1.1,22,'iron')
            seam('pectoral_inner',base,[(.20,1134),(.17,1178),(.19,1235),(.25,1279),(.34,1320)],1.3,20,'seam')
            for k in range(4):
                z=1190+27*k
                plate('breast_tile'+str(k),base,[(z,.37,.48),(z+8,.36,.80),(z+18,.48,.94)],'hide',28,2.8,8)
        for j,a in enumerate((.40,.64,.88)):
            seam('chest_crease'+str(j),base,[(a-.08,1171),(a,1215),(a+.14,1255),(a+.11,1288)],.92,21,'lightgold' if isking else 'seam')
        for j,z in enumerate((1017,1051,1084)):
            plate('abdominal'+str(j),base,[(z,.09,1.10),(z+12,.065,1.22),(z+24,.12,1.08)],'darkgold' if isking else 'armor',7,4,11)
        # Back panel, taper and spine.
        plate('back',base,[(985,2.05,2.95),(1100,1.82,3.08),(1260,1.78,3.08),(1324,2.02,2.94)],'gold' if isking else 'hide',5,4,12)
        seam('back_stitch',base,[(2.28,1010),(2.14,1100),(2.12,1200),(2.35,1310)],1.0,9,'seam')
        for zz in (1045,1090,1145,1210,1265):
            at,_=b.surfaces[base]
            b.ball(f'back_rivet{zz}'+h,at(zz,s*2.32,8),(3,3,3),'bronze','chest')
        # Stock inner arm geometry retains flexible elbows; caps and shell on
        # one bone, with soft overlap at the joint.
        base='arm_'+h
        b.surfaces[base]=(b.surfaces[base][0],'upperarm_'+h)
        if isking or h=='l':
            for j,(lo,hi) in enumerate([(1291,1340),(1245,1290),(1198,1242)]):
                m='gold' if isking else 'hide'
                plate('pauldron'+str(j),base,[(lo,-.95,2.22),(lo+7,-1.12,2.48),(hi-5,-.92,2.38),(hi,-.55,2.10)],m,12-j*2,6,19)
                if not isking:
                    plate('pauldron_insert'+str(j),base,[(lo+10,-.82,2.12),(lo+16,-.86,2.21),(hi-10,-.65,2.05)],'armor',17-j*2,4,15)
                    seam('pauldron_double_stitch'+str(j),base,[(-.72,lo+10),(.29,lo+10),(1.10,lo+11),(2.04,lo+11)],.72,23-j*2,'seam')
                seam('pauldron_rim'+str(j),base,[(-.78,lo+6),(.25,lo+5),(1.25,lo+6),(2.12,lo+7)],1.2,16-j*2,'lightgold' if isking else 'bronze')
                for k,a in enumerate((-.47,.43,1.36,2.04)):
                    point=b.surfaces[base][0](lo+13,s*a,16-j*2)
                    b.ball(f'pauldron_rivet{j}_{k}'+h,point,(3.0,3.0,3.0),'bronze','upperarm_'+h)
        else:
            plate('short_shoulder',base,[(1245,-1.2,2.1),(1304,-1.25,2.45),(1334,-.7,1.9)],'leather',6,3,15)
        for i,z in enumerate((1130,1161)):
            plate('arm_wrap'+str(i),base,[(z,-1.45,4.70),(z+12,-1.45,4.70)],'armor',5,3,24)
        b.surfaces[base]=(b.surfaces[base][0],'forearm_'+h)
        plate('forearm_cuff',base,[(815,-1.2,4.2),(831,-1.43,4.70),(925,-1.43,4.70),(958,-.8,3.85)],'gold' if isking else 'hide',7,4,22)
        for j,z in enumerate((838,923)):
            seam('forearm_bound'+str(j),base,[(-1.2,z),(0,z),(1.5,z),(3,z),(4.1,z)],1.6,11,'bronze' if isking else 'seam')
        plate('forearm_inlay',base,[(845,.36,1.7),(881,.19,1.85),(936,.67,1.34)],'darkgold' if isking else 'leather',11,3,12)
        # Binding protects elbow cap with a continuous soft tapered joint.
        point=b.surfaces[base][0](1027,s*1.18,3)
        b.ball('elbow_soft'+h,point,(8,23,32),'joint','forearm_'+h)
        realistic_gloves(b,s,h,kind,shoulder,p['limb_thickness'])
        # Trousers/boots break into curved panels and visible seam relief.
        base='leg_'+h
        b.surfaces[base]=(b.surfaces[base][0],'thigh_'+h)
        plate('thigh_pad',base,[(537,.20,1.45),(594,.08,1.64),(795,.10,1.76),(858,.36,1.35)],'gold' if isking else 'hide',11,5,13)
        for j,z in enumerate((586,638,731)):
            seam('cloth_fold'+str(j),base,[(.13,z+12),(.54,z+6),(.87,z),(1.20,z-8)],1.6,6,'edge' if not isking else 'darkgold')
        seam('outer_leg_seam',base,[(1.60,540),(1.69,650),(1.78,760),(1.50,855)],1.4,8,'seam')
        b.surfaces[base]=(b.surfaces[base][0],'shin_'+h)
        plate('knee_cap',base,[(421,.23,.83),(454,-.14,1.36),(494,.03,1.6),(522,.5,1.02)],'gold' if isking else 'iron',6,5,13)
        base='boot_'+h
        b.surfaces[base]=(b.surfaces[base][0],'shin_'+h)
        plate('greave',base,[(112,.22,.68),(169,-.32,1.32),(325,-.43,1.46),(403,.12,.92)],'gold' if isking else 'hide',5,4,12)
        for z in (158,245,350):
            seam('boot_band'+str(z),base,[(-.62,z),(0,z-3),(.66,z), (1.34,z),(2.15,z)],1.9,7,'bronze' if isking else 'seam')
        b.surfaces[base]=(b.surfaces[base][0],'foot_'+h)
        plate('toe',base,[(31,-.5,.68),(48,-.7,.85),(65,-.2,.41)],'darkgold' if isking else 'armor',5,3,10)
    b.surfaces['torso']=(b.surfaces['torso'][0],'pelvis')
    panel('belt','torso',[(920,-3.13,3.13),(967,-3.13,3.13)],'gold' if isking else 'hide',12,6,44)
    for z in (924,963):
        strip('belt_rim'+str(z),'torso',[(a,z) for a in (-3.0,-2,-1,0,1,2,3.0)],2,17,'lightgold' if isking else 'seam')
    panel('belt_lock','torso',[(925,-.22,.22),(934,-.28,.28),(955,-.28,.28),(967,-.23,.23)],'bronze',20,5,12)
    panel('belt_inset','torso',[(935,-.14,.14),(957,-.14,.14)],'edge',25,3,8)
    # Small utility pouches and stitched skirts separate from legs.
    for s,h in SIDES:
        at,_=b.surfaces['torso']
        for j,a in enumerate((.86,1.28,1.83)):
            panel(f'utility{j}{h}','torso',[(878,s*a-.17,s*a+.17),(898,s*a-.21,s*a+.21),(942,s*a-.21,s*a+.21)],'darkgold' if isking else 'leather',17,7,7)
        # Draped split loin panels, shaped as surfaces, not a tube skirt.
        for k in range(2):
            a=s*(.24+k*.67)
            grid=[]
            for i in range(9):
                u=i/8;z=914-u*(180 if isking else 134)-8*k
                w=.27+u*.20;rr=147+32*u
                grid.append([b.point(((rr+(cos(v*pi)*4+sin(u*pi)*9))*sin(a+v*w),-(98+24*u+6*cos(v*pi))*cos(a+v*w)-4*sin(u*pi*3),z+6*cos(v*pi)*u)) for v in (-1,-.75,-.5,-.25,0,.25,.5,.75,1)])
            b.part(f'drape{k}{h}','sheet(['+','.join('['+','.join(r)+']' for r in grid)+'],t=.004) | smooth(angle=65)','cloth' if isking else 'leather','pelvis thigh_'+h)
    b.surfaces['torso']=(b.surfaces['torso'][0],'chest')
    # Original asymmetrical harness and collar, no franchise logo.
    if not isking:
        def collar(z,a,d=0):
            rad=59+(.10*(1428-z))+d
            return rad*sin(a),-rad*cos(a),z
        b.surfaces['collar']=(collar,'chest')
        for h,lo,hi in [('l',-2.96,-.23),('r',.23,2.96)]:
            panel('collar_band_'+h,'collar',[(1357,lo,hi),(1377,lo+.04,hi-.04),(1428,lo+.09,hi-.09)],'hide',6,5,18)
            strip('collar_edge_'+h,'collar',[(lo+.15,1424),((lo+hi)*.5,1427),(hi-.15,1424)],1.4,11,'iron')
    if not isking:
        for s,h in SIDES:
            panel('harness_'+h,'torso',[(987,s*.17-.07,s*.17+.07),(1092,s*.42-.07,s*.42+.07),(1220,s*.67-.07,s*.67+.07),(1324,s*.87-.07,s*.87+.07)],'leather',16,5,6)
            strip('harness_stitch_'+h,'torso',[(s*(a+.044),z) for a,z in ((.17,994),(.42,1092),(.67,1220),(.87,1310))],.8,20,'seam')
    else:
        panel('sternum','torso',[(1092,-.08,.08),(1179,-.16,.16),(1282,-.22,.22),(1340,-.16,.16)],'gold',23,7,16)
        roundel('imperial_gem',0,-151,1269,18,'chest')
        for h,sig in (('left',-1),('right',1)):
            strip('royal_chest_border_'+h,'torso',[(sig*a,z) for a,z in ((.19,1131),(.72,1170),(1.12,1240),(.96,1294),(.43,1320))],1.6,14,'lightgold')
        # Long royal cape follows a sculpted waved silhouette from shoulders.
        grid=[]
        for i in range(21):
            t=i/20;z=1335-t*1060;wide=164+53*sin(pi*t*.7)
            grid.append([b.point((wide*v,128+54*t+15*sin(3*v*pi+t*4)*sin(pi*t)**.5,z+35*(1-v*v)*t)) for v in [j/12 for j in range(-12,13)]])
        b.part('royal_cape','sheet(['+','.join('['+','.join(r)+']' for r in grid)+'],t=.007) | smooth(angle=58)','cloth','chest')

@lru_cache(maxsize=2)
def body(kind):return build_body(dict(PARAMS[kind],suit=lambda b:suit(b,kind)))

def build(kind,controls=None):
    controls=controls or {}
    face={k:v for k,v in controls.items() if k in CONTROLS}
    expression=controls.get('expression')
    if expression:face=dict(EXPRS[expression],**face)
    p=PARAMS[kind]
    return join(body(kind),adult_head(face,kind),1.364*p['height']/1.68,p['prefix'])

def lighting(angle):
    # Stage key/fill/rim rotate with camera to maintain material readability.
    a=angle*pi/180
    def rotate(x,y,z):return (round(x*cos(a)-y*sin(a),5),round(x*sin(a)+y*cos(a),5),z)
    k=rotate(-1.35,-2.05,2.55);f=rotate(1.6,-1.65,1.35);r=rotate(.8,1.2,2.4)
    return f'''
post(exposure=1,tonemap="aces",bloom=0.05,vignette=.11,grain=0,ao=.25,ao_radius=.026)
bg = box(20,0.01,10) | rot(0,0,{angle}) | move{rotate(0,2.7,2)} | mat("stage_bg",color=(.023,.029,.037),emissive=(.025,.03,.039),emissive_strength=1)
floor = box(16,16,.04,at=(0,0,-.02)) | mat("stage_floor",color=(.034,.035,.04),roughness=.91)
area_light("key",at={k},target=(0,0,1.15),color=(1,.89,.76),intensity=28,radius=.78,spread=115)
area_light("fill",at={f},target=(0,0,1),color=(.72,.84,1),intensity=18,radius=.9,spread=115)
area_light("rim",at={r},target=(0,0,1.15),color=(1,.58,.36),intensity=15,radius=.63,spread=100)
'''
def camera(angle,height,dist,focus,fov):
    a=angle*pi/180
    return f'camera(eye=({dist*sin(a):.6f},{-dist*cos(a):.6f},{height}),target=(0,0,{focus}),fov={fov})\n'

def posekeys(kind,pose):
    pre=PARAMS[kind]['prefix']
    return ''.join(f'key(node="{pre}_b_{name}",t=0,rot={tuple(r)})\n' for name,r in POSES[pose].items())

def previews(kind):
    out=HERE/kind;out.mkdir(exist_ok=True)
    source=build(kind)
    assert source.count('skin(')==source.count(' = ')
    (out/(kind+'.sculta')).write_text(source)
    # Stage all scene files as self-contained includes.
    h=PARAMS[kind]['height']
    for label,angle,dist,eye,focus,fov in [('front',0,4.55,h*.52,h*.50,27),('side',90,4.55,h*.52,h*.50,27),('back',180,4.55,h*.52,h*.50,27),('hero',-36,4.35,h*.5,h*.50,27),('face',-13,.89,h*.925,h*.925,27)]:
        pre=f'include "{kind}.sculta"\n'
        (out/(label+'.sculta')).write_text(pre+lighting(angle)+camera(angle,eye,dist,focus,fov))
    expr='shock_grief' if kind=='steve_nomad' else 'cruel_smirk'
    src=build(kind,{'expression':expr})
    (out/(expr+'_model.sculta')).write_text(src)
    (out/(expr+'.sculta')).write_text(f'include "{expr}_model.sculta"\n'+lighting(-9)+camera(-9,h*.925,.89,h*.925,27))
    pose='empty_palm' if kind=='steve_nomad' else 'royal_thumb_down'
    if kind=='red_king':
        (out/(pose+'.sculta')).write_text(f'include "{kind}.sculta"\n'+lighting(10)+posekeys(kind,pose)+f'camera(eye=(0.61,-3.1,{h*.68}),target=(.15,-.17,{h*.66}),fov=31)\n')
    else:
        (out/(pose+'.sculta')).write_text(f'include "{kind}.sculta"\n'+lighting(15)+posekeys(kind,pose)+camera(15,h*.68,3.4,h*.62,27))
    (out/'controls.json').write_text(json.dumps(dict(prefix=PARAMS[kind]['prefix'],controls=CONTROLS,expressions=EXPRS,poses=POSES,notes='Face controls regenerate geometry; bone poses use native DQS. Anchor transforms measured by rig local bones.'),indent=2))
    print(kind,len(source),source.count('skin('),source.count('bone('))
def blade():
    p=HERE/'steve_nomad'/'gladiator_blade.sculta'
    # Fictive decorative blunt fantasy stage prop. Simple non-function-specific
    # silhouette with cast/oxidized surfaces, no dimensions for real replicas.
    p.write_text('''units("m")
mat_def("sn_prop_steel",color=(.26,.245,.20),metallic=.8,roughness=.39,weathering=.3,weather_color=(.31,.19,.12),weather_scale=29)
mat_def("sn_prop_bronze",color=(.45,.285,.10),metallic=.72,roughness=.44)
mat_def("sn_prop_leather",color=(.08,.04,.020),roughness=.85,noise_scale=250,noise_color=.19)
sn_prop_edge = loft([(0.11,[(-.034,-.008),(-.018,-.02),(.018,-.02),(.034,-.008),(.034,.008),(.018,.020),(-.018,.020),(-.034,.008)]),(.29,[(-.037,-.006),(-.018,-.018),(.018,-.018),(.037,-.006),(.037,.006),(.018,.018),(-.018,.018),(-.037,.006)]),(.57,[(-.028,-.006),(-.015,-.014),(.015,-.014),(.028,-.006),(.028,.006),(.015,.014),(-.015,.014),(-.028,.006)]),(.64,[(-.006,-.003),(-.003,-.008),(.003,-.008),(.006,-.003),(.006,.003),(.003,.008),(-.003,.008),(-.006,.003)])]) | mat("sn_prop_steel")
sn_prop_pommel = sphere(.026,segs=16,rings=12) | scale(1,0.9,.9) | move(0,0,-.014) | mat("sn_prop_bronze")
sn_prop_grip = cyl(.021,.13,segs=20) | move(0,0,-.004) | mat("sn_prop_leather")
sn_prop_guard = box(.16,.045,.026) | move(0,0,.094) | mat("sn_prop_bronze")
''')
if __name__=='__main__':
    for kind in PARAMS:previews(kind)
    blade()
