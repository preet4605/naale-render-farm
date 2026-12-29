//! Seven camera-matched procedural effects for Episode 2 (world metres, Z up).
//! Output buffers are RGBA, sRGB-encoded, STRAIGHT (non-premultiplied) alpha, top row first.

use crate::m::*;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::sync::atomic::{AtomicUsize, Ordering};

#[path = "duel.rs"]
pub(crate) mod duel;

#[path = "story.rs"]
pub(crate) mod story;

#[path = "arena.rs"]
pub(crate) mod arena;

pub const EFFECTS: [&str; 21] = [
    "crimson_sky",
    "white_dissolve",
    "air_crack",
    "dome_glow",
    "forge_heat",
    "hologram",
    "kang_eyes",
    "atmos",
    "beam",
    "shock",
    "burst",
    "river",
    "lightfall",
    "ghostrush",
    "arena",
    "sandwall",
    "spray",
    "prints",
    "star",
    "glass",
    "dummy",
];

#[derive(Clone, Copy, Debug)]
pub struct CamRow {
    pub frame: i32,
    pub eye: V,
    pub tgt: V,
    pub fov: f32,
    pub roll: f32,
}

/// Camera basis matching `sculta-ep02/hybrid/storm/src/main.rs` exactly.
#[inline(always)]
pub fn cam_basis(c: &CamRow) -> (V, V, V, f32) {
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
pub fn lin_to_srgb_u8(x: f32) -> u8 {
    let x = x.clamp(0.0, 1.0);
    let s = if x <= 0.0031308 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    };
    (s.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

#[inline(always)]
fn rolloff(c: V, k: f32) -> V {
    v(
        c.0 / (1.0 + c.0.max(0.0) * k),
        c.1 / (1.0 + c.1.max(0.0) * k),
        c.2 / (1.0 + c.2.max(0.0) * k),
    )
}

#[inline(always)]
pub(crate) fn premul_to_straight_rgba(pm: V, a: f32) -> [u8; 4] {
    // Glow stronger than its alpha would clip per channel and shift hue: raise alpha,
    // and scale colour only when the light itself exceeds full white.
    let peak = pm.0.max(pm.1).max(pm.2).max(0.0);
    let alpha = a.max(peak).clamp(0.0, 1.0);
    let pm = if peak > 1.0 { mixv(pm * (1.0 / peak), v(1.0, 1.0, 1.0), ss(1.0, 3.0, peak) * 0.6) } else { pm };
    if alpha <= 1.0 / 510.0 {
        return [0, 0, 0, 0];
    }
    let straight = pm * (1.0 / alpha);
    [
        lin_to_srgb_u8(straight.0),
        lin_to_srgb_u8(straight.1),
        lin_to_srgb_u8(straight.2),
        (alpha * 255.0 + 0.5) as u8,
    ]
}

#[inline(always)]
fn opaque_rgba(c: V) -> [u8; 4] {
    [
        lin_to_srgb_u8(c.0),
        lin_to_srgb_u8(c.1),
        lin_to_srgb_u8(c.2),
        255,
    ]
}

#[inline(always)]
fn thread_count() -> usize {
    std::thread::available_parallelism()
        .map(|x| x.get())
        .unwrap_or(2)
        .min(3)
}

/// Fast 2D noise helper for screen-plane and dome details (avoids full 3D lookups where 2D suffices).
#[inline(always)]
pub(crate) fn noise2(x: f32, y: f32, z: i32) -> f32 {
    let fx = x.floor();
    let fy = y.floor();
    let ix = fx as i32;
    let iy = fy as i32;
    let u = x - fx;
    let w = y - fy;
    let su = u * u * (3.0 - 2.0 * u);
    let sw = w * w * (3.0 - 2.0 * w);
    let h00 = hash(ix, iy, z);
    let h10 = hash(ix + 1, iy, z);
    let h01 = hash(ix, iy + 1, z);
    let h11 = hash(ix + 1, iy + 1, z);
    mix(mix(h00, h10, su), mix(h01, h11, su), sw)
}

#[inline(always)]
pub(crate) fn fbm2(mut x: f32, mut y: f32, z: i32, oct: i32) -> f32 {
    let mut a = 0.5;
    let mut s = 0.0;
    let mut norm = 0.0;
    for i in 0..oct {
        s += a * noise2(x, y, z + i * 17);
        norm += a;
        let nx = x * 2.03 + 3.1;
        let ny = y * 2.01 + 1.7;
        x = nx;
        y = ny;
        a *= 0.5;
    }
    s / norm.max(1e-6)
}

// =============================================================================
// Parameter animation & validation
// =============================================================================

#[derive(Clone, Debug)]
pub enum ParamVal {
    Scalar(Vec<(f32, f32)>),
    Vec3(Vec<(f32, V)>),
}

impl ParamVal {
    pub fn scalar_at(&self, frame: f32) -> f32 {
        match self {
            ParamVal::Scalar(keys) => eval_scalar(keys, frame),
            _ => 0.0,
        }
    }

    pub fn vec3_at(&self, frame: f32) -> V {
        match self {
            ParamVal::Vec3(keys) => eval_vec3(keys, frame),
            _ => v(0.0, 0.0, 0.0),
        }
    }
}

fn eval_scalar(keys: &[(f32, f32)], frame: f32) -> f32 {
    if keys.is_empty() {
        return 0.0;
    }
    if keys.len() == 1 || frame <= keys[0].0 {
        return keys[0].1;
    }
    if frame >= keys[keys.len() - 1].0 {
        return keys[keys.len() - 1].1;
    }
    for w in keys.windows(2) {
        let (f0, v0) = w[0];
        let (f1, v1) = w[1];
        if frame >= f0 && frame <= f1 {
            let t = ss(f0, f1, frame);
            return mix(v0, v1, t);
        }
    }
    keys[keys.len() - 1].1
}

fn eval_vec3(keys: &[(f32, V)], frame: f32) -> V {
    if keys.is_empty() {
        return v(0.0, 0.0, 0.0);
    }
    if keys.len() == 1 || frame <= keys[0].0 {
        return keys[0].1;
    }
    if frame >= keys[keys.len() - 1].0 {
        return keys[keys.len() - 1].1;
    }
    for w in keys.windows(2) {
        let (f0, v0) = w[0];
        let (f1, v1) = w[1];
        if frame >= f0 && frame <= f1 {
            let t = ss(f0, f1, frame);
            return mixv(v0, v1, t);
        }
    }
    keys[keys.len() - 1].1
}

#[derive(Clone, Debug, Default)]
pub struct Params {
    map: HashMap<String, ParamVal>,
}

impl Params {
    pub fn scalar(&self, key: &str, default: f32, frame: f32) -> f32 {
        self.map
            .get(key)
            .map(|p| p.scalar_at(frame))
            .unwrap_or(default)
    }

    pub fn vec3(&self, key: &str, default: V, frame: f32) -> V {
        self.map
            .get(key)
            .map(|p| p.vec3_at(frame))
            .unwrap_or(default)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyKind {
    Scalar,
    Vec3,
}

fn key_schema(effect: &str, key: &str) -> Option<KeyKind> {
    match (effect, key) {
        ("crimson_sky", "tear")
        | ("crimson_sky", "white")
        | ("crimson_sky", "speed")
        | ("crimson_sky", "seed")
        | ("crimson_sky", "green")
        | ("crimson_sky", "strike") => Some(KeyKind::Scalar),

        ("white_dissolve", "distance")
        | ("white_dissolve", "edge")
        | ("white_dissolve", "opacity")
        | ("white_dissolve", "seed") => Some(KeyKind::Scalar),
        ("white_dissolve", "origin") | ("white_dissolve", "dir") => Some(KeyKind::Vec3),

        ("air_crack", "height")
        | ("air_crack", "open")
        | ("air_crack", "shatter")
        | ("air_crack", "seed") => Some(KeyKind::Scalar),
        ("air_crack", "center") => Some(KeyKind::Vec3),

        ("dome_glow", "radius")
        | ("dome_glow", "grow")
        | ("dome_glow", "hit")
        | ("dome_glow", "seed") => Some(KeyKind::Scalar),
        ("dome_glow", "center") | ("dome_glow", "hit_dir") => Some(KeyKind::Vec3),

        ("forge_heat", "burst") | ("forge_heat", "intensity") | ("forge_heat", "seed") => {
            Some(KeyKind::Scalar)
        }
        ("forge_heat", "center") => Some(KeyKind::Vec3),

        ("hologram", "radius") | ("hologram", "power") | ("hologram", "seed") => {
            Some(KeyKind::Scalar)
        }
        ("hologram", "center") => Some(KeyKind::Vec3),

        ("kang_eyes", "gap")
        | ("kang_eyes", "scale")
        | ("kang_eyes", "open")
        | ("kang_eyes", "look")
        | ("kang_eyes", "seed") => Some(KeyKind::Scalar),
        ("kang_eyes", "center") => Some(KeyKind::Vec3),

        ("atmos", "shafts")
        | ("atmos", "motes")
        | ("atmos", "embers")
        | ("atmos", "haze")
        | ("atmos", "falling")
        | ("atmos", "seed") => Some(KeyKind::Scalar),

        ("beam", "on")
        | ("beam", "width")
        | ("beam", "head")
        | ("beam", "splash")
        | ("beam", "seed") => Some(KeyKind::Scalar),
        ("beam", "from") | ("beam", "to") | ("beam", "color") => Some(KeyKind::Vec3),

        ("shock", "f0")
        | ("shock", "life")
        | ("shock", "radius")
        | ("shock", "strength")
        | ("shock", "dust")
        | ("shock", "seed") => Some(KeyKind::Scalar),
        ("shock", "center") | ("shock", "color") => Some(KeyKind::Vec3),

        ("burst", "f0")
        | ("burst", "life")
        | ("burst", "size")
        | ("burst", "glow")
        | ("burst", "strength")
        | ("burst", "seed") => Some(KeyKind::Scalar),
        ("burst", "center") | ("burst", "dir") => Some(KeyKind::Vec3),

        ("river", "width")
        | ("river", "on")
        | ("river", "fill")
        | ("river", "speed")
        | ("river", "vein")
        | ("river", "sparks")
        | ("river", "seed") => Some(KeyKind::Scalar),
        ("river", "p0")
        | ("river", "p1")
        | ("river", "p2")
        | ("river", "p3")
        | ("river", "p4")
        | ("river", "p5")
        | ("river", "color") => Some(KeyKind::Vec3),

        ("lightfall", "height")
        | ("lightfall", "radius")
        | ("lightfall", "f0")
        | ("lightfall", "life")
        | ("lightfall", "amount")
        | ("lightfall", "rise")
        | ("lightfall", "mode")
        | ("lightfall", "seed") => Some(KeyKind::Scalar),
        ("lightfall", "center") | ("lightfall", "drift") | ("lightfall", "color") => {
            Some(KeyKind::Vec3)
        }

        ("ghostrush", "count")
        | ("ghostrush", "f0")
        | ("ghostrush", "life")
        | ("ghostrush", "spread")
        | ("ghostrush", "size")
        | ("ghostrush", "seed") => Some(KeyKind::Scalar),
        ("ghostrush", "from") | ("ghostrush", "to") | ("ghostrush", "color") => {
            Some(KeyKind::Vec3)
        }

        _ => arena::schema(effect, key).map(|vec| if vec { KeyKind::Vec3 } else { KeyKind::Scalar }),
    }
}

fn parse_vec3_str(s: &str, key: &str, lineno: usize) -> Result<V, String> {
    let parts: Vec<&str> = s.split(',').collect();
    if parts.len() != 3 {
        return Err(format!(
            "line {lineno}: key '{key}' expects 3 comma-separated floats, got '{s}'"
        ));
    }
    let x = parts[0]
        .parse::<f32>()
        .map_err(|_| format!("line {lineno}: invalid float '{}' for '{key}'", parts[0]))?;
    let y = parts[1]
        .parse::<f32>()
        .map_err(|_| format!("line {lineno}: invalid float '{}' for '{key}'", parts[1]))?;
    let z = parts[2]
        .parse::<f32>()
        .map_err(|_| format!("line {lineno}: invalid float '{}' for '{key}'", parts[2]))?;
    if !x.is_finite() || !y.is_finite() || !z.is_finite() {
        return Err(format!("line {lineno}: non-finite value for '{key}'"));
    }
    Ok(v(x, y, z))
}

pub fn parse_params(effect: &str, txt: &str) -> Result<Params, String> {
    if !EFFECTS.contains(&effect) {
        return Err(format!("unknown effect '{effect}'"));
    }
    let mut map = HashMap::new();
    for (idx, raw) in txt.lines().enumerate() {
        let lineno = idx + 1;
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() < 2 {
            return Err(format!("line {lineno}: missing value for key '{}'", tokens[0]));
        }
        let key = tokens[0];
        let kind = key_schema(effect, key)
            .ok_or_else(|| format!("line {lineno}: unknown key '{key}' for effect '{effect}'"))?;
        let vals = &tokens[1..];
        let is_anim = vals.iter().any(|t| t.contains(':'));
        match kind {
            KeyKind::Scalar => {
                if is_anim {
                    let mut keys = Vec::with_capacity(vals.len());
                    let mut prev_f = f32::NEG_INFINITY;
                    for tok in vals {
                        let Some((fs, vs)) = tok.split_once(':') else {
                            return Err(format!(
                                "line {lineno}: mixed static and animated values for '{key}': '{tok}'"
                            ));
                        };
                        let f = fs.parse::<f32>().map_err(|_| {
                            format!("line {lineno}: invalid frame '{fs}' for '{key}'")
                        })?;
                        let val = vs.parse::<f32>().map_err(|_| {
                            format!("line {lineno}: invalid value '{vs}' for '{key}'")
                        })?;
                        if !f.is_finite() || !val.is_finite() {
                            return Err(format!("line {lineno}: non-finite key for '{key}'"));
                        }
                        if f <= prev_f {
                            return Err(format!(
                                "line {lineno}: key frames for '{key}' must be strictly increasing"
                            ));
                        }
                        prev_f = f;
                        keys.push((f, val));
                    }
                    map.insert(key.to_string(), ParamVal::Scalar(keys));
                } else {
                    if vals.len() != 1 {
                        return Err(format!(
                            "line {lineno}: scalar key '{key}' expects 1 value, got {}",
                            vals.len()
                        ));
                    }
                    let val = vals[0].parse::<f32>().map_err(|_| {
                        format!("line {lineno}: invalid float '{}' for '{key}'", vals[0])
                    })?;
                    if !val.is_finite() {
                        return Err(format!("line {lineno}: non-finite value for '{key}'"));
                    }
                    map.insert(key.to_string(), ParamVal::Scalar(vec![(0.0, val)]));
                }
            }
            KeyKind::Vec3 => {
                if is_anim {
                    let mut keys = Vec::with_capacity(vals.len());
                    let mut prev_f = f32::NEG_INFINITY;
                    for tok in vals {
                        let Some((fs, vs)) = tok.split_once(':') else {
                            return Err(format!(
                                "line {lineno}: mixed static and animated values for '{key}': '{tok}'"
                            ));
                        };
                        let f = fs.parse::<f32>().map_err(|_| {
                            format!("line {lineno}: invalid frame '{fs}' for '{key}'")
                        })?;
                        let vv = parse_vec3_str(vs, key, lineno)?;
                        if !f.is_finite() || f <= prev_f {
                            return Err(format!(
                                "line {lineno}: key frames for '{key}' must be strictly increasing"
                            ));
                        }
                        prev_f = f;
                        keys.push((f, vv));
                    }
                    map.insert(key.to_string(), ParamVal::Vec3(keys));
                } else if vals.len() == 1 {
                    let vv = parse_vec3_str(vals[0], key, lineno)?;
                    map.insert(key.to_string(), ParamVal::Vec3(vec![(0.0, vv)]));
                } else if vals.len() == 3 {
                    let x = vals[0].parse::<f32>().map_err(|_| {
                        format!("line {lineno}: invalid float '{}' for '{key}'", vals[0])
                    })?;
                    let y = vals[1].parse::<f32>().map_err(|_| {
                        format!("line {lineno}: invalid float '{}' for '{key}'", vals[1])
                    })?;
                    let z = vals[2].parse::<f32>().map_err(|_| {
                        format!("line {lineno}: invalid float '{}' for '{key}'", vals[2])
                    })?;
                    if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                        return Err(format!("line {lineno}: non-finite value for '{key}'"));
                    }
                    map.insert(key.to_string(), ParamVal::Vec3(vec![(0.0, v(x, y, z))]));
                } else {
                    return Err(format!(
                        "line {lineno}: vec3 key '{key}' expects 'x y z' or 'x,y,z', got {} tokens",
                        vals.len()
                    ));
                }
            }
        }
    }
    Ok(Params { map })
}

// =============================================================================
// Dispatch
// =============================================================================

pub fn render_effect(
    effect: &str,
    cam: &CamRow,
    wd: usize,
    ht: usize,
    time: f64,
    params: &Params,
) -> Result<Vec<u8>, String> {
    let ft = (time / 24.0) as f32;
    let f = time as f32;
    let frame = time.floor() as i32;
    let out = match effect {
        "crimson_sky" => {
            let mut b = render_crimson_sky(cam, wd, ht, ft, f, params);
            // Episode 4: `green` 0..1 turns the same storm into the dark green sky over the castle
            let g = sat(params.scalar("green", 0.0, f));
            if g > 0.0 {
                for q in b.chunks_exact_mut(4) {
                    let (r, gr, bl) = (q[0] as f32, q[1] as f32, q[2] as f32);
                    let k = (r / 255.0).powf(1.7);
                    for (c, n) in [(0usize, 58.0 * k + gr * 0.22), (1, 205.0 * k + gr * 0.25), (2, 112.0 * k + bl * 0.30)] { q[c] = (q[c] as f32 * (1.0 - g) + n.min(255.0) * g + 0.5) as u8 }
                }
            }
            b
        }
        "white_dissolve" => render_white_dissolve(cam, wd, ht, ft, f, params),
        "air_crack" => render_air_crack(cam, wd, ht, ft, f, frame, params),
        "dome_glow" => render_dome_glow(cam, wd, ht, ft, f, params),
        "forge_heat" => render_forge_heat(cam, wd, ht, ft, f, frame, params),
        "hologram" => render_hologram(cam, wd, ht, ft, f, params),
        "kang_eyes" => render_kang_eyes(cam, wd, ht, ft, f, params),
        "atmos" => duel::render_atmos(cam, wd, ht, ft, f, params),
        "beam" => duel::render_beam(cam, wd, ht, ft, f, params),
        "shock" => duel::render_shock(cam, wd, ht, ft, f, params),
        "burst" => duel::render_burst(cam, wd, ht, ft, f, params),
        "river" => story::render_river(cam, wd, ht, ft, f, params),
        "lightfall" => story::render_lightfall(cam, wd, ht, ft, f, params),
        "ghostrush" => story::render_ghostrush(cam, wd, ht, ft, f, params),
        "arena" => arena::render_arena(cam, wd, ht, ft, f, params),
        "sandwall" => arena::render_sandwall(cam, wd, ht, ft, f, params),
        "spray" => arena::render_spray(cam, wd, ht, ft, f, params),
        "prints" => arena::render_prints(cam, wd, ht, ft, f, params),
        "star" => arena::render_star(cam, wd, ht, ft, f, params),
        "glass" => arena::render_glass(cam, wd, ht, ft, f, params),
        "dummy" => arena::render_dummy(cam, wd, ht, ft, f, params),
        _ => return Err(format!("unknown effect '{effect}'")),
    };
    Ok(out)
}

// =============================================================================
// Parallel row helper
// =============================================================================

pub(crate) fn render_rows<F>(wd: usize, ht: usize, func: F) -> Vec<u8>
where
    F: Fn(usize, &mut [u8]) + Sync,
{
    let mut out = vec![0u8; wd * ht * 4];
    let nt = thread_count().max(1);
    if nt == 1 || ht < 32 {
        for y in 0..ht {
            func(y, &mut out[y * wd * 4..(y + 1) * wd * 4]);
        }
        return out;
    }
    let next = AtomicUsize::new(0);
    let ptr = out.as_mut_ptr() as usize;
    let row_bytes = wd * 4;
    std::thread::scope(|sc| {
        for _ in 0..nt {
            sc.spawn(|| loop {
                let y = next.fetch_add(1, Ordering::Relaxed);
                if y >= ht {
                    break;
                }
                let row = unsafe {
                    std::slice::from_raw_parts_mut((ptr as *mut u8).add(y * row_bytes), row_bytes)
                };
                func(y, row);
            });
        }
    });
    out
}

/// Project a world point into pixel coordinates (sx, sy, depth_z).
#[inline(always)]
pub(crate) fn project_point(p: V, eye: V, f: V, r: V, u: V, th: f32, asp: f32, wd: usize, ht: usize) -> (f32, f32, f32) {
    let d = p - eye;
    let z = d.dot(f);
    if z <= 1e-4 {
        return (0.0, 0.0, z);
    }
    let sx = (d.dot(r) / (z * th * asp) * 0.5 + 0.5) * wd as f32;
    let sy = (0.5 - d.dot(u) / (z * th) * 0.5) * ht as f32;
    (sx, sy, z)
}

// =============================================================================
// 1. CRIMSON SKY (opaque background)
// =============================================================================

#[derive(Clone, Copy)]
struct SkyFracture {
    az: f32,
    z_bot: f32,
    z_top: f32,
    width: f32,
    seed: f32,
    lean: f32,
}

fn eval_sky_fracture(d: V, fr: &SkyFracture, tear: f32, ft: f32) -> (f32, f32, f32) {
    if d.2 < fr.z_bot - 0.12 || d.2 > fr.z_top + 0.14 {
        return (0.0, 0.0, 0.0);
    }
    let d_az = d.0.atan2(d.1);
    let elev = d.2;
    let span_t = ((elev - fr.z_bot) / (fr.z_top - fr.z_bot).max(0.05)).clamp(0.0, 1.0);
    // Asymmetric, noise-displaced jagged crack (no periodic zig-zag ribbons)
    let n1 = fbm2(elev * 3.6 + fr.seed * 2.7 + ft * 0.015, fr.seed * 5.1, 41, 3) - 0.5;
    let n2 = fbm2(elev * 11.5 + fr.seed * 6.3, fr.seed * 2.9 + 4.1, 59, 3) - 0.5;
    let n3 = noise2(elev * 29.0 + fr.seed * 9.7, fr.seed * 11.3, 71) - 0.5;
    let jag = fr.lean * (span_t - 0.5) * 0.22
        + n1 * 0.16
        + n2 * 0.048
        + n3 * 0.014;

    let mut da = (d_az - (fr.az + jag)).abs();
    if da > PI {
        da = TAU - da;
    }

    let env = ss(fr.z_bot - 0.04, fr.z_bot + 0.10, elev)
        * ss(fr.z_top + 0.10, fr.z_top - 0.12, elev);
    // Pinched/widening crack thickness along height (natural torn sky rift)
    let pinch = 0.45 + 0.95 * ss(0.18, 0.82, fbm2(elev * 5.2 + fr.seed * 3.1, fr.seed * 8.4, 83, 2));
    let w_open = fr.width * (0.22 + 1.15 * tear * tear + 0.42 * tear) * pinch;
    let core = ss(w_open * 1.15, w_open * 0.12, da) * env;
    let inner = (-(da / (w_open * 3.8 + 0.006)).powi(2)).exp() * env;
    let cloud_light = (-(da / (0.075 + 0.14 * tear)).powi(2)).exp() * env;

    // Two angled side forks splitting organically from the main fracture
    let mut b_core = 0.0f32;
    let mut b_inner = 0.0f32;
    let mut b_light = 0.0f32;
    for (bi, (frac, dir_s, len_z)) in [(0.36f32, 1.0f32, 0.20f32), (0.64f32, -1.0f32, 0.16f32)]
        .iter()
        .enumerate()
    {
        let z0 = mix(fr.z_bot, fr.z_top, *frac);
        let z_end = z0 + len_z * if bi == 0 { 1.0 } else { -0.82 };
        let (za, zb) = (z0.min(z_end), z0.max(z_end));
        if elev >= za && elev <= zb {
            let u = ((elev - z0).abs() / len_z).clamp(0.0, 1.0);
            // Smoothstep u at the root so the fork joins seamlessly at the main crack
            let bj = (fbm2(elev * 18.0 + fr.seed, bi as f32 * 7.1 + fr.seed, 97, 2) - 0.5)
                * 0.032
                * ss(0.0, 0.22, u);
            let b_az = fr.az + jag + dir_s * (u * 0.075 + u * u * 0.035) + bj;
            let mut dba = (d_az - b_az).abs();
            if dba > PI {
                dba = TAU - dba;
            }
            let bf = ss(1.0, 0.0, u) * env;
            let bw = w_open * 0.50 * (1.0 - 0.65 * u);
            b_core += ss(bw * 1.1, bw * 0.1, dba) * bf * 0.78;
            b_inner += (-(dba / (bw * 3.0 + 0.004)).powi(2)).exp() * bf * 0.60;
            b_light += (-(dba / (0.045 + 0.08 * tear)).powi(2)).exp() * bf * 0.35;
        }
    }

    (
        (core + b_core).clamp(0.0, 1.5),
        (inner + b_inner).clamp(0.0, 1.5),
        (cloud_light + b_light).clamp(0.0, 1.5),
    )
}

fn render_crimson_sky(cam: &CamRow, wd: usize, ht: usize, ft: f32, frame: f32, params: &Params) -> Vec<u8> {
    let tear = sat(params.scalar("tear", 0.0, frame));
    let white = sat(params.scalar("white", 0.0, frame));
    let speed = params.scalar("speed", 1.0, frame);
    let seed = params.scalar("seed", 1.0, frame);
    let strike = sat(params.scalar("strike", 1.0, frame));
    let sd = (seed * 31.7) as i32;

    let (f, r, u, th) = cam_basis(cam);
    let asp = wd as f32 / ht as f32;
    let t = ft * speed;

    // 6 jagged fractures spanning horizon-to-zenith (3-4 dramatic hero cracks in portrait FOV)
    let fractures = [
        SkyFracture { az: -0.15, z_bot: 0.03, z_top: 0.90, width: 0.0038, seed: seed * 1.1 + 0.3, lean: -0.45 },
        SkyFracture { az: -0.02, z_bot: 0.01, z_top: 0.95, width: 0.0050, seed: seed * 2.3 + 1.4, lean:  0.32 },
        SkyFracture { az:  0.14, z_bot: 0.04, z_top: 0.88, width: 0.0034, seed: seed * 3.7 + 2.8, lean: -0.24 },
        SkyFracture { az: -0.34, z_bot: 0.05, z_top: 0.90, width: 0.0042, seed: seed * 5.1 + 4.1, lean:  0.38 },
        SkyFracture { az:  0.32, z_bot: 0.02, z_top: 0.86, width: 0.0040, seed: seed * 6.9 + 5.6, lean: -0.30 },
        SkyFracture { az:  0.56, z_bot: 0.04, z_top: 0.84, width: 0.0036, seed: seed * 8.3 + 6.9, lean:  0.22 },
    ];

    const PERIODS: [f32; 6] = [17.0, 23.0, 19.0, 29.0, 21.0, 26.0];
    const OFFSETS: [f32; 6] = [0.0, 9.0, 5.0, 14.0, 11.0, 3.0];

    let mut fr_active = fractures;
    let mut fr_e = [1.0f32; 6];
    for i in 0..6 {
        let base = fractures[i];
        let p_len = PERIODS[i];
        let off = OFFSETS[i];
        let ph_total = frame + off;
        let k_raw = (ph_total / p_len).floor();
        let p = ph_total - k_raw * p_len;
        let e_raw = if p < 1.0 {
            1.0
        } else if p < 2.0 {
            0.45
        } else if p < 3.0 {
            1.0
        } else {
            0.12 + 0.88 * (-(p - 3.0) / 4.5).exp()
        };
        let k = mix(0.0, k_raw, strike);
        let e = mix(1.0, e_raw, strike);
        let ki = k_raw as i32;
        let h_az = hash(i as i32, ki, 19);
        let h_lean = hash(i as i32 + 7, ki, 19);
        fr_active[i] = SkyFracture {
            az: base.az + 0.10 * (h_az - 0.5) * strike,
            z_bot: base.z_bot,
            z_top: base.z_top,
            width: base.width * (0.55 + 0.45 * e),
            seed: base.seed + 13.7 * k,
            lean: base.lean * mix(1.0, 0.7 + 0.6 * h_lean, strike),
        };
        fr_e[i] = e;
    }

    render_rows(wd, ht, |y, row| {
        let sy = (1.0 - (y as f32 + 0.5) / ht as f32 * 2.0) * th;
        for x in 0..wd {
            let sx = ((x as f32 + 0.5) / wd as f32 * 2.0 - 1.0) * th * asp;
            let d = (f + r * sx + u * sy).norm();
            let elev = d.2;

            // Smooth dome projection (no derivative kink at elev=0)
            let scale_h = 1.0 / (elev.max(0.0) + 0.30);
            let px = d.0 * scale_h * 1.15;
            let py = d.1 * scale_h * 0.85 + elev * 1.8;

            // 3 parallax torn cloud layers with slow boil
            let q0x = px * 0.85 + t * 0.032;
            let q0y = py * 0.85 - t * 0.015;
            let w0x = fbm2(q0x + 1.3, q0y + 4.7, sd + 11, 3);
            let w0y = fbm2(q0x + 5.2, q0y + 1.9, sd + 29, 3);
            let c0 = fbm2(q0x + (w0x - 0.5) * 1.65, q0y + (w0y - 0.5) * 1.65, sd + 43, 4);

            let q1x = px * 1.95 + t * 0.072 + 7.1;
            let q1y = py * 1.95 - t * 0.030 + 3.4;
            let w1x = fbm2(q1x + 2.4, q1y + 6.1, sd + 59, 3);
            let w1y = fbm2(q1x + 8.3, q1y + 0.9, sd + 73, 3);
            let c1 = fbm2(q1x + (w1x - 0.5) * 1.35, q1y + (w1y - 0.5) * 1.35, sd + 89, 4);

            let q2x = px * 4.20 + t * 0.135 - 3.7;
            let q2y = py * 4.20 - t * 0.052 + 9.2;
            let c2 = fbm2(q2x + (w1x - 0.5) * 0.80, q2y + (w1y - 0.5) * 0.80, sd + 107, 4);

            let cloud_d = (c0 * 0.44 + c1 * 0.36 + c2 * 0.20).clamp(0.0, 1.0);
            let ridge = ss(0.38, 0.72, cloud_d);
            let shred = ss(0.46, 0.62, c1) * (1.0 - ss(0.62, 0.78, c1));
            let wisp = ss(0.52, 0.76, c2);

            // Deep rich crimson-to-orange palette (never peach/rust/flat red)
            let trough = v(0.020, 0.0012, 0.003);
            let mid_crimson = v(0.25, 0.0045, 0.009);
            let bright_red = v(0.46, 0.010, 0.014);
            let torn_orange = v(0.72, 0.045, 0.014);

            let mut col = mixv(trough, mid_crimson, ss(0.22, 0.58, cloud_d));
            col = mixv(col, bright_red, ss(0.52, 0.82, cloud_d) * (0.45 + 0.55 * ss(-0.04, 0.50, elev)));
            col += torn_orange * (shred * 0.34 + wisp * 0.16 * ridge);

            // Fine turbulent breakup for crisp storm texture
            let fine = fbm2(d.0 * 14.0 + (w1x - 0.5) * 2.4 + t * 0.08, d.2 * 15.0 + d.1 * 8.0, sd + 131, 4);
            col = col * (0.50 + 0.96 * ss(0.24, 0.76, fine));

            // Brighter glowing horizon band, deeper brooding zenith
            let hor = (-((elev - 0.03) * 5.8).powi(2)).exp();
            let hor_low = ss(0.62, -0.02, elev);
            col += v(0.42, 0.068, 0.014) * hor * (0.45 + 0.55 * c0);
            col = col * (0.68 + 0.48 * hor_low);

            // Smooth below-horizon crimson fog
            let below = ss(0.02, -0.22, elev);
            col = mixv(col, v(0.095, 0.006, 0.008) * (0.7 + 0.6 * c0), below * 0.78);

            // Jagged white-hot fractures from horizon to zenith
            let mut f_core = 0.0f32;
            let mut f_inner = 0.0f32;
            let mut f_light = 0.0f32;
            if tear > 0.001 {
                for (fr, &e) in fr_active.iter().zip(fr_e.iter()) {
                    let (fc, fi, fl) = eval_sky_fracture(d, fr, tear, t);
                    f_core = (f_core + fc * e).min(1.6);
                    f_inner = (f_inner + fi * e).min(1.5);
                    f_light = (f_light + fl * e).min(1.6);
                }
                let tear_vis = ss(0.0, 0.12, tear);
                let cloud_bounce = (0.20 + 0.98 * ridge) * (0.35 + 0.65 * c1);
                col += v(0.80, 0.075, 0.035) * (f_light * cloud_bounce * tear * 0.68 * tear_vis);
                col += v(1.10, 0.24, 0.10) * (f_inner * tear_vis * (0.32 + 0.68 * tear));
                col += v(2.80, 2.55, 2.20) * (f_core * tear_vis * (0.50 + 0.85 * tear));
            } else {
                for fr in &fractures {
                    let (fc, fi, _) = eval_sky_fracture(d, fr, 0.06, t);
                    col += v(0.28, 0.04, 0.015) * (fc * 0.25 + fi * 0.08);
                }
            }

            // Soft rolloff preserves rich crimson and crisp white-hot fracture cores
            col = rolloff(col, 0.45);

            // Key "white" 0..1 burns the whole sky to soft white from the horizon up
            if white > 0.0001 {
                let burn_n = (fbm2(d.0 * 4.5 + t * 0.12, elev * 4.0 + d.1 * 2.5, sd + 197, 3) - 0.5) * 0.32;
                let burn_h = mix(-0.30, 1.35, white);
                let burn = ss(burn_h + 0.28, burn_h - 0.16, elev + burn_n);
                let rim_w = ss(burn_h + 0.30, burn_h + 0.06, elev + burn_n)
                    * (1.0 - ss(burn_h + 0.04, burn_h - 0.12, elev + burn_n));
                col += v(0.85, 0.36, 0.12) * rim_w * 0.55;
                col = mixv(col, v(0.99, 0.98, 0.96), burn.max(ss(0.82, 1.0, white)));
            }

            let rgba = opaque_rgba(col);
            row[x * 4..x * 4 + 4].copy_from_slice(&rgba);
        }
    })
}

// =============================================================================
// 2. WHITE DISSOLVE (alpha over)
// =============================================================================

struct DissolveFlake {
    sx: f32,
    sy: f32,
    r_px: f32,
    streak_dx: f32,
    streak_dy: f32,
    col: V,
    alpha: f32,
}

fn render_white_dissolve(
    cam: &CamRow,
    wd: usize,
    ht: usize,
    ft: f32,
    frame: f32,
    params: &Params,
) -> Vec<u8> {
    let opacity = sat(params.scalar("opacity", 1.0, frame));
    if opacity <= 0.0005 {
        return vec![0u8; wd * ht * 4];
    }
    let origin = params.vec3("origin", v(0.0, 45.0, 0.0), frame);
    let raw_dir = params.vec3("dir", v(0.0, -1.0, 0.0), frame);
    let dir = if raw_dir.len() > 1e-5 {
        raw_dir.norm()
    } else {
        v(0.0, -1.0, 0.0)
    };
    let distance = params.scalar("distance", 0.0, frame);
    let edge = params.scalar("edge", 2.0, frame).clamp(0.4, 8.0);
    let seed = params.scalar("seed", 1.0, frame);
    let sd = (seed * 53.1) as i32;

    let front_pos = origin + dir * distance;
    let behind_n = -dir; // positive dot means behind the moving front (turned to white)

    let (f, r, u, th) = cam_basis(cam);
    let asp = wd as f32 / ht as f32;

    // Pre-build deterministic flakes and streaks lifting off ahead of the front
    let side = behind_n.cross(v(0.0, 0.0, 1.0));
    let side = if side.len() > 1e-4 {
        side.norm()
    } else {
        v(1.0, 0.0, 0.0)
    };
    let mut flakes = Vec::with_capacity(180);
    for i in 0..180 {
        let h1 = hash(i, 17, sd + 3);
        let h2 = hash(i, 31, sd + 7);
        let h3 = hash(i, 47, sd + 11);
        let h4 = hash(i, 61, sd + 19);
        let h5 = hash(i, 83, sd + 23);

        // Spread laterally across the view, lifting upward & ahead of the front plane
        let lat = (h1 - 0.5) * 26.0;
        let drift = (ft * (0.38 + 0.72 * h4) + h2).fract();
        let ahead = 0.5 + (h2 * 0.65 + drift * 0.85) * 22.0;
        let height = -0.3 + h3 * 7.5 + drift * (4.0 + 7.5 * h5);
        let wp = front_pos + side * lat + dir * ahead + v(0.0, 0.0, height);
        let (sx, sy, z) = project_point(wp, cam.eye, f, r, u, th, asp, wd, ht);
        if z < 0.8 || z > 180.0 {
            continue;
        }
        let world_r = if i < 65 {
            0.12 + 0.28 * h4
        } else {
            0.05 + 0.14 * h3
        };
        let r_px = (world_r / (z * th) * 0.5 * ht as f32).clamp(1.2, 16.0);
        if sx < -r_px * 6.0 || sx > wd as f32 + r_px * 6.0 || sy < -r_px * 8.0 || sy > ht as f32 + r_px * 8.0 {
            continue;
        }
        let tip = wp + v(0.0, 0.0, 0.7 + 1.4 * h4) - dir * (1.2 + 1.8 * h5);
        let (tx, ty, tz) = project_point(tip, cam.eye, f, r, u, th, asp, wd, ht);
        let (sdx, sdy) = if tz > 0.5 {
            (tx - sx, ty - sy)
        } else {
            (0.0, -r_px * 2.5)
        };
        let env = ss(0.0, 0.15, drift) * ss(1.0, 0.25, drift);
        let col = if h5 > 0.45 {
            mixv(v(0.95, 0.16, 0.04), v(1.0, 0.66, 0.16), h3)
        } else {
            v(1.0, 0.98, 0.96)
        };
        flakes.push(DissolveFlake {
            sx,
            sy,
            r_px,
            streak_dx: sdx,
            streak_dy: sdy,
            col,
            alpha: (0.55 + 0.45 * h4) * env * opacity,
        });
    }

    let n = wd * ht;
    let mut pm = vec![v(0.0, 0.0, 0.0); n];
    let mut al = vec![0.0f32; n];

    let nt = thread_count().max(1);
    let next = AtomicUsize::new(0);
    let pm_ptr = pm.as_mut_ptr() as usize;
    let al_ptr = al.as_mut_ptr() as usize;
    std::thread::scope(|sc| {
        for _ in 0..nt {
            sc.spawn(|| loop {
                let y = next.fetch_add(1, Ordering::Relaxed);
                if y >= ht {
                    break;
                }
                let pm_row = unsafe {
                    std::slice::from_raw_parts_mut((pm_ptr as *mut V).add(y * wd), wd)
                };
                let al_row = unsafe {
                    std::slice::from_raw_parts_mut((al_ptr as *mut f32).add(y * wd), wd)
                };
                let sy = (1.0 - (y as f32 + 0.5) / ht as f32 * 2.0) * th;
                let ny_scr = (y as f32 + 0.5) / ht as f32; // 0 top .. 1 bottom
                for x in 0..wd {
                    let sx = ((x as f32 + 0.5) / wd as f32 * 2.0 - 1.0) * th * asp;
                    let nx_scr = (x as f32 + 0.5) / wd as f32;
                    let d = (f + r * sx + u * sy).norm();

                    // Project continuously onto a forward-advancing vertical/ground plane so
                    // there is NO straight horizon cut-off anywhere.
                    let denom = d.dot(behind_n).max(0.08);
                    let d_plane = (front_pos - cam.eye).dot(behind_n);
                    let t_plane = (d_plane / denom).clamp(0.5, 220.0);
                    let p_wall = cam.eye + d * t_plane;
                    let lat_w = p_wall.dot(side);
                    let h_w = p_wall.2;

                    // Multi-scale erosion across the moving frontier (dramatic billowing lace, zero straight line)
                    let n_macro = fbm2(lat_w * 0.095 + 1.7, ft * 0.04 + seed * 0.7, sd + 11, 3);
                    let n_med = fbm2(lat_w * 0.28 + 4.3, ny_scr * 6.5 - ft * 0.08, sd + 37, 4);
                    let n_fine = fbm2(lat_w * 0.88 + 8.1, ny_scr * 18.0 + h_w * 0.12, sd + 61, 4);
                    let n_lace = n_macro * 0.36 + n_med * 0.40 + n_fine * 0.24;

                    // Screen-aligned organic frontier driven by world distance to the front plane
                    let front_ndc_y = if d_plane <= 0.0 {
                        1.35 // camera is already behind the front: fully dissolved
                    } else {
                        let ref_pt = front_pos + side * (nx_scr - 0.5) * 2.0 * edge;
                        let (_, r_sy, rz) = project_point(ref_pt, cam.eye, f, r, u, th, asp, wd, ht);
                        if rz > 0.2 {
                            (r_sy / ht as f32).clamp(-0.2, 1.25)
                        } else {
                            1.25
                        }
                    };
                    // Distance in visual frontier units (lower = behind front = solid white)
                    let edge_span = (0.16 + 0.045 * edge).clamp(0.14, 0.36);
                    let curve = (n_macro - 0.48) * 0.34 + (n_med - 0.48) * 0.22 + (n_fine - 0.5) * 0.09;
                    let s_front = (front_ndc_y + 0.12 + curve - ny_scr) / edge_span;

                    // Solid pure white behind the advancing front
                    let solid = ss(0.18, 0.82, s_front);
                    // Eroded lace wisps extending ahead of the solid sheet
                    let lace_mask = ss(0.36, 0.72, n_med * 0.55 + n_fine * 0.45);
                    let lace_zone = ss(-0.55, 0.45, s_front) * (1.0 - solid);
                    let lace_holes = ss(0.28, 0.62, n_lace) * ss(0.95, 0.20, s_front);
                    let white_a = (solid * (1.0 - lace_holes * 0.32) + lace_zone * lace_mask * 0.88).clamp(0.0, 1.0);

                    // Thin crimson-gold burning rim tracing the eroded edge
                    let rim_band = (-(s_front - 0.06).powi(2) / 0.055).exp();
                    let rim_lace = (-(s_front + 0.24 - (n_fine - 0.5) * 0.4).powi(2) / 0.04).exp() * lace_mask;
                    let rim_break = 0.45 + 0.85 * ss(0.26, 0.74, n_fine * 0.6 + n_med * 0.4);
                    let rim_crimson = v(0.88, 0.065, 0.025);
                    let rim_gold = v(1.0, 0.56, 0.10);
                    let rim_col = mixv(rim_crimson, rim_gold, ss(0.15, 0.85, solid + n_fine * 0.30));
                    let rim_a = ((rim_band + rim_lace * 0.65) * rim_break * 0.95).clamp(0.0, 1.0);

                    let mut out_pm = v(0.99, 0.99, 0.98) * white_a;
                    let mut out_a = white_a;
                    let rim_w = rim_a * (1.0 - solid * 0.82);
                    out_pm = out_pm * (1.0 - rim_w * 0.72) + rim_col * (rim_w * 1.25);
                    out_a = (out_a + rim_w * (1.0 - out_a)).clamp(0.0, 1.0);

                    pm_row[x] = out_pm * opacity;
                    al_row[x] = out_a * opacity;
                }
            });
        }
    });

    // Draw flakes and streaks using continuous segment distance (zero dots)
    for fl in &flakes {
        let ax = fl.sx;
        let ay = fl.sy;
        let bx = fl.sx + fl.streak_dx;
        let by = fl.sy + fl.streak_dy;
        let pad = (fl.r_px * 2.4).ceil();
        let min_x = (ax.min(bx) - pad).floor().max(0.0) as usize;
        let max_x = (ax.max(bx) + pad).ceil().min(wd as f32 - 1.0) as usize;
        let min_y = (ay.min(by) - pad).floor().max(0.0) as usize;
        let max_y = (ay.max(by) + pad).ceil().min(ht as f32 - 1.0) as usize;
        let rr2_base = (fl.r_px * fl.r_px).max(0.5);
        for py in min_y..=max_y {
            for px in min_x..=max_x {
                let (d, t) = seg_dist(px as f32 + 0.5, py as f32 + 0.5, ax, ay, bx, by);
                let rr2 = rr2_base * mix(1.0, 0.25, t);
                let d2 = (d * d) / rr2.max(0.25);
                if d2 > 4.2 {
                    continue;
                }
                let w = (-d2 * 1.5).exp() * fl.alpha * (1.0 - t * 0.65);
                let idx = py * wd + px;
                pm[idx] += fl.col * w;
                al[idx] = (al[idx] + w * 0.90 * (1.0 - al[idx])).clamp(0.0, 1.0);
            }
        }
    }

    let mut out = vec![0u8; n * 4];
    for i in 0..n {
        let rgba = premul_to_straight_rgba(pm[i], al[i]);
        out[i * 4..i * 4 + 4].copy_from_slice(&rgba);
    }
    out
}

// =============================================================================
// 3. AIR CRACK (alpha over)
// =============================================================================

#[inline(always)]
pub(crate) fn seg_dist(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> (f32, f32) {
    let abx = bx - ax;
    let aby = by - ay;
    let apx = px - ax;
    let apy = py - ay;
    let denom = (abx * abx + aby * aby).max(1e-8);
    let t = ((apx * abx + apy * aby) / denom).clamp(0.0, 1.0);
    let dx = apx - abx * t;
    let dy = apy - aby * t;
    ((dx * dx + dy * dy).sqrt(), t)
}

#[inline(always)]
fn point_in_tri(px: f32, py: f32, a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let d1 = (px - b.0) * (a.1 - b.1) - (a.0 - b.0) * (py - b.1);
    let d2 = (px - c.0) * (b.1 - c.1) - (b.0 - c.0) * (py - c.1);
    let d3 = (px - a.0) * (c.1 - a.1) - (c.0 - a.0) * (py - a.1);
    let has_neg = (d1 < 0.0) || (d2 < 0.0) || (d3 < 0.0);
    let has_pos = (d1 > 0.0) || (d2 > 0.0) || (d3 > 0.0);
    !(has_neg && has_pos)
}

struct CrackSeg {
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    width: f32,
    order: f32, // 0..1 when it appears as open grows
    main: bool,
}

fn render_air_crack(
    cam: &CamRow,
    wd: usize,
    ht: usize,
    ft: f32,
    frame: f32,
    _frame_i: i32,
    params: &Params,
) -> Vec<u8> {
    let open = sat(params.scalar("open", 0.0, frame));
    let shatter = sat(params.scalar("shatter", 0.0, frame));
    if open <= 0.0005 && shatter <= 0.0005 {
        return vec![0u8; wd * ht * 4];
    }
    let center = params.vec3("center", v(0.0, 0.0, 1.3), frame);
    let height = params.scalar("height", 2.4, frame).max(0.2);
    let seed = params.scalar("seed", 1.0, frame);
    let sd = (seed * 41.3) as i32;

    let (f, r, u, th) = cam_basis(cam);
    let asp = wd as f32 / ht as f32;
    let half_h = height * 0.5;

    // Matching Kamala's crystal violet (linear matching sRGB ~0.55, 0.25, 1.0)
    let violet = v(0.28, 0.055, 1.0);
    let violet_hi = v(0.68, 0.36, 1.0);
    let white_hot = v(1.0, 0.94, 1.0);

    // Build main jagged fracture spine + 10 branching crystal cracks in plane coords (m)
    let mut segs: Vec<CrackSeg> = Vec::with_capacity(64);
    let n_spine = 14;
    let mut spine_pts = Vec::with_capacity(n_spine + 1);
    for i in 0..=n_spine {
        let t = i as f32 / n_spine as f32;
        let y = mix(-half_h, half_h, t);
        let taper = (1.0 - (2.0 * t - 1.0).abs()).powf(0.45);
        let x = (hash(i as i32, 7, sd + 1) - 0.5) * 0.24 * taper * height * 0.48
            + (hash(i as i32, 13, sd + 5) - 0.5) * 0.06;
        spine_pts.push((x, y));
    }
    for i in 0..n_spine {
        let t = (i as f32 + 0.5) / n_spine as f32;
        let dist_mid = (t - 0.5).abs() * 2.0; // grows from middle outward
        segs.push(CrackSeg {
            ax: spine_pts[i].0,
            ay: spine_pts[i].1,
            bx: spine_pts[i + 1].0,
            by: spine_pts[i + 1].1,
            width: 0.011 + 0.016 * (1.0 - dist_mid) * open.max(0.4),
            order: dist_mid * 0.85,
            main: true,
        });
    }
    // 10 sharp asymmetric crystal branches angling outward and up/down from spine vertices
    for bi in 0..10 {
        let idx = 2 + ((bi as usize * 3 + (sd.unsigned_abs() as usize)) % (n_spine - 3));
        let (mut bx, mut by) = spine_pts[idx];
        let side = if bi % 2 == 0 { 1.0 } else { -1.0 };
        let v_bias = if by >= 0.0 { 0.75 } else { -0.75 };
        let base_ang = v_bias + (hash(bi, 23, sd + 9) - 0.5) * 0.55;
        let total_len = (0.22 + 0.38 * hash(bi, 31, sd + 13)) * (height / 2.4);
        let n_sub = 3;
        let dist_mid = ((idx as f32 / n_spine as f32) - 0.5).abs() * 2.0;
        for si in 0..n_sub {
            let ang = base_ang + (hash(bi, si + 50, sd + 17) - 0.5) * 0.60;
            let step = total_len / n_sub as f32;
            let nx = bx + side * ang.cos() * step;
            let ny = by + ang.sin() * step;
            segs.push(CrackSeg {
                ax: bx,
                ay: by,
                bx: nx,
                by: ny,
                width: (0.0085 - 0.0026 * si as f32).max(0.0022),
                order: (dist_mid * 0.55 + 0.16 + si as f32 * 0.12).clamp(0.0, 0.98),
                main: false,
            });
            bx = nx;
            by = ny;
        }
    }

    let n = wd * ht;
    let mut pm = vec![v(0.0, 0.0, 0.0); n];
    let mut al = vec![0.0f32; n];

    // Crack fades back slightly once fully shattered, leaving violet mist + flash + shards
    let crack_vis = ss(0.0, 0.06, open.max(shatter * 0.5)) * (1.0 - ss(0.18, 0.68, shatter));
    let flash = ss(0.0, 0.07, shatter) * (1.0 - ss(0.07, 0.36, shatter));

    // Ray-intersect camera-facing plane through `center`
    let denom_ok = r.cross(u);
    let plane_n = -f; // faces camera
    let _ = denom_ok;

    let nt = thread_count().max(1);
    let next = AtomicUsize::new(0);
    let pm_ptr = pm.as_mut_ptr() as usize;
    let al_ptr = al.as_mut_ptr() as usize;
    std::thread::scope(|sc| {
        for _ in 0..nt {
            sc.spawn(|| loop {
                let y = next.fetch_add(1, Ordering::Relaxed);
                if y >= ht {
                    break;
                }
                let pm_row = unsafe {
                    std::slice::from_raw_parts_mut((pm_ptr as *mut V).add(y * wd), wd)
                };
                let al_row = unsafe {
                    std::slice::from_raw_parts_mut((al_ptr as *mut f32).add(y * wd), wd)
                };
                let sy = (1.0 - (y as f32 + 0.5) / ht as f32 * 2.0) * th;
                for x in 0..wd {
                    let sx = ((x as f32 + 0.5) / wd as f32 * 2.0 - 1.0) * th * asp;
                    let d = (f + r * sx + u * sy).norm();
                    let denom = d.dot(plane_n);
                    if denom.abs() < 1e-4 {
                        continue;
                    }
                    let tp = (center - cam.eye).dot(plane_n) / denom;
                    if tp <= 0.1 {
                        continue;
                    }
                    let hit = cam.eye + d * tp;
                    let rel = hit - center;
                    let lx = rel.dot(r);
                    let ly = rel.dot(u);

                    // Early bounding reject (generous for mist & halo)
                    let rad_bound = height * (0.72 + shatter * 0.55);
                    if lx.abs() > rad_bound || ly.abs() > rad_bound * 1.1 {
                        continue;
                    }

                    let mut core_acc = 0.0f32;
                    let mut halo_acc = 0.0f32;
                    if crack_vis > 0.002 {
                        let open_eff = open.max(if shatter > 0.0 { 1.0 } else { 0.0 });
                        for seg in &segs {
                            if open_eff < seg.order {
                                continue;
                            }
                            let growth = ss(seg.order, (seg.order + 0.18).min(1.0), open_eff);
                            let bx = mix(seg.ax, seg.bx, growth);
                            let by = mix(seg.ay, seg.by, growth);
                            let (dist, _t) = seg_dist(lx, ly, seg.ax, seg.ay, bx, by);
                            let w = seg.width * (0.7 + 0.6 * growth);
                            let c = ss(w * 1.1, w * 0.12, dist);
                            let h = (-(dist / (w * 5.2 + 0.018)).powi(2)).exp();
                            if seg.main {
                                core_acc = core_acc.max(c);
                                halo_acc += h * 0.72;
                            } else {
                                core_acc = core_acc.max(c * 0.78);
                                halo_acc += h * 0.36;
                            }
                        }
                    }

                    // Violet mist drifting outward behind the fracture / shatter
                    let dist_r = (lx * lx * 1.8 + ly * ly * 0.95).sqrt();
                    let mist_r = height * (0.36 + shatter * 0.55);
                    let mist_n = fbm2(lx * 2.2 - ft * 0.18, ly * 2.0 + ft * 0.12, sd + 91, 3);
                    let mist_env = (-(dist_r / mist_r).powi(2)).exp()
                        * ss(0.26, 0.74, mist_n)
                        * (0.30 * open + 0.55 * ss(0.0, 0.35, shatter) * (1.0 - ss(0.75, 1.0, shatter)));

                    // Brief shatter flash
                    let flash_env = flash * (-(dist_r / (height * 0.58)).powi(2)).exp();

                    let mut pm_c = violet * (mist_env * 0.90 + halo_acc * crack_vis * 0.65);
                    pm_c += violet_hi * (halo_acc * crack_vis * 0.38 + flash_env * 0.85);
                    pm_c += white_hot * (core_acc * crack_vis * 1.35 + flash_env * 0.95);
                    let a = (mist_env * 0.62
                        + halo_acc * crack_vis * 0.52
                        + core_acc * crack_vis * 0.98
                        + flash_env * 0.80)
                        .clamp(0.0, 1.0);
                    pm_row[x] = pm_c;
                    al_row[x] = a;
                }
            });
        }
    });

    // 76 glassy triangular shards flying with ballistic motion when shatter > 0
    if shatter > 0.001 {
        let n_shards = 76;
        let t_s = shatter * 1.35; // ballistic seconds
        let gravity = -4.2;
        for i in 0..n_shards {
            let h1 = hash(i, 11, sd + 201);
            let h2 = hash(i, 23, sd + 211);
            let h3 = hash(i, 37, sd + 223);
            let h4 = hash(i, 53, sd + 229);
            let h5 = hash(i, 71, sd + 233);
            let h6 = hash(i, 89, sd + 241);

            // Start clustered along the fracture spine
            let y0 = (h1 - 0.5) * height * 0.92;
            let x0 = (h2 - 0.5) * 0.34 * (1.0 - (y0 / half_h).abs() * 0.65);
            let z0 = (h3 - 0.5) * 0.14;

            // Outward ballistic velocity in world space (camera-facing basis)
            let ang = h4 * TAU;
            let spd_xy = 1.0 + 3.4 * h5;
            let vx = ang.cos() * spd_xy * 1.0f32.copysign(x0 + (h2 - 0.5) * 0.1);
            let vy = ang.sin() * spd_xy * 0.85 + 0.85 * h6;
            let vz = (h6 - 0.35) * 2.8;

            let p_world = center
                + r * (x0 + vx * t_s)
                + u * (y0 + vy * t_s + 0.5 * gravity * t_s * t_s)
                + f * (z0 + vz * t_s);

            let (cx, cy, cz) = project_point(p_world, cam.eye, f, r, u, th, asp, wd, ht);
            if cz < 0.25 || cz > 60.0 {
                continue;
            }
            let size_m = 0.045 + 0.115 * h3 * h3;
            let size_px = (size_m / (cz * th) * 0.5 * ht as f32).clamp(2.5, 48.0);
            if cx < -size_px * 2.0 || cx > wd as f32 + size_px * 2.0 || cy < -size_px * 2.0 || cy > ht as f32 + size_px * 2.0 {
                continue;
            }

            // Tumble triangle vertices deterministically
            let rot = h4 * TAU + t_s * (3.2 + 7.5 * (h5 - 0.5));
            let foreshorten = 0.35 + 0.65 * (h1 * TAU + t_s * (2.5 + 5.0 * h6)).cos().abs();
            let mk_v = |a_off: f32, r_mul: f32| {
                let a = rot + a_off;
                (
                    cx + a.cos() * size_px * r_mul,
                    cy + a.sin() * size_px * r_mul * foreshorten,
                )
            };
            let v0 = mk_v(0.0, 1.15);
            let v1 = mk_v(2.1 + (h2 - 0.5) * 0.7, 0.75 + 0.35 * h6);
            let v2 = mk_v(4.2 + (h5 - 0.5) * 0.8, 0.65 + 0.4 * h4);

            let min_x = v0.0.min(v1.0).min(v2.0).floor().max(0.0) as usize;
            let max_x = v0.0.max(v1.0).max(v2.0).ceil().min(wd as f32 - 1.0) as usize;
            let min_y = v0.1.min(v1.1).min(v2.1).floor().max(0.0) as usize;
            let max_y = v0.1.max(v1.1).max(v2.1).ceil().min(ht as f32 - 1.0) as usize;

            let glint = 0.45 + 0.55 * (t_s * 9.0 + h6 * 12.0).sin().abs();
            let fade = ss(1.0, 0.72, shatter);
            let inv_span = 1.0 / (max_x.saturating_sub(min_x) as f32 + 1.0);
            let spec_dir_x = (h5 - 0.5) * 2.0;

            for py in min_y..=max_y {
                for px in min_x..=max_x {
                    let fx = px as f32 + 0.5;
                    let fy = py as f32 + 0.5;
                    if !point_in_tri(fx, fy, v0, v1, v2) {
                        continue;
                    }
                    // Directional bevel & glassy specular gradient (no flat sticker outline!)
                    let d01 = seg_dist(fx, fy, v0.0, v0.1, v1.0, v1.1).0;
                    let d12 = seg_dist(fx, fy, v1.0, v1.1, v2.0, v2.1).0;
                    let d20 = seg_dist(fx, fy, v2.0, v2.1, v0.0, v0.1).0;
                    let ed = d01.min(d12).min(d20);
                    let lit_edge = ss(1.8, 0.25, d01) * (0.45 + 0.55 * glint)
                        + ss(1.2, 0.2, d20) * 0.28;
                    let grad = ((fx - min_x as f32) * inv_span - 0.5) * spec_dir_x + 0.5;
                    let spec = ss(0.55, 0.96, grad) * glint * 0.65;
                    let inner_col = mixv(violet * 0.52, violet_hi * 1.15, (grad * 0.6 + spec).clamp(0.0, 1.0));
                    let edge_col = mixv(violet_hi * 1.1, white_hot * 1.35, lit_edge.clamp(0.0, 1.0));
                    let c = mixv(inner_col, edge_col, (lit_edge * 0.72 + ss(1.2, 0.1, ed) * 0.22).clamp(0.0, 1.0));
                    let sa = ((0.22 + 0.34 * spec + 0.42 * lit_edge.clamp(0.0, 1.0)) * fade).clamp(0.0, 0.92);
                    let idx = py * wd + px;
                    pm[idx] = pm[idx] * (1.0 - sa * 0.50) + c * sa;
                    al[idx] = (al[idx] + sa * (1.0 - al[idx])).clamp(0.0, 1.0);
                }
            }
        }
    }

    let mut out = vec![0u8; n * 4];
    for i in 0..n {
        let rgba = premul_to_straight_rgba(pm[i], al[i]);
        out[i * 4..i * 4 + 4].copy_from_slice(&rgba);
    }
    out
}

// =============================================================================
// 4. DOME GLOW (alpha over) — hexagon-free irregular Voronoi crystal facets
// =============================================================================

fn build_unit_sites(count: usize, seed: i32) -> Vec<V> {
    // Fibonacci sphere base + strong deterministic jitter => organic irregular crystal facets,
    // guaranteed hexagon-free!
    let mut pts = Vec::with_capacity(count);
    let golden = PI * (3.0 - 5.0f32.sqrt());
    for i in 0..count {
        let y = 1.0 - (i as f32 + 0.5) / count as f32 * 2.0;
        let rad = (1.0 - y * y).max(0.0).sqrt();
        let th = golden * i as f32;
        let bx = th.cos() * rad;
        let by = th.sin() * rad;
        let bz = y;
        let jx = (hash(i as i32, 13, seed + 1) - 0.5) * 0.62;
        let jy = (hash(i as i32, 29, seed + 2) - 0.5) * 0.62;
        let jz = (hash(i as i32, 47, seed + 3) - 0.5) * 0.62;
        pts.push(v(bx + jx, by + jy, bz + jz).norm());
    }
    pts
}

#[inline(always)]
fn sphere_voronoi(n: V, sites: &[V]) -> (f32, f32, usize) {
    let mut best1 = 2.0f32;
    let mut best2 = 2.0f32;
    let mut id1 = 0usize;
    for (i, &s) in sites.iter().enumerate() {
        let d = 1.0 - n.dot(s); // monotonic with angular distance
        if d < best1 {
            best2 = best1;
            best1 = d;
            id1 = i;
        } else if d < best2 {
            best2 = d;
        }
    }
    (best1, best2 - best1, id1)
}

fn render_dome_glow(cam: &CamRow, wd: usize, ht: usize, ft: f32, frame: f32, params: &Params) -> Vec<u8> {
    let grow = sat(params.scalar("grow", 1.0, frame));
    if grow <= 0.0005 {
        return vec![0u8; wd * ht * 4];
    }
    let center = params.vec3("center", v(0.0, 0.0, 0.0), frame);
    let radius = params.scalar("radius", 1.3, frame).max(0.1);
    let hit = sat(params.scalar("hit", 0.0, frame));
    let hit_dir_raw = params.vec3("hit_dir", v(0.0, -1.0, 0.45), frame);
    let hit_dir = if hit_dir_raw.len() > 1e-4 {
        hit_dir_raw.norm()
    } else {
        v(0.0, -1.0, 0.45).norm()
    };
    let seed = params.scalar("seed", 1.0, frame);
    let sd = (seed * 67.3) as i32;

    let sites = build_unit_sites(46, sd);
    let (f, r, u, th) = cam_basis(cam);
    let asp = wd as f32 / ht as f32;

    // Matching Kamala's crystal violet palette (same family as air_crack)
    let violet = v(0.28, 0.055, 1.0);
    let violet_edge = v(0.68, 0.38, 1.0);
    let white_hit = v(1.0, 0.90, 1.0);

    let z_cut = center.2 + grow * radius;

    let shade_hit = |p: V, d: V, is_back: bool| -> (V, f32) {
        let rel = p - center;
        let n = rel.norm();
        // Irregular facet growth edge ONLY while actively growing (no holes at grow=1.0!)
        let cut_d = if grow < 0.999 {
            let edge_j = (fbm2(n.0 * 4.5 + n.1 * 2.2, n.1 * 4.5 - n.0 * 1.8, sd + 19, 2) - 0.5) * 0.08 * radius;
            z_cut + edge_j - p.2
        } else {
            1.0
        };
        if cut_d < 0.0 || p.2 < center.2 {
            return (v(0.0, 0.0, 0.0), 0.0);
        }

        // Crisp Voronoi crystal facets (hexagon-free!)
        let (_d1, edge_gap, id) = sphere_voronoi(n, &sites);
        let facet_line = ss(0.0085, 0.0012, edge_gap);
        let facet_bevel = ss(0.032, 0.003, edge_gap);
        let facet_shade = 0.62 + 0.72 * hash(id as i32, 31, sd + 7);
        let shimmer = 0.90 + 0.10 * (ft * 2.4 + id as f32 * 1.7).sin();

        // Fresnel grazing angle: thin clear interior (<0.30), strong rim up to ~0.90
        let ndv = n.dot(-d).abs().clamp(0.0, 1.0);
        let fres = (1.0 - ndv).powf(2.4);
        let rim = (1.0 - ndv).powf(5.0);

        // Growing top edge glow
        let grow_rim = if grow < 0.995 {
            ss(0.11 * radius, 0.0, cut_d)
        } else {
            0.0
        };
        // Luminous ground contact ring where dome meets floor z=center.2
        let floor_rim = ss(0.14 * radius, 0.0, p.2 - center.2);

        // Hit ripple traveling across the sphere from hit_dir
        let mut ripple = 0.0f32;
        if hit > 0.001 {
            let ang = n.dot(hit_dir).clamp(-1.0, 1.0).acos();
            let wave_ang = hit * PI * 1.15;
            let ring = (-((ang - wave_ang) / 0.19).powi(2)).exp();
            let decay = 1.0 - ss(0.75, 1.0, hit);
            ripple = ring * decay * (0.65 + 0.95 * facet_line + 0.35 * fres);
        }

        let face_mul = if is_back { 0.34 } else { 1.0 };
        let base_col = violet * (facet_shade * shimmer * (0.58 + 0.75 * fres))
            + violet_edge * (facet_line * (0.95 + 0.65 * fres) + facet_bevel * 0.22 + rim * 1.15 + grow_rim * 0.95 + floor_rim * 0.58)
            + white_hit * (ripple * 1.25 + grow_rim * 0.65 + facet_line * (0.38 + 0.65 * rim));

        // Alpha strictly under 0.30 in the middle, rising up to ~0.90 at the rim
        let interior_a = 0.055 + 0.055 * facet_bevel + 0.145 * facet_line;
        let a = (mix(interior_a, 0.90, fres * 0.85 + rim * 0.15)
            + grow_rim * 0.65
            + floor_rim * 0.32
            + ripple * 0.48)
            * face_mul;
        let a = a.clamp(0.0, 0.92);
        (base_col * a, a)
    };

    render_rows(wd, ht, |y, row| {
        let sy = (1.0 - (y as f32 + 0.5) / ht as f32 * 2.0) * th;
        for x in 0..wd {
            let sx = ((x as f32 + 0.5) / wd as f32 * 2.0 - 1.0) * th * asp;
            let d = (f + r * sx + u * sy).norm();

            let oc = cam.eye - center;
            let b = oc.dot(d);
            let c = oc.dot(oc) - radius * radius;
            let disc = b * b - c;
            if disc <= 0.0 {
                continue;
            }
            let sdisc = disc.sqrt();
            let t0 = -b - sdisc;
            let t1 = -b + sdisc;

            let mut pm = v(0.0, 0.0, 0.0);
            let mut a = 0.0f32;

            // Back shell first
            if t1 > 0.05 {
                let p1 = cam.eye + d * t1;
                if p1.2 >= center.2 {
                    let (bp, ba) = shade_hit(p1, d, true);
                    pm = bp;
                    a = ba;
                }
            }
            // Front shell over back shell
            if t0 > 0.05 {
                let p0 = cam.eye + d * t0;
                if p0.2 >= center.2 {
                    let (fp, fa) = shade_hit(p0, d, false);
                    pm = fp + pm * (1.0 - fa);
                    a = fa + a * (1.0 - fa);
                }
            }

            if a > 0.001 {
                let rgba = premul_to_straight_rgba(pm, a);
                row[x * 4..x * 4 + 4].copy_from_slice(&rgba);
            }
        }
    })
}

// =============================================================================
// 5. FORGE HEAT (alpha over) — rising embers, thin smoke, soft orange glow, burst
// =============================================================================

fn render_forge_heat(
    cam: &CamRow,
    wd: usize,
    ht: usize,
    ft: f32,
    frame: f32,
    _frame_i: i32,
    params: &Params,
) -> Vec<u8> {
    let intensity = sat(params.scalar("intensity", 1.0, frame));
    if intensity <= 0.0005 {
        return vec![0u8; wd * ht * 4];
    }
    let center = params.vec3("center", v(0.0, 0.0, 0.9), frame);
    let burst = sat(params.scalar("burst", 0.0, frame));
    let seed = params.scalar("seed", 1.0, frame);
    let sd = (seed * 79.7) as i32;

    let (f, r, u, th) = cam_basis(cam);
    let asp = wd as f32 / ht as f32;

    let n = wd * ht;
    let mut pm = vec![v(0.0, 0.0, 0.0); n];
    let mut al = vec![0.0f32; n];

    let flicker = 0.90 + 0.10 * (ft * 7.3 + seed * 3.1).sin() * (ft * 11.7 + 1.4).cos();
    let glow_orange = v(1.0, 0.22, 0.025);
    let glow_gold = v(1.0, 0.36, 0.04);

    // Project center once for fast smoke/glow bounds
    let (cx_p, cy_p, cz_p) = project_point(center, cam.eye, f, r, u, th, asp, wd, ht);
    let _ = (cx_p, cy_p, cz_p);

    // Ray-sampled thin rising smoke + soft orange glow around center
    let plane_n = -f;
    let nt = thread_count().max(1);
    let next = AtomicUsize::new(0);
    let pm_ptr = pm.as_mut_ptr() as usize;
    let al_ptr = al.as_mut_ptr() as usize;
    std::thread::scope(|sc| {
        for _ in 0..nt {
            sc.spawn(|| loop {
                let y = next.fetch_add(1, Ordering::Relaxed);
                if y >= ht {
                    break;
                }
                let pm_row = unsafe {
                    std::slice::from_raw_parts_mut((pm_ptr as *mut V).add(y * wd), wd)
                };
                let al_row = unsafe {
                    std::slice::from_raw_parts_mut((al_ptr as *mut f32).add(y * wd), wd)
                };
                let sy = (1.0 - (y as f32 + 0.5) / ht as f32 * 2.0) * th;
                for x in 0..wd {
                    let sx = ((x as f32 + 0.5) / wd as f32 * 2.0 - 1.0) * th * asp;
                    let d = (f + r * sx + u * sy).norm();
                    let denom = d.dot(plane_n);
                    if denom.abs() < 1e-4 {
                        continue;
                    }
                    let tp = (center - cam.eye).dot(plane_n) / denom;
                    if tp <= 0.1 {
                        continue;
                    }
                    let hit = cam.eye + d * tp;
                    let rel = hit - center;
                    let lx = rel.dot(r);
                    let lz = rel.2;

                    // Soft orange forge glow (plus brief warm flash during armour-lock burst)
                    let g_dist2 = lx * lx + (lz - 0.02) * (lz - 0.02);
                    if g_dist2 > 3.6 && lz < -0.6 {
                        continue;
                    }
                    let glow_r = 0.58 + burst * 0.28;
                    let glow = (-(g_dist2 / (glow_r * glow_r))).exp() * (0.42 + burst * 0.45) * flicker;
                    let core = (-(g_dist2 / (0.16 * 0.16 + burst * 0.02))).exp() * (0.45 + burst * 0.65);

                    // Thin rising smoke plume curling upward above center
                    let mut smoke_a = 0.0f32;
                    let mut smoke_lit = 0.0f32;
                    if lz > -0.25 && lz < 2.2 {
                        let h_t = ((lz + 0.12) / 2.1).clamp(0.0, 1.0);
                        let plume_w = 0.24 + h_t * 0.52;
                        let curl = (lz * 3.1 - ft * 1.4).sin() * 0.10 * h_t;
                        let env_x = (-((lx - curl) / plume_w).powi(2)).exp();
                        let env_z = ss(-0.18, 0.18, lz) * ss(2.15, 0.65, lz);
                        let qx = lx * 2.4 + (lz * 1.3 - ft * 0.85).sin() * 0.35;
                        let qy = lz * 2.2 - ft * 0.95;
                        let sn = fbm2(qx, qy, sd + 23, 3);
                        smoke_a = ss(0.32, 0.82, sn) * env_x * env_z * 0.42;
                        smoke_lit = (-(lz.max(0.0) / 0.82).powi(2)).exp();
                    }

                    let smoke_col = mixv(v(0.06, 0.045, 0.04), glow_orange * 0.95, smoke_lit * (0.65 + 0.35 * burst));
                    let mut out_pm = smoke_col * smoke_a;
                    let mut out_a = smoke_a;

                    let glow_pm = glow_orange * (glow * 0.72) + glow_gold * (core * 0.40);
                    out_pm += glow_pm;
                    out_a = (out_a + glow * 0.22 + core * 0.20).clamp(0.0, 1.0);

                    pm_row[x] = out_pm * intensity;
                    al_row[x] = out_a * intensity;
                }
            });
        }
    });

    // Continuous anti-aliased segment-distance spark/ember streak (zero dots!)
    let mut draw_streak = |wp: V, tail: V, size_m: f32, col: V, alpha: f32| {
        let (ax, ay, sz) = project_point(wp, cam.eye, f, r, u, th, asp, wd, ht);
        if sz < 0.2 || sz > 40.0 {
            return;
        }
        let (bx, by, tz) = project_point(tail, cam.eye, f, r, u, th, asp, wd, ht);
        if tz < 0.2 {
            return;
        }
        let r_raw = size_m / (sz * th) * 0.5 * ht as f32;
        let r_px = r_raw.clamp(0.75, 3.2);
        let thin = (r_raw / 0.75).clamp(0.35, 1.0);
        let pad = (r_px * 2.5).ceil();
        let min_x = (ax.min(bx) - pad).floor().max(0.0) as usize;
        let max_x = (ax.max(bx) + pad).ceil().min(wd as f32 - 1.0) as usize;
        let min_y = (ay.min(by) - pad).floor().max(0.0) as usize;
        let max_y = (ay.max(by) + pad).ceil().min(ht as f32 - 1.0) as usize;
        let rr2_base = (r_px * r_px).max(0.30);
        for py in min_y..=max_y {
            for px in min_x..=max_x {
                let (d, t) = seg_dist(px as f32 + 0.5, py as f32 + 0.5, ax, ay, bx, by);
                let rr2 = rr2_base * mix(1.0, 0.22, t);
                let d2 = (d * d) / rr2.max(0.18);
                if d2 > 4.2 {
                    continue;
                }
                let w = (-d2 * 1.65).exp() * alpha * (1.0 - t * 0.72) * intensity * thin;
                let idx = py * wd + px;
                let hot = mixv(v(1.0, 0.86, 0.62), v(1.0, 0.24, 0.03), ss(0.05, 0.75, t));
                pm[idx] += mixv(col, hot, 0.75) * (w * 1.6);
                al[idx] = (al[idx] + w * 0.55 * (1.0 - al[idx])).clamp(0.0, 1.0);
            }
        }
    };

    // 150 rising embers spiraling upward from the forge
    for i in 0..150 {
        let h1 = hash(i, 13, sd + 301);
        let h2 = hash(i, 29, sd + 307);
        let h3 = hash(i, 43, sd + 311);
        let h4 = hash(i, 59, sd + 313);
        let h5 = hash(i, 73, sd + 317);

        let life = (ft * (0.38 + 0.55 * h3) + h1).fract();
        let ang = h2 * TAU + life * (2.5 + 3.5 * (h4 - 0.5));
        let spread = 0.08 + life * (0.38 + 0.45 * h5);
        let wp = center
            + v(
                ang.cos() * spread,
                ang.sin() * spread * 0.75,
                -0.12 + life * (1.4 + 1.0 * h4),
            );
        let tail = wp - v(ang.cos() * 0.02, 0.0, 0.055 + 0.06 * h3);
        let env = ss(0.0, 0.12, life) * ss(1.0, 0.25, life);
        let col = mixv(v(1.0, 0.28, 0.04), v(1.0, 0.80, 0.36), h5 * (1.0 - life * 0.4));
        draw_streak(wp, tail, 0.0016 + 0.0024 * h4, col * 1.45, env * (0.65 + 0.35 * h3));
    }

    // Armour-lock spark burst when burst > 0
    if burst > 0.005 {
        for i in 0..300 {
            let h1 = hash(i, 19, sd + 401);
            let h2 = hash(i, 37, sd + 409);
            let h3 = hash(i, 53, sd + 419);
            let h4 = hash(i, 71, sd + 421);

            let az = h1 * TAU;
            let el = (h2 - 0.35) * 1.9;
            let dir_s = v(az.cos() * el.cos(), az.sin() * el.cos(), el.sin()).norm();
            let spd = 0.7 + 4.6 * h3 * h3;
            let age = (0.04 + 0.28 * burst) * (0.55 + 0.75 * h4);
            let vel = dir_s * spd;
            let wp = center + vel * age + v(0.0, 0.0, -2.6 * age * age);
            let tail = wp - (vel + v(0.0, 0.0, -5.2 * age)) * (0.020 + 0.050 * h3 * h3);
            let fade = ss(0.0, 0.12, burst) * ss(0.18, 0.95, 1.0 - age * 0.9);
            let col = mixv(v(1.0, 0.45, 0.08), v(1.0, 0.94, 0.65), h3);
            draw_streak(wp, tail, 0.0012 + 0.0022 * h4, col * 1.85, fade * 0.95);
        }
    }

    let mut out = vec![0u8; n * 4];
    for i in 0..n {
        let rgba = premul_to_straight_rgba(pm[i], al[i]);
        out[i * 4..i * 4 + 4].copy_from_slice(&rgba);
    }
    out
}

// =============================================================================
// 6. HOLOGRAM (alpha over) — Battleworld patchwork planet, cold cyan-blue
// =============================================================================

fn render_hologram(cam: &CamRow, wd: usize, ht: usize, ft: f32, frame: f32, params: &Params) -> Vec<u8> {
    let power = sat(params.scalar("power", 1.0, frame));
    if power <= 0.001 {
        return vec![0u8; wd * ht * 4];
    }
    let center = params.vec3("center", v(0.0, 0.0, 5.0), frame);
    let radius = params.scalar("radius", 9.0, frame).max(0.5);
    let seed = params.scalar("seed", 1.0, frame);
    let sd = (seed * 89.9) as i32;

    let (f, r, u, th) = cam_basis(cam);
    let asp = wd as f32 / ht as f32;

    // 26 irregular territories on Battleworld
    let territories = build_unit_sites(26, sd + 17);
    // Slow rotation: exactly one full turn in 40 s
    let spin = ft * TAU / 40.0;
    let (sn_s, cs_s) = spin.sin_cos();

    // Cold cyan-blue Kang palette
    let cyan = v(0.20, 0.65, 1.0);
    let cyan_deep = v(0.035, 0.16, 0.38);
    let cyan_hi = v(0.62, 0.90, 1.0);

    // Dying old-projector behaviour when power < 1.0
    let glitch = 1.0 - power;
    let v_squeeze = mix(0.05, 1.0, ss(0.0, 0.42, power));

    // Three tilted orbit rings (normal + inner/outer radius)
    let rings: [(V, f32, f32, f32); 3] = [
        (v(0.18, 0.08, 0.98).norm(), radius * 1.24, radius * 1.27, 1.0),
        (v(-0.34, 0.18, 0.92).norm(), radius * 1.46, radius * 1.485, 0.72),
        (v(0.42, -0.30, 0.85).norm(), radius * 1.66, radius * 1.68, 0.48),
    ];

    let n = wd * ht;
    let mut pm = vec![v(0.0, 0.0, 0.0); n];
    let mut al = vec![0.0f32; n];

    let nt = thread_count().max(1);
    let next = AtomicUsize::new(0);
    let pm_ptr = pm.as_mut_ptr() as usize;
    let al_ptr = al.as_mut_ptr() as usize;
    std::thread::scope(|sc| {
        for _ in 0..nt {
            sc.spawn(|| loop {
                let y = next.fetch_add(1, Ordering::Relaxed);
                if y >= ht {
                    break;
                }
                let pm_row = unsafe {
                    std::slice::from_raw_parts_mut((pm_ptr as *mut V).add(y * wd), wd)
                };
                let al_row = unsafe {
                    std::slice::from_raw_parts_mut((al_ptr as *mut f32).add(y * wd), wd)
                };

                // Projector horizontal slice breakup when power is falling
                let band_id = (y as f32 / (10.0 + 18.0 * power)) as i32;
                let bh = hash(band_id, frame as i32 / 2, sd + 503);
                let bh2 = hash(band_id + 17, frame as i32, sd + 521);
                let slice_drop = if glitch > 0.06 {
                    if bh2 < glitch * 0.72 { 0.0 } else { 1.0 }
                } else {
                    1.0
                };
                let slice_shift_px = if glitch > 0.03 {
                    (bh - 0.5) * glitch * glitch * wd as f32 * 0.48
                        * if bh > 0.35 { 1.0 } else { 0.15 }
                } else {
                    0.0
                };
                let scan_flicker = 1.0 + glitch * 0.45 * (bh - 0.5);

                // Vertical collapse toward center horizon when power drops very low
                let sy_raw = (1.0 - (y as f32 + 0.5) / ht as f32 * 2.0) * th;
                let sy = sy_raw / v_squeeze.max(0.04);
                if sy.abs() > th * 1.15 && v_squeeze < 0.99 {
                    continue;
                }
                if slice_drop <= 0.01 {
                    continue;
                }

                for x in 0..wd {
                    let sx = (((x as f32 + slice_shift_px) + 0.5) / wd as f32 * 2.0 - 1.0) * th * asp;
                    let d = (f + r * sx + u * sy).norm();

                    let oc = cam.eye - center;
                    let b = oc.dot(d);
                    let c = oc.dot(oc) - radius * radius;
                    let disc = b * b - c;

                    let mut t_sphere = 1e9f32;
                    let mut out_pm = v(0.0, 0.0, 0.0);
                    let mut out_a = 0.0f32;

                    // Soft projected light aura around sphere
                    let closest_t = (-b).max(0.0);
                    let closest_d = (cam.eye + d * closest_t - center).len();
                    if closest_d < radius * 2.1 {
                        let aura = (-(closest_d / (radius * 1.38)).powi(2)).exp() * 0.11 * ss(radius * 2.1, radius * 1.1, closest_d);
                        out_pm += cyan * aura;
                        out_a = (out_a + aura * 0.55).clamp(0.0, 1.0);
                    }

                    // Helper to accumulate thin tilted orbit rings
                    let mut ring_front_pm = v(0.0, 0.0, 0.0);
                    let mut ring_front_a = 0.0f32;
                    let mut ring_back_pm = v(0.0, 0.0, 0.0);
                    let mut ring_back_a = 0.0f32;

                    for (ri, &(rn, r_in, r_out, op)) in rings.iter().enumerate() {
                        let denom = d.dot(rn);
                        if denom.abs() < 1e-4 {
                            continue;
                        }
                        let tr = (center - cam.eye).dot(rn) / denom;
                        if tr <= 0.2 {
                            continue;
                        }
                        let pr = cam.eye + d * tr - center;
                        let rd = pr.len();
                        if rd < r_in - 0.14 || rd > r_out + 0.14 {
                            continue;
                        }
                        let r_mid = 0.5 * (r_in + r_out);
                        let hw = 0.5 * (r_out - r_in);
                        let line = ss(hw + 0.09, hw * 0.25, (rd - r_mid).abs());
                        // Data ticks along orbit ring (pure geometric dashes, no text)
                        let ang = pr.1.atan2(pr.0) + ft * (0.22 - 0.08 * ri as f32);
                        let tick = ss(0.76, 0.96, (ang * (18.0 + ri as f32 * 6.0)).sin());
                        let dash = 0.55 + 0.45 * tick;
                        let ra = (line * dash * op * 0.72).clamp(0.0, 0.9);
                        let rc = mixv(cyan, cyan_hi, tick * 0.65) * ra;
                        if disc > 0.0 {
                            let ts = -b - disc.sqrt();
                            if tr < ts {
                                ring_front_pm += rc;
                                ring_front_a = (ring_front_a + ra).clamp(0.0, 1.0);
                            } else {
                                ring_back_pm += rc * 0.48;
                                ring_back_a = (ring_back_a + ra * 0.48).clamp(0.0, 1.0);
                            }
                        } else {
                            ring_front_pm += rc;
                            ring_front_a = (ring_front_a + ra).clamp(0.0, 1.0);
                        }
                    }

                    // Back orbit rings behind planet
                    if ring_back_a > 0.001 {
                        out_pm = ring_back_pm + out_pm * (1.0 - ring_back_a);
                        out_a = ring_back_a + out_a * (1.0 - ring_back_a);
                    }

                    // Sphere: Battleworld patchwork planet
                    if disc > 0.0 {
                        let ts = -b - disc.sqrt();
                        if ts > 0.2 {
                            t_sphere = ts;
                            let p = cam.eye + d * ts;
                            let n_w = (p - center).norm();
                            // Rotate around world Z axis (1 turn in 40s)
                            let n_rot = v(
                                n_w.0 * cs_s - n_w.1 * sn_s,
                                n_w.0 * sn_s + n_w.1 * cs_s,
                                n_w.2,
                            );

                            // Noise-warped Voronoi for 26 irregular territories separated by dark cracks
                            let warp = v(
                                (fbm2(n_rot.0 * 3.1 + 1.2, n_rot.1 * 3.1 + n_rot.2 * 2.1, sd + 31, 3) - 0.5) * 0.28,
                                (fbm2(n_rot.1 * 3.1 + 4.8, n_rot.2 * 3.1 - n_rot.0 * 2.1, sd + 43, 3) - 0.5) * 0.28,
                                (fbm2(n_rot.2 * 3.1 + 7.4, n_rot.0 * 3.1 + n_rot.1 * 2.1, sd + 59, 3) - 0.5) * 0.28,
                            );
                            let nw = (n_rot + warp).norm();
                            let (_d1, edge_gap, tid) = sphere_voronoi(nw, &territories);
                            let crack = ss(0.028, 0.004, edge_gap);
                            let rim_land = ss(0.062, 0.015, edge_gap) * (1.0 - crack);
                            let terr_shade = 0.50 + 0.75 * hash(tid as i32, 41, sd + 19);

                            // Fine terrain breakup within each territory
                            let relief = |q: V| fbm2(q.0 * 6.0 + q.2 * 4.0, q.1 * 6.0 - q.2 * 3.0, sd + 71, 5);
                            let h0 = relief(n_rot);
                            let h1 = relief((n_rot + v(0.018, 0.012, 0.020)).norm());
                            let slope = ((h0 - h1) * 9.0).clamp(-1.0, 1.0);
                            let biome = hash(tid as i32, 67, sd + 23);
                            let sea = ss(0.47, 0.43, h0 - (biome - 0.5) * 0.10);
                            let iso = (h0 * 14.0).fract();
                            let contour = ss(0.10, 0.02, (iso - 0.5).abs()) * (1.0 - sea);
                            let city_n = fbm2(n_rot.0 * 38.0 + n_rot.2 * 17.0, n_rot.1 * 38.0 - n_rot.2 * 21.0, sd + 83, 2);
                            let city = ss(0.70, 0.78, city_n) * (1.0 - sea);
                            let key = 0.50 + 0.50 * ss(-0.5, 0.8, n_w.dot(v(-0.5, -0.6, 0.6).norm()));
                            let land = terr_shade * (0.42 + 0.50 * ss(0.40, 0.70, h0) + 0.55 * slope.max(0.0)) * (1.0 - 0.72 * sea) * key;

                            // Latitude scan lines
                            let scan_lat = 0.93 + 0.07 * (n_w.2 * 170.0 - ft * 2.2).sin();
                            let scan_scr = 0.96 + 0.04 * (y as f32 * 0.75).sin();
                            let scans = scan_lat * scan_scr;

                            // Subtle Fresnel hologram rim
                            let ndv = n_w.dot(-d).clamp(0.0, 1.0);
                            let fres = (1.0 - ndv).powf(2.4);
                            let rim = (1.0 - ndv).powf(4.8);
                            let lat_glow = ss(0.985, 0.999, (n_w.2 * 8.0).sin().abs()) * 0.12;

                            let mut sc = mixv(cyan_deep, cyan, land * 0.85);
                            sc += cyan_hi * (rim_land * 0.55 + lat_glow * 0.55 + fres * 0.52 + rim * 0.85);
                            sc += cyan_hi * (contour * 0.22 + city * 0.85) * key;
                            // Crisp dark cracks separating Battleworld territories
                            sc = mixv(sc, cyan_deep * 0.14, crack * 0.94);
                            sc = sc * scans * scan_flicker;

                            let sa = (mix(0.46, 0.92, fres * 0.72 + rim * 0.28)
                                * (0.85 + 0.15 * scan_lat)
                                * (1.0 - crack * 0.25)
                                + rim_land * 0.14)
                                .clamp(0.0, 0.95);
                            out_pm = sc * sa + out_pm * (1.0 - sa);
                            out_a = sa + out_a * (1.0 - sa);
                        }
                    }

                    // Front orbit rings in front of planet
                    let _ = t_sphere;
                    if ring_front_a > 0.001 {
                        out_pm = ring_front_pm + out_pm * (1.0 - ring_front_a);
                        out_a = ring_front_a + out_a * (1.0 - ring_front_a);
                    }

                    let fade_p = ss(0.0, 0.22, power);
                    pm_row[x] = out_pm * fade_p;
                    al_row[x] = (out_a * fade_p).clamp(0.0, 1.0);
                }
            });
        }
    });

    // Small floating dust motes & geometric data ticks in the hologram light
    let fade_p = ss(0.0, 0.25, power);
    for i in 0..84 {
        let h1 = hash(i, 13, sd + 601);
        let h2 = hash(i, 29, sd + 607);
        let h3 = hash(i, 43, sd + 613);
        let h4 = hash(i, 59, sd + 617);
        let ang = h1 * TAU + ft * (0.08 + 0.16 * h3) * (if i % 2 == 0 { 1.0 } else { -1.0 });
        let rad = radius * (1.08 + 0.85 * h2);
        let z_off = (h4 - 0.5) * radius * 1.9 + (ft * 0.35 + h1 * 6.28).sin() * 0.6;
        let wp = center + v(ang.cos() * rad, ang.sin() * rad, z_off);
        let (sx, sy, sz) = project_point(wp, cam.eye, f, r, u, th, asp, wd, ht);
        if sz < 0.5 || sz > 120.0 {
            continue;
        }
        let is_tick = i < 20;
        let rr = (if is_tick { 0.16 } else { 0.08 + 0.12 * h3 } / (sz * th) * 0.5 * ht as f32).clamp(1.0, 6.0);
        let re = (rr * 2.0).ceil() as i32;
        let col = if is_tick { cyan_hi } else { cyan };
        let a_m = (0.45 + 0.45 * h4) * fade_p;
        for py in (sy as i32 - re).max(0)..=(sy as i32 + re).min(ht as i32 - 1) {
            for px in (sx as i32 - re).max(0)..=(sx as i32 + re).min(wd as i32 - 1) {
                let dx = px as f32 - sx;
                let dy = py as f32 - sy;
                let d2 = if is_tick {
                    (dx * dx / (rr * rr * 5.0).max(1.0)) + (dy * dy / (rr * rr * 0.45).max(0.25))
                } else {
                    (dx * dx + dy * dy) / (rr * rr).max(0.25)
                };
                if d2 > 3.2 {
                    continue;
                }
                let w = (-d2 * 1.5).exp() * a_m;
                let idx = py as usize * wd + px as usize;
                pm[idx] += col * w;
                al[idx] = (al[idx] + w * 0.65 * (1.0 - al[idx])).clamp(0.0, 1.0);
            }
        }
    }

    let mut out = vec![0u8; n * 4];
    for i in 0..n {
        let rgba = premul_to_straight_rgba(pm[i], al[i]);
        out[i * 4..i * 4 + 4].copy_from_slice(&rgba);
    }
    out
}

// =============================================================================
// 7. KANG EYES (alpha over) — calm, menacing lens-shaped blue lights
// =============================================================================

fn render_kang_eyes(cam: &CamRow, wd: usize, ht: usize, ft: f32, frame: f32, params: &Params) -> Vec<u8> {
    let open = sat(params.scalar("open", 1.0, frame));
    if open <= 0.0005 {
        return vec![0u8; wd * ht * 4];
    }
    let center = params.vec3("center", v(0.0, 0.0, 2.2), frame);
    let gap = params.scalar("gap", 0.34, frame).max(0.01);
    let scale = params.scalar("scale", 1.0, frame).max(0.01);
    let look = params.scalar("look", 0.0, frame).clamp(-1.0, 1.0);
    let seed = params.scalar("seed", 1.0, frame);
    let sd = (seed * 97.1) as i32;

    let (f, r, u, th) = cam_basis(cam);
    let asp = wd as f32 / ht as f32;
    let plane_n = -f;

    // Eye geometry in world metres: horizontally symmetric almond/lens, NO slant, NO cartoon pupil.
    // open 0..0.35 blooms a razor-thin line; 0.35..1.0 opens to calm narrowed eyes.
    let half_w = 0.095 * scale * (0.45 + 0.55 * ss(0.0, 0.25, open));
    let half_h = 0.024 * scale * (0.10 + 0.90 * ss(0.18, 1.0, open));
    let half_gap = gap * 0.5;
    let look_shift = look * half_w * 0.42;

    // Cold Kang blue (blue reserved for Kang only)
    let kang_blue = v(0.16, 0.62, 1.0);
    let core_blue = v(0.84, 0.96, 1.0);
    let mist_blue = v(0.09, 0.36, 0.85);

    let eye_eval = |ex: f32, ey: f32| -> (f32, f32, f32, f32) {
        let nx = ex / half_w.max(1e-4);
        let ax = nx.abs();
        // Horizontal lens contour: pointed corners, smooth calm arch, zero angry slant
        let lens_h = (1.0 - ax * ax).max(0.0).powf(0.85) * half_h;
        let inside_x = ss(1.06, 0.94, ax);
        let d_y = ey.abs() - lens_h;
        let lens_fill = ss(0.004 * scale, -0.002 * scale, d_y) * inside_x;

        // Soft glowing halo radiating around the lens shape
        let dx_out = (ax - 1.0).max(0.0) * half_w;
        let dy_out = d_y.max(0.0);
        let d_out = (dx_out * dx_out + dy_out * dy_out).sqrt();
        let halo = (-(d_out / (0.048 * scale + 0.012 * scale * open)).powi(2)).exp()
            + 0.42 * (-(d_out / (0.13 * scale)).powi(2)).exp();

        // Bright white-blue core shifted horizontally by `look`
        let cx = ex - look_shift;
        let c_dist = ((cx / (half_w * 0.46)).powi(2) + (ey / (half_h * 0.72 + 0.004 * scale)).powi(2)).sqrt();
        let core = (-(c_dist * c_dist * 1.45)).exp() * (0.65 + 0.35 * lens_fill);

        // Razor-thin inner horizontal slit shine (especially striking at low `open`)
        let slit = (-(ey / (0.0045 * scale + 0.003 * scale * open)).powi(2)).exp()
            * ss(1.02, 0.15, ax);

        (lens_fill, core, halo, slit)
    };

    render_rows(wd, ht, |y, row| {
        let sy = (1.0 - (y as f32 + 0.5) / ht as f32 * 2.0) * th;
        for x in 0..wd {
            let sx = ((x as f32 + 0.5) / wd as f32 * 2.0 - 1.0) * th * asp;
            let d = (f + r * sx + u * sy).norm();
            let denom = d.dot(plane_n);
            if denom.abs() < 1e-4 {
                continue;
            }
            let tp = (center - cam.eye).dot(plane_n) / denom;
            if tp <= 0.1 {
                continue;
            }
            let hit = cam.eye + d * tp;
            let rel = hit - center;
            let lx = rel.dot(r);
            let ly = rel.dot(u);

            // Fast bounding reject
            if lx.abs() > (half_gap + half_w + 0.55 * scale) || ly.abs() > (0.45 * scale + half_h) {
                continue;
            }

            let (l_fill, l_core, l_halo, l_slit) = eye_eval(lx + half_gap, ly);
            let (r_fill, r_core, r_halo, r_slit) = eye_eval(lx - half_gap, ly);

            let fill = l_fill.max(r_fill);
            let core = l_core.max(r_core);
            let halo = (l_halo + r_halo).min(1.4);
            let slit = l_slit.max(r_slit);

            // Faint drifting light mist around the pair of eyes
            let mist_n = fbm2(lx * 3.8 / scale + ft * 0.14, ly * 5.2 / scale - ft * 0.08, sd + 11, 3);
            let mist_env = (-((lx / (half_gap + half_w * 2.2)).powi(2) + (ly / (0.24 * scale)).powi(2))).exp();
            let mist = mist_env * ss(0.24, 0.76, mist_n) * 0.34 * open;

            let open_vis = ss(0.0, 0.10, open);
            let pm = kang_blue * (fill * 1.25 + halo * 0.58 + slit * 0.42)
                + core_blue * (core * 1.30 + slit * 0.65 + fill * 0.32)
                + mist_blue * mist;
            let a = (fill * 0.96 + halo * 0.44 + core * 0.45 + mist * 0.72)
                .clamp(0.0, 1.0)
                * open_vis;

            if a > 0.001 {
                let rgba = premul_to_straight_rgba(pm * open_vis, a);
                row[x * 4..x * 4 + 4].copy_from_slice(&rgba);
            }
        }
    })
}
