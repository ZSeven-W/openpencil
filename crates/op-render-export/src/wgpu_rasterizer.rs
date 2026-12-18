//! Headless `wgpu` offscreen scene rasterizer backed by `jian-gpu` and
//! `jian-render::offscreen::OffscreenRenderer`.
//!
//! Implements [`OffscreenSceneRasterizer`] with zero Skia dependencies, driving
//! OpenPencil's shared [`canvas_viewport_paint::paint_node`] painter directly
//! over `jian_render::PainterSceneAdapter`, and wiring straight into
//! [`crate::pdf_krilla`]'s `@2x` [`crate::pdf_krilla::LocalRasterCallback`]
//! hook for non-vector effects (`ShaderFill`, `MeshGradient`, `Blur`,
//! `BackgroundBlur`, `DropShadow`).

use std::sync::{Mutex, OnceLock};

use jian_gpu::GpuContext;
use jian_render::{Color4, OffscreenConfig, OffscreenRenderError, OffscreenRenderer};
use op_editor_ui::layout_scene::{LayoutScene, SceneNode, ScenePage};
use op_editor_ui::widgets::{canvas_viewport_paint, PaintCx};
use op_editor_ui::{Point2D, Rect};

use crate::pdf_krilla::{
    render_board_pages_pdf_bytes, render_node_on_page_pdf_bytes, render_nodes_pdf_bytes,
    render_page_pdf_bytes, render_scene_pdf_bytes, KrillaPdfError, KrillaPdfOptions,
};
use crate::raster_encode::{
    encode_webp_rgba8, export_nodes_with_rasterizer, local_raster_callback_from_rasterizer,
    OffscreenSceneRasterizer, RasterEncodeError, Rgba8Frame, WebpMode,
};
use crate::{clamp_scale, ExportError, RasterFormat, MAX_RASTER_SIDE_PX, MAX_RASTER_TOTAL_PX};

