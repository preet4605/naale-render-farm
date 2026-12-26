use sculta_core::mesh::MaterialMod;
use sculta_core::{MeshInvariants, Scene};
use sculta_lang::{eval_script, Dialect};

#[test]
fn cloud_vol_and_material_mods() {
    let mut s = Scene::new();
    let script = r#"
cloud_vol(name="storm", at=(0, 0, 5), size=(20, 16, 4), density=0.8, scale=0.3, octaves=5, coverage=0.5, albedo=(0.9, 0.92, 0.96), seed=7)
cloud_vol(name="storm", min=(-5, -5, 1), max=(5, 5, 4), sphere=true, density=1.2)
mat_def("alpine", color=(0.5, 0.5, 0.5), sss_color=(0.9, 0.4, 0.2), atmo_rim=(0.4, 0.7, 1.0), atmo_strength=2.0, atmo_power=4.0, slope_top=(0.95, 0.97, 1.0), slope_side=(0.3, 0.28, 0.26), slope_range=(0.5, 0.8), height_range=(1.0, 5.0), slope_noise=(0.4, 0.2))
peak = sphere(2, segs=16, rings=12) | mat("alpine")
"#;
    let obs = eval_script(&mut s, Dialect::Pipe, script).expect("script should evaluate");
    assert!(obs.ok, "{}", obs.text);

    assert_eq!(s.env.clouds.len(), 1, "same-name cloud_vol should replace");
    let c = &s.env.clouds[0];
    assert_eq!(c.name, "storm");
    assert_eq!(c.min, [-5.0, -5.0, 1.0]);
    assert_eq!(c.max, [5.0, 5.0, 4.0]);
    assert!(c.is_sphere);
    assert!((c.density - 1.2).abs() < 1e-9);

    let mat = &s.get_part("peak").expect("peak part").materials[0];
    assert!((mat.sss_color[0] - 0.9).abs() < 1e-5);
    assert!((mat.sss_color[1] - 0.4).abs() < 1e-5);
    assert!((mat.sss_color[2] - 0.2).abs() < 1e-5);
    assert!(
        mat.surface_mods
            .iter()
            .any(|m| matches!(m, MaterialMod::AtmoRim { strength, power, .. } if (*strength - 2.0).abs() < 1e-5 && (*power - 4.0).abs() < 1e-5)),
        "expected AtmoRim mod, got {:?}",
        mat.surface_mods
    );
    assert!(
        mat.surface_mods
            .iter()
            .any(|m| matches!(m, MaterialMod::SlopeTriplanar { slope_start, slope_end, height_start, height_end, .. } if (*slope_start - 0.5).abs() < 1e-5 && (*slope_end - 0.8).abs() < 1e-5 && (*height_start - 1.0).abs() < 1e-5 && (*height_end - 5.0).abs() < 1e-5)),
        "expected SlopeTriplanar mod, got {:?}",
        mat.surface_mods
    );
}

#[test]
fn displace_tex_and_weight_mask() {
    let mut s = Scene::new();
    let script = r#"
proc_tex(name="height.png", kind="fbm", scale=3, seed=5, size=64, color_a=(0.0, 0.0, 0.0), color_b=(1.0, 1.0, 1.0))
base = plane(w=4, h=4, subdiv=16) | weight_mask("top_mask", mode="axis", axis="x", min=-2.0, max=2.0) | displace_tex(tex="height.png", strength=0.6, mid=0.5, z_only=true, weight="top_mask")
"#;
    let _obs = eval_script(&mut s, Dialect::Pipe, script).expect("script should evaluate");

    let mesh = s.get_part("base").expect("base part");
    let inv = MeshInvariants::compute(mesh);
    assert!(inv.non_manifold_edges == 0 && inv.consistent_winding, "{inv:?}");
    let w = mesh.vertex_weight("top_mask").expect("top_mask weight channel");
    assert_eq!(w.len(), mesh.verts.len());
    let z_span = mesh.aabb().size().z;
    assert!(z_span > 1e-3, "expected heightmap displacement along Z, got span={z_span}");
}

#[test]
fn rich_building_instanced_city_road_and_scatter_mesh() {
    let mut s = Scene::new();
    let script = r#"
building(name="tower", width=10, depth=10, floors=4, floor_height=3, cols=4, seed=3, rich=true, roof="gable", balconies=true, rooftop_props=true, lit_ratio=0.5, storefront=true)
city(name="metro", blocks_x=10, blocks_y=10, street=14, seed=9, detailed=true, instanced=true, archetypes=4)
road(name="main_st", path=[(0, 0, 0), (20, 0, 0), (35, 10, 0)], width=8, sidewalk=2)
prop = box(0.4, 0.4, 0.8)
n_b = inst_group(prefix="prop", name="bollard", at=[(0, 0, 0), (5, 0, 0), (10, 0, 0)], rot=(0, 0, 45), scale=1.2, group="street_props")
globe = sphere(2, segs=24, rings=16)
n_sc = scatter_mesh(on="globe", part="prop", name="gprop", density=1.5, count=50, normal_align=1.0, tilt=4.0, seed=11)
"#;
    let _obs = eval_script(&mut s, Dialect::Pipe, script).expect("script should evaluate");

    assert!(s.get_part("tower_window_lit").is_ok(), "rich building should have lit windows");
    assert!(s.get_part("main_st_asphalt").is_ok(), "road should create asphalt");
    assert!(s.get_part("main_st_sidewalk").is_ok(), "road should create sidewalk");

    let n_b = s.get_scalar("n_b").unwrap_or(0.0);
    assert_eq!(n_b, 3.0, "inst_group should place 3 bollards");

    let n_sc = s.get_scalar("n_sc").unwrap_or(0.0);
    assert!(n_sc > 0.0, "scatter_mesh should place at least 1 instance on sphere");

    assert!(
        s.total_instance_count() >= 100 + 3 + (n_sc as usize),
        "expected instanced city (100 buildings * buckets) + bollards + scattered props, got {}",
        s.total_instance_count()
    );
}

#[test]
fn voxel_remesh_fuses_overlapping_meshes() {
    let mut s = Scene::new();
    let script = r#"
a = box(1, 1, 1, at=(-0.25, 0, 0))
b = box(1, 1, 1, at=(0.25, 0, 0))
fused = voxel_remesh(parts=[a, b], voxel=0.1, smooth=1)
"#;
    let obs = eval_script(&mut s, Dialect::Pipe, script).expect("script should evaluate");
    assert!(obs.ok, "{}", obs.text);

    let m = s.get_part("fused").expect("fused part");
    let inv = MeshInvariants::compute(m);
    assert!(
        inv.watertight && inv.non_manifold_edges == 0 && inv.boundary_edges == 0,
        "expected watertight manifold fused mesh, got {inv:?}"
    );
}
