from functools import lru_cache
from pathlib import Path
import sys,re
here=Path(__file__).resolve().parent
sys.path.insert(0,str(here.parent/'human'))
from rebels import wardrobe,skirt,clothed,tailoring,join,build_head,sin,cos,pi
sys.path.insert(0,str(here.parent/'veb'))
from forms import studio

def height(p): return 1.83 if p=='ra' else 1.64

@lru_cache(None)
def body(p):
    broad=p=='ra'
    tan,rust=(.53,.331,.169),(.381,.097,.041)
    cloth,trim=(tan,rust) if broad else (rust,tan)
    palette=wardrobe(dict(fabric=(cloth,.88),hide=(trim,.84),edge=((.74,.494,.254),.78),
        trousers=((.106,.092,.085),.87),armor=((.16,.083,.045),.81),rubber=((.065,.046,.04),.9)),.37)
    def coat(b):
        skirt(b,broad)
        panel,strip,_=tailoring(b,'edge')
        for s,h in [(-1,'l'),(1,'r')]:
            panel('lapel'+h,'torso',[(949,.02*s,.48*s),(1140,.17*s,.62*s),(1250,.38*s,.89*s),(1325,.48*s,.97*s)],'hide',7,2)
            panel('wrist'+h,'arm_'+h,[(784,-3.13,3.13),(868,-3.13,3.13)],'hide',5,3,24)
            strip('braid'+h,'torso',[(s*t,z) for t,z in [(.05,969),(.13,1070),(.21,1140),(.31,1200),(.52,1325)]],2,14)
        panel('belt','skirt',[(938,-3.13,3.13),(986,-3.13,3.13)],'armor',10,5,40)
        for j in range(4):
            b.line('cowl'+str(j),[((123-j*8)*sin(t*pi/24),-(95-j*3)*cos(t*pi/24),1337+j*24-48*cos(t*pi/24)+13*sin(t*pi/24)) for t in range(49)],21,'hide' if j<3 else 'fabric','chest')
    return clothed(dict(prefix=p,height=height(p),shoulder_width=.445 if broad else .325,
        waist=.338 if broad else .235,hip=.352 if broad else .288,limb_thickness=1.16 if broad else .9,materials=palette,suit=coat))

def figure(p,c):
    broad=p=='ra'
    def crop(mat,loft,line,section,depth,rng,patch):
        mat('crop',(.193,.137,.099) if broad else (.086,.048,.034),.88)
        def point(z,t):
            w,f,b=section(min(z,292))
            r=4 if broad else 9
            return (w+r)*sin(t),(b-f)/2-((f+b)/2+r)*cos(t)
        loft('crop',[(z,[point(z,i*pi/24) for i in range(48)]) for z in (224 if broad else 211,237,249,261,273,282,289,294,298)],'crop')
    ctrl=dict(sad=.45,brow_worry=.32,blink_l=.23,blink_r=.23)
    ctrl.update({n:min(1,max(0,c[n])) for n in ('blink_l','blink_r','look_down') if n in c})
    head=build_head(dict(prefix=p,head_height=.232 if broad else .218,face_width=.155 if broad else .13,
        jaw_width=.118 if broad else .092,age_lines=.74,skin_colour=(.42,.231,.156) if broad else (.63,.388,.269),
        hair_style=crop,controls=ctrl))
    # Half the circumferential portrait samples suffice at crowd distance.
    def thin(line):
        if not line.startswith(p+'_m_portrait ='): return line
        def ring(m):
            return '['+','.join(re.findall(r'\([^()]+\)',m[1])[::2])+']'
        return re.sub(r'\[(\([^\[\]]+\))\]',ring,line)
    head='\n'.join(map(thin,head.splitlines()))
    return join(body(p),head,1.364*height(p)/1.68,p)

if __name__=='__main__':
    sources=[]
    for p,x in [('sw',0),('ra',-.785),('rb',.81)]:
        if p=='sw': src=(here.parent/'swordsman/swordsman.sculta').read_text()
        else:
            src=figure(p,{})
            (here/(p+'.sculta')).write_text(src)
            src=figure(p,{'look_down':.8})
        for line in src.splitlines():
            if x and line.startswith('units'): continue
            sources.append(line.replace(' | mat(',f' | move({x},0,0) | mat(') if x else line)
    (here/'preview.sculta').write_text('\n'.join(sources)+'\n'+studio((0,-6.61,1.32),(0,0,.93),2.3))
