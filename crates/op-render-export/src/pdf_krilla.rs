//! Pure-Rust vector PDF renderer built on `krilla`.
//!
//! Walks a layout-resolved [`LayoutScene`] (`ScenePage` / `SceneNode`) and
//! emits native vector PDF primitives (rectangles, rounded rectangles, ovals,
//! polygons, SVG paths with `NonZero`/`EvenOdd` fill rules, linear/radial
//! gradients, strokes, opacity/blend modes, clip scopes, embedded bitmap
//! images, and subsetted vector text runs) with zero Skia dependency.
//!
//! Effects without a native vector PDF representation — `ShaderFill`,
//! `MeshGradient`, `Blur`, `BackgroundBlur`, and `DropShadow` — delegate to an
//! optional [`LocalRasterCallback`] hook so callers (e.g. headless `wgpu`) can
//! rasterize the node's local bounds at `@2x` into a transparent PNG XObject
//! while keeping sibling vectors and text 100% selectable and searchable.

use std::collections::HashMap;
use std::sync::OnceLock;

use krilla::geom::Transform;
use krilla::page::PageSettings;
use krilla::paint::FillRule;
use krilla::surface::Surface;
use krilla::text::Font;
use krilla::{Document, SerializeSettings};
use op_editor_ui::layout_scene::{
    LayoutScene, NodeKind, SceneFillLayer, SceneFillType, SceneGradient, SceneNode, ScenePage,
};
use op_editor_ui::{ImageBlendMode, Rect};

use crate::pdf_krilla_geom::{affine_to_krilla, node_affine, rounded_rect_path};
use crate::ExportError;

#[path = "pdf_krilla_media.rs"]
mod media;
#[path = "pdf_krilla_paint.rs"]
mod paint;

use media::draw_png_xobject;
use paint::{map_blend_mode, norm_f32, paint_own_fill, paint_own_stroke};

/// Default page margin in PDF points (matches `pdf.rs`).
pub const DEFAULT_PDF_MARGIN: f32 = 16.0;

/// Default `@2x` density multiplier passed to [`LocalRasterCallback`].
pub const DEFAULT_LOCAL_RASTER_SCALE: f32 = 2.0;

/// Embedded SIL OFL fallback typeface (Roboto Regular, ~35 KiB) so pure-Rust
/// PDF text works out of the box even in minimal headless containers.
const BUNDLED_FALLBACK_FONT: &[u8] =
    include_bytes!("../../op-host-native/assets/Roboto-Regular.ttf");

/// Structured errors returned by the pure-Rust `krilla` PDF exporter.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KrillaPdfError {
    /// The scene has no active page.
    #[error("no active page")]
    NoActivePage,
    /// None of the pages or nodes have paintable bounds.
    #[error("nothing to export")]
    NothingToExport,
    /// A specific page has no visible paintable content.
    #[error("page {page_id} has no visible content to export")]
    PageEmpty { page_id: String },
    /// The requested node id was not found on the given page.
    #[error("node {node_id} not found on page {page_id}")]
    NodeNotFoundOnPage { node_id: String, page_id: String },
    /// The requested node is hidden.
    #[error("node {node_id} is hidden and cannot be exported")]
    NodeHidden { node_id: String },
    /// The requested node paints no geometry.
    #[error("node {node_id} paints nothing")]
    NodePaintsNothing { node_id: String },
    /// No node ids were passed to multi-node PDF export.
    #[error("no node ids provided")]
    NoNodeIdsRequested,
    /// None of the requested node ids had paintable content.
    #[error("no requested nodes have paintable content on the active page")]
    NoRequestedNodesPaint,
    /// Computed page width or height was non-positive or non-finite.
    #[error("invalid PDF page dimensions: {width}x{height}")]
    InvalidPageSize { width: String, height: String },
    /// The caller-supplied or bundled font failed to parse.
    #[error("failed to load PDF font: {reason}")]
    FontLoad { reason: String },
    /// The caller's [`LocalRasterCallback`] returned an error.
    #[error("local raster fallback failed for node {node_id}: {source}")]
    RasterFallbackFailed {
        node_id: String,
        #[source]
        source: LocalRasterError,
    },
    /// `krilla` failed to finish serializing the PDF document.
    #[error("PDF serialization failed: {reason}")]
    PdfSerialize { reason: String },
}

