//! Character poses and corner drape for Naale Baa Part 2.
use crate::m::*;
use crate::scene::*;

pub const UP: V = v(0., 1., 0.);
pub const REST: [f32; 5] = [0.25, 0.30, 0.36, 0.42, 0.48];

pub fn h(pos: V, f: V, n: V, curl: [f32; 5], spread: f32, thumb: f32) -> Hand {
    Hand { pos, f, n, curl, spread, thumb }
}

pub fn side(f: V) -> V {
    f.cross(UP).norm()
}

pub fn stand_base(who: Who, x: f32, z: f32, f: V) -> Pose {
    let f = f.norm();
    let s = side(f);
    let o = v(x, 0., z);
    let g = match who {
        Who::Naale => (1.33, 1.80, 2.10, 2.33, 0.10, 0.95),
        Who::Dada => (0.90, 1.26, 1.445, 1.585, 0.09, 0.80),
        Who::Girl => (0.62, 0.88, 1.01, 1.125, 0.072, 0.56),
        Who::Aarav => (0.91, 1.28, 1.475, 1.625, 0.09, 0.82),
    };
    let hand_off = if who == Who::Girl { 0.175 } else { 0.27 };
    let foot_y = if who == Who::Girl { 0.055 } else { 0.075 };
    let hd = |k: f32| {
        h(
            o + s * k * hand_off + v(0., g.5, 0.) + f * 0.04,
            v(0., -1., 0.) + f * 0.12,
            -s * k,
            REST,
            0.05,
            0.7,
        )
    };
    Pose {
        who,
        pelvis: o + UP * g.0,
        chest: o + UP * g.1 + f * 0.01,
        side: s,
        hside: s,
        neck: o + UP * g.2 + f * 0.015,
        head: o + UP * g.3 + f * 0.032,
        hf: f,
        hu: UP,
        hands: [hd(1.), hd(-1.)],
        epole: [s * 0.4 - f, -s * 0.4 - f],
        feet: [o + s * g.4 + UP * foot_y, o - s * g.4 + UP * foot_y],
        kpole: [f, f],
        footf: f,
        open: if who == Who::Girl { 0.95 } else { 0.85 },
        gaze: f,
        brow: 0.,
        mouth: 0.,
        skirt: true,
    }
}

/// 9-year-old girl standing.
pub fn girl_stand(x: f32, z: f32, f: V) -> Pose {
    stand_base(Who::Girl, x, z, f)
}

/// Girl sitting cross-legged on the mat.
pub fn girl_sit(x: f32, z: f32, f: V) -> Pose {
    let f = f.norm();
    let s = side(f);
    let o = v(x, 0., z);
    let mut p = girl_stand(x, z, f);
    p.pelvis = o + UP * 0.105;
    p.chest = o + UP * 0.365 + f * 0.025;
    p.neck = o + UP * 0.495 + f * 0.040;
    p.head = o + UP * 0.615 + f * 0.060;
    p.feet = [
        o + f * 0.21 - s * 0.095 + UP * 0.055,
        o + f * 0.24 + s * 0.095 + UP * 0.055,
    ];
    p.kpole = [s + f * 0.35 + UP * 0.28, -s + f * 0.35 + UP * 0.28];
    p.footf = -s;
    p.hands[0] = h(o + f * 0.155 + s * 0.106 + UP * 0.263, f - UP * 0.13 - s * 0.49, -UP, REST, 0.05, 0.6);
    p.hands[1] = h(o + f * 0.155 - s * 0.106 + UP * 0.263, f - UP * 0.13 + s * 0.49, -UP, REST, 0.05, 0.6);
    p.epole = [s - UP * 0.5 - f * 0.3, -s - UP * 0.5 - f * 0.3];
    p
}

