//! Episode 3 procedural SDF Drowned Baraatis, Young Dada flashback builder,
//! Bride stitched-mouth overlay helper, and proof test states.
use crate::m::*;
use crate::render::Mat;
use crate::scene::{body, head_local, mt::*, Hand, Light, Part, Pose, St, Who};

/// Deterministic drowned baraati instance placed along the flooded lane.
#[derive(Clone, Copy)]
pub struct Baraati {
    pub pos: V,
    pub yaw: f32,
    pub scale: f32,
    pub variant: u8,
    pub lean: f32,
    pub arm_raise: f32,
    pub lantern_lit: f32,
    head_lead: f32,
    tucked: bool,
    swing: f32,
    ankles: [V; 2],
    yaw_sc: (f32, f32),
    lean_sc: (f32, f32),
    inv_scale: f32,
    center: V,
    radius: f32,
    // Only the first member carries the enclosing box for this generated list.
    lane_box: Option<(V, V)>,
}

#[derive(Clone, Default)]
pub struct Ep3Baraati {
    pub active: bool,
    pub list: Vec<Baraati>,
    pub pivot_t: f32,
}

/// Transform world-space point `p` into a baraati's local character space.
/// Local convention: `+Y` up from feet, `+Z` forward (facing direction),
/// `±X` across shoulders (symmetric except sash diagonal & variant arms).
#[inline]
fn to_local(b: &Baraati, p: V) -> V {
    let mut q = p - b.pos;
    let (sn, cs) = b.yaw_sc;
    q = v(q.0 * cs - q.2 * sn, q.1, q.0 * sn + q.2 * cs);
    if b.lean.abs() > 1e-4 {
        let (ls, lc) = b.lean_sc;
        q = v(q.0, q.1 * lc + q.2 * ls, -q.1 * ls + q.2 * lc);
    }
    q * b.inv_scale
}

impl Baraati {
    fn prepare(&mut self) {
        self.yaw_sc = self.yaw.sin_cos();
        self.lean_sc = self.lean.sin_cos();
        self.inv_scale = 1.0 / self.scale.max(0.2);
        self.center = self.pos + v(0., 0.92 * self.scale, 0.);
        self.radius = 1.25 * self.scale;
    }
}

// Both constructors finish here, after all world-space movement.
fn enclose_lane(list: &mut [Baraati]) {
    let mut lo = v(f32::INFINITY, f32::INFINITY, f32::INFINITY);
    let mut hi = -lo;
    for b in list.iter() {
        let r = b.radius + 0.001;
        let c = b.center;
        lo = v(lo.0.min(c.0-r), lo.1.min(c.1-r), lo.2.min(c.2-r));
        hi = v(hi.0.max(c.0+r), hi.1.max(c.1+r), hi.2.max(c.2+r));
    }
    if let Some(first) = list.first_mut() { first.lane_box = Some((lo, hi)); }
}

/// Per-variant anthropometric and posture parameters for the 7 drowned baraati types.
#[inline]
fn variant_params(v_id: u8) -> (f32, f32, f32, f32, f32, bool) {
    // Returns: (shoulder_half_w, torso_r, head_tilt_x, head_tilt_z, sash_flip, holds_lantern)
    match v_id % 7 {
        0 => (0.195, 0.124, 0.14, 0.06, 1.0, false),   // broad, slumped forward, reaching
        1 => (0.175, 0.112, 0.08, -0.10, -1.0, true), // lean, head tilted left, lantern right
        2 => (0.188, 0.120, 0.22, 0.04, 1.0, false),  // hunched neck, both arms reaching
        3 => (0.205, 0.132, 0.06, 0.12, -1.0, true),  // heavy-set uncle, lantern forward
        4 => (0.168, 0.108, 0.18, -0.06, 1.0, false), // slender younger man, reaching high
        5 => (0.182, 0.116, 0.10, 0.09, -1.0, true),  // medium build, lantern angled out
        _ => (0.192, 0.126, 0.26, -0.12, 1.0, false), // deeply slumped elder, reaching low
    }
}

/// Signed distance to the diagonal crimson-and-gold ceremonial sash on the torso.
#[inline]
fn sash_line(lp: V, sash_flip: f32) -> f32 {
    // Diagonal band from upper shoulder to opposite hip across the chest/back.
    (lp.0 * sash_flip * 0.92 + (lp.1 - 1.18) * 0.88).abs()
}

/// Deterministic placement of drowned baraatis along the flooded lane
/// (`x` in `[-4.8, -22.0]`, `z` in `[-2.2, 2.2]`, leaving a center aisle for readability).
pub fn populate_lane(count: usize) -> Vec<Baraati> {
    let n = count.max(1);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let fi = i as f32;
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let h1 = hash(i as i32, 17, 41);
        let h2 = hash(i as i32, 29, 73);
        let h3 = hash(i as i32, 53, 19);

        // Spread down the lane from -4.9 m to -21.4 m with slight organic stagger.
        let t = if n == 1 { 0.0 } else { fi / (n - 1) as f32 };
        let x = mix(-4.9, -21.4, t) + (h1 - 0.5) * 0.75;
        let x = x.clamp(-22.0, -4.8);

        // Keep a clear flooded center aisle (|z| >= 0.72) so reflections & depth read cleanly.
        let row_z = mix(0.76, 1.95, h2);
        let z = (side * row_z).clamp(-2.2, 2.2);

        // Slight inward angle toward the porch/doorway (+X direction).
        let base_yaw = std::f32::consts::FRAC_PI_2;
        let inward = -side * mix(0.14, 0.36, h3);
        let yaw = base_yaw + inward + (h1 - 0.5) * 0.16;

        let variant = (i % 7) as u8;
        let scale = match variant {
            0 => 1.03,
            1 => 0.96,
            2 => 0.99,
            3 => 1.06,
            4 => 0.94,
            5 => 1.01,
            _ => 0.97,
        } + (h2 - 0.5) * 0.04;

        let lean = match variant {
            0 => 0.09,
            1 => 0.05,
            2 => 0.13,
            3 => 0.04,
            4 => 0.10,
            5 => 0.06,
            _ => 0.15,
        };
        let arm_raise = 0.25 + 0.55 * h3;
        let lantern_lit = if variant % 2 == 1 { 0.85 + 0.15 * h1 } else { 0.0 };

        // Feet submerged slightly on the lane floor below water_level (-0.16).
        let mut actor = Baraati {
            pos: v(x, -0.18, z),
            yaw,
            scale,
            variant,
            lean,
            arm_raise,
            lantern_lit,
            head_lead: 0.,
            tucked: false,
            swing: 0.,
            ankles: [v(-0.095, 0.04, -0.01), v(0.095, 0.04, 0.01)],
            yaw_sc: (0., 1.), lean_sc: (0., 1.), inv_scale: 1.,
            center: V::default(), radius: 0., lane_box: None,
        };
        actor.prepare();
        out.push(actor);
    }
    enclose_lane(&mut out);
    out
}

