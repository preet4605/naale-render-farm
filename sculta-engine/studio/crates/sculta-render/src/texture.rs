//! Shared glTF texture addressing, transfer functions and bounded isotropic filtering.

use std::sync::OnceLock;

use crate::color::{linear_to_srgb, srgb_to_linear};
use crate::raster::{MaterialOcclusionIn, TexIn};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Wrap {
    #[default]
    Repeat,
    Clamp,
    Mirror,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum TexelFilter {
    Nearest,
    #[default]
    Linear,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum MipFilter {
    #[default]
    None,
    Nearest,
    Linear,
}

/// Software interpretation of a glTF sampler. Unspecified fields retain linear level-zero
/// filtering and repeat addressing. This also preserves the historical samplerless behavior.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextureSampler {
    wrap_s: Wrap,
    wrap_t: Wrap,
    mag: TexelFilter,
    min: TexelFilter,
    mip: MipFilter,
}

impl TextureSampler {
    /// Reads [magFilter, minFilter, wrapS, wrapT], treating 0 as unspecified.
    pub fn from_gltf([mag, min, s, t]: [u16; 4]) -> Result<Self, String> {
        use MipFilter as Mip;
        use TexelFilter as Texel;
        let mag = match mag {
            0 | 9729 => Texel::Linear,
            9728 => Texel::Nearest,
            code => return Err(format!("unsupported glTF magFilter {code}")),
        };
        let (min, mip) = match min {
            0 | 9729 => (Texel::Linear, Mip::None),
            9728 => (Texel::Nearest, Mip::None),
            9984 => (Texel::Nearest, Mip::Nearest),
            9985 => (Texel::Linear, Mip::Nearest),
            9986 => (Texel::Nearest, Mip::Linear),
            9987 => (Texel::Linear, Mip::Linear),
            code => return Err(format!("unsupported glTF minFilter {code}")),
        };
        let wrap = |name, code| match code {
            0 | 10497 => Ok(Wrap::Repeat),
            33071 => Ok(Wrap::Clamp),
            33648 => Ok(Wrap::Mirror),
            _ => Err(format!("unsupported glTF {name} {code}")),
        };
        Ok(Self { mag, min, mip, wrap_s: wrap("wrapS", s)?, wrap_t: wrap("wrapT", t)? })
    }
}

/// Independent sampler settings for the five material map slots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MaterialSamplers {
    pub base_color: TextureSampler,
    pub emissive: TextureSampler,
    pub orm: TextureSampler,
    pub normal: TextureSampler,
    pub occlusion: TextureSampler,
}

/// Optional texture settings and data diagnostics shared by the two rendering backends.
#[derive(Clone, Copy, Debug, Default)]
pub struct MaterialTextureOptions<'a> {
    /// Entries are indexed by material ID; missing entries use the legacy sampler.
    pub samplers: &'a [MaterialSamplers],
    /// Optional separate occlusion texture and strength, indexed by material ID.
    pub occlusion: &'a [Option<MaterialOcclusionIn>],
    /// Output a separate authored-occlusion data buffer, not SSAO or simulated visibility.
    pub authored_occlusion_aov: bool,
    /// Request perturbed material normals in the raster Frame (rather than geometry normals).
    pub shading_normal_aov: bool,
}

/// Pixel footprint in normalized UV coordinates. Zero selects level 0; values are per actual
/// sample-grid step (a subsample step when supersampling).
pub(crate) type Footprint = [[f32; 2]; 2];

pub(crate) const LEVEL_ZERO: Footprint = [[0.0; 2]; 2];

// Bounded extra storage per texture, not counting the caller's decoded level zero. Refuse
// partial mip chains for very large/skewed images: use level zero if the full chain won't fit.
const MAX_MIP_BYTES: usize = 24 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Transfer {
    Srgb,
    Linear,
}

pub(crate) struct PreparedTexture<'a> {
    base: &'a TexIn,
    mips: Vec<TexIn>,
    sampler: TextureSampler,
    transfer: Transfer,
}

impl<'a> PreparedTexture<'a> {
    fn new(base: Option<&'a TexIn>, sampler: TextureSampler, transfer: Transfer) -> Option<Self> {
        let base = base?;
        let needed = base.width.checked_mul(base.height)?.checked_mul(4)?;
        if base.width == 0 || base.height == 0 || base.rgba.len() != needed {
            return None;
        }
        let mut mips = Vec::new();
        if sampler.mip != MipFilter::None && mip_fits(base.width, base.height) {
            loop {
                let last = mips.last().unwrap_or(base);
                if last.width == 1 && last.height == 1 {
                    break;
                }
                mips.push(downsample(last, transfer));
            }
        }
        Some(Self { base, mips, sampler, transfer })
    }

