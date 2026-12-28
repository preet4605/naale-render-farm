//! The film: one function from frame number to world state.
//! Naale Baa Part 3 (75.500 s locked narrator-led cut):
//! frames 0..1812 @ 24 fps (end exclusive), 1080x1920.
//!
//! Color progression:
//!   0..1150     -> 1900 K kerosene lantern low-key (faces clearly readable)
//!   1150..1368  -> 5200 K dawn haze (dawn 0.0 -> 0.75)
//!   1368..1812  -> 5400 K morning sunlight (dawn 1.0, unlit lantern)
use crate::ep3_baraati::add_young_dada;
use crate::ep3_village::add_lane_lights;
use crate::m::*;
use crate::poses::*;
use crate::scene::*;
use std::sync::OnceLock;

const UP: V = v(0., 1., 0.);
const WARM_1900K: V = v(1.0, 0.48, 0.13);
const ACTOR_K: V = v(1.0, 0.56, 0.24);
const RIM_B: V = v(0.42, 0.62, 1.0);
const DAWN_5200K: V = v(0.78, 0.86, 0.98);
const SUN_5400K: V = v(1.0, 0.94, 0.84);
const SKY_FILL: V = v(0.62, 0.76, 0.98);
const DADA_G: V = v(1.0, 0.66, 0.26);
const AMB_IN: V = v(0.012, 0.012, 0.017);
const AMB_OUT: V = v(0.011, 0.015, 0.024);

// Tabletop showcase coordinates on sheltered stone surface (matching ep3_props::test_state).
const SILL_CARD_O: V = v(-0.068, 0.0032, -1.53);
const SILL_CARD_N: V = UP;
const SILL_CARD_UP: V = v(0.06, 0.0, -0.998);
const SILL_POCKET_O: V = v(-0.115, 0.0008, -1.45);
const SILL_CALL_O: V = v(0.078, 0.0046, -1.53);
const SILL_LAMP_O: V = v(-0.34, 0.0, -1.68);
const SILL_THREAD_A: V = v(-0.092, 0.007, -1.770);
const SILL_THREAD_B: V = v(-0.080, 0.0055, -1.618);
const SILL_THREAD_C: V = v(-0.004, 0.0050, -1.525);
const SILL_THREAD_D: V = v(0.042, 0.0055, -1.525);

fn flick(t: f32) -> f32 {
    1. + 0.05 * (t * 11.).sin() + 0.04 * (t * 17.3 + 1.).sin() + 0.05 * (noise(v(t * 6., 0., 0.)) - 0.5)
}

fn pt(st: &mut St, p: V, c: V, soft: f32, fog: f32) {
    st.lights.push(Light { p, c, dir: UP, ci: 0., co: -2., soft, fog, skip: 0.05 })
}

fn lamp(st: &mut St, o: V, pw: f32) {
    let k = flick(st.t);
    st.lantern = Some(o);
    st.lit = if pw > 0. { k } else { 0. };
    if pw > 0. {
        st.lights.push(Light {
            p: o + v(0., 0.125, 0.),
            c: WARM_1900K * (pw * k),
            dir: UP,
            ci: 0.,
            co: -2.,
            soft: 14.,
            fog: 0.0016,
            skip: 0.12,
        });
    }
}

fn shake(st: &mut St, a: f32, seed: f32) {
    let t = st.t;
    let q = |k: f32| noise(v(t * 9., seed, k)) - 0.5;
    let e = v(q(1.), q(2.), q(3.)) * (a * 0.05);
    st.cam += e;
    st.tgt += v(q(4.), q(5.), q(6.)) * (a * 0.05);
    st.roll += q(7.) * a * 2.5
}

fn cam(st: &mut St, c: V, t: V, fov: f32) {
    st.cam = c;
    st.tgt = t;
    st.fov = fov;
    st.dof = 0.0;
    st.focus = (t - c).len()
}

fn chalk_dust(st: &mut St, o: V, t0: f32, n: i32, spread: f32, seed: i32) {
    for i in 0..n {
        let r = |k| hash(i, k, seed);
        let a = st.t - t0 - r(1) * 0.8;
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
        st.parts.push(Part { p, r: 0.0009 + 0.0016 * r(8), c: v(0.76, 0.76, 0.73) * (k * 0.8) })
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

/// Place a warm key light 0.75 m from `head`, ~40 deg side and ~20 deg above, along `front`.
fn actor_key_pos(head: V, front: V, side_sign: f32) -> V {
    let f = front.norm();
    let rt = side(f);
    let dir = (f * 0.766 + rt * (0.643 * side_sign)).norm();
    head + dir * 0.75 + UP * 0.27
}

/// Add a 3-point lighting rig tailored for readable skin tones in 1900 K night, 5200 K haze, or 5400 K sun.
fn actor_lights(st: &mut St, head: V, front: V, side_sign: f32, key_c: V, fill_c: V, rim_c: V, fog: f32) {
    let f = front.norm();
    let rt = side(f);
    let kp = actor_key_pos(head, f, side_sign);
    let fp = head + (f * 0.65 - rt * (0.76 * side_sign)).norm() * 0.95 + UP * 0.22;
    let rp = head - f * 0.75 + rt * (0.45 * side_sign) + UP * 0.55;
    pt(st, kp, key_c, 12., fog);
    pt(st, fp, fill_c, 14., 0.0);
    pt(st, rp, rim_c, 12., 0.0);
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
    let hay = if let Some(ti) = WAVE_JSON.find("\"talk\"") {
        &WAVE_JSON[ti..]
    } else {
        WAVE_JSON
    };
    let pos = hay.find(&needle).or_else(|| WAVE_JSON.find(&needle))?;
    let slice = if hay.find(&needle).is_some() {
        &hay[pos..]
    } else {
        &WAVE_JSON[pos..]
    };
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
        for b in ["B04", "B06", "B10", "B11", "B13", "B14", "B15", "B17", "B20", "B25", "B26"] {
            if let Some(cl) = parse_clip(b) {
                clips.push(cl);
            }
        }
        WaveData { fps, clips }
    })
}

/// Returns voice envelope in 0..1 (scaled into 0.3..0.82 when active for visible lip shapes).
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

fn breathe(p: &mut Pose, fr: i32, phase: f32) {
    let b = 0.003 * ((fr as f32 / 24.0) * 1.9 + phase).sin();
    p.chest.1 += b;
    p.neck.1 += b * 0.7;
    p.head.1 += b * 0.5;
}

fn auto_blink(fr: i32, period_fr: f32, offset_fr: f32) -> f32 {
    let u = (fr as f32 + offset_fr).rem_euclid(period_fr);
    let d = u.min(period_fr - u);
    1. - ss(2.2, 0.8, d)
}

/// Base Ep 3 state initialized from Part 2's house2 exterior/interior setting.
fn ep3_base(fr: i32) -> St {
    let mut s = St::default();
    let t = fr as f32 / 24.0;
    s.t = t;
    s.rain_t = t;
    s.rain = if fr < 1180 {
        0.30
    } else if fr < 1368 {
        mix(0.30, 0.08, flin(1180, 1368, fr))
    } else {
        0.0
    };
    s.house2 = 1.0;
    s.win = true;
    s.win_word = 1.0;
    s.wipe = 1.0;
    s.peg = true;
    s.chair = false;
    s.table = false;
    s.mat_on = false;
    s.clock_on = false;
    s.clock = 0.0;
    s.olamp = None;
    s.phone = None;
    s.curtain = 0.0;
    s.door = [0.0, 0.0];
    s.latch = 0.0;
    s.dof = 0.0;
    s.amb = AMB_IN;
    s.exposure = 1.04;
    s.fade = 0.0;
    s
}

fn card_uv_point(o: V, normal: V, up: V, u: f32, w: f32) -> V {
    let n = normal.norm();
    let r = up.cross(n).norm();
    let uaxis = n.cross(r);
    o + r * ((u - 0.5) * 0.13) + uaxis * ((0.5 - w) * 0.18) + n * 0.003
}

fn b12_card_contact(fr: i32) -> (f32, f32, f32, V) {
    if fr < 752 {
        let k = flin(724, 750, fr);
        let u_uv = mix(0.20, 0.33, k);
        let w_uv = mix(0.52, 0.59, k);
        let t_pos = card_uv_point(SILL_CARD_O, SILL_CARD_N, SILL_CARD_UP, u_uv, w_uv);
        (k, mix(0.15, 0.90, k), mix(0.95, 0.15, k), t_pos)
    } else {
        let k = flin(752, 772, fr);
        let u_uv = mix(0.20, 0.32, k);
        let w_uv = mix(0.49, 0.62, k) + 0.015 * (k * std::f32::consts::PI).sin();
        let t_pos = card_uv_point(SILL_CARD_O, SILL_CARD_N, SILL_CARD_UP, u_uv, w_uv);
        (mix(0.85, 0.0, k), mix(0.90, 0.15, k), mix(0.15, 0.95, k), t_pos)
    }
}

/// Set up the tabletop card + pocket photo + threads props on the sheltered stone surface.
fn setup_sill_card(s: &mut St, smear: f32, wipe: f32, pfade: f32, tension: f32, snap: f32) {
    s.ep3_props.active = true;
    s.ep3_props.card = Some((SILL_CARD_O, SILL_CARD_N, SILL_CARD_UP.norm()));
    s.ep3_props.card_smear = smear;
    s.ep3_props.card_wipe = wipe;
    s.ep3_props.pocket_photo = Some((SILL_POCKET_O, UP, v(-0.25, 0.0, -0.968).norm()));
    s.ep3_props.pocket_fade = pfade;
    s.ep3_props.threads = vec![(SILL_THREAD_A, SILL_THREAD_B), (SILL_THREAD_C, SILL_THREAD_D)];
    s.ep3_props.thread_tension = tension;
    s.ep3_props.thread_snap = snap;
    s.ep3_props.photo_frame = None;
    s.ep3_props.call_screen = None;
}

/// Soft tabletop lighting for the sheltered stone sill (3 lights, crisp & glare-free).
fn sill_lights(s: &mut St, lantern_pw: f32, dawn: f32) {
    let d = sat(dawn);
    if lantern_pw > 0.01 {
        s.lantern = Some(SILL_LAMP_O);
        s.lit = flick(s.t);
        pt(s, SILL_LAMP_O + v(0.0, 0.22, 0.12), WARM_1900K * (lantern_pw * flick(s.t)), 14., 0.0014);
    } else {
        s.lantern = Some(SILL_LAMP_O);
        s.lit = 0.0;
    }
    let fill_c = mixv(v(0.92, 0.84, 0.76) * 0.30, DAWN_5200K * 0.42, d);
    let rim_c = mixv(RIM_B * 0.14, SKY_FILL * 0.28, d);
    pt(s, v(0.32, 0.58, -1.12), fill_c, 10., 0.0);
    pt(s, v(0.45, 0.42, -2.02), rim_c, 12., 0.0);
}