pub fn procession_steps(fr: i32) -> f32 {
    let t = (fr - 1175).clamp(0, 14) as f32;
    ((fr.min(1175) - 1116) as f32 + t - t*t/28.) / 11.
}

/// Rebuild from absolute frame time so a farm shard can start mid-turn.
pub fn march_lane(st: &mut St, fr: i32) {
    use std::f32::consts::{FRAC_PI_2, PI};
    let lane = &mut st.ep3_baraati;
    lane.active = true;
    lane.list = populate_lane(16);
    let time = (fr - 1116) as f32;
    lane.pivot_t = ss(0., 14., time);
    for (i, b) in lane.list.iter_mut().enumerate() {
        let row = (i / 4) as f32;
        let outer = i % 4 >= 2;
        b.scale *= 0.91;
        b.tucked = true;
        let scale = b.scale;
        let side = if i % 2 == 0 { -1. } else { 1. };
        let delay = row * 0.47;
        let turn = ss(delay, 14., time);
        let start = FRAC_PI_2 + side * 0.16;
        let arc = -side * (PI + 0.16);
        b.yaw = start + arc * turn;
        b.head_lead = arc * (ss(delay - 1.8, 12., time) - turn)
            * ss(delay, delay + 2., time);
        let accent = (PI * turn).sin().max(0.);
        let pivot = |yaw: f32| v(yaw.cos(), 0., -yaw.sin()) * (side * 0.095 * b.scale);
        let stagger = if outer { -0.055 } else { 0.055 };
        let spread = if outer { 1.72 } else { 0.95 } + 0.035 * (row % 2.);
        let mark = v(-4.40 - row * 0.66 + stagger, -0.22, 0.25 + side * spread);
        let base = mark + pivot(start) - pivot(b.yaw);
        // All ranks mark time together. Even the last row stays wide until passed.
        let elapsed = (time - 14.).max(0.);
        let offset = |t: f32| {
            let advance = 0.84 * ss(0., 64., t);
            let clear = ss(3. + row * 14., 24. + row * 14., t);
            let target = if outer { 1.30 } else { 0.55 } + 0.05 * (row % 2.);
            v(-advance, 0., side * (target - spread + 0.19*scale) * clear)
        };
        let root = base + offset(elapsed);
        b.pos = root;
        let steps = elapsed / 11.;
        let phase = PI * steps;
        b.swing = side * 0.72 * accent + phase.sin() * ss(0., 6., elapsed);
        b.lean = b.lean*0.48 + 0.034 * accent + 0.016 * phase.sin().powi(2);
        b.arm_raise = (b.arm_raise + 0.12 * accent - 0.28 * turn).max(0.);
        b.prepare();
        for j in 0..2 {
            let sign = if j == 0 { -1. } else { 1. };
            let cycle = (steps + j as f32).rem_euclid(2.);
            let swing = sat(cycle - 1.);
            let plant = steps - cycle;
            // Ease each swinging ankle between successive world-space holds.
            let hold = |step: f32| offset(if step <= 0. { 0. } else { (step + 0.5)*11. });
            let stride = mixv(hold(plant), hold(plant + 2.), ss(0., 1., swing)) - offset(elapsed);
            let lift = if sign == side { 0. } else { 0.077 * accent };
            let ankle = root + v(b.yaw.cos(), 0., -b.yaw.sin()) * (sign * 0.095 * b.scale)
                + v(0., 0.04*b.scale + lift + 0.061*(PI*swing).sin().max(0.), 0.)
                + stride;
            b.ankles[j] = to_local(b, ankle);
        }
        let snuff = 1194. + (3. - row) * 6.5;
        b.lantern_lit *= 1. - ss(snuff, snuff + 3., fr as f32);
    }
    enclose_lane(&mut lane.list);
}

