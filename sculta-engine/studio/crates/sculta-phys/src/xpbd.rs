//! XPBD physics: particles, distance constraints, cloth and rigid spheres.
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

fn norm3(a: [f32; 3]) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn norm_sq3(a: [f32; 3]) -> f32 {
    a[0] * a[0] + a[1] * a[1] + a[2] * a[2]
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

fn dihedral_angle(pa: [f32; 3], pb: [f32; 3], pc: [f32; 3], pd: [f32; 3]) -> Option<f32> {
    let p2 = sub3(pb, pa);
    let p3 = sub3(pc, pa);
    let p4 = sub3(pd, pa);
    let n1_raw = cross3(p2, p3);
    let n2_raw = cross3(p2, p4);
    let l1_sq = norm_sq3(n1_raw);
    let l2_sq = norm_sq3(n2_raw);
    if !l1_sq.is_finite() || !l2_sq.is_finite() || l1_sq <= 1e-12 || l2_sq <= 1e-12 {
        return None;
    }
    let n1 = scale3(n1_raw, 1.0 / l1_sq.sqrt());
    let n2 = scale3(n2_raw, 1.0 / l2_sq.sqrt());
    let d = dot3(n1, n2).clamp(-1.0, 1.0);
    Some(d.acos())
}

/// An XPBD particle. `inv_mass == 0` pins it in place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    pub pos: [f32; 3],
    pub prev: [f32; 3],
    pub inv_mass: f32,
}

/// A distance constraint between two particle indices.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DistanceConstraint {
    pub a: usize,
    pub b: usize,
    pub rest: f32,
    pub compliance: f32,
}

/// A dihedral bending constraint across shared edge `(a, b)` with opposite vertices `c` and `d`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BendConstraint {
    pub a: usize,
    pub b: usize,
    pub c: usize,
    pub d: usize,
    pub rest_angle: f32,
    pub compliance: f32,
}

/// A capsule collider defined by segment `(a, b)` and `radius`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CapsuleCollider {
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub radius: f32,
}

/// Wind, aerodynamic drag, and velocity damping parameters for [`World::step_ext`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ForceParams {
    pub wind: [f32; 3],
    pub drag: f32,
    pub damping: f32,
}

impl Default for ForceParams {
    fn default() -> Self {
        Self {
            wind: [0.0; 3],
            drag: 0.0,
            damping: 0.01,
        }
    }
}

/// A small XPBD world: particles, distance constraints, gravity and an optional floor.
#[derive(Clone, Debug, PartialEq)]
pub struct World {
    pub particles: Vec<Particle>,
    pub distance: Vec<DistanceConstraint>,
    pub gravity: [f32; 3],
    pub ground_z: Option<f32>,
    pub substeps: u32,
    pub iterations: u32,
}

impl World {
    /// Advance the simulation by `dt` seconds using substepped XPBD.
    pub fn step(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let substeps = self.substeps.max(1);
        let iterations = self.iterations.max(1);
        let h = dt / substeps as f32;
        let h2 = h * h;
        let mut lambdas = vec![0.0f32; self.distance.len()];

        for _ in 0..substeps {
            // Velocity from positions, then gravity, then prediction.
            for p in &mut self.particles {
                if p.inv_mass > 0.0 {
                    let vel = sub3(p.pos, p.prev);
                    p.prev = p.pos;
                    p.pos = add3(p.pos, add3(vel, scale3(self.gravity, h2)));
                }
            }

            lambdas.fill(0.0);
            for _ in 0..iterations {
                for ci in 0..self.distance.len() {
                    let c = self.distance[ci];
                    let n = self.particles.len();
                    if c.a >= n || c.b >= n || c.a == c.b {
                        continue;
                    }
                    let pa = self.particles[c.a];
                    let pb = self.particles[c.b];
                    let wsum = pa.inv_mass + pb.inv_mass;
                    if wsum <= 0.0 {
                        continue;
                    }
                    let d = sub3(pa.pos, pb.pos);
                    let len = norm3(d);
                    if !len.is_finite() || len < 1e-9 {
                        continue;
                    }
                    let nx = d[0] / len;
                    let ny = d[1] / len;
                    let nz = d[2] / len;
                    let cval = len - c.rest;
                    let alpha = c.compliance / h2;
                    let denom = wsum + alpha;
                    if !denom.is_finite() || denom <= 0.0 {
                        continue;
                    }
                    let dl = (-cval - alpha * lambdas[ci]) / denom;
                    if !dl.is_finite() {
                        continue;
                    }
                    lambdas[ci] += dl;
                    let corr = [nx * dl, ny * dl, nz * dl];
                    self.particles[c.a].pos = add3(self.particles[c.a].pos, scale3(corr, pa.inv_mass));
                    self.particles[c.b].pos = sub3(self.particles[c.b].pos, scale3(corr, pb.inv_mass));
                }
            }

            if let Some(gz) = self.ground_z {
                for p in &mut self.particles {
                    if p.inv_mass > 0.0 && p.pos[2] < gz {
                        p.pos[2] = gz;
                        p.prev[2] = gz;
                    }
                }
            }
        }
    }

