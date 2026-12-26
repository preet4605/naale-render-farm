//! HDRI CDF environment and AreaDisk/Spot/Point/Sun/Emissive light sampling (Step 108).
//!
//! Self-contained: no imports from the other path-tracer modules.

use std::f32::consts::PI;

#[inline]
fn luminance(rgb: [f32; 3]) -> f32 {
    (0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]).max(0.0)
}

#[inline]
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
fn length(v: [f32; 3]) -> f32 {
    dot(v, v).sqrt()
}

#[inline]
fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = length(v);
    if len.is_finite() && len > 1e-8 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0, 1.0, 0.0]
    }
}

#[inline]
fn scale3(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

#[inline]
fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let d = e1 - e0;
    if !d.is_finite() || d.abs() < 1e-8 {
        return if x >= e1 { 1.0 } else { 0.0 };
    }
    let t = ((x - e0) / d).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Y rotation around the `+Y` axis, matching the renderer's Y-up convention.
#[inline]
fn rotate_y(v: [f32; 3], angle: f32) -> [f32; 3] {
    let (s, c) = angle.sin_cos();
    [v[0] * c + v[2] * s, v[1], -v[0] * s + v[2] * c]
}

/// Orthonormal tangent frame around a unit normal `n`.
fn ortho_basis(n: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let helper = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let t1 = normalize(cross(helper, n));
    let t2 = cross(n, t1);
    (t1, t2)
}

/// First index `i` whose cumulative value is `> u`, clamped to the slice.
fn cdf_index(cdf: &[f32], u: f32) -> usize {
    if cdf.is_empty() {
        return 0;
    }
    let mut lo = 0usize;
    let mut hi = cdf.len() - 1;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if cdf[mid] <= u {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo.min(cdf.len() - 1)
}

/// Equirectangular HDRI environment with 2D (marginal x conditional) CDF importance sampling.
#[derive(Debug, Clone)]
pub struct HdriEnv {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<[f32; 3]>,
    pub light_strength: f32,
    pub camera_strength: f32,
    pub rotation_rad: f32,
    marginal_cdf: Vec<f32>,
    conditional_cdf: Vec<f32>,
    total_weight: f32,
}

impl HdriEnv {
    /// Builds row-wise conditional CDFs and a marginal CDF weighted by
    /// `luminance(rgb) * sin(theta)` with `theta = (y + 0.5) * PI / height`.
    /// Safe against all-black HDRIs (falls back to a uniform distribution).
    pub fn build(
        width: usize,
        height: usize,
        rgb: Vec<[f32; 3]>,
        light_strength: f32,
        camera_strength: f32,
        rotation_rad: f32,
    ) -> Self {
        let texel_count = width.saturating_mul(height);
        let mut pixels = rgb;
        if pixels.len() < texel_count {
            pixels.resize(texel_count, [0.0; 3]);
        } else if pixels.len() > texel_count {
            pixels.truncate(texel_count);
        }

        let mut marginal_cdf = vec![0.0_f32; height];
        let mut conditional_cdf = vec![0.0_f32; texel_count];
        let mut total = 0.0_f32;

        if width > 0 && height > 0 {
            let mut row_weights = vec![0.0_f32; height];
            for y in 0..height {
                let theta = (y as f32 + 0.5) * PI / height as f32;
                let sin_theta = theta.sin().max(0.0);
                let base = y * width;
                let mut row_sum = 0.0_f32;
                for x in 0..width {
                    let w = luminance(pixels[base + x]) * sin_theta;
                    let w = if w.is_finite() { w } else { 0.0 };
                    row_sum += w;
                    conditional_cdf[base + x] = row_sum;
                }
                if row_sum > 0.0 {
                    let inv = 1.0 / row_sum;
                    for x in 0..width {
                        conditional_cdf[base + x] *= inv;
                    }
                }
                row_weights[y] = row_sum;
                total += row_sum;
            }

            if total.is_finite() && total > 0.0 {
                let mut acc = 0.0_f32;
                for y in 0..height {
                    acc += row_weights[y];
                    marginal_cdf[y] = acc / total;
                }
                if let Some(last) = marginal_cdf.last_mut() {
                    *last = 1.0;
                }
            } else {
                // All-black or degenerate HDRI: uniform fallback.
                total = 0.0;
                let inv_h = 1.0 / height as f32;
                for y in 0..height {
                    marginal_cdf[y] = (y as f32 + 1.0) * inv_h;
                }
                let inv_w = 1.0 / width as f32;
                for y in 0..height {
                    let base = y * width;
                    for x in 0..width {
                        conditional_cdf[base + x] = (x as f32 + 1.0) * inv_w;
                    }
                }
            }
        }

        Self {
            width,
            height,
            rgb: pixels,
            light_strength,
            camera_strength,
            rotation_rad,
            marginal_cdf,
            conditional_cdf,
            total_weight: if total.is_finite() { total.max(0.0) } else { 0.0 },
        }
    }

    /// Bilinear equirectangular lookup, applying `rotation_rad` around `+Y`.
    /// Multiplied by `camera_strength` for camera rays, `light_strength` otherwise.
    pub fn eval(&self, dir: [f32; 3], is_camera_ray: bool) -> [f32; 3] {
        if self.width == 0 || self.height == 0 || self.rgb.is_empty() {
            return [0.0; 3];
        }
        let d = normalize(dir);
        let local = rotate_y(d, -self.rotation_rad);
        let theta = local[1].clamp(-1.0, 1.0).acos();
        let phi = local[2].atan2(local[0]);

        let u = (phi + PI) / (2.0 * PI) * self.width as f32 - 0.5;
        let v = theta / PI * self.height as f32 - 0.5;

        let x0_floor = u.floor();
        let y0_floor = v.floor();
        let fx = u - x0_floor;
        let fy = v - y0_floor;

        let w = self.width;
        let h = self.height;
        let x0 = (x0_floor as i64).rem_euclid(w as i64) as usize;
        let x1 = (x0 + 1) % w;
        let y0 = (y0_floor as i64).clamp(0, h as i64 - 1) as usize;
        let y1 = (y0_floor as i64 + 1).clamp(0, h as i64 - 1) as usize;

        let c00 = self.rgb[y0 * w + x0];
        let c10 = self.rgb[y0 * w + x1];
        let c01 = self.rgb[y1 * w + x0];
        let c11 = self.rgb[y1 * w + x1];

        let mut out = [0.0_f32; 3];
        for c in 0..3 {
            let top = c00[c] * (1.0 - fx) + c10[c] * fx;
            let bot = c01[c] * (1.0 - fx) + c11[c] * fx;
            out[c] = top * (1.0 - fy) + bot * fy;
        }
        let strength = if is_camera_ray {
            self.camera_strength
        } else {
            self.light_strength
        };
        scale3(out, strength)
    }

    /// Samples a direction from the 2D CDF. Returns `(dir, radiance_for_light, pdf_solid_angle)`.
    pub fn sample(&self, u: [f32; 2]) -> ([f32; 3], [f32; 3], f32) {
        if self.width == 0 || self.height == 0 || self.marginal_cdf.is_empty() {
            return ([0.0, 1.0, 0.0], [0.0; 3], 0.0);
        }
        let u1 = if u[0].is_finite() {
            u[0].clamp(0.0, 0.999_999)
        } else {
            0.0
        };
        let u2 = if u[1].is_finite() {
            u[1].clamp(0.0, 0.999_999)
        } else {
            0.0
        };

        let y = cdf_index(&self.marginal_cdf, u1).min(self.height - 1);
        let base = y * self.width;
        let row = &self.conditional_cdf[base..base + self.width];
        let x = cdf_index(row, u2).min(self.width - 1);

        let theta = (y as f32 + 0.5) * PI / self.height as f32;
        let phi = (x as f32 + 0.5) * 2.0 * PI / self.width as f32 - PI;
        let sin_theta = theta.sin();
        let local = [
            sin_theta * phi.cos(),
            theta.cos(),
            sin_theta * phi.sin(),
        ];
        let dir = normalize(rotate_y(local, self.rotation_rad));

        let rgb = self.rgb[base + x];
        let radiance = scale3(rgb, self.light_strength);

        if self.total_weight <= 0.0 {
            return (dir, radiance, 0.0);
        }
        let w = luminance(rgb) * sin_theta.max(0.0);
        let denom = 2.0 * PI * PI * sin_theta.max(1e-8) * self.total_weight;
        let pdf = if denom > 0.0 {
            w * self.width as f32 * self.height as f32 / denom
        } else {
            0.0
        };
        let pdf = if pdf.is_finite() { pdf.max(0.0) } else { 0.0 };
        (dir, radiance, pdf)
    }

    /// Solid-angle PDF for direction `dir`.
    pub fn pdf(&self, dir: [f32; 3]) -> f32 {
        if self.width == 0 || self.height == 0 || self.total_weight <= 0.0 {
            return 0.0;
        }
        let d = normalize(dir);
        let local = rotate_y(d, -self.rotation_rad);
        let theta = local[1].clamp(-1.0, 1.0).acos();
        let sin_theta = theta.sin().max(1e-8);
        let phi = local[2].atan2(local[0]);

        let w = self.width;
        let h = self.height;
        let x_f = (phi + PI) / (2.0 * PI) * w as f32;
        let y_f = theta / PI * h as f32;
        let x = (x_f.floor() as i64).rem_euclid(w as i64) as usize;
        let y = (y_f.floor() as i64).clamp(0, h as i64 - 1) as usize;

        let theta_pix = (y as f32 + 0.5) * PI / h as f32;
        let weight = luminance(self.rgb[y * w + x]) * theta_pix.sin().max(0.0);
        let pdf = weight * w as f32 * h as f32 / (2.0 * PI * PI * sin_theta * self.total_weight);
        if pdf.is_finite() {
            pdf.max(0.0)
        } else {
            0.0
        }
    }
}

/// A path-tracing light source.
#[derive(Debug, Clone)]
pub enum PtLight {
    /// Directional/soft sun. A soft cone when `angular_radius_rad > 0`, else delta.
    Sun {
        dir: [f32; 3],
        color: [f32; 3],
        intensity: f32,
        angular_radius_rad: f32,
    },
    /// Point light, or sphere area light when `radius > 0` (delta otherwise).
    Point {
        pos: [f32; 3],
        color: [f32; 3],
        intensity: f32,
        radius: f32,
    },
    /// Spot light with smooth inner/outer cone attenuation.
    Spot {
        pos: [f32; 3],
        dir: [f32; 3],
        color: [f32; 3],
        intensity: f32,
        inner_cos: f32,
        outer_cos: f32,
        radius: f32,
    },
    /// Uniform disk emitter with cosine emission and a smooth spread cutoff.
    AreaDisk {
        pos: [f32; 3],
        dir: [f32; 3],
        color: [f32; 3],
        intensity: f32,
        radius: f32,
        spread_cos: f32,
        visible_camera: bool,
    },
    /// Uniformly sampled emissive triangle.
    EmissiveTri {
        p0: [f32; 3],
        p1: [f32; 3],
        p2: [f32; 3],
        emission: [f32; 3],
    },
}

fn light_power_weight(light: &PtLight) -> f32 {
    let raw = match light {
        PtLight::Sun {
            color,
            intensity,
            ..
        } => luminance(*color) * intensity.abs() * 4.0 * PI,
        PtLight::Point {
            color,
            intensity,
            radius,
            ..
        } => {
            let geom = if *radius > 0.0 {
                4.0 * PI * radius * radius
            } else {
                1.0
            };
            luminance(*color) * intensity.abs() * geom
        }
        PtLight::Spot {
            color,
            intensity,
            inner_cos,
            outer_cos,
            radius,
            ..
        } => {
            let cone = (1.0 - outer_cos.min(*inner_cos)).clamp(0.05, 2.0);
            let geom = if *radius > 0.0 {
                PI * radius * radius * cone
            } else {
                cone
            };
            luminance(*color) * intensity.abs() * geom
        }
        PtLight::AreaDisk {
            color,
            intensity,
            radius,
            ..
        } => luminance(*color) * intensity.abs() * PI * radius * radius,
        PtLight::EmissiveTri {
            p0,
            p1,
            p2,
            emission,
        } => {
            let area = 0.5 * length(cross(sub3(*p1, *p0), sub3(*p2, *p0)));
            luminance(*emission) * area * PI
        }
    };
    if raw.is_finite() && raw > 1e-12 {
        raw
    } else {
        1e-12
    }
}

fn sample_sun(
    hit_pos: [f32; 3],
    dir: [f32; 3],
    color: [f32; 3],
    intensity: f32,
    angular_radius: f32,
    u: [f32; 2],
) -> Option<LightSample> {
    let axis = normalize(dir);
    let rgb = scale3(color, intensity);
    if angular_radius > 0.0 {
        let alpha = angular_radius.min(PI - 1e-4).max(1e-6);
        let (t1, t2) = ortho_basis(axis);
        let cos_max = alpha.cos();
        let u1 = u[0].clamp(0.0, 0.999_999);
        let u2 = u[1].clamp(0.0, 0.999_999);
        let cos_t = 1.0 - u1 * (1.0 - cos_max);
        let sin_t = (1.0 - cos_t * cos_t).max(0.0).sqrt();
        let phi = 2.0 * PI * u2;
        let wi = normalize(add3(
            scale3(axis, cos_t),
            add3(scale3(t1, sin_t * phi.cos()), scale3(t2, sin_t * phi.sin())),
        ));
        let solid = 2.0 * PI * (1.0 - cos_max).max(1e-12);
        let pdf = 1.0 / solid;
        let dist = 1e9_f32;
        let _ = hit_pos;
        // `intensity` is total directional irradiance E (matching the delta sun branch);
        // distributing E uniformly over the disk of solid angle `solid` gives radiance L = E * pdf.
        Some(LightSample {
            wi,
            dist,
            radiance: scale3(rgb, pdf),
            pdf,
            is_delta: false,
        })
    } else {
        Some(LightSample {
            wi: axis,
            dist: 1e9_f32,
            radiance: rgb,
            pdf: 1.0,
            is_delta: true,
        })
    }
}

fn sample_point(
    hit_pos: [f32; 3],
    pos: [f32; 3],
    color: [f32; 3],
    intensity: f32,
    radius: f32,
    u: [f32; 2],
) -> Option<LightSample> {
    if radius > 0.0 {
        let u1 = u[0].clamp(0.0, 0.999_999);
        let u2 = u[1].clamp(0.0, 0.999_999);
        let z = 1.0 - 2.0 * u1;
        let r_xy = (1.0 - z * z).max(0.0).sqrt();
        let phi = 2.0 * PI * u2;
        let normal = [r_xy * phi.cos(), z, r_xy * phi.sin()];
        let p = add3(pos, scale3(normal, radius));
        let delta = sub3(p, hit_pos);
        let dist = length(delta);
        if !dist.is_finite() || dist <= 1e-6 {
            return None;
        }
        let wi = scale3(delta, 1.0 / dist);
        let cos_light = dot(normal, scale3(wi, -1.0));
        if cos_light <= 1e-5 {
            return None;
        }
        let area = 4.0 * PI * radius * radius;
        let pdf = dist * dist / (area * cos_light);
        Some(LightSample {
            wi,
            dist,
            radiance: scale3(color, intensity),
            pdf,
            is_delta: false,
        })
    } else {
        let delta = sub3(pos, hit_pos);
        let dist = length(delta);
        if !dist.is_finite() || dist <= 1e-6 {
            return None;
        }
        let wi = scale3(delta, 1.0 / dist);
        let radiance = scale3(color, intensity / (dist * dist));
        Some(LightSample {
            wi,
            dist,
            radiance,
            pdf: 1.0,
            is_delta: true,
        })
    }
}

fn sample_spot(
    hit_pos: [f32; 3],
    pos: [f32; 3],
    dir: [f32; 3],
    color: [f32; 3],
    intensity: f32,
    inner_cos: f32,
    outer_cos: f32,
    radius: f32,
    u: [f32; 2],
) -> Option<LightSample> {
    let axis = normalize(dir);
    let mut light_point = pos;
    let mut is_delta = true;
    let mut pdf_area_factor = 0.0_f32;

    if radius > 0.0 {
        is_delta = false;
        let (t1, t2) = ortho_basis(axis);
        let u1 = u[0].clamp(0.0, 0.999_999);
        let u2 = u[1].clamp(0.0, 0.999_999);
        let r = radius * u1.sqrt();
        let phi = 2.0 * PI * u2;
        light_point = add3(
            pos,
            add3(scale3(t1, r * phi.cos()), scale3(t2, r * phi.sin())),
        );
        pdf_area_factor = PI * radius * radius;
    }

    let delta = sub3(light_point, hit_pos);
    let dist = length(delta);
    if !dist.is_finite() || dist <= 1e-6 {
        return None;
    }
    let wi = scale3(delta, 1.0 / dist);
    let cos_angle = dot(axis, scale3(wi, -1.0));
    let atten = smoothstep(outer_cos, inner_cos, cos_angle);
    if atten <= 0.0 {
        return Some(LightSample {
            wi,
            dist,
            radiance: [0.0; 3],
            pdf: if is_delta { 1.0 } else { 0.0 },
            is_delta,
        });
    }
    let base = scale3(color, intensity * atten);
    if is_delta {
        Some(LightSample {
            wi,
            dist,
            radiance: scale3(base, 1.0 / (dist * dist)),
            pdf: 1.0,
            is_delta: true,
        })
    } else {
        let cos_light = cos_angle;
        if cos_light <= 1e-5 {
            return Some(LightSample {
                wi,
                dist,
                radiance: [0.0; 3],
                pdf: 0.0,
                is_delta: false,
            });
        }
        let pdf = dist * dist / (pdf_area_factor * cos_light);
        Some(LightSample {
            wi,
            dist,
            radiance: base,
            pdf,
            is_delta: false,
        })
    }
}

fn sample_area_disk(
    hit_pos: [f32; 3],
    pos: [f32; 3],
    dir: [f32; 3],
    color: [f32; 3],
    intensity: f32,
    radius: f32,
    spread_cos: f32,
    u: [f32; 2],
) -> Option<LightSample> {
    if radius <= 0.0 {
        return None;
    }
    let normal = normalize(dir);
    let (t1, t2) = ortho_basis(normal);
    let u1 = u[0].clamp(0.0, 0.999_999);
    let u2 = u[1].clamp(0.0, 0.999_999);
    let r = radius * u1.sqrt();
    let phi = 2.0 * PI * u2;
    let p = add3(
        pos,
        add3(scale3(t1, r * phi.cos()), scale3(t2, r * phi.sin())),
    );
    let delta = sub3(p, hit_pos);
    let dist = length(delta);
    if !dist.is_finite() || dist <= 1e-6 {
        return None;
    }
    let wi = scale3(delta, 1.0 / dist);
    let cos_light = dot(normal, scale3(wi, -1.0));
    if cos_light <= 1e-6 {
        return None;
    }
    let area = PI * radius * radius;
    let pdf = dist * dist / (area * cos_light);

    // Cosine emission with a smooth spread cutoff (Blender AREA DISK spread).
    let spread = if spread_cos <= -1.0 {
        1.0
    } else if cos_light < spread_cos {
        0.0
    } else {
        smoothstep(spread_cos, 1.0, cos_light)
    };
    let emission = if spread > 0.0 {
        scale3(color, intensity * cos_light * spread)
    } else {
        [0.0; 3]
    };
    Some(LightSample {
        wi,
        dist,
        radiance: emission,
        pdf,
        is_delta: false,
    })
}

fn sample_emissive_tri(
    hit_pos: [f32; 3],
    p0: [f32; 3],
    p1: [f32; 3],
    p2: [f32; 3],
    emission: [f32; 3],
    u: [f32; 2],
) -> Option<LightSample> {
    let e1 = sub3(p1, p0);
    let e2 = sub3(p2, p0);
    let n_cross = cross(e1, e2);
    let double_area = length(n_cross);
    if !double_area.is_finite() || double_area <= 1e-10 {
        return None;
    }
    let area = 0.5 * double_area;
    let normal = scale3(n_cross, 1.0 / double_area);

    let u1 = u[0].clamp(0.0, 0.999_999);
    let u2 = u[1].clamp(0.0, 0.999_999);
    let sqrt_u1 = u1.sqrt();
    let b1 = 1.0 - sqrt_u1;
    let b2 = sqrt_u1 * u2;
    let p = add3(p0, add3(scale3(e1, b1), scale3(e2, b2)));

    let delta = sub3(p, hit_pos);
    let dist = length(delta);
    if !dist.is_finite() || dist <= 1e-6 {
        return None;
    }
    let wi = scale3(delta, 1.0 / dist);
    let cos_light = dot(normal, scale3(wi, -1.0));
    if cos_light <= 1e-6 {
        return None;
    }
    let pdf = dist * dist / (area * cos_light);
    Some(LightSample {
        wi,
        dist,
        radiance: emission,
        pdf,
        is_delta: false,
    })
}

/// Result of sampling one light source.
#[derive(Debug, Clone, Copy)]
pub struct LightSample {
    pub wi: [f32; 3],
    pub dist: f32,
    pub radiance: [f32; 3],
    pub pdf: f32,
    pub is_delta: bool,
}

/// Importance-sampling light selector weighted by estimated light power.
#[derive(Debug, Clone, Default)]
pub struct LightSampler {
    pub lights: Vec<PtLight>,
    cdf: Vec<f32>,
    weights: Vec<f32>,
    total_weight: f32,
}

impl LightSampler {
    /// Builds power-weighted selection CDFs so bright lamps/windows are sampled more often.
    pub fn build(lights: Vec<PtLight>) -> Self {
        let n = lights.len();
        let mut weights = Vec::with_capacity(n);
        let mut total = 0.0_f32;
        for light in &lights {
            let w = light_power_weight(light);
            weights.push(w);
            total += w;
        }
        let mut cdf = vec![0.0_f32; n];
        if total > 0.0 && total.is_finite() {
            let mut acc = 0.0_f32;
            for (i, w) in weights.iter().enumerate() {
                acc += *w;
                cdf[i] = acc / total;
            }
            if let Some(last) = cdf.last_mut() {
                *last = 1.0;
            }
        }
        Self {
            lights,
            cdf,
            weights,
            total_weight: if total.is_finite() { total.max(0.0) } else { 0.0 },
        }
    }

    pub fn is_empty(&self) -> bool {
        self.lights.is_empty() || self.cdf.is_empty()
    }

    /// Samples one power-selected light, multiplying its PDF by the discrete selection probability.
    pub fn sample(
        &self,
        hit_pos: [f32; 3],
        u_pick: f32,
        u_pos: [f32; 2],
    ) -> Option<LightSample> {
        if self.is_empty() || self.total_weight <= 0.0 {
            return None;
        }
        let up = if u_pick.is_finite() {
            u_pick.clamp(0.0, 0.999_999)
        } else {
            0.0
        };
        let idx = cdf_index(&self.cdf, up).min(self.lights.len() - 1);
        let mut sample = match &self.lights[idx] {
            PtLight::Sun {
                dir,
                color,
                intensity,
                angular_radius_rad,
            } => sample_sun(
                hit_pos,
                *dir,
                *color,
                *intensity,
                *angular_radius_rad,
                u_pos,
            )?,
            PtLight::Point {
                pos,
                color,
                intensity,
                radius,
            } => sample_point(hit_pos, *pos, *color, *intensity, *radius, u_pos)?,
            PtLight::Spot {
                pos,
                dir,
                color,
                intensity,
                inner_cos,
                outer_cos,
                radius,
            } => sample_spot(
                hit_pos,
                *pos,
                *dir,
                *color,
                *intensity,
                *inner_cos,
                *outer_cos,
                *radius,
                u_pos,
            )?,
            PtLight::AreaDisk {
                pos,
                dir,
                color,
                intensity,
                radius,
                spread_cos,
                visible_camera: _,
            } => sample_area_disk(
                hit_pos,
                *pos,
                *dir,
                *color,
                *intensity,
                *radius,
                *spread_cos,
                u_pos,
            )?,
            PtLight::EmissiveTri {
                p0,
                p1,
                p2,
                emission,
            } => sample_emissive_tri(hit_pos, *p0, *p1, *p2, *emission, u_pos)?,
        };
        let w = self.weights.get(idx).copied().unwrap_or(0.0);
        let p_sel = if self.total_weight > 0.0 {
            w / self.total_weight
        } else {
            0.0
        };
        sample.pdf *= p_sel;
        Some(sample)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lcg(state: &mut u64) -> f32 {
        *state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((*state >> 40) as f32) / ((1u64 << 24) as f32)
    }

    #[test]
    fn hdri_cdf_samples_bright_hotspot_preferentially() {
        let w = 64usize;
        let h = 32usize;
        let mut rgb = vec![[0.0_f32; 3]; w * h];
        let hx = 20usize;
        let hy = 8usize;
        rgb[hy * w + hx] = [1000.0, 1000.0, 1000.0];
        let env = HdriEnv::build(w, h, rgb, 1.0, 1.0, 0.0);

        let mut rng = 12345u64;
        let mut hot = 0usize;
        let total = 500usize;
        for _ in 0..total {
            let u = [lcg(&mut rng), lcg(&mut rng)];
            let (dir, rad, pdf) = env.sample(u);
            assert!(dir[0].is_finite() && dir[1].is_finite() && dir[2].is_finite());
            assert!(pdf.is_finite() && pdf >= 0.0);
            if luminance(rad) > 500.0 {
                hot += 1;
            }
        }
        assert!(
            hot > total * 9 / 10,
            "expected most samples to hit hotspot, got {hot}/{total}"
        );

        let theta = (hy as f32 + 0.5) * PI / h as f32;
        let phi = (hx as f32 + 0.5) * 2.0 * PI / w as f32 - PI;
        let hot_dir = [
            theta.sin() * phi.cos(),
            theta.cos(),
            theta.sin() * phi.sin(),
        ];
        let hot_pdf = env.pdf(hot_dir);
        let dark_dir = [-hot_dir[0], hot_dir[1], -hot_dir[2]];
        let dark_pdf = env.pdf(dark_dir);
        assert!(
            hot_pdf > dark_pdf * 100.0 && hot_pdf > 0.0,
            "hot pdf {hot_pdf} should dwarf dark pdf {dark_pdf}"
        );
        let lit = env.eval(hot_dir, false);
        assert!(luminance(lit) > 500.0);

        // All-black HDRI must be safe.
        let black = HdriEnv::build(4, 2, vec![[0.0; 3]; 8], 1.0, 1.0, 0.0);
        let (_, rad, pdf) = black.sample([0.3, 0.7]);
        assert_eq!(rad, [0.0; 3]);
        assert!(pdf.is_finite());
    }

    #[test]
    fn area_disk_spread_cutoff_blocks_wide_angles() {
        let light = PtLight::AreaDisk {
            pos: [0.0, 0.0, 0.0],
            dir: [0.0, 0.0, 1.0],
            color: [1.0, 1.0, 1.0],
            intensity: 10.0,
            radius: 0.5,
            spread_cos: 0.5,
            visible_camera: true,
        };
        let sampler = LightSampler::build(vec![light]);

        let mut rng = 777u64;
        let inside = sampler
            .sample([0.0, 0.0, 2.0], 0.5, [lcg(&mut rng), lcg(&mut rng)])
            .expect("inside spread should sample");
        assert!(
            luminance(inside.radiance) > 0.0,
            "inside spread should emit"
        );

        for _ in 0..20 {
            let out = sampler
                .sample([0.0, 3.0, 1.0], 0.5, [lcg(&mut rng), lcg(&mut rng)]);
            match out {
                None => {}
                Some(s) => {
                    assert!(
                        luminance(s.radiance) == 0.0,
                        "wide angle beyond spread_cos must be blocked"
                    );
                }
            }
        }
    }

    #[test]
    fn sun_soft_disk_stays_within_angular_radius() {
        let axis = normalize([0.3, 0.8, 0.5]);
        let radius = 0.12_f32;
        let light = PtLight::Sun {
            dir: axis,
            color: [1.0, 1.0, 1.0],
            intensity: 5.0,
            angular_radius_rad: radius,
        };
        let sampler = LightSampler::build(vec![light]);

        let mut rng = 4242u64;
        let mut saw_spread = false;
        for _ in 0..200 {
            let s = sampler
                .sample([0.0, 0.0, 0.0], 0.5, [lcg(&mut rng), lcg(&mut rng)])
                .expect("soft sun sample");
            assert!(!s.is_delta);
            let cos_ang = dot(normalize(s.wi), axis).clamp(-1.0, 1.0);
            let ang = cos_ang.acos();
            assert!(
                ang <= radius + 1e-3,
                "sample angle {ang} outside angular radius {radius}"
            );
            if ang > 0.02 {
                saw_spread = true;
            }
            assert!(s.pdf > 0.0 && s.pdf.is_finite());
        }
        assert!(saw_spread, "soft sun should not behave like a delta");

        // Zero angular radius -> delta.
        let delta = LightSampler::build(vec![PtLight::Sun {
            dir: axis,
            color: [1.0, 1.0, 1.0],
            intensity: 5.0,
            angular_radius_rad: 0.0,
        }]);
        let s = delta
            .sample([0.0, 0.0, 0.0], 0.5, [0.2, 0.4])
            .expect("delta sun sample");
        assert!(s.is_delta);
        assert!(dot(s.wi, axis) > 0.999_999);
        // Soft sun irradiance (radiance / pdf) must match delta sun intensity (5.0).
        let soft_s = sampler
            .sample([0.0, 0.0, 0.0], 0.5, [0.3, 0.6])
            .expect("soft sun sample");
        let soft_irr = soft_s.radiance[0] / soft_s.pdf;
        assert!(
            (soft_irr - 5.0).abs() < 1e-3,
            "soft sun irradiance {soft_irr} must match delta intensity 5.0"
        );
    }

    #[test]
    fn emissive_tri_power_weighting_favors_brighter_triangle() {
        // Both triangles have equal area and face -Z toward the shading point;
        // the near triangle is 10x brighter.
        let bright = PtLight::EmissiveTri {
            p0: [0.0, 0.0, 2.0],
            p1: [0.0, 1.0, 2.0],
            p2: [1.0, 0.0, 2.0],
            emission: [10.0, 10.0, 10.0],
        };
        let dim = PtLight::EmissiveTri {
            p0: [0.0, 0.0, 5.0],
            p1: [0.0, 1.0, 5.0],
            p2: [1.0, 0.0, 5.0],
            emission: [1.0, 1.0, 1.0],
        };
        let sampler = LightSampler::build(vec![bright, dim]);
        assert!(!sampler.is_empty());

        let hit = [0.0, 0.0, -1.0];
        let mut bright_count = 0usize;
        let mut dim_count = 0usize;
        let trials = 1000usize;
        for i in 0..trials {
            let u_pick = (i as f32 + 0.5) / trials as f32;
            let s = sampler
                .sample(hit, u_pick, [0.3, 0.5])
                .expect("triangle sample");
            if s.is_delta {
                continue;
            }
            if s.dist < 4.5 {
                bright_count += 1;
            } else {
                dim_count += 1;
            }
        }
        assert!(
            bright_count > dim_count * 5 && bright_count > 700,
            "brighter triangle should dominate selection: bright={bright_count}, dim={dim_count}"
        );
        assert!(dim_count > 0, "dimmer triangle should still be sampled");
    }
}
