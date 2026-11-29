//! Toolbar action dispatch for web press/click paths — panel toggles
//! delegate to the shared `EditorUiState` transitions.

use super::WidgetHost;

impl WidgetHost {
    pub(in crate::widget_host) fn dispatch_toolbar_action(
        &mut self,
        action: op_editor_ui::widgets::ToolbarAction,
    ) -> bool {
        use op_editor_ui::widgets::ToolbarAction;
        if let Some(handled) =
            op_editor_ui::widgets::host_scene_home_flow::apply_toolbar_panel_toggle(
                &mut self.editor_state,
                action,
            )
        {
            self.mark_dirty();
            return handled;
        }
        match action {
            ToolbarAction::Undo => {
                let acted = self.editor_state.undo();
                if acted {
                    self.mark_dirty();
                    self.refresh_missing_fonts_after_history_change();
                }
                acted
            }
            ToolbarAction::Redo => {
                let acted = self.editor_state.redo();
                if acted {
                    self.mark_dirty();
                    self.refresh_missing_fonts_after_history_change();
                }
                acted
            }
            _ => false,
        }
    }
}
