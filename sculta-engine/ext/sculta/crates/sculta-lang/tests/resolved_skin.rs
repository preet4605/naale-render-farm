//! R11B whole-body native src -> GLB -> native skin rows and posed geometry.
//! Optional reference dumps use actual native LBS and exact original triangulation.
use sculta_core::{rig::{SkinMode,WeightMethod,portable_mesh_weights,skin_mesh_triangles,skin_part_positions},Scene,overlay_take};
use sculta_lang::{eval_script,Dialect};
use std::{collections::BTreeMap,io::Write};
const PLAIN:&str=include_str!("../../../../../examples/imported-rig-weights/walk-procedural.sculta");
const CUE:&str=include_str!("../../../../../examples/imported-rig-weights/walk-procedural-signal.sculta");
const ACTOR:&[u8]=include_bytes!("../../../../../examples/imported-rig-weights/walk-rotated-r6.glb");
const SIGNAL:&[u8]=include_bytes!("../../../../../examples/imported-rig-weights/overlay-signal.json");
fn actor(text:&str)->Scene {
 let mut s=Scene::new();s.insert_asset("walk-rotated-r6.glb",ACTOR.to_vec());s.insert_asset("overlay-signal.json",SIGNAL.to_vec());
 eval_script(&mut s,Dialect::Pipe,text).unwrap();s
}
fn reopened(bytes:Vec<u8>)->Scene{let mut b=Scene::new();b.insert_asset("take.glb",bytes);b.import_glb_rigged_with_anim("take.glb",Some(true),Some("sculta")).unwrap();b}
fn key(v:[f64;3])->[i64;3]{v.map(|x|(x*1e6).round() as i64)}
fn vector(f:&mut impl Write, v:[f64;3]) {for v in [v[0],v[2],-v[1]] {f.write_all(&(v as f32).to_le_bytes()).unwrap();}}
fn measure(src:&Scene,dst:&Scene, variant:&str){
 let mut dump=std::env::var_os("SCULTA_R11B_REFERENCES").map(|p| std::io::BufWriter::new(
   std::fs::OpenOptions::new().create_new(true).write(true).open(std::path::Path::new(&p).join(format!("{variant}.bin"))).unwrap()));
 let mut named_dump=BTreeMap::new();
 if let Some(f)=&mut dump {f.write_all(b"NATSKIN1").unwrap();f.write_all(&(src.rig.skins.len() as u32).to_le_bytes()).unwrap();}
 let (mut worst,mut wm,mut travel)=(0f64,0f64,0f64);let mut samples=0usize;let mut changed=0usize;let mut proc_samples=0usize;let mut proc=0;
 for spec in &src.rig.skins {
  let part=&spec.part;let am=src.get_part(part).unwrap();let bm=dst.get_part(part).unwrap();
  let a:Vec<_>=am.verts.iter().map(|v|v.to_array()).collect();let b:Vec<_>=bm.verts.iter().map(|v|v.to_array()).collect();
  let ta=skin_mesh_triangles(am);let tb=skin_mesh_triangles(bm);let aw=portable_mesh_weights(src,spec).unwrap();
  let ix:BTreeMap<_,_>=b.iter().enumerate().map(|(i,p)|(key(*p),i)).collect();assert_eq!(ix.len(),a.len());assert_eq!(b.len(),a.len());
  let order=a.iter().map(|v|ix[&key(*v)]).collect::<Vec<_>>();let bw=&dst.rig.imported_weights[part];
  let names=|s:&Scene,v:&sculta_core::rig::VertexSkin|{let mut n=BTreeMap::new();for (&j,&w) in v.joints.iter().zip(&v.weights){if w>0.{*n.entry(s.rig.bones[j as usize].name.clone()).or_insert(0f64)+=f64::from(w);}}n};
  let mut rows=Vec::new();for (i,&j) in order.iter().enumerate() {
   let nx=names(src,&aw[i]);let ny=names(dst,&bw[j]);assert_eq!(nx.keys().collect::<Vec<_>>(),ny.keys().collect::<Vec<_>>());
   for (k,w) in &nx{wm=wm.max((w-ny[k]).abs())}
   assert!(nx.len() <= spec.max_influences);if !spec.bones.is_empty(){assert!(nx.keys().all(|n|spec.bones.contains(n)));}
   if src.rig.imported_weights.get(part).is_some_and(|r| names(src,&r[i])!=nx){changed+=1;}
   rows.push(nx);
  }
  named_dump.insert(part.clone(),rows);
  if let Some(f)=&mut dump {f.write_all(&(part.len() as u16).to_le_bytes()).unwrap();f.write_all(part.as_bytes()).unwrap();f.write_all(&(a.len() as u32).to_le_bytes()).unwrap();for p in &a{vector(f,*p)}}
  let start=skin_part_positions(&src.rig,&src.anim,part,&a,&ta,0.).unwrap().unwrap();
  if spec.method!=WeightMethod::Imported {proc+=1;proc_samples+=a.len()*61;}
  for frame in 0..61{
   let t=frame as f64/24.;let x=skin_part_positions(&src.rig,&src.anim,part,&a,&ta,t).unwrap().unwrap();
   let y=skin_part_positions(&dst.rig,&dst.anim,part,&b,&tb,t).unwrap().unwrap();
   for (i,&j) in order.iter().enumerate(){if let Some(f)=&mut dump{vector(f,x[i]);}let d=|p:[f64;3],q:[f64;3]|(0..3).map(|c|(p[c]-q[c]).powi(2)).sum::<f64>().sqrt();
    worst=worst.max(d(x[i],y[j]));travel=travel.max(d(x[i],start[i]));samples+=1;}
  }
 }
 assert_eq!(proc,5);assert!((variant=="gear" || changed>100) && samples>500_000 && proc_samples>30_000);
 assert!(worst<2e-5 && wm<=1e-6 && travel>0.5, "{variant}, {worst}, {wm}, {travel}");
 if let Some(path)=std::env::var_os("SCULTA_R11B_REFERENCES"){
  std::fs::write(std::path::Path::new(&path).join(format!("{variant}-weights.json")),serde_json::to_vec(&named_dump).unwrap()).unwrap();
 }
 println!("R11B {variant}: 61 frames parts={} procedural_parts={proc} native_samples={samples} procedural_samples={proc_samples} newly_bound_rows={changed} max_position_error_m={worst:.10} max_named_weight_error={wm:.10} actual_motion_m={travel:.7}",src.rig.skins.len());
}
#[test]
fn full_body_native_rows_preserve_procedural_gait_and_baked_sparse_cue() {
 let raw=actor(PLAIN);let cue=actor(CUE);
 let flat=raw.export_scene_glb_bytes(true).unwrap();let (layered,rep)=overlay_take::bake(&cue,24).unwrap();assert_eq!(rep.frames,61);
 assert_eq!(raw.rig, cue.rig);assert!(cue.export_scene_glb_bytes(true).is_err());
 measure(&raw,&reopened(flat),"plain");measure(&cue,&reopened(layered),"signal");
}
#[test]
fn full_body_gear_preserves_intended_rigid_fittings() {
 let src=actor(include_str!("../../../../../examples/imported-rig-weights/walk-rigid-gear.sculta"));
 let flat=src.export_scene_glb_bytes(true).unwrap();measure(&src,&reopened(flat),"gear");
}
#[test]
fn imported_smooth_and_truncation_are_resolved_not_discarded() {
 let mut s=actor(PLAIN);let seg=s.rig.skins.iter().find(|s|s.part=="r_sleeve").unwrap().clone();
 assert!(s.rig.imported_weights.contains_key(&seg.part));
 eval_script(&mut s,Dialect::Pipe,r#"skin(part="r_sleeve", method="imported", smooth=3, max_influences=2)"#).unwrap();
 let spec=s.rig.skins.iter().find(|s|s.part=="r_sleeve").unwrap();assert_eq!(spec.method,WeightMethod::Imported);
 let desired=portable_mesh_weights(&s,spec).unwrap();let g=reopened(s.export_scene_glb_bytes(true).unwrap());let out=&g.rig.imported_weights["r_sleeve"];
 let remap:BTreeMap<_,_>=g.get_part("r_sleeve").unwrap().verts.iter().enumerate().map(|(i,v)|(key(v.to_array()),i)).collect();
 let mut changed=0;for (i,v) in s.get_part("r_sleeve").unwrap().verts.iter().enumerate(){let b=&out[remap[&key(v.to_array())]];let a=&desired[i];
  if s.rig.imported_weights["r_sleeve"][i].weights!=a.weights {changed+=1;}
  assert_eq!(a.weights,b.weights);for k in 0..4{if a.weights[k]>0.{assert_eq!(s.rig.bones[a.joints[k] as usize].name,g.rig.bones[b.joints[k] as usize].name);}}
 }assert!(changed>5);
}
#[test]
fn refuse_unportable_dqs_bind_invalid_topology_dynamic_rest_and_missing_authorship() {
 let s=actor(PLAIN);let si=s.rig.skins.iter().position(|s|s.part=="r_sleeve").unwrap();
 let mut dup=s.clone();let row=&mut dup.rig.imported_weights.get_mut("l_glove").unwrap()[0];row.joints=[1,1,0,0];row.weights=[0.5,0.5,0.,0.];
 assert!(dup.export_scene_glb_bytes(true).unwrap_err().to_string().contains("duplicate positive"));
 let mut nonunit=s.clone();let row=&mut nonunit.rig.imported_weights.get_mut("l_glove").unwrap()[0];row.joints=[1,0,0,0];row.weights=[0.999995,0.,0.,0.];
 assert!(nonunit.export_scene_glb_bytes(true).unwrap_err().to_string().contains("normalized"));
 let mut bad=s.clone();bad.rig.skins[si].skinning=SkinMode::Dqs;assert!(bad.export_scene_glb_bytes(true).unwrap_err().to_string().contains("DQS"));
 let mut disconnected=s.clone();disconnected.rig.bones.last_mut().unwrap().parent=None;
 assert!(disconnected.export_scene_glb_bytes(true).unwrap_err().to_string().contains("connected skeleton root"));
 let mut keyed=s.clone();keyed.anim.set_key("r_sleeve",sculta_core::anim::AnimProp::Pos,1.,[1.,0.,0.],"linear");
 assert!(keyed.export_scene_glb_bytes(true).unwrap_err().to_string().contains("post-skin"));
 let mut parent=s.clone();parent.anim.parents.insert("r_sleeve".into(),"floor".into());parent.anim.set_key("floor",sculta_core::anim::AnimProp::Rot,1.,[0.,0.,20.],"linear");
 assert!(parent.export_scene_glb_bytes(true).unwrap_err().to_string().contains("post-skin"));
 let mut bad=s.clone();bad.rig.skins[si].bones=vec!["head".into()];assert!(bad.export_scene_glb_bytes(true).is_err());
 let mut bad=s.clone();bad.vertex_cache.set_track("r_sleeve",24.,0.,vec![vec![]]);assert!(bad.export_scene_glb_bytes(true).unwrap_err().to_string().contains("animated rest geometry"));
 let mut bad=actor(CUE);bad.anim.set_key("pelvis",sculta_core::anim::AnimProp::Scale,1.,[1.,2.,1.],"linear");assert!(overlay_take::bake(&bad,24).is_err());
 let mut bad=s.clone();bad.rig.imported_weights.remove("r_sleeve");assert!(eval_script(&mut bad,Dialect::Pipe,"skin(part=\"r_sleeve\",method=\"imported\")").unwrap_err().contains("no imported artist"));
}
#[test]
fn shared_instance_bindings_do_not_overwrite_each_other_or_an_unbound_instance() {
 use sculta_core::{instancing::Trs,primitives::make_box,rig::BoneSpec};
 let mut s=Scene::new();s.add_instances_indexed("strap",make_box(0.2,0.1,0.3,1),vec![Trs::IDENTITY;3],None).unwrap();
 s.rig.add_bone(BoneSpec{name:"first".into(),parent:None,head:[0.;3],tail:Some([0.,0.,1.])}).unwrap();
 s.rig.add_bone(BoneSpec{name:"second".into(),parent:Some("first".into()),head:[0.,0.,1.],tail:Some([1.,0.,1.])}).unwrap();
 eval_script(&mut s,Dialect::Pipe,"skin(part=\"strap_0\",bones=[\"first\"],max_influences=1)\nskin(part=\"strap_1\",bones=[\"second\"],max_influences=1)").unwrap();
 let bytes=s.export_scene_glb_bytes(true).unwrap();let end=20+u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
 let g:serde_json::Value=serde_json::from_slice(&bytes[20..end]).unwrap();let mut mi=Vec::new();
 for n in ["strap_0","strap_1","strap_2"]{let node=g["nodes"].as_array().unwrap().iter().find(|x|x["name"]==n).unwrap();mi.push(node["mesh"].as_u64().unwrap() as usize);}
 assert_ne!(mi[0],mi[1]);assert_ne!(mi[0],mi[2]);assert_ne!(mi[1],mi[2]);
 let attr=|i|&g["meshes"][i]["primitives"][0usize]["attributes"];
 let aa=attr(mi[0]);let ab=attr(mi[1]);let ac=attr(mi[2]);assert_eq!(aa["POSITION"],ab["POSITION"]);assert_eq!(ab["POSITION"],ac["POSITION"]);
 assert_ne!(aa["JOINTS_0"],ab["JOINTS_0"]);assert!(ac.get("JOINTS_0").is_none());
 let mut o=Scene::new();o.insert_asset("instances.glb",bytes);o.import_glb_rigged_with_anim("instances.glb",Some(true),None).unwrap();
 for (part,joint) in [("strap_0","first"),("strap_1","second")] {
  for v in &o.rig.imported_weights[part] {assert_eq!(v.weights,[1.,0.,0.,0.]);assert_eq!(o.rig.bones[v.joints[0] as usize].name,joint);}
 }
}
#[test]
fn scene_units_and_yup_do_not_change_physical_binding_rows() {
 let mut s=actor(PLAIN);
 s.unit=sculta_core::units::Unit::Centimeter;
 let mut cued=actor(CUE);cued.unit=s.unit;
 let (_,audit)=overlay_take::bake(&cued,24).expect("centimetre portable native take");
 assert_eq!(audit.checked_skinned_vertices,9074);assert_eq!(audit.frames,61);
 for yup in [true,false] {
  let bytes=s.export_scene_glb_bytes(yup).unwrap();let mut reopened=Scene::new();reopened.unit=s.unit;
  reopened.insert_asset("cm.glb",bytes);reopened.import_glb_rigged_with_anim("cm.glb",Some(yup),Some("sculta")).unwrap();
  for spec in &s.rig.skins {
   let desired=portable_mesh_weights(&s,spec).unwrap();let rows=&reopened.rig.imported_weights[&spec.part];
   let dst=&reopened.get_part(&spec.part).unwrap().verts;
   assert_eq!(dst.len(),desired.len());let mut used=vec![false;dst.len()];
   for (i,p) in s.get_part(&spec.part).unwrap().verts.iter().enumerate(){
    // Independent nearest physical correspondence (in metres), not the exporter's hash.
    let raw=p.to_array();let mut hits=dst.iter().enumerate().filter(|(_,v)|{
     let q=v.to_array();(0..3).map(|a|((raw[a]-q[a])*0.01).powi(2)).sum::<f64>() < 1e-15
    }).map(|(j,_)|j);
    let j=hits.next().unwrap_or_else(||panic!("missing physical cm bind: {}, yup={yup}, raw={raw:?}, first={:?}",spec.part,dst[0]));
    assert!(hits.next().is_none());assert!(!std::mem::replace(&mut used[j],true));
    let a=&desired[i];let b=&rows[j];
    for j in 0..4{assert!((a.weights[j]-b.weights[j]).abs()<1e-6);if a.weights[j]>0.{assert_eq!(s.rig.bones[a.joints[j]as usize].name,reopened.rig.bones[b.joints[j]as usize].name);}}}
  }
 }
}
