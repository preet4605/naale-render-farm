//! Small vector, noise and distance-field toolkit.
use std::ops::*;
#[derive(Clone,Copy,Debug,PartialEq,Default)] pub struct V(pub f32,pub f32,pub f32);
pub const fn v(x:f32,y:f32,z:f32)->V{V(x,y,z)}
impl Add for V{type Output=V;#[inline(always)]fn add(self,o:V)->V{V(self.0+o.0,self.1+o.1,self.2+o.2)}}
impl Sub for V{type Output=V;#[inline(always)]fn sub(self,o:V)->V{V(self.0-o.0,self.1-o.1,self.2-o.2)}}
impl Mul for V{type Output=V;#[inline(always)]fn mul(self,o:V)->V{V(self.0*o.0,self.1*o.1,self.2*o.2)}}
impl Mul<f32> for V{type Output=V;#[inline(always)]fn mul(self,o:f32)->V{V(self.0*o,self.1*o,self.2*o)}}
impl Neg for V{type Output=V;#[inline(always)]fn neg(self)->V{V(-self.0,-self.1,-self.2)}}
impl AddAssign for V{#[inline(always)]fn add_assign(&mut self,o:V){*self=*self+o}}
impl V{
 #[inline(always)]pub fn dot(self,o:V)->f32{self.0*o.0+self.1*o.1+self.2*o.2}
 #[inline(always)]pub fn len(self)->f32{self.dot(self).sqrt()}
 #[inline(always)]pub fn norm(self)->V{self*(1.0/self.len().max(1e-9))}
 #[inline(always)]pub fn cross(self,o:V)->V{V(self.1*o.2-self.2*o.1,self.2*o.0-self.0*o.2,self.0*o.1-self.1*o.0)}
 pub fn rot(self,ax:V,a:f32)->V{let(s,c)=a.sin_cos();self*c+ax.cross(self)*s+ax*(ax.dot(self)*(1.0-c))}
 #[inline(always)]pub fn max0(self)->V{V(self.0.max(0.),self.1.max(0.),self.2.max(0.))}
 #[inline(always)]pub fn abs(self)->V{V(self.0.abs(),self.1.abs(),self.2.abs())}
}
#[inline(always)]pub fn mix(a:f32,b:f32,t:f32)->f32{a+(b-a)*t}
#[inline(always)]pub fn mixv(a:V,b:V,t:f32)->V{a+(b-a)*t}
#[inline(always)]pub fn sat(x:f32)->f32{x.clamp(0.,1.)}
#[inline(always)]pub fn ss(a:f32,b:f32,x:f32)->f32{let t=sat((x-a)/(b-a));t*t*(3.-2.*t)}
pub fn lin(a:f32,b:f32,x:f32)->f32{sat((x-a)/(b-a))}
pub fn eout(a:f32,b:f32,x:f32)->f32{let t=lin(a,b,x);if t>=1.{1.}else{1.-(2f32).powf(-9.*t)}}
pub fn ein(a:f32,b:f32,x:f32)->f32{let t=lin(a,b,x);t*t*t}
#[inline(always)]pub fn smin(a:f32,b:f32,k:f32)->f32{let h=(k-(a-b).abs()).max(0.)/k;a.min(b)-h*h*k*0.25}
#[inline(always)]pub fn smax(a:f32,b:f32,k:f32)->f32{-smin(-a,-b,k)}
#[inline(always)]pub fn hash(x:i32,y:i32,z:i32)->f32{let mut h=(x as u32).wrapping_mul(0x8da6b343)^(y as u32).wrapping_mul(0xd8163841)^(z as u32).wrapping_mul(0xcb1ab31f);h=(h^(h>>13)).wrapping_mul(0x5bd1e995);h^=h>>15;h=h.wrapping_mul(0x27d4eb2d);h^=h>>14;(h&0xffffff)as f32/16777216.}
/// Value noise. The eight corner hashes are worked out side by side; results are bit-identical to `hash`.
pub fn noise(p:V)->f32{let(fx,fy,fz)=(p.0.floor(),p.1.floor(),p.2.floor());let(ix,iy,iz)=(fx as i32 as u32,fy as i32 as u32,fz as i32 as u32);let(x,y,z)=(p.0-fx,p.1-fy,p.2-fz);let s=|t:f32|t*t*(3.-2.*t);let(u,w,q)=(s(x),s(y),s(z));
 let(a0,a1)=(ix.wrapping_mul(0x8da6b343),ix.wrapping_add(1).wrapping_mul(0x8da6b343));let(b0,b1)=(iy.wrapping_mul(0xd8163841),iy.wrapping_add(1).wrapping_mul(0xd8163841));let(c0,c1)=(iz.wrapping_mul(0xcb1ab31f),iz.wrapping_add(1).wrapping_mul(0xcb1ab31f));
 let mut h=[a0^b0^c0,a1^b0^c0,a0^b1^c0,a1^b1^c0,a0^b0^c1,a1^b0^c1,a0^b1^c1,a1^b1^c1];let mut o=[0f32;8];
 for i in 0..8{let mut k=h[i];k=(k^(k>>13)).wrapping_mul(0x5bd1e995);k^=k>>15;k=k.wrapping_mul(0x27d4eb2d);k^=k>>14;h[i]=k&0xffffff;o[i]=h[i]as i32 as f32/16777216.}
 let mut l=[0f32;4];for i in 0..4{l[i]=o[i*2]+(o[i*2+1]-o[i*2])*u}
 mix(mix(l[0],l[1],w),mix(l[2],l[3],w),q)}
pub fn fbm(mut p:V,o:i32)->f32{let mut a=0.5;let mut s=0.;for _ in 0..o{s+=a*noise(p);p=v(p.0*2.03+3.1,p.1*2.01+1.7,p.2*2.02+7.3);a*=0.5}s/(1.-2.*a)}
#[inline(always)]pub fn bx(p:V,b:V)->f32{let q=p.abs()-b;q.max0().len()+q.0.max(q.1.max(q.2)).min(0.)}
#[inline(always)]pub fn rbx(p:V,b:V,r:f32)->f32{bx(p,b-v(r,r,r))-r}
#[inline(always)]pub fn ell(p:V,r:V)->f32{let k0=v(p.0/r.0,p.1/r.1,p.2/r.2).len();let k1=v(p.0/(r.0*r.0),p.1/(r.1*r.1),p.2/(r.2*r.2)).len();if k1<1e-6{-r.0.min(r.1).min(r.2)}else{k0*(k0-1.)/k1}}
#[inline(always)]pub fn cap(p:V,a:V,b:V,ra:f32,rb:f32)->f32{let pa=p-a;let ba=b-a;let h=sat(pa.dot(ba)/ba.dot(ba).max(1e-9));(pa-ba*h).len()-mix(ra,rb,h)}
#[inline(always)]pub fn cyl(p:V,r:f32,h:f32)->f32{let d=(p.0*p.0+p.2*p.2).sqrt()-r;let e=p.1.abs()-h;d.max(e).min(0.)+(d.max(0.).powi(2)+e.max(0.).powi(2)).sqrt()}
/// Two-bone IK: middle joint bent toward `pole`.
pub fn ik(a:V,b:V,l1:f32,l2:f32,pole:V)->V{let d=b-a;let l=d.len().clamp(1e-4,(l1+l2)*0.999);let n=d.norm();let x=(l1*l1-l2*l2+l*l)/(2.*l);let h=(l1*l1-x*x).max(0.).sqrt();let p=(pole-n*pole.dot(n)).norm();a+n*x+p*h}
