//! Document / node ingestion entry points on the web `WidgetHost` —
//! the host-side consumers of the browser file-IO glue
//! (`crate::dom_io`). Ports of the native host's
//! `install_imported_state` (minus the background drop thread —
//! wasm32 has no threads) and `paste_figma_nodes`
//! (`op_host_native::widget_host`). Gated behind `codegen` with the
//! rest of the document-pipeline deps (`jian-ops-schema`).

use super::WidgetHost;
use op_editor_ui::widgets::host_surface_bridge::EditorHostSurfaceExt;

impl WidgetHost {
    /// Public viewport-fit wrapper — mirrors the native host's
    /// `fit_content_to_viewport` (`viewport_fit.rs`). The browser
    /// file-IO glue calls it after a document swap so the loaded
    /// content frames within the canvas.
    pub fn fit_content_to_viewport(&mut self, viewport_w: f32, viewport_h: f32) {
        self.zoom_to_fit(viewport_w, viewport_h);
    }

    /// Replace the editor state with an ingested document (Figma
    /// import) while preserving the live chrome state — port of the
    /// native `install_imported_state`. The whole live `editor_ui` is
    /// carried over (theme / locale / agent settings / open panels);
    /// the import-progress flag clears and the imported state's
    /// `file_name_display` + `preserve_authored_geometry` win.
    pub fn install_ingested_state(&mut self, mut state: op_editor_core::EditorState) {
        let mut preserved = self.editor_state.editor_ui.clone();
        let preserved_chat = self.editor_state.chat.clone();
        preserved.figma_import_in_progress = false;
        preserved.file_name_display = state.editor_ui.file_name_display.take();
        preserved.preserve_authored_geometry = state.editor_ui.preserve_authored_geometry;
        state.editor_ui = preserved;
        // Chat sessions and the discovered model catalogue are app chrome, not
        // document contents. Importing HTML/Figma must not silently replace
        // them with `EditorState::from_document` defaults.
        state.chat = preserved_chat;
        self.replace_editor_state(state);
        self.leave_studio_for_opened_document();
        self.arm_missing_fonts_detection();
    }

    /// An opened / imported document lands on the canvas: hide Studio Home
    /// and drop a generation workspace that belonged to the replaced
    /// document (native `install_open_document` resets it the same way).
    pub(crate) fn leave_studio_for_opened_document(&mut self) {
        self.editor_state.editor_ui.home.hide();
        self.editor_state
            .editor_ui
            .workspace
            .reset_for_new_document();
        self.workspace_idle_since_ms = None;
        self.mark_dirty();
    }

    /// Install a Figma/HTML import as a new unsaved document. Ordinary Open
    /// uses `install_ingested_state` directly and remains clean; imports need
    /// one explicit content revision so Save/close prompts cannot mistake the
    /// fresh `0:0` state for an already persisted file.
    pub fn install_unsaved_ingested_state(&mut self, state: op_editor_core::EditorState) {
        self.install_ingested_state(state);
        self.editor_state.mark_document_changed();
    }

    /// Insert nodes parsed from the Figma clipboard, centred on the
    /// viewport, with fresh ids, batched undo, and the pasted roots
    /// selected — mirrors TS `use-figma-paste.ts:67-100` and the
    /// native `paste_figma_nodes`.
    pub fn paste_figma_nodes(
        &mut self,
        nodes: Vec<jian_ops_schema::node::PenNode>,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        let collab_alloc = &mut self.collab_id_allocator;
        let next_id = &mut self.next_node_id;
        let pasted = op_editor_ui::widgets::file_ingest_flow::paste_figma_nodes_with(
            &mut self.editor_state,
            &nodes,
            viewport_w,
            viewport_h,
            |node, taken| {
                if let Some(allocator) = collab_alloc.as_mut() {
                    op_editor_core::walkers::deep_clone_with_allocator(node, allocator, taken)
                } else {
                    Ok(op_editor_core::walkers::deep_clone_with_new_ids(
                        node, next_id, taken,
                    ))
                }
            },
        );
        match pasted {
            Ok(true) => {
                self.mark_dirty();
                self.refresh_missing_fonts_after_document_change();
                true
            }
            Ok(false) => false,
            Err(error) => {
                self.show_collab_id_error(error);
                true
            }
        }
    }
}
