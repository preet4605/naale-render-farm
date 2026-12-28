//! The film: one function from frame number to world state.
//! Naale Baa Part 3 (75.500 s locked narrator-led cut):
//! frames 0..1812 @ 24 fps (end exclusive), 1080x1920.
//!
//! Color progression:
//!   0..1150     -> 1900 K kerosene lantern low-key (faces clearly readable)
//!   1150..1368  -> 5200 K dawn haze (dawn 0.0 -> 0.75)
//!   1368..1812  -> 5400 K morning sunlight (dawn 1.0, unlit lantern)
use crate::ep3_baraati::{add_young_dada, populate_lane};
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

/// Set up the tabletop card + pocket photo + threads props on the sheltered stone surface.
fn setup_sill_card(s: &mut St, smear: f32, wipe: f32, pfade: f32, tension: f32, snap: f32) {
    s.ep3_props.active = true;
    s.ep3_props.card = Some((SILL_CARD_O, UP, v(0.06, 0.0, -0.998).norm()));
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
// Shot 1: N1 (0..169, 0.000-7.050 s) — Opening Hook on Sill + Stitched Bride Hint
// =========================================================================
fn shot_n1(mut s: St, fr: i32) -> St {
    s.rain = 0.25;
    s.inside = true;
    s.ep3_stitch = 1.0;
    s.eye_glow = 0.55;
    s.strip = true;
    s.amb = v(0.018, 0.015, 0.017);
    s.exposure = 1.12;
    setup_sill_card(&mut s, 0.0, 0.0, 0.12, 0.92, 0.0);
    sill_lights(&mut s, 0.62, 0.0);

    // Dada's chalk-white right hand & red-and-gold wrist strip resting gently beside the card edge (face NOT shown).
    let hd = h(
        v(0.130, 0.030, -1.522),
        v(-0.78, -0.04, -0.62).norm(),
        v(0.0, -1.0, 0.0),
        [0.10, 0.28, 0.36, 0.42, 0.48],
        0.04,
        0.90,
    );
    s.hand(&hd, 1.0, true, Who::Dada);
    white_thumb(&mut s, &hd);
    let el = hd.pos + v(0.24, 0.04, 0.16);
    let ax = (hd.pos - el).norm();
    let e1 = ax.cross(UP).norm();
    let e2 = ax.cross(e1);
    let cuff = hd.pos - ax * 0.064;
    s.groups.push(Group::new(vec![c(hd.pos, mixv(hd.pos, el, 0.55), 0.025, 0.034)], 0.016, mt::SK_D, 1, false));
    s.groups.push(Group::new(vec![c(cuff, el, 0.044, 0.056)], 0.024, mt::SHIRT_D, 3, false));
    let wc = hd.pos - ax * 0.016;
    s.groups.push(Group::new(vec![c(wc - ax * 0.016, wc + ax * 0.016, 0.033, 0.033)], 0.001, mt::STRIP, 10, false));
    let _ = e2;
    motes(&mut s, v(0.0, 0.18, -1.55), v(0.55, 0.30, 0.45), 18, WARM_1900K * 0.45);

    let u = fss(0, 168, fr);
    cam(&mut s, mixv(v(0.02, 0.40, -1.00), v(0.0, 0.34, -1.10), u), v(-0.02, 0.05, -1.56), mix(44.0, 40.0, u));
    shake(&mut s, 0.008, 301.);
    s
}

// =========================================================================
// Shot 2: B03 (169..204, 7.050-8.500 s) — Two Knocks + Stitched Bride Flinches
// =========================================================================
fn shot_b03(mut s: St, fr: i32) -> St {
    s.inside = true;
    s.ep3_stitch = 1.0;
    s.eye_glow = 0.82;
    s.rain = 0.35;
    s.amb = v(0.012, 0.015, 0.022);

    let k1 = if fr >= 173 { (-((fr - 173) as f32) * 0.40).exp() } else { 0.0 };
    let k2 = if fr >= 183 { (-((fr - 183) as f32) * 0.40).exp() } else { 0.0 };
    let knock = k1.max(k2);
    s.door = [knock * 0.012 * ((fr as f32) * 2.8).sin(), 0.0];

    // Bride standing inside behind glass pane, flinching back on each knock.
    let recoil = 0.14 * fss(173, 178, fr) + 0.10 * fss(183, 189, fr);
    let mut b = bride_hide(0.25);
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
    b.hands[0].pos = b.chest + b.hf * 0.16 + UP * 0.12;
    b.hands[1].pos = b.chest + b.hf * 0.14 - b.side * 0.10 + UP * 0.06;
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

    cam(&mut s, v(-2.62, 1.46, 1.48), b.head + v(0.0, -0.04, 0.0), 34.0 - 1.6 * knock);
    pt(&mut s, v(-2.55, 1.58, 1.24), WARM_1900K * (1.15 * (1.0 - 0.25 * knock)), 12., 0.0014);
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
    cam(&mut s, mixv(v(-2.86, 1.24, 1.46), v(-2.78, 1.22, 1.49), u), g.head + v(-0.04, -0.02, 0.02), 34.0);
    actor_lights(&mut s, g.head, g.hf, -1.0, WARM_1900K * 1.15, RIM_B * 0.52, SKY_FILL * 0.72, 0.0010);
    shake(&mut s, 0.008, 303.);
    s
}

// =========================================================================
// Shot 4: N_P8 (240..300, 10.000-12.500 s) — Red-Gold Strip Taut + Clock Hits 12:00
// =========================================================================
fn shot_np8(mut s: St, fr: i32) -> St {
    s.inside = true;
    s.clock_on = true;
    s.clock = 0.0; // Midnight 12:00
    s.strip = true;
    s.drape = 0.0;
    s.amb = v(0.014, 0.014, 0.020);

    let u = fss(240, 299, fr);
    let pulse = 1.0 + 0.18 * ((fr - 240) as f32 * 0.22).sin().abs();

    if fr < 272 {
        // Inside close-up: taut red-and-gold cloth strip & ritual threads pulling tight.
        s.ep3_props.active = true;
        s.ep3_props.card = None;
        s.ep3_props.pocket_photo = None;
        s.ep3_props.photo_frame = None;
        s.ep3_props.call_screen = None;
        s.ep3_props.threads = vec![
            (v(-0.18, 1.24, -1.78), v(0.22, 1.26, -1.78)),
            (v(-0.18, 1.22, -1.76), v(0.22, 1.20, -1.76)),
        ];
        s.ep3_props.thread_tension = mix(0.25, 1.0, fss(240, 268, fr));
        s.hem = Some((v(0.0, 1.24, -1.80), v(0.0, 0.08, 1.0).norm(), UP));
        cam(&mut s, mixv(v(0.02, 1.26, -1.22), v(0.0, 1.25, -1.30), u), v(0.0, 1.24, -1.79), 34.0);
        pt(&mut s, v(-0.26, 1.38, -1.42), WARM_1900K * (0.95 * pulse), 12., 0.0012);
        pt(&mut s, v(0.32, 1.44, -1.48), RIM_B * 0.48, 12., 0.0);
    } else {
        // Wall clock striking midnight 12:00 with mounting tension.
        let v_u = fss(272, 299, fr);
        cam(&mut s, mixv(v(-0.52, 1.93, -1.46), v(-0.54, 1.95, -1.56), v_u), v(-0.55, 1.95, -2.17), 32.0);
        pt(&mut s, v(-0.85, 2.08, -1.72), WARM_1900K * (0.90 * pulse), 12., 0.0010);
        pt(&mut s, v(-0.12, 2.12, -1.68), RIM_B * 0.42, 12., 0.0);
    }
    shake(&mut s, 0.010, 304.);
    s
}

// =========================================================================
// Shot 5: B05_HIT (300..336, 12.500-14.000 s) — DROP 1 Hit! Ignite Wave + First Dada Face Reveal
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
    s.exposure = 1.08;

    let hit_kick = (-((fr - 300) as f32) * 0.28).exp();
    let mut p = stand_base(Who::Dada, -2.78, 1.55, v(-0.82, 0.0, -0.56).norm());
    let right = p.side;
    let fwd = UP.cross(right).norm();
    let lo = p.chest - right * 0.28 + fwd * 0.20 - UP * 0.08;
    p.hands[1].pos = lo + UP * 0.31;
    p.hands[1].f = (-UP + fwd * 0.10).norm();
    p.hands[1].n = right;
    p.epole = [
        (right * 0.92 - UP * 0.35 - fwd * 0.25).norm(),
        (-right * 0.92 - UP * 0.35 - fwd * 0.25).norm(),
    ];
    // Turn Dada cleanly toward porch camera (-X/-Z) so full face & lit flooded lane read together.
    let f = v(-0.82, 0.04, -0.56).norm();
    p.hf = f;
    p.gaze = f;
    p.open = 0.92;
    p.brow = 0.32;
    breathe(&mut p, fr, 0.1);
    dada(&mut s, &p);
    lamp(&mut s, lo, 0.95 + 0.45 * hit_kick);

    add_lane_lights(&mut s);
    let u = fss(300, 335, fr);
    // Camera placed OUTSIDE on the porch (x < -2.30, zero wall occlusion!).
    cam(&mut s, mixv(v(-3.78, 1.48, 0.78), v(-3.66, 1.46, 0.86), u), p.head + v(0.0, -0.04, 0.0), 40.0 - 3.5 * hit_kick);
    // Warm 1900 K lantern key across Dada's full face + cool moonlight rim.
    pt(&mut s, v(-3.36, 1.56, 0.94), WARM_1900K * (1.15 + 0.30 * hit_kick), 12., 0.0010);
    pt(&mut s, v(-2.48, 1.85, 2.35), RIM_B * 0.85, 12., 0.0);
    shake(&mut s, 0.22 * hit_kick + 0.012, 305.);
    s
}

