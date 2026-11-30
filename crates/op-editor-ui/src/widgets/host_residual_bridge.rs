//! Wave 11 residual host-interaction bridge consolidating the remaining
//! small shared snippets across `op-host-native` and `op-host-web` into
//! 1-line blanket methods over the existing host-surface traits.

use op_editor_core::preview_slideshow::active_page_boards;
use op_editor_core::{AgentSettingsTab, HomeHit, HomeSendMode, NodeId, SiteImportResult};

use crate::widgets::ai_chat_model_picker::{
    footer_action_hit, model_picker_hit, search_clear_hit, SelectHit,
};
use crate::widgets::cursor_hover_flow as hover_flow;
use crate::widgets::floating_panel_hover_flow::{press_toolbar, ToolbarPressOutcome};
use crate::widgets::home_surface::HomeInputGeometry;
use crate::widgets::host_dispatch_bridge::{ImagePanelHostExt, ImagePanelHostSurface};
use crate::widgets::host_input_flow::{self, group_selected_with_history_shared};
use crate::widgets::host_keyboard_flow;
use crate::widgets::host_overlay_geometry as overlay_geometry;
use crate::widgets::host_panel_bridge::PropertyDispatchHostSurface;
use crate::widgets::host_picker_bridge::apply_variables_panel_resize_free;
use crate::widgets::host_scene_home_flow::{
    apply_toolbar_panel_toggle, HostInteractionAction, HostInteractionExt, HostInteractionSurface,
    NodeDragStepActivation,
};
use crate::widgets::host_surface_bridge::{EditorHostSurfaceExt, ImageCropHostExt};
use crate::widgets::keyboard_shortcut_flow as ks;
use crate::widgets::press_flow::{PropertyOverlayPress, TopBarPress};
use crate::widgets::property_panel_action::CodegenAction;
use crate::widgets::property_panel_dispatch::{self as prop_dispatch, CodegenFollowUp};
use crate::widgets::studio_home_flow as home_flow;
use crate::widgets::variables_panel::VariablesResizeEdge;
use crate::widgets::{PropertyPanel, ToolbarAction, TopBarHit};
use crate::{Point2D, Rect};

pub use crate::widgets::host_frame_bookkeeping::{
    device_frame_content_clip_params, zero_rect, DeviceFrameClipParams, HandleResizeParams,
    HostNodeDragState, NodeDragSlotStep, WorkspacePumpProbe,
};

