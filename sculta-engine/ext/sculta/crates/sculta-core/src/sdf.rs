//! Composable SDF sculpting kernel meshed via Surface Nets with optional QEF sharp placement.

use crate::invariants::MeshInvariants;
use crate::math::Vec3;
use crate::mesh::PolyMesh;
use smallvec::smallvec;

const MAX_NODES: usize = 512;
const MAX_AXIS_SAMPLES: usize = 400;
const MAX_TOTAL_CORNERS: usize = 16_000_000;
const MAX_THREADS: usize = 8;
const COARSE_STRIDE: usize = 4;
const COARSE_CULL_FACTOR: f64 = 1.8;
const QEF_TIKHONOV: f64 = 1e-3;

/// Composable signed distance field node (negative inside, positive outside).
#[derive(Debug, Clone, PartialEq)]
pub enum SdfNode {
    Sphere { c: [f64; 3], r: f64 },
    Box { c: [f64; 3], half: [f64; 3] },
    RoundBox { c: [f64; 3], half: [f64; 3], r: f64 },
    Capsule { a: [f64; 3], b: [f64; 3], r: f64 },
    Cylinder { c: [f64; 3], r: f64, h: f64 },
    Torus { c: [f64; 3], major: f64, minor: f64 },
    Cone { c: [f64; 3], r: f64, h: f64 },
    Ellipsoid { c: [f64; 3], radii: [f64; 3] },
    Union(Box<SdfNode>, Box<SdfNode>),
    Subtract(Box<SdfNode>, Box<SdfNode>),
    Intersect(Box<SdfNode>, Box<SdfNode>),
    SmoothUnion(Box<SdfNode>, Box<SdfNode>, f64),
    SmoothSubtract(Box<SdfNode>, Box<SdfNode>, f64),
    SmoothIntersect(Box<SdfNode>, Box<SdfNode>, f64),
    Shell(Box<SdfNode>, f64),
    Offset(Box<SdfNode>, f64),
    Translate(Box<SdfNode>, [f64; 3]),
    Twist(Box<SdfNode>, f64),
    Bend(Box<SdfNode>, f64),
    MirrorX(Box<SdfNode>),
    NoiseDisplace(Box<SdfNode>, f64, f64, u32),
}

impl Drop for SdfNode {
    fn drop(&mut self) {
        let mut stack: Vec<SdfNode> = Vec::new();
        let dummy = || SdfNode::Sphere {
            c: [0.0; 3],
            r: 0.0,
        };
        let take_children = |node: &mut SdfNode, out: &mut Vec<SdfNode>| match node {
            SdfNode::Union(a, b)
            | SdfNode::Subtract(a, b)
            | SdfNode::Intersect(a, b)
            | SdfNode::SmoothUnion(a, b, _)
            | SdfNode::SmoothSubtract(a, b, _)
            | SdfNode::SmoothIntersect(a, b, _) => {
                out.push(std::mem::replace(a.as_mut(), dummy()));
                out.push(std::mem::replace(b.as_mut(), dummy()));
            }
            SdfNode::Shell(a, _)
            | SdfNode::Offset(a, _)
            | SdfNode::Translate(a, _)
            | SdfNode::Twist(a, _)
            | SdfNode::Bend(a, _)
            | SdfNode::MirrorX(a)
            | SdfNode::NoiseDisplace(a, _, _, _) => {
                out.push(std::mem::replace(a.as_mut(), dummy()));
            }
            _ => {}
        };
        take_children(self, &mut stack);
        while let Some(mut child) = stack.pop() {
            take_children(&mut child, &mut stack);
        }
    }
}

/// Meshing options for [`make_sdf`].
pub struct SdfMeshOpts {
    pub voxel: f64,
    pub min: [f64; 3],
    pub max: [f64; 3],
    /// Crease angle threshold in degrees for QEF sharp-feature placement (`0` = smooth).
    pub sharp_deg: f64,
    /// `0` = off; otherwise `(0, 1)` passed to [`crate::ops::decimate_mesh`].
    pub decimate_ratio: f64,
    pub op_id: u32,
}

