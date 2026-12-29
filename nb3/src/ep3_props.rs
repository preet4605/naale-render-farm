//! Episode 3 hero props:
//! 1. Folded dark wedding invitation card + procedural chalk groom signature (smear/wipe)
//! 2. Red connecting ritual threads (catenary tension + snap)
//! 3. Framed private 4:3 kindergarten photo (glare-free bilinear RGB + sepia fallback)
//!    & worn pocket photo (fading Dada silhouette)
//! 4. Speaker phone call UI (`DADA` -> `+91 98••• •4210` + glowing green speaker badge)
//! 5. Wet drowned fingers reaching through the 3 cm door gap toward the iron latch
use crate::m::*;
use crate::render::{Assets, Mat, RgbTex};
use crate::scene::{mt::*, Light, St, DOOR_X};

const CHALK_C: V = v(0.80, 0.77, 0.70);

// Negative group IDs avoid colliding with st.groups (0..999), st.heads (1000..),
// and scene.rs built-in props (-1..-6).
const G_CARD: i16 = -30;
const G_THREAD: i16 = -31;
const G_PHOTO_FRAME: i16 = -32;
const G_POCKET_PHOTO: i16 = -33;
const G_CALL_UI: i16 = -34;
const G_WET_HANDS: i16 = -35;

#[derive(Clone, Default)]
pub struct Ep3Props {
    pub active: bool,
    /// `(origin, normal, up)` for the folded dark wedding invitation card (`0.13 x 0.18 x 0.004 m`).
    pub card: Option<(V, V, V)>,
    /// `0..1`: smears the first letter of the chalk groom signature.
    pub card_smear: f32,
    /// `0..1`: wipes the entire chalk signature off to a blank dark card.
    pub card_wipe: f32,
    /// Start/end pairs for red connecting ritual threads.
    pub threads: Vec<(V, V)>,
    /// `0.0` slack catenary sag -> `1.0` razor-taut straight line.
    pub thread_tension: f32,
    /// `0.0` intact -> `1.0` snapped/falling loose.
    pub thread_snap: f32,
    /// `(origin, normal, up, width)` for the framed private 4:3 kindergarten photo.
    pub photo_frame: Option<(V, V, V, f32)>,
    /// `(origin, normal, up)` for the worn printed Dada/Aarav pocket photo.
    pub pocket_photo: Option<(V, V, V)>,
    /// `0..1`: smoothly fades Dada's side/face away on the pocket photo.
    pub pocket_fade: f32,
    /// `(origin, normal, up)` for the speaker phone call UI.
    pub call_screen: Option<(V, V, V)>,
    /// `0.0` crisp `DADA` caller ID -> `1.0` unknown 10-digit number with green speaker icon.
    pub call_morph: f32,
    /// `0..1`: incoming-call pulse/ripple and `CALLING` badge.
    pub call_ring: f32,
    /// `0..1`: wet drowned fingers reaching through the 3 cm door gap toward the iron latch.
    pub wet_hands_door: f32,
}

/// Orthonormal local frame `(right, up, normal)` matching scene.rs conventions.
#[inline]
fn basis(n: V, up: V) -> (V, V, V) {
    let nn = n.norm();
    let u0 = up - nn * up.dot(nn);
    let uu = if u0.len() > 1e-4 {
        u0.norm()
    } else {
        let alt = if nn.1.abs() < 0.9 {
            v(0., 1., 0.)
        } else {
            v(1., 0., 0.)
        };
        (alt - nn * alt.dot(nn)).norm()
    };
    let rr = uu.cross(nn).norm();
    (rr, uu, nn)
}

#[inline]
fn to_local(p: V, o: V, n: V, up: V) -> V {
    let (r, u, nn) = basis(n, up);
    let q = p - o;
    v(q.dot(r), q.dot(u), q.dot(nn))
}

/// Distance from 2D point `(px, py)` to line segment `(ax, ay)-(bx, by)`.
#[inline]
fn seg2(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let h = sat((pax * bax + pay * bay) / (bax * bax + bay * bay).max(1e-9));
    let dx = pax - bax * h;
    let dy = pay - bay * h;
    (dx * dx + dy * dy).sqrt()
}

/// Distance to a 3D quadratic curve `c(t) = a + ba*t + dip*(4*t*(1-t))` using 2 Newton steps.
#[inline]
fn quad_curve_dist(p: V, a: V, b: V, dip: V) -> f32 {
    let ba = b - a;
    let mut t = sat((p - a).dot(ba) / ba.dot(ba).max(1e-9));
    for _ in 0..2 {
        let ct = a + ba * t + dip * (4.0 * t * (1.0 - t));
        let dc = ba + dip * (4.0 * (1.0 - 2.0 * t));
        let d2 = dip * (-8.0);
        let diff = ct - p;
        let f = diff.dot(dc);
        let df = dc.dot(dc) + diff.dot(d2);
        if df.abs() > 1e-6 {
            t = sat(t - f / df);
        }
    }
    let pt = a + ba * t + dip * (4.0 * t * (1.0 - t));
    (p - pt).len()
}

/// Inner `(iw, ih)` and outer `(hw, hh)` dimensions for the 4:3 framed photo.
#[inline]
fn photo_frame_dims(width: f32) -> (f32, f32, f32, f32) {
    let w = width.max(0.06);
    let border = (w * 0.085).clamp(0.010, 0.022);
    let iw = (w - 2.0 * border).max(0.04);
    let ih = iw * 0.75; // Exact 4:3 landscape aspect
    let hw = iw * 0.5 + border;
    let hh = ih * 0.5 + border;
    (iw, ih, hw, hh)
}

/// Gold trim bezel & decorative top ornament mask in card local `(x, y)` metres.
#[inline]
fn card_gold_mask(lx: f32, ly: f32) -> bool {
    let ax = lx.abs();
    let ay = ly.abs();
    // Outer rectangular gold foil bezel (inset ~7 mm from card edge)
    let on_outer_x = (ax - 0.056).abs() < 0.0018 && ay < 0.0828;
    let on_outer_y = (ay - 0.081).abs() < 0.0018 && ax < 0.0578;
    // Inner hairline gold border
    let on_inner_x = (ax - 0.0515).abs() < 0.0008 && ay < 0.0773;
    let on_inner_y = (ay - 0.0765).abs() < 0.0008 && ax < 0.0523;
    // Small diamond crest near top center (`ly = 0.057`)
    let dy = (ly - 0.057).abs();
    let diamond = (ax + dy - 0.0075).abs() < 0.0012;
    let dot = (ax * ax + dy * dy).sqrt() < 0.0020;
    on_outer_x || on_outer_y || on_inner_x || on_inner_y || diamond || dot
}

