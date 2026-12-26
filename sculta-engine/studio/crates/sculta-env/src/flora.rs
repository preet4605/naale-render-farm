//! Procedural branching L-system tree generator with leaf cards.
//! Pure Rust, zero dependencies, deterministic. Z-up coordinates.

use std::f32::consts::TAU;

const MAX_TOTAL_INDICES: usize = 300_000;

/// Deterministic SplitMix64 RNG local to this module.
struct Rng64 {
    state: u64,
}

impl Rng64 {
    fn new(seed: u32) -> Self {
        Self {
            state: (seed as u64).wrapping_add(0x9E37_79B9_7F4A_7C15),
        }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in `[0, 1)`.
    fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) * (1.0 / 16_777_216.0)
    }

    /// Uniform in `[lo, hi)`.
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }
}

/// Parameters controlling procedural tree growth and foliage density.
#[derive(Clone, Debug)]
pub struct TreeSpec {
    pub height: f32,
    pub trunk_radius: f32,
    pub levels: u32,
    pub branch_factor: u32,
    pub spread_deg: f32,
    pub taper: f32,
    pub leaf_size: f32,
    pub leaves_per_tip: u32,
    pub seed: u32,
}

impl Default for TreeSpec {
    fn default() -> Self {
        Self {
            height: 4.5,
            trunk_radius: 0.22,
            levels: 3,
            branch_factor: 3,
            spread_deg: 34.0,
            taper: 0.68,
            leaf_size: 0.45,
            leaves_per_tip: 6,
            seed: 1,
        }
    }
}

/// Separate bark and leaf-card triangle meshes produced by [`generate_tree`].
#[derive(Clone, Debug, Default)]
pub struct TreeMesh {
    pub bark_pos: Vec<[f32; 3]>,
    pub bark_uv: Vec<[f32; 2]>,
    pub bark_idx: Vec<u32>,
    pub leaf_pos: Vec<[f32; 3]>,
    pub leaf_uv: Vec<[f32; 2]>,
    pub leaf_idx: Vec<u32>,
}

fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale3(v: [f32; 3], s: f32) -> [f32; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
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

fn norm3(v: [f32; 3]) -> [f32; 3] {
    let len_sq = dot3(v, v);
    if len_sq <= 1e-12 {
        [0.0, 0.0, 1.0]
    } else {
        scale3(v, 1.0 / len_sq.sqrt())
    }
}

fn basis_from_dir(dir: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let up = if dir[2].abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let right = norm3(cross3(up, dir));
    let forward = norm3(cross3(dir, right));
    (right, forward)
}

#[derive(Clone, Copy)]
struct BranchTask {
    origin: [f32; 3],
    dir: [f32; 3],
    length: f32,
    radius: f32,
    level: u32,
    v_start: f32,
}

fn emit_leaf_cards(
    out: &mut TreeMesh,
    rng: &mut Rng64,
    anchor: [f32; 3],
    branch_dir: [f32; 3],
    leaf_size: f32,
    count: u32,
) {
    if count == 0 || leaf_size <= 0.0 {
        return;
    }
    let (right, forward) = basis_from_dir(branch_dir);
    for _ in 0..count {
        if out.bark_idx.len() + out.leaf_idx.len() + 6 > MAX_TOTAL_INDICES {
            return;
        }
        let size = leaf_size * rng.range(0.8, 1.2);
        let half = size * 0.5;
        let jitter = add3(
            add3(
                scale3(right, rng.range(-size * 0.35, size * 0.35)),
                scale3(forward, rng.range(-size * 0.35, size * 0.35)),
            ),
            scale3(branch_dir, rng.range(-size * 0.25, size * 0.45)),
        );
        let center = add3(anchor, jitter);

        let yaw = rng.range(0.0, TAU);
        let pitch = rng.range(-0.9, 0.9);
        let dir = norm3([
            yaw.cos() * pitch.cos(),
            yaw.sin() * pitch.cos(),
            pitch.sin(),
        ]);
        let (u_ax, v_ax) = basis_from_dir(dir);
        let u_off = scale3(u_ax, half);
        let v_off = scale3(v_ax, half);

        let p0 = add3(add3(center, scale3(u_off, -1.0)), scale3(v_off, -1.0));
        let p1 = add3(add3(center, u_off), scale3(v_off, -1.0));
        let p2 = add3(add3(center, u_off), v_off);
        let p3 = add3(add3(center, scale3(u_off, -1.0)), v_off);

        let base = out.leaf_pos.len() as u32;
        out.leaf_pos.extend_from_slice(&[p0, p1, p2, p3]);
        out.leaf_uv
            .extend_from_slice(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
        out.leaf_idx
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

fn emit_branch_tube(
    out: &mut TreeMesh,
    rng: &mut Rng64,
    task: &BranchTask,
    taper: f32,
    cap_bottom: bool,
    cap_top: bool,
) -> Option<[f32; 3]> {
    let sides: usize = if task.level == 0 {
        8
    } else if task.level == 1 {
        6
    } else {
        5
    };
    let rings: usize = 3;
    let ring_tris = (rings - 1) * sides * 2;
    let cap_tris = (if cap_bottom { sides } else { 0 }) + (if cap_top { sides } else { 0 });
    let needed_indices = (ring_tris + cap_tris) * 3;
    if out.bark_idx.len() + out.leaf_idx.len() + needed_indices > MAX_TOTAL_INDICES {
        return None;
    }

    let (right, forward) = basis_from_dir(task.dir);
    let bend_r = rng.range(-0.08, 0.08) * task.length;
    let bend_f = rng.range(-0.08, 0.08) * task.length;

    let ring_centers = [
        task.origin,
        add3(
            add3(task.origin, scale3(task.dir, task.length * 0.5)),
            add3(scale3(right, bend_r), scale3(forward, bend_f)),
        ),
        add3(
            add3(task.origin, scale3(task.dir, task.length)),
            add3(scale3(right, bend_r * 0.6), scale3(forward, bend_f * 0.6)),
        ),
    ];
    let ring_radii = [
        task.radius,
        task.radius * (1.0 + taper) * 0.5,
        task.radius * taper,
    ];
    let ring_vs = [
        task.v_start,
        task.v_start + task.length * 0.5,
        task.v_start + task.length,
    ];

    let stride = sides + 1;
    let base = out.bark_pos.len() as u32;
    for r in 0..rings {
        let c = ring_centers[r];
        let rad = ring_radii[r];
        let v = ring_vs[r];
        for s in 0..=sides {
            let u = s as f32 / sides as f32;
            let angle = u * TAU;
            let offset = add3(
                scale3(right, angle.cos() * rad),
                scale3(forward, angle.sin() * rad),
            );
            out.bark_pos.push(add3(c, offset));
            out.bark_uv.push([u, v]);
        }
    }

    for r in 0..(rings - 1) {
        let row0 = base + (r * stride) as u32;
        let row1 = base + ((r + 1) * stride) as u32;
        for s in 0..sides {
            let s_u = s as u32;
            let a = row0 + s_u;
            let b = row0 + s_u + 1;
            let c = row1 + s_u + 1;
            let d = row1 + s_u;
            out.bark_idx.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }

    if cap_bottom {
        let center_idx = out.bark_pos.len() as u32;
        out.bark_pos.push(ring_centers[0]);
        out.bark_uv.push([0.5, ring_vs[0]]);
        for s in 0..sides {
            let a = base + s as u32;
            let b = base + (s + 1) as u32;
            out.bark_idx.extend_from_slice(&[center_idx, b, a]);
        }
    }

    if cap_top {
        let top_row = base + ((rings - 1) * stride) as u32;
        let center_idx = out.bark_pos.len() as u32;
        out.bark_pos.push(ring_centers[rings - 1]);
        out.bark_uv.push([0.5, ring_vs[rings - 1]]);
        for s in 0..sides {
            let a = top_row + s as u32;
            let b = top_row + (s + 1) as u32;
            out.bark_idx.extend_from_slice(&[center_idx, a, b]);
        }
    }

    Some(ring_centers[rings - 1])
}

/// Generate a deterministic branching tree mesh with cylindrical bark UVs and leaf cards.
pub fn generate_tree(spec: &TreeSpec) -> Result<TreeMesh, String> {
    if !spec.height.is_finite() || spec.height <= 0.0 {
        return Err("height must be finite and > 0".to_string());
    }
    if !spec.trunk_radius.is_finite() || spec.trunk_radius <= 0.0 {
        return Err("trunk_radius must be finite and > 0".to_string());
    }
    if !spec.taper.is_finite() || !(0.1..=0.95).contains(&spec.taper) {
        return Err("taper must be finite and in 0.1..=0.95".to_string());
    }
    if !spec.leaf_size.is_finite() || spec.leaf_size < 0.0 {
        return Err("leaf_size must be finite and >= 0".to_string());
    }

    let levels = spec.levels.clamp(1, 5);
    let branch_factor = spec.branch_factor.clamp(1, 4);
    let leaves_per_tip = spec.leaves_per_tip.clamp(0, 16);
    let spread_rad = if spec.spread_deg.is_finite() {
        spec.spread_deg.clamp(0.0, 85.0).to_radians()
    } else {
        34.0_f32.to_radians()
    };

    let mut rng = Rng64::new(spec.seed);
    let mut out = TreeMesh::default();
    let mut stack = Vec::new();

    // Trunk starts at origin pointing along +Z.
    let trunk_len = spec.height * if levels <= 1 { 1.0 } else { 0.42 };
    stack.push(BranchTask {
        origin: [0.0, 0.0, 0.0],
        dir: [0.0, 0.0, 1.0],
        length: trunk_len,
        radius: spec.trunk_radius,
        level: 0,
        v_start: 0.0,
    });

    while let Some(task) = stack.pop() {
        let is_terminal = task.level >= levels;
        let is_upper = task.level >= levels.saturating_sub(1);

        let Some(tip) = emit_branch_tube(
            &mut out,
            &mut rng,
            &task,
            spec.taper,
            task.level == 0,
            is_terminal,
        ) else {
            break;
        };

        if is_upper {
            emit_leaf_cards(
                &mut out,
                &mut rng,
                tip,
                task.dir,
                spec.leaf_size,
                leaves_per_tip,
            );
        }

        if is_terminal {
            continue;
        }

        let (right, forward) = basis_from_dir(task.dir);
        let child_base_len = task.length * 0.72;
        let child_base_rad = (task.radius * spec.taper).max(0.005);
        let base_az = rng.range(0.0, TAU);

        for b in 0..branch_factor {
            let az = base_az + (b as f32 / branch_factor as f32) * TAU + rng.range(-0.3, 0.3);
            let tilt = spread_rad * rng.range(0.75, 1.25);
            let radial = add3(scale3(right, az.cos()), scale3(forward, az.sin()));
            let child_dir = norm3(add3(
                scale3(task.dir, tilt.cos()),
                scale3(radial, tilt.sin()),
            ));
            let child_len = child_base_len * rng.range(0.85, 1.15);
            let child_rad = child_base_rad * rng.range(0.85, 1.05);

            stack.push(BranchTask {
                origin: tip,
                dir: child_dir,
                length: child_len,
                radius: child_rad,
                level: task.level + 1,
                v_start: task.v_start + task.length,
            });
        }
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn tree_generates_bark_and_leaves_with_valid_uvs() {
        let mesh = generate_tree(&TreeSpec::default()).unwrap();
        assert!(!mesh.bark_pos.is_empty());
        assert_eq!(mesh.bark_pos.len(), mesh.bark_uv.len());
        assert!(!mesh.bark_idx.is_empty() && mesh.bark_idx.len() % 3 == 0);
        for &idx in &mesh.bark_idx {
            assert!((idx as usize) < mesh.bark_pos.len());
        }
        for p in &mesh.bark_pos {
            assert!(p.iter().all(|v| v.is_finite()));
        }
        for uv in &mesh.bark_uv {
            assert!(uv.iter().all(|v| v.is_finite()));
            assert!((0.0..=1.0).contains(&uv[0]));
        }

        assert!(!mesh.leaf_pos.is_empty());
        assert_eq!(mesh.leaf_pos.len(), mesh.leaf_uv.len());
        assert!(!mesh.leaf_idx.is_empty() && mesh.leaf_idx.len() % 3 == 0);
        for &idx in &mesh.leaf_idx {
            assert!((idx as usize) < mesh.leaf_pos.len());
        }
        for p in &mesh.leaf_pos {
            assert!(p.iter().all(|v| v.is_finite()));
        }
        for uv in &mesh.leaf_uv {
            assert!(uv.iter().all(|v| v.is_finite()));
            assert!((0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]));
        }
        assert!(mesh.bark_idx.len() + mesh.leaf_idx.len() <= MAX_TOTAL_INDICES);
    }

    #[test]
    fn tree_is_deterministic_for_seed() {
        let spec_a = TreeSpec {
            seed: 42,
            ..TreeSpec::default()
        };
        let spec_b = TreeSpec {
            seed: 43,
            ..TreeSpec::default()
        };
        let a1 = generate_tree(&spec_a).unwrap();
        let a2 = generate_tree(&spec_a).unwrap();
        let b = generate_tree(&spec_b).unwrap();
        assert_eq!(a1.bark_pos, a2.bark_pos);
        assert_eq!(a1.leaf_pos, a2.leaf_pos);
        assert_ne!(a1.bark_pos, b.bark_pos);
    }

    #[test]
    fn tree_rejects_bad_params() {
        let bad_h = TreeSpec {
            height: 0.0,
            ..TreeSpec::default()
        };
        assert!(generate_tree(&bad_h).is_err());

        let bad_r = TreeSpec {
            trunk_radius: -0.1,
            ..TreeSpec::default()
        };
        assert!(generate_tree(&bad_r).is_err());

        let bad_taper = TreeSpec {
            taper: 1.2,
            ..TreeSpec::default()
        };
        assert!(generate_tree(&bad_taper).is_err());

        let bad_leaf = TreeSpec {
            leaf_size: f32::NAN,
            ..TreeSpec::default()
        };
        assert!(generate_tree(&bad_leaf).is_err());
    }
}
