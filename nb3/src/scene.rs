//! World and characters as signed distance fields. Metres, y up. Door wall at x=-2.2, porch at x<-2.45.
use crate::m::*;
pub mod mt{pub const PLASTER:u8=0;pub const STONE:u8=1;pub const DOOR:u8=2;pub const IRON:u8=3;pub const BEAM:u8=4;pub const SK_A:u8=5;pub const SK_D:u8=6;pub const SK_N:u8=7;pub const SHIRT_A:u8=8;pub const PANTS:u8=9;pub const SHIRT_D:u8=10;pub const LUNGI:u8=11;pub const INDIGO:u8=12;pub const HAIR_B:u8=13;pub const HAIR_W:u8=14;pub const CHAIR:u8=15;pub const CHALK:u8=16;pub const PHONE:u8=17;pub const SCREEN:u8=18;pub const FLAME:u8=19;pub const LMETAL:u8=20;pub const MAT:u8=21;pub const MUD:u8=22;pub const CURTAIN:u8=23;pub const EYE:u8=24;pub const NAIL:u8=26;pub const CLOCK:u8=27;pub const LIP:u8=28;pub const DROP:u8=29;pub const HAIR_N:u8=30;pub const ZARI:u8=31;pub const BANGLE:u8=32;pub const BRASS:u8=33;pub const SK_G:u8=34;pub const FROCK:u8=35;pub const RIBBON:u8=36;pub const COLLAR:u8=37;pub const STRIP:u8=38;pub const SALWAR:u8=39;pub const SHIRT_WRITE:u8=40;pub const SK_BAR:u8=41;pub const BAR_KURTA:u8=42;pub const BAR_DHOTI:u8=43;pub const BAR_SASH:u8=44;pub const HAIR_YD:u8=45;pub const TILE_ROOF:u8=46;pub const FLOOD_WATER:u8=47;pub const LANE_FLAME:u8=48;pub const WOOD_PILLAR:u8=49;pub const CARD_PAPER:u8=50;pub const CARD_GOLD:u8=51;pub const RED_THREAD:u8=52;pub const PHOTO_FRAME:u8=53;pub const PHOTO_IMG:u8=54;pub const CALL_UI:u8=55;}
use mt::*;
#[derive(Clone,Copy)]pub struct Cap{pub a:V,pub b:V,pub ra:f32,pub rb:f32,pub ba:V,pub iv:f32}
#[derive(Clone)]pub struct Group{hem:Option<(V,V)>,extent:V,pub c:V,pub r:f32,pub caps:Vec<Cap>,pub k:f32,pub mat:u8,pub disp:u8,pub her:bool}
#[derive(Clone,Copy,PartialEq)]pub enum Who{Aarav,Dada,Naale,Girl}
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
 pub win:bool,pub win_word:f32,pub olamp:Option<V>,pub peg:bool,pub tere:f32,pub clock_on:bool,
 pub pillar_dark:bool,pub her_hand_chalk:f32,pub her_rhand:Option<(V,V)>,pub eye_glow:f32,pub dada_amber:f32,pub strip:bool,pub hem:Option<(V,V,V)>,pub drape:f32,pub fig:bool,
 pub chalk_her:f32,pub chalk_o:V,pub her_wipe:f32,pub under:f32,
 pub groups:Vec<Group>,pub heads:Vec<Head>,pub lights:Vec<Light>,pub parts:Vec<Part>,pub amb:V,pub exposure:f32,
 pub invert:bool,pub mono:bool,pub fade:f32,pub drop:Option<(V,f32)>,pub inside:bool,
 pub ep3_village:crate::ep3_village::Ep3Village,
 pub ep3_props:crate::ep3_props::Ep3Props,
 pub ep3_baraati:crate::ep3_baraati::Ep3Baraati,
 pub ep3_stitch:f32,
 pub ep3_young_dada:bool,
}
impl Default for St{fn default()->St{St{cam:v(0.,1.,2.),tgt:v(0.,1.,0.),fov:40.,roll:0.,focus:2.,dof:0.,t:0.,rain_t:0.,rain:1.,door:[0.,0.],latch:0.,wipe:1.,draw:[1.,1.],lbl:[0.,0.],lbl_dir:1.,house2:0.,scratch:1.,breath:0.,wet:0.,wet_x:-3.,fword:0.,fwipe:0.,flbl:0.,fw_c:v(0.35,0.,0.15),lantern:None,lit:1.,table:true,chair:true,phone:None,screen:0.,clock:0.,curtain:0.,mat_on:true,win:false,win_word:0.,olamp:None,peg:false,tere:0.,clock_on:true,pillar_dark:false,her_hand_chalk:0.,her_rhand:None,eye_glow:1.,dada_amber:0.,strip:false,hem:None,drape:0.,fig:false,chalk_her:0.,chalk_o:v(0.,0.,0.),her_wipe:-1.,under:1.,groups:vec![],heads:vec![],lights:vec![],parts:vec![],amb:v(0.006,0.007,0.010),exposure:1.,invert:false,mono:false,fade:0.,drop:None,inside:true,ep3_village:crate::ep3_village::Ep3Village::default(),ep3_props:crate::ep3_props::Ep3Props::default(),ep3_baraati:crate::ep3_baraati::Ep3Baraati::default(),ep3_stitch:0.0,ep3_young_dada:false}}}
impl Group{pub fn new(caps:Vec<Cap>,k:f32,mat:u8,disp:u8,her:bool)->Group{let mut lo=v(1e9,1e9,1e9);let mut hi=-lo;for c in &caps{for(p,r)in[(c.a,c.ra),(c.b,c.rb)]{lo=v(lo.0.min(p.0-r),lo.1.min(p.1-r),lo.2.min(p.2-r));hi=v(hi.0.max(p.0+r),hi.1.max(p.1+r),hi.2.max(p.2+r))}}let c=(lo+hi)*0.5;Group{hem:None,extent:hi-c+v(0.018,0.018,0.018),c,r:(hi-c).len()+0.02,caps,k,mat,disp,her}}}
pub fn c(a:V,b:V,ra:f32,rb:f32)->Cap{let ba=b-a;Cap{a,b,ra,rb,ba,iv:1./ba.dot(ba).max(1e-9)}}
pub const CHAIR_P:V=v(1.35,0.,-0.15);pub const TABLE_P:V=v(1.45,0.,-0.95);
#[inline]
fn chair_position(st: &St) -> V {
    if st.ep3_props.photo_frame.is_some() && st.t >= 852. / 24. && st.t < 906. / 24. {
        v(1.64, 0., -0.39)
    } else {
        CHAIR_P
    }
}

#[test]
fn chair_moves_only_for_b14_photo_insert() {
    for frame in 851..=906 {
        let expected = if (852..906).contains(&frame) {
            v(1.64, 0., -0.39)
        } else {
            CHAIR_P
        };
        assert_eq!(chair_position(&crate::shots::state(frame)), expected, "frame {}", frame);
    }
}

