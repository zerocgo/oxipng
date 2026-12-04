use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use std::thread;

struct OffloadState<T> {
    result: Option<T>,
    waker: Option<Waker>,
}

struct OffloadFuture<F, T> {
    job: Option<F>,
    state: Arc<Mutex<OffloadState<T>>>,
}

impl<F, T> Unpin for OffloadFuture<F, T> {}

impl<F, T> OffloadFuture<F, T>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    fn new(job: F) -> Self {
        Self {
            job: Some(job),
            state: Arc::new(Mutex::new(OffloadState {
                result: None,
                waker: None,
            })),
        }
    }
}

impl<F, T> Future for OffloadFuture<F, T>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    type Output = T;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(value) = state.result.take() {
                return Poll::Ready(value);
            }
            state.waker = Some(cx.waker().clone());
        }

        if let Some(job) = self.job.take() {
            let state = Arc::clone(&self.state);
            thread::spawn(move || {
                let value = job();
                let waker = {
                    let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                    guard.result = Some(value);
                    guard.waker.take()
                };
                if let Some(waker) = waker {
                    waker.wake();
                }
            });
        }

        Poll::Pending
    }
}

#[allow(clippy::needless_pass_by_value)]
#[scarf::bridge]
pub mod oxipng {
    use ::oxipng::{BitDepth, ColorType, Deflater, IndexSet, RawImage, ZopfliOptions};
    use scarf::OwnedBytes;

    use super::OffloadFuture;

    #[scarf(export)]
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum StripChunks {
        None,
        Safe,
        All,
        Keep(Vec<String>),
        Strip(Vec<String>),
    }

    #[scarf(export)]
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum OxipngError {
        Optimize(String),
        InvalidLevel(u8),
        InvalidChunk(String),
        InvalidDimensions { width: u32, height: u32 },
        BufferTooSmall { need: usize, got: usize },
    }

    #[scarf(record)]
    #[derive(Clone, Debug, PartialEq, Eq)]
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

    fn parse_chunk_names(names: &[String]) -> Result<IndexSet<[u8; 4]>, OxipngError> {
        let mut set = IndexSet::with_capacity(names.len());
        for name in names {
            let Ok(chunk): Result<[u8; 4], _> = name.as_bytes().try_into() else {
                return Err(OxipngError::InvalidChunk(name.clone()));
            };
            if !chunk.is_ascii() {
                return Err(OxipngError::InvalidChunk(name.clone()));
            }
            set.insert(chunk);
        }
        Ok(set)
    }

