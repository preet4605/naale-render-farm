//! sculta-lang: Parsers and transactional evaluators for Sculta's modeling languages.
//!
//! - `pipeline` (`Sculta-Pipe`, default): Declarative pipe notation
//!   (`name = prim(...) | op(...)`) with named keyword arguments and semantic selectors.
//! - `compact` (`Sculta-DSL`): Positional line-oriented notation
//!   (`new f box 4 2 .4` / `sub f cyl .5 1 @ ...`).

mod bare_expr;
pub mod include;
pub mod compact;
mod pipe_expr;
pub mod pipeline;

use sculta_core::{Observation, Scene, SceneError};
use std::fmt;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;

/// Typed error returned by `eval_script_typed`, eliminating string-sniffing at CLI/server boundaries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LangError {
    InvariantViolation {
        context: String,
        part: String,
        reason: String,
    },
    Message(String),
}

impl LangError {
    pub fn from_scene(context: impl Into<String>, err: SceneError) -> Self {
        let context = context.into();
        match err {
            SceneError::InvariantViolation { part, reason } => Self::InvariantViolation {
                context,
                part,
                reason,
            },
            other => Self::Message(format!("{context}: {other}")),
        }
    }

    pub fn is_invariant_violation(&self) -> bool {
        matches!(self, Self::InvariantViolation { .. })
    }
}

