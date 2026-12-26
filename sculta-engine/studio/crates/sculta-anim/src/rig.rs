//! Skeletal rigging, linear blend skinning, automatic weights, and FABRIK IK.

use crate::constraints::{world_transforms, Node, Trs};

/// A single bone in a skeletal hierarchy with a local rest transform.
#[derive(Debug, Clone, PartialEq)]
pub struct Bone {
    /// Bone name.
    pub name: String,
    /// Optional parent bone index in `Skeleton::bones`.
    pub parent: Option<usize>,
    /// Local rest-pose transform relative to the parent bone.
    pub rest: Trs,
}

/// A hierarchical collection of bones.
#[derive(Debug, Clone, PartialEq)]
pub struct Skeleton {
    /// Bones in the skeleton.
    pub bones: Vec<Bone>,
}

/// Per-vertex skinning influences (up to 4 joints and normalized weights).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VertexSkin {
    /// Joint indices into `Skeleton::bones`.
    pub joints: [u16; 4],
    /// Blending weights corresponding to `joints`.
    pub weights: [f32; 4],
}

impl Skeleton {
    /// Computes the world-space rest TRS transforms for all bones.
    pub fn rest_world(&self) -> Result<Vec<Trs>, String> {
        let nodes: Vec<Node> = self
            .bones
            .iter()
            .map(|b| Node {
                name: b.name.clone(),
                parent: b.parent,
                local: b.rest,
            })
            .collect();
        world_transforms(&nodes)
    }

    /// Computes column-major 4x4 inverse bind matrices from each bone's rest world transform.
    pub fn inverse_bind(&self) -> Result<Vec<[f32; 16]>, String> {
        let world = self.rest_world()?;
        Ok(world
            .iter()
            .map(|trs| mat4_inverse_affine(&trs_to_mat4(trs)))
            .collect())
    }

    /// Computes column-major 4x4 skinning matrices (`world(pose) * inverse_bind`) per bone.
    pub fn pose_matrices(&self, pose_local: &[Trs]) -> Result<Vec<[f32; 16]>, String> {
        if pose_local.len() != self.bones.len() {
            return Err(format!(
                "pose_local length {} does not match bones length {}",
                pose_local.len(),
                self.bones.len()
            ));
        }
        let inv_bind = self.inverse_bind()?;
        let pose_nodes: Vec<Node> = self
            .bones
            .iter()
            .zip(pose_local.iter())
            .map(|(b, &local)| Node {
                name: b.name.clone(),
                parent: b.parent,
                local,
            })
            .collect();
        let pose_world = world_transforms(&pose_nodes)?;
        Ok(pose_world
            .iter()
            .zip(inv_bind.iter())
            .map(|(w, ib)| mat4_mul(&trs_to_mat4(w), ib))
            .collect())
    }
}

/// Converts a `Trs` transform into a column-major 4x4 matrix (`T * R * S`).
pub fn trs_to_mat4(t: &Trs) -> [f32; 16] {
    let q = normalize_quat_f64(t.r);
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let (xx, yy, zz) = (x * x, y * y, z * z);
    let (xy, xz, yz) = (x * y, x * z, y * z);
    let (wx, wy, wz) = (w * x, w * y, w * z);

    let r00 = 1.0 - 2.0 * (yy + zz);
    let r10 = 2.0 * (xy + wz);
    let r20 = 2.0 * (xz - wy);

    let r01 = 2.0 * (xy - wz);
    let r11 = 1.0 - 2.0 * (xx + zz);
    let r21 = 2.0 * (yz + wx);

    let r02 = 2.0 * (xz + wy);
    let r12 = 2.0 * (yz - wx);
    let r22 = 1.0 - 2.0 * (xx + yy);

    let (sx, sy, sz) = (t.s[0] as f64, t.s[1] as f64, t.s[2] as f64);

    [
        (r00 * sx) as f32,
        (r10 * sx) as f32,
        (r20 * sx) as f32,
        0.0,
        (r01 * sy) as f32,
        (r11 * sy) as f32,
        (r21 * sy) as f32,
        0.0,
        (r02 * sz) as f32,
        (r12 * sz) as f32,
        (r22 * sz) as f32,
        0.0,
        t.t[0],
        t.t[1],
        t.t[2],
        1.0,
    ]
}

/// Multiplies two column-major 4x4 matrices (`a * b`).
pub fn mat4_mul(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut out = [0.0_f32; 16];
    for col in 0..4 {
        for row in 0..4 {
            let mut sum = 0.0_f64;
            for k in 0..4 {
                sum += (a[k * 4 + row] as f64) * (b[col * 4 + k] as f64);
            }
            out[col * 4 + row] = sum as f32;
        }
    }
    out
}

/// Computes the inverse of a column-major affine 4x4 matrix.
pub fn mat4_inverse_affine(m: &[f32; 16]) -> [f32; 16] {
    let c0 = [m[0] as f64, m[1] as f64, m[2] as f64];
    let c1 = [m[4] as f64, m[5] as f64, m[6] as f64];
    let c2 = [m[8] as f64, m[9] as f64, m[10] as f64];

    let r0 = cross_f64(c1, c2);
    let r1 = cross_f64(c2, c0);
    let r2 = cross_f64(c0, c1);

    let det = dot_f64(c0, r0);
    if !det.is_finite() || det.abs() <= 1e-24 {
        return [
            1.0, 0.0, 0.0, 0.0, //
            0.0, 1.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            0.0, 0.0, 0.0, 1.0,
        ];
    }
    let inv_det = 1.0 / det;

    let inv0 = [r0[0] * inv_det, r0[1] * inv_det, r0[2] * inv_det];
    let inv1 = [r1[0] * inv_det, r1[1] * inv_det, r1[2] * inv_det];
    let inv2 = [r2[0] * inv_det, r2[1] * inv_det, r2[2] * inv_det];

    let t = [m[12] as f64, m[13] as f64, m[14] as f64];
    let tx = -dot_f64(inv0, t);
    let ty = -dot_f64(inv1, t);
    let tz = -dot_f64(inv2, t);

    [
        inv0[0] as f32,
        inv1[0] as f32,
        inv2[0] as f32,
        0.0,
        inv0[1] as f32,
        inv1[1] as f32,
        inv2[1] as f32,
        0.0,
        inv0[2] as f32,
        inv1[2] as f32,
        inv2[2] as f32,
        0.0,
        tx as f32,
        ty as f32,
        tz as f32,
        1.0,
    ]
}

