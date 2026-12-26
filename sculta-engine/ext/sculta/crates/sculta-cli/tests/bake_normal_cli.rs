//! Public CLI smoke, retake and negative controls. Small analytic HIGH has a known
//! slope and two selected triangle primitives. This does not depend on a sample asset library.
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
};
static N: AtomicU64 = AtomicU64::new(0);
struct Tmp(PathBuf);
impl Tmp {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "sculta-project-normal-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn source(slope: f32, dz: f32) -> (Value, Vec<u8>) {
    let mut bin = Vec::new();
    let mut views = Vec::new();
    let mut ac = Vec::new();
    let mut stream = |f: Vec<f32>, shape: &str, dim: usize| {
        let start = bin.len();
        let v = views.len();
        let count = f.len() / dim;
        for n in f {
            bin.extend(n.to_le_bytes())
        }
        views.push(
            json!({"buffer":0,"byteOffset":start,"byteLength":bin.len()-start,"target":34962}),
        );
        ac.push(json!({"bufferView":v,"componentType":5126,"type":shape,"count":count}));
        v
    };
    let p = stream(
        vec![
            0.,
            0.,
            dz,
            1.,
            0.,
            dz + slope,
            0.,
            1.,
            dz,
            0.,
            1.,
            dz,
            1.,
            0.,
            dz + slope,
            1.,
            1.,
            dz + slope,
        ],
        "VEC3",
        3,
    );
    let d = (1. + slope * slope).sqrt();
    let n = stream([-slope / d, 0., 1. / d].repeat(6), "VEC3", 3);
    let uv = stream(
        vec![0., 0., 1., 0., 0., 1., 0., 1., 1., 0., 1., 1.],
        "VEC2",
        2,
    );
    ac[p]["min"] = json!([0., 0., dz.min(dz + slope) as f64]);
    ac[p]["max"] = json!([1., 1., dz.max(dz + slope) as f64]);
    let prim = json!({"attributes":{"POSITION":p,"NORMAL":n,"TEXCOORD_0":uv},"material":0});
    let g = json!({"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],"meshes":[{"primitives":[prim.clone(),prim]}],
        "materials":[{"pbrMetallicRoughness":{"metallicFactor":0.33,"roughnessFactor":0.55}}],"buffers":[{"byteLength":bin.len()}],"bufferViews":views,"accessors":ac});
    (g, bin)
}
fn pack(p: &Path, g: &Value, b: &[u8]) {
    let mut j = serde_json::to_vec(g).unwrap();
    while j.len() % 4 != 0 {
        j.push(b' ')
    }
    let mut bytes = b"glTF".to_vec();
    bytes.extend(2u32.to_le_bytes());
    bytes.extend(((28 + j.len() + b.len()) as u32).to_le_bytes());
    bytes.extend((j.len() as u32).to_le_bytes());
    bytes.extend(b"JSON");
    bytes.extend(j);
    bytes.extend((b.len() as u32).to_le_bytes());
    bytes.extend(b"BIN\0");
    bytes.extend(b);
    fs::write(p, bytes).unwrap()
}
fn unpack(p: &Path) -> (Value, Vec<u8>) {
    let b = fs::read(p).unwrap();
    let len = u32::from_le_bytes(b[12..16].try_into().unwrap()) as usize;
    (
        serde_json::from_slice(&b[20..20 + len]).unwrap(),
        b[28 + len..].to_vec(),
    )
}
fn cli(p: &Path, hi: &str, lo: &str, out: &str, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sculta"))
        .current_dir(p)
        .args([
            "bake-normal",
            "--high",
            hi,
            "--low",
            lo,
            "--out",
            out,
            "--size",
            "32",
            "--envelope",
            "0.125",
            "--padding",
            "2",
        ])
        .args(extra)
        .output()
        .unwrap()
}
fn ok(o: Output) -> Value {
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    serde_json::from_slice(&o.stdout).unwrap()
}
fn no(o: Output, msg: &str) {
    assert!(!o.status.success());
    assert!(
        String::from_utf8_lossy(&o.stderr).contains(msg),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    )
}
fn inputs(p: &Path) {
    let (h, b) = source(0.085, -0.02);
    pack(&p.join("hi.glb"), &h, &b);
    let (l, c) = source(0., 0.);
    pack(&p.join("lo.glb"), &l, &c)
}
#[test]
fn embedded_selected_bake_preserves_all_previous_accessors_and_shared_material() {
    let t = Tmp::new();
    inputs(&t.0);
    let args = ["--low-primitive", "1", "--high-primitive", "1"];
    let r = ok(cli(&t.0, "hi.glb", "lo.glb", "out", &args));
    assert_eq!(r["hit_texels"], 1024);
    assert_eq!(r["outputs"]["reopen_repack_exact"], true);
    let (base, bin) = unpack(&t.0.join("lo.glb"));
    let (baked, b) = unpack(&t.0.join("out/baked.glb"));
    for key in ["nodes", "scenes", "scene"] {
        assert_eq!(baked[key], base[key])
    }
    for (i, a) in base["accessors"].as_array().unwrap().iter().enumerate() {
        assert_eq!(baked["accessors"][i], *a)
    }
    // GLB repacking can move view byteOffsets (new embedded image goes first).
    // Existing accessors address logical view IDs: protect each view's actual
    // bytes and all view metadata except its packed byteOffset.
    for (i, original) in base["bufferViews"].as_array().unwrap().iter().enumerate() {
        let exported = &baked["bufferViews"][i];
        let old_start = original["byteOffset"].as_u64().unwrap_or(0) as usize;
        let new_start = exported["byteOffset"].as_u64().unwrap_or(0) as usize;
        let count = original["byteLength"].as_u64().unwrap() as usize;
        assert_eq!(exported["byteLength"], original["byteLength"]);
        assert_eq!(
            &bin[old_start..old_start + count],
            &b[new_start..new_start + count]
        );
        let mut a = original.clone();
        let mut b = exported.clone();
        a.as_object_mut().unwrap().remove("byteOffset");
        b.as_object_mut().unwrap().remove("byteOffset");
        assert_eq!(a, b);
    }
    assert_eq!(base["materials"][0], baked["materials"][0]);
    assert_eq!(
        base["meshes"][0]["primitives"][0],
        baked["meshes"][0]["primitives"][0]
    );
    assert_eq!(baked["meshes"][0]["primitives"][1]["material"], 1);
    let v = &baked["bufferViews"][baked["images"][0]["bufferView"].as_u64().unwrap() as usize];
    let start = v["byteOffset"].as_u64().unwrap_or(0) as usize;
    assert_eq!(
        b[start..start + v["byteLength"].as_u64().unwrap() as usize],
        fs::read(t.0.join("out/normal.png")).unwrap()
    );
    ok(cli(&t.0, "hi.glb", "lo.glb", "repeat", &args));
    assert_eq!(
        fs::read(t.0.join("out/baked.glb")).unwrap(),
        fs::read(t.0.join("repeat/baked.glb")).unwrap()
    );
    no(
        cli(&t.0, "hi.glb", "lo.glb", "out", &args),
        "destination exists",
    );
}
#[test]
fn changing_real_high_geometry_changes_derivative_only() {
    let t = Tmp::new();
    inputs(&t.0);
    let base = fs::read(t.0.join("lo.glb")).unwrap();
    ok(cli(&t.0, "hi.glb", "lo.glb", "a", &[]));
    let (h, b) = source(-0.045, 0.01);
    pack(&t.0.join("hi2.glb"), &h, &b);
    ok(cli(&t.0, "hi2.glb", "lo.glb", "b", &[]));
    assert_ne!(
        fs::read(t.0.join("a/normal.png")).unwrap(),
        fs::read(t.0.join("b/normal.png")).unwrap()
    );
    assert_eq!(base, fs::read(t.0.join("lo.glb")).unwrap());
}
#[test]
fn missing_uv_transform_ray_miss_and_bad_selection_leave_no_output() {
    let t = Tmp::new();
    inputs(&t.0);
    let (mut l, b) = source(0., 0.);
    l["meshes"][0]["primitives"][0]["attributes"]
        .as_object_mut()
        .unwrap()
        .remove("TEXCOORD_0");
    pack(&t.0.join("bad.glb"), &l, &b);
    no(cli(&t.0, "hi.glb", "bad.glb", "no", &[]), "TEXCOORD_0");
    assert!(!t.0.join("no").exists());
    let (mut h, b) = source(0.01, 0.0);
    h["nodes"][0]["translation"] = json!([0., 0., 1.]);
    pack(&t.0.join("bad.glb"), &h, &b);
    no(
        cli(&t.0, "bad.glb", "lo.glb", "no", &[]),
        "apply transforms",
    );
    assert!(!t.0.join("no").exists());
    let (h, b) = source(0.01, 0.27);
    pack(&t.0.join("bad.glb"), &h, &b);
    no(cli(&t.0, "bad.glb", "lo.glb", "no", &[]), "missed");
    assert!(!t.0.join("no").exists());
    no(
        cli(&t.0, "hi.glb", "lo.glb", "no", &["--low-mesh", "2"]),
        "missing selected",
    );
    assert!(!t.0.join("no").exists());
}
#[test]
fn refuses_to_discard_existing_source_or_target_normal_map() {
    let t = Tmp::new();
    inputs(&t.0);
    ok(cli(&t.0, "hi.glb", "lo.glb", "first", &[]));
    no(
        cli(&t.0, "first/baked.glb", "lo.glb", "ab", &[]),
        "geometry-only projection would omit it",
    );
    assert!(!t.0.join("ab").exists());
    no(
        cli(&t.0, "hi.glb", "first/baked.glb", "re", &[]),
        "refusing to replace",
    );
    assert!(!t.0.join("re").exists());
}