/// SDF for all enabled Episode 3 hero props.
pub fn map_props(st: &St, p: V) -> (f32, u8, i16) {
    let ep = &st.ep3_props;
    let mut best = (1e9f32, 0u8, -1i16);

    // 1. Folded Dark Wedding Invitation Card (0.13 m x 0.18 m x 0.004 m)
    if let Some((o, n, up)) = ep.card {
        let bd = (p - o).len() - 0.125;
        if bd < best.0 {
            if bd > 0.035 {
                best = (bd, CARD_PAPER, G_CARD);
            } else {
                let l = to_local(p, o, n, up);
                let mut d = rbx(l, v(0.065, 0.090, 0.0020), 0.0006);
                // Subtle folded spine crease along left edge (`l.0 ≈ -0.059`)
                d += 0.00035 * ss(0.0035, 0.0, (l.0 + 0.059).abs()) * ss(0.0, 0.0012, l.2);
                let is_gold = l.2 > 0.0010 && card_gold_mask(l.0, l.1);
                if is_gold {
                    d -= 0.00032; // Slightly embossed gold foil relief
                }
                if d < best.0 {
                    best = (d, if is_gold { CARD_GOLD } else { CARD_PAPER }, G_CARD);
                }
            }
        }
    }

    // 2. Red Connecting Ritual Threads (0.00095 m radius fine cotton mauli / snapped tabletop curls)
    if !ep.threads.is_empty() {
        let tension = sat(ep.thread_tension);
        let snap = sat(ep.thread_snap);
        let sag = (1.0 - tension) * 0.025;
        let rad = 0.00095;
        for &(a, b) in &ep.threads {
            let mid = (a + b) * 0.5;
            let half_len = (b - a).len() * 0.5;
            let drop_pad = sag + snap * 0.08 + 0.04;
            let bd = (p - (mid - v(0.0, drop_pad * 0.45, 0.0))).len() - (half_len + drop_pad);
            if bd >= best.0 {
                continue;
            }
            if bd > 0.05 {
                best = (bd, RED_THREAD, G_THREAD);
                continue;
            }
            let d = if snap <= 0.001 {
                let y_min = rad + 0.0008;
                let dip_y = -sag.min(((a.1 + b.1) * 0.5 - y_min).max(0.0));
                quad_curve_dist(p, a, b, v(0.0, dip_y, 0.0)) - rad
            } else {
                // Split and curl both loose halves laterally on top of the stone sill
                let dir = (b - a).norm();
                let side = v(-dir.2, 0.0, dir.0).norm();
                let mut tip_a = mixv(a, mid, 0.58 - 0.08 * snap) + side * (snap * 0.018);
                tip_a.1 = tip_a.1.max(rad + 0.0022);
                let mut tip_b = mixv(b, mid, 0.58 - 0.08 * snap) - side * (snap * 0.022);
                tip_b.1 = tip_b.1.max(rad + 0.0022);
                let dip_a = side * (snap * 0.016) + v(0.0, 0.0018, 0.0);
                let dip_b = -side * (snap * 0.018) + v(0.0, 0.0018, 0.0);
                let da = quad_curve_dist(p, a, tip_a, dip_a) - rad;
                let db = quad_curve_dist(p, b, tip_b, dip_b) - rad;
                da.min(db)
            };
            if d < best.0 {
                best = (d, RED_THREAD, G_THREAD);
            }
        }
    }

    // 3a. Framed Private 4:3 Kindergarten Photo
    if let Some((o, n, up, width)) = ep.photo_frame {
        let (iw, ih, hw, hh) = photo_frame_dims(width);
        let bound_r = (hw * hw + hh * hh + 0.015).sqrt();
        let bd = (p - o).len() - bound_r;
        if bd < best.0 {
            if bd > 0.045 {
                best = (bd, PHOTO_FRAME, G_PHOTO_FRAME);
            } else {
                let l = to_local(p, o, n, up);
                let hd = 0.010;
                let outer = rbx(l, v(hw, hh, hd), 0.0022);
                // Mitered front bevel opening
                let bevel = 0.0045 * sat((l.2 - 0.002) / 0.008);
                let recess = bx(
                    l - v(0.0, 0.0, 0.0085),
                    v(iw * 0.5 + bevel, ih * 0.5 + bevel, 0.0068),
                );
                let mut frame_d = smax(outer, -recess, 0.0012);
                // Compact rear easel leg so tabletop placement looks grounded
                let stand = cap(
                    l,
                    v(0.0, hh * 0.12, -hd),
                    v(0.0, -hh + 0.004, -hd - hh * 0.48),
                    0.0065,
                    0.0050,
                );
                frame_d = frame_d.min(stand);
                // Flat recessed 4:3 photo plane
                let img_d = bx(
                    l - v(0.0, 0.0, 0.0015),
                    v(iw * 0.5 + 0.0012, ih * 0.5 + 0.0012, 0.0010),
                );
                if img_d < frame_d && img_d < best.0 {
                    best = (img_d, PHOTO_IMG, G_PHOTO_FRAME);
                } else if frame_d < best.0 {
                    best = (frame_d, PHOTO_FRAME, G_PHOTO_FRAME);
                }
            }
        }
    }

    // 3b. Worn Printed Dada/Aarav Pocket Photo (0.072 x 0.092 m)
    if let Some((o, n, up)) = ep.pocket_photo {
        let bd = (p - o).len() - 0.072;
        if bd < best.0 {
            if bd > 0.03 {
                best = (bd, PHOTO_IMG, G_POCKET_PHOTO);
            } else {
                let l = to_local(p, o, n, up);
                // Slight worn curl toward corners
                let curl = 0.0014 * ((l.0 / 0.036).powi(2) + (l.1 / 0.046).powi(2));
                let d = rbx(v(l.0, l.1, l.2 - curl), v(0.036, 0.046, 0.0005), 0.00025);
                if d < best.0 {
                    best = (d, PHOTO_IMG, G_POCKET_PHOTO);
                }
            }
        }
    }

    // 4. Speaker Phone Call UI (slim smartphone body + emissive OLED call screen)
    if let Some((o, n, up)) = ep.call_screen {
        let bd = (p - o).len() - 0.098;
        if bd < best.0 {
            if bd > 0.035 {
                best = (bd, PHONE, G_CALL_UI);
            } else {
                let l = to_local(p, o, n, up);
                let d = rbx(l, v(0.036, 0.076, 0.0045), 0.0040);
                if d < best.0 {
                    let on_screen = l.2 > 0.0030 && l.0.abs() < 0.0332 && l.1.abs() < 0.0722;
                    best = (d, if on_screen { CALL_UI } else { PHONE }, G_CALL_UI);
                }
            }
        }
    }

    // 5. Wet Drowned Fingers Reaching Through 3 cm Door Gap Above Latch (B15)
    if ep.wet_hands_door > 0.001 {
        let reach = sat(ep.wet_hands_door);
        let center = v(DOOR_X + 0.05, 1.132, 0.02);
        let bd = (p - center).len() - 0.22;
        if bd < best.0 {
            if bd > 0.05 {
                best = (bd, SK_BAR, G_WET_HANDS);
            } else {
                let mut df = 1e9f32;
                let mut dn = 1e9f32;
                for i in 0..4 {
                    let fi = i as f32;
                    let len_s = [0.96, 1.10, 1.03, 0.84][i];
                    let y0 = 1.132 + (1.5 - fi) * 0.0220;
                    // Emerge above the latch bar (top y = 1.067) and curl downward smoothly without intersecting it
                    let p0 = v(DOOR_X - 0.055, y0, -0.004 + (fi - 1.5) * 0.002);
                    let p1 = v(
                        DOOR_X + mix(-0.015, 0.024, reach),
                        y0 + 0.002 * reach,
                        0.005 + 0.006 * reach,
                    );
                    let curl = ss(0.25, 1.0, reach);
                    let p2 = p1
                        + v(
                            0.025 * len_s * reach,
                            (-0.003 - 0.002 * fi) * curl,
                            0.028 * len_s * curl,
                        );
                    let p3 = p2
                        + v(
                            -0.006 * len_s * curl,
                            (-0.004 - 0.002 * fi) * curl,
                            0.026 * len_s * curl,
                        );
                    let r0 = 0.0080 * if i == 3 { 0.86 } else { 1.0 };
                    let r1 = r0 * 0.87;
                    let r2 = r0 * 0.74;
                    let r3 = r0 * 0.56;
                    let f_d = smin(
                        smin(cap(p, p0, p1, r0, r1), cap(p, p1, p2, r1, r2), 0.0050),
                        cap(p, p2, p3, r2, r3),
                        0.0042,
                    );
                    df = smin(df, f_d, 0.0035);
                    // Elongated dark drowned nail at each fingertip
                    let tip_dir = (p3 - p2).norm();
                    let na = p3 - tip_dir * 0.003 + v(0.0035, 0.002, -0.001);
                    let nb = p3 + tip_dir * (0.014 * len_s) + v(0.0045, 0.003, 0.0);
                    dn = dn.min(cap(p, na, nb, r3 * 0.65, r3 * 0.22));
                }
                if dn < df && dn < best.0 {
                    best = (dn, NAIL, G_WET_HANDS);
                } else if df < best.0 {
                    best = (df, SK_BAR, G_WET_HANDS);
                }
            }
        }
    }

    best
}

