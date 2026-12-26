//! Runtime 3D world/object-space procedural surface modifiers.
//!
//! Pure-Rust, zero-dependency procedural noise and surface modifiers reproducing the shaders
//! from `blender-film` (`AsphaltWear`, `WetPuddles`, `FacadeGrime`, `LitWindows`),
//! `blender-car-film` (`RoadSnowBlend`), and `blender-forest` (`LookHsv`).

/// Hermite smoothstep interpolation in `[0.0, 1.0]`.
#[inline]
pub fn smoothstep(lo: f32, hi: f32, x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    if !(lo < hi) {
        return if x < lo { 0.0 } else { 1.0 };
    }
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Deterministic 3D integer hash returning a value in `[0.0, 1.0)`.
#[inline]
pub fn hash3_f32(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1);
    h ^= (y as u32).wrapping_mul(0x85EB_CA77);
    h = h.rotate_left(13).wrapping_mul(0xC2B2_AE3D);
    h ^= (z as u32).wrapping_mul(0x27D4_EB2F);
    h ^= seed.wrapping_mul(0x1656_67B1);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846C_A68B);
    h ^= h >> 16;
    ((h >> 8) as f32) * (1.0 / 16_777_216.0)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
}

fn normalize_or(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let len2 = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if len2.is_finite() && len2 > 1e-12 {
        let inv = 1.0 / len2.sqrt();
        [v[0] * inv, v[1] * inv, v[2] * inv]
    } else {
        fallback
    }
}

/// Smooth trilinear Hermite 3D value noise in `[0.0, 1.0]`.
pub fn value_noise3(p: [f32; 3], seed: u32) -> f32 {
    if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
        return 0.5;
    }
    let fx0 = p[0].floor();
    let fy0 = p[1].floor();
    let fz0 = p[2].floor();
    let ix = fx0 as i32;
    let iy = fy0 as i32;
    let iz = fz0 as i32;

    let tx = p[0] - fx0;
    let ty = p[1] - fy0;
    let tz = p[2] - fz0;

    let ux = tx * tx * (3.0 - 2.0 * tx);
    let uy = ty * ty * (3.0 - 2.0 * ty);
    let uz = tz * tz * (3.0 - 2.0 * tz);

    let c000 = hash3_f32(ix, iy, iz, seed);
    let c100 = hash3_f32(ix.wrapping_add(1), iy, iz, seed);
    let c010 = hash3_f32(ix, iy.wrapping_add(1), iz, seed);
    let c110 = hash3_f32(ix.wrapping_add(1), iy.wrapping_add(1), iz, seed);
    let c001 = hash3_f32(ix, iy, iz.wrapping_add(1), seed);
    let c101 = hash3_f32(ix.wrapping_add(1), iy, iz.wrapping_add(1), seed);
    let c011 = hash3_f32(ix, iy.wrapping_add(1), iz.wrapping_add(1), seed);
    let c111 = hash3_f32(ix.wrapping_add(1), iy.wrapping_add(1), iz.wrapping_add(1), seed);

    let x00 = lerp(c000, c100, ux);
    let x10 = lerp(c010, c110, ux);
    let x01 = lerp(c001, c101, ux);
    let x11 = lerp(c011, c111, ux);

    let y0 = lerp(x00, x10, uy);
    let y1 = lerp(x01, x11, uy);

    lerp(y0, y1, uz).clamp(0.0, 1.0)
}

/// Fractal Brownian Motion in 3D, with `octaves` clamped to `1..=8`, normalized to `[0.0, 1.0]`.
pub fn fbm3(p: [f32; 3], octaves: u32, seed: u32) -> f32 {
    if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
        return 0.5;
    }
    let oct = octaves.clamp(1, 8);
    let mut sum = 0.0_f32;
    let mut amp = 0.5_f32;
    let mut norm = 0.0_f32;
    let mut freq = 1.0_f32;

    for i in 0..oct {
        let q = [p[0] * freq, p[1] * freq, p[2] * freq];
        sum += amp * value_noise3(q, seed.wrapping_add(i.wrapping_mul(1013)));
        norm += amp;
        freq *= 2.0;
        amp *= 0.5;
    }

    if norm > 0.0 {
        (sum / norm).clamp(0.0, 1.0)
    } else {
        0.5
    }
}

/// Tile every octave's *lattice corners*, not just its sample coordinate. Wrapping only
/// the coordinate produces a jump at the tile boundary. Octave i has period base * 2^i.
fn periodic_fbm3(p: [f32; 3], octaves: u32, seed: u32, repeat: u32) -> f32 {
    if p.iter().any(|c| !c.is_finite()) { return 0.5; }
    let repeat = repeat.clamp(1, 65_535) as i32;
    let p = p.map(|c| c.rem_euclid(repeat as f32));
    let (mut sum, mut norm) = (0.0, 0.0);
    let mut amp = 1.0;
    for i in 0..octaves.clamp(1, 8) {
        let mult = 1 << i;
        let size = repeat * mult;
        let q = p.map(|v| v * mult as f32);
        let floors = q.map(|v| v.floor() as i32);
        let t = std::array::from_fn::<f32,3,_>(|axis| {
            let f = q[axis] - floors[axis] as f32;
            f * f * (3.0 - 2.0 * f)
        });
        let lo = floors.map(|v| v.rem_euclid(size));
        let hi = lo.map(|v| if v+1 == size { 0 } else { v+1 });
        let h = |x,y,z| hash3_f32(x,y,z,seed.wrapping_add(i.wrapping_mul(1013)));
        let row = |y,z| lerp(h(lo[0],y,z), h(hi[0],y,z), t[0]);
        let slice = |z| lerp(row(lo[1],z), row(hi[1],z),t[1]);
        sum += amp * lerp(slice(lo[2]), slice(hi[2]), t[2]);
        norm += amp;
        amp *= 0.5;
    }
    (sum / norm).clamp(0.0, 1.0)
}

