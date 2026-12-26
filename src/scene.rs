//! World and characters as signed distance fields. Metres, y up. Door wall at x=-2.2, porch at x<-2.45.
use crate::m::*;
pub mod mt{pub const PLASTER:u8=0;pub const STONE:u8=1;pub const DOOR:u8=2;pub const IRON:u8=3;pub const BEAM:u8=4;pub const SK_A:u8=5;pub const SK_D:u8=6;pub const SK_N:u8=7;pub const SHIRT_A:u8=8;pub const PANTS:u8=9;pub const SHIRT_D:u8=10;pub const LUNGI:u8=11;pub const INDIGO:u8=12;pub const HAIR_B:u8=13;pub const HAIR_W:u8=14;pub const CHAIR:u8=15;pub const CHALK:u8=16;pub const PHONE:u8=17;pub const SCREEN:u8=18;pub const FLAME:u8=19;pub const LMETAL:u8=20;pub const MAT:u8=21;pub const MUD:u8=22;pub const CURTAIN:u8=23;pub const EYE:u8=24;pub const NAIL:u8=26;pub const CLOCK:u8=27;pub const LIP:u8=28;pub const DROP:u8=29;pub const HAIR_N:u8=30;pub const ZARI:u8=31;pub const BANGLE:u8=32;}
use mt::*;
#[derive(Clone,Copy)]pub struct Cap{pub a:V,pub b:V,pub ra:f32,pub rb:f32,pub ba:V,pub iv:f32}
#[derive(Clone)]pub struct Group{pub c:V,pub r:f32,pub caps:Vec<Cap>,pub k:f32,pub mat:u8,pub disp:u8,pub her:bool}
#[derive(Clone,Copy,PartialEq)]pub enum Who{Aarav,Dada,Naale}
#[derive(Clone)]pub struct Head{pub pos:V,pub r:V,pub u:V,pub f:V,pub who:Who,pub open:f32,pub gaze:V,pub brow:f32,pub mouth:f32,pub s:f32,pub neck:V,pub nr:f32}
#[derive(Clone,Copy)]pub struct Hand{pub pos:V,pub f:V,pub n:V,pub curl:[f32;5],pub spread:f32,pub thumb:f32}
#[derive(Clone,Copy)]pub struct Light{pub p:V,pub c:V,pub dir:V,pub ci:f32,pub co:f32,pub soft:f32,pub fog:f32,pub skip:f32}
#[derive(Clone,Copy)]pub struct Part{pub p:V,pub r:f32,pub c:V}
/// Everything that can differ between two frames.
#[derive(Clone)]pub struct St{
 pub cam:V,pub tgt:V,pub fov:f32,pub roll:f32,pub focus:f32,pub dof:f32,
 pub t:f32,pub rain_t:f32,pub rain:f32,
 pub door:[f32;2],pub latch:f32,pub wipe:f32,pub draw:[f32;2],pub lbl:[f32;2],pub lbl_dir:f32,pub house2:f32,pub scratch:f32,pub breath:f32,
 pub wet:f32,pub wet_x:f32,pub fword:f32,pub fwipe:f32,pub flbl:f32,pub fw_c:V,
 pub lantern:Option<V>,pub lit:f32,pub table:bool,pub chair:bool,pub phone:Option<(V,V,V)>,pub screen:f32,pub clock:f32,pub curtain:f32,pub mat_on:bool,
 pub chalk_her:f32,pub chalk_o:V,pub her_wipe:f32,pub under:f32,
 pub groups:Vec<Group>,pub heads:Vec<Head>,pub lights:Vec<Light>,pub parts:Vec<Part>,pub amb:V,pub exposure:f32,
 pub invert:bool,pub mono:bool,pub fade:f32,pub drop:Option<(V,f32)>,pub inside:bool,
}
impl Default for St{fn default()->St{St{cam:v(0.,1.,2.),tgt:v(0.,1.,0.),fov:40.,roll:0.,focus:2.,dof:0.,t:0.,rain_t:0.,rain:1.,door:[0.,0.],latch:0.,wipe:1.,draw:[1.,1.],lbl:[0.,0.],lbl_dir:1.,house2:0.,scratch:1.,breath:0.,wet:0.,wet_x:-3.,fword:0.,fwipe:0.,flbl:0.,fw_c:v(0.35,0.,0.15),lantern:None,lit:1.,table:true,chair:true,phone:None,screen:0.,clock:0.,curtain:0.,mat_on:true,chalk_her:0.,chalk_o:v(0.,0.,0.),her_wipe:-1.,under:1.,groups:vec![],heads:vec![],lights:vec![],parts:vec![],amb:v(0.006,0.007,0.010),exposure:1.,invert:false,mono:false,fade:0.,drop:None,inside:true}}}
impl Group{pub fn new(caps:Vec<Cap>,k:f32,mat:u8,disp:u8,her:bool)->Group{let mut lo=v(1e9,1e9,1e9);let mut hi=-lo;for c in &caps{for(p,r)in[(c.a,c.ra),(c.b,c.rb)]{lo=v(lo.0.min(p.0-r),lo.1.min(p.1-r),lo.2.min(p.2-r));hi=v(hi.0.max(p.0+r),hi.1.max(p.1+r),hi.2.max(p.2+r))}}let c=(lo+hi)*0.5;Group{c,r:(hi-c).len()+0.02,caps,k,mat,disp,her}}}
pub fn c(a:V,b:V,ra:f32,rb:f32)->Cap{let ba=b-a;Cap{a,b,ra,rb,ba,iv:1./ba.dot(ba).max(1e-9)}}
pub const CHAIR_P:V=v(1.35,0.,-0.15);pub const TABLE_P:V=v(1.45,0.,-0.95);
pub const WORD_Y:f32=1.38;pub const DOOR_X:f32=-2.3;pub const FACE_X:f32=-2.3225;
impl St{
 /// Adds a hand (and the nails) as capsules. `nseg` 4 gives her the extra joint.
 pub fn hand(&mut self,h:&Hand,s:f32,right:bool,who:Who){let her=who==Who::Naale;let f=h.f.norm();let n=(h.n-f*h.n.dot(f)).norm();let mut sd=f.cross(n);if !right{sd=-sd}
  // sd points toward the thumb
  let mat=match who{Who::Aarav=>SK_A,Who::Dada=>SK_D,_=>SK_N};let(ps,fl,fr)=if her{(1.12,1.75,0.72)}else{(1.,1.,1.)};
  let w=h.pos;let mut cs=vec![];let mut nails=vec![];
  for i in 0..4{let o=(1.5-i as f32)*0.0205*s;let base=w+f*(0.088-[0.004,0.,0.003,0.012][i])*s*ps+sd*o;cs.push(c(w+sd*o*0.6+f*0.012*s,base,0.0135*s*if her{0.8}else{1.},0.0108*s*if her{0.8}else{1.}));
   let a0=(1.5-i as f32)*h.spread;let cu=h.curl[i+1];let l=[0.040,0.045,0.042,0.033][i]*s*fl;let mut d=(f+sd*a0).norm();let ax=d.cross(n).norm();let mut p=base;let segs=if her{4}else{3};let mut r=0.0092*s*fr;
   for k in 0..segs{d=d.rot(ax,cu*[0.75,1.05,0.7,0.6][k]);let ll=l*[1.,0.66,0.52,0.5][k];let q=p+d*ll;let r2=r*0.9;cs.push(c(p,q,r*1.08,r2));p=q;r=r2;if k==segs-1{let up=-(ax.cross(d)).norm();let nl=if her{0.022}else{0.006};nails.push(c(p-d*0.004*s+up*r*0.72,p+d*nl*s+up*r*0.5,r*0.62,r*if her{0.16}else{0.55}));}}}
  // thumb
  let tb=w+f*0.022*s+sd*0.026*s;let td=(f*mix(0.75,1.0,h.thumb)+sd*mix(0.75,0.12,h.thumb)+n*0.28).norm();let m1=tb+td*0.040*s;let ax=td.cross(n).norm();let d2=(td+f*0.35).norm().rot(ax,h.curl[0]*0.6);let m2=m1+d2*0.034*s;let d3=d2.rot(ax,h.curl[0]*0.8);let m3=m2+d3*0.026*s;
  cs.push(c(w+f*0.01*s,tb,0.017*s,0.0165*s));cs.push(c(tb,m1,0.0165*s,0.0125*s));cs.push(c(m1,m2,0.0122*s,0.0112*s));cs.push(c(m2,m3,0.0116*s,0.0104*s));
  let up=(d3.cross(sd.cross(f)).cross(d3)).norm();let _=up;nails.push(c(m3-d3*0.006*s-n*0.0075*s,m3+d3*0.004*s-n*0.0068*s,0.0066*s,0.006*s));
  cs.push(c(w-f*0.03*s,w+f*0.05*s,0.0175*s,0.017*s));
  self.groups.push(Group::new(cs,0.011*s,mat,1,her));self.groups.push(Group::new(nails,0.002,NAIL,0,her));}
 pub fn thumb_tip(h:&Hand,s:f32,right:bool)->V{let f=h.f.norm();let n=(h.n-f*h.n.dot(f)).norm();let mut sd=f.cross(n);if !right{sd=-sd}let tb=h.pos+f*0.022*s+sd*0.026*s;let td=(f*mix(0.75,1.0,h.thumb)+sd*mix(0.75,0.12,h.thumb)+n*0.28).norm();let m1=tb+td*0.040*s;let ax=td.cross(n).norm();let d2=(td+f*0.35).norm().rot(ax,h.curl[0]*0.6);let m2=m1+d2*0.034*s;let d3=d2.rot(ax,h.curl[0]*0.8);m2+d3*0.034*s}
}
/// Whole-body pose. Directions need not be normalised.
#[derive(Clone)]pub struct Pose{pub who:Who,pub pelvis:V,pub chest:V,pub side:V,pub hside:V,pub neck:V,pub head:V,pub hf:V,pub hu:V,pub hands:[Hand;2],pub epole:[V;2],pub feet:[V;2],pub kpole:[V;2],pub footf:V,pub open:f32,pub gaze:V,pub brow:f32,pub mouth:f32,pub skirt:bool}
pub const HAND:Hand=Hand{pos:v(0.,0.,0.),f:v(0.,-1.,0.),n:v(1.,0.,0.),curl:[0.3,0.35,0.4,0.45,0.5],spread:0.06,thumb:0.4};
/// index 0 = character's right, 1 = left. `side` points to the character's right.
pub fn body(st:&mut St,p:&Pose){let w=p.who;let her=w==Who::Naale;let side=p.side.norm();let up=(p.chest-p.pelvis).norm();let fwd=up.cross(side).norm();
 let(sk,sh,pa)=match w{Who::Aarav=>(SK_A,SHIRT_A,PANTS),Who::Dada=>(SK_D,SHIRT_D,LUNGI),_=>(SK_N,INDIGO,INDIGO)};
 let(sw,ua,fa,th,sn,hw)=if her{(0.19,0.56,0.60,0.66,0.70,0.10)}else if w==Who::Dada{(0.175,0.29,0.255,0.43,0.42,0.095)}else{(0.178,0.29,0.26,0.43,0.42,0.09)};
 let mid=(p.pelvis+p.chest)*0.5;let mut t=vec![];
 if her{let mut ribs=vec![c(p.pelvis,mid,0.082,0.060),c(mid,p.chest,0.062,0.098),c(p.chest-side*sw*0.8+up*0.07,p.chest+side*sw*0.8+up*0.07,0.042,0.042),c(p.chest,p.neck,0.07,0.04)];
  for i in 0..5{let y=-0.13+i as f32*0.042;for s in[-1.,1.]{let b=p.chest+up*y;ribs.push(c(b+fwd*0.085+side*s*0.02,b+side*s*0.105-up*0.02+fwd*0.01,0.011,0.012))}}
  st.groups.push(Group::new(ribs,0.022,sk,2,her));
  t.push(c(p.pelvis-side*0.06,p.pelvis+side*0.06,0.112,0.112));t.push(c(p.pelvis+up*0.04,p.pelvis+up*0.12,0.105,0.088));
  t.push(c(p.chest-side*0.07+up*0.01,p.chest+side*0.07+up*0.01,0.112,0.112));t.push(c(p.chest-side*0.13+up*0.08,p.chest+side*0.13+up*0.08,0.056,0.056));
  for j in 0..3{let o=side*(0.045*(j as f32-1.));t.push(c(p.chest-side*0.12+up*0.10+fwd*0.07+o*0.5,p.pelvis+side*0.08+up*0.08+fwd*0.085+o,0.034,0.046));}
  st.groups.push(Group::new(vec![c(p.chest-side*0.07+up*0.11+fwd*0.112,p.pelvis+side*0.145+up*0.10+fwd*0.118,0.008,0.008)],0.002,ZARI,0,her));
  let mut tail=vec![];for j in 0..4{let b0=p.chest-side*(0.06+0.045*j as f32)+up*0.10-fwd*0.06;let mut b1=b0-fwd*0.07+v(0.,-0.55-0.16*hash(j,4,9),0.);b1.1=b1.1.max(0.03);tail.push(c(b0,b1,0.028,0.010));}st.groups.push(Group::new(tail,0.04,INDIGO,4,her));
 }else{if w==Who::Dada{t.push(c(p.pelvis-side*0.05+up*0.03,p.pelvis+side*0.05+up*0.03,0.124,0.124));}let b=if w==Who::Dada{0.80}else{0.94};t.push(c(p.pelvis-side*0.055+up*0.02,p.pelvis+side*0.055+up*0.02,0.118*b,0.118*b));t.push(c(mid-side*0.05,mid+side*0.05,0.108*b,0.108*b));t.push(c(p.chest-side*0.075,p.chest+side*0.075,0.118*b,0.118*b));t.push(c(p.chest-side*0.13+up*0.085,p.chest+side*0.13+up*0.085,0.066,0.066));t.push(c(p.chest+up*0.1,mixv(p.chest+up*0.1,p.neck,0.35),0.072,0.062));if w==Who::Dada{let a=p.chest-side*0.115;st.groups.push(Group::new(vec![c(a+up*0.135+fwd*0.01,a+up*0.03+fwd*0.105,0.030,0.036),c(a+up*0.03+fwd*0.105,a-up*0.26+fwd*0.105+side*0.01,0.036,0.042),c(a+up*0.135+fwd*0.01,a+up*0.0-fwd*0.105,0.030,0.036),c(a-fwd*0.105,a-up*0.20-fwd*0.110,0.036,0.040)],0.03,LUNGI,4,her));}}
 let mut skin=vec![];let mut legs=vec![];
 for i in 0..2{let s=if i==0{1.}else{-1.};let sho=p.chest+side*s*sw+up*(if her{0.09}else{0.075});let h=&p.hands[i];let wr=h.pos;let el=ik(sho,wr,ua,fa,p.epole[i]);
  if her{skin.push(c(sho,el,0.036,0.024));skin.push(c(el,wr,0.027,0.017));t.push(c(sho,mixv(sho,el,0.22),0.052,0.048));
   let ax=(wr-el).norm();let e1=ax.cross(if ax.1.abs()<0.9{v(0.,1.,0.)}else{v(1.,0.,0.)}).norm();let e2=ax.cross(e1);
   for j in 0..4{let o=wr-ax*(0.034+0.017*j as f32);let n=if i==1&&j==1{7}else{12};let mut ring=vec![];for q in 0..n{let a=|k:i32|k as f32*0.5236;let pt=|x:f32|o+(e1*x.cos()+e2*x.sin())*0.028;ring.push(c(pt(a(q)),pt(a(q+1)),0.0038,0.0038));}st.groups.push(Group::new(ring,0.001,if j%2==1{ZARI}else{BANGLE},0,her));}}
  else if w==Who::Dada{t.push(c(sho,el,0.060,0.056));t.push(c(el,mixv(el,wr,0.45),0.055,0.054));skin.push(c(el,wr,0.036,0.024));}
  else{t.push(c(sho,mixv(sho,el,0.72),0.066,0.066));skin.push(c(sho,el,0.044,0.039));skin.push(c(el,wr,0.040,0.0255));}
  st.hand(h,if her{1.18}else{1.0},i==0,w);
  let hip=p.pelvis+p.hside.norm()*s*hw;let kn=ik(hip,p.feet[i],th,sn,p.kpole[i]);
  let ft=p.feet[i];let ff=p.footf.norm();let foot=[c(ft,ft+ff*0.10-v(0.,0.045,0.),0.040,0.026),c(ft-ff*0.03-v(0.,0.04,0.),ft+ff*0.16-v(0.,0.055,0.),0.030,0.019)];
  if her{skin.push(c(hip,kn,0.050,0.032));skin.push(c(kn,ft,0.036,0.021));}
  else if w==Who::Dada{legs.push(c(hip,kn,0.105,0.098));legs.push(c(kn,mixv(kn,ft,0.80),0.098,0.092));skin.push(c(kn,ft,0.045,0.030));}
  else{legs.push(c(hip,kn,0.090,0.068));legs.push(c(kn,mixv(kn,ft,0.93),0.066,0.054));skin.push(c(mixv(kn,ft,0.8),ft,0.036,0.034));}
  st.groups.push(Group::new(foot.to_vec(),0.03,sk,1,her));}
 if her&&p.skirt{for i in 0..2{let s=if i==0{1.}else{-1.};let hip=p.pelvis+p.hside.norm()*s*hw;let kn=ik(hip,p.feet[i],th,sn,p.kpole[i]);legs.push(c(hip,mixv(hip,kn,0.80),0.092,0.088));}let(ka,kb)=(ik(p.pelvis+p.hside.norm()*hw,p.feet[0],th,sn,p.kpole[0]),ik(p.pelvis-p.hside.norm()*hw,p.feet[1],th,sn,p.kpole[1]));let ha=p.pelvis+p.hside.norm()*hw;let hb=p.pelvis-p.hside.norm()*hw;for j in 1..8{let q=j as f32*0.135;legs.push(c(mixv(ha,ka,q),mixv(hb,kb,q),0.062,0.062));}let mut rag=vec![];let(f0,f1)=(p.feet[0],p.feet[1]);legs.push(c(ka,mixv(ka,f0,0.55),0.084,0.066));legs.push(c(kb,mixv(kb,f1,0.55),0.084,0.066));for j in 0..5{let q=j as f32*0.13;legs.push(c(mixv(ka,f0,q),mixv(kb,f1,q),0.050,0.050));}let(h0,h1)=(mixv(ka,f0,0.52),mixv(kb,f1,0.52));for i in 0..16{let a=mixv(h0,h1,i as f32/15.)+v(0.02*(hash(i,1,7)-0.5),0.,0.03*(hash(i,2,7)-0.5));let mut b=a+v(0.,-(0.12+0.20*hash(i,3,7)),0.);b.1=b.1.max(0.02);rag.push(c(a,b,0.024,0.003));}
for(m,(k,ft))in[(ka,f0),(kb,f1)].into_iter().enumerate(){let ax=(ft-k).norm();let e1=ax.cross(v(0.31,0.2,0.93)).norm();let e2=ax.cross(e1);for i in 0..8{let an=i as f32*0.7854;let a=mixv(k,ft,0.50)+(e1*an.cos()+e2*an.sin())*0.055;let mut b=a+(ax+v(0.,-0.7,0.)).norm()*(0.15+0.16*hash(i,m as i32,6));b.1=b.1.max(0.02);rag.push(c(a,b,0.021,0.003));}}
st.groups.push(Group::new(rag,0.016,INDIGO,4,her));}
 if w==Who::Dada{let(k0,k1)=(ik(p.pelvis+p.hside.norm()*hw,p.feet[0],th,sn,p.kpole[0]),ik(p.pelvis-p.hside.norm()*hw,p.feet[1],th,sn,p.kpole[1]));legs.push(c(k0,k1,0.092,0.092));let(f0,f1)=(mixv(k0,p.feet[0],0.78),mixv(k1,p.feet[1],0.78));legs.push(c(f0,f1,0.088,0.088));legs.push(c((k0+k1)*0.5,(f0+f1)*0.5,0.09,0.09));}
 st.groups.push(Group::new(t,0.05,sh,3,her));if !legs.is_empty(){st.groups.push(Group::new(legs,0.06,pa,4,her));}st.groups.push(Group::new(skin,0.018,sk,if her{2}else{1},her));
 let f=p.hf.norm();let u=(p.hu-f*p.hu.dot(f)).norm();let r=u.cross(f);let g=p.gaze.norm();
 if her{let hs=1.22f32;let mut hair=vec![];let at=|x:f32,y:f32,z:f32|p.head+(r*x+u*y+f*z)*hs;
  for i in 0..36{let q=|k|hash(i,k,61);let an=0.95+(i as f32/35.)*(std::f32::consts::TAU-1.90);let(sn,cs)=an.sin_cos();let out=(r*sn+f*cs).norm();let back=(-cs).max(0.);
   let root=at(sn*0.074,0.050,cs*0.092);let mid=at(sn*0.088,-0.075-0.03*q(1),cs*0.100)+out*(0.05*back);let len=0.46+0.24*q(2)+0.14*back;
   let mut end=mid+v(0.,-len,0.)+out*(0.02+0.05*q(3)+0.07*back)+v(0.010*(st.t*1.3+i as f32).sin(),0.,0.010*(st.t*1.1+i as f32*2.).cos());if end.1<0.025{end=end+out*(0.025-end.1).min(0.30)*0.5;end.1=0.025;}
   let m2=mixv(mid,end,0.5)+out*(0.012+0.05*back)+v(0.02*(q(4)-0.5),0.,0.02*(q(5)-0.5));hair.push(c(root,mid,0.018,0.016));hair.push(c(mid,m2,0.016,0.011));hair.push(c(m2,end,0.011,0.003));}
  st.groups.push(Group::new(hair,0.014,HAIR_N,5,her));
  let mut stray=vec![];for(x0,x1)in[(-0.030f32,0.005f32),(0.016,0.040),(-0.045,-0.036)]{let a=at(x0,0.088,0.078);let b=at(x1,0.004,0.112);let mut e=b+v(0.006*(st.t*1.7+x0*90.).sin(),-0.24,0.)+f*0.01;e.1=e.1.max(0.02);stray.push(c(a,b,0.0022,0.0016));stray.push(c(b,e,0.0016,0.0009));}
  st.groups.push(Group::new(stray,0.002,HAIR_N,0,her));}
 st.heads.push(Head{pos:p.head,r,u,f,who:w,open:p.open,gaze:v(g.dot(r),g.dot(u),g.dot(f)),brow:p.brow,mouth:p.mouth,s:if her{1.22}else{1.},neck:p.neck,nr:if her{0.034}else if w==Who::Dada{0.045}else{0.047}});}
