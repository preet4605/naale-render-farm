"""Restored Sue: the same original blonde side-parted bob, rebuilt as fitted
closed volume and independent tapered soft relief lock patches."""
from math import sin,cos,pi,sqrt
def restored_hair(mat,loft,line,section,depth,rng,patch):
 for n,c,r in [('bobbase',(.45,.32,.17),.74),('bobmid',(.48,.35,.19),.73),('boblite',(.54,.41,.24),.73),('bobroot',(.39,.28,.14),.77)]:
  mat(n,c,r,',noise_scale=690,noise_color=.13')
 def hairline(a):
  sa=(a+pi)%(2*pi)-pi;az=abs(sa)
  return 239-20*sin(az)**2-92*(1-cos(az))/2 + 7*sin(sa*2.4)
 def surf(a,z,d=0):
  q=min(291.5,z);r,f,b=section(q);co=cos(a);x=r*sin(a);dd=depth(x,q) if co>0 else (f-b)/2+(f+b)*co/2
  # asym bob mass: below temple broaden side and nape, while forehead cutout
  # tapers inward into native scalp; no detached vertical sheets.
  az=abs((a+pi)%(2*pi)-pi);sl=min(1,max(0,(az-.75)/.6))
  vol=(4.8+7.0*sl*sin(pi*max(0,min(1,(z-98)/190)))+2.5*sin(a*3+z*.032))
  if z<hairline(a):vol=max(-7,vol-(hairline(a)-z)*.70)
  if z>292:
   f=max(.15,1-(z-292)*.18);x*=f;dd*=f;vol*=f
  return x+(vol+d)*sin(a),-dd-(vol+d)*co,z
 # Actual closed skull mass, fitting the exact inherited Sue forehead and cheeks.
 rings=[]
 for z in (106,113,124,136,151,165,178,193,208,220,232,243,254,264,275,284,290,294,297,299):
  rings.append((z,[surf(i*2*pi/80,z)[:2] for i in range(80)]))
 loft('restored_bob_mass',rings,'bobbase')
 for j in range(50):
  a0=(j+.5)*2*pi/50-pi;az=abs(a0)
  # part slightly off-centre; broad sweeping arcs toward temple.
  low=hairline(a0)+rng.uniform(1,5); high=284-5*sin(a0)**2+rng.uniform(-3,3)
  # avoid geometrically singular scalp crown; vary endpoint staggering
  sweep=(.36+.27*cos(a0))*(1 if a0>-.22 else -1)
  rows=[]
  for i in range(15):
   t=i/14;z=low+(high-low)*t;a=a0+sweep*sin(t*pi/2)
   w=.021+.033*sin(pi*t)
   rows.append([surf(a+u*w,z,.16+(1-u*u)*(.25+.85*sin(pi*t)))for u in(-1,-.55,0,.55,1)])
  patch('restored_lock'+str(j),rows,('bobmid','boblite','bobbase','bobmid','bobroot')[j%5],th=.08)
 # A few larger soft side locks extend away from jaw and readable on silhouette.
 for sign,h in [(-1,'l'),(1,'r')]:
  for j in range(8):
   a0=sign*(1.05+.145*j);zlo=max(109,hairline(a0)+1.0)-3*sin(j*.7);zhi=253-6*sin(j*.5)
   rows=[]
   for i in range(16):
    t=i/15;z=zlo+(zhi-zlo)*t;a=a0+sign*.10*sin(pi*t)
    w=.035+.029*sin(pi*t)
    rows.append([surf(a+u*w,z,.36+(1-u*u)*(.50+.95*sin(pi*t)))for u in(-1,-.5,0,.5,1)])
   patch('restored_bob_relief_'+h+str(j),rows,'bobmid' if j%3 else 'boblite',th=.11)

 # Full jaw-length bob volume, same prior silhouette but actual closed sculpted
 # flattened lobes with varied curved taper and subtle ridge lines.
 for sign,h in [(-1,'l'),(1,'r')]:
  for j in range(6):
   y0=-6+13*j
   zlo=96+5*j+4*sin(j*.9)+3*sign
   x0=sign*(74+3*sin(j*.7))
   rr=[]
   for t,r in [(0,.15),(.08,.58),(.23,.88),(.44,1),(.67,.90),(.85,.65),(1,.15)]:
    z=zlo+(254-zlo)*t
    # smooth side part curves inward at crown, and outward near jaw.
    x=sign*(abs(x0)+4*sin(pi*t)-15*t*t)
    y=y0+4*sin(pi*t)-7*t
    rx=(8.4+1.7*sin(j*.8))*r;ry=(11.6+1.5*cos(j*.7))*r
    rr.append((z,[(x+rx*cos(k*pi/12),y+ry*sin(k*pi/12))for k in range(24)]))
   loft('bob_formed_lobe_'+h+str(j),rr,'bobbase' if j%3 else 'bobmid')
