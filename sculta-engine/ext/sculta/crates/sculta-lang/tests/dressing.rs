use sculta_core::{Scene, math::{Aabb,Vec3}};
use sculta_lang::{eval_script,Dialect};
use std::sync::Arc;

const DESIGN:&str=r#"
terrain(name="ground",w=31,h=25,cell=1,height=0,base=0.4,at=(-15,-12,0))
road(name="route",path=[(-15,0,0),(15,0,0)],width=2.4,sidewalk=0.5)
house = box(4,3,3,z0=0) | move(4,6,0)
prop = box(0.6,0.9,1.6,z0=0) | move(-65,-40,4)
n = scatter_mesh(on="ground",part="prop",name="garden",density=2,count=96,seed=31,collision=true,
 plant=true,clearance=0.2,avoid=["route","house"],keepout=[(-10,4,-1),(-6,9,5)],
 scale_min=0.8,scale_max=1.25,tilt=7,attempts=6000,group="garden")
"#;
fn run(src:&str)->Scene{
    let mut s=Scene::new();
    eval_script(&mut s,Dialect::Pipe,src).expect("native DSL dressing scene");
    s
}
fn clear_xy(a:Aabb,b:Aabb,gap:f64)->bool{
    a.min.x>b.max.x+gap-1e-7 || a.max.x<b.min.x-gap+1e-7 ||
    a.min.y>b.max.y+gap-1e-7 || a.max.y<b.min.y-gap+1e-7
}
fn actual(node:&sculta_core::instancing::SceneExportNode)->Aabb{
    let mut bb=Aabb::empty();for &v in &node.mesh.verts{bb.include(node.trs.apply_point(v))}bb
}
#[test]
fn planted_props_road_obstacle_keepout_spacing_and_deterministic_export(){
    let s=run(DESIGN);let s2=run(DESIGN);
    let nodes:Vec<_>=s.placed_nodes().filter(|n|n.name.starts_with("garden_")).collect();
    assert_eq!(nodes.len(),96);
    assert_eq!(s.get_scalar("n"),Some(96.));
    let good:Vec<_>=nodes.iter().map(actual).collect();
    let blocked:Vec<_>=s.placed_nodes().filter(|n|n.name=="house"||n.name.starts_with("route_")).map(|n|actual(&n)).collect();
    let forbidden=Aabb{min:Vec3::new(-10.,4.,-1.),max:Vec3::new(-6.,9.,5.)};
    for (i,a) in good.iter().enumerate(){
        let placement=&nodes[i];
        assert!(a.min.z.abs()<1e-6,"actual geometry must contact flat top at Z=0; bound={a:?}");
        assert!(Arc::ptr_eq(nodes[0].mesh, placement.mesh),"shared prototype Arc");
        assert!(placement.group==Some("garden"));
        assert!(blocked.iter().all(|&b|clear_xy(*a,b,0.2)),"road/house encroachment");
        assert!(clear_xy(*a,forbidden,0.2),"keep-out volume encroachment");
        for &b in &good[i+1..]{assert!(clear_xy(*a,b,0.2),"rotated scaled footprints intersect")}
    }
    assert_eq!(s.export_scene_glb_bytes(true).unwrap(),s2.export_scene_glb_bytes(true).unwrap());
    eprintln!("native scene: {} planted shared-prototype props; {} pair checks; {} named obstacle meshes",nodes.len(),nodes.len()*(nodes.len()-1)/2,blocked.len());
}
#[test]
fn reject_invalid_or_impossible_without_replacing_valid_set(){
    let mut s=run(DESIGN);
    let before=s.export_scene_glb_bytes(true).unwrap();
    for extra in [
        r#"scatter_mesh(on="ground",part="prop",name="garden",collision=true,count=2,attempts=25,keepout=[(-100,-100,-100),(100,100,100)])"#,
        r#"scatter_mesh(on="ground",part="prop",name="garden",collision=true,avoid=["not_here"])"#,
        r#"scatter_mesh(on="ground",part="prop",name="garden",collision=true,count=4001)"#,
        r#"scatter_mesh(on="ground",part="prop",name="garden",collision=true,attempts=128001)"#,
        r#"scatter_mesh(on="ground",part="prop",name="garden",collision=true,keepout=[(2,2,2),(1,1,1)])"#,
    ]{
        let error=eval_script(&mut s,Dialect::Pipe,extra).err().expect("invalid/blocked plans reject");
        assert!(error.contains("E_DRESSING"),"{error}");
        assert_eq!(before,s.export_scene_glb_bytes(true).unwrap(),"failed operation must preserve all previous nodes");
    }
}
#[test]
fn clear_under_overhead_volume_and_attempt_cap(){
    let src=r#"ground = box(10,10,0.2,z0=-0.2)
prop = box(0.5,0.5,0.6,z0=0) | move(-50,0,4)
"#;
    let s=run(src);
    use sculta_core::dressing::{place,DressingOpts};
    let cfg=DressingOpts{count:100,density:20.,attempts:9,keepout:vec![Aabb{min:Vec3::new(-100.,-100.,10.),max:Vec3::new(100.,100.,15.)}],..Default::default()};
    let a=place(&s,"ground","prop",&cfg).unwrap();
    assert_eq!(a.attempted,9);assert_eq!(a.target,100);
    assert!(a.transforms.len()>=4 && a.transforms.len()<=9);
    assert_eq!(a,place(&s,"ground","prop",&cfg).unwrap());
    let blocked=DressingOpts{keepout:vec![Aabb{min:Vec3::new(-100.,-100.,-1.),max:Vec3::new(100.,100.,15.)}],..cfg};
    let b=place(&s,"ground","prop",&blocked).unwrap();
    assert_eq!(b.attempted,9);assert!(b.transforms.is_empty());
}
