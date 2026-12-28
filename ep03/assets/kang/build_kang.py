from pathlib import Path
import sys, re
from math import cos,sin,pi,hypot
from random import Random
here=Path(__file__).resolve().parent
root=here.parents[2]
original_path=sys.path[:]
sys.path.insert(0,str(root/'ep02/assets/human'))
from rebels import join,light
from human_body import build_body,tailoring,SIDES
from human_head import build_head,CONTROLS
sys.path[:]=original_path

POSES={'hands_back':{'head':[-5,0,0],'upperarm_l':[26,0,0],'upperarm_r':[26,0,0],
    'forearm_l':[4,-77,0],'forearm_r':[0,64,0],'hand_r':[0,21,0],'hand_l':[0,-14,0]},
    'palm':{'upperarm_r':[-90,12,0],'forearm_r':[-7,-3,0],'hand_r':[0,-90,-90]},
    'hit':{'head':[-18,0,35],'chest':[0,0,15]}}
DIGITS=('index','middle','ring','little','thumb')
# Right-hand local XYZ rotations. Reflect the rotations about X for the left.
for name,spread,curl,fold,thumb in [
    ('open',(-6,-2,2,6),(0,)*4,(0,)*4,((-9,0,0),(0,0,0))),
    ('relaxed',(-2,0,1,3),(9,13,18,24),(14,19,25,31),((7,5,0),(9,7,0))),
    ('fist',(0,)*4,(104,107,105,100),(118,120,119,116),((22,37,0),(42,-28,0))),
    ('grip',(0,)*4,(37,29,27,36),(42,49,48,35),((0,46,0),(10,-12,0)))]:
    pose=POSES[name]={}
    for s,h in SIDES:
        for i,f in enumerate(DIGITS):
            a,b=thumb if i==4 else ((spread[i],curl[i],0),(0,fold[i],0))
            for key,(x,y,z) in zip((f,f+'2'),(a,b)):
                pose[key+'_'+h]=[x,s*y,s*z]
POSES['hands_back'].update(POSES['relaxed'])
for i,f in enumerate(DIGITS[:4]):
    POSES['hands_back'][f+'_r']=[0,(53,63,48,44)[i],0]
    POSES['hands_back'][f+'2_r']=[0,(62,75,63,61)[i],0]
    POSES['palm'][f+'_r']=[(i-1.5)*6,-8,0]
POSES['hands_back'].update(thumb_r=[12,27,0],thumb2_r=[21,9,0])
GRIP_CENTER={'r':(-.0595,-.01285,-.0958),'l':(.0595,-.01285,-.0958)}

