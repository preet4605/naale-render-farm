//! Episode 3 procedural SDF Flooded Karnataka Village Lane.
//!
//! Coordinate system: metres, Y-up.
//! Part 2 door wall is at `x = -2.3`, porch ends at `x = -4.1`.
//! The flooded lane extends outward along `-X` with flanking Karnataka
//! Mangalore-tile row houses on `z <= -2.85` and `z >= +2.85`.
use crate::m::*;
use crate::render::Mat;
use crate::scene::{mt::*, Light, St};

const LANE_START_X: f32 = -4.5;
const HOUSE_PERIOD: f32 = 5.2;
const HOUSE_COUNT: i32 = 6; // -4.5 to -35.7
const LANTERN_XS: [f32; 6] = [-5.5, -9.1, -12.7, -16.3, -19.9, -23.5];
const LANTERN_Z: f32 = 2.92;
const LANTERN_Y: f32 = 1.72;

#[derive(Clone)]
pub struct Ep3Village {
    pub enabled: bool,
    pub water_level: f32,
    pub puddle_freeze: f32,
    pub ignite_wave: f32,
    pub snuff_wave: f32,
    pub dawn: f32,
    pub ruk_slab: bool,
}

impl Default for Ep3Village {
    fn default() -> Self {
        Self {
            enabled: false,
            water_level: -0.16,
            puddle_freeze: 0.0,
            ignite_wave: 1.0,
            snuff_wave: 0.0,
            dawn: 0.0,
            ruk_slab: false,
        }
    }
}

/// Deterministic lit factor in `0..=1` for a baraat lane lantern index `0..6`.
#[inline]
pub fn lantern_lit(st: &St, idx: i16) -> f32 {
    let i = idx.clamp(0, 5) as f32 / 5.0 * 0.85;
    let on = ss(i, i + 0.15, st.ep3_village.ignite_wave);
    let off = 1.0 - ss(i, i + 0.15, st.ep3_village.snuff_wave);
    on * off
}

/// Animated concentric raindrop ripples across the flooded street.
/// Smoothly freezes mid-ring as `puddle_freeze -> 1.0`.
#[inline]
fn water_ripple(st: &St, x: f32, z: f32) -> f32 {
    let freeze = sat(st.ep3_village.puddle_freeze);
    let hold_t = st.rain_t.min(1668.0 / 24.0);
    let rt = mix(st.rain_t, hold_t, freeze);
    let cell = 1.35;
    let cx = (x / cell).floor();
    let cz = (z / cell).floor();
    let mut sum = 0.0f32;
    for dz in -1..=1 {
        for dx in -1..=1 {
            let ix = cx as i32 + dx;
            let iz = cz as i32 + dz;
            let h1 = hash(ix, 11, iz);
            let h2 = hash(ix, 23, iz);
            let h3 = hash(ix, 37, iz);
            let ox = (ix as f32 + 0.18 + 0.64 * h1) * cell;
            let oz = (iz as f32 + 0.18 + 0.64 * h2) * cell;
            let r = ((x - ox) * (x - ox) + (z - oz) * (z - oz)).sqrt();
            let life = (rt * (0.48 + 0.25 * h3) + h1).fract();
            let wave_r = life * 0.92;
            let env = ss(0.42, 0.0, (r - wave_r).abs()) * (1.0 - life) * ss(0.0, 0.06, life);
            sum += (r * 38.0 - rt * 6.5).sin() * env;
        }
    }
    // Gentle long monsoon surface swell so reflections shimmer between drops.
    let swell = (x * 2.1 + z * 1.4 - rt * 1.2).sin() * 0.18
        + (x * 0.9 - z * 2.8 + rt * 0.9).sin() * 0.12;
    sum * 0.0020 + swell * 0.0012
}

