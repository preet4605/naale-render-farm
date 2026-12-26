//! Sculta v2 Wave 2: hair (ribbon strand cards and surface-rooted strand scatter).

use crate::math::Vec3;
use crate::mesh::PolyMesh;
use smallvec::smallvec;

/// Options for [`hair_cards`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HairCardOpts {
    /// Root width in metres, `> 0`.
    pub width: f64,
    /// Width multiplier at the tip, in `0..=1`.
    pub tip_scale: f64,
    /// Number of quads along each curve (`>= 1`).
    pub segments_per_curve: usize,
    /// Total twist from root to tip about the curve tangent, in radians.
    pub twist_rad: f64,
    /// Direction the card face should roughly face (e.g. outward from the head).
    pub normal_hint: [f64; 3],
    /// Operation id recorded on every generated face.
    pub op_id: u32,
}

fn rotate_about(v: Vec3, axis: Vec3, angle: f64) -> Vec3 {
    let a = axis.normalized();
    let (s, c) = angle.sin_cos();
    v * c + a.cross(v) * s + a * (a.dot(v) * (1.0 - c))
}

fn least_aligned_world_axis(v: Vec3) -> Vec3 {
    let ax = v.x.abs();
    let ay = v.y.abs();
    let az = v.z.abs();
    if ax <= ay && ax <= az {
        Vec3::X
    } else if ay <= az {
        Vec3::Y
    } else {
        Vec3::Z
    }
}

fn resample_polyline(curve: &[[f64; 3]], segments: usize) -> Result<Vec<Vec3>, String> {
    let pts: Vec<Vec3> = curve.iter().map(|&p| Vec3::from_array(p)).collect();
    let mut cumulative = Vec::with_capacity(pts.len());
    let mut total = 0.0;
    cumulative.push(0.0);
    for i in 1..pts.len() {
        let d = (pts[i] - pts[i - 1]).len();
        if !d.is_finite() {
            return Err("hair_cards: non-finite arc length".into());
        }
        total += d;
        cumulative.push(total);
    }
    if !total.is_finite() || total <= 1e-15 {
        return Err("hair_cards: degenerate zero-length curve".into());
    }

    let mut out = Vec::with_capacity(segments + 1);
    let mut seg = 0usize;
    for i in 0..=segments {
        let t = i as f64 / segments as f64;
        let target = t * total;
        while seg + 2 < pts.len() && cumulative[seg + 1] < target {
            seg += 1;
        }
        let s0 = cumulative[seg];
        let s1 = cumulative[seg + 1];
        let seg_len = s1 - s0;
        let frac = if seg_len > 0.0 {
            ((target - s0) / seg_len).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let p = if i == 0 {
            pts[0]
        } else if i == segments {
            pts[pts.len() - 1]
        } else {
            pts[seg] + (pts[seg + 1] - pts[seg]) * frac
        };
        if !p.is_finite() {
            return Err("hair_cards: non-finite resampled station".into());
        }
        out.push(p);
    }
    Ok(out)
}

/// One flat ribbon card per input polyline (`>= 2` points). Returns a single [`PolyMesh`]
/// containing all cards (quad strips). UVs: `u` in `[0,1]` across the width, `v` in `[0,1]`
/// root->tip along the length, one UV per face corner.
pub fn hair_cards(curves: &[Vec<[f64; 3]>], opts: &HairCardOpts) -> Result<PolyMesh, String> {
    if !opts.width.is_finite() || opts.width <= 0.0 {
        return Err(format!(
            "hair_cards: width must be finite and > 0 (got {})",
            opts.width
        ));
    }
    if !opts.tip_scale.is_finite() || !(0.0..=1.0).contains(&opts.tip_scale) {
        return Err(format!(
            "hair_cards: tip_scale must be finite and in 0..=1 (got {})",
            opts.tip_scale
        ));
    }
    if opts.segments_per_curve == 0 {
        return Err("hair_cards: segments_per_curve must be >= 1".into());
    }
    if !opts.twist_rad.is_finite() {
        return Err("hair_cards: twist_rad must be finite".into());
    }
    let hint = Vec3::from_array(opts.normal_hint);
    if !hint.is_finite() {
        return Err("hair_cards: normal_hint must be finite".into());
    }
    if curves.len() > 100_000 {
        return Err(format!(
            "hair_cards: too many curves ({} > 100000)",
            curves.len()
        ));
    }

    let mut total_quads = 0usize;
    for (ci, curve) in curves.iter().enumerate() {
        if curve.len() < 2 {
            return Err(format!(
                "hair_cards: curve {ci} needs at least 2 points (got {})",
                curve.len()
            ));
        }
        for (pi, p) in curve.iter().enumerate() {
            if !(p[0].is_finite() && p[1].is_finite() && p[2].is_finite()) {
                return Err(format!(
                    "hair_cards: curve {ci} point {pi} has non-finite coordinates"
                ));
            }
        }
        total_quads = total_quads
            .checked_add(opts.segments_per_curve)
            .ok_or_else(|| "hair_cards: quad count overflow".to_string())?;
        if total_quads > 2_000_000 {
            return Err(format!(
                "hair_cards: too many quads ({total_quads} > 2000000)"
            ));
        }
    }

    let mut mesh = PolyMesh::new();
    for curve in curves {
        let stations_pos = resample_polyline(curve, opts.segments_per_curve)?;
        let n_st = stations_pos.len();
        let mut sides = Vec::with_capacity(n_st);
        for i in 0..n_st {
            let tangent = if i == 0 {
                (stations_pos[1] - stations_pos[0]).normalized()
            } else if i + 1 == n_st {
                (stations_pos[n_st - 1] - stations_pos[n_st - 2]).normalized()
            } else {
                (stations_pos[i + 1] - stations_pos[i - 1]).normalized()
            };
            if tangent.len_sq() <= 1e-30 {
                return Err("hair_cards: degenerate curve tangent".into());
            }
            let mut side = tangent.cross(hint);
            if side.len_sq() <= 1e-24 {
                side = tangent.cross(least_aligned_world_axis(tangent));
            }
            if side.len_sq() <= 1e-30 {
                return Err("hair_cards: cannot construct card side vector".into());
            }
            side = side.normalized();
            let t = i as f64 / opts.segments_per_curve as f64;
            let angle = opts.twist_rad * t;
            if angle != 0.0 {
                side = rotate_about(side, tangent, angle).normalized();
            }
            sides.push(side);
        }

        let mut station_verts: Vec<[usize; 2]> = Vec::with_capacity(n_st);
        let mut station_points: Vec<(Vec3, Vec3)> = Vec::with_capacity(n_st);
        for i in 0..n_st {
            let t = i as f64 / opts.segments_per_curve as f64;
            let half_width = 0.5 * opts.width * (1.0 + (opts.tip_scale - 1.0) * t);
            let side = sides[i];
            let minus = stations_pos[i] - side * half_width;
            let plus = stations_pos[i] + side * half_width;
            if !minus.is_finite() || !plus.is_finite() {
                return Err("hair_cards: non-finite generated vertex".into());
            }
            let vm = mesh.add_vert(minus);
            let vp = mesh.add_vert(plus);
            station_verts.push([vm, vp]);
            station_points.push((minus, plus));
        }

        let segments = opts.segments_per_curve;
        let mut strip_normal = Vec3::ZERO;
        for i in 0..segments {
            let (q0, q1, q2, q3) = (
                station_points[i].0,
                station_points[i].1,
                station_points[i + 1].1,
                station_points[i + 1].0,
            );
            strip_normal += (q1 - q0).cross(q2 - q0) + (q2 - q0).cross(q3 - q0);
        }
        let flip_strip = strip_normal.dot(hint) < 0.0;

        for i in 0..segments {
            let [a, b] = station_verts[i];
            let [d, c] = station_verts[i + 1];
            let v0 = i as f32 / segments as f32;
            let v1 = (i + 1) as f32 / segments as f32;
            let mut verts = [a, b, c, d];
            let mut uvs = [[0.0, v0], [1.0, v0], [1.0, v1], [0.0, v1]];

            if flip_strip {
                verts.reverse();
                uvs.reverse();
            }

            let fi = mesh.add_face(
                smallvec![verts[0], verts[1], verts[2], verts[3]],
                opts.op_id,
                Some("hair_card"),
            );
            mesh.faces[fi].uvs = uvs.to_vec();
        }
    }
    Ok(mesh)
}

struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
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

    fn next_f64(&mut self) -> f64 {
        const INV_2_53: f64 = 1.0 / 9_007_199_254_740_992.0;
        ((self.next_u64() >> 11) as f64) * INV_2_53
    }
}

