//! Public native quality budgets, including same scene, actual PNG dimensions and rejection paths.
use std::{fs,path::PathBuf,process::{Command,Output},time::{SystemTime,UNIX_EPOCH}};
struct Temp(PathBuf);
impl Temp {
 fn new()->Self {
  let p=std::env::temp_dir().join(format!("sculta-quality-{}-{}",std::process::id(),SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
  fs::create_dir(&p).unwrap();
  fs::write(p.join("view.sculta"),"piece = box(2,2,1,at=(0,0,0)) | mat(\"stone\",color=(0.7,0.45,0.25),roughness=0.6)\ncamera(eye=(4,-6,4),target=(0,0,0),fov=38)\nsun(dir=(-1,1,-2),intensity=1.7)\nsky(strength=0.5)\n").unwrap();
  fs::write(p.join("look.json"),r#"{"version":1,"sun":{"radius_deg":2,"samples":24}}"#).unwrap();
  Self(p)
 }
 fn run(&self,args:&[&str])->Output {Command::new(env!("CARGO_BIN_EXE_sculta")).current_dir(&self.0).args(args).output().unwrap()}
 fn ok(&self,args:&[&str])->Output {let o=self.run(args);assert!(o.status.success(),"{args:?} {}",String::from_utf8_lossy(&o.stderr));o}
 fn reject(&self,args:&[&str],why:&str){let o=self.run(args);assert!(!o.status.success() && String::from_utf8_lossy(&o.stderr).contains(why),"{args:?}: {}",String::from_utf8_lossy(&o.stderr))}
 fn dims(&self,name:&str)->(usize,usize){let im=fs::read(self.0.join(name)).unwrap();(u32::from_be_bytes(im[16..20].try_into().unwrap()) as usize,u32::from_be_bytes(im[20..24].try_into().unwrap()) as usize)}
}
impl Drop for Temp {fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
#[test]
fn actual_output_sizes_and_quality_report_are_real(){
 let d=Temp::new();
 for (tier,width,height,aa,sun) in [("mobile",640,320,1,4),("balanced",960,480,1,8),("cinematic",1000,500,2,16)]{
   let out=format!("{tier}.png");
   let o=d.ok(&["render","--scene","--lit","--optics","look.json","--quality",tier,"--width","1000","--height","500","--out",&out,"view.sculta"]);
   assert_eq!(d.dims(&out),(width,height));
   let stderr=String::from_utf8(o.stderr).unwrap();
   let row=stderr.lines().find_map(|l|l.strip_prefix("SCULTA_QUALITY ")).unwrap();
   let v:serde_json::Value=serde_json::from_str(row).unwrap();
   assert_eq!(v["width"],width);assert_eq!(v["height"],height);assert_eq!(v["aa"],aa);
   assert_eq!(v["subsamples"],width*height*aa*aa);assert_eq!(v["expanded_triangles_upper_bound"],12);
   assert_eq!(v["effects"]["sun_samples"],sun);
   assert_eq!(v["effects"]["sun_radius_deg"],if tier=="mobile"{0.0}else{2.0});
 }
 // No flag retains the original requested dimensions, AA and sidecar. Source is never edited.
 assert!(fs::read_to_string(d.0.join("look.json")).unwrap().contains("\"samples\":24"));
}
#[test]
fn mode_and_budgets_fail_before_writing(){
 let d=Temp::new();
 d.reject(&["render","--scene","--lit","--quality","wrong","--out","bad.png","view.sculta"],"E_QUALITY");
 d.reject(&["render","--scene","--lit","--engine","pt","--quality","mobile","--out","bad.png","view.sculta"],"--quality requires");
 d.reject(&["render","--scene","--lit","--quality","mobile","--frames","0..1200","--out","bad.png","view.sculta"],"E_QUALITY_FRAMES");
 let mut scene=fs::read_to_string(d.0.join("view.sculta")).unwrap();
 for i in 0..8{scene+=&format!("sun(name=\"extra{i}\",dir=(1,1,-2),intensity=1)\n")}
 fs::write(d.0.join("over.sculta"),scene).unwrap();
 d.reject(&["render","--scene","--lit","--quality","mobile","--out","bad.png","over.sculta"],"E_QUALITY_BUDGET");
 assert!(!d.0.join("bad.png").exists());
}
#[test]
fn framed_rgb_pipe_matches_effective_dimensions_without_status_on_stdout(){
 let d=Temp::new();
 let o=d.ok(&["render","--scene","--lit","--quality","mobile","--width","700","--height","350","--frames","4..5","--fps","24","--pipe","view.sculta"]);
 assert_eq!(o.stdout.len(),640*320*3*2);
 assert!(String::from_utf8_lossy(&o.stderr).contains("SCULTA_QUALITY "));
}