/// Bilinear sRGB -> linear (`powf(2.2)`) sampler for `RgbTex`.
fn sample_rgb_bilinear(tex: &RgbTex, u: f32, w: f32) -> V {
    if tex.w == 0 || tex.h == 0 {
        return v(0.0, 0.0, 0.0);
    }
    let u = u.clamp(0.0, 1.0);
    let w = w.clamp(0.0, 1.0);
    let x = (u * tex.w as f32 - 0.5).clamp(0.0, (tex.w - 1) as f32);
    let y = (w * tex.h as f32 - 0.5).clamp(0.0, (tex.h - 1) as f32);
    let i0 = x as usize;
    let j0 = y as usize;
    let i1 = (i0 + 1).min(tex.w - 1);
    let j1 = (j0 + 1).min(tex.h - 1);
    let fx = x - i0 as f32;
    let fy = y - j0 as f32;
    let fetch = |ix: usize, iy: usize| {
        let k = (iy * tex.w + ix) * 3;
        v(
            (tex.d[k] as f32 / 255.0).powf(2.2),
            (tex.d[k + 1] as f32 / 255.0).powf(2.2),
            (tex.d[k + 2] as f32 / 255.0).powf(2.2),
        )
    };
    let c00 = fetch(i0, j0);
    let c10 = fetch(i1, j0);
    let c01 = fetch(i0, j1);
    let c11 = fetch(i1, j1);
    mixv(mixv(c00, c10, fx), mixv(c01, c11, fx), fy)
}

