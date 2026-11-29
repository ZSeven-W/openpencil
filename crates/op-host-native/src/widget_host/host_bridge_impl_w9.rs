//! Wave 9 native [`WidgetHostNative`] implementations of the shared
//! `op-editor-ui` scroll, slides-panel, and overlay-picker bridge traits.

use op_editor_core::{CollabDocumentMutation, CollabEditSource, LeftPanelTab};
use op_editor_ui::widgets::host_scroll_slides_bridge::{
    OverlayPickerHostSurface, ScrollHostSurface, SlidesPanelHostSurface,
};
use op_editor_ui::widgets::slides_panel_flow::SlidesFrame;
use op_editor_ui::widgets::{LayerPanel, SlidesPanelTabs};
use op_editor_ui::{Point2D, Rect};

use super::super::{
    ComponentBrowserDragState, DesignMdDragState, IconPickerDragState, WidgetHostNative,
};

impl ScrollHostSurface for WidgetHostNative {
    fn scroll_variables_panel_rect(&self, vw: f32, vh: f32) -> Option<Rect> {
        self.variables_panel_rect(vw, vh)
    }
    fn scroll_locale_picker_rect(&mut self, vw: f32) -> Rect {
        self.locale_picker_rect(vw)
    }
    fn scroll_slides_panel(&mut self, point: Point2D, dy: f32, vw: f32, vh: f32) -> Option<bool> {
        self.slides_panel_scroll(point, dy, vw, vh)
    }
    fn scroll_layers_visible(&self) -> bool {
        self.layers_panel_visible()
    }
    fn scroll_layers_content_rect(&self, vw: f32, vh: f32) -> Rect {
        self.layers_content_rect(vw, vh)
    }
    fn scroll_layer_panel(&self) -> LayerPanel {
        self.layer_panel()
    }
    fn scroll_last_viewport_w(&self) -> f32 {
        self.last_viewport_w
    }
}

impl SlidesPanelHostSurface for WidgetHostNative {
    fn slides_resolve_frame(&mut self, vw: f32, vh: f32) -> Option<SlidesFrame> {
        self.slides_panel_frame(vw, vh)
    }
    fn slides_resolve_tab_row(&self, vw: f32, vh: f32) -> Option<SlidesPanelTabs> {
        self.slides_tab_row(vw, vh)
    }
    fn slides_frame_board(&mut self, board_id: &str, vw: f32, vh: f32) {
        self.frame_slide_board(board_id, vw, vh);
    }
    fn slides_apply_reorder(&mut self, board_id: &str, to: usize) {
        self.apply_slides_reorder(board_id, to);
    }
    fn slides_select_tab(&mut self, tab: LeftPanelTab) {
        self.select_left_panel_tab(tab);
    }
    fn slides_enter_present(&mut self, vw: f32, vh: f32) {
        let (_x, _y, cw, ch) = self.canvas_region(vw, vh);
        self.enter_preview((cw, ch));
    }
}

impl OverlayPickerHostSurface for WidgetHostNative {
    fn picker_variables_search_active(&self) -> bool {
        self.variables_search_active()
    }
    fn picker_commit_property_focus(&mut self) {
        self.commit_property_focus_if_any();
    }
    fn picker_commit_settings_focus(&mut self) {
        self.commit_settings_focus_if_any();
    }
    fn picker_blur_text_inputs(&mut self) {
        let _ = self.blur_text_inputs_on_blank_press();
    }
    fn picker_collab_allows_mutation(&mut self, mutation: CollabDocumentMutation) -> bool {
        self.collab_allows_document_mutation(mutation)
    }
    fn picker_collab_allows_mutation_from(
        &mut self,
        mutation: CollabDocumentMutation,
        source: CollabEditSource,
    ) -> bool {
        self.collab_allows_document_mutation_from(mutation, source)
    }
    fn picker_collab_allows_color_picker(&mut self) -> bool {
        self.collab_allows_color_picker_mutation()
    }
    fn picker_start_design_md_drag(&mut self, grab_dx: f32, grab_dy: f32) {
        self.design_md_drag = Some(DesignMdDragState { grab_dx, grab_dy });
    }
    fn picker_start_component_browser_drag(&mut self, grab_dx: f32, grab_dy: f32) {
        self.component_browser_drag = Some(ComponentBrowserDragState { grab_dx, grab_dy });
    }
    fn picker_start_icon_picker_drag(&mut self, grab_dx: f32, grab_dy: f32) {
        self.icon_picker_drag = Some(IconPickerDragState { grab_dx, grab_dy });
    }
    fn picker_supports_color_text_focus(&self) -> bool {
        true
    }
    fn picker_supports_instance_write_scope(&self) -> bool {
        true
    }
    fn picker_import_menu_anchor(&self, vw: f32, vh: f32) -> (Rect, Rect) {
        self.import_menu_anchor(vw, vh)
    }
    fn picker_login_modal_allowed(&self) -> bool {
        self.editor_state.editor_ui.account_ui_available
            || self.editor_state.editor_ui.touch_chrome()
    }
}

