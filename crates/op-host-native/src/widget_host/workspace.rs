//! Generation-workspace input routing + per-frame pumping on the
//! native widget host.
//!
//! The workspace is NOT a takeover like Home: its chrome (header,
//! toolbar, deck strip, dock handle) claims presses ahead of the top
//! bar / rails, while the pinned chat panel and the docked canvas keep
//! their ordinary press / cursor tiers. This module owns the chrome
//! tier, its actions, the dock-resize drag, the per-mode camera fits,
//! and the per-frame generation pump the desktop runner drives.

use super::WidgetHostNative;
use op_editor_core::preview_slideshow::active_page_boards;
use op_editor_core::{WorkspaceHit, WorkspacePhase};
use op_editor_ui::widgets::host_overlay_geometry::{
    status_bar_zoom, zoom_to_fit, zoom_to_fit_node,
};
use op_editor_ui::widgets::workspace_flow::{self as ws_flow, WorkspaceActionFollowup};
use op_editor_ui::widgets::{WorkspaceLayout, WorkspaceSurface};
use op_editor_ui::Point2D;

pub(in crate::widget_host) use ws_flow::WorkspaceDockDrag;

impl WidgetHostNative {
    pub(in crate::widget_host) fn enter_professional_canvas(&mut self) {
        self.drop_preview_runtime();
        self.editor_state.tool = self
            .editor_state
            .editor_ui
            .enter_professional_from_home(self.editor_state.tool);
    }

    pub(in crate::widget_host) fn refit_work_after_history(&mut self) {
        ws_flow::clamp_workspace_selection_after_history(&mut self.editor_state);
        self.refresh_layout_scene();
        let (w, h) = (self.last_viewport_w, self.last_viewport_h);
        if w > 0.0 && h > 0.0 {
            if self.works_reader_visible() {
                self.frame_reader_board(w, h);
            } else {
                self.apply_workspace_fit(w, h);
            }
        }
    }

    pub fn workspace_visible(&self) -> bool {
        self.editor_state.editor_ui.workspace.visible && !self.editor_state.editor_ui.touch_chrome()
    }

