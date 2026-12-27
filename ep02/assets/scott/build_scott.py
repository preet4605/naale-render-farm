"""Scott's suit adapter. Coordinates in metres except portrait detail in mm."""
import ast,sys,re
from functools import lru_cache
from math import sin,cos,pi,radians
from pathlib import Path
here=Path(__file__).resolve().parent
sys.path.insert(0,str(here.parent/'human'))
from human_head import build_head,vec,num

def part(n,expr,m,b='head'):
    return f'sc_m_{n} = {expr} | mat("sc_a_{m}")\nskin(part="sc_m_{n}",bones=["sc_b_{b}"],max_influences=1,skinning="dqs")\n'

def row(points):
    return '['+','.join(map(vec,points))+']'

def sheet(rows,t):
    return 'sheet(['+','.join(map(row,rows))+'],t='+num(t)+') | smooth(angle=60)'

def tube(path,r):
    return f'tube({row(path)},r={num(r)},segs=8) | smooth(angle=65)'

def loft_data(l):
    return ast.literal_eval(l.split('loft(')[1].split(']) |')[0]+']')

@lru_cache(None)
def source():
    fixed=[]; mask=[]; fists={'l':[],'r':[]}
    with (here.parents[2]/'sculta-ep02/shot01/scott_v2.sculta').open() as src:
        for i,l in enumerate(src):
            if i<33:
                fixed.append(l.replace('sc_','sc_a_' if i<16 else 'sc_b_'))
            elif i%2:
                name=l.split()[0][3:]
                expr=l.replace('sc_','sc_m_',1).replace('mat("sc_','mat("sc_a_')
            else:
                skin=l.replace('sc_','sc_b_').replace('part="sc_b_','part="sc_m_')
                if name=='dome':
                    dome=loft_data(expr)
                elif re.fullmatch('(palm|handplate|digit[0-3]|knuckle[0-3]|thumb)_[lr]',name):
                    fists[name[-1]].append(expr+skin)
                elif name.startswith(('mandible','respirator','vent','filter','grille','cheek','socket','bezel','seal','lens','fracture','fault','lamp','chip_depth','hairline','soot_patch')):
                    mask.append((name,expr,skin))
                else: fixed.append(expr+skin)
    return ''.join(fixed),mask,dome,fists

@lru_cache(None)
def shell(broken):
    rings=source()[2]
    rows=[[(x,y,z-.045) for x,y in p] for z,p in rings]
    k=next(i for i,(z,p) in enumerate(rings) if z>=1.708)
    # Leave the crown hollow over the skull. Split at the temples so
    # sheet() has no coincident seam, then close just the last two rings.
    fixed=part('vault',sheet([r[65:]+r[:24] for r in rows[k:-2]],.004),'steel')
    fixed+=part('brow_shell',sheet([r[23:66] for r in rows[k:-2]],.004),'steel')
    fixed+=part('dome','loft('+str(rings[-3:])+') | smooth(angle=60) | move(0,0,-0.045)','steel')
    fixed+=part('sides',sheet([r[65:]+r[:24] for r in rows[:k+1]],.005),'steel')
    lip=[r[23] for r in rows[:k]]+rows[k][23:66]+[r[65] for r in rows[:k][::-1]]
    fixed+=part('gasket',tube(lip,.0026),'rubber')
    front=[r[23:66] for r in rows[:k+1]]
    if broken:
        j=next(i for i,(z,p) in enumerate(rings) if z>=1.635)
        top=next(i for i,(z,p) in enumerate(rings) if z>=1.704)
        pieces=[front[:j+1],[r[:4] for r in front[j:top+1]],[r[28:] for r in front[j:top+1]],front[top:]]
    else: pieces=[front]
    return fixed,''.join(part('mask'+str(i),sheet(a,.003),'steel') for i,a in enumerate(pieces))

@lru_cache(None)
def hole():
    rings=source()[2]
    j=next(i for i,(z,p) in enumerate(rings) if z>=1.635)
    top=next(i for i,(z,p) in enumerate(rings) if z>=1.704)
    front=[[(x,y,z-.045) for x,y in p[23:66]] for z,p in rings[j:top+1]]
    return (front[0][3:28]+[r[28] for r in front[:-1]]+
            front[-1][28:3:-1]+[r[3] for r in front[:0:-1]])

