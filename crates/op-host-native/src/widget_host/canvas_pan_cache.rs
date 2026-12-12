//! Canvas pan cache on `WidgetHostNative`.
//!
//! While a pure pan gesture is hot, the canvas document pass (background,
//! grid, nodes) is recorded once into a retained backend layer larger than
//! the canvas and blitted at the moving pan offset, so a page with thousands
//! of nodes costs one textured quad per frame instead of a full node walk.
//! The layer is re-recorded when the viewport leaves it, and dropped when
//! the scene rebuilds, the zoom changes, images are still decoding, or the
//! gesture ends (the next frame then paints normally at full quality).

use super::WidgetHostNative;
use op_editor_ui::widgets::canvas_pan_layer::CanvasPanLayer;
use op_editor_ui::{Point2D, Rect};

/// Extra layer extent beyond the canvas, as a fraction of each axis, split
/// between the two sides with the larger share ahead of the pan direction.
const PAN_LAYER_MARGIN: f32 = 0.5;
const PAN_LAYER_LEAD: f32 = 0.7;

/// Largest layer edge in physical pixels (`jian_render` refuses more).
const MAX_LAYER_EDGE_PX: f32 = jian_render::MAX_CACHED_LAYER_EDGE_PX as f32;

pub(in crate::widget_host) struct CanvasPanCache {
    key: u64,
    /// Layer top-left relative to the document origin on screen, in
    /// canvas px at `zoom`; fixed while the layer lives.
    offset: Point2D,
    size: Point2D,
    zoom: f32,
    canvas_rect: Rect,
    last_pan: (f32, f32),
}

pub(in crate::widget_host) struct PanCacheRestore {
    pub _tiles: Vec<Rect>,
}

impl WidgetHostNative {
    /// Whether the current frame would be eligible for pan caching.
    pub(in crate::widget_host) fn pan_cache_usable(&self) -> bool {
        self.fast_interaction_active()
            && self.preview.is_none()
            && self
                .layout_transition
                .as_ref()
                .is_none_or(|transition| !transition.is_active(self.now_ms))
            && op_editor_core::agent_indicators::snapshot_at_if_active(self.now_ms).is_none()
            && self.node_drag.is_none()
            && self.marquee_drag.is_none()
            && self.editor_state.editor_ui.starter_ghost.is_none()
            && !op_editor_ui::shader_clock::animated_shader_on_screen()
            && !op_editor_ui::widgets::canvas_paint_scene::motion_timeline_playing(
                &self.editor_state,
            )
    }

    /// The retained layer the canvas should paint its document pass
    /// through this frame, (re)planning it as the viewport moves. `None`
    /// paints the canvas directly.
    pub(in crate::widget_host) fn plan_pan_layer(
        &mut self,
        canvas_rect: Rect,
        dpi: f32,
    ) -> Option<CanvasPanLayer> {
        if !self.pan_cache_usable()
            || self.last_gesture_was_zoom
            || self.editor_state.ui.text_editing.is_some()
            || images_still_loading()
        {
            self.pan_cache = None;
            return None;
        }
        let viewport = &self.editor_state.viewport;
        let (pan_x, pan_y, zoom) = (viewport.pan_x, viewport.pan_y, viewport.zoom);
        let doc_origin = Point2D::new(canvas_rect.origin.x + pan_x, canvas_rect.origin.y + pan_y);
        let mut moved = (0.0, 0.0);
        if let Some(cache) = self.pan_cache.as_mut() {
            if cache.zoom == zoom && cache.canvas_rect == canvas_rect {
                moved = (pan_x - cache.last_pan.0, pan_y - cache.last_pan.1);
                cache.last_pan = (pan_x, pan_y);
                let bounds = Rect {
                    origin: Point2D::new(
                        doc_origin.x + cache.offset.x,
                        doc_origin.y + cache.offset.y,
                    ),
                    size: cache.size,
                };
                if rect_contains(bounds, canvas_rect) {
                    self.pan_cache_blits += 1;
                    return Some(CanvasPanLayer {
                        key: cache.key,
                        bounds,
                    });
                }
                self.pan_cache_scrolls += 1;
            }
        }
        let bounds = layer_bounds(canvas_rect, dpi, moved)?;
        self.pan_cache_builds += 1;
        let key = self.pan_cache_builds;
        self.pan_cache = Some(CanvasPanCache {
            key,
            offset: Point2D::new(
                bounds.origin.x - doc_origin.x,
                bounds.origin.y - doc_origin.y,
            ),
            size: bounds.size,
            zoom,
            canvas_rect,
            last_pan: (pan_x, pan_y),
        });
        Some(CanvasPanLayer { key, bounds })
    }

