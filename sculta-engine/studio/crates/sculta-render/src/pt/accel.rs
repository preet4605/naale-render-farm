//! TLAS + BLAS ray acceleration structure (Step 105).
//!
//! Compact binary SAH-binned BVH for both BLAS (triangles) and TLAS (700k+ instances),
//! with zero-allocation `[usize; 64]` stack traversal and per-ray motion blur (`t_ray in [0, 1]`).

use std::sync::Arc;

const BVH_BINS: usize = 8;
const BVH_LEAF_THRESHOLD: usize = 4;
const BVH_MAX_DEPTH: usize = 62;
const TRAVERSAL_STACK_SIZE: usize = 64;
const TRI_EPS: f32 = 1e-6;
const PARALLEL_EPS: f32 = 1e-8;

/// A 3D ray with origin and direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ray {
    pub origin: [f32; 3],
    pub dir: [f32; 3],
}

/// Axis-aligned bounding box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl Aabb {
    /// Returns an empty (inverted) AABB suitable for incremental growing.
    #[inline]
    pub fn empty() -> Self {
        Self {
            min: [f32::INFINITY; 3],
            max: [f32::NEG_INFINITY; 3],
        }
    }

    /// Expands this AABB to include `p`.
    #[inline]
    pub fn grow_point(&mut self, p: [f32; 3]) {
        self.min[0] = self.min[0].min(p[0]);
        self.min[1] = self.min[1].min(p[1]);
        self.min[2] = self.min[2].min(p[2]);
        self.max[0] = self.max[0].max(p[0]);
        self.max[1] = self.max[1].max(p[1]);
        self.max[2] = self.max[2].max(p[2]);
    }

    /// Expands this AABB to include `other`.
    #[inline]
    pub fn grow_aabb(&mut self, other: Aabb) {
        self.min[0] = self.min[0].min(other.min[0]);
        self.min[1] = self.min[1].min(other.min[1]);
        self.min[2] = self.min[2].min(other.min[2]);
        self.max[0] = self.max[0].max(other.max[0]);
        self.max[1] = self.max[1].max(other.max[1]);
        self.max[2] = self.max[2].max(other.max[2]);
    }

    /// Returns the surface area of the AABB, or `0.0` if empty/degenerate.
    #[inline]
    pub fn surface_area(&self) -> f32 {
        let dx = self.max[0] - self.min[0];
        let dy = self.max[1] - self.min[1];
        let dz = self.max[2] - self.min[2];
        if dx <= 0.0 || dy <= 0.0 || dz <= 0.0 {
            return 0.0;
        }
        2.0 * (dx * dy + dy * dz + dz * dx)
    }

    /// Slab ray-AABB intersection test. Returns `Some(t_near)` if hit within `[0, t_max]`.
    #[inline]
    pub fn intersect(&self, origin: [f32; 3], inv_dir: [f32; 3], t_max: f32) -> Option<f32> {
        let mut tmin = 0.0_f32;
        let mut tmax = t_max;
        for i in 0..3 {
            let t0 = (self.min[i] - origin[i]) * inv_dir[i];
            let t1 = (self.max[i] - origin[i]) * inv_dir[i];
            if t0.is_nan() || t1.is_nan() {
                if origin[i] < self.min[i] || origin[i] > self.max[i] {
                    return None;
                }
                continue;
            }
            let near = t0.min(t1);
            let far = t0.max(t1);
            tmin = tmin.max(near);
            tmax = tmax.min(far);
            if tmin > tmax {
                return None;
            }
        }
        Some(tmin)
    }

    #[inline]
    fn centroid(&self) -> [f32; 3] {
        [
            0.5 * (self.min[0] + self.max[0]),
            0.5 * (self.min[1] + self.max[1]),
            0.5 * (self.min[2] + self.max[2]),
        ]
    }
}

/// Path-tracer triangle primitive with vertex positions, normals, and optional UVs.
#[derive(Debug, Clone, Copy)]
pub struct PtTri {
    pub p: [[f32; 3]; 3],
    pub n: [[f32; 3]; 3],
    pub uv: [[f32; 2]; 3],
    pub has_uv: bool,
}

impl PtTri {
    #[inline]
    fn bounds(&self) -> Aabb {
        let mut b = Aabb::empty();
        b.grow_point(self.p[0]);
        b.grow_point(self.p[1]);
        b.grow_point(self.p[2]);
        b
    }
}

/// Local-space hit returned by [`Blas::intersect`].
#[derive(Debug, Clone, Copy)]
pub struct BlasHit {
    pub t: f32,
    pub u: f32,
    pub v: f32,
    pub tri_idx: usize,
    pub local_pos: [f32; 3],
    pub geom_normal: [f32; 3],
    pub shading_normal: [f32; 3],
    pub uv: [f32; 2],
    pub has_uv: bool,
    pub tangent: [f32; 3],
    pub bitangent: [f32; 3],
    pub has_tangent: bool,
}

/// World-space hit returned by [`Tlas::intersect`].
#[derive(Debug, Clone, Copy)]
pub struct Hit {
    pub t: f32,
    pub world_pos: [f32; 3],
    pub geom_normal: [f32; 3],
    pub shading_normal: [f32; 3],
    pub uv: [f32; 2],
    pub has_uv: bool,
    pub tangent: [f32; 3],
    pub bitangent: [f32; 3],
    pub has_tangent: bool,
    /// Unnormalized world-space dP/dU and dP/dV, for a camera pixel's UV footprint.
    pub dp_duv: Option<[[f32; 3]; 2]>,
    pub mat_id: usize,
    pub instance_id: u32,
    pub seed: u32,
    pub front_face: bool,
}

