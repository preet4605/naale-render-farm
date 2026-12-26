//! Static compound collision for the authored arch. Coordinates are metres, +Y up,
//! floor at y=0, and travel along Z. Piers fill the visual courses, and radial
//! stone joints and bevels are intentionally simplified; there is no floor or
//! single hull across the passage.

use super::Recipe;
use serde::Serialize;
use std::f64::consts::PI;

const MIN_EDGE_M: f64 = 0.0001;
const MIN_VOLUME_M3: f64 = 1.0e-9;
const MAX_F32_DRIFT_M: f64 = 0.00001;
const ENVELOPE_EPS_M: f64 = 1.0e-9;

const CAPSULE_RADIUS_M: f64 = 0.30;
const CAPSULE_HEIGHT_M: f64 = 1.80; // Total height, including both endcaps.
const ROUTES_X_M: [f64; 3] = [0.0, -0.35, 0.35];
const MIN_ROUTE_GAP_M: f64 = 0.01;

/// One closed convex extrusion: four CCW XY vertices on -Z, then their
/// counterparts in the same order on +Z. Supply these eight points to the
/// runtime's convex-shape constructor, not as triangle indices.
#[derive(Clone, Debug, Serialize)]
pub(super) struct Hull {
    pub id: String,
    pub points: [[f64; 3]; 8],
}

pub(super) fn make(r: &Recipe) -> Result<Vec<Hull>, String> {
    Profile::new(
        r.clear_width_m,
        r.spring_y_m,
        r.ring_m,
        r.depth_m,
        r.voussoirs,
    )?
    .build()
}

struct Profile {
    clear_radius: f64,
    spring: f64,
    outer_radius: f64,
    inner_vertex_radius: f64,
    half_depth: f64,
    sectors: usize,
}

impl Profile {
    fn new(width: f64, spring: f64, ring: f64, depth: f64, count: u32) -> Result<Self, String> {
        if [width, spring, ring, depth]
            .iter()
            .any(|&v| !v.is_finite() || v < MIN_EDGE_M)
        {
            return Err("collision dimensions must be finite and positive in metres".into());
        }
        // The recipe provides tighter artistic limits. Bound our own allocation
        // and reject the one-sector case, which cannot leave a convex aperture.
        if !(2..=64).contains(&count) {
            return Err("collision needs 2..=64 radial sectors".into());
        }

        let clear_radius = width * 0.5;
        let outer_radius = clear_radius + ring;
        // Inscribed chords at the nominal inner radius would protrude into the
        // curved opening. Instead, place the inner facet tangent to that radius:
        // the corners on each shared ray lie further out by the secant factor.
        let inner_vertex_radius = clear_radius / (PI / (2.0 * f64::from(count))).cos();
        if !outer_radius.is_finite()
            || !inner_vertex_radius.is_finite()
            || outer_radius - inner_vertex_radius < MIN_EDGE_M
        {
            return Err("collision ring too thin for nondegenerate tangent sectors".into());
        }

        Ok(Self {
            clear_radius,
            spring,
            outer_radius,
            inner_vertex_radius,
            half_depth: depth * 0.5,
            sectors: count as usize,
        })
    }

    fn build(&self) -> Result<Vec<Hull>, String> {
        let mut hulls = Vec::with_capacity(self.sectors + 2);
        hulls.push(prism(
            "left-pier".into(),
            rectangle(-self.outer_radius, -self.clear_radius, self.spring),
            self.half_depth,
        ));
        hulls.push(prism(
            "right-pier".into(),
            rectangle(self.clear_radius, self.outer_radius, self.spring),
            self.half_depth,
        ));

        for i in 0..self.sectors {
            let a = self.ray(i);
            let b = self.ray(i + 1);
            let point =
                |ray: [f64; 2], radius: f64| [ray[0] * radius, self.spring + ray[1] * radius];
            hulls.push(prism(
                format!("ring-{i:02}"),
                [
                    point(a, self.inner_vertex_radius),
                    point(a, self.outer_radius),
                    point(b, self.outer_radius),
                    point(b, self.inner_vertex_radius),
                ],
                self.half_depth,
            ));
        }
        self.validate(&hulls)?;
        Ok(hulls)
    }

