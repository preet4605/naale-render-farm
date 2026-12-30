"""Native Ep05 memory actors; original authoring replay after cloud loss."""
from pathlib import Path
from math import sin,cos,pi
import re,json
from build import mat,join,realistic_gloves,lighting,camera,POSES
from human_body import build_body,tailoring,SIDES
from human_head import build_head,num
from sue_head import build_head as sue_portrait
from sue_style import MALICE_FACE
from sue_groom import restored_hair
HERE=Path(__file__).resolve().parent
PAL=dict(fabric=mat((.045,.205,.35),.74,weather=.045),armor=mat((.76,.82,.83),.65),rubber=mat((.035,.055,.074),.88),hide=mat((.73,.79,.8),.69),leather=mat((.11,.30,.45),.74),edge=mat((.030,.104,.186),.63),seam=mat((.69,.77,.80),.76),iron=mat((.68,.75,.78),.69),bronze=mat((.46,.58,.64),.56,.3),cloth=mat((.67,.77,.82),.85),joint=mat((.075,.15,.205),.85),glove=mat((.78,.82,.80),.68),gold=mat((.78,.81,.81),.75),blue=mat((.032,.15,.31),.76))
CHILD=dict(PAL,fabric=mat((.69,.70,.63),.89),armor=mat((.09,.20,.35),.85),rubber=mat((.24,.23,.2),.88),hide=mat((.64,.47,.30),.85),leather=mat((.40,.49,.58),.85),edge=mat((.39,.36,.29),.85),seam=mat((.77,.69,.55),.90),iron=mat((.56,.36,.24),.68),bronze=mat((.55,.35,.23),.72),cloth=mat((.61,.65,.57),.91),joint=mat((.6,.61,.54),.9),glove=mat((.59,.37,.25),.68),gold=mat((.59,.37,.25),.68),blue=mat((.11,.24,.43),.85))
PARAM={'sue_restored':dict(prefix='su',height=1.76,shoulder_width=.352,waist=.253,hip=.348,limb_thickness=1.02,materials=PAL),
'johnny_storm':dict(prefix='jt',height=1.80,shoulder_width=.425,waist=.305,hip=.326,limb_thickness=1.08,materials=PAL),
'franklin_child':dict(prefix='fr',height=.99,shoulder_width=.230,waist=.205,hip=.230,limb_thickness=1.17,materials=CHILD)}
EXPRS={'sue_restored':{'calm':{},'laugh':dict(smile=.57,jaw_open=.27,brow_up=.23,squint_l=.22,squint_r=.25,mouth_wide=.31)},'johnny_storm':{'calm':{},'smile':{'brow_outer_up_r':.27}},'franklin_child':{'awake':{},'asleep':dict(blink_l=1,blink_r=1,lips_closed=.26)}}
def remove_parts(src,prefix,tests):return '\n'.join(l for l in src.splitlines() if not any(re.search(fr'{prefix}_m_{t}',l) for t in tests))+'\n'
def outfit(b,kind):
 panel,strip,_=tailoring(b,metal='seam');p=PARAM[kind];child=kind=='franklin_child';shoulder=p['shoulder_width']*500/(p['height']/1.68)
 for s,h in SIDES:
  def plate(name,base,rows,m,d=4,t=2,n=14):panel(name+h,base,[(z,*sorted((s*a,s*c))) for z,a,c in rows],m,d,t,n)
  def seam(name,base,rows,m='seam',r=.8,d=5):strip(name+h,base,[(s*a,z) for a,z in rows],r,d,m)
  base='torso';b.surfaces[base]=(b.surfaces[base][0],'chest')
  if not child:
   plate('yoke',base,[(1260,.05,1.24),(1310,.04,1.4),(1360,.22,1.62),(1392,.68,1.8)],'armor',3.6,2.2,12)
   seam('yoke_welt',base,[(.06,1264),(.52,1275),(1.02,1281),(1.24,1265)],'seam',1.25,6)
   plate('rib_shadow',base,[(990,1.07,1.79),(1110,.99,1.91),(1250,1.11,1.78)],'blue',2.7,2.4,13)
   seam('princess_seam',base,[(.78,984),(.68,1111),(.83,1220),(.98,1295)],'leather',1.15,4.6)
  else:
   plate('knit_lapel',base,[(1240,.02,.21),(1310,.05,.5),(1375,.12,.88)],'cloth',4,2,10)
   for k,z in enumerate((1022,1052,1082,1112)):seam('sweater_fold'+str(k),base,[(.28,z+6),(.66,z),(1.05,z-5)],'joint',1.0,3.5)
  base='arm_'+h;b.surfaces[base]=(b.surfaces[base][0],'forearm_'+h)
  plate('cuff',base,[(780,-2.8,2.8),(825,-2.8,2.8),(859,-2.65,2.65)],'cloth' if child else 'armor',5,2.2,24)
  seam('cuff_top',base,[(-2.8,853),(-1.4,853),(0,853),(1.4,853),(2.8,853)],'seam',1.15,7.2)
  if not child:
   b.surfaces[base]=(b.surfaces[base][0],'upperarm_'+h)
   plate('shoulder_cap',base,[(1240,-1.5,2.8),(1288,-1.4,3.15),(1335,-.65,2.7)],'armor',4,2.6,18)
   seam('shoulder_seam',base,[(-1.3,1245),(.2,1245),(1.7,1245),(2.63,1248)],'edge',.9,7)
  realistic_gloves(b,s,h,'steve_nomad',shoulder,p['limb_thickness'])
  if child:b.lines[:]=[l for l in b.lines if not(h in l and any(x in l for x in ('_knuckle','hand_buckle')))]
  base='leg_'+h;b.surfaces[base]=(b.surfaces[base][0],'thigh_'+h)
  seam('outer_trouser',base,[(1.43,530),(1.44,651),(1.55,777),(1.60,851)],'leather',.9,4.1)
  base='boot_'+h;b.surfaces[base]=(b.surfaces[base][0],'shin_'+h)
  if not child:
   plate('boot_cuff',base,[(364,-2.7,2.8),(420,-2.7,2.8)],'armor',4.2,2,24)
   seam('boot_lip',base,[(-2.6,418),(-1.2,418),(0,418),(1.2,418),(2.6,418)],'seam',1.35,6)
  else:plate('slipper_vamp',base,[(28,-.7,.7),(54,-.65,.65),(77,-.4,.42)],'cloth',3,1.8,12)
 if not child:
  def collar(z,a,d=0):
   r=58+(1430-z)*.11+d
   return r*sin(a),-r*cos(a),z
  b.surfaces['standcollar']=(collar,'chest')
  for h,lo,hi in [('l',-2.96,-.12),('r',.12,2.96)]:
   panel('standcollar'+h,'standcollar',[(1387,lo,hi),(1415,lo+.02,hi-.02),(1435,lo+.06,hi-.06)],'armor',2.9,2.0,16)
   strip('standcollar_edge'+h,'standcollar',[(lo+.09,1432),((lo+hi)*.5,1433),(hi-.09,1432)],.70,5.1,'seam')
 b.surfaces['torso']=(b.surfaces['torso'][0],'pelvis')
 if not child:
  panel('team_belt','torso',[(940,-2.83,2.83),(967,-2.83,2.83),(983,-2.83,2.83)],'armor',5,3,24)
  panel('belt_clasp','torso',[(944,-.17,.17),(965,-.18,.18),(979,-.17,.17)],'bronze',9,2,8)
  x,y,z=b.surfaces['torso'][0](1216,0,9);b.ball('badge_frame',(x,y,z),(31,4,32),'armor','chest');b.ball('badge_inset',(x,y-4,z),(25,2.4,26),'blue','chest')
  for j,(A,B) in enumerate([((-12,0),(0,13)),((0,13),(12,0)),((12,0),(0,-13)),((0,-13),(-12,0))]):
   b.line('badge_mark'+str(j),[(x+A[0],y-6,z+A[1]),(x+B[0],y-6,z+B[1])],1.8,'armor','chest')
 else:
  panel('sweater_hem','torso',[(871,-2.8,2.8),(899,-2.8,2.8)],'cloth',2.7,2,24)
  rings=[]
  for z,rx,ry in [(819,239,151),(841,242,155),(868,235,151),(893,222,142),(928,204,126),(961,192,116),(991,183,110)]:
   row=[b.point((rx*cos(2*pi*i/48),ry*sin(2*pi*i/48))) for i in range(48)];rings.append('('+num(z*b.scale)+',['+','.join(row)+'])')
  b.part('roomy_sweater_hip','loft(['+','.join(rings)+']) | smooth(angle=65)','fabric','pelvis spine')
  b.lines[:]=[l.replace('mat("fr_a_fabric")','mat("fr_a_blue")') if l.startswith('fr_m_leg_') else l for l in b.lines]
