//! High-resolution analytic quad-sculpted human head and neck, 512x512 anatomical
//! facial albedo and ORM textures, and 3D sculpted eyebrows and curved eyelashes.

use crate::math::Vec3;
use crate::mesh::PolyMesh;
use sculta_tex::png_encode::encode_png_rgba8;
use smallvec::smallvec;
use std::f64::consts::PI;

const EYE_X: f64 = 0.0315;
const EYE_Y: f64 = -0.0635;
const EYE_Z: f64 = 0.0075;
const EYE_R: f64 = 0.0120;
const TEX_SIZE: usize = 512;

/// Parameters for [`generate_sculpted_head`].
#[derive(Debug, Clone)]
pub struct HeadSpec {
    /// Uniform head scale multiplier (default `1.0`, e.g. `height / 1.75 * head_scale`).
    pub scale: f64,
    /// World Z height of the head center (default `1.595`).
    pub head_z: f64,
    /// Base skin albedo RGB in `0..=1` (default `[0.78, 0.56, 0.44]`).
    pub skin_color: [f32; 3],
    /// Brow and lash hair RGB in `0..=1` (default `[0.14, 0.09, 0.06]`).
    pub hair_color: [f32; 3],
    /// Lip vermilion tint weight `0..=1` (default `0.45`).
    pub lip_tint: f32,
    /// Grid resolution preset: `0` = 96x64 (fast tests), `1` = 160x112 (renders).
    pub detail: usize,
    /// Deterministic seed for subtle skin mottling and hair-card variation.
    pub seed: u32,
}

impl Default for HeadSpec {
    fn default() -> Self {
        Self {
            scale: 1.0,
            head_z: 1.595,
            skin_color: [0.78, 0.56, 0.44],
            hair_color: [0.14, 0.09, 0.06],
            lip_tint: 0.45,
            detail: 1,
            seed: 1,
        }
    }
}

/// Output of [`generate_sculpted_head`].
#[derive(Debug, Clone)]
pub struct SculptedHead {
    /// Watertight CCW quad head+neck mesh, facing `-Y`, Z-up, tag `"head"`, UVs in `[0,1]^2`.
    pub head: PolyMesh,
    /// 3D tapered eyebrow hair-card tufts along the supraorbital arch.
    pub brows: PolyMesh,
    /// 3D curved upper and lower eyelash strips hugging the eyelid margins.
    pub lashes: PolyMesh,
    /// 512x512 RGBA8 anatomical facial albedo PNG.
    pub head_albedo_png: Vec<u8>,
    /// 512x512 RGBA8 ORM PNG (`R=AO`, `G=Roughness`, `B=0`, `A=255`).
    pub head_orm_png: Vec<u8>,
    pub head_center: [f64; 3],
    pub head_radius: f64,
    pub left_eye_pos: [f64; 3],
    pub right_eye_pos: [f64; 3],
    pub eye_radius: f64,
}

#[inline]
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

#[inline]
fn lerp3(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
}

#[inline]
fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    let denom = edge1 - edge0;
    if denom.abs() < 1e-12 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / denom).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn gauss1(x: f64, sigma: f64) -> f64 {
    let q = x / sigma;
    (-(q * q)).exp()
}

#[inline]
fn gauss2(x: f64, y: f64, sx: f64, sy: f64) -> f64 {
    let qx = x / sx;
    let qy = y / sy;
    (-(qx * qx + qy * qy)).exp()
}

#[inline]
fn warp_v(v: f64) -> f64 {
    // Strictly-increasing warp packing extra rings across the face band v in [0.22, 0.82].
    let raw = |t: f64| -> f64 {
        let s = (t - 0.52).clamp(-0.5, 0.5);
        t - 0.07 * (2.0 * PI * s).sin()
    };
    let r0 = raw(0.0);
    let r1 = raw(1.0);
    ((raw(v.clamp(0.0, 1.0)) - r0) / (r1 - r0)).clamp(0.0, 1.0)
}

#[inline]
fn z_brow_curve(ax: f64) -> f64 {
    0.0255 + 0.0065 * ((ax / 0.048).clamp(0.0, 1.0) * PI).sin()
}

#[inline]
fn eye_lid_bounds(ax: f64) -> (f64, f64, f64) {
    let u_e = (ax - EYE_X) / 0.0165;
    let uc = u_e.clamp(-1.0, 1.0);
    let arch = (1.0 - uc * uc).max(0.0);
    let z_up = EYE_Z + 0.0050 * arch.powf(0.74) + 0.0014 * uc;
    let z_lo = EYE_Z - 0.0040 * arch.powf(0.84) + 0.0016 * uc;
    (u_e, z_up, z_lo)
}

#[inline]
fn mouth_params(ax: f64) -> (f64, f64, f64, f64, f64, f64) {
    let u_m = ax / 0.0265;
    let u_mc = u_m.clamp(0.0, 1.0);
    let m_arch = (1.0 - u_mc * u_mc).max(0.0);
    let z_m = -0.0525 + 0.0016 * (u_m * u_m).min(1.5) - 0.0008 * (1.0 - (u_m * u_m).min(1.0));
    let cupid = 0.86
        + 0.16 * (-((u_mc - 0.24) / 0.18).powi(2)).exp()
        - 0.10 * (-(u_mc / 0.12).powi(2)).exp();
    let ul_h = 0.0082 * m_arch.powf(0.68) * cupid;
    let ll_h = 0.0102 * m_arch.powf(0.62);
    (u_m, u_mc, z_m, cupid, ul_h, ll_h)
}

