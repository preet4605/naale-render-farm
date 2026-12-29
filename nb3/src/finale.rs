// Re-staged Naale Baa Part 3 finale: frames 984..1812 (B16 through B27).
// Textually included by shots.rs at module scope via `include!("finale.rs");`.
// Keeps exact shot signatures and dawn_sun_base helper; uses poses::dada_stride,
// poses::lantern_grip, and crate::ep3_baraati::march_lane per Step 138 contract.

const SILL_LANTERN_POS: V = v(-2.42, 0.98, 1.48);
const DRY_EDGE_X: f32 = -4.10;
const WATER_FLOOR_Y: f32 = -0.16;
const DADA_EXT_START: V = v(-3.10, 0.0, 0.30);

/// Compute physical speaker phone `(origin, normal, up)` anchored to Dada's right hand.
fn hand_phone_pose(hand_pos: V, face_cam: V, upright: V) -> (V, V, V) {
    let pn = face_cam.norm();
    let u0 = upright - pn * upright.dot(pn);
    let pu = if u0.len() > 1e-4 { u0.norm() } else { UP };
    (hand_pos + pn * 0.028 + pu * 0.072, pn, pu)
}

fn hold_phone_back(hand: &mut Hand, phone_o: V, pn: V, pu: V) {
    hand.pos = phone_o - pn * 0.028 - pu * 0.072;
    hand.f = (pu * 0.96 - pn * 0.28).norm();
    hand.n = pn;
    hand.curl = [0.14, 0.12, 0.12, 0.12, 0.12];
}

include!("procession.rs");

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
fn dawn_sun_base(mut s: St, fr: i32) -> St {
    s.inside = false;
    s.rain = 0.0;
    s.strip = true;
    s.ep3_village.enabled = true;
    s.ep3_village.ruk_slab = true;
    s.ep3_village.ignite_wave = 0.0;
    s.ep3_village.snuff_wave = 1.0;
    s.ep3_village.dawn = 1.0;
    s.amb = v(0.032, 0.042, 0.056);
    s.exposure = 0.98;
    crate::ep3_baraati::follow_lane_dawn(&mut s, fr, 1668);
    s
}

// =========================================================================
// Shared Late-Performance Pose & Camera Helpers (B20–B27)
// =========================================================================
const LANE_FLOOR_Y: f32 = -0.16;
const LANE_SLAB_Y: f32 = -0.12;
const B27_SLAB_POS: V = v(-9.68, LANE_SLAB_Y, 0.0);
const B27_LANTERN_STONE: V = v(-9.44, LANE_SLAB_Y, 0.56);
const B27_RUK_POS: V = v(-9.74, LANE_SLAB_Y, -0.47);
const DADA_ARM_REACH_MAX: f32 = 0.545;

#[inline]
fn dawn_dada_x(fr: i32) -> f32 {
    if fr < 1572 {
        mix(-7.10, -9.20, flin(1368, 1572, fr))
    } else if fr < 1596 {
        mix(-9.20, -9.68, fss(1572, 1596, fr))
    } else if fr < 1716 {
        -9.68
    } else {
        -9.68 - ((fr - 1716) as f32 / 13.0) * 0.50
    }
}

#[inline]
fn dawn_ground_y(x: f32) -> f32 {
    mix(
        LANE_FLOOR_Y,
        LANE_SLAB_Y,
        ss(-8.55, -8.80, x) * ss(-10.80, -10.50, x),
    )
}

#[inline]
fn dada_shoulder(p: &Pose, idx: usize) -> V {
    let sign = if idx == 0 { 1.0 } else { -1.0 };
    let up = (p.chest - p.pelvis).norm();
    p.chest + p.side.norm() * (0.175 * sign) + up * 0.064
}

fn blend_hand(a: Hand, b: Hand, k: f32) -> Hand {
    let mut result = a;
    result.pos = mixv(a.pos, b.pos, k);
    result.f = mixv(a.f, b.f, k).norm();
    result.n = mixv(a.n, b.n, k).norm();
    for i in 0..5 {
        result.curl[i] = mix(a.curl[i], b.curl[i], k);
    }
    result.thumb = mix(a.thumb, b.thumb, k);
    result.spread = mix(a.spread, b.spread, k);
    result
}

/// Continuous dawn walk along `-X` with unlit lantern carried in the left hand.
fn dawn_walk_pose(fr: i32) -> (Pose, V) {
    let x = dawn_dada_x(fr);
    let y = dawn_ground_y(x);
    let steps = (-7.10 - x) / 0.50;
    let mut p = dada_stride(v(-7.10, y, 0.0), v(-1.0, 0.0, 0.0), steps, 0.50);
    let right = p.side;
    let fwd = UP.cross(right).norm();
    let sway = (steps * std::f32::consts::PI).sin() * 0.065;
    let bob = (steps * std::f32::consts::PI).sin().powi(2) * 0.018;
    let lo = p.pelvis - right * 0.27 + fwd * (0.06 + sway) - UP * (0.34 - bob);
    lantern_grip(&mut p, lo);
    (p, lo)
}

