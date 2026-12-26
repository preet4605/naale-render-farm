//! Authored stage VFX. Distances are metres in the stage's Y-up space; RGB is linear.
//! These are bounded analytic emitters, not a fluid solver or a persistent simulation.
//! Every birth, pose lookup and random value is a function of absolute integer frame,
//! authored input and sample index. Sampling a frame does not step through previous frames.
use sculta_core::lit_render::VfxPrimitive;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;

type Point = [f64; 3];

const MAX_FRAMES: u32 = 720;
const MAX_CUES: usize = 32;
// Peak simultaneous upper bounds, not a ban on many successive small cues.
const MAX_PRIMITIVES: usize = 256;
const MAX_PUFFS: usize = 16;
const RING_EDGES: u32 = 24;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct VfxCue {
    pub id: String,
    pub start: u32,
    pub end: u32,
    pub anchor: Anchor,
    pub seed: u32,
    pub intensity: f64,
    pub style: Style,
    pub effect: Effect,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Anchor {
    World { at: Point },
    Part { id: String, offset: Point },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Style {
    /// Linear scene color. This is not an sRGB CSS color.
    pub color: Point,
    /// Scales visible radii/widths and emitter spread; never retimes the cue.
    pub scale: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Space {
    World,
    Attached,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Effect {
    Particles {
        count: u32,
        emit_frames: u32,
        life_frames: u32,
        radius_m: f64,
        speed_m_s: f64,
        spread_m: f64,
        gravity_m_s2: f64,
        space: Space,
    },
    Smoke {
        puffs: u32,
        life_frames: u32,
        radius_m: f64,
        drift_m_s: Point,
        density: f64,
    },
    Trail {
        history_frames: u32,
        step_frames: u32,
        radius_m: f64,
    },
    Impact {
        /// World-space plane normal; normalized on evaluation.
        normal: Point,
        radius_m: f64,
        rays: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ObjectPose {
    pub position: Point,
    pub yaw_deg: f64,
}

fn bounded(x: f64, min: f64, max: f64) -> bool {
    x.is_finite() && (min..=max).contains(&x)
}
fn bounded_point(p: Point, min: f64, max: f64) -> bool {
    p.into_iter().all(|x| bounded(x, min, max))
}
fn valid_name(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=28).contains(&b.len())
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || *x == b'_')
}

impl Effect {
    fn name(self) -> &'static str {
        match self {
            Self::Particles { .. } => "particles",
            Self::Smoke { .. } => "smoke",
            Self::Trail { .. } => "trail",
            Self::Impact { .. } => "impact",
        }
    }
}
impl VfxCue {
    fn err(&self, code: &str, why: &str) -> String {
        format!("E_VFX_{code} {}: {why}", self.id)
    }

    // Validate before any sampling loop. Return a worst-case concurrent budget.
    fn bounds(&self, frame_count: u32) -> Result<(usize, usize), String> {
        if !valid_name(&self.id) {
            return Err(self.err("ID", "use a lowercase stage identifier of at most 28 bytes"));
        }
        if self.start >= self.end || self.end > frame_count {
            return Err(self.err(
                "SPAN",
                "expected 0 <= start < end <= frame_count (end exclusive)",
            ));
        }
        match &self.anchor {
            Anchor::World { at } if bounded_point(*at, -32., 32.) => (),
            Anchor::Part { id, offset } if valid_name(id) && bounded_point(*offset, -8., 8.) => (),
            _ => {
                return Err(self.err(
                    "ANCHOR",
                    "expected a bounded world point or named part with a local offset",
                ))
            }
        }
        if !bounded(self.intensity, 0., 8.)
            || !bounded(self.style.scale, 0.2, 3.)
            || !bounded_point(self.style.color, 0., 1.)
            || (!matches!(self.effect, Effect::Smoke { .. }) && self.style.color == [0.; 3])
        {
            return Err(self.err("LOOK", "intensity 0..8 (0 mutes), scale 0.2..3, linear RGB 0..1; emissive RGB cannot be black"));
        }
        let span = self.end - self.start;
        match self.effect {
            Effect::Particles {
                count,
                emit_frames,
                life_frames,
                radius_m,
                speed_m_s,
                spread_m,
                gravity_m_s2,
                space,
            } if (1..=96).contains(&count)
                && (1..=span).contains(&emit_frames)
                && (count > 1 || emit_frames == 1)
                && (1..=96).contains(&life_frames)
                && bounded(radius_m, 0.001, 0.3)
                && bounded(speed_m_s, 0.01, 10.)
                && bounded(spread_m, 0., 1.0)
                && bounded(gravity_m_s2, 0., 12.)
                && (space == Space::World || matches!(self.anchor, Anchor::Part { .. })) =>
            {
                Ok((count as usize, 0))
            }
            Effect::Smoke {
                puffs,
                life_frames,
                radius_m,
                drift_m_s,
                density,
            } if (1..=12).contains(&puffs)
                && (3..=96).contains(&life_frames)
                && bounded(radius_m, 0.015, 1.5)
                && radius_m * self.style.scale <= 2.
                && bounded_point(drift_m_s, -4., 4.)
                && bounded(density, 0.05, 16.) =>
            {
                Ok((puffs as usize, puffs as usize))
            }
            Effect::Trail {
                history_frames,
                step_frames,
                radius_m,
            } if matches!(self.anchor, Anchor::Part { .. })
                && (1..=64).contains(&history_frames)
                && (1..=history_frames).contains(&step_frames)
                && history_frames.div_ceil(step_frames) <= 32
                && bounded(radius_m, 0.002, 0.35) =>
            {
                Ok((history_frames.div_ceil(step_frames) as usize, 0))
            }
            Effect::Impact {
                normal,
                radius_m,
                rays,
            } if span <= 12
                && bounded_point(normal, -4., 4.)
                && length(normal) >= 0.01
                && bounded(radius_m, 0.035, 2.)
                && radius_m * self.style.scale <= 3.5
                && (3..=24).contains(&rays) =>
            {
                Ok(((rays + RING_EDGES + 1) as usize, 0))
            }
            _ => Err(self.err(
                "CONTROL",
                "invalid emitter range, placement or local effect budget",
            )),
        }
    }

    /// Change only look controls. No partial edit is applied if validation fails.
    pub(crate) fn set_look(
        &mut self,
        style: Option<Style>,
        intensity: Option<f64>,
        seed: Option<u32>,
    ) -> Result<(), String> {
        let mut edited = self.clone();
        if let Some(v) = style {
            edited.style = v;
        }
        if let Some(v) = intensity {
            edited.intensity = v;
        }
        if let Some(v) = seed {
            edited.seed = v;
        }
        edited.bounds(MAX_FRAMES)?;
        if edited == *self {
            return Err(self.err("NO_CHANGE", "retake must change at least one look control"));
        }
        *self = edited;
        Ok(())
    }
}

/// Strict structural and worst-overlap validation for authored and edited stage documents.
pub(crate) fn configuration(
    cues: &[VfxCue],
    frame_count: u32,
    known_parts: &BTreeSet<String>,
) -> Result<(), String> {
    if !(1..=MAX_FRAMES).contains(&frame_count) || cues.len() > MAX_CUES {
        return Err("E_VFX_BUDGET: maximum 32 cues on a 1..720 frame timeline".into());
    }
    let mut ids = BTreeSet::new();
    let mut starts = vec![(0_i32, 0_i32); frame_count as usize + 1];
    for c in cues {
        let (n, s) = c.bounds(frame_count)?;
        if !ids.insert(c.id.as_str()) {
            return Err(c.err("ID", "duplicate cue ID"));
        }
        if let Anchor::Part { id, .. } = &c.anchor {
            if !known_parts.contains(id) {
                return Err(c.err("PART", &format!("unknown anchor part {id}")));
            }
        }
        starts[c.start as usize].0 += n as i32;
        starts[c.start as usize].1 += s as i32;
        starts[c.end as usize].0 -= n as i32;
        starts[c.end as usize].1 -= s as i32;
    }
    let (mut n, mut s) = (0, 0);
    for (frame, delta) in starts.into_iter().enumerate() {
        n += delta.0;
        s += delta.1;
        if n > MAX_PRIMITIVES as i32 || s > MAX_PUFFS as i32 {
            return Err(format!("E_VFX_BUDGET: overlapping cues at frame {frame} reserve {n} primitives / {s} puffs (caps 256 / 16)"));
        }
    }
    Ok(())
}

fn add(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] + b[i])
}
fn sub(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}
fn mul(p: Point, m: f64) -> Point {
    p.map(|a| a * m)
}
fn length(p: Point) -> f64 {
    p[0].hypot(p[1]).hypot(p[2])
}
fn unit(p: Point) -> Point {
    mul(p, length(p).recip())
}
fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn yaw(p: Point, degrees: f64) -> Point {
    let (s, c) = degrees.to_radians().sin_cos();
    [p[0] * c + p[2] * s, p[1], -p[0] * s + p[2] * c]
}
fn f32p(p: Point) -> [f32; 3] {
    p.map(|x| x as f32)
}

// Counter-based visual noise: no RNG state, global seed, OS randomness, or frame dependency.
fn bits(seed: u32, index: u32, channel: u32) -> u32 {
    let mut x = seed ^ index.wrapping_mul(0x9e37_79b9) ^ channel.wrapping_mul(0x85eb_ca6b);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}
fn noise(seed: u32, index: u32, channel: u32) -> f64 {
    (f64::from(bits(seed, index, channel)) + 0.5) / 4_294_967_296.
}
fn signed(seed: u32, index: u32, channel: u32) -> f64 {
    noise(seed, index, channel) * 2. - 1.
}
fn direction(y: f64, a: f64) -> Point {
    let z = (1. - y * y).max(0.).sqrt();
    [z * a.cos(), y, z * a.sin()]
}

struct Resolver<'a, F> {
    source: F,
    // Cache real part poses, not transformed cue offsets. No data survives a sample call.
    cache: BTreeMap<(&'a str, u32), ObjectPose>,
}
impl<'a, F: Fn(&str, u32) -> Option<ObjectPose>> Resolver<'a, F> {
    fn anchor(&mut self, cue: &'a VfxCue, frame: u32) -> Result<ObjectPose, String> {
        match &cue.anchor {
            Anchor::World { at } => Ok(ObjectPose {
                position: *at,
                yaw_deg: 0.,
            }),
            Anchor::Part { id, offset } => {
                let key = (id.as_str(), frame);
                let p = if let Some(p) = self.cache.get(&key) {
                    *p
                } else {
                    let p = (self.source)(id, frame)
                        .ok_or_else(|| cue.err("POSE", &format!("no pose for {id} at {frame}")))?;
                    if !bounded_point(p.position, -64., 64.) || !bounded(p.yaw_deg, -65536., 65536.)
                    {
                        return Err(cue.err(
                            "POSE",
                            &format!("nonfinite or out-of-range pose for {id} at {frame}"),
                        ));
                    }
                    self.cache.insert(key, p);
                    p
                };
                Ok(ObjectPose {
                    position: add(p.position, yaw(*offset, p.yaw_deg)),
                    yaw_deg: p.yaw_deg,
                })
            }
        }
    }
}
fn point_at(p: ObjectPose, local: Point) -> Point {
    add(p.position, yaw(local, p.yaw_deg))
}

fn glow(at: Point, radius: f64, color: Point, intensity: f64) -> VfxPrimitive {
    VfxPrimitive::Glow {
        center: f32p(at),
        radius: radius as f32,
        color: f32p(color),
        intensity: intensity as f32,
    }
}
fn streak(a: Point, b: Point, radius: f64, color: Point, intensity: f64) -> VfxPrimitive {
    VfxPrimitive::Streak {
        a: f32p(a),
        b: f32p(b),
        radius: radius as f32,
        color: f32p(color),
        intensity: intensity as f32,
    }
}

fn particles<'a, F: Fn(&str, u32) -> Option<ObjectPose>>(
    cue: &'a VfxCue,
    frame: u32,
    fps: u32,
    resolver: &mut Resolver<'a, F>,
    primitives: &mut Vec<VfxPrimitive>,
) -> Result<Value, String> {
    let Effect::Particles {
        count,
        emit_frames,
        life_frames,
        radius_m,
        speed_m_s,
        spread_m,
        gravity_m_s2,
        space,
    } = cue.effect
    else {
        return Err(cue.err("TYPE", "particles expected"));
    };
    let mut first = None;
    let mut live = 0;
    let mut released = 0;
    for i in 0..count {
        let birth = cue.start + i * (emit_frames - 1) / (count - 1).max(1);
        if birth > frame {
            continue;
        }
        released += 1;
        let age = frame - birth;
        if age >= life_frames {
            continue;
        }
        live += 1;
        let r = |channel| noise(cue.seed, i, channel);
        let drift = mul(
            direction(r(1) * 1.12 - 0.12, r(2) * TAU),
            speed_m_s * (0.6 + 0.4 * r(3)),
        );
        let spread = mul(
            direction(signed(cue.seed, i, 4), r(5) * TAU),
            spread_m * cue.style.scale * r(6).cbrt(),
        );
        let at_age = |a: u32| {
            let t = f64::from(a) / f64::from(fps);
            let mut p = add(spread, mul(drift, t));
            p[1] -= 0.5 * gravity_m_s2 * t * t;
            p
        };
        let emission = resolver.anchor(cue, birth)?;
        let now = if space == Space::World {
            emission
        } else {
            resolver.anchor(cue, frame)?
        };
        let pos = point_at(now, at_age(age));
        let prior = if age == 0 {
            pos
        } else {
            let then = if space == Space::World {
                emission
            } else {
                resolver.anchor(cue, frame - 1)?
            };
            point_at(then, at_age(age - 1))
        };
        let fade = 1. - f64::from(age) / f64::from(life_frames);
        let radius = radius_m * cue.style.scale * (0.73 + 0.37 * r(7)) * (0.46 + 0.54 * fade);
        let energy = cue.intensity * (2.55 + 0.95 * r(8)) * fade;
        // Bright point at birth, then a sub-frame shutter streak rather than a billboard.
        let tail = add(pos, mul(sub(prior, pos), 0.68));
        let motion = f32p(tail) != f32p(pos) && length(sub(tail, pos)) > radius * 0.20;
        if cue.intensity > 0. {
            primitives.push(if motion {
                streak(tail, pos, radius, cue.style.color, energy)
            } else {
                glow(pos, radius, cue.style.color, energy)
            });
        }
        if first.is_none() {
            first = Some(json!({"index":i,"birth_frame":birth,"age_frames":age,
                "birth_anchor_world_m":emission.position,"center_world_m":pos,
                "previous_world_m":prior,"radius_m":radius}));
        }
    }
    Ok(json!({"space":space,"released":released,"live_particles":live,"first":first}))
}

