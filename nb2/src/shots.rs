//! The film: one function from frame number to world state.
//! Part 2 timeline: frames 0..=1295 (54.0 s @ 24 fps). Times inside shots are frames.
use crate::m::*;
use crate::poses::*;
use crate::scene::*;
use std::sync::OnceLock;

const UP: V = v(0., 1., 0.);
const OLAMP_P: V = v(0.55, 0.563, 0.35);
const LAMP_POS: V = v(0.55, 0.75, 0.35);
const LAMP_K: V = v(1.0, 0.58, 0.24);
const ACTOR_K: V = v(1.0, 0.60, 0.28);
const RIM_B: V = v(0.42, 0.62, 1.0);
const DADA_G: V = v(1.0, 0.66, 0.26);
const AMB_IN: V = v(0.010, 0.010, 0.014);
const AMB_OUT: V = v(0.008, 0.011, 0.016);

// ---- Kept Part 1 helpers (used by reused shots & test stills) ----
#[allow(dead_code)]
const END: f32 = 75.0;
#[allow(dead_code)]
const TCAM: V = v(-4.36, 1.31, -0.02);
#[allow(dead_code)]
const TTGT: V = v(-2.32, 1.17, -0.02);
#[allow(dead_code)]
fn title_light(s: &mut St, k: f32) {
    let t = s.t;
    if k <= 0. {
        return;
    }
    pt(s, v(-3.0, 1.37, -0.95), v(1., 0.585, 0.298) * (0.85 * flick(t) * k), 12., 0.004);
    pt(s, v(-3.6, 1.9, 0.7), v(1., 0.526, 0.228) * (0.85 * flick(t + 3.) * k), 12., 0.);
}
fn flick(t: f32) -> f32 {
    1. + 0.05 * (t * 11.).sin() + 0.04 * (t * 17.3 + 1.).sin() + 0.05 * (noise(v(t * 6., 0., 0.)) - 0.5)
}
fn lamp(st: &mut St, o: V, pw: f32) {
    let k = flick(st.t);
    st.lantern = Some(o);
    st.lit = if pw > 0. { k } else { 0. };
    if pw > 0. {
        st.lights.push(Light {
            p: o + v(0., 0.125, 0.),
            c: v(1., 0.515, 0.219) * (pw * k),
            dir: UP,
            ci: 0.,
            co: -2.,
            soft: 16.,
            fog: 0.0060,
            skip: 0.13,
        });
    }
}
fn pt(st: &mut St, p: V, c: V, soft: f32, fog: f32) {
    st.lights.push(Light { p, c, dir: UP, ci: 0., co: -2., soft, fog, skip: 0.05 })
}
#[allow(dead_code)]
fn torch(st: &mut St, p: V, at: V, pw: f32) {
    st.lights.push(Light { p, c: v(0.80, 0.90, 1.) * pw, dir: at - p, ci: 0.975, co: 0.86, soft: 26., fog: 0.010, skip: 0.03 })
}
fn shake(st: &mut St, a: f32, seed: f32) {
    let t = st.t;
    let q = |k: f32| noise(v(t * 9., seed, k)) - 0.5;
    let e = v(q(1.), q(2.), q(3.)) * (a * 0.05);
    st.cam += e;
    st.tgt += v(q(4.), q(5.), q(6.)) * (a * 0.05);
    st.roll += q(7.) * a * 2.5
}
fn cam(st: &mut St, c: V, t: V, fov: f32, dof: f32) {
    st.cam = c;
    st.tgt = t;
    st.fov = fov;
    st.dof = dof;
    st.focus = (t - c).len()
}
fn chalk_dust(st: &mut St, o: V, t0: f32, n: i32, spread: f32, seed: i32) {
    for i in 0..n {
        let r = |k| hash(i, k, seed);
        let a = st.t - t0 - r(1) * 0.9;
        if a < 0. {
            continue;
        }
        let p = o
            + v(
                (r(2) - 0.5) * 0.06 - 0.02,
                (r(3) - 0.5) * 0.05 - a * (0.10 + 0.25 * r(4)) - a * a * 0.35,
                (r(5) - 0.5) * spread,
            )
            + v(0.01 * (a * 5. + r(6) * 6.).sin(), 0., 0.012 * (a * 4. + r(7) * 6.).cos());
        let k = sat(1.3 - a * 0.9);
        st.parts.push(Part { p, r: 0.0009 + 0.0016 * r(8), c: v(0.75, 0.75, 0.72) * (k * 0.8) })
    }
}
fn motes(st: &mut St, c: V, e: V, n: i32, col: V) {
    for i in 0..n {
        let r = |k| hash(i, k, 41);
        let t = st.t;
        let p = c
            + v(
                (r(1) - 0.5) * e.0 + 0.05 * (t * 0.4 + r(4) * 6.).sin(),
                (r(2) - 0.5) * e.1 + 0.04 * (t * 0.3 + r(5) * 6.).cos(),
                (r(3) - 0.5) * e.2 + 0.05 * (t * 0.35 + r(6) * 6.).sin(),
            );
        st.parts.push(Part { p, r: 0.0011 + 0.0012 * r(7), c: col * (0.3 + 0.7 * r(8)) })
    }
}
fn blink(t: f32, at: f32) -> f32 {
    1. - ss(0.07, 0.03, (t - at).abs())
}
fn stick(st: &mut St, a: V, b: V) {
    st.groups.push(Group::new(vec![c(a, b, 0.0052, 0.0052)], 0.001, mt::CHALK, 0, false))
}
fn white_thumb(st: &mut St, hd: &Hand) {
    let p = St::thumb_tip(hd, 1., true);
    st.parts.push(Part { p, r: -0.034, c: v(0., 0., 0.) })
}
fn dada(st: &mut St, p: &Pose) {
    body(st, p);
    white_thumb(st, &p.hands[0])
}
#[allow(dead_code)]
fn write_door(st: &mut St, tip: V, lift: f32) {
    let tip = tip - v(lift, 0., 0.);
    let mut p = stand_base(Who::Dada, -2.93, tip.2 + 0.42, v(1., 0., -0.25));
    let f = v(0.50, 0.62, -0.60);
    let hd = h(tip + v(-0.105, -0.105, 0.115), f, v(0.70, -0.25, -0.40), [0.55, 0.85, 0.95, 1.05, 1.1], 0.02, 0.9);
    p.hands[0] = hd;
    p.epole[0] = v(-0.6, -1., 0.8);
    p.hf = v(1., -0.05, -0.3);
    p.gaze = tip - p.head;
    p.open = 0.6;
    dada(st, &p);
    stick(st, tip + v(-0.004, 0., 0.), tip + v(-0.050, -0.040, 0.045));
}
fn thumb_door(st: &mut St, tip: V, off: f32) {
    let f = v(0.45, 0.85, -0.20);
    let mut hd = h(v(0., 0., 0.), f, v(0.85, -0.40, 0.1), [0.15, 1.2, 1.35, 1.4, 1.4], 0.02, 0.95);
    let d = St::thumb_tip(&hd, 1., true);
    hd.pos = tip - d - v(0.012 + off, 0., 0.);
    let mut p = stand_base(Who::Dada, -2.95, tip.2 + 0.34, v(1., 0., -0.15));
    if st.t >= 2.0 {
        st.hand(&hd, 1., true, Who::Dada);
        white_thumb(st, &hd);
        let el = hd.pos + v(-0.16, -0.24, 0.13);
        st.groups.push(Group::new(vec![c(hd.pos, mixv(hd.pos, el, 0.6), 0.025, 0.034)], 0.02, mt::SK_D, 1, false));
        st.groups.push(Group::new(vec![c(mixv(hd.pos, el, 0.5), el, 0.048, 0.058)], 0.03, mt::SHIRT_D, 3, false));
        return;
    }
    p.hands[0] = hd;
    p.epole[0] = v(-0.5, -1., 0.5);
    p.hf = v(1., -0.05, -0.3);
    p.gaze = tip - p.head;
    p.open = 0.6;
    dada(st, &p)
}

// ---- Minimal hand-written wave.json parser (build-time include_str!) ----
const WAVE_JSON: &str = include_str!("../wave.json");

struct WaveClip {
    beat: &'static str,
    t0: f32,
    t1: f32,
    v: Vec<f32>,
}

struct WaveData {
    fps: f32,
    clips: Vec<WaveClip>,
}

fn parse_f32_after(s: &str, key: &str) -> Option<f32> {
    let i = s.find(key)? + key.len();
    let rest = s[i..].trim_start();
    let end = rest
        .find(|c: char| !c.is_ascii_digit() && c != '.' && c != '-' && c != 'e' && c != 'E' && c != '+')
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

fn parse_clip(beat: &'static str) -> Option<WaveClip> {
    let needle = format!("\"beat\": \"{}\"", beat);
    let pos = WAVE_JSON.find(&needle)?;
    let slice = &WAVE_JSON[pos..];
    let t0 = parse_f32_after(slice, "\"t0\":")?;
    let t1 = parse_f32_after(slice, "\"t1\":")?;
    let vi = slice.find("\"v\":")?;
    let after = &slice[vi..];
    let lb = after.find('[')? + 1;
    let rb = after[lb..].find(']')? + lb;
    let mut vals = Vec::new();
    for tok in after[lb..rb].split(',') {
        let t = tok.trim();
        if let Ok(x) = t.parse::<f32>() {
            vals.push(x);
        }
    }
    Some(WaveClip { beat, t0, t1, v: vals })
}

fn wave_data() -> &'static WaveData {
    static DATA: OnceLock<WaveData> = OnceLock::new();
    DATA.get_or_init(|| {
        let fps = parse_f32_after(WAVE_JSON, "\"fps\":").unwrap_or(200.0);
        let mut clips = Vec::new();
        for b in ["B06", "B08", "B14", "B16"] {
            if let Some(cl) = parse_clip(b) {
                clips.push(cl);
            }
        }
        WaveData { fps, clips }
    })
}

/// Returns voice envelope in 0..1 (scaled into 0.3..0.8 when active for visible lip shapes).
fn wave_mouth(beat: &str, t: f32) -> f32 {
    let wd = wave_data();
    if let Some(cl) = wd.clips.iter().find(|c| c.beat == beat) {
        if t < cl.t0 || t > cl.t1 || cl.v.is_empty() {
            return 0.0;
        }
        let idx = ((t - cl.t0) * wd.fps).round() as usize;
        let idx = idx.min(cl.v.len() - 1);
        let amp = cl.v[idx];
        if amp < 0.06 {
            0.0
        } else {
            (0.30 + 0.50 * amp.clamp(0.0, 1.0)).min(0.82)
        }
    } else {
        0.0
    }
}