// Keep the palm hooked from +Z throughout the crouch/placement.
fn carry_grip(p: &mut Pose, lo: V) {
    lantern_grip(p, lo);
    p.hands[1].f = v(0., 0., 1.);
    p.hands[1].pos = lo + v(0., 0.328, -0.074);
}

fn b27_stand_pose() -> Pose {
    dada_stride(B27_SLAB_POS, v(-1.0, 0.0, 0.0), 0.0, 0.50)
}

/// Grounded crouch on the dry stone slab used across B27 placement (1588..1620),
/// ನಿಲ್ಲು/RUK writing (1620..1668), and rise (1668..1716). Feet stay planted at
/// `b27_stand_pose()` locations so there is zero slide into the f1716 walk away.
fn b27_crouch_pose(crouch_k: f32, z_off: f32) -> Pose {
    let k = sat(crouch_k);
    let base = b27_stand_pose();
    if k <= 1e-4 {
        return base;
    }
    let crouch_pelvis = B27_SLAB_POS + v(0.48, 0.30, 0.03 + z_off * 0.5);
    let crouch_chest = B27_SLAB_POS + v(0.20, 0.42, -0.05 + z_off);
    let crouch_neck = crouch_chest + v(-0.14, 0.10, -0.02);
    let crouch_head = crouch_neck + v(-0.10, 0.11, -0.02);
    let crouch_fwd = v(-0.98, 0.0, -0.20).norm();
    let crouch_side = side(crouch_fwd);
    let crouch_hf = v(-0.78, -0.44, -0.42).norm();

    let mut p = base.clone();
    p.pelvis = mixv(base.pelvis, crouch_pelvis, k);
    p.chest = mixv(base.chest, crouch_chest, k);
    p.neck = mixv(base.neck, crouch_neck, k);
    p.head = mixv(base.head, crouch_head, k);
    p.side = mixv(base.side, crouch_side, k).norm();
    p.hside = mixv(base.hside, crouch_side, k).norm();
    p.hf = mixv(base.hf, crouch_hf, k).norm();
    p.gaze = p.hf;
    p.feet = base.feet;
    p.kpole = [
        mixv(base.kpole[0], v(-0.92, 0.32, -0.18), k).norm(),
        mixv(base.kpole[1], v(-0.92, 0.32, 0.22), k).norm(),
    ];
    p
}

fn b27_chalk_hand(tip: V) -> Hand {
    let mut hd = h(
        v(0., 0., 0.),
        v(-0.84, -0.38, -0.38).norm(),
        v(0.05, -0.92, 0.38).norm(),
        [0.12, 1.2, 1.35, 1.4, 1.4],
        0.02,
        0.95,
    );
    let td = St::thumb_tip(&hd, 1., true);
    hd.pos = tip - td;
    hd
}

fn chalk_tip(fword: f32) -> V {
    v(B27_RUK_POS.0, LANE_SLAB_Y + 0.015, B27_RUK_POS.2 + 0.60 * (0.5 - fword))
}

fn release_lantern(p: &mut Pose, lo: V, release: f32) {
    let right = p.side;
    let fwd = UP.cross(right).norm();
    let rest = h(
        p.pelvis - right * 0.22 + fwd * 0.18 + UP * 0.04,
        (-UP + fwd * 0.35).norm(), right, REST, 0.06, 0.6,
    );
    carry_grip(p, lo);
    p.hands[1] = blend_hand(p.hands[1], rest, release);
    let arc = 4. * release * (1. - release);
    p.hands[1].pos += UP * (0.03 * arc);
    p.hands[1].n = (p.hands[1].n - fwd * arc).norm();
    p.epole[1] = mixv(p.epole[1], -right * 0.45 - UP * 0.65 - fwd * 0.45, release).norm();
}

