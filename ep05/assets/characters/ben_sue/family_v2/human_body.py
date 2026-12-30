"""Clothed humanoid. Preset dimensions in metres, garment callback works in mm."""
from math import pi, sin, cos, ceil
from human_head import curve, num, vec

SIDES = [(-1,'l'),(1,'r')]

class Body:
    def __init__(self,p):
        self.prefix=p['prefix']+'_'
        self.scale=p['height']/1680
        self.lines=['units("m")']
        self.names=set()
        self.surfaces={}
        self.guides={}
        for name,spec in p['materials'].items():
            self.lines.append(f'mat_def("{self.prefix}a_{name}",{spec})')

    def point(self,xyz):
        return vec(v*self.scale for v in xyz)

    def bone(self,name,a,b,parent=None):
        n=self.prefix+'b_'+name
        suffix=f',parent="{self.prefix}b_{parent}"' if parent else ''
        self.lines.append(f'bone(name="{n}",at={self.point(a)},to={self.point(b)}{suffix})')

        # Subdivide long segments into rigid children. Two closest influences
        # then stay on the same segment away from the joint, including when
        # the adjacent limb is strongly flexed.
        if name.startswith(('upperarm','forearm','thigh','shin','spine','chest','pelvis')):
            count=max(2,round(sum((x-y)**2 for x,y in zip(a,b))**.5/85))
            def interp(i):
                return tuple(x+(y-x)*i/count for x,y in zip(a,b))
            self.guides[name]=[]
            for i in range(count):
                guide='bind_'+name+str(i)
                self.bone(guide,interp(i),interp(i+1),name)
                self.guides[name].append(guide)

    def part(self,name,shape,mat,bones):
        n=self.prefix+'m_'+name
        assert n not in self.names,n
        self.names.add(n)
        if len(bones.split())>1:
            bones=' '.join(v for bone in bones.split() for v in self.guides.get(bone,[bone]))
        bs=','.join('"'+self.prefix+'b_'+b+'"' for b in bones.split())
        self.lines.extend([f'{n} = {shape} | mat("{self.prefix}a_{mat}")',
            f'skin(part="{n}",bones=[{bs}],max_influences={min(2,len(bones.split()))},method="distance",skinning="dqs")'])

    def ball(self,name,pos,r,mat,bones):
        self.part(name,f'sphere({num(self.scale)},segs=20) | scale{vec(r)} | move{self.point(pos)} | smooth(angle=70)',mat,bones)

    def line(self,name,path,r,mat,bones):
        data=','.join(map(self.point,path))
        self.part(name,f'tube([{data}],r={num(r*self.scale)},segs=8) | smooth(angle=75)',mat,bones)

    def surface(self,name,table,mat,bones,joints=(),count=32):
        # Each row is elevation, centre x/y and elliptical radii.
        def at(z,a,d=0):
            x,y,w,h=curve(table,z)
            crease=0
            if name.startswith('arm'):
                for z0,amp in ((1002,2.3),(1036,3.1),(1073,2.1),(1214,1.2)):
                    import math
                    crease+=amp*math.exp(-((z-z0-9*sin(a))/13)**2)*(.50+.50*cos(a-.7)**2)
            if name.startswith('leg'):
                for z0,amp in ((445,2.0),(493,2.5),(795,1.5),(845,1.3)):
                    import math
                    crease+=amp*math.exp(-((z-z0-12*sin(a))/15)**2)*(.55+.45*cos(a+.35)**2)
            return x+(w+d+crease)*sin(a),y-(h+d+crease)*cos(a),z
        self.surfaces[name]=(at,bones)
        levels=set(row[0] for row in table)
        if joints: levels.update(range(table[0][0],table[-1][0],10))
        for j in joints:
            levels.update(z for z in range(j-50,j+51,10) if table[0][0]<z<table[-1][0])
        rings=[]
        for z in sorted(levels):
            pts=','.join(self.point(at(z,2*pi*i/count)[:2]) for i in range(count))
            rings.append('('+num(z*self.scale)+',['+pts+'])')
        self.part(name,'loft(['+','.join(rings)+']) | smooth(angle=68)',mat,bones)

