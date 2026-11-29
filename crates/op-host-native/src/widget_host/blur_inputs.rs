//! Blur-on-blank-press — thin native adapter over
//! `op_editor_ui::widgets::host_scroll_slides_bridge::OverlayPickerHostExt`.

use op_editor_ui::widgets::host_scroll_slides_bridge::OverlayPickerHostExt;

use super::WidgetHostNative;

impl WidgetHostNative {
    pub(in crate::widget_host) fn blur_text_inputs_on_blank_press(&mut self) -> bool {
        self.blur_text_inputs_shared()
    }
}
