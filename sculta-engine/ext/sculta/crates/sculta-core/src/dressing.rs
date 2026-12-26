//! Deterministic conservative ground dressing, opt-in. Named obstacles and
//! placed props protect complete XY footprints; explicit keepouts are 3D boxes.
//! Planting places an actual support vertex on an upward triangle and rejects
//! any higher upward surface beneath the footprint. No rigid-body settle or
//! general mesh intersection solver.
use crate::{
    instancing::Trs,
    math::{Aabb, Vec3},
    PolyMesh, Scene,
};
use std::collections::HashMap;

pub const MAX_PLACEMENTS: usize = 4000;
pub const MAX_ATTEMPTS: usize = 128_000;
const MAX_TRIANGLES: usize = 262_144;
const MAX_OBSTACLES: usize = 16_384;
const MAX_VERTICES: usize = 262_144;
const MAX_WORK: usize = 32_000_000;
const LIMIT: f64 = 1_000_000.;

#[derive(Debug, Clone)]
pub struct DressingOpts {
    pub count: usize,
    pub density: f64,
    pub attempts: usize,
    pub seed: u32,
    pub min_dist: f64,
    pub clearance: f64,
    pub avoid: Vec<String>,
    pub keepout: Vec<Aabb>,
    pub scale_min: f64,
    pub scale_max: f64,
    pub normal_align: f64,
    pub tilt: f64,
    pub max_slope: f64,
    pub z_offset: f64,
    pub plant: bool,
}
impl Default for DressingOpts {
    fn default() -> Self {
        Self {
            count: 200,
            density: 1.,
            attempts: 3200,
            seed: 1,
            min_dist: 0.,
            clearance: 0.,
            avoid: vec![],
            keepout: vec![],
            scale_min: 1.,
            scale_max: 1.,
            normal_align: 1.,
            tilt: 0.,
            max_slope: 45.,
            z_offset: 0.,
            plant: true,
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct DressingResult {
    pub transforms: Vec<Trs>,
    pub target: usize,
    pub attempted: usize,
}

impl DressingOpts {
    fn validate(&self) -> Result<(), String> {
        if !(1..=MAX_PLACEMENTS).contains(&self.count)
            || !(1..=MAX_ATTEMPTS).contains(&self.attempts)
            || !(0.000001..=10_000.).contains(&self.density)
            || !(0.0..=1000.).contains(&self.min_dist)
            || !(0.0..=1000.).contains(&self.clearance)
            || !(0.001..=100.).contains(&self.scale_min)
            || !(self.scale_min..=100.).contains(&self.scale_max)
            || !(0.0..=1.).contains(&self.normal_align)
            || !(0.0..=45.).contains(&self.tilt)
            || !(0.0..=89.).contains(&self.max_slope)
            || !(0.0..=100.).contains(&self.z_offset)
            || self.keepout.len() > 256
            || !self.keepout.iter().copied().all(valid)
            || self.avoid.len() > 128
            || self.avoid.iter().any(|s| s.is_empty())
        {
            return Err("E_DRESSING_INPUT: invalid count/attempts, bounds, spacing, scale, angle or keep-out volume".into());
        }
        Ok(())
    }
}
fn finite(v: Vec3) -> bool {
    v.is_finite() && v.x.abs().max(v.y.abs()).max(v.z.abs()) <= LIMIT
}
fn valid(b: Aabb) -> bool {
    b.is_valid() && finite(b.min) && finite(b.max)
}
fn bb_of(v: &[Vec3]) -> Aabb {
    let mut b = Aabb::empty();
    for &p in v {
        b.include(p)
    }
    b
}
fn united(a: Aabb, b: Aabb) -> Aabb {
    Aabb {
        min: a.min.min(b.min),
        max: a.max.max(b.max),
    }
}
fn pad_xy(b: Aabb, p: f64) -> Aabb {
    Aabb {
        min: b.min - Vec3::new(p, p, 0.),
        max: b.max + Vec3::new(p, p, 0.),
    }
}
fn footprint(mut b: Aabb) -> Aabb {
    b.min.z = -LIMIT * 2.;
    b.max.z = LIMIT * 2.;
    b
}
fn overlaps_xy(a: Aabb, b: Aabb) -> bool {
    a.min.x <= b.max.x && a.max.x >= b.min.x && a.min.y <= b.max.y && a.max.y >= b.min.y
}
fn prefix(name: &str, pat: &str) -> bool {
    name == pat || name.strip_prefix(pat).is_some_and(|t| t.starts_with('_'))
}
struct Work(usize);
impl Work {
    fn check(&mut self) -> Result<(), String> {
        self.0 += 1;
        if self.0 > MAX_WORK {
            Err("E_DRESSING_BUDGET: comparison budget exhausted; reduce attempts, count or geometry".into())
        } else {
            Ok(())
        }
    }
}
/// Balanced immutable XY BVH for ground and named obstacles. Large obstacle
/// slabs don't occupy all spatial hash cells. Traversal has bounded work.
struct Bvh {
    bb: Aabb,
    child: Option<(Box<Bvh>, Box<Bvh>)>,
    ids: Vec<usize>,
}
impl Bvh {
    fn new(b: &[Aabb], mut ids: Vec<usize>) -> Option<Box<Self>> {
        let bounds = ids.iter().map(|&i| b[i]).reduce(united)?;
        let child = if ids.len() > 8 {
            let size = bounds.size();
            let x = size.x >= size.y;
            ids.sort_unstable_by(|&a, &b0| {
                let ca = b[a].center();
                let cb = b[b0].center();
                (if x {
                    ca.x.total_cmp(&cb.x)
                } else {
                    ca.y.total_cmp(&cb.y)
                })
                .then(a.cmp(&b0))
            });
            let tail = ids.split_off(ids.len() / 2);
            Some((Self::new(b, std::mem::take(&mut ids))?, Self::new(b, tail)?))
        } else {
            None
        };
        Some(Box::new(Self {
            bb: bounds,
            child,
            ids,
        }))
    }
    fn any(
        &self,
        b: Aabb,
        work: &mut Work,
        f: &mut impl FnMut(usize) -> bool,
    ) -> Result<bool, String> {
        work.check()?;
        if !overlaps_xy(self.bb, b) {
            return Ok(false);
        }
        if let Some((a, z)) = &self.child {
            return Ok(a.any(b, work, f)? || z.any(b, work, f)?);
        }
        for &i in &self.ids {
            work.check()?;
            if f(i) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
#[derive(Clone, Copy)]
struct Face {
    p: [Vec3; 3],
    n: Vec3,
    bb: Aabb,
    area: f64,
}
fn top_faces(m: &PolyMesh) -> Result<Vec<Face>, String> {
    if m.verts.len() > MAX_VERTICES || m.verts.iter().any(|&v| !finite(v)) {
        return Err("E_DRESSING_BUDGET: invalid/excessive ground vertices".into());
    }
    let corners = m.faces.iter().try_fold(0usize, |n, f| {
        n.checked_add(f.verts.len().saturating_sub(2))
    });
    if !corners.is_some_and(|n| n <= MAX_TRIANGLES) {
        return Err("E_DRESSING_BUDGET: too many ground triangles".into());
    }
    let mut out = Vec::with_capacity(corners.unwrap_or_default());
    for i in 0..m.faces.len() {
        for idx in m.triangulate_face(i) {
            if idx.iter().any(|&j| j >= m.verts.len()) {
                return Err("invalid ground face".into());
            }
            let p = idx.map(|j| m.verts[j]);
            let axis = (p[1] - p[0]).cross(p[2] - p[0]);
            let d = axis.len();
            if d <= 1e-12 || axis.z <= 0. {
                continue;
            }
            out.push(Face {
                p,
                n: axis / d,
                bb: bb_of(&p),
                area: d * 0.5,
            })
        }
    }
    Ok(out)
}
/// Clip the intersecting triangle to the XY footprint. Because the support
/// tangent is planar, positive signed height at any clipped vertex is enough
/// to reject. This catches local ridges beyond the sampled triangle.
fn terrain_above(f: &Face, b: Aabb, at: Vec3, n: Vec3) -> bool {
    if !overlaps_xy(f.bb, b) || f.p.iter().all(|&p| (p - at).dot(n) <= 1e-7) {
        return false;
    }
    let mut poly = [Vec3::ZERO; 8];
    poly[..3].copy_from_slice(&f.p);
    let mut len = 3;
    for (axis, edge, sign) in [
        (0, b.min.x, 1.),
        (0, b.max.x, -1.),
        (1, b.min.y, 1.),
        (1, b.max.y, -1.),
    ] {
        if len == 0 {
            return false;
        }
        let prev = poly;
        let dist = |p: Vec3| sign * ((if axis == 0 { p.x } else { p.y }) - edge);
        let mut count = 0;
        let mut a = prev[len - 1];
        let mut ad = dist(a);
        for &p in &prev[..len] {
            let bd = dist(p);
            if (ad >= 0.) != (bd >= 0.) {
                if count >= poly.len() {
                    return true;
                }
                poly[count] = a.lerp(p, ad / (ad - bd));
                count += 1
            }
            if bd >= 0. {
                if count >= poly.len() {
                    return true;
                }
                poly[count] = p;
                count += 1
            }
            a = p;
            ad = bd;
        }
        len = count;
    }
    poly[..len].iter().any(|&p| (p - at).dot(n) > 1e-7)
}
struct Rng(u64);
impl Rng {
    fn f(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((x ^ (x >> 31)) >> 11) as f64 * (1. / 9007199254740992.)
    }
}
fn qmul(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}
fn orient(up: Vec3, yaw: f64, tx: f64, ty: f64) -> [f64; 4] {
    let q = [-up.y, up.x, 0., 1. + up.z];
    let len = q.iter().map(|x| x * x).sum::<f64>().sqrt();
    let q = q.map(|x| x / len);
    let (a, b) = (yaw * 0.5).sin_cos();
    let (c, d) = (tx * 0.5).sin_cos();
    let (e, f) = (ty * 0.5).sin_cos();
    let r = qmul(
        q,
        qmul([0., 0., a, b], qmul([0., e, 0., f], [c, 0., 0., d])),
    );
    let len = r.iter().map(|x| x * x).sum::<f64>().sqrt();
    r.map(|x| x / len)
}
/// Plan transforms only. Caller commits using native Arc-backed instancing.
/// The prototype family is the exact part name and all part_name_* meshes.
pub fn place(
    scene: &Scene,
    on: &str,
    part: &str,
    o: &DressingOpts,
) -> Result<DressingResult, String> {
    o.validate()?;
    if on.is_empty() || part.is_empty() || prefix(on, part) {
        return Err("E_DRESSING_INPUT: ground cannot be its own scatter prototype".into());
    }
    let ground = scene
        .get_part(on)
        .map_err(|_| format!("unknown ground '{on}'"))?;
    let triangles = top_faces(ground)?;
    let mut weighted = Vec::new();
    let mut area = 0.;
    let min_z = o.max_slope.to_radians().cos();
    for (i, f) in triangles.iter().enumerate() {
        if f.n.z + 1e-12 >= min_z {
            area += f.area;
            weighted.push((area, i))
        }
    }
    let target = ((area * o.density).round() as usize).min(o.count);
    let mut proto = Vec::new();
    let mut nparts: usize = 0;
    for name in scene.part_names() {
        if !prefix(&name, part) {
            continue;
        }
        let m = scene.get_part(&name).map_err(|e| e.to_string())?;
        nparts += 1;
        if nparts > 64 || proto.len().saturating_add(m.verts.len()) > MAX_VERTICES {
            return Err("E_DRESSING_BUDGET: excessive prototype vertices or parts".into());
        }
        if m.verts.iter().any(|&v| !finite(v)) {
            return Err("invalid prototype vertices".into());
        }
        proto.extend_from_slice(&m.verts);
    }
    if proto.is_empty() {
        return Err(format!("unknown/empty scatter prototype '{part}'"));
    }
    if nparts.saturating_mul(o.count) > 16_000 {
        return Err("E_DRESSING_BUDGET: at most 16000 instance nodes".into());
    }
    let model = bb_of(&proto);
    let diag = model.size().len();
    if !diag.is_finite() || diag <= 1e-9 || diag * o.scale_max > 100_000. {
        return Err("E_DRESSING_INPUT: invalid prototype extent".into());
    }

    let mut boxes = o.keepout.clone();
    let mut seen = vec![false; o.avoid.len()];
    let mut cache = HashMap::new();
    for (i, node) in scene.placed_nodes().enumerate() {
        if i >= 100_000 {
            return Err("E_DRESSING_BUDGET: excessive scene nodes".into());
        }
        let mut matched = false;
        for (i, pat) in o.avoid.iter().enumerate() {
            if prefix(node.name, pat) {
                if node.name == on {
                    return Err("E_DRESSING_INPUT: avoid cannot include ground".into());
                }
                seen[i] = true;
                matched = true
            }
        }
        if !matched {
            continue;
        }
        let id = std::sync::Arc::as_ptr(node.mesh) as usize;
        let bb = *cache.entry(id).or_insert_with(|| node.mesh.aabb());
        let b = node.trs.transform_aabb(bb);
        if !valid(b) {
            return Err("E_DRESSING_INPUT: invalid obstacle bounds".into());
        }
        if boxes.len() >= MAX_OBSTACLES {
            return Err("E_DRESSING_BUDGET: too many keep-out volumes".into());
        }
        boxes.push(footprint(b));
    }
    if let Some(i) = seen.iter().position(|x| !*x) {
        return Err(format!(
            "E_DRESSING_INPUT: unknown obstacle '{}'",
            o.avoid[i]
        ));
    }
    if target == 0 {
        return Ok(DressingResult {
            transforms: vec![],
            target,
            attempted: 0,
        });
    }
    let obstacles = Bvh::new(&boxes, (0..boxes.len()).collect());
    let faces: Vec<Aabb> = triangles.iter().map(|f| f.bb).collect();
    let terrain = if o.plant {
        Bvh::new(&faces, (0..faces.len()).collect())
    } else {
        None
    };
    // For surface-aligned, untilted props the exact minimum-Z local vertex
    // supplies a support for any yaw and uniform scale; no O(V) query needed.
    let fixed = (o.normal_align == 1. && o.tilt == 0.).then(|| {
        proto
            .iter()
            .copied()
            .min_by(|a, b| a.z.total_cmp(&b.z))
            .unwrap_or(Vec3::ZERO)
    });
    // Model diameter bounds all rotated footprint widths and anchor-to-center
    // distances; 2 neighbouring cells cover both spacing and footprint tests.
    let cell = (diag * o.scale_max + o.clearance.max(o.min_dist)).max(1e-6);
    let key = |p: Vec3| ((p.x / cell).floor() as i64, (p.y / cell).floor() as i64);
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut used: Vec<(Aabb, Vec3)> = Vec::with_capacity(target);
    let mut transforms = Vec::with_capacity(target);
    let mut rng = Rng(o.seed as u64);
    let mut work = Work(0);
    let mut attempted = 0;
    for _ in 0..o.attempts {
        if transforms.len() == target {
            break;
        }
        attempted += 1;
        let u = rng.f() * area;
        let fi = weighted[weighted
            .partition_point(|&(acc, _)| acc <= u)
            .min(weighted.len() - 1)]
        .1;
        let f = triangles[fi];
        let a = rng.f().sqrt();
        let b = rng.f();
        let p = f.p[0] * (1. - a) + f.p[1] * (a * (1. - b)) + f.p[2] * (a * b);
        let up = (Vec3::Z * (1. - o.normal_align) + f.n * o.normal_align).normalized();
        let yaw = rng.f() * std::f64::consts::TAU;
        let tx = (rng.f() * 2. - 1.) * o.tilt.to_radians();
        let ty = (rng.f() * 2. - 1.) * o.tilt.to_radians();
        let s = o.scale_min + (o.scale_max - o.scale_min) * rng.f();
        let mut t = Trs {
            rotation: orient(up, yaw, tx, ty),
            scale: [s; 3],
            translation: [0.; 3],
        };
        let contact = if o.plant {
            let support = if let Some(v) = fixed {
                t.apply_point(v)
            } else {
                let mat = t.linear_mat3();
                let mut best = None::<(f64, Vec3)>;
                for &v in &proto {
                    work.check()?;
                    let w = v.mul_mat3(&mat);
                    let h = w.dot(f.n);
                    if best.is_none_or(|(z, _)| h < z) {
                        best = Some((h, w))
                    }
                }
                best.map(|(_, v)| v).unwrap_or(Vec3::ZERO)
            };
            p + Vec3::Z * o.z_offset - support
        } else {
            p + Vec3::Z * o.z_offset
        };
        t.translation = contact.to_array();
        let actual = t.transform_aabb(model);
        if !valid(actual) {
            return Err("E_DRESSING_INPUT: transformed bounds exceed world range".into());
        }
        let clear = pad_xy(actual, o.clearance + 1e-8);
        if obstacles
            .as_ref()
            .map(|tree| tree.any(clear, &mut work, &mut |i| clear.overlaps(&boxes[i], 1e-8)))
            .transpose()?
            .unwrap_or(false)
        {
            continue;
        }
        if let Some(h) = &terrain {
            if h.any(actual, &mut work, &mut |i| {
                i != fi && terrain_above(&triangles[i], actual, p + Vec3::Z * o.z_offset, f.n)
            })? {
                continue;
            }
        }
        let center = actual.center();
        let k = key(center);
        let mut collide = false;
        'cells: for dy in -2..=2 {
            for dx in -2..=2 {
                if let Some(ids) = grid.get(&(k.0 + dx, k.1 + dy)) {
                    for &i in ids {
                        work.check()?;
                        let (bb, anchor) = used[i];
                        let d = anchor - center;
                        if overlaps_xy(clear, bb)
                            || d.x * d.x + d.y * d.y < (o.min_dist + 1e-8).powi(2)
                        {
                            collide = true;
                            break 'cells;
                        }
                    }
                }
            }
        }
        if collide {
            continue;
        }
        grid.entry(k).or_default().push(used.len());
        used.push((actual, center));
        transforms.push(t);
    }
    Ok(DressingResult {
        transforms,
        target,
        attempted,
    })
}
