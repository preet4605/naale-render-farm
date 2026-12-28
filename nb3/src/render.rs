//! Shading, ray marching and camera post.
use crate::m::*;use crate::scene::*;use crate::scene::mt::*;use std::sync::atomic::*;
pub struct Tex{w:usize,h:usize,d:Vec<u8>}
impl Tex{pub fn load(dir:&str,n:&str)->Tex{let b=std::fs::read(format!("{dir}/{n}.pgm")).unwrap_or_else(|e|panic!("texture {n}: {e}"));let mut i=0;let mut tok=vec![];while tok.len()<4{while b[i].is_ascii_whitespace(){i+=1}let s=i;while !b[i].is_ascii_whitespace(){i+=1}tok.push(String::from_utf8_lossy(&b[s..i]).to_string())}Tex{w:tok[1].parse().unwrap(),h:tok[2].parse().unwrap(),d:b[i+1..].to_vec()}}
 pub fn s(&self,u:f32,w:f32)->f32{if !(0. ..1.).contains(&u)||!(0. ..1.).contains(&w){return 0.}let(x,y)=((u*self.w as f32-0.5).max(0.),(w*self.h as f32-0.5).max(0.));let(i,j)=(x as usize,y as usize);let(a,b)=(x-i as f32,y-j as f32);let g=|i:usize,j:usize|self.d[j.min(self.h-1)*self.w+i.min(self.w-1)]as f32/255.;mix(mix(g(i,j),g(i+1,j),a),mix(g(i,j+1),g(i+1,j+1),a),b)}}
pub const PHOTO_W:usize=960;
pub const PHOTO_H:usize=720;
pub const PHOTO_PPM_NAME:&str="frame_photo.ppm";
pub struct RgbTex{pub w:usize,pub h:usize,pub d:Vec<u8>}
impl RgbTex{
 pub fn parse_canonical_p6(b:&[u8],expect_w:usize,expect_h:usize)->Result<RgbTex,String>{
  let hdr=format!("P6\n{expect_w} {expect_h}\n255\n");
  let hb=hdr.as_bytes();
  if !b.starts_with(hb){
   return Err(format!("expected canonical P6 header {hdr:?}, got {:?}",String::from_utf8_lossy(&b[..b.len().min(32)])));
  }
  let need=expect_w.checked_mul(expect_h).and_then(|n|n.checked_mul(3)).ok_or_else(||"photo dimensions overflow".to_string())?;
  let got=b.len()-hb.len();
  if got!=need{
   return Err(format!("expected exact RGB24 payload of {need} bytes, got {got} bytes"));
  }
  Ok(RgbTex{w:expect_w,h:expect_h,d:b[hb.len()..].to_vec()})
 }
 pub fn load_photo(path:&str)->Result<RgbTex,String>{
  let b=std::fs::read(path).map_err(|e|format!("photo texture {path}: {e}"))?;
  Self::parse_canonical_p6(&b,PHOTO_W,PHOTO_H).map_err(|e|format!("invalid photo texture {path}: {e}"))
 }
 pub fn s(&self,u:f32,w:f32)->V{
  if self.w==0||self.h==0||!(0. ..1.).contains(&u)||!(0. ..1.).contains(&w){return v(0.,0.,0.)}
  let x=(u*self.w as f32-0.5).clamp(0.,(self.w-1)as f32);
  let y=(w*self.h as f32-0.5).clamp(0.,(self.h-1)as f32);
  let(i,j)=(x as usize,y as usize);
  let k=(j*self.w+i)*3;
  v(self.d[k]as f32/255.,self.d[k+1]as f32/255.,self.d[k+2]as f32/255.)
 }
}
pub struct Assets{pub naale:Tex,pub baa:Tex,pub nillu:Tex,pub smear:Tex,pub figure:Tex,pub kal:Tex,pub aao:Tex,pub ruk:Tex,pub phone:Tex,pub lnaale:Tex,pub lbaa:Tex,pub tere:Tex,pub photo_rgb:RgbTex}
impl Assets{pub fn load(d:&str)->Assets{let l=|n|Tex::load(d,n);let photo_path=format!("{d}/{PHOTO_PPM_NAME}");Assets{naale:l("naale"),baa:l("baa"),nillu:l("nillu"),smear:l("smear"),figure:l("figure"),kal:l("lbl_kal"),aao:l("lbl_aao"),ruk:l("lbl_ruk"),phone:l("phone"),lnaale:l("lbl_naale"),lbaa:l("lbl_baa"),tere:l("tere"),photo_rgb:RgbTex::load_photo(&photo_path).unwrap_or_else(|e|panic!("{e}"))}}}
pub struct Mat{pub a:V,pub ro:f32,pub sp:f32,pub e:V,pub sss:f32,pub refl:f32}
const CHALK_C:V=v(0.80,0.77,0.70);const AMBER:V=v(1.0,0.50,0.13);
fn march(st:&St,o:V,d:V,tmax:f32,her:bool,steps:i32)->(f32,u8,i16){let mut t=0.01;let mut m=(0u8,-1i16);let mut best=(1e9f32,0f32,0u8,-1i16);for _ in 0..steps{let r=map(st,o+d*t,her);m=(r.1,r.2);let eps=0.00045+0.0006*t;if r.0<eps{return(t,m.0,m.1)}if r.0/t<best.0{best=(r.0/t,t,r.1,r.2)}t+=r.0*0.93;if t>tmax{return(1e9,0,-1)}}let _=m;if best.0<0.004{(best.1,best.2,best.3)}else{(t,m.0,m.1)}}
fn shadow(st:&St,o:V,d:V,tmax:f32,k:f32,her:bool)->f32{let mut t=0.012;let mut r=1f32;for _ in 0..if k>100.{90}else{34}{let h=map(st,o+d*t,her).0;r=r.min(0.5+0.5*k*h/t);if r<0.005{return 0.}t+=h.clamp(0.008,0.35);if t>tmax{break}}let r=r.max(0.);let r=sat(r);r*r*(3.-2.*r)}
fn scratch(st:&St,p:V)->f32{if p.0> -2.44||p.0< -4.05||p.1.abs()>0.05{return 0.}let n=if st.scratch>1.5{16}else{3};let mut m=0f32;for i in 0..n{let h=|k|hash(i,k,77);let z0=mix(-0.55,0.55,if n==3{[0.5,0.22,0.8][i as usize]}else{h(1)});let x0=-2.50-h(2)*if n==3{0.08}else{0.5};let len=0.7+0.75*h(3);let s=(x0-p.0)/len;if s<0.||s>1.{continue}for k in -1..3{let zz=z0+k as f32*0.026*(1.+0.35*s)+0.010*(s*4.+h(4)*9.).sin()+0.006*noise(v(p.0*30.,k as f32,i as f32*5.))+(h(5)-0.5)*0.35*s;let w=0.0095*(1.-s).powf(0.7)*(0.45+0.9*hash(i,k,3))*(0.45+1.0*noise(v(p.0*22.,k as f32*3.,i as f32)));m=m.max(ss(w,w*0.3,(p.2-zz).abs()))}}m}
fn stone(p:V)->(f32,f32){let r=(p.0/0.62).floor();let q=v(p.0/0.62-r,0.,p.2/0.78+hash(r as i32,3,1));let c=q.2.floor();let e=(q.0.min(1.-q.0)*0.62).min((q.2-c).min(1.-q.2+c)*0.78);(ss(0.002,0.010,e+0.004*(noise(p*40.)-0.5)),hash(r as i32,c as i32,9))}
fn wetness(st:&St,p:V)->f32{if st.wet<=0.||p.1>0.02{return 0.}let w=if p.0> -2.3{st.wet*ss(0.10,-0.10,p.0-st.wet_x-0.5*(fbm(v(p.0*2.4,3.,p.2*2.4),3)-0.5)-(-(p.2*p.2)*0.5))}else{0.};w}
fn height(st:&St,p:V,m:u8,g:i16)->f32{match m{STONE=>{let(e,_)=stone(p);let w=wetness(st,p);(e*0.0035+0.0030*fbm(p*14.,3))*(1.-0.85*w)-0.006*scratch(st,p)}DOOR=>{let q=v(p.0*20.,p.1*5.,p.2*70.);0.0016*fbm(q,3)+0.0008*noise(v(p.0*30.,p.1*16.,p.2*240.))}PLASTER=>0.006*fbm(p*6.,4)+0.0009*noise(p*90.),CHAIR|BEAM=>0.0012*fbm(v(p.0*40.,p.1*8.,p.2*40.),3),SHIRT_A|SHIRT_D|SHIRT_WRITE|PANTS|LUNGI|INDIGO|CURTAIN|MAT|SALWAR|FROCK|RIBBON|COLLAR|STRIP=>{let q=p-gc(st,g);0.0040*fbm(q*22.,3)+0.0004*noise(q*420.)}
 SK_A|SK_D=>{let q=lp(st,p,g);0.00055*noise(q*420.)+if m==SK_D{0.0006*fbm(q*95.,2)}else{0.0004*noise(q*120.)}}SK_G=>{let q=lp(st,p,g);0.00018*noise(q*420.)}SK_N=>{let q=lp(st,p,g);0.0006*fbm(q*65.,3)+0.00042*noise(q*640.)}HAIR_B|HAIR_W|HAIR_N=>{let q=lp(st,p,g);0.0012*noise(v(q.0*870.,q.1*55.,q.2*790.))}MUD=>0.02*fbm(p*5.,3),IRON|LMETAL=>0.0006*noise(p*150.),_=>0.}}
