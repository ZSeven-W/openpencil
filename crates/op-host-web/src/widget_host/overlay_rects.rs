//! Web-only floating-overlay rect getters; all shared overlay rect & zoom
//! helpers live on `op_editor_ui::widgets::host_surface_bridge::EditorHostSurfaceExt`.

use super::WidgetHost;
use op_editor_ui::widgets::host_overlay_geometry as overlay_geometry;
use op_editor_ui::{Point2D, Rect};

impl WidgetHost {
    /// The open File-menu dropdown rect, or `None` when closed.
    pub(in crate::widget_host) fn file_menu_rect(&self, viewport_w: f32) -> Option<Rect> {
        overlay_geometry::file_menu_rect(&self.editor_state, viewport_w, false, self.wall_now_secs)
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
}
