//! Ant-Man hero SDF model, pose builder, materials, and damage.
use crate::engine::Mat;
use crate::m::*;

pub const RED: u8 = 100;
pub const GUN: u8 = 101;
pub const SUIT: u8 = 102;
pub const SILVER: u8 = 103;
pub const LENS: u8 = 104;
pub const VIAL: u8 = 105;
pub const GLASS: u8 = 106;
pub const RUBBER: u8 = 107;

#[derive(Clone, Copy, Debug)]
pub struct Cap {
    pub a: V,
    pub b: V,
    pub ra: f32,
    pub rb: f32,
    pub ba: V,
    pub iv: f32,
}

pub fn cap_new(a: V, b: V, ra: f32, rb: f32) -> Cap {
    let ba = b - a;
    Cap {
        a,
        b,
        ra,
        rb,
        ba,
        iv: 1. / ba.dot(ba).max(1e-9),
    }
}

#[inline(always)]
pub fn cap_d(p: V, c: &Cap) -> f32 {
    let pa = p - c.a;
    let h = sat(pa.dot(c.ba) * c.iv);
    (pa - c.ba * h).len() - mix(c.ra, c.rb, h)
}

#[derive(Clone, Debug)]
pub struct Group {
    pub c: V,
    pub r: f32,
    pub caps: Vec<(Cap, u8)>,
    pub k: f32,
}

impl Group {
    pub fn new(caps: Vec<(Cap, u8)>, k: f32) -> Self {
        let mut lo = v(1e9, 1e9, 1e9);
        let mut hi = -lo;
        for (c, _) in &caps {
            for (pt, rad) in [(c.a, c.ra), (c.b, c.rb)] {
                lo = v(
                    lo.0.min(pt.0 - rad),
                    lo.1.min(pt.1 - rad),
                    lo.2.min(pt.2 - rad),
                );
                hi = v(
                    hi.0.max(pt.0 + rad),
                    hi.1.max(pt.1 + rad),
                    hi.2.max(pt.2 + rad),
                );
            }
        }
        let c = (lo + hi) * 0.5;
        let r = (hi - c).len() + k + 0.02;
        Self { c, r, caps, k }
    }

    #[inline(always)]
    pub fn map(&self, p: V, cur: f32) -> Option<(f32, u8)> {
        let bd = (p - self.c).len() - self.r;
        if bd >= cur {
            return None;
        }
        if bd > 0.15 {
            return Some((bd, self.caps.first().map(|x| x.1).unwrap_or(SUIT)));
        }
        let mut d = 1e9f32;
        let mut m = SUIT;
        for (c, cm) in &self.caps {
            let cd = cap_d(p, c);
            if self.k > 0.0001 {
                if cd < d {
                    m = *cm;
                }
                d = smin(d, cd, self.k);
            } else if cd < d {
                d = cd;
                m = *cm;
            }
        }
        Some((d, m))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Hand {
    pub pos: V,
    pub f: V,
    pub n: V,
    pub curl: [f32; 5],
    pub spread: f32,
    pub thumb: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub pelvis: V,
    pub chest: V,
    pub head: V,
    pub hf: V,
    pub hu: V,
    pub side: V,
    pub hands: [Hand; 2],
    pub epole: [V; 2],
    pub feet: [V; 2],
    pub kpole: [V; 2],
    pub footf: [V; 2],
}

/// Local orthonormal frame where x = right, y = up, z = forward.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub o: V,
    pub x: V,
    pub y: V,
    pub z: V,
}

impl Frame {
    pub fn new(o: V, forward: V, up_hint: V) -> Self {
        let z = forward.norm();
        let y = (up_hint - z * up_hint.dot(z)).norm();
        let x = z.cross(y).norm(); // character's right
        Self { o, x, y, z }
    }

    #[inline(always)]
    pub fn to_local(&self, p: V) -> V {
        let q = p - self.o;
        v(q.dot(self.x), q.dot(self.y), q.dot(self.z))
    }

