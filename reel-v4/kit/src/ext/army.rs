//! A dead army of simple figures that can step back, turn their heads, and kneel in a wave.
//! `{"kind": "army", "t0": 0.0, "rows": [{"x": [-4.2,-3.1,-2.0,2.0,3.1,4.2], "z0": -19, "dz": -1.45, "n": 12, "face": 0}], "kneel": {"from": [0,0,-5], "speed": 12, "after": 0.12}, "seed": 505}`
use super::{within, Extra, Now};
use crate::json::*;
use crate::mats::Mats;
use crate::solid::*;
use crate::stage::Stage;
use reelcore::{m::*, scene::*};
use std::sync::Arc;

struct Soldier {
    pos: V,
    face_deg: f32,
    scale: f32,
    cloth_idx: usize,
    seed_i: i32,
}

struct TurnHeads {
    t: f32,
    to: V,
    k: f32,
}

struct Kneel {
    from: V,
    speed: f32,
    after: f32,
}

struct BackOff {
    t: f32,
    from: V,
    dist: f32,
}

struct Army {
    t0: f32,
    soldiers: Vec<Soldier>,
    turn_heads: Option<TurnHeads>,
    kneel: Option<Kneel>,
    back_off: Option<BackOff>,
    cloth: [u8; 3],
    legs: u8,
    skin: u8,
    hair: u8,
    seed: i32,
}

struct Pose {
    ankle: [V; 2],
    knee: [V; 2],
    pelvis: V,
    chest: V,
    shoulder: [V; 2],
    elbow: [V; 2],
    hand: [V; 2],
    head: V,
}

/// Local joint positions (metres, height 1.72, front +z at face 0).
/// `k` = 0 standing, 1 kneeling.
fn pose(k: f32) -> Pose {
    let pair = |sx_p: f32, sy: f32, sz: f32, kx_p: f32, ky: f32, kz: f32| -> [V; 2] {
        [
            mixv(v(-sx_p, sy, sz), v(-kx_p, ky, kz), k),
            mixv(v(sx_p, sy, sz), v(kx_p, ky, kz), k),
        ]
    };
    Pose {
        ankle: pair(0.09, 0.06, 0.00, 0.11, 0.06, -0.24),
        knee: pair(0.09, 0.47, 0.03, 0.12, 0.09, 0.20),
        pelvis: mixv(v(0., 0.88, 0.), v(0., 0.32, -0.14), k),
        chest: mixv(v(0., 1.38, 0.), v(0., 0.66, 0.26), k),
        shoulder: pair(0.19, 1.36, 0.00, 0.19, 0.62, 0.24),
        elbow: pair(0.24, 1.08, -0.02, 0.25, 0.34, 0.36),
        hand: pair(0.23, 0.80, 0.06, 0.18, 0.05, 0.52),
        head: mixv(v(0., 1.58, 0.02), v(0., 0.66, 0.50), k),
    }
}

fn wrap_deg(a: f32) -> f32 {
    let mut r = a % 360.;
    if r > 180. {
        r -= 360.;
    } else if r < -180. {
        r += 360.;
    }
    r
}

