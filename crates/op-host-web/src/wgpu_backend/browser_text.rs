//! Browser text fallback for [`super::WgpuWebBackend`].
//!
//! The wasm build has no system font discovery: `jian-text` only knows the
//! faces the host registered. Runs those faces cannot cover (emoji, Arabic,
//! Thai, Devanagari, Hangul, any family the page never fetched — and every
//! run in a viewer that registered no fonts at all) would otherwise shape to
//! `.notdef` boxes. This module measures and rasterizes such runs with the
//! browser's own 2D canvas text stack, which shapes complex scripts, applies
//! bidi, and falls back across installed system fonts, then hands the pixels
//! to the GPU scene as colour atlas sprites.
//!
//! Paint and measurement both route through here for the same predicate, so
//! layout and paint can never disagree about which text path a run took.

use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use jian_core::render::{TextAlign, TextRun};
use jian_render::{AtlasSpritePrimitive, AtlasUpload, Color4, RectF, SpriteFormat};

/// Generic CSS families appended after the authored stack so the browser can
/// reach the platform UI face and colour emoji face for any script.
const CSS_FALLBACK_TAIL: &str = "system-ui, -apple-system, \"Segoe UI\", Roboto, \"Noto Sans\", \
     sans-serif, \"Apple Color Emoji\", \"Segoe UI Emoji\", \"Noto Color Emoji\"";

const GENERIC_FAMILIES: &[&str] = &[
    "serif",
    "sans-serif",
    "monospace",
    "cursive",
    "fantasy",
    "system-ui",
    "ui-serif",
    "ui-sans-serif",
    "ui-monospace",
    "ui-rounded",
    "emoji",
    "math",
    "fangsong",
];

/// Transparent margin around each raster so antialiased edges and glyph
/// overhang (italics, diacritics above the ascent) are not clipped.
const RASTER_PAD_CSS: f32 = 2.0;
/// Tiles stay well inside the 2048² colour atlas.
const MAX_TILE_PX: u32 = 1024;
const MAX_CACHED_RASTERS: usize = 256;
const MAX_CACHED_METRICS: usize = 4096;

/// Browser-measured metrics for one styled single-line run, in CSS pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct BrowserMetrics {
    pub width: f32,
    /// Font ascent above the alphabetic baseline.
    pub ascent: f32,
    /// Font descent below the alphabetic baseline.
    pub descent: f32,
    /// Visible ink above / below the baseline.
    pub ink_ascent: f32,
    pub ink_descent: f32,
}

impl BrowserMetrics {
    /// Deterministic estimate used where no canvas exists (native tests).
    fn estimate(text: &str, font_size: f32) -> Self {
        let width = text
            .chars()
            .map(|c| if c.is_ascii() { 0.58 } else { 1.0 })
            .sum::<f32>()
            * font_size;
        Self {
            width,
            ascent: font_size * 0.8,
            descent: font_size * 0.2,
            ink_ascent: font_size * 0.72,
            ink_descent: font_size * 0.12,
        }
    }

    pub fn font_height(&self) -> f32 {
        self.ascent + self.descent
    }
}

/// Style of one run handed to the browser.
#[derive(Debug, Clone, Copy)]
pub(super) struct BrowserTextStyle<'a> {
    pub text: &'a str,
    pub family: &'a str,
    pub font_size: f32,
    pub weight: u16,
    pub italic: bool,
}

impl BrowserTextStyle<'_> {
    fn hash_into(&self, h: &mut DefaultHasher) {
        self.text.hash(h);
        self.family.hash(h);
        self.font_size.to_bits().hash(h);
        self.weight.hash(h);
        self.italic.hash(h);
    }
}

