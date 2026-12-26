//! Analytic witnesses for the sampled, planar gate wall, not a gameplay physics test.

use super::{profiles, spec::Gate};
use serde_json::{json, Value};

const CAPSULE_RADIUS: f64 = 0.30;
const CAPSULE_HEIGHT: f64 = 1.80;
const PROOF_MARGIN: f64 = 1.0e-6;
const END_PAD: f64 = 0.25;

fn ordered_arc(arc: &[(f64, f64)]) -> bool {
    arc.len() >= 2
        && arc.iter().all(|&(x, z)| x.is_finite() && z.is_finite())
        && arc.windows(2).all(|pair| pair[0].0 < pair[1].0)
}

/// Height of the actual tessellated opening at x. No extrapolation or analytic
/// ellipse: each edge is the same straight segment used in the wall mesh.
pub(super) fn clearance(arc: &[(f64, f64)], x: f64) -> Option<f64> {
    if !x.is_finite() || !ordered_arc(arc) {
        return None;
    }
    let right = arc.partition_point(|&(sample_x, _)| sample_x < x);
    let (x1, z1) = *arc.get(right)?;
    if x == x1 {
        return Some(z1);
    }
    let (x0, z0) = *arc.get(right.checked_sub(1)?)?;
    let span = x1 - x0;
    if !span.is_finite() {
        return None;
    }
    let t = (x - x0) / span;
    let z = (1.0 - t) * z0 + t * z1;
    z.is_finite().then_some(z)
}

fn min_roof_height(arc: &[(f64, f64)], left: f64, right: f64) -> Option<f64> {
    let at_ends = clearance(arc, left)?.min(clearance(arc, right)?);
    // Every edge is linear. The only other candidates for the minimum are
    // profile vertices strictly between the ends of the capsule's span.
    Some(
        arc.iter()
            .filter(|&&(x, _)| left < x && x < right)
            .fold(at_ends, |min_z, &(_, z)| min_z.min(z)),
    )
}