// ---- Frame-based easing & life helpers ----
#[inline(always)]
fn flin(a: i32, b: i32, fr: i32) -> f32 {
    lin(a as f32, b as f32, fr as f32)
}
#[inline(always)]
fn fss(a: i32, b: i32, fr: i32) -> f32 {
    ss(a as f32, b as f32, fr as f32)
}
#[inline(always)]
fn feout(a: i32, b: i32, fr: i32) -> f32 {
    eout(a as f32, b as f32, fr as f32)
}
#[inline(always)]
fn fein(a: i32, b: i32, fr: i32) -> f32 {
    ein(a as f32, b as f32, fr as f32)
}

/// Breathing motion: chest +-3 mm, neck/head subtly follow.
fn breathe(p: &mut Pose, fr: i32, phase: f32) {
    let b = 0.003 * ((fr as f32 / 24.0) * 1.9 + phase).sin();
    p.chest.1 += b;
    p.neck.1 += b * 0.7;
    p.head.1 += b * 0.5;
}

/// Natural blinks every 2..4 s.
fn auto_blink(fr: i32, period_fr: f32, offset_fr: f32) -> f32 {
    let u = (fr as f32 + offset_fr).rem_euclid(period_fr);
    let d = u.min(period_fr - u);
    1. - ss(2.2, 0.8, d)
}

/// Exact latch angle across the whole Part 2 timeline (object permanence).
fn latch_angle(fr: i32) -> f32 {
    if fr < 242 {
        return 0.0;
    }
    if fr < 279 {
        return 1.08;
    }
    if fr < 282 {
        return 1.08 * (1. - fss(279, 282, fr));
    }
    if fr < 671 {
        if (430..=445).contains(&fr) {
            return 0.04 * (fr as f32 * 2.1).sin().abs();
        }
        return 0.0;
    }
    if fr < 1030 {
        let mut a = 0.0;
        for f0 in [671, 688, 705] {
            a += 0.18 * fss(f0, f0 + 3, fr);
        }
        for f0 in [722, 739, 757, 774, 791, 808, 825] {
            a += 0.09 * fss(f0, f0 + 3, fr);
        }
        if fr >= 825 {
            let quiver = 0.018 * ((fr - 825) as f32 * 1.9).sin() * (-((fr - 825) as f32) * 0.03).exp();
            a += quiver;
        }
        return a;
    }
    if fr < 1033 {
        return 1.17 * (1. - fss(1030, 1033, fr));
    }
    0.0
}

/// Subtle warm lamp glow + actor key + rim (keeps hair-heavy shots at <= 3 lights).
fn add_corner_lights(s: &mut St, lamp_mul: f32, key_mul: f32, rim_mul: f32) {
    pt(s, LAMP_POS, LAMP_K * (1.6 * lamp_mul), 14., 0.0012);
    pt(s, v(0.82, 1.32, -1.16), ACTOR_K * (0.9 * key_mul), 14., 0.001);
    pt(s, v(2.18, 1.68, -1.86), RIM_B * (0.9 * rim_mul), 14., 0.001);
}

/// Place a warm key light 0.8 m from `head`, ~40 deg side and ~20 deg above, along `front`.
fn actor_key_pos(head: V, front: V, side_sign: f32) -> V {
    let f = front.norm();
    let rt = side(f);
    let dir = (f * 0.766 + rt * (0.643 * side_sign)).norm();
    head + dir * 0.75 + UP * 0.27
}

fn nb2_base(fr: i32) -> St {
    let mut s = St::default();
    let t = fr as f32 / 24.0;
    s.t = t;
    s.rain_t = t;
    s.rain = 0.7;
    s.house2 = 1.0;
    s.wipe = 1.0;
    s.win = true;
    s.peg = true;
    s.chair = false;
    s.clock_on = false;
    s.table = false;
    s.phone = None;
    s.olamp = Some(OLAMP_P);
    s.curtain = 0.0;
    s.amb = AMB_IN;
    s.latch = latch_angle(fr);
    s.win_word = if fr >= 863 {
        1.0
    } else if fr >= 827 {
        mix(0.55, 1.0, flin(827, 863, fr))
    } else if fr >= 791 {
        mix(0.0, 0.55, flin(791, 812, fr))
    } else {
        0.0
    };
    s.tere = if fr >= 661 {
        1.0
    } else if fr >= 649 {
        flin(649, 661, fr)
    } else {
        0.0
    };
    s
}

/// Camera for shot 01 and final frame 1291 of shot 17b (must match closely).
/// Positions the camera slightly on the bride's right side so her right eye,
/// stitches and fingertip are all clear and the curtain covers <= 40% of the left side.
fn cam_01(s: &mut St, push: f32) {
    let p = bride_hide(1.0);
    let c0 = p.head + v(-0.74, 0.075, 0.14);
    let t0 = p.head + v(0.02, -0.020, -0.04);
    let cp = mixv(c0, t0, push);
    cam(s, cp, t0, 30., 0.004);
}

// ---- Individual shot functions ----

/// Shot 01 (0..60): corner ECU, curtain edge, right eye, stitches, fingertip rises 6-22, eye darts to door at 38.
fn s01(mut s: St, fr: i32) -> St {
    s.drape = 1.0;
    s.eye_glow = 1.0;
    let k = fss(6, 22, fr);
    let mut p = bride_hide(k);
    breathe(&mut p, fr, 0.0);
    // Tremble fingertip after reaching lips
    if fr >= 22 {
        let tr = 0.003 * ((fr as f32) * 1.65).sin() * fss(22, 26, fr);
        p.hands[0].pos += v(tr, tr * 0.5, -tr * 0.4);
    }
    // Eye darts to door at 38
    let dart = fss(38, 43, fr);
    p.gaze = mixv(p.hf, v(-1., -0.06, 0.35).norm(), dart);
    p.mouth = 0.0; // Bride's lips never open
    body(&mut s, &p);
    add_drape(&mut s);
    let push = 0.04 * fss(0, 59, fr);
    cam_01(&mut s, push);
    add_corner_lights(&mut s, 0.88, 0.96, 0.92);
    shake(&mut s, 0.015, 201.);
    s
}

/// Shot 02a (60..108): exactly Part 1 outro shot 67.30-68.17 s, wipe 66-90.
fn s02a(mut s: St, fr: i32) -> St {
    let local = (fr - 60) as f32 / 24.0;
    s.t = 67.05 + local;
    s.rain_t = s.t;
    s.win = false;
    s.peg = false;
    s.olamp = None;
    s.amb = v(0.016, 0.013, 0.012);
    let u = ss(66.9, 68.3, s.t);
    cam(&mut s, v(-3.10 + 0.05 * u, 1.44, -0.42), v(-2.32, 1.372, -0.300), 46., 0.0045);
    let w = flin(66, 90, fr);
    let w = w * w * (3. - 2. * w);
    s.wipe = w;
    let off = 0.05 * fss(66, 62, fr) + 0.10 * fss(90, 96, fr);
    if fr < 98 {
        thumb_door(
            &mut s,
            v(FACE_X, 1.385 - 0.02 * w, -0.532 + 0.44 * w) + v(0., -0.10, 0.40) * fein(90, 98, fr),
            off,
        );
    }
    chalk_dust(&mut s, v(-2.35, 1.33, -0.33), 67.2, 65, 0.30, 3);
    let fl = flick(s.t);
    pt(&mut s, v(-2.85, 1.22, 0.35), v(1., 0.515, 0.219) * (0.9 * fl), 14., 0.004);
    pt(&mut s, v(-3.3, 1.9, -0.7), v(1., 0.52, 0.22) * 0.9, 14., 0.);
    shake(&mut s, 0.06, 101.);
    s
}

/// Shot 02b (108..170): start Part 1 68.4 camera, lantern dies 112, slide to window 140, push through to girl on mat by 169.
fn s02b(mut s: St, fr: i32) -> St {
    let dim = 1. - fss(108, 114, fr);
    s.rain = 1.0;
    s.wipe = 1.0;
    let girl_pos = v(0.05, 0.0, 0.97);
    let mut g = girl_sit(girl_pos.0, girl_pos.2, v(-1., 0., -0.2).norm());
    breathe(&mut g, fr, 0.5);
    g.open = 0.95 * auto_blink(fr, 72., 12.);
    let look_peg = fss(154, 162, fr);
    let peg_p = v(-2.17, 1.55, 0.95);
    let to_peg = (peg_p - g.head).norm();
    g.hf = mixv(v(-0.85, -0.45, -0.15).norm(), to_peg, look_peg);
    g.gaze = g.hf;
    body(&mut s, &g);

    if fr < 140 {
        let u = fss(108, 140, fr);
        let c0 = v(-4.50, 1.40, -0.02);
        let t0 = v(-2.32, 1.33, 0.0);
        let c1 = v(-3.55, 1.34, 1.55);
        let t1 = v(-1.70, 1.10, 1.35);
        cam(&mut s, mixv(c0, c1, u), mixv(t0, t1, u), mix(56., 48., u), 0.);
        s.amb = v(0.010, 0.013, 0.020);
        if dim > 0.01 {
            lamp(&mut s, v(-2.80, 1.17, -0.07), 1.1 * dim);
        }
        pt(&mut s, v(-1.35, 1.45, 1.55), LAMP_K * 1.4, 14., 0.002);
        pt(&mut s, v(-5.5, 2.8, 1.2), RIM_B * 1.8, 14., 0.001);
    } else {
        let u = fss(140, 169, fr);
        let c0 = v(-3.55, 1.34, 1.55);
        let c1 = v(-1.55, 1.18, 1.42);
        let t0 = v(-2.32, 1.32, 1.55);
        let t1 = v(0.05, 0.56, 0.97);
        cam(&mut s, mixv(c0, c1, u), mixv(t0, t1, u), mix(46., 48., u), 0.);
        s.amb = AMB_IN;
        pt(&mut s, LAMP_POS, LAMP_K * 1.25, 14., 0.002);
        pt(&mut s, actor_key_pos(g.head, g.hf, -1.), ACTOR_K * 0.72, 14., 0.001);
        pt(&mut s, v(-2.0, 1.65, 1.75), RIM_B * 0.65, 14., 0.001);
    }
    shake(&mut s, 0.018, 202.);
    s
}

