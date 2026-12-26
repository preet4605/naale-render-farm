//! Botanical visual meshes, deterministic plant architecture independent of tessellation tier.
//! World Z up, all dimensions in metres. Thin leaves and overlapping stem junctions are
//! intentional visual modelling surfaces, not manufacturing-certified union solids.
#[path="botanical_woody.rs"] mod woody;
#[path="botanical_herb.rs"] mod herb;

pub type V=[f32;3];
pub fn add(a:V,b:V)->V{[a[0]+b[0],a[1]+b[1],a[2]+b[2]]}
pub fn sub(a:V,b:V)->V{[a[0]-b[0],a[1]-b[1],a[2]-b[2]]}
pub fn scale(a:V,s:f32)->V{[a[0]*s,a[1]*s,a[2]*s]}
pub fn dot(a:V,b:V)->f32{a[0]*b[0]+a[1]*b[1]+a[2]*b[2]}
pub fn cross(a:V,b:V)->V{[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]]}
pub fn len(a:V)->f32{dot(a,a).sqrt()}
pub fn norm(a:V)->V{let n=len(a);if n>1e-9{scale(a,n.recip())}else{[0.,0.,1.]}}
pub fn lerp(a:V,b:V,t:f32)->V{add(scale(a,1.-t),scale(b,t))}
pub fn dir_basis(d:V)->(V,V){let d=norm(d);let up=if d[2].abs()<0.9{[0.,0.,1.]}else{[1.,0.,0.]};let r=norm(cross(up,d));(r,norm(cross(d,r)))}
pub struct Rng {state:u64}
impl Rng{
 pub fn new(seed:u64)->Self{Self{state:seed.wrapping_add(0x9e3779b97f4a7c15)}}
 pub fn unit(&mut self)->f32{self.state=self.state.wrapping_add(0x9e3779b97f4a7c15);let mut z=self.state;z=(z^(z>>30)).wrapping_mul(0xbf58476d1ce4e5b9);z=(z^(z>>27)).wrapping_mul(0x94d049bb133111eb);((z^(z>>31))>>40) as f32/16_777_216.}
 pub fn range(&mut self,a:f32,b:f32)->f32{a+(b-a)*self.unit()}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Species{Olive,Rubber,Fern,Grass}
impl Species{
 pub fn parse(s:&str)->Result<Self,String>{match s{"olive"=>Ok(Self::Olive),"rubber"|"ficus"=>Ok(Self::Rubber),"fern"=>Ok(Self::Fern),"grass"=>Ok(Self::Grass),_=>Err("E_PLANT_SPECIES: olive|rubber|fern|grass".into())}}
 pub fn name(self)->&'static str{match self{Self::Olive=>"olive",Self::Rubber=>"rubber",Self::Fern=>"fern",Self::Grass=>"grass"}}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord)]
pub enum Lod{Mobile,Balanced,Cinematic}
impl Lod{
 pub fn parse(s:&str)->Result<Self,String>{match s{"mobile"=>Ok(Self::Mobile),"balanced"=>Ok(Self::Balanced),"cinematic"=>Ok(Self::Cinematic),_=>Err("E_PLANT_LOD: mobile|balanced|cinematic or auto".into())}}
 pub fn name(self)->&'static str{match self{Self::Mobile=>"mobile",Self::Balanced=>"balanced",Self::Cinematic=>"cinematic"}}
 pub fn leaf_rows(self,species:Species)->usize{match self{Self::Mobile=>if matches!(species,Species::Olive|Species::Fern){2}else{3},Self::Balanced=>4,Self::Cinematic=>if matches!(species,Species::Olive|Species::Fern){5}else{7}}}
 fn tube_sides(self)->usize{match self{Self::Mobile=>5,Self::Balanced=>7,Self::Cinematic=>9}}
 fn petiole_sides(self)->usize{match self{Self::Mobile=>3,Self::Balanced=>4,Self::Cinematic=>5}}
 fn max_triangles(self)->usize{match self{Self::Mobile=>36_000,Self::Balanced=>55_000,Self::Cinematic=>75_000}}
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct PlantSpec {pub species:Species,pub height:f32,pub width:f32,pub seed:u32,pub lod:Lod}
impl PlantSpec{
 pub fn validate(self)->Result<(),String>{
  if !(0.12..=12.).contains(&self.height)||!(0.10..=30.).contains(&self.width)|| !(0.15..=2.5).contains(&(self.width/self.height)){
   return Err("E_PLANT_SIZE: height 0.12..12 m; width 0.10..30 m and 0.15..2.5 times height".into());
  }
  Ok(())
 }
}
/// Rooted stem path; its first point must lie on its declared parent's centreline.
/// The tube radius is authored per station, and adjoining tubes overlap intentionally.
#[derive(Clone,Debug,PartialEq)]
pub struct Stem{pub points:Vec<V>,pub radii:Vec<f32>,pub parent:Option<usize>}
/// Real lamina endpoints and parent socket. The full width is across the blade,
/// UV u=0 left edge, 0.5 midrib, 1 right edge; v=0 at base and 1 at tip.
#[derive(Clone,Debug,PartialEq)]
pub struct Blade{pub socket:V,pub base:V,pub tip:V,pub across:V,pub width:f32,pub bow:f32,pub parent:Option<usize>}
#[derive(Clone,Debug,Default,PartialEq)]
pub struct PlantPlan{pub stems:Vec<Stem>,pub blades:Vec<Blade>}
#[derive(Clone,Debug,Default,PartialEq)]
pub struct PlantMesh{pub positions:Vec<V>,pub uvs:Vec<[f32;2]>,pub indices:Vec<u32>}
#[derive(Clone,Debug,PartialEq)]
pub struct PlantGeometry{pub stem:PlantMesh,pub leaves:PlantMesh,pub plan:PlantPlan,pub max_attachment_error:f32}
impl PlantMesh{
 fn vertex(&mut self,mut p:V,uv:[f32;2])->u32{
  // Bare root junctions sit on the substrate. Tilted tiny stem rings are clipped to root plane,
  // not moved below terrain. The authored centreline and all biological attachments are retained.
  p[2]=p[2].max(0.);
  let id=self.positions.len() as u32;self.positions.push(p);self.uvs.push(uv);id
 }
 fn tri(&mut self,a:u32,b:u32,c:u32){self.indices.extend([a,b,c]);}
 pub fn triangles(&self)->usize{self.indices.len()/3}
}
fn finite(p:V)->bool{p.iter().all(|v|v.is_finite())}
fn point_segment(p:V,a:V,b:V)->f32{
 let d=sub(b,a);let n=dot(d,d);if n<1e-15{return len(sub(p,a))}let t=(dot(sub(p,a),d)/n).clamp(0.,1.);len(sub(p,add(a,scale(d,t))))
}
fn parent_error(p:V,parent:Option<usize>,stems:&[Stem],max_parent:usize)->Result<f32,String>{
 if let Some(i)=parent{
  if i>=max_parent||i>=stems.len(){return Err("E_PLANT_ATTACHMENT: unavailable/forward parent".into())}
  let err=stems[i].points.windows(2).map(|v|point_segment(p,v[0],v[1])).fold(f32::INFINITY,f32::min);
  Ok(err)
 }else{Ok(p[2].abs())}
}
pub fn plan(spec:&PlantSpec)->Result<PlantPlan,String>{
 spec.validate()?;
 let p=match spec.species{Species::Olive|Species::Rubber=>woody::plan(spec)?,Species::Fern|Species::Grass=>herb::plan(spec)?};
 validate_plan(spec,&p)?;
 Ok(p)
}
fn validate_plan(spec:&PlantSpec,p:&PlantPlan)->Result<f32,String>{
 if p.stems.len()>1024 || p.blades.is_empty() || p.blades.len()>2048{return Err("E_PLANT_GRAPH: 1024 stems, 2048 blades maximum; at least one blade required".into())}
 let mut points=0usize;let mut max_err=0f32;let eps=(spec.height*2e-5).max(1e-4);
 let above=|x:V|finite(x)&&x[2]>=-eps && x[2]<=spec.height*1.1+eps && x[0].abs()<=spec.width*0.60+eps && x[1].abs()<=spec.width*0.60+eps;
 for (i,s) in p.stems.iter().enumerate(){
  points=points.saturating_add(s.points.len());
  if points>32768||s.points.len()<2||s.points.len()!=s.radii.len()||!s.points.iter().all(|&x|above(x))||s.radii.iter().any(|&r|!r.is_finite()||r<=0.||r>spec.width*0.3)||
      s.points.windows(2).any(|w|len(sub(w[1],w[0]))<1e-5){return Err(format!("E_PLANT_GRAPH: invalid stem {i}"))}
  max_err=max_err.max(parent_error(s.points[0],s.parent,&p.stems,i)?);
 }
 for (i,b) in p.blades.iter().enumerate(){
  if !above(b.socket)||!above(b.base)||!above(b.tip)||!finite(b.across)||!b.width.is_finite()||b.width<=0.||b.width>spec.width*0.8||
     !b.bow.is_finite()||b.bow.abs()>spec.height||len(sub(b.tip,b.base))<1e-4||len(cross(sub(b.tip,b.base),b.across))<1e-8{
   return Err(format!("E_PLANT_GRAPH: invalid blade {i}"))
  }
  max_err=max_err.max(parent_error(b.socket,b.parent,&p.stems,p.stems.len())?);
 }
 if max_err>eps {return Err(format!("E_PLANT_ATTACHMENT: detached socket {max_err:0.7}m > {eps:0.7}m"))}
 Ok(max_err)
}
fn tube(out:&mut PlantMesh,points:&[V],r:&[f32],sides:usize,caps:bool){
 let start=out.positions.len() as u32;let stride=sides+1;let mut previous=None::<V>;let mut arclen=0.;
 for (i,&p) in points.iter().enumerate(){
  let d=if i==0{norm(sub(points[1],p))}else if i+1==points.len(){norm(sub(p,points[i-1]))}else{norm(sub(points[i+1],points[i-1]))};
  let right=if let Some(last)=previous{
   let v=sub(last,scale(d,dot(last,d)));if len(v)>1e-6{norm(v)}else{dir_basis(d).0}
  }else{dir_basis(d).0};
  previous=Some(right);let next=norm(cross(d,right));
  if i>0{arclen+=len(sub(p,points[i-1]));}
  for j in 0..=sides{
   let u=j as f32/sides as f32;let a=if j==sides{0.}else{u*std::f32::consts::TAU};
   let pos=add(p,add(scale(right,r[i]*a.cos()),scale(next,r[i]*a.sin())));
   out.vertex(pos,[u,arclen]);
  }
 }
 for i in 0..points.len()-1{for j in 0..sides{
  let a=start+(i*stride+j) as u32;let b=a+1;let d=a+stride as u32;let c=d+1;
  out.tri(a,b,c);out.tri(a,c,d);
 }}
 if caps{
  let a=out.vertex(points[0],[0.5,0.]);let b=out.vertex(*points.last().unwrap(),[0.5,arclen]);let last=start+((points.len()-1)*stride) as u32;
  for j in 0..sides as u32 {out.tri(a,start+j+1,start+j);out.tri(b,last+j,last+j+1);}
 }
}
fn blade_width(spec:&PlantSpec,b:&Blade,t:f32)->f32{
 let s=(std::f32::consts::PI*t).sin().max(0.);
 let shape=match spec.species {
  Species::Olive=>s.powf(0.88)*(1.06-0.12*t),
  Species::Rubber=>s.powf(0.62)*(1.06-0.12*t),
  Species::Fern=>s.powf(0.82)*(1.25-0.5*t),
  Species::Grass=>s.powf(0.55)*(1.4-0.9*t),
 };
 0.5*b.width*shape
}
fn leaf(out:&mut PlantMesh,spec:&PlantSpec,b:&Blade){
 let d=norm(sub(b.tip,b.base));let across=norm(sub(b.across,scale(d,dot(b.across,d))));let n=norm(cross(d,across));
 let rows=spec.lod.leaf_rows(spec.species);
 let first=out.vertex(b.base,[0.5,0.]);let mut prev=None::<u32>;
 for i in 0..rows{
  let t=(i+1) as f32/(rows+1) as f32;
  let arch=(std::f32::consts::PI*t).sin();
  let p=add(lerp(b.base,b.tip,t),scale(n,b.bow*arch));
  let w=blade_width(spec,b,t);
  let camber=w*match spec.species{Species::Rubber=>0.13,Species::Grass=>0.19,_=>0.10};
  let j=out.vertex(add(sub(p,scale(across,w)),scale(n,-camber)),[0.,t]);
  out.vertex(p,[0.5,t]);
  out.vertex(add(add(p,scale(across,w)),scale(n,-camber)),[1.,t]);
  if let Some(k)=prev{out.tri(k,j,j+1);out.tri(k,j+1,k+1);out.tri(k+1,j+1,j+2);out.tri(k+1,j+2,k+2);}
  else{out.tri(first,j,j+1);out.tri(first,j+1,j+2);}
  prev=Some(j);
 }
 let last=out.vertex(b.tip,[0.5,1.]);let j=prev.unwrap();out.tri(j,last,j+1);out.tri(j+1,last,j+2);
}
/// All estimates precede mesh allocation. LOD changes only tube and leaf tessellation, not
/// biological graph or blade identities. No silently truncated canopy.
pub fn build(spec:&PlantSpec)->Result<PlantGeometry,String>{
 let p=plan(spec)?;let max_attachment_error=validate_plan(spec,&p)?;
 let sides=spec.lod.tube_sides();let pet=spec.lod.petiole_sides();
 let max=spec.lod.max_triangles();
 let stem_tris=p.stems.iter().fold(0usize,|a,s|a.saturating_add(s.points.len().saturating_mul(2*sides)));
 let pets=p.blades.iter().filter(|b|len(sub(b.base,b.socket))>1e-5).count();
 let estimated=stem_tris.saturating_add(pets.saturating_mul(2*pet)).saturating_add(p.blades.len().saturating_mul(4*spec.lod.leaf_rows(spec.species)));
 if estimated>max{return Err(format!("E_PLANT_CAPACITY: {estimated} triangles exceeds {max} for {} detail; choose less detail or fewer plants",spec.lod.name()))}
 let mut stem=PlantMesh::default();let mut leaves=PlantMesh::default();
 for s in &p.stems{tube(&mut stem,&s.points,&s.radii,sides,true);}
 for b in &p.blades{
  if len(sub(b.base,b.socket))>1e-5{
   let r=(b.width*0.025).max(0.0003).min(spec.height*0.003);
   tube(&mut stem,&[b.socket,b.base],&[r,r*0.65],pet,false);
  }
  leaf(&mut leaves,spec,b);
 }
 if stem.triangles()+leaves.triangles()!=estimated{return Err("E_PLANT_CAPACITY: geometry accounting mismatch".into())}
 fn verify(m:&PlantMesh,limit:f32)->Result<(),String>{
  if m.positions.len()!=m.uvs.len()||m.indices.len()%3!=0||m.positions.iter().any(|&p|!finite(p)||p[2]<0.||p.iter().any(|&v|v.abs()>limit)){
   return Err("E_PLANT_MESH: invalid vertices, UVs or bounds".into())
  }
  for t in m.indices.chunks_exact(3){
   let v=[m.positions.get(t[0] as usize),m.positions.get(t[1] as usize),m.positions.get(t[2] as usize)];
   let [Some(a),Some(b),Some(c)]=v else{return Err("E_PLANT_MESH: invalid triangle index".into())};
   if len(cross(sub(*b,*a),sub(*c,*a)))<1e-12{return Err("E_PLANT_MESH: degenerate triangle".into())}
  }
  Ok(())
 }
 let lim=spec.height.max(spec.width)*2.;
 verify(&stem,lim)?;verify(&leaves,lim)?;
 Ok(PlantGeometry{stem,leaves,plan:p,max_attachment_error})
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn botanical_species_seed_and_lod_preserve_anatomy(){
  for (species,h,w) in [(Species::Olive,2.4,2.),(Species::Rubber,1.2,0.8),(Species::Fern,0.62,1.0),(Species::Grass,0.52,0.55)] {
   let s=PlantSpec{species,height:h,width:w,seed:42,lod:Lod::Mobile};
   let a=build(&s).unwrap_or_else(|e|panic!("{species:?}: {e}"));
   let b=build(&PlantSpec{lod:Lod::Balanced,..s}).unwrap();
   let c=build(&PlantSpec{lod:Lod::Cinematic,..s}).unwrap();
   assert_eq!(a,build(&s).unwrap());assert_eq!(a.plan,b.plan);assert_eq!(a.plan,c.plan);
   let ta=a.stem.triangles()+a.leaves.triangles();let tb=b.stem.triangles()+b.leaves.triangles();let tc=c.stem.triangles()+c.leaves.triangles();
   assert!(ta<tb&&tb<tc);assert!(a.max_attachment_error<=1e-4*h.max(1.));
   assert_ne!(a.plan,build(&PlantSpec{seed:43,..s}).unwrap().plan);
   let min=a.stem.positions.iter().chain(&a.leaves.positions).map(|p|p[2]).fold(f32::INFINITY,f32::min);assert_eq!(min,0.);
   eprintln!("plant {:?} stems {} leaf sockets {} triangles {ta}/{tb}/{tc} attach {}",species,a.plan.stems.len(),a.plan.blades.len(),a.max_attachment_error);
  }
 }
 #[test]fn invalid_plan_and_seeded_bounds_fail_closed(){
  let s=PlantSpec{species:Species::Olive,height:f32::NAN,width:2.,seed:1,lod:Lod::Mobile};assert!(build(&s).is_err());
  let good=PlantSpec{height:2.4,..s};let mut p=plan(&good).unwrap();p.blades[0].socket[0]+=0.2;
  assert!(validate_plan(&good,&p).is_err());
 }
}