/// Sample `count` strand root points on the surface of `scalp` (area-weighted by triangle area,
/// deterministic from `seed`) and grow each strand as a polyline of `points` points: start at the
/// root, initial direction = surface normal blended toward `gravity_dir` by `gravity` (`0..1`)
/// progressively, length `length` +/- `length_jitter` (fraction `0..1`), with `curl` (radians of
/// sideways wobble per metre, 0 = straight). Returns the polylines (feed them to [`hair_cards`]).
#[allow(clippy::too_many_arguments)]
pub fn scatter_strands(
    scalp: &PolyMesh,
    count: usize,
    points: usize,
    length: f64,
    length_jitter: f64,
    gravity_dir: [f64; 3],
    gravity: f64,
    curl: f64,
    seed: u32,
) -> Result<Vec<Vec<[f64; 3]>>, String> {
    if count > 100_000 {
        return Err(format!(
            "scatter_strands: too many strands ({count} > 100000)"
        ));
    }
    if !(2..=64).contains(&points) {
        return Err(format!(
            "scatter_strands: points must be in 2..=64 (got {points})"
        ));
    }
    if !length.is_finite() || length <= 0.0 {
        return Err(format!(
            "scatter_strands: length must be finite and > 0 (got {length})"
        ));
    }
    if !length_jitter.is_finite() || !(0.0..=1.0).contains(&length_jitter) {
        return Err(format!(
            "scatter_strands: length_jitter must be finite and in 0..=1 (got {length_jitter})"
        ));
    }
    if !gravity.is_finite() || !(0.0..=1.0).contains(&gravity) {
        return Err(format!(
            "scatter_strands: gravity must be finite and in 0..=1 (got {gravity})"
        ));
    }
    if !curl.is_finite() {
        return Err("scatter_strands: curl must be finite".into());
    }
    let g_raw = Vec3::from_array(gravity_dir);
    if !g_raw.is_finite() {
        return Err("scatter_strands: gravity_dir must be finite".into());
    }
    let g_dir = g_raw.normalized();
    if gravity > 0.0 && g_dir.len_sq() <= 0.0 {
        return Err("scatter_strands: gravity_dir must be non-zero when gravity > 0".into());
    }
    if count == 0 {
        return Ok(Vec::new());
    }

    struct SampleTri {
        a: Vec3,
        b: Vec3,
        c: Vec3,
        normal: Vec3,
        cumulative_area: f64,
    }

    let mut tris: Vec<SampleTri> = Vec::new();
    let mut total_area = 0.0;
    for (fi, face) in scalp.faces.iter().enumerate() {
        if face.verts.len() < 3 {
            return Err(format!(
                "scatter_strands: scalp face {fi} has fewer than 3 vertices"
            ));
        }
        let ia = face.verts[0];
        if ia >= scalp.verts.len() {
            return Err(format!(
                "scatter_strands: scalp face {fi} has out-of-range vertex index"
            ));
        }
        let pa = scalp.verts[ia];
        if !pa.is_finite() {
            return Err("scatter_strands: scalp contains non-finite coordinates".into());
        }
        for k in 1..(face.verts.len() - 1) {
            let ib = face.verts[k];
            let ic = face.verts[k + 1];
            if ib >= scalp.verts.len() || ic >= scalp.verts.len() {
                return Err(format!(
                    "scatter_strands: scalp face {fi} has out-of-range vertex index"
                ));
            }
            let pb = scalp.verts[ib];
            let pc = scalp.verts[ic];
            if !pb.is_finite() || !pc.is_finite() {
                return Err("scatter_strands: scalp contains non-finite coordinates".into());
            }
            let cross = (pb - pa).cross(pc - pa);
            let area = 0.5 * cross.len();
            if !area.is_finite() {
                return Err("scatter_strands: non-finite scalp triangle area".into());
            }
            if area <= 1e-18 {
                continue;
            }
            let normal = cross.normalized();
            if normal.len_sq() <= 0.0 {
                continue;
            }
            total_area += area;
            if !total_area.is_finite() {
                return Err("scatter_strands: non-finite scalp surface area".into());
            }
            tris.push(SampleTri {
                a: pa,
                b: pb,
                c: pc,
                normal,
                cumulative_area: total_area,
            });
        }
    }
    if tris.is_empty() || total_area <= 0.0 {
        return Err("scatter_strands: scalp mesh has no surface area".into());
    }

    let mut rng = SplitMix64::new(seed);
    let steps = points - 1;
    let mut strands = Vec::with_capacity(count);
    for _ in 0..count {
        let r = rng.next_f64() * total_area;
        let mut idx = tris.partition_point(|t| t.cumulative_area <= r);
        if idx >= tris.len() {
            idx = tris.len() - 1;
        }
        let tri = &tris[idx];
        let mut u = rng.next_f64();
        let mut v = rng.next_f64();
        if u + v > 1.0 {
            u = 1.0 - u;
            v = 1.0 - v;
        }
        let root = tri.a + (tri.b - tri.a) * u + (tri.c - tri.a) * v;
        if !root.is_finite() {
            return Err("scatter_strands: non-finite sampled root".into());
        }

        let jitter_sample = rng.next_f64();
        let total_len = (length * (1.0 + length_jitter * (2.0 * jitter_sample - 1.0)))
            .max(length * 1e-6);
        let seg_len = total_len / steps as f64;

        let initial_dir = if gravity > 0.0 {
            let blended = tri.normal * (1.0 - gravity) + g_dir * gravity;
            if blended.len_sq() > 1e-30 {
                blended.normalized()
            } else if gravity >= 0.5 {
                g_dir
            } else {
                tri.normal
            }
        } else {
            tri.normal
        };
        let ref_axis = least_aligned_world_axis(initial_dir);
        let lateral = initial_dir.cross(ref_axis).normalized();
        let bend_axis = initial_dir.cross(lateral).normalized();

        let mut dir = tri.normal;
        let mut pos = root;
        let mut polyline: Vec<[f64; 3]> = Vec::with_capacity(points);
        polyline.push(root.to_array());
        for k in 0..steps {
            if gravity > 0.0 {
                let blended = dir * (1.0 - gravity) + g_dir * gravity;
                if blended.len_sq() > 1e-30 {
                    dir = blended.normalized();
                } else if gravity >= 0.5 {
                    dir = g_dir;
                } else {
                    dir = tri.normal;
                }
            }
            let step_dir = if curl != 0.0 && bend_axis.len_sq() > 0.0 {
                let s = (k as f64 + 0.5) * seg_len;
                let angle = (curl * s).sin();
                rotate_about(dir, bend_axis, angle).normalized()
            } else {
                dir
            };
            pos = pos + step_dir * seg_len;
            if !pos.is_finite() {
                return Err("scatter_strands: non-finite strand point".into());
            }
            polyline.push(pos.to_array());
        }
        strands.push(polyline);
    }
    Ok(strands)
}