/// Structured errors returned by [`WgpuSceneRasterizer`].
#[derive(Debug, thiserror::Error)]
pub enum WgpuRasterizerError {
    /// Non-finite or non-positive export bounds or scale factor.
    #[error("invalid wgpu raster bounds ({width}x{height}) or scale ({scale})")]
    InvalidBounds { width: f32, height: f32, scale: f32 },
    /// Requested output exceeds hard per-side or total-pixel safety caps.
    #[error(
        "wgpu raster output {width_px}x{height_px} px exceeds the size cap ({MAX_RASTER_SIDE_PX} px per side, {MAX_RASTER_TOTAL_PX} px total)"
    )]
    OutputTooLarge { width_px: i64, height_px: i64 },
    /// `jian-render` offscreen pass failed.
    #[error("wgpu offscreen rendering failed: {0}")]
    Offscreen(#[from] OffscreenRenderError),
    /// `jian-gpu` device or surface error.
    #[error("wgpu GPU context error: {0}")]
    Gpu(#[from] jian_gpu::GpuError),
}

/// Structured errors returned by the high-level pure-Rust WGPU export helpers.
#[derive(Debug, thiserror::Error)]
pub enum WgpuExportError {
    /// The target page has no visible paintable content.
    #[error("page {page_id} has no visible content to export")]
    PageEmpty { page_id: String },
    /// The requested node id does not exist on the given page.
    #[error("node {node_id} not found on page {page_id}")]
    NodeNotFoundOnPage { node_id: String, page_id: String },
    /// The requested node is hidden.
    #[error("node {node_id} is hidden and cannot be exported")]
    NodeHidden { node_id: String },
    /// The requested node paints no geometry.
    #[error("node {node_id} paints nothing")]
    NodePaintsNothing { node_id: String },
    /// Headless WGPU rasterization failed.
    #[error(transparent)]
    Rasterize(#[from] WgpuRasterizerError),
    /// Pure-Rust PNG / JPEG / WebP encoding failed.
    #[error(transparent)]
    Encode(#[from] RasterEncodeError),
}

impl From<WgpuExportError> for ExportError {
    fn from(err: WgpuExportError) -> Self {
        match err {
            WgpuExportError::PageEmpty { page_id } => ExportError::PageEmpty { page_id },
            WgpuExportError::NodeNotFoundOnPage { node_id, page_id } => {
                ExportError::NodeNotFoundOnPage { node_id, page_id }
            }
            WgpuExportError::NodeHidden { node_id } => ExportError::NodeHidden { node_id },
            WgpuExportError::NodePaintsNothing { node_id } => {
                ExportError::NodePaintsNothing { node_id }
            }
            WgpuExportError::Rasterize(WgpuRasterizerError::OutputTooLarge {
                width_px,
                height_px,
            }) => ExportError::OutputTooLarge {
                width_px,
                height_px,
            },
            WgpuExportError::Rasterize(WgpuRasterizerError::InvalidBounds { .. }) => {
                ExportError::NonFiniteOutputSize
            }
            WgpuExportError::Rasterize(_) => ExportError::SurfaceAlloc,
            WgpuExportError::Encode(enc) => enc.into(),
        }
    }
}

/// Pure-Rust headless `wgpu` scene rasterizer implementing [`OffscreenSceneRasterizer`].
///
/// Reuses one `wgpu` device, pipeline cache, glyph atlas, and MSAA offscreen
/// target across repeated PNG/JPEG/WebP exports and `krilla` `@2x` PDF local
/// rasterization callbacks.
pub struct WgpuSceneRasterizer {
    renderer: OffscreenRenderer,
}

impl WgpuSceneRasterizer {
    /// Initializes a headless `wgpu` offscreen rasterizer (Metal / DX12 /
    /// Vulkan / lavapipe / WARP).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new_headless() -> Result<Self, WgpuRasterizerError> {
        let renderer = OffscreenRenderer::new_headless()?;
        Ok(Self { renderer })
    }

    /// Wraps an existing [`GpuContext`] in a `WgpuSceneRasterizer`.
    pub fn from_context(ctx: GpuContext) -> Self {
        Self {
            renderer: OffscreenRenderer::from_context(ctx),
        }
    }

    /// Borrows the underlying `jian-render` [`OffscreenRenderer`].
    pub fn renderer(&self) -> &OffscreenRenderer {
        &self.renderer
    }

    /// Mutably borrows the underlying `jian-render` [`OffscreenRenderer`].
    pub fn renderer_mut(&mut self) -> &mut OffscreenRenderer {
        &mut self.renderer
    }

    /// Renders `nodes` cropped to `bounds` with an optional doc-px `margin` at
    /// `scale`, returning straight (unpremultiplied) RGBA8 pixels whose exact
    /// dimensions match [`op_motion_export::raster_size`].
    pub fn render_nodes_rgba8_with_margin(
        &mut self,
        nodes: &[SceneNode],
        bounds: Rect,
        scale: f32,
        margin: f32,
        transparent: bool,
    ) -> Result<Rgba8Frame, WgpuRasterizerError> {
        self.render_with_overlay(
            nodes,
            bounds,
            clamp_scale(scale),
            margin,
            transparent,
            |_, _, _| {},
        )
    }

    pub fn render_with_overlay(
        &mut self,
        nodes: &[SceneNode],
        bounds: Rect,
        scale: f32,
        margin: f32,
        transparent: bool,
        overlay: impl FnOnce(&mut PaintCx<'_>, Point2D, f32),
    ) -> Result<Rgba8Frame, WgpuRasterizerError> {
        let margin = if margin.is_finite() {
            margin.max(0.0)
        } else {
            0.0
        };
        if !scale.is_finite()
            || scale <= 0.
            || !bounds.origin.x.is_finite()
            || !bounds.origin.y.is_finite()
            || !bounds.size.x.is_finite()
            || !bounds.size.y.is_finite()
            || bounds.size.x <= 0.0
            || bounds.size.y <= 0.0
        {
            return Err(WgpuRasterizerError::InvalidBounds {
                width: bounds.size.x,
                height: bounds.size.y,
                scale,
            });
        }

        let (phys_w, phys_h) = match crate::raster_size(bounds, scale, margin) {
            Ok(size) => size,
            Err(ExportError::OutputTooLarge {
                width_px,
                height_px,
            }) => {
                return Err(WgpuRasterizerError::OutputTooLarge {
                    width_px,
                    height_px,
                });
            }
            Err(_) => {
                return Err(WgpuRasterizerError::InvalidBounds {
                    width: bounds.size.x,
                    height: bounds.size.y,
                    scale,
                });
            }
        };

        let clear = if transparent {
            Color4::TRANSPARENT
        } else {
            Color4::WHITE
        };
        // Size the target directly to exact physical pixels and drive
        // `canvas_viewport_paint::paint_node` at `zoom = scale` so fractional
        // bounds + margins match `op_motion_export::raster_size` to the pixel.
        let config = OffscreenConfig::new(phys_w as u32, phys_h as u32)
            .with_dpr(1.0)
            .with_clear_color(clear);

        let viewport_origin = Point2D::new(
            (margin - bounds.origin.x) * scale,
            (margin - bounds.origin.y) * scale,
        );
        let cull = no_cull();
        let mut frame = self.renderer.render_painter(&config, |adapter| {
            adapter.set_baseline_text_origin(true);
            let mut cx = PaintCx { backend: adapter };
            // Scene children are stored topmost-first; paint back-to-front.
            for node in nodes.iter().rev() {
                canvas_viewport_paint::paint_node(&mut cx, node, viewport_origin, scale, cull);
            }
            overlay(&mut cx, viewport_origin, scale);
        })?;

        unpremultiply_rgba8(&mut frame.rgba8);
        Ok(Rgba8Frame {
            width: frame.width,
            height: frame.height,
            pixels: frame.rgba8,
        })
    }
}

static DEFAULT_WGPU_RASTERIZER: OnceLock<Mutex<Option<WgpuSceneRasterizer>>> = OnceLock::new();

/// Executes `f` with a lazily initialized process-global headless
/// [`WgpuSceneRasterizer`], reusing one `wgpu` device, pipelines, and glyph
/// atlas across repeated exports and PDF local-raster callbacks (and avoiding
/// TLS destructor ordering issues with `wgpu`/Metal at thread exit).
pub fn with_default_wgpu_rasterizer<T>(
    f: impl FnOnce(&mut WgpuSceneRasterizer) -> Result<T, WgpuRasterizerError>,
) -> Result<T, ExportError> {
    let lock = DEFAULT_WGPU_RASTERIZER.get_or_init(|| Mutex::new(None));
    let mut slot = lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if slot.is_none() {
        let rasterizer = WgpuSceneRasterizer::new_headless().map_err(map_wgpu_err)?;
        *slot = Some(rasterizer);
    }
    let rasterizer = slot.as_mut().expect("initialized above");
    f(rasterizer).map_err(map_wgpu_err)
}

fn map_wgpu_err(err: WgpuRasterizerError) -> ExportError {
    match err {
        WgpuRasterizerError::OutputTooLarge {
            width_px,
            height_px,
        } => ExportError::OutputTooLarge {
            width_px,
            height_px,
        },
        WgpuRasterizerError::InvalidBounds { .. } => ExportError::NonFiniteOutputSize,
        WgpuRasterizerError::Offscreen(_) | WgpuRasterizerError::Gpu(_) => {
            ExportError::SurfaceAlloc
        }
    }
}

/// Cull rect covering all finite doc-space geometry so offscreen export paints
/// every node intersecting the cropped target bounds.
fn no_cull() -> Rect {
    Rect {
        origin: Point2D::new(-1.0e15, -1.0e15),
        size: Point2D::new(2.0e15, 2.0e15),
    }
}

/// Converts premultiplied sRGB RGBA8 readback pixels into straight
/// (unpremultiplied) RGBA8 expected by PNG, JPEG, and WebP encoders.
pub(crate) fn unpremultiply_rgba8(rgba: &mut [u8]) {
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3];
        if a == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
        } else if a < 255 {
            let a_u16 = u16::from(a);
            let half = a_u16 / 2;
            px[0] = ((u16::from(px[0]) * 255 + half) / a_u16).min(255) as u8;
            px[1] = ((u16::from(px[1]) * 255 + half) / a_u16).min(255) as u8;
            px[2] = ((u16::from(px[2]) * 255 + half) / a_u16).min(255) as u8;
        }
    }
}