// =========================================================================
// Shot 1: N1 (0..169, 0.000-7.050 s) — Opening Hook on Sill + Stitched Bride Reflection
// =========================================================================
fn shot_n1(mut s: St, fr: i32) -> St {
    s.rain = 0.25;
    s.inside = true;
    s.ep3_stitch = 1.0;
    s.eye_glow = 0.58;
    s.strip = true;
    s.amb = v(0.018, 0.015, 0.017);
    s.exposure = 1.12;

    if fr < 108 {
        // Card + worn photo + Dada's chalk-white right hand & red-and-gold wrist strip (NO Dada face).
        let u = fss(0, 107, fr);
        let t = fr as f32 / 24.0;
        let tap = 0.0035 * (t * 2.4).sin();
        let flex = 0.008 * (t * 1.9 + 0.6).sin();
        setup_sill_card(&mut s, 0.0, 0.0, 0.12, 0.92, 0.0);
        // Subtle paper flex tilt as fingers shift against the card edge.
        s.ep3_props.card = Some((
            SILL_CARD_O + v(0.0, 0.0008 * (1.0 + flex * 20.0).max(0.0), 0.0),
            v(0.018 * flex, 1.0, -0.012 * flex).norm(),
            v(0.06, 0.0, -0.998).norm(),
        ));
        sill_lights(&mut s, 0.62, 0.0);

        let hd = h(
            v(0.130 - 0.010 * u, 0.030 + tap, -1.522 + 0.006 * (t * 1.5).cos()),
            v(-0.78, -0.04 - 0.05 * flex * 8.0, -0.62).norm(),
            v(0.0, -1.0, 0.0),
            [
                0.10 + 0.06 * (t * 2.2).sin(),
                0.28 + 0.09 * (t * 2.0 + 0.3).sin(),
                0.36 + 0.09 * (t * 2.0 + 0.8).sin(),
                0.42 + 0.08 * (t * 2.0 + 1.3).sin(),
                0.48 + 0.07 * (t * 2.0 + 1.8).sin(),
            ],
            0.04 + 0.015 * (t * 1.7).sin().abs(),
            0.90,
        );
        s.hand(&hd, 1.0, true, Who::Dada);
        white_thumb(&mut s, &hd);
        let el = hd.pos + v(0.24, 0.04, 0.16);
        let ax = (hd.pos - el).norm();
        let cuff = hd.pos - ax * 0.064;
        s.groups.push(Group::new(vec![c(hd.pos, mixv(hd.pos, el, 0.55), 0.025, 0.034)], 0.016, mt::SK_D, 1, false));
        s.groups.push(Group::new(vec![c(cuff, el, 0.044, 0.056)], 0.024, mt::SHIRT_D, 3, false));
        let wc = hd.pos - ax * 0.016;
        s.groups.push(Group::new(vec![c(wc - ax * 0.016, wc + ax * 0.016, 0.033, 0.033)], 0.001, mt::STRIP, 10, false));
        motes(&mut s, v(0.0, 0.18, -1.55), v(0.55, 0.30, 0.45), 18, WARM_1900K * 0.45);

        cam(&mut s, mixv(v(0.02, 0.40, -1.00), v(0.0, 0.31, -1.16), u), v(-0.02, 0.05, -1.56), mix(44.0, 39.0, u));
        shake(&mut s, 0.008, 301.);
    } else {
        // Rack attention into mirrored glass-pane reflection of the stitched bride shrinking & covering throat.
        s.win = true;
        s.win_word = 1.0;
        s.amb = v(0.011, 0.014, 0.022);
        s.exposure = 1.04;
        let u = fss(108, 168, fr);
        let shrink = fss(114, 158, fr);
        let mut b = bride_hide(0.25 + 0.35 * shrink);
        let base = v(-1.76 + 0.14 * shrink, 0.0, 1.55);
        b.pelvis = base + UP * 0.68;
        b.chest = base + UP * 1.16;
        b.neck = base + UP * 1.38;
        b.head = base + UP * 1.52;
        b.hf = v(-0.92, -0.06 - 0.08 * shrink, -0.38).norm();
        b.gaze = b.hf;
        b.side = side(b.hf);
        b.hside = b.side;
        b.feet = [base + b.side * 0.10 + UP * 0.06, base - b.side * 0.10 + UP * 0.06];
        // Raise hands defensively to cover her throat as she recoils from the unseen thumb.
        let throat = b.neck + b.hf * 0.085 - UP * 0.02;
        b.hands[0] = h(
            mixv(b.chest + b.hf * 0.16 + b.side * 0.08 + UP * 0.10, throat + b.side * 0.04, shrink),
            (UP - b.side * 0.55 + b.hf * 0.25).norm(),
            -b.hf,
            [0.35, 0.55, 0.60, 0.65, 0.70],
            0.03,
            0.65,
        );
        b.hands[1] = h(
            mixv(b.chest + b.hf * 0.15 - b.side * 0.09 + UP * 0.07, throat - b.side * 0.045 - UP * 0.02, shrink),
            (UP + b.side * 0.55 + b.hf * 0.25).norm(),
            -b.hf,
            [0.35, 0.50, 0.58, 0.62, 0.68],
            0.03,
            0.60,
        );
        b.open = 1.04 + 0.08 * shrink;
        b.mouth = 0.0;
        breathe(&mut b, fr, 0.5);
        body(&mut s, &b);

        // Glass-edge highlight motes to sell reflection through the rain-wet pane (NO Dada face).
        motes(&mut s, v(-2.30, 1.38, 1.55), v(0.06, 0.45, 0.36), 16, RIM_B * 0.55);
        cam(&mut s, mixv(v(-2.72, 1.44, 1.42), v(-2.58, 1.46, 1.48), u), b.head + v(0.0, -0.08, 0.0), mix(36.0, 32.0, u));
        pt(&mut s, v(-2.55, 1.58, 1.24), WARM_1900K * 0.78, 12., 0.0014);
        pt(&mut s, v(-1.42, 1.66, 1.98), RIM_B * 0.92, 12., 0.0);
        pt(&mut s, v(-2.12, 1.50, 1.28), SKY_FILL * 0.38, 14., 0.0);
        shake(&mut s, 0.008, 301.);
    }
    s
}

// =========================================================================
// Shot 2: B03 (169..204, 7.050-8.500 s) — Visible Knuckles Contact f173/183 + Bride Flinches
// =========================================================================
fn shot_b03(mut s: St, fr: i32) -> St {
    s.inside = true;
    s.ep3_stitch = 1.0;
    s.eye_glow = 0.82;
    s.rain = 0.35;
    s.win = true;
    s.win_word = 1.0;
    s.amb = v(0.012, 0.015, 0.022);

    let k1 = if fr >= 173 { (-((fr - 173) as f32) * 0.40).exp() } else { 0.0 };
    let k2 = if fr >= 183 { (-((fr - 183) as f32) * 0.40).exp() } else { 0.0 };
    let knock = k1.max(k2);
    s.door = [knock * 0.012 * ((fr as f32) * 2.8).sin(), 0.0];

    // Unseen Dada's knuckles knocking on outer pane/frame edge at f173 & f183 (NO Dada face).
    let strike = if fr <= 173 {
        fss(169, 173, fr)
    } else if fr <= 179 {
        1.0 - fss(173, 178, fr)
    } else if fr <= 183 {
        fss(179, 183, fr)
    } else {
        1.0 - fss(183, 192, fr)
    };
    let kx = mix(-2.40, -2.322, strike);
    let fist = h(
        v(kx - 0.045, 1.33, 1.30),
        v(0.96, 0.05, 0.24).norm(),
        v(0.0, 0.22, -0.97).norm(),
        [0.95, 1.55, 1.60, 1.60, 1.55],
        0.02,
        0.85,
    );
    s.hand(&fist, 1.0, true, Who::Dada);
    white_thumb(&mut s, &fist);
    let fel = fist.pos + v(-0.22, -0.06, -0.14);
    let fax = (fist.pos - fel).norm();
    s.groups.push(Group::new(vec![c(fist.pos, mixv(fist.pos, fel, 0.55), 0.026, 0.036)], 0.018, mt::SK_D, 1, false));
    s.groups.push(Group::new(vec![c(fist.pos - fax * 0.032, fist.pos - fax * 0.002, 0.034, 0.034)], 0.001, mt::STRIP, 10, false));
    s.groups.push(Group::new(vec![c(fist.pos - fax * 0.062, fel, 0.044, 0.056)], 0.024, mt::SHIRT_D, 3, false));

    // Bride standing inside behind glass pane, flinching back on each knock.
    let recoil = 0.14 * fss(173, 178, fr) + 0.10 * fss(183, 189, fr);
    let mut b = bride_hide(0.35 + 0.30 * recoil);
    let base = v(-1.72 + recoil, 0.0, 1.55);
    b.pelvis = base + UP * 0.68;
    b.chest = base + UP * 1.16;
    b.neck = base + UP * 1.38;
    b.head = base + UP * 1.52;
    b.hf = v(-0.92, -0.05, -0.38).norm();
    b.gaze = b.hf;
    b.side = side(b.hf);
    b.hside = b.side;
    b.feet = [base + b.side * 0.10 + UP * 0.06, base - b.side * 0.10 + UP * 0.06];
    b.hands[0].pos = b.chest + b.hf * 0.16 + UP * (0.14 + 0.05 * knock);
    b.hands[1].pos = b.chest + b.hf * 0.14 - b.side * 0.10 + UP * (0.09 + 0.04 * knock);
    b.open = 1.05 + 0.15 * knock;
    b.mouth = 0.0;
    breathe(&mut b, fr, 0.9);
    body(&mut s, &b);

    for (q, f0) in [(0, 173), (1, 183)] {
        if fr >= f0 {
            let a = (fr - f0) as f32 / 24.0;
            for i in 0..32 {
                let r = |m| hash(i, m, 60 + q);
                let p = v(-2.17 + 0.10 * r(2) + a * 0.08, 1.98 - 0.8 * r(3) * r(3) - a * (0.12 + 0.2 * r(4)) - a * a * 0.8, 1.25 + (r(5) - 0.5) * 0.8);
                s.parts.push(Part { p, r: 0.0022 + 0.003 * r(6), c: v(0.32, 0.20, 0.11) * (0.6 * sat(1.4 - a)) });
            }
        }
    }

    cam(&mut s, v(-2.68, 1.44, 1.42), b.head + v(-0.08, -0.06, -0.04), 36.0 - 1.8 * knock);
    pt(&mut s, v(-2.55, 1.58, 1.24), WARM_1900K * (1.10 * (1.0 - 0.22 * knock)), 12., 0.0014);
    pt(&mut s, v(-1.45, 1.65, 1.95), RIM_B * 1.10, 12., 0.0);
    pt(&mut s, v(-1.95, 1.22, 1.05), ACTOR_K * 0.48, 14., 0.0);
    shake(&mut s, 0.28 * knock + 0.010, 302.);
    s
}

