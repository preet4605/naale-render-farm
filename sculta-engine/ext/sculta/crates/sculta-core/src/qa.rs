//! Scene and part geometry QA report (`qa.rs`).

use crate::invariants::MeshInvariants;
use crate::mesh::PolyMesh;
use crate::scene::Scene;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// Default ground clearance tolerance in scene units (5 mm in metres).
const FLOAT_TOL: f64 = 0.005;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartQa {
    pub name: String,
    pub verts: usize,
    pub faces: usize,
    pub watertight: bool,
    pub consistent_winding: bool,
    pub non_manifold_edges: usize,
    pub non_manifold_verts: usize,
    pub boundary_edges: usize,
    pub degenerate_faces: usize,
    pub nan_verts: usize,
    pub flipped_normals: bool,
    pub floating_islands: usize,
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
    pub min_z: f64,
    pub ground_gap: f64,
    pub floating: bool,
    pub issues: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlapQa {
    pub part_a: String,
    pub part_b: String,
    pub min_distance: f64,
    pub intersecting: bool,
    pub flush_contact: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneQaReport {
    pub ok: bool,
    pub ground_z: f64,
    pub parts: Vec<PartQa>,
    pub overlaps: Vec<OverlapQa>,
    pub total_issues: usize,
}

impl SceneQaReport {
    pub fn to_json_string(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|e| format!("{{\"error\":\"{e}\"}}"))
    }

    pub fn summary(&self) -> String {
        if self.ok {
            return format!(
                "qa: OK ({} parts, 0 issues, 0 overlaps)",
                self.parts.len()
            );
        }
        let mut lines = Vec::with_capacity(self.total_issues);
        for part in &self.parts {
            for issue in &part.issues {
                lines.push(format!("{}: {issue}", part.name));
            }
        }
        for ov in &self.overlaps {
            lines.push(format!(
                "overlap({}, {}): intersecting (min_distance={:.4})",
                ov.part_a, ov.part_b, ov.min_distance
            ));
        }
        lines.join("\n")
    }
}

fn aabb_overlaps_3d(
    a_min: [f64; 3],
    a_max: [f64; 3],
    b_min: [f64; 3],
    b_max: [f64; 3],
    tol: f64,
) -> bool {
    a_min[0] <= b_max[0] + tol
        && a_max[0] + tol >= b_min[0]
        && a_min[1] <= b_max[1] + tol
        && a_max[1] + tol >= b_min[1]
        && a_min[2] <= b_max[2] + tol
        && a_max[2] + tol >= b_min[2]
}

fn xy_overlaps(a_min: [f64; 3], a_max: [f64; 3], b_min: [f64; 3], b_max: [f64; 3], tol: f64) -> bool {
    a_min[0] <= b_max[0] + tol
        && a_max[0] + tol >= b_min[0]
        && a_min[1] <= b_max[1] + tol
        && a_max[1] + tol >= b_min[1]
}

fn inspect_part(name: &str, mesh: &PolyMesh, ground_z: f64) -> PartQa {
    let inv = MeshInvariants::compute(mesh);
    let flipped_normals = inv.watertight && inv.signed_volume < -1e-9;
    let floating_islands = inv.components.saturating_sub(1);
    let min_z = inv.bbox_min[2];
    let ground_gap = min_z - ground_z;

    let mut issues = Vec::new();
    if inv.nan_verts > 0 {
        issues.push(format!("nan_verts={}", inv.nan_verts));
    }
    if inv.non_manifold_edges > 0 {
        issues.push(format!("non_manifold_edges={}", inv.non_manifold_edges));
    }
    if inv.non_manifold_verts > 0 {
        issues.push(format!("non_manifold_verts={}", inv.non_manifold_verts));
    }
    if flipped_normals {
        issues.push(format!(
            "flipped_normals (signed_volume={:.6})",
            inv.signed_volume
        ));
    }
    if floating_islands > 0 {
        issues.push(format!("floating_islands={floating_islands}"));
    }
    if inv.degenerate_faces > 0 {
        issues.push(format!("degenerate_faces={}", inv.degenerate_faces));
    }

    PartQa {
        name: name.to_string(),
        verts: inv.verts,
        faces: inv.faces,
        watertight: inv.watertight,
        consistent_winding: inv.consistent_winding,
        non_manifold_edges: inv.non_manifold_edges,
        non_manifold_verts: inv.non_manifold_verts,
        boundary_edges: inv.boundary_edges,
        degenerate_faces: inv.degenerate_faces,
        nan_verts: inv.nan_verts,
        flipped_normals,
        floating_islands,
        bbox_min: inv.bbox_min,
        bbox_max: inv.bbox_max,
        min_z,
        ground_gap,
        floating: false,
        issues,
    }
}

/// Run geometry and placement QA on a scene (or a single named part).
pub fn run_qa(
    scene: &Scene,
    part_filter: Option<&str>,
    ground_z: f64,
    check_overlaps: bool,
) -> Result<SceneQaReport, String> {
    let filter_name = part_filter.filter(|&n| n != "all");
    let mut meshes: Vec<Cow<'_, PolyMesh>> = Vec::new();
    let mut parts: Vec<PartQa> = Vec::new();

    for node in scene.placed_nodes() {
        if let Some(target) = filter_name {
            if node.name != target {
                continue;
            }
        }
        let mesh = node.world_mesh();
        parts.push(inspect_part(node.name, &mesh, ground_z));
        meshes.push(mesh);
    }

    if let Some(target) = filter_name {
        if parts.is_empty() {
            return Err(format!("qa: unknown part '{target}'"));
        }
    }

    // Check ground/support clearance after collecting all part bounds.
    let bounds: Vec<([f64; 3], [f64; 3])> = parts
        .iter()
        .map(|p| (p.bbox_min, p.bbox_max))
        .collect();
    for (i, part) in parts.iter_mut().enumerate() {
        if part.ground_gap > FLOAT_TOL {
            let supported = bounds.len() > 1
                && bounds.iter().enumerate().any(|(j, (b_min, b_max))| {
                    j != i
                        && (part.min_z - b_max[2]).abs() <= FLOAT_TOL
                        && xy_overlaps(part.bbox_min, part.bbox_max, *b_min, *b_max, 1e-6)
                });
            if !supported {
                part.floating = true;
                part.issues.push(format!(
                    "floating (min_z={:.4}, ground_gap={:.4} > {:.3})",
                    part.min_z, part.ground_gap, FLOAT_TOL
                ));
            }
        }
    }

    let mut overlaps = Vec::new();
    if check_overlaps && meshes.len() >= 2 {
        for i in 0..meshes.len() {
            for j in (i + 1)..meshes.len() {
                if !aabb_overlaps_3d(
                    parts[i].bbox_min,
                    parts[i].bbox_max,
                    parts[j].bbox_min,
                    parts[j].bbox_max,
                    1e-6,
                ) {
                    continue;
                }
                let rep = crate::spatial::clearance(&meshes[i], &meshes[j]);
                if rep.intersecting {
                    overlaps.push(OverlapQa {
                        part_a: parts[i].name.clone(),
                        part_b: parts[j].name.clone(),
                        min_distance: rep.min_distance,
                        intersecting: rep.intersecting,
                        flush_contact: rep.flush_contact,
                    });
                }
            }
        }
    }

    let part_issues: usize = parts.iter().map(|p| p.issues.len()).sum();
    let total_issues = part_issues + overlaps.len();
    let ok = total_issues == 0;

    Ok(SceneQaReport {
        ok,
        ground_z,
        parts,
        overlaps,
        total_issues,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Vec3;
    use crate::primitives::make_box;

    #[test]
    fn qa_clean_grounded_stack_passes() {
        let mut scene = Scene::new();
        scene.add_box("base", 1.0, 1.0, 1.0, Vec3::new(0.0, 0.0, 0.5)).unwrap();
        scene.add_box("top", 0.5, 0.5, 1.0, Vec3::new(0.0, 0.0, 1.5)).unwrap();

        let report = run_qa(&scene, None, 0.0, true).unwrap();
        assert!(report.ok, "expected ok, got: {}", report.summary());
        assert_eq!(report.parts.len(), 2);
        assert!(!report.parts[0].floating);
        assert!(!report.parts[1].floating);
        assert!(report.overlaps.is_empty());
        assert_eq!(report.total_issues, 0);
        assert!(report.summary().starts_with("qa: OK (2 parts"));
    }

    #[test]
    fn qa_detects_floating_and_overlap() {
        let mut scene = Scene::new();
        // Grounded box at z = 0..1
        scene.add_box("a", 1.0, 1.0, 1.0, Vec3::new(0.0, 0.0, 0.5)).unwrap();
        // Overlapping box at z = 0..1, shifted 0.5 in X
        scene.add_box("b", 1.0, 1.0, 1.0, Vec3::new(0.5, 0.0, 0.5)).unwrap();
        // Floating box at z = 0.5..1.5, far away in X
        scene.add_box("floater", 1.0, 1.0, 1.0, Vec3::new(5.0, 0.0, 1.0)).unwrap();

        let report = run_qa(&scene, None, 0.0, true).unwrap();
        assert!(!report.ok);
        let floater = report.parts.iter().find(|p| p.name == "floater").unwrap();
        assert!(floater.floating);
        assert!(!floater.issues.is_empty());
        assert_eq!(report.overlaps.len(), 1);
        assert_eq!(report.overlaps[0].part_a, "a");
        assert_eq!(report.overlaps[0].part_b, "b");
        assert!(report.overlaps[0].intersecting);
    }

    #[test]
    fn qa_detects_flipped_normals_and_unknown_part() {
        let mut m = make_box(1.0, 1.0, 1.0, 1);
        m.translate(Vec3::new(0.0, 0.0, 0.5));
        m.flip_winding();

        let part = inspect_part("inverted", &m, 0.0);
        assert!(part.flipped_normals);
        assert!(!part.issues.is_empty());

        let scene = Scene::new();
        let err = run_qa(&scene, Some("missing"), 0.0, false).unwrap_err();
        assert!(err.contains("unknown part 'missing'"));
    }

    #[test]
    fn qa_json_roundtrip() {
        let mut scene = Scene::new();
        scene.add_box("box1", 1.0, 1.0, 1.0, Vec3::new(0.0, 0.0, 0.5)).unwrap();
        let report = run_qa(&scene, None, 0.0, true).unwrap();
        let json = report.to_json_string();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["ok"], serde_json::json!(true));
        assert!(parsed["parts"].is_array());
        assert!(parsed["overlaps"].is_array());
    }
}
