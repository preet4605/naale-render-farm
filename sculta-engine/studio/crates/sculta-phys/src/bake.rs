//! Animation track baking and keyframe simplification for XPBD and sphere sims.
//!
//! Pure Rust, zero dependencies, deterministic.

use crate::xpbd::{step_spheres, RigidSphere, World};

/// A sampled 3D position track over time.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub times: Vec<f32>,
    pub positions: Vec<[f32; 3]>,
}

fn frame_count(fps: f32, seconds: f32) -> Option<usize> {
    if !fps.is_finite() || !seconds.is_finite() || fps <= 0.0 || seconds <= 0.0 {
        return None;
    }
    let raw = (seconds * fps).round();
    if !raw.is_finite() {
        return None;
    }
    Some(raw.clamp(1.0, 10_000.0) as usize)
}

/// Bake a `World` particle simulation into one `Track` per particle.
///
/// Records frame `0` at `t = 0.0` before stepping, then steps `dt = 1.0 / fps`
/// once per frame for `(seconds * fps).round()` clamped to `1..=10_000` frames.
pub fn bake_world(world: &mut World, fps: f32, seconds: f32) -> Vec<Track> {
    let Some(frames) = frame_count(fps, seconds) else {
        return Vec::new();
    };
    let dt = 1.0 / fps;
    let n = world.particles.len();
    let mut tracks: Vec<Track> = world
        .particles
        .iter()
        .map(|p| {
            let mut times = Vec::with_capacity(frames + 1);
            let mut positions = Vec::with_capacity(frames + 1);
            times.push(0.0);
            positions.push(p.pos);
            Track { times, positions }
        })
        .collect();

    for frame in 1..=frames {
        world.step(dt);
        let t = frame as f32 * dt;
        for (i, p) in world.particles.iter().enumerate().take(n) {
            tracks[i].times.push(t);
            tracks[i].positions.push(p.pos);
        }
    }

    tracks
}

/// Bake a slice of `RigidSphere`s into one `Track` per sphere.
///
/// Uses the same frame-count and `t = 0.0` initial-state convention as `bake_world`.
pub fn bake_spheres(
    spheres: &mut [RigidSphere],
    gravity: [f32; 3],
    ground_z: f32,
    restitution: f32,
    fps: f32,
    seconds: f32,
) -> Vec<Track> {
    let Some(frames) = frame_count(fps, seconds) else {
        return Vec::new();
    };
    let dt = 1.0 / fps;
    let mut tracks: Vec<Track> = spheres
        .iter()
        .map(|s| {
            let mut times = Vec::with_capacity(frames + 1);
            let mut positions = Vec::with_capacity(frames + 1);
            times.push(0.0);
            positions.push(s.pos);
            Track { times, positions }
        })
        .collect();

    for frame in 1..=frames {
        step_spheres(spheres, gravity, ground_z, restitution, dt);
        let t = frame as f32 * dt;
        for (i, s) in spheres.iter().enumerate() {
            tracks[i].times.push(t);
            tracks[i].positions.push(s.pos);
        }
    }

    tracks
}

/// Flatten a `Track`'s positions into `[x0, y0, z0, x1, y1, z1, ...]` for glTF translation channels.
pub fn track_to_translation_values(t: &Track) -> Vec<f32> {
    let mut out = Vec::with_capacity(t.positions.len() * 3);
    for p in &t.positions {
        out.extend_from_slice(p);
    }
    out
}

fn dist3(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn lerp3(a: [f32; 3], b: [f32; 3], alpha: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * alpha,
        a[1] + (b[1] - a[1]) * alpha,
        a[2] + (b[2] - a[2]) * alpha,
    ]
}

