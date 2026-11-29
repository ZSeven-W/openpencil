//! Canvas comments — native-only keyboard toggle; shared paint/press/hover
//! live on `op_editor_ui::widgets::host_surface_bridge::EditorHostSurfaceExt`.

use super::WidgetHostNative;

impl WidgetHostNative {
    /// `C` — arm / disarm comment mode (same as the toolbar button).
    pub fn apply_toggle_comment_mode(&mut self) -> bool {
        self.dispatch_toolbar_action(op_editor_ui::widgets::ToolbarAction::ToggleComments)
    }
}