fn b27_pose(fr: i32) -> (Pose, V, Option<V>) {
    if fr < 1588 {
        let (mut p, lo) = dawn_walk_pose(fr);
        p.open = 0.88;
        p.brow = 0.58;
        (p, lo, None)
    } else if fr < 1668 {
        let put_k = fss(1588, 1616, fr);
        let fword = flin(1620, 1666, fr);
        let z_off = mix(0.10, -0.20, fword) * put_k;
        let mut p = b27_crouch_pose(put_k, z_off);
        let right = p.side;
        let fwd = UP.cross(right).norm();
        let lo_carry = p.pelvis - right * 0.27 + fwd * 0.06 - UP * 0.34;
        let lo = mixv(lo_carry, B27_LANTERN_STONE, put_k);
        release_lantern(&mut p, lo, fss(1616, 1624, fr));

        let tip = chalk_tip(fword);
        let reach = fss(1603, 1620, fr);
        let mut rest = h(p.chest, -UP, -right, REST, 0.05, 0.7);
        rest.pos = p.chest + right * 0.22 + fwd * 0.08 - UP * 0.30;
        rest.f = (-UP + fwd * 0.25).norm();
        rest.n = -right;
        let mut writing = b27_chalk_hand(tip);
        let target_chest = B27_SLAB_POS + v(0.20, 0.42, 0.05);
        writing.pos += (p.chest - target_chest) * (1. - put_k);
        p.hands[0] = blend_hand(rest, writing, reach);
        p.epole[0] = mixv(-fwd - UP * 0.42 + right * 0.13,
            right * 0.72 - UP * 0.52 + fwd * 0.46, reach).norm();
        p.open = 0.88;
        p.brow = 0.58;
        breathe(&mut p, fr, mix(0.2, 0.3, reach));
        (p, lo, if fr >= 1620 { Some(tip) } else { None })
    } else if fr < 1716 {
        let regrip = fss(1668, 1676, fr);
        let stand_k = fss(1676, 1716, fr);
        let z_off = mix(-0.20, 0.0, regrip) * (1.0 - stand_k);
        let mut p = b27_crouch_pose(1.0 - stand_k, z_off);
        let base = b27_stand_pose();
        let right = p.side;
        let fwd = UP.cross(right).norm();
        let lo_carry = p.pelvis - right * 0.27 + fwd * 0.06 - UP * 0.34;
        let lo = mixv(B27_LANTERN_STONE, lo_carry, stand_k);

        release_lantern(&mut p, lo, 1. - regrip);
        let mut rest = base.hands[0];
        rest.pos += p.chest - base.chest;
        let pull = fss(1668, 1682, fr);
        p.hands[0] = blend_hand(b27_chalk_hand(chalk_tip(1.)), rest, pull);
        p.epole[0] = mixv((right * 0.72 - UP * 0.52 + fwd * 0.46).norm(), base.epole[0], pull).norm();
        breathe(&mut p, fr, 0.5);
        (p, lo, None)
    } else {
        let steps = (fr - 1716) as f32 / 13.0;
        let x = dawn_dada_x(fr);
        let y = dawn_ground_y(x);
        let mut p = dada_stride(v(B27_SLAB_POS.0, y, B27_SLAB_POS.2), v(-1.0, 0.0, 0.0), steps, 0.50);
        let right = p.side;
        let fwd = UP.cross(right).norm();
        let sway = (steps * std::f32::consts::PI).sin() * 0.065;
        let bob = (steps * std::f32::consts::PI).sin().powi(2) * 0.018;
        let lo = p.pelvis - right * 0.27 + fwd * (0.06 + sway) - UP * (0.34 - bob);
        lantern_grip(&mut p, lo);
        (p, lo, None)
    }
}

// =========================================================================
// Shot 19: B20 (1368..1410, 57.000-58.750 s) — "Hello? KAUN bol raha hai?" + Baraat Following
// =========================================================================
fn shot_b20(mut s: St, fr: i32) -> St {
    s = dawn_sun_base(s, fr);
    s.ep3_village.puddle_freeze = 0.0;
    let (mut p, lo) = dawn_walk_pose(fr);
    p.hf = v(-0.92, -0.04, 0.38).norm();
    p.gaze = p.hf;
    p.open = 0.88;
    p.brow = 0.22;
    p.mouth = wave_mouth("B20", s.t);

    dada(&mut s, &p);
    s.lantern = Some(lo);
    s.lit = 0.0;

    cam(
        &mut s,
        v(p.pelvis.0 - 2.30, 1.56, 1.05),
        p.head + v(0.85, -0.22, -0.18),
        44.0,
    );
    actor_lights(&mut s, p.head, p.hf, 1.0, SUN_5400K * 0.56, SKY_FILL * 0.28, DAWN_5200K * 0.34, 0.0004);
    pt(&mut s, v(p.pelvis.0 + 3.2, 2.8, 0.4), SUN_5400K * 2.4, 8.0, 0.0);
    shake(&mut s, 0.004, 325.);
    s
}