def sue_head(state):
 # Same inherited Malice sculpt, change only natural restored optics and groom.
 face=MALICE_FACE|dict(prefix='su',controls=EXPRS['sue_restored'][state],skin_colour=(.53,.38,.315),lip_colour=(.43,.21,.16),lip_fullness=1.10,hair_style=restored_hair,iris_colour=(.08,.18,.26),eye_size=.96)
 raw=sue_portrait(face);raw=raw.replace('roughness=0.59,skin_pores','roughness=.78,skin_pores').replace('sss=0.22','sss=.12')
 raw=re.sub(r'(mat_def\("su_a_gold",color=)\([^)]*\)',r'\g<1>(.12,.18,.21)',raw)
 return raw
def franklin_hair(mat,loft,line,section,depth,rng,patch):
 for n,c in [('fr_hairgold',(.62,.38,.13)),('fr_hairlight',(.82,.58,.24)),('fr_hairdark',(.37,.215,.075))]:mat(n,c,.76)
 def lower(a):return 234-27*abs(sin(a))**2-34*(1-cos(a))/2+4*sin(a*3)
 def pos(a,z,d=0):
  q=min(z,292);r,f,back=section(q);x=r*sin(a);co=cos(a);off=max(-5,min(7,(z-lower(a))*.8))+d;f=depth(x,q) if co>0 else (f-back)/2+(f+back)*co/2
  if z>292:x*=max(.1,1-(z-292)*.22);f*=max(.1,1-(z-292)*.22)
  return x+off*sin(a),-f-off*co,z
 loft('golden_cap',[(z,[pos(i*pi/32,z)[:2] for i in range(64)]) for z in (164,175,188,205,218,229,239,252,264,275,285,291,294,297)],'fr_hairgold')
 for j in range(24):
  a=j*2*pi/24;rows=[]
  for i in range(10):
   t=i/9;z=lower(a)+t*(278-lower(a));aa=a+.27*sin(t*pi/2);rows.append([pos(aa+u*.07,z,(1-u*u)*(1+1.8*sin(pi*t))) for u in (-1,-.5,0,.5,1)])
  patch('golden_tuft'+str(j),rows,'fr_hairlight' if j%4==0 else 'fr_hairgold',th=.10)