fn gc(st:&St,g:i16)->V{if g>=0&&g<1000{st.groups[g as usize].c}else{v(0.,0.,0.)}}
fn lp(st:&St,p:V,g:i16)->V{if g>=1000{head_local(&st.heads[g as usize-1000],p)}else{p-gc(st,g)}}
fn material(st:&St,ax:&Assets,p:V,n:V,m:u8,g:i16)->Mat{let z=v(0.,0.,0.);let mut r=Mat{a:v(0.2,0.2,0.2),ro:0.7,sp:0.04,e:z,sss:0.,refl:0.};match m{
 SK_BAR|BAR_KURTA|BAR_DHOTI|BAR_SASH|HAIR_YD=>return crate::ep3_baraati::material_baraati(st,p,n,m,g),
 TILE_ROOF|FLOOD_WATER|LANE_FLAME|WOOD_PILLAR=>return crate::ep3_village::material_village(st,p,n,m,g),
 CARD_PAPER|CARD_GOLD|RED_THREAD|PHOTO_FRAME|PHOTO_IMG|CALL_UI=>return crate::ep3_props::material_props(st,ax,p,n,m,g),
 PLASTER=>{let f=fbm(p*1.3,4);let f2=fbm(p*5.+v(9.,2.,4.),4);let mut a=mixv(v(0.40,0.33,0.235),v(0.23,0.18,0.125),ss(0.35,0.7,f));a=a*mix(0.62,1.08,f2);let damp=ss(0.75,0.05,p.1+0.6*(f-0.5));a=mixv(a,v(0.075,0.066,0.052),damp*0.75);let ck=(fbm(p*2.2+v(4.,4.,1.),4)-0.5).abs();a=a*mix(0.45,1.,ss(0.0,0.010,ck));if p.0< -2.4&&st.house2>0.{a=mixv(a,v(0.20,0.21,0.24)*mix(0.5,1.1,f2),st.house2)}r.a=a;r.ro=0.9;r.sp=0.02;}
 STONE=>{let(e,h)=stone(p);let f=fbm(p*7.,4);let a=mixv(v(0.115,0.105,0.092),v(0.055,0.052,0.050),f)*mix(0.7,1.25,h)*mix(0.35,1.,e);let w=wetness(st,p);let sc=scratch(st,p);let a=mixv(a,v(0.19,0.175,0.155),sc*0.75);r.a=a*mix(1.,0.45,w);r.ro=mix(mix(0.62,0.42,ss(0.4,0.7,f)),0.07,w);r.sp=mix(0.035,0.05,w);r.refl=w*mix(0.55,1.,ss(0.3,0.6,f));
  if (st.fword>0.||st.fig)&&(p.0-st.fw_c.0)> -0.25&&(p.0-st.fw_c.0)<0.32&&(p.2-st.fw_c.2).abs()<0.34{let is_aao=st.t>=1014./24.&&st.t<1116./24.;let u=0.5-(p.2-st.fw_c.2)/0.60;let w2=0.5+(p.0-st.fw_c.0)/0.30;let wtx=if is_aao{&ax.baa}else{&ax.nillu};let mut k=if st.fig{ax.figure.s(0.5-(p.2-st.fw_c.2)/0.44,0.5+(p.0-st.fw_c.0)/0.44)}else{wtx.s(u,w2)*ss(0.,0.03,st.fword-u)};if st.fwipe>0.{let ed=st.fwipe+0.05*(noise(v(w2*14.,2.,0.))-0.5);let q=ss(0.,0.02,ed-u);let sm=ax.smear.s(sat(u)*0.94+0.03,w2);k=k*(1.-q*0.93)+q*sm*0.62}r.a=mixv(r.a,CHALK_C,sat(k*1.15));r.refl*=1.-k;if !st.fig{let ltx=if is_aao{&ax.aao}else{&ax.ruk};let l=ltx.s(0.5-(p.2-st.fw_c.2)/0.30,0.5+(p.0-st.fw_c.0-0.215)/0.1125)*st.flbl;r.e=AMBER*(l*0.9);r.a=r.a*(1.-l)}}}
 DOOR=>{let i=if p.2<0.{0}else{1};let q=leaf(st,p,i);let gr=fbm(v(q.0*8.,q.1*2.2+(i as f32)*9.,q.2*42.),4);let fine=noise(v(3.,q.1*14.,q.2*260.));let mut a=mixv(v(0.185,0.098,0.050),v(0.052,0.026,0.015),ss(0.3,0.72,gr))*mix(0.72,1.12,fine);a=a*mix(1.,0.42,ss(0.35,0.0,q.1)*fbm(q*6.,3)*1.5);
  if st.win&&p.2>1.20{
   a=v(0.035,0.075,0.105)*mix(0.72,1.08,fine)*0.82;
  }else if st.house2>0.&&p.0< -2.3{let w=ss(0.62,0.72,fbm(v(q.0*7.,q.1*4.,q.2*16.),4)+0.25*ss(0.5,0.,q.1));a=mixv(a,v(0.035,0.075,0.105)*mix(0.7,1.1,fine),st.house2*(1.-w)*0.93)}
  if q.0< -0.015&&n.dot(v(-1.,0.,0.)).abs()>0.2||st.door[i]>0.2&&q.0< -0.015{let s=if i==0{-1.}else{1.};let u=0.5+(q.2-s*0.312)/0.44;let w2=0.5-(q.1-WORD_Y)/0.44;let tx=if i==0{&ax.naale}else{&ax.baa};let mut k=tx.s(u,w2)*ss(0.,0.04,st.draw[i]*1.05-u);if i==0&&st.wipe>0.{let ed=st.wipe*1.15+0.07*(noise(v(w2*12.,5.,1.))-0.5);let q2=ss(0.,0.03,ed-u);k=k*(1.-q2*0.86)+q2*ax.smear.s(u,w2)*0.80}a=mixv(a,CHALK_C,sat(k*1.2));
   if i==1&&st.tere>0.{let tu=0.5+(q.2-0.312)/0.36;let tw=0.5-(q.1-1.08)/0.36;let tk=ax.tere.s(tu,tw)*ss(0.,0.04,st.tere*1.05-tu);a=mixv(a,CHALK_C,sat(tk*1.2));}
   let l=(if st.lbl_dir>1.5{if i==0{&ax.lnaale}else{&ax.lbaa}}else if i==0{&ax.kal}else{&ax.aao}).s(0.5+(q.2-s*0.312)/0.36,0.5-(q.1-WORD_Y+0.315)/0.135)*st.lbl[i];r.e=AMBER*(l*0.85);a=a*(1.-l);}
  if p.1<0.03&&q.0.abs()<0.2&&p.0> -2.33{let s=sat(0.5-p.2/1.2);let k=ss(0.0,0.12,(s-st.under).max(0.)+if st.under>=1.{1.}else{0.});r.e=v(0.10,0.17,0.26)*((if st.under<0.99{0.8}else{0.30})*k*ss(0.03,0.0,st.door[0].abs()))}
  r.a=a;r.ro=0.58;r.sp=0.035;}
 IRON|LMETAL=>{let f=fbm(p*30.,3);r.a=mixv(v(0.055,0.055,0.058),v(0.12,0.048,0.018),ss(0.42,0.7,f));r.ro=mix(0.33,0.75,ss(0.4,0.7,f));r.sp=0.35;}
 BRASS=>{let f=fbm(p*40.,3);r.a=v(0.72,0.50,0.16)*mix(0.75,1.1,f);r.ro=mix(0.20,0.34,f);r.sp=0.65;}
 CHAIR|BEAM=>{if st.pillar_dark&&m==BEAM&&p.0< -3.7&&p.0> -4.2&&p.2>1.25&&p.2<1.65&&p.1<2.55{r.a=v(0.004,0.003,0.003);r.ro=0.92;r.sp=0.005;}else{let f=fbm(v(p.0*30.,p.1*4.,p.2*30.),3);r.a=mixv(v(0.115,0.052,0.024),v(0.032,0.015,0.009),f);r.ro=0.42;r.sp=0.05;}}
 SK_A|SK_D|SK_N|SK_G|LIP=>{let q=lp(st,p,g);let f=fbm(q*55.,3);let who=if g>=1000{st.heads[g as usize-1000].who}else if m==SK_A{Who::Aarav}else if m==SK_D{Who::Dada}else if m==SK_G{Who::Girl}else{Who::Naale};match who{Who::Aarav=>{r.a=v(0.44,0.245,0.145)*mix(0.86,1.1,f);r.ro=0.45;r.sss=1.}Who::Girl=>{r.a=v(0.445,0.318,0.225)*mix(0.90,1.08,f);r.ro=0.50;r.sss=1.0}Who::Dada=>{r.a=v(0.30,0.172,0.108)*mix(0.72,1.15,f);r.ro=0.5;r.sss=0.9}_=>{let ve=(fbm(v(q.0*24.,q.1*9.,q.2*24.),3)-0.5).abs();r.a=mixv(v(0.235,0.235,0.222),v(0.110,0.118,0.122),f)*mix(0.80,1.,ss(0.,0.018,ve));r.ro=0.62;r.sp=0.012;r.sss=0.25}}
  if g>=1000{let a=v(q.0.abs(),q.1,q.2);let eyc=if who==Who::Girl{v(0.033,0.021,0.090)}else{v(0.0315,0.004,0.088)};let sock=ss(0.030,0.012,(a-eyc).len());if who==Who::Naale{r.a=r.a*mix(1.,0.25,sock);let kk=ss(0.0135,0.0085,v(q.0,q.1-0.046,0.).len()+0.003*(noise(q*400.)-0.5))*ss(0.04,0.07,q.2);let sm=ss(0.006,0.002,(q.0-0.002-0.004*(q.1*90.).sin()).abs())*ss(-0.004,0.010,q.1)*ss(0.050,0.030,q.1)*ss(0.04,0.07,q.2);r.a=mixv(r.a,v(0.30,0.012,0.012),sat(kk*0.95+sm*0.6));let kj=ss(0.0075,0.002,(a.0-0.0315-0.003*(q.1*120.).sin()).abs())*ss(-0.060,-0.012,q.1)*ss(0.004,-0.006,q.1)*ss(0.03,0.05,q.2);r.a=mixv(r.a,v(0.018,0.018,0.020),kj*0.75*noise(v(q.0*300.,q.1*60.,1.)));}else if who==Who::Girl{let warm=ss(0.032,0.0,(a-v(0.038,-0.016,0.072)).len());r.a=v(r.a.0*(1.+0.14*warm),r.a.1*(1.-0.06*warm),r.a.2*(1.-0.08*warm));}else{r.a=mixv(r.a,v(r.a.0*0.62,r.a.1*0.45,r.a.2*0.48),sock*0.7);let warm=ss(0.03,0.0,(a-v(0.,-0.022,0.108)).len())+ss(0.03,0.,(a-v(0.045,-0.018,0.07)).len())*0.6;r.a=v(r.a.0*(1.+0.12*warm),r.a.1*(1.-0.12*warm),r.a.2*(1.-0.1*warm));if who==Who::Aarav{let sh=ss(-0.028,-0.05,q.1)*ss(0.02,0.05,q.2)*noise(q*900.);r.a=r.a*(1.-0.42*sh)}}
   if m==LIP{r.a=mixv(r.a,if who==Who::Aarav{v(0.30,0.105,0.075)}else if who==Who::Girl{v(0.405,0.247,0.196)}else{v(0.17,0.065,0.045)},0.75);r.ro=if who==Who::Girl{0.54}else{0.33}}if who==Who::Naale&&st.ep3_stitch>0.01{let sk=crate::ep3_baraati::stitch_overlay(st,p);if sk>0.001{r.a=mixv(r.a,v(0.012,0.010,0.010),sk);r.ro=mix(r.ro,0.82,sk);r.sss*=1.-sk;}}}}
 EYE=>{let h=&st.heads[(g as usize).saturating_sub(1000).min(st.heads.len()-1)];let q=head_local(h,p);let s=q.0.signum();let ec=if h.who==Who::Girl{v(0.033*s,0.021,0.070)}else{v(0.0315*s,0.0065,0.0715)};let e=(q-ec).norm();let c=e.dot(h.gaze.norm());let an=c.clamp(-1.,1.).acos();
  if h.who==Who::Naale{let ir=ss(0.95,0.75,an);r.a=mixv(v(0.05,0.045,0.04),v(0.10,0.055,0.012),ir);let pu=ss(0.20,0.14,an);let ring=ss(0.62,0.25,an);r.e=mixv(v(0.10,0.045,0.008),v(1.7,0.80,0.16),ring)*(1.-pu*0.97)*0.8*st.eye_glow;r.ro=0.05;r.sp=0.05}
  else if h.who==Who::Girl{let ir=ss(0.60,0.52,an);let lim=ss(0.44,0.55,an)*ir;let pu=ss(0.26,0.20,an);let stx=0.65+0.7*noise(v(an*9.,(e.1-h.gaze.1).atan2(e.0-h.gaze.0)*9.,1.));let mut a=mixv(v(0.51,0.50,0.49),v(0.09,0.038,0.014)*stx,ir);a=a*(1.-0.65*lim);a=a*(1.-0.97*pu);r.a=a;r.ro=0.030;r.sp=0.07;let cl=ss(0.14,0.03,(e-(h.gaze.norm()+v(-0.24,0.28,0.0)).norm()).len());r.e=v(1.6,1.45,1.25)*(cl*0.95);}
  else{let ir=ss(0.50,0.44,an);let lim=ss(0.36,0.46,an)*ir;let pu=ss(0.24,0.19,an);let stx=0.6+0.8*noise(v(an*9.,(e.1-h.gaze.1).atan2(e.0-h.gaze.0)*9.,1.));let mut a=mixv(v(0.62,0.55,0.48),v(0.125,0.055,0.020)*stx,ir);a=a*(1.-0.7*lim);a=a*(1.-0.97*pu);r.a=a*0.9;r.ro=0.045;r.sp=0.045;
   if h.who==Who::Dada&&st.dada_amber>0.{let ir2=ss(0.95,0.75,an);let ring=ss(0.62,0.25,an);let amb_c=mixv(v(0.05,0.045,0.04),v(0.10,0.055,0.012),ir2);r.a=mixv(r.a,amb_c,st.dada_amber);r.e=mixv(v(0.10,0.045,0.008),v(1.7,0.80,0.16),ring)*(1.-pu*0.97)*0.8*st.dada_amber;}}}
 SHIRT_A=>{r.a=v(0.155,0.162,0.185);r.ro=0.95;r.sp=0.015}PANTS=>{r.a=v(0.018,0.030,0.052);r.ro=0.9;r.sp=0.02}
 SALWAR=>{r.a=v(0.16,0.030,0.035);r.ro=0.85;r.sp=0.02}
 FROCK=>{let q=p-gc(st,g);let wv=0.92+0.16*fbm(q*35.,3);r.a=v(0.56,0.30,0.035)*wv;r.ro=0.86;r.sp=0.02;r.sss=0.18}
 COLLAR=>{r.a=v(0.62,0.55,0.42);r.ro=0.88;r.sp=0.02}
 RIBBON=>{r.a=v(0.42,0.028,0.022);r.ro=0.58;r.sp=0.04;r.sss=0.1}
 STRIP=>{r.a=v(0.200,0.016,0.012);r.ro=0.72;r.sp=0.025;r.sss=0.12}
 SHIRT_D|SHIRT_WRITE=>{r.a=v(0.30,0.26,0.19);r.ro=0.92;r.sp=0.015;r.sss=0.2}LUNGI=>{let q=p-gc(st,g);let l=|x:f32|{let k=(x/0.075-(x/0.075).floor())*1.;ss(0.42,0.46,k)*ss(0.94,0.90,k)};let k=l(q.1+q.0*0.4)*0.5+l(q.2+0.3*q.0)*0.5;r.a=mixv(v(0.185,0.085,0.038),v(0.045,0.018,0.012),k);r.ro=0.93;r.sp=0.015}
 INDIGO=>{let q=p-gc(st,g);let f=fbm(q*9.,3);let f2=fbm(q*4.,3);r.a=mixv(v(0.300,0.026,0.022),v(0.090,0.011,0.012),f);r.a=mixv(r.a,v(0.048,0.026,0.020),ss(0.50,0.70,f2)*0.55);r.ro=0.72;r.sp=0.02;r.sss=0.18}
 HAIR_N=>{let q=lp(st,p,g);r.a=v(0.016,0.015,0.017)*mix(0.45,1.65,noise(v(q.0*820.,q.1*38.,q.2*750.)));r.ro=0.48;r.sp=0.03}ZARI=>{r.a=v(0.42,0.27,0.08)*mix(0.45,1.,noise(p*260.));r.ro=0.35;r.sp=0.30}BANGLE=>{r.a=v(0.16,0.012,0.014);r.ro=0.12;r.sp=0.06}
 HAIR_B=>{r.a=v(0.014,0.011,0.009);r.ro=0.72;r.sp=0.015}HAIR_W=>{let q=lp(st,p,g);r.a=v(0.62,0.58,0.52)*mix(0.55,1.1,noise(v(q.0*780.,q.1*56.,q.2*640.)));r.ro=0.7;r.sp=0.03;r.sss=0.4}
 MAT=>{let k=((p.0*160.).sin()*(p.2*42.).sin()).abs();let b=ss(0.02,0.03,((p.2-0.97).abs()-0.47).abs());r.a=mixv(v(0.20,0.035,0.022),v(0.26,0.19,0.09),0.6*b)*mix(0.6,1.,k);r.ro=0.95}
 MUD=>{r.a=v(0.028,0.024,0.020);r.ro=0.18;r.sp=0.04;}CURTAIN=>{r.a=v(0.10,0.055,0.05);r.ro=0.95;r.sss=0.3}
 PHONE=>{r.a=v(0.012,0.012,0.014);r.ro=0.2;r.sp=0.05}SCREEN=>{if let Some((o,pn,u))=st.phone{let q=p-o;let rr=u.cross(pn);let x=0.5+q.dot(rr)/0.067;let y=0.5-q.dot(u)/0.145;let i=(st.screen.floor()).clamp(0.,3.);let k=if st.screen<0.{0.}else{ax.phone.s((i+x.clamp(0.002,0.998))/4.,y)};let gl=v(0.62,0.80,1.0);r.a=v(0.01,0.01,0.01);r.e=gl*(k*k*2.2);if st.screen>=0.{r.e+=gl*0.02}r.ro=0.08}}
 FLAME=>{r.a=z;let h=if g==-5{let o=st.olamp.unwrap_or(z);sat((p.1-o.1-0.028)/0.036)}else{let q=p-st.lantern.unwrap_or(z);sat((q.1-0.09)/0.07)};r.e=mixv(v(9.,4.6,1.2),v(8.,2.4,0.35),h)*st.lit}
 NAIL=>{let her=g>=0&&(g as usize)<st.groups.len()&&st.groups[g as usize].her;let dada=g>0&&st.groups[g as usize-1].mat==SK_D;let drowned=g==-35;r.a=if her||drowned{v(0.030,0.026,0.022)}else if dada{v(0.42,0.27,0.18)}else{v(0.55,0.32,0.22)};r.ro=0.22;r.sp=0.05;r.sss=if (her&&st.hem.is_some())||drowned{0.}else{0.5}}
 CLOCK=>{let q=v(p.0+0.55,p.1-1.95,0.);let rr=q.len();let an=q.0.atan2(q.1);let hand=|a:f32,l:f32,w:f32|{let d=v(a.sin(),a.cos(),0.);let t=q.dot(d);if t> -0.012&&t<l&&(q-d*t).len()<w{1f32}else{0.}};let tk=an/(std::f32::consts::TAU/12.);let k=hand(1.05,0.062,0.0045).max(hand(-0.25,0.095,0.003)).max(hand(st.clock*std::f32::consts::TAU/60.,0.105,0.0015)).max(if (tk-tk.round()).abs()*rr<0.012&&rr>0.105&&rr<0.122{1.}else{0.});r.a=mixv(v(0.42,0.37,0.28),v(0.02,0.015,0.01),k);r.ro=0.3}
 DROP=>{r.a=v(0.02,0.025,0.03);r.ro=0.03;r.sp=0.08;r.refl=0.8;r.e=v(0.02,0.035,0.05)}
 CHALK=>{r.a=CHALK_C}_=>{}}
 if (m==SK_D||m==NAIL)&&st.wet>=0.{for h in st.parts.iter().filter(|h|h.r<0.){let d=(p-h.p).len();let k=ss(-h.r,-h.r*0.35,d+0.008*(noise(p*160.)-0.5));r.a=mixv(r.a,CHALK_C*0.9,k*0.85);r.ro=mix(r.ro,0.95,k)}}
 if st.her_hand_chalk>0.&&(m==SK_N||m==NAIL&&st.hem.is_none()){if let Some((wp,wf))=st.her_rhand{let dp=(p-wp).dot(wf);let dist_r=(p-(wp+wf*0.12)).len();if dist_r<0.22&&dp> -0.02{let thresh=mix(0.29,-0.01,st.her_hand_chalk);let k=ss(thresh-0.025,thresh+0.025,dp+0.012*(noise(p*140.)-0.5));if k>0.{let gr=mix(0.75,1.08,noise(p*220.));r.a=mixv(r.a,CHALK_C*gr,k*0.95);r.ro=mix(r.ro,0.96,k);r.sp*=1.-k;r.sss*=1.-k;}}}}
 if st.chalk_her>0.&&(m==SK_N||m==INDIGO||m==NAIL||m==EYE||m==LIP||m==HAIR_N||m==ZARI||m==BANGLE)&&(g>=1000&&st.heads[g as usize-1000].who==Who::Naale||g>=0&&g<1000&&st.groups[g as usize].her){let d=(p-st.chalk_o).len()+0.10*(fbm(p*9.,3)-0.5);let k=ss(0.,0.12,st.chalk_her-d);let gr=mix(0.62,1.05,noise(v(p.0*200.,p.1*200.,p.2*200.)));r.a=mixv(r.a,CHALK_C*gr,k);r.ro=mix(r.ro,1.,k);r.sp*=1.-k;r.sss*=1.-k;r.e=r.e*(1.-0.9*k)+v(0.55,0.5,0.42)*(0.9*ss(0.10,0.0,(st.chalk_her-d-0.03).abs())*if st.chalk_her<2.7{0.35}else{0.}+0.035*k)}
 r}