    #[inline(always)]
    pub fn to_world(&self, l: V) -> V {
        self.o + self.x * l.0 + self.y * l.1 + self.z * l.2
    }
}

/// Relaxed standing pose at floor point `o` facing `f`. Total height ~1.80 m.
pub fn stand(o: V, f: V) -> Pose {
    let f = v(f.0, 0., f.2).norm();
    let up = v(0., 1., 0.);
    let side = f.cross(up).norm(); // his right

    let pelvis = o + up * 0.945;
    let chest = o + up * 1.385;
    let head = o + up * 1.655;

    let sh_w = 0.195;
    let hip_w = 0.095;
    // Slight relaxed arm hang with elbows softly bent back and slightly out
    let hands = [0, 1].map(|i| {
        let s = if i == 0 { 1. } else { -1. };
        let wrist = pelvis + side * (s * (sh_w + 0.065)) + up * (-0.06) + f * 0.04;
        // Fingers hang down and slightly forward; palm faces inward toward thigh
        Hand {
            pos: wrist,
            f: (up * -0.96 + f * 0.28).norm(),
            n: (-side * s + f * 0.15).norm(),
            curl: [0.22, 0.28, 0.34, 0.40, 0.46],
            spread: 0.045,
            thumb: 0.35,
        }
    });
    let epole = [0, 1].map(|i| {
        let s = if i == 0 { 1. } else { -1. };
        (-f + side * (s * 0.35) + up * 0.1).norm()
    });
    // Ankle centres at y = 0.085 so boots + 0.025 sole rest cleanly at y = 0
    let feet = [0, 1].map(|i| {
        let s = if i == 0 { 1. } else { -1. };
        o + side * (s * (hip_w + 0.02)) + up * 0.085 + f * (if i == 0 { 0.015 } else { -0.015 })
    });
    let kpole = [f, f];
    let footf = [
        (f + side * 0.08).norm(),
        (f - side * 0.08).norm(),
    ];

    Pose {
        pelvis,
        chest,
        head,
        hf: f,
        hu: up,
        side,
        hands,
        epole,
        feet,
        kpole,
        footf,
    }
}

/// Port of `St::hand` from naale-baa/film/src/scene.rs without nails, radii x1.12.
pub fn glove(h: &Hand, right: bool) -> Vec<(Cap, u8)> {
    let f = h.f.norm();
    let n = (h.n - f * h.n.dot(f)).norm();
    let mut sd = f.cross(n);
    if !right {
        sd = -sd;
    }
    // sd points toward the thumb
    let s = 1.0f32;
    let rf = 1.12f32;
    let w = h.pos;
    let mut cs = vec![];

    // Palm base & wrist
    cs.push((cap_new(w - f * 0.032 * s, w + f * 0.052 * s, 0.0185 * rf, 0.018 * rf), SUIT));

    for i in 0..4 {
        let o = (1.5 - i as f32) * 0.0205 * s;
        let base = w + f * (0.088 - [0.004, 0., 0.003, 0.012][i]) * s + sd * o;
        cs.push((
            cap_new(w + sd * o * 0.6 + f * 0.012 * s, base, 0.0135 * s * rf, 0.0108 * s * rf),
            SUIT,
        ));
        let a0 = (1.5 - i as f32) * h.spread;
        let cu = h.curl[i + 1];
        let l = [0.040, 0.045, 0.042, 0.033][i] * s;
        let mut d = (f + sd * a0).norm();
        let ax = d.cross(n).norm();
        let mut p = base;
        let mut r = 0.0092 * s * rf;
        for k in 0..3 {
            d = d.rot(ax, cu * [0.75, 1.05, 0.7][k]);
            let ll = l * [1., 0.66, 0.52][k];
            let q = p + d * ll;
            let r2 = r * 0.9;
            let mat = if k == 0 { GUN } else { SUIT };
            cs.push((cap_new(p, q, r * 1.08, r2), mat));
            p = q;
            r = r2;
        }
    }

    // Thumb
    let tb = w + f * 0.022 * s + sd * 0.026 * s;
    let td = (f * mix(0.75, 1.0, h.thumb) + sd * mix(0.75, 0.12, h.thumb) + n * 0.28).norm();
    let m1 = tb + td * 0.040 * s;
    let ax = td.cross(n).norm();
    let d2 = (td + f * 0.35).norm().rot(ax, h.curl[0] * 0.6);
    let m2 = m1 + d2 * 0.034 * s;
    let d3 = d2.rot(ax, h.curl[0] * 0.8);
    let m3 = m2 + d3 * 0.026 * s;
    cs.push((cap_new(w + f * 0.01 * s, tb, 0.017 * s * rf, 0.0165 * s * rf), SUIT));
    cs.push((cap_new(tb, m1, 0.0165 * s * rf, 0.0125 * s * rf), SUIT));
    cs.push((cap_new(m1, m2, 0.0122 * s * rf, 0.0112 * s * rf), SUIT));
    cs.push((cap_new(m2, m3, 0.0116 * s * rf, 0.0104 * s * rf), SUIT));

    // RED plate over the back of the hand (-n side)
    let back_c = w + f * 0.050 * s - n * 0.016 * s;
    cs.push((cap_new(back_c - sd * 0.022 - f * 0.015, back_c + sd * 0.022 - f * 0.015, 0.009, 0.009), RED));
    cs.push((cap_new(back_c - sd * 0.024 + f * 0.015, back_c + sd * 0.024 + f * 0.015, 0.009, 0.009), RED));

    // GUN knuckle bar across the back of the knuckles
    let kn_a = w + f * 0.082 * s + sd * 0.034 * s - n * 0.011 * s;
    let kn_b = w + f * 0.072 * s - sd * 0.034 * s - n * 0.011 * s;
    cs.push((cap_new(kn_a, kn_b, 0.0105, 0.0095), GUN));

    cs
}

/// 7 jagged crack lines radiating from local (0.035, 0.010) on the front of the helmet.
fn helmet_crack(q: V) -> f32 {
    if q.2 < 0.03 {
        return 0.;
    }
    let origin = v(0.035, 0.010, 0.);
    let p = v(q.0, q.1, 0.) - origin;
    let r = (p.0 * p.0 + p.1 * p.1).sqrt();
    if r > 0.14 {
        return 0.;
    }
    let mut hit = 0.0f32;
    for i in 0..7 {
        let base_ang = (i as f32 / 7.0) * std::f32::consts::TAU + 0.35 + (hash(i, 11, 3) - 0.5) * 0.35;
        let len = 0.045 + 0.065 * hash(i, 17, 5);
        let dir = v(base_ang.cos(), base_ang.sin(), 0.);
        let perp = v(-dir.1, dir.0, 0.);
        let t = p.dot(dir);
        if t < 0. || t > len {
            continue;
        }
        // Jagged offset along the crack line
        let tri = |x: f32| (2. * (x - x.floor()) - 1.).abs() * 2. - 1.;
        let jag = 0.0048 * tri(t * 36. + i as f32 * 0.37) + 0.0020 * tri(t * 88. + i as f32 * 0.71);
        let dist = (p.dot(perp) - jag).abs();
        let hw = 0.0012 * (1. - 0.35 * (t / len));
        hit = hit.max(ss(hw * 1.4, hw * 0.4, dist));
    }
    hit
}

#[derive(Clone, Debug)]
struct Boot {
    f: Frame, // origin at heel/sole centre y=0, z forward
}

impl Boot {
    fn map(&self, p: V) -> (f32, u8) {
        let q = self.f.to_local(p);
        let bd = (q - v(0., 0.05, 0.06)).len() - 0.22;
        if bd > 0.15 {
            return (bd, GUN);
        }
        // Sole: RUBBER, thickness 0.025, sitting at y = 0..0.025
        let sole = rbx(q - v(0., 0.0125, 0.065), v(0.0475, 0.0125, 0.115), 0.006);
        // Upper boot: GUN
        let heel = rbx(q - v(0., 0.055, -0.005), v(0.044, 0.040, 0.048), 0.018);
        let toe = ell(q - v(0., 0.036, 0.125), v(0.046, 0.027, 0.068));
        let ankle = cap_d(q, &cap_new(v(0., 0.055, -0.005), v(0., 0.135, -0.008), 0.046, 0.044));
        let upper = smin(smin(heel, toe, 0.018), ankle, 0.015);
        let upper = upper.max(0.020 - q.1);
        if sole < upper {
            (sole, RUBBER)
        } else {
            (upper, GUN)
        }
    }
}

/// Glowing tube from a to b with silver end caps.
pub fn vial_sdf(p: V, a: V, b: V) -> (f32, u8) {
    let ax = (b - a).norm();
    let len = (b - a).len();
    let t = (p - a).dot(ax);
    let r = (p - a - ax * t).len();
    let tube = smax(r - 0.0056, (t - len * 0.5).abs() - len * 0.5, 0.0015);
    let e = (t - len * 0.5).abs() - len * 0.5; // 0 at both ends
    let cap = smax(r - 0.0074, (e + 0.0022).abs() - 0.0030, 0.0012);
    if cap < tube { (cap, SILVER) } else { (tube, VIAL) }
}

#[derive(Clone, Debug)]
pub struct Man {
    pub head_f: Frame,
    pub chest_f: Frame,
    pub pelvis_f: Frame,
    groups: Vec<Group>,
    boots: [Boot; 2],
    pub thigh_plates: [(V, V, V); 2], // hip, knee, knee_pole_fwd
    pub shin_plates: [(V, V, V); 2],  // knee, ankle, fwd
    pub upper_plates: [(V, V, V); 2], // shoulder, elbow, out_dir
    pub forearm_plates: [(V, V, V); 2], // elbow, wrist, out_dir
    pub shoulders: [V; 2],
    pub lens: f32,
    pub vial: f32,
    pub vials: i32,
    pub crack: f32,
    pub scorch: f32,
    pub broken: bool,
    pub all_black: bool,
    pub body_c: V,
    pub body_r: f32,
}

impl Man {
    pub fn new(p: &Pose) -> Man {
        let up_body = (p.chest - p.pelvis).norm();
        let side = p.side.norm();
        let fwd_body = up_body.cross(side).norm();

        let head_f = Frame::new(p.head, p.hf, p.hu);
        let chest_f = Frame::new(p.chest, fwd_body, up_body);
        let pelvis_f = Frame::new(p.pelvis, fwd_body, up_body);

        let sh_w = 0.195;
        let hip_w = 0.095;
        let ua_l = 0.29;
        let fa_l = 0.265;
        let th_l = 0.43;
        let sn_l = 0.43;

        let mut groups = vec![];

        // Torso & neck (SUIT)
        let waist = mixv(p.pelvis, p.chest, 0.42);
        let neck_base = p.chest + up_body * 0.125;
        let neck_top = p.head - head_f.y * 0.075 - head_f.z * 0.01;
        let torso_caps = vec![
            (cap_new(p.pelvis - up_body * 0.02, waist, 0.122, 0.112), SUIT),
            (cap_new(waist, p.chest + up_body * 0.03, 0.112, 0.165), SUIT),
            (
                cap_new(
                    p.chest + side * (sh_w * 0.72) + up_body * 0.06,
                    p.chest - side * (sh_w * 0.72) + up_body * 0.06,
                    0.085,
                    0.085,
                ),
                SUIT,
            ),
            (cap_new(neck_base, neck_top, 0.058, 0.055), SUIT),
        ];
        groups.push(Group::new(torso_caps, 0.055));

        // Collar (GUN)
        let collar_caps = vec![(
            cap_new(
                p.chest + side * (sh_w * 0.76) + up_body * 0.11 + fwd_body * 0.055,
                p.chest - side * (sh_w * 0.76) + up_body * 0.11 + fwd_body * 0.055,
                0.022,
                0.022,
            ),
            GUN,
        )];
        groups.push(Group::new(collar_caps, 0.005));

        // Arms & gloves
        let shoulders = [
            p.chest + side * sh_w + up_body * 0.075,
            p.chest - side * sh_w + up_body * 0.075,
        ];
        let mut upper_plates = [(v(0., 0., 0.), v(0., 0., 0.), v(0., 0., 1.)); 2];
        let mut forearm_plates = [(v(0., 0., 0.), v(0., 0., 0.), v(0., 0., 1.)); 2];
        for i in 0..2 {
            let s = if i == 0 { 1. } else { -1. };
            let sho = shoulders[i];
            let wr = p.hands[i].pos;
            let el = ik(sho, wr, ua_l, fa_l, p.epole[i]);
            let arm_caps = vec![
                (cap_new(sho, el, 0.056, 0.046), SUIT),
                (cap_new(el, wr, 0.046, 0.036), SUIT),
            ];
            groups.push(Group::new(arm_caps, 0.014));
            let ua_dir = (el - sho).norm();
            let ua_out = (side * s - ua_dir * (side * s).dot(ua_dir)).norm();
            upper_plates[i] = (sho, el, ua_out);
            let fa_dir = (wr - el).norm();
            let out_d = (side * s - fa_dir * (side * s).dot(fa_dir)).norm();
            forearm_plates[i] = (el, wr, out_d);
            groups.push(Group::new(glove(&p.hands[i], i == 0), 0.007));
        }

        // Legs & boots
        let mut thigh_plates = [(v(0., 0., 0.), v(0., 0., 0.), v(0., 0., 1.)); 2];
        let mut shin_plates = [(v(0., 0., 0.), v(0., 0., 0.), v(0., 0., 1.)); 2];
        let mut boots_arr = [
            Boot {
                f: Frame::new(v(0., 0., 0.), v(0., 0., 1.), v(0., 1., 0.)),
            },
            Boot {
                f: Frame::new(v(0., 0., 0.), v(0., 0., 1.), v(0., 1., 0.)),
            },
        ];
        for i in 0..2 {
            let s = if i == 0 { 1. } else { -1. };
            let hip = p.pelvis + side * (s * hip_w);
            let ft = p.feet[i];
            let kn = ik(hip, ft, th_l, sn_l, p.kpole[i]);
            let leg_caps = vec![
                (cap_new(hip, kn, 0.082, 0.058), SUIT),
                (cap_new(kn, ft, 0.058, 0.042), SUIT),
            ];
            groups.push(Group::new(leg_caps, 0.018));

            let th_d = (kn - hip).norm();
            let th_f = (p.kpole[i] - th_d * p.kpole[i].dot(th_d)).norm();
            thigh_plates[i] = (hip, kn, th_f);

            let sn_d = (ft - kn).norm();
            let sn_f = (p.footf[i] - sn_d * p.footf[i].dot(sn_d)).norm();
            shin_plates[i] = (kn, ft, sn_f);

            let ff = v(p.footf[i].0, 0., p.footf[i].2).norm();
            let boot_o = v(ft.0, 0., ft.2);
            boots_arr[i] = Boot {
                f: Frame::new(boot_o, ff, v(0., 1., 0.)),
            };
        }

        // Overall bounding sphere for the body
        let body_c = mixv(p.pelvis, p.chest, 0.25);
        let body_r = 1.25;

        Man {
            head_f,
            chest_f,
            pelvis_f,
            groups,
            boots: boots_arr,
            thigh_plates,
            shin_plates,
            upper_plates,
            forearm_plates,
            shoulders,
            lens: 1.,
            vial: 1.,
            vials: 4,
            crack: 0.,
            scorch: 0.,
            broken: false,
            all_black: false,
            body_c,
            body_r,
        }
    }