// =========================================================================
// Shot 6: B06 (336..390, 14.000-16.250 s) — Wide Flooded Lane + Drowned Baraatis
// =========================================================================
fn shot_b06(mut s: St, fr: i32) -> St {
    s.inside = false;
    s.rain = 0.30;
    s.ep3_village.enabled = true;
    s.ep3_village.ignite_wave = 1.0;
    s.ep3_village.snuff_wave = 0.0;
    s.ep3_village.dawn = 0.0;
    s.ep3_baraati.active = true;
    s.ep3_baraati.list = populate_lane(16);
    s.ep3_baraati.pivot_t = 0.0;
    s.amb = v(0.015, 0.021, 0.034);
    s.exposure = 1.12;

    add_lane_lights(&mut s);
    // Warm foreground lantern key + cool front fill + moonlight rim (<= 9 lights total).
    pt(&mut s, v(-3.6, 1.85, -1.25), WARM_1900K * 8.5, 6.0, 0.0008);
    pt(&mut s, v(-2.6, 2.1, 1.15), v(0.50, 0.68, 0.96) * 5.2, 6.0, 0.0);
    pt(&mut s, v(-11.5, 5.5, 0.4), v(0.52, 0.72, 1.0) * 24.0, 4.5, 0.0);

    let u = fss(336, 389, fr);
    cam(&mut s, mixv(v(-3.0, 1.44, 0.22), v(-4.1, 1.38, 0.14), u), v(-10.5, 1.12, 0.0), 46.0);
    shake(&mut s, 0.010, 306.);
    s
}

// =========================================================================
// Shot 7: N2 (390..528, 16.250-22.000 s) — Dada Sets Lantern + Young Dada Flashback
// =========================================================================
fn shot_n2(mut s: St, fr: i32) -> St {
    if fr < 448 {
        // Present-day Dada sets the kerosene lantern beside the card & pocket photo on the sill.
        s.inside = true;
        s.rain = 0.22;
        s.strip = true;
        s.amb = v(0.016, 0.014, 0.018);
        s.exposure = 1.10;
        setup_sill_card(&mut s, 0.0, 0.0, 0.18, 0.90, 0.0);
        let drop_k = feout(396, 434, fr);
        let lamp_p = mixv(SILL_LAMP_O + v(0.0, 0.18, 0.04), SILL_LAMP_O, drop_k);
        s.lantern = Some(lamp_p);
        let fk = flick(s.t);
        s.lit = fk;
        pt(&mut s, lamp_p + v(0.0, 0.18, 0.12), WARM_1900K * (0.72 * fk), 14., 0.0014);
        pt(&mut s, v(0.32, 0.58, -1.12), v(0.92, 0.84, 0.76) * 0.30, 10., 0.0);
        pt(&mut s, v(0.45, 0.42, -2.02), RIM_B * 0.16, 12., 0.0);
        motes(&mut s, v(-0.08, 0.18, -1.55), v(0.50, 0.28, 0.40), 16, WARM_1900K * 0.42);
        let u = fss(390, 447, fr);
        cam(&mut s, mixv(v(-0.08, 0.42, -1.00), v(-0.04, 0.36, -1.12), u), v(-0.14, 0.08, -1.58), 42.0);
        shake(&mut s, 0.008, 307.);
    } else {
        // Flashback: Young Dada matching approved young_dada.png lighting.
        s.inside = true;
        s.rain = 0.0;
        s.wet = 0.0;
        s.amb = v(0.007, 0.010, 0.016);
        s.exposure = 0.96;
        add_young_dada(&mut s, v(0.0, 0.0, 0.0), 0.0);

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

        let u = fss(448, 527, fr);
        motes(&mut s, v(0.0, 1.48, 0.35), v(0.95, 0.60, 0.70), 20, WARM_1900K * 0.38);
        cam(&mut s, mixv(v(-0.20, 1.48, 1.38), v(-0.18, 1.48, 1.24), u), v(0.0, 1.38, 0.0), 38.0);
        shake(&mut s, 0.006, 308.);
    }
    s
}

