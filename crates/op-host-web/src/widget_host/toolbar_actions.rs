//! Toolbar action dispatch for web press/click paths — panel toggles
//! delegate to the shared `EditorUiState` transitions.

use super::WidgetHost;
use op_editor_ui::widgets::host_residual_bridge::HostResidualExt;
use op_editor_ui::widgets::ToolbarAction;

impl WidgetHost {
    pub(in crate::widget_host) fn dispatch_toolbar_action(
        &mut self,
        action: ToolbarAction,
    ) -> bool {
        if let Some(handled) = self.apply_toolbar_toggle_shared(action) {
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