def flange(expr):
    # Local axes after Rx(90), Ry(17), Rz(-24).
    a,b=radians(17),radians(-24)
    u=(cos(a)*cos(b),cos(a)*sin(b),-sin(a))
    v=(sin(a)*cos(b),sin(a)*sin(b),cos(a))
    w=(sin(b),-cos(b),0)
    origin=(-.047,-.104,1.624)
    rim=[tuple(o+1.17*x*i+(1.17*y+.32*max(0,y))*j+.006*k
               for o,i,j,k in zip(origin,u,v,w))
         for x,y in loft_data(expr)[0][1][:13]]
    c=tuple(sum(axis)/len(rim) for axis in zip(*rim))
    def project(p):
        return tuple(sum((x-y)*d for x,y,d in zip(p,c,axis)) for axis in (u,v))
    def mix(p,q,t):
        return tuple(x+t*(y-x) for x,y in zip(p,q))
    def cross(p,q):
        return p[0]*q[1]-p[1]*q[0]
    polygon=list(map(project,rim))
    border=hole()
    middle,inner=[],[]
    for p in border:
        ray=project(p)
        # The CCW edge straddling this ray gives the socket crossing.
        for i,q in enumerate(polygon):
            left,right=cross(polygon[i-1],ray),cross(ray,q)
            if left>=0 and right>=0:
                target=mix(rim[i-1],rim[i],left/(left+right))
                if cross(polygon[i-1],q)>left+right:
                    distance=sum((x-y)**2 for x,y in zip(p,target))**.5
                    target=mix(p,target,min(1,.001/distance))
                middle.append(mix(p,target,.5))
                inner.append(target)
                break
        else:
            raise ValueError('No socket crossing for mask border')
    half=len(border)//2
    out=''
    for n,start in enumerate((0,half)):
        rows=[(r+r[:1])[start:start+half+1] for r in (border,middle,inner)]
        out+=part('flange'+str(n),sheet(rows,.003),'steel')
    return out

def shards(expr):
    pts=loft_data(expr)[0][1]
    trans=' | rot(90,0,0) | rot(0,17,0) | rot(0,0,-24) | move(-0.047,-0.104,1.624)'
    out='mat_def("sc_a_warm",color=(1,0.55,0.28),emissive=(1,0.55,0.28),emissive_strength=1.2)\n'
    def vertex(i,f,z):
        x,y=pts[i%13]
        return x*f,y*f+max(0,y)*.32,z
    for n,f,z,r,m in [('socket',1.17,.006,.005,'rubber'),('bezel',1.11,.011,.003,'steel'),('seal',1,.014,.0016,'gun')]:
        out+=part(n+'_l',tube([vertex(i,f,z) for i in range(14)],r)+trans,m)
    out+=part('pilot',tube([vertex(i,.94,.014) for i in range(7,11)],.00085)+trans,'warm')
    out+='mat_def("sc_a_shard",color=(0.16,0.012,0.009),metallic=0.25,roughness=0.16,clearcoat=1)\n'
    for i in range(7):
        a,b=2*i,min(2*i+2,13)
        p,q=vertex(a,.99,.015),vertex(b,.99,.015)
        tip=vertex(a+1,[.86,.94,.62,.77,.69,.81,.75][i],.017)
        out+=part('shard'+str(i),'loft('+str([(z,[p[:2],q[:2],tuple(t*(.96 if i in (0,1,6) else .83) for t in tip[:2])]) for z in (.014,.016)])+')'+trans,'shard')
    return out

def helmet(v,broken):
    fixed,moving=shell(broken)
    for name,expr,skin in source()[1]:
        if broken and (name in ('socket_l','bezel_l','seal_l','lens_l','chip_depth','soot_patch') or name.startswith(('fracture','hairline'))):
            if name=='lens_l': moving+=shards(expr)+flange(expr)
            continue
        moving+=expr+skin
    t=v*v*(3-2*v)
    if t:
        offset=.018*(1-(1-t)**5)
        transform=f' | move(0,{num(.004-offset)},-1.616) | rot({num(-82*t)},0,0) | move(0,-0.004,1.616)'
        moving=moving.replace(' | mat(',transform+' | mat(')
    return fixed+moving

def detail(mat,loft,line,section,depth,rng,patch):
    mat('crop',(.055,.034,.022),.83,',noise_scale=690,noise_color=0.5')
    mat('cut',(.28,.023,.018))
    mat('ash',(.19,.125,.09),.91,',noise_scale=510,noise_color=0.7')
    def tuft(u,t):
        x=60*u-7*t
        z=208+5*u+5*sin(u*3)+22*t
        return x,-depth(x,z)-1.5-2*sin(t*pi),z
    patch('fringe',[[tuft(i/32,j/8) for i in range(-32,33)] for j in range(9)],'crop',th=2)
    for i in range(12):
        line('sweep'+str(i),[tuft(-.8+.12*i-.18*j/10,j/10) for j in range(11)],.94,'crop')
    for i in range(17):
        x=36+rng.uniform(-7,7); z=145+rng.uniform(-5,5)
        line('smudge'+str(i),[(x+j,-depth(x+j,z+j*.6)-.24,z+j*.6) for j in range(rng.randrange(3,11))],rng.uniform(.28,1.05),'ash')
    line('cut',[(x,-depth(x,z)-1.45,z) for x,z in [(-48,187),(-45,191),(-45,193),(-42,198)]],.68,'cut')