#[inline]
fn smin(a: f64, b: f64, k: f64) -> f64 {
    if !k.is_finite() || k <= 0.0 {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

#[inline]
fn smax(a: f64, b: f64, k: f64) -> f64 {
    -smin(-a, -b, k)
}

#[inline]
fn hash3(x: i64, y: i64, z: i64, seed: u32) -> f64 {
    let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= (y as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= (z as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= (seed as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    // Map top 53 bits to [-1.0, 1.0].
    let u = ((h >> 11) as f64) * (1.0 / ((1u64 << 53) as f64));
    u * 2.0 - 1.0
}

#[inline]
fn smoothstep(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// Deterministic hash-based trilinear value noise in `[-1, 1]`.
fn value_noise3(p: Vec3, seed: u32) -> f64 {
    let fx = p.x.floor();
    let fy = p.y.floor();
    let fz = p.z.floor();
    let ix = fx as i64;
    let iy = fy as i64;
    let iz = fz as i64;
    let ix1 = ix.wrapping_add(1);
    let iy1 = iy.wrapping_add(1);
    let iz1 = iz.wrapping_add(1);
    let u = smoothstep(p.x - fx);
    let v = smoothstep(p.y - fy);
    let w = smoothstep(p.z - fz);

    let c000 = hash3(ix, iy, iz, seed);
    let c100 = hash3(ix1, iy, iz, seed);
    let c010 = hash3(ix, iy1, iz, seed);
    let c110 = hash3(ix1, iy1, iz, seed);
    let c001 = hash3(ix, iy, iz1, seed);
    let c101 = hash3(ix1, iy, iz1, seed);
    let c011 = hash3(ix, iy1, iz1, seed);
    let c111 = hash3(ix1, iy1, iz1, seed);

    let x00 = lerp(c000, c100, u);
    let x10 = lerp(c010, c110, u);
    let x01 = lerp(c001, c101, u);
    let x11 = lerp(c011, c111, u);

    let y0 = lerp(x00, x10, v);
    let y1 = lerp(x01, x11, v);

    lerp(y0, y1, w)
}

#[inline]
fn all_finite3(v: [f64; 3]) -> bool {
    v[0].is_finite() && v[1].is_finite() && v[2].is_finite()
}

#[inline]
fn sd_box_local(p: Vec3, half: [f64; 3]) -> f64 {
    let qx = p.x.abs() - half[0];
    let qy = p.y.abs() - half[1];
    let qz = p.z.abs() - half[2];
    let out = Vec3::new(qx.max(0.0), qy.max(0.0), qz.max(0.0)).len();
    let inside = qx.max(qy.max(qz)).min(0.0);
    out + inside
}

impl SdfNode {
    /// Evaluate the signed distance at `p` (negative inside).
    pub fn eval(&self, p: Vec3) -> f64 {
        match *self {
            SdfNode::Sphere { c, r } => {
                (p - Vec3::new(c[0], c[1], c[2])).len() - r
            }
            SdfNode::Box { c, half } => {
                sd_box_local(p - Vec3::new(c[0], c[1], c[2]), half)
            }
            SdfNode::RoundBox { c, half, r } => {
                let inner = [
                    (half[0] - r).max(0.0),
                    (half[1] - r).max(0.0),
                    (half[2] - r).max(0.0),
                ];
                sd_box_local(p - Vec3::new(c[0], c[1], c[2]), inner) - r
            }
            SdfNode::Capsule { a, b, r } => {
                let va = Vec3::new(a[0], a[1], a[2]);
                let vb = Vec3::new(b[0], b[1], b[2]);
                let pa = p - va;
                let ba = vb - va;
                let denom = ba.dot(ba);
                let h = if denom > 0.0 {
                    (pa.dot(ba) / denom).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                (pa - ba * h).len() - r
            }
            SdfNode::Cylinder { c, r, h } => {
                let dr = (p.x - c[0]).hypot(p.y - c[1]) - r;
                let dz = (p.z - c[2]).abs() - h;
                dr.max(dz).min(0.0) + dr.max(0.0).hypot(dz.max(0.0))
            }
            SdfNode::Torus { c, major, minor } => {
                let qr = (p.x - c[0]).hypot(p.y - c[1]) - major;
                let qz = p.z - c[2];
                qr.hypot(qz) - minor
            }
            SdfNode::Cone { c, r, h } => {
                // Z axis, apex up: base radius r at c.z - h/2, apex at c.z + h/2.
                let qr = (p.x - c[0]).hypot(p.y - c[1]);
                let qz = (p.z - c[2]) - 0.5 * h; // apex at 0, base at -h
                // Distance to base cap segment (0, -h) -> (r, -h).
                let br = qr - qr.min(r);
                let bz = qz + h;
                let d_base_sq = br * br + bz * bz;
                // Distance to slant segment (r, -h) -> (0, 0).
                let ex = -r;
                let ey = h;
                let e_sq = ex * ex + ey * ey;
                let t = if e_sq > 0.0 {
                    (((qr - r) * ex + (qz + h) * ey) / e_sq).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let sr = qr - (r + ex * t);
                let sz = qz - (-h + ey * t);
                let d_slant_sq = sr * sr + sz * sz;
                let inside = qz >= -h && qz <= 0.0 && qr * h + qz * r <= 0.0;
                let d = d_base_sq.min(d_slant_sq).sqrt();
                if inside { -d } else { d }
            }
            SdfNode::Ellipsoid { c, radii } => {
                let q = Vec3::new(
                    (p.x - c[0]) / radii[0],
                    (p.y - c[1]) / radii[1],
                    (p.z - c[2]) / radii[2],
                );
                let min_r = radii[0].min(radii[1]).min(radii[2]);
                (q.len() - 1.0) * min_r
            }
            SdfNode::Union(ref a, ref b) => a.eval(p).min(b.eval(p)),
            SdfNode::Subtract(ref a, ref b) => a.eval(p).max(-b.eval(p)),
            SdfNode::Intersect(ref a, ref b) => a.eval(p).max(b.eval(p)),
            SdfNode::SmoothUnion(ref a, ref b, k) => smin(a.eval(p), b.eval(p), k),
            SdfNode::SmoothSubtract(ref a, ref b, k) => smax(a.eval(p), -b.eval(p), k),
            SdfNode::SmoothIntersect(ref a, ref b, k) => smax(a.eval(p), b.eval(p), k),
            SdfNode::Shell(ref a, t) => a.eval(p).abs() - 0.5 * t,
            SdfNode::Offset(ref a, amount) => a.eval(p) - amount,
            SdfNode::Translate(ref a, t) => {
                a.eval(Vec3::new(p.x - t[0], p.y - t[1], p.z - t[2]))
            }
            SdfNode::Twist(ref a, k) => {
                let (s, c) = (k * p.z).sin_cos();
                a.eval(Vec3::new(c * p.x - s * p.y, s * p.x + c * p.y, p.z))
            }
            SdfNode::Bend(ref a, k) => {
                let (s, c) = (k * p.x).sin_cos();
                a.eval(Vec3::new(c * p.x - s * p.z, p.y, s * p.x + c * p.z))
            }
            SdfNode::MirrorX(ref a) => a.eval(Vec3::new(p.x.abs(), p.y, p.z)),
            SdfNode::NoiseDisplace(ref a, amp, freq, seed) => {
                a.eval(p) + amp * value_noise3(p * freq, seed)
            }
        }
    }

    /// Central-difference gradient at `p`, normalized.
    pub fn grad(&self, p: Vec3, h: f64) -> Vec3 {
        let dx = self.eval(Vec3::new(p.x + h, p.y, p.z))
            - self.eval(Vec3::new(p.x - h, p.y, p.z));
        let dy = self.eval(Vec3::new(p.x, p.y + h, p.z))
            - self.eval(Vec3::new(p.x, p.y - h, p.z));
        let dz = self.eval(Vec3::new(p.x, p.y, p.z + h))
            - self.eval(Vec3::new(p.x, p.y, p.z - h));
        Vec3::new(dx, dy, dz).normalized()
    }

    /// Validate that all parameters are finite, positive where required, and node count <= 512.
    pub fn validate(&self) -> Result<(), String> {
        let mut stack: Vec<&SdfNode> = vec![self];
        let mut count = 0usize;
        while let Some(node) = stack.pop() {
            count += 1;
            if count > MAX_NODES {
                return Err(format!("sdf: node count exceeds limit of {MAX_NODES}"));
            }
            match *node {
                SdfNode::Sphere { c, r } => {
                    if !all_finite3(c) || !r.is_finite() || r <= 0.0 {
                        return Err("sdf: Sphere requires finite centre and r > 0".into());
                    }
                }
                SdfNode::Box { c, half } => {
                    if !all_finite3(c)
                        || !all_finite3(half)
                        || half[0] <= 0.0
                        || half[1] <= 0.0
                        || half[2] <= 0.0
                    {
                        return Err("sdf: Box requires finite centre and half > 0".into());
                    }
                }
                SdfNode::RoundBox { c, half, r } => {
                    if !all_finite3(c)
                        || !all_finite3(half)
                        || half[0] <= 0.0
                        || half[1] <= 0.0
                        || half[2] <= 0.0
                        || !r.is_finite()
                        || r <= 0.0
                    {
                        return Err(
                            "sdf: RoundBox requires finite centre, half > 0, and r > 0".into(),
                        );
                    }
                }
                SdfNode::Capsule { a, b, r } => {
                    if !all_finite3(a) || !all_finite3(b) || !r.is_finite() || r <= 0.0 {
                        return Err("sdf: Capsule requires finite endpoints and r > 0".into());
                    }
                }
                SdfNode::Cylinder { c, r, h } => {
                    if !all_finite3(c) || !r.is_finite() || r <= 0.0 || !h.is_finite() || h <= 0.0 {
                        return Err("sdf: Cylinder requires finite centre, r > 0, and h > 0".into());
                    }
                }
                SdfNode::Torus { c, major, minor } => {
                    if !all_finite3(c)
                        || !major.is_finite()
                        || major <= 0.0
                        || !minor.is_finite()
                        || minor <= 0.0
                    {
                        return Err(
                            "sdf: Torus requires finite centre, major > 0, and minor > 0".into(),
                        );
                    }
                }
                SdfNode::Cone { c, r, h } => {
                    if !all_finite3(c) || !r.is_finite() || r <= 0.0 || !h.is_finite() || h <= 0.0 {
                        return Err("sdf: Cone requires finite centre, r > 0, and h > 0".into());
                    }
                }
                SdfNode::Ellipsoid { c, radii } => {
                    if !all_finite3(c)
                        || !all_finite3(radii)
                        || radii[0] <= 0.0
                        || radii[1] <= 0.0
                        || radii[2] <= 0.0
                    {
                        return Err("sdf: Ellipsoid requires finite centre and radii > 0".into());
                    }
                }
                SdfNode::Union(ref a, ref b)
                | SdfNode::Subtract(ref a, ref b)
                | SdfNode::Intersect(ref a, ref b) => {
                    stack.push(a);
                    stack.push(b);
                }
                SdfNode::SmoothUnion(ref a, ref b, k)
                | SdfNode::SmoothSubtract(ref a, ref b, k)
                | SdfNode::SmoothIntersect(ref a, ref b, k) => {
                    if !k.is_finite() || k <= 0.0 {
                        return Err("sdf: smooth boolean requires finite k > 0".into());
                    }
                    stack.push(a);
                    stack.push(b);
                }
                SdfNode::Shell(ref a, t) => {
                    if !t.is_finite() || t <= 0.0 {
                        return Err("sdf: Shell requires finite thickness > 0".into());
                    }
                    stack.push(a);
                }
                SdfNode::Offset(ref a, amount) => {
                    if !amount.is_finite() {
                        return Err("sdf: Offset requires finite amount".into());
                    }
                    stack.push(a);
                }
                SdfNode::Translate(ref a, t) => {
                    if !all_finite3(t) {
                        return Err("sdf: Translate requires finite vector".into());
                    }
                    stack.push(a);
                }
                SdfNode::Twist(ref a, k) | SdfNode::Bend(ref a, k) => {
                    if !k.is_finite() {
                        return Err("sdf: Twist/Bend requires finite rate".into());
                    }
                    stack.push(a);
                }
                SdfNode::MirrorX(ref a) => {
                    stack.push(a);
                }
                SdfNode::NoiseDisplace(ref a, amp, freq, _seed) => {
                    if !amp.is_finite() || !freq.is_finite() {
                        return Err("sdf: NoiseDisplace requires finite amp and freq".into());
                    }
                    stack.push(a);
                }
            }
        }
        Ok(())
    }
}

/// Solve a 3x3 linear system `M x = b` via Gaussian elimination with partial pivoting.
fn solve_3x3(mut m: [[f64; 3]; 3], mut b: [f64; 3]) -> Option<[f64; 3]> {
    for col in 0..3 {
        let mut pivot = col;
        let mut best = m[col][col].abs();
        for row in (col + 1)..3 {
            let v = m[row][col].abs();
            if v > best {
                best = v;
                pivot = row;
            }
        }
        if best < 1e-12 {
            return None;
        }
        if pivot != col {
            m.swap(col, pivot);
            b.swap(col, pivot);
        }
        let inv = 1.0 / m[col][col];
        for row in (col + 1)..3 {
            let factor = m[row][col] * inv;
            m[row][col] = 0.0;
            for k in (col + 1)..3 {
                m[row][k] -= factor * m[col][k];
            }
            b[row] -= factor * b[col];
        }
    }
    let mut x = [0.0; 3];
    for row in (0..3).rev() {
        let mut sum = b[row];
        for k in (row + 1)..3 {
            sum -= m[row][k] * x[k];
        }
        x[row] = sum / m[row][row];
    }
    if x[0].is_finite() && x[1].is_finite() && x[2].is_finite() {
        Some(x)
    } else {
        None
    }
}

/// Sample `field` on a uniform grid, apply narrow-band coarse culling, Q_3 manifold repair,
/// and extract a closed manifold [`PolyMesh`] via Surface Nets (with optional QEF sharp vertices).
fn mesh_from_field(
    field_fn: &(dyn Fn(Vec3) -> f64 + Sync),
    grad_fn: Option<&(dyn Fn(Vec3, f64) -> Vec3 + Sync)>,
    min_pt: [f64; 3],
    max_pt: [f64; 3],
    voxel: f64,
    sharp_deg: f64,
    op_id: u32,
) -> Result<PolyMesh, String> {
    if !voxel.is_finite() || voxel <= 0.0 {
        return Err(format!("sdf: voxel must be finite and > 0 (got {voxel})"));
    }
    if !all_finite3(min_pt) || !all_finite3(max_pt) {
        return Err("sdf: bounds min/max must be finite".into());
    }
    let extent = [
        max_pt[0] - min_pt[0],
        max_pt[1] - min_pt[1],
        max_pt[2] - min_pt[2],
    ];
    if extent[0] <= 0.0 || extent[1] <= 0.0 || extent[2] <= 0.0 {
        return Err("sdf: bounds max must exceed min on every axis".into());
    }

    let nx_f = (extent[0] / voxel).ceil() + 1.0;
    let ny_f = (extent[1] / voxel).ceil() + 1.0;
    let nz_f = (extent[2] / voxel).ceil() + 1.0;
    let nx_u64 = if nx_f.is_finite() { nx_f as u64 } else { u64::MAX };
    let ny_u64 = if ny_f.is_finite() { ny_f as u64 } else { u64::MAX };
    let nz_u64 = if nz_f.is_finite() { nz_f as u64 } else { u64::MAX };

    let total_u128 = (nx_u64 as u128)
        .saturating_mul(ny_u64 as u128)
        .saturating_mul(nz_u64 as u128);
    if nx_u64 > MAX_AXIS_SAMPLES as u64
        || ny_u64 > MAX_AXIS_SAMPLES as u64
        || nz_u64 > MAX_AXIS_SAMPLES as u64
        || total_u128 > MAX_TOTAL_CORNERS as u128
    {
        let max_extent = extent[0].max(extent[1]).max(extent[2]);
        let suggest_axis = max_extent / ((MAX_AXIS_SAMPLES - 1) as f64);
        let vol = extent[0].max(voxel) * extent[1].max(voxel) * extent[2].max(voxel);
        let suggest_vol = (vol / (MAX_TOTAL_CORNERS as f64)).cbrt();
        let suggest = suggest_axis.max(suggest_vol);
        return Err(format!(
            "sdf: grid {nx_u64}x{ny_u64}x{nz_u64} exceeds limit ({MAX_AXIS_SAMPLES}/axis, {MAX_TOTAL_CORNERS} total) — raise voxel to at least {suggest:.4}"
        ));
    }

    let nx = nx_u64 as usize;
    let ny = ny_u64 as usize;
    let nz = nz_u64 as usize;
    let origin = Vec3::new(min_pt[0], min_pt[1], min_pt[2]);

    // Coarse grid for narrow-band culling: cell size = 4 * voxel.
    let cnx = nx.div_ceil(COARSE_STRIDE);
    let cny = ny.div_ceil(COARSE_STRIDE);
    let cnz = nz.div_ceil(COARSE_STRIDE);
    let coarse_cell = (COARSE_STRIDE as f64) * voxel;
    let coarse_diag = coarse_cell * 3.0_f64.sqrt();
    let cull_thresh = COARSE_CULL_FACTOR * coarse_diag;

    let mut coarse = vec![0.0_f64; cnx * cny * cnz];
    for cz in 0..cnz {
        let pz = origin.z + ((cz * COARSE_STRIDE) as f64) * voxel;
        for cy in 0..cny {
            let py = origin.y + ((cy * COARSE_STRIDE) as f64) * voxel;
            for cx in 0..cnx {
                let px = origin.x + ((cx * COARSE_STRIDE) as f64) * voxel;
                coarse[(cz * cny + cy) * cnx + cx] = field_fn(Vec3::new(px, py, pz));
            }
        }
    }

    // Sample SDF at fine grid corners, skipping cells culled by the coarse grid.
    let slice_len = nx * ny;
    let mut field = vec![0.0_f64; slice_len * nz];
    let n_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, MAX_THREADS)
        .min(nz);
    let slices_per_chunk = nz.div_ceil(n_threads);
    let coarse_ref = &coarse;

    std::thread::scope(|scope| {
        for (chunk_idx, chunk) in field.chunks_mut(slices_per_chunk * slice_len).enumerate() {
            let z_start = chunk_idx * slices_per_chunk;
            scope.spawn(move || {
                for (local_z, slice) in chunk.chunks_exact_mut(slice_len).enumerate() {
                    let z = z_start + local_z;
                    let cz = z / COARSE_STRIDE;
                    let pz = origin.z + (z as f64) * voxel;
                    for y in 0..ny {
                        let cy = y / COARSE_STRIDE;
                        let py = origin.y + (y as f64) * voxel;
                        let row = &mut slice[y * nx..(y + 1) * nx];
                        for (x, slot) in row.iter_mut().enumerate() {
                            let cx = x / COARSE_STRIDE;
                            let cd = coarse_ref[(cz * cny + cy) * cnx + cx];
                            if cd.abs() > cull_thresh {
                                *slot = cd;
                            } else {
                                let px = origin.x + (x as f64) * voxel;
                                *slot = field_fn(Vec3::new(px, py, pz));
                            }
                        }
                    }
                }
            });
        }
    });

    let idx3 = |x: usize, y: usize, z: usize| -> usize { (z * ny + y) * nx + x };

    let mut inside: Vec<bool> = field.iter().map(|&v| v < 0.0).collect();

    // Eliminate non-manifold 2x2 edge-pinch checkerboards and 2x2x2 vertex-pinches
    // using the same Q_3 6-connectivity repair as `metaball.rs`.
    const fn is_connected_q3(sub: u8) -> bool {
        if sub == 0 {
            return true;
        }
        let start = sub.trailing_zeros() as u8;
        let mut vis = 1u8 << start;
        let mut frontier = vis;
        while frontier != 0 {
            let mut next = 0u8;
            let mut f = frontier;
            while f != 0 {
                let c = f.trailing_zeros() as u8;
                f &= f - 1;
                next |= (1u8 << (c ^ 1)) | (1u8 << (c ^ 2)) | (1u8 << (c ^ 4));
            }
            frontier = next & sub & !vis;
            vis |= frontier;
        }
        vis == sub
    }
    const MANIFOLD_MASK: [bool; 256] = {
        let mut tbl = [false; 256];
        let mut m = 0usize;
        while m < 256 {
            let b = m as u8;
            tbl[m] = b == 0 || b == 255 || (is_connected_q3(b) && is_connected_q3(!b));
            m += 1;
        }
        tbl
    };

    let max_passes = (nx + ny + nz).max(64);
    for _pass in 0..max_passes {
        let mut changed = false;
        for z in 0..(nz - 1) {
            let z0_in = z >= 1 && z <= nz - 2;
            let z1_in = z < nz - 2;
            for y in 0..(ny - 1) {
                let y0_in = y >= 1 && y <= ny - 2;
                let y1_in = y < ny - 2;
                for x in 0..(nx - 1) {
                    let mut mask = 0u8;
                    if inside[idx3(x, y, z)] { mask |= 1; }
                    if inside[idx3(x + 1, y, z)] { mask |= 2; }
                    if inside[idx3(x, y + 1, z)] { mask |= 4; }
                    if inside[idx3(x + 1, y + 1, z)] { mask |= 8; }
                    if inside[idx3(x, y, z + 1)] { mask |= 16; }
                    if inside[idx3(x + 1, y, z + 1)] { mask |= 32; }
                    if inside[idx3(x, y + 1, z + 1)] { mask |= 64; }
                    if inside[idx3(x + 1, y + 1, z + 1)] { mask |= 128; }
                    if MANIFOLD_MASK[mask as usize] {
                        continue;
                    }
                    let x0_in = x >= 1 && x <= nx - 2;
                    let x1_in = x < nx - 2;
                    let mut interior = 0u8;
                    if x0_in && y0_in && z0_in { interior |= 1; }
                    if x1_in && y0_in && z0_in { interior |= 2; }
                    if x0_in && y1_in && z0_in { interior |= 4; }
                    if x1_in && y1_in && z0_in { interior |= 8; }
                    if x0_in && y0_in && z1_in { interior |= 16; }
                    if x1_in && y0_in && z1_in { interior |= 32; }
                    if x0_in && y1_in && z1_in { interior |= 64; }
                    if x1_in && y1_in && z1_in { interior |= 128; }
                    let avail = interior & !mask;
                    let mut best_add = avail;
                    let mut best_cnt = avail.count_ones() + 1;
                    let mut sub = avail;
                    while sub != 0 {
                        let cnt = sub.count_ones();
                        if cnt <= best_cnt
                            && MANIFOLD_MASK[(mask | sub) as usize]
                            && (cnt < best_cnt || sub < best_add)
                        {
                            best_cnt = cnt;
                            best_add = sub;
                        }
                        sub = (sub - 1) & avail;
                    }
                    if best_add != 0 {
                        if best_add & 1 != 0 { inside[idx3(x, y, z)] = true; }
                        if best_add & 2 != 0 { inside[idx3(x + 1, y, z)] = true; }
                        if best_add & 4 != 0 { inside[idx3(x, y + 1, z)] = true; }
                        if best_add & 8 != 0 { inside[idx3(x + 1, y + 1, z)] = true; }
                        if best_add & 16 != 0 { inside[idx3(x, y, z + 1)] = true; }
                        if best_add & 32 != 0 { inside[idx3(x + 1, y, z + 1)] = true; }
                        if best_add & 64 != 0 { inside[idx3(x, y + 1, z + 1)] = true; }
                        if best_add & 128 != 0 { inside[idx3(x + 1, y + 1, z + 1)] = true; }
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }

    let mut mesh = PolyMesh::new();
    let mut cell_vert = vec![u32::MAX; nx * ny * nz];

    const CUBE_EDGES: [(usize, usize); 12] = [
        (0, 1), (2, 3), (4, 5), (6, 7),
        (0, 2), (1, 3), (4, 6), (5, 7),
        (0, 4), (1, 5), (2, 6), (3, 7),
    ];

    let use_qef = sharp_deg > 0.0 && grad_fn.is_some();
    let cos_thresh = if use_qef {
        sharp_deg.to_radians().cos()
    } else {
        1.0
    };
    let grad_eps = (voxel * 0.02).max(1e-5);

    for z in 0..(nz - 1) {
        let pz0 = origin.z + (z as f64) * voxel;
        for y in 0..(ny - 1) {
            let py0 = origin.y + (y as f64) * voxel;
            for x in 0..(nx - 1) {
                let c_in = [
                    inside[idx3(x, y, z)],
                    inside[idx3(x + 1, y, z)],
                    inside[idx3(x, y + 1, z)],
                    inside[idx3(x + 1, y + 1, z)],
                    inside[idx3(x, y, z + 1)],
                    inside[idx3(x + 1, y, z + 1)],
                    inside[idx3(x, y + 1, z + 1)],
                    inside[idx3(x + 1, y + 1, z + 1)],
                ];
                let mut mask = 0u8;
                for (ci, &is_in) in c_in.iter().enumerate() {
                    if is_in {
                        mask |= 1 << ci;
                    }
                }
                if mask == 0 || mask == 255 {
                    continue;
                }

                let f = [
                    field[idx3(x, y, z)],
                    field[idx3(x + 1, y, z)],
                    field[idx3(x, y + 1, z)],
                    field[idx3(x + 1, y + 1, z)],
                    field[idx3(x, y, z + 1)],
                    field[idx3(x + 1, y, z + 1)],
                    field[idx3(x, y + 1, z + 1)],
                    field[idx3(x + 1, y + 1, z + 1)],
                ];

                let px0 = origin.x + (x as f64) * voxel;
                let corners = [
                    Vec3::new(px0, py0, pz0),
                    Vec3::new(px0 + voxel, py0, pz0),
                    Vec3::new(px0, py0 + voxel, pz0),
                    Vec3::new(px0 + voxel, py0 + voxel, pz0),
                    Vec3::new(px0, py0, pz0 + voxel),
                    Vec3::new(px0 + voxel, py0, pz0 + voxel),
                    Vec3::new(px0, py0 + voxel, pz0 + voxel),
                    Vec3::new(px0 + voxel, py0 + voxel, pz0 + voxel),
                ];

                let mut crossings = [Vec3::ZERO; 12];
                let mut sum = Vec3::ZERO;
                let mut cnt = 0usize;
                for &(a, b) in &CUBE_EDGES {
                    if ((mask >> a) & 1) != ((mask >> b) & 1) {
                        let fa = f[a];
                        let fb = f[b];
                        let t = if (fa < 0.0) != (fb < 0.0) && (fa - fb).abs() > 1e-12 {
                            (fa / (fa - fb)).clamp(0.0, 1.0)
                        } else {
                            0.5
                        };
                        let cp = corners[a] + (corners[b] - corners[a]) * t;
                        crossings[cnt] = cp;
                        sum += cp;
                        cnt += 1;
                    }
                }

                if cnt > 0 {
                    let mass_pt = sum / (cnt as f64);
                    let mut p = mass_pt;

                    if use_qef && cnt >= 2 {
                        let gf = grad_fn.unwrap();
                        let mut normals = [Vec3::ZERO; 12];
                        let mut n_cnt = 0usize;
                        let mut pts = [Vec3::ZERO; 12];
                        for i in 0..cnt {
                            let n = gf(crossings[i], grad_eps);
                            if n.len_sq() > 1e-12 {
                                normals[n_cnt] = n;
                                pts[n_cnt] = crossings[i];
                                n_cnt += 1;
                            }
                        }

                        let mut is_sharp = false;
                        'angle: for i in 0..n_cnt {
                            for j in (i + 1)..n_cnt {
                                if normals[i].dot(normals[j]) < cos_thresh {
                                    is_sharp = true;
                                    break 'angle;
                                }
                            }
                        }

                        if is_sharp {
                            let mut ata = [
                                [QEF_TIKHONOV, 0.0, 0.0],
                                [0.0, QEF_TIKHONOV, 0.0],
                                [0.0, 0.0, QEF_TIKHONOV],
                            ];
                            let mut atb = [0.0_f64; 3];
                            for i in 0..n_cnt {
                                let n = normals[i];
                                let rhs = n.dot(pts[i] - mass_pt);
                                let na = [n.x, n.y, n.z];
                                for r in 0..3 {
                                    atb[r] += na[r] * rhs;
                                    for c in 0..3 {
                                        ata[r][c] += na[r] * na[c];
                                    }
                                }
                            }
                            if let Some(dx) = solve_3x3(ata, atb) {
                                let q = Vec3::new(
                                    (mass_pt.x + dx[0]).clamp(px0, px0 + voxel),
                                    (mass_pt.y + dx[1]).clamp(py0, py0 + voxel),
                                    (mass_pt.z + dx[2]).clamp(pz0, pz0 + voxel),
                                );
                                p = q;
                            }
                        }
                    }

                    let vi = mesh.add_vert(p);
                    cell_vert[idx3(x, y, z)] = vi as u32;
                }
            }
        }
    }

    for z in 1..(nz - 1) {
        for y in 1..(ny - 1) {
            for x in 1..(nx - 1) {
                let in0 = inside[idx3(x, y, z)];

                if x + 1 < nx && in0 != inside[idx3(x + 1, y, z)] {
                    let v00 = cell_vert[idx3(x, y - 1, z - 1)];
                    let v10 = cell_vert[idx3(x, y, z - 1)];
                    let v11 = cell_vert[idx3(x, y, z)];
                    let v01 = cell_vert[idx3(x, y - 1, z)];
                    if v00 != u32::MAX && v10 != u32::MAX && v11 != u32::MAX && v01 != u32::MAX {
                        let q = if in0 {
                            smallvec![v00 as usize, v10 as usize, v11 as usize, v01 as usize]
                        } else {
                            smallvec![v00 as usize, v01 as usize, v11 as usize, v10 as usize]
                        };
                        mesh.add_face(q, op_id, None);
                    }
                }

                if y + 1 < ny && in0 != inside[idx3(x, y + 1, z)] {
                    let v00 = cell_vert[idx3(x - 1, y, z - 1)];
                    let v01 = cell_vert[idx3(x - 1, y, z)];
                    let v11 = cell_vert[idx3(x, y, z)];
                    let v10 = cell_vert[idx3(x, y, z - 1)];
                    if v00 != u32::MAX && v10 != u32::MAX && v11 != u32::MAX && v01 != u32::MAX {
                        let q = if in0 {
                            smallvec![v00 as usize, v01 as usize, v11 as usize, v10 as usize]
                        } else {
                            smallvec![v00 as usize, v10 as usize, v11 as usize, v01 as usize]
                        };
                        mesh.add_face(q, op_id, None);
                    }
                }

                if z + 1 < nz && in0 != inside[idx3(x, y, z + 1)] {
                    let v00 = cell_vert[idx3(x - 1, y - 1, z)];
                    let v10 = cell_vert[idx3(x, y - 1, z)];
                    let v11 = cell_vert[idx3(x, y, z)];
                    let v01 = cell_vert[idx3(x - 1, y, z)];
                    if v00 != u32::MAX && v10 != u32::MAX && v11 != u32::MAX && v01 != u32::MAX {
                        let q = if in0 {
                            smallvec![v00 as usize, v10 as usize, v11 as usize, v01 as usize]
                        } else {
                            smallvec![v00 as usize, v01 as usize, v11 as usize, v10 as usize]
                        };
                        mesh.add_face(q, op_id, None);
                    }
                }
            }
        }
    }

    let inv = MeshInvariants::compute(&mesh);
    if mesh.faces.is_empty() || !inv.watertight || inv.non_manifold_edges > 0 {
        return Err(format!(
            "sdf: surface is not manifold at voxel={voxel}; try a slightly different voxel size"
        ));
    }

    Ok(mesh)
}

/// Evaluate and mesh a composable SDF tree into a closed, manifold [`PolyMesh`].
pub fn make_sdf(root: &SdfNode, opts: &SdfMeshOpts) -> Result<PolyMesh, String> {
    root.validate()?;
    if !opts.sharp_deg.is_finite() || opts.sharp_deg < 0.0 {
        return Err(format!(
            "sdf: sharp_deg must be finite and >= 0 (got {})",
            opts.sharp_deg
        ));
    }
    if !opts.decimate_ratio.is_finite()
        || opts.decimate_ratio < 0.0
        || opts.decimate_ratio >= 1.0
    {
        return Err(format!(
            "sdf: decimate_ratio must be 0 (off) or in (0, 1) (got {})",
            opts.decimate_ratio
        ));
    }

    let field_fn = |p: Vec3| root.eval(p);
    let grad_fn = |p: Vec3, h: f64| root.grad(p, h);
    let mesh = mesh_from_field(
        &field_fn,
        Some(&grad_fn),
        opts.min,
        opts.max,
        opts.voxel,
        opts.sharp_deg,
        opts.op_id,
    )?;

    if opts.decimate_ratio > 0.0 {
        crate::ops::decimate_mesh(&mesh, opts.decimate_ratio, None, opts.op_id)
    } else {
        Ok(mesh)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn sdf_sphere_distance_exact() {
        let r = 0.75;
        let s = SdfNode::Sphere { c: [0.0, 0.0, 0.0], r };
        let d = s.eval(Vec3::new(2.0 * r, 0.0, 0.0));
        assert!((d - r).abs() < 1e-12, "got {d}, expected {r}");
    }

    #[test]
    fn sdf_box_corner_and_inside() {
        let half = [0.5, 0.3, 0.8];
        let b = SdfNode::Box { c: [0.0, 0.0, 0.0], half };
        let inside = b.eval(Vec3::ZERO);
        let expected_in = -half[0].min(half[1]).min(half[2]);
        assert!(
            (inside - expected_in).abs() < 1e-12,
            "inside got {inside}, expected {expected_in}"
        );

        let d = 0.25;
        let corner = Vec3::new(half[0] + d, half[1] + d, half[2] + d);
        let outside = b.eval(corner);
        let expected_out = 3.0_f64.sqrt() * d;
        assert!(
            (outside - expected_out).abs() < 1e-12,
            "outside got {outside}, expected {expected_out}"
        );
    }

    #[test]
    fn sdf_smooth_union_blends() {
        let a = SdfNode::Sphere { c: [-0.5, 0.0, 0.0], r: 0.5 };
        let b = SdfNode::Sphere { c: [0.5, 0.0, 0.0], r: 0.5 };
        let plain = SdfNode::Union(Box::new(a.clone()), Box::new(b.clone()));
        let smooth = SdfNode::SmoothUnion(Box::new(a), Box::new(b), 0.3);
        let dp = plain.eval(Vec3::ZERO);
        let ds = smooth.eval(Vec3::ZERO);
        assert!(
            ds < dp,
            "smooth union at midpoint ({ds}) should be < plain union ({dp})"
        );
    }

    #[test]
    fn sdf_twist_rotates() {
        let box_node = SdfNode::Box { c: [0.0, 0.0, 0.0], half: [0.6, 0.1, 1.0] };
        let twisted = SdfNode::Twist(Box::new(box_node.clone()), 1.5);
        let p0 = Vec3::new(0.5, 0.0, 0.0);
        assert!((twisted.eval(p0) - box_node.eval(p0)).abs() < 1e-12);
        let p1 = Vec3::new(0.5, 0.0, 0.7);
        assert!((twisted.eval(p1) - box_node.eval(p1)).abs() > 1e-3);
    }

    #[test]
    fn sdf_mesh_sphere_volume() {
        let r = 0.5;
        let s = SdfNode::Sphere { c: [0.0, 0.0, 0.0], r };
        let opts = SdfMeshOpts {
            voxel: 0.05,
            min: [-0.7, -0.7, -0.7],
            max: [0.7, 0.7, 0.7],
            sharp_deg: 0.0,
            decimate_ratio: 0.0,
            op_id: 1,
        };
        let mesh = make_sdf(&s, &opts).expect("sphere mesh should succeed");
        let inv = MeshInvariants::compute(&mesh);
        assert!(inv.watertight, "expected watertight mesh");
        assert_eq!(inv.non_manifold_edges, 0, "expected 0 non-manifold edges");
        assert_eq!(inv.genus, 0, "expected genus 0");
        let exact = (4.0 / 3.0) * PI * r * r * r;
        let rel_err = (inv.volume - exact).abs() / exact;
        assert!(
            rel_err < 0.04,
            "volume relative error too high: {rel_err} (got {}, expected {exact})",
            inv.volume
        );
    }

    #[test]
    fn sdf_mesh_box_sharp_corners() {
        let half = 0.4;
        let b = SdfNode::Box { c: [0.0, 0.0, 0.0], half: [half, half, half] };
        let sharp_opts = SdfMeshOpts {
            voxel: 0.08,
            min: [-0.6, -0.6, -0.6],
            max: [0.6, 0.6, 0.6],
            sharp_deg: 30.0,
            decimate_ratio: 0.0,
            op_id: 1,
        };
        let smooth_opts = SdfMeshOpts {
            sharp_deg: 0.0,
            ..sharp_opts
        };
        let sharp_mesh = make_sdf(&b, &sharp_opts).expect("sharp box should succeed");
        let smooth_mesh = make_sdf(&b, &smooth_opts).expect("smooth box should succeed");

        let corner_coord = |mesh: &PolyMesh| -> f64 {
            mesh.verts
                .iter()
                .map(|v| v.x.abs().min(v.y.abs()).min(v.z.abs()))
                .fold(0.0_f64, f64::max)
        };
        let sharp_max = corner_coord(&sharp_mesh);
        let smooth_max = corner_coord(&smooth_mesh);
        assert!(
            (sharp_max - half).abs() <= 0.01,
            "sharp box corner coord {sharp_max} should be within 0.01 of {half}"
        );
        assert!(
            smooth_max < 0.39,
            "smooth box corner coord {smooth_max} should be < 0.39"
        );
    }

    #[test]
    fn sdf_mesh_torus_genus1() {
        let t = SdfNode::Torus { c: [0.0, 0.0, 0.0], major: 0.5, minor: 0.18 };
        let opts = SdfMeshOpts {
            voxel: 0.05,
            min: [-0.85, -0.85, -0.35],
            max: [0.85, 0.85, 0.35],
            sharp_deg: 0.0,
            decimate_ratio: 0.0,
            op_id: 1,
        };
        let mesh = make_sdf(&t, &opts).expect("torus mesh should succeed");
        let inv = MeshInvariants::compute(&mesh);
        assert!(inv.watertight, "expected watertight torus");
        assert_eq!(inv.non_manifold_edges, 0, "expected 0 non-manifold edges");
        assert_eq!(inv.euler, 0, "expected Euler V-E+F == 0, got {}", inv.euler);
        assert_eq!(inv.genus, 1, "expected genus 1, got {}", inv.genus);
    }

    #[test]
    fn sdf_validate_rejects_bad() {
        let nan_sphere = SdfNode::Sphere { c: [0.0, 0.0, 0.0], r: f64::NAN };
        assert!(nan_sphere.validate().is_err());

        let neg_k = SdfNode::SmoothUnion(
            Box::new(SdfNode::Sphere { c: [0.0, 0.0, 0.0], r: 1.0 }),
            Box::new(SdfNode::Sphere { c: [1.0, 0.0, 0.0], r: 1.0 }),
            -0.1,
        );
        assert!(neg_k.validate().is_err());

        let mut chain = SdfNode::Sphere { c: [0.0, 0.0, 0.0], r: 1.0 };
        for _ in 0..599 {
            chain = SdfNode::Offset(Box::new(chain), 0.001);
        }
        assert!(chain.validate().is_err());
    }

    #[test]
    fn sdf_grid_limit_errors() {
        let s = SdfNode::Sphere { c: [0.0, 0.0, 0.0], r: 0.5 };
        let opts = SdfMeshOpts {
            voxel: 0.001,
            min: [-1.0, -1.0, -1.0],
            max: [1.0, 1.0, 1.0],
            sharp_deg: 0.0,
            decimate_ratio: 0.0,
            op_id: 1,
        };
        let err = make_sdf(&s, &opts).unwrap_err();
        assert!(
            err.contains("limit"),
            "expected error containing 'limit', got: {err}"
        );
    }

    #[test]
    fn smin_zero_k_falls_back_to_min() {
        assert_eq!(smin(0.2, 0.5, 0.0), 0.2);
        assert_eq!(smin(0.2, 0.5, -1.0), 0.2);
        assert_eq!(smin(0.2, 0.5, f64::NAN), 0.2);
        let node = SdfNode::SmoothUnion(
            Box::new(SdfNode::Sphere { c: [0.0; 3], r: 1.0 }),
            Box::new(SdfNode::Sphere {
                c: [2.0, 0.0, 0.0],
                r: 1.0,
            }),
            0.0,
        );
        assert!(node.eval(Vec3::ZERO).is_finite());
    }

    #[test]
    fn deep_sdf_node_drop_no_stack_overflow() {
        let handle = std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(|| {
                let mut node = SdfNode::Sphere { c: [0.0; 3], r: 1.0 };
                for _ in 0..20_000 {
                    node = SdfNode::MirrorX(Box::new(node));
                }
                assert!(node.validate().is_err());
                drop(node);
            })
            .expect("spawn thread");
        handle.join().expect("thread should not overflow stack");
    }
}
