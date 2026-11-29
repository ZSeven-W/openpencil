//! Down-scale oversized raster images at import time so the document
//! never carries a multi-megabyte `src`.
//!
//! A 24-megapixel photo dropped onto the canvas bloats every later
//! operation: each scene rebuild clones + compares the node's base64
//! `src`, every `.op` save serializes it, and the canvas decodes it to
//! a full-resolution GPU bitmap. Design work never needs more than a
//! couple-thousand pixels on the longest edge, so we decode the source
//! once, fit it inside [`MAX_EDGE`], and re-encode — effectively
//! opaque images as JPEG (small), images with real transparency as
//! PNG (lossless, keeps alpha). A genuinely heavy source whose pixel
//! dimensions are already within budget is still re-encoded (a bloated
//! PNG photo recompresses to a fraction). Anything undecodable (SVG,
//! corrupt bytes), already small enough, or that fails to shrink,
//! passes straight through untouched.

use std::borrow::Cow;
use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, RgbImage};

pub use super::judge_thumbnail::make_judge_thumbnail_for_view;

/// Longest-edge ceiling (px) for an imported raster image. 2048 keeps
/// crisp detail at typical canvas zoom while collapsing a 6000px photo
/// to ~1/9th the pixels.
const MAX_EDGE: u32 = 2048;
/// Re-encode any source heavier than this even when its pixel
/// dimensions already fit `MAX_EDGE` — a bloated screenshot / PNG photo
/// recompresses to a fraction. The user's reported lag came from a
/// 5.4 MB source; this catches the heavy-but-not-huge case too.
const BYTE_BUDGET: usize = 2_000_000;
/// JPEG quality for re-encoded opaque images — visually lossless for
/// design mock-ups, a fraction of the source size.
const JPEG_QUALITY: u8 = 82;
const THUMB_MAX_EDGE: u32 = 32;
const THUMB_BYTE_BUDGET: usize = 4 * 1024;
const THUMB_JPEG_QUALITIES: [u8; 6] = [60, 50, 40, 30, 20, 10];
const JUDGE_MAX_EDGE: u32 = 512;
const JUDGE_JPEG_QUALITY: u8 = 78;

/// Results produced from one decode of a Figma import bitmap. The resolver
/// decides the final data-URL MIME after the optional replacement lands.
#[derive(Default)]
pub struct PreparedImportImage {
    pub replacement: Option<Vec<u8>>,
    pub thumbnail: Option<Vec<u8>>,
}

/// Re-encode `bytes` smaller when it decodes to a raster image whose
/// longest edge exceeds [`MAX_EDGE`] or whose payload exceeds
/// [`BYTE_BUDGET`]. Returns `Some((mime, bytes))` with the down-scaled
/// payload (the new MIME, `image/jpeg` or `image/png`), or `None` to
/// keep the original — covering "already small enough", "not a
/// decodable raster" (SVG, corrupt), and "re-encode didn't shrink it".
pub fn maybe_downscale(bytes: &[u8]) -> Option<(&'static str, Vec<u8>)> {
    // Never re-encode an animated source: single-frame decode would
    // flatten a GIF / animated WebP to one JPEG/PNG frame and silently
    // drop animation from the saved document. Static WebP (no animation
    // chunk) still flows through and gets compressed.
    if is_gif(bytes) || is_animated_webp(bytes) {
        return None;
    }
    let src = image::load_from_memory(bytes).ok()?;
    maybe_downscale_decoded(bytes, &src)
}

/// Decode an imported Figma bitmap once, producing both its optional
/// full-size replacement and its blur-up JPEG. The callback runs before the
/// resolver creates the final data URL, so callers bind the thumbnail later.
pub fn prepare_figma_import_image(bytes: &[u8]) -> PreparedImportImage {
    let Ok(src) = image::load_from_memory(bytes) else {
        return PreparedImportImage::default();
    };
    let replacement = if is_gif(bytes) || is_animated_webp(bytes) {
        None
    } else {
        maybe_downscale_decoded(bytes, &src).map(|(_mime, replacement)| replacement)
    };
    PreparedImportImage {
        replacement,
        thumbnail: make_blur_thumbnail_from_dynamic(&src),
    }
}

