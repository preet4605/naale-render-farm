//! Hierarchy transforms, quaternion math, and object constraints.

/// Translation, rotation (quaternion `xyzw`), and scale transform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trs {
    /// Local or world translation `[x, y, z]`.
    pub t: [f32; 3],
    /// Local or world rotation quaternion `[x, y, z, w]`.
    pub r: [f32; 4],
    /// Local or world scale `[x, y, z]`.
    pub s: [f32; 3],
}

impl Trs {
    /// Returns the identity transform: zero translation, identity rotation, unit scale.
    pub fn identity() -> Self {
        Self {
            t: [0.0, 0.0, 0.0],
            r: [0.0, 0.0, 0.0, 1.0],
            s: [1.0, 1.0, 1.0],
        }
    }
}

impl Default for Trs {
    fn default() -> Self {
        Self::identity()
    }
}

/// A scene graph node with an optional parent index and local TRS transform.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// Node name.
    pub name: String,
    /// Optional index of the parent node in the same node slice.
    pub parent: Option<usize>,
    /// Local transform relative to the parent (or world if `parent` is `None`).
    pub local: Trs,
}

/// Animation or rigging constraint evaluated on world transforms.
#[derive(Debug, Clone, PartialEq)]
pub enum Constraint {
    /// Rotate the node so its local `-Z` axis points toward `world[target].t`.
    TrackTo { target: usize },
    /// ChildOf keeps the node world translation; rotation/scale come from composing `world[parent]` (the constraint's target) with the node's local TRS; non-uniform parent scale with rotated children is approximated (shear is dropped).
    ChildOf { parent: usize },
    /// Place the node along an arc-length-parameterized polyline at normalized `t` in `[0, 1]`.
    FollowPath { path: Vec<[f32; 3]>, t: f32 },
}

/// Multiplies two `xyzw` quaternions (`a * b`).
pub fn quat_mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let (ax, ay, az, aw) = (a[0] as f64, a[1] as f64, a[2] as f64, a[3] as f64);
    let (bx, by, bz, bw) = (b[0] as f64, b[1] as f64, b[2] as f64, b[3] as f64);
    [
        (aw * bx + ax * bw + ay * bz - az * by) as f32,
        (aw * by - ax * bz + ay * bw + az * bx) as f32,
        (aw * bz + ax * by - ay * bx + az * bw) as f32,
        (aw * bw - ax * bx - ay * by - az * bz) as f32,
    ]
}

/// Shortest-path spherical linear interpolation between two `xyzw` quaternions.
pub fn quat_slerp(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let a = quat_normalize_f64(a);
    let mut b = quat_normalize_f64(b);
    if t.is_nan() {
        return f64_to_f32_quat(a);
    }
    let t = t.clamp(0.0, 1.0) as f64;
    let mut dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    if dot < 0.0 {
        b = [-b[0], -b[1], -b[2], -b[3]];
        dot = -dot;
    }
    let dot = dot.min(1.0);
    if dot > 0.9995 {
        let mixed = [
            a[0] + t * (b[0] - a[0]),
            a[1] + t * (b[1] - a[1]),
            a[2] + t * (b[2] - a[2]),
            a[3] + t * (b[3] - a[3]),
        ];
        return normalize_f64_quat(mixed);
    }
    let theta = dot.acos();
    let sin_theta = theta.sin();
    let w0 = ((1.0 - t) * theta).sin() / sin_theta;
    let w1 = (t * theta).sin() / sin_theta;
    normalize_f64_quat([
        w0 * a[0] + w1 * b[0],
        w0 * a[1] + w1 * b[1],
        w0 * a[2] + w1 * b[2],
        w0 * a[3] + w1 * b[3],
    ])
}

