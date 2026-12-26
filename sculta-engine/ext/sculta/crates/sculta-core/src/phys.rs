//! Physics simulation baking to scene keyframe animation (`SceneAnim`).

use std::collections::BTreeSet;

use sculta_phys::bake::{bake_spheres, simplify_track};
use sculta_phys::joints::{Joint, Rigid, RigidWorld};
use sculta_phys::xpbd::{
    build_cloth_bends, CapsuleCollider, DistanceConstraint, ForceParams, Particle, RigidSphere,
    World,
};

use crate::anim::AnimProp;
use crate::math::Vec3;
use crate::scene::Scene;

fn validate_sim_window(seconds: f64, fps: f64) -> Result<(), String> {
    if !seconds.is_finite() || !(0.1..=30.0).contains(&seconds) {
        return Err("seconds must be a finite number in 0.1..=30".to_owned());
    }
    if !fps.is_finite() || !(1.0..=120.0).contains(&fps) {
        return Err("fps must be a finite number in 1..=120".to_owned());
    }
    Ok(())
}

/// Simulate one or more named parts as spheres with ground & sphere-sphere collisions,
/// simplifying each track and writing `Pos` displacement keys into `scene.anim`.
pub fn bake_spheres_to_anim(
    scene: &mut Scene,
    nodes: &[String],
    seconds: f64,
    fps: f64,
    ground_z: f64,
    restitution: f64,
    gravity_mps2: f64,
) -> Result<(), String> {
    if nodes.is_empty() || nodes.len() > 64 {
        return Err("nodes must contain 1..=64 part names".to_owned());
    }
    validate_sim_window(seconds, fps)?;
    if !ground_z.is_finite() {
        return Err("ground must be a finite number".to_owned());
    }
    if !restitution.is_finite() || !(0.0..=1.0).contains(&restitution) {
        return Err("restitution must be a finite number in 0..=1".to_owned());
    }
    if !gravity_mps2.is_finite() || gravity_mps2 > 0.0 {
        return Err("gravity must be a finite number <= 0".to_owned());
    }

    let mut spheres = Vec::with_capacity(nodes.len());
    let mut start_centers = Vec::with_capacity(nodes.len());
    let mut radii = Vec::with_capacity(nodes.len());

    for name in nodes {
        let part = scene
            .get_part(name)
            .map_err(|_| format!("unknown part '{name}'"))?;
        let bb = part.aabb();
        if !bb.is_valid() {
            return Err(format!("part '{name}' has empty geometry"));
        }
        let size = bb.size();
        let radius = 0.5 * size.x.max(size.y).max(size.z);
        let center = (bb.min + bb.max) * 0.5;
        spheres.push(RigidSphere {
            pos: [center.x as f32, center.y as f32, center.z as f32],
            vel: [0.0; 3],
            radius: radius as f32,
        });
        start_centers.push(center);
        radii.push(radius);
    }

    let mpu = scene.unit.meters_per_unit();
    let gravity_scene = (gravity_mps2 / mpu) as f32;
    let tracks = bake_spheres(
        &mut spheres,
        [0.0, 0.0, gravity_scene],
        ground_z as f32,
        restitution as f32,
        fps as f32,
        seconds as f32,
    );

    scene.anim.fps = fps as f32;
    for ((node, track), (start, radius)) in nodes
        .iter()
        .zip(tracks.iter())
        .zip(start_centers.iter().zip(radii.iter()))
    {
        let tol = (1e-3 * radius) as f32;
        let simplified = simplify_track(track, tol);
        for (&t, &pos) in simplified.times.iter().zip(&simplified.positions) {
            let disp = [
                pos[0] as f64 - start.x,
                pos[1] as f64 - start.y,
                pos[2] as f64 - start.z,
            ];
            scene.anim.set_key(node, AnimProp::Pos, t, disp, "linear");
        }
    }

    Ok(())
}