pub fn head_local(h:&Head,p:V)->V{let q=p-h.pos;v(q.dot(h.r),q.dot(h.u),q.dot(h.f))*(1./h.s)}
fn head(h:&Head,p:V)->(f32,u8){let pw=p;let q=head_local(h,p);let b=q.len()-0.19;let nk=cap(pw,h.pos-h.u*0.05*h.s-h.f*0.018*h.s,h.neck,h.nr,h.nr*1.15);
 if b>0.06{return if nk<b*h.s{(nk,sk(h.who))}else{(b*h.s,sk(h.who))}}
 let a=v(q.0.abs(),q.1,q.2);let (na,da)=(h.who==Who::Naale,h.who==Who::Dada);
 let mut d=ell(q-v(0.,0.034,-0.012),if na{v(0.071,0.100,0.097)}else{v(0.0745,0.092,0.096)});
 d=smin(d,ell(q-v(0.,-0.052,0.026),if na{v(0.040,0.066,0.052)}else if da{v(0.049,0.056,0.056)}else{v(0.052,0.056,0.058)}),0.045);
 d=smin(d,ell(a-v(0.043,-0.012,0.052),v(0.022,0.015,0.024)),if na{0.018}else{0.03});
 if na||da{d=smax(d,-((a-v(0.056,-0.046,0.062)).len()-if na{0.020}else{0.014}),0.03);}
 d=smin(d,cap(a,v(0.046,0.026+h.brow*0.004,0.070),v(0.013,0.025-h.brow*0.005,0.086),0.009,0.009),0.02);
 // nose
 let ns=if na{0.80}else{1.};d=smin(d,cap(q,v(0.,0.020,0.084),v(0.,-0.021,0.084+0.024*ns),0.0065,0.0105*ns.max(0.7)),0.016);d=smin(d,(a-v(0.0105,-0.0245,0.089+0.005*ns)).len()-0.0085*ns,0.010);d=smax(d,-((a-v(0.0058,-0.0325,0.096+0.004*ns)).len()-0.0036),0.004);
 // sockets, eyeballs, lids
 let ec=v(0.0315,0.0065,0.0715);d=smax(d,-((a-v(0.032,0.007,0.103)).len()-if na{0.024}else{0.019}),0.016);
 let e=a-ec;let el=e.len();let eye=el-0.0148;let lid=el-0.0170;let ww=1.-(e.0/0.0158).powi(2);let hi=0.0095*h.open*ww.max(0.).sqrt();let gap=((e.1-0.0006).abs()-hi).max(e.0.abs()-0.0158);let lid=smax(lid,-gap,0.0022);
 d=smin(d,lid,0.007);d=smax(d,-gap.max(-(e.2-0.004)).max(el-0.021),0.0015);
 // mouth
 let my=-0.0590;let mz=if na{0.076}else{0.086};let cv=q.0*q.0*6.5;let mut m=sk(h.who);
 if !na{let up=cap(v(a.0,q.1,q.2+cv),v(0.,my+0.0042+h.mouth*0.002,mz-0.0015),v(0.020,my+0.0012,mz-0.006),0.0055,0.0025);let lo=cap(v(a.0,q.1,q.2+cv),v(0.,my-0.0052-h.mouth*0.012,mz-0.002),v(0.018,my-0.002-h.mouth*0.004,mz-0.0065),0.0062,0.003);let l=smin(up,lo,0.002);if l<d+0.001{m=LIP}d=smin(d,l,0.006);
  d=smax(d,-(ell(q-v(0.,my-h.mouth*0.006,mz),v(0.017,0.0009+h.mouth*0.008,0.014))),0.002);}
 else{let sl=((q.1-my-0.0015*(q.0*420.).sin()).abs()-0.0009).max(a.0-0.030).max(-(q.2-0.05));d=smax(d,-sl,0.004);let sx=(q.0/0.0075-(q.0/0.0075).round())*0.0075;let st=(v(sx,(q.1-my).abs()-0.003,0.).len()-0.0011).max(a.0-0.028).max((q.1-my).abs()-0.007).max(-(q.2-0.045));d=d.min((d+0.0010).max(st));}
 // ears
 let er=a-v(0.0755,-0.002,-0.012);let ear=ell(v(er.0-er.2*-0.25,er.1,er.2),v(0.0075,0.029,0.018));let ear=smax(ear,-(ell(er-v(0.007,0.002,0.003),v(0.006,0.019,0.011))),0.004);d=smin(d,ear*if na{1.4}else{1.},0.009);
 if da{// skin folds
  d+=0.0011*((q.1*430.+(a.0*60.).sin()*1.3).sin())*ss(0.035,0.055,q.1)*ss(0.06,0.09,q.2)+0.0012*((a.0*300.+q.1*380.).sin())*ss(0.045,0.055,a.0)*ss(0.03,0.0,(q.1-0.005).abs())*ss(0.03,0.05,q.2);}
 if na&&d<0.03{d+=0.0016*(noise(q*90.)-0.5)+0.003*(noise(q*34.)-0.5);}
 d=smin(d,nk/h.s,0.028);
 let mut best=(d,m);if eye<best.0{best=(eye,EYE)}
 match h.who{
  Who::Aarav=>{let far=ell(q-v(0.,0.040,-0.016),v(0.086,0.100,0.105));if far>0.045{let e=far-0.03;if e<best.0{best=(e,HAIR_B)}return(best.0*h.s*0.85,best.1)}let n=noise(v(q.0*150.+q.1*30.,q.1*26.,q.2*46.))*0.012+noise(q*38.)*0.012;let cut=0.052-0.42*(0.075-q.2).max(0.)-n*0.9;let mut hr=ell(q-v(0.,0.040,-0.016),v(0.086,0.100,0.105))-n+0.006;hr=smax(hr,(cut-q.1)*0.8,0.012);
   for(x0,x1,y1)in[(-0.045f32,-0.052f32,0.036f32),(-0.022,-0.032,0.028),(0.004,-0.012,0.030),(0.028,0.012,0.037),(0.05,0.044,0.040)]{hr=smin(hr,cap(q,v(x0,0.105,0.064),v(x1,y1,0.098-x1.abs()*0.32),0.014,0.0025)-n*0.12,0.012);}
   if hr<best.0{best=(hr*0.75,HAIR_B)}let eb=cap(a,v(0.049,0.0275+h.brow*0.003,0.073),v(0.016,0.0275-h.brow*0.006,0.0925),0.0022,0.0042)+0.0012*noise(q*500.);if eb<best.0{best=(eb,HAIR_B)}}
  Who::Dada=>{let far=ell(q-v(0.,0.036,-0.016),v(0.0815,0.096,0.1005)).min(ell(q-v(0.,-0.066,0.036),v(0.0585,0.066,0.062)));if far>0.04{let e=far-0.025;if e<best.0{best=(e,HAIR_W)}return(best.0*h.s*0.85,best.1)}let n=noise(v(q.0*210.,q.1*52.,q.2*210.))*0.007+noise(q*60.)*0.006;let mut br=ell(q-v(0.,-0.072,0.034),v(0.0585,0.062,0.062))-n+0.003;br=smax(br,q.1+0.034+0.0-(a.0-0.035).max(0.)*2.2,0.008);br=smax(br,-(ell(q-v(0.,-0.0605,0.092),v(0.0215,0.0075+0.008*h.mouth,0.03))),0.006);
   let mu=cap(v(a.0,q.1,q.2+cv),v(0.003,-0.0445,0.0965),v(0.030,-0.058,0.083),0.0068,0.004)-n*0.35+0.001;br=smin(br,mu,0.006);let hr=smax(ell(q-v(0.,0.036,-0.016),v(0.0815,0.096,0.1005))-n*0.8+0.003,0.070-0.95*(0.052-q.2).max(0.)-q.1-n,0.008);let eb=cap(a,v(0.050,0.0285,0.074),v(0.015,0.0265,0.0935),0.003,0.005)-0.002*noise(q*400.);
   let w=br.min(hr).min(eb);if w<best.0{best=(w*0.8,HAIR_W)}}
  Who::Naale=>{let hb=ell(q-v(0.,0.036,-0.014),v(0.080,0.108,0.106));if hb>0.045{let e=hb-0.03;if e<best.0{best=(e,HAIR_N)}}else{let n=noise(v(q.0*170.,q.1*24.,q.2*60.))*0.007;let part=0.006*ss(0.007,0.,a.0)*ss(-0.02,0.04,q.2);let cut=0.076-0.55*a.0.min(0.06)-0.9*(0.060-q.2).max(0.);let hr=smax(hb-n+part,(cut-q.1)*0.7,0.010);if hr<best.0{best=(hr*0.8,HAIR_N)}}
   let o=q-v(0.016,-0.036,0.096);let nath=((v(o.0,o.1,0.).len()-0.0085).powi(2)+o.2*o.2).sqrt()-0.0011;if nath<best.0{best=(nath,ZARI)}}}
 (best.0*h.s*0.85,best.1)}
