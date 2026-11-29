//! Thin native dispatch arm for the shared Prompt Center press flow.

use op_editor_ui::widgets::host_scroll_slides_bridge::OverlayPickerHostExt;

use super::WidgetHostNative;

impl WidgetHostNative {
    pub(in crate::widget_host) fn dispatch_prompt_center_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        self.dispatch_prompt_center_press_shared(
            x,
            y,
            viewport_width,
            viewport_height,
            epoch_millis(),
        )
    }
}

fn epoch_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u128::from(u64::MAX)) as u64)
        .unwrap_or(0)
}