/// Structured failure returned by a [`LocalRasterCallback`] implementation.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LocalRasterError {
    /// The offscreen backend failed to allocate the local raster surface.
    #[error("failed to allocate local raster surface ({width_px}x{height_px} px)")]
    SurfaceAllocation { width_px: u32, height_px: u32 },
    /// The offscreen backend reported a rendering failure.
    #[error("local rasterization failed: {reason}")]
    RenderFailed { reason: String },
    /// Encoding the locally rasterized RGBA8 pixels into PNG failed.
    #[error("local raster PNG encoding failed: {0}")]
    Encode(#[from] crate::raster_encode::RasterEncodeError),
    /// The PNG bytes returned by the callback could not be decoded by `krilla`.
    #[error("invalid PNG XObject returned by local rasterizer: {reason}")]
    InvalidPng { reason: String },
}

impl From<KrillaPdfError> for ExportError {
    fn from(err: KrillaPdfError) -> Self {
        match err {
            KrillaPdfError::NoActivePage => ExportError::NoActivePage,
            KrillaPdfError::NothingToExport => ExportError::NothingToExport,
            KrillaPdfError::PageEmpty { page_id } => ExportError::PageEmpty { page_id },
            KrillaPdfError::NodeNotFoundOnPage { node_id, page_id } => {
                ExportError::NodeNotFoundOnPage { node_id, page_id }
            }
            KrillaPdfError::NodeHidden { node_id } => ExportError::NodeHidden { node_id },
            KrillaPdfError::NodePaintsNothing { node_id } => {
                ExportError::NodePaintsNothing { node_id }
            }
            KrillaPdfError::NoNodeIdsRequested => ExportError::NoNodeIdsRequested,
            KrillaPdfError::NoRequestedNodesPaint => ExportError::NoRequestedNodesPaint,
            KrillaPdfError::InvalidPageSize { .. } => ExportError::NonFiniteOutputSize,
            KrillaPdfError::FontLoad { .. }
            | KrillaPdfError::RasterFallbackFailed { .. }
            | KrillaPdfError::PdfSerialize { .. } => ExportError::PdfEncoderEmpty,
        }
    }
}

/// Transparent PNG XObject returned by [`LocalRasterCallback`] for non-vector
/// node effects (`ShaderFill`, `MeshGradient`, `Blur`, `BackgroundBlur`, `Shadow`).
#[derive(Debug, Clone)]
pub struct LocalRasterOutput {
    /// Transparent PNG bytes encoding the locally rasterized node bounds.
    pub png_bytes: Vec<u8>,
    /// Destination rectangle in document coordinates where the PNG XObject
    /// should be placed (may expand beyond `node.bounds` for shadows/blur).
    pub dest_bounds: Rect,
}

/// Hook invoked whenever the pure-Rust vector PDF renderer encounters a node
/// with effects or fills that cannot be expressed as native vector PDF ops
/// (`ShaderFill`, `MeshGradient`, `Blur`, `BackgroundBlur`, `Shadow`).
///
/// Arguments:
/// - `node`: the [`SceneNode`] requiring local offscreen rasterization.
/// - `scale`: requested pixel density multiplier (default `2.0` for `@2x`).
///
/// Returning `Ok(Some(output))` embeds `output.png_bytes` as a transparent PNG
/// XObject at `output.dest_bounds` (covering the node's rendered subtree when
/// node-level `Blur`/`BackgroundBlur`/`Shadow` effects are present, or replacing
/// the non-vector fill while preserving vector strokes and children for
/// `Shader`/`MeshGradient`-only nodes). Returning `Ok(None)` falls back to
/// best-effort vector drawing.
pub type LocalRasterCallback<'a> =
    dyn FnMut(&SceneNode, f32) -> Result<Option<LocalRasterOutput>, LocalRasterError> + 'a;

/// Configuration for pure-Rust `krilla` PDF export.
pub struct KrillaPdfOptions<'a> {
    /// Page margin in PDF points (default [`DEFAULT_PDF_MARGIN`]).
    pub margin: f32,
    /// Pixel density multiplier passed to [`Self::local_raster`] (default `2.0`).
    pub raster_fallback_scale: f32,
    /// Optional default font used when no family match is found in [`Self::fonts`].
    /// Falls back to the bundled Roboto Regular font when `None`.
    pub default_font: Option<Font>,
    /// Optional family-name (lowercase) to `Font` lookup table.
    pub fonts: HashMap<String, Font>,
    /// Optional hook to rasterize non-vector effects at `@2x` into a PNG XObject.
    pub local_raster: Option<&'a mut LocalRasterCallback<'a>>,
    /// Low-level `krilla` serialization settings (compression, PDF version, etc.).
    pub serialize_settings: SerializeSettings,
}