fn smoke<'a, F: Fn(&str, u32) -> Option<ObjectPose>>(
    cue: &'a VfxCue,
    frame: u32,
    fps: u32,
    resolver: &mut Resolver<'a, F>,
    primitives: &mut Vec<VfxPrimitive>,
) -> Result<Value, String> {
    let Effect::Smoke {
        puffs,
        life_frames,
        radius_m,
        drift_m_s,
        density,
    } = cue.effect
    else {
        return Err(cue.err("TYPE", "smoke expected"));
    };
    let local = frame - cue.start;
    let mut first = None;
    let mut live = 0;
    for i in 0..puffs {
        let first_release = i * life_frames / puffs;
        if local < first_release {
            continue;
        }
        let cycle = (local - first_release) / life_frames;
        let age = (local - first_release) % life_frames;
        let birth = frame - age;
        let at = resolver.anchor(cue, birth)?;
        let index = i + cycle * puffs;
        let r = |channel| noise(cue.seed, index, channel);
        let s = |channel| signed(cue.seed, index, channel);
        let t = f64::from(age) / f64::from(fps);
        let u = f64::from(age) / f64::from(life_frames);
        let base = radius_m * cue.style.scale;
        let jitter = mul([s(1), s(2) * 0.42, s(3)], base * 0.33);
        let curl = mul(
            [
                (TAU * (u / 2.0 + r(4))).sin(),
                s(5) * 0.48,
                (TAU * (u / 2.0 + r(6))).cos(),
            ],
            base * 0.32 * u,
        );
        // Puffs detach at birth; drift is a world-space velocity, independent of emitter yaw.
        let center = add(add(point_at(at, jitter), mul(drift_m_s, t)), curl);
        let growing = base * (0.42 + 0.86 * u) * (0.91 + 0.16 * r(7));
        let radii = mul(
            [0.83 + 0.22 * r(8), 1.02 + 0.31 * r(9), 0.84 + 0.24 * r(10)],
            growing,
        );
        // Density follows age, not absolute scene time. Keep the first visible puff at ignition.
        let onset = 0.42 + 0.58 * (u / 0.19).min(1.);
        let extinction = density * cue.intensity * onset * (1. - u).powf(0.80);
        if cue.intensity > 0. {
            primitives.push(VfxPrimitive::Smoke {
                center: f32p(center),
                radii: f32p(radii),
                color: f32p(cue.style.color),
                density: extinction as f32,
                seed: bits(cue.seed, index, 11),
                phase: (t * 0.55) as f32,
            });
        }
        if first.is_none() {
            first = Some(json!({"index":index,"birth_frame":birth,"age_frames":age,
                "birth_anchor_world_m":at.position,"center_world_m":center,"radii_m":radii,"density":extinction}));
        }
        live += 1;
    }
    Ok(json!({"model":"advected_ellipsoid_puffs","live_puffs":live,"first":first}))
}