    fn ray(&self, i: usize) -> [f64; 2] {
        // Reflect for exact symmetry and exact piers at both spring seams.
        let angle = PI * i.min(self.sectors - i) as f64 / self.sectors as f64;
        let (y, x) = angle.sin_cos();
        if i * 2 == self.sectors {
            [0.0, 1.0]
        } else if i * 2 > self.sectors {
            [-x, y]
        } else {
            [x, y]
        }
    }

    fn validate(&self, hulls: &[Hull]) -> Result<(), String> {
        if hulls.len() != self.sectors + 2 {
            return Err(
                "collision must contain precisely two piers and one hull per sector".into(),
            );
        }
        for hull in hulls {
            validate_prism(hull)?;
            if hull.points[0][2] != -self.half_depth || hull.points[4][2] != self.half_depth {
                return Err(format!("collision {} has an unexpected depth", hull.id));
            }
        }
        for (hull, (id, x0, x1)) in hulls.iter().zip([
            ("left-pier", -self.outer_radius, -self.clear_radius),
            ("right-pier", self.clear_radius, self.outer_radius),
        ]) {
            if hull.id != id
                || hull.points[..4]
                    .iter()
                    .map(|p| [p[0], p[1]])
                    .ne(rectangle(x0, x1, self.spring))
            {
                return Err(format!(
                    "collision {id} lies outside its intended pier envelope"
                ));
            }
        }

        let ring = &hulls[2..];
        for (i, adjacent) in ring.windows(2).enumerate() {
            // The negative-Z endpoints match exactly, hence so do the
            // positive-Z endpoints and the entire rectangular seam.
            if adjacent[0].points[2] != adjacent[1].points[1]
                || adjacent[0].points[3] != adjacent[1].points[0]
            {
                return Err(format!("collision radial seam {i} is not closed"));
            }
        }

        // The exact piers already cover [clear_radius, outer_radius] at y=spring
        // (reflected for the left). Each end wedge meets it over a face of
        // positive area from the tangent corner to the outer corner.
        let last = self.sectors - 1;
        for (side, inner, outer) in [
            (1.0, ring[0].points[0], ring[0].points[1]),
            (-1.0, ring[last].points[3], ring[last].points[2]),
        ] {
            if inner[1] != self.spring
                || outer[1] != self.spring
                || outer[0] * side != self.outer_radius
                || inner[0] * side < self.clear_radius
                || (outer[0] - inner[0]) * side < MIN_EDGE_M
            {
                return Err("collision spring seam does not meet its pier over a face".into());
            }
        }

        for (i, sector) in ring.iter().enumerate() {
            if sector.id != format!("ring-{i:02}") {
                return Err(
                    "collision radial sectors are not in right-to-left angular order".into(),
                );
            }
            let start = self.ray(i);
            let end = self.ray(i + 1);
            let (sin, cos) = (PI * (i as f64 + 0.5) / self.sectors as f64).sin_cos();
            let normal = [cos, sin];
            for (j, p) in sector.points[..4].iter().enumerate() {
                let p = [p[0], p[1] - self.spring];
                let radial = p[0].hypot(p[1]);
                let distance = dot(normal, p);
                let inner_corner = j == 0 || j == 3;
                if radial > self.outer_radius + ENVELOPE_EPS_M
                    || distance < self.clear_radius - ENVELOPE_EPS_M
                    || cross(start, p) < -ENVELOPE_EPS_M
                    || cross(p, end) < -ENVELOPE_EPS_M
                    || (inner_corner && (distance - self.clear_radius).abs() > ENVELOPE_EPS_M)
                    || (!inner_corner && (radial - self.outer_radius).abs() > ENVELOPE_EPS_M)
                {
                    return Err(format!(
                        "collision {} leaves its intended annular sector envelope",
                        sector.id
                    ));
                }
            }
        }

        for x in ROUTES_X_M {
            let gap = self.route_gap(ring, x);
            if !gap.is_finite() || gap < MIN_ROUTE_GAP_M {
                return Err(format!(
                    "collision does not guarantee a 1.80 m capsule opening at x={x:.2} m"
                ));
            }
        }
        Ok(())
    }