/// Compact SDF for a single hanging Baraat lane lantern at origin `o`.
/// Returns `(distance, material)` where flame uses `LANE_FLAME`.
#[inline]
fn lane_lantern(p: V, o: V) -> (f32, u8) {
    let q = p - o;
    let bb = bx(q - v(0.0, 0.13, 0.0), v(0.11, 0.20, 0.11));
    if bb > 0.08 {
        return (bb, LMETAL);
    }
    // Bottom oil pan & top chimney hood.
    let mut d = cyl(q - v(0.0, 0.025, 0.0), 0.072, 0.024) - 0.004;
    d = smin(d, cyl(q - v(0.0, 0.062, 0.0), 0.042, 0.014) - 0.002, 0.008);
    d = d.min(cyl(q - v(0.0, 0.230, 0.0), 0.048, 0.014) - 0.004);
    d = d.min(cap(q, v(0.0, 0.242, 0.0), v(0.0, 0.285, 0.0), 0.036, 0.014));
    // Compact 4-bar lantern cage.
    let a = v(q.0.abs(), q.1, q.2.abs());
    d = d.min(cap(a, v(0.060, 0.032, 0.060), v(0.060, 0.218, 0.060), 0.0055, 0.0055));
    d = d.min(cap(a, v(0.060, 0.218, 0.060), v(0.036, 0.236, 0.036), 0.005, 0.005));
    // Hanging loop up to eave bracket.
    d = d.min(cap(q, v(0.0, 0.285, 0.0), v(0.0, 0.39, 0.0), 0.005, 0.005));
    // Inner glowing flame capsule.
    let fl = ell(q - v(0.0, 0.130, 0.0), v(0.022, 0.048, 0.022));
    if fl < d {
        (fl, LANE_FLAME)
    } else {
        (d, LMETAL)
    }
}

