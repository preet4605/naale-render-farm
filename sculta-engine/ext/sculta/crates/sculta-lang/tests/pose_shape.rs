//! End-to-end native joint-driven corrective fixtures on the already shipped textured actor.
//! Public CLI image checks run separately; optional dumps use the same native morph/LBS paths
//! actually consumed by the lit renderer. Not a hand-drawn overlay or analytical-only proxy.
use sculta_core::{anim::AnimProp,math::Vec3,pose_shape,rig::{skin_mesh_triangles,skin_part_positions},Scene};
use sculta_lang::{eval_script,Dialect};
use std::io::Write;
const MODEL:&[u8]=include_bytes!("../../../../../examples/pose-corrective/suit-flex.glb");
const CUE:&[u8]=include_bytes!("../../../../../examples/pose-corrective/cuff-glance.json");
const BASE:&str=include_str!("../../../../../examples/pose-corrective/cue-base.sculta");
const DRIVEN:&str=include_str!("../../../../../examples/pose-corrective/cue-driven.sculta");
const RETAKE:&str=include_str!("../../../../../examples/pose-corrective/cue-driven-retake.sculta");
const BIND:&str=r#"pose_shape(part="r_sleeve",shape="elbow_flex",bone="forearm_r",pose=(-115,0,0),inner_deg=3,outer_deg=100,strength=1)"#;
fn actor(text:&str)->Scene {
    let mut s=Scene::new();s.insert_asset("suit-flex.glb",MODEL.to_vec());s.insert_asset("cuff-glance.json",CUE.to_vec());
    eval_script(&mut s,Dialect::Pipe,text).unwrap();s
}
fn d(a:[f64;3],b:[f64;3])->f64 {(0..3).map(|i|(a[i]-b[i]).powi(2)).sum::<f64>().sqrt()}
fn cross(a:[f64;3],b:[f64;3])->[f64;3]{[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]]}
fn dot(a:[f64;3],b:[f64;3])->f64{(0..3).map(|i|a[i]*b[i]).sum()}
fn sub(a:[f64;3],b:[f64;3])->[f64;3]{std::array::from_fn(|i|a[i]-b[i])}
fn area(r:&[usize],p:&[[f64;3]])->f64{
    let mut n=[0.0;3];for (&i,&j) in r.iter().zip(r.iter().cycle().skip(1)){
        let v=cross(sub(p[i],p[r[0]]),sub(p[j],p[r[0]]));for k in 0..3{n[k]+=v[k];}}
    d(n,[0.;3])/2.
}
fn volume(tri:&[[u32;3]],p:&[[f64;3]])->f64{
    tri.iter().map(|t|dot(p[t[0] as usize],cross(p[t[1] as usize],p[t[2] as usize]))/6.).sum::<f64>().abs()
}
fn pos(s:&Scene,part:&str,t:f64)->Vec<[f64;3]>{
    let mesh=s.get_part(part).unwrap();let shapes=s.shapes.part_shapes(part);
    let basis=pose_shape::morphed_basis(s,part,&mesh.verts,&shapes,t).unwrap();
    let v=if let Some(b)=basis{b.iter().map(|p|p.map(f64::from)).collect()}
          else{mesh.verts.iter().map(|p|p.to_array()).collect::<Vec<_>>()};
    let tri=skin_mesh_triangles(mesh);
    skin_part_positions(&s.rig,&s.anim,part,&v,&tri,t).unwrap().unwrap()
}
fn measure(src:&str,take:&str) {
    let yes=actor(src);
    let no=actor(&src.lines().filter(|l|!l.starts_with("pose_shape(")).collect::<Vec<_>>().join("\n"));
    assert_eq!(no.rig,yes.rig);assert_eq!(no.anim,yes.anim);pose_shape::validate(&yes).unwrap();
    let out=std::env::var_os("SCULTA_R12B_DUMP").map(std::path::PathBuf::from);
    let m=no.get_part("r_sleeve").unwrap(); let rest:Vec<_>=m.verts.iter().map(|v|v.to_array()).collect();let tri=skin_mesh_triangles(m);
    let a=20f64.to_radians();let axis=[-a.sin(),0.,a.cos()];let side=[a.cos(),0.,a.sin()];let c=[0.295,-0.002,1.12];
    let mut ring:Vec<_>=(0..rest.len()).filter(|&i|dot(sub(rest[i],c),axis).abs()<5e-5).collect();
    ring.sort_by(|&i,&j|{let ang=|i:usize|{let v=sub(rest[i],c);v[1].atan2(dot(v,side))};ang(i).total_cmp(&ang(j))});
    assert_eq!(ring.len(),28);
    // Seven physical elbow sections at about 3 cm spacing: do not hide a transitional
    // bulge by measuring just the prettiest frame or averaging away a bad ring.
    let mut nearby=Vec::new();
    for z in [-0.08961,-0.06029,-0.03031,0.,0.03031,0.06029,0.08961] {
        let mut ids:Vec<_>=(0..rest.len()).filter(|&i|(dot(sub(rest[i],c),axis)-z).abs()<5e-5).collect();
        ids.sort_by(|&i,&j|{let ang=|i:usize|{let v=sub(rest[i],c);v[1].atan2(dot(v,side))};ang(i).total_cmp(&ang(j))});
        assert_eq!(ids.len(),28);nearby.push(ids);
    }
    let base_area=area(&ring,&rest);let base_vol=volume(&tri,&rest);
    let delta=sculta_core::shape::shape_deltas(&rest,no.shapes.part_shapes("r_sleeve")[0]);let mut csv=String::from("frame,weight,base_ring_area,driven_ring_area,base_volume,driven_volume,max_delta_m,unchanged_other_samples\n");
    let mut dump=out.as_ref().map(|o|std::io::BufWriter::new(std::fs::File::create(o.join(format!("{take}-sleeve.bin"))).unwrap()));
    if let Some(o)=&out{
        std::fs::write(o.join(format!("{take}-geometry.json")),serde_json::to_vec(&serde_json::json!({"vertices":rest,"tris":tri,"ring":ring,"delta":delta,"base_area":base_area,"rest_volume":base_vol,"format":"sleeve.bin: frames 0..60, baseline then driven, xyz little-endian f32 native Z-up metres"})).unwrap()).unwrap();
    }
    let (mut protected,mut affected,mut ident,mut peak,mut outside_vertices)=(0usize,0usize,0usize,0f64,0usize);
    let(mut plateau,mut transitions)=(0,0);let mut previous:Option<Vec<[f64;3]>>=None;let mut worst_step=0f64;
    let mut vol_before=0.;let mut vol_after=0.;let mut area_before=0.;let mut area_after=0.;
    for f in 0..=60 {
        // CLI native renderer evaluates the same per-frame time as f64.
        let t=f as f64/24.;let mut intact=0;
        let w=pose_shape::weight(&yes,"r_sleeve","elbow_flex",t).unwrap();assert!((0.0..=1.0).contains(&w));
        for spec in &yes.rig.skins {
            let part=&spec.part;if part=="r_sleeve"{continue}
            let x=pos(&yes,part,t);let y=pos(&no,part,t);
            assert_eq!(x,y,"protected {part} f{f}");intact+=x.len();
        }
        protected+=intact;
        let x=pos(&no,"r_sleeve",t);let y=pos(&yes,"r_sleeve",t);let mut displacement=0.0f64;
        for i in 0..x.len() {
            displacement=displacement.max(d(x[i],y[i]));
            if delta[i]==[0.;3]{assert_eq!(x[i],y[i]);outside_vertices+=1;}
            else if x[i]!=y[i]{affected+=1;}
        }
        if w==0. {assert_eq!(x,y); ident+=1;}
        if w==1. {plateau+=1;}
        if w>0.&& w<1. {transitions+=1;}
        let ba=area(&ring,&x)/base_area;let ya=area(&ring,&y)/base_area;
        let bv=volume(&tri,&x)/base_vol;let yv=volume(&tri,&y)/base_vol;
        for (j,section) in nearby.iter().enumerate() {
            let rest_a=area(section,&rest);let before=area(section,&x)/rest_a;let after=area(section,&y)/rest_a;
            assert!(after>0.81 && after<1.071,"{take} f{f} section{j} area {before:.4} -> {after:.4}");
            assert!((1.-after).abs()<=(1.-before).abs()+0.003,"{take} f{f} section{j} correction worsened {before:.4}->{after:.4}");
        }
        if (take=="lead" && (18..=30).contains(&f))||(take=="retake" && (33..=45).contains(&f)) {
            assert!((ya-1.).abs()<0.06,"{take} f{f} missed full-bend center: {ya}");
        }
        if w==1. {area_before=ba;area_after=ya;vol_before=bv;vol_after=yv;}
        // Scope: non-neighbor triangle intersection of the corrected sleeve surface.
        // Does not claim intersection-free whole body or garment contact simulation.
        let mut ply=(**m).clone();for (v,p) in ply.verts.iter_mut().zip(&y){*v=Vec3::new(p[0],p[1],p[2]);}
        let self_test=sculta_core::boolean::check_self_intersections(&ply,500_000);
        assert_eq!(self_test,sculta_core::boolean::OverlapCheck::Clear,"sleeve surface f{f} {take}");
        if let Some(prev)=previous{for (a,b) in prev.iter().zip(&y){worst_step=worst_step.max(d(*a,*b));}}
        peak=peak.max(displacement);
        if let Some(file)=&mut dump{for pts in [&x,&y]{for p in pts{for c in p{file.write_all(&(*c as f32).to_le_bytes()).unwrap()}}}}
        csv+=&format!("{f},{w:.10},{ba:.8},{ya:.8},{bv:.8},{yv:.8},{displacement:.9},{intact}\n"); previous=Some(y);
    }
    println!("R12B {take}: neutral={ident} plateau={plateau} transitions={transitions} max_delta={peak:.7}m ring_area_fraction={area_before:.5}->{area_after:.5} volume_fraction={vol_before:.5}->{vol_after:.5}; {protected} protected other-part vertex exposures; {outside_vertices} exact protected sleeve samples; {affected} altered; largest step={worst_step:.6}m");
    if let Some(o)=&out {std::fs::write(o.join(format!("{take}.csv")),csv).unwrap();}
    assert!(ident>=16 && plateau>=8 && transitions>=8);
    assert!(peak>0.012 && peak<0.070 && area_before<0.77 && area_after>area_before+0.18 && area_after<1.12);
    assert!(vol_after>vol_before+0.05 && protected>450000 && outside_vertices>6000 && affected>3000);
}
#[test]fn actual_whole_body_two_timings_protect_feet_and_recover_elbow(){measure(DRIVEN,"lead");measure(RETAKE,"retake");}