/// Synthesize a procedural RGBA8 wispy hair-strand card texture (`size` clamped to `32..=256`).
/// `u` runs across card width, `v = 0` at root (dense/opaque) to `v = 1` at tip (tapered wisps).
/// Designed for `alpha_cutoff = 0.35` so hair cards render as feathery strands instead of ribbons.
pub fn default_hair_strand_texture_png(size: u32, seed: u32) -> Result<Vec<u8>, String> {
    let s = size.clamp(32, 256);
    let mut rng = SplitMix64::new(seed);
    let strand_count = 24usize;

    struct StrandProfile {
        u0: f32,
        half_w: f32,
        len: f32,
        sway: f32,
        freq: f32,
        phase: f32,
        shade: f32,
    }

    let mut profiles = Vec::with_capacity(strand_count);
    for i in 0..strand_count {
        let base_u = (i as f32 + 0.5) / strand_count as f32;
        let jitter = (rng.next_f64() as f32 - 0.5) * (0.65 / strand_count as f32);
        profiles.push(StrandProfile {
            u0: (base_u + jitter).clamp(0.05, 0.95),
            half_w: 0.014 + (rng.next_f64() as f32) * 0.018,
            len: 0.62 + (rng.next_f64() as f32) * 0.38,
            sway: (rng.next_f64() as f32 - 0.5) * 0.045,
            freq: 2.0 + (rng.next_f64() as f32) * 4.0,
            phase: (rng.next_f64() as f32) * std::f32::consts::TAU,
            shade: 0.72 + (rng.next_f64() as f32) * 0.38,
        });
    }

    let mut rgba = Vec::with_capacity((s * s * 4) as usize);
    for py in 0..s {
        let v = (py as f32 + 0.5) / s as f32; // 0 = root, 1 = tip
        let root_fill = ((1.0 - v * 2.4).clamp(0.0, 1.0)).powi(2) * 0.9;
        for px in 0..s {
            let u = (px as f32 + 0.5) / s as f32;
            let edge_fade = (1.0 - ((u - 0.5).abs() * 2.0).powi(4)).clamp(0.0, 1.0);
            let mut alpha = root_fill * edge_fade;
            let mut shade_acc = 0.85 * alpha;

            for st in &profiles {
                if v > st.len {
                    continue;
                }
                let tv = (v / st.len).clamp(0.0, 1.0);
                let center_u = st.u0 + st.sway * (tv * st.freq + st.phase).sin() * tv;
                let width_here = st.half_w * (1.0 - tv * 0.86);
                let d = ((u - center_u).abs() / width_here.max(1e-4)).clamp(0.0, 1.0);
                if d < 1.0 {
                    let tip_fade = ((1.0 - tv) / 0.25).clamp(0.0, 1.0);
                    let cov = (1.0 - d * d) * (0.45 + 0.55 * tip_fade) * edge_fade;
                    if cov > alpha {
                        alpha = cov;
                        shade_acc = st.shade * (0.85 + 0.15 * (1.0 - d));
                    }
                }
            }

            let a_u8 = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
            let gray = (shade_acc.clamp(0.0, 1.0) * 255.0).round() as u8;
            rgba.push(gray);
            rgba.push(gray);
            rgba.push(gray);
            rgba.push(a_u8);
        }
    }

    sculta_tex::png_encode::encode_png_rgba8(s as usize, s as usize, &rgba)
}

