//! reel: draws films described in a `film.json`.
//!   reel <film.json> frames <from> <till> [step] [WxH]   raw RGB24 on stdout, enlarged to the film's size (WxH: draft at that size)
//!   reel <film.json> check                               mistakes and things that will look wrong
//!   reel <film.json> info                                plain JSON for film.py
//!   reel words                                           every name a film file may use
mod cinema;
mod paper;
mod draw;
mod costume; mod headgear; mod library; mod surface;
mod art;
mod mblur;
mod manga;
mod through;
mod toy;
mod ext; mod dhappa; mod speech; mod beast; mod face; mod film; mod json; mod mats; mod motion; mod person; mod place; mod solid; mod stage;
use reelcore::{accel::Mem, render, scale};
use std::io::Write;

fn words() {
    let p = |n: &str, l: &[&str]| println!("{n}: {}", l.join(", "));
    p("surfaces", &mats::KINDS);
    p("colours", &json::COLORS.map(|c| c.0));
    p("things", &place::THINGS);
    p("held only", &["flashlight", "sword", "staff", "umbrella"]);
    p("skies", &place::SKIES);
    p("looks", &film::LOOKS);
    p("rigs", &film::RIGS);
    p("frames", &film::FRAMES);
    p("poses", &person::POSES);
    p("actions (do)", &motion::ACTS);
    p("ways to walk (gait)", &motion::GAITS);
    p("camera moves", &film::MOVES);
    p("feelings", &person::FEELS);
    p("arms", &film::ARMS);
    p("effects", &film::FXS);
    p("cinema light (cine)", &cinema::CINE);
    p("custom effects (vfx)", &cinema::VFX);
    p("add-on effects (ext)", &ext::LIST.map(|x| x.0));
    p("toy animal heads (cast \"animal\")", &toy::ANIMALS);
    p("in the mouth (cast \"bite\")", &toy::BITES);
    p("meant warnings (ok)", &film::OKS);
    p("animals", &beast::BEASTS);
    p("hair", &face::DOS);
    p("tops", &person::TOPS);
    p("bottoms", &person::BOTTOMS);
    p("shoes", &person::SHOES);
    p("wear", &person::EXTRAS);
    p("costume on", &costume::SEGS);
    p("costume shapes", &costume::SHAPES);
    p("patterns", &surface::PATTERNS);
    p("head gear (on head)", &["helmet", "hood", "mask"]);
    p("helmet and mask eyes", &headgear::EYES);
    p("helmet mouth", &headgear::MOUTHS);
    p("mask cover", &headgear::COVERS);
    p("face keys", &["eyes", "jaw", "mouth", "cheeks", "ears", "wide", "long", "teeth", "pupil", "forehead", "brow", "brows", "brow_height", "brow_tilt", "eye_gap", "eye_tilt", "lids", "nose_width", "nose_length", "nose_tip", "nose_bridge", "cheekbones", "chin", "chin_out", "lips", "ear_out", "lines"]);
    p("eases", &json::EASES);
}
mod ghost;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.get(1).map(|s| s.as_str()) == Some("words") { return words() }
    if a.len() < 3 { eprintln!("reel <film.json> frames <from> <till> [step] [WxH] | check | boxes | info\nreel words"); std::process::exit(1) }
    let text = std::fs::read_to_string(&a[1]).unwrap_or_else(|e| json::fail(&a[1], &e.to_string()));
    let j = json::parse(&text).unwrap_or_else(|e| json::fail(&a[1], &e));
    let dir = std::path::Path::new(&a[1]).parent().map(|p| p.to_string_lossy().to_string()).filter(|s| !s.is_empty()).unwrap_or(".".into());
    // a paper film is drawn by its own stage
    if json::N::root(&j).s("stage", "") == "paper" { return paper::Film::load(&j, &dir).run(&a) }
    let j = library::expand(&j, &dir);
    let mut f = film::Film::load(&j, &dir);
    // REEL_SPEED (set by film.py --speed): 1 = fast, 2 = faster, 3 = turbo. The picture is drawn smaller, then enlarged.
    f.speed = std::env::var("REEL_SPEED").ok().and_then(|s| s.parse().ok()).unwrap_or(0).min(3);
    if f.speed > 0 { let k = if f.speed == 1 { 0.75 } else if f.speed == 2 { 0.6 } else { 0.88 }; let e = |x: usize| ((x as f32 * k / 8.).round() as usize * 8).max(16); f.render = (e(f.render.0), e(f.render.1)) }
    match a[2].as_str() {
        "info" => {
            let shots = f.shots.iter().map(|s| format!("[{},{},{}]", s.f0, s.f1, json::J::Str(s.id.clone()).dump())).collect::<Vec<_>>().join(",");
            println!("{{\"fps\":{},\"frames\":{},\"size\":[{},{}],\"render\":[{},{}],\"shots\":[{shots}],\"film\":{}}}", f.fps, f.frames, f.size.0, f.size.1, f.render.0, f.render.1, j.dump());
        }
        "check" => {
            let l = f.check();
            for m in &l { println!("LOOK: {m}") }
            println!("{} frames, {:.2} s, {} shots, {} surfaces. {}", f.frames, f.frames as f32 / f.fps, f.shots.len(), f.mats.d.len(), if l.is_empty() { "Nothing suspicious.".into() } else { format!("{} things to look at.", l.len()) });
            if !l.is_empty() { std::process::exit(3) }
        }
        "boxes" => println!("{}", f.boxes()),
        "seen" => println!("{}", f.seen()),
        "build" => println!("{}", f.charcheck(a.get(3).map(|s| s.as_str()).unwrap_or("c"))),
        "frames" => {
            let n = |i: usize, d: i32| a.get(i).map(|s| s.parse().unwrap_or_else(|_| json::fail("command", "frame numbers must be whole numbers"))).unwrap_or(d);
            let (s, e, st) = (n(3, 0), n(4, 1), n(5, 1).max(1));
            let small = a.get(6).map(|q| { let mut w = q.split('x').map(|x| x.parse::<usize>().unwrap_or(0)); (w.next().unwrap_or(0).max(16), w.next().unwrap_or(0).max(16)) });
            let mut mem = Mem::new();
            let mut o = std::io::stdout().lock();
            for fr in (s..e).step_by(st as usize) {
                let mut stage = f.stage(fr);
                if !stage.ghosts.is_empty() {
                    let mut clean = f.clean_stage(fr);
                    clean.f.lights.clone_from(&stage.f.lights);
                    let (w,h) = small.unwrap_or(f.render);
                    stage.same = None;
                    stage.clean = render::frame(&clean, &mut mem, w, h);
                }
                let b = match small { Some((w, h)) => render::frame(&stage, &mut mem, w, h), None => scale::resize(&render::frame(&stage, &mut mem, f.render.0, f.render.1), f.render.0, f.render.1, f.size.0, f.size.1, f.sharp) };
                if o.write_all(&b).is_err() { return }
            }
        }
        x => json::fail("command", &format!("\"{x}\" is not known: use frames, check, boxes, build or info")),
    }
}