fn direct(st:&St,p:V,n:V,rd:V,mt:&Mat,her:bool)->V{let mut o=v(0.,0.,0.);let vd=-rd;for l in &st.lights{let ld=l.p-p;let dist=ld.len();let ld=ld*(1./dist);let nl=n.dot(ld);if nl< -0.4&&mt.sss<=0.{continue}let mut at=1./(dist*dist+0.02);if l.co> -1.{let c=(-ld).dot(l.dir.norm());at*=ss(l.co,l.ci,c)}if at*l.c.0.max(l.c.2)<0.0012{continue}
  let wr=if mt.sss>0.{v(sat((nl+0.30*mt.sss)/(1.+0.30*mt.sss)),sat((nl+0.16*mt.sss)/(1.+0.16*mt.sss)),sat((nl+0.10*mt.sss)/(1.+0.10*mt.sss)))}else{let x=sat(nl);v(x,x,x)};if wr.0<=0.{continue}
  let sh=shadow(st,p+n*0.004,ld,dist-l.skip,l.soft,her);if sh<=0.{continue}
  let h=(ld+vd).norm();let nh=sat(n.dot(h));let nv=sat(n.dot(vd)).max(0.02);let a=(mt.ro*mt.ro).max(0.004);let a2=a*a;let dn=nh*nh*(a2-1.)+1.;let ndf=a2/(3.1416*dn*dn);let kk=(mt.ro+1.).powi(2)/8.;let nlc=sat(nl);let gg=1./((nlc*(1.-kk)+kk)*(nv*(1.-kk)+kk)*4.);let fr=mt.sp+(1.-mt.sp)*(1.-sat(h.dot(vd))).powi(5);let sp=(ndf*gg*fr*nlc).min(24.);
  o+=l.c*(mt.a*wr+v(sp,sp,sp)*3.1416)*(at*sh);}
 o}