/// Girl fallen back on her hands, knees together to one side.
pub fn girl_fall(x: f32, z: f32, f: V) -> Pose {
    let f = f.norm();
    let s = side(f);
    let o = v(x, 0., z);
    let mut p = girl_stand(x, z, f);
    p.pelvis = o + UP * 0.097;
    p.chest = o - f * 0.08 + UP * 0.35;
    p.neck = o - f * 0.12 + UP * 0.48;
    p.head = o - f * 0.10 + UP * 0.60;
    p.feet = [
        o + f * 0.39 + s * 0.058 + UP * 0.055,
        o + f * 0.39 - s * 0.058 + UP * 0.055,
    ];
    p.kpole = [s + UP * 0.42, s + UP * 0.42];
    p.hands[0] = h(o - f * 0.204 + s * 0.18 + UP * 0.017, f * 0.4 + s * 0.4, -UP, [0.1, 0.15, 0.15, 0.2, 0.2], 0.1, 0.4);
    p.hands[1] = h(o - f * 0.204 - s * 0.18 + UP * 0.017, f * 0.4 - s * 0.4, -UP, [0.1, 0.15, 0.15, 0.2, 0.2], 0.1, 0.4);
    p.epole = [s - f * 0.5 + UP * 0.2, -s - f * 0.5 + UP * 0.2];
    p.open = 1.25;
    p.brow = 0.9;
    p.mouth = 0.35;
    p
}

/// Girl flinching with arms raised in front of her face.
pub fn girl_flinch(x: f32, z: f32, f: V) -> Pose {
    let f = f.norm();
    let s = side(f);
    let o = v(x, 0., z);
    let mut p = girl_stand(x, z, f);
    p.pelvis = o + UP * 0.58 - f * 0.03;
    p.chest = o + UP * 0.83 - f * 0.05;
    p.neck = o + UP * 0.96 - f * 0.03;
    p.head = o + UP * 1.07 - f * 0.02;
    p.hf = (f + s * 0.68 - UP * 0.16).norm();
    p.gaze = p.hf;
    for i in 0..2 {
        let d=if i==0{s}else{-s};
        p.hands[i]=h(p.head+f*(0.158+0.055*i as f32)-d*0.046-UP*0.046,
            UP-d*0.67,f,[0.09;5],0.21,0.12);
        p.epole[i]=d*0.75+f-UP*0.6;
    }
    p.open = 0.25;
    p.brow = 1.0;
    p.mouth = 0.28;
    p
}

/// Girl at (-2.02, 0.30) facing the door, both hands holding the latch bar.
/// `k` (0..1) lifts her heels.
pub fn girl_latch(k: f32) -> Pose {
    let k = sat(k);
    let f = v(-1., 0., -0.42).norm();
    let mut p = girl_stand(-2.02, 0.30, f);
    let lift = 0.055 * k;
    p.pelvis.1 += lift;
    p.chest.1 += lift;
    p.neck.1 += lift;
    p.head.1 += lift;
    p.feet = [
        v(-2.06, 0.055 + lift * 0.9, 0.22),
        v(-1.98, 0.055 + lift * 0.9, 0.37),
    ];
    p.hands[0] = h(v(-2.175, 1.054, 0.035), v(-0.93, 0.28, -0.17).norm(), -UP, [0.4, 0.9, 1.0, 1.0, 1.1], 0.04, 0.7);
    p.hands[1] = h(v(-2.175, 1.054, 0.165), v(-0.93, 0.28, -0.12).norm(), -UP, [0.4, 0.9, 1.0, 1.0, 1.1], 0.04, 0.7);
    p.epole = [v(0.3, -0.7, -0.7), v(0.3, -0.7, 0.7)];
    p.hf = v(-0.9, 0.10, 0.35).norm();
    p.gaze = v(-1., 0.15, 0.55).norm();
    p.brow = 0.7;
    p
}

/// Girl at (-1.98, 1.55) facing the window, right hand with chalk at `tip` on x=-2.29.
pub fn girl_write(tip: V) -> Pose {
    let f = v(-1., 0., 0.);
    let mut p = girl_stand(-1.98, 1.55, f);
    let wr = tip + v(0.117, -0.055, -0.035);
    p.hands[0] = h(
        wr,
        (tip - wr).norm(),
        v(0., 0.2, -1.).norm(),
        [0.5, 0.75, 0.9, 1.0, 1.0],
        0.03,
        0.85,
    );
    p.epole[0] = v(0.5, -0.8, -0.7);
    p.epole[1]=v(0.35,-0.92,0.21);
    p.hands[1] = h(v(-2.06, 0.61, 1.69), v(-0.3, -0.9, 0.1).norm(), v(0., 0., -1.), REST, 0.05, 0.7);
    p.hf = (tip - p.head).norm();
    p.gaze = (tip - p.head).norm();
    p.open = 1.0;
    p
}