/// CSS `font` shorthand for `style`, keeping the authored family stack first.
pub(super) fn css_font_shorthand(style: &BrowserTextStyle<'_>) -> String {
    let mut families: Vec<String> = style
        .family
        .split(',')
        .map(|f| f.trim().trim_matches(|c| c == '"' || c == '\''))
        .filter(|f| !f.is_empty())
        .map(|f| {
            if GENERIC_FAMILIES.contains(&f.to_ascii_lowercase().as_str()) {
                f.to_string()
            } else {
                format!("\"{}\"", f.replace('\\', "\\\\").replace('"', "\\\""))
            }
        })
        .collect();
    families.push(CSS_FALLBACK_TAIL.to_string());
    let size = if style.font_size.is_finite() && style.font_size > 0.0 {
        style.font_size
    } else {
        14.0
    };
    format!(
        "{}{} {}px {}",
        if style.italic { "italic " } else { "" },
        style.weight.clamp(1, 1000),
        size,
        families.join(", ")
    )
}

/// Baseline offset below the line-box top, matching `jian-text`'s half-leading
/// rule: an authored `line_height` multiplier sizes the box and the font's
/// ascent+descent sits centred in it; `0` means the font's natural height.
pub(super) fn first_baseline(metrics: &BrowserMetrics, font_size: f32, line_height: f32) -> f32 {
    let natural = metrics.font_height();
    let box_h = if line_height > 0.0 {
        font_size * line_height
    } else {
        natural
    };
    (box_h - natural) * 0.5 + metrics.ascent
}

/// Horizontal offset aligning a `width`-wide line inside `max_width`.
pub(super) fn align_offset(align: TextAlign, width: f32, max_width: f32) -> f32 {
    if !(max_width.is_finite() && max_width > 0.0) {
        return 0.0;
    }
    let slack = max_width - width;
    match align {
        TextAlign::Start => 0.0,
        TextAlign::Center => slack * 0.5,
        TextAlign::End => slack,
    }
}

/// Split `width_px` into `(x, width)` column ranges no wider than `max`.
pub(super) fn tile_columns(width_px: u32, max: u32) -> Vec<(u32, u32)> {
    let max = max.max(1);
    (0..width_px.div_ceil(max))
        .map(|i| {
            let x = i * max;
            (x, (width_px - x).min(max))
        })
        .collect()
}

struct RasterTile {
    key: u64,
    x_px: u32,
    width_px: u32,
    pixels: Arc<Vec<u8>>,
}

/// One rasterized run: straight-alpha RGBA tiles at `scale` px per CSS px.
struct BrowserRaster {
    height_px: u32,
    scale: f32,
    tiles: Vec<RasterTile>,
}

/// Browser canvas text measurer + rasterizer with bounded caches.
pub(super) struct BrowserText {
    #[cfg(target_arch = "wasm32")]
    canvas: Option<(
        web_sys::HtmlCanvasElement,
        web_sys::CanvasRenderingContext2d,
    )>,
    metrics: HashMap<u64, BrowserMetrics>,
    rasters: HashMap<u64, Arc<BrowserRaster>>,
    raster_order: VecDeque<u64>,
}

impl Default for BrowserText {
    fn default() -> Self {
        Self::new()
    }
}

impl BrowserText {
    pub fn new() -> Self {
        Self {
            #[cfg(target_arch = "wasm32")]
            canvas: create_scratch_canvas(),
            metrics: HashMap::new(),
            rasters: HashMap::new(),
            raster_order: VecDeque::new(),
        }
    }

    pub fn measure(&mut self, style: &BrowserTextStyle<'_>) -> BrowserMetrics {
        let mut h = DefaultHasher::new();
        style.hash_into(&mut h);
        let key = h.finish();
        if let Some(hit) = self.metrics.get(&key) {
            return *hit;
        }
        let metrics = self
            .measure_uncached(style)
            .unwrap_or_else(|| BrowserMetrics::estimate(style.text, style.font_size));
        if self.metrics.len() >= MAX_CACHED_METRICS {
            self.metrics.clear();
        }
        self.metrics.insert(key, metrics);
        metrics
    }