fn normal(st:&St,p:V,m:u8,g:i16,her:bool,t:f32)->V{let e=0.0006+0.00035*t;let mut n=v(0.,0.,0.);for k in[v(1.,-1.,-1.),v(-1.,-1.,1.),v(-1.,1.,-1.),v(1.,1.,1.)]{n+=k*map(st,p+k*e,her).0}let n=n.norm();
 let h0=height(st,p,m,g);let q=0.0009+0.0004*t;let gr=v(height(st,p+v(q,0.,0.),m,g)-h0,height(st,p+v(0.,q,0.),m,g)-h0,height(st,p+v(0.,0.,q),m,g)-h0)*(1./q);(n-(gr-n*gr.dot(n))*0.75).norm()}
fn ao(st:&St,p:V,n:V,her:bool)->f32{let mut o=0.;let mut w=1.;for i in 1..5{let h=0.018*(i*i)as f32;o+=(h-map(st,p+n*h,her).0).max(0.)*w/h*0.42;w*=0.68}sat(1.-o)}
fn sky(d:V)->V{mixv(v(0.0035,0.0055,0.0085),v(0.010,0.016,0.026),ss(0.5,-0.05,d.1.abs()))}
fn shade(st:&St,ax:&Assets,o:V,d:V,her:bool,depth:i32)->(V,f32,u32){let tmax=if st.ep3_village.enabled{42.}else{16.};let(t,m,g)=march(st,o,d,tmax,her,if depth==0{if st.ep3_village.enabled{200}else{150}}else{60});let hit=t<100.;let mut col;let id;
 if !hit{col=sky(d);id=9999}else{let p=o+d*t;let n=normal(st,p,m,g,her,t);let mt=material(st,ax,p,n,m,g);let a=ao(st,p,n,her);let hemi=mixv(v(0.55,0.5,0.48),v(1.,1.,1.1),0.5+0.5*n.1);col=direct(st,p,n,d,&mt,her)+mt.a*st.amb*hemi*a+mt.e;
  if m==HAIR_B||m==HAIR_W||mt.sss>0.{}
  if mt.refl>0.02&&depth==0{let r=d-n*(2.*d.dot(n));let f=0.04+0.96*(1.-sat(-d.dot(n))).powi(5);let c=shade(st,ax,p+n*0.006,r,her,1).0;col+=c*(f*mt.refl*1.3)}else if depth==0&&mt.ro<0.3{let f=0.03+0.5*(1.-sat(-d.dot(n))).powi(5);col+=st.amb*(f*2.)}
  id=m as u32+((g as i32+5)as u32)*64;}
 let te=t.min(if st.ep3_village.enabled{38.}else{14.});
 // the crack between the leaves
 if d.0< -0.05&&o.0> -2.2{let tt=(DOOR_X-o.0)/d.0;if tt<te&&tt>0.{let p=o+d*tt;if p.2.abs()<0.017&&p.1<1.98&&p.1>0.&&st.door[0]<0.02{let b=st.breath;let k=1.-b*ss(1.28,1.42,p.1)*ss(1.99,1.9,p.1);col+=v(0.075,0.125,0.19)*(k*0.9*(0.75+0.25*(p.1*9.+st.t).sin()))}}}
 // window glass plane at x=-2.30 (non-solid: faint 4% Fresnel tint + chalk win_word)
 if st.win&&d.0.abs()>1e-4{let tt=(-2.30-o.0)/d.0;if tt>0.01&&tt<te{let p=o+d*tt;if p.2>=1.30&&p.2<=1.80&&p.1>=1.00&&p.1<=1.65{
  let fres=0.04+0.96*(1.-d.0.abs().clamp(0.,1.)).powi(5);
  let gtint=mixv(v(0.05,0.08,0.12),v(0.16,0.22,0.28),0.5);
  col=col*(1.-fres*0.18)+gtint*fres;
  if st.win_word>0.{
   let un=0.5-(p.2-1.665)/0.20;let ub=0.5-(p.2-1.435)/0.20;let ww=0.5-(p.1-1.36)/0.20;
   let s_all=sat((1.80-p.2)/0.50);
   let rev=ss(0.,0.04,st.win_word*1.05-s_all);
   let k=(ax.naale.s(un,ww).max(ax.baa.s(ub,ww)))*rev;
   if k>0.002{
    let mut li=st.amb*2.0;
    for l in &st.lights{let ld=l.p-p;let dist2=ld.dot(ld)+0.30;let at=1./dist2;let mut cone=1.;if l.co> -1.{cone=ss(l.co,l.ci,(-ld.norm()).dot(l.dir.norm()))}li+=l.c*(at*cone*0.85);}
    let ck=sat(k*1.10);
    col=mixv(col,CHALK_C*li,ck*0.88)+CHALK_C*li*(ck*0.10);
   }
  }
 }}}
 // rain sheets beyond the porch
 if st.rain>0.{for i in 0..4{let x=-4.35-0.75*i as f32;if d.0.abs()<0.03{continue}let tt=(x-o.0)/d.0;if tt<=0.05||tt>te{continue}let p=o+d*tt;if p.1>6.||p.1< -0.25{continue}let c=(p.2*(70.-9.*i as f32)).floor();let h=hash(c as i32,i,5);let y=p.1*0.9+st.rain_t*(7.5+3.*h)+h*31.;let sg=y.floor();let fy=y-sg;let on=hash(c as i32,i,sg as i32);if on>0.52{continue}let k0=ss(0.4,1.6,tt);let cx=(p.2*(70.-9.*i as f32)-c-0.5).abs();let k=ss(0.30,0.02,cx)*ss(0.,0.25,fy)*ss(0.75,0.35,fy);let mut li=v(0.028,0.040,0.056);for l in &st.lights{let q=l.p-p;li+=l.c*(0.022/(q.dot(q)+0.6))}col+=li*(k*k0*st.rain*0.55);}}
 // light scattering in the air
 for l in &st.lights{if l.fog<=0.{continue}let q=o-l.p;let b=q.dot(d);let h=(q.dot(q)-b*b).max(0.0006).sqrt();let s=(((te+b)/h).atan()-(b/h).atan())/h;let mut k=l.fog*s;if l.co> -1.{let mut kk=0.;for i in 0..8{let p=o+d*(te.min(4.)*(i as f32+0.5)/8.);let w=p-l.p;kk+=ss(l.co,l.ci,w.norm().dot(l.dir.norm()))/8.*(0.6+0.8*noise(p*5.+v(0.,st.t*0.2,st.t*0.1)))}k*=kk}col+=l.c*k;}
 (col,te,id)}