    fn route_gap(&self, ring: &[Hull], x: f64) -> f64 {
        // Collision is extruded uniformly along Z. Separating the XY capsule
        // projection from each convex footprint is sufficient for a full sweep.
        let mut gap = self.clear_radius - x.abs() - CAPSULE_RADIUS_M;
        for sector in ring {
            let a = sector.points[0];
            let b = sector.points[3];
            let dx = b[0] - a[0];
            let dy = b[1] - a[1];
            let length = dx.hypot(dy);
            let n = [dy / length, -dx / length]; // Point outward from the passage.
            let shell_min = sector.points[..4]
                .iter()
                .map(|p| dot(n, [p[0], p[1]]))
                .fold(f64::INFINITY, f64::min);
            let top = if n[1] >= 0.0 {
                CAPSULE_HEIGHT_M - CAPSULE_RADIUS_M
            } else {
                CAPSULE_RADIUS_M
            };
            let capsule_max = dot(n, [x, top]) + CAPSULE_RADIUS_M;
            gap = gap.min(shell_min - capsule_max);
        }
        gap
    }
}

fn rectangle(x0: f64, x1: f64, y1: f64) -> [[f64; 2]; 4] {
    [[x0, 0.0], [x1, 0.0], [x1, y1], [x0, y1]]
}

fn prism(id: String, outline: [[f64; 2]; 4], half_depth: f64) -> Hull {
    let points = std::array::from_fn(|i| {
        let [x, y] = outline[i % 4];
        [x, y, if i < 4 { -half_depth } else { half_depth }]
    });
    Hull { id, points }
}

fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn validate_prism(hull: &Hull) -> Result<(), String> {
    // A common runtime importer stores the point array as f32. Reject an
    // extrusion that collapses or unacceptably shifts on that conversion.
    let quantized = hull.points.map(|p| p.map(|v| f64::from(v as f32)));
    if hull
        .points
        .iter()
        .flatten()
        .zip(quantized.iter().flatten())
        .any(|(&x, &q)| !x.is_finite() || !q.is_finite() || (x - q).abs() > MAX_F32_DRIFT_M)
    {
        return Err(format!(
            "collision {} cannot be represented as finite f32 points within 10 micrometres",
            hull.id
        ));
    }
    for points in [&hull.points, &quantized] {
        let z0 = points[0][2];
        let z1 = points[4][2];
        let depth = z1 - z0;
        if depth < MIN_EDGE_M
            || (0..4).any(|i| {
                points[i][2] != z0 || points[i + 4][2] != z1 || points[i][..2] != points[i + 4][..2]
            })
        {
            return Err(format!("collision {} is not a closed extrusion", hull.id));
        }

        let delta = |a: usize, b: usize| [points[b][0] - points[a][0], points[b][1] - points[a][1]];
        for i in 0..4 {
            let next = (i + 1) % 4;
            let edge = delta(i, next);
            let turn = cross(edge, delta(next, (i + 2) % 4));
            if edge[0].hypot(edge[1]) < MIN_EDGE_M || !turn.is_finite() || turn <= 0.0 {
                return Err(format!(
                    "collision {} does not have a strictly convex CCW footprint",
                    hull.id
                ));
            }
        }

        let twice_area = cross(delta(0, 1), delta(0, 2)) + cross(delta(0, 2), delta(0, 3));
        let volume = 0.5 * twice_area * depth;
        if !volume.is_finite() || volume < MIN_VOLUME_M3 {
            return Err(format!(
                "collision {} has insufficient finite volume",
                hull.id
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Profile {
        Profile::new(1.80, 1.80, 0.36, 0.60, 9).expect("valid fixture profile")
    }

    #[test]
    fn default_manifest_has_convex_piers_and_ordered_wedges_without_floor() {
        let p = fixture();
        let hulls = make(&Recipe::default()).expect("valid default collision");
        let expected = [
            "left-pier",
            "right-pier",
            "ring-00",
            "ring-01",
            "ring-02",
            "ring-03",
            "ring-04",
            "ring-05",
            "ring-06",
            "ring-07",
            "ring-08",
        ];
        assert!(hulls.iter().map(|h| h.id.as_str()).eq(expected));
        let values = serde_json::to_value(&hulls).expect("finite collision JSON");
        assert_eq!(values[2]["id"], "ring-00");
        assert_eq!(
            values[2]["points"].as_array().expect("point array").len(),
            8
        );

        assert_eq!(hulls[0].points[1], [-0.9, 0.0, -0.3]);
        assert_eq!(hulls[1].points[0], [0.9, 0.0, -0.3]);
        assert!((hulls[0].points[0][0] + 1.26).abs() < 1.0e-12);
        assert_eq!(hulls[0].points[4][2], 0.3);
        assert_eq!(hulls[2].points[0][1], 1.8);
        assert_eq!(hulls[10].points[3][1], 1.8);
        for x in ROUTES_X_M {
            assert!(p.route_gap(&hulls[2..], x) >= 0.25 - ENVELOPE_EPS_M);
        }
    }

    #[test]
    fn all_recipe_dimension_corners_form_an_open_compound() {
        for width in [1.58, 2.8] {
            for spring in [1.45, 2.7] {
                for ring in [0.24, 0.60] {
                    for depth in [0.38, 1.0] {
                        for count in [7, 9, 11] {
                            let p = Profile::new(width, spring, ring, depth, count)
                                .expect("recipe boundary profile");
                            let hulls = p.build().expect("recipe boundary collision");
                            assert_eq!(hulls.len(), count as usize + 2);
                            for x in ROUTES_X_M {
                                let y = (CAPSULE_HEIGHT_M - CAPSULE_RADIUS_M - spring).max(0.0);
                                let analytic_lower = width / 2.0 - x.hypot(y) - CAPSULE_RADIUS_M;
                                assert!(analytic_lower >= 0.136);
                                assert!(
                                    p.route_gap(&hulls[2..], x) >= analytic_lower - ENVELOPE_EPS_M
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn inside_chords_that_trespass_into_the_clear_circle_are_rejected() {
        let p = fixture();
        let mut hulls = p.build().expect("valid default collision");
        let scale = p.clear_radius / p.inner_vertex_radius;
        for sector in &mut hulls[2..] {
            for j in [0, 3, 4, 7] {
                sector.points[j][0] *= scale;
                sector.points[j][1] = p.spring + (sector.points[j][1] - p.spring) * scale;
            }
        }
        assert!(p
            .validate(&hulls)
            .expect_err("inner chords must fail")
            .contains("annular sector envelope"));
    }

    #[test]
    fn seam_gap_and_span_seal_are_rejected() {
        let p = fixture();
        let mut hulls = p.build().expect("valid default collision");
        for j in [0, 1, 4, 5] {
            hulls[3].points[j][0] += 0.002;
        }
        assert!(p
            .validate(&hulls)
            .expect_err("radial seams must touch")
            .contains("radial seam"));

        let mut hulls = p.build().expect("valid default collision");
        hulls[0] = prism(
            "left-pier".into(),
            rectangle(-p.outer_radius, p.outer_radius, p.spring),
            p.half_depth,
        );
        assert!(p
            .validate(&hulls)
            .expect_err("a span-sealing pier must fail")
            .contains("pier envelope"));
    }

    #[test]
    fn impossible_and_unrepresentable_profiles_fail_closed() {
        for (w, y, r, d, n) in [
            (f64::NAN, 1.8, 0.36, 0.6, 9),
            (1.8, 1.8, 0.36, 0.0, 9),
            (1.8, 1.8, 0.36, 0.6, 1),
            (1.8, 1.8, 0.001, 0.6, 7),
            (1.8, 1.8, 0.36, 1.0e30, 9),
            (1.8, 0.12, 0.36, 0.6, 9),
            (0.70, 1.8, 0.36, 0.6, 9),
        ] {
            assert!(
                Profile::new(w, y, r, d, n).and_then(|p| p.build()).is_err(),
                "invalid profile passed: {w} {y} {r} {d} {n}"
            );
        }
    }

    #[test]
    fn degenerate_or_reversed_prisms_fail_closed() {
        let p = fixture();
        let hulls = p.build().expect("valid default collision");
        let mut zero_volume = hulls[2].clone();
        zero_volume.points.copy_within(0..4, 4);
        assert!(validate_prism(&zero_volume).is_err());
        let mut reversed = hulls[2].clone();
        reversed.points[..4].reverse();
        reversed.points[4..].reverse();
        assert!(validate_prism(&reversed)
            .expect_err("reversed prism must fail")
            .contains("strictly convex CCW"));
    }
}