/// Generate a blur-up JPEG from an unpremultiplied RGBA8888 pixel buffer.
/// Keeps decode workers from decoding the encoded payload a second time.
pub fn make_blur_thumbnail_from_rgba(rgba: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    if width == 0 || height == 0 {
        return None;
    }
    let expected = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    if rgba.len() != expected {
        return None;
    }
    let rgb = composite_rgba_slice_onto_white(rgba, width, height);
    make_blur_thumbnail_from_rgb(&rgb)
}

fn make_blur_thumbnail_from_dynamic(src: &DynamicImage) -> Option<Vec<u8>> {
    if src.width() == 0 || src.height() == 0 {
        return None;
    }
    let rgb = composite_onto_white(src);
    make_blur_thumbnail_from_rgb(&rgb)
}

fn make_blur_thumbnail_from_rgb(rgb: &RgbImage) -> Option<Vec<u8>> {
    let (w, h) = rgb.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let longest = w.max(h);
    let scale = (THUMB_MAX_EDGE as f32 / longest as f32).min(1.0);
    let nw = ((w as f32 * scale).round() as u32).max(1);
    let nh = ((h as f32 * scale).round() as u32).max(1);
    let thumb = if nw == w && nh == h {
        Cow::Borrowed(rgb)
    } else {
        Cow::Owned(image::imageops::resize(rgb, nw, nh, FilterType::CatmullRom))
    };
    THUMB_JPEG_QUALITIES.iter().find_map(|quality| {
        let encoded = encode_jpeg(&thumb, *quality)?;
        (encoded.len() <= THUMB_BYTE_BUDGET).then_some(encoded)
    })
}

/// Decode and normalize one downloaded search thumbnail for the visual
/// judge. A white matte makes transparent catalogue assets comparable while
/// the longest edge remains at most 512 px and the payload is always JPEG.
pub fn make_judge_thumbnail(bytes: &[u8]) -> Option<Vec<u8>> {
    let src = image::load_from_memory(bytes).ok()?;
    let (w, h) = (src.width(), src.height());
    if w == 0 || h == 0 {
        return None;
    }
    let longest = w.max(h);
    let scale = (JUDGE_MAX_EDGE as f32 / longest as f32).min(1.0);
    let nw = ((w as f32 * scale).round() as u32).max(1);
    let nh = ((h as f32 * scale).round() as u32).max(1);
    let rgb = composite_onto_white(&src);
    let scaled = if nw == w && nh == h {
        Cow::Borrowed(&rgb)
    } else {
        Cow::Owned(image::imageops::resize(
            &rgb,
            nw,
            nh,
            FilterType::CatmullRom,
        ))
    };
    encode_jpeg(&scaled, JUDGE_JPEG_QUALITY)
}

/// Transcode a web-fetched image into a payload the scene renderer can
/// actually draw. The exact PNG exporter ships only PNG + JPEG codecs, so
/// a WebP (the common Openverse thumbnail container) embedded verbatim
/// renders as an empty placeholder. Animated sources are refused rather
/// than flattened, and an undecodable payload returns `None` so the
/// caller can move on to the next candidate URL instead of committing
/// bytes that will never draw.
pub fn reencode_for_renderer(bytes: &[u8]) -> Option<(&'static str, Vec<u8>)> {
    if is_gif(bytes) || is_animated_webp(bytes) {
        return None;
    }
    let src = image::load_from_memory(bytes).ok()?;
    let (w, h) = (src.width(), src.height());
    if w == 0 || h == 0 {
        return None;
    }
    let longest = w.max(h);
    let scaled = if longest > MAX_EDGE {
        let scale = MAX_EDGE as f32 / longest as f32;
        let nw = ((w as f32 * scale).round() as u32).max(1);
        let nh = ((h as f32 * scale).round() as u32).max(1);
        Cow::Owned(resize_dynamic(&src, nw, nh))
    } else {
        Cow::Borrowed(&src)
    };
    encode_opaque_or_transparent(!src.color().has_alpha(), &scaled)
}