/// Procedural chalk groom signature ("Dada") in card local UV `(u, w)` in `0..1`.
/// Returns chalk coverage in `0..1`, supporting `smear` (first letter) and `wipe` (full).
fn card_chalk_signature(u: f32, w: f32, smear: f32, wipe: f32) -> f32 {
    if u < 0.10 || u > 0.90 || w < 0.38 || w > 0.78 {
        return 0.0;
    }
    // Fine hand-tremor jitter for organic chalk strokes
    let jx = 0.0022 * (noise(v(u * 90.0, w * 90.0, 1.3)) - 0.5);
    let jy = 0.0022 * (noise(v(u * 90.0, w * 90.0, 4.7)) - 0.5);
    let pu = u + jx;
    let pw = w + jy;

    // First letter: bold handwritten 'D' in u=[0.18..0.34], w=[0.47..0.64]
    let mut d_first = 1e9f32;
    let first_segs: [(f32, f32, f32, f32); 6] = [
        (0.205, 0.470, 0.195, 0.635), // vertical stem
        (0.188, 0.475, 0.285, 0.478), // top bar
        (0.285, 0.478, 0.330, 0.515), // upper bowl
        (0.330, 0.515, 0.326, 0.585), // right bowl
        (0.326, 0.585, 0.275, 0.632), // lower bowl
        (0.275, 0.632, 0.195, 0.635), // bottom return
    ];
    for (ax, ay, bx, by) in first_segs {
        d_first = d_first.min(seg2(pu, pw, ax, ay, bx, by));
    }

    // Remaining letters: handwritten 'a d a' + underline flourish in u=[0.37..0.82]
    let mut d_rest = 1e9f32;
    let rest_segs: [(f32, f32, f32, f32); 18] = [
        // 'a' (0.37..0.48)
        (0.455, 0.535, 0.390, 0.542),
        (0.390, 0.542, 0.378, 0.595),
        (0.378, 0.595, 0.425, 0.625),
        (0.425, 0.625, 0.462, 0.575),
        (0.462, 0.535, 0.468, 0.628),
        // 'd' (0.51..0.64)
        (0.605, 0.542, 0.540, 0.545),
        (0.540, 0.545, 0.528, 0.598),
        (0.528, 0.598, 0.578, 0.626),
        (0.578, 0.626, 0.612, 0.585),
        (0.622, 0.468, 0.614, 0.628),
        // 'a' (0.67..0.79)
        (0.760, 0.538, 0.695, 0.544),
        (0.695, 0.544, 0.682, 0.596),
        (0.682, 0.596, 0.732, 0.625),
        (0.732, 0.625, 0.766, 0.576),
        (0.766, 0.538, 0.774, 0.626),
        // Signature underline flourish
        (0.240, 0.685, 0.520, 0.676),
        (0.520, 0.676, 0.790, 0.668),
        (0.774, 0.626, 0.812, 0.618),
    ];
    for (ax, ay, bx, by) in rest_segs {
        d_rest = d_rest.min(seg2(pu, pw, ax, ay, bx, by));
    }

    // Dry chalk texture grain along strokes
    let grain = mix(0.55, 1.15, noise(v(u * 240.0, w * 240.0, 2.7)))
        * mix(0.75, 1.10, noise(v(u * 65.0, w * 65.0, 8.1)));
    let mut k_first = ss(0.0125, 0.0042, d_first) * grain;
    let k_rest = ss(0.0115, 0.0038, d_rest) * grain;

    // Smear first letter rightward/downward with dusty thumb streak
    let smear = sat(smear);
    if smear > 0.001 {
        let sx = (u - (0.26 + smear * 0.06)) / (0.095 + smear * 0.075);
        let sy = (w - (0.555 + smear * 0.015)) / 0.088;
        let streak = ss(1.0, 0.15, (sx * sx + sy * sy).sqrt())
            * mix(0.35, 1.0, noise(v(u * 38.0, w * 145.0, 5.2)))
            * smear;
        k_first = k_first * (1.0 - smear * 0.78) + streak * 0.58;
    }

    let mut k = sat(k_first.max(k_rest));

    // Full chalk wipe sweeps across from left to right leaving blank dark card
    let wipe = sat(wipe);
    if wipe > 0.001 {
        let edge = mix(0.12, 0.96, wipe) + 0.045 * (noise(v(w * 24.0, 3.0, 1.0)) - 0.5);
        let wiped = ss(0.0, 0.06, edge - u);
        let ghost = ss(0.06, 0.0, (edge - u).abs()) * 0.22 * (1.0 - wipe)
            * noise(v(u * 90.0, w * 160.0, 9.4));
        k = k * (1.0 - wiped * 0.96) + ghost;
    }
    sat(k)
}

/// Clean warm sepia fallback portrait for the 4:3 framed kindergarten photo or pocket photo.
fn sepia_fallback_photo(u: f32, w: f32, pocket_fade: f32) -> V {
    let vig = ss(0.82, 0.22, ((u - 0.5).powi(2) + (w - 0.5).powi(2)).sqrt());
    let grain = mix(0.86, 1.12, noise(v(u * 180.0, w * 180.0, 6.2)));
    // Soft vintage sepia paper backdrop
    let mut col = mixv(v(0.12, 0.082, 0.052), v(0.34, 0.245, 0.155), vig) * grain;

    // Left figure: Dada (older man silhouette, u ≈ 0.34)
    let dada_head = ss(0.105, 0.070, ((u - 0.34) / 0.85).hypot(w - 0.36));
    let dada_body = ss(0.17, 0.11, ((u - 0.34) / 1.15).hypot((w - 0.78) * 0.55));
    let dada_sil = sat(dada_head.max(dada_body));

    // Right figure: young Aarav (child silhouette, u ≈ 0.65)
    let kid_head = ss(0.088, 0.058, ((u - 0.65) / 0.88).hypot(w - 0.48));
    let kid_body = ss(0.135, 0.085, ((u - 0.65) / 1.05).hypot((w - 0.82) * 0.60));
    let kid_sil = sat(kid_head.max(kid_body));

    let dada_vis = 1.0 - sat(pocket_fade);
    col = mixv(col, v(0.065, 0.042, 0.025) * grain, dada_sil * 0.75 * dada_vis);
    col = mixv(col, v(0.075, 0.048, 0.028) * grain, kid_sil * 0.75);

    // Warm facial highlight accents so silhouettes read as a real portrait
    let dada_face = ss(0.075, 0.020, (u - 0.34).hypot(w - 0.37)) * dada_vis;
    let kid_face = ss(0.060, 0.018, (u - 0.65).hypot(w - 0.49));
    col = mixv(col, v(0.32, 0.22, 0.13) * grain, (dada_face * 0.55).max(kid_face * 0.55));
    col
}

/// 5x7 bitmap glyph rows (bit 4 = leftmost pixel, bit 0 = rightmost pixel).
fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b01110, 0b10001, 0b00001, 0b00110, 0b00001, 0b10001, 0b01110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        '+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
        ':' => [0b00000, 0b00100, 0b00100, 0b00000, 0b00100, 0b00100, 0b00000],
        '•' => [0b00000, 0b00000, 0b01110, 0b01110, 0b01110, 0b00000, 0b00000],
        _ => [0; 7],
    }
}