/// Renders one frame to RGB8.
pub fn frame(st:&St,ax:&Assets,w:usize,h:usize)->Vec<u8>{if st.fade>=1.{return vec![0u8;w*h*3]}let f=(st.tgt-st.cam).norm();let r0=f.cross(v(0.,1.,0.)).norm();let u0=r0.cross(f);let(sn,cs)=(st.roll.to_radians()).sin_cos();let r=r0*cs+u0*sn;let u=u0*cs-r0*sn;let th=(st.fov.to_radians()*0.5).tan();let asp=w as f32/h as f32;
 let n=w*h;let mut buf=vec![(v(0.,0.,0.),0f32,0u32);n];let nt=std::thread::available_parallelism().map(|x|x.get()).unwrap_or(4);
 let ray=|x:f32,y:f32|{let sx=(x/w as f32*2.-1.)*th*asp;let sy=(1.-y/h as f32*2.)*th;(f+r*sx+u*sy).norm()};
 let hers=|x:f32,y:f32|{if st.her_wipe<=-0.5{return true}let e=st.her_wipe*w as f32+w as f32*0.05*(noise(v(y/h as f32*46.,1.,3.))-0.5);x>e};
 let next=AtomicUsize::new(0);let ptr=buf.as_mut_ptr()as usize;
 std::thread::scope(|s|{for _ in 0..nt{s.spawn(||loop{let y=next.fetch_add(1,Ordering::Relaxed);if y>=h{break}let row=unsafe{std::slice::from_raw_parts_mut((ptr as *mut(V,f32,u32)).add(y*w),w)};for x in 0..w{let(px,py)=(x as f32+0.5,y as f32+0.5);row[x]=shade(st,ax,st.cam,ray(px,py),hers(px,py),0);}});}});
 // extra samples only where edges alias
 let src=buf.clone();let next=AtomicUsize::new(1);let ptr=buf.as_mut_ptr()as usize;let tm=|c:V|{let l=(c.0+c.1+c.2)*0.6;l/(1.+l)};
 std::thread::scope(|s|{for _ in 0..nt{s.spawn(||loop{let y=next.fetch_add(1,Ordering::Relaxed);if y>=h-1{break}let row=unsafe{std::slice::from_raw_parts_mut((ptr as *mut(V,f32,u32)).add(y*w),w)};for x in 1..w-1{let c=&src[y*w+x];let l=tm(c.0);let mut e=false;for q in[y*w+x-1,y*w+x+1,(y-1)*w+x,(y+1)*w+x]{let o=&src[q];let dl=(tm(o.0)-l).abs();if (o.2!=c.2||(o.1-c.1).abs()>0.05*c.1)&&dl>0.012||dl>0.075{e=true;break}}
   if e{let mut a=c.0*(1./(1.+tm(c.0)*3.));let mut wt=1./(1.+tm(c.0)*3.);for(dx,dy)in[(0.17,0.25),(0.85,0.40),(0.42,0.88)]{let(px,py)=(x as f32+dx,y as f32+dy);let q=shade(st,ax,st.cam,ray(px,py),hers(px,py),0).0;let k=1./(1.+tm(q)*3.);a+=q*k;wt+=k}row[x].0=a*(1./wt);}}});}});
 let mut col:Vec<V>=buf.iter().map(|b|b.0).collect();
 // dust, embers, breath
 for q in &st.parts{if q.r<=0.{continue}let d=q.p-st.cam;let z=d.dot(f);if z<0.05{continue}let sx=(d.dot(r)/(z*th*asp)*0.5+0.5)*w as f32;let sy=(0.5-d.dot(u)/(z*th)*0.5)*h as f32;let coc=st.dof*(1./z-1./st.focus).abs()*h as f32*0.5;let r0=q.r/(z*th)*0.5*h as f32;let rr=(r0*r0+coc*coc).sqrt().max(0.7);let k=(r0*r0/(rr*rr)).min(1.);let re=(rr*2.2).ceil()as i32;for y in(sy as i32-re).max(0)..(sy as i32+re+1).min(h as i32){for x in(sx as i32-re).max(0)..(sx as i32+re+1).min(w as i32){let i=y as usize*w+x as usize;if buf[i].1<z-0.02{continue}let dd=((x as f32-sx).powi(2)+(y as f32-sy).powi(2))/(rr*rr);col[i]+=q.c*(k*(-dd*1.4).exp());}}}
 // depth of field
 if st.dof>0.{let mx=h as f32*0.016;let coc:Vec<f32>=buf.iter().map(|b|(st.dof*(1./b.1.max(0.05)-1./st.focus)*h as f32*0.5).clamp(-mx,mx)).collect();let src=col.clone();let next=AtomicUsize::new(0);let ptr=col.as_mut_ptr()as usize;
  std::thread::scope(|s|{for _ in 0..nt{s.spawn(||loop{let y=next.fetch_add(1,Ordering::Relaxed);if y>=h{break}let row=unsafe{std::slice::from_raw_parts_mut((ptr as *mut V).add(y*w),w)};for x in 0..w{let i=y*w+x;let c0=coc[i];let mut a=src[i];let mut wt=1.;let jr=hash(x as i32,y as i32,1)*6.28;for k in 1..40{let rr=mx*(k as f32/40.).sqrt();let an=k as f32*2.39996+jr;let(xx,yy)=(x as f32+rr*an.cos(),y as f32+rr*an.sin());if xx<0.||yy<0.||xx>=w as f32||yy>=h as f32{continue}let j=yy as usize*w+xx as usize;let mut cj=coc[j].abs();if coc[j]<c0{cj=cj.min(c0.abs().max(0.)*1.0+0.2)}let q=ss(rr-1.,rr+1.,cj);if q>0.{a+=src[j]*q;wt+=q}}row[x]=a*(1./wt);}});}});}
 // bloom at quarter size
 let(bw,bh)=(w/4,h/4);let mut b=vec![v(0.,0.,0.);bw*bh];for y in 0..bh{for x in 0..bw{let mut a=v(0.,0.,0.);for j in 0..4{for i in 0..4{let c=col[(y*4+j)*w+x*4+i];let l=c.0.max(c.1).max(c.2);a+=c*(ss(0.25,1.3,l)*(1./(1.+l*0.18)))}}b[y*bw+x]=a*(1./16.)}}
 let wide=blur(&blur(&b,bw,bh,bh as f32*0.030),bw,bh,bh as f32*0.030);let tight=blur(&b,bw,bh,bh as f32*0.008);
 let mut out=vec![0u8;n*3];let seed=(st.t*24.).round()as i32;let next=AtomicUsize::new(0);let ptr=out.as_mut_ptr()as usize;
 std::thread::scope(|s|{for _ in 0..nt{s.spawn(||loop{let y=next.fetch_add(1,Ordering::Relaxed);if y>=h{break}let row=unsafe{std::slice::from_raw_parts_mut((ptr as *mut u8).add(y*w*3),w*3)};for x in 0..w{let mut c=col[y*w+x];let(bx,by)=((x as f32/4.-0.5).max(0.),(y as f32/4.-0.5).max(0.));let sm=|b:&Vec<V>|{let(i,j)=((bx as usize).min(bw-2),(by as usize).min(bh-2));let(a,q)=(sat(bx-i as f32),sat(by-j as f32));mixv(mixv(b[j*bw+i],b[j*bw+i+1],a),mixv(b[(j+1)*bw+i],b[(j+1)*bw+i+1],a),q)};c+=sm(&wide)*0.20+sm(&tight)*0.16;
   let(nx,ny)=(x as f32/w as f32-0.5,y as f32/h as f32-0.5);c=c*(st.exposure*(1.-1.15*(nx*nx*0.9+ny*ny*0.75)));
   let ac=|x:f32|sat((x*(2.51*x+0.03))/(x*(2.43*x+0.59)+0.14));let mut c=v(ac(c.0*1.02),ac(c.1),ac(c.2*1.02));
   let l=c.0*0.3+c.1*0.59+c.2*0.11;let sh=1.-ss(0.,0.32,l);c=c+v(-0.006,0.002,0.010)*sh*ss(0.0,0.03,l+0.01);c=mixv(v(l,l,l),c,1.08);
   let g=|x:f32|sat(x).powf(1./2.2);let mut c=v(g(c.0),g(c.1),g(c.2));let l=(c.0+c.1+c.2)/3.;let gr=(hash(x as i32,y as i32,seed)+hash(x as i32,y as i32,seed+977)-1.)*(0.030*(1.-0.6*l));c=c+v(gr,gr,gr);
   if st.mono{let m=ss(0.18,0.42,(c.0+c.1+c.2)/3.);c=v(m,m,m)}if st.invert{let m=1.-ss(0.03,0.45,(c.0+c.1+c.2)/3.);c=v(m,m*0.95,m*0.86)}
   let k=1.-st.fade;for(i,q)in[c.0,c.1,c.2].iter().enumerate(){row[x*3+i]=(sat(*q*k)*255.+0.5)as u8}}});}});
 out}