/// Simulate a named part hanging from `pivot` (in scene units) on a Y-axis hinge joint,
/// recording per-frame `Pos` displacement and `Rot` (Euler degrees about Y) keys into `scene.anim`.
///
/// Note: Because node rotation is applied about the node origin, the node's part should be
/// centred at its pivot-relative position for exact visual alignment around the pivot.
pub fn bake_pendulum_to_anim(
    scene: &mut Scene,
    node: &str,
    pivot: [f64; 3],
    seconds: f64,
    fps: f64,
    swing_deg: f64,
) -> Result<(), String> {
    if pivot.iter().any(|v| !v.is_finite()) {
        return Err("pivot components must be finite".to_owned());
    }
    validate_sim_window(seconds, fps)?;
    if !swing_deg.is_finite() || !(0.0..=170.0).contains(&swing_deg) {
        return Err("swing must be a finite number in 0..=170".to_owned());
    }

    let part = scene
        .get_part(node)
        .map_err(|_| format!("unknown part '{node}'"))?;
    let bb = part.aabb();
    if !bb.is_valid() {
        return Err(format!("part '{node}' has empty geometry"));
    }
    let size = bb.size();
    let half = [
        (0.5 * size.x).max(1e-4) as f32,
        (0.5 * size.y).max(1e-4) as f32,
        (0.5 * size.z).max(1e-4) as f32,
    ];
    let rest_center = (bb.min + bb.max) * 0.5;
    let pivot_v = Vec3::new(pivot[0], pivot[1], pivot[2]);
    let rel = rest_center - pivot_v;

    let theta0 = swing_deg.to_radians() as f32;
    let (s, c) = (0.5 * theta0).sin_cos();
    let q0 = [0.0, s, 0.0, c];
    let (sin_t, cos_t) = theta0.sin_cos();
    let rx = rel.x as f32;
    let ry = rel.y as f32;
    let rz = rel.z as f32;
    let start_pos = [
        pivot[0] as f32 + rx * cos_t + rz * sin_t,
        pivot[1] as f32 + ry,
        pivot[2] as f32 - rx * sin_t + rz * cos_t,
    ];

    let pivot_body = Rigid {
        pos: [pivot[0] as f32, pivot[1] as f32, pivot[2] as f32],
        rot: [0.0, 0.0, 0.0, 1.0],
        vel: [0.0; 3],
        ang_vel: [0.0; 3],
        inv_mass: 0.0,
        half: [0.05, 0.05, 0.05],
    };
    let pend_body = Rigid {
        pos: start_pos,
        rot: q0,
        vel: [0.0; 3],
        ang_vel: [0.0; 3],
        inv_mass: 1.0,
        half,
    };
    let joint = Joint::Hinge {
        a: 0,
        b: 1,
        anchor_a: [0.0, 0.0, 0.0],
        anchor_b: [-rx, -ry, -rz],
        axis: [0.0, 1.0, 0.0],
    };

    let mpu = scene.unit.meters_per_unit();
    let mut world = RigidWorld {
        bodies: vec![pivot_body, pend_body],
        joints: vec![joint],
        gravity: [0.0, 0.0, (-9.81 / mpu) as f32],
        ground_z: None,
        iterations: 8,
    };

    let frames = ((seconds * fps).round()).clamp(1.0, 10_000.0) as usize;
    let dt = (1.0 / fps) as f32;
    scene.anim.fps = fps as f32;

    for frame in 0..frames {
        let t = frame as f32 * dt;
        let b = &world.bodies[1];
        let disp = [
            b.pos[0] as f64 - rest_center.x,
            b.pos[1] as f64 - rest_center.y,
            b.pos[2] as f64 - rest_center.z,
        ];
        let (qy, qw) = if b.rot[3] < 0.0 {
            (-b.rot[1] as f64, -b.rot[3] as f64)
        } else {
            (b.rot[1] as f64, b.rot[3] as f64)
        };
        let angle_deg = (2.0 * qy.atan2(qw)).to_degrees();
        scene.anim.set_key(node, AnimProp::Pos, t, disp, "linear");
        scene
            .anim
            .set_key(node, AnimProp::Rot, t, [0.0, angle_deg, 0.0], "linear");

        if frame + 1 < frames {
            world.step(dt);
        }
    }

    Ok(())
}