// =========================================================================
// Shot 3: B04 (204..240, 8.500-10.000 s) — Girl Points at KAL AAO Inside Glass
// =========================================================================
fn shot_b04(mut s: St, fr: i32) -> St {
    s.inside = true;
    s.win = true;
    s.win_word = 1.0;
    s.rain = 0.25;
    s.amb = v(0.014, 0.016, 0.022);

    let tip = v(-2.28, 1.32, 1.52);
    let mut g = girl_write(tip);
    let f = v(-0.94, 0.04, -0.34).norm();
    g.hf = f;
    g.gaze = v(-0.98, 0.0, -0.18).norm();
    g.mouth = wave_mouth("B04", s.t);
    g.open = 0.98 * auto_blink(fr, 76., 18.);
    g.brow = 0.25;
    breathe(&mut g, fr, 0.4);
    body(&mut s, &g);

    let u = fss(204, 239, fr);
    cam(&mut s, mixv(v(-2.90, 1.26, 1.44), v(-2.82, 1.24, 1.48), u), g.head + v(-0.08, -0.02, 0.02), 36.0);
    actor_lights(&mut s, g.head, g.hf, -1.0, WARM_1900K * 1.15, RIM_B * 0.52, SKY_FILL * 0.72, 0.0010);
    shake(&mut s, 0.008, 303.);
    s
}

// =========================================================================
// Shot 4: N_P8 (240..300, 10.000-12.500 s) — Red-Gold Wrist & Torn Hem Taut + Clock Ticking to 12:00
// =========================================================================
fn shot_np8(mut s: St, fr: i32) -> St {
    s.inside = true;
    s.clock_on = true;
    s.strip = true;
    s.drape = 0.0;
    s.amb = v(0.014, 0.014, 0.020);

    let u = fss(240, 299, fr);
    let pulse = 1.0 + 0.18 * ((fr - 240) as f32 * 0.22).sin().abs();

    if fr < 272 {
        // Inside close-up: real visible red-gold wrist endpoint (left) & torn sari hem endpoint (right).
        let taut = fss(240, 268, fr);
        let pull = 0.032 * taut;
        let wrist_p = v(-0.155 - pull * 0.5, 1.24, -1.77);
        let hem_p = v(0.115 + pull * 0.5, 1.24, -1.77);
        let el_p = wrist_p + v(-0.22, -0.06, 0.12);
        let ax = (wrist_p - el_p).norm();
        s.groups.push(Group::new(vec![c(wrist_p, mixv(wrist_p, el_p, 0.55), 0.025, 0.034)], 0.016, mt::SK_D, 1, false));
        s.groups.push(Group::new(vec![c(wrist_p - ax * 0.034, wrist_p + ax * 0.004, 0.034, 0.034)], 0.001, mt::STRIP, 10, false));
        s.groups.push(Group::new(vec![c(wrist_p - ax * 0.066, el_p, 0.044, 0.056)], 0.024, mt::SHIRT_D, 3, false));
        // Visible torn indigo/zari sari hem endpoint on right.
        s.hem = Some((hem_p + v(0.08, 0.0, -0.01), v(-0.18, 0.08, 0.98).norm(), UP));

        s.ep3_props.active = true;
        s.ep3_props.card = None;
        s.ep3_props.pocket_photo = None;
        s.ep3_props.photo_frame = None;
        s.ep3_props.call_screen = None;
        s.ep3_props.threads = vec![
            (wrist_p + v(0.012, 0.008, 0.0), hem_p - v(0.035, 0.004, 0.0)),
            (wrist_p + v(0.012, -0.010, 0.004), hem_p - v(0.035, 0.018, 0.004)),
        ];
        s.ep3_props.thread_tension = mix(0.22, 1.0, taut);
        s.clock = -0.032;
        cam(&mut s, mixv(v(0.0, 1.26, -1.16), v(-0.02, 1.25, -1.24), u), v(0.0, 1.24, -1.78), 36.0);
        pt(&mut s, v(-0.26, 1.38, -1.42), WARM_1900K * (0.95 * pulse), 12., 0.0012);
        pt(&mut s, v(0.32, 1.44, -1.48), RIM_B * 0.48, 12., 0.0);
    } else {
        // Wall clock visibly ticking into midnight 12:00 (stepped tick toward exact 0.0).
        let tick = ((fr - 272) / 6).clamp(0, 3) as f32 / 3.0;
        s.clock = mix(-0.025, 0.0, tick);
        let jolt = if fr == 278 || fr == 284 || fr == 290 { 0.14 } else { 0.0 };
        let v_u = fss(272, 299, fr);
        cam(&mut s, mixv(v(-0.52, 1.93, -1.46), v(-0.54, 1.95, -1.56), v_u), v(-0.55, 1.95, -2.17), 32.0 - 0.8 * jolt);
        pt(&mut s, v(-0.85, 2.08, -1.72), WARM_1900K * (0.90 * pulse), 12., 0.0010);
        pt(&mut s, v(-0.12, 2.12, -1.68), RIM_B * 0.42, 12., 0.0);
    }
    shake(&mut s, 0.010, 304.);
    s
}

// =========================================================================
// Shot 5: B05_HIT (300..336, 12.500-14.000 s) — 2-Frame Impact + Low-Angle Lantern Sweep Reveal
// =========================================================================
fn shot_b05_hit(mut s: St, fr: i32) -> St {
    s.inside = false;
    s.rain = 0.36;
    s.strip = true;
    s.ep3_village.enabled = true;
    s.ep3_village.ignite_wave = flin(300, 326, fr);
    s.ep3_village.snuff_wave = 0.0;
    s.ep3_village.dawn = 0.0;
    s.amb = v(0.014, 0.019, 0.030);
    s.exposure = 1.02;

    let hit_kick = (-((fr - 300) as f32) * 0.28).exp();
    // Part 1-style 2-frame impact hit on f300..=301.
    if fr == 300 {
        s.invert = true;
    } else if fr == 301 {
        s.mono = true;
        s.exposure = 1.18;
    }

    let mut p = stand_base(Who::Dada, -2.78, 1.55, v(-0.82, 0.0, -0.56).norm());
    let right = p.side;
    let fwd = UP.cross(right).norm();
    let lo = p.chest - right * 0.28 + fwd * 0.20 - UP * 0.08;
    lantern_grip(&mut p, lo);
    p.epole = [
        (right * 0.92 - UP * 0.35 - fwd * 0.25).norm(),
        (-right * 0.92 - UP * 0.35 - fwd * 0.25).norm(),
    ];
    // Dada's head turns from lane profile into the lantern sweep so full face reveals cleanly.
    let turn = fss(302, 322, fr);
    let f = mixv(v(-0.96, 0.02, 0.28), v(-0.82, 0.04, -0.56), turn).norm();
    p.hf = f;
    p.gaze = f;
    p.open = 0.92;
    p.brow = 0.32;
    breathe(&mut p, fr, 0.1);
    dada(&mut s, &p);
    // Restrained lantern & key power so skin/shoulder never clip around f312.
    lamp(&mut s, lo, 0.68 + 0.16 * hit_kick);

    add_lane_lights(&mut s);
    let u = fss(302, 335, fr);
    // Low angle OUTSIDE on porch (x < -2.30, zero wall occlusion!).
    cam(&mut s, mixv(v(-3.76, 1.12, 0.78), v(-3.64, 1.16, 0.86), u), p.head + v(0.0, -0.02, 0.0), 40.0 - 3.2 * hit_kick);
    // Softer warm 1900 K key protecting skin highlights + cool moonlight rim.
    pt(&mut s, v(-3.46, 1.56, 0.90), WARM_1900K * (0.72 + 0.12 * hit_kick), 16., 0.0010);
    pt(&mut s, v(-2.48, 1.85, 2.35), RIM_B * 0.82, 14., 0.0);
    shake(&mut s, if fr <= 301 { 0.36 } else { 0.18 * hit_kick + 0.012 }, 305.);
    s
}

fn girl_shoulder(g: &Pose, i: usize) -> V {
    let s = if i == 0 { 1.0 } else { -1.0 };
    g.chest + g.side.norm() * (s * 0.097) + (g.chest - g.pelvis).norm() * 0.038
}

fn b06_bride_left_forearm(b: &Pose) -> (V, V) {
    let b_up = (b.chest - b.pelvis).norm();
    let b_sho_l = b.chest - b.side.norm() * 0.19 + b_up * 0.09;
    let b_wr_l = b.hands[1].pos;
    let b_el_l = ik(b_sho_l, b_wr_l, 0.56, 0.60, b.epole[1]);
    (b_el_l, b_wr_l)
}

fn b06_tug_poses(fr: i32) -> (Pose, Pose, f32) {
    let tug = fss(364, 386, fr);
    let mut b = bride_hide(0.15);
    let bbase = v(-1.62 - 0.10 * tug, 0.0, 0.36);
    b.pelvis = bbase + UP * 0.68;
    b.chest = bbase + UP * 1.16;
    b.neck = bbase + UP * 1.38;
    b.head = bbase + UP * 1.52;
    b.hf = v(-0.96, -0.06, -0.26).norm();
    b.gaze = b.hf;
    b.side = side(b.hf);
    b.hside = b.side;
    b.feet = [bbase + b.side * 0.10 + UP * 0.06, bbase - b.side * 0.10 + UP * 0.06];
    b.hands[0].pos = b.pelvis + b.hf * 0.26 + UP * 0.12;
    // Stage bride's nearest (left, -b.side/+Z) forearm toward the girl with elbow tucked back inside room.
    let b_wr_l = b.chest + v(0.16, -0.22, 0.18);
    b.epole[1] = v(-0.90, -0.40, 0.16).norm();
    b.hands[1] = h(b_wr_l, v(0.84, -0.18, 0.51).norm(), UP, [0.35, 0.48, 0.55, 0.60, 0.65], 0.05, 0.72);
    b.open = 1.10;
    breathe(&mut b, fr, 0.3);

    let (b_el_l, b_wr_l_actual) = b06_bride_left_forearm(&b);
    let fa_dir = (b_wr_l_actual - b_el_l).norm();
    let g_palm_n = fa_dir.cross(UP).norm();
    let grip_0 = mixv(b_el_l, b_wr_l_actual, 0.92);
    let grip_1 = mixv(b_el_l, b_wr_l_actual, 0.74);

    let mut g = girl_stand(-1.38 - 0.10 * tug, 0.64, v(-0.90, 0.14, -0.41).norm());
    g.hands[0] = h(grip_0, -b.hf, g_palm_n, [1.05, 1.35, 1.45, 1.45, 1.45], 0.03, 0.92);
    g.hands[1] = h(grip_1, -b.hf, -g_palm_n, [1.05, 1.35, 1.45, 1.45, 1.45], 0.03, 0.92);
    g.epole = [g.side * 0.45 - UP * 0.65 - g.hf * 0.35, -g.side * 0.45 - UP * 0.65 - g.hf * 0.35];
    g.brow = 0.68;
    g.open = 1.05;
    breathe(&mut g, fr, 0.7);
    (b, g, tug)
}