/// Push any strand point closer than `radius` to `center` radially outward to `radius`
/// so front hair cards never clip inside the head sphere.
pub fn push_strands_outside_sphere(
    strands: &mut [Vec<[f64; 3]>],
    center: [f64; 3],
    radius: f64,
) {
    if !radius.is_finite() || radius <= 0.0 {
        return;
    }
    let c = Vec3::from_array(center);
    let r2 = radius * radius;
    for strand in strands.iter_mut() {
        for p in strand.iter_mut() {
            let v = Vec3::from_array(*p) - c;
            let d2 = v.len_sq();
            if d2 < r2 {
                let dir = if d2 > 1e-24 {
                    v * (1.0 / d2.sqrt())
                } else {
                    Vec3::Z
                };
                *p = (c + dir * radius).to_array();
            }
        }
    }
}

/// Configuration for [`generate_hair_groom`].
#[derive(Debug, Clone)]
pub struct HairGroomSpec {
    /// Head center in world coordinates (Z-up, facing `-Y`). Default `[0.0, 0.006, 1.595]`.
    pub head_center: [f64; 3],
    /// Head radius in metres (standard adult `0.098`). Default `0.098`.
    pub head_radius: f64,
    /// Groom style: `"short"`, `"medium"`, `"long"`, or `"swept"`. Default `"medium"`.
    pub style: String,
    /// Approximate number of layered alpha hair-card ribbons (`40..=360`). Default `200`.
    pub count: usize,
    /// Deterministic RNG seed. Default `7`.
    pub seed: u32,
}

impl Default for HairGroomSpec {
    fn default() -> Self {
        Self {
            head_center: [0.0, 0.006, 1.595],
            head_radius: 0.098,
            style: "medium".to_string(),
            count: 200,
            seed: 7,
        }
    }
}

/// Output of [`generate_hair_groom`].
#[derive(Debug, Clone)]
pub struct HairGroom {
    /// Tight hairline-masked sculpted inner hair volume cap (sits behind hairline only, prevents bald scalp gaps).
    pub cap: PolyMesh,
    /// Multi-layered combed alpha-stranded hair-card ribbons with `[0,1]^2` UVs.
    pub strands: PolyMesh,
    /// 128x128 RGBA8 wispy tapered hair strand alpha PNG (from `default_hair_strand_texture_png`).
    pub strand_png: Vec<u8>,
}

struct GroomLcg {
    state: u64,
}

impl GroomLcg {
    fn new(seed: u32) -> Self {
        Self {
            state: (seed as u64).wrapping_add(1),
        }
    }

    fn next_f64(&mut self) -> f64 {
        self.state = self
            .state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.state >> 11) as f64) / ((1u64 << 53) as f64)
    }
}

fn groom_smoothstep(t: f64) -> f64 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Anatomical hairline threshold (`sin(phi)` above which hair grows).
/// `theta = 0` is straight front (`-Y`), `|theta| = PI` is straight back (`+Y`).
fn hairline_z_min(theta: f64) -> f64 {
    let a = theta.abs().clamp(0.0, std::f64::consts::PI);
    if a < 0.72 {
        let u = a / 0.72;
        let peak = -0.02 * (-((a - 0.22) / 0.14).powi(2)).exp();
        let corner = 0.04 * (-((a - 0.56) / 0.16).powi(2)).exp();
        let blend = groom_smoothstep((u - 0.85) / 0.15);
        (0.50 + peak + corner) * (1.0 - blend) + 0.44 * blend
    } else if a < 0.95 {
        let t = groom_smoothstep((a - 0.72) / (0.95 - 0.72));
        0.44 + (0.02 - 0.44) * t
    } else if a < 1.45 {
        let t = groom_smoothstep((a - 0.95) / (1.45 - 0.95));
        0.02 + (0.18 - 0.02) * t
    } else if a < 1.55 {
        let t = groom_smoothstep((a - 1.45) / (1.55 - 1.45));
        0.18 + (0.12 - 0.18) * t
    } else {
        let t = groom_smoothstep((a - 1.55) / (std::f64::consts::PI - 1.55));
        0.12 + (-0.48 - 0.12) * t
    }
}