// =========================================================================
// Shot 20: B24 (1410..1452, 58.750-60.500 s) — Incoming UNKNOWN Call Rings & Dada Picks Up
// =========================================================================
fn shot_b24(mut s: St, fr: i32) -> St {
    s = dawn_sun_base(s, fr);
    s.ep3_village.puddle_freeze = 0.0;
    let (mut p, lo) = dawn_walk_pose(fr);

    let right = p.side;
    let fwd = UP.cross(right).norm();
    let raise = fss(1410, 1444, fr);
    let tap = 1.0 - ss(0.0, 3.0, (fr as f32 - 1442.0).abs());
    let vib = if fr < 1442 { ((fr as f32) * 2.3).sin() * 0.004 } else { 0.0 };
    let low_p = p.chest + right * 0.14 + fwd * 0.18 - UP * 0.18;
    let speak_p = p.chest + right * 0.16 + fwd * 0.28 - UP * 0.10;
    let base_hand_pos = mixv(low_p, speak_p, raise) + right * vib - fwd * (0.016 * tap);
    p.hands[0].pos = base_hand_pos;
    p.hands[0].f = (fwd * 0.55 + UP * 0.65 - right * 0.15).norm();
    p.epole[0] = (right * 0.90 - UP * 0.38 - fwd * 0.25).norm();

    let glance_k = 1.0 - fss(1420, 1438, fr);
    p.hf = mixv(v(-0.92, -0.04, 0.38), v(-0.78, -0.38, 0.48), glance_k).norm();
    p.gaze = p.hf;
    p.open = 0.88 * auto_blink(fr, 70., 15.);
    p.brow = mix(0.24, 0.42, fss(1434, 1450, fr));

    s.ep3_props.active = true;
    s.ep3_props.call_morph = 1.0;
    s.ep3_props.call_ring = if fr < 1442 { 1.0 } else { 0.0 };

    if fr < 1422 {
        let cam_pos = v(p.pelvis.0 - 2.30, 1.50, 1.08);
        let (phone_o, pn, pu) = hand_phone_pose(base_hand_pos, cam_pos - base_hand_pos, UP);
        hold_phone_back(&mut p.hands[0], phone_o, pn, pu);
        s.ep3_props.call_screen = Some((phone_o, pn, pu));
        cam(&mut s, cam_pos, p.head + v(0.75, -0.24, -0.14), 44.0);
    } else if fr < 1434 {
        // Close-up insert on ringing UNKNOWN call with advancing 16-baraati crowd behind.
        let phone_n = v(-0.88, 0.10, 0.46).norm();
        let (phone_o, pn, pu) = hand_phone_pose(base_hand_pos, phone_n, UP);
        hold_phone_back(&mut p.hands[0], phone_o, pn, pu);
        s.ep3_props.call_screen = Some((phone_o, pn, pu));
        cam(&mut s, phone_o + pn * 0.44 + UP * 0.02, phone_o, 40.0);
    } else {
        let cam_pos = v(p.pelvis.0 - 2.30, 1.48, 1.08);
        let (phone_o, pn, pu) = hand_phone_pose(base_hand_pos, cam_pos - base_hand_pos, UP);
        hold_phone_back(&mut p.hands[0], phone_o, pn, pu);
        s.ep3_props.call_screen = Some((phone_o, pn, pu));
        cam(&mut s, cam_pos, p.head + v(0.75, -0.24, -0.14), 44.0);
    }

    dada(&mut s, &p);
    s.lantern = Some(lo);
    s.lit = 0.0;

    actor_lights(&mut s, p.head, p.hf, 1.0, SUN_5400K * 0.54, SKY_FILL * 0.28, DAWN_5200K * 0.34, 0.0004);
    pt(&mut s, v(p.pelvis.0 + 3.2, 2.8, 0.4), SUN_5400K * 2.4, 8.0, 0.0);
    shake(&mut s, 0.005, 326.);
    s
}

// =========================================================================
// Shot 21: B25 (1452..1512, 60.500-63.000 s) — "Renn aur Pip haath milaane wale hain."
// =========================================================================
fn shot_b25(mut s: St, fr: i32) -> St {
    s = dawn_sun_base(s, fr);
    s.ep3_village.puddle_freeze = 0.0;
    let (mut p, lo) = dawn_walk_pose(fr);

    let right = p.side;
    let fwd = UP.cross(right).norm();
    p.hands[0].pos = p.chest + right * 0.16 + fwd * 0.28 - UP * 0.10;
    p.hands[0].f = (fwd * 0.55 + UP * 0.65 - right * 0.15).norm();
    let cam_pos = v(p.pelvis.0 - 2.30, 1.48, 1.08);
    let (phone_o, pn, pu) = hand_phone_pose(p.hands[0].pos, cam_pos - p.hands[0].pos, UP);
    hold_phone_back(&mut p.hands[0], phone_o, pn, pu);
    p.epole[0] = (right * 0.90 - UP * 0.40 - fwd * 0.25).norm();
    p.hf = v(-0.92, -0.02, 0.38).norm();
    p.gaze = p.hf;
    p.open = 0.96;
    p.brow = 0.48;

    dada(&mut s, &p);
    s.lantern = Some(lo);
    s.lit = 0.0;

    s.ep3_props.active = true;
    s.ep3_props.call_morph = 1.0;
    s.ep3_props.call_ring = 0.0;
    s.ep3_props.call_screen = Some((phone_o, pn, pu));

    cam(&mut s, cam_pos, p.head + v(0.75, -0.24, -0.14), 44.0);
    actor_lights(&mut s, p.head, p.hf, 1.0, SUN_5400K * 0.54, SKY_FILL * 0.28, DAWN_5200K * 0.34, 0.0004);
    pt(&mut s, v(p.pelvis.0 + 3.2, 2.8, 0.4), SUN_5400K * 2.4, 8.0, 0.0);
    shake(&mut s, 0.005, 327.);
    s
}