// =========================================================================
// Shot 6: B06 (336..390, 14.000-16.250 s) — Low Wide Crowd + Rising Hands, then Sari Tug / Catch
// =========================================================================
fn shot_b06(mut s: St, fr: i32) -> St {
    if fr < 364 {
        s.inside = false;
        s.rain = 0.30;
        s.ep3_village.enabled = true;
        s.ep3_village.ignite_wave = 1.0;
        s.ep3_village.snuff_wave = 0.0;
        s.ep3_village.dawn = 0.0;
        crate::ep3_baraati::march_lane(&mut s, 984);
        s.amb = v(0.015, 0.021, 0.034);
        s.exposure = 1.12;

        // Drowned hands rising from fully submerged in centre aisle (x=-4.5..-6.5, z≈0.25±0.30).
        let rise = fss(336, 360, fr);
        for (i, (hx, hz)) in [
            (-4.55, 0.08),
            (-4.95, 0.46),
            (-5.45, 0.14),
            (-5.95, 0.50),
            (-6.45, 0.22),
        ]
        .into_iter()
        .enumerate()
        {
            let delay = (i as f32) * 0.08;
            let k = sat((rise - delay) / (1.0 - delay).max(0.2));
            let hy = mix(-0.38, 0.10 + 0.06 * ((i % 2) as f32), k);
            let wr = v(hx, hy, hz);
            let hd = h(
                wr,
                v(0.28, 0.92, if i % 2 == 0 { 0.22 } else { -0.22 }).norm(),
                v(0.88, -0.18, 0.42).norm(),
                [0.25, 0.35 + 0.2 * k, 0.40 + 0.2 * k, 0.45 + 0.2 * k, 0.50 + 0.2 * k],
                0.12,
                0.55,
            );
            s.hand(&hd, 1.05, i % 2 == 0, Who::Dada);
            s.groups.push(Group::new(vec![c(v(hx - 0.04, -0.46, hz), wr, 0.032, 0.024)], 0.012, mt::SK_BAR, 1, false));
        }

        add_lane_lights(&mut s);
        pt(&mut s, v(-3.6, 1.85, -1.25), WARM_1900K * 8.0, 6.0, 0.0008);
        pt(&mut s, v(-2.6, 2.1, 1.15), v(0.50, 0.68, 0.96) * 5.2, 6.0, 0.0);
        pt(&mut s, v(-11.5, 5.5, 0.4), v(0.52, 0.72, 1.0) * 24.0, 4.5, 0.0);

        let u = fss(336, 363, fr);
        cam(
            &mut s,
            mixv(v(-2.80, 0.80, 0.25), v(-3.00, 0.78, 0.25), u),
            v(-6.40, 0.48, 0.25),
            mix(60.0, 58.0, u),
        );
        shake(&mut s, 0.012, 306.);
    } else {
        // Tight interior tug: red thread yanks bride's torn sari toward iron latch; girl grips her left forearm.
        s.inside = true;
        s.ep3_stitch = 1.0;
        s.eye_glow = 0.78;
        s.rain = 0.28;
        s.amb = v(0.013, 0.016, 0.024);
        let (b, g, tug) = b06_tug_poses(fr);
        s.latch = 0.06 * tug;
        body(&mut s, &b);
        body(&mut s, &g);

        // Taut red ritual threads pulling from bride's torn hem straight toward iron drop latch.
        s.ep3_props.active = true;
        s.ep3_props.threads = vec![
            (b.pelvis + b.hf * 0.14 - UP * 0.08, v(-2.25, 1.05, 0.04)),
            (b.pelvis + b.hf * 0.10 - UP * 0.18, v(-2.25, 1.03, 0.08)),
        ];
        s.ep3_props.thread_tension = mix(0.68, 1.0, tug);

        let u = fss(364, 389, fr);
        cam(&mut s, mixv(v(-0.94, 1.26, 1.32), v(-1.08, 1.22, 1.22), u), v(-1.72, 1.08, 0.36), 44.0);
        pt(&mut s, v(-1.60, 1.56, 1.12), WARM_1900K * 1.10, 12., 0.0012);
        pt(&mut s, v(-2.15, 1.48, -0.35), RIM_B * 0.90, 12., 0.0);
        shake(&mut s, 0.018, 306.);
    }
    s
}

// =========================================================================
// Shot 7: N2 (390..528, 16.250-22.000 s) — Lantern Lower, Young Dada, Sign & Thread, Rub
// =========================================================================
fn shot_n2(mut s: St, fr: i32) -> St {
    if fr < 448 {
        // Present-day Dada's visible left hand lowers lantern using lantern_grip before letting go.
        s.inside = true;
        s.rain = 0.22;
        s.strip = true;
        s.amb = v(0.016, 0.014, 0.018);
        s.exposure = 1.10;
        setup_sill_card(&mut s, 0.0, 0.0, 0.18, 0.90, 0.0);
        let drop_k = feout(396, 428, fr);
        let release_k = fss(430, 446, fr);
        let lamp_p = mixv(SILL_LAMP_O + v(0.0, 0.20, 0.04), SILL_LAMP_O, drop_k);
        s.lantern = Some(lamp_p);
        let fk = flick(s.t);
        s.lit = fk;

        // Position left hand on lantern handle via lantern_grip(), then release cleanly upward.
        let mut gp = stand_base(Who::Dada, SILL_LAMP_O.0 - 0.12, SILL_LAMP_O.2 + 0.42, v(0.28, 0.0, -0.96).norm());
        lantern_grip(&mut gp, lamp_p);
        let mut lhand = gp.hands[1];
        if release_k > 0.001 {
            lhand.pos += v(-0.04 * release_k, 0.14 * release_k, 0.05 * release_k);
            for curl in &mut lhand.curl {
                *curl = mix(*curl, 0.25, release_k);
            }
            lhand.spread = mix(lhand.spread, 0.10, release_k);
        }
        s.hand(&lhand, 1.0, false, Who::Dada);
        let el = lhand.pos + v(-0.14, 0.22, 0.18);
        s.groups.push(Group::new(vec![c(lhand.pos, mixv(lhand.pos, el, 0.55), 0.024, 0.034)], 0.016, mt::SK_D, 1, false));
        s.groups.push(Group::new(vec![c(mixv(lhand.pos, el, 0.45), el, 0.044, 0.056)], 0.024, mt::SHIRT_D, 3, false));

        pt(&mut s, lamp_p + v(0.0, 0.18, 0.12), WARM_1900K * (0.72 * fk), 14., 0.0014);
        pt(&mut s, v(0.32, 0.58, -1.12), v(0.92, 0.84, 0.76) * 0.30, 10., 0.0);
        pt(&mut s, v(0.45, 0.42, -2.02), RIM_B * 0.16, 12., 0.0);
        motes(&mut s, v(-0.08, 0.18, -1.55), v(0.50, 0.28, 0.40), 16, WARM_1900K * 0.42);
        let u = fss(390, 447, fr);
        cam(&mut s, mixv(v(-0.08, 0.46, -0.96), v(-0.04, 0.38, -1.10), u), v(-0.18, 0.16, -1.62), 42.0);
        shake(&mut s, 0.008, 307.);
    } else if fr < 478 {
        // Flashback: Young Dada looks down toward the wedding card.
        s.inside = true;
        s.rain = 0.0;
        s.wet = 0.0;
        s.amb = v(0.007, 0.010, 0.016);
        s.exposure = 0.96;
        add_young_dada(&mut s, v(0.0, 0.0, 0.0), 0.0);
        let look_dn = fss(450, 474, fr);
        if let Some(hd) = s.heads.last_mut() {
            hd.f = mixv(hd.f, v(hd.f.0, -0.34, hd.f.2).norm(), look_dn).norm();
            hd.gaze = mixv(hd.gaze, v(0.0, -0.38, 0.92).norm(), look_dn).norm();
        }

        s.lights.push(Light {
            p: v(0.62, 1.56, 0.92),
            c: WARM_1900K * 1.65,
            dir: v(-0.5, -0.15, -0.85).norm(),
            ci: -1.0,
            co: -2.0,
            soft: 6.0,
            fog: 0.0005,
            skip: 0.12,
        });
        s.lights.push(Light {
            p: v(-0.95, 1.65, 1.05),
            c: v(0.40, 0.58, 0.95) * 0.45,
            dir: v(0.55, -0.18, -0.8).norm(),
            ci: -1.0,
            co: -2.0,
            soft: 7.0,
            fog: 0.0,
            skip: 0.15,
        });
        s.lights.push(Light {
            p: v(-0.55, 2.02, -0.78),
            c: v(0.45, 0.65, 1.0) * 1.35,
            dir: v(0.4, -0.45, 0.8).norm(),
            ci: -1.0,
            co: -2.0,
            soft: 5.0,
            fog: 0.0,
            skip: 0.18,
        });

        let u = fss(448, 477, fr);
        motes(&mut s, v(0.0, 1.48, 0.35), v(0.95, 0.60, 0.70), 20, WARM_1900K * 0.38);
        cam(&mut s, mixv(v(-0.20, 1.48, 1.38), v(-0.18, 1.44, 1.24), u), v(0.0, 1.34, 0.0), 38.0);
        shake(&mut s, 0.006, 308.);
    } else if fr < 510 {
        // Close match: writing hand signs the dark card, and red thread grows OUT of the chalk signature.
        s.inside = true;
        s.rain = 0.0;
        s.wet = 0.0;
        s.amb = v(0.018, 0.015, 0.016);
        s.exposure = 1.12;
        let sign_k = flin(478, 504, fr);
        let grow = fss(486, 509, fr);
        setup_sill_card(&mut s, 0.0, 1.0 - sign_k, 0.14, 0.94, 0.0);
        let sig_o = SILL_CARD_O + v(-0.025, 0.005, 0.0);
        s.ep3_props.threads = vec![
            (sig_o, mixv(sig_o, SILL_THREAD_B, grow)),
            (sig_o + v(0.02, 0.0, 0.0), mixv(sig_o + v(0.02, 0.0, 0.0), SILL_THREAD_D, grow)),
        ];
        sill_lights(&mut s, 0.62, 0.0);

        let tip = SILL_CARD_O + v(mix(-0.036, 0.034, sign_k), 0.005, 0.006 * (sign_k * 16.0).sin());
        let mut hd = h(v(0., 0., 0.), v(-0.78, -0.40, -0.46).norm(), v(-0.1, -0.9, 0.4).norm(), [0.12, 1.15, 1.30, 1.35, 1.35], 0.02, 0.95);
        hd.pos = tip - St::thumb_tip(&hd, 1.0, true);
        s.hand(&hd, 1.0, true, Who::Dada);
        white_thumb(&mut s, &hd);
        chalk_dust(&mut s, tip, 478.0 / 24.0, 24, 0.14, 308);
        cam(&mut s, v(-0.04, 0.36, -1.06), v(-0.06, 0.03, -1.53), 38.0);
        shake(&mut s, 0.007, 308.);
    } else {
        // Older Dada's thumb rubs the restored signature in vain (red-gold wrist strip visible).
        s.inside = true;
        s.rain = 0.20;
        s.strip = true;
        s.amb = v(0.017, 0.014, 0.017);
        s.exposure = 1.12;
        let rub = flin(510, 527, fr);
        let osc = (rub * std::f32::consts::TAU * 2.0).sin();
        setup_sill_card(&mut s, 0.35 * osc.abs(), 0.0, 0.22, mix(0.78, 1.0, rub), 0.0);
        sill_lights(&mut s, 0.58, 0.0);

        let tip = SILL_CARD_O + v(-0.026 + 0.018 * osc, 0.005, 0.004 * (rub * 10.0).cos());
        let mut hd = h(v(0., 0., 0.), v(-0.78, -0.38, -0.48).norm(), v(-0.1, -0.9, 0.4).norm(), [0.12, 1.2, 1.35, 1.4, 1.4], 0.02, 0.95);
        hd.pos = tip - St::thumb_tip(&hd, 1.0, true);
        s.hand(&hd, 1.0, true, Who::Dada);
        white_thumb(&mut s, &hd);
        let el = hd.pos + v(0.24, 0.06, 0.16);
        let ax = (hd.pos - el).norm();
        s.groups.push(Group::new(vec![c(hd.pos, mixv(hd.pos, el, 0.55), 0.025, 0.034)], 0.016, mt::SK_D, 1, false));
        s.groups.push(Group::new(vec![c(hd.pos - ax * 0.032, hd.pos - ax * 0.002, 0.034, 0.034)], 0.001, mt::STRIP, 10, false));
        chalk_dust(&mut s, tip, 510.0 / 24.0, 22, 0.16, 308);
        cam(&mut s, v(-0.04, 0.38, -1.04), v(-0.06, 0.03, -1.53), 38.0);
        shake(&mut s, 0.010, 308.);
    }
    s
}

