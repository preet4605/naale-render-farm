//! Delivery-only, integer frame-grid sampling of authored skeletal rotation overlays.
//! Does not modify native layers or claim exact interpolation between samples.
use crate::anim::{AnimProp, LoopMode, QuatAnimKey, QuatAnimTrack, SceneAnim};
use crate::rig::SkinMode;
use crate::Scene;
use std::collections::BTreeSet;

/// Output samples and native joint round-trip errors, measured after a fresh GLB import.
pub struct TakeAudit {
    pub frames: usize,
    pub bones: usize,
    pub skinned_parts: usize,
    pub overlay_bones: usize,
    pub checked_skinned_vertices: usize,
    pub max_rot_rad: f64,
    pub max_pos_m: f64,
    pub max_scale: f64,
}

fn valid_tracks(a: &SceneAnim, scene: &Scene, rotation_only: bool) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for tr in &a.tracks {
        if !scene.rig.has_bone(&tr.node) || (rotation_only && tr.prop != AnimProp::Rot) {
            return Err(format!("unsupported non-skeletal or non-rotation channel '{}'",tr.node));
        }
        let kind = match tr.prop {AnimProp::Pos=>0, AnimProp::Rot=>1, AnimProp::Scale=>2};
        if !seen.insert((tr.node.as_str(),kind)) || tr.keys.is_empty() ||
           tr.keys.windows(2).any(|w| w[0].t >= w[1].t) ||
           tr.keys.iter().any(|k| !k.t.is_finite() || k.t < 0. || !k.v.iter().all(|v|v.is_finite())) {
            return Err(format!("invalid skeletal key track '{}'",tr.node));
        }
        if tr.prop == AnimProp::Scale && tr.keys.iter().any(|k| k.v.iter().any(|s| (*s-1.).abs()>1.0e-7)) {
            return Err("non-rigid animated scale not supported for this take".into());
        }
    }
    for qt in &a.quat_tracks {
        if !scene.rig.has_bone(&qt.node) || !seen.insert((qt.node.as_str(),1)) ||
           qt.keys.is_empty() || qt.keys.windows(2).any(|w| w[0].t>=w[1].t) ||
           qt.keys.iter().any(|k| !k.t.is_finite() || k.t<0. || !k.q.iter().all(|v|v.is_finite()) ||
               (k.q.iter().map(|v|v*v).sum::<f64>()-1.).abs()>1.0e-4) {
            return Err(format!("unknown joint, conflicting or malformed quaternion channel '{}'",qt.node));
        }
    }
    if !a.constraints.is_empty() || !a.scalar_tracks.is_empty() || !a.camera_shakes.is_empty() || !a.parents.is_empty() {
        return Err("non-skeletal constraints, parent, scalar or camera tracks cannot be flattened by this command".into());
    }
    Ok(())
}

