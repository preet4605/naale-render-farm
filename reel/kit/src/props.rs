// Close-up inserts use a common frame: gutter centre, +Z towards the reader.
#[derive(Clone)]
pub struct Firework {p:V,a:V,b:V,r:f32,seed:i32,n:i32,k:Key<f32>}
impl Firework{
fn read(q:&N)->Self{
 q.only(&["kind","color","color2","at","seed","size","count","burst","hang"]);
 let col=|k,d|if q.has(k){color(&q.get(k))}else{color_word(d).unwrap()};
 Self{p:q.get("at").v3(),a:col("color","#b1dfff"),b:col("color2","#ffae38"),r:q.f("size",2.),seed:q.f("seed",1.) as i32,n:q.f("count",112.).clamp(1.,500.) as i32,k:if q.b("hang",false){Key::still(0.35)}else{kf(q,"burst",0.35)}}
}
fn draw(&self,t:f32,f:&mut Frame){
 let u=sat(self.k.at(t));let x=sat((u-0.35)/0.65);let fade=1.-ss(0.58,1.,x);
 let color=mixv(mixv(self.a,self.b,ss(0.,0.42,x)),v(1.,0.05,0.01),ss(0.44,0.95,x));
 f.lights.push(Light{p:self.p,c:color*((23.+65.*ss(0.,0.09,x)*(1.-ss(0.09,0.33,x)))*fade*ss(0.,0.3,u)),soft:10.,..Light::DEF});
 for i in 0..self.n{
 let h=|j|hash(i,j,self.seed);let a=h(1)*6.283185;let y=h(2)*2.-1.;let r=(1.-y*y).sqrt();
 let d=v(r*a.cos(),y,r*a.sin())*(self.r*(0.62+0.38*h(3)));
 let pos=|z:f32|self.p+d*(z*(1.58-0.58*z))-UP*(self.r*0.32*z*z);
 let c=color*(fade*(0.55+0.45*(h(4)*44.+x*39.).sin())*ss(0.,0.22,u));
 for j in 0..5{let k=j as f32/5.;let z=u*(0.52+0.30*x);f.sprites.push(Sprite{p:pos(u-z*k),to:pos(u-z*(k+0.2)),r:self.r*0.0023,c:c*((1.-k)*2.4),cover:0.})}
 f.sprites.push(Sprite{p:pos(u),to:pos(u),r:self.r*0.008,c:c*9.,cover:0.});
 }
}
}
fn rod(o:&mut Thing,a:V,b:V,r:f32,s:f32,m:u8){o.solids.push(Solid::one(S::Rod(b-a,r,s),a,m))}
fn egg(o:&mut Thing,p:V,b:V,m:u8){o.solids.push(Solid::one(S::Egg(b),p,m))}
struct Pen {ink:Key<f32>,black:u8,steel:u8,brass:u8,red:u8}
impl Pen{
 fn read(n:&N,m:&mut Mats)->Self{Self{ink:kf(n,"ink",0.),black:m.quick("plain","#11101a"),steel:m.quick("metal","#d4d7da"),brass:m.quick("metal","#cb9347"),red:m.quick("plain","#cd081a")}}
 fn make(&self,t:f32,tip:V,d:V)->Thing{
 let mut o=Thing::default();let u=d.cross(v(0.,0.,1.)).norm();let w=u.cross(d);let p=|x:f32|tip+d*x;
 rod(&mut o,p(0.028),p(0.198),0.004,0.0027,self.black);
 rod(&mut o,p(0.028),p(0.036),0.0044,0.0044,self.brass);
 for side in [-1.,1.]{
 let b=p(0.018)+u*(0.0018*side);
 rod(&mut o,tip+u*(0.00024*side),b,0.00021,0.00173,self.steel);
 rod(&mut o,b,p(0.028)+u*(0.001*side),0.00173,0.002,self.steel);
 }
 let ink=self.ink.at(t).clamp(-1.,1.);
 if ink>0.{egg(&mut o,tip+d*0.001,v(0.0016,0.002,0.0016)*ink,self.red)}
 let k=(-ink).max(0.);
 for i in -1..=1{
 let j=i as f32;let start=0.089*k*k;let end=if ink>0.{0.027}else{(start+0.036*(1.+j*0.22)).min(0.088)};
 if start>=end || ink.abs()<0.0001{continue}
 let path=|x:f32|{let a=j*0.9+0.12*(x*380.+j).sin();p(x)+(w*a.cos()+u*a.sin())*mix(0.00025,if x<0.028{0.0021}else{0.00422},sat(x/0.019))};
 for l in 0..7{let x=|n:i32|mix(start,end,n as f32/7.);let r=(if ink>0.{ink*0.00082}else{0.00074*ss(0.,0.04,k)})*(1.-l as f32*0.1);rod(&mut o,path(x(l)),path(x(l+1)),r,r*0.9,self.red)}
 }
 o
 }
}
#[derive(Clone,Debug)]
pub struct Page{u0:f32,du:f32,lines:Vec<(f32,f32,f32,u8,f32)>}
impl Page{
 pub fn paint(&self,m:&Mats,d:&Def,q:V,n:V,uv:Option<(f32,f32)>,p:V)->Mat{
 let (s,y)=uv.unwrap_or((if q.0<0.{0.}else{1.},0.5-q.1/0.334));let u=self.u0+self.du*s;
 let mut a=shade(d,&m.tex,q,p,n,0.,(q.2>0.).then(||((u-0.12)/0.76,(y-0.10)/0.80)).filter(|(x,y)|*x>=0.&&*x<=1.&&*y>=0.&&*y<=1.));
 if ((y*40.).fract()-0.5).abs()<0.026 {a.a=a.a*0.82}
 if (u-0.105).abs()<0.002 || (u-0.126).abs()<0.001 {a.a=a.a*v(1.,0.56,0.5)}
 if q.2>0.{for &(row,x,end,mat,wet) in &self.lines{
 let dy=y-row-0.001*(u*39.).sin()-0.0005*(u*118.).sin();
 if u>=x&&u<=end&&dy.abs()<0.0045+0.00055*(u*147.).sin(){a=shade(&m.d[mat as usize],&m.tex,q,p,n,0.,None);a.ro=0.8-0.66*wet;a.sp=0.03+0.25*wet;}
 }}
 a
 }
}
struct Stroke{right:bool,y:f32,x:(f32,f32),k:Key<f32>,mat:u8}
struct Insert{sleeve:Option<u8>,open:Key<f32>,pose:String,skin:u8,nail:u8,chalk:u8,long:f32,thin:f32,tremble:Key<f32>,pen:Option<Pen>,tip:Key<V>,follow:bool}
struct Ledger{open:Key<f32>,turn:Key<f32>,pages:[u8;3],cover:u8,thread:u8,stack:u8,dark:u8,white:u8,lines:Vec<Stroke>,hands:Vec<Insert>}
impl Ledger{
 fn read(q:&N,m:&mut Mats,nm:&Names)->Self{
 q.only(&["kind","at","rotate","scale","show","left","right","next","open","turn","strokes","hands"]);
 let pages=["left","right","next"].map(|key|if q.has(key){m.read(&q.get(key),"paper")}else{m.quick("paper","#efdfb8")});
 let lines=q.get("strokes").items().iter().map(|s|{
 s.only(&["page","x","y","k","mat"]);let page=s.s("page","right");s.get("page").pick(page,&["right","left"]);
 Stroke{right:page=="right",y:s.f("y",0.5),x:span(&s.get("x")),k:kf(s,"k",1.),mat:m.read(&s.get("mat"),"plain")}
 }).collect();
 let hands=q.get("hands").items().iter().map(|h|{
 h.only(&["who","target","tremble","hold","tip","sleeve","open"]);
 let Kind::Person(a)=&nm.cast[nm.who(&h.get("who"))].kind else{h.bad("needs a person")};
 let pose=h.s("target","write");h.get("target").pick(pose,&["write","thumb","corner","carry"]);
 let pen=h.get("hold");if !pen.none(){pen.only(&["kind","ink"]);pen.get("kind").pick(pen.s("kind","pen"),&["pen"]);}
 Insert{sleeve:h.has("sleeve").then(||m.read(&h.get("sleeve"),"cloth")),open:kf(h,"open",0.),pose:pose.into(),skin:a.skin,nail:if a.hand_thin<1.{m.quick("plain","#b9ad83")}else{a.nail},chalk:a.chalk.map_or(a.skin,|c|c[2]),long:a.hand_long,thin:a.hand_thin,tremble:kf(h,"tremble",0.),pen:(!pen.none()).then(||Pen::read(&pen,m)),tip:kv(h,"tip",v(0.12,0.,0.)),follow:!h.has("tip")}
 }).collect();
 Self{pages,lines,hands,open:kf(q,"open",1.),turn:kf(q,"turn",0.),cover:m.quick("cloth","#aa101e"),thread:m.quick("cloth","#ffe0a2"),stack:m.quick("paper","#dfc898"),dark:m.quick("plain","#170f19"),white:m.quick("cloth","#fff9ed")}
 }
 fn draw(&self,t:f32)->Thing{
 let mut o=Thing::default();let open=sat(self.open.at(t));let turn=sat(self.turn.at(t));let pi=std::f32::consts::PI;
 let mut left=Thing::default();
 for side in [-1.,1.]{
 let half=if side<0.{&mut left}else{&mut o};
 for (z,w,h,b,m) in [(-0.011,0.12,0.17,0.002,self.cover),(-0.0045,0.117,0.167,0.0045,self.stack)]{
 half.solids.push(Solid::one(S::Box(v(w,h,b),0.001),v(side*w,0.,z),m))}
 }
 for i in 0..6{let x=-0.016-i as f32*0.041;
 for s in [-1.,1.] {rod(&mut left,v(x,-0.157*s,-0.013),v(-0.016-((i+2)%6) as f32*0.041,0.157*s,-0.013),0.00058,0.00058,self.thread)}}
 for x in [-0.009,-0.232]{rod(&mut left,v(x,-0.159,-0.013),v(x,0.159,-0.013),0.0008,0.0008,self.thread)}
 for y in [-0.018,-0.014]{rod(&mut left,v(-0.24,y,-0.014),v(0.,y,-0.014),0.0014,0.0014,self.thread)}
 let rot=turned(v(0.,180.*(1.-open),0.));
 let mut corner=v(0.,0.,0.);
 let mut nib=None;
 // Integrate sheet tangents. A 2.1 radian change per page width bends the outer portion on a 111 mm radius.
 for j in [0,2,1]{
 let leaf=j==1;
 let half=if j==0{&mut left}else{&mut o};
 let lines:Vec<_>=self.lines.iter().filter(|s|j!=2&&s.right==leaf).map(|s|{
 let k=sat(s.k.at(t));(s.y,s.x.0,mix(s.x.0,s.x.1,k),s.mat,sat((k-s.k.at(t-1.))*40.))
 }).collect();
 let count=if leaf{24}else{10};
 let mut a=v(if j==0{-0.234}else{0.},0.,if leaf{0.0026}else{0.0007});
 for i in 0..count{
 let u=(i as f32+0.5)/count as f32;let x=if j==0{1.-u}else{u};
 let bend=if leaf{(pi*turn).sin()}else{0.};
 let angle=if leaf{pi*turn+2.1*bend*((u-0.56).max(0.)-0.096)}else{0.};
 let slope=0.025*(pi*x).cos()*(if j==0{-1.}else if leaf{(pi*turn).cos()}else{1.});
 let r=turned(v(-bend*2.2*u,-(angle+slope).to_degrees(),0.));
 let d=r[0]*(0.234/count as f32);
 let mut prim=Prim::new(S::Box(v(0.117/count as f32+0.00009,0.167,0.00052),0.),a+d*0.5);prim.r=r;
 let mut solid=Solid::new(vec![prim],self.pages[j]);
 solid.page=Some(Box::new(Page{u0:i as f32/count as f32,du:1./count as f32,lines:lines.clone()}));half.solids.push(solid);a+=d;
 if leaf{
    corner=a-r[1]*0.158-r[0]*0.007;
    // Use the same local coordinates as the surface shader, including the waviness.
    if let Some(&(row,_,end,_,_))=lines.last(){
      let u=end*count as f32-i as f32;
      if (0. ..=1.).contains(&u){
        let y=row+0.001*(end*39.).sin()+0.0005*(end*118.).sin();
        nib=Some(a-d*(1.-u)+r[1]*((0.5-y)*0.334)+r[2]*0.00052);
      }
    }
 }
 }
 }
 left.place(1.,&rot,v(0.,0.,0.006*(1.-open)));o.add(left);
 for i in 0..17{let y=-0.16+0.019*i as f32;rod(&mut o,v(0.,y,0.002),v(0.,y+0.011,0.002),0.0012,0.0012,self.thread)}
 for h in &self.hands{self.hand(&mut o,h,t,corner,nib)}
 o
 }
 fn hand(&self,o:&mut Thing,h:&Insert,t:f32,corner:V,nib:Option<V>){
 let mut g=Thing::default();
 let shake=hand_shake(t,h.tremble.at(t));
 let mut tip=h.tip.at(t)+shake;
 let mut flesh=vec![];
 let mut digit=|a:V,b:V,r:f32,s:f32|flesh.push(c(a,b,r,s));
 let mm=|x,y,z|v(x,y,z)*0.001;
 match h.pose.as_str(){
 "write"=>{
 if h.follow { if let Some(p)=nib {tip=p+shake} }
 let d=v(0.31,0.78,0.54).norm();
 if let Some(p)=&h.pen{g.add(p.make(t,v(0.,0.,0.),d))}
 let w=mm(167.,74.,84.);
 let palm=mm(99.,51.,55.);
 digit(w,palm,0.025,0.032);
 for i in 0..4{
 let j=i as f32;
 let a=mm(92.+j*4.,77.-j*17.,65.-j*10.);
 let b=mm(53.+j*3.,84.-j*21.,63.-j*12.);
 let end=[mm(24.,45.,30.),mm(21.,34.,17.),mm(51.,14.,11.),mm(71.,6.,10.)][i];
 let mid=mixv(b,end,0.51)+mm(-11.,5.,4.)*h.long;
 let r=0.010*h.thin;
 digit(w,a,0.013,0.012);digit(a,b,0.011,r);digit(b,mid,r,r*0.94);digit(mid,end,r*0.94,r*0.86);
 digit(w+mm(0.,0.,17.),a+mm(0.,0.,10.),0.002,0.003);
 egg(&mut g,end+mm(2.,4.,5.),mm(5.,8.,2.),h.nail);
 if i<2{egg(&mut g,end+mm(-3.,-3.,3.),mm(3.1,3.6,3.3),self.dark)}
 }
 digit(palm,mm(48.,32.,52.),0.019,0.014);digit(mm(48.,32.,52.),mm(21.,42.,41.),0.014,0.010);
 egg(&mut g,mm(25.,44.,50.),mm(9.,6.,2.),h.nail);
 self.cuff(&mut g,w);
 }
 "carry"=>{
 if h.follow{tip=mm(240.,-32.,0.)+shake;}
 let open=sat(h.open.at(t));
 let w=mm(126.,0.,0.);
 self.cuff(&mut g,w);
 digit(w,mm(44.,0.,0.),0.026,0.031);
 for i in 0..4{
 let y=i as f32*18.-27.;
 let joint=mixv(mm(4.,y,-25.),mm(4.,y*1.5,-6.),open);
 digit(mm(56.,y,-6.),joint,0.012,0.009);
 digit(joint,mixv(mm(-66.*h.long,y,-22.),mm(-62.*h.long,y*2.1,4.),open),0.009,0.008);
 }
 digit(mm(64.,12.,8.),mm(12.,26.,33.),0.019,0.014);
 digit(mm(12.,26.,33.),mixv(mm(-41.,14.,30.),mm(-20.,62.,34.),open),0.014,0.011);
 egg(&mut g,mixv(mm(-36.,15.,40.),mm(-20.,62.,44.),open),mm(10.,7.,2.3),h.nail);
 }
 _=>{
 let pinch=h.pose=="corner";
 if pinch{tip=corner+shake}
 let s=if pinch{1.}else{-1.};
 // Keep the pinch across the sheet normal while the wrist trails below the edge.
 let angle=std::f32::consts::PI*sat(self.turn.at(t));
 let angle=angle+0.67*angle.sin();
 let normal=v(-angle.sin(),0.,angle.cos());
 let p=|x:f32,y:f32,z:f32|if pinch{
    let k=ss(0.,44.,x);
    mixv(normal*(z*0.001)+mm(0.,y,x),mm(x,y-17.,z+12.),k)
 }else{mm(s*x,y,z)};
 digit(p(144.,-42.,29.),p(79.,-30.,23.),0.026,0.032);
 digit(p(89.,-22.,25.),p(37.,-5.,14.),0.021,0.014);
 rod(&mut g,p(39.,-6.,14.),p(0.,0.,12.),0.014,0.011,h.chalk);
 egg(&mut g,p(5.,0.,22.),mm(10.,7.,2.4),self.white);
 for i in 0..4{let j=i as f32;
 let b=p(44.+j*6.,-21.-16.*j,if pinch{-13.}else{12.});
 digit(p(93.,-24.-j*10.,23.),b,0.014,0.010);
 digit(b,p(if pinch&&i>0{20.+j*11.}else{j*13.},if pinch&&i==0{0.}else{-25.-j*15.},if pinch{-11.}else{11.}),0.010,0.009);
 }
 if let Some(mat)=h.sleeve{
 rod(&mut g,p(140.,-42.,29.),p(620.,-170.,75.),0.03,0.046,mat);
 }else{rod(&mut g,p(140.,-42.,29.),p(290.,-81.,45.),0.03,0.042,self.white);}
 }
 }
 g.groups.push(Group::new(flesh,0.004,h.skin,0));
 g.place(1.,&EYE3,tip);o.add(g);
 }
 fn cuff(&self,o:&mut Thing,w:V){
 let mut cuff=Solid::one(S::Cyl(0.038,0.030,0.001),w+v(0.03,0.,0.),self.white);
 cuff.cut.push(Prim::new(S::Cyl(0.034,0.035,0.),w+v(0.03,0.,0.)));
 o.solids.push(cuff.turn(v(0.,0.,90.)));
 rod(o,w+v(0.024,0.,0.),w+v(0.34,0.,0.),0.029,0.049,self.dark)
 }
}

fn hand_shake(t:f32,k:f32)->V { v((t*63.).sin(),(t*70.).sin(),0.)*(sat(k)*0.0013) }