/// 3D Voronoi F1 distance to the nearest jittered cell center (typically in `[0.0, ~1.7]`).
pub fn voronoi3_f1(p: [f32; 3], seed: u32) -> f32 {
    if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
        return 0.0;
    }
    let fx0 = p[0].floor();
    let fy0 = p[1].floor();
    let fz0 = p[2].floor();
    let ix = fx0 as i32;
    let iy = fy0 as i32;
    let iz = fz0 as i32;

    let fx = p[0] - fx0;
    let fy = p[1] - fy0;
    let fz = p[2] - fz0;

    let mut min_d2 = f32::MAX;
    for dz in -1..=1 {
        let cz = iz.wrapping_add(dz);
        for dy in -1..=1 {
            let cy = iy.wrapping_add(dy);
            for dx in -1..=1 {
                let cx = ix.wrapping_add(dx);
                let px = dx as f32 + hash3_f32(cx, cy, cz, seed);
                let py = dy as f32 + hash3_f32(cx, cy, cz, seed.wrapping_add(1));
                let pz = dz as f32 + hash3_f32(cx, cy, cz, seed.wrapping_add(2));
                let ddx = px - fx;
                let ddy = py - fy;
                let ddz = pz - fz;
                let d2 = ddx * ddx + ddy * ddy + ddz * ddz;
                if d2 < min_d2 {
                    min_d2 = d2;
                }
            }
        }
    }

    min_d2.sqrt()
}

/// Procedural world/object-space surface modifier.
#[derive(Debug, Clone, PartialEq)]
pub enum SurfaceMod {
    /// Raster-only direct leaf illumination marker. This is deliberately not
    /// evaluated as a color modifier, emission or generic skin scattering.
    BotanicalLeaf {
        strength: f32,
        tint: [f32; 3],
        vein_attenuation: f32,
    },
    /// Opt-in patchy dielectric deposits: upward accumulation, damp-height band, vertical runoff.
    Weathering {
        strength: f32,
        color: [f32; 3],
        roughness: f32,
        scale: f32,
        seed: u32,
        ground: f32,
        height: f32,
        upward: f32,
        runoff: f32,
        coverage: f32,
    },
    /// UV-free seeded 3D fractal value noise after base texture evaluation.
    /// `repeat` is a period in lattice cells (0 = non-tiling). `scale` is lattice cells/world unit.
    WorldNoise {
        scale: f32,
        seed: u32,
        octaves: u32,
        repeat: u32,
        color_amount: f32,
        roughness_amount: f32,
    },
    /// Wheel tracks, oil drip line, and Voronoi repair patches (`blender-film/05_realism.py`).
    AsphaltWear {
        track_y_inner: f32,
        track_y_outer: f32,
        oil_y: f32,
        patch_scale: f32,
    },
    /// Noise-driven wet puddles that lower roughness, flatten normals, and darken albedo (`blender-film/06_night.py`).
    WetPuddles {
        scale: f32,
        lo: f32,
        hi: f32,
        puddle_roughness: f32,
        up_axis: [f32; 3],
    },
    /// Height-based facade dirt deposition with vertical run-off streaks (`blender-film/05_realism.py`).
    FacadeGrime { z_max: f32, strength: f32 },
    /// Roughness-gated 3D grid of warm/cool lit building windows (`blender-film/06_night.py`).
    LitWindows {
        cell_scale: [f32; 3],
        rough_max: f32,
        on_threshold: f32,
        warm_rgb: [f32; 3],
        cool_rgb: [f32; 3],
        min_strength: f32,
        max_strength: f32,
    },
    /// Procedural snow coverage blend over asphalt/gravel (`blender-car-film`).
    RoadSnowBlend {
        coverage: f32,
        scale: f32,
        snow_albedo: [f32; 3],
        snow_roughness: f32,
    },
    /// Per-material HSV adjustment on `base_rgb` (`blender-forest/scripts/look.py`).
    LookHsv {
        hue_shift: f32,
        sat_scale: f32,
        val_scale: f32,
    },
    /// World-space slope and height triplanar blend (Y-up terrain/cliffs/snow caps).
    SlopeTriplanar {
        top_color: [f32; 3],
        side_color: [f32; 3],
        top_roughness: f32,
        side_roughness: f32,
        slope_start: f32,
        slope_end: f32,
        height_start: f32,
        height_end: f32,
        noise_scale: f32,
        noise_amp: f32,
    },
    /// View-dependent Fresnel atmospheric rim emission.
    AtmoRim {
        color: [f32; 3],
        strength: f32,
        power: f32,
    },
    /// Multi-scale procedural skin micro-pores, hemoglobin/melanin warmth variation,
    /// and organic micro-specular roughness breakup.
    SkinPores {
        /// Spatial frequency of primary pores in world units (typical: 80..220 for metre-scale characters).
        pore_scale: f32,
        /// Normal perturbation amplitude (typical: 0.08..0.35).
        pore_strength: f32,
        /// Low-frequency hemoglobin/melanin hue/warmth modulation (typical: 0.05..0.20).
        warmth_variation: f32,
        /// Micro-roughness reduction for natural skin oiliness breakup (typical: 0.05..0.25).
        oiliness: f32,
    },
}

/// Geometric inputs for evaluating procedural surface modifiers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceEvalIn {
    pub world_pos: [f32; 3],
    pub object_pos: [f32; 3],
    pub normal: [f32; 3],
}

/// Mutable material state modified in-place by [`apply_surface_mods`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceEvalOut {
    pub base_rgb: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
    pub normal: [f32; 3],
    pub emissive: [f32; 3],
}

#[inline]
fn band(ay: f32, center: f32, half_width: f32) -> f32 {
    if half_width <= 0.0 {
        return 0.0;
    }
    (1.0 - ((ay - center).abs() / half_width).min(1.0)).max(0.0)
}

