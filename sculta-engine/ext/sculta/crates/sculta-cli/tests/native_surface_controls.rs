//! Public author -> native renderer controls. The expected map is manufactured independently;
//! matching its renders alone is not enough: wrong-G and wrong-seed controls must visibly fail.
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

struct Temp(PathBuf, bool);

impl Temp {
    fn new() -> Self {
        let parent = std::env::var_os("SCULTA_SURFACE_TEST_ARTIFACTS").map(PathBuf::from);
        let root = parent.clone().unwrap_or_else(std::env::temp_dir);
        fs::create_dir_all(&root).unwrap();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = root.join(format!("native-surface-{}-{now}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path, parent.is_some())
    }
    fn call(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_sculta"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .expect("run public CLI")
    }
    fn ok(&self, args: &[&str]) {
        let o = self.call(args);
        assert!(
            o.status.success(),
            "{args:?}: {} {}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
    }
    fn render(&self, name: &str, script: &str, engine: &str, pass: &str) -> Vec<u8> {
        let source = format!("{name}.sculta");
        fs::write(self.0.join(&source), script).unwrap();
        let image = format!("{engine}-{name}-{pass}.png");
        self.ok(&[
            "render",
            "--scene",
            "--lit",
            "--engine",
            engine,
            "--size",
            "64",
            "--aa",
            "1",
            "--samples",
            "4",
            "--pass",
            pass,
            "--out",
            &image,
            &source,
        ]);
        sculta_tex::png::decode_png(&fs::read(self.0.join(image)).unwrap(), 4096)
            .unwrap()
            .data
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        if self.1 {
            eprintln!("retained surface outputs: {}", self.0.display());
        } else {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

fn changed(a: &[u8], b: &[u8]) -> usize {
    assert_eq!(a.len(), b.len());
    a.chunks_exact(4)
        .zip(b.chunks_exact(4))
        .filter(|(x, y)| x != y)
        .count()
}

fn file_png(path: &Path, pixels: &[[u8; 4]]) {
    let png = sculta_tex::png_encode::encode_png_rgba8(pixels.len(), 1, &pixels.concat()).unwrap();
    fs::write(path, png).unwrap();
}

const RIG: &str = "camera(eye=(2.8,-4.4,2),target=(0,0,0),fov=31,near=0.1,far=15)\nsun(dir=(-0.5,0.6,-0.3),intensity=3)\nsky(strength=0.5)\n";

#[test]
fn editable_world_noise_replays_visibly_and_rejects_bad_seed_or_scale() {
    let dir = Temp::new();
    let scene = |seed| {
        format!("sample = box(2,1.9,1.5,at=(0,0,-0.4)) | mat(\"paint\",color=(0.6,0.5,0.36),noise_scale=2,noise_octaves=4,noise_seed={seed},noise_repeat=5,noise_color=0.85,noise_roughness=0.32)\n{RIG}")
    };
    for engine in ["raster", "pt"] {
        let a = dir.render("seed37", &scene(37), engine, "albedo");
        assert_eq!(
            changed(
                &a,
                &dir.render("seed37-repeat", &scene(37), engine, "albedo")
            ),
            0
        );
        let n = changed(&a, &dir.render("seed90", &scene(90), engine, "albedo"));
        eprintln!("surface/noise {engine}: changed seeds = {n}/4096 pixels; repeat = 0");
        assert!(
            n > 200,
            "{engine}: lost the procedural surface ({n} pixels)"
        );
    }
    let help = dir.call(&["spec", "--topic", "scene"]);
    assert!(help.status.success());
    let text = String::from_utf8_lossy(&help.stdout);
    assert!(
        text.contains("noise_scale") && text.contains("roughness_tex"),
        "{text}"
    );
    for (key, value) in [
        ("noise_seed", "1.5"),
        ("noise_seed", "4294967296"),
        ("noise_scale", "0"),
        ("noise_octaves", "9"),
        ("noise_repeat", "-1"),
        ("noise_color", "2"),
        ("noise_roughness", "-2"),
    ] {
        fs::write(
            dir.0.join("bad.sculta"),
            format!("sample = box(1,1,1) | mat(\"paint\",{key}={value})\n"),
        )
        .unwrap();
        let bad = dir.call(&["eval", "bad.sculta"]);
        assert!(!bad.status.success());
        let msg = format!(
            "{}{}",
            String::from_utf8_lossy(&bad.stderr),
            String::from_utf8_lossy(&bad.stdout)
        );
        assert!(msg.contains(key), "{msg}");
    }
}

#[test]
fn editable_roughness_equals_hand_packed_orm_with_uv_normals_in_both_engines() {
    let dir = Temp::new();
    // The independent data (G values 32, 128, 216, 64) is never gamma corrected.
    let g = [32_u8, 128, 216, 64];
    let old = [
        [34, 255, 61, 255],
        [221, 255, 128, 255],
        [109, 255, 192, 255],
        [190, 255, 250, 255],
    ];
    let reference =
        std::array::from_fn::<[u8; 4], 4, _>(|i| [old[i][0], g[i], old[i][2], old[i][3]]);
    file_png(&dir.0.join("detail.png"), &g.map(|v| [v, v, v, 255]));
    file_png(&dir.0.join("old.png"), &old);
    file_png(&dir.0.join("reference.png"), &reference);
    file_png(&dir.0.join("nr.png"), &[[203, 105, 227, 255]; 4]);
    let scene = |args: &str, normal: bool| {
        let n = if normal {
            ",normal_tex=\"nr.png\",normal_scale=0.8"
        } else {
            ""
        };
        format!("sample = sphere(1,segs=26,rings=18) | unwrap() | tangents(mode=\"mikk\") | mat(\"glaze\",color=(0.7,0.53,0.30),metallic=0.85,roughness=0.84,{args}{n})\n{RIG}")
    };
    let layered = "orm_tex=\"old.png\",roughness_tex=\"detail.png\"";
    let ref_map = "orm_tex=\"reference.png\"";
    let high = "orm_tex=\"old.png\"";
    for engine in ["raster", "pt"] {
        let a = dir.render("authored", &scene(layered, true), engine, "beauty");
        assert_eq!(
            changed(
                &a,
                &dir.render("packed-reference", &scene(ref_map, true), engine, "beauty")
            ),
            0
        );
        let diff = changed(
            &a,
            &dir.render("wrong-g", &scene(high, true), engine, "beauty"),
        );
        let normal = dir.render("authored", &scene(layered, true), engine, "normals");
        assert_eq!(
            changed(
                &normal,
                &dir.render("packed-reference", &scene(ref_map, true), engine, "normals")
            ),
            0
        );
        let n = changed(
            &normal,
            &dir.render("flat-n", &scene(layered, false), engine, "normals"),
        );
        eprintln!("surface/maps {engine}: packed reference beauty/normal = 0/0 differing pixels; wrong G = {diff}, missing normal map = {n}/4096");
        assert!(
            diff > 30 && n > 100,
            "{engine}: roughness or tangent map was ignored: {diff} / {n}"
        );
    }
    // Export and reopen the *actual CLI-built* GLB: confirm channels and UV/tangent basis.
    fs::write(dir.0.join("export.sculta"), scene(layered, true)).unwrap();
    dir.ok(&["eval", "--scene", "--out", "packed.glb", "export.sculta"]);
    let glb = fs::read(dir.0.join("packed.glb")).unwrap();
    let mesh = sculta_core::import::read_glb_bytes(&glb).unwrap();
    let mat = mesh.materials.iter().find(|m| m.name == "glaze").unwrap();
    let packed = mat.orm_tex.as_ref().unwrap();
    assert_eq!(
        sculta_tex::png::decode_png(&packed.data, 4).unwrap().data,
        reference.concat()
    );
    assert_eq!(
        mat.normal_tex.as_ref().unwrap().data.as_ref(),
        &fs::read(dir.0.join("nr.png")).unwrap()
    );
    assert!((mat.normal_scale - 0.8).abs() < 1e-5);
    assert!(mesh
        .faces
        .iter()
        .any(|face| face.uvs.len() == face.verts.len() && !face.uvs.is_empty()));
    let size = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let json: serde_json::Value = serde_json::from_slice(&glb[20..20 + size]).unwrap();
    assert!(json["meshes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|mesh| mesh["primitives"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["attributes"]["TANGENT"].is_number()
                && p["attributes"]["TEXCOORD_0"].is_number())));
}

#[test]
fn weathering_public_cli_is_local_seeded_and_off_is_legacy() {
    let dir = Temp::new();
    let mat = r#"mat("bronze", color=(0.73,0.53,0.29), metallic=0.92, roughness=0.23"#;
    let angle_rig = "camera(eye=(3.7,-5.6,4.0),target=(0,0,0.9),fov=31,near=0.1,far=25)\nsun(dir=(-0.4,0.5,-0.6),intensity=3)\nsky(strength=0.6)\n";
    let front_rig = "camera(eye=(0,-7,0.9),target=(0,0,0.9),fov=28,near=0.1,far=25)\nsun(dir=(-0.4,0.5,-0.6),intensity=3)\nsky(strength=0.6)\n";
    let scene = |args: &str, rig: &str| {
        format!("sample = box(2,1.4,1.8,z0=0) | {mat}{args})\n{rig}")
    };
    let top = ",weathering=1,weather_color=(0.29,0.39,0.18),weather_roughness=0.93,weather_scale=2.2,weather_upward=1,weather_height=0,weather_runoff=0,weather_coverage=0.73";
    let ground = ",weathering=1,weather_color=(0.29,0.39,0.18),weather_ground=0,weather_height=0.70,weather_coverage=1,weather_upward=0,weather_runoff=0";
    for engine in ["raster","pt"] {
        let baseline=dir.render("weather-old",&scene("",angle_rig),engine,"albedo");
        let off=dir.render("weather-off",&scene(",weathering=0",angle_rig),engine,"albedo");
        assert_eq!(baseline,off,"{engine}: off must be exact");
        let nrm=dir.render("weather-old",&scene("",angle_rig),engine,"normals");
        let a=dir.render("weather-top",&scene(&format!("{top},weather_seed=7"),angle_rig),engine,"albedo");
        let replay=dir.render("weather-top-repeat",&scene(&format!("{top},weather_seed=7"),angle_rig),engine,"albedo");
        let b=dir.render("weather-top-seed",&scene(&format!("{top},weather_seed=81"),angle_rig),engine,"albedo");
        assert_eq!(a,replay);
        let mut top_changed=0;
        let mut vertical_untouched=0;
        let mut vertical_bad=0;
        let mut seed_changed=0;
        for (i,n) in nrm.chunks_exact(4).enumerate() {
            let px=i*4..i*4+4;
            let top_n = n[1]>245 && n[0].abs_diff(128)<6 && n[2].abs_diff(128)<6;
            let face_n = n[1].abs_diff(128)<6 && (n[0]>245 || n[0]<10 || n[2]>245 || n[2]<10);
            if top_n && baseline[px.clone()]!=a[px.clone()] {top_changed+=1;}
            if top_n && a[px.clone()]!=b[px.clone()] {seed_changed+=1;}
            if face_n {
                if baseline[px.clone()]==a[px.clone()] {vertical_untouched+=1;}
                else {vertical_bad+=1;}
            }
        }
        eprintln!("weather {engine} top changed={top_changed}, new seed={seed_changed}, vertical protected={vertical_untouched}, vertical mixed={vertical_bad}");
        assert!(top_changed>75 && seed_changed>50 && vertical_untouched>150);
        // PT normal averages can occasionally conceal a nearby mixed edge sample.
        assert!(vertical_bad <= 6,"{engine}: orientation restriction leaked");
        let ground_base=dir.render("damp-baseline",&scene("",front_rig),engine,"albedo");
        let gn=dir.render("damp-baseline",&scene("",front_rig),engine,"normals");
        let damp=dir.render("damp",&scene(ground,front_rig),engine,"albedo");
        // Same geometry/camera authored in centimetres: the deposition datum/height and
        // noise frequency remain measured in metres, and the renderer normalizes units.
        let cm = format!("units(\"cm\")\nsample = box(200,140,180,z0=0) | {mat}{ground})\ncamera(eye=(0,-700,90),target=(0,0,90),fov=28,near=10,far=2500)\nsun(dir=(-0.4,0.5,-0.6),intensity=3)\nsky(strength=0.6)\n");
        let scaled=dir.render("damp-cm",&cm,engine,"albedo");
        assert_eq!(changed(&damp,&scaled),0,"{engine}: physical-metre weathering differs in cm scene");

        let indices:Vec<_>=gn.chunks_exact(4).enumerate().filter_map(|(i,n)|
            (n[0].abs_diff(128)<6 && n[1].abs_diff(128)<6 && n[2]>245).then_some(i)).collect();
        let min_y=indices.iter().map(|i| i/64).min().unwrap();
        let max_y=indices.iter().map(|i| i/64).max().unwrap();
        let guard=(max_y-min_y)/4;
        let mut low=0;
        let mut high=0;
        let mut high_bad=0;
        for i in indices {
            let eq=ground_base[i*4..i*4+4]==damp[i*4..i*4+4];
            if i/64 <= min_y+guard {if eq {high+=1;} else {high_bad+=1;}}
            if i/64 >= max_y-guard && !eq {low+=1;}
        }
        eprintln!("weather {engine} damp band changed={low}, upper wall protected={high}, leaked={high_bad}");
        assert!(high>80 && low>80 && high_bad==0);
        // Actual direct lighting also changes: compare a matte dielectric deposit to bare bronze.
        let c=dir.render("weather-old",&scene("",angle_rig),engine,"beauty");
        let d=dir.render("weather-top",&scene(&format!("{top},weather_seed=7"),angle_rig),engine,"beauty");
        assert!(changed(&c,&d)>75);
    }
}

#[test]
fn weathering_editable_preset_and_invalid_fields() {
    let dir=Temp::new();
    let source = "mat_def(\"stone\",color=(0.6,0.5,0.4),weathering=0.7,weather_color=(0.3,0.2,0.1),weather_scale=2.25,weather_seed=3,weather_ground=0.25,weather_height=0.65)\np=box(2,1.2,1.8,z0=0)|mat(\"stone\",weather_seed=71)\n";
    let mut scene=sculta_core::Scene::new();
    sculta_lang::eval_script(&mut scene,sculta_lang::Dialect::Pipe,source).unwrap();
    let mesh=scene.get_part("p").unwrap();
    let m=mesh.materials.iter().find(|m|m.name=="stone").unwrap();
    match &m.surface_mods[0] {
        sculta_core::mesh::MaterialMod::Weathering {strength,color,scale,seed,ground,height,..} => {
            assert_eq!((*strength,*color,*scale,*seed,*ground,*height), (0.7,[0.3,0.2,0.1],2.25,71,0.25,0.65));
        }
        m=>panic!("unexpected material {m:?}"),
    }
    for (k,v) in [("weathering","1.2"),("weather_coverage","-0.1"),
        ("weather_height","-1"),("weather_scale","0"),("weather_seed","1.3"),
        ("weather_seed","4294967296"),("weather_color","(0.3,2,0.4)"),("weather_runoff","1.1")] {
        fs::write(dir.0.join("invalid-weather.sculta"),format!("box(1,1,1) | mat(\"stone\",{k}={v})\n")).unwrap();
        let bad=dir.call(&["eval","invalid-weather.sculta"]);
        assert!(!bad.status.success(),"{k}={v}");
        let diag=format!("{}{}",String::from_utf8_lossy(&bad.stdout),String::from_utf8_lossy(&bad.stderr));
        assert!(diag.contains(k),"{diag}");
    }
}
