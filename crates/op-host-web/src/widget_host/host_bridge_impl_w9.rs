//! Wave 9 web [`WidgetHost`] implementations of the shared `op-editor-ui`
//! scroll, slides-panel, and overlay-picker bridge traits.

use op_editor_core::{CollabDocumentMutation, CollabEditSource, LeftPanelTab};
use op_editor_ui::widgets::host_scroll_slides_bridge::{
    OverlayPickerHostSurface, ScrollHostSurface, SlidesPanelHostSurface,
};
use op_editor_ui::widgets::slides_panel_flow::{self, SlidesFrame};
use op_editor_ui::widgets::{LayerPanel, SlidesPanelTabs};
use op_editor_ui::{Point2D, Rect};

use super::super::{PanelDragState, WidgetHost};

impl ScrollHostSurface for WidgetHost {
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
        true
    }
    fn scroll_layers_content_rect(&self, _vw: f32, vh: f32) -> Rect {
        self.layer_panel_rect(vh)
    }
    fn scroll_layer_panel(&self) -> LayerPanel {
        self.layer_panel()
    }
    fn scroll_last_viewport_w(&self) -> f32 {
        self.last_viewport_w
    }
}

impl SlidesPanelHostSurface for WidgetHost {
    fn slides_resolve_frame(&mut self, vw: f32, vh: f32) -> Option<SlidesFrame> {
        self.slides_panel_frame(vw, vh)
    }
    fn slides_resolve_tab_row(&self, _vw: f32, vh: f32) -> Option<SlidesPanelTabs> {
        self.slides_tab_row(vh)
    }
    fn slides_frame_board(&mut self, board_id: &str, vw: f32, vh: f32) {
        self.frame_slide_board(board_id, vw, vh);
    }
    fn slides_apply_reorder(&mut self, board_id: &str, to: usize) {
        op_editor_ui::widgets::deck_boards::apply_reorder(&mut self.editor_state, board_id, to);
    }
    fn slides_select_tab(&mut self, tab: LeftPanelTab) {
        if slides_panel_flow::select_tab(&mut self.editor_state, tab) {
            self.force_rotate_layer_panel_owner();
        }
    }
    fn slides_enter_present(&mut self, vw: f32, vh: f32) {
        #[cfg(feature = "web")]
        {
            let _ = self.enter_preview_from_browser(vw, vh);
        }
        #[cfg(not(feature = "web"))]
        {
            let _ = (vw, vh);
            self.editor_state.editor_ui.preview.mode = false;
            self.editor_state.editor_ui.preview.warnings =
                vec!["preview: not available in this build".to_string()];
        }
    }
}

impl OverlayPickerHostSurface for WidgetHost {
    fn picker_variables_search_active(&self) -> bool {
        self.variables_search_active()
    }
    fn picker_commit_property_focus(&mut self) {
        self.commit_property_focus_if_any();
    }
    fn picker_commit_settings_focus(&mut self) {
        self.commit_settings_focus();
    }
    fn picker_blur_text_inputs(&mut self) {
        let _ = self.blur_text_inputs_on_blank_press();
    }
    fn picker_collab_allows_mutation(&mut self, _mutation: CollabDocumentMutation) -> bool {
        true
    }
    fn picker_collab_allows_mutation_from(
        &mut self,
        _mutation: CollabDocumentMutation,
        _source: CollabEditSource,
    ) -> bool {
        true
    }
    fn picker_collab_allows_color_picker(&mut self) -> bool {
        true
    }
    fn picker_start_design_md_drag(&mut self, grab_dx: f32, grab_dy: f32) {
        self.design_md_drag = Some(PanelDragState { grab_dx, grab_dy });
    }
    fn picker_start_component_browser_drag(&mut self, grab_dx: f32, grab_dy: f32) {
        self.component_browser_drag = Some(PanelDragState { grab_dx, grab_dy });
    }
    fn picker_start_icon_picker_drag(&mut self, grab_dx: f32, grab_dy: f32) {
        self.icon_picker_drag = Some(PanelDragState { grab_dx, grab_dy });
    }
    fn picker_supports_color_text_focus(&self) -> bool {
        false
    }
    fn picker_supports_instance_write_scope(&self) -> bool {
        false
    }
    fn picker_import_menu_anchor(&self, vw: f32, vh: f32) -> (Rect, Rect) {
        self.import_menu_anchor(vw, vh)
    }
    fn picker_login_modal_allowed(&self) -> bool {
        self.editor_state.editor_ui.account_ui_available
    }
}

impl op_editor_ui::widgets::host_scene_home_flow::HostInteractionSurface for WidgetHost {
    fn ix_alloc_fields_mut(
        &mut self,
    ) -> (
        &mut op_editor_core::EditorState,
        Option<&mut op_editor_core::DocumentIdAllocator>,
        &mut u64,
        &mut Vec<op_editor_core::NodeId>,
    ) {
        let alloc = self.collab_id_allocator.as_mut();
        (
            &mut self.editor_state,
            alloc,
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
        let Self {
            shift_held,
            alt_held,
            last_viewport_w,
            last_viewport_h,
            ..
        } = *self;
        (shift_held, alt_held, last_viewport_w, last_viewport_h)
    }

    fn ix_on_action(
        &mut self,
        action: op_editor_ui::widgets::host_scene_home_flow::HostInteractionAction,
    ) {
        use op_editor_ui::widgets::host_scene_home_flow::HostInteractionAction as A;
        match action {
            A::ApplyWorkspaceFit(vw, vh) => self.apply_workspace_fit(vw, vh),
            A::QueueDraftRefine => {
                self.queue_draft_refine();
            }
            A::CommitEffectParam => self.commit_effect_param_focus_if_any(),
            A::CommitVariableRow => self.commit_variable_row_focus_if_any(),
            A::CommitVariablesHeader => self.commit_variables_panel_header_focus_if_any(),
            A::FocusImageGenProfile(idx, field) => self.focus_image_gen_profile(idx, field),
            A::ApplyPropertyAction(act) => self.apply_property_action(act),
            A::ClearChatPickerHover => {
                let _ = self.clear_hover_below_chat_model_picker();
            }
            A::RotateChatOwner => self.force_rotate_chat_owner(),
            A::RefreshMissingFontsAfterDocChange => {
                self.refresh_missing_fonts_after_document_change();
            }
            A::ShowCollabIdError(err) => self.show_collab_id_error(err),
            A::CommitNodeDragDrop(moved, total_dx, total_dy) => {
                let drag = super::super::node_drag::NodeDragState {
                    last_screen_x: 0.0,
                    last_screen_y: 0.0,
                    press_screen_x: 0.0,
                    press_screen_y: 0.0,
                    moved,
                    total_dx,
                    total_dy,
                    overlay_bounds: None,
                };
                let _ = self.commit_node_drag(&drag);
            }
            A::StartNodeDrag(x, y) => self.start_node_drag(x, y),
            A::ScrollLayerSelection(_vw, vh) => {
                let _ = self.scroll_layer_panel_selection_into_view(vh);
            }
            A::ClearLastHoverProbe => {}
        }
    }
}