fn sk(w:Who)->u8{match w{Who::Aarav=>SK_A,Who::Dada=>SK_D,_=>SK_N}}
/// Door-leaf space: x outward normal (toward room +), z across.
pub fn leaf(st:&St,p:V,i:usize)->V{let s=if i==0{-1.}else{1.};let q=p-v(DOOR_X,0.,s*0.6);let a=st.door[i]*s;let(sn,cs)=a.sin_cos();v(q.0*cs-q.2*sn,q.1,q.0*sn+q.2*cs)+v(0.,0.,s*0.6)}
fn room(st:&St,p:V)->(f32,u8){let mut b=(p.1+if p.0< -4.1{0.22*ss(-4.1,-4.12,p.0)}else{0.},if p.0< -4.1{MUD}else{STONE});if p.0< -4.0&&p.0> -4.3{b.0=(p.1+0.22).min(bx(p-v(-3.05,-0.5,0.),v(1.05,0.5,9.)));}
 let mut u=|d:f32,m:u8|if d<b.0{b=(d,m)};
 // walls
 let wd=bx(p-v(-2.325,1.6,0.),v(0.125,1.8,7.));let hole=bx(p-v(-2.3,0.9,0.),v(0.5,1.1,0.6));u(smax(wd,-hole,0.02),PLASTER);
 if p.0> -2.6{u(2.45-p.0,PLASTER);u(p.2+2.2,PLASTER);if p.2>1.0{u(2.6-p.2,PLASTER)}u(2.95-p.1,BEAM);let bz=(p.0/0.75-(p.0/0.75).round())*0.75;u(bx(v(bz,p.1-2.86,0.),v(0.05,0.08,1.))*0.95,BEAM);}
 else{u(bx(p-v(-3.3,2.62,0.),v(1.05,0.05,7.)),BEAM);let q=v(p.0+3.95,p.1-1.2,p.2.abs()-1.45);u(rbx(q,v(0.07,1.5,0.07),0.015),BEAM);}
 // frame, leaves, latch
 let fz=p.2.abs();if p.0> -1.5{u(p.0+1.62,DOOR)}else if p.0< -3.1{u(-2.5-p.0+0.0,DOOR)}else{let fr=rbx(v(p.0+2.3,p.1-1.0,fz-0.645),v(0.15,1.05,0.045),0.01).min(rbx(p-v(-2.3,2.045,0.),v(0.15,0.045,0.69),0.01)).min(rbx(p-v(-2.3,0.012,0.),v(0.12,0.014,0.6),0.006));u(fr,DOOR);
  for i in 0..2{let s=if i==0{-1.}else{1.};let q=leaf(st,p,i);let l=q-v(0.,1.0,s*0.3075);let mut d=rbx(l,v(0.0225,0.98,0.2925),0.006);if d<0.1{for y in[-0.72f32,0.60]{d=d.min(rbx(l-v(0.028,y,0.),v(0.012,0.06,0.27),0.005));}let pl=((l.2+0.2925)/0.195-((l.2+0.2925)/0.195).round())*0.195;d=d.max(-(v(l.0.abs()-0.0235,0.,pl).len()-0.004));}u(d,DOOR);
   if (l.1-0.05).abs()<0.8{if i==1{let r=q-v(0.050,1.05,0.20);let a=st.latch;let(sn,cs)=a.sin_cos();let r=v(r.0,r.1*cs+r.2*sn,-r.1*sn+r.2*cs);let bar=rbx(r-v(0.,0.,-0.19),v(0.006,0.017,0.215),0.004);let piv=cap(r,v(-0.03,0.,0.),v(0.012,0.,0.),0.014,0.014);let kn=(r-v(0.012,0.022,-0.33)).len()-0.013;u(bar.min(piv).min(kn),IRON);}
    else{let r=q-v(0.050,1.05,-0.14);let hk=rbx(r-v(0.,-0.030,0.),v(0.014,0.008,0.016),0.003).min(rbx(r-v(0.012,-0.008,0.),v(0.004,0.026,0.016),0.003)).min(rbx(r-v(-0.018,-0.012,0.),v(0.008,0.045,0.02),0.003));u(hk,IRON);}}}}
 // furniture
 if st.chair{let q=p-CHAIR_P;let bb=bx(q-v(0.05,0.68,0.),v(0.36,0.72,0.36));if bb>0.12{u(bb,CHAIR)}else{let a=v(q.0,q.1,q.2.abs());let mut d=rbx(q-v(0.,0.43,0.),v(0.27,0.025,0.28),0.01);d=d.min(cap(a,v(-0.24,0.,0.25),v(-0.24,0.66,0.25),0.022,0.022)).min(cap(a,v(0.27,0.,0.25),v(0.34,1.32,0.25),0.026,0.024));d=d.min(rbx(a-v(0.02,0.675,0.26),v(0.29,0.016,0.034),0.012));let tl=q.0-0.27-(q.1)*0.053;d=d.min(rbx(v(tl,q.1-1.26,q.2),v(0.018,0.07,0.25),0.012)).min(rbx(v(tl,q.1-0.62,q.2),v(0.016,0.04,0.25),0.01));let sz=q.2-(q.2/0.095).round().clamp(-2.,2.)*0.095;d=d.min(rbx(v(tl,q.1-0.93,sz),v(0.010,0.30,0.024),0.006));u(d*0.95,CHAIR);}}
 if st.table{let q=p-TABLE_P;let bb=bx(q-v(0.,0.28,0.),v(0.25,0.32,0.25));if bb>0.1{u(bb,CHAIR)}else{let a=v(q.0.abs(),q.1,q.2.abs());u(rbx(q-v(0.,0.545,0.),v(0.23,0.018,0.23),0.008).min(cap(a,v(0.19,0.,0.19),v(0.17,0.54,0.17),0.017,0.02)),CHAIR);}}
 if st.mat_on{u(rbx(p-v(0.05,0.004,0.97),v(0.42,0.008,0.62),0.004),MAT);}
 // clock on back wall
 let q=p-v(-0.55,1.95,-2.17);if q.len()<0.4{let cc=v(q.0,q.2,q.1);u(cyl(cc,0.155,0.03)-0.006,CHAIR);u(cyl(cc-v(0.,0.03,0.),0.135,0.009),CLOCK);}else{u(q.len()-0.2,CHAIR)}
 // curtain, back wall right
 if p.2< -1.6{let w=0.03*((p.0*34.).sin()+0.5*(p.0*71.+1.).sin())+0.05*st.curtain*(p.0*5.+st.t*2.2).sin()*ss(2.1,0.9,p.1);u(bx(v(p.0-1.75,p.1-1.35,p.2+2.08+w),v(0.42,0.75,0.012))*0.7,CURTAIN);}
 b}