fn flat(scene: &Scene, fps: u32) -> Result<(SceneAnim,usize,usize), String> {
    let src=&scene.anim;
    if !(1..=120).contains(&fps) { return Err("integer take FPS must be in 1..=120".into()); }
    if scene.rig.skins.is_empty() || scene.rig.bones.is_empty() ||
       scene.rig.skins.iter().any(|s|s.skinning!=SkinMode::Lbs) {
        return Err("requires a skinned linear blend (LBS) rig; glTF does not encode DQS".into());
    }
    if scene.rig.bones.iter().filter(|b|b.parent.is_none()).count()!=1 {
        return Err("requires a single connected skeleton root".into());
    }
    if scene.rig.skins.iter().try_fold(0usize,|n,s|crate::rig::bind_mesh(scene,&s.part).ok().and_then(|m|n.checked_add(m.verts.len()))).is_none_or(|n|n>1_000_000){
        return Err("missing skinned part or more than 1M skinned vertices".into());
    }
    if !scene.vertex_cache.is_empty() || !scene.shapes.keys.is_empty() || !scene.shapes.weights.is_empty() ||
       !scene.lighting.camera_cuts.is_empty() || scene.lighting.stylize.as_ref().is_some_and(|x|x.step_anim_fps.is_some()) {
        return Err("morphs, cached deformation, camera cuts and stepped render-time retiming are outside the skeletal take scope".into());
    }
    if src.clips.is_empty() || src.clips.len()>64 { return Err("requires 1..64 authored skeletal rotation overlays".into()); }
    valid_tracks(src,scene,false)?;
    let mut targets=BTreeSet::new();
    let mut total_keys:usize=src.tracks.iter().map(|t|t.keys.len()).chain(src.quat_tracks.iter().map(|t|t.keys.len())).sum();
    for c in &src.clips {
        if !c.rotation_overlay || c.loop_mode!=LoopMode::Once || !c.anim.clips.is_empty() ||
           ![c.start,c.duration,c.fade_in,c.fade_out,c.weight].iter().all(|v|v.is_finite()) ||
           c.start<0. || c.duration<=0. || c.fade_in<=0. || c.fade_out<=0. ||
           c.fade_in+c.fade_out>c.duration || !(0.0..=1.0).contains(&c.weight) || c.anim.duration()>c.duration ||
           !((c.start+c.duration).is_finite()) || (c.anim.quat_tracks.is_empty() && c.anim.tracks.is_empty()) {
            return Err("only finite ordered once rotation overlays with positive, non-overlapping fades are supported".into());
        }
        valid_tracks(&c.anim,scene,true)?;
        for tr in &c.anim.tracks { targets.insert(tr.node.as_str());total_keys=total_keys.saturating_add(tr.keys.len()); }
        for tr in &c.anim.quat_tracks { targets.insert(tr.node.as_str());total_keys=total_keys.saturating_add(tr.keys.len()); }
    }
    let duration=f64::from(src.duration());
    let last=(duration * f64::from(fps)).round();
    if !last.is_finite() || !(1.0..=4095.).contains(&last) ||
       (duration as f32)!=(last as f32/fps as f32) {
        return Err("take end must lie on this FPS grid (2..4096 samples, including both ends)".into());
    }
    let frames=last as usize+1;
    if frames.saturating_mul(scene.rig.bones.len())>131072 || frames.saturating_mul(total_keys)>8_000_000 {
        return Err("take exceeds bounded joint/key sampling budget; split or simplify the take".into());
    }
    let mut a=src.clone();
    a.fps=fps as f32;
    a.clips.clear();
    a.tracks.retain(|tr|tr.prop!=AnimProp::Rot || !targets.contains(tr.node.as_str()));
    a.quat_tracks.retain(|tr|!targets.contains(tr.node.as_str()));
    for &node in &targets {
        let mut keys=Vec::with_capacity(frames);
        for frame in 0..frames {
            let time=frame as f64/f64::from(fps);
            let q=src.keyed_pose_at(node,time).rot;
            if !q.iter().all(|v|v.is_finite()) || (q.iter().map(|v|v*v).sum::<f64>()-1.).abs()>1.0e-4 {
                return Err(format!("non-unit composed rotation on '{node}', frame {frame}"));
            }
            keys.push(QuatAnimKey{t:time as f32,q,ease:"linear".into()});
        }
        a.quat_tracks.push(QuatAnimTrack{node:node.to_owned(),keys});
    }
    Ok((a,frames,targets.len()))
}

