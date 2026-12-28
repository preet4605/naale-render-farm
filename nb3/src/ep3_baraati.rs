//! Episode 3 procedural SDF Drowned Baraatis, Young Dada flashback builder,
//! Bride stitched-mouth overlay helper, and proof test states.
use crate::m::*;
use crate::render::Mat;
use crate::scene::{body, c, head_local, mt::*, Group, Hand, Light, Part, Pose, St, Who};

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
    let (sn, cs) = b.yaw.sin_cos();
    q = v(q.0 * cs - q.2 * sn, q.1, q.0 * sn + q.2 * cs);
    if b.lean.abs() > 1e-4 {
        let (ls, lc) = b.lean.sin_cos();
        q = v(q.0, q.1 * lc + q.2 * ls, -q.1 * ls + q.2 * lc);
    }
    q * (1.0 / b.scale.max(0.2))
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
        out.push(Baraati {
            pos: v(x, -0.18, z),
            yaw,
            scale,
            variant,
            lean,
            arm_raise,
            lantern_lit,
        });
    }
    out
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
fn eval_baraati(st: &St, b: &Baraati, p: V, idx: usize) -> (f32, u8, i16) {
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
    let leg_l = cap(lp, v(-0.095, 0.04, -0.01), v(-0.092, 0.84, 0.00), 0.042, 0.072);
    let leg_r = cap(lp, v(0.095, 0.04, 0.01), v(0.092, 0.84, 0.00), 0.042, 0.072);
    let mut dhoti = smin(leg_l, leg_r, 0.085);
    // Straight wet-wrapped tapered drape from hip (y=0.86) down into the water (y=0.0).
    if lp.1 > -0.06 && lp.1 < 0.93 {
        let ang = lp.0.atan2(lp.2 + 1e-5);
        let t = sat(lp.1 / 0.86);
        let rx = mix(0.136, 0.144, t);
        let rz = mix(0.106, 0.112, t);
        let fold = 0.004 * (ang * 7.0 + lp.1 * 3.0).sin();
        let cyl_d = ((lp.0 / rx).hypot(lp.2 / rz) - 1.0) * 0.125 - fold;
        let drape = cyl_d.max(-lp.1).max(lp.1 - 0.87);
        dhoti = smin(dhoti, drape, 0.045);
    }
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

    let mut q = lp - head_c;
    // Apply subtle pivot_t turn toward doorway (+X / camera side).
    let pivot_yaw = st.ep3_baraati.pivot_t.clamp(0.0, 1.0) * 0.35;
    if pivot_yaw.abs() > 1e-4 {
        let (ps, pc) = pivot_yaw.sin_cos();
        q = v(q.0 * pc - q.2 * ps, q.1, q.0 * ps + q.2 * pc);
    }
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
    if !st.ep3_baraati.active || st.ep3_baraati.list.is_empty() {
        return (1e9, 0, -1);
    }
    let mut best = (1e9f32, 0u8, -1i16);
    for (i, b) in st.ep3_baraati.list.iter().enumerate() {
        let c = b.pos + v(0.0, 0.92 * b.scale, 0.0);
        let rad = 1.25 * b.scale;
        let dc = (p - c).len();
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
    let lp = if g <= -40 {
        let idx = (-g - 40) as usize;
        st.ep3_baraati.list.get(idx).map(|b| to_local(b, p)).unwrap_or(p)
    } else {
        p
    };

    match m {
        SK_BAR => {
            let f = fbm(lp * 28.0, 3);
            let mut a = v(0.115, 0.135, 0.148) * mix(0.76, 1.14, f);
            // Darken sunken eye sockets and parted mouth when on the head.
            if g <= -40 && lp.1 > 1.44 {
                let q = lp - v(0.0, 1.56, 0.05);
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

    // Right hand raised gently forward in chest-level frame so chalk thumb & wrist strip read clearly.
    let rh = Hand {
        pos: pos + up * 1.25 + side * 0.24 + f * 0.28,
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
        chest: pos + up * 1.30 + f * 0.01,
        side,
        hside: side,
        neck: pos + up * 1.49 + f * 0.012,
        head: pos + up * 1.63 + f * 0.024,
        hf: (f + up * 0.04).norm(),
        hu: up,
        hands: [rh, lh],
        epole: [
            (side * 0.85 - up * 0.42 - f * 0.22).norm(),
            (-side * 0.85 - up * 0.22 - f * 0.22).norm(),
        ],
        feet: [pos + side * 0.11 + up * 0.075, pos - side * 0.11 + up * 0.075],
        kpole: [f, f],
        footf: f,
        open: 0.68,
        gaze: f,
        brow: 0.25,
        mouth: 0.04,
        skirt: false,
    };

    st.strip = true;
    st.ep3_young_dada = true;
    body(st, &pose);

    // Smooth clavicle yoke and deltoid shoulder blend inside SHIRT_D capsule group,
    // tucked slightly behind the front chest plane so torso folds & placket stay clean.
    if let Some(idx) = st
        .groups
        .iter()
        .rposition(|g| g.mat == SHIRT_D && g.disp == 6)
    {
        let mut caps = st.groups[idx].caps.clone();
        caps.push(c(
            pose.chest + up * 0.094 - side * 0.145 - f * 0.022,
            pose.chest + up * 0.094 + side * 0.145 - f * 0.022,
            0.058,
            0.058,
        ));
        for s in [-1.0f32, 1.0] {
            caps.push(c(
                pose.chest + side * s * 0.175 + up * 0.072 - f * 0.018,
                pose.chest + side * s * 0.085 + up * 0.100 - f * 0.022,
                0.058,
                0.062,
            ));
        }
        st.groups[idx] = Group::new(caps, 0.038, SHIRT_D, 6, false);
    }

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