/// Describe the collider in Sculta-local metres and certify two straight Y
/// sweeps against it. Neither route verifies the rest of the rendered scene.
pub(super) fn witness(g: &Gate, arc: &[(f64, f64)]) -> Result<Value, String> {
    let wall_half = g.wall_width * 0.5;
    let opening_half = g.opening_width * 0.5;
    let half_depth = g.depth * 0.5;
    let crown = g.spring + g.rise;
    if ![wall_half, opening_half, half_depth, g.wall_height, crown]
        .into_iter()
        .all(f64::is_finite)
        || opening_half <= 0.0
        || wall_half <= opening_half
        || half_depth <= PROOF_MARGIN
        || g.spring <= 0.0
        || g.rise <= 0.0
        || g.wall_height <= crown
    {
        return Err(
            "unsupported gate collider dimensions: expected a solid wall with an open arch and positive depth"
                .into(),
        );
    }
    if !ordered_arc(arc)
        || arc.len().checked_sub(1) != Some(g.segments)
        || arc.first() != Some(&(-opening_half, g.spring))
        || arc.last() != Some(&(opening_half, g.spring))
        || arc.get(arc.len() / 2) != Some(&(0.0, crown))
        || arc.iter().any(|&(_, z)| z < g.spring || z > crown)
    {
        return Err(
            "unsupported gate collider profile: expected the ordered XZ opening with matching shoulders and crown"
                .into(),
        );
    }

    // The capsule fits inside this swept rectangular envelope at every
    // point along Y. The wall has an invariant XZ section, so strict margins
    // for the entire span prove it cannot touch either jamb or the arch.
    let side_clearance = opening_half - CAPSULE_RADIUS;
    if side_clearance <= PROOF_MARGIN {
        return Err("cannot certify center route: opening has insufficient capsule side clearance".into());
    }
    let roof = min_roof_height(arc, -CAPSULE_RADIUS, CAPSULE_RADIUS)
        .ok_or("cannot certify center route: capsule span is outside the opening profile")?;
    let head_clearance = roof - CAPSULE_HEIGHT;
    if head_clearance <= PROOF_MARGIN {
        return Err("cannot certify center route: opening has insufficient capsule head clearance".into());
    }

    // For the negative control, prove an actual interior overlap, not just
    // failure of the conservative envelope. At Y=0, Z=radius, this point
    // is inside the capsule and inside the solid left jamb.
    let edge_x = -opening_half + CAPSULE_RADIUS * 0.50;
    let overlap_x = edge_x - CAPSULE_RADIUS * 0.75;
    if !(overlap_x > -wall_half + PROOF_MARGIN
        && overlap_x < -opening_half - PROOF_MARGIN
        && (overlap_x - edge_x).abs() < CAPSULE_RADIUS - PROOF_MARGIN
        && CAPSULE_RADIUS < g.wall_height - PROOF_MARGIN)
    {
        return Err("cannot certify blocked route: could not prove capsule overlap inside the left jamb".into());
    }

    // The whole capsule starts and ends outside the wall's Y slab.
    let end_y = half_depth + CAPSULE_RADIUS + END_PAD;
    Ok(json!({
        "schema_version": 1,
        "units": "m",
        "coordinates": "Sculta-local XYZ, Z up, Y through gate",
        "glb_y_up_from_local_xyz": ["x", "z", "-y"],
        "check_kind": "analytic",
        "gameplay_validated": false,
        "scope": "Extruded gate wall only. No floor, decoration, other scene collision, or game engine controller was tested.",
        "collider": {
            "part": "gate_wall",
            "shape": "extruded_xz_polygon",
            "profile_xz_m": profiles::wall(g, arc),
            "y_range_m": [-half_depth, half_depth]
        },
        "opening_profile_xz_m": arc,
        "capsule": {
            "up_axis": "+Z",
            "radius_m": CAPSULE_RADIUS,
            "total_height_m": CAPSULE_HEIGHT
        },
        "checks": {
            "center_route": {
                "outcome": "clear",
                "method": "conservative capsule bounding envelope against piecewise opening",
                "start_foot_xyz_m": [0.0, -end_y, 0.0],
                "end_foot_xyz_m": [0.0, end_y, 0.0],
                "minimum_side_clearance_m": side_clearance,
                "minimum_envelope_head_clearance_m": head_clearance
            },
            "blocked_route": {
                "outcome": "blocked",
                "method": "interior point in both capsule and left jamb when the capsule foot is at Y=0",
                "start_foot_xyz_m": [edge_x, -end_y, 0.0],
                "end_foot_xyz_m": [edge_x, end_y, 0.0],
                "overlap_point_xyz_m": [overlap_x, 0.0, CAPSULE_RADIUS]
            }
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::{clearance, min_roof_height, profiles, witness, Gate, CAPSULE_HEIGHT, CAPSULE_RADIUS};
    use serde_json::json;

    fn gate() -> Gate {
        Gate {
            wall_width: 4.8,
            wall_height: 3.65,
            depth: 0.8,
            opening_width: 2.4,
            spring: 1.95,
            rise: 1.2,
            trim_width: 0.18,
            segments: 20,
        }
    }

    #[test]
    fn clearance_is_piecewise_and_does_not_extrapolate() {
        let arc = [(-2.0, 1.0), (0.0, 3.0), (1.0, 2.0)];
        assert_eq!(clearance(&arc, -2.0), Some(1.0));
        assert_eq!(clearance(&arc, -1.0), Some(2.0));
        assert_eq!(clearance(&arc, 0.0), Some(3.0));
        assert_eq!(clearance(&arc, 0.25), Some(2.75));
        assert_eq!(clearance(&arc, 1.0), Some(2.0));
        assert_eq!(clearance(&arc, -2.01), None);
        assert_eq!(clearance(&arc, 1.01), None);
        assert_eq!(clearance(&arc, f64::NAN), None);
        assert_eq!(clearance(&[(0.0, 2.0), (0.0, 3.0)], 0.0), None);
        assert_eq!(clearance(&[(0.0, 2.0), (1.0, f64::INFINITY)], 0.0), None);
    }

    #[test]
    fn minimum_roof_includes_vertices_inside_capsule_span() {
        let arc = [(-1.0, 2.5), (-0.1, 1.7), (0.0, 3.0), (1.0, 2.0)];
        assert_eq!(min_roof_height(&arc, -0.30, 0.30), Some(1.7));
    }

    #[test]
    fn witness_matches_wall_and_supports_clear_and_blocked_routes() {
        let mut g = gate();
        for width in [0.85, 2.4, 2.88] {
            g.opening_width = width;
            let arc = profiles::opening(&g);
            let report = witness(&g, &arc).expect("supported opening");
            assert_eq!(report["units"], "m");
            assert_eq!(report["glb_y_up_from_local_xyz"], json!(["x", "z", "-y"]));
            assert_eq!(report["check_kind"], "analytic");
            assert_eq!(report["gameplay_validated"], false);
            assert_eq!(report["collider"]["profile_xz_m"], json!(profiles::wall(&g, &arc)));
            assert_eq!(report["collider"]["y_range_m"], json!([-0.4, 0.4]));
            assert_eq!(report["opening_profile_xz_m"], json!(arc));
            assert_eq!(report["capsule"]["radius_m"], CAPSULE_RADIUS);
            assert_eq!(report["capsule"]["total_height_m"], CAPSULE_HEIGHT);

            let clear = &report["checks"]["center_route"];
            assert_eq!(clear["outcome"], "clear");
            assert!(clear["start_foot_xyz_m"][1].as_f64().expect("front") < -0.4 - CAPSULE_RADIUS);
            assert!(clear["end_foot_xyz_m"][1].as_f64().expect("back") > 0.4 + CAPSULE_RADIUS);
            assert!(clear["minimum_envelope_head_clearance_m"].as_f64().expect("head") > 0.0);

            let blocked = &report["checks"]["blocked_route"];
            assert_eq!(blocked["outcome"], "blocked");
            let start_x = blocked["start_foot_xyz_m"][0].as_f64().expect("route x");
            let hit_x = blocked["overlap_point_xyz_m"][0].as_f64().expect("overlap x");
            assert_eq!(blocked["end_foot_xyz_m"][0], start_x);
            assert!(start_x > -width * 0.5);
            assert!(hit_x < -width * 0.5 && hit_x > -g.wall_width * 0.5);
            assert!((hit_x - start_x).abs() < CAPSULE_RADIUS);
        }
    }

    #[test]
    fn low_narrow_opening_at_recipe_limits_still_certifies() {
        let mut g = gate();
        g.opening_width = 0.85;
        g.spring = 1.6;
        g.rise = 0.45;
        g.segments = 8;
        assert!(witness(&g, &profiles::opening(&g)).is_ok());
    }

    #[test]
    fn witness_refuses_malformed_or_unproved_geometry() {
        let mut g = gate();
        let mut arc = profiles::opening(&g);
        arc.swap(2, 3);
        assert!(witness(&g, &arc).expect_err("unordered").contains("profile"));

        g.opening_width = 0.59;
        assert!(witness(&g, &profiles::opening(&g))
            .expect_err("too narrow")
            .contains("side clearance"));

        g.opening_width = 2.4;
        g.spring = 0.70;
        g.rise = 0.45;
        assert!(witness(&g, &profiles::opening(&g))
            .expect_err("too low")
            .contains("head clearance"));

        g.depth = 0.0;
        assert!(witness(&g, &profiles::opening(&g))
            .expect_err("no depth")
            .contains("dimensions"));
    }
}