/// Dawn procession following Dada down `-X` through B20–B27 (`1368..1812`).
/// Freezes all 16 baraatis, strides, leans, and head motion solid at `freeze_at` (e.g. `1668`).
/// All lanterns remain snuffed (`lantern_lit = 0.0`).
pub fn follow_lane_dawn(st: &mut St, fr: i32, freeze_at: i32) {
    use std::f32::consts::{FRAC_PI_2, PI};
    let eff = fr.min(freeze_at);
    let lane = &mut st.ep3_baraati;
    lane.active = true;
    lane.list = populate_lane(16);
    lane.pivot_t = 1.0;
    let span = (freeze_at - 1368).max(1) as f32;
    let prog_at = |e: f32| ((e - 1368.0) / span).clamp(0.0, 1.0);
    let front_at = |e: f32| mix(-5.70, -8.50, prog_at(e));
    let front_x = front_at(eff as f32);
    for (i, b) in lane.list.iter_mut().enumerate() {
        let row = (i / 4) as f32;
        let outer = i % 4 >= 2;
        let side = if i % 2 == 0 { -1. } else { 1. };
        b.scale *= 0.91;
        b.tucked = true;
        b.yaw = -FRAC_PI_2;
        b.head_lead = 0.0;
        let stagger = if outer { -0.055 } else { 0.055 };
        let spread = (if outer { 1.32 } else { 0.56 }) + 0.05 * (row % 2.);
        let x = front_x + row * 0.72 + stagger;
        b.pos = v(x, -0.18, side * spread);
        let steps = (eff - 1368) as f32 / 11.0;
        let phase = PI * steps;
        b.swing = phase.sin();
        b.lean = b.lean * 0.48 + 0.018 * phase.sin().powi(2);
        b.arm_raise = (b.arm_raise - 0.28).max(0.0);
        b.lantern_lit = 0.0;
        b.prepare();
        for j in 0..2 {
            let sign = if j == 0 { -1. } else { 1. };
            let cycle = (steps + j as f32).rem_euclid(2.);
            let swing = sat(cycle - 1.);
            let plant = steps - cycle;
            let hold = |step: f32| {
                let e = if step <= 0. {
                    1368.0
                } else {
                    (1368.0 + (step + 0.5) * 11.0).min(freeze_at as f32)
                };
                front_at(e)
            };
            let stride_x = mix(hold(plant), hold(plant + 2.), ss(0., 1., swing)) - front_x;
            let ankle = b.pos
                + v(b.yaw.cos(), 0., -b.yaw.sin()) * (sign * 0.095 * b.scale)
                + v(stride_x, 0.04 * b.scale + 0.061 * (PI * swing).sin().max(0.), 0.);
            b.ankles[j] = to_local(b, ankle);
        }
    }
    enclose_lane(&mut lane.list);
}

#[inline]
fn head_turn(q: V, yaw: f32) -> V {
    if yaw.abs() < 1e-4 { return q; }
    let (sn, cs) = yaw.sin_cos();
    v(q.0 * cs - q.2 * sn, q.1, q.0 * sn + q.2 * cs)
}

/// Compact SDF for a drowned baraati's hanging iron lantern in local coordinates.
#[inline]
fn baraati_lantern(q: V, lit: f32) -> (f32, u8) {
    let bb = bx(q - v(0.0, -0.10, 0.0), v(0.095, 0.16, 0.095));
    if bb > 0.06 {
        return (bb, LMETAL);
    }
    let mut d = cyl(q - v(0.0, -0.20, 0.0), 0.054, 0.018) - 0.003;
    d = smin(d, cyl(q - v(0.0, -0.05, 0.0), 0.036, 0.012) - 0.003, 0.006);
    d = d.min(cap(q, v(0.0, -0.04, 0.0), v(0.0, 0.01, 0.0), 0.018, 0.006));
    let a = v(q.0.abs(), q.1, q.2.abs());
    d = d.min(cap(a, v(0.044, -0.19, 0.044), v(0.044, -0.06, 0.044), 0.0045, 0.0045));
    if lit > 0.05 {
        let fl = ell(q - v(0.0, -0.125, 0.0), v(0.018, 0.038, 0.018));
        if fl < d {
            return (fl, LANE_FLAME);
        }
    }
    (d, LMETAL)
}

/// Compact SDF for a drowned baraati's flattened palm, 4 curved fingers, and thumb.
#[inline]
fn baraati_hand(lp: V, wr: V, el: V, side_sign: f32, grip: bool) -> f32 {
    let fdir = (wr - el).norm();
    let up_ref = if fdir.1.abs() > 0.9 {
        v(0.0, 0.0, 1.0)
    } else {
        v(0.0, 1.0, 0.0)
    };
    let lat = fdir.cross(up_ref).norm();
    let palm_up = lat.cross(fdir).norm();
    let palm_end = wr + fdir * 0.045;
    // Flattened palm wide along local lateral axis.
    let mut d = smin(
        cap(lp, wr - lat * 0.009, palm_end - lat * 0.011, 0.015, 0.013),
        cap(lp, wr + lat * 0.009, palm_end + lat * 0.011, 0.015, 0.013),
        0.012,
    );
    let curl = if grip { 0.85 } else { 0.35 };
    // 4 short curved finger capsules spread across [-0.018, +0.018].
    for i in 0..4 {
        let off = -0.018 + i as f32 * 0.012;
        let f_len = match i {
            1 | 2 => 0.055,
            0 => 0.050,
            _ => 0.044,
        };
        let base = palm_end + lat * off;
        let mid = base + fdir * (f_len * 0.55) - palm_up * (f_len * 0.25 * curl);
        let tip = mid + fdir * (f_len * 0.35 * (1.0 - 0.5 * curl)) - palm_up * (f_len * 0.55 * curl);
        let f1 = cap(lp, base, mid, 0.0075, 0.0058);
        let f2 = cap(lp, mid, tip, 0.0058, 0.0045);
        d = smin(d, f1.min(f2), 0.004);
    }
    // Thumb pointing inward/forward.
    let th_base = wr + fdir * 0.020 - lat * (side_sign * 0.020);
    let th_tip = th_base + fdir * 0.036 - lat * (side_sign * 0.018) - palm_up * (0.016 * curl);
    let thumb = cap(lp, th_base, th_tip, 0.0085, 0.0050);
    smin(d, thumb, 0.005)
}