pub const WORD_Y:f32=1.38;pub const DOOR_X:f32=-2.3;pub const FACE_X:f32=-2.3225;
const THUMB_DISTAL:f32=0.026;
const THUMB_PAD:f32=0.0104;
impl St{
 /// Adds a hand (and the nails) as capsules. `nseg` 4 gives her the extra joint.
 pub fn hand(&mut self,h:&Hand,s:f32,right:bool,who:Who){let her=who==Who::Naale;let f=h.f.norm();let n=(h.n-f*h.n.dot(f)).norm();let mut sd=f.cross(n);if !right{sd=-sd}
  // sd points toward the thumb
  let mat=match who{Who::Aarav=>SK_A,Who::Dada=>SK_D,Who::Girl=>SK_G,_=>SK_N};let(ps,fl,fr)=if her{(1.12,1.75,0.72)}else{(1.,1.,1.)};
  if her&&right{self.her_rhand=Some((h.pos,f))}
  let raised=her&&right&&self.hem.is_some();
  let hush=if her&&right&&!raised{sat((h.curl[2]-0.70)/0.42)*sat((0.55-h.curl[1])/0.36)}else{0.};
  let w=h.pos;let mut cs=vec![];let mut nails=vec![];
  for i in 0..4{let o=(1.5-i as f32)*0.0205*s;let base=w+f*(0.088-[0.004,0.,0.003,0.012][i])*s*ps+sd*o;cs.push(c(w+sd*o*0.6+f*0.012*s,base,0.0135*s*if her{0.8}else{1.},0.0108*s*if her{0.8}else{1.}));
   let a0=(1.5-i as f32)*h.spread;let cu=if raised{0.14}else{h.curl[i+1]};// Shorten the shushing index as the other fingers curl. Match the tip solver in bride_hide.
   let scale=if raised{0.65}else if her&&right&&i==0{1.-0.475*hush}
    else if i>0&&hush>0.{1.-0.47*hush}else if her&&!right&&self.hem.is_some()&&i<2{0.21}else{1.};
   let l=scale*[0.040,0.045,0.042,0.033][i]*s*fl;let mut d=(f+sd*a0).norm();let ax=d.cross(n).norm();let mut p=base;let segs=if her{4}else{3};let mut r=0.0092*s*fr;
   for k in 0..segs{let bend=cu*[0.75,1.05,0.7,0.6][k];
    d=d.rot(ax,if i>0{mix(bend,[1.38,1.06,0.65,0.42][k],hush)}else{bend});
    if i==0&&hush>0.{d=d.rot(n,hush*[-0.17,0.22,0.18,0.][k]);}
    let ll=l*[1.,0.66,0.52,0.5][k];let q=p+d*ll;let r2=r*0.9;cs.push(c(p,q,r*1.08,r2));p=q;r=r2;if k==segs-1{let up=-(ax.cross(d)).norm();let nl=if raised{0.0143}else if her{0.022}else{0.006};nails.push(c(p-d*0.004*s+up*r*0.72,p+d*nl*s+up*r*0.5,r*0.62,r*if her{0.16}else{0.55}));}}}
  // thumb
  let tb=w+f*0.022*s+sd*0.026*s;let td=(f*mix(0.75,1.0,h.thumb)+sd*mix(0.75,0.12,h.thumb)+n*0.28).norm();let ts=if raised{0.65*s}else{s};let m1=tb+td*0.040*ts;let ax=td.cross(n).norm();let d2=(td+f*0.35).norm().rot(ax,h.curl[0]*0.6);let m2=m1+d2*0.034*ts;let d3=d2.rot(ax,h.curl[0]*0.8);let m3=m2+d3*THUMB_DISTAL*ts;
  cs.push(c(w+f*0.01*s,tb,0.017*s,0.0165*s));cs.push(c(tb,m1,0.0165*s,0.0125*s));cs.push(c(m1,m2,0.0122*s,0.0112*s));cs.push(c(m2,m3,0.0116*s,THUMB_PAD*s));
  let up=(d3.cross(sd.cross(f)).cross(d3)).norm();let _=up;nails.push(c(m3-d3*0.006*s-n*0.0075*s,m3+d3*0.004*s-n*0.0068*s,0.0066*s,0.006*s));
  cs.push(c(w-f*0.03*s,w+f*0.05*s,0.0175*s,0.017*s));
  let hk=if her{0.004*s}else if who==Who::Dada{0.006*s}else{0.011*s};
  self.groups.push(Group::new(cs,hk,mat,1,her));self.groups.push(Group::new(nails,0.002,NAIL,0,her));}
 fn thumb_end(h:&Hand,s:f32,right:bool)->(V,V){let f=h.f.norm();let n=(h.n-f*h.n.dot(f)).norm();let mut sd=f.cross(n);if !right{sd=-sd}let tb=h.pos+f*0.022*s+sd*0.026*s;let td=(f*mix(0.75,1.0,h.thumb)+sd*mix(0.75,0.12,h.thumb)+n*0.28).norm();let m1=tb+td*0.040*s;let ax=td.cross(n).norm();let d2=(td+f*0.35).norm().rot(ax,h.curl[0]*0.6);let m2=m1+d2*0.034*s;let d3=d2.rot(ax,h.curl[0]*0.8);(m2+d3*THUMB_DISTAL*s,d3)}
 /// Center of the final skin cap for a standard hand.
 pub fn thumb_center(h:&Hand,s:f32,right:bool)->V{Self::thumb_end(h,s,right).0}
 /// Contact on the skin, along the distal phalanx.
 pub fn thumb_tip(h:&Hand,s:f32,right:bool)->V{
  let (center,axis)=Self::thumb_end(h,s,right);
  center+axis*(THUMB_PAD*s)
 }
}
/// Whole-body pose. Directions need not be normalised.
#[derive(Clone)]pub struct Pose{pub who:Who,pub pelvis:V,pub chest:V,pub side:V,pub hside:V,pub neck:V,pub head:V,pub hf:V,pub hu:V,pub hands:[Hand;2],pub epole:[V;2],pub feet:[V;2],pub kpole:[V;2],pub footf:V,pub open:f32,pub gaze:V,pub brow:f32,pub mouth:f32,pub skirt:bool}
pub const HAND:Hand=Hand{pos:v(0.,0.,0.),f:v(0.,-1.,0.),n:v(1.,0.,0.),curl:[0.3,0.35,0.4,0.45,0.5],spread:0.06,thumb:0.4};
/// index 0 = character's right, 1 = left. `side` points to the character's right.
pub fn body(st:&mut St,p:&Pose){let w=p.who;let her=w==Who::Naale;let girl=w==Who::Girl;let side=p.side.norm();let up=(p.chest-p.pelvis).norm();let fwd=up.cross(side).norm();
 let writing=w==Who::Dada&&matches!(p.epole[0],V(-0.6,-0.8,0.7)|V(-0.6,-1.0,0.8));
 let(sk,sh,pa)=match w{Who::Aarav=>(SK_A,SHIRT_A,PANTS),Who::Dada=>(SK_D,if writing{SHIRT_WRITE}else{SHIRT_D},LUNGI),Who::Girl=>(SK_G,FROCK,SALWAR),_=>(SK_N,INDIGO,INDIGO)};
 let(sw,ua,fa,th,sn,hw)=if her{(0.19,0.56,0.60,0.66,0.70,0.10)}else if girl{(0.097,0.205,0.190,0.290,0.285,0.058)}else if w==Who::Dada{(0.175,0.29,0.255,0.43,0.42,0.095)}else{(0.178,0.29,0.26,0.43,0.42,0.09)};
 let mid=(p.pelvis+p.chest)*0.5;let mut t=vec![];let mut hem=None;
 if her{let mut ribs=vec![c(p.pelvis,mid,0.082,0.060),c(mid,p.chest,0.062,0.098),c(p.chest-side*sw*0.8+up*0.07,p.chest+side*sw*0.8+up*0.07,0.042,0.042),c(p.chest,p.neck,0.07,0.04)];
  for i in 0..5{let y=-0.13+i as f32*0.042;for s in[-1.,1.]{let b=p.chest+up*y;ribs.push(c(b+fwd*0.085+side*s*0.02,b+side*s*0.105-up*0.02+fwd*0.01,0.011,0.012))}}
  st.groups.push(Group::new(ribs,0.022,sk,2,her));
  t.push(c(p.pelvis-side*0.06,p.pelvis+side*0.06,0.112,0.112));t.push(c(p.pelvis+up*0.04,p.pelvis+up*0.12,0.105,0.088));
  t.push(c(p.chest-side*0.07+up*0.01,p.chest+side*0.07+up*0.01,0.112,0.112));t.push(c(p.chest-side*0.13+up*0.08,p.chest+side*0.13+up*0.08,0.056,0.056));
  for j in 0..3{let o=side*(0.045*(j as f32-1.));t.push(c(p.chest-side*0.12+up*0.10+fwd*0.07+o*0.5,p.pelvis+side*0.08+up*0.08+fwd*0.085+o,0.034,0.046));}
  st.groups.push(Group::new(vec![c(p.chest-side*0.07+up*0.11+fwd*0.112,p.pelvis+side*0.145+up*0.10+fwd*0.118,0.008,0.008)],0.002,ZARI,0,her));
  let mut tail=vec![];for j in 0..4{let b0=p.chest-side*(0.06+0.045*j as f32)+up*0.10-fwd*0.06;let mut b1=b0-fwd*0.07+v(0.,-0.55-0.16*hash(j,4,9),0.);b1.1=b1.1.max(0.03);tail.push(c(b0,b1,0.028,0.010));}st.groups.push(Group::new(tail,0.04,INDIGO,4,her));
 }else if girl{
  // A-line frock: chest 0.085, waist 0.080, hem 0.165 at knee height
  let waist=p.pelvis+up*0.07;
  t.push(c(p.chest+up*0.02,waist,0.085,0.080));
  t.push(c(p.chest-side*0.055+up*0.05,p.chest+side*0.055+up*0.05,0.052,0.052));
  t.push(c(p.chest+up*0.06,mixv(p.chest+up*0.06,p.neck,0.55),0.056,0.044));
  let k0=ik(p.pelvis+p.hside.norm()*hw,p.feet[0],th,sn,p.kpole[0]);
  let k1=ik(p.pelvis-p.hside.norm()*hw,p.feet[1],th,sn,p.kpole[1]);
  let seated=p.pelvis.1<0.2;
  if seated && p.feet[0].1<0.1 && (p.feet[0]-p.pelvis).len()>0.35{
   let knee=(k0+k1)*0.5;
   let reach=knee-p.pelvis;
   let flat=v(reach.0,0.,reach.2);
   let forward=(flat-side*flat.dot(side)).norm();
   let end=knee+forward*0.05;
   st.groups.push(Group::new(vec![c(p.pelvis,end,0.25,0.25),c(p.pelvis,p.pelvis+side*0.02,0.,0.)],0.001,FROCK,13,false));
  }else if seated{
   t.push(c(p.pelvis-side*hw,p.pelvis+side*hw,0.096,0.096));
   for j in 0..=6{
    let u=j as f32/6.;
    let knee=mixv(k0,k1,u);
    let a=waist+side*((1.-2.*u)*hw);
    let end=knee+(knee-a).norm()*0.018;
    t.push(c(a,end,0.084,0.077));
    if j==0||j==6{
     let out=side*((1.-2.*u)*0.046);
     for m in 0..=4{
      let top=mixv(p.pelvis+side*((1.-2.*u)*hw),end,m as f32/4.)+out;
      let mut floor=top+out;
      floor.1=0.039;
      t.push(c(top,floor,0.045,0.041));
     }
    }
   }
  }
  // Profile groups use a centre axis and a transverse direction.
  let profile=|a:V,b:V,r:f32,id:u8,mat:u8|Group::new(vec![c(a,b,r,r),c(a,a+side*0.02,0.,0.)],0.001,mat,id,false);
  if !seated{
   let edge=waist-up*0.344;
   hem=Some((edge,up));
   st.groups.push(profile(waist,edge,0.19,7,FROCK));}
  st.groups.push(profile(p.chest+up*0.098,p.chest+up*0.12,0.09,8,COLLAR));
 }else if w==Who::Dada{
  let a=p.pelvis-up*0.16;
  t.push(c(a,p.chest+up*0.14,0.22,0.22));t.push(c(a,a+side*0.02,0.,0.));
  t.push(c(p.chest+up*0.118,p.chest+up*0.137,0.065,0.060));
  let mut buttons=vec![];
  for j in 0..3{let b=p.chest+up*(0.045-j as f32*0.056)+fwd*0.115;buttons.push(c(b,b+fwd*0.003,0.006,0.005));}
  st.groups.push(Group::new(buttons,0.001,BRASS,0,false));
 }else{
  for (a,width,rad) in [(p.pelvis+up*0.02,0.055,0.118),(mid,0.05,0.108),(p.chest,0.075,0.118),(p.chest+up*0.085,0.13,0.070)]{
   t.push(c(a-side*width,a+side*width,rad*0.94,rad*0.94));
  }
  t.push(c(p.chest+up*0.1,mixv(p.chest+up*0.1,p.neck,0.35),0.072,0.062));
 }
 let mut skin=vec![];let mut legs=vec![];
 for i in 0..2{let s=if i==0{1.}else{-1.};let sho=p.chest+side*s*sw+up*(if her&&p.pelvis.1<0.3{0.146}else if her{0.09}else if girl{0.038}else if w==Who::Dada{0.064}else{0.075});
  let mut hand=p.hands[i];let wr=hand.pos;
  let relaxed=w==Who::Dada&&!writing&&hand.f.norm().1 < -0.80&&hand.curl[2]<0.60&&wr.1<sho.1-0.30;
  let pole=if relaxed{-fwd-up*0.46+side*(0.13*s)}else{p.epole[i]};
  let el=if w==Who::Dada&&!writing{
   // Ease into full extension without moving an authored contact.
   let delta=wr-sho;let reach=delta.len();let excess=(reach-0.49).max(0.);
   let soft=reach-excess+0.055*(1.-(-excess/0.055).exp());
   ik(sho,sho+delta.norm()*soft,ua,fa,pole)+delta.norm()*((reach-soft)*0.53)
  }else{ik(sho,wr,ua,fa,pole)};
  if relaxed{hand.f=mixv(hand.f.norm(),(wr-el).norm(),0.74).norm();}
  let h=&hand;
  if her{
   let bone=el+(el-(wr+sho)*0.5).norm()*0.014;
   skin.push(c(sho,el,0.034,0.022));skin.push(c(el,bone,0.021,0.013));
   skin.push(c(el,wr,0.026,0.016));t.push(c(sho,p.chest+up*0.092,0.049,0.064));t.push(c(sho,mixv(sho,el,0.22),0.052,0.048));
   let ax=(wr-el).norm();let e1=ax.cross(if ax.1.abs()<0.9{v(0.,1.,0.)}else{v(1.,0.,0.)}).norm();let e2=ax.cross(e1);
   for j in 0..4{let o=wr-ax*(0.034+0.017*j as f32);let n=if i==1&&j==1{7}else{12};let mut ring=vec![];for q in 0..n{let a=|k:i32|k as f32*0.5236;let pt=|x:f32|o+(e1*x.cos()+e2*x.sin())*0.028;ring.push(c(pt(a(q)),pt(a(q+1)),0.0038,0.0038));}st.groups.push(Group::new(ring,0.001,if j%2==1{ZARI}else{BANGLE},0,her));}}
  else if girl{
   // Puffed short sleeves + bare arms
   let sl_end=mixv(sho,el,0.38);
   t.push(c(sho,sl_end,0.046,0.036));
   skin.push(c(mixv(sho,el,0.20),el,0.027,0.022));
   skin.push(c(el,wr,0.022,0.016));
  }
  else if w==Who::Dada{
   let seam=mixv(sho,el,0.19);
   t.push(c(p.chest+up*0.084+side*(s*0.077),sho-up*0.008,0.055,0.056));
   t.push(c(sho-up*0.008,seam,0.056,0.061));
   t.push(c(seam,el,if i==0&&writing{0.0576}else{0.061},0.050));
   let axis=(wr-el).norm();
   let cuff=wr-axis*if st.strip&&i==0{0.066}else{0.035};
   t.push(c(el,cuff,0.050,0.036));
   t.push(c(cuff-axis*0.017,cuff,0.038,0.037));
   skin.push(c(mixv(el,wr,0.30),wr,0.038,0.025));
   if st.strip&&i==0{
    let ax=(wr-el).norm();let e1=ax.cross(if ax.1.abs()<0.9{v(0.,1.,0.)}else{v(1.,0.,0.)}).norm();let e2=ax.cross(e1);
    let wc=wr-ax*0.015;
    st.groups.push(Group::new(vec![c(wc-ax*0.017,wc+ax*0.017,0.034,0.034)],0.001,STRIP,10,false));
    let mut band=vec![];let mut gold=vec![];
    // 60 mm loose hanging end
    let le0=wc-e1*0.032;let le1=le0+v(0.,-0.060,0.008);
    for j in -3i32..=3{let off=e2*(j as f32*0.004);
     let strip=if j.abs()==3{&mut gold}else{&mut band};
     strip.push(c(le0+off,le1+off,0.0028,0.0028));}
    st.groups.push(Group::new(band,0.002,STRIP,0,false));
    st.groups.push(Group::new(gold,0.001,ZARI,0,false));
   }
  }
  else{t.push(c(sho,mixv(sho,el,0.72),0.066,0.066));skin.push(c(sho,el,0.044,0.039));skin.push(c(el,wr,0.040,0.0255));}
  st.hand(h,if her{1.18}else if girl{0.74}else{1.0},i==0,w);
  let hip=p.pelvis+p.hside.norm()*s*hw;let kn=if her&&p.pelvis.1<0.3{p.feet[i]+v(0.,0.625,0.)-p.footf*0.055}else{ik(hip,p.feet[i],th,sn,p.kpole[i])};
  let ft=p.feet[i];let ff=p.footf.norm();
  let foot=if girl{
   let dir=if p.footf.dot(side).abs()>0.9{ff*s}else{ff};
   let ball=ft+dir*0.087-v(0.,ft.1-0.017,0.);
   let mut toes=vec![];
   let across=dir.cross(v(0.,1.,0.));
   toes.push(c(ball-across*0.016,ball+across*0.016,0.015,0.015));
   for j in 0..5{let a=ball+dir.cross(v(0.,1.,0.))*s*(j as f32-2.)*0.011;
    toes.push(c(a,a+dir*(0.04-0.004*j as f32)-v(0.,0.009,0.),0.0075,0.007-0.0005*j as f32));}
   st.groups.push(Group::new(toes,0.001,SK_G,0,false));
   [c(ft,ball,0.019,0.015),c(ft-dir*0.012-v(0.,0.036,0.),ball,0.019,0.016)]}
           else{[c(ft,ft+ff*0.10-v(0.,0.045,0.),0.040,0.026),c(ft-ff*0.03-v(0.,0.04,0.),ft+ff*0.16-v(0.,0.055,0.),0.030,0.019)]};
  if her{skin.push(c(hip,kn,0.050,0.032));skin.push(c(kn,ft,0.036,0.021));}
  else if girl{legs.push(c(p.pelvis+up*0.066,hip,0.067,0.062));
   legs.push(c(hip,kn,0.062,0.053));
   let cuff=mixv(kn,ft,0.88);
   legs.push(c(kn,cuff,0.053,0.046));
   legs.push(c(cuff,ft,0.034,0.025));}
  else if w==Who::Dada{legs.push(c(mixv(hip,kn,0.18),kn,0.084,0.080));legs.push(c(kn,mixv(kn,ft,0.80),0.081,0.074));skin.push(c(kn,ft,0.045,0.030));}
  else{legs.push(c(hip,kn,0.090,0.068));legs.push(c(kn,mixv(kn,ft,0.93),0.066,0.054));skin.push(c(mixv(kn,ft,0.8),ft,0.036,0.034));}
  st.groups.push(Group::new(foot.to_vec(),if girl{0.006}else{0.03},sk,1,her));}
 if her&&p.skirt&&p.pelvis.1<0.3{
  let a=(p.feet[0]+p.feet[1])*0.5;
  let b=a+v(0.,0.625,0.)-p.footf*0.055;
  st.groups.push(Group::new(vec![c(a-v(0.,0.07,0.),b,0.24,0.18),c(a,a+side*0.02,0.,0.)],0.001,INDIGO,11,true));
  for sign in [-1.,1.]{let o=side*sign*0.076;legs.push(c(p.pelvis+o,b+o,0.083,0.056));}
 }else if her&&p.skirt{for i in 0..2{let s=if i==0{1.}else{-1.};let hip=p.pelvis+p.hside.norm()*s*hw;let kn=ik(hip,p.feet[i],th,sn,p.kpole[i]);legs.push(c(hip,mixv(hip,kn,0.80),0.092,0.088));}let(ka,kb)=(ik(p.pelvis+p.hside.norm()*hw,p.feet[0],th,sn,p.kpole[0]),ik(p.pelvis-p.hside.norm()*hw,p.feet[1],th,sn,p.kpole[1]));let ha=p.pelvis+p.hside.norm()*hw;let hb=p.pelvis-p.hside.norm()*hw;for j in 1..8{let q=j as f32*0.135;legs.push(c(mixv(ha,ka,q),mixv(hb,kb,q),0.062,0.062));}let mut rag=vec![];let(f0,f1)=(p.feet[0],p.feet[1]);legs.push(c(ka,mixv(ka,f0,0.55),0.084,0.066));legs.push(c(kb,mixv(kb,f1,0.55),0.084,0.066));for j in 0..5{let q=j as f32*0.13;legs.push(c(mixv(ka,f0,q),mixv(kb,f1,q),0.050,0.050));}let(h0,h1)=(mixv(ka,f0,0.52),mixv(kb,f1,0.52));for i in 0..16{let a=mixv(h0,h1,i as f32/15.)+v(0.02*(hash(i,1,7)-0.5),0.,0.03*(hash(i,2,7)-0.5));let mut b=a+v(0.,-(0.12+0.20*hash(i,3,7)),0.);b.1=b.1.max(0.02);rag.push(c(a,b,0.024,0.003));}
for(m,(k,ft))in[(ka,f0),(kb,f1)].into_iter().enumerate(){let ax=(ft-k).norm();let e1=ax.cross(v(0.31,0.2,0.93)).norm();let e2=ax.cross(e1);for i in 0..8{let an=i as f32*0.7854;let a=mixv(k,ft,0.50)+(e1*an.cos()+e2*an.sin())*0.055;let mut b=a+(ax+v(0.,-0.7,0.)).norm()*(0.15+0.16*hash(i,m as i32,6));b.1=b.1.max(0.02);rag.push(c(a,b,0.021,0.003));}}
st.groups.push(Group::new(rag,0.016,INDIGO,4,her));}
 if w==Who::Dada{let(k0,k1)=(ik(p.pelvis+p.hside.norm()*hw,p.feet[0],th,sn,p.kpole[0]),ik(p.pelvis-p.hside.norm()*hw,p.feet[1],th,sn,p.kpole[1]));let gather=ss(0.76,0.42,p.pelvis.1-(p.feet[0].1+p.feet[1].1)*0.5);
  // Narrow the bridging folds as the knees tuck under the shirt.
  for j in 0..=3{
   let u=j as f32*0.26;let r=0.071-0.022*gather-0.006*u;
   legs.push(c(mixv(k0,p.feet[0],u),mixv(k1,p.feet[1],u),r,r));
  }
 }
 let tk=if w==Who::Dada{0.028}else if girl{0.032}else{0.05};
 let td=if w==Who::Dada{9}else if girl{0}else{3};
 st.groups.push(Group::new(t,tk,sh,td,her));if !legs.is_empty(){
  let mut trousers=Group::new(legs,if girl{0.012}else if w==Who::Dada{0.024}else{0.06},pa,4,her);
  trousers.hem=hem;
  st.groups.push(trousers);
 }st.groups.push(Group::new(skin,if girl{0.014}else{0.018},sk,1,her));
 let f=p.hf.norm();let u=(p.hu-f*p.hu.dot(f)).norm();let r=u.cross(f);let g=p.gaze.norm();
 if her{let hs=1.22f32;let mut hair=vec![];let at=|x:f32,y:f32,z:f32|p.head+(r*x+u*y+f*z)*hs;
  for i in 0..36{let q=|k|hash(i,k,61);let an=0.95+(i as f32/35.)*(std::f32::consts::TAU-1.90);let(sn,cs)=an.sin_cos();let out=(r*sn+f*cs).norm();let back=(-cs).max(0.);
   let root=at(sn*0.074,0.050,cs*0.092);let mid=at(sn*0.088,-0.075-0.03*q(1),cs*0.100)+out*(0.05*back);let len=0.46+0.24*q(2)+0.14*back;
   let mut end=mid+v(0.,-len,0.)+out*(0.02+0.05*q(3)+0.07*back)+v(0.010*(st.t*1.3+i as f32).sin(),0.,0.010*(st.t*1.1+i as f32*2.).cos());if end.1<0.025{end=end+out*(0.025-end.1).min(0.30)*0.5;end.1=0.025;}
   let m2=mixv(mid,end,0.5)+out*(0.012+0.05*back)+v(0.02*(q(4)-0.5),0.,0.02*(q(5)-0.5));hair.push(c(root,mid,0.018,0.016));hair.push(c(mid,m2,0.016,0.011));hair.push(c(m2,end,0.011,0.003));
   if i%6==5{
    for j in 0..3{st.groups.push(Group::new(hair.iter().skip(j).step_by(3).copied().collect(),0.012,HAIR_N,5,true));}
    hair.clear();
   }
  }
  for sign in [-1.,1.]{
   let mut stray=vec![];
   for i in 0..6{
    let x=0.051+i as f32*0.003;
    let a=at(sign*(x-0.021),0.091,0.064);
    let b=at(sign*x,0.036,0.085-i as f32*0.003);
    let m=at(sign*(x+0.006),-0.038,0.077);
    let end=at(sign*(x+0.004*(i as f32).sin()),-0.13-0.018*i as f32,0.070);
    stray.extend([c(a,b,0.0013,0.0011),c(b,m,0.0011,0.001),c(m,end,0.001,0.0008)]);
   }
   st.groups.push(Group::new(stray,0.0003,HAIR_N,0,true));
  }
 }
 if girl{
  let mut plaits=vec![];let mut bows=vec![];
  for s in [-1f32,1.]{
   let root=p.head+r*s*0.084-u*0.013;
   let bend=p.neck-side*s*0.084+fwd*0.065+up*0.037;
   let bc=p.chest-side*s*0.061+fwd*0.094+up*0.006+r*0.004*(st.t*2.4+s).sin();
   plaits.push(c(root,bend,0.015,0.014));
   for k in 0..5{
    let t=k as f32/5.;let pt=|a|mixv(bend,bc,a);
    for j in [-1.,1.]{
     let d=side*j*s;
     plaits.push(c(pt(t)+d*0.007,pt(t+0.2)-d*0.006+fwd*j*0.005,0.010-0.003*t,0.008-0.002*t));
    }
   }
   for j in [-1.,1.]{
    bows.push(c(bc,bc+side*j*0.018+up*0.004,0.004,0.010));
    bows.push(c(bc,bc+side*j*0.010-up*0.028,0.005,0.003));
   }
  }
  st.groups.push(Group::new(plaits,0.004,HAIR_B,0,false));
  st.groups.push(Group::new(bows,0.002,RIBBON,0,false));
 }
 st.heads.push(Head{pos:p.head,r,u,f,who:w,open:p.open,gaze:v(g.dot(r),g.dot(u),g.dot(f)),brow:p.brow,mouth:p.mouth,s:if her{1.22}else if girl{1.0752}else{1.},neck:p.neck,nr:if her{0.034}else if girl{0.02325}else if w==Who::Dada{0.045}else{0.047}});}