def build_body(params):
    p=params
    b=Body(p)
    scale=p['height']/1.68
    shoulder=p['shoulder_width']*500/scale
    hip=p['hip']*500/scale
    waist=p['waist']*500/scale
    k=p['limb_thickness']
    b.bone('pelvis',(0,0,868),(0,0,980))
    b.bone('spine',(0,0,980),(0,0,1139),'pelvis')
    b.bone('chest',(0,0,1139),(0,0,1344),'spine')
    torso=[(800,30,38),(820,62,50),(845,108,68),(875,hip-14,84),(905,hip-3,93),
        (980,waist+11,92),(1040,waist,86),(1120,waist+13,99),(1200,shoulder-24,122),
        (1280,shoulder-2,120),(1335,shoulder-20,91),(1375,72,64),(1395,54,56)]
    b.surface('torso',[(z,0,0,w,d) for z,w,d in torso],'fabric','pelvis spine chest',[868,980,1139,1305],48)
    for s,h in SIDES:
        def side(n): return n+'_'+h
        def xyz(x,y,z): return s*x,y,z
        dx=shoulder-160
        leg=hip-162
        def chain(parent,names,points):
            for name,a,c in zip(names.split(),points,points[1:]):
                b.bone(side(name),xyz(*a),xyz(*c),parent)
                parent=side(name)
        chain('chest','upperarm forearm hand',[(x+dx,y,z) for x,y,z in
            [(160,0,1305),(222,0,1027),(265,-33,780),(272,-45,683)]])
        chain('pelvis','thigh shin foot',[(x+leg,y,z) for x,y,z in
            [(82,0,868),(92,-13,467),(104,5,84),(104,-150,42)]])
        def loft(name,rows,material,bones,joints=(),count=32):
            offset=dx if name in ('arm','palm') else leg
            b.surface(side(name),[(z,s*(x+offset),y,w*k,d*k) for z,x,y,w,d in rows],
                material,' '.join(side(n) if n not in ('pelvis','chest') else n for n in bones.split()),joints,count)
        loft('arm',[(764,266,-35,23,24),(780,265,-33,25,25),(840,255,-25,27,29),
            (925,240,-14,37,39),(980,230,-6,38,40),(1027,222,0,36,36),
            (1090,208,0,38,41),(1180,188,0,45,47),(1250,172,0,47,49),
            (1305,160,0,46,46),(1330,157,0,36,36),(1351,151,0,8,9)],
            'fabric','chest upperarm forearm hand',[780,1027,1305])
        loft('leg',[(67,104,5,31,34),(84,104,5,34,36),(173,101,5,35,39),
            (255,99,6,45,50),(339,96,4,53,56),(404,94,-7,48,50),
            (467,92,-13,50,52),(523,91,-11,54,60),(640,87,-7,67,76),
            (771,83,0,79,89),(868,82,0,82,94),(915,80,0,74,86),(945,78,0,30,46)],
            'fabric','pelvis thigh shin foot',[84,467,868])
        loft('palm',[(678,272,-45,12,31),(692,271,-44,17,39),(731,269,-39,21,40),
            (763,266,-35,23,28),(792,263,-31,25,26)],'armor','hand forearm',[780],20)
        for i,(n,length) in enumerate(zip(('index','middle','ring','little','thumb'),(74,82,76,60,57))):
            y=-73+i*19
            a=(272+dx,y,690)
            mid=(270+dx,y,690-length*.54)
            tip=(258+dx,y,690-length)
            r=8.7-i*.35
            if i==4:
                a,mid,tip=(262+dx,-62,746),(247+dx,-85,715),(237+dx,-94,681)
                r=11
            chain(side('hand'),n+' '+n+'2',[a,mid,tip])
            path=[xyz(*v) for v in (a,mid,tip)]
            bones=side(n)+' '+side(n+'2')
            b.line(side(n),path,r,'armor',bones)
            for j,v in enumerate(path):
                b.ball(side(n+str(j)+'joint'),v,(r,r,r),'armor',bones)
        loft('boot',[(17,104,-53,44,112),(37,104,-53,45,113),(52,104,-51,44,107),
            (66,104,-32,41,86),(88,104,-7,41,59),(113,103,3,38,43),
            (173,101,5,39,44),(255,99,6,49,55),(339,96,4,57,61),
            (404,94,-7,52,55),(427,93,-10,53,56)],'armor','shin foot',[84])
        loft('sole',[(4,104,-53,43,112),(9,104,-53,47,116),(23,104,-53,47,116),
            (25,104,-53,45,114)],'rubber','foot')
        for j in range(10):
            y=-156+23*j
            width=42*(1-((y+53)/116)**2)**.5
            b.part(side('tread'+str(j)),f'box{b.point((2*width,14,7))} | move{b.point(xyz(104+leg,y,3.5))}','rubber',side('foot'))
    if p.get('suit'):
        p['suit'](b)
    return '\n'.join(b.lines)+'\n'