#[test]
fn ao_opt_in_preserves_normal_and_clones_only_selected_material() {
    let t = Tmp::new();
    inputs(&t.0);
    ok(cli(&t.0, "hi.glb", "lo.glb", "normal", &[]));
    ok(cli(
        &t.0,
        "hi.glb",
        "lo.glb",
        "surface",
        &["--ao-radius", "0.35", "--ao-samples", "16"],
    ));
    let png = |d, n| fs::read(t.0.join(d).join(n)).unwrap();
    assert_eq!(png("normal", "normal.png"), png("surface", "normal.png"));
    let (g, b) = unpack(&t.0.join("surface/baked.glb"));
    let mi = g["meshes"][0]["primitives"][0]["material"]
        .as_u64()
        .unwrap() as usize;
    assert_eq!(g["meshes"][0]["primitives"][1]["material"], 0);
    let ao = &g["materials"][mi]["occlusionTexture"];
    assert_eq!(ao["texCoord"], 0);
    let ti = ao["index"].as_u64().unwrap() as usize;
    let ii = g["textures"][ti]["source"].as_u64().unwrap() as usize;
    let v = &g["bufferViews"][g["images"][ii]["bufferView"].as_u64().unwrap() as usize];
    let o = v["byteOffset"].as_u64().unwrap_or(0) as usize;
    let n = v["byteLength"].as_u64().unwrap() as usize;
    assert_eq!(&b[o..o + n], &png("surface", "occlusion.png"));
    assert_eq!(
        g["materials"][0]["pbrMetallicRoughness"],
        g["materials"][mi]["pbrMetallicRoughness"]
    );
    let receipt: Value = serde_json::from_slice(&png("surface", "receipt.json")).unwrap();
    assert!(receipt["occlusion"]["rays"].as_u64().unwrap() > 0);
    assert_eq!(receipt["occlusion"]["interior_min_u8"], 255);
}