/// Compact 32-byte binary BVH node.
///
/// When `prim_count > 0`, this is a leaf covering `tris[payload .. payload + prim_count]`.
/// When `prim_count == 0`, this is an interior node with `left = node_idx + 1` and
/// `right = payload as usize`.
#[derive(Debug, Clone, Copy)]
struct BvhNode {
    bounds: Aabb,
    payload: u32,
    prim_count: u32,
}

/// Bottom-level acceleration structure over a mesh's triangles.
#[derive(Debug, Clone)]
pub struct Blas {
    nodes: Vec<BvhNode>,
    tris: Vec<PtTri>,
}

impl Blas {
    /// Builds a compact SAH-binned BVH over `tris`.
    pub fn build(mut tris: Vec<PtTri>) -> Self {
        if tris.is_empty() {
            return Self {
                nodes: Vec::new(),
                tris,
            };
        }
        let nodes = build_bvh(&mut tris, PtTri::bounds);
        Self { nodes, tris }
    }

    /// Returns the root bounding box of this BLAS.
    pub fn bounds(&self) -> Aabb {
        self.nodes.first().map_or_else(Aabb::empty, |n| n.bounds)
    }

    /// Intersects `ray` against the BLAS in local space within `[t_min, t_max]`.
    pub fn intersect(&self, ray: &Ray, t_min: f32, t_max: f32) -> Option<BlasHit> {
        if self.nodes.is_empty() {
            return None;
        }
        let inv_dir = safe_inv_dir(ray.dir);
        let mut closest_t = t_max;
        let mut best: Option<BlasHit> = None;

        if self.nodes[0]
            .bounds
            .intersect(ray.origin, inv_dir, closest_t)
            .is_none()
        {
            return None;
        }

        let mut stack = [0usize; TRAVERSAL_STACK_SIZE];
        let mut sp = 1usize;
        stack[0] = 0;

        while sp > 0 {
            sp -= 1;
            let node_idx = stack[sp];
            let node = self.nodes[node_idx];

            if node.prim_count > 0 {
                let start = node.payload as usize;
                let end = start + node.prim_count as usize;
                for (offset, tri) in self.tris[start..end].iter().enumerate() {
                    if let Some(hit) = intersect_tri(tri, start + offset, ray, t_min, closest_t) {
                        closest_t = hit.t;
                        best = Some(hit);
                    }
                }
            } else {
                let left_idx = node_idx + 1;
                let right_idx = node.payload as usize;
                let left_t = self.nodes[left_idx]
                    .bounds
                    .intersect(ray.origin, inv_dir, closest_t);
                let right_t = self.nodes[right_idx]
                    .bounds
                    .intersect(ray.origin, inv_dir, closest_t);

                push_children_near_first(&mut stack, &mut sp, left_idx, left_t, right_idx, right_t);
            }
        }

        best
    }

    /// Returns `true` if `ray` hits any triangle within `[t_min, t_max]` (early-out).
    pub fn occluded(&self, ray: &Ray, t_min: f32, t_max: f32) -> bool {
        self.occluded_filtered(ray, t_min, t_max, 0, &|_, _| true)
    }

    /// Returns `true` if `ray` hits any triangle within `[t_min, t_max]` for which
    /// `filter(mat_id, uv)` returns `true` (early-out).
    pub fn occluded_filtered(
        &self,
        ray: &Ray,
        t_min: f32,
        t_max: f32,
        mat_id: u32,
        filter: &dyn Fn(u32, Option<[f32; 2]>) -> bool,
    ) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let inv_dir = safe_inv_dir(ray.dir);
        if self.nodes[0]
            .bounds
            .intersect(ray.origin, inv_dir, t_max)
            .is_none()
        {
            return false;
        }

        let mut stack = [0usize; TRAVERSAL_STACK_SIZE];
        let mut sp = 1usize;
        stack[0] = 0;

        while sp > 0 {
            sp -= 1;
            let node_idx = stack[sp];
            let node = self.nodes[node_idx];

            if node.prim_count > 0 {
                let start = node.payload as usize;
                let end = start + node.prim_count as usize;
                for tri in &self.tris[start..end] {
                    if let Some(uv) = intersect_tri_visibility(tri, ray, t_min, t_max) {
                        if filter(mat_id, uv) {
                            return true;
                        }
                    }
                }
            } else {
                let left_idx = node_idx + 1;
                let right_idx = node.payload as usize;
                let left_t = self.nodes[left_idx]
                    .bounds
                    .intersect(ray.origin, inv_dir, t_max);
                let right_t = self.nodes[right_idx]
                    .bounds
                    .intersect(ray.origin, inv_dir, t_max);

                push_children_near_first(&mut stack, &mut sp, left_idx, left_t, right_idx, right_t);
            }
        }

        false
    }
}

/// An instanced reference to a [`Blas`] with a 3x4 affine transform and optional motion blur.
#[derive(Debug, Clone, Copy)]
pub struct Instance {
    pub mat: [[f32; 4]; 3],
    pub inv: [[f32; 4]; 3],
    pub mat_t1: Option<[[f32; 4]; 3]>,
    pub inv_t1: Option<[[f32; 4]; 3]>,
    pub blas_id: usize,
    pub mat_id: usize,
    pub seed: u32,
}

impl Instance {
    /// Creates an identity-transformed instance.
    pub fn identity(blas_id: usize, mat_id: usize, seed: u32) -> Self {
        let id = identity_mat3x4();
        Self {
            mat: id,
            inv: id,
            mat_t1: None,
            inv_t1: None,
            blas_id,
            mat_id,
            seed,
        }
    }

    /// Creates an instance from a row-major 3x4 transform and optional `t = 1` end transform.
    pub fn from_mat3x4(
        blas_id: usize,
        mat_id: usize,
        seed: u32,
        mat: [[f32; 4]; 3],
        mat_t1: Option<[[f32; 4]; 3]>,
    ) -> Self {
        let inv = invert_mat3x4(mat);
        let inv_t1 = mat_t1.map(invert_mat3x4);
        Self {
            mat,
            inv,
            mat_t1,
            inv_t1,
            blas_id,
            mat_id,
            seed,
        }
    }