def native_head_johnny(state,folder):
 import johnny_anatomy as ja
 sub=folder/('anatomy_'+state);sub.mkdir(exist_ok=True)
 if not (sub/'sn_face.glb').exists():
  w,f,c,n,v=ja.make(sub,EXPRS['johnny_storm'][state]);ja.hair(sub,w,f,c,v);ja.brow_mustache(sub,w,f)
 base=sub.name;scale=1.80/1.88
 text='mat_def("jt_skin",color=(.62,.44,.32),roughness=.66,noise_scale=420,noise_color=.045)\nmat_def("jt_hair",color=(.55,.39,.19),roughness=.76,noise_scale=650,noise_color=.26)\nmat_def("jt_brow",color=(.30,.20,.095),roughness=.76)\n'
 for n,a,b,parent in [('neck',(0,0,1.523),(0,0,1.638),'chest'),('head',(0,0,1.638),(0,0,1.855),'neck'),('jaw',(0,-.015,1.706),(0,-.082,1.65),'head'),('eye_l',(-.029,-.065,1.745),(-.029,-.087,1.745),'head'),('eye_r',(.029,-.065,1.745),(.029,-.087,1.745),'head')]:
  text+=f'bone(name="jt_b_{n}",at={tuple(round(x*scale,6) for x in a)},to={tuple(round(x*scale,6) for x in b)},parent="jt_b_{parent}")\n'
 for k in ('face','eye_l','eye_r','lower_teeth','upper_teeth','tongue','hair','brow_l','brow_r'):
  n='jt_m_'+k;matn='jt_skin' if k=='face' else 'jt_hair' if k=='hair' else 'jt_brow' if k.startswith('brow') else None;bone=k if k.startswith('eye_') else 'jaw' if k in ('lower_teeth','tongue') else 'head'
  text+=f'{n} = load("{base}/sn_{k}.glb",yup=false)'+(f' | mat("{matn}")' if matn else '')+'\n';text+=f'skin(part="{n}",bones=["jt_b_{bone}"],max_influences=1,method="distance",skinning="dqs")\n'
 return text