// =========================================================================
// Shot 22: B26 (1512..1572, 63.000-65.500 s) — "Don't let them dap." & Pocket Phone
// =========================================================================
fn shot_b26(mut s: St, fr: i32) -> St {
    s = dawn_sun_base(s, fr);
    s.ep3_village.puddle_freeze = 0.0;
    let (mut p, lo) = dawn_walk_pose(fr);

    let calm_u = fss(1512, 1550, fr);
    p.hf = v(-0.92, -0.02, 0.38).norm();
    p.gaze = p.hf;
    p.open = mix(0.92, 0.80, calm_u);
    p.brow = mix(0.45, 0.24, calm_u);
    p.mouth = wave_mouth("B26", s.t);

    let right = p.side;
    let fwd = UP.cross(right).norm();
    let pocket_k = fss(1552, 1570, fr);
    let speak_p = p.chest + right * 0.16 + fwd * 0.28 - UP * 0.10;
    let pocket_p = p.chest + right * 0.14 + fwd * 0.13 - UP * 0.15;
    p.hands[0].pos = mixv(speak_p, pocket_p, pocket_k);
    p.hands[0].f = (fwd * 0.55 + UP * 0.65 - right * 0.15).norm();
    p.hands[0].n = right;
    p.epole[0] = (right * 0.90 - UP * 0.40 - fwd * 0.25).norm();

    let cam_pos = v(p.pelvis.0 - 2.30, 1.48, 1.08);
    let (phone_o, pn, pu) = hand_phone_pose(p.hands[0].pos, cam_pos - p.hands[0].pos, UP);
    if pocket_k < 0.92 {
        hold_phone_back(&mut p.hands[0], phone_o, pn, pu);
    }

    dada(&mut s, &p);
    s.lantern = Some(lo);
    s.lit = 0.0;

    if pocket_k < 0.92 {
        s.ep3_props.active = true;
        s.ep3_props.call_morph = 1.0;
        s.ep3_props.call_ring = 0.0;
        s.ep3_props.call_screen = Some((phone_o, pn, pu));
    }

    cam(&mut s, cam_pos, p.head + v(0.75, -0.24, -0.14), 44.0);
    actor_lights(&mut s, p.head, p.hf, 1.0, SUN_5400K * 0.54, SKY_FILL * 0.28, DAWN_5200K * 0.34, 0.0004);
    pt(&mut s, v(p.pelvis.0 + 3.2, 2.8, 0.4), SUN_5400K * 2.4, 8.0, 0.0);
    shake(&mut s, 0.004, 328.);
    s
}

