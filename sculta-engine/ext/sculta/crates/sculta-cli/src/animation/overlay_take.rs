use std::path::Path;
use std::io::Read;
use sculta_lang::{eval_script_typed,Dialect};
use super::{pos,read_flags,require,count,store};
use serde_json::{json,Value};

pub fn run(args:&[String])->Result<Value,String>{
    let path=Path::new(pos(args,0,"native .sculta scene")?);
    let flags=read_flags(&args[1..],&["--fps","--out"])?;
    let fps=count(require(&flags,"--fps")?,"--fps")?;
    if !(1..=120).contains(&fps) {return Err("integer take FPS must be 1..=120".into());}
    let out=Path::new(require(&flags,"--out")?);
    if !path.extension().is_some_and(|x|x.eq_ignore_ascii_case("sculta")) ||
       !out.extension().is_some_and(|x|x.eq_ignore_ascii_case("glb")) {
        return Err("expected a .sculta source and a new .glb destination".into());
    }
    let source=path.canonicalize().map_err(|e|e.to_string())?;
    let root=source.parent().ok_or("missing project directory")?;
    const LIMIT:u64=4*1024*1024;
    let meta=std::fs::metadata(&source).map_err(|e|e.to_string())?;
    if !meta.is_file() || meta.len()>LIMIT {return Err("need a regular .sculta source at most 4 MiB".into());}
    // Some native GLB/OBJ loaders resolve against the process cwd, whereas the
    // clip loader may use fs_import_root. Run this one command in its own scene
    // directory without ever changing cwd of an embedding/concurrent caller.
    let cwd=std::env::current_dir().and_then(|p|p.canonicalize()).map_err(|e|e.to_string())?;
    if cwd!=root {
        let dst=std::path::absolute(out).map_err(|e|e.to_string())?;
        let exe=std::env::current_exe().map_err(|e|e.to_string())?;
        let child=std::process::Command::new(exe).current_dir(root)
          .args(["animation","bake-overlay-take"]).arg(&source).arg("--fps").arg(fps.to_string())
          .arg("--out").arg(dst).output().map_err(|e|e.to_string())?;
        if !child.status.success(){return Err(String::from_utf8_lossy(&child.stderr).trim().to_owned());}
        return serde_json::from_slice(&child.stdout).map_err(|e|format!("invalid native bake receipt: {e}"));
    }
    let mut text=String::new();
    std::fs::File::open(&source).map_err(|e|e.to_string())?.take(LIMIT+1).read_to_string(&mut text).map_err(|e|e.to_string())?;
    if text.len() as u64>LIMIT {return Err("source exceeds 4 MiB".into());}
    let mut s=sculta_core::Scene::new();
    s.allow_fs_import=true;s.fs_import_root=Some(root.to_path_buf());
    eval_script_typed(&mut s,Dialect::Pipe,&text).map_err(|e|e.to_string())?;
    let (bytes,a)=sculta_core::overlay_take::bake(&s,fps)?;
    let wrote=store::publish(out,&bytes,true)?;
    Ok(json!({"status":"validated_skeletal_frame_grid","output":out,"new_file":wrote,
      "clip":"sculta","fps":fps,"frames_inclusive":a.frames,"overlay_bones":a.overlay_bones,
      "reopened_bones":a.bones,"checked_skinned_rest_vertices":a.checked_skinned_vertices,"reopened_skin_parts":a.skinned_parts,"max_joint_rotation_error_rad":a.max_rot_rad,
      "max_joint_translation_error_m":a.max_pos_m,"max_joint_scale_error":a.max_scale,
      "scope":"native skeletal take at the sampled frames; no subframe, non-skeletal scene or visual-quality guarantee"}))
}

