use super::model::*;
use std::collections::BTreeMap;

pub(super) const FIXTURES: &[&str] = &[
    "quiet-retained",
    "quiet-release",
    "quiet-retract",
    "drive-free",
    "drive-blocked",
    "kinematic-blocked",
    "mass-light",
    "mass-heavy",
    "friction-low",
    "friction-high",
    "gap-open",
    "gap-blocked",
];
fn model(id: &str, mode: Mode, p: V, shape: Shape) -> Body {
    Body {
        id: id.into(),
        mode,
        position_m: p,
        rotation_xyzw: IDENTITY,
        velocity_mps: ZERO,
        mass_kg: if mode == Mode::Dynamic { 1. } else { 0. },
        friction: 0.40,
        restitution: 0.04,
        lock_rotation: false,
        ccd: mode == Mode::Dynamic,
        colliders: vec![Collider {
            id: "main".into(),
            offset_m: ZERO,
            rotation_xyzw: IDENTITY,
            shape,
        }],
    }
}
fn box_(id: &str, mode: Mode, p: V, half_m: V) -> Body {
    model(id, mode, p, Shape::Box { half_m })
}
fn ball(id: &str, p: V, radius_m: f32) -> Body {
    model(id, Mode::Dynamic, p, Shape::Ball { radius_m })
}
fn fit(id: &str, mode: Mode, p: V, mut shapes: Vec<(&str, V, V)>) -> Body {
    let mut b = box_(id, mode, p, [0.1; 3]);
    b.colliders = shapes
        .drain(..)
        .map(|(id, offset_m, half_m)| Collider {
            id: id.into(),
            offset_m,
            rotation_xyzw: IDENTITY,
            shape: Shape::Box { half_m },
        })
        .collect();
    b
}
fn tint(l: &mut Look, name: &str, srgb: V) {
    l.colors.insert(name.into(), srgb);
}
pub(super) fn fixture(name: &str) -> Result<Plan, String> {
    if !FIXTURES.contains(&name) {
        return Err(format!("E_PHYSICS_EXAMPLE: choose {}", FIXTURES.join(", ")));
    }
    let ground = box_("ground", Mode::Fixed, [0., -0.13, 0.], [4.0, 0.13, 3.4]);
    let mut w = World {
        ticks: 600,
        gravity_mps2: [0., -9.81, 0.],
        bodies: vec![ground],
        actions: vec![],
    };
    let mut l = Look {
        eye_m: [2.8, 2.1, 6.15],
        target_m: [0., 0.66, -0.03],
        fov_deg: 29.,
        workshop: false,
        fx: true,
        colors: BTreeMap::new(),
    };
    tint(&mut l, "ground", [0.13, 0.20, 0.23]);
    match name {
        "quiet-retained" | "quiet-release" | "quiet-retract" => {
            w.ticks = 720;
            l.eye_m = [2.15, 2.33, 5.38];
            l.target_m = [0., 0.70, -0.16];
            l.fov_deg = 35.;
            l.workshop = true;
            w.bodies.push(fit(
                "catch-pad",
                Mode::Fixed,
                [0., 0.096, 0.],
                vec![
                    ("tray", [0., 0., 0.], [1.6, 0.096, 0.77]),
                    ("rear", [0., 0.143, -0.75], [1.6, 0.047, 0.02]),
                    ("left", [-1.57, 0.128, 0.], [0.03, 0.032, 0.72]),
                    ("right", [1.57, 0.128, 0.], [0.03, 0.032, 0.72]),
                ],
            ));
            w.bodies.push(fit(
                "frame",
                Mode::Fixed,
                [0., 0., 0.],
                vec![
                    ("left-post", [-1.19, 0.691, -0.35], [0.073, 0.50, 0.08]),
                    ("right-post", [1.15, 0.692, -0.35], [0.072, 0.50, 0.08]),
                    ("back-bar", [-0.02, 1.19, -0.36], [1.20, 0.047, 0.08]),
                    ("front-right", [1.15, 0.659, 0.28], [0.072, 0.47, 0.07]),
                ],
            ));
            // Only the left leaf is removed. The right-hand witness shares no moving support.
            let m = if name == "quiet-retract" {
                Mode::Kinematic
            } else {
                Mode::Fixed
            };
            let mut shelf = box_("release-shelf", m, [-0.62, 1.04, 0.02], [0.52, 0.047, 0.33]);
            shelf.friction = 0.08;
            w.bodies.push(shelf);
            w.bodies.push(box_(
                "retained-shelf",
                Mode::Fixed,
                [0.67, 1.04, 0.04],
                [0.45, 0.047, 0.32],
            ));
            let mut drop = ball("terracotta", [-0.54, 1.305, 0.07], 0.215);
            drop.friction = 0.27;
            drop.restitution = 0.22;
            drop.mass_kg = 0.75;
            let mut still = ball("jade", [0.68, 1.274, 0.12], 0.183);
            still.mass_kg = 0.65;
            still.restitution = 0.08;
            w.bodies.push(drop);
            w.bodies.push(still);
            w.bodies.push(box_(
                "landing-marker",
                Mode::Fixed,
                [0.37, 0.195, 0.67],
                [0.40, 0.003, 0.034],
            ));
            if name == "quiet-release" {
                w.actions.push(Action::Remove {
                    id: "leaf-release".into(),
                    body: "release-shelf".into(),
                    tick: 240,
                });
            }
            if name == "quiet-retract" {
                w.actions.push(Action::Move {
                    id: "leaf-retract".into(),
                    body: "release-shelf".into(),
                    start_tick: 210,
                    end_tick: 266,
                    to_m: [-0.62, 1.04, -1.03],
                });
            }
            for (id, c) in [
                ("catch-pad", [0.235, 0.37, 0.41]),
                ("frame", [0.64, 0.43, 0.23]),
                ("release-shelf", [0.72, 0.51, 0.27]),
                ("retained-shelf", [0.44, 0.57, 0.56]),
                ("terracotta", [0.90, 0.46, 0.27]),
                ("jade", [0.28, 0.65, 0.55]),
                ("landing-marker", [0.85, 0.73, 0.42]),
            ] {
                tint(&mut l, id, c);
            }
        }
        "drive-free" | "drive-blocked" | "kinematic-blocked" => {
            w.ticks = 480;
            w.gravity_mps2 = ZERO;
            l.eye_m = [1.5, 2.27, 6.10];
            l.target_m = [0.2, 0.28, 0.];
            l.fov_deg = 32.;
            let m = if name == "kinematic-blocked" {
                Mode::Kinematic
            } else {
                Mode::Dynamic
            };
            let mut a = box_("sender", m, [-1.2, 0.28, 0.], [0.20, 0.27, 0.23]);
            a.lock_rotation = m == Mode::Dynamic;
            a.friction = 0.;
            let mut b = box_(
                "receiver",
                Mode::Dynamic,
                [-0.44, 0.28, 0.],
                [0.22, 0.27, 0.23],
            );
            b.lock_rotation = true;
            b.friction = 0.;
            w.bodies.push(a);
            w.bodies.push(b);
            // The blocked case is the same input with a third, fixed body in the receiver's path.
            if name != "drive-free" {
                w.bodies.push(box_(
                    "stop",
                    Mode::Fixed,
                    [0.15, 0.28, 0.],
                    [0.13, 0.28, 0.47],
                ));
                tint(&mut l, "stop", [0.46, 0.47, 0.51]);
            }
            if m == Mode::Dynamic {
                w.actions.push(Action::Force {
                    id: "same-push".into(),
                    body: "sender".into(),
                    start_tick: 72,
                    end_tick: 290,
                    force_n: [1.55, 0., 0.],
                });
            } else {
                w.actions.push(Action::Move {
                    id: "authored-path".into(),
                    body: "sender".into(),
                    start_tick: 72,
                    end_tick: 290,
                    to_m: [0.45, 0.28, 0.],
                });
            }
            tint(&mut l, "sender", [0.86, 0.50, 0.20]);
            tint(&mut l, "receiver", [0.25, 0.64, 0.57]);
        }
        "mass-light" | "mass-heavy" => {
            w.ticks = 240;
            w.gravity_mps2 = ZERO;
            let mut b = box_(
                "measure",
                Mode::Dynamic,
                [-0.7, 0.30, 0.],
                [0.17, 0.24, 0.17],
            );
            b.mass_kg = if name == "mass-light" { 1. } else { 2. };
            b.lock_rotation = true;
            w.bodies.push(b);
            w.actions.push(Action::Force {
                id: "equal-push".into(),
                body: "measure".into(),
                start_tick: 0,
                end_tick: 120,
                force_n: [1.2, 0., 0.],
            });
        }
        "friction-low" | "friction-high" => {
            w.ticks = 360;
            let mu = if name == "friction-low" { 0.07 } else { 0.80 };
            w.bodies[0].friction = mu;
            let mut b = box_(
                "measure",
                Mode::Dynamic,
                [-0.8, 0.121, 0.],
                [0.17, 0.12, 0.14],
            );
            b.restitution = 0.;
            b.lock_rotation = true;
            b.velocity_mps = [1.2, 0., 0.];
            b.friction = mu;
            w.bodies.push(b);
        }
        "gap-open" | "gap-blocked" => {
            w.ticks = 360;
            let mut rails = vec![
                ("left", [-0.42, 0., 0.], [0.18, 0.055, 0.56]),
                ("right", [0.42, 0., 0.], [0.18, 0.055, 0.56]),
            ];
            if name == "gap-blocked" {
                rails.push(("occluding-proxy", ZERO, [0.242, 0.055, 0.56]));
            }
            w.bodies
                .push(fit("opening", Mode::Fixed, [0., 0.74, 0.], rails));
            w.bodies.push(ball("measure", [0., 1.33, 0.], 0.13));
        }
        _ => return Err("unknown fixture".into()),
    }
    let p = Plan {
        version: 1,
        id: name.into(),
        revision: 0,
        world: w,
        look: l,
    };
    validate(&p)?;
    Ok(p)
}