/// Bake a new portable *skeletal* take from an evaluated scene. Native scene and
/// clip resources are never mutated. Standard glTF LINEAR between grid samples;
/// source envelopes/constraints are not serialized. Fail before publishing if
/// a supported joint transform does not survive reopening at any sample.
pub fn bake(scene:&Scene,fps:u32)->Result<(Vec<u8>,TakeAudit),String>{
    let (anim,frames,overlay_bones)=flat(scene,fps)?;
    let mut export=scene.clone();
    export.anim=anim;
    let bytes=export.export_scene_glb_bytes(true).map_err(|e|e.to_string())?;
    check_glb_joint_targets(&bytes)?;
    let mut reopened=Scene::new(); reopened.unit=scene.unit;
    reopened.insert_asset("flattened.glb",bytes.clone());
    reopened.import_glb_rigged_with_anim("flattened.glb",Some(true),Some("sculta")).map_err(|e|e.to_string())?;
    // Re-read keys have to keep the actual requested time domain, not just match a
    // static held pose at the tested endpoints. All standard paths are sampled.
    let grid_ok=|times:&[f32]| times.len()==frames && times.iter().enumerate().all(|(i,t)|*t==i as f32/fps as f32);
    if reopened.anim.tracks.iter().any(|tr|!grid_ok(&tr.keys.iter().map(|k|k.t).collect::<Vec<_>>())) ||
       reopened.anim.quat_tracks.iter().any(|tr|!grid_ok(&tr.keys.iter().map(|k|k.t).collect::<Vec<_>>())) ||
       reopened.anim.duration()!=(frames-1) as f32/fps as f32 {
        return Err("re-opened animation is not on the declared whole frame grid".into());
    }
    let checked_skinned_vertices=check_weights(scene,&reopened)?;
    let mut audit=TakeAudit{checked_skinned_vertices,frames,bones:scene.rig.bones.len(),skinned_parts:scene.rig.skins.len(),overlay_bones,
        max_rot_rad:0.,max_pos_m:0.,max_scale:0.};
    if scene.rig.bones.len()!=reopened.rig.bones.len() || scene.rig.skins.len()!=reopened.rig.skins.len() {
        return Err("re-opened GLB changed joint or skin count".into());
    }
    for skin in &scene.rig.skins {
        if !reopened.rig.skins.iter().any(|s| s.part==skin.part) {
            return Err(format!("re-opened GLB lost skinned part '{}'",skin.part));
        }
    }
    for bone in &scene.rig.bones {
        let j=reopened.rig.bone_index(&bone.name).ok_or_else(||format!("missing joint '{}' on re-open",bone.name))?;
        let rb=&reopened.rig.bones[j];
        if bone.parent!=rb.parent { return Err(format!("changed joint parent '{}'",bone.name)); }
        let m=scene.unit.meters_per_unit();
        let rest_err=(0..3).map(|i|((bone.head[i]-rb.head[i])*m).powi(2)).sum::<f64>().sqrt();
        if !rest_err.is_finite() || rest_err>0.00002 { return Err(format!("incompatible joint bind '{}' ({rest_err}m)",bone.name)); }
        for frame in 0..frames {
            let t=frame as f64/f64::from(fps);
            let a=scene.anim.keyed_pose_at(&bone.name,t);let b=reopened.anim.keyed_pose_at(&bone.name,t);
            let aa=a.rot.iter().map(|q|q*q).sum::<f64>();let bb=b.rot.iter().map(|q|q*q).sum::<f64>();
            let dp=a.rot.iter().zip(b.rot).map(|(x,y)|x*y).sum::<f64>().abs()/(aa*bb).sqrt();
            let angle=2.*dp.clamp(0.,1.).acos();
            let delta=(0..3).map(|i|((a.pos[i]-b.pos[i])*m).powi(2)).sum::<f64>().sqrt();
            let scale=(0..3).map(|i|(a.scale[i]-b.scale[i]).abs()).fold(0.,f64::max);
            if !angle.is_finite() || !delta.is_finite() || !scale.is_finite() ||
               angle>0.0001 || delta>0.00002 || scale>0.00001 {
                return Err(format!("re-open mismatch at frame {frame}, joint '{}' (rad={angle}, metres={delta}, scale={scale})",bone.name));
            }
            audit.max_rot_rad=audit.max_rot_rad.max(angle);audit.max_pos_m=audit.max_pos_m.max(delta);
            audit.max_scale=audit.max_scale.max(scale);
        }
    }
    Ok((bytes,audit))
}


