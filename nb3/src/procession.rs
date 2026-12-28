fn shot_b16(mut s: St, fr: i32) -> St {
    s.inside = false;
    s.strip = true;
    s.rain = 0.16;
    s.ep3_village.enabled = true;
    s.ep3_village.ignite_wave = 1.0;
    s.ep3_village.snuff_wave = 0.0;
    s.ep3_village.dawn = 0.0;
    crate::ep3_baraati::march_lane(&mut s, fr);
    s.amb = v(0.012, 0.016, 0.024);
    s.exposure = 1.08;

    // Restrained head-led turn from glass toward flooded lane: eyes -> head -> shoulders/body.
    let eyes_u = fss(984, 998, fr);
    let head_u = fss(988, 1006, fr);
    let body_u = fss(994, 1013, fr);
    let yaw_body = mix(0.35, std::f32::consts::PI - 0.18, body_u);
    let yaw_head = mix(0.35, std::f32::consts::PI - 0.12, head_u);
    let yaw_gaze = mix(0.35, std::f32::consts::PI - 0.06, eyes_u);
    let f_body = v(yaw_body.cos(), 0.0, yaw_body.sin()).norm();
    let f_head = v(yaw_head.cos(), -0.04, yaw_head.sin()).norm();
    let f_gaze = v(yaw_gaze.cos(), -0.04, yaw_gaze.sin()).norm();

    let mut p = stand_base(Who::Dada, DADA_EXT_START.0, DADA_EXT_START.2, f_body);
    p.hf = f_head;
    p.gaze = f_gaze;
    p.open = 0.82;
    p.brow = mix(0.28, 0.42, head_u);
    breathe(&mut p, fr, 0.5);
    dada(&mut s, &p);

    s.lantern = Some(SILL_LANTERN_POS);
    s.lit = flick(s.t);
    add_lane_lights(&mut s);

    // Over-the-shoulder exterior camera (strictly x < -2.30) revealing real baraat down lane.
    let u = fss(984, 1013, fr);
    cam(
        &mut s,
        mixv(v(-2.46, 1.54, 0.78), v(-2.48, 1.52, 0.72), u),
        v(-5.70, 1.02, 0.22),
        74.0,
    );
    actor_lights(
        &mut s,
        p.head,
        v(-0.82, 0.0, 0.57).norm(),
        -1.0,
        WARM_1900K * 1.18,
        RIM_B * 0.55,
        SKY_FILL * 0.42,
        0.0008,
    );
    shake(&mut s, 0.003, 319.);
    s
}

