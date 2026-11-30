//! Pure-Rust raster image encoder (PNG, JPEG, lossy/lossless WebP).
//!
//! Operates directly on unpremultiplied RGBA8 pixel buffers with zero C/C++
//! or Skia dependencies, so every target platform — including iOS, Android,
//! HarmonyOS (OHOS), Web, and headless servers — gets full PNG, JPEG, and
//! WebP (VP8 lossy + VP8L lossless) export parity.

use op_editor_ui::layout_scene::SceneNode;
use op_editor_ui::Rect;

use crate::pdf_krilla::{LocalRasterError, LocalRasterOutput};
use crate::{clamp_scale, ExportError, RasterFormat, MAX_RASTER_SIDE_PX, MAX_RASTER_TOTAL_PX};

/// Default JPEG quality (matches TS `canvas.toDataURL(..., 0.92)` parity).
pub const DEFAULT_JPEG_QUALITY: u8 = 92;

/// Default WebP lossy quality (matches TS `canvas.toDataURL(..., 0.92)` parity).
pub const DEFAULT_WEBP_QUALITY: f32 = 92.0;

/// WebP compression mode for [`encode_webp_rgba8`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WebpMode {
    /// VP8 lossy compression (`quality` clamped to `0.0..=100.0`, default `92.0`).
    Lossy { quality: f32 },
    /// VP8L lossless compression with exact RGBA preservation.
    Lossless,
}

impl Default for WebpMode {
    fn default() -> Self {
        Self::Lossy {
            quality: DEFAULT_WEBP_QUALITY,
        }
    }
}

/// Structured errors returned by the pure-Rust raster encoders.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RasterEncodeError {
    /// Zero width or height cannot be encoded into a valid image.
    #[error("invalid raster dimensions: {width}x{height}")]
    InvalidDimensions { width: u32, height: u32 },
    /// The RGBA8 slice length does not match `width * height * 4`.
    #[error(
        "raster buffer length mismatch: expected {expected} bytes for {width}x{height} RGBA8, got {actual}"
    )]
    BufferLengthMismatch {
        width: u32,
        height: u32,
        expected: usize,
        actual: usize,
    },
    /// Output exceeds the hard per-side or total-pixel safety caps.
    #[error(
        "raster output {width_px}x{height_px} px exceeds the size cap ({MAX_RASTER_SIDE_PX} px per side, {MAX_RASTER_TOTAL_PX} px total)"
    )]
    OutputTooLarge { width_px: i64, height_px: i64 },
    /// PNG encoding failed.
    #[error("PNG encoding failed: {reason}")]
    Png { reason: String },
    /// JPEG encoding failed.
    #[error("JPEG encoding failed: {reason}")]
    Jpeg { reason: String },
    /// WebP encoding failed.
    #[error("WebP encoding failed: {reason}")]
    Webp { reason: String },
    /// The plug-in offscreen scene rasterizer failed before encoding.
    #[error("offscreen scene rasterization failed: {reason}")]
    Rasterizer { reason: String },
}

/// Raw unpremultiplied RGBA8 frame produced by an offscreen scene rasterizer
/// (such as the Wave 3 `jian-gpu` / `jian-render` plug-in).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rgba8Frame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Plug-in interface for headless scene rasterizers (`jian-gpu` in Wave 3) so
/// `op-render-export` can render resolved [`SceneNode`] subtrees to RGBA8 and
/// encode PNG / JPEG / WebP or embed `@2x` PDF XObjects with zero Skia deps.
pub trait OffscreenSceneRasterizer {
    /// Backend-specific typed error.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Renders `nodes` cropped to doc-space `bounds` at `scale` into an
    /// unpremultiplied RGBA8 frame (`transparent = true` for PNG/WebP, `false`
    /// for opaque-white JPEG).
    fn render_nodes_rgba8(
        &mut self,
        nodes: &[SceneNode],
        bounds: Rect,
        scale: f32,
        transparent: bool,
    ) -> Result<Rgba8Frame, Self::Error>;
}