    pub(in crate::widget_host) fn press_workspace(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> Option<bool> {
        if !self.workspace_visible() || self.editor_state.editor_ui.touch_chrome() {
            return None;
        }
        self.sync_workspace_drawer(viewport_width);
        self.editor_state.editor_ui.workspace.key_focus = None;
        let surface = WorkspaceSurface::for_editor_at(&self.editor_state, self.now_ms)?;
        let layout = surface.layout(viewport_width, viewport_height);
        let hit = surface.hit_test_layout(&layout, Point2D::new(x, y));
        if layout
            .drawer
            .is_some_and(|drawer| !drawer.contains(Point2D::new(x, y)))
        {
            self.set_workspace_drawer_open(false);
            if hit == Some(WorkspaceHit::DrawerScrim) {
                self.mark_dirty();
                return Some(true);
            }
        }
        if ws_flow::dismiss_quality_report_if_outside(&mut self.editor_state, hit) {
            self.mark_dirty();
        }
        let hit = hit?;
        self.editor_state.editor_ui.workspace.pressed = Some(hit);
        self.run_workspace_action(hit, &layout, x);
        self.mark_dirty();
        Some(true)
    }

    fn run_workspace_action(&mut self, hit: WorkspaceHit, layout: &WorkspaceLayout, press_x: f32) {
        let viewport_w = layout.header.size.x;
        let viewport_h = op_editor_core::WORKSPACE_HEADER_H
            + op_editor_core::WORKSPACE_TOOLBAR_H
            + layout.canvas.size.y
            + layout.strip.map_or(0.0, |strip| strip.size.y);
        match ws_flow::apply_workspace_hit(&mut self.editor_state, hit, self.now_ms) {
            WorkspaceActionFollowup::Handled => {}
            WorkspaceActionFollowup::FitWorkspace => {
                self.apply_workspace_fit(viewport_w, viewport_h)
            }
            WorkspaceActionFollowup::FrameBoard => {
                self.frame_workspace_board(viewport_w, viewport_h)
            }
            WorkspaceActionFollowup::Zoom { zoom_in } => {
                status_bar_zoom(&mut self.editor_state, zoom_in, viewport_w, viewport_h);
                self.note_viewport_zoom_gesture();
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
                if self.editor_state.editor_ui.workspace_drawer_active() {
                    let open = !self.editor_state.editor_ui.workspace.drawer_open;
                    self.set_workspace_drawer_open(open);
                } else {
                    self.editor_state.editor_ui.sidebar_open =
                        !self.editor_state.editor_ui.sidebar_open;
                }
            }
            WorkspaceActionFollowup::DrawerScrim => {
                self.set_workspace_drawer_open(false);
            }
            WorkspaceActionFollowup::Professional => self.enter_professional_canvas(),
            WorkspaceActionFollowup::Play => {
                let _ = self.toggle_preview_with_cached_viewport();
            }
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
            WorkspaceActionFollowup::Share => {
                self.editor_state.editor_ui.pending_file_action =
                    Some(op_editor_core::FileAction::Share);
            }
        }
    }

    /// Keep direction `index` of a side-by-side run as the working
    /// design: the others move to their own page (see
    /// `op_editor_core::pick_workspace_variant`) and the camera refits
    /// the one that stayed.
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

    /// Re-derive the chat drawer mode from the window width (every frame
    /// and every press see the same answer). Returns whether it changed.
    pub(in crate::widget_host) fn sync_workspace_drawer(&mut self, viewport_w: f32) -> bool {
        let changed = self
            .editor_state
            .editor_ui
            .workspace
            .sync_drawer_mode(viewport_w);
        if changed {
            self.mark_dirty();
        }
        changed
    }

    /// Open or shut the narrow-window chat drawer with its slide. Shutting
    /// it also releases the chat input, so keystrokes never land in a
    /// conversation the user can no longer see.
    pub(in crate::widget_host) fn set_workspace_drawer_open(&mut self, open: bool) -> bool {
        let now_ms = self.now_ms.max(1);
        if !self
            .editor_state
            .editor_ui
            .workspace
            .set_drawer_open(open, now_ms)
        {
            return false;
        }
        if !open {
            self.editor_state.chat.blur_input(self.now_ms);
        }
        self.mark_dirty();
        true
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

    /// Retry a captured page edit in place; otherwise re-send the stored
    /// generation brief through the same route Home uses.
    pub(in crate::widget_host) fn retry_workspace_brief(&mut self) {
        if self
            .editor_state
            .editor_ui
            .workspace
            .page_edit_retry
            .is_some()
        {
            if op_editor_core::workspace_page_edit::retry_page_edit(&mut self.editor_state) {
                self.editor_state.chat.focused = false;
                self.mark_dirty();
            }
            return;
        }
        let workspace = &self.editor_state.editor_ui.workspace;
        let family = workspace.family;
        let brief = workspace.brief.trim().to_string();
        let mut options = workspace.options.clone();
        options.text = brief;
        let Some(prompt) = family.generation_prompt(&options) else {
            return;
        };
        // A stopped run may have drawn part of the design. Retrying on top of
        // it would stack a second attempt over the first; start on a fresh
        // page instead and hand the partial one to the shell like any
        // design a new Home brief replaces.
        if self.editor_state.editor_ui.workspace.phase == op_editor_core::WorkspacePhase::Stopped
            && !op_editor_core::blank_starter::active_page_is_blank_starter(&self.editor_state)
        {
            // The page swap resets the workspace like any document swap;
            // this is the same run on a new page, so carry it across.
            let workspace = self.editor_state.editor_ui.workspace.clone();
            if self.start_fresh_document_for_home() {
                let restored = &mut self.editor_state.editor_ui.workspace;
                *restored = workspace;
                restored.fitted_board_count = 0;
                restored.fitted_bounds = None;
                restored.selected = 0;
            }
        }
        self.editor_state.editor_ui.workspace.resume_generating(0);
        self.editor_state.chat.focus_input_at_end(self.now_ms);
        self.editor_state.chat.set_input_text(prompt);
        // A side-by-side run retries as one: the same number of directions.
        op_editor_core::pin_workspace_retry_route(&mut self.editor_state);
        let sent = self.editor_state.chat.begin_send();
        self.editor_state.chat.focused = false;
        if sent {
            self.mark_dirty();
        }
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

    pub fn apply_workspace_fit(&mut self, viewport_w: f32, viewport_h: f32) {
        if self.editor_state.editor_ui.works_reader_visible() {
            self.frame_reader_board(viewport_w, viewport_h);
            return;
        }
        self.refresh_layout_scene();
        ws_flow::apply_workspace_fit(
            &mut self.editor_state,
            &self.layout_scene,
            viewport_w,
            viewport_h,
        );
    }

    pub fn workspace_step_board(
        &mut self,
        forward: bool,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        if !self.workspace_visible() {
            return false;
        }
        let delta = if forward { 1 } else { -1 };
        let count = active_page_boards(self.editor_state()).len();
        let moved = self
            .editor_state
            .editor_ui
            .workspace
            .step_selected(delta, count);
        if moved {
            self.frame_workspace_board(viewport_w, viewport_h);
            self.mark_dirty();
        }
        moved
    }

    pub(in crate::widget_host) fn cursor_move_workspace(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<bool> {
        if !self.workspace_visible() || self.editor_state.editor_ui.touch_chrome() {
            return None;
        }
        if let Some(drag) = self.workspace_dock_drag {
            ws_flow::apply_dock_drag(&mut self.editor_state, drag, x);
            self.mark_dirty();
            return Some(true);
        }
        let (over, changed) = ws_flow::cursor_move_workspace_hover(
            &mut self.editor_state,
            viewport_w,
            viewport_h,
            Point2D::new(x, y),
            self.now_ms,
        )?;
        if changed {
            self.mark_dirty();
        }
        over.then_some(true)
    }

    /// End the dock drag (pointer release).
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
            return true;
        }
        false
    }

    /// Whether the cursor sits on the dock's resize handle (the runner
    /// maps this to an EW-resize cursor hint).
    pub(in crate::widget_host) fn workspace_dock_resize_hover(
        &self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        if !self.editor_state.editor_ui.chat_pinned() {
            return false;
        }
        WorkspaceSurface::for_editor_at(&self.editor_state, self.now_ms)
            .and_then(|surface| {
                let layout = surface.layout(viewport_w, viewport_h);
                surface
                    .hit_test_layout(&layout, Point2D::new(x, y))
                    .map(|hit| matches!(hit, WorkspaceHit::DockResize))
            })
            .unwrap_or(false)
    }

    /// The per-frame generation pump the desktop runner drives while a
    /// workspace is active: refresh boards, clamp the selection, and —
    /// while Generating in AllBoards — refit the camera once per NEW
    /// board count so the user watches boards land. Returns whether
    /// anything changed.
    pub fn pump_workspace_generation(
        &mut self,
        viewport_w: f32,
        viewport_h: f32,
        generating: bool,
    ) -> bool {
        let workspace = &self.editor_state.editor_ui.workspace;
        if !workspace.active || !workspace.visible {
            return false;
        }
        let boards = active_page_boards(&self.editor_state);
        let count = boards.len();
        let selected = workspace.selected.min(count.saturating_sub(1));
        // Refit on every new board WHATEVER the view mode is. Gating this
        // on AllBoards meant the families that open in another view —
        // 演示文稿 on Single, 网页 / 信息图 on LongPage — never refit at
        // all during a run, so their boards landed under the stale camera
        // the blank starter left behind and spilled off the canvas
        // (measured 2026-09-13: five 1920×1080 slides drawn at the 1200×800
        // starter's zoom, clipped on the right, nothing centred).
        // Refit whenever the CONTENT MOVES, not merely when a board is
        // added: the orchestrator re-flows boards it already created into
        // rows and resizes them, so the count can sit at 5 while the
        // bounds change twice. Comparing bounds also settles by itself —
        // once the deck stops moving the camera stops, so a manual pan
        // later in the run is left alone.
        // Only a live run touches the scene here: the bounds probe must
        // not make every idle workspace frame rebuild the layout.
        if generating {
            self.refresh_layout_scene();
        }
        let bounds = generating
            .then(|| self.layout_scene.content_bounds())
            .flatten()
            .map(|content| {
                (
                    content.origin.x,
                    content.origin.y,
                    content.size.x,
                    content.size.y,
                )
            });
        let bounds_moved = match (bounds, self.editor_state.editor_ui.workspace.fitted_bounds) {
            (Some(now), Some(then)) => {
                let moved = (now.0 - then.0).abs()
                    + (now.1 - then.1).abs()
                    + (now.2 - then.2).abs()
                    + (now.3 - then.3).abs();
                moved > 0.5
            }
            (Some(_), None) => true,
            _ => false,
        };
        let refit_due = generating && count > 0 && bounds_moved;
        if !refit_due && selected == self.editor_state.editor_ui.workspace.selected {
            return false;
        }
        self.editor_state.editor_ui.workspace.selected = selected;
        if refit_due && self.editor_state.editor_ui.works_reader_visible() {
            self.pump_reader_generation(count, bounds, viewport_w, viewport_h);
            return true;
        }
        if refit_due {
            self.editor_state.editor_ui.workspace.fitted_board_count = count;
            self.editor_state.editor_ui.workspace.fitted_bounds = bounds;
            // The scene was refreshed above to read the bounds. While
            // the run streams, "watch the boards land" is an all-boards
            // camera no matter which view the family settles into; the
            // settled view is applied once the run finishes.
            zoom_to_fit(
                &mut self.editor_state,
                &self.layout_scene,
                viewport_w,
                viewport_h,
            );
        }
        true
    }

    /// The phone reader's camera during a run. A 390 px stage cannot show
    /// every board at once, so a NEW board takes the stage as it lands
    /// (the pager counts up with it); a board that only grew keeps the
    /// user's page and reframes it. A page edit in flight never moves
    /// the reader off the page being edited.
    fn pump_reader_generation(
        &mut self,
        count: usize,
        bounds: Option<(f32, f32, f32, f32)>,
        viewport_w: f32,
        viewport_h: f32,
    ) {
        let workspace = &mut self.editor_state.editor_ui.workspace;
        let new_board = count > workspace.fitted_board_count;
        workspace.fitted_board_count = count;
        workspace.fitted_bounds = bounds;
        if workspace.page_edit_running.is_none()
            && new_board
            && !op_editor_core::reads_as_long_page(workspace.family)
        {
            workspace.select_board(count - 1, count);
        }
        self.frame_reader_board(viewport_w, viewport_h);
    }

    /// Resolve the workspace phase from real chat/orchestrator state.
    /// Called by the desktop runner on its idle edge; `epoch` is the
    /// run epoch the edge belongs to (the workspace's own stamp when
    /// known). Zero boards or an error transcript is a failure.
    pub fn settle_workspace_idle_edge(
        &mut self,
        epoch: u64,
        board_count: usize,
        last_assistant_failed: bool,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        let workspace = &mut self.editor_state.editor_ui.workspace;
        if !workspace.active || workspace.phase != WorkspacePhase::Generating {
            return false;
        }
        let changed = if board_count == 0 || last_assistant_failed {
            workspace.mark_failed(epoch)
        } else {
            workspace.mark_done(epoch)
        };
        if changed {
            // The generation camera tracked every board as it landed;
            // the finished run hands the canvas over to the view the
            // family actually settles into (演示文稿 frames slide 1,
            // 网页 / 信息图 fit the page width).
            if self.editor_state.editor_ui.workspace.phase == WorkspacePhase::Done {
                self.apply_workspace_fit(viewport_w, viewport_h);
            }
            self.mark_dirty();
        }
        changed
    }
}

#[cfg(test)]
#[path = "workspace_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "workspace_focus_tests.rs"]
mod focus_tests;

#[cfg(test)]
#[path = "workspace_quality_tests.rs"]
mod quality_tests;

#[cfg(test)]
#[path = "workspace_variants_tests.rs"]
mod variants_tests;

#[cfg(test)]
#[path = "workspace_drawer_tests.rs"]
mod drawer_tests;

#[cfg(test)]
#[path = "workspace_history_tests.rs"]
mod history_tests;