    /// Advance the simulation by `dt` seconds with dihedral bending constraints,
    /// wind/drag/damping forces, and capsule colliders.
    pub fn step_ext(
        &mut self,
        dt: f32,
        bends: &[BendConstraint],
        forces: &ForceParams,
        colliders: &[CapsuleCollider],
    ) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let substeps = self.substeps.max(1);
        let iterations = self.iterations.max(1);
        let h = dt / substeps as f32;
        let h2 = h * h;
        let damping = forces.damping.clamp(0.0, 1.0);
        let damp_factor = (1.0 - damping).powf(1.0 / substeps as f32);
        let drag = forces.drag.max(0.0);

        let mut dist_lambdas = vec![0.0f32; self.distance.len()];
        let mut bend_lambdas = vec![0.0f32; bends.len()];

        for _ in 0..substeps {
            // Predict positions with damping, gravity, and wind/drag acceleration.
            for p in &mut self.particles {
                if p.inv_mass > 0.0 {
                    let vel = scale3(sub3(p.pos, p.prev), 1.0 / h);
                    let vel = scale3(vel, damp_factor);
                    let mut accel = add3(self.gravity, scale3(sub3(forces.wind, vel), drag));
                    if !accel[0].is_finite() || !accel[1].is_finite() || !accel[2].is_finite() {
                        accel = self.gravity;
                    }
                    p.prev = p.pos;
                    p.pos = add3(p.pos, add3(scale3(vel, h), scale3(accel, h2)));
                }
            }

            dist_lambdas.fill(0.0);
            bend_lambdas.fill(0.0);
            for _ in 0..iterations {
                for ci in 0..self.distance.len() {
                    let c = self.distance[ci];
                    let n = self.particles.len();
                    if c.a >= n || c.b >= n || c.a == c.b {
                        continue;
                    }
                    let pa = self.particles[c.a];
                    let pb = self.particles[c.b];
                    let wsum = pa.inv_mass + pb.inv_mass;
                    if wsum <= 0.0 {
                        continue;
                    }
                    let d = sub3(pa.pos, pb.pos);
                    let len = norm3(d);
                    if !len.is_finite() || len < 1e-9 {
                        continue;
                    }
                    let nx = d[0] / len;
                    let ny = d[1] / len;
                    let nz = d[2] / len;
                    let cval = len - c.rest;
                    let alpha = c.compliance / h2;
                    let denom = wsum + alpha;
                    if !denom.is_finite() || denom <= 0.0 {
                        continue;
                    }
                    let dl = (-cval - alpha * dist_lambdas[ci]) / denom;
                    if !dl.is_finite() {
                        continue;
                    }
                    dist_lambdas[ci] += dl;
                    let corr = [nx * dl, ny * dl, nz * dl];
                    self.particles[c.a].pos =
                        add3(self.particles[c.a].pos, scale3(corr, pa.inv_mass));
                    self.particles[c.b].pos =
                        sub3(self.particles[c.b].pos, scale3(corr, pb.inv_mass));
                }

                for bi in 0..bends.len() {
                    solve_bend(&mut self.particles, bends[bi], h2, &mut bend_lambdas[bi]);
                }
            }

            apply_capsule_colliders(&mut self.particles, colliders);

            if let Some(gz) = self.ground_z {
                for p in &mut self.particles {
                    if p.inv_mass > 0.0 && p.pos[2] < gz {
                        p.pos[2] = gz;
                        p.prev[2] = gz;
                    }
                }
            }
        }
    }
}

