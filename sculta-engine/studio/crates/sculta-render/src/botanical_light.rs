//! Opt-in direct illumination for real, open botanical blade geometry.
//! Thin diffuse reflection/transmission, not a BSSRDF or colored canopy shadow.
//! Pigment tint is linear, authored normal-incidence transmission. A bounded
//! rational obliquity attenuation approximates longer grazing optical paths.
//! UV veins attenuate transmission independently of the front albedo map.
use super::{dot, scale, MatIn};
use crate::brdf::{eval_direct, fresnel_schlick, Surface};
use crate::proc_surface::SurfaceMod;
use crate::texture::Footprint;
use std::f32::consts::FRAC_1_PI;

type V3 = [f32; 3];

#[derive(Clone, Copy)]
pub(super) struct LeafLight {
    strength: f32,
    tint: V3,
    vein_attenuation: f32,
}
impl LeafLight {
    pub(super) fn for_material(mat: &MatIn) -> Option<Self> {
        fn unit(v: f32) -> f32 {
            if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                0.0
            }
        }
        mat.surface_mods.iter().rev().find_map(|m| match *m {
            SurfaceMod::BotanicalLeaf {
                strength,
                tint,
                vein_attenuation,
            } => Some(Self {
                strength: unit(strength),
                tint: tint.map(unit),
                vein_attenuation: unit(vein_attenuation),
            }),
            _ => None,
        })
    }

    pub(super) fn at(self, uv: Option<[f32; 2]>, footprint: Footprint) -> V3 {
        // Native MeshIn UVs use the top-left image/glTF convention after
        // core's explicit 1-v conversion; optical veins use the same
        // root-to-tip native plant coordinates as botanical texture baking.
        let vein = uv.map_or(0.0, |[u, v]| vein_mask([u, 1.0 - v], footprint));
        let factor = self.strength * (1.0 - self.vein_attenuation * vein);
        self.tint.map(|x| x * factor)
    }
}

/// Orientation uses the actual triangle plane, not the perturbed normal map.
/// Opposite faces keep matching geometric orientation for the light-side bias.
/// Full normal negation follows the opposite side of the same physical relief.
pub(super) fn facing(geometric: V3, shading: V3, view: V3) -> (V3, V3) {
    let geom = if dot(geometric, geometric) > 0.5 {
        geometric
    } else {
        shading
    };
    let front_shading = if dot(shading, geom) >= 0.0 {
        shading
    } else {
        scale(shading, -1.0)
    };
    let side = if dot(geom, view) >= 0.0 { 1.0 } else { -1.0 };
    let ng = scale(geom, side);
    let n = scale(front_shading, side);
    (ng, if dot(n, view) > 1.0e-5 { n } else { ng })
}

