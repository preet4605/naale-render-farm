//! Rigid-body dynamics with Fixed, Hinge and Slider joints.
//!
//! Pure Rust, zero dependencies, deterministic. Z is up.

fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale3(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm3(a: [f32; 3]) -> f32 {
    dot3(a, a).sqrt()
}

fn normalize3(a: [f32; 3]) -> Option<[f32; 3]> {
    let n = norm3(a);
    if !n.is_finite() || n < 1e-9 {
        return None;
    }
    Some([a[0] / n, a[1] / n, a[2] / n])
}

fn quat_normalize(q: [f32; 4]) -> [f32; 4] {
    let n2 = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3];
    if !n2.is_finite() || n2 < 1e-18 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let inv = 1.0 / n2.sqrt();
    [q[0] * inv, q[1] * inv, q[2] * inv, q[3] * inv]
}

fn quat_conj(q: [f32; 4]) -> [f32; 4] {
    [-q[0], -q[1], -q[2], q[3]]
}

fn quat_mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

fn quat_rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let qv = [q[0], q[1], q[2]];
    let t = scale3(cross3(qv, v), 2.0);
    add3(v, add3(scale3(t, q[3]), cross3(qv, t)))
}

fn quat_integrate(q: [f32; 4], omega: [f32; 3], dt: f32) -> [f32; 4] {
    let dq = quat_mul([omega[0], omega[1], omega[2], 0.0], q);
    let half_dt = 0.5 * dt;
    quat_normalize([
        q[0] + half_dt * dq[0],
        q[1] + half_dt * dq[1],
        q[2] + half_dt * dq[2],
        q[3] + half_dt * dq[3],
    ])
}

fn quat_to_ang_vel(prev: [f32; 4], curr: [f32; 4], dt: f32) -> [f32; 3] {
    let dq = quat_mul(curr, quat_conj(prev));
    let sign = if dq[3] < 0.0 { -1.0 } else { 1.0 };
    let scale = (2.0 * sign) / dt;
    [dq[0] * scale, dq[1] * scale, dq[2] * scale]
}

/// Local inverse inertia diagonal `[1/Ix, 1/Iy, 1/Iz]` for a box with half-extents `half`
/// and inverse mass `inv_mass` (`mass = 1 / inv_mass`).
fn box_inv_inertia_local(half: [f32; 3], inv_mass: f32) -> [f32; 3] {
    if !inv_mass.is_finite() || inv_mass <= 0.0 {
        return [0.0; 3];
    }
    let hx = half[0].abs().max(1e-4);
    let hy = half[1].abs().max(1e-4);
    let hz = half[2].abs().max(1e-4);
    // I_x = (1/3) * m * (hy^2 + hz^2)  =>  1 / I_x = (3 * inv_mass) / (hy^2 + hz^2)
    let k = 3.0 * inv_mass;
    [
        k / (hy * hy + hz * hz),
        k / (hx * hx + hz * hz),
        k / (hx * hx + hy * hy),
    ]
}

fn apply_world_inv_inertia(rot: [f32; 4], inv_inertia_local: [f32; 3], v: [f32; 3]) -> [f32; 3] {
    let local = quat_rotate(quat_conj(rot), v);
    let scaled = [
        local[0] * inv_inertia_local[0],
        local[1] * inv_inertia_local[1],
        local[2] * inv_inertia_local[2],
    ];
    quat_rotate(rot, scaled)
}

/// A rigid box body. `inv_mass == 0` makes the body static.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rigid {
    pub pos: [f32; 3],
    /// Quaternion in `[x, y, z, w]` order.
    pub rot: [f32; 4],
    pub vel: [f32; 3],
    pub ang_vel: [f32; 3],
    pub inv_mass: f32,
    /// Box half-extents `[hx, hy, hz]`.
    pub half: [f32; 3],
}

/// A constraint between two body indices `a` and `b`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Joint {
    Fixed {
        a: usize,
        b: usize,
        anchor_a: [f32; 3],
        anchor_b: [f32; 3],
    },
    Hinge {
        a: usize,
        b: usize,
        anchor_a: [f32; 3],
        anchor_b: [f32; 3],
        axis: [f32; 3],
    },
    Slider {
        a: usize,
        b: usize,
        axis: [f32; 3],
    },
}

/// A rigid-body simulation world with joints, gravity and an optional ground plane.
#[derive(Clone, Debug, PartialEq)]
pub struct RigidWorld {
    pub bodies: Vec<Rigid>,
    pub joints: Vec<Joint>,
    pub gravity: [f32; 3],
    pub ground_z: Option<f32>,
    pub iterations: u32,
}