impl fmt::Display for LangError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvariantViolation {
                context,
                part,
                reason,
            } => write!(
                f,
                "{context}: invariant violation on '{part}': {reason} (auto-rolled back)"
            ),
            Self::Message(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for LangError {}

impl From<String> for LangError {
    fn from(s: String) -> Self {
        Self::Message(s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    Pipe,
    Compact,
}

impl Dialect {
    pub fn parse_name(s: &str) -> Result<Self, String> {
        match s.to_lowercase().as_str() {
            "pipe" | "sculta-pipe" | "a" | "default" => Ok(Self::Pipe),
            "compact" | "dsl" | "sculta-dsl" | "b" => Ok(Self::Compact),
            _ => Err(format!("unknown dialect '{s}' (use 'pipe' or 'compact')")),
        }
    }
}

/// Evaluate a script in the chosen dialect against a Scene, returning a compact Observation.
/// On any error, the Scene is automatically rolled back to its pre-eval state (transactional!).
pub fn eval_script(scene: &mut Scene, dialect: Dialect, src: &str) -> Result<Observation, String> {
    eval_script_typed(scene, dialect, src).map_err(|e| e.to_string())
}

/// Typed variant of [`eval_script`] returning [`LangError`] so callers can distinguish
/// strict invariant violations without substring sniffing.
pub fn eval_script_typed(
    scene: &mut Scene,
    dialect: Dialect,
    src: &str,
) -> Result<Observation, LangError> {
    eval_script_with_unit_typed(scene, dialect, src, None)
}

/// Apply an optional starting unit inside the same undo/rollback boundary as the script.
pub fn eval_script_with_unit(
    scene: &mut Scene,
    dialect: Dialect,
    src: &str,
    unit: Option<sculta_core::Unit>,
) -> Result<Observation, String> {
    eval_script_with_unit_typed(scene, dialect, src, unit).map_err(|e| e.to_string())
}

/// Typed variant of [`eval_script_with_unit`] using `Scene::with_transaction`.
pub fn eval_script_with_unit_typed(
    scene: &mut Scene,
    dialect: Dialect,
    src: &str,
    unit: Option<sculta_core::Unit>,
) -> Result<Observation, LangError> {
    // Ignore a single UTF-8 BOM at the start of either dialect.
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    #[cfg(not(target_arch = "wasm32"))]
    let t0 = Instant::now();
    let prev = scene.invariants_map();
    scene.with_transaction(|sc| {
        if let Some(unit) = unit {
            sc.unit = unit;
        }
        sc.require_unperturbed_session()
            .map_err(|e| LangError::from_scene("eval", e))?;
        sc.take_notes();
        sc.take_warnings();
        let (_, events) = sculta_core::boolean::with_tool_nudge_report(|| match dialect {
            Dialect::Pipe => pipeline::eval_pipe_inner(sc, src),
            Dialect::Compact => compact::eval_compact_inner(sc, src).map_err(|e| {
                if is_invariant_violation_err(&e) {
                    LangError::InvariantViolation {
                        context: String::new(),
                        part: String::new(),
                        reason: e,
                    }
                } else {
                    LangError::Message(e)
                }
            }),
        })?;
        sc.accept_boolean_nudges("eval: nested Boolean", "scene", &events)
            .map_err(|e| LangError::from_scene("eval", e))?;
        Ok::<(), LangError>(())
    })?;
    #[cfg(not(target_arch = "wasm32"))]
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    #[cfg(target_arch = "wasm32")]
    let ms = 0.0;
    let obs = scene.observe(ms, Some(&prev));
    scene.take_notes();
    scene.take_warnings();
    Ok(obs)
}

/// Returns true when an `eval_script` error string originated from a strict manifold/invariant
/// violation (`SceneError::InvariantViolation`), so CLIs can exit with the documented code `3`.
pub fn is_invariant_violation_err(err: &str) -> bool {
    err.contains("invariant violation on '")
}

/// Formal GBNF grammar for zero-syntax-error constrained decoding (llama.cpp / XGrammar / vLLM).
pub const SPEC_PIPE_GBNF: &str = include_str!("../../../grammar/sculta_pipe.gbnf");

/// Concise reference for Sculta-Pipe (~485 o200k tokens).
/// Keeps core MCP tool schemas strictly under 800 tokens; advanced topics load on demand via `spec_topic`.
pub const SPEC_PIPE: &str = r#"Sculta-Pipe (Z-up, watertight, default m; scalars persist):
# starts a comment. // is floor division.
name = expr | op (multi-line |; _tmp local; del("name"); def f(a=1)=expr; [e for i in range(n)], [e for i in xs], [e for (x,z) in pairs] (a mesh list pipes as its union; [..]+[..]; add/cut/union([..])); len(list or string), sum(numbers); math +-*/ // % sqrt sin cos tan asin acos atan atan2 abs pi; + joins strings and numbers ("tile_"+i); last exports; pass --scene (CLI) or scene=true (MCP) to export/render ALL parts).
Prims (at=(x,y,z)|[...], z0=Z, rot=(rx,ry,rz)):
box(sx,sy,sz) cyl(r,h,segs=32,axis=z) [6:k*60deg] cone(r0,r1,h,segs=32) sphere(r,segs=32,rings=) icosphere(r,subdiv=1) torus(R,r,segs=32,rings=) pipe(ro,ri,h)
revolve([(r,z),...],segs=32) extrude2d([(x,y),...],z0,z1,holes=) loft([(z,[(x,y),...]),...],t=0) sheet([[(x,y,z),...],...],t=0.02,closed=false) gear(z,m=,h=,bore=)
arc_tube(center=,rx=,rz=,start=-90,end=90,r=) tube([(x,y,z),...],r=) thread(r0,r1,pitch,turns) text3d("T",height=,depth=)
Ops (| or op(m,...); add/cut take at=):
add(b,at=) cut(b,at=) intersect(b) mirror(x|y|z) array(n,step) radial(n,r=,axis=z) shell(t,open_top=true) subsurf(levels=1,crease=false)
bevel(edges,w,segs=1) [vertical|top_rim|bottom_rim|outer_rim|sharp|seam|between(a,b)|all] extrude(faces,d) inset(faces,amt,depth=0) [top|bottom|sides|all]
move(x,y,z) rot(rx,ry,rz) scale(sx,sy,sz) align(x|y|z,min|center|max,val) on(base) align_z0(z)
mat(name,color=(r,g,b[,a]),metallic=0,roughness=0.5,alpha=1,emissive=(r,g,b),transmission=0,double_sided=false,clearcoat=0,clearcoat_roughness=0,sheen=(r,g,b),sheen_roughness=0.5,translucency=0,sss=0,sss_color=,atmo_rim=,slope_top=,slope_side=,skin_pores=,anisotropy=0,absorption=(r,g,b),alpha_cutoff=,base_color_tex=,emissive_tex=,normal_tex=,normal_scale=1,orm_tex=,roughness_tex=,occlusion_strength=1,noise_scale=,noise_seed=,noise_octaves=,noise_repeat=,noise_color=,noise_roughness=,weathering=,weather_color=,weather_roughness=,weather_scale=,weather_seed=,weather_ground=,weather_height=,weather_upward=,weather_runoff=,weather_coverage=) color(r,g,b[,a]) smooth(angle=35) flat() group(path) inst(p,at=,rot=,group=) units("mm") [m|cm|mm|um|in|ft] clearance(a,b) section(part,z) features(part)
Topics (inspect): deform(solidify,deform,shrinkwrap,bridge,lattice,displace_tex,weight_mask) curves(bezier,nurbs,sweep) uv(unwrap,uv_project,tangents,decimate,vcolor,bake_ao,bake_curvature,edge_wear) remesh(remesh,voxel_remesh,sdf,skin_mesh,bisect,load) scene(include,mat_def,group,inst,inst_group,decal_anchor,light,camera,sky,post,key,quat_key,anim,anim_clip,constrain,bake_physics,pendulum,sim_cloth,sim_hair,hair_cards,hair_groom,scatter_strands,proc_tex,terrain,scatter,scatter_mesh,fog,cloud_vol,water,road,tree,humanoid,eye,garment,building,city,bone,skin,ik,foot_lock,shape,weight)"#;

/// Compact 1-line usage signature for progressive-topic ops, attached inline on errors to save an `inspect(topic=...)` turn.
pub fn op_usage_hint(name: &str) -> Option<&'static str> {
    match name {
        "solidify" => Some("solidify(t, offset=-1.0, open_top=false)"),
        "deform" => Some("deform(\"bend\"|\"twist\"|\"taper\", axis=x|y|z, angle=45, factor=0.5, subdivs=0) | deform(\"curve\", path=[(x,y,z),...], axis=x|y|z) | deform(\"lattice\", corners=[8 pts])"),
        "shrinkwrap" => Some("shrinkwrap(target, offset=0.0, max_dist=inf, keep_above=false, smooth_iters=0)"),
        "bridge" => Some("bridge(loop_a=[...], loop_b=[...], twist=0) — omit both loops to auto-detect exactly 2 boundary loops"),
        "lattice" => Some("lattice(dims=[nx,ny,nz], displacements=[(dx,dy,dz),...], min=, max=)"),
        "bezier" => Some("bezier([(x,y,z),...], segs=24)"),
        "nurbs" | "bspline" => Some("nurbs([(x,y,z),...], degree=3, segs=32, weights=)"),
        "sweep" => Some("sweep(profile2d, path3d, scale_end=1.0, twist=0.0, closed=false)"),
        "unwrap" | "uv" => Some("unwrap(angle=45, margin=0.01)"),
        "uv_project" => Some("uv_project(mode=\"box\"|\"planar\"|\"triplanar\"|\"cylindrical\"|\"spherical\", axis=z, scale=1.0, offset=(0,0), center=)"),
        "tangents" => Some("tangents(mode=\"mikk\"|\"radial\", origin=(x,y,z), axis=z)"),
        "decal_anchor" | "anchor" => Some("decal_anchor(name, size=(w,h[,d]), at=(x,y,z), normal=(0,0,1), up=(0,1,0), mode=)"),
        "vcolor" | "bake_color" => Some("vcolor(color=(r,g,b), low=, high=, axis=z, sun=(x,y,z), shadow=, ambient=0.35, steps=0, ao=0, faces=, multiply=false)"),
        "bake_ao" => Some("bake_ao(samples=32, max_dist=1.0, bias=1e-4, seed=0)"),
        "bake_curvature" => Some("bake_curvature() — maps [-1, 1] mean curvature to [0, 1] vertex color (0.5 flat)"),
        "edge_wear" => Some("edge_wear(gain=2.0, bias=0.0, samples=32, max_dist=1.0, ray_bias=1e-4, seed=0)"),
        "decimate" | "lod" => Some("decimate(ratio=0.5, faces=)"),
        "remesh" => Some("remesh(voxel_size=0.0)"),
        "bisect" => Some("bisect(normal=(0,0,1), offset=0.0, clear_inner=false)"),
        "metaball" => Some("metaball(points=[(x,y,z,r),...], voxel=0.03, smooth=0.1, at=, rot=, center=, z0=)"),
        "sdf" => Some("sdf(tree=(tag,...), voxel=0.05, min=(-1,-1,-1), max=(1,1,1), bounds=, sharp_deg=0, decimate=0, at=, rot=, center=, z0=)"),
        "skin_mesh" => Some("skin_mesh(nodes=[(x,y,z,r)|((x,y,z),r),...], edges=[(i,j),...], voxel=0.04, smooth=0.08, mirror_x=false, at=, rot=, center=, z0=)"),
        "hair_cards" => Some("hair_cards(curves=[[(x,y,z),...],...] | scalp=mesh, width=0.02, tip_scale=0.1, segments=6, twist_deg=0, normal_hint=(0,0,1), count=16, points=6, length=0.25, length_jitter=0.15, gravity_dir=(0,0,-1), gravity=0.5, curl=0, seed=1, strand_tex=false, push_radius=0, push_center=(0,0,0), at=, rot=, center=, z0=)"),
        "humanoid" => Some("humanoid(name=\"hero\", height=1.75, build=0, shoulder_ratio=1, hip_ratio=1, head_scale=1, voxel=0.022, eyes=true, iris_color=(0.22,0.44,0.62), skin_color=(0.76,0.56,0.44), hair_color=(0.14,0.09,0.06), lip_tint=0.45, hair=\"none\"|\"short\"|\"medium\"|\"long\"|\"swept\", hair_count=200, brows=true, lashes=true, skin_pores=0.22, auto_rig=true, face_shapes=true, at=(0,0,0))"),
        "hair_groom" => Some("hair_groom(name=\"hair_groom\", style=\"medium\", head_center=(0,0.006,1.595), head_radius=0.098, count=200, color=(0.14,0.09,0.06), seed=7)"),
        "eye" => Some("eye(name=\"eye\", radius=0.0125, iris_color=(0.22,0.44,0.62), pupil=0.34, seed=42, at=(0,0,0))"),
        "garment" => Some("garment(name=\"garment\", target=\"hero\", kind=\"tunic\"|\"armor\"|\"cloak\"|\"trousers\", offset=0.012, thickness=0.006, subdiv=24, color=, roughness=, metallic=, sheen=, double_sided=)"),
        "voxel_remesh" => Some("voxel_remesh(parts=[a,b], voxel=0.0, smooth=0, at=, rot=, center=, z0=)"),
        "displace_tex" => Some("displace_tex(tex=\"height.png\", strength=0.1, mid=0.5, spherical=false, z_only=false, weight=\"\")"),
        "weight_mask" => Some("weight_mask(name=\"mask\", mode=\"axis\"|\"slope\", axis=\"z\", min=0.0, max=1.0, invert=false)"),
        "scatter_strands" => Some("scatter_strands(scalp=mesh, count=16, points=6, length=0.25, length_jitter=0.15, gravity_dir=(0,0,-1), gravity=0.5, curl=0, seed=1)"),
        "mat" | "material" => Some("mat(name, color=(r,g,b[,a]), metallic=0, roughness=0.5, alpha=1, emissive=(r,g,b), emissive_strength=, transmission=0, ior=, double_sided=false, clearcoat=0, clearcoat_roughness=0, sheen=(r,g,b), sheen_roughness=0.5, translucency=0, sss=0, sss_color=(1,0.38,0.22), anisotropy=0, absorption=(r,g,b), alpha_cutoff=, base_color_tex=, emissive_tex=, normal_tex=, normal_scale=1, orm_tex=, roughness_tex=, occlusion_strength=1, noise_scale=, noise_seed=0, noise_octaves=3, noise_repeat=0, noise_color=0.35, noise_roughness=0, weathering=, weather_color=(0.30,0.35,0.20), weather_roughness=0.9, weather_scale=3, weather_seed=0, weather_ground=0, weather_height=0.35, weather_upward=1, weather_runoff=0.15, weather_coverage=0.65, atmo_rim=, atmo_strength=1.5, atmo_power=3, slope_top=, slope_side=, slope_top_rough=0.65, slope_side_rough=0.88, slope_range=(0.55,0.85), height_range=(0,0), slope_noise=(0.35,0.15), skin_pores=, pore_scale=140, skin_warmth=0.12, skin_oil=0.15, faces=, tag=)"),
        "mat_def" => Some("mat_def(name, color=, metallic=, roughness=, alpha=, ...) — register a named material preset reusable via mat(\"name\", ...) with optional overrides"),
        "include" => Some("include \"file.sculta\" — inline a relative .sculta file (requires allow_fs_import and allowed root)"),
        "plane" => Some("plane(w=1.0, h=1.0, subdiv=1, subdiv_x=, subdiv_y=, at=, rot=, center=, z0=)"),
        "snap" => Some("snap(part=\"a\", to=\"b\", dir=\"-z\"|(x,y,z))"),
        "mocap" => Some("mocap(path=\"walk.bvh\", map=\"auto\"|\"cmu\"|\"mixamo\"|\"smpl\"|\"raw\", yup=true, scale=\"auto\"|<num>)"),
        "load_scene" => Some("load_scene(\"path.glb\", yup=, frames=, rig=false, anim=) — rig=true / anim= imports glTF skins (bones + weights + optional clip) for skin()/key()/ik()"),
        "load_solid" => Some("load_solid(\"path.glb\", yup=)"),
        "load" | "import" => Some("load(\"path.glb|obj|stl\", yup=)"),
        "group" => Some("group(\"parent/child\") or group(\"parent/child\", [\"a\", \"b\"])"),
        "inst" | "instance" => Some("inst(proto, at=[(x,y,z),...], rot=[(rx,ry,rz),...], scale=, group=, name=)"),
        "light" | "point_light" => Some("light(at=(x,y,z), color=(r,g,b), intensity=20, range=, name=)"),
        "spot" | "spot_light" => Some("spot(at=(x,y,z), target=(x,y,z) | dir=(x,y,z), angle=30, inner=, color=, intensity=20, range=, name=)"),
        "sun" | "sun_light" => Some("sun(dir=(x,y,z), color=(r,g,b), intensity=3, name=)"),
        "camera" => Some("camera(eye=(x,y,z), target=(x,y,z), fov=40 | lens=mm, aspect=, near=0.1, far=)"),
        "camera_named" => Some("camera_named(name, eye=, target=, fov= | lens=<mm>, projection=\"perspective\"|\"fisheye_equisolid\", fstop=, focus=, shutter=, near=, far=)"),
        "sky" => Some("sky(elevation=35, azimuth=45, turbidity=2.5, strength=1)"),
        "post" => Some("post(exposure=1, tonemap=\"agx\", bloom=0, vignette=0, grain=0, ao=0, ao_radius=0.3)"),
        "toon" => Some("toon(bands=3, softness=0.06, shadow=(0.42,0.45,0.62), rim=0.3, spec=0.6)"),
        "outline" => Some("outline(width_px=2.0, depth_thresh=0.05, normal_thresh=0.35, id_edges=true, color=\"auto\"|(r,g,b), darken_albedo=0.25)"),
        "pixelate" => Some("pixelate(scale=4, dither=0.08)"),
        "palette" => Some("palette(colors=[(r,g,b), ...])"),
        "posterize" => Some("posterize(levels=6)"),
        "halftone" => Some("halftone(freq=6, cmyk=true)"),
        "kuwahara" => Some("kuwahara(radius=3)"),
        "lut" => Some("lut(path=\"grade.cube\")"),
        "tilt_shift" => Some("tilt_shift(band=0.15, blur_px=6, sat=1.15)"),
        "step_anim" => Some("step_anim(fps=12)"),
        "qa" => Some("qa(part=\"all\", ground=0.0, overlaps=true, json=false)"),
        "autorig" => Some("autorig(part=\"name\", template=\"humanoid\"|\"quadruped\", skinning=\"dqs\"|\"lbs\", method=\"geodesic\"|\"distance\", smooth=2, res=64)"),
        "key" => Some("key(node=\"name\", t=0, pos=(x,y,z), rot=(rx,ry,rz), scale=(sx,sy,sz), fov=45, focus_dist=5, fstop=2.8, roll=0, ease=\"linear\")  // pos= is an offset from the node's rest position; fov/focus_dist/fstop/roll animate camera properties"),
        "quat_key" => Some("quat_key(node=\"name\", t=0, q=(x,y,z,w) | rot=(rx,ry,rz), ease=\"linear\")"),
        "anim" => Some("anim(fps=24)"),
        "anim_clip" => Some("anim_clip(name=\"walk\", path=\"walk.json\", start=0, duration=0, loop_mode=\"once\"|\"loop\"|\"pingpong\", fade_in=0, fade_out=0, weight=1, blend=\"legacy\"|\"overlay\")"),
        "constrain" => Some("constrain(node=\"name\", track_to=\"target\") | constrain(node=\"name\", follow_path=[(x,y,z),...], t0=0, t1=5)"),
        "bake_physics" => Some("bake_physics(nodes=[\"a\",\"b\"], seconds=3, fps=24, ground=0, restitution=0.4, gravity=-9.81)"),
        "pendulum" => Some("pendulum(node=\"a\", pivot=(0,0,5), seconds=4, fps=24, swing=30)"),
        "sim_cloth" => Some("sim_cloth(part=\"cloth\", fps=24, seconds=2, wind=(0,0,0), drag=0.5, damping=0.02, bend=0.01, stretch=0, gravity=(0,0,-9.81), ground_z=0, pin_top=0.02, pin_indices=[], substeps=8, iterations=6, collide_rig=true, bone_radius=0.08)"),
        "sim_hair" => Some("sim_hair(part=\"hair\", fps=24, seconds=2, wind=(0,0,0), drag=0.5, damping=0.02, bend=0.01, stretch=0, gravity=(0,0,-9.81), ground_z=0, pin_top=0.02, pin_indices=[], substeps=8, iterations=6, collide_rig=true, bone_radius=0.08)"),
        "proc_tex" => Some("proc_tex(name=\"rock.png\", kind=\"fbm\", scale=4, seed=1, size=256, color_a=(0.2,0.2,0.2), color_b=(0.7,0.65,0.6), normal=\"\", normal_strength=2, orm=\"\", roughness_lo=0.4, roughness_hi=0.9)"),
        "terrain" => Some("terrain(name=\"hill\", w=64, h=64, cell=1, height=10, scale=0.08, seed=1, octaves=4, erode=0, base=1, at=(0,0,0), paint=true)"),
        "scatter" => Some("scatter(on=\"hill\", part=\"tree\", count=50, min_dist=3, seed=1, min_slope=0, max_slope=35, min_height=-1e9, max_height=1e9, group=\"\")"),
        "fog" => Some("fog(density=0.02, height_falloff=0.1, color=(0.7,0.8,0.9), start=0)"),
        "cloud_vol" => Some("cloud_vol(name=\"cloud\", min=(-10,-10,2), max=(10,10,6), at=, size=, sphere=false, density=0.6, scale=0.25, octaves=4, coverage=0.45, height_falloff=0.5, anisotropy=0.3, albedo=(0.95,0.96,0.98), emission=(0,0,0), step_size=0.5, max_steps=64, seed=1)"),
        "inst_group" => Some("inst_group(prefix, at=[(x,y,z),...], name=, rot=, scale=, group=)"),
        "road" => Some("road(name=\"road\", path=[(x,y,z),...], width=7, sidewalk=2, curb_height=0.14, thickness=0.15, z_offset=0)"),
        "scatter_mesh" => Some("scatter_mesh(on=\"mesh\", part=\"prop\", name=, density=1, count=200, min_dist=0, normal_align=1, tilt=5, scale_min=1, scale_max=1, z_offset=0, seed=1, group=, collision=false, plant=, clearance=, avoid=, keepout=, max_slope=, attempts=)"),
        "water" => Some("water(name=\"water\", level=0, size=200, at=(0,0), color=(0.05,0.25,0.35), opacity=0.8, roughness=0.05, amplitude=0, wavelength=2.2, steepness=0.35, time=0, subdiv=32, depth=0.5, seed=1, transmission=0.6)"),
        "plant" => Some("plant(name=\"plant\", species=\"olive\"|\"rubber\"|\"fern\"|\"grass\", height=, width=, seed=1, lod=\"auto\", at=(0,0,0), wind=0, vein_strength=1, bark_strength=1, transmission=)"),
        "tree" => Some("tree(name=\"tree\", height=4.5, trunk_radius=0.22, levels=3, branches=3, spread=34, taper=0.68, leaf_size=0.45, leaves=6, seed=1, at=(0,0,0), bark_color=(0.28,0.18,0.11), leaf_color=(0.22,0.48,0.18))"),
        "building" => Some("building(name=\"b1\", width=10, depth=10, floors=5, floor_height=3, cols=4, door=true, at=(0,0,0), seed=1, detailed=false, rich=false, roof=\"parapet\"|\"gable\"|\"stepped\", balconies=true, rooftop_props=true, lit_ratio=0.35, storefront=true)"),
        "city" => Some("city(name=\"c\", blocks_x=3, blocks_y=3, street=12, seed=1, at=(0,0,0), detailed=false, rich=false, instanced=false, archetypes=5, lit_ratio=0.35, balconies=true, rooftop_props=true)"),
        "bone" => Some("bone(name=\"spine\", at=(x,y,z), parent=\"\", to=(x,y,z))"),
        "skin" => Some("skin(part=\"name\", skinning=\"lbs\"|\"dqs\", method=\"distance\"|\"geodesic\"|\"imported\", max_influences=4, smooth=0, res=64, bones=[])"),
        "ik" => Some("ik(chain=[\"upper\",\"lower\",\"hand\"], target=(x,y,z), pole=(x,y,z), limits=[\"none\",[\"cone\",45],[\"hinge\",(1,0,0),0,130]], t=0, ease=\"linear\")"),
        "foot_lock" => Some("foot_lock(chain=[\"thigh\",\"shin\",\"foot\"], t_start=0, t_end=1, pin=(x,y,z), blend_frames=3, pole=(x,y,z), limits=[], space=\"legacy\"|\"world_pose\"|\"world_steps\"|\"world_prop\", prop=\"rigid_mesh\", prop_rot=(rx,ry,rz), initial_rot=(rx,ry,rz), steps=[[lift_frame,land_frame,point,rotation,clearance,pitch_deg]])"),
        "pose_shape" => Some("pose_shape(part=\"sleeve\",shape=\"flex\",bone=\"elbow\",pose=(-115,0,0),inner_deg=3,outer_deg=100,strength=1)"),
        "shape" => Some("shape(part=\"body\", name=\"smile\", kind=\"offset\"|\"scale\"|\"twist\"|\"taper\", amount=1.0, vec=(x,y,z))"),
        "weight" => Some("weight(part=\"body\", shape=\"smile\", t=0, value=1.0)"),
        _ => None,
    }
}

/// Progressive on-demand domain specs (loaded only when requested).
pub fn spec_topic(topic: &str) -> Result<&'static str, String> {
    match topic.trim().to_lowercase().as_str() {
        "deform" => Ok(
            "Sculta-Pipe // Deform & Solidify:\n\
             - `solidify(t, offset=-1.0, open_top=false)` — true vertex-normal offset shell (safe on concave/curved shapes)\n\
             - `deform(\"bend\"|\"twist\"|\"taper\", axis=x|y|z, angle=45, factor=0.5, subdivs=0)` — auto-subdivides & deforms\n\
             - `deform(\"curve\", path=[(x,y,z),...], axis=x|y|z)` — parallel-transport curve warp (accepts `bezier()`/`nurbs()`)\n\
             - `deform(\"lattice\", corners=[8 Vec3 points in (x,y,z) bit order: 000,100,010,110,001,101,011,111])` — trilinear 3D FFD cage\n\
             - `shrinkwrap(target, offset=0.0, max_dist=inf, keep_above=false, smooth_iters=0)` — project vertices onto `target` mesh surface\n\
             - `bridge(loop_a=[...], loop_b=[...], twist=0)` — bridge two boundary edge loops (omit both to auto-detect exactly 2 loops)\n\
             - `lattice(dims=[nx,ny,nz], displacements=[(dx,dy,dz),...], min=, max=)` — grid-based 3D FFD lattice deform\n\
             - `displace_tex(tex=\"height.png\", strength=0.1, mid=0.5, spherical=false, z_only=false, weight=\"\")` — displace vertices along normals from a height texture\n\
             - `weight_mask(name=\"mask\", mode=\"axis\"|\"slope\", axis=\"z\", min=0.0, max=1.0, invert=false)` — compute per-vertex weight mask for `displace_tex`"
        ),
        "curves" => Ok(
            "Sculta-Pipe // Curves & Sketch Holes:\n\
             - `bezier([(x,y,z),...], segs=24)` -> returns 3D path list for `tube()`, `sweep()`, `deform(\"curve\")`\n\
             - `nurbs([(x,y,z),...], degree=3, segs=32, weights=)` -> clamped Cox-de Boor NURBS 3D path\n\
             - `extrude2d(outer, z0, z1, holes=[[(x,y),...], ...])` -> watertight extrusion with inner holes (no booleans)\n\
             - `sweep(profile2d, path3d, scale_end=1.0, twist=0.0, closed=false)` -> tapered/twisted 3D rail sweep"
        ),
        "uv" | "normals" => Ok(
            "Sculta-Pipe // Smooth Normals, Tangents & LSCM UVs:\n\
             - `smooth(angle=35, weighted=true)` / `flat()` — auto-smooth & area/angle-weighted normals in GLB\n\
             - Bare `smooth(50)` or bare `flat()` (no part) changes the default for every part that never calls `smooth()`/`flat()`\n\
             - `unwrap(angle=45, margin=0.01)` — pure-Rust LSCM conformal UV unwrap + MaxRects atlas pack into [0,1]^2 (auto-emits MikkTSpace glTF `TANGENT`)\n\
             - `uv_project(mode=\"box\"|\"planar\"|\"triplanar\"|\"cylindrical\"|\"spherical\", axis=z, scale=1.0, offset=(0,0), center=)` — analytic UV projection\n\
             - `tangents(mode=\"mikk\"|\"radial\", origin=, axis=)` — emit glTF `TANGENT` (`VEC4`); `\"radial\"` infers revolution axis for spun-metal anisotropy\n\
             - `vcolor(color=, low=, high=, axis=z, sun=, shadow=, ambient=0.35, steps=0, ao=0, faces=, multiply=false)` — bake per-corner vertex colors (gradients, directional/toon ramps, base/underside AO) exported as glTF 2.0 `COLOR_0`\n\
             - `bake_ao(samples=32, max_dist=1.0, bias=1e-4, seed=0)` — ray-traced ambient occlusion baked to vertex colors\n\
             - `bake_curvature()` — maps [-1, 1] mean curvature to [0, 1] vertex color (0.5 flat)\n\
             - `edge_wear(gain=2.0, bias=0.0, samples=32, max_dist=1.0, ray_bias=1e-4, seed=0)` — procedural curvature+AO edge-wear mask baked to vertex colors\n\
             - `decimate(ratio=0.5, faces=)` — Link-Condition QEM LOD reduction keeping WT=ok NM=0"
        ),
        "remesh" => Ok(
            "Sculta-Pipe // Remesh, Bisect & Import:\n\
             - `remesh(voxel_size=0.0)` — Surface Nets voxel remesh (0 = auto diag/28; heals dirty/multi-shell meshes to watertight)\n\
             - `voxel_remesh(parts=[a,b], voxel=0.0, smooth=0, at=, rot=, center=, z0=)` — boolean/merge parts via voxel SDF remesh\n\
             - `sdf(tree=(tag,...), voxel=0.05, min=(-1,-1,-1), max=(1,1,1), bounds=, sharp_deg=0, decimate=0, at=, rot=, center=, z0=)` — CSG/smooth-union SDF tree to watertight mesh\n\
             - `skin_mesh(nodes=[(x,y,z,r)|((x,y,z),r),...], edges=[(i,j),...], voxel=0.04, smooth=0.08, mirror_x=false, at=, rot=, center=, z0=)` — skeletal metaball tube skin from nodes/edges\n\
             - `bisect(normal=(0,0,1), offset=0.0, clear_inner=false)` — plane cut with a planar cap unless an existing opening survives\n\
             - `load(\"path.glb|obj|stl\")` — import external 3D asset (or uploaded key in sculta-server)\n\
             - `features(part)` — compile & cache compact CAD facts (planes, bores/bosses, symmetry, wall thickness)"
        ),
        "scene" => Ok(
            "Sculta-Pipe // Multi-Object Scene Graph, Hierarchy & Instancing:\n\
             - `include \"file.sculta\"` — inline a relative `.sculta` file (requires `allow_fs_import` and allowed root).\n\
             - `mat_def(name, color=, metallic=, roughness=, alpha=, ...)` — register a named material preset reusable via `mat(\"name\", ...)` with optional overrides.\n\
             - `mat(name, ..., sss_color=(1,0.38,0.22), atmo_rim=, atmo_strength=1.5, atmo_power=3, slope_top=, slope_side=, slope_top_rough=0.65, slope_side_rough=0.88, slope_range=(0.55,0.85), height_range=(0,0), slope_noise=(0.35,0.15), skin_pores=, pore_scale=140, skin_warmth=0.12, skin_oil=0.15)` — PBR material with SSS tint, atmospheric rim, slope/height triplanar blend, and procedural skin pores. For UV-free world-space grain add noise_scale, noise_seed, noise_octaves, noise_repeat, noise_color and noise_roughness. For linear grayscale UV roughness set roughness_tex (preserves packed AO/metallic). Weathering adds optional world-space dielectric deposits: weathering, weather_color, weather_roughness, weather_scale, weather_seed, weather_ground, weather_height, weather_upward, weather_runoff, weather_coverage.\n\
             - `part = expr | group(\"pavilion/drum\")` or `group(\"pavilion/drum\", [\"a\", \"b\"])` — build nested glTF parents. Both forms accept pivot=\"origin\" (default), \"base\", \"center\" or (x,y,z) in world units. Bounds include all descendants.\n\
             - `inst(proto, at=[(x,y,z),...], rot=[(rx,ry,rz),...], scale=..., group=\"pavilion/grille\", name=\"bar\")` — spawn lightweight instances sharing 1 `Arc<PolyMesh>` prototype (O(1) RAM, 1-line observe summary, shared glTF mesh).\n\
             - `inst_group(prefix, at=[(x,y,z),...], name=, rot=, scale=, group=)` — instance an entire named part/group prefix across transforms.\n\
             - `light(at=(x,y,z), color=(r,g,b), intensity=20)`, `spot(at=, target=, angle=30)`, `sun(dir=(x,y,z), intensity=3)` — scene lights on their own line (glTF `KHR_lights_punctual`; candela for point/spot, lux for sun). A repeated `name=` replaces that light.\n\
             - `camera(eye=(x,y,z), target=(x,y,z), fov=40)` or `lens=50` (mm, full frame) — one perspective camera node in the scene `.glb`.\n\
             - `sky(elevation=35, azimuth=45, turbidity=2.5, strength=1)` — procedural sky settings, stored in `asset.extras.sculta_sky`. Lights, camera and sky are exported with `scene: true` / `--scene` `.glb` only.\n\
             - `post(exposure=1, tonemap=\"agx\"|\"aces\"|\"reinhard\"|\"none\", bloom=0, vignette=0, grain=0, ao=0, ao_radius=0.3)` — post-processing settings (merges supplied keys onto current/default settings).\n\
             - `key(node=\"name\", t=SECONDS, pos=(x,y,z), rot=(rx,ry,rz), scale=(sx,sy,sz), fov=45, focus_dist=5, fstop=2.8, roll=0, ease=\"linear\")` — add/replace a keyframe on a part, instance, bone, light, or \"camera\" (`pos=` is an offset from rest; Euler XYZ degrees for `rot=`; `fov`/`focus_dist`/`fstop`/`roll` animate camera properties; ease: linear, constant, step, quad_in/out/in_out, cubic_in/out/in_out, quart_in/out/in_out, back_out, bounce_out).\n\
             - `quat_key(node=\"name\", t=SECONDS, q=(x,y,z,w) | rot=(rx,ry,rz), ease=\"linear\")` — eased quaternion rotation keyframe.\n\
             - `anim(fps=24)` — set animation sampling rate (1..=120 fps) for glTF animation export.\n\
             - `anim_clip(name=\"walk\", path=\"walk.json\", start=0, duration=0, loop_mode=\"once\"|\"loop\"|\"pingpong\", fade_in=0, fade_out=0, weight=1, blend=\"legacy\"|\"overlay\")` — layer a looped/crossfaded JSON clip onto `scene.anim`. Opt-in overlay is a native named-bone rotation-only Once cue, using positive non-overlapping smoothstep fade envelopes and base-relative absolute local SLERP. GLB composed export unsupported; retain native authored source.\n\
             - `constrain(node=\"name\", track_to=\"target\")` or `constrain(node=\"name\", follow_path=[(x,y,z),...], t0=0, t1=5)` — aim a node at a target or move it along an arc-length polyline.\n\
             - `bake_physics(nodes=[\"a\",\"b\"], seconds=3, fps=24, ground=0, restitution=0.4, gravity=-9.81)` — simulate named parts as colliding spheres and bake `Pos` displacement keyframes.\n\
             - `pendulum(node=\"a\", pivot=(0,0,5), seconds=4, fps=24, swing=30)` — simulate a part hanging from `pivot` on a Y-axis hinge and bake `Pos` + `Rot` keyframes.\n\
             - `sim_cloth(part=\"cloth\", fps=24, seconds=2, wind=(0,0,0), drag=0.5, damping=0.02, bend=0.01, stretch=0, gravity=(0,0,-9.81), ground_z=0, pin_top=0.02, pin_indices=[], substeps=8, iterations=6, collide_rig=true, bone_radius=0.08)` — XPBD cloth simulation baked into `scene.vertex_cache`; returns cached frame count.\n\
             - `sim_hair(part=\"hair\", ...)` — XPBD hair-card simulation using `sim_cloth` (auto-pins root vertices where `uv.y <= 1e-4` when `pin_indices` is empty); returns cached frame count.\n\
             - `hair_cards(curves=[[(x,y,z),...],...] | scalp=mesh, width=0.02, tip_scale=0.1, segments=6, twist_deg=0, normal_hint=(0,0,1), count=16, points=6, length=0.25, length_jitter=0.15, gravity_dir=(0,0,-1), gravity=0.5, curl=0, seed=1, strand_tex=false, push_radius=0, push_center=(0,0,0), at=, rot=, center=, z0=)` — ribbon hair cards from guide curves or scattered scalp strands.\n\
             - `scatter_strands(scalp=mesh, count=16, points=6, length=0.25, length_jitter=0.15, gravity_dir=(0,0,-1), gravity=0.5, curl=0, seed=1)` — generate guide hair strand polylines across a scalp mesh.\n\
             - `proc_tex(name=\"rock.png\", kind=\"fbm\", scale=4, seed=1, size=256, color_a=(0.2,0.2,0.2), color_b=(0.7,0.65,0.6), normal=\"\", normal_strength=2, orm=\"\", roughness_lo=0.4, roughness_hi=0.9)` — bake deterministic procedural PNG texture assets (`noise|fbm|voronoi|checker|brick|wave|gradient`) usable in `mat(...)`.\n\
             - `terrain(name=\"hill\", w=64, h=64, cell=1, height=10, scale=0.08, seed=1, octaves=4, erode=0, base=1, at=(0,0,0), paint=true)` — generate a closed watertight heightfield terrain solid with grass/rock/snow splat face colours (or a default \"terrain\" material when `paint=false`).\n\
             - `scatter(on=\"hill\", part=\"tree\", count=50, min_dist=3, seed=1, min_slope=0, max_slope=35, min_height=-1e9, max_height=1e9, group=\"\")` — Poisson-disk scatter instances (`{part}_0`, ...) of an existing part onto a terrain surface.\n\
             - `scatter_mesh(on=\"mesh\", part=\"prop\", name=, density=1, count=200, min_dist=0, normal_align=1, tilt=5, scale_min=1, scale_max=1, z_offset=0, seed=1, group=, collision=false, plant=, clearance=, avoid=, keepout=, max_slope=, attempts=)` — scatter instances of `part` across an arbitrary mesh surface.\n\
             - `fog(density=0.02, height_falloff=0.1, color=(0.7,0.8,0.9), start=0)` — exponential height fog (`density=0` clears fog; stored in `asset.extras.sculta_fog`).\n\
             - `cloud_vol(name=\"cloud\", min=(-10,-10,2), max=(10,10,6), at=, size=, sphere=false, density=0.6, scale=0.25, octaves=4, coverage=0.45, height_falloff=0.5, anisotropy=0.3, albedo=(0.95,0.96,0.98), emission=(0,0,0), step_size=0.5, max_steps=64, seed=1)` — volumetric FBM cloud box/sphere.\n\
             - `road(name=\"road\", path=[(x,y,z),...], width=7, sidewalk=2, curb_height=0.14, thickness=0.15, z_offset=0)` — procedural road strip with curbs and sidewalks along a polyline.\n\
             - `water(name=\"water\", level=0, size=200, at=(0,0), color=(0.05,0.25,0.35), opacity=0.8, roughness=0.05, amplitude=0, wavelength=2.2, steepness=0.35, time=0, subdiv=32, depth=0.5, seed=1, transmission=0.6)` — closed water slab (or Gerstner-wave volume when `amplitude>0`) with transmissive water material (`ior=1.33`).\n\
             - `plant(name=\"plant\", species=\"olive\", height=2.4, width=2, seed=1, lod=\"auto\", at=(0,0,0), wind=0, vein_strength=1, bark_strength=1)` — real botanical leaf and stem visual assembly; use --no-strict; LOD is fixed per render tier.\\n\\\n             - `tree(name=\"tree\", height=4.5, trunk_radius=0.22, levels=3, branches=3, spread=34, taper=0.68, leaf_size=0.45, leaves=6, seed=1, at=(0,0,0), bark_color=(0.28,0.18,0.11), leaf_color=(0.22,0.48,0.18))` — procedural tree split into `{name}_bark` and alpha-cutout `{name}_leaves` parts.\n\
             - `humanoid(name=\"hero\", height=1.75, build=0, shoulder_ratio=1, hip_ratio=1, head_scale=1, voxel=0.022, eyes=true, iris_color=(0.22,0.44,0.62), skin_color=(0.76,0.56,0.44), hair_color=(0.14,0.09,0.06), lip_tint=0.45, hair=\"none\"|\"short\"|\"medium\"|\"long\"|\"swept\", hair_count=200, brows=true, lashes=true, skin_pores=0.22, auto_rig=true, face_shapes=true, at=(0,0,0))` — anatomical humanoid with multi-material skin (`body` + baked head albedo/ORM + `SkinPores` + SSS), 3D brows & lashes, optional layered hair groom, dual-shell eyes, 17-bone rig, and 6 FACS face blendshapes.\n\
             - `hair_groom(name=\"hair_groom\", style=\"medium\", head_center=(0,0.006,1.595), head_radius=0.098, count=200, color=(0.14,0.09,0.06), seed=7)` — standalone layered alpha-stranded hair groom (`{name}_cap` + `{name}`).\n\
             - `eye(name=\"eye\", radius=0.0125, iris_color=(0.22,0.44,0.62), pupil=0.34, seed=42, at=(0,0,0))` — standalone dual-shell eyeball (`{name}` + `{name}_cornea`) with procedural radial iris PNG.\n\
             - `garment(name=\"garment\", target=\"hero\", kind=\"tunic\"|\"armor\"|\"cloak\"|\"trousers\", offset=0.012, thickness=0.006, subdiv=24, color=, roughness=, metallic=, sheen=, double_sided=)` — contoured garment shrinkwrapped onto `target`.\n\
             - `building(name=\"b1\", width=10, depth=10, floors=5, floor_height=3, cols=4, door=true, at=(0,0,0), seed=1, detailed=false, rich=false, roof=\"parapet\"|\"gable\"|\"stepped\", balconies=true, rooftop_props=true, lit_ratio=0.35, storefront=true)` — procedural building split into `{name}_wall`, `{name}_floor`, `{name}_roof`, `{name}_window`, `{name}_door` parts (or detailed/rich UV-mapped buckets).\n\
             - `city(name=\"c\", blocks_x=3, blocks_y=3, street=12, seed=1, at=(0,0,0), detailed=false, rich=false, instanced=false, archetypes=5, lit_ratio=0.35, balconies=true, rooftop_props=true)` — procedural grid of seeded buildings named `{name}_{i}_{j}_wall`, etc.\n\
             - `bone(name=\"spine\", at=(x,y,z), parent=\"\", to=(x,y,z))` — define a skeleton bone in rest world space (parent must exist if non-empty; `to=` optional tail).\n\
             - `skin(part=\"name\", skinning=\"lbs\"|\"dqs\", method=\"distance\"|\"geodesic\"|\"imported\", max_influences=4, smooth=0, res=64, bones=[])` — bind an existing part to all skeleton bones with automatic distance or geodesic weights (`JOINTS_0`/`WEIGHTS_0`) (method=\"geodesic\" falls back to distance weights when the part has no faces).\n\
             - `ik(chain=[\"upper\",\"lower\",\"hand\"], target=(x,y,z), pole=(x,y,z), limits=[\"none\",[\"cone\",45],[\"hinge\",(1,0,0),0,130]], t=0, ease=\"linear\")` — solve FABRIK IK for a parent->child bone chain (with optional `pole=` bend-plane hint and `limits=` angular constraints) and write `Rot` keyframes at time `t`.\n\
             - `foot_lock(chain=[\"thigh\",\"shin\",\"foot\"], t_start=0, t_end=1, pin=(x,y,z), blend_frames=3, pole=(x,y,z), limits=[], space=\"legacy\"|\"world_pose\"|\"world_steps\"|\"world_prop\", prop=\"rigid_mesh\", prop_rot=(rx,ry,rz), initial_rot=(rx,ry,rz), steps=[[lift_frame,land_frame,point,rotation,clearance,pitch_deg]])` — pin an IK chain's end effector to `pin` across `[t_start, t_end]` with smoothstep blend frames; returns keyframe count written. Opt-in world_pose pins the tail of the second link in animated world space, optionally holds a third terminal bone orientation, requires a pole and flattened unscaled native rig. Bakes quaternion keys at native FPS; legacy remains default. Opt-in world_steps uses the same two links plus a terminal bone, authored initial and landing world rotations (degrees), integer native lift/land frames, nonnegative Z swing clearance and bounded terminal pitch; exact stance targets hold between step intervals, preserves authored root/other tracks. Opt-in world_prop follows the directly keyed unparented rigid prop mesh named by prop: pin is the wrist/ankle anchor in original scene coordinates, prop_rot is terminal rotation relative to prop. Native frame-aligned contact with at least two blend frames; re-bake from untouched source after prop/actor edit.\n\
             - `pose_shape(part=\"sleeve\",shape=\"flex\",bone=\"elbow\",pose=(-115,0,0),inner_deg=3,outer_deg=100,strength=1)` — live joint-driven corrective over authored morph and fixed imported skin; lit native renderer, not portable GLB.\n\
             - `shape(part=\"body\", name=\"smile\", kind=\"offset\"|\"scale\"|\"twist\"|\"taper\", amount=1.0, vec=(x,y,z))` — define a morph target (shape key) on an existing part (up to 8 per part; `vec=` required for offset, optional for scale, rejected for twist/taper).\n\
             - `weight(part=\"body\", shape=\"smile\", t=0, value=1.0)` — add a morph-target weight keyframe at time `t` (non-decreasing `t` per shape; up to 512 keys per scene).\n\
             - `part | decal_anchor(\"label\", size=(w,h[,d]), at=(x,y,z), normal=(0,0,1), up=(0,1,0), mode=\"foil_sticker\")` — attach an OBB decal projection frame (auto-transforms with part & exports in glTF `extras` / `asset.extras.sculta_decals`).\n\
             - For three instances, use `scale=[(sx,sy,sz)]` for a shared scale or `scale=[(s,s,s), ...]` for individual sizes. A flat triple of unequal numbers is ambiguous.\n\
             - Automatic O(V) GLB deduplication also collapses identical/translated/rotated/scaled parts into 1 shared glTF mesh automatically.\n\
             - Engine-ready GLB nodes: bare `pivot(\"base\"|\"center\"|\"origin\")` sets every part's origin (geometry is stored relative to it; world placement unchanged); per part `| pivot(\"base\")` or a hinge point `| pivot((x,y,z))` (set last). A scene that uses part pivots keeps one mesh per part (no deduplication).\n\
             - Pass `scene: true` to MCP `export` (or `--scene` in `sculta eval` / `sculta render` / `sculta draw`) to export ALL named parts & instances together (`.glb`/`.blend` hierarchy, `.obj` `o <name>` groups, multi-`<object>` `.3mf`, multi-solid `.step`, combined `.stl`, and full-scene `.png`/`.svg` previews). Without `--scene`, only the last-modified part exports.\n\
             - Prefix temporary/helper meshes with `_` (e.g. `_bar = ...`) so they stay local and do not appear in `scene.parts` or `scene: true` exports; remove an existing named part or instance set with `del(\"name\")`."
        ),
        other => Err(format!("unknown spec topic '{other}' (valid: deform, curves, uv, remesh, scene)")),
    }
}

/// Concise reference and EBNF for Sculta-DSL (compact positional notation).
pub const SPEC_COMPACT: &str = r#"Sculta-DSL (Z-up, default meters, watertight 3D line DSL; last modified part exports):
# starts a comment.
EBNF:
  stmt := 'new' ID prim | ('add'|'sub'|'int') ID (ID|prim) ['@' x y z (',' x y z)*] | mod | tx
  prim := 'box' sx sy sz [opts] | 'cyl' r h [segs] [ax] [opts] | 'cone' r0 r1 h [segs] [ax] [opts]
        | 'sph' r [opts] | 'ico' r [subdiv] [opts] | 'tor' R r [opts] | 'rev' segs r0,z0 r1,z1 ...
        | 'arc' cx cy cz rx rz a0 a1 r [segs] | 'tube' r x0,y0,z0 ... | 'ext2' z0 z1 x0,y0 ...
  opts := ('@' x y z | 'z0' z | 'ax' x|y|z | 'rot' rx ry rz)*
  mod  := 'bev' ID vertical|top_rim|bottom_rim|outer_rim|sharp|all w [segs]
        | 'shl' ID t [open|closed] | 'ext' ID top|bottom|sides d | 'ins' ID top|bottom a [d]
        | 'subdiv' ID n | 'mov'|'rot'|'scl' ID a b c | 'z0' ID z | 'mir' ID x|y|z
  tx   := 'ckpt' ID | 'rb' ID | 'undo' | 'units' m|cm|mm|um|in|ft
Notes: centered unless `@ x y z` or `z0 z`. `cyl` 6 segs vertices at k*60deg. Open `rev` profiles close to r=0. Repeat the first r,z pair for a ring. `arc` is XZ ellipse (deg)."#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_unknown_kwargs_and_clamp_warnings() {
        let mut s = Scene::new();
        s.strict_manifold = true;
        // Unknown kwarg rejected
        let err = eval_script(&mut s, Dialect::Pipe, "p = box(1, 1, 1, foo=3)").unwrap_err();
        assert!(err.contains("unknown keyword argument 'foo'"), "err={err}");

        // Typo triggers "did you mean" suggestion
        let err2 = eval_script(&mut s, Dialect::Pipe, "p = box(1, 1, 1, widht=2)").unwrap_err();
        assert!(err2.contains("did you mean 'width'"), "err2={err2}");

        let err3 = eval_script(
            &mut s,
            Dialect::Pipe,
            "p = box(1, 1, 1) | bevel(vertical, 0.1, wdth=0.2)",
        )
        .unwrap_err();
        assert!(err3.contains("did you mean 'width'"), "err3={err3}");

        // Equal counts connect directly, so there is no resampling clamp.
        let obs = eval_script(
            &mut s,
            Dialect::Pipe,
            "p = loft([(0, [(-1,-1),(1,-1),(1,1),(-1,1)]), (2, [(-0.5,-0.5),(0.5,-0.5),(0.5,0.5),(-0.5,0.5)])], segs=200)",
        )
        .unwrap();
        assert!(obs.ok);
        assert!(obs.warnings.is_empty(), "{:?}", obs.warnings);

        // Mixed counts require resampling and must warn about the clamp.
        let obs = eval_script(
            &mut s,
            Dialect::Pipe,
            "p = loft([(0, [(-1,-1),(1,-1),(1,1),(-1,1)]), (2, [(-0.5,-0.5),(0.5,-0.5),(0,0.5)])], segs=200)",
        )
        .unwrap();
        assert!(obs.ok);
        assert!(
            obs.warnings
                .iter()
                .any(|w| w.contains("loft: segs=200 clamped to 128")),
            "expected clamp warning, got {:?}",
            obs.warnings
        );
        assert!(obs.text.contains("WARN:"));
    }

    #[test]
    fn test_units_statement_sets_scene_unit_and_exports() {
        for (dialect, script) in [
            (Dialect::Pipe, "units(\"mm\")\ncase = box(100, 50, 20)"),
            (Dialect::Pipe, "case = box(100, 50, 20)\nunits(unit=\"MM\")"),
            (Dialect::Compact, "units mm\nnew case box 100 50 20"),
        ] {
            let mut s = Scene::new();
            s.strict_manifold = true;
            let obs = eval_script(&mut s, dialect, script).unwrap();
            assert_eq!(s.unit, sculta_core::Unit::Millimeter, "script: {script}");
            assert!(obs.text.contains("unit=mm"), "obs={}", obs.text);
            let mesh = s.merged_mesh(None).unwrap();
            let step = String::from_utf8(s.export_mesh_bytes(&mesh, "step").unwrap()).unwrap();
            assert!(step.contains("SI_UNIT(.MILLI.,.METRE.)"));
            let zip = s.export_mesh_bytes(&mesh, "3mf").unwrap();
            assert!(String::from_utf8_lossy(&zip).contains("<model unit=\"millimeter\""));
        }
    }

    #[test]
    fn test_units_default_and_errors_roll_back() {
        let mut s = Scene::new();
        let obs = eval_script(&mut s, Dialect::Pipe, "p = box(1, 1, 1)").unwrap();
        assert_eq!(s.unit, sculta_core::Unit::Meter);
        assert!(
            !obs.text.contains("unit="),
            "default metre scenes omit the unit= suffix"
        );

        let err = eval_script(&mut s, Dialect::Pipe, "units(\"parsec\")").unwrap_err();
        assert!(err.contains("unknown unit 'parsec'"), "err={err}");
        assert!(eval_script(&mut s, Dialect::Pipe, "units()").is_err());
        assert!(eval_script(&mut s, Dialect::Compact, "units").is_err());

        // A later failure in the same script undoes the unit change too.
        assert!(eval_script(
            &mut s,
            Dialect::Pipe,
            "units(\"in\")\nq = box(1, 1, nope=2)"
        )
        .is_err());
        assert_eq!(s.unit, sculta_core::Unit::Meter);
    }

    #[test]
    fn test_multi_segment_general_and_seam_bevel() {
        let mut s = Scene::new();
        s.strict_manifold = true;
        let obs1 = eval_script(
            &mut s,
            Dialect::Pipe,
            "a = box(2, 2, 2) | bevel(all, 0.3, segs=1)",
        )
        .unwrap();
        assert!(obs1.ok);
        let f1 = s.get_part("a").unwrap().faces.len();

        let obs4 = eval_script(
            &mut s,
            Dialect::Pipe,
            "b = box(2, 2, 2) | bevel(all, 0.3, segs=4)\n\
             d = box(3, 3, 2) | bevel(between(top, sides), 0.2, segs=3)",
        )
        .unwrap();
        assert!(obs4.ok, "{}", obs4.text);
        assert!(
            obs4.warnings.is_empty(),
            "unexpected warnings: {:?}",
            obs4.warnings
        );
        assert!(s.get_part("b").unwrap().faces.len() > f1 * 4);

        let obs_seam = eval_script(
            &mut s,
            Dialect::Pipe,
            "c = box(4, 4, 1) | cut(cyl(0.8, 3)) | bevel(seam, 0.12, segs=3)",
        )
        .unwrap();
        assert!(obs_seam.ok, "{}", obs_seam.text);
        assert!(
            !obs_seam
                .warnings
                .iter()
                .any(|w| w.contains("fell back to 1-segment")),
            "seam bevel should emit multi-segment fillet, got {:?}",
            obs_seam.warnings
        );

        // segs > 8 still emits clamp warning cleanly
        let obs_clamp = eval_script(
            &mut s,
            Dialect::Pipe,
            "e = box(2, 2, 2) | bevel(all, 0.3, segs=12)",
        )
        .unwrap();
        assert!(
            obs_clamp
                .warnings
                .iter()
                .any(|w| w.contains("clamped to 8")),
            "expected segs clamp warning, got {:?}",
            obs_clamp.warnings
        );
    }

    #[test]
    fn test_deform_curve_positional_axis() {
        let mut s = Scene::new();
        s.strict_manifold = true;
        let obs = eval_script(
            &mut s,
            Dialect::Pipe,
            "p = box(2, 0.4, 0.4) | deform(\"curve\", [(0,0,0), (1,0.3,0), (2,0,0)], \"x\")",
        )
        .unwrap();
        assert!(obs.ok, "{}", obs.text);
        let p = s.get_part("p").unwrap();
        let bb = p.aabb();
        assert!(
            bb.max.y > 0.35,
            "expected X-axis curve warp to displace in Y, got bbox={bb:?}"
        );
    }

    #[test]
    fn test_features_query_in_pipe() {
        let mut s = Scene::new();
        s.strict_manifold = true;
        let obs = eval_script(
            &mut s,
            Dialect::Pipe,
            "units(\"mm\")\n\
             plate = box(40, 20, 4) | cut(cyl(5, 10))\n\
             n = features(plate)\n",
        )
        .unwrap();
        assert!(obs.ok, "{}", obs.text);
        assert!(obs.text.contains("features(plate):"), "{}", obs.text);
        assert!(obs.text.contains("planes(6):"), "{}", obs.text);
        assert!(obs.text.contains("cylinders(1):"), "{}", obs.text);
        assert!(obs.text.contains("bore axis=+z r=5.000"), "{}", obs.text);
        assert!(obs.text.contains("unit=mm"), "{}", obs.text);
        assert_eq!(s.get_scalar("n"), Some(7.0));
    }

    #[test]
    fn test_topic_usage_hints_on_error_and_spec_discovery() {
        for op in [
            "solidify", "deform", "bezier", "nurbs", "sweep", "unwrap", "decimate", "remesh",
            "bisect", "load",
        ] {
            assert!(
                SPEC_PIPE.contains(op),
                "SPEC_PIPE should advertise topic op '{op}'"
            );
        }
        let mut s = Scene::new();
        s.strict_manifold = true;

        let e_solidify =
            eval_script(&mut s, Dialect::Pipe, "a = box(1,1,1) | solidify()").unwrap_err();
        assert!(
            e_solidify.contains("(usage: solidify(t, offset=-1.0, open_top=false))"),
            "{e_solidify}"
        );

        let e_deform = eval_script(&mut s, Dialect::Pipe, "a = box(1,1,1) | deform()").unwrap_err();
        assert!(e_deform.contains("(usage: deform("), "{e_deform}");

        let e_sweep = eval_script(&mut s, Dialect::Pipe, "a = sweep()").unwrap_err();
        assert!(
            e_sweep.contains("(usage: sweep(profile2d, path3d"),
            "{e_sweep}"
        );

        let e_bisect =
            eval_script(&mut s, Dialect::Pipe, "a = box(1,1,1) | bisect(normal=123)").unwrap_err();
        assert!(
            e_bisect.contains("(usage: bisect(normal=(0,0,1), offset=0.0, clear_inner=false))"),
            "{e_bisect}"
        );

        let e_load = eval_script(&mut s, Dialect::Pipe, "a = load()").unwrap_err();
        assert!(
            e_load.contains("(usage: load(\"path.glb|obj|stl\", yup=))"),
            "{e_load}"
        );
    }
}