/// Bride sitting folded in the corner. `k` (0..1) raises her right index finger vertically to her stitched lips.
pub fn bride_hide(k: f32) -> Pose {
    let k = sat(k);
    let dir=v(-1.,0.,0.55).norm();
    let f = (dir-UP*0.22).norm();
    let s = side(f);
    let pelvis = v(1.75, 0.112, -1.74);
    let chest = pelvis+UP*0.581+dir*0.067;
    let neck = chest+UP*0.16+dir*0.103;
    let head = neck+UP*0.105+dir*0.155;
    let mouth = head + f * 0.094 - (UP+dir*0.22).norm()*0.072;
    // Compute exact wrist offset for her long index tip (s=1.18, 4 articulated segments)
    let r_dir = (UP-dir*0.23).norm();
    let mut hd_lips = h(v(0., 0., 0.), r_dir, -f, [0.85, 0.19, 1.12, 1.17, 1.22], 0.02, 0.6);
    let mut tmp = St::default();
    tmp.hand(&hd_lips, 1.18, true, Who::Naale);
    // Index finger is caps 1..=4 (base + 4 segments), last cap b is tip
    let idx_tip = tmp.groups[0].caps[4].b;
    hd_lips.pos = mouth + f * 0.014 + UP*0.012 - idx_tip;

    let hd_rest = h(
        pelvis+dir*0.44+s*0.2+UP*0.31,
        v(-0.4, 0.2, 0.8).norm(),
        v(-1., 0., 0.),
        [0.45, 0.55, 0.65, 0.7, 0.75],
        0.05,
        0.6,
    );
    let rhand = Hand {
        pos: mixv(hd_rest.pos, hd_lips.pos, k),
        f: mixv(hd_rest.f, hd_lips.f, k).norm(),
        n: mixv(hd_rest.n, hd_lips.n, k).norm(),
        curl: [
            mix(hd_rest.curl[0], hd_lips.curl[0], k),
            mix(hd_rest.curl[1], hd_lips.curl[1], k),
            mix(hd_rest.curl[2], hd_lips.curl[2], k),
            mix(hd_rest.curl[3], hd_lips.curl[3], k),
            mix(hd_rest.curl[4], hd_lips.curl[4], k),
        ],
        spread: mix(hd_rest.spread, hd_lips.spread, k),
        thumb: mix(hd_rest.thumb, hd_lips.thumb, k),
    };
    // Left arm wrapped closer around her knees
    let lhand = h(
        pelvis+dir*0.575+s*0.128+UP*0.31,
        s*0.64-dir*0.76+UP*0.18,
        -dir-s,
        [0.5, 0.7, 0.8, 0.85, 0.9],
        0.04,
        0.6,
    );
    Pose {
        who: Who::Naale,
        pelvis,
        chest,
        side: s,
        hside: s,
        neck,
        head,
        hf: f,
        hu: UP,
        hands: [rhand, lhand],
        epole: [s * 0.48 - UP + dir * 0.35, -s * 0.48 - UP * 0.32 + dir],
        feet: [pelvis+dir*0.47+s*0.074-UP*0.038,pelvis+dir*0.47-s*0.074-UP*0.038],
        kpole: [UP * 1.1 + f * 0.55 + s * 0.05, UP * 1.1 + f * 0.55 - s * 0.05],
        footf: dir,
        open: 1.05,
        gaze: f,
        brow: 0.2,
        mouth: 0.,
        skirt: true,
    }
}

/// Bride hiding with both hands over her mouth.
pub fn bride_cover(k: f32) -> Pose {
    let k = sat(k);
    let mut p = bride_hide(0.);
    let f = p.hf.norm();
    let s = side(f);
    let mouth = p.head + f * (0.076 * 1.22) - UP * (0.059 * 1.22);
    let rh = h(mouth + f * 0.110 + s * 0.155 - UP * 0.216, (UP - s * 0.80-f*0.19).norm(), -f, [0.4, 0.5, 0.55, 0.6, 0.65], 0.06, 0.5);
    let lh = h(mouth + f * 0.137 - s * 0.155 - UP * 0.216, (UP + s * 0.80-f*0.19).norm(), -f, [0.4, 0.5, 0.55, 0.6, 0.65], 0.06, 0.5);
    p.epole=[s*0.5-UP+f*0.3,-s*0.5-UP+f*0.3];
    p.hands[0].pos = mixv(p.hands[0].pos, rh.pos, k);
    p.hands[0].f = mixv(p.hands[0].f, rh.f, k).norm();
    p.hands[0].n = mixv(p.hands[0].n, rh.n, k).norm();
    p.hands[1].pos = mixv(p.hands[1].pos, lh.pos, k);
    p.hands[1].f = mixv(p.hands[1].f, lh.f, k).norm();
    p.hands[1].n = mixv(p.hands[1].n, lh.n, k).norm();
    for hand in &mut p.hands{
        hand.spread=mix(hand.spread,0.005,k);
        for curl in &mut hand.curl{*curl=mix(*curl,0.23,k);}
    }
    p
}