def gauntlet(b,s,h):
    # Keep the stock chains, dropping only their proxy meshes and skin bindings.
    suffix='_'+h
    proxies={'palm'+suffix}|{f+j+suffix for f in DIGITS for j in ('','0joint','1joint','2joint')}
    b.lines[:]=[line for line in b.lines if not any('kg_m_'+n+' ' in line or
                'part="kg_m_'+n+'"' in line for n in proxies)]
    b.names.difference_update('kg_m_'+n for n in proxies)
    hand='hand'+suffix
    arm='forearm'+suffix
    # Absolute millimetres, independent of the shared body's height multiplier.
    unit=1000*b.scale
    def point(x,y,z):
        return (s*x/unit,y/unit,z/unit)
    def oval(key,p,r,m='flex',bone=hand):
        b.ball(key+suffix,point(*p),tuple(v/unit for v in r),m,bone)
    def line(key,path,r,m='rubber',bone=hand):
        b.line(key+suffix,[point(*p) for p in path],r/unit,m,bone)
    def shell(key,rows,m='flex',bone=hand,p=.72,n=20,ridge=0):
        def power(v):
            return (1 if v>=0 else -1)*abs(v)**p
        rings=[]
        for z,x,y,d,w in sorted(rows):
            ring=[]
            for i in range(n):
                a=2*pi*i/n
                u,v=power(cos(a)),power(sin(a))
                X=x+d*u+ridge*max(0,u)*(1-abs(v))**3
                ring.append(f'({s*X/1000:.5f},{(y+w*v)/1000:.5f})')
            if s<0: ring.reverse()
            rings.append(f'({z/1000:.5f},['+','.join(ring)+'])')
        b.part(key+suffix,'loft(['+','.join(rings)+']) | smooth(angle=72)',m,bone)
    # Forearm-fixed overlap encloses the entire green loft even when the hand pivots.
    def wrist(z,r):
        return (z,332.5-.15*(z-872.8),-36.9+.13*(z-872.8),r,r)
    shell('bellows',[wrist(z,r) for z,r in [(837,19),(842,28),(848,34),(855,36),
          (865,36),(877,36),(886,34)]],'flex',arm,1,32)
    for i,z in enumerate((848,854,860)):
        _,x,y,r,_=wrist(z,34.2 if i==0 else 36)
        line('rib'+str(i),[(x+r*cos(j*pi/20),y+r*sin(j*pi/20),z)
             for j in range(41)],1.6,'armor',arm)
    shell('wrist',[wrist(z,r) for z,r in [(863,36),(864,39),(866,40),(883,41),(886,40),(887,38)]],
          'violet',arm,1,36)
    shell('lip',[wrist(z,r) for z,r in [(865,39),(866,40.6),(868,40.7),(869,40)]],'lilac',arm,1,36)
    shell('palm',[(771,340,-49.75,8,38),(773,340,-49.75,12,42),(780,340,-49.75,14,44),
          (795,340,-49.75,15,44),(820,339,-48,15,42),(839,336,-43,17,36),
          (854,333,-39,22,29),(873,332.5,-37,23,26)],p=.51,n=32)
    oval('thenar',(326,-73,826),(12,17,26))
    oval('heel',(329,-23,812),(6,13,30))
    for i in range(3):
        oval('web'+str(i),(339,-71+21.25*i,775),(8,7,10))
    for i,(r,x,m) in enumerate([(14,325,'violet'),(12.5,323.5,'lilac'),(11,322.5,'ice')]):
        oval('lens'+str(i),(x,-49.75,803),(2.1,r,r),m)
    rows=[(778,350,-49.75,3,31),(780,351,-49.75,5,38),(784,351,-49.75,6,40),
          (808,351,-49,7,39),(836,350,-44,6,31),(842,350,-42,5,26),(844,350,-42,3,24)]
    shell('gauntlet',rows,'violet',p=.38,n=32,ridge=5)
    for k in (-1,1):
        line('edging'+str(k+1),[(x+d+.4,y+k*w*.84,z) for z,x,y,d,w in rows],1.15,'lilac')
        line('flute'+str(k+1),[(x+d+5*(1-t)**3+.25,y+k*w*t,z)
             for (z,x,y,d,w),t in zip(rows,[.68,.65,.59,.29,.13,.1,.09])],.9,'crest')
    for i,f in enumerate(DIGITS):
        thumb=i==4
        y=(-81.6,-60.4,-39.1,-17.9,-69.3)[i]
        z=834.8 if thumb else 772.1
        length=(76,84,78,62,72.8)[i]
        mid=(44.7,49.6,45.9,36.3,34.7)[i]
        def at(t):
            if thumb:
                return (329.1-16.8*t/mid,y-25.8*t/mid) if t<=mid else (
                    312.3-11.2*(t-mid)/38.1,-95.1-10*(t-mid)/38.1)
            return 340.3-2.3*min(1,t/mid),y
        for j,bone in enumerate((f+suffix,f+'2'+suffix)):
            start,end=(mid,length) if j else (0,mid)
            w=(13 if thumb else 10.4) if not j else (11 if thumb else 9.8)
            v=(9 if thumb else 7.9) if j else w-.6
            key=f+str(j)
            profile=[(start-8,w*.53),(start-6,w*.84),(start-3,w*.98),(start,w),
                     (start+6,w),(end-8,v+.65),(end-4,v+.3)]
            profile+=([(end-2,v),(end-.6,v*.76),(end,v*.48)] if j else
                      [(end,v),(end+4,v*.83),(end+7,v*.46)])
            shell(key+'pad',[(z-t,*at(t),r*.83,r) for t,r in profile],'flex',bone)
            for k,t in enumerate((start+3,start+5.4)):
                x,q=at(t)
                line(key+'crease'+str(k),[(x-.83*w*(1-abs(a/10)**2.78)**.36,q+w*a/10,z-t)
                      for a in range(-8,9,2)],.52,'rubber',bone)
            a=start-3 if j else start+5
            c=end-2 if j else end+3
            def scale(t,r):
                x,q=at(t)
                size=w+(v-w)*(t-start)/(end-start)
                return (z-t,x+size*.69,q,4*r,size*r*.95)
            shell(key+'shield',[scale(t,r) for t,r in [(a,.58),(a+1.5,.93),(a+4,1),
                  (c-4,1),(c-1.5,.94),(c,.64)]],'violet',bone,.55,16,1.4)
            # Short contrasting bevel at the leading edge of each tile.
            x,q=at(c-2)
            line(key+'rim',[(x+.69*v+4.1+1.35*(1-abs(u))**3-.8*abs(u)**3,
                 q+v*u,z-c+2+abs(u)) for u in (-.76,-.5,-.25,0,.25,.5,.76)],.68,'crest',bone)
            if not j and not thumb:
                shell(key+'cap',[(z-t,351,y,d,w) for t,d,w in
                      [(-11,3,6),(-9,6,9),(-4,7,10),(3,6,10),(8,5,9),(10,3,6)]],
                      'crest',bone,.66,16,1)