fn trail<'a, F: Fn(&str, u32) -> Option<ObjectPose>>(
    cue: &'a VfxCue,
    frame: u32,
    resolver: &mut Resolver<'a, F>,
    primitives: &mut Vec<VfxPrimitive>,
) -> Result<Value, String> {
    let Effect::Trail {
        history_frames,
        step_frames,
        radius_m,
    } = cue.effect
    else {
        return Err(cue.err("TYPE", "trail expected"));
    };
    let oldest = frame.saturating_sub(history_frames).max(cue.start);
    let newest_pos = resolver.anchor(cue, frame)?.position;
    let mut newer_f = frame;
    let mut newer_p = newest_pos;
    let mut spans = 0;
    let mut nonstationary = 0;
    let mut arc_m = 0.;
    let phase = noise(cue.seed, 0, 19) * TAU;
    while newer_f > oldest {
        let older_f = newer_f.saturating_sub(step_frames).max(oldest);
        let older_p = resolver.anchor(cue, older_f)?.position;
        let d = length(sub(newer_p, older_p));
        arc_m += d;
        if d > 1e-6 && f32p(newer_p) != f32p(older_p) {
            let midpoint_age = (f64::from(frame - newer_f) + f64::from(frame - older_f)) * 0.5;
            let head = 1. - midpoint_age / f64::from(history_frames);
            let accent = 0.94 + 0.06 * (phase + head * TAU).cos();
            let width = radius_m * cue.style.scale * (0.21 + 0.79 * head) * accent;
            let strength = cue.intensity * 2.5 * (0.09 + 0.91 * head * head) * accent;
            if cue.intensity > 0. {
                primitives.push(streak(older_p, newer_p, width, cue.style.color, strength));
            }
            nonstationary += 1;
        }
        spans += 1;
        newer_f = older_f;
        newer_p = older_p;
    }
    Ok(
        json!({"history_segments":spans,"moving_segments":nonstationary,"sampled_arc_m":arc_m,
        "oldest":{"frame":oldest,"position_world_m":newer_p},
        "newest":{"frame":frame,"position_world_m":newest_pos}}),
    )
}