    /// Builds an instance from translation, `[x, y, z, w]` rotation quaternion, and per-axis scale.
    ///
    /// Composes the row-major 3x4 affine `M = T * R(rot_quat) * diag(scale)` and delegates to
    /// [`Instance::from_mat3x4`] with no end-of-frame transform.
    pub fn from_trs(
        blas_id: usize,
        mat_id: usize,
        seed: u32,
        pos: [f32; 3],
        rot_quat: [f32; 4],
        scale: [f32; 3],
    ) -> Self {
        let r = quat_to_mat3(rot_quat);
        let sx = scale[0];
        let sy = scale[1];
        let sz = scale[2];
        let mat = [
            [r[0][0] * sx, r[0][1] * sy, r[0][2] * sz, pos[0]],
            [r[1][0] * sx, r[1][1] * sy, r[1][2] * sz, pos[1]],
            [r[2][0] * sx, r[2][1] * sy, r[2][2] * sz, pos[2]],
        ];
        Self::from_mat3x4(blas_id, mat_id, seed, mat, None)
    }

    /// Computes the world-space AABB enclosing this instance across `[0, 1]` motion time.
    fn world_bounds(&self, blas_bounds: Aabb) -> Aabb {
        let mut out = transform_aabb(self.mat, blas_bounds);
        if let Some(m1) = self.mat_t1 {
            out.grow_aabb(transform_aabb(m1, blas_bounds));
        }
        out
    }

    /// Evaluates the inverse 3x4 transform at `t_ray in [0, 1]`.
    #[inline]
    fn inv_at(&self, t_ray: f32) -> [[f32; 4]; 3] {
        match self.inv_t1 {
            Some(inv1) => lerp_mat3x4(self.inv, inv1, t_ray.clamp(0.0, 1.0)),
            None => self.inv,
        }
    }

    /// Evaluates the forward 3x4 transform at `t_ray in [0, 1]`.
    #[inline]
    fn mat_at(&self, t_ray: f32) -> [[f32; 4]; 3] {
        match self.mat_t1 {
            Some(m1) => lerp_mat3x4(self.mat, m1, t_ray.clamp(0.0, 1.0)),
            None => self.mat,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct TlasEntry {
    instance: Instance,
    world_bounds: Aabb,
    instance_id: u32,
}

/// Top-level acceleration structure over instanced [`Blas`]es.
#[derive(Debug, Clone)]
pub struct Tlas {
    blases: Vec<Arc<Blas>>,
    nodes: Vec<BvhNode>,
    entries: Vec<TlasEntry>,
}

impl Tlas {
    /// Builds a binary SAH-binned BVH over `instances` using their `blases` world AABBs.
    pub fn build(blases: Vec<Blas>, instances: Vec<Instance>) -> Self {
        let shared = blases.into_iter().map(Arc::new).collect();
        Self::build_shared(shared, instances)
    }

    /// Builds a binary SAH-binned BVH over `instances` sharing pre-built [`Arc<Blas>`]es.
    pub fn build_shared(blases: Vec<Arc<Blas>>, instances: Vec<Instance>) -> Self {
        let mut entries: Vec<TlasEntry> = instances
            .into_iter()
            .enumerate()
            .map(|(idx, instance)| {
                let local_bounds = blases
                    .get(instance.blas_id)
                    .map_or_else(Aabb::empty, |b| b.bounds());
                let world_bounds = instance.world_bounds(local_bounds);
                TlasEntry {
                    instance,
                    world_bounds,
                    instance_id: idx as u32,
                }
            })
            .collect();

        if entries.is_empty() {
            return Self {
                blases,
                nodes: Vec::new(),
                entries,
            };
        }

        let nodes = build_bvh(&mut entries, |e| e.world_bounds);
        Self {
            blases,
            nodes,
            entries,
        }
    }

    /// Intersects `ray` against the TLAS at motion time `t_ray in [0, 1]`.
    pub fn intersect(&self, ray: &Ray, t_min: f32, t_max: f32, t_ray: f32) -> Option<Hit> {
        if self.nodes.is_empty() || self.blases.is_empty() {
            return None;
        }
        let inv_dir = safe_inv_dir(ray.dir);
        let mut closest_t = t_max;
        let mut best: Option<Hit> = None;

        if self.nodes[0]
            .bounds
            .intersect(ray.origin, inv_dir, closest_t)
            .is_none()
        {
            return None;
        }

        let mut stack = [0usize; TRAVERSAL_STACK_SIZE];
        let mut sp = 1usize;
        stack[0] = 0;

        while sp > 0 {
            sp -= 1;
            let node_idx = stack[sp];
            let node = self.nodes[node_idx];

            if node.prim_count > 0 {
                let start = node.payload as usize;
                let end = start + node.prim_count as usize;
                for entry in &self.entries[start..end] {
                    let Some(blas) = self.blases.get(entry.instance.blas_id) else {
                        continue;
                    };
                    if entry
                        .world_bounds
                        .intersect(ray.origin, inv_dir, closest_t)
                        .is_none()
                    {
                        continue;
                    }
                    let inv = entry.instance.inv_at(t_ray);
                    let local_ray = Ray {
                        origin: transform_point(inv, ray.origin),
                        dir: transform_dir(inv, ray.dir),
                    };
                    if let Some(bh) = blas.intersect(&local_ray, t_min, closest_t) {
                        closest_t = bh.t;
                        let world_pos = add3(ray.origin, mul_s3(ray.dir, bh.t));
                        let mut geom_normal =
                            normalize3(transform_normal_inv_transpose(inv, bh.geom_normal));
                        let mut shading_normal =
                            normalize3(transform_normal_inv_transpose(inv, bh.shading_normal));
                        let front_face = dot3(ray.dir, geom_normal) < 0.0;
                        if !front_face {
                            geom_normal = neg3(geom_normal);
                            shading_normal = neg3(shading_normal);
                        }
                        let (tangent, bitangent, has_tangent, dp_duv) = if bh.has_tangent {
                            let fwd = entry.instance.mat_at(t_ray);
                            let wt = transform_dir(fwd, bh.tangent);
                            let wb = transform_dir(fwd, bh.bitangent);
                            let proj = sub3(wt, mul_s3(shading_normal, dot3(wt, shading_normal)));
                            if dot3(proj, proj) > 1e-12 {
                                let t_unit = normalize3(proj);
                                let handed = if dot3(cross3(shading_normal, t_unit), wb) < 0.0 {
                                    -1.0
                                } else {
                                    1.0
                                };
                                let b_unit = mul_s3(cross3(shading_normal, t_unit), handed);
                                (t_unit, b_unit, true, Some([wt, wb]))
                            } else {
                                ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], false, None)
                            }
                        } else {
                            ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], false, None)
                        };
                        best = Some(Hit {
                            t: bh.t,
                            world_pos,
                            geom_normal,
                            shading_normal,
                            uv: bh.uv,
                            has_uv: bh.has_uv,
                            tangent,
                            bitangent,
                            has_tangent,
                            dp_duv,
                            mat_id: entry.instance.mat_id,
                            instance_id: entry.instance_id,
                            seed: entry.instance.seed,
                            front_face,
                        });
                    }
                }
            } else {
                let left_idx = node_idx + 1;
                let right_idx = node.payload as usize;
                let left_t = self.nodes[left_idx]
                    .bounds
                    .intersect(ray.origin, inv_dir, closest_t);
                let right_t = self.nodes[right_idx]
                    .bounds
                    .intersect(ray.origin, inv_dir, closest_t);

                push_children_near_first(&mut stack, &mut sp, left_idx, left_t, right_idx, right_t);
            }
        }