    /// Sprites painting `run` with its left edge at `x` and alphabetic
    /// baseline at `baseline_y` (logical pixels), rasterized for `dpr`.
    pub fn sprites_for_run(
        &mut self,
        style: &BrowserTextStyle<'_>,
        color: Color4,
        x: f32,
        baseline_y: f32,
        dpr: f32,
    ) -> Vec<AtlasSpritePrimitive> {
        let metrics = self.measure(style);
        let Some(raster) = self.raster(style, color, &metrics, dpr) else {
            return Vec::new();
        };
        let left = x - RASTER_PAD_CSS;
        let top = baseline_y - metrics.ascent - RASTER_PAD_CSS;
        let height = raster.height_px as f32 / raster.scale;
        raster
            .tiles
            .iter()
            .map(|tile| AtlasSpritePrimitive {
                key: tile.key,
                rect: RectF::new(
                    left + tile.x_px as f32 / raster.scale,
                    top,
                    tile.width_px as f32 / raster.scale,
                    height,
                ),
                // Colour is baked into the pixels; the sprite tint stays white.
                color: Color4::new(1.0, 1.0, 1.0, 1.0),
                format: SpriteFormat::ColorRgba8,
                upload: Some(AtlasUpload {
                    width: tile.width_px,
                    height: raster.height_px,
                    pixels: Arc::clone(&tile.pixels),
                }),
            })
            .collect()
    }

    /// Sprites for one layout run, honouring its alignment box and the
    /// backend's origin convention (`baseline_origin`: `origin.y` is the
    /// first baseline; otherwise it is the line-box top).
    pub fn sprites_for_layout_run(
        &mut self,
        run: &TextRun,
        italic: bool,
        origin: [f32; 2],
        baseline_origin: bool,
        dpr: f32,
    ) -> Vec<AtlasSpritePrimitive> {
        let style = BrowserTextStyle {
            text: &run.content,
            family: &run.font_family,
            font_size: run.font_size,
            weight: run.font_weight,
            italic,
        };
        let metrics = self.measure(&style);
        let x = origin[0] + align_offset(run.align, metrics.width, run.max_width);
        let baseline_y = if baseline_origin {
            origin[1]
        } else {
            origin[1] + first_baseline(&metrics, run.font_size, run.line_height)
        };
        let color = Color4::from_jian_color(run.color);
        self.sprites_for_run(&style, color, x, baseline_y, dpr)
    }

