//! R10 finite-radius diffuse visibility, on the actual donor surface hit by the R9 projection.
//! All computation is offline, in metres; the result is a standard linear glTF R-channel AO map.
use super::{axis, bvh::Tree, R, V};
use serde_json::{json, Value};

#[derive(Debug, Copy, Clone)]
pub struct OcclusionSettings {
    pub radius: f64,
    pub samples: usize,
}
impl OcclusionSettings {
    pub(super) fn validate(self, n: usize) -> R<()> {
        if !self.radius.is_finite() || !(1e-5..=100.).contains(&self.radius) {
            return Err("AO radius must be finite and in [0.00001,100] metres".into());
        }
        if ![16, 32, 64, 128].contains(&self.samples) {
            return Err("AO samples must be 16, 32, 64 or 128".into());
        }
        if n * n * self.samples > 8_388_608 {
            return Err("AO atlas size times samples exceeds 8388608 rays; split the atlas or reduce settings".into());
        }
        Ok(())
    }
}
pub(super) struct Ao {
    opt: OcclusionSettings,
    pattern: Vec<V>,
    pub pixels: Vec<u8>,
    visits: u64,
    rays: u64,
    blocked: u64,
    min: u8,
    max: u8,
    changed: u64,
    visibility_sum: f64,
    texels: u64,
}
impl Ao {
    pub fn new(opt: OcclusionSettings, n: usize) -> Self {
        // One direction per antipodal spherical pair. Equal-solid-angle quads will be
        // weighted by abs(N.d); orienting a pair into a different hemisphere at grazing
        // is continuous in weight. No local tangent switch or south-pole singularity.
        let pattern = (0..opt.samples as u32)
            .map(|j| {
                let u = (j as f64 + 0.5) / opt.samples as f64;
                let angle =
                    std::f64::consts::TAU * (j.reverse_bits() as f64 / 4294967296.0 + 0.123986);
                let (sin, cos) = angle.sin_cos();
                let r = (1. - u * u).sqrt();
                V::new(r * cos, r * sin, u)
            })
            .collect();
        Self {
            opt,
            pattern,
            pixels: [255, 255, 255, 0].repeat(n * n),
            visits: 0,
            rays: 0,
            blocked: 0,
            min: 255,
            max: 0,
            changed: 0,
            visibility_sum: 0.,
            texels: 0,
        }
    }
    pub fn texel(
        &mut self,
        tree: &Tree,
        blocker: Option<&Tree>,
        hit: V,
        id: u32,
        n: V,
        pix: usize,
    ) -> R<()> {
        let gn = tree.geometric_normal(id)?;
        let scale = axis(hit, 0)
            .abs()
            .max(axis(hit, 1).abs())
            .max(axis(hit, 2).abs());
        let bias = (self.opt.radius * 1e-7)
            .max(1e-10)
            .max(scale * 32. * f64::EPSILON);
        if bias > self.opt.radius * 1e-3 {
            return Err("AO radius below reliable numerical resolution at donor origin".into());
        }
        let o = hit + gn * bias;
        let mut count = 0u64;
        let mut weight = 0.;
        let mut blocked_weight = 0.;
        for &s in &self.pattern {
            let cosine = n.dot(s);
            let w = cosine.abs();
            weight += w;
            let dir = if cosine < 0. { s * (-1.) } else { s };
            // Endpoint defined in world metres. Emitters are opaque two-sided triangles;
            // exclude exactly the starting face, not the surrounding fold/second shell.
            let obstructed =
                tree.occluded(o, dir, self.opt.radius, bias * 0.25, id, &mut self.visits)?
                    || if let Some(b) = blocker {
                        b.occluded(
                            o,
                            dir,
                            self.opt.radius,
                            bias * 0.25,
                            u32::MAX,
                            &mut self.visits,
                        )?
                    } else {
                        false
                    };
            if obstructed {
                count += 1;
                blocked_weight += w;
            }
        }
        self.rays += self.pattern.len() as u64;
        self.blocked += count;
        let visibility = (1. - blocked_weight / weight).clamp(0., 1.);
        self.visibility_sum += visibility;
        self.texels += 1;
        let code = (255. * visibility).round() as u8;
        self.min = self.min.min(code);
        self.max = self.max.max(code);
        self.changed += u64::from(code < 255);
        self.pixels[pix * 4..pix * 4 + 4].copy_from_slice(&[code, code, code, 255]);
        Ok(())
    }
    pub fn receipt(&self) -> Value {
        json!({"schema":"sculta.projection.ao/1","radius_metres":self.opt.radius,"cosine_hemisphere_samples_per_texel":self.opt.samples,
              "rays":self.rays,"blocked_rays":self.blocked,"touched_bvh_nodes":self.visits,"affected_interior_texels":self.changed,
              "interior_min_u8":self.min,"interior_max_u8":self.max,"mean_visibility":self.visibility_sum/self.texels as f64,
              "source":"selected opaque donor primitive and optional explicit registered blocker; rays originate at each actual high-surface hit, around its interpolated normal; two-sided obstructions, finite range, no distance falloff",
              "quadrature":"fixed world antipodal equal-solid-angle Hammersley samples, cosine weight and per-texel normalization; no tangent-frame discontinuities",
              "encoding":"glTF separate occlusionTexture, linear red, strength=1, UV0; white outside islands, chart-local dilation; no color/ORM/normal compositing"})
    }
}