pub fn read(n: &N, ms: &mut Mats, point: &dyn Fn(&N) -> V) -> Arc<dyn Extra> {
    n.only(&["kind", "t0", "rows", "turn_heads", "kneel", "back_off", "seed", "cloth", "legs", "skin", "hair"]);
    let t0 = within(n, "t0", 0., -10., 30.);
    let seed = within(n, "seed", 505., -1e6, 1e6) as i32;

    let cloth0 = if n.has("cloth") { ms.read(&n.get("cloth"), "cloth") } else { ms.quick("cloth", "#2b2e35") };
    let base_def = ms.d[cloth0 as usize].clone();
    let mut c1 = base_def.clone();
    c1.a = base_def.a * 0.78;
    let mut c2 = base_def.clone();
    c2.a = base_def.a * 1.22;
    let cloth = [cloth0, ms.add(c1), ms.add(c2)];
    let legs = if n.has("legs") { ms.read(&n.get("legs"), "cloth") } else { ms.quick("cloth", "#15161a") };
    let skin = if n.has("skin") { ms.read(&n.get("skin"), "plain") } else { ms.quick("plain", "#59606a") };
    let hair = if n.has("hair") { ms.read(&n.get("hair"), "plain") } else { ms.quick("plain", "#0c0d10") };

    let mut soldiers = Vec::new();
    let mut idx = 0i32;
    if n.has("rows") {
        for r in n.get("rows").items() {
            r.only(&["x", "z0", "dz", "n", "face"]);
            let xs = if r.has("x") { r.get("x").nums() } else { vec![-4.2, -3.1, -2.0, 2.0, 3.1, 4.2] };
            let z0 = r.f("z0", -19.);
            let dz = r.f("dz", -1.45);
            let n_rows = within(&r, "n", 12., 1., 60.) as i32;
            let face = r.f("face", 0.);
            for row_i in 0..n_rows {
                let z = z0 + row_i as f32 * dz;
                for x in &xs {
                    let h = |k: i32| hash(idx, k, seed);
                    let px = *x + (h(1) - 0.5) * 0.20;
                    let pz = z + (h(2) - 0.5) * 0.20;
                    let face_deg = face + (h(3) - 0.5) * 14.;
                    let scale = 0.93 + 0.14 * h(4);
                    let cloth_idx = (idx as usize + (h(5) * 3.) as usize) % 3;
                    soldiers.push(Soldier { pos: v(px, 0., pz), face_deg, scale, cloth_idx, seed_i: idx });
                    idx += 1;
                    if soldiers.len() > 220 {
                        r.bad("army: at most 220 persons allowed");
                    }
                }
            }
        }
    }

    let turn_heads = if n.has("turn_heads") {
        let th = n.get("turn_heads");
        th.only(&["t", "to", "k"]);
        Some(TurnHeads {
            t: within(&th, "t", 0., -10., 30.),
            to: if th.has("to") { point(&th.get("to")) } else { v(0., 1.4, -5.) },
            k: within(&th, "k", 1., 0., 1.),
        })
    } else {
        None
    };

    let kneel = if n.has("kneel") {
        let kn = n.get("kneel");
        kn.only(&["from", "speed", "after"]);
        Some(Kneel {
            from: if kn.has("from") { point(&kn.get("from")) } else { v(0., 0., -5.) },
            speed: within(&kn, "speed", 12., 0.5, 60.),
            after: within(&kn, "after", 0.12, -5., 10.),
        })
    } else {
        None
    };

    let back_off = if n.has("back_off") {
        let bo = n.get("back_off");
        bo.only(&["t", "from", "dist"]);
        Some(BackOff {
            t: within(&bo, "t", 0., -10., 30.),
            from: if bo.has("from") { point(&bo.get("from")) } else { v(0., 0., -5.) },
            dist: within(&bo, "dist", 0.45, 0., 5.),
        })
    } else {
        None
    };

    Arc::new(Army { t0, soldiers, turn_heads, kneel, back_off, cloth, legs, skin, hair, seed })
}

