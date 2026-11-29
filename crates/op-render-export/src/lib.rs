//! Cross-platform pure-Rust raster, SVG, motion, and vector PDF export.
//!
//! Raster (PNG/JPEG/WEBP) renders through the SAME scene painter the live
//! editor canvas uses — `canvas_viewport_paint::paint_node` driven over
//! `jian-render`'s headless `wgpu` offscreen renderer (`WgpuSceneRasterizer`) —
//! and encodes pixels in pure Rust (`png`, `jpeg-encoder`, `zenwebp` lossy +
//! lossless).
//!
//! PDF emits real vector PDF operators via `krilla`, with `@2x` headless
//! `wgpu` local raster fallbacks for non-vector effects (`ShaderFill`,
//! `MeshGradient`, `Blur`, `BackgroundBlur`, `DropShadow`).
//!
//! SVG goes through a separate hand-rolled serializer (`export_svg`).
//!
//! Background: PNG / WEBP transparent; JPEG forced white (TS parity — JPEG has
//! no alpha so a "transparent" JPEG would read as black).
//! Scale: caller picks @1x / @2x / @3x (clamped to `[0.5, 8.0]`).
//! Output size is hard-capped (see [`MAX_RASTER_SIDE_PX`] /
//! [`MAX_RASTER_TOTAL_PX`]) so a huge document or screenshot padding cannot
//! force a giant GPU allocation.

use op_editor_ui::layout_scene::{LayoutScene, SceneNode, ScenePage};
use op_editor_ui::Rect;
use std::path::Path as StdPath;

mod editor;
mod error;
#[cfg(all(feature = "motion-export", not(target_env = "ohos")))]
pub mod motion;
pub mod pdf;
pub mod pdf_krilla;
mod pdf_krilla_geom;
pub mod raster_encode;
mod svg;
pub mod wgpu_rasterizer;

pub use editor::{
    default_export_file_name, export_editor_state, export_editor_state_to_path, EditorExportScope,
    ExportArtifact,
};
pub use error::ExportError;
pub use pdf_krilla::{
    needs_local_raster, render_board_pages_pdf_bytes as render_board_pages_krilla_pdf_bytes,
    render_node_on_page_pdf_bytes as render_node_on_page_krilla_pdf_bytes,
    render_nodes_pdf_bytes as render_nodes_krilla_pdf_bytes,
    render_page_pdf_bytes as render_page_krilla_pdf_bytes,
    render_scene_pdf_bytes as render_scene_krilla_pdf_bytes, KrillaPdfError, KrillaPdfOptions,
    LocalRasterCallback, LocalRasterError, LocalRasterOutput,
};
pub use raster_encode::{
    encode_jpeg_rgba8, encode_png_rgba8, encode_rgba8, encode_webp_rgba8,
    export_nodes_with_rasterizer, local_raster_callback_from_rasterizer, OffscreenSceneRasterizer,
    RasterEncodeError, Rgba8Frame, WebpMode,
};
pub use svg::{export_node_svg, export_svg, render_node_svg_bytes, render_svg_bytes};
pub use wgpu_rasterizer::{
    render_node_pdf_bytes_with_wgpu, render_node_raster_bytes_wgpu,
    render_page_pdf_bytes_with_wgpu, render_page_raster_bytes_wgpu, render_page_webp_bytes_wgpu,
    render_scene_pdf_bytes_with_wgpu, with_default_wgpu_rasterizer, WgpuExportError,
    WgpuRasterizerError, WgpuSceneRasterizer,
};

const MARGIN: f32 = 0.0;

#[cfg(all(feature = "motion-export", not(target_env = "ohos")))]
use op_motion_export::clamp_scale;
#[cfg(all(feature = "motion-export", not(target_env = "ohos")))]
use op_motion_export::collect_raster_bounds as collect_bounds;
/// Hard ceilings for the offscreen raster surface (16384 px per side, 64 MPx total).
#[cfg(all(feature = "motion-export", not(target_env = "ohos")))]
pub use op_motion_export::{MAX_RASTER_SIDE_PX, MAX_RASTER_TOTAL_PX};