    fn uses_footprint(&self) -> bool {
        !self.mips.is_empty() || self.sampler.mag != self.sampler.min
    }

    pub(crate) fn sample(&self, uv: [f32; 2], footprint: Footprint) -> ([f32; 3], f32) {
        let s = self.sampler;
        let sample_level = |level, filter| {
            let image = if level == 0 { self.base } else { &self.mips[level - 1] };
            sample_level(image, uv, s.wrap_s, s.wrap_t, filter, self.transfer)
        };
        let value = if self.uses_footprint() {
            let w = self.base.width as f32;
            let h = self.base.height as f32;
            let len2 = |[u, v]: [f32; 2]| (u * w).powi(2) + (v * h).powi(2);
            let rho2 = len2(footprint[0]).max(len2(footprint[1]));
            if rho2 <= 1.0 || rho2.is_nan() {
                sample_level(0, s.mag)
            } else if self.mips.is_empty() {
                sample_level(0, s.min)
            } else {
                let lod = (0.5 * rho2.log2()).min(self.mips.len() as f32);
                match s.mip {
                    MipFilter::None => sample_level(0, s.min),
                    MipFilter::Nearest => sample_level(lod.round() as usize, s.min),
                    MipFilter::Linear => {
                        let lo = lod.floor() as usize;
                        let hi = (lo + 1).min(self.mips.len());
                        let t = lod - lo as f32;
                        let a = sample_level(lo, s.min);
                        if hi == lo || t == 0.0 { a } else { lerp(a, sample_level(hi, s.min), t) }
                    }
                }
            }
        } else {
            sample_level(0, s.mag)
        };
        ([value[0], value[1], value[2]], value[3])
    }
}

#[derive(Default)]
pub(crate) struct PreparedMaterial<'a> {
    pub(crate) base_color: Option<PreparedTexture<'a>>,
    pub(crate) emissive: Option<PreparedTexture<'a>>,
    pub(crate) orm: Option<PreparedTexture<'a>>,
    pub(crate) normal: Option<PreparedTexture<'a>>,
    occlusion: Option<PreparedTexture<'a>>,
    occlusion_strength: Option<f32>,
    uses_footprint: bool,
}

impl<'a> PreparedMaterial<'a> {
    pub(crate) fn new(
        base_color: Option<&'a TexIn>,
        emissive: Option<&'a TexIn>,
        orm: Option<&'a TexIn>,
        normal: Option<&'a TexIn>,
        id: usize,
        options: MaterialTextureOptions<'a>,
    ) -> Self {
        let s = options.samplers.get(id).copied().unwrap_or_default();
        let ao = options.occlusion.get(id).and_then(Option::as_ref);
        let orm = PreparedTexture::new(orm, s.orm, Transfer::Linear);
        let separate_ao = ao.and_then(|a| a.texture.as_ref());
        let mut maps = Self {
            base_color: PreparedTexture::new(base_color, s.base_color, Transfer::Srgb),
            emissive: PreparedTexture::new(emissive, s.emissive, Transfer::Srgb),
            orm,
            normal: PreparedTexture::new(normal, s.normal, Transfer::Linear),
            occlusion: PreparedTexture::new(separate_ao, s.occlusion, Transfer::Linear),
            occlusion_strength: ao.map(|a| {
                if a.strength.is_finite() { a.strength.clamp(0.0, 1.0) } else { 1.0 }
            }),
            uses_footprint: false,
        };
        maps.uses_footprint = [
            &maps.base_color, &maps.emissive, &maps.orm, &maps.normal, &maps.occlusion,
        ].into_iter().any(|t| t.as_ref().is_some_and(PreparedTexture::uses_footprint));
        maps
    }

    pub(crate) fn uses_footprint(&self) -> bool {
        self.uses_footprint
    }

    pub(crate) fn authored_occlusion(&self, uv: [f32; 2], footprint: Footprint, packed_r: Option<f32>) -> f32 {
        let strength = self.occlusion_strength.unwrap_or(1.0);
        if strength == 0.0 {
            return 1.0;
        }
        let visibility = if let Some(tex) = &self.occlusion {
            tex.sample(uv, footprint).0[0]
        } else if let Some(r) = packed_r {
            r
        } else {
            self.orm.as_ref().map_or(1.0, |tex| tex.sample(uv, footprint).0[0])
        };
        1.0 - strength * (1.0 - visibility)
    }
}