def tailoring(b,metal="silver"):
    def panel(name,base,rows,mat='purple',lift=4,th=3,n=14,ribs=False):
        if name.startswith(("wedge","insert")): n=3
        # Robust uniformly tessellated strip; avoid sub-mm rolled cells that
        # can intersect thick sheets in the strict native validator.
        at,bones=b.surfaces[base]
        grid=[]
        zs=set(z for z,*_ in rows)
        for (a,*_),(c,*_) in zip(rows,rows[1:]):
            num_steps=max(1,round((c-a)/16))
            zs.update(a+(c-a)*i/num_steps for i in range(1,num_steps))
        def point(z,u,d):
            l,r=rows[-1][1:]
            for (z0,l0,r0),(z1,l1,r1) in zip(rows,rows[1:]):
                if z<=z1:
                    t=max(0,min(1,(z-z0)/(z1-z0)))
                    l=l0+(l1-l0)*t;r=r0+(r1-r0)*t;break
            if r-l>5.70: mid=(l+r)/2;l=mid-2.85;r=mid+2.85
            return at(z,l+(r-l)*u,d)
        for z in sorted(zs):
            v=(z-rows[0][0])/(rows[-1][0]-rows[0][0])
            row=[b.point(point(z,i/n,lift+(th*1.2)*max(0,sin(pi*i/n))**.85*max(0,sin(pi*v))**.5)) for i in range(n+1)]
            grid.append('['+','.join(row)+']')
        b.part(name,'sheet(['+','.join(grid)+'],t='+num(min(1.15,th)*.001)+') | smooth(angle=65)',mat,bones)
        if ribs:
            for i in range(1,8):
                b.line(name+'_rib'+str(i),[point(z,i/8,lift+th/2) for z in sorted(zs)[2:-2]],.62,mat,bones)
    def strip(name,base,keys,r=2.5,d=7,mat=metal):
        at,bones=b.surfaces[base]
        path=[]
        for (a,z),(c,w) in zip(keys,keys[1:]):
            for i in range(10):
                path.append(at(z+(w-z)*i/10,a+(c-a)*i/10,d))
        path.append(at(w,c,d))
        b.line(name,path,r,mat,bones)
    def roundel(name,x,y,z,r,bones):
        b.ball(name,(x,y,z),(r,5,r),metal,bones)
        b.ball(name+'_core',(x,y-4,z),(r*.73,3,r*.73),'rubber',bones)
        b.line(name+'_rim',[(x+r*.87*sin(i*pi/20),y-4,z+r*.87*cos(i*pi/20)) for i in range(41)],r*.09,metal,bones)
    return panel,strip,roundel
