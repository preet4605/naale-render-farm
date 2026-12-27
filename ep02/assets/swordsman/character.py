import sys
from pathlib import Path
from functools import lru_cache
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'veb'))
from forms import Model,sides,save
PREFIX='sw'

@lru_cache(None)
def rest():
    a=Model(PREFIX)
    for n,c in dict(wrap=(.174,.27,.211),sage=(.35,.436,.304),pants=(.082,.082,.105),hide=(.174,.084,.039),skin=(.54,.274,.144),paper=(.91,.73,.43),ink=(.41,.068,.034),brass=(.78,.43,.135),steel=(.436,.503,.54)).items():
        a.mat(n,c,.72 if n not in ('brass','steel') else .31)
    for n,z,t,p in [('pelvis',.85,1,None),('spine',1,1.22,'pelvis'),('chest',1.22,1.52,'spine'),('head',1.52,1.76,'chest')]:
        a.bone(n,(0,0,z),(0,0,t),p)
    a.ball('trousers',(0,0,.916),(.18,.113,.143),'pants','pelvis')
    a.ball('coat',(0,0,1.17),(.181,.124,.312),'wrap','spine')
    a.ball('yoke',(0,0,1.377),(.233,.131,.17),'wrap','chest')
    a.ball('belt',(0,0,1),(.182,.136,.064),'hide','pelvis')
    a.ball('neck',(0,0,1.522),(.076,.073,.108),'skin','chest')
    a.ball('face',(0,-.026,1.653),(.103,.113,.138),'skin','head',(18,0,0))
    a.ball('nose',(0,-.132,1.624),(.019,.021,.028),'skin','head')
    a.ball('cap',(0,0,1.727),(.112,.133,.073),'hide','head',(12,0,0))
    a.ball('scarf',(0,-.023,1.491),(.156,.132,.063),'sage','chest')
    for i in range(3):
        a.line('fold'+str(i),[(-.136,-.076,1.415+i*.029),(.003,-.13,1.24+i*.029),(.137,-.074,1.094+i*.029)],.026,'sage','chest')
        x=.21+.078*i
        h=1.024-.066*i
        end=(.175+.025*i,.26,.238+.062*i)
        a.line('scabbard'+str(i),[end,(x,-.105,h)],.028,'hide','pelvis')
        a.line('inlay'+str(i),[(end[0],.234,end[2]),(x,-.13,h)],.008,'steel','pelvis')
        a.line('guard'+str(i),[(x-.054,-.105,h),(x+.054,-.105,h)],.014,'brass','pelvis')
        a.line('hilt'+str(i),[(x,-.105,h),(x+.049,-.195,h+.172)],.018,'pants','pelvis')
        a.ball('pommel'+str(i),(x+.049,-.195,h+.172),(.026,)*3,'brass','pelvis')
    for s,h in sides:
        a.ball('eye'+h,(s*.043,-.131,1.649),(.019,.007,.006),'pants','head')
        for n,p,u,v,r,m in [
            ('upperarm','chest',(.187,0,1.405),(.287,-.104,1.17),.069,'wrap'),
            ('forearm','upperarm_'+h,(.287,-.104,1.17),(.239,-.377,1.322),.049,'sage'),
            ('thigh','pelvis',(.079,0,.92),(.11,-.035,.507),.086,'pants'),
            ('shin','thigh_'+h,(.11,-.035,.507),(.133,0,.084),.063,'pants')]:
            b=n+'_'+h
            u,v=[(s*x,y,z) for x,y,z in (u,v)]
            a.bone(b,u,v,p)
            a.line(b,[u,v],r,m,b)
            a.ball('joint'+b,v,(r,)*3,m,b)
        a.ball('boot'+h,(s*.133,-.055,.071),(.075,.147,.071),'hide','shin_'+h)
        a.ball('hand'+h,(s*.235,-.388,1.324),(.043,.047,.06),'skin','forearm_'+h)
        a.part('page'+h,f'box(0.246,0.008,0.296) | rot(0,0,{s*11}) | move({s*.12},-0.405,1.349)','paper','chest')
        a.line('route'+h,[(s*x,-.435+.19*x,z) for x,z in [(.006,1.35),(.08,1.385),(.127,1.318),(.178,1.363)]],.005,'hide','chest')
    for i,dx in enumerate((-.027,.027,0)):
        a.line('north'+str(i),[(-.151,-.406,1.243),(-.151+dx,-.406,1.277 if dx else 1.307)],.006,'ink','chest')
    return 'units("m")\n'+a.text()

def build(controls: dict) -> str: return rest()
if __name__=='__main__':
    save(__file__,build({}),((.44,-3,.98),(0,0,.93),1.6))