impl OffscreenSceneRasterizer for WgpuSceneRasterizer {
    type Error = WgpuRasterizerError;

    fn render_nodes_rgba8(
        &mut self,
        nodes: &[SceneNode],
        bounds: Rect,
        scale: f32,
        transparent: bool,
    ) -> Result<Rgba8Frame, Self::Error> {
        self.render_nodes_rgba8_with_margin(nodes, bounds, scale, 0.0, transparent)
    }
}

/// Renders one resolved [`ScenePage`] via headless `wgpu` and encodes it into
/// PNG, JPEG (q=92), or WebP (VP8 lossy q=92) in pure Rust.
pub fn render_page_raster_bytes_wgpu(
    rasterizer: &mut WgpuSceneRasterizer,
    page: &ScenePage,
    format: RasterFormat,
    scale: f32,
) -> Result<Vec<u8>, WgpuExportError> {
    let bounds = crate::page_bounds(page).ok_or_else(|| WgpuExportError::PageEmpty {
        page_id: page.id.clone(),
    })?;
    Ok(export_nodes_with_rasterizer(
        rasterizer,
        &page.children,
        bounds,
        format,
        scale,
    )?)
}

/// Renders one resolved [`ScenePage`] via headless `wgpu` and encodes it into
/// WebP using the caller-selected [`WebpMode`] (VP8 lossy or VP8L lossless).
pub fn render_page_webp_bytes_wgpu(
    rasterizer: &mut WgpuSceneRasterizer,
    page: &ScenePage,
    mode: WebpMode,
    scale: f32,
) -> Result<Vec<u8>, WgpuExportError> {
    let bounds = crate::page_bounds(page).ok_or_else(|| WgpuExportError::PageEmpty {
        page_id: page.id.clone(),
    })?;
    let frame = rasterizer.render_nodes_rgba8(&page.children, bounds, clamp_scale(scale), true)?;
    Ok(encode_webp_rgba8(
        &frame.pixels,
        frame.width,
        frame.height,
        mode,
    )?)
}

