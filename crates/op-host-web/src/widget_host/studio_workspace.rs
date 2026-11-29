//! Studio generation-workspace input routing on the web widget host.
//!
//! Web twin of `op-host-native/src/widget_host/workspace.rs`. The workspace
//! is NOT a takeover like Home: its chrome (header, toolbar, deck strip,
//! dock handle, banners, quality report) claims presses ahead of the top bar
//! and rails, while the pinned chat and the docked canvas keep their
//! ordinary tiers. Geometry and hit-testing are the shared
//! `WorkspaceSurface`; the per-frame phase pump lives in
//! `studio_workspace_run.rs`.

use super::WidgetHost;
use op_editor_core::preview_slideshow::active_page_boards;
use op_editor_core::{WorkspaceHit, WorkspaceView};
use op_editor_ui::widgets::host_overlay_geometry::{status_bar_zoom, zoom_to_fit_node};
use op_editor_ui::widgets::workspace_flow::{self as ws_flow, WorkspaceActionFollowup};
use op_editor_ui::widgets::WorkspaceSurface;
use op_editor_ui::Point2D;

pub(in crate::widget_host) use ws_flow::WorkspaceDockDrag;

impl WidgetHost {
    pub(in crate::widget_host) fn enter_professional_canvas(&mut self) {
        self.finish_exit_teardown();
        self.editor_state.tool = self
            .editor_state
            .editor_ui
            .enter_professional_from_home(self.editor_state.tool);
    }

    pub(in crate::widget_host) fn refit_work_after_history(&mut self) {
        ws_flow::clamp_workspace_selection_after_history(&mut self.editor_state);
        let (w, h) = (self.last_viewport_w, self.last_viewport_h);
        if w > 0.0 && h > 0.0 {
            self.apply_workspace_fit(w, h);
        }
    }

    pub(crate) fn workspace_visible(&self) -> bool {
        self.editor_state.editor_ui.workspace.visible && !self.editor_state.editor_ui.touch_chrome()
    }

