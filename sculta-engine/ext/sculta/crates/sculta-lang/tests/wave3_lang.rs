use sculta_core::Scene;
use sculta_lang::{eval_script, Dialect};

#[test]
fn sim_cloth_and_sim_hair_populate_vertex_cache() {
    let mut s = Scene::new();
    let src = r#"
cloth = plane(w=1.0, h=1.0, subdiv=4) | rot(90, 0, 0) | move(0, 0, 2.0)
sim_cloth("cloth", fps=12, seconds=0.25, wind=(1.0, 0.0, 0.0), substeps=2, iterations=2)
hair = plane(w=0.6, h=0.8, subdiv=3) | rot(90, 0, 0) | move(0, 0, 2.0)
sim_hair(part="hair", fps=12, seconds=0.25, wind=(0.5, 0.0, 0.0), substeps=2, iterations=2)
"#;
    eval_script(&mut s, Dialect::Pipe, src).expect("sim_cloth and sim_hair should succeed");
    assert!(s.vertex_cache.has_part("cloth"), "cloth track missing");
    assert!(s.vertex_cache.has_part("hair"), "hair track missing");
    let cloth_track = s.vertex_cache.tracks.get("cloth").expect("cloth track");
    let hair_track = s.vertex_cache.tracks.get("hair").expect("hair track");
    assert!(!cloth_track.frames.is_empty(), "cloth frames empty");
    assert!(!hair_track.frames.is_empty(), "hair frames empty");
}

#[test]
fn ik_limits_and_foot_lock() {
    let mut s = Scene::new();
    let src = r#"
bone(name="thigh", at=(0, 0, 1.0), to=(0, 0, 0.5))
bone(name="shin", at=(0, 0, 0.5), parent="thigh", to=(0, 0, 0.0))
bone(name="foot", at=(0, 0, 0.0), parent="shin", to=(0, 0.2, 0.0))
ik(chain=["thigh", "shin", "foot"], target=(0.0, 0.2, 0.1), limits=["none", ["cone", 45], ["hinge", (1, 0, 0), 0, 130]], t=0.0, ease="linear")
foot_lock(chain=["thigh", "shin", "foot"], t_start=0.0, t_end=0.5, pin=(0.0, 0.2, 0.0), blend_frames=2, limits=["none", ["cone", 60]])
"#;
    eval_script(&mut s, Dialect::Pipe, src).expect("ik limits and foot_lock should succeed");
    assert!(
        s.anim.tracks.iter().any(|t| !t.keys.is_empty()),
        "expected IK and foot_lock to write animation keyframes"
    );
}

#[test]
fn tree_generates_bark_and_leaves_with_alpha_cutoff() {
    let mut s = Scene::new();
    let src = r#"
tree("oak", height=4.0, trunk_radius=0.2, levels=2, branches=2, spread=32, leaves=4, seed=7, at=(1, 2, 0))
"#;
    eval_script(&mut s, Dialect::Pipe, src).expect("tree should succeed");
    let bark = s.get_part("oak_bark").expect("oak_bark part missing");
    assert!(!bark.faces.is_empty(), "oak_bark should have faces");
    let leaves = s.get_part("oak_leaves").expect("oak_leaves part missing");
    assert!(!leaves.faces.is_empty(), "oak_leaves should have faces");
    let mat = leaves
        .materials
        .first()
        .expect("oak_leaves should have a material");
    assert_eq!(mat.alpha_cutoff, Some(0.5));
    assert!(mat.double_sided);
    assert!(
        mat.base_color_tex.is_some(),
        "oak_leaves material should carry leaf alpha texture"
    );
}