/// Computes automatic distance-based `VertexSkin` weights (up to 4 nearest bones per vertex).
pub fn auto_weights(sk: &Skeleton, positions: &[[f32; 3]]) -> Result<Vec<VertexSkin>, String> {
    let rest_world = sk.rest_world()?;
    if positions.is_empty() {
        return Ok(Vec::new());
    }
    if sk.bones.is_empty() {
        return Err("cannot compute auto_weights for empty skeleton".to_string());
    }
    if sk.bones.len() > (u16::MAX as usize) + 1 {
        return Err("skeleton exceeds u16 joint index capacity".to_string());
    }

    let segments: Vec<([f64; 3], [f64; 3])> = (0..sk.bones.len())
        .map(|i| {
            let a = to_f64_vec3(rest_world[i].t);
            let first_child = sk.bones.iter().position(|b| b.parent == Some(i));
            let b = match first_child {
                Some(c) => to_f64_vec3(rest_world[c].t),
                None => {
                    let dir = quat_rotate_f64(rest_world[i].r, [0.0, 0.1, 0.0]);
                    [a[0] + dir[0], a[1] + dir[1], a[2] + dir[2]]
                }
            };
            (a, b)
        })
        .collect();

    let mut out = Vec::with_capacity(positions.len());
    let mut dists = Vec::with_capacity(sk.bones.len());

    for &pos in positions {
        let p = to_f64_vec3(pos);
        dists.clear();
        for (bone_idx, &(a, b)) in segments.iter().enumerate() {
            let d = point_to_segment_dist(p, a, b);
            dists.push((d, bone_idx));
        }
        dists.sort_by(|lhs, rhs| lhs.0.total_cmp(&rhs.0).then_with(|| lhs.1.cmp(&rhs.1)));

        let count = dists.len().min(4);
        let mut raw = [0.0_f64; 4];
        let mut joints = [0_u16; 4];
        let mut sum = 0.0_f64;
        for k in 0..count {
            let (d, bone_idx) = dists[k];
            let denom = d + 1e-4;
            let w = 1.0 / (denom * denom);
            raw[k] = w;
            joints[k] = bone_idx as u16;
            sum += w;
        }

        let mut weights = [0.0_f32; 4];
        if sum > 0.0 && sum.is_finite() {
            for k in 0..count {
                weights[k] = (raw[k] / sum) as f32;
            }
        }
        out.push(VertexSkin { joints, weights });
    }

    Ok(out)
}

/// Applies linear blend skinning to `positions` using `pose_local` and `skins`.
pub fn skin_positions(
    sk: &Skeleton,
    pose_local: &[Trs],
    positions: &[[f32; 3]],
    skins: &[VertexSkin],
) -> Result<Vec<[f32; 3]>, String> {
    if skins.len() != positions.len() {
        return Err(format!(
            "skins length {} does not match positions length {}",
            skins.len(),
            positions.len()
        ));
    }
    let mats = sk.pose_matrices(pose_local)?;
    let mut out = Vec::with_capacity(positions.len());

    for (pos, skin) in positions.iter().zip(skins.iter()) {
        let mut acc = [0.0_f64; 3];
        let mut weight_sum = 0.0_f64;
        for k in 0..4 {
            let w = skin.weights[k] as f64;
            if w == 0.0 {
                continue;
            }
            let j = skin.joints[k] as usize;
            let Some(m) = mats.get(j) else {
                return Err(format!(
                    "joint index {} out of bounds for {} bones",
                    j,
                    mats.len()
                ));
            };
            let px = pos[0] as f64;
            let py = pos[1] as f64;
            let pz = pos[2] as f64;
            let mx = (m[0] as f64) * px + (m[4] as f64) * py + (m[8] as f64) * pz + (m[12] as f64);
            let my = (m[1] as f64) * px + (m[5] as f64) * py + (m[9] as f64) * pz + (m[13] as f64);
            let mz = (m[2] as f64) * px + (m[6] as f64) * py + (m[10] as f64) * pz + (m[14] as f64);
            acc[0] += w * mx;
            acc[1] += w * my;
            acc[2] += w * mz;
            weight_sum += w;
        }
        if weight_sum == 0.0 {
            out.push(*pos);
        } else {
            out.push([acc[0] as f32, acc[1] as f32, acc[2] as f32]);
        }
    }

    Ok(out)
}

/// Dual-quaternion skinning (Kavan et al. 2007). Same inputs/outputs/errors as `skin_positions`.
pub fn skin_positions_dqs(
    sk: &Skeleton,
    pose_local: &[Trs],
    positions: &[[f32; 3]],
    skins: &[VertexSkin],
) -> Result<Vec<[f32; 3]>, String> {
    if skins.len() != positions.len() {
        return Err(format!(
            "skins length {} does not match positions length {}",
            skins.len(),
            positions.len()
        ));
    }
    let mats = sk.pose_matrices(pose_local)?;
    let bone_dqs: Vec<([f64; 4], [f64; 4])> = mats.iter().map(mat4_to_dual_quat_f64).collect();
    let mut out = Vec::with_capacity(positions.len());

    for (pos, skin) in positions.iter().zip(skins.iter()) {
        let Some((br, bd)) = blend_dual_quat_for_vertex(skin, &bone_dqs)? else {
            out.push(*pos);
            continue;
        };
        let rotated = quat_rotate_unit_f64(br, to_f64_vec3(*pos));
        let trans = quat_mul_f64(bd, quat_conj_f64(br));
        out.push([
            (rotated[0] + 2.0 * trans[0]) as f32,
            (rotated[1] + 2.0 * trans[1]) as f32,
            (rotated[2] + 2.0 * trans[2]) as f32,
        ]);
    }

    Ok(out)
}