/// Evaluate unscaled adult head+neck surface point in local metres centered at `(0, 0, 0)`,
/// facing `-Y`, Z-up, with seam at back `+Y` (`u = 0 / 1`).
fn eval_head_local(u: f64, v: f64) -> [f64; 3] {
    let v_w = warp_v(v);
    let theta = (u - 0.5) * 2.0 * PI;
    let ct = theta.cos();
    let st = theta.sin();
    let front_w = smoothstep(-0.15, 0.30, ct);

    // Head regime (v_w >= 0.14)
    let v_h = ((v_w - 0.14) / 0.86).clamp(0.0, 1.0);
    let phi = (-0.37 * PI + v_h * 0.87 * PI).min(0.5 * PI);
    let cp = phi.cos().max(0.0);
    let sp = phi.sin();

    let z_h = if sp >= 0.0 { 0.114 * sp } else { 0.116 * sp };

    let mut rx = 0.080
        - 0.004 * smoothstep(0.35, 0.85, sp) * front_w
        + 0.004 * gauss1(sp + 0.08, 0.18)
        - 0.004 * gauss2(theta.abs() - 0.90, sp - 0.25, 0.24, 0.18);
    rx *= 1.0 - 0.44 * smoothstep(-0.12, -0.88, sp) * (0.5 + 0.5 * front_w);
    rx += 0.006 * gauss2(theta.abs() - 1.15, sp + 0.52, 0.32, 0.16);

    let ry = if ct < 0.0 {
        0.102 * (1.0 + 0.06 * gauss1(sp - 0.18, 0.35))
    } else {
        let front_ry = 0.090 - 0.007 * smoothstep(0.48, 0.88, sp);
        // Forward mandibular/chin projection so chin aligns anatomically near the lower-lip plumb line.
        let chin_proj =
            1.0 + 0.24 * smoothstep(-0.25, -0.76, sp) * (1.0 - smoothstep(-0.80, -0.95, sp));
        // Submental undercut tucks crisply back toward the front of the neck without pinching to zero.
        let submental = 1.0 - 0.18 * smoothstep(-0.78, -0.92, sp);
        front_ry * chin_proj * submental
    };

    let cp_dome = if sp > 0.0 { cp.powf(0.76) } else { cp };
    let x_h = rx * cp_dome * st;
    let y_h = -ry * cp_dome * ct + 0.006 * (1.0 - sp.abs());

    // Neck regime (v_w <= 0.24)
    let neck_t = smoothstep(0.24, 0.12, v_w);
    let nt_down = ((0.24 - v_w) / 0.24).clamp(0.0, 1.0);
    let y_nc = 0.010;
    let z_n = -0.092 - 0.102 * nt_down;
    let neck_rx = 0.049 + 0.007 * smoothstep(0.06, 0.0, v_w);
    let neck_ry = 0.050 + 0.005 * smoothstep(0.06, 0.0, v_w);
    let mut x_n = neck_rx * st;
    let mut y_n = y_nc - neck_ry * ct;

    // Subtle sternocleidomastoid V-bands + suprasternal hollow at front lower neck.
    if ct > 0.0 {
        let scm_center = 0.016 + 0.024 * (1.0 - nt_down);
        let scm = gauss1(x_n.abs() - scm_center, 0.0075) * smoothstep(0.05, 0.35, nt_down);
        y_n -= 0.0022 * scm * smoothstep(0.0, 0.6, ct);
        let hollow = gauss2(x_n.abs(), nt_down - 0.82, 0.012, 0.14);
        y_n += 0.0038 * hollow * smoothstep(0.3, 0.85, ct);
        x_n *= 1.0 - 0.01 * hollow;
    }

    let p = lerp3([x_h, y_h, z_h], [x_n, y_n, z_n], neck_t);
    let mut x = p[0];
    let mut y = p[1];
    let mut z = p[2];

    let ax = x.abs();
    let fz = z;
    let x_sign = if x >= 0.0 { 1.0 } else { -1.0 };

    // Facial relief sculpt (front facing -Y: negative dy protrudes forward).
    let face_w = smoothstep(0.10, 0.55, ct) * (1.0 - neck_t);
    if face_w > 1e-5 {
        let mut dy = 0.0;
        let mut dz = 0.0;
        let mut dx_out = 0.0;

        // 1. Brow & glabella
        let z_brow = z_brow_curve(ax);
        dy -= 0.0080 * gauss1(fz - z_brow, 0.0095) * smoothstep(0.058, 0.042, ax);
        dy += 0.0022 * gauss2(ax, fz - 0.022, 0.007, 0.007);

        // 2. Orbital socket & almond eyelids
        dy += 0.0090 * gauss2(ax - EYE_X, fz - (EYE_Z + 0.001), 0.0185, 0.0145);
        let (u_e, z_up, z_lo) = eye_lid_bounds(ax);
        let open_w = smoothstep(1.06, 0.72, u_e.abs())
            * smoothstep(z_lo - 0.0024, z_lo + 0.0022, fz)
            * smoothstep(z_up + 0.0024, z_up - 0.0022, fz);
        dy -= 0.0095 * gauss1(fz - (z_up + 0.0028), 0.0034) * smoothstep(1.12, 0.78, u_e.abs());
        dy += 0.0038 * gauss1(fz - (z_up + 0.0066), 0.0020) * smoothstep(1.05, 0.70, u_e.abs());
        dy -= 0.0060 * gauss1(fz - (z_lo - 0.0024), 0.0028) * smoothstep(1.08, 0.75, u_e.abs());
        dy += 0.0018 * gauss1(fz - (z_lo - 0.0075), 0.0038) * smoothstep(1.05, 0.65, u_e.abs());

        // 3. Nose (nasion, dorsal bridge, tip lobule, alar wings, nostrils, columella)
        dy += 0.0025 * gauss2(ax, fz - 0.011, 0.0075, 0.0055);
        let t_n = ((0.012 - fz) / 0.0375).clamp(0.0, 1.0);
        let w_n = 0.0065 + 0.0045 * t_n;
        let prof = (1.0 - (ax / (w_n * 1.45)).powi(2)).max(0.0).powf(1.35);
        let env_n = smoothstep(0.017, 0.006, fz) * smoothstep(-0.034, -0.022, fz);
        dy -= (0.006 + 0.022 * t_n.powf(0.85)) * prof * env_n;

        dy -= 0.0105 * gauss2(ax, fz + 0.0255, 0.0088, 0.0072);
        dz -= 0.0025 * gauss2(ax, fz + 0.0265, 0.0085, 0.0065);
        dy -= 0.0110 * gauss2(ax - 0.0138, fz + 0.0285, 0.0062, 0.0052);
        dy += 0.0032 * gauss2(ax - 0.0195, fz + 0.0275, 0.0032, 0.0060);
        let nostril = gauss2(ax - 0.0080, fz + 0.0322, 0.0036, 0.0024);
        dy += 0.0085 * nostril;
        dz += 0.0025 * nostril;
        dy -= 0.0040 * gauss2(ax, fz + 0.0310, 0.0032, 0.0035);

        // 4. Philtrum, Cupid's bow lips, mouth cleft, chin & cheeks
        dy += 0.0024 * gauss2(ax, fz + 0.0395, 0.0032, 0.0055);
        dy -= 0.0014 * gauss2(ax - 0.0052, fz + 0.0395, 0.0024, 0.0055);

        let (u_m, _u_mc, z_m, _cupid, ul_h, ll_h) = mouth_params(ax);
        dy -= 0.0085 * gauss2(ax, fz + 0.054, 0.030, 0.022);
        if fz > z_m && fz < z_m + ul_h {
            let t = ((fz - z_m) / ul_h.max(1e-4)).clamp(0.0, 1.0);
            dy -= 0.0072 * (PI * t).sin().powf(0.75) * smoothstep(1.08, 0.85, u_m);
        }
        if fz < z_m && fz > z_m - ll_h {
            let t = ((z_m - fz) / ll_h.max(1e-4)).clamp(0.0, 1.0);
            dy -= 0.0082 * (PI * t).sin().powf(0.72) * smoothstep(1.05, 0.80, u_m);
        }
        dy += 0.0068 * gauss1(fz - z_m, 0.0017) * smoothstep(1.06, 0.88, u_m);
        dy += 0.0040 * gauss2(ax - 0.0265, fz - (z_m + 0.0005), 0.0042, 0.0038);

        dy += 0.0048 * gauss2(ax, fz + 0.0685, 0.018, 0.0065);
        dy -= 0.0075 * gauss2(ax, fz + 0.0855, 0.017, 0.012);
        dy -= 0.0055 * gauss2(ax - 0.048, fz + 0.009, 0.016, 0.013);
        dx_out += 0.0050 * gauss2(ax - 0.056, fz + 0.008, 0.018, 0.015);
        dy += 0.0032 * gauss2(ax - 0.043, fz + 0.048, 0.014, 0.016);

        y += face_w * dy;
        z += face_w * dz;
        x += face_w * x_sign * dx_out;

        // Smoothly recess the almond aperture behind the front of the eyeball.
        let eye_open = open_w * face_w;
        if eye_open > 1e-5 {
            y = lerp(y, EYE_Y + 0.002, eye_open);
        }
    }

    // 5. Outer ears (tucked elliptical silhouette with ~25 deg backward layback)
    let eu = (y - 0.014) / 0.014;
    let ev = (fz + 0.004) / 0.026;
    let er = (eu * eu + ev * ev).sqrt();
    let ear_env = (-(eu * eu + ev * ev) * 1.1).exp();
    let ear_mask = ear_env * smoothstep(0.65, 1.05, theta.abs()) * (1.0 - neck_t);
    if ear_mask > 1e-5 {
        // C-shaped helix rim wraps from top around back to earlobe.
        let c_arc = smoothstep(-0.35, 0.25, eu);
        let helix = gauss1(er - 0.78, 0.20) * c_arc;
        let concha = gauss2(eu + 0.08, ev + 0.04, 0.34, 0.36);
        let antihelix = gauss1(er - 0.44, 0.16) * smoothstep(-0.20, 0.35, eu);
        let lobe = gauss2(eu - 0.04, ev + 0.78, 0.34, 0.28);
        let ear_dx = 0.011 * helix - 0.005 * concha + 0.003 * antihelix + 0.006 * lobe;
        x += x_sign * ear_dx * ear_mask;
        y += 0.007 * helix * ear_mask;
    }

    [x, y, z]
}

