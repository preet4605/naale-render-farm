//! Bounded, layered micro-direction: eyes and the free arm never take over a locked contact.
use super::{motion::{ActorPose, V}, production_motion::Performance};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub enum Cast { Giver, Courier }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag="kind",rename_all="snake_case",deny_unknown_fields)]
pub enum Cue {
    LookAt { world:V },
    FreeHandTo { world:V, opening:f64 },
    PalmUp,
    Acknowledge,
    Point,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActingBeat { pub actor:Cast, pub start:u32, pub peak:u32, pub end:u32, pub strength:f64, pub cue:Cue }
impl ActingBeat {
    fn gaze(self) -> bool { matches!(self.cue,Cue::LookAt{..}) }
    fn weight(self,f:u32)->f64 {
        if f<=self.start || f>=self.end {return 0.;}
        let x=if f<=self.peak {f64::from(f-self.start)/f64::from(self.peak-self.start)}
            else { f64::from(self.end-f)/f64::from(self.end-self.peak) };
        self.strength*x*x*x*(10.+x*(-15.+6.*x))
    }
}
pub fn validate(beats:&[ActingBeat],duration:u32,seat:u32,rejoin:u32)->Result<(),String>{
    if beats.len()>12 {return Err("E_ACTING_BUDGET: 12 beats per authored take".into());}
    for (i,b) in beats.iter().enumerate(){
        if b.peak.saturating_sub(b.start)<5 || b.end.saturating_sub(b.peak)<5 || b.end>duration.saturating_sub(1)
            || b.end.saturating_sub(b.start)>112 || !b.strength.is_finite() || !(0.15..=1.).contains(&b.strength) {
            return Err(format!("E_ACTING_BEAT {i}: strength, range or ease span invalid"));
        }
        if b.start<rejoin && b.end>seat.saturating_sub(12) {
            return Err(format!("E_ACTING_CONTACT {i}: supplemental action overlaps the protected key exchange"));
        }
        let aim=match b.cue {Cue::LookAt{world}=>Some(world),Cue::FreeHandTo{world,opening}=>{
            if !opening.is_finite()||!(0. ..=1.).contains(&opening){return Err(format!("E_ACTING_HAND {i}: opening must remain 0..=1"));} Some(world)
        },_=>None};
        if aim.is_some_and(|v|!v.into_iter().all(|x|x.is_finite()&&(-12. ..=12.).contains(&x))) {
            return Err(format!("E_ACTING_STAGE_TARGET {i}: use a finite stage location"));
        }
        if beats[..i].iter().any(|other|other.actor==b.actor&&other.gaze()==b.gaze()&&other.start<b.end&&b.start<other.end) {
            return Err(format!("E_ACTING_CONFLICT {i}: a rig channel cannot have two simultaneous owners"));
        }
    }
    Ok(())
}
fn add(a:V,b:V)->V{std::array::from_fn(|i|a[i]+b[i])}
fn sub(a:V,b:V)->V{std::array::from_fn(|i|a[i]-b[i])}
fn scale(x:V,w:f64)->V{x.map(|v|v*w)}
fn dot(a:V,b:V)->f64{a[0]*b[0]+a[1]*b[1]+a[2]*b[2]}
fn unit(x:V,fallback:V)->V{let n=dot(x,x).sqrt();if n>1e-9 {scale(x,1./n)} else {fallback}}
fn norm(v:V)->f64{dot(v,v).sqrt()}
fn blend(a:V,b:V,w:f64)->V{add(scale(a,1.-w),scale(b,w))}
fn yaw_pitch(v:V)->(f64,f64){(v[2].atan2(v[0]),v[1].atan2(v[0].hypot(v[2])))}
fn aim_limited(base:V,target:V,w:f64)->V{
    let (a,p)=yaw_pitch(base);let (b,q)=yaw_pitch(target);
    let d=(b-a+std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)-std::f64::consts::PI;
    // Blend directions on angular coordinates, never linearly through antipodal zero.
    // Keep an eyeline accent within a neck-sized range; a bodily turn is a separate rig cue.
    let yaw=a+w*d.clamp(-1.12,1.12);let pitch=p+w*(q-p).clamp(-0.45,0.45);
    [pitch.cos()*yaw.cos(),pitch.sin(),pitch.cos()*yaw.sin()]
}
fn hand(p:&mut ActorPose,is_right:bool,w:f64,shape:[f64;4],world:Option<V>){
    let chest=p.chest;
    let (root,elbow,wrist,pinch,open)=if is_right {
        (p.shoulder_r,&mut p.elbow_r,&mut p.wrist_r,&mut p.pinch_r,&mut p.open_r)
    }else{(p.shoulder_l,&mut p.elbow_l,&mut p.wrist_l,&mut p.pinch_l,&mut p.open_l)};
    // Lay the free limb into independently chosen staging space, toward the house but out from
    // the chest. The working wrist/other actor stay untouched. Solve against the realized target.
    let outward=unit([root[0]-chest[0],0.,root[2]-chest[2]],[if is_right {1.}else{-1.},0.,0.]);
    let goal=world.unwrap_or_else(||add(root,add(scale(outward,shape[0]),[0.,shape[1],shape[2]])));
    let wish=blend(*wrist,goal,w);
    let upper=norm(sub(*elbow,root));let lower=norm(sub(*wrist,*elbow));let palm=norm(sub(*pinch,*wrist));
    let d=sub(wish,root);let axis=unit(d,[0.,-1.,0.]);let reach=norm(d).clamp((upper-lower).abs()+0.004,upper+lower-0.004);
    let pole=add(scale(sub(*elbow,root),1.-w),scale(add(outward,[0.,-0.40,0.07]),0.4*w));
    let bend_dir=unit(sub(pole,scale(axis,dot(pole,axis))),[0.,-1.,0.]);
    let along=(reach*reach+upper*upper-lower*lower)/(2.*reach);
    let bend=(upper*upper-along*along).max(0.).sqrt();
    let e=add(root,add(scale(axis,along),scale(bend_dir,bend)));let v=add(root,scale(axis,reach));
    let palm_dir=unit(blend(unit(sub(*pinch,*wrist),axis),unit(add(outward,[0.,0.12,0.67]),axis),w),axis);
    *elbow=e;*wrist=v;*pinch=add(v,scale(palm_dir,palm));*open += (shape[3]-*open)*w;
}
pub fn apply(mut p:Performance,beats:&[ActingBeat],n:u32)->Performance{
    for b in beats {
        let w=b.weight(n);if w<=0.{continue;}
        let (cast,is_right)=match b.actor {Cast::Giver=>(&mut p.frame.donor,false),Cast::Courier=>(&mut p.frame.receiver,true)};
        match b.cue {
            Cue::LookAt{world}=>{
                let facing=unit(sub(world,cast.head),cast.gaze);
                cast.gaze=aim_limited(cast.gaze,facing,w);
            }
            Cue::FreeHandTo{world,opening}=>hand(cast,is_right,w,[0.,0.,0.,opening],Some(world)),
            Cue::PalmUp=>hand(cast,is_right,w,[0.30,-0.15,0.48,0.92],None),
            Cue::Acknowledge=>hand(cast,is_right,w,[0.24,-0.24,0.35,0.73],None),
            Cue::Point=>hand(cast,is_right,w,[0.41,-0.10,0.47,0.52],None),
        }
    }
    p
}
pub fn proof(p:&Performance,beats:&[ActingBeat],n:u32)->Value{
    let active=beats.iter().filter(|b|b.weight(n)>0.).map(|b|json!({"actor":b.actor,"cue":b.cue,"weight":b.weight(n)})).collect::<Vec<_>>();
    json!({"active_layers":active,"giver_free_wrist":p.frame.donor.wrist_l,"courier_free_wrist":p.frame.receiver.wrist_r,
           "giver_gaze":p.frame.donor.gaze,"courier_gaze":p.frame.receiver.gaze})
}

#[cfg(test)]
mod tests{
 use super::*;
 use super::super::production_motion::sample;
 fn beat(cue:Cue)->ActingBeat{ActingBeat{actor:Cast::Courier,start:344,peak:359,end:380,strength:0.86,cue}}
 #[test] fn gesture_and_eyeline_layer_without_moving_working_hand_key_or_ground(){
    let stack=[beat(Cue::PalmUp),beat(Cue::LookAt{world:[3.25,1.63,-0.5]})];
    validate(&stack,516,219,287).unwrap();
    let at=|n|sample(n,[144,336],516,250,3.0);
    assert_eq!(apply(at(344),&stack,344),at(344));assert_eq!(apply(at(380),&stack,380),at(380));
    for n in 345..380{
      let a=at(n);let b=apply(a,&stack,n);let x=a.frame.receiver;let y=b.frame.receiver;
      assert_eq!(a.frame.key,b.frame.key);assert_eq!(a.frame.receiver_grip,b.frame.receiver_grip);
      assert_eq!(x.wrist_l,y.wrist_l);assert_eq!(x.ankle_l,y.ankle_l);assert_eq!(x.ankle_r,y.ankle_r);
      let len=|v:V|dot(v,v).sqrt();
      assert!((len(sub(x.elbow_r,x.shoulder_r))-len(sub(y.elbow_r,y.shoulder_r))).abs()<1e-10);
      assert!((len(sub(x.wrist_r,x.elbow_r))-len(sub(y.wrist_r,y.elbow_r))).abs()<1e-10);
      if n==359{assert!(len(sub(x.wrist_r,y.wrist_r))>0.15);assert!(y.wrist_r[1]>x.wrist_r[1]+0.10 && y.wrist_r[2]>x.wrist_r[2]+0.13);assert_ne!(x.gaze,y.gaze);assert!((x.gaze[1]-y.gaze[1]).abs()<0.45);}
    }
 }
 #[test] fn explicit_world_target_moves_the_available_hand_and_keeps_the_prop_constraint(){
   let b=beat(Cue::FreeHandTo{world:[1.54,1.27,0.4],opening:0.9});
   validate(&[b],516,219,287).unwrap(); let x=sample(359,[144,336],516,250,3.0);let y=apply(x,&[b],359);
   assert!(y.frame.receiver.wrist_r[0]>1.18 && y.frame.receiver.wrist_r[2]>0.12);
   assert_eq!(x.frame.receiver.wrist_l,y.frame.receiver.wrist_l); assert_eq!(x.frame.key,y.frame.key);
 }
 #[test] fn protected_contact_and_shared_channel_are_rejected(){
    let mut crossed=beat(Cue::PalmUp);crossed.start=209;crossed.peak=225;crossed.end=244;
    assert!(validate(&[crossed],516,219,287).unwrap_err().contains("E_ACTING_CONTACT"));
    assert!(validate(&[beat(Cue::PalmUp),beat(Cue::Point)],516,219,287).unwrap_err().contains("E_ACTING_CONFLICT"));
 }
}