/// Shot 03a (170..186): MS behind girl to door, knocks 173 and 180.
fn s03a(mut s: St, fr: i32) -> St {
    let k1 = if fr >= 173 { (-((fr - 173) as f32) * 0.42).exp() } else { 0. };
    let k2 = if fr >= 180 { (-((fr - 180) as f32) * 0.42).exp() } else { 0. };
    let k = k1.max(k2);
    let j = k * ((fr as f32) * 2.9).sin() * 0.012;
    s.door = [j, j * 0.7];
    let mut g = girl_sit(0.05, 0.97, v(-1., 0., -0.25).norm());
    breathe(&mut g, fr, 0.7);
    let snap = fss(173, 176, fr);
    g.hf = mixv(v(-0.8, -0.3, -0.2).norm(), v(-1., 0.14, -0.25).norm(), snap);
    g.gaze = g.hf;
    g.open = 1.05 + 0.18 * k;
    g.brow = 0.6 * snap;
    body(&mut s, &g);
    cam(&mut s, v(1.18, 0.96, 1.48), v(-2.28, 1.02, 0.12), 46., 0.);
    pt(&mut s, LAMP_POS, LAMP_K * (1.25 - 0.30 * k), 14., 0.002);
    pt(&mut s, v(-0.45, 1.15, 0.65), ACTOR_K * 0.85, 14., 0.001);
    pt(&mut s, v(-1.0, 2.1, -1.3), RIM_B * 0.6, 14., 0.001);
    for (q, f0) in [(0, 173), (1, 180)] {
        if fr >= f0 {
            let a = (fr - f0) as f32 / 24.0;
            for i in 0..32 {
                let r = |m| hash(i, m, 60 + q);
                let p = v(-2.17 + 0.10 * r(2) + a * 0.08, 1.98 - 0.8 * r(3) * r(3) - a * (0.12 + 0.2 * r(4)) - a * a * 0.8, (r(5) - 0.5) * 1.2);
                s.parts.push(Part { p, r: 0.0022 + 0.003 * r(6), c: v(0.32, 0.20, 0.11) * (0.6 * sat(1.4 - a)) });
            }
        }
    }
    shake(&mut s, 0.24 * k + 0.012, 203.);
    s
}

/// Shot 03b (186..242): CU girl tracking her from (-0.4,0.8) to (-1.95,0.32), hand meets latch 236.
fn s03b(mut s: St, fr: i32) -> St {
    let u = fss(186, 236, fr);
    let x = mix(-0.40, -1.95, u);
    let z = mix(0.80, 0.32, u);
    let f = v(-1., 0., -0.28).norm();
    let mut g = girl_stand(x, z, f);
    // Walking stride while moving
    let move_k = fss(186, 192, fr) * (1. - fss(232, 238, fr));
    let ph = (fr - 186) as f32 * 0.26;
    for i in 0..2 {
        let q = ph + if i == 0 { 0. } else { 3.14159 };
        g.feet[i] += v(-0.11 * q.sin(), 0.04 * q.cos().max(0.), 0.) * move_k;
    }
    g.pelvis.1 += 0.012 * (ph * 2.).sin().abs() * move_k;
    // Reach right hand to latch at 236
    let reach = fss(224, 236, fr);
    let latch_p = v(-2.19, 1.05, 0.06);
    g.hands[0].pos = mixv(g.hands[0].pos, latch_p, reach);
    g.hands[0].f = mixv(g.hands[0].f, v(-1., 0.15, -0.2).norm(), reach);
    g.mouth = 0.08 * fss(186, 204, fr);
    g.brow = -0.15;
    g.open = 0.96 * auto_blink(fr, 78., 25.);
    breathe(&mut g, fr, 1.1);
    body(&mut s, &g);

    // Camera tracks girl from front-side at eye level, clamped inside room (door wall x=-2.3)
    let cpos = v((x - 0.36).max(-2.16), 1.06, z + 0.72);
    let tgt = g.head + v(-0.04, -0.06, -0.08);
    cam(&mut s, cpos, tgt, 42., 0.003);
    pt(&mut s, LAMP_POS, LAMP_K * 0.95, 14., 0.0015);
    pt(&mut s, actor_key_pos(g.head, v(-0.4, 0., 0.9).norm(), 1.), ACTOR_K * 0.68, 14., 0.001);
    pt(&mut s, v(-2.15, 1.35, -0.25), RIM_B * 0.68, 14., 0.001);
    shake(&mut s, 0.018, 204.);
    s
}

/// Shot 04a (242..257): Side angle wide (NOT low looking up at girl), doors fly open 1.6 rad in 5 frames, bride rushes 0..0.5.
fn s04a(mut s: St, fr: i32) -> St {
    let op = 1.60 * feout(242, 247, fr);
    s.door = [op, op];
    s.wet = 1.0;
    s.wet_x = -1.1;
    let u = mix(0.0, 0.50, flin(242, 256, fr));
    let mut b = bride_rush(u);
    breathe(&mut b, fr, 0.3);
    b.mouth = 0.0;
    body(&mut s, &b);
    let mut g = girl_flinch(-1.25, 0.62, v(-0.85, 0., -0.45).norm());
    breathe(&mut g, fr, 1.4);
    body(&mut s, &g);

    // Side angle at height 0.96 m (above girl's knees), framing both girl and rushing bride
    cam(&mut s, v(0.32, 0.96, 1.88), v(-1.68, 1.14, 0.02), 60., 0.);
    pt(&mut s, v(-4.6, 2.4, 0.2), RIM_B * 4.6, 14., 0.005);
    pt(&mut s, LAMP_POS, LAMP_K * 1.25, 14., 0.002);
    pt(&mut s, v(-0.9, 1.45, 0.85), ACTOR_K * 0.85, 14., 0.001);
    shake(&mut s, 0.55 * (-((fr - 242) as f32) * 0.25).exp() + 0.04, 205.);
    s
}

/// Shot 04b (257..275): Side angle whip pan following bride past girl_fall.
fn s04b(mut s: St, fr: i32) -> St {
    s.door = [1.60, 1.60];
    s.wet = 1.0;
    s.wet_x = -0.3;
    let u = mix(0.50, 0.98, flin(257, 274, fr));
    let mut b = bride_rush(u);
    breathe(&mut b, fr, 0.3);
    b.mouth = 0.0;
    body(&mut s, &b);
    let mut g = girl_fall(-0.55, 0.55, v(-0.95, 0., -0.25).norm());
    breathe(&mut g, fr, 1.6);
    body(&mut s, &g);

    // Side angle at 0.94 m height, framing both falling girl and rushing bride
    let cpos = v(1.20, 0.98, 2.20);
    let tgt = mixv(v(-0.55, 0.56, 0.35), b.chest + v(0.05, -0.22, 0.15), 0.60);
    cam(&mut s, cpos, tgt, 62., 0.);
    pt(&mut s, LAMP_POS, LAMP_K * 1.30, 14., 0.002);
    pt(&mut s, b.head + v(0.35, 0.35, 0.65), ACTOR_K * 0.95, 14., 0.001);
    pt(&mut s, v(-3.8, 2.1, -0.4), RIM_B * 2.1, 14., 0.002);
    shake(&mut s, 0.16, 206.);
    s
}

/// Shot 04c (275..290): CU latch, bride hand slams door 275, latch falls 279.
fn s04c(mut s: St, fr: i32) -> St {
    let d = if fr >= 275 { (fr - 275) as f32 } else { 0. };
    let slam = (-d * 0.6).exp();
    s.door = [0.015 * slam * (d * 2.8).sin(), 0.010 * slam * (d * 2.8).sin()];
    s.wet = 1.0;
    s.wet_x = -0.2;
    let hand_y = if fr < 279 { 1.08 } else { mix(1.08, 1.00, fss(279, 286, fr)) };
    let hd = h(
        v(-2.21, hand_y, 0.06),
        v(-0.92, -0.15, -0.35).norm(),
        v(0., 1., 0.),
        [0.45, 0.35, 0.45, 0.50, 0.55],
        0.08,
        0.5,
    );
    s.hand(&hd, 1.18, false, Who::Naale);
    let el = hd.pos + v(0.32, 0.12, -0.18);
    s.groups.push(Group::new(vec![c(hd.pos, el, 0.018, 0.028)], 0.018, mt::SK_N, 2, true));
    cam(&mut s, v(-1.62, 1.18, 0.72), v(-2.24, 1.04, 0.04), 34., 0.003);
    pt(&mut s, v(-1.75, 1.32, 0.48), ACTOR_K * 0.62, 14., 0.001);
    pt(&mut s, v(-2.05, 1.45, -0.32), RIM_B * 0.48, 14., 0.001);
    shake(&mut s, 0.35 * slam + 0.012, 207.);
    s
}

/// Shot 05a (290..326): corner wide push, full body readable, drape 0 -> 1.
fn s05a(mut s: St, fr: i32) -> St {
    let u = fss(290, 325, fr);
    s.drape = u;
    s.eye_glow = 1.0;
    s.wet = 1.0;
    s.wet_x = 1.4;
    let mut p = bride_hide(0.15 * u);
    // Backing slightly into the corner on early frames
    let back = 0.22 * (1. - feout(290, 306, fr));
    p.pelvis += v(-back, 0., back * 0.5);
    p.chest += v(-back, 0., back * 0.5);
    p.neck += v(-back, 0., back * 0.5);
    p.head += v(-back, 0., back * 0.5);
    breathe(&mut p, fr, 0.4);
    p.mouth = 0.0;
    body(&mut s, &p);
    add_drape(&mut s);
    let cp = mixv(v(-0.08, 1.02, 0.28), v(0.22, 1.00, -0.05), u);
    cam(&mut s, cp, v(1.58, 0.68, -1.66), 46., 0.);
    add_corner_lights(&mut s, 0.75, 0.85, 0.85);
    shake(&mut s, 0.015, 208.);
    s
}

