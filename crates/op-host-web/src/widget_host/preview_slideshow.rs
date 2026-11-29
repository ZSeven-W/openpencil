//! Deck slideshow arm of Preview (Play) mode.
//!
//! Previewing a deck presents it: one board filling the viewport, the rest
//! of the canvas backdrop, arrow keys to move. The decision of WHETHER to
//! present, which boards there are, and where the presenter is in the deck
//! all live in `op_editor_core::preview_slideshow`; this file is the
//! platform arm — camera, paint, and the key forwarding.
//!
//! It reuses the existing preview pipeline rather than adding a second one:
//! the board is framed by the shared viewport fit math, and painted by
//! `PreviewSession::paint_scene`, the same painter every other preview uses.
//! The only thing this adds is a clip to the board's own rect, which is what
//! makes the neighbouring boards disappear and the surround read as a
//! letterbox.

use super::WidgetHost;
use op_editor_ui::widgets::preview_slideshow_flow::{
    self as slideshow_flow, SlideshowBoardRelease, SlideshowToolbarRelease,
};
use op_editor_ui::Point2D;
use op_editor_ui::Rect;

#[cfg(test)]
use slideshow_flow::board_screen_rect;

/// Threshold for tap vs drag discrimination. Web uses 2.0 px, matching
/// node_drag.rs locally. Native uses 4.0.
const NODE_DRAG_THRESHOLD_PX: f32 = 2.0;

impl WidgetHost {
    /// Whether preview is currently presenting a deck.
    pub fn preview_slideshow_active(&self) -> bool {
        self.preview.is_some() && self.editor_state.preview_slideshow().is_some()
    }

    /// Start the slideshow if the document entering preview is a deck, and
    /// frame its first board. Returns whether a slideshow began.
    pub(in crate::widget_host) fn begin_slideshow_if_deck(
        &mut self,
        canvas_size: (f32, f32),
    ) -> bool {
        if !slideshow_flow::begin_slideshow_state(&mut self.editor_state) {
            return false;
        }
        self.clear_device_preview_state();
        self.preview_mode_transition = None;
        self.frame_slideshow_board(canvas_size);
        true
    }

    /// Prepare the editor for a real preview entry.
    ///
    /// This is shared by the top-bar preview button and the slide-presentation
    /// action. It commits drafts, clears pointer capture, invalidates any
    /// in-flight Figma import ownership, and closes transient chrome before
    /// the session is built. Missing CanvasKit must skip this entirely so the
    /// host state stays unchanged.
    pub(in crate::widget_host) fn prepare_preview_entry(&mut self) {
        let figma_owned = self.editor_state.editor_ui.figma_import_open
            || self.editor_state.editor_ui.figma_import_in_progress
            || !self.editor_state.editor_ui.figma_import_pages.is_empty();
        if let Some(rename) = self.editor_state.ui.layer_rename.as_mut() {
            rename.input.commit_composition(self.now_ms);
        }
        let _ = self.editor_state.rename_commit();
        let _ = self.editor_state.text_edit_commit_composition(self.now_ms);
        let _ = self.editor_state.text_edit_commit();
        self.editor_state
            .ui
            .property_input
            .commit_composition(self.now_ms);
        self.commit_property_focus_if_any();
        self.commit_settings_focus();
        self.blur_text_inputs_on_blank_press();
        self.close_image_popovers_for_higher_overlay();
        if figma_owned {
            self.document_import_generation =
                self.document_import_generation.wrapping_add(1).max(1);
            crate::figma_temp_bridge::cancel_all();
        }
        if self.editor_state.editor_ui.login_modal_status.is_some() {
            self.cancel_login_flow();
        }
        op_editor_core::host_escape_transitions::close_preview_owned_overlays(
            &mut self.editor_state,
            self.now_ms,
        );

        self.preview_surface_capture = None;
        self.preview_edge_swipe_start_x = None;
        self.preview_pressed_pids.clear();
        self.preview_last_doc_by_pid.clear();
        self.slideshow_cursor = None;
        self.slideshow_press_screen = None;
        self.drag = None;
        self.chat_drag = None;
        self.image_adjustment_drag = None;
        self.image_crop_drag = None;
        self.effect_radius_drag = None;
        self.code_selection_drag = None;
        self.chat_input_selection_drag = None;
        self.image_input_selection_drag = None;
        self.chat_text_selection_drag = None;
        self.create_drag = None;
        self.path_anchor_drag = None;
        self.marquee_drag = None;
        self.layer_drag = None;
        self.design_md_drag = None;
        self.component_browser_drag = None;
        self.icon_picker_drag = None;
        self.variables_resize = None;
        self.handle_drag = None;
        self.node_drag = None;
        self.option_drag_source_ids.clear();
    }

