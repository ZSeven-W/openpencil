//! Web `WidgetHost::apply_escape` — the Escape-key overlay-dismiss
//! cascade (one layer per press). Shared rung sequences live in
//! `op_editor_ui::widgets::escape_flow` and
//! `op_editor_core::host_escape_transitions`.

use super::WidgetHost;
use op_editor_core::host_escape_transitions as escape;
use op_editor_ui::widgets::escape_flow;
use op_editor_ui::widgets::host_dispatch_bridge::ImagePanelHostExt;
use op_editor_ui::widgets::host_surface_bridge::EditorHostSurfaceExt;
use op_editor_ui::widgets::host_surface_bridge::ImageCropHostExt;

impl WidgetHost {
    /// Escape — handles one layer per press.
    pub fn apply_escape(&mut self) -> bool {
        if self.editor_state.editor_ui.escape_missing_fonts() {
            self.mark_dirty();
            return true;
        }
        if escape::escape_motion_timeline(&mut self.editor_state) {
            self.mark_dirty();
            return true;
        }
        if self.preview_slideshow_active() {
            self.do_exit_preview(self.last_viewport_w, self.last_viewport_h);
            return true;
        }
        if self.home_escape() {
            return true;
        }
        if escape_flow::escape_template_and_prompt_centers(&mut self.editor_state) {
            self.mark_dirty();
            return true;
        }
        if op_editor_core::comment_ui::comment_escape(&mut self.editor_state) {
            self.mark_dirty();
            return true;
        }
        if self.editor_state.editor_ui.image_panel.search_open
            || self.editor_state.editor_ui.image_panel.generate_open
        {
            self.clear_image_input_selection_drag();
            self.editor_state.editor_ui.image_panel.close_popovers();
            self.mark_dirty();
            return true;
        }
        if self
            .editor_state
            .editor_ui
            .agent_settings
            .focus
            .take()
            .is_some()
        {
            self.clear_settings_caret();
            self.mark_dirty();
            return true;
        }
        if self.escape_variables_preset_name() {
            return true;
        }
        if self.editor_state.editor_ui.escape_export_dialog()
            || self.editor_state.editor_ui.escape_import_modal()
            || escape_flow::escape_menus_and_inline_edits(&mut self.editor_state)
            || escape_flow::escape_property_inline_popovers(&mut self.editor_state)
            || escape_flow::escape_property_and_effect_focus(&mut self.editor_state)
            || escape_flow::escape_variables_search_or_row_menu(&mut self.editor_state)
        {
            self.mark_dirty();
            return true;
        }
        if let Some(consumed) = self.apply_git_escape() {
            return consumed;
        }
        // Intentional web divergence: commits variable header/row drafts on Escape.
        if self.editor_state.editor_ui.variables_header_rename_active() {
            self.commit_variables_panel_header_focus_if_any();
            return true;
        }
        if self.editor_state.editor_ui.variable_row_focus.is_some() {
            self.commit_variable_row_focus_if_any();
            return true;
        }
        if self.editor_state.editor_ui.font_picker.open {
            self.editor_state.editor_ui.close_font_picker();
            self.mark_dirty();
            return true;
        }
        if self.editor_state.editor_ui.escape_agent_settings_modal() {
            self.mark_dirty();
            return true;
        }
        if self.editor_state.editor_ui.import_menu_open {
            self.close_import_menu();
            self.mark_dirty();
            return true;
        }
        if escape_flow::escape_picker_overlays(&mut self.editor_state)
            || self.editor_state.editor_ui.escape_component_browser()
            || escape_flow::escape_inspector_popovers(&mut self.editor_state)
        {
            self.mark_dirty();
            return true;
        }
        if self.exit_image_crop_edit() {
            return true;
        }
        if self.editor_state.editor_ui.escape_chat_model_picker()
            || escape::escape_chat_focus(&mut self.editor_state, self.now_ms)
            || escape::escape_selection(&mut self.editor_state)
        {
            self.mark_dirty();
            return true;
        }
        false
    }
}
