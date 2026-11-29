//! Studio Home press / hover routing for the web widget host.
//!
//! The web twin of `op-host-native/src/widget_host/home.rs`. Home is a
//! full-surface takeover painted from the shared `HomeSurface` widget; this
//! module maps its hit-test onto the shared `HomeState` transitions. The
//! browser only ever runs the desktop layout (`touch_chrome()` is never set
//! here), so the phone-only arms — the works reader and the software-keyboard
//! reveal — fall back to their desktop readings.

use super::WidgetHost;
use op_editor_core::{EmbedHost, EntrySurface};
use op_editor_ui::widgets::studio_home_flow::{self as home_flow, HomeHitFollowup};
use op_editor_ui::Point2D;

/// Whether the page opens on Studio Home.
pub fn entry_shows_home(embed: EmbedHost, entry_surface: EntrySurface, file_bound: bool) -> bool {
    embed != EmbedHost::VsCode && entry_surface == EntrySurface::Home && !file_bound
}

impl WidgetHost {
    pub(crate) fn home_visible(&self) -> bool {
        self.editor_state.editor_ui.home.visible
    }

    pub fn open_bound_file_on_canvas(&mut self) -> bool {
        let ui = &self.editor_state.editor_ui;
        if !ui.home.visible || !ui.home.draft.trim().is_empty() || ui.workspace.active {
            return false;
        }
        self.editor_state.editor_ui.home.hide();
        self.mark_dirty();
        true
    }

    pub(in crate::widget_host) fn press_home(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> Option<bool> {
        if !self.home_visible() {
            return None;
        }
        let (hit, input_offset) = home_flow::probe_home_press(
            &mut self.editor_state,
            self.home_input_geometry.as_ref(),
            viewport_width,
            viewport_height,
            Point2D::new(x, y),
            self.now_ms,
            false,
        )?;
        let Some(hit) = hit else {
            if home_flow::apply_home_miss(&mut self.editor_state) {
                self.mark_dirty();
            }
            return Some(true);
        };
        match home_flow::apply_home_hit_shared(
            &mut self.editor_state,
            hit,
            input_offset,
            self.now_ms,
            true,
        ) {
            HomeHitFollowup::Handled
            | HomeHitFollowup::SheetFocused
            | HomeHitFollowup::ReferenceLink => {}
            HomeHitFollowup::BackToWorkspace | HomeHitFollowup::WorksCurrent => {
                self.editor_state.editor_ui.home.hide();
                if self.editor_state.editor_ui.workspace.active {
                    self.editor_state.editor_ui.workspace.reenter(self.now_ms);
                } else {
                    self.editor_state.editor_ui.entry_surface = EntrySurface::Canvas;
                }
            }
            HomeHitFollowup::WorksRecent(index) | HomeHitFollowup::Recent(index) => {
                if index < self.editor_state.editor_ui.recent_files.len() {
                    self.editor_state.editor_ui.pending_file_action =
                        Some(op_editor_core::FileAction::OpenRecent(index));
                }
            }
            HomeHitFollowup::Professional => self.enter_professional_canvas(),
            HomeHitFollowup::ModelChip => self.press_home_model_chip(),
            HomeHitFollowup::Send => {
                self.home_send();
            }
            HomeHitFollowup::NewCanvas => {
                self.editor_state.editor_ui.pending_file_action =
                    Some(op_editor_core::FileAction::New);
            }
            HomeHitFollowup::Account => {
                self.open_account_entry();
            }
            HomeHitFollowup::OpenFile => {
                self.editor_state.editor_ui.pending_file_action =
                    Some(op_editor_core::FileAction::Open);
            }
        }
        self.mark_dirty();
        Some(true)
    }

    fn press_home_model_chip(&mut self) {
        if !self.editor_state.has_usable_chat_agent() {
            self.editor_state.editor_ui.home.connect_card_open = true;
            return;
        }
        if self.editor_state.editor_ui.toggle_chat_model_picker() {
            self.editor_state.editor_ui.close_parallel_agents_picker();
            self.editor_state
                .editor_ui
                .chat_model_picker_input
                .touch(self.now_ms);
        }
    }

    pub(in crate::widget_host) fn cursor_move_home(
        &mut self,
        x: f32,
        y: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> Option<bool> {
        let changed = home_flow::cursor_move_home(
            &mut self.editor_state,
            viewport_width,
            viewport_height,
            Point2D::new(x, y),
            self.now_ms,
        )?;
        if changed {
            self.mark_dirty();
        }
        Some(changed)
    }

    pub(in crate::widget_host) fn open_account_entry(&mut self) -> bool {
        if !home_flow::open_account_entry(&mut self.editor_state) {
            return false;
        }
        self.mark_dirty();
        true
    }
}