/// Renders one node from `page` via headless `wgpu` and encodes it into PNG,
/// JPEG, or WebP in pure Rust.
pub fn render_node_raster_bytes_wgpu(
    rasterizer: &mut WgpuSceneRasterizer,
    page: &ScenePage,
    node_id: &str,
    format: RasterFormat,
    scale: f32,
) -> Result<Vec<u8>, WgpuExportError> {
    let node = page
        .find(node_id)
        .ok_or_else(|| WgpuExportError::NodeNotFoundOnPage {
            node_id: node_id.to_string(),
            page_id: page.id.clone(),
        })?;
    if node.hidden {
        return Err(WgpuExportError::NodeHidden {
            node_id: node_id.to_string(),
        });
    }
    let bounds = crate::node_bounds(node).ok_or_else(|| WgpuExportError::NodePaintsNothing {
        node_id: node_id.to_string(),
    })?;
    Ok(export_nodes_with_rasterizer(
        rasterizer,
        std::slice::from_ref(node),
        bounds,
        format,
        scale,
    )?)
}

/// Exports `scene` to a pure-Rust `krilla` vector PDF with `rasterizer` wired
/// as the `@2x` local raster fallback for `ShaderFill`, `MeshGradient`, `Blur`,
/// `BackgroundBlur`, and `DropShadow` nodes.
pub fn render_scene_pdf_bytes_with_wgpu(
    rasterizer: &mut WgpuSceneRasterizer,
    scene: &LayoutScene,
    options: &mut KrillaPdfOptions<'_>,
) -> Result<Vec<u8>, KrillaPdfError> {
    let mut cb = local_raster_callback_from_rasterizer(rasterizer);
    let mut wired = KrillaPdfOptions {
        margin: options.margin,
        raster_fallback_scale: options.raster_fallback_scale,
        default_font: options.default_font.clone(),
        fonts: options.fonts.clone(),
        local_raster: Some(&mut cb),
        serialize_settings: options.serialize_settings.clone(),
    };
    render_scene_pdf_bytes(scene, &mut wired)
}

