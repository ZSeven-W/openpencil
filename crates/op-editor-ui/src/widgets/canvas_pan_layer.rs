//! Canvas pan layer: the document part of the canvas (background, grid and
//! nodes) recorded once into a retained backend layer and blitted while a
//! pan gesture is live, instead of re-walking every node on every frame.
//!
//! The host owns content validity (`op-host-native`'s `canvas_pan_cache`):
//! it hands the canvas a [`CanvasPanLayer`] only while a pure pan is hot,
//! nothing on the page animates or decodes, and its key changes whenever
//! the scene does. The canvas mixes its own visual inputs (zoom, rect,
//! background, grid) into that key. Layer pixels never depend on hover,
//! selection or the pen draft; those overlays keep painting live on top.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use super::canvas_viewport::CanvasViewport;
use super::canvas_viewport_paint::{paint_scene_nodes_with_options_hiding, PaintNodeHits};
use crate::layout_scene::SceneNode;
use crate::widgets::PaintCx;
use crate::{Point2D, Rect, RenderBackend};

/// A retained layer covering `bounds` (canvas-space logical px at the
/// current pan). The host changes `key` whenever the layer's content would.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasPanLayer {
    pub key: u64,
    pub bounds: Rect,
}

impl CanvasViewport<'_> {
    /// Paint background, grid and nodes through the pan layer, recording
    /// it first when the backend does not hold it yet. Returns `false`
    /// (having drawn nothing) when the caller must paint them directly.
    pub(super) fn paint_through_pan_layer(&self, cx: &mut PaintCx<'_>, rect: Rect) -> bool {
        let Some(layer) = self.pan_layer else {
            return false;
        };
        // These paint into the document pass; the host already withholds
        // the layer while they are live, so this is belt and braces.
        if self.starter_ghost.is_some()
            || self.node_drag_overlay.is_some()
            || self.text_editing.is_some()
            || !cx.backend.supports_cached_layers()
        {
            return false;
        }
        let key = self.pan_layer_key(layer.key, rect, cx.backend.dpi_scale());
        if cx.backend.draw_cached_layer(key, layer.bounds) {
            return true;
        }
        if !cx.backend.begin_cached_layer(key, layer.bounds) {
            return false;
        }
        self.paint_document_layer(cx, rect, layer.bounds);
        cx.backend.end_cached_layer();
        cx.backend.draw_cached_layer(key, layer.bounds)
    }

    fn pan_layer_key(&self, host_key: u64, rect: Rect, dpi: f32) -> u64 {
        let mut hasher = DefaultHasher::new();
        host_key.hash(&mut hasher);
        let grid = self.theme.muted_foreground;
        let bg = self.canvas_background;
        for value in [
            self.viewport.zoom,
            rect.origin.x,
            rect.origin.y,
            rect.size.x,
            rect.size.y,
            dpi,
            bg.r,
            bg.g,
            bg.b,
            bg.a,
            grid.r,
            grid.g,
            grid.b,
            grid.a,
        ] {
            value.to_bits().hash(&mut hasher);
        }
        self.show_grid.hash(&mut hasher);
        self.focused_board.hash(&mut hasher);
        hasher.finish()
    }

    fn paint_document_layer(&self, cx: &mut PaintCx<'_>, rect: Rect, bounds: Rect) {
        cx.backend.fill_rect(bounds, self.canvas_background);
        if self.show_grid {
            super::canvas_viewport_grid::paint_grid_from(
                cx,
                bounds,
                rect.origin,
                &self.viewport,
                &self.theme,
            );
        }
        let Some(page) = self.scene.active_page() else {
            return;
        };
        let _ = paint_scene_nodes_with_options_hiding(
            cx,
            self.focused_roots(page),
            self.viewport_origin(rect),
            self.viewport.zoom,
            None,
            bounds,
            None,
            None,
            None,
            None,
            None,
            self.now_ms,
            None,
            None,
            None,
            self.fast_interaction,
        );
    }

    pub(super) fn viewport_origin(&self, rect: Rect) -> Point2D {
        Point2D::new(
            rect.origin.x + self.viewport.pan_x,
            rect.origin.y + self.viewport.pan_y,
        )
    }
}

/// Overlay hits (hover outline, selection handles, pen draft) for a frame
/// whose pixels came from the pan layer: walk only the roots holding one of
/// the ids, through a backend that discards every draw.
#[allow(clippy::too_many_arguments)]
pub(super) fn overlay_hits<'a>(
    cx: &mut PaintCx<'_>,
    roots: &'a [SceneNode],
    viewport_origin: Point2D,
    zoom: f32,
    cull: Rect,
    hovered: Option<&'a str>,
    selected: Option<&'a str>,
    pen: Option<&'a str>,
    now_ms: u64,
    fast_interaction: bool,
) -> PaintNodeHits<'a> {
    let mut discard = DiscardBackend {
        dpi: cx.backend.dpi_scale(),
    };
    let mut discard_cx = PaintCx {
        backend: &mut discard,
    };
    let mut hits = PaintNodeHits::default();
    let ids = [hovered, selected, pen];
    for root in roots
        .iter()
        .filter(|root| ids.iter().flatten().any(|id| root.find(id).is_some()))
    {
        hits.merge_missing(paint_scene_nodes_with_options_hiding(
            &mut discard_cx,
            std::slice::from_ref(root),
            viewport_origin,
            zoom,
            None,
            cull,
            None,
            hovered,
            selected,
            pen,
            None,
            now_ms,
            None,
            None,
            None,
            fast_interaction,
        ));
    }
    hits
}

/// Backend that discards every draw; hits are geometric and need no pixels.
struct DiscardBackend {
    dpi: f32,
}

impl RenderBackend for DiscardBackend {
    crate::discard_render_backend_draws!();
    fn dpi_scale(&self) -> f32 {
        self.dpi
    }
}