    /// After a frame painted through the pan layer: a layer that just
    /// queued image decodes captured placeholders, so it must not be reused.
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

fn rect_contains(outer: Rect, inner: Rect) -> bool {
    outer.origin.x <= inner.origin.x
        && outer.origin.y <= inner.origin.y
        && outer.origin.x + outer.size.x >= inner.origin.x + inner.size.x
        && outer.origin.y + outer.size.y >= inner.origin.y + inner.size.y
}

/// The canvas grown by [`PAN_LAYER_MARGIN`] on each axis (as far as the
/// layer size cap allows), with the larger share on the side the pan is
/// exposing, aligned to device pixels. `None` when even the bare canvas
/// exceeds the cap.
fn layer_bounds(canvas: Rect, dpi: f32, moved: (f32, f32)) -> Option<Rect> {
    let dpi = dpi.max(1.0);
    let max_edge = MAX_LAYER_EDGE_PX / dpi;
    let axis = |origin: f32, size: f32, moved: f32| -> Option<(f32, f32)> {
        if size <= 0.0 || size > max_edge {
            return None;
        }
        let margin = (size * PAN_LAYER_MARGIN)
            .min(max_edge - size - 2.0 / dpi)
            .max(0.0);
        // Content moving toward +axis exposes the -axis side.
        let lead = if moved > 0.0 {
            PAN_LAYER_LEAD
        } else if moved < 0.0 {
            1.0 - PAN_LAYER_LEAD
        } else {
            0.5
        };
        let start = ((origin - margin * lead) * dpi).floor() / dpi;
        let end = ((origin + size + margin * (1.0 - lead)) * dpi).ceil() / dpi;
        Some((start, end - start))
    };
    let (x, w) = axis(canvas.origin.x, canvas.size.x, moved.0)?;
    let (y, h) = axis(canvas.origin.y, canvas.size.y, moved.1)?;
    Some(Rect {
        origin: Point2D::new(x, y),
        size: Point2D::new(w, h),
    })
}

#[cfg(test)]
mod tests {
    use super::{layer_bounds, rect_contains, MAX_LAYER_EDGE_PX};
    use op_editor_ui::{Point2D, Rect};

    fn canvas() -> Rect {
        Rect {
            origin: Point2D::new(240.5, 48.0),
            size: Point2D::new(1000.0, 700.0),
        }
    }

    #[test]
    fn layer_covers_the_canvas_on_device_pixels() {
        let bounds = layer_bounds(canvas(), 2.0, (0.0, 0.0)).expect("fits");
        assert!(rect_contains(bounds, canvas()));
        for v in [
            bounds.origin.x,
            bounds.origin.y,
            bounds.size.x,
            bounds.size.y,
        ] {
            assert_eq!((v * 2.0).fract(), 0.0, "{v} is not on a device pixel");
        }
        assert!(bounds.size.x * 2.0 <= MAX_LAYER_EDGE_PX);
        assert!(bounds.size.y * 2.0 <= MAX_LAYER_EDGE_PX);
    }

    #[test]
    fn margin_leads_the_side_the_pan_exposes() {
        let c = canvas();
        // Content moving down (+y) exposes the top edge.
        let bounds = layer_bounds(c, 1.0, (0.0, 40.0)).expect("fits");
        let above = c.origin.y - bounds.origin.y;
        let below = bounds.origin.y + bounds.size.y - (c.origin.y + c.size.y);
        assert!(above > below * 2.0, "above={above} below={below}");
    }

    #[test]
    fn margin_shrinks_to_the_size_cap_and_gives_up_past_it() {
        let wide = Rect {
            origin: Point2D::new(0.0, 0.0),
            size: Point2D::new(1900.0, 900.0),
        };
        let bounds = layer_bounds(wide, 2.0, (0.0, 0.0)).expect("fits");
        assert!(bounds.size.x * 2.0 <= MAX_LAYER_EDGE_PX);
        assert!(rect_contains(bounds, wide));
        let too_wide = Rect {
            size: Point2D::new(2100.0, 900.0),
            ..wide
        };
        assert!(layer_bounds(too_wide, 2.0, (0.0, 0.0)).is_none());
    }
}