        best
    }

    /// Returns `true` if `ray` is occluded by any instance at motion time `t_ray in [0, 1]`.
    pub fn occluded(&self, ray: &Ray, t_min: f32, t_max: f32, t_ray: f32) -> bool {
        self.occluded_filtered(ray, t_min, t_max, t_ray, &|_, _| true)
    }

    /// Returns `true` if `ray` is occluded by any hit at motion time `t_ray in [0, 1]`
    /// for which `filter(mat_id, uv)` returns `true`.
    pub fn occluded_filtered(
        &self,
        ray: &Ray,
        t_min: f32,
        t_max: f32,
        t_ray: f32,
        filter: &dyn Fn(u32, Option<[f32; 2]>) -> bool,
    ) -> bool {
        if self.nodes.is_empty() || self.blases.is_empty() {
            return false;
        }
        let inv_dir = safe_inv_dir(ray.dir);
        if self.nodes[0]
            .bounds
            .intersect(ray.origin, inv_dir, t_max)
            .is_none()
        {
            return false;
        }

        let mut stack = [0usize; TRAVERSAL_STACK_SIZE];
        let mut sp = 1usize;
        stack[0] = 0;

        while sp > 0 {
            sp -= 1;
            let node_idx = stack[sp];
            let node = self.nodes[node_idx];

            if node.prim_count > 0 {
                let start = node.payload as usize;
                let end = start + node.prim_count as usize;
                for entry in &self.entries[start..end] {
                    let Some(blas) = self.blases.get(entry.instance.blas_id) else {
                        continue;
                    };
                    if entry
                        .world_bounds
                        .intersect(ray.origin, inv_dir, t_max)
                        .is_none()
                    {
                        continue;
                    }
                    let inv = entry.instance.inv_at(t_ray);
                    let local_ray = Ray {
                        origin: transform_point(inv, ray.origin),
                        dir: transform_dir(inv, ray.dir),
                    };
                    if blas.occluded_filtered(
                        &local_ray,
                        t_min,
                        t_max,
                        entry.instance.mat_id as u32,
                        filter,
                    ) {
                        return true;
                    }
                }
            } else {
                let left_idx = node_idx + 1;
                let right_idx = node.payload as usize;
                let left_t = self.nodes[left_idx]
                    .bounds
                    .intersect(ray.origin, inv_dir, t_max);
                let right_t = self.nodes[right_idx]
                    .bounds
                    .intersect(ray.origin, inv_dir, t_max);

                push_children_near_first(&mut stack, &mut sp, left_idx, left_t, right_idx, right_t);
            }
        }

        false
    }
}

// ---------------------------------------------------------------------------
// Shared SAH-binned BVH builder & traversal helpers
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Bin {
    bounds: Aabb,
    count: usize,
}

impl Bin {
    #[inline]
    fn empty() -> Self {
        Self {
            bounds: Aabb::empty(),
            count: 0,
        }
    }
}

fn build_bvh<T>(items: &mut [T], bounds_fn: fn(&T) -> Aabb) -> Vec<BvhNode> {
    let mut nodes = Vec::with_capacity(items.len() * 2);
    build_bvh_recursive(items, 0, items.len(), 0, bounds_fn, &mut nodes);
    nodes
}