/// Evaluate one drowned baraati's smooth capsule-based SDF in local character space.
fn eval_baraati(_st: &St, b: &Baraati, p: V, idx: usize) -> (f32, u8, i16) {
    let g_id = -(40 + idx as i16);
    let lp = to_local(b, p);
    let (sw, tr, hx, hz, sash_flip, holds_lantern) = variant_params(b.variant);

    let mut best = (1e9f32, SK_BAR, g_id);
    let mut upd = |d: f32, m: u8| {
        if d < best.0 {
            best = (d, m, g_id);
        }
    };

    // 1. Legs + wet draped dhoti (y: 0.04 .. 0.86) with vertical cloth fold ripples.
    let leg = |i: usize, x: f32| {
        let foot = b.ankles[i];
        let hip = v(x, 0.84, 0.);
        let knee = mixv(foot, hip, 0.51) + v(0., 0., 0.035 + 0.65*(foot.1-0.04).max(0.));
        smin(cap(lp, foot, knee, 0.054, 0.073), cap(lp, knee, hip, 0.073, 0.082), 0.03)
    };
    let mut dhoti = smin(leg(0, -0.092), leg(1, 0.092), 0.055);
    let a = mixv(b.ankles[0], v(-0.092, 0.84, 0.), 0.15);
    let btm = mixv(b.ankles[1], v(0.092, 0.84, 0.), 0.15);
    let middle = (a + btm) * 0.5;
    let fold = 0.004 * (lp.0 * 58. + lp.1 * 3. + b.swing).sin();
    let wrap = smin(cap(lp, a, btm, 0.062, 0.062),
        cap(lp, middle, v(0., 0.84, 0.), 0.085, 0.115), 0.04);
    dhoti = smin(dhoti, wrap - fold, 0.04);
    upd(dhoti * 0.90, BAR_DHOTI);

    // 2. Torso + wet kurta (y: 0.76 .. 1.44).
    let hips = cap(lp, v(-0.04, 0.86, 0.0), v(0.04, 0.86, 0.0), tr * 0.86, tr * 0.86);
    let waist = cap(lp, v(0.0, 0.85, 0.0), v(0.0, 1.24, 0.02), tr * 0.88, tr * 1.06);
    let chest = cap(lp, v(-sw * 0.72, 1.32, 0.02), v(sw * 0.72, 1.32, 0.02), 0.095, 0.095);
    let mut kurta = smin(smin(hips, waist, 0.08), chest, 0.075);
    if kurta < 0.07 {
        let ang = lp.0.atan2(lp.2 + 1e-5);
        let kf = 0.005 * (ang * 11.0 + lp.1 * 5.0).sin()
            + 0.004 * (noise(v(lp.0 * 14.0, lp.1 * 7.0, lp.2 * 14.0)) - 0.5);
        kurta = (kurta - kf) * 0.92;
    }
    // Diagonal ceremonial baraat sash layered cleanly over the kurta chest.
    let s_d = sash_line(lp, sash_flip);
    let in_sash = lp.1 > 0.82 && lp.1 < 1.43 && s_d < 0.056 && lp.2 > -0.14;
    if in_sash && kurta < 0.025 {
        let sash_shell = kurta - 0.0085 * ss(0.056, 0.038, s_d);
        upd(sash_shell, BAR_SASH);
    } else {
        upd(kurta, BAR_KURTA);
    }

    // 3. Capsule arms + hands (variant-driven: lantern-holding vs reaching).
    let sho_r = v(-sw, 1.32, 0.02);
    let sho_l = v(sw, 1.32, 0.02);

    let (el_r, wr_r, el_l, wr_l) = if holds_lantern {
        let lift = 0.12 * b.arm_raise;
        (
            v(-sw - 0.06, 1.12, 0.16),
            v(-sw - 0.03, 1.18 + lift, 0.36),
            v(sw + 0.05, 1.07, 0.06),
            v(sw + 0.04, 0.82, 0.12),
        )
    } else {
        let lift = 0.24 * b.arm_raise;
        (
            v(-sw - 0.03, 1.18 + lift * 0.5, 0.20),
            v(-sw + 0.03, 1.24 + lift, 0.44),
            v(sw + 0.04, 1.12 + lift * 0.4, 0.18),
            v(sw - 0.02, 1.16 + lift * 0.8, 0.41),
        )
    };

    let motion = v(0., 0.046, 0.091) * b.swing;
    let (el_r, wr_r) = (el_r + motion * 0.53, wr_r + motion);
    let (el_l, wr_l) = (el_l - motion * 0.53, wr_l - motion);

    // Bend the forearms down in formation, preserving elbow-to-wrist length.
    let tuck = |el: V, wr: V| {
        if !b.tucked || wr.2 <= el.2 + 0.06 { return wr; }
        let forearm = wr-el;
        let bend = (forearm.1.atan2(forearm.2)+0.82).max(0.);
        el+forearm.rot(v(1.,0.,0.),bend)
    };
    let (wr_r,wr_l) = (tuck(el_r,wr_r),tuck(el_l,wr_l));

    // Upper arms (kurta sleeves)
    let sl_r = cap(lp, sho_r, el_r, 0.058, 0.048);
    let sl_l = cap(lp, sho_l, el_l, 0.058, 0.048);
    upd(smin(sl_r, sl_l, 0.02), BAR_KURTA);

    // Forearms + fingered hands (drowned wet skin)
    let fa_r = cap(lp, el_r, wr_r, 0.042, 0.029);
    let fa_l = cap(lp, el_l, wr_l, 0.042, 0.029);
    let hand_r = baraati_hand(lp, wr_r, el_r, -1.0, holds_lantern);
    let hand_l = baraati_hand(lp, wr_l, el_l, 1.0, false);
    let arms_sk = smin(smin(fa_r, hand_r, 0.015), smin(fa_l, hand_l, 0.015), 0.02);
    upd(arms_sk, SK_BAR);

    // Small iron lantern carried by odd variants, slightly below the gripping fingers.
    if holds_lantern {
        let (ld, lm) = baraati_lantern(lp - (wr_r + v(0.0, -0.02, 0.0)), b.lantern_lit);
        upd(ld, lm);
    }

    // 4. Sculpted head (smooth cranium, sunken dark eye sockets, cheekbones, nose, parted mouth, wet hair).
    let neck_b = v(0.0, 1.38, 0.02);
    let head_c = v(0.0, 1.56, 0.05);
    let neck = cap(lp, neck_b, head_c - v(0.0, 0.05, 0.01), 0.052, 0.044);
    upd(neck, SK_BAR);

    let mut q = head_turn(lp - head_c, b.head_lead);
    // Variant head tilt (pitch + roll).
    let (sx, cx) = hx.sin_cos();
    q = v(q.0, q.1 * cx + q.2 * sx, -q.1 * sx + q.2 * cx);
    let (sz, cz) = hz.sin_cos();
    q = v(q.0 * cz - q.1 * sz, q.0 * sz + q.1 * cz, q.2);

    if q.len() < 0.24 {
        let a = v(q.0.abs(), q.1, q.2);
        // Cranium + jaw + cheekbones.
        let mut hd = ell(q - v(0.0, 0.028, -0.010), v(0.078, 0.095, 0.098));
        hd = smin(hd, ell(q - v(0.0, -0.050, 0.024), v(0.052, 0.058, 0.058)), 0.042);
        hd = smin(hd, ell(a - v(0.042, -0.010, 0.052), v(0.024, 0.016, 0.024)), 0.024);
        // Nose ridge.
        hd = smin(hd, cap(q, v(0.0, 0.018, 0.082), v(0.0, -0.020, 0.106), 0.007, 0.011), 0.015);
        // Sunken eye sockets.
        let sock = (a - v(0.032, 0.008, 0.095)).len() - 0.018;
        hd = smax(hd, -sock, 0.014);
        // Subtle brow ridge.
        hd = smin(hd, cap(a, v(0.046, 0.028, 0.072), v(0.014, 0.026, 0.088), 0.005, 0.005), 0.016);
        // Parted slack mouth.
        let mouth_cut = ell(q - v(0.0, -0.054, 0.088), v(0.013, 0.0045, 0.015));
        hd = smax(hd, -mouth_cut, 0.005);
        upd(hd * 0.88, SK_BAR);

        // Wet matted hair cap hugging the cranium.
        let hb = ell(q - v(0.0, 0.036, -0.016), v(0.086, 0.101, 0.105));
        let cut = 0.050 - 0.40 * (0.072 - q.2).max(0.0);
        let n_hair = 0.008 * noise(v(q.0 * 95.0, q.1 * 28.0, q.2 * 60.0));
        let hair = smax(hb - n_hair + 0.003, (cut - q.1) * 0.82, 0.010);
        upd(hair * 0.82, HAIR_B);
    }

    best.0 *= b.scale;
    best
}