impl Default for KrillaPdfOptions<'_> {
    fn default() -> Self {
        Self {
            margin: DEFAULT_PDF_MARGIN,
            raster_fallback_scale: DEFAULT_LOCAL_RASTER_SCALE,
            default_font: None,
            fonts: HashMap::new(),
            local_raster: None,
            serialize_settings: SerializeSettings::default(),
        }
    }
}

/// Returns `true` when `node` uses any fill or effect that has no native vector
/// PDF representation (`ShaderFill`, `MeshGradient`, `Blur`, `BackgroundBlur`,
/// or `DropShadow`).
pub fn needs_local_raster(node: &SceneNode) -> bool {
    has_non_vector_effect(node) || has_non_vector_fill(node)
}

fn has_non_vector_effect(node: &SceneNode) -> bool {
    !node.effects.is_empty()
}

fn has_non_vector_fill(node: &SceneNode) -> bool {
    node.shader.is_some()
        || matches!(
            node.fill_type,
            SceneFillType::Shader | SceneFillType::MeshGradient
        )
        || matches!(node.gradient, Some(SceneGradient::Mesh { .. }))
        || node.fill_layers.iter().any(|layer| {
            matches!(
                layer,
                SceneFillLayer::Shader { .. }
                    | SceneFillLayer::Gradient {
                        gradient: SceneGradient::Mesh { .. },
                        ..
                    }
            )
        })
}

/// Loads the crate's bundled fallback typeface once per process.
pub fn bundled_fallback_font() -> Option<Font> {
    static FONT: OnceLock<Option<Font>> = OnceLock::new();
    FONT.get_or_init(|| Font::new(BUNDLED_FALLBACK_FONT.to_vec().into(), 0))
        .clone()
}

/// Renders every non-empty page in `scene` as a multi-page pure-Rust vector PDF.
///
/// Mirrors [`crate::pdf::render_pdf_bytes`]: every emitted page shares the
/// union page size (`max_w + 2*margin`, `max_h + 2*margin`), and empty pages
/// are skipped.
pub fn render_scene_pdf_bytes(
    scene: &LayoutScene,
    options: &mut KrillaPdfOptions<'_>,
) -> Result<Vec<u8>, KrillaPdfError> {
    let bounds_per_page: Vec<Option<Rect>> = scene.pages.iter().map(crate::page_bounds).collect();
    if !bounds_per_page.iter().any(Option::is_some) {
        return Err(KrillaPdfError::NothingToExport);
    }
    let margin = options.margin.max(0.0);
    let mut max_w = 0.0_f32;
    let mut max_h = 0.0_f32;
    for b in bounds_per_page.iter().flatten() {
        max_w = max_w.max(b.size.x);
        max_h = max_h.max(b.size.y);
    }
    let settings = make_page_settings(max_w + margin * 2.0, max_h + margin * 2.0)?;

    let mut doc = Document::new_with(options.serialize_settings.clone());
    for (page, bounds_opt) in scene.pages.iter().zip(bounds_per_page.iter()) {
        let Some(bounds) = bounds_opt else {
            continue;
        };
        let mut pdf_page = doc.start_page_with(settings.clone());
        let mut surface = pdf_page.surface();
        surface.push_transform(&Transform::from_translate(
            margin - bounds.origin.x,
            margin - bounds.origin.y,
        ));
        let paint_res = paint_nodes(&mut surface, &page.children, options);
        surface.pop();
        surface.finish();
        pdf_page.finish();
        paint_res?;
    }
    finish_document(doc)
}

/// Renders a single resolved [`ScenePage`] as a one-page pure-Rust vector PDF.
pub fn render_page_pdf_bytes(
    page: &ScenePage,
    options: &mut KrillaPdfOptions<'_>,
) -> Result<Vec<u8>, KrillaPdfError> {
    let bounds = crate::page_bounds(page).ok_or_else(|| KrillaPdfError::PageEmpty {
        page_id: page.id.clone(),
    })?;
    let margin = options.margin.max(0.0);
    let settings = make_page_settings(bounds.size.x + margin * 2.0, bounds.size.y + margin * 2.0)?;
    let mut doc = Document::new_with(options.serialize_settings.clone());
    let mut pdf_page = doc.start_page_with(settings);
    let mut surface = pdf_page.surface();
    surface.push_transform(&Transform::from_translate(
        margin - bounds.origin.x,
        margin - bounds.origin.y,
    ));
    let paint_res = paint_nodes(&mut surface, &page.children, options);
    surface.pop();
    surface.finish();
    pdf_page.finish();
    paint_res?;
    finish_document(doc)
}

