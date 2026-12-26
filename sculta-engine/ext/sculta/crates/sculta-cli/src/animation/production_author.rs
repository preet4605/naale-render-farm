//! Explicit, revision-bound authoring actions. A changed plan always starts a new review.
use super::{
    production_acting::ActingBeat,
    production_design::Design,
    production_project::{CameraWaypoint,LensPath,Lighting,Production,Shot},
    production_sound::Dialogue, production_tracks::Tracks,
};
use serde::Deserialize;
use serde_json::{json,Value};
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthorRequest { pub expected_revision:u32,pub operations:Vec<Edit> }
#[derive(Deserialize)]
#[serde(tag="op",rename_all="snake_case",deny_unknown_fields)]
pub enum Edit {
    ReplaceTimeline { frame_count:u32, #[serde(default)] performance_cuts:Option<[u32;2]>, shots:Vec<Shot>, release_frame:u32 },
    SetCamera { shot:String,purpose:String,path:LensPath,#[serde(default)] waypoints:Vec<CameraWaypoint> },
    SetWalkDistance { meters:f64 },
    ReplaceActing { beats:Vec<ActingBeat> },
    ReplaceDesign { design:Design },
    SetLighting { lighting:Lighting },
    ReplaceAudioTracks { audio_tracks:Tracks },
    SetDialogue { line:Dialogue },
    RemoveDialogue { id:String },
}
pub fn change(base:&Production,req:AuthorRequest)->Result<(Production,Value),String>{
    base.validate()?;
    if req.expected_revision!=base.revision{return Err("E_STALE_REVISION: reload the reviewed plan before editing".into());}
    if req.operations.is_empty()||req.operations.len()>16{return Err("E_AUTHORED_COUNT: 1..=16 explicit operations required".into());}
    let mut next=base.clone(); let mut seen=BTreeSet::new(); let mut ordered=Vec::new();
    for (i,op) in req.operations.into_iter().enumerate(){
        let key=match op{
            Edit::ReplaceTimeline{frame_count,performance_cuts,shots,release_frame}=>{
                if i!=0{return Err("E_AUTHOR_ORDER: replace_timeline must be the first operation".into());}
                next.frame_count=frame_count;next.performance_cuts=performance_cuts;next.shots=shots;next.release_frame=release_frame;
                "timeline".to_owned()
            }
            Edit::SetCamera{shot,purpose,path,waypoints}=>{
                let found=next.shots.iter_mut().find(|s|s.id==shot).ok_or_else(||format!("E_UNKNOWN_SHOT: {shot}"))?;
                found.purpose=purpose;found.path=path;found.waypoints=waypoints; format!("camera/{shot}")
            }
            Edit::SetWalkDistance{meters}=>{next.travel_m=meters;"walk_distance".into()}
            Edit::ReplaceActing{beats}=>{next.acting=beats;"acting".into()}
            Edit::ReplaceDesign{design}=>{next.design=design;"scene_design".into()}
            Edit::SetLighting{lighting}=>{next.lighting=lighting;"lighting".into()}
            Edit::ReplaceAudioTracks{audio_tracks}=>{next.audio_tracks=audio_tracks;"audio_tracks".into()}
            Edit::SetDialogue{line}=>{
                let key=format!("dialogue/{}",line.id);
                if let Some(d)=next.dialogue.iter_mut().find(|old|old.id==line.id){*d=line;}else{next.dialogue.push(line);}
                key
            }
            Edit::RemoveDialogue{id}=>{
                let at=next.dialogue.iter().position(|l|l.id==id).ok_or_else(||format!("E_UNKNOWN_DIALOGUE: {id}"))?;
                next.dialogue.remove(at);format!("dialogue/{id}")
            }
        };
        if !seen.insert(key.clone()) {return Err(format!("E_AUTHOR_CONFLICT: two operations targeted {key}"));}
        ordered.push(key);
    }
    if &next==base{return Err("E_AUTHOR_NOOP: no values changed".into());}
    next.revision=base.revision.checked_add(1).ok_or("E_REVISION: revision overflow")?;
    next.validate()?;
    let prior=base.shots.iter().skip(1).map(|s|s.start).collect::<Vec<_>>();
    let cuts=next.shots.iter().skip(1).map(|s|s.start).collect::<Vec<_>>();
    let receipt=json!({"status":"authoring_draft_not_approved","revision":[base.revision,next.revision],
        "changed_action_scopes":ordered,"editorial_cut_points":[prior,cuts],"performance_cut_points":[base.action_cuts(),next.action_cuts()],
        "fresh_review_required":true,"note":"This is not a protected release-only retake."});
    Ok((next,receipt))
}

#[cfg(test)] mod tests {
 use super::*;
 #[test] fn scope_fails_atomically_on_bad_timeline_duplicate_or_stale_revision(){
   let p=Production::fixture("review direction");
   let apply=|value| change(&p,serde_json::from_value(value).unwrap());
   let valid=apply(json!({"expected_revision":1,"operations":[{"op":"set_walk_distance","meters":3.2}]})).unwrap().0;
   assert_eq!(valid.revision,2);assert_eq!(valid.travel_m,3.2);assert_eq!(valid.shots,p.shots);assert!(p.scoped_diff(&valid,8).is_err());
   let duplicate=json!({"expected_revision":1,"operations":[{"op":"set_walk_distance","meters":3.2},{"op":"set_walk_distance","meters":3.4}]});
   assert!(apply(duplicate).unwrap_err().contains("E_AUTHOR_CONFLICT"));
   assert!(apply(json!({"expected_revision":4,"operations":[{"op":"set_walk_distance","meters":3.2}]})).unwrap_err().contains("E_STALE_REVISION"));
   let mut shortened=p.shots.clone();shortened[1].start+=2;
   assert!(apply(json!({"expected_revision":1,"operations":[{"op":"replace_timeline","frame_count":516,"performance_cuts":[144,336],"release_frame":250,"shots":shortened}]})).unwrap_err().contains("E_SHOT"));
   assert_eq!(p.travel_m,3.0);
 }
}