fn mip_fits(mut w: usize, mut h: usize) -> bool {
    let mut n = 0usize;
    while w > 1 || h > 1 {
        let nw = (w / 2).max(1);
        let nh = (h / 2).max(1);
        // Area-filter coordinate products must also fit on a 32-bit target.
        if w.checked_mul(nw).is_none() || h.checked_mul(nh).is_none() {
            return false;
        }
        (w, h) = (nw, nh);
        let Some(total) = w.checked_mul(h)
            .and_then(|area| area.checked_mul(4))
            .and_then(|bytes| n.checked_add(bytes))
        else { return false; };
        n = total;
        if n > MAX_MIP_BYTES { return false; }
    }
    true
}

fn srgb_lut() -> &'static [f32; 256] {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    LUT.get_or_init(|| std::array::from_fn(|i| srgb_to_linear(i as f32 / 255.0)))
}

fn fetch(tex: &TexIn, x: usize, y: usize, transfer: Transfer) -> [f32; 4] {
    let i = (y * tex.width + x) * 4;
    let px = &tex.rgba[i..i + 4];
    // All alpha and data channels are linear, regardless of PNG metadata.
    if transfer == Transfer::Srgb {
        let lut = srgb_lut();
        [lut[px[0] as usize], lut[px[1] as usize], lut[px[2] as usize], px[3] as f32 / 255.0]
    } else {
        std::array::from_fn(|ch| px[ch] as f32 / 255.0)
    }
}