#[inline]
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a).max(1.0e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn vein_mask(uv: [f32; 2], footprint: Footprint) -> f32 {
    if !uv.iter().all(|x| x.is_finite()) {
        return 0.0;
    }
    let u = (uv[0] - 0.5).abs().min(0.5);
    let v = uv[1].clamp(0.0, 1.0);
    let du = footprint[0][0].abs().max(footprint[1][0].abs()).min(1.0);
    let dv = footprint[0][1].abs().max(footprint[1][1].abs()).min(1.0);
    let rib_width = 0.016 * (1.0 - 0.60 * v);
    let rib = (1.0 - smooth(rib_width * 0.4, rib_width + du * 0.65, u))
        * (rib_width / (rib_width + du * 0.45));
    let period = v * 7.0 - u * 3.0;
    let r = period.rem_euclid(1.0);
    let phase_dist = r.min(1.0 - r);
    let pix = (7.0 * dv + 3.0 * du).min(1.0);
    let lateral = (1.0 - smooth(0.019, 0.052 + pix * 0.4, phase_dist))
        * (0.052 / (0.052 + pix * 0.5))
        * (1.0 - smooth(0.40, 0.49, u))
        * smooth(0.02, 0.10, v)
        * (1.0 - smooth(0.92, 0.99, v));
    rib.max(lateral * 0.55).clamp(0.0, 1.0)
}

/// The same visibility/radiance is used for reflection or transmission. A
/// normal-incidence channel T is shifted towards zero at grazing incidence.
/// This rational attenuation is deliberately cheaper than a per-light tensor
/// or exp/spectral transport. Zero trans leaves ordinary two-sided reflection.
fn transmission(normal_t: V3, mu: f32, dielectric: f32) -> V3 {
    let mu = mu.clamp(0.0, 1.0);
    if mu <= 1.0e-6 || dielectric <= 0.0 {
        return [0.0; 3];
    }
    normal_t.map(|t| (t * mu / (mu + (1.0 - t) * (1.0 - mu))).clamp(0.0, 1.0) * dielectric)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn direct(
    surf: &Surface,
    ng: V3,
    n: V3,
    view: V3,
    light: V3,
    rad: V3,
    normal_t: V3,
) -> V3 {
    let cosine = dot(ng, light).clamp(-1.0, 1.0);
    if cosine.abs() <= 1.0e-6 {
        return [0.0; 3];
    }
    let t = transmission(normal_t, cosine.abs(), 1.0 - surf.metallic.clamp(0.0, 1.0));
    if cosine > 0.0 {
        // Reserve diffuse energy for the same spectral transmission budget.
        // For the intended nonmetallic blade the dielectric Fresnel/specular
        // remains unchanged by adjusting the diffuse base color.
        let front = Surface {
            base_color: std::array::from_fn(|c| surf.base_color[c] * (1.0 - t[c])),
            ..*surf
        };
        eval_direct(&front, n, view, light, rad)
    } else {
        let entry = 1.0 - fresnel_schlick([0.04; 3], cosine.abs())[0];
        let exit = 1.0 - fresnel_schlick([0.04; 3], dot(ng, view).abs().clamp(0.0, 1.0))[0];
        let factor = cosine.abs() * FRAC_1_PI * entry * exit;
        std::array::from_fn(|c| rad[c] * t[c] * factor)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        build_light_shadows, default_material, render, tests::default_opts, CameraIn, LightIn,
        MeshIn,
    };
    use super::*;
    const P: [[f32; 3]; 5] = [
        [0., -0.9, 0.],
        [-0.62, 0., 0.],
        [0., 0., 0.],
        [0.62, 0., 0.],
        [0., 0.9, 0.],
    ];
    const N: [[f32; 3]; 5] = [[0., 0., 1.]; 5];
    const UV: [[f32; 2]; 5] = [[0.5, 1.], [0., 0.5], [0.5, 0.5], [1., 0.5], [0.5, 0.]];
    const IDX: [u32; 12] = [0, 2, 1, 0, 3, 2, 1, 2, 4, 2, 3, 4];
    const Q: [u32; 6] = [0, 1, 2, 0, 2, 3];
    const ZERO_FP: Footprint = [[0.0; 2]; 2];

    fn mat(strength: f32, veins: f32) -> MatIn {
        let mut m = default_material();
        m.base_color = [0.21, 0.43, 0.12, 1.0];
        m.roughness = 0.78;
        m.surface_mods.push(SurfaceMod::BotanicalLeaf {
            strength,
            tint: [0.32, 0.88, 0.12],
            vein_attenuation: veins,
        });
        m
    }
    fn mesh() -> MeshIn<'static> {
        MeshIn {
            positions: &P,
            normals: &N,
            uvs: Some(&UV),
            colors: None,
            indices: &IDX,
            material: 0,
        }
    }
    fn camera(z: f32) -> CameraIn {
        CameraIn {
            eye: [0., 0., z],
            target: [0.; 3],
            up: [0., 1., 0.],
            fov_y_deg: 42.0,
            near: 0.01,
            far: 10.,
        }
    }
    fn sun(z: f32, power: f32) -> LightIn {
        LightIn::Sun {
            dir: [0.0, 0.0, z],
            color: [1.; 3],
            intensity: power,
        }
    }
    fn pixel(f: &super::super::Frame, x: usize, y: usize) -> [u8; 4] {
        let i = 4 * (y * f.width + x);
        f.rgba[i..i + 4].try_into().unwrap()
    }
    #[test]
    fn native_real_blade_reflects_both_sides_and_backlight_is_not_emissive() {
        let m = mesh();
        let mut settings = default_opts(96, 96);
        settings.shadows = true;
        let pair = |s, gain, light| render(&[m], &[mat(gain, 0.)], &[light], &camera(s), &settings);
        let top = pair(3., 0., sun(1., 2.));
        let bottom = pair(-3., 0., sun(-1., 2.));
        let tc = pixel(&top, 48, 48);
        let bc = pixel(&bottom, 48, 48);
        assert_eq!(tc, bc, "same actual blade reflects from its other side");
        let no = pair(3., 0., sun(-1., 2.));
        let gl = pair(3., 0.68, sun(-1., 2.));
        let base = pixel(&no, 48, 48);
        let lit = pixel(&gl, 48, 48);
        eprintln!(
            "native front/back reflection {tc:?}/{bc:?}; transmitted center {base:?}->{lit:?}"
        );
        assert!(
            lit[1] > base[1] + 35 && lit[1] > lit[0] && lit[0] > lit[2],
            "{base:?} -> {lit:?}"
        );
        assert_eq!(gl.rgba, pair(3., 0.68, sun(-1., 2.)).rgba);
        assert_eq!(gl.object_id, no.object_id);
        assert_eq!(gl.depth, no.depth);
        assert_eq!(gl.albedo, no.albedo);
        assert_eq!(
            pair(3., 0.68, sun(-1., 0.)).rgba,
            pair(3., 0., sun(-1., 0.)).rgba
        );
        let front_gain = pair(3., 0.68, sun(1., 2.));
        assert!(
            pixel(&front_gain, 48, 48)[1] <= tc[1],
            "transmission does not add light to the front"
        );
    }

    #[test]
    fn native_opaque_actual_blocker_eliminates_backlight_and_veins_reduce_it() {
        let mut settings = default_opts(120, 120);
        settings.shadows = true;
        let caster = [
            [-1., -1., -0.4],
            [1., -1., -0.4],
            [1., 1., -0.4],
            [-1., 1., -0.4],
        ];
        let block = MeshIn {
            positions: &caster,
            normals: &[[0., 0., 1.]; 4],
            uvs: None,
            colors: None,
            indices: &Q,
            material: 1,
        };
        let cam = camera(3.);
        let light = [sun(-1., 2.8)];
        let leaf = mesh();
        let run = |meshes: &[MeshIn], v, g| {
            render(
                meshes,
                &[mat(g, v), default_material()],
                &light,
                &cam,
                &settings,
            )
        };
        let a = run(&[leaf], 0., 0.8);
        let b = run(&[leaf], 0.88, 0.8);
        let center = (60, 60);
        let cr = pixel(&a, center.0, center.1)[1];
        let vr = pixel(&b, center.0, center.1)[1];
        eprintln!("vein attenuation center green channel {cr}->{vr}");
        assert!(
            cr > vr + 15,
            "central rib must absorb transmission: {cr} vs {vr}"
        );
        // Matched-pixel attenuation at u near midrib vs adjacent lamina.
        let mut preserved = 0;
        let mut dark = 0;
        for i in 0..a.object_id.len() {
            if a.object_id[i] == 1 {
                if a.rgba[4 * i + 1] == b.rgba[4 * i + 1] {
                    preserved += 1;
                }
                if a.rgba[4 * i + 1] > b.rgba[4 * i + 1] + 10 {
                    dark += 1;
                }
            }
        }
        assert!(
            preserved > 500 && dark > 100,
            "unpainted lamina preserved, real ribs darker: {preserved}/{dark}"
        );
        eprintln!("native vein control: {preserved} unchanged lamina pixels, {dark} pixels darken by >10 green-code levels");
        let off = run(&[leaf, block], 0., 0.);
        let on = run(&[leaf, block], 0., 0.8);
        // Opaque blocker is behind receiver and not the camera-visible leaf.
        assert_eq!(on.object_id[60 * 120 + 60], 1);
        assert_eq!(
            pixel(&off, 60, 60),
            pixel(&on, 60, 60),
            "no transmission through solid branch plate"
        );
    }

    #[test]
    fn native_finite_sun_keeps_other_same_material_blades_as_real_blockers() {
        use super::super::{
            optics::{LightOpts, OpticsOptions, ScatterOpts},
            render_with_optics,
        };
        use crate::texture::MaterialTextureOptions;
        let mut settings = default_opts(80, 80);
        settings.shadows = true;
        let receiver = mesh();
        let mut points = P;
        for p in &mut points {
            p[2] -= 0.35;
        }
        let behind = MeshIn {
            positions: &points,
            ..mesh()
        };
        let cam = camera(3.);
        let light = [sun(-1., 2.8)];
        let look = OpticsOptions {
            light: Some(LightOpts {
                sun_radius_deg: 3.,
                sun_samples: 4,
                ..Default::default()
            }),
            ..Default::default()
        };
        let draw = |meshes: &[MeshIn], gain, look: &OpticsOptions| {
            render_with_optics(
                meshes,
                &[mat(gain, 0.)],
                &light,
                &cam,
                &settings,
                MaterialTextureOptions::default(),
                &[],
                look,
            )
        };
        let one = draw(&[receiver], 0.85, &look).unwrap().frame;
        let zero = draw(&[receiver], 0., &look).unwrap().frame;
        let blocked = draw(&[receiver, behind], 0.85, &look).unwrap().frame;
        let blocked_zero = draw(&[receiver, behind], 0., &look).unwrap().frame;
        let i = 40 * 80 + 40;
        assert_eq!(blocked.object_id[i], 1);
        assert!(pixel(&one, 40, 40)[1] > pixel(&zero, 40, 40)[1] + 40);
        assert_eq!(pixel(&blocked, 40, 40), pixel(&blocked_zero, 40, 40));
        eprintln!(
            "native finite sun: unblocked {:?}, same-material blade blocker {:?}",
            pixel(&one, 40, 40),
            pixel(&blocked, 40, 40)
        );
        let conflicting = OpticsOptions {
            light: Some(LightOpts {
                scatter: Some(ScatterOpts {
                    material_id: 0,
                    strength: 0.1,
                    thickness: 0.02,
                    color: [1.; 3],
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(
            draw(&[receiver], 0.8, &conflicting).is_err(),
            "duplicate leaf/skin scatter must fail closed"
        );
    }

    #[test]
    fn geometry_blade_silhouette_has_real_lit_shadow_corner_not_card_rectangle() {
        let floor = [
            [-2., -2., -0.7],
            [2., -2., -0.7],
            [2., 2., -0.7],
            [-2., 2., -0.7],
        ];
        let fm = MeshIn {
            positions: &floor,
            normals: &[[0., 0., 1.]; 4],
            uvs: None,
            colors: None,
            indices: &Q,
            material: 1,
        };
        let actual = build_light_shadows(&[mesh(), fm], &[sun(1., 1.)], Some(256));
        let rectangle = [
            [-0.62, -0.9, 0.],
            [0.62, -0.9, 0.],
            [0.62, 0.9, 0.],
            [-0.62, 0.9, 0.],
        ];
        let rm = MeshIn {
            positions: &rectangle,
            normals: &[[0., 0., 1.]; 4],
            uvs: None,
            colors: None,
            indices: &Q,
            material: 0,
        };
        let card = build_light_shadows(&[rm, fm], &[sun(1., 1.)], Some(256));
        let vis = |s: &[super::super::LightShadow], p| s[0].visibility(p, [0., 0., 1.]);
        eprintln!(
            "native shadow visibility: inside={}, true silhouette gap={}, rectangle control={}",
            vis(&actual, [0., 0., -0.7]),
            vis(&actual, [0.49, 0.69, -0.7]),
            vis(&card, [0.49, 0.69, -0.7])
        );
        assert!(vis(&actual, [0., 0., -0.7]) < 0.05);
        assert!(vis(&actual, [0.49, 0.69, -0.7]) > 0.95);
        assert!(vis(&card, [0.49, 0.69, -0.7]) < 0.05);
    }

    #[test]
    fn thickness_attenuation_and_grazing_budget_are_bounded_monotonic() {
        let m = mat(0.9, 0.75);
        let leaf = LeafLight::for_material(&m).unwrap();
        let rib = leaf.at(Some([0.5, 0.43]), ZERO_FP);
        let blade = leaf.at(Some([0.75, 0.43]), ZERO_FP);
        assert!(rib[1] < blade[1] * 0.40);
        for mu in [0.01, 0.1, 0.5, 1.0] {
            let t = transmission(blade, mu, 1.0);
            let r = transmission(rib, mu, 1.0);
            assert!(t.iter().all(|&v| (0.0..=1.0).contains(&v)));
            assert!(r[1] < t[1]);
            assert!(t[1] <= blade[1]);
        }
        assert!(transmission(blade, 0.02, 1.)[1] < transmission(blade, 1., 1.)[1]);
        // The larger rib near botanical root must match the image UV
        // convention produced by lit_render (root image v=1, tip v=0).
        let at_root = leaf.at(Some([0.512, 1.0]), ZERO_FP)[1];
        let at_tip = leaf.at(Some([0.512, 0.0]), ZERO_FP)[1];
        assert!(at_root < at_tip, "root-to-tip vein taper was mirrored");
        assert_eq!(transmission(blade, 1., 0.), [0.; 3]);
    }
}