/// Renders one node from `page` as a tightly cropped pure-Rust vector PDF page.
pub fn render_node_on_page_pdf_bytes(
    page: &ScenePage,
    node_id: &str,
    options: &mut KrillaPdfOptions<'_>,
) -> Result<Vec<u8>, KrillaPdfError> {
    let node = page
        .find(node_id)
        .ok_or_else(|| KrillaPdfError::NodeNotFoundOnPage {
            node_id: node_id.to_string(),
            page_id: page.id.clone(),
        })?;
    if node.hidden {
        return Err(KrillaPdfError::NodeHidden {
            node_id: node_id.to_string(),
        });
    }
    let bounds = crate::node_bounds(node).ok_or_else(|| KrillaPdfError::NodePaintsNothing {
        node_id: node_id.to_string(),
    })?;
    let margin = options.margin.max(0.0);
    let settings = make_page_settings(bounds.size.x + margin * 2.0, bounds.size.y + margin * 2.0)?;
    let mut doc = Document::new_with(options.serialize_settings.clone());
    let mut pdf_page = doc.start_page_with(settings);
    let mut surface = pdf_page.surface();
    surface.push_transform(&Transform::from_translate(
        margin - bounds.origin.x,
        margin - bounds.origin.y,
    ));
    let paint_res = paint_node(&mut surface, node, options);
    surface.pop();
    surface.finish();
    pdf_page.finish();
    paint_res?;
    finish_document(doc)
}

/// Renders each requested node id on the active page as its own PDF page.
pub fn render_nodes_pdf_bytes(
    scene: &LayoutScene,
    node_ids: &[&str],
    options: &mut KrillaPdfOptions<'_>,
) -> Result<Vec<u8>, KrillaPdfError> {
    let page = scene.active_page().ok_or(KrillaPdfError::NoActivePage)?;
    if node_ids.is_empty() {
        return Err(KrillaPdfError::NoNodeIdsRequested);
    }
    let mut pairs = Vec::new();
    for &id in node_ids {
        let Some(node) = page.find(id) else {
            continue;
        };
        let Some(bounds) = crate::node_bounds(node) else {
            continue;
        };
        pairs.push((node, bounds));
    }
    if pairs.is_empty() {
        return Err(KrillaPdfError::NoRequestedNodesPaint);
    }
    let margin = options.margin.max(0.0);
    let mut max_w = 0.0_f32;
    let mut max_h = 0.0_f32;
    for (_, b) in &pairs {
        max_w = max_w.max(b.size.x);
        max_h = max_h.max(b.size.y);
    }
    let settings = make_page_settings(max_w + margin * 2.0, max_h + margin * 2.0)?;
    let mut doc = Document::new_with(options.serialize_settings.clone());
    for (node, bounds) in pairs {
        let mut pdf_page = doc.start_page_with(settings.clone());
        let mut surface = pdf_page.surface();
        surface.push_transform(&Transform::from_translate(
            margin - bounds.origin.x,
            margin - bounds.origin.y,
        ));
        let paint_res = paint_node(&mut surface, node, options);
        surface.pop();
        surface.finish();
        pdf_page.finish();
        paint_res?;
    }
    finish_document(doc)
}

/// Renders one PDF page per slide/board node in authored order, sized strictly
/// to each node's `bounds` with zero margin (deck/slides presentation parity).
pub fn render_board_pages_pdf_bytes(
    slides: &[&SceneNode],
    options: &mut KrillaPdfOptions<'_>,
) -> Result<Vec<u8>, KrillaPdfError> {
    if slides.is_empty() {
        return Err(KrillaPdfError::NothingToExport);
    }
    let mut doc = Document::new_with(options.serialize_settings.clone());
    for &node in slides {
        let bounds = node.bounds;
        let settings = make_page_settings(bounds.size.x, bounds.size.y)?;
        let mut pdf_page = doc.start_page_with(settings);
        let mut surface = pdf_page.surface();
        surface.push_transform(&Transform::from_translate(
            -bounds.origin.x,
            -bounds.origin.y,
        ));
        let paint_res = paint_node(&mut surface, node, options);
        surface.pop();
        surface.finish();
        pdf_page.finish();
        paint_res?;
    }
    finish_document(doc)
}