/// Evaluate all active drowned baraatis with fast bounding-sphere culling.
pub fn map_baraati(st: &St, p: V) -> (f32, u8, i16) {
    map_baraati_into(st, p, (1e9, 0, -1))
}

#[inline]
pub fn map_baraati_into(st: &St, p: V, mut best: (f32, u8, i16)) -> (f32, u8, i16) {
    let lane = &st.ep3_baraati;
    if !lane.active || lane.list.is_empty() { return best; }
    // A one-axis separation is a lower bound on Euclidean distance.
    // Pad for rounding and always evaluate inside spheres, even for negative hits.
    if let Some((lo, hi)) = lane.list[0].lane_box {
        let gap = best.0.max(0.) + 0.001;
        if p.0 < lo.0-gap || p.0 > hi.0+gap || p.1 < lo.1-gap || p.1 > hi.1+gap
            || p.2 < lo.2-gap || p.2 > hi.2+gap { return best; }
    }
    for (i, b) in lane.list.iter().enumerate() {
        let rad = b.radius;
        let delta = p - b.center;
        let limit = rad + best.0.max(0.) + 0.001;
        if delta.0.abs() > limit || delta.2.abs() > limit || delta.1.abs() > limit { continue; }
        let dc = delta.len();
        if dc > rad {
            let approx = (dc - rad).max(0.02);
            if approx < best.0 {
                best = (approx, SK_BAR, -(40 + i as i16));
            }
            continue;
        }
        let r = eval_baraati(st, b, p, i);
        if r.0 < best.0 {
            best = r;
        }
    }
    best
}

/// Shade drowned baraati and Young Dada materials.
pub fn material_baraati(st: &St, p: V, _n: V, m: u8, g: i16) -> Mat {
    let z = v(0.0, 0.0, 0.0);
    let actor = if g <= -40 { st.ep3_baraati.list.get((-40 - g) as usize) } else { None };
    let lp = actor.map(|b| to_local(b, p)).unwrap_or(p);

    match m {
        SK_BAR => {
            let f = fbm(lp * 28.0, 3);
            let mut a = v(0.115, 0.135, 0.148) * mix(0.76, 1.14, f);
            // Darken sunken eye sockets and parted mouth when on the head.
            if g <= -40 && lp.1 > 1.44 {
                let q = head_turn(lp - v(0.0, 1.56, 0.05), actor.map_or(0., |b| b.head_lead));
                let ax = q.0.abs();
                let eye_sock = ss(0.0185, 0.008, (v(ax, q.1, q.2) - v(0.032, 0.008, 0.087)).len());
                let mouth_dark = ss(0.014, 0.005, (q - v(0.0, -0.054, 0.086)).len())
                    * ss(0.008, 0.0025, (q.1 + 0.054).abs());
                a = mixv(a, v(0.022, 0.024, 0.028), sat(eye_sock * 0.90 + mouth_dark * 0.85));
            }
            Mat {
                a,
                ro: 0.22,
                sp: 0.04,
                e: z,
                sss: 0.12,
                refl: 0.08,
            }
        }
        BAR_KURTA => {
            let f = fbm(lp * 18.0, 3);
            let hem_wet = ss(0.95, 0.72, lp.1);
            let base = v(0.40, 0.41, 0.40) * mix(0.84, 1.10, f);
            Mat {
                a: base * mix(1.0, 0.45, hem_wet),
                ro: mix(0.72, 0.42, hem_wet),
                sp: mix(0.025, 0.05, hem_wet),
                e: z,
                sss: 0.06,
                refl: 0.0,
            }
        }
        BAR_DHOTI => {
            let f = fbm(lp * 16.0, 3);
            let mud = ss(0.42, 0.08, lp.1);
            let base = v(0.085, 0.082, 0.092) * mix(0.80, 1.15, f);
            Mat {
                a: mixv(base, v(0.025, 0.022, 0.024), mud * 0.78),
                ro: mix(0.76, 0.25, mud),
                sp: mix(0.02, 0.05, mud),
                e: z,
                sss: 0.04,
                refl: 0.0,
            }
        }
        BAR_SASH => {
            let sash_flip = if g <= -40 {
                let idx = (-g - 40) as usize;
                st.ep3_baraati
                    .list
                    .get(idx)
                    .map(|b| variant_params(b.variant).4)
                    .unwrap_or(1.0)
            } else {
                1.0
            };
            let s_d = sash_line(lp, sash_flip);
            let border = ss(0.036, 0.044, s_d);
            let weave = 0.88 + 0.16 * noise(lp * 180.0);
            let crimson = v(0.22, 0.018, 0.016) * weave;
            let gold = v(0.36, 0.24, 0.07) * mix(0.78, 1.12, noise(lp * 220.0));
            Mat {
                a: mixv(crimson, gold, border),
                ro: mix(0.62, 0.34, border),
                sp: mix(0.03, 0.26, border),
                e: z,
                sss: 0.08 * (1.0 - border),
                refl: 0.0,
            }
        }
        HAIR_YD => Mat {
            a: v(0.018, 0.015, 0.013),
            ro: 0.58,
            sp: 0.025,
            e: z,
            sss: 0.0,
            refl: 0.0,
        },
        _ => Mat {
            a: v(0.2, 0.2, 0.2),
            ro: 0.7,
            sp: 0.03,
            e: z,
            sss: 0.0,
            refl: 0.0,
        },
    }
}

