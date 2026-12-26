//! Orthographic directional, perspective spot, and cube point shadow map generation and PCF visibility sampling.

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = length(v);
    if len.is_finite() && len > 1e-6 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0, 1.0, 0.0]
    }
}

fn mul_mat4_point(m: &[[f32; 4]; 4], p: [f32; 3]) -> [f32; 4] {
    [
        m[0][0] * p[0] + m[1][0] * p[1] + m[2][0] * p[2] + m[3][0],
        m[0][1] * p[0] + m[1][1] * p[1] + m[2][1] * p[2] + m[3][1],
        m[0][2] * p[0] + m[1][2] * p[1] + m[2][2] * p[2] + m[3][2],
        m[0][3] * p[0] + m[1][3] * p[1] + m[2][3] * p[2] + m[3][3],
    ]
}

fn identity_mat4() -> [[f32; 4]; 4] {
    [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// Numerator is an integer count in 0..=25. Converting once at the end is
/// bit-identical to adding 1.0 for each lit tap. The full filter is retained,
/// including all original border-as-lit taps and IEEE comparison semantics.
#[inline]
fn pcf<const K: usize>(map: &[f32], size: usize, ix: usize, iy: usize, reference:f32) -> f32 {
    let r=K/2;
    if ix>=r && iy>=r && ix+r<size && iy+r<size {
        let mut sum=0u32;
        for y in iy-r..=iy+r {
            let start=y*size+(ix-r);
            let row=&map[start..start+K];
            sum+=row.iter().map(|&d|u32::from(reference<=d)).sum::<u32>();
        }
        sum as f32 / (K*K) as f32
    }else{
        let x0=ix.saturating_sub(r); let x1=(ix+r+1).min(size);
        let y0=iy.saturating_sub(r); let y1=(iy+r+1).min(size);
        let mut sum=(K*K-(x1-x0)*(y1-y0)) as u32;
        for y in y0..y1 {
            let base=y*size;
            sum+=map[base+x0..base+x1].iter().map(|&d|u32::from(reference<=d)).sum::<u32>();
        }
        sum as f32 / (K*K) as f32
    }
}

/// Depth-only orthographic directional shadow map (`view_proj` is column-major `m[col][row]`).
#[derive(Debug, Clone, PartialEq)]
pub struct ShadowMap {
    /// Width and height of the square depth buffer in texels.
    pub size: usize,
    /// Row-major depth values in `[0, 1]`, where `0` is closest to the light.
    pub depth: Vec<f32>,
    /// Column-major orthographic light view-projection matrix mapping world space to NDC (`x,y in [-1,1]`, `z in [0,1]`).
    pub view_proj: [[f32; 4]; 4],
}

/// Builds an orthographic directional shadow map tightly fitted to `positions`.
///
/// `light_dir` points from the scene toward the light source.
pub fn build_dir_shadow(
    positions: &[[f32; 3]],
    indices: &[u32],
    light_dir: [f32; 3],
    size: usize,
) -> ShadowMap {
    if size == 0 {
        return ShadowMap {
            size: 0,
            depth: Vec::new(),
            view_proj: identity_mat4(),
        };
    }

    let mut depth = vec![1.0_f32; size * size];
    if positions.is_empty() || indices.len() < 3 {
        return ShadowMap {
            size,
            depth,
            view_proj: identity_mat4(),
        };
    }

    let z_axis = normalize(light_dir);
    let up_ref = if z_axis[1].abs() < 0.99 {
        [0.0, 1.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let x_axis = normalize(cross(up_ref, z_axis));
    let y_axis = cross(z_axis, x_axis);

    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut min_z = f32::INFINITY;
    let mut max_z = f32::NEG_INFINITY;

    for &p in positions {
        if !(p[0].is_finite() && p[1].is_finite() && p[2].is_finite()) {
            continue;
        }
        let lx = dot(p, x_axis);
        let ly = dot(p, y_axis);
        let lz = dot(p, z_axis);
        min_x = min_x.min(lx);
        max_x = max_x.max(lx);
        min_y = min_y.min(ly);
        max_y = max_y.max(ly);
        min_z = min_z.min(lz);
        max_z = max_z.max(lz);
    }

    if !min_x.is_finite() {
        return ShadowMap {
            size,
            depth,
            view_proj: identity_mat4(),
        };
    }

    let pad_x = (max_x - min_x) * 0.02 + 1e-3;
    let pad_y = (max_y - min_y) * 0.02 + 1e-3;
    let pad_z = (max_z - min_z) * 0.02 + 1e-3;
    min_x -= pad_x;
    max_x += pad_x;
    min_y -= pad_y;
    max_y += pad_y;
    min_z -= pad_z;
    max_z += pad_z;

    let mid_x = 0.5 * (min_x + max_x);
    let mid_y = 0.5 * (min_y + max_y);
    let half_x = (0.5 * (max_x - min_x)).max(1e-4);
    let half_y = (0.5 * (max_y - min_y)).max(1e-4);
    let span_z = (max_z - min_z).max(1e-4);

    let inv_hx = 1.0 / half_x;
    let inv_hy = 1.0 / half_y;
    let inv_sz = 1.0 / span_z;

    // Column-major matrix: m[col][row]
    let view_proj = [
        [
            x_axis[0] * inv_hx,
            y_axis[0] * inv_hy,
            -z_axis[0] * inv_sz,
            0.0,
        ],
        [
            x_axis[1] * inv_hx,
            y_axis[1] * inv_hy,
            -z_axis[1] * inv_sz,
            0.0,
        ],
        [
            x_axis[2] * inv_hx,
            y_axis[2] * inv_hy,
            -z_axis[2] * inv_sz,
            0.0,
        ],
        [-mid_x * inv_hx, -mid_y * inv_hy, max_z * inv_sz, 1.0],
    ];

    let size_f = size as f32;
    let max_idx = (size - 1) as isize;

    for tri in indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= positions.len() || i1 >= positions.len() || i2 >= positions.len() {
            continue;
        }
        let c0 = mul_mat4_point(&view_proj, positions[i0]);
        let c1 = mul_mat4_point(&view_proj, positions[i1]);
        let c2 = mul_mat4_point(&view_proj, positions[i2]);

        let sx0 = (c0[0] * 0.5 + 0.5) * size_f;
        let sy0 = (c0[1] * 0.5 + 0.5) * size_f;
        let sx1 = (c1[0] * 0.5 + 0.5) * size_f;
        let sy1 = (c1[1] * 0.5 + 0.5) * size_f;
        let sx2 = (c2[0] * 0.5 + 0.5) * size_f;
        let sy2 = (c2[1] * 0.5 + 0.5) * size_f;

        let area = (sx1 - sx0) * (sy2 - sy0) - (sy1 - sy0) * (sx2 - sx0);
        if !area.is_finite() || area.abs() < 1e-12 {
            continue;
        }
        let inv_area = 1.0 / area;

        let min_px = (sx0.min(sx1).min(sx2).floor() as isize).clamp(0, max_idx);
        let max_px = (sx0.max(sx1).max(sx2).floor() as isize).clamp(0, max_idx);
        let min_py = (sy0.min(sy1).min(sy2).floor() as isize).clamp(0, max_idx);
        let max_py = (sy0.max(sy1).max(sy2).floor() as isize).clamp(0, max_idx);

        for py in min_py..=max_py {
            let cy = py as f32 + 0.5;
            for px in min_px..=max_px {
                let cx = px as f32 + 0.5;
                let w0 = ((sx2 - sx1) * (cy - sy1) - (sy2 - sy1) * (cx - sx1)) * inv_area;
                let w1 = ((sx0 - sx2) * (cy - sy2) - (sy0 - sy2) * (cx - sx2)) * inv_area;
                let w2 = 1.0 - w0 - w1;
                if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                    let z = (w0 * c0[2] + w1 * c1[2] + w2 * c2[2]).clamp(0.0, 1.0);
                    let idx = py as usize * size + px as usize;
                    if z < depth[idx] {
                        depth[idx] = z;
                    }
                }
            }
        }
    }

    ShadowMap {
        size,
        depth,
        view_proj,
    }
}

impl ShadowMap {
    /// Returns light visibility in `[0, 1]` at world position `p` and normal `n` using 3x3 PCF and slope-scaled bias.
    ///
    /// Points outside the shadow map bounds return `1.0`.
    pub fn visibility(&self, p: [f32; 3], n: [f32; 3]) -> f32 {
        if self.size == 0 || self.depth.len() != self.size * self.size {
            return 1.0;
        }
        // Recover light direction and world-texel-to-depth scale from the ortho matrix rows.
        let m = &self.view_proj;
        let row0_len = length([m[0][0], m[1][0], m[2][0]]);
        let row1_len = length([m[0][1], m[1][1], m[2][1]]);
        let light_vec = [-m[0][2], -m[1][2], -m[2][2]];
        let row2_len = length(light_vec);
        let light_dir = normalize(light_vec);

        let n_norm = normalize(n);
        let min_xy_len = row0_len.min(row1_len).max(1e-6);
        let off = 1.5 * (2.0 / self.size as f32) / min_xy_len;
        let p_off = [
            p[0] + n_norm[0] * off,
            p[1] + n_norm[1] * off,
            p[2] + n_norm[2] * off,
        ];

        let clip = mul_mat4_point(&self.view_proj, p_off);
        if !clip[3].is_finite() || clip[3].abs() < 1e-8 {
            return 1.0;
        }
        let inv_w = 1.0 / clip[3];
        let ndc_x = clip[0] * inv_w;
        let ndc_y = clip[1] * inv_w;
        let ndc_z = clip[2] * inv_w;

        if !(ndc_x.is_finite() && ndc_y.is_finite() && ndc_z.is_finite()) {
            return 1.0;
        }
        if !(-1.0..=1.0).contains(&ndc_x)
            || !(-1.0..=1.0).contains(&ndc_y)
            || !(0.0..=1.0).contains(&ndc_z)
        {
            return 1.0;
        }

        let cos_theta = dot(n_norm, light_dir).abs().clamp(0.05, 1.0);
        let tan_theta = ((1.0 - cos_theta * cos_theta).max(0.0).sqrt() / cos_theta).min(10.0);

        let texel_depth = (2.0 / self.size as f32) * (row2_len / min_xy_len);
        let bias = (0.002_f32.max(0.5 * texel_depth) + 2.0 * texel_depth * tan_theta).min(0.08);
        let z_ref = ndc_z - bias;

        let size_f = self.size as f32;
        let ix = ((ndc_x * 0.5 + 0.5) * size_f)
            .floor()
            .clamp(0.0, size_f - 1.0) as isize;
        let iy = ((ndc_y * 0.5 + 0.5) * size_f)
            .floor()
            .clamp(0.0, size_f - 1.0) as isize;

        pcf::<3>(&self.depth,self.size,ix as usize,iy as usize,z_ref)
    }
}

/// Perspective shadow map storing linear world-space distance from `light_pos` per texel.
#[derive(Debug, Clone, PartialEq)]
pub struct PerspShadowMap {
    /// Width and height of the square distance buffer in texels.
    pub size: usize,
    /// Row-major linear world-space distances from `light_pos` (`f32::INFINITY` when uncovered).
    pub dist: Vec<f32>,
    /// Column-major perspective light view-projection matrix (`m[col][row]`).
    pub view_proj: [[f32; 4]; 4],
    /// World-space light position.
    pub light_pos: [f32; 3],
    /// Tangent of half the vertical/horizontal field of view.
    pub tan_half_fov: f32,
}

fn clip_view_tri_near(tri: [[f32; 3]; 3], near: f32) -> ([[f32; 3]; 4], usize) {
    let mut out = [tri[0]; 4];
    let mut count = 0_usize;

    for i in 0..3 {
        let a = tri[i];
        let b = tri[(i + 1) % 3];
        let a_in = a[2] >= near;
        let b_in = b[2] >= near;

        if a_in && b_in {
            if count < 4 {
                out[count] = b;
                count += 1;
            }
        } else if a_in && !b_in {
            let denom = b[2] - a[2];
            let t = if denom.abs() > 1e-8 {
                ((near - a[2]) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            if count < 4 {
                out[count] = [
                    a[0] + (b[0] - a[0]) * t,
                    a[1] + (b[1] - a[1]) * t,
                    a[2] + (b[2] - a[2]) * t,
                ];
                count += 1;
            }
        } else if !a_in && b_in {
            let denom = b[2] - a[2];
            let t = if denom.abs() > 1e-8 {
                ((near - a[2]) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            if count < 4 {
                out[count] = [
                    a[0] + (b[0] - a[0]) * t,
                    a[1] + (b[1] - a[1]) * t,
                    a[2] + (b[2] - a[2]) * t,
                ];
                count += 1;
            }
            if count < 4 {
                out[count] = b;
                count += 1;
            }
        }
    }

    (out, count)
}

/// Builds a perspective shadow map from `light_pos` looking along `light_dir`.
pub fn build_persp_shadow(
    positions: &[[f32; 3]],
    indices: &[u32],
    light_pos: [f32; 3],
    light_dir: [f32; 3],
    fov_deg: f32,
    size: usize,
) -> PerspShadowMap {
    let fov_rad = fov_deg.clamp(1.0, 179.0).to_radians();
    let tan_half_fov = (fov_rad * 0.5).tan();

    if size == 0 {
        return PerspShadowMap {
            size: 0,
            dist: Vec::new(),
            view_proj: identity_mat4(),
            light_pos,
            tan_half_fov,
        };
    }

    let forward = normalize(light_dir);
    let up_ref = if forward[1].abs() < 0.99 {
        [0.0, 1.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let right = normalize(cross(forward, up_ref));
    let up = cross(right, forward);

    let near = 0.02_f32;
    let far = 1000.0_f32;
    let f = 1.0 / tan_half_fov;
    let proj_a = far / (far - near);
    let proj_b = -far * near / (far - near);

    let tx = -dot(light_pos, right);
    let ty = -dot(light_pos, up);
    let tz = -dot(light_pos, forward);

    // Column-major matrix: m[col][row]
    let view_proj = [
        [right[0] * f, up[0] * f, forward[0] * proj_a, forward[0]],
        [right[1] * f, up[1] * f, forward[1] * proj_a, forward[1]],
        [right[2] * f, up[2] * f, forward[2] * proj_a, forward[2]],
        [tx * f, ty * f, tz * proj_a + proj_b, tz],
    ];

    let mut dist = vec![f32::INFINITY; size * size];
    if positions.is_empty() || indices.len() < 3 {
        return PerspShadowMap {
            size,
            dist,
            view_proj,
            light_pos,
            tan_half_fov,
        };
    }

    let to_view = |p: [f32; 3]| -> [f32; 3] {
        let d = [p[0] - light_pos[0], p[1] - light_pos[1], p[2] - light_pos[2]];
        [dot(d, right), dot(d, up), dot(d, forward)]
    };

    let size_f = size as f32;
    let max_idx = (size - 1) as isize;

    let mut raster_tri = |v0: [f32; 3], v1: [f32; 3], v2: [f32; 3]| {
        let inv_w0 = 1.0 / v0[2].max(near);
        let inv_w1 = 1.0 / v1[2].max(near);
        let inv_w2 = 1.0 / v2[2].max(near);

        let sx0 = (v0[0] * f * inv_w0 * 0.5 + 0.5) * size_f;
        let sy0 = (v0[1] * f * inv_w0 * 0.5 + 0.5) * size_f;
        let sx1 = (v1[0] * f * inv_w1 * 0.5 + 0.5) * size_f;
        let sy1 = (v1[1] * f * inv_w1 * 0.5 + 0.5) * size_f;
        let sx2 = (v2[0] * f * inv_w2 * 0.5 + 0.5) * size_f;
        let sy2 = (v2[1] * f * inv_w2 * 0.5 + 0.5) * size_f;

        if sx0.max(sx1).max(sx2) < 0.0
            || sx0.min(sx1).min(sx2) >= size_f
            || sy0.max(sy1).max(sy2) < 0.0
            || sy0.min(sy1).min(sy2) >= size_f
        {
            return;
        }

        let area = (sx1 - sx0) * (sy2 - sy0) - (sy1 - sy0) * (sx2 - sx0);
        if !area.is_finite() || area.abs() < 1e-12 {
            return;
        }
        let inv_area = 1.0 / area;

        let d0 = length(v0);
        let d1 = length(v1);
        let d2 = length(v2);

        let min_px = (sx0.min(sx1).min(sx2).floor() as isize).clamp(0, max_idx);
        let max_px = (sx0.max(sx1).max(sx2).floor() as isize).clamp(0, max_idx);
        let min_py = (sy0.min(sy1).min(sy2).floor() as isize).clamp(0, max_idx);
        let max_py = (sy0.max(sy1).max(sy2).floor() as isize).clamp(0, max_idx);

        for py in min_py..=max_py {
            let cy = py as f32 + 0.5;
            let row = py as usize * size;
            for px in min_px..=max_px {
                let cx = px as f32 + 0.5;
                let b0 = ((sx2 - sx1) * (cy - sy1) - (sy2 - sy1) * (cx - sx1)) * inv_area;
                let b1 = ((sx0 - sx2) * (cy - sy2) - (sy0 - sy2) * (cx - sx2)) * inv_area;
                let b2 = 1.0 - b0 - b1;
                if b0 >= 0.0 && b1 >= 0.0 && b2 >= 0.0 {
                    let pw0 = b0 * inv_w0;
                    let pw1 = b1 * inv_w1;
                    let pw2 = b2 * inv_w2;
                    let pw_sum = pw0 + pw1 + pw2;
                    if pw_sum > 1e-12 {
                        let d = (pw0 * d0 + pw1 * d1 + pw2 * d2) / pw_sum;
                        let idx = row + px as usize;
                        if d < dist[idx] {
                            dist[idx] = d;
                        }
                    }
                }
            }
        }
    };

    for tri in indices.chunks_exact(3) {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 >= positions.len() || i1 >= positions.len() || i2 >= positions.len() {
            continue;
        }
        let p0 = positions[i0];
        let p1 = positions[i1];
        let p2 = positions[i2];
        if !(p0[0].is_finite()
            && p0[1].is_finite()
            && p0[2].is_finite()
            && p1[0].is_finite()
            && p1[1].is_finite()
            && p1[2].is_finite()
            && p2[0].is_finite()
            && p2[1].is_finite()
            && p2[2].is_finite())
        {
            continue;
        }

        let v0 = to_view(p0);
        let v1 = to_view(p1);
        let v2 = to_view(p2);
        if v0[2] < near && v1[2] < near && v2[2] < near {
            continue;
        }

        let (clipped, count) = clip_view_tri_near([v0, v1, v2], near);
        if count >= 3 {
            raster_tri(clipped[0], clipped[1], clipped[2]);
            if count == 4 {
                raster_tri(clipped[0], clipped[2], clipped[3]);
            }
        }
    }

    PerspShadowMap {
        size,
        dist,
        view_proj,
        light_pos,
        tan_half_fov,
    }
}

impl PerspShadowMap {
    /// Returns light visibility in `[0, 1]` at world position `p` and normal `n` using 5x5 PCF and slope-scaled world bias.
    ///
    /// Points behind the light or outside the frustum return `1.0`.
    pub fn visibility(&self, p: [f32; 3], n: [f32; 3]) -> f32 {
        if self.size == 0 || self.dist.len() != self.size * self.size {
            return 1.0;
        }
        let to_light_raw = [
            self.light_pos[0] - p[0],
            self.light_pos[1] - p[1],
            self.light_pos[2] - p[2],
        ];
        let dist_raw = length(to_light_raw);
        let n_norm = normalize(n);
        let off = 1.5 * (2.0 * self.tan_half_fov * dist_raw / self.size as f32);
        let p_off = [
            p[0] + n_norm[0] * off,
            p[1] + n_norm[1] * off,
            p[2] + n_norm[2] * off,
        ];

        let clip = mul_mat4_point(&self.view_proj, p_off);
        if !clip[3].is_finite() || clip[3] <= 1e-8 {
            return 1.0;
        }
        let inv_w = 1.0 / clip[3];
        let ndc_x = clip[0] * inv_w;
        let ndc_y = clip[1] * inv_w;
        if !(ndc_x.is_finite() && ndc_y.is_finite()) {
            return 1.0;
        }
        if !(-1.0..=1.0).contains(&ndc_x) || !(-1.0..=1.0).contains(&ndc_y) {
            return 1.0;
        }

        let to_light = [
            self.light_pos[0] - p_off[0],
            self.light_pos[1] - p_off[1],
            self.light_pos[2] - p_off[2],
        ];
        let dist = length(to_light);
        let l = normalize(to_light);
        let cos_theta = dot(n_norm, l).abs().clamp(0.05, 1.0);
        let tan_theta = ((1.0 - cos_theta * cos_theta).max(0.0).sqrt() / cos_theta).min(10.0);
        let texel_world = 2.0 * self.tan_half_fov * dist / self.size as f32;
        let bias = (texel_world * (1.5 + 2.0 * tan_theta)).min(0.15);
        let d_ref = dist - bias;

        let size_f = self.size as f32;
        let ix = ((ndc_x * 0.5 + 0.5) * size_f)
            .floor()
            .clamp(0.0, size_f - 1.0) as isize;
        let iy = ((ndc_y * 0.5 + 0.5) * size_f)
            .floor()
            .clamp(0.0, size_f - 1.0) as isize;

        pcf::<5>(&self.dist,self.size,ix as usize,iy as usize,d_ref)
    }
}

/// Six-face omnidirectional cube shadow map for point lights.
#[derive(Debug, Clone, PartialEq)]
pub struct CubeShadowMap {
    /// Perspective shadow maps along `+X`, `-X`, `+Y`, `-Y`, `+Z`, `-Z`.
    pub faces: Vec<PerspShadowMap>,
}

/// Builds a 6-face cube shadow map centered at `light_pos` with 92-degree face FOV (2-degree overlap).
pub fn build_cube_shadow(
    positions: &[[f32; 3]],
    indices: &[u32],
    light_pos: [f32; 3],
    size: usize,
) -> CubeShadowMap {
    const CUBE_DIRS: [[f32; 3]; 6] = [
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
    ];
    let faces = CUBE_DIRS
        .iter()
        .map(|&dir| build_persp_shadow(positions, indices, light_pos, dir, 92.0, size))
        .collect();
    CubeShadowMap { faces }
}

impl CubeShadowMap {
    /// Returns omnidirectional light visibility in `[0, 1]` at world position `p` and normal `n`.
    pub fn visibility(&self, p: [f32; 3], n: [f32; 3]) -> f32 {
        if self.faces.len() != 6 {
            return 1.0;
        }
        let light_pos = self.faces[0].light_pos;
        let d = [
            p[0] - light_pos[0],
            p[1] - light_pos[1],
            p[2] - light_pos[2],
        ];
        let ax = d[0].abs();
        let ay = d[1].abs();
        let az = d[2].abs();
        let face_idx = if ax >= ay && ax >= az {
            if d[0] >= 0.0 {
                0
            } else {
                1
            }
        } else if ay >= ax && ay >= az {
            if d[1] >= 0.0 {
                2
            } else {
                3
            }
        } else if d[2] >= 0.0 {
            4
        } else {
            5
        };
        self.faces[face_idx].visibility(p, n)
    }
}

#[cfg(test)]
mod tests {
    use super::{build_cube_shadow, build_dir_shadow, build_persp_shadow};

    fn plane_and_box() -> (Vec<[f32; 3]>, Vec<u32>) {
        let mut positions = Vec::new();
        let mut indices = Vec::new();

        // Ground plane at y = 0, x,z in [-4, 4]
        let p_base = positions.len() as u32;
        positions.extend_from_slice(&[
            [-4.0, 0.0, -4.0],
            [4.0, 0.0, -4.0],
            [4.0, 0.0, 4.0],
            [-4.0, 0.0, 4.0],
        ]);
        indices.extend_from_slice(&[
            p_base,
            p_base + 2,
            p_base + 1,
            p_base,
            p_base + 3,
            p_base + 2,
        ]);

        // Box at x,z in [-0.5, 0.5], y in [0.5, 1.5]
        let b = positions.len() as u32;
        positions.extend_from_slice(&[
            [-0.5, 0.5, -0.5],
            [0.5, 0.5, -0.5],
            [0.5, 1.5, -0.5],
            [-0.5, 1.5, -0.5],
            [-0.5, 0.5, 0.5],
            [0.5, 0.5, 0.5],
            [0.5, 1.5, 0.5],
            [-0.5, 1.5, 0.5],
        ]);
        let box_tris: [u32; 36] = [
            0, 2, 1, 0, 3, 2, // back
            4, 5, 6, 4, 6, 7, // front
            0, 4, 7, 0, 7, 3, // left
            1, 2, 6, 1, 6, 5, // right
            3, 7, 6, 3, 6, 2, // top
            0, 1, 5, 0, 5, 4, // bottom
        ];
        indices.extend(box_tris.iter().map(|i| b + i));
        (positions, indices)
    }

    #[test]
    fn plane_under_box_shadowed_and_lit_beside() {
        let (positions, indices) = plane_and_box();
        let sm = build_dir_shadow(&positions, &indices, [0.0, 1.0, 0.0], 128);
        let under = sm.visibility([0.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let beside = sm.visibility([2.0, 0.0, 2.0], [0.0, 1.0, 0.0]);
        let outside = sm.visibility([100.0, 0.0, 100.0], [0.0, 1.0, 0.0]);

        assert!(under < 0.5, "expected under < 0.5, got {under}");
        assert!(
            (beside - 1.0).abs() < 1e-6,
            "expected beside == 1.0, got {beside}"
        );
        assert!(
            (outside - 1.0).abs() < 1e-6,
            "expected outside == 1.0, got {outside}"
        );
    }

    #[test]
    fn build_is_deterministic() {
        let (positions, indices) = plane_and_box();
        let a = build_dir_shadow(&positions, &indices, [0.3, 1.0, 0.2], 64);
        let b = build_dir_shadow(&positions, &indices, [0.3, 1.0, 0.2], 64);
        assert_eq!(a.size, b.size);
        assert_eq!(a.depth.len(), b.depth.len());
        for (da, db) in a.depth.iter().zip(b.depth.iter()) {
            assert_eq!(da.to_bits(), db.to_bits());
        }
        for col in 0..4 {
            for row in 0..4 {
                assert_eq!(
                    a.view_proj[col][row].to_bits(),
                    b.view_proj[col][row].to_bits()
                );
            }
        }
    }

    #[test]
    fn tilted_plane_has_no_acne() {
        let inv_s2 = 1.0 / 2.0_f32.sqrt();
        let inv_s3 = 1.0 / 3.0_f32.sqrt();
        let inv_s6 = 1.0 / 6.0_f32.sqrt();
        let n = [inv_s3, inv_s3, inv_s3];
        let u = [inv_s2, -inv_s2, 0.0_f32];
        let v = [inv_s6, inv_s6, -2.0 * inv_s6];
        let pt = |su: f32, sv: f32| -> [f32; 3] {
            [
                su * u[0] + sv * v[0],
                su * u[1] + sv * v[1],
                su * u[2] + sv * v[2],
            ]
        };

        let positions = vec![
            pt(-10.0, -10.0),
            pt(10.0, -10.0),
            pt(10.0, 10.0),
            pt(-10.0, 10.0),
        ];
        let indices = vec![0_u32, 1, 2, 0, 2, 3];

        for size in [128_usize, 256_usize] {
            let sm = build_dir_shadow(&positions, &indices, [0.0, 1.0, 0.0], size);
            for iy in 0..20 {
                let sv = -9.5 + iy as f32;
                for ix in 0..20 {
                    let su = -9.5 + ix as f32;
                    let p = pt(su, sv);
                    let vis = sm.visibility(p, n);
                    assert!(
                        vis >= 0.999,
                        "expected no acne (vis >= 0.999) at size={size}, su={su}, sv={sv}, got {vis}"
                    );
                }
            }
        }
    }

    fn occluder_quad_y2() -> (Vec<[f32; 3]>, Vec<u32>) {
        let positions = vec![
            [-1.0, 2.0, -1.0],
            [1.0, 2.0, -1.0],
            [1.0, 2.0, 1.0],
            [-1.0, 2.0, 1.0],
        ];
        let indices = vec![0_u32, 1, 2, 0, 2, 3];
        (positions, indices)
    }

    #[test]
    fn persp_shadow_occluded_point_is_dark() {
        let (positions, indices) = occluder_quad_y2();
        let sm = build_persp_shadow(
            &positions,
            &indices,
            [0.0, 5.0, 0.0],
            [0.0, -1.0, 0.0],
            90.0,
            256,
        );
        let occluded = sm.visibility([0.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let lit = sm.visibility([3.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        assert!(
            occluded < 0.2,
            "expected occluded point visibility < 0.2, got {occluded}"
        );
        assert!(
            lit > 0.9,
            "expected lit point visibility > 0.9, got {lit}"
        );
    }

    #[test]
    fn cube_shadow_occluded_point_is_dark() {
        let (positions, indices) = occluder_quad_y2();
        let sm = build_cube_shadow(&positions, &indices, [0.0, 5.0, 0.0], 256);
        let occluded = sm.visibility([0.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let lit = sm.visibility([3.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        assert!(
            occluded < 0.2,
            "expected occluded point visibility < 0.2, got {occluded}"
        );
        assert!(
            lit > 0.9,
            "expected lit point visibility > 0.9, got {lit}"
        );
    }
}

#[cfg(test)]
mod exact_pcf_test {
    fn check<const K:usize>() {
        let mut state=476239u32;
        for size in 1..18 {
            let map=(0..size*size).map(|i|{state=state.wrapping_mul(1664525).wrapping_add(1013904223);
                match i%13 {0=>f32::NAN,1=>f32::INFINITY,_=>(state>>8) as f32/16777216.0}}).collect::<Vec<_>>();
            for y in 0..size{for x in 0..size {for d in [f32::NAN,f32::NEG_INFINITY,-0.,0.1,0.5,1.0,f32::INFINITY] {
                let mut sum=0f32; let r=(K/2) as isize;
                for j in -r..=r {for i in -r..=r {
                    let (a,b)=(x as isize+i,y as isize+j);
                    if a<0 || b<0 || a>=size as isize || b>=size as isize || d<=map[b as usize*size+a as usize] {sum+=1.;}
                }}
                assert_eq!(super::pcf::<K>(&map,size,x,y,d).to_bits(),(sum/(K*K) as f32).to_bits());
            }}}
        }
    }
    #[test] fn all_shadow_taps_and_edges_unchanged(){check::<3>();check::<5>();}
}
