//! Judge-only raster preparation matching the centered slot sampling modes.
//! The downloaded/full asset is kept separately and is never cropped here.

use image::imageops::FilterType;
use image::{Rgb, RgbImage};

use super::downscale::{composite_onto_white, encode_jpeg};
use crate::{ImageJudgeFit, ImageJudgeView};

const MAX_EDGE: f64 = 512.0;
const MAX_SOURCE_PIXELS: u64 = 16_777_216;
const JUDGE_JPEG_QUALITY: u8 = 78;

pub fn make_judge_thumbnail_for_view(
    bytes: &[u8],
    view: Option<ImageJudgeView>,
) -> Option<Vec<u8>> {
    let Some(view) = view else {
        return super::downscale::make_judge_thumbnail(bytes);
    };
    // Inspect dimensions before decoding materializes source pixels.
    // Provider bodies are capped separately; a tiny compressed image must not
    // expand into an unbounded raster. The output is at most 512 x 512.
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let (width, height) = reader.into_dimensions().ok()?;
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_SOURCE_PIXELS {
        return None;
    }
    let src = image::load_from_memory(bytes).ok()?;
    let src_rgb = composite_onto_white(&src);
    let (sw, sh) = src_rgb.dimensions();
    if sw == 0 || sh == 0 {
        return None;
    }
    let (w, h) = (f64::from(sw), f64::from(sh));
    // Preserve source detail up to the judge budget; a 132px card is judged
    // at a legible preview size, not enlarged from a tiny rendered screenshot.
    let (ow, oh) = if view.ratio() >= 1.0 {
        (MAX_EDGE, (MAX_EDGE / view.ratio()).max(1.0))
    } else {
        ((MAX_EDGE * view.ratio()).max(1.0), MAX_EDGE)
    };
    let (ow, oh) = (ow.round().max(1.0) as u32, oh.round().max(1.0) as u32);
    let rendered = match view.fit() {
        ImageJudgeFit::Cover => {
            // Crop in source coordinates before resizing so extreme slot aspect
            // ratios never allocate an oversized intermediate raster.
            let scale = (f64::from(ow) / w).max(f64::from(oh) / h);
            let crop_w = (f64::from(ow) / scale).min(w);
            let crop_h = (f64::from(oh) / scale).min(h);
            let src_x = ((w - crop_w) / 2.0).max(0.0);
            let src_y = ((h - crop_h) / 2.0).max(0.0);
            let cx = (src_x.round() as u32).min(sw - 1);
            let cy = (src_y.round() as u32).min(sh - 1);
            let cw = (crop_w.round() as u32).max(1).min(sw - cx);
            let ch = (crop_h.round() as u32).max(1).min(sh - cy);
            let cropped = image::imageops::crop_imm(&src_rgb, cx, cy, cw, ch).to_image();
            image::imageops::resize(&cropped, ow, oh, FilterType::CatmullRom)
        }
        ImageJudgeFit::Contain => {
            let scale = (f64::from(ow) / w).min(f64::from(oh) / h);
            let dw = (w * scale).round().clamp(1.0, f64::from(ow)) as u32;
            let dh = (h * scale).round().clamp(1.0, f64::from(oh)) as u32;
            let resized = image::imageops::resize(&src_rgb, dw, dh, FilterType::CatmullRom);
            let mut canvas = RgbImage::from_pixel(ow, oh, Rgb([255, 255, 255]));
            let ox = i64::from(ow.saturating_sub(dw) / 2);
            let oy = i64::from(oh.saturating_sub(dh) / 2);
            image::imageops::replace(&mut canvas, &resized, ox, oy);
            canvas
        }
        ImageJudgeFit::Stretch => image::imageops::resize(&src_rgb, ow, oh, FilterType::CatmullRom),
    };
    encode_jpeg(&rendered, JUDGE_JPEG_QUALITY)
}

#[cfg(test)]
#[path = "judge_thumbnail_tests.rs"]
mod tests;