/// Add Young Dada in flashback posture, reusing `scene::body` with `Who::Dada`,
/// upright younger stance, chalk-white right thumb, and red-and-gold wrist strip.
pub fn add_young_dada(st: &mut St, pos: V, yaw: f32) {
    let (sn, cs) = yaw.sin_cos();
    let f = v(sn, 0.0, cs).norm();
    let up = v(0.0, 1.0, 0.0);
    let side = f.cross(up).norm();

    let frame = st.t * 24.;
    let eyes = ss(448., 457., frame);
    let bow = ss(451., 470., frame) - 0.085 * ss(469., 477., frame);
    let shift = f * (0.026 * bow) - up * (0.009 * bow);

    // Right hand raised gently forward in chest-level frame so chalk thumb & wrist strip read clearly.
    let rh = Hand {
        pos: pos + up * (1.25 - 0.038 * bow) + side * 0.24 + f * 0.28 + shift,
        f: (f * 0.55 + up * 0.78 - side * 0.22).norm(),
        n: (-side * 0.65 - f * 0.70 + up * 0.25).norm(),
        curl: [0.18, 0.32, 0.42, 0.48, 0.54],
        spread: 0.08,
        thumb: 0.92,
    };
    let lh = Hand {
        pos: pos + up * 0.92 - side * 0.24 + f * 0.05,
        f: (v(0.0, -1.0, 0.0) + f * 0.14).norm(),
        n: side,
        curl: [0.25, 0.32, 0.38, 0.42, 0.48],
        spread: 0.05,
        thumb: 0.5,
    };

    let pose = Pose {
        who: Who::Dada,
        pelvis: pos + up * 0.91,
        chest: pos + up * 1.30 + f * 0.01 + shift * 0.62,
        side,
        hside: side,
        neck: pos + up * 1.49 + f * 0.012 + shift,
        head: pos + up * 1.63 + f * 0.024 + shift * 1.65,
        hf: (f + up * (0.04 - 0.31 * bow) + side * (0.065 * bow)).norm(),
        hu: up,
        hands: [rh, lh],
        epole: [
            (side * 0.19 - up * 0.82 - f * 0.48).norm(),
            (-side * 0.85 - up * 0.22 - f * 0.22).norm(),
        ],
        feet: [pos + side * 0.11 + up * 0.075, pos - side * 0.11 + up * 0.075],
        kpole: [f, f],
        footf: f,
        open: 0.68 - 0.12 * eyes,
        gaze: (f - up * (0.39 * eyes + 0.13 * bow) + side * (0.14 * eyes)).norm(),
        brow: 0.25,
        mouth: 0.04,
        skirt: false,
    };

    st.strip = true;
    st.ep3_young_dada = true;
    body(st, &pose);

    // Chalk-white right thumb mark (negative Part radius triggers chalk overlay in render.rs).
    let thumb_tip = St::thumb_tip(&rh, 1.0, true);
    st.parts.push(Part {
        p: thumb_tip,
        r: -0.036,
        c: v(0.0, 0.0, 0.0),
    });
}

/// Bride stitched-mouth overlay factor in `0..=1`.
/// When `st.ep3_stitch > 0.01`, evaluates 5 crisp thin vertical black stitch segments
/// across `x in [-0.024, 0.024]`, `y` around `-0.032`, `z` around `0.098` in `Who::Naale` head space.
pub fn stitch_overlay(st: &St, p: V) -> f32 {
    if st.ep3_stitch <= 0.01 || st.heads.is_empty() {
        return 0.0;
    }
    let mut best = 0.0f32;
    for h in &st.heads {
        if h.who != Who::Naale {
            continue;
        }
        let q = head_local(h, p);
        if (q.2 - 0.098).abs() > 0.022 || q.0.abs() > 0.032 || (q.1 + 0.032).abs() > 0.018 {
            continue;
        }
        for i in 0..5 {
            let sx = -0.024 + i as f32 * 0.012;
            let dx = (q.0 - sx).abs();
            let dy = (q.1 + 0.032).abs();
            let seg = ss(0.0018, 0.0007, dx) * ss(0.0085, 0.0055, dy);
            best = best.max(seg);
        }
    }
    best * sat(st.ep3_stitch)
}