/// Skin normals: LBS → blend 3x3 upper-left of skinning matrices then normalize; DQS → rotate by blended normalized real quaternion. Output unit length (fallback to input normal if degenerate).
pub fn skin_normals(
    sk: &Skeleton,
    pose_local: &[Trs],
    normals: &[[f32; 3]],
    skins: &[VertexSkin],
    dqs: bool,
) -> Result<Vec<[f32; 3]>, String> {
    if skins.len() != normals.len() {
        return Err(format!(
            "skins length {} does not match normals length {}",
            skins.len(),
            normals.len()
        ));
    }
    let mats = sk.pose_matrices(pose_local)?;
    let mut out = Vec::with_capacity(normals.len());

    if dqs {
        let bone_dqs: Vec<([f64; 4], [f64; 4])> = mats.iter().map(mat4_to_dual_quat_f64).collect();
        for (norm, skin) in normals.iter().zip(skins.iter()) {
            let n64 = to_f64_vec3(*norm);
            let Some((br, _)) = blend_dual_quat_for_vertex(skin, &bone_dqs)? else {
                out.push(normalize_vec3_or_fallback(n64, *norm));
                continue;
            };
            let rotated = quat_rotate_unit_f64(br, n64);
            out.push(normalize_vec3_or_fallback(rotated, *norm));
        }
    } else {
        for (norm, skin) in normals.iter().zip(skins.iter()) {
            let nx = norm[0] as f64;
            let ny = norm[1] as f64;
            let nz = norm[2] as f64;
            let mut acc = [0.0_f64; 3];
            let mut weight_sum = 0.0_f64;
            for k in 0..4 {
                let w = skin.weights[k] as f64;
                if w == 0.0 {
                    continue;
                }
                let j = skin.joints[k] as usize;
                let Some(m) = mats.get(j) else {
                    return Err(format!(
                        "joint index {} out of bounds for {} bones",
                        j,
                        mats.len()
                    ));
                };
                let mx = (m[0] as f64) * nx + (m[4] as f64) * ny + (m[8] as f64) * nz;
                let my = (m[1] as f64) * nx + (m[5] as f64) * ny + (m[9] as f64) * nz;
                let mz = (m[2] as f64) * nx + (m[6] as f64) * ny + (m[10] as f64) * nz;
                acc[0] += w * mx;
                acc[1] += w * my;
                acc[2] += w * mz;
                weight_sum += w;
            }
            if weight_sum == 0.0 {
                out.push(normalize_vec3_or_fallback([nx, ny, nz], *norm));
            } else {
                out.push(normalize_vec3_or_fallback(acc, *norm));
            }
        }
    }

    Ok(out)
}
///
/// Preserves bone lengths within `1e-4`. If `target` is unreachable, stretches the chain
/// straight toward `target` and returns `false`. Returns `true` when the end effector is
/// within `tolerance` of `target`.
pub fn fabrik(chain: &mut [[f32; 3]], target: [f32; 3], tolerance: f32, max_iter: u32) -> bool {
    let n = chain.len();
    if n == 0 {
        return false;
    }
    let tgt = to_f64_vec3(target);
    let tol = tolerance.max(0.0) as f64;
    if n == 1 {
        return dist_f64(to_f64_vec3(chain[0]), tgt) <= tol;
    }

    let mut pts: Vec<[f64; 3]> = chain.iter().copied().map(to_f64_vec3).collect();
    let mut lengths = Vec::with_capacity(n - 1);
    let mut total_len = 0.0_f64;
    for i in 0..(n - 1) {
        let len = dist_f64(pts[i], pts[i + 1]);
        lengths.push(len);
        total_len += len;
    }

    let root = pts[0];
    let dist_to_target = dist_f64(root, tgt);

    if dist_to_target > total_len {
        let dir = if dist_to_target > 1e-24 {
            [
                (tgt[0] - root[0]) / dist_to_target,
                (tgt[1] - root[1]) / dist_to_target,
                (tgt[2] - root[2]) / dist_to_target,
            ]
        } else {
            [0.0, 1.0, 0.0]
        };
        for i in 0..(n - 1) {
            pts[i + 1] = [
                pts[i][0] + dir[0] * lengths[i],
                pts[i][1] + dir[1] * lengths[i],
                pts[i][2] + dir[2] * lengths[i],
            ];
        }
        for (dst, src) in chain.iter_mut().zip(pts.iter()) {
            *dst = [src[0] as f32, src[1] as f32, src[2] as f32];
        }
        return false;
    }

    if dist_f64(pts[n - 1], tgt) <= tol {
        return true;
    }

    for _ in 0..max_iter {
        // Forward reaching
        pts[n - 1] = tgt;
        for i in (0..(n - 1)).rev() {
            let r = dist_f64(pts[i + 1], pts[i]);
            pts[i] = if r > 1e-24 {
                let lambda = lengths[i] / r;
                [
                    pts[i + 1][0] + (pts[i][0] - pts[i + 1][0]) * lambda,
                    pts[i + 1][1] + (pts[i][1] - pts[i + 1][1]) * lambda,
                    pts[i + 1][2] + (pts[i][2] - pts[i + 1][2]) * lambda,
                ]
            } else {
                [pts[i + 1][0], pts[i + 1][1] - lengths[i], pts[i + 1][2]]
            };
        }

        // Backward reaching
        pts[0] = root;
        for i in 0..(n - 1) {
            let r = dist_f64(pts[i + 1], pts[i]);
            pts[i + 1] = if r > 1e-24 {
                let lambda = lengths[i] / r;
                [
                    pts[i][0] + (pts[i + 1][0] - pts[i][0]) * lambda,
                    pts[i][1] + (pts[i + 1][1] - pts[i][1]) * lambda,
                    pts[i][2] + (pts[i + 1][2] - pts[i][2]) * lambda,
                ]
            } else {
                [pts[i][0], pts[i][1] + lengths[i], pts[i][2]]
            };
        }

        if dist_f64(pts[n - 1], tgt) <= tol {
            break;
        }
    }

    for (dst, src) in chain.iter_mut().zip(pts.iter()) {
        *dst = [src[0] as f32, src[1] as f32, src[2] as f32];
    }
    dist_f64(pts[n - 1], tgt) <= tol
}

