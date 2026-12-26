//! Thin-lens DOF, motion-blur shutter, and equisolid fisheye camera (Step 107).

/// A primary camera ray with shutter sample time in `[0.0, 1.0]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CamRay {
    pub origin: [f32; 3],
    pub dir: [f32; 3],
    pub time: f32,
}

/// Supported physical lens projection models.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PtLens {
    Perspective,
    FisheyeEquisolid { max_fov_deg: f32 },
}

/// Physical path-tracer camera with thin-lens DOF, motion-blur shutter, and fisheye support.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PtCamera {
    pub eye: [f32; 3],
    pub target: [f32; 3],
    pub up: [f32; 3],
    pub fov_y_deg: f32,
    pub width: usize,
    pub height: usize,
    pub lens: PtLens,
    /// Aperture f-stop (`<= 0.0` disables DOF -> pinhole).
    pub fstop: f32,
    /// Focus distance in world units (`<= 0.0` defaults to `length(target - eye)`).
    pub focus_dist: f32,
    /// Shutter open fraction in `0.0..=1.0` (`0.0` disables motion blur).
    pub shutter: f32,
    /// Optional end-of-shutter camera position.
    pub eye_t1: Option<[f32; 3]>,
    /// Optional end-of-shutter target position.
    pub target_t1: Option<[f32; 3]>,
}

/// Shirley-Chiu concentric mapping from `[0, 1]^2` to the unit disk.
pub fn concentric_disk_sample(u: [f32; 2]) -> [f32; 2] {
    let ux = 2.0 * u[0] - 1.0;
    let uy = 2.0 * u[1] - 1.0;
    if ux == 0.0 && uy == 0.0 {
        return [0.0, 0.0];
    }
    let (r, theta) = if ux.abs() > uy.abs() {
        (ux, std::f32::consts::FRAC_PI_4 * (uy / ux))
    } else {
        (
            uy,
            std::f32::consts::FRAC_PI_2 - std::f32::consts::FRAC_PI_4 * (ux / uy),
        )
    };
    [r * theta.cos(), r * theta.sin()]
}

impl PtCamera {
    /// Construct a pinhole perspective camera with DOF and motion blur disabled.
    pub fn pinhole(
        eye: [f32; 3],
        target: [f32; 3],
        up: [f32; 3],
        fov_y_deg: f32,
        width: usize,
        height: usize,
    ) -> Self {
        Self {
            eye,
            target,
            up,
            fov_y_deg,
            width,
            height,
            lens: PtLens::Perspective,
            fstop: 0.0,
            focus_dist: 0.0,
            shutter: 0.0,
            eye_t1: None,
            target_t1: None,
        }
    }