#[test]
fn ao_options_reject_invalid_and_coincident_selectors_before_publishing() {
    let t = Tmp::new();
    inputs(&t.0);
    for (args, expected) in [
        (vec!["--ao-samples", "64"], "needs --ao-radius"),
        (vec!["--ao-radius", "nan"], "AO radius must be finite"),
        (
            vec!["--ao-radius", "0.25", "--ao-samples", "3"],
            "AO samples must",
        ),
        (
            vec!["--ao-radius", "0.25", "--ao-blocker-mesh", "0"],
            "donor already occludes",
        ),
        (
            vec!["--ao-radius", "0.25", "--ao-blocker-primitive", "0"],
            "needs --ao-blocker-mesh",
        ),
    ] {
        no(cli(&t.0, "hi.glb", "lo.glb", "no", &args), expected);
        assert!(!t.0.join("no").exists());
    }
}

fn relief_cli(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sculta"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}
#[test]
fn signed_relief_reapplies_deformed_portable_geometry_in_metres_without_donor() {
    let t = Tmp::new();
    inputs(&t.0);
    let out = ok(relief_cli(
        &t.0,
        &[
            "bake-relief",
            "--high",
            "hi.glb",
            "--low",
            "lo.glb",
            "--out",
            "out",
            "--envelope",
            "0.1",
            "--levels",
            "2",
            "--boundary",
            "free",
        ],
    ));
    assert_eq!(out["applied"]["output_triangles"], 12);
    assert!(out["bake"]["signed_min_m"].as_f64().unwrap() < -0.0199);
    assert!(out["bake"]["signed_max_m"].as_f64().unwrap() > 0.0649);
    let (old, _) = unpack(&t.0.join("lo.glb"));
    fs::rename(t.0.join("hi.glb"), t.0.join("archived.glb")).unwrap();
    for (s, dirname) in [("0", "base"), ("0.5", "half"), ("1", "again")] {
        ok(relief_cli(
            &t.0,
            &[
                "apply-relief",
                "--low",
                "lo.glb",
                "--field",
                "out/relief.srel",
                "--out",
                dirname,
                "--boundary",
                "free",
                "--strength",
                s,
            ],
        ));
        let (g, b) = unpack(&t.0.join(dirname).join("displaced.glb"));
        assert_eq!(
            g["meshes"][0]["primitives"][1],
            old["meshes"][0]["primitives"][1]
        );
        assert_eq!(g["materials"], old["materials"]);
        let ac = g["meshes"][0]["primitives"][0]["attributes"]["POSITION"]
            .as_u64()
            .unwrap() as usize;
        let a = &g["accessors"][ac];
        let v = &g["bufferViews"][a["bufferView"].as_u64().unwrap() as usize];
        let start = v["byteOffset"].as_u64().unwrap_or(0) as usize;
        let n = a["count"].as_u64().unwrap() as usize;
        for pt in b[start..start + n * 12].chunks_exact(12) {
            let x = f32::from_le_bytes(pt[..4].try_into().unwrap());
            let z = f32::from_le_bytes(pt[8..12].try_into().unwrap());
            assert!((z - s.parse::<f32>().unwrap() * (0.085 * x - 0.02)).abs() < 2e-7);
        }
    }
    assert_eq!(
        fs::read(t.0.join("again/displaced.glb")).unwrap(),
        fs::read(t.0.join("out/displaced.glb")).unwrap()
    );
    let r = ok(relief_cli(
        &t.0,
        &[
            "apply-relief",
            "--low",
            "lo.glb",
            "--field",
            "out/relief.srel",
            "--out",
            "pin",
        ],
    ));
    assert_eq!(r["applied"]["pinned_boundary_vertices"], 4);
}
#[test]
fn signed_relief_rejects_changed_binding_invalid_fields_and_budgets_before_writing() {
    let t = Tmp::new();
    inputs(&t.0);
    let c = |args: &[&str]| relief_cli(&t.0, args);
    let bake = |levels: &str, out: &str| {
        c(&[
            "bake-relief",
            "--high",
            "hi.glb",
            "--low",
            "lo.glb",
            "--out",
            out,
            "--envelope",
            "0.1",
            "--levels",
            levels,
        ])
    };
    no(bake("6", "bad"), "exceeds");
    assert!(!t.0.join("bad").exists());
    ok(bake("1", "good"));
    no(bake("1", "good"), "destination exists");
    let apply = |lo: &str, field: &str| {
        c(&[
            "apply-relief",
            "--low",
            lo,
            "--field",
            field,
            "--out",
            "bad",
        ])
    };
    no(apply("hi.glb", "good/relief.srel"), "binding");
    let mut f = fs::read(t.0.join("good/relief.srel")).unwrap();
    let n = f.len();
    f[n - 4..].copy_from_slice(&f32::NAN.to_le_bytes());
    fs::write(t.0.join("bad.srel"), &f).unwrap();
    no(apply("lo.glb", "bad.srel"), "height");
    f.truncate(11);
    fs::write(t.0.join("bad.srel"), f).unwrap();
    no(apply("lo.glb", "bad.srel"), "header");
    assert!(!t.0.join("bad").exists());
}

#[test]
fn signed_relief_transports_authored_tangent_twist_and_keeps_noop_streams() {
    let t = Tmp::new();
    inputs(&t.0);
    let (mut g, mut b) = source(0., 0.);
    let c = 30f32.to_radians().cos();
    let s = 30f32.to_radians().sin();
    let n = g["accessors"].as_array().unwrap().len();
    let st = b.len();
    for _ in 0..6 {
        for x in [c, s, 0., 1.] {
            b.extend(x.to_le_bytes())
        }
    }
    g["bufferViews"]
        .as_array_mut()
        .unwrap()
        .push(json!({"buffer":0,"byteOffset":st,"byteLength":96,"target":34962}));
    g["accessors"]
        .as_array_mut()
        .unwrap()
        .push(json!({"bufferView":n,"componentType":5126,"type":"VEC4","count":6}));
    g["meshes"][0]["primitives"][0]["attributes"]["TANGENT"] = json!(n);
    g["buffers"][0]["byteLength"] = json!(b.len());
    pack(&t.0.join("artist.glb"), &g, &b);
    for (lv, strength, out) in [("0", "0", "noop"), ("2", "1", "tilted")] {
        let rep = ok(relief_cli(
            &t.0,
            &[
                "bake-relief",
                "--low",
                "artist.glb",
                "--high",
                "hi.glb",
                "--envelope",
                ".10",
                "--levels",
                lv,
                "--boundary",
                "free",
                "--strength",
                strength,
                "--out",
                out,
            ],
        ));
        let (z, bin) = unpack(&t.0.join(out).join("displaced.glb"));
        if lv == "0" {
            assert_eq!(z["meshes"], g["meshes"]);
            assert_eq!(
                rep["applied"]["level_zero_attribute_streams_unchanged"],
                true
            );
            continue;
        }
        let attr = z["meshes"][0]["primitives"][0]["attributes"]["TANGENT"]
            .as_u64()
            .unwrap() as usize;
        let a = &z["accessors"][attr];
        let v = &z["bufferViews"][a["bufferView"].as_u64().unwrap() as usize];
        let start = v["byteOffset"].as_u64().unwrap_or(0) as usize;
        let count = a["count"].as_u64().unwrap() as usize;
        let hyp = (1f32 + 0.085 * 0.085).sqrt();
        let expected = [c / hyp, s, c * 0.085 / hyp, 1.];
        for record in bin[start..start + count * 16].chunks_exact(16) {
            for (j, x) in record.chunks_exact(4).enumerate() {
                assert!((f32::from_le_bytes(x.try_into().unwrap()) - expected[j]).abs() < 2e-5)
            }
        }
    }
}

// R12A: existing analytic GLBs used through the public, no-overwrite command.
fn transfer_cli(p: &Path, proxy: &str, target: &str, out: &str, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sculta"))
        .current_dir(p)
        .args(["transfer-normals", "--proxy", proxy, "--target", target, "--out", out])
        .args(extra)
        .output().unwrap()
}

#[test]
fn transfer_scopes_shared_attributes_and_preserves_texture_coordinates() {
    let t=Tmp::new();inputs(&t.0);
    let opt=["--max-distance",".2","--proxy-primitive","1","--target-primitive","1"];
    let rep=ok(transfer_cli(&t.0,"hi.glb","lo.glb","done",&opt));
    assert_eq!(rep["matched_vertices"],6);
    assert_eq!(rep["changed_normals"],6);
    assert_eq!(rep["changed_tangents"],0); // no fabricated tangent
    assert_eq!(rep["exact_native_reopen"],true);
    let (g,b)=unpack(&t.0.join("lo.glb"));
    let (g2,b2)=unpack(&t.0.join("done/transferred.glb"));
    assert_eq!(g["meshes"][0]["primitives"][0],g2["meshes"][0]["primitives"][0]);
    for k in ["nodes","scene","scenes","materials"] {assert_eq!(g[k],g2[k]);}
    let mut dst=g2["meshes"][0]["primitives"][1].clone();
    let na=dst["attributes"]["NORMAL"].as_u64().unwrap() as usize;
    dst["attributes"]["NORMAL"]=g["meshes"][0]["primitives"][1]["attributes"]["NORMAL"].clone();
    assert_eq!(g["meshes"][0]["primitives"][1],dst);
    for (i,v) in g["bufferViews"].as_array().unwrap().iter().enumerate() {
        let n=v["byteLength"].as_u64().unwrap() as usize;
        let o=v["byteOffset"].as_u64().unwrap_or(0) as usize;
        let q=g2["bufferViews"][i]["byteOffset"].as_u64().unwrap_or(0) as usize;
        assert_eq!(&b[o..o+n],&b2[q..q+n]);
    }
    let view=g2["accessors"][na]["bufferView"].as_u64().unwrap() as usize;
    let o=g2["bufferViews"][view]["byteOffset"].as_u64().unwrap_or(0) as usize;
    let want=-0.085_f32/(1.0+0.085_f32.powi(2)).sqrt();
    for j in 0..6 { let at=o+12*j; assert!((f32::from_le_bytes(b2[at..at+4].try_into().unwrap())-want).abs()<1e-6); }
    no(transfer_cli(&t.0,"hi.glb","lo.glb","done",&opt),"exists");
}
#[test]
fn zero_strength_keeps_original_binding_and_failed_limits_publish_nothing() {
    let t=Tmp::new();inputs(&t.0);
    let r=ok(transfer_cli(&t.0,"hi.glb","lo.glb","zero",&["--max-distance",".2","--strength","0"]));
    assert_eq!(r["changed_normals"],0);
    let (a,_)=unpack(&t.0.join("lo.glb"));let (b,_)=unpack(&t.0.join("zero/transferred.glb"));
    assert_eq!(a["meshes"],b["meshes"]);assert_eq!(a["accessors"],b["accessors"]);
    for (flags,msg) in [
        (vec!["--max-distance",".000001"],"max-distance"),
        (vec!["--max-distance","1","--max-turn","1"],"max-turn"),
        (vec!["--max-distance","1","--brush","2,2,2,.1"],"brush"),
        (vec!["--max-distance","nan"],"finite"),
        (vec!["--max-distance","1","--strength","2"],"strength"),
    ] {
        no(transfer_cli(&t.0,"hi.glb","lo.glb","failed",&flags),msg);
        assert!(!t.0.join("failed").exists());
    }
}
#[test]
fn same_directed_partial_overlap_is_rejected_at_closest_edge() {
    let t=Tmp::new();
    fn plane(p:&Path,coords:[[f32;3];6]) {
        let (mut g,mut buf)=source(0.,0.);
        for (i,x) in coords.iter().flatten().enumerate() {buf[i*4..i*4+4].copy_from_slice(&x.to_le_bytes());}
        let lo:[f32;3]=std::array::from_fn(|j|coords.iter().map(|v|v[j]).reduce(f32::min).unwrap());
        let hi:[f32;3]=std::array::from_fn(|j|coords.iter().map(|v|v[j]).reduce(f32::max).unwrap());
        g["accessors"][0]["min"]=json!(lo);g["accessors"][0]["max"]=json!(hi);
        pack(p,&g,&buf);
    }
    plane(&t.0.join("target.glb"),[[0.2,-0.1,0.01],[0.35,-0.1,0.01],[0.2,-0.02,0.01],[0.2,-0.02,0.01],[0.35,-0.1,0.01],[0.35,-0.02,0.01]]);
    plane(&t.0.join("overlap.glb"),[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.],[0.,0.,0.],[1.,0.,0.],[0.2,0.3,0.]]);
    no(transfer_cli(&t.0,"overlap.glb","target.glb","bad",&["--max-distance","1"]),"ambiguous");
    assert!(!t.0.join("bad").exists());
    // Independent vertex records on a correctly opposite-oriented neighboring primitive
    // (same selected glTF primitive): compare the common edge itself.
    plane(&t.0.join("join.glb"),[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.],[1.,0.,0.],[0.,0.,0.],[0.2,-0.3,0.]]);
    ok(transfer_cli(&t.0,"join.glb","target.glb","good",&["--max-distance","1"]));
}