// =========================================================================
// Shot 16: B17 (1014..1116, 42.250-46.500 s) — Command, Chalk ಬಾ/AAO, Pickup & First Step
// =========================================================================
fn shot_b17(mut s: St, fr: i32) -> St {
    s.inside = false;
    s.strip = true;
    s.rain = 0.24;
    s.ep3_village.enabled = true;
    s.ep3_village.ignite_wave = 1.0;
    s.ep3_village.snuff_wave = 0.0;
    s.ep3_village.dawn = 0.0;
    crate::ep3_baraati::march_lane(&mut s, fr);
    s.amb = v(0.015, 0.020, 0.032);
    s.exposure = 1.08;
    s.lantern = Some(SILL_LANTERN_POS);
    s.lit = flick(s.t);
    add_lane_lights(&mut s);

    procession_print(&mut s,fr);
    if fr < 1046 {
        // Command beat: Dada outside and baraat crowd visible in the same composition.
        let mut p = stand_base(Who::Dada, DADA_EXT_START.0, DADA_EXT_START.2, v(-0.92, 0.0, 0.39).norm());
        p.hf = v(-0.86, -0.02, 0.51).norm();
        p.gaze = p.hf;
        p.open = 0.90;
        p.brow = 0.55;
        p.mouth = wave_mouth("B17", s.t);
        breathe(&mut p, fr, 0.3);
        dada(&mut s, &p);

        s.fword = 0.0;
        s.flbl = 0.0;
        if fr < 1034 {
            cam(&mut s,v(-8.52,2.44,0.29),v(-3.15,1.20,0.30),64.);
        } else {
            cam(&mut s,v(-4.27,1.56,0.72),p.head-UP*0.056,34.);
        }
        actor_lights(
            &mut s,
            p.head,
            p.hf,
            -1.0,
            WARM_1900K * 1.35,
            RIM_B * 0.72,
            SKY_FILL * 0.48,
            0.0008,
        );
        shake(&mut s, 0.008, 320.);
    } else if fr < 1084 {
        // Insert: Kannada ಬಾ / AAO traced with chalk thumb on dry stone next to own footprint;
        // red threads leap from bride's sari edge to the chalk mark.
        s.fw_c = v(-3.60,0.,0.18);
        s.fig = false;
        s.fword = flin(1046,1076,fr);
        s.flbl = fss(1062,1082,fr);
        let (mut p,tip) = procession_draw(fr,s.fword);
        p.open = 0.88;
        p.brow = 0.52;
        p.mouth = wave_mouth("B17", s.t);
        breathe(&mut p, fr, 0.3);
        dada(&mut s, &p);
        chalk_dust(&mut s, tip, 1046.0 / 24.0, 42, 0.24, 320);

        cam(&mut s,v(-4.26,1.22,0.01),v(-3.66,0.02,0.22),72.);
        pt(&mut s, v(-3.90, 0.92, 0.12), WARM_1900K * 1.45, 12., 0.0008);
        pt(&mut s, v(-2.85, 1.15, 0.88), RIM_B * 0.68, 12., 0.0);
        shake(&mut s, 0.008, 320.);
    } else {
        // Pick up stacked card/photo with LEFT hand; take first step over dry edge (-4.10) by f1115.
        let step_u = flin(1094,1116,fr);
        let mut p = procession_walk(fr.max(1094));
        if fr < 1095 {
            let lift = fss(1084,1095,fr);
            let turn = mix(1.40, std::f32::consts::PI,lift);
            let forward = v(turn.cos(),0.,turn.sin());
            p.side = side(forward);
            p.hside = p.side;
            let shift = v(0.185,-0.095,0.31)*(1.-lift);
            p.chest += shift;
            p.neck += shift;
            p.head += shift;
            p.hands[0].pos = p.chest+p.side*0.25-UP*0.43;
        }
        procession_stack(&mut s,&mut p,fr);
        p.hf = mixv(v(0.36,-0.46,0.81),v(-1.,-0.04,0.),fss(1084,1096,fr)).norm();
        p.gaze = p.hf;
        p.open = 0.90;
        p.brow = 0.56;
        p.mouth = wave_mouth("B17", s.t);
        breathe(&mut p, fr, 0.3);
        dada(&mut s, &p);

        s.fword = 1.0;
        s.flbl = 1.0;
        s.fw_c = v(-3.60,0.,0.18);
        cam(&mut s,mixv(v(-4.04,1.76,1.41),v(-6.10,1.54,0.48),step_u),
            p.chest-UP*0.09,52.);
        actor_lights(
            &mut s,
            p.head,
            p.hf,
            -1.0,
            WARM_1900K * 1.35,
            RIM_B * 0.85,
            SKY_FILL * 0.52,
            0.0008,
        );
        shake(&mut s, 0.012, 320.);
    }
    s
}