fn build_bvh_recursive<T>(
    items: &mut [T],
    start: usize,
    end: usize,
    depth: usize,
    bounds_fn: fn(&T) -> Aabb,
    nodes: &mut Vec<BvhNode>,
) {
    let count = end - start;
    let mut node_bounds = Aabb::empty();
    let mut centroid_bounds = Aabb::empty();
    for item in &items[start..end] {
        let b = bounds_fn(item);
        node_bounds.grow_aabb(b);
        centroid_bounds.grow_point(b.centroid());
    }

    let node_idx = nodes.len();
    nodes.push(BvhNode {
        bounds: node_bounds,
        payload: start as u32,
        prim_count: count as u32,
    });

    if count <= BVH_LEAF_THRESHOLD || depth >= BVH_MAX_DEPTH {
        return;
    }

    let parent_area = node_bounds.surface_area();
    let mut best_axis = None;
    let mut best_split_pos = 0.0_f32;
    let mut best_cost = f32::INFINITY;

    for axis in 0..3 {
        let c_min = centroid_bounds.min[axis];
        let c_max = centroid_bounds.max[axis];
        let extent = c_max - c_min;
        if extent <= 1e-6 {
            continue;
        }

        let mut bins = [Bin::empty(); BVH_BINS];
        let scale = (BVH_BINS as f32) / extent;
        for item in &items[start..end] {
            let b = bounds_fn(item);
            let c = b.centroid()[axis];
            let bin_idx = (((c - c_min) * scale) as usize).min(BVH_BINS - 1);
            bins[bin_idx].count += 1;
            bins[bin_idx].bounds.grow_aabb(b);
        }

        let mut left_area = [0.0_f32; BVH_BINS - 1];
        let mut left_count = [0usize; BVH_BINS - 1];
        let mut l_box = Aabb::empty();
        let mut l_cnt = 0usize;
        for i in 0..(BVH_BINS - 1) {
            l_cnt += bins[i].count;
            l_box.grow_aabb(bins[i].bounds);
            left_count[i] = l_cnt;
            left_area[i] = l_box.surface_area();
        }

        let mut r_box = Aabb::empty();
        let mut r_cnt = 0usize;
        for i in (0..(BVH_BINS - 1)).rev() {
            r_cnt += bins[i + 1].count;
            r_box.grow_aabb(bins[i + 1].bounds);
            let r_area = r_box.surface_area();
            if left_count[i] == 0 || r_cnt == 0 {
                continue;
            }
            let cost = left_area[i] * (left_count[i] as f32) + r_area * (r_cnt as f32);
            if cost < best_cost {
                best_cost = cost;
                best_axis = Some(axis);
                best_split_pos = c_min + ((i + 1) as f32) * (extent / (BVH_BINS as f32));
            }
        }
    }

    let mid = if let Some(axis) = best_axis {
        let sah_cost = if parent_area > 0.0 {
            0.5 + best_cost / parent_area
        } else {
            best_cost
        };
        if sah_cost >= count as f32 && count <= BVH_LEAF_THRESHOLD * 2 {
            return;
        }
        let split = partition_slice(&mut items[start..end], |item| {
            bounds_fn(item).centroid()[axis] < best_split_pos
        });
        if split == 0 || split == count {
            start + count / 2
        } else {
            start + split
        }
    } else {
        start + count / 2
    };

    // Interior node: left child is placed immediately at `node_idx + 1`.
    build_bvh_recursive(items, start, mid, depth + 1, bounds_fn, nodes);
    let right_idx = nodes.len();
    build_bvh_recursive(items, mid, end, depth + 1, bounds_fn, nodes);

    nodes[node_idx].prim_count = 0;
    nodes[node_idx].payload = right_idx as u32;
}

fn partition_slice<T>(slice: &mut [T], mut pred: impl FnMut(&T) -> bool) -> usize {
    let mut left = 0usize;
    let mut right = slice.len();
    while left < right {
        if pred(&slice[left]) {
            left += 1;
        } else {
            right -= 1;
            slice.swap(left, right);
        }
    }
    left
}

/// Pushes hit children onto the traversal stack so the nearer child is popped first.
#[inline]
fn push_children_near_first(
    stack: &mut [usize; TRAVERSAL_STACK_SIZE],
    sp: &mut usize,
    left_idx: usize,
    left_t: Option<f32>,
    right_idx: usize,
    right_t: Option<f32>,
) {
    match (left_t, right_t) {
        (Some(lt), Some(rt)) => {
            // Push farther child first so nearer child is on top of the LIFO stack.
            if lt <= rt {
                if *sp + 2 <= TRAVERSAL_STACK_SIZE {
                    stack[*sp] = right_idx;
                    stack[*sp + 1] = left_idx;
                    *sp += 2;
                }
            } else if *sp + 2 <= TRAVERSAL_STACK_SIZE {
                stack[*sp] = left_idx;
                stack[*sp + 1] = right_idx;
                *sp += 2;
            }
        }
        (Some(_), None) => {
            if *sp < TRAVERSAL_STACK_SIZE {
                stack[*sp] = left_idx;
                *sp += 1;
            }
        }
        (None, Some(_)) => {
            if *sp < TRAVERSAL_STACK_SIZE {
                stack[*sp] = right_idx;
                *sp += 1;
            }
        }
        (None, None) => {}
    }
}

// ---------------------------------------------------------------------------
// Möller-Trumbore triangle intersection
// ---------------------------------------------------------------------------

// Keep the acceptance predicate and barycentric arithmetic shared with full
// closest-hit traversal. Visibility queries need only UVs for the alpha
// filter, not normals, tangents, positions or a full BlasHit payload.
#[inline]
fn intersect_tri_barycentric(
    tri: &PtTri, ray: &Ray, t_min: f32, t_max: f32,
) -> Option<(f32, f32, f32, f32, [f32; 3], [f32; 3])> {
    let e1 = sub3(tri.p[1], tri.p[0]);
    let e2 = sub3(tri.p[2], tri.p[0]);
    let h = cross3(ray.dir, e2);
    let a = dot3(e1, h);
    if a.abs() < PARALLEL_EPS {
        return None;
    }

    let f = 1.0 / a;
    let s = sub3(ray.origin, tri.p[0]);
    let u = f * dot3(s, h);
    if !(-TRI_EPS..=1.0 + TRI_EPS).contains(&u) {
        return None;
    }

    let q = cross3(s, e1);
    let v = f * dot3(ray.dir, q);
    if v < -TRI_EPS || u + v > 1.0 + TRI_EPS {
        return None;
    }

    let t = f * dot3(e2, q);
    if t < t_min || t > t_max {
        return None;
    }

    let uc = u.clamp(0.0, 1.0);
    let vc = v.clamp(0.0, 1.0 - uc);
    let wc = (1.0 - uc - vc).max(0.0);

    Some((t, uc, vc, wc, e1, e2))
}