def build_memory(kind,state=None):
 p=PARAM[kind];state=state or ('awake' if kind=='franklin_child' else 'calm');body=build_body(p|dict(suit=lambda b:outfit(b,kind)))
 if kind=='sue_restored':return join(body,sue_head(state),1364*p['height']/1680,p['prefix'])
 if kind=='johnny_storm':return body+native_head_johnny(state,HERE/kind)
 face=dict(prefix='fr',head_height=.222,face_width=.164,jaw_width=.108,eye_size=1.27,eye_tilt=.6,chin=.20,cheek_fullness=2.05,nose_width=.70,nose_length=.76,skin_colour=(.65,.43,.30),iris_colour=(.16,.30,.52),brow_thickness=.68,lip_colour=(.64,.41,.34),lip_fullness=.80,age_lines=0,hair_style=franklin_hair,controls=dict(EXPRS['franklin_child'][state],mouth_round=.18))
 return join(body,remove_parts(build_head(face),'fr',['lash[0-9]']),1364*p['height']/1680-.035,p['prefix'])
def lit_scene(kind,model,angle,close=False):
 h=PARAM[kind]['height'];focus={'sue_restored':1.64,'johnny_storm':1.66,'franklin_child':.923}[kind];dist=(.68 if kind=='franklin_child' else .84) if close else h*2.40
 return f'include "{model}.sculta"\n'+lighting(angle)+camera(angle,focus if close else h*.53,dist,focus if close else h*.51,27)
def make():
 for kind in PARAM:
  d=HERE/kind;d.mkdir(exist_ok=True);default='awake' if kind=='franklin_child' else 'calm';second={'sue_restored':'laugh','johnny_storm':'smile','franklin_child':'asleep'}[kind]
  for state in(default,second):
   src=build_memory(kind,state);name=kind if state==default else state+'_model';(d/(name+'.sculta')).write_text(src)
  for label,a,cl in [('front',0,False),('side',90,False),('hero',-32,False),('face',-13,True),('profile_face',90,True)]: (d/(label+'.sculta')).write_text(lit_scene(kind,kind,a,cl))
  (d/(second+'.sculta')).write_text(lit_scene(kind,second+'_model',-15,True))
  from finish import compact,lightweight
  src=(d/(kind+'.sculta')).read_text();(d/(kind+'_compact.sculta')).write_text(compact(src));(d/(kind+'_light.sculta')).write_text(compact(lightweight(src)));(d/'controls.json').write_text(json.dumps(dict(prefix=PARAM[kind]['prefix'],expressions=EXPRS[kind]),indent=2));print(kind,src.count('skin('),src.count('bone('),len(src))
if __name__=='__main__':make()