fn maybe_downscale_decoded(bytes: &[u8], src: &DynamicImage) -> Option<(&'static str, Vec<u8>)> {
    let oversized_bytes = bytes.len() > BYTE_BUDGET;
    let (w, h) = (src.width(), src.height());
    if w == 0 || h == 0 {
        return None;
    }
    let longest = w.max(h);
    let oversized_dims = longest > MAX_EDGE;
    if !oversized_dims && !oversized_bytes {
        return None;
    }

    // Catmull-Rom cubic resampling — high-quality downscale filter so a
    // shrunk photo stays smooth instead of aliasing.
    let scaled = if oversized_dims {
        let scale = MAX_EDGE as f32 / longest as f32;
        let nw = ((w as f32 * scale).round() as u32).max(1);
        let nh = ((h as f32 * scale).round() as u32).max(1);
        Cow::Owned(resize_dynamic(src, nw, nh))
    } else {
        Cow::Borrowed(src)
    };

    // Opaque source → JPEG (small); anything with alpha → PNG so
    // transparency survives (JPEG can't carry an alpha channel).
    // `has_alpha` only reflects the encoded color type — Figma stores
    // photos as PNG with a (fully-opaque) alpha channel, so also scan
    // the scaled raster: if no pixel is actually translucent, JPEG is
    // safe and roughly an order of magnitude smaller.
    let (mime, out) = encode_opaque_or_transparent(!src.color().has_alpha(), &scaled)?;

    // Only adopt the re-encode when it actually shrank the payload — a
    // source already at MAX_EDGE+1 with tight compression could grow.
    if out.len() < bytes.len() {
        Some((mime, out))
    } else {
        None
    }
}

fn resize_dynamic(src: &DynamicImage, nw: u32, nh: u32) -> DynamicImage {
    if !src.color().has_alpha() {
        DynamicImage::ImageRgb8(image::imageops::resize(
            &src.to_rgb8(),
            nw,
            nh,
            FilterType::CatmullRom,
        ))
    } else {
        src.resize_exact(nw, nh, FilterType::CatmullRom)
    }
}

fn encode_opaque_or_transparent(
    src_is_opaque: bool,
    scaled: &DynamicImage,
) -> Option<(&'static str, Vec<u8>)> {
    if src_is_opaque || dynamic_image_is_fully_opaque(scaled) {
        let rgb = scaled.to_rgb8();
        match encode_jpeg(&rgb, JPEG_QUALITY) {
            Some(data) => Some(("image/jpeg", data)),
            None => Some(("image/png", encode_png(scaled)?)),
        }
    } else {
        Some(("image/png", encode_png(scaled)?))
    }
}

/// Composite an image over a solid white matte into an opaque `RgbImage`.
pub(super) fn composite_onto_white(src: &DynamicImage) -> RgbImage {
    if !src.color().has_alpha() {
        return src.to_rgb8();
    }
    let rgba = src.to_rgba8();
    composite_rgba_slice_onto_white(rgba.as_raw(), rgba.width(), rgba.height())
}

fn composite_rgba_slice_onto_white(rgba: &[u8], width: u32, height: u32) -> RgbImage {
    let mut rgb = RgbImage::new(width, height);
    for (dst, px) in rgb.pixels_mut().zip(rgba.chunks_exact(4)) {
        let [r, g, b, a] = [px[0], px[1], px[2], px[3]];
        dst.0 = if a == 255 {
            [r, g, b]
        } else if a == 0 {
            [255, 255, 255]
        } else {
            let alpha = u16::from(a);
            let inv = 255 - alpha;
            [
                ((u16::from(r) * alpha + 255 * inv + 127) / 255) as u8,
                ((u16::from(g) * alpha + 255 * inv + 127) / 255) as u8,
                ((u16::from(b) * alpha + 255 * inv + 127) / 255) as u8,
            ]
        };
    }
    rgb
}

pub(super) fn encode_jpeg(rgb: &RgbImage, quality: u8) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, quality)
        .encode_image(rgb)
        .ok()?;
    Some(out)
}

fn encode_png(image: &DynamicImage) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .ok()?;
    Some(out)
}

/// Whether every pixel of a raster image is fully opaque.
fn dynamic_image_is_fully_opaque(image: &DynamicImage) -> bool {
    if !image.color().has_alpha() {
        return true;
    }
    match image {
        DynamicImage::ImageRgba8(img) => img.as_raw().chunks_exact(4).all(|px| px[3] == 0xFF),
        DynamicImage::ImageLumaA8(img) => img.as_raw().chunks_exact(2).all(|px| px[1] == 0xFF),
        other => other
            .to_rgba8()
            .as_raw()
            .chunks_exact(4)
            .all(|px| px[3] == 0xFF),
    }
}

