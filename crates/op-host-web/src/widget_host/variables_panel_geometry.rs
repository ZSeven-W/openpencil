//! Floating VariablesPanel geometry on the web host.

use super::{WidgetHost, TOOLBAR_INSET_X, TOOLBAR_INSET_Y};
use op_editor_ui::widgets::host_picker_bridge::apply_variables_panel_resize_free;
use op_editor_ui::widgets::variables_panel_geometry_flow as vars_geometry;
use op_editor_ui::Rect;

impl WidgetHost {
    pub(in crate::widget_host) fn variables_panel_rect(
        &self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<Rect> {
        vars_geometry::variables_panel_rect(
            &self.editor_state,
            self.canvas_region(viewport_w, viewport_h),
            TOOLBAR_INSET_X,
            TOOLBAR_INSET_Y,
        )
    }

    pub(in crate::widget_host) fn apply_variables_panel_resize(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        let rect = self.variables_panel_rect(viewport_w, viewport_h);
        if let Some(dirty) = apply_variables_panel_resize_free(
            &mut self.editor_state,
            self.variables_resize,
            rect,
            x,
            y,
        ) {
            if dirty {
                self.mark_dirty();
            }
            return true;
        }
        false
    }
}