/// Bride rushing from (-2.7,0,0) under the lintel to (0.9,0,-0.6), bent forward, arms ahead.
pub fn bride_rush(u: f32) -> Pose {
    let u = sat(u);
    let base = mixv(v(-2.7, 0., 0.), v(0.9, 0., -0.6), u);
    let f = v(1., 0., -0.16).norm();
    let s = side(f);
    let mut p = stand_base(Who::Naale, base.0, base.2, f);
    p.pelvis = base + UP * 1.05;
    p.chest = base + UP * 1.38 + f * 0.34;
    p.neck = p.chest + f * 0.24 + UP * 0.10;
    p.head = p.neck + f * 0.16 - UP * 0.02;
    p.hf = (f - UP * 0.32).norm();
    p.hu = (UP + f * 0.35).norm();
    let ph = u * std::f32::consts::TAU * 2.0;
    p.feet = [
        base - f * (0.28 * ph.sin()) + s * 0.12 + UP * (0.07 + 0.08 * ph.cos().max(0.)),
        base + f * (0.28 * ph.sin()) - s * 0.12 + UP * (0.07 + 0.08 * (-ph.cos()).max(0.)),
    ];
    p.kpole = [f + UP * 0.4 + s * 0.2, f + UP * 0.4 - s * 0.2];
    p.hands = [
        h(p.chest + f * 0.95 + s * 0.22 - UP * 0.10, (f - UP * 0.15).norm(), -UP, [0.3, 0.35, 0.35, 0.4, 0.45], 0.18, 0.2),
        h(p.chest + f * 0.89 - s * 0.24 - UP * 0.16, (f - UP * 0.2).norm(), -UP, [0.3, 0.35, 0.35, 0.4, 0.45], 0.18, 0.2),
    ];
    p.epole = [s * 0.62 - UP, -s * 0.62 - UP];
    p.open = 1.15;
    p.gaze = f - UP * 0.2;
    p
}

/// From bride_hide, right arm stretched toward `tip`.
pub fn bride_reach(tip: V) -> Pose {
    let mut p = bride_hide(0.);
    let dir = (tip - p.chest).norm();
    let wr = tip - dir * 0.315;
    p.hands[0] = h(
        wr,
        dir,
        v(0., 1., 0.),
        [0.45, 0.25, 0.55, 0.65, 0.75],
        0.06,
        0.65,
    );
    p.epole[0] = v(-0.4, -0.7, -0.6);
    p.hf = (tip - p.head).norm();
    p.gaze = (tip - p.head).norm();
    p
}

/// Dada standing outside at (-2.78, 1.55) facing +x, head y 1.50 in the window.
/// Left hand holds the lantern at (-2.62, 1.09 + 0.22*raise, 1.306).
pub fn dada_window(raise: f32) -> (Pose, V) {
    let f = v(1., 0., 0.);
    let mut p = stand_base(Who::Dada, -2.78, 1.55, f);
    // Shift body slightly lower so head y sits exactly at 1.50 in the window
    let dy = 1.50 - p.head.1;
    p.pelvis.1 += dy * 0.8;
    p.chest.1 += dy;
    p.neck.1 += dy;
    p.head.1 = 1.50;
    p.feet = [v(-2.80, 0.075, 1.65), v(-2.76, 0.075, 1.45)];
    let lo = v(-2.62, 1.09 + 0.22 * raise, 1.306);
    // Left hand (index 1) holds lantern ring
    p.hands[1] = h(
        lo + v(0., 0.31, 0.),
        v(0.1, -1., 0.).norm(),
        v(0., 0., -1.),
        [1.1, 1.25, 1.25, 1.3, 1.3],
        0.02,
        0.9,
    );
    p.epole[1] = v(-0.5, -0.8, -0.6);
    p.hands[0] = h(
        v(-2.64, 0.88, 1.72),
        v(0.2, -1., 0.).norm(),
        v(0., 0., 1.),
        REST,
        0.05,
        0.7,
    );
    p.open = 0.96;
    p.gaze = v(1., -0.05, 0.);
    (p, lo)
}

