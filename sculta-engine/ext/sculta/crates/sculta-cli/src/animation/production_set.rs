//! Reusable agent-authored native stage composition, independent of the key-transfer pilot.
use super::{count,get_count,pos,read_flags,require,store,render as native,production_design::{Design,Part,EffectCue},
    motion::V,production_rig::{prepare_for_stage,StageRig},production_project::{Shot,View},production_tracks::{Tracks,Bus}};
use sculta_core::Scene;
use super::{production_vfx::VfxCue, production_vfx_host::{self as fx, LookRetake, PartMotion, Timeline}, production_vfx_publish::VfxOutput};
use sculta_core::lit_render::{render_lit_png_bytes_ctx,render_lit_vfx_png_bytes_ctx,LitRenderContext,LitRenderOptions,VfxPrimitive};
use serde::{Deserialize,Serialize};
use serde_json::{json,Value};
use std::{collections::BTreeSet,fmt::Write,path::Path,fs};

#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Viewport {eye:V,target:V,fov:f64}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Sun {direction:V,rgb:[u8;3],intensity:f64}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Fill {id:String,at:V,rgb:[u8;3],intensity:f64,range_m:f64}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Stage {schema:u32,revision:u32,title:String,frame_count:u32,view:Viewport,sun:Sun,
    #[serde(default)] fills:Vec<Fill>,design:Design,
    #[serde(default,skip_serializing_if="Vec::is_empty")] shots:Vec<Shot>,
    #[serde(default,skip_serializing_if="Vec::is_empty")] actors:Vec<ActorPlacement>,
    #[serde(default,skip_serializing_if="Tracks::is_empty")] audio:Tracks,
    #[serde(default,skip_serializing_if="Vec::is_empty")] motion:Vec<PartMotion>,
    #[serde(default,skip_serializing_if="Vec::is_empty")] visual_fx:Vec<VfxCue>,
}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct ActorPlacement {id:String,document:Value,take:String,start_frame:u32,anchor_m:V,yaw_deg:f64,
    #[serde(default,skip_serializing_if="Option::is_none")] ground:Option<FlatSupport>}
#[derive(Clone,Debug,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct FlatSupport {plane_y_m:f64,contact_meshes:Vec<String>,max_adjust_m:f64}
const FPS:u32=24;
const MAX_SET_BYTES:usize=6_500_000;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {expected_revision:u32,operations:Vec<Edit>}
#[derive(Deserialize)]
#[serde(tag="op",rename_all="snake_case",deny_unknown_fields)]
enum Edit {PutPart{part:Part},DropPart{id:String},ReplaceEffects{effects:Vec<EffectCue>},SetView{view:Viewport},SetLights{sun:Sun,fills:Vec<Fill>},
    ReplaceMotion{motion:Vec<PartMotion>},ReplaceVisualFx{visual_fx:Vec<VfxCue>},
    ReplaceCameras{shots:Vec<Shot>},PutActor{actor:ActorPlacement},DropActor{id:String},ReplaceAudio{audio:Tracks}}
fn scalar(v:f64,a:f64,b:f64)->bool{v.is_finite()&&(a..=b).contains(&v)}
fn sid(s:&str)->bool{(1..=28).contains(&s.len())&&s.as_bytes()[0].is_ascii_lowercase()&&s.bytes().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()||b==b'_')}
fn coord(p:V)->String{format!("({:.6},{:.6},{:.6})",p[0],-p[2],p[1])}
fn rgb(p:[u8;3])->String{format!("({:.6},{:.6},{:.6})",f64::from(p[0])/255.,f64::from(p[1])/255.,f64::from(p[2])/255.)}
impl Stage {
 fn check(&self)->Result<(),String>{
   if self.schema!=1||self.revision==0||!(1..=720).contains(&self.frame_count)||self.title.trim().is_empty()||self.title.len()>140||self.title.chars().any(char::is_control){return Err("E_SET_CONTRACT: schema, revision, title or timing".into());}
   if self.design.parts.is_empty(){return Err("E_SET_EMPTY: at least one real staged solid needed".into());}
   if !self.view.eye.into_iter().chain(self.view.target).all(|v|scalar(v,-35.,35.))
      || self.view.eye[1]<0.3 || (self.view.eye[0]-self.view.target[0]).hypot(self.view.eye[2]-self.view.target[2])<0.25 || !scalar(self.view.fov,18.,95.){
      return Err("E_SET_CAMERA: camera must see a point from a valid lens and world position".into());
   }
   if !self.sun.direction.into_iter().all(|v|scalar(v,-1.,1.)) || self.sun.direction.iter().map(|v|v*v).sum::<f64>()<0.01||!scalar(self.sun.intensity,0.,12.)||self.fills.len()>8{
      return Err("E_SET_SUN: directional source or light count invalid".into());
   }
   let mut set=BTreeSet::new();
   for f in &self.fills{
      if !sid(&f.id)||!set.insert(&f.id)||!f.at.into_iter().all(|x|scalar(x,-14.,14.))||!scalar(f.at[1],0.25,12.)||!scalar(f.intensity,0.,45.)||!scalar(f.range_m,0.5,12.){
         return Err(format!("E_SET_LIGHT: explicit bounded light {} required",f.id));
      }
   }
   if self.actors.len()>3{return Err("E_SET_CAST_BUDGET: at most three separately staged native actor samples".into());}
   let mut cast=BTreeSet::new();
   for a in &self.actors {
       if !sid(&a.id)||!cast.insert(&a.id)||a.start_frame>=self.frame_count||!matches!(a.take.as_str(),"source"|"base"|"layered")
          || !scalar(a.anchor_m[0],-12.,12.) || !scalar(a.anchor_m[1],0.05,9.) || !scalar(a.anchor_m[2],-12.,12.) || !scalar(a.yaw_deg,-180.,180.) {
          return Err(format!("E_SET_CAST: bounded location, distinct ID and known take required for {}",a.id));
       }
       if let Some(g)=&a.ground {
          let names=g.contact_meshes.iter().collect::<BTreeSet<_>>();
          if !scalar(g.plane_y_m,0.,9.)||!scalar(g.max_adjust_m,0.005,0.16)||!(1..=6).contains(&g.contact_meshes.len())
             || names.len()!=g.contact_meshes.len()||g.contact_meshes.iter().any(|n|!sid(n)){
             return Err(format!("E_SET_SUPPORT: finite plane and explicit distinct structural support meshes for {}",a.id));
          }
       }
   }
   let mut names=BTreeSet::new();let mut end=0;
   if self.shots.len()>12{return Err("E_SET_SHOT_BUDGET: at most twelve editorial cameras".into());}
   for s in &self.shots {
       if !sid(&s.id)||!names.insert(&s.id)||s.start!=end||s.end>self.frame_count||s.end.saturating_sub(s.start)<12
           || s.purpose.trim().is_empty()||s.purpose.len()>200||s.purpose.chars().any(char::is_control)||s.waypoints.len()>6 {
           return Err("E_SET_CAMERA_TRACK: gap, invalid ID or span".into());
       }
       let mut last=s.start;
       for k in &s.waypoints{if k.frame<last.saturating_add(3)||k.frame.saturating_add(3)>=s.end{return Err("E_SET_CAMERA_TRACK: unordered or out-of-range camera key".into());}last=k.frame;}
       let mut prev:Option<V>=None;
       for n in s.start..s.end {
           let v=s.view(n);
           if !viewport(&v){return Err("E_SET_CAMERA_TRACK: stage camera path exits a numeric limit".into());}
           if let Some(at)=prev {let d:V=std::array::from_fn(|i|v.eye[i]-at[i]);if d[0].hypot(d[1]).hypot(d[2])>0.6{return Err("E_SET_CAMERA_TRACK: within-shot camera position discontinuity".into());}}
           prev=Some(v.eye);
       }
       end=s.end;
   }
   if !self.shots.is_empty()&&end!=self.frame_count{return Err("E_SET_CAMERA_TRACK: cameras must cover the complete animation".into());}
   self.audio.validate(self.frame_count,FPS)?;
   if self.audio.faders.iter().any(|f|f.bus!=Bus::Room){return Err("E_SET_AUDIO_BUS: standalone sets have room and imported sample inserts, not automatic key or footfall cues".into());}
   self.design.validate_standalone(self.frame_count)?;
   fx::check(&self.design,&self.motion,&self.visual_fx,self.frame_count)
 }
 fn visual_timeline(&self)->Result<Timeline,String>{
   Timeline::new(&self.design,&self.motion,&self.visual_fx,self.frame_count)
 }
 fn cast(&self)->Result<Vec<(&ActorPlacement,StageRig)>,String>{
    self.actors.iter().map(|a|{
       let raw=serde_json::to_vec(&a.document).map_err(|e|e.to_string())?;
       Ok((a,prepare_for_stage(&raw,&a.take)?))
    }).collect()
 }
 fn staged(&self,n:u32,cast:&[(&ActorPlacement,StageRig)])->Result<(Scene,Value),String>{
    let (code,d)=self.frame(n)?;let mut s=native::native(&code,n)?;let mut actors=Vec::new();
    for (a,rig) in cast{
       if n<a.start_frame {continue;}
       let f=((u64::from(n-a.start_frame)*u64::from(rig.fps()))/u64::from(FPS)).min(u64::from(rig.frame_count()-1)) as u32;
       let [x,y,z]=a.anchor_m;
       let mut row=rig.place_sample(&mut s,f,&a.id,[x,-z,y],a.yaw_deg)?;
       let names=row["parts"].as_array().ok_or("E_SET_CAST_DEFORM: missing actor meshes")?.iter()
           .map(|p|p.as_str().ok_or("E_SET_CAST_DEFORM: bad named mesh").map(str::to_owned)).collect::<Result<Vec<_>,_>>()?;
       let bounds=|host:&Scene|->Result<[V;2],String>{
          let mut lo=[f64::INFINITY;3];let mut hi=[f64::NEG_INFINITY;3];
          for id in &names{let m=host.get_part(id).map_err(|e|e.to_string())?;
              for vertex in &m.verts{for (i,v) in [vertex.x,vertex.y,vertex.z].into_iter().enumerate(){lo[i]=lo[i].min(v);hi[i]=hi[i].max(v);}}}
          if !lo[2].is_finite(){return Err("E_SET_CAST_DEFORM: no finite posed mesh vertices".into());}Ok([lo,hi])
       };
       if let Some(g)=&a.ground {
           // Explicit flat support of actual skinned sole geometry. This is not a no-slip gait solver.
           let mut lower=f64::INFINITY;
           for n in &g.contact_meshes{
              let id=format!("{}__{}",a.id,n);
              if !names.contains(&id){return Err(format!("E_SET_SUPPORT_MESH: {id} is not part of the placed actor"));}
              let m=s.get_part(&id).map_err(|e|e.to_string())?;
              for vertex in &m.verts{lower=lower.min(vertex.z);}
           }
           let rise=g.plane_y_m-lower;
           if !rise.is_finite()||rise.abs()>g.max_adjust_m{return Err(format!("E_SET_SUPPORT_OFFSET: {} needs {:.5} m, outside the allowed flat support correction",a.id,rise));}
           s.with_transaction(|stage|->Result<(),String>{
               for id in &names {
                   let mut mesh=stage.get_part(id).map_err(|e|e.to_string())?.as_ref().clone();
                   for vertex in &mut mesh.verts{vertex.z+=rise;}
                   stage.set_part(id,mesh).map_err(|e|e.to_string())?;
               }
               Ok(())
           })?;
           for j in row["joints"].as_array_mut().ok_or("E_SET_CAST_DEFORM: missing posed skeletal witness")?{
              for v in ["head_m","tail_m"] {if let Some(z)=j[v][2].as_f64(){j[v][2]=json!(z+rise);}}
           }
           if let Some(z)=row["bind_anchor_z_up_m"][2].as_f64(){row["bind_anchor_z_up_m"][2]=json!(z+rise);}
           row["flat_support"]=json!({"plane_y_m":g.plane_y_m,"support_mesh_ids":g.contact_meshes,"vertical_correction_m":rise,"resolved_mesh_bottom_z_m":lower+rise,"not_a_no_slip_solver":true});
       }
       let limit=bounds(&s)?;
       if let Some(g)=&a.ground {if limit[0][2]<g.plane_y_m-0.012{return Err(format!("E_SET_SUPPORT_PENETRATION: non-support geometry below floor for {}",a.id));}}
       row["posed_aabb_z_up_m"]=json!(limit);actors.push(row);
    }
    Ok((s,json!({"layout":d,"actor_placements":actors,"authored_set_dsl_key":store::checksum(code.as_bytes())})))
 }
 fn frame(&self,n:u32)->Result<(String,Value),String>{
   if n>=self.frame_count{return Err("E_SET_FRAME: outside the authored timeline".into());}
   let mut code="units(\"m\")\n".to_owned();
   let design=fx::at_frame(&self.design,&self.motion,n)?;
   code.push_str(&design.sculta_standalone(n)?);
   writeln!(code,"sun(name=\"stage_primary\",dir={},color={},intensity={:.6})",coord(self.sun.direction),rgb(self.sun.rgb),self.sun.intensity).expect("String append");
   for f in &self.fills{writeln!(code,"light(name=\"stage_{}\",at={},color={},intensity={:.6},range={:.6})",f.id,coord(f.at),rgb(f.rgb),f.intensity,f.range_m).expect("String append");}
   if let Some(s)=self.shots.iter().find(|s|(s.start..s.end).contains(&n)) {
      let v=s.view(n);
      writeln!(code,"camera_named(\"stage_view\",eye={},target={},fov={:.6},focus={:.6},fstop={:.6},near=0.04,far=60)",coord(v.eye),coord(v.target),v.fov,v.focus_m,v.fstop).expect("String append");
      if v.roll_deg!=0. {writeln!(code,"key(node=\"stage_view\",t=0,roll={:.6})",v.roll_deg).expect("String append");}
   } else {
      writeln!(code,"camera_named(\"stage_view\",eye={},target={},fov={:.6},near=0.04,far=60)",coord(self.view.eye),coord(self.view.target),self.view.fov).expect("String append");
   }
   code.push_str("cut(0,\"stage_view\")\npost(exposure=1.03,tonemap=\"agx\",bloom=0,vignette=0.08,grain=0,ao=0)\n");
   Ok((code,design.standalone_proof(n)?))
 }
}
fn read<T:for<'a>Deserialize<'a>>(path:&str)->Result<T,String>{
 let v=store::get_file(Path::new(path),MAX_SET_BYTES)?.ok_or("E_SET_INPUT: missing typed JSON file")?;
 serde_json::from_slice(&v).map_err(|e|format!("E_SET_JSON: {e}"))
}
fn revision(base:&Stage,req:Request)->Result<Stage,String>{
    if base.revision!=req.expected_revision{return Err("E_SET_STALE: expected revision does not match".into());}
    if req.operations.is_empty()||req.operations.len()>20{return Err("E_SET_EDIT_COUNT: 1..=20 explicit operations required".into());}
    let mut plan=base.clone();let mut seen=BTreeSet::new();
    for op in req.operations{
       let key=match op{
           Edit::PutPart{part}=>{let k=format!("part/{}",part.id);if let Some(old)=plan.design.parts.iter_mut().find(|v|v.id==part.id){*old=part;}else{plan.design.parts.push(part);}k},
           Edit::DropPart{id}=>{let n=plan.design.parts.iter().position(|v|v.id==id).ok_or_else(||format!("E_SET_PART_MISSING: {id}"))?;plan.design.parts.remove(n);format!("part/{id}")},
           Edit::ReplaceEffects{effects}=>{plan.design.effects=effects;"effects".into()},
           Edit::ReplaceMotion{motion}=>{plan.motion=motion;"motion".into()},
           Edit::ReplaceVisualFx{visual_fx}=>{plan.visual_fx=visual_fx;"visual_fx".into()},
           Edit::SetView{view}=>{plan.view=view;plan.shots.clear();"camera".into()},
           Edit::SetLights{sun,fills}=>{plan.sun=sun;plan.fills=fills;"lights".into()},
           Edit::ReplaceCameras{shots}=>{plan.shots=shots;"camera".into()},
           Edit::PutActor{actor}=>{let k=format!("actor/{}",actor.id);if let Some(p)=plan.actors.iter_mut().find(|a|a.id==actor.id){*p=actor;}else{plan.actors.push(actor);}k},
           Edit::DropActor{id}=>{let idx=plan.actors.iter().position(|a|a.id==id).ok_or_else(||format!("E_SET_ACTOR_MISSING: {id}"))?;plan.actors.remove(idx);format!("actor/{id}")},
           Edit::ReplaceAudio{audio}=>{plan.audio=audio;"audio".into()},
       };
       if !seen.insert(key.clone()){return Err(format!("E_SET_EDIT_CONFLICT: duplicate {key}"));}
    }
    if &plan==base{return Err("E_SET_NOOP: the scene is identical".into());}
    plan.revision=base.revision.checked_add(1).ok_or("E_SET_REVISION: revision overflow")?;
    plan.check()?;Ok(plan)
}
fn viewport(v:&View)->bool{
 v.eye.into_iter().chain(v.target).all(|n|scalar(n,-35.,35.)) && v.eye[1]>=0.25
 && (v.eye[0]-v.target[0]).hypot(v.eye[2]-v.target[2])>=0.24 && scalar(v.fov,18.,95.)
 && scalar(v.fstop,1.2,22.)&&scalar(v.focus_m,0.4,20.)&&scalar(v.roll_deg,-30.,30.)
}
fn render(s:&Scene,ctx:&mut LitRenderContext,w:u32,h:u32,visual:&[VfxPrimitive])->Result<Vec<u8>,String>{
    let opts=LitRenderOptions::default();
    if visual.is_empty(){
       return render_lit_png_bytes_ctx(ctx,s,w as usize,h as usize,1,true,0.,opts).map_err(|e|format!("E_SET_RENDER: {e}"));
    }
    render_lit_vfx_png_bytes_ctx(ctx,s,w as usize,h as usize,1,true,0.,opts,visual)
       .map_err(|e|format!("E_SET_VISUAL_RENDER: {e}"))
}
fn set_audio(p:&Stage,dir:&Path)->Result<Value,String>{
    let n=p.frame_count as usize*2000;let mut a=vec![[0_i32;2];n];let mut cues=Vec::new();
    if p.audio.changes(Bus::Room){
       // Deterministic quiet room tone. No compulsory music or claimed natural ambience.
       for (i,v) in a.iter_mut().enumerate(){let t=i as f64/48_000.;let f=(i.min(n-1-i).min(2400)) as f64/2400.;
          let y=(75.*(std::f64::consts::TAU*58.*t).sin()+23.*(std::f64::consts::TAU*114.*t).sin())*f;*v=[y as i32,(y*0.93) as i32];}
       p.audio.apply_to(Bus::Room,0,FPS,&mut a);
       cues.push(json!({"id":"room","kind":"authored_room","onset_sample":0,"end_sample_exclusive":n}));
    }
    p.audio.inserts_into(&mut a,FPS,&mut cues)?;
    let mut peak=0;let mut wav=Vec::with_capacity(44+n*4);
    wav.extend_from_slice(b"RIFF");wav.extend_from_slice(&((36+n*4)as u32).to_le_bytes());wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());for x in [1_u16,2]{wav.extend_from_slice(&x.to_le_bytes());}
    for x in [48_000_u32,192_000]{wav.extend_from_slice(&x.to_le_bytes());}for x in [4_u16,16]{wav.extend_from_slice(&x.to_le_bytes());}
    wav.extend_from_slice(b"data");wav.extend_from_slice(&((n*4)as u32).to_le_bytes());
    for f in a {for x in f{peak=peak.max(x.abs());if peak>31_000{return Err("E_SET_AUDIO_HEADROOM: lower overlapping gain before rendering".into());}wav.extend_from_slice(&(x as i16).to_le_bytes());}}
    let m=json!({"status":"editable_set_mix_not_auditioned","sample_rate":48_000,"sample_frames":n,"clips":0,"peak_abs_pcm16":peak,"cues":cues});
    store::publish(&dir.join("audio.wav"),&wav,true)?;store::publish(&dir.join("cues.json"),&store::json_bytes(&m)?,true)?;Ok(m)
}
pub fn run(args:&[String])->Result<Value,String>{run_impl(args,false)}
pub fn run_vfx(args:&[String])->Result<Value,String>{
 let op=args.first().map(String::as_str).unwrap_or("schema");
 match op {
    "help"|"schema" if args.len()<=1=>Ok(fx::schema()),
    "inspect"|"sample"|"render"|"sequence"|"retake"=>run_impl(args,true),
    _=>Err("E_VFX_USAGE: see sculta animation vfx schema".into()),
 }
}
fn run_impl(args:&[String],visual_only:bool)->Result<Value,String>{
 let op=args.first().map(String::as_str).unwrap_or("help");
 if op=="help"&&args.len()<=1{return Ok(json!({"status":"local_native_set_authoring","ops":["animation set inspect STAGE.json","animation set revise STAGE.json EDITS.json --out NEW.json","animation set scene STAGE.json --frame N --out FRAME.sculta","animation set render STAGE.json --frame N --width W --height H --out PNG","animation set sequence STAGE.json --start N --end EXCLUSIVE --width W --height H --out DIR","animation set audio STAGE.json --out DIR"],"stage_schema":1,"vfx":"See sculta animation vfx schema for depth-aware timeline cues and a silent native sequence.","limits":"Independent typed stage, PBR parts, timed effects/audio and opt-in baked native actor samples. Keeps original editable rig input, not a retained merged skin. No automatic publication or quality approval."}));}
 let p:Stage=read(pos(args,1,"stage plan")?)?;p.check()?;
 match op{
    "inspect" if args.len()==2=>{
       let cast=p.cast()?;let (s,proof)=p.staged(0,&cast)?;
       let mut result=json!({"status":"native_set_checked_not_approved","stage":p,"native_parts":s.part_names().len(),"layout":proof["layout"],"actor_placements":proof["actor_placements"],"ready_rigs":cast.len()});
       if visual_only||!p.visual_fx.is_empty(){
           result["vfx_cues"]=json!(p.visual_fx.len());
           result["vfx_motion_tracks"]=json!(p.motion.len());
           result["vfx_renderer"]=json!("native_lit_raster");
       }
       Ok(result)
    },
    "sample" if visual_only=>{
       let f=read_flags(&args[2..],&["--frame","--out-primitives"])?;
       let n=count(require(&f,"--frame")?,"--frame")?;
       let cast=p.cast()?;let (s,proof)=p.staged(n,&cast)?;
       let (primitives,sample)=p.visual_timeline()?.sample(&p.visual_fx,n,FPS)?;
       let view=native::view_of(&s)?;
       if let Some(path)=f.get("--out-primitives"){store::publish(Path::new(path),&fx::primitive_bytes(&primitives),true)?;}
       Ok(json!({"status":"native_vfx_sample_not_rendered","frame":n,"native_parts":s.part_names().len(),"native_camera":view,
           "layout":proof["layout"],"actor_placements":proof["actor_placements"],"geometry_dsl_key":proof["authored_set_dsl_key"],
           "visual_fx":sample,"primitive_output":f.get("--out-primitives")}))
    },
    "retake" if visual_only=>{
       let request:LookRetake=read(pos(args,2,"VFX look-retake JSON")?)?;
       let f=read_flags(&args[3..],&["--out"])?;let out=require(&f,"--out")?;
       if p.revision!=request.expected_revision{return Err("E_VFX_STALE: expected revision does not match".into());}
       let mut q=p.clone();
       let cue=q.visual_fx.iter_mut().find(|c|c.id==request.cue).ok_or("E_VFX_CUE_ID: retake cue is absent")?;
       request.apply(cue)?;let (start,end)=(cue.start,cue.end);
       q.revision=q.revision.checked_add(1).ok_or("E_VFX_REVISION: revision overflow")?;
       q.check()?;
       store::publish(Path::new(out),&store::json_bytes(&q)?,true)?;
       Ok(json!({"status":"native_vfx_new_look_draft_not_approved","output":out,"cue":request.cue,"revision":[p.revision,q.revision],
           "affected_frame_scope":{"start":start,"end_exclusive":end},"motion_geometry_cameras_audio_unchanged":true,"original_modified":false}))
    },
    "revise"=>{let request:Request=read(pos(args,2,"set revisions JSON")?)?;let f=read_flags(&args[3..],&["--out"])?;let out=require(&f,"--out")?;let q=revision(&p,request)?;
       let cast=q.cast()?;let (s,_)=q.staged(0,&cast)?;for (actor,_) in &cast{if actor.start_frame!=0{q.staged(actor.start_frame,&cast)?;}}
       store::publish(Path::new(out),&store::json_bytes(&q)?,true)?;
       Ok(json!({"status":"new_set_draft_not_approved","output":out,"revision":[p.revision,q.revision],"native_parts":s.part_names().len(),"ready_rigs":cast.len()}))},
    "scene"|"render"=>{
       let allowed:Vec<&str>=if op=="scene" {vec!["--frame","--out"]}else{vec!["--frame","--out","--width","--height"]};
       let f=read_flags(&args[2..],&allowed)?;let frame=count(require(&f,"--frame")?,"--frame")?;
       let out=require(&f,"--out")?;
       let (bytes,count,view,proof)=if op=="scene" {
          if !p.actors.is_empty(){return Err("E_SET_COMPOSITE_EXPORT: single-frame DSL would omit baked actors; use the editable stage document or render/sequence".into());}
          if !p.visual_fx.is_empty(){return Err("E_VFX_DSL_EXPORT: single-frame DSL would omit native raster cues; use the editable stage or VFX render/sequence".into());}
          let (code,proof)=p.frame(frame)?;let s=native::native(&code,frame)?;
          (code.into_bytes(),s.part_names().len(),native::view_of(&s)?,json!({"layout":proof,"actor_placements":[]}))
       }else{
          let w=get_count(&f,"--width",640)?;let h=get_count(&f,"--height",360)?;
          if !(64..=960).contains(&w)||!(64..=960).contains(&h){return Err("E_SET_DIMENSIONS: width and height 64..=960".into());}
          let cast=p.cast()?;let (s,mut proof)=p.staged(frame,&cast)?;let mut ctx=LitRenderContext::default();
          let (primitives,witness)=p.visual_timeline()?.sample(&p.visual_fx,frame,FPS)?;
          if visual_only||!p.visual_fx.is_empty(){proof["visual_fx"]=witness;}
          (render(&s,&mut ctx,w,h,&primitives)?,s.part_names().len(),native::view_of(&s)?,proof)
       };
       store::publish(Path::new(out),&bytes,true)?;
       let mut result=json!({"status":"actual_native_set_output_not_approved","output":out,"frame":frame,"native_parts":count,"native_camera":view,"layout":proof["layout"],"actor_placements":proof["actor_placements"]});
       if visual_only||!p.visual_fx.is_empty(){result["visual_fx"]=proof["visual_fx"].clone();result["geometry_dsl_key"]=proof["authored_set_dsl_key"].clone();}
       Ok(result)
    }
    "audio"=>{
       let f=read_flags(&args[2..],&["--out"])?;let dir=Path::new(require(&f,"--out")?);
       fs::create_dir_all(dir).map_err(|e|format!("E_SET_OUTPUT: {e}"))?;set_audio(&p,dir)
    }
    "sequence"=>{
       let f=read_flags(&args[2..],&["--start","--end","--width","--height","--out"])?;
       let dir=Path::new(require(&f,"--out")?);let (w,h)=(get_count(&f,"--width",480)?,get_count(&f,"--height",270)?);
       let from=get_count(&f,"--start",0)?;let to=get_count(&f,"--end",p.frame_count)?;
       if !((64..=960).contains(&w)&&(64..=960).contains(&h)&&from<to&&to<=p.frame_count){return Err("E_SET_SEQUENCE: bad dimensions or frame span".into());}
       let cast=p.cast()?;let timeline=p.visual_timeline()?;
       let trace=[include_str!("production_set.rs"),include_str!("production_design.rs"),include_str!("production_rig.rs"),
          include_str!("production_vfx.rs"),include_str!("production_vfx_host.rs"),include_str!("production_vfx_publish.rs"),
          include_str!("../../../sculta-core/src/lit_render.rs"),include_str!("../../../../../../studio/crates/sculta-render/src/raster.rs"),
          include_str!("../../../../../../studio/crates/sculta-render/src/vfx.rs")].join("\0");
       let req=json!({"pipeline":store::checksum(trace.as_bytes()),"width":w,"height":h,"start":from,"end_exclusive":to,"plan":p,"visual_only":visual_only});
       let rq=store::json_bytes(&req)?;let request_key=store::checksum(&rq);
       let mut vfx_out=visual_only.then(||VfxOutput::open(dir,&rq)).transpose()?;
       let read_only=vfx_out.as_ref().is_some_and(VfxOutput::read_only);
       let dir=vfx_out.as_ref().map_or(dir,VfxOutput::path);
       let frames=dir.join("frames");
       for d in [dir,&frames]{if fs::symlink_metadata(d).is_ok_and(|m|m.file_type().is_symlink()){return Err("E_SET_SEQUENCE_OUTPUT: use an ordinary directory, not a symlink".into());}}
       if !read_only{
          fs::create_dir_all(&frames).map_err(|e|format!("E_SET_OUTPUT: {e}"))?;
          store::publish(&dir.join("request.json"),&rq,true)?;
       }
       let mut ctx=LitRenderContext::default();let mut produced=0;let mut resumed=0;
       for n in from..to{
          let im=frames.join(format!("f{n:05}.png"));let me=frames.join(format!("f{n:05}.json"));
          let (s,mut state)=p.staged(n,&cast)?;
          let (primitives,witness)=timeline.sample(&p.visual_fx,n,FPS)?;
          if visual_only||!p.visual_fx.is_empty(){state["visual_fx"]=witness;}
          let proof=json!({"request":request_key,"frame":n,"native_parts":s.part_names().len(),"camera":native::view_of(&s)?,"scene":state});
          if let(Some(meta),Some(png))=(store::get_file(&me,96*1024)?,store::get_file(&im,native::MAX_FRAME_BYTES)?){
             let old:Value=serde_json::from_slice(&meta).map_err(|e|format!("E_SET_SEQUENCE_RESUME: {e}"))?;
             if old["proof"]!=proof||old["png_key"]!=store::checksum(&png)||native::dims(&png)?!=(w,h){return Err(format!("E_SET_SEQUENCE_RESUME: edited cache at frame {n}"));}
             resumed+=1;continue;
          }
          if read_only{return Err(format!("E_VFX_SEQUENCE_INCOMPLETE: missing committed PNG or receipt for frame {n}; choose a new directory"));}
          let png=render(&s,&mut ctx,w,h,&primitives)?;
          store::publish(&im,&png,true)?;store::publish(&me,&store::json_bytes(&json!({"proof":proof,"png_key":store::checksum(&png)}))?,true)?;produced+=1;
       }
       let audio=if visual_only{Value::Null}else{set_audio(&p,dir)?};
       let seal=json!({"status":"set_sequence_rendered_not_approved","request_key":request_key,"start":from,"end_exclusive":to,"frames":to-from,"fps":FPS,"actor_count":cast.len(),
          "native_audio":audio,"audio_generated":!visual_only,"file_frame_addressing":"frames/f%05d.png with source frame number"});
       let summary=store::json_bytes(&seal)?;
       if read_only{
          if store::get_file(&dir.join("render.json"),summary.len())?.as_deref()!=Some(summary.as_slice()){
             return Err("E_VFX_SEQUENCE_INCOMPLETE: the committed sequence seal does not match".into());
          }
       }else{
          store::publish(&dir.join("render.json"),&summary,true)?;
       }
       if let Some(tx)=vfx_out.as_mut(){tx.commit()?;}
       Ok(json!({"rendered":produced,"resumed":resumed,"seal":seal}))
    }
    _=>Err("E_SET_USAGE: sculta animation set help".into()),
 }
}