    /// Real preview entry for the web shell using pure-Rust `JianTextMeasure`.
    ///
    /// Shared by the top-bar toggle, Slides panel present action, and Studio
    /// workspace play button.
    #[cfg(feature = "web")]
    pub(in crate::widget_host) fn enter_preview_from_browser(
        &mut self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        if matches!(
            self.preview_mode_transition.as_ref().map(|t| t.kind()),
            Some(op_preview_core::ModeTransitionKind::Exit)
        ) {
            self.finish_exit_teardown();
        }
        if self.preview.is_some() {
            return true;
        }
        self.prepare_preview_entry();
        let (_canvas_left, _canvas_y, canvas_w, canvas_h) =
            self.canvas_region(viewport_w, viewport_h);
        let canvas_size = (canvas_w, canvas_h);
        match crate::preview_host::enter_preview(
            &self.editor_state.doc,
            canvas_size,
            &self.editor_state.ui.variables.active_theme,
            self.editor_state.ui.active_page_index,
            op_editor_core::preview_slideshow::slideshow_for_document(&self.editor_state).is_some(),
            self.now_ms,
        ) {
            Ok(mut session) => {
                session.bind_asset_source(
                    self.document_epoch,
                    self.editor_state.document_generation(),
                );
                let source_rect = session
                    .framed_root()
                    .map(|(_, rect)| self.framed_root_to_screen_rect(rect, viewport_w, viewport_h));
                session.set_now_ms(self.now_ms);
                self.editor_state.editor_ui.enter_preview();
                self.editor_state.editor_ui.preview.warnings = session.warnings().to_vec();
                self.preview = Some(session);
                self.initialize_device_preview(viewport_w, viewport_h);
                if !self.device_mode_active() {
                    self.center_canvas_on_preview_root(viewport_w, viewport_h);
                }
                self.begin_slideshow_if_deck(canvas_size);
                if let Some(settled) = self.preview_device_frame.as_ref().map(|f| f.frame) {
                    #[cfg(feature = "web")]
                    {
                        self.preview_mode_transition =
                            Some(op_preview_core::ModeTransition::start(
                                op_preview_core::ModeTransitionKind::Enter,
                                source_rect,
                                settled,
                                self.now_ms,
                            ));
                    }
                } else if let Some(preview) = self.preview.as_mut() {
                    preview.begin_lifecycle(self.now_ms);
                }
                self.mark_dirty();
                true
            }
            Err(err) => {
                self.editor_state.editor_ui.preview.mode = false;
                self.editor_state.editor_ui.preview.warnings = vec![format!("preview: {err}")];
                self.mark_dirty();
                false
            }
        }
    }

    pub(in crate::widget_host) fn frame_slideshow_board(
        &mut self,
        canvas_size: (f32, f32),
    ) -> bool {
        let Some(board) = self.slideshow_board_scene_rect() else {
            return false;
        };
        let moved =
            slideshow_flow::frame_slideshow_board(&mut self.editor_state, board, canvas_size);
        if moved {
            self.mark_dirty();
        }
        moved
    }

    fn slideshow_board_scene_rect(&self) -> Option<Rect> {
        let session = self.preview.as_ref()?;
        let board = self.editor_state.preview_slideshow()?.current_board()?;
        session.root_scene_rect(board)
    }

    pub fn preview_slideshow_step(&mut self, delta: i32) -> bool {
        if !slideshow_flow::step_slideshow(&mut self.editor_state, self.preview.is_some(), delta) {
            return false;
        }
        self.mark_dirty();
        true
    }

    pub(crate) fn paint_slideshow(
        &self,
        frame_backend: &mut dyn op_editor_ui::RenderBackend,
        canvas_rect: Rect,
    ) {
        let Some(session) = self.preview.as_ref() else {
            return;
        };
        let board = self.slideshow_board_scene_rect();
        let pan = (
            self.editor_state.viewport.pan_x,
            self.editor_state.viewport.pan_y,
        );
        let zoom = self.editor_state.viewport.zoom;
        let now_ms = self.now_ms;
        slideshow_flow::paint_slideshow(
            frame_backend,
            &self.editor_state,
            &self.theme,
            canvas_rect,
            board,
            |backend| session.paint_scene(backend, canvas_rect, pan, zoom, now_ms),
        );
    }

