//! Web [`WidgetHost`] implementations of the shared `op-editor-ui`
//! host-bridge traits (`host_surface_bridge`, `host_dispatch_bridge`,
//! `host_panel_bridge`).

#[path = "host_bridge_impl_w9.rs"]
mod w9;

use op_editor_core::figma_import_state::ImportSource;
use op_editor_core::host_drag_state::{AnchorDragTarget, PathAnchorDragState};
use op_editor_core::ui_draft::LayerContextTarget;
use op_editor_core::{EditorState, EmbedHost};
use op_editor_ui::accessibility_regions::{RegionPlacement, AI_CHAT_WIDGET_ID};
use op_editor_ui::layout_scene::LayoutScene;
use op_editor_ui::widgets::host_dispatch_bridge::PenHostExt;
use op_editor_ui::widgets::host_dispatch_bridge::{
    ImagePanelHostExt, ImagePanelHostSurface, PenHostSurface, VariablesHostSurface,
};
use op_editor_ui::widgets::host_panel_bridge::{
    A11yHostSurface, OverlayTiersHostSurface, PropertyDispatchHostSurface,
};
use op_editor_ui::widgets::host_surface_bridge::EditorHostSurfaceExt;
use op_editor_ui::widgets::host_surface_bridge::{
    EditorHostSurface, ImageCropHostSurface, SlideshowHostSurface,
};
use op_editor_ui::widgets::image_crop_flow::ImageCropDragState;
use op_editor_ui::widgets::image_popover_input_flow::ImageInputSelectionDrag;
use op_editor_ui::widgets::layer_context_menu::LayerContextAction;
use op_editor_ui::widgets::property_panel_action::CodegenAction;
use op_editor_ui::widgets::property_panel_image_assets::ImagePopoverInputGeometry;
use op_editor_ui::widgets::variables_panel::VariablesResizeEdge;
use op_editor_ui::widgets::{press_flow, LayerPanel, PropertyPanelAction};
use op_editor_ui::{Point2D, Rect, RenderBackend, Theme};

use super::{WidgetHost, TOOLBAR_INSET_X, TOOLBAR_INSET_Y};

const WEB_SLIDESHOW_DRAG_PX: f32 = 2.0;

impl EditorHostSurface for WidgetHost {
    fn host_state_and_scene_mut(&mut self) -> (&mut EditorState, &LayoutScene) {
        (&mut self.editor_state, &self.layout_scene)
    }
    fn host_invalidate_scene_cache(&mut self) {
        self.scene_cache.invalidate();
    }
    fn host_refresh_layout_scene(&mut self) {
        self.refresh_layout_scene();
    }
    fn host_mark_dirty(&mut self) {
        self.mark_dirty();
    }
    fn host_now_ms(&self) -> u64 {
        self.now_ms
    }
    fn host_theme(&self) -> &Theme {
        &self.theme
    }
    fn host_layout_scene(&self) -> &LayoutScene {
        &self.layout_scene
    }
    fn host_editor_state_mut(&mut self) -> &mut EditorState {
        &mut self.editor_state
    }
    fn host_editor_state(&self) -> &EditorState {
        &self.editor_state
    }
}

impl A11yHostSurface for WidgetHost {
    fn a11y_allow_target(&self, target: u64) -> bool {
        !(target == AI_CHAT_WIDGET_ID && self.editor_state.editor_ui.embed == EmbedHost::VsCode)
    }
    fn a11y_record_viewport(&mut self, viewport_w: f32, viewport_h: f32) {
        self.last_viewport_w = viewport_w;
        self.last_viewport_h = viewport_h;
    }
    fn a11y_layer_panel(&self) -> LayerPanel {
        self.layer_panel()
    }
    fn a11y_region_placement(&self, vw: f32, vh: f32) -> RegionPlacement {
        let (left, _, cw, ch) = self.canvas_region(vw, vh);
        RegionPlacement {
            viewport_width: vw,
            viewport_height: vh,
            canvas_left: left,
            canvas_width: cw,
            canvas_height: ch,
            ai_chat_rect: self.ai_chat_rect(vw, vh),
            status_bar_rect: self.status_bar_rect(vw, vh),
            toolbar_inset_x: TOOLBAR_INSET_X,
            toolbar_inset_y: TOOLBAR_INSET_Y,
        }
    }
}

impl ImageCropHostSurface for WidgetHost {
    fn crop_clear_node_drag(&mut self) {
        self.node_drag = None;
    }
    fn crop_drag_set(&mut self, drag: Option<ImageCropDragState>) {
        self.image_crop_drag = drag;
    }
    fn crop_drag_take(&mut self) -> Option<ImageCropDragState> {
        self.image_crop_drag.take()
    }
    fn crop_drag_has_active(&self) -> bool {
        self.image_crop_drag.is_some()
    }
}