// =========================================================================
// Shot 17: B18_19 (1116..1260, 46.500-52.500 s) — DROP 2! March, Wipe, Snuff & Dawn
// =========================================================================
fn shot_b18_19(mut s: St, fr: i32) -> St {
    if fr < 1176 {
        // Strongest impact: 2-frame inversion + foot plant shake; Dada & ranks march -X together.
        s.invert = fr == 1116 || fr == 1117;
        s.inside = false;
        s.strip = true;
        s.rain = 0.22;
        s.ep3_village.enabled = true;
        s.ep3_village.ignite_wave = 1.0;
        s.ep3_village.snuff_wave = 0.0;
        s.ep3_village.dawn = flin(1156, 1176, fr) * 0.12;
        crate::ep3_baraati::march_lane(&mut s, fr);
        s.amb = v(0.016, 0.022, 0.036);
        s.exposure = 1.12;
        s.lantern = Some(SILL_LANTERN_POS);
        s.lit = flick(s.t);
        add_lane_lights(&mut s);

        let steps = crate::ep3_baraati::procession_steps(fr);
        let mut p = procession_walk(fr);
        let cur_x = p.pelvis.0;
        let (card_o,n,u) = procession_stack(&mut s,&mut p,fr);
        procession_wipe(&mut p,card_o,n,u,0.,fss(1168,1178,fr));
        p.open = 0.90;
        p.brow = 0.58;
        breathe(&mut p, fr, 0.3);
        dada(&mut s, &p);

        let r_c = u.cross(n).norm();
        let u_c = n.cross(r_c);
        s.ep3_props.threads = vec![(
            card_o + u_c * 0.090 + n * 0.003,
            card_o + u_c * 0.18 + r_c * 0.26 + n * 0.06,
        )];
        s.ep3_props.thread_tension = 0.92;

        // Establish the pivot from above, then retreat down the open aisle.
        let kick = (-((fr - 1116) as f32) * 0.24).exp();
        let fph = steps.fract();
        let plant = (-fph * 9.0).exp() * 0.045;
        if fr < 1134 {
            cam(&mut s,v(-2.58,2.68,0.25),v(-5.46,0.61,0.25),82.);
        } else {
            cam(&mut s,v(cur_x-3.55,1.05,0.25),v(cur_x,0.67,0.25),
                mix(53.,59.,fss(1134,1170,fr)));
        }
        pt(&mut s, v(cur_x - 1.1, 1.85, 1.35), WARM_1900K * 4.2, 6.0, 0.0008);
        pt(&mut s, v(cur_x + 1.8, 2.25, -1.25), RIM_B * 3.8, 6.0, 0.0);
        shake(&mut s, 0.34 * kick + plant + 0.010, 321.);
    } else if fr < 1218 {
        // OUTSIDE wipe in LEFT hand with white right thumb contact; photo vanishes,
        // threads snap, lights visibly extinguish in wave. No tabletop return.
        s.inside = false;
        s.strip = true;
        s.rain = 0.10;
        let wipe = flin(1178, 1210, fr);
        let dawn = mix(0.12, 0.35, flin(1176, 1217, fr));
        s.ep3_village.enabled = true;
        s.ep3_village.ignite_wave = 1.0;
        s.ep3_village.snuff_wave = flin(1182, 1217, fr);
        s.ep3_village.dawn = dawn;
        crate::ep3_baraati::march_lane(&mut s, fr);
        s.amb = mixv(v(0.018, 0.020, 0.030), v(0.045, 0.058, 0.082), dawn);
        s.exposure = 1.10;
        s.lantern = Some(SILL_LANTERN_POS);
        s.lit = flick(s.t);
        add_lane_lights(&mut s);

        let mut p = procession_walk(fr);
        let (card_o,card_n,card_u) = procession_stack(&mut s,&mut p,fr);
        let tip = procession_wipe(&mut p,card_o,card_n,card_u,wipe,fss(1168,1178,fr));
        p.hf = (card_o-p.head).norm();
        p.gaze = p.hf;
        p.open = 0.86;
        p.brow = 0.48;
        breathe(&mut p, fr, 0.2);
        dada(&mut s, &p);
        chalk_dust(&mut s, tip, 1178.0 / 24.0, 26, 0.18, 322);

        let snap = flin(1200, 1216, fr);
        let r_c = card_u.cross(card_n).norm();
        let u_c = card_n.cross(r_c);
        s.ep3_props.card_wipe = wipe;
        s.ep3_props.pocket_fade = mix(0.15, 1.0, wipe);
        s.ep3_props.threads = vec![
            (
                card_o + u_c * 0.090 + r_c * 0.018 + card_n * 0.003,
                card_o + u_c * 0.130 + r_c * 0.180 + card_n * 0.025,
            ),
            (
                card_o + u_c * 0.088 - r_c * 0.020 + card_n * 0.003,
                card_o + u_c * 0.120 - r_c * 0.172 + card_n * 0.022,
            ),
        ];
        s.ep3_props.thread_tension = mix(0.95, 0.08, wipe);
        s.ep3_props.thread_snap = snap;

        let reveal = fss(1206,1216,fr);
        cam(&mut s,mixv(card_o+card_n*0.72+r_c*0.18+u_c*0.12,p.pelvis+v(-3.6,0.65,0.),reveal),
            mixv(card_o+card_u*0.015,p.chest,reveal),mix(40.,60.,reveal));
        pt(&mut s, card_o + card_n * 0.65 + UP * 0.22, mixv(WARM_1900K * 1.15, DAWN_5200K * 0.55, wipe), 12., 0.0006);
        pt(&mut s, p.head + v(0.55, 0.45, -0.65), RIM_B * 0.72, 12., 0.0);
        shake(&mut s, 0.012, 322.);
    } else {
        // Sill lantern snuffs LAST, physical dark stitch drops, bride smiles into 5200 K dawn haze.
        s.inside = false;
        s.rain = 0.08;
        let dawn = mix(0.35, 0.78, flin(1218, 1259, fr));
        s.ep3_village.enabled = true;
        s.ep3_village.ignite_wave = 0.0;
        s.ep3_village.snuff_wave = 1.0;
        s.ep3_village.dawn = dawn;
        s.ep3_stitch = 1.0 - flin(1224, 1244, fr);
        s.eye_glow = mix(0.35, 0.0, flin(1220, 1250, fr));
        s.amb = mixv(AMB_OUT, v(0.028, 0.036, 0.048), dawn);
        s.exposure = 1.00;

        let sill_lit = 1.0 - flin(1218, 1234, fr);
        s.lantern = Some(SILL_LANTERN_POS);
        s.lit = sill_lit * flick(s.t);
        if sill_lit > 0.01 {
            let sill_color = WARM_1900K * (0.95 * s.lit);
            pt(&mut s, SILL_LANTERN_POS + v(0., 0.125, 0.), sill_color, 14., 0.0014);
        }

        let mut b = bride_hide(0.0);
        let base = v(-2.90, 0.0, 1.55);
        b.pelvis = base + UP * 0.68;
        b.chest = base + UP * 1.16;
        b.neck = base + UP * 1.38;
        b.head = base + UP * 1.52;
        b.hf = v(-0.84, 0.04, 0.54).norm();
        b.gaze = b.hf;
        b.side = side(b.hf);
        b.hside = b.side;
        b.feet = [base + b.side * 0.10 + UP * 0.06, base - b.side * 0.10 + UP * 0.06];
        b.hands[0].pos = b.pelvis + b.side * 0.22 + UP * 0.14;
        b.hands[1].pos = b.pelvis - b.side * 0.22 + UP * 0.14;
        b.open = 0.88;
        b.mouth = 0.34 * fss(1232, 1256, fr);
        breathe(&mut b, fr, 0.4);
        body(&mut s, &b);

        // Physical dark stitch thread dropping downward from bride's lips once released.
        let drop_u = flin(1224, 1256, fr);
        if drop_u > 0.0 {
            let fall = 0.95 * drop_u * drop_u;
            let mouth_p = b.head + b.hf * 0.09 - UP * 0.065;
            s.ep3_props.active = true;
            s.ep3_props.threads = vec![(
                mouth_p - b.side * 0.025 - UP * fall,
                mouth_p + b.side * 0.025 - UP * (fall + 0.015),
            )];
            s.ep3_props.thread_tension = 0.35;
            s.ep3_props.thread_snap = 0.65 * drop_u;
        }

        let u = fss(1218, 1259, fr);
        cam(&mut s, mixv(v(-3.78, 1.52, 2.08), v(-3.70, 1.54, 2.02), u), b.head + v(0.0, -0.02, 0.0), 34.0);
        actor_lights(&mut s, b.head, b.hf, -1.0, DAWN_5200K * 0.58, SKY_FILL * 0.26, SUN_5400K * 0.34, 0.0006);
        shake(&mut s, 0.005, 323.);
    }
    s
}