#[test]
fn water_waves_and_detailed_building() {
    let mut s = Scene::new();
    let src = r#"
water(name="sea", level=0.0, size=10.0, amplitude=0.15, wavelength=2.5, steepness=0.4, subdiv=12, depth=0.6, seed=3, transmission=0.75)
building(name="hall", width=8.0, depth=6.0, floors=2, floor_height=3.0, cols=3, door=true, at=(12, 0, 0), seed=2, detailed=true)
"#;
    eval_script(&mut s, Dialect::Pipe, src)
        .expect("wavy water and detailed building should succeed");
    let sea = s.get_part("sea").expect("sea part missing");
    assert!(
        sea.faces.len() > 12,
        "wavy water mesh should have subdivided faces, got {}",
        sea.faces.len()
    );
    assert_eq!(sea.smooth_angle_deg, Some(60.0));
    let sea_mat = sea.materials.first().expect("sea material");
    assert!((sea_mat.transmission - 0.75).abs() < 1e-4);

    let hall_parts: Vec<String> = s
        .part_names()
        .into_iter()
        .filter(|n| n.starts_with("hall_"))
        .collect();
    assert!(
        hall_parts.iter().any(|n| n == "hall_wall"),
        "expected hall_wall, got {hall_parts:?}"
    );
    assert!(
        hall_parts.len() >= 2,
        "expected multiple detailed building buckets, got {hall_parts:?}"
    );
}

#[test]
fn quat_key_and_anim_clip_wire_into_scene_anim() {
    let mut s = Scene::new();
    let clip_json = r#"{
        "fps": 24,
        "tracks": [
            {
                "node": "body",
                "prop": "pos",
                "keys": [[0.0, 0.0, 0.0, 0.0], [1.0, 0.0, 1.0, 0.0]]
            }
        ]
    }"#;
    s.insert_asset("walk.json", clip_json.as_bytes().to_vec());
    let src = r#"