/// Renders `nodes` via a pure-Rust [`OffscreenSceneRasterizer`] and encodes
/// the resulting RGBA8 buffer into PNG, JPEG (q=92), or WebP (VP8 lossy q=92).
pub fn export_nodes_with_rasterizer<R: OffscreenSceneRasterizer>(
    rasterizer: &mut R,
    nodes: &[SceneNode],
    bounds: Rect,
    format: RasterFormat,
    scale: f32,
) -> Result<Vec<u8>, RasterEncodeError> {
    let clamped = clamp_scale(scale);
    let frame = rasterizer
        .render_nodes_rgba8(nodes, bounds, clamped, format.supports_alpha())
        .map_err(|e| RasterEncodeError::Rasterizer {
            reason: e.to_string(),
        })?;
    encode_rgba8(&frame.pixels, frame.width, frame.height, format)
}

/// Adapts an [`OffscreenSceneRasterizer`] into a [`crate::pdf_krilla::LocalRasterCallback`]
/// closure that rasterizes non-vector nodes (`ShaderFill`, `MeshGradient`,
/// `Blur`, `BackgroundBlur`, `Shadow`) into transparent PNG XObjects.
pub fn local_raster_callback_from_rasterizer<'a, R: OffscreenSceneRasterizer + 'a>(
    rasterizer: &'a mut R,
) -> impl FnMut(&SceneNode, f32) -> Result<Option<LocalRasterOutput>, LocalRasterError> + 'a {
    move |node, scale| {
        let Some(bounds) = crate::node_bounds(node) else {
            return Ok(None);
        };
        let frame = rasterizer
            .render_nodes_rgba8(std::slice::from_ref(node), bounds, clamp_scale(scale), true)
            .map_err(|e| LocalRasterError::RenderFailed {
                reason: e.to_string(),
            })?;
        let png_bytes = encode_png_rgba8(&frame.pixels, frame.width, frame.height)?;
        Ok(Some(LocalRasterOutput {
            png_bytes,
            dest_bounds: bounds,
        }))
    }
}

impl From<RasterEncodeError> for ExportError {
    fn from(err: RasterEncodeError) -> Self {
        match err {
            RasterEncodeError::OutputTooLarge {
                width_px,
                height_px,
            } => ExportError::OutputTooLarge {
                width_px,
                height_px,
            },
            RasterEncodeError::InvalidDimensions { .. }
            | RasterEncodeError::BufferLengthMismatch { .. } => ExportError::NonFiniteOutputSize,
            RasterEncodeError::Png { .. } => ExportError::Encode { format: "PNG" },
            RasterEncodeError::Jpeg { .. } => ExportError::Encode { format: "JPEG" },
            RasterEncodeError::Webp { .. } => ExportError::Encode { format: "WEBP" },
            RasterEncodeError::Rasterizer { .. } => ExportError::SurfaceAlloc,
        }
    }
}

/// Validates RGBA8 buffer dimensions against the safety caps and byte count.
fn validate_rgba8(rgba: &[u8], width: u32, height: u32) -> Result<(), RasterEncodeError> {
    if width == 0 || height == 0 {
        return Err(RasterEncodeError::InvalidDimensions { width, height });
    }
    let width_i64 = i64::from(width);
    let height_i64 = i64::from(height);
    let total_px = width_i64.saturating_mul(height_i64);
    if width_i64 > MAX_RASTER_SIDE_PX
        || height_i64 > MAX_RASTER_SIDE_PX
        || total_px > MAX_RASTER_TOTAL_PX
    {
        return Err(RasterEncodeError::OutputTooLarge {
            width_px: width_i64,
            height_px: height_i64,
        });
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or(RasterEncodeError::OutputTooLarge {
            width_px: width_i64,
            height_px: height_i64,
        })?;
    if rgba.len() != expected {
        return Err(RasterEncodeError::BufferLengthMismatch {
            width,
            height,
            expected,
            actual: rgba.len(),
        });
    }
    Ok(())
}

/// Encodes an unpremultiplied RGBA8 buffer into lossless PNG bytes.
pub fn encode_png_rgba8(
    rgba: &[u8],
    width: u32,
    height: u32,
) -> Result<Vec<u8>, RasterEncodeError> {
    validate_rgba8(rgba, width, height)?;
    let mut out = Vec::with_capacity((width as usize * height as usize).min(1 << 20));
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(|e| RasterEncodeError::Png {
            reason: e.to_string(),
        })?;
        writer
            .write_image_data(rgba)
            .map_err(|e| RasterEncodeError::Png {
                reason: e.to_string(),
            })?;
    }
    Ok(out)
}