// =========================================================================
// Shot 23: B27 (1572..1812, 65.500-75.500 s) — ನಿಲ್ಲು/RUK, Baraat Freeze & Crane Up
// =========================================================================
fn shot_b27(mut s: St, fr: i32) -> St {
    s = dawn_sun_base(s, fr);
    s.fade = 0.0; // Hard cut at f1812 — zero fade to black!
    let (p, lo, tip_opt) = b27_pose(fr);

    if fr < 1620 {
        // Amber eye ignite + step onto dry slab + crouch placing lantern while baraat advances behind.
        s.ep3_village.puddle_freeze = 0.0;
        s.dada_amber = mix(0.72, 1.0, fss(1572, 1590, fr));
        let put_k = fss(1588, 1616, fr);
        dada(&mut s, &p);
        s.lantern = Some(lo);
        s.lit = 0.0;

        let kick = (-((fr - 1572) as f32) * 0.26).exp();
        cam(
            &mut s,
            mixv(p.head + v(-0.92, -0.06, 0.68), v(-10.46, 1.12, 1.38), put_k),
            mixv(p.head + v(0.25, -0.04, 0.0), v(-9.10, 0.34, 0.24), put_k * 0.85),
            mix(38.0, 44.0, put_k) - 3.0 * kick,
        );
        actor_lights(&mut s, p.head, p.hf, 1.0, SUN_5400K * 0.54, SKY_FILL * 0.28, DAWN_5200K * 0.34, 0.0004);
        pt(&mut s, v(-6.8, 2.8, 0.4), SUN_5400K * 2.4, 8.0, 0.0);
        shake(&mut s, 0.018 * kick + 0.004, 329.);
    } else if fr < 1668 {
        // Overhead oblique on open side (-Z/-X): full ನಿಲ್ಲು & RUK on dry stone slab.
        s.ep3_village.puddle_freeze = 0.0;
        s.dada_amber = 0.90;
        s.fig = false;
        s.fw_c = B27_RUK_POS;
        s.fword = flin(1620, 1666, fr);
        s.flbl = fss(1642, 1666, fr);
        s.lantern = Some(B27_LANTERN_STONE);
        s.lit = 0.0;
        dada(&mut s, &p);
        if let Some(tip) = tip_opt {
            chalk_dust(&mut s, tip, 1620.0 / 24.0, 48, 0.24, 330);
        }

        cam(&mut s, v(-9.34, 1.36, -1.17), v(-9.72, -0.10, -0.43), 48.0);
        pt(&mut s, v(-10.03, 1.23, -0.25), SUN_5400K * 1.45, 12., 0.0005);
        pt(&mut s, v(-8.93, 1.06, 0.85), SKY_FILL * 0.65, 12., 0.0);
        shake(&mut s, 0.008, 330.);
    } else if fr < 1716 {
        // Hard freeze at f1668: puddle ripples + all 16 baraatis freeze mid-stride as Dada rises.
        s.ep3_village.puddle_freeze = 1.0;
        s.dada_amber = 0.82;
        s.fig = false;
        s.fw_c = B27_RUK_POS;
        s.fword = 1.0;
        s.flbl = 1.0;
        let stand_k = fss(1676, 1716, fr);
        dada(&mut s, &p);
        s.lantern = Some(lo);
        s.lit = 0.0;

        cam(
            &mut s,
            mixv(v(-9.34, 1.36, -1.17), v(-11.80, 2.25, 0.95), stand_k),
            mixv(v(-9.72, -0.10, -0.43), v(-8.40, 0.65, 0.0), stand_k),
            mix(48.0, 52.0, stand_k),
        );
        pt(&mut s, v(-11.0, 2.2, 1.5), SUN_5400K * 2.2, 10., 0.0005);
        pt(&mut s, v(-7.6, 2.6, -1.2), SKY_FILL * 1.4, 12., 0.0);
        shake(&mut s, 0.004, 331.);
    } else {
        // f1716..1812: Dada walks away down -X while camera cranes smoothly up above frozen baraat.
        s.ep3_village.puddle_freeze = 1.0;
        s.dada_amber = mix(0.65, 0.45, flin(1716, 1811, fr));
        s.fig = false;
        s.fw_c = B27_RUK_POS;
        s.fword = 1.0;
        s.flbl = 1.0;
        dada(&mut s, &p);
        s.lantern = Some(lo);
        s.lit = 0.0;
        s.amb = v(0.065, 0.072, 0.085);

        let crane_u = fss(1716, 1811, fr);
        cam(
            &mut s,
            mixv(v(-6.20, 1.72, 0.30), v(-4.60, 6.20, 0.32), crane_u),
            mixv(v(-10.40, 0.85, 0.0), v(-9.60, 0.80, 0.0), crane_u),
            mix(48.0, 54.0, crane_u),
        );
        pt(&mut s, v(-20.0, 5.5, 0.0), v(0.98, 0.76, 0.50) * 24.0, 4.0, 0.0005);
        pt(&mut s, v(-11.0, 3.2, 0.0), v(0.98, 0.76, 0.48) * 6.5, 6.0, 0.0);
        pt(&mut s, v(-5.2, 3.8, -1.6), SKY_FILL * 3.2, 8.0, 0.0);
    }
    s
}

#[cfg(test)]
mod finale_tests {
    use super::*;

    fn assert_both_wrists_in_reach(p: &Pose, fr: i32) {
        let tol = DADA_ARM_REACH_MAX + 0.005;
        for idx in 0..2 {
            let sho = dada_shoulder(p, idx);
            let d = (p.hands[idx].pos - sho).len();
            assert!(
                d <= tol,
                "frame {fr} hand[{idx}] reach {d:.4} m exceeds {tol:.4} m"
            );
        }
    }

