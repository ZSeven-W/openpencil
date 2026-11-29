//! Web PropertyPanel action dispatch, mirroring the native host.
//!
//! The action match itself is shared with the native host in
//! `op_editor_ui::widgets::property_panel_dispatch`; this file keeps
//! the web platform glue — layout-scene sizing resolution, viewport
//! refit, image-crop entry, and the browser codegen clipboard /
//! download / bundle IO.

#[path = "property_compositing_dispatch.rs"]
mod property_compositing_dispatch;
#[path = "property_input_dispatch.rs"]
mod property_input_dispatch;
// Draft seeding is shared with the native host; re-exported here so the
// web press / focus call sites keep their historical path.
pub(in crate::widget_host) use op_editor_ui::widgets::property_panel_commit::property_focus_initial;

use super::WidgetHost;
use op_editor_ui::widgets::host_panel_bridge::PropertyDispatchHostExt;
use op_editor_ui::widgets::property_panel_dispatch as dispatch;
use op_editor_ui::widgets::PropertyPanelAction;

impl WidgetHost {
    #[cfg(feature = "web")]
    pub(crate) fn replace_document_from_sync(
        &mut self,
        doc: op_editor_core::PenDocument,
        undoable: bool,
    ) {
        if undoable {
            self.editor_state.replace_document_with_undo(doc);
        } else {
            self.editor_state.replace_document(doc);
        }
        self.force_rotate_layer_panel_owner();
        self.mark_dirty();
    }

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
            CodegenFollowUp::Copy(_code) => {
                #[cfg(feature = "web")]
                self.host_copy_text(&_code);
            }
            CodegenFollowUp::Download => {
                #[cfg(feature = "web")]
                crate::codegen_web::download_generated(&self.editor_state, self.document_epoch());
            }
            CodegenFollowUp::ExportBundle => {
                // Live structure bundle (TS code-panel.tsx
                // `handleDownloadStructureBundle` → `buildAIStructureBundle`):
                // built FRESH from the selection (or active page) at click
                // time — no completed generation required. Nothing to bundle
                // returns silently, like the TS handler.
                #[cfg(feature = "web")]
                {
                    if let Some(bytes) =
                        crate::codegen_bundle::build_live_bundle_zip(&self.editor_state)
                    {
                        let _ = crate::web_clipboard::download_bytes(
                            "bundle.zip",
                            "application/zip",
                            &bytes,
                        );
                    }
                }
            }
        }
    }
}

/// Public alias for the shared colour-target mapping — used by the
/// press dispatch in `press.rs` so it can anchor the colour picker at
/// the clicked y instead of always passing `0.0`.
pub(in crate::widget_host) fn color_target_public(
    t: op_editor_core::ColorTarget,
) -> op_editor_core::ui_draft::ColorTarget {
    dispatch::color_target(t)
}