/// Shot 05b (326..353): corner MCU, wider than 01, finger to lips again.
fn s05b(mut s: St, fr: i32) -> St {
    s.drape = 1.0;
    s.eye_glow = 1.0;
    let k = fss(326, 338, fr);
    let mut p = bride_hide(k);
    breathe(&mut p, fr, 0.6);
    p.mouth = 0.0;
    body(&mut s, &p);
    add_drape(&mut s);
    let u = fss(326, 352, fr);
    cam(&mut s, mixv(p.head + v(-0.78, 0.06, 0.14), p.head + v(-0.70, 0.05, 0.10), u), p.head + v(0., -0.08, -0.04), 36., 0.003);
    add_corner_lights(&mut s, 0.80, 0.88, 0.88);
    shake(&mut s, 0.015, 209.);
    s
}

/// Shot 06 (353..396): over ghost shoulder to girl whispering (wave B06, 360-389).
fn s06(mut s: St, fr: i32) -> St {
    s.drape = 1.0;
    s.eye_glow = 1.0;
    let mut b = bride_hide(1.0);
    let dart = fss(388, 394, fr);
    b.gaze = mixv(v(-0.7, -0.1, 0.7).norm(), v(-1., 0.02, 0.32).norm(), dart);
    breathe(&mut b, fr, 0.2);
    b.mouth = 0.0;
    body(&mut s, &b);
    add_drape(&mut s);

    let mut g = girl_sit(0.28, -0.25, v(0.78, 0., -0.62).norm());
    breathe(&mut g, fr, 0.9);
    g.mouth = wave_mouth("B06", s.t);
    g.open = 0.98 * auto_blink(fr, 84., 10.);
    body(&mut s, &g);

    let focus_rack = fss(386, 392, fr);
    cam(&mut s, v(1.18, 1.18, -1.24), mixv(g.head + v(0., -0.04, 0.), b.head + v(0., -0.02, 0.), focus_rack * 0.35), 42., 0.004);
    add_corner_lights(&mut s, 0.92, 1.05, 0.90);
    shake(&mut s, 0.014, 210.);
    s
}

/// Shot 07 (396..450): corner push, knocks 399 & 409, shadow climbs 415-445, latch insert 430-441, black 446-449.
fn s07(mut s: St, fr: i32) -> St {
    if fr >= 446 {
        s.fade = 1.0;
        return s;
    }
    if (430..=441).contains(&fr) {
        // Latch insert trembling
        s.amb = v(0.008, 0.008, 0.011);
        cam(&mut s, v(-1.82, 1.12, 0.40), v(-2.25, 1.04, 0.02), 30., 0.003);
        pt(&mut s, v(-2.05, 1.25, 0.35), DADA_G * 0.9, 14., 0.001);
        pt(&mut s, v(-1.80, 1.40, -0.35), RIM_B * 0.55, 14., 0.001);
        shake(&mut s, 0.08, 211.);
        return s;
    }
    s.drape = 1.0;
    s.eye_glow = 1.0;
    let k1 = if fr >= 399 { (-((fr - 399) as f32) * 0.35).exp() } else { 0. };
    let k2 = if fr >= 409 { (-((fr - 409) as f32) * 0.35).exp() } else { 0. };
    let shrink = (k1 * 0.35 + k2 * 0.45).min(0.8);
    let mut b = bride_cover(fss(398, 420, fr));
    b.head.1 -= 0.04 * shrink;
    b.chest.1 -= 0.03 * shrink;
    breathe(&mut b, fr, 0.5);
    b.mouth = 0.0;
    body(&mut s, &b);
    add_drape(&mut s);

    // Shadow occluder rises outside window 415..445
    let sw = fss(415, 445, fr);
    let u = fss(396, 445, fr);
    cam(&mut s, mixv(b.head + v(-0.82, 0.08, 0.18), b.head + v(-0.68, 0.05, 0.12), u), b.head + v(0., -0.06, -0.04), 36., 0.003);
    let lamp_dim = 1.0 - 0.25 * sw;
    pt(&mut s, LAMP_POS, LAMP_K * (1.25 * lamp_dim), 14., 0.0015);
    pt(&mut s, v(0.82, 1.32, -1.16), ACTOR_K * 0.85, 14., 0.001);
    pt(&mut s, v(2.18, 1.65, -1.85), RIM_B * 0.82, 14., 0.001);
    shake(&mut s, 0.14 * (k1 + k2) + 0.015, 212.);
    s
}

/// Shot 08a (450..468): DROP invert 450-451, frozen 450-456, lantern rises 456-466, gold dust burst.
fn s08a(mut s: St, fr: i32) -> St {
    s.invert = fr == 450 || fr == 451;
    s.pillar_dark = true;
    let raise = if fr <= 456 { 0.0 } else { feout(456, 466, fr) };
    let (mut p, lo) = dada_window(raise);
    if fr > 456 {
        breathe(&mut p, fr, 0.1);
    }
    p.open = 0.96; // no blink
    p.mouth = wave_mouth("B08", s.t);
    dada(&mut s, &p);
    lamp(&mut s, lo, 0.078);
    let u = if fr <= 456 { 0.0 } else { feout(456, 467, fr) };
    cam(&mut s, mixv(v(-1.48, 1.18, 1.55), v(-1.62, 1.30, 1.54), u), v(-2.78, 1.48, 1.52), 40., 0.002);
    pt(&mut s, v(-2.46, 1.54, 1.62), DADA_G * 0.08, 14., 0.001);
    pt(&mut s, v(-3.55, 1.95, 1.85), RIM_B * 0.45, 14., 0.001);
    chalk_dust(&mut s, v(-2.36, 1.38, 1.52), 450. / 24., 45, 0.45, 21);
    shake(&mut s, 0.35 * (-((fr - 450) as f32) * 0.22).exp() + 0.015, 213.);
    s
}

/// Shot 08b (468..534): slow creep in, Dada speaks (wave B08, 460-483, 497-533), no blink.
fn s08b(mut s: St, fr: i32) -> St {
    s.pillar_dark = true;
    let (mut p, lo) = dada_window(1.0);
    breathe(&mut p, fr, 0.1);
    p.open = 0.96; // No blink per plan
    p.mouth = wave_mouth("B08", s.t);
    dada(&mut s, &p);
    lamp(&mut s, lo, 0.075);
    let u = fss(468, 533, fr);
    cam(&mut s, mixv(v(-1.72, 1.36, 1.50), v(-1.86, 1.41, 1.52), u), v(-2.78, 1.48, 1.52), 30., 0.004);
    pt(&mut s, v(-2.46, 1.54, 1.62), DADA_G * 0.085, 14., 0.001);
    pt(&mut s, v(-3.55, 1.95, 1.85), RIM_B * 0.42, 14., 0.001);
    shake(&mut s, 0.012, 214.);
    s
}

/// Shot 09a (534..562): top-down CU on stone floor, chalk figure wiped by thumb 538-556.
fn s09a(mut s: St, fr: i32) -> St {
    s.fig = true;
    let fc = v(0.35, 0., 0.15);
    s.fw_c = fc;
    let w = fss(538, 556, fr);
    s.fwipe = w;
    let z = mix(fc.2 + 0.24, fc.2 - 0.28, w);
    let tip = v(fc.0, 0.010, z);
    let mut hd = h(v(0., 0., 0.), v(-0.75, -0.45, 0.35).norm(), v(0.05, -0.9, 0.45).norm(), [0.12, 1.2, 1.35, 1.4, 1.4], 0.02, 0.95);
    let d = St::thumb_tip(&hd, 1., true);
    hd.pos = tip - d;
    s.hand(&hd, 1., true, Who::Dada);
    white_thumb(&mut s, &hd);
    let el = hd.pos + v(0.22, 0.22, -0.32);
    s.groups.push(Group::new(vec![c(hd.pos, mixv(hd.pos, el, 0.55), 0.026, 0.036)], 0.02, mt::SK_D, 1, false));
    s.groups.push(Group::new(vec![c(mixv(hd.pos, el, 0.4), el, 0.048, 0.060)], 0.03, mt::SHIRT_D, 3, false));
    cam(&mut s, v(0.35, 0.95, 0.17), v(0.35, 0., 0.15), 40., 0.002);
    pt(&mut s, v(0.15, 0.72, 0.45), DADA_G * 0.34, 14., 0.002);
    pt(&mut s, v(0.75, 0.85, -0.25), RIM_B * 0.25, 14., 0.001);
    shake(&mut s, 0.018, 215.);
    s
}

/// Shot 09b (562..596): door CU, woman's hand with bangles writes naale 562-576, baa 578-592.
fn s09b(mut s: St, fr: i32) -> St {
    s.wipe = 0.0;
    s.win = false;
    s.amb = v(0.010, 0.018, 0.015);
    let a = flin(562, 576, fr);
    let b = flin(578, 592, fr);
    s.draw = [a, b];
    s.lbl = [fss(572, 576, fr), fss(588, 592, fr)];
    let first = fr < 577;
    let (q, zc) = if first { (a, -0.312) } else { (b, 0.312) };
    let tip = v(FACE_X - 0.005, WORD_Y + 0.05 * (q * 28.).sin(), zc + (q - 0.5) * 0.38);
    let hd = h(tip + v(-0.10, -0.09, 0.10), v(0.5, 0.55, -0.6).norm(), v(0.7, -0.2, -0.4).norm(), [0.5, 0.8, 0.9, 1.0, 1.05], 0.02, 0.9);
    s.hand(&hd, 0.96, true, Who::Aarav);
    stick(&mut s, tip + v(-0.004, 0., 0.), tip + v(-0.048, -0.036, 0.042));
    // Glass bangles on wrist
    let br = v(-0.02, -0.03, 0.02);
    for i in 0..4 {
        let o = hd.pos + br * (i as f32 * 0.55);
        s.groups.push(Group::new(vec![c(o + v(0., -0.028, 0.), o + v(0., 0.028, 0.), 0.005, 0.005)], 0.001, mt::BANGLE, 0, false));
    }
    let u = if fr <= 577 { 0.0 } else { fss(577, 588, fr) };
    cam(&mut s, mixv(v(-3.65, 1.44, -0.34), v(-3.65, 1.44, 0.30), u), mixv(v(-2.32, 1.32, -0.31), v(-2.32, 1.32, 0.31), u), 50., 0.003);
    pt(&mut s, v(-3.0, 1.55, 0.35), v(0.45, 0.82, 0.65) * 0.62, 14., 0.002);
    pt(&mut s, v(-3.2, 1.75, -0.85), RIM_B * 0.52, 14., 0.001);
    shake(&mut s, 0.015, 216.);
    s
}