#[inline]
fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

#[inline]
fn value_noise2(x: f64, y: f64, seed: u32) -> f64 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let fx = x - xi as f64;
    let fy = y - yi as f64;
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let h = |ix: i32, iy: i32| -> f64 {
        let k = (ix as u32).wrapping_mul(374_761_393)
            ^ (iy as u32).wrapping_mul(668_265_263)
            ^ seed.wrapping_mul(2_246_822_519);
        (hash_u32(k) as f64) / (u32::MAX as f64)
    };
    let a = lerp(h(xi, yi), h(xi + 1, yi), sx);
    let b = lerp(h(xi, yi + 1), h(xi + 1, yi + 1), sx);
    lerp(a, b, sy)
}

#[inline]
fn fbm2(x: f64, y: f64, seed: u32) -> f64 {
    let n1 = value_noise2(x, y, seed);
    let n2 = value_noise2(x * 2.03 + 7.1, y * 2.03 - 3.7, seed.wrapping_add(17));
    let n3 = value_noise2(x * 4.11 - 5.2, y * 4.11 + 9.4, seed.wrapping_add(53));
    (0.55 * n1 + 0.30 * n2 + 0.15 * n3) * 2.0 - 1.0
}

#[inline]
fn to_u8(v: f64) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Generate 512x512 RGBA8 anatomical facial albedo and ORM PNGs.
fn generate_head_textures(spec: &HeadSpec) -> Result<(Vec<u8>, Vec<u8>), String> {
    let mut albedo = Vec::with_capacity(TEX_SIZE * TEX_SIZE * 4);
    let mut orm = Vec::with_capacity(TEX_SIZE * TEX_SIZE * 4);

    let base_r = spec.skin_color[0].clamp(0.0, 1.0) as f64;
    let base_g = spec.skin_color[1].clamp(0.0, 1.0) as f64;
    let base_b = spec.skin_color[2].clamp(0.0, 1.0) as f64;
    let lip_w = spec.lip_tint.clamp(0.0, 1.0) as f64;
    let lip_r = base_r * 0.90 + 0.09;
    let lip_g = base_g * 0.62 + 0.03;
    let lip_b = base_b * 0.64 + 0.03;
    let hair_r = spec.hair_color[0].clamp(0.0, 1.0) as f64;
    let hair_g = spec.hair_color[1].clamp(0.0, 1.0) as f64;
    let hair_b = spec.hair_color[2].clamp(0.0, 1.0) as f64;

    for py in 0..TEX_SIZE {
        let v_elev = 1.0 - (py as f64 + 0.5) / TEX_SIZE as f64;
        let v_w = warp_v(v_elev);
        let neck_t = smoothstep(0.28, 0.14, v_w);

        for px in 0..TEX_SIZE {
            let u = (px as f64 + 0.5) / TEX_SIZE as f64;
            let theta = (u - 0.5) * 2.0 * PI;
            let ct = theta.cos();
            let at = theta.abs();
            let face_w = smoothstep(0.08, 0.52, ct) * (1.0 - neck_t);

            let p = eval_head_local(u, v_elev);
            let ax = p[0].abs();
            let fz = p[2];

            // Gentle multi-scale skin mottling (±2.5%)
            let mottle = 1.0 + 0.025 * fbm2(u * 26.0, v_elev * 22.0, spec.seed);
            let mut r = base_r * mottle;
            let mut g = base_g * mottle;
            let mut b = base_b * mottle;

            let mut ao = 1.0_f64;
            let mut rough = 0.48_f64;

            if face_w > 1e-4 {
                // Warm ochre forehead tint
                let forehead = smoothstep(0.025, 0.068, fz) * smoothstep(0.075, 0.020, ax) * face_w;
                r = lerp(r, r * 1.04 + 0.015, forehead * 0.45);
                g = lerp(g, g * 1.02 + 0.008, forehead * 0.45);
                b = lerp(b, b * 0.92, forehead * 0.45);

                // Rosy cheek and nose flush
                let cheek_flush = gauss2(ax - 0.044, fz + 0.012, 0.022, 0.017) * face_w;
                let nose_flush = gauss2(ax, fz + 0.024, 0.015, 0.013) * face_w;
                let flush = (cheek_flush * 0.55 + nose_flush * 0.45).clamp(0.0, 1.0);
                r = lerp(r, (base_r + 0.12).min(1.0), flush * 0.30);
                g = lerp(g, base_g * 0.88, flush * 0.30);
                b = lerp(b, base_b * 0.86, flush * 0.30);

                // Subtle cool under-eye shadow
                let (u_e, z_up, z_lo) = eye_lid_bounds(ax);
                let eye_band = smoothstep(1.12, 0.78, u_e.abs()) * face_w;
                let under_eye = gauss1(fz - (z_lo - 0.0065), 0.0042) * eye_band;
                r *= 1.0 - 0.09 * under_eye;
                g *= 1.0 - 0.08 * under_eye;
                b *= 1.0 - 0.03 * under_eye;

                // Upper lash-line dark tint & supratarsal crease shadow
                let lash_line = gauss1(fz - z_up, 0.0016) * smoothstep(1.02, 0.78, u_e.abs()) * face_w;
                let lash_mul = lerp(1.0, 0.46, lash_line);
                r *= lash_mul;
                g *= lash_mul;
                b *= lash_mul;
                ao *= lerp(1.0, 0.72, lash_line);

                let lid_crease = gauss1(fz - (z_up + 0.0068), 0.0022) * eye_band;
                let crease_mul = lerp(1.0, 0.80, lid_crease);
                r *= crease_mul;
                g *= crease_mul;
                b *= crease_mul;
                ao *= lerp(1.0, 0.82, lid_crease);

                // Eyelid roughness slightly smoother/shinier
                let lid_zone = smoothstep(0.011, 0.002, (fz - EYE_Z).abs()) * eye_band;
                rough = lerp(rough, 0.30, lid_zone * 0.85);

                // Subtle brow base shadow beneath 3D brow tufts
                let z_brow = z_brow_curve(ax);
                let brow_shadow = gauss1(fz - z_brow, 0.0046)
                    * smoothstep(0.008, 0.014, ax)
                    * smoothstep(0.056, 0.044, ax)
                    * face_w;
                r = lerp(r, hair_r, brow_shadow * 0.36);
                g = lerp(g, hair_g, brow_shadow * 0.36);
                b = lerp(b, hair_b, brow_shadow * 0.36);
                ao *= lerp(1.0, 0.86, brow_shadow);

                // Nostril occlusion
                let nostril = gauss2(ax - 0.0080, fz + 0.0322, 0.0038, 0.0026) * face_w;
                let nost_mul = lerp(1.0, 0.22, nostril);
                r *= nost_mul;
                g *= nost_mul;
                b *= nost_mul;
                ao *= lerp(1.0, 0.28, nostril);

                // Exact Cupid's bow lip vermilion mask & mouth crease
                let (u_m, _u_mc, z_m, _cupid, ul_h, ll_h) = mouth_params(ax);
                let mouth_x = smoothstep(1.06, 0.86, u_m) * face_w;
                let in_upper = if ul_h > 1e-4 {
                    smoothstep(z_m - 0.0010, z_m + 0.0008, fz)
                        * smoothstep(z_m + ul_h + 0.0008, z_m + ul_h - 0.0014, fz)
                } else {
                    0.0
                };
                let in_lower = if ll_h > 1e-4 {
                    smoothstep(z_m + 0.0010, z_m - 0.0008, fz)
                        * smoothstep(z_m - ll_h - 0.0008, z_m - ll_h + 0.0016, fz)
                } else {
                    0.0
                };
                let lip_mask = (in_upper.max(in_lower) * mouth_x).clamp(0.0, 1.0);
                let lip_blend = lip_mask * (0.55 + 0.45 * lip_w);
                r = lerp(r, lip_r, lip_blend);
                g = lerp(g, lip_g, lip_blend);
                b = lerp(b, lip_b, lip_blend);
                rough = lerp(rough, 0.24, lip_mask);

                let cleft = gauss1(fz - z_m, 0.0015) * mouth_x;
                let cleft_mul = lerp(1.0, 0.56, cleft);
                r *= cleft_mul;
                g *= cleft_mul;
                b *= cleft_mul;
                ao *= lerp(1.0, 0.45, cleft);

                // T-zone oil sheen (forehead center + nose bridge) and matte cheeks/jaw
                let t_zone = (gauss2(ax, fz - 0.048, 0.024, 0.022)
                    + gauss2(ax, fz + 0.008, 0.011, 0.028))
                .clamp(0.0, 1.0)
                    * face_w;
                rough = lerp(rough, 0.36, t_zone * 0.75);
                let cheek_jaw = (gauss2(ax - 0.046, fz + 0.036, 0.024, 0.028)).clamp(0.0, 1.0) * face_w;
                rough = lerp(rough, 0.50, cheek_jaw * 0.6);
            }

            // Ear flush and concha shadow
            let ear_zone = smoothstep(1.18, 1.32, at)
                * smoothstep(2.02, 1.88, at)
                * smoothstep(-0.034, -0.020, fz)
                * smoothstep(0.024, 0.014, fz)
                * (1.0 - neck_t);
            if ear_zone > 1e-4 {
                r = lerp(r, (base_r + 0.09).min(1.0), ear_zone * 0.22);
                g = lerp(g, base_g * 0.90, ear_zone * 0.22);
                b = lerp(b, base_b * 0.88, ear_zone * 0.22);
                let eu = (at - 1.60) / 0.34;
                let ev = (fz + 0.005) / 0.028;
                let concha = gauss2(eu + 0.08, ev + 0.05, 0.34, 0.38) * ear_zone;
                let concha_mul = lerp(1.0, 0.65, concha);
                r *= concha_mul;
                g *= concha_mul;
                b *= concha_mul;
                ao *= lerp(1.0, 0.55, concha);
            }

            // Submental under-chin shadow
            let submental_shadow = smoothstep(-0.082, -0.118, fz)
                * smoothstep(0.18, 0.30, v_w)
                * smoothstep(-0.15, 0.45, ct);
            let sub_mul = lerp(1.0, 0.80, submental_shadow);
            r *= sub_mul;
            g *= sub_mul;
            b *= sub_mul;
            ao *= lerp(1.0, 0.78, submental_shadow);

            albedo.push(to_u8(r));
            albedo.push(to_u8(g));
            albedo.push(to_u8(b));
            albedo.push(255);

            orm.push(to_u8(ao));
            orm.push(to_u8(rough));
            orm.push(0);
            orm.push(255);
        }
    }

    Ok((
        encode_png_rgba8(TEX_SIZE, TEX_SIZE, &albedo)?,
        encode_png_rgba8(TEX_SIZE, TEX_SIZE, &orm)?,
    ))
}