quat_key(node="arm", t=0.0, q=(0.0, 0.0, 0.0, 1.0), ease="linear")
quat_key(node="arm", t=0.5, rot=(0.0, 0.0, 90.0), ease="cubic_in")
anim_clip("walk", path="walk.json", start=0.25, loop_mode="loop", fade_in=0.1, fade_out=0.2, weight=0.8)
"#;
    eval_script(&mut s, Dialect::Pipe, src).expect("quat_key and anim_clip should succeed");

    let track = s
        .anim
        .quat_tracks
        .iter()
        .find(|tr| tr.node == "arm")
        .expect("arm quat track missing");
    assert_eq!(track.keys.len(), 2, "expected 2 quat keys");
    assert_eq!(track.keys[0].ease, "linear");
    assert_eq!(track.keys[1].ease, "cubic_in");
    assert!((track.keys[1].q[2] - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-4);
    assert!((track.keys[1].q[3] - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-4);

    let clip = s
        .anim
        .clips
        .iter()
        .find(|c| c.name == "walk")
        .expect("walk anim clip missing");
    assert_eq!(clip.loop_mode, sculta_core::anim::LoopMode::Loop);
    assert!((clip.start - 0.25).abs() < 1e-5);
    assert!((clip.duration - 1.0).abs() < 1e-5);
    assert!((clip.fade_in - 0.1).abs() < 1e-5);
    assert!((clip.fade_out - 0.2).abs() < 1e-5);
    assert!((clip.weight - 0.8).abs() < 1e-5);
    assert!(!clip.anim.tracks.is_empty(), "clip tracks should be populated");
}


#[test]
fn world_pose_contact_dsl_bakes_native_ankle_under_moving_parent() {
    let mut scene=Scene::new();
    let src=r#"
bone(name="hips", at=(0,0,1), to=(0,0,1.2))
bone(name="thigh", at=(0,0,0.9), to=(0,0,0.5), parent="hips")
bone(name="shin", at=(0,0,0.5), to=(0,0,0.1), parent="thigh")
bone(name="foot", at=(0,0,0.1), to=(0,-0.15,0.1), parent="shin")
anim(fps=24)
key(node="hips",t=0,pos=(-0.1,0,-0.08),rot=(0,0,-10))
key(node="hips",t=1,pos=(0.15,0,-0.08),rot=(0,0,10))
foot_lock(chain=["thigh","shin","foot"],space="world_pose",t_start=0.25,t_end=0.75,pin=(0,0,0.15),pole=(0,-1,0.5),blend_frames=2)
"#;
    eval_script(&mut scene,Dialect::Pipe,src).expect("native pose contact DSL");
    assert_eq!(scene.anim.quat_tracks.len(),3);
    for f in 6..=18 {
        let ankle=sculta_core::rig::bone_world_head_at(&scene.rig,&scene.anim,"foot",(f as f32/24.) as f64).unwrap();
        assert!(ankle[0].abs()<1e-4 && ankle[1].abs()<1e-4 && (ankle[2]-0.15).abs()<1e-4, "frame {f}: {ankle:?}");
    }
}

/// Fixed-camera full-body authored rehearsal. This checks deformed visible
/// foot-surface vertices, not merely the abstract skeletal target.
#[test]
fn dressed_humanoid_contact_rehearsal_measures_skin_drift() {
    use sculta_core::rig::{bone_world_head_at, bone_world_segments_at, skin_part_positions};
    let original=include_str!("../../../../../examples/pose-contact/grounded-reach-base.sculta");
    let corrected=include_str!("../../../../../examples/pose-contact/grounded-reach-contact.sculta");
    assert!(corrected.starts_with(original));
    let mut baseline=Scene::new();
    let mut pinned=Scene::new();
    eval_script(&mut baseline,Dialect::Pipe,original).expect("base native rehearsal");
    eval_script(&mut pinned,Dialect::Pipe,corrected).expect("pinned native rehearsal");
    assert_eq!(baseline.rig,pinned.rig,"same editable rig and scoped weights");
    let mut errors=[Vec::<f64>::new(),Vec::<f64>::new()];
    let mut max_pin_error:f64=0.;
    let mut sole_min:f64=f64::INFINITY;
    let mut sole_max:f64=f64::NEG_INFINITY;
    for f in 6..=30 {
        let t=(f as f32/24.) as f64;
        for (name,expected) in [("foot_l",[-0.12,0.012,0.085]),("foot_r",[0.12,0.012,0.085])] {
            let actual=bone_world_head_at(&pinned.rig,&pinned.anim,name,t).unwrap();
            let err=(0..3).map(|i|(actual[i]-expected[i]).powi(2)).sum::<f64>().sqrt();
            max_pin_error=max_pin_error.max(err);
        }
    }
    for name in ["left_boot","right_boot"] {
        let model=baseline.get_part(name).unwrap();
        let same=pinned.get_part(name).unwrap();
        let rest:Vec<[f64;3]>=model.verts.iter().map(|v|[v.x,v.y,v.z]).collect();
        let other:Vec<[f64;3]>=same.verts.iter().map(|v|[v.x,v.y,v.z]).collect();
        assert_eq!(rest,other);
        assert_eq!(model.faces.len(),same.faces.len());
        let tris:Vec<[u32;3]>=(0..model.faces.len()).flat_map(|i|
            model.triangulate_face(i).into_iter().map(|tri|tri.map(|v|v as u32))
        ).collect();
        assert!(model.materials.iter().any(|m|m.base_color_tex.is_some()));
        let poses=|scene:&Scene,f:u32|skin_part_positions(
            &scene.rig,&scene.anim,name,&rest,&tris,(f as f32/24.) as f64
        ).unwrap().unwrap();
        let ref_old=poses(&baseline,6);
        let ref_new=poses(&pinned,6);
        for f in 6..=30 {
            for (slot,scene,reference) in [(0,&baseline,&ref_old),(1,&pinned,&ref_new)] {
                let vertices=poses(scene,f);
                if slot==1 {
                    let z=vertices.iter().map(|v|v[2]).fold(f64::INFINITY,f64::min);
                    sole_min=sole_min.min(z);
                    sole_max=sole_max.max(z);
                }
                for i in 0..rest.len() {
                    errors[slot].push((0..3).map(|j|(vertices[i][j]-reference[i][j]).powi(2)).sum::<f64>().sqrt());
                }
            }
        }
    }
    let samples=errors[0].len();
    assert!(samples>100);
    let mut p95=Vec::new();
    for v in &mut errors {
        v.sort_by(f64::total_cmp);
        p95.push(v[(v.len() as f64*0.95).floor() as usize]);
    }
    println!("native textured boot samples={samples}, original 3D p95 drift={:.6}m, world_pose p95={:.6}m; max ankle error={:.8}m",p95[0],p95[1],max_pin_error);
    println!("native boot min-z over all pinned samples: [{sole_min:.7},{sole_max:.7}]m");
    assert!(max_pin_error<1e-4,"ankle contact must not drift");
    assert!(sole_min>=-1e-4 && sole_max<0.01,"sole floated or penetrated: {sole_min} {sole_max}");
    assert!(p95[0]>0.02 && p95[1]<0.001, "visible boot skin did not stay put: {p95:?}");
    let mut lo:f64=180.;
    let mut hi:f64=0.;
    let mut max_step:f64=0.;
    let mut last=[None::<f64>,None::<f64>];
    for f in 0..=36 {
        let seg=bone_world_segments_at(&pinned.rig,&pinned.anim,(f as f32/24.) as f64).unwrap();
        for (k,(a,b)) in [("thigh_l","shin_l"),("thigh_r","shin_r")].into_iter().enumerate() {
            let a=seg.iter().find(|s|s.0==a).unwrap();
            let b=seg.iter().find(|s|s.0==b).unwrap();
            let d1:[f64;3]=std::array::from_fn(|i|a.2[i]-a.1[i]);
            let d2:[f64;3]=std::array::from_fn(|i|b.2[i]-b.1[i]);
            let len=|v:[f64;3]|v.iter().map(|x|x*x).sum::<f64>().sqrt();
            let dot=(0..3).map(|i|d1[i]*d2[i]).sum::<f64>()/(len(d1)*len(d2));
            let flex=dot.clamp(-1.,1.).acos().to_degrees();
            lo=lo.min(flex);hi=hi.max(flex);
            if let Some(prev)=last[k] {max_step=max_step.max((flex-prev).abs());}
            last[k]=Some(flex);
        }
    }
    println!("native knee flex throughout clip [{lo:.2},{hi:.2}]deg; max single-frame flex delta {max_step:.2}deg");
    assert!(hi>10. && hi<100. && max_step<30.,"knee solution collapsed or jumped");
    // Unrelated authored upper-body geometry must be unchanged by either leg.
    let m=baseline.get_part("torso").unwrap();
    let rest:Vec<[f64;3]>=m.verts.iter().map(|v|[v.x,v.y,v.z]).collect();
    let tris:Vec<[u32;3]>=(0..m.faces.len()).flat_map(|i|
        m.triangulate_face(i).into_iter().map(|tri|tri.map(|v|v as u32))
    ).collect();
    for f in 0..=36 {
        let at=(f as f32/24.) as f64;
        let a=skin_part_positions(&baseline.rig,&baseline.anim,"torso",&rest,&tris,at).unwrap().unwrap();
        let b=skin_part_positions(&pinned.rig,&pinned.anim,"torso",&rest,&tris,at).unwrap().unwrap();
        assert_eq!(a,b,"upper body altered at frame {f}");
    }
}

#[test]
fn scoped_skin_dsl_rejects_unknown_duplicate_and_geodesic_lists() {
    let initial=r#"
bone(name="a",at=(0,0,0),to=(0,0,1))
bone(name="b",at=(1,0,0),to=(1,0,1))
body = box(0.5,0.5,1)
"#;
    for binding in [
        r#"skin(part="body",bones=["missing"])"#,
        r#"skin(part="body",bones=["a","a"])"#,
        r#"skin(part="body",bones=["a"],method="geodesic")"#,
        r#"skin(part="body",bones=["a"],smooth=1)"#,
    ] {
        let mut scene=Scene::new();
        let script=format!("{initial}\n{binding}");
        assert!(eval_script(&mut scene,Dialect::Pipe,&script).is_err(),"accepted {binding}");
    }
}


#[test]
fn native_world_steps_textured_full_body_walk() {
    use sculta_core::rig::{bone_world_head_at,bone_world_segments_at,skin_part_positions,sample_limb_steps,LimbSteps,LimbStep};
    let old_src=include_str!("../../../../../examples/limb-steps/walking-step-base.sculta");
    let new_src=include_str!("../../../../../examples/limb-steps/walking-step-contact.sculta");
    assert!(new_src.starts_with(old_src));
    let mut old=Scene::new();let mut new=Scene::new();
    eval_script(&mut old,Dialect::Pipe,old_src).expect("old native walk");
    eval_script(&mut new,Dialect::Pipe,new_src).expect("new native walk");
    assert_eq!(old.rig,new.rig);
    let q=[0.,0.,0.,1.];
    let step=|lift,land,point,clearance,pitch_deg|LimbStep{lift,land,point,rotation:q,clearance,pitch_deg};
    let feet=[
        ("left_boot","foot_l",[-0.12,0.012,0.085],LimbSteps{initial_rotation:q,steps:vec![
            step(6,18,[-0.12,-0.408,0.085],0.10,12.),step(35,49,[-0.12,-0.808,0.085],0.085,10.)]}),
        ("right_boot","foot_r",[0.12,0.012,0.085],LimbSteps{initial_rotation:q,steps:vec![
            step(19,33,[0.12,-0.808,0.085],0.13,12.)]}),
    ];
    let mut old_drift=Vec::<f64>::new();let mut new_drift=Vec::<f64>::new();
    let mut stance_min=f64::INFINITY;let mut stance_max=f64::NEG_INFINITY;
    let mut swing_min=f64::INFINITY;let mut swing_peak:f64=0.;
    let mut max_pin:f64=0.;
    for (part,bone,initial,path) in feet {
        let mesh=old.get_part(part).unwrap();
        let rest:Vec<[f64;3]>=mesh.verts.iter().map(|v|v.to_array()).collect();
        assert_eq!(rest,new.get_part(part).unwrap().verts.iter().map(|v|v.to_array()).collect::<Vec<_>>());
        assert!(mesh.materials.iter().any(|m|m.base_color_tex.is_some()));
        let tris:Vec<[u32;3]>=(0..mesh.faces.len()).flat_map(|i|mesh.triangulate_face(i).into_iter().map(|tri|tri.map(|v|v as u32))).collect();
        let pose=|scene:&Scene,f:u32|skin_part_positions(&scene.rig,&scene.anim,part,&rest,&tris,(f as f32/24.) as f64).unwrap().unwrap();
        let mut reference:Option<(Vec<[f64;3]>,Vec<[f64;3]>)>=None;
        for f in 0..=60 {
            let (expected,_)=sample_limb_steps(initial,&path,f);
            let actual=bone_world_head_at(&new.rig,&new.anim,bone,(f as f32/24.) as f64).unwrap();
            let err=(0..3).map(|i|(actual[i]-expected[i]).powi(2)).sum::<f64>().sqrt();
            max_pin=max_pin.max(err);
            let (a,b)=(pose(&old,f),pose(&new,f));
            let z=b.iter().map(|p|p[2]).fold(f64::INFINITY,f64::min);
            let swing=path.steps.iter().any(|s|f>s.lift&&f<s.land);
            if swing {
                reference=None;swing_min=swing_min.min(z);swing_peak=swing_peak.max(z);
            } else {
                stance_min=stance_min.min(z);stance_max=stance_max.max(z);
                let (ar,br)=reference.get_or_insert_with(||(a.clone(),b.clone()));
                for (curr,prev,slot) in [(&a,&*ar,&mut old_drift),(&b,&*br,&mut new_drift)] {
                    for (p,r) in curr.iter().zip(prev.iter()) {
                        slot.push((0..3).map(|i|(p[i]-r[i]).powi(2)).sum::<f64>().sqrt());
                    }
                }
            }
        }
    }
    old_drift.sort_by(f64::total_cmp);new_drift.sort_by(f64::total_cmp);
    let p95=|v:&Vec<f64>|v[(v.len()*95/100).min(v.len()-1)];
    println!("native step boot samples {}, old/new stance p95 {:.6}/{:.9}m; max ankle {:.9}m; stance sole [{:.6},{:.6}]m, swing sole min/peak {:.6}/{:.6}m",
        old_drift.len(),p95(&old_drift),p95(&new_drift),max_pin,stance_min,stance_max,swing_min,swing_peak);
    assert!(max_pin<1e-4 && p95(&old_drift)>0.02 && p95(&new_drift)<1e-4);
    assert!(stance_min>=-1e-4 && stance_max<0.006);
    assert!(swing_min>=-1e-4 && swing_peak>0.05);
    let mut max_delta:f64=0.;let mut hi:f64=0.;let mut prior=[None::<f64>;2];
    for f in 0..=60 {
        let t=(f as f32/24.) as f64;
        let a=bone_world_segments_at(&old.rig,&old.anim,t).unwrap();
        let b=bone_world_segments_at(&new.rig,&new.anim,t).unwrap();
        for n in ["pelvis","spine","head","upper_arm_l","upper_arm_r","forearm_l","forearm_r","hand_l","hand_r"] {
            assert_eq!(a.iter().find(|s|s.0==n),b.iter().find(|s|s.0==n),"nonleg pose changed at {f}");
        }
        for (k,(u,l)) in [("thigh_l","shin_l"),("thigh_r","shin_r")].into_iter().enumerate(){
            let u=b.iter().find(|s|s.0==u).unwrap();let l=b.iter().find(|s|s.0==l).unwrap();
            let du:[f64;3]=std::array::from_fn(|i|u.2[i]-u.1[i]);
            let dl:[f64;3]=std::array::from_fn(|i|l.2[i]-l.1[i]);
            let len=|v:[f64;3]|v.iter().map(|x|x*x).sum::<f64>().sqrt();
            let ang=((0..3).map(|i|du[i]*dl[i]).sum::<f64>()/(len(du)*len(dl))).clamp(-1.,1.).acos().to_degrees();
            hi=hi.max(ang);
            if let Some(prev)=prior[k] { max_delta=max_delta.max((ang-prev).abs()); }
            prior[k]=Some(ang);
        }
    }
    println!("native step knee flex max {:.2}deg max delta {:.2}deg/frame",hi,max_delta);
    assert!(hi>20. && hi<125. && max_delta<35.);
}

#[test]
fn native_world_steps_rejects_invalid_or_overlapping_authoring() {
    let rig=r#"
bone(name="hips",at=(0,0,1),to=(0,0,1.2))
bone(name="upper",at=(0,0,0.9),to=(0,0,0.5),parent="hips")
bone(name="lower",at=(0,0,0.5),to=(0,0,0.1),parent="upper")
bone(name="terminal",at=(0,0,0.1),to=(0,-0.15,0.1),parent="lower")
anim(fps=24)
"#;
    for args in [
        r#"space="world_steps",steps=[[2.5,10,(0,-0.1,0.2),(0,0,0),0.08,10]]"#,
        r#"space="world_steps",steps=[[2,10,(0,-0.1,0.2),(0,0,0),-0.08,10]]"#,
        r#"space="world_steps",steps=[[2,10,(0,-0.1,0.2),(0,0,0),0.08,100]]"#,
        r#"space="world_steps",steps=[[2,10,(0,-0.1,0.2),(0,0,0),0.08,10],[8,18,(0,0,0.2),(0,0,0),0.08,10]]"#,
        r#"space="world_steps",steps=[[2,30,(0,-0.1,0.2),(0,0,0),0.08,10]]"#,
        r#"space="world_steps",steps=[[2,10,(0,-10,0.2),(0,0,0),0.08,10]]"#,
        r#"space="world_pose",steps=[[2,10,(0,-0.1,0.2),(0,0,0),0.08,10]]"#,
    ] {
        let mut scene=Scene::new();
        let s=format!("{rig}\nfoot_lock(chain=[\"upper\",\"lower\",\"terminal\"],t_start=0,t_end=1,pin=(0,0,0.2),pole=(0,-1,0.5),initial_rot=(0,0,0),blend_frames=0,{args})");
        assert!(eval_script(&mut scene,Dialect::Pipe,&s).is_err(),"accepted invalid step {args}");
    }
}

#[test]
fn native_world_prop_timed_pad_contact() {
    use sculta_core::rig::{bone_world_head_at,bone_world_segments_at,skin_part_positions};
    use sculta_core::anim::sample_rigid_prop_anchor;
    let src=include_str!("../../../../../examples/prop-contact/pad-base.sculta");
    let dst=include_str!("../../../../../examples/prop-contact/pad-contact.sculta");
    assert!(dst.starts_with(src));
    let mut old=Scene::new();let mut new=Scene::new();
    eval_script(&mut old,Dialect::Pipe,src).expect("unbound rig");
    eval_script(&mut new,Dialect::Pipe,dst).expect("prop-bound rig");
    assert_eq!(old.rig,new.rig);
    let mesh=old.get_part("r_glove").unwrap();
    let rest:Vec<_>=mesh.verts.iter().map(|v|v.to_array()).collect();
    let tris:Vec<[u32;3]>=(0..mesh.faces.len()).flat_map(|i|mesh.triangulate_face(i).into_iter().map(|tri|tri.map(|v|v as u32))).collect();
    let mut max_error:f64=0.; let mut old_sum=0.;let mut gap_min=f64::INFINITY;let mut gap_max=f64::NEG_INFINITY;
    let mut max_wrist_v:f64=0.;let mut prior=None::<[f64;3]>;
    let d=|a:[f64;3],b:[f64;3]|(0..3).map(|i|(a[i]-b[i]).powi(2)).sum::<f64>().sqrt();
    for f in 0..=48{
        let t=f64::from(f as f32/24.);
        let (target,_)=sample_rigid_prop_anchor(&new,"plate",[0.39,-0.20,0.94],t).unwrap();
        let a=bone_world_head_at(&old.rig,&old.anim,"hand_r",t).unwrap();
        let b=bone_world_head_at(&new.rig,&new.anim,"hand_r",t).unwrap();
        if let Some(p)=prior {max_wrist_v=max_wrist_v.max(d(p,b)*24.);}
        prior=Some(b);
        if f>=12 && f<=40 {
            max_error=max_error.max(d(target,b));old_sum+=d(target,a);
            let (face,q)=sample_rigid_prop_anchor(&new,"plate",[0.411,-0.253,0.899],t).unwrap();
            let m=sculta_core::instancing::quat_to_mat3(q);
            let normal=[m[0][1],m[1][1],m[2][1]];
            let glove=skin_part_positions(&new.rig,&new.anim,"r_glove",&rest,&tris,t).unwrap().unwrap();
            let signed_gap=|p:&[f64;3]|(0..3).map(|i|(p[i]-face[i])*normal[i]).sum::<f64>();
            let palm=glove.iter().min_by(|a,b|signed_gap(a).total_cmp(&signed_gap(b))).unwrap();
            let gap=signed_gap(palm);
            // Reject an apparent contact with only the infinite plane outside
            // the finite, bevel-excluded rectangular face of the actual pad.
            let x=(0..3).map(|i|(palm[i]-face[i])*m[i][0]).sum::<f64>();
            let z=(0..3).map(|i|(palm[i]-face[i])*m[i][2]).sum::<f64>();
            assert!(x.abs()<0.087 && z.abs()<0.057,"contact misses finite pad at {f}");
            gap_min=gap_min.min(gap);gap_max=gap_max.max(gap);
        }
        let sa=bone_world_segments_at(&old.rig,&old.anim,t).unwrap();
        let sb=bone_world_segments_at(&new.rig,&new.anim,t).unwrap();
        for n in ["pelvis","spine","head","thigh_l","shin_l","foot_l","thigh_r","shin_r","foot_r","upper_arm_l","forearm_l","hand_l"] {
            assert_eq!(sa.iter().find(|s|s.0==n),sb.iter().find(|s|s.0==n),"unrelated bone changed at {f}");
        }
        if f==0 || f==48 {assert_eq!(a,b,"outside blend");}
    }
    println!("prop contact old mean wrist error {:.6}m, new max {:.9}m, physical mitten/plate gap [{:.6},{:.6}]m, max wrist velocity {:.3}m/s",old_sum/29.,max_error,gap_min,gap_max,max_wrist_v);
    assert!(old_sum/29.>0.1 && max_error<1e-4);
    assert!(gap_min> -0.003 && gap_max<0.004);
    assert!(max_wrist_v<3.0);
}

#[test]
fn native_world_prop_invalid_inputs_fail_closed() {
    let base=include_str!("../../../../../examples/prop-contact/pad-base.sculta");
    let cmd=r#"foot_lock(chain=["upper_arm_r","forearm_r","hand_r"],space="world_prop",prop="plate",prop_rot=(0,0,0),pin=(0.39,-0.20,0.94),pole=(0.85,0.10,0.98),t_start=0.5,t_end=1.666666666667,blend_frames=8)"#;
    for bad in [cmd.replace("prop=\"plate\"","prop=\"absent\""),
        cmd.replace("prop=\"plate\"","prop=\"r_glove\""),cmd.replace("t_start=0.5","t_start=0.51"),
        cmd.replace("blend_frames=8","blend_frames=0"),cmd.replace("pin=(0.39,-0.20,0.94)","pin=(10,0,0)")] {
        let mut s=Scene::new();
        assert!(eval_script(&mut s,Dialect::Pipe,&format!("{base}\n{bad}")).is_err(),"accepted {bad}");
    }
    let mut s=Scene::new();
    assert!(eval_script(&mut s,Dialect::Pipe,&format!("{base}\nkey(node=\"plate\",t=0,scale=(1,2,1))\n{cmd}")).is_err());
}

#[test]
fn native_world_prop_rebake_follows_revised_prop_pose() {
    use sculta_core::rig::bone_world_head_at;
    use sculta_core::anim::sample_rigid_prop_anchor;
    let src=include_str!("../../../../../examples/prop-contact/pad-contact.sculta");
    let revised=src.replace("pos=(0,0,0.23),rot=(0,0,-14)","pos=(0.03,0,0.18),rot=(0,0,8)");
    assert_ne!(src,revised);
    let mut a=Scene::new();let mut b=Scene::new();
    eval_script(&mut a,Dialect::Pipe,src).unwrap();
    eval_script(&mut b,Dialect::Pipe,&revised).unwrap();
    let t=1.5;
    let hand_a=bone_world_head_at(&a.rig,&a.anim,"hand_r",t).unwrap();
    let hand_b=bone_world_head_at(&b.rig,&b.anim,"hand_r",t).unwrap();
    let (goal,_)=sample_rigid_prop_anchor(&b,"plate",[0.39,-0.20,0.94],t).unwrap();
    let dist=|p:[f64;3],q:[f64;3]|(0..3).map(|i|(p[i]-q[i]).powi(2)).sum::<f64>().sqrt();
    assert!(dist(hand_a,goal)>0.02 && dist(hand_b,goal)<1e-4);
}