    fn helmet_map(&self, p: V) -> (f32, u8) {
        let q = self.head_f.to_local(p);
        let bd = (q - v(0., 0.015, 0.)).len() - 0.23;
        if bd > 0.15 {
            return (bd, RED);
        }
        let a = v(q.0.abs(), q.1, q.2);

        // Shell RED
        let mut shell = ell(q - v(0., 0.015, -0.005), v(0.105, 0.135, 0.122));
        // Face opening line groove .003 deep where z = 0.055
        if q.2 > 0.03 && q.2 < 0.08 && q.1 < 0.06 {
            let g = ss(0.006, 0.0, (q.2 - 0.055).abs());
            shell += 0.003 * g;
        }

        // Face plate SILVER: rounded box narrowed to 0.72 width at bottom edge
        let fp_c = q - v(0., -0.070, 0.052);
        let narrow = mix(0.72, 1.0, ss(-0.055, 0.035, fp_c.1));
        let mut face = rbx(v(fp_c.0 / narrow, fp_c.1, fp_c.2), v(0.058, 0.050, 0.058), 0.030);
        // Scale compensation
        face *= narrow.min(1.0);
        // Mouth: three vertical grooves 0.004 wide, 0.003 deep at x = -0.016, 0, 0.016, y -0.105..-0.070
        if q.2 > 0.05 && q.1 > -0.112 && q.1 < -0.063 {
            let in_y = ss(-0.107, -0.103, q.1) * ss(-0.068, -0.072, q.1);
            let mut gm = 0.0f32;
            for gx in [-0.016f32, 0.0, 0.016] {
                gm = gm.max(ss(0.0035, 0.001, (q.0 - gx).abs()));
            }
            face += 0.003 * gm * in_y;
        }

        let mut d = smin(shell, face, 0.012);
        let mut m = if face < shell { SILVER } else { RED };

        // Lens LENS (m) & GUN rim: turned 7 degrees so OUTER end is higher
        let ang = 7.0f32.to_radians();
        let (sn, cs) = ang.sin_cos();
        let lc = a - v(0.043, 0.012, 0.100);
        let ll = v(lc.0 * cs + lc.1 * sn, -lc.0 * sn + lc.1 * cs, lc.2);
        let lens_d = ell(ll, v(0.039, 0.027, 0.026));

        let rc = a - v(0.043, 0.012, 0.096);
        let rl = v(rc.0 * cs + rc.1 * sn, -rc.0 * sn + rc.1 * cs, rc.2);
        // Rim grown by .006, placed .004 back, recessed slightly in front of lens so lens is visible
        let rim_outer = ell(rl, v(0.045, 0.033, 0.032));
        let lens_cut = ell(ll - v(0., 0., 0.004), v(0.0385, 0.0265, 0.032));
        let rim_d = smax(rim_outer, -lens_cut, 0.0015);

        if rim_d < d {
            d = rim_d;
            m = GUN;
        }
        if lens_d < d {
            d = lens_d;
            m = LENS;
        }

        // Brow RED (m) - tucked flush along the top of the lenses
        let brow_d = cap_d(a, &cap_new(v(0.014, 0.048, 0.110), v(0.084, 0.050, 0.074), 0.007, 0.005));
        if brow_d < d {
            d = brow_d;
            m = RED;
        }

        // Centre crest GUN
        let ridge = ell(q - v(0., 0.015, -0.005), v(0.1095, 0.1395, 0.1265));
        let crest_d = smax(smax(ridge, q.0.abs() - 0.008, 0.003), 0.070 - q.1, 0.004);
        if crest_d < d {
            d = crest_d;
            m = GUN;
        }

        // Ear disc GUN (m) + inner RED disc
        let ec = a - v(0.106, 0.000, -0.008);
        let ear_gun = cyl(v(ec.1, ec.0, ec.2), 0.036, 0.013) - 0.002;
        if ear_gun < d {
            d = ear_gun;
            m = GUN;
        }
        let ear_red = cyl(v(ec.1, ec.0 - 0.013 - 0.002, ec.2), 0.022, 0.004) - 0.001;
        if ear_red < d {
            d = ear_red;
            m = RED;
        }

        // Antenna SILVER (m)
        let ant_d = cap_d(a, &cap_new(v(0.116, 0.020, -0.012), v(0.128, 0.165, -0.050), 0.0055, 0.0028));
        if ant_d < d {
            d = ant_d;
            m = SILVER;
        }

        (d, m)
    }

