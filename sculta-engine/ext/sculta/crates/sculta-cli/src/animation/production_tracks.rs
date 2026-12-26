//! Editable 48 kHz track buses, time-based level envelopes and original PCM inserts.
//! No network, loudness normalization, implicit retiming or arbitrary script execution.
use super::prepared_voice::{decode,encode,wav_pcm,MAX_LINE_SAMPLES};
use serde::{Deserialize,Serialize};
use serde_json::{json,Value};

#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum Bus { Room, Steps, KeyContact, KeyRelease }
impl Bus {fn label(self)->&'static str{match self{Self::Room=>"room",Self::Steps=>"steps",Self::KeyContact=>"key_contact",Self::KeyRelease=>"key_release"}}}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GainKey {pub frame:u32,pub percent:u16}
#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fader {pub bus:Bus,pub points:Vec<GainKey>}
#[derive(Clone,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sound {
    version:u32,label:String,rights_confirmed:bool,sample_frames:usize,peak:i32,pcm_base64:String,
}
impl std::fmt::Debug for Sound {
 fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{
     f.debug_struct("Sound").field("label",&self.label).field("sample_frames",&self.sample_frames).finish_non_exhaustive()
 }
}
#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Insert {
    pub id:String,pub frame:u32,pub source:Sound,pub gain_percent:u16,pub pan:i8,
    #[serde(default)] pub trim_in:usize,
    #[serde(default,skip_serializing_if="Option::is_none")] pub trim_end:Option<usize>,
    #[serde(default)] pub fade_samples:u16,
}
#[derive(Clone,Debug,Default,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tracks {
    #[serde(default,skip_serializing_if="Vec::is_empty")] pub faders:Vec<Fader>,
    #[serde(default,skip_serializing_if="Vec::is_empty")] pub inserts:Vec<Insert>,
}
fn safe_id(s:&str)->bool{(1..=28).contains(&s.len())&&s.as_bytes()[0].is_ascii_lowercase()&&s.bytes().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()||b==b'_')}
fn safe_label(s:&str)->bool{!s.trim().is_empty()&&s.len()<=140&&!s.chars().any(|c|c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))}
fn sample(d:&[u8])->i32{i32::from(i16::from_le_bytes([d[0],d[1]]))}
fn peak(d:&[u8])->Result<i32,String>{
 let p=d.chunks_exact(2).map(|s|sample(s).abs()).max().unwrap_or(0);
 if !(32..32767).contains(&p){return Err("E_TRACK_SOURCE_LEVEL: sound must contain a signal and cannot be full-scale".into());}Ok(p)
}
pub fn prepare(wav:&[u8],label:&str,rights_confirmed:bool)->Result<Sound,String>{
 if !rights_confirmed||!safe_label(label){return Err("E_TRACK_PROVENANCE: rights confirmation and brief source label required".into());}
 let bytes=wav_pcm(wav)?;
 Ok(Sound{version:1,label:label.to_owned(),rights_confirmed,sample_frames:bytes.len()/2,peak:peak(bytes)?,pcm_base64:encode(bytes)})
}
impl Sound {
 fn pcm(&self)->Result<Vec<u8>,String>{
    if self.version!=1||!self.rights_confirmed||!safe_label(&self.label)|| !(2400..=MAX_LINE_SAMPLES).contains(&self.sample_frames){return Err("E_TRACK_PREPARED: invalid metadata or sample cap".into());}
    let raw=decode(&self.pcm_base64,self.sample_frames*2)?;
    if peak(&raw)?!=self.peak{return Err("E_TRACK_PREPARED: sample peak changed".into());}
    Ok(raw)
 }
}
fn frame_sample(frame:u32,fps:u32)->usize{((u64::from(frame)*48_000+u64::from(fps/2))/u64::from(fps)) as usize}
impl Tracks {
 pub fn is_empty(&self)->bool{self.faders.is_empty()&&self.inserts.is_empty()}
 pub fn validate(&self,count:u32,fps:u32)->Result<(),String>{
    if fps==0||self.faders.len()>4||self.inserts.len()>8{return Err("E_TRACK_BUDGET: at most four faders and eight inserts".into());}
    let mut buses=std::collections::BTreeSet::new();
    for f in &self.faders{
      if !buses.insert(f.bus)||!(1..=12).contains(&f.points.len())||f.points[0].frame!=0
        || f.points.iter().any(|p|p.frame>=count||p.percent>160)||f.points.windows(2).any(|p|p[0].frame>=p[1].frame){
        return Err(format!("E_TRACK_KEYS: {} needs an ordered frame-0 envelope, 0..=160 percent",f.bus.label()));
      }
    }
    let (mut sum,mut ids)=(0usize,std::collections::BTreeSet::new());let total=frame_sample(count,fps);
    for v in &self.inserts{
      if !safe_id(&v.id)||!ids.insert(&v.id)||v.frame>=count||v.gain_percent>140||!(-100..=100).contains(&v.pan){
        return Err(format!("E_TRACK_INSERT {}: bad ID, pan, gain or start",v.id));
      }
      let raw=v.source.pcm()?; sum+=raw.len()/2;
      let end=v.trim_end.unwrap_or(v.source.sample_frames);
      if v.trim_in>=end||end>v.source.sample_frames||usize::from(v.fade_samples)*2>=end-v.trim_in
        || frame_sample(v.frame,fps)+(end-v.trim_in)>total{
        return Err(format!("E_TRACK_TRIM {}: invalid trim/fade or over-tail scheduling",v.id));
      }
    }
    if sum>288_000{return Err("E_TRACK_BUDGET: embedded sound bank may be at most six seconds in aggregate".into());}
    Ok(())
 }
 pub fn changes(&self,bus:Bus)->bool{self.faders.iter().any(|p|p.bus==bus)}
 fn gain(&self,bus:Bus,i:usize,fps:u32)->i64{
    let Some(f)=self.faders.iter().find(|p|p.bus==bus)else{return 100*256;};
    let j=f.points.partition_point(|p|frame_sample(p.frame,fps)<=i);
    if j==0{return i64::from(f.points[0].percent)*256;}
    let a=f.points[j-1];let va=i64::from(a.percent)*256;
    let Some(b)=f.points.get(j)else{return va;};
    let fa=frame_sample(a.frame,fps) as i64;let fb=frame_sample(b.frame,fps) as i64;
    va+(i64::from(b.percent)*256-va)*(i as i64-fa)/(fb-fa).max(1)
 }
 pub fn apply_to(&self,bus:Bus,from:usize,fps:u32,dst:&mut [[i32;2]]){
    if !self.changes(bus){return;}
    for (i,e) in dst.iter_mut().enumerate(){let n=self.gain(bus,from+i,fps);for v in e{*v=(i64::from(*v)*n/(100*256)) as i32;}}
 }
 pub fn inserts_into(&self,dst:&mut [[i32;2]],fps:u32,cues:&mut Vec<Value>)->Result<(),String>{
    for a in &self.inserts{
      let pcm=a.source.pcm()?;let from=frame_sample(a.frame,fps);let end=a.trim_end.unwrap_or(a.source.sample_frames);let duration=end-a.trim_in;
      let data=&pcm[a.trim_in*2..end*2];let pan=i64::from(a.pan);let magnitude=i64::from(a.gain_percent);let channels=[magnitude*(100-pan.max(0)),magnitude*(100+pan.min(0))];
      let fade=usize::from(a.fade_samples); let wave=&mut dst[from..from+duration];
      for (i,(source,frame)) in data.chunks_exact(2).zip(wave).enumerate(){
        let (f,d)=if fade==0 {(1,1)}else{(1+i.min(duration-1-i).min(fade-1),fade)};
        for n in 0..2{frame[n]+=(i64::from(sample(source))*channels[n]*(f as i64)/(10_000*d as i64)) as i32;}
      }
      cues.push(json!({"id":format!("track_{}",a.id),"kind":"authored_sample","frame":a.frame,"onset_sample":from,
         "end_sample_exclusive":from+duration,"gain_percent":a.gain_percent,"pan":a.pan,"follows_release":false,"source_label":a.source.label}));
    }
    Ok(())
 }
}
#[cfg(test)] mod tests{
 use super::*;
 use super::super::prepared_voice::tests::TEST_VOICE;
 #[test]fn explicit_bus_automation_and_trimmed_source_are_natively_exact(){
    let sound=prepare(TEST_VOICE,"neutral original synthetic sound test",true).unwrap();
    let t=Tracks{faders:vec![Fader{bus:Bus::Room,points:vec![GainKey{frame:0,percent:100},GainKey{frame:8,percent:50}]}],
        inserts:vec![Insert{id:"fixture".into(),frame:16,source:sound,gain_percent:100,pan:100,trim_in:9000,trim_end:Some(11400),fade_samples:0}]};
    t.validate(80,24).unwrap(); let mut bed=vec![[400,500];20_000]; t.apply_to(Bus::Room,0,24,&mut bed);
    assert_eq!(bed[0],[400,500]);assert_eq!(bed[8000],[300,375]);assert_eq!(bed[16000],[200,250]);
    let mut dst=vec![[0,0];160_000];let mut cues=Vec::new();t.inserts_into(&mut dst,24,&mut cues).unwrap();
    assert!(dst[..32_000].iter().chain(&dst[34_400..]).all(|x|*x==[0,0]));assert!(dst[32_000..34_400].iter().all(|x|x[0]==0));
    assert!(dst[32_000..34_400].iter().any(|x|x[1]!=0));assert_eq!(cues[0]["onset_sample"],32_000);
 }
}