fn solve_anchor_pair(bodies: &mut [Rigid], a: usize, b: usize, anchor_a: [f32; 3], anchor_b: [f32; 3]) {
    let n = bodies.len();
    if a >= n || b >= n || a == b {
        return;
    }
    let ba = bodies[a];
    let bb = bodies[b];
    if ba.inv_mass <= 0.0 && bb.inv_mass <= 0.0 {
        return;
    }

    let r_a = quat_rotate(ba.rot, anchor_a);
    let r_b = quat_rotate(bb.rot, anchor_b);
    let p_a = add3(ba.pos, r_a);
    let p_b = add3(bb.pos, r_b);
    let d = sub3(p_b, p_a);
    let dist = norm3(d);
    if !dist.is_finite() || dist < 1e-9 {
        return;
    }
    let dir = scale3(d, 1.0 / dist);

    let inv_ia = box_inv_inertia_local(ba.half, ba.inv_mass);
    let inv_ib = box_inv_inertia_local(bb.half, bb.inv_mass);

    let r_a_x_n = cross3(r_a, dir);
    let r_b_x_n = cross3(r_b, dir);
    let w_a = if ba.inv_mass > 0.0 {
        ba.inv_mass + dot3(r_a_x_n, apply_world_inv_inertia(ba.rot, inv_ia, r_a_x_n))
    } else {
        0.0
    };
    let w_b = if bb.inv_mass > 0.0 {
        bb.inv_mass + dot3(r_b_x_n, apply_world_inv_inertia(bb.rot, inv_ib, r_b_x_n))
    } else {
        0.0
    };

    let w_sum = w_a + w_b;
    if !w_sum.is_finite() || w_sum <= 1e-12 {
        return;
    }

    let impulse = scale3(d, 1.0 / w_sum);

    if ba.inv_mass > 0.0 {
        bodies[a].pos = add3(ba.pos, scale3(impulse, ba.inv_mass));
        let dtheta = apply_world_inv_inertia(ba.rot, inv_ia, cross3(r_a, impulse));
        bodies[a].rot = quat_integrate(ba.rot, dtheta, 1.0);
    }
    if bb.inv_mass > 0.0 {
        bodies[b].pos = sub3(bb.pos, scale3(impulse, bb.inv_mass));
        let dtheta = apply_world_inv_inertia(bb.rot, inv_ib, cross3(r_b, scale3(impulse, -1.0)));
        bodies[b].rot = quat_integrate(bb.rot, dtheta, 1.0);
    }
}

fn remove_perp_velocity(
    va: [f32; 3],
    vb: [f32; 3],
    wa: f32,
    wb: f32,
    axis: [f32; 3],
) -> ([f32; 3], [f32; 3]) {
    let wsum = wa + wb;
    if !wsum.is_finite() || wsum <= 0.0 {
        return (va, vb);
    }
    let Some(axis_n) = normalize3(axis) else {
        return (va, vb);
    };
    let v_rel = sub3(vb, va);
    let v_par = scale3(axis_n, dot3(v_rel, axis_n));
    let v_perp = sub3(v_rel, v_par);
    let new_va = add3(va, scale3(v_perp, wa / wsum));
    let new_vb = sub3(vb, scale3(v_perp, wb / wsum));
    (new_va, new_vb)
}

impl RigidWorld {
    /// Advance the rigid-body simulation by `dt` seconds.
    pub fn step(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }

        let n = self.bodies.len();
        let mut prev_pos = Vec::with_capacity(n);
        let mut prev_rot = Vec::with_capacity(n);

        for b in &mut self.bodies {
            b.rot = quat_normalize(b.rot);
            prev_pos.push(b.pos);
            prev_rot.push(b.rot);

            if b.inv_mass > 0.0 {
                b.vel = add3(b.vel, scale3(self.gravity, dt));
                b.pos = add3(b.pos, scale3(b.vel, dt));
                b.rot = quat_integrate(b.rot, b.ang_vel, dt);
            }
        }

        let iterations = self.iterations.max(1);
        for _ in 0..iterations {
            for ji in 0..self.joints.len() {
                match self.joints[ji] {
                    Joint::Fixed {
                        a,
                        b,
                        anchor_a,
                        anchor_b,
                    }
                    | Joint::Hinge {
                        a,
                        b,
                        anchor_a,
                        anchor_b,
                        ..
                    } => {
                        solve_anchor_pair(&mut self.bodies, a, b, anchor_a, anchor_b);
                    }
                    Joint::Slider { .. } => {}
                }
            }
        }