/// Evaluates centered 5x7 bitmap text in screen UV `(u, w)` space.
fn draw_text_5x7(u: f32, w: f32, text: &str, cx: f32, cy: f32, cw: f32, ch: f32, gap: f32) -> f32 {
    let n = text.chars().count();
    if n == 0 {
        return 0.0;
    }
    let step = cw + gap;
    let total_w = n as f32 * step - gap;
    let x0 = cx - total_w * 0.5;
    let y0 = cy - ch * 0.5;
    if u < x0 || u >= x0 + total_w || w < y0 || w >= y0 + ch {
        return 0.0;
    }
    let rel_x = u - x0;
    let idx = (rel_x / step).floor() as usize;
    if idx >= n {
        return 0.0;
    }
    let lx = rel_x - idx as f32 * step;
    if lx >= cw {
        return 0.0;
    }
    let col = ((lx / cw) * 5.0).floor().clamp(0.0, 4.0) as usize;
    let row = (((w - y0) / ch) * 7.0).floor().clamp(0.0, 6.0) as usize;
    let ch_val = text.chars().nth(idx).unwrap_or(' ');
    let bits = glyph_5x7(ch_val)[row];
    if (bits >> (4 - col)) & 1 != 0 {
        1.0
    } else {
        0.0
    }
}

/// Samples albedo and specular params for `PHOTO_IMG`.
/// Only `G_PHOTO_FRAME` reads `photo_rgb`; `G_POCKET_PHOTO` always uses sepia fallback.
fn sample_photo_img_albedo(ep: &Ep3Props, photo_rgb: &RgbTex, p: V, g: i16) -> (V, f32, f32) {
    if g == G_POCKET_PHOTO {
        // Worn printed Dada/Aarav pocket photo with fading Dada side
        let mut a = v(0.46, 0.39, 0.30);
        if let Some((o, n, up)) = ep.pocket_photo {
            let l = to_local(p, o, n, up);
            let u = l.0 / 0.072 + 0.5;
            let w = 0.5 - l.1 / 0.092;
            let border = u < 0.07 || u > 0.93 || w < 0.06 || w > 0.94;
            let paper = v(0.56, 0.49, 0.38)
                * mix(0.88, 1.08, noise(v(u * 120.0, w * 120.0, 2.1)));
            if border {
                a = paper;
            } else {
                let iu = (u - 0.07) / 0.86;
                let iw = (w - 0.06) / 0.88;
                let base = sepia_fallback_photo(iu, iw, ep.pocket_fade);
                // Fade Dada's side (left half) smoothly to blank vintage paper
                let fade = sat(ep.pocket_fade);
                let edge = 0.52 + 0.07 * (noise(v(iw * 16.0, 4.0, 2.0)) - 0.5);
                let dada_mask = ss(edge + 0.08, edge - 0.10, iu) * fade;
                a = mixv(base, paper, dada_mask);
                // Worn diagonal pocket crease
                let crease = ss(0.018, 0.0, (iu * 0.7 + iw - 0.85).abs());
                a = mixv(a, paper * 1.05, crease * 0.32);
            }
        }
        (a, 0.72, 0.015)
    } else {
        // Framed 4:3 kindergarten photo (sharp, glare-free)
        let mut a = v(0.32, 0.25, 0.18);
        if g == G_PHOTO_FRAME {
            if let Some((o, n, up, width)) = ep.photo_frame {
                let (iw, ih, _, _) = photo_frame_dims(width);
                let l = to_local(p, o, n, up);
                let u = l.0 / iw + 0.5;
                let w = 0.5 - l.1 / ih;
                a = sample_rgb_bilinear(photo_rgb, u, w);
                // Subtle inner frame edge shadow
                let edge = ss(0.0, 0.025, u)
                    * ss(1.0, 0.975, u)
                    * ss(0.0, 0.030, w)
                    * ss(1.0, 0.970, w);
                a = a * mix(0.75, 1.0, edge);
            }
        }
        (a, 0.65, 0.01)
    }
}

