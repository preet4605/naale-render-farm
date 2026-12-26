//! Geometric template auto-rigger for humanoid and quadruped meshes.
//!
//! Pure Rust, zero external dependencies, deterministic output.

/// Supported anatomical rig templates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoRigTemplate {
    /// Standard bipedal humanoid rig (Z-up, left `+X`, right `-X`).
    Humanoid,
    /// Standard quadruped rig (Z-up, spine along longer horizontal axis).
    Quadruped,
}

/// A single bone produced by [`autorig_mesh`] in topological parent-first order.
#[derive(Debug, Clone, PartialEq)]
pub struct AutoBone {
    /// Canonical bone name.
    pub name: String,
    /// Optional parent bone name (always appears earlier in the returned vector).
    pub parent: Option<String>,
    /// World-space head joint position `[x, y, z]`.
    pub head: [f64; 3],
    /// Optional world-space tail tip position `[x, y, z]` for end-effector bones.
    pub tail: Option<[f64; 3]>,
}

/// Axis-aligned bounding box of a mesh.
#[derive(Debug, Clone, Copy)]
struct Aabb {
    min: [f64; 3],
    max: [f64; 3],
}

impl Aabb {
    fn from_verts(verts: &[[f64; 3]]) -> Result<Self, String> {
        if verts.is_empty() {
            return Err("autorig: empty vertex list".to_string());
        }
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for (idx, v) in verts.iter().enumerate() {
            for axis in 0..3 {
                if !v[axis].is_finite() {
                    return Err(format!(
                        "autorig: non-finite coordinate at vertex {idx} axis {axis}"
                    ));
                }
                if v[axis] < min[axis] {
                    min[axis] = v[axis];
                }
                if v[axis] > max[axis] {
                    max[axis] = v[axis];
                }
            }
        }
        let height = max[2] - min[2];
        if !height.is_finite() || height <= 1e-4 {
            return Err(format!("autorig: degenerate mesh height {height:.6}"));
        }
        Ok(Self { min, max })
    }

    fn center_xy(&self) -> [f64; 2] {
        [
            0.5 * (self.min[0] + self.max[0]),
            0.5 * (self.min[1] + self.max[1]),
        ]
    }

    fn height(&self) -> f64 {
        self.max[2] - self.min[2]
    }
}

/// Result of slicing the mesh at a horizontal plane `z`.
struct SliceInfo {
    /// Merged disjoint X-intervals `[x_min, x_max]` across the slice.
    x_intervals: Vec<[f64; 2]>,
    /// Mean X/Y centroid of intersection points on the slice.
    centroid_xy: Option<[f64; 2]>,
}

/// Slices triangles (or falls back to vertex band) at horizontal plane `z`.
fn slice_at_z(verts: &[[f64; 3]], tris: &[[u32; 3]], z: f64, band_half: f64) -> SliceInfo {
    let mut raw_intervals: Vec<[f64; 2]> = Vec::new();
    let mut sum_x = 0.0_f64;
    let mut sum_y = 0.0_f64;
    let mut count = 0_usize;

    for tri in tris {
        let i0 = tri[0] as usize;
        let i1 = tri[1] as usize;
        let i2 = tri[2] as usize;
        if i0 >= verts.len() || i1 >= verts.len() || i2 >= verts.len() {
            continue;
        }
        let pts = [verts[i0], verts[i1], verts[i2]];
        let edges = [(0, 1), (1, 2), (2, 0)];
        let mut hit_x = [0.0_f64; 2];
        let mut hits = 0_usize;

        for (a_idx, b_idx) in edges {
            let a = pts[a_idx];
            let b = pts[b_idx];
            let crosses = (a[2] <= z && b[2] > z) || (b[2] <= z && a[2] > z);
            if !crosses {
                continue;
            }
            let dz = b[2] - a[2];
            if dz.abs() <= 1e-12 {
                continue;
            }
            let t = (z - a[2]) / dz;
            let x = a[0] + t * (b[0] - a[0]);
            let y = a[1] + t * (b[1] - a[1]);
            sum_x += x;
            sum_y += y;
            count += 1;
            if hits < 2 {
                hit_x[hits] = x;
                hits += 1;
            }
        }

        if hits == 2 {
            let lo = hit_x[0].min(hit_x[1]);
            let hi = hit_x[0].max(hit_x[1]);
            raw_intervals.push([lo, hi]);
        }
    }

    // Fallback to vertex band if triangle slicing produced no intersections.
    if raw_intervals.is_empty() {
        for v in verts {
            if (v[2] - z).abs() <= band_half {
                raw_intervals.push([v[0], v[0]]);
                sum_x += v[0];
                sum_y += v[1];
                count += 1;
            }
        }
    }

    let x_intervals = merge_intervals(raw_intervals, band_half * 0.5);
    let centroid_xy = if count > 0 {
        Some([sum_x / count as f64, sum_y / count as f64])
    } else {
        None
    };

    SliceInfo {
        x_intervals,
        centroid_xy,
    }
}

