//! Thin native dispatch arm for the shared Scene Template Center press flow.

use op_editor_ui::widgets::host_scroll_slides_bridge::OverlayPickerHostExt;

use super::WidgetHostNative;

impl WidgetHostNative {
    pub(in crate::widget_host) fn dispatch_scene_template_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        let Some(changed) =
            self.dispatch_scene_template_press_shared(x, y, viewport_width, viewport_height)
        else {
            return false;
        };
        if changed {
            self.mark_dirty();
        }
        true
    }
}

#[cfg(test)]
#[path = "scene_template_generate_tests.rs"]
mod scene_template_generate_tests;