    fn torso_armor_map(&self, p: V) -> (f32, u8) {
        let q = self.chest_f.to_local(p);
        let bd = q.len() - 0.34;
        if bd > 0.15 {
            return (bd, RED);
        }
        let mut d = 1e9f32;
        let mut m = RED;

        // Chest plate RED: two mirrored rounded boxes tilted 12 deg outward forming a V, gap .012
        let ang = 12.0f32.to_radians();
        let (sn, cs) = ang.sin_cos();
        let ax = q.0.abs();
        let cp = v(ax - (0.080 + 0.006), q.1 - 0.010, q.2 - 0.130);
        let cl = v(cp.0 * cs + cp.1 * sn, -cp.0 * sn + cp.1 * cs, cp.2);
        let chest_pl = rbx(cl, v(0.080, 0.090, 0.030), 0.022);
        if chest_pl < d {
            d = chest_pl;
            m = RED;
        }

        // GUN sternum closing the gap between the chest plates
        let stern = rbx(q - v(0., 0.004, 0.140), v(0.020, 0.086, 0.028), 0.010);
        if stern < d {
            d = stern;
            m = GUN;
        }

        // RED side panels, mirrored
        let side_pl = cap_d(
            v(ax, q.1, q.2),
            &cap_new(v(0.116, -0.070, 0.070), v(0.088, -0.250, 0.086), 0.020, 0.015),
        );
        if side_pl < d {
            d = side_pl;
            m = RED;
        }

        // Belly: three GUN strips stacked every 0.045 below chest plate
        for i in 0..3 {
            let y = -0.120 - i as f32 * 0.045;
            let bd_s = rbx(q - v(0., y, 0.134 - i as f32 * 0.005), v(0.075, 0.017, 0.014), 0.005);
            if bd_s < d {
                d = bd_s;
                m = GUN;
            }
        }

        // Back: GUN rounded box with two vertical RED strips
        let back_d = rbx(q - v(0., -0.02, -0.128), v(0.095, 0.13, 0.035), 0.025);
        if back_d < d {
            d = back_d;
            m = GUN;
        }
        let strip_d = rbx(v(ax - 0.048, q.1 + 0.02, q.2 + 0.160), v(0.016, 0.115, 0.012), 0.005);
        if strip_d < d {
            d = strip_d;
            m = RED;
        }

        // Shoulder caps RED with GUN lower rim
        for sh in self.shoulders {
            let sq = p - sh;
            let cap_s = ell(sq - v(0., 0.018, 0.), v(0.074, 0.060, 0.078));
            let cap_s = smax(cap_s, -0.035 - sq.1, 0.008);
            if cap_s < d {
                d = cap_s;
                m = RED;
            }
            let rim = ell(sq - v(0., -0.015, 0.), v(0.078, 0.016, 0.082));
            let rim = smax(rim, -ell(sq - v(0., -0.015, 0.), v(0.062, 0.040, 0.064)), 0.004);
            if rim < d {
                d = rim;
                m = GUN;
            }
        }

        (d, m)
    }