/// Composes a `parent` and `child` TRS transform (component-wise scale approximation).
pub fn compose(parent: &Trs, child: &Trs) -> Trs {
    let scaled_child_t = [
        parent.s[0] * child.t[0],
        parent.s[1] * child.t[1],
        parent.s[2] * child.t[2],
    ];
    let rotated = quat_rotate(parent.r, scaled_child_t);
    let t = [
        parent.t[0] + rotated[0],
        parent.t[1] + rotated[1],
        parent.t[2] + rotated[2],
    ];
    let r = quat_normalize(quat_mul(parent.r, child.r));
    let s = [
        parent.s[0] * child.s[0],
        parent.s[1] * child.s[1],
        parent.s[2] * child.s[2],
    ];
    Trs { t, r, s }
}

/// Computes an `xyzw` rotation quaternion whose local `-Z` points along `forward`
/// and `+Y` tilts toward `up` (camera/light convention).
///
/// When `forward` is parallel to `up` or `up` is degenerate, an orthogonal fallback
/// up vector is chosen automatically. Zero or non-finite `forward` yields identity.
pub fn look_rotation(forward: [f32; 3], up: [f32; 3]) -> [f32; 4] {
    let Some(fwd) = normalize_vec3_f64(forward) else {
        return [0.0, 0.0, 0.0, 1.0];
    };
    let z_axis = [-fwd[0], -fwd[1], -fwd[2]];

    let up_f64 = [up[0] as f64, up[1] as f64, up[2] as f64];
    let x_axis = pick_orthonormal_x(up_f64, z_axis);
    let Some(y_axis) = normalize_f64_vec3(cross_f64(z_axis, x_axis)) else {
        return [0.0, 0.0, 0.0, 1.0];
    };

    mat3_cols_to_quat(x_axis, y_axis, z_axis)
}

/// Computes world transforms for all nodes in any parent order.
///
/// Returns an `Err` if any `parent` index is out of bounds or if the hierarchy
/// contains a cycle.
pub fn world_transforms(nodes: &[Node]) -> Result<Vec<Trs>, String> {
    let n = nodes.len();
    for (idx, node) in nodes.iter().enumerate() {
        if let Some(p) = node.parent {
            if p >= n {
                return Err(format!("node {} has out-of-bounds parent index {}", idx, p));
            }
            if p == idx {
                return Err(format!("cycle detected at node {}", idx));
            }
        }
    }

    let mut state = vec![0_u8; n]; // 0 = unvisited, 1 = visiting, 2 = done
    let mut world = vec![Trs::identity(); n];
    let mut chain = Vec::new();

    for start in 0..n {
        if state[start] == 2 {
            continue;
        }
        chain.clear();
        let mut curr = start;
        loop {
            state[curr] = 1;
            chain.push(curr);
            match nodes[curr].parent {
                None => break,
                Some(p) => {
                    if state[p] == 1 {
                        return Err(format!("cycle detected involving node {}", p));
                    }
                    if state[p] == 2 {
                        break;
                    }
                    curr = p;
                }
            }
        }
        for &idx in chain.iter().rev() {
            world[idx] = match nodes[idx].parent {
                None => nodes[idx].local,
                Some(p) => compose(&world[p], &nodes[idx].local),
            };
            state[idx] = 2;
        }
    }

    Ok(world)
}

/// Applies constraint `c` to node `idx` inside `world`.
///
/// Out-of-bounds indices are ignored safely without panicking.
pub fn apply_constraint(nodes: &[Node], idx: usize, c: &Constraint, world: &mut [Trs]) {
    if idx >= world.len() {
        return;
    }
    match c {
        Constraint::TrackTo { target } => {
            if *target >= world.len() {
                return;
            }
            let from = world[idx].t;
            let to = world[*target].t;
            let dir = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
            let len_sq = (dir[0] as f64) * (dir[0] as f64)
                + (dir[1] as f64) * (dir[1] as f64)
                + (dir[2] as f64) * (dir[2] as f64);
            if len_sq.is_finite() && len_sq > 1e-12 {
                world[idx].r = look_rotation(dir, [0.0, 1.0, 0.0]);
            }
        }
        Constraint::ChildOf { parent } => {
            if *parent >= world.len() || idx >= nodes.len() || *parent == idx {
                return;
            }
            let saved_t = world[idx].t;
            let composed = compose(&world[*parent], &nodes[idx].local);
            world[idx] = Trs {
                t: saved_t,
                r: composed.r,
                s: composed.s,
            };
        }
        Constraint::FollowPath { path, t } => {
            world[idx].t = polyline_point(path, *t);
        }
    }
}

