//! Pinned optional Rapier adapter; scope is rigid primitive/compound props.
use super::model::*;
use rapier3d::na::{Isometry3, Quaternion, Translation3, UnitQuaternion, Vector3};
use rapier3d::prelude::{
    BroadPhaseMultiSap, CCDSolver, CoefficientCombineRule, ColliderBuilder, ColliderSet,
    ImpulseJointSet, IntegrationParameters, IslandManager, MultibodyJointSet, NarrowPhase,
    PhysicsPipeline, RigidBody, RigidBodyBuilder, RigidBodySet,
};
use std::collections::HashMap;

fn vec(v: V) -> Vector3<f32> {
    Vector3::new(v[0], v[1], v[2])
}
fn array(v: &Vector3<f32>) -> V {
    [v.x, v.y, v.z]
}
fn qarr(q: &UnitQuaternion<f32>) -> Q {
    [q.i, q.j, q.k, q.w]
}
fn pose(p: V, q: Q) -> Isometry3<f32> {
    Isometry3::from_parts(
        Translation3::from(vec(p)),
        UnitQuaternion::new_normalize(Quaternion::new(q[3], q[0], q[1], q[2])),
    )
}
fn volume(s: Shape) -> f32 {
    match s {
        Shape::Box { half_m: h } => 8. * h[0] * h[1] * h[2],
        Shape::Ball { radius_m: r } => 4. / 3. * std::f32::consts::PI * r * r * r,
    }
}
fn sample(b: &Body, rb: Option<&RigidBody>) -> Sample {
    match rb {
        Some(r) => Sample {
            id: b.id.clone(),
            enabled: true,
            position_m: array(r.translation()),
            rotation_xyzw: qarr(r.rotation()),
            velocity_mps: array(r.linvel()),
            angular_velocity_radps: array(r.angvel()),
        },
        None => Sample {
            id: b.id.clone(),
            enabled: false,
            position_m: b.position_m,
            rotation_xyzw: b.rotation_xyzw,
            velocity_mps: ZERO,
            angular_velocity_radps: ZERO,
        },
    }
}