#[inline]
fn intersect_tri_visibility(
    tri: &PtTri, ray: &Ray, t_min: f32, t_max: f32,
) -> Option<Option<[f32; 2]>> {
    let (_, uc, vc, wc, _, _) = intersect_tri_barycentric(tri, ray, t_min, t_max)?;
    Some(if tri.has_uv {
        Some([
            wc * tri.uv[0][0] + uc * tri.uv[1][0] + vc * tri.uv[2][0],
            wc * tri.uv[0][1] + uc * tri.uv[1][1] + vc * tri.uv[2][1],
        ])
    } else { None })
}

#[inline]
fn intersect_tri(
    tri: &PtTri,
    tri_idx: usize,
    ray: &Ray,
    t_min: f32,
    t_max: f32,
) -> Option<BlasHit> {
    let (t, uc, vc, wc, e1, e2) = intersect_tri_barycentric(tri, ray, t_min, t_max)?;

    let geom_normal = normalize3(cross3(e1, e2));
    let interp_n = add3(
        add3(mul_s3(tri.n[0], wc), mul_s3(tri.n[1], uc)),
        mul_s3(tri.n[2], vc),
    );
    let shading_normal = if dot3(interp_n, interp_n) > 1e-12 {
        normalize3(interp_n)
    } else {
        geom_normal
    };

    let uv = if tri.has_uv {
        [
            wc * tri.uv[0][0] + uc * tri.uv[1][0] + vc * tri.uv[2][0],
            wc * tri.uv[0][1] + uc * tri.uv[1][1] + vc * tri.uv[2][1],
        ]
    } else {
        [0.0, 0.0]
    };

    let (tangent, bitangent, has_tangent) = if tri.has_uv {
        let du1 = tri.uv[1][0] - tri.uv[0][0];
        let dv1 = tri.uv[1][1] - tri.uv[0][1];
        let du2 = tri.uv[2][0] - tri.uv[0][0];
        let dv2 = tri.uv[2][1] - tri.uv[0][1];
        let det = du1 * dv2 - du2 * dv1;
        if det.is_finite() && det.abs() > 1e-8 {
            let inv_det = 1.0 / det;
            let raw_t = mul_s3(sub3(mul_s3(e1, dv2), mul_s3(e2, dv1)), inv_det);
            let raw_b = mul_s3(sub3(mul_s3(e2, du1), mul_s3(e1, du2)), inv_det);
            if dot3(raw_t, raw_t) > 1e-12 && dot3(raw_b, raw_b) > 1e-12 {
                (raw_t, raw_b, true)
            } else {
                ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], false)
            }
        } else {
            ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], false)
        }
    } else {
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], false)
    };

    Some(BlasHit {
        t,
        u: uc,
        v: vc,
        tri_idx,
        local_pos: add3(ray.origin, mul_s3(ray.dir, t)),
        geom_normal,
        shading_normal,
        uv,
        has_uv: tri.has_uv,
        tangent,
        bitangent,
        has_tangent,
    })
}

// ---------------------------------------------------------------------------
// Math & 3x4 matrix helpers
// ---------------------------------------------------------------------------

#[inline]
fn safe_inv_dir(dir: [f32; 3]) -> [f32; 3] {
    [1.0 / dir[0], 1.0 / dir[1], 1.0 / dir[2]]
}

#[inline]
fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
fn mul_s3(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

#[inline]
fn neg3(a: [f32; 3]) -> [f32; 3] {
    [-a[0], -a[1], -a[2]]
}

#[inline]
fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
fn normalize3(a: [f32; 3]) -> [f32; 3] {
    let len_sq = dot3(a, a);
    if len_sq > 1e-24 {
        mul_s3(a, 1.0 / len_sq.sqrt())
    } else {
        [0.0, 1.0, 0.0]
    }
}

#[inline]
fn identity_mat3() -> [[f32; 3]; 3] {
    [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
}

/// Converts an `[x, y, z, w]` quaternion into a row-major 3x3 rotation matrix.
///
/// The quaternion is normalized first; degenerate or non-finite inputs fall back to identity.
#[inline]
fn quat_to_mat3(q: [f32; 4]) -> [[f32; 3]; 3] {
    let [x, y, z, w] = q;
    let len_sq = x * x + y * y + z * z + w * w;
    if !len_sq.is_finite() || len_sq <= 1e-12 {
        return identity_mat3();
    }
    let inv = 1.0 / len_sq.sqrt();
    let x = x * inv;
    let y = y * inv;
    let z = z * inv;
    let w = w * inv;
    [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - z * w),
            2.0 * (x * z + y * w),
        ],
        [
            2.0 * (x * y + z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - x * w),
        ],
        [
            2.0 * (x * z - y * w),
            2.0 * (y * z + x * w),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ]
}

#[inline]
fn identity_mat3x4() -> [[f32; 4]; 3] {
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
    ]
}

