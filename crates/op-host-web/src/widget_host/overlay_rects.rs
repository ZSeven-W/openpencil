//! Floating-overlay rect getters for the web `WidgetHost`.
//!
//! Ported from the native host's `widget_host/overlay_rects.rs` (and
//! the StatusBar placement helpers formerly in `press.rs`) so the web
//! paint pass + press dispatch share one source of truth for every
//! overlay's on-screen rect. Keeping these in a sibling module keeps
//! `press.rs` under the repo's 800-line cap.

use super::WidgetHost;
use op_editor_ui::widgets::host_canvas_geometry as canvas_geometry;
use op_editor_ui::widgets::host_overlay_geometry as overlay_geometry;
use op_editor_ui::{Point2D, Rect};

impl WidgetHost {
    /// The floating bottom-right StatusBar pill rect, or `None` when
    /// the canvas is too narrow to float it (matches the paint guard).
    pub(in crate::widget_host) fn status_bar_rect(
        &self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<Rect> {
        canvas_geometry::status_bar_rect(&self.editor_state, viewport_w, viewport_h)
    }

    /// Step the canvas zoom from a StatusBar `[-]` / `[+]` click,
    /// anchored at the canvas-region centre so the visible content
    /// scales in place (≈ ±20 % per click via `Viewport::zoom_at`).
    pub(in crate::widget_host) fn status_bar_zoom(
        &mut self,
        zoom_in: bool,
        viewport_w: f32,
        viewport_h: f32,
    ) {
        overlay_geometry::status_bar_zoom(&mut self.editor_state, zoom_in, viewport_w, viewport_h);
        self.mark_dirty();
    }

    /// Zoom + pan so the active page's content is framed within the canvas.
    pub(in crate::widget_host) fn zoom_to_fit(&mut self, viewport_w: f32, viewport_h: f32) {
        self.refresh_layout_scene();
        overlay_geometry::zoom_to_fit(
            &mut self.editor_state,
            &self.layout_scene,
            viewport_w,
            viewport_h,
        );
        self.mark_dirty();
    }

    /// Shape-picker dropdown rect — anchored to the right of the
    /// toolbar's shape slot. Mirrors the native host so paint, press
    /// dispatch, and hover updates can't drift apart.
    pub(in crate::widget_host) fn shape_picker_rect(
        &self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Rect {
        overlay_geometry::shape_picker_rect(&self.editor_state, viewport_w, viewport_h)
    }

    /// The open File-menu dropdown rect, or `None` when closed.
    pub(in crate::widget_host) fn file_menu_rect(&self, viewport_w: f32) -> Option<Rect> {
        overlay_geometry::file_menu_rect(&self.editor_state, viewport_w, false, self.wall_now_secs)
    }

    /// The export quick-menu dropdown rect — anchored under the TopBar
    /// download button.
    pub(in crate::widget_host) fn export_quick_menu_rect(&self, viewport_w: f32) -> Rect {
        overlay_geometry::export_quick_menu_rect(&self.editor_state, viewport_w)
    }

    /// Whether `point` is inside an open chrome dropdown that paints
    /// above floating panels.
    pub(in crate::widget_host) fn over_dropdown_overlay(
        &self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        overlay_geometry::over_dropdown_overlay(
            &self.editor_state,
            Point2D::new(x, y),
            viewport_w,
            viewport_h,
            false,
        )
    }

    #[cfg(test)]
    pub(in crate::widget_host) fn import_menu_rect(
        &self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Rect {
        overlay_geometry::import_menu_rect(&self.editor_state, viewport_w, viewport_h)
    }

    /// Floating Design-MD panel rect — `None` when the panel is
    /// closed. The top-left comes from `editor_ui.design_md_panel.pos`
    /// (centred on open), clamped so the header bar stays reachable
    /// after a viewport resize. Mirrors the native host.
    pub(in crate::widget_host) fn design_md_panel_rect(
        &self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<Rect> {
        overlay_geometry::design_md_panel_rect(&self.editor_state, viewport_w, viewport_h)
    }

    /// Floating Component-Browser panel rect — `None` when closed.
    /// Same centred-on-open + clamped placement as the Design-MD panel.
    pub(in crate::widget_host) fn component_browser_panel_rect(
        &self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<Rect> {
        overlay_geometry::component_browser_panel_rect(&self.editor_state, viewport_w, viewport_h)
    }

    /// Asset Center gallery rect — `None` when closed.
    pub(in crate::widget_host) fn scene_template_panel_rect(
        &self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<Rect> {
        overlay_geometry::scene_template_panel_rect(&self.editor_state, viewport_w, viewport_h)
    }

    /// The gallery's dimming layer — `None` when closed.
    pub(in crate::widget_host) fn scene_template_scrim_rect(
        &self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<Rect> {
        overlay_geometry::scene_template_scrim_rect(&self.editor_state, viewport_w, viewport_h)
    }

    pub(in crate::widget_host) fn prompt_center_panel_rect(
        &self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<Rect> {
        overlay_geometry::prompt_center_panel_rect(&self.editor_state, viewport_w, viewport_h)
    }

    /// Floating Icon-picker panel rect — `None` when closed. Centred
    /// compact searchable panel, same placement as the native host.
    pub(in crate::widget_host) fn icon_picker_panel_rect(
        &self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<Rect> {
        overlay_geometry::icon_picker_panel_rect(&self.editor_state, viewport_w, viewport_h)
    }

    /// The post-import HTML diagnostics card — `None` while it is
    /// dismissed or the last import degraded nothing. The whole card
    /// counts, not just the scrollable rows viewport: the header is
    /// opaque chrome and a wheel / press over it must not reach the
    /// canvas underneath. Mirrors the native host.
    #[cfg(test)]
    pub(in crate::widget_host) fn html_import_diagnostics_rect(
        &self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<Rect> {
        op_editor_ui::widgets::html_import_diagnostics_flow::panel_rect(
            &self.editor_state,
            viewport_w,
            viewport_h,
        )
    }

    /// Whether `point` is inside ANY top-most floating panel
    /// (Design-MD / Variables / Icon picker / Component browser). Used
    /// to suppress lower-layer input updates under overlapping panels.
    ///
    /// The HTML-import diagnostics card joins them: it is non-modal (an
    /// outside press still reaches the canvas) but it is opaque, so
    /// input landing ON it belongs to it.
    pub(in crate::widget_host) fn over_topmost_panel(
        &self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        overlay_geometry::over_topmost_panel(
            &self.editor_state,
            Point2D::new(x, y),
            viewport_w,
            viewport_h,
        )
    }

    /// Panels painted above Chat. Variables is intentionally excluded.
    pub(in crate::widget_host) fn over_true_topmost_panel(
        &self,
        point: Point2D,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        overlay_geometry::over_true_topmost_panel(&self.editor_state, point, viewport_w, viewport_h)
    }
}