    /// Generate a primary ray for pixel `(px, py)` with subpixel, lens, and time samples in `[0, 1]`.
    pub fn generate_ray(
        &self,
        px: usize,
        py: usize,
        u_pixel: [f32; 2],
        u_lens: [f32; 2],
        u_time: f32,
    ) -> Option<CamRay> {
        if self.width == 0 || self.height == 0 {
            return None;
        }

        let time = u_time.clamp(0.0, 1.0) * self.shutter.clamp(0.0, 1.0);
        let eye = match self.eye_t1 {
            Some(e1) => lerp3(self.eye, e1, time),
            None => self.eye,
        };
        let target = match self.target_t1 {
            Some(t1) => lerp3(self.target, t1, time),
            None => self.target,
        };

        let to_target = sub3(target, eye);
        let target_dist = len3(to_target);
        if target_dist <= 1e-12 {
            return None;
        }
        let forward = scale3(to_target, 1.0 / target_dist);
        let up_norm = normalize3(self.up);
        let up_hint = if dot3(forward, up_norm).abs() < 0.999 {
            up_norm
        } else if forward[1].abs() < 0.99 {
            [0.0, 1.0, 0.0]
        } else {
            [0.0, 0.0, 1.0]
        };
        let right = normalize3(cross3(forward, up_hint));
        let cam_up = normalize3(cross3(right, forward));

        let w = self.width as f32;
        let h = self.height as f32;
        let px_f = px as f32 + u_pixel[0];
        let py_f = py as f32 + u_pixel[1];

        match self.lens {
            PtLens::Perspective => {
                let px_norm_x = px_f / w;
                let px_norm_y = py_f / h;
                let ndc_x = px_norm_x * 2.0 - 1.0;
                let ndc_y = 1.0 - px_norm_y * 2.0;

                let fov_y_rad = self.fov_y_deg.clamp(1.0, 179.0).to_radians();
                let tan_half_fov = (fov_y_rad * 0.5).tan();
                let aspect = w / h;

                let pinhole_dir = normalize3(add3(
                    forward,
                    add3(
                        scale3(right, ndc_x * tan_half_fov * aspect),
                        scale3(cam_up, ndc_y * tan_half_fov),
                    ),
                ));

                if self.fstop > 0.0 {
                    let sensor_h = 0.024_f32;
                    let focal_len = sensor_h / (2.0 * tan_half_fov);
                    let aperture_radius = 0.5 * focal_len / self.fstop;
                    let focus_dist = if self.focus_dist > 0.0 {
                        self.focus_dist
                    } else {
                        target_dist
                    };
                    let cos_theta = dot3(pinhole_dir, forward).max(1e-6);
                    let p_focus = add3(eye, scale3(pinhole_dir, focus_dist / cos_theta));
                    let disk = concentric_disk_sample(u_lens);
                    let origin = add3(
                        eye,
                        add3(
                            scale3(right, disk[0] * aperture_radius),
                            scale3(cam_up, disk[1] * aperture_radius),
                        ),
                    );
                    let dir = normalize3(sub3(p_focus, origin));
                    Some(CamRay { origin, dir, time })
                } else {
                    Some(CamRay {
                        origin: eye,
                        dir: pinhole_dir,
                        time,
                    })
                }
            }
            PtLens::FisheyeEquisolid { max_fov_deg } => {
                let half_min = 0.5 * w.min(h);
                let nx = (px_f - 0.5 * w) / half_min;
                let ny = (py_f - 0.5 * h) / half_min;
                let r = (nx * nx + ny * ny).sqrt();
                let max_fov_rad = max_fov_deg.clamp(1.0, 360.0).to_radians();
                let sin_half = r * (max_fov_rad * 0.25).sin();
                if sin_half > 1.0 {
                    return None;
                }
                let theta = 2.0 * sin_half.asin();
                let phi = (-ny).atan2(nx);
                let sin_theta = theta.sin();
                let cx = sin_theta * phi.cos();
                let cy = sin_theta * phi.sin();
                let cz = theta.cos();
                let dir = normalize3(add3(
                    scale3(right, cx),
                    add3(scale3(cam_up, cy), scale3(forward, cz)),
                ));
                Some(CamRay {
                    origin: eye,
                    dir,
                    time,
                })
            }
        }
    }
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
fn scale3(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

#[inline]
fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
fn len3(a: [f32; 3]) -> f32 {
    dot3(a, a).sqrt()
}

#[inline]
fn normalize3(a: [f32; 3]) -> [f32; 3] {
    let l = len3(a);
    if l > 1e-12 {
        scale3(a, 1.0 / l)
    } else {
        [0.0, 0.0, 0.0]
    }
}

#[inline]
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinhole_center_ray_points_at_target() {
        let cam = PtCamera::pinhole(
            [0.0, 1.0, 5.0],
            [0.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            60.0,
            100,
            100,
        );
        let ray = cam
            .generate_ray(50, 50, [0.0, 0.0], [0.5, 0.5], 0.0)
            .expect("center ray should exist");
        assert!((ray.origin[0] - 0.0).abs() < 1e-6);
        assert!((ray.origin[1] - 1.0).abs() < 1e-6);
        assert!((ray.origin[2] - 5.0).abs() < 1e-6);
        assert!(ray.dir[0].abs() < 1e-6);
        assert!(ray.dir[1].abs() < 1e-6);
        assert!((ray.dir[2] - (-1.0)).abs() < 1e-6);
    }

    #[test]
    fn thin_lens_dof_rays_converge_at_focus_plane() {
        let mut cam = PtCamera::pinhole(
            [0.0, 0.0, 4.0],
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            45.0,
            100,
            100,
        );
        cam.fstop = 1.4;
        cam.focus_dist = 4.0;

        let samples = [
            [0.1, 0.2],
            [0.9, 0.1],
            [0.2, 0.85],
            [0.8, 0.75],
            [0.5, 0.5],
        ];

        let mut focus_points = Vec::new();
        for u_lens in samples {
            let ray = cam
                .generate_ray(30, 40, [0.5, 0.5], u_lens, 0.0)
                .expect("dof ray should exist");
            let t = (0.0 - ray.origin[2]) / ray.dir[2];
            let hit = add3(ray.origin, scale3(ray.dir, t));
            focus_points.push(hit);
        }

        let p0 = focus_points[0];
        for p in &focus_points[1..] {
            assert!((p[0] - p0[0]).abs() < 1e-5);
            assert!((p[1] - p0[1]).abs() < 1e-5);
            assert!(p[2].abs() < 1e-5);
        }
    }

    #[test]
    fn fisheye_equisolid_200_deg_exceeds_90_deg_half_angle() {
        let mut cam = PtCamera::pinhole(
            [0.0, 0.0, 0.0],
            [0.0, 0.0, -1.0],
            [0.0, 1.0, 0.0],
            60.0,
            200,
            200,
        );
        cam.lens = PtLens::FisheyeEquisolid { max_fov_deg: 200.0 };

        let center = cam
            .generate_ray(100, 100, [0.0, 0.0], [0.5, 0.5], 0.0)
            .expect("center fisheye ray should exist");
        assert!((center.dir[2] - (-1.0)).abs() < 1e-6);

        let edge = cam
            .generate_ray(199, 100, [1.0, 0.0], [0.5, 0.5], 0.0)
            .expect("edge fisheye ray at r=1 should exist");
        let half_angle_deg = edge.dir[2].neg_clamp_acos_deg();
        assert!(
            half_angle_deg > 95.0 && (half_angle_deg - 100.0).abs() < 1e-3,
            "expected ~100 deg half-angle, got {half_angle_deg}"
        );
        assert!(edge.dir[2] > 0.0, "200-deg fisheye edge should look slightly backward");
    }

    #[test]
    fn motion_blur_shutter_interpolates_camera_eye() {
        let mut cam = PtCamera::pinhole(
            [0.0, 0.0, 5.0],
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            60.0,
            100,
            100,
        );
        cam.shutter = 0.5;
        cam.eye_t1 = Some([10.0, 0.0, 5.0]);
        cam.target_t1 = Some([10.0, 0.0, 0.0]);

        let ray = cam
            .generate_ray(50, 50, [0.0, 0.0], [0.5, 0.5], 0.8)
            .expect("motion blur ray should exist");
        assert!((ray.time - 0.4).abs() < 1e-6);
        assert!((ray.origin[0] - 4.0).abs() < 1e-5);
        assert!((ray.origin[1] - 0.0).abs() < 1e-5);
        assert!((ray.origin[2] - 5.0).abs() < 1e-5);
        assert!(ray.dir[0].abs() < 1e-5);
        assert!((ray.dir[2] - (-1.0)).abs() < 1e-5);
    }

    trait NegClampAcosDeg {
        fn neg_clamp_acos_deg(self) -> f32;
    }

    impl NegClampAcosDeg for f32 {
        fn neg_clamp_acos_deg(self) -> f32 {
            // Forward is -Z, so dot(dir, forward) = -dir[2].
            (-self).clamp(-1.0, 1.0).acos().to_degrees()
        }
    }
}
