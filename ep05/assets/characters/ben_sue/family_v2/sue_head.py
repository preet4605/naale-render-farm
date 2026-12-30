"""Parametric portrait. All sculpt calculations in mm, output in metres."""
from math import sin, cos, exp, sqrt, pi, radians
from random import Random

CONTROLS = 'jaw_open mouth_wide mouth_round lips_closed smile sad brow_up brow_worry blink_l blink_r tear look_left look_right look_up look_down'.split()
ACTING = ('brow_raise_l brow_raise_r brow_angry squint_l squint_r wide_eyes '
          'smirk_l smirk_r sneer_l sneer_r lip_press').split()
CONTROLS.extend(ACTING)

def sample(keys, time):
    """Piecewise linear, sparse tracks. Hold endpoints."""
    values = {}
    for name in CONTROLS:
        points = sorted((t, d[name]) for t, d in keys if name in d)
        if not points:
            continue
        a, b = points[0]
        for c, d in points[1:]:
            if time <= c:
                b += (d-b)*max(0,(time-a)/(c-a))
                break
            a, b = c, d
        values[name] = b
    return values

def curve(table, z):
    for i, (b, *end) in enumerate(table[1:]):
        if z <= b:
            a,*start = table[i]
            u = max(0,(z-a)/(b-a))
            l,*prev = table[max(i-1,0)]
            r,*after = table[min(i+2,len(table)-1)]
            return [x+(y-x)*u*u*(3-2*u)+(b-a)*u*(1-u)*(
                (1-u)*(y-p)/(b-l)-u*(q-x)/(r-a))
                for x,y,p,q in zip(start,end,prev,after)]
    return table[-1][1:]

def g(x,w):
    return exp(-(x/w)**2)

def num(x):
    return '0' if abs(x)<.0000005 else ('%.6f'%x).rstrip('0').rstrip('.')

def vec(v):
    return '('+','.join(map(num,v))+')'