    fn raster(
        &mut self,
        style: &BrowserTextStyle<'_>,
        color: Color4,
        metrics: &BrowserMetrics,
        dpr: f32,
    ) -> Option<Arc<BrowserRaster>> {
        let mut h = DefaultHasher::new();
        style.hash_into(&mut h);
        color.r.to_bits().hash(&mut h);
        color.g.to_bits().hash(&mut h);
        color.b.to_bits().hash(&mut h);
        color.a.to_bits().hash(&mut h);
        dpr.to_bits().hash(&mut h);
        let key = h.finish();
        if let Some(hit) = self.rasters.get(&key) {
            return Some(Arc::clone(hit));
        }
        let raster = Arc::new(self.rasterize_uncached(style, color, metrics, dpr, key)?);
        if self.raster_order.len() >= MAX_CACHED_RASTERS {
            if let Some(old) = self.raster_order.pop_front() {
                self.rasters.remove(&old);
            }
        }
        self.raster_order.push_back(key);
        self.rasters.insert(key, Arc::clone(&raster));
        Some(raster)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn measure_uncached(&mut self, _style: &BrowserTextStyle<'_>) -> Option<BrowserMetrics> {
        None
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn rasterize_uncached(
        &mut self,
        _style: &BrowserTextStyle<'_>,
        _color: Color4,
        _metrics: &BrowserMetrics,
        _dpr: f32,
        _key: u64,
    ) -> Option<BrowserRaster> {
        None
    }

    #[cfg(target_arch = "wasm32")]
    fn measure_uncached(&mut self, style: &BrowserTextStyle<'_>) -> Option<BrowserMetrics> {
        let (_, ctx) = self.canvas.as_ref()?;
        ctx.set_font(&css_font_shorthand(style));
        let m = ctx.measure_text(style.text).ok()?;
        let finite = |v: f64, fallback: f32| {
            let v = v as f32;
            if v.is_finite() {
                v
            } else {
                fallback
            }
        };
        let size = style.font_size.max(1.0);
        let ascent = finite(m.font_bounding_box_ascent(), size * 0.8);
        let descent = finite(m.font_bounding_box_descent(), size * 0.2);
        Some(BrowserMetrics {
            width: finite(m.width(), 0.0).max(0.0),
            ascent,
            descent,
            ink_ascent: finite(m.actual_bounding_box_ascent(), ascent),
            ink_descent: finite(m.actual_bounding_box_descent(), descent),
        })
    }

    #[cfg(target_arch = "wasm32")]
    fn rasterize_uncached(
        &mut self,
        style: &BrowserTextStyle<'_>,
        color: Color4,
        metrics: &BrowserMetrics,
        dpr: f32,
        key: u64,
    ) -> Option<BrowserRaster> {
        let (canvas, ctx) = self.canvas.as_ref()?;
        let css_w = metrics.width + RASTER_PAD_CSS * 2.0;
        let css_h = metrics.font_height() + RASTER_PAD_CSS * 2.0;
        if !(css_w.is_finite() && css_h.is_finite()) || css_w <= 0.0 || css_h <= 0.0 {
            return None;
        }
        // Huge display text is rasterized below device resolution rather
        // than overflowing the atlas; it is sampled up by the sprite quad.
        let scale = dpr.max(1.0).min(MAX_TILE_PX as f32 / css_h);
        let width_px = (css_w * scale).ceil().clamp(1.0, 16_384.0) as u32;
        let height_px = (css_h * scale).ceil().clamp(1.0, MAX_TILE_PX as f32) as u32;

        canvas.set_width(width_px);
        canvas.set_height(height_px);
        let s = f64::from(scale);
        ctx.set_transform(s, 0.0, 0.0, s, 0.0, 0.0).ok()?;
        ctx.clear_rect(0.0, 0.0, f64::from(css_w), f64::from(css_h));
        ctx.set_font(&css_font_shorthand(style));
        ctx.set_text_baseline("alphabetic");
        ctx.set_fill_style_str(&format!(
            "rgba({},{},{},{})",
            (color.r * 255.0).round(),
            (color.g * 255.0).round(),
            (color.b * 255.0).round(),
            color.a.clamp(0.0, 1.0)
        ));
        ctx.fill_text(
            style.text,
            f64::from(RASTER_PAD_CSS),
            f64::from(RASTER_PAD_CSS + metrics.ascent),
        )
        .ok()?;
        let data = ctx
            .get_image_data(0.0, 0.0, f64::from(width_px), f64::from(height_px))
            .ok()?
            .data()
            .0;

        let row_bytes = width_px as usize * 4;
        let tiles = tile_columns(width_px, MAX_TILE_PX)
            .into_iter()
            .enumerate()
            .map(|(i, (x, w))| {
                let mut pixels = Vec::with_capacity(w as usize * height_px as usize * 4);
                for row in data.chunks_exact(row_bytes) {
                    let start = x as usize * 4;
                    pixels.extend_from_slice(&row[start..start + w as usize * 4]);
                }
                RasterTile {
                    key: key ^ ((i as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)),
                    x_px: x,
                    width_px: w,
                    pixels: Arc::new(pixels),
                }
            })
            .collect();
        Some(BrowserRaster {
            height_px,
            scale,
            tiles,
        })
    }
}

#[cfg(target_arch = "wasm32")]
fn create_scratch_canvas() -> Option<(
    web_sys::HtmlCanvasElement,
    web_sys::CanvasRenderingContext2d,
)> {
    use wasm_bindgen::JsCast;
    let document = web_sys::window()?.document()?;
    let canvas: web_sys::HtmlCanvasElement =
        document.create_element("canvas").ok()?.dyn_into().ok()?;
    let ctx: web_sys::CanvasRenderingContext2d = canvas.get_context("2d").ok()??.dyn_into().ok()?;
    Some((canvas, ctx))
}

#[cfg(test)]
#[path = "browser_text_tests.rs"]
mod tests;
