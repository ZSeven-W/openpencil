//! Floating VariablesPanel press dispatch on the web host — thin adapter over
//! `op_editor_ui::widgets::host_dispatch_bridge::VariablesHostExt`.

use super::WidgetHost;
use op_editor_ui::widgets::host_dispatch_bridge::VariablesHostExt;

impl WidgetHost {
    pub(in crate::widget_host) fn dispatch_variables_panel_press(
        &mut self,
        x: f32,
        y: f32,
        vw: f32,
        vh: f32,
    ) -> bool {
        VariablesHostExt::dispatch_variables_panel_press(self, x, y, vw, vh)
    }
}