fn solve_bend(particles: &mut [Particle], b: BendConstraint, h2: f32, lambda: &mut f32) {
    let n = particles.len();
    if b.a >= n || b.b >= n || b.c >= n || b.d >= n {
        return;
    }
    let pa = particles[b.a];
    let pb = particles[b.b];
    let pc = particles[b.c];
    let pd = particles[b.d];
    let (w1, w2, w3, w4) = (pa.inv_mass, pb.inv_mass, pc.inv_mass, pd.inv_mass);
    if w1 <= 0.0 && w2 <= 0.0 && w3 <= 0.0 && w4 <= 0.0 {
        return;
    }

    let p2 = sub3(pb.pos, pa.pos);
    let p3 = sub3(pc.pos, pa.pos);
    let p4 = sub3(pd.pos, pa.pos);

    let n1_raw = cross3(p2, p3);
    let n2_raw = cross3(p2, p4);
    let l1_sq = norm_sq3(n1_raw);
    let l2_sq = norm_sq3(n2_raw);
    if !l1_sq.is_finite() || !l2_sq.is_finite() || l1_sq <= 1e-12 || l2_sq <= 1e-12 {
        return;
    }
    let l1 = l1_sq.sqrt();
    let l2 = l2_sq.sqrt();
    let n1 = scale3(n1_raw, 1.0 / l1);
    let n2 = scale3(n2_raw, 1.0 / l2);

    let d = dot3(n1, n2).clamp(-0.999999, 0.999999);
    let q3 = scale3(add3(cross3(p2, n2), scale3(cross3(n1, p2), d)), 1.0 / l1);
    let q4 = scale3(add3(cross3(p2, n1), scale3(cross3(n2, p2), d)), 1.0 / l2);
    let q2_t1 = scale3(add3(cross3(p3, n2), scale3(cross3(n1, p3), d)), 1.0 / l1);
    let q2_t2 = scale3(add3(cross3(p4, n1), scale3(cross3(n2, p4), d)), 1.0 / l2);
    let q2 = scale3(add3(q2_t1, q2_t2), -1.0);
    let q1 = scale3(add3(q2, add3(q3, q4)), -1.0);

    let w_sum = w1 * norm_sq3(q1) + w2 * norm_sq3(q2) + w3 * norm_sq3(q3) + w4 * norm_sq3(q4);
    if !w_sum.is_finite() || w_sum <= 1e-12 {
        return;
    }

    let phi = d.acos();
    let c_val = phi - b.rest_angle;
    let s = (1.0 - d * d).max(1e-12).sqrt();
    let alpha_tilde = b.compliance / h2;
    let denom = w_sum / (s * s) + alpha_tilde;
    if !denom.is_finite() || denom <= 0.0 {
        return;
    }
    let delta_lambda = (-c_val - alpha_tilde * *lambda) / denom;
    if !delta_lambda.is_finite() {
        return;
    }
    *lambda += delta_lambda;
    // grad_C = +q / s since q = -grad(d) and d(acos(d))/dd = -1/s.
    let scale = delta_lambda / s;
    if !scale.is_finite() {
        return;
    }

    if w1 > 0.0 {
        particles[b.a].pos = add3(particles[b.a].pos, scale3(q1, w1 * scale));
    }
    if w2 > 0.0 {
        particles[b.b].pos = add3(particles[b.b].pos, scale3(q2, w2 * scale));
    }
    if w3 > 0.0 {
        particles[b.c].pos = add3(particles[b.c].pos, scale3(q3, w3 * scale));
    }
    if w4 > 0.0 {
        particles[b.d].pos = add3(particles[b.d].pos, scale3(q4, w4 * scale));
    }
}