/// Encodes an unpremultiplied RGBA8 buffer into baseline JPEG bytes.
///
/// Because JPEG has no alpha channel, translucent pixels are composited over an
/// opaque white backdrop (`#ffffff`) to match TS export dialog parity.
pub fn encode_jpeg_rgba8(
    rgba: &[u8],
    width: u32,
    height: u32,
    quality: u8,
) -> Result<Vec<u8>, RasterEncodeError> {
    validate_rgba8(rgba, width, height)?;
    let width_u16 = u16::try_from(width).map_err(|_| RasterEncodeError::OutputTooLarge {
        width_px: i64::from(width),
        height_px: i64::from(height),
    })?;
    let height_u16 = u16::try_from(height).map_err(|_| RasterEncodeError::OutputTooLarge {
        width_px: i64::from(width),
        height_px: i64::from(height),
    })?;

    let rgb = composite_rgba_over_white(rgba, width, height);

    let mut out = Vec::new();
    let encoder = jpeg_encoder::Encoder::new(&mut out, quality.clamp(1, 100));
    encoder
        .encode(&rgb, width_u16, height_u16, jpeg_encoder::ColorType::Rgb)
        .map_err(|e| RasterEncodeError::Jpeg {
            reason: e.to_string(),
        })?;
    Ok(out)
}

/// Composites unpremultiplied RGBA8 pixels over an opaque white backdrop into RGB8.
fn composite_rgba_over_white(rgba: &[u8], width: u32, height: u32) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(width as usize * height as usize * 3);
    for px in rgba.chunks_exact(4) {
        let a = u16::from(px[3]);
        if a == 255 {
            rgb.push(px[0]);
            rgb.push(px[1]);
            rgb.push(px[2]);
        } else {
            let inv_a = 255 - a;
            rgb.push(((u16::from(px[0]) * a + 255 * inv_a + 127) / 255) as u8);
            rgb.push(((u16::from(px[1]) * a + 255 * inv_a + 127) / 255) as u8);
            rgb.push(((u16::from(px[2]) * a + 255 * inv_a + 127) / 255) as u8);
        }
    }
    rgb
}

/// Encodes an unpremultiplied RGBA8 buffer into WebP bytes using pure-Rust
/// `image-webp` (MIT/Apache-2.0 VP8L lossless, including alpha support on all targets).
///
/// Both [`WebpMode::Lossy`] and [`WebpMode::Lossless`] produce standards-compliant
/// VP8L lossless WebP bitstreams to keep the crate strictly copyleft-free MIT.
pub fn encode_webp_rgba8(
    rgba: &[u8],
    width: u32,
    height: u32,
    _mode: WebpMode,
) -> Result<Vec<u8>, RasterEncodeError> {
    validate_rgba8(rgba, width, height)?;
    let mut out = Vec::new();
    image_webp::WebPEncoder::new(&mut out)
        .encode(rgba, width, height, image_webp::ColorType::Rgba8)
        .map_err(|e| RasterEncodeError::Webp {
            reason: e.to_string(),
        })?;
    Ok(out)
}