/// Procedural materials for all Episode 3 hero props.
pub fn material_props(st: &St, ax: &Assets, p: V, _n: V, m: u8, g: i16) -> Mat {
    let z = v(0.0, 0.0, 0.0);
    let ep = &st.ep3_props;
    match m {
        CARD_PAPER => {
            let mut a = v(0.085, 0.022, 0.028);
            let mut ro = 0.88;
            let mut sp = 0.02;
            if let Some((o, n, up)) = ep.card {
                let l = to_local(p, o, n, up);
                let u = l.0 / 0.13 + 0.5;
                let w = 0.5 - l.1 / 0.18;
                // Cotton-rag dark cardstock texture
                let fiber = fbm(v(u * 42.0, w * 42.0, 1.7), 3);
                a = a * mix(0.80, 1.18, fiber);
                // Subtle printed antique-gold rule line beneath the groom signature slot
                if l.2 > 0.0 {
                    let rule = ss(0.0045, 0.0015, (w - 0.72).abs())
                        * ss(0.14, 0.18, u)
                        * ss(0.86, 0.82, u);
                    a = mixv(a, v(0.42, 0.30, 0.10), rule * 0.55);
                    // Procedural chalk groom signature
                    let k = card_chalk_signature(u, w, ep.card_smear, ep.card_wipe);
                    if k > 0.002 {
                        let gr = mix(0.82, 1.10, noise(v(u * 260.0, w * 260.0, 4.1)));
                        a = mixv(a, CHALK_C * gr, sat(k * 1.15));
                        ro = mix(ro, 0.96, k);
                        sp *= 1.0 - k;
                    }
                }
            }
            Mat { a, ro, sp, e: z, sss: 0.0, refl: 0.0 }
        }
        CARD_GOLD => {
            let shimmer = mix(0.86, 1.14, noise(p * 320.0));
            Mat {
                a: v(0.68, 0.48, 0.14) * shimmer,
                ro: 0.28,
                sp: 0.55,
                e: z,
                sss: 0.0,
                refl: 0.0,
            }
        }
        RED_THREAD => {
            // Subtle twisted cotton ply modulation along the thread
            let twist = 0.5 + 0.5 * (p.0 * 620.0 + p.1 * 620.0 + p.2 * 620.0).sin();
            let fine = noise(p * 420.0);
            let a = v(0.45, 0.025, 0.025) * mix(0.76, 1.18, twist * 0.65 + fine * 0.35);
            Mat { a, ro: 0.75, sp: 0.025, e: z, sss: 0.12, refl: 0.0 }
        }
        PHOTO_FRAME => {
            let grain = fbm(v(p.0 * 36.0, p.1 * 36.0, p.2 * 90.0), 3);
            let a = v(0.075, 0.035, 0.018) * mix(0.72, 1.24, grain);
            Mat { a, ro: 0.38, sp: 0.06, e: z, sss: 0.0, refl: 0.0 }
        }
        PHOTO_IMG => {
            let (a, ro, sp) = sample_photo_img_albedo(ep, &ax.photo_rgb, p, g);
            Mat { a, ro, sp, e: z, sss: 0.0, refl: 0.0 }
        }
        CALL_UI => {
            let mut e = v(0.010, 0.016, 0.026);
            if let Some((o, n, up)) = ep.call_screen {
                let l = to_local(p, o, n, up);
                let u = 0.5 + l.0 / 0.0664;
                let w = 0.5 - l.1 / 0.1444;
                let asp = 0.1444 / 0.0664; // ~2.175 screen height/width ratio
                // Dark OLED gradient backdrop
                e = mixv(v(0.018, 0.028, 0.045), v(0.006, 0.009, 0.015), sat(w));

                // Top circular contact avatar ring (u=0.50, w=0.14)
                let ad = (u - 0.50).hypot((w - 0.14) * asp);
                let av_ring = ss(0.115, 0.095, ad) * ss(0.078, 0.092, ad);
                let av_head = ss(0.036, 0.026, (u - 0.50).hypot((w - 0.125) * asp));
                let av_shld = ss(0.064, 0.048, (u - 0.50).hypot((w - 0.185) * asp))
                    * ss(0.105, 0.085, ad);
                e += v(0.28, 0.36, 0.48) * sat(av_ring + av_head + av_shld * 0.8);

                // Caller ID text: DADA (< 0.5) -> +91 98••• •4210 (>= 0.5)
                let morph = sat(ep.call_morph);
                let ring = sat(ep.call_ring);
                let pulse = if ring > 0.001 { 1.0 + 0.55 * (st.t * 18.0).sin().abs() * ring } else { 1.0 };
                if morph < 0.5 {
                    let t_dada = draw_text_5x7(u, w, "DADA", 0.50, 0.30, 0.135, 0.092, 0.032);
                    let sub_txt = if ring > 0.5 { "CALLING" } else { "SPEAKER" };
                    let t_sub = draw_text_5x7(u, w, sub_txt, 0.50, 0.405, 0.062, 0.040, 0.019);
                    e += v(1.85, 1.95, 2.05) * t_dada;
                    e += v(0.62, 1.05, 0.74) * t_sub;
                } else {
                    let t_lbl = draw_text_5x7(u, w, "UNKNOWN", 0.50, 0.255, 0.056, 0.034, 0.014);
                    let t_num = draw_text_5x7(
                        u,
                        w,
                        "+91 98••• •4210",
                        0.50,
                        0.335,
                        0.048,
                        0.042,
                        0.012,
                    );
                    let sub_txt = if ring > 0.5 { "CALLING" } else { "00:42" };
                    let t_sub = draw_text_5x7(u, w, sub_txt, 0.50, 0.415, 0.052, 0.032, 0.016);
                    e += v(0.55, 0.68, 0.82) * t_lbl;
                    e += v(1.75, 1.92, 2.10) * t_num;
                    e += v(0.45, 0.85, 0.58) * t_sub;
                }

                // Subtle glitch scanline right across the morph midpoint (0.42..0.58)
                let glitch = ss(0.08, 0.0, (morph - 0.5).abs());
                if glitch > 0.01 {
                    let bar = ss(0.75, 0.95, (w * 90.0 + st.t * 25.0).sin().abs());
                    e += v(0.35, 0.85, 0.65) * (bar * glitch * 0.5);
                }

                // Glowing green speaker badge (aspect-corrected circle at u=0.50, w=0.63)
                let sd = (u - 0.50).hypot((w - 0.63) * asp);
                let spk_bg = ss(0.165, 0.145, sd);
                let spk_halo = ss(0.23, 0.15, sd) * 0.35 * pulse;
                e = mixv(e, v(0.14, 1.35, 0.42), spk_bg) + v(0.08, 0.65, 0.22) * spk_halo;
                if ring > 0.001 {
                    let rr = 0.165 + 0.095 * (st.t * 3.0).fract();
                    let r_ring = ss(0.018, 0.004, (sd - rr).abs()) * (1.0 - (st.t * 3.0).fract()) * ring;
                    e += v(0.25, 1.65, 0.65) * r_ring;
                }

                // Crisp white speaker-cone + sound-wave icon inside the green badge
                let ix = u - 0.50;
                let iy = (w - 0.63) * asp;
                let body = bx(v(ix + 0.055, iy, 0.0), v(0.022, 0.026, 1.0));
                let cone = (-0.033 - ix)
                    .max(ix - 0.012)
                    .max(iy.abs() - (0.026 + (ix + 0.033).max(0.0) * 0.72));
                let icon_body = ss(0.005, -0.002, body.min(cone));
                let wr = (ix - 0.010).hypot(iy);
                let wave1 = ss(0.009, 0.003, (wr - 0.042).abs()) * ss(0.005, 0.025, ix);
                let wave2 = ss(0.009, 0.003, (wr - 0.072).abs()) * ss(0.015, 0.035, ix);
                let icon = sat(icon_body.max(wave1).max(wave2));
                e = mixv(e, v(2.1, 2.2, 2.15), icon * spk_bg);

                // Red end-call button at bottom center (u=0.50, w=0.84)
                let ed = (u - 0.50).hypot((w - 0.84) * asp);
                let end_bg = ss(0.125, 0.108, ed);
                let end_bar = ss(0.014, 0.006, (w - 0.84).abs() * asp) * ss(0.055, 0.045, (u - 0.50).abs());
                e = mixv(e, v(1.15, 0.14, 0.12), end_bg);
                e = mixv(e, v(2.0, 2.0, 2.0), end_bar * end_bg);
            }
            Mat { a: v(0.008, 0.010, 0.014), ro: 0.10, sp: 0.05, e, sss: 0.0, refl: 0.0 }
        }
        _ => Mat { a: v(0.2, 0.2, 0.2), ro: 0.7, sp: 0.04, e: z, sss: 0.0, refl: 0.0 },
    }
}

