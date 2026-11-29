//! Thin web dispatch arm for the shared Prompt Center press flow.

use op_editor_ui::widgets::host_scroll_slides_bridge::OverlayPickerHostExt;

use super::WidgetHost;

impl WidgetHost {
    pub(in crate::widget_host) fn dispatch_prompt_center_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        let now_ms = self.now_ms;
        self.dispatch_prompt_center_press_shared(x, y, viewport_width, viewport_height, now_ms)
    }
}