/// Evaluates an arc-length-parameterized point along `path` at normalized `t` in `[0, 1]`.
pub fn polyline_point(path: &[[f32; 3]], t: f32) -> [f32; 3] {
    if path.is_empty() {
        return [0.0, 0.0, 0.0];
    }
    if path.len() == 1 {
        return path[0];
    }
    let t = if t.is_nan() { 0.0 } else { t.clamp(0.0, 1.0) };
    if t <= 0.0 {
        return path[0];
    }
    if t >= 1.0 {
        return path[path.len() - 1];
    }

    let mut cumulative = Vec::with_capacity(path.len());
    cumulative.push(0.0_f64);
    let mut total = 0.0_f64;
    for i in 1..path.len() {
        let dx = path[i][0] as f64 - path[i - 1][0] as f64;
        let dy = path[i][1] as f64 - path[i - 1][1] as f64;
        let dz = path[i][2] as f64 - path[i - 1][2] as f64;
        let seg = (dx * dx + dy * dy + dz * dz).sqrt();
        if seg.is_finite() {
            total += seg;
        }
        cumulative.push(total);
    }

    if total <= 0.0 || !total.is_finite() {
        return path[0];
    }

    let target_dist = (t as f64) * total;
    for i in 1..path.len() {
        let prev_d = cumulative[i - 1];
        let next_d = cumulative[i];
        if target_dist <= next_d {
            let seg = next_d - prev_d;
            if seg <= 0.0 {
                return path[i];
            }
            let u = ((target_dist - prev_d) / seg).clamp(0.0, 1.0) as f32;
            return [
                path[i - 1][0] + (path[i][0] - path[i - 1][0]) * u,
                path[i - 1][1] + (path[i][1] - path[i - 1][1]) * u,
                path[i - 1][2] + (path[i][2] - path[i - 1][2]) * u,
            ];
        }
    }

    path[path.len() - 1]
}

fn quat_normalize(q: [f32; 4]) -> [f32; 4] {
    f64_to_f32_quat(quat_normalize_f64(q))
}

fn quat_normalize_f64(q: [f32; 4]) -> [f64; 4] {
    let q64 = [q[0] as f64, q[1] as f64, q[2] as f64, q[3] as f64];
    normalize_f64_quat_raw(q64)
}

fn normalize_f64_quat(q: [f64; 4]) -> [f32; 4] {
    f64_to_f32_quat(normalize_f64_quat_raw(q))
}

fn normalize_f64_quat_raw(q: [f64; 4]) -> [f64; 4] {
    let len_sq = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3];
    if !len_sq.is_finite() || len_sq <= 1e-24 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let inv = 1.0 / len_sq.sqrt();
    [q[0] * inv, q[1] * inv, q[2] * inv, q[3] * inv]
}

fn f64_to_f32_quat(q: [f64; 4]) -> [f32; 4] {
    [q[0] as f32, q[1] as f32, q[2] as f32, q[3] as f32]
}

fn quat_rotate(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let q = quat_normalize_f64(q);
    let u = [q[0], q[1], q[2]];
    let w = q[3];
    let v64 = [v[0] as f64, v[1] as f64, v[2] as f64];
    let uv = cross_f64(u, v64);
    let t = [2.0 * uv[0], 2.0 * uv[1], 2.0 * uv[2]];
    let uxt = cross_f64(u, t);
    [
        (v64[0] + w * t[0] + uxt[0]) as f32,
        (v64[1] + w * t[1] + uxt[1]) as f32,
        (v64[2] + w * t[2] + uxt[2]) as f32,
    ]
}

