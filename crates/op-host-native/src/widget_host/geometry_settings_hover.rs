//! Agent-settings modal hover tracking for `WidgetHostNative`.
//!
//! Delegates the full modal hover sweep to
//! `op_editor_ui::widgets::agent_settings_hover_flow`.

use super::WidgetHostNative;
use op_editor_ui::widgets::agent_settings_hover_flow as hover_flow;
use op_editor_ui::Point2D;

impl WidgetHostNative {
    pub fn update_agent_settings_hover(&mut self, x: f32, y: f32) -> bool {
        self.refresh_layout_scene();
        let snap = {
            let tab = self.editor_state.editor_ui.agent_settings.tab;
            let (panel, panel_rect) =
                self.agent_settings_geometry(self.last_viewport_w, self.last_viewport_h);
            hover_flow::probe_agent_settings_hover(
                tab,
                &panel,
                panel_rect,
                None,
                Point2D::new(x, y),
            )
        };
        let changed = hover_flow::apply_agent_settings_hover(&mut self.editor_state, snap);
        if changed {
            self.mark_dirty();
        }
        changed
    }
}