/// Shot 09c (596..628): doorstep low CU, bride's hand rises from dust 600-622, chalk->skin, flinch 622.
fn s09c(mut s: St, fr: i32) -> St {
    s.amb = AMB_OUT;
    let rise = fss(600, 622, fr);
    s.her_hand_chalk = 1.0 - rise;
    let fl = if fr >= 622 { fss(622, 627, fr) } else { 0. };
    let hp = mixv(v(-2.78, 0.06, 0.02), v(-2.72, 0.22, -0.06), rise) + v(-0.08 * fl, 0.04 * fl, 0.05 * fl);
    let hd = h(hp, v(0.25, 0.85, 0.35).norm(), v(-1., 0.2, 0.).norm(), [0.35, 0.30 + 0.3 * fl, 0.35, 0.40, 0.45], 0.14, 0.4);
    s.hand(&hd, 1.18, true, Who::Naale);
    let el = hd.pos + v(-0.26, -0.10, -0.14);
    s.groups.push(Group::new(vec![c(hd.pos, el, 0.018, 0.026)], 0.016, mt::SK_N, 2, true));
    chalk_dust(&mut s, v(-2.76, 0.08, 0.0), 600. / 24., 38, 0.32, 24);
    cam(&mut s, v(-3.35, 0.28, 0.55), v(-2.75, 0.14, 0.0), 40., 0.003);
    pt(&mut s, v(-3.1, 0.65, 0.95), DADA_G * (0.45 + 0.85 * fl), 14., 0.002);
    pt(&mut s, v(-3.5, 0.95, -0.65), RIM_B * 0.85, 14., 0.001);
    shake(&mut s, 0.02 + 0.08 * fl, 217.);
    s
}

/// Shot 10a (628..645): girl at door holding latch down, looks to empty window.
fn s10a(mut s: St, fr: i32) -> St {
    let mut g = girl_latch(0.0);
    let look = fss(632, 642, fr);
    g.hf = mixv(v(-0.9, 0.08, 0.30).norm(), v(-0.25, 0.20, 0.95).norm(), look);
    g.gaze = g.hf;
    g.open = 1.05 * auto_blink(fr, 70., 30.);
    breathe(&mut g, fr, 0.8);
    body(&mut s, &g);
    cam(&mut s, v(-1.15, 1.02, 0.95), v(-2.10, 0.98, 0.30), 42., 0.002);
    pt(&mut s, LAMP_POS, LAMP_K * 1.15, 14., 0.002);
    pt(&mut s, v(-2.25, 0.15, 0.15), DADA_G * 0.95, 14., 0.002);
    pt(&mut s, actor_key_pos(g.head, v(0.8, 0., 0.6), 1.), ACTOR_K * 0.80, 14., 0.001);
    shake(&mut s, 0.015, 218.);
    s
}

/// Shot 10b (645..671): outside porch, dada_write_blind writing TERE 649-667.
fn s10b(mut s: St, fr: i32) -> St {
    s.amb = AMB_OUT;
    let q = s.tere;
    let tip = v(FACE_X - 0.005, 1.08 + 0.05 * (q * 22.).sin(), 0.132 + 0.36 * q)
        + v(-0.26, -0.42, -0.20) * fss(661, 665, fr);
    let cam_p = v(-3.95, 1.42, 0.42);
    let mut p = dada_write_blind(tip, 0.0, cam_p);
    let dz = -0.08 - p.pelvis.2;
    let dx = 0.10;
    let [f0, f1] = &mut p.feet;
    for pt_v in [&mut p.pelvis, &mut p.chest, &mut p.neck, &mut p.head, f0, f1, &mut p.hands[1].pos] {
        pt_v.0 += dx;
        pt_v.2 += dz;
    }
    let to_cam = (cam_p - p.head).norm();
    p.hf = to_cam;
    p.gaze = to_cam;
    breathe(&mut p, fr, 0.2);
    p.open = 0.72 * auto_blink(fr, 80., 18.);
    dada(&mut s, &p);
    stick(&mut s, tip + v(-0.004, 0., 0.), tip + v(-0.050, -0.038, 0.042));
    let lo = v(-2.98, 0.96, -0.42);
    lamp(&mut s, lo, 0.42);
    cam(&mut s, cam_p, v(-2.50, 1.12, 0.14), 52., 0.002);
    pt(&mut s, v(-3.2, 1.65, 0.85), DADA_G * 0.42, 14., 0.001);
    pt(&mut s, v(-3.8, 1.95, -0.55), RIM_B * 0.62, 14., 0.001);
    shake(&mut s, 0.015, 219.);
    s
}

/// Shot 10c (671..712): ECU latch and girl's fingers, steps at 671, 688, 705.
fn s10c(mut s: St, fr: i32) -> St {
    let lift = fss(671, 708, fr);
    let mut g = girl_latch(lift);
    // Slide fingers up as latch climbs
    let dy = 0.095 * s.latch;
    g.hands[0].pos.1 += dy;
    g.hands[1].pos.1 += dy;
    breathe(&mut g, fr, 1.0);
    body(&mut s, &g);
    // Opposite (-z) side of the door so the girl's head never blocks the latch & fingers
    cam(&mut s, v(-1.72, 1.15, -0.32), v(-2.22, 1.07, 0.05), 34., 0.003);
    pt(&mut s, v(-1.95, 1.20, -0.35), DADA_G * 0.26, 14., 0.001);
    pt(&mut s, v(-1.70, 1.35, 0.28), ACTOR_K * 0.28, 14., 0.001);
    pt(&mut s, v(-2.35, 1.08, -0.25), RIM_B * 0.30, 14., 0.001);
    let hit = [671, 688, 705]
        .iter()
        .map(|&f0| if fr >= f0 { (-((fr - f0) as f32) * 0.5).exp() } else { 0. })
        .fold(0.0f32, f32::max);
    shake(&mut s, 0.14 * hit + 0.010, 220.);
    s
}

/// Shot 11a (712..756): CU bride's long right hand with chalk stub, her_hand_chalk 0->1 at 722-750.
fn s11a(mut s: St, fr: i32) -> St {
    s.drape = 1.0;
    s.her_hand_chalk = fss(722, 750, fr);
    let u = fss(712, 728, fr);
    let tip = mixv(v(1.15, 0.96, -1.15), v(0.82, 1.00, -0.82), u);
    let mut b = bride_reach(tip);
    breathe(&mut b, fr, 0.3);
    b.mouth = 0.0;
    body(&mut s, &b);
    add_drape(&mut s);
    stick(&mut s, tip, tip + v(-0.025, 0.015, 0.022));
    cam(&mut s, v(0.55, 1.04, -0.52), v(0.92, 0.99, -0.92), 34., 0.003);
    add_corner_lights(&mut s, 0.85, 0.95, 0.85);
    shake(&mut s, 0.012, 221.);
    s
}

/// Shot 11b (756..788): two-shot, eye level of girl, takes chalk at 776.
fn s11b(mut s: St, fr: i32) -> St {
    s.drape = 0.85;
    s.her_hand_chalk = 1.0;
    let tip = v(0.82, 0.92, -0.82);
    let mut b = bride_reach(tip);
    breathe(&mut b, fr, 0.3);
    b.mouth = 0.0;
    body(&mut s, &b);
    add_drape(&mut s);

    let take = fss(770, 778, fr);
    let mut g = girl_stand(0.35, -0.55, v(0.75, 0., -0.65).norm());
    g.hands[0].pos = mixv(g.hands[0].pos, tip + v(-0.06, -0.02, 0.06), take);
    g.open = 1.0 * auto_blink(fr, 76., 5.);
    breathe(&mut g, fr, 0.8);
    body(&mut s, &g);

    cam(&mut s, v(0.02, 1.04, 0.58), v(0.82, 0.88, -0.88), 50., 0.);
    add_corner_lights(&mut s, 0.80, 0.86, 0.80);
    shake(&mut s, 0.012, 222.);
    s
}

/// Shot 12a (788..816): girl writes on window glass, win_word 0->0.55 at 791-812.
fn s12a(mut s: St, fr: i32) -> St {
    let q = flin(791, 812, fr);
    let tip = v(-2.29, 1.38 + 0.04 * (q * 20.).sin(), 1.80 - 0.50 * s.win_word);
    let mut g = girl_write(tip);
    breathe(&mut g, fr, 0.4);
    g.open = 1.0 * auto_blink(fr, 74., 22.);
    body(&mut s, &g);
    stick(&mut s, tip, tip + v(0.052, -0.020, -0.015));
    // Dada's dark shape behind glass
    let (mut d, lo) = dada_window(0.7);
    breathe(&mut d, fr, 0.1);
    dada(&mut s, &d);
    lamp(&mut s, lo, 0.068);
    cam(&mut s, v(-1.35, 1.42, 1.66), v(-2.30, 1.36, 1.62), 40., 0.002);
    pt(&mut s, LAMP_POS, LAMP_K * 0.72, 14., 0.0015);
    pt(&mut s, v(-2.55, 1.48, 1.55), DADA_G * 0.08, 14., 0.001);
    shake(&mut s, 0.014, 223.);
    s
}

/// Shot 12b (816..838): same as 10c camera, NO hands, latch last click 825 and quiver.
fn s12b(mut s: St, fr: i32) -> St {
    cam(&mut s, v(-1.72, 1.15, -0.32), v(-2.22, 1.12, 0.05), 34., 0.003);
    pt(&mut s, v(-1.95, 1.20, -0.35), DADA_G * 0.26, 14., 0.001);
    pt(&mut s, v(-1.70, 1.35, 0.28), ACTOR_K * 0.28, 14., 0.001);
    pt(&mut s, v(-2.35, 1.08, -0.25), RIM_B * 0.30, 14., 0.001);
    let hit = if fr >= 825 { (-((fr - 825) as f32) * 0.45).exp() } else { 0. };
    shake(&mut s, 0.18 * hit + 0.010, 224.);
    s
}

