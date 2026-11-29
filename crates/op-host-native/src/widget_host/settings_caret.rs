//! Settings-modal input transitions live on
//! `op_editor_ui::widgets::host_surface_bridge::EditorHostSurfaceExt`; keep
//! only the public inherent entry point here.

use op_editor_ui::widgets::host_surface_bridge::EditorHostSurfaceExt;

use super::WidgetHostNative;

impl WidgetHostNative {
    pub fn apply_settings_caret(&mut self, forward: bool) -> bool {
        self.host_apply_settings_caret(forward)
    }
}
