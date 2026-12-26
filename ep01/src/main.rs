#![allow(dead_code)]
//! ep01 <start> <end> <w> <h> [step] -> raw RGB24 frames on stdout.
mod antman;
mod engine;
mod m;
mod set_a;
mod set_b;
mod set_c;
mod set_d;
mod set_e;
mod set_f;
mod shots;

use std::io::Write;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n = |i: usize, d: usize| a.get(i).map(|s| s.parse().expect("number")).unwrap_or(d);
    let (s, e, w, h, st) = (n(1, 0), n(2, 1), n(3, 360), n(4, 640), n(5, 1).max(1));
    let out = std::io::stdout();
    let mut out = out.lock();
    let mut f = s;
    while f < e {
        let bytes = shots::render_frame(f as i32, w, h);
        if out.write_all(&bytes).is_err() {
            return;
        }
        f += st;
    }
}