/// Shot 12c (838..864): push to ECU of last stroke ending on 864.
fn s12c(mut s: St, fr: i32) -> St {
    let q = flin(838, 863, fr);
    let tip = v(-2.29, 1.36 + 0.035 * (q * 18.).sin(), 1.80 - 0.50 * s.win_word);
    let mut g = girl_write(tip);
    breathe(&mut g, fr, 0.4);
    body(&mut s, &g);
    stick(&mut s, tip, tip + v(0.052, -0.020, -0.015));
    let u = fss(838, 863, fr);
    cam(&mut s, mixv(v(-1.55, 1.38, 1.45), v(-1.68, 1.37, 1.45), u), v(-2.30, 1.36, 1.43), 30., 0.003);
    pt(&mut s, v(-2.55, 1.48, 1.52), DADA_G * 0.34, 14., 0.001);
    pt(&mut s, LAMP_POS, LAMP_K * 0.75, 14., 0.001);
    shake(&mut s, 0.012, 225.);
    s
}

/// Shot 13a (864..895): static window inside, win_word=1, thumb lands 877, drags 881-894.
fn s13a(mut s: St, fr: i32) -> St {
    s.pillar_dark = true;
    s.win_word = 1.0;
    let tip = if fr < 877 {
        let u = fss(868, 877, fr);
        mixv(v(-2.45, 1.24, 1.44), v(-2.31, 1.35, 1.42), u)
    } else {
        let d = fss(881, 894, fr);
        mixv(v(-2.31, 1.35, 1.42), v(-2.31, 1.35, 1.72), d)
    };
    let (mut p, lo) = dada_press(tip, 0.9);
    breathe(&mut p, fr, 0.1);
    p.open = 0.94 * auto_blink(fr, 85., 40.);
    dada(&mut s, &p);
    lamp(&mut s, lo, 0.078);
    cam(&mut s, v(-1.25, 1.36, 1.55), v(-2.60, 1.36, 1.55), 50., 0.002);
    pt(&mut s, v(-2.48, 1.54, 1.60), DADA_G * 0.05, 14., 0.001);
    pt(&mut s, v(-3.55, 1.95, 1.85), RIM_B * 0.45, 14., 0.001);
    pt(&mut s, v(-1.70, 1.60, 1.75), ACTOR_K * 0.30, 14., 0.001);
    shake(&mut s, 0.008, 226.);
    s
}

/// Shot 13b (895..970): outside wrist CU 895-924, cut inside 925-969 behind word, shirt wipe 952-959, tap 963.
fn s13b(mut s: St, fr: i32) -> St {
    s.strip = true;
    s.win_word = 1.0;
    let tip = if fr >= 952 && fr <= 959 {
        v(-2.64, 1.18, 1.62)
    } else if fr >= 960 {
        let tap = if fr >= 963 { (-((fr - 963) as f32) * 0.6).exp() } else { 0. };
        v(-2.31 + 0.02 * tap, 1.36, 1.60)
    } else {
        v(-2.42, 1.36, 1.62)
    };
    let (mut p, lo) = dada_press(tip, 0.9);
    breathe(&mut p, fr, 0.1);
    p.open = 0.90 * auto_blink(fr, 82., 15.);
    // Look past camera side to ghost after 928
    let lk = fss(926, 934, fr);
    p.hf = mixv(v(1., -0.05, 0.).norm(), v(0.92, -0.08, -0.35).norm(), lk);
    p.gaze = p.hf;
    dada(&mut s, &p);
    if fr < 925 {
        s.amb = AMB_OUT;
        lamp(&mut s, lo, 0.09);
        cam(&mut s, v(-3.45, 1.40, 1.88), v(-2.42, 1.36, 1.62), 38., 0.003);
        pt(&mut s, v(-2.65, 1.45, 1.95), ACTOR_K * 0.22, 14., 0.001);
        pt(&mut s, v(-3.65, 1.85, 1.25), RIM_B * 0.30, 14., 0.001);
    } else {
        s.pillar_dark = true;
        lamp(&mut s, lo, 0.078);
        cam(&mut s, v(-1.40, 1.42, 1.60), v(-2.60, 1.42, 1.57), 38., 0.003);
        pt(&mut s, v(-2.48, 1.54, 1.60), DADA_G * 0.05, 14., 0.001);
        pt(&mut s, v(-3.55, 1.95, 1.85), RIM_B * 0.45, 14., 0.001);
        pt(&mut s, v(-1.70, 1.60, 1.75), ACTOR_K * 0.30, 14., 0.001);
    }
    let tap_hit = if fr >= 963 { (-((fr - 963) as f32) * 0.55).exp() } else { 0. };
    shake(&mut s, 0.10 * tap_hit + 0.012, 227.);
    s
}

/// Shot 14a (970..1030): window inside CU push, mouth with wave B14, dada_amber 0->1 at 1000-1016.
fn s14a(mut s: St, fr: i32) -> St {
    s.pillar_dark = true;
    s.win_word = 1.0;
    s.dada_amber = fss(1000, 1016, fr);
    let (mut p, lo) = dada_window(1.0);
    breathe(&mut p, fr, 0.1);
    p.open = 0.92;
    p.mouth = wave_mouth("B14", s.t);
    dada(&mut s, &p);
    lamp(&mut s, lo, 0.075);
    let u = fss(970, 1029, fr);
    cam(&mut s, mixv(v(-1.72, 1.40, 1.52), v(-1.86, 1.43, 1.54), u), p.head + v(0., -0.02, 0.), 28., 0.004);
    let dim_face = 1.0 - 0.65 * s.dada_amber;
    pt(&mut s, v(-2.46, 1.54, 1.62), DADA_G * (0.09 * dim_face), 14., 0.001);
    pt(&mut s, v(-3.55, 1.95, 1.85), RIM_B * 0.38, 14., 0.001);
    shake(&mut s, 0.010, 228.);
    s
}

/// Shot 14b (1030..1066): 1030-1041 latch CU falling; 1042-1065 window, lantern out, bloom 1042, amber eyes fade by 1062.
fn s14b(mut s: St, fr: i32) -> St {
    if fr <= 1041 {
        cam(&mut s, v(-1.82, 1.12, 0.44), v(-2.25, 1.06, 0.02), 30., 0.003);
        pt(&mut s, v(-1.95, 1.18, 0.40), DADA_G * 0.85, 14., 0.001);
        pt(&mut s, v(-2.35, 1.08, -0.25), RIM_B * 0.65, 14., 0.001);
        chalk_dust(&mut s, v(-2.25, 1.05, 0.02), 1030. / 24., 30, 0.25, 31);
        shake(&mut s, 0.28 * (-((fr - 1030) as f32) * 0.4).exp() + 0.01, 229.);
        return s;
    }
    s.pillar_dark = true;
    s.win_word = 1.0;
    s.dada_amber = 1.0 - fss(1044, 1062, fr);
    let (mut p, _) = dada_window(1.0);
    breathe(&mut p, fr, 0.1);
    p.open = 0.96;
    dada(&mut s, &p);
    s.amb = v(0.003, 0.005, 0.009);
    if fr == 1042 {
        s.exposure = 2.6; // one-frame white bloom
    }
    cam(&mut s, v(-1.62, 1.36, 1.55), v(-2.60, 1.40, 1.55), 36., 0.002);
    pt(&mut s, v(-3.55, 1.95, 1.85), RIM_B * 0.28, 14., 0.001);
    s
}

/// Shot 15 (1066..1128): lane low angle, Dada walks TOWARD camera, steps 1074, 1093, 1112.
fn s15(mut s: St, fr: i32) -> St {
    s.amb = v(0.006, 0.009, 0.015);
    s.rain = 1.4;
    s.win_word = 1.0;
    s.dada_amber = 1.0;
    let u = flin(1066, 1127, fr);
    let x = mix(-4.4, -6.5, u);
    let mut p = stand_base(Who::Dada, x, 0.0, v(-1., 0., 0.));
    let ph = (fr - 1066) as f32 * 0.33;
    for i in 0..2 {
        let q = ph + if i == 0 { 0. } else { 3.14159 };
        p.feet[i] += v(-0.22 * q.sin(), 0.06 * q.cos().max(0.), 0.);
    }
    p.pelvis.1 -= 0.02;
    breathe(&mut p, fr, 0.2);
    dada(&mut s, &p);
    cam(&mut s, v(-8.2, 0.55, -0.10), v(-5.4, 1.20, 0.0), 46., 0.);
    pt(&mut s, v(-1.6, 1.45, 1.55), DADA_G * 2.2, 14., 0.003);
    pt(&mut s, v(-7.2, 2.2, -1.2), RIM_B * 0.95, 14., 0.001);
    let hit = [1074, 1093, 1112]
        .iter()
        .map(|&f0| if fr >= f0 { (-((fr - f0) as f32) * 0.45).exp() } else { 0. })
        .fold(0.0f32, f32::max);
    shake(&mut s, 0.20 * hit + 0.02, 230.);
    s
}

/// Shot 16a (1128..1164): corner two-shot, drape falls 1128-1140, girl asks (wave B16, 1150-1166).
fn s16a(mut s: St, fr: i32) -> St {
    s.drape = 1.0 - fss(1128, 1140, fr);
    s.eye_glow = 1.0;
    let mut b = bride_hide(0.0);
    breathe(&mut b, fr, 0.4);
    b.mouth = 0.0;
    body(&mut s, &b);
    add_drape(&mut s);

    let mut g = girl_stand(0.47, -0.97, v(-0.92, 0., 0.38).norm());
    g.mouth = wave_mouth("B16", s.t);
    g.open = 0.98 * auto_blink(fr, 74., 14.);
    breathe(&mut g, fr, 0.9);
    body(&mut s, &g);

    cam(&mut s, v(-0.36, 1.00, 0.44), v(1.18, 0.88, -1.24), 54., 0.);
    add_corner_lights(&mut s, 0.62, 0.68, 0.65);
    shake(&mut s, 0.012, 231.);
    s
}

