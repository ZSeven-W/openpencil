//! Native [`WidgetHostNative`] implementations of the shared `op-editor-ui`
//! host-bridge traits (`host_surface_bridge`, `host_dispatch_bridge`,
//! `host_panel_bridge`).

#[path = "host_bridge_impl_w9.rs"]
mod w9;

use op_editor_core::host_drag_state::{AnchorDragTarget, PathAnchorDragState};
use op_editor_core::ui_draft::LayerContextTarget;
use op_editor_core::EditorState;
use op_editor_ui::accessibility_regions::RegionPlacement;
use op_editor_ui::layout_scene::LayoutScene;
use op_editor_ui::widgets::host_dispatch_bridge::PenHostExt;
use op_editor_ui::widgets::host_dispatch_bridge::{
    ImagePanelHostExt, ImagePanelHostSurface, PenHostSurface, VariablesHostSurface,
};
use op_editor_ui::widgets::host_panel_bridge::{
    A11yHostSurface, OverlayTiersHostSurface, PropertyDispatchHostSurface,
};
use op_editor_ui::widgets::host_surface_bridge::{
    EditorHostSurface, ImageCropHostSurface, SlideshowHostSurface,
};
use op_editor_ui::widgets::image_crop_flow::ImageCropDragState;
use op_editor_ui::widgets::image_popover_input_flow::ImageInputSelectionDrag;
use op_editor_ui::widgets::layer_context_menu::LayerContextAction;
use op_editor_ui::widgets::property_panel_action::CodegenAction;
use op_editor_ui::widgets::property_panel_dispatch as prop_dispatch;
use op_editor_ui::widgets::property_panel_image_assets::ImagePopoverInputGeometry;
use op_editor_ui::widgets::variables_panel::VariablesResizeEdge;
use op_editor_ui::widgets::{LayerPanel, PropertyPanelAction};
use op_editor_ui::{Point2D, Rect, RenderBackend, Theme};

use super::helpers::{TOOLBAR_INSET_X, TOOLBAR_INSET_Y};
use super::input::NODE_DRAG_THRESHOLD_PX;
use super::WidgetHostNative;

impl EditorHostSurface for WidgetHostNative {
    fn host_editor_state(&self) -> &EditorState {
        &self.editor_state
    }
    fn host_editor_state_mut(&mut self) -> &mut EditorState {
        &mut self.editor_state
    }
    fn host_layout_scene(&self) -> &LayoutScene {
        &self.layout_scene
    }
    fn host_theme(&self) -> &Theme {
        &self.theme
    }
    fn host_now_ms(&self) -> u64 {
        self.now_ms
    }
    fn host_mark_dirty(&mut self) {
        self.mark_dirty();
    }
    fn host_refresh_layout_scene(&mut self) {
        self.refresh_layout_scene();
    }
    fn host_invalidate_scene_cache(&mut self) {
        self.scene_cache.invalidate();
    }
    fn host_state_and_scene_mut(&mut self) -> (&mut EditorState, &LayoutScene) {
        (&mut self.editor_state, &self.layout_scene)
    }
}