pub(super) fn simulate(w: &World) -> Result<Vec<Frame>, String> {
    let mut pipeline = PhysicsPipeline::new();
    let mut islands = IslandManager::new();
    let mut broad = BroadPhaseMultiSap::new();
    let mut narrow = NarrowPhase::new();
    let mut rbs = RigidBodySet::new();
    let mut cs = ColliderSet::new();
    let mut ij = ImpulseJointSet::new();
    let mut mj = MultibodyJointSet::new();
    let mut ccd = CCDSolver::new();
    let mut params = IntegrationParameters::default();
    params.dt = 1. / TICK_HZ as f32;
    params.max_ccd_substeps = 4;
    let mut index = HashMap::new();
    let mut cnames = HashMap::new();
    let mut handles = Vec::new();
    for (bi, b) in w.bodies.iter().enumerate() {
        let mut rb = match b.mode {
            Mode::Fixed => RigidBodyBuilder::fixed(),
            Mode::Dynamic => RigidBodyBuilder::dynamic(),
            Mode::Kinematic => RigidBodyBuilder::kinematic_position_based(),
        }
        .position(pose(b.position_m, b.rotation_xyzw))
        .linvel(vec(b.velocity_mps))
        .can_sleep(false)
        .ccd_enabled(b.ccd);
        if b.lock_rotation {
            rb = rb.lock_rotations();
        }
        let h = rbs.insert(rb.build());
        handles.push(h);
        index.insert(b.id.as_str(), bi);
        let total = b.colliders.iter().map(|c| volume(c.shape)).sum::<f32>();
        for c in &b.colliders {
            let cb = match c.shape {
                Shape::Box { half_m: h } => ColliderBuilder::cuboid(h[0], h[1], h[2]),
                Shape::Ball { radius_m: r } => ColliderBuilder::ball(r),
            }
            .position(pose(c.offset_m, c.rotation_xyzw))
            .friction(b.friction)
            .restitution(b.restitution)
            .friction_combine_rule(CoefficientCombineRule::Average)
            .restitution_combine_rule(CoefficientCombineRule::Average);
            let cb = if b.mode == Mode::Dynamic {
                cb.mass(b.mass_kg * volume(c.shape) / total)
            } else {
                cb
            };
            let ch = cs.insert_with_parent(cb.build(), h, &mut rbs);
            cnames.insert(ch, (b.id.as_str(), c.id.as_str()));
        }
    }
    let initial = |rbs: &RigidBodySet| {
        w.bodies
            .iter()
            .zip(&handles)
            .map(|(b, h)| sample(b, rbs.get(*h)))
            .collect()
    };
    let mut out = vec![Frame {
        tick: 0,
        bodies: initial(&rbs),
        contacts: Vec::new(),
    }];
    for t in 0..w.ticks {
        for (b, h) in w.bodies.iter().zip(&handles) {
            if b.mode == Mode::Dynamic {
                if let Some(rb) = rbs.get_mut(*h) {
                    rb.reset_forces(false);
                }
            }
        }
        for a in &w.actions {
            let i = *index
                .get(a.body())
                .ok_or("E_PHYSICS_SOLVER: body index missing")?;
            let h = handles[i];
            let b = &w.bodies[i];
            match *a {
                Action::Force {
                    start_tick,
                    end_tick,
                    force_n,
                    ..
                } if start_tick <= t && t < end_tick => {
                    rbs.get_mut(h)
                        .ok_or("E_PHYSICS_SOLVER: force with absent body")?
                        .add_force(vec(force_n), true);
                }
                Action::Move {
                    start_tick,
                    end_tick,
                    to_m,
                    ..
                } if start_tick <= t && t < end_tick => {
                    let u = (t + 1 - start_tick) as f32 / (end_tick - start_tick) as f32;
                    let p =
                        std::array::from_fn(|i| b.position_m[i] + (to_m[i] - b.position_m[i]) * u);
                    rbs.get_mut(h)
                        .ok_or("E_PHYSICS_SOLVER: drive with absent body")?
                        .set_next_kinematic_position(pose(p, b.rotation_xyzw));
                }
                Action::Remove { tick, .. } if tick == t => {
                    if rbs
                        .remove(h, &mut islands, &mut cs, &mut ij, &mut mj, true)
                        .is_none()
                    {
                        return Err("E_PHYSICS_SOLVER: remove with absent body".into());
                    }
                }
                _ => {}
            }
        }
        pipeline.step(
            &vec(w.gravity_mps2),
            &params,
            &mut islands,
            &mut broad,
            &mut narrow,
            &mut rbs,
            &mut cs,
            &mut ij,
            &mut mj,
            &mut ccd,
            None,
            &(),
            &(),
        );
        let bodies: Vec<Sample> = initial(&rbs);
        if bodies.iter().any(|s| {
            s.position_m
                .iter()
                .chain(s.rotation_xyzw.iter())
                .chain(s.velocity_mps.iter())
                .chain(s.angular_velocity_radps.iter())
                .any(|x| !x.is_finite() || x.abs() > 1e4)
        }) {
            return Err(format!(
                "E_PHYSICS_SOLVER: world exceeded stable finite budget at tick {}",
                t + 1
            ));
        }
        let mut contacts = Vec::new();
        for pair in narrow.contact_pairs() {
            if !pair.has_any_active_contact {
                continue;
            }
            let Some(&(a, sa)) = cnames.get(&pair.collider1) else {
                continue;
            };
            let Some(&(b, sb)) = cnames.get(&pair.collider2) else {
                continue;
            };
            let (Some(c1), Some(c2)) = (cs.get(pair.collider1), cs.get(pair.collider2)) else {
                continue;
            };
            for m in &pair.manifolds {
                // Observed end-of-step contact manifold. CCD may have touched and separated within the step.
                for c in &m.points {
                    if c.data.impulse <= 1e-7 {
                        continue;
                    }
                    let p = (c1.position() * c.local_p1).coords;
                    let q = (c2.position() * c.local_p2).coords;
                    let n = m.data.normal;
                    let (aa, ss, bb, tt, n) = if (a, sa) <= (b, sb) {
                        (a, sa, b, sb, n)
                    } else {
                        (b, sb, a, sa, -n)
                    };
                    let cp = Contact {
                        body_a: aa.into(),
                        shape_a: ss.into(),
                        body_b: bb.into(),
                        shape_b: tt.into(),
                        point_m: array(&((p + q) * 0.5)),
                        normal_a_to_b: array(&n),
                        impulse_ns: c.data.impulse,
                        penetration_m: (-c.dist).max(0.),
                    };
                    if !cp
                        .point_m
                        .iter()
                        .chain(cp.normal_a_to_b.iter())
                        .chain([&cp.impulse_ns, &cp.penetration_m])
                        .all(|v| v.is_finite())
                    {
                        return Err("E_PHYSICS_SOLVER: nonfinite contact witness".into());
                    }
                    contacts.push(cp);
                }
            }
        }
        if contacts.len() > 512 {
            return Err(format!(
                "E_PHYSICS_SOLVER: contact witness cap at tick {}",
                t + 1
            ));
        }
        contacts.sort_by(|a, b| {
            (&a.body_a, &a.shape_a, &a.body_b, &a.shape_b)
                .cmp(&(&b.body_a, &b.shape_a, &b.body_b, &b.shape_b))
                .then_with(|| a.point_m[0].total_cmp(&b.point_m[0]))
                .then_with(|| a.point_m[1].total_cmp(&b.point_m[1]))
                .then_with(|| a.point_m[2].total_cmp(&b.point_m[2]))
                .then_with(|| a.impulse_ns.total_cmp(&b.impulse_ns))
        });
        out.push(Frame {
            tick: t + 1,
            bodies,
            contacts,
        });
    }
    Ok(out)
}