pub fn head_local(h:&Head,p:V)->V{let q=p-h.pos;v(q.dot(h.r),q.dot(h.u),q.dot(h.f))*(1./h.s)}
fn head(h:&Head,p:V)->(f32,u8){let pw=p;let q=head_local(h,p);let b=q.len()-0.19;let nk=cap(pw,h.pos-h.u*0.05*h.s-h.f*0.018*h.s,h.neck,h.nr,h.nr*1.15);
 if b>0.06{return if nk<b*h.s{(nk,sk(h.who))}else{(b*h.s,sk(h.who))}}
 let a=v(q.0.abs(),q.1,q.2);let (na,da,gl)=(h.who==Who::Naale,h.who==Who::Dada,h.who==Who::Girl);
 let mut d=if gl{
  let mut dg=ell(q-v(0.,0.030,-0.008),v(0.079,0.090,0.094));
  dg=smin(dg,ell(q-v(0.,-0.035,0.022),v(0.048,0.041,0.052)),0.042);
  dg=smin(dg,ell(a-v(0.036,-0.013,0.044),v(0.030,0.027,0.029)),0.030);
  dg
 }else{
  let mut da0=ell(q-v(0.,0.034,-0.012),if na{v(0.071,0.100,0.097)}else{v(0.0745,0.092,0.096)});
  da0=smin(da0,ell(q-v(0.,-0.052,0.026),if na{v(0.040,0.066,0.052)}else if da{v(0.049,0.056,0.056)}else{v(0.052,0.056,0.058)}),0.045);
  da0=smin(da0,ell(a-v(0.043,-0.012,0.052),v(0.022,0.015,0.024)),if na{0.018}else{0.03});
  if na||da{da0=smax(da0,-((a-v(0.056,-0.046,0.062)).len()-if na{0.020}else{0.014}),0.03);}
  da0=smin(da0,cap(a,v(0.046,0.026+h.brow*0.004,0.070),v(0.013,0.025-h.brow*0.005,0.086),0.009,0.009),0.02);
  da0
 };
 // nose
 let ns=if gl{0.36}else if na{0.80}else{1.};
 if gl{
  d=smin(d,cap(q,v(0.,0.016,0.082),v(0.,-0.006,0.082+0.020*ns),0.004,0.006),0.010);
  d=smin(d,(a-v(0.005,-0.008,0.086+0.004*ns)).len()-0.004,0.005);
  d=smax(d,-((a-v(0.003,-0.011,0.090+0.003*ns)).len()-0.0012),0.001);
 }else{
  d=smin(d,cap(q,v(0.,0.020,0.084),v(0.,-0.021,0.084+0.024*ns),0.0065,0.0105*ns.max(0.7)),0.016);d=smin(d,(a-v(0.0105,-0.0245,0.089+0.005*ns)).len()-0.0085*ns,0.010);d=smax(d,-((a-v(0.0058,-0.0325,0.096+0.004*ns)).len()-0.0036),0.004);
 }
 // sockets, eyeballs, lids
 let ec=if gl{v(0.033,0.021,0.070)}else{v(0.0315,0.0065,0.0715)};
 let(er_ball,er_lid,ehw,ehi)=if gl{(0.0180,0.0205,0.0190,0.0112)}else{(0.0148,0.0170,0.0158,0.0095)};
 d=smax(d,-((a-if gl{v(0.033,0.021,0.105)}else{v(0.032,0.007,0.103)}).len()-if na{0.024}else if gl{0.022}else{0.019}),0.016);
 let e=a-ec;let el=e.len();let eye=el-er_ball;let lid=el-er_lid;let ww=1.-(e.0/ehw).powi(2);let hi=ehi*h.open*ww.max(0.).sqrt();let gap=((e.1-0.0006).abs()-hi).max(e.0.abs()-ehw);let lid=smax(lid,-gap,0.0022);
 d=smin(d,lid,0.007);d=smax(d,-gap.max(-(e.2-0.004)).max(el-if gl{0.024}else{0.021}),0.0015);
 // mouth
 let my=if gl{-0.032}else{-0.0590};let mz=if na{0.076}else if gl{0.084}else{0.086};let cv=q.0*q.0*6.5;let mut m=sk(h.who);
 if !na{let mw=if gl{0.0098}else{0.020};let mw2=if gl{0.0091}else{0.018};let up=cap(v(a.0,q.1,q.2+cv),v(0.,my+if gl{0.002}else{0.0042}+h.mouth*0.002,mz-0.0015),v(mw,my+0.0012,mz-0.0045),if gl{0.00253}else{0.0055},0.0022);let lo=cap(v(a.0,q.1,q.2+cv),v(0.,my-if gl{0.0023}else{0.0052}-h.mouth*0.010,mz-0.002),v(mw2,my-0.0018-h.mouth*0.003,mz-0.005),if gl{0.00275}else{0.0062},0.0025);let l=smin(up,lo,0.002);if l<d+0.001{m=LIP}d=smin(d,l,0.005);
  d=smax(d,-(ell(q-v(0.,my-h.mouth*0.005,mz),v(if gl{0.0084}else{0.017},0.0009+h.mouth*0.007,0.014))),0.002);}
 else{let sl=((q.1-my-0.0015*(q.0*420.).sin()).abs()-0.0009).max(a.0-0.030).max(-(q.2-0.05));d=smax(d,-sl,0.004);let dy=q.1-my;
  let thread=|x:f32|(x-(x/0.0075).round()*0.0075).abs();
  let stitch=thread(q.0+dy*0.46).min(thread(q.0-dy*0.46))-0.00072;
  let st=stitch.max(a.0-0.030).max(dy.abs()-0.006).max(0.045-q.2);
  if st<0.0003{m=HAIR_B}
  d=d.min((d-0.0013).max(st));}
 // ears
 let er=a-if gl{v(0.075,-0.002,-0.010)}else{v(0.0755,-0.002,-0.012)};
 let ear_sz=if gl{v(0.0062,0.023,0.014)}else{v(0.0075,0.029,0.018)};
 let ear=ell(v(er.0-er.2*-0.25,er.1,er.2),ear_sz);let ear=smax(ear,-(ell(er-v(0.006,0.002,0.003),ear_sz*0.65)),0.004);d=smin(d,ear*if na{1.4}else{1.},0.009);
 if da{// skin folds
  d+=0.0011*((q.1*430.+(a.0*60.).sin()*1.3).sin())*ss(0.035,0.055,q.1)*ss(0.06,0.09,q.2)+0.0012*((a.0*300.+q.1*380.).sin())*ss(0.045,0.055,a.0)*ss(0.03,0.0,(q.1-0.005).abs())*ss(0.03,0.05,q.2);}
 if na&&d<0.03{d+=0.0016*(noise(q*90.)-0.5)+0.003*(noise(q*34.)-0.5);}
 d=smin(d,nk/h.s,0.028);
 let mut best=(d,m);if eye<best.0{best=(eye,EYE)}
 match h.who{
  Who::Girl=>{
   let hb=ell(q-v(0.,0.036,-0.010),v(0.084,0.094,0.099));
   if hb>0.045{let e=hb-0.03;if e<best.0{best=(e,HAIR_B)}}
   else{
    let n=noise(v(q.0*140.,q.1*30.,q.2*60.))*0.003;
    let cut=0.076-0.47*a.0-0.64*(0.065-q.2).max(0.)+0.003*(a.0*120.).sin();
    let hr=smax(hb-n,(cut-q.1)*0.82,0.009).max((0.0017-a.0).min(q.1-0.072));
    if hr<best.0{best=(hr*0.8,if a.0<0.0016&&q.1>0.074{SK_G}else{HAIR_B})}
    for i in 0..3{
     let x=0.034+i as f32*0.006;
     let hair=cap(a,v(x,0.064,0.080-0.5*(x-0.034)),v(x+0.009,0.055-0.003*i as f32,0.074-0.8*(x-0.034)),0.00048,0.00021);
     if hair<best.0{best=(hair,HAIR_B)}
    }
   }
   let arch=0.045-13.*(a.0-0.032).powi(2)+h.brow*(0.054-a.0)*0.17;
   if (q.1-arch).abs()<0.0011*ss(0.050,0.042,a.0)&&a.0>0.015&&a.0<0.049&&q.2>0.05{best.1=HAIR_B}
   if (e.1-hi-0.001).abs()<0.00055&&e.0.abs()<ehw&&e.2>0.004{best.1=HAIR_B}
  }
  Who::Aarav=>{let far=ell(q-v(0.,0.040,-0.016),v(0.086,0.100,0.105));if far>0.045{let e=far-0.03;if e<best.0{best=(e,HAIR_B)}return(best.0*h.s*0.85,best.1)}let n=noise(v(q.0*150.+q.1*30.,q.1*26.,q.2*46.))*0.012+noise(q*38.)*0.012;let cut=0.052-0.42*(0.075-q.2).max(0.)-n*0.9;let mut hr=ell(q-v(0.,0.040,-0.016),v(0.086,0.100,0.105))-n+0.006;hr=smax(hr,(cut-q.1)*0.8,0.012);
   for(x0,x1,y1)in[(-0.045f32,-0.052f32,0.036f32),(-0.022,-0.032,0.028),(0.004,-0.012,0.030),(0.028,0.012,0.037),(0.05,0.044,0.040)]{hr=smin(hr,cap(q,v(x0,0.105,0.064),v(x1,y1,0.098-x1.abs()*0.32),0.014,0.0025)-n*0.12,0.012);}
   if hr<best.0{best=(hr*0.75,HAIR_B)}let eb=cap(a,v(0.049,0.0275+h.brow*0.003,0.073),v(0.016,0.0275-h.brow*0.006,0.0925),0.0022,0.0042)+0.0012*noise(q*500.);if eb<best.0{best=(eb,HAIR_B)}}
  Who::Dada=>{let far=ell(q-v(0.,0.036,-0.016),v(0.0815,0.096,0.1005)).min(ell(q-v(0.,-0.066,0.036),v(0.0585,0.066,0.062)));if far>0.04{let e=far-0.025;if e<best.0{best=(e,HAIR_W)}return(best.0*h.s*0.85,best.1)}let n=noise(v(q.0*210.,q.1*52.,q.2*210.))*0.007+noise(q*60.)*0.006;let mut br=ell(q-v(0.,-0.072,0.034),v(0.0585,0.062,0.062))-n+0.003;br=smax(br,q.1+0.034+0.0-(a.0-0.035).max(0.)*2.2,0.008);br=smax(br,-(ell(q-v(0.,-0.0605,0.092),v(0.0215,0.0075+0.008*h.mouth,0.03))),0.006);
   let mu=cap(v(a.0,q.1,q.2+cv),v(0.003,-0.0445,0.0965),v(0.030,-0.058,0.083),0.0068,0.004)-n*0.35+0.001;br=smin(br,mu,0.006);let hr=smax(ell(q-v(0.,0.036,-0.016),v(0.0815,0.096,0.1005))-n*0.8+0.003,0.070-0.95*(0.052-q.2).max(0.)-q.1-n,0.008);let eb=cap(a,v(0.050,0.0285,0.074),v(0.015,0.0265,0.0935),0.003,0.005)-0.002*noise(q*400.);
   let w=br.min(hr).min(eb);if w<best.0{best=(w*0.8,HAIR_W)}}
  Who::Naale=>{let hb=ell(q-v(0.,0.036,-0.014),v(0.080,0.108,0.106));if hb>0.045{let e=hb-0.03;if e<best.0{best=(e,HAIR_N)}}else{let n=noise(v(q.0*170.,q.1*24.,q.2*60.))*0.007;let part=0.006*ss(0.007,0.,a.0)*ss(-0.02,0.04,q.2);let cut=0.076-0.55*a.0.min(0.06)-0.9*(0.060-q.2).max(0.);let hr=smax(hb-n+part,(cut-q.1)*0.7,0.010);if hr<best.0{best=(hr*0.8,HAIR_N)}}
   let o=q-v(0.016,-0.036,0.096);let nath=((v(o.0,o.1,0.).len()-0.0085).powi(2)+o.2*o.2).sqrt()-0.0011;if nath<best.0{best=(nath,ZARI)}}}
 (best.0*h.s*0.85,best.1)}
