"""Episode 5 effects. Coordinates in metres, local time in frames."""
from importlib import import_module
from math import sin, cos, pi, atan2, radians, exp, sqrt, tau
from random import Random
import numpy as np
import cv2

V = lambda *v: np.array(v, dtype=float)
C = V(.035,.71,1)
B = V(.045,.28,1)
R = V(1,.014,.008)
W = V(1,.96,.87)
G = V(.035,1,.24)

def sat(x):
    return max(0., min(1., x))

def ease(x):
    x = sat(x)
    return x*x*(3-2*x)

def mix(a,b,t):
    return a+(b-a)*t

def vec(v):
    return '('+','.join(f'{x:.7f}' for x in v)+')'

def generate(entries,cam):
    for i,p in enumerate(entries):
        name = p['gen']
        if name not in 'numbers shatter hologram scan lightning pulse chalk whitefire wrist air title'.split():
            raise ValueError(f'Unknown fx5 generator {name!r}')
        f = cam['frame']
        if p.get('from',-1e8) <= f < p.get('to',1e8):
            yield import_module('.'+('digits' if name=='numbers' else name),__name__).build(f-p.get('start',p.get('from',0)),
                                                      dict(p,cam=cam,index=i))

class Effect:
    def __init__(self,p,default):
        self.p = p
        self.at = np.array(p.get('at',default),float)
        self.cam = p.get('cam',dict(eye=[0,-3,1.6],target=[0,0,1.6],fov=40,roll=0))
        self.id = 'ef'+str(p.get('index',0))+'_'
        self.rng = Random(p.get('seed',513))
        self.lines,self.ink = [],[]
        self.flash = 0
        self.gain = p.get('gain',1.)

    def yaw(self,at):
        x,y,_ = at-self.cam['eye']
        return radians(self.p['yaw']) if 'yaw' in self.p else atan2(-x,y)

    def mat(self,name,c,e,rough=.38,metal=0):
        self.lines.append(f'mat_def("{self.id+name}",color={vec(c*.32)},roughness={rough},metallic={metal},emissive={vec(c)},emissive_strength={e*self.gain:.6f})')
        return name

    def obj(self,shape,m):
        self.lines.append(f'{self.id}p{len(self.lines)} = {shape} | mat("{self.id+m}")')

    def tube(self,pts,r,m):
        if m!='core' and len(pts)>2:
            # Sharp chalk corners are many short overlapping daubs. A single
            # mitered sweep would intersect itself at the nib turns.
            pieces = [f'tube([{vec(a)},{vec(b)}],r={r*(1+.064*sin(i*3.7)):.7f},segs=8)'
                      for i,(a,b) in enumerate(zip(pts,pts[1:])) if np.linalg.norm(b-a)>.000005]
            if pieces:
                self.obj('add(['+','.join(pieces)+'])',m)
            return
        if len(pts)>1:
            self.obj('tube(['+','.join(map(vec,pts))+f'],r={r:.7f},segs=8) | smooth(angle=70)',m)

    def light(self,at,c,power):
        if power>0:
            self.lines.append(f'light(name="{self.id}l{len(self.lines)}",at={vec(at)},color={vec(c)},intensity={power*self.gain:.6f})')

    def line(self,pts,r,c):
        if r>0:
            self.ink.append((pts,r,c,False))

    def mote(self,at,r,c):
        if r>0:
            self.ink.append(([at],r,c,True))

    def face(self,points,c):
        self.ink.append((points,0,c,False))

    def layers(self,w,h,get_matte=None):
        """Additive linear light, with optional near/far split at a character matte."""
        if self.flash:
            yield np.full((h,w,3),self.flash*2,np.float32),np.full((h,w,1),self.flash,np.float32),True,None
        if not self.ink:
            return
        eye = np.array(self.cam['eye'],float)
        fw = self.cam['target']-eye
        fw /= np.linalg.norm(fw)
        rt = np.cross(fw,[0,0,1])
        if np.linalg.norm(rt)<1e-7:
            rt = V(1,0,0)
        rt /= np.linalg.norm(rt)
        focal = .5*h/np.tan(radians(self.cam['fov'])*.5)
        points = np.concatenate([row[0] for row in self.ink])
        xyz = (points-eye) @ np.array([rt,np.cross(rt,fw),fw]).T
        scale = focal / np.maximum(.01,xyz[:,2])
        xy = xyz[:,:2]*scale[:,None]*[1,-1]+[w/2,h/2]
        split = self.p.get('matte')
        depth = np.dot(np.array(self.p.get('plane',self.at))-eye,fw)
        buffers,strokes = {},{}
        i = 0
        for pts,r,c,dot in self.ink:
            j,i = i,i+len(pts)
            z = xyz[j:i,2]
            if z.min()<=.01:
                continue
            uv = xy[j:i]
            rad = min(.35*h,r*scale[j])
            x,y = uv[0]
            if dot and (x<-3*rad or y<-3*rad or x>w+3*rad or y>h+3*rad):
                continue
            key = split if split and z.mean()>depth else None
            if key not in buffers:
                buffers[key] = np.zeros((h,w,3),np.float32)
            buf = buffers[key]
            col = c*self.gain*min(1,rad*2)
            if r==0:
                cv2.fillConvexPoly(buf,np.rint(uv*16).astype(np.int32),tuple(c*self.gain),shift=4)
            elif dot:
                s = max(.53,rad)
                x0,x1 = max(0,int(x-3*s)),min(w,int(x+3*s)+1)
                y0,y1 = max(0,int(y-3*s)),min(h,int(y+3*s)+1)
                if x1>x0 and y1>y0:
                    a = np.exp(-.5*((np.arange(x0,x1)-x)/s)**2)
                    b = np.exp(-.5*((np.arange(y0,y1)-y)/s)**2)
                    buf[y0:y1,x0:x1] += (b[:,None]*a)[...,None]*col
            else:
                if key not in strokes:
                    strokes[key] = np.zeros((2*h,2*w,3),np.float32)
                cv2.polylines(strokes[key],[np.rint(uv*32).astype(np.int32)],False,tuple(col),max(1,round(rad*4)-1),shift=4)
        for key,buf in buffers.items():
            if key in strokes:
                buf += cv2.resize(strokes.pop(key),(w,h),interpolation=cv2.INTER_AREA)
            # Scatter at quarter resolution. Keep the fine core at full resolution.
            low = cv2.resize(buf,(max(1,w//4),max(1,h//4)),interpolation=cv2.INTER_AREA)
            glow = cv2.GaussianBlur(low,(0,0),max(.6,h/620))*.62 + cv2.GaussianBlur(low,(0,0),max(1,h/182))*.38
            buf += cv2.resize(glow,(w,h))*self.p.get('glow',.88)
            yield buf,np.zeros((h,w,1),np.float32),True,get_matte(key) if key else None

