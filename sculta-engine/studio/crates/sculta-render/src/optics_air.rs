//! Bounded homogeneous single-scattering volume and an emission-isolated lens halo.
//! World-space light and camera integration is performed on the actual supersample
//! grid, in linear HDR. Neither pass writes to the solid depth/ID/material AOVs.

use super::{
    add, dot, eval_raster_surface, light_dir_rad, scale, sub, CamBasis, CameraIn, GBuffer,
    LightIn, LightShadow, MatIn, PreparedMaterial, ShadowMap,
};

type V = [f32; 3];

/// One constant-density world-space medium (distances in the scene's length units).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FogOpts {
    /// Lower corner of the axis-aligned volume, in world coordinates.
    pub min: [f32; 3],
    /// Upper corner of the axis-aligned volume, strictly above min on every axis.
    pub max: [f32; 3],
    /// Extinction per unit of world distance; zero disables the volume.
    pub density: f32,
    /// Linear RGB single-scattering albedo (fraction of extinction that scatters).
    pub albedo: [f32; 3],
    /// Henyey-Greenstein anisotropy. Positive values scatter toward the light's travel direction.
    pub g: f32,
    /// Midpoint samples over the clipped interval, inclusive range 1..=128.
    pub steps: u32,
}

impl FogOpts {
    /// Inputs that produce a well-defined, supported single-scattering integral.
    pub fn is_valid(&self) -> bool {
        (0..3).all(|a| {
            self.min[a].is_finite() && self.max[a].is_finite()
                && self.min[a] < self.max[a]
                && (0.0..=1.0).contains(&self.albedo[a])
        }) && self.density.is_finite() && self.density >= 0.0
            && (-0.95..=0.95).contains(&self.g) && (1..=128).contains(&self.steps)
    }
}

// Slabs give an interval in true world distance for unit rays. An exactly
// parallel ray has either the entire axis interval or none; no 0*INFINITY.
fn clip_box(f: &FogOpts, o: V, d: V, mut lo: f32, mut hi: f32) -> Option<(f32, f32)> {
    for a in 0..3 {
        if d[a] == 0.0 {
            if o[a] < f.min[a] || o[a] > f.max[a] {
                return None;
            }
        } else {
            let t0 = (f.min[a] - o[a]) / d[a];
            let t1 = (f.max[a] - o[a]) / d[a];
            lo = lo.max(t0.min(t1));
            hi = hi.min(t0.max(t1));
        }
    }
    (lo.is_finite() && hi.is_finite() && hi > lo).then_some((lo, hi))
}

// Geometry and volume samples MUST use the same sample positions; a planar
// camera-z value alone shortens the interval toward the edge of the frame.
fn view_segment(
    f: &FogOpts, basis: &CamBasis, gbuf: &GBuffer, idx: usize, sw: usize, sh: usize,
) -> Option<(V, f32, f32)> {
    let d = basis.ray_dir(
        ((idx % sw) as f32 + 0.5) / sw as f32,
        ((idx / sw) as f32 + 0.5) / sh as f32,
    );
    let cosine = dot(d, basis.forward);
    if !cosine.is_finite() || cosine <= 0.0 { return None; }
    let mut last = basis.far / cosine;
    if gbuf.object_id[idx] != 0 {
        // Perspective-correct nearest *covered* sample from the native Z pass.
        last = last.min(dot(sub(gbuf.world_pos[idx], basis.eye), d));
    }
    clip_box(f, basis.eye, d, basis.near / cosine, last).map(|(a,b)| (d,a,b))
}

fn source_distance(f: &FogOpts, p: V, l: V, mut last: f32) -> f32 {
    // p is already in the box. Stop at the first outbound face, or at a
    // point/spot light inside the box (not at its fictitious continuation).
    for a in 0..3 {
        if l[a] > 0.0 {
            last = last.min((f.max[a] - p[a]) / l[a]);
        } else if l[a] < 0.0 {
            last = last.min((f.min[a] - p[a]) / l[a]);
        }
    }
    last.max(0.0)
}

