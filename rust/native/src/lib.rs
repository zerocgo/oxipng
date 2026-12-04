#[scarf::bridge]
pub mod oxipng {
    use ::oxipng::{BitDepth, ColorType, Deflater, RawImage, ZopfliOptions};
    use scarf::OwnedBytes;

    #[scarf(export)]
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum StripChunks {
        None,
        Safe,
        All,
    }

    #[scarf(export)]
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum OxipngError {
        Optimize(String),
        InvalidLevel(u8),
        InvalidDimensions { width: u32, height: u32 },
        BufferTooSmall { need: usize, got: usize },
    }

    #[scarf(record)]
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Options {
        pub level: u8,
        pub strip: StripChunks,
        pub optimize_alpha: bool,
        pub bit_depth_reduction: bool,
        pub color_type_reduction: bool,
        pub palette_reduction: bool,
        pub grayscale_reduction: bool,
        pub interlace: Option<bool>,
        pub use_zopfli: bool,
    }

    fn build_options(opts: Options) -> Result<::oxipng::Options, OxipngError> {
        if opts.level > 6 {
            return Err(OxipngError::InvalidLevel(opts.level));
        }

        let mut out = ::oxipng::Options::from_preset(opts.level);
        out.strip = match opts.strip {
            StripChunks::None => ::oxipng::StripChunks::None,
            StripChunks::Safe => ::oxipng::StripChunks::Safe,
            StripChunks::All => ::oxipng::StripChunks::All,
        };
        out.optimize_alpha = opts.optimize_alpha;
        out.bit_depth_reduction = opts.bit_depth_reduction;
        out.color_type_reduction = opts.color_type_reduction;
        out.palette_reduction = opts.palette_reduction;
        out.grayscale_reduction = opts.grayscale_reduction;
        out.interlace = opts.interlace;
        if opts.interlace == Some(true) {
            out.force = true;
        }
        if opts.use_zopfli {
            out.deflater = Deflater::Zopfli(ZopfliOptions::default());
        }
        Ok(out)
    }

    #[scarf(export)]
    pub fn optimize_from_memory(png_data: &[u8], opts: Options) -> Result<OwnedBytes, OxipngError> {
        let oxipng_opts = build_options(opts)?;
        let out = ::oxipng::optimize_from_memory(png_data, &oxipng_opts)
            .map_err(|e| OxipngError::Optimize(e.to_string()))?;
        Ok(OwnedBytes::new(out))
    }

    #[scarf(export)]
    pub fn optimize_rgba(
        width: u32,
        height: u32,
        rgba: &[u8],
        opts: Options,
    ) -> Result<OwnedBytes, OxipngError> {
        let oxipng_opts = build_options(opts)?;
        if width == 0 || height == 0 {
            return Err(OxipngError::InvalidDimensions { width, height });
        }
        let need = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or(OxipngError::InvalidDimensions { width, height })?;
        if rgba.len() < need {
            return Err(OxipngError::BufferTooSmall {
                need,
                got: rgba.len(),
            });
        }
        let raw = RawImage::new(
            width,
            height,
            ColorType::RGBA,
            BitDepth::Eight,
            rgba[..need].to_vec(),
        )
        .map_err(|e| OxipngError::Optimize(e.to_string()))?;
        let out = raw
            .create_optimized_png(&oxipng_opts)
            .map_err(|e| OxipngError::Optimize(e.to_string()))?;
        Ok(OwnedBytes::new(out))
    }
}

#[cfg(test)]
mod tests {
    use super::oxipng::{Options, OxipngError, StripChunks, optimize_from_memory, optimize_rgba};

    const PNG_SIG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

    fn default_opts() -> Options {
        Options {
            level: 2,
            strip: StripChunks::Safe,
            optimize_alpha: false,
            bit_depth_reduction: true,
            color_type_reduction: true,
            palette_reduction: true,
            grayscale_reduction: true,
            interlace: None,
            use_zopfli: false,
        }
    }

    fn sample_rgba(width: u32, height: u32) -> Vec<u8> {
        let mut buf = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let r = ((x * 4) % 256) as u8;
                let g = ((y * 4) % 256) as u8;
                let b = (((x + y) * 2) % 256) as u8;
                let a = if (x + y) % 16 == 0 { 0 } else { 255 };
                buf.extend_from_slice(&[r, g, b, a]);
            }
        }
        buf
    }

    #[test]
    fn encodes_and_reoptimizes_rgba() {
        let rgba = sample_rgba(32, 32);
        let mut fast = default_opts();
        fast.level = 0;
        let encoded = optimize_rgba(32, 32, &rgba, fast).unwrap();
        assert!(encoded.starts_with(&PNG_SIG));

        let reopt = optimize_from_memory(&encoded, default_opts()).unwrap();
        assert!(reopt.starts_with(&PNG_SIG));
        assert!(reopt.len() <= encoded.len());
    }

    #[test]
    fn supports_zopfli_and_interlace() {
        let rgba = sample_rgba(16, 16);
        let mut opts = default_opts();
        opts.use_zopfli = true;
        opts.interlace = Some(true);
        let png = optimize_rgba(16, 16, &rgba, opts).unwrap();
        assert!(png.starts_with(&PNG_SIG));
        // Byte 28 in a standard PNG is IHDR interlace method (1 = Adam7).
        assert_eq!(png[28], 1);

        let mut unlace = default_opts();
        unlace.interlace = Some(false);
        let non_interlaced = optimize_from_memory(&png, unlace).unwrap();
        assert_eq!(non_interlaced[28], 0);
    }

    #[test]
    fn validates_errors() {
        let mut bad_level = default_opts();
        bad_level.level = 99;
        assert_eq!(
            optimize_from_memory(&PNG_SIG, bad_level).unwrap_err(),
            OxipngError::InvalidLevel(99)
        );
        assert_eq!(
            optimize_rgba(4, 4, &[0; 64], bad_level).unwrap_err(),
            OxipngError::InvalidLevel(99)
        );

        assert_eq!(
            optimize_rgba(0, 8, &[], default_opts()).unwrap_err(),
            OxipngError::InvalidDimensions {
                width: 0,
                height: 8
            }
        );

        assert_eq!(
            optimize_rgba(8, 8, &[0; 16], default_opts()).unwrap_err(),
            OxipngError::BufferTooSmall { need: 256, got: 16 }
        );

        let err = optimize_from_memory(b"not a png", default_opts()).unwrap_err();
        assert!(matches!(err, OxipngError::Optimize(_)));
    }
}
