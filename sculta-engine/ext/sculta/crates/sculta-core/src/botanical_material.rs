//! Native botanical color/relief maps. Opaque species blades carry real silhouettes;
//! these maps add local pigmentation and fine relief, not cutout geometry or fake light.
use crate::mesh::MaterialMod;
use crate::{Material, Texture};
use sculta_env::botanical::{Lod, PlantSpec, Species};
use std::f32::consts::TAU;

const LEAF_SAMPLER: [u16; 4] = [9729, 9987, 33071, 33071];
const STEM_SAMPLER: [u16; 4] = [9729, 9987, 10497, 10497];

struct Profile {
    name: &'static str,
    blade: [f32; 3],
    vein: [f32; 3],
    leaf_roughness: f32,
    wax: f32,
    rib_width: f32,
    lateral_contrast: f32,
    leaf_relief: f32,
    stem: [f32; 3],
    stem_roughness: f32,
    stem_grain: i32,
    stem_relief: f32,
    trans: f32,
    trans_tint: [f32; 3],
    vein_atten: f32,
}

fn profile(species: &Species) -> Profile {
    match species {
        Species::Olive => Profile {
            name: "olive",
            blade: [0.38, 0.48, 0.29],
            vein: [0.61, 0.65, 0.43],
            leaf_roughness: 0.70,
            wax: 0.025,
            rib_width: 0.036,
            lateral_contrast: 0.30,
            leaf_relief: 0.0032,
            stem: [0.39, 0.34, 0.28],
            stem_roughness: 0.84,
            stem_grain: 19,
            stem_relief: 0.0025,
            trans: 0.32,
            trans_tint: [0.47, 0.87, 0.25],
            vein_atten: 0.47,
        },
        Species::Rubber => Profile {
            name: "rubber",
            blade: [0.20, 0.40, 0.25],
            vein: [0.51, 0.63, 0.34],
            leaf_roughness: 0.31,
            wax: 0.17,
            rib_width: 0.045,
            lateral_contrast: 0.58,
            leaf_relief: 0.0039,
            stem: [0.33, 0.32, 0.23],
            stem_roughness: 0.63,
            stem_grain: 12,
            stem_relief: 0.0013,
            trans: 0.23,
            trans_tint: [0.46, 0.81, 0.25],
            vein_atten: 0.64,
        },
        Species::Fern => Profile {
            name: "fern",
            blade: [0.29, 0.53, 0.22],
            vein: [0.58, 0.69, 0.30],
            leaf_roughness: 0.65,
            wax: 0.018,
            rib_width: 0.033,
            lateral_contrast: 0.42,
            leaf_relief: 0.0025,
            stem: [0.40, 0.51, 0.21],
            stem_roughness: 0.66,
            stem_grain: 10,
            stem_relief: 0.00085,
            trans: 0.48,
            trans_tint: [0.58, 0.92, 0.28],
            vein_atten: 0.38,
        },
        Species::Grass => Profile {
            name: "grass",
            blade: [0.34, 0.53, 0.23],
            vein: [0.57, 0.68, 0.33],
            leaf_roughness: 0.63,
            wax: 0.025,
            rib_width: 0.036,
            lateral_contrast: 0.23,
            leaf_relief: 0.0024,
            stem: [0.39, 0.50, 0.25],
            stem_roughness: 0.68,
            stem_grain: 11,
            stem_relief: 0.0008,
            trans: 0.42,
            trans_tint: [0.58, 0.88, 0.25],
            // Grass veins run parallel; the broadleaf optical mask must not invent lateral veins.
            vein_atten: 0.0,
        },
    }
}

fn side(lod: &Lod) -> usize {
    match lod {
        Lod::Mobile => 64,
        Lod::Balanced => 128,
        Lod::Cinematic => 256,
    }
}