portrait=dict(prefix='kg',head_height=.255,face_width=.150,jaw_width=.114,
    eye_size=.86,eye_tilt=0,chin=1.18,age_lines=0,skin_colour=(.30,.150,.092),iris_colour=(.046,.021,.013),
    freckles=0,brow_thickness=1.7,lip_colour=(.259,.108,.076),lip_fullness=1.24,
    smile_bias=.92,cheek_fullness=1.62,nose_width=1.28,beard=False)

def fracture(mat,patch,amount,point):
    mat('fracture',(.56,.83,.98),.29,',emissive=(.48,.84,1),emissive_strength=1.5')
    rng=Random(202)
    origin=(.555,149)
    def mix(a,b,t):
        return tuple(x+(y-x)*t for x,y in zip(a,b))
    def trace(name,points,start,end,width):
        progress=min(1,(amount-start)/(end-start))
        if progress<=0: return
        rows=[]
        for i in range(len(points)):
            t=min(i/(len(points)-1),progress)
            k=min(i,len(points)-2)
            u,z=mix(points[k],points[k+1],t*(len(points)-1)-k)
            dx=(points[k+1][0]-points[k][0])*68
            dz=points[k+1][1]-points[k][1]
            r=(width*(1-t)+.45*t)/hypot(dx,dz)
            rows.append([(u+sign*r*dz/68,z-sign*r*dx) for sign in (-.5,.5)])
            if t>=progress: break
        for label,f,lift,m in [('edge_',2.2,1.08,'fracture'),('crack_',.98,1.34,'rubber')]:
            grid=[]
            for pair in rows:
                a,b=pair
                grid.append([point(68*u,z,lift) for u,z in [mix(a,b,.5-f/2),mix(a,b,.5+f/2)]])
            patch(label+name,grid,m,th=.15)
    ends=[(1,160),(.71,211),(-.68,199),(-.45,123),(.52,78),(.91,112),(.79,175),(.12,90),(-.24,156)]
    for j,end in enumerate(ends):
        points=[origin]
        for i in range(1,13):
            u,z=mix(origin,end,i/12)
            points.append((u+rng.uniform(-.024,.024),z+rng.uniform(-1.7,1.7)) if i<12 else end)
        if j<5:
            trace('star'+str(j),points[:3],0,.35,1.22)
        branch=points[2:] if j<5 else points
        trace('ray'+str(j),branch,.35,.70,1)
        for k in (4,7):
            a,b=points[k]
            side=(-1)**(j+k)
            trace(f'fork{j}_{k}',[(a,b),(a+.046*side,b+4),(a+.038*side,b+6),(a+.103*side,b+10)],.35+.35*k/12,.7,.68)
    for j in range(8):
        trace('ring'+str(j),[(origin[0]+.19*cos(t),149+12*sin(t)) for t in [j*pi/4+i*.14 for i in range(6)]],.7+.018*j,.98,.69)
    for j,(u,z) in enumerate(((.445,154),(.65,144),(.49,139))):
        t=min(1,(amount-.69-.08*j)/.11)
        if t>0:
            patch('crack_chip'+str(j),[[point(68*(u-.033+t*(x+.033)*1.8),z-2+t*(y+2)*1.55,1.61) for x,y in row] for row in
                  [[(-.033,-2),(.017,-1)],[(.012,3),(.025,1)]]],'exposed',th=.21)