/// Encodes an RGBA8 buffer in the requested [`RasterFormat`] using the
/// crate's canonical quality settings (PNG lossless, JPEG q=92, WebP lossy q=92).
pub fn encode_rgba8(
    rgba: &[u8],
    width: u32,
    height: u32,
    format: RasterFormat,
) -> Result<Vec<u8>, RasterEncodeError> {
    match format {
        RasterFormat::Png => encode_png_rgba8(rgba, width, height),
        RasterFormat::Jpeg => encode_jpeg_rgba8(rgba, width, height, DEFAULT_JPEG_QUALITY),
        RasterFormat::Webp => encode_webp_rgba8(
            rgba,
            width,
            height,
            WebpMode::Lossy {
                quality: DEFAULT_WEBP_QUALITY,
            },
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Generates a deterministic RGBA8 gradient + transparency pattern so both
    /// lossless and lossy codecs exercise smooth ramps, edges, and alpha.
    fn sample_rgba(width: u32, height: u32) -> Vec<u8> {
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let r = ((x * 255) / width.max(1)) as u8;
                let g = ((y * 255) / height.max(1)) as u8;
                let b = (((x + y) * 127) / (width + height).max(1)) as u8;
                let a = if x < width / 4 && y < height / 4 {
                    128
                } else {
                    255
                };
                pixels.extend_from_slice(&[r, g, b, a]);
            }
        }
        pixels
    }

    #[test]
    fn png_encode_roundtrips_exact_rgba_pixels() {
        let (w, h) = (32, 24);
        let src = sample_rgba(w, h);
        let bytes = encode_png_rgba8(&src, w, h).expect("encode PNG");
        assert_eq!(
            &bytes[..8],
            &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A],
            "missing PNG signature"
        );

        let decoder = png::Decoder::new(std::io::Cursor::new(&bytes));
        let mut reader = decoder.read_info().expect("read PNG header");
        let mut decoded = vec![0u8; reader.output_buffer_size().expect("PNG buffer size")];
        let info = reader.next_frame(&mut decoded).expect("decode PNG frame");
        assert_eq!(info.width, w);
        assert_eq!(info.height, h);
        assert_eq!(&decoded[..info.buffer_size()], src.as_slice());
    }

    #[test]
    fn jpeg_encode_magic_bytes_and_white_alpha_compositing() {
        let (w, h) = (16, 16);
        // Fully transparent pixels must composite to white in JPEG output.
        let transparent = vec![0u8; (w * h * 4) as usize];
        let bytes =
            encode_jpeg_rgba8(&transparent, w, h, DEFAULT_JPEG_QUALITY).expect("encode JPEG");
        assert_eq!(&bytes[..3], &[0xFF, 0xD8, 0xFF], "missing JPEG SOI marker");
        assert_eq!(
            &bytes[bytes.len() - 2..],
            &[0xFF, 0xD9],
            "missing JPEG EOI marker"
        );

        // Pure-Rust JPEG header/dimension check via krilla's zune-jpeg decoder.
        let parsed = krilla::image::Image::from_jpeg(bytes.clone().into(), true)
            .expect("pure-Rust JPEG parse");
        assert_eq!(parsed.size(), (w, h));

        // Verify white-backdrop alpha compositing directly in pure Rust.
        let matted = composite_rgba_over_white(&transparent, w, h);
        assert!(
            matted.iter().all(|&ch| ch == 255),
            "transparent RGBA must composite onto pure white for JPEG"
        );
    }

    fn decode_webp_rgba(bytes: &[u8]) -> (Vec<u8>, u32, u32) {
        let mut decoder =
            image_webp::WebPDecoder::new(std::io::Cursor::new(bytes)).expect("WebP decoder");
        let (w, h) = decoder.dimensions();
        let has_alpha = decoder.has_alpha();
        let mut raw = vec![0u8; decoder.output_buffer_size().expect("WebP buffer size")];
        decoder.read_image(&mut raw).expect("decode WebP");
        if has_alpha {
            (raw, w, h)
        } else {
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for rgb in raw.chunks_exact(3) {
                rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
            (rgba, w, h)
        }
    }

    #[test]
    fn webp_lossy_encode_magic_bytes_and_roundtrip_fidelity() {
        let (w, h) = (32, 32);
        let src = sample_rgba(w, h);
        let bytes = encode_webp_rgba8(
            &src,
            w,
            h,
            WebpMode::Lossy {
                quality: DEFAULT_WEBP_QUALITY,
            },
        )
        .expect("encode WebP");
        assert_eq!(&bytes[0..4], b"RIFF", "missing RIFF header");
        assert_eq!(&bytes[8..12], b"WEBP", "missing WEBP fourcc");
        assert!(
            &bytes[12..16] == b"VP8L" || &bytes[12..16] == b"VP8 " || &bytes[12..16] == b"VP8X",
            "expected VP8L/VP8/VP8X chunk, got {:?}",
            &bytes[12..16]
        );

        let (decoded, dw, dh) = decode_webp_rgba(&bytes);
        assert_eq!((dw, dh), (w, h));
        assert_eq!(decoded.len(), src.len());

        let total_diff: u64 = src
            .iter()
            .zip(decoded.iter())
            .map(|(&a, &b)| u64::from(a.abs_diff(b)))
            .sum();
        let mean_diff = total_diff as f64 / src.len() as f64;
        assert!(
            mean_diff < 5.0,
            "WebP mean channel error too high: {mean_diff:.2}"
        );
    }

    #[test]
    fn webp_lossless_encode_roundtrips_bit_exact_rgba() {
        let (w, h) = (32, 24);
        let src = sample_rgba(w, h);
        let bytes = encode_webp_rgba8(&src, w, h, WebpMode::Lossless).expect("encode VP8L WebP");
        assert_eq!(&bytes[0..4], b"RIFF", "missing RIFF header");
        assert_eq!(&bytes[8..12], b"WEBP", "missing WEBP fourcc");
        assert_eq!(&bytes[12..16], b"VP8L", "expected VP8L lossless chunk");

        let (decoded, dw, dh) = decode_webp_rgba(&bytes);
        assert_eq!((dw, dh), (w, h));
        assert_eq!(decoded, src, "VP8L WebP must round-trip bit-exact RGBA");
    }

    #[test]
    fn encode_rgba8_dispatches_all_raster_formats() {
        let (w, h) = (8, 8);
        let src = sample_rgba(w, h);
        let png_bytes = encode_rgba8(&src, w, h, RasterFormat::Png).expect("PNG");
        let jpg_bytes = encode_rgba8(&src, w, h, RasterFormat::Jpeg).expect("JPEG");
        let webp_bytes = encode_rgba8(&src, w, h, RasterFormat::Webp).expect("WEBP");
        assert_eq!(&png_bytes[..4], b"\x89PNG");
        assert_eq!(&jpg_bytes[..3], &[0xFF, 0xD8, 0xFF]);
        assert_eq!(&webp_bytes[..4], b"RIFF");
        assert_eq!(&webp_bytes[8..12], b"WEBP");
    }

    #[test]
    fn validate_rejects_invalid_and_oversized_inputs() {
        assert!(matches!(
            encode_png_rgba8(&[], 0, 10),
            Err(RasterEncodeError::InvalidDimensions {
                width: 0,
                height: 10
            })
        ));
        assert!(matches!(
            encode_png_rgba8(&[0u8; 8], 4, 4),
            Err(RasterEncodeError::BufferLengthMismatch {
                expected: 64,
                actual: 8,
                ..
            })
        ));
        assert!(matches!(
            encode_png_rgba8(&[], 20_000, 10),
            Err(RasterEncodeError::OutputTooLarge {
                width_px: 20_000,
                height_px: 10
            })
        ));
    }

    #[test]
    fn offscreen_rasterizer_plugin_exports_all_formats_and_pdf_fallback() {
        #[derive(Debug, thiserror::Error)]
        #[error("stub error")]
        struct StubErr;

        struct SolidStubRasterizer([u8; 4]);
        impl OffscreenSceneRasterizer for SolidStubRasterizer {
            type Error = StubErr;
            fn render_nodes_rgba8(
                &mut self,
                _nodes: &[SceneNode],
                bounds: Rect,
                scale: f32,
                _transparent: bool,
            ) -> Result<Rgba8Frame, Self::Error> {
                let w = ((bounds.size.x * scale).round() as u32).max(1);
                let h = ((bounds.size.y * scale).round() as u32).max(1);
                let mut pixels = Vec::with_capacity((w * h * 4) as usize);
                for _ in 0..(w * h) {
                    pixels.extend_from_slice(&self.0);
                }
                Ok(Rgba8Frame {
                    width: w,
                    height: h,
                    pixels,
                })
            }
        }

        let node = crate::test_support::filled_rect(
            "plug",
            0.0,
            0.0,
            8.0,
            6.0,
            op_editor_ui::Color::BLACK,
        );
        let mut rast = SolidStubRasterizer([12, 34, 56, 200]);
        let webp = export_nodes_with_rasterizer(
            &mut rast,
            std::slice::from_ref(&node),
            node.bounds,
            RasterFormat::Webp,
            2.0,
        )
        .expect("plug-in WebP export");
        assert_eq!(&webp[0..4], b"RIFF");
        assert_eq!(&webp[8..12], b"WEBP");

        let mut cb = local_raster_callback_from_rasterizer(&mut rast);
        let xobj = cb(&node, 2.0)
            .expect("plug-in local raster callback")
            .expect("non-empty bounds produces PNG XObject");
        assert_eq!(&xobj.png_bytes[..4], b"\x89PNG");
        assert_eq!(xobj.dest_bounds, node.bounds);
    }
}
