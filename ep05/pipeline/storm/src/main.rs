mod engine;
mod m;

use engine::{Mat, View, World};
use m::*;
use std::io::{self, BufWriter, Write};

#[derive(Clone, Copy)]
struct CamRow {
    frame: i32,
    eye: V,
    tgt: V,
    fov: f32,
    roll: f32,
}

fn load_camera(path: &str) -> Vec<CamRow> {
    let txt = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("failed to read camera table {path}: {e}"));
    let mut rows = Vec::new();
    for line in txt.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let p: Vec<f32> = line
            .split_whitespace()
            .filter_map(|s| s.parse::<f32>().ok())
            .collect();
        if p.len() >= 9 {
            rows.push(CamRow {
                frame: p[0] as i32,
                eye: v(p[1], p[2], p[3]),
                tgt: v(p[4], p[5], p[6]),
                fov: p[7],
                roll: p[8],
            });
        }
    }
    rows
}

fn flash_envelope(time: f32, start_frame: i32) -> f32 {
    let df_i = time.floor() as i32 - start_frame;
    if df_i < 0 || df_i >= 14 {
        0.0
    } else if df_i < 2 {
        1.0
    } else if df_i < 4 {
        0.35
    } else if df_i < 6 {
        0.92
    } else {
        // 8 frames of continuous decay (df >= 6)
        let t = (time - start_frame as f32 - 6.0) / 8.0;
        (1.0 - t) * (1.0 - t) * 0.85
    }
}

fn flash_strength(time: f32) -> f32 {
    // 0.50 s (f=12): far, weak; 2.60 s (f=62): medium; 3.30 s (f=79): strong
    let f1 = flash_envelope(time, 12) * 0.38;
    let f2 = flash_envelope(time, 62) * 0.68;
    let f3 = flash_envelope(time, 79) * 1.00;
    f1.max(f2).max(f3)
}

fn write_flash_json(path: &str, n_frames: usize) {
    let vals: Vec<String> = (0..n_frames)
        .map(|f| format!("{:.4}", flash_strength(f as f32)))
        .collect();
    let json = format!("[{}]\n", vals.join(", "));
    let _ = std::fs::write(path, json);
}

#[inline(always)]
fn cam_basis(c: &CamRow) -> (V, V, V, f32) {
    let f = (c.tgt - c.eye).norm();
    let r0 = f.cross(v(0., 0., 1.)).norm();
    let u0 = r0.cross(f);
    // Sculta roll convention is opposite sign to engine.rs
    let (sn, cs) = (-c.roll).to_radians().sin_cos();
    let r = r0 * cs + u0 * sn;
    let u = u0 * cs - r0 * sn;
    let th = (c.fov.to_radians() * 0.5).tan();
    (f, r, u, th)
}

