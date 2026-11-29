//! Pure-Rust raster decoding, PNG encoding, in-memory decoded image store,
//! and system font family enumeration backed by `image` and `jian-text`.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use image::imageops::FilterType;
use image::{ImageFormat, RgbaImage};

/// Pure-Rust decoded straight-alpha RGBA8 raster image.
#[derive(Clone, Debug)]
pub struct DecodedRaster {
    pub width: u32,
    pub height: u32,
    pub rgba8: Arc<Vec<u8>>,
}

impl DecodedRaster {
    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }
}

/// Decode encoded PNG/JPEG/GIF/WebP bytes to straight RGBA8, downscaling so
/// the longest edge is at most `max_edge_px` (when `max_edge_px > 0`).
/// Returns `(DecodedRaster, covers_edge_px)`.
pub fn decode_raster_capped(bytes: &[u8], max_edge_px: u32) -> Option<(DecodedRaster, u32)> {
    let img = image::load_from_memory(bytes).ok()?;
    let orig_w = img.width();
    let orig_h = img.height();
    if orig_w == 0 || orig_h == 0 {
        return None;
    }
    let orig_max = orig_w.max(orig_h);
    let rgba = if max_edge_px > 0 && orig_max > max_edge_px {
        let scale = f64::from(max_edge_px) / f64::from(orig_max);
        let target_w = ((f64::from(orig_w) * scale).round() as u32).max(1);
        let target_h = ((f64::from(orig_h) * scale).round() as u32).max(1);
        img.resize_exact(target_w, target_h, FilterType::Triangle)
            .to_rgba8()
    } else {
        img.to_rgba8()
    };
    let (w, h) = rgba.dimensions();
    let covers = if max_edge_px == 0 || orig_max <= max_edge_px {
        u32::MAX
    } else {
        w.max(h)
    };
    Some((
        DecodedRaster {
            width: w,
            height: h,
            rgba8: Arc::new(rgba.into_raw()),
        },
        covers,
    ))
}

/// Decode encoded image bytes at native resolution.
pub fn decode_raster(bytes: &[u8]) -> Option<DecodedRaster> {
    decode_raster_capped(bytes, 0).map(|(raster, _)| raster)
}

/// Encode tightly-packed RGBA8 bytes into a PNG container.
pub fn encode_rgba8_to_png(rgba8: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let img = RgbaImage::from_raw(width, height, rgba8.to_vec())?;
    let mut out = Vec::new();
    img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .ok()?;
    Some(out)
}

/// Pure-Rust in-memory cache of worker-decoded rasters keyed by `image_id`.
#[derive(Default)]
pub struct DecodedImageStore {
    entries: HashMap<u64, (DecodedRaster, u32)>,
    rejected_thumbs: std::collections::HashSet<u64>,
    generation: AtomicU64,
}

impl DecodedImageStore {
    /// Maximum allowed edge length for a persisted blur-up thumbnail.
    pub const MAX_THUMB_EDGE_PX: u32 = 32;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn install_raster_image(
        &mut self,
        image_id: u64,
        image: DecodedRaster,
        covers_edge_px: u32,
    ) {
        self.entries.insert(image_id, (image, covers_edge_px));
        self.generation.fetch_add(1, Ordering::AcqRel);
    }

    pub fn raster_image(&self, image_id: u64) -> Option<&DecodedRaster> {
        self.entries.get(&image_id).map(|(img, _)| img)
    }

    pub fn image_resident(&self, image_id: u64) -> bool {
        self.entries.contains_key(&image_id)
    }

    pub fn image_decoded(&self, image_id: u64, _encoded: &[u8], max_edge_px: u32) -> bool {
        self.entries
            .get(&image_id)
            .is_some_and(|(_, covers)| *covers >= max_edge_px)
    }

    /// Validate a persisted blur-up thumbnail's header dimensions before
    /// rasterizing it on the paint path. Oversized thumbnails are negatively
    /// cached so later frames do not re-parse or accept a replacement under
    /// the same id.
    pub fn validate_thumbnail_dimensions(
        &mut self,
        image_id: u64,
        encoded: &[u8],
    ) -> Option<(u32, u32)> {
        if self.rejected_thumbs.contains(&image_id) {
            return None;
        }
        let dims = image::ImageReader::new(Cursor::new(encoded))
            .with_guessed_format()
            .ok()
            .and_then(|r| r.into_dimensions().ok());
        match dims {
            Some((w, h))
                if w > 0
                    && h > 0
                    && w <= Self::MAX_THUMB_EDGE_PX
                    && h <= Self::MAX_THUMB_EDGE_PX =>
            {
                Some((w, h))
            }
            _ => {
                self.rejected_thumbs.insert(image_id);
                None
            }
        }
    }

    pub fn raster_generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }
}

/// Enumerate installed system font family names via `jian-text`.
pub fn enumerate_system_font_families() -> Vec<String> {
    let mut fs = jian_text::FontSystem::new();
    let mut families = fs.family_names();
    families.sort_by_key(|name| name.to_lowercase());
    families.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    families
}

/// Filter candidate family names down to those resolvable by `jian-text`.
pub fn resolvable_system_font_families(candidates: &[String]) -> Vec<String> {
    let mut fs = jian_text::FontSystem::new();
    candidates
        .iter()
        .filter(|name| fs.has_family(name))
        .cloned()
        .collect()
}