fn make_page_settings(width: f32, height: f32) -> Result<PageSettings, KrillaPdfError> {
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return Err(KrillaPdfError::InvalidPageSize {
            width: width.to_string(),
            height: height.to_string(),
        });
    }
    PageSettings::from_wh(width, height).ok_or_else(|| KrillaPdfError::InvalidPageSize {
        width: width.to_string(),
        height: height.to_string(),
    })
}

fn finish_document(doc: Document) -> Result<Vec<u8>, KrillaPdfError> {
    doc.finish().map_err(|e| KrillaPdfError::PdfSerialize {
        reason: format!("{e:?}"),
    })
}

fn paint_nodes(
    surface: &mut Surface<'_>,
    nodes: &[SceneNode],
    options: &mut KrillaPdfOptions<'_>,
) -> Result<(), KrillaPdfError> {
    // Scene children are stored topmost-first; paint back-to-front.
    for node in nodes.iter().rev() {
        paint_node(surface, node, options)?;
    }
    Ok(())
}

fn paint_node(
    surface: &mut Surface<'_>,
    node: &SceneNode,
    options: &mut KrillaPdfOptions<'_>,
) -> Result<(), KrillaPdfError> {
    if node.hidden {
        return Ok(());
    }

    let mut pushes = 0usize;
    let xform = node_affine(node);
    if xform != glam::Affine2::IDENTITY {
        surface.push_transform(&affine_to_krilla(xform));
        pushes += 1;
    }

    let comp_opacity = if node.composite_opacity.is_finite() {
        node.composite_opacity.clamp(0.0, 1.0)
    } else {
        1.0
    };
    if comp_opacity < 1.0 {
        surface.push_opacity(norm_f32(comp_opacity));
        pushes += 1;
    }

    if node.blend_mode != ImageBlendMode::Normal {
        surface.push_blend_mode(map_blend_mode(node.blend_mode));
        pushes += 1;
    }

    let res = paint_node_body(surface, node, options);

    for _ in 0..pushes {
        surface.pop();
    }
    res
}

fn paint_node_body(
    surface: &mut Surface<'_>,
    node: &SceneNode,
    options: &mut KrillaPdfOptions<'_>,
) -> Result<(), KrillaPdfError> {
    let mut fill_rasterized = false;
    if needs_local_raster(node) {
        let scale =
            if options.raster_fallback_scale.is_finite() && options.raster_fallback_scale > 0.0 {
                options.raster_fallback_scale
            } else {
                DEFAULT_LOCAL_RASTER_SCALE
            };
        if let Some(cb) = options.local_raster.as_deref_mut() {
            let output =
                cb(node, scale).map_err(|source| KrillaPdfError::RasterFallbackFailed {
                    node_id: node.id.clone(),
                    source,
                })?;
            if let Some(raster) = output {
                draw_png_xobject(surface, &raster.png_bytes, raster.dest_bounds, &node.id)?;
                if has_non_vector_effect(node) {
                    // Effect rasterization covers the node's visual subtree.
                    return Ok(());
                }
                // Fill-only rasterization (ShaderFill / MeshGradient) preserves
                // crisp vector strokes and selectable vector child nodes.
                fill_rasterized = true;
            }
        }
    }

    let defer_stroke = matches!(node.kind, NodeKind::Rect | NodeKind::Frame)
        && !node.children.is_empty()
        && node.stroke.is_some();

    if !fill_rasterized {
        paint_own_fill(surface, node, options);
    }
    if !defer_stroke {
        paint_own_stroke(surface, node);
    }

    let children = node.visible_children();
    if !children.is_empty() {
        let clip_path = if node.clip_content {
            rounded_rect_path(node.bounds, node.corner_radius, node.corner_radii)
        } else {
            None
        };
        if let Some(ref clip) = clip_path {
            surface.push_clip_path(clip, &FillRule::NonZero);
        }
        let child_res = paint_nodes(surface, children, options);
        if clip_path.is_some() {
            surface.pop();
        }
        child_res?;
    }

    if defer_stroke {
        paint_own_stroke(surface, node);
    }
    Ok(())
}

#[cfg(test)]
#[path = "pdf_krilla_tests.rs"]
mod tests;