    fn project_ndc(st: &St, pt_w: V) -> (f32, f32, f32) {
        let f = (st.tgt - st.cam).norm();
        let r0 = f.cross(UP).norm();
        let u0 = r0.cross(f);
        let (sn, cs) = st.roll.to_radians().sin_cos();
        let r = r0 * cs + u0 * sn;
        let u = u0 * cs - r0 * sn;
        let th = (st.fov.to_radians() * 0.5).tan();
        let asp = 9.0 / 16.0;
        let d = pt_w - st.cam;
        let z = d.dot(f);
        let nx = d.dot(r) / (z * th * asp);
        let ny = d.dot(u) / (z * th);
        (nx, ny, z)
    }

    #[test]
    fn b18_impact_two_frame_inversion() {
        assert!(!state(1115).invert);
        assert!(state(1116).invert);
        assert!(state(1117).invert);
        assert!(!state(1118).invert);
    }

    #[test]
    fn b18_wipe_outside_no_tabletop_return() {
        for fr in [1176, 1196, 1217] {
            let st = state(fr);
            assert!(!st.inside, "frame {fr} must stay outside");
            assert!(st.ep3_props.card.is_some());
            assert!(st.ep3_props.pocket_photo.is_some());
        }
        assert!(state(1217).ep3_props.card_wipe > 0.99);
        assert!(state(1217).ep3_props.pocket_fade > 0.99);
        assert!(state(1217).ep3_props.thread_snap > 0.99);
    }

    #[test]
    fn b20_b24_b25_b26_have_active_baraat() {
        for fr in [1380, 1428, 1480, 1540] {
            let st = state(fr);
            assert!(!st.inside, "frame {fr} must be outside");
            assert!(st.ep3_baraati.active, "frame {fr} must have active baraat");
            assert_eq!(st.ep3_baraati.list.len(), 16, "frame {fr} must have 16 baraatis");
            let dada_x = dawn_dada_x(fr);
            for (i, b) in st.ep3_baraati.list.iter().enumerate() {
                assert!(
                    b.pos.0 > dada_x,
                    "frame {fr} baraati[{i}] x={:.3} must trail behind Dada x={:.3}",
                    b.pos.0,
                    dada_x
                );
            }
        }
    }

    #[test]
    fn b24_incoming_call_rings_then_picks() {
        let s1428 = state(1428);
        assert!(s1428.ep3_props.call_screen.is_some(), "f1428 must show ringing call_screen");
        assert!(s1428.ep3_props.call_ring > 0.5, "f1428 call_ring must pulse > 0.5");
        assert_eq!(s1428.ep3_props.call_morph, 1.0);

        let s1448 = state(1448);
        assert!(s1448.ep3_props.call_screen.is_some(), "f1448 must show answered call_screen");
        assert_eq!(s1448.ep3_props.call_ring, 0.0, "f1448 call_ring must stop after pickup");

        assert!(state(1480).ep3_props.call_screen.is_some(), "f1480 must keep speaker phone visible");
        assert!(state(1520).ep3_props.call_screen.is_some(), "f1520 must show phone before pocket");
        assert!(state(1571).ep3_props.call_screen.is_none(), "f1571 must hide pocketed phone");
    }

    #[test]
    fn b27_baraat_freezes_at_1668_and_cranes_up() {
        let s1620 = state(1620);
        let s1667 = state(1667);
        let s1668 = state(1668);
        let s1716 = state(1716);
        let s1811 = state(1811);

        assert_eq!(s1667.ep3_village.puddle_freeze, 0.0);
        assert_eq!(s1668.ep3_village.puddle_freeze, 1.0);
        assert_eq!(s1811.ep3_village.puddle_freeze, 1.0);
        assert_eq!(s1811.fade, 0.0);

        assert_eq!(s1620.ep3_baraati.list.len(), 16);
        assert_eq!(s1667.ep3_baraati.list.len(), 16);
        assert_eq!(s1668.ep3_baraati.list.len(), 16);
        assert_eq!(s1716.ep3_baraati.list.len(), 16);
        assert_eq!(s1811.ep3_baraati.list.len(), 16);

        for i in 0..16 {
            assert!(
                s1667.ep3_baraati.list[i].pos.0 < s1620.ep3_baraati.list[i].pos.0,
                "baraati[{i}] must advance from f1620 to f1667"
            );
            let b68 = s1668.ep3_baraati.list[i];
            for (tag, bx) in [("f1716", s1716.ep3_baraati.list[i]), ("f1811", s1811.ep3_baraati.list[i])] {
                assert_eq!(bx.pos.0.to_bits(), b68.pos.0.to_bits(), "baraati[{i}] pos.x drifted at {tag}");
                assert_eq!(bx.pos.1.to_bits(), b68.pos.1.to_bits(), "baraati[{i}] pos.y drifted at {tag}");
                assert_eq!(bx.pos.2.to_bits(), b68.pos.2.to_bits(), "baraati[{i}] pos.z drifted at {tag}");
                assert_eq!(bx.yaw.to_bits(), b68.yaw.to_bits(), "baraati[{i}] yaw drifted at {tag}");
                assert_eq!(bx.lean.to_bits(), b68.lean.to_bits(), "baraati[{i}] lean drifted at {tag}");
            }
        }

        assert!(s1716.cam.1 < 2.0, "crane must start below 2.0 m, got {}", s1716.cam.1);
        assert!(s1811.cam.1 > 5.5, "crane must rise above 5.5 m, got {}", s1811.cam.1);
        let mut prev_y = s1716.cam.1;
        for fr in 1717..=1811 {
            let y = state(fr).cam.1;
            assert!(y >= prev_y - 1e-6, "crane y dipped at frame {fr}: {y} < {prev_y}");
            prev_y = y;
        }

        let (_, before, _) = b27_pose(1715);
        let (_, after, _) = b27_pose(1716);
        assert!((before - after).len() < 0.005, "lantern jumped at walk start");
        assert!(dawn_dada_x(1811) < -12.0, "Dada must walk past x=-12.0 by f1811");
    }

