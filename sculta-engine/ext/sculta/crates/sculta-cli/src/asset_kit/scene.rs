//! Compile a small reusable plaza kit into the fork's own scene language.

use super::{collision, profiles, spec::{Spec, Surface}, surface};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fmt::Write;

const LIGHTS: &str = r#"camera(eye=(4.2,-8.3,3.9), target=(0,0,1.55), fov=30, near=0.1, far=50)
sun(name="daylight", dir=(0.7,0.45,-1), color=(1,0.99,0.97), intensity=2.5)
spot(name="key", at=(-4,-5,5.8), target=(0,0,1.7), angle=38, inner=28, color=(1,0.97,0.93), intensity=65)
spot(name="fill", at=(3.5,2.7,4.8), target=(0,0,1.55), angle=42, inner=30, color=(0.92,0.96,1), intensity=40)
post(exposure=1, tonemap="agx", bloom=0, vignette=0, grain=0, ao=0)
"#;

const STONE: &str = r#"mat("stone", color=(0.72,0.70,0.66), metallic=0, roughness=0.84)"#;
const TRIM: &str = r#"mat("dressed_stone", color=(0.55,0.52,0.47), metallic=0, roughness=0.68)"#;
const BRONZE: &str = r#"mat("cast_bronze", color=(0.61,0.37,0.21), metallic=0.76, roughness=0.38)"#;
const PLAZA: &str = r#"mat("plaza", color=(0.46,0.47,0.48), metallic=0, roughness=0.90)"#;
const WALK: &str = r#"mat("approach_stone", color=(0.56,0.53,0.47), metallic=0, roughness=0.87)"#;
// Authored in local XZ coordinates with the mount at the lower center. Resizing changes
// its parent socket, not this template, its UV projection or material.
const CREST: &[(f64, f64)] = &[
    (-0.19, 0.04), (-0.10, 0.0), (0.10, 0.0), (0.19, 0.04),
    (0.16, 0.17), (0.0, 0.23), (-0.16, 0.17),
];
const MARK: &[(f64, f64)] = &[(-0.046, 0.10), (0.0, 0.05), (0.046, 0.10), (0.0, 0.15)];

pub(super) struct AuthoredScene {
    pub(super) parts: BTreeMap<&'static str, String>,
    pub(super) attachments: Value,
    bakes: &'static str,
}

impl AuthoredScene {
    pub(super) fn program(&self) -> String {
        let mut s = String::from("# Sculta asset kit v1: metres, local Z up; native kit source.\nunits(\"m\")\n\n");
        s.push_str(self.bakes);
        for source in self.parts.values() {
            s.push_str(source);
        }
        s.push('\n');
        s.push_str(LIGHTS);
        s
    }
}

fn profile_dsl(profile: &[(f64, f64)]) -> String {
    let mut out = String::from("[");
    for (i, (x, z)) in profile.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write!(out, "({x},{z})").expect("writes to String cannot fail");
    }
    out.push(']');
    out
}

fn solid(
    label: &str,
    profile: &[(f64, f64)],
    depth: f64,
    at: [f64; 3],
    material: &str,
) -> String {
    let rad = depth / 2.0;
    let [x, y, z] = at;
    // Use the native pretriangulating route (explicit empty hole list) and rotate
    // the profile from XY to XZ. Named parts remain editable in Sculta and in GLB.
    format!("{label} = extrude2d({}, {}, {rad}, holes=[]) | rot(90,0,0) | move({x},{y},{z}) | uv_project(mode=\"box\",scale=1) | {material}\n", profile_dsl(profile), -rad)
}

fn masonry_box(label: &str, size: [f64; 3], base: [f64; 3], material: &str) -> String {
    let [w, d, h] = size;
    let [x, y, z0] = base;
    format!("{label} = box({w},{d},{h},z0={z0}) | move({x},{y},0) | uv_project(mode=\"box\",scale=1) | {material}\n")
}