def head(c,opened):
    text=build_head(dict(prefix='sc',head_height=.226,face_width=.139,jaw_width=.108,chin=1.1,
        cheek_fullness=.95,nose_length=1.02,nose_width=1.06,lip_fullness=.75,eye_size=1.,
        eye_tilt=.4,brow_thickness=1.45,skin_colour=(.70,.49,.385),iris_colour=(.12,.15,.09),
        freckles=0,age_lines=.8,beard=opened,hair_style=detail,controls=c))
    out=['mat_def("sc_a_stubble",color=(0.455,0.3185,0.25025),roughness=0.92)'] if opened else []
    scale=1.045
    shift=(0,-.019,1.624-.176*.226/.224*scale)
    for l in text.splitlines():
        if l.startswith(('units','bone(name="sc_b_neck','bone(name="sc_b_head')): continue
        if l.startswith('bone'):
            l=re.sub(r'\([0-9.,-]+\)',lambda m:vec([a*scale+b for a,b in zip(ast.literal_eval(m[0]),shift)]),l)
        if l.startswith('sc_m_'):
            if l.startswith('sc_m_stubble'):
                l=re.sub(r'sphere\(([0-9.]+),',lambda m:'sphere('+num(float(m[1])*.45)+',',l)
                l=l.replace('sc_a_brow','sc_a_stubble')
            keep=opened or l[5:].startswith(('portrait','white','rim','iris','gold','black','catch','lid','water','brow','arc','lash','tear','cut'))
            if not opened and l.startswith('sc_m_portrait'):
                rings=[(z,[(x,max(y,-.089)) for x,y in pts]) for z,pts in loft_data(l) if .137<z<.223]
                l='sc_m_portrait = loft('+str(rings)+') | smooth(angle=68) | mat("sc_a_skin")'
            l=l.replace(' | mat(',f' | scale({scale},{scale},{scale}) | move{vec(shift)} | mat(')
        if l.startswith(('sc_m_','skin(')) and not keep: continue
        out.append(l)
    return '\n'.join(out)+'\n'

@lru_cache(None)
def hand(h,opened):
    if not opened:return ''.join(source()[3][h])
    s=-1 if h=='l' else 1
    def xyz(x,y,z):return (s*x/1000,y/1000,z/1000)
    parent='hand_'+h
    out=part('palm_'+h,'sphere(1,segs=24) | scale(0.026,0.048,0.058) | move'+vec(xyz(303,-43,790)),'weave',parent)
    for i,(n,length) in enumerate(zip(('index','middle','ring','little','thumb'),(74,82,76,60,57))):
        y=-75+21*i
        path=[xyz(304,y,755),xyz(302,y+(i-1.5)*3,755-.54*length),xyz(292,y+(i-1.5)*7,755-length)]
        r=.0097-i*.0004
        if i==4:
            path=[xyz(294,-68,808),xyz(277,-94,779),xyz(264,-107,747)]
            r=.012
        prev=parent
        for j in range(2):
            bone=n+('2' if j else '')+'_'+h
            out+=f'bone(name="sc_b_{bone}",at={vec(path[j])},to={vec(path[j+1])},parent="sc_b_{prev}")\n'
            out+=part(bone,tube(path[j:j+2],r),'weave',bone)
            for k in ([0,1] if not j else [2]):
                out+=part(n+str(k)+'joint_'+h,f'sphere({num(r)},segs=12) | move'+vec(path[k]),'rib' if k==1 else 'weave',bone)
            prev=bone
    return out

def build(controls=None):
    c=dict(controls or {})
    v,broken,l,r,a,w=[c.pop(n,0) for n in ('visor','lens_broken','hand_l','hand_r','armour','veins')]
    if not (0<=v<=1 and 0<=a<=7 and 0<=w<=1 and all(t in (0,1) for t in (broken,l,r))):
        raise ValueError('Invalid Scott control')
    return source()[0]+helmet(v,broken)+hand('l',l)+hand('r',r)+head(c,bool(v))+armour(a,w,l,r)