/// Proof test states for `baraati` (`young == false`) and `young_dada` (`young == true`).
pub fn test_state(young: bool) -> St {
    let mut st = St::default();
    st.table = false;
    st.chair = false;
    st.mat_on = false;
    st.door = [0.0, 0.0];
    st.t = 1.4;
    st.dof = 0.0;

    if !young {
        // Proof: 12 drowned baraatis standing down the flooded Karnataka village lane.
        st.cam = v(-2.9, 1.38, 0.25);
        st.tgt = v(-7.8, 1.15, 0.0);
        st.fov = 46.0;
        st.focus = 4.9;
        st.inside = false;
        st.rain = 0.22;
        st.rain_t = 0.20;
        st.ep3_village.enabled = true;
        st.ep3_baraati.active = true;
        st.ep3_baraati.list = populate_lane(12);
        st.amb = v(0.014, 0.020, 0.032);
        st.exposure = 1.12;

        crate::ep3_village::add_lane_lights(&mut st);

        // Warm 1900 K foreground lantern key so nearest baraatis' faces, sashes & dhotis pop.
        st.lights.push(Light {
            p: v(-3.6, 1.85, -1.25),
            c: v(1.0, 0.48, 0.13) * 9.0,
            dir: v(-0.7, -0.35, 0.55).norm(),
            ci: -1.0,
            co: -2.0,
            soft: 5.0,
            fog: 0.0008,
            skip: 0.18,
        });
        // Cool soft front fill for drowned pale skin readability.
        st.lights.push(Light {
            p: v(-2.6, 2.1, 1.15),
            c: v(0.50, 0.68, 0.96) * 5.5,
            dir: v(-0.85, -0.25, -0.25).norm(),
            ci: -1.0,
            co: -2.0,
            soft: 6.0,
            fog: 0.0,
            skip: 0.25,
        });
        // Cool overhead rim separating silhouettes down the wet lane.
        st.lights.push(Light {
            p: v(-11.5, 5.5, 0.4),
            c: v(0.52, 0.72, 1.0) * 26.0,
            dir: v(0.25, -0.95, 0.0).norm(),
            ci: -1.0,
            co: -2.0,
            soft: 4.5,
            fog: 0.0,
            skip: 0.35,
        });
    } else {
        // Proof: Young Dada waist-up portrait with chalk thumb and red-and-gold wrist strip.
        st.cam = v(-0.20, 1.48, 1.38);
        st.tgt = v(0.0, 1.38, 0.0);
        st.fov = 38.0;
        st.focus = 1.40;
        st.inside = true;
        st.rain = 0.0;
        st.wet = 0.0;
        st.amb = v(0.007, 0.010, 0.016);
        st.exposure = 0.96;

        add_young_dada(&mut st, v(0.0, 0.0, 0.0), 0.0);

        // Warm 1900 K lantern key illuminating face, raised hand, chalk thumb & wrist strip.
        st.lights.push(Light {
            p: v(0.62, 1.56, 0.92),
            c: v(1.0, 0.48, 0.13) * 1.65,
            dir: v(-0.5, -0.15, -0.85).norm(),
            ci: -1.0,
            co: -2.0,
            soft: 6.0,
            fog: 0.0005,
            skip: 0.12,
        });
        // Cool indigo soft front-left fill so eye sockets and collar read cleanly.
        st.lights.push(Light {
            p: v(-0.95, 1.65, 1.05),
            c: v(0.40, 0.58, 0.95) * 0.45,
            dir: v(0.55, -0.18, -0.8).norm(),
            ci: -1.0,
            co: -2.0,
            soft: 7.0,
            fog: 0.0,
            skip: 0.15,
        });
        // Cool rim light separating shoulders and head from the dark room behind.
        st.lights.push(Light {
            p: v(-0.55, 2.02, -0.78),
            c: v(0.45, 0.65, 1.0) * 1.35,
            dir: v(0.4, -0.45, 0.8).norm(),
            ci: -1.0,
            co: -2.0,
            soft: 5.0,
            fog: 0.0,
            skip: 0.18,
        });
    }

    st
}

#[cfg(test)]
mod march_tests {
    use super::*;

    #[test]
    fn rank_turns_on_support_foot_then_closes_behind_dada() {
        let mut st = St::default();
        march_lane(&mut st, 984);
        assert!(st.ep3_baraati.active);
        let ranks = st.ep3_baraati.list.clone();
        assert_eq!(ranks.len(), 16);
        assert!(ranks.iter().all(|b| b.yaw.sin() > 0.95));
        for frame in 1116..=1130 {
            march_lane(&mut st, frame);
            for (i, b) in st.ep3_baraati.list.iter().enumerate() {
                let start = ranks[i];
                let sign = if i % 2 == 0 { -1. } else { 1. };
                let support = start.pos + v(start.yaw.cos()*sign*0.095, 0.04,
                    -start.yaw.sin()*sign*0.095) * start.scale;
                assert!((to_local(b, support) - b.ankles[i % 2]).len() < 1e-5);
            }
        }
        assert!(st.ep3_baraati.list.iter().all(|b| b.yaw.sin() < -0.99));
        for frame in 1131..=1217 {
            march_lane(&mut st, frame);
            let hero_x = -4.19 - procession_steps(frame)*0.56;
            assert!(st.ep3_baraati.list[0].lane_box.is_some());
            for (i,b) in st.ep3_baraati.list.iter().enumerate() {
                let dz = (b.pos.2 - 0.25).abs();
                assert!(b.pos.0 > hero_x || dz > 0.73);
                assert!((b.center-b.pos-v(0.,0.92*b.scale,0.)).len()<1e-5);
                if frame == 1217 {
                    assert!(b.pos.0 < ranks[i].pos.0 - 0.75);
                    assert!((dz - if i%4 < 2 { 0.55 } else { 1.30 }).abs() < 0.07);
                }
            }
        }
    }