def suit(b,power):
    panel,strip,dial=tailoring(b,'lilac')
    def rigid(base,bone):
        b.surfaces[base]=(b.surfaces[base][0],bone)
    rigid('torso','chest')
    yoke(b)
    weave(b,'torso',range(990,1291,50),range(-5,6),.277,'chest')
    for s,h in SIDES:
        def plate(name,rows,d=8,m='violet',t=6,n=8):
            panel(name+h,base,[(z,*sorted((s*a,s*c))) for z,a,c in rows],m,d,t,n)
        def seam(name,path,d=12,r=1.8,m='lilac'):
            strip(name+h,base,[(s*a,z) for a,z in path],r,d,m)
        base='torso'
        for j,a in enumerate((.26,.53,.98)):
            keys=[(a,965),(a+.09,1060),(a+.32,1150),(a+.51,1280)]
            plate('sash'+str(j),[(z,u-.045,u+.045) for u,z in keys],5,'violet',4,4)
            seam('sash_edge'+str(j),[(u-.04,z) for u,z in keys],7,1,'lilac')
        base='arm_'+h
        rigid(base,'upperarm_'+h)
        weave(b,base,range(1100,1351,50),range(-2,5),.75,'upperarm_'+h)
        plate('bicep',[(1081,1.32,1.58),(1112,.37,2.53),(1170,.24,2.62),(1192,.82,2.03)],7)
        plate('bicep_inset',[(1097,1.31,1.58),(1120,.59,2.3),(1164,.43,2.38),(1181,.89,2)],11,'crest',3)
        for j,z in enumerate((1198,1230,1262)):
            plate('band'+str(j),[(z,-1.43,4.83),(z+19,-1.43,4.83)],7,'violet',5,28)
            seam('trim'+str(j),[(u,z+16) for u in (-1.43,0,1.5,3,4.83)],10,1.6)
        rigid(base,'forearm_'+h)
        joint='forearm_'+h
        x=s*(.215/b.scale+62)
        b.ball('elbow_'+h,(x,0,1027),(44,44,44),'rubber',joint)
        # The spherical ribs tuck into both cuffs at deep flexion.
        b.surface('sleeve_'+h,[(1027+v,x-.17*v*s,.13*v,r,r) for v,r in
                  [(-54,37),(-40,43),(-20,45),(0,46),(20,42),(40,29),(54,12)]],'rubber',joint)
        for j in range(5):
            z=989+j*14
            b.line('flex'+str(j)+h,[b.surfaces['sleeve_'+h][0](z,i*pi/16,1) for i in range(33)],2,'armor',joint)
        b.ball('elbow_rim_'+h,(x+s*40,6,1027),(10,31,32),'lilac',joint)
        b.ball('elbow_cap_'+h,(x+s*43,6,1027),(10,28,29),'violet',joint)
        plate('vambrace',[(788,-1.4,4.8),(946,-1.4,4.8),(1000,-.3,3.22)],8,'violet',8,20)
        plate('keel',[(801,.48,.64),(954,.14,1.17),(985,.53,.7)],14,'violet')
        for j,a in enumerate((.18,1.12)):
            seam('trace'+str(j),[(a,818),(a,950)],14,1.15,'ice')
        for j,z in enumerate((796,944)):
            seam('cuff'+str(j),[(-1,z),(1,z),(3,z),(5,z)],13,2)
        gauntlet(b,s,h)
        base='leg_'+h
        rigid(base,'thigh_'+h)
        plate('thigh',[(541,1.26,1.63),(612,.76,2.25),(809,.58,2.44),(865,1.1,2.13)])
        seam('thigh_edge',[(1.26,541),(.76,612),(.58,809),(1.1,865)],12)
        rigid(base,'shin_'+h)
        plate('knee',[(407,-.18,.18),(467,-1.12,1.12),(518,-.66,.66)],13,'violet',9)
        seam('kneeV',[(-.91,472),(0,427),(.91,472)],18,1.35,'ice')
        base='boot_'+h
        rigid(base,'shin_'+h)
        plate('greave',[(106,-.64,.64),(345,-1.31,1.31),(423,-1,1)],6,'violet',7,12)
        seam('chevron',[(-1,399),(0,323),(1,399)],11,3)
        seam('shinlight',[(0,154),(0,313)],11,1.35,'ice')
        rigid(base,'foot_'+h)
        plate('toe',[(30,-1,1),(57,-.9,.9),(75,-.56,.56)],5)
        rigid('torso','chest')
    rigid('torso','pelvis')
    panel('belt','torso',[(920,-3.14,3.14),(980,-3.14,3.14)],'violet',23,7,32)
    for j,z in enumerate((924,976)):
        strip('welt'+str(j),'torso',[(a,z) for a in range(-3,4)],2,28)
    for j,(w,m) in enumerate(((.34,'lilac'),(.30,'armor'),(.22,'crest'))):
        panel('lock'+str(j),'torso',[(915,-w*.5,w*.5),(930,-w,w),(966,-w,w),(984,-w*.6,w*.6)],m,31+5*j,5)
    def gorget(z,a,d=0):
        radius=73+(z-1350)*.085+d
        return radius*sin(a),8-radius*cos(a),z
    b.surfaces['gorget']=(gorget,'chest')
    for j,(lo,hi,top) in enumerate(((.47,2.39,1438),(2.44,2*pi-2.44,1425),(2*pi-2.39,2*pi-.47,1438))):
        edge=[(lo+.32,top-27),((lo+hi)/2,top),(hi-.32,top-13)]
        panel('collar'+str(j),'gorget',[(1348,lo,hi),(1394,lo+.06,hi-.06),(top-27,lo+.32,hi-.32),
              (top-13,(lo+hi)/2-.18,hi-.32),(top,(lo+hi)/2-.03,(lo+hi)/2+.03)],'violet',0,8,14)
        strip('collarlip'+str(j),'gorget',edge,2,4)
        strip('collar_inset'+str(j),'gorget',[(u,z-13) for u,z in edge],2.6,4,'violet')
    bounds=[1206,1169,1114,1079,1044,1010,976]
    for j,(hi,lo) in enumerate(zip(bounds,bounds[1:])):
        rigid('torso','chest' if j<2 else 'spine')
        a=(31-1.8*j)/b.surfaces['torso'][0](lo,pi/2)[0]
        for k,m in enumerate(('armor','lilac','violet','crest')):
            w=a*(1,.98,.90,.65)[k]
            z=lo+1+k*2
            t=hi-1-k*2
            panel(f'core_{j}_{k}','torso',[(z,-w*.68,w*.68),(z+6,-w,w),(t-5,-w,w),(t,-w*.78,w*.78)],m,11+3*k,3,6)
        if j==1:
            panel('core_slot','torso',[(lo+3,-.034,.034),(hi-3,-.034,.034)],'pilot',23,2,4)
        if j<5:
            strip('core_gap'+str(j),'torso',[(-a*.72,lo),(a*.72,lo)],1.25,16,'gap')