/// Hard ceilings for the offscreen raster surface (16384 px per side, 64 MPx total).
#[cfg(not(all(feature = "motion-export", not(target_env = "ohos"))))]
pub const MAX_RASTER_SIDE_PX: i64 = 16_384;
/// Hard ceiling for total offscreen raster pixels (64 MPx).
#[cfg(not(all(feature = "motion-export", not(target_env = "ohos"))))]
pub const MAX_RASTER_TOTAL_PX: i64 = 64_000_000;

#[cfg(not(all(feature = "motion-export", not(target_env = "ohos"))))]
fn clamp_scale(scale: f32) -> f32 {
    if scale.is_finite() {
        scale.clamp(0.5, 8.0)
    } else {
        2.0
    }
}

#[cfg(not(all(feature = "motion-export", not(target_env = "ohos"))))]
fn collect_bounds(n: &SceneNode, parent_xform: glam::Affine2, acc: &mut BoundsAcc) {
    use op_editor_ui::scene_bounds::{normalize_rect, own_paint_corners, PaintCornerRules};
    const RASTER_PAINT_RULES: PaintCornerRules = PaintCornerRules {
        gradient_paints: false,
        image_paints: false,
    };
    if n.hidden {
        return;
    }
    let pivot_rect = n.aggregate_bounds();
    let rotate_self =
        n.rotation.abs() > f32::EPSILON && (pivot_rect.size.x != 0.0 || pivot_rect.size.y != 0.0);
    let local_xform = if rotate_self {
        let pivot = glam::Vec2::new(
            pivot_rect.origin.x + pivot_rect.size.x * 0.5,
            pivot_rect.origin.y + pivot_rect.size.y * 0.5,
        );
        parent_xform
            * glam::Affine2::from_translation(pivot)
            * glam::Affine2::from_angle(n.rotation)
            * glam::Affine2::from_translation(-pivot)
    } else {
        parent_xform
    };
    if let Some(local_corners) = own_paint_corners(n, RASTER_PAINT_RULES) {
        for p in local_corners {
            let w = local_xform.transform_point2(p);
            acc.add(w.x, w.y, w.x, w.y);
        }
    }
    if n.clip_content && !n.children.is_empty() && n.bounds.size.x > 0.0 && n.bounds.size.y > 0.0 {
        let nr = normalize_rect(n.bounds);
        for (x, y) in [
            (nr.origin.x, nr.origin.y),
            (nr.origin.x + nr.size.x, nr.origin.y),
            (nr.origin.x + nr.size.x, nr.origin.y + nr.size.y),
            (nr.origin.x, nr.origin.y + nr.size.y),
        ] {
            let w = local_xform.transform_point2(glam::Vec2::new(x, y));
            acc.add(w.x, w.y, w.x, w.y);
        }
        return;
    }
    for child in &n.children {
        collect_bounds(child, local_xform, acc);
    }
}

/// Raster export format. Matches TS ExportDialog's PNG / JPEG / WEBP options;
/// SVG has its own entry point (`export_svg`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RasterFormat {
    Png,
    Jpeg,
    Webp,
}

impl RasterFormat {
    /// Encoder quality. PNG ignores it (lossless); JPEG/WEBP land on 92 to
    /// match TS (`quality: 0.92` in `canvas.toDataURL`).
    pub fn quality(self) -> u32 {
        match self {
            RasterFormat::Png => 100,
            RasterFormat::Jpeg | RasterFormat::Webp => 92,
        }
    }

    /// True when the format supports transparency. JPEG does not, so the
    /// background must be filled white before drawing.
    pub fn supports_alpha(self) -> bool {
        !matches!(self, RasterFormat::Jpeg)
    }

    /// Lookup by file extension (lowercase). Returns `None` for unknown extensions.
    #[allow(dead_code)]
    pub fn from_extension(ext: &str) -> Option<RasterFormat> {
        match ext {
            "png" => Some(RasterFormat::Png),
            "jpg" | "jpeg" => Some(RasterFormat::Jpeg),
            "webp" => Some(RasterFormat::Webp),
            _ => None,
        }
    }

