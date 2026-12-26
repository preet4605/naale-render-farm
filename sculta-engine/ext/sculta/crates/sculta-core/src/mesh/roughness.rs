//! Independent artist-authored roughness, lowered to one ordinary glTF ORM map.
//!
//! Keeping the conversion at material load time (before either renderer) preserves the
//! texture's normal UV, filter, mip, and color-space behavior and works for GLB exports.
use super::Texture;
use sculta_tex::png::Rgba8;

const MAX_ROUGHNESS_PIXELS: u64 = 16_777_216;

fn data_texture(texture: &Texture, slot: &str) -> Result<Rgba8, String> {
    let result = match texture.mime {
        "image/png" => sculta_tex::png::decode_png(&texture.data, MAX_ROUGHNESS_PIXELS)
            .map_err(|e| e.to_string()),
        "image/jpeg" | "image/jpg" => {
            sculta_tex::jpeg::decode_jpeg(&texture.data, MAX_ROUGHNESS_PIXELS)
                .map_err(|e| e.to_string())
        }
        _ => Err(format!("unsupported MIME type '{}'", texture.mime)),
    };
    result.map_err(|e| format!("{slot} '{}': {e}", texture.name))
}

impl Texture {
    /// Store linear grayscale in the G channel. Without an existing ORM the neutral R/B
    /// bytes leave AO and the material's metallic factor unchanged. A supplied ORM keeps
    /// its original R/B/A and sampler; silently resampling data or changing wraps is not OK.
    pub fn pack_roughness(&self, packed: Option<&Texture>) -> Result<Texture, String> {
        let mut rough = data_texture(self, "roughness_tex")?;
        if rough
            .data
            .chunks_exact(4)
            .any(|p| p[0] != p[1] || p[1] != p[2])
        {
            return Err(format!(
                "roughness_tex '{}' must be grayscale (R=G=B); use orm_tex for packed data",
                self.name
            ));
        }
        let sampler = if let Some(packed) = packed {
            if self.sampler != [0; 4] && self.sampler != packed.sampler {
                return Err("roughness_tex and orm_tex have incompatible explicit samplers".into());
            }
            let other = data_texture(packed, "orm_tex")?;
            if rough.width != other.width || rough.height != other.height {
                return Err(format!("roughness_tex '{}' is {}x{} but orm_tex '{}' is {}x{}; use matching dimensions", self.name, rough.width, rough.height, packed.name, other.width, other.height));
            }
            for (dst, src) in rough
                .data
                .chunks_exact_mut(4)
                .zip(other.data.chunks_exact(4))
            {
                // Already gray: dst[1] is the unmodified authored linear value.
                dst[0] = src[0];
                dst[2] = src[2];
                dst[3] = src[3];
            }
            packed.sampler
        } else {
            for dst in rough.data.chunks_exact_mut(4) {
                dst[0] = 255;
                dst[2] = 255;
                dst[3] = 255;
            }
            self.sampler
        };
        let bytes = sculta_tex::png_encode::encode_png_rgba8(
            rough.width as usize,
            rough.height as usize,
            &rough.data,
        )
        .map_err(|e| format!("roughness_tex '{}': {e}", self.name))?;
        Ok(Texture {
            name: format!("{}_packed_orm.png", self.name),
            mime: "image/png",
            data: bytes.into(),
            sampler,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tex(name: &str, pixels: &[[u8; 4]], sampler: [u16; 4]) -> Texture {
        Texture {
            name: name.into(),
            mime: "image/png",
            sampler,
            data: sculta_tex::png_encode::encode_png_rgba8(pixels.len(), 1, &pixels.concat())
                .unwrap()
                .into(),
        }
    }

    #[test]
    fn native_roughness_linear_g_preserves_ao_metal_sampler_and_neutral_defaults() {
        let gray = tex(
            "gray",
            &[[8, 8, 8, 19], [128, 128, 128, 1], [245, 245, 245, 30]],
            [0; 4],
        );
        let sampler = [9729, 9987, 33071, 33648];
        let orm = tex(
            "data",
            &[[3, 255, 223, 0], [77, 255, 124, 3], [206, 1, 9, 241]],
            sampler,
        );
        let packed = gray.pack_roughness(Some(&orm)).unwrap();
        assert_eq!(packed.sampler, sampler);
        assert_eq!(
            data_texture(&packed, "test").unwrap().data,
            [[3, 8, 223, 0], [77, 128, 124, 3], [206, 245, 9, 241]].concat()
        );
        let alone = gray.pack_roughness(None).unwrap();
        assert_eq!(
            data_texture(&alone, "test").unwrap().data,
            [
                [255, 8, 255, 255],
                [255, 128, 255, 255],
                [255, 245, 255, 255]
            ]
            .concat()
        );
        let repeated = gray.pack_roughness(Some(&orm)).unwrap();
        assert_eq!(repeated.data, packed.data);
    }

    #[test]
    fn native_roughness_does_not_guess_channels_resize_or_mix_sampler_filters() {
        let gray = tex("gray", &[[128, 128, 128, 255]], [9728, 0, 33071, 33071]);
        let colored = tex("color", &[[1, 2, 3, 255]], [0; 4]);
        assert!(colored
            .pack_roughness(None)
            .unwrap_err()
            .contains("grayscale"));
        assert!(gray
            .pack_roughness(Some(&colored))
            .unwrap_err()
            .contains("samplers"));
        let bigger = tex("wide", &[[1, 2, 3, 255]; 2], gray.sampler);
        assert!(gray
            .pack_roughness(Some(&bigger))
            .unwrap_err()
            .contains("dimensions"));
    }
}