impl op_editor_ui::widgets::host_scene_home_flow::HostInteractionSurface for WidgetHostNative {
    fn ix_alloc_fields_mut(
        &mut self,
    ) -> (
        &mut op_editor_core::EditorState,
        Option<&mut op_editor_core::DocumentIdAllocator>,
        &mut u64,
        &mut Vec<op_editor_core::NodeId>,
    ) {
        (
            &mut self.editor_state,
            self.collab_id_allocator.as_mut(),
            &mut self.next_node_id,
            &mut self.option_drag_source_ids,
        )
    }

    fn ix_layout_transition_mut(
        &mut self,
    ) -> &mut Option<op_editor_ui::widgets::CanvasLayoutTransition> {
        &mut self.layout_transition
    }

    fn ix_code_selection_drag_mut(
        &mut self,
    ) -> &mut Option<op_editor_core::host_drag_state::CodeSelectionDragState> {
        &mut self.code_selection_drag
    }

    fn ix_flags(&self) -> (bool, bool, f32, f32) {
        (
            self.shift_held,
            self.alt_held,
            self.last_viewport_w,
            self.last_viewport_h,
        )
    }

    fn ix_on_action(
        &mut self,
        action: op_editor_ui::widgets::host_scene_home_flow::HostInteractionAction,
    ) {
        use op_editor_ui::widgets::host_scene_home_flow::HostInteractionAction as A;
        match action {
            A::ClearLastHoverProbe => self.last_hover_probe = None,
            A::ScrollLayerSelection(vw, vh) => {
                let _ = self.scroll_layer_panel_selection_into_view(vw, vh);
            }
            A::StartNodeDrag(x, y) => self.start_node_drag(x, y),
            A::CommitNodeDragDrop(moved, dx, dy) => {
                let stub = super::super::NodeDragState {
                    last_screen_x: 0.0,
                    last_screen_y: 0.0,
                    press_screen_x: 0.0,
                    press_screen_y: 0.0,
                    moved,
                    total_dx: dx,
                    total_dy: dy,
                    overlay_bounds: None,
                };
                let _ = self.commit_node_drag(&stub);
            }
            A::ShowCollabIdError(err) => self.show_collab_id_error(err),
            A::RefreshMissingFontsAfterDocChange => {
                self.refresh_missing_fonts_after_document_change();
            }
            A::RotateChatOwner => self.force_rotate_chat_owner(),
            A::ClearChatPickerHover => {
                let _ = self.clear_hover_below_chat_model_picker();
            }
            A::ApplyPropertyAction(act) => self.apply_property_action(act),
            A::FocusImageGenProfile(idx, field) => self.focus_image_gen_profile(idx, field),
            A::CommitVariablesHeader => self.commit_variables_panel_header_focus_if_any(),
            A::CommitVariableRow => self.commit_variable_row_focus_if_any(),
            A::CommitEffectParam => self.commit_effect_param_focus_if_any(),
            A::QueueDraftRefine => {
                self.queue_draft_refine();
            }
            A::ApplyWorkspaceFit(vw, vh) => self.apply_workspace_fit(vw, vh),
        }
    }
}
