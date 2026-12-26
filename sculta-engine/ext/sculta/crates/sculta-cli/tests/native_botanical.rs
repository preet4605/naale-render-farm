//! Native public botanical scene generation and actual profile/GLB proof.
use std::{fs,path::PathBuf,process::{Command,Output},time::{SystemTime,UNIX_EPOCH}};
struct Temp(PathBuf);
impl Temp {
 fn new()->Self {let p=std::env::temp_dir().join(format!("sculta-plant-{}-{}",std::process::id(),SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));fs::create_dir(&p).unwrap();Self(p)}
 fn put(&self,s:&str,text:&str){fs::write(self.0.join(s),text).unwrap()}
 fn run(&self,args:&[&str])->Output{Command::new(env!("CARGO_BIN_EXE_sculta")).current_dir(&self.0).args(args).output().unwrap()}
 fn ok(&self,args:&[&str])->Output {let o=self.run(args);assert!(o.status.success(),"{args:?} {}",String::from_utf8_lossy(&o.stderr));o}
 fn fail(&self,args:&[&str],msg:&str){let o=self.run(args);assert!(!o.status.success()&&String::from_utf8_lossy(&o.stderr).contains(msg),"{args:?}: {}",String::from_utf8_lossy(&o.stderr))}
 fn bytes(&self,n:&str)->Vec<u8>{fs::read(self.0.join(n)).unwrap()}
}
impl Drop for Temp {fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
const SCENE:&str="plant(name=\"rubber\",species=\"rubber\",height=1.2,width=0.8,seed=42,lod=\"auto\")\ncamera(eye=(1.7,-2.4,1.3),target=(0,0,0.6),fov=32,near=0.01,far=10)\nsun(dir=(-1,1,-2),intensity=2)\nsky(strength=0.5)\n";
#[test]
fn public_real_plant_profiles_are_fixed_and_smaller(){
 let d=Temp::new();d.put("plant.sculta",SCENE);
 let mut last=0u64;let mut leaf_count=None;
 for tier in ["mobile","balanced","cinematic"]{
  let out=format!("{tier}.png");
  let o=d.ok(&["render","--scene","--no-strict","--lit","--quality",tier,"--size","128","--aa","1","--out",&out,"plant.sculta"]);
  let log=String::from_utf8(o.stderr).unwrap();
  let j:serde_json::Value=serde_json::from_str(log.lines().find_map(|l|l.strip_prefix("SCULTA_QUALITY ")).unwrap()).unwrap();
  let p=&j["botanical_plants"][0]; assert_eq!(p["species"],"rubber");assert_eq!(p["lod"],tier);
  let tri=p["source_triangles"].as_u64().unwrap();assert!(tri>last);last=tri;
  if let Some(n)=leaf_count{assert_eq!(p["blades"],n)}else{leaf_count=Some(p["blades"].as_u64().unwrap())}
  assert!(p["max_socket_error_m"].as_f64().unwrap()<1e-4);
  assert_eq!(j["expanded_triangles_upper_bound"],tri);
  let data=d.bytes(&out);assert_eq!(&data[..8],b"\x89PNG\r\n\x1a\n");
  let frame=sculta_tex::png::decode_png(&data,128*128).unwrap();
  assert_eq!(frame.width,128);assert_eq!(frame.height,128);
  let greens=frame.data.chunks_exact(4).filter(|p|p[1]>p[0]&&p[1]>p[2]).count();
  assert!(greens>64,"plant failed to appear in the actual native image");
 }
 let o=d.ok(&["render","--scene","--no-strict","--lit","--quality","mobile","--size","128","--aa","1","--out","repeat.png","plant.sculta"]);
 assert!(!o.stderr.is_empty());assert_eq!(d.bytes("mobile.png"),d.bytes("repeat.png"));
 d.put("forced.sculta",&SCENE.replace("lod=\"auto\"","lod=\"cinematic\""));
 let o=d.ok(&["render","--scene","--no-strict","--lit","--quality","mobile","--size","128","--aa","1","--out","capped.png","forced.sculta"]);
 assert!(String::from_utf8_lossy(&o.stderr).contains("\"lod\":\"mobile\""));
 assert_eq!(d.bytes("mobile.png"),d.bytes("capped.png"));
}
#[test]
fn explicit_visual_intent_and_ownership_fail_closed(){
 let d=Temp::new();d.put("plant.sculta",SCENE);
 d.fail(&["render","--scene","--strict","--lit","--out","bad.png","plant.sculta"],"E_PLANT_VISUAL");
 d.put("bad.sculta",&SCENE.replace("seed=42","seed=42.5"));
 d.fail(&["render","--scene","--no-strict","--lit","--out","bad.png","bad.sculta"],"E_PLANT_SEED");
 d.put("collision.sculta",&format!("rubber_leaves = box(1,1,1)\n{SCENE}"));
 d.fail(&["render","--scene","--no-strict","--lit","--out","bad.png","collision.sculta"],"E_PLANT_OWNERSHIP");
 assert!(!d.0.join("bad.png").exists())
}
#[test]
fn static_editable_plant_glb_has_real_mesh_uv_materials_and_no_alpha_cards(){
 let d=Temp::new();d.put("plant.sculta",SCENE);
 d.ok(&["eval","--scene","--no-strict","--out","plant.glb","plant.sculta"]);
 let b=d.bytes("plant.glb");assert_eq!(&b[0..4],b"glTF");
 let n=u32::from_le_bytes(b[12..16].try_into().unwrap()) as usize;
 let j:serde_json::Value=serde_json::from_slice(&b[20..20+n]).unwrap();
 let meshes=j["meshes"].as_array().unwrap();assert!(meshes.len()>=2);
 let mats=j["materials"].as_array().unwrap();
 let leaf=mats.iter().find(|m|m["name"]=="botanical_leaf").unwrap();
 assert_eq!(leaf["doubleSided"],true);assert_ne!(leaf["alphaMode"],"MASK");
 let has_uv=meshes.iter().flat_map(|m|m["primitives"].as_array().unwrap()).any(|p|p["attributes"]["TEXCOORD_0"].is_number());
 assert!(has_uv);
}

#[test]
fn actual_botanical_family_uses_r2_collision_aware_placements(){
 let d=Temp::new();
 d.put("group.sculta",r#"ground=box(8,8,0.2,z0=-0.2)
road=box(8,1.2,0.06,z0=0)
plant(name="tuft",species="grass",height=0.42,width=0.36,at=(-15,-15,0),seed=10,lod="auto")
planted=scatter_mesh(on="ground",part="tuft",name="tufts",count=8,density=2,collision=true,plant=true,clearance=0.12,normal_align=0,tilt=0,avoid=["road"],seed=18,attempts=2000)
camera(eye=(9,-12,9),target=(0,0,0),fov=36,far=40)
sun(dir=(1,-1,-2),intensity=2)
sky(strength=0.7)
"#);
 let o=d.ok(&["render","--scene","--no-strict","--lit","--quality","mobile","--size","192","--aa","1","--out","garden.png","group.sculta"]);
 let stderr=String::from_utf8(o.stderr).unwrap();
 let quality:serde_json::Value=serde_json::from_str(stderr.lines().find_map(|l|l.strip_prefix("SCULTA_QUALITY ")).unwrap()).unwrap();
 assert_eq!(quality["placed_nodes"],11);
 assert!(quality["expanded_triangles_upper_bound"].as_u64().unwrap()>quality["unique_triangles_upper_bound"].as_u64().unwrap());
 d.ok(&["eval","--scene","--no-strict","--out","garden-a.glb","group.sculta"]);
 d.ok(&["eval","--scene","--no-strict","--out","garden-b.glb","group.sculta"]);
 assert_eq!(d.bytes("garden-a.glb"),d.bytes("garden-b.glb"));
}