fn push_outside_ellipsoid(p: Vec3, center: Vec3, rad: Vec3) -> Vec3 {
    let rel = p - center;
    let q = Vec3::new(rel.x / rad.x, rel.y / rad.y, rel.z / rad.z);
    let d2 = q.len_sq();
    if d2 < 1.0 {
        let dir = if d2 > 1e-24 {
            q * (1.0 / d2.sqrt())
        } else {
            Vec3::Z
        };
        center + Vec3::new(dir.x * rad.x, dir.y * rad.y, dir.z * rad.z)
    } else {
        p
    }
}

/// Generate a realistic anatomical layered hair groom with a hairline-masked inner volume cap,
/// multi-layer combed alpha hair-card ribbons, and a procedural wispy strand alpha PNG.
pub fn generate_hair_groom(spec: &HairGroomSpec, op_id: u32) -> Result<HairGroom, String> {
    if !spec.head_radius.is_finite() || spec.head_radius <= 0.0 {
        return Err(format!(
            "generate_hair_groom: head_radius must be finite and > 0 (got {})",
            spec.head_radius
        ));
    }
    let hc = Vec3::from_array(spec.head_center);
    if !hc.is_finite() {
        return Err("generate_hair_groom: head_center must be finite".into());
    }

    let s = spec.head_radius / 0.098;
    let style_lc = spec.style.trim().to_ascii_lowercase();
    let (base_len, front_len, sweep_side, lift, curl, card_width) = match style_lc.as_str() {
        "short" => (0.075 * s, 0.055 * s, 0.45, 0.016 * s, 0.3, 0.026 * s),
        "medium" => (0.175 * s, 0.120 * s, 0.55, 0.014 * s, 0.9, 0.032 * s),
        "long" => (0.310 * s, 0.170 * s, 0.50, 0.012 * s, 1.4, 0.035 * s),
        "swept" => (0.190 * s, 0.140 * s, 0.85, 0.020 * s, 0.7, 0.032 * s),
        other => {
            return Err(format!(
                "generate_hair_groom: unsupported style '{other}' (expected short, medium, long, or swept)"
            ));
        }
    };

    let (rx, ry, rz) = (0.081 * s, 0.098 * s, 0.112 * s);
    let c = hc + Vec3::new(0.0, 0.006 * s, 0.008 * s);

    // 1. Build tight hairline-masked inner hair volume cap (nu = 36, nv = 14).
    // Tucked well behind the front hairline so only wispy hair cards form the forehead hairline.
    let nu = 36usize;
    let nv = 14usize;
    let mut cap = PolyMesh::new();
    let mut grid = vec![vec![0usize; nu]; nv + 1];
    for j in 0..=nv {
        let t = j as f64 / nv as f64;
        let taper = groom_smoothstep(t / 0.25);
        let inflate = (0.0006 * taper) * s;
        for i in 0..nu {
            let theta = -std::f64::consts::PI + std::f64::consts::TAU * (i as f64 / nu as f64);
            let front_blend = 1.0 - groom_smoothstep((theta.abs() - 1.15) / (1.9 - 1.15));
            let cap_margin = 0.04 + (0.20 - 0.04) * front_blend;
            let sin_min = (hairline_z_min(theta) + cap_margin).min(0.95);
            let sin_phi = sin_min + (0.995 - sin_min) * t;
            let cos_phi = (1.0 - sin_phi * sin_phi).max(0.0).sqrt();
            let cp_dome = if sin_phi > 0.0 {
                cos_phi.powf(0.76)
            } else {
                cos_phi
            };
            let dir_x = theta.sin() * cp_dome;
            let dir_y = -theta.cos() * cp_dome;
            let dir_z = sin_phi;
            let p = c + Vec3::new(
                dir_x * (rx + inflate),
                dir_y * (ry + inflate),
                dir_z * (rz + inflate),
            );
            grid[j][i] = cap.add_vert(p);
        }
    }
    for j in 0..nv {
        let v0 = j as f32 / nv as f32;
        let v1 = (j + 1) as f32 / nv as f32;
        for i in 0..nu {
            let i_next = (i + 1) % nu;
            let u0 = i as f32 / nu as f32;
            let u1 = (i + 1) as f32 / nu as f32;
            let fi = cap.add_face(
                smallvec![grid[j][i], grid[j][i_next], grid[j + 1][i_next], grid[j + 1][i]],
                op_id,
                Some("hair_cap"),
            );
            cap.faces[fi].uvs = vec![[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
        }
    }
    cap.smooth_angle_deg = Some(70.0);

    // 2. Multi-layer combed hair card curves with anatomical pushout.
    let mut rng = GroomLcg::new(spec.seed);
    let n = spec.count.clamp(40, 360);
    let x_part = -0.022 * s;
    let cranium_rad = Vec3::new(0.083 * s, 0.102 * s, 0.114 * s);
    let face_center = hc + Vec3::new(0.0, -0.045 * s, -0.020 * s);
    let face_rad = Vec3::new(0.068 * s, 0.068 * s, 0.095 * s);
    let neck_r = 0.062 * s;
    let neck_center_y = hc.y + 0.015 * s;

    let mut curves: Vec<Vec<[f64; 3]>> = Vec::with_capacity(n);
    for idx in 0..n {
        let layer_offset = if idx < n / 2 { 0.004 * s } else { 0.012 * s };
        let layer_f = if idx < n / 2 { 0.0 } else { 1.0 };

        let zone = rng.next_f64();
        let is_crown = zone < 0.30;
        let is_front_frame = !is_crown && zone < 0.60;
        let (theta, mut sin_phi) = if is_crown {
            // 30% Crown & part-line top layer covering the rounded skull dome
            let th = (rng.next_f64() * 2.0 - 1.0) * std::f64::consts::PI;
            let smin = (hairline_z_min(th) + 0.02).max(0.62);
            let sp = smin + (0.98 - smin) * rng.next_f64();
            (th, sp)
        } else if is_front_frame {
            // 30% Front hairline & temple frame
            let th = (rng.next_f64() * 2.0 - 1.0) * 1.15;
            let smin = (hairline_z_min(th) + 0.02).min(0.70);
            let sp = smin + (0.72 - smin) * rng.next_f64().powf(0.85);
            (th, sp)
        } else {
            // 40% Sides & back cascade
            let side = if rng.next_f64() < 0.5 { -1.0 } else { 1.0 };
            let th = side * (0.90 + rng.next_f64() * (std::f64::consts::PI - 0.90));
            let smin = (hairline_z_min(th) + 0.02).min(0.88);
            let sp = smin + (0.90 - smin) * rng.next_f64();
            (th, sp)
        };

        let smin_clamped = (hairline_z_min(theta) + 0.02).min(0.95);
        sin_phi = sin_phi.clamp(smin_clamped, 0.98);
        let cos_phi = (1.0 - sin_phi * sin_phi).max(0.0).sqrt();
        let cp_dome = if sin_phi > 0.0 {
            cos_phi.powf(0.76)
        } else {
            cos_phi
        };

        let dir_x = theta.sin() * cp_dome;
        let dir_y = -theta.cos() * cp_dome;
        let dir_z = sin_phi;

        let root = c + Vec3::new(
            dir_x * (rx + layer_offset),
            dir_y * (ry + layer_offset),
            dir_z * (rz + layer_offset),
        );
        let normal = Vec3::new(dir_x / rx, dir_y / ry, dir_z / rz).normalized();

        let frontness = (1.0 - theta.abs() / 1.35).clamp(0.0, 1.0);
        let len_jitter = 0.82 + 0.36 * rng.next_f64();
        let total_len = (base_len * (1.0 - frontness) + front_len * frontness) * len_jitter;
        let step_len = total_len / 6.0;

        let part_dir = if root.x >= x_part { 1.0 } else { -1.0 };
        let sweep_vec = if is_crown {
            Vec3::new(part_dir * 1.15, 0.45 + 0.55 * frontness, -0.05).normalized()
        } else if is_front_frame {
            Vec3::new(part_dir * 1.25, 0.65 + 0.55 * frontness, -0.10).normalized()
        } else {
            Vec3::new(part_dir * 0.45, 0.65 + 0.35 * frontness, -0.25).normalized()
        };
        let lateral_vec = Vec3::new(dir_y, -dir_x, 0.0);
        let curl_axis = if lateral_vec.len_sq() > 1e-12 {
            lateral_vec.normalized()
        } else {
            Vec3::X
        };
        let phase = rng.next_f64() * std::f64::consts::TAU;
        let curl_amp = curl * (0.008 * s) * (0.5 + 0.5 * layer_f);

        let mut pts: Vec<[f64; 3]> = Vec::with_capacity(7);
        let mut pos = root;
        pts.push(pos.to_array());

        let down = Vec3::new(0.0, 0.0, -1.0);
        for k in 1..=6 {
            let t = k as f64 / 6.0;
            let lift_scale = if is_crown { 0.55 } else { 0.35 };
            let lift_w = (1.0 - t).powi(2) * (lift / step_len).clamp(0.0, lift_scale);
            let zone_sweep = if is_crown {
                0.70 + 0.50 * frontness
            } else if is_front_frame {
                0.75 + 0.45 * frontness
            } else {
                0.28 + 0.35 * frontness
            };
            let sweep_w = sweep_side * (1.0 - 0.50 * t) * zone_sweep;
            let grav_w = if is_crown {
                0.15 + 1.05 * t
            } else {
                0.25 + 0.95 * t
            };
            let mut dir = normal * lift_w + sweep_vec * sweep_w + down * grav_w;
            if !is_crown && !is_front_frame && k > 2 {
                dir.x *= 0.35;
            }
            if dir.len_sq() <= 1e-24 {
                dir = sweep_vec;
            }
            dir = dir.normalized();

            let wave = (t * std::f64::consts::TAU * (1.0 + 0.5 * curl) + phase).sin() * curl_amp;
            let mut next = pos + dir * step_len + curl_axis * wave;

            // Enforce cranium ellipsoid pushout.
            next = push_outside_ellipsoid(next, c, cranium_rad);

            // Enforce frontal face exclusion ellipsoid (push laterally ±X or backward +Y).
            let f_rel = next - face_center;
            let f_q = Vec3::new(
                f_rel.x / face_rad.x,
                f_rel.y / face_rad.y,
                f_rel.z / face_rad.z,
            );
            if f_q.len_sq() < 1.0 {
                let side_sign = if f_rel.x >= 0.0 { 1.0 } else { -1.0 };
                let q_lat = Vec3::new(
                    if f_q.x.abs() < 0.35 {
                        side_sign * 0.35
                    } else {
                        f_q.x
                    },
                    f_q.y.max(0.20),
                    f_q.z,
                )
                .normalized();
                next = face_center
                    + Vec3::new(
                        q_lat.x * face_rad.x,
                        q_lat.y * face_rad.y,
                        q_lat.z * face_rad.z,
                    );
            }

            // Enforce neck/shoulder collider cylinder.
            if next.z < hc.z - 0.095 * s {
                let dx = next.x - hc.x;
                let dy = next.y - neck_center_y;
                let horiz = (dx * dx + dy * dy).sqrt();
                if horiz < neck_r {
                    let (ux, uy) = if horiz > 1e-12 {
                        (dx / horiz, dy / horiz)
                    } else {
                        let inv = std::f64::consts::FRAC_1_SQRT_2;
                        (if next.x >= hc.x { inv } else { -inv }, inv)
                    };
                    next.x = hc.x + ux * neck_r;
                    next.y = neck_center_y + uy * neck_r;
                }
            }

            // Guard against zero-length step after collision clamping.
            if (next - pos).len_sq() <= 1e-12 {
                next = pos + sweep_vec * (0.001 * s);
            }

            pts.push(next.to_array());
            pos = next;
        }
        curves.push(pts);
    }

    let strands = hair_cards(
        &curves,
        &HairCardOpts {
            width: card_width,
            tip_scale: 0.04,
            segments_per_curve: 6,
            twist_rad: 0.04,
            normal_hint: [0.0, 0.0, 1.0],
            op_id,
        },
    )?;

    let strand_png = default_hair_strand_texture_png(128, spec.seed)?;

    Ok(HairGroom {
        cap,
        strands,
        strand_png,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::primitives::make_icosphere;

    fn opts() -> HairCardOpts {
        HairCardOpts {
            width: 0.2,
            tip_scale: 0.25,
            segments_per_curve: 4,
            twist_rad: 0.0,
            normal_hint: [0.0, 1.0, 0.0],
            op_id: 7,
        }
    }

    fn line_curve() -> Vec<[f64; 3]> {
        vec![[0.0, 0.0, 0.0], [0.5, 0.0, 0.4], [1.0, 0.0, 1.0]]
    }

    #[test]
    fn hair_cards_counts() {
        let curves = vec![line_curve(), line_curve(), line_curve()];
        let m = hair_cards(&curves, &opts()).unwrap();
        assert_eq!(m.faces.len(), 3 * 4);
        assert_eq!(m.verts.len(), 3 * (4 + 1) * 2);
        assert!(m.faces.iter().all(|f| f.verts.len() == 4 && f.uvs.len() == 4));
    }

    #[test]
    fn hair_cards_width_tapers() {
        let curve = vec![[0.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        let o = opts();
        let m = hair_cards(&[curve], &o).unwrap();
        let root_w = (m.verts[0] - m.verts[1]).len();
        let last = o.segments_per_curve as usize;
        let tip_a = m.verts[last * 2];
        let tip_b = m.verts[last * 2 + 1];
        let tip_w = (tip_a - tip_b).len();
        assert!((root_w - o.width).abs() <= 1e-9);
        assert!((tip_w - o.width * o.tip_scale).abs() <= 1e-9);
    }

    #[test]
    fn hair_cards_uv_ranges() {
        let o = opts();
        let m = hair_cards(&[line_curve()], &o).unwrap();
        let segs = o.segments_per_curve;
        for face in &m.faces {
            assert_eq!(face.uvs.len(), 4);
            for (ci, uv) in face.uvs.iter().enumerate() {
                assert!((0.0..=1.0).contains(&uv[0]), "u out of range: {uv:?}");
                assert!((0.0..=1.0).contains(&uv[1]), "v out of range: {uv:?}");
                let vi = face.verts[ci];
                let station = vi / 2;
                if station == 0 {
                    assert!(uv[1].abs() <= 1e-7, "root v != 0: {uv:?}");
                }
                if station == segs {
                    assert!((uv[1] - 1.0).abs() <= 1e-7, "tip v != 1: {uv:?}");
                }
            }
        }
    }

    #[test]
    fn hair_cards_normal_hint_orientation() {
        let mut o = opts();
        o.twist_rad = 2.0;
        o.normal_hint = [0.0, 1.0, 0.0];
        let curve = vec![[0.0, 0.0, 0.0], [0.5, 0.0, 0.1], [1.0, 0.0, 0.2]];
        let m = hair_cards(&[curve.clone()], &o).unwrap();
        let hint = Vec3::from_array(o.normal_hint);
        // Strip winding stays consistent across the entire twisted ribbon (no mid-strand flip),
        // and the root face / strip average aligns with `normal_hint`.
        let inv = crate::MeshInvariants::compute(&m);
        assert!(inv.consistent_winding, "twisted strip must have consistent winding: {inv:?}");
        assert!(m.face_normal(0).dot(hint) > 0.0, "root face should face normal_hint");

        // Without twist, every face aligns with `normal_hint`.
        o.twist_rad = 0.0;
        let m_flat = hair_cards(&[curve], &o).unwrap();
        for fi in 0..m_flat.faces.len() {
            let n = m_flat.face_normal(fi);
            assert!(n.dot(hint) >= -1e-12, "face {fi} normal {n:?} against {hint:?}");
        }
    }

    #[test]
    fn hair_cards_rejects_bad_input() {
        let c = line_curve();
        let mut o = opts();
        o.width = 0.0;
        assert!(hair_cards(&[c.clone()], &o).is_err());
        let mut o = opts();
        o.width = f64::NAN;
        assert!(hair_cards(&[c.clone()], &o).is_err());
        let mut o = opts();
        o.tip_scale = 1.5;
        assert!(hair_cards(&[c.clone()], &o).is_err());
        let mut o = opts();
        o.tip_scale = -0.1;
        assert!(hair_cards(&[c.clone()], &o).is_err());
        let mut o = opts();
        o.segments_per_curve = 0;
        assert!(hair_cards(&[c.clone()], &o).is_err());
        let mut o = opts();
        o.twist_rad = f64::INFINITY;
        assert!(hair_cards(&[c.clone()], &o).is_err());
        let mut o = opts();
        o.normal_hint = [0.0, f64::NAN, 1.0];
        assert!(hair_cards(&[c.clone()], &o).is_err());
        assert!(hair_cards(&[vec![[0.0, 0.0, 0.0]]], &opts()).is_err());
        let bad = vec![[0.0, 0.0, 0.0], [f64::NAN, 0.0, 1.0]];
        assert!(hair_cards(&[bad], &opts()).is_err());
        let degenerate = vec![[1.0, 1.0, 1.0], [1.0, 1.0, 1.0]];
        assert!(hair_cards(&[degenerate], &opts()).is_err());
    }

    #[test]
    fn scatter_strands_roots_on_surface() {
        let scalp = make_icosphere(1.0, 3, 0);
        let strands = scatter_strands(
            &scalp,
            24,
            5,
            0.5,
            0.2,
            [0.0, 0.0, -1.0],
            0.5,
            0.25,
            12345,
        )
        .unwrap();
        assert_eq!(strands.len(), 24);
        for poly in &strands {
            assert_eq!(poly.len(), 5);
            let root = poly[0];
            let r = Vec3::from_array(root).len();
            assert!(root.iter().all(|x| x.is_finite()));
            assert!(
                (r - 1.0).abs() <= 0.02 + 1e-6,
                "root radius {r} outside sphere sag tolerance"
            );
        }
    }

    #[test]
    fn scatter_strands_deterministic() {
        let scalp = make_icosphere(1.0, 2, 0);
        let args = |seed| {
            scatter_strands(
                &scalp,
                8,
                4,
                0.4,
                0.1,
                [0.0, 0.0, -1.0],
                0.3,
                0.5,
                seed,
            )
            .unwrap()
        };
        assert_eq!(args(42), args(42));
        assert_ne!(args(42), args(43));
    }

    #[test]
    fn scatter_strands_gravity_bends_down() {
        let mut scalp = PolyMesh::new();
        let v0 = scalp.add_vert(Vec3::new(-1.0, -1.0, 0.0));
        let v1 = scalp.add_vert(Vec3::new(1.0, -1.0, 0.0));
        let v2 = scalp.add_vert(Vec3::new(1.0, 1.0, 0.0));
        let v3 = scalp.add_vert(Vec3::new(-1.0, 1.0, 0.0));
        scalp.add_face(smallvec![v0, v1, v2, v3], 0, Some("top"));
        let strands = scatter_strands(
            &scalp,
            3,
            12,
            0.5,
            0.0,
            [0.0, 0.0, -1.0],
            1.0,
            0.0,
            7,
        )
        .unwrap();
        for poly in &strands {
            let root = poly[0];
            let tip = poly[poly.len() - 1];
            assert!(tip[2] < root[2], "tip {tip:?} did not bend below root {root:?}");
        }
    }

    #[test]
    fn hair_cards_exact_endpoints() {
        let curve = vec![
            [1e6, 0.0, 0.0],
            [1e6 + 0.15, 0.35, -0.1],
            [1e6 + 0.3, 0.7, -0.2],
        ];
        let resampled = resample_polyline(&curve, 4).unwrap();
        assert_eq!(resampled[0].to_array(), curve[0]);
        assert_eq!(resampled[resampled.len() - 1].to_array(), curve[curve.len() - 1]);

        let scalp = make_icosphere(1.0, 1, 0);
        let strands = scatter_strands(
            &scalp,
            16,
            4,
            0.5,
            0.0,
            [0.0, 0.0, -1.0],
            0.2,
            1.0,
            123,
        )
        .unwrap();
        let mesh = hair_cards(&strands, &opts()).unwrap();
        assert_eq!(mesh.faces.len(), strands.len() * opts().segments_per_curve);
    }

    #[test]
    fn hair_strand_texture_and_pushout() {
        let png = default_hair_strand_texture_png(128, 7).expect("hair png should succeed");
        assert!(png.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));

        let mut strands = vec![
            vec![[0.0, 0.0, 1.0], [0.02, -0.04, 1.0], [0.0, -0.25, 1.0]],
            vec![[0.0, 0.0, 1.0], [0.0, 0.0, 1.0]],
        ];
        let center = [0.0, 0.0, 1.0];
        let radius = 0.12;
        push_strands_outside_sphere(&mut strands, center, radius);
        for s in &strands {
            for &p in s {
                let d = (Vec3::from_array(p) - Vec3::from_array(center)).len();
                assert!(d >= radius - 1e-9, "point {p:?} stayed inside sphere (d={d})");
            }
        }
    }

    #[test]
    fn hair_groom_styles_clear_face_and_emit_strands() {
        let base = HairGroomSpec::default();
        let hc = Vec3::from_array(base.head_center);

        for style in ["short", "medium", "long", "swept"] {
            let spec = HairGroomSpec {
                style: style.to_string(),
                count: 60,
                ..base.clone()
            };
            let groom = generate_hair_groom(&spec, 42)
                .unwrap_or_else(|e| panic!("style {style} failed: {e}"));

            assert!(!groom.cap.verts.is_empty(), "{style}: cap verts empty");
            assert!(!groom.cap.faces.is_empty(), "{style}: cap faces empty");
            assert!(!groom.strands.verts.is_empty(), "{style}: strands verts empty");
            assert!(!groom.strands.faces.is_empty(), "{style}: strands faces empty");
            assert!(
                groom
                    .strand_png
                    .starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]),
                "{style}: invalid PNG magic bytes"
            );

            for (fi, face) in groom.strands.faces.iter().enumerate() {
                assert_eq!(
                    face.uvs.len(),
                    face.verts.len(),
                    "{style}: face {fi} uv count mismatch"
                );
                for uv in &face.uvs {
                    assert!(
                        (0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]),
                        "{style}: face {fi} invalid uv {uv:?}"
                    );
                }
            }

            for (vi, &p) in groom.strands.verts.iter().enumerate() {
                let in_face_box = p.y < hc.y - 0.088
                    && p.x.abs() < 0.045
                    && p.z > hc.z - 0.055
                    && p.z < hc.z + 0.032;
                assert!(
                    !in_face_box,
                    "{style}: strand vert {vi} {p:?} entered frontal eye/nose box"
                );
            }
        }

        let bad = HairGroomSpec {
            style: "mohawk".to_string(),
            ..base
        };
        assert!(generate_hair_groom(&bad, 42).is_err());
    }
}