fn lantern(p:V,o:V)->(f32,u8){let q=p-o;let bb=bx(q-v(0.,0.15,0.),v(0.085,0.18,0.085));if bb>0.06{return(bb,LMETAL)}let mut d=cyl(q-v(0.,0.028,0.),0.066,0.026)-0.006;d=smin(d,cyl(q-v(0.,0.066,0.),0.036,0.014)-0.003,0.01);d=d.min(cyl(q-v(0.,0.222,0.),0.036,0.012)-0.004).min(cap(q,v(0.,0.232,0.),v(0.,0.262,0.),0.030,0.014));let a=v(q.0.abs(),q.1,q.2);d=d.min(cap(a,v(0.064,0.03,0.),v(0.064,0.21,0.),0.0045,0.0045)).min(cap(a,v(0.064,0.21,0.),v(0.03,0.226,0.),0.0045,0.0045));
 let hr=v(q.0,(q.1-0.245).max(0.)+0.0,q.2);let ring=((v(hr.0,hr.1,0.).len()-0.066).powi(2)+q.2*q.2).sqrt()-0.003;d=d.min(ring.max(0.21-q.1));for y in[0.105f32,0.175]{d=d.min((((q.0*q.0+q.2*q.2).sqrt()-0.053).powi(2)+(q.1-y).powi(2)).sqrt()-0.002);}
 let fl=ell(q-v(0.,0.118,0.),v(0.0135,0.034,0.0135));if fl<d{(fl,FLAME)}else{(d,LMETAL)}}