impl Extra for Army {
    fn draw(&self, st: &mut Stage, now: &Now) {
        let u = now.t - self.t0;
        let cam_fwd = (now.tgt - now.cam).norm();

        // Nearest 40 indices within 14 m for knee dust
        let mut dust_allowed = vec![false; self.soldiers.len()];
        if self.kneel.is_some() && u >= 0. {
            let mut order: Vec<(f32, usize)> = self
                .soldiers
                .iter()
                .enumerate()
                .map(|(i, s)| ((s.pos - now.cam).len(), i))
                .filter(|&(d, _)| d < 14.0)
                .collect();
            order.sort_by(|a, b| a.0.total_cmp(&b.0));
            for &(_, i) in order.iter().take(40) {
                dust_allowed[i] = true;
            }
        }

        for (si, s) in self.soldiers.iter().enumerate() {
            let mut pos = s.pos;
            let h_fn = |k: i32| hash(s.seed_i, k, self.seed);

            if let Some(bo) = &self.back_off {
                if u >= bo.t {
                    let dt = (u - bo.t).clamp(0., 0.5);
                    let f = dt / 0.5;
                    let step = ss(0., 0.5, f) * 0.5 + ss(0.5, 1.0, f) * 0.5;
                    let away = v(pos.0 - bo.from.0, 0., pos.2 - bo.from.2).norm();
                    pos += away * (bo.dist * step);
                }
            }

            let to_s = pos - now.cam;
            if to_s.dot(cam_fwd) < -1.0 {
                continue;
            }
            let dist = to_s.len();
            let top_mat = self.cloth[s.cloth_idx];

            // Kneel state: flinch 0..0.22 s, knees land by 0.50 s, trunk/head finish by 0.62 s
            let mut flinch_z = 0f32;
            let mut k_legs = 0f32;
            let mut k_body = 0f32;
            let mut head_up = 0f32;
            let mut kneel_dt = -1f32;
            if let Some(kn) = &self.kneel {
                if u >= 0. {
                    let start = (pos - kn.from).len() / kn.speed + kn.after + h_fn(9) * 0.18;
                    kneel_dt = u - start;
                    if kneel_dt >= 0. {
                        if kneel_dt < 0.22 {
                            let f = ss(0., 0.22, kneel_dt);
                            flinch_z = -0.06 * f;
                            head_up = -12. * f;
                        } else if kneel_dt < 0.50 {
                            let f = (kneel_dt - 0.22) / 0.28;
                            let drop = f * f;
                            flinch_z = -0.06 * (1. - drop);
                            k_legs = drop;
                            k_body = drop * 0.72;
                            head_up = -12. * (1. - f);
                        } else if kneel_dt < 0.62 {
                            let bf = ss(0.50, 0.62, kneel_dt);
                            k_legs = 1.0;
                            k_body = 0.72 + 0.28 * bf;
                            flinch_z = -0.02 * (bf * std::f32::consts::PI).sin();
                        } else {
                            k_legs = 1.0;
                            k_body = 1.0;
                        }
                    }
                }
            }

            // Head turn + per-soldier variation
            let mut head_yaw = (h_fn(6) - 0.5) * 20.;
            let head_pitch = -4. + 16. * h_fn(7);
            if let Some(th) = &self.turn_heads {
                if u >= 0. {
                    let start = th.t + h_fn(11) * 0.25;
                    if u >= start {
                        let tf = ss(0., 0.35, u - start);
                        let want = (th.to.0 - pos.0).atan2(th.to.2 - pos.2).to_degrees();
                        let delta = wrap_deg(want - s.face_deg).clamp(-80., 80.);
                        head_yaw += delta * th.k * tf;
                    }
                }
            }

            let pl = pose(k_legs);
            let pb = pose(k_body);
            let fz = v(0., 0., flinch_z);
            let pelvis = pl.pelvis + fz;
            let knee = [pl.knee[0] + fz, pl.knee[1] + fz];
            let ankle = [pl.ankle[0] + fz, pl.ankle[1] + fz];
            let chest = pb.chest + fz;
            let mut shoulder = [pb.shoulder[0] + fz, pb.shoulder[1] + fz];
            if h_fn(8) < 0.2 {
                let drop_side = if h_fn(10) < 0.5 { 0 } else { 1 };
                shoulder[drop_side].1 -= 0.04;
            }
            let elbow = [pb.elbow[0] + fz, pb.elbow[1] + fz];
            let hand = [pb.hand[0] + fz, pb.hand[1] + fz];
            let head = pb.head + fz;

            let rot = turned(v(0., s.face_deg, 0.));
            let head_rot = turned(v(head_up + head_pitch + 28. * k_body, head_yaw, 0.));
            let robe_h = (0.88 - 0.16) * (1. - 0.65 * k_legs);
            let robe_pos = v(pelvis.0, pelvis.1 - robe_h * 0.5, pelvis.2);

            let mut leg_prims = Vec::new();
            let mut cloth_prims = Vec::new();
            let mut skin_prims = Vec::new();
            let mut hair_prims = Vec::new();

            if dist < 7.0 {
                // NEAR: keep cloth, face, hair and hands, anchored on pose() points
                for side in 0..2 {
                    let sx = if side == 0 { -0.07 } else { 0.07 };
                    let hip = pelvis + v(sx, 0., 0.);
                    leg_prims.push(Prim::new(S::Rod(knee[side] - hip, 0.085, 0.060), hip));
                    leg_prims.push(Prim::new(S::Rod(ankle[side] - knee[side], 0.058, 0.045), knee[side]));
                }
                let trunk_dir = chest - pelvis;
                let trunk_rot = turned(v((trunk_dir.2.atan2(trunk_dir.1.max(1e-4))).to_degrees(), 0., 0.));
                let mut t1 = Prim::new(S::Egg(v(0.155, 0.28, 0.115)), mixv(pelvis, chest, 0.55));
                t1.r = trunk_rot;
                cloth_prims.push(t1);
                let mut t2 = Prim::new(S::Egg(v(0.145, 0.16, 0.110)), pelvis);
                t2.r = trunk_rot;
                cloth_prims.push(t2);
                cloth_prims.push(Prim::new(S::Cone(0.20, 0.15, robe_h * 0.5), robe_pos));
                cloth_prims.push(Prim::new(S::Rod(shoulder[1] - shoulder[0], 0.060, 0.060), shoulder[0]));
                for side in 0..2 {
                    cloth_prims.push(Prim::new(S::Rod(elbow[side] - shoulder[side], 0.050, 0.042), shoulder[side]));
                    cloth_prims.push(Prim::new(S::Rod(hand[side] - elbow[side], 0.040, 0.032), elbow[side]));
                    skin_prims.push(Prim::new(S::Ball(0.038), hand[side]));
                }
                skin_prims.push(Prim::new(S::Rod(head - chest, 0.045, 0.045), chest));
                let mut hp = Prim::new(S::Egg(v(0.082, 0.115, 0.098)), head);
                hp.r = head_rot;
                skin_prims.push(hp);
                let mut hr = Prim::new(S::Egg(v(0.090, 0.074, 0.104)), head + out_of(&head_rot, v(0., 0.058, -0.015)));
                hr.r = head_rot;
                hair_prims.push(hr);
            } else if dist < 16.0 {
                // MID: articulated legs, trunk, shoulders, upper+lower arms, robe, neck, head, hair
                for side in 0..2 {
                    let sx = if side == 0 { -0.07 } else { 0.07 };
                    let hip = pelvis + v(sx, 0., 0.);
                    leg_prims.push(Prim::new(S::Rod(knee[side] - hip, 0.085, 0.060), hip));
                    leg_prims.push(Prim::new(S::Rod(ankle[side] - knee[side], 0.058, 0.045), knee[side]));
                }
                cloth_prims.push(Prim::new(S::Rod(chest - pelvis, 0.135, 0.155), pelvis));
                cloth_prims.push(Prim::new(S::Cone(0.20, 0.15, robe_h * 0.5), robe_pos));
                cloth_prims.push(Prim::new(S::Rod(shoulder[1] - shoulder[0], 0.060, 0.060), shoulder[0]));
                for side in 0..2 {
                    cloth_prims.push(Prim::new(S::Rod(elbow[side] - shoulder[side], 0.050, 0.042), shoulder[side]));
                    cloth_prims.push(Prim::new(S::Rod(hand[side] - elbow[side], 0.040, 0.032), elbow[side]));
                }
                skin_prims.push(Prim::new(S::Rod(head - chest, 0.045, 0.045), chest));
                let mut hp = Prim::new(S::Egg(v(0.082, 0.115, 0.098)), head);
                hp.r = head_rot;
                skin_prims.push(hp);
                let mut hr = Prim::new(S::Egg(v(0.090, 0.074, 0.104)), head + out_of(&head_rot, v(0., 0.058, -0.015)));
                hr.r = head_rot;
                hair_prims.push(hr);
            } else {
                // FAR: two legs (thigh+shin once k > 0.1), trunk, robe, shoulder bar, arm rods, head, hair
                for side in 0..2 {
                    let sx = if side == 0 { -0.07 } else { 0.07 };
                    let hip = pelvis + v(sx, 0., 0.);
                    if k_legs > 0.1 {
                        leg_prims.push(Prim::new(S::Rod(knee[side] - hip, 0.075, 0.055), hip));
                        leg_prims.push(Prim::new(S::Rod(ankle[side] - knee[side], 0.055, 0.045), knee[side]));
                    } else {
                        leg_prims.push(Prim::new(S::Rod(ankle[side] - hip, 0.075, 0.045), hip));
                    }
                }
                cloth_prims.push(Prim::new(S::Rod(chest - pelvis, 0.125, 0.145), pelvis));
                cloth_prims.push(Prim::new(S::Cone(0.20, 0.15, robe_h * 0.5), robe_pos));
                cloth_prims.push(Prim::new(S::Rod(shoulder[1] - shoulder[0], 0.060, 0.060), shoulder[0]));
                for side in 0..2 {
                    cloth_prims.push(Prim::new(S::Rod(hand[side] - shoulder[side], 0.048, 0.034), shoulder[side]));
                }
                let mut hp = Prim::new(S::Egg(v(0.082, 0.115, 0.098)), head);
                hp.r = head_rot;
                skin_prims.push(hp);
                let mut hr = Prim::new(S::Egg(v(0.090, 0.074, 0.104)), head + out_of(&head_rot, v(0., 0.058, -0.015)));
                hr.r = head_rot;
                hair_prims.push(hr);
            }

            for (prims, m) in [(leg_prims, self.legs), (cloth_prims, top_mat), (skin_prims, self.skin), (hair_prims, self.hair)] {
                if !prims.is_empty() {
                    let mut sol = Solid::new(prims, m);
                    sol.place(s.scale, &rot, pos);
                    st.solids.push(sol);
                }
            }

            if dust_allowed[si] && kneel_dt >= 0.48 && kneel_dt <= 1.18 {
                let fade = 1. - ss(0.60, 1.18, kneel_dt);
                for sx in [-1f32, 1.] {
                    let dp = pos + out_of(&rot, v(sx * 0.10 * s.scale, 0.05, 0.18 * s.scale));
                    st.f.parts.push(Part {
                        p: dp + v(0., (kneel_dt - 0.48) * 0.14, 0.),
                        r: 0.14 + (kneel_dt - 0.48) * 0.30,
                        c: v(0.24, 0.23, 0.22) * (0.12 * fade * now.dim),
                    });
                }
            }
        }
    }
}