/// Angular limit applied to a joint during constrained FABRIK IK.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum JointLimit {
    /// No angular constraint.
    None,
    /// Restricts rotation to a signed angle range around `axis` in the plane orthogonal to `axis`.
    Hinge {
        axis: [f32; 3],
        min_rad: f32,
        max_rad: f32,
    },
    /// Restricts the segment direction to lie within `max_rad` radians of its reference direction.
    Cone { max_rad: f32 },
}

/// Solves FABRIK IK with per-joint angular limits applied during backward reaching.
///
/// Preserves bone lengths and keeps `chain[0]` fixed at its initial root position.
/// Returns `true` when the end effector finishes within `tolerance` of `target`.
pub fn fabrik_limited(
    chain: &mut [[f32; 3]],
    rest_dirs: &[[f32; 3]],
    limits: &[JointLimit],
    target: [f32; 3],
    tolerance: f32,
    max_iter: u32,
) -> bool {
    let n = chain.len();
    if n == 0 {
        return false;
    }
    let tgt = to_f64_vec3(target);
    let tol = tolerance.max(0.0) as f64;
    if n == 1 {
        return dist_f64(to_f64_vec3(chain[0]), tgt) <= tol;
    }

    let mut pts: Vec<[f64; 3]> = chain.iter().copied().map(to_f64_vec3).collect();
    let mut lens = Vec::with_capacity(n - 1);
    for i in 0..(n - 1) {
        lens.push(dist_f64(pts[i], pts[i + 1]));
    }
    let root = pts[0];
    let base_ref = rest_dirs
        .first()
        .and_then(|&d| normalize_vec3_f64(to_f64_vec3(d)))
        .or_else(|| {
            normalize_vec3_f64([
                pts[1][0] - pts[0][0],
                pts[1][1] - pts[0][1],
                pts[1][2] - pts[0][2],
            ])
        })
        .unwrap_or([0.0, 1.0, 0.0]);

    for _ in 0..max_iter {
        if dist_f64(pts[n - 1], tgt) <= tol {
            break;
        }

        // Forward reaching
        pts[n - 1] = tgt;
        for i in (0..(n - 1)).rev() {
            let r = dist_f64(pts[i + 1], pts[i]);
            pts[i] = if r > 1e-24 {
                let lambda = lens[i] / r;
                [
                    pts[i + 1][0] + (pts[i][0] - pts[i + 1][0]) * lambda,
                    pts[i + 1][1] + (pts[i][1] - pts[i + 1][1]) * lambda,
                    pts[i + 1][2] + (pts[i][2] - pts[i + 1][2]) * lambda,
                ]
            } else {
                [pts[i + 1][0], pts[i + 1][1] - lens[i], pts[i + 1][2]]
            };
        }

        // Backward reaching with angular limits
        pts[0] = root;
        for i in 0..(n - 1) {
            let ref_dir = if i == 0 {
                base_ref
            } else {
                normalize_vec3_f64([
                    pts[i][0] - pts[i - 1][0],
                    pts[i][1] - pts[i - 1][1],
                    pts[i][2] - pts[i - 1][2],
                ])
                .or_else(|| {
                    rest_dirs
                        .get(i)
                        .and_then(|&d| normalize_vec3_f64(to_f64_vec3(d)))
                })
                .unwrap_or(base_ref)
            };

            let raw_dir = normalize_vec3_f64([
                pts[i + 1][0] - pts[i][0],
                pts[i + 1][1] - pts[i][1],
                pts[i + 1][2] - pts[i][2],
            ])
            .unwrap_or(ref_dir);

            let limit = limits.get(i).copied().unwrap_or(JointLimit::None);
            let dir = apply_joint_limit(raw_dir, ref_dir, limit);

            pts[i + 1] = [
                pts[i][0] + dir[0] * lens[i],
                pts[i][1] + dir[1] * lens[i],
                pts[i][2] + dir[2] * lens[i],
            ];
        }
    }

    for (dst, src) in chain.iter_mut().zip(pts.iter()) {
        *dst = [src[0] as f32, src[1] as f32, src[2] as f32];
    }
    dist_f64(pts[n - 1], tgt) <= tol
}

fn apply_joint_limit(dir: [f64; 3], ref_dir: [f64; 3], limit: JointLimit) -> [f64; 3] {
    match limit {
        JointLimit::None => dir,
        JointLimit::Cone { max_rad } => {
            let m = max_rad.clamp(0.0, std::f32::consts::PI) as f64;
            let dot = dot_f64(ref_dir, dir).clamp(-1.0, 1.0);
            let cos_m = m.cos();
            if dot < cos_m {
                let sin_m = m.sin();
                let perp = [
                    dir[0] - ref_dir[0] * dot,
                    dir[1] - ref_dir[1] * dot,
                    dir[2] - ref_dir[2] * dot,
                ];
                let ortho = if dot_f64(perp, perp) > 1e-12 {
                    normalize_vec3_f64(perp).unwrap_or_else(|| any_ortho_unit_f64(ref_dir))
                } else {
                    any_ortho_unit_f64(ref_dir)
                };
                [
                    ref_dir[0] * cos_m + ortho[0] * sin_m,
                    ref_dir[1] * cos_m + ortho[1] * sin_m,
                    ref_dir[2] * cos_m + ortho[2] * sin_m,
                ]
            } else {
                dir
            }
        }
        JointLimit::Hinge {
            axis,
            min_rad,
            max_rad,
        } => {
            let Some(ax) = normalize_vec3_f64(to_f64_vec3(axis)) else {
                return dir;
            };
            let d_ref = dot_f64(ref_dir, ax);
            let ref_proj = [
                ref_dir[0] - ax[0] * d_ref,
                ref_dir[1] - ax[1] * d_ref,
                ref_dir[2] - ax[2] * d_ref,
            ];
            let d_dir = dot_f64(dir, ax);
            let dir_proj = [
                dir[0] - ax[0] * d_dir,
                dir[1] - ax[1] * d_dir,
                dir[2] - ax[2] * d_dir,
            ];
            let (Some(ref_p), Some(dir_p)) = (
                normalize_vec3_f64(ref_proj),
                normalize_vec3_f64(dir_proj),
            ) else {
                return dir;
            };
            let sin_a = dot_f64(ax, cross_f64(ref_p, dir_p));
            let cos_a = dot_f64(ref_p, dir_p).clamp(-1.0, 1.0);
            let ang = sin_a.atan2(cos_a);
            let lo = min_rad.min(max_rad) as f64;
            let hi = min_rad.max(max_rad) as f64;
            rotate_rodrigues_f64(ref_p, ax, ang.clamp(lo, hi))
        }
    }
}