fn invert_mat3x4(m: [[f32; 4]; 3]) -> [[f32; 4]; 3] {
    let a00 = m[0][0];
    let a01 = m[0][1];
    let a02 = m[0][2];
    let a10 = m[1][0];
    let a11 = m[1][1];
    let a12 = m[1][2];
    let a20 = m[2][0];
    let a21 = m[2][1];
    let a22 = m[2][2];

    let c00 = a11 * a22 - a12 * a21;
    let c01 = a12 * a20 - a10 * a22;
    let c02 = a10 * a21 - a11 * a20;

    let det = a00 * c00 + a01 * c01 + a02 * c02;
    if det.abs() < 1e-12 {
        return identity_mat3x4();
    }
    let inv_det = 1.0 / det;

    let r00 = c00 * inv_det;
    let r01 = (a02 * a21 - a01 * a22) * inv_det;
    let r02 = (a01 * a12 - a02 * a11) * inv_det;

    let r10 = c01 * inv_det;
    let r11 = (a00 * a22 - a02 * a20) * inv_det;
    let r12 = (a02 * a10 - a00 * a12) * inv_det;

    let r20 = c02 * inv_det;
    let r21 = (a01 * a20 - a00 * a21) * inv_det;
    let r22 = (a00 * a11 - a01 * a10) * inv_det;

    let tx = m[0][3];
    let ty = m[1][3];
    let tz = m[2][3];

    [
        [r00, r01, r02, -(r00 * tx + r01 * ty + r02 * tz)],
        [r10, r11, r12, -(r10 * tx + r11 * ty + r12 * tz)],
        [r20, r21, r22, -(r20 * tx + r21 * ty + r22 * tz)],
    ]
}

#[inline]
fn lerp_mat3x4(a: [[f32; 4]; 3], b: [[f32; 4]; 3], t: f32) -> [[f32; 4]; 3] {
    let mut out = [[0.0_f32; 4]; 3];
    for r in 0..3 {
        for c in 0..4 {
            out[r][c] = a[r][c] + (b[r][c] - a[r][c]) * t;
        }
    }
    out
}

#[inline]
fn transform_point(m: [[f32; 4]; 3], p: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2] + m[0][3],
        m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2] + m[1][3],
        m[2][0] * p[0] + m[2][1] * p[1] + m[2][2] * p[2] + m[2][3],
    ]
}

#[inline]
fn transform_dir(m: [[f32; 4]; 3], d: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * d[0] + m[0][1] * d[1] + m[0][2] * d[2],
        m[1][0] * d[0] + m[1][1] * d[1] + m[1][2] * d[2],
        m[2][0] * d[0] + m[2][1] * d[1] + m[2][2] * d[2],
    ]
}

#[inline]
fn transform_normal_inv_transpose(inv: [[f32; 4]; 3], n: [f32; 3]) -> [f32; 3] {
    [
        inv[0][0] * n[0] + inv[1][0] * n[1] + inv[2][0] * n[2],
        inv[0][1] * n[0] + inv[1][1] * n[1] + inv[2][1] * n[2],
        inv[0][2] * n[0] + inv[1][2] * n[1] + inv[2][2] * n[2],
    ]
}