/// Exports a single [`ScenePage`] to a pure-Rust `krilla` vector PDF using
/// `rasterizer` for `@2x` local rasterization of non-vector effects.
pub fn render_page_pdf_bytes_with_wgpu(
    rasterizer: &mut WgpuSceneRasterizer,
    page: &ScenePage,
    options: &mut KrillaPdfOptions<'_>,
) -> Result<Vec<u8>, KrillaPdfError> {
    let mut cb = local_raster_callback_from_rasterizer(rasterizer);
    let mut wired = KrillaPdfOptions {
        margin: options.margin,
        raster_fallback_scale: options.raster_fallback_scale,
        default_font: options.default_font.clone(),
        fonts: options.fonts.clone(),
        local_raster: Some(&mut cb),
        serialize_settings: options.serialize_settings.clone(),
    };
    render_page_pdf_bytes(page, &mut wired)
}

/// Exports one node from `page` to a pure-Rust `krilla` vector PDF using
/// `rasterizer` for `@2x` local rasterization of non-vector effects.
pub fn render_node_pdf_bytes_with_wgpu(
    rasterizer: &mut WgpuSceneRasterizer,
    page: &ScenePage,
    node_id: &str,
    options: &mut KrillaPdfOptions<'_>,
) -> Result<Vec<u8>, KrillaPdfError> {
    let mut cb = local_raster_callback_from_rasterizer(rasterizer);
    let mut wired = KrillaPdfOptions {
        margin: options.margin,
        raster_fallback_scale: options.raster_fallback_scale,
        default_font: options.default_font.clone(),
        fonts: options.fonts.clone(),
        local_raster: Some(&mut cb),
        serialize_settings: options.serialize_settings.clone(),
    };
    render_node_on_page_pdf_bytes(page, node_id, &mut wired)
}

/// Exports selected nodes from `scene` to a multi-page `krilla` vector PDF
/// using `rasterizer` for `@2x` local rasterization of non-vector effects.
pub fn render_nodes_pdf_bytes_with_wgpu(
    rasterizer: &mut WgpuSceneRasterizer,
    scene: &LayoutScene,
    node_ids: &[&str],
    options: &mut KrillaPdfOptions<'_>,
) -> Result<Vec<u8>, KrillaPdfError> {
    let mut cb = local_raster_callback_from_rasterizer(rasterizer);
    let mut wired = KrillaPdfOptions {
        margin: options.margin,
        raster_fallback_scale: options.raster_fallback_scale,
        default_font: options.default_font.clone(),
        fonts: options.fonts.clone(),
        local_raster: Some(&mut cb),
        serialize_settings: options.serialize_settings.clone(),
    };
    render_nodes_pdf_bytes(scene, node_ids, &mut wired)
}

/// Exports deck/slide boards to a `krilla` vector PDF (one exact board-sized
/// page per slide, zero margin) with `@2x` `wgpu` local raster fallbacks.
pub fn render_board_pages_pdf_bytes_with_wgpu(
    rasterizer: &mut WgpuSceneRasterizer,
    slides: &[&SceneNode],
    options: &mut KrillaPdfOptions<'_>,
) -> Result<Vec<u8>, KrillaPdfError> {
    let mut cb = local_raster_callback_from_rasterizer(rasterizer);
    let mut wired = KrillaPdfOptions {
        margin: 0.0,
        raster_fallback_scale: options.raster_fallback_scale,
        default_font: options.default_font.clone(),
        fonts: options.fonts.clone(),
        local_raster: Some(&mut cb),
        serialize_settings: options.serialize_settings.clone(),
    };
    render_board_pages_pdf_bytes(slides, &mut wired)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "wgpu_rasterizer_tests.rs"]
mod tests;