fn impact(
    cue: &VfxCue,
    frame: u32,
    center: Point,
    primitives: &mut Vec<VfxPrimitive>,
) -> Result<Value, String> {
    let Effect::Impact {
        normal,
        radius_m,
        rays,
    } = cue.effect
    else {
        return Err(cue.err("TYPE", "impact expected"));
    };
    let n = unit(normal);
    let axis = if n[1].abs() < 0.9 {
        [0., 1., 0.]
    } else {
        [1., 0., 0.]
    };
    let a = unit(cross(axis, n));
    let b = cross(n, a);
    let dir = |angle: f64| add(mul(a, angle.cos()), mul(b, angle.sin()));
    let u = f64::from(frame - cue.start) / f64::from(cue.end - cue.start);
    let size = radius_m * cue.style.scale;
    let ring = size * (0.34 + 0.64 * (1. - (1. - u) * (1. - u)));
    let strength = cue.intensity * (0.35 + 0.65 * (1. - u).powf(1.3));
    let phase = noise(cue.seed, 0, 20) * TAU;
    let mut first_ray = None;
    for j in 0..RING_EDGES {
        let at = |k: u32| {
            add(
                center,
                mul(
                    dir(phase + TAU * f64::from(k % RING_EDGES) / f64::from(RING_EDGES)),
                    ring,
                ),
            )
        };
        if cue.intensity > 0. {
            primitives.push(streak(
                at(j),
                at(j + 1),
                size * (0.022 - 0.010 * u),
                cue.style.color,
                3.8 * strength,
            ));
        }
    }
    for j in 0..rays {
        let r = |channel| noise(cue.seed, j, channel);
        let spacing = TAU / f64::from(rays);
        let radial = dir(phase + spacing * (f64::from(j) + (r(21) - 0.5) * 0.49));
        let start = add(center, mul(radial, size * (0.12 + 0.28 * r(22) + 0.41 * u)));
        // Ray ends leave the graphic's plane; they are camera-independent, depth-tested geometry.
        let end = add(
            add(center, mul(radial, size * (0.68 + 0.44 * r(23) + 0.17 * u))),
            mul(
                n,
                size * (0.04 + 0.19 * r(24)) * if j % 2 == 0 { 1. } else { -1. },
            ),
        );
        if cue.intensity > 0. {
            primitives.push(streak(
                start,
                end,
                size * (0.012 + 0.009 * r(25)),
                cue.style.color,
                4.2 * strength,
            ));
        }
        if j == 0 {
            first_ray = Some(json!({"a_world_m":start,"b_world_m":end}));
        }
    }
    if cue.intensity > 0. {
        primitives.push(glow(
            center,
            size * (0.13 - 0.08 * u),
            cue.style.color,
            5.4 * strength,
        ));
    }
    Ok(
        json!({"anchor_frame":cue.start,"normal_world":n,"ring_radius_m":ring,"ray_count":rays,
        "ring_segments":RING_EDGES,"first_ray":first_ray}),
    )
}