// =========================================================================
// Shot 8: N_P4 (528..636, 22.000-26.500 s) — RUK Erase Flash + Remorseful Dada
// =========================================================================
fn shot_np4(mut s: St, fr: i32) -> St {
    if fr < 582 {
        // Close-up of RUK (ನಿಲ್ಲು) chalk erase on stone floor by Dada's chalk thumb.
        s.inside = true;
        s.fig = false;
        s.fw_c = v(0.35, 0.0, 0.15);
        s.fword = 1.0;
        let w = flin(532, 576, fr);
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
        chalk_dust(&mut s, tip, 532.0 / 24.0, 60, 0.30, 309);

        cam(&mut s, v(0.35, 0.92, 0.20), v(0.35, 0.0, 0.15), 40.0);
        pt(&mut s, v(0.15, 0.72, 0.45), DADA_G * 0.46, 12., 0.0012);
        pt(&mut s, v(0.75, 0.85, -0.25), RIM_B * 0.34, 12., 0.0);
        shake(&mut s, 0.016, 309.);
    } else {
        // Present-day Dada looking down at the wedding card, full face lit and remorseful.
        s.inside = true;
        s.strip = true;
        s.rain = 0.20;
        s.amb = AMB_IN;
        let mut p = stand_base(Who::Dada, 0.0, -1.08, v(0.0, -0.34, -0.94).norm());
        p.hf = v(0.0, -0.36, -0.93).norm();
        p.gaze = p.hf;
        p.brow = -0.32;
        p.open = 0.76 * auto_blink(fr, 78., 8.);
        breathe(&mut p, fr, 0.3);
        dada(&mut s, &p);
        setup_sill_card(&mut s, 0.0, 0.0, 0.18, 0.90, 0.0);
        s.lantern = Some(SILL_LAMP_O);
        s.lit = flick(s.t);
        let u = fss(582, 635, fr);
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
// Shot 10: B11 (684..720, 28.500-30.000 s) — CU Dada Calm Resolute ("Apna naam.")
// =========================================================================
fn shot_b11(mut s: St, fr: i32) -> St {
    s.inside = true;
    s.strip = true;
    s.rain = 0.18;
    s.amb = AMB_IN;
    let mut p = stand_base(Who::Dada, 0.0, -1.05, v(-0.18, -0.18, -0.96).norm());
    p.hf = v(-0.12, -0.22, -0.96).norm();
    p.gaze = p.hf;
    p.brow = 0.28;
    p.open = 0.84;
    p.mouth = wave_mouth("B11", s.t);
    breathe(&mut p, fr, 0.2);
    dada(&mut s, &p);
    let u = fss(684, 719, fr);
    cam(&mut s, mixv(v(-0.22, 1.58, -1.62), v(-0.18, 1.57, -1.55), u), p.head + v(0.0, -0.02, 0.0), 30.0);
    actor_lights(&mut s, p.head, p.hf, -1.0, WARM_1900K * 1.48, RIM_B * 0.45, SKY_FILL * 0.62, 0.0010);
    shake(&mut s, 0.006, 312.);
    s
}

// =========================================================================
// Shot 11: B12 (720..792, 30.000-33.000 s) — Smear & Redraw Proof on Sheltered Sill
// =========================================================================
fn shot_b12(mut s: St, fr: i32) -> St {
    s.inside = true;
    s.rain = 0.0;
    s.amb = v(0.018, 0.015, 0.016);
    s.exposure = 1.15;

    let (smear, pfade, tension) = if fr < 756 {
        let k = flin(724, 750, fr);
        (k, mix(0.15, 0.90, k), mix(0.95, 0.15, k))
    } else {
        let k = flin(760, 786, fr);
        (mix(0.85, 0.0, k), mix(0.90, 0.15, k), mix(0.15, 0.95, k))
    };

    setup_sill_card(&mut s, smear, 0.0, pfade, tension, 0.0);
    if fr >= 724 && fr < 756 {
        chalk_dust(&mut s, SILL_CARD_O + v(-0.02, 0.015, 0.0), 724.0 / 24.0, 26, 0.16, 313);
    }
    if fr >= 760 {
        chalk_dust(&mut s, SILL_CARD_O + v(-0.02, 0.015, 0.0), 760.0 / 24.0, 24, 0.16, 314);
    }
    sill_lights(&mut s, 0.60, 0.0);
    cam(&mut s, v(-0.04, 0.44, -0.98), v(-0.06, 0.08, -1.58), 42.0);
    shake(&mut s, 0.006, 313.);
    s
}

// =========================================================================
// Shot 12: B13 (792..852, 33.000-35.500 s) — Girl Steps Back Looking Up
// =========================================================================
fn shot_b13(mut s: St, fr: i32) -> St {
    s.inside = true;
    s.win_word = 1.0;
    s.rain = 0.22;
    s.amb = v(0.013, 0.015, 0.022);

    let back = 0.12 * fss(792, 822, fr);
    let mut g = girl_stand(-1.96 + back, 1.55, v(-0.98, 0.10, -0.14).norm());
    g.hf = v(-0.96, 0.18, -0.14).norm();
    g.gaze = g.hf;
    g.brow = 0.60;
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
// Shot 13: B14 (852..906, 35.500-37.750 s) — Kindergarten Photo Insert + Pockets Phone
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
        // Cut back to Dada outside girl's house slipping speaker phone toward shirt pocket.
        s.inside = false;
        s.strip = true;
        s.rain = 0.26;
        s.amb = v(0.012, 0.016, 0.024);
        let mut p = stand_base(Who::Dada, -2.78, 1.55, v(-0.84, 0.0, 0.54).norm());
        let right = p.side;
        let fwd = UP.cross(right).norm();
        let tuck = fss(884, 902, fr);
        p.hands[0].pos = mixv(
            p.chest + right * 0.22 + fwd * 0.22 - UP * 0.10,
            p.chest + right * 0.16 + fwd * 0.16 - UP * 0.16,
            tuck,
        );
        p.epole = [
            (right * 0.92 - UP * 0.35 - fwd * 0.25).norm(),
            (-right * 0.92 - UP * 0.35 - fwd * 0.25).norm(),
        ];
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
// Shot 14: B15 (906..984, 37.750-41.000 s) — Door-Gap Horror + Dada Startled/Resolute
// =========================================================================
fn shot_b15(mut s: St, fr: i32) -> St {
    if fr < 952 {
        // Exact moody blue-green door crack framing from ep3_props::test_state_door_hands().
        s.inside = true;
        s.rain = 0.0;
        s.exposure = 1.02;
        s.amb = v(0.008, 0.014, 0.026);
        s.house2 = 1.0;
        s.door = [0.0, 0.0];
        // Tiny latch shudder so wet fingers never clip latch bar (top y = 1.067, fingers y >= 1.099).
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
    } else {
        // Cut to Dada startled then resolute, full face readable.
        s.inside = false;
        s.strip = true;
        s.rain = 0.28;
        s.amb = v(0.012, 0.016, 0.024);
        let mut p = stand_base(Who::Dada, -2.78, 1.55, v(-0.84, 0.0, -0.54).norm());
        let right = p.side;
        let fwd = UP.cross(right).norm();
        p.epole = [
            (right * 0.92 - UP * 0.35 - fwd * 0.25).norm(),
            (-right * 0.92 - UP * 0.35 - fwd * 0.25).norm(),
        ];
        p.hf = v(-0.84, 0.02, -0.54).norm();
        p.gaze = p.hf;
        p.open = mix(1.06, 0.88, fss(952, 976, fr));
        p.brow = mix(0.15, 0.52, fss(956, 980, fr));
        breathe(&mut p, fr, 0.2);
        dada(&mut s, &p);
        s.lantern = Some(v(-2.42, 0.98, 1.48));
        s.lit = flick(s.t);
        // Camera placed OUTSIDE on the porch (x < -2.45, zero wall occlusion!).
        cam(&mut s, v(-3.68, 1.52, 1.16), p.head + v(0.0, -0.02, 0.0), 34.0);
        actor_lights(&mut s, p.head, v(-0.84, 0.0, -0.54).norm(), 1.0, WARM_1900K * 1.18, RIM_B * 0.45, SKY_FILL * 0.58, 0.0010);
        shake(&mut s, 0.012, 318.);
    }
    s
}

// =========================================================================
// Shot 15: B16 (984..1014, 41.000-42.250 s) — Vacuum Silence, Dada Turns to Lane
// =========================================================================
fn shot_b16(mut s: St, fr: i32) -> St {
    s.inside = false;
    s.strip = true;
    s.rain = 0.16;
    s.amb = v(0.012, 0.016, 0.024);
    let u = fss(984, 1013, fr);
    let yaw = mix(0.25, std::f32::consts::PI - 0.15, u);
    let f = v(yaw.cos(), 0.0, yaw.sin()).norm();
    let mut p = stand_base(Who::Dada, -2.86, 1.18, f);
    p.open = 0.80;
    p.brow = 0.35;
    breathe(&mut p, fr, 0.5);
    dada(&mut s, &p);
    s.lantern = Some(v(-2.42, 0.98, 1.48));
    s.lit = flick(s.t);
    cam(&mut s, v(-3.82, 1.48, 1.72), p.head + v(-0.04, -0.06, 0.0), 40.0);
    actor_lights(&mut s, p.head, v(-0.78, 0.0, 0.62).norm(), -1.0, WARM_1900K * 1.25, RIM_B * 0.45, SKY_FILL * 0.55, 0.0010);
    shake(&mut s, 0.004, 319.);
    s
}

// =========================================================================
// Shot 16: B17 (1014..1116, 42.250-46.500 s) — "Baraat meri hai. Mere peechhe aao."
// =========================================================================
fn shot_b17(mut s: St, fr: i32) -> St {
    s.inside = false;
    s.strip = true;
    s.rain = 0.24;
    s.ep3_village.enabled = true;
    s.ep3_village.ignite_wave = 1.0;
    s.ep3_village.snuff_wave = 0.0;
    s.ep3_village.dawn = 0.0;
    s.amb = v(0.015, 0.020, 0.032);
    s.exposure = 1.08;

    let crouch = fss(1028, 1044, fr) * (1.0 - fss(1078, 1094, fr));
    let mut p = stand_base(Who::Dada, -3.10, 0.30, v(-0.88, 0.0, 0.46).norm());
    p.pelvis.1 -= 0.24 * crouch;
    p.chest.1 -= 0.28 * crouch;
    p.neck.1 -= 0.30 * crouch;
    p.head.1 -= 0.30 * crouch;
    let right = p.side;
    let fwd = UP.cross(right).norm();
    p.hands[0].pos = mixv(p.hands[0].pos, v(-3.36, 0.04, 0.32), crouch);
    p.hands[1].pos = p.pelvis - right * 0.27 + fwd * 0.04;
    p.epole = [
        (right * 0.92 - UP * 0.38 - fwd * 0.30).norm(),
        (-right * 0.92 - UP * 0.38 - fwd * 0.30).norm(),
    ];
    p.hf = v(-0.80, -0.22 * crouch, 0.56).norm();
    p.gaze = p.hf;
    p.open = 0.90;
    p.brow = 0.55;
    p.mouth = wave_mouth("B17", s.t);
    breathe(&mut p, fr, 0.3);
    dada(&mut s, &p);

    s.fword = flin(1030, 1085, fr);
    s.fw_c = v(-3.32, 0.0, 0.28);
    if fr >= 1030 && fr < 1090 {
        chalk_dust(&mut s, v(-3.32, 0.02, 0.28), 1030.0 / 24.0, 45, 0.26, 320);
    }
    s.ep3_props.active = true;
    s.ep3_props.threads = vec![
        (v(-3.32, 0.02, -0.18), v(-3.32, 0.02, 0.72)),
        (v(-3.46, 0.02, -0.08), v(-3.26, 0.02, 0.58)),
    ];
    s.ep3_props.thread_tension = 0.96;
    s.lantern = Some(v(-2.42, 0.98, 1.48));
    s.lit = flick(s.t);

    add_lane_lights(&mut s);
    let u = fss(1014, 1115, fr);
    cam(&mut s, mixv(v(-4.48, 1.42, 1.32), v(-4.32, 1.38, 1.24), u), p.head + v(0.0, -0.18 * crouch, 0.0), 42.0);
    pt(&mut s, actor_key_pos(p.head, p.hf, -1.0), WARM_1900K * 1.65, 12., 0.0010);
    pt(&mut s, p.head + v(0.55, 0.65, 0.95), RIM_B * 0.95, 12., 0.0);
    shake(&mut s, 0.010, 320.);
    s
}

// =========================================================================
// Shot 17: B18_19 (1116..1260, 46.500-52.500 s) — DROP 2 Biggest! Pivot, Wipe & Liberation
// =========================================================================
fn shot_b18_19(mut s: St, fr: i32) -> St {
    if fr < 1176 {
        // Wide lane: drowned baraatis pivot in unison, lamps snuff in rolling wave.
        s.inside = false;
        s.rain = 0.22;
        s.ep3_village.enabled = true;
        s.ep3_village.ignite_wave = 1.0;
        s.ep3_village.snuff_wave = flin(1150, 1228, fr);
        s.ep3_village.dawn = flin(1190, 1260, fr) * 0.55;
        s.ep3_baraati.active = true;
        s.ep3_baraati.list = populate_lane(16);
        s.ep3_baraati.pivot_t = fss(1116, 1148, fr);
        s.amb = v(0.016, 0.022, 0.036);
        s.exposure = 1.12;
        add_lane_lights(&mut s);
        let snuff = s.ep3_village.snuff_wave;
        pt(&mut s, v(-3.6, 1.9, -1.2), WARM_1900K * (7.5 * (1.0 - 0.65 * snuff)), 6.0, 0.0008);
        pt(&mut s, v(-2.8, 2.2, 1.2), DAWN_5200K * 6.0, 6.0, 0.0);
        pt(&mut s, v(-11.5, 5.5, 0.4), v(0.52, 0.72, 1.0) * 26.0, 4.5, 0.0);
        let u = fss(1116, 1175, fr);
        let kick = (-((fr - 1116) as f32) * 0.24).exp();
        cam(&mut s, mixv(v(-3.1, 1.46, 0.18), v(-4.3, 1.40, 0.10), u), v(-11.0, 1.12, 0.0), 46.0 - 3.5 * kick);
        shake(&mut s, 0.32 * kick + 0.012, 321.);
    } else if fr < 1218 {
        // CU: chalk-white right thumb wipes "Dada" signature clean; threads snap; face fades.
        s.inside = true;
        s.rain = 0.08;
        let dawn = flin(1176, 1218, fr) * 0.35;
        s.ep3_village.dawn = dawn;
        s.amb = mixv(v(0.018, 0.016, 0.018), v(0.06, 0.075, 0.10), dawn);
        s.exposure = 1.12;
        let wipe = flin(1178, 1212, fr);
        let pfade = mix(0.20, 1.0, wipe);
        let snap = flin(1194, 1216, fr);
        setup_sill_card(&mut s, 0.0, wipe, pfade, mix(0.92, 0.12, wipe), snap);
        sill_lights(&mut s, 0.45 * (1.0 - wipe * 0.7), dawn);
        // Right thumb sweeping across the signature.
        let tx = mix(-0.115, -0.012, wipe);
        let tip = v(tx, 0.010, -1.53);
        let mut hd = h(v(0., 0., 0.), v(-0.78, -0.40, -0.48).norm(), v(-0.1, -0.9, 0.4).norm(), [0.12, 1.2, 1.35, 1.4, 1.4], 0.02, 0.95);
        let d = St::thumb_tip(&hd, 1., true);
        hd.pos = tip - d;
        s.hand(&hd, 1., true, Who::Dada);
        white_thumb(&mut s, &hd);
        chalk_dust(&mut s, tip, 1178.0 / 24.0, 22, 0.18, 322);
        cam(&mut s, v(-0.04, 0.38, -1.04), v(-0.06, 0.03, -1.53), 38.0);
        shake(&mut s, 0.012, 322.);
    } else {
        // Freed bride in 5200 K dawn haze, stitch falls away, soft serene smile.
        s.inside = false;
        s.rain = 0.08;
        let dawn = mix(0.55, 0.75, flin(1218, 1259, fr));
        s.ep3_village.dawn = dawn;
        s.ep3_stitch = 1.0 - flin(1218, 1244, fr);
        s.eye_glow = 0.25;
        s.amb = mixv(AMB_OUT, v(0.025, 0.032, 0.044), dawn);
        s.exposure = 1.00;

        let mut b = bride_hide(0.0);
        let base = v(-2.90, 0.0, 1.55);
        b.pelvis = base + UP * 0.68;
        b.chest = base + UP * 1.16;
        b.neck = base + UP * 1.38;
        b.head = base + UP * 1.52;
        b.hf = v(-0.84, 0.04, 0.54).norm();
        b.gaze = b.hf;
        b.side = side(b.hf);
        b.hside = b.side;
        b.feet = [base + b.side * 0.10 + UP * 0.06, base - b.side * 0.10 + UP * 0.06];
        b.hands[0].pos = b.pelvis + b.side * 0.22 + UP * 0.14;
        b.hands[1].pos = b.pelvis - b.side * 0.22 + UP * 0.14;
        b.open = 0.88;
        b.mouth = 0.25;
        breathe(&mut b, fr, 0.4);
        body(&mut s, &b);

        let u = fss(1218, 1259, fr);
        // Camera placed OUTSIDE on the porch (x < -2.45, zero wall occlusion!).
        cam(&mut s, mixv(v(-3.78, 1.52, 2.08), v(-3.70, 1.54, 2.02), u), b.head + v(0.0, -0.02, 0.0), 34.0);
        actor_lights(&mut s, b.head, b.hf, -1.0, DAWN_5200K * 0.55, SKY_FILL * 0.24, SUN_5400K * 0.32, 0.0006);
        shake(&mut s, 0.005, 323.);
    }
    s
}

// =========================================================================
// Shot 18: N3 (1260..1368, 52.500-57.000 s) — Phone Call Screen Morphs DADA -> Number
// =========================================================================
fn shot_n3(mut s: St, fr: i32) -> St {
    s.inside = true;
    s.rain = 0.04;
    let dawn = mix(0.65, 0.82, flin(1260, 1367, fr));
    s.ep3_village.dawn = dawn;
    s.amb = mixv(v(0.020, 0.028, 0.040), v(0.035, 0.042, 0.052), dawn);
    s.exposure = 1.04;

    s.ep3_props.active = true;
    s.ep3_props.card = None;
    s.ep3_props.pocket_photo = None;
    s.ep3_props.photo_frame = None;
    s.ep3_props.threads.clear();
    s.ep3_props.call_screen = Some((SILL_CALL_O, UP, v(-0.05, 0.0, -0.998).norm()));
    s.ep3_props.call_morph = fss(1284, 1326, fr);

    sill_lights(&mut s, 0.0, dawn);
    let u = fss(1260, 1367, fr);
    cam(&mut s, mixv(v(0.078, 0.34, -1.32), v(0.078, 0.28, -1.36), u), SILL_CALL_O, 34.0);
    shake(&mut s, 0.004, 324.);
    s
}

/// Shared 5400 K morning sunlight base for solo Dada beats (B20, B24, B25, B26, B27).
fn dawn_sun_base(mut s: St) -> St {
    s.inside = false;
    s.rain = 0.0;
    s.strip = true;
    s.ep3_village.enabled = true;
    s.ep3_village.ignite_wave = 0.0;
    s.ep3_village.snuff_wave = 1.0;
    s.ep3_village.dawn = 1.0;
    s.amb = v(0.028, 0.036, 0.048);
    s.exposure = 0.94;
    s
}

// =========================================================================
// Shot 19: B20 (1368..1410, 57.000-58.750 s) — 5400 K Sunlight, Aarav on Speaker
// =========================================================================
fn shot_b20(mut s: St, fr: i32) -> St {
    s = dawn_sun_base(s);
    let mut p = stand_base(Who::Dada, -3.15, 0.45, v(-0.78, 0.0, 0.62).norm());
    p.open = 0.72;
    p.brow = 0.12;
    p.mouth = 0.0; // Voice is Aarav on speaker
    breathe(&mut p, fr, 0.2);
    dada(&mut s, &p);
    s.lantern = Some(v(-2.42, 0.98, 1.48));
    s.lit = 0.0;

    let u = fss(1368, 1409, fr);
    cam(&mut s, mixv(v(-3.82, 1.56, 1.18), v(-3.76, 1.56, 1.14), u), p.head + v(0.0, -0.02, 0.0), 34.0);
    actor_lights(&mut s, p.head, p.hf, -1.0, SUN_5400K * 0.48, SKY_FILL * 0.22, DAWN_5200K * 0.30, 0.0004);
    shake(&mut s, 0.004, 325.);
    s
}

// =========================================================================
// Shot 20: B24 (1410..1452, 58.750-60.500 s) — Hurt Smile, Lifts Unlit Lantern
// =========================================================================
fn shot_b24(mut s: St, fr: i32) -> St {
    s = dawn_sun_base(s);
    s.ep3_village.puddle_freeze = 0.0;
    let lift = fss(1422, 1446, fr);
    let mut p = stand_base(Who::Dada, -3.15, 0.45, v(-0.82, -0.06, 0.56).norm());
    p.hf = v(-0.80, -0.10, 0.58).norm();
    p.gaze = p.hf;
    p.mouth = 0.14; // Silent hurt smile
    p.open = 0.78 * auto_blink(fr, 70., 15.);
    let right = p.side;
    let fwd = UP.cross(right).norm();
    let lo_dn = p.pelvis - right * 0.28 + fwd * 0.10 - UP * 0.34;
    let lo_up = p.pelvis - right * 0.28 + fwd * 0.10 - UP * 0.06;
    let lo = mixv(lo_dn, lo_up, lift);
    p.hands[1].pos = lo + UP * 0.30;
    p.hands[1].f = (-UP + fwd * 0.12).norm();
    p.hands[1].n = right;
    p.epole[1] = (-right * 0.92 - UP * 0.35 - fwd * 0.25).norm();
    p.epole[0] = (right * 0.92 - UP * 0.35 - fwd * 0.25).norm();
    breathe(&mut p, fr, 0.4);
    dada(&mut s, &p);
    s.lantern = Some(lo);
    s.lit = 0.0;

    cam(&mut s, v(-3.98, 1.48, 1.24), p.head + v(0.0, -0.10, 0.0), 38.0);
    actor_lights(&mut s, p.head, p.hf, -1.0, SUN_5400K * 0.48, SKY_FILL * 0.22, DAWN_5200K * 0.30, 0.0004);
    shake(&mut s, 0.005, 326.);
    s
}

// =========================================================================
// Shot 21: B25 (1452..1512, 60.500-63.000 s) — Unknown Caller, Alert in Sunlight
// =========================================================================
fn shot_b25(mut s: St, fr: i32) -> St {
    s = dawn_sun_base(s);
    s.ep3_village.puddle_freeze = 0.0;
    let mut p = stand_base(Who::Dada, -3.15, 0.45, v(-0.86, 0.0, 0.50).norm());
    p.open = 0.92;
    p.brow = 0.45;
    let right = p.side;
    let fwd = UP.cross(right).norm();
    let lo = p.pelvis - right * 0.28 + fwd * 0.10 - UP * 0.06;
    p.hands[1].pos = lo + UP * 0.30;
    p.hands[1].f = (-UP + fwd * 0.12).norm();
    p.hands[1].n = right;
    p.epole[1] = (-right * 0.92 - UP * 0.35 - fwd * 0.25).norm();
    p.hands[0].pos = p.chest + right * 0.22 + fwd * 0.20 - UP * 0.08; // Speaker phone near right chest/hand
    p.hands[0].f = (fwd * 0.5 + UP * 0.6 - right * 0.2).norm();
    p.epole[0] = (right * 0.90 - UP * 0.40 - fwd * 0.25).norm();
    breathe(&mut p, fr, 0.6);
    dada(&mut s, &p);
    s.lantern = Some(lo);
    s.lit = 0.0;

    let u = fss(1452, 1511, fr);
    cam(&mut s, mixv(v(-3.88, 1.54, 1.18), v(-3.80, 1.55, 1.12), u), p.head + v(0.0, -0.06, 0.0), 36.0);
    actor_lights(&mut s, p.head, p.hf, -1.0, SUN_5400K * 0.48, SKY_FILL * 0.22, DAWN_5200K * 0.30, 0.0004);
    shake(&mut s, 0.005, 327.);
    s
}

// =========================================================================
// Shot 22: B26 (1512..1572, 63.000-65.500 s) — "Don't let them dap."
// =========================================================================
fn shot_b26(mut s: St, fr: i32) -> St {
    s = dawn_sun_base(s);
    s.ep3_village.puddle_freeze = 0.0;
    let mut p = stand_base(Who::Dada, -3.15, 0.45, v(-0.88, 0.0, 0.46).norm());
    p.open = 0.76;
    p.brow = 0.55;
    p.mouth = wave_mouth("B26", s.t);
    let pocket_k = fss(1556, 1571, fr);
    let right = p.side;
    let fwd = UP.cross(right).norm();
    let lo = p.pelvis - right * 0.28 + fwd * 0.10 - UP * 0.06;
    p.hands[1].pos = lo + UP * 0.30;
    p.hands[1].f = (-UP + fwd * 0.12).norm();
    p.hands[1].n = right;
    p.epole[1] = (-right * 0.92 - UP * 0.35 - fwd * 0.25).norm();
    p.hands[0].pos = mixv(
        p.chest + right * 0.22 + fwd * 0.20 - UP * 0.08,
        p.chest + right * 0.16 + fwd * 0.14 - UP * 0.14,
        pocket_k,
    );
    p.hands[0].f = (fwd * 0.5 + UP * 0.6 - right * 0.2).norm();
    p.epole[0] = (right * 0.90 - UP * 0.40 - fwd * 0.25).norm();
    breathe(&mut p, fr, 0.1);
    dada(&mut s, &p);
    s.lantern = Some(lo);
    s.lit = 0.0;

    let u = fss(1512, 1571, fr);
    cam(&mut s, mixv(v(-3.72, 1.56, 1.02), v(-3.66, 1.57, 0.98), u), p.head + v(0.0, -0.02, 0.0), 30.0);
    actor_lights(&mut s, p.head, p.hf, -1.0, SUN_5400K * 0.50, SKY_FILL * 0.22, DAWN_5200K * 0.30, 0.0004);
    shake(&mut s, 0.004, 328.);
    s
}

// =========================================================================
// Shot 23: B27 (1572..1812, 65.500-75.500 s) — DROP 3 Final! Amber Eyes, RUK, Freeze & Walk-Off
// =========================================================================
fn shot_b27(mut s: St, fr: i32) -> St {
    s = dawn_sun_base(s);
    s.fade = 0.0; // Hard cut at f1812 — zero fade to black!

    if fr < 1620 {
        // Eyes ignite amber, places unlit lantern on dry stone.
        s.dada_amber = fss(1572, 1590, fr);
        let put_k = fss(1588, 1614, fr);
        let mut p = stand_base(Who::Dada, -3.15, 0.45, v(-0.90, 0.0, 0.42).norm());
        let right = p.side;
        let fwd = UP.cross(right).norm();
        let lo = mixv(
            p.pelvis - right * 0.28 + fwd * 0.10 - UP * 0.06,
            v(p.pelvis.0, 0.02, p.pelvis.2) - right * 0.28 + fwd * 0.18,
            put_k,
        );
        p.hands[1].pos = lo + UP * 0.28;
        p.hands[1].f = (-UP + fwd * 0.12).norm();
        p.hands[1].n = right;
        p.epole = [
            (right * 0.92 - UP * 0.35 - fwd * 0.25).norm(),
            (-right * 0.92 - UP * 0.35 - fwd * 0.25).norm(),
        ];
        p.open = 0.88;
        p.brow = 0.58;
        breathe(&mut p, fr, 0.2);
        dada(&mut s, &p);
        s.lantern = Some(lo);
        s.lit = 0.0;
        let kick = (-((fr - 1572) as f32) * 0.26).exp();
        cam(&mut s, v(-3.76, 1.56, 1.04), p.head + v(0.0, -0.02, 0.0), 32.0 - 3.0 * kick);
        actor_lights(&mut s, p.head, p.hf, -1.0, SUN_5400K * 0.50, SKY_FILL * 0.22, DAWN_5200K * 0.30, 0.0004);
        shake(&mut s, 0.16 * kick + 0.006, 329.);
    } else if fr < 1668 {
        // Crouching in 5400 K sunlight, right chalk-white thumb writes ನಿಲ್ಲು / RUK on dry stone.
        s.dada_amber = 0.90;
        s.fig = false;
        s.fw_c = v(-3.15, 0.0, 0.25);
        s.fword = flin(1620, 1666, fr);
        s.flbl = fss(1640, 1664, fr);
        s.lantern = Some(v(-2.96, 0.02, 0.24));
        s.lit = 0.0;

        let mut p = stand_base(Who::Dada, -2.92, 0.45, v(-0.94, 0.0, -0.34).norm());
        p.pelvis.1 -= 0.42;
        p.chest.1 -= 0.48;
        p.neck.1 -= 0.50;
        p.head.1 -= 0.50;
        let draw_z = mix(0.38, 0.12, s.fword);
        p.hands[0].pos = v(-3.15, 0.04, draw_z);
        p.hf = v(-0.78, -0.45, -0.42).norm();
        p.gaze = p.hf;
        breathe(&mut p, fr, 0.3);
        dada(&mut s, &p);
        chalk_dust(&mut s, v(-3.15, 0.02, draw_z), 1620.0 / 24.0, 48, 0.24, 330);

        cam(&mut s, v(-3.88, 0.92, 0.86), v(-3.15, 0.14, 0.25), 40.0);
        pt(&mut s, v(-3.65, 1.35, 0.92), SUN_5400K * 1.45, 12., 0.0005);
        pt(&mut s, v(-2.85, 1.15, -0.35), SKY_FILL * 0.65, 12., 0.0);
        shake(&mut s, 0.008, 330.);
    } else if fr < 1716 {
        // Puddle freezes mid-ring at f1668; Dada stands up and lifts unlit lantern in left hand.
        s.ep3_village.puddle_freeze = fss(1668, 1690, fr);
        s.dada_amber = 0.82;
        s.fig = false;
        s.fw_c = v(-3.15, 0.0, 0.25);
        s.fword = 1.0;
        s.flbl = 1.0;
        let stand_k = fss(1674, 1710, fr);
        let mut p = stand_base(Who::Dada, -3.12, 0.45, v(-1.0, 0.0, 0.0).norm());
        let drop_y = 0.40 * (1.0 - stand_k);
        p.pelvis.1 -= drop_y;
        p.chest.1 -= drop_y * 1.1;
        p.neck.1 -= drop_y * 1.15;
        p.head.1 -= drop_y * 1.15;
        let right = p.side;
        let fwd = UP.cross(right).norm();
        let lo_dn = v(p.pelvis.0, 0.02, p.pelvis.2) - right * 0.28 + fwd * 0.18;
        let lo_up = p.pelvis - right * 0.28 + fwd * 0.10 - UP * 0.22;
        let lo = mixv(lo_dn, lo_up, stand_k);
        p.hands[1].pos = lo + UP * 0.28;
        p.hands[1].f = (-UP + fwd * 0.12).norm();
        p.hands[1].n = right;
        p.epole = [
            (right * 0.92 - UP * 0.35 - fwd * 0.25).norm(),
            (-right * 0.92 - UP * 0.35 - fwd * 0.25).norm(),
        ];
        breathe(&mut p, fr, 0.5);
        dada(&mut s, &p);
        s.lantern = Some(lo);
        s.lit = 0.0;

        cam(&mut s, mixv(v(-4.28, 1.16, 0.84), v(-4.65, 1.44, 0.52), stand_k), v(-3.15, 0.86, 0.25), 42.0);
        pt(&mut s, v(-4.8, 2.2, 1.6), SUN_5400K * 2.2, 10., 0.0005);
        pt(&mut s, v(-2.4, 2.4, -1.2), SKY_FILL * 1.2, 12., 0.0);
        shake(&mut s, 0.004, 331.);
    } else if fr < 1764 {
        // Camera retreats down sunlit wet lane as Dada walks away into 5400 K dawn mist.
        s.ep3_village.puddle_freeze = 1.0;
        s.dada_amber = 0.60;
        let walk = flin(1716, 1763, fr);
        let dx = mix(-4.2, -7.8, walk);
        let ph = walk * std::f32::consts::TAU * 2.0;
        let mut p = stand_base(Who::Dada, dx, 0.0, v(-1.0, 0.0, 0.0));
        p.feet = [
            v(dx - 0.14 * ph.sin(), 0.06 + 0.03 * ph.cos().max(0.), 0.10),
            v(dx + 0.14 * ph.sin(), 0.06 + 0.03 * (-ph.cos()).max(0.), -0.10),
        ];
        let right = p.side;
        let fwd = UP.cross(right).norm();
        let lo = p.pelvis - right * 0.27 + fwd * 0.06 - UP * 0.34; // y ≈ 0.56 on LEFT (+Z)
        p.hands[1].pos = lo + UP * 0.31; // y ≈ 0.87 hanging naturally at LEFT side
        p.hands[1].f = (-UP + fwd * 0.10).norm();
        p.hands[1].n = right;
        p.epole[1] = (-right * 0.92 - UP * 0.38 - fwd * 0.22).norm();
        p.hands[0].pos = p.pelvis + right * 0.27 + fwd * 0.05 - UP * 0.04; // y ≈ 0.86 hanging naturally at RIGHT (-Z)
        p.hands[0].f = (-UP + fwd * 0.12).norm();
        p.hands[0].n = -right;
        p.epole[0] = (right * 0.92 - UP * 0.38 - fwd * 0.22).norm();
        dada(&mut s, &p);
        s.lantern = Some(lo);
        s.lit = 0.0;
        s.amb = v(0.065, 0.072, 0.085);

        cam(&mut s, mixv(v(-2.85, 1.48, 0.35), v(-3.25, 1.60, 0.28), walk), v(dx, 1.16, 0.0), 46.0);
        pt(&mut s, v(-18.0, 5.2, 0.0), v(0.95, 0.72, 0.50) * 24.0, 4.0, 0.0005);
        pt(&mut s, v(-12.0, 2.6, 0.0), v(0.95, 0.72, 0.48) * 6.0, 6.0, 0.0);
        pt(&mut s, v(-4.0, 3.2, -1.8), SKY_FILL * 3.0, 8.0, 0.0);
        shake(&mut s, 0.003, 332.);
    } else {
        // 1764..1812: Atmospheric silhouette hold + sunlit frozen lane, clean upper sky for NAALE BAA III title.
        s.ep3_village.puddle_freeze = 1.0;
        s.dada_amber = 0.45;
        let u = flin(1764, 1811, fr);
        let dx = mix(-7.8, -9.2, u);
        let mut p = stand_base(Who::Dada, dx, 0.0, v(-1.0, 0.0, 0.0));
        let right = p.side;
        let fwd = UP.cross(right).norm();
        let lo = p.pelvis - right * 0.27 + fwd * 0.06 - UP * 0.34; // y ≈ 0.56 on LEFT (+Z)
        p.hands[1].pos = lo + UP * 0.31; // y ≈ 0.87 hanging naturally at LEFT side
        p.hands[1].f = (-UP + fwd * 0.10).norm();
        p.hands[1].n = right;
        p.epole[1] = (-right * 0.92 - UP * 0.38 - fwd * 0.22).norm();
        p.hands[0].pos = p.pelvis + right * 0.27 + fwd * 0.05 - UP * 0.04; // y ≈ 0.86 hanging naturally at RIGHT (-Z)
        p.hands[0].f = (-UP + fwd * 0.12).norm();
        p.hands[0].n = -right;
        p.epole[0] = (right * 0.92 - UP * 0.38 - fwd * 0.22).norm();
        dada(&mut s, &p);
        s.lantern = Some(lo);
        s.lit = 0.0;
        s.amb = v(0.065, 0.072, 0.085);

        // Target slightly upward so Dada silhouette anchors lower-middle with clean misty upper sky (y=500 title safe).
        cam(&mut s, v(-3.25, 1.60, 0.28), v(-11.5, 1.95, 0.0), 46.0);
        pt(&mut s, v(-20.0, 5.5, 0.0), v(0.95, 0.72, 0.50) * 24.0, 4.0, 0.0005);
        pt(&mut s, v(-12.0, 2.6, 0.0), v(0.95, 0.72, 0.48) * 6.0, 6.0, 0.0);
        pt(&mut s, v(-4.2, 3.4, -1.8), SKY_FILL * 3.2, 8.0, 0.0);
    }
    s
}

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