fn blur(b:&[V],w:usize,h:usize,s:f32)->Vec<V>{let r=(s*2.).ceil()as i32;let k:Vec<f32>=(-r..=r).map(|i|(-(i*i)as f32/(2.*s*s)).exp()).collect();let sm:f32=k.iter().sum();let mut t=vec![v(0.,0.,0.);w*h];for y in 0..h{for x in 0..w{let mut a=v(0.,0.,0.);for i in -r..=r{a+=b[y*w+(x as i32+i).clamp(0,w as i32-1)as usize]*k[(i+r)as usize]}t[y*w+x]=a*(1./sm)}}let mut o=vec![v(0.,0.,0.);w*h];for y in 0..h{for x in 0..w{let mut a=v(0.,0.,0.);for i in -r..=r{a+=t[(y as i32+i).clamp(0,h as i32-1)as usize*w+x]*k[(i+r)as usize]}o[y*w+x]=a*(1./sm)}}o}
#[cfg(test)]
mod tests{
 use super::*;
 fn canonical_bytes(w:usize,h:usize,fill:u8)->Vec<u8>{
  let mut out=format!("P6\n{w} {h}\n255\n").into_bytes();
  out.resize(out.len()+w*h*3,fill);
  out
 }
 #[test]
 fn parse_canonical_p6_accepts_exact_frame_photo(){
  let b=canonical_bytes(PHOTO_W,PHOTO_H,123);
  let t=RgbTex::parse_canonical_p6(&b,PHOTO_W,PHOTO_H).expect("valid canonical P6");
  assert_eq!((t.w,t.h,t.d.len()),(PHOTO_W,PHOTO_H,PHOTO_W*PHOTO_H*3));
  assert_eq!(t.d[0],123);
 }
 #[test]
 fn parse_canonical_p6_rejects_corrupt_and_wrong_headers(){
  let mut bad_magic=canonical_bytes(PHOTO_W,PHOTO_H,0);
  bad_magic[1]=b'3';
  assert!(RgbTex::parse_canonical_p6(&bad_magic,PHOTO_W,PHOTO_H).is_err());
  let mut comment=format!("P6\n# meta\n{PHOTO_W} {PHOTO_H}\n255\n").into_bytes();
  comment.resize(comment.len()+PHOTO_W*PHOTO_H*3,0);
  assert!(RgbTex::parse_canonical_p6(&comment,PHOTO_W,PHOTO_H).is_err());
  let mut extra_ws=format!("P6  {PHOTO_W} {PHOTO_H} 255\n").into_bytes();
  extra_ws.resize(extra_ws.len()+PHOTO_W*PHOTO_H*3,0);
  assert!(RgbTex::parse_canonical_p6(&extra_ws,PHOTO_W,PHOTO_H).is_err());
  let wrong_dim=canonical_bytes(PHOTO_W,PHOTO_H+1,0);
  assert!(RgbTex::parse_canonical_p6(&wrong_dim,PHOTO_W,PHOTO_H).is_err());
  let mut wrong_max=format!("P6\n{PHOTO_W} {PHOTO_H}\n65535\n").into_bytes();
  wrong_max.resize(wrong_max.len()+PHOTO_W*PHOTO_H*3,0);
  assert!(RgbTex::parse_canonical_p6(&wrong_max,PHOTO_W,PHOTO_H).is_err());
  let mut short=canonical_bytes(PHOTO_W,PHOTO_H,0);
  short.pop();
  assert!(RgbTex::parse_canonical_p6(&short,PHOTO_W,PHOTO_H).is_err());
  let mut long=canonical_bytes(PHOTO_W,PHOTO_H,0);
  long.push(0);
  assert!(RgbTex::parse_canonical_p6(&long,PHOTO_W,PHOTO_H).is_err());
 }
 #[test]
 fn load_photo_errors_on_missing_and_invalid(){
  let missing=std::env::temp_dir().join("nb3_step149_missing_frame_photo.ppm");
  let _=std::fs::remove_file(&missing);
  let err=RgbTex::load_photo(missing.to_str().unwrap()).err().expect("missing photo must fail");
  assert!(err.contains("frame_photo.ppm"),"unexpected err: {err}");
  let bad=std::env::temp_dir().join("nb3_step149_bad_frame_photo.ppm");
  std::fs::write(&bad,b"P6\n2 2\n255\n0123456789ab").expect("write temp bad ppm");
  let err=RgbTex::load_photo(bad.to_str().unwrap()).err().expect("bad photo must fail");
  let _=std::fs::remove_file(&bad);
  assert!(err.contains("invalid photo texture"),"unexpected err: {err}");
 }
 #[test]
 #[should_panic]
 fn assets_load_panics_on_missing_dir(){
  let _=Assets::load("/nonexistent_nb3_step149_assets_dir");
 }
}