impl SlideshowHostSurface for WidgetHostNative {
    fn slideshow_has_preview(&self) -> bool {
        self.preview.is_some()
    }
    fn slideshow_board_scene_rect(&self) -> Option<Rect> {
        let board = self.editor_state.preview_slideshow()?.current_board()?;
        self.preview.as_ref()?.root_scene_rect(board)
    }
    fn slideshow_canvas_rect(&self, viewport_w: f32, viewport_h: f32) -> Rect {
        self.preview_canvas_rect(viewport_w, viewport_h)
    }
    fn slideshow_drag_threshold_px(&self) -> f32 {
        NODE_DRAG_THRESHOLD_PX
    }
    fn slideshow_cursor(&self) -> Option<(f32, f32)> {
        self.slideshow_cursor
    }
    fn slideshow_cursor_mut(&mut self) -> &mut Option<(f32, f32)> {
        &mut self.slideshow_cursor
    }
    fn slideshow_press_screen(&self) -> Option<(f32, f32)> {
        self.slideshow_press_screen
    }
    fn slideshow_press_screen_mut(&mut self) -> &mut Option<(f32, f32)> {
        &mut self.slideshow_press_screen
    }
    fn slideshow_split_state_cursor_mut(&mut self) -> (&mut EditorState, &mut Option<(f32, f32)>) {
        (&mut self.editor_state, &mut self.slideshow_cursor)
    }
    fn slideshow_show_current(&mut self) {
        if let Some(board) = self
            .editor_state
            .preview_slideshow()
            .and_then(|show| show.current_board())
        {
            if let Some(session) = self.preview.as_mut() {
                session.show_slide(board, self.now_ms);
            }
        }
    }
    fn slideshow_prepare_begin(&mut self) {
        self.clear_device_preview_state();
        self.preview_mode_transition = None;
    }
    fn slideshow_exit_preview(&mut self) {
        self.exit_preview();
    }
    fn slideshow_paint_preview_scene(&self, backend: &mut dyn RenderBackend, canvas_rect: Rect) {
        if let Some(session) = self.preview.as_ref() {
            let vp = &self.editor_state.viewport;
            session.paint_scene(
                backend,
                canvas_rect,
                (vp.pan_x, vp.pan_y),
                vp.zoom,
                self.now_ms,
            );
        }
    }
}

impl ImageCropHostSurface for WidgetHostNative {
    fn crop_drag_has_active(&self) -> bool {
        self.image_crop_drag.is_some()
    }
    fn crop_drag_take(&mut self) -> Option<ImageCropDragState> {
        self.image_crop_drag.take()
    }
    fn crop_drag_set(&mut self, drag: Option<ImageCropDragState>) {
        self.image_crop_drag = drag;
    }
    fn crop_clear_node_drag(&mut self) {
        self.node_drag = None;
    }
    fn crop_collab_allows_mutation(&mut self) -> bool {
        self.collab_allows_document_mutation(op_editor_core::CollabDocumentMutation::Unsupported(
            op_editor_core::CollabUnsupportedFeature::ExternalAssets,
        ))
    }
}

impl PenHostSurface for WidgetHostNative {
    fn pen_shift_held(&self) -> bool {
        self.shift_held
    }
    fn pen_anchor_hit(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<(String, usize, AnchorDragTarget)> {
        self.path_anchor_hit(x, y, viewport_w, viewport_h)
    }
    fn pen_anchor_drag_active(&self) -> bool {
        self.path_anchor_drag.is_some()
    }
    fn pen_anchor_drag_take(&mut self) -> Option<PathAnchorDragState> {
        self.path_anchor_drag.take()
    }
    fn pen_anchor_drag_set(&mut self, drag: Option<PathAnchorDragState>) {
        self.path_anchor_drag = drag;
    }
    fn pen_collab_allows_mutation(&mut self) -> bool {
        self.collab_allows_pen_path_mutation()
    }
}

impl VariablesHostSurface for WidgetHostNative {
    fn vars_panel_rect(&self, viewport_w: f32, viewport_h: f32) -> Option<Rect> {
        self.variables_panel_rect(viewport_w, viewport_h)
    }
    fn vars_set_resize(&mut self, edge: VariablesResizeEdge) {
        self.variables_resize = Some(edge);
    }
    fn vars_blur_text_inputs(&mut self) {
        self.blur_text_inputs_on_blank_press();
    }
    fn vars_commit_property_focus(&mut self) {
        self.commit_property_focus_if_any();
    }
    fn vars_commit_header_focus(&mut self) {
        self.commit_variables_panel_header_focus_if_any();
    }
    fn vars_commit_row_focus(&mut self) {
        self.commit_variable_row_focus_if_any();
    }
    fn vars_collab_allows_mutation(&mut self) -> bool {
        self.collab_allows_variables_mutation()
    }
}

impl ImagePanelHostSurface for WidgetHostNative {
    fn img_shift_held(&self) -> bool {
        self.shift_held
    }
    fn img_last_viewport(&self) -> (f32, f32) {
        (self.last_viewport_w, self.last_viewport_h)
    }
    fn img_property_rect(&self, viewport_w: f32, viewport_h: f32) -> Rect {
        self.property_rect(viewport_w, viewport_h)
    }
    fn img_input_geometry(&self) -> Option<&ImagePopoverInputGeometry> {
        self.image_input_geometry.as_ref()
    }
    fn img_input_drag(&self) -> Option<ImageInputSelectionDrag> {
        self.image_input_selection_drag
    }
    fn img_input_drag_set(&mut self, drag: Option<ImageInputSelectionDrag>) {
        self.image_input_selection_drag = drag;
    }
    fn img_split_state_drag_geom(
        &mut self,
    ) -> op_editor_ui::widgets::host_dispatch_bridge::ImageSplitState<'_> {
        (
            &mut self.editor_state,
            &mut self.image_input_selection_drag,
            self.image_input_geometry.as_ref(),
        )
    }
    fn img_blur_text_inputs(&mut self) {
        self.blur_text_inputs_on_blank_press();
    }
    fn img_commit_tile_scale_focus(&mut self) {
        self.commit_image_tile_scale_focus_if_any();
    }
    fn img_apply_property_action(&mut self, action: PropertyPanelAction) {
        self.apply_property_action(action);
    }
    fn img_collab_allows_external_assets(&mut self) -> bool {
        self.collab_allows_document_mutation(op_editor_core::CollabDocumentMutation::Unsupported(
            op_editor_core::CollabUnsupportedFeature::ExternalAssets,
        ))
    }
}

