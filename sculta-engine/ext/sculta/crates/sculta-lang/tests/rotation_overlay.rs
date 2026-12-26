use sculta_core::Scene;
use sculta_core::rig::{bone_world_segments_at, skin_part_positions};
use sculta_lang::{eval_script,Dialect};

const BASE:&str=include_str!("../../../../../examples/rotation-overlay/base.sculta");
const OLD:&str=include_str!("../../../../../examples/rotation-overlay/legacy.sculta");
const NEW:&str=include_str!("../../../../../examples/rotation-overlay/overlay.sculta");
const CLIP:&str=include_str!("../../../../../examples/rotation-overlay/signal.json");

fn scene_with(src:&str,clip:&str)->Scene {
    let mut s=Scene::new();
    s.insert_asset("signal.json",clip.as_bytes().to_vec());
    eval_script(&mut s,Dialect::Pipe,src).unwrap();
    s
}
fn dist(a:[f64;3],b:[f64;3])->f64 {
    (0..3).map(|i|(a[i]-b[i]).powi(2)).sum::<f64>().sqrt()
}

#[test]
fn actual_textured_actor_full_frame_vertex_continuity() {
    let plain=scene_with(BASE,CLIP);
    let old=scene_with(OLD,CLIP);
    let new=scene_with(NEW,CLIP);
    let mut old_jump=0f64; let mut new_jump=0f64;
    let mut affected=0usize; let mut protected=0usize;
    let mut new_peak_delta=0f64;
    // Full-body actual deformed positions on all 49 frames, not just IK markers.
    for skin in &new.rig.skins {
        let name=&skin.part;
        let m=new.get_part(name).unwrap();
        let raw=m.verts.iter().map(|p|p.to_array()).collect::<Vec<_>>();
        let mut prior_old=None::<Vec<[f64;3]>>;
        let mut prior_new=None::<Vec<[f64;3]>>;
        let targeted=["r_sleeve","r_glove","right_shoulder","right_cuff","helmet","visor_face"].contains(&name.as_str());
        for f in 0..=48 {
            let t=f as f64/24.;
            let a=skin_part_positions(&old.rig,&old.anim,name,&raw,&[],t).unwrap().unwrap();
            let b=skin_part_positions(&new.rig,&new.anim,name,&raw,&[],t).unwrap().unwrap();
            let c=skin_part_positions(&plain.rig,&plain.anim,name,&raw,&[],t).unwrap().unwrap();
            assert!(b.iter().flatten().all(|v|v.is_finite()));
            if targeted {
                affected+=b.len();
                if let Some(p)=&prior_old {
                    old_jump=old_jump.max(a.iter().zip(p).map(|(x,y)|dist(*x,*y)).fold(0.,f64::max));
                }
                if let Some(p)=&prior_new {
                    new_jump=new_jump.max(b.iter().zip(p).map(|(x,y)|dist(*x,*y)).fold(0.,f64::max));
                }
                new_peak_delta=new_peak_delta.max(b.iter().zip(&c).map(|(x,y)|dist(*x,*y)).fold(0.,f64::max));
                if f<=6 || f>=42 { assert_eq!(b,c,"outside cue frame={f} part={name}"); }
                if (18..=30).contains(&f) { assert_eq!(a,b,"fully weighted peak frame={f} part={name}"); }
            } else {
                assert_eq!(b,c,"unrelated body part={name} frame={f}");
                protected+=b.len();
            }
            prior_old=Some(a);prior_new=Some(b);
        }
    }
    assert!(old_jump>0.2,"legacy jump too small {old_jump}");
    assert!(new_jump < old_jump*0.25,"new max {new_jump}, old {old_jump}");
    assert!(new_peak_delta>0.2);
    // Bone lengths through the native hierarchy must not scale/stretch.
    let rest=bone_world_segments_at(&plain.rig,&plain.anim,0.).unwrap();
    for f in 0..=48 {
        for (a,b) in rest.iter().zip(bone_world_segments_at(&new.rig,&new.anim,f as f64/24.).unwrap()) {
            assert_eq!(a.0,b.0);
            assert!((dist(a.1,a.2)-dist(b.1,b.2)).abs()<2e-6);
        }
    }
    println!("affected_vertex_frames={affected}, protected_vertex_frames={protected}, legacy_max_step_m={old_jump:.9}, overlay_max_step_m={new_jump:.9}, peak_m={new_peak_delta:.9}");
}