fn sk(w:Who)->u8{match w{Who::Aarav=>SK_A,Who::Dada=>SK_D,Who::Girl=>SK_G,_=>SK_N}}
/// Door-leaf space: x outward normal (toward room +), z across.
pub fn leaf(st:&St,p:V,i:usize)->V{let s=if i==0{-1.}else{1.};let q=p-v(DOOR_X,0.,s*0.6);let a=st.door[i]*s;let(sn,cs)=a.sin_cos();v(q.0*cs-q.2*sn,q.1,q.0*sn+q.2*cs)+v(0.,0.,s*0.6)}
fn room(st:&St,p:V)->(f32,u8){let mut b=(p.1+if p.0< -4.1{0.22*ss(-4.1,-4.12,p.0)}else{0.},if p.0< -4.1{MUD}else{STONE});if p.0< -4.0&&p.0> -4.3{b.0=(p.1+0.22).min(bx(p-v(-3.05,-0.5,0.),v(1.05,0.5,9.)));}
 let mut u=|d:f32,m:u8|if d<b.0{b=(d,m)};
 // walls
 let mut wd=bx(p-v(-2.325,1.6,0.),v(0.125,1.8,7.));let hole=bx(p-v(-2.3,0.9,0.),v(0.5,1.1,0.6));wd=smax(wd,-hole,0.02);
 if st.win{let whole=bx(p-v(-2.325,1.325,1.55),v(0.3,0.365,0.29));wd=smax(wd,-whole,0.004);}
 u(wd,PLASTER);
 if st.win{let wq=p-v(-2.325,1.325,1.55);if bx(wq,v(0.35,0.55,0.50))<0.15{
  let ft=rbx(wq-v(0.,0.345,0.),v(0.145,0.02,0.29),0.004);
  let fb=rbx(wq-v(0.,-0.345,0.),v(0.145,0.02,0.29),0.004);
  let fl=rbx(wq-v(0.,0.,-0.27),v(0.145,0.365,0.02),0.004);
  let fr=rbx(wq-v(0.,0.,0.27),v(0.145,0.365,0.02),0.004);
  let sill=rbx(p-v(-2.16,0.985,1.55),v(0.065,0.022,0.31),0.005);
  u(ft.min(fb).min(fl).min(fr).min(sill),DOOR);
 }}
 if st.peg{let pq=p-v(-2.17,1.55,0.95);if pq.len()<0.2{u(cap(p,v(-2.22,1.55,0.95),v(-2.10,1.56,0.95),0.014,0.011).min(cyl(v(pq.0+0.03,pq.2,pq.1),0.022,0.008)),CHAIR)}}
 if p.0> -2.6{u(2.45-p.0,PLASTER);u(p.2+2.2,PLASTER);if p.2>1.0{u(2.6-p.2,PLASTER)}u(2.95-p.1,BEAM);let bz=(p.0/0.75-(p.0/0.75).round())*0.75;u(bx(v(bz,p.1-2.86,0.),v(0.05,0.08,1.))*0.95,BEAM);}
 else{u(bx(p-v(-3.3,2.62,0.),v(1.05,0.05,7.)),BEAM);let q=v(p.0+3.95,p.1-1.2,p.2.abs()-1.45);u(rbx(q,v(0.07,1.5,0.07),0.015),BEAM);}
 // frame, leaves, latch
 let fz=p.2.abs();if p.0> -1.5{u(p.0+1.62,DOOR)}else if p.0< -3.1{u(-2.5-p.0+0.0,DOOR)}else{let fr=rbx(v(p.0+2.3,p.1-1.0,fz-0.645),v(0.15,1.05,0.045),0.01).min(rbx(p-v(-2.3,2.045,0.),v(0.15,0.045,0.69),0.01)).min(rbx(p-v(-2.3,0.012,0.),v(0.12,0.014,0.6),0.006));u(fr,DOOR);
  for i in 0..2{let s=if i==0{-1.}else{1.};let q=leaf(st,p,i);let l=q-v(0.,1.0,s*0.3075);let mut d=rbx(l,v(0.0225,0.98,0.2925),0.006);if d<0.1{for y in[-0.72f32,0.60]{d=d.min(rbx(l-v(0.028,y,0.),v(0.012,0.06,0.27),0.005));}let pl=((l.2+0.2925)/0.195-((l.2+0.2925)/0.195).round())*0.195;d=d.max(-(v(l.0.abs()-0.0235,0.,pl).len()-0.004));}u(d,DOOR);
   if (l.1-0.05).abs()<0.8{if i==1{let r=q-v(0.050,1.05,0.20);let a=st.latch;let(sn,cs)=a.sin_cos();let r=v(r.0,r.1*cs+r.2*sn,-r.1*sn+r.2*cs);let bar=rbx(r-v(0.,0.,-0.19),v(0.006,0.017,0.215),0.004);let piv=cap(r,v(-0.03,0.,0.),v(0.012,0.,0.),0.014,0.014);let kn=(r-v(0.012,0.022,-0.33)).len()-0.013;u(bar.min(piv).min(kn),IRON);}
    else{let r=q-v(0.050,1.05,-0.14);let hk=rbx(r-v(0.,-0.030,0.),v(0.014,0.008,0.016),0.003).min(rbx(r-v(0.012,-0.008,0.),v(0.004,0.026,0.016),0.003)).min(rbx(r-v(-0.018,-0.012,0.),v(0.008,0.045,0.02),0.003));u(hk,IRON);}}}}
 // furniture
 if st.chair{let q=p-chair_position(st);let bb=bx(q-v(0.05,0.68,0.),v(0.36,0.72,0.36));if bb>0.12{u(bb,CHAIR)}else{let a=v(q.0,q.1,q.2.abs());let mut d=rbx(q-v(0.,0.43,0.),v(0.27,0.025,0.28),0.01);d=d.min(cap(a,v(-0.24,0.,0.25),v(-0.24,0.66,0.25),0.022,0.022)).min(cap(a,v(0.27,0.,0.25),v(0.34,1.32,0.25),0.026,0.024));d=d.min(rbx(a-v(0.02,0.675,0.26),v(0.29,0.016,0.034),0.012));let tl=q.0-0.27-(q.1)*0.053;d=d.min(rbx(v(tl,q.1-1.26,q.2),v(0.018,0.07,0.25),0.012)).min(rbx(v(tl,q.1-0.62,q.2),v(0.016,0.04,0.25),0.01));let sz=q.2-(q.2/0.095).round().clamp(-2.,2.)*0.095;d=d.min(rbx(v(tl,q.1-0.93,sz),v(0.010,0.30,0.024),0.006));u(d*0.95,CHAIR);}}
 if st.table{let tp=if let Some(ol)=st.olamp{v(ol.0,0.,ol.2)}else{TABLE_P};let q=p-tp;let bb=bx(q-v(0.,0.28,0.),v(0.25,0.32,0.25));if bb>0.1{u(bb,CHAIR)}else{let a=v(q.0.abs(),q.1,q.2.abs());u(rbx(q-v(0.,0.545,0.),v(0.23,0.018,0.23),0.008).min(cap(a,v(0.19,0.,0.19),v(0.17,0.54,0.17),0.017,0.02)),CHAIR);}}
 if st.mat_on{u(rbx(p-v(0.05,0.004,0.97),v(0.42,0.008,0.62),0.004),MAT);}
 // clock on back wall
 if st.clock_on{let q=p-v(-0.55,1.95,-2.17);if q.len()<0.4{let cc=v(q.0,q.2,q.1);u(cyl(cc,0.155,0.03)-0.006,CHAIR);u(cyl(cc-v(0.,0.03,0.),0.135,0.009),CLOCK);}else{u(q.len()-0.2,CHAIR)}}
 // curtain, back wall right
 if p.2< -1.6{let w=0.03*((p.0*34.).sin()+0.5*(p.0*71.+1.).sin())+0.05*st.curtain*(p.0*5.+st.t*2.2).sin()*ss(2.1,0.9,p.1);u(bx(v(p.0-1.75,p.1-1.35,p.2+2.08+w),v(0.42,0.75,0.012))*0.7,CURTAIN);}
 b}