/// Standalone safe evaluator. Per-frame proof reports bounded witnesses, not unbounded
/// particle lists. Cue ordering is stable by ID, even if the editor reorders unrelated cues.
pub(crate) fn sample<F: Fn(&str, u32) -> Option<ObjectPose>>(
    cues: &[VfxCue],
    frame: u32,
    fps: u32,
    pose: F,
) -> Result<(Vec<VfxPrimitive>, Value), String> {
    if frame >= MAX_FRAMES || !(12..=120).contains(&fps) || cues.len() > MAX_CUES {
        return Err(
            "E_VFX_SAMPLE: frame must be <720, sampling at 12..120 fps with at most 32 cues".into(),
        );
    }
    let mut sorted: Vec<_> = cues.iter().collect();
    sorted.sort_unstable_by(|a, b| a.id.cmp(&b.id));
    if sorted.windows(2).any(|w| w[0].id == w[1].id) {
        return Err("E_VFX_ID: duplicate cue ID".into());
    }
    let mut total = 0;
    let mut puff_budget = 0;
    for c in &sorted {
        let (n, s) = c.bounds(MAX_FRAMES)?;
        if (c.start..c.end).contains(&frame) {
            total += n;
            puff_budget += s;
        }
    }
    if total > MAX_PRIMITIVES || puff_budget > MAX_PUFFS {
        return Err("E_VFX_BUDGET: overlapping cue limits exceeded".into());
    }
    let mut out = Vec::with_capacity(total);
    let mut rows = Vec::new();
    let mut resolver = Resolver {
        source: pose,
        cache: BTreeMap::new(),
    };
    for c in sorted {
        if !(c.start..c.end).contains(&frame) {
            continue;
        }
        let anchor_frame = if matches!(c.effect, Effect::Impact { .. }) {
            c.start
        } else {
            frame
        };
        let at = resolver.anchor(c, anchor_frame)?.position;
        let before = out.len();
        let witness = match c.effect {
            Effect::Particles { .. } => particles(c, frame, fps, &mut resolver, &mut out)?,
            Effect::Smoke { .. } => smoke(c, frame, fps, &mut resolver, &mut out)?,
            Effect::Trail { .. } => trail(c, frame, &mut resolver, &mut out)?,
            Effect::Impact { .. } => impact(c, frame, at, &mut out)?,
        };
        let (mut glows, mut streaks, mut puffs) = (0, 0, 0);
        for primitive in &out[before..] {
            // Validate the actual f32 bridge payload; a receipt must not endorse an unrenderable frame.
            primitive
                .validate()
                .map_err(|err| format!("E_VFX_EVALUATED {} frame {frame}: {err}", c.id))?;
            match primitive {
                VfxPrimitive::Glow { .. } => glows += 1,
                VfxPrimitive::Streak { .. } => streaks += 1,
                VfxPrimitive::Smoke { .. } => puffs += 1,
            }
        }
        rows.push(
            json!({"id":c.id,"kind":c.effect.name(),"start":c.start,"end_exclusive":c.end,
            "anchor_world_m":at,"anchor_frame":anchor_frame,"primitive_count":out.len()-before,
            "counts":{"glows":glows,"streaks":streaks,"smoke":puffs},"witness":witness}),
        );
    }
    let report = json!({"frame":frame,"primitive_count":out.len(),"active":rows});
    Ok((out, report))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn names() -> BTreeSet<String> {
        BTreeSet::from(["orb".into()])
    }
    fn anchored() -> Anchor {
        Anchor::Part {
            id: "orb".into(),
            offset: [0.25, 0.15, -0.1],
        }
    }
    fn cue(name: &str, start: u32, end: u32, effect: Effect) -> VfxCue {
        VfxCue {
            id: name.into(),
            start,
            end,
            anchor: anchored(),
            seed: 43,
            intensity: 1.3,
            style: Style {
                color: [1., 0.34, 0.06],
                scale: 1.,
            },
            effect,
        }
    }
    fn sparks(count: u32, emit_frames: u32, life_frames: u32, space: Space) -> Effect {
        Effect::Particles {
            count,
            emit_frames,
            life_frames,
            radius_m: 0.032,
            speed_m_s: 2.2,
            spread_m: 0.12,
            gravity_m_s2: 3.8,
            space,
        }
    }
    fn fog(puffs: u32) -> Effect {
        Effect::Smoke {
            puffs,
            life_frames: 14,
            radius_m: 0.29,
            drift_m_s: [0.3, 0.6, -0.12],
            density: 5.,
        }
    }
    fn paint() -> Effect {
        Effect::Trail {
            history_frames: 8,
            step_frames: 2,
            radius_m: 0.04,
        }
    }
    fn hit() -> Effect {
        Effect::Impact {
            normal: [0.2, 0.8, -0.3],
            radius_m: 0.7,
            rays: 9,
        }
    }
    fn still(id: &str, _: u32) -> Option<ObjectPose> {
        (id == "orb").then_some(ObjectPose {
            position: [0., 0., 0.],
            yaw_deg: 0.,
        })
    }
    fn moving(id: &str, f: u32) -> Option<ObjectPose> {
        let t = f64::from(f);
        (id == "orb").then_some(ObjectPose {
            position: [t * 0.125, 0.7 + t * 0.005, t * -0.04],
            yaw_deg: t * 7.0,
        })
    }
    fn xyz(v: &Value) -> Point {
        std::array::from_fn(|i| v[i].as_f64().expect("witness point"))
    }
    fn near(a: Point, b: Point) {
        assert!(length(sub(a, b)) < 1e-8, "{a:?} != {b:?}");
    }
    fn report(c: &VfxCue, f: u32) -> Value {
        sample(std::slice::from_ref(c), f, 24, moving).unwrap().1
    }

    #[test]
    fn strict_schema_roundtrips_every_family_and_refuses_unknown_controls() {
        for fx in [sparks(9, 2, 7, Space::World), fog(3), paint(), hit()] {
            let original = cue("test", 10, 18, fx);
            let j = serde_json::to_value(&original).unwrap();
            assert_eq!(
                serde_json::from_value::<VfxCue>(j.clone()).unwrap(),
                original
            );
            for field in ["anchor", "effect", "style"] {
                let mut bad = j.clone();
                bad[field]["unimplemented"] = json!(true);
                assert!(serde_json::from_value::<VfxCue>(bad).is_err(), "{field}");
            }
            let mut bad = j.clone();
            bad["extra"] = json!("unknown");
            assert!(serde_json::from_value::<VfxCue>(bad).is_err());
            let mut bad = j;
            bad.as_object_mut().unwrap().remove("seed");
            assert!(serde_json::from_value::<VfxCue>(bad).is_err());
        }
    }

    #[test]
    fn bad_names_anchor_controls_frames_and_nonfinite_pose_fail_closed() {
        let good = cue("valid", 2, 10, sparks(20, 2, 15, Space::World));
        let check = |c: &VfxCue| configuration(std::slice::from_ref(c), 10, &names());
        check(&good).unwrap(); // end==frame_count is valid
        let mut c = good.clone();
        c.start = c.end;
        assert!(check(&c).is_err());
        c = good.clone();
        c.end = u32::MAX;
        assert!(check(&c).is_err());
        c = good.clone();
        c.id = "Bad-Name".into();
        assert!(check(&c).is_err());
        c = good.clone();
        c.style.color[1] = f64::NAN;
        assert!(check(&c).is_err());
        c = good.clone();
        c.intensity = f64::NEG_INFINITY;
        assert!(check(&c).is_err());
        c = good.clone();
        c.anchor = Anchor::World {
            at: [0., f64::INFINITY, 0.],
        };
        assert!(check(&c).is_err());
        c.anchor = Anchor::World { at: [0.; 3] };
        c.effect = sparks(2, 1, 2, Space::Attached);
        assert!(check(&c).is_err());
        c.effect = paint();
        assert!(check(&c).is_err());
        c = good.clone();
        c.effect = hit();
        c.start = 0;
        c.end = 13;
        assert!(configuration(&[c], 13, &names()).is_err());
        c = good.clone();
        c.effect = Effect::Impact {
            normal: [0.; 3],
            radius_m: 0.7,
            rays: 5,
        };
        assert!(check(&c).is_err());
        c = good.clone();
        c.effect = sparks(u32::MAX, 1, 4, Space::World);
        assert!(check(&c).is_err());
        c = good.clone();
        c.effect = Effect::Trail {
            history_frames: 8,
            step_frames: 0,
            radius_m: 0.04,
        };
        assert!(check(&c).is_err());
        c = good.clone();
        c.effect = Effect::Smoke {
            puffs: 4,
            life_frames: 30,
            radius_m: 0.3,
            drift_m_s: [f64::NAN; 3],
            density: 2.,
        };
        assert!(check(&c).is_err());
        assert!(
            configuration(std::slice::from_ref(&good), 10, &BTreeSet::new())
                .unwrap_err()
                .contains("E_VFX_PART")
        );
        assert!(configuration(&[good.clone(), good.clone()], 10, &names())
            .unwrap_err()
            .contains("duplicate"));
        assert!(sample(std::slice::from_ref(&good), 3, 24, |_, _| None).is_err());
        assert!(sample(std::slice::from_ref(&good), 3, 24, |_, _| Some(
            ObjectPose {
                position: [f64::NAN; 3],
                yaw_deg: 0.
            }
        ))
        .is_err());
        assert!(sample(std::slice::from_ref(&good), 3, 0, moving).is_err());
        assert!(sample(std::slice::from_ref(&good), MAX_FRAMES, 24, moving).is_err());
    }

    #[test]
    fn peak_budget_is_temporal_and_boundaries_are_half_open() {
        let mut a = cue("a", 0, 6, sparks(96, 1, 9, Space::World));
        let mut b = a.clone();
        b.id = "b".into();
        let mut c = b.clone();
        c.id = "c".into();
        c.start = 5;
        c.end = 10;
        assert!(
            configuration(&[a.clone(), b.clone(), c.clone()], 10, &names())
                .unwrap_err()
                .contains("frame 5")
        );
        c.start = 6;
        configuration(&[a.clone(), b.clone(), c.clone()], 10, &names()).unwrap();
        let (_, p) = sample(&[b.clone(), c, a.clone()], 6, 24, moving).unwrap();
        assert_eq!(p["active"].as_array().unwrap().len(), 1);
        assert_eq!(p["active"][0]["id"], "c");
        a.effect = fog(9);
        b.effect = fog(8);
        assert!(configuration(&[a, b], 10, &names())
            .unwrap_err()
            .contains("puffs"));
    }

    #[test]
    fn seeded_birth_expiry_and_no_primitives_outside_cue() {
        let c = cue("p", 2, 15, sparks(3, 5, 3, Space::World));
        for (n, life, index, birth) in [(2, 1, 0, 2), (4, 2, 0, 2), (5, 1, 1, 4), (7, 1, 2, 6)] {
            let p = report(&c, n);
            let w = &p["active"][0]["witness"];
            assert_eq!(p["primitive_count"], life);
            assert_eq!(w["first"]["index"], index);
            assert_eq!(w["first"]["birth_frame"], birth);
            assert_eq!(w["live_particles"], life);
        }
        assert_eq!(report(&c, 9)["primitive_count"], 0);
        for n in [1, 15, 16] {
            let p = report(&c, n);
            assert_eq!(p["active"], json!([]));
            assert_eq!(p["primitive_count"], 0);
        }
    }

    #[test]
    fn world_particles_detach_but_local_cloud_follows_translation_and_yaw() {
        let mut c = cue("p", 0, 15, sparks(1, 1, 15, Space::World));
        c.anchor = Anchor::Part {
            id: "orb".into(),
            offset: [0.33, 0.1, 0.05],
        };
        let orig = ObjectPose {
            position: [0.; 3],
            yaw_deg: 0.,
        };
        let motion = |_: &str, n: u32| {
            if n == 0 {
                Some(orig)
            } else {
                Some(ObjectPose {
                    position: [2., 0.4, -0.6],
                    yaw_deg: 75.,
                })
            }
        };
        let w = |c: &VfxCue, f, movable| {
            let (_, v) = if movable {
                sample(std::slice::from_ref(c), f, 24, motion)
            } else {
                sample(std::slice::from_ref(c), f, 24, still)
            }
            .unwrap();
            xyz(&v["active"][0]["witness"]["first"]["center_world_m"])
        };
        let static_cloud = w(&c, 7, false);
        near(w(&c, 7, true), static_cloud);
        c.effect = sparks(1, 1, 15, Space::Attached);
        near(
            w(&c, 7, true),
            point_at(motion("orb", 7).unwrap(), static_cloud),
        );
        // The y-axis acceleration is world gravity, in m/s², with no hidden frame integration.
        let dynamic = w(&c, 7, true);
        if let Effect::Particles { gravity_m_s2, .. } = &mut c.effect {
            *gravity_m_s2 = 0.;
        }
        let zero_g = w(&c, 7, true);
        near(
            sub(zero_g, dynamic),
            [0., 0.5 * 3.8 * (7_f64 / 24.).powi(2), 0.],
        );
    }

    #[test]
    fn smoke_releases_world_ellipsoids_with_editable_drift_radius_density_and_lifetime() {
        let mut c = cue("fog", 0, 38, fog(1));
        let phase = |c: &VfxCue, n| {
            let (fx, rep) = sample(std::slice::from_ref(c), n, 24, still).unwrap();
            match fx[0] {
                VfxPrimitive::Smoke {
                    center,
                    radii,
                    density,
                    seed,
                    phase,
                    ..
                } => (center, radii, density, seed, phase, rep),
                _ => panic!("expected native volume"),
            }
        };
        let p0 = phase(&c, 0);
        let p9 = phase(&c, 9);
        assert!(p9.1.iter().zip(p0.1).all(|(a, b)| *a > b));
        assert_eq!(p9.3, p0.3);
        assert!(p9.4 > p0.4);
        assert!(p9.2 > 0.);
        assert_ne!(p9.2, p0.2);
        let p14 = phase(&c, 14);
        assert_ne!(p14.3, p0.3);
        assert_eq!(p14.5["active"][0]["witness"]["first"]["birth_frame"], 14);
        let ref_pos = xyz(&p9.5["active"][0]["witness"]["first"]["center_world_m"]);
        let (fx, _) = sample(std::slice::from_ref(&c), 9, 24, |id, n| {
            if n == 0 {
                still(id, n)
            } else {
                moving(id, n)
            }
        })
        .unwrap();
        let VfxPrimitive::Smoke { center, .. } = fx[0] else {
            panic!("smoke expected")
        };
        assert_eq!(center, p9.0);
        if let Effect::Smoke { drift_m_s, .. } = &mut c.effect {
            *drift_m_s = [0.; 3];
        }
        let no_drift = phase(&c, 9);
        let p = xyz(&no_drift.5["active"][0]["witness"]["first"]["center_world_m"]);
        near(sub(ref_pos, p), mul([0.3, 0.6, -0.12], 9. / 24.));
    }

    #[test]
    fn trail_samples_real_historical_offsets_including_yaw_and_clips_cue_start() {
        let mut c = cue("tail", 2, 23, paint());
        c.anchor = Anchor::Part {
            id: "orb".into(),
            offset: [1., 0., 0.],
        };
        let rotation = |_: &str, f: u32| {
            Some(ObjectPose {
                position: [0., 1., 0.],
                yaw_deg: f64::from(f) * 15.,
            })
        };
        let (v, rep) = sample(std::slice::from_ref(&c), 9, 24, rotation).unwrap();
        let wit = &rep["active"][0]["witness"];
        assert_eq!(wit["oldest"]["frame"], 2);
        assert_eq!(wit["newest"]["frame"], 9);
        assert_eq!(wit["moving_segments"], 4);
        near(
            xyz(&wit["oldest"]["position_world_m"]),
            point_at(rotation("orb", 2).unwrap(), [1., 0., 0.]),
        );
        for (j, (older, newer)) in [(7, 9), (5, 7), (3, 5), (2, 3)].into_iter().enumerate() {
            let VfxPrimitive::Streak { a, b, .. } = v[j] else {
                panic!("expected trail segment")
            };
            assert_eq!(
                a,
                f32p(point_at(rotation("orb", older).unwrap(), [1., 0., 0.]))
            );
            assert_eq!(
                b,
                f32p(point_at(rotation("orb", newer).unwrap(), [1., 0., 0.]))
            );
        }
        let first = sample(std::slice::from_ref(&c), 2, 24, rotation).unwrap().0;
        let stationary = sample(std::slice::from_ref(&c), 9, 24, still).unwrap().0;
        assert!(first.is_empty());
        assert!(stationary.is_empty());
        c.seed += 1;
        let (look, next) = sample(std::slice::from_ref(&c), 9, 24, rotation).unwrap();
        assert_ne!(v, look, "seed changes trail styling, never its centerline");
        assert_eq!(wit, &next["active"][0]["witness"]);
    }

    #[test]
    fn localized_impact_plane_depth_and_frozen_part_contact() {
        let c = cue("pulse", 3, 10, hit());
        let calls = Cell::new(0);
        let only_contact = |id: &str, f: u32| {
            calls.set(calls.get() + 1);
            if f != 3 {
                None
            } else {
                moving(id, f)
            }
        };
        let (fx, rep) = sample(std::slice::from_ref(&c), 7, 24, only_contact).unwrap();
        assert_eq!(calls.get(), 1, "no chase/evaluation at the later pose");
        assert_eq!(fx.len(), 24 + 9 + 1);
        let row = &rep["active"][0];
        let center = xyz(&row["anchor_world_m"]);
        let norm = xyz(&row["witness"]["normal_world"]);
        let dot = |p: Point| {
            sub(p, center)
                .into_iter()
                .zip(norm)
                .map(|(a, b)| a * b)
                .sum::<f64>()
        };
        let convert = |p: [f32; 3]| p.map(f64::from);
        for prim in &fx[..RING_EDGES as usize] {
            let VfxPrimitive::Streak { a, b, .. } = *prim else {
                panic!("ring edge expected")
            };
            for p in [a, b] {
                assert!(dot(convert(p)).abs() < 1e-6);
                assert!(
                    (length(sub(convert(p), center))
                        - row["witness"]["ring_radius_m"].as_f64().unwrap())
                    .abs()
                        < 1e-6
                );
            }
        }
        let VfxPrimitive::Streak { a, b, .. } = fx[RING_EDGES as usize] else {
            panic!("ray expected")
        };
        assert!(dot(convert(a)).abs() < 1e-6);
        assert!(dot(convert(b)).abs() > 0.01);
        assert!(
            length(sub(convert(b), center)) < 1.2,
            "the burst is local, not a screen flash"
        );
        assert_eq!(row["witness"]["ray_count"], 9);
    }

    #[test]
    fn random_access_and_editor_reorder_preserve_payload_bytes_and_bounded_receipts() {
        let mut cues = vec![
            cue("mist", 3, 22, fog(4)),
            cue("trace", 1, 20, paint()),
            cue("burst", 4, 20, sparks(96, 3, 12, Space::World)),
            cue("hit", 5, 12, hit()),
        ];
        let probes = [19, 5, 0, 18, 6, 1, 9, 4, 8];
        let mut snapshots = BTreeMap::new();
        for f in 0..22 {
            snapshots.insert(f, sample(&cues, f, 24, moving).unwrap());
        }
        cues.reverse();
        for f in probes {
            let a = sample(&cues, f, 24, moving).unwrap();
            assert_eq!(a, snapshots[&f]);
            assert!(serde_json::to_vec(&a.1).unwrap().len() < 8 * 1024);
            for p in &a.0 {
                p.validate().unwrap();
            }
        }
    }

    #[test]
    fn canonical_edit_is_atomic_scoped_and_explicit_mute_is_inert() {
        let mut c = cue("impact", 5, 10, hit());
        let orig = c.clone();
        assert!(c
            .set_look(
                Some(Style {
                    color: [1.; 3],
                    scale: f64::NAN
                }),
                Some(2.),
                Some(9)
            )
            .is_err());
        assert_eq!(c, orig);
        assert!(c.set_look(None, None, None).is_err());
        let before = sample(std::slice::from_ref(&c), 7, 24, moving).unwrap();
        let mut look = c.style;
        look.scale = 1.7;
        look.color = [0.06, 0.6, 1.];
        c.set_look(Some(look), Some(2.1), Some(99)).unwrap();
        let after = sample(std::slice::from_ref(&c), 7, 24, moving).unwrap();
        assert_ne!(before.0, after.0);
        assert_eq!(orig.anchor, c.anchor);
        assert_eq!(orig.effect, c.effect);
        assert_eq!((orig.start, orig.end, &orig.id), (c.start, c.end, &c.id));
        for f in [0, 4, 10, 15] {
            assert_eq!(report(&orig, f), report(&c, f));
        }
        c.set_look(None, Some(0.), None).unwrap();
        let (muted, r) = sample(std::slice::from_ref(&c), 7, 24, moving).unwrap();
        assert!(muted.is_empty());
        assert_eq!(r["primitive_count"], 0);
        assert_eq!(
            r["active"][0]["id"], "impact",
            "a muted authored cue is still distinguishable from no cue"
        );
    }

    #[test]
    fn minimum_effect_widths_and_maximum_rates_survive_f32_renderer_contract() {
        let mut c = cue(
            "extreme",
            0,
            120,
            Effect::Particles {
                count: 12,
                emit_frames: 1,
                life_frames: 96,
                radius_m: 0.001,
                speed_m_s: 10.,
                spread_m: 1.,
                gravity_m_s2: 12.,
                space: Space::World,
            },
        );
        c.style.scale = 0.2;
        c.intensity = 8.;
        c.anchor = Anchor::World { at: [-32.; 3] };
        let mut smoke_c = cue(
            "fog",
            0,
            120,
            Effect::Smoke {
                puffs: 8,
                life_frames: 3,
                radius_m: 0.015,
                drift_m_s: [4.; 3],
                density: 16.,
            },
        );
        smoke_c.style.scale = 0.2;
        smoke_c.intensity = 8.;
        let mut trail_c = cue(
            "trail",
            0,
            120,
            Effect::Trail {
                history_frames: 64,
                step_frames: 2,
                radius_m: 0.002,
            },
        );
        trail_c.style.scale = 0.2;
        let mut imp = cue(
            "impact",
            0,
            12,
            Effect::Impact {
                normal: [0., 1., 0.],
                radius_m: 0.035,
                rays: 24,
            },
        );
        imp.style.scale = 0.2;
        let cues = [c, smoke_c, trail_c, imp];
        configuration(&cues, 120, &names()).unwrap();
        for frame in [0, 1, 2, 11, 60, 94, 95, 96] {
            let (out, _) = sample(&cues, frame, 12, moving).unwrap();
            for p in out {
                p.validate().unwrap();
            }
        }
    }
}