        if let Some(gz) = self.ground_z {
            for b in &mut self.bodies {
                if b.inv_mass > 0.0 {
                    let min_z = gz + b.half[2].abs();
                    if b.pos[2] < min_z {
                        b.pos[2] = min_z;
                    }
                }
            }
        }

        if !self.joints.is_empty() {
            for (i, b) in self.bodies.iter_mut().enumerate() {
                if b.inv_mass > 0.0 {
                    b.vel = scale3(sub3(b.pos, prev_pos[i]), 1.0 / dt);
                    b.ang_vel = quat_to_ang_vel(prev_rot[i], b.rot, dt);
                }
            }
        }

        if let Some(gz) = self.ground_z {
            for b in &mut self.bodies {
                if b.inv_mass > 0.0 {
                    let min_z = gz + b.half[2].abs();
                    if b.pos[2] <= min_z + 1e-6 && b.vel[2] < 0.0 {
                        b.vel[2] = 0.0;
                    }
                }
            }
        }

        for ji in 0..self.joints.len() {
            match self.joints[ji] {
                Joint::Hinge { a, b, axis, .. } => {
                    if a >= n || b >= n || a == b {
                        continue;
                    }
                    let world_axis = quat_rotate(self.bodies[a].rot, axis);
                    let (va, vb) = remove_perp_velocity(
                        self.bodies[a].ang_vel,
                        self.bodies[b].ang_vel,
                        self.bodies[a].inv_mass,
                        self.bodies[b].inv_mass,
                        world_axis,
                    );
                    if self.bodies[a].inv_mass > 0.0 {
                        self.bodies[a].ang_vel = va;
                    }
                    if self.bodies[b].inv_mass > 0.0 {
                        self.bodies[b].ang_vel = vb;
                    }
                }
                Joint::Slider { a, b, axis } => {
                    if a >= n || b >= n || a == b {
                        continue;
                    }
                    let world_axis = quat_rotate(self.bodies[a].rot, axis);
                    let (va, vb) = remove_perp_velocity(
                        self.bodies[a].vel,
                        self.bodies[b].vel,
                        self.bodies[a].inv_mass,
                        self.bodies[b].inv_mass,
                        world_axis,
                    );
                    if self.bodies[a].inv_mass > 0.0 {
                        self.bodies[a].vel = va;
                    }
                    if self.bodies[b].inv_mass > 0.0 {
                        self.bodies[b].vel = vb;
                    }
                }
                Joint::Fixed { .. } => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn box_body(pos: [f32; 3], inv_mass: f32, half: [f32; 3]) -> Rigid {
        Rigid {
            pos,
            rot: [0.0, 0.0, 0.0, 1.0],
            vel: [0.0; 3],
            ang_vel: [0.0; 3],
            inv_mass,
            half,
        }
    }

    #[test]
    fn free_box_falls_and_stays_above_ground() {
        let mut w = RigidWorld {
            bodies: vec![box_body([0.0, 0.0, 10.0], 1.0, [0.5, 0.5, 0.5])],
            joints: Vec::new(),
            gravity: [0.0, 0.0, -9.81],
            ground_z: Some(0.0),
            iterations: 8,
        };
        for _ in 0..240 {
            w.step(1.0 / 240.0);
        }
        let drop = 10.0 - w.bodies[0].pos[2];
        let expected = 0.5 * 9.81;
        assert!(
            (drop - expected).abs() <= expected * 0.02,
            "drop = {drop}, expected {expected}"
        );

        // Continue falling until it hits ground_z = 0.0 (min center z = 0.5).
        for _ in 0..480 {
            w.step(1.0 / 240.0);
            assert!(
                w.bodies[0].pos[2] >= 0.5 - 1e-5,
                "box sank to {}",
                w.bodies[0].pos[2]
            );
        }
    }

    #[test]
    fn fixed_joint_keeps_anchors_together() {
        let mut w = RigidWorld {
            bodies: vec![
                box_body([0.0, 0.0, 5.0], 0.0, [0.2, 0.2, 0.2]),
                box_body([1.0, 0.0, 5.0], 1.0, [0.3, 0.2, 0.2]),
            ],
            joints: vec![Joint::Fixed {
                a: 0,
                b: 1,
                anchor_a: [0.2, 0.0, 0.0],
                anchor_b: [-0.8, 0.0, 0.0],
            }],
            gravity: [0.0, 0.0, -9.81],
            ground_z: None,
            iterations: 16,
        };
        for _ in 0..480 {
            w.step(1.0 / 240.0);
        }
        let pa = add3(w.bodies[0].pos, quat_rotate(w.bodies[0].rot, [0.2, 0.0, 0.0]));
        let pb = add3(w.bodies[1].pos, quat_rotate(w.bodies[1].rot, [-0.8, 0.0, 0.0]));
        let err = norm3(sub3(pa, pb));
        assert!(err < 1e-2, "anchor error = {err}");
    }

    #[test]
    fn hinge_pendulum_swings_and_keeps_distance() {
        let mut w = RigidWorld {
            bodies: vec![
                box_body([0.0, 0.0, 5.0], 0.0, [0.1, 0.1, 0.1]),
                box_body([1.0, 0.0, 5.0], 1.0, [0.2, 0.2, 0.2]),
            ],
            joints: vec![Joint::Hinge {
                a: 0,
                b: 1,
                anchor_a: [0.0, 0.0, 0.0],
                anchor_b: [-1.0, 0.0, 0.0],
                axis: [0.0, 1.0, 0.0],
            }],
            gravity: [0.0, 0.0, -9.81],
            ground_z: None,
            iterations: 16,
        };
        let mut min_x = w.bodies[1].pos[0];
        for _ in 0..480 {
            w.step(1.0 / 240.0);
            let d = norm3(sub3(w.bodies[1].pos, w.bodies[0].pos));
            assert!(
                (d - 1.0).abs() <= 0.03,
                "pendulum distance drifted to {d}"
            );
            min_x = min_x.min(w.bodies[1].pos[0]);
        }
        assert!(min_x < 0.5, "pendulum did not swing, min_x = {min_x}");
    }

    #[test]
    fn step_is_deterministic_and_non_positive_dt_noop() {
        let mut w1 = RigidWorld {
            bodies: vec![
                box_body([0.0, 0.0, 5.0], 0.0, [0.1, 0.1, 0.1]),
                box_body([1.0, 0.0, 5.0], 1.0, [0.2, 0.2, 0.2]),
            ],
            joints: vec![Joint::Hinge {
                a: 0,
                b: 1,
                anchor_a: [0.0, 0.0, 0.0],
                anchor_b: [-1.0, 0.0, 0.0],
                axis: [0.0, 1.0, 0.0],
            }],
            gravity: [0.0, 0.0, -9.81],
            ground_z: Some(0.0),
            iterations: 12,
        };
        let before = w1.clone();
        w1.step(0.0);
        w1.step(-0.01);
        assert_eq!(w1, before);

        let mut w2 = w1.clone();
        for _ in 0..120 {
            w1.step(1.0 / 120.0);
            w2.step(1.0 / 120.0);
        }
        assert_eq!(w1, w2);
    }

    #[test]
    fn chain_of_three_hinged_bodies_stays_finite() {
        let mut w = RigidWorld {
            bodies: vec![
                box_body([0.0, 0.0, 5.0], 0.0, [0.1, 0.1, 0.1]),
                box_body([1.0, 0.0, 5.0], 1.0, [0.2, 0.2, 0.2]),
                box_body([2.0, 0.0, 5.0], 1.0, [0.2, 0.2, 0.2]),
                box_body([3.0, 0.0, 5.0], 1.0, [0.2, 0.2, 0.2]),
            ],
            joints: vec![
                Joint::Hinge {
                    a: 0,
                    b: 1,
                    anchor_a: [0.0, 0.0, 0.0],
                    anchor_b: [-1.0, 0.0, 0.0],
                    axis: [0.0, 1.0, 0.0],
                },
                Joint::Hinge {
                    a: 1,
                    b: 2,
                    anchor_a: [0.0, 0.0, 0.0],
                    anchor_b: [-1.0, 0.0, 0.0],
                    axis: [0.0, 1.0, 0.0],
                },
                Joint::Hinge {
                    a: 2,
                    b: 3,
                    anchor_a: [0.0, 0.0, 0.0],
                    anchor_b: [-1.0, 0.0, 0.0],
                    axis: [0.0, 1.0, 0.0],
                },
            ],
            gravity: [0.0, 0.0, -9.81],
            ground_z: Some(0.0),
            iterations: 16,
        };

        for _ in 0..1000 {
            w.step(1.0 / 240.0);
        }

        for b in &w.bodies {
            assert!(b.pos.iter().all(|v| v.is_finite()));
            assert!(b.rot.iter().all(|v| v.is_finite()));
            assert!(b.vel.iter().all(|v| v.is_finite()));
            assert!(b.ang_vel.iter().all(|v| v.is_finite()));
        }
    }
}
