//! Exact public CLI checks: standalone animated native rigs/sets and flexible production authoring.
use serde_json::{json,Value};
use std::{fs,path::{Path,PathBuf},process::Command,sync::atomic::{AtomicU64,Ordering}};
static COUNT:AtomicU64=AtomicU64::new(0);
struct Scratch(PathBuf);
impl Scratch{
 fn new()->Self{let p=std::env::temp_dir().join(format!("sculta-authoring-cli-{}-{}",std::process::id(),COUNT.fetch_add(1,Ordering::Relaxed)));fs::create_dir(&p).unwrap();Self(p)}
 fn at(&self,name:&str)->String{self.0.join(name).to_str().unwrap().to_owned()}
 fn copy(&self,name:&str,bytes:&[u8])->String{let p=self.at(name);fs::write(&p,bytes).unwrap();p}
 fn json(&self,name:&str,value:&Value)->String{self.copy(name,&serde_json::to_vec(value).unwrap())}
}
impl Drop for Scratch{fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
fn ok(args:&[&str])->Value{
 let x=Command::new(env!("CARGO_BIN_EXE_sculta")).arg("animation").args(args).output().unwrap();
 assert!(x.status.success(),"{:?}\n{}\n{}",args,String::from_utf8_lossy(&x.stdout),String::from_utf8_lossy(&x.stderr));
 serde_json::from_slice(&x.stdout).unwrap()
}
fn fails(args:&[&str],expected:&str){
 let x=Command::new(env!("CARGO_BIN_EXE_sculta")).arg("animation").args(args).output().unwrap();
 assert!(!x.status.success(),"unexpected success: {:?}",args);assert!(String::from_utf8_lossy(&x.stderr).contains(expected),"{}",String::from_utf8_lossy(&x.stderr));
}
fn asset(n:&str)->PathBuf{Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/animation-production").join(n)}
fn read(p:&str)->Value{serde_json::from_slice(&fs::read(p).unwrap()).unwrap()}
#[test]
fn actual_composed_stage_preserves_camera_and_floor_across_selective_placement_and_resumes(){
 let d=Scratch::new();let s=asset("sets/signal-desk-cast.json");let edits=asset("sets/signal-desk-cast-reposition.json");let s=s.to_str().unwrap();
 let i=ok(&["set","inspect",s]);assert_eq!(i["ready_rigs"],1);assert_eq!(i["native_parts"],66);
 let out=d.at("with-actor.json");let r=ok(&["set","revise",s,edits.to_str().unwrap(),"--out",&out]);assert_eq!(r["revision"],json!([1,2]));
 let reject=d.at("do-not-drop-actor.sculta");fails(&["set","scene",s,"--frame","22","--out",&reject],"E_SET_COMPOSITE_EXPORT");assert!(!Path::new(&reject).exists());
 let a=ok(&["set","render",s,"--frame","22","--width","96","--height","64","--out",&d.at("a.png")]);
 let b=ok(&["set","render",&out,"--frame","22","--width","96","--height","64","--out",&d.at("b.png")]);
 assert_eq!(a["layout"],b["layout"]);assert_eq!(a["native_camera"],b["native_camera"]);
 assert_eq!(a["native_parts"],77);
 let (x,y)=(&a["actor_placements"][0],&b["actor_placements"][0]);
 assert_eq!(x["mode"],"native_skinned_sample_no_live_merge");assert_eq!(x["parts"].as_array().unwrap().len(),21);
 assert_eq!(x["flat_support"]["resolved_mesh_bottom_z_m"],0.05);
 assert!((y["posed_aabb_z_up_m"][0][0].as_f64().unwrap()-x["posed_aabb_z_up_m"][0][0].as_f64().unwrap()-0.27).abs()<1e-7);
 assert_ne!(fs::read(d.at("a.png")).unwrap(),fs::read(d.at("b.png")).unwrap());
 let dir=d.at("sequence");let c=["set","sequence",s,"--start","20","--end","23","--width","96","--height","64","--out",&dir];
 let a=ok(&c);let b=ok(&c);assert_eq!(a["rendered"],3);assert_eq!(b["resumed"],3);assert_eq!(a["seal"],b["seal"]);
 let mut bad=read(s);bad["actors"][0]["ground"]["contact_meshes"]=json!(["invented_sole"]);
 let illegal=d.json("invented.json",&bad);fails(&["set","inspect",&illegal],"E_SET_SUPPORT_MESH");
}
#[test]
fn actual_portable_voice_and_flexible_edit_still_cannot_bypass_the_protected_retake(){
 let d=Scratch::new();let base=d.at("base.json");ok(&["production","init","--author","public CLI proof","--out",&base]);
 let wav=asset("voices/fixtures/spare_key.wav");let alignment=asset("voices/fixtures/spare_key.alignment.json"); let voice=d.at("voice.json");
 ok(&["production","prepare-voice",wav.to_str().unwrap(),alignment.to_str().unwrap(),"--out",&voice]);
 let p=read(&base);let mut shots=p["shots"].as_array().unwrap().clone();let mut split=shots[1].clone();
 shots[1]["end"]=json!(228);split["id"]=json!("key_close");split["start"]=json!(228);shots.insert(2,split);
 let mut line=p["dialogue"][0].clone();line["prepared"]=read(&voice);
 let edits=d.json("edits.json",&json!({"expected_revision":1,"operations":[{"op":"replace_timeline","shots":shots,"frame_count":516,"performance_cuts":[144,336],"release_frame":250},{"op":"set_dialogue","line":line}]}));
 let authored=d.at("authored.json");let r=ok(&["production","author",&base,&edits,"--out",&authored]);assert_eq!(r["result"]["editorial_cut_points"][1],json!([144,228,336]));
 let audio=ok(&["production","audio",&authored,"--out",&d.at("audio")]);
 let line=audio["cues"]["cues"].as_array().unwrap().iter().find(|c|c["id"]=="kept_it").unwrap();assert_eq!(line["text"],"Take the spare key.");
 let r=d.at("retake.json");ok(&["production","retake",&authored,"--expect","2","--delay-release","8","--out",&r]);
 let cmp=ok(&["production","compare",&authored,&r,"--delay-release","8"]);assert_eq!(cmp["pinned_cuts"],json!([144,228,336]));
 fails(&["production","compare",&base,&r,"--delay-release","8"],"E_SCOPE_LOCK");assert_eq!(read(&base),p);
}
