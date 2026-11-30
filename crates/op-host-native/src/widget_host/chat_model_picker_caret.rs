//! Thin wrappers over the shared chat model-picker filter-input
//! transitions (`op_editor_ui::widgets::host_residual_bridge`).

use op_editor_ui::widgets::host_residual_bridge::HostResidualExt;

use super::WidgetHostNative;

impl WidgetHostNative {
    pub(in crate::widget_host) fn apply_chat_model_picker_text(&mut self, c: char) -> bool {
        self.apply_chat_model_picker_text_shared(c)
    }

    pub(in crate::widget_host) fn apply_chat_model_picker_backspace(&mut self) -> bool {
        self.apply_chat_model_picker_backspace_shared()
    }

    pub fn apply_chat_model_picker_caret(&mut self, forward: bool) -> bool {
        self.apply_chat_model_picker_caret_shared(forward)
    }
}