/// Dada at the window pressing his right thumb onto the outer glass at `tip` (x=-2.31).
pub fn dada_press(tip: V, raise: f32) -> (Pose, V) {
    let (mut p, lo) = dada_window(raise);
    let f = v(0.85, 0.45, -0.25).norm();
    let mut hd = h(v(0., 0., 0.), f, v(0.8, -0.45, 0.1).norm(), [0.15, 1.2, 1.35, 1.4, 1.4], 0.02, 0.95);
    let dt = St::thumb_tip(&hd, 1., true);
    hd.pos = tip - dt - v(0.010, 0., 0.);
    p.hands[0] = hd;
    p.epole[0] = v(-0.6, -0.8, 0.7);
    (p, lo)
}

/// Dada writing on the outer door while his head turns toward the camera.
pub fn dada_write_blind(tip: V, lift: f32, cam_pos: V) -> Pose {
    let tip = tip - v(lift, 0., 0.);
    let mut p = stand_base(Who::Dada, -2.83, tip.2 - 0.10, v(0.78, 0., 0.62));
    let f = v(0.50, 0.62, -0.60);
    let hd = h(
        tip + v(-0.105, -0.105, 0.115),
        f,
        v(0.70, -0.25, -0.40),
        [0.55, 0.85, 0.95, 1.05, 1.1],
        0.02,
        0.9,
    );
    p.hands[0] = hd;
    p.epole[0] = v(-0.6, -1., 0.8);
    let look = (cam_pos - p.head).norm();
    p.hf = look;
    p.gaze = look;
    p.open = 0.65;
    p
}

/// Corner curtain drape pulled over the bride (nine folded strips over crown, cheek and shoulder).
/// Covers her left half only (higher z); her right eye stays visible.
pub fn add_drape(st: &mut St) {
    let k = sat(st.drape);
    if k <= 0.001 {
        return;
    }
    let p=bride_hide(0.);
    let side=p.side;
    let dir=p.footf;
    let mut caps=Vec::new();
    for i in 0..9{
        let t=i as f32/8.;
        let top=v(1.75+0.23*t,2.05,-2.02);
        let at=|p:V|mixv(v(top.0,p.1,top.2),p,k);
        let crown=at(p.head+UP*0.18-side*(0.004+0.18*t)+dir*0.035);
        let cheek=at(p.head+UP*0.014-side*(0.039+0.225*t)+dir*(0.175-0.21*t));
        let shoulder=at(p.chest+UP*0.052-side*(0.113+0.21*t)+dir*(0.34-0.31*t));
        let floor=at(p.pelvis-UP*0.077-side*(0.21+0.24*t)+dir*(0.48-0.38*t));
        caps.extend([c(top,crown,0.025,0.023),c(crown,cheek,0.023,0.026),c(cheek,shoulder,0.026,0.03),c(shoulder,floor,0.03,0.034)]);
    }
    st.groups.push(Group::new(caps, 0.014, mt::CURTAIN, 4, false));
}

