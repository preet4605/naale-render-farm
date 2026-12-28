//! naale <start> <end> <w> <h> [step]  -> raw RGB24 frames on stdout. Textures from ./assets next to CWD or $NAALE_ASSETS.
//! naale --asset-test <baraati|young_dada|village|props> <w> <h> <out.ppm> -> single binary P6 PPM frame.
mod m;
mod scene;
mod render;
mod poses;
mod shots;
mod ep3_baraati;
mod ep3_village;
mod ep3_props;
use std::io::Write;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = std::env::var("NAALE_ASSETS").unwrap_or_else(|_| "assets".into());
    let ax = render::Assets::load(&dir);
    if a.get(1).map(|s| s.as_str()) == Some("--asset-test") {
        let kind = a.get(2).map(|s| s.as_str()).unwrap_or_else(|| {
            eprintln!("usage: naale --asset-test <baraati|young_dada|village|props> <w> <h> <out.ppm>");
            std::process::exit(2);
        });
        let w: usize = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(360);
        let h: usize = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(640);
        let out = a.get(5).map(|s| s.as_str()).unwrap_or("out.ppm");
        let st = match kind {
            "baraati" => ep3_baraati::test_state(false),
            "young_dada" => ep3_baraati::test_state(true),
            "village" => ep3_village::test_state(),
            "props" => ep3_props::test_state(),
            "props_alt" => ep3_props::test_state_alt(),
            "door_hands" => ep3_props::test_state_door_hands(),
            _ => {
                eprintln!("unknown asset test: {kind}");
                std::process::exit(2);
            }
        };
        let b = render::frame(&st, &ax, w, h);
        let mut f = std::fs::File::create(out).expect("create out.ppm");
        write!(f, "P6\n{w} {h}\n255\n").expect("write ppm header");
        f.write_all(&b).expect("write ppm body");
        return;
    }
    let n = |i: usize, d: usize| a.get(i).map(|s| s.parse().expect("number")).unwrap_or(d);
    let (s, e, w, h, st) = (n(1, 0), n(2, 1), n(3, 360), n(4, 640), n(5, 1).max(1));
    let o = std::io::stdout();
    let mut o = o.lock();
    let mut f = s;
    while f < e {
        let b = render::frame(&shots::state(f as i32), &ax, w, h);
        if o.write_all(&b).is_err() {
            return;
        }
        f += st;
    }
}