def preview(name):
    settings={
       'open':(dict(visor=1,hand_l=1,hand_r=1),(.48,-4.36,1.16),(0,0,.90),26),
       'broken':(dict(lens_broken=1,brow_worry=.8,tear=.6),(-.119,-.53,1.634),(-.038,-.10,1.623),26),
       'talk':(dict(visor=1,smile=.2,sad=.3,jaw_open=.25),(.075,-.82,1.61),(0,-.05,1.61),26),
       'hero':(dict(armour=7,veins=1),(-.85,-4.22,.39),(0,0,.92),26),
       'chest':(dict(armour=7,veins=1),(.35,-2.42,1.38),(0,0,1.32),26),
       'quaz':({},(0,-.77,.169),(0,0,.169),26)}
    c,eye,target,fov=settings[name]
    if name=='quaz':
        sys.path.insert(0,str(here.parent/'quaz'))
        from build_quaz import head_text
        src=head_text(dict(mind=1,brow_worry=.8,sad=.4,jaw_open=.2,blink_l=.35,blink_r=.35,nose_blood=1))
    else:src=build(c)
    z=target[2]
    d=2.7 if name in ('hero','open') else 1.44 if name=='chest' else 1
    src+='post(exposure=1,tonemap="aces",bloom=0,vignette=0,grain=0,ao=0.22,ao_radius=0.012)\n'
    src+=f'backdrop = box(5,0.01,5,at=(0,1.2,{z})) | mat("grey",color=(0.06,0.07,0.09),emissive=(0.095,0.12,0.155),emissive_strength=1)\n'
    for n,x,y,h,col,p,r in [('key',-.43,-.58,.41,(1,.89,.8),2.4,.28),('fill',.4,-.48,.09,(.76,.85,1),1.3,.3),('rim',.29,.23,.29,(.48,.72,1),.64,.17)]:
        src+=f'area_light("{n}",at={vec((x*d,y*d,z+h*d))},target={vec(target)},color={vec(col)},intensity={num(p*d*d)},radius={num(r*d)},spread=110)\n'
    src+=f'camera(eye={vec(eye)},target={vec(target)},fov={fov})\n'
    (here/f'preview_{name}.sculta').write_text(src)