fn phase_hg(g: f32, cosine: f32) -> f32 {
    let q = 1.0 + g*g - 2.0*g*cosine.clamp(-1.0, 1.0);
    (1.0-g*g) / (4.0 * std::f32::consts::PI * q * q.sqrt())
}

// Surface shadow lookup intentionally only covers the caster's z-bounds. A
// volume can live entirely BEHIND those bounds. Extend the depth test, not
// the *caster*: map texels cleared to 1 must remain unoccluded at any depth.
fn sun_visibility(sm: &ShadowMap, p: V) -> f32 {
    let n = sm.size;
    if n == 0 || n.checked_mul(n) != Some(sm.depth.len()) { return 1.0; }
    let m = &sm.view_proj; // orthographic, column-major, +y in shadow texture
    let coord = |a: usize| m[0][a]*p[0] + m[1][a]*p[1] + m[2][a]*p[2] + m[3][a];
    let (x,y,z) = (coord(0), coord(1), coord(2));
    if !(-1.0..=1.0).contains(&x) || !(-1.0..=1.0).contains(&y)
        || !z.is_finite() || z <= 0.0 { return 1.0; }
    let ix = (((x*0.5+0.5)*n as f32) as usize).min(n-1) as isize;
    let iy = (((y*0.5+0.5)*n as f32) as usize).min(n-1) as isize;
    let mut hits = 0;
    for j in -1..=1 {
        for i in -1..=1 {
            let (u,v) = (ix+i, iy+j);
            if u >= 0 && v >= 0 && u < n as isize && v < n as isize {
                let depth = sm.depth[v as usize*n+u as usize];
                if depth < 1.0 && depth + 1e-5 < z { hits += 1; }
            }
        }
    }
    (9-hits) as f32/9.0
}

fn medium_visibility(sm: Option<&LightShadow>, p: V, to_lamp: V) -> f32 {
    match sm {
        None | Some(LightShadow::None) => 1.0,
        Some(LightShadow::Dir(sm)) => sun_visibility(sm, p),
        // A participating medium has no surface normal; using the light
        // direction here selects the stock map sampler's minimum slope bias.
        Some(sm) => sm.visibility(p, to_lamp),
    }
}

// Integrate transmittance exactly per segment; midpoint quadrature is used
// only for the varying in-scattering source (cone, phase, visibility, light
// attenuated by the portion of medium between it and this sample).
fn inscatter(
    f: &FogOpts, eye: V, d: V, first: f32, last: f32, lights: &[LightIn], shadows: &[LightShadow],
) -> V {
    let mut scatter = [0.0;3];
    if lights.is_empty() || f.albedo == [0.0;3] { return scatter; }
    let ds = (last - first) / f.steps as f32;
    let tau_step = f.density * ds;
    let step_t = (-tau_step).exp();
    let step_cover = -(-tau_step).exp_m1();
    let mut view_t = 1.0;
    for s in 0..f.steps {
        if view_t == 0.0 { break; }
        let p = add(eye, scale(d, first + (s as f32 + 0.5)*ds));
        let front_weight = view_t * step_cover;
        for (i, lamp) in lights.iter().enumerate() {
            let (l, rad) = light_dir_rad(lamp, p);
            if rad == [0.0;3] || !rad.iter().all(|c| c.is_finite()) { continue; }
            let vis = medium_visibility(shadows.get(i), p, l);
            if vis == 0.0 { continue; }
            let max_incident = match lamp {
                LightIn::Sun{..} => f32::INFINITY,
                LightIn::Point{pos,..} | LightIn::Spot{pos,..} => {
                    let delta = sub(*pos, p); dot(delta, delta).sqrt()
                }
            };
            let lamp_t = (-f.density * source_distance(f,p,l,max_incident)).exp();
            // Incoming photons travel -l; outgoing photons travel -d.
            let w = front_weight*vis*lamp_t*phase_hg(f.g, dot(l,d));
            for c in 0..3 { scatter[c] += rad[c]*w*f.albedo[c]; }
        }
        view_t *= step_t;
    }
    scatter
}

