//! End-to-end native evaluation on the original full-body LBS walk with five embedded maps.
use sculta_core::{overlay_take,rig::skin_part_positions,Scene};
use sculta_lang::{eval_script,Dialect};
use std::{collections::BTreeMap,io::Write};
const SRC:&str=include_str!("../../../../../examples/imported-rig-weights/walk-with-signal.sculta");
const BASE:&str=include_str!("../../../../../examples/imported-rig-weights/walk-source.sculta");
const GLB:&[u8]=include_bytes!("../../../../../examples/imported-rig-weights/walk-rotated-r6.glb");
const SIGNAL:&[u8]=include_bytes!("../../../../../examples/imported-rig-weights/overlay-signal.json");
fn actor(text:&str)->Scene{
    let mut s=Scene::new();s.insert_asset("walk-rotated-r6.glb",GLB.to_vec());s.insert_asset("overlay-signal.json", SIGNAL.to_vec());
    eval_script(&mut s,Dialect::Pipe,text).unwrap();s
}
fn pos(scene:&Scene,name:&str)->Vec<[f64;3]>{
    scene.get_part(name).unwrap().verts.iter().map(|v|v.to_array()).collect()
}
fn d(a:[f64;3],b:[f64;3])->f64{
    a.iter().zip(b).map(|(x,y)|(x-y)*(x-y)).sum::<f64>().sqrt()
}
fn key(v:[f64;3])->[i64;3]{v.map(|x|(x*1.0e6).round() as i64)}
fn put_vec(f:&mut impl Write,v:[f64;3]) { for x in [v[0],v[2],-v[1]]{f.write_all(&(x as f32).to_le_bytes()).unwrap();} }
#[test]
fn composed_walk_reopens_with_original_skin_and_actual_full_body_grid_motion(){
    let src=actor(SRC);let base=actor(BASE);let before=src.anim.clone();
    assert!(src.export_scene_glb_bytes(true).unwrap_err().to_string().contains("composed"));
    let (bytes,report)=overlay_take::bake(&src,24).unwrap();
    assert_eq!(src.anim,before); assert_eq!(report.frames,61);assert_eq!(report.overlay_bones,4);assert_eq!(report.skinned_parts,22);
    let mut got=Scene::new();got.insert_asset("take.glb",bytes);
    got.import_glb_rigged_with_anim("take.glb",Some(true),Some("sculta")).unwrap();
    let mut n=0usize;let mut locked=0usize;let mut authorship=0f64;let mut peak=0f64;let mut weight_error=0f64;let mut gait=0f64;
    let mut dump=std::env::var_os("SCULTA_TAKE_NATIVE_REFERENCE").map(|x|std::io::BufWriter::new(
        std::fs::OpenOptions::new().create_new(true).write(true).open(x).unwrap()));
    if let Some(f)=&mut dump{f.write_all(b"NATSKIN1").unwrap();f.write_all(&(src.rig.skins.len() as u32).to_le_bytes()).unwrap();}
    for skin in &src.rig.skins{
        let name=&skin.part;let a=pos(&src,name);let b=pos(&got,name);
        let remap=b.iter().enumerate().map(|(i,v)|(key(*v),i)).collect::<BTreeMap<_,_>>();
        assert_eq!(remap.len(),b.len());assert_eq!(a.len(),b.len());
        let ix=a.iter().map(|v|*remap.get(&key(*v)).unwrap()).collect::<Vec<_>>();
        let named=|s:&Scene,w:&sculta_core::rig::VertexSkin|{let mut v=BTreeMap::new();for (j,w) in w.joints.iter().zip(w.weights){
            if w>0.{*v.entry(s.rig.bones[*j as usize].name.clone()).or_insert(0f64)+=f64::from(w);}
        }v};
        for (i,ii) in ix.iter().enumerate(){
            let wa=named(&src,&src.rig.imported_weights[name][i]);let wb=named(&got,&got.rig.imported_weights[name][*ii]);
            assert_eq!(wa.keys().collect::<Vec<_>>(),wb.keys().collect::<Vec<_>>());
            for (j,w) in wa{weight_error=weight_error.max((w-wb[&j]).abs());}
        }
        let moving=["helmet","visor_face","r_sleeve","r_glove","right_shoulder","right_cuff"].contains(&name.as_str());
        if let Some(file)=&mut dump{ file.write_all(&(name.len() as u16).to_le_bytes()).unwrap();file.write_all(name.as_bytes()).unwrap();
            file.write_all(&(a.len() as u32).to_le_bytes()).unwrap(); for v in &a{put_vec(file,*v);} }
        let rest=skin_part_positions(&base.rig,&base.anim,name,&a,&[],0.).unwrap().unwrap();
        for frame in 0..61{
            let t=frame as f64/24.;
            let pa=skin_part_positions(&src.rig,&src.anim,name,&a,&[],t).unwrap().unwrap();
            let pb=skin_part_positions(&got.rig,&got.anim,name,&b,&[],t).unwrap().unwrap();
            let control=skin_part_positions(&base.rig,&base.anim,name,&a,&[],t).unwrap().unwrap();
            for (i,ii) in ix.iter().enumerate(){n+=1;
                if let Some(file)=&mut dump{put_vec(file,pa[i]);}
                peak=peak.max(d(pa[i],pb[*ii]));
                if !moving || frame<=6 || frame>=42 {assert_eq!(pa[i],control[i],"{name}:{frame}:{i}");locked+=1;}
                else {authorship=authorship.max(d(pa[i],control[i]));}
                gait=gait.max(d(control[i],rest[i]));
            }
        }
    }
    assert!(n>500_000 && locked>350_000 && peak<0.00002 && weight_error<0.000001 && authorship>0.25 && gait>0.5);
    println!("R10B_NATIVE frames=61 positions={n} protected_exact={locked} max_roundtrip_m={peak:.10} max_weight_error={weight_error:.10} max_distinct_authored_gesture_m={authorship:.6} walk_travel_m={gait:.6}");
}
#[test]
fn layered_mix_is_ordered_and_ordinary_export_still_fails_closed(){
    let mut s=actor(SRC);
    let mut second=s.anim.clips[0].clone();second.name="second".into();second.start+=0.25;second.weight=0.5;
    for tr in &mut second.anim.tracks {for k in &mut tr.keys{k.v[0]+=28.;}}
    s.anim.clips.push(second);
    let a=overlay_take::bake(&s,24).unwrap().0;
    s.anim.clips.reverse();
    let b=overlay_take::bake(&s,24).unwrap().0;
    assert_ne!(a,b);assert!(s.export_scene_glb_bytes(true).is_err());
}
#[test]
fn rejects_bad_fps_grid_dqs_legacy_excessive_scale_and_non_skeletal_tracks(){
    let s=actor(SRC);assert!(overlay_take::bake(&s,121).is_err());assert!(overlay_take::bake(&s,1).is_err());
    assert!(overlay_take::bake(&actor(BASE),24).is_err());
    let mut a=s.clone();a.rig.skins[0].skinning=sculta_core::rig::SkinMode::Dqs;
    assert!(overlay_take::bake(&a,24).err().unwrap().contains("DQS"));
    let mut a=s.clone();a.rig.bones.last_mut().unwrap().parent=None;assert!(overlay_take::bake(&a,24).err().unwrap().contains("root"));
    let mut a=s.clone();a.anim.set_key("pelvis",sculta_core::anim::AnimProp::Pos,1000.0003,[0.;3],"linear");assert!(overlay_take::bake(&a,1).err().unwrap().contains("FPS grid"));
    let mut a=s.clone();a.rig.skins[0].max_influences=0;assert!(overlay_take::bake(&a,24).is_err());
    let mut a=s.clone();a.rig.skins[0].smooth=21;assert!(overlay_take::bake(&a,24).is_err());
    let mut a=s.clone();a.anim.clips[0].rotation_overlay=false;assert!(overlay_take::bake(&a,24).is_err());
    let mut a=s.clone();a.anim.set_key("pelvis",sculta_core::anim::AnimProp::Scale,1.,[2.,1.,1.],"linear");assert!(overlay_take::bake(&a,24).is_err());
    let mut a=s.clone();a.anim.set_key("left_boot",sculta_core::anim::AnimProp::Rot,1.,[0.,20.,0.],"linear");assert!(overlay_take::bake(&a,24).is_err());
    let mut a=s.clone();a.anim.set_key("head",sculta_core::anim::AnimProp::Rot,4097.,[0.,20.,0.],"linear");assert!(overlay_take::bake(&a,24).is_err());
}

