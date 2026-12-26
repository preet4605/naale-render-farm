//! Bounded absolute-time native botanical wind, not a rigid-body simulation.
//! A continuous displacement field shared by every rooted part keeps exact
//! coincident sockets coincident. It is sampled once per frame before normals
//! and triangles are prepared, so visible surfaces, depth and shadows agree.

use crate::{instancing::Trs, math::Vec3, mesh::{MeshRenderMeta, PolyMesh}};
use serde::{Deserialize, Serialize};

/// Attached after the final procedural rest mesh is authored. Native renderer
/// only: exporting an ordinary GLB retains the unanimated rest geometry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BotanicalWind {
    root: Vec3,
    height: f64,
    amplitude: f64,
    seed: u32,
    fingerprint: String,
}

fn fingerprint(mesh:&PolyMesh)->String {
    format!("{:032x}",mesh.geometry_fingerprint())
}

fn check_parameters(root:Vec3,height:f64,amplitude:f64)->Result<(),String> {
    if !root.is_finite() || !height.is_finite() || height<=1e-9
        || !amplitude.is_finite() || amplitude<0. || amplitude>0.12*height {
        return Err("E_BOTANICAL_WIND: finite root, positive height and amplitude in 0..0.12*height required".into());
    }
    Ok(())
}

/// Attach a deterministic render-only wind field in scene model units. Zero
/// amplitude is the legacy no-op and does not allocate render metadata.
pub fn attach(mesh:&mut PolyMesh, root:Vec3,height:f64,amplitude:f64,seed:u32)->Result<(),String>{
    check_parameters(root,height,amplitude)?;
    if amplitude==0. {return Ok(());}
    if mesh.verts.is_empty() || mesh.verts.iter().any(|p|!p.is_finite()) {
        return Err("E_BOTANICAL_WIND: expected a nonempty finite rest mesh".into());
    }
    let value=BotanicalWind{root,height,amplitude,seed,fingerprint:fingerprint(mesh)};
    mesh.render_meta.get_or_insert_with(||Box::new(MeshRenderMeta::default())).botanical_wind=Some(value);
    Ok(())
}

pub(crate) fn attached(mesh:&PolyMesh)->Option<&BotanicalWind>{
    mesh.render_meta.as_ref().and_then(|m|m.botanical_wind.as_ref())
}

impl BotanicalWind{
    /// Validate the untransformed prototype. Rigid placement through Scene TRS
    /// is allowed; edits to its rest vertex coordinates or topology are not
    /// silently accepted as a new plant.
    pub(crate) fn validate(&self,prototype:&PolyMesh)->Result<(),String>{
        check_parameters(self.root,self.height,self.amplitude)?;
        if self.fingerprint!=fingerprint(prototype){
            return Err("E_BOTANICAL_WIND_STALE: rest geometry changed; regenerate the plant or reattach wind explicitly".into());
        }
        Ok(())
    }
}

fn unit_seed(seed:u32)->f64{
    // Stable integer hash: no process RNG, no frame/order-dependent state.
    let mut x=seed.wrapping_add(0x9e3779b9);
    x=(x^(x>>16)).wrapping_mul(0x85ebca6b);
    x=(x^(x>>13)).wrapping_mul(0xc2b2ae35);
    f64::from(x^(x>>16))/4_294_967_296.
}

#[derive(Clone,Copy)]
struct Field{
    world_root:Vec3,
    world_height:f64,
    world_amplitude:f64,
    phase:f64,
    clock:f64,
}
impl Field{
    fn new(w:&BotanicalWind,trs:&Trs,time:f64)->Result<Self,String>{
        if !time.is_finite() || time<0. {return Err("E_BOTANICAL_WIND: invalid frame time".into());}
        let (root,scale)=if trs.is_identity(){
            (w.root,1.)
        }else{
            let linear=trs.linear_mat3();
            (w.root.mul_mat3(&linear)+Vec3::from_array(trs.translation),
             Vec3::new(0.,0.,1.).mul_mat3(&linear).len())
        };
        if !root.is_finite() || !scale.is_finite() || scale<=1e-9{
            return Err("E_BOTANICAL_WIND: invalid planted instance transform".into());
        }
        let world_height=w.height*scale;
        let world_amplitude=w.amplitude*scale;
        if !world_height.is_finite() || !world_amplitude.is_finite() || world_height<=1e-9{
            return Err("E_BOTANICAL_WIND: planted instance bound overflow".into());
        }
        let tau=std::f64::consts::TAU;
        // Shared scene XY gust with a plant-specific seeded phase; bounded
        // trigonometric arguments even on long offline timelines.
        let spatial=(root.x/world_height*0.70+root.y/world_height*0.39).rem_euclid(tau);
        if !spatial.is_finite(){return Err("E_BOTANICAL_WIND: invalid planted instance phase".into());}
        Ok(Self{world_root:root,world_height,world_amplitude,
            phase:tau*unit_seed(w.seed)+spatial,
            clock:time.rem_euclid(6.)*(tau/6.)})
    }