pub(super) fn compile(spec: Spec, arc: &[(f64, f64)]) -> Result<AuthoredScene, String> {
    let g = spec.gate;
    let (wall_mat, trim_mat, road_mat, bakes) = match spec.surface {
        Surface::Plain => (STONE, TRIM, WALK, ""),
        Surface::Masonry => (surface::MASONRY_STONE, surface::MASONRY_TRIM, surface::MASONRY_APPROACH, surface::MASONRY_BAKES),
    };
    let mut parts = BTreeMap::new();
    parts.insert("gate_wall", solid("gate_wall", &profiles::wall(&g, arc), g.depth, [0.0; 3], wall_mat));
    let face = -g.depth / 2.0;
    let trim_y = face - 0.058;
    parts.insert("arch_reveal", solid("arch_reveal", &profiles::arch_trim(&g, arc), 0.12, [0.0, trim_y, 0.0], trim_mat));
    let jamb_x = (g.opening_width + g.trim_width) / 2.0;
    for (id, sign) in [("jamb_left", -1.0), ("jamb_right", 1.0)] {
        parts.insert(id, masonry_box(id, [g.trim_width, 0.12, g.spring], [jamb_x * sign, trim_y, 0.0], trim_mat));
    }
    // The crest sits wholly above the sampled opening even at the legal offset limits.
    let crest_x = spec.crest_shift;
    let crown_slice = collision::clearance(arc, crest_x).ok_or("crest has no stable attachment")?;
    let crest_z = crown_slice + g.trim_width * 0.5 + 0.12;
    // The mount embeds 5 mm into the wall instead of floating beyond the reveal.
    let crest_y = face - 0.075;
    let crest = solid("crest", CREST, 0.16, [crest_x, crest_y, crest_z], BRONZE);
    let relief = solid("crest_inlay", MARK, 0.018, [crest_x, crest_y - 0.082, crest_z], STONE);
    parts.insert("crest", crest + &relief);
    // Cut the approach insert out of the plaza, rather than placing two coplanar tops.
    // Both finished surfaces are at z=0, so the gate and its neighbors are seated.
    let road_start = -4.48;
    let road_end = g.depth / 2.0 + 0.62;
    let road_half_width = 0.64;
    let plaza_half_width = (g.wall_width + 7.2) / 2.0;
    let perimeter = [(-plaza_half_width, -5.0), (plaza_half_width, -5.0), (plaza_half_width, 5.0), (-plaza_half_width, 5.0)];
    let slot = [(-road_half_width, road_start), (-road_half_width, road_end), (road_half_width, road_end), (road_half_width, road_start)];
    parts.insert("plaza_floor", format!(
        "plaza_floor = extrude2d({},-0.22,0,holes=[{}]) | uv_project(mode=\"box\",scale=1) | {PLAZA}\n",
        profile_dsl(&perimeter), profile_dsl(&slot)
    ));
    parts.insert("approach", masonry_box("approach", [2.0 * road_half_width, road_end - road_start, 0.22], [0.0, (road_start + road_end) / 2.0, -0.22], road_mat));
    for (name, sign) in [("neighbor_left", -1.0), ("neighbor_right", 1.0)] {
        let neighbor_x = sign * (g.wall_width / 2.0 + 0.69);
        let wall = masonry_box(name, [1.30, 0.48, 1.99], [neighbor_x, 0.42, 0.0], wall_mat);
        let cap_name = if sign < 0.0 { "neighbor_cap_left" } else { "neighbor_cap_right" };
        let cap = masonry_box(cap_name, [1.34, 0.54, 0.105], [neighbor_x, 0.42, 1.99], trim_mat);
        parts.insert(name, wall + &cap);
    }
    parts.insert("cap", masonry_box("cap", [g.wall_width, g.depth + 0.14, 0.135], [0.0, 0.0, g.wall_height], trim_mat));

    let crest_design = json!({
        "crest_profile_xz_m": CREST, "crest_inlay_profile_xz_m": MARK,
        "body_depth_m": 0.16, "inlay_depth_m": 0.018, "material": "cast_bronze",
        "uv_mode": "box", "uv_scale": 1
    });
    Ok(AuthoredScene { parts, bakes, attachments: json!({
        "part": "crest", "socket": "gate.arch.crown", "coordinates": "x-right y-forward z-up",
        "position_m": [crest_x, crest_y, crest_z], "local_design": crest_design
    }) })
}
