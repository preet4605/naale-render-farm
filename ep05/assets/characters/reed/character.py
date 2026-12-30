"""Reed ceremonial robe. Body coordinates in metres, -Y forward, Z up."""
from pathlib import Path
import shutil, hashlib, importlib.util, inspect, json, tempfile
import numpy as np
from numpy import sin, cos, pi, array as V

HERE = Path(__file__).resolve().parent
HEAD = HERE.parent / "reed_v7_head"
spec = importlib.util.spec_from_file_location("rd_head", HEAD / "reed_head.py")
head = importlib.util.module_from_spec(spec)
spec.loader.exec_module(head)
PREFIX, WANTS_POSE = "rd", True
MAPS = HERE
HEAD_FILES = [HEAD/"parts"/f for f in ("hair_locks.glb","lock_col.png","lock_nrm.png",
    "sn_skin_v5_col.png","sn_skin_v5_nrm.png","sn_skin_v5_rough.png")]
TEXTURES = [MAPS/"scholar_twill.png"]
STAGE_FILES = []
CACHE = HERE / "_cache"
MATERIALS = """
mat_def("rd_skin",color=(.93,.86,.80),roughness=.70,sss=.12,sss_color=(.84,.44,.32),base_color_tex="sn_skin_v5_col.png",normal_tex="sn_skin_v5_nrm.png",normal_scale=.32,roughness_tex="sn_skin_v5_rough.png")
mat_def("rd_lock",color=(1,1,1),roughness=.66,base_color_tex="lock_col.png",normal_tex="lock_nrm.png",normal_scale=.8)
mat_def("rd_gold",color=(.83,.535,.176),metallic=.64,roughness=.32,noise_scale=415,noise_color=.09)
mat_def("rd_jade",color=(.036,.206,.133),metallic=.23,roughness=.20)
mat_def("rd_jade_mid",color=(.065,.342,.209),metallic=.17,roughness=.17)
mat_def("rd_jade_high",color=(.137,.473,.30),metallic=.16,roughness=.19)
mat_def("rd_glint",color=(.94,.97,.78),roughness=.12,emissive=(1,.95,.74),emissive_strength=.55)
mat_def("rd_flesh",color=(.77,.493,.357),roughness=.65,sss=.11,noise_color=.06,noise_scale=460)
"""
for name,col in dict(ivory=(.688,.637,.535),sage=(.385,.505,.407),hem=(.39,.315,.225),soil=(.25,.194,.138),
                     slate=(.034,.054,.068),shadow=(.085,.163,.128)).items():
    MATERIALS += f'mat_def("rd_{name}",color={col},roughness=.88,noise_color=.10,noise_scale=340,normal_tex="scholar_twill.png",normal_scale=.65)\n'

def unit(a):
    return a/max(np.linalg.norm(a),1e-10)

def vec(a):
    return '('+','.join(f'{x:.6f}' for x in a)+')'

class Costume:
    def __init__(self):
        self.bones = {}
        self.mesh = {}
        self.lines = [MATERIALS]

    def part(self,name,file,mat,bones,extra=""):
        tag = "rd_"+name
        material = f' | mat("rd_{mat}")' if mat else ""
        self.lines.append(f'{tag} = load("{file}",yup=false){extra}{material}')
        names = ','.join(f'"rd_b_{b}"' for b in bones.split())
        self.lines.append(f'skin(part="{tag}",bones=[{names}],max_influences={min(4,len(bones.split()))},skinning="dqs")')

    def surface(self,p,mat,bones,reverse=False):
        p = np.asarray(p)
        m,n,_ = p.shape
        ij = np.arange(m*n).reshape(m,n)[:-1,:-1].flatten()[:,None]
        f = np.vstack((ij+[0,1,n],ij+[1,n+1,n]))
        if reverse: f = f[:,::-1]
        uv = np.zeros((m,n,2))
        uv[:,1:,0] = np.cumsum(np.linalg.norm(np.diff(p,axis=1),axis=2),axis=1)
        uv[1:,:,1] = np.cumsum(np.linalg.norm(np.diff(p,axis=0),axis=2),axis=0)
        self.mesh.setdefault((mat,bones),[]).append((p.reshape(-1,3),f,uv.reshape(-1,2)*3))

    def tube(self,path,r,mat,bones,n=16,aspect=1,axis=(1,0,0)):
        path = np.asarray(path)
        a = np.linspace(0,2*pi,n+1)[:,None]
        rows = []
        for pt,d,rad in zip(path,np.gradient(path,axis=0),np.broadcast_to(r,(len(path),))):
            d = unit(d)
            if abs(np.dot(axis,d))>.999: axis = (0,1,0)
            b = unit(np.cross(d,axis))
            axis = np.cross(b,d)
            rows.append(pt+rad*(cos(a)*axis+sin(a)*b*aspect))
        self.surface(rows,mat,bones)

    def finish(self,folder,key):
        for b,(a,z,parent) in self.bones.items():
            par = f',parent="rd_b_{parent}"' if parent else ''
            self.lines.append(f'bone(name="rd_b_{b}",at={vec(a)},to={vec(z)}{par})')
        for i,((mat,bones),pieces) in enumerate(self.mesh.items()):
            points,faces,uv = [],[],[]
            off = 0
            for p,f,t in pieces:
                points.append(p)
                faces.append(f+off)
                off += len(p)
                uv.append(t)
            v,f = np.vstack(points),np.vstack(faces)
            file = folder/f"robe_{key}_{i}.glb"
            head.write_glb(file,v,head.recompute_normals(v,f),f,uv=np.vstack(uv))
            self.part(f"cloth{i}",file.name,mat,bones)