    #[test]
    fn b27_thumb_tracks_rendered_word_within_reach() {
        for fr in 1620..=1667 {
            let (p, _, tip) = b27_pose(fr);
            let st = state(fr);
            let contact = St::thumb_tip(&p.hands[0], 1., true);
            assert!((contact - tip.unwrap()).len() < 1e-5);
            let u = 0.5 - (contact.2 - st.fw_c.2) / 0.60;
            assert!((u - st.fword).abs() < 1e-5, "chalk drift at {fr}");
            assert_both_wrists_in_reach(&p, fr);
        }
    }

    #[test]
    fn b27_chalk_right_side_up_and_unoccluded() {
        let s1665 = state(1665);
        assert!(s1665.ep3_village.ruk_slab, "f1665 must enable dry stone slab");
        let f = (s1665.tgt - s1665.cam).norm();
        let r0 = f.cross(UP).norm();
        let u0 = r0.cross(f);
        let (sn, cs) = s1665.roll.to_radians().sin_cos();
        let right = r0 * cs + u0 * sn;
        let up = u0 * cs - r0 * sn;
        assert!(
            right.dot(v(0.0, 0.0, -1.0)) > 0.30,
            "chalk must read left-to-right along -Z, got {}",
            right.dot(v(0.0, 0.0, -1.0))
        );
        assert!(
            up.dot(v(-1.0, 0.0, 0.0)) > 0.30,
            "chalk must read right-side-up with RUK below, got {}",
            up.dot(v(-1.0, 0.0, 0.0))
        );

        for fr in [1616, 1620, 1640, 1665, 1668, 1674] {
            let (p, _, _) = b27_pose(fr);
            assert_both_wrists_in_reach(&p, fr);
        }

        let (p1665, _, _) = b27_pose(1665);
        let hs = p1665.hside.norm();
        let k0 = ik(p1665.pelvis + hs * 0.095, p1665.feet[0], 0.43, 0.42, p1665.kpole[0]);
        let k1 = ik(p1665.pelvis - hs * 0.095, p1665.feet[1], 0.43, 0.42, p1665.kpole[1]);
        let c = s1665.fw_c;
        let x_min = c.0 - 0.14;
        let x_max = c.0 + 0.25;
        let z_min = c.2 - 0.29;
        let z_max = c.2 + 0.29;
        for (label, pt) in [
            ("feet[0]", p1665.feet[0]),
            ("feet[1]", p1665.feet[1]),
            ("knee[0]", k0),
            ("knee[1]", k1),
        ] {
            let inside_xz = pt.0 >= x_min && pt.0 <= x_max && pt.2 >= z_min && pt.2 <= z_max;
            assert!(
                !(inside_xz && pt.1 < LANE_SLAB_Y + 0.28),
                "{label} at ({:.3}, {:.3}, {:.3}) occludes ನಿಲ್ಲು / RUK footprint",
                pt.0,
                pt.1,
                pt.2
            );
        }

        for (label, pt) in [
            ("center", c),
            ("left", v(c.0, LANE_SLAB_Y, c.2 + 0.29)),
            ("right", v(c.0, LANE_SLAB_Y, c.2 - 0.29)),
            ("top", v(c.0 - 0.14, LANE_SLAB_Y, c.2)),
            ("bottom", v(c.0 + 0.25, LANE_SLAB_Y, c.2)),
        ] {
            let (nx, ny, z) = project_ndc(&s1665, pt);
            assert!(z > 0.1, "{label} must be in front of camera (z={z})");
            assert!(nx.abs() <= 0.95 && ny.abs() <= 0.95, "{label} NDC ({nx}, {ny}) out of bounds");
        }
    }
}
