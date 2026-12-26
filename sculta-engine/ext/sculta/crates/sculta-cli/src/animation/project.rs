//! Versioned, pure project model for the key-room proof stage. Shot intervals
//! are half-open. Story beats and audio anchors are zero-based frame numbers.
//! This is not a general-purpose scene or rig scripting language.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub schema: u32,
    pub id: String,
    pub revision: u32,
    pub builder: String,
    pub fps: u32,
    pub frame_count: u32,
    pub shots: Vec<Shot>,
    pub beats: Beats,
    pub ending_start: u32,
    pub stage: String,
    pub audio: Vec<Cue>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Shot {
    pub id: String,
    pub start: u32,
    pub end: u32,
    /// Key-room coordinates: X along actor axis, Y up, Z toward foreground.
    pub eye: [f64; 3],
    pub target: [f64; 3],
    pub end_eye: [f64; 3],
    pub end_target: [f64; 3],
    /// Vertical field of view in degrees.
    pub fov: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Beats {
    pub offer: u32,
    pub contact: u32,
    pub release: u32,
    pub rejoin: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Cue {
    pub id: String,
    pub frame: u32,
    pub kind: String,
    pub follows_release: bool,
}

/// A change in the actual serialized project, not a list of requested edits.
/// Paths are JSON Pointers. Both values are present (even for metadata).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FieldChange {
    pub path: String,
    pub before: Value,
    pub after: Value,
}

const SCHEMA: u32 = 1;
const STAGE: &str = "keyroom_v1";
const MAX_FRAMES: u32 = 4096;
const MAX_DURATION_SECONDS: u32 = 60;
const CAMERA_EPS: f64 = 1e-6;

fn problem(code: &str, path: &str, detail: &str) -> String {
    format!("{code} {path}: {detail}")
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-' || c == b'.')
}

impl Shot {
    fn validate_camera(&self, index: usize) -> Result<(), String> {
        let base = format!("/shots/{index}");
        for (field, vector) in [
            ("eye", self.eye),
            ("target", self.target),
            ("end_eye", self.end_eye),
            ("end_target", self.end_target),
        ] {
            for (component, value) in vector.iter().enumerate() {
                if !value.is_finite() || value.abs() > 10_000.0 {
                    return Err(problem(
                        "E_CAMERA_VECTOR",
                        &format!("{base}/{field}/{component}"),
                        "stage coordinates must be finite and in -10000..=10000",
                    ));
                }
            }
        }
        if !self.fov.is_finite() || !(1.0..=170.0).contains(&self.fov) {
            return Err(problem(
                "E_CAMERA_FOV",
                &format!("{base}/fov"),
                "vertical field of view must be in 1..=170 degrees",
            ));
        }
        // With Y up, the viewing axis needs a nonzero XZ projection. Endpoints
        // alone are insufficient: two valid endpoint poses can cross a singular
        // eye=target or vertical view in the middle of the dolly. Minimize the
        // squared horizontal length over the entire linear interpolation segment.
        let a = [self.target[0] - self.eye[0], self.target[2] - self.eye[2]];
        let b = [
            self.end_target[0] - self.end_eye[0],
            self.end_target[2] - self.end_eye[2],
        ];
        let d = [b[0] - a[0], b[1] - a[1]];
        let dd = d[0] * d[0] + d[1] * d[1];
        let t = if dd == 0.0 {
            0.0
        } else {
            (-(a[0] * d[0] + a[1] * d[1]) / dd).clamp(0.0, 1.0)
        };
        if (a[0] + t * d[0]).hypot(a[1] + t * d[1]) <= CAMERA_EPS {
            return Err(problem(
                "E_CAMERA_AXIS",
                &base,
                "camera path collapses or becomes parallel to world up",
            ));
        }
        Ok(())
    }
}

/// Compare the *closed* schema at leaves. Distinguish signed zero in locked
/// camera numbers as well, so a scope pass cannot hide a serialization change.
fn collect_changes(path: &str, a: &Value, b: &Value, out: &mut Vec<FieldChange>) {
    match (a, b) {
        (Value::Object(left), Value::Object(right))
            if left.len() == right.len() && left.keys().all(|k| right.contains_key(k)) =>
        {
            for (key, v) in left {
                // These keys are fixed Rust field names, not user-supplied map keys.
                collect_changes(&format!("{path}/{key}"), v, &right[key], out);
            }
        }
        (Value::Array(left), Value::Array(right)) if left.len() == right.len() => {
            for (i, (x, y)) in left.iter().zip(right).enumerate() {
                collect_changes(&format!("{path}/{i}"), x, y, out);
            }
        }
        (Value::Number(x), Value::Number(y)) if x.to_string() == y.to_string() => {}
        _ if !a.is_number() && a == b => {}
        _ => out.push(FieldChange {
            path: path.to_owned(),
            before: a.clone(),
            after: b.clone(),
        }),
    }
}

impl Project {
    /// A deterministic *authored* two-shot sequence. The builder is provenance,
    /// not a selector for alternate renderers or unimplemented stage features.
    pub fn fixture(builder: &str) -> Self {
        let shot = |id: &str, start, end, eye, target, end_eye, end_target, fov| Shot {
            id: id.into(),
            start,
            end,
            eye,
            target,
            end_eye,
            end_target,
            fov,
        };
        let cue = |id: &str, frame, follows_release| Cue {
            id: id.into(),
            frame,
            kind: id.into(),
            follows_release,
        };
        Self {
            schema: SCHEMA,
            id: "keyroom".into(),
            revision: 1,
            builder: builder.into(),
            fps: 24,
            frame_count: 192,
            shots: vec![
                shot(
                    "wide_offer",
                    0,
                    90,
                    [1.75, 1.67, 3.25],
                    [0.0, 0.95, 0.05],
                    [1.56, 1.58, 2.93],
                    [0.0, 0.90, 0.05],
                    40.5,
                ),
                shot(
                    "close_decision",
                    90,
                    192,
                    [0.85, 1.56, 1.98],
                    [0.045, 1.29, 0.15],
                    [0.82, 1.55, 2.06],
                    [0.125, 1.29, 0.15],
                    40.0,
                ),
            ],
            beats: Beats {
                offer: 36,
                contact: 75,
                release: 106,
                rejoin: 143,
            },
            ending_start: 156,
            stage: STAGE.into(),
            audio: vec![
                cue("room", 0, false),
                cue("contact", 75, false),
                cue("release", 106, true),
                cue("ending", 156, false),
            ],
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema != SCHEMA {
            return Err(problem("E_SCHEMA", "/schema", "expected project schema 1"));
        }
        if self.stage != STAGE {
            return Err(problem(
                "E_STAGE",
                "/stage",
                "only keyroom_v1 is implemented",
            ));
        }
        if !valid_id(&self.id) {
            return Err(problem(
                "E_ID",
                "/id",
                "expected a nonempty short ASCII identifier",
            ));
        }
        if self.builder.trim().is_empty()
            || self.builder.len() > 256
            || self.builder.chars().any(char::is_control)
        {
            return Err(problem(
                "E_BUILDER",
                "/builder",
                "name must be nonblank, printable and <=256 bytes",
            ));
        }
        if self.revision == 0 {
            return Err(problem("E_REVISION", "/revision", "revisions start at 1"));
        }
        if !(1..=120).contains(&self.fps) {
            return Err(problem(
                "E_RATE",
                "/fps",
                "expected an integer rate in 1..=120",
            ));
        }
        if self.frame_count == 0
            || self.frame_count > MAX_FRAMES
            || self.frame_count > self.fps * MAX_DURATION_SECONDS
        {
            return Err(problem(
                "E_DURATION",
                "/frame_count",
                "take must fit 1..=4096 frames and 60 seconds",
            ));
        }
        if self.shots.len() != 2 {
            return Err(problem(
                "E_SHOTS",
                "/shots",
                "keyroom_v1 requires two shots with one cut",
            ));
        }
        let mut ids = HashSet::new();
        let mut next = 0;
        for (i, s) in self.shots.iter().enumerate() {
            if !valid_id(&s.id) || !ids.insert(s.id.as_str()) {
                return Err(problem(
                    "E_SHOT_ID",
                    &format!("/shots/{i}/id"),
                    "invalid or duplicate shot id",
                ));
            }
            if s.start != next || s.end <= s.start || s.end > self.frame_count {
                return Err(problem(
                    "E_SHOT_RANGE",
                    &format!("/shots/{i}"),
                    "shots must be ordered, nonempty, contiguous and in range",
                ));
            }
            s.validate_camera(i)?;
            next = s.end;
        }
        if next != self.frame_count {
            return Err(problem(
                "E_SHOT_RANGE",
                "/shots/1/end",
                "shots must cover every frame",
            ));
        }
        let a = &self.shots[0];
        let b = &self.shots[1];
        let near =
            |p: [f64; 3], q: [f64; 3]| p.iter().zip(q).all(|(x, y)| (x - y).abs() <= CAMERA_EPS);
        let heading = |eye: [f64; 3], target: [f64; 3]| {
            let d = [target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]];
            let len = d[0].hypot(d[1]).hypot(d[2]);
            d.map(|v| v / len) // the camera-axis guard above rules out zero length
        };
        if near(a.end_eye, b.eye)
            && near(heading(a.end_eye, a.end_target), heading(b.eye, b.target))
            && (a.fov - b.fov).abs() <= CAMERA_EPS
        {
            return Err(problem(
                "E_CAMERA_CUT",
                "/shots/1",
                "second shot must have a distinct framing at the cut",
            ));
        }
        let t = &self.beats;
        if !(0 < t.offer
            && t.offer < t.contact
            && t.contact < b.start
            && b.start < t.release
            && t.release < t.rejoin
            && t.rejoin < self.ending_start
            && self.ending_start < self.frame_count)
        {
            return Err(problem("E_BEAT_ORDER", "/beats",
                "expected 0 < offer < contact < cut < release < rejoin < ending_start < frame_count"));
        }
        self.validate_audio()
    }

    // This stage/mixer implements exactly these event types. Enforce each
    // semantic role once, independent of array order; a look-alike release id
    // must not accidentally make a different cue editable.
    fn validate_audio(&self) -> Result<(), String> {
        let allowed = [
            ("room", 0),
            ("contact", self.beats.contact),
            ("release", self.beats.release),
            ("ending", self.ending_start),
        ];
        if self.audio.len() != allowed.len() {
            return Err(problem(
                "E_CUE_SET",
                "/audio",
                "expected one each of room, contact, release and ending",
            ));
        }
        let mut found = HashSet::new();
        for (i, cue) in self.audio.iter().enumerate() {
            let base = format!("/audio/{i}");
            let Some((_, anchor)) = allowed.iter().find(|(id, _)| *id == cue.id.as_str()) else {
                return Err(problem(
                    "E_CUE_ID",
                    &format!("{base}/id"),
                    "unknown key-room cue id",
                ));
            };
            if !found.insert(cue.id.as_str()) {
                return Err(problem(
                    "E_CUE_ID",
                    &format!("{base}/id"),
                    "duplicate cue id",
                ));
            }
            if cue.kind != cue.id {
                return Err(problem(
                    "E_CUE_KIND",
                    &format!("{base}/kind"),
                    "cue kind must match its stage event id",
                ));
            }
            if cue.follows_release != (cue.id == "release") {
                return Err(problem(
                    "E_CUE_FOLLOW",
                    &format!("{base}/follows_release"),
                    "only the release cue follows the retake",
                ));
            }
            if cue.frame != *anchor || cue.frame >= self.frame_count {
                return Err(problem(
                    "E_CUE_FRAME",
                    &format!("{base}/frame"),
                    "cue must be on its named timeline anchor",
                ));
            }
        }
        Ok(())
    }

    fn retake_targets(&self, delay_frames: u32) -> Result<(u32, u32), String> {
        if delay_frames == 0 {
            return Err(problem(
                "E_RETAKE_DELAY",
                "/beats/release",
                "delay must be a positive number of frames",
            ));
        }
        let revision = self.revision.checked_add(1).ok_or_else(|| {
            problem(
                "E_REVISION_OVERFLOW",
                "/revision",
                "no subsequent revision available",
            )
        })?;
        let release = self
            .beats
            .release
            .checked_add(delay_frames)
            .ok_or_else(|| problem("E_RETAKE_WINDOW", "/beats/release", "frame index overflow"))?;
        if self.beats.release
            < self
                .beats
                .contact
                .saturating_add(super::motion::CONTACT_SETTLE_FRAMES)
            || release.saturating_add(super::motion::RECOVERY_FRAMES) > self.beats.rejoin
        {
            return Err(problem(
                "E_RETAKE_WINDOW",
                "/beats/release",
                "not enough idle hold to add hesitation without stretching the moving recovery or crossing the locked rejoin",
            ));
        }
        Ok((revision, release))
    }

    /// Pure optimistic transaction: no disk mutation and no changes on error.
    /// The caller must still arbitrate the revision *at publication* if multiple
    /// writers share a checkpoint store.
    pub fn retake(&self, expected_revision: u32, delay_frames: u32) -> Result<Self, String> {
        if expected_revision != self.revision {
            return Err(problem(
                "E_STALE_REVISION",
                "/revision",
                &format!(
                    "expected {expected_revision}; current revision is {}",
                    self.revision
                ),
            ));
        }
        self.validate()?;
        let (revision, release) = self.retake_targets(delay_frames)?;
        let mut draft = self.clone();
        draft.revision = revision;
        draft.beats.release = release;
        let cue = draft
            .audio
            .iter_mut()
            .find(|c| c.follows_release)
            .ok_or_else(|| problem("E_CUE_FOLLOW", "/audio", "missing release follower"))?;
        cue.frame = release;
        self.negative_scope_check(&draft, delay_frames)?;
        Ok(draft)
    }

    /// Verifies all source fields, including metadata, camera endpoints, cue
    /// order, and ending timing. Fields unknown to this version are rejected by
    /// deserialization, not silently treated as locked or ignored.
    pub fn negative_scope_check(&self, changed: &Self, delay_frames: u32) -> Result<(), String> {
        self.checked_retake_diff(changed, delay_frames).map(|_| ())
    }

    /// Return only an actual, fully checked leaf diff; never echo the edit request.
    pub fn checked_retake_diff(
        &self,
        changed: &Self,
        delay_frames: u32,
    ) -> Result<Vec<FieldChange>, String> {
        self.validate()?;
        changed.validate()?;
        let (revision, release) = self.retake_targets(delay_frames)?;
        let cue_index = self
            .audio
            .iter()
            .position(|c| c.id == "release")
            .ok_or_else(|| problem("E_CUE_ID", "/audio", "missing release cue"))?;
        let allowed = [
            ("/revision".to_string(), self.revision, revision),
            ("/beats/release".to_string(), self.beats.release, release),
            (
                format!("/audio/{cue_index}/frame"),
                self.beats.release,
                release,
            ),
        ];
        let values = |v: &Self| {
            serde_json::to_value(v).map_err(|e| problem("E_SERIALIZE", "/", &e.to_string()))
        };
        let mut changes = vec![];
        collect_changes("", &values(self)?, &values(changed)?, &mut changes);
        for delta in &changes {
            match allowed.iter().find(|(path, _, _)| path == &delta.path) {
                None => {
                    return Err(problem(
                        "E_SCOPE_LOCK",
                        &delta.path,
                        "field is locked for a hesitation retake",
                    ))
                }
                Some((_, before, after))
                    if delta.before.as_u64() != Some(u64::from(*before))
                        || delta.after.as_u64() != Some(u64::from(*after)) =>
                {
                    return Err(problem(
                        "E_SCOPE_VALUE",
                        &delta.path,
                        "edit does not match the requested integer delta",
                    ))
                }
                _ => {}
            }
        }
        for (path, _, _) in &allowed {
            if !changes.iter().any(|delta| &delta.path == path) {
                return Err(problem("E_SCOPE_MISSING", path, "required edit is missing"));
            }
        }
        Ok(changes)
    }
}

#[cfg(test)]
mod tests {
    use super::{Project, Value};

    fn baseline() -> Project {
        Project::fixture("A02 fixture")
    }

    #[test]
    fn fixture_is_a_closed_roundtrippable_two_shot_take() {
        let p = baseline();
        p.validate().expect("valid fixture");
        assert_eq!((p.fps, p.frame_count, p.shots[1].start), (24, 192, 90));
        assert_eq!(
            (
                p.beats.offer,
                p.beats.contact,
                p.beats.release,
                p.beats.rejoin,
                p.ending_start
            ),
            (36, 75, 106, 143, 156)
        );
        let raw = serde_json::to_vec(&p).expect("project json");
        let reopened: Project = serde_json::from_slice(&raw).expect("closed schema");
        assert_eq!(p, reopened);
        for target in ["", "/shots/0", "/beats", "/audio/1"] {
            let mut v = serde_json::to_value(&p).expect("project object");
            v.pointer_mut(target)
                .and_then(Value::as_object_mut)
                .expect("object")
                .insert("ghost_field".into(), Value::Bool(true));
            assert!(serde_json::from_value::<Project>(v).is_err(), "{target}");
        }
        let mut v = serde_json::to_value(&p).expect("project object");
        v["beats"]["release"] = serde_json::json!(1.5);
        assert!(serde_json::from_value::<Project>(v).is_err());
    }

    #[test]
    fn retake_is_revisioned_pure_and_touches_three_real_fields() {
        let p = baseline();
        let original = serde_json::to_vec(&p).expect("base");
        let q = p.retake(1, 8).expect("eight-frame hesitation");
        assert_eq!(q.beats.release, 114);
        assert_eq!(q.revision, 2);
        assert_eq!(q.audio[2].frame, 114);
        let changes = p.checked_retake_diff(&q, 8).expect("three actual edits");
        assert_eq!(changes.len(), 3);
        for (path, old, new) in [
            ("/revision", 1, 2),
            ("/beats/release", 106, 114),
            ("/audio/2/frame", 106, 114),
        ] {
            assert!(
                changes.iter().any(|c| c.path == path
                    && c.before.as_u64() == Some(old)
                    && c.after.as_u64() == Some(new)),
                "{path}"
            );
        }
        assert_eq!(q.shots, p.shots);
        assert_eq!(q.ending_start, p.ending_start);
        assert_eq!(original, serde_json::to_vec(&p).expect("untouched base"));
        let r = q.retake(2, 2).expect("another scoped revision");
        assert_eq!((r.revision, r.beats.release), (3, 116));
        assert!(q
            .retake(1, 8)
            .expect_err("old agent loses")
            .starts_with("E_STALE_REVISION"));
        assert!(p.negative_scope_check(&q, 7).is_err());
        assert!(p.negative_scope_check(&p, 8).is_err());
    }

    #[test]
    fn retake_rejects_zero_overflow_and_crossing_the_locked_tail() {
        let p = baseline();
        for delay in [0, 37, 38, u32::MAX] {
            assert!(p.retake(p.revision, delay).is_err(), "delay {delay}");
        }
        let mut last = p.clone();
        last.revision = u32::MAX;
        assert!(last
            .retake(u32::MAX, 1)
            .expect_err("revision overflow")
            .starts_with("E_REVISION_OVERFLOW"));
        assert_eq!(last.beats.release, 106);
    }

    #[test]
    fn validates_stage_coverage_cut_and_ordered_beats() {
        let p = baseline();
        type Edit = fn(&mut Project);
        let cases: &[(&str, Edit)] = &[
            ("E_SCHEMA", |q| q.schema = 2),
            ("E_STAGE", |q| q.stage = "unknown".into()),
            ("E_ID", |q| q.id = "../outside".into()),
            ("E_BUILDER", |q| q.builder = " ".into()),
            ("E_REVISION", |q| q.revision = 0),
            ("E_RATE", |q| q.fps = 0),
            ("E_DURATION", |q| q.frame_count = u32::MAX),
            ("E_SHOTS", |q| {
                q.shots.pop();
            }),
            ("E_SHOT_ID", |q| q.shots[1].id = q.shots[0].id.clone()),
            ("E_SHOT_RANGE", |q| q.shots[1].start += 1),
            ("E_SHOT_RANGE", |q| q.shots[1].start -= 1),
            ("E_SHOT_RANGE", |q| q.shots[1].end -= 1),
            ("E_SHOT_RANGE", |q| q.shots[0].end = 0),
            ("E_BEAT_ORDER", |q| q.beats.contact = q.shots[1].start),
            ("E_BEAT_ORDER", |q| q.beats.release = q.shots[1].start),
            ("E_BEAT_ORDER", |q| q.beats.rejoin = q.ending_start),
            ("E_BEAT_ORDER", |q| q.ending_start = q.frame_count),
        ];
        for &(code, edit) in cases {
            let mut bad = p.clone();
            edit(&mut bad);
            assert!(bad.validate().expect_err(code).starts_with(code), "{code}");
        }
    }

    #[test]
    fn rejects_nonfinite_mid_dolly_singular_and_noop_cuts() {
        let p = baseline();
        for n in [f64::NAN, f64::INFINITY, f64::MAX] {
            let mut bad = p.clone();
            bad.shots[0].end_target[1] = n;
            assert!(bad
                .validate()
                .expect_err("invalid camera")
                .starts_with("E_CAMERA_VECTOR"));
        }
        let mut bad = p.clone();
        bad.shots[0].fov = 180.0;
        assert!(bad
            .validate()
            .expect_err("invalid fov")
            .starts_with("E_CAMERA_FOV"));
        let mut bad = p.clone();
        bad.shots[0].eye = [1., 1., 0.];
        bad.shots[0].target = [0., 0., 0.];
        bad.shots[0].end_eye = [-1., 1., 0.];
        bad.shots[0].end_target = [0., 0., 0.];
        assert!(bad
            .validate()
            .expect_err("singular mid-dolly")
            .starts_with("E_CAMERA_AXIS"));
        let mut bad = p.clone();
        bad.shots[1].eye = p.shots[0].end_eye;
        bad.shots[1].target = p.shots[0].end_target;
        bad.shots[1].fov = p.shots[0].fov;
        assert!(bad
            .validate()
            .expect_err("no cut")
            .starts_with("E_CAMERA_CUT"));
        // A different focus distance along the *same ray* is not a new view.
        let s = &mut bad.shots[1];
        s.target = std::array::from_fn(|i| s.eye[i] + 2.0 * (s.target[i] - s.eye[i]));
        assert!(bad
            .validate()
            .expect_err("same framing")
            .starts_with("E_CAMERA_CUT"));
    }

    #[test]
    fn only_one_anchored_release_cue_can_follow() {
        let p = baseline();
        type Edit = fn(&mut Project);
        let cases: &[(&str, Edit)] = &[
            ("E_CUE_SET", |q| {
                q.audio.pop();
            }),
            ("E_CUE_ID", |q| q.audio[2].id = "room".into()),
            ("E_CUE_ID", |q| q.audio[2].id = "other".into()),
            ("E_CUE_KIND", |q| q.audio[2].kind = "room".into()),
            ("E_CUE_FOLLOW", |q| q.audio[2].follows_release = false),
            ("E_CUE_FOLLOW", |q| q.audio[0].follows_release = true),
            ("E_CUE_FRAME", |q| q.audio[2].frame += 1),
            ("E_CUE_FRAME", |q| q.audio[3].frame = q.frame_count),
        ];
        for &(code, edit) in cases {
            let mut bad = p.clone();
            edit(&mut bad);
            assert!(bad.validate().expect_err(code).starts_with(code), "{code}");
        }
        let mut reordered = p;
        reordered.audio.swap(0, 2);
        let next = reordered
            .retake(1, 8)
            .expect("cue resolved by unique id, not index");
        assert_eq!(next.audio[0].frame, 114);
    }

    #[test]
    fn scope_audit_rejects_individually_valid_drift_in_locked_fields() {
        let p = baseline();
        let retake = p.retake(1, 8).expect("valid revision");
        type Edit = fn(&mut Project);
        let changes: &[(&str, Edit)] = &[
            ("/builder", |q| q.builder.push('x')),
            ("/id", |q| q.id.push('x')),
            ("/fps", |q| q.fps += 1),
            ("/shots/0/eye/1", |q| q.shots[0].eye[1] += 0.1),
            ("/shots/1/target/0", |q| q.shots[1].target[0] = -0.0),
            ("/beats/offer", |q| q.beats.offer += 1),
            ("/audio", |q| q.audio.swap(0, 1)),
            ("/audio", |q| {
                q.ending_start += 1;
                q.audio[3].frame += 1;
            }),
        ];
        for &(path, edit) in changes {
            let mut drift = retake.clone();
            edit(&mut drift);
            drift
                .validate()
                .expect("valid in isolation; only comparison catches drift");
            let error = p
                .negative_scope_check(&drift, 8)
                .expect_err("unrelated change");
            assert!(
                error.starts_with("E_SCOPE_LOCK") && error.contains(path),
                "{error}"
            );
        }
    }
}
