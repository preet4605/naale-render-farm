//! World-space blocking for the three-shot Keyroom production take.
//!
//! The original dual-grip rig still owns the entire middle shot. Approach
//! and exit use separate landing tracks; a planted foot is a fixed world
//! transform, not a forward-kinematics foot with an asserted contact flag.
use super::motion::{self, ActorPose, Frame, V};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Performance {
    pub frame: Frame,
    /// Left, right. True iff the foot is supported at its world-space mark.
    pub courier_planted: [bool; 2],
    /// Left, right. True only on the first supported frame after an actual swing.
    pub courier_touchdown: [bool; 2],
    /// Signed pelvis travel on world X relative to the rested handoff mark.
    pub courier_progress: f64,
    /// Trunk heading. The facing used in the original handoff is unchanged.
    pub courier_forward: V,
    /// Left, right. Foot headings change only while those feet are off the floor.
    pub courier_foot_forward: [V; 2],
}

const HOME_X: f64 = 0.923;
const GROUND_ANKLE: f64 = 0.076;
// Reuse lengths from the original rig. The new stage changes timing, not scale.
const THIGH: f64 = 0.454;
const SHIN: f64 = 0.422;
const REACH_MARGIN: f64 = 0.011;
const ARRIVAL_DURATION: u32 = 144;
const EXIT_DURATION: u32 = 180;
const HOLD_REACTION: u32 = 48;
const ARRIVAL_LIFT: [u32; 8] = [12, 28, 42, 56, 70, 84, 98, 112];
const ARRIVAL_LAND: [u32; 8] = [26, 40, 54, 68, 82, 96, 110, 124];
const EXIT_LIFT: [u32; 8] = [HOLD_REACTION, 64, 80, 96, 110, 124, 138, 152];
const EXIT_LAND: [u32; 8] = [62, 78, 94, 108, 122, 136, 150, 164];

fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scale(v: V, k: f64) -> V {
    [v[0] * k, v[1] * k, v[2] * k]
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn length(v: V) -> f64 {
    dot(v, v).sqrt()
}
fn unit(v: V, fallback: V) -> V {
    let n = length(v);
    if n > 1e-10 {
        scale(v, 1.0 / n)
    } else {
        fallback
    }
}
fn mix(a: V, b: V, u: f64) -> V {
    if u <= 0.0 {
        a
    } else if u >= 1.0 {
        b
    } else {
        add(a, scale(sub(b, a), u))
    }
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
    u * u * u * (10.0 + u * (-15.0 + 6.0 * u))
}
fn bump(t: f64, a: f64, b: f64, c: f64) -> f64 {
    ease(t, a, b) - ease(t, b, c)
}
fn y_turn(v: V, radians: f64) -> V {
    let (s, c) = radians.sin_cos();
    [v[0] * c + v[2] * s, v[1], -v[0] * s + v[2] * c]
}
fn rotate(v: V, axis: V, angle: f64) -> V {
    let (s, c) = angle.sin_cos();
    add(
        add(scale(v, c), scale(cross(axis, v), s)),
        scale(axis, (1.0 - c) * dot(axis, v)),
    )
}
fn home_forward() -> V {
    unit([-0.855, 0.0, 0.52], [-1.0, 0.0, 0.0])
}

#[derive(Clone, Copy)]
struct Step {
    foot: usize,
    lift: u32,
    land: u32,
    mark: V,
    yaw: f64,
    height: f64,
    curve: V,
}
#[derive(Clone, Copy)]
struct Foot {
    ankle: V,
    yaw: f64,
    planted: bool,
    touchdown: bool,
    flight: f64,
}
impl Foot {
    fn supported(ankle: V, yaw: f64, touchdown: bool) -> Self {
        Self {
            ankle,
            yaw,
            planted: true,
            touchdown,
            flight: 0.0,
        }
    }
}
fn mark(x: f64, z: f64) -> V {
    [x, GROUND_ANKLE, z]
}
fn ankle_marks(p: ActorPose) -> [V; 2] {
    [p.ankle_l, p.ankle_r]
}

struct Path {
    initial: [V; 2],
    start: V,
    finish: V,
    steps: [Step; 8],
    /// Optional Z centerline modifications at the landing knots.
    depth_at_land: [f64; 8],
}
fn ticks(t: u32, nominal: u32, actual: u32) -> u32 {
    ((u64::from(t) * u64::from(actual) + u64::from(nominal) / 2) / u64::from(nominal)) as u32
}
fn clock(t: u32, nominal: u32, actual: u32) -> f64 {
    f64::from(t) * f64::from(nominal) / f64::from(actual.max(1))
}
fn arrival_path(p: ActorPose, duration: u32, travel: f64) -> Path {
    let home = ankle_marks(p);
    let initial = home.map(|a| add(a, [travel, 0.0, 0.0]));
    let start = add(p.hip, [travel, 0.0, 0.0]);
    let downhill = (initial[1][0] - home[0][0]) / 7.0;
    let steps = std::array::from_fn(|i| {
        let foot = i % 2;
        // Travel of the *leading* foot at each contact. The penultimate and
        // final landings explicitly use the two original handoff floor marks.
        let target = if i >= 6 {
            home[foot]
        } else {
            mark(initial[1][0] - (i + 1) as f64 * downhill, home[foot][2])
        };
        Step {
            foot,
            lift: ticks(ARRIVAL_LIFT[i], ARRIVAL_DURATION, duration),
            land: ticks(ARRIVAL_LAND[i], ARRIVAL_DURATION, duration),
            mark: target,
            yaw: if i >= 6 {
                0.0
            } else {
                -0.315 + (foot as f64 - 0.5) * 0.05
            },
            height: if i == 7 { 0.070 } else { 0.104 },
            curve: [0.0, 0.0, if foot == 0 { 0.024 } else { -0.024 }],
        }
    });
    Path {
        initial,
        start,
        finish: p.hip,
        steps,
        depth_at_land: [0.0; 8],
    }
}

fn exit_yaw(t: f64) -> f64 {
    // Turn downstage through +Z before facing the exit +X. The trunk can turn
    // during a stance, but sole yaw is separately locked to each landing.
    2.225 * ease(t, 46.0, 84.0)
}
fn exit_path(p: ActorPose, duration: u32, travel: f64) -> Path {
    let x = p.hip[0];
    let z = p.hip[2];
    let progresses = [0.073, 0.164, 0.323, 0.483, 0.643, 0.803, 1.0, 1.0];
    let lanes = [0.325, -0.055, 0.218, -0.010, 0.226, -0.010, 0.227, -0.012];
    let steps = std::array::from_fn(|i| {
        let foot = 1 - i % 2;
        let pace_x = travel * progresses[i]
            + match i {
                6 => -0.118,
                7 => 0.118,
                _ => 0.0,
            };
        // The first two swing arcs route around the stationary pivot shoe.
        let curve = match i {
            0 => [-0.100, 0.0, 0.222],
            1 => [0.060, 0.0, -0.048],
            _ => [0.0, 0.0, if foot == 0 { -0.018 } else { 0.018 }],
        };
        Step {
            foot,
            lift: ticks(EXIT_LIFT[i], EXIT_DURATION, duration),
            land: ticks(EXIT_LAND[i], EXIT_DURATION, duration),
            mark: mark(x + pace_x, z + lanes[i]),
            yaw: exit_yaw(f64::from(EXIT_LAND[i]))
                + if i >= 2 {
                    (foot as f64 - 0.5) * 0.04
                } else {
                    0.0
                },
            height: if i >= 7 {
                0.079
            } else if i < 2 {
                0.112
            } else {
                0.103
            },
            curve,
        }
    });
    Path {
        initial: ankle_marks(p),
        start: p.hip,
        finish: add(p.hip, [travel, 0.0, 0.110]),
        steps,
        depth_at_land: [0.055, 0.092, 0.107, 0.110, 0.110, 0.110, 0.110, 0.110],
    }
}
impl Path {
    fn feet(&self, t: u32) -> [Foot; 2] {
        let mut feet = self.initial.map(|a| Foot::supported(a, 0.0, false));
        for step in self.steps {
            if t >= step.land {
                feet[step.foot] = Foot::supported(
                    step.mark,
                    step.yaw,
                    t == step.land && step.land > step.lift + 1,
                );
            } else if t > step.lift {
                let from = feet[step.foot];
                let u = phase(f64::from(t), f64::from(step.lift), f64::from(step.land));
                let glide = ease(u, 0.0, 1.0);
                let flight = (std::f64::consts::PI * u).sin().powi(2);
                let a = add(mix(from.ankle, step.mark, glide), scale(step.curve, flight));
                feet[step.foot] = Foot {
                    ankle: add(a, [0.0, step.height * flight, 0.0]),
                    yaw: from.yaw + (step.yaw - from.yaw) * glide,
                    planted: false,
                    touchdown: false,
                    flight,
                };
            }
        }
        feet
    }
    fn center(&self, t: u32) -> V {
        if t <= self.steps[0].lift {
            return self.start;
        }
        if t >= self.steps[7].land {
            return self.finish;
        }
        // Constant-cadence root motion between contact knots. A harmonic mean
        // of neighboring slopes avoids the stop/go of independent easing at
        // each landing, while the first and last slopes go to zero.
        let mut feet = self.initial;
        let mut times = [0.0; 9];
        let mut xs = [0.0; 9];
        let mut zs = [0.0; 9];
        times[0] = f64::from(self.steps[0].lift);
        xs[0] = self.start[0];
        zs[0] = self.start[2];
        let bias = self.start[0] - (feet[0][0] + feet[1][0]) / 2.0;
        for (i, s) in self.steps.iter().enumerate() {
            feet[s.foot] = s.mark;
            times[i + 1] = f64::from(s.land);
            xs[i + 1] = (feet[0][0] + feet[1][0]) / 2.0 + bias;
            zs[i + 1] = self.start[2] + self.depth_at_land[i];
        }
        xs[8] = self.finish[0];
        zs[8] = self.finish[2];
        let t = f64::from(t);
        let i = (0..8).find(|i| t < times[i + 1]).unwrap_or(7);
        let curve = |nodes: &[f64; 9]| {
            let slope = |j: usize| {
                if j == 0 || j == 8 {
                    return 0.0;
                }
                let a = (nodes[j] - nodes[j - 1]) / (times[j] - times[j - 1]).max(1.0);
                let b = (nodes[j + 1] - nodes[j]) / (times[j + 1] - times[j]).max(1.0);
                if a * b <= 0.0 {
                    0.0
                } else {
                    2.0 * a * b / (a + b)
                }
            };
            let step = times[i + 1] - times[i];
            let u = phase(t, times[i], times[i + 1]);
            let u2 = u * u;
            let u3 = u2 * u;
            (2.0 * u3 - 3.0 * u2 + 1.0) * nodes[i]
                + (u3 - 2.0 * u2 + u) * step * slope(i)
                + (-2.0 * u3 + 3.0 * u2) * nodes[i + 1]
                + (u3 - u2) * step * slope(i + 1)
        };
        [curve(&xs), self.start[1], curve(&zs)]
    }
}

/// Solve the knee against the realized ankle mark. The pelvis has already
/// yielded if either leg would overreach, so a contact point never gets clamped.
fn knee(root: V, ankle: V, old_pole: V) -> V {
    let down = sub(ankle, root);
    let axis = unit(down, [0.0, -1.0, 0.0]);
    let d = length(down).max(1e-10);
    let projected = |v: V| sub(v, scale(axis, dot(axis, v)));
    let plane = unit(
        projected(old_pole),
        unit(projected([0.0, 0.0, 1.0]), [1.0, 0.0, 0.0]),
    );
    let n = (d * d + THIGH * THIGH - SHIN * SHIN) / (2.0 * d);
    let bend = (THIGH * THIGH - n * n).max(0.0).sqrt();
    add(root, add(scale(axis, n), scale(plane, bend)))
}
fn stride(feet: [Foot; 2], heading: V) -> f64 {
    (dot(sub(feet[0].ankle, feet[1].ankle), heading) / 0.46).clamp(-1.0, 1.0)
}
fn settle_root(center: V, feet: [Foot; 2], pace: f64, pivot: f64) -> V {
    let flight = feet[0].flight.max(feet[1].flight);
    let supporting_z = if feet[0].planted {
        feet[0].ankle[2]
    } else {
        feet[1].ankle[2]
    };
    // During the pivot the two lateral lanes swap. Displace toward the
    // actual supported side, not a permanently left- or right-signed sway.
    let transfer = ((supporting_z - center[2]) / 0.12).clamp(-1.0, 1.0)
        * flight
        * (0.022 * pace + 0.009 * pivot);
    add(
        center,
        [
            0.0,
            pace * (0.033 * flight - 0.016) - 0.018 * pivot,
            transfer,
        ],
    )
}
#[derive(Clone, Copy)]
struct Acting {
    pelvis_yaw: f64,
    shoulder_yaw: f64,
    lean: f64,
    arms: [f64; 2],
}
fn articulated(base: ActorPose, mut root: V, feet: [Foot; 2], a: Acting) -> ActorPose {
    let hip_local = [base.hip_l, base.hip_r].map(|p| y_turn(sub(p, base.hip), a.pelvis_yaw));
    // Radial reach limit for both floor anchors; do not use stretched bones
    // or slide a planted shoe to accommodate an overlong authored stride.
    for i in 0..2 {
        let ankle = feet[i].ankle;
        let h = add(root, hip_local[i]);
        let dx = h[0] - ankle[0];
        let dz = h[2] - ankle[2];
        let max_y = ((THIGH + SHIN - REACH_MARGIN).powi(2) - dx * dx - dz * dz)
            .max(0.0001)
            .sqrt();
        root[1] = root[1].min(ankle[1] + max_y - hip_local[i][1]);
    }
    let hip_l = add(root, hip_local[0]);
    let hip_r = add(root, hip_local[1]);
    let ankles = feet.map(|f| f.ankle);
    let heading = y_turn(home_forward(), a.shoulder_yaw);
    let side = [heading[2], 0.0, -heading[0]];
    let upper = |v: V| {
        add(
            root,
            rotate(y_turn(sub(v, base.hip), a.shoulder_yaw), side, a.lean),
        )
    };
    let shoulder_l = upper(base.shoulder_l);
    let shoulder_r = upper(base.shoulder_r);
    let arm_l = |v| {
        add(
            shoulder_l,
            rotate(sub(upper(v), shoulder_l), side, a.arms[0]),
        )
    };
    let arm_r = |v| {
        add(
            shoulder_r,
            rotate(sub(upper(v), shoulder_r), side, a.arms[1]),
        )
    };
    let pole_l = y_turn(sub(base.knee_l, base.hip_l), a.pelvis_yaw);
    let pole_r = y_turn(sub(base.knee_r, base.hip_r), a.pelvis_yaw);
    ActorPose {
        hip: root,
        chest: upper(base.chest),
        head: upper(base.head),
        shoulder_l,
        elbow_l: arm_l(base.elbow_l),
        wrist_l: arm_l(base.wrist_l),
        shoulder_r,
        elbow_r: arm_r(base.elbow_r),
        wrist_r: arm_r(base.wrist_r),
        knee_l: knee(hip_l, ankles[0], pole_l),
        ankle_l: ankles[0],
        knee_r: knee(hip_r, ankles[1], pole_r),
        ankle_r: ankles[1],
        gaze: y_turn(base.gaze, a.shoulder_yaw),
        hip_l,
        hip_r,
        pinch_l: arm_l(base.pinch_l),
        pinch_r: arm_r(base.pinch_r),
        open_l: base.open_l,
        open_r: base.open_r,
    }
}

fn performance(frame: Frame, feet: [Foot; 2], heading: V) -> Performance {
    Performance {
        courier_progress: frame.receiver.hip[0] - HOME_X,
        frame,
        courier_planted: feet.map(|f| f.planted),
        courier_touchdown: feet.map(|f| f.touchdown),
        courier_forward: heading,
        courier_foot_forward: feet.map(|f| y_turn(home_forward(), f.yaw)),
    }
}
fn standing(frame: Frame) -> Performance {
    performance(
        frame,
        ankle_marks(frame.receiver).map(|a| Foot::supported(a, 0.0, false)),
        home_forward(),
    )
}
fn arrival(frame: u32, duration: u32, travel: f64) -> Performance {
    let mut take = motion::sample(0, 36, 75, 106, 143);
    let t = clock(frame, ARRIVAL_DURATION, duration);
    if t >= 134.0 {
        return standing(take);
    }
    let home = take.receiver;
    let path = arrival_path(home, duration, travel);
    let feet = path.feet(frame);
    let pace = ease(t, 12.0, 30.0) - ease(t, 109.0, 133.0);
    let yaw = -0.34 * (ease(t, 8.0, 28.0) - ease(t, 103.0, 134.0));
    let stride = stride(feet, y_turn(home_forward(), yaw));
    let actions = Acting {
        pelvis_yaw: yaw - 0.038 * pace * stride,
        shoulder_yaw: yaw + 0.046 * pace * stride,
        lean: 0.059 * pace - 0.023 * bump(t, 113.0, 124.0, 134.0),
        arms: [0.23 * pace * stride, -0.21 * pace * stride],
    };
    let center = settle_root(path.center(frame), feet, pace, 0.0);
    let mut courier = articulated(home, center, feet, actions);
    let peer = unit(sub(take.donor.head, courier.head), home.gaze);
    let road = unit(add(y_turn(home_forward(), yaw), [0.0, -0.035, 0.0]), peer);
    let glance = mix(road, peer, ease(t, 51.0, 102.0));
    courier.gaze = unit(
        mix(home.gaze, glance, 0.62 * (1.0 - ease(t, 112.0, 134.0))),
        home.gaze,
    );
    let clerk_look = unit(sub(courier.head, take.donor.head), take.donor.gaze);
    take.donor.gaze = unit(
        mix(
            take.donor.gaze,
            clerk_look,
            0.31 * bump(t, 11.0, 82.0, 134.0),
        ),
        take.donor.gaze,
    );
    take.receiver = courier;
    performance(take, feet, y_turn(home_forward(), actions.shoulder_yaw))
}
fn departure(frame: u32, duration: u32, travel: f64) -> Performance {
    let mut take = motion::sample(191, 36, 75, 106, 143);
    if frame == 0 {
        return standing(take);
    }
    let t = clock(frame, EXIT_DURATION, duration);
    let home = take.receiver;
    let path = exit_path(home, duration, travel);
    let feet = path.feet(frame);
    let inspect = bump(t, 1.0, 16.0, 35.0);
    let acquaint = bump(t, 27.0, 39.0, 56.0);
    let pace = ease(t, 55.0, 82.0) - ease(t, 150.0, 173.0);
    let pivot = bump(t, 46.0, 60.0, 83.0);
    let yaw = exit_yaw(t);
    let stride = stride(feet, y_turn(home_forward(), yaw));
    let actions = Acting {
        pelvis_yaw: yaw - 0.033 * pace * stride,
        shoulder_yaw: yaw + 0.048 * pace * stride + 0.055 * acquaint,
        lean: 0.048 * inspect + 0.063 * pace,
        arms: [
            -0.073 * inspect + 0.027 * pace * stride,
            -0.21 * pace * stride - 0.080 * pivot,
        ],
    };
    let center = settle_root(path.center(frame), feet, pace, pivot);
    let mut courier = articulated(home, center, feet, actions);
    let bow = unit(sub(courier.pinch_l, courier.head), home.gaze);
    let path_look = unit(
        add(
            y_turn(home_forward(), exit_yaw(t + 9.0)),
            [0.0, -0.045, 0.0],
        ),
        home.gaze,
    );
    let thought = unit(mix(home.gaze, bow, 0.81 * inspect), home.gaze);
    courier.gaze = unit(mix(thought, path_look, ease(t, 26.0, 72.0)), home.gaze);
    take.key = courier.pinch_l;
    take.key_heading += 0.14 * inspect - 0.17 * ease(t, 49.0, 84.0) + 0.10 * stride * pace;
    take.receiver_grip = Some(courier.pinch_l);
    take.receiver = courier;
    performance(take, feet, y_turn(home_forward(), actions.shoulder_yaw))
}

/// Sample the authored three-shot take at a zero-based frame. The handoff
/// interval consumes release timing; approach and departure do not read it.
pub fn sample(
    frame: u32,
    cuts: [u32; 2],
    frame_count: u32,
    release: u32,
    travel: f64,
) -> Performance {
    let a = cuts[0];
    let b = cuts[1];
    // Useful for callers exploring the sampler directly. The production
    // schema uses the full authored durations and an in-range travel value.
    let travel = if travel.is_finite() {
        travel.clamp(2.0, 3.6)
    } else {
        3.0
    };
    if frame < a {
        arrival(frame, a, travel)
    } else if frame < b {
        standing(motion::sample(
            frame - a,
            36,
            75,
            release.saturating_sub(a),
            143,
        ))
    } else {
        let duration = frame_count.saturating_sub(b).max(1);
        departure(frame.saturating_sub(b).min(duration - 1), duration, travel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const CUTS: [u32; 2] = [144, 336];
    const TOTAL: u32 = 516;
    fn shot(f: u32, release: u32) -> Performance {
        sample(f, CUTS, TOTAL, release, 3.0)
    }
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} != {b}");
    }

    #[test]
    fn handoff_shot_calls_original_sampler_without_remapping_its_pose() {
        for release in [250, 258] {
            for f in CUTS[0]..CUTS[1] {
                let expected = motion::sample(f - CUTS[0], 36, 75, release - CUTS[0], 143);
                let actual = shot(f, release);
                assert_eq!(actual.frame, expected, "f{f}");
                assert_eq!(actual.courier_foot_forward, [home_forward(); 2]);
                assert_eq!(actual.courier_planted, [true; 2]);
                assert_eq!(actual.courier_touchdown, [false; 2]);
            }
        }
    }

    #[test]
    fn both_cuts_match_full_body_prop_and_floor_pose() {
        for release in [250, 258] {
            for cut in CUTS {
                assert_eq!(shot(cut - 1, release), shot(cut, release), "cut f{cut}");
            }
            let taken = shot(CUTS[1], release);
            assert_eq!(taken.frame.key, taken.frame.receiver.pinch_l);
            assert_eq!(taken.frame.owner, "receiver");
        }
    }

    #[test]
    fn retake_cannot_perturb_approach_exit_or_the_locked_handoff_regions() {
        let mut changed = 0;
        for f in 0..TOTAL {
            let p = shot(f, 250);
            let q = shot(f, 258);
            if (250..287).contains(&f) {
                changed += usize::from(p != q);
            } else {
                assert_eq!(p, q, "unchanged frame {f}");
            }
        }
        assert!(changed >= 28);
        for f in 0..=motion::RECOVERY_FRAMES {
            assert_eq!(shot(250 + f, 250), shot(258 + f, 258), "recovery +{f}");
        }
    }

    #[test]
    fn exact_landing_list_has_no_idle_or_synthetic_contacts() {
        let mut contacts = Vec::new();
        for f in 1..TOTAL {
            let a = shot(f - 1, 250);
            let b = shot(f, 250);
            for i in 0..2 {
                let touchdown = b.courier_planted[i] && !a.courier_planted[i];
                assert_eq!(b.courier_touchdown[i], touchdown, "f{f} foot{i}");
                if touchdown {
                    contacts.push((f, i));
                }
            }
        }
        assert_eq!(
            contacts,
            [
                (26, 0),
                (40, 1),
                (54, 0),
                (68, 1),
                (82, 0),
                (96, 1),
                (110, 0),
                (124, 1),
                (398, 1),
                (414, 0),
                (430, 1),
                (444, 0),
                (458, 1),
                (472, 0),
                (486, 1),
                (500, 0),
            ]
        );
    }

    #[test]
    fn sole_transforms_are_locked_until_lift_and_have_real_swing_clearance() {
        let mut high: f64 = 0.0;
        for f in 1..TOTAL {
            let a = shot(f - 1, 250);
            let b = shot(f, 250);
            assert!(
                b.courier_planted[0] || b.courier_planted[1],
                "airborne at f{f}"
            );
            for i in 0..2 {
                let now = ankle_marks(b.frame.receiver)[i];
                if b.courier_planted[i] {
                    assert_eq!(now[1], GROUND_ANKLE);
                    if a.courier_planted[i] {
                        assert_eq!(now, ankle_marks(a.frame.receiver)[i], "foot slide f{f}:{i}");
                        assert_eq!(
                            b.courier_foot_forward[i], a.courier_foot_forward[i],
                            "foot twist f{f}:{i}"
                        );
                    }
                } else {
                    assert!(now[1] > GROUND_ANKLE, "fake swing at f{f}:{i}");
                    high = high.max(now[1] - GROUND_ANKLE);
                }
                near(length(b.courier_foot_forward[i]), 1.0);
            }
        }
        assert!((0.105..0.12).contains(&high));
    }

    #[test]
    fn gait_preserves_arm_and_leg_lengths_and_realized_key_grip() {
        for travel in [2.0, 3.0, 3.6] {
            for f in 0..TOTAL {
                let take = sample(f, CUTS, TOTAL, 250, travel);
                let p = take.frame.receiver;
                near(length(sub(p.knee_l, p.hip_l)), THIGH);
                near(length(sub(p.knee_r, p.hip_r)), THIGH);
                near(length(sub(p.ankle_l, p.knee_l)), SHIN);
                near(length(sub(p.ankle_r, p.knee_r)), SHIN);
                near(length(sub(p.elbow_l, p.shoulder_l)), 0.342);
                near(length(sub(p.elbow_r, p.shoulder_r)), 0.342);
                near(length(sub(p.wrist_l, p.elbow_l)), 0.314);
                near(length(sub(p.wrist_r, p.elbow_r)), 0.314);
                near(length(sub(p.pinch_l, p.wrist_l)), 0.107);
                near(length(sub(p.pinch_r, p.wrist_r)), 0.107);
                near(length(p.gaze), 1.0);
                assert!((0.76..0.94).contains(&p.hip[1]), "pelvis f{f}: {:?}", p.hip);
                if f >= CUTS[1] {
                    assert_eq!(take.frame.receiver_grip, Some(p.pinch_l));
                    assert_eq!(take.frame.key, p.pinch_l);
                    assert_eq!(take.frame.donor_grip, None);
                }
            }
        }
    }

    #[test]
    fn turning_boots_take_separate_paths_around_the_planted_shoe() {
        // Conservative horizontal envelope of each native boot sole. 48
        // search directions give a separating projection even when the
        // swinging and supporting feet are at the same height.
        for travel in [2.0, 2.4, 3.0, 3.6] {
            for f in 384..=430 {
                let take = sample(f, CUTS, TOTAL, 250, travel);
                let face = take.courier_foot_forward;
                let feet = ankle_marks(take.frame.receiver);
                let centers = [0, 1].map(|i| add(feet[i], scale(face[i], 0.047)));
                let between = sub(centers[0], centers[1]);
                let gap = (0..48)
                    .map(|i| {
                        let t = std::f64::consts::PI * f64::from(i) / 48.0;
                        let d = [t.cos(), 0.0, t.sin()];
                        let radius = |v: V| {
                            let side = [v[2], 0.0, -v[0]];
                            (0.065 * dot(d, side)).hypot(0.127 * dot(d, v))
                        };
                        dot(d, between).abs() - radius(face[0]) - radius(face[1])
                    })
                    .fold(f64::NEG_INFINITY, f64::max);
                assert!(
                    gap > 0.010,
                    "boots cross at f{f} with {travel}m travel: gap {gap}m"
                );
            }
        }
    }

    #[test]
    fn reaction_pivot_and_walk_each_have_a_distinct_spatial_purpose() {
        near(shot(0, 250).courier_progress, 3.0);
        near(shot(143, 250).courier_progress, 0.0);
        let before = shot(CUTS[1], 250);
        let noticing = shot(CUTS[1] + 16, 250);
        assert_eq!(
            ankle_marks(before.frame.receiver),
            ankle_marks(noticing.frame.receiver)
        );
        assert!(
            length(sub(
                before.frame.receiver.gaze,
                noticing.frame.receiver.gaze
            )) > 0.12
        );
        for t in 0..HOLD_REACTION {
            near(
                shot(CUTS[1] + t, 250).courier_progress,
                before.courier_progress,
            );
        }
        let leaving = shot(424, 250);
        assert!(before.courier_forward[0] < -0.8 && leaving.courier_forward[0] > 0.8);
        let end = shot(TOTAL - 1, 250);
        near(end.courier_progress, 3.0);
        assert_eq!(shot(510, 250), end);
        assert!((end.frame.key[0] - before.frame.key[0]) > 3.4);
    }
}