def weave(b,base,levels,columns,step,bone):
    at=b.surfaces[base][0]
    for i in columns:
        for j,z in enumerate(levels):
            if z+(i%2)*25>1321: continue
            for k,(f,r,m) in enumerate(((.96,.83,'etch'),(.73,.52,'thread'))):
                path=[]
                points=[(2,0),(1,1),(-1,1),(-2,0),(-1,-1),(1,-1),(2,0)]
                for (x,y),(u,v) in zip(points,points[1:]):
                    for l in range(4):
                        a=(i+f*(x+(u-x)*l/4)/3)*step
                        h=z+(i%2)*25+f*(y+(v-y)*l/4)*25
                        path.append(at(min(h,1346),a,1))
                b.line(f'hex_{base}_{i+5}_{j}_{k}',path+[path[0]],r,m,bone)

def yoke(b):
    def face(t,a,d=0):
        c=cos(a)
        x=(85+141*t)*sin(a)
        y=-(84+59*t+17*sin(pi*t))*c
        z=1399-32*t-(27+145*t)*abs(c)**1.65+24*sin(pi*t)
        return x+d*sin(a)*.6,y-d*c,z+d*(1-.54*abs(c))
    def band(name,lo,hi,d,m,th,a=-pi,end=pi,n=72):
        grid=[]
        for f in (0,.08,.32,.6,.92,1):
            row=[b.point(face(lo+(hi-lo)*f,a+(end-a)*j/n,d-(1 if f in (0,1) else 0))) for j in range(n+1)]
            grid.append('['+','.join(row)+']')
        b.part(name,'sheet(['+','.join(grid)+f'],t={th/1000}) | smooth(angle=52)',m,'chest')
    band('yoke',0,1,0,'armor',10)
    for j,(u,v,m,d) in enumerate([(0,.11,'crest',6),(.13,.67,'violet',6),(.69,.73,'lilac',8),
                                   (.74,.89,'crest',9),(.90,.99,'violet',5)]):
        band('rim'+str(j),u,v,d,m,5)
    for j,(w,m,d) in enumerate([(.232,'lilac',11),(.216,'armor',13),(.19,'violet',15)]):
        band('sternum'+str(j),.16,.97,d,m,3,-w,w,10)
    for s,h in SIDES:
        for j,t in enumerate((.25,.32,.55,.61)):
            b.line(f'engrave{j}{h}',[face(t,s*(.24+i*.047),9) for i in range(25)],.94,'armor','chest')
        for j,a in enumerate((.21,.88,1.46,2.34)):
            b.line(f'joint{j}{h}',[face(t,s*(a+.09*t),9) for t in (.14,.3,.5,.67)],1.3,'armor','chest')
            b.line(f'bolt{j}{h}',[face(.43+.036*sin(i*pi/3),s*(a+.11+.032*cos(i*pi/3)),10) for i in range(7)],1.55,'lilac','chest')