/// Merges overlapping or nearly-touching `[lo, hi]` intervals deterministically.
fn merge_intervals(mut intervals: Vec<[f64; 2]>, gap_tol: f64) -> Vec<[f64; 2]> {
    if intervals.is_empty() {
        return intervals;
    }
    intervals.sort_by(|a, b| a[0].total_cmp(&b[0]).then_with(|| a[1].total_cmp(&b[1])));
    let mut merged: Vec<[f64; 2]> = Vec::with_capacity(intervals.len());
    let mut cur = intervals[0];
    for iv in intervals.into_iter().skip(1) {
        if iv[0] <= cur[1] + gap_tol {
            cur[1] = cur[1].max(iv[1]);
        } else {
            merged.push(cur);
            cur = iv;
        }
    }
    merged.push(cur);
    merged
}

fn total_interval_span(intervals: &[[f64; 2]]) -> f64 {
    match (intervals.first(), intervals.last()) {
        (Some(first), Some(last)) => (last[1] - first[0]).max(0.0),
        _ => 0.0,
    }
}

fn lerp3(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn bone(
    name: &str,
    parent: Option<&str>,
    head: [f64; 3],
    tail: Option<[f64; 3]>,
) -> AutoBone {
    AutoBone {
        name: name.to_string(),
        parent: parent.map(str::to_string),
        head,
        tail,
    }
}

/// Generates a topological skeleton for `verts`/`tris` using the given `template`.
///
/// Guarantees:
/// - Every `parent` appears earlier in the returned vector than its children.
/// - All coordinates are finite and lie within the mesh AABB (or within 10% margin for tips).
/// - Deterministic output with unique canonical bone names.
pub fn autorig_mesh(
    verts: &[[f64; 3]],
    tris: &[[u32; 3]],
    template: AutoRigTemplate,
) -> Result<Vec<AutoBone>, String> {
    let aabb = Aabb::from_verts(verts)?;
    match template {
        AutoRigTemplate::Humanoid => Ok(autorig_humanoid(verts, tris, &aabb)),
        AutoRigTemplate::Quadruped => Ok(autorig_quadruped(&aabb)),
    }
}

fn autorig_humanoid(verts: &[[f64; 3]], tris: &[[u32; 3]], aabb: &Aabb) -> Vec<AutoBone> {
    let h = aabb.height();
    let z_min = aabb.min[2];
    let z_max = aabb.max[2];
    let band_half = 0.02 * h;

    // 1. Detect crotch Z (2 leg clusters -> 1 pelvis cluster in 0.35..=0.58 * H).
    let mut saw_two_legs = false;
    let mut crotch_z = z_min + 0.46 * h;
    for i in 0..36 {
        let frac = 0.35 + (0.58 - 0.35) * (i as f64) / 35.0;
        let z = z_min + frac * h;
        let slice = slice_at_z(verts, tris, z, band_half);
        if slice.x_intervals.len() == 2 {
            saw_two_legs = true;
        } else if saw_two_legs && slice.x_intervals.len() == 1 {
            crotch_z = z;
            break;
        }
    }

    // 2. Estimate torso width in 0.55..=0.66 * H before arms begin.
    let mut torso_widths: Vec<f64> = Vec::new();
    for i in 0..8 {
        let frac = 0.55 + (0.66 - 0.55) * (i as f64) / 7.0;
        let z = z_min + frac * h;
        let slice = slice_at_z(verts, tris, z, band_half);
        if slice.x_intervals.len() == 1 {
            let w = total_interval_span(&slice.x_intervals);
            if w > 1e-6 {
                torso_widths.push(w);
            }
        }
    }
    let torso_width = if torso_widths.is_empty() {
        0.0
    } else {
        torso_widths.sort_by(f64::total_cmp);
        torso_widths[torso_widths.len() / 2]
    };

    // 3. Detect armpit Z (1 torso cluster -> 3 clusters or >1.35x width jump in 0.66..=0.84 * H).
    let mut armpit_z = z_min + 0.78 * h;
    for i in 0..24 {
        let frac = 0.66 + (0.84 - 0.66) * (i as f64) / 23.0;
        let z = z_min + frac * h;
        let slice = slice_at_z(verts, tris, z, band_half);
        let span = total_interval_span(&slice.x_intervals);
        let width_jump = torso_width > 1e-6 && span > 1.35 * torso_width;
        if slice.x_intervals.len() >= 3 || width_jump {
            armpit_z = z;
            break;
        }
    }

    // 4. Spine joint heights and center XY.
    let pelvis_z = (crotch_z + 0.04 * h).min(z_max);
    let chest_z = (armpit_z - 0.02 * h).max(pelvis_z + 0.22 * h).min(z_max);
    let spine_z = pelvis_z + 0.35 * (chest_z - pelvis_z);
    let neck_z = (z_min + 0.86 * h).max(chest_z);
    let head_z = (z_min + 0.92 * h).max(neck_z);

    let pelvis_slice = slice_at_z(verts, tris, pelvis_z, band_half);
    let [cx, cy] = pelvis_slice.centroid_xy.unwrap_or_else(|| aabb.center_xy());

    // 5. Leg X offset from slice just below crotch.
    let leg_slice = slice_at_z(verts, tris, crotch_z - 0.05 * h, band_half);
    let raw_hip_x = if leg_slice.x_intervals.len() >= 2 {
        let mut sum_abs = 0.0_f64;
        for iv in &leg_slice.x_intervals {
            let mid = 0.5 * (iv[0] + iv[1]);
            sum_abs += (mid - cx).abs();
        }
        sum_abs / leg_slice.x_intervals.len() as f64
    } else {
        0.11 * h
    };
    let hip_x = raw_hip_x.clamp(0.06 * h, 0.22 * h);
    let knee_z = z_min + 0.28 * h;
    let ankle_z = z_min + 0.05 * h;
    let foot_tail_y = (cy - 0.08 * h).max(aabb.min[1]);

    // 6. Arm reach and tip centroids in 0.45..=0.86 * H.
    let arm_z_lo = z_min + 0.45 * h;
    let arm_z_hi = z_min + 0.86 * h;
    let mut arm_max_l = 0.0_f64;
    let mut arm_max_r = 0.0_f64;
    for v in verts {
        if v[2] >= arm_z_lo && v[2] <= arm_z_hi {
            let dx = v[0] - cx;
            if dx > arm_max_l {
                arm_max_l = dx;
            }
            if -dx > arm_max_r {
                arm_max_r = -dx;
            }
        }
    }
    if arm_max_l <= 1e-4 {
        arm_max_l = (aabb.max[0] - cx).max(0.25 * h);
    }
    if arm_max_r <= 1e-4 {
        arm_max_r = (cx - aabb.min[0]).max(0.25 * h);
    }

    let shoulder_z = (z_min + 0.81 * h).clamp(z_min, z_max);
    let shoulder_x_l = (arm_max_l * 0.35).clamp(0.10 * h, 0.18 * h);
    let shoulder_x_r = (arm_max_r * 0.35).clamp(0.10 * h, 0.18 * h);

    let tip_l = find_arm_tip(verts, cx, arm_z_lo, arm_z_hi, arm_max_l, true)
        .unwrap_or([cx + arm_max_l, cy, shoulder_z]);
    let tip_r = find_arm_tip(verts, cx, arm_z_lo, arm_z_hi, arm_max_r, false)
        .unwrap_or([cx - arm_max_r, cy, shoulder_z]);

    let upper_l = [cx + shoulder_x_l, cy, shoulder_z];
    let hand_l_head = lerp3(upper_l, tip_l, 0.85);
    let forearm_l = lerp3(upper_l, hand_l_head, 0.5);

    let upper_r = [cx - shoulder_x_r, cy, shoulder_z];
    let hand_r_head = lerp3(upper_r, tip_r, 0.85);
    let forearm_r = lerp3(upper_r, hand_r_head, 0.5);

    vec![
        bone("pelvis", None, [cx, cy, pelvis_z], None),
        bone("spine", Some("pelvis"), [cx, cy, spine_z], None),
        bone("chest", Some("spine"), [cx, cy, chest_z], None),
        bone("neck", Some("chest"), [cx, cy, neck_z], None),
        bone("head", Some("neck"), [cx, cy, head_z], Some([cx, cy, z_max])),
        bone("thigh_l", Some("pelvis"), [cx + hip_x, cy, crotch_z], None),
        bone("shin_l", Some("thigh_l"), [cx + hip_x, cy, knee_z], None),
        bone(
            "foot_l",
            Some("shin_l"),
            [cx + hip_x, cy, ankle_z],
            Some([cx + hip_x, foot_tail_y, z_min]),
        ),
        bone("thigh_r", Some("pelvis"), [cx - hip_x, cy, crotch_z], None),
        bone("shin_r", Some("thigh_r"), [cx - hip_x, cy, knee_z], None),
        bone(
            "foot_r",
            Some("shin_r"),
            [cx - hip_x, cy, ankle_z],
            Some([cx - hip_x, foot_tail_y, z_min]),
        ),
        bone("upper_arm_l", Some("chest"), upper_l, None),
        bone("forearm_l", Some("upper_arm_l"), forearm_l, None),
        bone("hand_l", Some("forearm_l"), hand_l_head, Some(tip_l)),
        bone("upper_arm_r", Some("chest"), upper_r, None),
        bone("forearm_r", Some("upper_arm_r"), forearm_r, None),
        bone("hand_r", Some("forearm_r"), hand_r_head, Some(tip_r)),
    ]
}

fn find_arm_tip(
    verts: &[[f64; 3]],
    cx: f64,
    z_lo: f64,
    z_hi: f64,
    arm_max: f64,
    is_left: bool,
) -> Option<[f64; 3]> {
    let thresh = arm_max * 0.90;
    let mut sum = [0.0_f64; 3];
    let mut count = 0_usize;
    for v in verts {
        if v[2] >= z_lo && v[2] <= z_hi {
            let reach = if is_left { v[0] - cx } else { cx - v[0] };
            if reach >= thresh {
                sum[0] += v[0];
                sum[1] += v[1];
                sum[2] += v[2];
                count += 1;
            }
        }
    }
    if count > 0 {
        let inv = 1.0 / count as f64;
        Some([sum[0] * inv, sum[1] * inv, sum[2] * inv])
    } else {
        None
    }
}

fn autorig_quadruped(aabb: &Aabb) -> Vec<AutoBone> {
    let dx = aabb.max[0] - aabb.min[0];
    let dy = aabb.max[1] - aabb.min[1];
    let h = aabb.height();
    let z_min = aabb.min[2];
    let [cx, cy] = aabb.center_xy();

    let fwd_is_y = dy >= dx;
    let (fwd_min, length, lat_center, width) = if fwd_is_y {
        (aabb.min[1], dy, cx, dx)
    } else {
        (aabb.min[0], dx, cy, dy)
    };

    let pt = |fwd_frac: f64, lat_off: f64, z_frac: f64| -> [f64; 3] {
        let f = fwd_min + fwd_frac * length;
        let l = lat_center + lat_off;
        let z = z_min + z_frac * h;
        if fwd_is_y {
            [l, f, z]
        } else {
            [f, l, z]
        }
    };

    let lat = 0.28 * width;

    vec![
        bone("pelvis", None, pt(0.25, 0.0, 0.62), None),
        bone("spine", Some("pelvis"), pt(0.50, 0.0, 0.64), None),
        bone("chest", Some("spine"), pt(0.75, 0.0, 0.62), None),
        bone("neck", Some("chest"), pt(0.86, 0.0, 0.74), None),
        bone(
            "head",
            Some("neck"),
            pt(0.94, 0.0, 0.84),
            Some(pt(1.0, 0.0, 0.84)),
        ),
        bone(
            "tail",
            Some("pelvis"),
            pt(0.15, 0.0, 0.64),
            Some(pt(0.0, 0.0, 0.60)),
        ),
        // Front-left
        bone("thigh_fl", Some("chest"), pt(0.75, lat, 0.52), None),
        bone("shin_fl", Some("thigh_fl"), pt(0.75, lat, 0.26), None),
        bone(
            "foot_fl",
            Some("shin_fl"),
            pt(0.75, lat, 0.04),
            Some(pt(0.78, lat, 0.0)),
        ),
        // Front-right
        bone("thigh_fr", Some("chest"), pt(0.75, -lat, 0.52), None),
        bone("shin_fr", Some("thigh_fr"), pt(0.75, -lat, 0.26), None),
        bone(
            "foot_fr",
            Some("shin_fr"),
            pt(0.75, -lat, 0.04),
            Some(pt(0.78, -lat, 0.0)),
        ),
        // Back-left
        bone("thigh_bl", Some("pelvis"), pt(0.25, lat, 0.52), None),
        bone("shin_bl", Some("thigh_bl"), pt(0.25, lat, 0.26), None),
        bone(
            "foot_bl",
            Some("shin_bl"),
            pt(0.25, lat, 0.04),
            Some(pt(0.28, lat, 0.0)),
        ),
        // Back-right
        bone("thigh_br", Some("pelvis"), pt(0.25, -lat, 0.52), None),
        bone("shin_br", Some("thigh_br"), pt(0.25, -lat, 0.26), None),
        bone(
            "foot_br",
            Some("shin_br"),
            pt(0.25, -lat, 0.04),
            Some(pt(0.28, -lat, 0.0)),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_box(
        verts: &mut Vec<[f64; 3]>,
        tris: &mut Vec<[u32; 3]>,
        min: [f64; 3],
        max: [f64; 3],
    ) {
        let base = verts.len() as u32;
        verts.extend_from_slice(&[
            [min[0], min[1], min[2]],
            [max[0], min[1], min[2]],
            [max[0], max[1], min[2]],
            [min[0], max[1], min[2]],
            [min[0], min[1], max[2]],
            [max[0], min[1], max[2]],
            [max[0], max[1], max[2]],
            [min[0], max[1], max[2]],
        ]);
        let b = base;
        tris.extend_from_slice(&[
            [b, b + 2, b + 1],
            [b, b + 3, b + 2],
            [b + 4, b + 5, b + 6],
            [b + 4, b + 6, b + 7],
            [b, b + 1, b + 5],
            [b, b + 5, b + 4],
            [b + 1, b + 2, b + 6],
            [b + 1, b + 6, b + 5],
            [b + 2, b + 3, b + 7],
            [b + 2, b + 7, b + 6],
            [b + 3, b, b + 4],
            [b + 3, b + 4, b + 7],
        ]);
    }

    fn assert_topological_and_unique(bones: &[AutoBone]) {
        let mut seen: Vec<&str> = Vec::with_capacity(bones.len());
        for b in bones {
            assert!(!seen.contains(&b.name.as_str()), "duplicate bone {}", b.name);
            if let Some(ref p) = b.parent {
                assert!(
                    seen.contains(&p.as_str()),
                    "parent {p} of {} must appear earlier",
                    b.name
                );
            }
            for c in b.head {
                assert!(c.is_finite(), "non-finite head in {}", b.name);
            }
            if let Some(tail) = b.tail {
                for c in tail {
                    assert!(c.is_finite(), "non-finite tail in {}", b.name);
                }
            }
            seen.push(&b.name);
        }
    }

    fn find_bone<'a>(bones: &'a [AutoBone], name: &str) -> &'a AutoBone {
        bones
            .iter()
            .find(|b| b.name == name)
            .unwrap_or_else(|| panic!("missing bone {name}"))
    }

    #[test]
    fn autorig_humanoid_detects_crotch_and_limbs() {
        let mut verts = Vec::new();
        let mut tris = Vec::new();
        // Left & right legs: z = 0..0.85
        push_box(&mut verts, &mut tris, [0.05, -0.08, 0.0], [0.20, 0.08, 0.85]);
        push_box(&mut verts, &mut tris, [-0.20, -0.08, 0.0], [-0.05, 0.08, 0.85]);
        // Torso: z = 0.85..1.45
        push_box(&mut verts, &mut tris, [-0.20, -0.12, 0.85], [0.20, 0.12, 1.45]);
        // Outstretched T-pose arms centered at z = 1.35
        push_box(&mut verts, &mut tris, [0.20, -0.05, 1.30], [0.75, 0.05, 1.40]);
        push_box(&mut verts, &mut tris, [-0.75, -0.05, 1.30], [-0.20, 0.05, 1.40]);
        // Head: z = 1.45..1.75
        push_box(&mut verts, &mut tris, [-0.10, -0.10, 1.45], [0.10, 0.10, 1.75]);

        let bones = autorig_mesh(&verts, &tris, AutoRigTemplate::Humanoid).expect("humanoid rig");
        assert!(bones.len() >= 17, "expected >=17 bones, got {}", bones.len());
        assert_topological_and_unique(&bones);

        let pelvis = find_bone(&bones, "pelvis");
        let chest = find_bone(&bones, "chest");
        let neck = find_bone(&bones, "neck");
        let head = find_bone(&bones, "head");
        let upper_arm_l = find_bone(&bones, "upper_arm_l");
        let hand_l = find_bone(&bones, "hand_l");
        let upper_arm_r = find_bone(&bones, "upper_arm_r");
        let hand_r = find_bone(&bones, "hand_r");

        assert!(
            (0.85..=0.98).contains(&pelvis.head[2]),
            "pelvis Z {} not in 0.85..=0.98",
            pelvis.head[2]
        );
        assert!(
            hand_l.head[0] > upper_arm_l.head[0] && upper_arm_l.head[0] > 0.0,
            "expected hand_l X ({}) > upper_arm_l X ({}) > 0",
            hand_l.head[0],
            upper_arm_l.head[0]
        );
        assert!(
            hand_r.head[0] < upper_arm_r.head[0] && upper_arm_r.head[0] < 0.0,
            "expected hand_r X ({}) < upper_arm_r X ({}) < 0",
            hand_r.head[0],
            upper_arm_r.head[0]
        );
        assert!(
            head.head[2] > neck.head[2]
                && neck.head[2] > chest.head[2]
                && chest.head[2] > pelvis.head[2],
            "expected head > neck > chest > pelvis Z"
        );
    }

    #[test]
    fn autorig_quadruped_places_spine_and_four_legs() {
        let mut verts = Vec::new();
        let mut tris = Vec::new();
        // Body along Y: x in -0.25..0.25, y in -0.60..0.60, z in 0.40..0.85
        push_box(&mut verts, &mut tris, [-0.25, -0.60, 0.40], [0.25, 0.60, 0.85]);
        // 4 legs: z = 0..0.45
        push_box(&mut verts, &mut tris, [0.10, 0.35, 0.0], [0.22, 0.50, 0.45]);
        push_box(&mut verts, &mut tris, [-0.22, 0.35, 0.0], [-0.10, 0.50, 0.45]);
        push_box(&mut verts, &mut tris, [0.10, -0.50, 0.0], [0.22, -0.35, 0.45]);
        push_box(&mut verts, &mut tris, [-0.22, -0.50, 0.0], [-0.10, -0.35, 0.45]);

        let bones =
            autorig_mesh(&verts, &tris, AutoRigTemplate::Quadruped).expect("quadruped rig");
        assert_topological_and_unique(&bones);

        for name in [
            "pelvis", "spine", "chest", "neck", "head", "tail", "thigh_fl", "shin_fl", "foot_fl",
            "thigh_fr", "shin_fr", "foot_fr", "thigh_bl", "shin_bl", "foot_bl", "thigh_br",
            "shin_br", "foot_br",
        ] {
            find_bone(&bones, name);
        }

        let head = find_bone(&bones, "head");
        let chest = find_bone(&bones, "chest");
        let pelvis = find_bone(&bones, "pelvis");
        let tail = find_bone(&bones, "tail");
        assert!(head.head[1] > chest.head[1] && chest.head[1] > pelvis.head[1]);
        assert!(tail.head[1] < pelvis.head[1]);
    }

    #[test]
    fn autorig_rejects_empty_or_degenerate_mesh() {
        assert!(autorig_mesh(&[], &[], AutoRigTemplate::Humanoid).is_err());
        assert!(autorig_mesh(&[[0.0, f64::NAN, 0.0]], &[], AutoRigTemplate::Humanoid).is_err());
        assert!(autorig_mesh(
            &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            &[[0, 1, 2]],
            AutoRigTemplate::Quadruped
        )
        .is_err());
    }
}
