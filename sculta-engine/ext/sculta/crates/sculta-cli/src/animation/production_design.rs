//! Typed, strictly bounded scene dressing and timed effects for the neutral production stage.
//! The renderer evaluates emitted Sculta shapes, not proxy sprites or arbitrary supplied code.
use super::motion::V;
use serde::{Deserialize,Serialize};
use serde_json::{json,Value};
use std::{collections::BTreeMap,fmt::Write};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub enum Primitive { Block, Column, Ellipsoid }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Surface { pub rgb:[u8;3], pub roughness:f64, pub metallic:f64 }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub id:String,
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub parent:Option<String>,
    pub primitive:Primitive, pub at:V, pub size:V, pub yaw_deg:f64, pub surface:Surface,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag="kind",rename_all="snake_case",deny_unknown_fields)]
pub enum Effect {
    LightPool{rgb:[u8;3],intensity:f64,range_m:f64},
    Motes{rgb:[u8;3],count:u8,radius_m:f64},
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EffectCue {pub id:String,pub at:V,pub start:u32,pub peak:u32,pub end:u32,pub effect:Effect}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Design {
    #[serde(default,skip_serializing_if="Vec::is_empty")]
    pub parts:Vec<Part>,
    #[serde(default,skip_serializing_if="Vec::is_empty")]
    pub effects:Vec<EffectCue>,
}
fn s(v:f64,a:f64,b:f64)->bool{v.is_finite()&&(a..=b).contains(&v)}
fn id(v:&str)->bool{(1..=28).contains(&v.len())&&v.as_bytes()[0].is_ascii_lowercase()&&v.bytes().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()||b==b'_')}
fn local(v:V,angle:f64)->V{let (a,b)=angle.to_radians().sin_cos();[v[0]*b+v[2]*a,v[1],-v[0]*a+v[2]*b]}
fn pos(v:V)->String{format!("({:.6},{:.6},{:.6})",v[0],-v[2],v[1])}
fn color(rgb:[u8;3])->String{format!("({:.6},{:.6},{:.6})",rgb[0] as f64/255.,rgb[1] as f64/255.,rgb[2] as f64/255.)}
struct Solved<'a>{part:&'a Part,at:V,yaw:f64}
impl EffectCue {
    fn weight(&self,n:u32)->f64{
        if n<=self.start || n>=self.end {return 0.;}
        let x=if n<=self.peak{f64::from(n-self.start)/f64::from(self.peak-self.start)}else{f64::from(self.end-n)/f64::from(self.end-self.peak)};
        x*x*(3.-2.*x)
    }
}
impl Design {
    pub fn is_empty(&self)->bool{self.parts.is_empty()&&self.effects.is_empty()}
    fn solve(&self,stage:bool)->Result<Vec<Solved<'_>>,String>{
        if self.parts.len()>72{return Err("E_ART_BUDGET: at most 72 authored solids".into());}
        let mut map:BTreeMap<&str,(V,f64)>=BTreeMap::new();let mut out=Vec::new();
        for p in &self.parts{
            if !id(&p.id)||map.contains_key(p.id.as_str())||!p.at.into_iter().all(|x|s(x,-8.,8.))
                || !p.size.into_iter().all(|x|s(x,0.024,3.2)) || !s(p.yaw_deg,-180.,180.)
                || !s(p.surface.roughness,0.08,1.) || !s(p.surface.metallic,0.,1.) {
                return Err(format!("E_ART_PART {}: bad ID, extent, rotation or PBR values",p.id));
            }
            let (origin,yaw)=match &p.parent{
                None=>([0.;3],0.),
                Some(k)=>*map.get(k.as_str()).ok_or_else(||format!("E_ART_PARENT {}: author a unique parent before its child",p.id))?,
            };
            let a=local(p.at,yaw);let at=std::array::from_fn(|i|a[i]+origin[i]);let yaw=yaw+p.yaw_deg;
            let (a,b)=yaw.to_radians().sin_cos();
            let x=0.5*(p.size[0]*b.abs()+p.size[2]*a.abs());let z=0.5*(p.size[2]*b.abs()+p.size[0]*a.abs());
            let y=0.5*p.size[1];
            let (lo,hi)=if stage {([-7.5, -0.001, -1.66],[7.5,2.95,4.6])}else{([-14.,-0.001,-14.],[14.,12.,14.])};
            if at[0]-x<lo[0]||at[0]+x>hi[0]||at[1]-y<lo[1]||at[1]+y>hi[1]||at[2]-z<lo[2]||at[2]+z>hi[2] {
                return Err(format!("E_ART_STAGE_BOUND {}: asset would cross the architectural envelope",p.id));
            }
            if stage && at[0]+x > -1.85 && at[0]-x < 4.80 && at[2]+z > -0.72 && at[2]-z < 0.83 && at[1]-y < 2.05 {
                return Err(format!("E_ART_ACTION_LANE {}: asset intersects the actors' protected floor route",p.id));
            }
            map.insert(&p.id,(at,yaw));out.push(Solved{part:p,at,yaw});
        }
        Ok(out)
    }
    pub(super) fn standalone_poses(&self)->Result<Vec<(String,(V,f64))>,String>{
        Ok(self.solve(false)?.into_iter().map(|r|(r.part.id.clone(),(r.at,r.yaw))).collect())
    }
    pub fn validate(&self,count:u32)->Result<(),String>{ self.validate_with(count,true) }
    pub fn validate_standalone(&self,count:u32)->Result<(),String>{ self.validate_with(count,false) }
    fn validate_with(&self,count:u32,stage:bool)->Result<(),String>{
        self.solve(stage)?;
        if self.effects.len()>8{return Err("E_EFFECT_BUDGET: at most eight stage FX tracks".into());}
        let mut ids=std::collections::BTreeSet::new();
        for c in &self.effects{
            if !id(&c.id)||!ids.insert(&c.id)||c.end>=count||c.peak.saturating_sub(c.start)<4||c.end.saturating_sub(c.peak)<4
               || c.end.saturating_sub(c.start)>192 || (stage && (!s(c.at[0],-7.5,7.5)||!s(c.at[1],0.65,2.85)||!s(c.at[2],-1.57,3.35)))
               || (!stage&&(!s(c.at[0],-14.,14.)||!s(c.at[1],0.15,12.)||!s(c.at[2],-14.,14.))) {
                return Err(format!("E_EFFECT_CUE {}: bad ID, location or timing",c.id));
            }
            match c.effect {
                Effect::LightPool{intensity,range_m,..} if s(intensity,0.4,34.)&&s(range_m,0.4,6.)=>{},
                Effect::Motes{count,radius_m,..} if (1..=16).contains(&count)&&s(radius_m,0.002,0.017)&&(!stage||c.at[2]<=-0.9)=>{},
                _=>return Err(format!("E_EFFECT_CONTROL {}: bad light or mote parameters",c.id)),
            }
        }
        Ok(())
    }
    pub fn sculta(&self,n:u32)->Result<String,String>{self.emit(n,true)}
    pub fn sculta_standalone(&self,n:u32)->Result<String,String>{self.emit(n,false)}
    fn emit(&self,n:u32,stage:bool)->Result<String,String>{
        let mut scene=String::new();
        for r in self.solve(stage)?{
            let p=r.part; let [x,y,z]=p.size;
            let g=match p.primitive{
                Primitive::Block=>format!("box({x:.6},{z:.6},{y:.6})"),
                Primitive::Column=>format!("cone(0.5,0.5,{y:.6},segs=18) | scale({x:.6},{z:.6},1)"),
                Primitive::Ellipsoid=>format!("sphere(0.5,segs=12,rings=7) | scale({x:.6},{z:.6},{y:.6})"),
            };
            writeln!(scene,"dress_{} = {g} | rot(0,0,{:.6}) | move{} | mat(\"dress_{}\",color={},metallic={:.5},roughness={:.5})",
                p.id,r.yaw,pos(r.at),p.id,color(p.surface.rgb),p.surface.metallic,p.surface.roughness).expect("String append");
        }
        for c in &self.effects{
            let w=c.weight(n);if w<=1e-5{continue;}
            match c.effect{
                Effect::LightPool{rgb,intensity,range_m}=>writeln!(scene,"light(name=\"fx_{}\",at={},color={},intensity={:.6},range={range_m:.6})",
                    c.id,pos(c.at),color(rgb),intensity*w).expect("String append"),
                Effect::Motes{rgb,count,radius_m}=>for i in 0..count{
                    let t=n as f64/24.;let k=f64::from(i);let r=radius_m*w*(0.72+0.09*f64::from(i%3));if r<0.0004{continue;}
                    let p=[c.at[0]+0.24*(1.97*k+0.61*t).sin(),c.at[1]+0.16*(1.21*k+0.22*t).cos(),c.at[2]+0.08*(2.10*k-0.17*t).cos()];
                    writeln!(scene,"fx_{}_{i} = sphere({r:.6},segs=8,rings=5) | move{} | mat(\"fx_mote_{}\",color={},roughness=0.8)",c.id,pos(p),c.id,color(rgb)).expect("String append");
                },
            }
        }
        Ok(scene)
    }
    pub fn proof(&self,n:u32)->Result<Value,String>{self.proof_with(n,true)}
    pub fn standalone_proof(&self,n:u32)->Result<Value,String>{self.proof_with(n,false)}
    fn proof_with(&self,n:u32,stage:bool)->Result<Value,String>{
        let objects=self.solve(stage)?.iter().map(|r|json!({"id":r.part.id,"position_world_y_up":r.at,"yaw_deg":r.yaw,"size_m":r.part.size})).collect::<Vec<_>>();
        let fx=self.effects.iter().filter_map(|c|{let w=c.weight(n);(w>0.).then(||json!({"id":c.id,"weight":w}))}).collect::<Vec<_>>();
        Ok(json!({"authored_objects":objects,"active_fx":fx}))
    }
}