/// Find the closest front-surface point on `eval_head_local` for `(x_target, z_target)` by
/// a small fixed-point search in `(u, v)`.
fn sample_front_surface(x_target: f64, z_target: f64) -> [f64; 3] {
    let mut u = 0.5 + (x_target / 0.078).clamp(-0.9, 0.9).asin() / (2.0 * PI);
    let mut v = 0.5 + (z_target / 0.114).clamp(-0.9, 0.9).asin() / PI * 0.55;
    for _ in 0..8 {
        let p = eval_head_local(u, v);
        let dx = x_target - p[0];
        let dz = z_target - p[2];
        u = (u + dx / (0.078 * 2.0 * PI)).clamp(0.28, 0.72);
        v = (v + dz / 0.24).clamp(0.20, 0.88);
    }
    eval_head_local(u, v)
}

fn push_tapered_strip(
    mesh: &mut PolyMesh,
    pts: &[Vec3],
    side: Vec3,
    half_widths: &[f64],
    op_id: u32,
    tag: &str,
) {
    debug_assert!(pts.len() >= 2 && pts.len() == half_widths.len());
    let n = pts.len();
    let mut left_idx = Vec::with_capacity(n);
    let mut right_idx = Vec::with_capacity(n);
    for i in 0..n {
        let w = half_widths[i];
        left_idx.push(mesh.add_vert(pts[i] - side * w));
        right_idx.push(mesh.add_vert(pts[i] + side * w));
    }
    for i in 0..(n - 1) {
        let v0 = i as f32 / (n - 1) as f32;
        let v1 = (i + 1) as f32 / (n - 1) as f32;
        let fi = mesh.add_face(
            smallvec![left_idx[i], right_idx[i], right_idx[i + 1], left_idx[i + 1]],
            op_id,
            Some(tag),
        );
        mesh.faces[fi].uvs = vec![[0.0, v0], [1.0, v0], [1.0, v1], [0.0, v1]];
    }
}