// =========================================================================
// Shot 8: N_P4 (528..636, 22.000-26.500 s) — RUK Erase + Villager Writing on Wet Door + Regret
// =========================================================================
fn shot_np4(mut s: St, fr: i32) -> St {
    if fr < 564 {
        // Close-up of RUK (ನಿಲ್ಲು) chalk erase on stone floor by Dada's chalk thumb.
        s.inside = true;
        s.fig = false;
        s.fw_c = v(0.35, 0.0, 0.15);
        s.fword = 1.0;
        let w = flin(530, 560, fr);
        s.fwipe = w;
        s.flbl = 1.0;
        s.amb = v(0.014, 0.014, 0.018);

        let z = mix(0.38, -0.10, w);
        let tip = v(0.35, 0.012, z);
        let mut hd = h(v(0., 0., 0.), v(-0.75, -0.45, 0.35).norm(), v(0.05, -0.9, 0.45).norm(), [0.12, 1.2, 1.35, 1.4, 1.4], 0.02, 0.95);
        let d = St::thumb_tip(&hd, 1., true);
        hd.pos = tip - d;
        s.hand(&hd, 1., true, Who::Dada);
        white_thumb(&mut s, &hd);
        let el = hd.pos + v(0.22, 0.22, -0.32);
        s.groups.push(Group::new(vec![c(hd.pos, mixv(hd.pos, el, 0.55), 0.026, 0.036)], 0.02, mt::SK_D, 1, false));
        s.groups.push(Group::new(vec![c(mixv(hd.pos, el, 0.4), el, 0.048, 0.060)], 0.03, mt::SHIRT_D, 3, false));
        chalk_dust(&mut s, tip, 530.0 / 24.0, 60, 0.30, 309);

        cam(&mut s, v(0.35, 0.92, 0.20), v(0.35, 0.0, 0.15), 40.0);
        pt(&mut s, v(0.15, 0.72, 0.45), DADA_G * 0.46, 12., 0.0012);
        pt(&mut s, v(0.75, 0.85, -0.25), RIM_B * 0.34, 12., 0.0);
        shake(&mut s, 0.016, 309.);
    } else if fr < 602 {
        // Close villager hand rewriting KAL AAO on the wet dark blue-green door.
        s.inside = false;
        s.house2 = 1.0;
        s.rain = 0.36;
        s.wet = 1.0;
        s.wipe = 0.0;
        let d0 = flin(566, 584, fr);
        let d1 = flin(582, 600, fr);
        s.draw = [d0, d1];
        s.amb = v(0.012, 0.016, 0.026);
        let stroke = flin(566, 600, fr);
        let tip = v(FACE_X - 0.015, WORD_Y + 0.02 * (stroke * 18.0).sin(), mix(-0.22, 0.22, stroke));
        let hd = h(
            tip + v(-0.11, -0.04, 0.08),
            v(0.84, 0.22, -0.48).norm(),
            v(0.25, -0.70, -0.66).norm(),
            [0.55, 0.82, 0.95, 1.05, 1.1],
            0.02,
            0.88,
        );
        s.hand(&hd, 1.0, true, Who::Aarav);
        let el = hd.pos + v(-0.22, -0.10, 0.14);
        s.groups.push(Group::new(vec![c(hd.pos, mixv(hd.pos, el, 0.55), 0.024, 0.032)], 0.016, mt::SK_A, 1, false));
        chalk_dust(&mut s, tip, 566.0 / 24.0, 28, 0.22, 310);

        cam(&mut s, v(-3.02, WORD_Y + 0.02, 0.12), v(FACE_X, WORD_Y, 0.0), 36.0);
        pt(&mut s, v(-2.82, 1.56, -0.34), WARM_1900K * 1.15, 12., 0.0012);
        pt(&mut s, v(-2.74, 1.66, 0.44), RIM_B * 0.72, 12., 0.0);
        shake(&mut s, 0.012, 310.);
    } else {
        // Old Dada regretfully lowering gaze down to the card on the sill.
        s.inside = true;
        s.strip = true;
        s.rain = 0.20;
        s.amb = AMB_IN;
        let down = fss(604, 632, fr);
        let mut p = stand_base(Who::Dada, 0.0, -1.08, v(0.0, -0.14, -0.99).norm());
        p.hf = mixv(v(-0.08, -0.06, -0.99), v(0.0, -0.44, -0.90), down).norm();
        p.gaze = p.hf;
        p.brow = -0.36;
        p.open = 0.74 * auto_blink(fr, 78., 8.);
        breathe(&mut p, fr, 0.3);
        dada(&mut s, &p);
        setup_sill_card(&mut s, 0.0, 0.0, 0.18, 0.90, 0.0);
        s.lantern = Some(SILL_LAMP_O);
        s.lit = flick(s.t);
        let u = fss(602, 635, fr);
        cam(&mut s, mixv(v(-0.28, 1.54, -1.68), v(-0.24, 1.52, -1.60), u), p.head + v(0.0, -0.04, 0.0), 34.0);
        actor_lights(&mut s, p.head, v(-0.18, 0.0, -0.98).norm(), -1.0, WARM_1900K * 1.45, RIM_B * 0.48, SKY_FILL * 0.65, 0.0010);
        shake(&mut s, 0.008, 310.);
    }
    s
}

// =========================================================================
// Shot 9: B10 (636..684, 26.500-28.500 s) — Girl Palms on Inner Glass Sill
// =========================================================================
fn shot_b10(mut s: St, fr: i32) -> St {
    s.inside = true;
    s.win_word = 1.0;
    s.rain = 0.22;
    s.amb = v(0.013, 0.015, 0.022);
    let mut g = girl_stand(-1.96, 1.55, v(-1.0, 0.0, -0.10).norm());
    g.hands[0] = h(v(-2.17, 1.01, 1.44), v(-0.92, -0.32, -0.18).norm(), UP, [0.1, 0.15, 0.15, 0.18, 0.2], 0.08, 0.4);
    g.hands[1] = h(v(-2.17, 1.01, 1.66), v(-0.92, -0.32, 0.18).norm(), UP, [0.1, 0.15, 0.15, 0.18, 0.2], 0.08, 0.4);
    g.mouth = wave_mouth("B10", s.t);
    g.open = 0.96 * auto_blink(fr, 74., 22.);
    g.brow = 0.15;
    breathe(&mut g, fr, 0.6);
    body(&mut s, &g);
    let u = fss(636, 683, fr);
    cam(&mut s, mixv(v(-2.74, 1.24, 1.48), v(-2.66, 1.22, 1.50), u), g.head + v(-0.02, -0.02, 0.0), 34.0);
    actor_lights(&mut s, g.head, g.hf, -1.0, WARM_1900K * 1.20, RIM_B * 0.50, SKY_FILL * 0.68, 0.0010);
    shake(&mut s, 0.008, 311.);
    s
}