fn rgb_to_hsv(rgb: [f32; 3]) -> [f32; 3] {
    let r = rgb[0].max(0.0);
    let g = rgb[1].max(0.0);
    let b = rgb[2].max(0.0);
    let max_c = r.max(g).max(b);
    let min_c = r.min(g).min(b);
    let delta = max_c - min_c;

    let h = if delta <= 1e-7 {
        0.0
    } else if (max_c - r).abs() <= 1e-7 {
        ((g - b) / delta).rem_euclid(6.0) / 6.0
    } else if (max_c - g).abs() <= 1e-7 {
        ((b - r) / delta + 2.0) / 6.0
    } else {
        ((r - g) / delta + 4.0) / 6.0
    };

    let s = if max_c > 1e-7 { delta / max_c } else { 0.0 };
    [h, s, max_c]
}

fn hsv_to_rgb(hsv: [f32; 3]) -> [f32; 3] {
    let h = hsv[0].rem_euclid(1.0) * 6.0;
    let s = hsv[1].clamp(0.0, 1.0);
    let v = hsv[2].max(0.0);

    let i = h.floor() as i32;
    let f = h - i as f32;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));

    match i.rem_euclid(6) {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

fn value_noise_triplanar(p: [f32; 3], scale: f32) -> f32 {
    let s = scale.max(0.0);
    let q = [p[0] * s, p[1] * s, p[2] * s];
    fbm3(q, 3, 601) * 2.0 - 1.0
}

/// Applies an ordered slice of procedural [`SurfaceMod`]s to `out` at `inp`.
pub fn apply_surface_mods(mods: &[SurfaceMod], inp: &SurfaceEvalIn, out: &mut SurfaceEvalOut) {
    apply_surface_mods_with_view(mods, inp, [0.0, 1.0, 0.0], out);
}

/// Applies an ordered slice of procedural [`SurfaceMod`]s to `out` at `inp` with camera `view_dir`.
pub fn apply_surface_mods_with_view(
    mods: &[SurfaceMod],
    inp: &SurfaceEvalIn,
    view_dir: [f32; 3],
    out: &mut SurfaceEvalOut,
) {
    for modifier in mods {
        match modifier {
            SurfaceMod::BotanicalLeaf { .. } => {},
            &SurfaceMod::Weathering {
                strength, color, roughness, scale, seed, ground, height, upward, runoff, coverage,
            } => {
                if !(strength > 0.0 && coverage > 0.0 && scale > 0.0 && scale.is_finite()) {
                    continue;
                }
                // Native world is Y-up and measured in metres, prior to camera projection.
                let h = inp.world_pos[1];
                let up = inp.normal[1].clamp(-1.0, 1.0);
                let tops = upward * smoothstep(0.35, 0.82, up);
                let damp = if height > 0.0 {
                    (1.0 - smoothstep(0.0, height, (h - ground).abs()))
                        * smoothstep(-0.25, 0.05, up)
                } else { 0.0 };
                let slope_runoff = runoff * (1.0 - smoothstep(0.2, 0.88, up.abs()));
                if !(tops.max(damp).max(slope_runoff) > 0.0) { continue; }

                let p = inp.world_pos.map(|v| v * scale);
                let pattern = if coverage >= 1.0 { 1.0 } else {
                    let fine = value_noise3(p.map(|v| v * 2.0), seed.wrapping_add(1013));
                    let broad = value_noise3(p, seed);
                    let n = (2.0 * broad + fine) / 3.0;
                    // Smooth threshold with exact endpoints: coverage zero=off, one=continuous.
                    let threshold = 1.10 - 1.20 * coverage;
                    smoothstep(threshold - 0.10, threshold + 0.10, n)
                };
                let streaked = if slope_runoff > 0.0 {
                    let stripe = value_noise3([p[0] * 3.0, p[1] * 0.16, p[2] * 3.0],
                                              seed.wrapping_add(5363));
                    // Stretch only along gravity; no noise allocation or ray/texture query.
                    slope_runoff * smoothstep(0.16, 0.80, stripe)
                } else { 0.0 };
                let exposure = tops.max(damp).max(streaked);
                let weight = (strength * exposure * pattern).clamp(0.0, 1.0);
                if weight > 0.0 {
                    out.base_rgb = if weight == 1.0 { color } else { lerp3(out.base_rgb, color, weight) };
                    out.roughness = if weight == 1.0 { roughness.clamp(0.0, 1.0) } else { lerp(out.roughness, roughness, weight).clamp(0.0, 1.0) };
                    // Material weathering covers shiny substrate with diffuse dielectric deposits.
                    out.metallic = (out.metallic * (1.0 - weight)).clamp(0.0, 1.0);
                }
            }
            &SurfaceMod::WorldNoise {
                scale, seed, octaves, repeat, color_amount, roughness_amount,
            } => {
                if !scale.is_finite() || scale <= 0.0 { continue; }
                let p = inp.world_pos.map(|x| x * scale);
                let value = if repeat == 0 { fbm3(p, octaves, seed) }
                            else { periodic_fbm3(p, octaves, seed, repeat) };
                let signed = 2.0 * value - 1.0;
                if color_amount != 0.0 {
                    let factor = 1.0 + signed * color_amount.clamp(0.0, 1.0);
                    out.base_rgb = out.base_rgb.map(|c| (c * factor).clamp(0.0, 1.0));
                }
                if roughness_amount != 0.0 {
                    out.roughness = (out.roughness + signed * roughness_amount.clamp(-1.0, 1.0))
                        .clamp(0.0, 1.0);
                }
            }
            SurfaceMod::AsphaltWear {
                track_y_inner,
                track_y_outer,
                oil_y,
                patch_scale,
            } => {
                let ay = inp.world_pos[1].abs();
                let w1 = band(ay, *track_y_inner, 0.55);
                let w2 = band(ay, *track_y_outer, 0.55);
                let wheels = w1.max(w2);

                let oil_b = band(ay, *oil_y, 0.35);
                let oil_n = fbm3(
                    [
                        inp.world_pos[0] * 0.9,
                        inp.world_pos[1] * 0.9,
                        inp.world_pos[2] * 0.9,
                    ],
                    6,
                    101,
                );
                let oil_m = oil_b * oil_n * oil_n * oil_n;

                let ps = patch_scale.max(0.0);
                let vor = voronoi3_f1(
                    [
                        inp.world_pos[0] * ps,
                        inp.world_pos[1] * ps,
                        inp.world_pos[2] * ps,
                    ],
                    103,
                );
                let patch = if vor < 0.38 { 1.0 } else { 0.0 };

                let big = fbm3(
                    [
                        inp.world_pos[0] * 0.05,
                        inp.world_pos[1] * 0.05,
                        inp.world_pos[2] * 0.05,
                    ],
                    4,
                    107,
                ) * 0.35
                    + 0.82;

                let dk = (1.0 - 0.18 * wheels)
                    * (1.0 - 0.45 * oil_m)
                    * (1.0 - 0.22 * patch)
                    * big;
                let dk = if dk.is_finite() { dk.max(0.0) } else { 1.0 };

                out.base_rgb = [
                    (out.base_rgb[0] * dk).max(0.0),
                    (out.base_rgb[1] * dk).max(0.0),
                    (out.base_rgb[2] * dk).max(0.0),
                ];
                out.roughness = (out.roughness - 0.12 * wheels).clamp(0.02, 1.0);
            }
            SurfaceMod::WetPuddles {
                scale,
                lo,
                hi,
                puddle_roughness,
                up_axis,
            } => {
                let s = scale.max(0.0);
                let n = fbm3(
                    [
                        inp.world_pos[0] * s,
                        inp.world_pos[1] * s,
                        inp.world_pos[2] * s,
                    ],
                    6,
                    201,
                );
                let puddle = smoothstep(*lo, *hi, n);
                let target_r = puddle_roughness.clamp(0.0, 1.0);
                out.roughness = lerp(out.roughness, target_r, puddle).clamp(0.0, 1.0);

                let dark = lerp(1.0, 0.55, puddle);
                out.base_rgb = [
                    (out.base_rgb[0] * dark).max(0.0),
                    (out.base_rgb[1] * dark).max(0.0),
                    (out.base_rgb[2] * dark).max(0.0),
                ];

                let up = normalize_or(*up_axis, [0.0, 0.0, 1.0]);
                let blended_n = lerp3(out.normal, up, puddle);
                out.normal = normalize_or(blended_n, up);
            }
            SurfaceMod::FacadeGrime { z_max, strength } => {
                let foot = 1.0 - smoothstep(0.0, z_max.max(1e-4), inp.object_pos[2]);
                let sn = fbm3(
                    [
                        inp.object_pos[0] * 1.6,
                        inp.object_pos[1] * 1.6,
                        inp.object_pos[2] * 0.06,
                    ],
                    3,
                    301,
                );
                let streak = smoothstep(0.45, 0.75, sn);
                let grime = (foot * (0.7 + 0.3 * streak) * strength.max(0.0)).clamp(0.0, 1.0);
                let dark = 1.0 - 0.28 * grime;
                out.base_rgb = [
                    (out.base_rgb[0] * dark).max(0.0),
                    (out.base_rgb[1] * dark).max(0.0),
                    (out.base_rgb[2] * dark).max(0.0),
                ];
                out.roughness = (out.roughness + 0.12 * grime).clamp(0.0, 1.0);
            }
            SurfaceMod::LitWindows {
                cell_scale,
                rough_max,
                on_threshold,
                warm_rgb,
                cool_rgb,
                min_strength,
                max_strength,
            } => {
                if out.roughness < *rough_max
                    && inp.world_pos[0].is_finite()
                    && inp.world_pos[1].is_finite()
                    && inp.world_pos[2].is_finite()
                {
                    let cx = (inp.world_pos[0] * cell_scale[0]).floor() as i32;
                    let cy = (inp.world_pos[1] * cell_scale[1]).floor() as i32;
                    let cz = (inp.world_pos[2] * cell_scale[2]).floor() as i32;
                    let h = hash3_f32(cx, cy, cz, 401);
                    if h > *on_threshold {
                        let h_tint = hash3_f32(cx, cy, cz, 402);
                        let h_str = hash3_f32(cx, cy, cz, 403);
                        let col = if h_tint > 0.78 { *cool_rgb } else { *warm_rgb };
                        let s = lerp(*min_strength, *max_strength, h_str).max(0.0);
                        out.emissive = [
                            (out.emissive[0] + col[0].max(0.0) * s).max(0.0),
                            (out.emissive[1] + col[1].max(0.0) * s).max(0.0),
                            (out.emissive[2] + col[2].max(0.0) * s).max(0.0),
                        ];
                    }
                }
            }
            SurfaceMod::RoadSnowBlend {
                coverage,
                scale,
                snow_albedo,
                snow_roughness,
            } => {
                let cov = coverage.clamp(0.0, 1.0);
                let mask = if cov <= 0.0 {
                    0.0
                } else if cov >= 1.0 {
                    1.0
                } else {
                    let s = scale.max(0.0);
                    let n = fbm3(
                        [
                            inp.world_pos[0] * s,
                            inp.world_pos[1] * s,
                            inp.world_pos[2] * s,
                        ],
                        5,
                        501,
                    );
                    let thr = 1.0 - cov;
                    smoothstep((thr - 0.08).max(0.0), (thr + 0.08).min(1.0), n)
                };

                out.base_rgb = lerp3(
                    out.base_rgb,
                    [
                        snow_albedo[0].max(0.0),
                        snow_albedo[1].max(0.0),
                        snow_albedo[2].max(0.0),
                    ],
                    mask,
                );
                out.roughness = lerp(out.roughness, snow_roughness.clamp(0.0, 1.0), mask).clamp(0.0, 1.0);
            }
            SurfaceMod::LookHsv {
                hue_shift,
                sat_scale,
                val_scale,
            } => {
                let mut hsv = rgb_to_hsv(out.base_rgb);
                hsv[0] = (hsv[0] + hue_shift).rem_euclid(1.0);
                hsv[1] = (hsv[1] * sat_scale.max(0.0)).clamp(0.0, 1.0);
                hsv[2] = (hsv[2] * val_scale.max(0.0)).max(0.0);
                let rgb = hsv_to_rgb(hsv);
                out.base_rgb = [rgb[0].max(0.0), rgb[1].max(0.0), rgb[2].max(0.0)];
            }
            SurfaceMod::SlopeTriplanar {
                top_color,
                side_color,
                top_roughness,
                side_roughness,
                slope_start,
                slope_end,
                height_start,
                height_end,
                noise_scale,
                noise_amp,
            } => {
                let up_dot = inp.normal[1].clamp(0.0, 1.0);
                let h = inp.world_pos[1];
                let n = value_noise_triplanar(inp.world_pos, *noise_scale);
                let slope_w = smoothstep(*slope_start, *slope_end, up_dot + n * *noise_amp);
                let height_w = if height_end > height_start {
                    smoothstep(*height_start, *height_end, h + n * *noise_amp * 2.0)
                } else {
                    1.0
                };
                let top_w = (slope_w * height_w).clamp(0.0, 1.0);
                let rgb = lerp3(*side_color, *top_color, top_w);
                out.base_rgb = [rgb[0].max(0.0), rgb[1].max(0.0), rgb[2].max(0.0)];
                out.roughness = lerp(*side_roughness, *top_roughness, top_w).clamp(0.0, 1.0);
            }
            SurfaceMod::AtmoRim {
                color,
                strength,
                power,
            } => {
                let ndv = (inp.normal[0] * view_dir[0]
                    + inp.normal[1] * view_dir[1]
                    + inp.normal[2] * view_dir[2])
                    .abs()
                    .clamp(0.0, 1.0);
                let rim = (1.0 - ndv).powf(power.clamp(0.25, 16.0)) * strength.max(0.0);
                out.emissive = [
                    (out.emissive[0] + color[0].max(0.0) * rim).max(0.0),
                    (out.emissive[1] + color[1].max(0.0) * rim).max(0.0),
                    (out.emissive[2] + color[2].max(0.0) * rim).max(0.0),
                ];
            }
            SurfaceMod::SkinPores {
                pore_scale,
                pore_strength,
                warmth_variation,
                oiliness,
            } => {
                let scale = pore_scale.max(1.0);
                let eps = 0.08 / scale;
                let pore_h = |p: [f32; 3]| -> f32 {
                    0.65 * value_noise_triplanar(p, scale)
                        + 0.35 * value_noise_triplanar(p, scale * 2.17)
                };
                let p = inp.world_pos;
                let h0 = pore_h(p);
                let inv_d = 1.0 / 0.08;
                let gx = (pore_h([p[0] + eps, p[1], p[2]]) - h0) * inv_d;
                let gy = (pore_h([p[0], p[1] + eps, p[2]]) - h0) * inv_d;
                let gz = (pore_h([p[0], p[1], p[2] + eps]) - h0) * inv_d;

                let n = normalize_or(out.normal, [0.0, 1.0, 0.0]);
                let g_dot_n = gx * n[0] + gy * n[1] + gz * n[2];
                let g_tan = [
                    gx - n[0] * g_dot_n,
                    gy - n[1] * g_dot_n,
                    gz - n[2] * g_dot_n,
                ];
                let amp = pore_strength.clamp(0.0, 1.0) * 0.08;
                let perturbed = [
                    n[0] - g_tan[0] * amp,
                    n[1] - g_tan[1] * amp,
                    n[2] - g_tan[2] * amp,
                ];
                out.normal = normalize_or(perturbed, n);

                let low = value_noise_triplanar(p, (scale * 0.08).max(1.0));
                let w = warmth_variation.clamp(0.0, 1.0);
                out.base_rgb = [
                    (out.base_rgb[0] * (1.0 + 0.35 * w * low)).clamp(0.0, 1.0),
                    (out.base_rgb[1] * (1.0 - 0.12 * w * low)).clamp(0.0, 1.0),
                    (out.base_rgb[2] * (1.0 - 0.25 * w * low)).clamp(0.0, 1.0),
                ];

                let oil = oiliness.clamp(0.0, 0.5);
                out.roughness = (out.roughness - oil * (0.5 + 0.5 * h0)).clamp(0.08, 1.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wet_puddles_drops_roughness_and_flattens_normal() {
        let mut found_puddle = false;
        let mods = [SurfaceMod::WetPuddles {
            scale: 0.35,
            lo: 0.40,
            hi: 0.60,
            puddle_roughness: 0.02,
            up_axis: [0.0, 0.0, 1.0],
        }];

        for i in 0..64 {
            let p = [i as f32 * 1.7, (i as f32) * 0.9 - 12.0, 0.0];
            let n = fbm3([p[0] * 0.35, p[1] * 0.35, p[2] * 0.35], 6, 201);
            if n > 0.60 {
                found_puddle = true;
                let inp = SurfaceEvalIn {
                    world_pos: p,
                    object_pos: p,
                    normal: [0.6, 0.0, 0.8],
                };
                let mut out = SurfaceEvalOut {
                    base_rgb: [0.4, 0.4, 0.4],
                    roughness: 0.75,
                    metallic: 0.0,
                    normal: inp.normal,
                    emissive: [0.0, 0.0, 0.0],
                };
                apply_surface_mods(&mods, &inp, &mut out);
                assert!(out.roughness < 0.05, "roughness should drop to ~0.02, got {}", out.roughness);
                assert!(out.normal[2] > 0.99, "normal should flatten toward +Z, got {:?}", out.normal);
                assert!(out.base_rgb[0] < 0.25, "wet albedo should darken by 0.55, got {:?}", out.base_rgb);
                break;
            }
        }
        assert!(found_puddle, "expected at least one sample point inside a puddle");
    }

    #[test]
    fn lit_windows_only_fires_below_rough_max_and_is_deterministic() {
        let mods = [SurfaceMod::LitWindows {
            cell_scale: [0.55, 0.55, 0.32],
            rough_max: 0.3,
            on_threshold: 0.72,
            warm_rgb: [1.0, 0.7, 0.35],
            cool_rgb: [0.75, 0.88, 1.0],
            min_strength: 0.25,
            max_strength: 2.6,
        }];

        let mut hit_pos = None;
        for i in 0..128 {
            let p = [i as f32 * 2.1, (i % 7) as f32 * 2.3, (i / 7) as f32 * 3.5];
            let inp = SurfaceEvalIn {
                world_pos: p,
                object_pos: p,
                normal: [1.0, 0.0, 0.0],
            };
            let mut out = SurfaceEvalOut {
                base_rgb: [0.2, 0.2, 0.2],
                roughness: 0.1,
                metallic: 0.0,
                normal: inp.normal,
                emissive: [0.0, 0.0, 0.0],
            };
            apply_surface_mods(&mods, &inp, &mut out);
            if out.emissive[0] > 0.0 || out.emissive[1] > 0.0 || out.emissive[2] > 0.0 {
                hit_pos = Some((p, out.emissive));
                break;
            }
        }

        let (p, expected_emissive) = hit_pos.expect("expected at least one lit window cell");
        let inp = SurfaceEvalIn {
            world_pos: p,
            object_pos: p,
            normal: [1.0, 0.0, 0.0],
        };

        // Determinism check
        let mut out_again = SurfaceEvalOut {
            base_rgb: [0.2, 0.2, 0.2],
            roughness: 0.1,
            metallic: 0.0,
            normal: inp.normal,
            emissive: [0.0, 0.0, 0.0],
        };
        apply_surface_mods(&mods, &inp, &mut out_again);
        assert_eq!(out_again.emissive, expected_emissive);

        // Rough wall (> rough_max) must not emit
        let mut out_rough = SurfaceEvalOut {
            base_rgb: [0.2, 0.2, 0.2],
            roughness: 0.85,
            metallic: 0.0,
            normal: inp.normal,
            emissive: [0.0, 0.0, 0.0],
        };
        apply_surface_mods(&mods, &inp, &mut out_rough);
        assert_eq!(out_rough.emissive, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn facade_grime_darkens_base_more_than_upper_wall() {
        let mods = [SurfaceMod::FacadeGrime {
            z_max: 3.2,
            strength: 1.0,
        }];

        let base_in = SurfaceEvalIn {
            world_pos: [4.0, 5.0, 0.1],
            object_pos: [4.0, 5.0, 0.1],
            normal: [0.0, 1.0, 0.0],
        };
        let upper_in = SurfaceEvalIn {
            world_pos: [4.0, 5.0, 6.0],
            object_pos: [4.0, 5.0, 6.0],
            normal: [0.0, 1.0, 0.0],
        };

        let mut base_out = SurfaceEvalOut {
            base_rgb: [0.8, 0.8, 0.8],
            roughness: 0.5,
            metallic: 0.0,
            normal: base_in.normal,
            emissive: [0.0, 0.0, 0.0],
        };
        let mut upper_out = base_out;

        apply_surface_mods(&mods, &base_in, &mut base_out);
        apply_surface_mods(&mods, &upper_in, &mut upper_out);

        assert!(
            base_out.base_rgb[0] < upper_out.base_rgb[0],
            "base wall {:?} should be darker than upper wall {:?}",
            base_out.base_rgb,
            upper_out.base_rgb
        );
        assert!(base_out.roughness > upper_out.roughness);
    }

    #[test]
    fn asphalt_wear_and_road_snow_and_look_hsv_are_finite() {
        let mods = [
            SurfaceMod::AsphaltWear {
                track_y_inner: 1.1,
                track_y_outer: 2.7,
                oil_y: 1.9,
                patch_scale: 0.09,
            },
            SurfaceMod::RoadSnowBlend {
                coverage: 0.55,
                scale: 0.25,
                snow_albedo: [0.78, 0.82, 0.88],
                snow_roughness: 0.85,
            },
            SurfaceMod::LookHsv {
                hue_shift: -0.15,
                sat_scale: 1.2,
                val_scale: 0.9,
            },
        ];

        for i in 0..32 {
            let p = [i as f32 * 0.8, (i as f32 - 16.0) * 0.25, 0.0];
            let inp = SurfaceEvalIn {
                world_pos: p,
                object_pos: p,
                normal: [0.0, 0.0, 1.0],
            };
            let mut out = SurfaceEvalOut {
                base_rgb: [0.25, 0.24, 0.23],
                roughness: 0.65,
                metallic: 0.0,
                normal: inp.normal,
                emissive: [0.0, 0.0, 0.0],
            };
            apply_surface_mods(&mods, &inp, &mut out);
            for c in out.base_rgb {
                assert!(c.is_finite() && c >= 0.0);
            }
            for c in out.normal {
                assert!(c.is_finite());
            }
            for c in out.emissive {
                assert!(c.is_finite() && c >= 0.0);
            }
            assert!(out.roughness.is_finite() && (0.0..=1.0).contains(&out.roughness));
            assert!(out.metallic.is_finite() && (0.0..=1.0).contains(&out.metallic));
        }
    }

    #[test]
    fn slope_triplanar_blends_top_vs_cliff() {
        let mods = [SurfaceMod::SlopeTriplanar {
            top_color: [0.9, 0.92, 0.95],
            side_color: [0.25, 0.2, 0.18],
            top_roughness: 0.85,
            side_roughness: 0.45,
            slope_start: 0.4,
            slope_end: 0.8,
            height_start: 0.0,
            height_end: 0.0,
            noise_scale: 0.5,
            noise_amp: 0.0,
        }];

        let top_in = SurfaceEvalIn {
            world_pos: [1.0, 2.0, 3.0],
            object_pos: [1.0, 2.0, 3.0],
            normal: [0.0, 1.0, 0.0],
        };
        let cliff_in = SurfaceEvalIn {
            world_pos: [1.0, 2.0, 3.0],
            object_pos: [1.0, 2.0, 3.0],
            normal: [1.0, 0.0, 0.0],
        };
        let mut top_out = SurfaceEvalOut {
            base_rgb: [0.0; 3],
            roughness: 0.5,
            metallic: 0.0,
            normal: top_in.normal,
            emissive: [0.0; 3],
        };
        let mut cliff_out = SurfaceEvalOut {
            normal: cliff_in.normal,
            ..top_out
        };

        apply_surface_mods(&mods, &top_in, &mut top_out);
        apply_surface_mods(&mods, &cliff_in, &mut cliff_out);

        assert!((top_out.base_rgb[0] - 0.9).abs() < 1e-5);
        assert!((cliff_out.base_rgb[0] - 0.25).abs() < 1e-5);
        assert!((top_out.roughness - 0.85).abs() < 1e-5);
        assert!((cliff_out.roughness - 0.45).abs() < 1e-5);
    }

    #[test]
    fn atmo_rim_peaks_at_grazing_angle() {
        let mods = [SurfaceMod::AtmoRim {
            color: [0.2, 0.5, 1.0],
            strength: 2.0,
            power: 3.0,
        }];
        let inp = SurfaceEvalIn {
            world_pos: [0.0, 0.0, 0.0],
            object_pos: [0.0, 0.0, 0.0],
            normal: [0.0, 1.0, 0.0],
        };
        let mut facing_out = SurfaceEvalOut {
            base_rgb: [0.1; 3],
            roughness: 0.5,
            metallic: 0.0,
            normal: inp.normal,
            emissive: [0.0; 3],
        };
        let mut grazing_out = facing_out;

        apply_surface_mods_with_view(&mods, &inp, [0.0, 1.0, 0.0], &mut facing_out);
        apply_surface_mods_with_view(&mods, &inp, [1.0, 0.0, 0.0], &mut grazing_out);

        assert!(facing_out.emissive[2] < 1e-5);
        assert!((grazing_out.emissive[2] - 2.0).abs() < 1e-5);
        assert!(grazing_out.emissive[2] > facing_out.emissive[2]);
    }

    #[test]
    fn skin_pores_perturbs_normal_and_roughness() {
        let mods = [SurfaceMod::SkinPores {
            pore_scale: 120.0,
            pore_strength: 0.25,
            warmth_variation: 0.15,
            oiliness: 0.2,
        }];
        let base_roughness = 0.55;
        let base_normal = [0.0, 1.0, 0.0];
        let mut saw_normal_change = false;
        let mut saw_roughness_shift = false;

        for i in 0..32 {
            let p = [i as f32 * 0.0031, 0.17, i as f32 * 0.0023 - 0.04];
            let inp = SurfaceEvalIn {
                world_pos: p,
                object_pos: p,
                normal: base_normal,
            };
            let mut out = SurfaceEvalOut {
                base_rgb: [0.72, 0.52, 0.42],
                roughness: base_roughness,
                metallic: 0.0,
                normal: base_normal,
                emissive: [0.0; 3],
            };
            apply_surface_mods(&mods, &inp, &mut out);

            let len = (out.normal[0] * out.normal[0]
                + out.normal[1] * out.normal[1]
                + out.normal[2] * out.normal[2])
                .sqrt();
            assert!((len - 1.0).abs() < 1e-4, "normal must remain unit length, got {}", len);
            let dn = (out.normal[0] - base_normal[0]).abs()
                + (out.normal[1] - base_normal[1]).abs()
                + (out.normal[2] - base_normal[2]).abs();
            if dn > 1e-5 {
                saw_normal_change = true;
            }
            let dn_euclid = ((out.normal[0] - base_normal[0]).powi(2)
                + (out.normal[1] - base_normal[1]).powi(2)
                + (out.normal[2] - base_normal[2]).powi(2))
            .sqrt();
            assert!(
                dn_euclid < 0.25,
                "normal perturbation must stay subtle, got {}",
                dn_euclid
            );
            assert!(
                (0.08..=1.0).contains(&out.roughness),
                "roughness must stay in [0.08, 1.0], got {}",
                out.roughness
            );
            if (out.roughness - base_roughness).abs() > 1e-5 {
                saw_roughness_shift = true;
            }
            for c in out.base_rgb {
                assert!(c.is_finite() && (0.0..=1.0).contains(&c));
            }
        }

        assert!(saw_normal_change, "expected SkinPores to perturb normal");
        assert!(saw_roughness_shift, "expected SkinPores to shift roughness");
    }
}

#[cfg(test)]
mod native_world_noise_tests {
    use super::*;

    fn sample(p: [f32;3], obj: [f32;3], view: [f32;3], seed: u32, octaves: u32, repeat: u32,
              color_amount: f32, roughness_amount: f32) -> SurfaceEvalOut {
        let normal = [0.0,1.0,0.0];
        let inp = SurfaceEvalIn { world_pos:p, object_pos:obj, normal };
        let mut out = SurfaceEvalOut { base_rgb:[0.36,0.55,0.18], roughness:0.5,
            metallic:0.65, normal, emissive:[0.2,0.0,0.0] };
        apply_surface_mods_with_view(&[SurfaceMod::WorldNoise {
            scale:2.0, seed, octaves, repeat, color_amount, roughness_amount,
        }], &inp,view,&mut out);
        out
    }

    #[test]
    fn world_noise_replays_at_same_world_point_independent_of_camera_or_object_origin() {
        let p = [0.1875,-0.75,0.625];
        let run = |p, s, o| sample(p,[0.0;3],[0.0,0.0,1.0],s,o,0,0.8,0.35);
        let a = run(p,101,4);
        assert_eq!(a,sample(p,[-12.5,1.1,3.4],[1.0,0.0,0.0],101,4,0,0.8,0.35));
        assert_ne!(a.base_rgb,run(p,102,4).base_rgb);
        assert_ne!(a.roughness,run(p,101,1).roughness);
        assert_ne!(a.roughness,run([p[0]+3.5,p[1],p[2]],101,4).roughness);
        let only_color = sample(p,[0.0;3],[1.0,0.0,0.0],101,4,0,0.8,0.0);
        let only_rough = sample(p,[0.0;3],[1.0,0.0,0.0],101,4,0,0.0,-0.35);
        assert_eq!(only_color.roughness,0.5);
        assert_eq!(only_rough.base_rgb,[0.36,0.55,0.18]);
        assert!((a.roughness + only_rough.roughness - 1.0).abs() < 1e-6);
        assert_eq!(a.normal,[0.0,1.0,0.0]);
        assert_eq!(a.metallic,0.65);
        assert_eq!(a.emissive,[0.2,0.0,0.0]);
    }

    #[test]
    fn world_noise_seamless_repeat_for_all_axes_and_negative_coordinates() {
        let p = [-1.75,0.375,-0.8125];
        let run = |p| sample(p,[0.0;3],[1.0,0.0,0.0],u32::MAX,8,7,0.8,0.35);
        let a = run(p);
        for axis in 0..3 {
            // scale=2; repeat=7 lattice cells => 3.5 world units.
            let mut other = p;
            other[axis] += 3.5;
            assert_eq!(a,run(other));
            other[axis] -= 7.0;
            assert_eq!(a,run(other));
            let mut left = p;
            let mut right = p;
            left[axis] = -0.00001;
            right[axis] = 0.00001;
            assert!((run(left).roughness-run(right).roughness).abs() < 0.0002);
        }
        assert_ne!(a.base_rgb,run([p[0]+1.0,p[1],p[2]]).base_rgb);
    }
}

#[cfg(test)]
mod native_weathering_tests {
    use super::*;

    fn coat(ground: f32, height: f32, upward: f32, runoff: f32, coverage: f32, seed: u32) -> SurfaceMod {
        SurfaceMod::Weathering {
            strength: 1.0, color: [0.12,0.20,0.06], roughness: 0.9, scale: 3.0,
            ground,height,upward,runoff,coverage,seed,
        }
    }
    fn base(normal: [f32;3]) -> SurfaceEvalOut {
        SurfaceEvalOut { base_rgb:[0.72,0.43,0.2], roughness:0.21, metallic:0.83,
            normal, emissive:[0.1,0.0,0.0] }
    }
    fn sample(m: SurfaceMod, pos:[f32;3], normal:[f32;3], view:[f32;3]) -> SurfaceEvalOut {
        let mut out = base(normal);
        let inp = SurfaceEvalIn {world_pos:pos,object_pos:[6.0,-3.0,0.0],normal};
        apply_surface_mods_with_view(&[m],&inp,view,&mut out);
        out
    }

    #[test]
    fn weathering_contact_deposition_and_dielectric_coat_are_local_not_a_grade() {
        let up=[0.0,1.0,0.0]; let side=[0.0,0.0,1.0]; let under=[0.0,-1.0,0.0];
        let p=[0.25,2.0,-0.25]; let v=[0.0,0.0,1.0];
        let m=coat(0.0,0.0,1.0,0.0,1.0,17);
        let top=sample(m.clone(),p,up,v);
        assert_eq!(top.base_rgb,[0.12,0.20,0.06]); // exact blend endpoint
        assert_eq!(top.roughness,0.9);
        assert_eq!(top.metallic,0.0);
        assert_eq!(top.emissive,base(up).emissive);
        assert_eq!(top.normal,up);
        assert_eq!(sample(m.clone(),p,side,v),base(side));
        assert_eq!(sample(m.clone(),p,under,v),base(under));
        assert_eq!(sample(m,p,up,[-1.0,0.0,0.0]),top);
        let ground=coat(0.75,0.6,0.0,0.0,1.0,17);
        // Tangential wall face near datum gets dirt; high wall and underside stay clear.
        let low=sample(ground.clone(),[0.25,0.79,-0.25],side,v);
        assert!(low.roughness>0.75 && low.metallic<0.16);
        assert_eq!(sample(ground.clone(),p,side,v),base(side));
        assert_eq!(sample(ground,[0.25,0.79,-0.25],under,v),base(under));
        assert_eq!(sample(coat(0.0,0.8,1.0,1.0,0.0,7),p,up,v),base(up));
    }

    #[test]
    fn weathering_streaks_are_seeded_camera_independent_and_along_gravity() {
        let side=[0.0,0.0,1.0]; let up=[0.0,1.0,0.0]; let v=[1.0,0.0,0.0];
        let p=[0.13,1.57,0.39];
        let a=sample(coat(0.0,0.0,1.0,0.0,0.5,37),p,up,v);
        assert_eq!(a,sample(coat(0.0,0.0,1.0,0.0,0.5,37),p,up,up));
        let mut variation=0;
        let mut dx=0.0;
        let mut dy=0.0;
        let m=coat(0.0,0.0,0.0,1.0,1.0,37); // isolates gravity-aligned streaks
        for i in 0..20 {
            for j in 0..20 {
                let q=[i as f32*0.117,j as f32*0.109,0.35];
                let a=sample(m.clone(),q,side,v);
                let b=sample(coat(0.0,0.0,0.0,1.0,1.0,38),q,side,v);
                if a!=b { variation+=1; }
                let x=sample(m.clone(),[q[0]+0.05,q[1],q[2]],side,v);
                let y=sample(m.clone(),[q[0],q[1]+0.05,q[2]],side,v);
                dx+=(x.roughness-a.roughness).abs();
                dy+=(y.roughness-a.roughness).abs();
            }
        }
        assert!(variation>200);
        assert!(dx>dy*6.0 && dy>0.0,"gravity-aligned variation expected: x={dx},y={dy}");
    }
}