/// Match every actual skinned rest vertex and effective named influence row. Source
/// glTF vertices have already been canonicalized by import, but packing may reorder
/// their array. Ambiguous/seam or changed meshes are rejected rather than guessed.
fn check_weights(a:&Scene,b:&Scene) -> Result<usize,String> {
    use std::collections::BTreeMap;
    let mut count=0usize;
    for skin in &a.rig.skins {
        let n=&skin.part;
        let am=crate::rig::bind_mesh(a,n)?;let bm=crate::rig::bind_mesh(b,n)?;
        if am.verts.len()!=bm.verts.len() { return Err(format!("re-open changed bound vertex count for '{n}'")); }
        count=count.checked_add(am.verts.len()).ok_or("skinned vertex count overflow")?;
        if count>1_000_000 { return Err("skeletal take exceeds 1M skinned vertices".into()); }
        let aw=crate::rig::portable_mesh_weights(a,skin)?;
        let bw=b.rig.imported_weights.get(n).ok_or("missing re-opened imported weights")?;
        if aw.len()!=am.verts.len() || bw.len()!=bm.verts.len(){return Err("incomplete resolved weight table".into());}
        let m=a.unit.meters_per_unit();
        // Match what GLB actually stores: IEEE f32 positions in METRES,
        // not separately rounded source/reopen model-unit decimal buckets.
        // Multiplying back a centimetre or millimetre on re-import can move
        // an otherwise physically identical vertex across any rounded key.
        let packed=|p:[f64;3]|p.map(|v|(v*m) as f32);
        let bits=|p:[f32;3]|p.map(|v|if v==0.{0}else{v.to_bits()});
        let cell=|p:[f32;3]|p.map(|v|(f64::from(v)*1e6).floor() as i64);
        let points:Vec<_>=bm.verts.iter().map(|v|packed(v.to_array())).collect();
        let mut indices=BTreeMap::new();let mut buckets=BTreeMap::<[i64;3],Vec<usize>>::new();
        for (i,&p) in points.iter().enumerate(){
            if p.iter().any(|v|!v.is_finite()) || indices.insert(bits(p),i).is_some() {
                return Err(format!("ambiguous or nonfinite reopened skinned vertex in '{n}'"));
            }
            buckets.entry(cell(p)).or_default().push(i);
        }
        let mut used=vec![false;points.len()];
        for (i,v) in am.verts.iter().enumerate() {
            let native=v.to_array();let p=packed(native);
            if p.iter().any(|x|!x.is_finite()) {return Err(format!("nonfinite source bind in '{n}'"));}
            let j=if let Some(&j)=indices.get(&bits(p)){j}else{
                // Fallback only when unique within half a micrometre. Never
                // silently choose between two nearby source/packed seam rows.
                let c=cell(p);let mut hit=None;
                for dz in -1..=1 {for dy in -1..=1 {for dx in -1..=1 {
                    let b=[c[0].saturating_add(dx),c[1].saturating_add(dy),c[2].saturating_add(dz)];
                    for &k in buckets.get(&b).into_iter().flatten(){
                        let d=(0..3).map(|ax|(f64::from(p[ax])-f64::from(points[k][ax])).powi(2)).sum::<f64>();
                        if d<=2.5e-13 && hit.replace(k).is_some(){return Err(format!("ambiguous close rest vertices in '{n}'"));}
                    }
                }}}
                hit.ok_or_else(||format!("unmatched skinned rest vertex {i} in '{n}'"))?
            };
            if std::mem::replace(&mut used[j],true) {return Err(format!("non-bijective rest vertices in '{n}'"));}
            let actual=bm.verts[j].to_array();
            let displacement=(0..3).map(|axis|((native[axis]-actual[axis])*m).powi(2)).sum::<f64>().sqrt();
            if !displacement.is_finite() || displacement>2e-5{return Err(format!("rest vertex differs by {displacement}m in '{n}'"));}
            let names=|scene:&Scene,row:&crate::rig::VertexSkin|->Result<BTreeMap<String,f64>,String>{
                let mut values=BTreeMap::new();let sum=row.weights.iter().sum::<f32>();
                if !sum.is_finite() || (sum-1.).abs()>1e-5 || row.weights.iter().any(|w|*w<0.){
                    return Err(format!("invalid normalized skin weights in '{n}'")); }
                for (&joint,weight) in row.joints.iter().zip(row.weights) {
                    if weight>0. {let bone=scene.rig.bones.get(joint as usize).ok_or("invalid skin joint")?;
                     *values.entry(bone.name.clone()).or_insert(0.)+=f64::from(weight);}
                }Ok(values)
            };
            let x=names(a,&aw[i])?;let y=names(b,&bw[j])?;
            if x.len()!=y.len() || x.iter().any(|(k,w)|y.get(k).is_none_or(|z|(w-z).abs()>1e-6)){
                return Err(format!("lost named skin influence in '{n}' vertex {i}")); }
        }
    }
    Ok(count)
}

/// A standard viewer applies channels to node *indices*, not display names.
/// Guard against legacy name resolution choosing a colliding mesh/light node;
/// a zero-rotation track could otherwise pass a numerical pose check by luck.
fn check_glb_joint_targets(bytes:&[u8])->Result<(),String>{
    let len=bytes.get(12..16).and_then(|s|<[u8;4]>::try_from(s).ok()).map(u32::from_le_bytes).ok_or("missing GLB JSON length")? as usize;
    let end=20usize.checked_add(len).ok_or("invalid GLB chunk")?;
    let g:serde_json::Value=serde_json::from_slice(bytes.get(20..end).ok_or("missing GLB JSON")?).map_err(|e|e.to_string())?;
    let skins=g["skins"].as_array().ok_or("missing exported skin")?;
    let animations=g["animations"].as_array().ok_or("missing exported take")?;
    if skins.len()!=1 || animations.len()!=1 || animations[0]["name"]!="sculta"{return Err("requires one exported skeleton and one unambiguous composed take".into());}
    let js=skins[0]["joints"].as_array().ok_or("missing exported joints")?;
    let joint_ids=js.iter().map(|v|v.as_u64().ok_or("invalid joint node")).collect::<Result<BTreeSet<_>,_>>()?;
    let channels=animations[0]["channels"].as_array().ok_or("missing exported joint channels")?;
    let mut seen=BTreeSet::new();
    for ch in channels {
        let node=ch["target"]["node"].as_u64().ok_or("missing animation target")?;
        let path=ch["target"]["path"].as_str().ok_or("missing animation path")?;
        if !joint_ids.contains(&node) || !matches!(path,"translation"|"rotation"|"scale") || !seen.insert((node,path)) {
            return Err("exported animation contains an ambiguous or non-joint target".into());
        }
    }
    Ok(())
}