def robe(c,k):
    # One continuous cut. Panels and welts sample exactly the same fold field.
    rows = V([[.012,.302,.245],[.06,.298,.242],[.42,.242,.205],[.83,.191,.161],
              [.98,.178,.146],[1.092,.154,.124],[1.17,.16,.126],[1.32,.198,.145],
              [1.423,.224,.149],[1.468,.218,.132],[1.501,.18,.111],[1.547,.093,.084],[1.55,.058,.057]])
    def cut(z,a,h=0):
        z,a = np.broadcast_arrays(np.asarray(z)[:,None],a)
        x,y = (np.interp(z,rows[:,0],r) for r in rows.T[1:])
        w = a+.066*sin(4*z+2*a)+.038*sin(3*a-z)+.018*cos(9*z-a)
        depth = np.interp(z,[0,.69,1.03,1.1,1.38,1.55],[.026,.016,.003,.004,.008,.001])
        d = h+depth*(.68*sin(7*w)+.36*cos(10*w+z)+.21*cos(14*w-1.7*z)+.24*sin(4*a))
        d += .004*sin(67*z+4*sin(a*3)+1.3*cos(a*7))*np.exp(-((z-1.13)/.105)**2)
        q = np.clip((1.05-z)/1.04,0,1)
        y = y+k*q*(.21+.05*sin(3*a))
        Z = z+k*.47*q**1.6+q**5*(.005*sin(7*w)+.003*cos(11*a)+.0016*sin(39*a))
        return np.stack(((x+d)*sin(a),-(y+d)*cos(a)+k*.09*q,Z),axis=-1)
    # Let the skirt swing with the thighs. Keep both shin chains out of
    # the influence selection so the weight set stays continuous at the hip.
    skirt = "pelvis" if k else "pelvis thigh_l thigh_r"
    for z,b in [(np.linspace(.012,1.073,73),skirt),
                (np.linspace(1.039,1.55,56),"pelvis spine chest")]:
        c.surface(cut(z,np.linspace(0,2*pi,181)),"ivory",b)
        for side in [-1,1]:
            for mid in [0,pi]:
                a = np.linspace(.315,.772,25)*side+mid
                c.surface(cut(z,a,.005),"sage",b,side<0)
                for angle in (a[0],a[-1]):
                    c.tube(cut(z,[angle],.0056)[:,0],.00165,"gold",b,8)
    # A worn binding extends over the ends of both inlaid panels.
    a = np.linspace(0,2*pi,181)
    wear = .004*sin(13*a)+.003*cos(23*a)+.002*sin(53*a)
    edge = cut([.011,.019,.032,.043],a,.007)
    edge[:,:,2] += V([.3,.6,.85,1])[:,None]*wear
    c.surface(edge,"hem",skirt)
    dirt = cut([.010,.015,.021],a,.008)
    dirt[:,:,2] += V([.3,.55,.9])[:,None]*wear
    c.surface(dirt,"soil",skirt)
    c.tube(edge[-1],.00145,"gold",skirt,8,axis=(0,0,1))
    for bottom,top,h,mat,b in [
                             (1.055,1.128,.009,"shadow","pelvis spine"),(1.066,1.117,.012,"sage","pelvis spine")]:
        a = np.linspace(0,2*pi,181)
        c.surface(cut(np.linspace(bottom,top,10),a,h),mat,b)
        for z in [bottom,top]:
            c.tube(cut([z],a,h)[0],.0026,"gold",b,9,axis=(0,0,1))
    # Low inner binding follows the neck, leaving skin above the front opening.
    c.tube([[0,y,z] for y,z in [(0,1.475),(0,1.534),(.006,1.55),(.012,1.561),(.014,1.564),(.016,1.56)]],
           [.103,.09,.075,.064,.059,.039],"slate","chest neck",64)
    a = np.linspace(.55,2*pi-.55,81)
    collar = V([np.stack((x*sin(a),-y*cos(a),z-.025*cos(a)),axis=1)
                for z,x,y in [(1.474,.16,.137),(1.545,.113,.104),(1.608,.108,.098),
                              (1.614,.105,.096),(1.613,.098,.089),(1.50,.095,.092)]])
    c.surface(collar,"ivory","chest")
    c.tube(collar[3],.002,"gold","chest",10,axis=(0,0,1))
    for edge in (0,-1):
        c.tube(collar[:4,edge],.002,"gold","chest")
        c.surface([collar[:3,edge],collar[5:2:-1,edge]],"ivory","chest",edge==0)
    # Bevelled hexagonal reliquary and inset stone.
    for mat,profile in [('shadow',[(.14,.057),(.16,.057),(.162,.051)]),
                        ('gold',[(.158,.054),(.164,.054),(.168,.05),(.168,.042),(.165,.039),(.165,.001)]),
                        ('jade',[(.166,.038),(.172,.038),(.181,.029)]),
                        ('gold',[(.168,.046),(.169,.0455),(.168,.045)])]:
        a = np.arange(7)*pi/3
        c.surface([np.stack((r*cos(a),np.full_like(a,-y),1.409+r*sin(a)),1) for y,r in profile],mat,"chest")


    # Three planes meet on an off-centre crown. Split normals at each ridge.
    rim = np.stack((.029*cos(a),np.full_like(a,-.181),1.409+.029*sin(a)),1)
    peak = V([-.006,-.191,1.416])
    for j,mat in enumerate(("jade_mid","jade_high","jade")):
        p,q,r = rim[2*j:2*j+3]
        c.surface([[p,q],[peak,r]],mat,"chest")
    c.tube([[-.009,-y,1.419] for y in (.188,.191,.192)],[.002,.0018,.0001],"glint","chest",10,aspect=.62)

    # Six chased pins and concentric raised bevels.
    for angle in np.arange(6)*pi/3:
        x,z = .048*cos(angle),1.409+.048*sin(angle)
        c.tube([[x,-y,z] for y in (.167,.169,.170,.1704)],[.0021,.0021,.0016,.0003],"gold","chest",12)
    for r,y in [(.051,.167),(.04,.168),(.037,.171)]:
        c.tube(np.stack((r*cos(a),np.full_like(a,-y),1.409+r*sin(a)),axis=1),.00068,"gold","chest",10,axis=(0,1,0))