    fn limb_plates_map(&self, p: V) -> (f32, u8) {
        let mut d = 1e9f32;
        let mut m = RED;

        // RED outer upper arm plates
        for (sho, el, out_d) in self.upper_plates {
            let a = mixv(sho, el, 0.38) + out_d * 0.040;
            let b = mixv(sho, el, 0.86) + out_d * 0.034;
            let ud = cap_d(p, &cap_new(a, b, 0.024, 0.019));
            if ud < d {
                d = ud;
                m = RED;
            }
        }

        // RED outer forearm plates
        for (el, wr, out_d) in self.forearm_plates {
            let a = mixv(el, wr, 0.15) + out_d * 0.041;
            let b = mixv(el, wr, 0.85) + out_d * 0.033;
            let fd = cap_d(p, &cap_new(a, b, 0.022, 0.016));
            if fd < d {
                d = fd;
                m = RED;
            }
        }

        // RED front thigh plates
        for (hip, kn, fwd) in self.thigh_plates {
            let a = mixv(hip, kn, 0.18) + fwd * 0.068;
            let b = mixv(hip, kn, 0.80) + fwd * 0.056;
            let td = cap_d(p, &cap_new(a, b, 0.034, 0.028));
            if td < d {
                d = td;
                m = RED;
            }
        }

        // GUN knee caps (ell .055) + RED front shin plates
        for (kn, ft, fwd) in self.shin_plates {
            let kd = ell(p - (kn + fwd * 0.042), v(0.052, 0.055, 0.044));
            if kd < d {
                d = kd;
                m = GUN;
            }
            let a = mixv(kn, ft, 0.18) + fwd * 0.048;
            let b = mixv(kn, ft, 0.86) + fwd * 0.038;
            let sd = cap_d(p, &cap_new(a, b, 0.025, 0.020));
            if sd < d {
                d = sd;
                m = RED;
            }
        }

        (d, m)
    }