/// Options for XPBD cloth / hair simulation baked into `scene.vertex_cache`.
#[derive(Debug, Clone)]
pub struct SimClothOpts {
    pub fps: f32,
    pub seconds: f32,
    /// Pin vertices within `pin_top_eps` of mesh `max_z` when `pin_indices` is empty.
    pub pin_top_eps: f64,
    /// Explicit vertex indices to pin; overrides `pin_top_eps` when non-empty.
    pub pin_indices: Vec<usize>,
    pub stretch_compliance: f32,
    pub bend_compliance: f32,
    pub gravity: [f32; 3],
    pub wind: [f32; 3],
    pub drag: f32,
    pub damping: f32,
    pub ground_z: Option<f32>,
    pub substeps: u32,
    pub iterations: u32,
    pub collide_rig: bool,
    pub bone_radius: f32,
    pub extra_colliders: Vec<CapsuleCollider>,
}

impl Default for SimClothOpts {
    fn default() -> Self {
        Self {
            fps: 24.0,
            seconds: 2.0,
            pin_top_eps: 0.02,
            pin_indices: Vec::new(),
            stretch_compliance: 0.0,
            bend_compliance: 0.01,
            gravity: [0.0, 0.0, -9.81],
            wind: [0.0, 0.0, 0.0],
            drag: 0.5,
            damping: 0.02,
            ground_z: Some(0.0),
            substeps: 8,
            iterations: 6,
            collide_rig: true,
            bone_radius: 0.08,
            extra_colliders: Vec::new(),
        }
    }
}

/// Simulate `part` as XPBD cloth with dihedral bending, wind/drag/damping, and optional
/// per-frame bone-capsule colliders from `scene.rig`/`scene.anim`, baking per-frame vertex
/// positions into `scene.vertex_cache`. Returns the number of cached frames.
pub fn sim_cloth(
    scene: &mut crate::Scene,
    part: &str,
    opts: &SimClothOpts,
) -> Result<usize, String> {
    let mesh = scene
        .get_part(part)
        .map_err(|e| format!("sim_cloth: {e}"))?
        .clone();
    let vcount = mesh.verts.len();
    if !(2..=50_000).contains(&vcount) {
        return Err(format!(
            "sim_cloth: vertex count {vcount} out of supported range 2..=50000"
        ));
    }
    if !opts.fps.is_finite() || !(1.0..=240.0).contains(&opts.fps) {
        return Err("sim_cloth: fps must be a finite number in 1..=240".to_owned());
    }
    if !opts.seconds.is_finite() || !(0.01..=30.0).contains(&opts.seconds) {
        return Err("sim_cloth: seconds must be a finite number in 0.01..=30".to_owned());
    }

    let pinned: BTreeSet<usize> = if !opts.pin_indices.is_empty() {
        opts.pin_indices
            .iter()
            .copied()
            .filter(|&i| i < vcount)
            .collect()
    } else {
        let max_z = mesh
            .verts
            .iter()
            .map(|v| v.z)
            .fold(f64::NEG_INFINITY, f64::max);
        let threshold = max_z - opts.pin_top_eps;
        mesh.verts
            .iter()
            .enumerate()
            .filter(|(_, v)| v.z >= threshold)
            .map(|(i, _)| i)
            .collect()
    };

    let particles: Vec<Particle> = mesh
        .verts
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let pos = [v.x as f32, v.y as f32, v.z as f32];
            Particle {
                pos,
                prev: pos,
                inv_mass: if pinned.contains(&i) { 0.0 } else { 1.0 },
            }
        })
        .collect();

    let mut edge_set: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut indices: Vec<u32> = Vec::new();
    for face in &mesh.faces {
        let k = face.verts.len();
        if k >= 2 {
            for i in 0..k {
                let u = face.verts[i];
                let v = face.verts[(i + 1) % k];
                if u < vcount && v < vcount && u != v {
                    edge_set.insert(if u < v { (u, v) } else { (v, u) });
                }
            }
        }
        if k == 4 {
            for &(u, v) in &[
                (face.verts[0], face.verts[2]),
                (face.verts[1], face.verts[3]),
            ] {
                if u < vcount && v < vcount && u != v {
                    edge_set.insert(if u < v { (u, v) } else { (v, u) });
                }
            }
        }
        if k >= 3 {
            let v0 = face.verts[0];
            if v0 < vcount {
                for i in 1..(k - 1) {
                    let v1 = face.verts[i];
                    let v2 = face.verts[i + 1];
                    if v1 < vcount && v2 < vcount && v0 != v1 && v1 != v2 && v0 != v2 {
                        indices.push(v0 as u32);
                        indices.push(v1 as u32);
                        indices.push(v2 as u32);
                    }
                }
            }
        }
    }

    let mut distance: Vec<DistanceConstraint> = Vec::with_capacity(edge_set.len());
    for (a, b) in edge_set {
        let pa = particles[a].pos;
        let pb = particles[b].pos;
        let dx = pa[0] - pb[0];
        let dy = pa[1] - pb[1];
        let dz = pa[2] - pb[2];
        let rest = (dx * dx + dy * dy + dz * dz).sqrt();
        if rest.is_finite() && rest > 1e-9 {
            distance.push(DistanceConstraint {
                a,
                b,
                rest,
                compliance: opts.stretch_compliance,
            });
        }
    }

    let bends = build_cloth_bends(&particles, &indices, opts.bend_compliance);
    let mut world = World {
        particles,
        distance,
        gravity: opts.gravity,
        ground_z: opts.ground_z,
        substeps: opts.substeps.max(1),
        iterations: opts.iterations.max(1),
    };
    let forces = ForceParams {
        wind: opts.wind,
        drag: opts.drag,
        damping: opts.damping,
    };

    let num_frames = ((opts.seconds * opts.fps).round() as usize).clamp(1, 2000) + 1;
    let dt = 1.0 / opts.fps;
    let mut frames: Vec<Vec<[f32; 3]>> = Vec::with_capacity(num_frames);
    frames.push(world.particles.iter().map(|p| p.pos).collect());

    for fi in 1..num_frames {
        let t = (fi as f64) * (dt as f64);
        let mut colliders = opts.extra_colliders.clone();
        if opts.collide_rig && !scene.rig.bones.is_empty() {
            for (_, h, tail) in crate::rig::bone_world_segments_at(&scene.rig, &scene.anim, t)? {
                colliders.push(CapsuleCollider {
                    a: [h[0] as f32, h[1] as f32, h[2] as f32],
                    b: [tail[0] as f32, tail[1] as f32, tail[2] as f32],
                    radius: opts.bone_radius,
                });
            }
        }
        world.step_ext(dt, &bends, &forces, &colliders);
        frames.push(world.particles.iter().map(|p| p.pos).collect());
    }

    scene.vertex_cache.set_track(part, opts.fps, 0.0, frames);
    Ok(num_frames)
}