// =========================================================================
// Shot 10: B11 (684..720, 28.500-30.000 s) — Dada Calm Resolute + Card Foreground ("Apna naam.")
// =========================================================================
fn shot_b11(mut s: St, fr: i32) -> St {
    s.inside = true;
    s.strip = true;
    s.rain = 0.18;
    s.amb = AMB_IN;
    let mut p = stand_base(Who::Dada, 0.0, -1.05, v(-0.18, -0.18, -0.96).norm());
    p.hf = v(-0.12, -0.24, -0.96).norm();
    p.gaze = p.hf;
    p.brow = 0.28;
    p.open = 0.84;
    p.mouth = wave_mouth("B11", s.t);
    breathe(&mut p, fr, 0.2);
    dada(&mut s, &p);

    // Wedding invitation card visible in lower foreground as Dada says "Apna naam."
    s.ep3_props.active = true;
    s.ep3_props.card = Some((v(-0.08, 1.32, -1.44), v(-0.15, 0.72, -0.68).norm(), UP));
    s.ep3_props.card_smear = 0.0;
    s.ep3_props.card_wipe = 0.0;
    s.ep3_props.threads = vec![(v(-0.08, 1.32, -1.44), v(0.02, 1.26, -1.52))];
    s.ep3_props.thread_tension = 0.92;

    let u = fss(684, 719, fr);
    cam(&mut s, mixv(v(-0.22, 1.56, -1.66), v(-0.18, 1.54, -1.59), u), p.head + v(0.0, -0.10, 0.0), 34.0);
    actor_lights(&mut s, p.head, p.hf, -1.0, WARM_1900K * 1.48, RIM_B * 0.45, SKY_FILL * 0.62, 0.0010);
    shake(&mut s, 0.006, 312.);
    s
}

// =========================================================================
// Shot 11: B12 (720..792, 30.000-33.000 s) — Thumb Smear/Redraw Contact + Photo Sync + Girl Reaction
// =========================================================================
fn shot_b12(mut s: St, fr: i32) -> St {
    if fr < 774 {
        s.inside = true;
        s.rain = 0.0;
        s.strip = true;
        s.amb = v(0.018, 0.015, 0.016);
        s.exposure = 0.94;

        let (smear, pfade, tension, tip) = b12_card_contact(fr);

        setup_sill_card(&mut s, smear, 0.0, pfade, tension, 0.0);
        let end = v(-0.60, 0.006, -1.93);
        let t = tension.clamp(0., 1.);
        let pts = [
            SILL_THREAD_B,
            mixv(v(-0.121, 0.006, -1.666), mixv(SILL_THREAD_B, end, 0.10), t),
            mixv(v(-0.196, 0.006, -1.701), mixv(SILL_THREAD_B, end, 0.24), t),
            mixv(v(-0.275, 0.006, -1.705), mixv(SILL_THREAD_B, end, 0.38), t),
            end,
        ];
        s.ep3_props.threads = vec![
            (pts[0], pts[1]),
            (pts[1], pts[2]),
            (pts[2], pts[3]),
            (pts[3], pts[4]),
            (SILL_THREAD_C, SILL_THREAD_D),
        ];

        // Actual Dada chalk-white thumb in contact with the card signature via St::thumb_tip().
        let mut hd = h(v(0., 0., 0.), v(-0.74, -0.44, -0.50).norm(), v(0.30, -0.75, -0.59).norm(), [0.12, 1.40, 1.50, 1.55, 1.55], 0.02, 0.95);
        hd.pos = tip - St::thumb_tip(&hd, 1.0, true);
        s.hand(&hd, 1.0, true, Who::Dada);
        white_thumb(&mut s, &hd);
        let el = hd.pos + v(0.24, 0.06, 0.16);
        let ax = (hd.pos - el).norm();
        s.groups.push(Group::new(vec![c(hd.pos, mixv(hd.pos, el, 0.55), 0.025, 0.034)], 0.016, mt::SK_D, 1, false));
        s.groups.push(Group::new(vec![c(hd.pos - ax * 0.032, hd.pos - ax * 0.002, 0.034, 0.034)], 0.001, mt::STRIP, 10, false));

        if fr >= 724 && fr < 752 {
            chalk_dust(&mut s, tip, 724.0 / 24.0, 26, 0.16, 313);
        }
        if fr >= 752 {
            chalk_dust(&mut s, tip, 752.0 / 24.0, 24, 0.16, 314);
        }
        sill_lights(&mut s, 0.28, 0.0);
        cam(&mut s, v(-0.05, 0.44, -0.98), v(-0.08, 0.04, -1.51), 42.0);
        shake(&mut s, 0.006, 313.);
    } else {
        // Girl reaction (surprise / relaxed lower lid) bridging cleanly into shot_b13.
        s.inside = true;
        s.win_word = 1.0;
        s.rain = 0.20;
        s.amb = v(0.013, 0.015, 0.022);
        let react = fss(774, 788, fr);
        let mut g = girl_stand(-1.96, 1.55, v(-0.96, -0.18, -0.16).norm());
        g.hf = v(-0.94, -0.22, -0.16).norm();
        g.gaze = g.hf;
        g.brow = mix(0.18, 0.58, react);
        g.open = mix(0.96, 1.12, react);
        breathe(&mut g, fr, 0.8);
        body(&mut s, &g);
        let u = fss(774, 791, fr);
        cam(&mut s, mixv(v(-2.74, 1.24, 1.48), v(-2.72, 1.24, 1.48), u), g.head + v(-0.02, -0.02, 0.0), 34.0);
        actor_lights(&mut s, g.head, g.hf, -1.0, WARM_1900K * 1.18, RIM_B * 0.52, SKY_FILL * 0.68, 0.0010);
        shake(&mut s, 0.006, 314.);
    }
    s
}

// =========================================================================
// Shot 12: B13 (792..852, 33.000-35.500 s) — Girl Fear Gaze Tracks Card Then Up to Dada
// =========================================================================
fn shot_b13(mut s: St, fr: i32) -> St {
    s.inside = true;
    s.win_word = 1.0;
    s.rain = 0.22;
    s.amb = v(0.013, 0.015, 0.022);

    let back = 0.12 * fss(792, 822, fr);
    let (mut g, hf, gaze, brow) = if fr < 819 {
        let look_up = fss(792, 819, fr);
        let body_f = mixv(v(-0.98, 0.04, -0.14), v(-0.98, 0.10, -0.14), look_up).norm();
        let hf = mixv(v(-0.92, -0.34, -0.14), v(-0.96, 0.18, -0.14), look_up).norm();
        let gaze = mixv(v(-0.90, -0.40, -0.12), v(-0.96, 0.18, -0.14), look_up).norm();
        (girl_stand(-1.96 + back, 1.55, body_f), hf, gaze, mix(0.62, 0.60, look_up))
    } else {
        // Exact v1 state for [819, 852) so original frames can be reused directly.
        let hf = v(-0.96, 0.18, -0.14).norm();
        (girl_stand(-1.96 + back, 1.55, v(-0.98, 0.10, -0.14).norm()), hf, hf, 0.60)
    };
    g.hf = hf;
    g.gaze = gaze;
    g.brow = brow;
    g.open = 1.08 * auto_blink(fr, 82., 30.);
    g.mouth = wave_mouth("B13", s.t);
    breathe(&mut g, fr, 0.8);
    body(&mut s, &g);

    let u = fss(792, 851, fr);
    cam(&mut s, mixv(v(-2.72, 1.24, 1.48), v(-2.66, 1.25, 1.46), u), g.head + v(-0.02, -0.02, 0.0), 34.0);
    actor_lights(&mut s, g.head, g.hf, -1.0, WARM_1900K * 1.18, RIM_B * 0.52, SKY_FILL * 0.68, 0.0010);
    shake(&mut s, 0.008, 314.);
    s
}

// =========================================================================
// Shot 13: B14 (852..906, 35.500-37.750 s) — Kindergarten Photo Insert + Live Phone Into Pocket
// =========================================================================
fn shot_b14(mut s: St, fr: i32) -> St {
    if fr < 882 {
        // Private 4:3 kindergarten photo insert in Part 1 family home beside EMPTY chair on right.
        s.house2 = 0.0;
        s.win = false;
        s.peg = false;
        s.chair = true;
        s.table = true;
        s.mat_on = false;
        s.clock_on = false;
        s.rain = 0.0;
        s.inside = true;
        s.amb = v(0.018, 0.015, 0.014);
        s.exposure = 1.10;

        s.ep3_props.active = true;
        s.ep3_props.photo_frame = Some((
            v(1.42, 0.696, -0.95),
            v(-1.0, 0.02, 0.0).norm(),
            UP,
            0.34,
        ));
        s.ep3_props.card = None;
        s.ep3_props.pocket_photo = None;
        s.ep3_props.call_screen = None;
        s.ep3_props.threads.clear();

        // Slightly wider so the entire wood frame sits uncropped (~60% width) with empty chair on right.
        cam(&mut s, v(-0.14, 0.76, -0.82), v(1.42, 0.66, -0.84), 40.0);
        // Warm glare-free lantern spill illuminating photo frame & empty chair on right.
        pt(&mut s, v(0.86, 1.04, -1.28), WARM_1900K * 0.92, 14., 0.0008);
        pt(&mut s, v(0.72, 1.16, -0.18), v(0.92, 0.84, 0.72) * 0.56, 12., 0.0);
        pt(&mut s, v(1.92, 1.28, -0.62), RIM_B * 0.24, 14., 0.0);
        motes(&mut s, v(1.15, 0.85, -0.75), v(0.85, 0.55, 0.65), 18, WARM_1900K * 0.38);
        shake(&mut s, 0.005, 315.);
    } else {
        // Cut back to Dada outside girl's house slipping live 3D speaker phone into shirt pocket.
        s.inside = false;
        s.strip = true;
        s.rain = 0.26;
        s.amb = v(0.012, 0.016, 0.024);
        let mut p = stand_base(Who::Dada, -2.78, 1.55, v(-0.84, 0.0, 0.54).norm());
        let right = p.side;
        let fwd = UP.cross(right).norm();
        let tuck = fss(884, 902, fr);
        p.hands[0] = h(
            mixv(
                p.chest + right * 0.20 + fwd * 0.22 - UP * 0.06,
                p.chest + right * 0.11 + fwd * 0.11 - UP * 0.10,
                tuck,
            ),
            (fwd * 0.45 + UP * 0.55 - right * 0.25).norm(),
            (-right * 0.65 + fwd * 0.35).norm(),
            [0.45, 0.85, 0.90, 0.95, 1.0],
            0.03,
            0.80,
        );
        p.epole = [
            (right * 0.92 - UP * 0.35 - fwd * 0.25).norm(),
            (-right * 0.92 - UP * 0.35 - fwd * 0.25).norm(),
        ];
        // Live 3D handset in Dada's right hand until pocketed after f904.
        if fr < 905 {
            let ph_p = p.hands[0].pos + fwd * 0.025 + UP * 0.025;
            let ph_n = (fwd * 0.82 - right * 0.45 + UP * 0.18).norm();
            s.phone = Some((ph_p, ph_n, UP));
            s.screen = 1.0 - fss(898, 905, fr);
        } else {
            s.phone = None;
            s.screen = 0.0;
        }
        p.hf = v(-0.84, -0.06, 0.54).norm();
        p.gaze = p.hf;
        p.open = 0.86;
        breathe(&mut p, fr, 0.4);
        dada(&mut s, &p);
        s.lantern = Some(v(-2.42, 0.98, 1.48));
        s.lit = flick(s.t);
        // Camera placed OUTSIDE on the porch (x < -2.45, zero wall occlusion!).
        cam(&mut s, v(-3.76, 1.48, 2.02), p.head + v(0.0, -0.08, 0.0), 38.0);
        actor_lights(&mut s, p.head, v(-0.84, 0.0, 0.54).norm(), -1.0, WARM_1900K * 1.15, RIM_B * 0.45, SKY_FILL * 0.58, 0.0010);
        shake(&mut s, 0.008, 316.);
    }
    s
}