/// One unit of steps is one heel strike. The stance ankle stays in world space.
pub fn dada_stride(origin: V, forward: V, steps: f32, step_len: f32) -> Pose {
    let f = v(forward.0, 0., forward.2).norm();
    let s = side(f);
    let root = origin + f * (steps * step_len);
    let mut p = stand_base(Who::Dada, root.0, root.2, f);
    let phase = steps * std::f32::consts::PI;
    let (weight, lead) = phase.sin_cos();
    let rise = weight * weight;
    p.hside = (s + f * (0.105 * lead)).norm();
    p.side = (s - f * (0.085 * lead)).norm();
    p.pelvis = root + UP * (0.866 + 0.024 * rise) + s * (0.032 * weight);
    p.chest = root + UP * (1.227 + 0.019 * rise) + s * (0.021 * weight) + f * 0.031;
    p.neck = p.chest + UP * 0.185 + f * 0.014;
    p.head = p.neck + UP * (0.14 - 0.009 * rise) + f * 0.021 - s * (0.009 * weight);
    p.hf = (f - UP * (0.038 + 0.009 * lead)).norm();
    for i in 0..2 {
        let sign = if i == 0 { 1. } else { -1. };
        let cycle = (steps + i as f32).rem_euclid(2.);
        let swing = sat(cycle - 1.);
        let plant = steps - cycle + 0.5;
        let reach = plant + 2. * ss(0., 1., swing);
        let lift = (std::f32::consts::PI * swing).sin().max(0.);
        p.feet[i] = origin + f * (reach * step_len) + s * (sign * 0.094)
            + UP * (0.075 + 0.067 * lift);
        let arm = -sign * (phase - 0.19).cos();
        p.hands[i] = h(p.chest + p.side * (0.258 * sign)
            - UP * (0.44 - 0.032 * arm * arm) + f * (0.038 + 0.144 * arm),
            (-UP + f * (0.15 + 0.28 * arm)).norm(), -s * sign, REST, 0.045, 0.66);
        p.epole[i] = -f - UP * 0.42 + s * (0.13 * sign);
    }
    p
}

/// Palm crosses the XY bail along Z. The proximal joints hook below its crown.
pub fn lantern_grip(p: &mut Pose, base: V) {
    let apex = base + UP * 0.311;
    let shoulder = p.chest - p.side.norm() * 0.175 + UP * 0.064;
    let across = v(0., 0., if apex.2 < shoulder.2 { -1. } else { 1. });
    p.hands[1] = h(apex - across * 0.074 + UP * 0.017, across, -UP,
        [1.17, 1.39, 1.42, 1.44, 1.46], 0.012, 0.92);
    p.epole[1] = -UP * 0.86 - UP.cross(p.side).norm() * 0.68 - p.side * 0.12;
}

#[cfg(test)]
mod stride_tests {
    use super::*;
    #[test]
    fn planted_ankles_and_single_root_advance() {
        let o = v(-4.05, -0.16, 0.3);
        let f = v(-1., 0., 0.);
        let pose = |t| dada_stride(o, f, t, 0.5);
        for step in 0..4 {
            let i = step % 2;
            let anchor = pose(step as f32).feet[i];
            for j in 0..=13 {
                let t = step as f32 + j as f32 / 13.;
                let p = pose(t);
                assert!((p.feet[i] - anchor).len() < 1e-5);
                assert!((anchor.1 - o.1 - 0.075).abs() < 1e-5);
                assert!(((p.pelvis - o).dot(f) - t * 0.5).abs() < 1e-5);
                if j > 0 && j < 13 { assert!(p.feet[1-i].1 > anchor.1); }
            }
        }
    }
}

/// Apply after dada_stride. Recover the origin height from the planted ankle.
/// Only the swinging foot blends across the lip, clearing stone before descending.
pub fn ground_stride(p: &mut Pose) {
    let stance = p.feet[0].1.min(p.feet[1].1);
    let shift = -0.22 * ss(-3.88, -4.42, p.pelvis.0) - (stance - 0.075);
    for joint in [&mut p.pelvis, &mut p.chest, &mut p.neck, &mut p.head,
                  &mut p.hands[0].pos] {
        joint.1 += shift;
    }
    p.hands[1].pos.1 += shift;
    for foot in &mut p.feet {
        let lift = foot.1 - stance;
        let width = 0.25 * sat(lift / 0.067);
        let drop = if width < 0.0001 {
            if foot.0 < -4.10 { 0.22 } else { 0. }
        } else { 0.22 * ss(-4.10, -4.10-width, foot.0) };
        foot.1 = 0.075 + lift - drop;
    }
}

#[cfg(test)]
mod shore_contact_145 {
    use super::*;
    #[test]
    fn support_stays_on_its_own_level() {
        for i in 0..20 {
            let mut p = dada_stride(v(-3.07,0.,0.25),v(-1.,0.,0.),1.+i as f32/10.,0.56);
            ground_stride(&mut p);
            let (j,x,y) = if i<10 {(1,-3.91,0.075)} else {(0,-4.47,-0.145)};
            assert!((p.feet[j].0-x).abs()<1e-5 && (p.feet[j].1-y).abs()<1e-5);
        }
    }
}