def body_text(power=.5):
    palette=dict(materials,gap=f'color=(.02,.018,.06),emissive=(.14,.69,1),emissive_strength={power**5*4}',pilot=f'color=(.012,.035,.065),emissive=(.12,.52,1),emissive_strength={power*(2+6*power)}')
    raw=build_body(dict(prefix='kg',height=1.88,shoulder_width=.43,waist=.29,hip=.33,
        limb_thickness=1.12,materials=palette,suit=lambda b:suit(b,power)))
    # Replace the blended arm loft at the elbow. The distance weights otherwise
    # pull the inner sleeve across the joint at 77 degrees of forearm flexion.
    for h in 'lr':
        name='kg_m_arm_'+h
        start=raw.index(name+' = ')
        end=raw.index('\n',raw.index('\n',start)+1)
        loft,skin=raw[start:end].splitlines()
        rings=re.findall(r'\(([.0-9]+),\[[^]]+\]\)',loft)
        data=re.findall(r'\([.0-9]+,\[[^]]+\]\)',loft)
        pieces=[]
        for bone,keep in [('upperarm',lambda z:z>=1.14),('forearm',lambda z:z<=1.16)]:
            label=name if bone=='upperarm' else 'kg_m_inner_'+h
            rows=','.join(row for row,z in zip(data,rings) if keep(float(z)))
            pieces.extend([loft[:loft.index('[')+1].replace(name,label)+rows+loft[loft.rindex(']'):],
                 f'skin(part="{label}",bones=["kg_b_{bone}_{h}"],max_influences=1,skinning="dqs")'])
        raw=raw[:start]+'\n'.join(pieces)+raw[end:]
    return re.sub(r'(-?\d+\.\d{4})\d+',r'\1',raw)

views={'body_front':((-.35,-4.35,.75),.94,27),'hands_back':((1.32,2.12,1.25),1.35,26),
       'hero':((.97,-1.39,1.435),1.486,28)}
views.update({k:((0,-.89,1.729),1.693,26) for k in ('face_calm','face_crack')})
def preview(name):
    eye,z,fov=views[name]
    lights=light.replace('cs_', 'kg_').replace('1,0.91,0.84','0.73,0.86,1').replace('0.76,0.85,1','1,0.78,0.58')
    lights=lights.replace('1,0.78,0.58','0.76,0.79,1').replace('0.55,0.76,1','1,0.47,0.22').replace('intensity=6,','intensity=14,').replace('0.16,0.16,0.16','0.018,0.024,0.041').replace('bloom=0,','bloom=.1,')
    lights+='area_light("strip",at=(-.72,-.28,2.6),target=(0,0,1.45),color=(.8,.78,1),intensity=5,radius=.42,spread=105)\n'
    if name=='hands_back':
        lights=lights.replace('0,2,1','0,-2,1').replace(',-2.1',',2.1').replace(',-1.8',',1.8').replace(',0.85,2',',-0.85,2')
    pose={} if name=='body_front' else POSES['hands_back']
    if name=='hero': pose=dict(pose,head=[-6,0,27])
    if name.startswith('face_'):
        pose={'head':[-3,0,20 if name=='face_crack' else 0]}
    keys=''.join(f'key(node="kg_b_{k}",t=0,rot={tuple(v)})\n' for k,v in pose.items())
    return 'include "kang.sculta"\n'+lights+keys+f'camera(eye={eye},target=(0,0,{z}),fov={fov})\n'

def textures():
    import numpy as np
    from PIL import Image, ImageDraw
    tile=Image.new('L',(1024,1024),205)
    draw=ImageDraw.Draw(tile)
    dx,dy=1024/26,1024/16
    for i in range(-1,28):
        for j in range(-1,17):
            x,y=i*dx,(j+(i%2)*.5)*dy
            for r in (.99,.78,.57):
                poly=[(round(x+dx*r*u/3),round(y+dy*r*v/2)) for u,v in
                      [(2,0),(1,1),(-1,1),(-2,0),(-1,-1),(1,-1),(2,0)]]
                draw.line(poly,105,2)
                draw.line([(a,b-1) for a,b in poly],242,1)
    h=np.asarray(tile,dtype=float)
    n=[(np.roll(h,1,i)-np.roll(h,-1,i))*.004 for i in (1,0)]
    normal=np.stack([*n,np.ones_like(h)],axis=2)
    normal/=np.linalg.norm(normal,axis=2,keepdims=True)
    Image.fromarray((127.5+127.5*normal).astype('uint8')).save(here/'hexkang_nrm.png')
    h+=np.random.default_rng(202).integers(-1,2,h.shape)
    Image.fromarray(h.astype('uint8')).convert('RGB').save(here/'hexkang_col.png')