/// One modular Karnataka row house bay centered at `lx = 0`, facing `-az` toward the lane.
#[inline]
fn row_house(lx: f32, y: f32, az: f32, seed: f32) -> (f32, u8) {
    let mut b = (1e9f32, PLASTER);
    let mut u = |d: f32, m: u8| {
        if d < b.0 {
            b = (d, m);
        }
    };

    // Slight per-house roofline/plinth variation so bays feel handcrafted.
    let h_off = (seed - 0.5) * 0.12;
    let plinth_top = 0.30 + h_off * 0.25;
    let eave_y = 2.40 + h_off;
    let ridge_y = 4.02 + h_off;
    let wall_z = 3.72;
    let plinth_z = 2.86;
    let eave_z = 2.50;

    // 1. Raised stone plinth + front threshold step.
    let plinth = bx(v(lx, y - (plinth_top - 0.28) * 0.5 - 0.28, az - 4.55), v(2.60, (plinth_top + 0.28) * 0.5, 1.69));
    // Subtle carved edge groove at the top of the plinth.
    let plinth_lip = rbx(v(lx, y - plinth_top + 0.04, az - plinth_z - 0.04), v(2.60, 0.055, 0.07), 0.012);
    let step_front = rbx(v(lx, y - 0.04, az - plinth_z + 0.14), v(0.62, 0.14, 0.18), 0.014);
    u(plinth.min(plinth_lip).min(step_front), STONE);

    // 2. Weathered plaster main wall with slight party-wall pilaster dividers.
    let mut wall = bx(v(lx, y - 1.72, az - 4.98), v(2.60, 1.48 + h_off * 0.5, 1.26));
    // Recessed doorway opening.
    let door_h = 1.88;
    let door_cy = plinth_top + door_h * 0.5;
    let door_hole = bx(v(lx, y - door_cy, az - wall_z), v(0.50, door_h * 0.5, 0.22));
    wall = smax(wall, -door_hole, 0.015);
    // Two shuttered window recesses flanking the door.
    let win_x = lx.abs() - 1.42;
    let win_cy = plinth_top + 1.18;
    let win_hole = bx(v(win_x, y - win_cy, az - wall_z), v(0.36, 0.38, 0.18));
    wall = smax(wall, -win_hole, 0.012);
    // Party-wall vertical pilasters.
    let pilaster = bx(v(lx.abs() - 2.52, y - 1.65, az - wall_z + 0.03), v(0.11, 1.40, 0.06));
    u(wall.min(pilaster), PLASTER);

    // 3. Recessed dark teak door & frame.
    let door_panel = bx(v(lx, y - door_cy, az - (wall_z + 0.10)), v(0.48, door_h * 0.5 - 0.02, 0.035));
    let door_frame = bx(v(lx.abs() - 0.50, y - door_cy, az - (wall_z + 0.02)), v(0.055, door_h * 0.5 + 0.03, 0.08))
        .min(bx(v(lx, y - (plinth_top + door_h + 0.03), az - (wall_z + 0.02)), v(0.56, 0.055, 0.08)));
    u(door_panel, DOOR);
    u(door_frame, WOOD_PILLAR);

    // 4. Shuttered windows with timber sill & lintel.
    let shutter = bx(v(win_x, y - win_cy, az - (wall_z + 0.08)), v(0.34, 0.36, 0.03));
    let win_sill = rbx(v(win_x, y - (win_cy - 0.40), az - (wall_z - 0.04)), v(0.42, 0.035, 0.09), 0.008);
    let win_lintel = rbx(v(win_x, y - (win_cy + 0.41), az - (wall_z - 0.04)), v(0.44, 0.042, 0.09), 0.008);
    u(shutter, DOOR);
    u(win_sill.min(win_lintel), WOOD_PILLAR);

    // 5. Dark teak verandah pillars every 2.6 m on carved stone bases.
    let px = lx.abs() - 1.30;
    let pz = az - 3.00;
    let base_top = plinth_top + 0.24;
    let p_base = rbx(v(px, y - (plinth_top + 0.12), pz), v(0.145, 0.125, 0.145), 0.014);
    u(p_base, STONE);

    // Slight classic entasis taper via capsule + square capital.
    let shaft = cap(v(px, y, pz), v(0.0, base_top, 0.0), v(0.0, eave_y - 0.14, 0.0), 0.082, 0.068);
    let capital = rbx(v(px, y - (eave_y - 0.09), pz), v(0.125, 0.065, 0.125), 0.012);
    // Horizontal verandah eave beam running across the bay.
    let beam = rbx(v(lx, y - (eave_y - 0.04), pz), v(2.60, 0.085, 0.095), 0.012);
    u(shaft.min(capital).min(beam), WOOD_PILLAR);

    // 6. Sloped terracotta Mangalore-tile roof with ribbed corrugation.
    // Roof slope from (az = eave_z, y = eave_y) up to (az = 5.55, y = ridge_y).
    let dz = 5.55 - eave_z;
    let dy = ridge_y - eave_y;
    let slen = (dz * dz + dy * dy).sqrt();
    let tz = dz / slen;
    let ty = dy / slen;
    // Roof local coordinates: u along slope, w perpendicular (upward normal).
    let rz = az - eave_z;
    let ry = y - eave_y;
    let ru = rz * tz + ry * ty;
    let rw = -rz * ty + ry * tz;
    let mut roof = bx(v(lx, rw - 0.075, ru - slen * 0.5), v(2.62, 0.080, slen * 0.52));
    if roof < 0.25 {
        // Corrugated Mangalore tile ridges along X and subtle horizontal tile lap rows.
        let rib = (lx * 26.0).sin() * 0.018;
        let lap = (ru * 19.477874).sin() * 0.0055;
        roof = (roof - rib - lap) * 0.72;
    }
    // Terracotta ridge cap along the top edge.
    let ridge_cap = cap(v(lx, y - ridge_y - 0.08, az - 5.55), v(-2.60, 0.0, 0.0), v(2.60, 0.0, 0.0), 0.11, 0.11);
    u(roof.min(ridge_cap), TILE_ROOF);

    b
}