@lru_cache(maxsize=8)
def armour(a,w,l,r):
    if not a:return ''
    out=[]
    for name,col in [('crimson',(.30,.022,.028)),('iron',(.085,.092,.105))]:
        out.append(f'mat_def("sc_a_{name}",color={vec(col)},metallic=0.75,roughness=0.38,noise_scale=235,noise_color=0.15,noise_roughness=0.17)\n')
    out.append(f'mat_def("sc_a_flux",color=(0.10,0.85,1),emissive=(0.10,0.85,1),emissive_strength={num(3*w)})\n')
    def flight(g):
        p=min(1,max(0,a-g+1))
        return 220*(1-p*p)
    # Cross sections from lower to upper edge in mm. Curvature follows the old shells.
    def plate(g,n,b,sections,metal='crimson',angle=0,side=1):
        if a<=g-1:return
        theta=radians(angle)
        def point(sec,u,offset):
            z,x,y,width,sag=sec
            dx=u*width
            dy=sag*u*u-offset-flight(g)
            return (side*(x+dx*cos(theta)-dy*sin(theta))*.001,(y+dx*sin(theta)+dy*cos(theta))*.001,z*.001)
        def add(label,expr,m):
            out.append(part('q'+str(g)+'_'+n+label,expr,m,b))
        rings=[]
        for i,sec in enumerate(sections):
            edge=i in (0,len(sections)-1)
            # Two mm chamfers along both rails and both ends.
            path=[(j*.12,6 if edge else 8) for j in range(-8,9)]
            path+=[(1,5),(1,2)]+[(j*.12,0) for j in range(8,-9,-1)]+[(-1,2),(-1,5)]
            rings.append('('+num(sec[0]*.001)+','+row(point(sec,u,d)[:2] for u,d in path)+')')
        add('','loft(['+','.join(rings)+']) | smooth(angle=38)',metal)
        for j,u in enumerate((-.71,.71)):
            add('_rivet'+str(j),'sphere(0.0035,segs=10) | move'+vec(point(sections[-2],u,8)),'steel')
        add('_ash',tube([point(sections[0],j/10,6) for j in range(-9,10)],.0017),'soot')
        # Inlaid rail follows the arc of each plate.
        sec=sections[1]
        def groove(label,path):
            add(label,tube([point(q,u,8) for q,u in path],.002),'rubber')
            add(label+'_vein',tube([point(q,u,9.35) for q,u in path],.00125),'flux')
        groove('_edge',[(sec,j/10) for j in range(-9,10)])
        if g==3:
            groove('_feed',[(q,0) for q in sections])
    for s,h,opened in [(-1,'l',l),(1,'r',r)]:
        def pair(g,n,b,sec,m='crimson',angle=0):
            plate(g,n+'_'+h,b+'_'+h if b in ('foot','shin','upperarm','forearm','hand') else b,sec,m,angle,s)
        pair(1,'toe','foot',[(38,116,-202,49,17),(45,116,-202,61,22),(73,116,-195,59,20),(94,116,-149,30,8)])
        pair(1,'instep','foot',[(89,116,-142,40,16),(96,116,-128,48,19),(121,116,-78,49,15),(146,116,-60,42,12)],'iron')
        pair(2,'greave','shin',[(154,115,-61,31,10),(169,115,-65,47,18),(311,110,-79,60,27),(391,106,-76,58,27),(425,104,-70,38,13)])
        pair(2,'knee','shin',[(431,103,-77,22,5),(456,103,-93,51,21),(517,102,-99,58,26),(555,101,-85,42,14)],'iron')
        pair(3,'breast','chest',[(1243,42,-119,27,3),(1276,67,-124,59,10),(1322,86,-122,83,16),(1363,99,-112,67,14),(1417,120,-82,37,6)],'crimson',27)
        pair(3,'back','chest',[(1208,45,116,19,2),(1251,77,119,60,10),(1360,92,118,78,17),(1425,109,88,37,6)],'iron',157)
        for i in range(3):
            x=223-i*9; z=1293+i*44
            pair(4,'mantle'+str(i),'upperarm',[(z,x,-80,33,11),(z+12,x,-84,61,24),(z+47,x-4,-83,66,27),(z+75,x-8,-60 if i==2 else -76,44,15)],'iron' if i==1 else 'crimson',25)
        pair(5,'upper','upperarm',[(1158,265,-66,23,5),(1183,252,-74,48,17),(1264,231,-79,54,22),(1295,225,-70,33,10)],'iron',23)
        pair(5,'bracer','forearm',[(873,300,-82,24,8),(894,299,-84,42,17),(1013,278,-84,55,25),(1064,268,-66,34,10)],'crimson',26)
        x=334 if opened else 351
        pair(6,'gauntlet','hand',[(751,x-6,-44,26,8),(764,x,-46,42,11),(798,x,-45,43,11),(821,x-6,-41,26,8)],'iron',80)
        pair(7,'hip','pelvis',[(882,156,-28,25,7),(918,165,-34,52,16),(979,171,-35,60,20),(1029,161,-29,38,10)],'crimson',62)
        pair(7,'belt','pelvis',[(971,89,-115,47,9),(980,91,-120,71,14),(1025,90,-118,70,13),(1036,87,-116,53,9)],'iron',24)
    for j in range(3):
        z=1051+65*j; y=-119-5*j
        plate(3,'stomach'+str(j),'spine' if j<2 else 'chest',[(z,0,y,45,7),(z+14,0,y-3,92,20),(z+49,0,y-4,116,33),(z+61,0,y-1,99,22)],'iron')
    if a>2:
        for n,radius,y,m in [('housing',39,-147,'iron'),('ring',34,-152,'steel'),('core',29,-155,'flux')]:
            out.append(part('q3_'+n,f'cyl({num(radius*.001)},0.011,z0=-0.0055,segs=6) | rot(90,0,0) | move'+vec((0,(y-flight(3))*.001,1.31)),m,'chest'))
        for n,z1,z2,y,b in [('sternum',1283,1237,-146,'chest'),('link',1054,1034,-140,'spine')]:
            path=[(0,(y-flight(3))*.001,z*.001) for z in (z1,z2)]
            out.append(part('q3_'+n,tube(path,.003),'iron',b))
            out.append(part('q3_'+n+'_vein',tube([(x,y-.0025,z) for x,y,z in path],.00125),'flux',b))
        for s,h in [(-1,'l'),(1,'r')]:
            path=[(s*x*.001,(y-flight(3))*.001,z*.001) for x,y,z in [(29,-152,1310),(62,-147,1310),(106,-124,1356),(158,-92,1390)]]
            out.append(part('q3_bus_'+h,tube(path,.0026),'iron','chest'))
            out.append(part('q3_line_'+h,tube([(x,y-.002,z) for x,y,z in path],.00125),'flux','chest'))
    if a>6:
        plate(7,'buckle','pelvis',[(971,0,-133,26,1),(982,0,-135,39,2),(1027,0,-135,39,2),(1039,0,-133,28,1)])
    return ''.join(out)

if __name__=='__main__':
    (here/'scott.sculta').write_text(build())
