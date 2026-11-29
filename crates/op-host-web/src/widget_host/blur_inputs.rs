//! Blur-on-blank-press — thin web adapter over
//! `op_editor_ui::widgets::host_scroll_slides_bridge::OverlayPickerHostExt`.

use op_editor_ui::widgets::host_scroll_slides_bridge::OverlayPickerHostExt;

use super::WidgetHost;

impl WidgetHost {
    pub(in crate::widget_host) fn commit_property_family_focus_if_any(&mut self) -> bool {
        let was_focused = self.editor_state.ui.property_focus.is_some()
            || self.editor_state.editor_ui.effect_param_focus.is_some();
        if was_focused {
            self.commit_property_focus_if_any();
        }
        was_focused
    }

    pub(in crate::widget_host) fn blur_text_inputs_on_blank_press(&mut self) -> bool {
        self.blur_text_inputs_shared()
    }
}