/// Build 42 curved 3-segment tapered eyebrow hair-card tufts per side along the supraorbital arch.
fn build_brows(spec: &HeadSpec, op_id: u32) -> PolyMesh {
    let s = spec.scale;
    let hz = spec.head_z;
    let mut mesh = PolyMesh::new();
    mesh.smooth_angle_deg = Some(60.0);

    let count = 42usize;
    for side_sign in [-1.0_f64, 1.0_f64] {
        for i in 0..count {
            let t = i as f64 / (count - 1) as f64;
            let ax = lerp(0.011, 0.052, t);
            let z_base = z_brow_curve(ax);
            let jitter = ((hash_u32(spec.seed ^ ((i as u32).wrapping_mul(2654435761)) ^ if side_sign < 0.0 { 11 } else { 29 }) as f64)
                / (u32::MAX as f64)
                - 0.5)
                * 0.0022;
            let z0 = z_base + jitter;
            let x0 = side_sign * ax;
            let surf = sample_front_surface(x0, z0);
            let p0 = Vec3::new(surf[0] * s, (surf[1] - 0.0018) * s, hz + surf[2] * s);

            // Inner brow hairs angle upward; outer brow hairs sweep laterally to the tail.
            let angle_up = lerp(1.18, 0.12, t);
            let len = lerp(0.0068, 0.0048, t) * s;
            let w0 = lerp(0.0011, 0.00075, t) * s;

            let dir_x = side_sign * angle_up.cos();
            let dir_z = angle_up.sin();
            let tangent = Vec3::new(dir_x, -0.18, dir_z).normalized();
            let side = Vec3::new(-dir_z * side_sign, 0.0, dir_x * side_sign).normalized();

            let p1 = p0 + tangent * (len * 0.36) + Vec3::new(0.0, -0.0005 * s, 0.0002 * s);
            let p2 = p0 + tangent * (len * 0.72) + Vec3::new(side_sign * 0.0006 * s, -0.0003 * s, -0.0002 * s);
            let p3 = p0 + tangent * len + Vec3::new(side_sign * 0.0012 * s, 0.0002 * s, -0.0007 * s);

            push_tapered_strip(
                &mut mesh,
                &[p0, p1, p2, p3],
                side,
                &[w0, w0 * 0.78, w0 * 0.45, w0 * 0.12],
                op_id,
                "brows",
            );
        }
    }
    mesh
}

