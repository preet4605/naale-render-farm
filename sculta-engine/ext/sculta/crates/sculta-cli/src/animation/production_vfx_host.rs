//! Typed local part motion and Stage binding for the native VFX timeline.
use super::{
    motion::V,
    production_design::Design,
    production_vfx::{self, ObjectPose, Style, VfxCue},
};
use sculta_core::lit_render::VfxPrimitive;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Interpolation {
    Linear,
    Smoothstep,
    Hold,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PartMotion {
    pub part: String,
    interpolation: Interpolation,
    keys: Vec<PartKey>,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PartKey {
    frame: u32,
    offset: V,
    yaw_deg: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LookRetake {
    pub expected_revision: u32,
    pub cue: String,
    style: Option<Style>,
    intensity: Option<f64>,
    seed: Option<u32>,
}

impl LookRetake {
    pub fn apply(&self, cue: &mut VfxCue) -> Result<(), String> {
        cue.set_look(self.style, self.intensity, self.seed)
    }
}

impl PartMotion {
    fn pose(&self, frame: u32) -> ([f64; 3], f64) {
        // Curves are strictly sorted and non-empty before sampling; clamp before/after their keys.
        let i = self.keys.partition_point(|key| key.frame <= frame);
        if i == 0 {
            return (self.keys[0].offset, self.keys[0].yaw_deg);
        }
        let a = self.keys[i - 1];
        let Some(b) = self.keys.get(i).copied() else {
            return (a.offset, a.yaw_deg);
        };
        let t = f64::from(frame - a.frame) / f64::from(b.frame - a.frame);
        let w = match self.interpolation {
            Interpolation::Linear => t,
            Interpolation::Smoothstep => t * t * (3. - 2. * t),
            Interpolation::Hold => 0.,
        };
        (
            std::array::from_fn(|j| a.offset[j] + (b.offset[j] - a.offset[j]) * w),
            a.yaw_deg + (b.yaw_deg - a.yaw_deg) * w,
        )
    }
}

pub(super) fn at_frame<'a>(
    design: &'a Design,
    motion: &[PartMotion],
    frame: u32,
) -> Result<Cow<'a, Design>, String> {
    if motion.is_empty() {
        return Ok(Cow::Borrowed(design));
    }
    let mut moved = design.clone();
    for track in motion {
        let part = moved
            .parts
            .iter_mut()
            .find(|p| p.id == track.part)
            .ok_or_else(|| format!("E_VFX_MOTION_PART: unknown part {}", track.part))?;
        let (offset, dy) = track.pose(frame);
        part.at = std::array::from_fn(|i| part.at[i] + offset[i]);
        part.yaw_deg += dy;
        if !(-180. ..=180.).contains(&part.yaw_deg) {
            part.yaw_deg = (part.yaw_deg + 180.).rem_euclid(360.) - 180.;
        }
    }
    Ok(Cow::Owned(moved))
}

pub(super) fn check(
    design: &Design,
    motion: &[PartMotion],
    visual: &[VfxCue],
    frame_count: u32,
) -> Result<(), String> {
    if motion.is_empty() && visual.is_empty() {
        return Ok(());
    }
    if motion.len() > 24 {
        return Err("E_VFX_MOTION_BUDGET: at most 24 independent part tracks".into());
    }
    let names = design
        .parts
        .iter()
        .map(|p| p.id.clone())
        .collect::<BTreeSet<_>>();
    let mut seen = BTreeSet::new();
    for t in motion {
        if !names.contains(&t.part) || !seen.insert(&t.part) {
            return Err(format!(
                "E_VFX_MOTION_PART: unknown or repeated part {}",
                t.part
            ));
        }
        if !(2..=32).contains(&t.keys.len())
            || t.keys.iter().any(|k| {
                k.frame >= frame_count
                    || !k
                        .offset
                        .iter()
                        .all(|p| p.is_finite() && (-8. ..=8.).contains(p))
                    || !k.yaw_deg.is_finite()
                    || !(-360. ..=360.).contains(&k.yaw_deg)
            })
            || t.keys.windows(2).any(|k| k[0].frame >= k[1].frame)
        {
            return Err(format!(
                "E_VFX_MOTION_KEYS: 2..=32 bounded ordered distinct keys required for {}",
                t.part
            ));
        }
        for k in t.keys.windows(2) {
            let a = k[0];
            let b = k[1];
            let d: V = std::array::from_fn(|i| b.offset[i] - a.offset[i]);
            let slope = match t.interpolation {
                Interpolation::Linear => 1. / f64::from(b.frame - a.frame),
                Interpolation::Smoothstep => 1.5 / f64::from(b.frame - a.frame),
                Interpolation::Hold => 1.,
            };
            if d[0].hypot(d[1]).hypot(d[2]) * slope > 1.
                || (b.yaw_deg - a.yaw_deg).abs() * slope > 45.
            {
                return Err(format!(
                    "E_VFX_MOTION_SPEED: {} moves outside the per-frame bound",
                    t.part
                ));
            }
        }
    }
    production_vfx::configuration(visual, frame_count, &names)?;
    if !motion.is_empty() {
        // Full preflight before output: a plausible endpoint can still hit the floor or leave
        // the authored envelope at an interior frame, particularly on a rotating parent.
        for frame in 0..frame_count {
            at_frame(design, motion, frame)?
                .standalone_poses()
                .map_err(|e| format!("E_VFX_MOVED_GEOMETRY frame {frame}: {e}"))?;
        }
    }
    Ok(())
}

pub(super) enum Timeline {
    Empty,
    Static(BTreeMap<String, ObjectPose>),
    Motion(Vec<BTreeMap<String, ObjectPose>>),
}

impl Timeline {
    pub fn new(
        design: &Design,
        motion: &[PartMotion],
        visual: &[VfxCue],
        frame_count: u32,
    ) -> Result<Self, String> {
        if visual.is_empty() {
            return Ok(Self::Empty);
        }
        fn mapped(design: &Design) -> Result<BTreeMap<String, ObjectPose>, String> {
            Ok(design
                .standalone_poses()?
                .into_iter()
                .map(|(k, (position, yaw_deg))| (k, ObjectPose { position, yaw_deg }))
                .collect())
        }
        if motion.is_empty() {
            return Ok(Self::Static(mapped(design)?));
        }
        let mut frames = Vec::with_capacity(frame_count as usize);
        for n in 0..frame_count {
            frames.push(mapped(at_frame(design, motion, n)?.as_ref())?);
        }
        Ok(Self::Motion(frames))
    }

    pub fn sample(
        &self,
        visual: &[VfxCue],
        n: u32,
        fps: u32,
    ) -> Result<(Vec<VfxPrimitive>, Value), String> {
        let (primitives, mut witness) = production_vfx::sample(visual, n, fps, |id, frame| {
            let resolve = match self {
                Self::Empty => None,
                Self::Static(map) => Some(map),
                Self::Motion(frames) => frames.get(frame as usize),
            };
            resolve.and_then(|map| map.get(id)).cloned()
        })?;
        witness["primitive_buffer_key"] =
            json!(super::store::checksum(&primitive_bytes(&primitives)));
        Ok((primitives, witness))
    }
}

/// Compact versioned renderer input, for equality and diagnosis, not a cache credential.
/// The data is actual ordered renderer inputs, not a second reconstruction of the effects.
pub(super) fn primitive_bytes(primitives: &[VfxPrimitive]) -> Vec<u8> {
    fn push(bytes: &mut Vec<u8>, values: &[f32]) {
        for x in values {
            bytes.extend_from_slice(&x.to_le_bytes());
        }
    }
    let mut bytes = Vec::with_capacity(8 + primitives.len() * 49);
    bytes.extend_from_slice(b"VFX1");
    bytes.extend_from_slice(&(primitives.len() as u32).to_le_bytes());
    for primitive in primitives {
        match primitive {
            VfxPrimitive::Glow {
                center,
                radius,
                color,
                intensity,
            } => {
                bytes.push(1);
                push(&mut bytes, center);
                push(&mut bytes, &[*radius]);
                push(&mut bytes, color);
                push(&mut bytes, &[*intensity]);
            }
            VfxPrimitive::Streak {
                a,
                b,
                radius,
                color,
                intensity,
            } => {
                bytes.push(2);
                push(&mut bytes, a);
                push(&mut bytes, b);
                push(&mut bytes, &[*radius]);
                push(&mut bytes, color);
                push(&mut bytes, &[*intensity]);
            }
            VfxPrimitive::Smoke {
                center,
                radii,
                color,
                density,
                seed,
                phase,
            } => {
                bytes.push(3);
                push(&mut bytes, center);
                push(&mut bytes, radii);
                push(&mut bytes, color);
                push(&mut bytes, &[*density]);
                bytes.extend_from_slice(&seed.to_le_bytes());
                push(&mut bytes, &[*phase]);
            }
        }
    }
    bytes
}

pub(super) fn schema() -> Value {
    json!({
      "status":"native_vfx_contract_not_art_approval","stage_schema":1,"frame_clock":{"fps":24,"zero_based":true,"cue_end":"exclusive"},
      "units":"world y-up metres; style color linear RGB",
      "commands":[
        "sculta animation vfx inspect STAGE.json",
        "sculta animation vfx sample STAGE.json --frame N [--out-primitives INPUT.vfxbin]",
        "sculta animation vfx render STAGE.json --frame N --width W --height H --out FRAME.png",
        "sculta animation vfx sequence STAGE.json --start N --end EXCLUSIVE --width W --height H --out DIR",
        "sculta animation vfx retake STAGE.json LOOK.json --out NEW.json"
      ],
      "stage_additions":{
        "motion":[{"part":"courier","interpolation":"smoothstep","keys":[{"frame":0,"offset":[0,0,0],"yaw_deg":0},{"frame":120,"offset":[3,0,0],"yaw_deg":25}]}],
        "visual_fx":[
          {"id":"sparks","start":120,"end":144,"anchor":{"kind":"part","id":"courier","offset":[0,0.10,0]},"seed":42,"intensity":1.3,"style":{"color":[1,0.54,0.16],"scale":1},
           "effect":{"kind":"particles","count":24,"emit_frames":5,"life_frames":17,"radius_m":0.027,"speed_m_s":2.2,"spread_m":0.06,"gravity_m_s2":3.8,"space":"world"}},
          {"id":"vent","start":8,"end":82,"anchor":{"kind":"world","at":[-1,0.35,-0.8]},"seed":43,"intensity":0.8,"style":{"color":[0.22,0.38,0.5],"scale":1},
           "effect":{"kind":"smoke","puffs":5,"life_frames":22,"radius_m":0.32,"drift_m_s":[0.24,0.46,0.03],"density":2.6}},
          {"id":"ribbon","start":8,"end":116,"anchor":{"kind":"part","id":"courier","offset":[0,0,0]},"seed":44,"intensity":1.2,"style":{"color":[0.08,0.4,1],"scale":1},
           "effect":{"kind":"trail","history_frames":12,"step_frames":1,"radius_m":0.055}},
          {"id":"mark","start":120,"end":127,"anchor":{"kind":"part","id":"courier","offset":[0,0.05,0.3]},"seed":41,"intensity":1.5,"style":{"color":[1,0.48,0.07],"scale":1},
           "effect":{"kind":"impact","normal":[0,0,1],"radius_m":0.65,"rays":11}}
        ]
      },
      "retake_request":{"expected_revision":1,"cue":"mark","style":{"color":[0.2,0.8,1],"scale":1.2},"intensity":1.4,"seed":4},
      "retake_contract":"At least one changed look field. Existing cue ID, anchor, time and effect recipe cannot move. Output is a new draft.",
      "supports":"Default native lit raster; direct per-frame and silent batch output; modeled opaque occlusion and analytic smoke-shaped density",
      "excludes":["skeletal bone binding","fluid or particle collision solving","path tracing of these cues","render passes/compositing","audio authoring"]
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_local_part_motion_clamps_interpolates_and_steps() {
        let t: PartMotion = serde_json::from_value(json!({
           "part":"courier","interpolation":"smoothstep",
           "keys":[{"frame":4,"offset":[0.,0.,0.],"yaw_deg":0.},
                    {"frame":12,"offset":[2.,0.,-1.],"yaw_deg":40.}]
        }))
        .expect("representative curve");
        assert_eq!(t.pose(0), ([0., 0., 0.], 0.));
        assert_eq!(t.pose(8), ([1., 0., -0.5], 20.));
        assert_eq!(t.pose(12), t.pose(40));
        assert!(t.pose(6).0[0] < 0.5);
        let hold = PartMotion {
            interpolation: Interpolation::Hold,
            ..t
        };
        assert_eq!(hold.pose(11), ([0., 0., 0.], 0.));
    }
}
