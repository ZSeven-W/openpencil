//! Component-Browser panel press dispatch — thin native adapter over
//! `op_editor_ui::widgets::host_scroll_slides_bridge::OverlayPickerHostExt`.

use op_editor_ui::widgets::host_scroll_slides_bridge::OverlayPickerHostExt;

use super::WidgetHostNative;

impl WidgetHostNative {
    pub(in crate::widget_host) fn dispatch_component_browser_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        self.dispatch_component_browser_press_shared(x, y, viewport_width, viewport_height)
    }
}