/// Shot 16b (1164..1195): ECU torn red hem held in bride's long grey fingers.
fn s16b(mut s: St, fr: i32) -> St {
    s.her_hand_chalk = 1.0;
    let hem_c = v(1.30, 0.95, -1.30);
    let hem_n = v(-0.72, 0.08, 0.68).norm();
    s.hem = Some((hem_c, hem_n, UP));
    let mut p = bride_hide(0.);
    let right = UP.cross(hem_n).norm();
    p.hands[0] = h(hem_c - right * 0.207 - UP * 0.10 + hem_n * 0.04, UP - right * 0.025, hem_n, [0.035; 5], 0.115, 0.6);
    p.hands[1] = h(hem_c + right * 0.071 + UP * 0.259 - hem_n * 0.025, -UP + hem_n * 0.38, -hem_n, [0.09, 0.21, 0.21, 1.15, 1.25], 0.03, 0.91);
    p.epole = [-right - UP, right + UP];
    breathe(&mut p, fr, 0.3);
    p.mouth = 0.0;
    body(&mut s, &p);
    let u = fss(1164, 1194, fr);
    cam(&mut s, mixv(v(0.76, 1.02, -0.74), v(0.84, 1.00, -0.82), u), hem_c, 36., 0.003);
    pt(&mut s, hem_c + hem_n * 0.65 + UP * 0.25, ACTOR_K * 0.72, 14., 0.);
    pt(&mut s, LAMP_POS, LAMP_K * 0.38, 14., 0.);
    pt(&mut s, hem_c - hem_n * 0.65 + UP * 0.35, RIM_B * 0.55, 14., 0.);
    shake(&mut s, 0.010, 232.);
    s
}

/// Shot 17a (1195..1236): MCU ghost eye level, lips shut, throat moves 1199-1207.
fn s17a(mut s: St, fr: i32) -> St {
    s.drape = 0.0;
    s.eye_glow = 0.92;
    let mut b = bride_hide(0.0);
    breathe(&mut b, fr, 0.5);
    b.mouth = 0.0; // lips stay shut
    body(&mut s, &b);
    if (1199..=1207).contains(&fr) {
        let th = 0.004 * ((fr - 1199) as f32 * 1.4).sin();
        s.groups.push(Group::new(vec![c(b.neck + v(-0.02, -0.02, 0.02), b.neck + v(-0.03, -0.06, 0.03), 0.024 + th.abs(), 0.020)], 0.012, mt::SK_N, 2, true));
    }
    let u = fss(1195, 1235, fr);
    cam(&mut s, mixv(v(0.88, 1.20, -0.98), v(0.96, 1.19, -1.08), u), b.head + v(0., -0.02, 0.), 32., 0.004);
    add_corner_lights(&mut s, 0.68, 0.78, 0.85);
    shake(&mut s, 0.010, 233.);
    s
}

/// Shot 17b (1236..1296): push to exact shot 01 camera by 1290, tear 1236-1260, shake from 1273, k->1 by 1288, black 1292-1295.
fn s17b(mut s: St, fr: i32) -> St {
    if fr >= 1292 {
        s.fade = 1.0;
        return s;
    }
    s.drape = fss(1236, 1286, fr);
    s.eye_glow = 1.0;
    let k = fss(1273, 1288, fr);
    let mut p = bride_hide(k);
    breathe(&mut p, fr, 0.0);
    if fr >= 1273 {
        let tr = 0.003 * ((fr as f32) * 1.65).sin() * fss(1273, 1279, fr);
        p.hands[0].pos += v(tr, tr * 0.5, -tr * 0.4);
    }
    // Single grey tear falling on cheek 1236..1260
    if fr <= 1265 {
        let td = fss(1236, 1260, fr);
        s.drop = Some((p.head + v(-0.075, 0.005 - 0.065 * td, 0.042), 0.0032));
    }
    p.mouth = 0.0;
    body(&mut s, &p);
    add_drape(&mut s);

    // Push smoothly into exact camera of frame 0 by 1290
    let u = fss(1236, 1290, fr);
    let c_start = v(0.96, 1.19, -1.08);
    let t_start = p.head + v(0., -0.02, 0.);
    let c_end = p.head + v(-0.74, 0.075, 0.14);
    let t_end = p.head + v(0.02, -0.020, -0.04);
    cam(&mut s, mixv(c_start, c_end, u), mixv(t_start, t_end, u), mix(32., 30., u), 0.004);
    add_corner_lights(&mut s, 0.88, 0.96, 0.92);
    shake(&mut s, 0.015, 201.);
    s
}

type ShotFn = fn(St, i32) -> St;

const SHOTS: &[(i32, i32, ShotFn)] = &[
    (0, 60, s01),
    (60, 108, s02a),
    (108, 170, s02b),
    (170, 186, s03a),
    (186, 242, s03b),
    (242, 257, s04a),
    (257, 275, s04b),
    (275, 290, s04c),
    (290, 326, s05a),
    (326, 353, s05b),
    (353, 396, s06),
    (396, 450, s07),
    (450, 468, s08a),
    (468, 534, s08b),
    (534, 562, s09a),
    (562, 596, s09b),
    (596, 628, s09c),
    (628, 645, s10a),
    (645, 671, s10b),
    (671, 712, s10c),
    (712, 756, s11a),
    (756, 788, s11b),
    (788, 816, s12a),
    (816, 838, s12b),
    (838, 864, s12c),
    (864, 895, s13a),
    (895, 970, s13b),
    (970, 1030, s14a),
    (1030, 1066, s14b),
    (1066, 1128, s15),
    (1128, 1164, s16a),
    (1164, 1195, s16b),
    (1195, 1236, s17a),
    (1236, 1296, s17b),
];

pub fn state(fr: i32) -> St {
    if (9000..=9005).contains(&fr) {
        return set_test(fr);
    }
    if (9100..=9107).contains(&fr) || (9110..=9118).contains(&fr) {
        return char_test(fr);
    }
    let st = nb2_base(fr);
    for &(a, b, f) in SHOTS {
        if fr >= a && fr < b {
            return f(st, fr);
        }
    }
    let mut s = st;
    s.fade = 1.0;
    s
}

/// Set & prop test stills (frames 9000..=9005). No characters.
pub fn set_test(i: i32) -> St {
    let mut st = St::default();
    st.t = 68.4;
    st.rain_t = 68.4;
    st.rain = 0.7;
    st.house2 = 1.;
    st.wipe = 1.;
    st.win = true;
    st.peg = true;
    st.chair = false;
    st.clock_on = false;
    st.phone = None;
    let s = &mut st;
    match i {
        9000 => {
            let u = ss(68.1667, 69.3, 68.4);
            s.rain = 1.2;
            s.exposure = 1.25;
            s.amb = v(0.012, 0.015, 0.022);
            pt(s, v(-2.80, 1.295, -0.07), v(1., 0.515, 0.219) * 1.3, 16., 0.006);
            pt(s, v(-3.6, 1.9, 0.5), v(1., 0.526, 0.228) * 0.85, 12., 0.);
            pt(s, v(-6.5, 3.2, -1.2), v(0.40, 0.60, 1.) * 3.5, 14., 0.001);
            cam(s, v(-4.50 + 0.10 * u, 1.40, -0.02), v(-2.32, 1.33, 0.), 56., 0.);
        }
        9001 => {
            s.rain = 0.9;
            s.win_word = 1.;
            s.exposure = 1.15;
            s.amb = v(0.014, 0.018, 0.026);
            pt(s, v(-1.35, 1.45, 1.55), v(1., 0.68, 0.26) * 2.1, 14., 0.002);
            pt(s, v(-3.6, 1.65, 2.2), v(0.48, 0.68, 1.0) * 1.3, 14., 0.);
            pt(s, v(-3.4, 1.15, 0.85), v(1., 0.62, 0.34) * 0.65, 14., 0.);
            cam(s, v(-3.78, 1.34, 1.60), v(-2.32, 1.325, 1.55), 45., 0.);
        }
        9002 => {
            s.win_word = 1.;
            s.rain = 0.8;
            s.exposure = 1.15;
            s.amb = v(0.016, 0.014, 0.014);
            pt(s, v(-2.9, 1.3, 1.5), v(1., 0.72, 0.28) * 1.35, 14., 0.0015);
            pt(s, v(-1.0, 1.55, 1.25), v(1., 0.66, 0.36) * 0.75, 14., 0.);
            pt(s, v(-1.6, 1.2, 2.0), v(0.48, 0.68, 1.0) * 0.40, 14., 0.);
            cam(s, v(-1.2, 1.38, 1.55), v(-2.30, 1.325, 1.55), 54., 0.);
        }
        9003 => {
            let ol = v(0.55, 0.563, 0.35);
            s.olamp = Some(ol);
            s.win_word = 1.;
            s.exposure = 1.30;
            s.amb = v(0.020, 0.016, 0.015);
            pt(s, ol + v(0.04, 0.09, 0.), v(1., 0.62, 0.24) * 2.2, 14., 0.004);
            pt(s, v(-0.4, 1.8, -0.6), v(1., 0.65, 0.36) * 1.1, 14., 0.);
            pt(s, v(-2.9, 1.35, 1.55), v(1., 0.72, 0.28) * 1.8, 14., 0.);
            cam(s, v(1.9, 1.3, 1.6), v(-0.85, 0.82, 0.48), 64., 0.);
        }
        9004 => {
            s.curtain = 1.;
            s.exposure = 1.05;
            s.amb = v(0.010, 0.012, 0.018);
            pt(s, v(0.55, 1.15, -0.95), v(1., 0.58, 0.22) * 1.25, 14., 0.0015);
            pt(s, v(2.32, 1.85, -1.75), v(0.42, 0.68, 1.0) * 1.35, 14., 0.001);
            cam(s, v(0.45, 1.25, -0.55), v(1.75, 1.25, -2.08), 52., 0.);
        }
        9005 => {
            s.tere = 1.;
            s.rain = 0.6;
            s.exposure = 1.30;
            s.amb = v(0.014, 0.018, 0.026);
            pt(s, v(-3.35, 1.35, 0.05), v(1., 0.68, 0.34) * 2.8, 14., 0.);
            pt(s, v(-3.55, 1.65, 0.95), v(0.50, 0.70, 1.0) * 1.3, 14., 0.);
            cam(s, v(-3.45, 1.24, 0.31), v(-2.32, 1.23, 0.31), 48., 0.);
        }
        _ => {}
    }
    st
}