fn lantern(p:V,o:V)->(f32,u8){let q=p-o;let bb=bx(q-v(0.,0.15,0.),v(0.085,0.18,0.085));if bb>0.06{return(bb,LMETAL)}let mut d=cyl(q-v(0.,0.028,0.),0.066,0.026)-0.006;d=smin(d,cyl(q-v(0.,0.066,0.),0.036,0.014)-0.003,0.01);d=d.min(cyl(q-v(0.,0.222,0.),0.036,0.012)-0.004).min(cap(q,v(0.,0.232,0.),v(0.,0.262,0.),0.030,0.014));let a=v(q.0.abs(),q.1,q.2);d=d.min(cap(a,v(0.064,0.03,0.),v(0.064,0.21,0.),0.0045,0.0045)).min(cap(a,v(0.064,0.21,0.),v(0.03,0.226,0.),0.0045,0.0045));
 let hr=v(q.0,(q.1-0.245).max(0.)+0.0,q.2);let ring=((v(hr.0,hr.1,0.).len()-0.066).powi(2)+q.2*q.2).sqrt()-0.003;d=d.min(ring.max(0.21-q.1));for y in[0.105f32,0.175]{d=d.min((((q.0*q.0+q.2*q.2).sqrt()-0.053).powi(2)+(q.1-y).powi(2)).sqrt()-0.002);}
 let fl=ell(q-v(0.,0.118,0.),v(0.0135,0.034,0.0135));if fl<d{(fl,FLAME)}else{(d,LMETAL)}}
