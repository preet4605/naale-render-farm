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
    (hand_pos + pn * 0.024 + pu * 0.032, pn, pu)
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
// Shared Late-Performance Pose & Camera Helpers (B20–B27)
// =========================================================================
const B20_STOP_POS: V = v(-2.90, 0.0, 1.20);
const B20_STOP_FWD: V = v(0.18, 0.0, 0.984);
const B27_START_POS: V = v(-3.80, 0.0, 0.25);
const B27_LANTERN_STONE: V = v(-3.56, 0.0, 0.56);
const B27_RUK_POS: V = v(-3.86, 0.0, -0.22);
const DADA_ARM_REACH_MAX: f32 = 0.545;

#[inline]
fn rot_y(q: V, yaw: f32) -> V {
    let (sn, cs) = yaw.sin_cos();
    v(q.0 * cs + q.2 * sn, q.1, -q.0 * sn + q.2 * cs)
}

#[inline]
fn dada_shoulder(p: &Pose, idx: usize) -> V {
    let sign = if idx == 0 { 1.0 } else { -1.0 };
    let up = (p.chest - p.pelvis).norm();
    p.chest + p.side.norm() * (0.175 * sign) + up * 0.064
}

fn b25_cam_for(head: V, u: f32) -> (V, V, f32) {
    let c = mixv(v(-3.60, 1.46, 2.38), v(-3.54, 1.46, 2.32), u);
    (c, head + v(0.0, -0.28, 0.0), 44.0)
}

fn b26_cam_for(head: V, u: f32) -> (V, V, f32) {
    let c = mixv(v(-3.54, 1.46, 2.32), v(-3.50, 1.45, 2.28), u);
    (c, head + v(0.0, -0.28, 0.0), 44.0)
}

