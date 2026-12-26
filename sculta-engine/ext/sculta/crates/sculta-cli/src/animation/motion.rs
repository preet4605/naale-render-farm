//! World-space blocking for the key-room exchange (metres, Y up, +Z toward the lens).
//!
//! The animation is a sampled, stateless rig, not a list of key positions for the renderer.
//! A solver places each wrist within a rigid two-link arm. The hand then transforms a local
//! pinch socket into world space. The key is mounted to the **realized** socket of the owning
//! hand; the other hand tracks it only while approaching / sharing. Thus a miss caused by an
//! unreachable target would also be present in the emitted grip evidence.

pub type V = [f64; 3];

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ActorPose {
    pub hip: V,
    pub chest: V,
    pub head: V,
    pub shoulder_l: V,
    pub elbow_l: V,
    pub wrist_l: V,
    pub shoulder_r: V,
    pub elbow_r: V,
    pub wrist_r: V,
    pub knee_l: V,
    pub ankle_l: V,
    pub knee_r: V,
    pub ankle_r: V,
    /// Unit world-space look direction, not a point.
    pub gaze: V,
    pub hip_l: V,
    pub hip_r: V,
    /// Centers of the pinch apertures. Meshes can build palms/digits from wrist to socket.
    pub pinch_l: V,
    pub pinch_r: V,
    /// 0 is pinched, 1 is an open palm.
    pub open_l: f64,
    pub open_r: f64,
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Frame {
    pub donor: ActorPose,
    pub receiver: ActorPose,
    /// Key mount at the bow. Heading is shaft angle in XY, radians (+X at zero).
    pub key: V,
    pub key_heading: f64,
    pub donor_grip: Option<V>,
    pub receiver_grip: Option<V>,
    /// Half-open phases: "donor", "both", "receiver".
    pub owner: &'static str,
}

const UPPER_ARM: f64 = 0.342;
const FOREARM: f64 = 0.314;
const HAND: f64 = 0.107;
const THIGH: f64 = 0.454;
const SHIN: f64 = 0.422;
const ANKLE_Y: f64 = 0.076;
// Consuming an idle hold, not compressing/re-time-stretching this moving recovery,
// is what makes a direction note a true "add hesitation" retake.
pub const RECOVERY_FRAMES: u32 = 26;
pub const CONTACT_SETTLE_FRAMES: u32 = 23;

fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: V, k: f64) -> V {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn length(v: V) -> f64 {
    dot(v, v).sqrt()
}
fn unit(v: V, fallback: V) -> V {
    let n = length(v);
    if n > 1e-12 {
        mul(v, 1.0 / n)
    } else {
        fallback
    }
}
fn mix(a: V, b: V, w: f64) -> V {
    if w <= 0.0 {
        a
    } else if w >= 1.0 {
        b
    } else {
        add(a, mul(sub(b, a), w))
    }
}
fn offset(origin: V, parts: &[(V, f64)]) -> V {
    parts.iter().fold(origin, |p, (v, w)| add(p, mul(*v, *w)))
}
fn phase(t: f64, a: f64, b: f64) -> f64 {
    if t <= a {
        0.0
    } else if t >= b {
        1.0
    } else {
        (t - a) / (b - a)
    }
}
fn ease(t: f64, a: f64, b: f64) -> f64 {
    let u = phase(t, a, b);
    // Minimum-jerk interpolation: zero incoming/outgoing speed and acceleration.
    u * u * u * (10.0 + u * (-15.0 + 6.0 * u))
}
fn bump(t: f64, a: f64, b: f64, c: f64) -> f64 {
    ease(t, a, b) - ease(t, b, c)
}

/// Analytic two-link IK; the returned endpoint is the achieved, not requested, endpoint.
fn limb(root: V, target: V, pole: V, l1: f64, l2: f64) -> (V, V) {
    let delta = sub(target, root);
    let raw = length(delta);
    let axis = unit(delta, [0.0, -1.0, 0.0]);
    let d = raw.clamp((l1 - l2).abs() + 1e-9, l1 + l2 - 1e-9);
    let tip = if d == raw {
        target
    } else {
        add(root, mul(axis, d))
    };
    let project = |v: V| sub(v, mul(axis, dot(axis, v)));
    let fallback = if axis[2].abs() < 0.8 {
        [0.0, 0.0, 1.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let bend = unit(project(pole), unit(project(fallback), [1.0, 0.0, 0.0]));
    let along = (d * d + l1 * l1 - l2 * l2) / (2.0 * d);
    let h = (l1 * l1 - along * along).max(0.0).sqrt();
    (offset(root, &[(axis, along), (bend, h)]), tip)
}

#[derive(Clone, Copy)]
struct Hand {
    elbow: V,
    wrist: V,
    pinch: V,
    open: f64,
    mount_heading: f64,
}
#[derive(Clone, Copy)]
struct Palm {
    /// The local-wrist +X direction of this hand, rotated into the scene.
    axis: V,
    open: f64,
    mount_heading: f64,
}
impl Palm {
    fn new(inward: f64, pitch: f64, yaw: f64, open: f64, mount_heading: f64) -> Self {
        let axis = [
            inward * pitch.cos() * yaw.cos(),
            pitch.sin(),
            pitch.cos() * yaw.sin(),
        ];
        Self {
            axis,
            open,
            mount_heading,
        }
    }
    fn aim_wrist(self, shoulder: V, wrist_goal: V, pole: V) -> Hand {
        let (elbow, wrist) = limb(shoulder, wrist_goal, pole, UPPER_ARM, FOREARM);
        let pinch = add(wrist, mul(self.axis, HAND));
        Hand {
            elbow,
            wrist,
            pinch,
            open: self.open,
            mount_heading: self.mount_heading,
        }
    }
    fn aim_pinch(self, shoulder: V, pinch_goal: V, pole: V) -> Hand {
        self.aim_wrist(shoulder, sub(pinch_goal, mul(self.axis, HAND)), pole)
    }
}

/// Body, hand, and focus cues overlap; not all joints hit a pose on the same frame.
/// Pre-release cues must never be normalized by release time. Only the release passage
/// has a local clock; it terminates in the same exact value at rejoin for either take.
struct Beat {
    f: f64,
    c: f64,
    r: f64,
    prep: f64,
    lift: f64,
    give: f64,
    d_lean: f64,
    notice: f64,
    coil: f64,
    r_lift: f64,
    reach: f64,
    r_lean: f64,
    close: f64,
    seat: f64,
    tug: f64,
    clear: f64,
    withdraw: f64,
    collect: f64,
    inspect: f64,
    d_reset: f64,
    r_reset: f64,
    follow: f64,
    arc: f64,
    settle: f64,
}
impl Beat {
    fn new(frame: u32, offer: u32, contact: u32, release: u32, rejoin: u32) -> Self {
        let f = frame as f64;
        let o = (offer as f64).max(1.0);
        let c = (contact as f64).max(o + 1.0);
        let r = (release as f64).max(c + 1.0);
        let j = (rejoin as f64).max(r + 1.0);
        let g = c - o;
        let p = phase(f, r, (r + f64::from(RECOVERY_FRAMES)).min(j));
        Self {
            f,
            c,
            r,
            prep: bump(f, 0.10 * o, 0.42 * o, 0.82 * o),
            lift: ease(f, 0.37 * o, 0.99 * o),
            give: ease(f, 0.73 * o, o + 0.67 * g),
            d_lean: ease(f, 0.31 * o, o + 0.58 * g),
            notice: ease(f, 0.70 * o, o + 0.24 * g),
            coil: bump(f, 0.76 * o, o + 0.10 * g, o + 0.48 * g),
            r_lift: ease(f, 0.96 * o, o + 0.65 * g),
            reach: ease(f, o + 0.20 * g, c),
            r_lean: ease(f, o + 0.035 * g, o + 0.89 * g),
            close: ease(f, o + 0.74 * g, c),
            // A small shared counterpull, then a genuine stationary grip before release.
            seat: ease(f, c, c + 13.0),
            tug: bump(f, c + 2.0, c + 11.0, c + f64::from(CONTACT_SETTLE_FRAMES)),
            clear: ease(p, 0.0, 0.32),
            withdraw: ease(p, 0.12, 0.86),
            collect: ease(p, 0.035, 0.83),
            inspect: ease(p, 0.31, 1.0),
            d_reset: ease(p, 0.06, 0.88),
            r_reset: ease(p, 0.21, 0.98),
            follow: bump(p, 0.05, 0.37, 0.85),
            arc: bump(p, 0.07, 0.52, 0.98),
            settle: ease(f, j, j + 13.0),
        }
    }

    /// Rehearsal mark for the working hand. This is an IK input, NOT prop telemetry.
    fn presentation(&self) -> V {
        offset(
            [-0.650, 0.962, 0.235],
            &[
                ([-0.053, -0.039, -0.014], self.prep),
                ([0.165, 0.234, 0.055], self.lift),
                ([0.505, 0.116, 0.052], self.give),
                ([0.000, -0.018, -0.004], self.seat),
                ([0.026, 0.013, 0.008], self.tug),
            ],
        )
    }
    fn bow_heading(&self) -> f64 {
        -1.68 - 0.15 * self.prep + 0.51 * self.lift - 0.15 * self.give - 0.035 * self.seat
            + 0.12 * self.tug
    }
}

// Front and rear limb roots are distinct: the active shoulder is the downstage shoulder.
// Actor A and B face each other, turned slightly out to the audience.
struct Body {
    hip: V,
    chest: V,
    head: V,
    front_sh: V,
    back_sh: V,
    front_hip: V,
    back_hip: V,
    front_k: V,
    back_k: V,
    front_a: V,
    back_a: V,
}
impl Body {
    fn block(q: &Beat, donor: bool) -> Self {
        let s = if donor { 1.0 } else { -1.0 };
        let (base_x, stature, lean, pre, scare) = if donor {
            (
                -0.910,
                0.012,
                q.d_lean - 0.91 * q.d_reset - 0.09 * q.settle,
                q.prep,
                q.follow,
            )
        } else {
            (
                0.923,
                -0.012,
                q.r_lean - 0.89 * q.r_reset - 0.11 * q.settle,
                q.coil,
                -0.45 * q.arc,
            )
        };
        let hip = [
            base_x + s * (0.109 * lean - 0.032 * pre - 0.020 * scare),
            0.884 + stature - 0.027 * lean - 0.031 * pre - 0.013 * scare + 0.006 * q.settle,
            -0.009 + 0.021 * lean - 0.010 * pre,
        ];
        let chest = add(
            hip,
            [
                s * (0.033 + 0.135 * lean - 0.024 * pre - 0.028 * scare),
                0.408 - 0.011 * lean - 0.008 * pre,
                0.011 + 0.022 * lean,
            ],
        );
        let nod = if donor {
            q.prep + 0.36 * q.tug + 0.37 * q.follow
        } else {
            0.85 * q.notice - 0.69 * q.inspect - 0.16 * q.settle + 0.40 * q.coil
        };
        let head = add(
            chest,
            [
                s * (0.032 + 0.051 * lean + 0.017 * nod - 0.019 * scare),
                0.288 - 0.034 * nod - 0.018 * lean,
                0.026 + 0.018 * nod,
            ],
        );
        let front_sh = add(
            chest,
            [-s * (0.071 - 0.014 * lean), 0.076 + 0.014 * lean, 0.160],
        );
        let back_sh = add(
            chest,
            [s * (0.071 - 0.014 * lean), 0.075 - 0.010 * lean, -0.160],
        );
        let front_hip = add(hip, [-s * 0.048, 0.002, 0.080]);
        let back_hip = add(hip, [s * 0.048, -0.002, -0.080]);
        let front_a = [base_x - s * 0.148, ANKLE_Y, 0.129];
        let back_a = [base_x + s * 0.171, ANKLE_Y, -0.108];
        let (front_k, front_a) = limb(front_hip, front_a, [s * 0.79, -0.09, 0.57], THIGH, SHIN);
        let (back_k, back_a) = limb(back_hip, back_a, [s * 0.82, -0.09, 0.43], THIGH, SHIN);
        Self {
            hip,
            chest,
            head,
            front_sh,
            back_sh,
            front_hip,
            back_hip,
            front_k,
            back_k,
            front_a,
            back_a,
        }
    }
    fn secondary(&self, q: &Beat, donor: bool) -> Hand {
        let brace = if donor {
            0.68 * q.prep + 0.26 * q.lift - 0.16 * q.give + 0.77 * q.follow + 0.24 * q.withdraw
                - 0.14 * q.settle
        } else {
            0.20 * q.notice + 0.48 * q.coil + 0.18 * q.reach + 0.43 * q.inspect - 0.22 * q.settle
        };
        // Drop the off hand along the side seam, never back through the jacket.
        // The right of the stage is not the same as the side of either costume:
        // the courier's far arm hangs a little farther around the back side.
        let (seam, pole, hang) = if donor {
            (
                [0.53, 0.0, -0.848],
                [-0.74, -0.11, -0.67],
                [0.04, -1.0, -0.28],
            )
        } else {
            (
                [0.68, 0.0, -0.733],
                [0.36, -0.10, -0.94],
                [-0.27, -1.0, -0.20],
            )
        };
        let side = if donor { 0.285 } else { 0.269 };
        let goal = offset(
            mix(self.hip, self.chest, 0.09),
            &[
                (seam, side + 0.012 * brace),
                ([0.0, 1.0, 0.0], 0.018 + 0.066 * brace),
            ],
        );
        let (elbow, wrist) = limb(self.back_sh, goal, pole, UPPER_ARM, FOREARM);
        let forearm = unit(sub(wrist, elbow), hang);
        let axis = unit(mix(hang, forearm, 0.24), forearm);
        Hand {
            elbow,
            wrist,
            pinch: add(wrist, mul(axis, HAND)),
            open: 0.48 - 0.16 * brace,
            mount_heading: 0.0,
        }
    }
    fn pose(&self, active: Hand, other: Hand, donor: bool, gaze: V) -> ActorPose {
        let (l, r, sl, sr, hl, hr, kl, kr, al, ar) = if donor {
            (
                other,
                active,
                self.back_sh,
                self.front_sh,
                self.back_hip,
                self.front_hip,
                self.back_k,
                self.front_k,
                self.back_a,
                self.front_a,
            )
        } else {
            (
                active,
                other,
                self.front_sh,
                self.back_sh,
                self.front_hip,
                self.back_hip,
                self.front_k,
                self.back_k,
                self.front_a,
                self.back_a,
            )
        };
        ActorPose {
            hip: self.hip,
            chest: self.chest,
            head: self.head,
            shoulder_l: sl,
            elbow_l: l.elbow,
            wrist_l: l.wrist,
            shoulder_r: sr,
            elbow_r: r.elbow,
            wrist_r: r.wrist,
            knee_l: kl,
            ankle_l: al,
            knee_r: kr,
            ankle_r: ar,
            gaze,
            hip_l: hl,
            hip_r: hr,
            pinch_l: l.pinch,
            pinch_r: r.pinch,
            open_l: l.open,
            open_r: r.open,
        }
    }
}

fn eyeline(head: V, other: V, key: V, key_weight: f64) -> V {
    let peer = unit(sub(add(other, [0.0, 0.025, 0.076]), head), [1., 0., 0.]);
    let bow = unit(sub(key, head), peer);
    unit(mix(peer, bow, key_weight.clamp(0., 1.)), peer)
}

/// Sample one frame. A and B are identified by their bodies, never by screen position or cut.
/// Relative timing is controlled solely by the four supplied beats; no prior sample is needed.
/// The canonical 192f take uses (36,75,106,143); delaying release to 114 does not alter frames
/// before 106 or at/after 143. The final pose is fully held thirteen frames after rejoin.
pub fn sample(frame: u32, offer: u32, contact: u32, release: u32, rejoin: u32) -> Frame {
    let q = Beat::new(frame, offer, contact, release, rejoin);
    let d = Body::block(&q, true);
    let b = Body::block(&q, false);
    let station = q.presentation();

    // A has the object already. After unbinding, A clears the key before the arm recovers.
    let d_goal = offset(
        station,
        &[
            ([-0.117, 0.036, 0.012], q.clear),
            ([-0.402, -0.265, -0.064], q.withdraw),
            ([-0.084, -0.078, -0.025], q.settle),
            ([-0.019, 0.036, 0.016], q.follow),
        ],
    );
    let d_hand = Palm::new(
        1.,
        -0.33 + 0.37 * q.lift + 0.12 * q.give - 0.49 * q.withdraw,
        0.29 - 0.12 * q.give + 0.17 * q.clear,
        0.96 * q.clear - 0.34 * q.settle,
        q.bow_heading() + 0.37 * q.withdraw,
    )
    .aim_pinch(d.front_sh, d_goal, [-0.33, -1.0, 0.38 + 0.20 * q.prep]);
    let b_pre = offset(
        [0.686, 0.958, 0.219],
        &[
            ([0.046, -0.054, -0.016], q.coil),
            ([-0.127, 0.180, 0.069], q.r_lift),
        ],
    );
    // A's **achieved** aperture is the look/reach target while sharing. On release B gets
    // its own chestward trajectory, not a copy of A's empty retreating hand.
    let b_goal = if q.f < q.r {
        mix(b_pre, d_hand.pinch, q.reach)
    } else {
        offset(
            station,
            &[
                ([0.421, 0.059, -0.071], q.collect),
                ([0.103, 0.039, 0.008], q.inspect),
                ([-0.019, -0.024, 0.010], q.settle),
                ([0.007, 0.072, 0.025], q.arc),
            ],
        )
    };
    let b_hand = Palm::new(
        -1.,
        -0.49 + 0.57 * q.reach + 0.24 * q.inspect,
        0.27 - 0.10 * q.reach + 0.11 * q.inspect,
        (0.75 + 0.22 * q.r_lift) * (1. - q.close),
        q.bow_heading() - 1.09 * q.inspect + 0.09 * q.settle,
    )
    .aim_pinch(b.front_sh, b_goal, [0.38, -0.97, 0.41 + 0.18 * q.coil]);

    let d_engaged = q.f < q.r;
    let b_engaged = q.f >= q.c;
    let (key, key_heading) = if d_engaged {
        (d_hand.pinch, d_hand.mount_heading)
    } else {
        (b_hand.pinch, b_hand.mount_heading)
    };
    let dg = eyeline(
        d.head,
        b.head,
        key,
        0.70 - 0.60 * q.lift + 0.66 * q.seat - 0.32 * q.clear - 0.29 * q.settle,
    );
    let bg = eyeline(
        b.head,
        d.head,
        key,
        0.12 + 0.75 * q.notice + 0.10 * q.inspect - 0.63 * q.settle,
    );
    Frame {
        donor: d.pose(d_hand, d.secondary(&q, true), true, dg),
        receiver: b.pose(b_hand, b.secondary(&q, false), false, bg),
        key,
        key_heading,
        donor_grip: if d_engaged { Some(d_hand.pinch) } else { None },
        receiver_grip: if b_engaged { Some(b_hand.pinch) } else { None },
        owner: if !b_engaged {
            "donor"
        } else if d_engaged {
            "both"
        } else {
            "receiver"
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn take(f: u32, r: u32) -> Frame {
        sample(f, 36, 75, r, 143)
    }
    fn near(a: V, b: V, eps: f64) {
        assert!(length(sub(a, b)) <= eps, "{a:?} != {b:?}");
    }
    fn rigid(a: V, b: V, expected: f64) {
        assert!(
            (length(sub(a, b)) - expected).abs() < 1e-9,
            "{a:?} to {b:?}, wanted {expected}"
        );
    }

    #[test]
    fn hesitation_shifts_the_same_unstretched_recovery() {
        for f in 0..=RECOVERY_FRAMES {
            assert_eq!(
                take(106 + f, 106),
                take(114 + f, 114),
                "recovery offset {f}"
            );
        }
    }

    #[test]
    fn release_retime_locks_both_sides_of_edit_bit_for_bit() {
        let mut changed = 0;
        for f in 0..192 {
            let (a, b) = (take(f, 106), take(f, 114));
            if !(106..143).contains(&f) {
                assert_eq!(a, b, "locked frame {f}");
            } else if a != b {
                changed += 1;
            }
        }
        assert!(changed >= 32);
        assert_eq!(take(110, 106).owner, "receiver");
        assert_eq!(take(110, 114).owner, "both");
        assert_eq!(take(155, 106), take(155, 114));
        for f in 156..=193 {
            assert_eq!(take(f, 106), take(156, 106));
        }
    }

    #[test]
    fn mounted_and_shared_witnesses_come_from_reachable_hands() {
        for r in [106, 114] {
            for f in 0..192 {
                let x = take(f, r);
                let expected = if f < 75 {
                    "donor"
                } else if f < r {
                    "both"
                } else {
                    "receiver"
                };
                assert_eq!(x.owner, expected);
                assert_eq!(x.donor_grip.is_some(), f < r);
                assert_eq!(x.receiver_grip.is_some(), f >= 75);
                if let Some(w) = x.donor_grip {
                    near(w, x.donor.pinch_r, 1e-10);
                    near(w, x.key, 1e-9);
                }
                if let Some(w) = x.receiver_grip {
                    near(w, x.receiver.pinch_l, 1e-10);
                    near(w, x.key, 1e-9);
                }
                if f < r {
                    near(x.key, Beat::new(f, 36, 75, r, 143).presentation(), 1e-9);
                }
            }
            // Key ownership changes, but position and heading don't jump on reparenting.
            near(take(r - 1, r).key, take(r, r).key, 1e-9);
            assert!((take(r - 1, r).key_heading - take(r, r).key_heading).abs() < 1e-12);
        }
        // A deliberately impossible IK request must produce a physically bounded socket,
        // not the requested point in the evidence output.
        let target = [5., 0., 0.];
        let held = Palm::new(1., 0., 0., 0., 0.).aim_pinch([0.; 3], target, [0., -1., 0.]);
        assert!(length(sub(held.pinch, target)) > 4.);
        rigid(held.wrist, held.pinch, HAND);
    }

    #[test]
    fn lengths_feet_focus_and_frame_order_are_deterministic() {
        let lock = take(0, 106);
        for f in (0..192).rev() {
            let x = take(f, 106);
            assert_eq!(x, take(f, 106));
            for (p, initial) in [(x.donor, lock.donor), (x.receiver, lock.receiver)] {
                for (sh, el, wr, pin) in [
                    (p.shoulder_l, p.elbow_l, p.wrist_l, p.pinch_l),
                    (p.shoulder_r, p.elbow_r, p.wrist_r, p.pinch_r),
                ] {
                    rigid(sh, el, UPPER_ARM);
                    rigid(el, wr, FOREARM);
                    rigid(wr, pin, HAND);
                }
                for (h, k, a, orig) in [
                    (p.hip_l, p.knee_l, p.ankle_l, initial.ankle_l),
                    (p.hip_r, p.knee_r, p.ankle_r, initial.ankle_r),
                ] {
                    rigid(h, k, THIGH);
                    rigid(k, a, SHIN);
                    assert_eq!(a, orig);
                    assert_eq!(a[1], ANKLE_Y);
                }
                assert!((length(p.gaze) - 1.).abs() < 1e-10);
                assert!((0.0..=1.0).contains(&p.open_l) && (0.0..=1.0).contains(&p.open_r));
            }
        }
    }

    #[test]
    fn resting_forearms_and_cuffs_clear_the_jacket_through_both_takes() {
        // The jacket loft is at most 0.187 m in horizontal radius, and its center
        // moves up the hip/chest line. Give the thickest sleeve section (0.065 m)
        // room on top of that conservative, facing-independent envelope.
        const SAFE_FOREARM_RADIUS: f64 = 0.187 + 0.065;
        for release in [106, 114] {
            for f in 0..192 {
                let x = take(f, release);
                for (actor, pose, elbow, wrist, pinch) in [
                    (
                        "donor",
                        x.donor,
                        x.donor.elbow_l,
                        x.donor.wrist_l,
                        x.donor.pinch_l,
                    ),
                    (
                        "receiver",
                        x.receiver,
                        x.receiver.elbow_r,
                        x.receiver.wrist_r,
                        x.receiver.pinch_r,
                    ),
                ] {
                    let side_distance = |point: V| {
                        let axis = mix(
                            pose.hip,
                            pose.chest,
                            phase(point[1], pose.hip[1], pose.chest[1]),
                        );
                        (point[0] - axis[0]).hypot(point[2] - axis[2])
                    };
                    for i in 0..=16 {
                        let center = mix(elbow, wrist, f64::from(i) / 16.0);
                        assert!(
                            side_distance(center) > SAFE_FOREARM_RADIUS,
                            "{actor}'s spare elbow/forearm/cuff meets the coat on frame {f}"
                        );
                    }
                    assert!(
                        side_distance(wrist) < 0.33,
                        "{actor}'s wrist strays from the seam on frame {f}"
                    );
                    assert!(
                        side_distance(pinch) > 0.187 + 0.038,
                        "{actor}'s fingers cross the coat on frame {f}"
                    );
                    assert!(
                        elbow[1] - wrist[1] > 0.13 && wrist[1] - pinch[1] > 0.09,
                        "{actor}'s off hand is not relaxed on frame {f}"
                    );
                }
            }
        }
    }

    #[test]
    fn intention_reach_hesitation_withdrawal_and_followthrough_are_distributed() {
        let (a, o, c, h, end) = (
            take(0, 106),
            take(36, 106),
            take(75, 106),
            take(86, 106),
            take(156, 106),
        );
        assert!(o.key[1] - a.key[1] > 0.19 && o.key[0] - a.key[0] > 0.16);
        assert!(o.receiver.pinch_l[0] > o.key[0] + 0.8);
        assert!(c.key[0] - a.key[0] > 0.59 && a.receiver.pinch_l[0] - c.receiver.pinch_l[0] > 0.54);
        assert!(h.key[0] - c.key[0] > 0.022);
        assert!(end.key[0] - c.key[0] > 0.43 && c.donor.pinch_r[0] - end.donor.pinch_r[0] > 0.42);
        assert!(
            c.donor.head[0] - a.donor.head[0] > 0.22
                && a.receiver.head[0] - c.receiver.head[0] > 0.22
        );
        assert!(c.donor.open_r < 0.01 && end.donor.open_r > 0.55 && end.receiver.open_l < 0.01);
        assert!(length(sub(c.receiver.gaze, end.receiver.gaze)) > 0.1);
        for r in [106, 114] {
            for f in 1..192 {
                let was = take(f - 1, r);
                let now = take(f, r);
                assert!(
                    length(sub(was.key, now.key)) < 0.058,
                    "key jump on frame {f}"
                );
                assert!(length(sub(was.donor.wrist_r, now.donor.wrist_r)) < 0.070);
                assert!(length(sub(was.receiver.wrist_l, now.receiver.wrist_l)) < 0.070);
            }
        }
    }
}