/// Simplify a `Track` using Douglas-Peucker on time-position, keeping first and last keys.
///
/// Keys whose position is within `tol` of the linear interpolation between kept neighbours
/// are removed.
pub fn simplify_track(t: &Track, tol: f32) -> Track {
    let n = t.times.len().min(t.positions.len());
    if n <= 2 || !tol.is_finite() || tol < 0.0 {
        return Track {
            times: t.times[..n].to_vec(),
            positions: t.positions[..n].to_vec(),
        };
    }

    let mut keep = vec![false; n];
    keep[0] = true;
    keep[n - 1] = true;

    let mut stack = Vec::new();
    stack.push((0usize, n - 1));

    while let Some((start, end)) = stack.pop() {
        if end <= start + 1 {
            continue;
        }
        let t0 = t.times[start];
        let t1 = t.times[end];
        let dt = t1 - t0;
        let p0 = t.positions[start];
        let p1 = t.positions[end];

        let mut max_err = -1.0f32;
        let mut best_idx = start;

        for i in (start + 1)..end {
            let alpha = if dt.abs() > 1e-12 {
                (t.times[i] - t0) / dt
            } else {
                0.0
            };
            let interp = lerp3(p0, p1, alpha);
            let err = dist3(t.positions[i], interp);
            if err > max_err {
                max_err = err;
                best_idx = i;
            }
        }

        if max_err > tol {
            keep[best_idx] = true;
            stack.push((start, best_idx));
            stack.push((best_idx, end));
        }
    }

    let mut times = Vec::new();
    let mut positions = Vec::new();
    for i in 0..n {
        if keep[i] {
            times.push(t.times[i]);
            positions.push(t.positions[i]);
        }
    }

    Track { times, positions }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::xpbd::Particle;

    fn free_fall_world(start_z: f32) -> World {
        World {
            particles: vec![Particle {
                pos: [0.0, 0.0, start_z],
                prev: [0.0, 0.0, start_z],
                inv_mass: 1.0,
            }],
            distance: Vec::new(),
            gravity: [0.0, 0.0, -9.81],
            ground_z: None,
            substeps: 10,
            iterations: 1,
        }
    }

    #[test]
    fn free_fall_baked_1s_at_24fps() {
        let mut w = free_fall_world(10.0);
        let tracks = bake_world(&mut w, 24.0, 1.0);
        assert_eq!(tracks.len(), 1);
        let tr = &tracks[0];
        assert_eq!(tr.times.len(), 25);
        assert_eq!(tr.positions.len(), 25);
        assert_eq!(tr.times[0], 0.0);
        assert_eq!(tr.positions[0], [0.0, 0.0, 10.0]);

        let expected_z = 10.0 - 0.5 * 9.81;
        let last_z = tr.positions[24][2];
        let expected_drop = 0.5 * 9.81;
        assert!(
            (last_z - expected_z).abs() <= expected_drop * 0.02,
            "last_z = {last_z}, expected {expected_z}"
        );
    }

    #[test]
    fn baking_twice_is_identical() {
        let mut w1 = free_fall_world(5.0);
        let mut w2 = w1.clone();
        let t1 = bake_world(&mut w1, 24.0, 1.0);
        let t2 = bake_world(&mut w2, 24.0, 1.0);
        assert_eq!(t1, t2);

        let mut s1 = vec![RigidSphere {
            pos: [0.0, 0.0, 3.0],
            vel: [1.0, 0.0, 0.0],
            radius: 0.5,
        }];
        let mut s2 = s1.clone();
        let st1 = bake_spheres(&mut s1, [0.0, 0.0, -9.81], 0.0, 0.5, 30.0, 1.0);
        let st2 = bake_spheres(&mut s2, [0.0, 0.0, -9.81], 0.0, 0.5, 30.0, 1.0);
        assert_eq!(st1, st2);
        assert_eq!(st1[0].times.len(), 31);
    }

    #[test]
    fn non_positive_fps_or_seconds_returns_empty() {
        let mut w = free_fall_world(5.0);
        assert!(bake_world(&mut w, 0.0, 1.0).is_empty());
        assert!(bake_world(&mut w, -24.0, 1.0).is_empty());
        assert!(bake_world(&mut w, 24.0, 0.0).is_empty());
        assert!(bake_world(&mut w, 24.0, -1.0).is_empty());

        let mut s = vec![RigidSphere {
            pos: [0.0, 0.0, 1.0],
            vel: [0.0; 3],
            radius: 0.5,
        }];
        assert!(bake_spheres(&mut s, [0.0, 0.0, -9.81], 0.0, 0.5, 0.0, 1.0).is_empty());
        assert!(bake_spheres(&mut s, [0.0, 0.0, -9.81], 0.0, 0.5, 24.0, -0.5).is_empty());
    }

    #[test]
    fn simplify_straight_line_keeps_two_keys() {
        let mut times = Vec::new();
        let mut positions = Vec::new();
        for i in 0..=20 {
            let t = i as f32 * 0.1;
            times.push(t);
            positions.push([t * 2.0, -t, t * 0.5 + 1.0]);
        }
        let track = Track { times, positions };
        let simplified = simplify_track(&track, 1e-4);
        assert_eq!(simplified.times.len(), 2);
        assert_eq!(simplified.positions.len(), 2);
        assert_eq!(simplified.times[0], 0.0);
        assert_eq!(simplified.times[1], 2.0);
    }

    #[test]
    fn flatten_length_is_three_times_n() {
        let mut w = free_fall_world(10.0);
        let tracks = bake_world(&mut w, 24.0, 1.0);
        let tr = &tracks[0];
        let flat = track_to_translation_values(tr);
        assert_eq!(flat.len(), 3 * tr.positions.len());
        assert_eq!(&flat[0..3], &tr.positions[0]);
    }
}
