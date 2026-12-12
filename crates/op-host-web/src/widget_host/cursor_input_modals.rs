//! Top of the web host's cursor-move ladder: pointer-capture drags and modal
//! cursor owners — delegates shared modal hover logic to `OverlayPickerHostExt`.

use op_editor_ui::widgets::host_dispatch_bridge::PenHostExt;
use op_editor_ui::widgets::host_scroll_slides_bridge::{OverlayPickerHostExt, ScrollHostExt};
use op_editor_ui::Point2D;

use super::WidgetHost;

impl WidgetHost {
    pub(in crate::widget_host) fn cursor_move_modal_tiers(
        &mut self,
        x: f32,
        y: f32,
    ) -> Option<bool> {
        let (vw, vh) = (self.last_viewport_w, self.last_viewport_h);
        if self.drag_variable_columns(x, vw, vh) {
            return Some(true);
        }
        if self.apply_path_anchor_drag_move(x, y) {
            return Some(true);
        }
        if self.variables_resize.is_some() && self.apply_variables_panel_resize(x, y, vw, vh) {
            return Some(true);
        }
        let point = Point2D::new(x, y);
        // So does a LayerPanel Pages / Layers divider drag.
        if op_editor_ui::widgets::layer_split_flow::drag(&mut self.editor_state, point) {
            self.mark_dirty();
            return Some(true);
        }
        if op_editor_ui::widgets::motion_timeline_flow::drag(
            &mut self.editor_state,
            point,
            vw,
            vh,
            self.now_ms,
            !self.alt_held,
        ) {
            self.mark_dirty();
            return Some(true);
        }
        if let Some(handled) = self.cursor_move_missing_fonts_and_diagnostics_shared(x, y, vw, vh) {
            return Some(handled);
        }
        if self.editor_state.editor_ui.agent_settings_open {
            return Some(self.update_agent_settings_hover(x, y));
        }
        self.cursor_move_export_and_account_modals_shared(x, y, vw, vh)
    }
}