/// Tabletop showcase on the sheltered stone sill in warm 1900 K lantern light + soft readable fill:
/// folded wedding invitation card with chalk signature, taut red ritual threads, framed 4:3
/// kindergarten photo beside it, worn pocket photo peeking under the card, and speaker phone showing `DADA`.
pub fn test_state() -> St {
    let mut st = St::default();
    st.table = false;
    st.chair = false;
    st.mat_on = false;
    st.clock_on = false;
    st.rain = 0.0;
    st.inside = true;
    st.exposure = 1.15;
    st.amb = v(0.018, 0.015, 0.016);

    // 9:16 portrait showcase framing (`540x960`), razor sharp
    st.cam = v(0.0, 0.44, -0.98);
    st.tgt = v(0.0, 0.10, -1.64);
    st.fov = 44.0;
    st.dof = 0.0;
    st.focus = (st.tgt - st.cam).len();

    // Warm 1900 K brass lantern just off-left + soft readable fill
    st.lantern = Some(v(-0.34, 0.0, -1.68));
    st.lit = 1.0;
    st.lights.push(Light {
        p: v(-0.34, 0.22, -1.56),
        c: v(1.0, 0.48, 0.16) * 0.58,
        dir: v(0.0, 1.0, 0.0),
        ci: 0.0,
        co: -2.0,
        soft: 14.0,
        fog: 0.0025,
        skip: 0.10,
    });
    st.lights.push(Light {
        p: v(0.32, 0.58, -1.12),
        c: v(0.92, 0.84, 0.76) * 0.28,
        dir: v(0.0, 1.0, 0.0),
        ci: 0.0,
        co: -2.0,
        soft: 10.0,
        fog: 0.0,
        skip: 0.05,
    });
    st.lights.push(Light {
        p: v(0.45, 0.42, -2.02),
        c: v(0.38, 0.54, 0.88) * 0.11,
        dir: v(0.0, 1.0, 0.0),
        ci: 0.0,
        co: -2.0,
        soft: 12.0,
        fog: 0.0,
        skip: 0.05,
    });

    // Enable Episode 3 showcase props
    st.ep3_props.active = true;
    // Upper center: Framed 4:3 Kindergarten Photo resting upright on stone
    st.ep3_props.photo_frame = Some((
        v(0.0, 0.088, -1.78),
        v(0.0, 0.24, 0.97).norm(),
        v(0.0, 1.0, 0.0),
        0.22,
    ));
    // Lower left: Folded Dark Wedding Invitation Card lying flat on stone with crisp chalk signature
    st.ep3_props.card = Some((
        v(-0.068, 0.0032, -1.53),
        v(0.0, 1.0, 0.0),
        v(0.06, 0.0, -0.998).norm(),
    ));
    st.ep3_props.card_smear = 0.0;
    st.ep3_props.card_wipe = 0.0;
    // Peeking slightly beneath the wedding card's lower-left edge: worn pocket photo
    st.ep3_props.pocket_photo = Some((
        v(-0.115, 0.0008, -1.45),
        v(0.0, 1.0, 0.0),
        v(-0.25, 0.0, -0.968).norm(),
    ));
    st.ep3_props.pocket_fade = 0.25;
    // Lower right: Speaker Phone lying flat showing crisp `DADA` caller ID + glowing green speaker badge
    st.ep3_props.call_screen = Some((
        v(0.078, 0.0046, -1.53),
        v(0.0, 1.0, 0.0),
        v(-0.05, 0.0, -0.998).norm(),
    ));
    st.ep3_props.call_morph = 0.0;
    // Fine crimson ritual threads anchored flush to prop edges on top of the stone sill
    st.ep3_props.threads = vec![
        (v(-0.092, 0.007, -1.770), v(-0.080, 0.0055, -1.618)),
        (v(-0.004, 0.0050, -1.525), v(0.042, 0.0055, -1.525)),
    ];
    st.ep3_props.thread_tension = 0.88;
    st.ep3_props.thread_snap = 0.0;
    st.ep3_props.wet_hands_door = 0.0;

    st
}

/// Secondary hero-prop drama states on the same 540x960 tabletop showcase as `test_state`:
/// B12 smeared groom initial (`D` gone, `ada` intact), almost-erased Dada pocket photo,
/// morphed unknown caller ID, and slack snapped crimson threads hanging clear of the stone sill.
pub fn test_state_alt() -> St {
    let mut st = test_state();

    // Smeared chalk groom signature: first letter 'D' thumbed away, 'ada' still readable
    st.ep3_props.card_smear = 0.85;
    st.ep3_props.card_wipe = 0.0;

    // Dada's side of the worn pocket photo almost completely faded to blank paper
    st.ep3_props.pocket_fade = 0.90;

    // Caller ID morphed to the unknown +91 98••• •4210 number (no DADA)
    st.ep3_props.call_morph = 1.0;

    // Snapped ritual threads using the same tabletop prop-edge anchors, coiled on the stone sill
    st.ep3_props.threads = vec![
        (v(-0.092, 0.007, -1.770), v(-0.080, 0.0055, -1.618)),
        (v(-0.004, 0.0050, -1.525), v(0.042, 0.0055, -1.525)),
    ];
    st.ep3_props.thread_tension = 0.25;
    st.ep3_props.thread_snap = 0.72;
    st.ep3_props.wet_hands_door = 0.0;

    st
}