#[test]fn retiming_changes_target_response_and_only_sculpt_weight(){
    let a=actor(DRIVEN);let b=actor(RETAKE);let w=|s:&Scene,f|pose_shape::weight(s,"r_sleeve","elbow_flex",f as f64/24.).unwrap();
    assert_eq!(w(&a,21),1.);assert_eq!(w(&b,21),0.);assert!(w(&a,36)<1.0);assert_eq!(w(&b,36),1.);
    let mut flipped=a.clone(); // Opposite bend at the same time, not another timed trigger.
    flipped.anim.clips.clear();flipped.anim.set_key("forearm_r",AnimProp::Rot,0.,[115.,0.,0.],"linear");
    assert_eq!(w(&flipped,21),0.);
    let mut parent=a.clone();parent.anim.set_key("spine",AnimProp::Rot,0.,[45.,20.,10.],"linear");
    for f in 0..=60{assert_eq!(w(&a,f),w(&parent,f));}
}

#[test]fn ownership_limits_unknown_binding_and_nonportable_output_reject(){
    let mut scene=actor(BASE);
    for (from,to) in [("r_sleeve","missing_part"),("forearm_r","no_joint"),("elbow_flex","no_shape"),
                     ("inner_deg=3","inner_deg=-1"),("inner_deg=3","inner_deg=100"),("outer_deg=100","outer_deg=181"),("strength=1","strength=1.01")] {
        assert!(eval_script(&mut scene.clone(),Dialect::Pipe,&BIND.replace(from,to)).is_err(),"{to}");
    }
    eval_script(&mut scene,Dialect::Pipe,BIND).unwrap();
    assert!(eval_script(&mut scene,Dialect::Pipe,BIND).is_err());
    let weight=r#"weight(part="r_sleeve",shape="elbow_flex",t=0,value=0.5)"#;
    assert!(eval_script(&mut scene.clone(),Dialect::Pipe,weight).is_err());
    let mut keyed=actor(BASE);eval_script(&mut keyed,Dialect::Pipe,weight).unwrap();assert!(eval_script(&mut keyed,Dialect::Pipe,BIND).is_err());
    assert!(scene.export_scene_glb_bytes(true).unwrap_err().to_string().contains("live pose"));
    assert!(sculta_core::overlay_take::bake(&scene,24).is_err());
    let mut rebound=scene.clone();eval_script(&mut rebound,Dialect::Pipe,r#"skin(part="r_sleeve",method="distance")"#).unwrap();
    assert!(pose_shape::validate(&rebound).is_err());
    let mut remeshed=scene.clone();eval_script(&mut remeshed,Dialect::Pipe,"r_sleeve = box(0.1,0.1,0.1)").unwrap();
    assert!(pose_shape::validate(&remeshed).is_err());
}