/// Apply at the 1x sample grid (straight RGB/alpha on transparent film).
#[allow(clippy::too_many_arguments, dead_code)]
pub(super) fn apply_fog(
    f: &FogOpts, cam: &CameraIn, basis: &CamBasis, gbuf: &GBuffer, sw: usize, sh: usize,
    lights: &[LightIn], shadows: &[LightShadow], rgb: &mut [V], alpha: &mut [f32],
    transparent: bool,
) {
    apply_fog_aa(f, cam, basis, gbuf, sw, sh, lights, shadows, rgb, alpha, transparent, 1)
}

/// Raw sample path. Input RGB is straight; AA>1 native resolve consumes
/// premultiplied coverage and divides after averaging, unlike 1x.
#[allow(clippy::too_many_arguments)]
pub(super) fn apply_fog_aa(
    f: &FogOpts, cam: &CameraIn, basis: &CamBasis, gbuf: &GBuffer, sw: usize, sh: usize,
    lights: &[LightIn], shadows: &[LightShadow], rgb: &mut [V], alpha: &mut [f32],
    transparent: bool, aa: usize,
) {
    if !f.is_valid() || f.density == 0.0 || sw == 0 || sh == 0 || (sw,sh) != (gbuf.w,gbuf.h)
        || sw.checked_mul(sh) != Some(rgb.len()) || alpha.len() != rgb.len() { return; }
    let band = |idx0:usize, pixels:&mut [V], coverage:&mut [f32]| {
        for (i,(pixel, a)) in pixels.iter_mut().zip(coverage).enumerate() {
            let Some((d, first, last)) = view_segment(f, basis, gbuf, i+idx0, sw, sh) else { continue };
            let tau = f.density * (last-first);
            let trans = (-tau).exp();
            let cover = -(-tau).exp_m1();
            let scatter = inscatter(f, cam.eye, d, first, last, lights, shadows);
            if transparent {
                let old_a = (*a).clamp(0.0,1.0);
                let new_a = old_a + (1.0-old_a)*cover;
                let mut col = add(scale(*pixel,old_a*trans), scatter);
                if aa == 1 && new_a > 0.0 { col = col.map(|channel| channel / new_a); }
                *pixel = col;
                *a = new_a;
            } else {
                *pixel = add(scale(*pixel,trans), scatter);
            }
        }
    };
    let threads = std::thread::available_parallelism().map_or(1, |v| v.get().clamp(1,8));
    if threads > 1 && sh >= 32 && rgb.len() >= 4096 {
        let chunk = sw*sh.div_ceil(threads);
        std::thread::scope(|s| {
            for (i,(p,a)) in rgb.chunks_mut(chunk).zip(alpha.chunks_mut(chunk)).enumerate() {
                let band = &band;
                s.spawn(move || band(i*chunk,p,a));
            }
        });
    } else { band(0,rgb,alpha); }
}