impl PenHostSurface for WidgetHost {
    fn pen_anchor_drag_set(&mut self, drag: Option<PathAnchorDragState>) {
        self.path_anchor_drag = drag;
    }
    fn pen_anchor_drag_take(&mut self) -> Option<PathAnchorDragState> {
        self.path_anchor_drag.take()
    }
    fn pen_anchor_drag_active(&self) -> bool {
        self.path_anchor_drag.is_some()
    }
    fn pen_anchor_hit(
        &mut self,
        x: f32,
        y: f32,
        vw: f32,
        vh: f32,
    ) -> Option<(String, usize, AnchorDragTarget)> {
        self.path_anchor_hit(x, y, vw, vh)
    }
    fn pen_shift_held(&self) -> bool {
        self.shift_held
    }
}

impl SlideshowHostSurface for WidgetHost {
    fn slideshow_paint_preview_scene(&self, backend: &mut dyn RenderBackend, canvas_rect: Rect) {
        let Some(session) = self.preview.as_ref() else {
            return;
        };
        let vp = &self.editor_state.viewport;
        session.paint_scene(
            backend,
            canvas_rect,
            (vp.pan_x, vp.pan_y),
            vp.zoom,
            self.now_ms,
        );
    }
    fn slideshow_exit_preview(&mut self) {
        self.finish_exit_teardown();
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
    fn slideshow_split_state_cursor_mut(&mut self) -> (&mut EditorState, &mut Option<(f32, f32)>) {
        (&mut self.editor_state, &mut self.slideshow_cursor)
    }
    fn slideshow_press_screen_mut(&mut self) -> &mut Option<(f32, f32)> {
        &mut self.slideshow_press_screen
    }
    fn slideshow_press_screen(&self) -> Option<(f32, f32)> {
        self.slideshow_press_screen
    }
    fn slideshow_cursor_mut(&mut self) -> &mut Option<(f32, f32)> {
        &mut self.slideshow_cursor
    }
    fn slideshow_cursor(&self) -> Option<(f32, f32)> {
        self.slideshow_cursor
    }
    fn slideshow_drag_threshold_px(&self) -> f32 {
        WEB_SLIDESHOW_DRAG_PX
    }
    fn slideshow_canvas_rect(&self, vw: f32, vh: f32) -> Rect {
        self.preview_canvas_rect(vw, vh)
    }
    fn slideshow_board_scene_rect(&self) -> Option<Rect> {
        let id = self.editor_state.preview_slideshow()?.current_board()?;
        self.preview.as_ref()?.root_scene_rect(id)
    }
    fn slideshow_has_preview(&self) -> bool {
        self.preview.is_some()
    }
}

impl VariablesHostSurface for WidgetHost {
    fn vars_commit_row_focus(&mut self) {
        self.commit_variable_row_focus_if_any();
    }
    fn vars_commit_header_focus(&mut self) {
        self.commit_variables_panel_header_focus_if_any();
    }
    fn vars_commit_property_focus(&mut self) {
        self.commit_property_focus_if_any();
    }
    fn vars_blur_text_inputs(&mut self) {
        self.blur_text_inputs_on_blank_press();
    }
    fn vars_set_resize(&mut self, edge: VariablesResizeEdge) {
        self.variables_resize = Some(edge);
    }
    fn vars_panel_rect(&self, vw: f32, vh: f32) -> Option<Rect> {
        self.variables_panel_rect(vw, vh)
    }
}

impl ImagePanelHostSurface for WidgetHost {
    fn img_apply_property_action(&mut self, action: PropertyPanelAction) {
        self.apply_property_action(action);
    }
    fn img_commit_tile_scale_focus(&mut self) {
        self.commit_image_tile_scale_focus_if_any();
    }
    fn img_blur_text_inputs(&mut self) {
        self.blur_text_inputs_on_blank_press();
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
    fn img_input_drag_set(&mut self, drag: Option<ImageInputSelectionDrag>) {
        self.image_input_selection_drag = drag;
    }
    fn img_input_drag(&self) -> Option<ImageInputSelectionDrag> {
        self.image_input_selection_drag
    }
    fn img_input_geometry(&self) -> Option<&ImagePopoverInputGeometry> {
        self.image_input_geometry.as_ref()
    }
    fn img_property_rect(&self, vw: f32, vh: f32) -> Rect {
        press_flow::property_panel_rect(&self.editor_state, vw, vh)
    }
    fn img_last_viewport(&self) -> (f32, f32) {
        (self.last_viewport_w, self.last_viewport_h)
    }
    fn img_shift_held(&self) -> bool {
        self.shift_held
    }
}

impl PropertyDispatchHostSurface for WidgetHost {
    fn prop_apply_codegen_action(&mut self, action: CodegenAction) {
        self.apply_codegen_action(action);
    }
    fn prop_commit_property_focus(&mut self) {
        self.commit_property_focus_if_any();
    }
    fn prop_match_selected_image_aspect_ratio(&mut self) {
        self.match_selected_image_aspect_ratio();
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
    fn prop_resolved_selected_sizing_axis(&mut self, width_axis: bool) -> Option<f64> {
        self.selected_resolved_size(width_axis)
    }
    fn prop_fit_active_page_after_switch(&mut self) {
        self.fit_active_page_after_switch(self.last_viewport_w, self.last_viewport_h);
    }
}

impl OverlayTiersHostSurface for WidgetHost {
    fn tier_collab_desktop_mode(&self) -> bool {
        false
    }
    fn tier_login_modal_allowed(&self) -> bool {
        self.editor_state.editor_ui.account_ui_available
    }
    fn tier_locale_picker_rect(&mut self, vw: f32) -> Rect {
        self.locale_picker_rect(vw)
    }
    fn tier_copy_collab_invite(&mut self, invite: String) {
        self.host_copy_text(&invite);
    }
    fn tier_open_html_import(&mut self) {
        self.apply_open_import(ImportSource::Html);
    }
    fn tier_open_figma_import(&mut self) {
        self.apply_open_import(ImportSource::Figma);
    }
    fn tier_import_menu_anchor(&mut self, vw: f32, vh: f32) -> (Rect, Rect) {
        self.import_menu_anchor(vw, vh)
    }
    fn tier_dispatch_account_menu(&mut self, x: f32, y: f32, vw: f32, vh: f32) {
        self.dispatch_account_menu_press(x, y, vw, vh);
    }
    fn tier_dispatch_login_modal(&mut self, x: f32, y: f32, vw: f32, vh: f32) {
        self.dispatch_login_modal_press(x, y, vw, vh);
    }
    fn tier_dispatch_figma_import(&mut self, x: f32, y: f32, vw: f32, vh: f32) {
        self.dispatch_figma_import_press(x, y, vw, vh);
    }
    fn tier_dispatch_slides_panel(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool {
        self.slides_panel_press(x, y, vw, vh)
    }
    fn tier_dispatch_export_quick_menu(&mut self, x: f32, y: f32, vw: f32) {
        self.dispatch_export_quick_menu_press(x, y, vw);
    }
    fn tier_dispatch_file_menu(&mut self, x: f32, y: f32, vw: f32) {
        self.dispatch_file_menu_press(x, y, vw);
    }
    fn tier_dispatch_shape_picker(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool {
        self.dispatch_shape_picker_press(x, y, vw, vh)
    }
    fn tier_dispatch_layer_context_action(
        &mut self,
        action: LayerContextAction,
        target: LayerContextTarget,
    ) {
        self.dispatch_layer_context_action(action, target);
    }
    fn tier_dispatch_path_anchor_menu(&mut self, x: f32, y: f32) -> bool {
        self.dispatch_path_anchor_menu_press(x, y)
    }
    fn tier_dispatch_color_picker(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool {
        self.dispatch_color_picker_press(x, y, vw, vh)
    }
    fn tier_dispatch_agent_settings(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool {
        self.dispatch_agent_settings_press(x, y, vw, vh)
    }
    fn tier_dispatch_component_browser(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool {
        if self.dispatch_component_browser_press(x, y, vw, vh) {
            self.tier_close_image_popovers();
            let _ = self.drain_component_browser_insert(vw, vh);
            return true;
        }
        false
    }
    fn tier_dispatch_prompt_center(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool {
        self.dispatch_prompt_center_press(x, y, vw, vh)
    }
    fn tier_dispatch_scene_template(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool {
        self.dispatch_scene_template_press(x, y, vw, vh)
    }
    fn tier_dispatch_icon_picker(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool {
        self.dispatch_icon_picker_press(x, y, vw, vh)
    }
    fn tier_dispatch_design_md(&mut self, x: f32, y: f32, vw: f32, vh: f32) -> bool {
        self.dispatch_design_md_press(x, y, vw, vh)
    }
    fn tier_dispatch_missing_fonts(&mut self, panel: Rect, vp: Rect, pt: Point2D) -> bool {
        self.dispatch_missing_fonts_press(panel, vp, pt)
    }
    fn tier_blur_text_inputs(&mut self) {
        self.blur_text_inputs_on_blank_press();
    }
    fn tier_close_image_popovers(&mut self) {
        let _ = self.close_image_popovers_for_higher_overlay();
    }
    fn tier_toast_rect(&self) -> Option<Rect> {
        self.toast_rect
    }
}