#[test]
fn actual_glb_composition_fails_closed_and_legacy_lbs_still_exports() {
    // Legacy clip mixing remains legal; it is distinct from the non-standard
    // DQS mode set explicitly on 16 parts of this historical authoring fixture.
    let old=scene_with(OLD,CLIP);
    assert_eq!(old.rig.skins.iter().filter(|x|x.skinning==sculta_core::rig::SkinMode::Dqs).count(),16);
    let error=old.export_scene_glb_bytes(true).unwrap_err().to_string();
    assert!(error.contains("DQS has no standard glTF linear-blend equivalent"),"{error}");
    let legacy_lbs=scene_with(&OLD.replace("skinning=\"dqs\"", "skinning=\"lbs\""),CLIP);
    assert!(legacy_lbs.export_scene_glb_bytes(true).is_ok());
    let composed_lbs=scene_with(&NEW.replace("skinning=\"dqs\"", "skinning=\"lbs\""),CLIP);
    let error=composed_lbs.export_scene_glb_bytes(true).unwrap_err().to_string();
    assert!(error.contains("cannot preserve composed rotation_overlay timing"),"{error}");
    assert!(scene_with(NEW,CLIP).export_scene_glb_bytes(true).is_err());
}

#[test]
fn historical_native_dqs_is_not_the_same_as_the_portable_lbs_skin() {
    use sculta_core::rig::{portable_mesh_weights,skin_mesh_triangles,SkinSpec};
    use std::{collections::BTreeMap,fs::OpenOptions,io::{BufWriter,Write},path::PathBuf};
    let dqs=scene_with(OLD,CLIP);let lbs=scene_with(&OLD.replace("skinning=\"dqs\"", "skinning=\"lbs\""),CLIP);
    let dest=std::env::var_os("SCULTA_R11B_LEGACY_DQS_REFERENCE").map(PathBuf::from);
    fn gltf(p:[f64;3])->[f64;3]{[p[0],p[2],-p[1]]}
    fn put(w:&mut impl Write,p:[f64;3]){for v in gltf(p){w.write_all(&(v as f32).to_le_bytes()).unwrap()}}
    let mut both=[None,None];let mut want=BTreeMap::new();
    if let Some(folder)=&dest{for (index,label) in ["legacy-dqs","legacy-lbs"].iter().enumerate(){
        let mut w=BufWriter::new(OpenOptions::new().create_new(true).write(true).open(folder.join(format!("{label}.bin"))).unwrap());
        w.write_all(b"NATSKIN1").unwrap();w.write_all(&(dqs.rig.skins.len() as u32).to_le_bytes()).unwrap();both[index]=Some(w);
    }}
    let mut maximum=0f64;let mut counts=0usize;
    for (spec,corresponding) in dqs.rig.skins.iter().zip(&lbs.rig.skins) {
        assert_eq!(spec.part,corresponding.part);let name=&spec.part;let mesh=dqs.get_part(name).unwrap();
        let rest:Vec<_>=mesh.verts.iter().map(|p|p.to_array()).collect();let tri=skin_mesh_triangles(mesh);
        if dest.is_some(){
            // Same influence policy, single changed operation: native DQS vs LBS.
            let rows=portable_mesh_weights(&lbs,corresponding).unwrap().iter().map(|row|{
                let mut m=BTreeMap::new();for (j,w) in row.joints.iter().zip(&row.weights){if *w>0.{m.insert(lbs.rig.bones[*j as usize].name.clone(),*w as f64);}}m
            }).collect::<Vec<_>>();want.insert(name.clone(),rows);
            for f in both.iter_mut().flatten(){f.write_all(&(name.len() as u16).to_le_bytes()).unwrap();f.write_all(name.as_bytes()).unwrap();
                f.write_all(&(rest.len() as u32).to_le_bytes()).unwrap();for p in &rest{put(f,*p);}}
        }
        for n in 0..=60{let t=n as f64/24.;
            let a=skin_part_positions(&dqs.rig,&dqs.anim,name,&rest,&tri,t).unwrap().unwrap();
            let b=skin_part_positions(&lbs.rig,&lbs.anim,name,&rest,&tri,t).unwrap().unwrap();
            for (x,y) in a.iter().zip(&b){maximum=maximum.max(dist(*x,*y));counts+=1;}
            if let Some(w)=&mut both[0]{for p in a{put(w,p)}}if let Some(w)=&mut both[1]{for p in b{put(w,p)}}
        }
    }
    if let Some(folder)=&dest {
        for w in both.iter_mut().flatten(){w.flush().unwrap();}
        for label in ["legacy-dqs","legacy-lbs"]{let mut f=OpenOptions::new().create_new(true).write(true).open(folder.join(format!("{label}-weights.json"))).unwrap();serde_json::to_writer(&mut f,&want).unwrap();}
        // Direct native full-clip skin transforms, measured by transforming the
        // GLB metre O,X,Y,Z basis with unit weight to exactly one original bone.
        // This isolates DQS vs LBS from the portable file's separate NLA clips.
        let inputs=[[0.,0.,0.],[1.,0.,0.],[0.,0.,1.],[0.,-1.,0.]];let mut all=BTreeMap::new();
        for bone in &dqs.rig.bones{let mut bound=dqs.rig.clone();
            let mut spec=SkinSpec::new("__basis_probe");spec.max_influences=1;spec.bones=vec![bone.name.clone()];bound.skins.push(spec);
            let frames=(0..=60).map(|n|skin_part_positions(&bound,&dqs.anim,"__basis_probe",&inputs,&[],n as f64/24.)
                .unwrap().unwrap().into_iter().map(gltf).collect::<Vec<_>>()).collect::<Vec<_>>();all.insert(bone.name.clone(),frames);
        }
        let mut f=OpenOptions::new().create_new(true).write(true).open(folder.join("legacy-joint-probes.json")).unwrap();serde_json::to_writer(&mut f,&all).unwrap();
    }
    assert!(maximum>0.001 && counts>500_000,"measured legacy DQS/LBS deviation {maximum}, samples {counts}");
    println!("R11B historical DQS and explicit LBS full-clip physical vertex difference: {maximum:.9} m on {counts} samples");
}

