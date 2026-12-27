from math import sin,cos,pi
from pathlib import Path

sides=((-1,'l'),(1,'r'))
class Model:
    def __init__(self,p,k=1):
        self.p=p+'_'
        self.k=k
        self.lines=[]
    def vec(self,v):
        return str(tuple(round(x*self.k,7) for x in v))
    def bone(self,n,a,b,parent='pelvis'):
        par=f',parent="{self.p}b_{parent}"' if n!='pelvis' else ''
        self.lines.append(f'bone(name="{self.p}b_{n}",at={self.vec(a)},to={self.vec(b)}{par})')
    def mat(self,n,c,r=.42,extra=''):
        self.lines.append(f'mat_def("{self.p}a_{n}",color={c},roughness={r}{extra})')
    def part(self,n,geo,m,b):
        name=self.p+'m_'+n
        self.lines.extend([f'{name} = {geo} | mat("{self.p}a_{m}")',f'skin(part="{name}",bones=["{self.p}b_{b}"],max_influences=1,skinning="dqs")'])
    def ball(self,n,a,r,m,b,rot=(0,0,0),q=28):
        self.part(n,f'sphere(1,segs={q},rings={q//2}) | scale{self.vec(r)} | rot{rot} | move{self.vec(a)} | smooth(75)',m,b)
    def line(self,n,pts,r,m,b):
        self.part(n,'tube(['+','.join(map(self.vec,pts))+f'],r={round(r*self.k,7)},segs=12) | smooth(75)',m,b)
    def text(self):
        return '\n'.join(self.lines)+'\n'

def studio(eye,target,d):
    lines=['post(exposure=1,tonemap="aces",bloom=0.06,ao=0.2,ao_radius=0.03)',
        f'backdrop = box(80,0.02,50,at=(0,{d*2},0)) | mat("sky",color=(0.04,0.025,0.08),emissive=(0.07,0.045,0.116),emissive_strength=1)']
    for name,x,y,z,c,i in [('key',-.72,-1,.74,(1,.82,.7),5),('fill',.85,-.9,.25,(.66,.78,1),3),('rim',.42,.55,.52,(.6,.74,1),4)]:
        at=tuple(a+d*b for a,b in zip(target,(x,y,z)))
        lines.append(f'area_light("{name}",at={at},target={target},color={c},intensity={i*d*d},radius={.36*d},spread=120)')
    return '\n'.join(lines)+f'\ncamera(eye={eye},target={target},fov=39)\n'

def save(file,asset,view,pose=None):
    folder=Path(file).resolve().parent
    (folder/(folder.name+'.sculta')).write_text(asset)
    (folder/'preview.sculta').write_text((pose or asset)+studio(*view))