pub fn map_village(st: &St, p: V) -> (f32, u8, i16) {
    if !st.ep3_village.enabled {
        return (1e9, 0, -1);
    }

    let mut b = (1e9f32, 0u8, -1i16);
    let az = p.2.abs();

    // 1. Flooded street water plane (x < -4.1, |z| < 3.4) with animated/freezable ripples.
    if p.0 < -3.6 && az < 4.2 {
        let edge_x = -4.1 - p.0;
        let edge_z = 3.4 - az;
        let plane = (p.1 - st.ep3_village.water_level)
            - if (p.1 - st.ep3_village.water_level).abs() < 0.25 && edge_x > -0.2 && edge_z > -0.2 {
                water_ripple(st, p.0, p.2)
            } else {
                0.0
            };
        let d_water = plane.max(-edge_x).max(-edge_z) * 0.85;
        if d_water < b.0 {
            b = (d_water, FLOOD_WATER, -10);
        }
    }

    // 1b. Optional dry raised stone threshold slab across the lane center (top at y=-0.12).
    if st.ep3_village.ruk_slab && p.0 < -8.2 && p.0 > -11.1 && az < 1.8 && p.1 < 0.25 {
        let d_slab = rbx(p - v(-9.68, -0.16, 0.0), v(0.95, 0.04, 1.32), 0.02);
        if d_slab < b.0 {
            b = (d_slab, STONE, -12);
        }
    }

    // 2. Flanking Karnataka village row houses (repeating every 5.2 m from x=-4.5 to -36.0).
    if p.0 < -3.8 && p.0 > -36.8 && p.1 > -0.6 && p.1 < 4.9 {
        let side_dist = 2.42 - az;
        if side_dist > 0.15 {
            // Fast conservative bound for rays travelling down the open flooded lane.
            if side_dist < b.0 {
                b = (side_dist, PLASTER, -11);
            }
        } else if az < 6.4 {
            let rel_x = LANE_START_X - p.0;
            let cell = (rel_x / HOUSE_PERIOD).floor().clamp(0.0, (HOUSE_COUNT - 1) as f32);
            let center_x = LANE_START_X - (cell + 0.5) * HOUSE_PERIOD;
            let lx = p.0 - center_x;
            let side_id = if p.2 < 0.0 { 1 } else { 2 };
            let seed = hash(cell as i32, side_id, 53);
            let (hd, hm) = row_house(lx, p.1, az, seed);
            if hd < b.0 {
                b = (hd, hm, -11);
            }
        }
    }

    // 3. Instanced Baraat Lane Lanterns on both sides every 3.6 m.
    if p.0 < -4.4 && p.0 > -24.8 && p.1 > 1.2 && p.1 < 2.6 && az > 2.35 && az < 3.45 {
        for (i, &lx) in LANTERN_XS.iter().enumerate() {
            if (p.0 - lx).abs() > 0.35 {
                continue;
            }
            let z = if p.2 < 0.0 { -LANTERN_Z } else { LANTERN_Z };
            let (ld, lm) = lane_lantern(p, v(lx, LANTERN_Y, z));
            if ld < b.0 {
                b = (ld, lm, i as i16);
            }
        }
    }

    b
}