def helmet(line,patch,loft):
    shell=[(62,42,58,1.22),(80,51,76,.86),(106,64,88,.91),
           (140,75,97,.98),(183,76,100,.97),(207,75,98,.83),
           (219,75,96,.63),(226,74,94,.36),(228,74,93,.006),
           (244,71,87,.006),(262,64,77,.006),(279,52,61,.006),
           (291,36,42,.006),(298,17,20,.006),(300,2,3,.006)]
    rows=[]
    for z,w,d,a in shell:
        rows.append([(w*sin(t),9-d*cos(t),z) for t in [a+(2*pi-2*a)*i/48 for i in range(49)]])
    patch('helm',rows,'violet',th=5)
    # Longitudinal vanes, separated by ink-coloured channels.
    for i in range(-3,4):
        grid=[]
        for j in range(25):
            t=-.07+3.36*j/24
            row=[]
            for k in (-.46,-.39,0,.39,.46):
                a=(i+k)*.38
                r=cos(a)*(1.01 if abs(k)>.4 else 1.045)
                row.append((76*sin(a),9-94*cos(t)*r,232+70*sin(t)*r))
            grid.append(row)
        patch('crown'+str(i+3),grid,'violet' if i else 'crest',th=3)
        line('crown_cut'+str(i+3),[r[0] for r in grid],.86,'armor')
    patch('crest',[[(-w,y,z),(0,y-2,z),(w,y,z)] for w,y,z in
          [(9,-91,231),(13,-90,240),(20,-81,266),(17,-56,286),(10,-21,302)]],'violet',th=3)
    for s,h in SIDES:
        line('crestedge_'+h,[(s*x,y,z) for x,y,z in [(8,-94,234),(12,-94,241),(19,-84,266),(17,-58,286),(10,-24,302)]],1.36,'lilac')
        line('flange_'+h,[(s*x,y,z) for x,y,z in [(17,-89,228),(26,-85,231),(36,-67,260),(40,-44,277)]],2,'crest')
    line('browbar',[(-12,-94,228),(12,-94,228)],1.65,'ice')
    for s,h in SIDES:
        path=[(0,-71,72),(17,-69,73),(32,-60,82),(47,-51,103),
              (59,-48,138),(61,-49,184),(55,-59,204),(54,-61,212),
              (48,-68,211),(34,-80,222),(19,-86,224),(0,-87,224)]
        path=[(s*x,y,z) for x,y,z in path]
        line('frame_'+h,path,4.2,'armor')
        line('bead_'+h,[(x,y-3.65,z) for x,y,z in path],.98,'lilac')
        patch('strap_'+h,[[path[j],rows[j][0 if s>0 else -1]] for j in range(1,6)],'violet',th=4)
        for i,(x,y,w,d,m) in enumerate([(76,-14,12,13,'violet'),(79,-28,9,4,'armor'),(80,-33,4,2,'ice')]):
            def ring(f):
                return [(s*x+w*u*f,y+d*v*f) for u,v in [(-1,-.7),(-.7,-1),(.7,-1),(1,-.7),(1,.7),(.7,1),(-.7,1),(-1,.7)]]
            loft(f'earblock{i}_{h}',[(153+z*(1-i*.13),ring(f)) for z,f in [(-33,.68),(-29,1),(29,1),(33,.68)]],m)
    patch('chinplate',[[(-w,y+3,z),(0,y,z),(w,y+3,z)] for w,y,z in
          [(10,-58,60),(24,-66,66),(18,-74,73),(11,-75,76)]],'violet',th=4)
    loft('cowl',[(z,[(w*sin(j*pi/24),4-d*cos(j*pi/24)) for j in range(48)])
          for z,w,d in [(-15,76,82),(10,66,74),(26,55,62),(52,52,58),(75,47,58),(85,42,51)]],'armor','neck')
    for i in range(8):
        z=14+i*8
        line('neckrib'+str(i),[((54+max(0,26-z))*sin(j*pi/24),4-(62+max(0,26-z))*cos(j*pi/24),z) for j in range(49)],4.4,'armor','neck')