    fn belt_map(&self, p: V) -> (f32, u8) {
        let q = self.pelvis_f.to_local(p);
        let bd = q.len() - 0.25;
        if bd > 0.15 {
            return (bd, GUN);
        }
        // Ring round the pelvis, 0.045 tall
        let r_ell = (v(q.0 / 0.150, 0., q.2 / 0.135).len() - 1.0) * 0.135;
        let belt_ring = r_ell.abs().max(q.1.abs() - 0.0225) - 0.014;
        let mut d = belt_ring;
        let mut m = GUN;

        // Regulator on front centre: z forward
        let rq = q - v(0., 0., 0.138);
        let disc = cyl(v(rq.0, rq.2, rq.1), 0.058, 0.015) - 0.003;
        if disc < d {
            d = disc;
            m = SILVER;
        }
        // Recessed dark GUN backing inside the regulator face
        let face_recess = cyl(v(rq.0, rq.2 - 0.014, rq.1), 0.046, 0.003);
        if face_recess < d {
            d = face_recess;
            m = GUN;
        }

        // 2x2 VIAL capsules (radius 0.0065, total length 0.030 -> half-seg 0.0085)
        let offsets = [
            v(-0.020, 0.014, 0.),
            v(0.020, 0.014, 0.),
            v(-0.020, -0.014, 0.),
            v(0.020, -0.014, 0.),
        ];
        for (idx, off) in offsets.iter().enumerate() {
            let present = (idx as i32) < self.vials;
            if present {
                let (vd, vm) = vial_sdf(
                    rq,
                    *off + v(-0.0150, 0., 0.022),
                    *off + v(0.0150, 0., 0.022),
                );
                if vd < d {
                    d = vd;
                    m = vm;
                }
            } else {
                // Empty slot shows GUN recess
                let vd = cap_d(
                    rq,
                    &cap_new(
                        *off + v(-0.0085, 0., 0.022),
                        *off + v(0.0085, 0., 0.022),
                        0.0065,
                        0.0065,
                    ),
                );
                if vd < d {
                    d = vd + 0.003;
                    m = GUN;
                }
            }
        }

        if !self.broken {
            // GLASS cover radius 0.046, vials stand proud of the glass by 0.002
            let glass = cyl(v(rq.0, rq.2 - 0.019, rq.1), 0.046, 0.0025);
            if glass < d {
                d = glass;
                m = GLASS;
            }
        } else {
            // 8 sharp GLASS shards round the rim
            for i in 0..8 {
                let ang = i as f32 * (std::f32::consts::TAU / 8.0) + 0.2;
                let (sn, cs) = ang.sin_cos();
                let a = v(cs * 0.045, sn * 0.045, 0.018);
                let len = 0.010 + 0.008 * hash(i, 7, 13);
                let b = v(cs * (0.045 - len), sn * (0.045 - len), 0.020 + 0.004 * hash(i, 2, 5));
                let sh = cap_d(rq, &cap_new(a, b, 0.004, 0.0008));
                if sh < d {
                    d = sh;
                    m = GLASS;
                }
            }
        }

        (d, m)
    }