/// Emission-isolated bloom on the 1x grid (no local-medium attenuation).
#[allow(clippy::too_many_arguments, dead_code)]
pub(super) fn apply_emissive_bloom(
    strength: f32, threshold: f32, gbuf: &GBuffer, mats: &[MatIn],
    prepared: &[PreparedMaterial<'_>], cam: &CameraIn, sw: usize, sh: usize, rgb: &mut [V],
) {
    apply_emissive_bloom_aa(strength, threshold, gbuf, mats, prepared, cam, sw, sh, rgb, 1, None)
}

/// Scene-linear emission only. Resolve the source to FINAL pixel dimensions
/// before blurring so that changing SSAA does not shrink the lens halo.
#[allow(clippy::too_many_arguments)]
pub(super) fn apply_emissive_bloom_aa(
    strength: f32, threshold: f32, gbuf: &GBuffer, mats: &[MatIn],
    prepared: &[PreparedMaterial<'_>], cam: &CameraIn, sw: usize, sh: usize, rgb: &mut [V],
    aa: usize, fog: Option<&FogOpts>,
) {
    if !strength.is_finite() || strength <= 0.0 || !threshold.is_finite() || threshold < 0.0
        || ![1,2,4].contains(&aa) || sw == 0 || sh == 0 || sw%aa != 0 || sh%aa != 0
        || (sw,sh) != (gbuf.w,gbuf.h) || sw.checked_mul(sh) != Some(rgb.len())
        || mats.iter().all(|m| m.emissive.iter().all(|e| *e <= 0.0) && m.surface_mods.is_empty())
    { return; }
    let (w,h) = (sw/aa,sh/aa);
    let mut original = vec![[0.0;3]; w*h];
    let mut any = false;
    let no_maps = PreparedMaterial::default();
    let mask_fog = fog.filter(|f| f.is_valid() && f.density>0.0);
    let basis = CamBasis::from_camera(cam, sw, sh);
    let area = 1.0/(aa*aa) as f32;
    for idx in 0..rgb.len() {
        if gbuf.object_id[idx] == 0 { continue; } // hidden emitters cannot seed a halo
        let id = gbuf.material_id[idx];
        let Some(mat) = mats.get(id) else { continue; };
        if mat.emissive.iter().all(|e| *e <= 0.0) && mat.surface_mods.is_empty() { continue; }
        let surface = eval_raster_surface(gbuf,idx,mat,prepared.get(id).unwrap_or(&no_maps),cam.eye);
        let trans = mask_fog.and_then(|f| {
            view_segment(f, &basis, gbuf, idx, sw, sh).map(|(_,a,b)| (-f.density*(b-a)).exp())
        }).unwrap_or(1.0);
        let e = scale(surface.emissive, trans*surface.base_alpha.clamp(0.0,1.0));
        if !e.iter().all(|c| c.is_finite()) { continue; }
        let e = e.map(|c| c.max(0.0));
        let lum = crate::color::luminance(e);
        if lum <= threshold || lum <= 0.0 { continue; }
        let src = scale(e, area*((lum-threshold)/lum));
        let dst = idx/sw/aa*w + idx%sw/aa;
        original[dst] = add(original[dst], src);
        any = true;
    }
    if !any { return; }
    // Native HDR Gaussian returns input + halo. Add ONLY its delta, never
    // the source twice; no shaded white/specular/background radiance enters it.
    let mut spread = original.clone();
    crate::post::bloom(&mut spread, w, h, 0.0, strength);
    for (v,src) in spread.iter_mut().zip(original) { *v = sub(*v,src); }
    for (i,c) in rgb.iter_mut().enumerate() { *c = add(*c,spread[i/sw/aa*w + i%sw/aa]); }
}


#[cfg(test)]
mod tests {
    use super::*;
    use super::super::{default_material, TexIn};
    use crate::shadow::{build_cube_shadow, build_dir_shadow, build_persp_shadow};
    use crate::texture::MaterialTextureOptions;

    fn camera() -> CameraIn {
        CameraIn {
            eye: [0.,0.,0.], target: [0.,0.,-1.], up: [0.,1.,0.],
            fov_y_deg: 55., near: 0.1, far: 20.,
        }
    }

    fn fog() -> FogOpts {
        FogOpts {min:[-1.,-1.,-3.],max:[1.,1.,-1.],density:0.7,albedo:[1.;3],g:0.,steps:32}
    }

    fn sun(dir: V) -> LightIn {
        LightIn::Sun {dir,color:[1.;3],intensity:10.}
    }

    fn run(f:&FogOpts, cam:&CameraIn, gbuf:&GBuffer, lights:&[LightIn], shadows:&[LightShadow], c:V) -> Vec<V> {
        let (w,h) = (gbuf.w,gbuf.h);
        let mut rgb = vec![c;w*h];
        let mut a = vec![1.;w*h];
        apply_fog(f,cam,&CamBasis::from_camera(cam,w,h),gbuf,w,h,lights,shadows,&mut rgb,&mut a,false);
        rgb
    }

    fn close(a:f32,b:f32,tol:f32) { assert!((a-b).abs() < tol, "{a} differs from {b}"); }

    #[test]
    fn ray_slabs_clip_parallel_inside_outside_reverse_and_finite_frustum() {
        let f = fog();
        assert_eq!(clip_box(&f,[0.;3],[0.,0.,-1.],0.1,20.),Some((1.,3.)));
        assert_eq!(clip_box(&f,[0.,0.,-2.],[0.,0.,1.],0.1,20.),Some((0.1,1.)));
        assert_eq!(clip_box(&f,[0.;3],[0.,0.,-1.],1.5,2.2),Some((1.5,2.2)));
        assert_eq!(clip_box(&f,[1.001,0.,0.],[0.,0.,-1.],0.1,20.),None);
        assert_eq!(clip_box(&f,[0.;3],[0.,0.,1.],0.,20.),None);
        assert_eq!(clip_box(&f,[0.;3],[0.,0.,-1.],0.,1.),None);
        assert_eq!(source_distance(&f,[0.,0.,-2.],[0.,0.,1.],0.25),0.25);
        assert_eq!(source_distance(&f,[0.,0.,-2.],[0.,0.,1.],99.),1.);
    }

    #[test]
    fn invalid_or_unentered_medium_and_zero_density_are_bit_exact_noops() {
        let cam = camera();
        let g = GBuffer::new(3,3,false);
        let bg = [0.314,0.82,1.1];
        let f = fog();
        let mut bad = vec![
            FogOpts{steps:0,..f},FogOpts{steps:129,..f},FogOpts{g:0.96,..f},
            FogOpts{density:f32::NAN,..f},FogOpts{min:f.max,..f},
            FogOpts{albedo:[0.,-0.01,1.],..f},
        ];
        assert!(bad.iter().all(|v| !v.is_valid()));
        bad.extend([FogOpts{density:0.,..f},FogOpts{min:[5.,1.,-2.],max:[6.,2.,-1.],..f}]);
        for opts in bad { assert_eq!(run(&opts,&cam,&g,&[sun([0.,1.,0.])],&[],bg),vec![bg;9]); }
    }

    #[test]
    fn view_transmission_analytic_front_to_back_nearest_covered_and_off_axis() {
        let f = fog();
        let cam = camera();
        let mut g = GBuffer::new(3,3,false);
        let i = 4;
        let sky = run(&f,&cam,&g,&[],&[],[1.;3]);
        close(sky[i][0],(-1.4f32).exp(),1e-6);
        g.object_id[i] = 1;
        for (depth,expected_length) in [(0.5,0.),(1.,0.),(2.,1.),(3.5,2.)] {
            g.world_pos[i] = [0.,0.,-depth];
            let img = run(&f,&cam,&g,&[],&[],[1.;3]);
            close(img[i][0],(-f.density*expected_length).exp(),1e-6);
        }
        // For an oblique ray crossing planes at z=-1 and z=-3, path length
        // is the forward-z interval / cos. A camera-z-only integrator fails.
        let wide = FogOpts{min:[-10.,-10.,-3.],max:[10.,10.,-1.],..f};
        let basis = CamBasis::from_camera(&cam,3,3);
        let ray = basis.ray_dir(1./6.,0.5);
        let img = run(&wide,&cam,&g,&[],&[],[1.;3]);
        close(img[3][0],(-2.*f.density/dot(ray,basis.forward)).exp(),1e-6);
    }

    #[test]
    fn collimated_single_scattering_matches_closed_form_and_hg_direction() {
        let cam = camera();
        let gbuf = GBuffer::new(1,1,false);
        let f = FogOpts {albedo:[0.85,0.5,0.15], ..fog()};
        let light = sun([0.,0.,-1.]);
        let pixel = run(&f,&cam,&gbuf,&[light],&[],[0.;3])[0];
        let tau = 2.*f.density;
        // Light enters at far face; the camera-light optical path sums to 2
        // units at every scatter point. Without incident attenuation this fails.
        for c in 0..3 {
            let exact = 10.*f.albedo[c]*tau*(-tau).exp()/(4.*std::f32::consts::PI);
            close(pixel[c],exact,0.0001);
        }
        let forward = run(&FogOpts{g:0.6,..f},&cam,&gbuf,&[light],&[],[0.;3])[0];
        let back = run(&FogOpts{g:-0.6,..f},&cam,&gbuf,&[light],&[],[0.;3])[0];
        assert!(forward[1] > 20.*back[1]);
        assert_eq!(run(&f,&cam,&gbuf,&[light],&[],[0.;3])[0],pixel);
    }

    #[test]
    fn real_off_camera_caster_shadows_the_air_not_the_adjacent_ray() {
        let (cam,f) = (camera(),fog());
        let gbuf = GBuffer::new(9,9,false);
        // This horizontal quad lies above the camera's centre ray. Nothing
        // intersects the view ray. Occlusion must be on the LIGHT path.
        let verts = [[-0.28,1.,-3.4],[0.28,1.,-3.4],[0.28,1.,-0.7],[-0.28,1.,-0.7]];
        let idx = [0,1,2,0,2,3];
        let l = sun([0.,1.,0.]);
        let sm = LightShadow::Dir(build_dir_shadow(&verts,&idx,[0.,1.,0.],64));
        let clear = run(&f,&cam,&gbuf,&[l],&[],[0.;3]);
        let shade = run(&f,&cam,&gbuf,&[l],&[sm],[0.;3]);
        let (centre, side) = (4*9+4,4*9+8);
        assert!(clear[centre][0] > 0.1);
        assert_eq!(shade[centre],[0.;3]);
        assert!(clear[side][0] > 0.05);
        assert_eq!(shade[side],clear[side]);
    }

    #[test]
    fn spot_cone_point_distance_and_real_local_shadow_maps_control_scattering() {
        let f = FogOpts{density:0.2,..fog()};
        let cam = camera();
        let g = GBuffer::new(1,1,false);
        let pos = [0.,2.,-2.];
        let spot = |dir| LightIn::Spot{
            pos,dir,color:[1.,0.5,0.1],intensity:8.,inner_deg:23.,outer_deg:35.
        };
        let point = |y| LightIn::Point{pos:[0.,y,-2.],color:[1.,0.5,0.1],intensity:8.};
        let v = run(&f,&cam,&g,&[spot([0.,-1.,0.])],&[],[0.;3])[0];
        assert!(v[0] > 0.01 && v[0] > v[1]);
        assert_eq!(run(&f,&cam,&g,&[spot([0.,1.,0.])],&[],[0.;3])[0],[0.;3]);
        let near = run(&f,&cam,&g,&[point(2.)],&[],[0.;3])[0];
        let far = run(&f,&cam,&g,&[point(8.)],&[],[0.;3])[0];
        assert!(near[0] > 8.*far[0]);
        let verts = [[-1.,1.,-3.], [1.,1.,-3.], [1.,1.,-1.], [-1.,1.,-1.]];
        let idx = [0,1,2,0,2,3];
        let sm = LightShadow::Persp(build_persp_shadow(&verts,&idx,pos,[0.,-1.,0.],74.,64));
        let cube = LightShadow::Cube(build_cube_shadow(&verts,&idx,pos,48));
        assert_eq!(run(&f,&cam,&g,&[spot([0.,-1.,0.])],&[sm],[0.;3])[0],[0.;3]);
        assert_eq!(run(&f,&cam,&g,&[point(2.)],&[cube],[0.;3])[0],[0.;3]);
    }

    #[test]
    fn transparent_empty_plate_has_correct_alpha_and_straight_or_premult_color() {
        let f = fog();
        let cam = camera();
        let g = GBuffer::new(1,1,false);
        let basis = CamBasis::from_camera(&cam,1,1);
        let ls = [sun([0.,0.,-1.])];
        let s = run(&f,&cam,&g,&ls,&[],[0.;3])[0];
        // Tiny but nonzero coverage must not create 0 * infinity on unpremultiply.
        let (mut tiny,mut tiny_a) = ([[0.;3]],[0.;1]);
        apply_fog(&FogOpts{density:1e-40,..f}, &cam,&basis,&g,1,1,&[],&[],&mut tiny,&mut tiny_a,true);
        assert!(tiny_a[0] > 0.0 && tiny[0] == [0.;3]);
        for aa in [1,2,4] {
            let (mut rgb,mut a) = ([[0.;3]],[0.;1]);
            apply_fog_aa(&f,&cam,&basis,&g,1,1,&ls,&[],&mut rgb,&mut a,true,aa);
            close(a[0],1.-(-1.4f32).exp(),1e-6);
            for c in 0..3 {
                close(if aa == 1 {rgb[0][c]*a[0]} else {rgb[0][c]},s[c],1e-5);
            }
        }
    }

    #[test]
    fn selective_bloom_requires_visible_emission_not_bright_shading() {
        let (w,h) = (73,33);
        let (e,wht,near) = (16*w+18,16*w+60,16*w+23);
        let mut g = GBuffer::new(w,h,false);
        let mut lit = default_material();
        lit.base_color = [10.,10.,10.,1.];
        let mut emitter = default_material();
        emitter.emissive = [22.,0.,0.];
        let mats = [lit,emitter];
        let cam = camera();
        let mut original = vec![[0.;3];w*h];
        original[wht] = [64.;3]; // bright enough to seed stock all-HDR bloom
        g.object_id[wht] = 7;
        g.material_id[e] = 1;   // hidden emitter: no visible object yet
        let bloom = |g:&GBuffer, threshold:f32| {
            let mut c = original.clone();
            apply_emissive_bloom(1.,threshold,g,&mats,&[],&cam,w,h,&mut c);
            c
        };
        assert_eq!(bloom(&g,0.2),original);
        g.object_id[e] = 2;
        let halo = bloom(&g,0.2);
        assert!(halo[near][0] > 0.012);
        assert_eq!(halo[near][1..],[0.,0.]);
        assert!(halo[e][0] < 1. && halo[e][0] > halo[near][0]); // no source double-add
        assert_eq!(halo[wht],original[wht]);
        assert_eq!(halo[wht-1],original[wht-1]);
        assert_eq!(bloom(&g,32.),original);
        assert_eq!(bloom(&g,0.2),halo);
    }

    #[test]
    fn emission_map_source_attenuation_and_aa_width_are_not_screen_brightness() {
        let (w,h) = (19,15);
        let cam = camera();
        let mut emitter = default_material();
        emitter.emissive = [30.,20.,4.];
        let run = |aa:usize, m:&MatIn, fog:Option<&FogOpts>| {
            let (sw,sh) = (w*aa,h*aa);
            let mut g = GBuffer::new(sw,sh,false);
            for y in (7*aa)..(8*aa) {
                for x in (9*aa)..(10*aa) {
                    let i = y*sw+x;
                    g.object_id[i] = 1;
                    g.has_uv[i] = true;
                    let d = CamBasis::from_camera(&cam,sw,sh).ray_dir(
                        (x as f32 + 0.5)/sw as f32,(y as f32 + 0.5)/sh as f32);
                    g.world_pos[i] = scale(d, 5.);
                }
            }
            let prepared = PreparedMaterial::new(
                None,m.emissive_tex.as_ref(),None,None,0,MaterialTextureOptions::default()
            );
            let mut rgb = vec![[0.;3];sw*sh];
            apply_emissive_bloom_aa(1.,0.1,&g,std::slice::from_ref(m),&[prepared],&cam,sw,sh,&mut rgb,aa,fog);
            (0..w*h).map(|i| rgb[(i/w)*aa*sw + i%w*aa]).collect::<Vec<V>>()
        };
        let ref1 = run(1,&emitter,None);
        assert!(ref1[7*w+12][0] > 0.01);
        for aa in [2,4] {
            let hi = run(aa,&emitter,None);
            for (a,b) in ref1.iter().zip(hi) { for c in 0..3 {close(a[c],b[c],2e-5);} }
        }
        let thick = FogOpts{density:10.,..fog()};
        assert!(run(1,&emitter,Some(&thick)).iter().all(|v| *v == [0.;3]));
        emitter.emissive_tex = Some(TexIn{width:1,height:1,rgba:vec![0,0,0,255]});
        assert!(run(1,&emitter,None).iter().all(|v| *v == [0.;3]));
    }
}