fn procession_walk(fr: i32) -> Pose {
    let steps = crate::ep3_baraati::procession_steps(fr);
    let mut p = dada_stride(v(-4.19,0.,0.25),v(-1.,0.,0.),steps,0.56);
    ground_stride(&mut p);
    p
}

fn procession_stack(s: &mut St, p: &mut Pose, fr: i32) -> (V,V,V) {
    let lift = fss(1084,1095,fr);
    let show = fss(1165,1178,fr);
    let forward = UP.cross(p.side).norm();
    let n = mixv(UP,(forward*0.75+UP*0.58-p.side*0.32).norm(),show).norm();
    let r = (-p.side+n*p.side.dot(n)).norm();
    let u = n.cross(r).norm();
    let o = mixv(v(-2.68,0.96,0.88),
        p.chest-p.side*mix(0.21,0.035,show)+forward*mix(0.24,0.285,show)-UP*0.085,lift);
    p.hands[1] = h(
        o - u * 0.044 - n * 0.032,
        (u * 0.985 - n * 0.17).norm(),
        n,
        [0.05, 0.03, 0.03, 0.03, 0.03],
        0.035,
        0.25,
    );
    p.epole[1] = -p.side-UP*0.5;
    s.ep3_props.active = true;
    s.ep3_props.card = Some((o,n,u));
    s.ep3_props.pocket_photo = Some((o+u*0.073+n*0.005,n,u));
    s.ep3_props.pocket_fade = 0.15;
    (o,n,u)
}

