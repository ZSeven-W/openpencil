//! Image-node property dispatch for the web host now lives on
//! `op_editor_ui::widgets::host_dispatch_bridge::ImagePanelHostExt`; keep
//! only the public inherent entry points here.

use super::WidgetHost;
use op_editor_ui::widgets::host_dispatch_bridge::ImagePanelHostExt;

impl WidgetHost {
    pub fn apply_image_panel_edge(&mut self, end: bool, extend: bool) -> bool {
        self.host_apply_image_panel_edge(end, extend)
    }

    pub fn apply_image_panel_caret(&mut self, forward: bool, extend: bool) -> bool {
        self.host_apply_image_panel_caret(forward, extend)
    }
}