def forearm_transform(c,pose,upper,lower,elbow):
    # Same ZYX convention as motion._compute_fk. Undo the final bone transform
    # on the target spline so its endpoint stays in body coordinates.
    R,b = np.eye(3),np.zeros(3)
    for name in ('spine','chest',upper,lower):
        origin = elbow if name==lower else V(c.bones[name][0])
        x,y,z = np.radians(pose.get(name,[0,0,0]))
        rx = V([[1,0,0],[0,cos(x),-sin(x)],[0,sin(x),cos(x)]])
        ry = V([[cos(y),0,sin(y)],[0,1,0],[-sin(y),0,cos(y)]])
        rz = V([[cos(z),-sin(z),0],[sin(z),cos(z),0],[0,0,1]])
        local = rz@ry@rx
        b += R@(origin-local@origin)
        R = R@local
    return R,b

def arm(c,side,s,ctrl):
    upper,lower,hand = [x+'_'+side for x in ('upperarm','forearm','hand')]
    shoulder = V([s*.199,0,1.463])
    elbow = V([s*.273,0,1.149])
    rest = V([s*.322,-.037,.873])
    c.bones[upper] = shoulder,elbow,"chest"
    a = np.linspace(0,2*pi,73)
    def sleeve(t,h):
        base = shoulder+t[:,None]*(elbow-shoulder)
        radius = np.interp(t,[-.122,-.105,-.062,.016,.145,.40,.83,1.16],[.002,.032,.055,.071,.078,.075,.089,.104])
        u = t[:,None]
        w = a+.17*sin(3*u+2*a)+s*.21*u
        amp = np.interp(u,[-.122,.08,.49,1.16],[0,.004,.008,.011])
        r = radius[:,None]+h+amp*(.82*sin(4*w)+.37*cos(3*w+u)+.18*sin(7*w))
        r += .0028*sin(17*u+2.6*sin(a))*np.maximum(u,0)**2
        drop = -.018*s*sin(a)*np.clip((.33-u)/.36,0,1)*np.minimum(1,r/.07)
        drop += np.maximum(u/1.16,0)**3*(.013*s*sin(a)+.008*sin(3*w)+.005*cos(4*a))
        return base[:,None,:]+np.stack((r*sin(a),-r*cos(a)*1.12,drop),2)
    for t,h,mat in [(np.linspace(-.122,1.16,57),0,"ivory"),(np.linspace(.985,1.16,9),.002,"sage")]:
        c.surface(sleeve(t,h),mat,upper,True)
    for t in (.953,.987,1.144,1.16):
        c.tube(sleeve(V([t]),.003)[0],.002,"gold",upper,8,axis=(0,0,1))
    cuff = sleeve(V([1.16,1.16,1.07,.91]),V([.003,-.006,-.008,-.009])[:,None])
    c.surface(cuff,"shadow",upper,True)

    stretch = np.clip(ctrl.get('stretch_'+side,0),0,1)
    coil = np.clip(ctrl.get('coil',.65),0,1)
    tip = ctrl.get('tip_'+side)
    if 'tip_'+side+'_x' in ctrl:
        tip = V([ctrl['tip_'+side+'_'+axis] for axis in 'xyz'])*[4,4,3]-[2,2,0]
    t = np.linspace(0,1,97)[:,None]
    path = elbow+t*(rest-elbow)
    R,b = forearm_transform(c,ctrl.get('_pose',{}),upper,lower,elbow)
    start = R@elbow+b
    if tip is None:
        # Tangential ground contact, then a spreading S on the floor.
        q = np.clip((t-.46)/.54,0,1)
        extended = np.hstack((s*(.273+.124*t+.18*coil*sin(2*pi*q)*sin(pi*q)),
                             -.07*t-.88*q**1.4,
                             .035+1.114*np.maximum(1-t/.6,0)**1.55))
        extended += (start-elbow)*np.maximum(1-t/.6,0)**2
    else:
        extended = start+t*(V(tip)-start)
        extended[:,2] -= (.12+.28*coil)*sin(pi*t[:,0])
        extended[:,0] += .11*s*coil*sin(2*pi*t[:,0])*sin(pi*t[:,0])
        extended[:,2] = np.maximum(.034,extended[:,2])
    extended = (extended-b)@R
    path += stretch*(extended-path)
    wrist = path[-1]
    c.bones[lower] = elbow,wrist,upper
    r = np.interp(t[:,0],[0,.18,.5,.91,.97,1],[.052,.051,.04,.028,.031,.028])
    r -= stretch*.009*sin(pi*t[:,0])
    c.tube(path,r,"slate",lower,28)
    c.tube(path[-6:-4],r[-6:-4]+.0012,"gold",lower,24)
    d = unit(wrist-path[-3])
    if tip is not None:
        d = unit((1-stretch)*d+stretch*(R.T@V([0,-.88,.48])))
    x = unit(np.cross(d,[0,1,0])) if abs(d[1])<.8 else unit(np.cross(d,[0,0,1]))*-1
    y = np.cross(x,d)
    def local(u,v,w): return wrist+s*x*u+y*v+d*w
    palm = local(0,-.011,.105)
    c.bones[hand] = wrist,palm,lower
    c.tube([local(u,-.011*w/.105,w) for w,u in [(-.012,0),(.008,0),(.04,0),(.074,.003),(.101,.005),(.109,.005)]],
           [.022,.022,.025,.024,.019,.009],"flesh",hand,28,1.79,x)
    writing = ctrl.get("write_"+side,0)
    for j,(name,L) in enumerate(zip(["index","middle","ring","little","thumb"],[.083,.092,.085,.068,.073])):
        b1,b2 = name+'_'+side,name+'2_'+side
        v = -.043+.021*j
        curl = .014+writing*(.034 if j else -.014)
        A,B,C = local(.004,v,.095),local(.003-curl*.27,v,.099+L*.5),local(.002-curl,v,.099+L*(1-.56*writing*(j!=0)))
        if j==4: A,B,C = local(-.009,-.023,.028),local(-.022,-.05,.059),local(-.029,-.061,.096)
        c.bones[b1],c.bones[b2] = (A,B,hand),(B,C,b1)
        radius = [.0107,.011,.0101,.009,.0135][j]
        c.tube([A,(A+B)/2,B,B*.62+C*.38,B*.23+C*.77,C,C+.005*unit(C-B),C+.008*unit(C-B)],
               radius*V([1.12,1,1.04,.89,.86,.8,.56,.03]),"flesh",b1+" "+b2,16)