    /// Human-readable label for error messages ("PNG" / "JPEG" / "WEBP").
    pub fn user_label(self) -> &'static str {
        match self {
            RasterFormat::Png => "PNG",
            RasterFormat::Jpeg => "JPEG",
            RasterFormat::Webp => "WEBP",
        }
    }
}

/// Raster export with explicit format + scale. Scale clamped to `[0.5, 8.0]`;
/// NaN / inf fall back to `2.0`.
pub fn export_raster(
    scene: &LayoutScene,
    target: &StdPath,
    format: RasterFormat,
    scale: f32,
) -> Result<(), ExportError> {
    let scale = clamp_scale(scale);
    let page = scene.active_page().ok_or(ExportError::NoActivePage)?;
    let bounds = page_bounds(page).ok_or(ExportError::NothingToExport)?;
    let data = render_nodes_raster_bytes(bounds, &page.children, format, scale, MARGIN)?;
    std::fs::write(target, data).map_err(|e| ExportError::Write(e.to_string()))?;
    Ok(())
}

/// Raster-export a single node + its subtree by id.
pub fn export_node_raster(
    scene: &LayoutScene,
    node_id: &str,
    target: &StdPath,
    format: RasterFormat,
    scale: f32,
) -> Result<(), ExportError> {
    export_node_raster_with_margin(scene, node_id, target, format, scale, MARGIN)
}

/// Like [`export_node_raster`] but with a caller-chosen transparent border
/// (`margin`, doc px) around the node bounds.
pub fn export_node_raster_with_margin(
    scene: &LayoutScene,
    node_id: &str,
    target: &StdPath,
    format: RasterFormat,
    scale: f32,
    margin: f32,
) -> Result<(), ExportError> {
    let scale = clamp_scale(scale);
    let page = scene.active_page().ok_or(ExportError::NoActivePage)?;
    let node = page
        .find(node_id)
        .ok_or_else(|| ExportError::NodeNotFoundOnActivePage {
            node_id: node_id.to_string(),
        })?;
    let mut acc = BoundsAcc::new();
    collect_bounds(node, glam::Affine2::IDENTITY, &mut acc);
    let bounds = acc
        .into_rect()
        .ok_or_else(|| ExportError::NodePaintsNothing {
            node_id: node_id.to_string(),
        })?;
    let data = render_nodes_raster_bytes(
        bounds,
        std::slice::from_ref(node),
        format,
        scale,
        margin.max(0.0),
    )?;
    std::fs::write(target, data).map_err(|e| ExportError::Write(e.to_string()))?;
    Ok(())
}

/// In-memory variant of [`export_node_raster`] — renders a single node by id
/// and returns encoded bytes instead of writing a file.
pub fn render_node_raster_bytes(
    scene: &LayoutScene,
    node_id: &str,
    format: RasterFormat,
    scale: f32,
) -> Result<Vec<u8>, ExportError> {
    let page = scene.active_page().ok_or(ExportError::NoActivePage)?;
    render_node_on_page_raster_bytes(page, node_id, format, scale)
}

/// Render one resolved page to encoded raster bytes without consulting
/// [`LayoutScene::active_page_index`].
pub fn render_page_raster_bytes(
    page: &ScenePage,
    format: RasterFormat,
    scale: f32,
) -> Result<Vec<u8>, ExportError> {
    let bounds = page_bounds(page).ok_or_else(|| ExportError::PageEmpty {
        page_id: page.id.clone(),
    })?;
    render_nodes_raster_bytes(bounds, &page.children, format, clamp_scale(scale), MARGIN)
}

/// Render one node from its resolved containing page to encoded raster bytes.
pub fn render_node_on_page_raster_bytes(
    page: &ScenePage,
    node_id: &str,
    format: RasterFormat,
    scale: f32,
) -> Result<Vec<u8>, ExportError> {
    let node = page
        .find(node_id)
        .ok_or_else(|| ExportError::NodeNotFoundOnPage {
            node_id: node_id.to_string(),
            page_id: page.id.clone(),
        })?;
    if node.hidden {
        return Err(ExportError::NodeHidden {
            node_id: node_id.to_string(),
        });
    }
    let mut acc = BoundsAcc::new();
    collect_bounds(node, glam::Affine2::IDENTITY, &mut acc);
    let bounds = acc
        .into_rect()
        .ok_or_else(|| ExportError::NodePaintsNothing {
            node_id: node_id.to_string(),
        })?;
    render_nodes_raster_bytes(
        bounds,
        std::slice::from_ref(node),
        format,
        clamp_scale(scale),
        MARGIN,
    )
}

