//! Toolbar action dispatch for native press/click paths — panel toggles
//! delegate to the shared `EditorUiState` transitions.

use super::WidgetHostNative;
use op_editor_ui::widgets::host_residual_bridge::HostResidualExt;
use op_editor_ui::widgets::ToolbarAction;

impl WidgetHostNative {
    pub(in crate::widget_host) fn dispatch_toolbar_action(
        &mut self,
        action: ToolbarAction,
    ) -> bool {
        if let Some(handled) = self.apply_toolbar_toggle_shared(action) {
            return handled;
        }
        match action {
            ToolbarAction::Undo => self.apply_undo(),
            ToolbarAction::Redo => self.apply_redo(),
            _ => false,
        }
    }
}