/// Character & pose test stills (frames 9100..=9107 and 9110..=9118).
pub fn char_test(i: i32) -> St {
    let mut st = St::default();
    st.t = 1.2;
    st.rain_t = 1.2;
    st.rain = 0.7;
    st.house2 = 1.;
    st.win = true;
    st.peg = true;
    st.chair = false;
    st.clock_on = false;
    st.phone = None;
    let s = &mut st;
    let lamp_k = v(1., 0.58, 0.24) * 1.6;
    let actor_k = v(1., 0.60, 0.28) * 0.9;
    let rim_b = v(0.42, 0.62, 1.) * 0.9;
    let dada_g = v(1., 0.66, 0.26) * 1.8;
    let amb_in = v(0.014, 0.016, 0.025);
    s.table = false;
    match i {
        9100 => {
            s.amb = amb_in;
            s.olamp = Some(v(0.55, 0.563, 0.35));
            let p = girl_stand(0.0, 0.0, v(0.85, 0., 0.52).norm());
            body(s, &p);
            let hd = p.head;
            pt(s, hd + v(0.62, 0.28, 0.48), actor_k * 0.35, 14., 0.);
            pt(s, hd + v(-0.55, 0.25, -0.55), rim_b * 0.55, 14., 0.);
            pt(s, v(0.55, 0.75, 0.35), lamp_k * 0.14, 14., 0.);
            cam(s, hd + v(0.50, 0.01, 0.20), hd + v(0., -0.025, 0.), 40., 0.);
        }
        9101 => {
            s.amb = amb_in;
            s.olamp = Some(v(0.55, 0.563, 0.35));
            let p = girl_stand(0.0, 0.0, v(1., 0., 0.));
            body(s, &p);
            let hd = p.head;
            pt(s, hd + v(0.62, 0.28, 0.48), actor_k * 0.45, 14., 0.);
            pt(s, v(0.55, 0.75, 0.35), lamp_k * 0.30, 14., 0.002);
            pt(s, v(-0.85, 1.20, -0.45), rim_b * 0.75, 14., 0.);
            cam(s, v(1.92, 1.12, 0.02), v(0.0, 0.62, 0.0), 46., 0.);
        }
        9102 => {
            s.amb = amb_in;
            s.olamp = Some(v(0.55, 0.563, 0.35));
            let p = girl_flinch(0.0, 0.0, v(0.92, 0., 0.38).norm());
            body(s, &p);
            let hd = p.head;
            pt(s, hd + v(0.60, 0.28, 0.48), actor_k * 0.48, 14., 0.);
            pt(s, v(0.55, 0.75, 0.35), lamp_k * 0.24, 14., 0.002);
            pt(s, hd + v(-0.55, 0.22, -0.50), rim_b * 0.65, 14., 0.);
            cam(s, v(1.12, 0.98, 0.26), hd + v(0., -0.12, 0.), 40., 0.);
        }
        9103 => {
            s.amb = amb_in;
            s.curtain = 0.;
            s.drape = 1.0;
            s.eye_glow = 1.0;
            let p = bride_hide(1.0);
            body(s, &p);
            add_drape(s);
            pt(s, v(0.85, 1.32, -1.18), actor_k * 1.15, 14., 0.001);
            pt(s, v(2.15, 1.65, -1.85), rim_b * 1.05, 14., 0.001);
            pt(s, v(0.55, 0.75, 0.35), lamp_k * 0.85, 14., 0.001);
            cam(s, p.head + v(-0.72, 0.093, 0.419), p.head - UP * 0.024, 32., 0.);
        }
        9104 => {
            s.amb = amb_in;
            s.curtain = 0.;
            s.drape = 0.5;
            s.eye_glow = 1.0;
            s.table = false;
            let p = bride_hide(1.);
            body(s, &p);
            add_drape(s);
            pt(s, v(0.55, 0.75, 0.35), lamp_k * 0.38, 14., 0.002);
            pt(s, v(0.82, 1.28, -0.95), actor_k * 0.58, 14., 0.001);
            pt(s, v(2.25, 1.75, -1.65), rim_b * 0.55, 14., 0.001);
            cam(s, v(0.09, 0.95, -0.25), v(1.45, 0.56, -1.55), 44., 0.);
        }
        9105 => {
            s.amb = amb_in;
            s.pillar_dark = true;
            s.win = true;
            s.win_word = 1.;
            s.rain = 0.8;
            let (p, lo) = dada_window(1.0);
            dada(s, &p);
            lamp(s, lo, 0.078);
            pt(s, v(-2.48, 1.58, 1.62), dada_g * 0.045, 14., 0.001);
            pt(s, v(-3.55, 1.95, 1.85), rim_b * 0.50, 14., 0.001);
            pt(s, v(-1.35, 1.52, 1.25), actor_k * 0.14, 14., 0.001);
            cam(s, v(-1.42, 1.42, 1.55), v(-2.78, 1.40, 1.49), 50., 0.);
        }
        9106 => {
            s.amb = v(0.004, 0.006, 0.009);
            s.house2 = 1.;
            s.wipe = 0.;
            s.rain = 1.0;
            s.strip = true;
            s.win = false;
            let k = (65.8 - 65.25) / 1.75;
            let x = mix(-5.6, -3.75, k);
            let y = mix(-0.22, 0., ss(-4.4, -4.0, x));
            let mut p = stand_base(Who::Dada, x, 0.10, v(1., 0., -0.02));
            for q in [&mut p.pelvis, &mut p.chest, &mut p.neck, &mut p.head] {
                q.1 += y
            }
            p.feet[0].1 += y;
            p.feet[1].1 += y;
            let lo = v(x + 0.12, 0.56 + y, -0.27);
            p.hands[1] = h(lo + v(0., 0.325, 0.), v(0.1, -1., 0.), v(0., 0., 1.), [1.1, 1.25, 1.25, 1.3, 1.3], 0.02, 0.9);
            p.hands[0] = h(v(x - 0.05, 0.92 + y, 0.38), v(0.3, -0.6, 0.6).norm(), v(-1., 0., 0.), [0.2, 0.25, 0.3, 0.35, 0.4], 0.12, 0.5);
            p.epole[0] = v(-0.4, -0.5, 0.8);
            dada(s, &p);
            lamp(s, lo, 0.75);
            s.lights[0].skip = 0.24;
            pt(s, v(-3.4, 2.2, 0.3), v(1., 0.585, 0.298) * 0.25, 10., 0.);
            pt(s, v(x - 0.9, 1.25, 0.85), dada_g * 0.36, 14., 0.);
            pt(s, v(-7.5, 4.2, -2.5), v(0.40, 0.60, 1.) * 1.4, 14., 0.001);
            let u = ss(65.25, 67., 65.8);
            cam(s, mixv(v(-7.4, 1.05, 0.75), v(-6.7, 1.10, 0.62), u), v(-2.6, 1.05, 0.0), 46., 0.);
        }
        9107 => {
            s.amb = amb_in;
            s.her_hand_chalk = 1.0;
            s.olamp = Some(v(0.55, 0.563, 0.35));
            let hem_c = v(1.30, 0.95, -1.30);
            let hem_n = v(-0.72, 0.08, 0.68).norm();
            s.hem = Some((hem_c, hem_n, UP));
            let mut p = bride_hide(0.);
            let right = UP.cross(hem_n).norm();
            p.hands[0] = h(hem_c - right * 0.207 - UP * 0.10 + hem_n * 0.04, UP - right * 0.025, hem_n, [0.035; 5], 0.115, 0.6);
            p.hands[1] = h(
                hem_c + right * 0.071 + UP * 0.259 - hem_n * 0.025,
                -UP + hem_n * 0.38,
                -hem_n,
                [0.09, 0.21, 0.21, 1.15, 1.25],
                0.03,
                0.91,
            );
            p.epole = [-right - UP, right + UP];
            body(s, &p);
            pt(s, hem_c + hem_n * 0.65 + UP * 0.25, actor_k * 0.42, 14., 0.);
            pt(s, v(0.55, 0.75, 0.35), lamp_k * 0.20, 14., 0.);
            pt(s, hem_c - hem_n * 0.65 + UP * 0.35, rim_b * 0.50, 14., 0.);
            cam(s, hem_c + hem_n * 0.92 - right * 0.05, hem_c + UP * 0.05 - right * 0.05, 52., 0.);
        }
        9110..=9118 => {
            s.amb = amb_in;
            s.rain = 0.2;
            let f = v(1., 0., 0.);
            let (p, eye, target, angle) = match i {
                9110 | 9111 => {
                    let p = if i == 9110 { girl_sit(0., 0., f) } else { girl_fall(0., 0., f) };
                    (p, v(1.24, 0.69, 1.18), v(0.10, 0.36, 0.), 42.)
                }
                9112 | 9113 => {
                    let tip = v(-2.29, 1.16, 1.45);
                    let p = if i == 9112 {
                        girl_latch(0.8)
                    } else {
                        stick(s, tip, tip + v(0.055, -0.02, -0.015));
                        girl_write(tip)
                    };
                    let z = p.pelvis.2;
                    (p, v(-1.27, 0.97, z - 1.68), v(-2.08, 0.62, z), 45.)
                }
                9114 => (bride_cover(1.), v(0.13, 1.12, -0.9), v(1.44, 0.74, -1.57), 51.),
                9115 => {
                    s.door = [1.5, 1.5];
                    (bride_rush(0.6), v(2.21, 1.29, 1.85), v(0.18, 0.8, -0.4), 54.)
                }
                9116 => (bride_reach(v(0.43, 0.44, -1.25)), v(-0.31, 1.05, 0.44), v(1.08, 0.54, -1.51), 49.),
                9117 => {
                    let (p, o) = dada_press(v(-2.31, 1.37, 1.69), 0.8);
                    lamp(s, o, 0.078);
                    (p, v(-0.78, 1.42, 1.51), v(-2.78, 1.37, 1.51), 46.)
                }
                _ => {
                    let eye = v(-3.24, 1.48, 1.39);
                    let tip = v(-2.35, 1.35, 0.05);
                    stick(s, tip, tip + v(-0.055, -0.04, 0.045));
                    (dada_write_blind(tip, 0., eye), eye, v(-2.65, 1.29, 0.), 50.)
                }
            };
            body(s, &p);
            if i == 9115 || i == 9116 {
                pt(s, target + v(0.64, 0.61, 0.69), actor_k * 1.28, 14., 0.);
            }
            if i == 9117 {
                pt(s, p.head + v(0.32, 0.14, 0.08), actor_k * 0.14, 14., 0.);
            }
            pt(s, mixv(eye, p.head, 0.48) + UP * 0.32, actor_k * 0.82, 14., 0.);
            pt(s, p.head + v(0.17, 0.54, -0.52), rim_b * 0.43, 14., 0.);
            cam(s, eye, target, angle, 0.);
        }
        _ => {}
    }
    st
}