fn transform_aabb(m: [[f32; 4]; 3], b: Aabb) -> Aabb {
    if b.min[0] > b.max[0] || b.min[1] > b.max[1] || b.min[2] > b.max[2] {
        return Aabb::empty();
    }
    let center = [
        0.5 * (b.min[0] + b.max[0]),
        0.5 * (b.min[1] + b.max[1]),
        0.5 * (b.min[2] + b.max[2]),
    ];
    let extent = [
        0.5 * (b.max[0] - b.min[0]),
        0.5 * (b.max[1] - b.min[1]),
        0.5 * (b.max[2] - b.min[2]),
    ];
    let wc = transform_point(m, center);
    let we = [
        m[0][0].abs() * extent[0] + m[0][1].abs() * extent[1] + m[0][2].abs() * extent[2],
        m[1][0].abs() * extent[0] + m[1][1].abs() * extent[1] + m[1][2].abs() * extent[2],
        m[2][0].abs() * extent[0] + m[2][1].abs() * extent[1] + m[2][2].abs() * extent[2],
    ];
    Aabb {
        min: sub3(wc, we),
        max: add3(wc, we),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit_tri() -> PtTri {
        let n = [0.0, 0.0, 1.0];
        PtTri {
            p: [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [0.0, 1.0, 0.0]],
            n: [n, n, n],
            uv: [[0.0, 0.0], [1.0, 0.0], [0.5, 1.0]],
            has_uv: true,
        }
    }

    #[test]
    fn visibility_hit_matches_full_hit_uv_bits() {
        for has_uv in [false, true] {
            let mut tri = unit_tri();
            tri.has_uv = has_uv;
            for iy in -12..=12 {
                for ix in -12..=12 {
                    for sign in [-1.0, 1.0] {
                        let ray = Ray {
                            origin: [ix as f32 * 0.1, iy as f32 * 0.1, sign * 2.0],
                            dir: [0.0, 0.0, -sign],
                        };
                        for (lo, hi) in [(0.0, 10.0), (2.0, 2.0), (0.0, 1.99)] {
                            let full = intersect_tri(&tri, 0, &ray, lo, hi)
                                .map(|hit| if hit.has_uv { Some(hit.uv.map(f32::to_bits)) } else { None });
                            let fast = intersect_tri_visibility(&tri, &ray, lo, hi)
                                .map(|uv| uv.map(|uv| uv.map(f32::to_bits)));
                            assert_eq!(fast, full);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn blas_single_triangle_hit_and_miss() {
        let blas = Blas::build(vec![unit_tri()]);
        let hit_ray = Ray {
            origin: [0.0, 0.0, 2.0],
            dir: [0.0, 0.0, -1.0],
        };
        let hit = blas.intersect(&hit_ray, 1e-4, 100.0).expect("should hit");
        assert!((hit.t - 2.0).abs() < 1e-5);
        assert!(hit.geom_normal[2] > 0.999);
        assert!(blas.occluded(&hit_ray, 1e-4, 100.0));

        let miss_ray = Ray {
            origin: [3.0, 3.0, 2.0],
            dir: [0.0, 0.0, -1.0],
        };
        assert!(blas.intersect(&miss_ray, 1e-4, 100.0).is_none());
        assert!(!blas.occluded(&miss_ray, 1e-4, 100.0));
    }

    #[test]
    fn tlas_instanced_transformed_hit_and_shadow_occlusion() {
        let blas = Blas::build(vec![unit_tri()]);
        // Translate by (5, 0, -4) and scale by (2, 2, 1)
        let mat = [
            [2.0, 0.0, 0.0, 5.0],
            [0.0, 2.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, -4.0],
        ];
        let inst = Instance::from_mat3x4(0, 7, 42, mat, None);
        let tlas = Tlas::build(vec![blas], vec![inst]);

        let ray = Ray {
            origin: [5.0, 0.0, 0.0],
            dir: [0.0, 0.0, -1.0],
        };
        let hit = tlas.intersect(&ray, 1e-4, 100.0, 0.0).expect("should hit");
        assert!((hit.t - 4.0).abs() < 1e-4);
        assert!((hit.world_pos[0] - 5.0).abs() < 1e-4);
        assert!((hit.world_pos[2] + 4.0).abs() < 1e-4);
        assert_eq!(hit.mat_id, 7);
        assert_eq!(hit.instance_id, 0);
        assert_eq!(hit.seed, 42);
        assert!(hit.front_face);
        assert!(tlas.occluded(&ray, 1e-4, 100.0, 0.0));
        assert!(!tlas.occluded(&ray, 1e-4, 3.0, 0.0));
    }

    #[test]
    fn tlas_motion_blur_interpolates_instance_position_at_midpoint() {
        let blas = Blas::build(vec![unit_tri()]);
        let m0 = [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
        ];
        let m1 = [
            [1.0, 0.0, 0.0, 10.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
        ];
        let inst = Instance::from_mat3x4(0, 1, 99, m0, Some(m1));
        let tlas = Tlas::build(vec![blas], vec![inst]);

        let mid_ray = Ray {
            origin: [5.0, 0.0, 3.0],
            dir: [0.0, 0.0, -1.0],
        };
        assert!(tlas.intersect(&mid_ray, 1e-4, 100.0, 0.0).is_none());
        assert!(tlas.intersect(&mid_ray, 1e-4, 100.0, 1.0).is_none());
        let hit = tlas
            .intersect(&mid_ray, 1e-4, 100.0, 0.5)
            .expect("should hit at t_ray=0.5");
        assert!((hit.t - 3.0).abs() < 1e-4);
    }

    #[test]
    fn tlas_instance_from_trs_rotates_and_scales_cleanly() {
        let blas = Blas::build(vec![unit_tri()]);
        // Rotate -90 degrees about +X: local (x, y, 0) -> (x, 0, -y), local +Z -> +Y.
        let s = std::f32::consts::FRAC_1_SQRT_2;
        let rot_quat = [-s, 0.0, 0.0, s];
        let pos = [10.0, 5.0, -3.0];
        let scale = [2.0, 1.0, 3.0];
        let inst = Instance::from_trs(0, 11, 77, pos, rot_quat, scale);
        let tlas = Tlas::build(vec![blas], vec![inst]);

        // World vertices become (8, 5, -2), (12, 5, -2), (10, 5, -3): a horizontal triangle at y = 5.
        let ray = Ray {
            origin: [10.0, 20.0, -2.5],
            dir: [0.0, -1.0, 0.0],
        };
        let hit = tlas.intersect(&ray, 1e-4, 100.0, 0.0).expect("should hit");
        assert!((hit.t - 15.0).abs() < 1e-4, "t={}", hit.t);
        assert!((hit.world_pos[0] - 10.0).abs() < 1e-4, "{:?}", hit.world_pos);
        assert!((hit.world_pos[1] - 5.0).abs() < 1e-4, "{:?}", hit.world_pos);
        assert!((hit.world_pos[2] + 2.5).abs() < 1e-4, "{:?}", hit.world_pos);
        assert_eq!(hit.mat_id, 11);
        assert_eq!(hit.seed, 77);
        assert!(hit.front_face, "ray from above should see the front face");

        // The reported world position must map back to the local hit point (0, -0.5, 0).
        let local = transform_point(inst.inv, hit.world_pos);
        assert!(local[0].abs() < 1e-4, "local={local:?}");
        assert!((local[1] + 0.5).abs() < 1e-4, "local={local:?}");
        assert!(local[2].abs() < 1e-4, "local={local:?}");

        // A ray offset outside the scaled+rotated triangle must miss.
        let miss_ray = Ray {
            origin: [10.0, 20.0, -1.0],
            dir: [0.0, -1.0, 0.0],
        };
        assert!(tlas.intersect(&miss_ray, 1e-4, 100.0, 0.0).is_none());
    }

    #[test]
    fn tlas_handles_1000_instances_cleanly() {
        let blas = Blas::build(vec![unit_tri()]);
        let instances: Vec<Instance> = (0..1000)
            .map(|i| {
                let x = (i % 40) as f32 * 3.0;
                let y = (i / 40) as f32 * 3.0;
                let mat = [
                    [1.0, 0.0, 0.0, x],
                    [0.0, 1.0, 0.0, y],
                    [0.0, 0.0, 1.0, 0.0],
                ];
                Instance::from_mat3x4(0, i as usize, i as u32, mat, None)
            })
            .collect();
        let tlas = Tlas::build(vec![blas], instances);

        // Instance 523 -> x = (523 % 40) * 3 = 3 * 3 = 9, y = (523 / 40) * 3 = 13 * 3 = 39
        let ray = Ray {
            origin: [9.0, 39.0, 5.0],
            dir: [0.0, 0.0, -1.0],
        };
        let hit = tlas.intersect(&ray, 1e-4, 100.0, 0.0).expect("should hit");
        assert_eq!(hit.instance_id, 523);
        assert_eq!(hit.mat_id, 523);
        assert!((hit.t - 5.0).abs() < 1e-4);
    }
}