/// Build 26 curved upper and 16 shorter lower eyelash strips per eye hugging the eyelid margins.
fn build_lashes(spec: &HeadSpec, op_id: u32) -> PolyMesh {
    let s = spec.scale;
    let hz = spec.head_z;
    let mut mesh = PolyMesh::new();
    mesh.smooth_angle_deg = Some(60.0);

    let upper_count = 26usize;
    let lower_count = 16usize;

    for side_sign in [-1.0_f64, 1.0_f64] {
        // Upper lashes
        for i in 0..upper_count {
            let t = i as f64 / (upper_count - 1) as f64;
            let uc = lerp(-0.82, 0.92, t);
            let ax = EYE_X + uc * 0.0165;
            let (_, z_up, _) = eye_lid_bounds(ax);
            let x0 = side_sign * ax;
            let surf = sample_front_surface(x0, z_up + 0.0004);
            let dx_e = ax - EYE_X;
            let dz_e = z_up - EYE_Z;
            let eye_front_y = EYE_Y - (EYE_R * EYE_R - dx_e * dx_e - dz_e * dz_e).max(0.0).sqrt();
            let y0 = surf[1].min(eye_front_y) - 0.0008;
            let p0 = Vec3::new(x0 * s, y0 * s, hz + z_up * s);

            // Longer and more swept outward near the lateral canthus.
            let len = lerp(0.0038, 0.0074, t.powf(0.85)) * s;
            let fan_x = side_sign * lerp(-0.22, 0.46, t);
            let w0 = 0.00042 * s;
            let side = Vec3::new(0.85, 0.0, 0.52 * fan_x.signum()).normalized();

            let p1 = p0 + Vec3::new(fan_x * len * 0.25, -len * 0.42, len * 0.14);
            let p2 = p0 + Vec3::new(fan_x * len * 0.55, -len * 0.72, len * 0.44);
            let p3 = p0 + Vec3::new(fan_x * len * 0.85, -len * 0.84, len * 0.78);

            push_tapered_strip(
                &mut mesh,
                &[p0, p1, p2, p3],
                side,
                &[w0, w0 * 0.72, w0 * 0.40, w0 * 0.08],
                op_id,
                "lashes",
            );
        }

        // Lower lashes
        for i in 0..lower_count {
            let t = i as f64 / (lower_count - 1) as f64;
            let uc = lerp(-0.75, 0.88, t);
            let ax = EYE_X + uc * 0.0165;
            let (_, _, z_lo) = eye_lid_bounds(ax);
            let x0 = side_sign * ax;
            let surf = sample_front_surface(x0, z_lo - 0.0004);
            let dx_e = ax - EYE_X;
            let dz_e = z_lo - EYE_Z;
            let eye_front_y = EYE_Y - (EYE_R * EYE_R - dx_e * dx_e - dz_e * dz_e).max(0.0).sqrt();
            let y0 = surf[1].min(eye_front_y) - 0.0006;
            let p0 = Vec3::new(x0 * s, y0 * s, hz + z_lo * s);

            let len = lerp(0.0020, 0.0034, t) * s;
            let fan_x = side_sign * lerp(-0.14, 0.30, t);
            let w0 = 0.00030 * s;
            let side = Vec3::new(0.92, 0.0, 0.38 * fan_x.signum()).normalized();

            let p1 = p0 + Vec3::new(fan_x * len * 0.4, -len * 0.52, -len * 0.25);
            let p2 = p0 + Vec3::new(fan_x * len * 0.8, -len * 0.82, -len * 0.52);

            push_tapered_strip(
                &mut mesh,
                &[p0, p1, p2],
                side,
                &[w0, w0 * 0.55, w0 * 0.10],
                op_id,
                "lashes",
            );
        }
    }
    mesh
}

