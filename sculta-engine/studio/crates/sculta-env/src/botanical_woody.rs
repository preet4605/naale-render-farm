//! Stable branch-graph planners for olive and upright rubber plant. No
//! detail-tier decisions live here: every stem junction and leaf socket is
//! replayed from a species- and hierarchy-keyed seed at every LOD.
use super::*;

const Z: V = [0., 0., 1.];
const GOLD: f32 = 2.399_963_1;

fn rng(seed: u32, key: u64) -> Rng {
    Rng::new(
        (seed as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ key.wrapping_mul(0xbf58_476d_1ce4_e5b9),
    )
}

fn radial(a: f32) -> V {
    [a.cos(), a.sin(), 0.]
}
fn orbit(a: f32, r: f32, z: f32) -> V {
    [r * a.cos(), r * a.sin(), z]
}

fn append_stem(
    plan: &mut PlantPlan,
    parent: Option<usize>,
    points: Vec<V>,
    radii: Vec<f32>,
) -> usize {
    let id = plan.stems.len();
    plan.stems.push(Stem {
        parent,
        points,
        radii,
    });
    id
}

fn sample(s: &Stem, t: f32) -> (V, V, f32) {
    let p = t.clamp(0., 1.) * (s.points.len() - 1) as f32;
    let i = (p.floor() as usize).min(s.points.len() - 2);
    let a = (p - i as f32).clamp(0., 1.);
    let d = norm(sub(s.points[i + 1], s.points[i]));
    (
        lerp(s.points[i], s.points[i + 1], a),
        d,
        s.radii[i] + (s.radii[i + 1] - s.radii[i]) * a,
    )
}

/// Curved taper with a parent-relative knot and a smaller tip radius.
/// Child centerline starts inside the parent by construction; the mesh
/// emitter can let the tube overlap solely at the visual junction.
fn curve(
    plan: &mut PlantPlan,
    parent: usize,
    start: V,
    bend: V,
    end: V,
    r0: f32,
    r1: f32,
) -> usize {
    let delta = sub(end, start);
    append_stem(
        plan,
        Some(parent),
        vec![
            start,
            add(lerp(start, end, 0.32), bend),
            add(lerp(start, end, 0.69), scale(bend, 0.58)),
            add(start, delta),
        ],
        vec![r0, r0 * 0.76 + r1 * 0.24, r0 * 0.32 + r1 * 0.68, r1],
    )
}

/// The surface across-vector stays perpendicular to the midrib. Its twist
/// is about that midrib, not the world up-axis, so it never collapses.
fn leaf_across(direction: V, roll: f32) -> V {
    let side = cross(Z, direction);
    let side = if len(side) > 1e-5 {
        norm(side)
    } else {
        dir_basis(direction).0
    };
    let normal = norm(cross(direction, side));
    norm(add(scale(side, roll.cos()), scale(normal, roll.sin())))
}

fn push_leaf(
    plan: &mut PlantPlan,
    parent: usize,
    socket: V,
    dir: V,
    length: f32,
    width: f32,
    petiole: f32,
    roll: f32,
    bow: f32,
) {
    let d = norm(dir);
    let base = add(socket, scale(d, petiole));
    let tip = add(base, scale(d, length));
    plan.blades.push(Blade {
        socket,
        base,
        tip,
        across: leaf_across(d, roll),
        width,
        bow,
        parent: Some(parent),
    });
}

/// Eight opposite, decussate pairs per olive twig. Each pair's bases are
/// opposite the twig axis at the exact same bark socket; spread, lift and
/// leaf blades vary gently, independently from sibling topology.
fn olive_spray(plan: &mut PlantPlan, id: usize, spec: &PlantSpec, key: u64, az: f32) {
    let (h, w) = (spec.height, spec.width);
    // 2.4m specimen -> roughly 6.6–8.6 cm long, narrow lanceolate leaf.
    let l = (h * 0.033).min(0.086).min(w * 0.10);
    let mut r = rng(spec.seed, key);
    let initial = r.range(0., std::f32::consts::TAU);
    for n in 0..8 {
        // Close-internode opposite pairs run the living twig, rather than
        // making a disconnected terminal bouquet.
        let t = 0.17 + (n as f32) * 0.112 + r.range(-0.015, 0.015);
        let (p, d, _) = sample(&plan.stems[id], t);
        let (a, b) = dir_basis(d);
        let rot = initial + n as f32 * std::f32::consts::FRAC_PI_2;
        let sideways = norm(add(scale(a, rot.cos()), scale(b, rot.sin())));
        for sign in [-1., 1.] {
            let leaf_len = (l * r.range(0.85, 1.12)).min(0.086);
            let lateral = scale(sideways, sign * r.range(0.80, 1.00));
            let mut aim = add(
                add(scale(d, r.range(0.25, 0.59)), lateral),
                scale(Z, r.range(-0.27, 0.15)),
            );
            // Leaves of an exposed twig droop or rise naturally, but avoid
            // all standing vertical and looking like a cluster of spikes.
            aim = add(aim, scale(radial(az), r.range(0.06, 0.26)));
            let dir = norm(aim);
            push_leaf(
                plan,
                id,
                p,
                dir,
                leaf_len,
                leaf_len * r.range(0.25, 0.36),
                leaf_len * r.range(0.06, 0.095),
                if n % 2 == 0 {
                    r.range(-0.68, 0.68)
                } else {
                    sign * r.range(0.57, 1.24)
                },
                leaf_len * r.range(-0.065, 0.105),
            );
        }
    }
}

fn olive(spec: &PlantSpec) -> PlantPlan {
    let (h, w) = (spec.height, spec.width);
    let mut plan = PlantPlan::default();
    let mut r = rng(spec.seed, 1);
    let turn = r.range(0., std::f32::consts::TAU);
    let shoulder = turn + 0.72;
    // Buttressed old trunk: vertical first segment is a planar ground datum.
    // Leader bends toward light, then changes direction above the first fork.
    let root_rad = (h * 0.052).min(w * 0.074);
    let trunk = append_stem(
        &mut plan,
        None,
        vec![
            [0., 0., 0.],
            [0., 0., h * 0.085],
            orbit(turn, w * 0.031, h * 0.205),
            orbit(turn + 0.52, w * 0.055, h * 0.323),
            orbit(turn + 1.10, w * 0.042, h * 0.455),
            orbit(shoulder, w * 0.072, h * 0.605),
            orbit(turn + 1.30, w * 0.088, h * 0.712),
        ],
        vec![
            root_rad * 1.14,
            root_rad * 0.85,
            root_rad * 0.68,
            root_rad * 0.56,
            root_rad * 0.46,
            root_rad * 0.35,
            root_rad * 0.23,
        ],
    );

    // Low radial root toes merge under the trunk flare and touch the
    // surface visually. No root geometry is intentionally below the datum.
    for i in 0..4usize {
        let mut q = rng(spec.seed, 20 + i as u64);
        let a = turn + (std::f32::consts::TAU * i as f32 / 4.) + q.range(-0.22, 0.22);
        let (start, _, _) = sample(&plan.stems[trunk], 0.18);
        let toe = q.range(0.092, 0.154) * w;
        let r0 = root_rad * q.range(0.29, 0.46);
        let r1 = (r0 * 0.22).max(h * 0.0015);
        append_stem(
            &mut plan,
            Some(trunk),
            vec![
                start,
                orbit(a, toe * 0.39, (h * 0.057).max(r0 * 0.83)),
                orbit(a + 0.15, toe * 0.76, (h * 0.021).max(r0 * 0.55)),
                orbit(a + 0.26, toe, (h * 0.0065).max(r1)),
            ],
            vec![r0, r0 * 0.69, r0 * 0.40, r1],
        );
    }

    // Five outward scaffolds at different trunk heights and one imperfect
    // upper leader. Uneven radial reaches produce a lobed olive silhouette,
    // rather than a uniformly spherical bouquet of forks.
    for k in 0..6usize {
        let mut q = rng(spec.seed, 100 + k as u64);
        let leader = k == 5;
        // Five separated canopy sectors with nonconsecutive attachment
        // heights. Golden-angle leaf/twig spirals remain local, but a naked
        // golden-angle crown with only five scaffold limbs has uneven sector
        // gaps that allow adjacent secondary fans to interleave deeply.
        let sector = if leader {
            5. * GOLD
        } else {
            ((k * 2) % 5) as f32 * std::f32::consts::TAU / 5.
        };
        let a = turn + sector + q.range(-0.075, 0.075);
        let t = if leader {
            0.90
        } else {
            0.40 + 0.095 * k as f32 + q.range(-0.012, 0.012)
        };
        let (start, _, rr) = sample(&plan.stems[trunk], t);
        let z = if leader {
            h * 0.89
        } else {
            h * q.range(0.64, 0.76)
        };
        let reach = if leader {
            w * 0.13
        } else {
            w * q.range(0.245, 0.300)
        };
        let end = orbit(a, reach, z.max(start[2] + h * 0.058));
        let bend = add(
            scale(radial(a + 1.5), w * q.range(-0.026, 0.026)),
            scale(Z, h * q.range(-0.038, 0.025)),
        );
        let r0 = rr * q.range(0.59, 0.77);
        let main = curve(&mut plan, trunk, start, bend, end, r0, r0 * 0.30);

        // Side limbs stagger along each scaffold; their crown sprays diverge
        // in both elevation and azimuth, with a stable twig layout per ID.
        for j in 0..4usize {
            let key = 1000 + k as u64 * 32 + j as u64;
            let mut b = rng(spec.seed, key);
            let t = 0.37 + j as f32 * 0.174 + b.range(-0.025, 0.025);
            let (st, _, pr) = sample(&plan.stems[main], t);
            // Alternating side limbs, wider earlier and narrower toward the
            // scaffold tip. This preserves their azimuth ordering away from
            // the parent and prevents same-side sibling tubes crossing.
            let side_offset = [-0.51, 0.51, -0.235, 0.235][j];
            let angle = a + side_offset + b.range(-0.065, 0.065);
            let r = if leader {
                w * b.range(0.165, 0.264)
            } else {
                w * b.range(0.325, 0.389)
            };
            // Taller sockets reach progressively taller terminal stations.
            // A lower lateral must not cut upward through its older/higher
            // sibling to reach the crown. Independent seeded jitter remains.
            let z = if leader {
                h * (0.866 + j as f32 * 0.025 + b.range(-0.011, 0.011))
            } else {
                h * (0.725 + j as f32 * 0.037 + b.range(-0.014, 0.014))
            };
            let end = orbit(angle, r, z.max(st[2] + h * 0.045));
            let bend = add(
                scale(radial(angle + 1.4), w * b.range(-0.018, 0.018)),
                scale(Z, h * b.range(-0.027, 0.018)),
            );
            let r0 = (pr * b.range(0.55, 0.67)).min(root_rad * 0.17);
            let branch = curve(&mut plan, main, st, bend, end, r0, r0 * 0.24);
            for n in 0..3usize {
                let key = 10_000 + k as u64 * 512 + j as u64 * 16 + n as u64;
                let mut m = rng(spec.seed, key);
                let t = 0.27 + n as f32 * 0.30 + m.range(-0.025, 0.025);
                let (st, d, pr) = sample(&plan.stems[branch], t);
                let az = angle + (n as f32 - 1.) * 0.65 + m.range(-0.10, 0.10);
                let horizontal = add(
                    scale(radial(az), w * m.range(0.049, 0.082)),
                    scale(radial(az + 1.57), w * m.range(-0.028, 0.028)),
                );
                let desired = add(add(st, horizontal), scale(Z, h * m.range(0.031, 0.069)));
                // Twig extends along the branch trend, then gently turns.
                let bias = scale(d, h * m.range(0.006, 0.014));
                let mut end = add(desired, bias);
                end[2] = end[2].min(h * 0.965);
                let bend = add(
                    scale(radial(az + 1.5), w * m.range(-0.013, 0.013)),
                    scale(Z, h * m.range(-0.004, 0.009)),
                );
                let r0 = (pr * m.range(0.57, 0.71))
                    .min(root_rad * 0.042)
                    .max(root_rad * 0.012);
                let twig = curve(&mut plan, branch, st, bend, end, r0, r0 * 0.36);
                olive_spray(&mut plan, twig, spec, key + 80_000, az);
            }
        }
    }
    plan
}

/// Alternate spiral leaves on the main stem and the short branch leader.
/// Juvenile leaves at the top are more upright; lower mature leaves bend
/// broadly outward. Blade parameters describe a broad oval midrib surface.
fn rubber_leaves(
    plan: &mut PlantPlan,
    id: usize,
    spec: &PlantSpec,
    count: usize,
    start_t: f32,
    end_t: f32,
    start_az: f32,
    scale_len: f32,
    key: u64,
) {
    let (h, w) = (spec.height, spec.width);
    for i in 0..count {
        let mut r = rng(spec.seed, key + i as u64);
        let u = (i as f32 + 0.5) / count as f32;
        let t = start_t + (end_t - start_t) * u + r.range(-0.008, 0.008);
        let (socket, d, _) = sample(&plan.stems[id], t);
        let az = start_az + i as f32 * GOLD + r.range(-0.13, 0.13);
        let outward = radial(az);
        let higher = (socket[2] / h - 0.64).max(0.);
        let mut tilt = (-0.38 + 0.52 * u + 0.48 * higher + r.range(-0.10, 0.10)).clamp(-0.46, 0.68);
        let factor = (1.06 - 0.30 * u + 0.10 * (std::f32::consts::PI * u).sin()) * scale_len;
        let length = (w * factor * r.range(0.42, 0.50)).min(h * 0.40);
        let width = length * r.range(0.50, 0.60);
        let petiole = (length * r.range(0.13, 0.18)).min(w * 0.085);
        let roll = r.range(-0.58, 0.58);
        // Upward midrib arch and outward/down tip on the mature leaves.
        let bow = length * r.range(0.075, 0.145);
        let mut direction = norm(add(add(outward, scale(d, 0.08)), scale(Z, tilt)));
        // For short, unusually broad specimens, preserve the whole physical
        // blade above the base plane rather than flattening a drooped leaf.
        for _ in 0..8 {
            let across = leaf_across(direction, roll);
            let normal = norm(cross(direction, across));
            let low = socket[2]
                + (petiole + length * if direction[2] < 0. { 1. } else { 0. }) * direction[2]
                - width * 0.5 * across[2].abs()
                - width * 0.065 * normal[2].abs()
                + (bow * normal[2]).min(0.);
            if low >= h * 0.005 {
                break;
            }
            tilt += 0.16;
            direction = norm(add(add(outward, scale(d, 0.08)), scale(Z, tilt)));
        }
        push_leaf(
            plan, id, socket, direction, length, width, petiole, roll, bow,
        );
    }
}

fn rubber(spec: &PlantSpec) -> PlantPlan {
    let (h, w) = (spec.height, spec.width);
    let mut plan = PlantPlan::default();
    let mut r = rng(spec.seed, 500);
    let az = r.range(0., std::f32::consts::TAU);
    let r0 = (h * 0.018).min(w * 0.038);
    let lean = r.range(0.035, 0.067);
    let stem = append_stem(
        &mut plan,
        None,
        vec![
            [0., 0., 0.],
            [0., 0., h * 0.11],
            orbit(az, w * 0.016, h * 0.25),
            orbit(az + 0.35, w * lean * 0.70, h * 0.40),
            orbit(az + 0.53, w * lean, h * 0.55),
            orbit(az + 0.83, w * lean * 0.90, h * 0.70),
            orbit(az + 1.30, w * lean * 0.62, h * 0.84),
            orbit(az + 1.55, w * lean * 0.51, h * 0.965),
        ],
        vec![
            r0,
            r0 * 0.88,
            r0 * 0.78,
            r0 * 0.65,
            r0 * 0.55,
            r0 * 0.42,
            r0 * 0.32,
            r0 * 0.19,
        ],
    );

    rubber_leaves(&mut plan, stem, spec, 22, 0.19, 0.958, az, 1., 600);
    // One smaller side leader. Its base emerges at a real trunk node,
    // with its alternating leaves seeded separately and shorter.
    let (start, _, pr) = sample(&plan.stems[stem], 0.52);
    let angle = az + 2.7;
    let end = add(
        add(start, scale(radial(angle), w * 0.19)),
        scale(Z, h * 0.28),
    );
    let bend = scale(radial(angle), w * 0.045);
    let side = curve(&mut plan, stem, start, bend, end, pr * 0.59, pr * 0.18);
    rubber_leaves(&mut plan, side, spec, 7, 0.24, 0.97, angle + 1.1, 0.68, 800);
    plan
}

/// Fit only when needed. All centerline/socket positions are transformed by
/// the same diagonal map, preserving exact attachments across envelope
/// adjustment. Reorthogonalize leaf width after anisotropic compression.
fn fit_plan(plan: &mut PlantPlan, spec: &PlantSpec) {
    let (mut radius, mut high) = (0.0_f32, 0.0_f32);
    let mut bounds = |p: V, extent: f32| {
        radius = radius.max((p[0] * p[0] + p[1] * p[1]).sqrt() + extent);
        high = high.max(p[2] + extent);
    };
    for stem in &plan.stems {
        for (&p, &r) in stem.points.iter().zip(&stem.radii) {
            bounds(p, r);
        }
    }
    for blade in &plan.blades {
        bounds(blade.socket, 0.);
        let extent = blade.width * 0.5 + blade.bow.abs();
        bounds(blade.base, extent);
        bounds(blade.tip, extent);
    }
    let sx = (spec.width * 0.52 / radius.max(1e-9)).min(1.);
    let sz = (spec.height * 1.012 / high.max(1e-9)).min(1.);
    if sx == 1. && sz == 1. {
        return;
    }
    let point = |p: V| [p[0] * sx, p[1] * sx, p[2] * sz];
    for stem in &mut plan.stems {
        for p in &mut stem.points {
            *p = point(*p);
        }
        for r in &mut stem.radii {
            *r *= sx.min(sz);
        }
    }
    for blade in &mut plan.blades {
        let old = norm(sub(blade.tip, blade.base));
        let normal = norm(cross(old, blade.across));
        let scaled_across = point(blade.across);
        blade.socket = point(blade.socket);
        blade.base = point(blade.base);
        blade.tip = point(blade.tip);
        let direction = norm(sub(blade.tip, blade.base));
        let projected = sub(
            scaled_across,
            scale(direction, dot(direction, scaled_across)),
        );
        let length = len(projected);
        if length > 1e-7 {
            blade.across = scale(projected, length.recip());
            blade.width *= length;
        } else {
            blade.across = dir_basis(direction).0;
            blade.width *= sx.min(sz);
        }
        blade.bow *= dot(point(normal), norm(cross(direction, blade.across)));
    }
}

pub(super) fn plan(spec: &PlantSpec) -> Result<PlantPlan, String> {
    // Basic finite validation also occurs at the central planning entry.
    if !spec.height.is_finite() || !spec.width.is_finite() || spec.height <= 0. || spec.width <= 0.
    {
        return Err("invalid woody plant dimensions".into());
    }
    let mut out = match spec.species {
        Species::Olive => olive(spec),
        Species::Rubber => rubber(spec),
        _ => return Err("woody species planner requires Olive or Rubber".into()),
    };
    fit_plan(&mut out, spec);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn olive_opposite_sprays_are_on_living_twigs_not_a_canopy_fill() {
        for seed in [1, 42, 99, 2026] {
            let spec = PlantSpec {
                species: Species::Olive,
                height: 2.4,
                width: 2.0,
                seed,
                lod: Lod::Mobile,
            };
            let p = plan(&spec).expect("olive plan");
            assert_eq!(p.stems.len(), 107);
            assert_eq!(p.blades.len(), 1152);
            assert_eq!(p.stems[0].points[0], [0., 0., 0.]);
            for pair in p.blades.chunks_exact(2) {
                let (a, b) = (&pair[0], &pair[1]);
                assert_eq!(a.socket, b.socket);
                assert_eq!(a.parent, b.parent);
                let stem = a.parent.expect("twig parent");
                assert!(p.stems[stem].parent.is_some());
                assert!((0.045..=0.09).contains(&len(sub(a.tip, a.base))));
                assert!(a.width < len(sub(a.tip, a.base)) * 0.4);
                assert!(len(sub(a.base, a.socket)) > 0.001);
            }
            let p2 = plan(&PlantSpec {
                lod: Lod::Cinematic,
                ..spec
            })
            .unwrap();
            assert_eq!(p, p2);
        }
    }

    #[test]
    fn rubber_phyllotaxis_is_altitude_ordered_and_broad() {
        for seed in [4, 37, 91] {
            let spec = PlantSpec {
                species: Species::Rubber,
                height: 1.2,
                width: 0.8,
                seed,
                lod: Lod::Mobile,
            };
            let p = plan(&spec).expect("rubber plan");
            assert_eq!(p.stems.len(), 2);
            assert_eq!(p.blades.len(), 29);
            assert_eq!(p.stems[0].points[0], [0., 0., 0.]);
            for stream in [&p.blades[..22], &p.blades[22..]] {
                assert!(stream.windows(2).all(|w| w[1].socket[2] > w[0].socket[2]));
                for b in stream {
                    let length = len(sub(b.tip, b.base));
                    assert!((0.32..=0.70).contains(&(b.width / length)));
                    assert!(length > 0.09);
                    assert!(len(sub(b.base, b.socket)) > 0.005);
                }
            }
            assert_eq!(
                p,
                plan(&PlantSpec {
                    lod: Lod::Balanced,
                    ..spec
                })
                .unwrap()
            );
        }
    }
}