fn apply_capsule_colliders(particles: &mut [Particle], colliders: &[CapsuleCollider]) {
    for p in particles.iter_mut() {
        if p.inv_mass <= 0.0 {
            continue;
        }
        for col in colliders {
            if !col.radius.is_finite() || col.radius <= 0.0 {
                continue;
            }
            let ab = sub3(col.b, col.a);
            let ab_len2 = dot3(ab, ab);
            let t = if ab_len2 > 1e-12 {
                (dot3(sub3(p.pos, col.a), ab) / ab_len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let closest = add3(col.a, scale3(ab, t));
            let diff = sub3(p.pos, closest);
            let dist2 = dot3(diff, diff);
            if dist2 < col.radius * col.radius {
                let n = if dist2 > 1e-12 {
                    scale3(diff, 1.0 / dist2.sqrt())
                } else {
                    [0.0, 0.0, 1.0]
                };
                let p_old = p.pos;
                let vel = sub3(p_old, p.prev);
                let vn = dot3(vel, n);
                let vel_tangent = if vn < 0.0 {
                    sub3(vel, scale3(n, vn))
                } else {
                    vel
                };
                p.pos = add3(closest, scale3(n, col.radius));
                p.prev = sub3(p.pos, scale3(vel_tangent, 0.85));
            }
        }
    }
}

/// Build deterministic dihedral bending constraints for every edge shared by two triangles.
pub fn build_cloth_bends(
    particles: &[Particle],
    indices: &[u32],
    compliance: f32,
) -> Vec<BendConstraint> {
    let n = particles.len();
    let mut edges: std::collections::BTreeMap<(usize, usize), usize> =
        std::collections::BTreeMap::new();
    let mut bends = Vec::new();

    for tri in indices.chunks_exact(3) {
        let i0 = tri[0] as usize;
        let i1 = tri[1] as usize;
        let i2 = tri[2] as usize;
        if i0 >= n || i1 >= n || i2 >= n || i0 == i1 || i1 == i2 || i0 == i2 {
            continue;
        }
        for &(u, v, opp) in &[(i0, i1, i2), (i1, i2, i0), (i2, i0, i1)] {
            let key = if u < v { (u, v) } else { (v, u) };
            if let Some(c) = edges.remove(&key) {
                let (a, b) = key;
                let d = opp;
                if c != d && c != a && c != b && d != a && d != b {
                    if let Some(rest_angle) = dihedral_angle(
                        particles[a].pos,
                        particles[b].pos,
                        particles[c].pos,
                        particles[d].pos,
                    ) {
                        bends.push(BendConstraint {
                            a,
                            b,
                            c,
                            d,
                            rest_angle,
                            compliance,
                        });
                    }
                }
            } else {
                edges.insert(key, opp);
            }
        }
    }

    bends
}

/// A `nx * ny` cloth sheet in the XY plane. Structural and shear constraints,
/// unit mass, top row (`y == ny - 1`) pinned.
pub fn cloth_grid(nx: usize, ny: usize, spacing: f32, origin: [f32; 3]) -> World {
    let nx = nx.max(2);
    let ny = ny.max(2);
    let spacing = if spacing.is_finite() && spacing > 0.0 {
        spacing
    } else {
        0.1
    };
    let mut particles = Vec::with_capacity(nx * ny);
    for y in 0..ny {
        for x in 0..nx {
            let pos = [
                origin[0] + x as f32 * spacing,
                origin[1] + y as f32 * spacing,
                origin[2],
            ];
            let pinned = y == ny - 1;
            particles.push(Particle {
                pos,
                prev: pos,
                inv_mass: if pinned { 0.0 } else { 1.0 },
            });
        }
    }

    let idx = |x: usize, y: usize| y * nx + x;
    let diag = spacing * std::f32::consts::SQRT_2;
    let mut distance = Vec::new();
    for y in 0..ny {
        for x in 0..nx {
            if x + 1 < nx {
                distance.push(DistanceConstraint {
                    a: idx(x, y),
                    b: idx(x + 1, y),
                    rest: spacing,
                    compliance: 0.0,
                });
            }
            if y + 1 < ny {
                distance.push(DistanceConstraint {
                    a: idx(x, y),
                    b: idx(x, y + 1),
                    rest: spacing,
                    compliance: 0.0,
                });
            }
            if x + 1 < nx && y + 1 < ny {
                distance.push(DistanceConstraint {
                    a: idx(x, y),
                    b: idx(x + 1, y + 1),
                    rest: diag,
                    compliance: 0.0,
                });
                distance.push(DistanceConstraint {
                    a: idx(x + 1, y),
                    b: idx(x, y + 1),
                    rest: diag,
                    compliance: 0.0,
                });
            }
        }
    }

    World {
        particles,
        distance,
        gravity: [0.0, 0.0, -9.81],
        ground_z: None,
        substeps: 10,
        iterations: 8,
    }
}

/// A rigid sphere for cheap sphere-vs-ground and sphere-vs-sphere collisions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RigidSphere {
    pub pos: [f32; 3],
    pub vel: [f32; 3],
    pub radius: f32,
}

/// Semi-implicit Euler spheres with ground and pairwise push-apart impulses.
pub fn step_spheres(
    spheres: &mut [RigidSphere],
    gravity: [f32; 3],
    ground_z: f32,
    restitution: f32,
    dt: f32,
) {
    if !dt.is_finite() || dt <= 0.0 {
        return;
    }
    let e = restitution.clamp(0.0, 1.0);

    for s in spheres.iter_mut() {
        for k in 0..3 {
            s.vel[k] += gravity[k] * dt;
            s.pos[k] += s.vel[k] * dt;
        }
    }

    for s in spheres.iter_mut() {
        let floor = ground_z + s.radius;
        if s.pos[2] < floor {
            s.pos[2] = floor;
            if s.vel[2] < 0.0 {
                s.vel[2] = -s.vel[2] * e;
            }
        }
    }

    let n = spheres.len();
    for i in 0..n {
        let (left, right) = spheres.split_at_mut(i + 1);
        let a = &mut left[i];
        for b in right.iter_mut() {
            let d = sub3(b.pos, a.pos);
            let dist = norm3(d);
            let min = a.radius + b.radius;
            if dist >= min {
                continue;
            }
            let (nx, ny, nz) = if dist < 1e-6 {
                (1.0f32, 0.0f32, 0.0f32)
            } else {
                (d[0] / dist, d[1] / dist, d[2] / dist)
            };
            let overlap = min - dist;
            a.pos = [
                a.pos[0] - nx * overlap * 0.5,
                a.pos[1] - ny * overlap * 0.5,
                a.pos[2] - nz * overlap * 0.5,
            ];
            b.pos = [
                b.pos[0] + nx * overlap * 0.5,
                b.pos[1] + ny * overlap * 0.5,
                b.pos[2] + nz * overlap * 0.5,
            ];
            let rv = sub3(b.vel, a.vel);
            let vn = rv[0] * nx + rv[1] * ny + rv[2] * nz;
            if vn < 0.0 {
                let j = -(1.0 + e) * vn * 0.5;
                a.vel = [a.vel[0] - nx * j, a.vel[1] - ny * j, a.vel[2] - nz * j];
                b.vel = [b.vel[0] + nx * j, b.vel[1] + ny * j, b.vel[2] + nz * j];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn particle(pos: [f32; 3], inv_mass: f32) -> Particle {
        Particle {
            pos,
            prev: pos,
            inv_mass,
        }
    }

    fn single_world(p: Particle, substeps: u32, iterations: u32) -> World {
        World {
            particles: vec![p],
            distance: Vec::new(),
            gravity: [0.0, 0.0, -9.81],
            ground_z: None,
            substeps,
            iterations,
        }
    }

    #[test]
    fn free_particle_falls_correctly() {
        let mut w = single_world(particle([0.0, 0.0, 10.0], 1.0), 240, 1);
        w.step(1.0);
        let drop = 10.0 - w.particles[0].pos[2];
        let expected = 0.5 * 9.81;
        assert!(
            (drop - expected).abs() <= expected * 0.02,
            "drop = {drop}, expected {expected}"
        );
    }

    #[test]
    fn pendulum_keeps_distance() {
        let mut w = World {
            particles: vec![
                particle([0.0, 0.0, 0.0], 0.0),
                particle([1.0, 0.0, 0.0], 1.0),
            ],
            distance: vec![DistanceConstraint {
                a: 0,
                b: 1,
                rest: 1.0,
                compliance: 0.0,
            }],
            gravity: [0.0, 0.0, -9.81],
            ground_z: None,
            substeps: 4,
            iterations: 16,
        };
        for _ in 0..480 {
            w.step(1.0 / 240.0);
            let d = norm3(sub3(w.particles[0].pos, w.particles[1].pos));
            assert!((d - 1.0).abs() < 0.01, "distance drifted to {d}");
        }
        assert_eq!(w.particles[0].pos, [0.0, 0.0, 0.0], "anchor moved");
    }

    #[test]
    fn cloth_stays_finite_and_above_ground() {
        let mut w = cloth_grid(10, 10, 0.1, [0.0, 0.0, 5.0]);
        w.ground_z = Some(4.5);
        for _ in 0..120 {
            w.step(1.0 / 60.0);
        }
        let mut lowest = f32::MAX;
        for p in &w.particles {
            assert!(p.pos.iter().all(|v| v.is_finite()), "non-finite cloth");
            lowest = lowest.min(p.pos[2]);
        }
        assert!(lowest >= 4.5 - 1e-3, "lowest cloth particle at {lowest}");
        for x in 0..10 {
            let top = w.particles[9 * 10 + x];
            assert_eq!(top.inv_mass, 0.0);
            assert!((top.pos[2] - 5.0).abs() < 1e-4);
        }
    }

    #[test]
    fn step_is_deterministic() {
        let mut a = cloth_grid(6, 6, 0.2, [0.0, 0.0, 2.0]);
        a.ground_z = Some(1.0);
        let mut b = a.clone();
        for _ in 0..60 {
            a.step(1.0 / 60.0);
            b.step(1.0 / 60.0);
        }
        assert_eq!(a, b);
    }

    #[test]
    fn sphere_bounces_and_stays_above_ground() {
        let mut s = vec![RigidSphere {
            pos: [0.0, 0.0, 5.0],
            vel: [0.0; 3],
            radius: 0.5,
        }];
        let mut contacted = false;
        let mut peak = 0.0f32;
        for _ in 0..2400 {
            step_spheres(&mut s, [0.0, 0.0, -9.81], 0.0, 0.5, 1.0 / 240.0);
            assert!(s[0].pos[2] >= 0.5 - 1e-4, "sphere sank to {}", s[0].pos[2]);
            if s[0].pos[2] <= 0.5 + 1e-3 {
                contacted = true;
            }
            if contacted {
                peak = peak.max(s[0].pos[2]);
            }
        }
        assert!(contacted, "sphere never reached the ground");
        let bounce = peak - 0.5;
        assert!(
            (0.5..2.0).contains(&bounce),
            "bounce height {bounce} outside 0.5..2.0"
        );
    }

    #[test]
    fn overlapping_spheres_separate() {
        let mut s = vec![
            RigidSphere {
                pos: [0.0, 0.0, 0.0],
                vel: [0.0; 3],
                radius: 1.0,
            },
            RigidSphere {
                pos: [0.5, 0.0, 0.0],
                vel: [0.0; 3],
                radius: 1.0,
            },
        ];
        step_spheres(&mut s, [0.0, 0.0, 0.0], -10.0, 0.0, 1.0 / 60.0);
        let d = norm3(sub3(s[0].pos, s[1].pos));
        assert!(d >= 2.0 - 1e-4, "spheres still overlap, d = {d}");
    }

    #[test]
    fn bend_constraint_resists_fold() {
        let initial_z = 3.0f32.sqrt() * 0.5;
        let mut w = World {
            particles: vec![
                particle([0.0, 0.0, 0.0], 0.0),
                particle([1.0, 0.0, 0.0], 0.0),
                particle([0.0, 1.0, 0.0], 0.0),
                particle([0.0, -0.5, initial_z], 1.0),
            ],
            distance: Vec::new(),
            gravity: [0.0; 3],
            ground_z: None,
            substeps: 8,
            iterations: 8,
        };
        let bends = vec![BendConstraint {
            a: 0,
            b: 1,
            c: 2,
            d: 3,
            rest_angle: std::f32::consts::PI,
            compliance: 0.0,
        }];
        let forces = ForceParams::default();
        for _ in 0..10 {
            w.step_ext(1.0 / 60.0, &bends, &forces, &[]);
        }
        let d_pos = w.particles[3].pos;
        assert!(d_pos.iter().all(|v| v.is_finite()), "non-finite vertex: {d_pos:?}");
        assert!(
            d_pos[2].abs() < initial_z * 0.25,
            "bend did not relax toward flat: initial_z={initial_z}, final_z={}",
            d_pos[2]
        );
    }

    #[test]
    fn wind_pushes_unpinned_cloth() {
        let mut w = cloth_grid(4, 4, 0.2, [0.0, 0.0, 1.0]);
        w.gravity = [0.0; 3];
        let before: Vec<[f32; 3]> = w.particles.iter().map(|p| p.pos).collect();
        let forces = ForceParams {
            wind: [0.0, 0.0, -5.0],
            drag: 1.5,
            damping: 0.01,
        };
        for _ in 0..30 {
            w.step_ext(1.0 / 60.0, &[], &forces, &[]);
        }
        for (i, p) in w.particles.iter().enumerate() {
            assert!(p.pos.iter().all(|v| v.is_finite()), "non-finite particle {i}");
            if p.inv_mass == 0.0 {
                assert_eq!(p.pos, before[i], "pinned particle {i} moved");
            } else {
                assert!(
                    p.pos[2] < before[i][2] - 0.01,
                    "unpinned particle {i} did not move in -Z: {} -> {}",
                    before[i][2],
                    p.pos[2]
                );
            }
        }
    }

    #[test]
    fn capsule_collider_pushes_particles_out() {
        let radius = 0.5f32;
        let col = CapsuleCollider {
            a: [-1.0, 0.0, 0.0],
            b: [1.0, 0.0, 0.0],
            radius,
        };
        let mut w = World {
            particles: vec![
                particle([0.0, 0.0, 0.1], 1.0),
                particle([0.2, 0.0, 1.0], 1.0),
            ],
            distance: Vec::new(),
            gravity: [0.0, 0.0, -9.81],
            ground_z: None,
            substeps: 4,
            iterations: 4,
        };
        let forces = ForceParams::default();
        for _ in 0..60 {
            w.step_ext(1.0 / 60.0, &[], &forces, &[col]);
        }
        for (i, p) in w.particles.iter().enumerate() {
            assert!(p.pos.iter().all(|v| v.is_finite()), "non-finite pos {i}");
            assert!(p.prev.iter().all(|v| v.is_finite()), "non-finite prev {i}");
            let ab = sub3(col.b, col.a);
            let t = (dot3(sub3(p.pos, col.a), ab) / dot3(ab, ab)).clamp(0.0, 1.0);
            let closest = add3(col.a, scale3(ab, t));
            let dist = norm3(sub3(p.pos, closest));
            assert!(
                dist >= radius - 1e-4,
                "particle {i} inside capsule: dist={dist}, radius={radius}"
            );
        }
    }

    #[test]
    fn build_cloth_bends_finds_shared_edges() {
        let particles = vec![
            particle([0.0, 0.0, 0.0], 1.0),
            particle([1.0, 0.0, 0.0], 1.0),
            particle([0.5, 1.0, 0.0], 1.0),
            particle([0.5, -1.0, 0.0], 1.0),
        ];
        let indices = [0, 1, 2, 1, 0, 3];
        let bends = build_cloth_bends(&particles, &indices, 0.001);
        assert_eq!(bends.len(), 1, "expected 1 shared edge bend, got {}", bends.len());
        assert!(
            (bends[0].rest_angle - std::f32::consts::PI).abs() < 1e-4,
            "expected flat rest_angle ~ PI, got {}",
            bends[0].rest_angle
        );
    }
}