/// GIF magic — `GIF87a` / `GIF89a` both start `GIF`.
fn is_gif(bytes: &[u8]) -> bool {
    bytes.len() >= 6 && &bytes[..3] == b"GIF"
}

/// Animated WebP — a RIFF/`WEBP` container whose extended `VP8X` header
/// sets the animation flag (bit 1 of the flags byte at offset 20). A
/// simple (`VP8 ` / `VP8L`) or non-animated `VP8X` WebP returns false so
/// it still flows through the down-scaler. Per the WebP container spec.
fn is_animated_webp(bytes: &[u8]) -> bool {
    bytes.len() >= 21
        && &bytes[..4] == b"RIFF"
        && &bytes[8..12] == b"WEBP"
        && &bytes[12..16] == b"VP8X"
        && (bytes[20] & 0x02) != 0
}

/// Down-scale an existing `data:<mime>;base64,<payload>` URL in place,
/// returning a new (smaller) data URL or `None` to keep the original.
/// Covers insert paths that already hold a data URL string rather than
/// raw bytes (e.g. an AI provider that returns inline base64). A
/// non-data / non-base64 / undecodable URL is left untouched.
pub fn maybe_downscale_data_url(url: &str) -> Option<String> {
    use base64::engine::general_purpose::STANDARD as B64;
    use base64::Engine as _;
    let after_scheme = url.strip_prefix("data:")?;
    let comma = after_scheme.find(',')?;
    let meta = &after_scheme[..comma];
    if !meta.contains(";base64") {
        return None;
    }
    let bytes = B64.decode(&after_scheme.as_bytes()[comma + 1..]).ok()?;
    let (mime, scaled) = maybe_downscale(&bytes)?;
    Some(format!("data:{mime};base64,{}", B64.encode(&scaled)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbaImage;

    /// Solid-red `w`×`h` source, encoded as `format`. PNG carries an
    /// alpha channel (decodes non-opaque); JPEG is inherently opaque.
    fn solid(w: u32, h: u32, format: ImageFormat) -> Vec<u8> {
        let mut out = Vec::new();
        match format {
            ImageFormat::Jpeg => {
                let rgb = RgbImage::from_pixel(w, h, image::Rgb([255, 0, 0]));
                JpegEncoder::new_with_quality(&mut out, 100)
                    .encode_image(&rgb)
                    .expect("encode jpeg source");
            }
            other => {
                let rgba = RgbaImage::from_pixel(w, h, image::Rgba([255, 0, 0, 255]));
                DynamicImage::ImageRgba8(rgba)
                    .write_to(&mut Cursor::new(&mut out), other)
                    .expect("encode source");
            }
        }
        out
    }

    #[test]
    fn a_small_image_passes_through_untouched() {
        let png = solid(64, 64, ImageFormat::Png);
        assert!(
            maybe_downscale(&png).is_none(),
            "a 64px image is within budget — no re-encode"
        );
    }

    #[test]
    fn blur_thumbnail_is_a_bounded_jpeg() {
        let png = solid(320, 160, ImageFormat::Png);
        let prepared = prepare_figma_import_image(&png);
        assert!(
            prepared.replacement.is_none(),
            "the in-budget full image remains unchanged"
        );
        let thumb = prepared.thumbnail.expect("import pass generates thumbnail");

        assert!(thumb.starts_with(&[0xff, 0xd8]), "thumbnail is JPEG");
        assert!(thumb.len() <= 4 * 1024, "thumbnail stays within 4 KiB");
        let decoded = image::load_from_memory(&thumb).expect("thumbnail decodes");
        assert_eq!((decoded.width(), decoded.height()), (32, 16));
    }

    #[test]
    fn blur_thumbnail_from_rgba_composites_transparency_over_white() {
        // Transparent pixels composite to pure white; mismatched lengths fail cleanly.
        let rgba = vec![0_u8; 64 * 32 * 4];
        let thumb = make_blur_thumbnail_from_rgba(&rgba, 64, 32).expect("rgba thumbnail encodes");
        let decoded = image::load_from_memory(&thumb)
            .expect("thumbnail decodes")
            .to_rgb8();
        assert_eq!(decoded.dimensions(), (32, 16));
        assert!(decoded.get_pixel(16, 8).0.iter().all(|c| *c > 240));
        assert!(make_blur_thumbnail_from_rgba(&rgba, 0, 32).is_none());
        assert!(make_blur_thumbnail_from_rgba(&rgba[..16], 64, 32).is_none());
    }

    #[test]
    fn judge_thumbnail_is_a_jpeg_with_a_512px_longest_edge() {
        let png = solid(2048, 1024, ImageFormat::Png);
        let thumb = make_judge_thumbnail(&png).expect("judge thumbnail encodes");
        assert!(thumb.starts_with(&[0xff, 0xd8]), "judge input is JPEG");
        let decoded = image::load_from_memory(&thumb).expect("thumbnail decodes");
        assert_eq!((decoded.width(), decoded.height()), (512, 256));
    }

    #[test]
    fn an_oversized_image_is_downscaled_to_max_edge() {
        // 4000px wide → must shrink to 2048 on the long edge. A PNG
        // whose alpha channel is fully opaque (the Figma-photo case)
        // re-encodes as JPEG — the channel carries no information.
        let png = solid(4000, 1000, ImageFormat::Png);
        let (mime, out) = maybe_downscale(&png).expect("oversized image downscales");
        let scaled = image::load_from_memory(&out).expect("re-decodes");
        assert_eq!(scaled.width(), MAX_EDGE, "long edge clamps to MAX_EDGE");
        assert_eq!(scaled.height(), 512, "aspect ratio preserved");
        assert!(out.len() < png.len(), "downscale shrinks the payload");
        assert_eq!(mime, "image/jpeg", "fully-opaque PNG re-encodes as JPEG");
    }

    #[test]
    fn a_genuinely_transparent_image_stays_png() {
        // Half-transparent fill → the alpha channel carries real data,
        // so the re-encode must stay PNG to preserve it.
        let rgba = RgbaImage::from_pixel(4000, 1000, image::Rgba([255, 0, 0, 128]));
        let mut png = Vec::new();
        DynamicImage::ImageRgba8(rgba)
            .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
            .expect("encode source");
        let (mime, _out) = maybe_downscale(&png).expect("oversized image downscales");
        assert_eq!(mime, "image/png", "translucent pixels keep the PNG path");
    }

    #[test]
    fn an_oversized_opaque_source_re_encodes_as_jpeg() {
        // A JPEG source decodes opaque → re-encodes as JPEG.
        let jpeg = solid(4000, 1000, ImageFormat::Jpeg);
        let (mime, out) = maybe_downscale(&jpeg).expect("oversized image downscales");
        let scaled = image::load_from_memory(&out).expect("re-decodes");
        assert_eq!(scaled.width(), MAX_EDGE, "long edge clamps to MAX_EDGE");
        assert_eq!(mime, "image/jpeg", "opaque source re-encodes as JPEG");
    }

    #[test]
    fn non_image_bytes_pass_through() {
        assert!(
            maybe_downscale(b"this is not an image").is_none(),
            "undecodable bytes keep the original"
        );
    }

    #[test]
    fn reencode_for_renderer_only_emits_renderer_codecs() {
        // A decodable raster always comes back as PNG or JPEG.
        let png = solid(64, 64, ImageFormat::Png);
        let (mime, out) = reencode_for_renderer(&png).expect("decodable raster re-encodes");
        assert!(
            mime == "image/png" || mime == "image/jpeg",
            "renderer-safe mime, got {mime}"
        );
        assert!(
            image::load_from_memory(&out).is_ok(),
            "re-encoded payload decodes"
        );
        // Animated / undecodable payloads are refused, never embedded.
        let mut gif = b"GIF89a".to_vec();
        gif.resize(128, 0);
        assert!(
            reencode_for_renderer(&gif).is_none(),
            "GIF is refused rather than flattened"
        );
        assert!(
            reencode_for_renderer(b"RIFF\0\0\0\0WEBPVP8 not-really-webp").is_none(),
            "undecodable WebP is refused"
        );
    }

    #[test]
    fn webp_payload_transcodes_via_pure_rust_codec() {
        // Real (lossless) WebP bytes from the image crate transcode cleanly
        // into a renderer codec (PNG or JPEG).
        let mut webp = Vec::new();
        let raster = RgbaImage::from_pixel(20, 20, image::Rgba([200, 30, 30, 255]));
        DynamicImage::ImageRgba8(raster)
            .write_to(&mut Cursor::new(&mut webp), ImageFormat::WebP)
            .expect("encode webp fixture");
        let (mime, out) = reencode_for_renderer(&webp).expect("webp transcodes");
        assert!(
            mime == "image/jpeg" || mime == "image/png",
            "renderer-safe mime, got {mime}"
        );
        assert!(
            image::load_from_memory(&out).is_ok(),
            "transcoded payload decodes"
        );
    }

    #[test]
    fn animated_sources_are_left_whole() {
        // A large GIF must NOT be flattened to a single JPEG/PNG frame —
        // re-encoding would drop its animation from the saved document.
        let mut gif = b"GIF89a".to_vec();
        gif.resize(BYTE_BUDGET + 1, 0);
        assert!(maybe_downscale(&gif).is_none(), "oversized GIF stays whole");
        // Animated WebP (VP8X header with the animation flag) is skipped.
        let mut webp = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0".to_vec();
        webp.push(0x02); // flags byte at offset 20: animation bit set
        webp.resize(BYTE_BUDGET + 1, 0);
        assert!(
            maybe_downscale(&webp).is_none(),
            "oversized animated WebP stays whole"
        );
        assert!(is_animated_webp(&webp), "VP8X animation flag is detected");
        // A non-animated VP8X WebP is NOT treated as animated (it would
        // flow into the down-scaler; here it just fails to decode → None).
        let mut still = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0".to_vec();
        still.push(0x10); // alpha flag only, no animation bit
        still.resize(64, 0);
        assert!(!is_animated_webp(&still), "static VP8X is not animated");
    }

    /// Manual diagnostics: apply `maybe_downscale` to every file in a
    /// directory (`OP_DOWNSCALE_BENCH_DIR`) and print the outcome
    /// distribution — used to tune the budgets against real imports.
    #[test]
    #[ignore = "manual bench — needs OP_DOWNSCALE_BENCH_DIR pointing at an image dir"]
    fn downscale_dir_bench() {
        let Ok(dir) = std::env::var("OP_DOWNSCALE_BENCH_DIR") else {
            eprintln!("OP_DOWNSCALE_BENCH_DIR not set — skipping");
            return;
        };
        let (mut n, mut before, mut after) = (0usize, 0usize, 0usize);
        let (mut skipped, mut skipped_bytes) = (0usize, 0usize);
        let (mut to_jpeg, mut to_png) = (0usize, 0usize);
        let (mut jpeg_bytes, mut png_bytes) = (0usize, 0usize);
        for entry in std::fs::read_dir(&dir).expect("readable dir") {
            let path = entry.expect("dir entry").path();
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            n += 1;
            before += bytes.len();
            match maybe_downscale(&bytes) {
                Some(("image/jpeg", out)) => {
                    to_jpeg += 1;
                    jpeg_bytes += out.len();
                    after += out.len();
                }
                Some((_, out)) => {
                    to_png += 1;
                    png_bytes += out.len();
                    after += out.len();
                }
                None => {
                    skipped += 1;
                    skipped_bytes += bytes.len();
                    after += bytes.len();
                }
            }
        }
        eprintln!(
            "downscale_dir_bench: {n} files {:.0}MB -> {:.0}MB | skipped {skipped} ({:.0}MB) | jpeg {to_jpeg} ({:.0}MB) | png {to_png} ({:.0}MB)",
            before as f64 / 1e6,
            after as f64 / 1e6,
            skipped_bytes as f64 / 1e6,
            jpeg_bytes as f64 / 1e6,
            png_bytes as f64 / 1e6,
        );
    }

    #[test]
    fn data_url_helper_downscales_an_oversized_inline_image() {
        use base64::engine::general_purpose::STANDARD as B64;
        use base64::Engine as _;
        let jpeg = solid(4000, 1000, ImageFormat::Jpeg);
        let url = format!("data:image/jpeg;base64,{}", B64.encode(&jpeg));
        let out = maybe_downscale_data_url(&url).expect("oversized inline url downscales");
        assert!(out.starts_with("data:image/jpeg;base64,"));
        assert!(out.len() < url.len(), "re-encoded url is smaller");
        // A small inline image is left untouched.
        let small = format!(
            "data:image/png;base64,{}",
            B64.encode(solid(32, 32, ImageFormat::Png))
        );
        assert!(maybe_downscale_data_url(&small).is_none());
        // Non-data URLs pass through.
        assert!(maybe_downscale_data_url("https://x/y.png").is_none());
    }
}