/// Render a slice of scene nodes cropped to `bounds` (with doc-px `margin`)
/// through the shared headless `wgpu` rasterizer and pure-Rust encoder.
pub fn render_nodes_raster_bytes(
    bounds: Rect,
    nodes: &[SceneNode],
    format: RasterFormat,
    scale: f32,
    margin: f32,
) -> Result<Vec<u8>, ExportError> {
    let scale = clamp_scale(scale);
    let frame = with_default_wgpu_rasterizer(|rasterizer| {
        rasterizer.render_nodes_rgba8_with_margin(
            nodes,
            bounds,
            scale,
            margin,
            format.supports_alpha(),
        )
    })?;
    Ok(encode_rgba8(
        &frame.pixels,
        frame.width,
        frame.height,
        format,
    )?)
}

pub(crate) fn raster_size(
    bounds: Rect,
    scale: f32,
    margin: f32,
) -> Result<(i32, i32), ExportError> {
    #[cfg(all(feature = "motion-export", not(target_env = "ohos")))]
    {
        Ok(op_motion_export::raster_size(bounds, scale, margin)?)
    }
    #[cfg(not(all(feature = "motion-export", not(target_env = "ohos"))))]
    {
        let width = ((bounds.size.x + margin * 2.0) * scale).round();
        let height = ((bounds.size.y + margin * 2.0) * scale).round();
        if !width.is_finite() || !height.is_finite() {
            return Err(ExportError::NonFiniteOutputSize);
        }
        let width_px = (width as i64).max(1);
        let height_px = (height as i64).max(1);
        if width_px > MAX_RASTER_SIDE_PX
            || height_px > MAX_RASTER_SIDE_PX
            || width_px.saturating_mul(height_px) > MAX_RASTER_TOTAL_PX
        {
            return Err(ExportError::OutputTooLarge {
                width_px,
                height_px,
            });
        }
        Ok((width_px as i32, height_px as i32))
    }
}

/// Bounding rect over every paintable node on `page`.
pub fn page_bounds(page: &ScenePage) -> Option<Rect> {
    let mut acc = BoundsAcc::new();
    for n in &page.children {
        collect_bounds(n, glam::Affine2::IDENTITY, &mut acc);
    }
    acc.into_rect()
}

/// Painted bounds for one node and its visible subtree.
pub fn node_bounds(node: &SceneNode) -> Option<Rect> {
    let mut acc = BoundsAcc::new();
    collect_bounds(node, glam::Affine2::IDENTITY, &mut acc);
    acc.into_rect()
}

pub(crate) use op_editor_ui::scene_bounds::BoundsAcc;

#[cfg(test)]
pub mod test_support {
    //! Shared helpers for the export test modules — build a `LayoutScene`
    //! directly without going through `op-pen-loader`.

    use op_editor_ui::layout_scene::NodeKind;
    use op_editor_ui::layout_scene::{LayoutScene, SceneNode, ScenePage};
    use op_editor_ui::{Color, Rect};

    /// A single-page scene holding `children` as top-level nodes.
    pub fn scene_with(children: Vec<SceneNode>) -> LayoutScene {
        LayoutScene {
            pages: vec![ScenePage {
                id: "p1".into(),
                name: "Page 1".into(),
                children,
            }],
            active_page_index: 0,
        }
    }

    /// A filled rectangle scene node at `(x, y, w, h)`.
    pub fn filled_rect(id: &str, x: f32, y: f32, w: f32, h: f32, fill: Color) -> SceneNode {
        let mut n = SceneNode::leaf(id, NodeKind::Rect);
        n.bounds = Rect::xywh(x, y, w, h);
        n.fill = Some(fill);
        n
    }
}

#[cfg(test)]
mod tests;