fn procession_wipe(p: &mut Pose, o: V, n: V, u: V, wipe: f32, amount: f32) -> V {
    let r = u.cross(n).norm();
    let u = n.cross(r);
    let forward = UP.cross(p.side).norm();
    let tip = o+r*((mix(0.12,0.96,wipe)-0.5)*0.13)-u*0.011+n*0.0026;
    let mut hand = h(
        V::default(),
        (r * 0.74 - u * 0.50 - n * 0.44).norm(),
        (-r * 0.30 - u * 0.59 - n * 0.75).norm(),
        [0.12, 1.40, 1.50, 1.55, 1.55],
        0.02,
        0.95,
    );
    let center = St::thumb_center(&hand,1.,true);
    let radius = (St::thumb_tip(&hand,1.,true)-center).len();
    hand.pos = mixv(p.hands[0].pos,tip+n*radius-center,amount);
    if amount>0. {
        p.hands[0] = hand;
        p.epole[0] = p.side - UP * 0.35 - forward * 0.85;
    }
    tip
}

fn procession_print(s: &mut St, fr: i32) {
    // Tangential slices through submerged capsules leave thin wet marks on stone.
    let origin = v(-3.91,0.,0.21);
    let mut marks = Vec::new();
    let mut stain = |x:f32,z:f32,length:f32,r:f32| {
        let a = origin+v(x,0.0025-r,z);
        marks.push(c(a,a+v(length,0.,0.),r,r));
    };
    // Keep every buried cap short of the exposed edge of the slab.
    for j in -2..=2 {
        let z = j as f32;
        stain(0.067+0.003*z*z,z*0.010,0.039-0.005*z*z,0.034);
        stain(-0.077+0.004*z*z,z*0.014,0.060-0.006*z*z,0.047);
    }
    stain(-0.042,0.021,0.12,0.052);
    for i in 0..5 {
        let j=i as f32;
        stain(-0.132+j*j*0.0017,-0.035+j*0.018,0.005,0.027-j*0.004);
    }
    s.groups.push(Group::new(marks,0.0001,mt::MUD,0,false));
    let hem = v(-3.75,0.135,0.635);
    let n = v(-1.,0.,0.);
    s.hem = Some((hem,n,UP));
    let leap = fss(1052,1074,fr);
    s.ep3_props.active = true;
    s.ep3_props.threads = [-1_f32,1.].iter().map(|&sign| {
        let x = sign*0.022;
        let y: f32 = -0.098;
        let wave = 0.009*(x*26_f32+y*6.).sin()+0.004*(x*52.-y*14.).sin();
        let torn = hem+UP*y+UP.cross(n)*x+n*(wave+0.0035);
        (torn,mixv(v(-3.28,0.015,0.38+sign*0.04),
            origin+v(sign*0.068,0.003,0.),leap))
    }).collect();
    s.ep3_props.thread_tension = mix(0.32,0.96,leap);
}