/// Simulate hair cards on `part` using [`sim_cloth`]. When `opts.pin_indices` is empty,
/// detects root vertices from face corners with `uv.y <= 1e-4` (falling back to `pin_top_eps`
/// if the mesh has no UVs). Returns the number of cached frames.
pub fn sim_hair(
    scene: &mut crate::Scene,
    part: &str,
    opts: &SimClothOpts,
) -> Result<usize, String> {
    let mut hair_opts = opts.clone();
    if hair_opts.pin_indices.is_empty() {
        let mesh = scene
            .get_part(part)
            .map_err(|e| format!("sim_hair: {e}"))?;
        let vcount = mesh.verts.len();
        let mut roots: BTreeSet<usize> = BTreeSet::new();
        for face in &mesh.faces {
            if face.uvs.is_empty() {
                continue;
            }
            for (ci, &vi) in face.verts.iter().enumerate() {
                if vi < vcount {
                    if let Some(uv) = face.uvs.get(ci) {
                        if uv[1] <= 1e-4 {
                            roots.insert(vi);
                        }
                    }
                }
            }
        }
        if !roots.is_empty() {
            hair_opts.pin_indices = roots.into_iter().collect();
        }
    }
    sim_cloth(scene, part, &hair_opts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::{Face, PolyMesh};
    use smallvec::smallvec;

    fn make_quad_sheet() -> PolyMesh {
        let mut mesh = PolyMesh::new();
        mesh.verts = vec![
            Vec3::new(0.0, 0.0, 2.0),
            Vec3::new(1.0, 0.0, 2.0),
            Vec3::new(1.0, 0.0, 1.0),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 0.0),
        ];
        mesh.faces.push(Face {
            verts: smallvec![0, 1, 2, 3],
            lineage: 0,
            tags: smallvec![],
            op_id: 0,
            mat_id: 0,
            uvs: vec![],
            colors: vec![],
            normals: Vec::new(),
            tangents: Vec::new(),
            surface: None,
        });
        mesh.faces.push(Face {
            verts: smallvec![3, 2, 4, 5],
            lineage: 0,
            tags: smallvec![],
            op_id: 0,
            mat_id: 0,
            uvs: vec![],
            colors: vec![],
            normals: Vec::new(),
            tangents: Vec::new(),
            surface: None,
        });
        mesh
    }

    #[test]
    fn sim_cloth_populates_vertex_cache_and_falls_under_gravity() {
        let mut scene = Scene::new();
        scene
            .set_part("cloth", make_quad_sheet())
            .expect("set_part cloth");
        let opts = SimClothOpts {
            fps: 24.0,
            seconds: 0.5,
            wind: [0.0, 4.0, 0.0],
            ground_z: Some(-10.0),
            collide_rig: false,
            ..SimClothOpts::default()
        };
        let n = sim_cloth(&mut scene, "cloth", &opts).expect("sim_cloth should succeed");
        assert_eq!(n, 13);
        assert!(scene.vertex_cache.has_part("cloth"));
        let f0 = scene.vertex_cache.sample_at("cloth", 0.0).expect("frame 0");
        let f_end = scene
            .vertex_cache
            .sample_at("cloth", 0.5)
            .expect("last frame");
        assert_eq!(f0.len(), 6);
        assert_eq!(f_end.len(), 6);
        // Top row (0, 1) pinned at z=2.0.
        assert!((f_end[0][2] - 2.0).abs() < 1e-5);
        assert!((f_end[1][2] - 2.0).abs() < 1e-5);
        // Bottom row (4, 5) billows out of the XZ plane under +Y wind and gravity.
        let disp = (f_end[4][1] - f0[4][1]).abs() + (f_end[4][2] - f0[4][2]).abs();
        assert!(disp > 1e-2, "expected unpinned vertex to move, disp={disp}");
    }

    #[test]
    fn sim_hair_pins_uv_roots() {
        let mut scene = Scene::new();
        let mut mesh = PolyMesh::new();
        // Put the UV root (uv.y == 0.0) at LOWER z (0.0) than the tip (z = 1.0)
        // so we prove pinning came from UV roots rather than pin_top_eps.
        mesh.verts = vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.5, 0.0, 0.0),
            Vec3::new(0.5, 0.25, 1.0),
            Vec3::new(0.0, 0.25, 1.0),
        ];
        mesh.faces.push(Face {
            verts: smallvec![0, 1, 2, 3],
            lineage: 0,
            tags: smallvec![],
            op_id: 0,
            mat_id: 0,
            uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            colors: vec![],
            normals: Vec::new(),
            tangents: Vec::new(),
            surface: None,
        });
        scene.set_part("hair", mesh).expect("set_part hair");
        let opts = SimClothOpts {
            fps: 24.0,
            seconds: 0.25,
            ground_z: Some(-10.0),
            collide_rig: false,
            ..SimClothOpts::default()
        };
        let n = sim_hair(&mut scene, "hair", &opts).expect("sim_hair should succeed");
        assert_eq!(n, 7);
        let f_end = scene
            .vertex_cache
            .sample_at("hair", 0.25)
            .expect("last frame");
        // UV roots (0, 1) stay pinned at z=0.0.
        assert!(f_end[0][2].abs() < 1e-5, "root 0 moved to {}", f_end[0][2]);
        assert!(f_end[1][2].abs() < 1e-5, "root 1 moved to {}", f_end[1][2]);
        // Tips (2, 3) fall under gravity.
        assert!(f_end[2][2] < 0.99, "tip 2 did not fall: {}", f_end[2][2]);
        assert!(f_end[3][2] < 0.99, "tip 3 did not fall: {}", f_end[3][2]);
    }
}