#[cfg(test)] mod tests {
 use super::*;
 fn part(id:&str,at:V)->Part{Part{id:id.into(),at,parent:None,primitive:Primitive::Block,size:[0.22,0.28,0.24],yaw_deg:30.,surface:Surface{rgb:[156,82,60],roughness:0.53,metallic:0.08}}}
 #[test]fn hierarchy_is_deterministic_and_writes_distinct_geometry(){
     let a=part("case",[1.95,0.26,-1.3]);let mut b=part("trim",[0.0,0.28,0.]);b.parent=Some(a.id.clone());
     let design=Design{parts:vec![a,b],effects:vec![]};design.validate(516).unwrap();let p=design.proof(2).unwrap();
     let y=p["authored_objects"][1]["position_world_y_up"][1].as_f64().unwrap();assert!((y-0.54).abs()<1e-8);
     let code=design.sculta(2).unwrap();assert_eq!(code,design.sculta(25).unwrap());assert!(code.contains("dress_trim = box"));
 }
 #[test]fn action_lane_and_missing_parent_are_refused(){
     let mut a=part("blocking_case",[1.5,0.26,0.]);assert!(Design{parts:vec![a.clone()],effects:vec![]}.validate(516).unwrap_err().contains("E_ART_ACTION_LANE"));
     a.parent=Some("missing".into());assert!(Design{parts:vec![a],effects:vec![]}.validate(516).unwrap_err().contains("E_ART_PARENT"));
 }
 #[test]fn light_wakes_and_returns_on_the_authored_clock(){
     let d=Design{parts:vec![],effects:vec![EffectCue{id:"window".into(),at:[2.6,1.6,-1.5],start:330,peak:355,end:380,effect:Effect::LightPool{rgb:[255,167,95],intensity:14.,range_m:3.}}]};d.validate(516).unwrap();
     assert_eq!(d.sculta(330).unwrap(),"" );assert!(d.sculta(355).unwrap().contains("intensity=14.000000"));assert_eq!(d.sculta(380).unwrap(),"");
 }
}
