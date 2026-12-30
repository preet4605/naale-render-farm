"""Editable native Doombot fictional visual sentries. Four variants, 15-bone hero,
bone-free distant LOD. Nonfunctional fantasy prop geometry; no downloaded 3D meshes."""
from pathlib import Path
from math import pi,sin,cos
import json
HERE=Path(__file__).resolve().parent
def num(a):return ('%.6f'%a).rstrip('0').rstrip('.') if abs(a)>5e-7 else '0'
def vec(a):return '('+','.join(num(float(x)) for x in a)+')'
VARIANTS={'watch':dict(h=1.96,w=.98,hood=1,shoulder=.95,mask=0,cloak=1,green=(.075,.17,.074)),'bulwark':dict(h=2.08,w=1.16,hood=1,shoulder=1.23,mask=1,cloak=1,green=(.051,.132,.063)),'warden':dict(h=1.91,w=.98,hood=.55,shoulder=1.03,mask=2,cloak=.72,green=(.085,.19,.083)),'scout':dict(h=1.84,w=.84,hood=.20,shoulder=.87,mask=3,cloak=.48,green=(.065,.14,.060))}
class Bot:
 def __init__(self,prefix,variant,lod,origin,rig):
  self.p=prefix;self.v=VARIANTS[variant];self.f=self.v['h']/1.96;self.w=self.v['w'];self.lines=['units("m")'];self.org=origin;self.rig=rig;self.seg=10 if lod else 24;self.lod=lod
 def pt(self,a):return (a[0]*self.w*self.f+self.org[0],a[1]*self.f+self.org[1],a[2]*self.f+self.org[2])
 def mat(self,n,s):self.lines.append(f'mat_def("{self.p}_a_{n}",{s})')
 def bone(self,n,a,b,parent=None):
  if self.rig:self.lines.append(f'bone(name="{self.p}_b_{n}",at={vec(self.pt(a))},to={vec(self.pt(b))}'+(f',parent="{self.p}_b_{parent}"'if parent else '')+')')
 def part(self,n,e,m,b):
  p=self.p+'_m_'+n;self.lines.append(p+' = '+e+f' | mat("{self.p}_a_{m}")')
  if self.rig and b:self.lines.append(f'skin(part="{p}",bones=["{self.p}_b_{b}"],max_influences=1,skinning="dqs")')
 def loft(self,n,rows,m,b,seg=None):
  k=seg or self.seg;R=[]
  for z,x,y,rx,ry in rows:
   ring=[self.pt((x+rx*sin(2*pi*j/k),y-ry*cos(2*pi*j/k),z))[:2]for j in range(k)]
   R.append('('+num(self.pt((x,y,z))[2])+',['+','.join(vec(a)for a in ring)+'])')
  self.part(n,'loft(['+','.join(R)+']) | smooth(angle=48)',m,b)
 def sphere(self,n,p,r,m,b):self.part(n,f'sphere(1,segs={10 if self.lod else 16},rings={6 if self.lod else 10}) | scale{vec((r[0]*self.w*self.f,r[1]*self.f,r[2]*self.f))} | move{vec(self.pt(p))} | smooth(angle=60)',m,b)
 def tube(self,n,p,r,m,b):self.part(n,'tube(['+','.join(vec(self.pt(a))for a in p)+f'],r={num(r*self.f)},segs={6 if self.lod else 9}) | smooth(angle=55)',m,b)
 def box(self,n,p,sz,m,b):self.part(n,f'box{vec((sz[0]*self.w*self.f,sz[1]*self.f,sz[2]*self.f))} | move{vec(self.pt(p))}',m,b)
 def sheet(self,n,grid,t,m,b):self.part(n,'sheet(['+','.join('['+','.join(vec(self.pt(a)) for a in row)+']'for row in grid)+f'],t={num(t*self.f)}) | smooth(angle=48)',m,b)
 def build(self):
  v=self.v
  for n,s in {'iron':'color=(.43,.48,.49),metallic=.68,roughness=.48','edge':'color=(.68,.72,.70),metallic=.80,roughness=.43','steel':'color=(.22,.28,.30),metallic=.70,roughness=.49','dark':'color=(.032,.044,.043),metallic=.32,roughness=.70','gasket':'color=(.018,.022,.025),roughness=.77','green':f'color={vec(v["green"])},roughness=.87','green_edge':'color=(.16,.25,.10),roughness=.83','bronze':'color=(.36,.275,.13),metallic=.69,roughness=.51','red':'color=(.35,.025,.028),emissive=(1,.045,.04),emissive_strength=2.5,roughness=.47'}.items():self.mat(n,s)
  self.bone('pelvis',(0,0,.91),(0,0,1.10));self.bone('chest',(0,0,1.1),(0,0,1.55),'pelvis');self.bone('head',(0,0,1.68),(0,0,1.94),'chest')
  for s,h in ((-1,'l'),(1,'r')):
   self.bone('upperarm_'+h,(s*.245,0,1.49),(s*.351,-.022,1.18),'chest');self.bone('forearm_'+h,(s*.351,-.022,1.18),(s*.391,-.055,.96),'upperarm_'+h);self.bone('hand_'+h,(s*.391,-.055,.96),(s*.41,-.07,.82),'forearm_'+h)
   self.bone('thigh_'+h,(s*.11,0,.945),(s*.12,-.025,.53),'pelvis');self.bone('shin_'+h,(s*.12,-.025,.53),(s*.135,.005,.12),'thigh_'+h);self.bone('foot_'+h,(s*.135,.005,.12),(s*.135,-.16,.04),'shin_'+h)
  self.loft('torso_inner',[(.99,0,0,.16,.10),(1.12,0,0,.19,.12),(1.27,0,0,.205,.13),(1.44,0,0,.245,.125),(1.55,0,0,.19,.095)],'dark','chest')
  self.loft('cuirass',[(1.18,0,0,.18,.115),(1.25,0,0,.22,.147),(1.36,0,0,.255,.158),(1.48,0,0,.26,.136),(1.55,0,0,.17,.10)],'iron','chest')
  for h,s in (('l',-1),('r',1)):
   grid=[]
   for z,x1,x2,y in [(1.27,.018,.17,-.15),(1.32,.013,.235,-.16),(1.43,.04,.23,-.153),(1.49,.10,.18,-.12)]:grid.append([(s*x,y+.045*(x/x2)**2,z)for x in [x1+(x2-x1)*j/7 for j in range(8)]])
   self.sheet('chest_panel_'+h,grid,.014,'steel','chest');self.tube('chest_etched_'+h,[(s*.025,-.162,1.285),(s*.14,-.146,1.29),(s*.226,-.115,1.345),(s*.211,-.118,1.431)],.003,'edge','chest')
   if not self.lod:
    for j,z in enumerate((1.30,1.32,1.34)):self.tube('chest_vent_'+h+str(j),[(s*.12,-.164,z),(s*.19,-.142,z+.008)],.0028,'gasket','chest')
  for j,z in enumerate((1.05,1.115,1.174)):self.loft('rib_band'+str(j),[(z-.022,0,0,.177+j*.012,.118+j*.007),(z+.023,0,0,.18+j*.012,.12+j*.007)],'steel','chest')
  self.loft('pelvis_armor',[(.88,0,0,.16,.10),(.94,0,0,.195,.135),(1.02,0,0,.185,.12),(1.055,0,0,.164,.10)],'iron','pelvis');self.loft('belt',[(1.02,0,0,.19,.133),(1.055,0,0,.19,.133),(1.065,0,0,.181,.12)],'green_edge','pelvis');self.sphere('belt_clasp',(0,-.14,1.044),(.045,.017,.043),'bronze','pelvis')
  bottom=.61+.15*(1-v['cloak'])
  for s,h in ((-1,'l'),(1,'r')):
   rows=[]
   for j,z in enumerate((bottom,bottom+.1,.84,.96,1.035)):
    xw=.098+.035*(1-z);rows.append([(s*(.055+xw*u),-.142-.02*(1-z)+.012*cos(u*3*pi+j*.2),z+.022*cos(2*pi*u))for u in [k/12 for k in range(13)]])
   self.sheet('tabard_'+h,rows,.008,'green','pelvis');self.tube('tabard_hem_'+h,rows[0],.0042,'green_edge','pelvis')
  self.loft('neck',[(1.54,0,0,.058,.057),(1.59,0,0,.065,.065),(1.66,0,0,.058,.057)],'dark','chest');self.loft('cranial_shell',[(1.61,0,0,.058,.065),(1.67,0,0,.091,.083),(1.75,0,0,.108,.10),(1.84,0,0,.103,.093),(1.91,0,0,.075,.07),(1.945,0,0,.028,.03)],'steel','head')
  def face(name,rows,mat):self.sheet(name,[[(w*u,-d+.033*abs(u)**1.6,z)for u in(-1,-.72,-.38,0,.38,.72,1)]for z,w,d in rows],.009,mat,'head')
  face('mask_brow',[(1.776,.094,.107),(1.802,.104,.117),(1.863,.091,.113),(1.900,.052,.095)],'iron');face('mask_jaw',[(1.638,.045,.076),(1.672,.075,.109),(1.714,.091,.123),(1.751,.099,.119)],'iron');face('eye_recess',[(1.747,.098,.120),(1.787,.104,.125),(1.796,.097,.12)],'dark')
  for s,h in((-1,'l'),(1,'r')):
   sl=.006*(v['mask']%3-1)
   rows=[[(s*x,y,z)for x,y,z in row]for row in [[(.018,-.129,1.766),(.057,-.124,1.767+sl),(.083,-.109,1.770+sl)],[(.018,-.130,1.777),(.057,-.125,1.780+sl),(.083,-.111,1.777+sl)]]]
   self.sheet('red_eye_'+h,rows,.002,'red','head');self.tube('brow_rail_'+h,[(s*.012,-.122,1.798),(s*.064,-.111,1.814),(s*.089,-.100,1.836)],.004,'edge','head');self.tube('jaw_seam_'+h,[(s*.039,-.112,1.677),(s*.063,-.101,1.693),(s*.082,-.101,1.724)],.0032,'steel','head');self.sphere('temple_bolt_'+h,(s*.106,.005,1.786),(.012,.017,.025),'edge','head')
   for j in range(2 if self.lod else 4):
    x=s*(.013+j*.014);self.box('mouth_slot_'+h+str(j),(x,-.126+abs(x)*.13,1.711),(.005,.004,.021-.001*j),'gasket','head')
  face('nasal_bridge',[(1.731,.014,.127),(1.761,.014,.141),(1.805,.017,.132),(1.845,.013,.119)],'edge')
  if v['hood']>.3:
   rows=[]
   # Deep cloth hood: closed over the forehead, front edge stands before the face; from the side the
   # crown slopes back to ONE soft point (z 1.83), then tucks in to the neck. Never a box.
   for z,w,dy_f,dy_b,l,tip in [
    (1.630,.128,.135,.112,1.02,0),
    (1.700,.143,.170,.138,.72,0),
    (1.770,.148,.183,.180,.52,.25),
    (1.825,.142,.186,.262,.38,1),
    (1.875,.128,.180,.205,.27,.55),
    (1.925,.104,.165,.140,.17,.2),
    (1.965,.072,.130,.088,.11,0),
    (1.990,.038,.082,.040,.07,0),
    (1.999,.006,.040,.006,.05,0),
   ]:
    ring=[]
    for i in range(31):
     a=l+(2*pi-2*l)*i/30
     ca=cos(a); back=max(0,-ca)
     y=(dy_f if ca>=0 else dy_b)*(-ca) if ca>=0 else dy_b*back**(1+2.2*tip)+.06*tip*(1-back**2)*(back>0)
     ring.append((w*sin(a)*(1-.30*tip*back**4),.004+y,z-.010*tip*back**6))
    rows.append(ring)
   self.sheet('hood',rows,.006,'green','head')
   for s,h in((-1,'l'),(1,'r')):self.tube('hood_edge_'+h,[row[0 if s>0 else -1]for row in rows],.0055,'green_edge','head')
  for s,h in((-1,'l'),(1,'r')):
   U='upperarm_'+h;F='forearm_'+h;H='hand_'+h;T='thigh_'+h;S='shin_'+h;FO='foot_'+h
   self.sphere('shoulder_gasket_'+h,(s*.248,0,1.46),(.095,.09,.105),'dark',U);W=v['shoulder']
   self.loft('pauldron_'+h,[(1.39,s*.267,0,.10*W,.094),(1.43,s*.267,0,.119*W,.106),(1.50,s*.247,0,.129*W,.109),(1.56,s*.23,0,.087*W,.087),(1.58,s*.224,0,.050*W,.055)],'iron',U)
   for j,z in enumerate((1.407,1.436)):self.tube('pauldron_trim_'+h+str(j),[(s*.265+.102*W*sin(a),-.100*cos(a),z)for a in[k*pi/10 for k in range(21)]],.0038,'edge',U)
   self.loft('bicep_'+h,[(1.205,s*.342,-.018,.058,.061),(1.245,s*.325,-.012,.071,.072),(1.37,s*.282,0,.083,.080),(1.43,s*.264,0,.078,.076)],'steel',U);self.sphere('elbow_'+h,(s*.351,-.022,1.18),(.071,.062,.070),'dark',F);self.sphere('elbow_bolt_'+h,(s*.413,-.021,1.18),(.015,.036,.036),'edge',F)
   self.loft('vambrace_'+h,[(.975,s*.391,-.055,.055,.052),(1.005,s*.387,-.052,.067,.060),(1.105,s*.370,-.040,.082,.077),(1.163,s*.354,-.024,.071,.067)],'iron',F)
   self.sheet('vambrace_raised_'+h,[[(s*(.377+x),-.123+.018*abs(x)/.049,z)for x in(-.044,-.021,0,.021,.044)]for z in(1.028,1.063,1.105,1.131)],.009,'steel',F)
   if not self.lod:
    for j,z in enumerate((1.057,1.072,1.087)):self.tube('vambrace_slot_'+h+str(j),[(s*.386-.024,-.134,z),(s*.386+.024,-.134,z)],.0027,'gasket',F)
   self.loft('wrist_band_'+h,[(.945,s*.393,-.056,.058,.052),(.975,s*.391,-.055,.058,.052)],'edge',H);self.sphere('palm_'+h,(s*.397,-.063,.900),(.045,.032,.066),'dark',H)
   for j,y in enumerate((-.091,-.071,-.051,-.031)):
    length=(.085,.094,.089,.074)[j];self.loft('digit_'+h+str(j),[(.858-length*.68,s*.399,y,.012,.011),(.858-length*.20,s*.405,y,.016,.014),(.863,s*.407,y,.016,.014),(.894,s*.404,y,.013,.012)],'iron',H,10)
   self.tube('thumb_'+h,[(s*.366,-.087,.932),(s*.359,-.108,.893),(s*.371,-.119,.862)],.015,'edge',H)
   self.loft('thigh_'+h,[(.54,s*.12,-.024,.09,.077),(.60,s*.12,-.008,.106,.09),(.89,s*.11,0,.116,.104),(.945,s*.11,0,.083,.086)],'steel',T);self.sheet('thigh_panel_'+h,[[(s*.12+.076*u,-.105+.028*abs(u),z)for u in(-1,-.5,0,.5,1)]for z in(.635,.725,.84,.897)],.012,'iron',T)
   self.sphere('knee_gasket_'+h,(s*.12,-.025,.53),(.087,.073,.07),'dark',S);self.sphere('knee_plate_'+h,(s*.12,-.095,.528),(.080,.034,.062),'iron',S)
   self.loft('greave_'+h,[(.13,s*.135,.002,.062,.063),(.18,s*.135,.001,.080,.070),(.29,s*.131,-.006,.101,.084),(.455,s*.124,-.02,.094,.083),(.49,s*.12,-.022,.077,.070)],'iron',S)
   self.sheet('shin_keel_'+h,[[(s*.133+.056*u,-.085+.021*abs(u),z)for u in(-1,-.5,0,.5,1)]for z in(.19,.29,.42,.465)],.014,'steel',S);self.tube('shin_rail_'+h,[(s*.132,-.105,.20),(s*.13,-.116,.31),(s*.127,-.112,.436)],.004,'edge',S)
   self.loft('boot_'+h,[(.004,s*.135,-.055,.087,.157),(.028,s*.135,-.066,.087,.16),(.068,s*.135,-.064,.085,.152),(.108,s*.135,-.018,.074,.095),(.14,s*.135,.002,.065,.067)],'dark',FO);self.loft('toe_shell_'+h,[(.034,s*.135,-.105,.087,.115),(.07,s*.135,-.11,.086,.11),(.096,s*.135,-.085,.068,.083)],'iron',FO);self.box('sole_'+h,(s*.135,-.065,.004),(.179,.32,.008),'gasket',FO)
  return '\n'.join(self.lines)+'\n'