    pub fn map(&self, p: V) -> (f32, u8) {
        let bd = (p - self.body_c).len() - self.body_r;
        if bd > 0.15 {
            return (bd, SUIT);
        }
        let mut best = (1e9f32, SUIT);

        let h = self.helmet_map(p);
        if h.0 < best.0 {
            best = h;
        }
        let ta = self.torso_armor_map(p);
        if ta.0 < best.0 {
            best = ta;
        }
        let lp = self.limb_plates_map(p);
        if lp.0 < best.0 {
            best = lp;
        }
        let bl = self.belt_map(p);
        if bl.0 < best.0 {
            best = bl;
        }
        for b in &self.boots {
            let bd = b.map(p);
            if bd.0 < best.0 {
                best = bd;
            }
        }
        for g in &self.groups {
            if let Some(gd) = g.map(p, best.0) {
                if gd.0 < best.0 {
                    best = gd;
                }
            }
        }
        best
    }

    pub fn mat(&self, p: V, n: V, m: u8) -> Mat {
        if self.all_black {
            return Mat {
                a: v(0., 0., 0.),
                ro: 1.0,
                sp: 0.,
                e: v(0., 0., 0.),
                refl: 0.,
            };
        }
        let pl = if (p - self.head_f.o).len() < 0.24 {
            self.head_f.to_local(p)
        } else if (p - self.pelvis_f.o).len() < 0.30 {
            self.pelvis_f.to_local(p)
        } else {
            self.chest_f.to_local(p)
        };
        let mut mt = suit_mat(pl, m, self.lens, if self.broken { 0.0 } else { self.vial });

        // Helmet cracks on LENS and SILVER
        if self.crack > 0. && matches!(m, LENS | SILVER) {
            let q = self.head_f.to_local(p);
            let ck = helmet_crack(q) * self.crack;
            if ck > 0.01 {
                if m == LENS {
                    mt.e = mt.e * mix(1.0, 0.15, ck);
                } else {
                    mt.a = mt.a * mix(1.0, 0.20, ck);
                }
            }
        }

        // Scorch damage on RED and SILVER
        if self.scorch > 0. && matches!(m, RED | SILVER) {
            let down = (-n.1).max(0.);
            let sc = fbm(pl * 7., 3) + 0.3 * down;
            let k = ss(1.0 - self.scorch - 0.10, 1.0 - self.scorch + 0.12, sc);
            mt.a = mt.a * mix(1.0, 0.25, k);
        }

        mt
    }