/// Generate a high-resolution watertight analytic quad-sculpted human head and neck along with
/// matching 512x512 albedo/ORM PNG textures, 3D eyebrow tufts, and curved eyelash strips.
pub fn generate_sculpted_head(spec: &HeadSpec, op_id: u32) -> Result<SculptedHead, String> {
    if !spec.scale.is_finite() || spec.scale <= 0.0 {
        return Err(format!(
            "generate_sculpted_head: scale must be finite and > 0 (got {})",
            spec.scale
        ));
    }
    if !spec.head_z.is_finite() {
        return Err(format!(
            "generate_sculpted_head: head_z must be finite (got {})",
            spec.head_z
        ));
    }

    let s = spec.scale;
    let hz = spec.head_z;
    let (nu, nv) = if spec.detail == 0 { (96usize, 64usize) } else { (160usize, 112usize) };

    let mut head = PolyMesh::new();
    head.smooth_angle_deg = Some(70.0);

    // Interior rings iv = 1..nv (row count = nv - 1).
    let ring_count = nv - 1;
    let mut ring_verts = vec![0usize; ring_count * nu];
    for iv in 1..nv {
        let v = iv as f64 / nv as f64;
        for iu in 0..nu {
            let u = iu as f64 / nu as f64;
            let p = eval_head_local(u, v);
            let idx = head.add_vert(Vec3::new(p[0] * s, p[1] * s, hz + p[2] * s));
            ring_verts[(iv - 1) * nu + iu] = idx;
        }
    }

    let bot_idx = head.add_vert(Vec3::new(0.0, 0.010 * s, hz - 0.194 * s));
    let top_idx = head.add_vert(Vec3::new(0.0, 0.0, hz + 0.114 * s));

    let ring = |iv: usize, iu: usize| -> usize { ring_verts[(iv - 1) * nu + iu] };

    // Bottom cap triangles (v = 0..1/nv -> v_uv = 0.0..1/nv)
    let v1_uv = (1.0 / nv as f64) as f32;
    for iu in 0..nu {
        let iu_next = (iu + 1) % nu;
        let u0 = iu as f64 / nu as f64;
        let u1 = if iu == nu - 1 { 1.0 } else { (iu + 1) as f64 / nu as f64 };
        let u_mid = 0.5 * (u0 + u1);
        let fi = head.add_face(
            smallvec![bot_idx, ring(1, iu_next), ring(1, iu)],
            op_id,
            Some("head"),
        );
        head.faces[fi].uvs = vec![
            [u_mid as f32, 0.0],
            [u1 as f32, v1_uv],
            [u0 as f32, v1_uv],
        ];
    }

    // Interior quads
    for iv in 1..(nv - 1) {
        let v0_uv = (iv as f64 / nv as f64) as f32;
        let v1_uv = ((iv + 1) as f64 / nv as f64) as f32;
        for iu in 0..nu {
            let iu_next = (iu + 1) % nu;
            let u0 = (iu as f64 / nu as f64) as f32;
            let u1 = (if iu == nu - 1 { 1.0 } else { (iu + 1) as f64 / nu as f64 }) as f32;
            let fi = head.add_face(
                smallvec![
                    ring(iv, iu),
                    ring(iv, iu_next),
                    ring(iv + 1, iu_next),
                    ring(iv + 1, iu)
                ],
                op_id,
                Some("head"),
            );
            head.faces[fi].uvs = vec![[u0, v0_uv], [u1, v0_uv], [u1, v1_uv], [u0, v1_uv]];
        }
    }

    // Top cap triangles (v = (nv-1)/nv..1 -> v_uv = (nv-1)/nv..1.0)
    let vt_uv = ((nv - 1) as f64 / nv as f64) as f32;
    for iu in 0..nu {
        let iu_next = (iu + 1) % nu;
        let u0 = iu as f64 / nu as f64;
        let u1 = if iu == nu - 1 { 1.0 } else { (iu + 1) as f64 / nu as f64 };
        let u_mid = 0.5 * (u0 + u1);
        let fi = head.add_face(
            smallvec![ring(nv - 1, iu), ring(nv - 1, iu_next), top_idx],
            op_id,
            Some("head"),
        );
        head.faces[fi].uvs = vec![
            [u0 as f32, vt_uv],
            [u1 as f32, vt_uv],
            [u_mid as f32, 1.0],
        ];
    }

    head.ensure_outward_winding();

    let (head_albedo_png, head_orm_png) = generate_head_textures(spec)?;
    let brows = build_brows(spec, op_id);
    let lashes = build_lashes(spec, op_id);

    Ok(SculptedHead {
        head,
        brows,
        lashes,
        head_albedo_png,
        head_orm_png,
        head_center: [0.0, 0.006 * s, hz],
        head_radius: 0.098 * s,
        left_eye_pos: [-EYE_X * s, EYE_Y * s, hz + EYE_Z * s],
        right_eye_pos: [EYE_X * s, EYE_Y * s, hz + EYE_Z * s],
        eye_radius: EYE_R * s,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::invariants::MeshInvariants;

    #[test]
    fn sculpted_head_is_watertight_with_valid_face_maps_and_landmarks() {
        let mut spec = HeadSpec::default();
        spec.detail = 0;
        let out = generate_sculpted_head(&spec, 1).expect("sculpted head should succeed");

        let inv = MeshInvariants::compute(&out.head);
        assert!(inv.watertight, "head mesh must be watertight");
        assert!(inv.consistent_winding, "head mesh winding must be consistent");
        assert_eq!(inv.non_manifold_edges, 0, "head mesh must have 0 non-manifold edges");

        assert!(out.head.faces.iter().all(|f| {
            f.uvs.len() == f.verts.len()
                && f.uvs
                    .iter()
                    .all(|uv| uv[0].is_finite() && uv[1].is_finite() && (0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]))
        }));

        let min_y = out.head.verts.iter().map(|v| v.y).fold(f64::INFINITY, f64::min);
        assert!(
            out.left_eye_pos[1] - min_y >= 0.025,
            "nose tip ({min_y}) should protrude >= 0.025m ahead of left eye ({})",
            out.left_eye_pos[1]
        );

        assert!(out.brows.faces.len() >= 80, "expected >= 80 brow faces, got {}", out.brows.faces.len());
        assert!(out.lashes.faces.len() >= 40, "expected >= 40 lash faces, got {}", out.lashes.faces.len());

        let png_magic = [137u8, 80, 78, 71, 13, 10, 26, 10];
        assert!(out.head_albedo_png.starts_with(&png_magic), "albedo PNG header invalid");
        assert!(out.head_orm_png.starts_with(&png_magic), "ORM PNG header invalid");
    }
}
