use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const TICK_HZ: u32 = 120;
pub(super) const FPS: u32 = 24;
pub(super) type V = [f32; 3];
pub(super) type Q = [f32; 4];
pub(super) const IDENTITY: Q = [0., 0., 0., 1.];
pub(super) const ZERO: V = [0.; 3];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Plan {
    pub version: u32,
    pub id: String,
    pub revision: u32,
    pub world: World,
    pub look: Look,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct World {
    pub ticks: u32,
    pub gravity_mps2: V,
    pub bodies: Vec<Body>,
    pub actions: Vec<Action>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Look {
    pub eye_m: V,
    pub target_m: V,
    pub fov_deg: f32,
    pub workshop: bool,
    pub fx: bool,
    pub colors: BTreeMap<String, V>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Mode {
    Fixed,
    Dynamic,
    Kinematic,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Body {
    pub id: String,
    pub mode: Mode,
    pub position_m: V,
    pub rotation_xyzw: Q,
    pub velocity_mps: V,
    pub mass_kg: f32,
    pub friction: f32,
    pub restitution: f32,
    pub lock_rotation: bool,
    pub ccd: bool,
    pub colliders: Vec<Collider>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Collider {
    pub id: String,
    pub offset_m: V,
    pub rotation_xyzw: Q,
    pub shape: Shape,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Shape {
    Box { half_m: V },
    Ball { radius_m: f32 },
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Action {
    Force {
        id: String,
        body: String,
        start_tick: u32,
        end_tick: u32,
        force_n: V,
    },
    Move {
        id: String,
        body: String,
        start_tick: u32,
        end_tick: u32,
        to_m: V,
    },
    Remove {
        id: String,
        body: String,
        tick: u32,
    },
}
impl Action {
    pub fn id(&self) -> &str {
        match self {
            Self::Force { id, .. } | Self::Move { id, .. } | Self::Remove { id, .. } => id,
        }
    }
    pub fn body(&self) -> &str {
        match self {
            Self::Force { body, .. } | Self::Move { body, .. } | Self::Remove { body, .. } => body,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Frame {
    pub tick: u32,
    pub bodies: Vec<Sample>,
    pub contacts: Vec<Contact>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Sample {
    pub id: String,
    pub enabled: bool,
    pub position_m: V,
    pub rotation_xyzw: Q,
    pub velocity_mps: V,
    pub angular_velocity_radps: V,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Contact {
    pub body_a: String,
    pub body_b: String,
    pub shape_a: String,
    pub shape_b: String,
    pub point_m: V,
    pub normal_a_to_b: V,
    pub impulse_ns: f32,
    pub penetration_m: f32,
}
pub(super) fn norm(v: V) -> f32 {
    v[0].hypot(v[1]).hypot(v[2])
}
pub(super) fn plus(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] + b[i])
}
pub(super) fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub(super) fn rotate(q: Q, v: V) -> V {
    let u = [q[0], q[1], q[2]];
    let w = cross(u, v).map(|x| x * 2.);
    let t = cross(u, w);
    std::array::from_fn(|i| v[i] + q[3] * w[i] + t[i])
}
fn within(x: f32, lo: f32, hi: f32) -> bool {
    x.is_finite() && (lo..=hi).contains(&x)
}
fn vector(v: V, lo: f32, hi: f32) -> bool {
    v.into_iter().all(|x| within(x, lo, hi))
}
fn unit(q: Q) -> bool {
    q.into_iter().all(|x| within(x, -1., 1.))
        && (q.into_iter().map(|x| x * x).sum::<f32>() - 1.).abs() <= 0.0001
}
fn id(x: &str) -> bool {
    !x.is_empty()
        && x.len() <= 40
        && x.as_bytes()[0].is_ascii_lowercase()
        && x.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
fn err(x: impl std::fmt::Display) -> String {
    format!("E_PHYSICS_INPUT: {x}")
}

pub(super) fn validate(p: &Plan) -> Result<(), String> {
    let w = &p.world;
    if p.version != 1 || !id(&p.id) || p.revision == u32::MAX {
        return Err(err(
            "expected schema 1, lower-case take id and usable revision",
        ));
    }
    if !(5..=1440).contains(&w.ticks)
        || w.ticks % 5 != 0
        || !vector(w.gravity_mps2, -30., 30.)
        || norm(w.gravity_mps2) > 30.
    {
        return Err(err("world uses 120 Hz; ticks must be multiples of five, 5..=1440, gravity finite and <=30 m/s^2"));
    }
    if !(1..=64).contains(&w.bodies.len())
        || w.bodies.iter().map(|b| b.colliders.len()).sum::<usize>() > 96
        || w.actions.len() > 64
    {
        return Err(err(
            "limits: 1..64 bodies, <=96 total compound colliders, <=64 actions",
        ));
    }
    let mut bodies = BTreeMap::new();
    for b in &w.bodies {
        if !id(&b.id) || bodies.insert(b.id.as_str(), b).is_some() {
            return Err(err(format!("invalid or duplicate body {}", b.id)));
        }
        let mode_ok = if b.mode == Mode::Dynamic {
            within(b.mass_kg, 0.025, 50.) && norm(b.velocity_mps) <= 18.
        } else {
            b.mass_kg == 0. && b.velocity_mps == ZERO && !b.ccd && !b.lock_rotation
        };
        if !mode_ok
            || !vector(b.position_m, -15., 15.)
            || !unit(b.rotation_xyzw)
            || !within(b.friction, 0., 1.)
            || !within(b.restitution, 0., 0.9)
            || !(1..=8).contains(&b.colliders.len())
        {
            return Err(err(format!(
                "invalid finite SI body, material, ownership or collider count: {}",
                b.id
            )));
        }
        let mut shapes = BTreeSet::new();
        for c in &b.colliders {
            let size = match c.shape {
                Shape::Box { half_m } => vector(half_m, 0.003, 8.),
                Shape::Ball { radius_m } => within(radius_m, 0.012, 4.),
            };
            if !id(&c.id)
                || !shapes.insert(c.id.as_str())
                || !vector(c.offset_m, -6., 6.)
                || !unit(c.rotation_xyzw)
                || !size
            {
                return Err(err(format!(
                    "invalid shape or local transform: {}:{}",
                    b.id, c.id
                )));
            }
        }
    }
    let mut action_ids = BTreeSet::new();
    let mut drives = BTreeSet::new();
    let mut removals = BTreeSet::new();
    let mut forces: BTreeMap<&str, f32> = BTreeMap::new();
    for a in &w.actions {
        if !id(a.id()) || !action_ids.insert(a.id()) {
            return Err(err(format!("invalid/duplicate action {}", a.id())));
        }
        let b = bodies
            .get(a.body())
            .ok_or_else(|| err(format!("unknown action body {}", a.body())))?;
        let good = match *a {
            Action::Force {
                start_tick,
                end_tick,
                force_n,
                ..
            } => {
                let limit = forces.entry(a.body()).or_insert(0.);
                *limit += norm(force_n);
                b.mode == Mode::Dynamic
                    && start_tick < end_tick
                    && end_tick <= w.ticks
                    && vector(force_n, -350., 350.)
                    && *limit / b.mass_kg <= 120.
                    && *limit <= 350.
            }
            Action::Move {
                start_tick,
                end_tick,
                to_m,
                ..
            } => {
                let path = std::array::from_fn(|i| to_m[i] - b.position_m[i]);
                b.mode == Mode::Kinematic
                    && drives.insert(a.body())
                    && start_tick < end_tick
                    && end_tick <= w.ticks
                    && vector(to_m, -15., 15.)
                    && norm(path) * TICK_HZ as f32 / ((end_tick - start_tick) as f32) <= 4.
            }
            Action::Remove { tick, .. } => {
                b.mode == Mode::Fixed && removals.insert(a.body()) && tick < w.ticks
            }
        };
        if !good {
            return Err(err(format!(
                "unsupported transform ownership, action window or bounded input: {}",
                a.id()
            )));
        }
    }
    let l = &p.look;
    if !vector(l.eye_m, -40., 40.)
        || !vector(l.target_m, -30., 30.)
        || !within(l.fov_deg, 18., 79.)
        || (l.eye_m[0] - l.target_m[0]).hypot(l.eye_m[2] - l.target_m[2]) < 0.25
        || l.colors
            .iter()
            .any(|(name, v)| !bodies.contains_key(name.as_str()) || !vector(*v, 0., 1.))
    {
        return Err(err(
            "invalid presentation: camera vectors, projection or known body sRGB colors",
        ));
    }
    Ok(())
}