fn procession_draw(fr: i32, progress: f32) -> (Pose,V) {
    let mut p = stand_base(Who::Dada,-3.10,0.34,v(-1.,0.,0.));
    p.pelvis = v(-3.055,0.376,0.36);
    p.chest = v(-3.42,0.475,0.35);
    p.neck = v(-3.535,0.59,0.45);
    p.head = v(-3.62,0.69,0.54);
    p.kpole = [v(-0.45,0.,-1.),v(-0.6,0.,1.)];
    p.feet = [v(-3.13,0.075,0.14),v(-3.18,0.075,0.55)];
    p.hands[1].pos = v(-3.27,0.37,0.624);
    p.epole[0] = v(0.5,-0.1,-1.);
    let point = fss(1076,1080,fr);
    let tip = mixv(v(-3.60+0.052*(progress*15.7).sin(),0.003,0.48-progress*0.60),
        v(-3.81,0.063,0.14),point);
    let mut hand = h(V::default(),v(-0.48,-0.87,0.).norm(),v(1.,0.,0.),
        [0.1,mix(1.35,0.,point),1.42,1.42,1.42],0.02,0.96);
    hand.pos = tip - St::thumb_tip(&hand,1.,true);
    p.hands[0] = hand;
    p.hf = (tip-p.head).norm();
    p.gaze = p.hf;
    (p,tip)
}

#[cfg(test)]
mod procession_contact_145 {
    use super::*;

    #[test]
    fn thumb_pad_matches_skin_capsule() {
        let mut st = St::default();
        st.hand(&HAND,1.,true,Who::Dada);
        let skin = &st.groups[0].caps;
        let distal = skin[skin.len()-2];
        assert!((St::thumb_center(&HAND,1.,true)-distal.b).len()<1e-6);
        let pad = St::thumb_tip(&HAND,1.,true);
        assert!(((pad-distal.b).len()-distal.rb).abs()<1e-6);
    }

    #[test]
    fn reachable_chalk_and_ink() {
        for fr in 1046..1084 {
            let (mut p,tip) = procession_draw(fr,flin(1046,1076,fr));
            breathe(&mut p,fr,0.3);
            let shoulder = p.chest+p.side*0.175+(p.chest-p.pelvis).norm()*0.064;
            assert!((shoulder-p.hands[0].pos).len()<=0.545,"chalk {fr}");
            assert!((St::thumb_tip(&p.hands[0],1.,true)-tip).len()<1e-5);
        }
        for fr in 1178..=1210 {
            let mut st = St::default();
            let mut p = procession_walk(fr);
            let (o,n,u) = procession_stack(&mut st,&mut p,fr);
            let tip = procession_wipe(&mut p,o,n,u,flin(1178,1210,fr),1.);
            let center = St::thumb_center(&p.hands[0],1.,true);
            assert!((center-tip-n*0.0104).len()<1e-5);
            assert!(((tip-o).dot(n)-0.0026).abs()<1e-5);
            assert!((st.ep3_props.pocket_photo.unwrap().0-tip).dot(u)>0.046+0.0104);
        }
    }