def cache_key(data):
    return hashlib.sha256(json.dumps(data,sort_keys=True,default=list).encode()).hexdigest()[:16]

def publish(out,folder):
    try: out.rename(folder)
    except OSError:
        if not (folder/"scene.sculta").exists(): raise

def build(controls):
    global STAGE_FILES
    ctrl = controls or {}
    version = Path(__file__).stat().st_mtime_ns
    shape = {k:v for k,v in ctrl.items() if k.startswith(('tip_','stretch_','write_')) or k in ('coil','kneel')}
    if shape.get("stretch_l") or shape.get("stretch_r"):
        shape["arm_pose"] = {k:v for k,v in ctrl.get("_pose",{}).items() if k.startswith(("upperarm","forearm","spine","chest"))}
    key = cache_key([version,shape])
    folder = CACHE/key
    scene = folder/"scene.sculta"
    if not scene.exists():
        CACHE.mkdir(exist_ok=True)
        with tempfile.TemporaryDirectory(dir=CACHE) as tmp:
            out = Path(tmp)
            c = Costume()
            for b,z,z1,parent in [('pelvis',.97,1.095,None),('spine',1.095,1.275,'pelvis'),('chest',1.275,1.523,'spine'),
                                  ('neck',1.523,1.638,'chest'),('head',1.638,1.87,'neck')]:
                c.bones[b] = (0,0,z),(0,0,z1),parent
            c.bones["jaw"] = (0,-.015,1.706),(0,-.082,1.65),"head"
            for side,sign in [('l',-1),('r',1)]:
                c.bones["eye_"+side] = (.029*sign,-.065,1.745),(.029*sign,-.087,1.745),"head"
            robe(c,ctrl.get('kneel',0))
            for side,s in [('l',-1),('r',1)]:
                hip,knee,ankle,foot = (s*.083,0,.97),(s*.094,-.015,.522),(s*.107,.006,.094),(s*.107,-.168,.047)
                c.bones['thigh_'+side] = hip,knee,"pelvis"
                c.bones['shin_'+side] = knee,ankle,"thigh_"+side
                c.bones['foot_'+side] = ankle,foot,"shin_"+side
                arm(c,side,s,ctrl)
            c.finish(out,key)
            (out/"scene.sculta").write_text('\n'.join(c.lines)+'\n')
            publish(out,folder)
    body = scene.read_text()
    files = list(folder.glob("*.glb"))
    # Staging is flat. Steve and Reed use different textures with the same original names.
    stamp = [(f.name,f.stat().st_mtime_ns) for f in sorted((HEAD/'parts').iterdir()) if f.is_file()]
    alias = CACHE/("maps_"+cache_key(stamp))
    alias.mkdir(exist_ok=True)
    for src in HEAD_FILES:
        dst = alias/("scholar_"+src.name)
        if not dst.exists():
            with tempfile.TemporaryDirectory(dir=alias) as td:
                tmp = Path(td)/dst.name
                shutil.copyfile(src,tmp)
                try: tmp.rename(dst)
                except FileExistsError: pass
        files.append(dst)
        body = body.replace('"'+src.name+'"','"'+dst.name+'"')
    face = {k:v for k,v in ctrl.items() if k not in shape}
    key = cache_key([version,HEAD.name,(HEAD/"reed_head.py").stat().st_mtime_ns,stamp,face])
    folder = CACHE/key
    scene = folder/"scene.sculta"
    if not scene.exists():
        with tempfile.TemporaryDirectory(dir=CACHE) as tmp:
            out = Path(tmp)
            c = Costume()
            c.lines = []
            kwargs = {'pose':{k:v for k,v in ctrl.get('_pose',{}).items() if k in ('neck','head')}} if 'pose' in inspect.signature(head.make_head).parameters else {}
            paths = head.make_head(out,face,**kwargs)
            for name,path in paths.items():
                if name=='elapsed_ms': continue
                file = Path(path)
                if file.parent==out: file = file.rename(out/f"scholar_{key}_{name}.glb")
                else: file = file.with_name("scholar_"+file.name)
                mat = "skin" if name=="face" else "lock" if name in ("hair","beard","brows") else ""
                c.part(name,file.name,mat,"head",' | smooth(angle=76)' if name=='face' else '')
            (out/"scene.sculta").write_text('\n'.join(c.lines)+'\n')
            publish(out,folder)
    STAGE_FILES = files + list(folder.glob("*.glb"))
    return body+scene.read_text()