/// Blanket shared methods eliminating the final small twin snippets across
/// `op-host-native` and `op-host-web`.
pub trait HostResidualExt:
    HostInteractionSurface + PropertyDispatchHostSurface + ImagePanelHostSurface
{
    fn frame_slide_board_shared(&mut self, board_id: &str, viewport_w: f32, viewport_h: f32) {
        self.host_refresh_layout_scene();
        let (state, scene) = self.host_state_and_scene_mut();
        overlay_geometry::zoom_to_fit_node(state, scene, board_id, viewport_w, viewport_h);
    }

    fn import_menu_anchor_shared(&self, viewport_w: f32, viewport_h: f32) -> (Rect, Rect) {
        overlay_geometry::import_menu_anchor(self.host_editor_state(), viewport_w, viewport_h)
    }

    fn close_import_menu_shared(&mut self) {
        overlay_geometry::close_import_menu(self.host_editor_state_mut());
    }

    fn locale_picker_rect_shared(&self, viewport_w: f32) -> Rect {
        overlay_geometry::locale_picker_rect(self.host_editor_state(), viewport_w)
    }

    fn over_dropdown_overlay_shared(
        &self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
        desktop_mode: bool,
    ) -> bool {
        overlay_geometry::over_dropdown_overlay(
            self.host_editor_state(),
            Point2D::new(x, y),
            viewport_w,
            viewport_h,
            desktop_mode,
        )
    }

    fn apply_duplicate_shared(&mut self) -> bool {
        let (state, collab_alloc, next_id, _) = self.ix_alloc_fields_mut();
        match ks::duplicate_selection_for_host(state, collab_alloc, next_id) {
            ks::AllocatorEditOutcome::Changed => {
                self.host_mark_dirty();
                true
            }
            ks::AllocatorEditOutcome::Unchanged => false,
            ks::AllocatorEditOutcome::CollabIdError(error) => {
                self.ix_on_action(HostInteractionAction::ShowCollabIdError(error));
                true
            }
        }
    }

    fn apply_paste_shared(&mut self) -> bool {
        let (state, collab_alloc, next_id, _) = self.ix_alloc_fields_mut();
        match ks::paste_clipboard_for_host(state, collab_alloc, next_id) {
            ks::AllocatorEditOutcome::Changed => {
                self.host_mark_dirty();
                true
            }
            ks::AllocatorEditOutcome::Unchanged => false,
            ks::AllocatorEditOutcome::CollabIdError(error) => {
                self.ix_on_action(HostInteractionAction::ShowCollabIdError(error));
                true
            }
        }
    }

    fn apply_group_shared(&mut self) -> bool {
        let (state, collab_alloc, next_id, _) = self.ix_alloc_fields_mut();
        match group_selected_with_history_shared(state, collab_alloc, next_id) {
            Ok(true) => {
                self.host_mark_dirty();
                true
            }
            Ok(false) => false,
            Err(error) => {
                self.ix_on_action(HostInteractionAction::ShowCollabIdError(error));
                true
            }
        }
    }

    fn apply_settings_or_home_paste_shared(&mut self, text: &str) -> Option<bool> {
        if self
            .host_editor_state()
            .editor_ui
            .agent_settings
            .focus
            .is_some()
        {
            return Some(self.apply_settings_text_payload(text));
        }
        if self
            .host_editor_state()
            .editor_ui
            .home_composer_owns_keyboard()
        {
            let now_ms = self.host_now_ms();
            let changed = self
                .host_editor_state_mut()
                .editor_ui
                .home
                .paste_text(text, now_ms);
            if changed {
                self.host_mark_dirty();
            }
            return Some(changed);
        }
        None
    }

    fn apply_delete_forward_overlays_shared(&mut self) -> bool {
        let now_ms = self.host_now_ms();
        if let Some(changed) =
            op_editor_core::comment_ui::comment_delete_forward(self.host_editor_state_mut(), now_ms)
        {
            if changed {
                self.host_mark_dirty();
            }
            return true;
        }
        if self.apply_image_panel_delete() {
            return true;
        }
        if let Some(dirty) = host_keyboard_flow::apply_common_delete_forward_overlays(
            self.host_editor_state_mut(),
            now_ms,
            |_| false,
        ) {
            if dirty {
                self.host_mark_dirty();
            }
            return true;
        }
        false
    }

    fn apply_collab_join_backspace_shared(&mut self) -> bool {
        if !self
            .host_editor_state()
            .editor_ui
            .collab_join_input_active()
        {
            return false;
        }
        let now_ms = self.host_now_ms();
        let changed = crate::widgets::collab_ui::join_address_backspace(
            &mut self.host_editor_state_mut().editor_ui,
            now_ms,
        )
        .unwrap_or(false);
        if changed {
            self.host_mark_dirty();
        }
        true
    }

    fn apply_collab_join_submit_shared(&mut self) -> bool {
        if !self
            .host_editor_state()
            .editor_ui
            .collab_join_input_active()
        {
            return false;
        }
        let queued = crate::widgets::collab_ui::join_address_submit(
            &mut self.host_editor_state_mut().editor_ui,
        )
        .unwrap_or(false);
        if queued {
            self.host_mark_dirty();
        }
        true
    }

    fn apply_comment_or_image_escape_shared(&mut self) -> bool {
        if op_editor_core::comment_ui::comment_escape(self.host_editor_state_mut()) {
            self.host_mark_dirty();
            return true;
        }
        let img = &self.host_editor_state().editor_ui.image_panel;
        if img.search_open || img.generate_open {
            self.clear_image_input_selection_drag();
            self.host_editor_state_mut()
                .editor_ui
                .image_panel
                .close_popovers();
            self.host_mark_dirty();
            return true;
        }
        false
    }

    fn apply_git_clone_escape_shared(&mut self) -> bool {
        let now_ms = self.host_now_ms();
        let defocused = {
            let Some(form) = self
                .host_editor_state_mut()
                .editor_ui
                .git_panel
                .clone_form
                .as_mut()
            else {
                return false;
            };
            let url_caret = form.url_input.caret();
            form.url_input.set_caret(url_caret, now_ms);
            let dest_caret = form.dest_input.caret();
            form.dest_input.set_caret(dest_caret, now_ms);
            form.focus.take().is_some()
        };
        if !defocused {
            self.host_editor_state_mut().editor_ui.git_panel.clone_form = None;
        }
        self.host_mark_dirty();
        true
    }

    fn apply_git_author_escape_shared(&mut self) -> bool {
        if !self.host_editor_state().editor_ui.git_panel.author_prompt {
            return false;
        }
        let now_ms = self.host_now_ms();
        let panel = &mut self.host_editor_state_mut().editor_ui.git_panel;
        panel.author_prompt = false;
        panel.author_name_focused = false;
        panel.author_email_focused = false;
        let caret = panel.author_name_input.caret();
        panel.author_name_input.set_caret(caret, now_ms);
        let caret = panel.author_email_input.caret();
        panel.author_email_input.set_caret(caret, now_ms);
        self.host_mark_dirty();
        true
    }

    fn apply_chat_model_picker_text_shared(&mut self, c: char) -> bool {
        let now_ms = self.host_now_ms();
        if op_editor_core::host_ui_transitions::chat_model_picker_text(
            &mut self.host_editor_state_mut().editor_ui,
            c,
            now_ms,
        ) {
            self.host_mark_dirty();
            return true;
        }
        false
    }

    fn apply_chat_model_picker_backspace_shared(&mut self) -> bool {
        let now_ms = self.host_now_ms();
        if op_editor_core::host_ui_transitions::chat_model_picker_backspace(
            &mut self.host_editor_state_mut().editor_ui,
            now_ms,
        ) {
            self.host_mark_dirty();
            return true;
        }
        false
    }

    fn apply_chat_model_picker_caret_shared(&mut self, forward: bool) -> bool {
        let now_ms = self.host_now_ms();
        if op_editor_core::host_ui_transitions::chat_model_picker_caret(
            &mut self.host_editor_state_mut().editor_ui,
            forward,
            now_ms,
        ) {
            self.host_mark_dirty();
            return true;
        }
        false
    }

    fn finish_property_overlay_press_shared(&mut self, press: PropertyOverlayPress) -> bool {
        match press {
            PropertyOverlayPress::Action(action) => {
                self.ix_on_action(HostInteractionAction::ApplyPropertyAction(action));
            }
            PropertyOverlayPress::Swallow => {}
            PropertyOverlayPress::Dismissed => self.host_mark_dirty(),
        }
        true
    }

    /// Route shared `TopBarHit` arms, marking dirty on `Ok`. Returns `Ok(true)`
    /// specifically when `FileMenuToggled` (so the host can clear layer hover),
    /// `Ok(false)` for other handled hits, or `Err(hit)` for platform hits.
    fn try_route_top_bar_press_shared(&mut self, hit: TopBarHit) -> Result<bool, TopBarHit> {
        let now_ms = self.host_now_ms();
        match host_input_flow::route_top_bar_press_shared(self.host_editor_state_mut(), hit, now_ms)
        {
            Ok(TopBarPress::FileMenuToggled) => {
                self.host_mark_dirty();
                Ok(true)
            }
            Ok(_) => {
                self.host_mark_dirty();
                Ok(false)
            }
            Err(platform_hit) => Err(platform_hit),
        }
    }

    /// Check active `image_crop_editing` hit-path at `doc_point`. Returns
    /// `Some(hit_path)` when the active crop target was hit; exits crop edit
    /// and returns `None` when missed (or `None` when not crop-editing).
    fn probe_image_crop_edit_hit_path_shared(&mut self, doc_point: Point2D) -> Option<Vec<NodeId>> {
        let editing = self
            .host_editor_state()
            .editor_ui
            .image_crop_editing
            .clone()?;
        let zoom = self.host_editor_state().viewport.zoom;
        if let Some(hit_path) = self
            .host_layout_scene()
            .node_path_at_doc_point(doc_point, zoom)
            .filter(|path| path.iter().any(|id| id == editing.as_str()))
        {
            return Some(hit_path.into_iter().map(NodeId::new).collect());
        }
        self.exit_image_crop_edit();
        None
    }

    fn press_property_code_or_action_shared(
        &mut self,
        panel: &PropertyPanel,
        property_rect: Rect,
        x: f32,
        y: f32,
        code_anchor: Option<usize>,
    ) -> bool {
        if let Some(anchor) = code_anchor {
            self.prop_commit_property_focus();
            self.begin_code_selection_press_shared(anchor);
            return true;
        }
        let point = Point2D::new(x, y);
        if let Some(action) = panel.hit_test_action(property_rect, point) {
            self.dispatch_property_panel_action_press_shared(panel, property_rect, point, action);
            return true;
        }
        false
    }

    fn apply_home_model_picker_press_shared(&mut self, card: Option<Rect>, point: Point2D) {
        let Some(card) = card else {
            self.host_editor_state_mut()
                .editor_ui
                .close_chat_model_picker();
            self.host_mark_dirty();
            return;
        };
        let search = self
            .host_editor_state()
            .editor_ui
            .chat_model_picker_input
            .text()
            .to_string();
        if search_clear_hit(card, point, &search) {
            self.host_editor_state_mut()
                .editor_ui
                .chat_model_picker_input
                .set_text("");
        } else if footer_action_hit(card, point) {
            let ui = &mut self.host_editor_state_mut().editor_ui;
            ui.close_chat_model_picker();
            ui.agent_settings_open = true;
            ui.agent_settings.tab = AgentSettingsTab::Agents;
        } else {
            let models = self.host_editor_state().chat.available_models.clone();
            let hit = model_picker_hit(
                &self.host_editor_state().editor_ui.chat_model_picker,
                card,
                point,
                &models,
                &search,
            );
            let now_ms = self.host_now_ms();
            match hit {
                SelectHit::Row(index) => {
                    self.host_editor_state_mut().select_chat_model(index);
                }
                SelectHit::Inside => {
                    self.host_editor_state_mut()
                        .editor_ui
                        .chat_model_picker_input
                        .touch(now_ms);
                }
                SelectHit::Outside => {
                    self.host_editor_state_mut()
                        .editor_ui
                        .close_chat_model_picker();
                }
            }
        }
        self.host_mark_dirty();
    }

    fn probe_home_press_or_miss_shared(
        &mut self,
        cached_geom: Option<&HomeInputGeometry>,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
        clear_key_focus: bool,
    ) -> Option<Option<(HomeHit, Option<usize>)>> {
        let now_ms = self.host_now_ms();
        let (hit, input_offset) = home_flow::probe_home_press(
            self.host_editor_state_mut(),
            cached_geom,
            viewport_w,
            viewport_h,
            Point2D::new(x, y),
            now_ms,
            clear_key_focus,
        )?;
        let Some(hit) = hit else {
            if home_flow::apply_home_miss(self.host_editor_state_mut()) {
                self.host_mark_dirty();
            }
            return Some(None);
        };
        Some(Some((hit, input_offset)))
    }

    fn home_site_import_queue_shared(&mut self, url: &str) -> bool {
        let now_ms = self.host_now_ms();
        let queued = self
            .host_editor_state_mut()
            .editor_ui
            .home
            .site_import
            .press(url, now_ms);
        if queued {
            self.host_mark_dirty();
        }
        queued
    }

    fn finish_home_site_import_shared(
        &mut self,
        generation: u64,
        result: Result<SiteImportResult, String>,
        mut open_fn: impl FnMut(&mut Self, SiteImportResult) -> bool,
    ) -> bool {
        if !self
            .host_editor_state_mut()
            .editor_ui
            .home
            .site_import
            .accept(generation)
        {
            return false;
        }
        let now_ms = self.host_now_ms();
        match result {
            Ok(import) => {
                if !open_fn(self, import) {
                    self.host_editor_state_mut()
                        .editor_ui
                        .home
                        .site_import
                        .fail("document swap refused", now_ms);
                }
            }
            Err(detail) => {
                self.host_editor_state_mut()
                    .editor_ui
                    .home
                    .site_import
                    .fail(detail, now_ms);
            }
        }
        self.host_mark_dirty();
        true
    }

    fn resolve_home_send_mode_shared(&mut self) -> Option<Result<(HomeSendMode, String), bool>> {
        let now_ms = self.host_now_ms();
        let (mode, example) =
            home_flow::home_send_mode_and_example(self.host_editor_state(), now_ms)?;
        if matches!(mode, HomeSendMode::Connect) {
            self.host_editor_state_mut()
                .editor_ui
                .home
                .connect_card_open = true;
            return Some(Err(true));
        }
        Some(Ok((mode, example)))
    }

    fn canvas_hover_target_at_shared(
        &self,
        x: f32,
        y: f32,
        canvas_region: (f32, f32, f32, f32),
    ) -> Option<NodeId> {
        let (cx0, cy0, cw, ch) = canvas_region;
        let canvas_rect = Rect {
            origin: Point2D::new(cx0, cy0),
            size: Point2D::new(cw, ch),
        };
        hover_flow::canvas_hover_target(
            self.host_editor_state(),
            self.host_layout_scene(),
            canvas_rect,
            Point2D::new(x, y),
        )
    }

    fn commit_preview_entry_drafts_shared(&mut self) {
        let now_ms = self.host_now_ms();
        let state = self.host_editor_state_mut();
        if let Some(rename) = state.ui.layer_rename.as_mut() {
            rename.input.commit_composition(now_ms);
        }
        let _ = state.rename_commit();
        let _ = state.text_edit_commit_composition(now_ms);
        let _ = state.text_edit_commit();
        state.ui.property_input.commit_composition(now_ms);
        self.prop_commit_property_focus();
    }

    fn apply_toolbar_toggle_shared(&mut self, action: ToolbarAction) -> Option<bool> {
        let handled = apply_toolbar_panel_toggle(self.host_editor_state_mut(), action)?;
        self.host_mark_dirty();
        Some(handled)
    }

    fn press_toolbar_shared(
        &mut self,
        toolbar_rect: Rect,
        x: f32,
        y: f32,
    ) -> Option<ToolbarPressOutcome> {
        let outcome = press_toolbar(
            self.host_editor_state_mut(),
            toolbar_rect,
            Point2D::new(x, y),
        )?;
        if matches!(outcome, ToolbarPressOutcome::ShapePickerToggled) {
            self.host_mark_dirty();
        }
        Some(outcome)
    }

    fn apply_variables_panel_resize_shared(
        &mut self,
        rect: Option<Rect>,
        edge: Option<VariablesResizeEdge>,
        x: f32,
        y: f32,
    ) -> bool {
        let Some(dirty) =
            apply_variables_panel_resize_free(self.host_editor_state_mut(), edge, rect, x, y)
        else {
            return false;
        };
        if dirty {
            self.host_mark_dirty();
        }
        true
    }

    fn apply_codegen_action_shared(&mut self, action: &CodegenAction) -> CodegenFollowUp {
        let now_ms = self.host_now_ms();
        let followup =
            prop_dispatch::apply_codegen_action(self.host_editor_state_mut(), action, now_ms);
        if matches!(followup, CodegenFollowUp::FrameworkChanged) {
            *self.ix_code_selection_drag_mut() = None;
        }
        followup
    }

    fn apply_selection_handle_resize_shared(&mut self, params: HandleResizeParams, x: f32, y: f32) {
        host_input_flow::apply_selection_handle_resize_move(
            self.host_editor_state_mut(),
            params.handle,
            params.start_screen_x,
            params.start_screen_y,
            params.start_bounds,
            params.start_authored_x,
            params.start_authored_y,
            x,
            y,
        );
    }

    fn step_node_drag_into_shared(
        &mut self,
        drag: &mut HostNodeDragState,
        x: f32,
        y: f32,
        threshold_px: f32,
    ) -> NodeDragSlotStep {
        match self.step_node_drag_activate_shared(
            x,
            y,
            drag.moved,
            drag.press_screen_x,
            drag.press_screen_y,
            threshold_px,
        ) {
            NodeDragStepActivation::BelowThreshold => NodeDragSlotStep::BelowThreshold,
            NodeDragStepActivation::CancelDrag => NodeDragSlotStep::Cancelled,
            NodeDragStepActivation::Ready {
                zoom,
                total_dx,
                total_dy,
            } => {
                drag.moved = true;
                drag.total_dx = total_dx;
                drag.total_dy = total_dy;
                NodeDragSlotStep::Ready { zoom }
            }
        }
    }

    fn probe_workspace_generation_pump_shared(
        &mut self,
        generating: bool,
    ) -> Option<WorkspacePumpProbe> {
        let ws = &self.host_editor_state().editor_ui.workspace;
        if !ws.active || !ws.visible {
            return None;
        }
        let count = active_page_boards(self.host_editor_state()).len();
        let selected = ws.selected.min(count.saturating_sub(1));
        if generating {
            self.host_refresh_layout_scene();
        }
        let (bounds, bounds_moved) = host_input_flow::check_workspace_bounds_moved(
            self.host_editor_state(),
            self.host_layout_scene(),
            generating,
        );
        let refit_due = generating && count > 0 && bounds_moved;
        if !refit_due && selected == self.host_editor_state().editor_ui.workspace.selected {
            return None;
        }
        self.host_editor_state_mut().editor_ui.workspace.selected = selected;
        Some(WorkspacePumpProbe {
            count,
            selected,
            bounds,
            refit_due,
        })
    }

    fn workspace_has_draft_template_shared(&self) -> bool {
        self.host_editor_state()
            .editor_ui
            .workspace
            .draft_template
            .is_some()
    }
}

impl<T: HostInteractionSurface + PropertyDispatchHostSurface + ImagePanelHostSurface + ?Sized>
    HostResidualExt for T
{
}