    #[test]
    fn portrait_framing_and_clear_center() {
        for fr in [1020,1125,1155,1170] {
            let s = if fr<1116 {shot_b17(St::default(),fr)} else {shot_b18_19(St::default(),fr)};
            let f = (s.tgt-s.cam).norm();
            let r = f.cross(UP).norm();
            let u = r.cross(f);
            let visible = |point:V| {
                let d = point-s.cam;
                let half = d.dot(f)*(s.fov.to_radians()*0.5).tan();
                d.dot(r).abs()<half*9./16. && d.dot(u).abs()<half
            };
            let head = s.heads[0].pos;
            assert!(visible(head),"Dada {fr}");
            let pairs = s.ep3_baraati.list.chunks_exact(4).filter(|rank|
                rank[..2].iter().all(|b|visible(b.pos+UP*(1.55*b.scale)))).count();
            assert!(pairs>=2,"{fr} shows {pairs} inner pairs");
            let depth = (head-s.cam).dot(f);
            for i in 0..160 {
                let q = s.cam+f*(depth*i as f32/160.);
                assert!(crate::ep3_baraati::map_baraati(&s,q).0>0.,"blocked at {fr}");
            }
        }
    }

    #[test]
    fn wipe_left_hand_clears_card_and_photo() {
        for fr in 1176..=1217 {
            let mut st = St::default();
            let mut p = procession_walk(fr);
            let (o, n, u) = procession_stack(&mut st, &mut p, fr);
            let r_c = u.cross(n).norm();
            let u_c = n.cross(r_c);
            let mut fresh = St::default();
            fresh.hand(&p.hands[1], 1., false, Who::Dada);
            for cap in &fresh.groups[0].caps {
                for (pt, rad) in [(cap.a, cap.ra), (cap.b, cap.rb)] {
                    let d = pt - o;
                    let lr = d.dot(r_c);
                    let lu = d.dot(u_c);
                    if lr.abs() <= 0.068 && lu >= -0.092 && lu <= 0.122 {
                        let ln = d.dot(n);
                        assert!(
                            ln + rad <= -0.0015,
                            "f{fr} left hand pierces card/photo: lr={lr:.4} lu={lu:.4} ln+rad={:.4}",
                            ln + rad
                        );
                    }
                }
            }
        }
        for fr in [1100, 1125, 1170] {
            let mut st = St::default();
            let mut p = procession_walk(fr);
            procession_stack(&mut st, &mut p, fr);
            let sh = p.chest - p.side * 0.175 + (p.chest - p.pelvis).norm() * 0.064;
            assert!(
                (sh - p.hands[1].pos).len() <= 0.545,
                "left hand unreachable at f{fr}"
            );
        }
    }

    #[test]
    fn wipe_right_hand_and_threads_in_front() {
        for fr in [1178, 1196, 1210] {
            let mut st = St::default();
            let mut p = procession_walk(fr);
            let (card_o, card_n, card_u) = procession_stack(&mut st, &mut p, fr);
            procession_wipe(&mut p, card_o, card_n, card_u, flin(1178, 1210, fr), fss(1168, 1178, fr));
            let sh = p.chest + p.side * 0.175 + (p.chest - p.pelvis).norm() * 0.064;
            assert!(
                (sh - p.hands[0].pos).len() <= 0.545,
                "right hand unreachable at f{fr}"
            );
            let wrist_n = (p.hands[0].pos - card_o).dot(card_n);
            assert!(wrist_n < 0.115, "right wrist too close to lens at f{fr}: {wrist_n:.4}");

            let s = shot_b18_19(St::default(), fr);
            let (so, sn, _su) = s.ep3_props.card.expect("card missing");
            assert_eq!(s.ep3_props.threads.len(), 2, "expected 2 threads at f{fr}");
            for (a, b) in &s.ep3_props.threads {
                assert!((*a - so).dot(sn) >= 0.002, "thread start behind card at f{fr}");
                assert!((*b - so).dot(sn) >= 0.002, "thread end behind card at f{fr}");
                assert!((*b - *a).len() >= 0.15, "thread too short at f{fr}");
            }
        }
    }
}