impl PropertyDispatchHostSurface for WidgetHostNative {
    fn prop_collab_allows_action(&mut self, action: &PropertyPanelAction) -> bool {
        self.collab_allows_user_action(prop_dispatch::collab_gate_action(action))
    }
    fn prop_fit_active_page_after_switch(&mut self) {
        self.fit_active_page_after_switch(self.last_viewport_w, self.last_viewport_h);
    }
    fn prop_resolved_selected_sizing_axis(&mut self, width_axis: bool) -> Option<f64> {
        self.resolved_selected_sizing_axis(width_axis)
    }
    fn prop_split_dispatch_mut(
        &mut self,
    ) -> op_editor_ui::widgets::host_panel_bridge::PropertyDispatchSplit<'_> {
        (
            &mut self.editor_state,
            &mut self.image_adjustment_drag,
            &mut self.effect_radius_drag,
        )
    }
    fn prop_ensure_system_fonts_loaded(&mut self) {
        self.ensure_system_fonts_loaded();
    }
    fn prop_reveal_keyboard_owner(&mut self) {
        self.reveal_property_keyboard_owner();
    }
    fn prop_match_selected_image_aspect_ratio(&mut self) {
        self.match_selected_image_aspect_ratio();
    }
    fn prop_commit_property_focus(&mut self) {
        self.commit_property_focus_if_any();
    }
    fn prop_apply_codegen_action(&mut self, action: CodegenAction) {
        self.apply_codegen_action(action);
    }
}

impl A11yHostSurface for WidgetHostNative {
    fn a11y_region_placement(&self, viewport_w: f32, viewport_h: f32) -> RegionPlacement {
        let (canvas_left, _, canvas_width, canvas_height) =
            self.canvas_region(viewport_w, viewport_h);
        RegionPlacement {
            viewport_width: viewport_w,
            viewport_height: viewport_h,
            canvas_left,
            canvas_width,
            canvas_height,
            ai_chat_rect: self.ai_chat_rect(viewport_w, viewport_h),
            status_bar_rect: self.status_bar_rect(viewport_w, viewport_h),
            toolbar_inset_x: TOOLBAR_INSET_X,
            toolbar_inset_y: TOOLBAR_INSET_Y,
        }
    }
    fn a11y_layer_panel(&self) -> LayerPanel {
        self.layer_panel()
    }
    fn a11y_mark_action_dirty(&mut self) {
        self.mark_editor_state_dirty();
    }
}