#[inline(always)]
fn lin_to_srgb_u8(x: f32) -> u8 {
    let x = x.clamp(0.0, 1.0);
    let s = if x <= 0.0031308 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    };
    (s.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

// --- Camera Test World (5 bright spheres) ---
struct CamTestWorld;
const TEST_SPHERES: [(V, V); 5] = [
    (v(0.0, 0.0, 0.1), v(1.0, 0.0, 0.0)),
    (v(-1.5, 1.0, 1.8), v(0.0, 1.0, 0.0)),
    (v(1.5, 2.0, 2.5), v(0.0, 0.0, 1.0)),
    (v(-3.0, 6.0, 4.0), v(1.0, 1.0, 0.0)),
    (v(3.0, 10.0, 1.0), v(1.0, 0.0, 1.0)),
];

impl World for CamTestWorld {
    fn map(&self, p: V) -> (f32, u8) {
        let mut best = (1e9f32, 0u8);
        for (i, (c, _)) in TEST_SPHERES.iter().enumerate() {
            let d = (p - *c).len() - 0.05;
            if d < best.0 {
                best = (d, (i + 1) as u8);
            }
        }
        best
    }
    fn mat(&self, _p: V, _n: V, m: u8) -> Mat {
        let col = if m >= 1 && m <= 5 {
            TEST_SPHERES[(m - 1) as usize].1
        } else {
            v(0., 0., 0.)
        };
        Mat {
            a: col,
            ro: 1.0,
            sp: 0.0,
            e: col * 5.0,
            refl: 0.0,
        }
    }
    fn sky(&self, _d: V) -> V {
        v(0., 0., 0.)
    }
}

// --- Full-sky World-Space Storm (Z-up) ---
#[inline(always)]
fn tri_wave(x: f32) -> f32 {
    let f = x - x.floor();
    if f < 0.5 { f * 4.0 - 1.0 } else { 3.0 - f * 4.0 }
}

fn bolt_eval(d: V, base_az: f32, z_top: f32, z_bot: f32, seed: f32, strength: f32, branch: bool) -> (f32, f32) {
    if strength <= 0.001 || d.2 < z_bot - 0.08 || d.2 > z_top + 0.08 {
        return (0.0, 0.0);
    }
    let d_az = d.0.atan2(d.1); // 0 along +Y, +right along +X
    let jag = 0.030 * tri_wave(d.2 * 11.0 + seed * 1.7)
        + 0.015 * tri_wave(d.2 * 27.0 + seed * 3.1)
        + 0.008 * tri_wave(d.2 * 53.0 + seed * 5.3);
    let mut da = (d_az - (base_az + jag)).abs();
    if da > std::f32::consts::PI {
        da = std::f32::consts::TAU - da;
    }
    let span = ss(z_bot - 0.04, z_bot + 0.04, d.2) * ss(z_top + 0.04, z_top - 0.04, d.2);
    let core = ss(0.0055, 0.0, da) * span;
    let halo = (-da * 16.0).exp() * span * 0.48;

    // Two secondary branches
    let mut b_core = 0.0f32;
    let mut b_halo = 0.0f32;
    if branch {
        for (bi, (z0, dir, len)) in [(z_top * 0.68 + z_bot * 0.32, 1.0f32, 0.22f32), (z_top * 0.45 + z_bot * 0.55, -1.0f32, 0.16f32)].iter().enumerate() {
            if d.2 <= *z0 && d.2 >= z0 - len {
                let u = (z0 - d.2) / len;
                let b_az = base_az + jag + dir * u * 0.14 + 0.012 * tri_wave(d.2 * 31.0 + seed + bi as f32 * 4.0);
                let mut dba = (d_az - b_az).abs();
                if dba > std::f32::consts::PI {
                    dba = std::f32::consts::TAU - dba;
                }
                let bf = ss(1.0, 0.0, u);
                b_core += ss(0.0038, 0.0, dba) * bf * 0.75;
                b_halo += (-dba * 22.0).exp() * bf * 0.22;
            }
        }
    }
    ((core + b_core) * strength, (halo + b_halo) * strength)
}

fn storm_sky(d: V, ft: f32, time: f32) -> V {
    let dir = d.norm();
    let elev = dir.2; // Z-up

    // Domain-warped fbm clouds in 3 depth layers drifting at different speeds
    let scale_h = 1.0 / (elev.max(0.08) + 0.34);
    let p_base = v(dir.0 * scale_h, dir.1 * scale_h, elev * 1.4);

    // Layer 0 (deep, slow)
    let q0 = p_base * 0.72 + v(ft * 0.025, -ft * 0.012, 0.0);
    let w0 = v(fbm(q0, 3), fbm(q0 + v(4.2, 1.9, 2.7), 3), 0.0);
    let c0 = fbm(q0 + w0 * 1.15, 4);

    // Layer 1 (mid, medium drift)
    let q1 = p_base * 1.45 + v(ft * 0.075, -ft * 0.030, 3.1);
    let w1 = v(fbm(q1, 3), fbm(q1 + v(2.3, 6.7, 1.1), 3), 0.0);
    let c1 = fbm(q1 + w1 * 0.95, 4);

    // Layer 2 (high/near wispy, faster)
    let q2 = p_base * 2.75 + v(ft * 0.14, -ft * 0.045, 7.4);
    let c2 = fbm(q2 + w1 * 0.45, 3);

    let cloud_d = (c0 * 0.50 + c1 * 0.35 + c2 * 0.15).clamp(0.0, 1.0);

    // Palette from spec matched to approved Sculta sky brightness without clipping
    let indigo = v(0.010, 0.006, 0.028);
    let violet = v(0.16, 0.05, 0.42);
    let magenta = v(0.55, 0.10, 0.45);

    // Rich contrast between dark storm troughs and luminous violet cloud decks
    let mut col = mixv(indigo, violet, ss(0.28, 0.72, cloud_d));
    // Secondary deeper ridge lift so mid-sky stays visibly purple and alive
    col += v(0.045, 0.012, 0.14) * ss(0.32, 0.68, c0) * ss(-0.15, 0.45, elev);
    // Thin magenta edges along mid/high cloud ridges
    let edge = ss(0.49, 0.57, c1) * (1.0 - ss(0.58, 0.68, c1));
    let edge2 = ss(0.52, 0.59, c2) * (1.0 - ss(0.60, 0.68, c2));
    col += magenta * ((edge * 0.42 + edge2 * 0.25) * (0.35 + 0.65 * ss(-0.1, 0.5, elev)));

    // Night contrast: deep troughs, only the cloud ridges stay violet
    let ridge = ss(0.40, 0.66, c0 * 0.45 + c1 * 0.40 + c2 * 0.15);
    let fine = fbm(v(dir.0 * 7.0 + w1.0 * 2.2 + ft * 0.10, dir.1 * 7.0 + w1.1 * 2.2, dir.2 * 9.0), 5);
    let low = 0.22 + 0.78 * ss(-0.12, 0.30, elev);
    col = col * ((0.06 + 0.40 * ridge) * (0.45 + 1.10 * ss(0.30, 0.70, fine)) * low);

    // One torn bright opening in direction (0.12, 0.80, 0.55)
    let tear_dir = v(0.12, 0.80, 0.55).norm();
    let tear_dot = dir.dot(tear_dir);
    let tear_warp = (c1 - 0.5) * 0.08 + (c2 - 0.5) * 0.04;
    let tear_core = ss(0.92, 0.992, tear_dot + tear_warp);
    let tear_glow = ss(0.76, 0.98, tear_dot + tear_warp * 0.5);
    col += v(0.24, 0.10, 0.44) * (tear_glow * (0.05 + 0.20 * ridge));
    col += v(0.58, 0.36, 0.72) * (tear_core * (0.10 + 0.32 * ridge));

    // Subtle horizon glow so bridge silhouette separates cleanly
    let hor = (-((elev - 0.03) * 6.0).powi(2)).exp();
    col += v(0.035, 0.012, 0.095) * hor;

    // Slight darkening below horizon
    let below = ss(0.04, -0.35, elev);
    col = mixv(col, indigo * 1.15, below * 0.65);

    // Lightning bolts + localized cloud illumination:
    // 0.50 s (f=12): far, weak
    let s1 = flash_envelope(time, 12) * 0.38;
    let (bc1, bh1) = bolt_eval(dir, 0.30, 0.65, 0.14, 1.1, s1, false);
    // 2.60 s (f=62): medium
    let s2 = flash_envelope(time, 62) * 0.68;
    let (bc2, bh2) = bolt_eval(dir, -0.22, 0.72, 0.08, 2.7, s2, true);
    // 3.30 s (f=79): strong, behind the ant
    let s3 = flash_envelope(time, 79) * 1.00;
    let (bc3, bh3) = bolt_eval(dir, -0.05, 0.82, 0.20, 4.3, s3, true);

    let bolt_core = bc1 + bc2 + bc3;
    let bolt_halo = bh1 + bh2 + bh3;
    let flash_all = s1.max(s2).max(s3);
    let flash_dir = if s3 >= s2 && s3 >= s1 {
        v(-0.05, 0.92, 0.38).norm()
    } else if s2 >= s1 {
        v(-0.22, 0.92, 0.32).norm()
    } else {
        v(0.30, 0.90, 0.30).norm()
    };
    let cloud_glow = ss(0.62, 0.985, dir.dot(flash_dir)) * (0.30 + 0.70 * ss(0.25, 0.78, cloud_d));
    col += v(0.26, 0.14, 0.56) * (cloud_glow * flash_all * 0.55);
    col += v(0.55, 0.30, 0.95) * (bolt_halo * 0.55);
    col += v(1.35, 1.25, 1.85) * bolt_core;

    // Soft shoulder rolloff so bright bolts stay crisp without flattening the sky
    col = v(
        col.0 / (1.0 + col.0 * 0.45),
        col.1 / (1.0 + col.1 * 0.45),
        col.2 / (1.0 + col.2 * 0.45),
    );
    col
}

// --- FX Layer: Low ground smoke + 60 drifting embers/dust ---
struct Ember {
    p: V,
    r: f32,
    c: V,
    a: f32,
}

fn build_embers(ft: f32) -> Vec<Ember> {
    let mut out = Vec::with_capacity(60);
    for i in 0..60 {
        let h1 = hash(i, 11, 1);
        let h2 = hash(i, 23, 2);
        let h3 = hash(i, 37, 3);
        let h4 = hash(i, 41, 4);
        let h5 = hash(i, 59, 5);
        // Drift generally from right to left (-X) with gentle swirl
        let speed = 0.25 + 0.65 * h4;
        let x = ((h1 * 8.0 - 4.0) - ft * speed).rem_euclid(8.0) - 4.0;
        let y = if i < 12 {
            // Near lens: larger, blurred bokeh dust/embers
            -2.4 + h2 * 2.2
        } else {
            -1.4 + h2 * 6.8
        };
        let z = 0.12 + h3 * 3.2 + 0.18 * (ft * (0.7 + h5) + h1 * 6.28).sin();
        let is_ember = h5 > 0.32;
        let r = if i < 12 {
            0.022 + 0.030 * h4
        } else {
            0.006 + 0.011 * h4
        };
        let (c, a) = if is_ember {
            let col = mixv(v(1.0, 0.34, 0.08), v(1.0, 0.72, 0.32), h3);
            (col * if i < 12 { 1.15 } else { 1.8 }, if i < 12 { 0.45 } else { 0.85 })
        } else {
            (v(0.55, 0.38, 0.85) * 0.8, if i < 12 { 0.25 } else { 0.45 })
        };
        out.push(Ember { p: v(x, y, z), r, c, a });
    }
    out
}

fn smoke_density(p: V, ft: f32) -> f32 {
    // Low ground smoke 0-0.6 m high between y=-1.5 and y=3.0
    if p.2 < -0.05 || p.2 > 0.85 || p.1 < -1.8 || p.1 > 3.6 || p.0.abs() > 4.5 {
        return 0.0;
    }
    let vy = ss(-1.6, -0.8, p.1) * ss(3.4, 2.3, p.1);
    let vz = ss(-0.02, 0.08, p.2) * ss(0.68, 0.18, p.2);
    let vx = ss(4.2, 2.0, p.0.abs());
    // Drift from right to left (-X) with sharper wispy billows
    let q = v(p.0 * 1.05 + ft * 0.65, p.1 * 1.15 + ft * 0.10, p.2 * 2.6);
    let n = fbm(q, 3);
    let base = ss(0.42, 0.78, n) * vy * vz * vx * 0.58;

    // Push burst at ledge y=2.6 at 2.60 s and 3.30 s rolling outward
    let mut burst = 0.0f32;
    for t0 in [2.60f32, 3.30f32] {
        let dt = ft - t0;
        if dt >= 0.0 && dt < 1.2 {
            let rad = 0.35 + dt * 2.4;
            let dx = p.0;
            let dy = p.1 - 2.6;
            let dist = (dx * dx + dy * dy).sqrt();
            let ring = (-(dist - rad).powi(2) / (0.35 + dt * 0.6)).exp();
            let env = ss(0.0, 0.08, dt) * ss(1.2, 0.25, dt);
            let hz = ss(0.0, 0.06, p.2) * ss(0.78, 0.15, p.2);
            burst += ring * env * hz * (0.45 + 0.55 * n) * 0.95;
        }
    }
    (base + burst).clamp(0.0, 1.0)
}

fn render_back(c: &CamRow, wd: usize, ht: usize, ft: f32, time: f32) -> Vec<u8> {
    let (f, r, u, th) = cam_basis(c);
    let asp = wd as f32 / ht as f32;
    let mut out = vec![0u8; wd * ht * 3];
    for y in 0..ht {
        let sy = (1.0 - (y as f32 + 0.5) / ht as f32 * 2.0) * th;
        for x in 0..wd {
            let sx = ((x as f32 + 0.5) / wd as f32 * 2.0 - 1.0) * th * asp;
            let d = (f + r * sx + u * sy).norm();
            let col = storm_sky(d, ft, time);
            let i = (y * wd + x) * 3;
            out[i] = lin_to_srgb_u8(col.0);
            out[i + 1] = lin_to_srgb_u8(col.1);
            out[i + 2] = lin_to_srgb_u8(col.2);
        }
    }
    out
}

fn render_fx(c: &CamRow, wd: usize, ht: usize, ft: f32, time: f32, frame: i32) -> Vec<u8> {
    let (f, r, u, th) = cam_basis(c);
    let asp = wd as f32 / ht as f32;
    let n = wd * ht;
    let mut rgb = vec![v(0., 0., 0.); n];
    let mut alpha = vec![0f32; n];

    let flash = flash_strength(time);
    let smoke_col = mixv(v(0.20, 0.12, 0.36), v(0.65, 0.48, 0.98), flash * 0.75);

    // Analytic low ground smoke raymarch (fast: intersect z in [0, 0.85])
    let n_steps = 12;
    for y in 0..ht {
        let sy = (1.0 - (y as f32 + 0.5) / ht as f32 * 2.0) * th;
        for x in 0..wd {
            let sx = ((x as f32 + 0.5) / wd as f32 * 2.0 - 1.0) * th * asp;
            let d = (f + r * sx + u * sy).norm();
            let (mut ta, mut tb) = (0.25f32, 9.5f32);
            if d.2.abs() > 1e-4 {
                let t0 = (0.0 - c.eye.2) / d.2;
                let t1 = (0.85 - c.eye.2) / d.2;
                ta = ta.max(t0.min(t1));
                tb = tb.min(t0.max(t1));
            } else if c.eye.2 < 0.0 || c.eye.2 > 0.85 {
                continue;
            }
            if tb <= ta {
                continue;
            }
            let st = (tb - ta) / n_steps as f32;
            let j = hash(x as i32, y as i32, frame) * 0.9;
            let mut tr = 1.0f32;
            for i in 0..n_steps {
                let p = c.eye + d * (ta + st * (i as f32 + j));
                let den = smoke_density(p, ft);
                if den <= 0.005 {
                    continue;
                }
                let ab = 1.0 - (-den * st * 0.42).exp();
                tr *= 1.0 - ab;
                if tr < 0.08 {
                    break;
                }
            }
            let a = (1.0 - tr).clamp(0.0, 0.85);
            let idx = y * wd + x;
            rgb[idx] = smoke_col * a; // premultiplied
            alpha[idx] = a;
        }
    }

    // 60 drifting embers and dust grains projected onto the FX layer
    let embers = build_embers(ft);
    for e in &embers {
        let d = e.p - c.eye;
        let z = d.dot(f);
        if z < 0.15 {
            continue;
        }
        let sx = (d.dot(r) / (z * th * asp) * 0.5 + 0.5) * wd as f32;
        let sy = (0.5 - d.dot(u) / (z * th) * 0.5) * ht as f32;
        let r_px = (e.r / (z * th) * 0.5 * ht as f32).clamp(1.2, 34.0);
        let re = (r_px * 2.2).ceil() as i32;
        for py in (sy as i32 - re).max(0)..(sy as i32 + re + 1).min(ht as i32) {
            for px in (sx as i32 - re).max(0)..(sx as i32 + re + 1).min(wd as i32) {
                let dx = px as f32 - sx;
                let dy = py as f32 - sy;
                let dd = (dx * dx + dy * dy) / (r_px * r_px);
                if dd > 4.5 {
                    continue;
                }
                let w = (-dd * 1.35).exp() * e.a;
                let idx = py as usize * wd + px as usize;
                // Additive glow for embers (premultiplied)
                rgb[idx] += e.c * w;
                alpha[idx] = (alpha[idx] + w * 0.5).clamp(0.0, 1.0);
            }
        }
    }

    let mut out = vec![0u8; n * 4];
    for i in 0..n {
        out[i * 4] = lin_to_srgb_u8(rgb[i].0);
        out[i * 4 + 1] = lin_to_srgb_u8(rgb[i].1);
        out[i * 4 + 2] = lin_to_srgb_u8(rgb[i].2);
        out[i * 4 + 3] = (alpha[i].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 6 {
        eprintln!("usage: storm <start> <end> <width> <height> <back|fx|camtest> [camera.txt] [flash.json]");
        std::process::exit(2);
    }
    let start: f64 = args[1].parse().expect("start");
    let end: f64 = args[2].parse().expect("end");
    if !start.is_finite() || !end.is_finite() || start < 0.0 || end < start {
        eprintln!("invalid time range: start={start} end={end}");
        std::process::exit(2);
    }
    let times: Vec<f64> = if start.fract() == 0.0 {
        if end.fract() != 0.0 {
            eprintln!("when start is whole, end must be whole (got start={start}, end={end})");
            std::process::exit(2);
        }
        ((start as usize)..=(end as usize)).map(|f| f as f64).collect()
    } else {
        if end != start {
            eprintln!("when start is fractional, end must equal start (got start={start}, end={end})");
            std::process::exit(2);
        }
        vec![start]
    };
    let wd: usize = args[3].parse().expect("width");
    let ht: usize = args[4].parse().expect("height");
    let layer = args[5].as_str();
    let cam_path = args.get(6).map(|s| s.as_str()).unwrap_or("camera.txt");
    let flash_path = args.get(7).map(|s| s.as_str()).unwrap_or("flash.json");

    let cams = load_camera(cam_path);
    write_flash_json(flash_path, cams.len());

    let stdout = io::stdout();
    let mut w = BufWriter::new(stdout.lock());

    for t in times {
        let f = t.floor() as usize;
        let c = cams[f.min(cams.len() - 1)];
        let ft = (t / 24.0) as f32;
        let tf = t as f32;
        let fi = f as i32;
        let bytes = match layer {
            "back" => render_back(&c, wd, ht, ft, tf),
            "fx" => render_fx(&c, wd, ht, ft, tf, fi),
            "camtest" => {
                let view = View {
                    cam: c.eye,
                    tgt: c.tgt,
                    fov: c.fov,
                    roll: -c.roll,
                    focus: (c.tgt - c.eye).len(),
                    dof: 0.0,
                    amb: v(0.0, 0.0, 0.0),
                    exposure: 1.0,
                    fade: 0.0,
                    tmax: 40.0,
                    frame: fi,
                    lights: vec![],
                    parts: vec![],
                };
                engine::frame(&CamTestWorld, &view, wd, ht)
            }
            _ => {
                eprintln!("unknown layer: {layer}");
                std::process::exit(2);
            }
        };
        w.write_all(&bytes).expect("write stdout");
    }
    w.flush().expect("flush stdout");
}