// =========================================================================
// Shot 14: B15 (906..984, 37.750-41.000 s) — Wet Hand Lifts Latch, Girl/Bride React, Dada Recoils
// =========================================================================
fn shot_b15(mut s: St, fr: i32) -> St {
    if fr < 934 {
        // Exact v1 door-crack framing for [906, 934) so original frames can be reused directly.
        s.inside = true;
        s.rain = 0.0;
        s.exposure = 1.02;
        s.amb = v(0.008, 0.014, 0.026);
        s.house2 = 1.0;
        s.door = [0.0, 0.0];
        s.latch = 0.06 * flin(932, 950, fr) * (0.6 + 0.4 * ((fr as f32) * 1.9).sin().abs());
        s.lit = 1.0;
        s.ep3_props.active = true;
        s.ep3_props.wet_hands_door = flin(906, 945, fr);
        s.ep3_props.card = None;
        s.ep3_props.pocket_photo = None;
        s.ep3_props.photo_frame = None;
        s.ep3_props.call_screen = None;
        cam(&mut s, v(-1.72, 1.18, -0.28), v(-2.255, 1.10, 0.02), 32.0);
        pt(&mut s, v(DOOR_X + 0.02, 1.12, 0.0), v(0.022, 0.075, 0.145), 8.0, 0.0012);
        pt(&mut s, v(-1.70, 1.28, -0.28), WARM_1900K * 0.20, 12.0, 0.0012);
        pt(&mut s, v(-1.88, 1.04, 0.34), v(0.28, 0.52, 0.90) * 0.14, 10.0, 0.0);
        shake(&mut s, 0.014, 317.);
    } else if fr < 940 {
        // Wet drowned hand lifts the iron drop latch through the 3 cm door gap (f934..939),
        // continuing smoothly from v1 f933 latch and hand position.
        s.inside = true;
        s.rain = 0.0;
        s.exposure = 1.02;
        s.amb = v(0.008, 0.014, 0.026);
        s.house2 = 1.0;
        s.door = [0.0, 0.0];
        let latch_933 = 0.06 * flin(932, 950, 933) * (0.6 + 0.4 * (933.0_f32 * 1.9).sin().abs());
        let lift = fss(933, 939, fr);
        let target_latch = 0.24 * (0.85 + 0.15 * ((fr as f32) * 2.1).sin().abs());
        s.latch = mix(latch_933, target_latch, lift);
        s.lit = 1.0;
        s.ep3_props.active = true;
        s.ep3_props.wet_hands_door = mix(flin(906, 945, 933), 1.0, flin(933, 939, fr));
        s.ep3_props.card = None;
        s.ep3_props.pocket_photo = None;
        s.ep3_props.photo_frame = None;
        s.ep3_props.call_screen = None;
        cam(&mut s, v(-1.72, 1.18, -0.28), v(-2.255, 1.10, 0.02), 32.0);
        pt(&mut s, v(DOOR_X + 0.02, 1.12, 0.0), v(0.022, 0.075, 0.145), 8.0, 0.0012);
        pt(&mut s, v(-1.70, 1.28, -0.28), WARM_1900K * mix(0.20, 0.22, lift), 12.0, 0.0012);
        pt(&mut s, v(-1.88, 1.04, 0.34), v(0.28, 0.52, 0.90) * mix(0.14, 0.16, lift), 10.0, 0.0);
        shake(&mut s, mix(0.014, 0.016, lift), 317.);
    } else if fr < 956 {
        // Girl snaps her look left toward the door; stitched bride is yanked against the glass.
        s.inside = true;
        s.win = true;
        s.win_word = 1.0;
        s.ep3_stitch = 1.0;
        s.eye_glow = 0.85;
        s.rain = 0.24;
        s.amb = v(0.012, 0.015, 0.024);

        let snap = fss(940, 946, fr);
        let yank = fss(941, 953, fr);
        let mut g = girl_stand(-1.68, 0.92, v(-0.92, 0.0, -0.38).norm());
        g.hf = mixv(v(-0.92, 0.0, 0.38), v(-0.72, 0.02, -0.69), snap).norm();
        g.gaze = mixv(v(-0.92, 0.0, 0.38), v(-0.68, 0.02, -0.73), snap).norm();
        g.brow = 0.72;
        g.open = 1.14;
        breathe(&mut g, fr, 0.5);
        body(&mut s, &g);

        let mut b = bride_hide(0.18);
        let bbase = v(mix(-1.92, -2.12, yank), 0.0, 1.54);
        b.pelvis = bbase + UP * 0.68;
        b.chest = bbase + UP * 1.16;
        b.neck = bbase + UP * 1.38;
        b.head = bbase + UP * 1.52;
        b.hf = v(-0.96, -0.04, -0.26).norm();
        b.gaze = b.hf;
        b.side = side(b.hf);
        b.hside = b.side;
        b.feet = [bbase + b.side * 0.10 + UP * 0.06, bbase - b.side * 0.10 + UP * 0.06];
        b.hands[0].pos = v(-2.22, 1.24, 1.46);
        b.hands[1].pos = v(-2.22, 1.20, 1.64);
        b.open = 1.18;
        breathe(&mut b, fr, 0.2);
        body(&mut s, &b);

        s.ep3_props.active = true;
        s.ep3_props.threads = vec![
            (b.chest + b.hf * 0.12, v(-2.28, 1.28, 1.50)),
            (b.pelvis + b.hf * 0.12, v(-2.26, 1.05, 0.06)),
        ];
        s.ep3_props.thread_tension = 1.0;

        cam(&mut s, v(-1.18, 1.38, 1.88), v(-1.98, 1.32, 1.24), 42.0);
        pt(&mut s, v(-1.55, 1.58, 1.32), WARM_1900K * 1.05, 12., 0.0012);
        pt(&mut s, v(-2.15, 1.52, 0.55), RIM_B * 0.95, 12., 0.0);
        shake(&mut s, 0.022 * yank + 0.008, 317.);
    } else {
        // Exterior Dada recoils, then sets his jaw and looks out toward the flooded lane.
        s.inside = false;
        s.strip = true;
        s.rain = 0.28;
        s.amb = v(0.012, 0.016, 0.024);
        let recoil = fss(956, 964, fr) * (1.0 - fss(966, 976, fr));
        let resolve = fss(966, 983, fr);
        let mut p = stand_base(Who::Dada, -2.78 - 0.08 * recoil, 1.55, v(-0.84, 0.0, -0.54).norm());
        let right = p.side;
        let fwd = UP.cross(right).norm();
        p.epole = [
            (right * 0.92 - UP * 0.35 - fwd * 0.25).norm(),
            (-right * 0.92 - UP * 0.35 - fwd * 0.25).norm(),
        ];
        p.hf = mixv(v(-0.84, 0.02, -0.54), v(-0.98, -0.02, -0.18), resolve).norm();
        p.gaze = p.hf;
        p.open = mix(1.12, 0.84, resolve);
        p.brow = mix(0.18, 0.56, resolve);
        p.mouth = 0.0;
        breathe(&mut p, fr, 0.2);
        dada(&mut s, &p);
        s.lantern = Some(v(-2.42, 0.98, 1.48));
        s.lit = flick(s.t);
        s.phone = None;
        // Camera placed OUTSIDE on the porch (x < -2.45, zero wall occlusion!).
        cam(&mut s, v(-3.68, 1.52, 1.16), p.head + v(0.0, -0.02, 0.0), 34.0);
        actor_lights(&mut s, p.head, v(-0.84, 0.0, -0.54).norm(), 1.0, WARM_1900K * 1.18, RIM_B * 0.45, SKY_FILL * 0.58, 0.0010);
        shake(&mut s, 0.012, 318.);
    }
    s
}

include!("finale.rs");