    fn build_options(opts: &Options) -> Result<::oxipng::Options, OxipngError> {
        if opts.level > 6 {
            return Err(OxipngError::InvalidLevel(opts.level));
        }

        let mut out = ::oxipng::Options::from_preset(opts.level);
        out.strip = match &opts.strip {
            StripChunks::None => ::oxipng::StripChunks::None,
            StripChunks::Safe => ::oxipng::StripChunks::Safe,
            StripChunks::All => ::oxipng::StripChunks::All,
            StripChunks::Keep(names) => ::oxipng::StripChunks::Keep(parse_chunk_names(names)?),
            StripChunks::Strip(names) => ::oxipng::StripChunks::Strip(parse_chunk_names(names)?),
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

    fn checked_rgba_len(width: u32, height: u32) -> Result<usize, OxipngError> {
        if width == 0 || height == 0 {
            return Err(OxipngError::InvalidDimensions { width, height });
        }
        (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or(OxipngError::InvalidDimensions { width, height })
    }

    fn encode_raw_rgba(
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        oxipng_opts: &::oxipng::Options,
    ) -> Result<OwnedBytes, OxipngError> {
        let raw = RawImage::new(width, height, ColorType::RGBA, BitDepth::Eight, rgba)
            .map_err(|e| OxipngError::Optimize(e.to_string()))?;
        let out = raw
            .create_optimized_png(oxipng_opts)
            .map_err(|e| OxipngError::Optimize(e.to_string()))?;
        Ok(OwnedBytes::new(out))
    }

    #[scarf(export)]
    pub fn optimize_from_memory(png_data: &[u8], opts: Options) -> Result<OwnedBytes, OxipngError> {
        let oxipng_opts = build_options(&opts)?;
        let out = ::oxipng::optimize_from_memory(png_data, &oxipng_opts)
            .map_err(|e| OxipngError::Optimize(e.to_string()))?;
        Ok(OwnedBytes::new(out))
    }

    #[scarf(export)]
    pub async fn optimize_from_memory_async(
        png_data: Vec<u8>,
        opts: Options,
    ) -> Result<OwnedBytes, OxipngError> {
        OffloadFuture::new(move || optimize_from_memory(&png_data, opts)).await
    }

    #[scarf(export)]
    pub fn optimize_rgba(
        width: u32,
        height: u32,
        rgba: &[u8],
        opts: Options,
    ) -> Result<OwnedBytes, OxipngError> {
        let oxipng_opts = build_options(&opts)?;
        let need = checked_rgba_len(width, height)?;
        if rgba.len() < need {
            return Err(OxipngError::BufferTooSmall {
                need,
                got: rgba.len(),
            });
        }
        encode_raw_rgba(width, height, rgba[..need].to_vec(), &oxipng_opts)
    }

    #[scarf(export)]
    pub async fn optimize_rgba_async(
        width: u32,
        height: u32,
        mut rgba: Vec<u8>,
        opts: Options,
    ) -> Result<OwnedBytes, OxipngError> {
        OffloadFuture::new(move || {
            let oxipng_opts = build_options(&opts)?;
            let need = checked_rgba_len(width, height)?;
            if rgba.len() < need {
                return Err(OxipngError::BufferTooSmall {
                    need,
                    got: rgba.len(),
                });
            }
            rgba.truncate(need);
            encode_raw_rgba(width, height, rgba, &oxipng_opts)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::pin::pin;
    use std::sync::{Arc, Condvar, Mutex};
    use std::task::{Context, Poll, Wake, Waker};

    use super::oxipng::{
        Options, OxipngError, StripChunks, optimize_from_memory, optimize_from_memory_async,
        optimize_rgba, optimize_rgba_async,
    };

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

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &byte in data {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
        !crc
    }

    fn make_chunk(name: [u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut chunk = Vec::with_capacity(12 + payload.len());
        chunk.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        chunk.extend_from_slice(&name);
        chunk.extend_from_slice(payload);
        let crc = crc32(&chunk[4..]);
        chunk.extend_from_slice(&crc.to_be_bytes());
        chunk
    }

    fn inject_after_ihdr(png: &[u8], name: [u8; 4], payload: &[u8]) -> Vec<u8> {
        // PNG signature (8 bytes) + IHDR chunk (4 len + 4 type + 13 data + 4
        // crc = 25 bytes).
        const AFTER_IHDR: usize = 33;
        let chunk = make_chunk(name, payload);
        let mut out = Vec::with_capacity(png.len() + chunk.len());
        out.extend_from_slice(&png[..AFTER_IHDR]);
        out.extend_from_slice(&chunk);
        out.extend_from_slice(&png[AFTER_IHDR..]);
        out
    }

    fn inject_before_iend(png: &[u8], name: [u8; 4], payload: &[u8]) -> Vec<u8> {
        const IEND_LEN: usize = 12;
        let split = png.len() - IEND_LEN;
        let chunk = make_chunk(name, payload);
        let mut out = Vec::with_capacity(png.len() + chunk.len());
        out.extend_from_slice(&png[..split]);
        out.extend_from_slice(&chunk);
        out.extend_from_slice(&png[split..]);
        out
    }

    fn has_chunk(png: &[u8], name: [u8; 4]) -> bool {
        let mut pos = PNG_SIG.len();
        while pos + 12 <= png.len() {
            let len = u32::from_be_bytes(png[pos..pos + 4].try_into().unwrap()) as usize;
            let chunk_name = &png[pos + 4..pos + 8];
            if chunk_name == name {
                return true;
            }
            pos += 12 + len;
        }
        false
    }

    fn block_on<F: Future>(fut: F) -> F::Output {
        struct Notify {
            ready: Mutex<bool>,
            cvar: Condvar,
        }
        impl Wake for Notify {
            fn wake(self: Arc<Self>) {
                let mut ready = self.ready.lock().unwrap();
                *ready = true;
                self.cvar.notify_one();
            }
        }
        let notify = Arc::new(Notify {
            ready: Mutex::new(false),
            cvar: Condvar::new(),
        });
        let waker = Waker::from(Arc::clone(&notify));
        let mut cx = Context::from_waker(&waker);
        let mut fut = pin!(fut);
        loop {
            match fut.as_mut().poll(&mut cx) {
                Poll::Ready(out) => return out,
                Poll::Pending => {
                    let mut ready = notify.ready.lock().unwrap();
                    while !*ready {
                        ready = notify.cvar.wait(ready).unwrap();
                    }
                    *ready = false;
                }
            }
        }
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
    fn strip_chunks_keep_and_strip() {
        let rgba = sample_rgba(16, 16);
        let base = optimize_rgba(16, 16, &rgba, default_opts()).unwrap();
        let with_srgb = inject_after_ihdr(&base, *b"sRGB", &[0]);
        let with_both = inject_before_iend(&with_srgb, *b"tEXt", b"Comment\0hello");
        assert!(has_chunk(&with_both, *b"sRGB"));
        assert!(has_chunk(&with_both, *b"tEXt"));

        let mut keep_srgb = default_opts();
        keep_srgb.strip = StripChunks::Keep(vec!["sRGB".to_string()]);
        let kept_srgb = optimize_from_memory(&with_both, keep_srgb).unwrap();
        assert!(has_chunk(&kept_srgb, *b"sRGB"));
        assert!(!has_chunk(&kept_srgb, *b"tEXt"));

        let mut strip_text = default_opts();
        strip_text.strip = StripChunks::Strip(vec!["tEXt".to_string()]);
        let stripped_text = optimize_from_memory(&with_both, strip_text).unwrap();
        assert!(has_chunk(&stripped_text, *b"sRGB"));
        assert!(!has_chunk(&stripped_text, *b"tEXt"));

        let mut strip_srgb = default_opts();
        strip_srgb.strip = StripChunks::Strip(vec!["sRGB".to_string()]);
        let stripped_srgb = optimize_from_memory(&with_both, strip_srgb).unwrap();
        assert!(!has_chunk(&stripped_srgb, *b"sRGB"));
        assert!(has_chunk(&stripped_srgb, *b"tEXt"));
    }

    #[test]
    fn async_optimize_matches_sync() {
        let rgba = sample_rgba(24, 24);
        let sync_png = optimize_rgba(24, 24, &rgba, default_opts()).unwrap();
        let async_png = block_on(optimize_rgba_async(24, 24, rgba, default_opts())).unwrap();
        assert_eq!(async_png.as_slice(), sync_png.as_slice());

        let sync_reopt = optimize_from_memory(&sync_png, default_opts()).unwrap();
        let async_reopt = block_on(optimize_from_memory_async(
            sync_png.to_vec(),
            default_opts(),
        ))
        .unwrap();
        assert_eq!(async_reopt.as_slice(), sync_reopt.as_slice());
    }

    #[test]
    fn validates_errors() {
        let mut bad_level = default_opts();
        bad_level.level = 99;
        assert_eq!(
            optimize_from_memory(&PNG_SIG, bad_level.clone()).unwrap_err(),
            OxipngError::InvalidLevel(99)
        );
        assert_eq!(
            optimize_rgba(4, 4, &[0; 64], bad_level).unwrap_err(),
            OxipngError::InvalidLevel(99)
        );

        let mut bad_keep = default_opts();
        bad_keep.strip = StripChunks::Keep(vec!["BAD".to_string()]);
        assert_eq!(
            optimize_from_memory(&PNG_SIG, bad_keep).unwrap_err(),
            OxipngError::InvalidChunk("BAD".to_string())
        );

        let mut bad_strip_len = default_opts();
        bad_strip_len.strip = StripChunks::Strip(vec!["TOOLONG".to_string()]);
        assert_eq!(
            optimize_from_memory(&PNG_SIG, bad_strip_len).unwrap_err(),
            OxipngError::InvalidChunk("TOOLONG".to_string())
        );

        let mut bad_non_ascii = default_opts();
        // 4 bytes in UTF-8 ("é" is 2 bytes + "ab" is 2 bytes), must be rejected
        // because non-ASCII.
        bad_non_ascii.strip = StripChunks::Keep(vec!["éab".to_string()]);
        assert_eq!(
            optimize_from_memory(&PNG_SIG, bad_non_ascii).unwrap_err(),
            OxipngError::InvalidChunk("éab".to_string())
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