/// B15 door-gap showcase: wet drowned fingers and dark nails creeping through the Part 2
/// blue-green door crack at `DOOR_X` toward the iron latch, in cool cyan crack light + warm key.
pub fn test_state_door_hands() -> St {
    let mut st = St::default();
    st.table = false;
    st.chair = false;
    st.mat_on = false;
    st.clock_on = false;
    st.rain = 0.0;
    st.inside = true;
    st.exposure = 1.00;
    st.amb = v(0.008, 0.014, 0.026);

    // Part 2 house door closed (3 cm crack), full cyan crack glow
    st.house2 = 1.0;
    st.door = [0.0, 0.0];
    st.latch = 0.0;
    st.breath = 0.0;

    // 9:16 close-up from room side on the crack, creeping fingers and iron latch
    st.cam = v(-1.72, 1.18, -0.28);
    st.tgt = v(-2.255, 1.10, 0.02);
    st.fov = 32.0;
    st.dof = 0.0;
    st.focus = (st.tgt - st.cam).len();

    // Cool cyan-blue crack light + warm 1900 K key so wet skin and dark nails read clearly
    st.lit = 1.0;
    st.lights.push(Light {
        p: v(DOOR_X + 0.02, 1.12, 0.0),
        c: v(0.018, 0.068, 0.135),
        dir: v(0.0, 1.0, 0.0),
        ci: 0.0,
        co: -2.0,
        soft: 8.0,
        fog: 0.0015,
        skip: 0.02,
    });
    st.lights.push(Light {
        p: v(-1.70, 1.28, -0.28),
        c: v(1.0, 0.48, 0.14) * 0.16,
        dir: v(0.0, 1.0, 0.0),
        ci: 0.0,
        co: -2.0,
        soft: 12.0,
        fog: 0.0015,
        skip: 0.04,
    });
    st.lights.push(Light {
        p: v(-1.88, 1.04, 0.34),
        c: v(0.28, 0.52, 0.90) * 0.11,
        dir: v(0.0, 1.0, 0.0),
        ci: 0.0,
        co: -2.0,
        soft: 10.0,
        fog: 0.0,
        skip: 0.05,
    });

    st.ep3_props.active = true;
    st.ep3_props.wet_hands_door = 1.0;

    st
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tex_2x2() -> RgbTex {
        // top-left: red, top-right: green, bottom-left: blue, bottom-right: white
        RgbTex {
            w: 2,
            h: 2,
            d: vec![
                255, 0, 0, 0, 255, 0,
                0, 0, 255, 255, 255, 255,
            ],
        }
    }

    fn tex_solid(r: u8, g: u8, b: u8) -> RgbTex {
        RgbTex { w: 2, h: 2, d: vec![r, g, b].repeat(4) }
    }

    #[test]
    fn photo_frame_uses_rgb_tex_top_up_4_3() {
        let width = 0.24;
        let (iw, ih, _, _) = photo_frame_dims(width);
        assert!((ih / iw - 0.75).abs() < 1e-5, "frame must stay 4:3");

        let mut ep = Ep3Props::default();
        ep.photo_frame = Some((v(0.0, 0.0, 0.0), v(0.0, 0.0, 1.0), v(0.0, 1.0, 0.0), width));
        let tex = tex_2x2();

        // Top-left (local x < 0, y > 0 -> u ~ 0.25, w ~ 0.25) must be red (not flipped vertically)
        let (tl, _, _) = sample_photo_img_albedo(&ep, &tex, v(-iw * 0.25, ih * 0.25, 0.0), G_PHOTO_FRAME);
        assert!(tl.0 > tl.2 * 4.0 && tl.0 > tl.1 * 4.0, "expected red top-left, got {tl:?}");

        // Bottom-left (local x < 0, y < 0 -> u ~ 0.25, w ~ 0.75) must be blue
        let (bl, _, _) = sample_photo_img_albedo(&ep, &tex, v(-iw * 0.25, -ih * 0.25, 0.0), G_PHOTO_FRAME);
        assert!(bl.2 > bl.0 * 4.0 && bl.2 > bl.1 * 4.0, "expected blue bottom-left, got {bl:?}");
    }

    #[test]
    fn pocket_photo_ignores_loaded_photo_rgb() {
        let mut ep = Ep3Props::default();
        ep.pocket_photo = Some((v(0.0, 0.0, 0.0), v(0.0, 0.0, 1.0), v(0.0, 1.0, 0.0)));
        let tex_a = tex_solid(255, 0, 255);
        let tex_b = tex_solid(0, 0, 0);

        for fade in [0.0f32, 0.85] {
            ep.pocket_fade = fade;
            let p = v(-0.011, 0.010, 0.0); // Dada's left half inside border
            let (ca, _, _) = sample_photo_img_albedo(&ep, &tex_a, p, G_POCKET_PHOTO);
            let (cb, _, _) = sample_photo_img_albedo(&ep, &tex_b, p, G_POCKET_PHOTO);
            assert_eq!((ca.0, ca.1, ca.2), (cb.0, cb.1, cb.2), "pocket photo must ignore photo_rgb");
        }
        ep.pocket_fade = 0.0;
        let (f0, _, _) = sample_photo_img_albedo(&ep, &tex_a, v(-0.011, 0.010, 0.0), G_POCKET_PHOTO);
        ep.pocket_fade = 0.90;
        let (f1, _, _) = sample_photo_img_albedo(&ep, &tex_a, v(-0.011, 0.010, 0.0), G_POCKET_PHOTO);
        assert!((f1.0 - f0.0).abs() > 0.05, "pocket_fade must fade Dada side");
    }

    #[test]
    fn non_photo_frame_group_ignores_photo_rgb() {
        let mut ep = Ep3Props::default();
        ep.photo_frame = Some((v(0.0, 0.0, 0.0), v(0.0, 0.0, 1.0), v(0.0, 1.0, 0.0), 0.24));
        let (c, _, _) = sample_photo_img_albedo(&ep, &tex_solid(0, 255, 255), v(0.0, 0.0, 0.0), G_CARD);
        assert!((c.0 - 0.32).abs() < 1e-5 && (c.1 - 0.25).abs() < 1e-5 && (c.2 - 0.18).abs() < 1e-5);
    }

    #[test]
    fn b14_photo_frame_boundaries() {
        let s851 = crate::shots::state(851);
        let s852 = crate::shots::state(852);
        let s905 = crate::shots::state(905);
        let s906 = crate::shots::state(906);
        assert!(s851.ep3_props.photo_frame.is_none());
        assert!(s852.ep3_props.photo_frame.is_some() && s852.ep3_props.pocket_photo.is_none());
        assert!(s905.ep3_props.photo_frame.is_some() && s905.ep3_props.pocket_photo.is_none());
        assert!(s906.ep3_props.photo_frame.is_none());
    }
}