pub fn material_village(st: &St, p: V, n: V, m: u8, g: i16) -> Mat {
    let z = v(0.0, 0.0, 0.0);
    let dawn = sat(st.ep3_village.dawn);
    match m {
        TILE_ROOF => {
            let f = fbm(p * 2.6, 4);
            let damp = ss(0.32, 0.72, fbm(p * 5.2 + v(4.0, 1.0, 7.0), 3));
            let rib = 0.88 + 0.14 * (p.0 * 26.0).sin();
            let base = v(0.28, 0.10, 0.055) * mix(0.76, 1.18, f) * rib;
            let moss = mixv(base, v(0.085, 0.095, 0.052), damp * 0.42);
            Mat {
                a: moss,
                ro: mix(0.38, 0.24, damp),
                sp: 0.05,
                e: z,
                sss: 0.0,
                refl: 0.06 * damp,
            }
        }
        FLOOD_WATER => {
            let rip = water_ripple(st, p.0, p.2);
            let crest = ss(0.0005, 0.0020, rip.abs());
            let base = mixv(v(0.015, 0.022, 0.032), v(0.048, 0.058, 0.072), dawn);
            let hi = mixv(v(0.028, 0.038, 0.054), v(0.09, 0.11, 0.14), dawn) * (crest * 0.35);
            Mat {
                a: base,
                ro: mix(0.04, 0.09, crest * 0.3),
                sp: 0.08,
                e: hi,
                sss: 0.0,
                refl: 0.88,
            }
        }
        WOOD_PILLAR => {
            let grain = fbm(v(p.0 * 18.0, p.1 * 3.8, p.2 * 18.0), 4);
            let wet = ss(0.65, 0.15, p.1);
            let base = v(0.095, 0.048, 0.022) * mix(0.62, 1.24, grain);
            let _ = n;
            Mat {
                a: base * mix(1.0, 0.62, wet),
                ro: mix(0.45, 0.26, wet),
                sp: 0.04,
                e: z,
                sss: 0.0,
                refl: 0.04 * wet,
            }
        }
        LANE_FLAME => {
            let lit = lantern_lit(st, g);
            let flicker = 0.90 + 0.10 * (st.t * 9.5 + g as f32 * 2.1).sin();
            Mat {
                a: mixv(v(0.04, 0.025, 0.015), v(0.0, 0.0, 0.0), lit),
                ro: 0.45,
                sp: 0.02,
                e: v(9.0, 4.4, 1.1) * (lit * flicker),
                sss: 0.0,
                refl: 0.0,
            }
        }
        _ => Mat {
            a: v(0.2, 0.2, 0.2),
            ro: 0.7,
            sp: 0.04,
            e: z,
            sss: 0.0,
            refl: 0.0,
        },
    }
}

/// Adds 6 representative warm 1900 K kerosene lantern lights down the flooded lane,
/// scaled by `ignite_wave` and `snuff_wave`.
pub fn add_lane_lights(st: &mut St) {
    if st.ep3_village.snuff_wave >= 0.999 {
        return;
    }
    let warm_1900k = v(1.0, 0.48, 0.13);
    for (i, &lx) in LANTERN_XS.iter().enumerate() {
        let lit = lantern_lit(st, i as i16);
        if lit <= 0.005 {
            continue;
        }
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let p = v(lx, LANTERN_Y + 0.08, side * (LANTERN_Z - 0.55));
        let intensity = if i < 3 { 4.8 } else { 3.8 } * lit;
        st.lights.push(Light {
            p,
            c: warm_1900k * intensity,
            dir: v(0.0, -1.0, -side * 0.35).norm(),
            ci: -1.0,
            co: -2.0,
            soft: 6.0,
            fog: if i < 4 { 0.0010 } else { 0.0005 },
            skip: 0.18,
        });
    }
}

/// Proof test state looking down the flooded Karnataka village lane.
pub fn test_state() -> St {
    let mut st = St::default();
    st.cam = v(-3.6, 1.55, 0.0);
    st.tgt = v(-16.0, 1.15, 0.0);
    st.fov = 46.0;
    st.focus = 8.5;
    st.dof = 0.0;
    st.inside = false;
    st.rain = 0.38;
    st.rain_t = 0.32;
    st.t = 1.2;
    st.door = [0.0, 0.0];
    st.table = false;
    st.chair = false;
    st.mat_on = false;
    st.ep3_village = Ep3Village {
        enabled: true,
        water_level: -0.16,
        puddle_freeze: 0.0,
        ignite_wave: 1.0,
        snuff_wave: 0.0,
        dawn: 0.0,
        ruk_slab: false,
    };
    st.amb = v(0.012, 0.018, 0.030);
    st.exposure = 1.08;

    add_lane_lights(&mut st);

    // Cool monsoon moonlight fill high above the lane so roofs, pillars, doors, and ripples read clearly.
    st.lights.push(Light {
        p: v(-11.5, 9.5, 2.2),
        c: v(0.52, 0.68, 0.95) * 32.0,
        dir: v(0.0, -1.0, 0.0),
        ci: -1.0,
        co: -2.0,
        soft: 4.0,
        fog: 0.0,
        skip: 0.35,
    });

    st
}
