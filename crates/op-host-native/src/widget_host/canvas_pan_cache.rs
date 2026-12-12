//! Canvas layer cache on `WidgetHostNative`.
//!
//! The canvas document pass (background, grid, nodes) paints through a
//! retained backend layer the size of the canvas, anchored to the document
//! on the device-pixel grid. A frame whose view and scene are unchanged
//! (hover, selection, caret, overlay redraws) blits the layer as one quad;
//! a pan builds the next layer from the previous one shifted by whole
//! device pixels and repaints only the strips it exposes, so a page with
//! thousands of nodes costs work proportional to what scrolled into view.
//! The layer is dropped when the scene rebuilds, and bypassed during zoom
//! gestures, text editing, animation, or while images are still decoding.

use super::WidgetHostNative;
use op_editor_ui::widgets::canvas_pan_layer::CanvasPanLayer;
use op_editor_ui::{Point2D, Rect};

pub(in crate::widget_host) struct CanvasPanCache {
    key: u64,
    /// Layer top-left relative to the document origin on screen, in whole
    /// device pixels; layers on one grid copy into each other exactly.
    offset_px: (i64, i64),
    size_px: (i64, i64),
    zoom: f32,
    dpi: f32,
    canvas_rect: Rect,
}

pub(in crate::widget_host) struct PanCacheRestore {
    pub _tiles: Vec<Rect>,
}

impl WidgetHostNative {
    /// Whether the canvas may paint through the cached layer this frame.
    pub(in crate::widget_host) fn pan_cache_usable(&self) -> bool {
        !(self.fast_interaction_active() && self.last_gesture_was_zoom)
            && self.preview.is_none()
            && self
                .layout_transition
                .as_ref()
                .is_none_or(|transition| !transition.is_active(self.now_ms))
            && op_editor_core::agent_indicators::snapshot_at_if_active(self.now_ms).is_none()
            && self.node_drag.is_none()
            && self.editor_state.editor_ui.starter_ghost.is_none()
            && self.editor_state.ui.text_editing.is_none()
            && !op_editor_ui::shader_clock::animated_shader_on_screen()
            && !op_editor_ui::widgets::canvas_paint_scene::motion_timeline_playing(
                &self.editor_state,
            )
            && !images_still_loading()
    }

    /// The layer the canvas should paint its document pass through this
    /// frame. `None` paints the canvas directly.
    pub(in crate::widget_host) fn plan_pan_layer(
        &mut self,
        canvas_rect: Rect,
        dpi: f32,
    ) -> Option<CanvasPanLayer> {
        if !self.pan_cache_usable() || canvas_rect.size.x <= 0.0 || canvas_rect.size.y <= 0.0 {
            self.pan_cache = None;
            return None;
        }
        let dpi = dpi.max(0.5);
        let viewport = &self.editor_state.viewport;
        let zoom = viewport.zoom;
        let doc_origin = Point2D::new(
            canvas_rect.origin.x + viewport.pan_x,
            canvas_rect.origin.y + viewport.pan_y,
        );
        // Snap the layer's top-left down to the device grid anchored at the
        // document origin, and size it to cover the canvas from there.
        let offset_px = (
            ((canvas_rect.origin.x - doc_origin.x) * dpi).floor() as i64,
            ((canvas_rect.origin.y - doc_origin.y) * dpi).floor() as i64,
        );
        let size_px = (
            (canvas_rect.size.x * dpi).ceil() as i64 + 1,
            (canvas_rect.size.y * dpi).ceil() as i64 + 1,
        );
        let at = |offset: (i64, i64)| Rect {
            origin: Point2D::new(
                doc_origin.x + offset.0 as f32 / dpi,
                doc_origin.y + offset.1 as f32 / dpi,
            ),
            size: Point2D::new(size_px.0 as f32 / dpi, size_px.1 as f32 / dpi),
        };
        let previous = self
            .pan_cache
            .take()
            .filter(|c| c.zoom == zoom && c.dpi == dpi && c.canvas_rect == canvas_rect);
        if let Some(cache) = previous.as_ref() {
            if cache.offset_px == offset_px && cache.size_px == size_px {
                self.pan_cache_blits += 1;
                let layer = CanvasPanLayer {
                    key: cache.key,
                    bounds: at(offset_px),
                    source: None,
                };
                self.pan_cache = previous;
                return Some(layer);
            }
        }
        let source = previous.map(|cache| {
            self.pan_cache_scrolls += 1;
            (cache.key, at(cache.offset_px))
        });
        self.pan_cache_builds += 1;
        let key = self.pan_cache_builds;
        self.pan_cache = Some(CanvasPanCache {
            key,
            offset_px,
            size_px,
            zoom,
            dpi,
            canvas_rect,
        });
        Some(CanvasPanLayer {
            key,
            bounds: at(offset_px),
            source,
        })
    }

    /// After a frame painted through the layer: a layer that just queued
    /// image decodes captured placeholders, so it must not be reused.
    pub(in crate::widget_host) fn settle_pan_layer(&mut self) {
        if self.pan_cache.is_some() && images_still_loading() {
            self.pan_cache = None;
        }
    }

    /// Clear any pan-cache bookkeeping state (called on document/scene mutation).
    pub(in crate::widget_host) fn drop_pan_cache(&mut self) {
        self.pan_cache = None;
        self.pan_cache_restore = None;
    }

    /// Observability: `(blit_frames, scroll_refreshes, layer_builds)` counters.
    pub fn pan_cache_stats(&self) -> (u64, u64, u64) {
        (
            self.pan_cache_blits,
            self.pan_cache_scrolls,
            self.pan_cache_builds,
        )
    }

    /// Observability: whether a pan/zoom gesture is hot. The canvas paints
    /// at full quality either way; the slow-frame log uses this to tag
    /// gesture frames.
    pub fn interaction_degrade_active(&self) -> bool {
        self.fast_interaction_active()
    }
}

fn images_still_loading() -> bool {
    use op_editor_ui::widgets::canvas_viewport_image as images;
    images::has_pending_decodes()
        || images::has_in_flight_decodes()
        || images::has_pending_remote_image_requests()
}

#[cfg(test)]
#[path = "canvas_pan_cache_tests.rs"]
mod tests;