def build(variant='watch',prefix='db_watch',lod=0,origin=(0,0,0),rig=True,pose='guard'):
 src=Bot(prefix,variant,lod,origin,rig).build()
 if rig and pose!='rest':
  rows={'guard':{'forearm_l':(-12,0,0),'forearm_r':(-12,0,0)},'march':{'thigh_l':(-19,0,0),'shin_l':(21,0,0),'thigh_r':(12,0,0),'shin_r':(6,0,0),'upperarm_l':(14,0,0),'upperarm_r':(-15,0,0)},'brace':{'forearm_l':(-29,0,0),'forearm_r':(-20,0,0),'head':(0,0,8)},'fallen':{'pelvis':(0,0,0),'chest':(-25,0,0),'forearm_l':(-69,0,0),'thigh_l':(-42,0,0)}}[pose]
  for n,r in rows.items():src+=f'key(node="{prefix}_b_{n}",t=0,rot={vec(r)})\n'
 return src
def lights():return 'post(exposure=.9,tonemap="aces",bloom=.07,vignette=.04,ao=.13,ao_radius=.035)\nsun(dir=(.44,.62,-.70),color=(1,.88,.72),intensity=2.0)\nsky(elevation=38,azimuth=145,turbidity=3,strength=.73)\nstage=box(70,70,.04,at=(0,0,-.02)) | mat("floor",color=(.07,.09,.08),roughness=.80)\n'
if __name__=='__main__':
 for v in VARIANTS:
  p='db_'+v;src=build(v,p);(HERE/'assets'/(p+'.sculta')).write_text(src);(HERE/'assets'/(p+'_lod.sculta')).write_text(build(v,p+'_lod',lod=1,rig=False,pose='rest'));(HERE/('view_'+p+'.sculta')).write_text(src+lights()+'camera(eye=(2.05,-4.4,1.3),target=(0,0,.99),fov=26)\n')
 src=[build(v,'db_line_'+str(i),lod=1,origin=(x,0,0),rig=False,pose='rest').replace('units("m")\n','') for i,(v,x)in enumerate(zip(VARIANTS,(-1.65,-.55,.55,1.65)))]
 (HERE/'view_db_lineup.sculta').write_text('units("m")\n'+''.join(src)+lights()+'camera(eye=(0,-6.6,1.2),target=(0,0,1.04),fov=35)\n')
 (HERE/'db_controls.json').write_text(json.dumps(dict(variants=VARIANTS,poses=['rest','guard','march','brace','fallen'],hero_bones=15,lod_bones=0,units='m',front='-Y',soles_z=0),indent=2))
