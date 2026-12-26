//! The key room: a night-station clerk passes the last key to a courier.
//! Everything visible is named, editable solid geometry in the native Pipe scene.
//! Blocking is in metres, Y up and +Z downstage. Only this emitter changes axes.
use super::motion::{ActorPose, Frame, V};
use super::production_motion::Performance;
use super::production_project::{Production, Shot as ProductionShot};
use super::production_sound::Mouth;
use super::project::{Project, Shot};
use std::f64::consts::{PI, TAU};
use std::fmt::Write as _;

const FRONT: V = [0., 0., 1.];
const UP: V = [0., 1., 0.];
fn plus(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] + b[i])
}
fn minus(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
fn times(a: V, t: f64) -> V {
    a.map(|x| x * t)
}
fn dot(a: V, b: V) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn norm(a: V) -> V {
    times(a, 1. / dot(a, a).sqrt().max(1e-10))
}
fn lerp(a: V, b: V, t: f64) -> V {
    if t <= 0. {
        a
    } else if t >= 1. {
        b
    } else {
        plus(a, times(minus(b, a), t))
    }
}
fn xyz(v: V) -> String {
    format!("({:.5},{:.5},{:.5})", v[0], -v[2], v[1])
}
fn basis(fwd: V) -> (V, V, V) {
    let f = norm(fwd);
    let r = norm([f[2], 0., -f[0]]);
    (r, cross(f, r), f)
}
fn local(o: V, fwd: V, x: f64, y: f64, z: f64) -> V {
    let (r, u, f) = basis(fwd);
    plus(o, plus(times(r, x), plus(times(u, y), times(f, z))))
}
fn aim(fwd: V) -> String {
    let f = norm(fwd);
    let pitch = -f[1].clamp(-1., 1.).asin().to_degrees();
    let yaw = f[0].atan2(f[2]).to_degrees();
    format!(" | rot({pitch:.5},0,0) | rot(0,0,{yaw:.5})")
}
/// Evaluated lens pose, still in the public project's Y-up frame. A cut starts
/// on the new shot's exact first pose; no interpolation crosses the edit.
pub fn camera_at(shot: &Shot, frame_number: u32) -> (V, V) {
    let intervals = shot.end.saturating_sub(shot.start).saturating_sub(1).max(1);
    let t =
        (f64::from(frame_number.saturating_sub(shot.start)) / f64::from(intervals)).clamp(0., 1.);
    let t = t * t * (3. - 2. * t);
    (
        lerp(shot.eye, shot.end_eye, t),
        lerp(shot.target, shot.end_target, t),
    )
}

#[derive(Clone, Copy)]
struct Mat(&'static str, u32, f32, f32);
const PAINT: Mat = Mat("station_petrol_plaster", 0x405c60, 0., 0.91);
const DADO: Mat = Mat("cypress_enamel", 0x304b50, 0.04, 0.68);
const FRAME: Mat = Mat("weathered_green_joinery", 0x253e43, 0.05, 0.62);
const RAIL: Mat = Mat("aged_bronze", 0x876d4b, 0.32, 0.52);
const FLOOR: Mat = Mat("graphite_terrazzo", 0x546461, 0.03, 0.82);
const GROUT: Mat = Mat("terrazzo_joints", 0x424f50, 0., 0.90);
const SHADOW: Mat = Mat("soft_contact_tone", 0x3e5050, 0., 0.97);
const DOOR: Mat = Mat("midnight_door", 0x345451, 0.04, 0.63);
const GLASS: Mat = Mat("slate_blue_frosted_glass", 0x79999d, 0.10, 0.43);
const LAMP: Mat = Mat("honey_opal_glass", 0xffdb9a, 0., 0.32);
const DARK: Mat = Mat("blackened_fixtures", 0x293536, 0.17, 0.57);
const INK: Mat = Mat("face_ink", 0x31272d, 0., 0.78);
const EYES: Mat = Mat("warm_eye_white", 0xead6c4, 0., 0.55);
const GOLD: Mat = Mat("key_hammered_brass", 0xf7bd48, 0.47, 0.31);
const POLISH: Mat = Mat("key_polished_edge", 0xffda6c, 0.39, 0.28);
const TEAL: Mat = Mat("clerk_petrol_twill", 0x33737b, 0., 0.76);
const BLUE: Mat = Mat("clerk_deep_navy", 0x23434d, 0., 0.83);
const SEAGLASS: Mat = Mat("clerk_bound_edges", 0x74a4a3, 0., 0.78);
const TROUSERS: Mat = Mat("clerk_slate_wool", 0x394853, 0., 0.90);
const LEATHER: Mat = Mat("clerk_oxblood_leather", 0x513e38, 0.04, 0.62);
const TAN: Mat = Mat("clerk_skin", 0xb97652, 0., 0.74);
const GREY: Mat = Mat("clerk_pepper_hair", 0x555552, 0., 0.86);
const SILVER: Mat = Mat("clerk_silver_temples", 0xa09c8c, 0., 0.86);
const CORAL: Mat = Mat("courier_cinnabar_jacket", 0xc7674b, 0., 0.79);
const RUST: Mat = Mat("courier_terracotta_trim", 0x904b40, 0., 0.83);
const SCARF: Mat = Mat("courier_oat_scarf", 0xe5b87e, 0., 0.91);
const SCARF_HEM: Mat = Mat("courier_scarf_hem", 0xbd8c59, 0., 0.90);
const PLUM: Mat = Mat("courier_charcoal_denim", 0x474650, 0., 0.91);
const BROWN: Mat = Mat("courier_chestnut_boots", 0x704938, 0.03, 0.64);
const PEACH: Mat = Mat("courier_skin", 0xd89c75, 0., 0.76);
const HAIR: Mat = Mat("courier_dark_auburn_hair", 0x493538, 0., 0.81);
const MOUTH: Mat = Mat("soft_lip_line", 0x885145, 0., 0.80);

struct Set(String);
impl Set {
    fn part(&mut self, n: &str, shape: &str, m: Mat) {
        let rgb = [m.1 >> 16 & 255, m.1 >> 8 & 255, m.1 & 255].map(|v| f64::from(v) / 255.);
        let glow = if m.0 == LAMP.0 {
            ",emissive=(1,0.66,0.26),emissive_strength=0.38"
        } else {
            ""
        };
        writeln!(self.0,"{n} = {shape} | mat(\"{}\",color=({:.4},{:.4},{:.4}),metallic={:.3},roughness={:.3}{glow})",m.0,rgb[0],rgb[1],rgb[2],m.2,m.3).unwrap();
    }
    fn brick(&mut self, n: &str, c: V, size: V, m: Mat) {
        self.part(
            n,
            &format!(
                "box({:.5},{:.5},{:.5},at={})",
                size[0],
                size[2],
                size[1],
                xyz(c)
            ),
            m,
        );
    }
    /// All sizes are radii, with width/up/depth in a facing local frame.
    fn oval(&mut self, n: &str, c: V, size: V, face: V, m: Mat) {
        self.part(
            n,
            &format!(
                "sphere(1,segs=12,rings=7) | scale({:.5},{:.5},{:.5}){} | move{}",
                size[0],
                size[2],
                size[1],
                aim(face),
                xyz(c)
            ),
            m,
        );
    }
    fn rod(&mut self, n: &str, a: V, b: V, r0: f64, r1: f64, m: Mat) {
        let d = minus(b, a);
        let h = dot(d, d).sqrt();
        if h < 0.00005 {
            return;
        }
        // From native +Z to the endpoint direction, independent of Euler convention.
        let tilt = (d[1] / h).clamp(-1., 1.).acos().to_degrees();
        let az = (-d[2]).atan2(d[0]).to_degrees();
        self.part(n,&format!("cone({r0:.5},{r1:.5},{h:.5},segs=14) | rot(0,{tilt:.5},0) | rot(0,0,{az:.5}) | move{}",xyz(lerp(a,b,0.5))),m);
    }
    /// A cut garment section, rounded at the shoulder or calf and narrowed at
    /// the hem. The solid follows the moving bone rather than joining two balls.
    fn tailored(&mut self, n: &str, a: V, b: V, profile: &[(f64, f64)], m: Mat) {
        let d = minus(b, a);
        let h = dot(d, d).sqrt();
        if h < 0.00005 {
            return;
        }
        let tilt = (d[1] / h).clamp(-1., 1.).acos().to_degrees();
        let az = (-d[2]).atan2(d[0]).to_degrees();
        let mut g = "revolve([".to_owned();
        for (i, &(t, r)) in profile.iter().enumerate() {
            if i != 0 {
                g.push(',')
            }
            write!(g, "({r:.5},{:.5})", h * (t - 0.5)).unwrap();
        }
        write!(
            g,
            "],segs=16) | rot(0,{tilt:.5},0) | rot(0,0,{az:.5}) | move{}",
            xyz(lerp(a, b, 0.5))
        )
        .unwrap();
        self.part(n, &g, m);
    }
    /// Upright shaped clothing, joinery or shoes. Each level can be off-centre.
    fn stack(&mut self, n: &str, face: V, levels: &[(V, f64, f64)], m: Mat) {
        let (r, _, f) = basis([face[0], 0., face[2]]);
        let mut s = "loft([".to_owned();
        for (i, &(o, w, d)) in levels.iter().enumerate() {
            if i != 0 {
                s.push(',')
            }
            write!(s, "({:.5},[", o[1]).unwrap();
            for k in 0..12 {
                let t = TAU * (k as f64 + 0.5) / 12.;
                let q = plus(o, plus(times(r, w * t.cos()), times(f, -d * t.sin())));
                if k != 0 {
                    s.push(',')
                }
                write!(s, "({:.5},{:.5})", q[0], -q[2]).unwrap();
            }
            s.push_str("])");
        }
        s.push_str("])");
        self.part(n, &s, m);
    }
    /// A head-local or neck-local lathe with elliptical, independently offset levels.
    fn sculpt(&mut self, n: &str, o: V, face: V, levels: &[(f64, f64, f64, f64)], m: Mat) {
        self.part(
            n,
            &format!("{}{} | move{}", local_sculpt(levels), aim(face), xyz(o)),
            m,
        );
    }
    /// Real extruded silhouettes on a vertical local plane; not billboards.
    fn panel(&mut self, n: &str, o: V, face: V, outline: &[(f64, f64)], thick: f64, m: Mat) {
        self.part(
            n,
            &format!(
                "{}{} | move{}",
                local_panel(outline, -thick / 2., thick / 2.),
                aim(face),
                xyz(o)
            ),
            m,
        );
    }
}
fn local_sculpt(levels: &[(f64, f64, f64, f64)]) -> String {
    let mut s = "loft([".to_owned();
    for (i, &(h, w, d, advance)) in levels.iter().enumerate() {
        if i != 0 {
            s.push(',')
        }
        write!(s, "({h:.5},[").unwrap();
        for k in 0..14 {
            let t = TAU * (k as f64 + 0.5) / 14.;
            if k != 0 {
                s.push(',')
            }
            write!(s, "({:.5},{:.5})", w * t.cos(), d * t.sin() - advance).unwrap();
        }
        s.push_str("])");
    }
    s.push_str("])");
    s
}
fn local_panel(outline: &[(f64, f64)], near: f64, far: f64) -> String {
    let mut s = "extrude2d([".to_owned();
    for (i, (x, y)) in outline.iter().enumerate() {
        if i != 0 {
            s.push(',')
        }
        write!(s, "({x:.5},{y:.5})").unwrap();
    }
    write!(s, "],{near:.5},{far:.5}) | rot(90,0,0)").unwrap();
    s
}

fn arch(w: f64, sill: f64, spring: f64, rise: f64) -> Vec<(f64, f64)> {
    let mut a = vec![(-w, sill), (w, sill)];
    for i in 0..=16 {
        let t = PI * i as f64 / 16.;
        a.push((w * t.cos(), spring + rise * t.sin()));
    }
    a
}
fn room(s: &mut Set, production: bool) {
    // A closer proof never saw the limits of the original set. Dress the
    // complete wide travel envelope rather than framing a miniature backdrop.
    let wide = |legacy, staged| if production { staged } else { legacy };
    s.brick(
        "room_terrazzo",
        wide([-0.4, -0.075, 0.1], [0.6, -0.075, 0.4]),
        wide([14., 0.15, 7.6], [22., 0.15, 13.]),
        FLOOR,
    );
    for (i, z) in [-1.43, -0.31, 0.83, 1.96].into_iter().enumerate() {
        s.brick(
            &format!("room_floor_joint_{i}"),
            [-0.4, 0.0006, z],
            [13.4, 0.0012, 0.009],
            GROUT,
        );
    }
    for (i, x) in [-3.69, -1.87, 1.78, 3.61].into_iter().enumerate() {
        s.brick(
            &format!("room_border_{i}"),
            [x, 0.0011, -0.01],
            [0.010, 0.0012, 6.9],
            GROUT,
        );
    }
    s.brick(
        "room_back_plaster",
        wide([-0.6, 2.23, -1.94], [0.6, 3.35, -1.94]),
        wide([13.0, 4.56, 0.22], [21., 6.80, 0.22]),
        PAINT,
    );
    s.brick(
        "room_low_wainscot",
        wide([-0.60, 0.328, -1.819], [0.6, 0.328, -1.819]),
        wide([13., 0.656, 0.092], [21., 0.656, 0.092]),
        DADO,
    );
    s.brick(
        "room_dado_cap",
        wide([-0.60, 0.662, -1.781], [0.6, 0.662, -1.781]),
        wide([13., 0.056, 0.116], [21., 0.056, 0.116]),
        FRAME,
    );
    s.brick(
        "room_burnished_trim",
        wide([-0.60, 0.681, -1.747], [0.6, 0.681, -1.747]),
        wide([13., 0.013, 0.070], [21., 0.013, 0.070]),
        RAIL,
    );
    s.brick(
        "room_plinth",
        wide([-0.60, 0.085, -1.767], [0.6, 0.085, -1.767]),
        wide([13., 0.166, 0.14], [21., 0.166, 0.14]),
        FRAME,
    );
    s.brick(
        "room_upper_cornice",
        wide([-0.60, 2.70, -1.772], [0.6, 2.70, -1.772]),
        wide([13., 0.083, 0.17], [21., 0.083, 0.17]),
        DADO,
    );
    for (i, x) in [-4.4, -3.4, -2.4, -1.4, -0.4, 0.6, 1.6, 2.6, 3.6]
        .into_iter()
        .enumerate()
    {
        s.brick(
            &format!("room_stile_{i}"),
            [x, 0.387, -1.764],
            [0.047, 0.485, 0.052],
            FRAME,
        );
    }
    if production {
        for (i, x) in [-6.40, -5.40, 5.64, 6.64, 7.64, 8.64]
            .into_iter()
            .enumerate()
        {
            s.brick(
                &format!("platform_long_wall_stile_{i}"),
                [x, 0.387, -1.764],
                [0.047, 0.485, 0.052],
                FRAME,
            );
        }
    }
    // The muntins and projecting sill establish this as a thick arched transom.
    let x = -2.83;
    s.panel(
        "transom_cast_surround",
        [x, 0., -1.762],
        FRONT,
        &arch(0.76, 1.03, 1.88, 0.51),
        0.115,
        FRAME,
    );
    s.panel(
        "transom_frosted_lights",
        [x, 0., -1.693],
        FRONT,
        &arch(0.678, 1.105, 1.86, 0.443),
        0.034,
        GLASS,
    );
    s.brick(
        "transom_crossbar",
        [x, 1.79, -1.653],
        [1.38, 0.036, 0.055],
        FRAME,
    );
    for (i, dx) in [-0.31, 0.31].into_iter().enumerate() {
        s.brick(
            &format!("transom_mullion_{i}"),
            [x + dx, 1.709, -1.651],
            [0.038, 1.216, 0.057],
            FRAME,
        );
    }
    s.brick(
        "transom_stone_sill",
        [x, 1.041, -1.672],
        [1.62, 0.078, 0.224],
        DADO,
    );

    // The doorway and its latch give the key a destination, but stay off the hand line.
    let x = 0.65;
    s.panel(
        "office_portal",
        [x, 0., -1.693],
        FRONT,
        &arch(0.55, 0.017, 1.84, 0.37),
        0.14,
        FRAME,
    );
    s.panel(
        "office_door_leaf",
        [x, 0., -1.609],
        FRONT,
        &arch(0.463, 0.025, 1.83, 0.296),
        0.042,
        DOOR,
    );
    for (i, y) in [0.55, 1.52].into_iter().enumerate() {
        s.brick(
            &format!("office_panel_bead_{i}"),
            [x, y, -1.572],
            [0.736, 0.754, 0.032],
            DADO,
        );
        s.brick(
            &format!("office_panel_inset_{i}"),
            [x, y, -1.553],
            [0.665, 0.677, 0.015],
            DOOR,
        );
    }
    s.brick(
        "office_latch_plate",
        [x + 0.33, 1.038, -1.545],
        [0.078, 0.171, 0.026],
        RAIL,
    );
    s.rod(
        "office_handle",
        [x + 0.345, 1.055, -1.515],
        [x + 0.238, 1.055, -1.50],
        0.016,
        0.012,
        RAIL,
    );
    // Wall practical: patinated cage, amber milk glass and visible mounting arm.
    let l = [1.42, 1.78, -1.55];
    s.brick(
        "sconce_back",
        [l[0], 1.81, -1.790],
        [0.132, 0.233, 0.125],
        DARK,
    );
    s.rod(
        "sconce_arm",
        [l[0], 1.86, -1.76],
        [l[0], 1.86, -1.55],
        0.022,
        0.022,
        RAIL,
    );
    s.oval("sconce_opal", l, [0.075, 0.142, 0.075], FRONT, LAMP);
    s.rod(
        "sconce_cap",
        plus(l, [0., 0.102, 0.]),
        plus(l, [0., 0.157, 0.]),
        0.091,
        0.047,
        DARK,
    );
    s.rod(
        "sconce_collar",
        plus(l, [0., -0.144, 0.]),
        plus(l, [0., -0.104, 0.]),
        0.054,
        0.071,
        RAIL,
    );
    // Overhead enamel pendant: envelope, inside diffuser, brass ferrule and flex.
    let p = [-1.52, 2.53, 0.79];
    s.rod(
        "pendant_flex",
        plus(p, [0., 0.12, 0.]),
        plus(p, [0., 1.07, 0.]),
        0.009,
        0.009,
        DARK,
    );
    s.rod(
        "pendant_ferrule",
        plus(p, [0., 0.031, 0.]),
        plus(p, [0., 0.14, 0.]),
        0.042,
        0.024,
        RAIL,
    );
    s.rod(
        "pendant_enamel",
        plus(p, [0., -0.079, 0.]),
        plus(p, [0., 0.047, 0.]),
        0.205,
        0.051,
        FRAME,
    );
    s.rod(
        "pendant_bound_lip",
        plus(p, [0., -0.090, 0.]),
        plus(p, [0., -0.077, 0.]),
        0.205,
        0.207,
        RAIL,
    );
    s.oval(
        "pendant_diffuser",
        plus(p, [0., -0.089, 0.]),
        [0.181, 0.026, 0.181],
        FRONT,
        LAMP,
    );
}
const REST_ANKLE_Y: f64 = 0.076;
const LEGACY_SOLE_Y: f64 = 0.009;
const STAGED_SOLE_Y: f64 = 0.0008;
fn shoe(s: &mut Set, id: &str, a: V, f: V, m: Mat, staged: bool) {
    let o = |adv: f64, y: f64| {
        let y = if staged {
            y - LEGACY_SOLE_Y + STAGED_SOLE_Y + (a[1] - REST_ANKLE_Y)
        } else {
            y
        };
        [a[0] + adv * f[0], y, a[2] + adv * f[2]]
    };
    s.stack(
        &format!("{id}_boot_sole"),
        f,
        &[
            (o(0.046, 0.009), 0.058, 0.123),
            (o(0.047, 0.027), 0.063, 0.127),
        ],
        DARK,
    );
    s.stack(
        &format!("{id}_boot_upper"),
        f,
        &[
            (o(0.046, 0.025), 0.061, 0.126),
            (o(0.037, 0.056), 0.063, 0.122),
            (o(0.010, 0.092), 0.056, 0.081),
            (o(-0.005, 0.141), 0.053, 0.057),
        ],
        m,
    );
}
fn hand(s: &mut Set, id: &str, w: V, p: V, open: f64, m: Mat) {
    let a = norm(minus(p, w));
    let u = norm(minus(UP, times(a, dot(UP, a))));
    let mut z = norm(cross(a, u));
    if z[2] < 0. {
        z = times(z, -1.)
    }
    let h = |along: f64, lift: f64, out: f64| {
        plus(lerp(w, p, along), plus(times(u, lift), times(z, out)))
    };
    // The socket is the pinching point on the metal, NOT a hand mesh floating beside it.
    s.rod(&format!("{id}_palm"), w, h(0.53, 0., 0.), 0.031, 0.033, m);
    let o = open.clamp(0., 1.);
    for (kind, lift, out, fan) in [
        ("index", 0.018, 0.003, 0.034),
        ("thumb", -0.014, -0.008, -0.031),
    ] {
        let a = h(0.43, lift, out);
        let b = h(0.81, lift + fan * (0.22 + 0.40 * o), out + 0.002);
        let tip = h(
            0.987,
            0.29 * lift + fan * o,
            if kind == "index" { 0.006 } else { -0.006 },
        );
        s.rod(&format!("{id}_{kind}_base"), a, b, 0.0135, 0.011, m);
        s.rod(&format!("{id}_{kind}_tip"), b, tip, 0.0117, 0.0080, m);
        s.oval(
            &format!("{id}_{kind}_pad"),
            tip,
            [0.0095, 0.009, 0.009],
            FRONT,
            m,
        );
    }
    // The last three curled digits sit behind the pinch; the opening palm fans them out.
    for i in 0..3 {
        let row = i as f64;
        let a = h(0.44, -0.012 - 0.006 * row, 0.009 + row * 0.006);
        let b = h(
            0.74 - 0.049 * row,
            -0.024 - 0.005 * row,
            0.013 + row * 0.006,
        );
        let c = h(
            0.76 - 0.053 * row + 0.17 * o,
            -0.013 - 0.005 * row - 0.029 * o,
            0.011 + 0.005 * row,
        );
        s.rod(&format!("{id}_knuckle_{i}"), a, b, 0.0102, 0.0092, m);
        s.rod(&format!("{id}_curl_{i}"), b, c, 0.0097, 0.007, m);
    }
}
#[allow(clippy::too_many_arguments)]
fn arm(
    s: &mut Set,
    id: &str,
    root: V,
    e: V,
    w: V,
    p: V,
    open: f64,
    cloth: Mat,
    trim: Mat,
    skin: Mat,
) {
    s.tailored(
        &format!("{id}_upper_sleeve"),
        root,
        e,
        &[
            (-0.14, 0.039),
            (-0.06, 0.068),
            (0.08, 0.079),
            (0.29, 0.078),
            (0.61, 0.069),
            (0.84, 0.063),
            (1.02, 0.056),
        ],
        cloth,
    );
    s.oval(
        &format!("{id}_sleeve_bend"),
        e,
        [0.059, 0.060, 0.059],
        FRONT,
        cloth,
    );
    s.tailored(
        &format!("{id}_lower_sleeve"),
        e,
        w,
        &[
            (-0.025, 0.053),
            (0.10, 0.063),
            (0.26, 0.065),
            (0.49, 0.056),
            (0.72, 0.048),
            (0.895, 0.044),
        ],
        cloth,
    );
    s.rod(
        &format!("{id}_turned_cuff"),
        lerp(e, w, 0.86),
        lerp(e, w, 0.983),
        0.048,
        0.041,
        trim,
    );
    s.rod(
        &format!("{id}_wrist"),
        lerp(e, w, 0.93),
        w,
        0.032,
        0.032,
        skin,
    );
    hand(s, id, w, p, open, skin);
}
const LIP_CLERK: Mat = Mat("clerk_lip_vermilion", 0x945b4e, 0., 0.79);
const LIP_COURIER: Mat = Mat("courier_lip_vermilion", 0xac6c5e, 0., 0.76);
const ORAL_DEPTH: Mat = Mat("mouth_inner_lining", 0x422b2a, 0., 0.89);
const INCISOR: Mat = Mat("matte_enamel", 0xe0c6a9, 0., 0.65);

fn speaking_head(
    s: &mut Set,
    id: &str,
    h: V,
    f: V,
    mut levels: [(f64, f64, f64, f64); 7],
    skin: Mat,
    mouth: &Mouth,
) {
    let jaw = mouth.jaw.clamp(0., 1.);
    let width = mouth.width.clamp(0., 1.);
    let round = mouth.round.clamp(0., 1.);
    let half = (0.025 + 0.017 * width) * (1. - 0.40 * round);
    let wet = if skin.0 == TAN.0 {
        LIP_CLERK
    } else {
        LIP_COURIER
    };
    let name = |v: &str| format!("{id}_{v}");
    let point = |x, y, d| local(h, f, x, y, d);
    let lip = |x: f64, y: f64| {
        point(
            x,
            y,
            0.097 + 0.009 * round - 3.2 * x * x + 0.30 * (y + 0.067),
        )
    };
    let seal = -0.069;
    if jaw <= 0.031 {
        s.sculpt(&name("head"), h, f, &levels, skin);
        s.rod(
            &name("sealed_upper_left"),
            lip(-half, seal - 0.002),
            lip(0., seal),
            0.002,
            0.0036,
            wet,
        );
        s.rod(
            &name("sealed_upper_right"),
            lip(0., seal),
            lip(half, seal - 0.002),
            0.0036,
            0.002,
            wet,
        );
        return;
    }
    // Lower rings follow the mandible. The nose, eyes and cheekbones stay
    // stable. A real cut into the head solid separates the lips in 3D.
    levels[0].0 -= 0.023 * jaw;
    levels[0].3 -= 0.010 * jaw;
    levels[1].0 -= 0.018 * jaw;
    levels[1].3 -= 0.007 * jaw;
    let rise = 0.0025 + jaw * (0.006 + 0.004 * round);
    let fall = 0.002 + jaw * (0.021 + 0.003 * round);
    let outline: Vec<_> = (0..16)
        .map(|i| {
            let (sy, cx) = (TAU * f64::from(i) / 16.).sin_cos();
            (half * cx, seal + sy * if sy >= 0. { rise } else { fall })
        })
        .collect();
    let cutter = local_panel(&outline, 0.060, 0.146);
    s.part(
        &name("head"),
        &format!(
            "{} | cut({cutter}){} | move{}",
            local_sculpt(&levels),
            aim(f),
            xyz(h)
        ),
        skin,
    );
    s.panel(
        &name("mouth_inner"),
        point(0., 0., 0.0605),
        f,
        &outline,
        0.0019,
        ORAL_DEPTH,
    );
    if jaw > 0.24 && round < 0.84 {
        s.oval(
            &name("upper_incisors"),
            point(0., seal + rise - 0.0052, 0.078 + 0.004 * round),
            [half * 0.69, 0.0042, 0.009],
            f,
            INCISOR,
        );
    }
    for (label, side, r) in [("upper", 1., 0.0041), ("lower", -1., 0.0046)] {
        let rail = |j: usize| {
            let theta = PI * (j as f64) / 6.;
            let dy = if side > 0. { rise } else { -fall };
            lip(
                half * theta.cos(),
                seal + dy * theta.sin() + side * 0.0013 * theta.sin(),
            )
        };
        let radius = |j: usize| 0.0018 + (r - 0.0018) * (PI * (j as f64) / 6.).sin();
        for i in 0..6 {
            s.rod(
                &name(&format!("speech_lip_{label}_{i}")),
                rail(i),
                rail(i + 1),
                radius(i),
                radius(i + 1),
                wet,
            );
        }
    }
}
fn face(
    s: &mut Set,
    id: &str,
    a: &ActorPose,
    clerk: bool,
    body: V,
    skin: Mat,
    speech: Option<&Mouth>,
) {
    let side = if clerk { 1. } else { -1. };
    let g = a.gaze;
    // The actors cheat toward the house enough to show their far brows in profile;
    // actual tracked gaze controls pitch, yaw and the eyes independently of the cut.
    let f = if speech.is_some() {
        norm([
            0.20 * body[0] + 0.67 * g[0],
            0.77 * g[1],
            0.57 + 0.31 * g[2] + 0.12 * body[2],
        ])
    } else {
        norm([side * 0.17 + g[0] * 0.56, 0.73 * g[1], 0.65 + 0.43 * g[2]])
    };
    let h = a.head;
    let p = |x, y, z| local(h, f, x, y, z);
    let name = |v: &str| format!("{id}_{v}");
    s.rod(
        &name("neck"),
        plus(a.chest, [0., 0.060, 0.]),
        p(0., -0.084, -0.007),
        0.061,
        0.056,
        skin,
    );
    let w = if clerk { 1.04 } else { 0.98 };
    let levels = [
        (-0.120, 0.051 * w, 0.050, 0.026),
        (-0.097, 0.079 * w, 0.075, 0.019),
        (-0.040, 0.102 * w, 0.094, 0.008),
        (0.018, 0.112 * w, 0.104, -0.002),
        (0.078, 0.109 * w, 0.101, -0.013),
        (0.112, 0.084 * w, 0.084, -0.016),
        (0.130, 0.050 * w, 0.049, -0.017),
    ];
    if let Some(mouth) = speech {
        speaking_head(s, id, h, f, levels, skin, mouth);
    } else {
        s.sculpt(&name("head"), h, f, &levels, skin);
    }
    for (i, lr) in [-1., 1.].into_iter().enumerate() {
        s.oval(
            &name(&format!("ear_{i}")),
            p(lr * 0.103, -0.006, -0.014),
            [0.022, 0.035, 0.025],
            f,
            skin,
        );
        let temple = if clerk { SILVER } else { HAIR };
        s.oval(
            &name(&format!("temple_{i}")),
            p(lr * 0.101, 0.033, -0.018),
            [0.017, 0.042, 0.031],
            f,
            temple,
        );
        s.oval(
            &name(&format!("eye_{i}")),
            p(
                lr * 0.049,
                0.022,
                if speech.is_some() { 0.096 } else { 0.091 },
            ),
            [0.024, 0.010, 0.009],
            f,
            EYES,
        );
        let lateral = dot(g, basis(f).0).clamp(-1., 1.);
        s.oval(
            &name(&format!("iris_{i}")),
            if speech.is_some() {
                p(lr * 0.049 + 0.0065 * lateral, 0.022 + 0.0032 * g[1], 0.104)
            } else {
                p(lr * 0.049 + 0.010 * lateral, 0.022 + 0.005 * g[1], 0.098)
            },
            [0.0083, 0.0083, 0.0049],
            f,
            INK,
        );
        s.rod(
            &name(&format!("brow_{i}")),
            p(lr * 0.023, 0.048, 0.096),
            p(lr * 0.073, 0.044, 0.081),
            0.0074,
            0.0049,
            if clerk { GREY } else { HAIR },
        );
    }
    s.oval(
        &name("nose_bridge"),
        p(0., 0.001, 0.098),
        [0.016, 0.034, 0.020],
        f,
        skin,
    );
    s.oval(
        &name("nose_tip"),
        p(0., -0.021, 0.115),
        [0.023, 0.017, 0.023],
        f,
        skin,
    );
    if speech.is_none() {
        let worry = (-g[1]).clamp(0., 1.);
        s.rod(
            &name("mouth_left"),
            p(-0.031, -0.068 - 0.004 * worry, 0.096),
            p(0., -0.068, 0.102),
            0.0035,
            0.0051,
            MOUTH,
        );
        s.rod(
            &name("mouth_right"),
            p(0., -0.068, 0.102),
            p(0.031, -0.068 - 0.004 * worry, 0.096),
            0.0051,
            0.0035,
            MOUTH,
        );
    }
    if clerk {
        for (i, lr) in [-1., 1.].into_iter().enumerate() {
            s.rod(
                &name(&format!("moustache_{i}")),
                p(lr * 0.003, -0.051, 0.107),
                p(lr * 0.036, -0.059, 0.093),
                0.0076,
                0.0037,
                GREY,
            );
        }
        s.oval(
            &name("cropped_hair"),
            p(0., 0.055, -0.054),
            [0.108, 0.084, 0.069],
            f,
            GREY,
        );
        s.sculpt(
            &name("cap_band"),
            h,
            f,
            &[(0.061, 0.110, 0.108, -0.006), (0.089, 0.118, 0.112, -0.005)],
            BLUE,
        );
        s.sculpt(
            &name("cap_crown"),
            h,
            f,
            &[
                (0.086, 0.119, 0.117, -0.005),
                (0.107, 0.135, 0.134, 0.003),
                (0.136, 0.129, 0.121, 0.005),
                (0.154, 0.083, 0.081, 0.005),
            ],
            TEAL,
        );
        s.oval(
            &name("cap_peak"),
            p(0., 0.067, 0.085),
            [0.114, 0.0115, 0.081],
            f,
            BLUE,
        );
        s.oval(
            &name("cap_pin"),
            p(0., 0.090, 0.112),
            [0.015, 0.013, 0.006],
            f,
            RAIL,
        );
    } else {
        s.sculpt(
            &name("pinned_hair"),
            h,
            f,
            &[
                (-0.015, 0.087, 0.062, -0.055),
                (0.036, 0.109, 0.085, -0.038),
                (0.083, 0.119, 0.110, -0.014),
                (0.113, 0.117, 0.113, -0.006),
                (0.143, 0.094, 0.092, -0.011),
                (0.157, 0.054, 0.057, -0.017),
            ],
            HAIR,
        );
        s.oval(
            &name("hair_knot"),
            p(0.008, 0.020, -0.139),
            [0.066, 0.071, 0.076],
            f,
            HAIR,
        );
        s.rod(
            &name("swept_lock"),
            p(-0.053, 0.101, 0.067),
            p(-0.087, 0.044, 0.051),
            0.026,
            0.011,
            HAIR,
        );
        s.sculpt(
            &name("scarf_wrap"),
            plus(a.chest, [0., 0.073, 0.]),
            body,
            &[
                (0.005, 0.117, 0.088, 0.007),
                (0.042, 0.126, 0.097, 0.006),
                (0.078, 0.100, 0.079, -0.003),
            ],
            SCARF,
        );
    }
}
#[derive(Clone, Copy)]
struct ProductionAppearance<'a> {
    facing: V,
    foot_facing: [V; 2],
    planted: [bool; 2],
    mouth: &'a Mouth,
}
fn actor(s: &mut Set, id: &str, a: &ActorPose, clerk: bool) {
    actor_with(s, id, a, clerk, None);
}
fn actor_with(
    s: &mut Set,
    id: &str,
    a: &ActorPose,
    clerk: bool,
    look: Option<ProductionAppearance<'_>>,
) {
    let sg = if clerk { 1. } else { -1. };
    let f = look.map_or_else(|| norm([sg * 0.855, 0., 0.52]), |p| p.facing);
    let (cloth, trim, pants, boot, skin) = if clerk {
        (TEAL, BLUE, TROUSERS, LEATHER, TAN)
    } else {
        (CORAL, RUST, PLUM, BROWN, PEACH)
    };
    let n = |t: &str| format!("{id}_{t}");
    let h = a.hip;
    let c = a.chest;
    let waist = lerp(h, c, 0.25);
    let pelvis = plus(h, [0., -0.043, 0.]);
    let base = if clerk { -0.91 } else { 0.923 };
    if look.is_none() {
        s.oval(
            &n("contact_shadow"),
            [base, 0.0038, 0.015],
            [0.248, 0.003, 0.292],
            f,
            SHADOW,
        );
    }
    for (i, (lr, leg, k, b)) in [
        ("l", a.hip_l, a.knee_l, a.ankle_l),
        ("r", a.hip_r, a.knee_r, a.ankle_r),
    ]
    .into_iter()
    .enumerate()
    {
        let ln = |t: &str| n(&format!("{lr}_{t}"));
        s.tailored(
            &ln("trouser_thigh"),
            leg,
            k,
            &[
                (-0.014, 0.077),
                (0.12, 0.094),
                (0.38, 0.088),
                (0.65, 0.077),
                (0.88, 0.065),
                (1.01, 0.061),
            ],
            pants,
        );
        s.oval(&ln("trouser_knee"), k, [0.063, 0.063, 0.063], f, pants);
        s.tailored(
            &ln("trouser_shin"),
            k,
            b,
            &[
                (-0.015, 0.058),
                (0.16, 0.067),
                (0.34, 0.069),
                (0.51, 0.062),
                (0.71, 0.054),
                (0.90, 0.054),
            ],
            pants,
        );
        s.rod(
            &ln("trouser_hem"),
            lerp(k, b, 0.84),
            lerp(k, b, 0.91),
            0.057,
            0.055,
            pants,
        );
        let foot = look.map_or(f, |p| p.foot_facing[i]);
        shoe(s, &ln("foot"), b, foot, boot, look.is_some());
        if look.is_some_and(|p| p.planted[i]) {
            // The exact lights also cast moving physical shadows. This small
            // floor-level accent only exists beneath a supported sole.
            s.oval(
                &ln("boot_contact"),
                [b[0] + 0.041 * foot[0], 0.00038, b[2] + 0.041 * foot[2]],
                [0.068, 0.00035, 0.132],
                foot,
                SHADOW,
            );
        }
    }
    let hem = plus(pelvis, [0., if clerk { -0.045 } else { -0.004 }, 0.]);
    let chestline = plus(c, [0., 0.040, 0.]);
    let collar = plus(c, [0., 0.105, 0.]);
    s.stack(
        &n("jacket"),
        f,
        &[
            (hem, 0.161, 0.133),
            (plus(hem, [0., 0.035, 0.]), 0.162, 0.137),
            (waist, 0.143, 0.117),
            (lerp(h, c, 0.74), 0.167, 0.127),
            (chestline, 0.187, 0.119),
            (collar, 0.110, 0.082),
        ],
        cloth,
    );
    let j = |x, y, z| local(c, f, x, y, z);
    if clerk {
        // Bound lapels and a breast-pocket welt are occupational details, not badges in midair.
        s.panel(
            &n("inset_shirt"),
            j(0., 0.051, 0.109),
            f,
            &[(-0.056, 0.041), (0., -0.068), (0.055, 0.041)],
            0.015,
            SCARF,
        );
        s.panel(
            &n("left_lapel"),
            j(0., 0.044, 0.112),
            f,
            &[
                (-0.084, 0.049),
                (-0.041, 0.056),
                (0.003, -0.067),
                (-0.058, -0.012),
            ],
            0.019,
            BLUE,
        );
        s.panel(
            &n("right_lapel"),
            j(0., 0.047, 0.112),
            f,
            &[
                (0.081, 0.047),
                (0.041, 0.049),
                (0.002, -0.067),
                (0.051, -0.011),
            ],
            0.019,
            BLUE,
        );
        for (i, t) in [0.31, 0.53, 0.75].into_iter().enumerate() {
            s.oval(
                &n(&format!("button_{i}")),
                local(lerp(h, c, t), f, 0., 0., 0.127),
                [0.0105, 0.0105, 0.006],
                f,
                RAIL,
            );
        }
        s.rod(
            &n("pocket_welt"),
            j(-0.143, -0.018, 0.078),
            j(-0.074, -0.015, 0.115),
            0.009,
            0.008,
            SEAGLASS,
        );
    } else {
        let bag = local(h, f, 0.153, -0.042, 0.024);
        s.sculpt(
            &n("letter_satchel"),
            bag,
            f,
            &[
                (-0.090, 0.074, 0.040, 0.),
                (-0.072, 0.088, 0.054, 0.),
                (0.036, 0.089, 0.055, 0.),
                (0.061, 0.077, 0.046, 0.),
            ],
            BROWN,
        );
        s.panel(
            &n("satchel_flap"),
            local(bag, f, 0., 0.034, 0.048),
            f,
            &[
                (-0.074, 0.021),
                (0.071, 0.021),
                (0.067, -0.029),
                (0.009, -0.048),
                (-0.068, -0.026),
            ],
            0.013,
            LEATHER,
        );
        s.stack(
            &n("satchel_strap"),
            f,
            &[
                (local(bag, f, 0.005, 0.057, 0.001), 0.019, 0.007),
                (local(lerp(h, c, 0.19), f, 0.123, 0., 0.077), 0.019, 0.007),
                (local(lerp(h, c, 0.52), f, 0.047, 0., 0.128), 0.020, 0.008),
                (local(lerp(h, c, 0.81), f, -0.027, 0., 0.132), 0.020, 0.008),
                (j(-0.102, 0.092, 0.056), 0.019, 0.008),
            ],
            LEATHER,
        );
        let o = j(0., 0.061, 0.111);
        s.panel(
            &n("scarf_tail"),
            o,
            f,
            &[
                (-0.085, 0.041),
                (-0.027, 0.032),
                (-0.043, -0.118),
                (-0.097, -0.139),
                (-0.082, -0.052),
            ],
            0.021,
            SCARF,
        );
        s.rod(
            &n("scarf_woven_edge"),
            local(o, f, -0.097, -0.126, 0.014),
            local(o, f, -0.044, -0.109, 0.014),
            0.005,
            0.005,
            SCARF_HEM,
        );
        s.panel(
            &n("jacket_pocket"),
            j(0.073, -0.024, 0.112),
            f,
            &[
                (-0.040, 0.019),
                (0.031, 0.018),
                (0.035, -0.033),
                (-0.001, -0.049),
                (-0.035, -0.035),
            ],
            0.013,
            RUST,
        );
    }
    face(s, id, a, clerk, f, skin, look.map(|p| p.mouth));
    arm(
        s,
        &n("l"),
        a.shoulder_l,
        a.elbow_l,
        a.wrist_l,
        a.pinch_l,
        a.open_l,
        cloth,
        trim,
        skin,
    );
    arm(
        s,
        &n("r"),
        a.shoulder_r,
        a.elbow_r,
        a.wrist_r,
        a.pinch_r,
        a.open_r,
        cloth,
        trim,
        skin,
    );
}
fn key(s: &mut Set, o: V, heading: f64) {
    let d = [heading.cos(), heading.sin(), 0.];
    let n = [-d[1], d[0], 0.];
    let at = |along: f64, side: f64| plus(o, plus(times(d, along), times(n, side)));
    // The socket is on the near crown of the bow. Its centre is one major radius
    // down the shaft, so closed fingertips actually touch metal and don't hide the hole.
    let r = 0.047;
    s.part(
        "key_open_bow",
        &format!(
            "torus({r},0.0105,segs=22,rings=8) | rot(90,0,0) | move{}",
            xyz(at(r, 0.))
        ),
        GOLD,
    );
    s.rod(
        "key_bow_neck",
        at(0.085, 0.),
        at(0.114, 0.),
        0.0125,
        0.0155,
        GOLD,
    );
    s.rod(
        "key_shank",
        at(0.100, 0.),
        at(0.244, 0.),
        0.0127,
        0.0117,
        GOLD,
    );
    s.rod(
        "key_ferrule",
        at(0.107, 0.),
        at(0.124, 0.),
        0.0195,
        0.0180,
        POLISH,
    );
    s.rod(
        "key_terminal",
        at(0.237, 0.),
        at(0.251, 0.),
        0.0137,
        0.0100,
        POLISH,
    );
    // One machined bit with real negative spaces between the wards.
    let outline: Vec<_> = [
        (0.184, -0.002),
        (0.238, -0.002),
        (0.238, 0.059),
        (0.225, 0.059),
        (0.225, 0.035),
        (0.214, 0.035),
        (0.214, 0.050),
        (0.202, 0.050),
        (0.202, 0.031),
        (0.184, 0.031),
    ]
    .into_iter()
    .map(|(a, b)| (a * d[0] + b * n[0], a * d[1] + b * n[1]))
    .collect();
    s.panel("key_notched_bit", o, FRONT, &outline, 0.019, GOLD);
}
pub fn script(p: &Project, frame: &Frame, shot: &Shot, frame_number: u32) -> String {
    let mut s = Set(String::with_capacity(61000));
    writeln!(
        s.0,
        "# {} / {} : key-room set in native Z-up metres\nunits(\"m\")",
        p.stage, shot.id
    )
    .unwrap();
    room(&mut s, false);
    actor(&mut s, "donor", &frame.donor, true);
    actor(&mut s, "receiver", &frame.receiver, false);
    key(&mut s, frame.key, frame.key_heading);
    let (eye, target) = camera_at(shot, frame_number);
    writeln!(
        s.0,
        "camera(eye={},target={},fov={:.6},near=0.04,far=26)",
        xyz(eye),
        xyz(target),
        shot.fov
    )
    .unwrap();
    // A broad cool room fill, warm pendant key, window edge and low wall practical.
    s.0.push_str(
        "sun(name=\"platform_bounce\",dir=(0.04,0.86,-0.78),color=(0.90,0.95,1),intensity=1.55)\n",
    );
    s.0.push_str("spot(name=\"pendant_pool\",at=(-1.51,-0.79,2.43),target=(0.04,-0.12,1.04),angle=57,inner=38,color=(1,0.83,0.65),intensity=23)\n");
    s.0.push_str("spot(name=\"transom_edge\",at=(-2.78,1.60,2.02),target=(-0.48,-0.05,1.15),angle=55,inner=31,color=(0.61,0.83,0.94),intensity=15)\n");
    s.0.push_str("light(name=\"sconce_warmth\",at=(1.42,1.45,1.78),color=(1,0.71,0.42),intensity=5,range=3.2)\n");
    s.0.push_str("light(name=\"glazed_entry_bounce\",at=(0.72,-2.90,2.10),color=(1,0.91,0.81),intensity=13,range=6)\n");
    s.0.push_str("post(exposure=1,tonemap=\"agx\",bloom=0,vignette=0.08,grain=0,ao=0)\n");
    s.0
}

// The threshold and clock are new solids in the same continuous world. Hiding
// the clock or the old office is a consequence of the lens, never a slide swap.
fn vestibule(s: &mut Set) {
    let x = 4.48;
    let z = -1.58;
    s.panel(
        "platform_architrave",
        [x, 0., z - 0.105],
        FRONT,
        &arch(0.864, 0.009, 2.036, 0.375),
        0.202,
        FRAME,
    );
    s.panel(
        "platform_door_shadow",
        [x, 0., z - 0.002],
        FRONT,
        &arch(0.753, 0.027, 2.025, 0.282),
        0.046,
        DARK,
    );
    s.panel(
        "platform_rippled_transom",
        [x, 0., z + 0.028],
        FRONT,
        &arch(0.701, 1.920, 2.017, 0.270),
        0.022,
        GLASS,
    );
    for (i, side) in [-1., 1.].into_iter().enumerate() {
        let a = x + side * 0.349;
        s.brick(
            &format!("platform_oak_leaf_{i}"),
            [a, 0.981, z + 0.038],
            [0.678, 1.906, 0.086],
            DOOR,
        );
        s.brick(
            &format!("platform_glazing_{i}"),
            [a, 1.393, z + 0.086],
            [0.498, 0.800, 0.027],
            GLASS,
        );
        s.brick(
            &format!("platform_leaf_inset_{i}"),
            [a, 0.434, z + 0.086],
            [0.508, 0.650, 0.031],
            FRAME,
        );
        s.brick(
            &format!("platform_leaf_bottom_{i}"),
            [a, 0.457, z + 0.106],
            [0.451, 0.535, 0.020],
            DADO,
        );
        s.brick(
            &format!("platform_glazing_bars_{i}"),
            [a, 1.23, z + 0.106],
            [0.497, 0.037, 0.030],
            DOOR,
        );
        s.brick(
            &format!("platform_leaf_stile_{i}"),
            [a, 1.431, z + 0.104],
            [0.027, 0.719, 0.039],
            DOOR,
        );
        s.brick(
            &format!("platform_pull_plate_{i}"),
            [x + side * 0.090, 0.916, z + 0.110],
            [0.078, 0.167, 0.033],
            RAIL,
        );
        s.rod(
            &format!("platform_pull_{i}"),
            [x + side * 0.101, 0.858, z + 0.138],
            [x + side * 0.105, 0.991, z + 0.150],
            0.012,
            0.012,
            RAIL,
        );
    }
    s.brick(
        "platform_header_lintel",
        [x, 1.938, z + 0.060],
        [1.444, 0.066, 0.098],
        FRAME,
    );
    s.brick(
        "platform_metal_sill",
        [x, 0.018, z + 0.090],
        [1.56, 0.032, 0.213],
        RAIL,
    );
    let clock = [2.57, 2.193, -1.671];
    let c = |dx, dy, dz| plus(clock, [dx, dy, dz]);
    let enamel = Mat("station_clock_ivory", 0xc6b895, 0., 0.83);
    s.rod(
        "platform_clock_case",
        c(0., 0., -0.106),
        c(0., 0., 0.),
        0.214,
        0.214,
        DARK,
    );
    s.rod(
        "platform_clock_bezel",
        c(0., 0., -0.011),
        c(0., 0., 0.014),
        0.213,
        0.206,
        RAIL,
    );
    s.rod(
        "platform_clock_face",
        c(0., 0., 0.006),
        c(0., 0., 0.019),
        0.182,
        0.183,
        enamel,
    );
    for i in 0..12 {
        let (u, v) = (TAU * (i as f64) / 12.).sin_cos();
        let r = if i % 3 == 0 { 0.145 } else { 0.155 };
        s.rod(
            &format!("clock_baton_{i}"),
            c(r * u, r * v, 0.025),
            c(0.171 * u, 0.171 * v, 0.025),
            0.0039,
            0.0039,
            DARK,
        );
    }
    s.rod(
        "clock_minute_hand",
        c(0.026, -0.028, 0.038),
        c(-0.101, 0.126, 0.038),
        0.0082,
        0.0042,
        DARK,
    );
    s.rod(
        "clock_hour_hand",
        c(0.004, -0.020, 0.043),
        c(-0.027, 0.095, 0.043),
        0.011,
        0.0055,
        DARK,
    );
    s.oval(
        "clock_arbor",
        c(0., 0., 0.047),
        [0.014, 0.014, 0.012],
        FRONT,
        RAIL,
    );
    let lamp = [3.36, 1.982, -1.598];
    s.brick(
        "platform_bracket",
        plus(lamp, [0., 0.025, -0.188]),
        [0.12, 0.238, 0.100],
        DARK,
    );
    s.rod(
        "platform_lamp_arm",
        plus(lamp, [0., 0.062, -0.167]),
        plus(lamp, [0., 0.062, 0.]),
        0.018,
        0.016,
        RAIL,
    );
    s.rod(
        "platform_lamp_cap",
        plus(lamp, [0., 0.091, 0.]),
        plus(lamp, [0., 0.142, 0.]),
        0.094,
        0.041,
        DARK,
    );
    s.oval(
        "platform_lamp_opal",
        lamp,
        [0.071, 0.106, 0.065],
        FRONT,
        LAMP,
    );
}
fn beam_dust(s: &mut Set, frame: u32) {
    let seconds = frame as f64 / 24.;
    let mote = Mat("dust_in_amber", 0xcda475, 0., 0.92);
    for i in 0..8 {
        let t = f64::from(i);
        let x = 3.36 + 0.53 * (t * 2.381 + 0.311 * seconds).sin();
        let y = 1.33 + 0.49 * (t * 1.677 + 0.129 * seconds).cos();
        let z = -1.23 + 0.28 * (t * 3.141 - 0.215 * seconds).cos();
        let r = 0.005 + 0.0004 * f64::from(i % 3);
        s.oval(
            &format!("threshold_mote_{i}"),
            [x, y, z],
            [r, r * 0.79, r * 0.87],
            FRONT,
            mote,
        );
    }
}
/// A real per-frame Pipe scene for the production renderer. V1 retains
/// its original camera, light rig, static shoe layers and facial geometry.
pub fn production_script(
    p: &Production,
    frame: &Performance,
    shot: &ProductionShot,
    frame_number: u32,
    mouths: &[Mouth; 2],
) -> Result<String,String> {
    let mut s = Set(String::with_capacity(82_000));
    writeln!(
        s.0,
        "# The Closing Key / {} : native station set\nunits(\"m\")",
        shot.id
    )
    .unwrap();
    room(&mut s, true);
    vestibule(&mut s);
    if !p.design.is_empty() { s.0.push_str(&p.design.sculta(frame_number)?); }
    if p.lighting.dust {
        beam_dust(&mut s, frame_number);
    }
    let f = norm([0.855, 0., 0.52]);
    actor_with(
        &mut s,
        "donor",
        &frame.frame.donor,
        true,
        Some(ProductionAppearance {
            facing: f,
            foot_facing: [f; 2],
            planted: [true; 2],
            mouth: &mouths[0],
        }),
    );
    actor_with(
        &mut s,
        "receiver",
        &frame.frame.receiver,
        false,
        Some(ProductionAppearance {
            facing: frame.courier_forward,
            foot_facing: frame.courier_foot_forward,
            planted: frame.courier_planted,
            mouth: &mouths[1],
        }),
    );
    key(&mut s, frame.frame.key, frame.frame.key_heading);
    let v = shot.view(frame_number);
    let pos = |v: V| format!("({:.7},{:.7},{:.7})", v[0], -v[2], v[1]);
    writeln!(
        s.0,
        "camera_named(\"{}\",eye={},target={},fov={:.7},focus={:.7},fstop={:.7},near=0.04,far=30)",
        shot.id,
        pos(v.eye),
        pos(v.target),
        v.fov,
        v.focus_m,
        v.fstop
    )
    .unwrap();
    writeln!(s.0, "cut(0,\"{}\")", shot.id).unwrap();
    if v.roll_deg != 0. {
        // Reuse Sculta's named native optical track instead of rotating the stage or bitmap.
        writeln!(s.0, "key(node=\"{}\",t=0,roll={:.7})", shot.id, v.roll_deg).unwrap();
    }

    let l = &p.lighting;
    let amber = l.tungsten;
    let cool = l.ambient;
    let threshold = l.threshold;
    // Cool diffuse station base; tungsten from the clerk's pendant and the
    // platform practical; a different colder direction from the exit glazing.
    writeln!(s.0,"sun(name=\"late_platform_bounce\",dir=(-0.21,0.86,-0.78),color=(0.79,0.86,1),intensity={:.6})",1.39*cool).unwrap();
    writeln!(s.0,"spot(name=\"closing_desk_pool\",at=(-1.51,-0.79,2.43),target=(0.06,-0.12,1.04),angle=61,inner=43,color=(1,0.77,0.54),intensity={:.6})",31.*amber).unwrap();
    writeln!(s.0,"spot(name=\"office_transom\",at=(-2.78,1.60,2.02),target=(-0.48,-0.05,1.15),angle=54,inner=33,color=(0.59,0.79,0.96),intensity={:.6})",15.*cool).unwrap();
    writeln!(s.0,"light(name=\"hall_fill\",at=(0.37,-3.14,2.42),color=(1,0.91,0.79),intensity={:.6},range=8.5)",13.5*cool).unwrap();
    writeln!(s.0,"light(name=\"office_sconce_warmth\",at=(1.54,0.64,1.91),color=(1,0.73,0.46),intensity={:.6},range=3.4)",5.9*amber).unwrap();
    writeln!(s.0,"light(name=\"platform_sconce_warmth\",at=(3.24,0.62,2.11),color=(1,0.70,0.46),intensity={:.6},range=4)",7.8*amber).unwrap();
    writeln!(s.0,"spot(name=\"exit_glazing_cool\",at=(4.42,1.33,1.91),target=(3.23,-0.12,0.96),angle=62,inner=49,color=(0.60,0.83,1),intensity={:.6})",23.*threshold).unwrap();
    writeln!(s.0,"light(name=\"standing_platform_return\",at=(4.0,-2.25,2.40),color=(0.78,0.86,1),intensity={:.6},range=6.5)",12.*threshold).unwrap();
    s.0.push_str("post(exposure=1.07,tonemap=\"agx\",bloom=0,vignette=0.09,grain=0,ao=0)\n");
    Ok(s.0)
}

#[cfg(test)]
mod tests {
    use super::super::motion;
    use super::*;
    #[test]
    fn authored_camera_has_exact_endpoints_and_native_axis_mapping() {
        let p = Project::fixture("scene test");
        for s in &p.shots {
            assert_eq!(camera_at(s, s.start), (s.eye, s.target));
            assert_eq!(camera_at(s, s.end - 1), (s.end_eye, s.end_target));
        }
        assert_eq!(xyz([1.25, 2.50, 3.75]), "(1.25000,-3.75000,2.50000)");
    }
    #[test]
    fn native_stage_follows_both_grips_without_fracturing_locked_frames() {
        let a = Project::fixture("scene test");
        let b = a.retake(a.revision, 8).unwrap();
        let scene = |p: &Project, i: u32| {
            let t = &p.beats;
            let f = motion::sample(i, t.offer, t.contact, t.release, t.rejoin);
            let shot = p
                .shots
                .iter()
                .find(|s| (s.start..s.end).contains(&i))
                .unwrap();
            script(p, &f, shot, i)
        };
        for i in [0, 74, 105, 143, 156, 191] {
            assert_eq!(scene(&a, i), scene(&b, i));
        }
        let altered = scene(&b, 112);
        assert_ne!(scene(&a, 112), altered);
        for named in [
            "donor_r_index_pad = ",
            "receiver_l_thumb_pad = ",
            "key_open_bow = torus(",
            "key_notched_bit = extrude2d(",
            "camera(eye=",
            "spot(name=",
            "sun(name=",
        ] {
            assert!(altered.contains(named), "{named}");
        }
    }
}