fn normalize_vec3_f64(v: [f64; 3]) -> Option<[f64; 3]> {
    let len_sq = dot_f64(v, v);
    if !len_sq.is_finite() || len_sq <= 1e-24 {
        return None;
    }
    let inv = 1.0 / len_sq.sqrt();
    Some([v[0] * inv, v[1] * inv, v[2] * inv])
}

fn any_ortho_unit_f64(v: [f64; 3]) -> [f64; 3] {
    let basis = if v[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    normalize_vec3_f64(cross_f64(v, basis)).unwrap_or([0.0, 0.0, 1.0])
}

fn rotate_rodrigues_f64(v: [f64; 3], k: [f64; 3], theta: f64) -> [f64; 3] {
    let cos_t = theta.cos();
    let sin_t = theta.sin();
    let k_cross_v = cross_f64(k, v);
    let k_dot_v = dot_f64(k, v);
    [
        v[0] * cos_t + k_cross_v[0] * sin_t + k[0] * k_dot_v * (1.0 - cos_t),
        v[1] * cos_t + k_cross_v[1] * sin_t + k[1] * k_dot_v * (1.0 - cos_t),
        v[2] * cos_t + k_cross_v[2] * sin_t + k[2] * k_dot_v * (1.0 - cos_t),
    ]
}

fn to_f64_vec3(v: [f32; 3]) -> [f64; 3] {
    [v[0] as f64, v[1] as f64, v[2] as f64]
}

fn dot_f64(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross_f64(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dist_f64(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn normalize_quat_f64(q: [f32; 4]) -> [f64; 4] {
    let q64 = [q[0] as f64, q[1] as f64, q[2] as f64, q[3] as f64];
    let len_sq = q64[0] * q64[0] + q64[1] * q64[1] + q64[2] * q64[2] + q64[3] * q64[3];
    if !len_sq.is_finite() || len_sq <= 1e-24 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let inv = 1.0 / len_sq.sqrt();
    [q64[0] * inv, q64[1] * inv, q64[2] * inv, q64[3] * inv]
}

fn quat_rotate_f64(q: [f32; 4], v: [f64; 3]) -> [f64; 3] {
    quat_rotate_unit_f64(normalize_quat_f64(q), v)
}

fn quat_rotate_unit_f64(q: [f64; 4], v: [f64; 3]) -> [f64; 3] {
    let u = [q[0], q[1], q[2]];
    let w = q[3];
    let uv = cross_f64(u, v);
    let t = [2.0 * uv[0], 2.0 * uv[1], 2.0 * uv[2]];
    let uxt = cross_f64(u, t);
    [
        v[0] + w * t[0] + uxt[0],
        v[1] + w * t[1] + uxt[1],
        v[2] + w * t[2] + uxt[2],
    ]
}

fn quat_mul_f64(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

fn quat_conj_f64(q: [f64; 4]) -> [f64; 4] {
    [-q[0], -q[1], -q[2], q[3]]
}

fn normalize_quat64(q: [f64; 4]) -> [f64; 4] {
    let len_sq = q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3];
    if !len_sq.is_finite() || len_sq <= 1e-24 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let inv = 1.0 / len_sq.sqrt();
    [q[0] * inv, q[1] * inv, q[2] * inv, q[3] * inv]
}

fn normalize_vec3_or_fallback(v: [f64; 3], fallback: [f32; 3]) -> [f32; 3] {
    let len_sq = dot_f64(v, v);
    if !len_sq.is_finite() || len_sq < 1e-16 {
        return fallback;
    }
    let inv = 1.0 / len_sq.sqrt();
    [(v[0] * inv) as f32, (v[1] * inv) as f32, (v[2] * inv) as f32]
}

fn mat4_to_unit_quat_f64(m: &[f32; 16]) -> [f64; 4] {
    let normalize_col = |x: f64, y: f64, z: f64| -> Option<[f64; 3]> {
        let len_sq = x * x + y * y + z * z;
        if !len_sq.is_finite() || len_sq <= 1e-24 {
            return None;
        }
        let inv = 1.0 / len_sq.sqrt();
        Some([x * inv, y * inv, z * inv])
    };

    let (Some(c0), Some(c1), Some(c2)) = (
        normalize_col(m[0] as f64, m[1] as f64, m[2] as f64),
        normalize_col(m[4] as f64, m[5] as f64, m[6] as f64),
        normalize_col(m[8] as f64, m[9] as f64, m[10] as f64),
    ) else {
        return [0.0, 0.0, 0.0, 1.0];
    };

    let (r00, r10, r20) = (c0[0], c0[1], c0[2]);
    let (r01, r11, r21) = (c1[0], c1[1], c1[2]);
    let (r02, r12, r22) = (c2[0], c2[1], c2[2]);

    let trace = r00 + r11 + r22;
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [(r21 - r12) / s, (r02 - r20) / s, (r10 - r01) / s, 0.25 * s]
    } else if r00 > r11 && r00 > r22 {
        let s = (1.0 + r00 - r11 - r22).sqrt() * 2.0;
        [0.25 * s, (r01 + r10) / s, (r02 + r20) / s, (r21 - r12) / s]
    } else if r11 > r22 {
        let s = (1.0 + r11 - r00 - r22).sqrt() * 2.0;
        [(r01 + r10) / s, 0.25 * s, (r12 + r21) / s, (r02 - r20) / s]
    } else {
        let s = (1.0 + r22 - r00 - r11).sqrt() * 2.0;
        [(r02 + r20) / s, (r12 + r21) / s, 0.25 * s, (r10 - r01) / s]
    };

    normalize_quat64(q)
}

fn mat4_to_dual_quat_f64(m: &[f32; 16]) -> ([f64; 4], [f64; 4]) {
    let qr = mat4_to_unit_quat_f64(m);
    let t_quat = [m[12] as f64, m[13] as f64, m[14] as f64, 0.0];
    let prod = quat_mul_f64(t_quat, qr);
    let qd = [0.5 * prod[0], 0.5 * prod[1], 0.5 * prod[2], 0.5 * prod[3]];
    (qr, qd)
}

fn blend_dual_quat_for_vertex(
    skin: &VertexSkin,
    bone_dqs: &[([f64; 4], [f64; 4])],
) -> Result<Option<([f64; 4], [f64; 4])>, String> {
    let mut pivot_joint: Option<(usize, f64)> = None;
    for k in 0..4 {
        let w = skin.weights[k] as f64;
        if w == 0.0 {
            continue;
        }
        let j = skin.joints[k] as usize;
        if j >= bone_dqs.len() {
            return Err(format!(
                "joint index {} out of bounds for {} bones",
                j,
                bone_dqs.len()
            ));
        }
        if w > 0.0 {
            match pivot_joint {
                None => pivot_joint = Some((j, w)),
                Some((_, best_w)) if w > best_w => pivot_joint = Some((j, w)),
                _ => {}
            }
        }
    }

    let Some((pivot_idx, _)) = pivot_joint else {
        return Ok(None);
    };
    let q0 = bone_dqs[pivot_idx].0;

    let mut br = [0.0_f64; 4];
    let mut bd = [0.0_f64; 4];
    for k in 0..4 {
        let w = skin.weights[k] as f64;
        if w <= 0.0 {
            continue;
        }
        let (mut qr, mut qd) = bone_dqs[skin.joints[k] as usize];
        let dot = q0[0] * qr[0] + q0[1] * qr[1] + q0[2] * qr[2] + q0[3] * qr[3];
        if dot < 0.0 {
            qr = [-qr[0], -qr[1], -qr[2], -qr[3]];
            qd = [-qd[0], -qd[1], -qd[2], -qd[3]];
        }
        for i in 0..4 {
            br[i] += w * qr[i];
            bd[i] += w * qd[i];
        }
    }

    let len = (br[0] * br[0] + br[1] * br[1] + br[2] * br[2] + br[3] * br[3]).sqrt();
    if !len.is_finite() || len < 1e-8 {
        return Ok(None);
    }
    let inv = 1.0 / len;
    for i in 0..4 {
        br[i] *= inv;
        bd[i] *= inv;
    }
    Ok(Some((br, bd)))
}

fn point_to_segment_dist(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ap = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    let len_sq = dot_f64(ab, ab);
    let t = if len_sq <= 1e-24 {
        0.0
    } else {
        (dot_f64(ap, ab) / len_sq).clamp(0.0, 1.0)
    };
    let closest = [a[0] + t * ab[0], a[1] + t * ab[1], a[2] + t * ab[2]];
    dist_f64(p, closest)
}

#[cfg(test)]
mod tests {
    use super::{
        auto_weights, fabrik, fabrik_limited, mat4_inverse_affine, mat4_mul, skin_normals,
        skin_positions, skin_positions_dqs, trs_to_mat4, Bone, JointLimit, Skeleton, VertexSkin,
    };
    use crate::constraints::Trs;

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

    fn two_bone_skeleton() -> Skeleton {
        Skeleton {
            bones: vec![
                Bone {
                    name: "root".to_string(),
                    parent: None,
                    rest: Trs::identity(),
                },
                Bone {
                    name: "child".to_string(),
                    parent: Some(0),
                    rest: Trs {
                        t: [0.0, 2.0, 0.0],
                        ..Trs::identity()
                    },
                },
            ],
        }
    }

    #[test]
    fn rest_pose_skinning_leaves_positions_unchanged() {
        let sk = two_bone_skeleton();
        let positions = [[1.0, 0.5, -0.5], [0.0, 2.5, 1.0], [-2.0, 3.0, 0.0]];
        let skins = auto_weights(&sk, &positions).expect("auto_weights should succeed");
        let pose = [sk.bones[0].rest, sk.bones[1].rest];
        let deformed = skin_positions(&sk, &pose, &positions, &skins).expect("skin_positions");
        for (a, b) in deformed.iter().zip(positions.iter()) {
            assert_vec3_near(*a, *b, 1e-4);
        }
    }

    #[test]
    fn rotating_child_bone_90_deg_moves_weighted_vertex() {
        let sk = two_bone_skeleton();
        // Vertex at [1.0, 2.0, 0.0], which is [1.0, 0.0, 0.0] relative to child at [0, 2, 0].
        let positions = [[1.0, 2.0, 0.0]];
        let skins = [VertexSkin {
            joints: [1, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
        }];
        let s = std::f32::consts::FRAC_1_SQRT_2;
        let pose = [
            sk.bones[0].rest,
            Trs {
                t: [0.0, 2.0, 0.0],
                r: [0.0, 0.0, s, s], // +90 deg around Z
                s: [1.0, 1.0, 1.0],
            },
        ];
        let deformed = skin_positions(&sk, &pose, &positions, &skins).expect("skin_positions");
        // Local [1, 0, 0] rotated +90 deg around Z -> [0, 1, 0], plus child origin [0, 2, 0] -> [0, 3, 0].
        assert_vec3_near(deformed[0], [0.0, 3.0, 0.0], 1e-4);
    }

    #[test]
    fn auto_weights_sum_to_one_sorted_and_nearest_wins() {
        let sk = Skeleton {
            bones: vec![
                Bone {
                    name: "b0".to_string(),
                    parent: None,
                    rest: Trs::identity(),
                },
                Bone {
                    name: "b1".to_string(),
                    parent: Some(0),
                    rest: Trs {
                        t: [0.0, 2.0, 0.0],
                        ..Trs::identity()
                    },
                },
                Bone {
                    name: "b2".to_string(),
                    parent: None,
                    rest: Trs {
                        t: [10.0, 0.0, 0.0],
                        ..Trs::identity()
                    },
                },
            ],
        };
        let positions = [[10.0, 0.05, 0.0], [0.0, 1.0, 0.0]];
        let skins = auto_weights(&sk, &positions).expect("auto_weights");
        for skin in &skins {
            let sum: f32 = skin.weights.iter().sum();
            assert!((sum - 1.0).abs() <= 1e-5, "weights sum was {}", sum);
            for w in skin.weights.windows(2) {
                assert!(w[0] >= w[1], "weights not sorted descending: {:?}", skin.weights);
            }
        }
        // Vertex at b2's segment gets b2 (index 2) as top weight.
        assert_eq!(skins[0].joints[0], 2);
        // Vertex at [0, 1, 0] lies directly on b0's segment [0,0,0]->[0,2,0].
        assert_eq!(skins[1].joints[0], 0);
    }

    #[test]
    fn fabrik_reachable_preserves_lengths_and_reaches_target() {
        let mut chain = [[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 2.0, 0.0]];
        let target = [1.2, 1.1, 0.3];
        let reached = fabrik(&mut chain, target, 1e-3, 64);
        assert!(reached);
        let end = chain[2];
        let err = ((end[0] - target[0]).powi(2)
            + (end[1] - target[1]).powi(2)
            + (end[2] - target[2]).powi(2))
        .sqrt();
        assert!(err <= 1e-3, "end effector error {}", err);
        assert_vec3_near(chain[0], [0.0, 0.0, 0.0], 1e-6);
        for i in 0..2 {
            let len = ((chain[i + 1][0] - chain[i][0]).powi(2)
                + (chain[i + 1][1] - chain[i][1]).powi(2)
                + (chain[i + 1][2] - chain[i][2]).powi(2))
            .sqrt();
            assert!((len - 1.0).abs() <= 1e-4, "bone {} length {}", i, len);
        }
    }

    #[test]
    fn fabrik_unreachable_returns_false_and_stretches_straight() {
        let mut chain = [[0.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 2.0, 0.0]];
        let target = [5.0, 0.0, 0.0];
        let reached = fabrik(&mut chain, target, 1e-3, 32);
        assert!(!reached);
        assert_vec3_near(chain[0], [0.0, 0.0, 0.0], 1e-6);
        assert_vec3_near(chain[1], [1.0, 0.0, 0.0], 1e-4);
        assert_vec3_near(chain[2], [2.0, 0.0, 0.0], 1e-4);
    }

    #[test]
    fn mat4_inverse_affine_times_m_is_identity() {
        let trs = Trs {
            t: [3.0, -4.5, 2.25],
            r: [0.2, -0.4, 0.6, 0.66332495],
            s: [2.0, 0.5, 1.5],
        };
        let m = trs_to_mat4(&trs);
        let inv = mat4_inverse_affine(&m);
        let prod = mat4_mul(&inv, &m);
        let id = [
            1.0, 0.0, 0.0, 0.0, //
            0.0, 1.0, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            0.0, 0.0, 0.0, 1.0,
        ];
        for (i, (a, b)) in prod.iter().zip(id.iter()).enumerate() {
            assert!((a - b).abs() <= 1e-4, "entry {} mismatch: {} vs {}", i, a, b);
        }
    }

    #[test]
    fn bad_pose_length_returns_err() {
        let sk = two_bone_skeleton();
        assert!(sk.pose_matrices(&[Trs::identity()]).is_err());
        assert!(skin_positions(&sk, &[Trs::identity()], &[], &[]).is_err());
    }

    #[test]
    fn dqs_matches_lbs_for_single_bone_rigid_motion() {
        let sk = Skeleton {
            bones: vec![Bone {
                name: "root".to_string(),
                parent: None,
                rest: Trs::identity(),
            }],
        };
        let s = std::f32::consts::FRAC_1_SQRT_2;
        let pose = [Trs {
            t: [0.0, 1.0, 0.0],
            r: [s, 0.0, 0.0, s], // 90 deg about X
            s: [1.0, 1.0, 1.0],
        }];
        let positions = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 2.0, 0.0],
            [0.0, 0.0, -3.0],
            [1.25, -0.5, 2.5],
            [-2.0, 1.5, 0.75],
            [0.3, -1.7, -0.9],
            [4.0, 2.0, 1.0],
            [-0.8, -2.2, 3.1],
            [0.125, 0.625, -1.375],
        ];
        let skins = vec![
            VertexSkin {
                joints: [0, 0, 0, 0],
                weights: [1.0, 0.0, 0.0, 0.0],
            };
            positions.len()
        ];
        let lbs = skin_positions(&sk, &pose, &positions, &skins).expect("lbs");
        let dqs = skin_positions_dqs(&sk, &pose, &positions, &skins).expect("dqs");
        for (a, b) in dqs.iter().zip(lbs.iter()) {
            assert_vec3_near(*a, *b, 1e-4);
        }
    }

    #[test]
    fn dqs_preserves_volume_under_180_twist() {
        let sk = Skeleton {
            bones: vec![
                Bone {
                    name: "a".to_string(),
                    parent: None,
                    rest: Trs::identity(),
                },
                Bone {
                    name: "b".to_string(),
                    parent: Some(0),
                    rest: Trs {
                        t: [0.0, 0.0, 1.0],
                        ..Trs::identity()
                    },
                },
            ],
        };
        let pose = [
            Trs::identity(),
            Trs {
                t: [0.0, 0.0, 1.0],
                r: [0.0, 0.0, 1.0, 0.0], // 180 deg about Z
                s: [1.0, 1.0, 1.0],
            },
        ];
        let n_verts = 12;
        let mut positions = Vec::with_capacity(n_verts);
        for i in 0..n_verts {
            let angle = (i as f32) * std::f32::consts::TAU / (n_verts as f32);
            positions.push([angle.cos(), angle.sin(), 1.0]);
        }
        let skins = vec![
            VertexSkin {
                joints: [0, 1, 0, 0],
                weights: [0.5, 0.5, 0.0, 0.0],
            };
            n_verts
        ];
        let lbs = skin_positions(&sk, &pose, &positions, &skins).expect("lbs");
        let dqs = skin_positions_dqs(&sk, &pose, &positions, &skins).expect("dqs");
        for (p_lbs, p_dqs) in lbs.iter().zip(dqs.iter()) {
            let r_lbs = (p_lbs[0] * p_lbs[0] + p_lbs[1] * p_lbs[1]).sqrt();
            let r_dqs = (p_dqs[0] * p_dqs[0] + p_dqs[1] * p_dqs[1]).sqrt();
            assert!(r_lbs < 0.1, "expected LBS collapse, got radius {}", r_lbs);
            assert!(
                (0.95..=1.05).contains(&r_dqs),
                "expected DQS radius in [0.95, 1.05], got {}",
                r_dqs
            );
        }
    }

    #[test]
    fn skin_normals_unit_and_rotated() {
        let sk = Skeleton {
            bones: vec![Bone {
                name: "root".to_string(),
                parent: None,
                rest: Trs::identity(),
            }],
        };
        let s = std::f32::consts::FRAC_1_SQRT_2;
        let pose = [Trs {
            t: [2.0, -3.0, 5.0],
            r: [0.0, 0.0, s, s], // +90 deg about Z
            s: [1.0, 1.0, 1.0],
        }];
        let normals = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 1.0]];
        let skins = vec![
            VertexSkin {
                joints: [0, 0, 0, 0],
                weights: [1.0, 0.0, 0.0, 0.0],
            };
            normals.len()
        ];
        for dqs in [false, true] {
            let out = skin_normals(&sk, &pose, &normals, &skins, dqs).expect("skin_normals");
            assert_vec3_near(out[0], [0.0, 1.0, 0.0], 1e-4);
            for n in &out {
                let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                assert!((len - 1.0).abs() <= 1e-4, "non-unit normal len {}", len);
            }
        }
    }

    #[test]
    fn dqs_errors_on_length_mismatch() {
        let sk = two_bone_skeleton();
        let pose = [sk.bones[0].rest, sk.bones[1].rest];
        let positions = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
        let one_skin = [VertexSkin {
            joints: [0, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
        }];
        assert!(skin_positions_dqs(&sk, &pose, &positions, &one_skin).is_err());
        assert!(skin_normals(&sk, &pose, &positions, &one_skin, true).is_err());
        assert!(skin_normals(&sk, &pose, &positions, &one_skin, false).is_err());

        // Bad pose length
        assert!(skin_positions_dqs(&sk, &[Trs::identity()], &[], &[]).is_err());
        assert!(skin_normals(&sk, &[Trs::identity()], &[], &[], true).is_err());

        // Out-of-bounds joint index
        let bad_skin = [VertexSkin {
            joints: [99, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
        }];
        assert!(skin_positions_dqs(&sk, &pose, &[[0.0, 0.0, 0.0]], &bad_skin).is_err());
        assert!(skin_normals(&sk, &pose, &[[0.0, 1.0, 0.0]], &bad_skin, true).is_err());
    }

    #[test]
    fn fabrik_limited_cone_clamps_angle() {
        let mut chain = [[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, 2.0]];
        let rest_dirs = [[0.0, 0.0, 1.0], [0.0, 0.0, 1.0]];
        let limits = [JointLimit::None, JointLimit::Cone { max_rad: 0.3 }];
        let target = [2.0, 0.0, 1.0];
        fabrik_limited(&mut chain, &rest_dirs, &limits, target, 1e-3, 64);

        let seg0 = [
            chain[1][0] - chain[0][0],
            chain[1][1] - chain[0][1],
            chain[1][2] - chain[0][2],
        ];
        let seg1 = [
            chain[2][0] - chain[1][0],
            chain[2][1] - chain[1][1],
            chain[2][2] - chain[1][2],
        ];
        let len0 = (seg0[0] * seg0[0] + seg0[1] * seg0[1] + seg0[2] * seg0[2]).sqrt();
        let len1 = (seg1[0] * seg1[0] + seg1[1] * seg1[1] + seg1[2] * seg1[2]).sqrt();
        assert!((len0 - 1.0).abs() <= 1e-4, "seg0 len {}", len0);
        assert!((len1 - 1.0).abs() <= 1e-4, "seg1 len {}", len1);

        let dot = ((seg0[0] * seg1[0] + seg0[1] * seg1[1] + seg0[2] * seg1[2]) / (len0 * len1))
            .clamp(-1.0, 1.0);
        let angle = dot.acos();
        assert!(angle <= 0.3 + 1e-3, "cone angle {} exceeded 0.3", angle);
    }

    #[test]
    fn fabrik_limited_hinge_stays_in_plane_and_range() {
        let mut chain = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]];
        let rest_dirs = [[1.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
        let limits = [
            JointLimit::None,
            JointLimit::Hinge {
                axis: [0.0, 0.0, 1.0],
                min_rad: 0.0,
                max_rad: 1.0,
            },
        ];
        let target = [1.0, -1.0, 0.8];
        fabrik_limited(&mut chain, &rest_dirs, &limits, target, 1e-3, 64);

        let seg0 = [
            chain[1][0] - chain[0][0],
            chain[1][1] - chain[0][1],
            0.0,
        ];
        let seg1 = [
            chain[2][0] - chain[1][0],
            chain[2][1] - chain[1][1],
            chain[2][2] - chain[1][2],
        ];
        assert!(seg1[2].abs() < 1e-4, "seg1 left XY plane: z={}", seg1[2]);

        let len0 = (seg0[0] * seg0[0] + seg0[1] * seg0[1]).sqrt();
        let len1 = (seg1[0] * seg1[0] + seg1[1] * seg1[1]).sqrt();
        assert!((len1 - 1.0).abs() <= 1e-4, "seg1 len {}", len1);
        let r0 = [seg0[0] / len0, seg0[1] / len0];
        let r1 = [seg1[0] / len1, seg1[1] / len1];
        let sin_a = r0[0] * r1[1] - r0[1] * r1[0];
        let cos_a = (r0[0] * r1[0] + r0[1] * r1[1]).clamp(-1.0, 1.0);
        let ang = sin_a.atan2(cos_a);
        assert!(
            (-1e-4..=1.0 + 1e-4).contains(&ang),
            "hinge angle {} out of [0.0, 1.0]",
            ang
        );
    }
}