fn swing_ankle(a: V, b: V, u: f32) -> V {
    mixv(a, b, ss(0., 1., u)) + UP * (0.24 * u * (1. - u))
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

fn b20_pose(fr: i32) -> Pose {
    let origin = v(-4.20, 0.0, 0.96);
    let delta = B20_STOP_POS - origin;
    let dist = delta.len();
    let walk_fwd = delta.norm();
    // Heel strikes at 1377, 1386 and 1394, with both ankles down on each handoff.
    let steps = 2. * flin(1368, 1386, fr) + flin(1386, 1394, fr);
    let walk_u = steps / 3.;
    let cur_x = origin.0 + walk_fwd.0 * dist * walk_u;
    let drop_y = WATER_FLOOR_Y * ss(DRY_EDGE_X + 0.05, DRY_EDGE_X - 0.35, cur_x);

    let mut p = dada_stride(origin + v(0.0, drop_y, 0.0), walk_fwd, steps, dist / 3.);
    ground_stride(&mut p);

    // Plausible 3/4 shoulder turn leading into the stop next to SILL_LANTERN_POS.
    let turn_u = fss(1378, 1396, fr);
    let head_u = fss(1374, 1392, fr);
    let walk_yaw = walk_fwd.0.atan2(walk_fwd.2);
    let stop_yaw = B20_STOP_FWD.0.atan2(B20_STOP_FWD.2);
    let body_yaw_delta = (stop_yaw - walk_yaw) * turn_u;

    if turn_u > 1e-4 {
        p.side = rot_y(p.side, body_yaw_delta).norm();
        p.hside = rot_y(p.hside, body_yaw_delta).norm();
        for i in 0..2 {
            p.hands[i].pos = p.chest + rot_y(p.hands[i].pos - p.chest, body_yaw_delta);
            p.hands[i].f = rot_y(p.hands[i].f, body_yaw_delta).norm();
            p.hands[i].n = rot_y(p.hands[i].n, body_yaw_delta).norm();
            p.epole[i] = rot_y(p.epole[i], body_yaw_delta).norm();
        }
    }

    // Shorten the third swing, then bring the trailing ankle in under the hip.
    let stop = stand_base(Who::Dada, B20_STOP_POS.0, B20_STOP_POS.2, B20_STOP_FWD.norm());
    let settle = fss(1386, 1405, fr);
    if steps >= 2. {
        let plant = dada_stride(origin, walk_fwd, 2., dist / 3.);
        p.feet[1] = swing_ankle(plant.feet[1], stop.feet[1], steps - 2.);
        p.feet[0] = swing_ankle(plant.feet[0], stop.feet[0], flin(1394, 1404, fr));
    }
    p.footf = mixv(walk_fwd, stop.footf, turn_u).norm();
    p.kpole = [p.footf; 2];
    p.side = mixv(p.side, stop.side, settle).norm();
    p.hside = mixv(p.hside, stop.hside, settle).norm();
    let shift = stop.pelvis - p.pelvis;
    let lift = shift * fss(1394, 1405, fr);
    p.pelvis += lift;
    p.chest = mixv(p.chest, stop.chest - shift, settle) + lift;
    p.neck = mixv(p.neck, stop.neck - shift, settle) + lift;
    p.head = mixv(p.head, stop.head - shift, settle) + lift;
    for i in 0..2 {
        let mut rest = stop.hands[i];
        rest.pos = rest.pos - shift;
        p.hands[i] = blend_hand(p.hands[i], rest, settle);
        p.hands[i].pos += lift;
        p.epole[i] = mixv(p.epole[i], stop.epole[i], settle);
    }
    if fr >= 1405 {
        p = stop;
    }

    let head_stop = v(-0.16, -0.04, 0.986).norm();
    p.hf = mixv(walk_fwd, head_stop, head_u).norm();
    p.gaze = p.hf;

    // Hurt blink around f1389, interrupted breath pause, tiny smile forming at end.
    let blink = 1.0 - ss(4.0, 1.0, (fr as f32 - 1389.0).abs());
    p.open = 0.78 * blink;
    p.brow = mix(0.18, -0.16, fss(1384, 1404, fr)) * (1. - fss(1404, 1409, fr));
    p.mouth = 0.14 * fss(1392, 1409, fr);
    if fr < 1386 || fr > 1396 {
        let breath_fr = fr + (5. * fss(1396, 1405, fr)).round() as i32;
        breathe(&mut p, breath_fr.min(1410), 0.4);
    }
    p
}

fn b24_pose(fr: i32) -> Option<(Pose, V, f32)> {
    if fr >= 1422 && fr < 1435 {
        return None;
    }
    let engage = fss(1435, 1440, fr);
    let lift = fss(1440, 1449, fr);
    let ans = fss(1438, 1446, fr);
    let tap = 1.0 - ss(0.0, 2.5, (fr as f32 - 1446.0).abs());

    let mut p = stand_base(Who::Dada, B20_STOP_POS.0, B20_STOP_POS.2, B20_STOP_FWD.norm());
    p.hf = v(-0.16, -0.04, 0.986).norm();
    p.gaze = p.hf;
    p.mouth = 0.14;
    p.open = 0.78 * auto_blink(fr, 70., 15.);
    let right = p.side;
    let fwd = UP.cross(right).norm();

    let rest_l = p.hands[1];
    let lo_carry = p.pelvis - right * 0.28 + fwd * 0.12 - UP * 0.30;
    let lo = mixv(SILL_LANTERN_POS, lo_carry, lift);

    if fr >= 1435 {
        lantern_grip(&mut p, lo);
        if engage < 0.999 {
            let grip_l = p.hands[1];
            p.hands[1].pos = mixv(rest_l.pos, grip_l.pos, engage);
            p.hands[1].f = mixv(rest_l.f, grip_l.f, engage).norm();
            p.hands[1].n = mixv(rest_l.n, grip_l.n, engage).norm();
            for j in 0..5 {
                p.hands[1].curl[j] = mix(rest_l.curl[j], grip_l.curl[j], engage);
            }
            p.hands[1].spread = mix(rest_l.spread, grip_l.spread, engage);
            p.hands[1].thumb = mix(rest_l.thumb, grip_l.thumb, engage);
        }
    }

    let pocket_p = p.chest + right * 0.14 + fwd * 0.13 - UP * 0.15;
    let speak_p = p.chest + right * 0.16 + fwd * 0.26 - UP * 0.12;
    let rest_r = p.hands[0].pos;
    if fr >= 1435 {
        let base_r = mixv(pocket_p, speak_p, ans);
        p.hands[0].pos = base_r - fwd * (0.018 * tap);
        p.hands[0].f = (fwd * 0.55 + UP * 0.65 - right * 0.15).norm();
        p.hands[0].n = right;
        p.epole[0] = (right * 0.90 - UP * 0.38 - fwd * 0.25).norm();
    } else {
        p.hands[0].pos = rest_r;
    }

    breathe(&mut p, fr, 0.4);
    Some((p, lo, ans))
}

fn b25_pose(fr: i32) -> (Pose, V) {
    let mut p = stand_base(Who::Dada, B20_STOP_POS.0, B20_STOP_POS.2, B20_STOP_FWD.norm());
    p.hf = v(-0.14, -0.02, 0.990).norm();
    p.gaze = p.hf;
    p.open = 0.96;
    p.brow = 0.48;
    let right = p.side;
    let fwd = UP.cross(right).norm();

    let lo = p.pelvis - right * 0.28 + fwd * 0.12 - UP * 0.30;
    lantern_grip(&mut p, lo);

    p.hands[0].pos = p.chest + right * 0.16 + fwd * 0.26 - UP * 0.12;
    p.hands[0].f = (fwd * 0.55 + UP * 0.65 - right * 0.15).norm();
    p.hands[0].n = right;
    p.epole[0] = (right * 0.90 - UP * 0.40 - fwd * 0.25).norm();

    breathe(&mut p, fr, 0.6);
    (p, lo)
}

// Keep the palm hooked from +Z throughout the turn, even across shoulder alignment.
fn carry_grip(p: &mut Pose, lo: V) {
    lantern_grip(p, lo);
    p.hands[1].f = v(0., 0., 1.);
    p.hands[1].pos = lo + v(0., 0.328, -0.074);
}

fn b26_pose(fr: i32, t: f32) -> (Pose, V, f32) {
    sill_to_stone(fr, t)
}

fn sill_to_stone(fr: i32, t: f32) -> (Pose, V, f32) {
    let start = stand_base(Who::Dada, B20_STOP_POS.0, B20_STOP_POS.2, B20_STOP_FWD.norm());
    let end = b27_stand_pose();
    let mut p = start.clone();
    let u = fss(1550, 1588, fr);
    let turn = fss(1555, 1586, fr);
    let finish = fss(1574, 1588, fr);
    let mid = v(-3.32, 0.075, 0.64);
    p.feet[0] = if fr <= 1563 {
        swing_ankle(start.feet[0], mid, flin(1551, 1563, fr))
    } else {
        swing_ankle(mid, end.feet[0], flin(1575, 1587, fr))
    };
    p.feet[1] = swing_ankle(start.feet[1], end.feet[1], flin(1563, 1575, fr));
    let sway = (std::f32::consts::PI * (fr - 1551).max(0) as f32 / 12.).sin()
        * (1. - finish) + 0.5 * fss(1548, 1551, fr) * (1. - fss(1551, 1555, fr));
    let arc = v(0.10, -0.022, -0.095) * (4. * u * (1. - u))
        - start.side * (0.035 * sway);
    p.side = mixv(start.side, end.side, turn).norm();
    p.hside = mixv(start.hside, end.hside, fss(1550, 1583, fr)).norm();
    p.footf = mixv(start.footf, end.footf, fss(1551, 1583, fr)).norm();
    p.kpole = [p.footf; 2];
    p.pelvis = mixv(start.pelvis, end.pelvis, u) + arc;
    p.chest = mixv(start.chest, end.chest, u) + arc;
    p.neck = mixv(start.neck, end.neck, u) + arc;
    p.head = mixv(start.head, end.head, u) + arc;
    let hero = v(-0.81, -0.06, 0.58).norm();
    p.hf = mixv(mixv(v(-0.12, -0.02, 0.993), hero, fss(1562, 1572, fr)).norm(),
                end.hf, finish).norm();
    p.gaze = p.hf;
    let calm_u = fss(1512, 1550, fr);
    p.open = mix(0.92, 0.78, calm_u) + 0.10 * fss(1570, 1572, fr);
    p.brow = mix(0.45, 0.22, calm_u) + 0.36 * fss(1570, 1572, fr);
    p.mouth = if fr < 1572 { wave_mouth("B26", t) } else { 0. };
    let pocket_k = fss(1552, 1570, fr);
    let right = p.side;
    let fwd = UP.cross(right).norm();
    let lo = p.pelvis - right * mix(0.28, 0.27, u) + fwd * mix(0.12, 0.06, u)
        - UP * mix(0.30, 0.34, u);
    carry_grip(&mut p, lo);
    let speak_p = p.chest + right * 0.16 + fwd * 0.26 - UP * 0.12;
    let pocket_p = p.chest + right * 0.14 + fwd * 0.13 - UP * 0.15;
    let relax = fss(1570, 1588, fr);
    p.hands[0].pos = mixv(mixv(speak_p, pocket_p, pocket_k),
        p.chest + right * 0.22 + fwd * 0.08 - UP * 0.30, relax);
    p.hands[0].f = mixv(fwd * 0.55 + UP * 0.65 - right * 0.15, -UP + fwd * 0.25, relax).norm();
    let (sn, cs) = (std::f32::consts::PI * relax).sin_cos();
    p.hands[0].n = right * cs + p.hands[0].f.cross(right).norm() * sn;
    p.epole[0] = mixv(right * 0.90 - UP * 0.40 - fwd * 0.25,
        -fwd - UP * 0.42 + right * 0.13, relax).norm();
    breathe(&mut p, fr, mix(0.1, 0.2, finish));
    (p, lo, pocket_k)
}

fn b27_stand_pose() -> Pose {
    let mut p = dada_stride(B27_START_POS, v(-1.0, 0.0, 0.0), 0.0, 0.50);
    ground_stride(&mut p);
    p
}

/// One coherent grounded crouch used across B27 placement (1588..1620),
/// RUK writing (1620..1668), and rise (1668..1716). Feet stay planted at the
/// exact `b27_stand_pose()` locations so there is zero slide into f1716 walk.
fn b27_crouch_pose(crouch_k: f32, z_off: f32) -> Pose {
    let k = sat(crouch_k);
    let base = b27_stand_pose();
    if k <= 1e-4 {
        return base;
    }
    let crouch_pelvis = v(-3.32, 0.30, 0.28 + z_off * 0.5);
    let crouch_chest = v(-3.60, 0.42, 0.20 + z_off);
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
    v(B27_RUK_POS.0, 0.015, B27_RUK_POS.2 + 0.60 * (0.5 - fword))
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
        let (p, lo, _) = sill_to_stone(fr, fr as f32 / 24.);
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
        // Approach the mark with the descending shoulder, then pin the thumb.
        writing.pos += (p.chest - v(-3.60, 0.42, 0.30)) * (1. - put_k);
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
        let z_off = -0.20 * (1.0 - stand_k);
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
        let step_len = 0.50;
        let cur_x = B27_START_POS.0 - steps * step_len;
        let drop_y = WATER_FLOOR_Y * ss(DRY_EDGE_X + 0.08, DRY_EDGE_X - 0.32, cur_x);

        let mut p = dada_stride(v(B27_START_POS.0, drop_y, B27_START_POS.2), v(-1.0, 0.0, 0.0), steps, step_len);
        ground_stride(&mut p);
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
// Shot 19: B20 (1368..1410, 57.000-58.750 s) — Last Steps to Sill, Hurt Blink & Tiny Smile
// =========================================================================
fn shot_b20(mut s: St, fr: i32) -> St {
    s = dawn_sun_base(s);
    let p = b20_pose(fr);
    dada(&mut s, &p);
    s.lantern = Some(SILL_LANTERN_POS);
    s.lit = 0.0;

    let u = fss(1368, 1409, fr);
    cam(
        &mut s,
        mixv(v(-3.62, 1.50, 2.52), v(-3.46, 1.52, 2.28), u),
        p.head + v(0.0, -0.02, 0.0),
        35.0,
    );
    actor_lights(&mut s, p.head, p.hf, 1.0, SUN_5400K * 0.56, SKY_FILL * 0.28, DAWN_5200K * 0.34, 0.0004);
    shake(&mut s, 0.004, 325.);
    s
}

// =========================================================================
// Shot 20: B24 (1410..1452, 58.750-60.500 s) — Disconnect, Ripple Insert f1427, Lift & Answer
// =========================================================================
fn shot_b24(mut s: St, fr: i32) -> St {
    s = dawn_sun_base(s);
    s.ep3_village.puddle_freeze = 0.0;

    if let Some((p, lo, ans)) = b24_pose(fr) {
        dada(&mut s, &p);
        s.lantern = Some(lo);
        s.lit = 0.0;

        let cam_pos = v(-3.62, 1.46, 2.38);
        if fr >= 1435 && ans > 0.15 {
            let face_cam = cam_pos - p.hands[0].pos;
            s.phone = Some(hand_phone_pose(p.hands[0].pos, face_cam, UP));
            s.screen = if ans > 0.75 { 1.0 } else { 0.0 };
        }

        cam(&mut s, cam_pos, p.head + v(0.0, -0.22, 0.0), 42.0);
        actor_lights(&mut s, p.head, p.hf, 1.0, SUN_5400K * 0.54, SKY_FILL * 0.28, DAWN_5200K * 0.34, 0.0004);
        shake(&mut s, 0.005, 326.);
    } else {
        // Puddle ripple INSERT centered on f1427 BEFORE second buzz at f1436.
        s.lantern = Some(SILL_LANTERN_POS);
        s.lit = 0.0;
        let u = fss(1422, 1434, fr);
        cam(
            &mut s,
            mixv(v(-4.06, 0.72, 1.15), v(-4.12, 0.68, 1.08), u),
            v(-5.45, WATER_FLOOR_Y, 0.05),
            38.0,
        );
        pt(&mut s, v(-6.8, 2.4, -0.6), SUN_5400K * 3.8, 6.0, 0.0004);
        pt(&mut s, v(-3.6, 2.2, 1.4), SKY_FILL * 2.2, 8.0, 0.0);
        shake(&mut s, 0.006, 326.);
    }
    s
}

// =========================================================================
// Shot 21: B25 (1452..1512, 60.500-63.000 s) — Unknown Caller, Physical Speaker Phone
// =========================================================================
fn shot_b25(mut s: St, fr: i32) -> St {
    s = dawn_sun_base(s);
    s.ep3_village.puddle_freeze = 0.0;
    let (p, lo) = b25_pose(fr);
    dada(&mut s, &p);
    s.lantern = Some(lo);
    s.lit = 0.0;

    let u = fss(1452, 1511, fr);
    let (cam_pos, tgt, fov) = b25_cam_for(p.head, u);
    s.phone = Some(hand_phone_pose(p.hands[0].pos, cam_pos - p.hands[0].pos, UP));
    s.screen = 2.0;

    cam(&mut s, cam_pos, tgt, fov);
    actor_lights(&mut s, p.head, p.hf, 1.0, SUN_5400K * 0.54, SKY_FILL * 0.28, DAWN_5200K * 0.34, 0.0004);
    shake(&mut s, 0.005, 327.);
    s
}

// =========================================================================
// Shot 22: B26 (1512..1572, 63.000-65.500 s) — "Don't let them dap.", Calm & Pocket Phone
// =========================================================================
fn shot_b26(mut s: St, fr: i32) -> St {
    s = dawn_sun_base(s);
    s.ep3_village.puddle_freeze = 0.0;
    let (p, lo, pocket_k) = b26_pose(fr, s.t);
    dada(&mut s, &p);
    s.lantern = Some(lo);
    s.lit = 0.0;

    let u = fss(1512, 1571, fr);
    let (cam_pos, tgt, fov) = b26_cam_for(p.head, u);
    let anchor = B20_STOP_POS + UP * 1.585 + B20_STOP_FWD.norm() * 0.032;
    let cam_pos = cam_pos + (p.head - anchor) * fss(1548, 1552, fr);
    if pocket_k < 0.92 {
        s.phone = Some(hand_phone_pose(p.hands[0].pos, cam_pos - p.hands[0].pos, UP));
        s.screen = if pocket_k < 0.75 { 2.0 } else { -1.0 };
    }

    cam(&mut s, cam_pos, tgt, fov);
    actor_lights(&mut s, p.head, p.hf, 1.0, SUN_5400K * 0.54, SKY_FILL * 0.28, DAWN_5200K * 0.34, 0.0004);
    shake(&mut s, 0.004, 328.);
    s
}

// =========================================================================
// Shot 23: B27 (1572..1812, 65.500-75.500 s) — Amber Eyes, ನಿಲ್ಲು/RUK, Freeze & Continuous Gait
// =========================================================================
fn shot_b27(mut s: St, fr: i32) -> St {
    s = dawn_sun_base(s);
    s.fade = 0.0; // Hard cut at f1812 — zero fade to black!
    let (p, lo, tip_opt) = b27_pose(fr);

    if fr < 1620 {
        // Amber eye ignite + grounded crouch placing unlit lantern on dry stone by f1616.
        s.ep3_village.puddle_freeze = 0.0;
        s.dada_amber = mix(0.72, 1., fss(1572, 1590, fr));
        let put_k = fss(1588, 1616, fr);
        dada(&mut s, &p);
        s.lantern = Some(lo);
        s.lit = 0.0;

        let kick = (-((fr - 1572) as f32) * 0.26).exp();
        cam(
            &mut s,
            mixv(p.head + v(-0.89, -0.075, 0.64), v(-4.58, 1.24, 1.62), put_k),
            mixv(p.head + v(0.0, -0.04, 0.0), v(-3.56, 0.42, 0.42), put_k * 0.85),
            mix(36.0, 42.0, put_k) - 3.0 * kick,
        );
        actor_lights(&mut s, p.head, p.hf, 1.0, SUN_5400K * 0.54, SKY_FILL * 0.28, DAWN_5200K * 0.34, 0.0004);
        shake(&mut s, 0.018 * kick + 0.004, 329.);
    } else if fr < 1668 {
        // Overhead slightly oblique on open side (-Z/-X): full ನಿಲ್ಲು & RUK beside visible water.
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

        cam(&mut s, v(-3.46, 1.48, -0.92), v(-3.84, 0.02, -0.18), 48.0);
        pt(&mut s, v(-4.15, 1.35, -0.25), SUN_5400K * 1.45, 12., 0.0005);
        pt(&mut s, v(-3.05, 1.18, 0.85), SKY_FILL * 0.65, 12., 0.0);
        shake(&mut s, 0.008, 330.);
    } else if fr < 1716 {
        // Freeze exact same ripple at f1668; left hand re-grips bail and rises into exact f1716 gait.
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
            mixv(v(-3.46, 1.48, -0.92), v(-4.85, 1.38, 0.48), stand_k),
            mixv(v(-3.84, 0.02, -0.18), v(-3.75, 0.86, 0.25), stand_k),
            mix(48.0, 42.0, stand_k),
        );
        pt(&mut s, v(-5.2, 2.2, 1.5), SUN_5400K * 2.2, 10., 0.0005);
        pt(&mut s, v(-2.6, 2.4, -1.2), SKY_FILL * 1.2, 12., 0.0);
        shake(&mut s, 0.004, 331.);
    } else {
        // f1716..1812: ONE continuous gait via dada_stride + ground_stride at 0.5 m / 13 frames along -X.
        // Preserves dada_stride's relaxed right arm swing and lantern_grip's elbow pole.
        s.ep3_village.puddle_freeze = 1.0;
        s.dada_amber = mix(0.65, 0.45, flin(1716, 1811, fr));
        let steps = (fr - 1716) as f32 / 13.0;
        let cur_x = B27_START_POS.0 - steps * 0.50;
        dada(&mut s, &p);
        s.lantern = Some(lo);
        s.lit = 0.0;
        s.amb = v(0.065, 0.072, 0.085);

        if fr < 1764 {
            // Low retreating front hero shot keeping face illuminated in golden dawn.
            cam(&mut s, v(cur_x - 2.35, 1.06, 0.72), p.head + v(0.0, -0.14, 0.0), 40.0);
            pt(&mut s, v(cur_x - 2.6, 2.8, 0.9), SUN_5400K * 3.8, 6.0, 0.0004);
            pt(&mut s, v(cur_x - 1.2, 2.1, -1.4), v(0.95, 0.74, 0.48) * 2.8, 8.0, 0.0);
            pt(&mut s, v(cur_x + 1.8, 2.6, 0.0), SKY_FILL * 2.4, 8.0, 0.0);
            shake(&mut s, 0.003, 332.);
        } else {
            // Matched rear wide under existing NAALE BAA III title (y=500).
            cam(&mut s, v(-3.25, 1.56, 0.34), v(-11.5, 1.92, 0.0), 46.0);
            pt(&mut s, v(-20.0, 5.5, 0.0), v(0.98, 0.76, 0.50) * 24.0, 4.0, 0.0005);
            pt(&mut s, v(-12.0, 2.6, 0.0), v(0.98, 0.76, 0.48) * 6.5, 6.0, 0.0);
            pt(&mut s, v(-4.2, 3.4, -1.8), SKY_FILL * 3.2, 8.0, 0.0);
        }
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
    fn b24_ripple_insert_and_b27_freeze() {
        let s1427 = state(1427);
        assert!(!s1427.inside);
        assert_eq!(s1427.ep3_village.puddle_freeze, 0.0);
        assert!(s1427.tgt.0 < DRY_EDGE_X);

        assert_eq!(state(1667).ep3_village.puddle_freeze, 0.0);
        assert_eq!(state(1668).ep3_village.puddle_freeze, 1.0);
        assert_eq!(state(1811).ep3_village.puddle_freeze, 1.0);
    }

    #[test]
    fn b27_continuous_gait_and_dry_chalk_bounds() {
        let (_, before, _) = b27_pose(1715);
        let (_, after, _) = b27_pose(1716);
        assert!((before - after).len() < 0.005, "lantern jumped at walk start");
        let s1665 = state(1665);
        assert!(s1665.fw_c.0 > DRY_EDGE_X && s1665.fw_c.0 < -3.6);
        assert!(s1665.fword > 0.9);
        assert!(s1665.cam.2 < 0.0, "camera must be on open writing side (-Z)");

        let s1763 = state(1763);
        let s1764 = state(1764);
        assert!(s1763.lantern.is_some() && s1764.lantern.is_some());
        let l63 = s1763.lantern.unwrap();
        let l64 = s1764.lantern.unwrap();
        assert!(l64.0 < l63.0, "continuous -X motion across f1764");
        assert!((l63.0 - l64.0) < 0.08, "no jump/reset at f1764");
        assert_eq!(s1764.fade, 0.0);
        assert_eq!(state(1811).fade, 0.0);
    }

    #[test]
    fn b24_b26_phone_and_pocket_transition() {
        assert!(state(1450).phone.is_some());
        assert!(state(1480).phone.is_some());
        assert!(state(1520).phone.is_some());
        assert!(state(1571).phone.is_none());
    }

    #[test]
    fn b20_b24_b27_wrist_reach_and_grounded_lantern() {
        let (p1435, l1435, _) = b24_pose(1435).expect("f1435 must show Dada");
        assert_both_wrists_in_reach(&p1435, 1435);
        assert!((l1435 - SILL_LANTERN_POS).len() < 1e-4);

        let (p1446, _, _) = b24_pose(1446).expect("f1446 must show Dada");
        assert_both_wrists_in_reach(&p1446, 1446);

        let (p1616, l1616, _) = b27_pose(1616);
        assert_both_wrists_in_reach(&p1616, 1616);
        assert!(l1616.1.abs() < 1e-4, "lantern must be grounded on dry stone at f1616");

        let (p1665, l1665, _) = b27_pose(1665);
        assert_both_wrists_in_reach(&p1665, 1665);
        assert!(l1665.1.abs() < 1e-4, "lantern must remain grounded at f1665");

        let (p1674, l1674, _) = b27_pose(1674);
        assert_both_wrists_in_reach(&p1674, 1674);
        assert!(l1674.1.abs() < 1e-4, "lantern must remain grounded before lift at f1674");
    }

    #[test]
    fn b20_plants_and_matches_b24() {
        let (stop, _, _) = b24_pose(1410).unwrap();
        for fr in 1386..=1409 {
            let p = b20_pose(fr);
            let prev = b20_pose(fr - 1);
            assert!((0..2).any(|i| (p.feet[i].1 - 0.075).abs() < 1e-5
                && (prev.feet[i] - p.feet[i]).len() < 1e-5), "lost support at {fr}");
            if fr < 1405 { continue; }
            for (a, b) in [(p.pelvis, stop.pelvis), (p.chest, stop.chest),
                (p.neck, stop.neck), (p.head, stop.head), (p.side, stop.side),
                (p.hside, stop.hside), (p.footf, stop.footf), (p.hf, stop.hf)] {
                assert!((a - b).len() < 1e-5, "stance mismatch at {fr}");
            }
            for i in 0..2 {
                assert!((p.feet[i] - stop.feet[i]).len() < 1e-5);
                assert!((p.kpole[i] - stop.kpole[i]).len() < 1e-5);
                assert!((p.hands[i].pos - stop.hands[i].pos).len() < 1e-5);
                assert!((p.hands[i].f - stop.hands[i].f).len() < 1e-5);
                assert!((p.hands[i].n - stop.hands[i].n).len() < 1e-5);
            }
        }
    }

    #[test]
    fn b26_b27_supported_turn_and_hero_cut() {
        let (mut prev, mut last_lo, _) = b26_pose(1547, 1547. / 24.);
        for fr in 1548..=1588 {
            let (p, lo) = if fr < 1572 {
                let (p, lo, _) = b26_pose(fr, fr as f32 / 24.);
                (p, lo)
            } else {
                let (p, lo, _) = b27_pose(fr);
                (p, lo)
            };
            assert!((p.pelvis - prev.pelvis).len() < 0.075, "root at {fr}");
            assert!((p.head - prev.head).len() < 0.075, "head at {fr}");
            assert!((lo - last_lo).len() < 0.10, "lantern at {fr}");
            assert!((p.side - prev.side).len() < 0.15, "yaw at {fr}");
            assert!((p.hands[1].pos - lo - v(0., 0.328, -0.074)).len() < 1e-5);
            assert!((0..2).any(|i| (p.feet[i].1 - 0.075).abs() < 1e-5
                && (prev.feet[i] - p.feet[i]).len() < 1e-5), "lost support at {fr}");
            let st = state(fr);
            if fr >= 1570 { assert!(st.phone.is_none()); }
            if fr == 1572 {
                assert!(st.dada_amber > 0.);
                let (x, y, z) = project_ndc(&st, p.head);
                assert!(z > 0. && x.abs() < 0.4 && y.abs() < 0.5);
            }
            prev = p;
            last_lo = lo;
        }
        let end = b27_stand_pose();
        assert!((prev.pelvis - end.pelvis).len() < 1e-5);
        for i in 0..2 { assert!((prev.feet[i] - end.feet[i]).len() < 1e-5); }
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
                !(inside_xz && pt.1 < 0.28),
                "{label} at ({:.3}, {:.3}, {:.3}) occludes ನಿಲ್ಲು / RUK footprint",
                pt.0,
                pt.1,
                pt.2
            );
        }

        for (label, pt) in [
            ("center", c),
            ("left", v(c.0, 0.0, c.2 + 0.29)),
            ("right", v(c.0, 0.0, c.2 - 0.29)),
            ("top", v(c.0 - 0.14, 0.0, c.2)),
            ("bottom", v(c.0 + 0.25, 0.0, c.2)),
        ] {
            let (nx, ny, z) = project_ndc(&s1665, pt);
            assert!(z > 0.1, "{label} must be in front of camera (z={z})");
            assert!(nx.abs() <= 0.95 && ny.abs() <= 0.95, "{label} NDC ({nx}, {ny}) out of bounds");
        }
    }

    #[test]
    fn b25_b26_phone_projected_inside_vertical_fov() {
        for fr in [1480, 1540] {
            let st = state(fr);
            let (phone_o, _, _) = st.phone.expect("phone must be visible");
            let (nx, ny, z) = project_ndc(&st, phone_o);
            assert!(z > 0.1, "frame {fr} phone must be in front of camera (z={z})");
            assert!(nx.abs() < 0.85, "frame {fr} phone x={nx} outside 9:16 horizontal FOV");
            assert!(ny.abs() < 0.85, "frame {fr} phone y={ny} outside 9:16 vertical FOV");
        }
    }
}