fn cross_f64(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize_vec3_f64(v: [f32; 3]) -> Option<[f64; 3]> {
    normalize_f64_vec3([v[0] as f64, v[1] as f64, v[2] as f64])
}

fn normalize_f64_vec3(v: [f64; 3]) -> Option<[f64; 3]> {
    let len_sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if !len_sq.is_finite() || len_sq <= 1e-24 {
        return None;
    }
    let inv = 1.0 / len_sq.sqrt();
    Some([v[0] * inv, v[1] * inv, v[2] * inv])
}

fn pick_orthonormal_x(preferred_up: [f64; 3], z_axis: [f64; 3]) -> [f64; 3] {
    let candidates = [
        preferred_up,
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
    ];
    for up in candidates {
        if up[0].is_finite() && up[1].is_finite() && up[2].is_finite() {
            let c = cross_f64(up, z_axis);
            let len_sq = c[0] * c[0] + c[1] * c[1] + c[2] * c[2];
            if len_sq.is_finite() && len_sq > 1e-12 {
                let inv = 1.0 / len_sq.sqrt();
                return [c[0] * inv, c[1] * inv, c[2] * inv];
            }
        }
    }
    [1.0, 0.0, 0.0]
}

fn mat3_cols_to_quat(x_col: [f64; 3], y_col: [f64; 3], z_col: [f64; 3]) -> [f32; 4] {
    let (m00, m10, m20) = (x_col[0], x_col[1], x_col[2]);
    let (m01, m11, m21) = (y_col[0], y_col[1], y_col[2]);
    let (m02, m12, m22) = (z_col[0], z_col[1], z_col[2]);

    let trace = m00 + m11 + m22;
    let q = if trace > 0.0 {
        let s = 2.0 * (1.0 + trace).sqrt();
        [(m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, 0.25 * s]
    } else if m00 > m11 && m00 > m22 {
        let s = 2.0 * (1.0 + m00 - m11 - m22).sqrt();
        [0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s]
    } else if m11 > m22 {
        let s = 2.0 * (1.0 + m11 - m00 - m22).sqrt();
        [(m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s]
    } else {
        let s = 2.0 * (1.0 + m22 - m00 - m11).sqrt();
        [(m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s]
    };
    normalize_f64_quat(q)
}

#[cfg(test)]
mod tests {
    use super::{
        apply_constraint, compose, look_rotation, polyline_point, quat_mul, quat_rotate,
        quat_slerp, world_transforms, Constraint, Node, Trs,
    };

    fn assert_vec3_near(a: [f32; 3], b: [f32; 3], tol: f32) {
        for i in 0..3 {
            assert!(
                (a[i] - b[i]).abs() <= tol,
                "vec3 mismatch at {}: {:?} vs {:?}",
                i,
                a,
                b
            );
        }
    }

    fn assert_quat_near(a: [f32; 4], b: [f32; 4], tol: f32) {
        let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
        let sign = if dot < 0.0 { -1.0 } else { 1.0 };
        for i in 0..4 {
            assert!(
                (a[i] - sign * b[i]).abs() <= tol,
                "quat mismatch at {}: {:?} vs {:?}",
                i,
                a,
                b
            );
        }
    }

    #[test]
    fn identity_compose() {
        let id = Trs::identity();
        assert_eq!(compose(&id, &id), id);
        let custom = Trs {
            t: [1.5, -2.0, 3.25],
            r: look_rotation([1.0, 1.0, -1.0], [0.0, 1.0, 0.0]),
            s: [2.0, 0.5, 3.0],
        };
        let left = compose(&id, &custom);
        let right = compose(&custom, &id);
        assert_vec3_near(left.t, custom.t, 1e-6);
        assert_quat_near(left.r, custom.r, 1e-6);
        assert_vec3_near(left.s, custom.s, 1e-6);
        assert_vec3_near(right.t, custom.t, 1e-6);
        assert_quat_near(right.r, custom.r, 1e-6);
        assert_vec3_near(right.s, custom.s, 1e-6);
    }

    #[test]
    fn chain_of_three_nodes_out_of_order() {
        let rot_y_90 = look_rotation([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let nodes = vec![
            Node {
                name: "leaf".to_string(),
                parent: Some(2),
                local: Trs {
                    t: [0.0, 0.0, -2.0],
                    r: [0.0, 0.0, 0.0, 1.0],
                    s: [1.0, 1.0, 1.0],
                },
            },
            Node {
                name: "root".to_string(),
                parent: None,
                local: Trs {
                    t: [10.0, 0.0, 0.0],
                    r: rot_y_90,
                    s: [1.0, 1.0, 1.0],
                },
            },
            Node {
                name: "mid".to_string(),
                parent: Some(1),
                local: Trs {
                    t: [0.0, 5.0, 0.0],
                    r: [0.0, 0.0, 0.0, 1.0],
                    s: [2.0, 2.0, 2.0],
                },
            },
        ];

        let Ok(world) = world_transforms(&nodes) else {
            panic!("expected valid hierarchy");
        };
        assert_eq!(world.len(), 3);
        assert_vec3_near(world[1].t, [10.0, 0.0, 0.0], 1e-5);
        assert_vec3_near(world[2].t, [10.0, 5.0, 0.0], 1e-5);
        // mid scales by 2 and root rotates -Z to +X, so leaf local (0,0,-2) -> (4,0,0) offset.
        assert_vec3_near(world[0].t, [14.0, 5.0, 0.0], 1e-5);
        assert_vec3_near(world[0].s, [2.0, 2.0, 2.0], 1e-5);
    }

    #[test]
    fn cycle_and_bad_index_return_err() {
        let cycle_nodes = vec![
            Node {
                name: "a".to_string(),
                parent: Some(1),
                local: Trs::identity(),
            },
            Node {
                name: "b".to_string(),
                parent: Some(0),
                local: Trs::identity(),
            },
        ];
        assert!(world_transforms(&cycle_nodes).is_err());

        let self_cycle = vec![Node {
            name: "self".to_string(),
            parent: Some(0),
            local: Trs::identity(),
        }];
        assert!(world_transforms(&self_cycle).is_err());

        let bad_index = vec![Node {
            name: "bad".to_string(),
            parent: Some(99),
            local: Trs::identity(),
        }];
        assert!(world_transforms(&bad_index).is_err());
    }

    #[test]
    fn look_rotation_maps_neg_z_to_forward() {
        let dirs = [
            [1.0, 0.0, 0.0],
            [-1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -1.0],
            [1.0, 2.0, -3.0],
        ];
        for dir in dirs {
            let q = look_rotation(dir, [0.0, 1.0, 0.0]);
            let rotated = quat_rotate(q, [0.0, 0.0, -1.0]);
            let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
            let expected = [dir[0] / len, dir[1] / len, dir[2] / len];
            assert_vec3_near(rotated, expected, 1e-5);
        }
    }

    #[test]
    fn track_to_origin_and_plus_x() {
        let nodes = vec![
            Node {
                name: "cam".to_string(),
                parent: None,
                local: Trs::identity(),
            },
            Node {
                name: "target_neg_z".to_string(),
                parent: None,
                local: Trs {
                    t: [0.0, 0.0, -5.0],
                    ..Trs::identity()
                },
            },
            Node {
                name: "target_pos_x".to_string(),
                parent: None,
                local: Trs {
                    t: [5.0, 0.0, 0.0],
                    ..Trs::identity()
                },
            },
        ];

        let Ok(mut world) = world_transforms(&nodes) else {
            panic!("expected valid nodes");
        };
        apply_constraint(&nodes, 0, &Constraint::TrackTo { target: 1 }, &mut world);
        assert_quat_near(world[0].r, [0.0, 0.0, 0.0, 1.0], 1e-5);

        apply_constraint(&nodes, 0, &Constraint::TrackTo { target: 2 }, &mut world);
        let mapped = quat_rotate(world[0].r, [0.0, 0.0, -1.0]);
        assert_vec3_near(mapped, [1.0, 0.0, 0.0], 1e-5);
    }

    #[test]
    fn polyline_point_arc_length() {
        let path = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]];
        assert_vec3_near(polyline_point(&path, 0.5), [10.0, 0.0, 0.0], 1e-5);
        assert_vec3_near(polyline_point(&path, 0.25), [5.0, 0.0, 0.0], 1e-5);
        assert_vec3_near(polyline_point(&path, -1.0), [0.0, 0.0, 0.0], 1e-5);
        assert_vec3_near(polyline_point(&path, 2.0), [10.0, 10.0, 0.0], 1e-5);
        assert_vec3_near(polyline_point(&path, 0.75), [10.0, 5.0, 0.0], 1e-5);
    }

    #[test]
    fn child_of_and_follow_path_and_slerp() {
        let rot = look_rotation([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let nodes = vec![
            Node {
                name: "parent".to_string(),
                parent: None,
                local: Trs {
                    t: [10.0, 0.0, 0.0],
                    r: rot,
                    s: [1.0, 1.0, 1.0],
                },
            },
            Node {
                name: "child".to_string(),
                parent: None,
                local: Trs {
                    t: [3.0, 4.0, 5.0],
                    r: [0.0, 0.0, 0.0, 1.0],
                    s: [1.0, 1.0, 1.0],
                },
            },
        ];
        let Ok(mut world) = world_transforms(&nodes) else {
            panic!("expected valid nodes");
        };
        apply_constraint(&nodes, 1, &Constraint::ChildOf { parent: 0 }, &mut world);
        assert_vec3_near(world[1].t, [3.0, 4.0, 5.0], 1e-5);
        assert_quat_near(world[1].r, rot, 1e-5);

        apply_constraint(
            &nodes,
            1,
            &Constraint::FollowPath {
                path: vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]],
                t: 0.25,
            },
            &mut world,
        );
        assert_vec3_near(world[1].t, [5.0, 0.0, 0.0], 1e-5);

        let mid = quat_slerp([0.0, 0.0, 0.0, 1.0], rot, 0.5);
        let twice = quat_mul(mid, mid);
        assert_quat_near(twice, rot, 1e-5);
    }

    #[test]
    fn child_of_parent_rotated_90_z_preserves_world_t() {
        let s = std::f32::consts::FRAC_1_SQRT_2;
        let rot_z_90 = [0.0, 0.0, s, s];
        let nodes = vec![
            Node {
                name: "parent".to_string(),
                parent: None,
                local: Trs {
                    t: [5.0, -3.0, 2.0],
                    r: rot_z_90,
                    s: [1.0, 1.0, 1.0],
                },
            },
            Node {
                name: "node".to_string(),
                parent: None,
                local: Trs::identity(),
            },
        ];
        let Ok(mut world) = world_transforms(&nodes) else {
            panic!("expected valid nodes");
        };
        let initial_t = world[1].t;
        apply_constraint(&nodes, 1, &Constraint::ChildOf { parent: 0 }, &mut world);
        assert_quat_near(world[1].r, rot_z_90, 1e-5);
        assert_vec3_near(world[1].t, initial_t, 1e-6);
    }

    #[test]
    fn child_of_uses_constraint_target_not_hierarchy_parent() {
        let s = std::f32::consts::FRAC_1_SQRT_2;
        let rot_z_90 = [0.0, 0.0, s, s];
        let nodes = vec![
            Node {
                name: "A".to_string(),
                parent: None,
                local: Trs::identity(),
            },
            Node {
                name: "B".to_string(),
                parent: None,
                local: Trs {
                    t: [2.0, 3.0, 0.0],
                    r: rot_z_90,
                    s: [1.0, 1.0, 1.0],
                },
            },
            Node {
                name: "child".to_string(),
                parent: Some(0),
                local: Trs::identity(),
            },
        ];
        let Ok(mut world) = world_transforms(&nodes) else {
            panic!("expected valid nodes");
        };
        apply_constraint(&nodes, 2, &Constraint::ChildOf { parent: 1 }, &mut world);
        assert_quat_near(world[2].r, rot_z_90, 1e-5);
    }
}
