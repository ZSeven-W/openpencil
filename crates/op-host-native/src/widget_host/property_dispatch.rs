//! PropertyPanel action + commit dispatch, split out of `input.rs`
//! to stay under the 800-line cap.
//!
//! The action match itself is shared with the web host in
//! `op_editor_ui::widgets::property_panel_dispatch`; this file keeps
//! the native platform glue — layout-scene sizing resolution, viewport
//! refit, image-crop entry, system-font enumeration, and the desktop
//! codegen clipboard / export intents.

#[path = "property_compositing_dispatch.rs"]
mod property_compositing_dispatch;
#[path = "property_input_dispatch.rs"]
mod property_input_dispatch;

use super::WidgetHostNative;
use op_editor_ui::widgets::host_panel_bridge::PropertyDispatchHostExt;
use op_editor_ui::widgets::property_panel_dispatch as dispatch;
use op_editor_ui::widgets::PropertyPanelAction;

impl WidgetHostNative {
    pub(in crate::widget_host) fn apply_property_action(&mut self, action: PropertyPanelAction) {
        self.apply_property_action_shared(action);
    }

    pub(in crate::widget_host) fn apply_codegen_action(
        &mut self,
        action: op_editor_ui::widgets::property_panel_action::CodegenAction,
    ) {
        use dispatch::CodegenFollowUp;
        match dispatch::apply_codegen_action(&mut self.editor_state, &action, self.now_ms) {
            CodegenFollowUp::None => {}
            CodegenFollowUp::FrameworkChanged => {
                self.code_selection_drag = None;
            }
            CodegenFollowUp::Copy(code) => {
                // Push the generated code onto the system clipboard via
                // the same queue the MCP-config copy uses; the desktop
                // runner drains `chat.pending_copy_text` into the OS
                // clipboard.
                self.editor_state.chat.queue_copy_text(code);
            }
            CodegenFollowUp::Download => {
                self.editor_state.codegen.pending_download = true;
            }
            CodegenFollowUp::ExportBundle => {
                self.editor_state.codegen.pending_export_bundle = true;
            }
        }
    }
}
