from math import sin,cos,pi,sqrt
SIDES=[(-1,"l"),(1,"r")]
def crown_hair(mat,loft,line,section,depth,rng,patch):
    for n,c,r,m in [('crownsteel',(.075,.078,.104),.28,.75),('crownedge',(.21,.22,.29),.25,.8),('crownred',(.35,.02,.042),.34,.42),
                         ('hairbase',(.30,.30,.29),.56,0),('hairshade',(.18,.18,.185),.58,0),('hairlight',(.55,.55,.54),.48,0)]:
        mat(n,c,r,',metallic='+str(m))
    # Sweep the helmet from the nape to the crown, leaving cheeks and eyes readable.
    def helmet(z,a):
        r,f,back=section(z)
        x=(r+5)*sin(a);d=depth(x*r/(r+5),z) if cos(a)>0 else (f-back)/2+(f+back)*cos(a)/2
        return (x,-d-6*cos(a),z)
    # Medieval diadem brow: contoured arch above the two exposed brows, symmetrical angular points.
    for s,h in SIDES:
        rows=[]
        for j,z in enumerate((197,211,226,241,258,272,283,291)):
            lo=[.99,.82,.63,.46,.35,.32,.29,.23][j]
            rows.append([helmet(z,s*(lo+(pi-lo)*i/22)) for i in range(23)])
        patch('crown_shell_'+h,rows,'crownsteel',th=2.2)
        line('crown_arch_'+h,[row[0] for row in rows],1.5,'crownedge')
        # Fluted side panels forward over the temple, ending outside cheek silhouette.
        pts=[(s*53, -depth(53,208)-2,208),(s*63,-depth(63,194)-2,194),(s*66,-depth(66,169)-2,169),(s*63,-depth(63,157)-2,157)]
        line('temple_ridge_'+h,pts,2,'crownedge')
        for i,(z,a) in enumerate(((229,1.18),(249,1.03),(270,.72))):
            x,y,_=helmet(z,s*a)
            rings=[(z-6,[(x+8*cos(j*pi/5),y+7*sin(j*pi/5)) for j in range(10)]),
                    (z+2,[(x+s*5+8*cos(j*pi/5),y+7*sin(j*pi/5)) for j in range(10)]),
                    (z+25,[(x+s*17+4*cos(j*pi/5),y+6+3*sin(j*pi/5)) for j in range(10)]),
                    (z+43,[(x+s*27+cos(j*pi/5),y+10+sin(j*pi/5)) for j in range(10)])]
            loft('horn'+str(i)+'_'+h,rings,'crownsteel')
        # Continuous silver-blond swept bob under the closed crown, with a broad
        # asymmetric hem and a coherent side/nape contour. Scalp-like geometry,
        # not a bundle of cylinders. Lightly relief-sculpted overlapping strands.
        def hair_shell(t,u):
            a=.86+(pi-.86)*u
            low=76+14*sin(pi*u)+13*cos(3*pi*u)+5*s*sin(2*pi*u)
            z=low+(274-low)*t
            r,f,back=section(max(115,min(z,274)))
            width=(73+9*sin(pi*(t*.85+.03)))*(1-.32*max(0,(z-215)/59))
            x=s*(width*sin(a)+1.5*sin(u*8*pi+3*t)*sin(pi*t))
            y=20-(54+8*sin(pi*t))*cos(a)
            # Smooth opening at outer jaw, back wrapping seamlessly.
            y+=2*cos(10*pi*u+1.5*t)*sin(pi*t)
            return x,y,z
        mass=[[hair_shell(i/20,j/30) for j in range(31)] for i in range(21)]
        patch('coherent_bob_'+h,mass,'hairbase',th=.8)
        for i in range(12):
            u=(i+.5)/12
            rows=[]
            for j in range(17):
                t=.03+.95*j/16
                row=[]
                for k in range(5):
                    uu=max(0,min(1,u+.021*(k-2)/2+.023*sin(pi*t+i*.29)))
                    x,y,z=hair_shell(t,uu)
                    a=.86+(pi-.86)*uu
                    lift=.5+1.25*sin(pi*t)*sin(pi*k/4)
                    row.append((x+s*lift*sin(a),y-lift*cos(a),z))
                rows.append(row)
            patch('bob_swept_relief_'+h+str(i),rows,'hairbase' if i%4 else 'hairshade',th=.25)
    # Thick side-swept silver forelock, sculpted wide and tapered with soft
    # elliptical cross-section. Continuous overlapping volume over the temple
    # instead of a detached straight stripe.
    rows=[]
    for z,x,rx,ry in ((195,-70,2.5,2.2),(206,-67,7,4),(220,-59,10,5.3),
                         (237,-47,13,6.5),(253,-33,14,7),(270,-23,12,6),
                         (282,-12,8,4.5),(290,-3,2,1.5)):
        y=-depth(x,z)-9-4*sin((z-195)*pi/95)
        rows.append((z,x,y,rx,ry))
    loft('silver_sweep_forelock',[(z,[(x+rx*cos(j*pi/12),y+ry*sin(j*pi/12))for j in range(24)])for z,x,y,rx,ry in rows],'hairbase')
    for i in range(5):
        v=(i-2)*.27
        line('silver_sweep_strand'+str(i),[(x+v*rx,y-ry*sqrt(1-v*v)-.35,z)for z,x,y,rx,ry in rows],.45,'hairlight' if i%2 else 'hairshade')
    brow=[(0,-depth(0,236)-7,236),(0,-depth(0,216)-6,216)]
    # Sculpted mask sockets: dark, sharply edged plate above each lid,
    # preserving the entire exposed eye opening and its expression.
    for s,h in SIDES:
        rows=[]
        for v in range(7):
            t=v/6
            row=[]
            for j in range(19):
                u=j/18
                x=s*(11+49*u)
                low=183+7*sin(pi*u)+3*u
                high=207+8*sin(pi*u)+12*u
                z=low+(high-low)*t
                r,_,_=section(z);x=max(-r*.91,min(r*.91,x))
                row.append((x,-depth(x,z)-1.9-1.6*sin(pi*t)*sin(pi*u),z))
            rows.append(row)
        patch('mask_brow_'+h,rows,'crownsteel',th=.7)
        line('mask_brow_edge_'+h,rows[0],.85,'crownedge')
    # Tall fitted neck collar, curved in real geometry. Separate neck-mounted
    # shell follows the head rig; stop below jaw to avoid crossing face.
    rings=[]
    for z,offset in ((0,4),(12,5),(29,4.5),(45,3),(59,2.4)):
        r,f,back=section(z)
        rings.append((z,[((r+offset)*sin(a*pi/24),-(f+back)/2*cos(a*pi/24)-(f-back)/2-offset*cos(a*pi/24)) for a in range(48)]))
    loft('neck_collar',rings,'crownsteel','neck')
    line('neck_lip',[(x,y,59.2) for x,y in rings[-1][1]],1.1,'crownedge','neck')
    # central faceted crest made from a small goldless angular crest; front open.
    rows=[]
    for z,w in ((211,2),(220,11),(236,15),(255,11),(280,5),(291,1)):
        y=-depth(min(10,w),min(292,z))-6 if z<=292 else -4
        rows.append((z,[(w*cos(j*pi/4),y+max(1,w*.32)*sin(j*pi/4)) for j in range(8)]))
    loft('center_crest',rows,'crownsteel')
    line('center_crest_ridge',[(0,-depth(0,z)-9,z) for z in (220,236,255,276)],1.5,'crownedge')

MALICE_FACE=dict(prefix='ms',head_height=.239,face_width=.142,jaw_width=.091,
 eye_size=1.03,eye_tilt=1.6,chin=1.14,cheek_fullness=1.19,nose_width=.91,nose_length=1.05,
 skin_colour=(.48,.335,.278),iris_colour=(.044,.19,.52),brow_thickness=.78,lip_colour=(.17,.056,.066),
 lip_fullness=1.25,freckles=0,age_lines=.6,hair_style=crown_hair)