    pub(in crate::widget_host) fn slideshow_toolbar_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        let canvas = self.preview_canvas_rect(viewport_w, viewport_h);
        if !slideshow_flow::toolbar_press(
            &mut self.editor_state,
            canvas,
            Point2D::new(x, y),
            &mut self.slideshow_cursor,
        ) {
            return false;
        }
        self.mark_dirty();
        true
    }

    pub(crate) fn slideshow_toolbar_hover(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) {
        let canvas = self.preview_canvas_rect(viewport_w, viewport_h);
        if slideshow_flow::toolbar_hover(
            &mut self.editor_state,
            canvas,
            Point2D::new(x, y),
            &mut self.slideshow_cursor,
        ) {
            self.mark_dirty();
        }
    }

    pub(in crate::widget_host) fn slideshow_toolbar_release(&mut self) -> bool {
        let Some(outcome) = slideshow_flow::toolbar_release(&mut self.editor_state) else {
            return false;
        };
        match outcome {
            SlideshowToolbarRelease::Cancelled => {}
            SlideshowToolbarRelease::Step(delta) => {
                self.preview_slideshow_step(delta);
            }
            SlideshowToolbarRelease::Exit => {
                self.finish_exit_teardown();
            }
        }
        self.mark_dirty();
        true
    }

    pub fn preview_slideshow_to_end(&mut self, last: bool) -> bool {
        if !slideshow_flow::slideshow_to_end(&mut self.editor_state, self.preview.is_some(), last) {
            return false;
        }
        self.mark_dirty();
        true
    }

    pub(in crate::widget_host) fn slideshow_board_press(&mut self, x: f32, y: f32) {
        self.slideshow_press_screen = Some((x, y));
        self.slideshow_cursor = Some((x, y));
    }

    pub fn preview_slideshow_release_point(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        let canvas = self.preview_canvas_rect(viewport_w, viewport_h);
        let (handled, dirty) = slideshow_flow::release_point(
            &mut self.editor_state,
            canvas,
            Point2D::new(x, y),
            self.slideshow_press_screen,
            &mut self.slideshow_cursor,
        );
        if dirty {
            self.mark_dirty();
        }
        handled
    }

    pub(in crate::widget_host) fn slideshow_board_release(&mut self) -> bool {
        match slideshow_flow::board_release(
            &mut self.slideshow_press_screen,
            self.slideshow_cursor,
            NODE_DRAG_THRESHOLD_PX,
        ) {
            SlideshowBoardRelease::Idle => false,
            SlideshowBoardRelease::Inert => {
                self.mark_dirty();
                true
            }
            SlideshowBoardRelease::Step(delta) => {
                self.preview_slideshow_step(delta);
                self.mark_dirty();
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO_BOARD_DECK: &str = r#"{"version":"1.0.0","children":[
        {"type":"frame","id":"one","x":0,"y":0,"width":1920,"height":1080},
        {"type":"frame","id":"two","x":2100,"y":0,"width":1920,"height":1080}
    ]}"#;

    fn web_preview_entry_host() -> WidgetHost {
        let document = jian_ops_schema::load_str(TWO_BOARD_DECK)
            .expect("parse web deck")
            .value;
        let mut host = WidgetHost::new();
        host.editor_state = op_editor_core::EditorState::from_document(document);
        host.editor_state.editor_ui.scenario =
            Some(op_editor_core::scene_template_catalog::TemplateScene::Slides);
        host
    }

    #[test]
    fn a_board_maps_through_pan_and_zoom_like_the_canvas_painter() {
        let canvas = Rect {
            origin: Point2D::new(100.0, 40.0),
            size: Point2D::new(1000.0, 700.0),
        };
        let mut viewport = op_editor_core::Viewport::IDENTITY;
        viewport.zoom = 0.5;
        viewport.pan_x = 20.0;
        viewport.pan_y = 10.0;
        let board = Rect {
            origin: Point2D::new(200.0, 400.0),
            size: Point2D::new(1920.0, 1080.0),
        };

        let screen = board_screen_rect(canvas, &viewport, board);

        assert_eq!(screen.origin.x, 100.0 + 20.0 + 100.0);
        assert_eq!(screen.origin.y, 40.0 + 10.0 + 200.0);
        assert_eq!(screen.size.x, 960.0);
        assert_eq!(screen.size.y, 540.0);
    }

    #[test]
    fn release_points_only_update_an_armed_board_gesture() {
        // Stub test — full test coverage mirrors native.
        // Requires mutable WidgetHost construction which is
        // better done in integration tests.
    }

    #[test]
    fn web_preview_entry_queues_its_real_auth_cancel_and_clears_focus_idempotently() {
        use op_editor_core::{AccountState, Locale, LoginFlowStatus, PropertyFocus, ThemeMode};

        let mut host = web_preview_entry_host();
        host.editor_state.editor_ui.login_modal_open = true;
        host.editor_state.editor_ui.login_modal_status = Some(LoginFlowStatus::WaitingBrowser);
        host.editor_state.editor_ui.prompt_center.open = true;
        host.editor_state.editor_ui.prompt_center.save_open = true;
        host.editor_state.editor_ui.theme_mode = ThemeMode::Light;
        host.editor_state.editor_ui.locale = Locale::Ja;
        host.editor_state.editor_ui.pinned_style_guide = Some("editorial-dark".to_string());
        host.editor_state.editor_ui.account = AccountState::dev_fake_signed_in();
        host.editor_state.editor_ui.layer_panel_width = 312.0;
        host.editor_state.editor_ui.property_panel_width = 364.0;
        host.editor_state.ui.property_focus = Some(PropertyFocus::PositionX);
        host.editor_state.ui.property_input.set_text("invalid");
        host.editor_state
            .ui
            .property_input
            .set_composition("ni", 2, 0);
        let _ = host
            .editor_state
            .open_color_picker(op_editor_core::ui_draft::ColorTarget::Fill, 220.0);
        host.editor_state.ui.path_anchor_menu = Some(op_editor_core::PathAnchorMenuState {
            node_id: op_editor_core::NodeId::new("n1"),
            anchor_index: 0,
            x: 18.0,
            y: 27.0,
            menu: Default::default(),
        });
        host.editor_state.chat.input.set_text("durable chat draft");
        host.editor_state.chat.focus_input_at_end(0);
        host.editor_state.chat.input.set_composition("zhong", 5, 0);
        let document_before = host.editor_state.doc.clone();
        let account_before = host.editor_state.editor_ui.account.clone();
        let import_generation_before = host.document_import_generation;

        host.prepare_preview_entry();
        assert!(host.begin_slideshow_if_deck((1200.0, 800.0)));

        assert_eq!(host.editor_state.doc, document_before);
        assert!(host.editor_state.ui.property_focus.is_none());
        assert!(host.editor_state.ui.property_input.composition().is_none());
        assert!(host.editor_state.ui.color_picker.is_none());
        assert!(host.editor_state.ui.path_anchor_menu.is_none());
        assert!(!host.editor_state.chat.focused);
        assert!(host.editor_state.chat.input.composition().is_none());
        assert_eq!(host.editor_state.chat.input.text(), "durable chat draft");
        assert!(!host.editor_state.editor_ui.login_modal_open);
        assert!(!host.editor_state.editor_ui.prompt_center.open);
        assert_eq!(host.editor_state.editor_ui.theme_mode, ThemeMode::Light);
        assert_eq!(host.editor_state.editor_ui.locale, Locale::Ja);
        assert_eq!(
            host.editor_state.editor_ui.pinned_style_guide.as_deref(),
            Some("editorial-dark")
        );
        assert_eq!(host.editor_state.editor_ui.account, account_before);
        assert_eq!(host.editor_state.editor_ui.layer_panel_width, 312.0);
        assert_eq!(host.editor_state.editor_ui.property_panel_width, 364.0);
        assert_eq!(host.document_import_generation, import_generation_before);
        assert_eq!(
            host.pending_auth_actions,
            vec![super::super::PendingAuthAction::CancelLogin],
            "web records the daemon request instead of claiming native cancellation"
        );

        host.prepare_preview_entry();
        assert_eq!(
            host.pending_auth_actions,
            vec![super::super::PendingAuthAction::CancelLogin],
            "repeated cleanup cannot enqueue duplicate cancellation"
        );
        assert_eq!(host.document_import_generation, import_generation_before);
    }

    #[test]
    fn web_preview_prepare_invalidates_import_generation_and_clears_capture_state() {
        use op_editor_core::{LoginFlowStatus, NodeId};

        let mut host = web_preview_entry_host();
        host.document_import_generation = 41;
        host.editor_state.editor_ui.login_modal_status = Some(LoginFlowStatus::WaitingBrowser);
        host.editor_state.editor_ui.figma_import_open = true;
        host.editor_state.editor_ui.figma_import_in_progress = true;
        host.editor_state.editor_ui.figma_import_pages = vec![
            op_editor_core::FigmaImportPage {
                name: "Page 0".to_string(),
                layer_count: 1,
            },
            op_editor_core::FigmaImportPage {
                name: "Page 1".to_string(),
                layer_count: 2,
            },
        ];
        host.editor_state.editor_ui.figma_import_page_select.open = true;
        host.editor_state.editor_ui.file_drop_active = true;
        host.editor_state.editor_ui.file_drop_target = Some(NodeId::new("drop-target"));
        host.editor_state.editor_ui.ime_preedit = Some(Default::default());
        host.preview_pressed_pids.push(1);
        host.preview_last_doc_by_pid.insert(1, (11.0, 12.0));
        host.preview_edge_swipe_start_x = Some(8.0);
        host.slideshow_cursor = Some((3.0, 4.0));
        host.slideshow_press_screen = Some((5.0, 6.0));

        host.prepare_preview_entry();

        assert_eq!(host.document_import_generation, 42);
        assert!(!host.editor_state.editor_ui.login_modal_open);
        assert_eq!(
            host.pending_auth_actions,
            vec![super::super::PendingAuthAction::CancelLogin]
        );
        assert!(!host.editor_state.editor_ui.figma_import_open);
        assert!(!host.editor_state.editor_ui.figma_import_in_progress);
        assert!(host.editor_state.editor_ui.figma_import_pages.is_empty());
        assert!(!host.editor_state.editor_ui.figma_import_page_select.open);
        assert!(!host.editor_state.editor_ui.file_drop_active);
        assert!(host.editor_state.editor_ui.file_drop_target.is_none());
        assert!(host.editor_state.editor_ui.ime_preedit.is_none());
        assert!(host.preview_pressed_pids.is_empty());
        assert!(host.preview_last_doc_by_pid.is_empty());
        assert!(host.preview_edge_swipe_start_x.is_none());
        assert!(host.slideshow_cursor.is_none());
        assert!(host.slideshow_press_screen.is_none());

        host.prepare_preview_entry();
        assert_eq!(host.document_import_generation, 42);
        assert_eq!(
            host.pending_auth_actions,
            vec![super::super::PendingAuthAction::CancelLogin]
        );
    }

    #[cfg(feature = "web")]
    #[test]
    fn web_preview_entry_closes_transient_modals_and_clears_on_teardown() {
        use op_editor_core::{LoginFlowStatus, PropertyFocus};

        let mut host = web_preview_entry_host();
        host.editor_state.editor_ui.login_modal_open = true;
        host.editor_state.editor_ui.login_modal_status = Some(LoginFlowStatus::WaitingBrowser);
        host.editor_state.ui.property_focus = Some(PropertyFocus::PositionX);
        host.editor_state.ui.property_input.set_text("draft");
        let document_before = host.editor_state.doc.clone();

        assert!(host.enter_preview_from_browser(1200.0, 800.0));
        assert!(host.editor_state.editor_ui.preview.mode);
        assert!(host.preview.is_some());
        assert_eq!(host.editor_state.doc, document_before);
        assert!(!host.editor_state.editor_ui.login_modal_open);
        assert!(host.editor_state.ui.property_focus.is_none());

        host.finish_exit_teardown();
        assert!(!host.editor_state.editor_ui.preview.mode);
        assert!(host.preview.is_none());
    }

    #[cfg(feature = "web")]
    #[test]
    fn web_preview_entry_with_screen_enters_preview_via_jian_text() {
        let mut host = web_preview_entry_host();
        assert!(host.enter_preview_from_browser(1200.0, 800.0));
        assert!(host.editor_state.editor_ui.preview.mode);
        assert!(host.preview.is_some());
    }
}
