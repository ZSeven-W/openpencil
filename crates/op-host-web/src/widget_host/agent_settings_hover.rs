//! Agent-settings modal hover tracking on the web `WidgetHost`.
//!
//! Delegates the full modal hover sweep to
//! `op_editor_ui::widgets::agent_settings_hover_flow`.

use super::WidgetHost;
use op_editor_ui::widgets::agent_settings_hover_flow as hover_flow;
use op_editor_ui::widgets::agent_settings_panel::AgentSettingsPanel;
use op_editor_ui::Point2D;

impl WidgetHost {
    /// Sync every agent-settings hover flag from the cursor.
    /// Returns `true` when any hover state changed.
    pub(in crate::widget_host) fn update_agent_settings_hover(&mut self, x: f32, y: f32) -> bool {
        let snap = {
            let tab = self.editor_state.editor_ui.agent_settings.tab;
            let panel = AgentSettingsPanel::for_web_editor(&self.editor_state);
            let panel_rect = panel.rect(self.last_viewport_w, self.last_viewport_h);
            let fonts_panel = AgentSettingsPanel::for_editor(&self.editor_state);
            let fonts_rect = fonts_panel.rect(self.last_viewport_w, self.last_viewport_h);
            hover_flow::probe_agent_settings_hover(
                tab,
                &panel,
                panel_rect,
                Some((&fonts_panel, fonts_rect)),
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
