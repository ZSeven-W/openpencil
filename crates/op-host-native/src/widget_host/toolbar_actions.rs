//! Toolbar action dispatch for native press/click paths — panel toggles
//! delegate to the shared `EditorUiState` transitions.

use super::WidgetHostNative;

impl WidgetHostNative {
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
            ToolbarAction::Undo => self.apply_undo(),
            ToolbarAction::Redo => self.apply_redo(),
            _ => false,
        }
    }
}