#[test]
fn invalid_overlay_contract_rejects_unsupported_domains() {
    for (from,to) in [
        ("blend=\"overlay\"","blend=\"unknown\""),
        ("loop_mode=\"once\"","loop_mode=\"loop\""),
        ("fade_in=0.5","fade_in=0"),
        ("fade_out=0.5","fade_out=1.25"),
        ("weight=1","weight=1.5"),
    ] {
        let mut s=Scene::new();
        s.insert_asset("signal.json",CLIP.as_bytes().to_vec());
        assert!(eval_script(&mut s,Dialect::Pipe,&NEW.replace(from,to)).is_err(),"{from} -> {to}");
    }
    for clip in [
        CLIP.replace("\"forearm_r\"","\"missing\""),
        CLIP.replace("\"rot\"","\"pos\""),
        CLIP.replace("\"rot\"","\"scale\""),
        CLIP.replace("1.5","2.5"),
    ] {
        let mut s=Scene::new();
        s.insert_asset("signal.json",clip.as_bytes().to_vec());
        assert!(eval_script(&mut s,Dialect::Pipe,NEW).is_err());
    }
}

#[test]
fn sparse_overlay_alpha_and_ordered_composition_on_mixed_base() {
    use sculta_core::anim::{AnimClipEntry,SceneAnim,AnimProp,LoopMode};
    fn q(deg:f64)->[f64;4]{let a=deg.to_radians()/2.;[0.,0.,a.sin(),a.cos()]}
    let mut a=SceneAnim::default();
    a.set_quat_key("head",0.,q(20.));
    a.set_key("head",AnimProp::Pos,0.,[0.1,0.2,0.3],"linear");
    a.set_key("head",AnimProp::Scale,0.,[1.1,1.0,1.0],"linear");
    let base=a.clone();
    let make=|name:&str,deg:f64,w:f32|{
        let mut clip=SceneAnim::default();
        clip.set_quat_key("head",0.,q(deg).map(|x|-x));
        clip.set_quat_key("head",2.,q(deg));
        AnimClipEntry{name:name.into(),anim:clip,start:1.,duration:2.,loop_mode:LoopMode::Once,
            fade_in:1.,fade_out:1.,weight:w,rotation_overlay:true}
    };
    a.add_clip(make("first",100.,0.5));
    for (t,expected) in [(1.5,40.),(2.,60.),(2.5,40.)] {
        let pose=a.keyed_pose_at("head",t);
        assert!((pose.rot[2].abs()-q(expected)[2].abs()).abs()<1e-9);
        assert_eq!(pose.pos,base.keyed_pose_at("head",t).pos);
        assert_eq!(pose.scale,base.keyed_pose_at("head",t).scale);
    }
    a.add_clip(make("second",20.,0.5));
    // First moves to 60°, second alpha .5 brings it to 40°.
    assert!((a.keyed_pose_at("head",2.).rot[2].abs()-q(40.)[2].abs()).abs()<1e-9);
    for t in [0.,1.,3.,4.] {
        assert_eq!(a.keyed_pose_at("head",t),base.keyed_pose_at("head",t));
    }
    let mut zero=base.clone();
    zero.add_clip(make("zero",100.,0.));
    assert_eq!(zero.keyed_pose_at("head",2.),base.keyed_pose_at("head",2.));
}