    pub fn bump(&self, p: V, m: u8) -> f32 {
        let pl = if (p - self.head_f.o).len() < 0.24 {
            self.head_f.to_local(p)
        } else if (p - self.pelvis_f.o).len() < 0.30 {
            self.pelvis_f.to_local(p)
        } else {
            self.chest_f.to_local(p)
        };
        let mut h = suit_bump(pl, m);
        if self.crack > 0. && matches!(m, LENS | SILVER) {
            let q = self.head_f.to_local(p);
            h -= 0.0015 * helmet_crack(q) * self.crack;
        }
        h
    }
}

pub fn suit_mat(p: V, m: u8, lens: f32, vial: f32) -> Mat {
    let mut mt = match m {
        RED => Mat {
            a: v(0.30, 0.012, 0.014) * mix(0.8, 1.05, fbm(p * 18., 3)),
            ro: 0.34,
            sp: 0.10,
            e: v(0., 0., 0.),
            refl: 0.,
        },
        GUN => Mat {
            a: v(0.055, 0.060, 0.068),
            ro: 0.36,
            sp: 0.32,
            e: v(0., 0., 0.),
            refl: 0.,
        },
        SUIT => Mat {
            a: v(0.012, 0.012, 0.015),
            ro: 0.78,
            sp: 0.03,
            e: v(0., 0., 0.),
            refl: 0.,
        },
        SILVER => Mat {
            a: v(0.42, 0.43, 0.45),
            ro: 0.26,
            sp: 0.55,
            e: v(0., 0., 0.),
            refl: 0.,
        },
        LENS => Mat {
            a: v(0.10, 0.003, 0.003),
            ro: 0.08,
            sp: 0.06,
            e: v(0.95, 0.022, 0.016) * lens,
            refl: 0.18,
        },
        VIAL => Mat {
            a: v(0.30, 0.008, 0.010),
            ro: 0.10,
            sp: 0.05,
            e: v(1.15, 0.030, 0.022) * vial * (0.55 + 0.75 * fbm(p * 260., 2)),
            refl: 0.,
        },
        GLASS => Mat {
            a: v(0.02, 0.02, 0.022),
            ro: 0.06,
            sp: 0.05,
            e: v(0., 0., 0.),
            refl: 0.25,
        },
        RUBBER => Mat {
            a: v(0.018, 0.018, 0.020),
            ro: 0.65,
            sp: 0.04,
            e: v(0., 0., 0.),
            refl: 0.,
        },
        _ => Mat {
            a: v(0.05, 0.05, 0.05),
            ro: 0.5,
            sp: 0.04,
            e: v(0., 0., 0.),
            refl: 0.,
        },
    };
    if matches!(m, RED | GUN | SILVER) {
        mt.ro = (mt.ro + 0.12 * fbm(p * 40., 2)).clamp(0.04, 0.95);
    }
    mt
}

pub fn suit_bump(p: V, m: u8) -> f32 {
    let mut h = 0.0f32;
    if m == SUIT {
        h += 0.0004 * (p.0 * 900.).sin() * (p.1 * 900.).sin();
    }
    if matches!(m, RED | GUN | SILVER) {
        h += 0.0002 * noise(v(p.0 * 220., p.1 * 60., p.2 * 220.));
    }
    h
}