impl OverlayTiersHostSurface for WidgetHostNative {
    fn tier_toast_rect(&self) -> Option<Rect> {
        self.toast_rect
    }
    fn tier_close_image_popovers(&mut self) {
        let _ = self.close_image_popovers_for_higher_overlay();
    }
    fn tier_blur_text_inputs(&mut self) {
        self.blur_text_inputs_on_blank_press();
    }
    fn tier_dispatch_missing_fonts(&mut self, panel: Rect, vp: Rect, pt: Point2D) -> bool {
        self.dispatch_missing_fonts_press(panel, vp, pt)
    }
    fn tier_dispatch_design_md(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool {
        self.dispatch_design_md_press(x, y, vw, vh)
    }
    fn tier_dispatch_icon_picker(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool {
        self.dispatch_icon_picker_press(x, y, vw, vh)
    }
    fn tier_dispatch_scene_template(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool {
        self.dispatch_scene_template_press(x, y, vw, vh)
    }
    fn tier_dispatch_prompt_center(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool {
        self.dispatch_prompt_center_press(x, y, vw, vh)
    }
    fn tier_dispatch_component_browser(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool {
        self.dispatch_component_browser_press(x, y, vw, vh)
    }
    fn tier_dispatch_agent_settings(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool {
        self.dispatch_agent_settings_press(x, y, vw, vh)
    }
    fn tier_dispatch_color_picker(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool {
        self.dispatch_color_picker_press(x, y, vw, vh)
    }
    fn tier_dispatch_git_modal_popover(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool {
        let gp = &self.editor_state.editor_ui.git_panel;
        gp.open
            && (gp.branch_picker_open || gp.overflow_open)
            && self.dispatch_git_panel_press(x, y, vw, vh)
    }
    fn tier_dispatch_path_anchor_menu(&mut self, x: f32, y: f32) -> bool {
        self.dispatch_path_anchor_menu_press(x, y)
    }
    fn tier_dispatch_layer_context_action(
        &mut self,
        action: LayerContextAction,
        target: LayerContextTarget,
    ) {
        self.dispatch_layer_context_action(action, target);
    }
    fn tier_dispatch_shape_picker(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool {
        self.dispatch_shape_picker_press(x, y, vw, vh)
    }
    fn tier_dispatch_file_menu(&mut self, x: f32, y: f32, vw: f32) {
        self.dispatch_file_menu_press(x, y, vw);
    }
    fn tier_dispatch_export_quick_menu(&mut self, x: f32, y: f32, vw: f32) {
        self.dispatch_export_quick_menu_press(x, y, vw);
    }
    fn tier_dispatch_slides_panel(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool {
        self.slides_panel_press(x, y, vw, vh)
    }
    fn tier_dispatch_figma_import(&mut self, x: f32, y: f32, vw: f32, vh: f32) {
        self.dispatch_figma_import_press(x, y, vw, vh);
    }
    fn tier_dispatch_login_modal(&mut self, x: f32, y: f32, vw: f32, vh: f32) {
        self.dispatch_login_modal_press(x, y, vw, vh);
    }
    fn tier_dispatch_account_menu(&mut self, x: f32, y: f32, vw: f32, vh: f32) {
        self.dispatch_account_menu_press(x, y, vw, vh);
    }
    fn tier_import_menu_anchor(&mut self, vw: f32, vh: f32) -> (Rect, Rect) {
        self.refresh_layout_scene();
        self.import_menu_anchor(vw, vh)
    }
    fn tier_open_figma_import(&mut self) {
        let _ = self.apply_open_figma_import();
    }
    fn tier_open_html_import(&mut self) {
        let _ = self.apply_open_html_import();
    }
    fn tier_copy_collab_invite(&mut self, invite: String) {
        self.editor_state.chat.queue_copy_text(invite);
    }
    fn tier_locale_picker_rect(&mut self, vw: f32) -> Rect {
        self.refresh_layout_scene();
        self.locale_picker_rect(vw)
    }
    fn tier_login_modal_allowed(&self) -> bool {
        self.editor_state.editor_ui.account_ui_available
            || self.editor_state.editor_ui.touch_chrome()
    }
    fn tier_collab_desktop_mode(&self) -> bool {
        true
    }
}