    pub(in crate::widget_host) fn press_workspace(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> Option<bool> {
        if !self.workspace_visible() || self.preview_slideshow_active() {
            return None;
        }
        let surface = WorkspaceSurface::for_editor_at(&self.editor_state, self.now_ms)?;
        let layout = surface.layout(viewport_width, viewport_height);
        let hit = surface.hit_test_layout(&layout, Point2D::new(x, y));
        drop(surface);
        if ws_flow::dismiss_quality_report_if_outside(&mut self.editor_state, hit) {
            self.mark_dirty();
        }
        let hit = hit?;
        self.editor_state.editor_ui.workspace.pressed = Some(hit);
        self.run_workspace_action(hit, x, viewport_width, viewport_height);
        self.mark_dirty();
        Some(true)
    }

    fn run_workspace_action(
        &mut self,
        hit: WorkspaceHit,
        press_x: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) {
        match ws_flow::apply_workspace_hit(&mut self.editor_state, hit, self.now_ms) {
            WorkspaceActionFollowup::Handled
            | WorkspaceActionFollowup::Share
            | WorkspaceActionFollowup::DrawerScrim => {}
            WorkspaceActionFollowup::FitWorkspace => {
                self.apply_workspace_fit(viewport_w, viewport_h)
            }
            WorkspaceActionFollowup::FrameBoard => {
                self.frame_workspace_board(viewport_w, viewport_h)
            }
            WorkspaceActionFollowup::Zoom { zoom_in } => {
                status_bar_zoom(&mut self.editor_state, zoom_in, viewport_w, viewport_h);
            }
            WorkspaceActionFollowup::Undo => {
                self.apply_undo();
            }
            WorkspaceActionFollowup::Redo => {
                self.apply_redo();
            }
            WorkspaceActionFollowup::StartDockDrag => {
                self.workspace_dock_drag = Some(WorkspaceDockDrag {
                    start_x: press_x,
                    start_w: self.editor_state.editor_ui.layer_panel_width,
                });
            }
            WorkspaceActionFollowup::ToggleDock => {
                self.editor_state.editor_ui.sidebar_open =
                    !self.editor_state.editor_ui.sidebar_open;
            }
            WorkspaceActionFollowup::Professional => self.enter_professional_canvas(),
            WorkspaceActionFollowup::Play => self.toggle_workspace_play(viewport_w, viewport_h),
            WorkspaceActionFollowup::Retry => {
                if self
                    .editor_state
                    .editor_ui
                    .workspace
                    .draft_template
                    .is_some()
                {
                    self.queue_draft_refine();
                } else {
                    self.retry_workspace_brief();
                }
            }
            WorkspaceActionFollowup::DraftAction => self.run_workspace_draft_action(),
            WorkspaceActionFollowup::FocusQuality { topic, item } => {
                self.focus_quality_item(topic, item, viewport_w, viewport_h);
            }
            WorkspaceActionFollowup::UseVariant(index) => {
                self.use_workspace_variant(index, viewport_w, viewport_h);
            }
        }
    }

    fn toggle_workspace_play(&mut self, viewport_w: f32, viewport_h: f32) {
        if self.preview.is_some() {
            self.exit_preview(viewport_w, viewport_h);
            return;
        }
        let _ = self.enter_preview_from_browser(viewport_w, viewport_h);
    }

    fn focus_quality_item(&mut self, topic: usize, item: usize, viewport_w: f32, viewport_h: f32) {
        let Some(node_id) = ws_flow::select_quality_item_node(&mut self.editor_state, topic, item)
        else {
            return;
        };
        self.refresh_layout_scene();
        zoom_to_fit_node(
            &mut self.editor_state,
            &self.layout_scene,
            &node_id,
            viewport_w,
            viewport_h,
        );
    }

    /// Re-send the stored brief through the orchestrator route without
    /// leaving the workspace. A stopped run may have drawn part of the
    /// design; retrying starts on a fresh page instead of stacking a second
    /// attempt over the first (see `studio_home_send.rs` for why this swap
    /// does not ask).
    pub(in crate::widget_host) fn retry_workspace_brief(&mut self) {
        let workspace = &self.editor_state.editor_ui.workspace;
        let family = workspace.family;
        let mut options = workspace.options.clone();
        options.text = workspace.brief.trim().to_string();
        let Some(prompt) = family.generation_prompt(&options) else {
            return;
        };
        if self.editor_state.editor_ui.workspace.phase == op_editor_core::WorkspacePhase::Stopped
            && !op_editor_core::blank_starter::active_page_is_blank_starter(&self.editor_state)
        {
            // The swap resets the workspace; restore the run it belongs to.
            let saved = self.editor_state.editor_ui.workspace.clone();
            self.start_fresh_document_for_home();
            self.editor_state.editor_ui.workspace = saved;
        }
        self.editor_state.editor_ui.workspace.resume_generating(0);
        self.editor_state.chat.focus_input_at_end(self.now_ms);
        self.editor_state.chat.set_input_text(prompt);
        // A side-by-side run retries as one: the same number of directions.
        op_editor_core::pin_workspace_retry_route(&mut self.editor_state);
        let sent = self.begin_chat_send();
        self.editor_state.chat.focused = false;
        if sent {
            self.mark_dirty();
        }
    }

    /// Keep direction `index` of a side-by-side run as the working design
    /// (`op_editor_core::use_workspace_variant`: the others move to their
    /// own page) and refit the camera on the one that stayed. The edit
    /// reaches the daemon like any other local edit, through live sync.
    pub(in crate::widget_host) fn use_workspace_variant(
        &mut self,
        index: usize,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        let Some(changed) = op_editor_core::use_workspace_variant(&mut self.editor_state, index)
        else {
            return false;
        };
        self.mark_dirty();
        self.apply_workspace_fit(viewport_w, viewport_h);
        changed
    }

    fn frame_workspace_board(&mut self, viewport_w: f32, viewport_h: f32) {
        self.refresh_layout_scene();
        ws_flow::frame_workspace_board(
            &mut self.editor_state,
            &self.layout_scene,
            viewport_w,
            viewport_h,
        );
    }

    pub(in crate::widget_host) fn apply_workspace_fit(&mut self, viewport_w: f32, viewport_h: f32) {
        self.refresh_layout_scene();
        ws_flow::apply_workspace_fit(
            &mut self.editor_state,
            &self.layout_scene,
            viewport_w,
            viewport_h,
        );
    }

    pub fn apply_workspace_step_board(&mut self, forward: bool) -> bool {
        let paging = self.workspace_visible()
            && matches!(
                self.editor_state.editor_ui.workspace.view,
                WorkspaceView::Single { .. } | WorkspaceView::Overview
            );
        if !paging {
            return false;
        }
        let count = active_page_boards(&self.editor_state).len();
        let delta = if forward { 1 } else { -1 };
        let moved = self
            .editor_state
            .editor_ui
            .workspace
            .step_selected(delta, count);
        if moved {
            self.frame_workspace_board(self.last_viewport_w, self.last_viewport_h);
            self.mark_dirty();
        }
        moved
    }

    pub(in crate::widget_host) fn cursor_move_workspace(&mut self, x: f32, y: f32) -> Option<bool> {
        if !self.workspace_visible() {
            return None;
        }
        if let Some(drag) = self.workspace_dock_drag {
            ws_flow::apply_dock_drag(&mut self.editor_state, drag, x);
            self.mark_dirty();
            return Some(true);
        }
        let (over, changed) = ws_flow::cursor_move_workspace_hover(
            &mut self.editor_state,
            self.last_viewport_w,
            self.last_viewport_h,
            Point2D::new(x, y),
            self.now_ms,
        )?;
        if changed {
            self.mark_dirty();
        }
        over.then_some(changed)
    }

    /// End the dock drag / pressed state (pointer release).
    pub(in crate::widget_host) fn release_workspace_drag(&mut self) -> bool {
        if self.workspace_dock_drag.take().is_some() {
            self.mark_dirty();
            return true;
        }
        if self
            .editor_state
            .editor_ui
            .workspace
            .pressed
            .take()
            .is_some()
        {
            self.mark_dirty();
        }
        false
    }

    /// Wheel over a LongPage workspace pans the page vertically instead of
    /// zooming (a modified wheel still zooms). `delta_y` is the browser
    /// router's scroll delta (positive towards the top, the same value the
    /// panels scroll by). `false` when not applicable.
    pub fn apply_workspace_long_page_wheel(
        &mut self,
        x: f32,
        y: f32,
        delta_y: f32,
        zoom_modifier: bool,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        if zoom_modifier
            || !self.workspace_visible()
            || self.home_visible()
            || self.editor_state.editor_ui.workspace.view != WorkspaceView::LongPage
            || !self.over_canvas(x, y, viewport_w, viewport_h)
        {
            return false;
        }
        // Camera only — the layout cache stays intact (like every canvas
        // pan); the wheel listener repaints off the `true`.
        self.editor_state.viewport.pan(0.0, delta_y);
        true
    }
}