/// Complete Naale Baa Part 3 timeline: frames 0..1812 (75.500 s @ 24 fps, end exclusive).
pub fn state(i: i32) -> St {
    let fr = i.clamp(0, 1811);
    let s = ep3_base(fr);
    match fr {
        0..=168 => shot_n1(s, fr),
        169..=203 => shot_b03(s, fr),
        204..=239 => shot_b04(s, fr),
        240..=299 => shot_np8(s, fr),
        300..=335 => shot_b05_hit(s, fr),
        336..=389 => shot_b06(s, fr),
        390..=527 => shot_n2(s, fr),
        528..=635 => shot_np4(s, fr),
        636..=683 => shot_b10(s, fr),
        684..=719 => shot_b11(s, fr),
        720..=791 => shot_b12(s, fr),
        792..=851 => shot_b13(s, fr),
        852..=905 => shot_b14(s, fr),
        906..=983 => shot_b15(s, fr),
        984..=1013 => shot_b16(s, fr),
        1014..=1115 => shot_b17(s, fr),
        1116..=1259 => shot_b18_19(s, fr),
        1260..=1367 => shot_n3(s, fr),
        1368..=1409 => shot_b20(s, fr),
        1410..=1451 => shot_b24(s, fr),
        1452..=1511 => shot_b25(s, fr),
        1512..=1571 => shot_b26(s, fr),
        _ => shot_b27(s, fr),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn n1_card_then_bride_reflection_no_dada_face() {
        let s0 = shot_n1(ep3_base(24), 24);
        assert!(s0.ep3_props.card.is_some());
        assert!(s0.ep3_props.pocket_photo.is_some());
        assert!(s0.heads.iter().all(|h| h.who != Who::Dada));

        let s1 = shot_n1(ep3_base(132), 132);
        assert!(s1.ep3_stitch > 0.5);
        assert!(s1.heads.iter().any(|h| h.who == Who::Naale));
        assert!(s1.heads.iter().all(|h| h.who != Who::Dada));
    }

    #[test]
    fn b03_knuckle_contact_frames() {
        let s173 = shot_b03(ep3_base(173), 173);
        let s183 = shot_b03(ep3_base(183), 183);
        assert!(s173.door[0].abs() > 0.0);
        assert!(s183.door[0].abs() > 0.0);
        assert!(s173.heads.iter().all(|h| h.who != Who::Dada));
        assert!(s173.groups.iter().any(|g| g.mat == mt::STRIP));
    }

    #[test]
    fn np8_taut_endpoints_and_midnight_tick() {
        let s_taut = shot_np8(ep3_base(266), 266);
        assert!(s_taut.hem.is_some());
        assert!(!s_taut.ep3_props.threads.is_empty());
        assert!(s_taut.ep3_props.thread_tension > 0.9);
        assert!(s_taut.groups.iter().any(|g| g.mat == mt::STRIP));

        let s_c0 = shot_np8(ep3_base(272), 272);
        let s_c1 = shot_np8(ep3_base(296), 296);
        assert!(s_c0.clock_on && s_c1.clock_on);
        assert!(s_c0.clock < s_c1.clock);
        assert!(s_c1.clock.abs() < 1e-4);
    }

    #[test]
    fn b05_impact_and_skin_protection() {
        let s300 = shot_b05_hit(ep3_base(300), 300);
        assert!(s300.invert);
        let s312 = shot_b05_hit(ep3_base(312), 312);
        assert!(!s312.inside);
        assert!(s312.cam.0 < -2.45);
        assert!(s312.cam.1 < 1.25);
        assert!(s312.ep3_village.ignite_wave > 0.0);
        assert!(s312.exposure <= 1.05);
    }

    #[test]
    fn b12_thumb_contact_and_photo_sync() {
        let s_sm = shot_b12(ep3_base(748), 748);
        assert!(s_sm.ep3_props.card_smear > 0.5);
        assert!(s_sm.ep3_props.pocket_fade > 0.5);
        assert!(s_sm.ep3_props.thread_tension < 0.5);
        assert!(s_sm.groups.iter().any(|g| g.mat == mt::SK_D));

        let s_re = shot_b12(ep3_base(772), 772);
        assert!(s_re.ep3_props.card_smear < 0.1);
        assert!(s_re.ep3_props.pocket_fade < 0.25);
        assert!(s_re.ep3_props.thread_tension > 0.85);

        let s_rx = shot_b12(ep3_base(786), 786);
        assert!(s_rx.heads.iter().any(|h| h.who == Who::Girl));
    }

    #[test]
    fn b14_private_photo_and_live_phone() {
        let s_ph = shot_b14(ep3_base(864), 864);
        assert!(s_ph.ep3_props.photo_frame.is_some());
        assert!(s_ph.chair);

        let s_hand = shot_b14(ep3_base(890), 890);
        assert!(s_hand.phone.is_some());

        let s_pkt = shot_b14(ep3_base(905), 905);
        assert!(s_pkt.phone.is_none());
    }

    #[test]
    fn b15_latch_lift_and_exterior_dada() {
        let s_931 = shot_b15(ep3_base(931), 931);
        assert_eq!(s_931.latch, 0.0);
        assert!((s_931.ep3_props.wet_hands_door - flin(906, 945, 931)).abs() < 1e-6);

        let s_v1 = shot_b15(ep3_base(933), 933);
        let exp_latch_933 = 0.06 * flin(932, 950, 933) * (0.6 + 0.4 * (933.0_f32 * 1.9).sin().abs());
        assert!((s_v1.latch - exp_latch_933).abs() < 1e-6);
        assert!((s_v1.ep3_props.wet_hands_door - flin(906, 945, 933)).abs() < 1e-6);

        let s_934 = shot_b15(ep3_base(934), 934);
        assert!(s_934.latch > s_v1.latch && s_934.latch < 0.05);
        assert!(s_934.ep3_props.wet_hands_door > s_v1.ep3_props.wet_hands_door);

        let s_l = shot_b15(ep3_base(939), 939);
        assert!(s_l.ep3_props.wet_hands_door > 0.99);
        assert!(s_l.latch > 0.15);

        let s_r0 = shot_b15(ep3_base(940), 940);
        assert!(s_r0.heads.iter().any(|h| h.who == Who::Girl));
        assert!(s_r0.heads.iter().any(|h| h.who == Who::Naale));
        assert!((s_r0.ep3_stitch - 1.0).abs() < 1e-6);

        let s_g = shot_b15(ep3_base(948), 948);
        assert!(s_g.heads.iter().any(|h| h.who == Who::Girl));
        assert!(s_g.heads.iter().any(|h| h.who == Who::Naale));

        let s_d = shot_b15(ep3_base(970), 970);
        assert!(!s_d.inside);
        assert!(s_d.phone.is_none());
        assert_eq!(s_d.lantern, Some(v(-2.42, 0.98, 1.48)));
    }

    #[test]
    fn b13_reuses_exact_v1_after_819() {
        let s_dn = shot_b13(ep3_base(792), 792);
        let s_up = shot_b13(ep3_base(819), 819);
        let g_dn = s_dn.heads.iter().find(|h| h.who == Who::Girl).unwrap();
        let g_up = s_up.heads.iter().find(|h| h.who == Who::Girl).unwrap();
        let world = |h: &crate::scene::Head| h.r * h.gaze.0 + h.u * h.gaze.1 + h.f * h.gaze.2;
        assert!(world(g_dn).1 < -0.2);
        assert!((world(g_dn) - v(-0.90, -0.40, -0.12).norm()).len() < 1e-5);
        let exp = v(-0.96, 0.18, -0.14).norm();
        assert!((world(g_up) - exp).len() < 1e-5);
        assert!((g_up.f - exp).len() < 1e-5);
    }

    #[test]
    fn b06_reach_and_forearm_contact() {
        for fr in [364, 375, 389] {
            let (b, g, _) = b06_tug_poses(fr);
            let (b_el_l, b_wr_l) = b06_bride_left_forearm(&b);
            let fa = b_wr_l - b_el_l;
            let fa_len2 = fa.dot(fa);
            for i in 0..2 {
                let sho = girl_shoulder(&g, i);
                let wr = g.hands[i].pos;
                let reach = (wr - sho).len();
                assert!(reach <= 0.395, "fr {fr} hand {i} overextended: {reach}");
                let t = ((wr - b_el_l).dot(fa) / fa_len2).clamp(0.0, 1.0);
                let on_fa = b_el_l + fa * t;
                assert!((wr - on_fa).len() < 1e-4, "fr {fr} hand {i} not on forearm");
            }
        }
    }

    #[test]
    fn b12_contact_hits_first_letter() {
        let n = SILL_CARD_N.norm();
        let r = SILL_CARD_UP.cross(n).norm();
        let uaxis = n.cross(r);
        for fr in [724, 737, 750, 752, 762, 772] {
            let (_, _, _, p) = b12_card_contact(fr);
            let q = p - SILL_CARD_O;
            let u = q.dot(r) / 0.13 + 0.5;
            let w = 0.5 - q.dot(uaxis) / 0.18;
            let z = q.dot(n);
            assert!((0.18..=0.34).contains(&u), "fr {fr} u={u} outside 0.18..0.34");
            assert!((0.47..=0.64).contains(&w), "fr {fr} w={w} outside 0.47..0.64");
            assert!((z - 0.003).abs() < 1e-4, "fr {fr} z={z} != 0.003");
        }
    }

    #[test]
    fn b12_fingers_clear_card_surface() {
        for fr in [720, 740, 748, 760, 772] {
            let s = shot_b12(ep3_base(fr), fr);
            let (smear, pfade, tension, tip) = b12_card_contact(fr);
            assert!((s.ep3_props.card_smear - smear).abs() < 1e-6, "fr {fr} smear mismatch");
            assert!((s.ep3_props.pocket_fade - pfade).abs() < 1e-6, "fr {fr} pfade mismatch");
            assert!((s.ep3_props.thread_tension - tension).abs() < 1e-6, "fr {fr} tension mismatch");

            let hand = s
                .groups
                .iter()
                .find(|g| g.mat == mt::SK_D)
                .expect("Dada SK_D hand group missing");
            for (ci, cap) in hand.caps.iter().enumerate() {
                assert!(
                    cap.a.1 - cap.ra >= 0.0040,
                    "fr {fr} cap {ci}.a clips card: y-r={}",
                    cap.a.1 - cap.ra
                );
                if (cap.b - tip).len() > 0.015 {
                    assert!(
                        cap.b.1 - cap.rb >= 0.0040,
                        "fr {fr} cap {ci}.b clips card: y-r={}",
                        cap.b.1 - cap.rb
                    );
                }
            }
        }
    }

    #[test]
    fn b12_thread_continuity_and_tension() {
        let end = v(-0.60, 0.006, -1.93);
        let s_loose = shot_b12(ep3_base(750), 750);
        let s_taut = shot_b12(ep3_base(772), 772);
        for s in [&s_loose, &s_taut] {
            assert_eq!(s.ep3_props.threads.len(), 5);
            assert!((s.ep3_props.threads[0].0 - SILL_THREAD_B).len() < 1e-6);
            for i in 0..3 {
                assert!((s.ep3_props.threads[i].1 - s.ep3_props.threads[i + 1].0).len() < 1e-6);
            }
            for i in 0..4 {
                let (a, b) = s.ep3_props.threads[i];
                assert!((b - a).len() > 0.01);
            }
            assert!((s.ep3_props.threads[3].1 - end).len() < 1e-6);
            assert!((s.ep3_props.threads[4].0 - SILL_THREAD_C).len() < 1e-6);
            assert!((s.ep3_props.threads[4].1 - SILL_THREAD_D).len() < 1e-6);
            assert!((s.exposure - 0.94).abs() < 1e-6);
        }
        assert!(s_taut.ep3_props.thread_tension > s_loose.ep3_props.thread_tension);
        let dist_to_chord = |p: V| {
            let d = end - SILL_THREAD_B;
            let k = ((p - SILL_THREAD_B).dot(d) / d.dot(d)).clamp(0.0, 1.0);
            (p - (SILL_THREAD_B + d * k)).len()
        };
        for i in 0..3 {
            let p_loose = s_loose.ep3_props.threads[i].1;
            let p_taut = s_taut.ep3_props.threads[i].1;
            assert!(dist_to_chord(p_taut) < dist_to_chord(p_loose));
        }
    }
}