def build_head(params):
    p = params.get
    prefix = p('prefix','cs')+'_'
    k = p('head_height',.224)/.224
    w = p('face_width',.139)/.139
    jaw = p('jaw_width',.09588)/.102
    controls = dict.fromkeys(CONTROLS,0.)
    controls.update(sample(p('keys',[]),p('time',0)))
    controls.update(p('controls',{}))
    if set(controls)!=set(CONTROLS) or any(not 0<=x<=1 for x in controls.values()):
        raise ValueError('Unknown control or value outside [0,1]')
    c = controls.__getitem__
    opening = c('jaw_open')*(1-c('lips_closed'))
    drop = 17*opening
    wide,rounding = c('mouth_wide'), c('mouth_round')
    smile,sad = c('smile'),c('sad')
    half = 23+5*wide-10*rounding+3*smile
    skin = p('skin_colour',(.76,.545,.43))
    iris = p('iris_colour',(.17,.16,.075))
    out = ['units("m")']
    emit = out.append
    rng = Random(41)
    names = set()
    def pt(x,y,z):
        return vec((x*w*.001,y*k*.001,z*k*.001))
    def bone(name,at,to,parent=None):
        tail = f',parent="{prefix}b_{parent}"' if parent else ''
        emit(f'bone(name="{prefix}b_{name}",at={pt(*at)},to={pt(*to)}{tail})')
    bone('neck',(0,0,0),(0,0,124))
    bone('head',(0,0,124),(0,0,293),'neck')
    bone('jaw',(0,-9,150),(0,-76,83),'head')
    sides = [(-1,'l'),(1,'r')]
    for s,h in sides:
        bone('eye_'+h,(31*s,-64,176),(31*s,-80,176),'head')
    def mat(name,col,rough=.5,extra=''):
        emit(f'mat_def("{prefix}a_{name}",color={vec(col)},roughness={rough}{extra})')
    def part(name,expr,material,parent='head'):
        assert name not in names,name
        names.add(name)
        n = prefix+'m_'+name
        emit(f'{n} = {expr} | mat("{prefix}a_{material}")')
        emit(f'skin(part="{n}",bones=["{prefix}b_{parent}"],max_influences=1,skinning="dqs")')
    def ball(name,xyz,r,material,parent='head',seg=16):
        part(name,f'sphere(0.001,segs={seg}) | scale{vec((r[0]*w,r[1]*k,r[2]*k))} | move{pt(*xyz)} | smooth(angle=75)',material,parent)
    def loft(name,rings,material,parent='head'):
        data = ','.join('('+num(z*.001*k)+',['+','.join(vec((x*.001*w,y*.001*k)) for x,y in row)+'])' for z,row in rings)
        part(name,'loft(['+data+']) | smooth(angle=68)',material,parent)
    def patch(name,rows,material,parent='head',th=.28):
        data = ','.join('['+','.join(pt(*a) for a in row)+']' for row in rows)
        part(name,'sheet(['+data+'],t='+num(th*.001*k)+') | smooth(angle=65)',material,parent)
    def line(name,path,r,material,parent='head'):
        part(name,'tube(['+','.join(pt(*v) for v in path)+'],r='+num(r*.001*k)+',segs=8) | smooth(angle=75)',material,parent)
    mat('skin',skin,.59,',skin_pores=0.16,noise_scale=380,noise_color=0.045,sss=0.22,sss_color=(0.86,0.42,0.30)')
    mat('flush',tuple(t*f for t,f in zip(skin,(.99,.81,.81))))
    mat('shade',tuple(t*f for t,f in zip(skin,(.82,.74,.7))))
    mat('nostril',tuple(t*f for t,f in zip(skin,(.46,.36,.34))),.62)
    mat('speck',tuple(t*f for t,f in zip(skin,(.94,.913333,.90))),.55)
    mat('sclera',(.66,.60,.56),.08)
    mat('rim',(.039,.043,.022),.08)
    mat('iris',iris,.08)
    mat('gold',(.245,.143,.041),.08)
    mat('black',(.005,.003,.002),.08)
    mat('glint',(.99,1,1),.08,',emissive=(1,1,1),emissive_strength=1.4')
    mat('hair',(.061,.029,.018),.58)
    mat('brow',(.086,.043,.023),.6)
    # z, transverse radius, front depth, back depth
    # One uninterrupted loft. Spread the submental turn over 15 mm (61–76).
    profile = [(0,46,43,55),(19,40,39,52),(52,37,37,51),(61,37,41,51),
        (65,37.3,46,51.5),(69,38,52.5,52),(73,39,60,53),(76,40,66,54),
        (84,43,79,58),(94,48,82,65),
        (110,55,82,73),(128,63,80,83),(151,71,78,94),(170,70,77,99),
        (191,68,81,100),(211,69,79,97),(232,68,72,91),(249,64,61,82),
        (266,54,45,67),(284,36,25,46),(291,18,7,26),(293,2,-8,12)]
    def section(z):
        a,f,b=curve(profile,z)
        return a*(1+(jaw/w-1)*g(z-97,25)),f,b
    acting=max(map(c,ACTING))
    press=c('lip_press')
    gap=drop+.45*(1-press)
    # Use the same per-side half-width for lip surfaces and the skin cutout.
    widths=[half+5*c('smirk_'+h) for _,h in sides]
    cheek=[3*c('squint_'+h)+2.5*c('smirk_'+h) for _,h in sides]
    wings=[2*c('sneer_'+h) for _,h in sides]
    def seam(u):
        h='l' if u<0 else 'r'
        lift=(5*c('smirk_'+h)-1.5*press)*u*u
        return lift+(111+0.51*g(abs(u)-.32,.23)+(5*smile*(1+p('smile_bias',0)*u)-4*sad-1)*u*u)
    def depth(x,z,sec=None):
        side=x>0
        x=abs(x)
        a,f,b=sec or section(z)
        co=sqrt(max(0,1-(x/a)**2))
        d=(f-b)/2+(f+b)*co/2
        d+=co*(1-co)*34*g(z-162,68)
        d+=p('chin',1)*2.9*g(x,15)*g(z-90,9)
        # Anatomical malar apex, infraorbital plane and gentle submalar hollow.
        d+=p('cheek_fullness',1.35)*6.0*g(x-43,18)*g(z-156-cheek[side],15)
        d-=1.7*g(x-43,13)*g(z-128,12)
        d+=2.1*g(x-23,13)*g(z-133,18)
        d-=6.2*g(x-31,17)*g(z-176,10)
        d+=2*g(x-29,20)*g(z-191,7)
        n=x/p('nose_width',1)
        v=182-(182-z)/p('nose_length',1)
        d+=g(n,7.9)*(14*g(v-158,24)+15*g(v-144,7.5))
        v-=wings[side]*min(1,n/4)/p('nose_length',1)
        d+=8.4*g(n-10,5.3)*g(v-139,5.2)+4.7*g(n,3.1)*g(v-136,4.8)
        d-=3.1*g(n-7.65,3.5)*g(v-136-.13*(n-7.65),1.55)
        d+=1.0*g(x-3.0,2.0)*g(z-126.5,6.8)-.62*g(x,2.4)*g(z-126,6.8)
        d+=3.3*g(x,23)*g(z-114,15)
        d-=.8*g(x,17)*g(z-98,6)
        return d
    def snarl(u):
        # Smooth peak at the canine, zero slope at the centre and corner.
        return 3*c('sneer_l' if u<0 else 'sneer_r')*sin(pi*u)**2
    def recess(x,z):
        half=widths[x>0]
        if drop<.5 or abs(x)>=half or not 88<z<119:
            return 0
        u=x/half
        m=4*max(0,1-u*u)**.72
        top=seam(u)
        base=top-gap*(1-u*u)**.82
        r=min(1,max(0,min(half-3-abs(x),top+snarl(u)+m-z,z-base+m)/3))
        return 17*r*r*(3-2*r)
    outer=[102,105,109,*range(114,175,5),177]
    angles=[i*pi/144 for i in range(-80,81)]+[s*a*pi/180 for a in outer for s in (-1,1)]+[pi]
    zs=[0,12,25,45,52,56,59,*range(61,78),80,83,86,90,93]+list(range(96,197,2))+list(range(197,271,4))+[273,277,281,284,287,289,291,292,293]
    # Submillimetre samples along the indented nasal floor.
    angles=sorted(angles+[(i+.5)*pi/144 for i in range(-10,10)])
    zs=sorted(zs+[132+i*.5 for i in range(16) if i%4])
    rings=[]
    for z in zs:
        sec=section(z)
        a,f,b=sec
        row=[]
        for t in angles:
            x=a*sin(t)
            d=depth(x,z,sec) if cos(t)>0 else (f-b)/2+(f+b)*cos(t)/2
            if z<110 and cos(t)>0:
                d-=(f-40)*.10*(1-g(x,25))*g(z-73,14)*cos(t)
            if cos(t)>0:
                d-=drop*.10*g(z-87,16)*g(x,29)
                d-=recess(x,z-drop*.65*g(z-78,18))
            row.append((x,-d))
        rings.append((z-drop*.65*g(z-78,18),row))
    # Keep the lips and midface on their authored planes.
    loft('portrait',rings,'skin')
    e=p('eye_size',1)
    tilt=p('eye_tilt',1.5)
    dx=4*(c('look_right')-c('look_left'))
    dz=3.2*(c('look_up')-c('look_down'))
    eyes={}
    for s,h in sides:
        blink=c('blink_'+h)
        squint=c('squint_'+h)
        floor=-4.6+3.92*squint-c('wide_eyes')/e
        aperture=12.4-5.6*squint+(3.6*c('wide_eyes')+1.2*c('brow_raise_'+h))/e
        def eye(u,t):
            x=s*(31+15*e*u)
            arch=max(0,1-u*u)**.9
            z=176+tilt*u+e*arch*(floor+aperture*t*(1-blink))
            y=-depth(x,z)-.45-(3.65-.85*(2*t*(1-blink)-1)**2)*arch
            return x,y,z
        # Keep sheet thickness below corner clearance. Lids meet at 96%.
        us=[i/20.35 for i in range(-20,21)]
        if blink>=.96: blink=1
        if blink<1:
            patch('white_'+h,[[eye(u,j/8) for u in us] for j in range(9)],'sclera','eye_'+h,.06)
            # Clip iris bands to the curved palpebral opening.
            for label,r,off in [('rim',5.9,.32),('iris',5.35,.55),('gold',3.45,.76),('black',2.66,.98)]:
                rows=[]
                for i in range(-16,17):
                    x=s*30.45+dx+r*e*i/16.1
                    u=(s*x-31)/(15*e)
                    lo=eye(u,0)[2]
                    hi=eye(u,1)[2]
                    q=r*e*sqrt(1-(i/16.1)**2)
                    a=max(lo,176.8+dz-q)
                    b=min(hi,176.8+dz+q)
                    if b-a<.03: continue
                    row=[]
                    for j in range(7):
                        z=a+(b-a)*j/6
                        y=eye(u,(z-lo)/(hi-lo))[1]
                        row.append((x,y-off,z))
                    rows.append(row)
                if len(rows)>1: patch(label+'_'+h,rows,label,'eye_'+h,.12)
            for j,(px,pz,r) in enumerate([(-1.85,2.4,.93),(1.8,-1.35,.38)]):
                x=s*30.45+dx+px
                u=(s*x-31)/(15*e)
                a,b=eye(u,0)[2],eye(u,1)[2]
                z=176.8+dz+pz
                if a+r<z<b-r: ball(f'catch{j}_{h}',(x,eye(u,(z-a)/(b-a))[1]-1.18,z),(r,.4,r),'glint','eye_'+h)
        if blink<.80:
            # Fine radial iris striations. Native, curved bands clipped inside the
            # iris annulus and aperture; no flat painted-on target.
            mat('iris_stria_'+h,tuple(min(1,v*1.48+.035) for v in iris),.15)
            mat('iris_depth_'+h,tuple(v*.60 for v in iris),.22)
            for n in range(18):
                a=n*pi/9
                path=[]
                for rr in (3.65,4.0,4.42,4.82,5.08):
                    x=s*30.45+dx+rr*e*cos(a)
                    z=176.8+dz+rr*e*sin(a)
                    u=(s*x-31)/(15*e)
                    lo,hi=eye(u,0)[2],eye(u,1)[2]
                    if lo+.18<z<hi-.18:
                        y=eye(u,(z-lo)/(hi-lo))[1]-.81
                        path.append((x,y,z))
                if len(path)>1:
                    line('iris_stria'+str(n)+'_'+h,path,.085,'iris_stria_'+h if n%3 else 'iris_depth_'+h,'eye_'+h)
        for j in (0,1):
            def lid(u,t):
                x,y,z=eye(u,j)
                arch=max(0,1-u*u)**.6
                z+=(-1 if not j else 1)*t*(3+arch*(7+blink*9 if j else 7))
                y=(1-t)**2*y+(2*t-t*t)*(-depth(x,z)+.16)-arch*(1.05*(1-t)+.38*sin(t*pi))
                return x,y,z
            patch(f'lid{j}_{h}',[[lid(u,t/6) for u in us] for t in range(7)],'skin',th=.31)
            line(f'water{j}_{h}',[lid(u,0) for u in us],.23,'flush')
            if j: eyes[h]=[lid(u,0) for u in us]
        # Auricle with raised helix and recessed concha.
        ball('ear_'+h,(s*68,0,150),(9,13,29),'skin',seg=28)
        ball('concha_'+h,(s*74,-6,151),(4,5,16),'flush')
        line('helix_'+h,[(s*(72+6*cos(t)),-7-2*cos(t),152+23*sin(t)) for t in [i*.38 for i in range(-3,11)]],1.38,'skin')
        line('fold_'+h,[(s*74,-11,142),(s*73,-12,151),(s*76,-10,160)],1.55,'skin')
        def nostril(u,t):
            x=s*(7.65+3.15*u)*p('nose_width',1)
            z=182+(-46+.42*u+.96*t*sqrt(1-u*u))*p('nose_length',1)
            z+=wings[s>0]
            return x,-depth(x,z)-.16,z
        patch('naris_'+h,[[nostril(i/8.1,t) for i in range(-8,9)] for t in (-1,0,1)],'nostril',th=.14)
    tint=p('lip_colour',tuple(v*f for v,f in zip(skin,(.86,.66,.70))))
    mat('upper',tint,.55)
    mat('lower',tuple(v*1.10 for v in tint),.49)
    mat('inside',(.059,.009,.012),.68)
    mat('tongue',(.36,.075,.073),.43)
    mat('enamel',(.68,.59,.49),.33)
    lip=p('lip_fullness',.85)*(1-.55*press)
    def mouth(u,bottom=False):
        x=widths[u>0]*u
        a=max(0,1-u*u)**.82
        # Carry the lower lip with a closed sneer, separating during speech.
        z=seam(u)-gap*a*bottom+snarl(u)*(1-bottom*min(1,drop/3))
        d=depth(x,z)+.48-.52*u**8+(3.6+3*rounding)*a*(1-.33*press)
        return x,-d,z
    us=[i/24 for i in range(-24,25)]
    # Recessed lining folds forwards near the commissures.
    def oral(u,t):
        x,y,z=mouth(u)
        _,yy,zz=mouth(u,True)
        back=14*(1-u**8) if drop>=.5 else 1
        return x,y*(1-t)+yy*t+back,z*(1-t)+zz*t
    patch('oral',[[oral(u,t/5) for u in us[1:-1]] for t in range(6)],'lower' if drop<.5 else 'inside',th=.12)
    for j,label in enumerate(('upper','lower')):
        def edge(u,t):
            x,y,z=mouth(u,j)
            a=max(0,1-u*u)**.72
            z+=(1-2*j)*t*(.39+a*lip*(6.7 if j else 5.5+.975*g(abs(u)-.29,.23)-.45*g(u,.13)))
            y=y*(1-t)-t*(depth(x,z)-.04)-a*(1.14*(1-t)+2.25*sin(pi*t)*(1-.6*press))
            return x,y,z+j*drop
        # Thin the lower sheet as it turns sharply at the open mouth corners.
        thickness=.48-j*.40*min(1,max(0,4*(opening-.5)+rounding))
        patch(label+'_lip',[[edge(u,t/8) for u in us] for t in range(9)],label,'jaw' if j else 'head',thickness)
        if drop>=.5:
            def lining(u,t):
                x,y,z=mouth(u,j)
                return x,y-1.14*(1-u*u)**.72+t*(14.5*(1-u**8)+1.14*(1-u*u)**.72),z+j*drop
            patch(label+'_lining',[[lining(u,t) for u in us[1:-1]] for t in (0,.5,1)],
                  'inside','jaw' if j else 'head',.11)
            # One vertically flat arch. Shallow relief marks the enamel boundaries.
            front=mouth(0)[1]-1.14+9
            def tooth(i,t):
                x=21*i/60
                groove=.19*g(sin(pi*x/7),.2)
                y=front+8*(x/21)**2+groove
                # Keep the back of the lower arch inside the descending chin.
                if j and acting:
                    y+=acting*opening*(2+4*rounding)*max(min(1,t),opening**2)
                show=min(1.25 if j else 3.4,drop*(.15 if j else .37))
                z=111+(1-2*j)*(2.5*t-show+groove+.45*(x/21)**2)
                return x,y,z
            patch(label+'_arch',[[tooth(i,t) for i in range(-60,61)] for t in (0,1,2.6)],
                  'enamel','jaw' if j else 'head',.24)
    if drop>=2:
        def tongue(u,t):
            x,y,z=oral(u,.83-.16*t*(1-3*u*u))
            return x,y-1.25,z+drop
        patch('tongue',[[tongue(i/16,t) for i in range(-8,9)] for t in (0,.5,1)],'tongue','jaw',.12)
    emit(f'key(node="{prefix}b_jaw",t=0,pos={pt(0,0,-drop)})')
    for s,h in sides:
        def brow(u,t):
            x=s*(12+41*u)
            z=190+5.2*sin(pi*u*.96)-3*u+7*c('brow_up')+(15*(1-u)**2-4*u*u)*c('brow_worry')
            x-=s*2*c('brow_angry')*(1-u)**2
            z+=9*c('brow_raise_'+h)*g(u-.61,.59)
            z+=c('brow_angry')*(2*u*u-6*(1-u)**2)
            z+=t*p('brow_thickness',.8)*(1.3+2.55*sin(pi*u))*(1-u**3)
            return x,-depth(x,z)-.7,z
        patch('brow_'+h,[[brow(i/30.4,t) for i in range(31)] for t in [0,.5,1]],'brow',th=.6)
        for i in range(11):
            u=i/12
            line(f'arc{i}_{h}',[brow(u,0),brow(u+.025,.78),brow(u+.06,1.07)],.18,'brow')
        lashes=eyes[h]
        line('lash_'+h,[(x,y-.35,z+.16) for x,y,z in lashes[2:]],.54,'hair')
        for i,(x,y,z) in enumerate(lashes[9::2]):
            line(f'lash{i}_{h}',[(x,y,z),(x+s*.6,y-1.6,z+.2),(x+s*(1+i*.11),y-2.2,z+1.4)],.165,'hair')
        if c('tear')>.01:
            mat('wet_'+h,tuple(min(1,v*1.05) for v in skin),.055,',clearcoat=1')
            def film(u,t):
                v=u*c('tear')
                z=171.4-24*v
                x=s*(31+5*sin(1.5*v)+t*(.34+.55*g(u-.94,.05)))
                lid_height=3.7*max(0,1-3*v)**2
                return x,-depth(x,z)-lid_height-.1-.16*(1-t*t),z
            patch('tear_'+h,[[film(i/30,t) for t in (-1,-.5,0,.5,1)] for i in range(31)],'wet_'+h,th=.045)
        for j in range(int(p('age_lines',0)*3)):
            line(f'crease{j}_{h}',[(s*x,-depth(x,z)-.2,z) for x,z in [(45,175-j*2),(49,176-j*3),(53,177-j*4)]],.21,'shade')
    for i in range(int(74*p('freckles',.65))):
        x=rng.uniform(-48,48)
        z=rng.gauss(150+abs(x)*.12,3.9)
        r=rng.uniform(.16,.39)
        ball('freckle'+str(i),(x,-depth(x,z)-.06,z),(r,.1,r*.81),'speck',seg=8)
    if p('beard',False):
        for i in range(140):
            x=rng.uniform(-40,40)
            z=rng.uniform(85,98)+abs(x)*.29
            ball('stubble'+str(i),(x,-depth(x,z),z),(.43,.49,.85),'brow',seg=8)
    if p('hair_style'):
        p('hair_style')(mat,loft,line,section,depth,rng,patch)
    return '\n'.join(out)+'\n'