fn oil_lamp(p:V,o:V)->(f32,u8){let q=p-o;let bb=bx(q-v(0.,0.04,0.),v(0.06,0.06,0.06));if bb>0.04{return(bb,BRASS)}
 let bowl=smin(ell(q-v(0.,0.016,0.),v(0.045,0.016,0.045)),cyl(q-v(0.,0.006,0.),0.028,0.006),0.006);
 let cavity=ell(q-v(0.,0.026,0.),v(0.038,0.010,0.038));
 let d=smax(bowl,-cavity,0.003).min(cap(q,v(0.022,0.020,0.),v(0.046,0.025,0.),0.012,0.006));
 let wk=cap(q,v(0.034,0.018,0.),v(0.041,0.032,0.),0.0035,0.0025);
 let fl=ell(q-v(0.042,0.044,0.),v(0.0085,0.019,0.0085));
 if fl<d&&fl<wk{(fl,FLAME)}else if wk<d{(wk,IRON)}else{(d,BRASS)}}
/// Distance and material. `her` false hides Naale Baa (used by the wipe).
fn hem_prop(p:V,o:V,n:V,up:V)->(f32,u8){
 let n=n.norm();let u=(up-n*up.dot(n)).norm();let r=u.cross(n);
 let q=p-o;let l=v(q.dot(r),q.dot(u),q.dot(n));
 if bx(l,v(0.20,0.16,0.06))>0.06{return(bx(l,v(0.17,0.13,0.02)),INDIGO)}
 let wave=0.009*(l.0*26.+l.1*6.).sin()+0.004*(l.0*52.-l.1*14.).sin();
 let z=l.2-wave;
 // 0.30 x 0.22 m cloth panel with 34 mm torn gap along bottom border
 let gap_x=l.0.abs()<0.017 && l.1< -0.055;
 let d_panel=bx(v(l.0,l.1,z),v(0.15,0.11,0.0035));
 let d_gap=bx(v(l.0,l.1+0.092,z),v(0.017,0.042,0.02));
 let mut d=smax(d_panel,-d_gap,0.003);
 // Frayed threads hanging inside gap and along lower edge
 let mut m=if l.1< -0.072 && !gap_x {ZARI} else {INDIGO};
 if l.1< -0.065 && l.0.abs()<0.022 {
  let tx=((l.0+0.017)/0.0068).round()*0.0068-0.017;
  let flen=0.028+0.016*hash((tx*1000.) as i32,3,7);
  let thr=cap(v(l.0,l.1,z),v(tx,-0.062,0.),v(tx+0.003*(hash((tx*1000.) as i32,5,9)-0.5),-0.062-flen,0.004),0.0014,0.0008);
  if thr<d{d=thr;m=if thr<d_gap+0.006{ZARI}else{INDIGO}}
 }
 // Thin gold accent line above border
 if (l.1+0.068).abs()<0.004 && !gap_x {m=ZARI}
 (d,m)
}
pub fn map(st:&St,p:V,her:bool)->(f32,u8,i16){let r=room(st,p);let mut b=(r.0,r.1,-1i16);
 for(i,g)in st.groups.iter().enumerate(){if g.her&&!her{continue}let bd=if g.mat==HAIR_N||g.mat==CURTAIN{bx(p-g.c,g.extent)}else{(p-g.c).len()-g.r};if bd>=b.0{continue}if bd>0.08{b=(bd.max(0.05),g.mat,i as i16);continue}
  if g.disp>=7{
   let axis=g.caps[0];let y=axis.ba.norm();let q=p-axis.a;let h=q.dot(y);let len=axis.ba.len();
   let mut mat=g.mat;
   let d=if g.disp==10{
    if h<0.005||h>0.029{mat=ZARI}
    ((q-y*h).len()-0.032).max((-h).max(h-len))
   }else{
    let x=g.caps[1].ba.norm();let z=y.cross(x);
    let (u,w)=(q.dot(x),q.dot(z));let t=sat(h/len);
    match g.disp{
     13=>{
      // Horizontal sections follow the bent thighs, with a rounded, pooled edge.
      let flat=v(axis.ba.0,0.,axis.ba.2);
      let forward=(flat-x*flat.dot(x)).norm();
      let along=q.dot(forward);
      let run=flat.dot(forward)-0.05;
      let t=sat(along/run);
      let lateral=q.dot(x)-flat.dot(x)*t;
      let width=0.151+0.031*t+0.016*ss(0.10,0.,p.1);
      let wave=(lateral*80.+along*3.).cos();
      let top=axis.a.1+axis.ba.1*t+0.080+0.006*wave;
      let edge=along-run-0.05-0.007*wave;
      let sides=lateral.abs()-width-0.004*(along*74.).sin();
      let body=smax(sides,p.1-top,0.055);
      smax(body,edge.max(-along-0.086),0.032).max(0.002-p.1)*0.45
     }
     12=>{
      let radius=0.109+t*0.129;
      let depth=0.104+0.005*(u*72.).cos();
      let rim=(v(u*depth/radius,w,0.).len()-depth).max(-h-0.058);
      let shell=rim.max(-rim-0.009-(len-h)*0.5);
      smax(shell,h-len,0.006).max(0.004-p.1)*0.74
     }
     7=>{
      let a=u.atan2(w);let fold=(6.*a+0.15*t).cos();
      let r=0.089+0.074*t+(0.003+0.007*t)*fold+0.002*(18.*a).cos()*(1.-t);
      let seam=0.004*ss(0.009,0.004,h.abs())+0.002*ss(0.006,0.003,(len-h).abs());
      (v(u,w,0.).len()-r-seam).max((-h-0.005).max(h-len))*0.78
     }
     8=>ell(v(u.abs()-0.032,h+0.73*w-0.028,w-0.043),v(0.031,0.009,0.045))*0.68,
     9=>{
      let rad=(0.209-0.018*t)*(1.-0.10*ss(0.31,0.,(t-0.45).abs()));
      let folds=0.008*(u*81.+0.45*(h*7.).sin()).sin()+0.003*((h+u.abs()*0.62)*135.).sin()*ss(0.09,0.17,u.abs())*ss(0.25,0.12,len-h);
      let top=h-len+0.95*u*u;
      let depth=0.116+0.028*ss(0.58,0.25,t);
      let mut d=smax(v(u*depth/rad,w,0.).len()-depth-folds,top,if st.ep3_young_dada{0.13}else{0.075}).max(-h);
      if w>0.{d=d.max((0.005-u.abs()).min(h-len+0.078).min(w-0.092));}
      // The first two caps define the shirt profile. Blend the yoke and
      // sleeves into it before comparing with skin, trim or other groups.
      let mut sleeve=1e9f32;
      for c in &g.caps[2..]{
       let pa=p-c.a;let u=sat(pa.dot(c.ba)*c.iv);
       sleeve=smin(sleeve,(pa-c.ba*u).len()-mix(c.ra,c.rb,u),g.k);
      }
      let q=p-g.c;
      if sleeve<0.06{
       let n=noise(v(q.0*9.+q.1*6.,q.1*7.,q.2*9.))*2.2;
       sleeve+=0.00175*(q.0*72.+n+q.2*64.).sin()-0.0015;
      }
      smin(d*0.67,sleeve*0.85,0.023)
     }
     _=>{
      let pool=ss(0.10,0.,h);let a=u.atan2(w);
      let r=0.048+0.010*(1.-t)+pool*0.055+0.004*(a*10.+h*3.).sin();
      let edge=(u.abs()-0.077-0.046*pool).max(0.);
      let crown=(h-len+0.043*ss(0.065,0.,u.abs())).max(0.);
      (v(edge,crown,w).len()-r).max(-h)*0.7
     }
    }
   };
   if d<b.0{b=(d,mat,i as i16)}continue
  }
  let mut d=1e9f32;for c in &g.caps{{let pa=p-c.a;let h=sat(pa.dot(c.ba)*c.iv);let q=(pa-c.ba*h).len()-mix(c.ra,c.rb,h);d=smin(d,q,g.k)}}
  if d<0.06{let q=p-g.c;match g.disp{2=>{d+=0.004*(noise(q*42.)-0.5)}3=>{let n=noise(v(q.0*9.+q.1*6.,q.1*7.,q.2*9.))*2.2;d+=0.007*((q.1*38.+n*5.+q.0*14.).sin())*0.5-0.003;d*=0.85}6=>{let n=noise(v(q.0*9.+q.1*6.,q.1*7.,q.2*9.))*2.2;d+=0.0035*((q.0*72.+n+q.2*64.).sin())*0.5-0.0015;d*=0.85}4 if g.mat==SALWAR=>{d=(d+0.003*(q.0*158.+q.2*132.+q.1*5.).sin())*0.72}4=>{let n=noise(q*7.)*3.;d+=0.006*((q.0*30.+q.2*34.+n*3.).sin())*0.5;d*=0.85}5=>{d+=0.0012*(noise(v(q.0*250.,q.1*7.,q.2*250.))-0.5);d*=0.85}_=>{}}}
  // Clip after cloth displacement so folds cannot break through the standing frock.
  if let Some((edge,up))=g.hem{d=d.max((p-edge).dot(up)*0.72);}
  if d<b.0{b=(d*0.95,g.mat,i as i16)}}
 for(i,h)in st.heads.iter().enumerate(){if h.who==Who::Naale&&!her{continue}let bd=(p-h.pos).len()-0.27*h.s;if bd>=b.0{continue}if bd>0.1{let nb=(p-h.neck).len()-0.1;b=(bd.max(0.04),SK_A,1000+i as i16);let _=nb;continue}let d=head(h,p);if d.0<b.0{let hm=if d.1==HAIR_W&&st.ep3_young_dada{HAIR_YD}else{d.1};b=(d.0,hm,1000+i as i16)}}
 if let Some(o)=st.lantern{let d=lantern(p,o);if d.0<b.0{b=(d.0,d.1,-2)}}
 if let Some(o)=st.olamp{let d=oil_lamp(p,o);if d.0<b.0{b=(d.0,d.1,-5)}}
 if let Some((o,n,u))=st.hem{let d=hem_prop(p,o,n,u);if d.0<b.0{b=(d.0,d.1,-6)}}
 if let Some((o,n,u))=st.phone{let q=p-o;let bd=q.len()-0.1;if bd<b.0{if bd>0.05{b=(bd,PHONE,-3)}else{let r=u.cross(n);let l=v(q.dot(r),q.dot(u),q.dot(n));let d=rbx(l,v(0.036,0.076,0.0045),0.004);if d<b.0{b=(d,if l.2>0.003&&l.0.abs()<0.0335&&l.1.abs()<0.0725{SCREEN}else{PHONE},-3)}}}}
 if let Some((o,r))=st.drop{let q=p-o;let d=smin(q.len()-r,cap(q,v(0.,0.,0.),v(0.,r*1.9,0.),r*0.7,r*0.15),r*0.6);if d<b.0{b=(d,DROP,-4)}}
 let r=crate::ep3_village::map_village(st,p);if r.0<b.0{b=r}
 let r=crate::ep3_props::map_props(st,p);if r.0<b.0{b=r}
 crate::ep3_baraati::map_baraati_into(st,p,b)}
