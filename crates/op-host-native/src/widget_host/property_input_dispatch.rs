//! Native property/modal dispatchers — thin adapter over
//! `op_editor_ui::widgets::{chrome_menu_flow, property_panel_commit}`.

use super::super::WidgetHostNative;
use op_editor_core::PropertyFocus;
use op_editor_ui::widgets::chrome_menu_flow::{
    self, ExportQuickMenuOutcome, FigmaImportPressOutcome, FileMenuPressOutcome,
};
use op_editor_ui::widgets::host_overlay_geometry as overlay_geometry;
use op_editor_ui::widgets::host_surface_bridge::EditorHostSurfaceExt;
use op_editor_ui::widgets::property_panel_commit as commit;
use op_editor_ui::widgets::top_bar::TopBar;
use op_editor_ui::Point2D;

impl WidgetHostNative {
    /// Commit the floating image-fill editor's numeric draft before an action
    /// hides or replaces that editor.
    pub(in crate::widget_host) fn commit_image_tile_scale_focus_if_any(&mut self) -> bool {
        if self.editor_state.ui.property_focus != Some(PropertyFocus::ImageTileScale) {
            return false;
        }
        self.commit_property_focus_if_any();
        true
    }

    /// Figma-import-modal press dispatcher.
    pub(in crate::widget_host) fn dispatch_figma_import_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) {
        match chrome_menu_flow::press_figma_import_modal(
            &mut self.editor_state,
            Point2D::new(x, y),
            viewport_w,
            viewport_h,
        ) {
            FigmaImportPressOutcome::Closed => {}
            FigmaImportPressOutcome::ClosedOutside | FigmaImportPressOutcome::BlurInside => {
                let _ = self.blur_text_inputs_on_blank_press();
            }
            FigmaImportPressOutcome::QueueAction(action) => {
                if !self.collab_allows_document_mutation_from(
                    op_editor_core::CollabDocumentMutation::Unsupported(
                        op_editor_core::CollabUnsupportedFeature::ExternalAssets,
                    ),
                    op_editor_core::CollabEditSource::Import,
                ) {
                    return;
                }
                chrome_menu_flow::apply_figma_import_action(&mut self.editor_state, action);
            }
        }
        self.mark_dirty();
    }

    /// File-menu press dispatcher.
    pub(in crate::widget_host) fn dispatch_file_menu_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
    ) {
        self.refresh_layout_scene();
        let anchor = TopBar::file_menu_rect(
            overlay_geometry::top_bar_rect(viewport_width),
            self.editor_state.editor_ui.window_fullscreen,
        );
        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        match chrome_menu_flow::press_file_menu(
            &mut self.editor_state,
            anchor,
            Point2D::new(x, y),
            now_secs,
        ) {
            FileMenuPressOutcome::Swallow => {}
            FileMenuPressOutcome::ClosedOutside => {
                let _ = self.blur_text_inputs_on_blank_press();
                self.mark_dirty();
            }
            FileMenuPressOutcome::Selected(choice) => {
                let gate_action = chrome_menu_flow::file_menu_collab_gate(choice);
                if !self.collab_allows_user_action(gate_action) {
                    self.editor_state.editor_ui.file_menu_open = false;
                    self.editor_state.editor_ui.file_menu.hover = None;
                    return;
                }
                chrome_menu_flow::apply_file_menu_choice(
                    &mut self.editor_state,
                    choice,
                    self.now_ms,
                    true,
                );
                self.mark_dirty();
            }
        }
    }

    /// Export quick-menu press dispatcher.
    pub(in crate::widget_host) fn dispatch_export_quick_menu_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
    ) {
        self.refresh_layout_scene();
        let panel_rect = self.export_quick_menu_rect(viewport_width);
        match chrome_menu_flow::press_export_quick_menu(
            &mut self.editor_state,
            panel_rect,
            Point2D::new(x, y),
        ) {
            ExportQuickMenuOutcome::Swallow => {}
            ExportQuickMenuOutcome::Applied => self.mark_dirty(),
            ExportQuickMenuOutcome::ClosedOutside => {
                let _ = self.blur_text_inputs_on_blank_press();
                self.mark_dirty();
            }
        }
    }

    /// Commit a pending effect-parameter edit.
    pub(in crate::widget_host) fn commit_effect_param_focus_if_any(&mut self) {
        if self.editor_state.editor_ui.effect_param_focus.is_some()
            && !self.collab_allows_document_mutation(
                op_editor_core::CollabDocumentMutation::Unsupported(
                    op_editor_core::CollabUnsupportedFeature::Effects,
                ),
            )
        {
            if commit::discard_effect_param_focus(&mut self.editor_state) {
                self.mark_dirty();
            }
            return;
        }
        if commit::commit_effect_param_focus(&mut self.editor_state) {
            self.mark_dirty();
        }
    }

    pub(in crate::widget_host) fn commit_property_focus_if_any(&mut self) {
        self.commit_variables_panel_header_focus_if_any();
        self.commit_variable_row_focus_if_any();
        self.commit_effect_param_focus_if_any();
        if let Some(focus) = self.editor_state.ui.property_focus {
            if !self.collab_allows_document_mutation(focus.collab_document_mutation()) {
                if commit::discard_property_focus(&mut self.editor_state) {
                    self.mark_dirty();
                }
                return;
            }
        }
        if commit::commit_property_focus(&mut self.editor_state) {
            self.mark_dirty();
        }
    }
}