fn smooth(a: f32, b: f32, value: f32) -> f32 {
    let t = ((value - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: f32, b: f32, weight: f32) -> f32 {
    a + (b - a) * weight
}

fn lattice(x: i32, y: i32, seed: u32) -> f32 {
    let mut n = (x as u32).wrapping_mul(0x9E3779B1)
        ^ (y as u32).wrapping_mul(0x85EBCA77)
        ^ seed.wrapping_mul(0xC2B2AE3D);
    n ^= n >> 16;
    n = n.wrapping_mul(0x7FEB352D);
    n ^= n >> 15;
    n = n.wrapping_mul(0x846CA68B);
    n ^= n >> 16;
    // 24 bits is enough for a reproducible [0,1) f32, no process/global RNG.
    (n >> 8) as f32 * (1.0 / 16_777_216.0)
}

fn noise(u: f32, v: f32, nx: i32, ny: i32, seed: u32, periodic: bool) -> f32 {
    let x = u * nx as f32;
    let y = v * ny as f32;
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let tx = smooth(0.0, 1.0, x - ix as f32);
    let ty = smooth(0.0, 1.0, y - iy as f32);
    let h = |i: i32, j: i32| {
        if periodic {
            lattice(i.rem_euclid(nx), j.rem_euclid(ny), seed)
        } else {
            lattice(i, j, seed)
        }
    };
    mix(
        mix(h(ix, iy), h(ix + 1, iy), tx),
        mix(h(ix, iy + 1), h(ix + 1, iy + 1), tx),
        ty,
    )
}

fn ridge(distance: f32, width: f32) -> f32 {
    1.0 - smooth(0.0, width, distance.abs())
}

/// Veins are coherent single paths, not random dashes. v=0 is petiole base, v=1 tip.
fn vein_fields(profile: &Profile, u: f32, v: f32, n: usize, seed: u32) -> (f32, f32) {
    let x = (u - 0.5).abs() * 2.0;
    // Keep the primary vein at the geometric midline, gently taper at both ends.
    let tip_fade = 1.0 - smooth(0.86, 1.0, v);
    let extent = smooth(0.0, 0.045, v) * tip_fade;
    let width = profile.rib_width * (0.75 + 0.25 * (1.0 - v));
    let rib = ridge(u - 0.5, width.max(1.0 / n as f32)) * extent;
    if profile.name == "grass" {
        // Grass has parallel primary/secondary fibers, not broadleaf herringbone.
        let wiggle = 0.012 * (noise(u, v, 3, 5, seed, false) - 0.5);
        let phase = (u + wiggle) * 9.0;
        let parallel = (phase - phase.round()).abs();
        let width = (0.013 * n as f32).max(0.5) / n as f32;
        let fibers = ridge(parallel / 9.0, width) * extent * (1.0 - smooth(0.84, 1.0, x));
        return (rib, fibers);
    }
    // Same primary centerlines as the native broadleaf optical vein field, in native
    // root-to-tip V. Species differ through pigment, widths, contrast and blade geometry.
    let phase = 7.0 * v - 3.0 * (u - 0.5).abs();
    let phase_dist = (phase - phase.round()).abs() / 7.0;
    let width = 0.0065_f32.max(0.72 / n as f32);
    let primary = ridge(phase_dist, width);
    // Fern's finer side branches are pigment/relief detail, not extra opaque optical ribs.
    let second = if profile.name == "fern" {
        let t = phase + 0.5;
        0.23 * ridge((t - t.round()).abs() / 7.0, 0.0045_f32.max(0.52 / n as f32))
    } else {
        0.0
    };
    let lateral =
        primary.max(second) * extent * smooth(0.0, 0.035, x) * (1.0 - smooth(0.80, 1.0, x));
    (rib, lateral)
}

fn blade_sample(
    p: &Profile,
    u: f32,
    v: f32,
    n: usize,
    seed: u32,
    strength: f32,
) -> ([f32; 3], f32) {
    let (rib, lateral) = vein_fields(p, u, v, n, seed);
    let sides = (u - 0.5).abs() * 2.0;
    // A quiet pigment field remains when veins are disabled: avoids a cheap repeated green slab.
    let broad = noise(u, v, 3, 5, seed, false) - 0.5;
    let fine = noise(u, v, 12, 15, seed.wrapping_add(361), false) - 0.5;
    let color_gain =
        1.0 + broad * 0.13 + fine * 0.035 + 0.055 * (v - 0.5) - 0.065 * smooth(0.72, 1.0, sides);
    let pigment = (strength * (0.66 * rib + p.lateral_contrast * lateral * 0.45)).clamp(0.0, 1.0);
    let rgb = std::array::from_fn(|i| mix(p.blade[i] * color_gain, p.vein[i], pigment));
    // UV-space relief amplitude remains independent of texture resolution.
    let height = (rib + p.lateral_contrast * 0.65 * lateral) * strength;
    (rgb, height)
}

fn stem_sample(p: &Profile, u: f32, v: f32, seed: u32, strength: f32) -> ([f32; 3], f32) {
    // Both UV axes repeat. Native stem V is physical cumulative length in metres.
    let broad = noise(u, v, 7, 2, seed, true);
    let grain = noise(u, v, p.stem_grain, 2, seed.wrapping_add(27), true);
    let fine = noise(u, v, p.stem_grain * 2, 7, seed.wrapping_add(61), true);
    let warp = (broad - 0.5) * 1.85 + 0.43 * (v * TAU).sin();
    let pulse = (u * TAU * p.stem_grain as f32 + warp).sin() * 0.5 + 0.5;
    let channel = smooth(0.56, 0.96, pulse);
    let rough_y = p.name == "olive";
    let strength_color = if rough_y { 0.30 } else { 0.14 };
    // Olive trunk exhibits fine irregular furrows; fern/grass have modest green longitudinal fibers.
    let contrast =
        (grain - 0.5) * 0.38 + (fine - 0.5) * 0.12 + (broad - 0.5) * 0.17 - channel * 0.42;
    let value = 1.0 + contrast * strength_color * strength;
    let rgb = p.stem.map(|c| c * value);
    let height = (grain * 0.45 + fine * 0.18 - channel * 0.65) * strength;
    (rgb, height)
}

fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn texture(name: String, side: usize, rgba: &[u8], sampler: [u16; 4]) -> Result<Texture, String> {
    let data = sculta_tex::png_encode::encode_png_rgba8(side, side, rgba)
        .map_err(|e| format!("botanical {name}: {e}"))?;
    Ok(Texture {
        name,
        mime: "image/png",
        data: data.into(),
        sampler,
    })
}

fn bake_maps(
    p: &Profile,
    n: usize,
    seed: u32,
    strength: f32,
    stem: bool,
) -> Result<(Texture, Texture), String> {
    // Fixed tier sizes bound scratch space: max 65,536 scalar heights, two RGBA8 arrays.
    let mut albedo = Vec::with_capacity(4 * n * n);
    let mut heights = Vec::with_capacity(n * n);
    for y in 0..n {
        // PNG rows/top-left sampling; native UV V is increasing along plant from base to tip.
        let v = 1.0 - (y as f32 + 0.5) / n as f32;
        for x in 0..n {
            let u = (x as f32 + 0.5) / n as f32;
            let (rgb, h) = if stem {
                stem_sample(p, u, v, seed, strength)
            } else {
                blade_sample(p, u, v, n, seed, strength)
            };
            albedo.extend_from_slice(&[byte(rgb[0]), byte(rgb[1]), byte(rgb[2]), 255]);
            heights.push(h);
        }
    }
    let mut normal = Vec::with_capacity(4 * n * n);
    let relief = if stem { p.stem_relief } else { p.leaf_relief };
    for y in 0..n {
        for x in 0..n {
            let coord = |i: usize| -> (usize, usize, f32) {
                if stem {
                    ((i + n - 1) % n, (i + 1) % n, 0.5 * n as f32)
                } else {
                    let a = i.saturating_sub(1);
                    let b = (i + 1).min(n - 1);
                    (a, b, n as f32 / (b - a) as f32)
                }
            };
            let (xm, xp, dx) = coord(x);
            let (ym, yp, dy) = coord(y);
            // Prepared UV maps sample image rows downward; derivative follows the native
            // bump-map convention, tangent X across U, Y along increasing image V.
            let nx = -(heights[y * n + xp] - heights[y * n + xm]) * dx * relief;
            let ny = -(heights[yp * n + x] - heights[ym * n + x]) * dy * relief;
            let inv = (nx * nx + ny * ny + 1.0).sqrt().recip();
            normal.extend_from_slice(&[
                byte(0.5 + 0.5 * nx * inv),
                byte(0.5 + 0.5 * ny * inv),
                byte(0.5 + 0.5 * inv),
                255,
            ]);
        }
    }
    let sampler = if stem { STEM_SAMPLER } else { LEAF_SAMPLER };
    let base = format!(
        "botanical_{}_{}_{seed}_{n}",
        p.name,
        if stem { "stem" } else { "leaf" }
    );
    Ok((
        texture(format!("{base}_color.png"), n, &albedo, sampler)?,
        texture(format!("{base}_normal.png"), n, &normal, sampler)?,
    ))
}

pub fn materials(spec: &PlantSpec) -> Result<(Material, Material), String> {
    materials_with_strength(spec, 1.0, 1.0)
}

/// Artist-authored vein and bark/fiber strength, in [0,1]. Zero disables respective
/// relief exactly; species color remains. Generates separate base+normal data maps.
pub fn materials_with_strength(
    spec: &PlantSpec,
    vein_strength: f32,
    bark_strength: f32,
) -> Result<(Material, Material), String> {
    for (v, name) in [
        (vein_strength, "vein_strength"),
        (bark_strength, "bark_strength"),
    ] {
        if !(0.0..=1.0).contains(&v) {
            return Err(format!("botanical {name} must be finite in [0, 1]"));
        }
    }
    let p = profile(&spec.species);
    let n = side(&spec.lod);
    let (stem_albedo, stem_normal) = bake_maps(&p, n, spec.seed, bark_strength, true)?;
    let (leaf_albedo, leaf_normal) = bake_maps(&p, n, spec.seed, vein_strength, false)?;
    let stem = Material {
        name: "botanical_bark".into(),
        color: [1.0; 4],
        metallic: 0.0,
        roughness: p.stem_roughness,
        base_color_tex: Some(stem_albedo),
        normal_tex: Some(stem_normal),
        normal_scale: if bark_strength == 0.0 { 0.0 } else { 1.0 },
        ..Default::default()
    };
    let leaf = Material {
        name: "botanical_leaf".into(),
        color: [1.0; 4],
        metallic: 0.0,
        roughness: p.leaf_roughness,
        clearcoat: p.wax,
        clearcoat_roughness: 0.34,
        double_sided: true,
        base_color_tex: Some(leaf_albedo),
        normal_tex: Some(leaf_normal),
        normal_scale: if vein_strength == 0.0 { 0.0 } else { 1.0 },
        // Existing PT uses this thin diffuse back-lobe; native raster uses the explicit flag.
        // True single-sheet blade; double-sided for both glTF and native viewing.
        // Not glass, no alpha or emission, and no fictitious metallic foliage.
        translucency: p.trans,
        surface_mods: vec![MaterialMod::BotanicalLeaf {
            strength: p.trans,
            tint: p.trans_tint,
            vein_attenuation: p.vein_atten * vein_strength,
        }],
        ..Default::default()
    };
    Ok((stem, leaf))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sculta_tex::png::{decode_png, Rgba8};

    fn spec(species: Species, lod: Lod, seed: u32) -> PlantSpec {
        PlantSpec {
            species,
            lod,
            seed,
            height: 1.3,
            width: 1.0,
        }
    }

    fn decode(t: &Option<Texture>) -> Rgba8 {
        decode_png(&t.as_ref().unwrap().data, 256 * 256).unwrap()
    }

    fn expect_opaque(mat: &Material) {
        assert_eq!(mat.color, [1.0; 4]);
        assert_eq!(mat.metallic, 0.0);
        assert_eq!(mat.emissive, [0.0; 3]);
        assert_eq!(mat.transmission, 0.0);
        assert!(mat.alpha_cutoff.is_none());
        assert!(mat.orm_tex.is_none());
    }

    #[test]
    fn botanical_material_tier_caps_and_replay() {
        for (lod, n) in [
            (Lod::Mobile, 64),
            (Lod::Balanced, 128),
            (Lod::Cinematic, 256),
        ] {
            let s = spec(Species::Rubber, lod, 33);
            let (stem, leaf) = materials(&s).unwrap();
            assert_eq!((stem.clone(), leaf.clone()), materials(&s).unwrap());
            for m in [&stem, &leaf] {
                expect_opaque(m);
                for t in [&m.base_color_tex, &m.normal_tex] {
                    let d = decode(t);
                    assert_eq!((d.width, d.height), (n, n));
                    assert_eq!(d.data.len(), (n * n * 4) as usize);
                    assert!(d.data.chunks_exact(4).all(|p| p[3] == 255));
                }
            }
            assert_eq!(stem.base_color_tex.as_ref().unwrap().sampler, STEM_SAMPLER);
            assert_eq!(leaf.normal_tex.as_ref().unwrap().sampler, LEAF_SAMPLER);
            assert!(stem.translucency == 0.0 && stem.surface_mods.is_empty());
            assert!(!stem.double_sided && leaf.double_sided);
            assert!(matches!(
                leaf.surface_mods.as_slice(),
                [MaterialMod::BotanicalLeaf { .. }]
            ));
        }
    }

    #[test]
    fn botanical_material_species_seed_and_exact_strength_controls() {
        let s = spec(Species::Rubber, Lod::Mobile, 53);
        let (stem, leaf) = materials(&s).unwrap();
        let (flat_stem, flat_leaf) = materials_with_strength(&s, 0.0, 0.0).unwrap();
        for m in [&flat_stem, &flat_leaf] {
            assert_eq!(m.normal_scale, 0.0);
            let tex = decode(&m.normal_tex);
            assert!(tex.data.chunks_exact(4).all(|p| p == [128, 128, 255, 255]));
        }
        let raw = |m: &Material| decode(&m.base_color_tex).data;
        let changed = |a: &Material, b: &Material| {
            raw(a)
                .chunks_exact(4)
                .zip(raw(b).chunks_exact(4))
                .filter(|(a, b)| a != b)
                .count()
        };
        let leaf_changed = changed(&leaf, &flat_leaf);
        assert!(
            leaf_changed > 120 && leaf_changed < 1800,
            "unscoped veins: {leaf_changed}"
        );
        assert!(changed(&stem, &flat_stem) > 600);
        let normals = decode(&leaf.normal_tex);
        // Centerline lies exactly between the two middle texel columns; slope must
        // reverse across its ridge (tangent normal X opposite on either side).
        let y = 30;
        let a = normals.data[(y * 64 + 30) * 4];
        let b = normals.data[(y * 64 + 33) * 4];
        assert!(a < 125 && b > 130, "midrib is flat or inverted: {a}/{b}");
        let (_, other_seed) = materials(&spec(Species::Rubber, Lod::Mobile, 54)).unwrap();
        assert_ne!(raw(&leaf), raw(&other_seed));
        let mut hashes = Vec::new();
        for species in [
            Species::Olive,
            Species::Rubber,
            Species::Fern,
            Species::Grass,
        ] {
            let (b, l) = materials(&spec(species, Lod::Mobile, 53)).unwrap();
            hashes.push(raw(&l));
            assert!(decode(&l.normal_tex)
                .data
                .chunks_exact(4)
                .any(|p| p[2] < 254 || p[0] != 128 || p[1] != 128));
            assert!(decode(&b.normal_tex)
                .data
                .chunks_exact(4)
                .any(|p| p[0] != 128 || p[1] != 128));
        }
        for i in 0..hashes.len() {
            for j in i + 1..hashes.len() {
                assert_ne!(hashes[i], hashes[j]);
            }
        }
        assert!(materials_with_strength(&s, f32::NAN, 1.0).is_err());
        assert!(materials_with_strength(&s, 1.0, 1.1).is_err());
    }

    #[test]
    fn botanical_bark_periodic_field_and_optional_map_evidence() {
        let p = profile(&Species::Olive);
        for k in 0..16 {
            let t = (k as f32 + 0.5) / 16.0;
            let (a, h) = stem_sample(&p, 0.0, t, 101, 1.0);
            let (b, i) = stem_sample(&p, 1.0, t, 101, 1.0);
            assert!(a.into_iter().zip(b).all(|(a, b)| (a - b).abs() < 2e-6));
            assert!((h - i).abs() < 1e-5);
            let (a, h) = stem_sample(&p, t, 0.0, 101, 1.0);
            let (b, i) = stem_sample(&p, t, 1.0, 101, 1.0);
            assert!(a.into_iter().zip(b).all(|(a, b)| (a - b).abs() < 2e-6));
            assert!((h - i).abs() < 1e-5);
        }
        // Optional producer-side evidence; not needed for ordinary offline tests.
        if let Some(path) = std::env::var_os("SCULTA_BOTANICAL_TEXTURE_PROOF") {
            let root = std::path::PathBuf::from(path);
            std::fs::create_dir_all(&root).unwrap();
            for species in [
                Species::Olive,
                Species::Rubber,
                Species::Fern,
                Species::Grass,
            ] {
                let s = spec(species, Lod::Balanced, 11);
                let (stem, leaf) = materials(&s).unwrap();
                for t in [
                    stem.base_color_tex,
                    stem.normal_tex,
                    leaf.base_color_tex,
                    leaf.normal_tex,
                ]
                .into_iter()
                .flatten()
                {
                    std::fs::write(root.join(t.name), &t.data).unwrap();
                }
            }
        }
    }
}