    fn position(self,w:&BotanicalWind,rest_local:Vec3,rest_world:Vec3)->Vec3{
        let u=((rest_local.z-w.root.z)/w.height).clamp(0.,1.);
        // Both displacement and its derivative vanish at the planted base.
        // t=0 (and the exact cycle seam) returns the original bits.
        if self.clock==0. || u==0. {return rest_world;}
        let weight=u*u*(3.-2.*u);
        let d=rest_world-self.world_root;
        let p=self.phase+0.73*d.x/self.world_height+0.47*d.y/self.world_height+0.61*u;
        let wave=|k:f64,phase:f64| ((k*self.clock+phase).sin()-phase.sin())*0.5;
        let x=0.69*wave(1.,p)+0.17*wave(2.,p*0.73+0.8);
        let y=0.14*wave(3.,p*1.11+0.9);
        // Positive bound: norm([x,y]) < 1. Direction is world-horizontal
        // independent of camera and of rotated instance placement.
        rest_world+Vec3::new(x,y,0.)*(self.world_amplitude*weight)
    }
}

/// Deform exactly the frame's world-space vertex copy, returning its rest
/// positions for stable preview camera bounds. No mutation to the prototype.
pub(crate) fn apply(
    w:&BotanicalWind, prototype:&PolyMesh, trs:&Trs, world:&mut PolyMesh,time:f64,
)->Result<Option<Vec<Vec3>>,String>{
    w.validate(prototype)?;
    if world.verts.len()!=prototype.verts.len(){return Err("E_BOTANICAL_WIND_STALE: instance vertex list changed".into());}
    let f=Field::new(w,trs,time)?;
    if f.clock==0. || w.amplitude==0. {return Ok(None);}
    let prev=world.verts.clone();
    let next:Vec<_>=prototype.verts.iter().zip(&prev).map(|(&p,&q)|f.position(w,p,q)).collect();
    if next.iter().any(|p|!p.is_finite()){return Err("E_BOTANICAL_WIND: deformed vertex overflow".into());}
    world.verts=next;
    Ok(Some(prev))
}

#[cfg(test)]
mod tests{
    use super::*;
    fn test_mesh()->PolyMesh{
        let mut m=PolyMesh::new();
        m.verts=vec![Vec3::new(1.,2.,0.),Vec3::new(1.,2.,0.5),Vec3::new(1.1,2.,1.)];
        m
    }
    fn direct(m:&PolyMesh,time:f64)->Vec<Vec3>{
        let mut world=m.clone();
        apply(attached(m).unwrap(),m,&Trs::IDENTITY,&mut world,time).unwrap();
        world.verts
    }
    #[test]
    fn zero_wind_has_no_metadata_and_root_stays_byte_exact(){
        let mut m=test_mesh();let root=m.verts[0];
        attach(&mut m,root,1.,0.,17).unwrap();assert!(m.render_meta.is_none());
        attach(&mut m,root,1.,0.10,17).unwrap();
        let rest=m.verts.clone();
        let a=direct(&m,2.);assert_eq!(a[0],rest[0]);assert_ne!(a[2],rest[2]);
        assert_eq!(a.iter().map(|p|p.z.to_bits()).collect::<Vec<_>>(),rest.iter().map(|p|p.z.to_bits()).collect::<Vec<_>>());
        for (p,q) in a.iter().zip(&rest){assert!((*p-*q).len()<=0.1);}
        assert_eq!(direct(&m,0.),rest);
        assert_eq!(direct(&m,6.),rest);
        assert_eq!(direct(&m,2.),a);
        let _=direct(&m,1.73);
        assert_eq!(direct(&m,2.),a);
        assert_eq!(m.verts,rest);
    }
    #[test]
    fn shared_socket_world_instances_and_independent_mesh_order_agree(){
        let mut a=test_mesh();let mut b=test_mesh();b.verts.reverse();
        let root=Vec3::new(1.,2.,0.);
        attach(&mut a,root,1.,0.1,7).unwrap();attach(&mut b,root,1.,0.1,7).unwrap();
        let t=Trs{translation:[2.,-5.,0.4],rotation:[0.,0.,0.3826834323650898,0.9238795325112867],scale:[1.5,1.5,1.5]};
        let mut x=t.transform_mesh(&a);let mut y=t.transform_mesh(&b);let zero=x.verts[0];
        apply(attached(&a).unwrap(),&a,&t,&mut x,1.5).unwrap();
        apply(attached(&b).unwrap(),&b,&t,&mut y,1.5).unwrap();
        assert_eq!(x.verts[0],zero);
        let mut r=y.verts.clone();r.reverse();
        assert_eq!(x.verts,r);
        assert_ne!(x.verts,t.transform_mesh(&a).verts);
    }
    #[test]
    fn rejects_stale_or_out_of_bound_metadata_even_at_rest(){
        let mut m=test_mesh();let root=m.verts[0];
        assert!(attach(&mut m,root,1.,0.13,7).is_err());
        assert!(attach(&mut m,root,1.,f64::NAN,7).is_err());
        attach(&mut m,root,1.,0.1,7).unwrap();
        let mut stale=m.clone();stale.verts[2].x+=0.001;
        let mut world=stale.clone();
        let e=apply(attached(&stale).unwrap(),&stale,&Trs::IDENTITY,&mut world,0.).unwrap_err();
        assert!(e.contains("STALE"),"{e}");
    }
}