    #[test]
    fn flames_die_from_far_to_near_even_when_sampling_out_of_order() {
        let mut st = St::default();
        let mut count = |frame| {
            march_lane(&mut st, frame);
            st.ep3_baraati.list.iter().filter(|b| b.lantern_lit > 0.05).count()
        };
        assert_eq!(count(1217), 0);
        let full = count(1194);
        let partial = count(1205);
        assert!(partial > 0 && partial < full);
        assert_eq!(count(1115), full);
    }
}

#[cfg(test)]
mod crowd_map_tests {
    use super::*;
    type Hit = (f32, u8, i16);

    fn reference(st: &St, p: V, mut best: Hit) -> Hit {
        if !st.ep3_baraati.active { return best; }
        for (i, b) in st.ep3_baraati.list.iter().enumerate() {
            let center = b.pos + v(0., 0.92 * b.scale, 0.);
            let rad = 1.25 * b.scale;
            let dc = (p - center).len();
            let hit = if dc > rad {
                ((dc - rad).max(0.02), SK_BAR, -(40 + i as i16))
            } else {
                eval_baraati(st, b, p, i)
            };
            if hit.0 < best.0 { best = hit; }
        }
        best
    }

    #[test]
    fn exact_crowd_hits_across_turn_stride_and_snuff() {
        let mut st = St::default();
        for frame in [336, 984, 1116, 1121, 1128, 1130, 1153, 1176, 1205, 1217] {
            if frame == 336 {
                st.ep3_baraati.active = true;
                st.ep3_baraati.list = populate_lane(16);
            } else {
                march_lane(&mut st, frame);
            }
            let compare = |p: V| {
                let raw = reference(&st, p, (1e9, 0, -1));
                assert_eq!(map_baraati(&st, p), raw);
                for d in [-0.03, 0., 0.02, 0.25, raw.0, raw.0 + 0.000001] {
                    let incumbent = (d, STONE, -7);
                    assert_eq!(map_baraati_into(&st, p, incumbent),
                        reference(&st, p, incumbent), "frame {frame}, point {p:?}, d {d}");
                }
            };
            let (lo, hi) = st.ep3_baraati.list[0].lane_box.unwrap();
            for b in &st.ep3_baraati.list {
                assert_eq!(b.yaw_sc, b.yaw.sin_cos());
                assert_eq!(b.lean_sc, b.lean.sin_cos());
                assert_eq!(b.inv_scale, 1.0 / b.scale.max(0.2));
                let c = b.pos + v(0., 0.92 * b.scale, 0.);
                let r = 1.25 * b.scale;
                assert!(lo.0 <= c.0-r && lo.1 <= c.1-r && lo.2 <= c.2-r);
                assert!(hi.0 >= c.0+r && hi.1 >= c.1+r && hi.2 >= c.2+r);
                compare(c);
                compare(c + v(0.16, 0.42, -0.11));
                for dx in [r-0.000001, r, r+0.000001, r+0.02] {
                    compare(c + v(dx, 0., 0.));
                }
            }
            for j in 0..64 {
                compare(v(-26. * hash(j, 2, 3), 5. * hash(j, 4, 5) - 1.,
                    9. * hash(j, 6, 7) - 4.5));
            }
        }
    }
}

#[cfg(test)]
mod dawn_follow_tests {
    use super::*;

    fn assert_vec_bits_eq(a: V, b: V) {
        assert_eq!(a.0.to_bits(), b.0.to_bits());
        assert_eq!(a.1.to_bits(), b.1.to_bits());
        assert_eq!(a.2.to_bits(), b.2.to_bits());
    }

    #[test]
    fn spawns_sixteen_snuffed_facing_neg_x_with_clear_aisle() {
        let mut st = St::default();
        follow_lane_dawn(&mut st, 1368, 1668);
        assert!(st.ep3_baraati.active);
        assert_eq!(st.ep3_baraati.list.len(), 16);
        assert!(st.ep3_baraati.list[0].lane_box.is_some());
        for (i, b) in st.ep3_baraati.list.iter().enumerate() {
            assert_eq!(b.lantern_lit, 0.0);
            assert!(b.yaw.sin() < -0.9999 && b.yaw.cos().abs() < 1e-4);
            if i % 4 < 2 {
                assert!(b.pos.2.abs() >= 0.55);
            }
        }
    }

    #[test]
    fn advances_along_neg_x_then_freezes_bit_identical() {
        let mut st = St::default();
        follow_lane_dawn(&mut st, 1368, 1668);
        let mut prev_front_x = [st.ep3_baraati.list[0].pos.0, st.ep3_baraati.list[1].pos.0];
        for fr in 1369..=1667 {
            follow_lane_dawn(&mut st, fr, 1668);
            let cur = [st.ep3_baraati.list[0].pos.0, st.ep3_baraati.list[1].pos.0];
            assert!(cur[0] < prev_front_x[0] && cur[1] < prev_front_x[1]);
            prev_front_x = cur;
        }
        assert!((prev_front_x[0] - (-8.50 + 0.055)).abs() < 0.02);

        follow_lane_dawn(&mut st, 1668, 1668);
        let frozen = st.ep3_baraati.list.clone();
        assert!(frozen[0].lane_box.is_some());
        for fr in [1700, 1760, 1811] {
            follow_lane_dawn(&mut st, fr, 1668);
            assert_eq!(st.ep3_baraati.list.len(), frozen.len());
            for (a, b) in frozen.iter().zip(st.ep3_baraati.list.iter()) {
                assert_vec_bits_eq(a.pos, b.pos);
                assert_eq!(a.yaw.to_bits(), b.yaw.to_bits());
                assert_eq!(a.swing.to_bits(), b.swing.to_bits());
                assert_eq!(a.lean.to_bits(), b.lean.to_bits());
                assert_vec_bits_eq(a.ankles[0], b.ankles[0]);
                assert_vec_bits_eq(a.ankles[1], b.ankles[1]);
                assert_eq!(b.lantern_lit, 0.0);
            }
        }
    }
}