def portrait_head(controls,crack,opened,glow=.5):
    from human_head import g
    drop=17*controls.get('jaw_open',0)*(1-controls.get('lips_closed',0))
    def style(mat,loft,line,section,depth,rng,patch):
        helmet(line,patch,loft)
        if opened>=1: return
        mat('circuit',(.25,.8,1),.32,f',emissive=(.25,.8,1),emissive_strength={3.6*glow*(1-opened)}')
        mat('exposed',portrait['skin_colour'],.61)
        def point(x,z,lift=.97):
            # Keep the fracture fork clear of the recessed mouth as the jaw drops.
            if lift>1 and 87<z<131:
                half=23+5*controls.get("mouth_wide",0)-10*controls.get("mouth_round",0)+3*controls.get("smile",0)
                margin=(half+3)*min(1,(131-z)/10,(z-87)/7)
                if abs(x)<margin: x=(1 if x>=0 else -1)*(margin+.12*abs(x))
            a,f,_=section(z)
            x=max(-a*.86,min(a*.86,x))
            d=depth(x,z)-drop*.1*g(z-87,16)*g(x,29)
            if z<110:
                d-=(f-40)*.10*(1-g(x,25))*g(z-73,14)*(1-(x/a)**2)**.5
            return x,-d-lift,z-drop*.65*g(z-78,18)
        for s,h in SIDES:
            def route(name,keys,r=.46):
                path=[]
                for (x,z),(u,v) in zip(keys,keys[1:]):
                    n=int(hypot(u-x,v-z)/1.65)+1
                    path.extend(point(s*(x+(u-x)*j/n),z+(v-z)*j/n) for j in range(n))
                path.append(point(s*u,v))
                line('circuit_'+name+h,path,r,'circuit')
            up=controls.get('brow_up',0)*6+controls.get('brow_worry',0)*5
            route('arch',[(28,230),(28,205+up),(12,189+up),(9,184+up),(6,187+up),(0,188+up)])
            route('rail',[(33,230),(33,201+up),(38,196+up),(38,189+up)],.68)
            route('brow',[(33,201+up),(44,201+up),(54,191+up)])
            route('step',[(52,216),(52,205),(57,200),(57,193)])
            route('bracket',[(59,155),(55,151),(51,155),(42,155),(42,134)],.76)
            route('jaw',[(42,134),(38,130),(38,115),(34,111),(34,104),(20,90),(16,90),(16,80)])
            route('chin',[(16,87),(12,87),(9,90),(0,90)])
            route('spur',[(13,85),(13,82),(10,79)])
        if crack: fracture(mat,patch,crack,point)
    raw=build_head(dict(portrait,controls=controls,hair_style=style))
    out=[]
    for row in raw.splitlines():
        if re.search(r'kg_m_(arc\d|lash|ear_|concha_|helix_|fold_)',row): continue
        if opened<1 and re.search(r'kg_m_(iris_|gold_|black_|rim_|catch)',row): continue
        row=row.replace('kg_a_gold','kg_a_amber').replace('kg_m_gold','kg_m_amber')
        if row.startswith('kg_m_brow_'):
            # Compress the ridge toward the upper lid and soften its silhouette.
            def ridge(match):
                x,y,z=map(float,match.groups())
                return f'({x:.6f},{y+.00028:.6f},{z-.002:.6f})'
            row=re.sub(r'\(([-.0-9]+),([-.0-9]+),([-.0-9]+)\)',ridge,row)
        if row.startswith('mat_def'):
            key=row.split('"')[1][5:]
            if key=='glint': row=row.split(',emissive')[0]+')'
            if opened<1 and key in ('skin','flush','shade','nostril','brow','upper','lower','sclera'):
                eye=key=='sclera'
                f={'upper':.72,'lower':.94,'nostril':.09,'brow':.82}.get(key,1)
                blue=(.85,.95,1) if eye else (.05,.16,.62)
                col=tuple(round(a*f*(1-opened)+b*opened,4) for a,b in zip(blue,portrait['skin_colour']))
                strength=(5*glow if eye else .35*f)*(1-opened)
                row=f'mat_def("kg_a_{key}",color={col},roughness=.54,emissive={blue},emissive_strength={strength})'
        out.append(row)
    return '\n'.join(out)

materials=dict(flex='color=(.055,.035,.075),roughness=.62',
    fabric='color=(.05,.27,.11),roughness=.5,metallic=.15,base_color_tex="hexkang_col.png",normal_tex="hexkang_nrm.png",normal_scale=.55',
    armor='color=(.042,.017,.082),roughness=.42,metallic=.4',
    rubber='color=(.009,.004,.019),roughness=.66',
    violet='color=(.17,.08,.34),roughness=.30,metallic=.75',
    crest='color=(.24,.12,.44),roughness=.28,metallic=.68',
    lilac='color=(.44,.29,.68),roughness=.26,metallic=.7',
    etch='color=(.014,.083,.04),roughness=.54',
    thread='color=(.12,.39,.19),roughness=.45',
    ice='color=(.15,.55,1),emissive=(.25,.8,1),emissive_strength=2.2')

if __name__=='__main__':
    sys.path.insert(0,str(here))
    from character import build
    textures()
    src=build({})
    (here/'kang.sculta').write_text(src)
    (here/'preview_body.sculta').write_text(preview('body_front'))
    print(len(src),len(src.splitlines()),src.count('bone('),src.count('skin('))