#[test]fn fixed_lbs_only_and_exact_authored_bind_must_survive_after_binding(){
    use sculta_core::rig::SkinMode;
    let s=actor(DRIVEN);let base=actor(BASE);
    let mut b=base.clone();
    b.rig.skins.iter_mut().find(|p|p.part=="r_sleeve").unwrap().skinning=SkinMode::Dqs;
    assert!(eval_script(&mut b,Dialect::Pipe,BIND).unwrap_err().to_string().contains("LBS"));
    let mut b=s.clone();b.rig.skins.iter_mut().find(|p|p.part=="r_sleeve").unwrap().skinning=SkinMode::Dqs;
    assert!(pose_shape::validate(&b).is_err());
    let mut b=s.clone();b.rig.imported_weights.get_mut("r_sleeve").unwrap()[1].weights[0]*=0.9;
    assert!(pose_shape::validate(&b).is_err());
    let mut b=s.clone();b.rig.skins.iter_mut().find(|p|p.part=="r_sleeve").unwrap().max_influences=2;
    assert!(pose_shape::validate(&b).is_err());
    let mut b=s.clone();b.rig.bones.iter_mut().find(|b|b.name=="forearm_r").unwrap().head[0]+=0.01;
    assert!(pose_shape::validate(&b).is_err());
    let mut b=s.clone();b.shapes.keys.retain(|k|k.name!="elbow_flex");assert!(pose_shape::validate(&b).is_err());
    let mut b=s.clone();b.shapes.keys.iter_mut().find(|k|k.name=="elbow_flex").unwrap().amount*=0.5;assert!(pose_shape::validate(&b).is_err());
    let mut b=s.clone();b.shapes.weights.push(sculta_core::shape::WeightKey{part:"r_sleeve".into(),shape:"elbow_flex".into(),t:0.,value:1.});
    assert!(pose_shape::validate(&b).is_err());
}
#[test]fn closed_form_fades_and_signed_orientations(){
    let mut s=actor(BASE);s.anim.clips.clear();
    eval_script(&mut s,Dialect::Pipe,BIND).unwrap();
    for &(x,w) in &[(-115.,1.),(-118.,1.),(-63.5,0.5),(-15.,0.),(115.,0.),(245.,1.),(-475.,1.)] {
        let mut b=s.clone();b.anim.set_key("forearm_r",AnimProp::Rot,0.,[x,0.,0.],"linear");
        let got=pose_shape::weight(&b,"r_sleeve","elbow_flex",0.).unwrap();
        assert!((got-w).abs()<1e-10,"{x}: {got} vs {w}");
    }
}