/// Distance and material. `her` false hides Naale Baa (used by the wipe).
pub fn map(st:&St,p:V,her:bool)->(f32,u8,i16){let r=room(st,p);let mut b=(r.0,r.1,-1i16);
 for(i,g)in st.groups.iter().enumerate(){if g.her&&!her{continue}let bd=(p-g.c).len()-g.r;if bd>=b.0{continue}if bd>0.08{b=(bd.max(0.05),g.mat,i as i16);continue}
  let mut d=1e9f32;for c in &g.caps{{let pa=p-c.a;let h=sat(pa.dot(c.ba)*c.iv);let q=(pa-c.ba*h).len()-mix(c.ra,c.rb,h);d=smin(d,q,g.k)}}
  if d<0.06{let q=p-g.c;match g.disp{2=>{d+=0.004*(noise(q*42.)-0.5)}3=>{let n=noise(v(q.0*9.+q.1*6.,q.1*7.,q.2*9.))*2.2;d+=0.007*((q.1*38.+n*5.+q.0*14.).sin())*0.5-0.003;d*=0.85}4=>{let n=noise(q*7.)*3.;d+=0.006*((q.0*30.+q.2*34.+n*3.).sin())*0.5;d*=0.85}5=>{d+=0.0035*(noise(v(q.0*120.,q.1*7.,q.2*120.))-0.5);d*=0.85}_=>{}}}
  if d<b.0{b=(d*0.95,g.mat,i as i16)}}
 for(i,h)in st.heads.iter().enumerate(){if h.who==Who::Naale&&!her{continue}let bd=(p-h.pos).len()-0.27*h.s;if bd>=b.0{continue}if bd>0.1{let nb=(p-h.neck).len()-0.1;b=(bd.max(0.04),SK_A,1000+i as i16);let _=nb;continue}let d=head(h,p);if d.0<b.0{b=(d.0,d.1,1000+i as i16)}}
 if let Some(o)=st.lantern{let d=lantern(p,o);if d.0<b.0{b=(d.0,d.1,-2)}}
 if let Some((o,n,u))=st.phone{let q=p-o;let bd=q.len()-0.1;if bd<b.0{if bd>0.05{b=(bd,PHONE,-3)}else{let r=u.cross(n);let l=v(q.dot(r),q.dot(u),q.dot(n));let d=rbx(l,v(0.036,0.076,0.0045),0.004);if d<b.0{b=(d,if l.2>0.003&&l.0.abs()<0.0335&&l.1.abs()<0.0725{SCREEN}else{PHONE},-3)}}}}
 if let Some((o,r))=st.drop{let q=p-o;let d=smin(q.len()-r,cap(q,v(0.,0.,0.),v(0.,r*1.9,0.),r*0.7,r*0.15),r*0.6);if d<b.0{b=(d,DROP,-4)}}
 b}
