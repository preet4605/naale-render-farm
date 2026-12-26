//! Closed, editable staging contract for the first three-shot production profile.
//! An authored camera and a desired transition are different from reviewer approval.
use super::motion::{CONTACT_SETTLE_FRAMES, RECOVERY_FRAMES, V};
use super::production_acting::{self, ActingBeat};
use super::production_design::Design;
use super::production_tracks::Tracks;
use super::production_sound::{line_span, Dialogue};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const FPS: u32 = 24;
pub const DURATION: u32 = 516;
pub const CUTS: [u32; 2] = [144, 336];
pub const CONTACT_LOCAL: u32 = 75;
pub const REJOIN_LOCAL: u32 = 143;
pub const MAX_PROJECT_BYTES: usize = 2_500_000;
pub const TITLE: &str = "The Closing Key";

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Family {
    Locked,
    Dolly,
    Truck,
    Follow,
    Crane,
    Orbit,
    DollyZoom,
    RackFocus,
    Pan,
    Tilt,
    WhipPan,
    Roll,
    Keyframed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LensPath {
    pub family: Family,
    pub eye: V,
    pub target: V,
    pub end_eye: V,
    pub end_target: V,
    pub fov: f64,
    pub end_fov: f64,
    pub focus_m: f64,
    pub end_focus_m: f64,
    pub fstop: f64,
    #[serde(default, skip_serializing_if = "zero")]
    pub roll_deg: f64,
    #[serde(default, skip_serializing_if = "zero")]
    pub end_roll_deg: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct View {
    pub eye: V,
    pub target: V,
    pub fov: f64,
    pub focus_m: f64,
    pub fstop: f64,
    #[serde(default, skip_serializing_if = "zero")]
    pub roll_deg: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CameraEase {
    Linear,
    #[default]
    EaseInOut,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameraWaypoint {
    pub frame: u32,
    pub pose: View,
    #[serde(default)]
    pub ease_into: CameraEase,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shot {
    pub id: String,
    pub purpose: String,
    pub start: u32,
    pub end: u32,
    pub path: LensPath,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waypoints: Vec<CameraWaypoint>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lighting {
    pub tungsten: f64,
    pub ambient: f64,
    pub threshold: f64,
    pub dust: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Production {
    pub schema: u32,
    pub profile: String,
    pub revision: u32,
    pub author: String,
    pub fps: u32,
    pub frame_count: u32,
    pub travel_m: f64,
    pub shots: Vec<Shot>,
    /// When present, performance anchors can differ from editorial cut points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub performance_cuts: Option<[u32; 2]>,
    pub release_frame: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acting: Vec<ActingBeat>,
    #[serde(default, skip_serializing_if = "Design::is_empty")]
    pub design: Design,
    #[serde(default, skip_serializing_if = "Tracks::is_empty")]
    pub audio_tracks: Tracks,
    pub lighting: Lighting,
    pub dialogue: Vec<Dialogue>,
}

fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dist(a: V, b: V) -> f64 {
    let d = sub(a, b);
    d[0].hypot(d[1]).hypot(d[2])
}
fn dp(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn lerp(a: f64, b: f64, w: f64) -> f64 {
    if w == 0. {
        a
    } else if w == 1. {
        b
    } else {
        a + (b - a) * w
    }
}
fn vec_lerp(a: V, b: V, w: f64) -> V {
    std::array::from_fn(|i| lerp(a[i], b[i], w))
}
fn zero(v: &f64) -> bool { *v == 0.0 }
fn scalar(v: f64, lo: f64, hi: f64) -> bool {
    v.is_finite() && (lo..=hi).contains(&v)
}
fn nonblank(t: &str, max: usize) -> bool {
    !t.trim().is_empty() && t.len() <= max && !t.chars().any(char::is_control)
}
fn err(tag: &str, msg: &str) -> String {
    format!("{tag}: {msg}")
}
fn theta_step(a: f64, b: f64) -> f64 {
    (b - a + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
}

fn aim(v: V) -> (f64, f64, f64) {
    let horizontal = v[0].hypot(v[2]);
    (v[2].atan2(v[0]), v[1].atan2(horizontal), horizontal.hypot(v[1]))
}
fn un_aim(yaw: f64, pitch: f64, radius: f64) -> V {
    let horizontal = radius * pitch.cos();
    [horizontal * yaw.cos(), radius * pitch.sin(), horizontal * yaw.sin()]
}
fn angle(a: V, b: V) -> f64 {
    (dp(a, b) / (dist(a, [0.;3]) * dist(b, [0.;3])).max(1e-9)).clamp(-1.,1.).acos().to_degrees()
}
impl View {
    fn accepts(self) -> bool {
        self.eye.into_iter().chain(self.target).all(|x| scalar(x,-30.,30.))
            && self.eye[1]>=0.35
            && (self.eye[0]-self.target[0]).hypot(self.eye[2]-self.target[2])>=0.35
            && scalar(self.fov,18.,95.) && scalar(self.focus_m,0.4,20.)
            && scalar(self.fstop,1.2,22.) && scalar(self.roll_deg,-30.,30.)
    }
    fn interpolated(self, rhs: Self, t: f64) -> Self {
        Self {eye:vec_lerp(self.eye,rhs.eye,t),target:vec_lerp(self.target,rhs.target,t),
            fov:lerp(self.fov,rhs.fov,t),focus_m:lerp(self.focus_m,rhs.focus_m,t),
            fstop:lerp(self.fstop,rhs.fstop,t),roll_deg:lerp(self.roll_deg,rhs.roll_deg,t)}
    }
}

impl LensPath {
    /// Smooth project-time movement. Dolly zoom changes focal angle as actual distance
    /// changes; rack focus changes only optics. Their image-pass behavior is renderer-specific.
    pub fn at(&self, t: f64) -> View {
        let x = t.clamp(0., 1.);
        // Whip has deliberate still lead-in and settle, not generic camera jitter.
        let phase = if self.family == Family::WhipPan { ((x-0.36)/0.23).clamp(0.,1.) } else { x };
        let w = phase * phase * (3. - 2. * phase);
        let mut target = vec_lerp(self.target, self.end_target, w);
        let mut eye = vec_lerp(self.eye, self.end_eye, w);
        if matches!(self.family, Family::Pan | Family::WhipPan | Family::Tilt) && 0.<w && w<1. {
            let (az,ap,ar)=aim(sub(self.target,self.eye));
            let (bz,bp,br)=aim(sub(self.end_target,self.eye));
            target=add(self.eye,un_aim(az+w*theta_step(az,bz),lerp(ap,bp,w),lerp(ar,br,w)));
        }
        if self.family == Family::Orbit && 0. < w && w < 1. {
            let a = sub(self.eye, self.target);
            let b = sub(self.end_eye, self.end_target);
            let theta = a[2].atan2(a[0]);
            let phi = theta + w * theta_step(theta, b[2].atan2(b[0]));
            let r = lerp(a[0].hypot(a[2]), b[0].hypot(b[2]), w);
            eye = add(target, [r * phi.cos(), lerp(a[1], b[1], w), r * phi.sin()]);
        }
        let fov = if self.family == Family::DollyZoom {
            let height = (self.fov.to_radians() / 2.).tan() * dist(self.eye, self.target);
            (2. * (height / dist(eye, target)).atan()).to_degrees()
        } else {
            lerp(self.fov, self.end_fov, w)
        };
        View {
            eye,
            target,
            fov,
            focus_m: lerp(self.focus_m, self.end_focus_m, w),
            fstop: self.fstop,
            roll_deg: lerp(self.roll_deg,self.end_roll_deg,w),
        }
    }
    fn validate(&self, which: &str) -> Result<(), String> {
        for v in [self.eye, self.target, self.end_eye, self.end_target] {
            if v.into_iter().any(|x| !scalar(x, -30., 30.)) {
                return Err(err("E_CAMERA_VECTOR", which));
            }
        }
        if !scalar(self.fov, 18., 95.)
            || !scalar(self.end_fov, 18., 95.)
            || !scalar(self.focus_m, 0.4, 20.)
            || !scalar(self.end_focus_m, 0.4, 20.)
            || !scalar(self.fstop, 1.2, 22.)
            || !scalar(self.roll_deg,-30.,30.) || !scalar(self.end_roll_deg,-30.,30.)
        {
            return Err(err("E_LENS", which));
        }
        let moved = dist(self.eye, self.end_eye);
        let aimed = dist(self.target, self.end_target);
        let delta = sub(self.end_eye, self.eye);
        let ray = sub(self.target, self.eye);
        let projection = dp(delta, ray).abs() / (moved * dist(self.eye, self.target)).max(1e-9);
        let horiz0 = sub(self.eye, self.target);
        let horiz1 = sub(self.end_eye, self.end_target);
        let optics_locked = self.fov==self.end_fov && self.focus_m==self.end_focus_m;
        let roll_locked = self.roll_deg==self.end_roll_deg;
        let (az,ap,ar)=aim(ray);
        let (bz,bp,br)=aim(sub(self.end_target,self.end_eye));
        let pan=theta_step(az,bz).abs().to_degrees();
        let tilt=(bp-ap).abs().to_degrees();
        let pivot=moved==0. && optics_locked && roll_locked && (ar-br).abs()<=0.002;
        let valid = match self.family {
            Family::Locked => {
                moved == 0. && aimed == 0. && optics_locked && roll_locked
            }
            Family::Dolly => moved >= 0.12 && projection >= 0.74,
            Family::Truck => moved >= 0.20 && projection <= 0.42,
            Family::Follow => moved >= 0.25 && aimed >= 0.25,
            Family::Crane => (self.eye[1] - self.end_eye[1]).abs() >= 0.24,
            Family::Orbit => {
                let a = horiz0[2].atan2(horiz0[0]);
                let b = horiz1[2].atan2(horiz1[0]);
                theta_step(a, b).abs().to_degrees() >= 8. && moved >= 0.15
            }
            Family::DollyZoom => moved >= 0.25 && aimed == 0. && projection >= 0.98,
            Family::RackFocus => {
                moved == 0.
                    && aimed == 0.
                    && self.fov == self.end_fov
                    && (self.end_focus_m - self.focus_m).abs() >= 0.24 && roll_locked
            }
            Family::Pan => pivot && (4. ..=70.).contains(&pan) && tilt<=0.75,
            Family::Tilt => pivot && pan<=0.75 && (4. ..=58.).contains(&tilt),
            Family::WhipPan => pivot && (25. ..=100.).contains(&pan) && tilt<=0.75,
            Family::Roll => moved==0. && aimed==0. && optics_locked && (self.end_roll_deg-self.roll_deg).abs()>=3.,
            Family::Keyframed => true,
        };
        if !valid {
            return Err(err("E_CAMERA_MOTIVATION", which));
        }
        let samples = if self.family == Family::Keyframed { 1 } else { 64 };
        for f in 0..=samples {
            let v = self.at(f64::from(f) / f64::from(samples));
            if !v.accepts() {
                return Err(err("E_CAMERA_PATH", which));
            }
        }
        Ok(())
    }
}

impl Shot {
    pub fn view(&self, n: u32) -> View {
        let f = n.saturating_sub(self.start);
        let span = (self.end - self.start).saturating_sub(1).max(1);
        if self.path.family!=Family::Keyframed || self.waypoints.is_empty() {
            return self.path.at(f64::from(f) / f64::from(span));
        }
        let start = self.path.at(0.); let finish=self.path.at(1.);
        let n=n.clamp(self.start,self.end-1);
        let at=self.waypoints.partition_point(|m|m.frame<n);
        match self.waypoints.get(at) {
            Some(next) if next.frame==n => next.pose,
            Some(next) => {
                let prior=at.checked_sub(1).and_then(|i|self.waypoints.get(i));
                let (a,p)=prior.map_or((self.start,start),|p|(p.frame,p.pose));
                let t=f64::from(n-a)/f64::from(next.frame-a);
                let t=match next.ease_into { CameraEase::Linear=>t,CameraEase::EaseInOut=>t*t*(3.-2.*t) };
                p.interpolated(next.pose,t)
            }
            None => {
                let p=self.waypoints.last().expect("nonempty track");
                let t=f64::from(n-p.frame)/f64::from(self.end-1-p.frame);
                p.pose.interpolated(finish,t*t*(3.-2.*t))
            }
        }
    }
    fn validate(&self) -> Result<(),String> {
        self.path.validate(&self.id)?;
        let keyed=self.path.family==Family::Keyframed;
        if keyed!=(!self.waypoints.is_empty()) || self.waypoints.len()>6 {
            return Err(err("E_CAMERA_WAYPOINTS", "choose keyframed for 1..=6 interior poses"));
        }
        let mut last=self.start;
        for m in &self.waypoints {
            if m.frame<last.saturating_add(3) || m.frame.saturating_add(3)>=self.end || !m.pose.accepts() {
                return Err(err("E_CAMERA_WAYPOINTS", "interior poses must be ordered, bounded and at least three frames apart"));
            }
            last=m.frame;
        }
        let mut prev=self.view(self.start);
        for n in self.start+1..self.end {
            let v=self.view(n);
            let spin=angle(sub(prev.target,prev.eye),sub(v.target,v.eye));
            let max_spin=if self.path.family==Family::WhipPan { 10. } else { 5. };
            if !v.accepts() || dist(prev.eye,v.eye)>0.52 || spin>max_spin || (prev.roll_deg-v.roll_deg).abs()>6. {
                return Err(err("E_CAMERA_CONTINUITY", "a move exceeds its per-frame angular or translation bound"));
            }
            prev=v;
        }
        Ok(())
    }
    pub fn report(&self) -> Value {
        let meters = (self.start + 1..self.end)
            .map(|n| dist(self.view(n - 1).eye, self.view(n).eye))
            .sum::<f64>();
        let mut report=json!({"id":self.id,"purpose":self.purpose,"start":self.start,"end_exclusive":self.end,
            "family":self.path.family,"start_view":self.view(self.start),"end_view":self.view(self.end-1),
            "world_path_m":meters,"target_translation_m":dist(self.path.target,self.path.end_target)});
        if matches!(self.path.family,Family::Pan|Family::Tilt|Family::WhipPan|Family::Roll|Family::Keyframed) {
            let yaw_len=(self.start+1..self.end).map(|n| {let a=self.view(n-1);let b=self.view(n);angle(sub(a.target,a.eye),sub(b.target,b.eye))}).sum::<f64>();
            report["total_optical_axis_deg"]=json!(yaw_len);
            report["roll_change_deg"]=json!(self.view(self.end-1).roll_deg-self.view(self.start).roll_deg);
            report["waypoints"]=json!(self.waypoints);
        }
        report
    }
}

fn lens(
    family: Family,
    eye: V,
    target: V,
    end_eye: V,
    end_target: V,
    fov: f64,
    end_fov: f64,
) -> LensPath {
    LensPath {
        family,
        eye,
        target,
        end_eye,
        end_target,
        fov,
        end_fov,
        focus_m: dist(eye, target),
        end_focus_m: dist(end_eye, end_target),
        fstop: 5.6,
        roll_deg: 0.,
        end_roll_deg: 0.,
    }
}
fn shot(id: &str, purpose: &str, start: u32, end: u32, path: LensPath) -> Shot {
    Shot {
        id: id.into(),
        purpose: purpose.into(),
        start,
        end,
        path,
        waypoints: Vec::new(),
    }
}
impl Production {
    pub fn fixture(author: &str) -> Self {
        Self{schema:2,profile:"closing_key".into(),revision:1,author:author.into(),fps:FPS,
           frame_count:DURATION,travel_m:3.0,release_frame:CUTS[0]+106,
           performance_cuts:None,acting:Vec::new(),design:Design::default(),audio_tracks:Tracks::default(),shots:vec![
               shot("approach","Track the courier's walk and reveal who is waiting; retain both boots while the footfalls are important.",
                   0,CUTS[0],lens(Family::Follow,[4.75,1.57,6.15],[2.10,0.97,0.10],[1.68,1.62,3.60],[0.25,0.94,0.04],41.5,40.0)),
               shot("handoff","Hold both faces and hands; ease backward enough to read the exact release without losing the wrists.",
                   CUTS[0],CUTS[1],lens(Family::Dolly,[0.85,1.56,1.98],[0.045,1.29,0.15],[0.91,1.62,2.22],[0.145,1.28,0.12],40.0,40.0)),
               shot("departure","Rise and follow toward the door only after the answer; leave the retained key with the walking courier.",
                   CUTS[1],DURATION,lens(Family::Crane,[1.28,1.55,2.88],[0.42,1.12,0.14],[4.68,2.09,4.96],[3.00,1.12,0.04],37.2,40.0)),
           ],
           lighting:Lighting{tungsten:0.78,ambient:1.0,threshold:0.87,dust:false},
           dialogue:vec![
               Dialogue{id:"kept_it".into(),at:176,speaker:"giver".into(),gain_percent:100,prepared:None},
               Dialogue{id:"lock_up".into(),at:347,speaker:"receiver".into(),gain_percent:100,prepared:None},
           ],
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.schema != 2 || self.profile != "closing_key" {
            return Err(err("E_PROFILE", "expected closing_key production schema 2"));
        }
        if self.fps != FPS || !(360..=840).contains(&self.frame_count) {
            return Err(err("E_TIMELINE", "stage profiles use 360..=840 integer frames at 24 fps"));
        }
        let [arrival,departure]=self.action_cuts();
        if !(96..=216).contains(&arrival) || !(156..=288).contains(&departure.saturating_sub(arrival))
            || !(132..=336).contains(&self.frame_count.saturating_sub(departure)) {
            return Err(err("E_PERFORMANCE_CUTS", "arrival, handoff and departure do not fit their authored gait/hold durations"));
        }
        if !nonblank(&self.author, 140) || self.revision == 0 {
            return Err(err("E_PROVENANCE", "author and valid revision required"));
        }
        if !scalar(self.travel_m, 2.0, 3.6) {
            return Err(err("E_TRAVEL", "travel_m must be in 2.0..=3.6"));
        }
        if !(2..=12).contains(&self.shots.len()) {
            return Err(err("E_SHOT", "provide 2..=12 independently editable editorial shots"));
        }
        let mut last=0;
        let mut shots=std::collections::BTreeSet::new();
        for s in &self.shots {
            let id_ok=(1..=28).contains(&s.id.len()) && s.id.as_bytes()[0].is_ascii_lowercase()
                && s.id.bytes().all(|c|c.is_ascii_lowercase()||c.is_ascii_digit()||c==b'_'||c==b'-');
            if !id_ok || !shots.insert(s.id.as_str()) || s.start!=last
                || !(12..=520).contains(&s.end.saturating_sub(s.start)) || s.end>self.frame_count
                || !nonblank(&s.purpose,180) {
                return Err(err("E_SHOT", "safe distinct IDs and contiguous half-open shots of at least 12 frames required"));
            }
            s.validate()?;last=s.end;
        }
        if last!=self.frame_count {return Err(err("E_SHOT", "shots must cover the complete edit with no gaps"));}
        if !scalar(self.lighting.tungsten, 0., 1.)
            || !scalar(self.lighting.ambient, 0.35, 2.)
            || !scalar(self.lighting.threshold, 0., 2.)
        {
            return Err(err("E_LIGHTING", "bounded edit required"));
        }
        if self.release_frame < self.contact_frame() + CONTACT_SETTLE_FRAMES
            || self.release_frame.saturating_add(RECOVERY_FRAMES) > self.rejoin_frame()
        {
            return Err(err(
                "E_RELEASE",
                "release must leave the fixed acting recovery inside the handoff",
            ));
        }
        production_acting::validate(&self.acting,self.frame_count,self.contact_frame(),self.rejoin_frame())?;
        self.design.validate(self.frame_count)?;
        self.audio_tracks.validate(self.frame_count,self.fps)?;
        if self.dialogue.len() > 2 {
            return Err(err("E_DIALOGUE", "at most two curated lines"));
        }
        let mut ids = std::collections::BTreeSet::new();
        for line in &self.dialogue {
            if !(50..=150).contains(&line.gain_percent) {
                return Err(err("E_DIALOGUE_GAIN", "line gain must be in 50..=150 percent"));
            }
            if !ids.insert(line.id.as_str()) {
                return Err(err("E_DIALOGUE", "duplicate delivery of the same clip"));
            }
            let dur = line_span(line)?;
            let n = u32::try_from(dur.div_ceil(2000))
                .map_err(|_| err("E_DIALOGUE", "clip too long"))?;
            let end = line.at.saturating_add(n);
            match (line.id.as_str(), line.speaker.as_str()) {
                ("kept_it", "giver") if arrival <= line.at && end <= arrival+106 => {}
                ("lock_up", "receiver") if departure <= line.at && end <= departure+64 => {}
                _ => {
                    return Err(err(
                        "E_DIALOGUE",
                        "clip cannot cross an unrelated beat, cut or speaker",
                    ))
                }
            }
        }
        Ok(())
    }
    pub fn action_cuts(&self)->[u32;2]{ self.performance_cuts.unwrap_or(CUTS) }
    pub fn contact_frame(&self)->u32{self.action_cuts()[0]+CONTACT_LOCAL}
    pub fn rejoin_frame(&self)->u32{self.action_cuts()[0]+REJOIN_LOCAL}
    pub fn shot(&self, n: u32) -> Result<&Shot, String> {
        self.shots
            .iter()
            .find(|s| s.start <= n && n < s.end)
            .ok_or_else(|| err("E_FRAME", "outside the production"))
    }
    pub fn retake(&self, expected: u32, delay: u32) -> Result<Self, String> {
        self.validate()?;
        if expected != self.revision {
            return Err(err("E_STALE_REVISION", "expected revision does not match"));
        }
        if delay == 0 || delay > 11 {
            return Err(err(
                "E_RETAKE_WINDOW",
                "requested delay does not fit the existing idle hold",
            ));
        }
        let mut out = self.clone();
        out.revision = self
            .revision
            .checked_add(1)
            .ok_or_else(|| err("E_REVISION", "revision overflow"))?;
        out.release_frame = self.release_frame.saturating_add(delay);
        if out.release_frame.saturating_add(RECOVERY_FRAMES) > self.rejoin_frame() {
            return Err(err(
                "E_RETAKE_WINDOW",
                "can't move the beat without speeding the locked recovery",
            ));
        }
        out.validate()?;
        Ok(out)
    }
    pub fn scoped_diff(&self, out: &Self, delay: u32) -> Result<Value, String> {
        let expected = self.retake(self.revision, delay)?;
        out.validate()?;
        let canonical =
            |p: &Self| serde_json::to_vec(p).map_err(|e| err("E_SERIALIZE", &e.to_string()));
        if canonical(&expected)? != canonical(out)? {
            return Err(err(
                "E_SCOPE_LOCK",
                "draft changes more than exactly the authorized release and revision",
            ));
        }
        let cut_points:Vec<_>=self.shots.iter().skip(1).map(|s|s.start).collect();
        let completely_locked:Vec<_>=self.shots.iter().filter(|s|s.end<=self.release_frame||s.start>=self.rejoin_frame()).map(|s|s.id.as_str()).collect();
        Ok(
            json!({"status":"mechanically_checked_not_approved","authorized_beat":"release",
            "release_frames":[self.release_frame,out.release_frame],"linked_foley_frames":[self.release_frame,out.release_frame],
            "pinned_cuts":cut_points,"locked_shots":completely_locked,"camera_lighting_rig_and_dialogue_locked":true,
            "revision":[self.revision,out.revision],"edit_window_half_open":[self.release_frame,self.rejoin_frame()]}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cast_has_three_complete_visible_shots() {
        let p = Production::fixture("production");
        p.validate().unwrap();
        assert_eq!(p.shot(143).unwrap().id, "approach");
        assert_eq!(p.shot(144).unwrap().id, "handoff");
        assert_eq!(p.shot(335).unwrap().id, "handoff");
        assert_eq!(p.shot(336).unwrap().id, "departure");
        assert!(p.shot(DURATION).is_err());
        for s in &p.shots {
            let evidence = s.report();
            assert!(evidence["world_path_m"].as_f64().unwrap() > 0.12);
            assert_eq!(s.view(s.start).eye, s.path.eye);
            assert_eq!(s.view(s.end - 1).eye, s.path.end_eye);
        }
    }
    #[test]
    fn native_pivot_roll_and_waypoint_plans_are_strictly_bounded() {
        let at=[0.46,1.53,2.90];
        let aim_at=|az:f64,p:f64|add(at,un_aim(az.to_radians(),p.to_radians(),2.8));
        let base=aim_at(-99.,-5.);
        let setup=|k:Family,to:V| {
            let mut l=lens(k,at,base,at,to,39.,39.);l.end_focus_m=l.focus_m;l
        };
        let pan=setup(Family::Pan,aim_at(-78.,-5.));
        pan.validate("pan").unwrap();
        assert_eq!(pan.at(0.50).eye,at);
        assert!((aim(sub(pan.at(0.50).target,at)).0.to_degrees()+88.5).abs()<1e-8);
        let wrong=setup(Family::Pan,aim_at(-80.,-11.));assert!(wrong.validate("wrong-axis").is_err());
        let tilt=setup(Family::Tilt,aim_at(-99.,8.));tilt.validate("tilt").unwrap();
        assert!((aim(sub(tilt.at(0.50).target,at)).1.to_degrees()-1.5).abs()<1e-8);
        let whip=setup(Family::WhipPan,aim_at(-61.,-5.));whip.validate("whip").unwrap();
        assert_eq!(whip.at(0.33).target,base);assert_eq!(whip.at(0.62).target,whip.end_target);
        assert_ne!(whip.at(0.45).target,base);
        let mut roll=setup(Family::Roll,base);roll.end_roll_deg=14.;roll.validate("roll").unwrap();
        assert_eq!(roll.at(0.5).roll_deg,7.);assert_eq!(roll.at(0.5).target,base);
        let mut keyed=shot("handoff","Pause on the ring then pick up the two faces",144,336,setup(Family::Keyframed,base));
        let mut mark=keyed.path.at(0.);mark.eye[0]+=0.3; mark.roll_deg=4.0; mark.fov=37.0;
        keyed.waypoints.push(CameraWaypoint{frame:225,pose:mark,ease_into:CameraEase::Linear});
        assert_eq!(keyed.view(225),mark);assert_eq!(keyed.view(335),keyed.path.at(1.));keyed.validate().unwrap();
        keyed.waypoints.push(keyed.waypoints[0]);assert!(keyed.validate().unwrap_err().contains("E_CAMERA_WAYPOINTS"));
    }
    #[test]
    fn camera_families_use_position_or_intentional_optics_not_generic_zoom() {
        let a = [0.0, 1.60, 4.0];
        let b = [0.0, 1.45, 0.0];
        let arc = lens(Family::Orbit, a, b, [3.2, 1.60, 2.4], b, 36., 36.);
        arc.validate("orbit").unwrap();
        let mid = arc.at(0.5);
        let horizontal = |a: V| a[0].hypot(a[2]);
        assert!((horizontal(sub(mid.eye, b)) - 4.).abs() < 1e-8);
        let z = lens(Family::DollyZoom, a, b, [0., 1.66, 5.6], b, 42., 42.);
        z.validate("zoom").unwrap();
        let scale = |v: View| (v.fov.to_radians() / 2.).tan() * dist(v.eye, v.target);
        assert!((scale(z.at(0.)) - scale(z.at(1.))).abs() < 1e-8);
        let t = lens(Family::Truck, a, b, [1.2, 1.60, 4.], b, 42., 42.);
        t.validate("truck").unwrap();
        let mut r = lens(Family::RackFocus, a, b, a, b, 42., 42.);
        r.end_focus_m = 8.;
        r.validate("rack").unwrap();
        assert_eq!(r.at(0.3).eye, r.at(0.7).eye);
        assert_ne!(r.at(0.3).focus_m, r.at(0.7).focus_m);
        lens(Family::Locked, a, b, a, b, 42., 42.)
            .validate("held")
            .unwrap();
        assert!(lens(Family::Follow, a, b, a, b, 40., 45.)
            .validate("fake")
            .is_err());
    }
    #[test]
    fn retake_rejects_valid_unrelated_camera_light_or_voice_edits() {
        let p = Production::fixture("production");
        let good = p.retake(1, 8).unwrap();
        assert_eq!(good.release_frame, 258);
        assert_ne!(good.revision, p.revision);
        p.scoped_diff(&good, 8).unwrap();
        assert!(p.retake(2, 8).is_err());
        assert!(p.retake(1, 12).is_err());
        for tamper in [0, 1, 2] {
            let mut b = good.clone();
            match tamper {
                0 => b.shots[1].path.fov += 0.01,
                1 => b.lighting.ambient += 0.01,
                _ => b.dialogue[1].at += 1,
            };
            b.validate().unwrap();
            assert!(p.scoped_diff(&b, 8).unwrap_err().contains("E_SCOPE_LOCK"));
        }
    }
}
