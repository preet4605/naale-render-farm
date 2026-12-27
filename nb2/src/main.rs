//! naale <start> <end> <w> <h> [step]  -> raw RGB24 frames on stdout. Textures from ./assets next to CWD or $NAALE_ASSETS.
mod m;mod scene;mod render;mod poses;mod shots;
use std::io::Write;
fn main(){let a:Vec<String>=std::env::args().collect();let n=|i:usize,d:usize|a.get(i).map(|s|s.parse().expect("number")).unwrap_or(d);let(s,e,w,h,st)=(n(1,0),n(2,1),n(3,360),n(4,640),n(5,1).max(1));
 let dir=std::env::var("NAALE_ASSETS").unwrap_or("assets".into());let ax=render::Assets::load(&dir);let o=std::io::stdout();let mut o=o.lock();let mut f=s;while f<e{let b=render::frame(&shots::state(f as i32),&ax,w,h);if o.write_all(&b).is_err(){return}f+=st;}}