fn downsample(src: &TexIn, transfer: Transfer) -> TexIn {
    let width = (src.width / 2).max(1);
    let height = (src.height / 2).max(1);
    let mut rgba = Vec::with_capacity(width * height * 4);
    // Area-weight the odd-dimension edge and centre texels instead of dropping a row/column.
    // Coordinates are in units of 1/width (x) and 1/height (y) of a parent-level texel.
    let weight_sum = (src.width * src.height) as f32;
    for y in 0..height {
        let ya = y * src.height;
        let yb = (y + 1) * src.height;
        for x in 0..width {
            let xa = x * src.width;
            let xb = (x + 1) * src.width;
            let mut sum = [0.0_f32; 4];
            for sy in ya / height..yb.div_ceil(height) {
                let wy = (yb.min((sy + 1) * height) - ya.max(sy * height)) as f32;
                for sx in xa / width..xb.div_ceil(width) {
                    let wx = (xb.min((sx + 1) * width) - xa.max(sx * width)) as f32;
                    let px = fetch(src, sx, sy, transfer);
                    for k in 0..4 { sum[k] += px[k] * wx * wy; }
                }
            }
            for (k, value) in sum.into_iter().enumerate() {
                let averaged = value / weight_sum;
                let encoded = if transfer == Transfer::Srgb && k < 3 {
                    linear_to_srgb(averaged)
                } else {
                    averaged
                };
                rgba.push((encoded.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
        }
    }
    TexIn { width, height, rgba }
}

fn fold_coord(x: f32, wrap: Wrap) -> f32 {
    let x = if x.is_finite() { x } else { 0.0 };
    match wrap {
        Wrap::Repeat => x - x.floor(),
        Wrap::Clamp => x.clamp(0.0, 1.0),
        Wrap::Mirror => 1.0 - (x.rem_euclid(2.0) - 1.0).abs(),
    }
}

fn address(i: isize, len: usize, wrap: Wrap) -> usize {
    match wrap {
        Wrap::Repeat => i.rem_euclid(len as isize) as usize,
        Wrap::Clamp | Wrap::Mirror => i.clamp(0, len as isize - 1) as usize,
    }
}

fn lerp(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn sample_level(
    tex: &TexIn,
    uv: [f32; 2],
    wrap_s: Wrap,
    wrap_t: Wrap,
    filter: TexelFilter,
    transfer: Transfer,
) -> [f32; 4] {
    let x = fold_coord(uv[0], wrap_s) * tex.width as f32;
    let y = fold_coord(uv[1], wrap_t) * tex.height as f32;
    if filter == TexelFilter::Nearest {
        return fetch(tex, address(x.floor() as isize, tex.width, wrap_s),
            address(y.floor() as isize, tex.height, wrap_t), transfer);
    }
    let fx = x - 0.5;
    let fy = y - 0.5;
    let x0 = fx.floor();
    let y0 = fy.floor();
    let tx = fx - x0;
    let ty = fy - y0;
    let i = x0 as isize;
    let j = y0 as isize;
    let x0 = address(i, tex.width, wrap_s);
    let x1 = address(i + 1, tex.width, wrap_s);
    let y0 = address(j, tex.height, wrap_t);
    let y1 = address(j + 1, tex.height, wrap_t);
    lerp(
        lerp(fetch(tex, x0, y0, transfer), fetch(tex, x1, y0, transfer), tx),
        lerp(fetch(tex, x0, y1, transfer), fetch(tex, x1, y1, transfer), tx),
        ty,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gray_strip(v: &[u8]) -> TexIn {
        TexIn { width: v.len(), height: 1, rgba: v.iter().flat_map(|&r| [r, r, r, r]).collect() }
    }

    #[test]
    fn clamp_repeat_mirror_work_at_and_beyond_the_atlas_edge() {
        let src = gray_strip(&[0, 255]);
        let tap = |wrap, u| {
            let s = TextureSampler::from_gltf([9729, 9729, wrap, 33071]).unwrap();
            PreparedTexture::new(Some(&src), s, Transfer::Linear).unwrap().sample([u, 0.5], LEVEL_ZERO).0[0]
        };
        assert_eq!(tap(33071, -0.25), 0.0);
        assert_eq!(tap(33071, 1.25), 1.0);
        assert_eq!(tap(10497, 0.0), 0.5);
        assert_eq!(tap(10497, -0.25), 1.0);
        assert_eq!(tap(10497, 1.25), 0.0);
        assert_eq!(tap(33648, -0.25), 0.0);
        assert_eq!(tap(33648, 1.25), 1.0);
        assert_eq!(tap(33648, 1.0), 1.0);
        assert_eq!(tap(33648, 2.0), 0.0);
    }

    #[test]
    fn color_decodes_before_interpolation_but_alpha_and_data_stay_linear() {
        let src = gray_strip(&[32, 224]);
        let sample = |transfer| {
            PreparedTexture::new(Some(&src), TextureSampler::default(), transfer)
                .unwrap().sample([0.5, 0.5], LEVEL_ZERO)
        };
        let expected = 0.5 * (srgb_to_linear(32.0 / 255.0) + srgb_to_linear(224.0 / 255.0));
        assert!((sample(Transfer::Srgb).0[0] - expected).abs() < 1e-6);
        assert!((sample(Transfer::Linear).0[0] - 128.0 / 255.0).abs() < 1e-6);
        assert_eq!(sample(Transfer::Srgb).1, sample(Transfer::Linear).1);
    }

    #[test]
    fn mip_levels_area_average_odd_width_and_trilinear_interpolates_in_linear_space() {
        let src = gray_strip(&[0, 0, 255]);
        let sampler = TextureSampler::from_gltf([9729, 9987, 33071, 33071]).unwrap();
        let color = PreparedTexture::new(Some(&src), sampler, Transfer::Srgb).unwrap();
        let data = PreparedTexture::new(Some(&src), sampler, Transfer::Linear).unwrap();
        let foot = |texels: f32| [[texels / 3.0, 0.0], [0.0, 0.0]];
        let coarse = color.sample([0.18, 0.5], foot(2.0)).0[0];
        assert!((coarse - 1.0 / 3.0).abs() < 0.004, "{coarse}");
        assert!((data.sample([0.18, 0.5], foot(2.0)).0[0] - 1.0 / 3.0).abs() < 1e-6);
        let half = color.sample([0.18, 0.5], foot(2.0_f32.sqrt())).0[0];
        assert!((half - coarse * 0.5).abs() < 1e-6);
        assert_eq!(color.sample([0.18, 0.5], LEVEL_ZERO).0[0], 0.0);
    }

    #[test]
    fn nearest_minification_and_legacy_sampler_are_distinct() {
        let src = gray_strip(&[0, 255]);
        let s = TextureSampler::from_gltf([9729, 9728, 33071, 33071]).unwrap();
        let img = PreparedTexture::new(Some(&src), s, Transfer::Linear).unwrap();
        let minified = [[2.0, 0.0], [0.0, 0.0]];
        assert_eq!(img.sample([0.45, 0.0], minified).0[0], 0.0);
        assert!(img.sample([0.45, 0.0], LEVEL_ZERO).0[0] > 0.3);
        let no_sampler = PreparedTexture::new(Some(&src), TextureSampler::default(), Transfer::Linear).unwrap();
        assert_eq!(no_sampler.sample([0.45, 0.5], minified), no_sampler.sample([0.45, 0.5], LEVEL_ZERO));
        assert!(no_sampler.mips.is_empty());
    }

    #[test]
    fn invalid_texture_bytes_and_sampler_codes_are_not_sampled() {
        let src = TexIn { width: 2, height: 1, rgba: vec![1, 2] };
        assert!(PreparedTexture::new(Some(&src), TextureSampler::default(), Transfer::Linear).is_none());
        assert!(TextureSampler::from_gltf([1234, 0, 0, 0]).unwrap_err().contains("magFilter"));
        assert!(TextureSampler::from_gltf([0, 1234, 0, 0]).unwrap_err().contains("minFilter"));
        assert!(TextureSampler::from_gltf([0, 0, 1234, 0]).unwrap_err().contains("wrapS"));
        assert!(!mip_fits(1 << 24, 1));
        assert!(mip_fits(4096, 4096));
    }
}
